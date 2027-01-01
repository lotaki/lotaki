//! File-backed lane implementing `Store`.

use crate::check::{self, Named};
use crate::log::{
    self, BLOCK_BYTES, GroupFrame, GroupKind, GroupSpec, LaneManifest, LogFileEntry, LogHeader,
    LogPoint, ReachedBlock, SKIP_RECORD_KIND,
};
use crate::standin::{
    AT_INDEX, AtLoc, STANDIN_FILE, StandinBackend, TABLE_NAMES, TableBackend, TableDump,
    check as inv, damaged, len_to_usize, read_all, table_mut, table_name, table_ref, to_u32,
    to_usize, u32_le, u64_le, write_atomic,
};
use crate::{
    Change, Disk, DiskFile, Expect, LaneOptions, Log, Logged, Lsn, OpenMode, Reader, Save, Store,
    StoreError, Table, Tables, Transaction, Value, View, xxh3,
};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Bound::{Excluded, Included, Unbounded};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const BLOCK_U64: u64 = BLOCK_BYTES as u64;
const REACHED_LEN: u64 = BLOCK_U64.wrapping_mul(2);
const QUIET_PAD: [u8; BLOCK_BYTES - log::GROUP_HEADER_BYTES] =
    [0u8; BLOCK_BYTES - log::GROUP_HEADER_BYTES];

type Tree = BTreeMap<Vec<u8>, Value>;
type Trees = [Arc<Tree>; 11];
type AtMap = BTreeMap<(u64, u64), AtLoc>;
type TxSlice<'a> = (Lsn, Vec<u64>, &'a [u8]);
type ChainMap = BTreeMap<Lsn, (u64, u64)>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn next_generation(cur: u64) -> Result<u64, StoreError> {
    cur.checked_add(1)
        .ok_or_else(|| StoreError::Io("manifest generation overflow".to_owned()))
}

fn missing_lsn_err(src: &str, expected: Lsn, end: Lsn) -> StoreError {
    if expected <= end {
        damaged(&format!(
            "{src}: invalid chain boundary at LSN {} (readable end {}, missing 0)",
            expected.0, end.0
        ))
    } else {
        damaged(&format!(
            "{src}: expected LSN {}, readable end {}, missing {}",
            expected.0,
            end.0,
            expected.0.saturating_sub(end.0)
        ))
    }
}

fn boundary_err(seg_num: u64, next: LogFileEntry, last_chain: LogPoint, why: &str) -> StoreError {
    let src = format!(
        "segment {} before {} ({why})",
        log::segment_filename(seg_num),
        log::segment_filename(next.number)
    );
    if next.prev_lsn == last_chain.lsn && next.prev_hash != last_chain.hash {
        damaged(&format!(
            "{src}: hash mismatch at LSN {} (readable end {}, missing 0)",
            next.prev_lsn.0, last_chain.lsn.0
        ))
    } else {
        missing_lsn_err(&src, next.prev_lsn, last_chain.lsn)
    }
}

fn parent_of(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

fn new_dir_of(path: &Path) -> Result<PathBuf, StoreError> {
    let mut name = path
        .file_name()
        .ok_or_else(|| StoreError::Io("invalid lane path".to_owned()))?
        .to_os_string();
    name.push(".new");
    Ok(parent_of(path).join(name))
}

fn remove_new_if_exists(disk: &dyn Disk, path: &Path) -> Result<PathBuf, StoreError> {
    let tmp = new_dir_of(path)?;
    if disk.exists(&tmp)? {
        disk.remove_dir_all(&tmp)?;
        disk.sync_dir(parent_of(path))?;
    }
    Ok(tmp)
}

fn parse_seg_num(stem: &str, name: &str) -> Option<u64> {
    let val = stem.parse::<u64>().ok()?;
    let ok = stem.len() == 10
        && stem.bytes().all(|b| b.is_ascii_digit())
        && val >= 1
        && log::segment_filename(val) == name;
    ok.then_some(val)
}

fn valid_tenants(t: &[u64]) -> bool {
    t.last().is_some_and(|&last| last != u64::MAX) && t.is_sorted_by(|a, b| a < b)
}

fn change_table(c: &Change) -> Table {
    match c {
        Change::Put { table, .. }
        | Change::Delete { table, .. }
        | Change::DropRange { table, .. } => *table,
    }
}

fn read_block(file: &dyn DiskFile, offset: u64) -> Result<[u8; BLOCK_BYTES], StoreError> {
    let mut buf = [0u8; BLOCK_BYTES];
    file.read_exact_at(offset, &mut buf)?;
    Ok(buf)
}

fn write_manifests(disk: &dyn Disk, dir: &Path, m: &LaneManifest) -> Result<(), StoreError> {
    log::encode_lane_manifest(m).and_then(|bytes| {
        write_atomic(disk, dir, "lane.a", &bytes)?;
        write_atomic(disk, dir, "lane.b", &bytes)
    })
}

fn write_spare(disk: &dyn Disk, dir: &Path, bytes: u64) -> Result<(), StoreError> {
    const CHUNK: u64 = 64 * 1024;
    if bytes == 0 {
        return Ok(());
    }
    let spare = disk.open_file(&dir.join("spare"), OpenMode::CreateNew)?;
    let mut rem = bytes;
    let mut off = 0u64;
    if rem >= CHUNK {
        let full = vec![0u8; len_to_usize(CHUNK)];
        while rem >= CHUNK {
            spare.write_all_at(off, &full)?;
            off = off.saturating_add(CHUNK);
            rem = rem.saturating_sub(CHUNK);
        }
    }
    if rem > 0 {
        let tail = vec![0u8; len_to_usize(rem)];
        spare.write_all_at(off, &tail)?;
    }
    spare.sync_all()
}

fn sync_table_dirs(disk: &dyn Disk, path: &Path) -> Result<(), StoreError> {
    let tables = path.join("tables");
    for name in TABLE_NAMES {
        disk.sync_dir(&tables.join(name))?;
    }
    disk.sync_dir(&tables)?;
    disk.sync_dir(path)
}

fn create_segment(
    disk: &dyn Disk,
    dir: &Path,
    db_id: [u8; 16],
    lane_id: u32,
    number: u64,
) -> Result<OpenSeg, StoreError> {
    let seed = disk.random_seed()?;
    let file = disk.open_file(
        &dir.join(log::segment_filename(number)),
        OpenMode::CreateNew,
    )?;
    let hdr = LogHeader {
        lane_id,
        number,
        db_id,
        seed,
    };
    file.write_all_at(0, &log::encode_log_header(&hdr))?;
    file.sync_all()?;
    Ok(OpenSeg {
        number,
        seed,
        file,
        len: BLOCK_U64,
    })
}

fn lock_lease(disk: &dyn Disk, path: &Path) -> Result<Arc<LaneLease>, StoreError> {
    let f = disk.open_file(&path.join("lock"), OpenMode::OpenOrCreate)?;
    f.try_lock_exclusive()
        .map_err(|_| StoreError::Io("lane is already open".to_owned()))?;
    Ok(Arc::new(LaneLease { _lock: f }))
}

fn apply_unchecked(tree: &mut Tree, c: &Change) {
    match c {
        Change::Put { key, value, .. } => {
            tree.insert(key.clone(), value.clone());
        }
        Change::Delete { key, .. } => {
            tree.remove(key);
        }
        Change::DropRange { from, to, .. } => {
            tree.retain(|k, _| k.as_slice() < from.as_slice() || k.as_slice() >= to.as_slice());
        }
    }
}

fn apply_change(tree: &mut Tree, c: &Change) -> Result<(), StoreError> {
    if let Change::Put {
        table, key, expect, ..
    }
    | Change::Delete { table, key, expect } = c
    {
        let got = tree.get(key).map(|v| v.lsn);
        let ok = match expect {
            Expect::Any => true,
            Expect::Absent => got.is_none(),
            Expect::At(lsn) => got == Some(*lsn),
        };
        if !ok {
            return Err(StoreError::Replaced {
                table: *table,
                key: key.clone(),
                there: got,
            });
        }
    }
    apply_unchecked(tree, c);
    Ok(())
}

fn parse_group_txs<'a>(
    reader: &dyn Reader,
    frame: &GroupFrame<'a>,
) -> Result<Vec<TxSlice<'a>>, StoreError> {
    let (mut rem, mut at, mut out) = (frame.contents, frame.first, Vec::new());
    let expected = frame.last.0.saturating_sub(frame.first.0).saturating_add(1);
    while !rem.is_empty() {
        let (len, tenants) = reader
            .first(at, rem)
            .ok_or_else(|| damaged("reader rejected group"))?;
        inv(len > 0 && valid_tenants(&tenants), "bad tx in group")?;
        let (rec, rest) = rem
            .split_at_checked(len)
            .ok_or_else(|| damaged("tx exceeds group"))?;
        out.push((at, tenants, rec));
        rem = rest;
        at = Lsn(at.0.saturating_add(1));
    }
    inv(out.len() as u64 == expected, "tx count mismatch")?;
    Ok(out)
}

fn align_frame(
    off: u64,
    last: Lsn,
    flushed: Lsn,
    before: u64,
    lane_id: u32,
    seed: u64,
    out: &mut Vec<u8>,
) -> Result<(), StoreError> {
    if (off & 4_095) != 0 {
        log::encode_filling(off, last, flushed, before, lane_id, seed)
            .map(|(b, _)| out.extend_from_slice(&b))
    } else {
        Ok(())
    }
}

