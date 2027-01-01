//! Integration tests for piece 1.4b: damaged-file sweepers, real-process kill loop,
//! `lotaki-kill-worker`, `dm-flakey.sh`, and local sweeps over `Memory` and `Lane`.

use lotaki_store::{
    Change, Disk, DiskFile, Expect, Kind, Lane, LaneOptions, Lsn, Memory, OpenMode, OsDisk, Reader,
    Save, Store, StoreError, Table, Transaction, Value, View,
};
use lotaki_test::rig::{
    DamageCase, DamageConfig, DamageKind, DamageOutcome, DamageReport, DiskOp, DiskOrder,
    ExpectedFaultBehavior, ExpectedState, FaultKind, KernelWriteModel, KillAck, KillConfig,
    KillVerify, OpenOutcome, PowerCutConfig, RecordingDisk, RigError, TearGranularity,
    UnflushedRange, WorkloadOutcome, run_kill_loop, run_power_cuts, sweep_damage,
    sweep_damage_while_open, sweep_failed_flushes,
};
use lotaki_test::store::{Simple, records};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::Read;
use std::ops::ControlFlow;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TEST_DB_ID: [u8; 16] = [2, 4, 6, 8, 10, 12, 14, 16, 1, 3, 5, 7, 9, 11, 13, 15];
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

const ALL_DAMAGE_KINDS: [DamageKind; 7] = [
    DamageKind::BitFlip,
    DamageKind::ZeroByte,
    DamageKind::FfByte,
    DamageKind::ZeroBlock4k,
    DamageKind::PatternBlock4k,
    DamageKind::TornBlock512,
    DamageKind::TruncateTail,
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
            "lotaki_rig_14b_{label}_{}_{stamp}_{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn simple_reader() -> Arc<dyn Reader> {
    Arc::new(Simple)
}

fn coerce_disk(disk: Arc<RecordingDisk>) -> Arc<dyn Disk> {
    disk
}

fn coerce_store(store: Arc<Lane>) -> Arc<dyn Store> {
    store
}

fn as_dyn_disk(disk: &Arc<RecordingDisk>) -> Arc<dyn Disk> {
    coerce_disk(Arc::clone(disk))
}

fn os_disk() -> Arc<dyn Disk> {
    Arc::new(OsDisk::new())
}

fn lane_opts() -> LaneOptions {
    LaneOptions {
        db_id: TEST_DB_ID,
        lane_id: TEST_LANE_ID,
        max_segment_bytes: 64 * 1024 * 1024,
        max_group_bytes: 64 * 1024 * 1024,
        reach_interval: Duration::from_secs(3600),
        spare_bytes: 0,
    }
}

fn worker_lane_opts() -> LaneOptions {
    LaneOptions {
        spare_bytes: 0,
        ..LaneOptions::default()
    }
}

fn worker_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_lotaki-kill-worker"))
}

fn dm_flakey_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/power-cut/dm-flakey.sh")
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

fn expected_empty() -> ExpectedState {
    ExpectedState {
        must_have_lsn: Lsn(0),
        max_seen_lsn: Lsn(0),
        rows_by_lsn: vec![(Lsn(0), Vec::new())],
    }
}

fn expected_range(must_have: u64, proven_is_same: u64) -> ExpectedState {
    ExpectedState {
        must_have_lsn: Lsn(must_have),
        max_seen_lsn: Lsn(proven_is_same),
        rows_by_lsn: vec![(Lsn(must_have), Vec::new())],
    }
}

fn damage_cfg(byte_stride: usize, proven: u64, skip_lock: bool, skip_spare: bool) -> DamageConfig {
    DamageConfig {
        seed: 0x0102_0304_0506_0708,
        byte_stride,
        proven_flushed_lsn: Lsn(proven),
        skip_lock,
        skip_spare,
    }
}

fn kill_cfg(
    iterations: usize,
    min_delay: Duration,
    max_delay: Duration,
    include_soon: bool,
) -> KillConfig {
    KillConfig {
        seed: 0x0A0B_0C0D_0E0F_1122,
        iterations,
        min_delay,
        max_delay,
        kill_wait_timeout: Duration::from_secs(5),
        include_soon,
    }
}

fn write_file(dir: &Path, rel: &str, bytes: &[u8]) {
    let full = dir.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(full, bytes).expect("write file");
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).expect("write script");
    let mut perms = fs::metadata(&path).expect("script metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("chmod script");
    path
}

fn snapshot_dir(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, cur: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(cur)
            .expect("read dir")
            .map(|e| e.expect("dir entry").path())
            .collect();
        entries.sort();
        for p in entries {
            let meta = fs::symlink_metadata(&p).expect("metadata");
            if meta.file_type().is_dir() {
                walk(base, &p, out);
            } else {
                let rel = p.strip_prefix(base).expect("strip prefix").to_path_buf();
                out.insert(rel, fs::read(&p).expect("read file"));
            }
        }
    }
    let mut map = BTreeMap::new();
    walk(root, root, &mut map);
    map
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

fn collect_log_lsns(store: &dyn Store) -> Result<Vec<Lsn>, StoreError> {
    let mut lsns = Vec::new();
    for entry in store.log(Lsn(0))? {
        lsns.push(entry?.lsn);
    }
    Ok(lsns)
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
        Err(err) => return OpenOutcome::Refused(err),
    };
    match expected.rows_by_lsn.iter().find(|(e, _)| *e == lsn) {
        Some((_, want)) if *want == rows => OpenOutcome::Opened {
            store,
            recovered_lsn: lsn,
        },
        Some((_, want)) => OpenOutcome::SilentLoss(format!(
            "row mismatch at {lsn:?}: got {rows:?}, want {want:?}"
        )),
        None => OpenOutcome::SilentLoss(format!("unexpected LSN {lsn:?}")),
    }
}

fn assert_damage_sums(report: &DamageReport) {
    assert_eq!(
        report.cases_tested,
        report.clean
            + report.rejected
            + report.allowed_tail_loss
            + report.refused_healthy
            + report.silent_losses
            + report.panics,
        "damage report counts must sum to cases_tested: {report:?}"
    );
}

fn assert_invalid_config<T: std::fmt::Debug>(res: &Result<T, RigError>, label: &str) {
    assert!(
        matches!(res, Err(RigError::InvalidConfig(_))),
        "{label}: expected Err(RigError::InvalidConfig(_)), got {res:?}"
    );
}

fn noop_open_and_check(_: &Path, _: &DamageCase, _: &ExpectedState) -> DamageOutcome {
    DamageOutcome::Clean
}

fn noop_check_open(_: &dyn Store, _: &DamageCase, _: &ExpectedState) -> DamageOutcome {
    DamageOutcome::Clean
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "matches sweep_damage_while_open callback signature"
)]
fn noop_open(_: &Path) -> Result<Arc<dyn Store>, StoreError> {
    Ok(Arc::new(Memory::new()))
}

struct LiveHandleStore {
    target_path: PathBuf,
    handle: Mutex<File>,
}

impl LiveHandleStore {
    fn open(dir: &Path, rel: &str) -> Result<Arc<dyn Store>, StoreError> {
        let target_path = dir.join(rel);
        let file = File::open(&target_path).map_err(|e| StoreError::Io(e.to_string()))?;
        Ok(Arc::new(Self {
            target_path,
            handle: Mutex::new(file),
        }))
    }
}

struct LiveHandleView {
    bytes: Vec<u8>,
}

impl View for LiveHandleView {
    fn lsn(&self) -> Lsn {
        Lsn(1)
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        if table == Table::Row && key == b"bytes" {
            return Ok(Some(Value {
                kind: Kind::Ordinary,
                lsn: Lsn(1),
                older: None,
                contents: self.bytes.clone(),
            }));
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
        if table == Table::Row {
            let v = Value {
                kind: Kind::Ordinary,
                lsn: Lsn(1),
                older: None,
                contents: self.bytes.clone(),
            };
            let _ = each(b"bytes", &v);
        }
        Ok(())
    }
}

impl Store for LiveHandleStore {
    fn write(&self, _group: &[Transaction], _save: Save) -> Result<(), StoreError> {
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        use std::io::{Seek, SeekFrom};
        let mut f = self
            .handle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f.seek(SeekFrom::Start(0))
            .map_err(|e| StoreError::Io(e.to_string()))?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)
            .map_err(|e| StoreError::Io(e.to_string()))?;
        let _ = &self.target_path;
        Ok(Arc::new(LiveHandleView { bytes }))
    }

    fn log(&self, _after: Lsn) -> Result<lotaki_store::Log, StoreError> {
        Ok(Box::new(std::iter::empty()))
    }

    fn log_of(&self, _tenant: u64, _after: Lsn) -> Result<lotaki_store::Log, StoreError> {
        Ok(Box::new(std::iter::empty()))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        Ok(Lsn(1))
    }

    fn newest(&self) -> Lsn {
        Lsn(1)
    }

    fn flushed(&self) -> Lsn {
        Lsn(1)
    }

    fn next(&self) -> Lsn {
        Lsn(2)
    }

    fn skip_to(&self, _next: Lsn) -> Result<(), StoreError> {
        Ok(())
    }

    fn trim(&self, _before: Lsn) -> Result<Lsn, StoreError> {
        Ok(Lsn(1))
    }
}

fn verify_worker_lane(store_dir: &Path, ack: &KillAck) -> Result<KillVerify, RigError> {
    if ack.disk_lsns.is_empty() && ack.soon_lsns.is_empty() {
        if store_dir.exists() {
            let lane = Lane::open(store_dir, worker_lane_opts(), os_disk(), simple_reader())
                .map_err(RigError::Store)?;
            let _ = collect_rows(&*lane).map_err(RigError::Store)?;
            let _ = lane.close();
        }
        return Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: None,
        });
    }
    if !store_dir.exists() {
        return Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: Some(
                "acknowledged writes exist but store directory is missing".to_owned(),
            ),
        });
    }
    let lane = Lane::open(store_dir, worker_lane_opts(), os_disk(), simple_reader())
        .map_err(RigError::Store)?;
    let log_lsns = collect_log_lsns(&*lane).map_err(RigError::Store)?;
    let rows = collect_rows(&*lane).map_err(RigError::Store)?;
    let newest = lane.newest();
    let _ = lane.close();

    for (_, _, v) in &rows {
        if v.lsn < Lsn(1) || v.lsn > newest {
            return Ok(KillVerify {
                disk_verified: 0,
                soon_verified: 0,
                silent_loss: Some(format!("row LSN {:?} out of range 1..={:?}", v.lsn, newest)),
            });
        }
    }
    let mut disk_verified = 0usize;
    for &lsn in &ack.disk_lsns {
        if !log_lsns.contains(&lsn) {
            return Ok(KillVerify {
                disk_verified,
                soon_verified: 0,
                silent_loss: Some(format!("missing acknowledged disk LSN {lsn:?}")),
            });
        }
        disk_verified += 1;
    }
    let mut soon_verified = 0usize;
    for &lsn in &ack.soon_lsns {
        if !log_lsns.contains(&lsn) {
            return Ok(KillVerify {
                disk_verified,
                soon_verified,
                silent_loss: Some(format!("missing finished soon LSN {lsn:?}")),
            });
        }
        soon_verified += 1;
    }
    Ok(KillVerify {
        disk_verified,
        soon_verified,
        silent_loss: None,
    })
}

fn create_closed_lane_dir(dir: &Path) -> ExpectedState {
    let lane =
        Lane::create(dir, lane_opts(), os_disk(), simple_reader()).expect("create lane on OsDisk");
    let tx1 = put_tx(1, b"alpha", b"first-value");
    let tx2 = put_tx(2, b"beta", b"second-value");
    lane.write(&[tx1], Save::Disk).expect("write tx1");
    lane.write(&[tx2], Save::Disk).expect("write tx2");
    let rows = collect_rows(&*lane).expect("collect lane rows");
    lane.close().expect("close lane");
    ExpectedState {
        must_have_lsn: Lsn(2),
        max_seen_lsn: Lsn(2),
        rows_by_lsn: vec![(Lsn(2), rows)],
    }
}

