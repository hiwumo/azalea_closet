//! An example using the Fakelag module.
//!
//! Spawns a fakelag proxy, connects the bot through it, then uses
//! hold/release to buffer outgoing packets during combat.
//!
//! Control the bot by saying "start" or "stop" in chat.

mod common;

use azalea::prelude::*;
use azalea::{ Client, chat::ChatPacket, entity::{ Dead, LocalEntity, Position } };
use azalea_closet::fakelag::{ Fakelag, FakelagExt, FakelagHandle };

use crate::bevy_ecs::prelude::*;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Default, Clone, Component)]
pub struct FakelagState {
    pub attacking: Arc<Mutex<bool>>,
    pub handle: Arc<Mutex<Option<FakelagHandle>>>,
}

#[tokio::main]
async fn main() -> AppExit {
    let account = Account::offline("bot");
    // 1. Bind a fakelag proxy in front of the server.
    let fakelag = Fakelag::bind("localhost").await.expect("failed to bind fakelag proxy");
    let proxy_addr = fakelag.addr();
    let handle = fakelag.into_handle();

    // Store the handle so the event handler can access it.
    let state = FakelagState {
        attacking: Arc::new(Mutex::new(false)),
        handle: Arc::new(Mutex::new(Some(handle))),
    };

    // 2. Connect the bot through the proxy.
    ClientBuilder::new()
        .add_plugins(azalea_closet::ClosetPlugin)
        .set_handler(handle_event)
        .set_state(state)
        .start(account, proxy_addr.to_string().as_str()).await
}

async fn handle_event(
    bot: Client,
    event: azalea::Event,
    state: FakelagState
) -> anyhow::Result<()> {
    match event {
        azalea::Event::Init => {
            // 3. Attach the fakelag handle to the bot's ECS entity.
            if let Some(handle) = state.handle.lock().take() {
                bot.set_fakelag(handle)?;
            }
            Ok(())
        }
        azalea::Event::Chat(m) => handle_chat(bot, m, state),
        azalea::Event::Tick => handle_tick(bot, state).await,
        _ => Ok(()),
    }
}

fn handle_chat(bot: Client, chat_packet: ChatPacket, state: FakelagState) -> anyhow::Result<()> {
    if let Some(sender) = chat_packet.sender() {
        if sender != bot.username() {
            match &chat_packet.content()[..] {
                "start" => {
                    *state.attacking.lock() = true;
                }
                "stop" => {
                    *state.attacking.lock() = false;
                    // Make sure we're not left in a holding state.
                    let _ = bot.fakelag_release();
                    bot.walk(azalea::WalkDirection::None);
                }
                _ => {}
            }
        }
    }
    Ok(())
}

async fn handle_tick(bot: Client, state: FakelagState) -> anyhow::Result<()> {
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
            distance < 100.0
        })
    {
        nearest.look_at();
        bot.sprint(azalea::SprintDirection::Forward);

        let distance = bot_position.distance_to(nearest.eye_position());

        if distance <= 6.0 && distance > 3.0 {
            // Start buffering packets.
            let _ = bot.fakelag_hold();
        }

        if distance <= 3.0 {
            // Release buffered packets and attack.
            let _ = bot.fakelag_release();
            nearest.attack();
        }
    }

    Ok(())
}
