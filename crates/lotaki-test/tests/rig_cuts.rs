//! Integration tests for piece 1.4a: `RecordingDisk`, power-cut rig, and failed-flush sweeper.

use lotaki_store::{
    Change, Disk, DiskFile, Expect, Kind, Lane, LaneOptions, Log, Lsn, Memory, OpenMode, Reader,
    Save, Store, StoreError, Table, Transaction, Value, View,
};
use lotaki_test::rig::{
    CutSpec, DiskOp, DiskOrder, ExpectedFaultBehavior, ExpectedState, FaultKind, FaultSite,
    KernelWriteModel, MaterializeState, OpenOutcome, PoisonMark, PowerCutConfig, RecordedTrace,
    RecordingDisk, RigError, TearGranularity, UnflushedRange, WorkloadOutcome, run_power_cuts,
    sweep_failed_flushes,
};
use lotaki_test::store::{Simple, records};
use std::error::Error;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TEST_DB_ID: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const TEST_LANE_ID: u32 = 1;
const TENANT: u64 = 7;

const DATA_TABLES: [Table; 11] = [
    Table::Meta,
    Table::Row,
    Table::Unique,
    Table::Index,
    Table::Link,
    Table::Plugin,
    Table::Block,
    Table::Past,
    Table::PastOrder,
    Table::Brought,
    Table::Once,
];

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lotaki_rig_cuts_{label}_{}_{stamp}_{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn find_file_named(root: &Path, name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_file_named(&p, name) {
                return Some(found);
            }
        } else if p.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(p);
        }
    }
    None
}

fn coerce_disk(disk: Arc<RecordingDisk>) -> Arc<dyn Disk> {
    disk
}

fn as_dyn_disk(disk: &Arc<RecordingDisk>) -> Arc<dyn Disk> {
    coerce_disk(Arc::clone(disk))
}

fn simple_reader() -> Arc<dyn Reader> {
    Arc::new(Simple)
}

fn lane_opts(reach_interval: Duration) -> LaneOptions {
    LaneOptions {
        db_id: TEST_DB_ID,
        lane_id: TEST_LANE_ID,
        max_segment_bytes: 64 * 1024 * 1024,
        max_group_bytes: 64 * 1024 * 1024,
        reach_interval,
        spare_bytes: 0,
    }
}

fn val(lsn: u64, bytes: &[u8]) -> Value {
    Value {
        kind: Kind::Ordinary,
        lsn: Lsn(lsn),
        older: None,
        contents: bytes.to_vec(),
    }
}

fn put_tx(lsn: u64, key: &[u8], contents: &[u8]) -> Transaction {
    let changes = vec![Change::Put {
        table: Table::Row,
        key: key.to_vec(),
        expect: Expect::Any,
        value: val(lsn, contents),
    }];
    Transaction {
        lsn: Lsn(lsn),
        tenants: vec![TENANT],
        records: records(&[TENANT], &changes),
        changes,
    }
}

fn drop_tx(lsn: u64, from: &[u8], to: &[u8]) -> Transaction {
    let changes = vec![Change::DropRange {
        table: Table::Row,
        from: from.to_vec(),
        to: to.to_vec(),
    }];
    Transaction {
        lsn: Lsn(lsn),
        tenants: vec![TENANT],
        records: records(&[TENANT], &changes),
        changes,
    }
}

fn assert_report_sums(r: &lotaki_test::rig::PowerCutReport) {
    assert_eq!(
        r.states_tested,
        r.clean + r.silent_losses + r.refused_healthy + r.panics,
        "report counters must sum to states_tested: {r:?}"
    );
}

fn expected_empty() -> ExpectedState {
    ExpectedState {
        must_have_lsn: Lsn(0),
        max_seen_lsn: Lsn(0),
        rows_by_lsn: vec![(Lsn(0), vec![])],
    }
}

fn collect_rows(store: &dyn Store) -> Result<Vec<(Table, Vec<u8>, Value)>, StoreError> {
    let view = store.view()?;
    let mut rows = Vec::new();
    for table in DATA_TABLES {
        view.scan(table, &[], None, false, &mut |k, v| {
            rows.push((table, k.to_vec(), v.clone()));
            ControlFlow::Continue(())
        })?;
    }
    Ok(rows)
}

fn check_store_matches_expected(store: Arc<dyn Store>, expected: &ExpectedState) -> OpenOutcome {
    let lsn = store.newest();
    if lsn < expected.must_have_lsn || lsn > expected.max_seen_lsn {
        return OpenOutcome::SilentLoss(format!(
            "recovered LSN {lsn:?} outside {:?}..={:?}",
            expected.must_have_lsn, expected.max_seen_lsn
        ));
    }
    let rows = match collect_rows(&*store) {
        Ok(r) => r,
        Err(e) => return OpenOutcome::Refused(e),
    };
    match expected.rows_by_lsn.iter().find(|(e, _)| *e == lsn) {
        Some((_, want)) if *want == rows => OpenOutcome::Opened {
            store,
            recovered_lsn: lsn,
        },
        Some((_, want)) => OpenOutcome::SilentLoss(format!(
            "row mismatch at {lsn:?}: got {rows:?}, want {want:?}"
        )),
        None => OpenOutcome::SilentLoss(format!("unexpected LSN {lsn:?} not in rows_by_lsn")),
    }
}

// ---------------------------------------------------------------------------
// Minimal configurable store for rig self-tests
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent failure toggles for MiniStore self-tests"
)]
struct MiniOpts {
    sync_data_on_disk: bool,
    sync_dir_on_create: bool,
    stop_on_flush_fail: bool,
    sync_on_follow_up: bool,
    trimmed_oldest: Option<Lsn>,
}

impl Default for MiniOpts {
    fn default() -> Self {
        Self {
            sync_data_on_disk: true,
            sync_dir_on_create: true,
            stop_on_flush_fail: true,
            sync_on_follow_up: true,
            trimmed_oldest: None,
        }
    }
}

struct MiniInner {
    lsn: u64,
    stopped: Option<String>,
    file: Arc<dyn DiskFile>,
    root: PathBuf,
    is_follow_up: bool,
}

struct MiniStore {
    disk: Arc<RecordingDisk>,
    opts: MiniOpts,
    inner: Mutex<MiniInner>,
}

struct MiniView {
    lsn: Lsn,
}

impl View for MiniView {
    fn lsn(&self) -> Lsn {
        self.lsn
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        if table == Table::Row && key == b"k" && self.lsn.0 > 0 {
            return Ok(Some(val(self.lsn.0, &self.lsn.0.to_le_bytes())));
        }
        Ok(None)
    }

    fn scan(
        &self,
        table: Table,
        _from: &[u8],
        _to: Option<&[u8]>,
        _backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        if table == Table::Row && self.lsn.0 > 0 {
            let v = val(self.lsn.0, &self.lsn.0.to_le_bytes());
            let _ = each(b"k", &v);
        }
        Ok(())
    }
}

impl MiniStore {
    fn create(
        disk: Arc<RecordingDisk>,
        root: &Path,
        opts: MiniOpts,
    ) -> Result<Arc<Self>, StoreError> {
        let tmp = root.with_file_name(format!(
            "{}.new",
            root.file_name().and_then(|n| n.to_str()).unwrap_or("lane")
        ));
        disk.create_dir_all(&tmp)?;
        let f = disk.open_file(&tmp.join("data.log"), OpenMode::CreateNew)?;
        f.write_all_at(0, &0u64.to_le_bytes())?;
        f.sync_data()?;
        drop(f);
        disk.sync_dir(&tmp)?;
        disk.rename(&tmp, root)?;
        if opts.sync_dir_on_create {
            let parent = match root.parent() {
                Some(p) if !p.as_os_str().is_empty() => p,
                _ => Path::new("."),
            };
            disk.sync_dir(parent)?;
        }
        let file = disk.open_file(&root.join("data.log"), OpenMode::ReadWrite)?;
        Ok(Arc::new(Self {
            disk,
            opts,
            inner: Mutex::new(MiniInner {
                lsn: 0,
                stopped: None,
                file,
                root: root.to_path_buf(),
                is_follow_up: false,
            }),
        }))
    }

    fn open(
        disk: Arc<RecordingDisk>,
        root: &Path,
        opts: MiniOpts,
    ) -> Result<Arc<Self>, StoreError> {
        let file = disk.open_file(&root.join("data.log"), OpenMode::ReadWrite)?;
        let mut buf = [0u8; 8];
        file.read_exact_at(0, &mut buf)?;
        let lsn = u64::from_le_bytes(buf);
        Ok(Arc::new(Self {
            disk,
            opts,
            inner: Mutex::new(MiniInner {
                lsn,
                stopped: None,
                file,
                root: root.to_path_buf(),
                is_follow_up: true,
            }),
        }))
    }
}

impl Store for MiniStore {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let mut st = self.inner.lock().expect("lock mini");
        if let Some(msg) = &st.stopped {
            return Err(StoreError::Stopped(msg.clone()));
        }
        let Some(last) = group.last() else {
            return Ok(());
        };
        let bytes = last.lsn.0.to_le_bytes();
        if let Err(e) = st.file.write_all_at(0, &bytes) {
            if self.opts.stop_on_flush_fail {
                st.stopped = Some(e.to_string());
            }
            return Err(StoreError::MaybeSaved(e.to_string()));
        }
        let should_sync = match save {
            Save::Disk if st.is_follow_up => self.opts.sync_on_follow_up,
            Save::Disk => self.opts.sync_data_on_disk,
            Save::Soon => false,
        };
        if should_sync && let Err(e) = st.file.sync_data() {
            if self.opts.stop_on_flush_fail {
                st.stopped = Some(e.to_string());
            }
            return Err(StoreError::MaybeSaved(e.to_string()));
        }
        st.lsn = last.lsn.0;
        let _ = (&self.disk, &st.root);
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let st = self.inner.lock().expect("lock mini");
        Ok(Arc::new(MiniView { lsn: Lsn(st.lsn) }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        if let Some(oldest) = self.opts.trimmed_oldest
            && after.0.saturating_add(1) < oldest.0
        {
            return Err(StoreError::Trimmed { oldest });
        }
        Ok(Box::new(std::iter::empty()))
    }

    fn log_of(&self, _tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        if let Some(oldest) = self.opts.trimmed_oldest
            && after.0.saturating_add(1) < oldest.0
        {
            return Err(StoreError::Trimmed { oldest });
        }
        Ok(Box::new(std::iter::empty()))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let mut st = self.inner.lock().expect("lock mini");
        if let Some(msg) = &st.stopped {
            return Err(StoreError::Stopped(msg.clone()));
        }
        if let Err(e) = st.file.sync_data() {
            if self.opts.stop_on_flush_fail {
                st.stopped = Some(e.to_string());
            }
            return Err(StoreError::MaybeSaved(e.to_string()));
        }
        Ok(Lsn(st.lsn))
    }

    fn newest(&self) -> Lsn {
        Lsn(self.inner.lock().expect("lock mini").lsn)
    }

    fn flushed(&self) -> Lsn {
        Lsn(self.inner.lock().expect("lock mini").lsn)
    }

    fn next(&self) -> Lsn {
        Lsn(self.inner.lock().expect("lock mini").lsn + 1)
    }

    fn skip_to(&self, _next: Lsn) -> Result<(), StoreError> {
        let st = self.inner.lock().expect("lock mini");
        if let Some(msg) = &st.stopped {
            return Err(StoreError::Stopped(msg.clone()));
        }
        Ok(())
    }

    fn trim(&self, _before: Lsn) -> Result<Lsn, StoreError> {
        let st = self.inner.lock().expect("lock mini");
        if let Some(msg) = &st.stopped {
            return Err(StoreError::Stopped(msg.clone()));
        }
        Ok(Lsn(1))
    }
}

fn mini_expected(max_lsn: u64, must_lsn: u64) -> ExpectedState {
    let rows_by_lsn = (0..=max_lsn)
        .map(|n| {
            let rows = if n == 0 {
                vec![]
            } else {
                vec![(Table::Row, b"k".to_vec(), val(n, &n.to_le_bytes()))]
            };
            (Lsn(n), rows)
        })
        .collect();
    ExpectedState {
        must_have_lsn: Lsn(must_lsn),
        max_seen_lsn: Lsn(max_lsn),
        rows_by_lsn,
    }
}

fn mini_follow_up(store: &dyn Store, cur: &ExpectedState) -> Result<ExpectedState, StoreError> {
    let next = store.next();
    store.write(&[put_tx(next.0, b"k", &next.0.to_le_bytes())], Save::Disk)?;
    let mut rows_by_lsn = cur.rows_by_lsn.clone();
    rows_by_lsn.push((
        next,
        vec![(
            Table::Row,
            b"k".to_vec(),
            val(next.0, &next.0.to_le_bytes()),
        )],
    ));
    Ok(ExpectedState {
        must_have_lsn: next,
        max_seen_lsn: next,
        rows_by_lsn,
    })
}

fn open_mini_and_check(
    dir: &Path,
    disk: Arc<RecordingDisk>,
    expected: &ExpectedState,
    opts: MiniOpts,
) -> OpenOutcome {
    if !disk.exists(dir).unwrap_or(false) {
        return OpenOutcome::Refused(StoreError::Io("lane path does not exist".to_owned()));
    }
    match MiniStore::open(disk, dir, opts) {
        Ok(s) => check_store_matches_expected(s, expected),
        Err(e) => OpenOutcome::Refused(e),
    }
}

// ---------------------------------------------------------------------------
// 1. Redaction and RigError
// ---------------------------------------------------------------------------

#[test]
fn disk_op_and_recording_disk_redact_random_seed() {
    let secret: u64 = 0x1234_5678_9ABC_DEF0;
    let op_a = DiskOp::RandomSeed { value: secret };
    let op_b = DiskOp::RandomSeed { value: secret ^ 1 };
    assert_ne!(op_a, op_b);
    assert_eq!(op_a, DiskOp::RandomSeed { value: secret });

    let dbg = format!("{op_a:?}");
    assert!(dbg.contains("<hidden>"), "expected <hidden> in {dbg}");
    assert!(
        !dbg.contains(&secret.to_string()),
        "decimal seed leaked: {dbg}"
    );
    assert!(
        !dbg.contains(&format!("{secret:x}")),
        "lower hex leaked: {dbg}"
    );
    assert!(
        !dbg.contains(&format!("{secret:X}")),
        "upper hex leaked: {dbg}"
    );

    let disk = RecordingDisk::new(42);
    let seed = disk.random_seed().expect("random_seed");
    let disk_dbg = format!("{disk:?}");
    assert!(
        disk_dbg.contains("<hidden>"),
        "expected <hidden> in {disk_dbg}"
    );
    assert!(
        !disk_dbg.contains(&seed.to_string()),
        "disk debug leaked decimal seed: {disk_dbg}"
    );
    assert!(
        !disk_dbg.contains(&format!("{seed:x}")),
        "disk debug leaked lower hex seed: {disk_dbg}"
    );
    assert!(
        !disk_dbg.contains(&format!("{seed:X}")),
        "disk debug leaked upper hex seed: {disk_dbg}"
    );
}

#[test]
fn rig_error_display_and_source() {
    let io_err = RigError::Io("disk full".to_owned());
    let store_err = RigError::Store(StoreError::TooHigh);
    let cfg_err = RigError::InvalidConfig("bad stride".to_owned());

    assert!(io_err.to_string().contains("disk full"));
    assert_ne!(store_err.to_string(), "");
    assert!(cfg_err.to_string().contains("bad stride"));

    assert!(io_err.source().is_none());
    assert!(cfg_err.source().is_none());
    assert_eq!(
        store_err.source().map(ToString::to_string),
        Some(StoreError::TooHigh.to_string())
    );
}

// ---------------------------------------------------------------------------
// 2. RecordingDisk Unix semantics, locks, normalization, clones, materialize_to
// ---------------------------------------------------------------------------

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers path normalization, OpenMode matrix, unlinked handles, and seed determinism"
)]
fn recording_disk_normalization_open_modes_and_unix_semantics() {
    let disk = RecordingDisk::new(777);
    disk.create_dir_all(Path::new("./lane/./sub"))
        .expect("create_dir_all");
    disk.sync_dir(Path::new("")).expect("sync empty dir as .");
    assert_eq!(disk.exists(Path::new("lane/sub")), Ok(true));
    assert_eq!(disk.exists(Path::new("./lane/./sub")), Ok(true));

    let mut entries = disk.read_dir(Path::new("./lane")).expect("read_dir");
    entries.sort();
    assert_eq!(entries, vec!["sub".to_owned()]);

    let ops = disk.ops();
    assert!(ops.contains(&DiskOp::CreateDirAll {
        path: PathBuf::from("lane/sub")
    }));
    assert!(ops.contains(&DiskOp::SyncDir {
        path: PathBuf::from(".")
    }));

    // OpenMode behaviors on missing and existing files.
    let target = Path::new("./lane/./file.bin");
    assert!(disk.open_file(target, OpenMode::Read).is_err());
    assert!(disk.open_file(target, OpenMode::ReadWrite).is_err());

    let f1 = disk
        .open_file(target, OpenMode::CreateNew)
        .expect("CreateNew");
    assert!(disk.open_file(target, OpenMode::CreateNew).is_err());
    f1.write_all_at(0, b"hello world").expect("write");
    assert_eq!(f1.file_len(), Ok(11));

    let f_ro = disk.open_file(target, OpenMode::Read).expect("Read");
    let mut buf = [0u8; 5];
    f_ro.read_exact_at(6, &mut buf).expect("read");
    assert_eq!(&buf, b"world");
    assert!(f_ro.write_all_at(0, b"nope").is_err());

    let f_oc = disk
        .open_file(target, OpenMode::OpenOrCreate)
        .expect("OpenOrCreate existing");
    assert_eq!(f_oc.file_len(), Ok(11));

    let inode_before = disk
        .ops()
        .iter()
        .find_map(|op| match op {
            DiskOp::OpenFile { path, inode, .. } if path == Path::new("lane/file.bin") => {
                Some(*inode)
            }
            _ => None,
        })
        .expect("open inode");

    let f_trunc = disk
        .open_file(target, OpenMode::CreateTruncate)
        .expect("CreateTruncate existing");
    assert_eq!(f_trunc.file_len(), Ok(0));
    let inode_trunc = disk
        .ops()
        .iter()
        .rev()
        .find_map(|op| match op {
            DiskOp::OpenFile {
                mode: OpenMode::CreateTruncate,
                inode,
                ..
            } => Some(*inode),
            _ => None,
        })
        .expect("trunc inode");
    assert_eq!(
        inode_before, inode_trunc,
        "CreateTruncate keeps inode in place"
    );

    // Unlinked open handle stays usable after remove_file.
    f_trunc
        .write_all_at(0, b"abcdef")
        .expect("write before unlink");
    disk.remove_file(target).expect("remove_file");
    assert_eq!(disk.exists(target), Ok(false));
    let mut after_unlink = [0u8; 6];
    f_trunc
        .read_exact_at(0, &mut after_unlink)
        .expect("read unlinked");
    assert_eq!(&after_unlink, b"abcdef");
    f_trunc.write_all_at(6, b"gh").expect("write unlinked");
    f_trunc.set_len(4).expect("set_len unlinked");
    f_trunc.sync_data().expect("sync_data unlinked");
    f_trunc.sync_all().expect("sync_all unlinked");
    assert_eq!(f_trunc.file_len(), Ok(4));

    // Unlinked open handle stays usable after overwriting rename.
    let a = Path::new("lane/a");
    let b = Path::new("lane/b");
    let fa = disk.open_file(a, OpenMode::CreateNew).expect("open a");
    fa.write_all_at(0, b"old-a").expect("write a");
    let fb = disk.open_file(b, OpenMode::CreateNew).expect("open b");
    fb.write_all_at(0, b"new-b").expect("write b");
    disk.rename(b, a).expect("overwrite rename");
    let mut old_buf = [0u8; 5];
    fa.read_exact_at(0, &mut old_buf).expect("read replaced a");
    assert_eq!(&old_buf, b"old-a");
    fa.write_all_at(0, b"ALT-A").expect("write replaced a");
    fa.set_len(3).expect("truncate replaced a");
    fa.sync_all().expect("sync replaced a");
    assert_eq!(fa.file_len(), Ok(3));

    disk.remove_dir_all(Path::new("lane/sub"))
        .expect("remove_dir_all");
    assert_eq!(disk.exists(Path::new("lane/sub")), Ok(false));

    // Determinism across identical seeds.
    let d1 = RecordingDisk::new(9001);
    let d2 = RecordingDisk::new(9001);
    assert_eq!(d1.random_seed(), d2.random_seed());
    assert_eq!(d1.random_seed(), d2.random_seed());
}

#[test]
fn recording_disk_locks_and_isolated_clones() {
    let disk = RecordingDisk::new(10);
    disk.create_dir_all(Path::new("lane")).expect("mkdir");
    let p = Path::new("lane/lock");
    let h1 = disk.open_file(p, OpenMode::CreateNew).expect("open h1");
    let h2 = disk.open_file(p, OpenMode::ReadWrite).expect("open h2");

    h1.try_lock_exclusive().expect("lock h1");
    assert!(
        h2.try_lock_exclusive().is_err(),
        "second handle must fail lock"
    );

    let cloned = disk.fresh_clone();
    let faulted = disk.with_fault(FaultKind::SyncData, 0, KernelWriteModel::DropUnwritten);
    let c_h = cloned
        .open_file(p, OpenMode::ReadWrite)
        .expect("cloned open");
    c_h.try_lock_exclusive()
        .expect("fresh_clone must clear locks");
    let f_h = faulted
        .open_file(p, OpenMode::ReadWrite)
        .expect("faulted open");
    f_h.try_lock_exclusive()
        .expect("with_fault must clear locks");

    // Mutating clones does not affect original.
    c_h.write_all_at(0, b"clone").expect("write clone");
    assert_eq!(h1.file_len(), Ok(0));
    let orig_ops = disk.ops().len();
    assert!(cloned.ops().len() > orig_ops);

    // Dropping h1 releases lock on original inode.
    drop(h1);
    h2.try_lock_exclusive().expect("re-lock after drop");
}

