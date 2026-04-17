use std::net::SocketAddr;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, watch};
use tracing::*;

use super::config::BidirectionalFakelagConfig;
use super::relay;

/// Spawn the TCP proxy listener.
///
/// Binds to `listen_addr`, accepts connections, and for each one opens a
/// connection to `forward_to` and relays data bidirectionally.
///
/// Returns the actual bound address (useful when binding to port 0).
pub(crate) async fn spawn_proxy(
    listen_addr: SocketAddr,
    forward_to: SocketAddr,
    config_rx: watch::Receiver<BidirectionalFakelagConfig>,
    shutdown_rx: oneshot::Receiver<()>,
) -> std::io::Result<SocketAddr> {
    let listener = TcpListener::bind(listen_addr).await?;
    let bound_addr = listener.local_addr()?;
    info!("fakelag proxy listening on {bound_addr}, forwarding to {forward_to}");

    tokio::spawn(accept_loop(listener, forward_to, config_rx, shutdown_rx));

    Ok(bound_addr)
}

async fn accept_loop(
    listener: TcpListener,
    forward_to: SocketAddr,
    config_rx: watch::Receiver<BidirectionalFakelagConfig>,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            result = listener.accept() => {
                match result {
                    Ok((client_stream, client_addr)) => {
                        debug!("fakelag: accepted connection from {client_addr}");
                        let config_rx = config_rx.clone();
                        let forward_to = forward_to;
                        tokio::spawn(async move {
                            match TcpStream::connect(forward_to).await {
                                Ok(server_stream) => {
                                    debug!("fakelag: connected to {forward_to}");
                                    relay::relay_bidirectional(
                                        client_stream,
                                        server_stream,
                                        config_rx,
                                    ).await;
                                    debug!("fakelag: relay finished for {client_addr}");
                                }
                                Err(e) => {
                                    warn!("fakelag: failed to connect to {forward_to}: {e}");
                                }
                            }
                        });
                    }
                    Err(e) => {
                        warn!("fakelag: accept error: {e}");
                    }
                }
            }
            _ = &mut shutdown_rx => {
                info!("fakelag proxy shutting down");
                break;
            }
        }
    }
}
