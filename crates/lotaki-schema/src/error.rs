//! Error types for `lotaki-schema`.

use lotaki_core::home::HomeError;
use lotaki_core::row::RowError;
use lotaki_store::key::KeyError;
use std::fmt::{self, Debug, Display, Formatter};
use std::io::ErrorKind;

/// Drop-free error returned by `const` `Date::from_days_since_epoch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateRangeError;

impl Display for DateRangeError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        to.write_str("date out of range")
    }
}

impl std::error::Error for DateRangeError {}

/// Drop-free error returned by `const` `try_days`, `try_hours`, `try_minutes`, and `try_seconds`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DurationRangeError;

impl Display for DurationRangeError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        to.write_str("duration out of range")
    }
}

impl std::error::Error for DurationRangeError {}

/// Schema, value parsing, and arithmetic error. `Display` and `Debug` match and leak no data values.
#[derive(Clone, PartialEq, Eq)]
pub enum SchemaError {
    /// Calendar date is outside years `1..=9999`.
    DateOutOfRange,
    /// Duration exceeds `i64` microseconds.
    DurationOutOfRange,
    /// Arithmetic or numeric representation overflow.
    Overflow,
    /// Core decimal scale does not match `Decimal<S>`.
    ScaleMismatch {
        /// Expected scale `S`.
        expected: u8,
        /// Found scale from `lotaki_store::key::Decimal`.
        found: u8,
    },
    /// Decimal text syntax is invalid.
    InvalidDecimal,
    /// Calendar date text or day-of-month is invalid.
    InvalidDate,
    /// RFC 3339 timestamp text or field is invalid.
    InvalidTime,
    /// Time zone name is unknown.
    InvalidZone,
    /// Choice text does not match a declared variant.
    InvalidChoice,
    /// UUID text syntax is invalid.
    InvalidId,
    /// Schema definition or extraction error.
    InvalidSchema {
        /// Optional source file path.
        file: Option<String>,
        /// Optional 1-based line number.
        line: Option<u32>,
        /// Optional 1-based column number.
        column: Option<u32>,
        /// Structural error message.
        message: String,
    },
    /// Access rule file violates the Rust-schema allowlist.
    AccessRuleDrift {
        /// 1-based line number.
        line: u32,
        /// 1-based column number.
        column: u32,
        /// Structural error message.
        message: String,
    },
    /// Filesystem I/O error.
    Io {
        /// Path associated with the I/O failure.
        path: String,
        /// Standard I/O error kind.
        kind: ErrorKind,
    },
    /// Underlying store key error.
    Key(KeyError),
    /// Underlying core row error.
    Row(RowError),
    /// Underlying core home error.
    Home(HomeError),
}

impl SchemaError {
    /// Builds `SchemaError::Io` from a path and `std::io::Error`.
    #[must_use]
    #[allow(
        clippy::needless_pass_by_value,
        reason = "matches brief 2.3 signature for map_err closures"
    )]
    pub fn io(path: impl Into<String>, err: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            kind: err.kind(),
        }
    }
}

impl Display for SchemaError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let _ = self;
        to.write_str("schema error")
    }
}

impl Debug for SchemaError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, to)
    }
}

impl std::error::Error for SchemaError {}

impl From<DateRangeError> for SchemaError {
    fn from(_: DateRangeError) -> Self {
        Self::DateOutOfRange
    }
}

impl From<DurationRangeError> for SchemaError {
    fn from(_: DurationRangeError) -> Self {
        Self::DurationOutOfRange
    }
}

impl From<KeyError> for SchemaError {
    fn from(err: KeyError) -> Self {
        Self::Key(err)
    }
}

impl From<RowError> for SchemaError {
    fn from(err: RowError) -> Self {
        Self::Row(err)
    }
}

impl From<HomeError> for SchemaError {
    fn from(err: HomeError) -> Self {
        Self::Home(err)
    }
}