#[test]
fn recording_disk_unflushed_ranges_and_materialize_to() {
    let disk = RecordingDisk::new(55);
    disk.create_dir_all(Path::new("lane/sub")).expect("mkdir");
    disk.sync_dir(Path::new(".")).expect("sync .");
    disk.sync_dir(Path::new("lane")).expect("sync lane");
    disk.sync_dir(Path::new("lane/sub")).expect("sync sub");

    // a.bin: matches synced prefix 0..4, extends strictly past 4 -> included.
    let fa = disk
        .open_file(Path::new("lane/a.bin"), OpenMode::CreateNew)
        .unwrap();
    fa.write_all_at(0, b"1234").unwrap();
    fa.sync_data().unwrap();
    fa.write_all_at(4, b"56").unwrap();

    // b.bin: completely synced -> omitted.
    let fb = disk
        .open_file(Path::new("lane/b.bin"), OpenMode::CreateNew)
        .unwrap();
    fb.write_all_at(0, b"1234").unwrap();
    fb.sync_data().unwrap();

    // c.bin: prefix 0..4 differs from synced -> omitted.
    let fc = disk
        .open_file(Path::new("lane/c.bin"), OpenMode::CreateNew)
        .unwrap();
    fc.write_all_at(0, b"1234").unwrap();
    fc.sync_data().unwrap();
    fc.write_all_at(0, b"993456").unwrap();

    // sub/d.bin: synced len 0, unsynced len 2 -> included at offset 0.
    let fd = disk
        .open_file(Path::new("lane/sub/d.bin"), OpenMode::CreateNew)
        .unwrap();
    fd.write_all_at(0, b"xy").unwrap();

    // Outside root: omitted.
    disk.create_dir_all(Path::new("other")).unwrap();
    let fe = disk
        .open_file(Path::new("other/e.bin"), OpenMode::CreateNew)
        .unwrap();
    fe.write_all_at(0, b"zz").unwrap();
    disk.sync_dir(Path::new("lane")).unwrap();
    disk.sync_dir(Path::new("lane/sub")).unwrap();

    let mut ranges = disk.unflushed_ranges(Path::new("./lane")).expect("ranges");
    ranges.sort_by(|x, y| x.path.cmp(&y.path));
    assert_eq!(
        ranges,
        vec![
            UnflushedRange {
                path: PathBuf::from("a.bin"),
                from_offset: 4,
            },
            UnflushedRange {
                path: PathBuf::from("sub/d.bin"),
                from_offset: 0,
            },
        ]
    );

    let tmp = TempDir::new("mat");
    let synced_dir = tmp.path().join("synced");
    let synced_bytes = disk
        .materialize_to(&synced_dir, MaterializeState::SyncedOnly)
        .expect("materialize synced");
    assert_eq!(synced_bytes, 12, "4 + 4 + 4 synced bytes");
    assert_eq!(
        std::fs::read(synced_dir.join("lane/a.bin")).unwrap(),
        b"1234"
    );
    assert_eq!(
        std::fs::read(synced_dir.join("lane/b.bin")).unwrap(),
        b"1234"
    );
    assert_eq!(
        std::fs::read(synced_dir.join("lane/c.bin")).unwrap(),
        b"1234"
    );
    assert_eq!(
        std::fs::read(synced_dir.join("lane/sub/d.bin")).unwrap(),
        b""
    );

    let empty_dir = tmp.path().join("empty_target");
    std::fs::create_dir_all(&empty_dir).unwrap();
    let all_bytes = disk
        .materialize_to(&empty_dir, MaterializeState::IncludeUnsynced)
        .expect("materialize unsynced into empty dir");
    assert_eq!(all_bytes, 20, "6 + 4 + 6 + 2 + 2 bytes");
    assert_eq!(
        std::fs::read(empty_dir.join("lane/a.bin")).unwrap(),
        b"123456"
    );
    assert_eq!(
        std::fs::read(empty_dir.join("lane/c.bin")).unwrap(),
        b"993456"
    );
    assert_eq!(
        std::fs::read(empty_dir.join("lane/sub/d.bin")).unwrap(),
        b"xy"
    );

    let existing_file = tmp.path().join("file_target");
    std::fs::write(&existing_file, b"x").unwrap();
    assert!(matches!(
        disk.materialize_to(&existing_file, MaterializeState::SyncedOnly),
        Err(RigError::InvalidConfig(_))
    ));
    assert!(matches!(
        disk.materialize_to(&empty_dir, MaterializeState::SyncedOnly),
        Err(RigError::InvalidConfig(_))
    ));
}

// ---------------------------------------------------------------------------
// 3 & 4. Self-tests 1 & 2: skipped sync_data and skipped sync_dir
// ---------------------------------------------------------------------------

