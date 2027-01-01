//! Unsealed internal positions and validation against `meta` `2` timelines.

use crate::error::CoreError;
use crate::home::TimelineEntry;
use lotaki_store::Lsn;

/// Unsealed internal position inside a lane's history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    /// Timeline ID from `Lane::timeline()` or `meta` `2`.
    pub timeline: u64,
    /// Transaction LSN in that timeline.
    pub lsn: Lsn,
    /// Zero-based place inside a multi-part transaction or import (`0` for ordinary commits).
    pub inside: u32,
}

/// Validates `pos` against a tenant's `meta` `2` timeline list and `current_lsn`.
pub fn validate_position(
    _pos: Position,
    _timelines: &[TimelineEntry],
    _current_lsn: Lsn,
) -> Result<(), CoreError> {
    Err(CoreError::Stopped("stub".to_owned()))
}
