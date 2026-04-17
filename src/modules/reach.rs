//! Safe attack reach limiting.
//!
//! Azalea does not perform reach checks on attacks, so a bot can hit entities
//! at any distance. This module adds a configurable reach gate that blocks
//! attacks outside an acceptable distance range, preventing anticheat flags
//! while still allowing an advantage within that range.
//!
//! Use [`ReachClientExt::attack_safe`] or [`ReachEntityRefExt::attack_safe`]
//! instead of the normal `attack` method to apply reach checks.
//!
//! # Warning
//!
//! This module does not replace `Client::attack` globally. You must call
//! `attack_safe` yourself in your combat logic. If you mix `attack` and
//! `attack_safe` calls, the unchecked attacks will bypass reach entirely.
//!
//! The line-of-sight check uses block collision shapes (stairs, slabs, fences,
//! etc.), but it cannot account for entities blocking the path. An attack may
//! still be allowed when another entity is between you and the target.
//!
//! The reach distance is measured from the bot's eye position to the closest
//! point on the target's bounding box. This matches vanilla behaviour but may
//! differ from anticheats that measure center-to-center.
//!
//! # Parameters
//!
//! - Range: acceptable reach distances. Each attack samples a
//!   random value in this range; the attack is allowed if the actual distance
//!   is within the sampled value.
//! - Chance: probability reach gating is used at all. When
//!   the check is skipped, the attack is silently dropped.
//! - Vertical check: optional maximum Y-distance between client and target.
//!   Useful for preventing hits on players far above or below.
//! - Sprint check: if enabled, the bot must be sprinting for reach to apply.
//! - Water check: if enabled, reach is not used while in water.
//! - Line of sight: if enabled, requires a clear line of sight (no block
//!   obstructions) between the bot's eyes and the target's hitbox.
//!
//! # Example
//!
//! ```rust,ignore
//! let config = ReachConfig::new(0.0, 4.0) // attacks must be 0.0 - 4.0 reach
//!     .chance(0.9)                        // 90% chance
//!     .sprint_check(true)                 // must be sprinting
//!     .los_required(true)                 // must have clear line of sight
//!     .water_check(true);                 // skip when in water
//!
//! bot.set_reach(config)?;
//! ```

mod config;

pub use config::ReachConfig;
use fastrand::Rng;

use std::sync::Arc;

use crate::{ client_state, error::ClosetError };

use azalea::{
    Vec3,
    ecs::entity::Entity,
    entity::{ Physics, Position, dimensions::EntityDimensions, metadata::Sprinting },
    local_player::WorldHolder,
    physics::clip::{ self, BlockShapeType, ClipContext, FluidPickType },
    prelude::*,
};
use parking_lot::Mutex;
use tracing::*;

#[derive(Component, Clone)]
pub struct ReachModifier {
    /// Acceptable reach distance range (min, max).
    pub range: (f64, f64),

    /// Chance to use the reach range (0.0 = never, 1.0 = always).
    pub chance: f64,

    /// Maximum vertical difference between client and target.
    /// If `None`, the vertical check is skipped entirely.
    pub vertical_check: Option<f64>,

    /// Whether the bot must be sprinting to use reach.
    pub sprint_check: bool,

    /// If true, reach will NOT be used while in water.
    pub water_check: bool,

    /// If true, reach will only apply when there is a clear line of sight.
    pub los_required: bool,

    /// RNG used for reach checks.
    pub rng: Arc<Mutex<Rng>>,
}

/// Manage the client's reach settings.
pub trait ReachConfigExt {
    fn set_reach(&self, config: ReachConfig) -> Result<(), ClosetError>;
}

/// Attack with [`Client::attack`](https://azalea.matdoes.dev/azalea/struct.Client.html#method.attack).
pub trait ReachClientExt {
    fn attack_safe(&self, entity: Entity) -> Result<(), ClosetError>;
}

/// Attack an [`EntityRef`](https://azalea.matdoes.dev/azalea/struct.EntityRef.html#method.attack).
pub trait ReachEntityRefExt {
    fn attack_safe(&self, client: &azalea::Client) -> Result<(), ClosetError>;
}

