//! Power-cut and failed-flush sweepers.

use super::RigError;
use super::record::{
    DiskOrder, FaultKind, KernelWriteModel, RecordedTrace, RecordingDisk, TearGranularity,
};
use crate::store::FailurePoint;
use lotaki_store::{Lsn, Store, StoreError, Table, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Acknowledged logical state used to judge recovery after a power cut or fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedState {
    /// Highest transaction LSN acknowledged with `Save::Disk` (or `DropRange`/`flush()`).
    pub must_have_lsn: Lsn,
    /// Highest transaction LSN handed to `Save::Soon` or attempted before the event.
    pub max_seen_lsn: Lsn,
    /// Expected `(table, key, value)` rows sorted by strictly ascending unique `Lsn <= max_seen_lsn`.
    #[allow(
        clippy::type_complexity,
        reason = "matches public field type specified in brief 1.4"
    )]
    pub rows_by_lsn: Vec<(Lsn, Vec<(Table, Vec<u8>, Value)>)>,
}

/// Outcome of opening and verifying one power-cut image against `ExpectedState`.
pub enum OpenOutcome {
    /// Opened cleanly and matched `rows_by_lsn` at `recovered_lsn`.
    Opened {
        /// Opened store handle.
        store: Arc<dyn Store>,
        /// Recovered whole-group LSN.
        recovered_lsn: Lsn,
    },
    /// Refused to open with a typed error.
    Refused(StoreError),
    /// Opened cleanly, but lost acknowledged data or returned wrong metadata/bytes.
    SilentLoss(String),
}

/// Configuration for `run_power_cuts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerCutConfig {
    /// Deterministic seed for subset and tear choices.
    pub seed: u64,
    /// Durability ordering model.
    pub order: DiskOrder,
    /// Tear granularity applied to unflushed writes.
    pub tear: TearGranularity,
    /// Sample stride over cut points (`0` returns `InvalidConfig`).
    pub stride: usize,
    /// Random subsets of unflushed operations per cut point (`> 30` returns `InvalidConfig`).
    pub random_subsets: usize,
    /// If true, also cut recovery and follow-up ops (stopping strictly at depth 2).
    pub second_cut: bool,
}

/// Summary of a power-cut sweep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerCutReport {
    /// Total power-cut states evaluated.
    pub states_tested: usize,
    /// States that passed every check.
    pub clean: usize,
    /// States that lost acknowledged data or returned wrong data.
    pub silent_losses: usize,
    /// States that unexpectedly refused a healthy cut or follow-up.
    pub refused_healthy: usize,
    /// States where a callback panicked.
    pub panics: usize,
    /// Description of the first failure encountered, if any.
    pub first_failure: Option<String>,
}

/// Metadata passed to `classify` when `sweep_failed_flushes` verifies a triggered fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaultSite {
    /// Faulted `Disk`/`DiskFile` method kind.
    pub kind: FaultKind,
    /// 0-indexed call number matching `kind`.
    pub nth: usize,
    /// Normalized path of the faulted call (empty for `RandomSeed`).
    pub path: PathBuf,
    /// Optional `FailurePoint` when uniquely identifiable from context.
    pub phase: Option<FailurePoint>,
}

/// Expected store contract for a faulted call site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedFaultBehavior {
    /// Pre-visibility `write`/`flush`: expects `Err(MaybeSaved(_))`, then `Stopped`.
    MaybeSavedThenStopped,
    /// Post-visibility `write`/`flush`: expects `Ok(())`, then `Stopped`.
    OkThenStopped,
    /// `trim`: expects `Err(Stopped(_))` on the failing call and after.
    StoppedDirectly,
    /// `create`/`open`: expects `Err(Io(_))` or `Err(Damaged(_))`.
    IoOrDamaged,
    /// `close`: expects `Err(Io(_))` or `Err(MaybeSaved(_))`.
    CloseIoOrMaybeSaved,
    /// Background `reached` worker: sync call may return `Ok(())`; later writes return `Stopped`.
    AsyncStop,
}

/// Return value from `sweep_failed_flushes`'s `workload` closure.
pub struct WorkloadOutcome {
    /// Lane root path used by `workload` on the injected `RecordingDisk`.
    pub source_root: PathBuf,
    /// Active store handle if still open; `None` after `close` or failed `create`/`open`.
    pub store: Option<Arc<dyn Store>>,
    /// Logical state covering pre-fault acks and attempted/in-flight transactions.
    pub expected: ExpectedState,
    /// Result of the faulted call.
    pub call_result: Result<(), StoreError>,
}

/// Summary of a failed-flush sweep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedFlushReport {
    /// Total `(kind, nth)` fault runs evaluated.
    pub runs_tested: usize,
    /// Total power-cut states checked across all fault runs.
    pub power_cut_states_tested: usize,
    /// Fault runs that passed every contract and power-cut check.
    pub clean: usize,
    /// Fault runs with silent data loss or contract violation.
    pub silent_losses: usize,
    /// Fault runs that unexpectedly refused a healthy state.
    pub refused_healthy: usize,
    /// Fault runs where a callback panicked.
    pub panics: usize,
    /// First failing `(kind, nth)` site, if any.
    pub first_failure_site: Option<(FaultKind, usize)>,
    /// Description of the first failure encountered, if any.
    pub first_failure: Option<String>,
}

/// Generates power-cut states from `trace`, checks recovery, follow-up durability, and optional
/// depth-2 cuts over recovery and follow-up traces.
pub fn run_power_cuts(
    _trace: &RecordedTrace,
    _source_root: &Path,
    _expected: &ExpectedState,
    _cfg: PowerCutConfig,
    _open_and_check: &dyn Fn(&Path, Arc<RecordingDisk>, &ExpectedState) -> OpenOutcome,
    _write_follow_up: &dyn Fn(&dyn Store, &ExpectedState) -> Result<ExpectedState, StoreError>,
) -> Result<PowerCutReport, RigError> {
    panic!("not implemented")
}

/// Fails each matching `FaultKind` call in turn across `workload`, verifies store contracts
/// against `classify`, and feeds `faulted_disk.trace()` into `run_power_cuts`.
pub fn sweep_failed_flushes(
    _kinds: &[FaultKind],
    _model: KernelWriteModel,
    _cut_cfg: PowerCutConfig,
    _classify: &dyn Fn(FaultSite) -> ExpectedFaultBehavior,
    _workload: &dyn Fn(Arc<RecordingDisk>) -> WorkloadOutcome,
    _open_and_check: &dyn Fn(&Path, Arc<RecordingDisk>, &ExpectedState) -> OpenOutcome,
    _write_follow_up: &dyn Fn(&dyn Store, &ExpectedState) -> Result<ExpectedState, StoreError>,
) -> Result<FailedFlushReport, RigError> {
    panic!("not implemented")
}