fn read_ack_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn make_worker_script_ack(dir: &Path, name: &str, ack_payload: &str, exit_code: i32) -> PathBuf {
    let body = format!(
        "#!/bin/sh\n\
ack=''\n\
while [ \"$#\" -gt 0 ]; do\n\
    case \"$1\" in\n\
        --ack-file) ack=\"$2\"; shift 2 ;;\n\
        *) shift ;;\n\
    esac\n\
done\n\
printf '{ack_payload}' > \"$ack\"\n\
exit {exit_code}\n"
    );
    write_script(dir, name, &body)
}

// ---------------------------------------------------------------------------
// 1. RigError::UnsupportedPlatform and error privacy
// ---------------------------------------------------------------------------

#[test]
fn rig_error_unsupported_platform_traits_and_privacy() {
    let err = RigError::UnsupportedPlatform;
    assert_eq!(err.to_string(), "unsupported platform");
    assert!(err.source().is_none());
    assert!(format!("{err:?}").contains("UnsupportedPlatform"));
    assert_eq!(err, RigError::UnsupportedPlatform);
    assert_ne!(err, RigError::InvalidConfig("x".to_owned()));
    assert_ne!(err, RigError::Io("x".to_owned()));

    let secret: u64 = 9_876_543_210_987_654_321;
    let op = DiskOp::RandomSeed { value: secret };
    let op_dbg = format!("{op:?}");
    assert!(!op_dbg.contains(&secret.to_string()));
    assert!(!op_dbg.contains(&format!("{secret:x}")));

    let tmp = TempDir::new("privacy");
    write_file(tmp.path(), "seg.log", b"abcdefgh");
    let cfg = DamageConfig {
        seed: secret,
        byte_stride: 4,
        proven_flushed_lsn: Lsn(0),
        skip_lock: true,
        skip_spare: true,
    };
    let seen_paths = Mutex::new(Vec::new());
    let rep = sweep_damage(
        tmp.path(),
        &expected_empty(),
        cfg,
        &[DamageKind::BitFlip],
        &[],
        &|_, case, _| {
            seen_paths.lock().unwrap().push(case.path.clone());
            DamageOutcome::SilentLoss
        },
    );
    let Ok(report) = rep else {
        panic!("expected Ok report, got {rep:?}");
    };
    assert!(report.cases_tested > 0, "expected cases, got {report:?}");
    let failure_text = report.first_failure.unwrap_or_default();
    assert!(!failure_text.contains(&secret.to_string()));
    assert!(!failure_text.contains(&format!("{secret:x}")));
    for p in seen_paths.lock().unwrap().iter() {
        assert!(p.is_relative(), "DamageCase path must be relative: {p:?}");
        let s = p.to_string_lossy();
        assert!(!s.contains(&secret.to_string()));
    }

    let kcfg = KillConfig {
        seed: secret,
        iterations: 1,
        min_delay: Duration::from_secs(5),
        max_delay: Duration::from_secs(5),
        kill_wait_timeout: Duration::from_secs(5),
        include_soon: false,
    };
    let script = make_worker_script_ack(tmp.path(), "fail.sh", "D 1\\n", 1);
    let work = tmp.path().join("work");
    let krep = run_kill_loop(&script, &work, kcfg, &|_, _| {
        Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: Some("missing".to_owned()),
        })
    });
    let Ok(kreport) = krep else {
        panic!("expected Ok kill report, got {krep:?}");
    };
    let kf = kreport.first_failure.unwrap_or_default();
    assert!(!kf.contains(&secret.to_string()));
    assert!(!kf.contains(&format!("{secret:x}")));
}

// ---------------------------------------------------------------------------
// 2. damage.rs validation
// ---------------------------------------------------------------------------

#[test]
fn damage_validation_rejects_bad_configs_and_expected() {
    let tmp = TempDir::new("dmg_val_cfg");
    let src = tmp.path().join("src");
    fs::create_dir_all(&src).expect("create src");
    write_file(&src, "data.bin", b"0123456789");

    let valid_exp = expected_range(1, 3);
    let valid_cfg = damage_cfg(1, 2, true, true);
    let bit = [DamageKind::BitFlip];

    assert_invalid_config(
        &sweep_damage(
            &src,
            &valid_exp,
            damage_cfg(0, 2, true, true),
            &bit,
            &[],
            &noop_open_and_check,
        ),
        "stride 0 closed",
    );
    assert_invalid_config(
        &sweep_damage_while_open(
            &src,
            &valid_exp,
            damage_cfg(0, 2, true, true),
            &bit,
            &[],
            &noop_open,
            &noop_check_open,
        ),
        "stride 0 open",
    );
    assert_invalid_config(
        &sweep_damage(
            &src,
            &valid_exp,
            damage_cfg(1, 0, true, true),
            &bit,
            &[],
            &noop_open_and_check,
        ),
        "proven < must_have",
    );
    assert_invalid_config(
        &sweep_damage_while_open(
            &src,
            &valid_exp,
            damage_cfg(1, 4, true, true),
            &bit,
            &[],
            &noop_open,
            &noop_check_open,
        ),
        "proven > max_seen",
    );
    assert_invalid_config(
        &sweep_damage(&src, &valid_exp, valid_cfg, &[], &[], &noop_open_and_check),
        "empty kinds closed",
    );
    assert_invalid_config(
        &sweep_damage_while_open(
            &src,
            &valid_exp,
            valid_cfg,
            &[],
            &[],
            &noop_open,
            &noop_check_open,
        ),
        "empty kinds open",
    );
}

#[test]
fn damage_validation_rejects_bad_expected() {
    let tmp = TempDir::new("dmg_val_exp");
    let src = tmp.path().join("src");
    fs::create_dir_all(&src).expect("create src");
    write_file(&src, "data.bin", b"0123456789");
    let bit = [DamageKind::BitFlip];

    let bad_expected = [
        (
            "must_have > max_seen",
            ExpectedState {
                must_have_lsn: Lsn(3),
                max_seen_lsn: Lsn(2),
                rows_by_lsn: Vec::new(),
            },
            2,
        ),
        (
            "unsorted rows_by_lsn",
            ExpectedState {
                must_have_lsn: Lsn(0),
                max_seen_lsn: Lsn(5),
                rows_by_lsn: vec![(Lsn(3), Vec::new()), (Lsn(2), Vec::new())],
            },
            1,
        ),
        (
            "duplicate rows_by_lsn",
            ExpectedState {
                must_have_lsn: Lsn(0),
                max_seen_lsn: Lsn(5),
                rows_by_lsn: vec![(Lsn(2), Vec::new()), (Lsn(2), Vec::new())],
            },
            1,
        ),
        (
            "rows_by_lsn > max_seen",
            ExpectedState {
                must_have_lsn: Lsn(0),
                max_seen_lsn: Lsn(2),
                rows_by_lsn: vec![(Lsn(3), Vec::new())],
            },
            1,
        ),
    ];
    assert_bad_expected(&src, &bit, &bad_expected);
}

fn assert_bad_expected(src: &Path, bit: &[DamageKind], bad: &[(&str, ExpectedState, u64)]) {
    for (label, exp, proven) in bad {
        assert_invalid_config(
            &sweep_damage(
                src,
                exp,
                damage_cfg(1, *proven, true, true),
                bit,
                &[],
                &noop_open_and_check,
            ),
            label,
        );
    }
}

#[test]
fn damage_validation_rejects_bad_source_and_ranges() {
    let tmp = TempDir::new("dmg_val_src");
    let src = tmp.path().join("src");
    fs::create_dir_all(&src).expect("create src");
    write_file(&src, "data.bin", b"0123456789");
    fs::create_dir_all(src.join("subdir")).expect("create subdir");

    let regular_file = tmp.path().join("not_a_dir");
    fs::write(&regular_file, b"abc").expect("write file");
    let dir_link = tmp.path().join("src_link");
    symlink(&src, &dir_link).expect("symlink src");
    let missing = tmp.path().join("does_not_exist");

    let valid_exp = expected_range(1, 3);
    let valid_cfg = damage_cfg(1, 2, true, true);
    let bit = [DamageKind::BitFlip];

    assert_invalid_config(
        &sweep_damage(
            &missing,
            &valid_exp,
            valid_cfg,
            &bit,
            &[],
            &noop_open_and_check,
        ),
        "missing source_dir",
    );
    assert_invalid_config(
        &sweep_damage(
            &regular_file,
            &valid_exp,
            valid_cfg,
            &bit,
            &[],
            &noop_open_and_check,
        ),
        "file source_dir",
    );
    assert_invalid_config(
        &sweep_damage(
            &dir_link,
            &valid_exp,
            valid_cfg,
            &bit,
            &[],
            &noop_open_and_check,
        ),
        "symlink source_dir",
    );
    assert_invalid_config(
        &sweep_damage_while_open(
            &dir_link,
            &valid_exp,
            valid_cfg,
            &bit,
            &[],
            &noop_open,
            &noop_check_open,
        ),
        "symlink source_dir open",
    );

    let abs_path = src.join("data.bin");
    let bad_ranges = [
        ("absolute path", abs_path),
        ("parent component", PathBuf::from("../data.bin")),
        (
            "nested parent component",
            PathBuf::from("subdir/../data.bin"),
        ),
        ("missing path", PathBuf::from("missing.bin")),
        ("directory path", PathBuf::from("subdir")),
    ];
    for (label, path) in bad_ranges {
        let range = [UnflushedRange {
            path,
            from_offset: 0,
        }];
        assert_invalid_config(
            &sweep_damage(
                &src,
                &valid_exp,
                valid_cfg,
                &bit,
                &range,
                &noop_open_and_check,
            ),
            label,
        );
    }
}

#[test]
fn damage_validation_rejects_symlinks_inside_source_dir() {
    let valid_exp = expected_empty();
    let cfg = damage_cfg(1, 0, true, true);
    let bit = [DamageKind::BitFlip];

    let target_tmp = TempDir::new("dmg_sym_target");
    let target = target_tmp.path().join("target.bin");
    fs::write(&target, b"secret").expect("write target");

    // Root symlink named `lock` even with skip_lock: true.
    let lock_dir = TempDir::new("dmg_sym_lock");
    write_file(lock_dir.path(), "ok.bin", b"1234");
    symlink(&target, lock_dir.path().join("lock")).expect("symlink lock");
    assert_invalid_config(
        &sweep_damage(
            lock_dir.path(),
            &valid_exp,
            cfg,
            &bit,
            &[],
            &noop_open_and_check,
        ),
        "root lock symlink",
    );

    // Root symlink named `spare` even with skip_spare: true.
    let spare_dir = TempDir::new("dmg_sym_spare");
    write_file(spare_dir.path(), "ok.bin", b"1234");
    symlink(&target, spare_dir.path().join("spare")).expect("symlink spare");
    assert_invalid_config(
        &sweep_damage_while_open(
            spare_dir.path(),
            &valid_exp,
            cfg,
            &bit,
            &[],
            &noop_open,
            &noop_check_open,
        ),
        "root spare symlink open",
    );

    // Symlink in a subdirectory.
    let sub_dir = TempDir::new("dmg_sym_sub");
    fs::create_dir_all(sub_dir.path().join("sub")).expect("create sub");
    symlink(&target, sub_dir.path().join("sub/link.bin")).expect("symlink sub");
    assert_invalid_config(
        &sweep_damage(
            sub_dir.path(),
            &valid_exp,
            cfg,
            &bit,
            &[],
            &noop_open_and_check,
        ),
        "subdir symlink",
    );

    // Symlink referenced directly by UnflushedRange.
    let rng_dir = TempDir::new("dmg_sym_rng");
    symlink(&target, rng_dir.path().join("sym.bin")).expect("symlink rng");
    let range = [UnflushedRange {
        path: PathBuf::from("sym.bin"),
        from_offset: 0,
    }];
    assert_invalid_config(
        &sweep_damage(
            rng_dir.path(),
            &valid_exp,
            cfg,
            &bit,
            &range,
            &noop_open_and_check,
        ),
        "symlink in UnflushedRange",
    );
}

