use std::sync::Arc;

use fastrand::Rng;
use parking_lot::Mutex;

/// Configuration for the jump reset module.
///
/// # Construction
///
/// ```rust
/// let cfg = JumpResetConfig::new()
///     .chance(80)
///     .accuracy(60);
/// ```
#[derive(Clone, Debug)]
pub struct JumpResetConfig {
    /// Probability (0–100) of attempting a jump reset when conditions are met.
    pub chance: u8,

    /// Minimum prediction confidence (0–100) required to trigger.
    /// 0 = triggers on weak predictions, 100 = only near-perfect predictions.
    pub accuracy: u8,

    /// Maximum combat range for the sensor to consider combat valid.
    pub max_range: f64,

    /// Percentage chance (0–100) to intentionally skip even on a perfect read,
    /// making the bot look more human.
    pub fail_rate: u8,

    /// Maximum ticks of jitter added/subtracted to the trigger tick for
    /// anti-detection. 0 = no jitter.
    pub timing_jitter: u8,

    /// RNG instance.
    pub rng: Arc<Mutex<Rng>>,
}

impl Default for JumpResetConfig {
    fn default() -> Self {
        Self {
            chance: 80,
            accuracy: 60,
            max_range: 4.5,
            fail_rate: 5,
            timing_jitter: 1,
            rng: Arc::new(Mutex::new(Rng::new())),
        }
    }
}

impl JumpResetConfig {
    /// Create a new config with sensible defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the attempt chance (clamped to 0..=100).
    pub fn chance(mut self, chance: u8) -> Self {
        self.chance = chance.min(100);
        self
    }

    /// Set the minimum confidence threshold (clamped to 0..=100).
    pub fn accuracy(mut self, accuracy: u8) -> Self {
        self.accuracy = accuracy.min(100);
        self
    }

    /// Set the maximum combat range for sensor validity.
    pub fn max_range(mut self, range: f64) -> Self {
        self.max_range = range.clamp(1.0, 6.0);
        self
    }

    /// Set the intentional failure rate (clamped to 0..=100).
    pub fn fail_rate(mut self, rate: u8) -> Self {
        self.fail_rate = rate.min(100);
        self
    }

    /// Set the timing jitter in ticks (clamped to 0..=3).
    pub fn timing_jitter(mut self, jitter: u8) -> Self {
        self.timing_jitter = jitter.min(3);
        self
    }

    /// Replace the RNG instance.
    pub fn rng(mut self, rng: Arc<Mutex<Rng>>) -> Self {
        self.rng = rng;
        self
    }
}
