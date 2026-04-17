//! TCP-level fakelag proxy for buffering and delaying packets.
//!
//! This module provides a local TCP proxy that sits between the bot and the
//! server, giving you runtime control over when bytes are forwarded. It
//! operates on raw TCP bytes, not decoded Minecraft packets, so it works
//! with any protocol version.
//!
//! The proxy must be bound *before* the bot connects. The bot then connects
//! to the proxy's local address instead of the real server.
//!
//! # Warning
//!
//! Because fakelag operates at the TCP level, holding packets for too long
//! will cause the server to time out the connection. Most servers have a
//! 30-second keep-alive timeout. Further, some servers such as Hypixel will
//! prevent you from interacting with other entities for some amount of time
//! if you hold for over ~2 seconds.
//!
//! Adding latency to the downstream direction (server to bot) will delay the
//! bot's perception of the world, meaning position updates, damage events,
//! and chat messages all arrive late.
//!
//! The proxy binds to `127.0.0.1` on a random port. If you are running the
//! bot on a different machine than the proxy, this will not work without
//! additional network configuration.
//!
//! # Parameters
//!
//! Each direction (upstream, downstream) has its own config:
//!
//! - Batch interval (ms): accumulate bytes and flush on this interval.
//!   `0` = no batching (passthrough).
//! - Latency (ms): fixed delay added after batching. `0` = no delay.
//! - Jitter (ms): random +/- range added on top of latency.
//! - Hold: buffer all bytes indefinitely until manually released.
//!
//! # Quick Start
//!
//! ```rust,no_run
//! use azalea_closet::fakelag::{Fakelag, FakelagExt};
//!
//! let fakelag = Fakelag::bind("mc.example.com:25565").await?;
//! let proxy_addr = fakelag.addr();     // connect the bot here
//! let handle = fakelag.into_handle();  // store this, attach to bot later
//!
//! // 2. During gameplay (via FakelagExt on azalea::Client):
//! bot.fakelag_hold()?;    // start buffering
//! bot.fakelag_release()?; // flush and resume
//! ```

mod batcher;
pub mod config;
pub mod handle;
mod proxy;
mod relay;

pub use config::{ BidirectionalFakelagConfig, FakelagConfig };
pub use handle::FakelagHandle;

use std::net::SocketAddr;

use azalea::ecs::prelude::*;
use azalea::ecs as bevy_ecs;
use azalea::protocol::address::ServerAddr;
use azalea::protocol::resolve::resolve_address;
use tokio::sync::{ oneshot, watch };
use tracing::*;

use crate::error::ClosetError;

/// A fakelag proxy instance.
///
/// Created with [`Fakelag::bind`], which spawns a local TCP listener.
/// The bot connects through this proxy instead of directly to the server.
///
/// After the bot connects, call [`into_handle`](Fakelag::into_handle) to get
/// a [`FakelagHandle`] for runtime control, then attach it to the bot with
/// [`FakelagExt::set_fakelag`].
pub struct Fakelag {
    handle: FakelagHandle,
    addr: SocketAddr,
}

impl Fakelag {
    /// Bind a local TCP proxy that forwards to the given server address.
    ///
    /// Accepts the same address formats as Azalea's `ClientBuilder::start`:
    /// - `"localhost"` (port defaults to 25565)
    /// - `"mc.example.com"`
    /// - `"192.168.1.1:25565"`
    ///
    /// Resolves hostnames via DNS (including SRV records) automatically.
    pub async fn bind(address: &str) -> Result<Self, FakelagError> {
        let server_addr = ServerAddr::try_from(address).map_err(|_|
            FakelagError::InvalidAddress(address.to_string())
        )?;

        let socket_addr = resolve_address(&server_addr).await.map_err(|e| FakelagError::Resolve {
            address: address.to_string(),
            source: e,
        })?;

        Self::bind_raw(socket_addr).await
    }

    /// Bind a local TCP proxy that forwards to an already-resolved `SocketAddr`.
    ///
    /// Use this if you've already resolved the server address yourself,
    /// or if you're forwarding to a known IP:port (e.g. a SOCKS5 proxy).
    pub async fn bind_raw(forward_to: SocketAddr) -> Result<Self, FakelagError> {
        let initial_config = BidirectionalFakelagConfig::default();
        let (config_tx, config_rx) = watch::channel(initial_config);
        let (shutdown_tx, shutdown_rx) = oneshot::channel();

        let listen_addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let bound_addr = proxy
            ::spawn_proxy(listen_addr, forward_to, config_rx, shutdown_rx).await
            .map_err(FakelagError::Bind)?;

        info!("fakelag proxy ready on {bound_addr} -> {forward_to}");

        let handle = FakelagHandle::new(config_tx, shutdown_tx, bound_addr);

        Ok(Self {
            handle,
            addr: bound_addr,
        })
    }

    /// The local address the bot should connect to.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Consume self and return the handle for ECS storage.
    pub fn into_handle(self) -> FakelagHandle {
        self.handle
    }
}

/// Errors from fakelag operations.
#[derive(Debug, thiserror::Error)]
pub enum FakelagError {
    #[error("invalid server address: {0:?}")] InvalidAddress(String),

