//! An example using the jump reset module.
//!
//! The bot sprints toward the nearest player and attacks. When it predicts
//! an incoming hit, it performs a jump reset.
//!
//! Control the bot by chat commands:
//!   "start"              - begin combat
//!   "stop"               - stop combat
//!   "chance <0-100>"     - set jump reset attempt chance
//!   "accuracy <0-100>"   - set minimum prediction confidence

mod common;

use azalea::prelude::*;
use azalea::{
    Client,
    Vec3,
    chat::ChatPacket,
    entity::{ Dead, LookDirection, LocalEntity, Physics, Position, metadata::Sprinting },
};
use azalea_closet::jumpreset::{
    JumpResetAction,
    JumpResetConfig,
    JumpResetContext,
    JumpResetController,
    LocalState,
    TargetState,
};
use parking_lot::Mutex;
use std::sync::Arc;

use crate::bevy_ecs::prelude::*;

#[derive(Default, Clone, Component)]
pub struct State {
    pub attacking: Arc<Mutex<bool>>,
    pub controller: Arc<Mutex<JumpResetController>>,
    pub tick_counter: Arc<Mutex<u64>>,
    /// Track the last tick we saw the target swing.
    pub last_target_swing: Arc<Mutex<u64>>,
}

#[tokio::main]
async fn main() -> AppExit {
    let account = Account::offline("bot");

    ClientBuilder::new()
        .add_plugins(azalea_closet::ClosetPlugin)
        .set_handler(handle)
        .start(account, "localhost").await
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
            let content = chat_packet.content();
            let parts: Vec<&str> = content.split_whitespace().collect();

            match parts.as_slice() {
                ["start"] => {
                    *state.attacking.lock() = true;

                    let config = JumpResetConfig::new().chance(80).accuracy(60);
                    state.controller.lock().set_config(config);
                }
                ["stop"] => {
                    *state.attacking.lock() = false;
                    state.controller.lock().reset();
                    bot.walk(azalea::WalkDirection::None);
                }
                ["chance", val] => {
                    if let Ok(v) = val.parse::<u8>() {
                        let mut ctrl = state.controller.lock();
                        let mut cfg = ctrl.config().clone();
                        cfg = cfg.chance(v);
                        ctrl.set_config(cfg);
                    }
                }
                ["accuracy", val] => {
                    if let Ok(v) = val.parse::<u8>() {
                        let mut ctrl = state.controller.lock();
                        let mut cfg = ctrl.config().clone();
                        cfg = cfg.accuracy(v);
                        ctrl.set_config(cfg);
                    }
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

    let mut tick_counter = state.tick_counter.lock();
    *tick_counter += 1;
    let tick = *tick_counter;
    drop(tick_counter);

    bot.sprint(azalea::SprintDirection::Forward);

    let bot_position = bot.eye_position();
    let nearest = bot.nearest_entity_by::<&Position, (Without<LocalEntity>, Without<Dead>)>(
        |position: &Position| { bot_position.distance_to(**position) < 100.0 }
    );

    let Some(target_ref) = nearest else {
        // Still run the controller with no target so it can reset stale armed states!
        let local = build_local_state(&bot);
        let ctx = JumpResetContext {
            tick,
            local,
            target: None,
            distance: f64::MAX,
        };
        state.controller.lock().tick(&ctx);
        return Ok(());
    };

    target_ref.look_at();

    // Read target data
    let (target_pos, target_velocity, target_yaw) = target_ref.try_query_self::<
        (&Position, &Physics, &LookDirection),
        _
    >(|(pos, physics, look)| { (Vec3::new(pos.x, pos.y, pos.z), physics.velocity, look.y_rot()) })?;

    let local = build_local_state(&bot);
    let distance = bot_position.distance_to(target_pos);

    // If the target is close and facing us, treat it as a potential swing tick.
    // This is just an easy heuristic, you should improve upon this.
    let last_swing = *state.last_target_swing.lock();
    let target_state = TargetState {
        pos: target_pos,
        velocity: target_velocity,
        yaw: target_yaw,
        last_swing_tick: last_swing,
    };

    let ctx = JumpResetContext {
        tick,
        local,
        target: Some(target_state),
        distance,
    };

    // Run the jump reset controller
    let action = state.controller.lock().tick(&ctx);
    if action == JumpResetAction::Jump {
        bot.jump();
    }

    if distance <= 3.0 {
        target_ref.attack();
        *state.last_target_swing.lock() = tick;
    }

    Ok(())
}

fn build_local_state(bot: &Client) -> LocalState {
    let pos = bot.position();
    let (velocity, on_ground) = bot.query_self::<&Physics, _>(|physics| {
        (physics.velocity, physics.on_ground())
    });
    let sprinting = bot.query_self::<&Sprinting, _>(|s| **s);

    LocalState {
        on_ground,
        sprinting,
        hurt_time: 0, // azalea doesn't expose hurtTime
        pos: Vec3::new(pos.x, pos.y, pos.z),
        velocity,
    }
}
