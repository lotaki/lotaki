//! Wall-clock abstraction and monotonic commit timestamps.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime, SystemTimeError, UNIX_EPOCH};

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
        duration_to_us(SystemTime::now().duration_since(UNIX_EPOCH))
    }
}

/// Converts a `duration_since(UNIX_EPOCH)` result into signed UTC microseconds, saturating on overflow.
#[must_use]
pub fn duration_to_us(result: Result<Duration, SystemTimeError>) -> i64 {
    match result {
        Ok(d) => i64::try_from(d.as_micros()).unwrap_or(i64::MAX),
        Err(e) => i64::try_from(e.duration().as_micros())
            .unwrap_or(i64::MAX)
            .wrapping_neg(),
    }
}

/// Monotonic wrapper keeping emitted timestamps non-decreasing across backward jumps.
pub struct MonotonicClock {
    inner: Arc<dyn Clock>,
    last_time_us: AtomicI64,
}

impl MonotonicClock {
    /// Creates a monotonic clock seeded with `initial_time_us`.
    #[must_use]
    pub fn new(inner: Arc<dyn Clock>, initial_time_us: i64) -> Self {
        Self {
            inner,
            last_time_us: AtomicI64::new(initial_time_us),
        }
    }

    /// Returns the most recently emitted (or initial) timestamp in microseconds.
    #[must_use]
    pub fn last_time_us(&self) -> i64 {
        self.last_time_us.load(Ordering::Acquire)
    }

    /// Returns the next non-decreasing timestamp in microseconds.
    #[must_use]
    pub fn next_us(&self) -> i64 {
        let now = self.inner.now_us();
        let prev = self.last_time_us.fetch_max(now, Ordering::AcqRel);
        now.max(prev)
    }
}
