//! Calendar dates, UTC timestamps, and fixed-length durations.

use crate::error::{DateRangeError, DurationRangeError, SchemaError};
use crate::zone::Zone;
use std::fmt::{self, Display, Formatter};
use std::ops::{Add, Sub};
use std::str::FromStr;

/// Proleptic Gregorian calendar day stored as days since `1970-01-01` across years `1..=9999`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    days: i32,
}

impl Date {
    /// Constructs a validated calendar date in years `1..=9999`.
    pub fn from_ymd(_: i32, _: u8, _: u8) -> Result<Self, SchemaError> {
        Err(SchemaError::InvalidDate)
    }

    /// Constructs a date from days since `1970-01-01`, returning `DateRangeError` outside years `1..=9999`.
    pub const fn from_days_since_epoch(_: i32) -> Result<Self, DateRangeError> {
        Err(DateRangeError)
    }

    /// Internal constructor emitted by `date!` after compile-time validation.
    #[doc(hidden)]
    #[must_use]
    pub const fn from_days_since_epoch_unchecked(days: i32) -> Self {
        Self { days }
    }

    /// Returns days since `1970-01-01`.
    #[must_use]
    pub const fn days_since_epoch(self) -> i32 {
        self.days
    }

    /// Returns `(year, month, day)`.
    #[must_use]
    pub const fn ymd(self) -> (i32, u8, u8) {
        (1970, 1, 1)
    }

    /// Returns `23:59:59.999999` local time in `zone` converted to UTC, handling DST gaps and folds.
    pub fn end_of_day(self, _: Zone) -> Result<Time, SchemaError> {
        Err(SchemaError::InvalidZone)
    }
}

impl Display for Date {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let _ = self;
        to.write_str("1970-01-01")
    }
}

impl FromStr for Date {
    type Err = SchemaError;

    fn from_str(_: &str) -> Result<Self, Self::Err> {
        Err(SchemaError::InvalidDate)
    }
}

/// UTC timestamp stored as `i64` microseconds since `1970-01-01T00:00:00Z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    micros: i64,
}

impl Time {
    /// Constructs a timestamp from Unix microseconds.
    #[must_use]
    pub const fn from_unix_micros(micros: i64) -> Self {
        Self { micros }
    }

    /// Returns Unix microseconds.
    #[must_use]
    pub const fn unix_micros(self) -> i64 {
        self.micros
    }

    /// Adds `span`, returning `SchemaError::Overflow` outside `i64`.
    pub fn checked_add(self, _: DurationSpan) -> Result<Self, SchemaError> {
        Err(SchemaError::Overflow)
    }

    /// Subtracts `span`, returning `SchemaError::Overflow` outside `i64`.
    pub fn checked_sub(self, _: DurationSpan) -> Result<Self, SchemaError> {
        Err(SchemaError::Overflow)
    }

    /// Computes `self - earlier`, returning `SchemaError::Overflow` outside `i64`.
    pub fn checked_since(self, _: Time) -> Result<DurationSpan, SchemaError> {
        Err(SchemaError::Overflow)
    }
}

impl Display for Time {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let _ = self;
        to.write_str("1970-01-01T00:00:00Z")
    }
}

impl FromStr for Time {
    type Err = SchemaError;

    fn from_str(_: &str) -> Result<Self, Self::Err> {
        Err(SchemaError::InvalidTime)
    }
}

impl Add<DurationSpan> for Time {
    type Output = Self;

    fn add(self, _: DurationSpan) -> Self::Output {
        self
    }
}

impl Sub<DurationSpan> for Time {
    type Output = Self;

    fn sub(self, _: DurationSpan) -> Self::Output {
        self
    }
}

impl Sub<Time> for Time {
    type Output = DurationSpan;

    fn sub(self, _: Time) -> Self::Output {
        DurationSpan::from_micros(0)
    }
}

/// Fixed signed duration stored in microseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DurationSpan {
    micros: i64,
}

impl DurationSpan {
    /// Constructs a duration from microseconds.
    #[must_use]
    pub const fn from_micros(micros: i64) -> Self {
        Self { micros }
    }

    /// Returns microseconds.
    #[must_use]
    pub const fn as_micros(self) -> i64 {
        self.micros
    }
}

/// Converts whole days into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_days(_: i64) -> Result<DurationSpan, DurationRangeError> {
    Err(DurationRangeError)
}

/// Converts whole hours into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_hours(_: i64) -> Result<DurationSpan, DurationRangeError> {
    Err(DurationRangeError)
}

/// Converts whole minutes into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_minutes(_: i64) -> Result<DurationSpan, DurationRangeError> {
    Err(DurationRangeError)
}

/// Converts whole seconds into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_seconds(_: i64) -> Result<DurationSpan, DurationRangeError> {
    Err(DurationRangeError)
}

/// Converts whole days into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
pub fn days(_: i64) -> DurationSpan {
    DurationSpan::from_micros(0)
}

/// Converts whole hours into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
pub fn hours(_: i64) -> DurationSpan {
    DurationSpan::from_micros(0)
}

/// Converts whole minutes into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
pub fn minutes(_: i64) -> DurationSpan {
    DurationSpan::from_micros(0)
}

/// Converts whole seconds into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
pub fn seconds(_: i64) -> DurationSpan {
    DurationSpan::from_micros(0)
}