impl ReachModifier {
    pub fn should_apply(&self, sprinting: bool, in_water: bool) -> bool {
        if (self.sprint_check && !sprinting) || (self.water_check && in_water) {
            debug!("reach check failed sprint/water");
            return false;
        }

        self.rng.lock().f64() <= self.chance
    }

    /// Sample a reach distance inside the configured range.
    pub fn sample_reach(&self) -> f64 {
        let (min, max) = self.range;
        if (max - min).abs() < f64::EPSILON {
            min
        } else {
            self.rng.lock().f64() * (max - min) + min
        }
    }
}

/// Calculate the distance from the client's eye position to the closest point
/// on the target's hitbox. If `los_required` is true, also verifies that there
/// are no block obstructions along the line of sight (respecting non-full block
/// shapes like stairs, slabs, fences, etc.).
///
/// Returns `None` if the required components are missing, or if `los_required`
/// is true and the line of sight is obstructed.
fn eye_to_hitbox_distance(
    eye_pos: Vec3,
    target_bb: &azalea::core::aabb::Aabb,
    los_required: bool,
    world_holder: Option<&WorldHolder>
) -> Option<f64> {
    let closest = Vec3::new(
        eye_pos.x.clamp(target_bb.min.x, target_bb.max.x),
        eye_pos.y.clamp(target_bb.min.y, target_bb.max.y),
        eye_pos.z.clamp(target_bb.min.z, target_bb.max.z)
    );
    let distance = eye_pos.distance_to(closest);

    if los_required {
        let world_holder = world_holder?;
        let world = world_holder.shared.read();

        let clip_result = clip::clip(&world.chunks, ClipContext {
            from: eye_pos,
            to: closest,
            block_shape_type: BlockShapeType::Collider,
            fluid_pick_type: FluidPickType::None,
        });

        if !clip_result.miss {
            trace!("LOS check failed: block at {:?}", clip_result.block_pos);
            return None;
        }
    }

    Some(distance)
}

impl ReachConfigExt for azalea::Client {
    fn set_reach(&self, config: ReachConfig) -> Result<(), ClosetError> {
        info!("setting reach config: {:?}", &config);
        let mut ecs = self.ecs.write();

        if let Ok(mut entity_mut) = ecs.get_entity_mut(self.entity) {
            entity_mut.insert(ReachModifier {
                range: config.range,
                chance: config.chance,
                vertical_check: config.vertical_check,
                sprint_check: config.sprint_check,
                water_check: config.water_check,
                los_required: config.los_required,
                rng: config.rng,
            });
            Ok(())
        } else {
            Err(ClosetError::EntityMissing {
                entity: self.entity,
            })
        }
    }
}

impl ReachClientExt for azalea::Client {
    fn attack_safe(&self, target: Entity) -> Result<(), ClosetError> {
        let should_attack = {
            let ecs = self.ecs.read();
            let entity_ref = ecs
                .get_entity(self.entity)
                .map_err(|_| { ClosetError::EntityMissing { entity: self.entity } })?;

            let reach = entity_ref.get::<ReachModifier>().ok_or_else(|| {
                error!("no reach configuration set");
                ClosetError::MissingConfiguration { module: "reach".to_string() }
            })?;

            let sprinting = entity_ref.get::<Sprinting>().is_some_and(|s| s.0);

            let in_water = match (entity_ref.get::<Position>(), entity_ref.get::<WorldHolder>()) {
                (Some(pos), Some(wh)) => client_state::is_in_water(pos, wh),
                _ => false,
            };

            trace!("parameters: sprinting={sprinting}, in_water={in_water}");

            if !reach.should_apply(sprinting, in_water) {
                false
            } else {
                let target_ref = ecs
                    .get_entity(target)
                    .map_err(|_| { ClosetError::EntityMissing { entity: target } })?;

                // Vertical check
                if let Some(vc) = reach.vertical_check {
                    let client_y = entity_ref
                        .get::<Position>()
                        .map(|p| p.y)
                        .unwrap_or(0.0);
                    let target_y = target_ref
                        .get::<Position>()
                        .map(|p| p.y)
                        .unwrap_or(0.0);
                    if (client_y - target_y).abs() > vc {
                        trace!("vertical check failed: |{client_y:.2} - {target_y:.2}| > {vc:.2}");
                        return Ok(());
                    }
                }

                // Distance + optional LOS check
                let eye_pos = match
                    (entity_ref.get::<Position>(), entity_ref.get::<EntityDimensions>())
                {
                    (Some(pos), Some(dims)) =>
                        Vec3::new(pos.x, pos.y + (dims.eye_height as f64), pos.z),
                    _ => {
                        return Ok(());
                    }
                };

                let bb = match target_ref.get::<Physics>() {
                    Some(physics) => physics.bounding_box,
                    None => {
                        return Ok(());
                    }
                };

                let world_holder = entity_ref.get::<WorldHolder>();
                let distance = match
                    eye_to_hitbox_distance(
                        eye_pos,
                        &bb,
                        reach.los_required,
                        world_holder.as_deref()
                    )
                {
                    Some(d) => d,
                    None => {
                        return Ok(());
                    }
                };

                let sampled_reach = reach.sample_reach();
                trace!("distance={distance:.2}, sampled_reach={sampled_reach:.2}");

                distance <= sampled_reach
            }
        };

        if should_attack {
            self.ecs.write().write_message(azalea::attack::AttackEvent {
                entity: self.entity,
                target,
            });
        } else {
            trace!("ReachModifier check failed, skipping attack");
        }

        Ok(())
    }
}