fn encode_quiet(last: Lsn, before: u64, lane_id: u32, seed: u64) -> Result<Vec<u8>, StoreError> {
    let first = Lsn(last.0.saturating_add(1));
    let spec = GroupSpec {
        kind: GroupKind::Quiet,
        first,
        last,
        flushed: last,
        before,
        lane_id,
        seed,
        contents: &QUIET_PAD,
    };
    log::encode_group(&spec).map(|(b, _)| b)
}

fn has_valid_group_checksum(slice: &[u8], seed: u64) -> bool {
    let Some((h, rest)) = slice.split_at_checked(log::GROUP_HEADER_BYTES) else {
        return false;
    };
    if h.get(..4) != Some(log::GROUP_MAGIC.as_slice()) {
        return false;
    }
    let Some((body, _)) = rest.split_at_checked(to_usize(u32_le(h, 4))) else {
        return false;
    };
    let body_sum = xxh3::hash64_with_seed(body, seed);
    h.get(..48)
        .is_some_and(|p| xxh3::hash64_with_seed(p, body_sum) == u64_le(h, 48))
}

struct WalkedTxGroup {
    seg_num: u64,
    offset: usize,
    first: Lsn,
    last: Lsn,
    hash: u64,
    is_jump: bool,
    contents: Vec<u8>,
}

struct SegWalk {
    last_chain: LogPoint,
    last_tx: Lsn,
    expected_tx_first: Lsn,
    last_was_quiet: bool,
    trailing_damage: bool,
    claimed_flushed: Vec<Lsn>,
    chain_points: ChainMap,
    groups: Vec<WalkedTxGroup>,
}

fn is_valid_pad(f: &GroupFrame<'_>, lc: LogPoint) -> bool {
    f.first.0 == lc.lsn.0.saturating_add(1) && f.last == lc.lsn && f.before == lc.hash
}

fn scan_trailing_flushed(bytes: &[u8], off: usize, seed: u64, lane_id: u32, out: &mut Vec<Lsn>) {
    let mut scan = if off.is_multiple_of(BLOCK_BYTES) {
        off.saturating_add(BLOCK_BYTES)
    } else {
        off.next_multiple_of(BLOCK_BYTES)
    };
    while scan < bytes.len() {
        if let Some(f) = bytes
            .get(scan..)
            .and_then(|s| log::decode_group(s, seed, lane_id).ok())
            && f.flushed.0 > 0
        {
            out.push(f.flushed);
        }
        scan = scan.saturating_add(BLOCK_BYTES);
    }
}

fn skip_damaged_filling(
    bytes: &[u8],
    off: usize,
    seed: u64,
    lane_id: u32,
    st: &SegWalk,
) -> Option<usize> {
    let rem = BLOCK_BYTES.wrapping_sub(off & 4_095);
    let next_4k = off.saturating_add(rem);
    let skip = if rem >= log::GROUP_HEADER_BYTES {
        next_4k
    } else {
        next_4k.saturating_add(BLOCK_BYTES)
    };
    let after = bytes
        .get(skip..)
        .and_then(|s| log::decode_group(s, seed, lane_id).ok())?;
    let tx_ok = after.kind == GroupKind::Transactions
        && after.first == st.expected_tx_first
        && after.before == st.last_chain.hash;
    let quiet_ok = after.kind == GroupKind::Quiet && is_valid_pad(&after, st.last_chain);
    (tx_ok || quiet_ok).then_some(skip)
}

fn record_tx_frame(
    st: &mut SegWalk,
    seg_num: u64,
    off: usize,
    frame: &GroupFrame<'_>,
    reader: &dyn Reader,
) -> Result<(), StoreError> {
    inv(
        frame.before == st.last_chain.hash && frame.first == st.expected_tx_first,
        "log chain break",
    )?;
    let is_jump = frame.contents.first() == Some(&SKIP_RECORD_KIND);
    let parsed = if is_jump {
        log::decode_jump_payload(frame.first, frame.contents).map(|t| st.expected_tx_first = t)
    } else {
        parse_group_txs(reader, frame).map(|_| {
            st.last_tx = frame.last;
            st.expected_tx_first = Lsn(frame.last.0.saturating_add(1));
        })
    };
    parsed.map(|()| {
        st.last_chain = LogPoint {
            lsn: frame.last,
            hash: frame.hash,
        };
        st.last_was_quiet = false;
        st.chain_points.insert(
            frame.last,
            (frame.hash, off.saturating_add(frame.wire_len) as u64),
        );
        st.groups.push(WalkedTxGroup {
            seg_num,
            offset: off,
            first: frame.first,
            last: frame.last,
            hash: frame.hash,
            is_jump,
            contents: frame.contents.to_vec(),
        });
    })
}

fn walk_segment(
    seg_num: u64,
    bytes: &[u8],
    seed: u64,
    lane_id: u32,
    entry: LogFileEntry,
    next_entry: Option<LogFileEntry>,
    reader: &dyn Reader,
) -> Result<SegWalk, StoreError> {
    let mut st = SegWalk {
        last_chain: LogPoint {
            lsn: entry.prev_lsn,
            hash: entry.prev_hash,
        },
        last_tx: Lsn(0),
        expected_tx_first: entry.first_lsn,
        last_was_quiet: false,
        trailing_damage: false,
        claimed_flushed: Vec::new(),
        chain_points: BTreeMap::from([(entry.prev_lsn, (entry.prev_hash, BLOCK_U64))]),
        groups: Vec::new(),
    };
    let done = |s: &SegWalk| {
        next_entry.is_some_and(|n| {
            s.last_chain.lsn == n.prev_lsn
                && s.last_chain.hash == n.prev_hash
                && s.expected_tx_first == n.first_lsn
        })
    };
    let mut off = BLOCK_BYTES;
    while !done(&st)
        && let Some(slice) = bytes.get(off..)
        && !slice.is_empty()
    {
        let frame = match log::decode_group(slice, seed, lane_id) {
            Ok(f) => f,
            Err(e) => {
                if has_valid_group_checksum(slice, seed) {
                    return Err(e);
                }
                if let Some(skip) = skip_damaged_filling(bytes, off, seed, lane_id, &st) {
                    off = skip;
                    continue;
                }
                if let Some(next) = next_entry {
                    return Err(boundary_err(seg_num, next, st.last_chain, "damaged"));
                }
                st.trailing_damage = true;
                scan_trailing_flushed(bytes, off, seed, lane_id, &mut st.claimed_flushed);
                break;
            }
        };
        if frame.flushed.0 > 0 {
            st.claimed_flushed.push(frame.flushed);
        }
        match frame.kind {
            GroupKind::Filling => {
                inv(is_valid_pad(&frame, st.last_chain), "bad filling frame")?;
                if st.last_chain.lsn > entry.prev_lsn
                    && let Some((_, off_slot)) = st.chain_points.get_mut(&st.last_chain.lsn)
                {
                    *off_slot = off.saturating_add(frame.wire_len) as u64;
                }
                st.last_was_quiet = false;
            }
            GroupKind::Quiet => {
                inv(is_valid_pad(&frame, st.last_chain), "bad quiet frame")?;
                st.last_was_quiet = true;
            }
            GroupKind::Transactions => record_tx_frame(&mut st, seg_num, off, &frame, reader)?,
        }
        off = off.saturating_add(frame.wire_len);
    }
    if let Some(next) = next_entry
        && !done(&st)
    {
        return Err(boundary_err(seg_num, next, st.last_chain, "ended"));
    }
    Ok(st)
}

struct LaneLease {
    _lock: Arc<dyn DiskFile>,
}

#[derive(Clone)]
struct OpenSeg {
    number: u64,
    seed: u64,
    file: Arc<dyn DiskFile>,
    len: u64,
}

struct ReachedState {
    active_slot: usize,
    counter: u64,
    flushing: bool,
    inactive_dirty: bool,
    pending: Option<LogPoint>,
    last_sync: Instant,
    shutdown: bool,
}

struct ReachedShared {
    file: Arc<dyn DiskFile>,
    db_id: [u8; 16],
    lane_id: u32,
    interval: Duration,
    state: Mutex<ReachedState>,
    cv: Condvar,
    stop: Arc<Mutex<Option<String>>>,
}

impl ReachedShared {
    fn new(
        file: Arc<dyn DiskFile>,
        options: LaneOptions,
        active_slot: usize,
        counter: u64,
        stop: Arc<Mutex<Option<String>>>,
    ) -> Arc<Self> {
        let state = ReachedState {
            active_slot,
            counter,
            flushing: false,
            inactive_dirty: false,
            pending: None,
            last_sync: Instant::now(),
            shutdown: false,
        };
        Arc::new(Self {
            file,
            db_id: options.db_id,
            lane_id: options.lane_id,
            interval: options.reach_interval,
            state: Mutex::new(state),
            cv: Condvar::new(),
            stop,
        })
    }

    fn set_stopped(&self, why: String) {
        let mut s = lock(&self.stop);
        s.get_or_insert(why);
        drop(s);
        self.cv.notify_all();
    }

    fn write_slot(&self, slot: usize, counter: u64, pt: LogPoint) -> Result<(), StoreError> {
        let blk = log::encode_reached(&ReachedBlock {
            version: log::FORMAT_VERSION,
            lane_id: self.lane_id,
            db_id: self.db_id,
            counter,
            lsn: pt.lsn,
            group_hash: pt.hash,
        });
        self.file
            .write_all_at((slot as u64).wrapping_mul(BLOCK_U64), &blk)
    }

