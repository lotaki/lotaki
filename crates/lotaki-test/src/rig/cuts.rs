//! Power-cut and failed-flush sweepers.

use super::RigError;
use super::record::{
    CutSpec, DiskOp, DiskOrder, DiskSnapshot, FaultKind, KernelWriteModel, PathMap, RecordedTrace,
    RecordingDisk, TearGranularity, replay_phase1,
};
use crate::model::SplitMix64;
use crate::store::FailurePoint;
use lotaki_store::{Lsn, Save, Store, StoreError, Table, Value};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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

pub(crate) struct ScratchDir(PathBuf);

impl ScratchDir {
    pub(crate) fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lotaki_rig_{label}_{}_{stamp}_{seq}",
            std::process::id()
        ));
        // Only fails if the OS temp dir itself is unwritable.
        std::fs::create_dir_all(&path).expect("create scratch dir");
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "callback panicked".to_owned()
    }
}

pub(crate) fn validate_expected(expected: &ExpectedState) -> Result<(), RigError> {
    if expected.must_have_lsn > expected.max_seen_lsn {
        return Err(RigError::InvalidConfig(format!(
            "must_have_lsn {:?} exceeds max_seen_lsn {:?}",
            expected.must_have_lsn, expected.max_seen_lsn
        )));
    }
    let mut prev: Option<Lsn> = None;
    for &(lsn, _) in &expected.rows_by_lsn {
        if let Some(p) = prev
            && lsn <= p
        {
            return Err(RigError::InvalidConfig(format!(
                "rows_by_lsn must be strictly ascending: {p:?} before {lsn:?}"
            )));
        }
        if lsn > expected.max_seen_lsn {
            return Err(RigError::InvalidConfig(format!(
                "rows_by_lsn entry {lsn:?} exceeds max_seen_lsn {:?}",
                expected.max_seen_lsn
            )));
        }
        prev = Some(lsn);
    }
    Ok(())
}

