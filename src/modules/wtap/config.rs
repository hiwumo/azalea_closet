/// Configuration for W-tap sprint cancellation.
///
/// Basic construction:
/// ```rust
/// let cfg = WTapConfig::new();
/// ```
///
/// Full example:
/// ```rust
/// let cfg = WTapConfig::new()
///     .release_ticks(1)
///     .resprint_ticks(1)
///     .full_release(false);
/// ```
#[derive(Clone, Debug)]
pub struct WTapConfig {
    /// Number of ticks to hold sprint cancellation (the Release phase).
    /// Must be >= 1 so the server registers the sprint drop.
    pub release_ticks: u32,

    /// Number of ticks to wait before resprinting (the ReSprint phase).
    /// 0 means resprint immediately on the tick after release ends.
    pub resprint_ticks: u32,

    /// If `true`, forward movement is fully released during the Release phase
    /// (the bot stops pressing W entirely). If `false`, the bot walks forward
    /// without sprinting.
    pub full_release: bool,
}

impl Default for WTapConfig {
    fn default() -> Self {
        Self {
            release_ticks: 1,
            resprint_ticks: 0,
            full_release: false,
        }
    }
}

impl WTapConfig {
    /// Create a new `WTapConfig` with sensible defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set how many ticks sprint is cancelled. Clamped to 1..=10.
    pub fn release_ticks(mut self, ticks: u32) -> Self {
        self.release_ticks = ticks.clamp(1, 10);
        self
    }

    /// Set how many ticks to wait before resprinting. Clamped to 0..=10.
    pub fn resprint_ticks(mut self, ticks: u32) -> Self {
        self.resprint_ticks = ticks.min(10);
        self
    }

    /// If `true`, fully release forward movement during Release phase.
    /// If `false`, downgrade to walking forward (no sprint).
    pub fn full_release(mut self, full: bool) -> Self {
        self.full_release = full;
        self
    }
}