    fn stage_pending(&self, st: &mut ReachedState) -> Result<(), StoreError> {
        let Some(pt) = st.pending.take() else {
            return Ok(());
        };
        let nc = st
            .counter
            .checked_add(1)
            .ok_or_else(|| StoreError::Io("reached counter overflow".to_owned()))?;
        self.write_slot(1_usize.wrapping_sub(st.active_slot), nc, pt)
            .inspect_err(|_| st.inactive_dirty = false)?;
        st.counter = nc;
        st.inactive_dirty = true;
        Ok(())
    }

    fn queue(&self, pt: LogPoint) {
        let mut st = lock(&self.state);
        st.pending = Some(pt);
        if !st.flushing {
            if let Err(e) = self.stage_pending(&mut st) {
                drop(st);
                self.set_stopped(e.to_string());
                return;
            }
            if st.last_sync.elapsed() >= self.interval {
                self.cv.notify_all();
            }
        }
    }

    fn update_both(&self, pt: LogPoint) -> Result<(), StoreError> {
        let mut st = lock(&self.state);
        while st.flushing {
            st = self.cv.wait(st).unwrap_or_else(PoisonError::into_inner);
        }
        let nc = st
            .counter
            .checked_add(1)
            .ok_or_else(|| StoreError::Io("reached counter overflow".to_owned()))?;
        self.write_slot(1_usize.wrapping_sub(st.active_slot), nc, pt)?;
        self.file.sync_all()?;
        self.write_slot(st.active_slot, nc, pt)?;
        self.file.sync_all()?;
        st.counter = nc;
        st.last_sync = Instant::now();
        st.pending = None;
        st.inactive_dirty = false;
        Ok(())
    }
}

fn reached_worker(shared: &Arc<ReachedShared>) {
    loop {
        let slot = {
            let mut st = lock(&shared.state);
            loop {
                if st.shutdown || lock(&shared.stop).is_some() {
                    return;
                }
                let elapsed = st.last_sync.elapsed();
                let work = st.inactive_dirty;
                if work && elapsed >= shared.interval {
                    break;
                }
                let wait = if work {
                    shared.interval.saturating_sub(elapsed)
                } else {
                    shared.interval
                };
                st = shared
                    .cv
                    .wait_timeout(st, wait)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
            st.flushing = true;
            1_usize.wrapping_sub(st.active_slot)
        };
        let res = shared.file.sync_all();
        let mut st = lock(&shared.state);
        st.flushing = false;
        match res {
            Ok(()) => {
                st.active_slot = slot;
                st.inactive_dirty = false;
                st.last_sync = Instant::now();
                if let Err(e) = shared.stage_pending(&mut st) {
                    shared.cv.notify_all();
                    drop(st);
                    shared.set_stopped(e.to_string());
                    return;
                }
            }
            Err(e) => {
                st.inactive_dirty = false;
                shared.cv.notify_all();
                drop(st);
                shared.set_stopped(e.to_string());
                return;
            }
        }
        shared.cv.notify_all();
    }
}

struct LaneState {
    trees: Trees,
    flushed_tables: [TableDump; 11],
    flushed_at: Arc<AtMap>,
    flushed_at_point: LogPoint,
    pending_changes: Vec<Change>,
    pending_at: Vec<(u64, Lsn, AtLoc)>,
    manifest: LaneManifest,
    older_segs: Vec<OpenSeg>,
    active: OpenSeg,
    last_chain: LogPoint,
    flushed_chain: LogPoint,
    expected_tx_first: Lsn,
    newest: Lsn,
    flushed: Lsn,
    next: Lsn,
    oldest: Lsn,
}

impl LaneState {
    fn all_segs(&self) -> Vec<OpenSeg> {
        let mut segs = self.older_segs.clone();
        segs.push(self.active.clone());
        segs
    }
}

struct LaneInit {
    path: PathBuf,
    options: LaneOptions,
    disk: Arc<dyn Disk>,
    reader: Arc<dyn Reader>,
    lease: Arc<LaneLease>,
    reached: Arc<ReachedShared>,
    stop: Arc<Mutex<Option<String>>>,
    state: LaneState,
    previous_timeline: Option<(u64, Lsn)>,
}

/// File-backed lane implementing `Store`.
pub struct Lane {
    path: PathBuf,
    options: LaneOptions,
    disk: Arc<dyn Disk>,
    backend: Box<dyn TableBackend>,
    reader: Arc<dyn Reader>,
    lease: Arc<LaneLease>,
    reached: Arc<ReachedShared>,
    stop: Arc<Mutex<Option<String>>>,
    writer: Mutex<()>,
    state: Mutex<LaneState>,
    worker: Mutex<Option<JoinHandle<()>>>,
    timeline: u64,
    previous_timeline: Option<(u64, Lsn)>,
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

struct OpenArgs<'a> {
    path: &'a Path,
    options: LaneOptions,
    disk: &'a dyn Disk,
}

struct WalkSummary {
    chain_points: ChainMap,
    all_groups: Vec<WalkedTxGroup>,
    last_chain: LogPoint,
    last_tx: Lsn,
    expected_tx_first: Lsn,
    last_was_quiet: bool,
    trailing_damage: bool,
    all_claimed: Vec<Lsn>,
}

struct WriteInputs {
    trees: Trees,
    next: Lsn,
    seg: OpenSeg,
    last_chain: LogPoint,
    flushed_chain: LogPoint,
    expected_tx_first: Lsn,
}

struct StagedGroup {
    trees: Trees,
    next: Lsn,
    recs: Vec<u8>,
    changes: Vec<Change>,
    dropped: BTreeSet<Table>,
    has_drop: bool,
}

fn load_manifest(args: &OpenArgs<'_>) -> Result<LaneManifest, StoreError> {
    let (a_ok, b_ok) = (
        args.disk.exists(&args.path.join("lane.a"))?,
        args.disk.exists(&args.path.join("lane.b"))?,
    );
    inv(a_ok || b_ok, "missing lane.a and lane.b")?;
    let read_m = |n: &str| -> Result<Option<(Vec<u8>, LaneManifest)>, StoreError> {
        let f = args.disk.open_file(&args.path.join(n), OpenMode::Read)?;
        let b = read_all(&*f)?;
        Ok(log::decode_lane_manifest(&b).ok().map(|m| (b, m)))
    };
    let ma = if a_ok { read_m("lane.a")? } else { None };
    let mb = if b_ok { read_m("lane.b")? } else { None };
    let m = match (ma, mb) {
        (None, None) => return Err(damaged("no readable manifest")),
        (Some((_, m)), None) | (None, Some((_, m))) => m,
        (Some((ba, a)), Some((bb, b))) => {
            inv(
                a.lane_id == b.lane_id && a.db_id == b.db_id,
                "manifest id mismatch",
            )?;
            match a.generation.cmp(&b.generation) {
                Ordering::Greater => a,
                Ordering::Less => b,
                Ordering::Equal => {
                    inv(ba == bb, "manifest generation conflict")?;
                    a
                }
            }
        }
    };
    inv(
        m.lane_id == args.options.lane_id && m.db_id == args.options.db_id,
        "manifest options mismatch",
    )?;
    for e in &m.logs {
        let name = log::segment_filename(e.number);
        inv(
            args.disk.exists(&args.path.join(&name))?,
            &format!("missing {name}"),
        )?;
    }
    Ok(m)
}

fn load_reached(
    args: &OpenArgs<'_>,
) -> Result<(Arc<dyn DiskFile>, usize, ReachedBlock), StoreError> {
    let file = args
        .disk
        .open_file(&args.path.join("reached"), OpenMode::ReadWrite)?;
    file.sync_all()?;
    inv(file.file_len()? == REACHED_LEN, "bad reached length")?;
    let ra = log::decode_reached(&read_block(&*file, 0)?).ok();
    let rb = log::decode_reached(&read_block(&*file, BLOCK_U64)?).ok();
    for r in [&ra, &rb].into_iter().flatten() {
        inv(
            r.lane_id == args.options.lane_id && r.db_id == args.options.db_id,
            "reached id mismatch",
        )?;
    }
    let (slot, win) = match (ra, rb) {
        (None, None) => return Err(damaged("no readable reached half")),
        (Some(a), None) => (0, a),
        (None, Some(b)) => (1, b),
        (Some(a), Some(b)) => match a.counter.cmp(&b.counter) {
            Ordering::Greater => (0, a),
            Ordering::Less => (1, b),
            Ordering::Equal => {
                inv(
                    a.lsn == b.lsn && a.group_hash == b.group_hash,
                    "reached counter conflict",
                )?;
                (0, a)
            }
        },
    };
    Ok((file, slot, win))
}

fn load_tables(
    args: &OpenArgs<'_>,
    backend: &StandinBackend,
    oldest: LogFileEntry,
) -> Result<([TableDump; 11], TableDump), StoreError> {
    let tables_dir = args.path.join("tables");
    inv(args.disk.exists(&tables_dir)?, "missing tables directory")?;
    let load_one = |name: &str, is_at: bool| -> Result<TableDump, StoreError> {
        let td = tables_dir.join(name);
        inv(
            args.disk.exists(&td)? && args.disk.exists(&td.join(STANDIN_FILE))?,
            &format!("missing table {name}"),
        )?;
        let dump = backend.load(&td, is_at, args.options.db_id, args.options.lane_id)?;
        inv(
            oldest.prev_lsn <= dump.point.lsn,
            &format!("log trimmed past table {name}"),
        )?;
        Ok(dump)
    };
    let data = [
        load_one("meta", false)?,
        load_one("row", false)?,
        load_one("unique", false)?,
        load_one("index", false)?,
        load_one("link", false)?,
        load_one("plugin", false)?,
        load_one("block", false)?,
        load_one("past", false)?,
        load_one("past_order", false)?,
        load_one("brought", false)?,
        load_one("once", false)?,
    ];
    let at = load_one("at", true)?;
    Ok((data, at))
}

fn walk_one_seg(
    args: &OpenArgs<'_>,
    sum: &mut WalkSummary,
    entry: LogFileEntry,
    next_e: Option<LogFileEntry>,
    reader: &dyn Reader,
) -> Result<OpenSeg, StoreError> {
    let file = args.disk.open_file(
        &args.path.join(log::segment_filename(entry.number)),
        OpenMode::ReadWrite,
    )?;
    let bytes = read_all(&*file)?;
    let hdr_blk: [u8; BLOCK_BYTES] = bytes
        .get(..BLOCK_BYTES)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| damaged("short segment header"))?;
    let hdr = log::decode_log_header(&hdr_blk)?;
    inv(
        hdr.lane_id == args.options.lane_id
            && hdr.db_id == args.options.db_id
            && hdr.number == entry.number,
        "segment header mismatch",
    )?;
    let w = walk_segment(
        entry.number,
        &bytes,
        hdr.seed,
        args.options.lane_id,
        entry,
        next_e,
        reader,
    )?;
    sum.last_chain = w.last_chain;
    if w.last_tx.0 > 0 {
        sum.last_tx = w.last_tx;
    }
    sum.expected_tx_first = w.expected_tx_first;
    sum.last_was_quiet = w.last_was_quiet;
    sum.trailing_damage = w.trailing_damage;
    sum.all_claimed.extend(w.claimed_flushed);
    sum.chain_points.extend(w.chain_points);
    sum.all_groups.extend(w.groups);
    Ok(OpenSeg {
        number: entry.number,
        seed: hdr.seed,
        file,
        len: bytes.len() as u64,
    })
}

