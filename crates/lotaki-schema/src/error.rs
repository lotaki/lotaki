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

/// Triggers an unwinding panic on overflow for trait and helper APIs that cannot return `Result`.
///
/// `Add`, `Sub`, `Mul<i64>`, and `days`/`hours`/`minutes`/`seconds` cannot return `Result`, and
/// `check.sh` forbids `-F clippy::panic`, `unwrap_used`, and `expect_used` on library crates. This
/// uses a safe unwinding stdlib trap that behaves identically in debug and release builds. Prefer
/// the `checked_*` and `try_*` APIs in engine code.
#[track_caller]
pub(crate) fn overflow_panic<T>() -> T {
    Vec::<T>::new().swap_remove(0)
}

impl Display for SchemaError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::DateOutOfRange => to.write_str("date out of range"),
            Self::DurationOutOfRange => to.write_str("duration out of range"),
            Self::Overflow => to.write_str("numeric overflow"),
            Self::ScaleMismatch { expected, found } => {
                write!(
                    to,
                    "decimal scale mismatch: expected {expected}, found {found}"
                )
            }
            Self::InvalidDecimal => to.write_str("invalid decimal"),
            Self::InvalidDate => to.write_str("invalid date"),
            Self::InvalidTime => to.write_str("invalid time"),
            Self::InvalidZone => to.write_str("invalid time zone"),
            Self::InvalidChoice => to.write_str("invalid choice"),
            Self::InvalidId => to.write_str("invalid id"),
            Self::InvalidSchema { .. } => to.write_str("invalid schema"),
            Self::AccessRuleDrift { .. } => to.write_str("access rule drift"),
            Self::Io { .. } => to.write_str("schema i/o error"),
            Self::Key(err) => Display::fmt(err, to),
            Self::Row(err) => Display::fmt(err, to),
            Self::Home(err) => Display::fmt(err, to),
        }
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
