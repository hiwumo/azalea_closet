use std::sync::Arc;
use parking_lot::Mutex;
use fastrand::Rng;

/// Configuration for reach modification.
///
/// Controls when and how extended reach distance is allowed.
#[derive(Clone, Debug)]
pub struct ReachConfig {
    /// Acceptable reach distance range (min, max).
    pub range: (f64, f64),

    /// Chance to use the reach range.
    pub chance: f64,

    /// Maximum vertical difference between client and target.
    /// If `None`, the vertical check is skipped entirely.
    pub vertical_check: Option<f64>,

    /// Whether the bot must be sprinting to use reach.
    pub sprint_check: bool,

    /// If true, reach will NOT be used while in water.
    pub water_check: bool,

    /// If true, reach will only apply when there is a clear line of sight
    /// (no block obstructions) between the client's eye position and the
    /// target's hitbox. Respects non-full block shapes (stairs, slabs, etc.).
    pub los_required: bool,

    /// RNG used for reach checks.
    pub rng: Arc<Mutex<Rng>>,
}

impl Default for ReachConfig {
    fn default() -> Self {
        Self {
            range: (0.0, 3.0),
            chance: 1.0,
            vertical_check: None,
            sprint_check: false,
            water_check: false,
            los_required: false,
            rng: Arc::new(Mutex::new(Rng::new())),
        }
    }
}

impl ReachConfig {
    /// Create a new ReachConfig with required range.
    pub fn new(min: f64, max: f64) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };

        Self {
            range: (min.max(0.0), max.max(0.0)),
            chance: 1.0,
            vertical_check: None,
            sprint_check: false,
            water_check: false,
            los_required: false,
            rng: Arc::new(Mutex::new(Rng::new())),
        }
    }

    /// Set chance, clamped to 0.0..=1.0.
    pub fn chance(mut self, chance: f64) -> Self {
        self.chance = if chance.is_nan() {
            0.0
        } else if chance < 0.0 {
            0.0
        } else if chance > 1.0 {
            1.0
        } else {
            chance
        };
        self
    }

    /// Set vertical check threshold (clamped to >= 0). Pass `None` to skip.
    pub fn vertical_check(mut self, vertical: Option<f64>) -> Self {
        self.vertical_check = vertical.map(|v| v.max(0.0));
        self
    }

    /// Require sprinting for reach to apply.
    pub fn sprint_check(mut self, sprint: bool) -> Self {
        self.sprint_check = sprint;
        self
    }

    /// Disallow reach while in water.
    pub fn water_check(mut self, disallow_in_water: bool) -> Self {
        self.water_check = disallow_in_water;
        self
    }

    /// Require clear line of sight to the target (no block obstructions).
    pub fn los_required(mut self, los_required: bool) -> Self {
        self.los_required = los_required;
        self
    }

    /// Replace RNG.
    pub fn rng(mut self, rng: Arc<Mutex<Rng>>) -> Self {
        self.rng = rng;
        self
    }

    /// Roll whether reach should apply this time.
    pub fn should_apply(&self) -> bool {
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
