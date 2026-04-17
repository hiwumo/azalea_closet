//! CPS (clicks-per-second) rate limiter for attacks.
//!
//! Limits outgoing attacks using a token bucket with periodic CPS resampling
//! and a minimum inter-attack gap. The limiter is an ECS system that
//! intercepts queued attacks before they reach the server. Attacks that exceed
//! the rate limit are silently dropped.
//!
//! The CPS value is not fixed. A new value is sampled from the configured
//! range at random intervals, producing a natural-looking fluctuation rather
//! than a perfectly steady click rate.
//!
//! # Warning
//!
//! The limiter only intercepts attacks queued through Azalea's
//! [`AttackQueued`](azalea::attack::AttackQueued) component. If you write
//! attack packets directly (bypassing the ECS attack flow), the limiter will
//! not see them.
//!
//! Using `CapacityMode::Buffered` or a wide `Adaptive` burst window lets the
//! bot fire several attacks in rapid succession after a period of not
//! attacking. `CapacityMode::Strict` avoids this by capping the bucket to 1 token.
//!
//! # Parameters
//!
//! - CPS range: the range from which CPS values are sampled
//! - Capacity mode: controls the token bucket size.
//!   - `Strict`: capacity is always 1 (no burst).
//!   - `Adaptive { burst_window }`: capacity = CPS * burst_window seconds.
//!   - `Buffered`: fixed capacity of 3 (small bursts allowed).
//! - Resample interval: how often a new CPS is sampled, randomized within this range.
//!
//! # Example
//!
//! ```rust,ignore
//! use azalea_closet::cps::{CpsConfig, CapacityMode};
//! use std::time::Duration;
//!
//! let config = CpsConfig::new(12.0, 16.0)
//!     .capacity_mode(CapacityMode::Strict)
//!     .resample_interval(Duration::from_millis(300), Duration::from_millis(800));
//!
//! bot.set_cps(config)?;
//! ```

mod config;

pub use config::{ CapacityMode, CpsConfig };

use std::sync::Arc;
use std::time::{ Duration, Instant };

use azalea::attack::AttackQueued;
use azalea::ecs::prelude::*;
use azalea::prelude::*;
use fastrand::Rng;
use parking_lot::Mutex;
use tracing::*;

use crate::error::ClosetError;

/// ECS component that rate-limits attacks using a token bucket with
/// periodic CPS resampling and a minimum inter-attack gap.
#[derive(Component, Clone)]
pub struct CpsLimiter {
    // CPS range
    min_cps: f64,
    max_cps: f64,

    // Token bucket
    tokens: f64,
    capacity: f64,
    last_refill_at: Instant,
    current_cps: f64,

    // Minimum gap
    current_gap_secs: f64,
    last_attack_at: Option<Instant>,

    // Resampling
    next_resample_at: Instant,
    resample_min: Duration,
    resample_max: Duration,

    // Capacity mode
    capacity_mode: CapacityMode,

    // RNG
    rng: Arc<Mutex<Rng>>,
}

impl CpsLimiter {
    /// Build a limiter from a validated [`CpsConfig`].
    fn from_config(config: &CpsConfig) -> Self {
        let now = Instant::now();
        let mut rng = config.rng.lock();

        let current_cps = sample_cps(&mut rng, config.min_cps, config.max_cps);
        let capacity = compute_capacity(&config.capacity_mode, current_cps);
        let next_resample_at =
            now + sample_resample_delay(&mut rng, config.resample_min, config.resample_max);

        Self {
            min_cps: config.min_cps,
            max_cps: config.max_cps,
            tokens: capacity,
            capacity,
            last_refill_at: now,
            current_cps,
            current_gap_secs: 1.0 / current_cps,
            last_attack_at: None,
            next_resample_at,
            resample_min: config.resample_min,
            resample_max: config.resample_max,
            capacity_mode: config.capacity_mode.clone(),
            rng: config.rng.clone(),
        }
    }

    /// Check whether an attack is allowed right now.
    ///
    /// If allowed, consumes one token and records the attack time.
    /// Call this before writing an [`AttackEvent`](azalea::attack::AttackEvent)!!
    pub fn allow_attack(&mut self) -> bool {
        let now = Instant::now();

        self.resample_if_needed(now);
        self.refill(now);

        // Minimum gap check.
        if let Some(last) = self.last_attack_at {
            if now.duration_since(last).as_secs_f64() < self.current_gap_secs {
                trace!(
                    "cps limiter: denied (gap {:.4}s < {:.4}s)",
                    now.duration_since(last).as_secs_f64(),
                    self.current_gap_secs
                );
                return false;
            }
        }

        // Token check.
        if self.tokens < 1.0 {
            trace!("cps limiter: denied (tokens {:.2} < 1.0)", self.tokens);
            return false;
        }

        // Consume token and record time.
        self.tokens -= 1.0;
        self.last_attack_at = Some(now);
        trace!("cps limiter: allowed (tokens {:.2}, cps {:.1})", self.tokens, self.current_cps);
        true
    }

