//! Damaged-file sweepers for closed and open stores.

use super::RigError;
use super::cuts::{ExpectedState, ScratchDir, panic_message, record_first, validate_expected};
use super::record::{UnflushedRange, normalize_path, rig_io};
use lotaki_store::{Lsn, Store, StoreError};
use std::any::Any;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

const BLOCK_4K: u64 = 4096;
const SECTOR_512: u64 = 512;
const PATTERN_4K: [u8; 2] = [0xA5, 0x5A];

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

impl DamageReport {
    fn new(proven_flushed_lsn: Lsn) -> Self {
        Self {
            cases_tested: 0,
            clean: 0,
            rejected: 0,
            allowed_tail_loss: 0,
            refused_healthy: 0,
            silent_losses: 0,
            panics: 0,
            proven_flushed_lsn,
            first_failure: None,
        }
    }
}

fn invalid(msg: String) -> RigError {
    RigError::InvalidConfig(msg)
}

fn walk_files(
    base: &Path,
    cur: &Path,
    cfg: DamageConfig,
    out: &mut Vec<(PathBuf, u64)>,
) -> Result<(), RigError> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(cur).map_err(rig_io)? {
        let entry = entry.expect("read dir entry");
        entries.push(entry.path());
    }
    entries.sort();

    for path in entries {
        let meta = fs::symlink_metadata(&path).expect("entry metadata");
        let ft = meta.file_type();
        let rel = path
            .strip_prefix(base)
            .expect("walked path stays under source_dir")
            .to_path_buf();
        if ft.is_symlink() {
            return Err(invalid(format!(
                "symlink inside source_dir: {}",
                rel.display()
            )));
        }
        if ft.is_dir() {
            walk_files(base, &path, cfg, out)?;
        } else if ft.is_file() {
            let skip = (cfg.skip_lock && rel == Path::new("lock"))
                || (cfg.skip_spare && rel == Path::new("spare"));
            if !skip {
                out.push((rel, meta.len()));
            }
        } else {
            return Err(invalid(format!(
                "unsupported entry inside source_dir: {}",
                rel.display()
            )));
        }
    }
    Ok(())
}

fn validate_and_plan(
    source_dir: &Path,
    expected: &ExpectedState,
    cfg: DamageConfig,
    kinds: &[DamageKind],
    allowed_unflushed: &[UnflushedRange],
) -> Result<Vec<DamageCase>, RigError> {
    validate_expected(expected)?;
    if cfg.byte_stride == 0 {
        return Err(invalid("byte_stride must be > 0".to_owned()));
    }
    if cfg.proven_flushed_lsn < expected.must_have_lsn
        || cfg.proven_flushed_lsn > expected.max_seen_lsn
    {
        return Err(invalid(format!(
            "proven_flushed_lsn {:?} outside {:?}..={:?}",
            cfg.proven_flushed_lsn, expected.must_have_lsn, expected.max_seen_lsn
        )));
    }
    if kinds.is_empty() {
        return Err(invalid("kinds must not be empty".to_owned()));
    }

    let root_meta = fs::symlink_metadata(source_dir)
        .map_err(|e| invalid(format!("source_dir inaccessible: {e}")))?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err(invalid(
            "source_dir must be a non-symlink directory".to_owned(),
        ));
    }

    let mut files = Vec::new();
    walk_files(source_dir, source_dir, cfg, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut allowed = Vec::with_capacity(allowed_unflushed.len());
    for range in allowed_unflushed {
        if range.path.is_absolute()
            || range
                .path
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(invalid(format!(
                "invalid UnflushedRange path: {}",
                range.path.display()
            )));
        }
        let norm = normalize_path(&range.path);
        let meta = fs::symlink_metadata(source_dir.join(&norm))
            .map_err(|e| invalid(format!("UnflushedRange path {}: {e}", norm.display())))?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err(invalid(format!(
                "UnflushedRange path must be a regular file: {}",
                norm.display()
            )));
        }
        allowed.push(UnflushedRange {
            path: norm,
            from_offset: range.from_offset,
        });
    }

    Ok(build_cases(&files, cfg, kinds, &allowed))
}

fn push_case(
    cases: &mut Vec<DamageCase>,
    rel: &Path,
    file_len: u64,
    offset: u64,
    len: u64,
    kind: DamageKind,
    allowed: &[UnflushedRange],
) {
    let in_allowed_tail = allowed.iter().any(|r| {
        r.path == rel
            && offset >= r.from_offset
            && offset.checked_add(len).is_some_and(|e| e <= file_len)
    });
    cases.push(DamageCase {
        path: rel.to_path_buf(),
        offset,
        len,
        kind,
        in_allowed_tail,
    });
}

