use std::time::Duration;

use tokio::io::{ AsyncReadExt, AsyncWriteExt };
use tokio::net::tcp::{ OwnedReadHalf, OwnedWriteHalf };
use tokio::net::TcpStream;
use tokio::sync::watch;
use tracing::*;

use super::batcher::Batcher;
use super::config::BidirectionalFakelagConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Upstream, // bot -> server
    Downstream, // server -> bot
}

impl std::fmt::Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Direction::Upstream => write!(f, "upstream"),
            Direction::Downstream => write!(f, "downstream"),
        }
    }
}

/// Relay data bidirectionally between client and server streams.
///
/// Each direction runs as its own task, respecting independent config.
/// Returns when either direction's stream closes or errors.
pub(crate) async fn relay_bidirectional(
    client_stream: TcpStream,
    server_stream: TcpStream,
    config_rx: watch::Receiver<BidirectionalFakelagConfig>
) {
    let (client_read, client_write) = client_stream.into_split();
    let (server_read, server_write) = server_stream.into_split();

    // Upstream client_read -> server_write
    let upstream = tokio::spawn(
        relay_one_direction(client_read, server_write, config_rx.clone(), Direction::Upstream)
    );

    // Downstream server_read -> client_write
    let downstream = tokio::spawn(
        relay_one_direction(server_read, client_write, config_rx, Direction::Downstream)
    );

    // When either direction finishes, abort the other.
    tokio::select! {
        res = upstream => {
            trace!("upstream relay finished: {res:?}");
        }
        res = downstream => {
            trace!("downstream relay finished: {res:?}");
        }
    }
}

async fn relay_one_direction(
    mut reader: OwnedReadHalf,
    mut writer: OwnedWriteHalf,
    mut config_rx: watch::Receiver<BidirectionalFakelagConfig>,
    direction: Direction
) {
    let mut buf = [0u8; 8192];
    let initial_cfg = config_rx.borrow_and_update().clone();
    let initial_dir_cfg = match direction {
        Direction::Upstream => &initial_cfg.upstream,
        Direction::Downstream => &initial_cfg.downstream,
    };
    let mut batcher = Batcher::new(Duration::from_millis(initial_dir_cfg.batch_interval_ms as u64));
    let mut holding = initial_dir_cfg.hold;

    // Hold buffer, bytes accumulated while hold is active.
    let mut hold_buffer: Vec<u8> = Vec::new();

    loop {
        let flush_timeout = if holding {
            // While holding, we only wake on config changes or new data.
            Duration::from_secs(3600)
        } else if batcher.is_passthrough() {
            Duration::from_secs(3600)
        } else {
            batcher.time_until_flush()
        };

        tokio::select! {
            // New data from the reader.
            result = reader.read(&mut buf) => {
                match result {
                    Ok(0) => {
                        trace!("{direction}: EOF");
                        // Flush anything remaining before closing.
                        flush_remaining(&mut hold_buffer, &mut batcher, &mut writer, direction).await;
                        break;
                    }
                    Ok(n) => {
                        let data = &buf[..n];
                        if holding {
                            hold_buffer.extend_from_slice(data);
                            trace!("{direction}: buffered {n} bytes (hold), total={}", hold_buffer.len());
                        } else if batcher.is_passthrough() {
                            // Passthrough: forward immediately, apply latency if configured.
                            let delay = {
                                let cfg = config_rx.borrow();
                                let dir_cfg = match direction {
                                    Direction::Upstream => &cfg.upstream,
                                    Direction::Downstream => &cfg.downstream,
                                };
                                compute_delay(dir_cfg.latency_ms, dir_cfg.jitter_ms)
                            };
                            if !delay.is_zero() {
                                tokio::time::sleep(delay).await;
                            }
                            if writer.write_all(data).await.is_err() {
                                trace!("{direction}: write error");
                                break;
                            }
                        } else {
                            batcher.push(data);
                        }
                    }
                    Err(e) => {
                        trace!("{direction}: read error: {e}");
                        break;
                    }
                }
            }

            // Batch flush timer.
            _ = tokio::time::sleep(flush_timeout), if !holding && !batcher.is_passthrough() && batcher.has_data() => {
                if batcher.should_flush() {
                    let data = batcher.flush();
                    let delay = {
                        let cfg = config_rx.borrow();
                        let dir_cfg = match direction {
                            Direction::Upstream => &cfg.upstream,
                            Direction::Downstream => &cfg.downstream,
                        };
                        compute_delay(dir_cfg.latency_ms, dir_cfg.jitter_ms)
                    };
                    if !delay.is_zero() {
                        tokio::time::sleep(delay).await;
                    }
                    if writer.write_all(&data).await.is_err() {
                        trace!("{direction}: write error during batch flush");
                        break;
                    }
                }
            }

            // Config changed.
            result = config_rx.changed() => {
                if result.is_err() {
                    trace!("{direction}: config channel closed");
                    break;
                }

                let cfg = config_rx.borrow_and_update().clone();
                let dir_cfg = match direction {
                    Direction::Upstream => &cfg.upstream,
                    Direction::Downstream => &cfg.downstream,
                };

                let new_hold = dir_cfg.hold;
                let flush_now = dir_cfg.flush_now;
                let new_interval = Duration::from_millis(dir_cfg.batch_interval_ms as u64);

                // Flush hold buffer but keep holding.
                if flush_now && holding && !hold_buffer.is_empty() {
                    debug!("{direction}: flush_now flushing {} held bytes", hold_buffer.len());
                    let data = std::mem::take(&mut hold_buffer);
                    if writer.write_all(&data).await.is_err() {
                        trace!("{direction}: write error during flush_now");
                        break;
                    }
                }

                // Handle hold state transitions.
                if holding && !new_hold {
                    debug!("{direction}: released flushing {} held bytes", hold_buffer.len());
                    if !hold_buffer.is_empty() {
                        let data = std::mem::take(&mut hold_buffer);
                        if writer.write_all(&data).await.is_err() {
                            trace!("{direction}: write error during release");
                            break;
                        }
                    }
                }

                holding = new_hold;
                if batcher.is_passthrough() != new_interval.is_zero() || (!new_interval.is_zero() && batcher.time_until_flush() > new_interval) {
                    batcher.set_interval(new_interval);
                }
            }
        }
    }

    trace!("{direction}: relay task exiting");
}

/// Flush any remaining data in hold buffer and batcher before closing.
async fn flush_remaining(
    hold_buffer: &mut Vec<u8>,
    batcher: &mut Batcher,
    writer: &mut OwnedWriteHalf,
    direction: Direction
) {
    if !hold_buffer.is_empty() {
        let data = std::mem::take(hold_buffer);
        if writer.write_all(&data).await.is_err() {
            trace!("{direction}: write error during final flush (hold)");
        }
    }
    if batcher.has_data() {
        let data = batcher.flush();
        if writer.write_all(&data).await.is_err() {
            trace!("{direction}: write error during final flush (batcher)");
        }
    }
}

/// Compute the delay for a single write, including jitter.
fn compute_delay(latency_ms: u32, jitter_ms: u32) -> Duration {
    if latency_ms == 0 && jitter_ms == 0 {
        return Duration::ZERO;
    }
    let base = latency_ms as i64;
    let jitter = if jitter_ms > 0 {
        let range = jitter_ms as i64;
        fastrand::i64(-range..=range)
    } else {
        0
    };
    let total_ms = (base + jitter).max(0) as u64;
    Duration::from_millis(total_ms)
}
