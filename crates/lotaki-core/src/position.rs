//! Unsealed internal positions and validation against `meta` `2` timelines.

use crate::error::CoreError;
use crate::home::TimelineEntry;
use lotaki_store::Lsn;
use std::collections::BTreeSet;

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

fn valid_lsn(lsn: Lsn) -> bool {
    lsn != Lsn(0) && lsn.0 < Lsn::LIMIT
}

/// Validates `pos` against a tenant's `meta` `2` timeline list and `current_lsn`.
pub fn validate_position(
    pos: Position,
    timelines: &[TimelineEntry],
    current_lsn: Lsn,
) -> Result<(), CoreError> {
    if timelines.is_empty() || !valid_lsn(pos.lsn) || pos.inside != 0 {
        return Err(CoreError::PositionInvalid);
    }
    let last_idx = timelines.len().wrapping_sub(1);
    let mut seen = BTreeSet::new();
    let mut prev_last: Option<Lsn> = None;
    let mut matched = false;
    for (idx, entry) in timelines.iter().enumerate() {
        if entry.timeline == 0 || !seen.insert(entry.timeline) || !valid_lsn(entry.first) {
            return Err(CoreError::PositionInvalid);
        }
        if let Some(end) = entry.last {
            if !valid_lsn(end) || end < entry.first {
                return Err(CoreError::PositionInvalid);
            }
        } else if idx != last_idx || !valid_lsn(current_lsn) {
            return Err(CoreError::PositionInvalid);
        }
        if prev_last.is_some_and(|p| p >= entry.first) {
            return Err(CoreError::PositionInvalid);
        }
        prev_last = entry.last;
        if entry.timeline == pos.timeline {
            let upper = entry.last.unwrap_or(current_lsn);
            if pos.lsn < entry.first || pos.lsn > upper {
                return Err(CoreError::PositionInvalid);
            }
            matched = true;
        }
    }
    if matched {
        Ok(())
    } else {
        Err(CoreError::PositionInvalid)
    }
}
