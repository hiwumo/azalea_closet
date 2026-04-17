use std::net::SocketAddr;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::{ oneshot, watch };
use tracing::*;

use super::config::BidirectionalFakelagConfig;

/// Clonable runtime control surface for the fakelag proxy.
///
/// Stored as an ECS component on the bot entity.
#[derive(Clone)]
pub struct FakelagHandle {
    config_tx: watch::Sender<BidirectionalFakelagConfig>,
    shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    addr: SocketAddr,
}

impl FakelagHandle {
    pub(crate) fn new(
        config_tx: watch::Sender<BidirectionalFakelagConfig>,
        shutdown_tx: oneshot::Sender<()>,
        addr: SocketAddr
    ) -> Self {
        Self {
            config_tx,
            shutdown_tx: Arc::new(Mutex::new(Some(shutdown_tx))),
            addr,
        }
    }

    /// Start buffering all upstream bytes indefinitely.
    pub fn hold(&self) {
        debug!("fakelag: hold");
        self.config_tx.send_modify(|cfg| {
            cfg.upstream.hold = true;
            cfg.upstream.flush_now = false;
        });
    }

    /// Stop holding and flush any buffered upstream bytes.
    pub fn release(&self) {
        debug!("fakelag: release");
        self.config_tx.send_modify(|cfg| {
            cfg.upstream.hold = false;
            cfg.upstream.flush_now = false;
        });
    }

    /// Flush the hold buffer but keep holding.
    pub fn flush(&self) {
        debug!("fakelag: flush");
        self.config_tx.send_modify(|cfg| {
            cfg.upstream.flush_now = true;
        });
    }

    /// Replace the full bidirectional config.
    pub fn set_config(&self, new_cfg: BidirectionalFakelagConfig) {
        debug!("fakelag: set_config");
        self.config_tx.send_replace(new_cfg);
    }

    /// Read the current config snapshot.
    pub fn config(&self) -> BidirectionalFakelagConfig {
        self.config_tx.borrow().clone()
    }

    /// Shut down the proxy.
    pub fn stop(&self) {
        debug!("fakelag: stop");
        if let Some(tx) = self.shutdown_tx.lock().take() {
            let _ = tx.send(());
        }
    }

    /// The local address the proxy is listening on.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }
}

impl std::fmt::Debug for FakelagHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakelagHandle").field("addr", &self.addr).finish()
    }
}
