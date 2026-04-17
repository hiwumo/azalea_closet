/// Single-direction fakelag configuration.
///
/// Controls how bytes are buffered and delayed in one direction
///
/// # Modes
///
/// - Passthrough: bytes forwarded immediately
/// - Batching: bytes accumulated and flushed every `batch_interval_ms`
/// - Latency: fixed delay added on top of batching (with optional jitter)
/// - Hold: all bytes buffered indefinitely until released
///
/// # Example
///
/// ```rust
/// use azalea_closet::fakelag::FakelagConfig;
///
/// let cfg = FakelagConfig::new()
///     .batch_interval_ms(50)
///     .latency_ms(100)
///     .jitter_ms(20);
/// ```
#[derive(Clone, Debug)]
pub struct FakelagConfig {
    /// Accumulate bytes and flush every N ms. 0 = no batching.
    pub batch_interval_ms: u32,
    /// Fixed delay added after batching. 0 = no extra delay.
    pub latency_ms: u32,
    /// Random +/- range on top of latency. 0 = no jitter.
    pub jitter_ms: u32,
    /// When true, all bytes are buffered indefinitely (until released).
    pub(crate) hold: bool,
    /// Flush the hold buffer then keep holding.
    pub(crate) flush_now: bool,
}

impl Default for FakelagConfig {
    fn default() -> Self {
        Self {
            batch_interval_ms: 0,
            latency_ms: 0,
            jitter_ms: 0,
            hold: false,
            flush_now: false,
        }
    }
}

impl FakelagConfig {
    /// Create a new passthrough config (no batching, no latency, no hold).
    pub fn new() -> Self {
        Self::default()
    }

    /// Explicit passthrough config equivalent to `new()`.
    pub fn passthrough() -> Self {
        Self::default()
    }

    /// Set the batch interval in milliseconds. 0 = no batching.
    pub fn batch_interval_ms(mut self, ms: u32) -> Self {
        self.batch_interval_ms = ms;
        self
    }

    /// Set fixed latency in milliseconds. 0 = no extra delay.
    pub fn latency_ms(mut self, ms: u32) -> Self {
        self.latency_ms = ms;
        self
    }

    /// Set jitter range in milliseconds. 0 = no jitter.
    pub fn jitter_ms(mut self, ms: u32) -> Self {
        self.jitter_ms = ms;
        self
    }

    /// Whether this config is effectively passthrough (no batching, no latency, not holding).
    pub fn is_passthrough(&self) -> bool {
        !self.hold && self.batch_interval_ms == 0 && self.latency_ms == 0
    }
}

/// Bidirectional fakelag configuration.
///
/// By default, downstream (server->bot) is passthrough so the bot always
/// receives server data in real-time. Usually only upstream matters.
///
/// # Example
///
/// ```rust
/// use azalea_closet::fakelag::{FakelagConfig, BidirectionalFakelagConfig};
///
/// let cfg = BidirectionalFakelagConfig {
///     upstream: FakelagConfig::new().batch_interval_ms(50),
///     downstream: FakelagConfig::passthrough(),
/// };
/// ```
#[derive(Clone, Debug)]
pub struct BidirectionalFakelagConfig {
    /// Bot -> server.
    pub upstream: FakelagConfig,
    /// Server -> bot.
    pub downstream: FakelagConfig,
}

impl Default for BidirectionalFakelagConfig {
    fn default() -> Self {
        Self {
            upstream: FakelagConfig::new(),
            downstream: FakelagConfig::passthrough(),
        }
    }
}