// ---------------------------------------------------------------------------
// 3. damage.rs walk order, skip_lock/skip_spare, UnflushedRange normalization
// ---------------------------------------------------------------------------

#[test]
fn damage_walk_order_skip_rules_and_valid_ranges() {
    let tmp = TempDir::new("dmg_walk");
    let src = tmp.path();
    write_file(src, "z.bin", b"1");
    write_file(src, "a.bin", b"2");
    write_file(src, "sub/b.bin", b"3");
    write_file(src, "sub/a.bin", b"4");
    write_file(src, "sub/lock", b"5");
    write_file(src, "sub/spare", b"6");
    write_file(src, "alpha/c.bin", b"7");
    write_file(src, "lock", b"8");
    write_file(src, "spare", b"9");

    let before = snapshot_dir(src);
    // Valid UnflushedRange referencing skipped root `lock`, skipped root `spare`, and `./a.bin`,
    // even when proven_flushed_lsn == max_seen_lsn.
    let ranges = [
        UnflushedRange {
            path: PathBuf::from("lock"),
            from_offset: 0,
        },
        UnflushedRange {
            path: PathBuf::from("spare"),
            from_offset: 0,
        },
        UnflushedRange {
            path: PathBuf::from("./a.bin"),
            from_offset: 0,
        },
    ];
    let exp = expected_range(2, 2);
    let seen = Mutex::new(Vec::new());
    let rep = sweep_damage(
        src,
        &exp,
        damage_cfg(1, 2, true, true),
        &[DamageKind::BitFlip],
        &ranges,
        &|_, case, _| {
            seen.lock()
                .unwrap()
                .push((case.path.clone(), case.in_allowed_tail));
            DamageOutcome::Clean
        },
    );
    let Ok(report) = rep else {
        panic!("expected Ok, got {rep:?}");
    };
    assert_damage_sums(&report);
    assert_eq!(report.proven_flushed_lsn, Lsn(2));
    assert_eq!(
        snapshot_dir(src),
        before,
        "source_dir must never be mutated"
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            (PathBuf::from("a.bin"), true),
            (PathBuf::from("alpha/c.bin"), false),
            (PathBuf::from("sub/a.bin"), false),
            (PathBuf::from("sub/b.bin"), false),
            (PathBuf::from("sub/lock"), false),
            (PathBuf::from("sub/spare"), false),
            (PathBuf::from("z.bin"), false),
        ]
    );

    // With skip_lock: false, skip_spare: false, root lock and spare are damaged too.
    let seen_all = Mutex::new(Vec::new());
    let rep_all = sweep_damage_while_open(
        src,
        &exp,
        damage_cfg(1, 2, false, false),
        &[DamageKind::BitFlip],
        &ranges,
        &noop_open,
        &|_, case, _| {
            seen_all
                .lock()
                .unwrap()
                .push((case.path.clone(), case.in_allowed_tail));
            DamageOutcome::Clean
        },
    );
    let Ok(report_all) = rep_all else {
        panic!("expected Ok, got {rep_all:?}");
    };
    assert_damage_sums(&report_all);
    assert_eq!(report_all.proven_flushed_lsn, Lsn(2));
    assert_eq!(
        snapshot_dir(src),
        before,
        "source_dir must never be mutated"
    );
    let got = seen_all.lock().unwrap().clone();
    assert_eq!(got.len(), 9, "expected all 9 files, got {got:?}");
    assert!(got.contains(&(PathBuf::from("lock"), true)));
    assert!(got.contains(&(PathBuf::from("spare"), true)));
    assert!(got.contains(&(PathBuf::from("sub/lock"), false)));
    assert!(got.contains(&(PathBuf::from("sub/spare"), false)));
}

// ---------------------------------------------------------------------------
// 4. damage.rs exact cases and mutated bytes for all 7 DamageKinds
// ---------------------------------------------------------------------------

#[test]
fn damage_empty_file_emits_zero_cases_for_all_kinds() {
    let tmp = TempDir::new("dmg_empty");
    write_file(tmp.path(), "empty.bin", &[]);
    let rep = sweep_damage(
        tmp.path(),
        &expected_range(1, 3),
        damage_cfg(1, 2, true, true),
        &ALL_DAMAGE_KINDS,
        &[],
        &noop_open_and_check,
    );
    let Ok(report) = rep else {
        panic!("expected Ok, got {rep:?}");
    };
    assert_eq!(report.cases_tested, 0);
    assert_eq!(report.proven_flushed_lsn, Lsn(2));
    assert_eq!(report.first_failure, None);
    assert_damage_sums(&report);
}

#[test]
fn damage_single_byte_modes_exact_bytes_and_stride() {
    let tmp = TempDir::new("dmg_single");
    let orig: Vec<u8> = (0_u8..10).map(|i| 0x50 + i).collect();
    write_file(tmp.path(), "f.bin", &orig);

    let captured = Mutex::new(Vec::new());
    let rep = sweep_damage(
        tmp.path(),
        &expected_empty(),
        damage_cfg(3, 0, true, true),
        &[
            DamageKind::BitFlip,
            DamageKind::ZeroByte,
            DamageKind::FfByte,
        ],
        &[],
        &|dir, case, _| {
            let bytes = fs::read(dir.join(&case.path)).expect("read damaged copy");
            captured.lock().unwrap().push((case.clone(), bytes));
            DamageOutcome::Clean
        },
    );
    let Ok(report) = rep else {
        panic!("expected Ok, got {rep:?}");
    };
    assert_eq!(
        report.cases_tested, 12,
        "3 modes * 4 offsets, got {report:?}"
    );
    assert_damage_sums(&report);

    let cases = captured.lock().unwrap().clone();
    for (idx, kind) in [
        DamageKind::BitFlip,
        DamageKind::ZeroByte,
        DamageKind::FfByte,
    ]
    .iter()
    .enumerate()
    {
        for (j, offset) in [0_u64, 3, 6, 9].iter().enumerate() {
            let (case, bytes) = &cases[idx * 4 + j];
            assert_eq!(case.path, PathBuf::from("f.bin"));
            assert_eq!(case.kind, *kind);
            assert_eq!(case.offset, *offset);
            assert_eq!(case.len, 1);
            assert!(!case.in_allowed_tail);
            let mut want = orig.clone();
            let pos = usize::try_from(*offset).expect("offset fits usize");
            want[pos] = match kind {
                DamageKind::BitFlip => orig[pos] ^ 0x01,
                DamageKind::ZeroByte => 0x00,
                DamageKind::FfByte => 0xFF,
                _ => panic!("unexpected kind"),
            };
            assert_eq!(bytes, &want, "mismatch for {kind:?} at {offset}");
        }
    }
}

#[test]
fn damage_block_4k_modes_exact_bytes_and_clamping() {
    let tmp = TempDir::new("dmg_4k");
    let orig = vec![0x3C_u8; 4096 + 10];
    write_file(tmp.path(), "blk.bin", &orig);

    let captured = Mutex::new(Vec::new());
    let rep = sweep_damage(
        tmp.path(),
        &expected_empty(),
        // Non-1 stride confirms block alignment ignores byte_stride.
        damage_cfg(7, 0, true, true),
        &[DamageKind::ZeroBlock4k, DamageKind::PatternBlock4k],
        &[],
        &|dir, case, _| {
            let bytes = fs::read(dir.join(&case.path)).expect("read damaged copy");
            captured.lock().unwrap().push((case.clone(), bytes));
            DamageOutcome::Clean
        },
    );
    let Ok(report) = rep else {
        panic!("expected Ok, got {rep:?}");
    };
    assert_eq!(report.cases_tested, 4, "2 modes * 2 blocks, got {report:?}");

    let cases = captured.lock().unwrap().clone();
    let expected_specs = [
        (DamageKind::ZeroBlock4k, 0_u64, 4096_u64),
        (DamageKind::ZeroBlock4k, 4096_u64, 10_u64),
        (DamageKind::PatternBlock4k, 0_u64, 4096_u64),
        (DamageKind::PatternBlock4k, 4096_u64, 10_u64),
    ];
    for ((case, bytes), (kind, offset, len)) in cases.iter().zip(expected_specs) {
        assert_eq!(case.kind, kind);
        assert_eq!(case.offset, offset);
        assert_eq!(case.len, len);
        let mut want = orig.clone();
        let start = usize::try_from(offset).expect("start fits");
        let count = usize::try_from(len).expect("len fits");
        for i in 0..count {
            want[start + i] = match kind {
                DamageKind::ZeroBlock4k => 0x00,
                DamageKind::PatternBlock4k => {
                    if i % 2 == 0 {
                        0xA5
                    } else {
                        0x5A
                    }
                }
                _ => panic!("unexpected kind"),
            };
        }
        assert_eq!(bytes, &want, "mismatch for {kind:?} at {offset}");
    }
    let exact_tmp = TempDir::new("dmg_exact_4k");
    write_file(exact_tmp.path(), "exact_4k.bin", &vec![0x5A_u8; 4096]);
    let exact_cases = Mutex::new(Vec::new());
    let exact_rep = sweep_damage(
        exact_tmp.path(),
        &expected_empty(),
        damage_cfg(7, 0, true, true),
        &[DamageKind::ZeroBlock4k, DamageKind::PatternBlock4k],
        &[],
        &|_, case, _| {
            exact_cases
                .lock()
                .unwrap()
                .push((case.kind, case.offset, case.len));
            DamageOutcome::Clean
        },
    );
    let Ok(exact_report) = exact_rep else {
        panic!("expected Ok, got {exact_rep:?}");
    };
    assert_eq!(
        exact_report.cases_tested, 2,
        "exact 4096-byte file must emit 1 case per 4k mode, got {exact_report:?}"
    );
    assert_eq!(
        *exact_cases.lock().unwrap(),
        vec![
            (DamageKind::ZeroBlock4k, 0, 4096),
            (DamageKind::PatternBlock4k, 0, 4096),
        ]
    );
}

#[test]
fn damage_torn_block_512_exact_halves_and_len_one_sector() {
    let tmp = TempDir::new("dmg_torn");
    write_file(tmp.path(), "a_len1.bin", &[0x77]);
    write_file(tmp.path(), "b_len5.bin", &[0x11, 0x22, 0x33, 0x44, 0x55]);
    let orig_513 = vec![0x99_u8; 513];
    write_file(tmp.path(), "c_len513.bin", &orig_513);

    let captured = Mutex::new(Vec::new());
    let rep = sweep_damage(
        tmp.path(),
        &expected_empty(),
        damage_cfg(13, 0, true, true),
        &[DamageKind::TornBlock512],
        &[],
        &|dir, case, _| {
            let bytes = fs::read(dir.join(&case.path)).expect("read damaged copy");
            captured.lock().unwrap().push((case.clone(), bytes));
            DamageOutcome::Clean
        },
    );
    let Ok(report) = rep else {
        panic!("expected Ok, got {rep:?}");
    };
    assert_eq!(
        report.cases_tested, 6,
        "1 + 2 + 3 torn cases, got {report:?}"
    );

    let cases = captured.lock().unwrap().clone();
    let expected = [
        ("a_len1.bin", 0_u64, 1_u64, vec![0x00]),
        (
            "b_len5.bin",
            2_u64,
            3_u64,
            vec![0x11, 0x22, 0x00, 0x00, 0x00],
        ),
        (
            "b_len5.bin",
            0_u64,
            2_u64,
            vec![0x00, 0x00, 0x33, 0x44, 0x55],
        ),
        ("c_len513.bin", 256_u64, 256_u64, {
            let mut v = orig_513.clone();
            v[256..512].fill(0);
            v
        }),
        ("c_len513.bin", 0_u64, 256_u64, {
            let mut v = orig_513.clone();
            v[0..256].fill(0);
            v
        }),
        ("c_len513.bin", 512_u64, 1_u64, {
            let mut v = orig_513.clone();
            v[512] = 0;
            v
        }),
    ];
    for ((case, bytes), (name, offset, len, want)) in cases.iter().zip(expected) {
        assert_eq!(case.path, PathBuf::from(name));
        assert_eq!(case.kind, DamageKind::TornBlock512);
        assert_eq!(case.offset, offset);
        assert_eq!(case.len, len);
        assert_eq!(bytes, &want, "mismatch for {name} at {offset}");
    }
}