fn walk_all_segments(
    args: &OpenArgs<'_>,
    m: &LaneManifest,
    oldest: LogFileEntry,
    reader: &dyn Reader,
) -> Result<(WalkSummary, Vec<OpenSeg>, OpenSeg), StoreError> {
    m.logs
        .split_last()
        .map_or(Err(damaged("empty manifest")), |(&last_e, prior_e)| {
            let mut older_segs = Vec::with_capacity(prior_e.len());
            let mut sum = WalkSummary {
                chain_points: BTreeMap::from([(oldest.prev_lsn, (oldest.prev_hash, BLOCK_U64))]),
                all_groups: Vec::new(),
                last_chain: LogPoint::ZERO,
                last_tx: Lsn(0),
                expected_tx_first: oldest.first_lsn,
                last_was_quiet: false,
                trailing_damage: false,
                all_claimed: Vec::new(),
            };
            for (idx, &entry) in prior_e.iter().enumerate() {
                let next_e = m.logs.get(idx.saturating_add(1)).copied();
                older_segs.push(walk_one_seg(args, &mut sum, entry, next_e, reader)?);
            }
            let active = walk_one_seg(args, &mut sum, last_e, None, reader)?;
            Ok((sum, older_segs, active))
        })
}

fn check_point(
    src: &str,
    pt: LogPoint,
    end: Lsn,
    pts: &ChainMap,
) -> Result<(u64, u64), StoreError> {
    match pts.get(&pt.lsn) {
        Some(&(h, off)) if h == pt.hash => Ok((h, off)),
        Some(_) => Err(damaged(&format!(
            "{src}: hash mismatch at LSN {} (readable end {}, missing 0)",
            pt.lsn.0, end.0
        ))),
        None => Err(missing_lsn_err(src, pt.lsn, end)),
    }
}

fn check_orphans(
    args: &OpenArgs<'_>,
    m: &LaneManifest,
    first: u64,
    next_num: u64,
) -> Result<(bool, Vec<String>), StoreError> {
    let listed: BTreeSet<u64> = m.logs.iter().map(|e| e.number).collect();
    let (mut orphan_next, mut orphans_lt) = (false, Vec::new());
    for name in args.disk.read_dir(args.path)? {
        let Some(stem) = name.strip_suffix(".log") else {
            continue;
        };
        let num =
            parse_seg_num(stem, &name).ok_or_else(|| damaged("non-canonical log filename"))?;
        if listed.contains(&num) {
            continue;
        }
        let f = args
            .disk
            .open_file(&args.path.join(&name), OpenMode::Read)?;
        let flen = f.file_len()?;
        let id_ok = |hdr: &LogHeader| {
            hdr.db_id == args.options.db_id
                && hdr.lane_id == args.options.lane_id
                && hdr.number == num
        };
        if num == next_num {
            if flen >= BLOCK_U64
                && let Ok(hdr) = log::decode_log_header(&read_block(&*f, 0)?)
            {
                inv(id_ok(&hdr), "foreign orphan log at last+1")?;
            }
            orphan_next = true;
        } else if num < first {
            inv(flen >= BLOCK_U64, "corrupt old orphan log")?;
            inv(
                id_ok(&log::decode_log_header(&read_block(&*f, 0)?)?),
                "foreign old orphan log",
            )?;
            orphans_lt.push(name);
        } else {
            return Err(damaged("unreferenced gap or future log file"));
        }
    }
    Ok((orphan_next, orphans_lt))
}

fn verify_walk_points(
    sum: &WalkSummary,
    dumps: &[&TableDump],
    reach: LogPoint,
    old_last: LogFileEntry,
) -> Result<(LogPoint, u64), StoreError> {
    let old_pt = LogPoint {
        lsn: old_last.prev_lsn,
        hash: old_last.prev_hash,
    };
    check_point("manifest", old_pt, sum.last_chain.lsn, &sum.chain_points).and_then(
        |(_, old_off)| {
            let mut best = (old_pt, old_off);
            let mut consider = |pt: LogPoint, off: u64| {
                if pt.lsn >= best.0.lsn {
                    best = (pt, off);
                }
            };
            for (name, d) in TABLE_NAMES.iter().zip(dumps) {
                let (_, off) = check_point(
                    &format!("table {name}"),
                    d.point,
                    sum.last_chain.lsn,
                    &sum.chain_points,
                )?;
                consider(d.point, off);
            }
            let (_, r_off) = check_point("reached", reach, sum.last_chain.lsn, &sum.chain_points)?;
            consider(reach, r_off);
            for &lsn in &sum.all_claimed {
                let &(h, off) = sum
                    .chain_points
                    .get(&lsn)
                    .ok_or_else(|| missing_lsn_err("claimed flushed", lsn, sum.last_chain.lsn))?;
                consider(LogPoint { lsn, hash: h }, off);
            }
            Ok(best)
        },
    )
}

fn cleanup_temp_files(args: &OpenArgs<'_>, orphans_lt: Vec<String>) -> Result<(), StoreError> {
    for name in orphans_lt {
        args.disk.remove_file(&args.path.join(name))?;
    }
    let tables_dir = args.path.join("tables");
    for name in TABLE_NAMES {
        let td = tables_dir.join(name);
        for e in args.disk.read_dir(&td)? {
            if e.strip_suffix(".tmp").is_some() {
                args.disk.remove_file(&td.join(e))?;
            }
        }
    }
    Ok(())
}

fn rotate_timeline(disk: &dyn Disk, old: u64) -> Result<u64, StoreError> {
    let t = disk.random_seed()?.max(1);
    Ok(if t == old {
        t.wrapping_add(1).max(1)
    } else {
        t
    })
}

fn remove_manifest_tmps(args: &OpenArgs<'_>) -> Result<(), StoreError> {
    for name in ["lane.a.tmp", "lane.b.tmp"] {
        let p = args.path.join(name);
        if args.disk.exists(&p)? {
            args.disk.remove_file(&p)?;
        }
    }
    Ok(())
}

fn encode_carried_tail(
    args: &OpenArgs<'_>,
    seg: &OpenSeg,
    proven: LogPoint,
    unproven: Vec<WalkedTxGroup>,
    all_groups: &mut Vec<WalkedTxGroup>,
) -> Result<(Vec<u8>, LogPoint), StoreError> {
    let (mut tail, mut chain) = (Vec::new(), proven);
    unproven
        .into_iter()
        .try_for_each(|g| {
            let g_off = BLOCK_BYTES.saturating_add(tail.len());
            let spec = GroupSpec {
                kind: GroupKind::Transactions,
                first: g.first,
                last: g.last,
                flushed: proven.lsn,
                before: chain.hash,
                lane_id: args.options.lane_id,
                seed: seg.seed,
                contents: &g.contents,
            };
            log::encode_group(&spec).map(|(frame, hash)| {
                tail.extend_from_slice(&frame);
                chain = LogPoint { lsn: g.last, hash };
                all_groups.push(WalkedTxGroup {
                    seg_num: seg.number,
                    offset: g_off,
                    hash,
                    ..g
                });
            })
        })
        .and_then(|()| {
            let off_now = BLOCK_U64.saturating_add(tail.len() as u64);
            align_frame(
                off_now,
                chain.lsn,
                proven.lsn,
                chain.hash,
                args.options.lane_id,
                seg.seed,
                &mut tail,
            )
        })
        .and_then(|()| {
            encode_quiet(chain.lsn, chain.hash, args.options.lane_id, seg.seed)
                .map(|q| tail.extend_from_slice(&q))
        })
        .map(|()| (tail, chain))
}