impl ReachEntityRefExt for azalea::EntityRef {
    fn attack_safe(&self, client: &azalea::Client) -> Result<(), ClosetError> {
        let should_attack = {
            let ecs = client.ecs.read();
            let client_ref = ecs
                .get_entity(client.entity)
                .map_err(|_| { ClosetError::EntityMissing { entity: client.entity } })?;

            let reach = client_ref.get::<ReachModifier>().ok_or_else(|| {
                error!("no reach configuration set");
                ClosetError::MissingConfiguration { module: "reach".to_string() }
            })?;

            let sprinting = client_ref.get::<Sprinting>().is_some_and(|s| s.0);

            let in_water = match (client_ref.get::<Position>(), client_ref.get::<WorldHolder>()) {
                (Some(pos), Some(wh)) => client_state::is_in_water(pos, wh),
                _ => false,
            };

            trace!("parameters: sprinting={sprinting}, in_water={in_water}");

            if !reach.should_apply(sprinting, in_water) {
                false
            } else {
                let target_ref = ecs
                    .get_entity(self.id())
                    .map_err(|_| { ClosetError::EntityMissing { entity: self.id() } })?;

                // Vertical check
                if let Some(vc) = reach.vertical_check {
                    let client_y = client_ref
                        .get::<Position>()
                        .map(|p| p.y)
                        .unwrap_or(0.0);
                    let target_y = target_ref
                        .get::<Position>()
                        .map(|p| p.y)
                        .unwrap_or(0.0);
                    if (client_y - target_y).abs() > vc {
                        trace!("vertical check failed: |{client_y:.2} - {target_y:.2}| > {vc:.2}");
                        return Ok(());
                    }
                }

                // Distance + optional LOS check
                let eye_pos = match
                    (client_ref.get::<Position>(), client_ref.get::<EntityDimensions>())
                {
                    (Some(pos), Some(dims)) =>
                        Vec3::new(pos.x, pos.y + (dims.eye_height as f64), pos.z),
                    _ => {
                        return Ok(());
                    }
                };

                let bb = match target_ref.get::<Physics>() {
                    Some(physics) => physics.bounding_box,
                    None => {
                        return Ok(());
                    }
                };

                let world_holder = client_ref.get::<WorldHolder>();
                let distance = match
                    eye_to_hitbox_distance(
                        eye_pos,
                        &bb,
                        reach.los_required,
                        world_holder.as_deref()
                    )
                {
                    Some(d) => d,
                    None => {
                        return Ok(());
                    }
                };

                let sampled_reach = reach.sample_reach();
                trace!("distance={distance:.2}, sampled_reach={sampled_reach:.2}");

                distance <= sampled_reach
            }
        };

        if should_attack {
            self.attack();
        } else {
            trace!("ReachModifier check failed, skipping attack");
        }

        Ok(())
    }
}