#[test]
fn damage_truncate_tail_deduplicates_and_includes_endpoints() {
    let tmp = TempDir::new("dmg_trunc");
    write_file(tmp.path(), "a_one.bin", b"Z");
    let orig10 = b"0123456789";
    write_file(tmp.path(), "b_ten.bin", orig10);

    // Stride 4: a_one -> [0]; b_ten -> [0, 4, 8, 9].
    let cap4 = Mutex::new(Vec::new());
    let rep4 = sweep_damage(
        tmp.path(),
        &expected_empty(),
        damage_cfg(4, 0, true, true),
        &[DamageKind::TruncateTail],
        &[],
        &|dir, case, _| {
            let bytes = fs::read(dir.join(&case.path)).expect("read truncated copy");
            cap4.lock().unwrap().push((case.clone(), bytes));
            DamageOutcome::Clean
        },
    );
    let Ok(report4) = rep4 else {
        panic!("expected Ok, got {rep4:?}");
    };
    assert_eq!(report4.cases_tested, 5, "got {report4:?}");
    let got4 = cap4.lock().unwrap().clone();
    let want4 = [
        ("a_one.bin", 0_u64, 1_u64, b"".as_slice()),
        ("b_ten.bin", 0_u64, 10_u64, b"".as_slice()),
        ("b_ten.bin", 4_u64, 6_u64, b"0123".as_slice()),
        ("b_ten.bin", 8_u64, 2_u64, b"01234567".as_slice()),
        ("b_ten.bin", 9_u64, 1_u64, b"012345678".as_slice()),
    ];
    for ((case, bytes), (name, off, len, prefix)) in got4.iter().zip(want4) {
        assert_eq!(case.path, PathBuf::from(name));
        assert_eq!(case.kind, DamageKind::TruncateTail);
        assert_eq!(case.offset, off);
        assert_eq!(case.len, len);
        assert_eq!(bytes.as_slice(), prefix);
    }

    // Stride 3: b_ten hits 9 directly so 9 must not be duplicated.
    let cap3 = Mutex::new(Vec::new());
    let rep3 = sweep_damage(
        tmp.path(),
        &expected_empty(),
        damage_cfg(3, 0, true, true),
        &[DamageKind::TruncateTail],
        &[],
        &|_, case, _| {
            if case.path == Path::new("b_ten.bin") {
                cap3.lock().unwrap().push((case.offset, case.len));
            }
            DamageOutcome::Clean
        },
    );
    let Ok(_) = rep3 else {
        panic!("expected Ok, got {rep3:?}");
    };
    assert_eq!(*cap3.lock().unwrap(), vec![(0, 10), (3, 7), (6, 4), (9, 1)]);
}

// ---------------------------------------------------------------------------
// 5. damage.rs in_allowed_tail boundaries, outcomes, panics, live store
// ---------------------------------------------------------------------------

#[test]
fn damage_in_allowed_tail_exact_boundaries() {
    // 1. Exact byte-by-byte boundaries around offset 6 on 10-byte files.
    let tmp_small = TempDir::new("dmg_tail_small");
    write_file(tmp_small.path(), "a.bin", &[0x42_u8; 10]);
    write_file(tmp_small.path(), "b.bin", &[0x42_u8; 10]);
    let small_ranges = [UnflushedRange {
        path: PathBuf::from("a.bin"),
        from_offset: 6,
    }];
    let seen_small = Mutex::new(Vec::new());
    let rep_small = sweep_damage(
        tmp_small.path(),
        &expected_range(0, 2),
        damage_cfg(1, 1, true, true),
        &[DamageKind::BitFlip, DamageKind::TruncateTail],
        &small_ranges,
        &|_, case, _| {
            seen_small.lock().unwrap().push(case.clone());
            DamageOutcome::Clean
        },
    );
    let Ok(report_small) = rep_small else {
        panic!("expected Ok, got {rep_small:?}");
    };
    assert_eq!(report_small.cases_tested, 40);
    for case in seen_small.lock().unwrap().iter() {
        let want =
            case.path == Path::new("a.bin") && case.offset >= 6 && case.offset + case.len <= 10;
        assert_eq!(
            case.in_allowed_tail, want,
            "wrong in_allowed_tail for {case:?}"
        );
    }

    // 2. Sector-half boundary around offset 256 on a 512-byte file.
    let tmp_512 = TempDir::new("dmg_tail_512");
    write_file(tmp_512.path(), "c_512.bin", &[0x42_u8; 512]);
    let ranges_512 = [UnflushedRange {
        path: PathBuf::from("c_512.bin"),
        from_offset: 256,
    }];
    let seen_512 = Mutex::new(Vec::new());
    let rep_512 = sweep_damage(
        tmp_512.path(),
        &expected_range(0, 2),
        damage_cfg(256, 1, true, true),
        &[
            DamageKind::BitFlip,
            DamageKind::TruncateTail,
            DamageKind::TornBlock512,
        ],
        &ranges_512,
        &|_, case, _| {
            seen_512.lock().unwrap().push(case.clone());
            DamageOutcome::Clean
        },
    );
    let Ok(report_512) = rep_512 else {
        panic!("expected Ok, got {rep_512:?}");
    };
    assert_eq!(report_512.cases_tested, 7);
    for case in seen_512.lock().unwrap().iter() {
        let want = case.offset >= 256 && case.offset + case.len <= 512;
        assert_eq!(
            case.in_allowed_tail, want,
            "wrong in_allowed_tail for {case:?}"
        );
    }
}

#[test]
fn damage_outcomes_first_failure_and_panic_payloads() {
    let tmp = TempDir::new("dmg_outcomes");
    write_file(tmp.path(), "a.bin", b"0123456789");
    let ranges = [UnflushedRange {
        path: PathBuf::from("a.bin"),
        from_offset: 8,
    }];
    let seq = AtomicUsize::new(0);
    let rep = sweep_damage(
        tmp.path(),
        &expected_range(1, 3),
        damage_cfg(1, 2, true, true),
        &[DamageKind::BitFlip],
        &ranges,
        &|_, case, _| match seq.fetch_add(1, Ordering::Relaxed) {
            0 => DamageOutcome::Clean,
            1 => DamageOutcome::Rejected,
            2 => DamageOutcome::AllowedUnflushedTailLoss, // outside tail -> SilentLoss!
            3 => DamageOutcome::RefusedHealthy,
            4 => DamageOutcome::SilentLoss,
            5 => DamageOutcome::Panic,
            6 => panic!("static panic message"),
            7 => panic!("{}", String::from("owned panic message")),
            8 => {
                assert!(case.in_allowed_tail);
                DamageOutcome::AllowedUnflushedTailLoss
            }
            _ => std::panic::panic_any(42_u32),
        },
    );
    let Ok(report) = rep else {
        panic!("expected Ok, got {rep:?}");
    };
    assert_eq!(report.cases_tested, 10);
    assert_eq!(report.clean, 1);
    assert_eq!(report.rejected, 1);
    assert_eq!(report.allowed_tail_loss, 1);
    assert_eq!(report.refused_healthy, 1);
    assert_eq!(report.silent_losses, 2);
    assert_eq!(report.panics, 4);
    assert_eq!(report.proven_flushed_lsn, Lsn(2));
    assert!(report.first_failure.is_some(), "expected first_failure");
    assert_damage_sums(&report);
}

#[test]
fn damage_while_open_orders_open_before_damage_and_sees_live_mutation() {
    let tmp = TempDir::new("dmg_live");
    let orig = b"ABCDEFGH".to_vec();
    write_file(tmp.path(), "live.bin", &orig);
    let before = snapshot_dir(tmp.path());

    // 1. open runs before damaging files, and live open handle sees in-place mutation.
    let saw_undamaged = AtomicBool::new(false);
    let saw_damaged = AtomicUsize::new(0);
    let rep = sweep_damage_while_open(
        tmp.path(),
        &expected_range(1, 2),
        damage_cfg(4, 1, true, true),
        &[DamageKind::BitFlip, DamageKind::TruncateTail],
        &[],
        &|dir| {
            let bytes = fs::read(dir.join("live.bin")).expect("read before damage");
            assert_eq!(bytes, orig, "open must run before file is damaged");
            saw_undamaged.store(true, Ordering::Relaxed);
            LiveHandleStore::open(dir, "live.bin")
        },
        &|store, case, _| {
            let view = store.view().expect("live view");
            let val = view
                .get(Table::Row, b"bytes")
                .expect("get bytes")
                .expect("bytes present");
            match case.kind {
                DamageKind::BitFlip => {
                    let pos = usize::try_from(case.offset).expect("offset fits");
                    assert_eq!(val.contents[pos], orig[pos] ^ 0x01);
                }
                DamageKind::TruncateTail => {
                    let want_len = usize::try_from(case.offset).expect("offset fits");
                    assert_eq!(val.contents.len(), want_len);
                }
                _ => panic!("unexpected kind"),
            }
            saw_damaged.fetch_add(1, Ordering::Relaxed);
            DamageOutcome::Clean
        },
    );
    let Ok(report) = rep else {
        panic!("expected Ok, got {rep:?}");
    };
    assert!(saw_undamaged.load(Ordering::Relaxed));
    assert_eq!(saw_damaged.load(Ordering::Relaxed), report.cases_tested);
    assert_eq!(report.clean, 5, "2 flips + 3 truncates (0, 4, 7)");
    assert_eq!(report.proven_flushed_lsn, Lsn(1));
    assert_eq!(snapshot_dir(tmp.path()), before);
    assert_damage_sums(&report);

    // 2. Err(StoreError) from open counts as refused_healthy without calling check_open.
    let check_calls = AtomicUsize::new(0);
    let rep_err = sweep_damage_while_open(
        tmp.path(),
        &expected_empty(),
        damage_cfg(8, 0, true, true),
        &[DamageKind::BitFlip],
        &[],
        &|_| Err(StoreError::Io("cannot open".to_owned())),
        &|_, _, _| {
            check_calls.fetch_add(1, Ordering::Relaxed);
            DamageOutcome::Clean
        },
    );
    let Ok(report_err) = rep_err else {
        panic!("expected Ok, got {rep_err:?}");
    };
    assert_eq!(report_err.cases_tested, 1);
    assert_eq!(report_err.refused_healthy, 1);
    assert_eq!(check_calls.load(Ordering::Relaxed), 0);
    assert!(report_err.first_failure.is_some());

    // 3. Panic in open and check_open both captured.
    let rep_po = sweep_damage_while_open(
        tmp.path(),
        &expected_empty(),
        damage_cfg(8, 0, true, true),
        &[DamageKind::BitFlip],
        &[],
        &|_| panic!("open blew up"),
        &|_, _, _| {
            check_calls.fetch_add(1, Ordering::Relaxed);
            DamageOutcome::Clean
        },
    );
    let Ok(report_po) = rep_po else {
        panic!("expected Ok, got {rep_po:?}");
    };
    assert_eq!(report_po.panics, 1);
    assert_eq!(check_calls.load(Ordering::Relaxed), 0);

    let rep_pc = sweep_damage_while_open(
        tmp.path(),
        &expected_empty(),
        damage_cfg(8, 0, true, true),
        &[DamageKind::BitFlip],
        &[],
        &noop_open,
        &|_, _, _| panic!("check blew up"),
    );
    let Ok(report_pc) = rep_pc else {
        panic!("expected Ok, got {rep_pc:?}");
    };
    assert_eq!(report_pc.panics, 1);
    assert!(report_pc.first_failure.is_some());
}