fn validate_cut_cfg(cfg: PowerCutConfig) -> Result<(), RigError> {
    if cfg.stride == 0 {
        return Err(RigError::InvalidConfig("stride must be > 0".to_owned()));
    }
    if cfg.random_subsets > 30 {
        return Err(RigError::InvalidConfig(
            "random_subsets must be <= 30".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn record_first(slot: &mut Option<String>, msg: String) {
    if slot.is_none() {
        *slot = Some(msg);
    }
}

fn merge_report(dst: &mut PowerCutReport, src: &PowerCutReport) {
    dst.states_tested += src.states_tested;
    dst.clean += src.clean;
    dst.silent_losses += src.silent_losses;
    dst.refused_healthy += src.refused_healthy;
    dst.panics += src.panics;
    if dst.first_failure.is_none() {
        dst.first_failure.clone_from(&src.first_failure);
    }
}

fn build_cut_specs(
    base: Option<&DiskSnapshot>,
    trace: &RecordedTrace,
    source_root: &Path,
    cfg: PowerCutConfig,
    start_cut_index: usize,
    scratch: &Path,
) -> Result<Vec<CutSpec>, RigError> {
    let mut rng = SplitMix64::new(cfg.seed);
    let mut cut_points = Vec::new();
    let last = trace.ops.len() - 1;
    let mut idx = start_cut_index.min(last);
    while idx < last {
        cut_points.push(idx);
        idx = idx.saturating_add(cfg.stride);
    }
    cut_points.push(last);

    let tear_unit = match cfg.tear {
        TearGranularity::WholeOp => None,
        TearGranularity::Sector512 => Some(512usize),
        TearGranularity::Block4096 => Some(4096usize),
    };

    let mut specs = Vec::new();
    for cut_index in cut_points {
        match cfg.order {
            DiskOrder::StrictFlushedOnly => {
                specs.push(CutSpec {
                    cut_index,
                    order: cfg.order,
                    tear: cfg.tear,
                    surviving_unflushed: Vec::new(),
                    tear_len: None,
                    seed: rng.next_u64(),
                });
            }
            DiskOrder::OrderedWrites | DiskOrder::DirEntriesImmediate => {
                let probe_dir = scratch.join("probe");
                let probe_map = PathMap::new(source_root, &probe_dir)?;
                let p1 = replay_phase1(base, trace, &probe_map, cut_index)?;
                let mut candidates = vec![Vec::new()];
                if !p1.unflushed_data_ops.is_empty() {
                    candidates.push(p1.unflushed_data_ops.clone());
                    for _ in 0..cfg.random_subsets {
                        let subset = if cfg.order == DiskOrder::OrderedWrites {
                            let prefix = rng.below(p1.unflushed_data_ops.len() + 1);
                            p1.unflushed_data_ops[..prefix].to_vec()
                        } else {
                            p1.unflushed_data_ops
                                .iter()
                                .copied()
                                .filter(|_| rng.chance(1, 2))
                                .collect()
                        };
                        if !candidates.contains(&subset) {
                            candidates.push(subset);
                        }
                    }
                }
                for surviving_unflushed in candidates {
                    let seed = rng.next_u64();
                    specs.push(CutSpec {
                        cut_index,
                        order: cfg.order,
                        tear: cfg.tear,
                        surviving_unflushed: surviving_unflushed.clone(),
                        tear_len: None,
                        seed,
                    });
                    if let Some(unit) = tear_unit
                        && let Some(&last_write) = surviving_unflushed
                            .iter()
                            .rev()
                            .find(|&&i| matches!(trace.ops[i], DiskOp::WriteAllAt { .. }))
                        && let DiskOp::WriteAllAt { bytes, .. } = &trace.ops[last_write]
                        && bytes.len() > unit
                    {
                        let chunks = (bytes.len() - 1) / unit;
                        let tear_len = ((rng.below(chunks) + 1) * unit) as u64;
                        specs.push(CutSpec {
                            cut_index,
                            order: cfg.order,
                            tear: cfg.tear,
                            surviving_unflushed,
                            tear_len: Some(tear_len),
                            seed: rng.next_u64(),
                        });
                    }
                }
            }
        }
    }
    Ok(specs)
}

type FollowUpFn<'a> = &'a dyn Fn(&dyn Store, &ExpectedState) -> Result<ExpectedState, StoreError>;

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "coordinates Cut 1, write_follow_up, Reopen #2, and depth-2 cuts with unified report accounting"
)]
fn run_power_cuts_from(
    base: Option<&DiskSnapshot>,
    trace: &RecordedTrace,
    source_root: &Path,
    expected: &ExpectedState,
    cfg: PowerCutConfig,
    start_cut_index: usize,
    open_and_check: &dyn Fn(&Path, Arc<RecordingDisk>, &ExpectedState) -> OpenOutcome,
    write_follow_up: Option<FollowUpFn<'_>>,
) -> Result<PowerCutReport, RigError> {
    validate_cut_cfg(cfg)?;
    validate_expected(expected)?;
    if trace.ops.is_empty() {
        return Err(RigError::InvalidConfig("trace.ops is empty".to_owned()));
    }

    let scratch = ScratchDir::new("cuts");
    let specs = build_cut_specs(
        base,
        trace,
        source_root,
        cfg,
        start_cut_index,
        scratch.path(),
    )?;
    let mut report = PowerCutReport {
        states_tested: 0,
        clean: 0,
        silent_losses: 0,
        refused_healthy: 0,
        panics: 0,
        first_failure: None,
    };

    for (seq, spec) in specs.into_iter().enumerate() {
        let cut_dir = scratch.path().join(format!("c{seq}"));
        let cut_disk =
            RecordingDisk::materialize_cut_from(base, trace, source_root, &spec, &cut_dir)?;
        let cut1_snapshot = cut_disk.live_snapshot();
        report.states_tested += 1;

        if !cut_disk.synced_exists(&cut_dir) && expected.must_have_lsn == Lsn(0) {
            report.clean += 1;
            continue;
        }

        let open_res = catch_unwind(AssertUnwindSafe(|| {
            open_and_check(&cut_dir, Arc::clone(&cut_disk), expected)
        }));
        let (store, recovered_lsn) = match open_res {
            Err(payload) => {
                report.panics += 1;
                record_first(&mut report.first_failure, panic_message(&*payload));
                continue;
            }
            Ok(OpenOutcome::Refused(err)) => {
                report.refused_healthy += 1;
                record_first(
                    &mut report.first_failure,
                    format!("cut {} refused: {err}", spec.cut_index),
                );
                continue;
            }
            Ok(OpenOutcome::SilentLoss(msg)) => {
                report.silent_losses += 1;
                record_first(&mut report.first_failure, msg);
                continue;
            }
            Ok(OpenOutcome::Opened {
                store,
                recovered_lsn,
            }) => {
                if recovered_lsn < expected.must_have_lsn || recovered_lsn > expected.max_seen_lsn {
                    drop(store);
                    report.silent_losses += 1;
                    record_first(
                        &mut report.first_failure,
                        format!(
                            "recovered LSN {recovered_lsn:?} outside {:?}..={:?}",
                            expected.must_have_lsn, expected.max_seen_lsn
                        ),
                    );
                    continue;
                }
                (store, recovered_lsn)
            }
        };

        let Some(follow_up_fn) = write_follow_up else {
            drop(store);
            report.clean += 1;
            continue;
        };

        let recovery_trace = cut_disk.trace();
        let recovery_end_snapshot = cut_disk.live_snapshot();
        let trimmed_expected = ExpectedState {
            must_have_lsn: recovered_lsn,
            max_seen_lsn: recovered_lsn,
            rows_by_lsn: expected
                .rows_by_lsn
                .iter()
                .filter(|(lsn, _)| *lsn <= recovered_lsn)
                .cloned()
                .collect(),
        };

        let fu_res = catch_unwind(AssertUnwindSafe(|| {
            follow_up_fn(&*store, &trimmed_expected)
        }));
        drop(store);

        let depth2_cfg = PowerCutConfig {
            second_cut: false,
            ..cfg
        };

        let new_expected = match fu_res {
            Err(payload) => {
                report.panics += 1;
                record_first(&mut report.first_failure, panic_message(&*payload));
                continue;
            }
            Ok(Err(err)) => {
                report.refused_healthy += 1;
                record_first(
                    &mut report.first_failure,
                    format!("follow-up refused: {err}"),
                );
                if cfg.second_cut && !recovery_trace.ops.is_empty() {
                    let sub = run_power_cuts_from(
                        Some(&cut1_snapshot),
                        &recovery_trace,
                        &cut_dir,
                        expected,
                        depth2_cfg,
                        0,
                        open_and_check,
                        None,
                    )?;
                    merge_report(&mut report, &sub);
                }
                continue;
            }
            Ok(Ok(ne)) => ne,
        };

        validate_expected(&new_expected)?;
        if new_expected.must_have_lsn < trimmed_expected.must_have_lsn {
            return Err(RigError::InvalidConfig(
                "write_follow_up lowered must_have_lsn".to_owned(),
            ));
        }

        let full_trace = cut_disk.trace();
        let op_start = recovery_trace.ops.len();
        // Cut disks created by materialize_cut carry no armed fault in piece 1.4a,
        // so write_follow_up emits no poison events (preserving R3-S1).
        // Base-snapshot poison support stays in materialize_cut_from for R3-M2.
        let follow_up_trace = RecordedTrace::from_ops(full_trace.ops[op_start..].to_vec());

        // Reopen #2 uses a fresh SyncedOnly clone remapped to reopen2_dir (R3-M1).
        let reopen2_dir = scratch.path().join(format!("r2_{seq}"));
        let reopen2_disk = cut_disk.synced_remapped_clone(&cut_dir, &reopen2_dir);
        let r2_res = catch_unwind(AssertUnwindSafe(|| {
            open_and_check(&reopen2_dir, reopen2_disk, &new_expected)
        }));
        match r2_res {
            Err(payload) => {
                report.panics += 1;
                record_first(&mut report.first_failure, panic_message(&*payload));
            }
            Ok(OpenOutcome::Refused(err)) => {
                report.refused_healthy += 1;
                record_first(
                    &mut report.first_failure,
                    format!("reopen #2 refused: {err}"),
                );
            }
            Ok(OpenOutcome::SilentLoss(msg)) => {
                report.silent_losses += 1;
                record_first(&mut report.first_failure, msg);
            }
            Ok(OpenOutcome::Opened {
                store: s2,
                recovered_lsn: r2_lsn,
            }) => {
                drop(s2);
                if r2_lsn < new_expected.must_have_lsn || r2_lsn > new_expected.max_seen_lsn {
                    report.silent_losses += 1;
                    record_first(
                        &mut report.first_failure,
                        format!(
                            "reopen #2 LSN {r2_lsn:?} outside {:?}..={:?}",
                            new_expected.must_have_lsn, new_expected.max_seen_lsn
                        ),
                    );
                } else {
                    report.clean += 1;
                }
            }
        }

        if cfg.second_cut {
            if !recovery_trace.ops.is_empty() {
                let sub_a = run_power_cuts_from(
                    Some(&cut1_snapshot),
                    &recovery_trace,
                    &cut_dir,
                    expected,
                    depth2_cfg,
                    0,
                    open_and_check,
                    None,
                )?;
                merge_report(&mut report, &sub_a);
            }
            if !follow_up_trace.ops.is_empty() {
                let mut rows_by_lsn = trimmed_expected.rows_by_lsn.clone();
                for (lsn, rows) in &new_expected.rows_by_lsn {
                    if *lsn > recovered_lsn {
                        rows_by_lsn.push((*lsn, rows.clone()));
                    }
                }
                let follow_up_expected = ExpectedState {
                    must_have_lsn: trimmed_expected.must_have_lsn,
                    max_seen_lsn: new_expected.max_seen_lsn,
                    rows_by_lsn,
                };
                let sub_b = run_power_cuts_from(
                    Some(&recovery_end_snapshot),
                    &follow_up_trace,
                    &cut_dir,
                    &follow_up_expected,
                    depth2_cfg,
                    0,
                    open_and_check,
                    None,
                )?;
                merge_report(&mut report, &sub_b);
            }
        }
    }

    Ok(report)
}

/// Generates power-cut states from `trace`, checks recovery, follow-up durability, and optional
/// depth-2 cuts over recovery and follow-up traces.
pub fn run_power_cuts(
    trace: &RecordedTrace,
    source_root: &Path,
    expected: &ExpectedState,
    cfg: PowerCutConfig,
    open_and_check: &dyn Fn(&Path, Arc<RecordingDisk>, &ExpectedState) -> OpenOutcome,
    write_follow_up: &dyn Fn(&dyn Store, &ExpectedState) -> Result<ExpectedState, StoreError>,
) -> Result<PowerCutReport, RigError> {
    run_power_cuts_from(
        None,
        trace,
        source_root,
        expected,
        cfg,
        0,
        open_and_check,
        Some(write_follow_up),
    )
}

enum ContractVerdict {
    Clean,
    SilentLoss(String),
    RefusedHealthy(String),
}

fn check_log_read(
    res: Result<lotaki_store::Log, StoreError>,
    retry: impl FnOnce(Lsn) -> Result<lotaki_store::Log, StoreError>,
    label: &str,
) -> Result<(), String> {
    match res {
        Ok(_) => Ok(()),
        Err(StoreError::Trimmed { oldest }) => retry(Lsn(oldest.0.saturating_sub(1)))
            .map(|_| ())
            .map_err(|e| format!("{label} retry after Trimmed({oldest:?}) failed: {e}")),
        Err(e) => Err(format!("{label} failed: {e}")),
    }
}

fn check_stopped_store(store: &dyn Store) -> ContractVerdict {
    match store.write(&[], Save::Disk) {
        Err(StoreError::Stopped(_)) => {}
        Ok(()) => return ContractVerdict::SilentLoss("write accepted after stop".to_owned()),
        Err(e) => return ContractVerdict::RefusedHealthy(format!("write returned {e}")),
    }
    match store.flush() {
        Err(StoreError::Stopped(_)) => {}
        Ok(lsn) => {
            return ContractVerdict::SilentLoss(format!("flush accepted after stop at {lsn:?}"));
        }
        Err(e) => return ContractVerdict::RefusedHealthy(format!("flush returned {e}")),
    }
    match store.skip_to(store.next()) {
        Err(StoreError::Stopped(_)) => {}
        Ok(()) => return ContractVerdict::SilentLoss("skip_to accepted after stop".to_owned()),
        Err(e) => return ContractVerdict::RefusedHealthy(format!("skip_to returned {e}")),
    }
    match store.trim(Lsn(1)) {
        Err(StoreError::Stopped(_)) => {}
        Ok(lsn) => {
            return ContractVerdict::SilentLoss(format!("trim accepted after stop at {lsn:?}"));
        }
        Err(e) => return ContractVerdict::RefusedHealthy(format!("trim returned {e}")),
    }
    if let Err(e) = store.view() {
        return ContractVerdict::RefusedHealthy(format!("view failed after stop: {e}"));
    }
    if let Err(msg) = check_log_read(store.log(Lsn(0)), |lsn| store.log(lsn), "log") {
        return ContractVerdict::RefusedHealthy(msg);
    }
    if let Err(msg) = check_log_read(
        store.log_of(0, Lsn(0)),
        |lsn| store.log_of(0, lsn),
        "log_of",
    ) {
        return ContractVerdict::RefusedHealthy(msg);
    }
    ContractVerdict::Clean
}

fn check_stopped_with(
    behavior: ExpectedFaultBehavior,
    call_verdict: Option<ContractVerdict>,
    store: Option<&dyn Store>,
) -> ContractVerdict {
    let Some(s) = store else {
        return ContractVerdict::RefusedHealthy(format!("{behavior:?} returned store: None"));
    };
    if let Some(v) = call_verdict {
        return v;
    }
    check_stopped_store(s)
}

fn check_behavior(
    behavior: ExpectedFaultBehavior,
    call_result: &Result<(), StoreError>,
    store: Option<&dyn Store>,
) -> ContractVerdict {
    match behavior {
        ExpectedFaultBehavior::MaybeSavedThenStopped => check_stopped_with(
            behavior,
            match call_result {
                Err(StoreError::MaybeSaved(_)) => None,
                Ok(()) => Some(ContractVerdict::SilentLoss(
                    "expected MaybeSaved, got Ok".to_owned(),
                )),
                Err(e) => Some(ContractVerdict::RefusedHealthy(format!(
                    "expected MaybeSaved, got {e}"
                ))),
            },
            store,
        ),
        ExpectedFaultBehavior::OkThenStopped => check_stopped_with(
            behavior,
            match call_result {
                Ok(()) => None,
                Err(e) => Some(ContractVerdict::RefusedHealthy(format!(
                    "expected Ok, got {e}"
                ))),
            },
            store,
        ),
        ExpectedFaultBehavior::StoppedDirectly => check_stopped_with(
            behavior,
            match call_result {
                Err(StoreError::Stopped(_)) => None,
                Ok(()) => Some(ContractVerdict::SilentLoss(
                    "expected Stopped, got Ok".to_owned(),
                )),
                Err(e) => Some(ContractVerdict::RefusedHealthy(format!(
                    "expected Stopped, got {e}"
                ))),
            },
            store,
        ),
        ExpectedFaultBehavior::AsyncStop => check_stopped_with(
            behavior,
            match call_result {
                Ok(()) | Err(StoreError::Stopped(_)) => None,
                Err(e) => Some(ContractVerdict::RefusedHealthy(format!(
                    "expected Ok or Stopped for AsyncStop, got {e}"
                ))),
            },
            store,
        ),
        ExpectedFaultBehavior::IoOrDamaged => match call_result {
            Err(StoreError::Io(_) | StoreError::Damaged(_)) => ContractVerdict::Clean,
            Ok(()) => ContractVerdict::SilentLoss("expected Io or Damaged, got Ok".to_owned()),
            Err(e) => ContractVerdict::RefusedHealthy(format!("expected Io or Damaged, got {e}")),
        },
        ExpectedFaultBehavior::CloseIoOrMaybeSaved => match call_result {
            Err(StoreError::Io(_) | StoreError::MaybeSaved(_)) => ContractVerdict::Clean,
            Ok(()) => {
                ContractVerdict::SilentLoss("expected Io or MaybeSaved on close, got Ok".to_owned())
            }
            Err(e) => {
                ContractVerdict::RefusedHealthy(format!("expected Io or MaybeSaved, got {e}"))
            }
        },
    }
}

fn record_first_site(report: &mut FailedFlushReport, site: (FaultKind, usize), msg: String) {
    if report.first_failure.is_none() {
        report.first_failure_site = Some(site);
        report.first_failure = Some(msg);
    }
}

/// Fails each matching `FaultKind` call in turn across `workload`, verifies store contracts
/// against `classify`, and feeds `faulted_disk.trace()` into `run_power_cuts`.
#[allow(
    clippy::too_many_lines,
    reason = "single loop handles fault firing, contract checks, store drop, R3-M3 skip, and cut sweep"
)]
pub fn sweep_failed_flushes(
    kinds: &[FaultKind],
    model: KernelWriteModel,
    cut_cfg: PowerCutConfig,
    classify: &dyn Fn(FaultSite) -> ExpectedFaultBehavior,
    workload: &dyn Fn(Arc<RecordingDisk>) -> WorkloadOutcome,
    open_and_check: &dyn Fn(&Path, Arc<RecordingDisk>, &ExpectedState) -> OpenOutcome,
    write_follow_up: &dyn Fn(&dyn Store, &ExpectedState) -> Result<ExpectedState, StoreError>,
) -> Result<FailedFlushReport, RigError> {
    if kinds.is_empty() {
        return Err(RigError::InvalidConfig(
            "kinds must not be empty".to_owned(),
        ));
    }
    validate_cut_cfg(cut_cfg)?;

    let mut report = FailedFlushReport {
        runs_tested: 0,
        power_cut_states_tested: 0,
        clean: 0,
        silent_losses: 0,
        refused_healthy: 0,
        panics: 0,
        first_failure_site: None,
        first_failure: None,
    };

    for &kind in kinds {
        let mut nth = 0usize;
        loop {
            let base = RecordingDisk::new(cut_cfg.seed);
            let faulted = base.with_fault(kind, nth, model);
            let wl_res = catch_unwind(AssertUnwindSafe(|| workload(Arc::clone(&faulted))));
            let outcome = match wl_res {
                Ok(out) => out,
                Err(payload) => {
                    report.runs_tested += 1;
                    report.panics += 1;
                    record_first_site(&mut report, (kind, nth), panic_message(&*payload));
                    break;
                }
            };
            if faulted.fault_fired().is_none() {
                drop(outcome.store);
                break;
            }
            report.runs_tested += 1;

            if let Err(err) = validate_expected(&outcome.expected) {
                drop(outcome.store);
                return Err(err);
            }

            let site = FaultSite {
                kind,
                nth,
                path: faulted.faulted_path(),
                phase: None,
            };
            let cls_res = catch_unwind(AssertUnwindSafe(|| classify(site)));
            let behavior = match cls_res {
                Ok(b) => b,
                Err(payload) => {
                    drop(outcome.store);
                    report.panics += 1;
                    record_first_site(&mut report, (kind, nth), panic_message(&*payload));
                    nth += 1;
                    continue;
                }
            };

            let had_store = outcome.store.is_some();
            let verdict = check_behavior(behavior, &outcome.call_result, outcome.store.as_deref());
            // Drop active store before reading faulted.trace() or running power cuts.
            drop(outcome.store);

            match verdict {
                ContractVerdict::SilentLoss(msg) => {
                    report.silent_losses += 1;
                    record_first_site(&mut report, (kind, nth), msg);
                    nth += 1;
                    continue;
                }
                ContractVerdict::RefusedHealthy(msg) => {
                    report.refused_healthy += 1;
                    record_first_site(&mut report, (kind, nth), msg);
                    nth += 1;
                    continue;
                }
                ContractVerdict::Clean => {}
            }

            // R3-M3: skip power cuts on Lane::create failures where source_root is absent in synced layer.
            let skip_cuts = behavior == ExpectedFaultBehavior::IoOrDamaged
                && !had_store
                && matches!(
                    outcome.call_result,
                    Err(StoreError::Io(_) | StoreError::Damaged(_))
                )
                && outcome.expected.must_have_lsn == Lsn(0)
                && !faulted.synced_exists(&outcome.source_root);
            if skip_cuts {
                report.clean += 1;
                nth += 1;
                continue;
            }

            let trace = faulted.trace();
            if trace.ops.is_empty() {
                report.clean += 1;
                nth += 1;
                continue;
            }

            let start_cut_index = faulted.faulted_at_op_count().expect("fault fired");
            let pc_rep = run_power_cuts_from(
                None,
                &trace,
                &outcome.source_root,
                &outcome.expected,
                cut_cfg,
                start_cut_index,
                open_and_check,
                Some(write_follow_up),
            )?;
            report.power_cut_states_tested += pc_rep.states_tested;
            if pc_rep.panics > 0 {
                report.panics += 1;
                record_first_site(
                    &mut report,
                    (kind, nth),
                    pc_rep.first_failure.expect("first_failure recorded"),
                );
            } else if pc_rep.silent_losses > 0 {
                report.silent_losses += 1;
                record_first_site(
                    &mut report,
                    (kind, nth),
                    pc_rep.first_failure.expect("first_failure recorded"),
                );
            } else if pc_rep.refused_healthy > 0 {
                report.refused_healthy += 1;
                record_first_site(
                    &mut report,
                    (kind, nth),
                    pc_rep.first_failure.expect("first_failure recorded"),
                );
            } else {
                report.clean += 1;
            }
            nth += 1;
        }
    }

    Ok(report)
}
