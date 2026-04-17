//! Fakelag: Constant Delay Mode
//!
//! Adds a random delay (within a range) to every outgoing packet.
//!
//! Say "start" or "stop" in chat to toggle combat.
//!
//! Run: cargo run --example fakelag_constant

mod common;

use azalea::prelude::*;
use azalea::{ Client, chat::ChatPacket, entity::{ Dead, LocalEntity, Position } };
use azalea_closet::fakelag::{
    BidirectionalFakelagConfig,
    Fakelag,
    FakelagConfig,
    FakelagExt,
    FakelagHandle,
};

use crate::bevy_ecs::prelude::*;
use parking_lot::Mutex;
use std::sync::Arc;

// Parameters

/// Server to connect to
const SERVER: &str = "localhost";

/// Bot username
const USERNAME: &str = "bot";

/// Minimum added delay in ms. The actual delay each packet sees is
/// randomly sampled from [DELAY_MIN_MS, DELAY_MAX_MS]
const DELAY_MIN_MS: u32 = 100;
const DELAY_MAX_MS: u32 = 250;

/// Reach distance for attacking (blocks)
const ATTACK_REACH: f64 = 3.0;

/// Search radius for finding targets (blocks)
const SEARCH_RADIUS: f64 = 100.0;

// --

#[derive(Default, Clone, Component)]
pub struct State {
    pub attacking: Arc<Mutex<bool>>,
    pub handle: Arc<Mutex<Option<FakelagHandle>>>,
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

            // Apply constant delay config immediately.
            let base = (DELAY_MIN_MS + DELAY_MAX_MS) / 2;
            let jitter = (DELAY_MAX_MS - DELAY_MIN_MS) / 2;
            bot.fakelag_set_config(BidirectionalFakelagConfig {
                upstream: FakelagConfig::new().latency_ms(base).jitter_ms(jitter),
                downstream: FakelagConfig::passthrough(),
            })?;

            println!(
                "[constant] delay range: {}–{}ms (base={base}, jitter=±{jitter})",
                DELAY_MIN_MS,
                DELAY_MAX_MS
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
                    println!("[constant] combat started");
                }
                "stop" => {
                    *state.attacking.lock() = false;
                    bot.walk(azalea::WalkDirection::None);
                    println!("[constant] combat stopped");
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
