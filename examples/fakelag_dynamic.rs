//! Fakelag: Dynamic Mode
//!
//! Throttles outgoing packets based on combat proximity, then releases
//! on one of three conditions:
//!   1. The bot attacks the target.
//!   2. The hold has lasted longer than HOLD_TIMEOUT_MS.
//!   3. The bot's movement momentum is facing away from the target (or near zero).
//!
//! Throttling never activates if momentum is facing away from the target
//! or is close to zero.
//!
//! This is a basic but effective implementation.
//!
//! Say "start" or "stop" in chat to toggle combat.
//!
//! Run: cargo run --example fakelag_dynamic

mod common;

use azalea::prelude::*;
use azalea::{ Vec3, Client, chat::ChatPacket, entity::{ Dead, LocalEntity, Physics, Position } };
use azalea_closet::fakelag::{ Fakelag, FakelagExt, FakelagHandle };

use crate::bevy_ecs::prelude::*;
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::Instant;

/// Server to connect to
const SERVER: &str = "localhost:25565";

/// Bot username
const USERNAME: &str = "bot";

/// Distance (blocks) at which throttling activates
const THROTTLE_RANGE: f64 = 5.0;

/// Distance (blocks) for melee attack
const ATTACK_REACH: f64 = 3.0;

/// Maximum time (ms) to hold before force-releasing
const HOLD_TIMEOUT_MS: u64 = 1000;

/// Minimum horizontal speed (blocks/tick) to count as "moving"
/// Below this the bot is considered stationary and won't throttle
const MIN_MOVEMENT_SPEED: f64 = 0.03;

/// Search radius for finding targets (blocks)
const SEARCH_RADIUS: f64 = 100.0;

#[derive(Default, Clone, Component)]
pub struct State {
    pub attacking: Arc<Mutex<bool>>,
    pub handle: Arc<Mutex<Option<FakelagHandle>>>,
    pub holding_since: Arc<Mutex<Option<Instant>>>,
}

#[tokio::main]
async fn main() -> AppExit {
    let account = Account::offline(USERNAME);
    let fakelag = Fakelag::bind(SERVER).await.expect("failed to bind fakelag proxy");
    let proxy_addr = fakelag.addr();
    let handle = fakelag.into_handle();

    let state = State {
        attacking: Arc::new(Mutex::new(false)),
        handle: Arc::new(Mutex::new(Some(handle))),
        holding_since: Arc::new(Mutex::new(None)),
    };

    ClientBuilder::new()
        .add_plugins(azalea_closet::ClosetPlugin)
        .set_handler(handle_event)
        .set_state(state)
        .start(account, proxy_addr.to_string().as_str()).await
}

async fn handle_event(bot: Client, event: azalea::Event, state: State) -> anyhow::Result<()> {
    match event {
        azalea::Event::Init => {
            if let Some(handle) = state.handle.lock().take() {
                bot.set_fakelag(handle)?;
            }
            println!(
                "[dynamic] throttle_range={THROTTLE_RANGE}b, attack_reach={ATTACK_REACH}b, \
                 timeout={HOLD_TIMEOUT_MS}ms, min_speed={MIN_MOVEMENT_SPEED}"
            );
            Ok(())
        }
        azalea::Event::Chat(m) => handle_chat(bot, m, state),
        azalea::Event::Tick => handle_tick(bot, state).await,
        _ => Ok(()),
    }
}

fn handle_chat(bot: Client, chat_packet: ChatPacket, state: State) -> anyhow::Result<()> {
    if let Some(sender) = chat_packet.sender() {
        if sender != bot.username() {
            match &chat_packet.content()[..] {
                "start" => {
                    *state.attacking.lock() = true;
                    println!("[dynamic] combat started");
                }
                "stop" => {
                    *state.attacking.lock() = false;
                    *state.holding_since.lock() = None;
                    let _ = bot.fakelag_release();
                    bot.walk(azalea::WalkDirection::None);
                    println!("[dynamic] combat stopped");
                }
                _ => {}
            }
        }
    }
    Ok(())
}

async fn handle_tick(bot: Client, state: State) -> anyhow::Result<()> {
    if !*state.attacking.lock() {
        return Ok(());
    }

    let bot_position = bot.eye_position();

    // Read bot velocity from ECS
    let bot_velocity = {
        let ecs = bot.ecs.read();
        ecs.get_entity(bot.entity)
            .ok()
            .and_then(|e| e.get::<Physics>().map(|p| p.velocity))
            .unwrap_or(Vec3::ZERO)
    };
    let horizontal_speed = (
        bot_velocity.x * bot_velocity.x +
        bot_velocity.z * bot_velocity.z
    ).sqrt();

    let nearest = bot.nearest_entity_by::<&Position, (Without<LocalEntity>, Without<Dead>)>(
        |position: &Position| {
            let distance = bot_position.distance_to(**position);
            distance < SEARCH_RADIUS
        }
    );

    let Some(nearest) = nearest else {
        // No target make sure we're not stuck holding.
        release_if_holding(&bot, &state);
        return Ok(());
    };

    nearest.look_at();
    bot.sprint(azalea::SprintDirection::Forward);

    let target_pos = nearest.eye_position();
    let distance = bot_position.distance_to(target_pos);

    // Direction from bot toward target (horizontal)
    let dx = target_pos.x - bot_position.x;
    let dz = target_pos.z - bot_position.z;
    let target_dir_mag = (dx * dx + dz * dz).sqrt();

    // Dot product of movement velocity and direction to target
    // Positive = moving toward target, negative = moving away
    let moving_toward_target = if target_dir_mag > 1e-6 && horizontal_speed > MIN_MOVEMENT_SPEED {
        let dot = (bot_velocity.x * dx) / target_dir_mag + (bot_velocity.z * dz) / target_dir_mag;
        dot > 0.0
    } else {
        false
    };

    let is_holding = state.holding_since.lock().is_some();

    // Release conditions
    if is_holding {
        let should_release = {
            // Hold timeout expired
            let timed_out = state.holding_since
                .lock()
                .map(|since| (since.elapsed().as_millis() as u64) >= HOLD_TIMEOUT_MS)
                .unwrap_or(false);

            // Moving away from target (or nearly stationary)
            let drifting_away = !moving_toward_target;

            timed_out || drifting_away
        };

        if should_release {
            release_if_holding(&bot, &state);
        }
    }

    // Attack (also triggers release)
    if distance <= ATTACK_REACH {
        if is_holding {
            release_if_holding(&bot, &state);
        }
        nearest.attack();
        return Ok(());
    }

    // Throttle activation
    let is_holding = state.holding_since.lock().is_some();
    if !is_holding && distance <= THROTTLE_RANGE && distance > ATTACK_REACH {
        // Only throttle if actively moving toward the target.
        if moving_toward_target && horizontal_speed > MIN_MOVEMENT_SPEED {
            println!("[dynamic] hold distance={distance:.1}, speed={horizontal_speed:.3}");
            bot.fakelag_hold()?;
            *state.holding_since.lock() = Some(Instant::now());
        }
    }

    Ok(())
}

fn release_if_holding(bot: &Client, state: &State) {
    let was_holding = state.holding_since.lock().take().is_some();
    if was_holding {
        println!("[dynamic] release");
        let _ = bot.fakelag_release();
    }
}