    #[error("failed to resolve {address:?}: {source}")] Resolve {
        address: String,
        #[source]
        source: azalea::protocol::resolve::ResolveError,
    },

    #[error("failed to bind fakelag proxy: {0}")] Bind(std::io::Error),
}

/// ECS component that stores a [`FakelagHandle`] on a bot entity.
#[derive(Component, Clone, Debug)]
pub struct FakelagModifier {
    pub handle: FakelagHandle,
}

/// Extension trait for controlling fakelag on an `azalea::Client`.
pub trait FakelagExt {
    /// Attach a fakelag handle to this bot.
    fn set_fakelag(&self, handle: FakelagHandle) -> Result<(), ClosetError>;

    /// Start buffering all outgoing (upstream) packets.
    fn fakelag_hold(&self) -> Result<(), ClosetError>;

    /// Release, flush buffer and stop holding.
    fn fakelag_release(&self) -> Result<(), ClosetError>;

    /// Flush buffer but keep holding.
    fn fakelag_flush(&self) -> Result<(), ClosetError>;

    /// Update the full bidirectional config.
    fn fakelag_set_config(&self, config: BidirectionalFakelagConfig) -> Result<(), ClosetError>;

    /// Read the current config.
    fn fakelag_config(&self) -> Result<BidirectionalFakelagConfig, ClosetError>;

    /// Shut down the proxy.
    fn fakelag_stop(&self) -> Result<(), ClosetError>;
}

impl FakelagExt for azalea::Client {
    fn set_fakelag(&self, handle: FakelagHandle) -> Result<(), ClosetError> {
        info!("attaching fakelag handle to entity");
        let mut ecs = self.ecs.write();
        if let Ok(mut entity_mut) = ecs.get_entity_mut(self.entity) {
            entity_mut.insert(FakelagModifier { handle });
            Ok(())
        } else {
            Err(ClosetError::EntityMissing {
                entity: self.entity,
            })
        }
    }

    fn fakelag_hold(&self) -> Result<(), ClosetError> {
        let ecs = self.ecs.read();
        let entity_ref = ecs
            .get_entity(self.entity)
            .map_err(|_| { ClosetError::EntityMissing { entity: self.entity } })?;
        let modifier = entity_ref
            .get::<FakelagModifier>()
            .ok_or_else(|| {
                ClosetError::MissingConfiguration { module: "fakelag".to_string() }
            })?;
        modifier.handle.hold();
        Ok(())
    }

    fn fakelag_release(&self) -> Result<(), ClosetError> {
        let ecs = self.ecs.read();
        let entity_ref = ecs
            .get_entity(self.entity)
            .map_err(|_| { ClosetError::EntityMissing { entity: self.entity } })?;
        let modifier = entity_ref
            .get::<FakelagModifier>()
            .ok_or_else(|| {
                ClosetError::MissingConfiguration { module: "fakelag".to_string() }
            })?;
        modifier.handle.release();
        Ok(())
    }

    fn fakelag_flush(&self) -> Result<(), ClosetError> {
        let ecs = self.ecs.read();
        let entity_ref = ecs
            .get_entity(self.entity)
            .map_err(|_| { ClosetError::EntityMissing { entity: self.entity } })?;
        let modifier = entity_ref
            .get::<FakelagModifier>()
            .ok_or_else(|| {
                ClosetError::MissingConfiguration { module: "fakelag".to_string() }
            })?;
        modifier.handle.flush();
        Ok(())
    }

    fn fakelag_set_config(&self, config: BidirectionalFakelagConfig) -> Result<(), ClosetError> {
        let ecs = self.ecs.read();
        let entity_ref = ecs
            .get_entity(self.entity)
            .map_err(|_| { ClosetError::EntityMissing { entity: self.entity } })?;
        let modifier = entity_ref
            .get::<FakelagModifier>()
            .ok_or_else(|| {
                ClosetError::MissingConfiguration { module: "fakelag".to_string() }
            })?;
        modifier.handle.set_config(config);
        Ok(())
    }

    fn fakelag_config(&self) -> Result<BidirectionalFakelagConfig, ClosetError> {
        let ecs = self.ecs.read();
        let entity_ref = ecs
            .get_entity(self.entity)
            .map_err(|_| { ClosetError::EntityMissing { entity: self.entity } })?;
        let modifier = entity_ref
            .get::<FakelagModifier>()
            .ok_or_else(|| {
                ClosetError::MissingConfiguration { module: "fakelag".to_string() }
            })?;
        Ok(modifier.handle.config())
    }

    fn fakelag_stop(&self) -> Result<(), ClosetError> {
        let ecs = self.ecs.read();
        let entity_ref = ecs
            .get_entity(self.entity)
            .map_err(|_| { ClosetError::EntityMissing { entity: self.entity } })?;
        let modifier = entity_ref
            .get::<FakelagModifier>()
            .ok_or_else(|| {
                ClosetError::MissingConfiguration { module: "fakelag".to_string() }
            })?;
        modifier.handle.stop();
        Ok(())
    }
}
