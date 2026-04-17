use azalea::Vec3;

/// Raw per-tick state of the local player.
#[derive(Debug, Clone)]
pub struct LocalState {
    pub on_ground: bool,
    pub sprinting: bool,
    pub hurt_time: u8,
    pub pos: Vec3,
    pub velocity: Vec3,
}

/// Raw per-tick state of the combat target.
#[derive(Debug, Clone)]
pub struct TargetState {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    /// Game tick of the target's most recent arm swing.
    pub last_swing_tick: u64,
}

/// Snapshot passed to [`JumpResetController::tick`] every game tick.
#[derive(Debug, Clone)]
pub struct JumpResetContext {
    pub tick: u64,
    pub local: LocalState,
    pub target: Option<TargetState>,
    pub distance: f64,
}
