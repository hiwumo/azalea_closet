use azalea::{
    BlockPos,
    block::fluid_state::{ FluidKind, FluidState },
    entity::Position,
    local_player::WorldHolder,
};

/// Get the fluid state at the entity's current position.
///
/// Returns `None` if the chunk is not loaded.
pub fn get_fluid_at_position(
    position: &Position,
    world_holder: &WorldHolder
) -> Option<FluidState> {
    let block_pos = BlockPos::from(position);
    let world = world_holder.shared.read();
    world.get_fluid_state(block_pos)
}

/// Check whether the entity is currently standing in water.
pub fn is_in_water(position: &Position, world_holder: &WorldHolder) -> bool {
    get_fluid_at_position(position, world_holder)
        .map(|fluid| fluid.kind == FluidKind::Water)
        .unwrap_or(false)
}
