use std::sync::Arc;
use std::time::Duration;

use fastrand::Rng;
use parking_lot::Mutex;

/// Controls how the token bucket capacity is determined.
#[derive(Clone, Debug)]
pub enum CapacityMode {
    /// Capacity is always 1.0
    Strict,
    /// Capacity = current_cps * burst_window
    Adaptive {
        /// Burst window in seconds (recommended 0.05–0.10)
        burst_window: f64,
    },
    /// Fixed capacity of 3.0, allows small bursts
    Buffered,
}

/// Configuration for the CPS (clicks-per-second) limiter.
///
/// # Construction
///
/// ```rust
/// let cfg = CpsConfig::new(18.0, 20.0);
/// ```
///
/// With customization:
/// ```rust
/// let cfg = CpsConfig::new(18.0, 20.0)
///     .capacity_mode(CapacityMode::Adaptive { burst_window: 0.08 })
///     .resample_interval(Duration::from_millis(300), Duration::from_millis(800));
/// ```
#[derive(Clone, Debug)]
pub struct CpsConfig {
    /// Minimum CPS (must be > 0).
    pub min_cps: f64,
    /// Maximum CPS (must be >= min_cps).
    pub max_cps: f64,
    /// How the token bucket capacity is computed.
    pub capacity_mode: CapacityMode,
    /// Minimum resample interval (how often a new CPS is sampled).
    pub resample_min: Duration,
    /// Maximum resample interval.
    pub resample_max: Duration,
    /// RNG used for sampling.
    pub rng: Arc<Mutex<Rng>>,
}

impl Default for CpsConfig {
    fn default() -> Self {
        Self {
            min_cps: 10.0,
            max_cps: 12.0,
            capacity_mode: CapacityMode::Strict,
            resample_min: Duration::from_millis(300),
            resample_max: Duration::from_millis(800),
            rng: Arc::new(Mutex::new(Rng::new())),
        }
    }
}

impl CpsConfig {
    /// Create a new CPS config with the given range.
    ///
    /// # Panics
    ///
    /// Panics if `min_cps <= 0.0` or `max_cps < min_cps`.
    pub fn new(min_cps: f64, max_cps: f64) -> Self {
        assert!(min_cps > 0.0, "min_cps must be > 0, got {min_cps}");
        assert!(max_cps >= min_cps, "max_cps ({max_cps}) must be >= min_cps ({min_cps})");

        Self {
            min_cps,
            max_cps,
            ..Default::default()
        }
    }

    /// Set the capacity mode.
    pub fn capacity_mode(mut self, mode: CapacityMode) -> Self {
        self.capacity_mode = mode;
        self
    }

    /// Set the resample interval range.
    pub fn resample_interval(mut self, min: Duration, max: Duration) -> Self {
        self.resample_min = min;
        self.resample_max = max;
        self
    }

    /// Replace the RNG (useful for deterministic tests).
    pub fn rng(mut self, rng: Arc<Mutex<Rng>>) -> Self {
        self.rng = rng;
        self
    }
}
