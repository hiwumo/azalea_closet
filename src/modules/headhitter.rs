//! Automatic headhitter (ceiling jump spam).
//!
//! When enabled, the bot checks every tick whether there is a solid block
//! directly above its head. If there is, it sets the jump input so the bot
//! jumps with minimal delay, repeatedly bouncing off the ceiling. When the
//! block above is removed (or the bot moves out from under it) jumping stops
//! immediately.
//!
//! This is useful in PvP because hitting a ceiling resets your vertical
//! velocity faster than a normal jump arc, letting you land sooner and
//! attack again more quickly.
//!
//! # Usage
//!
//! The module is driven entirely by an ECS system registered in
//! [`ClosetPlugin`](crate::ClosetPlugin). To activate it, insert a
//! [`HeadhitterActive`] component via the [`HeadhitterExt`] trait:
//!
//! ```rust,ignore
//! use azalea_closet::headhitter::{HeadhitterConfig, HeadhitterExt};
//!
//! bot.enable_headhitter(HeadhitterConfig::new())?;
//!
//! // Later, to turn it off:
//! bot.disable_headhitter()?;
//! ```

mod config;

pub use config::HeadhitterConfig;

use azalea::{
    BlockPos,
    ecs::prelude::*,
    entity::{ LookDirection, Physics, Position, dimensions::EntityDimensions, metadata::Sprinting },
    local_player::WorldHolder,
    physics::{ self, collision::BlockWithShape },
    world::{ WorldName, Worlds },
};
use azalea::ecs as bevy_ecs;
use tracing::*;

use crate::error::ClosetError;

/// Marker component that activates the headhitter system for an entity.
#[derive(Component, Clone, Debug)]
pub struct HeadhitterActive {
    _config: HeadhitterConfig,
}

/// Extension trait for enabling and disabling the headhitter on a bot.
pub trait HeadhitterExt {
    /// Enable the headhitter. The bot will automatically jump whenever a
    /// solid block is directly above its head.
    fn enable_headhitter(&self, config: HeadhitterConfig) -> Result<(), ClosetError>;

    /// Disable the headhitter. The bot will stop auto-jumping.
    fn disable_headhitter(&self) -> Result<(), ClosetError>;
}

impl HeadhitterExt for azalea::Client {
    fn enable_headhitter(&self, config: HeadhitterConfig) -> Result<(), ClosetError> {
        info!("enabling headhitter");
        let mut ecs = self.ecs.write();

        if let Ok(mut entity_mut) = ecs.get_entity_mut(self.entity) {
            entity_mut.insert(HeadhitterActive { _config: config });
            Ok(())
        } else {
            Err(ClosetError::EntityMissing {
                entity: self.entity,
            })
        }
    }

    fn disable_headhitter(&self) -> Result<(), ClosetError> {
        info!("disabling headhitter");
        let mut ecs = self.ecs.write();

        if let Ok(mut entity_mut) = ecs.get_entity_mut(self.entity) {
            entity_mut.remove::<HeadhitterActive>();
            Ok(())
        } else {
            Err(ClosetError::EntityMissing {
                entity: self.entity,
            })
        }
    }
}

/// ECS system that runs every game tick. For each entity with
/// [`HeadhitterActive`], it checks whether there is a solid block above the
/// entity's head and, if so, applies a jump immediately.
pub fn headhitter_tick(
    mut query: Query<
        (
            &mut Physics,
            &Position,
            &EntityDimensions,
            &WorldHolder,
            &LookDirection,
            &Sprinting,
            &WorldName,
            &azalea::entity::ActiveEffects,
        ),
        With<HeadhitterActive>
    >,
    worlds: Res<Worlds>
) {
    for (
        mut physics,
        position,
        dimensions,
        world_holder,
        look_direction,
        sprinting,
        world_name,
        active_effects,
    ) in query.iter_mut() {
        let above = block_above_head(position, dimensions);
        let world = world_holder.shared.read();

        let is_solid = world
            .get_block_state(above)
            .is_some_and(|block| !block.is_collision_shape_empty());

        if is_solid && physics.on_ground() {
            trace!("headhitter: solid block at {above:?}, jumping");
            physics.no_jump_delay = 0;
            physics::jump_from_ground(
                &mut physics,
                *position,
                *look_direction,
                *sprinting,
                world_name,
                &worlds,
                active_effects
            );
        }
    }
}

/// Returns the [`BlockPos`] directly above the entity's bounding box.
fn block_above_head(position: &Position, dimensions: &EntityDimensions) -> BlockPos {
    let top_y = position.y + (dimensions.height as f64);
    BlockPos {
        x: position.x.floor() as i32,
        y: (top_y.floor() as i32) + 1i32,
        z: position.z.floor() as i32,
    }
}