#[test]
fn damage_deliberately_broken_self_tests() {
    let tmp = TempDir::new("dmg_selftest");
    let orig = b"PAYLOAD!".to_vec();
    write_file(tmp.path(), "row.bin", &orig);

    // Stale bytes / altered Value.kind caught as SilentLoss.
    let expected_val = Value {
        kind: Kind::Ordinary,
        lsn: Lsn(1),
        older: None,
        contents: orig.clone(),
    };
    let rep_stale = sweep_damage(
        tmp.path(),
        &expected_empty(),
        damage_cfg(8, 0, true, true),
        &[DamageKind::BitFlip],
        &[],
        &|dir, _, _| {
            let damaged = fs::read(dir.join("row.bin")).expect("read");
            let altered_kind = Kind::Absent;
            let got = Value {
                kind: altered_kind,
                lsn: Lsn(1),
                older: None,
                contents: damaged,
            };
            if got == expected_val {
                DamageOutcome::Clean
            } else {
                DamageOutcome::SilentLoss
            }
        },
    );
    let Ok(rs) = rep_stale else {
        panic!("expected Ok, got {rep_stale:?}");
    };
    assert_eq!(rs.silent_losses, 1);
    assert!(rs.first_failure.is_some());

    // Panic on truncated file caught in report.panics.
    let rep_trunc = sweep_damage(
        tmp.path(),
        &expected_empty(),
        damage_cfg(8, 0, true, true),
        &[DamageKind::TruncateTail],
        &[],
        &|dir, _, _| {
            let len = fs::read(dir.join("row.bin")).expect("read").len();
            assert_eq!(len, orig.len(), "broken reader panicked on truncated file");
            DamageOutcome::Clean
        },
    );
    let Ok(rt) = rep_trunc else {
        panic!("expected Ok, got {rep_trunc:?}");
    };
    assert!(rt.panics >= 1);
    assert!(rt.first_failure.is_some());

    // AllowedUnflushedTailLoss outside allowed_unflushed overridden to SilentLoss.
    let rep_disallowed = sweep_damage(
        tmp.path(),
        &expected_empty(),
        damage_cfg(8, 0, true, true),
        &[DamageKind::BitFlip],
        &[],
        &|_, _, _| DamageOutcome::AllowedUnflushedTailLoss,
    );
    let Ok(rd) = rep_disallowed else {
        panic!("expected Ok, got {rep_disallowed:?}");
    };
    assert_eq!(rd.allowed_tail_loss, 0);
    assert_eq!(rd.silent_losses, 1);
    assert!(rd.first_failure.is_some());
}

// ---------------------------------------------------------------------------
// 6. kill.rs validation
// ---------------------------------------------------------------------------

#[test]
fn kill_validation_rejects_bad_configs() {
    let tmp = TempDir::new("kill_val");
    let script = make_worker_script_ack(tmp.path(), "ok.sh", "", 0);
    let work = tmp.path().join("work");
    let missing = tmp.path().join("missing-worker");
    let noop_verify = |_: &Path, _: &KillAck| {
        Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: None,
        })
    };

    assert_invalid_config(
        &run_kill_loop(
            &script,
            &work,
            kill_cfg(0, Duration::from_millis(1), Duration::from_millis(2), false),
            &noop_verify,
        ),
        "iterations 0",
    );
    assert_invalid_config(
        &run_kill_loop(
            &script,
            &work,
            kill_cfg(1, Duration::from_millis(5), Duration::from_millis(2), false),
            &noop_verify,
        ),
        "min_delay > max_delay",
    );
    let zero_timeout = KillConfig {
        kill_wait_timeout: Duration::ZERO,
        ..kill_cfg(1, Duration::from_millis(1), Duration::from_millis(2), false)
    };
    assert_invalid_config(
        &run_kill_loop(&script, &work, zero_timeout, &noop_verify),
        "zero kill_wait_timeout",
    );
    assert_invalid_config(
        &run_kill_loop(
            &missing,
            &work,
            kill_cfg(1, Duration::from_millis(1), Duration::from_millis(2), false),
            &noop_verify,
        ),
        "missing worker_exe",
    );
    assert_invalid_config(
        &run_kill_loop(
            tmp.path(),
            &work,
            kill_cfg(1, Duration::from_millis(1), Duration::from_millis(2), false),
            &noop_verify,
        ),
        "directory worker_exe",
    );
    assert_invalid_config(
        &run_kill_loop(
            &script,
            &work,
            kill_cfg(1, Duration::MAX, Duration::MAX, false),
            &noop_verify,
        ),
        "Duration::MAX delays",
    );
    assert_invalid_config(
        &run_kill_loop(
            &script,
            &work,
            kill_cfg(1, Duration::ZERO, Duration::MAX, false),
            &noop_verify,
        ),
        "Duration::MAX max_delay",
    );
    let max_timeout = KillConfig {
        kill_wait_timeout: Duration::MAX,
        ..kill_cfg(1, Duration::from_millis(1), Duration::from_millis(2), false)
    };
    assert_invalid_config(
        &run_kill_loop(&script, &work, max_timeout, &noop_verify),
        "Duration::MAX kill_wait_timeout",
    );
}

// ---------------------------------------------------------------------------
// 7. lotaki-kill-worker CLI contract
// ---------------------------------------------------------------------------

