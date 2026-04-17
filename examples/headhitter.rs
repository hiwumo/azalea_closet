//! An example using the headhitter module.
//!
//! The bot enables headhitter on init so it is always active.
//!
//! Control the bot's attack status by saying "start" or "stop" in chat.

mod common;

use azalea::prelude::*;
use azalea::{ Client, chat::ChatPacket, entity::{ Dead, LocalEntity, Position } };
use azalea_closet::headhitter::{ HeadhitterConfig, HeadhitterExt };

use crate::bevy_ecs::prelude::*;
use crate::common::State;

#[tokio::main]
async fn main() -> AppExit {
    let account = Account::offline("bot");

    ClientBuilder::new()
        .add_plugins(azalea_closet::ClosetPlugin)
        .set_handler(handle)
        .start(account, "localhost").await
}

async fn handle(bot: Client, event: azalea::Event, state: common::State) -> anyhow::Result<()> {
    match event {
        azalea::Event::Init => {
            bot.enable_headhitter(HeadhitterConfig::new())?;
            Ok(())
        }
        azalea::Event::Chat(m) => handle_chat(bot, m, state),
        azalea::Event::Tick => handle_tick(bot, state).await,
        _ => Ok(()),
    }
}

pub fn handle_chat(bot: Client, chat_packet: ChatPacket, state: State) -> anyhow::Result<()> {
    if let Some(sender) = chat_packet.sender() {
        if sender != bot.username() {
            let content = &chat_packet.content()[..];
            match content {
                "start" => {
                    *state.attacking.lock() = true;
                }
                "stop" => {
                    *state.attacking.lock() = false;
                    bot.walk(azalea::WalkDirection::None);
                }
                _ => {}
            }
        }
    }

    Ok(())
}

pub async fn handle_tick(bot: Client, state: crate::common::State) -> anyhow::Result<()> {
    if !*state.attacking.lock() {
        return Ok(());
    }

    let bot_position = bot.eye_position();

    if
        let Some(nearest) = bot.nearest_entity_by::<
            &Position,
            (Without<LocalEntity>, Without<Dead>)
        >(|position: &Position| { bot_position.distance_to(**position) < 100.0 })
    {
        nearest.look_at();
        bot.sprint(azalea::SprintDirection::Forward);

        if bot_position.distance_to(nearest.eye_position()) <= 3.0 {
            nearest.attack();
        }
    }

    Ok(())
}
