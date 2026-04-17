//! Fakelag: Blink Mode
//!
//! Periodically holds packets for HOLD_DURATION_MS, then releases them,
//! in a repeating cycle. Creates a "blink" / teleport effect.
//!
//! Say "start" or "stop" in chat to toggle combat.

mod common;

use azalea::prelude::*;
use azalea::{ Client, chat::ChatPacket, entity::{ Dead, LocalEntity, Position } };
use azalea_closet::fakelag::{ Fakelag, FakelagExt, FakelagHandle };

use crate::bevy_ecs::prelude::*;
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::Instant;

// Parameters --

/// Server to connect to
const SERVER: &str = "localhost:25565";

/// Bot username
const USERNAME: &str = "bot";

/// Full cycle period in ms. One cycle = hold + release
const CYCLE_PERIOD_MS: u64 = 1000;

/// How long to hold within each cycle (ms)
/// The remaining time (CYCLE_PERIOD_MS - HOLD_DURATION_MS) is the release window
const HOLD_DURATION_MS: u64 = 500;

/// Reach distance for attacking (blocks)
const ATTACK_REACH: f64 = 3.0;

/// Search radius for finding targets (blocks)
const SEARCH_RADIUS: f64 = 100.0;

// --

#[derive(Clone, Component)]
pub struct State {
    pub attacking: Arc<Mutex<bool>>,
    pub handle: Arc<Mutex<Option<FakelagHandle>>>,
    pub cycle_start: Arc<Mutex<Instant>>,
    pub is_holding: Arc<Mutex<bool>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            attacking: Arc::new(Mutex::new(false)),
            handle: Arc::new(Mutex::new(None)),
            cycle_start: Arc::new(Mutex::new(Instant::now())),
            is_holding: Arc::new(Mutex::new(false)),
        }
    }
}

#[tokio::main]
async fn main() -> AppExit {
    let account = Account::offline(USERNAME);
    let fakelag = Fakelag::bind(SERVER).await.expect("failed to bind fakelag proxy");
    let proxy_addr = fakelag.addr();
    let handle = fakelag.into_handle();

    let state = State {
        handle: Arc::new(Mutex::new(Some(handle))),
        ..Default::default()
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
                "[blink] cycle={CYCLE_PERIOD_MS}ms, hold={HOLD_DURATION_MS}ms, \
                 release={}ms",
                CYCLE_PERIOD_MS - HOLD_DURATION_MS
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
                    *state.cycle_start.lock() = Instant::now();
                    println!("[blink] combat started");
                }
                "stop" => {
                    *state.attacking.lock() = false;
                    *state.is_holding.lock() = false;
                    let _ = bot.fakelag_release();
                    bot.walk(azalea::WalkDirection::None);
                    println!("[blink] combat stopped");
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

    //  Blink cycle
    let elapsed_in_cycle = {
        let start = *state.cycle_start.lock();
        let elapsed = start.elapsed().as_millis() as u64;
        let in_cycle = elapsed % CYCLE_PERIOD_MS;
        in_cycle
    };

    let should_hold = elapsed_in_cycle < HOLD_DURATION_MS;
    let currently_holding = *state.is_holding.lock();

    if should_hold && !currently_holding {
        bot.fakelag_hold()?;
        *state.is_holding.lock() = true;
    } else if !should_hold && currently_holding {
        bot.fakelag_release()?;
        *state.is_holding.lock() = false;
    }

    //  Combat
    let bot_position = bot.eye_position();

    if
        let Some(nearest) = bot.nearest_entity_by::<
            &Position,
            (Without<LocalEntity>, Without<Dead>)
        >(|position: &Position| {
            let distance = bot_position.distance_to(**position);
            distance < SEARCH_RADIUS
        })
    {
        nearest.look_at();
        bot.sprint(azalea::SprintDirection::Forward);

        let distance = bot_position.distance_to(nearest.eye_position());
        if distance <= ATTACK_REACH {
            nearest.attack();
        }
    }

    Ok(())
}
