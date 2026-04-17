//! Predictive jump reset controller.
//!
//! Implements the jump reset PvP technique: jumping just before taking a hit
//! so the bot is airborne when knockback is applied, resulting in reduced
//! horizontal knockback. The controller uses a sensor/predictor/decision
//! pipeline to estimate when an incoming hit is likely and schedules the jump
//! accordingly.
//!
//! Like the W-tap controller, this is not an ECS system. You own the
//! [`JumpResetController`] in your combat loop, build a [`JumpResetContext`]
//! each tick from ECS data, and call [`tick`](JumpResetController::tick) to
//! get the [`JumpResetAction`].
//!
//! # Warning
//!
//! The predictor relies on the target's arm swing animation and facing
//! direction, which are only available if the target entity is within tracking
//! range. If the server culls entity data at long range, predictions will be
//! inaccurate.
//!
//! Jump resets are most effective in 1v1 scenarios. In group fights, the
//! controller may trigger jumps based on one opponent's signals while a
//! different opponent lands the hit, making the timing wrong.
//!
//! Setting `accuracy` too low will cause the bot to jump on weak signals,
//! wasting jumps. Setting it too high will cause it to rarely trigger.
//! The default of 60 is a reasonable middle ground.
//!
//! # Parameters
//!
//! - Chance: probability of attempting a jump reset when
//!   conditions are met.
//! - Accuracy: minimum prediction confidence required to
//!   trigger. Higher values require stronger signals.
//! - Max range: maximum distance for the sensor to consider combat valid.
//! - Fail rate: percentage chance to intentionally skip even
//!   on a good read, making the bot look more human.
//! - Timing jitter: random ticks added or subtracted from the
//!   trigger tick for anti-detection.
//!
//! # Example
//!
//! ```rust,ignore
//! let mut jr = JumpResetController::new(
//!     JumpResetConfig::new()
//!         .chance(80)
//!         .accuracy(60)
//!         .fail_rate(5)
//!         .timing_jitter(1),
//! );
//!
//! // Every game tick:
//! match jr.tick(&ctx) {
//!     JumpResetAction::Jump => { /* set jump input for this tick */ }
//!     JumpResetAction::None => {}
//! }
//! ```

mod config;
mod context;
mod controller;
mod predictor;
mod sensor;

pub use config::JumpResetConfig;
pub use context::{ JumpResetContext, LocalState, TargetState };
pub use controller::{ JRPhase, JumpResetAction, JumpResetController };
