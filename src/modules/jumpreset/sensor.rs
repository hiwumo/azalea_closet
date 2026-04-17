use crate::modules::jumpreset::context::{ JumpResetContext, LocalState, TargetState };

#[derive(Debug, Clone, Default)]
pub(super) struct SensorOutput {
    pub valid_combat: bool,
    pub distance: f64,
    pub target_facing_us: bool,
    pub recent_swing: bool,
    pub hurt_confirmed: bool,
}

pub(super) fn sense(ctx: &JumpResetContext, max_range: f64) -> SensorOutput {
    let target = match &ctx.target {
        Some(t) => t,
        None => {
            return SensorOutput::default();
        }
    };

    SensorOutput {
        valid_combat: ctx.distance <= max_range,
        distance: ctx.distance,
        target_facing_us: is_facing(target, &ctx.local),
        recent_swing: ctx.tick.saturating_sub(target.last_swing_tick) <= 2,
        hurt_confirmed: ctx.local.hurt_time == 10,
    }
}

/// Check whether the target is roughly facing the local player.
fn is_facing(target: &TargetState, local: &LocalState) -> bool {
    let dx = local.pos.x - target.pos.x;
    let dz = local.pos.z - target.pos.z;
    let angle_to_local = dz.atan2(dx) as f32;

    // Target's look direction (Minecraft yaw: 0 = +Z, increases CW).
    let yaw_rad = -target.yaw.to_radians();
    let look_x = -yaw_rad.sin();
    let look_z = yaw_rad.cos();
    let look_angle = look_z.atan2(look_x);

    let mut diff = (angle_to_local - look_angle).abs();
    if diff > std::f32::consts::PI {
        diff = 2.0 * std::f32::consts::PI - diff;
    }

    // ~60° cone
    diff < std::f32::consts::FRAC_PI_3
}

/// Check whether the target is moving toward the local player.
pub(super) fn is_approaching(ctx: &JumpResetContext) -> bool {
    let target = match &ctx.target {
        Some(t) => t,
        None => {
            return false;
        }
    };

    let dx = ctx.local.pos.x - target.pos.x;
    let dz = ctx.local.pos.z - target.pos.z;
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1e-6 {
        return false;
    }
    // Dot product of target velocity with direction toward us.
    let dot = target.velocity.x * (dx / len) + target.velocity.z * (dz / len);
    dot > 0.01
}
