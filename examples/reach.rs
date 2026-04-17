//! An example using the Reach module.
//!
//! Control the bot's attack status by saying "start" or "stop" in chat.

mod common;

use azalea::prelude::*;
use azalea::{ Client, chat::ChatPacket, entity::{ Dead, LocalEntity, Position } };
use tracing::*;
use crate::bevy_ecs::prelude::*;
use azalea_closet::reach::{ ReachClientExt, ReachConfig, ReachConfigExt };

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
            let config = ReachConfig::new(0.0, 4.0)
                .chance(0.9)
                .sprint_check(true)
                .los_required(true)
                .water_check(true);

            bot.set_reach(config)?;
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
                    let mut attacking_lock = state.attacking.lock();
                    *attacking_lock = true;
                }
                "stop" => {
                    let mut attacking_lock = state.attacking.lock();
                    *attacking_lock = false;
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

    // find nearest player other than this bot
    if
        let Some(nearest) = bot.nearest_entity_by::<
            &Position,
            (Without<LocalEntity>, Without<Dead>)
        >(|position: &Position| {
            let distance = bot_position.distance_to(**position);
            distance < 100.0
        })
    {
        // move towards
        nearest.look_at();
        bot.sprint(azalea::SprintDirection::Forward);

        match bot.attack_safe(nearest.id()) {
            Ok(_) => {}
            Err(e) => error!("{}", e),
        };
    }

    Ok(())
}