#[test]
fn kill_worker_max_ops_modes_and_reopen_append() {
    let tmp = TempDir::new("worker_cli");
    let exe = worker_exe();

    // --include-soon true --max-ops 6
    let store1 = tmp.path().join("store1");
    let ack1 = tmp.path().join("ack1.log");
    let st1 = Command::new(&exe)
        .args(["--dir"])
        .arg(&store1)
        .args(["--ack-file"])
        .arg(&ack1)
        .args(["--seed", "123", "--include-soon", "true", "--max-ops", "6"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("spawn worker");
    assert!(st1.success(), "expected exit 0, got {st1:?}");
    let lines1 = read_ack_lines(&ack1);
    assert_eq!(lines1.len(), 6, "expected 6 ack lines, got {lines1:?}");
    let d_count = lines1.iter().filter(|l| l.starts_with("D ")).count();
    let s_count = lines1.iter().filter(|l| l.starts_with("S ")).count();
    assert!(
        d_count > 0 && s_count > 0,
        "expected both D and S: {lines1:?}"
    );
    let lane1 = Lane::open(&store1, worker_lane_opts(), os_disk(), simple_reader())
        .expect("reopen worker store1");
    let log1 = collect_log_lsns(&*lane1).expect("read log1");
    assert_eq!(log1.len(), 6);
    let rows1 = collect_rows(&*lane1).expect("read rows1");
    assert!(!rows1.is_empty(), "expected persisted rows in store1");
    lane1.close().expect("close lane1");

    // --include-soon false --max-ops 3
    let store2 = tmp.path().join("store2");
    let ack2 = tmp.path().join("ack2.log");
    let st2 = Command::new(&exe)
        .args(["--dir"])
        .arg(&store2)
        .args(["--ack-file"])
        .arg(&ack2)
        .args(["--seed", "456", "--include-soon", "false", "--max-ops", "3"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("spawn worker");
    assert!(st2.success());
    let lines2 = read_ack_lines(&ack2);
    assert_eq!(lines2.len(), 3, "expected 3 ack lines, got {lines2:?}");
    assert!(
        lines2.iter().all(|l| l.starts_with("D ")),
        "expected only D lines, got {lines2:?}"
    );

    // --max-ops 0
    let store0 = tmp.path().join("store0");
    let ack0 = tmp.path().join("ack0.log");
    let st0 = Command::new(&exe)
        .args(["--dir"])
        .arg(&store0)
        .args(["--ack-file"])
        .arg(&ack0)
        .args(["--seed", "7", "--include-soon", "true", "--max-ops", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("spawn worker");
    assert!(st0.success());
    assert_eq!(read_ack_lines(&ack0), Vec::<String>::new());

    // Run twice on same --dir and --ack-file with --max-ops 2 to verify reopen + append.
    let store_rep = tmp.path().join("store_rep");
    let ack_rep = tmp.path().join("ack_rep.log");
    for seed in ["10", "20"] {
        let st = Command::new(&exe)
            .args(["--dir"])
            .arg(&store_rep)
            .args(["--ack-file"])
            .arg(&ack_rep)
            .args(["--seed", seed, "--include-soon", "false", "--max-ops", "2"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("spawn worker");
        assert!(st.success(), "run seed {seed} failed: {st:?}");
    }
    let lines_rep = read_ack_lines(&ack_rep);
    assert_eq!(lines_rep, vec!["D 1", "D 2", "D 3", "D 4"]);
}

fn assert_worker_fails(exe: &Path, arg_lists: &[Vec<&str>]) {
    for args in arg_lists {
        let status = Command::new(exe)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("spawn worker");
        assert!(
            !status.success(),
            "expected non-zero exit for args {args:?}"
        );
    }
}

#[test]
fn kill_worker_rejects_invalid_cli_and_io_paths() {
    let tmp = TempDir::new("worker_bad_cli");
    let exe = worker_exe();
    let dir = tmp.path().join("store");
    let ack = tmp.path().join("ack.log");
    let d = dir.to_string_lossy().into_owned();
    let a = ack.to_string_lossy().into_owned();

    let missing_and_unknown: Vec<Vec<&str>> = vec![
        vec![],
        vec!["--ack-file", &a, "--seed", "1", "--include-soon", "false"],
        vec!["--dir", &d, "--seed", "1", "--include-soon", "false"],
        vec!["--dir", &d, "--ack-file", &a, "--include-soon", "false"],
        vec!["--dir", &d, "--ack-file", &a, "--seed", "1"],
        vec![
            "--dir",
            &d,
            "--ack-file",
            &a,
            "--seed",
            "1",
            "--include-soon",
            "false",
            "--unknown",
        ],
        vec![
            "--ack-file",
            &a,
            "--seed",
            "1",
            "--include-soon",
            "false",
            "--dir",
        ],
        vec![
            "--dir",
            &d,
            "--seed",
            "1",
            "--include-soon",
            "false",
            "--ack-file",
        ],
        vec!["--dir", &d, "--ack-file", &a, "--seed"],
        vec![
            "--dir",
            &d,
            "--ack-file",
            &a,
            "--seed",
            "1",
            "--include-soon",
        ],
        vec![
            "--dir",
            &d,
            "--ack-file",
            &a,
            "--seed",
            "1",
            "--include-soon",
            "false",
            "--max-ops",
        ],
    ];
    assert_worker_fails(&exe, &missing_and_unknown);
}

fn worker_args<'a>(
    dir: &'a str,
    ack: &'a str,
    seed: &'a str,
    soon: &'a str,
    max_ops: Option<&'a str>,
) -> Vec<&'a str> {
    let mut args = vec![
        "--dir",
        dir,
        "--ack-file",
        ack,
        "--seed",
        seed,
        "--include-soon",
        soon,
    ];
    if let Some(m) = max_ops {
        args.extend(["--max-ops", m]);
    }
    args
}

#[test]
fn kill_worker_rejects_bad_values_and_io_paths() {
    let tmp = TempDir::new("worker_bad_io");
    let exe = worker_exe();
    let dir = tmp.path().join("store");
    let ack = tmp.path().join("ack.log");
    let reg_file = tmp.path().join("regular_file");
    fs::write(&reg_file, b"not a dir").expect("write file");
    let missing_ack = tmp.path().join("no_such_dir").join("ack.log");
    let ro_parent = tmp.path().join("ro_parent");
    fs::create_dir_all(&ro_parent).expect("create ro_parent");
    let ro_dir = ro_parent.join("store");
    let mut ro_perms = fs::metadata(&ro_parent).expect("ro metadata").permissions();
    ro_perms.set_mode(0o555);
    fs::set_permissions(&ro_parent, ro_perms).expect("chmod ro_parent");
    let _ro_guard = RestoreMode(ro_parent, 0o755);

    let d = dir.to_string_lossy().into_owned();
    let a = ack.to_string_lossy().into_owned();
    let rf = reg_file.to_string_lossy().into_owned();
    let ma = missing_ack.to_string_lossy().into_owned();
    let rd = ro_dir.to_string_lossy().into_owned();

    let bad_values_and_io = [
        worker_args(&d, &a, "abc", "false", None),
        worker_args(&d, &a, "1", "maybe", None),
        worker_args(&d, &a, "1", "false", Some("nope")),
        worker_args(&rf, &a, "1", "false", Some("1")),
        worker_args(&ma, &ma, "1", "false", Some("1")),
        worker_args(&d, &ma, "1", "false", Some("1")),
        worker_args(&rd, &a, "1", "false", Some("1")),
    ];
    assert_worker_fails(&exe, &bad_values_and_io);
}

// ---------------------------------------------------------------------------
// 8. Real SIGKILL run_kill_loop
// ---------------------------------------------------------------------------

#[test]
fn kill_loop_real_sigkill_with_soon() {
    let tmp = TempDir::new("kill_real_soon");
    let exe = worker_exe();
    let rep_soon = run_kill_loop(
        &exe,
        &tmp.path().join("with_soon"),
        kill_cfg(
            1,
            Duration::from_millis(6000),
            Duration::from_millis(6000),
            true,
        ),
        &verify_worker_lane,
    );
    let Ok(r1) = rep_soon else {
        panic!("expected Ok kill report, got {rep_soon:?}");
    };
    assert_eq!(r1.iterations_run, 1, "{r1:?}");
    assert_eq!(r1.silent_losses, 0, "{r1:?}");
    assert_eq!(r1.worker_crashes, 0, "{r1:?}");
    assert_eq!(r1.early_exits, 0, "{r1:?}");
    assert_eq!(r1.panics, 0, "{r1:?}");
    assert!(r1.disk_saves_verified > 0, "{r1:?}");
    assert!(r1.soon_saves_verified > 0, "{r1:?}");
    assert_eq!(r1.first_failure, None, "{r1:?}");
}

#[test]
fn kill_loop_real_sigkill_disk_only() {
    let tmp = TempDir::new("kill_real_disk");
    let exe = worker_exe();
    let rep_disk = run_kill_loop(
        &exe,
        &tmp.path().join("disk_only"),
        kill_cfg(
            1,
            Duration::from_millis(6000),
            Duration::from_millis(6000),
            false,
        ),
        &verify_worker_lane,
    );
    let Ok(r2) = rep_disk else {
        panic!("expected Ok kill report, got {rep_disk:?}");
    };
    assert_eq!(r2.iterations_run, 1, "{r2:?}");
    assert_eq!(r2.silent_losses, 0, "{r2:?}");
    assert_eq!(r2.worker_crashes, 0, "{r2:?}");
    assert_eq!(r2.early_exits, 0, "{r2:?}");
    assert_eq!(r2.panics, 0, "{r2:?}");
    assert!(r2.disk_saves_verified > 0, "{r2:?}");
    assert_eq!(r2.soon_saves_verified, 0, "{r2:?}");
    assert_eq!(r2.first_failure, None, "{r2:?}");
}

#[test]
fn kill_loop_delay_uses_full_range() {
    let tmp = TempDir::new("kill_delay_range");
    let sleep_script = write_script(tmp.path(), "sleep.sh", "#!/bin/sh\nexec sleep 5\n");
    let cfg = KillConfig {
        seed: 42,
        iterations: 4,
        min_delay: Duration::from_millis(50),
        max_delay: Duration::from_millis(300),
        kill_wait_timeout: Duration::from_secs(2),
        include_soon: false,
    };
    let start = Instant::now();
    let res = run_kill_loop(&sleep_script, &tmp.path().join("work"), cfg, &|_, _| {
        Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: None,
        })
    });
    let elapsed = start.elapsed();
    let Ok(report) = res else {
        panic!("expected Ok kill report, got {res:?}");
    };
    assert_eq!(report.iterations_run, 4, "{report:?}");
    assert_eq!(report.worker_crashes, 0, "{report:?}");
    assert_eq!(report.early_exits, 0, "{report:?}");
    assert_eq!(report.panics, 0, "{report:?}");
    assert!(
        elapsed >= Duration::from_millis(350) && elapsed < Duration::from_secs(4),
        "expected total delay in 350ms..4s across 4 iters, got {elapsed:?}"
    );
}

// ---------------------------------------------------------------------------
// 9. Synthetic shell-script workers for kill.rs branches
// ---------------------------------------------------------------------------

#[test]
fn kill_loop_synthetic_exit_missing_ack_and_trailing_bytes() {
    let tmp = TempDir::new("kill_synth");
    let cfg = kill_cfg(1, Duration::from_secs(5), Duration::from_secs(5), true);

    // Early non-zero exit: worker_crashes == 1, verify still runs.
    let crash = make_worker_script_ack(tmp.path(), "crash.sh", "D 1\\n", 7);
    let calls = AtomicUsize::new(0);
    let rc = run_kill_loop(&crash, &tmp.path().join("w1"), cfg, &|_, ack| {
        calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(ack.disk_lsns, vec![Lsn(1)]);
        Ok(KillVerify {
            disk_verified: 1,
            soon_verified: 0,
            silent_loss: None,
        })
    });
    let Ok(rc) = rc else {
        panic!("expected Ok, got {rc:?}");
    };
    assert_eq!(rc.worker_crashes, 1);
    assert_eq!(rc.early_exits, 0);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(rc.disk_saves_verified, 1);
    assert!(rc.first_failure.is_some());

    // Early zero exit: early_exits == 1, verify still runs.
    let early = make_worker_script_ack(tmp.path(), "early.sh", "D 1\\n", 0);
    let calls2 = AtomicUsize::new(0);
    let re = run_kill_loop(&early, &tmp.path().join("w2"), cfg, &|_, ack| {
        calls2.fetch_add(1, Ordering::Relaxed);
        assert_eq!(ack.disk_lsns, vec![Lsn(1)]);
        Ok(KillVerify {
            disk_verified: 1,
            soon_verified: 0,
            silent_loss: None,
        })
    });
    let Ok(re) = re else {
        panic!("expected Ok, got {re:?}");
    };
    assert_eq!(re.early_exits, 1);
    assert_eq!(re.worker_crashes, 0);
    assert_eq!(calls2.load(Ordering::Relaxed), 1);
    assert!(re.first_failure.is_some());

    // Missing ack file -> empty KillAck.
    let no_ack = write_script(tmp.path(), "no_ack.sh", "#!/bin/sh\nexit 0\n");
    let rn = run_kill_loop(&no_ack, &tmp.path().join("w3"), cfg, &|_, ack| {
        assert_eq!(ack.disk_lsns, Vec::<Lsn>::new());
        assert_eq!(ack.soon_lsns, Vec::<Lsn>::new());
        assert_eq!(ack.max_disk_lsn, Lsn(0));
        assert_eq!(ack.max_soon_lsn, Lsn(0));
        Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: None,
        })
    });
    let Ok(rn) = rn else {
        panic!("expected Ok, got {rn:?}");
    };
    assert_eq!(rn.iterations_run, 1);

    // Incomplete trailing line without `\n`, including non-UTF-8 bytes after `D 1\n`.
    let partial =
        make_worker_script_ack(tmp.path(), "partial.sh", "D 1\\nS 2\\n\\377\\376partial", 0);
    let rp = run_kill_loop(&partial, &tmp.path().join("w4"), cfg, &|_, ack| {
        assert_eq!(ack.disk_lsns, vec![Lsn(1)]);
        assert_eq!(ack.soon_lsns, vec![Lsn(2)]);
        assert_eq!(ack.max_disk_lsn, Lsn(1));
        assert_eq!(ack.max_soon_lsn, Lsn(2));
        Ok(KillVerify {
            disk_verified: 1,
            soon_verified: 1,
            silent_loss: None,
        })
    });
    let Ok(rp) = rp else {
        panic!("expected Ok, got {rp:?}");
    };
    assert_eq!(rp.disk_saves_verified, 1);
    assert_eq!(rp.soon_saves_verified, 1);
}

#[test]
fn kill_loop_captures_child_stdout_and_stderr() {
    let tmp = TempDir::new("kill_noisy");
    let cfg = kill_cfg(1, Duration::from_secs(5), Duration::from_secs(5), true);
    let noisy = write_script(
        tmp.path(),
        "noisy.sh",
        "#!/bin/sh\n\
ack=''\n\
while [ \"$#\" -gt 0 ]; do\n\
    case \"$1\" in\n\
        --ack-file) ack=\"$2\"; shift 2 ;;\n\
        *) shift ;;\n\
    esac\n\
done\n\
echo 'stdout junk that must be captured'\n\
echo 'stderr junk that must be captured' >&2\n\
printf 'D 1\\n' > \"$ack\"\n\
exit 0\n",
    );
    let rj = run_kill_loop(&noisy, &tmp.path().join("w5"), cfg, &|_, ack| {
        assert_eq!(ack.disk_lsns, vec![Lsn(1)]);
        Ok(KillVerify {
            disk_verified: 1,
            soon_verified: 0,
            silent_loss: None,
        })
    });
    let Ok(rj) = rj else {
        panic!("expected Ok, got {rj:?}");
    };
    assert_eq!(rj.disk_saves_verified, 1);
}

#[test]
fn kill_loop_rejects_malformed_ack_lines() {
    let tmp = TempDir::new("kill_bad_ack");
    let cfg = kill_cfg(1, Duration::from_secs(5), Duration::from_secs(5), true);
    for (idx, line) in [
        "BAD 1\\n",
        "D nope\\n",
        "X 1\\n",
        "D 1 extra\\n",
        "\\377\\n",
        "D1\\n",
        "D 999999999999999999999999\\n",
        "\\n",
        "D 1\\r\\n",
        "D \\n",
        "D +1\\n",
        "D -1\\n",
        "D 1 \\n",
        "D  1\\n",
    ]
    .iter()
    .enumerate()
    {
        let script = make_worker_script_ack(tmp.path(), &format!("bad_{idx}.sh"), line, 0);
        let res = run_kill_loop(
            &script,
            &tmp.path().join(format!("w_{idx}")),
            cfg,
            &|_, _| {
                Ok(KillVerify {
                    disk_verified: 0,
                    soon_verified: 0,
                    silent_loss: None,
                })
            },
        );
        assert!(
            matches!(res, Err(RigError::Io(_))),
            "expected Err(RigError::Io(_)) for {line:?}, got {res:?}"
        );
    }
}

#[test]
fn kill_loop_error_paths_and_reused_work_dir() {
    let tmp = TempDir::new("kill_errs");
    let cfg = kill_cfg(1, Duration::from_secs(5), Duration::from_secs(5), true);
    let ok_script = make_worker_script_ack(tmp.path(), "ok.sh", "D 1\\n", 0);
    let verify_one = |_: &Path, ack: &KillAck| {
        assert_eq!(ack.disk_lsns, vec![Lsn(1)]);
        Ok(KillVerify {
            disk_verified: 1,
            soon_verified: 0,
            silent_loss: None,
        })
    };

    // work_dir is a regular file -> Err(RigError::Io(_)).
    let reg_work = tmp.path().join("work_file");
    fs::write(&reg_work, b"not a dir").expect("write work file");
    let res_file_work = run_kill_loop(&ok_script, &reg_work, cfg, &verify_one);
    assert!(
        matches!(res_file_work, Err(RigError::Io(_))),
        "expected Io error for file work_dir, got {res_file_work:?}"
    );

    // Non-executable worker_exe -> spawn returns Err(RigError::Io(_)).
    let non_exec = tmp.path().join("non_exec.sh");
    fs::write(&non_exec, "#!/bin/sh\nexit 0\n").expect("write non_exec");
    let mut perms = fs::metadata(&non_exec)
        .expect("non_exec meta")
        .permissions();
    perms.set_mode(0o644);
    fs::set_permissions(&non_exec, perms).expect("chmod non_exec");
    let res_spawn = run_kill_loop(&non_exec, &tmp.path().join("w_ne"), cfg, &verify_one);
    assert!(
        matches!(res_spawn, Err(RigError::Io(_))),
        "expected Io error for non-executable worker, got {res_spawn:?}"
    );

    // Reusing the same work_dir across two calls succeeds without colliding on iter_0.
    let shared_work = tmp.path().join("shared_work");
    for run in 0..2 {
        let res = run_kill_loop(&ok_script, &shared_work, cfg, &verify_one);
        let Ok(report) = res else {
            panic!("run {run} failed: {res:?}");
        };
        assert_eq!(report.iterations_run, 1);
        assert_eq!(report.disk_saves_verified, 1);
    }

    // Worker creates ack path as a directory -> parse_ack_file non-NotFound error.
    let ack_dir_script = write_script(
        tmp.path(),
        "ack_dir.sh",
        "#!/bin/sh\n\
ack=''\n\
while [ \"$#\" -gt 0 ]; do\n\
    case \"$1\" in\n\
        --ack-file) ack=\"$2\"; shift 2 ;;\n\
        *) shift ;;\n\
    esac\n\
done\n\
mkdir -p \"$ack\"\n\
exit 0\n",
    );
    let res_ack_dir = run_kill_loop(
        &ack_dir_script,
        &tmp.path().join("w_ack_dir"),
        cfg,
        &verify_one,
    );
    assert!(
        matches!(res_ack_dir, Err(RigError::Io(_))),
        "expected Io error when ack path is a directory, got {res_ack_dir:?}"
    );

    // Worker sleeps past kill_wait_timeout -> Err(RigError::Io(_)) containing "timed out".
    let sleep_script = write_script(tmp.path(), "sleep.sh", "#!/bin/sh\nexec sleep 5\n");
    let timeout_cfg = KillConfig {
        seed: 7,
        iterations: 1,
        min_delay: Duration::from_millis(30),
        max_delay: Duration::from_millis(30),
        kill_wait_timeout: Duration::from_nanos(1),
        include_soon: false,
    };
    let res_timeout = run_kill_loop(
        &sleep_script,
        &tmp.path().join("w_timeout"),
        timeout_cfg,
        &verify_one,
    );
    assert!(
        matches!(&res_timeout, Err(RigError::Io(msg)) if msg.contains("timed out")),
        "expected timed out Io error, got {res_timeout:?}"
    );
}

struct RestoreMode(PathBuf, u32);

impl Drop for RestoreMode {
    fn drop(&mut self) {
        if let Ok(meta) = fs::metadata(&self.0) {
            let mut perms = meta.permissions();
            perms.set_mode(self.1);
            let _ = fs::set_permissions(&self.0, perms);
        }
    }
}

#[test]
fn damage_validation_rejects_fifo_and_io_errors() {
    let exp = expected_empty();
    let cfg = damage_cfg(1, 0, true, true);
    let bit = [DamageKind::BitFlip];

    // Non-file/non-dir entry (FIFO) inside source_dir -> InvalidConfig.
    let fifo_dir = TempDir::new("dmg_fifo");
    let fifo_path = fifo_dir.path().join("pipe");
    let mkfifo = Command::new("mkfifo")
        .arg(&fifo_path)
        .status()
        .expect("run mkfifo");
    assert!(mkfifo.success(), "mkfifo failed: {mkfifo:?}");
    assert_invalid_config(
        &sweep_damage(fifo_dir.path(), &exp, cfg, &bit, &[], &noop_open_and_check),
        "fifo inside source_dir",
    );

    // Unreadable subdir -> walk_files returns Err(RigError::Io(_)).
    let unrd_sub_tmp = TempDir::new("dmg_unrd_sub");
    let sub = unrd_sub_tmp.path().join("sub");
    fs::create_dir_all(&sub).expect("create sub");
    write_file(&sub, "a.bin", b"1234");
    let mut sub_perms = fs::metadata(&sub).expect("sub meta").permissions();
    sub_perms.set_mode(0o000);
    fs::set_permissions(&sub, sub_perms).expect("chmod sub 000");
    let _sub_guard = RestoreMode(sub, 0o755);
    let res_sub = sweep_damage(
        unrd_sub_tmp.path(),
        &exp,
        cfg,
        &bit,
        &[],
        &noop_open_and_check,
    );
    assert!(
        matches!(res_sub, Err(RigError::Io(_))),
        "expected Io error for unreadable subdir, got {res_sub:?}"
    );

    // Unreadable file inside a subdir -> copy_dir_all recursive error in both sweepers.
    let unrd_file_tmp = TempDir::new("dmg_unrd_file");
    write_file(unrd_file_tmp.path(), "sec_dir/secret.bin", b"1234");
    let secret = unrd_file_tmp.path().join("sec_dir/secret.bin");
    let mut sec_perms = fs::metadata(&secret).expect("secret meta").permissions();
    sec_perms.set_mode(0o000);
    fs::set_permissions(&secret, sec_perms).expect("chmod secret 000");
    let _sec_guard = RestoreMode(secret, 0o644);
    let res_file_closed = sweep_damage(
        unrd_file_tmp.path(),
        &exp,
        cfg,
        &bit,
        &[],
        &noop_open_and_check,
    );
    assert!(
        matches!(res_file_closed, Err(RigError::Io(_))),
        "expected Io error for unreadable nested file (closed), got {res_file_closed:?}"
    );
    let res_file_open = sweep_damage_while_open(
        unrd_file_tmp.path(),
        &exp,
        cfg,
        &bit,
        &[],
        &noop_open,
        &noop_check_open,
    );
    assert!(
        matches!(res_file_open, Err(RigError::Io(_))),
        "expected Io error for unreadable nested file (open), got {res_file_open:?}"
    );

    // Read-only file -> apply_damage returns Err(RigError::Io(_)) in both sweepers.
    let ro_tmp = TempDir::new("dmg_ro_file");
    write_file(ro_tmp.path(), "ro.bin", b"1234");
    let ro = ro_tmp.path().join("ro.bin");
    let mut ro_perms = fs::metadata(&ro).expect("ro meta").permissions();
    ro_perms.set_mode(0o444);
    fs::set_permissions(&ro, ro_perms).expect("chmod ro 444");
    let _ro_guard = RestoreMode(ro, 0o644);
    let res_ro_closed = sweep_damage(ro_tmp.path(), &exp, cfg, &bit, &[], &noop_open_and_check);
    assert!(
        matches!(res_ro_closed, Err(RigError::Io(_))),
        "expected Io error for read-only file (closed), got {res_ro_closed:?}"
    );
    let res_ro_open = sweep_damage_while_open(
        ro_tmp.path(),
        &exp,
        cfg,
        &bit,
        &[],
        &noop_open,
        &noop_check_open,
    );
    assert!(
        matches!(res_ro_open, Err(RigError::Io(_))),
        "expected Io error for read-only file (open), got {res_ro_open:?}"
    );
}

#[test]
fn kill_loop_verify_failures_panics_and_soon_selftest() {
    let tmp = TempDir::new("kill_verify");
    let cfg = kill_cfg(1, Duration::from_secs(5), Duration::from_secs(5), true);
    let one_d = make_worker_script_ack(tmp.path(), "one_d.sh", "D 1\\n", 0);
    let one_s = make_worker_script_ack(tmp.path(), "one_s.sh", "S 1\\n", 0);

    // silent_loss: Some(...)
    let r_sl = run_kill_loop(&one_d, &tmp.path().join("w1"), cfg, &|_, _| {
        Ok(KillVerify {
            disk_verified: 1,
            soon_verified: 0,
            silent_loss: Some("corrupt row".to_owned()),
        })
    });
    let Ok(r_sl) = r_sl else {
        panic!("expected Ok, got {r_sl:?}");
    };
    assert_eq!(r_sl.silent_losses, 1);
    assert!(r_sl.first_failure.is_some());

    // disk_verified < ack.disk_lsns.len()
    let r_dv = run_kill_loop(&one_d, &tmp.path().join("w2"), cfg, &|_, _| {
        Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: None,
        })
    });
    let Ok(r_dv) = r_dv else {
        panic!("expected Ok, got {r_dv:?}");
    };
    assert_eq!(r_dv.silent_losses, 1);

    // soon_verified < ack.soon_lsns.len()
    let r_sv = run_kill_loop(&one_s, &tmp.path().join("w3"), cfg, &|_, _| {
        Ok(KillVerify {
            disk_verified: 0,
            soon_verified: 0,
            silent_loss: None,
        })
    });
    let Ok(r_sv) = r_sv else {
        panic!("expected Ok, got {r_sv:?}");
    };
    assert_eq!(r_sv.silent_losses, 1);

    // verify panicking -> panics == 1.
    let r_pan = run_kill_loop(&one_d, &tmp.path().join("w4"), cfg, &|_, _| {
        panic!("verify boom");
    });
    let Ok(r_pan) = r_pan else {
        panic!("expected Ok, got {r_pan:?}");
    };
    assert_eq!(r_pan.panics, 1);
    assert!(r_pan.first_failure.is_some());

    // verify returning Err(RigError::Io(_)) propagates.
    let r_err = run_kill_loop(&one_d, &tmp.path().join("w5"), cfg, &|_, _| {
        Err(RigError::Io("verify io err".to_owned()))
    });
    assert!(
        matches!(r_err, Err(RigError::Io(_))),
        "expected Err(RigError::Io(_)), got {r_err:?}"
    );

    // Self-test: worker buffers Save::Soon without persisting to --dir.
    let r_buf = run_kill_loop(&one_s, &tmp.path().join("w6"), cfg, &verify_worker_lane);
    let Ok(r_buf) = r_buf else {
        panic!("expected Ok, got {r_buf:?}");
    };
    assert_eq!(r_buf.silent_losses, 1);
    assert_eq!(r_buf.early_exits, 1);
    assert!(r_buf.first_failure.is_some());
}

