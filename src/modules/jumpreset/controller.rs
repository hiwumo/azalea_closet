use tracing::*;

use crate::modules::jumpreset::config::JumpResetConfig;
use crate::modules::jumpreset::context::JumpResetContext;
use crate::modules::jumpreset::predictor::{ predict, Prediction };
use crate::modules::jumpreset::sensor::sense;

/// Internal phase of the jump reset controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JRPhase {
    /// Waiting for the next opportunity.
    #[default]
    Idle,
    /// A jump has been scheduled at a specific tick.
    Armed,
    /// The jump was executed this tick, release next tick.
    Execute,
    /// Waiting to land before becoming idle again.
    Cooldown,
}

/// Action the caller should apply to player input after calling
/// [`JumpResetController::tick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpResetAction {
    /// No action needed.
    None,
    /// Press jump for exactly this tick.
    Jump,
}

/// Tick-driven jump reset controller.
///
/// # Usage
///
/// ```rust,ignore
/// let mut jr = JumpResetController::new(JumpResetConfig::new().chance(80).accuracy(60));
///
/// // Every game tick, build a JumpResetContext from the ECS and call:
/// match jr.tick(&ctx) {
///     JumpResetAction::Jump => { /* set input.jump = true for this tick only */ }
///     JumpResetAction::None => {}
/// }
/// ```
#[derive(Debug, Clone)]
pub struct JumpResetController {
    config: JumpResetConfig,
    phase: JRPhase,
    trigger_tick: u64,
    /// Track the last tick we were in combat so we can ignore non-combat damage.
    last_combat_tick: u64,
}

impl Default for JumpResetController {
    fn default() -> Self {
        Self::new(JumpResetConfig::default())
    }
}

impl JumpResetController {
    /// Create a new controller with the given configuration.
    pub fn new(config: JumpResetConfig) -> Self {
        Self {
            config,
            phase: JRPhase::Idle,
            trigger_tick: 0,
            last_combat_tick: 0,
        }
    }

    /// Returns the current phase.
    pub fn phase(&self) -> JRPhase {
        self.phase
    }

    /// Returns `true` when the controller is idle and ready.
    pub fn is_idle(&self) -> bool {
        self.phase == JRPhase::Idle
    }

    /// Advance the controller by one game tick and return the action.
    ///
    /// Must be called exactly once per game tick.
    pub fn tick(&mut self, ctx: &JumpResetContext) -> JumpResetAction {
        // Sensor
        let sensor = sense(ctx, self.config.max_range);

        if !sensor.valid_combat {
            // No valid target stay idle but don't reset an armed state
            // unless we've been out of combat for a while.
            if self.phase == JRPhase::Armed && ctx.tick.saturating_sub(self.last_combat_tick) > 10 {
                trace!("jumpreset: target lost, resetting from Armed");
                self.phase = JRPhase::Idle;
            }
            return JumpResetAction::None;
        }

        self.last_combat_tick = ctx.tick;

        // Ignore damage without recent enemy interaction
        if sensor.hurt_confirmed && !sensor.recent_swing && !sensor.target_facing_us {
            trace!("jumpreset: hurt without enemy interaction, ignoring");
            return JumpResetAction::None;
        }

        // State machine
        match self.phase {
            JRPhase::Idle => {
                // Predictor
                let prediction = predict(ctx, &sensor);

                // Decision
                if self.should_attempt(prediction) {
                    let jitter = self.sample_jitter();
                    let raw = (ctx.tick as i64) + (prediction.eta_ticks as i64) + jitter;
                    self.trigger_tick = raw.max(ctx.tick as i64) as u64;

                    trace!(
                        "jumpreset: armed at tick {} (eta={}, jitter={})",
                        self.trigger_tick,
                        prediction.eta_ticks,
                        jitter
                    );
                    self.phase = JRPhase::Armed;
                }

                JumpResetAction::None
            }

            JRPhase::Armed => {
                // Abort if we left the ground (e.g knocked off an edge).
                if !ctx.local.on_ground {
                    trace!("jumpreset: lost ground while armed, aborting");
                    self.phase = JRPhase::Cooldown;
                    return JumpResetAction::None;
                }

                if ctx.tick >= self.trigger_tick {
                    trace!("jumpreset: executing jump at tick {}", ctx.tick);
                    self.phase = JRPhase::Execute;
                    JumpResetAction::Jump
                } else {
                    JumpResetAction::None
                }
            }

            JRPhase::Execute => {
                // One tick only immediately transition to cooldown.
                self.phase = JRPhase::Cooldown;
                JumpResetAction::None
            }

            JRPhase::Cooldown => {
                if ctx.local.on_ground {
                    trace!("jumpreset: landed, returning to idle");
                    self.phase = JRPhase::Idle;
                }
                JumpResetAction::None
            }
        }
    }

    /// Reset the controller to Idle, aborting any in-progress sequence.
    pub fn reset(&mut self) {
        self.phase = JRPhase::Idle;
        self.trigger_tick = 0;
    }

    /// Replace the configuration. Also resets the controller.
    pub fn set_config(&mut self, config: JumpResetConfig) {
        self.config = config;
        self.reset();
    }

    /// Borrow the current configuration.
    pub fn config(&self) -> &JumpResetConfig {
        &self.config
    }

    // internals

    fn should_attempt(&self, pred: Prediction) -> bool {
        let mut rng = self.config.rng.lock();

        // Intentional failure for realism.
        if rng.u8(0..100) < self.config.fail_rate {
            trace!("jumpreset: intentional miss (fail_rate)");
            return false;
        }

        // Chance gate.
        if rng.u8(0..100) >= self.config.chance {
            return false;
        }

        // Accuracy gate.
        pred.confidence >= self.config.accuracy
    }

    fn sample_jitter(&self) -> i64 {
        if self.config.timing_jitter == 0 {
            return 0;
        }
        let j = self.config.timing_jitter as i64;
        let mut rng = self.config.rng.lock();
        rng.i64(-j..=j)
    }
}
