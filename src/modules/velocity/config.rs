use std::sync::Arc;
use parking_lot::Mutex;
use fastrand::Rng;

/// Configuration for velocity modification.
///
/// # Construction
///
/// - Use `VelocityConfig::new(horizontal, vertical)` these two values are required.
/// - Chain other `*` methods to customize behaviour (they return `Self`).
/// - Attach a kite configuration with `kite(kite_cfg)` or `kite_vals(h, v)`.
///
/// Basic required-only construction (everything else defaults):
/// ```rust
/// let cfg = VelocityConfig::new(0.8, 1.2);
/// ```
///
/// Full example with customization and kite-mode attached:
/// ```rust
/// let cfg = VelocityConfig::new(0.6, 0.9)
///     .activation_ticks(3)
///     .chance(0.75)
///     .water_check(true)
///     .kite_vals(0.5, 1.0);
/// ```
#[derive(Clone, Debug)]
pub struct VelocityConfig {
    /// Horizontal velocity multiplier
    pub horizontal: f64,
    /// Vertical velocity multiplier
    pub vertical: f64,
    /// Number of ticks to wait before applying the multiplier (0-10).
    /// If 0, the multiplier is applied immediately on knockback.
    pub activation_ticks: u8,
    /// Chance to apply the velocity (0.0 = never, 1.0 = always)
    pub chance: f64,
    /// Only apply if the entity is in water
    pub water_check: bool,
    /// Optional kite mode configuration
    pub kite_mode: Option<KiteConfig>,
    /// RNG used for Velocity Config
    pub rng: Arc<Mutex<fastrand::Rng>>,
}

/// Configuration for kite mode, which modifies horizontal and vertical
/// multipliers specifically for kiting behavior.
#[derive(Clone, Debug)]
pub struct KiteConfig {
    /// Horizontal velocity multiplier in kite mode
    pub horizontal: f64,
    /// Vertical velocity multiplier in kite mode
    pub vertical: f64,
}

impl Default for VelocityConfig {
    fn default() -> Self {
        Self {
            horizontal: 1.0,
            vertical: 1.0,
            activation_ticks: 0,
            chance: 1.0,
            water_check: false,
            kite_mode: None,
            rng: Arc::new(Mutex::new(fastrand::Rng::new())),
        }
    }
}

impl Default for KiteConfig {
    fn default() -> Self {
        Self {
            horizontal: 1.0,
            vertical: 1.0,
        }
    }
}

impl VelocityConfig {
    /// Create a new `VelocityConfig` with required multipliers.
    ///
    /// This constructor sets other fields to sensible defaults.
    pub fn new(horizontal: f64, vertical: f64) -> Self {
        Self {
            horizontal,
            vertical,
            activation_ticks: 0,
            chance: 1.0,
            water_check: false,
            kite_mode: None,
            rng: Arc::new(Mutex::new(fastrand::Rng::new())),
        }
    }

    /// Set activation ticks (clamped to 0..=10).
    pub fn activation_ticks(mut self, ticks: u8) -> Self {
        self.activation_ticks = ticks.min(10);
        self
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

    /// Enable or disable the water-only check.
    pub fn water_check(mut self, water_only: bool) -> Self {
        self.water_check = water_only;
        self
    }

    /// Replace the RNG used by this config. Useful for deterministic testing.
    pub fn rng(mut self, rng: Arc<Mutex<Rng>>) -> Self {
        self.rng = rng;
        self
    }

    /// Attach a `KiteConfig` to this `VelocityConfig`.
    pub fn kite(mut self, kite: KiteConfig) -> Self {
        self.kite_mode = Some(kite);
        self
    }

    /// Attach kite config by values for convenience.
    pub fn kite_vals(self, horizontal: f64, vertical: f64) -> Self {
        self.kite(KiteConfig { horizontal, vertical })
    }

    /// Get effective multipliers, taking kite mode into account.
    ///
    /// If `kite == true` and a kite config is attached, returns kite multipliers.
    /// Otherwise returns the base multipliers.
    pub fn effective_multipliers(&self, kite: bool) -> (f64, f64) {
        if kite {
            if let Some(kite_cfg) = &self.kite_mode {
                return (kite_cfg.horizontal, kite_cfg.vertical);
            }
        }
        (self.horizontal, self.vertical)
    }
}
