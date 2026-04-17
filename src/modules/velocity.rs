//! Velocity modification for knockback events.
//!
//! Scales incoming knockback by horizontal and vertical multipliers. Supports
//! activation tick delays, a probability gate, a water check, and an optional
//! kite mode that applies different multipliers when the attacker is behind
//! the bot (outside its forward 180-degree arc).
//!
//! # Warning
//!
//! Kite mode infers attacker direction from the knockback vector, not from
//! entity positions. If the server sends unusual knockback (e.g. from
//! explosions or custom plugins), kite detection may be inaccurate.
//!
//! # Parameters
//!
//! - Horizontal/vertical multipliers: scale factors applied to the
//!   knockback vector. `1.0` = vanilla, `0.0` = no knockback on that axis.
//! - Activation ticks: number of game ticks to wait before
//!   applying the multiplier. `0` applies immediately on the knockback event.
//! - Chance: probability of applying each time.
//! - Water check: when enabled, skips application if the bot is in water.
//! - Kite mode: optional separate multipliers used when the attacker is
//!   not in the bot's forward arc (i.e. the bot is running away).
//!
//! # Example
//!
//! ```rust,ignore
//! let config = VelocityConfig::new(0.1, 1.0)  // 0.1 horizontal, 1.0 vertical
//!     .chance(0.7)                            // 70% chance
//!     .kite_vals(1.0, 1.0)                    // normal kb when kiting
//!     .water_check(true);                     // skip when in water
//!
//! bot.set_velocity(config)?;
//! ```

mod config;

pub use config::{ VelocityConfig, KiteConfig };

use std::sync::Arc;

use azalea::{
    Vec3,
    ecs::prelude::*,
    entity::{ LookDirection, Physics, Position },
    local_player::WorldHolder,
    movement::{ KnockbackData, KnockbackEvent },
    prelude::*,
};
use parking_lot::Mutex;
use tracing::*;

use crate::{ client_state, error::ClosetError };

#[derive(Component, Clone)]
pub struct VelocityModifier {
    pub horizontal: f64,
    pub vertical: f64,
    pub activation_ticks: u8,
    pub chance: f64,
    pub water_check: bool,
    pub kite_mode: Option<KiteConfig>,
    pub rng: Arc<Mutex<fastrand::Rng>>,
}

impl VelocityModifier {
    /// Check if this velocity should be applied, given chance and water state.
    pub fn should_apply(&self, in_water: bool) -> bool {
        if self.water_check && in_water {
            trace!("failed water check");
            return false;
        }
        // Use the config's RNG (Arc derefs to Rng for method call).
        self.rng.lock().f64() <= self.chance
    }
}

/// Tracks a pending velocity modification waiting for activation ticks to elapse.
#[derive(Component)]
pub struct PendingVelocityActivation {
    ticks_remaining: u8,
    horizontal: f64,
    vertical: f64,
}

/// Manage the client's velocity.
pub trait VelocityExt {
    fn set_velocity(&self, config: VelocityConfig) -> Result<(), ClosetError>;
}

impl VelocityExt for azalea::Client {
    /// Set the current velocity for the bot.
    fn set_velocity(&self, config: VelocityConfig) -> Result<(), ClosetError> {
        info!("setting velocity config: {:?}", &config);
        let mut ecs = self.ecs.write();

        if let Ok(mut entity_mut) = ecs.get_entity_mut(self.entity) {
            entity_mut.insert(VelocityModifier {
                horizontal: config.horizontal,
                vertical: config.vertical,
                activation_ticks: config.activation_ticks.min(10),
                chance: config.chance,
                water_check: config.water_check,
                kite_mode: config.kite_mode,
                rng: config.rng.clone(),
            });
            Ok(())
        } else {
            Err(ClosetError::EntityMissing {
                entity: self.entity,
            })
        }
    }
}

