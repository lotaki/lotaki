//! Error type shared across `lotaki-core`.

use crate::home::HomeError;
use crate::row::RowError;
use lotaki_store::StoreError;
use lotaki_store::key::KeyError;
use std::fmt::{self, Debug, Display, Formatter};

/// Core error type. `Display` and `Debug` match and never print data values, keys, or seeds.
#[derive(Clone, PartialEq, Eq)]
pub enum CoreError {
    /// Requested row or tenant was not found.
    NotFound,
    /// Write precondition (`Expect`) did not match the stored LSN.
    Conflict,
    /// Transaction was prepared against an older schema version.
    StaleSchema,
    /// Position failed validation against the tenant's timeline list.
    PositionInvalid,
    /// Single transaction exceeded the allowed byte limit.
    TxTooBig {
        /// Encoded size of the rejected transaction in bytes.
        bytes: usize,
        /// Maximum permitted transaction size in bytes.
        limit: usize,
    },
    /// Resource with the same unique identity already exists.
    AlreadyExists,
    /// Caller supplied invalid input.
    InvalidInput(String),
    /// Error returned by `home`.
    Home(HomeError),
    /// Error returned by row encoding or decoding.
    Row(RowError),
    /// Error returned by key encoding or validation.
    Key(KeyError),
    /// Error returned by the underlying `Store`.
    Store(StoreError),
    /// Core runtime or commit thread has stopped.
    Stopped(String),
}

impl Display for CoreError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        to.write_str("stub")
    }
}

impl Debug for CoreError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, to)
    }
}

impl std::error::Error for CoreError {}

impl From<HomeError> for CoreError {
    fn from(_err: HomeError) -> Self {
        Self::Stopped("stub".to_owned())
    }
}

impl From<RowError> for CoreError {
    fn from(_err: RowError) -> Self {
        Self::Stopped("stub".to_owned())
    }
}

impl From<KeyError> for CoreError {
    fn from(_err: KeyError) -> Self {
        Self::Stopped("stub".to_owned())
    }
}

impl From<StoreError> for CoreError {
    fn from(_err: StoreError) -> Self {
        Self::Stopped("stub".to_owned())
    }
}
