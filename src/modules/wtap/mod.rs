//! W-tap sprint cancellation controller.
//!
//! Implements the W-tap PvP technique: briefly cancelling sprint on hit so the
//! next attack applies full sprint knockback again. This is driven by a small
//! tick-based state machine (`Idle -> Release -> ReSprint -> Idle`) that you
//! advance each game tick.
//!
//! The controller is not an ECS system. You own the [`WTapController`] in your
//! combat loop, call [`notify_attack`](WTapController::notify_attack) when an
//! attack lands, and call [`tick`](WTapController::tick) every game tick to get
//! the [`WTapAction`] you should apply to the bot's movement.
//!
//! # Warning
//!
//! You must call `tick()` exactly once per game tick. Calling it more than once
//! per tick will burn through the release/resprint phases too quickly, and
//! calling it less often will stretch them out. Either case will produce
//! unreliable knockback.
//!
//! If `release_ticks` is too high, the bot will visibly stop moving for several
//! ticks.
//!
//! # Parameters
//!
//! - Release ticks: how many ticks sprint is cancelled after an
//!   attack. `1` is the standard value for a single-tick W-tap.
//! - Resprint ticks: how many ticks to wait before resprinting
//!   after the release phase ends. `0` resprints immediately.
//! - Full release: if `true`, the bot stops pressing W entirely during the
//!   release phase. If `false`, it walks forward without sprinting.
//!
//! # Example
//!
//! ```rust,ignore
//! let mut wtap = WTapController::new(WTapConfig::new().release_ticks(1));
//!
//! // When an attack lands:
//! wtap.notify_attack();
//!
//! // Every game tick:
//! match wtap.tick() {
//!     WTapAction::StopSprint { full_release } => { /* walk or stop */ }
//!     WTapAction::StartSprint                 => { /* sprint forward */ }
//!     WTapAction::None                        => { /* keep current state */ }
//! }
//! ```

mod config;

pub use config::WTapConfig;

use tracing::*;

/// Internal phase of the W-tap state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WTapPhase {
    #[default]
    Idle,
    /// Sprint has been cancelled
    Release,
    /// Release finished
    ReSprint,
}

/// Movement command emitted by the controller each tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WTapAction {
    None,
    StopSprint {
        full_release: bool,
    },
    StartSprint,
}

/// Tick-driven W-tap controller.
///
/// Implements a small state machine: `Idle → Release → ReSprint → Idle`.
///
/// # Usage
///
/// ```rust,ignore
/// let mut wtap = WTapController::new(WTapConfig::new().release_ticks(1));
///
/// // In your combat loop, when an attack lands:
/// wtap.notify_attack();
///
/// // Every game tick:
/// match wtap.tick() {
///     WTapAction::StopSprint { full_release } => { /* walk or stop */ }
///     WTapAction::StartSprint                 => { /* sprint forward */ }
///     WTapAction::None                        => { /* keep doing what you were doing */ }
/// }
/// ```
#[derive(Debug, Clone, Default)]
pub struct WTapController {
    config: WTapConfig,
    phase: WTapPhase,
    ticks_remaining: u32,
}

impl WTapController {
    /// Create a new controller with the given configuration.
    pub fn new(config: WTapConfig) -> Self {
        Self {
            config,
            phase: WTapPhase::Idle,
            ticks_remaining: 0,
        }
    }

    /// Returns the current phase.
    pub fn phase(&self) -> WTapPhase {
        self.phase
    }

    /// Returns `true` when the controller is idle and ready for a new trigger.
    pub fn is_idle(&self) -> bool {
        self.phase == WTapPhase::Idle
    }

    /// Notify the controller that an attack just occurred.
    ///
    /// If the controller is already mid-sequence, the call is ignored to
    /// prevent overlapping W-taps.
    pub fn notify_attack(&mut self) {
        if self.phase != WTapPhase::Idle {
            trace!("wtap: ignoring attack, already in {:?}", self.phase);
            return;
        }

        trace!("wtap: attack registered, entering Release phase");
        self.phase = WTapPhase::Release;
        self.ticks_remaining = self.config.release_ticks;
    }

    /// Advance the state machine by one game tick and return the action the
    /// caller should apply this tick.
    ///
    /// Must be called exactly once per game tick.
    pub fn tick(&mut self) -> WTapAction {
        match self.phase {
            WTapPhase::Idle => WTapAction::None,

            WTapPhase::Release => {
                self.ticks_remaining -= 1;
                if self.ticks_remaining == 0 {
                    // Transition to ReSprint (or straight to Idle if resprint_ticks == 0).
                    if self.config.resprint_ticks == 0 {
                        trace!("wtap: release done, resprinting immediately");
                        self.phase = WTapPhase::Idle;
                        return WTapAction::StartSprint;
                    }
                    trace!("wtap: release done, entering ReSprint phase");
                    self.phase = WTapPhase::ReSprint;
                    self.ticks_remaining = self.config.resprint_ticks;
                }
                WTapAction::StopSprint {
                    full_release: self.config.full_release,
                }
            }

            WTapPhase::ReSprint => {
                self.ticks_remaining -= 1;
                if self.ticks_remaining == 0 {
                    trace!("wtap: resprint done, returning to Idle");
                    self.phase = WTapPhase::Idle;
                    WTapAction::StartSprint
                } else {
                    // Keep sprint off.
                    WTapAction::StopSprint {
                        full_release: self.config.full_release,
                    }
                }
            }
        }
    }

    /// Reset the controller to Idle, aborting any in-progress sequence.
    pub fn reset(&mut self) {
        self.phase = WTapPhase::Idle;
        self.ticks_remaining = 0;
    }

    /// Replace the configuration. Also resets the controller to Idle.
    pub fn set_config(&mut self, config: WTapConfig) {
        self.config = config;
        self.reset();
    }

    /// Borrow the current configuration.
    pub fn config(&self) -> &WTapConfig {
        &self.config
    }
}