/// Observer that applies velocity modifiers to knockback events.
pub fn apply_velocity_modifier(
    mut knockback: On<KnockbackEvent>,
    mut commands: Commands,
    mut query: Query<(&mut Physics, &VelocityModifier, &Position, &WorldHolder, &LookDirection)>
) {
    let entity = knockback.entity;
    if
        let Ok((mut physics, modifier, position, world_holder, look_direction)) =
            query.get_mut(entity)
    {
        if !modifier.should_apply(client_state::is_in_water(position, world_holder)) {
            trace!("skipping modifier");
            return;
        }

        trace!("applying velocity modifier h={} v={}", modifier.horizontal, modifier.vertical);
        if modifier.activation_ticks > 0 {
            // Defer application until activation ticks have elapsed
            commands.entity(entity).insert(PendingVelocityActivation {
                ticks_remaining: modifier.activation_ticks,
                horizontal: modifier.horizontal,
                vertical: modifier.vertical,
            });
            return;
        }

        let base_velocity = match &knockback.data {
            KnockbackData::Set(v) | KnockbackData::Add(v) => *v,
        };

        // If kite mode is on, ensure the source is in front of us
        let (horizontal, vertical) = if let Some(kite) = &modifier.kite_mode {
            let (in_view, angle_deg_from_forward): (bool, f64) = attacker_in_view(
                look_direction.y_rot(),
                base_velocity
            );
            debug!("angle_deg_from_forward={angle_deg_from_forward}");

            if !in_view {
                debug!("using kite mode multipliers");
                (kite.horizontal, kite.vertical)
            } else {
                (modifier.horizontal, modifier.vertical)
            }
        } else {
            (modifier.horizontal, modifier.vertical)
        };

        let scaled = Vec3::new(
            base_velocity.x * horizontal,
            base_velocity.y * vertical,
            base_velocity.z * horizontal
        );

        let is_set = matches!(&knockback.data, KnockbackData::Set(_));

        debug!("on activation tick, applying velocity {base_velocity:?} -> {scaled:?}");

        // Mutate the event data so handle_knockback uses the scaled values
        if is_set {
            knockback.data = KnockbackData::Set(scaled);
            // Set physics.velocity directly just in case
            physics.velocity = scaled;
        } else {
            knockback.data = KnockbackData::Add(scaled);
        }
    }
}

/// System that processes pending velocity activations each game tick.
pub fn process_pending_velocity_activations(
    mut commands: Commands,
    mut query: Query<(Entity, &mut Physics, &mut PendingVelocityActivation)>
) {
    for (entity, mut physics, mut pending) in query.iter_mut() {
        pending.ticks_remaining -= 1;
        if pending.ticks_remaining == 0 {
            physics.velocity = Vec3::new(
                physics.velocity.x * pending.horizontal,
                physics.velocity.y * pending.vertical,
                physics.velocity.z * pending.horizontal
            );
            commands.entity(entity).remove::<PendingVelocityActivation>();
        }
    }
}

fn yaw_to_forward(yaw_deg: f32) -> (f64, f64) {
    let yaw_rad = yaw_deg.to_radians();
    // Minecraft-style convention
    let fx = -yaw_rad.sin() as f64;
    let fz = yaw_rad.cos() as f64;
    (fx, fz)
}

/// Returns (attacker_in_view, angle_deg_from_forward).
///
/// Knockback pushes *away* from the attacker, so the direction toward the
/// attacker is the negation of the knockback XZ components. We compare that
/// against the bot's forward direction and check whether the angle falls
/// within a 180-degree forward arc
fn attacker_in_view(yaw_deg: f32, knockback: Vec3) -> (bool, f64) {
    const FOV_HALF_DEG: f64 = 90.0;

    let (fx, fz) = yaw_to_forward(yaw_deg);

    // Direction toward the attacker
    let dx = -knockback.x;
    let dz = -knockback.z;

    let mag = (dx * dx + dz * dz).sqrt();
    if mag < 1e-9 {
        // No meaningful horizontal knockback can't determine direction.
        return (false, 180.0);
    }

    let dot = fx * dx + fz * dz;
    let cos_angle = (dot / mag).clamp(-1.0, 1.0); // forward is already unit-length
    let angle_deg = cos_angle.acos().to_degrees();

    (angle_deg <= FOV_HALF_DEG, angle_deg)
}