fn carry_over_and_clean(
    args: &OpenArgs<'_>,
    old_m: &LaneManifest,
    sum: &mut WalkSummary,
    (older_segs, active): (&mut Vec<OpenSeg>, &mut OpenSeg),
    (proven, proven_off, next_expected): (LogPoint, u64, u64),
    (orphan_next, orphans_lt): (bool, Vec<String>),
) -> Result<(LaneManifest, LogPoint), StoreError> {
    let split = sum
        .all_groups
        .iter()
        .position(|g| g.first > proven.lsn)
        .unwrap_or(sum.all_groups.len());
    let unproven = sum.all_groups.split_off(split);
    let need_new = !unproven.is_empty()
        || sum.trailing_damage
        || (sum.last_chain.lsn.0 > 0 && !sum.last_was_quiet);
    let timeline = rotate_timeline(args.disk, old_m.timeline)?;
    if orphan_next {
        args.disk
            .remove_file(&args.path.join(log::segment_filename(next_expected)))?;
        args.disk.sync_dir(args.path)?;
    }
    remove_manifest_tmps(args)?;
    let mut new_m = LaneManifest {
        generation: next_generation(old_m.generation)?,
        timeline,
        ..old_m.clone()
    };
    let mut new_chain = proven;
    if need_new {
        let seg = create_segment(
            args.disk,
            args.path,
            args.options.db_id,
            args.options.lane_id,
            next_expected,
        )?;
        let first_in_new = unproven.first().map_or(sum.expected_tx_first, |g| g.first);
        encode_carried_tail(args, &seg, proven, unproven, &mut sum.all_groups).and_then(
            |(tail, carried_chain)| {
                new_chain = carried_chain;
                seg.file.write_all_at(BLOCK_U64, &tail)?;
                seg.file.sync_data()?;
                args.disk.sync_dir(args.path)?;
                new_m.logs.push(LogFileEntry {
                    number: seg.number,
                    first_lsn: first_in_new,
                    prev_lsn: proven.lsn,
                    prev_hash: proven.hash,
                });
                write_manifests(args.disk, args.path, &new_m)?;
                active.file.set_len(proven_off)?;
                active.file.sync_all()?;
                active.len = proven_off;
                let prev = std::mem::replace(
                    active,
                    OpenSeg {
                        len: BLOCK_U64.saturating_add(tail.len() as u64),
                        ..seg
                    },
                );
                older_segs.push(prev);
                Ok(())
            },
        )?;
    } else {
        write_manifests(args.disk, args.path, &new_m)?;
    }
    cleanup_temp_files(args, orphans_lt)?;
    Ok((new_m, new_chain))
}

fn replay_tables(
    args: &OpenArgs<'_>,
    backend: &StandinBackend,
    (mut flushed_tables, at_dump): ([TableDump; 11], TableDump),
    groups: &[WalkedTxGroup],
    new_chain: LogPoint,
    reader: &dyn Reader,
) -> Result<(Trees, [TableDump; 11], AtMap), StoreError> {
    let (mut flushed_at, at_point) = (at_dump.at, at_dump.point);
    let data_points: [LogPoint; 11] = flushed_tables.each_ref().map(|d| d.point);
    let min_data = data_points.iter().map(|p| p.lsn).min().unwrap_or(Lsn(0));
    for g in groups {
        if g.is_jump || (g.last <= min_data && g.last <= at_point.lsn) {
            continue;
        }
        let frame = GroupFrame {
            kind: GroupKind::Transactions,
            first: g.first,
            last: g.last,
            flushed: Lsn(0),
            before: 0,
            hash: g.hash,
            lane_id: args.options.lane_id,
            contents: &g.contents,
            wire_len: 0,
        };
        parse_group_txs(reader, &frame).and_then(|txs| {
            for (ci, (tx_lsn, tenants, rec)) in txs.into_iter().enumerate() {
                if tx_lsn > min_data {
                    let mut rep = ReplayTables {
                        points: &data_points,
                        lsn: tx_lsn,
                        tables: &mut flushed_tables,
                    };
                    reader.repeat(tx_lsn, rec, &mut rep)?;
                }
                if tx_lsn > at_point.lsn {
                    let loc = AtLoc {
                        seg_num: g.seg_num,
                        offset: g.offset as u64,
                        commit_index: to_u32(ci),
                        group_hash: g.hash,
                    };
                    for tenant in tenants {
                        flushed_at.insert((tenant, tx_lsn.0), loc);
                    }
                }
            }
            Ok(())
        })?;
    }
    let tables_dir = args.path.join("tables");
    for (name, d) in TABLE_NAMES.iter().zip(&mut flushed_tables) {
        if d.point != new_chain {
            d.point = new_chain;
            backend.save(
                &tables_dir.join(name),
                false,
                args.options.db_id,
                args.options.lane_id,
                d,
            )?;
        }
    }
    if at_point != new_chain {
        let at_save = TableDump {
            point: new_chain,
            rows: BTreeMap::new(),
            at: flushed_at.clone(),
        };
        backend.save(
            &tables_dir.join("at"),
            true,
            args.options.db_id,
            args.options.lane_id,
            &at_save,
        )?;
    }
    sync_table_dirs(args.disk, args.path)?;
    let trees: Trees = flushed_tables.each_ref().map(|d| Arc::new(d.rows.clone()));
    Ok((trees, flushed_tables, flushed_at))
}

impl Lane {
    fn stop_worker(&self) {
        lock(&self.reached.state).shutdown = true;
        self.reached.cv.notify_all();
        if let Some(h) = lock(&self.worker).take() {
            drop(h.join());
        }
    }

    fn stopped_err(&self) -> Option<StoreError> {
        lock(&self.stop).clone().map(StoreError::Stopped)
    }

    fn record_stop(&self, why: &StoreError) -> StoreError {
        let msg = why.to_string();
        self.reached.set_stopped(msg.clone());
        StoreError::Stopped(msg)
    }

    fn persist_segment(
        &self,
        seg: &OpenSeg,
        bytes: &[u8],
        do_sync: bool,
    ) -> Result<(), StoreError> {
        let res = (|| {
            if !bytes.is_empty() {
                seg.file.write_all_at(seg.len, bytes)?;
            }
            if do_sync {
                seg.file.sync_data()?;
            }
            Ok::<(), StoreError>(())
        })();
        res.map_err(|e| {
            let msg = e.to_string();
            self.reached.set_stopped(msg.clone());
            StoreError::MaybeSaved(msg)
        })
    }

    fn save_table(&self, name: &str, is_at: bool, dump: &TableDump) -> Result<(), StoreError> {
        self.backend.save(
            &self.path.join("tables").join(name),
            is_at,
            self.options.db_id,
            self.options.lane_id,
            dump,
        )
    }

    fn commit_pending(st: &mut LaneState) {
        for c in std::mem::take(&mut st.pending_changes) {
            apply_unchecked(
                &mut table_mut(&mut st.flushed_tables, change_table(&c)).rows,
                &c,
            );
        }
        for d in &mut st.flushed_tables {
            d.point = st.flushed_chain;
        }
        let at_entries = std::mem::take(&mut st.pending_at);
        let map = Arc::make_mut(&mut st.flushed_at);
        for (tenant, lsn, loc) in at_entries {
            map.insert((tenant, lsn.0), loc);
        }
        st.flushed_at_point = st.flushed_chain;
    }

    fn snapshot_log(&self, st: &LaneState) -> LogSnapshot {
        let logs = st
            .manifest
            .logs
            .iter()
            .copied()
            .zip(st.all_segs())
            .collect();
        LogSnapshot {
            _lease: Arc::clone(&self.lease),
            lane_id: self.options.lane_id,
            reader: Arc::clone(&self.reader),
            logs,
            flushed: st.flushed,
            verified: BTreeSet::new(),
        }
    }

    fn build(init: LaneInit) -> Arc<Self> {
        let timeline = init.state.manifest.timeline;
        let r = Arc::clone(&init.reached);
        let worker = thread::spawn(move || reached_worker(&r));
        let backend = Box::new(StandinBackend {
            disk: Arc::clone(&init.disk),
        });
        Arc::new(Self {
            path: init.path,
            options: init.options,
            disk: init.disk,
            backend,
            reader: init.reader,
            lease: init.lease,
            reached: init.reached,
            stop: init.stop,
            writer: Mutex::new(()),
            state: Mutex::new(init.state),
            worker: Mutex::new(Some(worker)),
            timeline,
            previous_timeline: init.previous_timeline,
        })
    }

    fn stage_group(
        &self,
        group: &[Transaction],
        mut trees: Trees,
        mut next: Lsn,
    ) -> Result<StagedGroup, StoreError> {
        let (mut recs, mut changes, mut dropped, mut has_drop) =
            (Vec::new(), Vec::new(), BTreeSet::new(), false);
        for tx in group {
            check::head(tx, next)?;
            let Some((len, tenants)) = self.reader.first(tx.lsn, &tx.records) else {
                return Err(StoreError::BadRecords);
            };
            if len == 0 || len != tx.records.len() || tenants != tx.tenants {
                return Err(StoreError::BadRecords);
            }
            let mut named = Named::default();
            for c in &tx.changes {
                named.add(c, tx.lsn)?;
                let t = change_table(c);
                if matches!(c, Change::DropRange { .. }) {
                    has_drop = true;
                    dropped.insert(t);
                }
                apply_change(Arc::make_mut(table_mut(&mut trees, t)), c)?;
                changes.push(c.clone());
            }
            recs.extend_from_slice(&tx.records);
            next = Lsn(tx.lsn.0.saturating_add(1));
        }
        Ok(StagedGroup {
            trees,
            next,
            recs,
            changes,
            dropped,
            has_drop,
        })
    }

