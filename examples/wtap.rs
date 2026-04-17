//! An example using the W-tap module.
//!
//! The bot sprints toward the nearest player and attacks. After each hit,
//! the WTapController briefly cancels sprint so the next hit deals more
//! knockback (simulating a classic W-tap).
//!
//! Control the bot by saying "start" or "stop" in chat.

mod common;

use azalea::prelude::*;
use azalea::{Client, chat::ChatPacket, entity::{Dead, LocalEntity, Position}};
use azalea_closet::wtap::{WTapAction, WTapConfig, WTapController};
use parking_lot::Mutex;
use std::sync::Arc;

use crate::bevy_ecs::prelude::*;

#[derive(Default, Clone, Component)]
pub struct State {
    pub attacking: Arc<Mutex<bool>>,
    pub wtap: Arc<Mutex<WTapController>>,
}

#[tokio::main]
async fn main() -> AppExit {
    let account = Account::offline("bot");

    ClientBuilder::new()
        .add_plugins(azalea_closet::ClosetPlugin)
        .set_handler(handle)
        .start(account, "localhost")
        .await
}

async fn handle(bot: Client, event: azalea::Event, state: State) -> anyhow::Result<()> {
    match event {
        azalea::Event::Chat(m) => handle_chat(bot, m, state),
        azalea::Event::Tick => handle_tick(bot, state),
        _ => Ok(()),
    }
}

fn handle_chat(bot: Client, chat_packet: ChatPacket, state: State) -> anyhow::Result<()> {
    if let Some(sender) = chat_packet.sender() {
        if sender != bot.username() {
            match &chat_packet.content()[..] {
                "start" => {
                    *state.attacking.lock() = true;

                    // Configure W-tap: 1 tick release, walk forward (no full release).
                    let config = WTapConfig::new()
                        .release_ticks(1)
                        .resprint_ticks(0)
                        .full_release(false);

                    state.wtap.lock().set_config(config);
                }
                "stop" => {
                    *state.attacking.lock() = false;
                    state.wtap.lock().reset();
                    bot.walk(azalea::WalkDirection::None);
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn handle_tick(bot: Client, state: State) -> anyhow::Result<()> {
    if !*state.attacking.lock() {
        return Ok(());
    }

    // Run wtap state machine
    let action = state.wtap.lock().tick();
    match action {
        WTapAction::StopSprint { full_release } => {
            if full_release {
                bot.walk(azalea::WalkDirection::None);
            } else {
                bot.walk(azalea::WalkDirection::Forward);
            }
        }
        WTapAction::StartSprint => {
            bot.sprint(azalea::SprintDirection::Forward);
        }
        WTapAction::None => {
            // Default movement: sprint forward.
            bot.sprint(azalea::SprintDirection::Forward);
        }
    }

    // Attack
    let bot_position = bot.eye_position();

    if let Some(nearest) = bot.nearest_entity_by::<
        &Position,
        (Without<LocalEntity>, Without<Dead>),
    >(|position: &Position| {
        let distance = bot_position.distance_to(**position);
        distance < 100.0
    }) {
        nearest.look_at();

        if bot_position.distance_to(nearest.eye_position()) <= 3.0 {
            nearest.attack();
            // Notify the controller that we just attacked
            state.wtap.lock().notify_attack();
        }
    }

    Ok(())
}
