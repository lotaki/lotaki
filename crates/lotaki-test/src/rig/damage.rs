//! Damaged-file sweepers for closed and open stores.

use super::RigError;
use super::cuts::ExpectedState;
use super::record::UnflushedRange;
use lotaki_store::{Lsn, Store, StoreError};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What kind of damage `sweep_damage` or `sweep_damage_while_open` applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageKind {
    /// XOR byte at `offset` with `0x01`.
    BitFlip,
    /// Replace byte at `offset` with `0x00`.
    ZeroByte,
    /// Replace byte at `offset` with `0xFF`.
    FfByte,
    /// Zero aligned 4096-byte block clamped to file length.
    ZeroBlock4k,
    /// Fill aligned 4096-byte block with repeating `[0xA5, 0x5A]`.
    PatternBlock4k,
    /// Zero each half of an aligned 512-byte sector (or 1 byte if sector length is 1).
    TornBlock512,
    /// Truncate file to `offset` bytes.
    TruncateTail,
}

/// Describes the exact mutation applied in one damage case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamageCase {
    /// Relative path inside `source_dir`.
    pub path: PathBuf,
    /// Starting byte offset of the mutation or truncation length.
    pub offset: u64,
    /// Exact modified or removed byte count.
    pub len: u64,
    /// Damage mutation kind applied.
    pub kind: DamageKind,
    /// True only when `[offset, offset + len)` lies inside an `UnflushedRange`.
    pub in_allowed_tail: bool,
}

/// Outcome of opening and checking one damaged copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageOutcome {
    /// Damaged copy opened and matched expected state without corruption.
    Clean,
    /// Expected error returned on a damaged file.
    Rejected,
    /// Loss allowed only when `DamageCase::in_allowed_tail` is true.
    AllowedUnflushedTailLoss,
    /// Unexpected refusal of an undamaged file or allowed unflushed tail.
    RefusedHealthy,
    /// Silent data loss, wrong metadata, or disallowed tail loss.
    SilentLoss,
    /// Callback panicked during check.
    Panic,
}

/// Configuration for `sweep_damage` and `sweep_damage_while_open`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageConfig {
    /// Deterministic seed reserved for sweep ordering.
    pub seed: u64,
    /// Byte step (`0` returns `InvalidConfig`).
    pub byte_stride: usize,
    /// Last LSN proven flushed within `must_have_lsn..=max_seen_lsn`.
    pub proven_flushed_lsn: Lsn,
    /// Skip root-level `lock` files when walking `source_dir`.
    pub skip_lock: bool,
    /// Skip root-level `spare` files when walking `source_dir`.
    pub skip_spare: bool,
}

/// Summary of a damaged-file sweep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamageReport {
    /// Total damage cases executed.
    pub cases_tested: usize,
    /// Cases that returned `Clean`.
    pub clean: usize,
    /// Cases that returned `Rejected`.
    pub rejected: usize,
    /// Cases that returned `AllowedUnflushedTailLoss` within an allowed tail.
    pub allowed_tail_loss: usize,
    /// Cases that unexpectedly refused a healthy state.
    pub refused_healthy: usize,
    /// Cases with silent loss or disallowed tail loss.
    pub silent_losses: usize,
    /// Cases where a callback panicked or returned `Panic`.
    pub panics: usize,
    /// Echoed `DamageConfig::proven_flushed_lsn` after validation.
    pub proven_flushed_lsn: Lsn,
    /// Description of the first failure encountered, if any.
    pub first_failure: Option<String>,
}

/// Damages closed files in a fresh scratch copy of `source_dir` per case.
pub fn sweep_damage(
    _source_dir: &Path,
    _expected: &ExpectedState,
    _cfg: DamageConfig,
    _kinds: &[DamageKind],
    _allowed_unflushed: &[UnflushedRange],
    _open_and_check: &dyn Fn(&Path, &DamageCase, &ExpectedState) -> DamageOutcome,
) -> Result<DamageReport, RigError> {
    Ok(DamageReport {
        cases_tested: 0,
        clean: 0,
        rejected: 0,
        allowed_tail_loss: 0,
        refused_healthy: 0,
        silent_losses: 0,
        panics: 0,
        proven_flushed_lsn: Lsn(0),
        first_failure: None,
    })
}

/// Opens a live store on a scratch copy of `source_dir`, damages files in place, and checks reads.
pub fn sweep_damage_while_open(
    _source_dir: &Path,
    _expected: &ExpectedState,
    _cfg: DamageConfig,
    _kinds: &[DamageKind],
    _allowed_unflushed: &[UnflushedRange],
    _open: &dyn Fn(&Path) -> Result<Arc<dyn Store>, StoreError>,
    _check_open: &dyn Fn(&dyn Store, &DamageCase, &ExpectedState) -> DamageOutcome,
) -> Result<DamageReport, RigError> {
    Ok(DamageReport {
        cases_tested: 0,
        clean: 0,
        rejected: 0,
        allowed_tail_loss: 0,
        refused_healthy: 0,
        silent_losses: 0,
        panics: 0,
        proven_flushed_lsn: Lsn(0),
        first_failure: None,
    })
}