#[test]
fn self_test_power_cuts_catches_skipped_sync_data() {
    let disk = Arc::new(RecordingDisk::new(1));
    let root = Path::new("lane");
    let opts = MiniOpts {
        sync_data_on_disk: false,
        ..MiniOpts::default()
    };
    let s = MiniStore::create(Arc::clone(&disk), root, opts).expect("create");
    s.write(&[put_tx(1, b"k", &1u64.to_le_bytes())], Save::Disk)
        .expect("write");
    drop(s);

    let cfg = PowerCutConfig {
        seed: 7,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 4,
        second_cut: false,
    };
    let exp = mini_expected(1, 1);
    let report = run_power_cuts(
        &disk.trace(),
        root,
        &exp,
        cfg,
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .expect("run_power_cuts");
    assert_report_sums(&report);
    assert!(
        report.silent_losses > 0,
        "expected silent loss when sync_data is skipped: {report:?}"
    );
    assert!(report.first_failure.is_some());
}

#[test]
fn self_test_power_cuts_catches_skipped_sync_dir() {
    let disk = Arc::new(RecordingDisk::new(2));
    let root = Path::new("lane");
    let opts = MiniOpts {
        sync_dir_on_create: false,
        ..MiniOpts::default()
    };
    let s = MiniStore::create(Arc::clone(&disk), root, opts).expect("create");
    s.write(&[put_tx(1, b"k", &1u64.to_le_bytes())], Save::Disk)
        .expect("write");
    drop(s);

    let cfg = PowerCutConfig {
        seed: 8,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 4,
        second_cut: false,
    };
    let exp = mini_expected(1, 1);
    let report = run_power_cuts(
        &disk.trace(),
        root,
        &exp,
        cfg,
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .expect("run_power_cuts");
    assert_report_sums(&report);
    assert!(
        report.silent_losses > 0 || report.refused_healthy > 0,
        "expected failure when sync_dir is skipped: {report:?}"
    );
    assert!(report.first_failure.is_some());
}

// ---------------------------------------------------------------------------
// 5. Self-test 3: CreateTruncate replay
// ---------------------------------------------------------------------------

#[test]
fn self_test_create_truncate_replay() {
    let disk = RecordingDisk::new(3);
    let root = Path::new("lane");
    disk.create_dir_all(root).unwrap();
    disk.sync_dir(Path::new(".")).unwrap();
    let p = root.join("tmp");
    let f = disk.open_file(&p, OpenMode::CreateNew).unwrap();
    f.write_all_at(0, b"LONG-EXISTING-CONTENT").unwrap();
    f.sync_data().unwrap();
    disk.sync_dir(root).unwrap();
    drop(f);

    let f2 = disk.open_file(&p, OpenMode::CreateTruncate).unwrap();
    f2.write_all_at(0, b"SHORT").unwrap();
    f2.sync_data().unwrap();
    let trace_trunc = disk.trace();

    let tmp = TempDir::new("trunc");
    let cut1 = tmp.path().join("cut_trunc");
    let spec1 = CutSpec {
        cut_index: trace_trunc.ops.len() - 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        surviving_unflushed: vec![],
        tear_len: None,
        seed: 1,
    };
    RecordingDisk::materialize_cut(&trace_trunc, root, &spec1, &cut1).expect("cut with trunc");
    assert_eq!(std::fs::read(cut1.join("tmp")).unwrap(), b"SHORT");

    // Omitting CreateTruncate (using ReadWrite) leaves trailing old bytes.
    let disk_no = RecordingDisk::new(3);
    disk_no.create_dir_all(root).unwrap();
    disk_no.sync_dir(Path::new(".")).unwrap();
    let g = disk_no.open_file(&p, OpenMode::CreateNew).unwrap();
    g.write_all_at(0, b"LONG-EXISTING-CONTENT").unwrap();
    g.sync_data().unwrap();
    disk_no.sync_dir(root).unwrap();
    drop(g);

    let g2 = disk_no.open_file(&p, OpenMode::ReadWrite).unwrap();
    g2.write_all_at(0, b"SHORT").unwrap();
    g2.sync_data().unwrap();
    let trace_rw = disk_no.trace();

    let cut2 = tmp.path().join("cut_rw");
    let spec2 = CutSpec {
        cut_index: trace_rw.ops.len() - 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        surviving_unflushed: vec![],
        tear_len: None,
        seed: 1,
    };
    RecordingDisk::materialize_cut(&trace_rw, root, &spec2, &cut2).expect("cut without trunc");
    assert_eq!(
        std::fs::read(cut2.join("tmp")).unwrap(),
        b"SHORTEXISTING-CONTENT"
    );
}

// ---------------------------------------------------------------------------
// 6. Self-test 4: Poison semantics + R3-S1 + DropUnwritten all 16 FaultKinds
// ---------------------------------------------------------------------------

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers SyncData, SyncAll, SyncDir, and partial/empty/overflow WriteAllAt poison rules"
)]
fn self_test_poison_keep_unwritten_readable() {
    // 6a. Failed SyncData emits FileDirty; retry never promotes dirty bytes or len delta.
    let base = RecordingDisk::new(11);
    let root = Path::new("lane");
    base.create_dir_all(root).unwrap();
    base.sync_dir(Path::new(".")).unwrap();
    let f = base
        .open_file(&root.join("d"), OpenMode::CreateNew)
        .unwrap();
    f.write_all_at(0, b"BASE").unwrap();
    f.sync_data().unwrap();
    base.sync_dir(root).unwrap();

    let fd_sync = base.with_fault(
        FaultKind::SyncData,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let ff = fd_sync
        .open_file(&root.join("d"), OpenMode::ReadWrite)
        .unwrap();
    ff.write_all_at(4, b"-DIRTY").unwrap();
    assert!(ff.sync_data().is_err());
    assert_eq!(fd_sync.fault_fired(), Some((FaultKind::SyncData, 0)));
    // Unsynced stays readable.
    let mut rd = [0u8; 10];
    ff.read_exact_at(0, &mut rd).unwrap();
    assert_eq!(&rd, b"BASE-DIRTY");
    // Retry sync_data must NOT promote poisoned bytes/len.
    ff.sync_data().expect("retry sync_data");

    let tr = fd_sync.trace();
    assert!(
        tr.poison_events
            .iter()
            .any(|(_, m)| matches!(m, PoisonMark::FileDirty { .. })),
        "expected FileDirty in {tr:?}"
    );
    let tmp = TempDir::new("poison");
    let mat_sync = tmp.path().join("mat_sync");
    fd_sync
        .materialize_to(&mat_sync, MaterializeState::SyncedOnly)
        .unwrap();
    assert_eq!(std::fs::read(mat_sync.join("lane/d")).unwrap(), b"BASE");
    let cut_sync = tmp.path().join("cut_sync");
    let spec = CutSpec {
        cut_index: tr.ops.len() - 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        surviving_unflushed: vec![],
        tear_len: None,
        seed: 1,
    };
    RecordingDisk::materialize_cut(&tr, root, &spec, &cut_sync).unwrap();
    assert_eq!(std::fs::read(cut_sync.join("d")).unwrap(), b"BASE");

    // 6b. Failed SyncAll also emits FileDirty and blocks promotion.
    let fd_all = base.with_fault(
        FaultKind::SyncAll,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let fa = fd_all
        .open_file(&root.join("d"), OpenMode::ReadWrite)
        .unwrap();
    fa.write_all_at(4, b"-ALL").unwrap();
    assert!(fa.sync_all().is_err());
    fa.sync_all().expect("retry sync_all");
    let tr_all = fd_all.trace();
    assert!(
        tr_all
            .poison_events
            .iter()
            .any(|(_, m)| matches!(m, PoisonMark::FileDirty { .. }))
    );
    let mat_all = tmp.path().join("mat_all");
    fd_all
        .materialize_to(&mat_all, MaterializeState::SyncedOnly)
        .unwrap();
    assert_eq!(std::fs::read(mat_all.join("lane/d")).unwrap(), b"BASE");

    // 6c. Failed SyncDir emits DirDirty; retry never promotes dirty adds/overwrites/removals.
    let fd_dir = base.with_fault(
        FaultKind::SyncDir,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let fadd = fd_dir
        .open_file(&root.join("added"), OpenMode::CreateNew)
        .unwrap();
    fadd.write_all_at(0, b"A").unwrap();
    fadd.sync_data().unwrap();
    let fover = fd_dir
        .open_file(&root.join("tmp2"), OpenMode::CreateNew)
        .unwrap();
    fover.write_all_at(0, b"O").unwrap();
    fover.sync_data().unwrap();
    fd_dir.rename(&root.join("tmp2"), &root.join("d")).unwrap();
    assert!(fd_dir.sync_dir(root).is_err());
    assert_eq!(fd_dir.exists(&root.join("added")), Ok(true));
    fd_dir.sync_dir(root).expect("retry sync_dir");
    let tr_dir = fd_dir.trace();
    assert!(
        tr_dir
            .poison_events
            .iter()
            .any(|(_, m)| matches!(m, PoisonMark::DirDirty { path } if path == root))
    );
    let mat_dir = tmp.path().join("mat_dir");
    fd_dir
        .materialize_to(&mat_dir, MaterializeState::SyncedOnly)
        .unwrap();
    assert!(!mat_dir.join("lane/added").exists());
    assert_eq!(std::fs::read(mat_dir.join("lane/d")).unwrap(), b"BASE");

    // 6d. Failed WriteAllAt > 512 B with zero hole records ONLY first 512 B + FileRange(poisons_len = true).
    let fd_wr = base.with_fault(
        FaultKind::WriteAllAt,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let fw = fd_wr
        .open_file(&root.join("d"), OpenMode::ReadWrite)
        .unwrap();
    let payload = vec![0x5Au8; 700];
    assert!(fw.write_all_at(100, &payload).is_err());
    fw.sync_data().expect("retry sync after partial write");
    let tr_wr = fd_wr.trace();
    let recorded_wr = tr_wr
        .ops
        .iter()
        .find_map(|op| match op {
            DiskOp::WriteAllAt { offset, bytes, .. } if *offset == 100 => Some(bytes.clone()),
            _ => None,
        })
        .expect("partial write op");
    assert_eq!(recorded_wr.len(), 512, "only 512 B prefix recorded");
    assert!(tr_wr.poison_events.iter().any(|(_, m)| matches!(
        m,
        PoisonMark::FileRange {
            from_offset: 4,
            len: 608,
            poisons_len: true,
            ..
        }
    )));
    let mat_wr = tmp.path().join("mat_wr");
    fd_wr
        .materialize_to(&mat_wr, MaterializeState::SyncedOnly)
        .unwrap();
    assert_eq!(std::fs::read(mat_wr.join("lane/d")).unwrap(), b"BASE");

    // Failed WriteAllAt inside existing synced range sets poisons_len = false.
    let base_big = RecordingDisk::new(12);
    base_big.create_dir_all(root).unwrap();
    base_big.sync_dir(Path::new(".")).unwrap();
    let fb = base_big
        .open_file(&root.join("big"), OpenMode::CreateNew)
        .unwrap();
    fb.write_all_at(0, &vec![1u8; 1024]).unwrap();
    fb.sync_data().unwrap();
    base_big.sync_dir(root).unwrap();
    let fd_in = base_big.with_fault(
        FaultKind::WriteAllAt,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let fbi = fd_in
        .open_file(&root.join("big"), OpenMode::ReadWrite)
        .unwrap();
    assert!(fbi.write_all_at(0, &vec![2u8; 600]).is_err());
    assert!(fd_in.trace().poison_events.iter().any(|(_, m)| matches!(
        m,
        PoisonMark::FileRange {
            from_offset: 0,
            len: 512,
            poisons_len: false,
            ..
        }
    )));

    // Empty WriteAllAt and offset overflow emit no op and no poison.
    let fd_empty = base.with_fault(
        FaultKind::WriteAllAt,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let ops_before = fd_empty.ops().len();
    let fe = fd_empty
        .open_file(&root.join("d"), OpenMode::ReadWrite)
        .unwrap();
    assert!(fe.write_all_at(0, &[]).is_err());
    assert_eq!(fd_empty.trace().poison_events.len(), 0);
    assert!(
        !fd_empty.ops()[ops_before..]
            .iter()
            .any(|op| matches!(op, DiskOp::WriteAllAt { .. }))
    );

    let fd_ovf = base.with_fault(
        FaultKind::WriteAllAt,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let ops_before_ovf = fd_ovf.ops().len();
    let fo = fd_ovf
        .open_file(&root.join("d"), OpenMode::ReadWrite)
        .unwrap();
    assert!(fo.write_all_at(u64::MAX - 10, &[1u8; 32]).is_err());
    assert_eq!(fd_ovf.trace().poison_events.len(), 0);
    assert!(
        !fd_ovf.ops()[ops_before_ovf..]
            .iter()
            .any(|op| matches!(op, DiskOp::WriteAllAt { .. }))
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers post-reboot clean poison across WriteAllAt, SyncData, and SyncDir"
)]
fn self_test_r3_s1_cut_disk_starts_with_clean_poison() {
    let tmp = TempDir::new("r3s1");
    let root = Path::new("lane");

    // 1. Cut at failed WriteAllAt under KeepUnwrittenReadable + StrictFlushedOnly.
    {
        let base = RecordingDisk::new(21);
        base.create_dir_all(root).unwrap();
        base.sync_dir(Path::new(".")).unwrap();
        let f = base
            .open_file(&root.join("data"), OpenMode::CreateNew)
            .unwrap();
        f.write_all_at(0, b"SEED").unwrap();
        f.sync_data().unwrap();
        base.sync_dir(root).unwrap();

        let fd = base.with_fault(
            FaultKind::WriteAllAt,
            0,
            KernelWriteModel::KeepUnwrittenReadable,
        );
        let fw = fd
            .open_file(&root.join("data"), OpenMode::ReadWrite)
            .unwrap();
        assert!(fw.write_all_at(4, &vec![0xAAu8; 600]).is_err());
        let trace = fd.trace();
        let cut_dir = tmp.path().join("cut_wr");
        let spec = CutSpec {
            cut_index: trace.ops.len() - 1,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        };
        let cut_disk = RecordingDisk::materialize_cut(&trace, root, &spec, &cut_dir).unwrap();
        let post = cut_disk
            .open_file(&cut_dir.join("data"), OpenMode::ReadWrite)
            .unwrap();
        post.write_all_at(4, b"-POST-WR").unwrap();
        post.sync_data().unwrap();
        let out = tmp.path().join("out_wr");
        cut_disk
            .materialize_to(&out, MaterializeState::SyncedOnly)
            .unwrap();
        let found = find_file_named(&out, "data").expect("materialized data");
        assert_eq!(std::fs::read(found).unwrap(), b"SEED-POST-WR");
    }

    // 2. Cut at failed SyncData under KeepUnwrittenReadable + StrictFlushedOnly.
    {
        let base = RecordingDisk::new(22);
        base.create_dir_all(root).unwrap();
        base.sync_dir(Path::new(".")).unwrap();
        let f = base
            .open_file(&root.join("data"), OpenMode::CreateNew)
            .unwrap();
        f.write_all_at(0, b"SEED").unwrap();
        f.sync_data().unwrap();
        base.sync_dir(root).unwrap();

        let fd = base.with_fault(
            FaultKind::SyncData,
            0,
            KernelWriteModel::KeepUnwrittenReadable,
        );
        let fw = fd
            .open_file(&root.join("data"), OpenMode::ReadWrite)
            .unwrap();
        fw.write_all_at(4, b"-DIRTY").unwrap();
        assert!(fw.sync_data().is_err());
        let trace = fd.trace();
        let cut_dir = tmp.path().join("cut_sd");
        let spec = CutSpec {
            cut_index: trace.ops.len() - 1,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        };
        let cut_disk = RecordingDisk::materialize_cut(&trace, root, &spec, &cut_dir).unwrap();
        let post = cut_disk
            .open_file(&cut_dir.join("data"), OpenMode::ReadWrite)
            .unwrap();
        post.write_all_at(4, b"-POST-SD").unwrap();
        post.sync_data().unwrap();
        let out = tmp.path().join("out_sd");
        cut_disk
            .materialize_to(&out, MaterializeState::SyncedOnly)
            .unwrap();
        let found = find_file_named(&out, "data").expect("materialized data");
        assert_eq!(std::fs::read(found).unwrap(), b"SEED-POST-SD");
    }

    // 3. Cut at failed SyncDir under KeepUnwrittenReadable + StrictFlushedOnly.
    {
        let base = RecordingDisk::new(23);
        base.create_dir_all(root).unwrap();
        base.sync_dir(Path::new(".")).unwrap();
        base.sync_dir(root).unwrap();

        let fd = base.with_fault(
            FaultKind::SyncDir,
            0,
            KernelWriteModel::KeepUnwrittenReadable,
        );
        let fw = fd
            .open_file(&root.join("name"), OpenMode::CreateNew)
            .unwrap();
        fw.write_all_at(0, b"OLD").unwrap();
        fw.sync_data().unwrap();
        assert!(fd.sync_dir(root).is_err());
        let trace = fd.trace();
        let cut_dir = tmp.path().join("cut_sdir");
        let spec = CutSpec {
            cut_index: trace.ops.len() - 1,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        };
        let cut_disk = RecordingDisk::materialize_cut(&trace, root, &spec, &cut_dir).unwrap();
        let post = cut_disk
            .open_file(&cut_dir.join("name"), OpenMode::CreateNew)
            .unwrap();
        post.write_all_at(0, b"POST-DIR").unwrap();
        post.sync_data().unwrap();
        cut_disk.sync_dir(&cut_dir).unwrap();
        let out = tmp.path().join("out_sdir");
        cut_disk
            .materialize_to(&out, MaterializeState::SyncedOnly)
            .unwrap();
        let found = find_file_named(&out, "name").expect("materialized name");
        assert_eq!(std::fs::read(found).unwrap(), b"POST-DIR");
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exercises all 16 FaultKind variants under DropUnwritten"
)]
fn self_test_drop_unwritten_all_16_fault_kinds() {
    let base = RecordingDisk::new(31);
    base.create_dir_all(Path::new("src")).unwrap();
    base.create_dir_all(Path::new("dst")).unwrap();
    base.sync_dir(Path::new(".")).unwrap();
    let f = base
        .open_file(Path::new("src/f"), OpenMode::CreateNew)
        .unwrap();
    f.write_all_at(0, b"SYNCED").unwrap();
    f.sync_data().unwrap();
    base.sync_dir(Path::new("src")).unwrap();
    base.sync_dir(Path::new("dst")).unwrap();
    drop(f);

    let all_kinds = [
        FaultKind::OpenFile,
        FaultKind::CreateDirAll,
        FaultKind::ReadDir,
        FaultKind::Rename,
        FaultKind::RemoveFile,
        FaultKind::RemoveDirAll,
        FaultKind::Exists,
        FaultKind::SyncDir,
        FaultKind::RandomSeed,
        FaultKind::ReadExactAt,
        FaultKind::WriteAllAt,
        FaultKind::FileLen,
        FaultKind::SetLen,
        FaultKind::SyncAll,
        FaultKind::SyncData,
        FaultKind::TryLockExclusive,
    ];

    for kind in all_kinds {
        let fd = base.with_fault(kind, 0, KernelWriteModel::DropUnwritten);
        let ops_before = fd.ops().len();
        match kind {
            FaultKind::OpenFile => {
                assert!(
                    fd.open_file(Path::new("src/new"), OpenMode::CreateNew)
                        .is_err()
                );
                assert_eq!(fd.ops().len(), ops_before);
            }
            FaultKind::CreateDirAll => {
                assert!(fd.create_dir_all(Path::new("src/sub")).is_err());
                assert_eq!(fd.ops().len(), ops_before);
            }
            FaultKind::ReadDir => {
                assert!(fd.read_dir(Path::new("src")).is_err());
                assert_eq!(fd.ops().len(), ops_before);
            }
            FaultKind::Rename => {
                // Dirty both parent dirs first; DropUnwritten reverts both.
                let _ = fd
                    .open_file(Path::new("src/dirty_s"), OpenMode::CreateNew)
                    .unwrap();
                let _ = fd
                    .open_file(Path::new("dst/dirty_d"), OpenMode::CreateNew)
                    .unwrap();
                let before_ren = fd.ops().len();
                assert!(fd.rename(Path::new("src/f"), Path::new("dst/f")).is_err());
                assert_eq!(fd.ops().len(), before_ren);
                assert_eq!(fd.exists(Path::new("src/dirty_s")), Ok(false));
                assert_eq!(fd.exists(Path::new("dst/dirty_d")), Ok(false));
            }
            FaultKind::RemoveFile => {
                assert!(fd.remove_file(Path::new("src/f")).is_err());
                assert_eq!(fd.ops().len(), ops_before);
                assert_eq!(fd.exists(Path::new("src/f")), Ok(true));
            }
            FaultKind::RemoveDirAll => {
                assert!(fd.remove_dir_all(Path::new("dst")).is_err());
                assert_eq!(fd.ops().len(), ops_before);
                assert_eq!(fd.exists(Path::new("dst")), Ok(true));
            }
            FaultKind::Exists => {
                assert!(fd.exists(Path::new("src/f")).is_err());
                assert_eq!(fd.ops().len(), ops_before);
            }
            FaultKind::SyncDir => {
                let fh = fd
                    .open_file(Path::new("src/extra"), OpenMode::CreateNew)
                    .unwrap();
                fh.write_all_at(0, b"KEPT").unwrap();
                assert!(fd.sync_dir(Path::new("src")).is_err());
                assert_eq!(fd.exists(Path::new("src/extra")), Ok(false));
                let mut b = [0u8; 4];
                fh.read_exact_at(0, &mut b)
                    .expect("open handle stays valid via inode");
                assert_eq!(&b, b"KEPT");
            }
            FaultKind::RandomSeed => {
                assert!(fd.random_seed().is_err());
                assert_eq!(fd.ops().len(), ops_before);
            }
            FaultKind::ReadExactAt => {
                let h = fd.open_file(Path::new("src/f"), OpenMode::Read).unwrap();
                let before_rd = fd.ops().len();
                let mut buf = [0u8; 4];
                assert!(h.read_exact_at(0, &mut buf).is_err());
                assert_eq!(fd.ops().len(), before_rd);
            }
            FaultKind::WriteAllAt => {
                let h = fd
                    .open_file(Path::new("src/f"), OpenMode::ReadWrite)
                    .unwrap();
                let before_wr = fd.ops().len();
                assert!(h.write_all_at(0, b"MUTATE").is_err());
                assert_eq!(fd.ops().len(), before_wr);
                let mut buf = [0u8; 6];
                h.read_exact_at(0, &mut buf).unwrap();
                assert_eq!(&buf, b"SYNCED");
            }
            FaultKind::FileLen => {
                let h = fd.open_file(Path::new("src/f"), OpenMode::Read).unwrap();
                let before_len = fd.ops().len();
                assert!(h.file_len().is_err());
                assert_eq!(fd.ops().len(), before_len);
            }
            FaultKind::SetLen => {
                let h = fd
                    .open_file(Path::new("src/f"), OpenMode::ReadWrite)
                    .unwrap();
                let before_sl = fd.ops().len();
                assert!(h.set_len(1).is_err());
                assert_eq!(fd.ops().len(), before_sl);
                assert_eq!(h.file_len(), Ok(6));
            }
            FaultKind::SyncAll => {
                let h = fd
                    .open_file(Path::new("src/f"), OpenMode::ReadWrite)
                    .unwrap();
                h.write_all_at(0, b"DIRTY!").unwrap();
                assert!(h.sync_all().is_err());
                let mut buf = [0u8; 6];
                h.read_exact_at(0, &mut buf).unwrap();
                assert_eq!(&buf, b"SYNCED");
            }
            FaultKind::SyncData => {
                let h = fd
                    .open_file(Path::new("src/f"), OpenMode::ReadWrite)
                    .unwrap();
                h.write_all_at(0, b"DIRTY!").unwrap();
                assert!(h.sync_data().is_err());
                let mut buf = [0u8; 6];
                h.read_exact_at(0, &mut buf).unwrap();
                assert_eq!(&buf, b"SYNCED");
            }
            FaultKind::TryLockExclusive => {
                let h = fd
                    .open_file(Path::new("src/f"), OpenMode::ReadWrite)
                    .unwrap();
                let before_lk = fd.ops().len();
                assert!(h.try_lock_exclusive().is_err());
                assert_eq!(fd.ops().len(), before_lk);
            }
        }
        assert_eq!(
            fd.fault_fired(),
            Some((kind, 0)),
            "fault_fired mismatch for {kind:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 7. Self-test 5: sweep_failed_flushes catches accepting writes after failure
// ---------------------------------------------------------------------------

#[test]
fn self_test_sweep_failed_flushes_catches_writes_after_failure() {
    let opts = MiniOpts {
        stop_on_flush_fail: false,
        ..MiniOpts::default()
    };
    let cut_cfg = PowerCutConfig {
        seed: 5,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 2,
        second_cut: false,
    };
    let report = sweep_failed_flushes(
        &[FaultKind::SyncData],
        KernelWriteModel::KeepUnwrittenReadable,
        cut_cfg,
        &|site: FaultSite| {
            if site.nth == 0 {
                ExpectedFaultBehavior::IoOrDamaged
            } else {
                ExpectedFaultBehavior::MaybeSavedThenStopped
            }
        },
        &|disk| {
            let root = PathBuf::from("lane");
            let s = match MiniStore::create(disk, &root, opts) {
                Ok(s) => s,
                Err(e) => {
                    return WorkloadOutcome {
                        source_root: root,
                        store: None,
                        expected: expected_empty(),
                        call_result: Err(e),
                    };
                }
            };
            let res = s.write(&[put_tx(1, b"k", &1u64.to_le_bytes())], Save::Disk);
            WorkloadOutcome {
                source_root: root,
                store: Some(s),
                expected: mini_expected(1, 0),
                call_result: res,
            }
        },
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .expect("sweep_failed_flushes");
    assert!(
        report.silent_losses + report.refused_healthy > 0,
        "expected broken store to be caught: {report:?}"
    );
    assert!(report.first_failure_site.is_some());
    assert!(report.first_failure.is_some());
}

// ---------------------------------------------------------------------------
// 8. Self-test 7: callback panics caught via catch_unwind
// ---------------------------------------------------------------------------

#[test]
fn self_test_callback_panics_caught() {
    let disk = Arc::new(RecordingDisk::new(41));
    let root = Path::new("lane");
    let opts = MiniOpts::default();
    let s = MiniStore::create(Arc::clone(&disk), root, opts).unwrap();
    s.write(&[put_tx(1, b"k", &1u64.to_le_bytes())], Save::Disk)
        .unwrap();
    drop(s);

    let trace = disk.trace();
    let exp = mini_expected(1, 1);
    let cfg = PowerCutConfig {
        seed: 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 100,
        random_subsets: 1,
        second_cut: false,
    };

    let r_open = run_power_cuts(
        &trace,
        root,
        &exp,
        cfg,
        &|_, _, _| panic!("boom in open_and_check"),
        &mini_follow_up,
    )
    .expect("open panic caught");
    assert_report_sums(&r_open);
    assert!(r_open.panics > 0);
    assert!(r_open.first_failure.is_some());

    let r_fu = run_power_cuts(
        &trace,
        root,
        &exp,
        cfg,
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &|_, _| panic!("boom in write_follow_up"),
    )
    .expect("follow-up panic caught");
    assert_report_sums(&r_fu);
    assert_eq!(r_fu.clean, 0);
    assert!(r_fu.panics > 0);
    assert!(r_fu.first_failure.is_some());

    let r_wl = sweep_failed_flushes(
        &[FaultKind::SyncData],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|_| ExpectedFaultBehavior::IoOrDamaged,
        &|_| panic!("boom in workload"),
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .expect("workload panic caught");
    assert!(r_wl.panics > 0);
    assert!(r_wl.first_failure.is_some());

    let r_cls = sweep_failed_flushes(
        &[FaultKind::SyncData],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|_| panic!("boom in classify"),
        &|d| {
            let root = PathBuf::from("lane");
            let res = MiniStore::create(d, &root, opts).map(|_| ());
            WorkloadOutcome {
                source_root: root,
                store: None,
                expected: expected_empty(),
                call_result: res,
            }
        },
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .expect("classify panic caught");
    assert!(r_cls.panics > 0);
    assert!(r_cls.first_failure.is_some());
}

// ---------------------------------------------------------------------------
// 9. Self-test 8: Depth-2 second_cut, R3-M1, R3-M2, R3-M3
// ---------------------------------------------------------------------------

#[test]
fn self_test_second_cut_and_reopen2_r3_m1_r3_m2() {
    let disk = Arc::new(RecordingDisk::new(61));
    let root = Path::new("lane");
    let opts = MiniOpts::default();
    let s = MiniStore::create(Arc::clone(&disk), root, opts).unwrap();
    s.write(&[put_tx(1, b"k", &1u64.to_le_bytes())], Save::Disk)
        .unwrap();
    drop(s);
    let trace = disk.trace();
    let exp = mini_expected(1, 0);

    // Depth-1 vs depth-2 state counts; follow_up writes on the handle opened during recovery (R3-M2).
    let cfg_d1 = PowerCutConfig {
        seed: 2,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 1,
        second_cut: false,
    };
    let cfg_d2 = PowerCutConfig {
        second_cut: true,
        ..cfg_d1
    };
    let r1 = run_power_cuts(
        &trace,
        root,
        &exp,
        cfg_d1,
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .unwrap();
    let r2 = run_power_cuts(
        &trace,
        root,
        &exp,
        cfg_d2,
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .unwrap();
    assert_report_sums(&r1);
    assert_report_sums(&r2);
    assert_eq!(r1.clean, r1.states_tested);
    assert_eq!(r2.clean, r2.states_tested);
    assert!(
        r2.states_tested > r1.states_tested,
        "second_cut must test recovery and follow-up cuts: d1={r1:?} d2={r2:?}"
    );

    // R3-M1a: Reopen #2 receives a SyncedOnly clone remapped to reopen2_dir; unsynced follow-up fails it.
    let seen_dirs: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let no_sync_fu = MiniOpts {
        sync_on_follow_up: false,
        ..MiniOpts::default()
    };
    let r_nosync = run_power_cuts(
        &trace,
        root,
        &exp,
        PowerCutConfig {
            stride: 100,
            ..cfg_d1
        },
        &|dir, d, e| {
            seen_dirs.lock().unwrap().push(dir.to_path_buf());
            open_mini_and_check(dir, d, e, no_sync_fu)
        },
        &mini_follow_up,
    )
    .unwrap();
    assert_report_sums(&r_nosync);
    assert!(
        r_nosync.clean < r_nosync.states_tested,
        "Cut 1 must not stay clean when Reopen #2 fails: {r_nosync:?}"
    );
    assert_eq!(r_nosync.silent_losses, 1, "{r_nosync:?}");
    assert_eq!(r_nosync.refused_healthy, 0, "{r_nosync:?}");
    let dirs = seen_dirs.lock().unwrap();
    assert!(
        dirs.len() >= 2 && dirs[0] != dirs[1],
        "distinct cut1 and reopen2 dirs: {dirs:?}"
    );

    // R3-M1b: Cut 1 succeeds, write_follow_up returns Err -> Cut 1 flips to refused_healthy.
    let r_fu_err = run_power_cuts(
        &trace,
        root,
        &exp,
        PowerCutConfig {
            stride: 100,
            ..cfg_d1
        },
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &|_, _| Err(StoreError::Io("follow-up refused".to_owned())),
    )
    .unwrap();
    assert_report_sums(&r_fu_err);
    assert!(
        r_fu_err.clean < r_fu_err.states_tested,
        "Cut 1 must not stay clean when follow-up errors: {r_fu_err:?}"
    );
    assert_eq!(r_fu_err.refused_healthy, 1, "{r_fu_err:?}");
    assert_eq!(r_fu_err.silent_losses, 0, "{r_fu_err:?}");
    assert!(r_fu_err.first_failure.is_some());
}

#[test]
fn self_test_r3_m3_post_rename_create_sync_dir_and_absent_dir() {
    let opts = MiniOpts::default();
    let cfg = PowerCutConfig {
        seed: 3,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 2,
        second_cut: false,
    };

    // Post-rename SyncDir failure under KeepUnwrittenReadable: unsynced exists == true, synced == false.
    let rep = sweep_failed_flushes(
        &[FaultKind::SyncDir],
        KernelWriteModel::KeepUnwrittenReadable,
        cfg,
        &|_| ExpectedFaultBehavior::IoOrDamaged,
        &|disk| {
            let root = PathBuf::from("lane");
            let res = MiniStore::create(disk, &root, opts).map(|_| ());
            WorkloadOutcome {
                source_root: root,
                store: None,
                expected: expected_empty(),
                call_result: res,
            }
        },
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .expect("sweep SyncDir create");
    assert_eq!(rep.clean, rep.runs_tested, "expected all clean: {rep:?}");
    assert_eq!(rep.silent_losses, 0);
    assert_eq!(rep.refused_healthy, 0);
    assert_eq!(rep.panics, 0);
    assert_eq!(
        rep.power_cut_states_tested, 0,
        "create SyncDir failure with must_have_lsn=0 must skip run_power_cuts"
    );

    // Direct run_power_cuts with absent dir and must_have_lsn == 0 counts clean.
    let trace_absent = RecordedTrace::from_ops(vec![DiskOp::CreateDirAll {
        path: PathBuf::from("lane.new"),
    }]);
    let r_abs = run_power_cuts(
        &trace_absent,
        Path::new("lane"),
        &expected_empty(),
        cfg,
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .expect("run_power_cuts absent");
    assert_report_sums(&r_abs);
    assert_eq!(r_abs.clean, r_abs.states_tested);
    assert_eq!(r_abs.refused_healthy, 0);
    assert_eq!(r_abs.silent_losses, 0);
}

// ---------------------------------------------------------------------------
// 10. Self-test 9: InvalidConfig, replay modes, 6 behaviors, 1.2 & 1.3 sweeps
// ---------------------------------------------------------------------------

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exercises every InvalidConfig check and positive replay mode"
)]
fn invalid_config_validations_and_replay_modes() {
    let root = Path::new("lane");
    let valid_trace = RecordedTrace::from_ops(vec![DiskOp::CreateDirAll {
        path: root.to_path_buf(),
    }]);
    let base_cfg = PowerCutConfig {
        seed: 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 1,
        second_cut: false,
    };
    let noop_open = |_: &Path, _: Arc<RecordingDisk>, _: &ExpectedState| {
        OpenOutcome::Refused(StoreError::Io("unused".to_owned()))
    };
    let noop_fu = |_: &dyn Store, e: &ExpectedState| Ok(e.clone());

    // PowerCutConfig bounds.
    for bad_cfg in [
        PowerCutConfig {
            stride: 0,
            ..base_cfg
        },
        PowerCutConfig {
            random_subsets: 31,
            ..base_cfg
        },
    ] {
        assert!(matches!(
            run_power_cuts(
                &valid_trace,
                root,
                &expected_empty(),
                bad_cfg,
                &noop_open,
                &noop_fu
            ),
            Err(RigError::InvalidConfig(_))
        ));
    }

    // ExpectedState validations.
    for bad_exp in [
        ExpectedState {
            must_have_lsn: Lsn(2),
            max_seen_lsn: Lsn(1),
            rows_by_lsn: vec![],
        },
        ExpectedState {
            must_have_lsn: Lsn(0),
            max_seen_lsn: Lsn(2),
            rows_by_lsn: vec![(Lsn(2), vec![]), (Lsn(1), vec![])],
        },
        ExpectedState {
            must_have_lsn: Lsn(0),
            max_seen_lsn: Lsn(2),
            rows_by_lsn: vec![(Lsn(1), vec![]), (Lsn(1), vec![])],
        },
        ExpectedState {
            must_have_lsn: Lsn(0),
            max_seen_lsn: Lsn(1),
            rows_by_lsn: vec![(Lsn(2), vec![])],
        },
    ] {
        assert!(matches!(
            run_power_cuts(&valid_trace, root, &bad_exp, base_cfg, &noop_open, &noop_fu),
            Err(RigError::InvalidConfig(_))
        ));
    }

    // sweep_failed_flushes empty kinds and invalid WorkloadOutcome::expected.
    assert!(matches!(
        sweep_failed_flushes(
            &[],
            KernelWriteModel::DropUnwritten,
            base_cfg,
            &|_| ExpectedFaultBehavior::IoOrDamaged,
            &|_| WorkloadOutcome {
                source_root: root.to_path_buf(),
                store: None,
                expected: expected_empty(),
                call_result: Ok(()),
            },
            &noop_open,
            &noop_fu,
        ),
        Err(RigError::InvalidConfig(_))
    ));
    assert!(matches!(
        sweep_failed_flushes(
            &[FaultKind::Exists],
            KernelWriteModel::DropUnwritten,
            base_cfg,
            &|_| ExpectedFaultBehavior::IoOrDamaged,
            &|d| {
                let _ = d.exists(root);
                WorkloadOutcome {
                    source_root: root.to_path_buf(),
                    store: None,
                    expected: ExpectedState {
                        must_have_lsn: Lsn(3),
                        max_seen_lsn: Lsn(1),
                        rows_by_lsn: vec![],
                    },
                    call_result: Err(StoreError::Io("err".to_owned())),
                }
            },
            &noop_open,
            &noop_fu,
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // materialize_cut InvalidConfig conditions.
    let tmp = TempDir::new("bad_cut");
    let cut_dir = tmp.path().join("cut");
    let bad_spec = |tr: &RecordedTrace, spec: CutSpec, src: &Path, dst: &Path| {
        assert!(
            matches!(
                RecordingDisk::materialize_cut(tr, src, &spec, dst),
                Err(RigError::InvalidConfig(_))
            ),
            "expected InvalidConfig for {spec:?} on {tr:?}"
        );
    };

    let empty_tr = RecordedTrace::from_ops(vec![]);
    let sp0 = CutSpec {
        cut_index: 0,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        surviving_unflushed: vec![],
        tear_len: None,
        seed: 1,
    };
    bad_spec(&empty_tr, sp0.clone(), root, &cut_dir);
    bad_spec(
        &valid_trace,
        CutSpec {
            cut_index: 1,
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );

    // Unsorted poison_events, out-of-range at_op_count, missing inode, FileRange overflow.
    let p_ops = vec![
        DiskOp::CreateDirAll {
            path: root.to_path_buf(),
        },
        DiskOp::OpenFile {
            path: root.join("f"),
            mode: OpenMode::CreateNew,
            handle: 1,
            inode: 1,
        },
    ];
    bad_spec(
        &RecordedTrace {
            ops: p_ops.clone(),
            poison_events: vec![
                (2, PoisonMark::FileDirty { inode: 1 }),
                (1, PoisonMark::FileDirty { inode: 1 }),
            ],
        },
        CutSpec {
            cut_index: 1,
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );
    bad_spec(
        &RecordedTrace {
            ops: p_ops.clone(),
            poison_events: vec![(3, PoisonMark::FileDirty { inode: 1 })],
        },
        CutSpec {
            cut_index: 1,
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );
    bad_spec(
        &RecordedTrace {
            ops: p_ops.clone(),
            poison_events: vec![(0, PoisonMark::FileDirty { inode: 99 })],
        },
        CutSpec {
            cut_index: 1,
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );
    bad_spec(
        &RecordedTrace {
            ops: p_ops.clone(),
            poison_events: vec![(
                2,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: u64::MAX - 4,
                    len: 10,
                    poisons_len: true,
                },
            )],
        },
        CutSpec {
            cut_index: 1,
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );

    // surviving_unflushed validation across DiskOrder variants and tear_len.
    let wr_trace = RecordedTrace::from_ops(vec![
        DiskOp::CreateDirAll {
            path: root.to_path_buf(),
        },
        DiskOp::SyncDir {
            path: PathBuf::from("."),
        },
        DiskOp::OpenFile {
            path: root.join("f"),
            mode: OpenMode::CreateNew,
            handle: 1,
            inode: 1,
        },
        DiskOp::SyncDir {
            path: root.to_path_buf(),
        },
        DiskOp::WriteAllAt {
            handle: 1,
            inode: 1,
            path: root.join("f"),
            offset: 0,
            bytes: vec![1u8; 1024],
        },
        DiskOp::WriteAllAt {
            handle: 1,
            inode: 1,
            path: root.join("f"),
            offset: 1024,
            bytes: vec![2u8; 1024],
        },
    ]);
    // Non-empty under StrictFlushedOnly.
    bad_spec(
        &wr_trace,
        CutSpec {
            cut_index: 5,
            surviving_unflushed: vec![4],
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );
    // Unsorted / duplicate / > cut_index / sync op in surviving_unflushed.
    for bad_surv in [vec![5, 4], vec![4, 4], vec![6], vec![3]] {
        bad_spec(
            &wr_trace,
            CutSpec {
                cut_index: 5,
                order: DiskOrder::OrderedWrites,
                surviving_unflushed: bad_surv,
                ..sp0.clone()
            },
            root,
            &cut_dir,
        );
    }
    // Non-prefix under OrderedWrites.
    bad_spec(
        &wr_trace,
        CutSpec {
            cut_index: 5,
            order: DiskOrder::OrderedWrites,
            surviving_unflushed: vec![5],
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );
    // Dir-entry op under OrderedWrites & DirEntriesImmediate (CreateTruncate on missing path too).
    let create_tr = RecordedTrace::from_ops(vec![
        DiskOp::CreateDirAll {
            path: root.to_path_buf(),
        },
        DiskOp::OpenFile {
            path: root.join("miss"),
            mode: OpenMode::CreateTruncate,
            handle: 1,
            inode: 1,
        },
    ]);
    bad_spec(
        &create_tr,
        CutSpec {
            cut_index: 1,
            order: DiskOrder::OrderedWrites,
            surviving_unflushed: vec![1],
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );
    bad_spec(
        &create_tr,
        CutSpec {
            cut_index: 1,
            order: DiskOrder::DirEntriesImmediate,
            surviving_unflushed: vec![1],
            ..sp0.clone()
        },
        root,
        &cut_dir,
    );
    // tear_len rules.
    bad_spec(
        &wr_trace,
        CutSpec {
            cut_index: 5,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![4],
            tear_len: Some(512),
            seed: 1,
        },
        root,
        &cut_dir,
    );
    bad_spec(
        &wr_trace,
        CutSpec {
            cut_index: 5,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::Sector512,
            surviving_unflushed: vec![],
            tear_len: Some(512),
            seed: 1,
        },
        root,
        &cut_dir,
    );
    bad_spec(
        &wr_trace,
        CutSpec {
            cut_index: 5,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::Sector512,
            surviving_unflushed: vec![4],
            tear_len: Some(1024),
            seed: 1,
        },
        root,
        &cut_dir,
    );
    // Missing file_name() and unmapped path.
    bad_spec(&valid_trace, sp0.clone(), Path::new("/"), &cut_dir);
    bad_spec(&valid_trace, sp0.clone(), root, Path::new("/"));
    let unmapped = RecordedTrace::from_ops(vec![DiskOp::CreateDirAll {
        path: PathBuf::from("elsewhere/dir"),
    }]);
    bad_spec(&unmapped, sp0.clone(), root, &cut_dir);
    // Non-empty dir or existing file at dir / <dir>.new.
    let occupied = tmp.path().join("occupied");
    std::fs::create_dir_all(occupied.join("child")).unwrap();
    bad_spec(&valid_trace, sp0.clone(), root, &occupied);
    let occ_new_parent = tmp.path().join("occ_new");
    std::fs::create_dir_all(&occ_new_parent).unwrap();
    let occ_target = occ_new_parent.join("cut");
    std::fs::write(occ_new_parent.join("cut.new"), b"x").unwrap();
    bad_spec(&valid_trace, sp0, root, &occ_target);

    // Positive replay: OrderedWrites + Sector512/Block4096 + tear_len, and DirEntriesImmediate.
    let cut_sec = tmp.path().join("cut_sec");
    RecordingDisk::materialize_cut(
        &wr_trace,
        root,
        &CutSpec {
            cut_index: 5,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::Sector512,
            surviving_unflushed: vec![4],
            tear_len: Some(512),
            seed: 1,
        },
        &cut_sec,
    )
    .expect("OrderedWrites Sector512");
    assert_eq!(std::fs::read(cut_sec.join("f")).unwrap().len(), 512);

    let cut_blk = tmp.path().join("cut_blk");
    let big_wr = RecordedTrace::from_ops(vec![
        DiskOp::CreateDirAll {
            path: root.to_path_buf(),
        },
        DiskOp::SyncDir {
            path: PathBuf::from("."),
        },
        DiskOp::OpenFile {
            path: root.join("f"),
            mode: OpenMode::CreateNew,
            handle: 1,
            inode: 1,
        },
        DiskOp::SyncDir {
            path: root.to_path_buf(),
        },
        DiskOp::WriteAllAt {
            handle: 1,
            inode: 1,
            path: root.join("f"),
            offset: 0,
            bytes: vec![7u8; 8192],
        },
    ]);
    RecordingDisk::materialize_cut(
        &big_wr,
        root,
        &CutSpec {
            cut_index: 4,
            order: DiskOrder::DirEntriesImmediate,
            tear: TearGranularity::Block4096,
            surviving_unflushed: vec![4],
            tear_len: Some(4096),
            seed: 1,
        },
        &cut_blk,
    )
    .expect("DirEntriesImmediate Block4096");
    assert_eq!(std::fs::read(cut_blk.join("f")).unwrap().len(), 4096);

    // R3-L2 positive: CreateTruncate on existing file under OrderedWrites, and poisoned WriteAllAt after SyncData.
    let r3_l2_tr = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::OpenFile {
                path: root.join("f"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("f"),
                offset: 0,
                bytes: vec![9u8; 100],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("f"),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("f"),
                mode: OpenMode::CreateTruncate,
                handle: 2,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 2,
                inode: 1,
                path: root.join("f"),
                offset: 0,
                bytes: vec![3u8; 60],
            },
            DiskOp::SyncData {
                handle: 2,
                inode: 1,
                path: root.join("f"),
            },
        ],
        poison_events: vec![(
            8,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 0,
                len: 60,
                poisons_len: false,
            },
        )],
    };
    let cut_l2 = tmp.path().join("cut_l2");
    RecordingDisk::materialize_cut(
        &r3_l2_tr,
        root,
        &CutSpec {
            cut_index: 8,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![6, 7],
            tear_len: None,
            seed: 1,
        },
        &cut_l2,
    )
    .expect("R3-L2 CreateTruncate existing + poisoned WriteAllAt valid");
    assert_eq!(std::fs::read(cut_l2.join("f")).unwrap(), vec![3u8; 60]);
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exercises all six ExpectedFaultBehavior contracts plus Trimmed retry and store None"
)]
fn sweep_failed_flushes_all_six_behaviors_and_trimmed_retry() {
    let cfg = PowerCutConfig {
        seed: 9,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 10,
        random_subsets: 1,
        second_cut: false,
    };
    let opts = MiniOpts {
        trimmed_oldest: Some(Lsn(3)),
        ..MiniOpts::default()
    };

    // 1. MaybeSavedThenStopped with Trimmed { oldest: Lsn(3) } read retry.
    let rep_ms = sweep_failed_flushes(
        &[FaultKind::SyncData],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|site| {
            if site.nth == 0 {
                ExpectedFaultBehavior::IoOrDamaged
            } else {
                ExpectedFaultBehavior::MaybeSavedThenStopped
            }
        },
        &|disk| {
            let root = PathBuf::from("lane");
            let s = match MiniStore::create(disk, &root, opts) {
                Ok(s) => s,
                Err(e) => {
                    return WorkloadOutcome {
                        source_root: root,
                        store: None,
                        expected: expected_empty(),
                        call_result: Err(e),
                    };
                }
            };
            let res = s.write(&[put_tx(1, b"k", &1u64.to_le_bytes())], Save::Disk);
            WorkloadOutcome {
                source_root: root,
                store: Some(s),
                expected: mini_expected(1, 0),
                call_result: res,
            }
        },
        &|dir, d, e| open_mini_and_check(dir, d, e, opts),
        &mini_follow_up,
    )
    .unwrap();
    assert_eq!(rep_ms.clean, rep_ms.runs_tested, "{rep_ms:?}");

    // 2. OkThenStopped, StoppedDirectly, CloseIoOrMaybeSaved, AsyncStop.
    for behavior in [
        ExpectedFaultBehavior::OkThenStopped,
        ExpectedFaultBehavior::StoppedDirectly,
        ExpectedFaultBehavior::CloseIoOrMaybeSaved,
        ExpectedFaultBehavior::AsyncStop,
    ] {
        let rep = sweep_failed_flushes(
            &[FaultKind::Exists],
            KernelWriteModel::DropUnwritten,
            cfg,
            &|_| behavior,
            &|disk| {
                let root = PathBuf::from("lane");
                let s = MiniStore::create(Arc::clone(&disk), &root, MiniOpts::default()).unwrap();
                let _ = disk.exists(&root);
                match behavior {
                    ExpectedFaultBehavior::OkThenStopped => {
                        s.inner.lock().unwrap().stopped = Some("post-vis".to_owned());
                        WorkloadOutcome {
                            source_root: root,
                            store: Some(s),
                            expected: expected_empty(),
                            call_result: Ok(()),
                        }
                    }
                    ExpectedFaultBehavior::StoppedDirectly => {
                        s.inner.lock().unwrap().stopped = Some("trim fail".to_owned());
                        WorkloadOutcome {
                            source_root: root,
                            store: Some(s),
                            expected: expected_empty(),
                            call_result: Err(StoreError::Stopped("trim fail".to_owned())),
                        }
                    }
                    ExpectedFaultBehavior::CloseIoOrMaybeSaved => WorkloadOutcome {
                        source_root: root,
                        store: None,
                        expected: expected_empty(),
                        call_result: Err(StoreError::MaybeSaved("close".to_owned())),
                    },
                    ExpectedFaultBehavior::AsyncStop => {
                        s.inner.lock().unwrap().stopped = Some("async".to_owned());
                        WorkloadOutcome {
                            source_root: root,
                            store: Some(s),
                            expected: expected_empty(),
                            call_result: Ok(()),
                        }
                    }
                    _ => unreachable!(),
                }
            },
            &|dir, d, e| open_mini_and_check(dir, d, e, MiniOpts::default()),
            &mini_follow_up,
        )
        .unwrap();
        assert_eq!(rep.clean, rep.runs_tested, "{behavior:?}: {rep:?}");

        // store: None must count refused_healthy for the 4 store-requiring behaviors.
        if behavior != ExpectedFaultBehavior::CloseIoOrMaybeSaved {
            let rep_none = sweep_failed_flushes(
                &[FaultKind::Exists],
                KernelWriteModel::DropUnwritten,
                cfg,
                &|_| behavior,
                &|disk| {
                    let root = PathBuf::from("lane");
                    let _ = disk.exists(&root);
                    WorkloadOutcome {
                        source_root: root,
                        store: None,
                        expected: expected_empty(),
                        call_result: Err(StoreError::Stopped("none".to_owned())),
                    }
                },
                &|dir, d, e| open_mini_and_check(dir, d, e, MiniOpts::default()),
                &mini_follow_up,
            )
            .unwrap();
            assert!(
                rep_none.refused_healthy > 0,
                "store: None must be refused_healthy for {behavior:?}: {rep_none:?}"
            );
        }
    }

    // Also MaybeSavedThenStopped with store: None -> refused_healthy.
    let rep_ms_none = sweep_failed_flushes(
        &[FaultKind::Exists],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|_| ExpectedFaultBehavior::MaybeSavedThenStopped,
        &|disk| {
            let root = PathBuf::from("lane");
            let _ = disk.exists(&root);
            WorkloadOutcome {
                source_root: root,
                store: None,
                expected: expected_empty(),
                call_result: Err(StoreError::MaybeSaved("none".to_owned())),
            }
        },
        &|dir, d, e| open_mini_and_check(dir, d, e, MiniOpts::default()),
        &mini_follow_up,
    )
    .unwrap();
    assert!(rep_ms_none.refused_healthy > 0);
}

#[test]
fn local_sweep_memory_1_2() {
    let mem = Memory::new();
    mem.write(&[put_tx(1, b"m", b"val")], Save::Disk)
        .expect("memory write");
    assert_eq!(mem.flushed(), Lsn(1));

    // Memory is in-memory only and performs no disk I/O, so must_have_lsn is 0.
    let trace = RecordedTrace::from_ops(vec![DiskOp::CreateDirAll {
        path: PathBuf::from("mem"),
    }]);
    let cfg = PowerCutConfig {
        seed: 12,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 1,
        second_cut: false,
    };
    let report = run_power_cuts(
        &trace,
        Path::new("mem"),
        &expected_empty(),
        cfg,
        &|_, _, e| check_store_matches_expected(Arc::new(Memory::new()), e),
        &|store, e| {
            let next = store.next();
            store.write(&[put_tx(next.0, b"m", b"fu")], Save::Disk)?;
            let mut rows = e.rows_by_lsn.clone();
            rows.push((next, vec![(Table::Row, b"m".to_vec(), val(next.0, b"fu"))]));
            Ok(ExpectedState {
                must_have_lsn: Lsn(0),
                max_seen_lsn: next,
                rows_by_lsn: rows,
            })
        },
    )
    .expect("memory run_power_cuts");
    assert_report_sums(&report);
    assert_eq!(report.silent_losses, 0);
    assert_eq!(report.refused_healthy, 0);
    assert_eq!(report.panics, 0);
}

#[derive(Clone, Copy)]
enum LanePhase {
    Create,
    WriteDisk,
    WriteSoon,
    WriteDrop,
    Trim,
    Close,
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "runs local Lane 1.3 power-cut, failed-flush, open, and AsyncStop sweeps"
)]
fn local_sweep_lane_1_3_power_cuts_and_failed_flushes() {
    let start = Instant::now();
    let opts = lane_opts(Duration::from_secs(3600));
    let root = Path::new("lane");
    let tx1 = put_tx(1, b"a", b"one");
    let tx2 = put_tx(2, b"b", b"two");
    let tx3 = drop_tx(3, b"a", b"b");

    let rows0: Vec<(Table, Vec<u8>, Value)> = vec![];
    let rows1 = vec![(Table::Row, b"a".to_vec(), val(1, b"one"))];
    let rows2 = vec![
        (Table::Row, b"a".to_vec(), val(1, b"one")),
        (Table::Row, b"b".to_vec(), val(2, b"two")),
    ];
    let rows3 = vec![(Table::Row, b"b".to_vec(), val(2, b"two"))];

    let open_lane = |dir: &Path, disk: Arc<RecordingDisk>, e: &ExpectedState| {
        if !disk.exists(dir).unwrap_or(false) {
            return OpenOutcome::Refused(StoreError::Io("lane path does not exist".to_owned()));
        }
        match Lane::open(dir, opts, as_dyn_disk(&disk), simple_reader()) {
            Ok(lane) => check_store_matches_expected(lane, e),
            Err(err) => OpenOutcome::Refused(err),
        }
    };
    let lane_follow_up = |store: &dyn Store, cur: &ExpectedState| {
        let next = store.next();
        let tx = put_tx(next.0, b"fu", b"dur");
        store.write(&[tx], Save::Disk)?;
        let mut rows = cur
            .rows_by_lsn
            .iter()
            .find(|(l, _)| *l == cur.max_seen_lsn)
            .map_or_default(|(_, r)| r.clone());
        rows.push((Table::Row, b"fu".to_vec(), val(next.0, b"dur")));
        rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let mut rows_by_lsn = cur.rows_by_lsn.clone();
        rows_by_lsn.push((next, rows));
        Ok(ExpectedState {
            must_have_lsn: next,
            max_seen_lsn: next,
            rows_by_lsn,
        })
    };

    // 1. Power-cut sweep over Lane::create + write(Disk) + write(Soon) + flush + close.
    let disk = Arc::new(RecordingDisk::new(101));
    let lane = Lane::create(root, opts, as_dyn_disk(&disk), simple_reader()).expect("create lane");
    lane.write(std::slice::from_ref(&tx1), Save::Disk)
        .expect("tx1");
    lane.write(std::slice::from_ref(&tx2), Save::Soon)
        .expect("tx2");
    lane.flush().expect("flush");
    lane.close().expect("close");

    let pc_exp = ExpectedState {
        must_have_lsn: Lsn(0),
        max_seen_lsn: Lsn(2),
        rows_by_lsn: vec![
            (Lsn(0), rows0.clone()),
            (Lsn(1), rows1.clone()),
            (Lsn(2), rows2.clone()),
        ],
    };
    let pc_rep = run_power_cuts(
        &disk.trace(),
        root,
        &pc_exp,
        PowerCutConfig {
            seed: 13,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            stride: 4,
            random_subsets: 4,
            second_cut: true,
        },
        &open_lane,
        &lane_follow_up,
    )
    .expect("lane power cuts");
    assert_report_sums(&pc_rep);
    assert_eq!(pc_rep.silent_losses, 0, "{pc_rep:?}");
    assert_eq!(pc_rep.refused_healthy, 0, "{pc_rep:?}");
    assert_eq!(pc_rep.panics, 0, "{pc_rep:?}");

    // 2. Failed-flush sweep over Lane lifecycle (Create, WriteDisk, WriteSoon, WriteDrop, Trim, Close).
    let cur_phase = Arc::new(Mutex::new(LanePhase::Create));
    let sweep_cfg = PowerCutConfig {
        seed: 17,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 16,
        random_subsets: 2,
        second_cut: false,
    };
    let kinds = [
        FaultKind::WriteAllAt,
        FaultKind::SyncData,
        FaultKind::SyncAll,
        FaultKind::SyncDir,
        FaultKind::OpenFile,
        FaultKind::CreateDirAll,
        FaultKind::Rename,
        FaultKind::RemoveFile,
        FaultKind::SetLen,
        FaultKind::TryLockExclusive,
        FaultKind::Exists,
        FaultKind::RandomSeed,
    ];
    for model in [
        KernelWriteModel::KeepUnwrittenReadable,
        KernelWriteModel::DropUnwritten,
    ] {
        let p_cls = Arc::clone(&cur_phase);
        let p_wl = Arc::clone(&cur_phase);
        let rep = sweep_failed_flushes(
            &kinds,
            model,
            sweep_cfg,
            &|site| match *p_cls.lock().unwrap() {
                LanePhase::Create => ExpectedFaultBehavior::IoOrDamaged,
                LanePhase::WriteDisk | LanePhase::WriteSoon | LanePhase::WriteDrop => {
                    if site.path.file_name() == Some(std::ffi::OsStr::new("reached"))
                        || site.path.to_string_lossy().contains("tables")
                    {
                        ExpectedFaultBehavior::OkThenStopped
                    } else {
                        ExpectedFaultBehavior::MaybeSavedThenStopped
                    }
                }
                LanePhase::Trim => ExpectedFaultBehavior::StoppedDirectly,
                LanePhase::Close => ExpectedFaultBehavior::CloseIoOrMaybeSaved,
            },
            &|d| {
                let root = PathBuf::from("lane");
                *p_wl.lock().unwrap() = LanePhase::Create;
                let lane = match Lane::create(&root, opts, as_dyn_disk(&d), simple_reader()) {
                    Ok(l) => l,
                    Err(e) => {
                        return WorkloadOutcome {
                            source_root: root,
                            store: None,
                            expected: expected_empty(),
                            call_result: Err(e),
                        };
                    }
                };
                *p_wl.lock().unwrap() = LanePhase::WriteDisk;
                match lane.write(std::slice::from_ref(&tx1), Save::Disk) {
                    Err(e) => {
                        return WorkloadOutcome {
                            source_root: root,
                            store: Some(lane),
                            expected: ExpectedState {
                                must_have_lsn: Lsn(0),
                                max_seen_lsn: Lsn(1),
                                rows_by_lsn: vec![(Lsn(0), rows0.clone()), (Lsn(1), rows1.clone())],
                            },
                            call_result: Err(e),
                        };
                    }
                    Ok(()) if d.fault_fired().is_some() => {
                        return WorkloadOutcome {
                            source_root: root,
                            store: Some(lane),
                            expected: ExpectedState {
                                must_have_lsn: Lsn(0),
                                max_seen_lsn: Lsn(1),
                                rows_by_lsn: vec![(Lsn(0), rows0.clone()), (Lsn(1), rows1.clone())],
                            },
                            call_result: Ok(()),
                        };
                    }
                    Ok(()) => {}
                }
                *p_wl.lock().unwrap() = LanePhase::WriteSoon;
                match lane.write(std::slice::from_ref(&tx2), Save::Soon) {
                    Err(e) => {
                        return WorkloadOutcome {
                            source_root: root,
                            store: Some(lane),
                            expected: ExpectedState {
                                must_have_lsn: Lsn(1),
                                max_seen_lsn: Lsn(2),
                                rows_by_lsn: vec![(Lsn(1), rows1.clone()), (Lsn(2), rows2.clone())],
                            },
                            call_result: Err(e),
                        };
                    }
                    Ok(()) if d.fault_fired().is_some() => {
                        return WorkloadOutcome {
                            source_root: root,
                            store: Some(lane),
                            expected: ExpectedState {
                                must_have_lsn: Lsn(1),
                                max_seen_lsn: Lsn(2),
                                rows_by_lsn: vec![(Lsn(1), rows1.clone()), (Lsn(2), rows2.clone())],
                            },
                            call_result: Ok(()),
                        };
                    }
                    Ok(()) => {}
                }
                *p_wl.lock().unwrap() = LanePhase::WriteDrop;
                match lane.write(std::slice::from_ref(&tx3), Save::Disk) {
                    Err(e) => {
                        return WorkloadOutcome {
                            source_root: root,
                            store: Some(lane),
                            expected: ExpectedState {
                                must_have_lsn: Lsn(1),
                                max_seen_lsn: Lsn(3),
                                rows_by_lsn: vec![
                                    (Lsn(1), rows1.clone()),
                                    (Lsn(2), rows2.clone()),
                                    (Lsn(3), rows3.clone()),
                                ],
                            },
                            call_result: Err(e),
                        };
                    }
                    Ok(()) if d.fault_fired().is_some() => {
                        return WorkloadOutcome {
                            source_root: root,
                            store: Some(lane),
                            expected: ExpectedState {
                                must_have_lsn: Lsn(3),
                                max_seen_lsn: Lsn(3),
                                rows_by_lsn: vec![(Lsn(3), rows3.clone())],
                            },
                            call_result: Ok(()),
                        };
                    }
                    Ok(()) => {}
                }
                *p_wl.lock().unwrap() = LanePhase::Trim;
                if let Err(e) = lane.trim(Lsn(2)) {
                    return WorkloadOutcome {
                        source_root: root,
                        store: Some(lane),
                        expected: ExpectedState {
                            must_have_lsn: Lsn(3),
                            max_seen_lsn: Lsn(3),
                            rows_by_lsn: vec![(Lsn(3), rows3.clone())],
                        },
                        call_result: Err(e),
                    };
                }
                *p_wl.lock().unwrap() = LanePhase::Close;
                let res = lane.close();
                WorkloadOutcome {
                    source_root: root,
                    store: None,
                    expected: ExpectedState {
                        must_have_lsn: Lsn(3),
                        max_seen_lsn: Lsn(3),
                        rows_by_lsn: vec![(Lsn(3), rows3.clone())],
                    },
                    call_result: res,
                }
            },
            &open_lane,
            &lane_follow_up,
        )
        .expect("lane failed-flush sweep");
        assert_eq!(rep.silent_losses, 0, "{model:?}: {rep:?}");
        assert_eq!(rep.refused_healthy, 0, "{model:?}: {rep:?}");
        assert_eq!(rep.panics, 0, "{model:?}: {rep:?}");
    }

    // 3. Lane::open read faults (ReadExactAt, FileLen, ReadDir).
    let open_rep = sweep_failed_flushes(
        &[
            FaultKind::ReadExactAt,
            FaultKind::FileLen,
            FaultKind::ReadDir,
        ],
        KernelWriteModel::DropUnwritten,
        sweep_cfg,
        &|_| ExpectedFaultBehavior::IoOrDamaged,
        &|d| {
            let root = PathBuf::from("lane");
            let lane = Lane::create(&root, opts, as_dyn_disk(&d), simple_reader()).expect("create");
            lane.write(std::slice::from_ref(&tx1), Save::Disk)
                .expect("tx1");
            lane.close().expect("close");
            let res = Lane::open(&root, opts, as_dyn_disk(&d), simple_reader()).map(|_| ());
            WorkloadOutcome {
                source_root: root,
                store: None,
                expected: ExpectedState {
                    must_have_lsn: Lsn(1),
                    max_seen_lsn: Lsn(1),
                    rows_by_lsn: vec![(Lsn(1), rows1.clone())],
                },
                call_result: res,
            }
        },
        &open_lane,
        &lane_follow_up,
    )
    .expect("lane open sweep");
    assert_eq!(open_rep.silent_losses, 0, "{open_rep:?}");
    assert_eq!(open_rep.refused_healthy, 0, "{open_rep:?}");
    assert_eq!(open_rep.panics, 0, "{open_rep:?}");

    // 4. Dedicated short-reach_interval AsyncStop sweep on reached SyncAll.
    let fast_opts = lane_opts(Duration::from_millis(5));
    let async_phase = Arc::new(Mutex::new(true));
    let ap_cls = Arc::clone(&async_phase);
    let ap_wl = Arc::clone(&async_phase);
    let async_rep = sweep_failed_flushes(
        &[FaultKind::SyncAll],
        KernelWriteModel::KeepUnwrittenReadable,
        sweep_cfg,
        &|_| {
            if *ap_cls.lock().unwrap() {
                ExpectedFaultBehavior::IoOrDamaged
            } else {
                ExpectedFaultBehavior::AsyncStop
            }
        },
        &|d| {
            let root = PathBuf::from("lane");
            *ap_wl.lock().unwrap() = true;
            let lane = match Lane::create(&root, fast_opts, as_dyn_disk(&d), simple_reader()) {
                Ok(l) => l,
                Err(e) => {
                    return WorkloadOutcome {
                        source_root: root,
                        store: None,
                        expected: expected_empty(),
                        call_result: Err(e),
                    };
                }
            };
            *ap_wl.lock().unwrap() = false;
            lane.write(std::slice::from_ref(&tx1), Save::Disk)
                .expect("tx1 before async stop");
            let deadline = Instant::now() + Duration::from_millis(500);
            let mut call_res = Ok(());
            while Instant::now() < deadline {
                if d.fault_fired().is_some() {
                    let probe = lane.write(&[], Save::Disk);
                    if matches!(probe, Err(StoreError::Stopped(_))) {
                        call_res = probe;
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            WorkloadOutcome {
                source_root: root,
                store: Some(lane),
                expected: ExpectedState {
                    must_have_lsn: Lsn(1),
                    max_seen_lsn: Lsn(1),
                    rows_by_lsn: vec![(Lsn(1), rows1.clone())],
                },
                call_result: call_res,
            }
        },
        &open_lane,
        &lane_follow_up,
    )
    .expect("lane async stop sweep");
    assert_eq!(async_rep.silent_losses, 0, "{async_rep:?}");
    assert_eq!(async_rep.refused_healthy, 0, "{async_rep:?}");
    assert_eq!(async_rep.panics, 0, "{async_rep:?}");

    assert!(
        start.elapsed() < Duration::from_mins(20),
        "unexpectedly slow local lane sweep: {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 11. Coverage tests for public API edge paths
// ---------------------------------------------------------------------------

#[test]
fn disk_op_debug_all_variants_and_recording_disk_debug() {
    let p = PathBuf::from("lane/f");
    let ops = [
        DiskOp::CreateDirAll {
            path: PathBuf::from("lane"),
        },
        DiskOp::OpenFile {
            path: p.clone(),
            mode: OpenMode::CreateNew,
            handle: 1,
            inode: 2,
        },
        DiskOp::WriteAllAt {
            handle: 1,
            inode: 2,
            path: p.clone(),
            offset: 4,
            bytes: vec![1, 2, 3],
        },
        DiskOp::SetLen {
            handle: 1,
            inode: 2,
            path: p.clone(),
            len: 10,
        },
        DiskOp::Rename {
            from: p.clone(),
            to: PathBuf::from("lane/g"),
        },
        DiskOp::RemoveFile { path: p.clone() },
        DiskOp::RemoveDirAll {
            path: PathBuf::from("lane/sub"),
        },
        DiskOp::SyncData {
            handle: 1,
            inode: 2,
            path: p.clone(),
        },
        DiskOp::SyncAll {
            handle: 1,
            inode: 2,
            path: p.clone(),
        },
        DiskOp::SyncDir {
            path: PathBuf::from("lane"),
        },
    ];
    let expected_names = [
        "CreateDirAll",
        "OpenFile",
        "WriteAllAt",
        "SetLen",
        "Rename",
        "RemoveFile",
        "RemoveDirAll",
        "SyncData",
        "SyncAll",
        "SyncDir",
    ];
    for (op, name) in ops.iter().zip(expected_names) {
        let dbg = format!("{op:?}");
        assert!(dbg.contains(name), "expected {name} in {dbg}");
    }

    let disk = RecordingDisk::new(999);
    disk.create_dir_all(Path::new("lane")).unwrap();
    let _ = disk.random_seed().unwrap();
    let dbg = format!("{disk:?}");
    assert!(dbg.contains("RecordingDisk"), "{dbg}");
    assert!(dbg.contains("CreateDirAll"), "{dbg}");
    assert!(dbg.contains("<hidden>"), "{dbg}");
    assert!(!dbg.contains("999"), "{dbg}");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exercises OrderedWrites, DirEntriesImmediate, Sector512, Block4096, and Phase 2 replay ops"
)]
fn run_power_cuts_ordered_writes_and_dir_entries_immediate() {
    let root = Path::new("lane");
    let disk = RecordingDisk::new(42);
    disk.create_dir_all(&root.join("sub")).unwrap();
    disk.create_dir_all(&root.join("sub")).unwrap();
    disk.sync_dir(Path::new(".")).unwrap();
    disk.sync_dir(root).unwrap();

    let f = disk
        .open_file(&root.join("data"), OpenMode::CreateNew)
        .unwrap();
    f.write_all_at(0, b"INITIAL-LONG-CONTENT").unwrap();
    f.set_len(32).unwrap();
    f.sync_all().unwrap();
    disk.sync_dir(root).unwrap();
    drop(f);

    // Truncate existing file, extend with SetLen, and write > 4096 B so Sector512 and Block4096 tear.
    let f2 = disk
        .open_file(&root.join("data"), OpenMode::CreateTruncate)
        .unwrap();
    f2.set_len(12).unwrap();
    let big = vec![0xABu8; 5000];
    f2.write_all_at(0, &big).unwrap();
    f2.write_all_at(0, &vec![0xCDu8; 700]).unwrap();
    disk.rename(&root.join("data"), &root.join("data")).unwrap();
    let trace = disk.trace();

    let base_open = |_: &Path, _: Arc<RecordingDisk>, e: &ExpectedState| OpenOutcome::Opened {
        store: Arc::new(Memory::new()),
        recovered_lsn: e.must_have_lsn,
    };
    let noop_fu = |_: &dyn Store, e: &ExpectedState| Ok(e.clone());

    for (order, tear) in [
        (DiskOrder::OrderedWrites, TearGranularity::Sector512),
        (DiskOrder::OrderedWrites, TearGranularity::WholeOp),
        (DiskOrder::DirEntriesImmediate, TearGranularity::Block4096),
    ] {
        let rep = run_power_cuts(
            &trace,
            root,
            &expected_empty(),
            PowerCutConfig {
                seed: 7,
                order,
                tear,
                stride: 1,
                random_subsets: 4,
                second_cut: false,
            },
            &base_open,
            &noop_fu,
        )
        .expect("run_power_cuts");
        assert_report_sums(&rep);
        assert!(rep.states_tested > 0);
        assert_eq!(rep.clean, rep.states_tested, "{order:?}/{tear:?}: {rep:?}");
    }

    // Phase 2 surviving CreateTruncate, SetLen, and torn WriteAllAt.
    let tmp = TempDir::new("phase2");
    let trunc_idx = trace
        .ops
        .iter()
        .position(|op| {
            matches!(
                op,
                DiskOp::OpenFile {
                    mode: OpenMode::CreateTruncate,
                    ..
                }
            )
        })
        .expect("CreateTruncate op");
    let setlen_idx = trunc_idx + 1;
    let write_big_idx = trunc_idx + 2;
    let cut_dir = tmp.path().join("cut_p2");
    let spec = CutSpec {
        cut_index: write_big_idx,
        order: DiskOrder::OrderedWrites,
        tear: TearGranularity::Sector512,
        surviving_unflushed: vec![trunc_idx, setlen_idx, write_big_idx],
        tear_len: Some(512),
        seed: 5,
    };
    let _ = RecordingDisk::materialize_cut(&trace, root, &spec, &cut_dir).expect("materialize p2");
    assert_eq!(
        std::fs::read(cut_dir.join("data")).unwrap(),
        vec![0xABu8; 512]
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers empty trace, String/non-string panic payloads, follow-up errors, and Reopen #2 failures"
)]
fn run_power_cuts_edge_cases_and_panic_payloads() {
    let root = Path::new("lane");
    let disk = RecordingDisk::new(51);
    disk.create_dir_all(root).unwrap();
    disk.sync_dir(Path::new(".")).unwrap();
    let f = disk
        .open_file(&root.join("k"), OpenMode::CreateNew)
        .unwrap();
    f.write_all_at(0, b"v").unwrap();
    f.sync_data().unwrap();
    disk.sync_dir(root).unwrap();
    let trace = disk.trace();

    let cfg = PowerCutConfig {
        seed: 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 100,
        random_subsets: 0,
        second_cut: false,
    };
    let ok_open = |_: &Path, _: Arc<RecordingDisk>, _: &ExpectedState| OpenOutcome::Opened {
        store: Arc::new(Memory::new()),
        recovered_lsn: Lsn(0),
    };
    let ok_fu = |_: &dyn Store, e: &ExpectedState| Ok(e.clone());

    // Empty trace returns InvalidConfig.
    let empty_trace = RecordedTrace {
        ops: vec![],
        poison_events: vec![],
    };
    assert!(matches!(
        run_power_cuts(&empty_trace, root, &expected_empty(), cfg, &ok_open, &ok_fu),
        Err(RigError::InvalidConfig(_))
    ));

    // String panic payload.
    let n = 42usize;
    let rep_str = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        cfg,
        &|_, _, _| panic!("formatted panic {n}"),
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_str.panics, 1);
    assert_eq!(rep_str.first_failure.as_deref(), Some("formatted panic 42"));

    // Non-string panic payload.
    let rep_any = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        cfg,
        &|_, _, _| std::panic::panic_any(42_i32),
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_any.panics, 1);
    assert_eq!(rep_any.first_failure.as_deref(), Some("callback panicked"));

    // Cut 1 Opened with LSN out of range -> SilentLoss.
    let rep_lsn = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        cfg,
        &|_, _, _| OpenOutcome::Opened {
            store: Arc::new(Memory::new()),
            recovered_lsn: Lsn(9),
        },
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_lsn.silent_losses, 1);
    assert!(
        rep_lsn
            .first_failure
            .as_deref()
            .is_some_and(|m| m.contains("outside"))
    );

    // write_follow_up lowering must_have_lsn -> Err(InvalidConfig).
    let exp1 = ExpectedState {
        must_have_lsn: Lsn(1),
        max_seen_lsn: Lsn(1),
        rows_by_lsn: vec![(Lsn(1), vec![])],
    };
    let open1 = |_: &Path, _: Arc<RecordingDisk>, _: &ExpectedState| OpenOutcome::Opened {
        store: Arc::new(Memory::new()),
        recovered_lsn: Lsn(1),
    };
    assert!(matches!(
        run_power_cuts(&trace, root, &exp1, cfg, &open1, &|_, _| Ok(
            expected_empty()
        )),
        Err(RigError::InvalidConfig(_))
    ));

    // write_follow_up returning invalid ExpectedState -> Err(InvalidConfig).
    assert!(matches!(
        run_power_cuts(&trace, root, &expected_empty(), cfg, &ok_open, &|_, _| Ok(
            ExpectedState {
                must_have_lsn: Lsn(2),
                max_seen_lsn: Lsn(1),
                rows_by_lsn: vec![],
            }
        )),
        Err(RigError::InvalidConfig(_))
    ));

    // write_follow_up Err with second_cut: true triggers depth-2 recovery cuts.
    let calls_fu_err = AtomicU64::new(0);
    let rep_fu_d2 = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            second_cut: true,
            ..cfg
        },
        &|dir, d, _| {
            let _ = d.open_file(&dir.join("x"), OpenMode::OpenOrCreate);
            let _ = calls_fu_err.fetch_add(1, Ordering::Relaxed);
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: Lsn(0),
            }
        },
        &|_, _| Err(StoreError::Io("fu fail".to_owned())),
    )
    .unwrap();
    assert_eq!(rep_fu_d2.refused_healthy, 1);
    assert!(rep_fu_d2.states_tested > 2, "{rep_fu_d2:?}");

    // Reopen #2 panic, Refused, and LSN out of range.
    let r2_panic_calls = AtomicU64::new(0);
    let rep_r2_p = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        cfg,
        &|_, _, _| {
            assert_ne!(
                r2_panic_calls.fetch_add(1, Ordering::Relaxed),
                1,
                "reopen2 boom"
            );
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: Lsn(0),
            }
        },
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_r2_p.panics, 1);
    assert!(
        rep_r2_p
            .first_failure
            .as_deref()
            .is_some_and(|m| m.contains("reopen2 boom"))
    );

    let r2_ref_calls = AtomicU64::new(0);
    let rep_r2_r = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        cfg,
        &|_, _, _| {
            if r2_ref_calls.fetch_add(1, Ordering::Relaxed) == 1 {
                return OpenOutcome::Refused(StoreError::Io("r2 refused".to_owned()));
            }
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: Lsn(0),
            }
        },
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_r2_r.refused_healthy, 1);
    assert!(
        rep_r2_r
            .first_failure
            .as_deref()
            .is_some_and(|m| m.contains("reopen #2 refused"))
    );

    let r2_lsn_calls = AtomicU64::new(0);
    let rep_r2_l = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        cfg,
        &|_, _, _| {
            let lsn = if r2_lsn_calls.fetch_add(1, Ordering::Relaxed) == 1 {
                Lsn(5)
            } else {
                Lsn(0)
            };
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: lsn,
            }
        },
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_r2_l.silent_losses, 1);
    assert!(
        rep_r2_l
            .first_failure
            .as_deref()
            .is_some_and(|m| m.contains("reopen #2 LSN"))
    );

    // merge_report copies src.first_failure when dst.first_failure is None (failure inside second_cut).
    let d2_calls = AtomicU64::new(0);
    let rep_merge = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            second_cut: true,
            ..cfg
        },
        &|dir, d, _| {
            let idx = d2_calls.fetch_add(1, Ordering::Relaxed);
            if idx == 0 {
                let _ = d.create_dir_all(&dir.join("rec"));
                let _ = d.sync_dir(dir);
            }
            if idx == 2 {
                return OpenOutcome::Refused(StoreError::Io("sub failure".to_owned()));
            }
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: Lsn(0),
            }
        },
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_merge.refused_healthy, 1);
    assert!(
        rep_merge
            .first_failure
            .as_deref()
            .is_some_and(|m| m.contains("sub failure")),
        "{rep_merge:?}"
    );

    // second_cut with empty recovery trace hits the skip branch on sub_a.
    let rep_empty_rec = run_power_cuts(
        &trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            second_cut: true,
            ..cfg
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_empty_rec.clean, rep_empty_rec.states_tested);
}

#[derive(Clone, Copy)]
enum StoppedFault {
    WriteOk,
    WriteIo,
    FlushOk,
    FlushIo,
    SkipOk,
    SkipIo,
    TrimOk,
    TrimIo,
    ViewErr,
    LogErr,
    LogTrimmedRetryErr,
    LogOfErr,
    LogOfTrimmedRetryErr,
}

struct FakeStoppedStore(StoppedFault);

impl Store for FakeStoppedStore {
    fn write(&self, _group: &[Transaction], _save: Save) -> Result<(), StoreError> {
        match self.0 {
            StoppedFault::WriteOk => Ok(()),
            StoppedFault::WriteIo => Err(StoreError::Io("w io".to_owned())),
            _ => Err(StoreError::Stopped("stopped".to_owned())),
        }
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        match self.0 {
            StoppedFault::ViewErr => Err(StoreError::Io("view io".to_owned())),
            _ => Memory::new().view(),
        }
    }

    fn log(&self, _after: Lsn) -> Result<Log, StoreError> {
        match self.0 {
            StoppedFault::LogErr => Err(StoreError::Io("log io".to_owned())),
            StoppedFault::LogTrimmedRetryErr => Err(StoreError::Trimmed { oldest: Lsn(5) }),
            _ => Ok(Box::new(std::iter::empty())),
        }
    }

    fn log_of(&self, _tenant: u64, _after: Lsn) -> Result<Log, StoreError> {
        match self.0 {
            StoppedFault::LogOfErr => Err(StoreError::Io("log_of io".to_owned())),
            StoppedFault::LogOfTrimmedRetryErr => Err(StoreError::Trimmed { oldest: Lsn(5) }),
            _ => Ok(Box::new(std::iter::empty())),
        }
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        match self.0 {
            StoppedFault::FlushOk => Ok(Lsn(0)),
            StoppedFault::FlushIo => Err(StoreError::Io("f io".to_owned())),
            _ => Err(StoreError::Stopped("stopped".to_owned())),
        }
    }

    fn newest(&self) -> Lsn {
        Lsn(0)
    }

    fn flushed(&self) -> Lsn {
        Lsn(0)
    }

    fn next(&self) -> Lsn {
        Lsn(1)
    }

    fn skip_to(&self, _next: Lsn) -> Result<(), StoreError> {
        match self.0 {
            StoppedFault::SkipOk => Ok(()),
            StoppedFault::SkipIo => Err(StoreError::Io("s io".to_owned())),
            _ => Err(StoreError::Stopped("stopped".to_owned())),
        }
    }

    fn trim(&self, _before: Lsn) -> Result<Lsn, StoreError> {
        match self.0 {
            StoppedFault::TrimOk => Ok(Lsn(1)),
            StoppedFault::TrimIo => Err(StoreError::Io("t io".to_owned())),
            _ => Err(StoreError::Stopped("stopped".to_owned())),
        }
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers invalid cfg, all check_stopped_store violations, all 6 check_behavior mismatches, and power-cut outcomes inside sweeper"
)]
fn sweep_failed_flushes_edge_cases_and_violations() {
    let ok_open = |_: &Path, _: Arc<RecordingDisk>, _: &ExpectedState| OpenOutcome::Opened {
        store: Arc::new(Memory::new()),
        recovered_lsn: Lsn(0),
    };
    let ok_fu = |_: &dyn Store, e: &ExpectedState| Ok(e.clone());
    let cfg = PowerCutConfig {
        seed: 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 100,
        random_subsets: 0,
        second_cut: false,
    };

    // Invalid PowerCutConfig propagated.
    let bad_cfg = PowerCutConfig { stride: 0, ..cfg };
    assert!(matches!(
        sweep_failed_flushes(
            &[FaultKind::SyncDir],
            KernelWriteModel::DropUnwritten,
            bad_cfg,
            &|_| ExpectedFaultBehavior::IoOrDamaged,
            &|_| WorkloadOutcome {
                source_root: PathBuf::from("lane"),
                store: None,
                expected: expected_empty(),
                call_result: Ok(()),
            },
            &ok_open,
            &ok_fu,
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // All check_stopped_store violation paths.
    let cases = [
        (StoppedFault::WriteOk, true),
        (StoppedFault::WriteIo, false),
        (StoppedFault::FlushOk, true),
        (StoppedFault::FlushIo, false),
        (StoppedFault::SkipOk, true),
        (StoppedFault::SkipIo, false),
        (StoppedFault::TrimOk, true),
        (StoppedFault::TrimIo, false),
        (StoppedFault::ViewErr, false),
        (StoppedFault::LogErr, false),
        (StoppedFault::LogTrimmedRetryErr, false),
        (StoppedFault::LogOfErr, false),
        (StoppedFault::LogOfTrimmedRetryErr, false),
    ];
    for (fault, is_silent) in cases {
        let rep = sweep_failed_flushes(
            &[FaultKind::CreateDirAll],
            KernelWriteModel::DropUnwritten,
            cfg,
            &|_| ExpectedFaultBehavior::OkThenStopped,
            &|d| {
                let res = d.create_dir_all(Path::new("lane"));
                WorkloadOutcome {
                    source_root: PathBuf::from("lane"),
                    store: Some(Arc::new(FakeStoppedStore(fault))),
                    expected: expected_empty(),
                    call_result: if res.is_err() { Ok(()) } else { res },
                }
            },
            &ok_open,
            &ok_fu,
        )
        .unwrap();
        if is_silent {
            assert_eq!(rep.silent_losses, 1, "{rep:?}");
        } else {
            assert_eq!(rep.refused_healthy, 1, "{rep:?}");
        }
    }

    // All 6 check_behavior mismatch branches.
    let behavior_cases: Vec<(ExpectedFaultBehavior, Result<(), StoreError>, bool, bool)> = vec![
        (
            ExpectedFaultBehavior::MaybeSavedThenStopped,
            Ok(()),
            true,
            true,
        ),
        (
            ExpectedFaultBehavior::MaybeSavedThenStopped,
            Err(StoreError::Io("wrong".to_owned())),
            true,
            false,
        ),
        (
            ExpectedFaultBehavior::OkThenStopped,
            Err(StoreError::Io("wrong".to_owned())),
            true,
            false,
        ),
        (ExpectedFaultBehavior::StoppedDirectly, Ok(()), true, true),
        (
            ExpectedFaultBehavior::StoppedDirectly,
            Err(StoreError::Io("wrong".to_owned())),
            true,
            false,
        ),
        (
            ExpectedFaultBehavior::AsyncStop,
            Err(StoreError::Io("wrong".to_owned())),
            true,
            false,
        ),
        (ExpectedFaultBehavior::IoOrDamaged, Ok(()), false, true),
        (
            ExpectedFaultBehavior::IoOrDamaged,
            Err(StoreError::Stopped("wrong".to_owned())),
            false,
            false,
        ),
        (
            ExpectedFaultBehavior::CloseIoOrMaybeSaved,
            Ok(()),
            false,
            true,
        ),
        (
            ExpectedFaultBehavior::CloseIoOrMaybeSaved,
            Err(StoreError::Stopped("wrong".to_owned())),
            false,
            false,
        ),
    ];
    for (behavior, call_result, needs_store, is_silent) in behavior_cases {
        let rep = sweep_failed_flushes(
            &[FaultKind::CreateDirAll],
            KernelWriteModel::DropUnwritten,
            cfg,
            &|_| behavior,
            &|d| {
                let _ = d.create_dir_all(Path::new("lane"));
                WorkloadOutcome {
                    source_root: PathBuf::from("lane"),
                    store: needs_store.then(|| -> Arc<dyn Store> { Arc::new(Memory::new()) }),
                    expected: expected_empty(),
                    call_result: call_result.clone(),
                }
            },
            &ok_open,
            &ok_fu,
        )
        .unwrap();
        if is_silent {
            assert_eq!(rep.silent_losses, 1, "{behavior:?}: {rep:?}");
        } else {
            assert_eq!(rep.refused_healthy, 1, "{behavior:?}: {rep:?}");
        }
    }

    // Empty trace after fault (fault fires on first CreateDirAll before any op is pushed).
    let rep_empty = sweep_failed_flushes(
        &[FaultKind::CreateDirAll],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|_| ExpectedFaultBehavior::IoOrDamaged,
        &|d| {
            let res = d.create_dir_all(Path::new("lane"));
            WorkloadOutcome {
                source_root: PathBuf::from("lane"),
                store: None,
                expected: ExpectedState {
                    must_have_lsn: Lsn(1),
                    max_seen_lsn: Lsn(1),
                    rows_by_lsn: vec![(Lsn(1), vec![])],
                },
                call_result: res,
            }
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_empty.clean, 1);
    assert_eq!(rep_empty.power_cut_states_tested, 0);

    // Sweeper handles run_power_cuts returning panic, silent_loss, and refused_healthy.
    for mode in [0u8, 1, 2] {
        let rep = sweep_failed_flushes(
            &[FaultKind::SyncDir],
            KernelWriteModel::DropUnwritten,
            cfg,
            &|_| ExpectedFaultBehavior::IoOrDamaged,
            &|d| {
                let _ = d.create_dir_all(Path::new("lane"));
                let _ = d.sync_dir(Path::new("."));
                let _ = d.sync_dir(Path::new("lane"));
                WorkloadOutcome {
                    source_root: PathBuf::from("lane"),
                    store: None,
                    expected: expected_empty(),
                    call_result: Err(StoreError::Io("err".to_owned())),
                }
            },
            &|_, _, _| match mode {
                0 => panic!("pc panic"),
                1 => OpenOutcome::SilentLoss("pc loss".to_owned()),
                _ => OpenOutcome::Refused(StoreError::Io("pc ref".to_owned())),
            },
            &ok_fu,
        )
        .unwrap();
        match mode {
            0 => assert_eq!(rep.panics, 1, "{rep:?}"),
            1 => assert_eq!(rep.silent_losses, 1, "{rep:?}"),
            _ => assert_eq!(rep.refused_healthy, 1, "{rep:?}"),
        }
        assert!(rep.first_failure.is_some());
    }

    // Two failing sites in one sweep exercise record_first_site when first_failure is already Some.
    let rep_two = sweep_failed_flushes(
        &[FaultKind::CreateDirAll],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|_| ExpectedFaultBehavior::IoOrDamaged,
        &|d| {
            let _ = d.create_dir_all(Path::new("a"));
            let _ = d.create_dir_all(Path::new("b"));
            WorkloadOutcome {
                source_root: PathBuf::from("a"),
                store: None,
                expected: expected_empty(),
                call_result: Err(StoreError::Stopped("wrong".to_owned())),
            }
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(rep_two.refused_healthy, 2);
    assert_eq!(
        rep_two.first_failure_site,
        Some((FaultKind::CreateDirAll, 0))
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers RecordingDisk I/O error paths, path checks, and replay edge cases"
)]
fn recording_disk_error_and_edge_paths() {
    let disk = RecordingDisk::new(77);
    let root = Path::new("lane");
    assert_eq!(disk.exists(Path::new(".")), Ok(true));
    assert_eq!(disk.exists(Path::new("/")), Ok(true));
    assert!(matches!(
        disk.unflushed_ranges(Path::new("missing")),
        Err(RigError::InvalidConfig(_))
    ));

    // Setup lane/f and lane/sub.
    disk.create_dir_all(&root.join("sub")).unwrap();
    disk.sync_dir(Path::new(".")).unwrap();
    disk.sync_dir(root).unwrap();
    let f_path = root.join("f");
    let f = disk.open_file(&f_path, OpenMode::CreateNew).unwrap();
    f.write_all_at(0, b"ABCD").unwrap();
    f.sync_all().unwrap();
    disk.sync_dir(root).unwrap();

    // read_exact_at empty, overflow, and EOF.
    let mut empty = [];
    assert!(f.read_exact_at(0, &mut empty).is_ok());
    let mut buf = [0u8; 8];
    assert!(f.read_exact_at(u64::MAX - 2, &mut buf).is_err());
    assert!(f.read_exact_at(0, &mut buf).is_err());

    // Read-only write_all_at and set_len (including with fault armed).
    let ro = disk.open_file(&f_path, OpenMode::Read).unwrap();
    assert!(ro.write_all_at(0, b"x").is_err());
    assert!(ro.set_len(1).is_err());
    let ro_fw = disk
        .with_fault(FaultKind::SetLen, 0, KernelWriteModel::DropUnwritten)
        .open_file(&f_path, OpenMode::Read)
        .unwrap();
    assert!(ro_fw.set_len(2).is_err());

    // DropUnwritten fault on WriteAllAt and SetLen reverts dirty bytes.
    let fd_wr = disk.with_fault(FaultKind::WriteAllAt, 1, KernelWriteModel::DropUnwritten);
    let fw = fd_wr.open_file(&f_path, OpenMode::ReadWrite).unwrap();
    fw.write_all_at(0, b"ZZZZ").unwrap();
    assert!(fw.write_all_at(0, b"YYYY").is_err());
    let mut out = [0u8; 4];
    fw.read_exact_at(0, &mut out).unwrap();
    assert_eq!(&out, b"ABCD");

    let fd_sl = disk.with_fault(FaultKind::SetLen, 0, KernelWriteModel::DropUnwritten);
    let fs = fd_sl.open_file(&f_path, OpenMode::ReadWrite).unwrap();
    fs.write_all_at(0, b"QQQQ").unwrap();
    assert!(fs.set_len(1).is_err());
    fs.read_exact_at(0, &mut out).unwrap();
    assert_eq!(&out, b"ABCD");

    // SetLen extend and truncate.
    f.set_len(6).unwrap();
    assert_eq!(f.file_len().unwrap(), 6);
    f.set_len(4).unwrap();
    assert_eq!(f.file_len().unwrap(), 4);

    // open_file errors: missing parent, existing CreateNew, opening directory, path component is a file.
    assert!(
        disk.open_file(Path::new("nope/file"), OpenMode::CreateNew)
            .is_err()
    );
    assert!(disk.open_file(&f_path, OpenMode::CreateNew).is_err());
    assert!(disk.open_file(&root.join("sub"), OpenMode::Read).is_err());
    assert!(
        disk.open_file(&root.join("sub"), OpenMode::CreateTruncate)
            .is_err()
    );
    assert!(disk.create_dir_all(&f_path.join("child")).is_err());
    assert_eq!(disk.exists(&f_path.join("child")), Ok(false));

    // rename errors and cross-dir rename.
    assert!(disk.rename(&root.join("missing"), &root.join("x")).is_err());
    assert!(disk.rename(&f_path, Path::new("nope/x")).is_err());
    disk.rename(&f_path, &root.join("sub/moved")).unwrap();
    disk.rename(&root.join("sub/moved"), &f_path).unwrap();

    // read_dir missing, remove_file / remove_dir_all errors and faults.
    assert!(disk.read_dir(Path::new("missing")).is_err());
    assert!(disk.remove_file(Path::new("nope/file")).is_err());
    assert!(disk.remove_file(&root.join("sub")).is_err());
    assert!(disk.remove_dir_all(Path::new("nope/dir")).is_err());
    assert!(disk.remove_dir_all(&f_path).is_err());
    let fd_rf = disk.with_fault(FaultKind::RemoveFile, 0, KernelWriteModel::DropUnwritten);
    assert!(fd_rf.remove_file(&f_path).is_err());
    let fd_rf_k = disk.with_fault(
        FaultKind::RemoveFile,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    assert!(fd_rf_k.remove_file(&f_path).is_err());
    let fd_rd = disk.with_fault(FaultKind::RemoveDirAll, 0, KernelWriteModel::DropUnwritten);
    assert!(fd_rd.remove_dir_all(&root.join("sub")).is_err());
    let fd_rd_k = disk.with_fault(
        FaultKind::RemoveDirAll,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    assert!(fd_rd_k.remove_dir_all(&root.join("sub")).is_err());

    // sync_dir missing, file, and faults on missing dir.
    assert!(disk.sync_dir(Path::new("missing")).is_err());
    assert!(disk.sync_dir(&f_path).is_err());
    let fd_sd_k = disk.with_fault(
        FaultKind::SyncDir,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    assert!(fd_sd_k.sync_dir(Path::new("missing")).is_err());
    let fd_sd_d = disk.with_fault(FaultKind::SyncDir, 0, KernelWriteModel::DropUnwritten);
    assert!(fd_sd_d.sync_dir(Path::new("missing")).is_err());

    // materialize_to rejects a regular file target and ENOTDIR child path.
    let tmp = TempDir::new("errpaths");
    let file_target = tmp.path().join("regular");
    std::fs::write(&file_target, b"not-a-dir").unwrap();
    assert!(matches!(
        disk.materialize_to(&file_target, MaterializeState::SyncedOnly),
        Err(RigError::InvalidConfig(_))
    ));
    assert!(matches!(
        disk.materialize_to(&file_target.join("child"), MaterializeState::SyncedOnly),
        Err(RigError::Io(_))
    ));

    // Poison dirty with non-contiguous byte diff (byte 0 dirty, byte 1 same, byte 2 dirty).
    let base_p = RecordingDisk::new(88);
    base_p.create_dir_all(root).unwrap();
    base_p.sync_dir(Path::new(".")).unwrap();
    let fp = base_p
        .open_file(&root.join("p"), OpenMode::CreateNew)
        .unwrap();
    fp.write_all_at(0, b"AAA").unwrap();
    fp.sync_data().unwrap();
    base_p.sync_dir(root).unwrap();
    let fd_p = base_p.with_fault(
        FaultKind::SyncData,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let fpp = fd_p
        .open_file(&root.join("p"), OpenMode::ReadWrite)
        .unwrap();
    fpp.write_all_at(0, b"BAB").unwrap();
    assert!(fpp.sync_data().is_err());
    let p_trace = fd_p.trace();
    let cut_p = tmp.path().join("cut_p");
    let _ = RecordingDisk::materialize_cut(
        &p_trace,
        root,
        &CutSpec {
            cut_index: p_trace.ops.len() - 1,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        },
        &cut_p,
    )
    .expect("non-contiguous poison replay");
    assert_eq!(std::fs::read(cut_p.join("p")).unwrap(), b"AAA");

    // replay_phase1 error paths and RemoveFile/RemoveDirAll replay (existing + missing).
    let rm_disk = RecordingDisk::new(89);
    rm_disk.create_dir_all(&root.join("d")).unwrap();
    let rf = rm_disk
        .open_file(&root.join("gone"), OpenMode::CreateNew)
        .unwrap();
    drop(rf);
    rm_disk.remove_file(&root.join("gone")).unwrap();
    rm_disk.remove_dir_all(&root.join("d")).unwrap();
    rm_disk.sync_dir(Path::new(".")).unwrap();
    rm_disk.sync_dir(root).unwrap();
    let mut rm_trace = rm_disk.trace();
    rm_trace.ops.push(DiskOp::RemoveFile {
        path: root.join("never"),
    });
    let cut_rm = tmp.path().join("cut_rm");
    let _ = RecordingDisk::materialize_cut(
        &rm_trace,
        root,
        &CutSpec {
            cut_index: rm_trace.ops.len() - 1,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        },
        &cut_rm,
    )
    .expect("remove replay");

    let bad_open_trace = RecordedTrace {
        ops: vec![DiskOp::OpenFile {
            path: root.join("nope/f"),
            mode: OpenMode::CreateNew,
            handle: 1,
            inode: 1,
        }],
        poison_events: vec![],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &bad_open_trace,
            root,
            &CutSpec {
                cut_index: 0,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("bad_open"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    let bad_ren_trace = RecordedTrace {
        ops: vec![DiskOp::Rename {
            from: root.join("nope"),
            to: root.join("dst"),
        }],
        poison_events: vec![],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &bad_ren_trace,
            root,
            &CutSpec {
                cut_index: 0,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("bad_ren"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    let bad_poison_inode = RecordedTrace {
        ops: vec![DiskOp::CreateDirAll {
            path: root.to_path_buf(),
        }],
        poison_events: vec![(
            1,
            PoisonMark::FileRange {
                inode: 99,
                from_offset: 0,
                len: 4,
                poisons_len: false,
            },
        )],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &bad_poison_inode,
            root,
            &CutSpec {
                cut_index: 0,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("bad_poison"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    let dir_is_file_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("f"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::CreateDirAll {
                path: root.join("f/sub"),
            },
        ],
        poison_events: vec![],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &dir_is_file_trace,
            root,
            &CutSpec {
                cut_index: 2,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("dir_is_file"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    let write_ovf_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("f"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("f"),
                offset: u64::MAX - 2,
                bytes: vec![1; 8],
            },
        ],
        poison_events: vec![],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &write_ovf_trace,
            root,
            &CutSpec {
                cut_index: 2,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("write_ovf"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    let noop_replay_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("f"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 99,
                path: root.join("f"),
            },
            DiskOp::SyncDir {
                path: root.join("missing"),
            },
        ],
        poison_events: vec![
            (
                2,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: 0,
                    len: 0,
                    poisons_len: false,
                },
            ),
            (
                2,
                PoisonMark::DirDirty {
                    path: root.join("missing"),
                },
            ),
        ],
    };
    let _ = RecordingDisk::materialize_cut(
        &noop_replay_trace,
        root,
        &CutSpec {
            cut_index: 3,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        },
        &tmp.path().join("noop_replay"),
    )
    .expect("noop replay");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers final 18 error and permission-failure regions across cuts.rs and record.rs"
)]
fn remaining_error_and_edge_regions() {
    use std::os::unix::fs::PermissionsExt;

    struct RestorePerms(PathBuf);
    impl Drop for RestorePerms {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    let root = Path::new("lane");
    let ok_open = |_: &Path, _: Arc<RecordingDisk>, e: &ExpectedState| OpenOutcome::Opened {
        store: Arc::new(Memory::new()),
        recovered_lsn: e.must_have_lsn,
    };
    let ok_fu = |_: &dyn Store, e: &ExpectedState| Ok(e.clone());
    let strict_cfg = PowerCutConfig {
        seed: 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 100,
        random_subsets: 0,
        second_cut: false,
    };
    let ordered_cfg = PowerCutConfig {
        order: DiskOrder::OrderedWrites,
        ..strict_cfg
    };

    let unmapped_trace = RecordedTrace {
        ops: vec![DiskOp::CreateDirAll {
            path: PathBuf::from("elsewhere"),
        }],
        poison_events: vec![],
    };

    // 1. cuts.rs L276, L355: invalid source_root under OrderedWrites.
    assert!(matches!(
        run_power_cuts(
            &unmapped_trace,
            Path::new("/"),
            &expected_empty(),
            ordered_cfg,
            &ok_open,
            &ok_fu,
        ),
        Err(RigError::InvalidConfig(_))
    ));
    // 2. cuts.rs L277: unmapped op path under OrderedWrites.
    assert!(matches!(
        run_power_cuts(
            &unmapped_trace,
            root,
            &expected_empty(),
            ordered_cfg,
            &ok_open,
            &ok_fu,
        ),
        Err(RigError::InvalidConfig(_))
    ));
    // 3. cuts.rs L368: unmapped op path under StrictFlushedOnly.
    assert!(matches!(
        run_power_cuts(
            &unmapped_trace,
            root,
            &expected_empty(),
            strict_cfg,
            &ok_open,
            &ok_fu,
        ),
        Err(RigError::InvalidConfig(_))
    ));
    // 4. cuts.rs L877: sweep_failed_flushes propagates RigError from run_power_cuts.
    assert!(matches!(
        sweep_failed_flushes(
            &[FaultKind::SyncDir],
            KernelWriteModel::DropUnwritten,
            strict_cfg,
            &|_| ExpectedFaultBehavior::IoOrDamaged,
            &|d| {
                let _ = d.create_dir_all(root);
                let _ = d.sync_dir(Path::new("."));
                let res = d.sync_dir(root);
                WorkloadOutcome {
                    source_root: root.to_path_buf(),
                    store: None,
                    expected: ExpectedState {
                        must_have_lsn: Lsn(1),
                        max_seen_lsn: Lsn(1),
                        rows_by_lsn: vec![(Lsn(1), vec![])],
                    },
                    call_result: res,
                }
            },
            &ok_open,
            &|_, _| Ok(expected_empty()),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // 5. record.rs L677: resolve_entry on "/" and "." returns None (file_name() is None).
    let disk = RecordingDisk::new(123);
    assert!(disk.open_file(Path::new("/"), OpenMode::Read).is_err());
    assert!(disk.remove_file(Path::new(".")).is_err());

    // 6. record.rs L1088: PoisonMark::DirDirty outside source_root.
    let tmp = TempDir::new("rem_err");
    let bad_dir_poison = RecordedTrace {
        ops: vec![DiskOp::CreateDirAll {
            path: root.to_path_buf(),
        }],
        poison_events: vec![(
            1,
            PoisonMark::DirDirty {
                path: PathBuf::from("elsewhere"),
            },
        )],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &bad_dir_poison,
            root,
            &CutSpec {
                cut_index: 0,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("bad_dir_poison"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // 7. record.rs L1604: tear_len with surviving SetLen and no WriteAllAt.
    let sl_disk = RecordingDisk::new(124);
    sl_disk.create_dir_all(root).unwrap();
    sl_disk.sync_dir(Path::new(".")).unwrap();
    let slf = sl_disk
        .open_file(&root.join("s"), OpenMode::CreateNew)
        .unwrap();
    slf.sync_data().unwrap();
    sl_disk.sync_dir(root).unwrap();
    slf.set_len(16).unwrap();
    let sl_trace = sl_disk.trace();
    let setlen_idx = sl_trace.ops.len() - 1;
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &sl_trace,
            root,
            &CutSpec {
                cut_index: setlen_idx,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::Sector512,
                surviving_unflushed: vec![setlen_idx],
                tear_len: Some(1),
                seed: 1,
            },
            &tmp.path().join("tear_setlen"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // 8. record.rs L2022: write_all_at offset overflow on an unfaulted writable handle.
    assert!(slf.write_all_at(u64::MAX - 10, &[1u8; 32]).is_err());

    // 9. record.rs L2056: SetLen fault under KeepUnwrittenReadable leaves length unchanged.
    let fd_sl_k = sl_disk.with_fault(
        FaultKind::SetLen,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let slf_k = fd_sl_k
        .open_file(&root.join("s"), OpenMode::ReadWrite)
        .unwrap();
    assert!(slf_k.set_len(32).is_err());
    assert_eq!(slf_k.file_len().unwrap(), 16);

    // 10. Real OS RigError::Io paths (L768, L774, L781, L852).
    let ro_parent = tmp.path().join("ro_parent");
    std::fs::create_dir_all(&ro_parent).unwrap();
    let _guard_parent = RestorePerms(ro_parent.clone());
    std::fs::set_permissions(&ro_parent, std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(matches!(
        sl_disk.materialize_to(&ro_parent.join("new"), MaterializeState::SyncedOnly),
        Err(RigError::Io(_))
    ));
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &sl_trace,
            root,
            &CutSpec {
                cut_index: setlen_idx,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &ro_parent.join("cut"),
        ),
        Err(RigError::Io(_))
    ));

    let ro_empty = tmp.path().join("ro_empty");
    std::fs::create_dir_all(&ro_empty).unwrap();
    let _guard_empty = RestorePerms(ro_empty.clone());
    std::fs::set_permissions(&ro_empty, std::fs::Permissions::from_mode(0o555)).unwrap();
    let top_disk = RecordingDisk::new(125);
    let tf = top_disk
        .open_file(Path::new("top"), OpenMode::CreateNew)
        .unwrap();
    tf.write_all_at(0, b"hi").unwrap();
    assert!(matches!(
        top_disk.materialize_to(&ro_empty, MaterializeState::IncludeUnsynced),
        Err(RigError::Io(_))
    ));

    let abs_disk = RecordingDisk::new(127);
    let af = abs_disk
        .open_file(Path::new("/abs_top"), OpenMode::CreateNew)
        .unwrap();
    af.write_all_at(0, b"hi").unwrap();
    assert!(matches!(
        abs_disk.materialize_to(&ro_empty, MaterializeState::IncludeUnsynced),
        Err(RigError::Io(_))
    ));

    let nul_disk = RecordingDisk::new(126);
    nul_disk.create_dir_all(root).unwrap();
    let nf = nul_disk
        .open_file(&root.join("a\0b"), OpenMode::CreateNew)
        .unwrap();
    nf.write_all_at(0, b"x").unwrap();
    assert!(matches!(
        nul_disk.materialize_to(&tmp.path().join("nul"), MaterializeState::IncludeUnsynced),
        Err(RigError::Io(_))
    ));

    let unreadable = tmp.path().join("unreadable");
    std::fs::create_dir_all(&unreadable).unwrap();
    let _guard_unreadable = RestorePerms(unreadable.clone());
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert!(matches!(
        sl_disk.materialize_to(&unreadable, MaterializeState::SyncedOnly),
        Err(RigError::Io(_))
    ));
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &sl_trace,
            root,
            &CutSpec {
                cut_index: setlen_idx,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &unreadable,
        ),
        Err(RigError::Io(_))
    ));
}

// ---------------------------------------------------------------------------
// 12. Round 1 review regressions (F1-F7) and final replay edge lines
// ---------------------------------------------------------------------------

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "tests F1 healthy Lane and broken unsynced-tx1 store back to back"
)]
fn regression_f1_sweep_starts_at_fault_index() {
    let opts = lane_opts(Duration::from_secs(3600));
    let tx1 = put_tx(1, b"a", b"one");
    let tx2 = put_tx(2, b"b", b"two");
    let rows0: Vec<(Table, Vec<u8>, Value)> = vec![];
    let rows1 = vec![(Table::Row, b"a".to_vec(), val(1, b"one"))];
    let rows2 = vec![
        (Table::Row, b"a".to_vec(), val(1, b"one")),
        (Table::Row, b"b".to_vec(), val(2, b"two")),
    ];
    let cfg = PowerCutConfig {
        seed: 31,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 1,
        random_subsets: 0,
        second_cut: false,
    };

    // Healthy Lane: tx1 commits with Save::Disk, then tx2 fails SyncData.
    let rep_ok = sweep_failed_flushes(
        &[FaultKind::SyncData],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|_| ExpectedFaultBehavior::MaybeSavedThenStopped,
        &|d| {
            let root = PathBuf::from("lane");
            let lane = Lane::create(&root, opts, as_dyn_disk(&d), simple_reader()).expect("create");
            if let Err(e) = lane.write(std::slice::from_ref(&tx1), Save::Disk) {
                return WorkloadOutcome {
                    source_root: root,
                    store: Some(lane),
                    expected: ExpectedState {
                        must_have_lsn: Lsn(0),
                        max_seen_lsn: Lsn(1),
                        rows_by_lsn: vec![(Lsn(0), rows0.clone()), (Lsn(1), rows1.clone())],
                    },
                    call_result: Err(e),
                };
            }
            let res = lane.write(std::slice::from_ref(&tx2), Save::Disk);
            WorkloadOutcome {
                source_root: root,
                store: Some(lane),
                expected: ExpectedState {
                    must_have_lsn: Lsn(1),
                    max_seen_lsn: Lsn(2),
                    rows_by_lsn: vec![(Lsn(1), rows1.clone()), (Lsn(2), rows2.clone())],
                },
                call_result: res,
            }
        },
        &|dir, d, e| {
            if !d.exists(dir).unwrap_or(false) {
                return OpenOutcome::Refused(StoreError::Io("missing".to_owned()));
            }
            match Lane::open(dir, opts, as_dyn_disk(&d), simple_reader()) {
                Ok(l) => check_store_matches_expected(l, e),
                Err(err) => OpenOutcome::Refused(err),
            }
        },
        &|store, cur| {
            let next = store.next();
            store.write(&[put_tx(next.0, b"fu", b"v")], Save::Disk)?;
            let mut rows = cur
                .rows_by_lsn
                .iter()
                .find(|(l, _)| *l == cur.max_seen_lsn)
                .map_or_default(|(_, r)| r.clone());
            rows.push((Table::Row, b"fu".to_vec(), val(next.0, b"v")));
            rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
            let mut rows_by_lsn = cur.rows_by_lsn.clone();
            rows_by_lsn.push((next, rows));
            Ok(ExpectedState {
                must_have_lsn: next,
                max_seen_lsn: next,
                rows_by_lsn,
            })
        },
    )
    .expect("healthy F1 sweep");
    assert!(rep_ok.runs_tested >= 2, "{rep_ok:?}");
    assert_eq!(rep_ok.clean, rep_ok.runs_tested, "{rep_ok:?}");
    assert_eq!(rep_ok.refused_healthy, 0, "{rep_ok:?}");
    assert_eq!(rep_ok.silent_losses, 0, "{rep_ok:?}");

    // Broken store omitting sync_data on tx1 (Save::Disk), then failing SyncData on flush.
    let broken_opts = MiniOpts {
        sync_data_on_disk: false,
        ..MiniOpts::default()
    };
    let in_create = Arc::new(Mutex::new(true));
    let ic_cls = Arc::clone(&in_create);
    let ic_wl = Arc::clone(&in_create);
    let rep_bad = sweep_failed_flushes(
        &[FaultKind::SyncData],
        KernelWriteModel::DropUnwritten,
        cfg,
        &|_| {
            if *ic_cls.lock().unwrap() {
                ExpectedFaultBehavior::IoOrDamaged
            } else {
                ExpectedFaultBehavior::MaybeSavedThenStopped
            }
        },
        &|d| {
            let root = PathBuf::from("lane");
            *ic_wl.lock().unwrap() = true;
            let s = match MiniStore::create(Arc::clone(&d), &root, broken_opts) {
                Ok(s) => s,
                Err(e) => {
                    return WorkloadOutcome {
                        source_root: root,
                        store: None,
                        expected: expected_empty(),
                        call_result: Err(e),
                    };
                }
            };
            *ic_wl.lock().unwrap() = false;
            s.write(&[put_tx(1, b"k", &1u64.to_le_bytes())], Save::Disk)
                .expect("unsynced tx1");
            let res = s.flush().map(|_| ());
            WorkloadOutcome {
                source_root: root,
                store: Some(s),
                expected: mini_expected(2, 1),
                call_result: res,
            }
        },
        &|dir, d, e| open_mini_and_check(dir, d, e, broken_opts),
        &mini_follow_up,
    )
    .expect("broken F1 sweep");
    assert!(rep_bad.silent_losses > 0, "{rep_bad:?}");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers F2, F3, F4, F6, F7, and replay edge lines together"
)]
fn regression_f2_f3_f4_f6_f7_and_replay_edges() {
    let root = Path::new("lane");
    let tmp = TempDir::new("f_regs");

    // F2: OpenFile on existing file with mismatched inode, plus PoisonMarks referencing it.
    for poison in [
        PoisonMark::FileDirty { inode: 99 },
        PoisonMark::FileRange {
            inode: 99,
            from_offset: 0,
            len: 4,
            poisons_len: false,
        },
    ] {
        let trace = RecordedTrace {
            ops: vec![
                DiskOp::CreateDirAll {
                    path: root.to_path_buf(),
                },
                DiskOp::OpenFile {
                    path: root.join("f"),
                    mode: OpenMode::CreateNew,
                    handle: 1,
                    inode: 1,
                },
                DiskOp::OpenFile {
                    path: root.join("f"),
                    mode: OpenMode::ReadWrite,
                    handle: 2,
                    inode: 99,
                },
            ],
            poison_events: vec![(3, poison)],
        };
        assert!(matches!(
            RecordingDisk::materialize_cut(
                &trace,
                root,
                &CutSpec {
                    cut_index: 2,
                    order: DiskOrder::StrictFlushedOnly,
                    tear: TearGranularity::WholeOp,
                    surviving_unflushed: vec![],
                    tear_len: None,
                    seed: 1,
                },
                &tmp.path().join("f2"),
            ),
            Err(RigError::InvalidConfig(_))
        ));
    }

    // F3: depth-2 error propagation on L481, L556, and L580.
    let base = RecordingDisk::new(201);
    base.create_dir_all(root).unwrap();
    base.sync_dir(Path::new(".")).unwrap();
    let bf = base
        .open_file(&root.join("k"), OpenMode::CreateNew)
        .unwrap();
    bf.write_all_at(0, b"v").unwrap();
    bf.sync_data().unwrap();
    base.sync_dir(root).unwrap();
    let base_trace = base.trace();
    let d2_cfg = PowerCutConfig {
        seed: 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 100,
        random_subsets: 0,
        second_cut: true,
    };
    let ok_fu = |_: &dyn Store, e: &ExpectedState| Ok(e.clone());

    // L481: write_follow_up returns Err, open_and_check created unmapped path on cut_disk.
    assert!(matches!(
        run_power_cuts(
            &base_trace,
            root,
            &expected_empty(),
            d2_cfg,
            &|_, d, _| {
                let _ = d.create_dir_all(Path::new("outside_unmapped"));
                OpenOutcome::Opened {
                    store: Arc::new(Memory::new()),
                    recovered_lsn: Lsn(0),
                }
            },
            &|_, _| Err(StoreError::Io("fu err".to_owned())),
        ),
        Err(RigError::InvalidConfig(_))
    ));
    // L556: write_follow_up returns Ok, open_and_check created unmapped path on cut_disk.
    assert!(matches!(
        run_power_cuts(
            &base_trace,
            root,
            &expected_empty(),
            d2_cfg,
            &|_, d, _| {
                let _ = d.create_dir_all(Path::new("outside_unmapped"));
                OpenOutcome::Opened {
                    store: Arc::new(Memory::new()),
                    recovered_lsn: Lsn(0),
                }
            },
            &ok_fu,
        ),
        Err(RigError::InvalidConfig(_))
    ));
    // L580: follow_up mutates cut_disk with an unmapped path.
    let captured: Mutex<Option<Arc<RecordingDisk>>> = Mutex::new(None);
    assert!(matches!(
        run_power_cuts(
            &base_trace,
            root,
            &expected_empty(),
            d2_cfg,
            &|_, d, _| {
                *captured.lock().unwrap() = Some(d);
                OpenOutcome::Opened {
                    store: Arc::new(Memory::new()),
                    recovered_lsn: Lsn(0),
                }
            },
            &|_, e| {
                let d = captured.lock().unwrap().take().expect("captured disk");
                let _ = d.create_dir_all(Path::new("outside_fu"));
                Ok(e.clone())
            },
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // F4: empty write past EOF leaves length unchanged on RecordingDisk and materialize_cut.
    let f4_disk = RecordingDisk::new(202);
    f4_disk.create_dir_all(root).unwrap();
    f4_disk.sync_dir(Path::new(".")).unwrap();
    let f4f = f4_disk
        .open_file(&root.join("d"), OpenMode::CreateNew)
        .unwrap();
    f4f.write_all_at(0, b"ABCD").unwrap();
    f4f.sync_data().unwrap();
    f4_disk.sync_dir(root).unwrap();
    f4f.write_all_at(100, &[]).unwrap();
    assert_eq!(f4f.file_len().unwrap(), 4);
    f4f.write_all_at(100, b"XYZ").unwrap();
    let f4_trace = f4_disk.trace();
    let f4_wr_idx = f4_trace.ops.len() - 1;
    let f4_cut = tmp.path().join("f4_cut");
    let _ = RecordingDisk::materialize_cut(
        &f4_trace,
        root,
        &CutSpec {
            cut_index: f4_wr_idx,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::Sector512,
            surviving_unflushed: vec![f4_wr_idx - 1, f4_wr_idx],
            tear_len: Some(0),
            seed: 1,
        },
        &f4_cut,
    )
    .expect("f4 cut");
    assert_eq!(std::fs::read(f4_cut.join("d")).unwrap(), b"ABCD");

    // F6: relative and absolute roots colliding on top-level name.
    let f6_disk = RecordingDisk::new(203);
    let rf = f6_disk
        .open_file(Path::new("foo"), OpenMode::CreateNew)
        .unwrap();
    rf.write_all_at(0, b"REL").unwrap();
    let af = f6_disk
        .open_file(Path::new("/foo"), OpenMode::CreateNew)
        .unwrap();
    af.write_all_at(0, b"ABS").unwrap();
    assert!(matches!(
        f6_disk.materialize_to(&tmp.path().join("f6"), MaterializeState::IncludeUnsynced),
        Err(RigError::InvalidConfig(_))
    ));

    // F7: OpenFile targeting an existing directory in replay_phase1.
    let f7_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.join("sub"),
            },
            DiskOp::OpenFile {
                path: root.join("sub"),
                mode: OpenMode::ReadWrite,
                handle: 1,
                inode: 1,
            },
        ],
        poison_events: vec![],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &f7_trace,
            root,
            &CutSpec {
                cut_index: 1,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("f7"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // Replay edge lines: CreateTruncate on 0-byte file, empty WriteAllAt, no-op SetLen.
    let edge_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("e"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::OpenFile {
                path: root.join("e"),
                mode: OpenMode::CreateTruncate,
                handle: 2,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 2,
                inode: 1,
                path: root.join("e"),
                offset: 0,
                bytes: vec![],
            },
            DiskOp::SetLen {
                handle: 2,
                inode: 1,
                path: root.join("e"),
                len: 0,
            },
        ],
        poison_events: vec![],
    };
    let _ = RecordingDisk::materialize_cut(
        &edge_trace,
        root,
        &CutSpec {
            cut_index: 4,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        },
        &tmp.path().join("edge_replay"),
    )
    .expect("edge replay");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers exact F5 repro plus range merging, poisons_len, and tear clipping"
)]
fn regression_f5_range_level_poison_tracking() {
    let root = Path::new("lane");
    let tmp = TempDir::new("f5");

    // Exact F5 repro: synced=[0;1024], op 6 writes [1;1024], op 7 writes [2;512] + poison [0..512),
    // op 8 writes [3;512] at 512, op 9 syncs. Cut with surviving_unflushed=[6] keeps byte[512]==3.
    let trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("d"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("d"),
                offset: 0,
                bytes: vec![0u8; 1024],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("d"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("d"),
                offset: 0,
                bytes: vec![1u8; 1024],
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("d"),
                offset: 0,
                bytes: vec![2u8; 512],
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("d"),
                offset: 512,
                bytes: vec![3u8; 512],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("d"),
            },
        ],
        poison_events: vec![(
            8,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 0,
                len: 512,
                poisons_len: false,
            },
        )],
    };
    let cut1 = tmp.path().join("f5_exact");
    let _ = RecordingDisk::materialize_cut(
        &trace,
        root,
        &CutSpec {
            cut_index: 9,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![6],
            tear_len: None,
            seed: 1,
        },
        &cut1,
    )
    .expect("f5 exact cut");
    let bytes = std::fs::read(cut1.join("d")).unwrap();
    assert_eq!(bytes[0], 1);
    assert_eq!(bytes[512], 3);

    // Overlapping/adjacent + separate poisoned ranges (L1007, 1014, 1016) +
    // poisons_len with empty intersection (L1486) + tear before unpromoted range (L1895).
    let merge_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("m"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("m"),
                offset: 0,
                bytes: vec![0u8; 1024],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("m"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("m"),
                offset: 0,
                bytes: vec![9u8; 1024],
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("m"),
                offset: 1024,
                bytes: vec![4u8; 16],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("m"),
            },
        ],
        poison_events: vec![
            (
                7,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: 512,
                    len: 200,
                    poisons_len: false,
                },
            ),
            (
                7,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: 600,
                    len: 200,
                    poisons_len: false,
                },
            ),
            (
                7,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: 900,
                    len: 50,
                    poisons_len: false,
                },
            ),
            (
                8,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: 0,
                    len: 0,
                    poisons_len: true,
                },
            ),
        ],
    };
    let cut2 = tmp.path().join("f5_merge_tear");
    let _ = RecordingDisk::materialize_cut(
        &merge_trace,
        root,
        &CutSpec {
            cut_index: 8,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::Sector512,
            surviving_unflushed: vec![6],
            tear_len: Some(256),
            seed: 1,
        },
        &cut2,
    )
    .expect("f5 merge/tear cut");
    // Unpromoted ranges [512, 800) and [900, 950) lie past tear_len=256, so bytes stay promoted.
    let mbytes = std::fs::read(cut2.join("m")).unwrap();
    assert_eq!(mbytes.len(), 1024);
    assert_eq!(mbytes[0], 9);
    assert_eq!(mbytes[512], 0);

    // F5-R2 exact repro: frozen tail [1024, u64::MAX) stays unpromoted alongside [600, 1112).
    let f5r2_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("f5r2"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("f5r2"),
                offset: 0,
                bytes: vec![0u8; 1024],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("f5r2"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("f5r2"),
                offset: 0,
                bytes: vec![1u8; 1200],
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("f5r2"),
                offset: 600,
                bytes: vec![2u8; 512],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("f5r2"),
            },
        ],
        poison_events: vec![(
            8,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 600,
                len: 512,
                poisons_len: true,
            },
        )],
    };
    let cut3 = tmp.path().join("f5r2_exact");
    let _ = RecordingDisk::materialize_cut(
        &f5r2_trace,
        root,
        &CutSpec {
            cut_index: 8,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![6],
            tear_len: None,
            seed: 1,
        },
        &cut3,
    )
    .expect("f5r2 cut");
    let r2_bytes = std::fs::read(cut3.join("f5r2")).unwrap();
    assert_eq!(r2_bytes.len(), 1200);
    assert_eq!(r2_bytes[0], 1);
    assert_eq!(r2_bytes[599], 1);
    assert_eq!(r2_bytes[1199], 1);

    // Shrinking SetLen below frozen synced length keeps SetLen pending with empty range intersection.
    let shrink_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("sh"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("sh"),
                offset: 0,
                bytes: vec![7u8; 100],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("sh"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::SetLen {
                handle: 1,
                inode: 1,
                path: root.join("sh"),
                len: 50,
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("sh"),
            },
        ],
        poison_events: vec![(
            7,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 0,
                len: 0,
                poisons_len: true,
            },
        )],
    };
    let cut4 = tmp.path().join("f5r2_shrink");
    let _ = RecordingDisk::materialize_cut(
        &shrink_trace,
        root,
        &CutSpec {
            cut_index: 7,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![6],
            tear_len: None,
            seed: 1,
        },
        &cut4,
    )
    .expect("f5r2 shrink cut");
    assert_eq!(std::fs::read(cut4.join("sh")).unwrap().len(), 50);
}

// ---------------------------------------------------------------------------
// 13. Non-equivalent mutant killers for rig/{cuts,record}.rs
// ---------------------------------------------------------------------------

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "kills all non-equivalent surviving mutants in rig/cuts.rs"
)]
fn mutant_killers_cuts() {
    let root = Path::new("lane");
    let base = RecordingDisk::new(301);
    base.create_dir_all(root).unwrap();
    base.sync_dir(Path::new(".")).unwrap();
    let bf = base
        .open_file(&root.join("d"), OpenMode::CreateNew)
        .unwrap();
    bf.write_all_at(0, b"seed").unwrap();
    bf.sync_data().unwrap();
    base.sync_dir(root).unwrap();
    let base_trace = base.trace();

    let strict_cfg = PowerCutConfig {
        seed: 1,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 100,
        random_subsets: 0,
        second_cut: false,
    };
    let ok_open = |_: &Path, _: Arc<RecordingDisk>, e: &ExpectedState| OpenOutcome::Opened {
        store: Arc::new(Memory::new()),
        recovered_lsn: e.must_have_lsn,
    };
    let ok_fu = |_: &dyn Store, e: &ExpectedState| Ok(e.clone());

    // 1. cuts.rs:169 (ScratchDir::drop removes temp cut dir).
    let seen_cut_dirs: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let _ = run_power_cuts(
        &base_trace,
        root,
        &expected_empty(),
        strict_cfg,
        &|dir, _, e| {
            seen_cut_dirs.lock().unwrap().push(dir.to_path_buf());
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: e.must_have_lsn,
            }
        },
        &ok_fu,
    )
    .unwrap();
    let first_dir = seen_cut_dirs.lock().unwrap()[0].clone();
    assert!(
        !first_dir.exists(),
        "ScratchDir::drop must remove {first_dir:?}"
    );

    // 2. cuts.rs:214 (random_subsets == 30 is accepted).
    let short_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
        ],
        poison_events: vec![],
    };
    assert!(
        run_power_cuts(
            &short_trace,
            root,
            &expected_empty(),
            PowerCutConfig {
                stride: 1,
                random_subsets: 30,
                ..strict_cfg
            },
            &ok_open,
            &ok_fu,
        )
        .is_ok()
    );

    // 4. cuts.rs:251 (stride=1 over 3-op trace tests all 3 cuts).
    let r_stride = run_power_cuts(
        &short_trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            stride: 1,
            ..strict_cfg
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(r_stride.states_tested, 3);

    // 3. cuts.rs:231, 233 (merge_report adds silent_losses and panics when dst >= 1 and src >= 1).
    let sl_idx = AtomicU64::new(0);
    let r_sl = run_power_cuts(
        &base_trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            second_cut: true,
            ..strict_cfg
        },
        &|dir, d, _| {
            let i = sl_idx.fetch_add(1, Ordering::Relaxed);
            if i == 0 {
                let _ = d.create_dir_all(&dir.join("r"));
                return OpenOutcome::Opened {
                    store: Arc::new(Memory::new()),
                    recovered_lsn: Lsn(0),
                };
            }
            OpenOutcome::SilentLoss("loss".to_owned())
        },
        &ok_fu,
    )
    .unwrap();
    assert_eq!(r_sl.silent_losses, 2, "{r_sl:?}");

    let p_idx = AtomicU64::new(0);
    let r_p = run_power_cuts(
        &base_trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            second_cut: true,
            ..strict_cfg
        },
        &|dir, d, _| {
            let i = p_idx.fetch_add(1, Ordering::Relaxed);
            if i == 0 {
                let _ = d.create_dir_all(&dir.join("r"));
                return OpenOutcome::Opened {
                    store: Arc::new(Memory::new()),
                    recovered_lsn: Lsn(0),
                };
            }
            panic!("boom {i}");
        },
        &ok_fu,
    )
    .unwrap();
    assert_eq!(r_p.panics, 2, "{r_p:?}");

    // 5. cuts.rs:281, 285, 294 (OrderedWrites and DirEntriesImmediate candidate generation).
    let mut two_wr_trace = base_trace.clone();
    two_wr_trace.ops.push(DiskOp::WriteAllAt {
        handle: 1,
        inode: 1,
        path: root.join("d"),
        offset: 0,
        bytes: vec![1u8; 4],
    });
    two_wr_trace.ops.push(DiskOp::WriteAllAt {
        handle: 1,
        inode: 1,
        path: root.join("d"),
        offset: 4,
        bytes: vec![2u8; 4],
    });
    let r_ow0 = run_power_cuts(
        &two_wr_trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            order: DiskOrder::OrderedWrites,
            stride: 100,
            random_subsets: 0,
            ..strict_cfg
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(r_ow0.states_tested, 3, "{r_ow0:?}");

    let r_ow8 = run_power_cuts(
        &two_wr_trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            order: DiskOrder::OrderedWrites,
            stride: 100,
            random_subsets: 8,
            ..strict_cfg
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(r_ow8.states_tested, 4, "{r_ow8:?}");

    let mut three_wr_trace = two_wr_trace.clone();
    three_wr_trace.ops.push(DiskOp::WriteAllAt {
        handle: 1,
        inode: 1,
        path: root.join("d"),
        offset: 8,
        bytes: vec![3u8; 4],
    });
    let r_de8 = run_power_cuts(
        &three_wr_trace,
        root,
        &expected_empty(),
        PowerCutConfig {
            order: DiskOrder::DirEntriesImmediate,
            stride: 100,
            random_subsets: 8,
            ..strict_cfg
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert!(r_de8.states_tested >= 4, "{r_de8:?}");

    // 6. cuts.rs:315, 317, 318 (Sector512: exact 512 B never tears; 2048 B tears to 512/1024/1536).
    let d512 = RecordingDisk::new(302);
    d512.create_dir_all(root).unwrap();
    d512.sync_dir(Path::new(".")).unwrap();
    let f512 = d512
        .open_file(&root.join("w"), OpenMode::CreateNew)
        .unwrap();
    f512.sync_data().unwrap();
    d512.sync_dir(root).unwrap();
    f512.write_all_at(0, &vec![5u8; 512]).unwrap();
    let r_512 = run_power_cuts(
        &d512.trace(),
        root,
        &expected_empty(),
        PowerCutConfig {
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::Sector512,
            stride: 100,
            random_subsets: 0,
            ..strict_cfg
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(r_512.states_tested, 3, "{r_512:?}");

    let d2048 = RecordingDisk::new(303);
    d2048.create_dir_all(root).unwrap();
    d2048.sync_dir(Path::new(".")).unwrap();
    let f2048 = d2048
        .open_file(&root.join("w"), OpenMode::CreateNew)
        .unwrap();
    f2048.sync_data().unwrap();
    d2048.sync_dir(root).unwrap();
    f2048.write_all_at(0, &vec![6u8; 2048]).unwrap();
    let seen_lens: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    let _ = run_power_cuts(
        &d2048.trace(),
        root,
        &expected_empty(),
        PowerCutConfig {
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::Sector512,
            stride: 100,
            random_subsets: 4,
            ..strict_cfg
        },
        &|dir, d, _| {
            let f = d.open_file(&dir.join("w"), OpenMode::Read).unwrap();
            seen_lens.lock().unwrap().push(f.file_len().unwrap());
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: Lsn(0),
            }
        },
        &ok_fu,
    )
    .unwrap();
    let lens = seen_lens.lock().unwrap();
    assert!(
        lens.iter().any(|&l| l > 0 && l < 2048 && l % 512 == 0),
        "expected torn length in {{512, 1024, 1536}}, got {lens:?}"
    );

    // cuts.rs:317 ((bytes.len() - 1) / unit must not produce tear_len == 1024).
    let d1024 = RecordingDisk::new(304);
    d1024.create_dir_all(root).unwrap();
    d1024.sync_dir(Path::new(".")).unwrap();
    let f1024 = d1024
        .open_file(&root.join("w"), OpenMode::CreateNew)
        .unwrap();
    f1024.sync_data().unwrap();
    d1024.sync_dir(root).unwrap();
    f1024.write_all_at(0, &vec![8u8; 1024]).unwrap();
    let t1024 = d1024.trace();
    for seed in 0..8 {
        assert!(
            run_power_cuts(
                &t1024,
                root,
                &expected_empty(),
                PowerCutConfig {
                    seed,
                    order: DiskOrder::OrderedWrites,
                    tear: TearGranularity::Sector512,
                    stride: 100,
                    random_subsets: 0,
                    second_cut: false,
                },
                &ok_open,
                &ok_fu,
            )
            .is_ok(),
            "seed {seed} should not produce out-of-range tear_len"
        );
    }

    // 7. cuts.rs:471 (second_cut: false skips Cut 2a even when recovery_trace is non-empty).
    let r_no_d2 = run_power_cuts(
        &base_trace,
        root,
        &expected_empty(),
        strict_cfg,
        &|dir, d, _| {
            let _ = d.create_dir_all(&dir.join("r"));
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: Lsn(0),
            }
        },
        &|_, _| Err(StoreError::Io("fu err".to_owned())),
    )
    .unwrap();
    assert_eq!(r_no_d2.states_tested, 2, "{r_no_d2:?}");

    // 8. cuts.rs:530 (Reopen #2 accepts recovered_lsn == max_seen_lsn > must_have_lsn).
    let r2_calls = AtomicU64::new(0);
    let r_r2_hi = run_power_cuts(
        &base_trace,
        root,
        &expected_empty(),
        strict_cfg,
        &|_, _, _| {
            let lsn = if r2_calls.fetch_add(1, Ordering::Relaxed) == 1 {
                Lsn(2)
            } else {
                Lsn(0)
            };
            OpenOutcome::Opened {
                store: Arc::new(Memory::new()),
                recovered_lsn: lsn,
            }
        },
        &|_, _| {
            Ok(ExpectedState {
                must_have_lsn: Lsn(1),
                max_seen_lsn: Lsn(2),
                rows_by_lsn: vec![(Lsn(1), vec![]), (Lsn(2), vec![])],
            })
        },
    )
    .unwrap();
    assert_eq!(r_r2_hi.clean, 2, "{r_r2_hi:?}");
    assert_eq!(r_r2_hi.silent_losses, 0, "{r_r2_hi:?}");

    // 9. cuts.rs:804 (workload panic increments runs_tested to 1).
    let r_wl = sweep_failed_flushes(
        &[FaultKind::CreateDirAll],
        KernelWriteModel::DropUnwritten,
        strict_cfg,
        &|_| ExpectedFaultBehavior::IoOrDamaged,
        &|_| panic!("wl boom"),
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert_eq!(r_wl.runs_tested, 1, "{r_wl:?}");
    assert_eq!(r_wl.panics, 1, "{r_wl:?}");

    // 10. cuts.rs:893 (power_cut_states_tested accumulates).
    let r_pc = sweep_failed_flushes(
        &[FaultKind::SyncDir],
        KernelWriteModel::DropUnwritten,
        strict_cfg,
        &|_| ExpectedFaultBehavior::IoOrDamaged,
        &|d| {
            let _ = d.create_dir_all(root);
            let _ = d.sync_dir(Path::new("."));
            let res = d.sync_dir(root);
            WorkloadOutcome {
                source_root: root.to_path_buf(),
                store: None,
                expected: expected_empty(),
                call_result: res,
            }
        },
        &ok_open,
        &ok_fu,
    )
    .unwrap();
    assert!(r_pc.power_cut_states_tested > 0, "{r_pc:?}");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "kills all non-equivalent surviving mutants in rig/record.rs"
)]
fn mutant_killers_record() {
    let root = Path::new("lane");
    let tmp = TempDir::new("mut_rec");

    // 11. record.rs:477 (poison_dirty with equal lengths must not freeze file length).
    let d11 = RecordingDisk::new(401);
    d11.create_dir_all(root).unwrap();
    d11.sync_dir(Path::new(".")).unwrap();
    let f11 = d11.open_file(&root.join("f"), OpenMode::CreateNew).unwrap();
    f11.write_all_at(0, b"AAAA").unwrap();
    f11.sync_data().unwrap();
    d11.sync_dir(root).unwrap();
    let fd11 = d11.with_fault(
        FaultKind::SyncData,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let ff11 = fd11
        .open_file(&root.join("f"), OpenMode::ReadWrite)
        .unwrap();
    ff11.write_all_at(1, b"B").unwrap();
    assert!(ff11.sync_data().is_err());
    ff11.write_all_at(4, b"CC").unwrap();
    ff11.sync_data().unwrap();
    let out11 = tmp.path().join("m11");
    fd11.materialize_to(&out11, MaterializeState::SyncedOnly)
        .unwrap();
    assert_eq!(std::fs::read(out11.join("lane/f")).unwrap(), b"AAAACC");

    // 12. record.rs:849 (validate_empty_or_missing_dir rejects ENOTDIR, not only NotFound).
    let reg = tmp.path().join("reg");
    std::fs::write(&reg, b"x").unwrap();
    assert!(matches!(
        d11.materialize_to(&reg.join("child"), MaterializeState::SyncedOnly),
        Err(RigError::Io(_))
    ));
    let absent_dir_trace = RecordedTrace {
        ops: vec![DiskOp::CreateDirAll {
            path: PathBuf::from("lane.new"),
        }],
        poison_events: vec![],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &absent_dir_trace,
            root,
            &CutSpec {
                cut_index: 0,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &reg.join("child"),
        ),
        Err(RigError::Io(_))
    ));

    // 13a. record.rs:1005 (adjacent non-overlapping range [10, 20) does not keep write [0, 10)).
    let adj_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("a"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("a"),
                offset: 0,
                bytes: vec![0u8; 20],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("a"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("a"),
                offset: 0,
                bytes: vec![1u8; 10],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("a"),
            },
        ],
        poison_events: vec![(
            7,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 10,
                len: 10,
                poisons_len: false,
            },
        )],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &adj_trace,
            root,
            &CutSpec {
                cut_index: 7,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m13a"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // 13b. record.rs:1014 (disjoint poisoned ranges [0, 10) and [20, 30) must not merge).
    let disj_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("d"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("d"),
                offset: 0,
                bytes: vec![0u8; 40],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("d"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("d"),
                offset: 0,
                bytes: vec![1u8; 40],
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("d"),
                offset: 10,
                bytes: vec![9u8; 10],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("d"),
            },
        ],
        poison_events: vec![
            (
                7,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: 0,
                    len: 10,
                    poisons_len: false,
                },
            ),
            (
                7,
                PoisonMark::FileRange {
                    inode: 1,
                    from_offset: 20,
                    len: 10,
                    poisons_len: false,
                },
            ),
        ],
    };
    let out13b = tmp.path().join("m13b");
    let _ = RecordingDisk::materialize_cut(
        &disj_trace,
        root,
        &CutSpec {
            cut_index: 8,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![6],
            tear_len: None,
            seed: 1,
        },
        &out13b,
    )
    .expect("disjoint cut");
    let b13 = std::fs::read(out13b.join("d")).unwrap();
    assert_eq!(b13[5], 1);
    assert_eq!(b13[15], 9);
    assert_eq!(b13[25], 1);

    // 14. record.rs:1072 (equal at_op_count values are accepted as sorted).
    let same_at = RecordedTrace {
        ops: vec![DiskOp::CreateDirAll {
            path: root.to_path_buf(),
        }],
        poison_events: vec![
            (
                1,
                PoisonMark::DirDirty {
                    path: root.to_path_buf(),
                },
            ),
            (
                1,
                PoisonMark::DirDirty {
                    path: root.to_path_buf(),
                },
            ),
        ],
    };
    assert!(
        RecordingDisk::materialize_cut(
            &same_at,
            root,
            &CutSpec {
                cut_index: 0,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m14"),
        )
        .is_ok()
    );

    // 15. record.rs:1352 (CreateTruncate touches_len: prev_len > 0).
    let trunc_trace = |init: Vec<u8>| RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("t"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("t"),
                offset: 0,
                bytes: init,
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("t"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("t"),
                mode: OpenMode::CreateTruncate,
                handle: 2,
                inode: 1,
            },
            DiskOp::SyncData {
                handle: 2,
                inode: 1,
                path: root.join("t"),
            },
        ],
        poison_events: vec![(
            7,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 0,
                len: 0,
                poisons_len: true,
            },
        )],
    };
    assert!(
        RecordingDisk::materialize_cut(
            &trunc_trace(b"ABCD".to_vec()),
            root,
            &CutSpec {
                cut_index: 7,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m15a"),
        )
        .is_ok()
    );
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &trunc_trace(Vec::new()),
            root,
            &CutSpec {
                cut_index: 7,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m15b"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // 16. record.rs:1409 (WriteAllAt inside existing len has touches_len=false).
    let inside_wr = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("w"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("w"),
                offset: 0,
                bytes: b"AAAA".to_vec(),
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("w"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("w"),
                offset: 0,
                bytes: b"BBBB".to_vec(),
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("w"),
            },
        ],
        poison_events: vec![(
            7,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 0,
                len: 0,
                poisons_len: true,
            },
        )],
    };
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &inside_wr,
            root,
            &CutSpec {
                cut_index: 7,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m16"),
        ),
        Err(RigError::InvalidConfig(_))
    ));
    // Extending WriteAllAt (end > prev_len) with FileRange(0, 0, true) stays unflushed.
    let mut ext_wr = inside_wr;
    ext_wr.ops[6] = DiskOp::WriteAllAt {
        handle: 1,
        inode: 1,
        path: root.join("w"),
        offset: 0,
        bytes: b"BBBBBB".to_vec(),
    };
    assert!(
        RecordingDisk::materialize_cut(
            &ext_wr,
            root,
            &CutSpec {
                cut_index: 7,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m16_ext"),
        )
        .is_ok()
    );
    // Extending WriteAllAt below synced.len() (prev_len=4, end=6 < synced=10) still has touches_len=true.
    let ext_below_synced = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("w2"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("w2"),
                offset: 0,
                bytes: vec![b'A'; 10],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("w2"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::SetLen {
                handle: 1,
                inode: 1,
                path: root.join("w2"),
                len: 4,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("w2"),
                offset: 0,
                bytes: b"BBBBBB".to_vec(),
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("w2"),
            },
        ],
        poison_events: vec![(
            8,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 0,
                len: 0,
                poisons_len: true,
            },
        )],
    };
    assert!(
        RecordingDisk::materialize_cut(
            &ext_below_synced,
            root,
            &CutSpec {
                cut_index: 8,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6, 7],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m16_below_synced"),
        )
        .is_ok()
    );

    // 17. record.rs:1431 (SetLen extending vs no-op same length).
    let setlen_trace = |new_len: u64, plen: u64| RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("s"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("s"),
                offset: 0,
                bytes: vec![1u8; 10],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("s"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::SetLen {
                handle: 1,
                inode: 1,
                path: root.join("s"),
                len: new_len,
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("s"),
            },
        ],
        poison_events: vec![(
            7,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 10,
                len: plen,
                poisons_len: false,
            },
        )],
    };
    assert!(
        RecordingDisk::materialize_cut(
            &setlen_trace(20, 10),
            root,
            &CutSpec {
                cut_index: 7,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m17a"),
        )
        .is_ok()
    );
    assert!(matches!(
        RecordingDisk::materialize_cut(
            &setlen_trace(10, 0),
            root,
            &CutSpec {
                cut_index: 7,
                order: DiskOrder::OrderedWrites,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![6],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m17b"),
        ),
        Err(RigError::InvalidConfig(_))
    ));

    // 18. record.rs:1533 (poison at cut_index + 1 is validated and applied).
    let post_poison = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("p"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("p"),
                offset: 0,
                bytes: b"X".to_vec(),
            },
        ],
        poison_events: vec![(3, PoisonMark::FileDirty { inode: 999 })],
    };
    let m18_err = RecordingDisk::materialize_cut(
        &post_poison,
        root,
        &CutSpec {
            cut_index: 2,
            order: DiskOrder::StrictFlushedOnly,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![],
            tear_len: None,
            seed: 1,
        },
        &tmp.path().join("m18"),
    )
    .unwrap_err();
    assert!(
        matches!(m18_err, RigError::InvalidConfig(ref msg) if msg.contains("before op 3")),
        "unexpected error: {m18_err:?}"
    );
    // record.rs:1072 (at_op_count == trace.ops.len() with valid inode is accepted).
    let mut at_len_poison = post_poison;
    at_len_poison.poison_events = vec![(3, PoisonMark::FileDirty { inode: 1 })];
    assert!(
        RecordingDisk::materialize_cut(
            &at_len_poison,
            root,
            &CutSpec {
                cut_index: 2,
                order: DiskOrder::StrictFlushedOnly,
                tear: TearGranularity::WholeOp,
                surviving_unflushed: vec![],
                tear_len: None,
                seed: 1,
            },
            &tmp.path().join("m14_at_len"),
        )
        .is_ok()
    );

    // 19. record.rs:1604, 1605, 1624 (reject sync, flushed, and dir-entry ops in surviving_unflushed).
    let reject_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("r"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("r"),
                offset: 0,
                bytes: b"ok".to_vec(),
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("r"),
            },
        ],
        poison_events: vec![],
    };
    for order in [DiskOrder::OrderedWrites, DiskOrder::DirEntriesImmediate] {
        for bad_idx in [0usize, 2, 3] {
            assert!(matches!(
                RecordingDisk::materialize_cut(
                    &reject_trace,
                    root,
                    &CutSpec {
                        cut_index: 3,
                        order,
                        tear: TearGranularity::WholeOp,
                        surviving_unflushed: vec![bad_idx],
                        tear_len: None,
                        seed: 1,
                    },
                    &tmp.path().join(format!("m19_{order:?}_{bad_idx}")),
                ),
                Err(RigError::InvalidConfig(_))
            ));
        }
    }

    // 20. record.rs:1893, 1894 (Phase 2 Write with non-zero offset and partial poisoned ranges).
    let off_trace = RecordedTrace {
        ops: vec![
            DiskOp::CreateDirAll {
                path: root.to_path_buf(),
            },
            DiskOp::OpenFile {
                path: root.join("o"),
                mode: OpenMode::CreateNew,
                handle: 1,
                inode: 1,
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("o"),
                offset: 0,
                bytes: vec![0u8; 200],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("o"),
            },
            DiskOp::SyncDir {
                path: PathBuf::from("."),
            },
            DiskOp::SyncDir {
                path: root.to_path_buf(),
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("o"),
                offset: 100,
                bytes: vec![1u8; 100],
            },
            DiskOp::WriteAllAt {
                handle: 1,
                inode: 1,
                path: root.join("o"),
                offset: 140,
                bytes: vec![3u8; 60],
            },
            DiskOp::SyncData {
                handle: 1,
                inode: 1,
                path: root.join("o"),
            },
        ],
        poison_events: vec![(
            7,
            PoisonMark::FileRange {
                inode: 1,
                from_offset: 120,
                len: 20,
                poisons_len: false,
            },
        )],
    };
    let out20 = tmp.path().join("m20");
    let _ = RecordingDisk::materialize_cut(
        &off_trace,
        root,
        &CutSpec {
            cut_index: 8,
            order: DiskOrder::OrderedWrites,
            tear: TearGranularity::WholeOp,
            surviving_unflushed: vec![6],
            tear_len: None,
            seed: 1,
        },
        &out20,
    )
    .expect("offset cut");
    let b20 = std::fs::read(out20.join("o")).unwrap();
    assert_eq!(b20[125], 1);
    assert_eq!(b20[150], 3);

    // 21. record.rs:2068, 2069 (fault WriteAllAt ending at synced_len and exact range len).
    let d21 = RecordingDisk::new(402);
    d21.create_dir_all(root).unwrap();
    d21.sync_dir(Path::new(".")).unwrap();
    let f21 = d21.open_file(&root.join("p"), OpenMode::CreateNew).unwrap();
    f21.write_all_at(0, &vec![0u8; 1024]).unwrap();
    f21.sync_data().unwrap();
    d21.sync_dir(root).unwrap();
    let fd21a = d21.with_fault(
        FaultKind::WriteAllAt,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let ff21a = fd21a
        .open_file(&root.join("p"), OpenMode::ReadWrite)
        .unwrap();
    assert!(ff21a.write_all_at(512, &vec![2u8; 512]).is_err());
    assert!(fd21a.trace().poison_events.iter().any(|(_, m)| matches!(
        m,
        PoisonMark::FileRange {
            from_offset: 512,
            len: 512,
            poisons_len: false,
            ..
        }
    )));

    let fd21b = d21.with_fault(
        FaultKind::WriteAllAt,
        0,
        KernelWriteModel::KeepUnwrittenReadable,
    );
    let ff21b = fd21b
        .open_file(&root.join("p"), OpenMode::ReadWrite)
        .unwrap();
    assert!(ff21b.write_all_at(100, &[9u8; 10]).is_err());
    ff21b.write_all_at(200, b"X").unwrap();
    ff21b.sync_data().unwrap();
    let out21 = tmp.path().join("m21");
    fd21b
        .materialize_to(&out21, MaterializeState::SyncedOnly)
        .unwrap();
    assert_eq!(std::fs::read(out21.join("lane/p")).unwrap()[200], b'X');

    // 22. record.rs:2179, 2248, 2293, 2317 (DropUnwritten vs KeepUnwrittenReadable revert_dir_of).
    let d22 = RecordingDisk::new(403);
    d22.create_dir_all(&root.join("sub")).unwrap();
    d22.sync_dir(Path::new(".")).unwrap();
    d22.sync_dir(root).unwrap();
    let ex = d22
        .open_file(&root.join("existing"), OpenMode::CreateNew)
        .unwrap();
    drop(ex);
    d22.sync_dir(root).unwrap();
    let dirty = d22
        .open_file(&root.join("dirty"), OpenMode::CreateNew)
        .unwrap();
    drop(dirty);

    for kind in [
        FaultKind::OpenFile,
        FaultKind::CreateDirAll,
        FaultKind::RemoveFile,
        FaultKind::RemoveDirAll,
    ] {
        for model in [
            KernelWriteModel::KeepUnwrittenReadable,
            KernelWriteModel::DropUnwritten,
        ] {
            let fd = d22.with_fault(kind, 0, model);
            let res = match kind {
                FaultKind::OpenFile => fd
                    .open_file(&root.join("new_f"), OpenMode::CreateNew)
                    .map(|_| ()),
                FaultKind::CreateDirAll => fd.create_dir_all(&root.join("new_d")),
                FaultKind::RemoveFile => fd.remove_file(&root.join("existing")),
                FaultKind::RemoveDirAll => fd.remove_dir_all(&root.join("sub")),
                _ => unreachable!(),
            };
            assert!(res.is_err(), "{kind:?}/{model:?}");
            let want = model == KernelWriteModel::KeepUnwrittenReadable;
            assert_eq!(
                fd.exists(&root.join("dirty")),
                Ok(want),
                "{kind:?}/{model:?}"
            );
        }
    }
}