// ---------------------------------------------------------------------------
// 10. Local sweeps over Memory (1.2) and Lane (1.3) reusing 1.4a
// ---------------------------------------------------------------------------

fn follow_up_tx(
    store: &dyn Store,
    cur: &ExpectedState,
    key: &[u8],
    contents: &[u8],
) -> Result<ExpectedState, StoreError> {
    let next = store.next();
    store.write(&[put_tx(next.0, key, contents)], Save::Disk)?;
    let mut rows = cur
        .rows_by_lsn
        .iter()
        .find(|(l, _)| *l == cur.max_seen_lsn)
        .map_or_else(Vec::new, |(_, r)| r.clone());
    rows.push((Table::Row, key.to_vec(), val(next.0, contents)));
    rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let mut rows_by_lsn = cur.rows_by_lsn.clone();
    rows_by_lsn.push((next, rows));
    Ok(ExpectedState {
        must_have_lsn: next,
        max_seen_lsn: next,
        rows_by_lsn,
    })
}

#[test]
fn local_power_cut_sweep_lane_against_memory_oracle() {
    let disk = Arc::new(RecordingDisk::new(777));
    let root = PathBuf::from("lane");
    let opts = lane_opts();
    let lane = Lane::create(&root, opts, as_dyn_disk(&disk), simple_reader()).expect("create lane");
    let oracle = Memory::new();

    let tx1 = put_tx(1, b"k1", b"v1");
    let tx2 = put_tx(2, b"k2", b"v2");
    let tx3 = drop_tx(3, b"k1", b"k2");
    let rows0 = collect_rows(&oracle).expect("oracle rows0");
    oracle
        .write(std::slice::from_ref(&tx1), Save::Disk)
        .expect("o tx1");
    lane.write(&[tx1], Save::Disk).expect("l tx1");
    let rows1 = collect_rows(&oracle).expect("oracle rows1");
    oracle
        .write(std::slice::from_ref(&tx2), Save::Soon)
        .expect("o tx2");
    lane.write(&[tx2], Save::Soon).expect("l tx2");
    let rows2 = collect_rows(&oracle).expect("oracle rows2");
    oracle
        .write(std::slice::from_ref(&tx3), Save::Disk)
        .expect("o tx3");
    lane.write(&[tx3], Save::Disk).expect("l tx3");
    let rows3 = collect_rows(&oracle).expect("oracle rows3");
    drop(lane);

    // Cuts span Lane::create onward, so must_have_lsn is 0 and absent dir initializes empty lane.
    let expected = ExpectedState {
        must_have_lsn: Lsn(0),
        max_seen_lsn: Lsn(3),
        rows_by_lsn: vec![
            (Lsn(0), rows0),
            (Lsn(1), rows1),
            (Lsn(2), rows2),
            (Lsn(3), rows3),
        ],
    };
    let pc_cfg = PowerCutConfig {
        seed: 99,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 24,
        random_subsets: 0,
        second_cut: true,
    };
    let pc_rep = run_power_cuts(
        &disk.trace(),
        &root,
        &expected,
        pc_cfg,
        &|dir, d, e| {
            let opened = if d.exists(dir).unwrap_or(false) {
                Lane::open(dir, opts, as_dyn_disk(&d), simple_reader())
            } else {
                Lane::create(dir, opts, as_dyn_disk(&d), simple_reader())
            };
            match opened {
                Ok(l) => check_store_matches_expected(l, e),
                Err(err) => OpenOutcome::Refused(err),
            }
        },
        &|store, cur| follow_up_tx(store, cur, b"fu", b"fv"),
    )
    .expect("run_power_cuts");
    assert!(pc_rep.states_tested > 0, "{pc_rep:?}");
    assert_eq!(pc_rep.clean, pc_rep.states_tested, "{pc_rep:?}");
    assert_eq!(pc_rep.silent_losses, 0, "{pc_rep:?}");
    assert_eq!(pc_rep.refused_healthy, 0, "{pc_rep:?}");
    assert_eq!(pc_rep.panics, 0, "{pc_rep:?}");
}