fn build_cases(
    files: &[(PathBuf, u64)],
    cfg: DamageConfig,
    kinds: &[DamageKind],
    allowed: &[UnflushedRange],
) -> Vec<DamageCase> {
    let step = cfg.byte_stride as u64;
    let mut cases = Vec::new();
    for (rel, file_len) in files {
        let len = *file_len;
        if len == 0 {
            continue;
        }
        for &kind in kinds {
            match kind {
                DamageKind::BitFlip | DamageKind::ZeroByte | DamageKind::FfByte => {
                    let mut off = 0_u64;
                    while off < len {
                        push_case(&mut cases, rel, len, off, 1, kind, allowed);
                        off = off.saturating_add(step);
                    }
                }
                DamageKind::ZeroBlock4k | DamageKind::PatternBlock4k => {
                    let mut start = 0_u64;
                    while start < len {
                        let span = start.saturating_add(BLOCK_4K).min(len) - start;
                        push_case(&mut cases, rel, len, start, span, kind, allowed);
                        start = start.saturating_add(BLOCK_4K);
                    }
                }
                DamageKind::TornBlock512 => {
                    let mut start = 0_u64;
                    while start < len {
                        let sector_len = start.saturating_add(SECTOR_512).min(len) - start;
                        if sector_len == 1 {
                            push_case(&mut cases, rel, len, start, 1, kind, allowed);
                        } else {
                            let split = sector_len / 2;
                            push_case(
                                &mut cases,
                                rel,
                                len,
                                start + split,
                                sector_len - split,
                                kind,
                                allowed,
                            );
                            push_case(&mut cases, rel, len, start, split, kind, allowed);
                        }
                        start = start.saturating_add(SECTOR_512);
                    }
                }
                DamageKind::TruncateTail => {
                    let mut offsets = Vec::new();
                    let mut off = 0_u64;
                    while off < len {
                        offsets.push(off);
                        off = off.saturating_add(step);
                    }
                    let last = len - 1;
                    if offsets.last().copied() != Some(last) {
                        offsets.push(last);
                    }
                    for off in offsets {
                        push_case(&mut cases, rel, len, off, len - off, kind, allowed);
                    }
                }
            }
        }
    }
    cases
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), RigError> {
    fs::create_dir_all(dst).expect("create scratch subdir");
    for entry in fs::read_dir(src).expect("read source dir") {
        let entry = entry.expect("read source entry");
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type().expect("source entry type").is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(rig_io)?;
        }
    }
    Ok(())
}

fn write_at(file: &mut fs::File, offset: u64, bytes: &[u8]) {
    file.seek(SeekFrom::Start(offset))
        .expect("seek scratch file");
    file.write_all(bytes).expect("write scratch file");
}

fn apply_damage(dir: &Path, case: &DamageCase) -> Result<(), RigError> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.join(&case.path))
        .map_err(rig_io)?;
    match case.kind {
        DamageKind::TruncateTail => file.set_len(case.offset).expect("truncate scratch file"),
        DamageKind::BitFlip => {
            let mut buf = [0_u8; 1];
            file.seek(SeekFrom::Start(case.offset))
                .expect("seek scratch file");
            file.read_exact(&mut buf).expect("read scratch byte");
            buf[0] ^= 0x01;
            write_at(&mut file, case.offset, &buf);
        }
        DamageKind::ZeroByte => write_at(&mut file, case.offset, &[0x00]),
        DamageKind::FfByte => write_at(&mut file, case.offset, &[0xFF]),
        DamageKind::ZeroBlock4k | DamageKind::TornBlock512 => {
            let count = usize::try_from(case.len).expect("damage block fits in usize");
            write_at(&mut file, case.offset, &vec![0_u8; count]);
        }
        DamageKind::PatternBlock4k => {
            let count = usize::try_from(case.len).expect("damage block fits in usize");
            let buf: Vec<u8> = (0..count).map(|i| PATTERN_4K[i & 1]).collect();
            write_at(&mut file, case.offset, &buf);
        }
    }
    Ok(())
}