    fn encode_group_wire(
        &self,
        inp: &WriteInputs,
        staged: &StagedGroup,
        last_lsn: Lsn,
        must_flush: bool,
    ) -> Result<(Vec<u8>, u64, LogPoint), StoreError> {
        let (mut wire, mut tx_before, mut total) = (Vec::new(), inp.last_chain.hash, 0usize);
        let jump_res = if inp.next > inp.expected_tx_first {
            log::encode_jump_payload(inp.expected_tx_first, inp.next).and_then(|jp| {
                log::encode_group(&GroupSpec {
                    kind: GroupKind::Transactions,
                    first: inp.expected_tx_first,
                    last: inp.expected_tx_first,
                    flushed: inp.flushed_chain.lsn,
                    before: inp.last_chain.hash,
                    lane_id: self.options.lane_id,
                    seed: inp.seg.seed,
                    contents: &jp,
                })
                .map(|(jf, jh)| {
                    total = total.saturating_add(jf.len());
                    wire.extend_from_slice(&jf);
                    tx_before = jh;
                })
            })
        } else {
            Ok(())
        };
        jump_res.and_then(|()| {
            let tx_offset = inp.seg.len.saturating_add(wire.len() as u64);
            log::encode_group(&GroupSpec {
                kind: GroupKind::Transactions,
                first: inp.next,
                last: last_lsn,
                flushed: inp.flushed_chain.lsn,
                before: tx_before,
                lane_id: self.options.lane_id,
                seed: inp.seg.seed,
                contents: &staged.recs,
            })
            .and_then(|(tf, tx_hash)| {
                total = total.saturating_add(tf.len());
                if total > self.options.max_group_bytes {
                    return Err(StoreError::TooBig);
                }
                wire.extend_from_slice(&tf);
                let align_res = if must_flush {
                    align_frame(
                        inp.seg.len.saturating_add(wire.len() as u64),
                        last_lsn,
                        inp.flushed_chain.lsn,
                        tx_hash,
                        self.options.lane_id,
                        inp.seg.seed,
                        &mut wire,
                    )
                } else {
                    Ok(())
                };
                align_res.map(|()| {
                    (
                        wire,
                        tx_offset,
                        LogPoint {
                            lsn: last_lsn,
                            hash: tx_hash,
                        },
                    )
                })
            })
        })
    }

    fn rotate_segment(
        &self,
        mut m: LaneManifest,
        cur: u64,
        next_first: Lsn,
        prev: LogPoint,
    ) -> Result<(), StoreError> {
        let next_num = cur.saturating_add(1);
        let next_seg = create_segment(
            &*self.disk,
            &self.path,
            self.options.db_id,
            self.options.lane_id,
            next_num,
        )?;
        self.disk.sync_dir(&self.path)?;
        m.generation = next_generation(m.generation)?;
        m.logs.push(LogFileEntry {
            number: next_num,
            first_lsn: next_first,
            prev_lsn: prev.lsn,
            prev_hash: prev.hash,
        });
        write_manifests(&*self.disk, &self.path, &m)?;
        let mut st = lock(&self.state);
        st.manifest = m;
        let old_active = std::mem::replace(&mut st.active, next_seg);
        st.older_segs.push(old_active);
        Ok(())
    }

    /// Creates a new empty lane in `<path>.new`, flushes everything, and renames it into `path`.
    pub fn create(
        path: impl AsRef<Path>,
        options: LaneOptions,
        disk: Arc<dyn Disk>,
        reader: Arc<dyn Reader>,
    ) -> Result<Arc<Self>, StoreError> {
        options.validate()?;
        let path = path.as_ref().to_path_buf();
        if disk.exists(&path)? {
            return Err(StoreError::Io("lane path already exists".to_owned()));
        }
        let tmp = remove_new_if_exists(&*disk, &path)?;
        let tables_dir = tmp.join("tables");
        for name in TABLE_NAMES {
            disk.create_dir_all(&tables_dir.join(name))?;
        }
        let seg1 = create_segment(&*disk, &tmp, options.db_id, options.lane_id, 1)?;
        let rf = disk.open_file(&tmp.join("reached"), OpenMode::CreateNew)?;
        let zero = log::encode_reached(&ReachedBlock {
            version: log::FORMAT_VERSION,
            lane_id: options.lane_id,
            db_id: options.db_id,
            counter: 0,
            lsn: Lsn(0),
            group_hash: 0,
        });
        rf.write_all_at(0, &zero)?;
        rf.write_all_at(BLOCK_U64, &zero)?;
        rf.sync_all()?;
        drop(rf);
        write_spare(&*disk, &tmp, options.spare_bytes)?;
        let backend = StandinBackend {
            disk: Arc::clone(&disk),
        };
        let empty = TableDump::default();
        for (i, name) in TABLE_NAMES.iter().enumerate() {
            backend.save(
                &tables_dir.join(name),
                i == AT_INDEX,
                options.db_id,
                options.lane_id,
                &empty,
            )?;
        }
        let manifest = LaneManifest {
            version: log::FORMAT_VERSION,
            lane_id: options.lane_id,
            db_id: options.db_id,
            timeline: disk.random_seed()?.max(1),
            generation: 1,
            old_version_mode: log::OLD_VERSION_MODE,
            logs: vec![LogFileEntry {
                number: 1,
                first_lsn: Lsn(1),
                prev_lsn: Lsn(0),
                prev_hash: 0,
            }],
        };
        write_manifests(&*disk, &tmp, &manifest)?;
        sync_table_dirs(&*disk, &tmp)?;
        disk.rename(&tmp, &path)?;
        disk.sync_dir(parent_of(&path))?;

        let lease = lock_lease(&*disk, &path)?;
        let seg_file = disk.open_file(&path.join(log::segment_filename(1)), OpenMode::ReadWrite)?;
        let reached_file = disk.open_file(&path.join("reached"), OpenMode::ReadWrite)?;
        let stop = Arc::new(Mutex::new(None));
        let reached = ReachedShared::new(reached_file, options, 0, 0, Arc::clone(&stop));
        let state = LaneState {
            trees: std::array::from_fn(|_| Arc::new(Tree::new())),
            flushed_tables: std::array::from_fn(|_| TableDump::default()),
            flushed_at: Arc::new(AtMap::new()),
            flushed_at_point: LogPoint::ZERO,
            pending_changes: Vec::new(),
            pending_at: Vec::new(),
            manifest,
            older_segs: Vec::new(),
            active: OpenSeg {
                file: seg_file,
                ..seg1
            },
            last_chain: LogPoint::ZERO,
            flushed_chain: LogPoint::ZERO,
            expected_tx_first: Lsn(1),
            newest: Lsn(0),
            flushed: Lsn(0),
            next: Lsn(1),
            oldest: Lsn(1),
        };
        Ok(Self::build(LaneInit {
            path,
            options,
            disk,
            reader,
            lease,
            reached,
            stop,
            state,
            previous_timeline: None,
        }))
    }

    /// Opens an existing lane at `path`, verifying all invariants and replaying from the log.
    pub fn open(
        path: impl AsRef<Path>,
        options: LaneOptions,
        disk: Arc<dyn Disk>,
        reader: Arc<dyn Reader>,
    ) -> Result<Arc<Self>, StoreError> {
        options.validate()?;
        let path = path.as_ref().to_path_buf();
        if !disk.exists(&path)? {
            return Err(StoreError::Io("lane path does not exist".to_owned()));
        }
        let _ = disk.read_dir(&path)?;
        let _ = remove_new_if_exists(&*disk, &path)?;
        let lease = lock_lease(&*disk, &path)?;
        let args = OpenArgs {
            path: &path,
            options,
            disk: &*disk,
        };
        inv(disk.exists(&path.join("reached"))?, "missing reached")?;
        let old_m = load_manifest(&args)?;
        let (reached_file, active_slot, r_win) = load_reached(&args)?;
        let reach_pt = LogPoint {
            lsn: r_win.lsn,
            hash: r_win.group_hash,
        };
        let zero_e = LogFileEntry {
            number: 1,
            first_lsn: Lsn(1),
            prev_lsn: Lsn(0),
            prev_hash: 0,
        };
        let oldest_e = old_m.logs.first().copied().unwrap_or(zero_e);
        let old_last = old_m.logs.last().copied().unwrap_or(zero_e);
        let backend = StandinBackend {
            disk: Arc::clone(&disk),
        };
        let (data_dumps, at_dump) = load_tables(&args, &backend, oldest_e)?;
        let (mut sum, mut older_segs, mut active) =
            walk_all_segments(&args, &old_m, oldest_e, &*reader)?;
        let all_dumps: Vec<&TableDump> =
            data_dumps.iter().chain(std::iter::once(&at_dump)).collect();
        let (proven, proven_off) = verify_walk_points(&sum, &all_dumps, reach_pt, old_last)?;
        let next_num = old_last.number.saturating_add(1);
        let orphans = check_orphans(&args, &old_m, oldest_e.number, next_num)?;
        let (new_m, new_chain) = carry_over_and_clean(
            &args,
            &old_m,
            &mut sum,
            (&mut older_segs, &mut active),
            (proven, proven_off, next_num),
            orphans,
        )?;
        let stop = Arc::new(Mutex::new(None));
        let reached = ReachedShared::new(
            reached_file,
            options,
            active_slot,
            r_win.counter,
            Arc::clone(&stop),
        );
        reached.update_both(new_chain)?;
        let (trees, flushed_tables, flushed_at) = replay_tables(
            &args,
            &backend,
            (data_dumps, at_dump),
            &sum.all_groups,
            new_chain,
            &*reader,
        )?;
        let oldest = new_m.logs.first().map_or(Lsn(1), |e| e.first_lsn);
        let state = LaneState {
            trees,
            flushed_tables,
            flushed_at: Arc::new(flushed_at),
            flushed_at_point: new_chain,
            pending_changes: Vec::new(),
            pending_at: Vec::new(),
            manifest: new_m,
            older_segs,
            active,
            last_chain: new_chain,
            flushed_chain: new_chain,
            expected_tx_first: sum.expected_tx_first,
            newest: sum.last_tx,
            flushed: sum.last_tx,
            next: sum.expected_tx_first,
            oldest,
        };
        let previous_timeline = Some((old_m.timeline, sum.last_tx));
        Ok(Self::build(LaneInit {
            path,
            options,
            disk,
            reader,
            lease,
            reached,
            stop,
            state,
            previous_timeline,
        }))
    }

