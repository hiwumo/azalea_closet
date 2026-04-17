#![doc = include_str!("../README.md")]

pub mod client_state;
pub mod error;
mod modules;

use azalea::ecs::schedule::IntoScheduleConfigs;
use azalea::physics::PhysicsSystems;
pub use modules::*;

use azalea::app::Plugin;
use azalea::attack::handle_attack_queued;
use azalea::prelude::GameTick;

pub struct ClosetPlugin;

impl Plugin for ClosetPlugin {
    fn build(&self, app: &mut azalea::app::App) {
        app.add_observer(modules::velocity::apply_velocity_modifier).add_systems(GameTick, (
            modules::velocity::process_pending_velocity_activations.after(PhysicsSystems),
            modules::cps::enforce_cps_limit.before(handle_attack_queued),
            modules::headhitter::headhitter_tick.before(PhysicsSystems),
        ));
    }
}