fn record_outcome(
    report: &mut DamageReport,
    case: &DamageCase,
    res: Result<DamageOutcome, Box<dyn Any + Send>>,
) {
    match res {
        Err(payload) => {
            report.panics += 1;
            record_first(
                &mut report.first_failure,
                format!(
                    "{:?} {} offset {}: {}",
                    case.kind,
                    case.path.display(),
                    case.offset,
                    panic_message(&*payload)
                ),
            );
        }
        Ok(DamageOutcome::Clean) => report.clean += 1,
        Ok(DamageOutcome::Rejected) => report.rejected += 1,
        Ok(DamageOutcome::AllowedUnflushedTailLoss) => {
            if case.in_allowed_tail {
                report.allowed_tail_loss += 1;
            } else {
                report.silent_losses += 1;
                record_first(
                    &mut report.first_failure,
                    format!(
                        "disallowed tail loss: {:?} {} offset {} len {}",
                        case.kind,
                        case.path.display(),
                        case.offset,
                        case.len
                    ),
                );
            }
        }
        Ok(DamageOutcome::RefusedHealthy) => {
            report.refused_healthy += 1;
            record_first(
                &mut report.first_failure,
                format!(
                    "refused healthy: {:?} {} offset {}",
                    case.kind,
                    case.path.display(),
                    case.offset
                ),
            );
        }
        Ok(DamageOutcome::SilentLoss) => {
            report.silent_losses += 1;
            record_first(
                &mut report.first_failure,
                format!(
                    "silent loss: {:?} {} offset {} len {}",
                    case.kind,
                    case.path.display(),
                    case.offset,
                    case.len
                ),
            );
        }
        Ok(DamageOutcome::Panic) => {
            report.panics += 1;
            record_first(
                &mut report.first_failure,
                format!(
                    "panic outcome: {:?} {} offset {}",
                    case.kind,
                    case.path.display(),
                    case.offset
                ),
            );
        }
    }
}

/// Damages closed files in a fresh scratch copy of `source_dir` per case.
pub fn sweep_damage(
    source_dir: &Path,
    expected: &ExpectedState,
    cfg: DamageConfig,
    kinds: &[DamageKind],
    allowed_unflushed: &[UnflushedRange],
    open_and_check: &dyn Fn(&Path, &DamageCase, &ExpectedState) -> DamageOutcome,
) -> Result<DamageReport, RigError> {
    let cases = validate_and_plan(source_dir, expected, cfg, kinds, allowed_unflushed)?;
    let mut report = DamageReport::new(cfg.proven_flushed_lsn);
    for case in cases {
        report.cases_tested += 1;
        let scratch = ScratchDir::new("dmg");
        copy_dir_all(source_dir, scratch.path())?;
        apply_damage(scratch.path(), &case)?;
        let res = catch_unwind(AssertUnwindSafe(|| {
            open_and_check(scratch.path(), &case, expected)
        }));
        record_outcome(&mut report, &case, res);
    }
    Ok(report)
}

/// Opens a live store on a scratch copy of `source_dir`, damages files in place, and checks reads.
#[allow(
    clippy::type_complexity,
    reason = "matches public signature specified in brief 1.4"
)]
pub fn sweep_damage_while_open(
    source_dir: &Path,
    expected: &ExpectedState,
    cfg: DamageConfig,
    kinds: &[DamageKind],
    allowed_unflushed: &[UnflushedRange],
    open: &dyn Fn(&Path) -> Result<Arc<dyn Store>, StoreError>,
    check_open: &dyn Fn(&dyn Store, &DamageCase, &ExpectedState) -> DamageOutcome,
) -> Result<DamageReport, RigError> {
    let cases = validate_and_plan(source_dir, expected, cfg, kinds, allowed_unflushed)?;
    let mut report = DamageReport::new(cfg.proven_flushed_lsn);
    for case in cases {
        report.cases_tested += 1;
        let scratch = ScratchDir::new("dmg_open");
        copy_dir_all(source_dir, scratch.path())?;
        let open_res = catch_unwind(AssertUnwindSafe(|| open(scratch.path())));
        let store = match open_res {
            Err(payload) => {
                report.panics += 1;
                record_first(
                    &mut report.first_failure,
                    format!("open panicked: {}", panic_message(&*payload)),
                );
                continue;
            }
            Ok(Err(err)) => {
                report.refused_healthy += 1;
                record_first(
                    &mut report.first_failure,
                    format!("open refused healthy: {err}"),
                );
                continue;
            }
            Ok(Ok(store)) => store,
        };
        apply_damage(scratch.path(), &case)?;
        let res = catch_unwind(AssertUnwindSafe(|| check_open(&*store, &case, expected)));
        drop(store);
        record_outcome(&mut report, &case, res);
    }
    Ok(report)
}