#[test]
fn local_failed_flush_sweep_lane() {
    let opts = lane_opts();
    let ftx1 = put_tx(1, b"a", b"one");
    let ftx2 = put_tx(2, b"b", b"two");
    let ff_cfg = PowerCutConfig {
        seed: 101,
        order: DiskOrder::StrictFlushedOnly,
        tear: TearGranularity::WholeOp,
        stride: 8,
        random_subsets: 0,
        second_cut: false,
    };
    let in_create = Arc::new(AtomicBool::new(true));
    let ic_cls = Arc::clone(&in_create);
    let ic_wl = Arc::clone(&in_create);
    let ff_rep = sweep_failed_flushes(
        &[FaultKind::SyncData, FaultKind::SyncDir],
        KernelWriteModel::KeepUnwrittenReadable,
        ff_cfg,
        &|site| {
            if ic_cls.load(Ordering::Relaxed) {
                ExpectedFaultBehavior::IoOrDamaged
            } else if site.path.file_name() == Some(std::ffi::OsStr::new("reached"))
                || site.path.to_string_lossy().contains("tables")
            {
                ExpectedFaultBehavior::OkThenStopped
            } else {
                ExpectedFaultBehavior::MaybeSavedThenStopped
            }
        },
        &|d| {
            let r = PathBuf::from("lane");
            ic_wl.store(true, Ordering::Relaxed);
            let lane = match Lane::create(&r, opts, as_dyn_disk(&d), simple_reader()) {
                Ok(l) => l,
                Err(e) => {
                    return WorkloadOutcome {
                        source_root: r,
                        store: None,
                        expected: expected_empty(),
                        call_result: Err(e),
                    };
                }
            };
            ic_wl.store(false, Ordering::Relaxed);
            let frows1 = vec![(Table::Row, b"a".to_vec(), val(1, b"one"))];
            if let Err(e) = lane.write(std::slice::from_ref(&ftx1), Save::Disk) {
                return WorkloadOutcome {
                    source_root: r,
                    store: Some(lane),
                    expected: ExpectedState {
                        must_have_lsn: Lsn(0),
                        max_seen_lsn: Lsn(1),
                        rows_by_lsn: vec![(Lsn(0), Vec::new()), (Lsn(1), frows1)],
                    },
                    call_result: Err(e),
                };
            }
            let frows2 = vec![
                (Table::Row, b"a".to_vec(), val(1, b"one")),
                (Table::Row, b"b".to_vec(), val(2, b"two")),
            ];
            let res = lane.write(std::slice::from_ref(&ftx2), Save::Disk);
            WorkloadOutcome {
                source_root: r,
                store: Some(lane),
                expected: ExpectedState {
                    must_have_lsn: Lsn(1),
                    max_seen_lsn: Lsn(2),
                    rows_by_lsn: vec![(Lsn(1), frows1), (Lsn(2), frows2)],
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
        &|store, cur| follow_up_tx(store, cur, b"fu", b"v"),
    )
    .expect("sweep_failed_flushes");
    assert!(ff_rep.runs_tested > 0, "{ff_rep:?}");
    assert_eq!(ff_rep.silent_losses, 0, "{ff_rep:?}");
    assert_eq!(ff_rep.refused_healthy, 0, "{ff_rep:?}");
    assert_eq!(ff_rep.panics, 0, "{ff_rep:?}");
}

struct NoSyncFile(Arc<dyn DiskFile>);

impl DiskFile for NoSyncFile {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), StoreError> {
        self.0.read_exact_at(offset, buf)
    }

    fn write_all_at(&self, offset: u64, buf: &[u8]) -> Result<(), StoreError> {
        self.0.write_all_at(offset, buf)
    }

    fn file_len(&self) -> Result<u64, StoreError> {
        self.0.file_len()
    }

    fn set_len(&self, len: u64) -> Result<(), StoreError> {
        self.0.set_len(len)
    }

    fn sync_all(&self) -> Result<(), StoreError> {
        Ok(())
    }

    fn sync_data(&self) -> Result<(), StoreError> {
        Ok(())
    }

    fn try_lock_exclusive(&self) -> Result<(), StoreError> {
        self.0.try_lock_exclusive()
    }
}

struct NoSyncDisk(OsDisk);

impl Disk for NoSyncDisk {
    fn open_file(&self, path: &Path, mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError> {
        let inner = self.0.open_file(path, mode)?;
        Ok(Arc::new(NoSyncFile(inner)))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        self.0.create_dir_all(path)
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<String>, StoreError> {
        self.0.read_dir(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        self.0.rename(from, to)
    }

    fn remove_file(&self, path: &Path) -> Result<(), StoreError> {
        self.0.remove_file(path)
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        self.0.remove_dir_all(path)
    }

    fn exists(&self, path: &Path) -> Result<bool, StoreError> {
        self.0.exists(path)
    }

    fn sync_dir(&self, _path: &Path) -> Result<(), StoreError> {
        Ok(())
    }

    fn random_seed(&self) -> Result<u64, StoreError> {
        self.0.random_seed()
    }
}

fn no_sync_disk() -> Arc<dyn Disk> {
    Arc::new(NoSyncDisk(OsDisk::new()))
}

#[test]
fn local_damage_sweeps_closed_and_open_lane() {
    let opts = lane_opts();
    let tmp = TempDir::new("lane_dmg");
    let lane_dir = tmp.path().join("lane");
    let lane_exp = create_closed_lane_dir(&lane_dir);

    let closed_rep = sweep_damage(
        &lane_dir,
        &lane_exp,
        damage_cfg(16_384, 2, true, true),
        &[DamageKind::BitFlip, DamageKind::TruncateTail],
        &[],
        &|dir, _, exp| {
            let Ok(l) = Lane::open(dir, opts, no_sync_disk(), simple_reader()) else {
                return DamageOutcome::Rejected;
            };
            let ok = l.newest() == Lsn(2)
                && collect_rows(&*l).ok().as_ref() == Some(&exp.rows_by_lsn[0].1);
            let _ = l.close();
            if ok {
                DamageOutcome::Clean
            } else {
                DamageOutcome::SilentLoss
            }
        },
    );
    let Ok(cr) = closed_rep else {
        panic!("expected Ok closed lane damage report, got {closed_rep:?}");
    };
    assert!(cr.cases_tested > 0, "{cr:?}");
    assert_eq!(cr.silent_losses, 0, "{cr:?}");
    assert_eq!(cr.refused_healthy, 0, "{cr:?}");
    assert_eq!(cr.panics, 0, "{cr:?}");
    assert_damage_sums(&cr);

    let open_rep = sweep_damage_while_open(
        &lane_dir,
        &lane_exp,
        damage_cfg(16_384, 2, true, true),
        &[DamageKind::BitFlip],
        &[],
        &|dir| Lane::open(dir, opts, no_sync_disk(), simple_reader()).map(coerce_store),
        &|store, _, exp| {
            let Ok(rows) = collect_rows(store) else {
                return DamageOutcome::Rejected;
            };
            if rows != exp.rows_by_lsn[0].1 {
                return DamageOutcome::SilentLoss;
            }
            match collect_log_lsns(store) {
                Ok(lsns) if lsns == vec![Lsn(1), Lsn(2)] => DamageOutcome::Clean,
                Ok(_) => DamageOutcome::SilentLoss,
                Err(_) => DamageOutcome::Rejected,
            }
        },
    );
    let Ok(or) = open_rep else {
        panic!("expected Ok open lane damage report, got {open_rep:?}");
    };
    assert!(or.cases_tested > 0, "{or:?}");
    assert_eq!(or.silent_losses, 0, "{or:?}");
    assert_eq!(or.refused_healthy, 0, "{or:?}");
    assert_eq!(or.panics, 0, "{or:?}");
    assert_damage_sums(&or);
}

// ---------------------------------------------------------------------------
// 11. tools/power-cut/dm-flakey.sh checks
// ---------------------------------------------------------------------------

fn assert_dm_flakey_exit_2(script: &Path, args: &[&str]) {
    let out = Command::new(script)
        .args(args)
        .output()
        .expect("run dm-flakey.sh");
    assert_eq!(
        out.status.code(),
        Some(2),
        "expected exit 2 for args {args:?}, got {:?}",
        out.status
    );
}

#[test]
fn dm_flakey_script_permissions_syntax_and_arg_validation() {
    let script = dm_flakey_path();
    let meta = fs::metadata(&script).expect("dm-flakey.sh metadata");
    assert_ne!(
        meta.permissions().mode() & 0o111,
        0,
        "dm-flakey.sh must be executable"
    );

    let syntax = Command::new("sh")
        .arg("-n")
        .arg(&script)
        .status()
        .expect("run sh -n");
    assert!(syntax.success(), "sh -n failed: {syntax:?}");

    let body = fs::read_to_string(&script).expect("read dm-flakey.sh");
    for needle in ["--noflush", "--retry", "HUP", "INT", "TERM", "dd"] {
        assert!(body.contains(needle), "dm-flakey.sh missing {needle:?}");
    }

    assert_dm_flakey_exit_2(&script, &["--help"]);
    assert_dm_flakey_exit_2(&script, &[]);
    assert_dm_flakey_exit_2(&script, &["--unknown"]);
    assert_dm_flakey_exit_2(
        &script,
        &[
            "--fs",
            "ext4",
            "--image-mb",
            "64",
            "--work-dir",
            "w",
            "--workload",
            "true",
        ],
    );
    assert_dm_flakey_exit_2(
        &script,
        &[
            "--fs",
            "btrfs",
            "--image-mb",
            "64",
            "--work-dir",
            "w",
            "--workload",
            "true",
            "--verify",
            "true",
        ],
    );
    for bad_mb in ["0", "00", "08", "abc", "999999999999999999"] {
        assert_dm_flakey_exit_2(
            &script,
            &[
                "--fs",
                "ext4",
                "--image-mb",
                bad_mb,
                "--work-dir",
                "w",
                "--workload",
                "true",
                "--verify",
                "true",
            ],
        );
    }

    // Valid args exit 2 when not root or missing Linux dmsetup/losetup tools.
    for fs_name in ["ext4", "xfs"] {
        assert_dm_flakey_exit_2(
            &script,
            &[
                "--fs",
                fs_name,
                "--image-mb",
                "64",
                "--work-dir",
                "unused-work-dir",
                "--workload",
                "true",
                "--verify",
                "true",
            ],
        );
    }
}