    /// Returns the currently sampled CPS value.
    pub fn current_cps(&self) -> f64 {
        self.current_cps
    }

    /// Returns remaining tokens in the bucket.
    pub fn tokens(&self) -> f64 {
        self.tokens
    }

    /// Returns the bucket capacity.
    pub fn capacity(&self) -> f64 {
        self.capacity
    }

    // internals

    fn refill(&mut self, now: Instant) {
        let elapsed = now.duration_since(self.last_refill_at).as_secs_f64();
        self.tokens = (self.tokens + elapsed * self.current_cps).min(self.capacity);
        self.last_refill_at = now;
    }

    fn resample_if_needed(&mut self, now: Instant) {
        if now < self.next_resample_at {
            return;
        }

        let mut rng = self.rng.lock();
        self.current_cps = sample_cps(&mut rng, self.min_cps, self.max_cps);
        self.current_gap_secs = 1.0 / self.current_cps;
        self.capacity = compute_capacity(&self.capacity_mode, self.current_cps);
        // Clamp tokens to new capacity.
        self.tokens = self.tokens.min(self.capacity);
        self.next_resample_at =
            now + sample_resample_delay(&mut rng, self.resample_min, self.resample_max);

        debug!(
            "cps limiter: resampled cps={:.1}, gap={:.4}s, capacity={:.2}",
            self.current_cps,
            self.current_gap_secs,
            self.capacity
        );
    }
}

/// Manage the client's CPS limiter.
pub trait CpsExt {
    /// Attach a CPS limiter to the bot.
    fn set_cps(&self, config: CpsConfig) -> Result<(), ClosetError>;

    /// Remove the CPS limiter from the bot.
    fn remove_cps(&self) -> Result<(), ClosetError>;
}

impl CpsExt for azalea::Client {
    fn set_cps(&self, config: CpsConfig) -> Result<(), ClosetError> {
        info!(
            "setting cps limiter: {:.1}–{:.1} cps, mode={:?}",
            config.min_cps,
            config.max_cps,
            config.capacity_mode
        );

        let limiter = CpsLimiter::from_config(&config);

        let mut ecs = self.ecs.write();
        if let Ok(mut entity_mut) = ecs.get_entity_mut(self.entity) {
            entity_mut.insert(limiter);
            Ok(())
        } else {
            Err(ClosetError::EntityMissing {
                entity: self.entity,
            })
        }
    }

    fn remove_cps(&self) -> Result<(), ClosetError> {
        info!("removing cps limiter");

        let mut ecs = self.ecs.write();
        if let Ok(mut entity_mut) = ecs.get_entity_mut(self.entity) {
            entity_mut.remove::<CpsLimiter>();
            Ok(())
        } else {
            Err(ClosetError::EntityMissing {
                entity: self.entity,
            })
        }
    }
}

/// System that intercepts queued attacks and removes them when the CPS
/// limiter denies. Runs each [`GameTick`] before azalea's
/// `handle_attack_queued`, so only attacks that pass the rate limit
/// actually reach the server.
pub fn enforce_cps_limit(
    mut commands: Commands,
    mut query: Query<(Entity, &AttackQueued, &mut CpsLimiter)>
) {
    for (entity, _attack, mut limiter) in query.iter_mut() {
        if !limiter.allow_attack() {
            debug!("cps limiter: removing queued attack for {entity:?}");
            commands.entity(entity).remove::<AttackQueued>();
        }
    }
}

// free helpers

fn sample_cps(rng: &mut Rng, min: f64, max: f64) -> f64 {
    if (max - min).abs() < f64::EPSILON { min } else { rng.f64() * (max - min) + min }
}

fn sample_resample_delay(rng: &mut Rng, min: Duration, max: Duration) -> Duration {
    let min_ms = min.as_millis() as u64;
    let max_ms = max.as_millis() as u64;
    if max_ms <= min_ms {
        min
    } else {
        Duration::from_millis(rng.u64(min_ms..=max_ms))
    }
}

fn compute_capacity(mode: &CapacityMode, cps: f64) -> f64 {
    match mode {
        CapacityMode::Strict => 1.0,
        CapacityMode::Adaptive { burst_window } => cps * burst_window,
        CapacityMode::Buffered => 3.0,
    }
}