    /// The timeline ID written by `create` or `open` in `lane.a`/`lane.b`.
    #[must_use]
    pub fn timeline(&self) -> u64 {
        self.timeline
    }

    /// The previous manifest timeline ID and its last flushed transaction LSN (`None` right
    /// after `create`).
    #[must_use]
    pub fn previous_timeline(&self) -> Option<(u64, Lsn)> {
        self.previous_timeline
    }

    /// The directory path of this lane.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn flush_pending(
        &self,
        seg: &OpenSeg,
        last_chain: LogPoint,
        flushed_chain: LogPoint,
    ) -> Result<(OpenSeg, Lsn, LogPoint), StoreError> {
        let mut fill = Vec::new();
        align_frame(
            seg.len,
            last_chain.lsn,
            flushed_chain.lsn,
            last_chain.hash,
            self.options.lane_id,
            seg.seed,
            &mut fill,
        )
        .and_then(|()| self.persist_segment(seg, &fill, true))
        .map(|()| {
            let next_len = seg.len.saturating_add(fill.len() as u64);
            let (new_flushed, pt) = {
                let mut st = lock(&self.state);
                st.active.len = next_len;
                st.flushed = st.newest;
                st.flushed_chain = st.last_chain;
                Self::commit_pending(&mut st);
                (st.flushed, st.flushed_chain)
            };
            let updated_seg = OpenSeg {
                len: next_len,
                ..seg.clone()
            };
            (updated_seg, new_flushed, pt)
        })
    }

    /// Explicitly flushes pending writes, writes a quiet mark if the lane is not stopped,
    /// flushes both `reached` blocks, and joins the `reached` worker.
    pub fn close(self: Arc<Self>) -> Result<(), StoreError> {
        let _w = lock(&self.writer);
        if let Some(e) = self.stopped_err() {
            self.stop_worker();
            return Err(e);
        }
        let res = {
            let (mut seg, last_chain, flushed_chain) = {
                let st = lock(&self.state);
                (st.active.clone(), st.last_chain, st.flushed_chain)
            };
            (|| {
                if last_chain.lsn != flushed_chain.lsn {
                    let (updated, _, _) = self.flush_pending(&seg, last_chain, flushed_chain)?;
                    seg = updated;
                }
                encode_quiet(
                    last_chain.lsn,
                    last_chain.hash,
                    self.options.lane_id,
                    seg.seed,
                )
                .and_then(|quiet| {
                    seg.file.write_all_at(seg.len, &quiet)?;
                    seg.file.sync_data()?;
                    lock(&self.state).active.len = seg.len.saturating_add(quiet.len() as u64);
                    self.reached.update_both(last_chain)
                })
            })()
        };
        self.reached.set_stopped("lane is closed".to_owned());
        self.stop_worker();
        res
    }
}

struct ReplayTables<'a> {
    points: &'a [LogPoint; 11],
    lsn: Lsn,
    tables: &'a mut [TableDump; 11],
}

impl Tables for ReplayTables<'_> {
    fn needs(&self, t: Table) -> bool {
        table_ref(self.points, t).lsn < self.lsn
    }

    fn get(&self, t: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        Ok(table_ref(self.tables, t).rows.get(key).cloned())
    }

    fn put(&mut self, t: Table, key: &[u8], value: Value) -> Result<(), StoreError> {
        table_mut(self.tables, t).rows.insert(key.to_vec(), value);
        Ok(())
    }

    fn delete(&mut self, t: Table, key: &[u8]) -> Result<(), StoreError> {
        table_mut(self.tables, t).rows.remove(key);
        Ok(())
    }

    fn drop_range(&mut self, t: Table, from: &[u8], to: &[u8]) -> Result<(), StoreError> {
        table_mut(self.tables, t)
            .rows
            .retain(|k, _| k.as_slice() < from || k.as_slice() >= to);
        Ok(())
    }
}

struct HeldView {
    _lease: Arc<LaneLease>,
    lsn: Lsn,
    trees: Trees,
}

impl View for HeldView {
    fn lsn(&self) -> Lsn {
        self.lsn
    }

    fn get(&self, t: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        Ok(table_ref(&self.trees, t).get(key).cloned())
    }

    fn scan(
        &self,
        t: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        if to.is_some_and(|x| from >= x) {
            return Ok(());
        }
        let mut iter = table_ref(&self.trees, t)
            .range::<[u8], _>((Included(from), to.map_or(Unbounded, Excluded)));
        while let Some((k, v)) = if backwards {
            iter.next_back()
        } else {
            iter.next()
        } {
            if each(k, v).is_break() {
                break;
            }
        }
        Ok(())
    }
}

struct LogSnapshot {
    _lease: Arc<LaneLease>,
    lane_id: u32,
    reader: Arc<dyn Reader>,
    logs: Vec<(LogFileEntry, OpenSeg)>,
    flushed: Lsn,
    verified: BTreeSet<u64>,
}

impl LogSnapshot {
    fn verify_seg(&mut self, idx: usize) -> Result<(), StoreError> {
        let (Some(&(entry, ref seg)), Some(&(next, _))) =
            (self.logs.get(idx), self.logs.get(idx.saturating_add(1)))
        else {
            return Ok(());
        };
        if self.verified.contains(&entry.number) {
            return Ok(());
        }
        let _ = walk_segment(
            entry.number,
            &read_all(&*seg.file)?,
            seg.seed,
            self.lane_id,
            entry,
            Some(next),
            &*self.reader,
        )?;
        self.verified.insert(entry.number);
        Ok(())
    }
}

struct FullLogIter {
    snap: LogSnapshot,
    after: Lsn,
    seg_idx: usize,
    buf: VecDeque<Logged>,
    done: bool,
}

impl FullLogIter {
    fn load_next(&mut self) -> Result<(), StoreError> {
        while let Some(&(entry, ref seg)) = self.snap.logs.get(self.seg_idx) {
            let idx = self.seg_idx;
            self.seg_idx = idx.saturating_add(1);
            let next_e = self.snap.logs.get(idx.saturating_add(1)).map(|(e, _)| *e);
            if next_e.is_some_and(|n| n.prev_lsn <= self.after) {
                continue;
            }
            let w = walk_segment(
                entry.number,
                &read_all(&*seg.file)?,
                seg.seed,
                self.snap.lane_id,
                entry,
                next_e,
                &*self.snap.reader,
            )?;
            if next_e.is_none() && w.last_chain.lsn < self.snap.flushed {
                return Err(missing_lsn_err(
                    &format!("log {}", log::segment_filename(entry.number)),
                    self.snap.flushed,
                    w.last_chain.lsn,
                ));
            }
            for g in w.groups {
                if g.is_jump || g.last <= self.after || g.first > self.snap.flushed {
                    continue;
                }
                let frame = GroupFrame {
                    kind: GroupKind::Transactions,
                    first: g.first,
                    last: g.last,
                    flushed: Lsn(0),
                    before: 0,
                    hash: g.hash,
                    lane_id: self.snap.lane_id,
                    contents: &g.contents,
                    wire_len: 0,
                };
                for (lsn, tenants, rec) in parse_group_txs(&*self.snap.reader, &frame)? {
                    if lsn > self.after && lsn <= self.snap.flushed {
                        self.buf.push_back(Logged {
                            lsn,
                            tenants,
                            records: rec.to_vec(),
                        });
                    }
                }
            }
            if !self.buf.is_empty() {
                return Ok(());
            }
        }
        self.done = true;
        Ok(())
    }
}

impl Iterator for FullLogIter {
    type Item = Result<Logged, StoreError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.buf.is_empty()
            && !self.done
            && let Err(e) = self.load_next()
        {
            self.done = true;
            return Some(Err(e));
        }
        self.buf.pop_front().map(Ok)
    }
}

struct TenantLogIter {
    snap: LogSnapshot,
    tenant: u64,
    entries: std::vec::IntoIter<(u64, AtLoc)>,
    done: bool,
}

