//! Wall-clock abstraction and monotonic commit timestamps.

use std::sync::Arc;
use std::time::{Duration, SystemTimeError};

/// Wall-clock source for commit timestamps (UTC microseconds since 1970-01-01).
pub trait Clock: Send + Sync {
    /// Returns the current timestamp in UTC microseconds since the Unix epoch.
    fn now_us(&self) -> i64;
}

/// Real OS wall clock backed by `SystemTime::now()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_us(&self) -> i64 {
        0
    }
}

/// Converts a `duration_since(UNIX_EPOCH)` result into signed UTC microseconds, saturating on overflow.
#[must_use]
pub fn duration_to_us(_result: Result<Duration, SystemTimeError>) -> i64 {
    0
}

/// Monotonic wrapper keeping emitted timestamps non-decreasing across backward jumps.
pub struct MonotonicClock {
    _inner: Arc<dyn Clock>,
}

impl MonotonicClock {
    /// Creates a monotonic clock seeded with `initial_time_us`.
    #[must_use]
    pub fn new(inner: Arc<dyn Clock>, _initial_time_us: i64) -> Self {
        Self { _inner: inner }
    }

    /// Returns the most recently emitted (or initial) timestamp in microseconds.
    #[must_use]
    pub fn last_time_us(&self) -> i64 {
        0
    }

    /// Returns the next non-decreasing timestamp in microseconds.
    #[must_use]
    pub fn next_us(&self) -> i64 {
        0
    }
}
