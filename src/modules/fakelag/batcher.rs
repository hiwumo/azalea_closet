use std::time::{ Duration, Instant };

/// A temporal byte accumulator to collect raw bytes and flushes them on a configurable interval.
/// When the interval is zero, the batcher is in passthrough mode and `should_flush()` always returns true.
pub(crate) struct Batcher {
    buffer: Vec<u8>,
    interval: Duration,
    last_flush: Instant,
}

impl Batcher {
    pub fn new(interval: Duration) -> Self {
        Self {
            buffer: Vec::new(),
            interval,
            last_flush: Instant::now(),
        }
    }

    /// Append bytes to the internal buffer.
    pub fn push(&mut self, data: &[u8]) {
        self.buffer.extend_from_slice(data);
    }

    /// Whether the batcher is in passthrough mode (interval == 0).
    pub fn is_passthrough(&self) -> bool {
        self.interval.is_zero()
    }

    /// Whether enough time has elapsed to flush.
    /// Always true in passthrough mode.
    pub fn should_flush(&self) -> bool {
        self.is_passthrough() || self.last_flush.elapsed() >= self.interval
    }

    /// Time remaining until the next flush. Zero in passthrough mode.
    pub fn time_until_flush(&self) -> Duration {
        if self.is_passthrough() {
            Duration::ZERO
        } else {
            self.interval.saturating_sub(self.last_flush.elapsed())
        }
    }

    /// Drain the buffer and reset the flush timer. Returns the accumulated bytes.
    pub fn flush(&mut self) -> Vec<u8> {
        self.last_flush = Instant::now();
        std::mem::take(&mut self.buffer)
    }

    /// Update the batch interval. Resets the flush timer.
    pub fn set_interval(&mut self, interval: Duration) {
        self.interval = interval;
        self.last_flush = Instant::now();
    }

    /// Whether the buffer has any data.
    pub fn has_data(&self) -> bool {
        !self.buffer.is_empty()
    }
}