impl Iterator for TenantLogIter {
    type Item = Result<Logged, StoreError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let (lsn_raw, loc) = self.entries.next()?;
        let res = (|| {
            let (idx, seg) = self
                .snap
                .logs
                .iter()
                .enumerate()
                .find(|(_, (e, _))| e.number == loc.seg_num)
                .map(|(i, (_, s))| (i, s.clone()))
                .ok_or_else(|| damaged("at points to missing segment"))?;
            self.snap.verify_seg(idx)?;
            let file_len = seg.file.file_len()?;
            let rem = file_len
                .checked_sub(loc.offset)
                .ok_or_else(|| damaged("at offset out of range"))?;
            inv(rem >= log::GROUP_HEADER_BYTES as u64, "at offset truncated")?;
            let mut hdr = [0u8; log::GROUP_HEADER_BYTES];
            seg.file.read_exact_at(loc.offset, &mut hdr)?;
            inv(
                hdr.get(..4) == Some(log::GROUP_MAGIC.as_slice()),
                "at bad group magic",
            )?;
            let total = log::GROUP_HEADER_BYTES
                .checked_add(to_usize(u32_le(&hdr, 4)))
                .filter(|&n| (n as u64) <= rem)
                .ok_or_else(|| damaged("at frame exceeds segment"))?;
            let mut raw = vec![0u8; total];
            seg.file.read_exact_at(loc.offset, &mut raw)?;
            let frame = log::decode_group(&raw, seg.seed, self.snap.lane_id)?;
            inv(
                frame.kind == GroupKind::Transactions && frame.hash == loc.group_hash,
                "at hash mismatch",
            )?;
            let (tx_lsn, tenants, rec) = parse_group_txs(&*self.snap.reader, &frame)?
                .into_iter()
                .nth(to_usize(loc.commit_index))
                .ok_or_else(|| damaged("at commit_index out of range"))?;
            inv(
                tx_lsn.0 == lsn_raw && tenants.contains(&self.tenant),
                "at entry mismatch",
            )?;
            Ok(Logged {
                lsn: tx_lsn,
                tenants,
                records: rec.to_vec(),
            })
        })();
        if res.is_err() {
            self.done = true;
        }
        Some(res)
    }
}

impl Store for Lane {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let _w = lock(&self.writer);
        if let Some(e) = self.stopped_err() {
            return Err(e);
        }
        let Some(last_tx) = group.last() else {
            return Ok(());
        };
        let inp = {
            let st = lock(&self.state);
            WriteInputs {
                trees: st.trees.clone(),
                next: st.next,
                seg: st.active.clone(),
                last_chain: st.last_chain,
                flushed_chain: st.flushed_chain,
                expected_tx_first: st.expected_tx_first,
            }
        };
        let staged = self.stage_group(group, inp.trees.clone(), inp.next)?;
        let must_flush = save == Save::Disk || staged.has_drop;
        let (wire, tx_offset, new_chain) =
            self.encode_group_wire(&inp, &staged, last_tx.lsn, must_flush)?;
        self.persist_segment(&inp.seg, &wire, must_flush)?;
        let new_len = inp.seg.len.saturating_add(wire.len() as u64);
        let (drop_snaps, rot) = {
            let mut st = lock(&self.state);
            st.active.len = new_len;
            st.trees = staged.trees;
            st.pending_changes.extend(staged.changes);
            for (ci, tx) in group.iter().enumerate() {
                let loc = AtLoc {
                    seg_num: inp.seg.number,
                    offset: tx_offset,
                    commit_index: to_u32(ci),
                    group_hash: new_chain.hash,
                };
                for &tenant in &tx.tenants {
                    st.pending_at.push((tenant, tx.lsn, loc));
                }
            }
            st.last_chain = new_chain;
            st.expected_tx_first = staged.next;
            st.newest = last_tx.lsn;
            st.next = staged.next;
            let mut snaps = Vec::new();
            if must_flush {
                st.flushed = last_tx.lsn;
                st.flushed_chain = new_chain;
                Self::commit_pending(&mut st);
                for t in staged.dropped {
                    snaps.push((table_name(t), table_ref(&st.flushed_tables, t).clone()));
                }
            }
            let rot = (must_flush && new_len >= self.options.max_segment_bytes)
                .then(|| (st.manifest.clone(), inp.seg.number, staged.next, new_chain));
            (snaps, rot)
        };
        if must_flush {
            self.reached.queue(new_chain);
        }
        for (name, dump) in drop_snaps {
            if let Err(e) = self.save_table(name, false, &dump) {
                self.reached.set_stopped(e.to_string());
                return Ok(());
            }
        }
        if let Some((m, cur, next_first, prev)) = rot
            && self.stopped_err().is_none()
            && let Err(e) = self.rotate_segment(m, cur, next_first, prev)
        {
            self.reached.set_stopped(e.to_string());
        }
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let st = lock(&self.state);
        Ok(Arc::new(HeldView {
            _lease: Arc::clone(&self.lease),
            lsn: st.newest,
            trees: st.trees.clone(),
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        let st = lock(&self.state);
        if after.0.saturating_add(1) < st.oldest.0 {
            return Err(StoreError::Trimmed { oldest: st.oldest });
        }
        let snap = self.snapshot_log(&st);
        let done = after >= snap.flushed;
        Ok(Box::new(FullLogIter {
            snap,
            after,
            seg_idx: 0,
            buf: VecDeque::new(),
            done,
        }))
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        let st = lock(&self.state);
        if after.0.saturating_add(1) < st.oldest.0 {
            return Err(StoreError::Trimmed { oldest: st.oldest });
        }
        let entries: Vec<(u64, AtLoc)> = if after >= st.flushed {
            Vec::new()
        } else {
            let bounds = (
                Included((tenant, after.0.saturating_add(1))),
                Included((tenant, st.flushed.0)),
            );
            st.flushed_at
                .range(bounds)
                .map(|(&(_, lsn), &loc)| (lsn, loc))
                .collect()
        };
        Ok(Box::new(TenantLogIter {
            snap: self.snapshot_log(&st),
            tenant,
            entries: entries.into_iter(),
            done: false,
        }))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let _w = lock(&self.writer);
        if let Some(e) = self.stopped_err() {
            return Err(e);
        }
        let (seg, last_chain, flushed_chain, flushed) = {
            let st = lock(&self.state);
            (
                st.active.clone(),
                st.last_chain,
                st.flushed_chain,
                st.flushed,
            )
        };
        if last_chain.lsn == flushed_chain.lsn {
            return Ok(flushed);
        }
        let (_, new_flushed, pt) = self.flush_pending(&seg, last_chain, flushed_chain)?;
        self.reached.queue(pt);
        Ok(new_flushed)
    }

    fn newest(&self) -> Lsn {
        lock(&self.state).newest
    }

    fn flushed(&self) -> Lsn {
        lock(&self.state).flushed
    }

    fn next(&self) -> Lsn {
        lock(&self.state).next
    }

    fn skip_to(&self, target: Lsn) -> Result<(), StoreError> {
        let _w = lock(&self.writer);
        if let Some(e) = self.stopped_err() {
            return Err(e);
        }
        if target.0 >= Lsn::LIMIT {
            return Err(StoreError::TooHigh);
        }
        let mut st = lock(&self.state);
        if target < st.next {
            return Err(StoreError::Backwards { next: st.next });
        }
        st.next = target;
        Ok(())
    }

    fn trim(&self, before: Lsn) -> Result<Lsn, StoreError> {
        let _w = lock(&self.writer);
        if let Some(e) = self.stopped_err() {
            return Err(e);
        }
        let (tables_snap, at_snap, flushed, flushed_chain, oldest, mut m) = {
            let st = lock(&self.state);
            let at = TableDump {
                point: st.flushed_at_point,
                rows: BTreeMap::new(),
                at: (*st.flushed_at).clone(),
            };
            (
                st.flushed_tables.clone(),
                at,
                st.flushed,
                st.flushed_chain,
                st.oldest,
                st.manifest.clone(),
            )
        };
        let target = before.0.min(flushed.0.saturating_add(1)).max(oldest.0);
        for (name, d) in TABLE_NAMES.iter().zip(&tables_snap) {
            if let Err(e) = self.save_table(name, false, d) {
                return Err(self.record_stop(&e));
            }
        }
        if let Err(e) = self.save_table("at", true, &at_snap) {
            return Err(self.record_stop(&e));
        }
        let min_tbl = tables_snap
            .iter()
            .map(|d| d.point.lsn)
            .min()
            .unwrap_or(Lsn(0))
            .min(at_snap.point.lsn);
        let mut drop_n = 0usize;
        while let Some(&next) = m.logs.get(drop_n.saturating_add(1)) {
            if flushed >= next.first_lsn && next.prev_lsn <= min_tbl && next.first_lsn.0 <= target {
                drop_n = drop_n.saturating_add(1);
            } else {
                break;
            }
        }
        if drop_n == 0 {
            return Ok(oldest);
        }
        if let Err(e) = self.reached.update_both(flushed_chain) {
            return Err(self.record_stop(&e));
        }
        let removed: Vec<LogFileEntry> = m.logs.drain(..drop_n).collect();
        m.generation = match next_generation(m.generation) {
            Ok(g) => g,
            Err(e) => return Err(self.record_stop(&e)),
        };
        if let Err(e) = write_manifests(&*self.disk, &self.path, &m) {
            return Err(self.record_stop(&e));
        }
        for e in &removed {
            if let Err(err) = self
                .disk
                .remove_file(&self.path.join(log::segment_filename(e.number)))
            {
                return Err(self.record_stop(&err));
            }
        }
        if let Err(err) = self.disk.sync_dir(&self.path) {
            return Err(self.record_stop(&err));
        }
        let new_oldest = m.logs.first().map_or(oldest, |e| e.first_lsn);
        let mut st = lock(&self.state);
        st.manifest = m;
        let keep: BTreeSet<u64> = st.manifest.logs.iter().map(|e| e.number).collect();
        st.older_segs.retain(|s| keep.contains(&s.number));
        st.oldest = new_oldest;
        Ok(new_oldest)
    }
}
