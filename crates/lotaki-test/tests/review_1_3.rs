//! Red-to-green regression tests for Piece 1.3 Round 1 review findings.

use lotaki_store::log::{
    BLOCK_BYTES, GROUP_HEADER_BYTES, GroupKind, GroupSpec, LaneManifest, LogHeader, ReachedBlock,
    decode_group, decode_lane_manifest, decode_log_header, decode_reached, encode_filling,
    encode_group, encode_lane_manifest, encode_reached, segment_filename,
};
use lotaki_store::{
    Change, Disk, DiskFile, Expect, Kind, Lane, LaneOptions, Lsn, OpenMode, OsDisk, Reader, Save,
    Store, StoreError, Table, Transaction, Value,
};
use lotaki_test::store::{Simple, records};
use std::collections::{BTreeMap, HashMap};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TEST_DB_ID: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const OTHER_DB_ID: [u8; 16] = [9; 16];
const TEST_LANE_ID: u32 = 4;
const SMALL_SEG: u64 = 4_096;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    File(u64),
    Dir,
}

#[derive(Clone)]
struct Inode {
    bytes: Vec<u8>,
    locked_by: Option<u64>,
}

struct State {
    next_inode: u64,
    next_handle: u64,
    next_seed: u64,
    inodes: HashMap<u64, Inode>,
    dirs: HashMap<PathBuf, BTreeMap<String, Entry>>,
    fail_open: Option<(String, String)>,
    fail_write_on: Option<String>,
    fail_sync_data_on: Option<String>,
    persist_only_range_on_sync_fail: Option<(PathBuf, usize, usize)>,
}

impl State {
    fn new() -> Self {
        let mut dirs = HashMap::new();
        dirs.insert(PathBuf::from("."), BTreeMap::new());
        dirs.insert(PathBuf::from("/"), BTreeMap::new());
        Self {
            next_inode: 1,
            next_handle: 1,
            next_seed: 0x9E37_79B9_7F4A_7C15,
            inodes: HashMap::new(),
            dirs,
            fail_open: None,
            fail_write_on: None,
            fail_sync_data_on: None,
            persist_only_range_on_sync_fail: None,
        }
    }

    fn ensure_dir(&mut self, path: &Path) {
        let norm = normalize(path);
        if norm == Path::new(".") || norm == Path::new("/") {
            return;
        }
        let mut cur = if norm.is_absolute() {
            PathBuf::from("/")
        } else {
            PathBuf::from(".")
        };
        for comp in norm.components() {
            let Component::Normal(part) = comp else {
                continue;
            };
            let name = part.to_string_lossy().into_owned();
            let next = join_norm(&cur, &name);
            self.dirs.entry(cur).or_default().insert(name, Entry::Dir);
            self.dirs.entry(next.clone()).or_default();
            cur = next;
        }
    }

    fn entry(&self, path: &Path) -> Option<Entry> {
        let norm = normalize(path);
        if norm == Path::new(".") || norm == Path::new("/") {
            return Some(Entry::Dir);
        }
        let (parent, name) = split_parent(&norm)?;
        self.dirs.get(&parent)?.get(&name).copied()
    }
}

struct DualDisk {
    synced: Mutex<State>,
    live: Mutex<State>,
}

impl DualDisk {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            synced: Mutex::new(State::new()),
            live: Mutex::new(State::new()),
        })
    }

    fn write_synced(&self, path: &Path, bytes: Vec<u8>) {
        let norm = normalize(path);
        let (parent, name) = split_parent(&norm).expect("parent");
        let mut live = self.live.lock().expect("live");
        let mut synced = self.synced.lock().expect("synced");
        let id = if let Some(Entry::File(id)) = live.entry(&norm) {
            live.inodes
                .get_mut(&id)
                .expect("inode")
                .bytes
                .clone_from(&bytes);
            id
        } else {
            live.ensure_dir(&parent);
            let id = live.next_inode;
            live.next_inode += 1;
            live.inodes.insert(
                id,
                Inode {
                    bytes: bytes.clone(),
                    locked_by: None,
                },
            );
            live.dirs
                .entry(parent.clone())
                .or_default()
                .insert(name.clone(), Entry::File(id));
            id
        };
        synced.ensure_dir(&parent);
        synced.next_inode = synced.next_inode.max(id + 1);
        synced.inodes.insert(
            id,
            Inode {
                bytes,
                locked_by: None,
            },
        );
        synced
            .dirs
            .entry(parent)
            .or_default()
            .insert(name, Entry::File(id));
    }

    fn read_live(&self, path: &Path) -> Vec<u8> {
        let live = self.live.lock().expect("live");
        let Some(Entry::File(id)) = live.entry(path) else {
            panic!("missing {}", path.display());
        };
        live.inodes[&id].bytes.clone()
    }

    fn remove_synced(&self, path: &Path) {
        let norm = normalize(path);
        let (parent, name) = split_parent(&norm).expect("parent");
        if let Some(d) = self.live.lock().expect("live").dirs.get_mut(&parent) {
            d.remove(&name);
        }
        if let Some(d) = self.synced.lock().expect("synced").dirs.get_mut(&parent) {
            d.remove(&name);
        }
    }

    fn fail_next_open(&self, filename: &str, msg: &str) {
        self.live.lock().expect("live").fail_open = Some((filename.to_owned(), msg.to_owned()));
    }

    fn fail_next_write_on(&self, filename: &str) {
        self.live.lock().expect("live").fail_write_on = Some(filename.to_owned());
    }

    fn fail_next_sync_data_reordered(&self, seg_path: &Path, start: usize, end: usize) {
        let mut live = self.live.lock().expect("live");
        live.fail_sync_data_on = Some(normalize(seg_path).to_string_lossy().into_owned());
        live.persist_only_range_on_sync_fail = Some((normalize(seg_path), start, end));
    }

    fn power_cut(&self) {
        let synced = self.synced.lock().expect("synced");
        let mut live = self.live.lock().expect("live");
        live.inodes.clone_from(&synced.inodes);
        live.dirs.clone_from(&synced.dirs);
        live.next_inode = live.next_inode.max(synced.next_inode);
        live.fail_open = None;
        live.fail_sync_data_on = None;
        live.persist_only_range_on_sync_fail = None;
    }

    fn sync_file_id(&self, inode_id: u64) {
        let live = self.live.lock().expect("live");
        let bytes = live.inodes[&inode_id].bytes.clone();
        drop(live);
        let mut synced = self.synced.lock().expect("synced");
        synced.next_inode = synced.next_inode.max(inode_id + 1);
        synced
            .inodes
            .entry(inode_id)
            .and_modify(|i| i.bytes.clone_from(&bytes))
            .or_insert(Inode {
                bytes,
                locked_by: None,
            });
    }

    fn sync_dir_snapshot(&self, path: &Path) {
        let norm = normalize(path);
        let live = self.live.lock().expect("live");
        let entries = live.dirs.get(&norm).cloned();
        let moved: Vec<(PathBuf, BTreeMap<String, Entry>)> = if let Some(ref es) = entries {
            let mut out = Vec::new();
            for (name, e) in es {
                if *e == Entry::Dir {
                    let sub = join_norm(&norm, name);
                    for (k, v) in &live.dirs {
                        if (*k == sub || k.starts_with(&sub)) && !out.iter().any(|(p, _)| p == k) {
                            out.push((k.clone(), v.clone()));
                        }
                    }
                }
            }
            out
        } else {
            Vec::new()
        };
        drop(live);
        if let Some(entries) = entries {
            let mut synced = self.synced.lock().expect("synced");
            synced.ensure_dir(&norm);
            synced.dirs.insert(norm, entries);
            for (k, v) in moved {
                synced.dirs.entry(k).or_insert(v);
            }
        }
    }
}

struct DualFile {
    disk: Arc<DualDisk>,
    path: PathBuf,
    inode_id: u64,
    handle_id: u64,
}

impl Drop for DualFile {
    fn drop(&mut self) {
        if let Ok(mut live) = self.disk.live.lock()
            && let Some(inode) = live.inodes.get_mut(&self.inode_id)
            && inode.locked_by == Some(self.handle_id)
        {
            inode.locked_by = None;
        }
    }
}

impl DiskFile for DualFile {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), StoreError> {
        let live = self.disk.live.lock().expect("live");
        let start = usize::try_from(offset).map_err(|_| StoreError::Io("overflow".to_owned()))?;
        let end = start + buf.len();
        let slice = live.inodes[&self.inode_id]
            .bytes
            .get(start..end)
            .ok_or_else(|| StoreError::Io("eof".to_owned()))?;
        buf.copy_from_slice(slice);
        Ok(())
    }

    fn write_all_at(&self, offset: u64, buf: &[u8]) -> Result<(), StoreError> {
        let mut live = self.disk.live.lock().expect("live");
        if let Some(want) = live.fail_write_on.as_ref()
            && self.path.file_name().and_then(|n| n.to_str()) == Some(want.as_str())
        {
            live.fail_write_on = None;
            return Err(StoreError::Io("injected write error".to_owned()));
        }
        let inode = live.inodes.get_mut(&self.inode_id).expect("inode");
        let start = usize::try_from(offset).map_err(|_| StoreError::Io("overflow".to_owned()))?;
        let end = start + buf.len();
        if end > inode.bytes.len() {
            inode.bytes.resize(end, 0);
        }
        inode.bytes[start..end].copy_from_slice(buf);
        Ok(())
    }

    fn file_len(&self) -> Result<u64, StoreError> {
        let live = self.disk.live.lock().expect("live");
        u64::try_from(live.inodes[&self.inode_id].bytes.len())
            .map_err(|_| StoreError::Io("overflow".to_owned()))
    }

    fn set_len(&self, len: u64) -> Result<(), StoreError> {
        let mut live = self.disk.live.lock().expect("live");
        let n = usize::try_from(len).map_err(|_| StoreError::Io("overflow".to_owned()))?;
        live.inodes
            .get_mut(&self.inode_id)
            .expect("inode")
            .bytes
            .resize(n, 0);
        Ok(())
    }

    fn sync_all(&self) -> Result<(), StoreError> {
        self.disk.sync_file_id(self.inode_id);
        Ok(())
    }

    fn sync_data(&self) -> Result<(), StoreError> {
        let key = normalize(&self.path).to_string_lossy().into_owned();
        let mut live = self.disk.live.lock().expect("live");
        if live.fail_sync_data_on.as_deref() == Some(key.as_str()) {
            live.fail_sync_data_on = None;
            let reorder = live.persist_only_range_on_sync_fail.take();
            let live_bytes = live.inodes[&self.inode_id].bytes.clone();
            drop(live);
            if let Some((_, start, end)) = reorder
                && live_bytes.len() >= end
            {
                let mut synced = self.disk.synced.lock().expect("synced");
                let inode = synced.inodes.entry(self.inode_id).or_insert(Inode {
                    bytes: vec![0u8; end],
                    locked_by: None,
                });
                if inode.bytes.len() < end {
                    inode.bytes.resize(end, 0);
                }
                inode.bytes[start..end].copy_from_slice(&live_bytes[start..end]);
            }
            return Err(StoreError::Io("reordered power cut".to_owned()));
        }
        drop(live);
        self.disk.sync_file_id(self.inode_id);
        Ok(())
    }

    fn try_lock_exclusive(&self) -> Result<(), StoreError> {
        let mut live = self.disk.live.lock().expect("live");
        let inode = live.inodes.get_mut(&self.inode_id).expect("inode");
        match inode.locked_by {
            None => {
                inode.locked_by = Some(self.handle_id);
                Ok(())
            }
            Some(id) if id == self.handle_id => Ok(()),
            Some(_) => Err(StoreError::Io("locked".to_owned())),
        }
    }
}

struct DualDiskHandle(Arc<DualDisk>);

impl Disk for DualDiskHandle {
    fn open_file(&self, path: &Path, mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError> {
        let norm = normalize(path);
        let mut live = self.0.live.lock().expect("live");
        if let Some((want, msg)) = live.fail_open.as_ref()
            && norm.file_name().and_then(|n| n.to_str()) == Some(want.as_str())
        {
            let msg = msg.clone();
            live.fail_open = None;
            return Err(StoreError::Io(msg));
        }
        let (parent, name) = split_parent(&norm).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let existing = live
            .dirs
            .get(&parent)
            .ok_or_else(|| StoreError::Io("no parent".to_owned()))?
            .get(&name)
            .copied();
        let inode_id = match (mode, existing) {
            (
                OpenMode::Read | OpenMode::ReadWrite | OpenMode::OpenOrCreate,
                Some(Entry::File(id)),
            ) => id,
            (OpenMode::CreateTruncate, Some(Entry::File(id))) => {
                live.inodes.get_mut(&id).expect("inode").bytes.clear();
                id
            }
            (OpenMode::CreateNew, Some(_)) => return Err(StoreError::Io("exists".to_owned())),
            (OpenMode::Read | OpenMode::ReadWrite, None) => {
                return Err(StoreError::Io("missing".to_owned()));
            }
            (_, None) => {
                let id = live.next_inode;
                live.next_inode += 1;
                live.inodes.insert(
                    id,
                    Inode {
                        bytes: Vec::new(),
                        locked_by: None,
                    },
                );
                live.dirs
                    .entry(parent)
                    .or_default()
                    .insert(name, Entry::File(id));
                id
            }
            (_, Some(Entry::Dir)) => return Err(StoreError::Io("is dir".to_owned())),
        };
        let handle_id = live.next_handle;
        live.next_handle += 1;
        Ok(Arc::new(DualFile {
            disk: Arc::clone(&self.0),
            path: norm,
            inode_id,
            handle_id,
        }))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        self.0.live.lock().expect("live").ensure_dir(path);
        Ok(())
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<String>, StoreError> {
        let norm = normalize(path);
        let live = self.0.live.lock().expect("live");
        let dir = live
            .dirs
            .get(&norm)
            .ok_or_else(|| StoreError::Io("no dir".to_owned()))?;
        Ok(dir.keys().cloned().collect())
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        let nf = normalize(from);
        let nt = normalize(to);
        let mut live = self.0.live.lock().expect("live");
        let (fp, fn_) = split_parent(&nf).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let (tp, tn) = split_parent(&nt).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let entry = live
            .dirs
            .get_mut(&fp)
            .and_then(|d| d.remove(&fn_))
            .ok_or_else(|| StoreError::Io("missing".to_owned()))?;
        if entry == Entry::Dir {
            let keys: Vec<PathBuf> = live
                .dirs
                .keys()
                .filter(|k| *k == &nf || k.starts_with(&nf))
                .cloned()
                .collect();
            let mut moved = Vec::new();
            for k in keys {
                if let Some(v) = live.dirs.remove(&k) {
                    let rel = k.strip_prefix(&nf).unwrap_or_else(|_| Path::new(""));
                    let nk = if rel.as_os_str().is_empty() {
                        nt.clone()
                    } else {
                        nt.join(rel)
                    };
                    moved.push((nk, v));
                }
            }
            for (k, v) in moved {
                live.dirs.insert(k, v);
            }
        }
        live.dirs
            .get_mut(&tp)
            .ok_or_else(|| StoreError::Io("no parent".to_owned()))?
            .insert(tn, entry);
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize(path);
        let mut live = self.0.live.lock().expect("live");
        let (p, n) = split_parent(&norm).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let _ = live
            .dirs
            .get_mut(&p)
            .and_then(|d| d.remove(&n))
            .ok_or_else(|| StoreError::Io("missing".to_owned()))?;
        Ok(())
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize(path);
        let mut live = self.0.live.lock().expect("live");
        let (p, n) = split_parent(&norm).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        if let Some(d) = live.dirs.get_mut(&p) {
            d.remove(&n);
        }
        let keys: Vec<PathBuf> = live
            .dirs
            .keys()
            .filter(|k| *k == &norm || k.starts_with(&norm))
            .cloned()
            .collect();
        for k in keys {
            live.dirs.remove(&k);
        }
        Ok(())
    }

    fn exists(&self, path: &Path) -> Result<bool, StoreError> {
        Ok(self.0.live.lock().expect("live").entry(path).is_some())
    }

    fn sync_dir(&self, path: &Path) -> Result<(), StoreError> {
        self.0.sync_dir_snapshot(path);
        Ok(())
    }

    fn random_seed(&self) -> Result<u64, StoreError> {
        let mut live = self.0.live.lock().expect("live");
        let mut x = live.next_seed;
        live.next_seed = live.next_seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        Ok(x.max(1))
    }
}

fn as_disk(disk: &Arc<DualDisk>) -> Arc<dyn Disk> {
    Arc::new(DualDiskHandle(Arc::clone(disk)))
}

fn normalize(path: &Path) -> PathBuf {
    let mut parts: Vec<String> = Vec::new();
    let mut abs = false;
    for c in path.components() {
        match c {
            Component::RootDir => {
                abs = true;
                parts.clear();
            }
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = parts.pop();
            }
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::Prefix(p) => parts.push(p.as_os_str().to_string_lossy().into_owned()),
        }
    }
    if abs {
        let mut out = PathBuf::from("/");
        for p in parts {
            out.push(p);
        }
        out
    } else if parts.is_empty() {
        PathBuf::from(".")
    } else {
        let mut out = PathBuf::new();
        for p in parts {
            out.push(p);
        }
        out
    }
}

fn join_norm(parent: &Path, name: &str) -> PathBuf {
    if parent == Path::new(".") {
        PathBuf::from(name)
    } else {
        parent.join(name)
    }
}

fn split_parent(norm: &Path) -> Option<(PathBuf, String)> {
    let name = norm.file_name()?.to_string_lossy().into_owned();
    let parent = match norm.parent() {
        None => PathBuf::from("."),
        Some(p) if p.as_os_str().is_empty() => PathBuf::from("."),
        Some(p) => p.to_path_buf(),
    };
    Some((parent, name))
}

fn opts(max_segment_bytes: u64) -> LaneOptions {
    LaneOptions {
        db_id: TEST_DB_ID,
        lane_id: TEST_LANE_ID,
        max_segment_bytes,
        max_group_bytes: 64 * 1024 * 1024,
        reach_interval: Duration::from_secs(1),
        spare_bytes: 0,
    }
}

fn reader() -> Arc<dyn Reader> {
    Arc::new(Simple)
}

fn row_tx(lsn: u64, tenant: u64, key: &[u8], val: &[u8]) -> Transaction {
    let changes = vec![Change::Put {
        table: Table::Row,
        key: key.to_vec(),
        expect: Expect::Any,
        value: Value {
            kind: Kind::Ordinary,
            lsn: Lsn(lsn),
            older: None,
            contents: val.to_vec(),
        },
    }];
    Transaction {
        lsn: Lsn(lsn),
        tenants: vec![tenant],
        records: records(&[tenant], &changes),
        changes,
    }
}

fn read_manifest(disk: &DualDisk, path: &Path, name: &str) -> LaneManifest {
    decode_lane_manifest(&disk.read_live(&path.join(name))).expect("manifest")
}

fn write_manifest(disk: &DualDisk, path: &Path, name: &str, m: &LaneManifest) {
    let bytes = encode_lane_manifest(m).expect("encode manifest");
    disk.write_synced(&path.join(name), bytes);
}

fn read_seg_hdr(disk: &DualDisk, path: &Path, num: u64) -> LogHeader {
    let seg = disk.read_live(&path.join(segment_filename(num)));
    let hdr: [u8; BLOCK_BYTES] = seg[..BLOCK_BYTES].try_into().expect("hdr");
    decode_log_header(&hdr).expect("decode hdr")
}

fn read_reached(disk: &DualDisk, path: &Path) -> (ReachedBlock, ReachedBlock) {
    let b = disk.read_live(&path.join("reached"));
    let a: [u8; BLOCK_BYTES] = b[..BLOCK_BYTES].try_into().expect("r0");
    let c: [u8; BLOCK_BYTES] = b[BLOCK_BYTES..2 * BLOCK_BYTES].try_into().expect("r1");
    (
        decode_reached(&a).expect("ra"),
        decode_reached(&c).expect("rb"),
    )
}

fn write_reached(disk: &DualDisk, path: &Path, a: &ReachedBlock, b: &ReachedBlock) {
    let mut out = Vec::with_capacity(2 * BLOCK_BYTES);
    out.extend_from_slice(&encode_reached(a));
    out.extend_from_slice(&encode_reached(b));
    disk.write_synced(&path.join("reached"), out);
}

fn assert_damaged_contains(res: Result<Arc<Lane>, StoreError>, needles: &[&str]) {
    let msg = match res {
        Err(StoreError::Damaged(m)) => m,
        Err(other) => panic!("expected Damaged, got {other:?}"),
        Ok(_) => panic!("expected Damaged, got Ok"),
    };
    for n in needles {
        assert!(msg.contains(n), "expected {n:?} in {msg:?}");
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "lotaki_r13_{prefix}_{}_{nanos}_{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp");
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

#[test]
fn s1_load_manifest_propagates_io_without_stale_fallback() {
    // 1a. lane.b missing, lane.a fails with Io -> StoreError::Io (not Damaged).
    let d1 = DualDisk::new();
    let p1 = PathBuf::from("s1a");
    let l1 = Lane::create(&p1, opts(64 * 1024 * 1024), as_disk(&d1), reader()).expect("create");
    l1.close().expect("close");
    d1.remove_synced(&p1.join("lane.b"));
    d1.fail_next_open("lane.a", "EACCES permission denied");
    let err = Lane::open(&p1, opts(64 * 1024 * 1024), as_disk(&d1), reader())
        .err()
        .expect("must fail");
    assert_eq!(err, StoreError::Io("EACCES permission denied".to_owned()));

    // 1b. lane.a newer with tx 2 in seg 2, lane.b stale with only seg 1, lane.a fails with Io.
    // Must return Io rather than falling back to stale lane.b and losing tx 2.
    let d2 = DualDisk::new();
    let p2 = PathBuf::from("s1b");
    let l2 = Lane::create(&p2, opts(SMALL_SEG), as_disk(&d2), reader()).expect("create");
    l2.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    let stale_b = read_manifest(&d2, &p2, "lane.b");
    l2.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk)
        .expect("tx 2");
    l2.close().expect("close");
    write_manifest(&d2, &p2, "lane.b", &stale_b);
    d2.fail_next_open("lane.a", "EIO read error");
    let err2 = Lane::open(&p2, opts(SMALL_SEG), as_disk(&d2), reader())
        .err()
        .expect("must fail");
    assert_eq!(err2, StoreError::Io("EIO read error".to_owned()));

    // 1c. lane.b corrupt (Damaged) still falls back to valid lane.a.
    d2.write_synced(&p2.join("lane.b"), b"corrupt".to_vec());
    let ok = Lane::open(&p2, opts(SMALL_SEG), as_disk(&d2), reader()).expect("fallback on damaged");
    assert_eq!(ok.newest(), Lsn(2));
    ok.close().expect("close");
}

#[test]
fn s2_full_log_iter_detects_corrupted_flushed_tx() {
    let d = DualDisk::new();
    let p = PathBuf::from("s2");
    let lane = Lane::create(&p, opts(64 * 1024 * 1024), as_disk(&d), reader()).expect("create");
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    let seg_path = p.join(segment_filename(1));
    let orig = d.read_live(&seg_path);
    let hdr = read_seg_hdr(&d, &p, 1);
    let tx1 = decode_group(&orig[BLOCK_BYTES..], hdr.seed, TEST_LANE_ID).expect("tx 1");
    let tx2_off = (BLOCK_BYTES + tx1.wire_len).next_multiple_of(BLOCK_BYTES);

    // Corrupt tx 1: log() must return Err(Damaged), not silently yield [].
    let mut bad1 = orig.clone();
    bad1[BLOCK_BYTES + 20] ^= 0xFF;
    d.write_synced(&seg_path, bad1);
    let res1: Result<Vec<_>, _> = lane.log(Lsn(0)).expect("log").collect();
    assert!(
        matches!(res1, Err(StoreError::Damaged(_))),
        "corrupt tx 1 must fail log(), got {res1:?}"
    );

    // Corrupt tx 2: log() must return Err(Damaged).
    let mut bad2 = orig.clone();
    bad2[tx2_off + 20] ^= 0xFF;
    d.write_synced(&seg_path, bad2);
    let res2: Result<Vec<_>, _> = lane.log(Lsn(0)).expect("log").collect();
    assert!(
        matches!(res2, Err(StoreError::Damaged(_))),
        "corrupt tx 2 must fail log(), got {res2:?}"
    );

    // Restore flushed txs and append partial Save::Soon tail past snap.flushed -> Ok([1, 2]).
    d.write_synced(&seg_path, orig);
    let mut with_tail = d.read_live(&seg_path);
    with_tail.extend_from_slice(&[0xA7, 0x4C, 0x47, 0x72, 0x05, 0x00]);
    d.write_synced(&seg_path, with_tail);
    let ok: Vec<u64> = lane
        .log(Lsn(0))
        .expect("log")
        .map(|r| r.expect("entry").lsn.0)
        .collect();
    assert_eq!(ok, vec![1, 2]);
    lane.close().expect("close");

    // Header-only final segment after rotation must still pass log().
    let d2 = DualDisk::new();
    let p2 = PathBuf::from("s2_hdr_only");
    let l2 = Lane::create(&p2, opts(SMALL_SEG), as_disk(&d2), reader()).expect("create");
    l2.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1 rotates to header-only seg 2");
    assert_eq!(read_manifest(&d2, &p2, "lane.a").logs.len(), 2);
    let ok2: Vec<u64> = l2
        .log(Lsn(0))
        .expect("log")
        .map(|r| r.expect("entry").lsn.0)
        .collect();
    assert_eq!(ok2, vec![1]);
    l2.close().expect("close");
}

#[test]
fn s4_close_syncs_pending_soon_before_writing_quiet() {
    let d = DualDisk::new();
    let p = PathBuf::from("s4");
    let lane = Lane::create(&p, opts(64 * 1024 * 1024), as_disk(&d), reader()).expect("create");
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Soon)
        .expect("tx 1 soon");
    let seg_path = p.join(segment_filename(1));
    // Simulate OS persisting [8192..12288] (Quiet) before [4096..8192] (tx 1 + Filling).
    d.fail_next_sync_data_reordered(&seg_path, 2 * BLOCK_BYTES, 3 * BLOCK_BYTES);
    let err = lane.close();
    assert!(err.is_err(), "close must fail on simulated sync failure");
    d.power_cut();

    let reopened = Lane::open(&p, opts(64 * 1024 * 1024), as_disk(&d), reader())
        .expect("lane must still open after reordered power cut in close()");
    assert_eq!(reopened.newest(), Lsn(0));
    reopened.close().expect("close");

    // Also test a valid Quiet frame immediately following a damaged Filling frame.
    let dq = DualDisk::new();
    let pq = PathBuf::from("s4_quiet_after_fill");
    let lq = Lane::create(&pq, opts(64 * 1024 * 1024), as_disk(&dq), reader()).expect("c");
    lq.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lq.close().expect("close");
    let hdr_q = read_seg_hdr(&dq, &pq, 1);
    let mut seg_q = dq.read_live(&pq.join(segment_filename(1)));
    let fill_off = BLOCK_BYTES
        + decode_group(&seg_q[BLOCK_BYTES..], hdr_q.seed, TEST_LANE_ID)
            .expect("tx 1")
            .wire_len;
    seg_q[fill_off + 10] ^= 0xFF;
    dq.write_synced(&pq.join(segment_filename(1)), seg_q);
    let ok_q = Lane::open(&pq, opts(64 * 1024 * 1024), as_disk(&dq), reader())
        .expect("valid Quiet after damaged Filling succeeds");
    assert_eq!(ok_q.newest(), Lsn(1));
    ok_q.close().expect("close");

    // Happy-path close() with an unflushed Save::Soon write flushes it (Filling + aligned Quiet).
    let dh = DualDisk::new();
    let ph = PathBuf::from("s4_happy_soon");
    let lh = Lane::create(&ph, opts(64 * 1024 * 1024), as_disk(&dh), reader()).expect("c");
    lh.write(&[row_tx(1, 7, b"k", b"v")], Save::Soon)
        .expect("tx 1 soon");
    lh.close().expect("close flushes pending soon");
    let hdr_h = read_seg_hdr(&dh, &ph, 1);
    let seg_h = dh.read_live(&ph.join(segment_filename(1)));
    let f1 = decode_group(&seg_h[BLOCK_BYTES..], hdr_h.seed, TEST_LANE_ID).expect("tx 1");
    let f2_off = BLOCK_BYTES + f1.wire_len;
    let f2 = decode_group(&seg_h[f2_off..], hdr_h.seed, TEST_LANE_ID).expect("filling");
    assert_eq!(f2.kind, GroupKind::Filling);
    assert_eq!(f2.flushed, Lsn(0));
    let f3_off = f2_off + f2.wire_len;
    assert_eq!(f3_off % BLOCK_BYTES, 0, "Quiet must start 4 KiB-aligned");
    let f3 = decode_group(&seg_h[f3_off..], hdr_h.seed, TEST_LANE_ID).expect("quiet");
    assert_eq!(f3.kind, GroupKind::Quiet);
    assert_eq!(f3.flushed, Lsn(1));
    let rh = Lane::open(&ph, opts(64 * 1024 * 1024), as_disk(&dh), reader()).expect("reopen");
    assert_eq!(rh.newest(), Lsn(1));
    assert_eq!(rh.flushed(), Lsn(1));
    rh.close().expect("close reopened");

    // Clean empty lane (last_chain == 0, !last_was_quiet) does not roll a new segment on open.
    let de = DualDisk::new();
    let pe = PathBuf::from("s4_empty_open");
    let le = Lane::create(&pe, opts(64 * 1024 * 1024), as_disk(&de), reader()).expect("c");
    drop(le);
    let re = Lane::open(&pe, opts(64 * 1024 * 1024), as_disk(&de), reader()).expect("open empty");
    assert_eq!(read_manifest(&de, &pe, "lane.a").logs.len(), 1);
    re.close().expect("close empty");
}

#[test]
fn s5_os_disk_spare_allocates_real_blocks() {
    let tmp = TempDir::new("s5_spare");
    let lane_path = tmp.path().join("lane");
    let mut o = opts(SMALL_SEG);
    o.spare_bytes = 1_048_576;
    let lane = Lane::create(&lane_path, o, Arc::new(OsDisk::new()), reader()).expect("create");
    let meta = std::fs::metadata(lane_path.join("spare")).expect("spare metadata");
    assert_eq!(meta.len(), 1_048_576);
    assert!(
        meta.blocks().saturating_mul(512) >= o.spare_bytes,
        "spare must allocate real disk blocks, got {} bytes",
        meta.blocks().saturating_mul(512)
    );
    lane.close().expect("close");

    // Write failure while filling a multi-chunk spare file propagates Io.
    let df = DualDisk::new();
    let mut of = opts(SMALL_SEG);
    of.spare_bytes = 64 * 1024 + 1;
    df.fail_next_write_on("spare");
    let err = Lane::create("s5_fail", of, as_disk(&df), reader())
        .err()
        .expect("spare write error must fail create");
    assert_eq!(err, StoreError::Io("injected write error".to_owned()));
}

#[test]
fn m1_missing_log_end_and_boundary_messages() {
    // 1. claimed_flushed > last_chain names source, expected, readable end, missing count.
    let d = DualDisk::new();
    let p = PathBuf::from("m1");
    let l = Lane::create(&p, opts(64 * 1024 * 1024), as_disk(&d), reader()).expect("create");
    l.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l.close().expect("close");
    let hdr = read_seg_hdr(&d, &p, 1);
    let mut seg = d.read_live(&p.join(segment_filename(1)));
    let orig_seg = seg.clone();
    // Place a damaged block first so scan_trailing_flushed collects claimed_flushed = 9.
    seg.extend_from_slice(&[0xDE; BLOCK_BYTES]);
    let (f_bad, _) =
        encode_filling(seg.len() as u64, Lsn(9), Lsn(9), 0, TEST_LANE_ID, hdr.seed).expect("fill");
    seg.extend_from_slice(&f_bad);
    d.write_synced(&p.join(segment_filename(1)), seg);
    assert_damaged_contains(
        Lane::open(&p, opts(64 * 1024 * 1024), as_disk(&d), reader()),
        &["claimed flushed", "9", "1", "missing 8"],
    );

    // 2. check_point invalid chain boundary (reached points inside 2-tx group [1, 2]).
    d.write_synced(&p.join(segment_filename(1)), orig_seg);
    let d_grp = DualDisk::new();
    let p_grp = PathBuf::from("m1_grp");
    let lg = Lane::create(&p_grp, opts(64 * 1024 * 1024), as_disk(&d_grp), reader()).expect("c");
    lg.write(
        &[row_tx(1, 7, b"a", b"1"), row_tx(2, 7, b"b", b"2")],
        Save::Disk,
    )
    .expect("group 1..=2");
    lg.close().expect("close");
    let (r0, _) = read_reached(&d_grp, &p_grp);
    let mid_r = ReachedBlock {
        counter: r0.counter + 1,
        lsn: Lsn(1),
        group_hash: 123,
        ..r0
    };
    write_reached(&d_grp, &p_grp, &mid_r, &mid_r);
    assert_damaged_contains(
        Lane::open(&p_grp, opts(64 * 1024 * 1024), as_disk(&d_grp), reader()),
        &["reached", "invalid chain boundary", "1", "2", "missing 0"],
    );

    // 3. Non-final segment boundary errors (ended, damaged, hash mismatch, invalid chain boundary).
    check_m1_segment_boundary_errors();
}

fn check_m1_segment_boundary_errors() {
    let dm = DualDisk::new();
    let pm = PathBuf::from("m1_seg");
    let lm = Lane::create(&pm, opts(SMALL_SEG), as_disk(&dm), reader()).expect("c");
    lm.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lm.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    lm.close().expect("close");
    let m_orig = read_manifest(&dm, &pm, "lane.a");
    let s1_orig = dm.read_live(&pm.join(segment_filename(1)));

    // 3a. ended cleanly before boundary
    dm.write_synced(
        &pm.join(segment_filename(1)),
        s1_orig[..BLOCK_BYTES].to_vec(),
    );
    assert_damaged_contains(
        Lane::open(&pm, opts(SMALL_SEG), as_disk(&dm), reader()),
        &[
            "0000000001.log",
            "0000000002.log",
            "ended",
            "expected LSN 1",
            "readable end 0",
            "missing 1",
        ],
    );

    // 3b. damaged before boundary
    let mut s1_bad = s1_orig.clone();
    s1_bad[BLOCK_BYTES + 20] ^= 0xFF;
    dm.write_synced(&pm.join(segment_filename(1)), s1_bad);
    assert_damaged_contains(
        Lane::open(&pm, opts(SMALL_SEG), as_disk(&dm), reader()),
        &[
            "0000000001.log",
            "0000000002.log",
            "damaged",
            "expected LSN 1",
            "readable end 0",
            "missing 1",
        ],
    );

    // 3c. hash mismatch at boundary
    dm.write_synced(&pm.join(segment_filename(1)), s1_orig.clone());
    let mut m_hash = m_orig.clone();
    m_hash.logs[1].prev_hash ^= 0xFF;
    write_manifest(&dm, &pm, "lane.a", &m_hash);
    write_manifest(&dm, &pm, "lane.b", &m_hash);
    assert_damaged_contains(
        Lane::open(&pm, opts(SMALL_SEG), as_disk(&dm), reader()),
        &[
            "0000000001.log",
            "0000000002.log",
            "hash mismatch",
            "missing 0",
        ],
    );

    // 3d. expected_tx_first mismatch (invalid chain boundary)
    let mut m_first = m_orig;
    m_first.logs.truncate(2);
    m_first.logs[1].first_lsn = Lsn(5);
    write_manifest(&dm, &pm, "lane.a", &m_first);
    write_manifest(&dm, &pm, "lane.b", &m_first);
    assert_damaged_contains(
        Lane::open(&pm, opts(SMALL_SEG), as_disk(&dm), reader()),
        &[
            "0000000001.log",
            "0000000002.log",
            "invalid chain boundary",
            "missing 0",
        ],
    );
}

#[test]
fn m3_manifest_db_id_and_skip_damaged_filling_guards() {
    // 1. Matching lane_id + differing db_id between lane.a and lane.b -> Damaged.
    let d = DualDisk::new();
    let p = PathBuf::from("m3_db");
    let l = Lane::create(&p, opts(64 * 1024 * 1024), as_disk(&d), reader()).expect("c");
    l.close().expect("close");
    let ma = read_manifest(&d, &p, "lane.a");
    let mb = LaneManifest {
        db_id: OTHER_DB_ID,
        ..ma.clone()
    };
    write_manifest(&d, &p, "lane.b", &mb);
    assert_damaged_contains(
        Lane::open(&p, opts(64 * 1024 * 1024), as_disk(&d), reader()),
        &["manifest id mismatch"],
    );

    // 2. skip_damaged_filling guards: wrong-first tx, wrong-before tx, bad quiet, non-quiet filling.
    let tx2 = row_tx(2, 7, b"b", b"2");
    let quiet_pad = vec![0u8; BLOCK_BYTES - GROUP_HEADER_BYTES];
    for case in ["wrong_first", "wrong_before", "bad_quiet", "non_quiet_fill"] {
        let df = DualDisk::new();
        let pf = PathBuf::from(format!("m3_fill_{case}"));
        let lf = Lane::create(&pf, opts(64 * 1024 * 1024), as_disk(&df), reader()).expect("c");
        lf.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
            .expect("tx 1");
        lf.close().expect("close");
        let hdr = read_seg_hdr(&df, &pf, 1);
        let orig = df.read_live(&pf.join(segment_filename(1)));
        let tx1 = decode_group(&orig[BLOCK_BYTES..], hdr.seed, TEST_LANE_ID).expect("tx 1");
        let fill_off = BLOCK_BYTES + tx1.wire_len;
        let next_4k = fill_off.next_multiple_of(BLOCK_BYTES);
        let mut patched = orig[..next_4k].to_vec();
        patched[fill_off + 10] ^= 0xFF; // corrupt the Filling frame
        match case {
            "wrong_first" => {
                let (f, _) = encode_group(&GroupSpec {
                    kind: GroupKind::Transactions,
                    first: Lsn(9),
                    last: Lsn(9),
                    flushed: Lsn(1),
                    before: tx1.hash,
                    lane_id: TEST_LANE_ID,
                    seed: hdr.seed,
                    contents: &tx2.records,
                })
                .expect("wrong first");
                patched.extend_from_slice(&f);
            }
            "wrong_before" => {
                let (f, _) = encode_group(&GroupSpec {
                    kind: GroupKind::Transactions,
                    first: Lsn(2),
                    last: Lsn(2),
                    flushed: Lsn(1),
                    before: tx1.hash ^ 1,
                    lane_id: TEST_LANE_ID,
                    seed: hdr.seed,
                    contents: &tx2.records,
                })
                .expect("wrong before");
                patched.extend_from_slice(&f);
            }
            "bad_quiet" => {
                let (q, _) = encode_group(&GroupSpec {
                    kind: GroupKind::Quiet,
                    first: Lsn(2),
                    last: Lsn(1),
                    flushed: Lsn(1),
                    before: tx1.hash ^ 1,
                    lane_id: TEST_LANE_ID,
                    seed: hdr.seed,
                    contents: &quiet_pad,
                })
                .expect("bad quiet");
                patched.extend_from_slice(&q);
            }
            _ => {
                append_fill_then_tx2(&mut patched, next_4k, tx1.hash, hdr.seed, &tx2.records);
            }
        }
        df.write_synced(&pf.join(segment_filename(1)), patched);
        let ok =
            Lane::open(&pf, opts(64 * 1024 * 1024), as_disk(&df), reader()).unwrap_or_else(|e| {
                panic!("case {case} must treat invalid after filling as trailing damage, got {e:?}")
            });
        assert_eq!(ok.newest(), Lsn(1), "case {case} must stop at tx 1");
        ok.close().expect("close");
    }

    // 3. Filling frame at offset 4096 before an unproven tail keeps proven_off at 4096,
    // and trimmed lane with valid Filling claiming flushed == 0 ignores 0 (> 0).
    check_m3_fill_zero_and_trimmed_fl0();
}

fn check_m3_fill_zero_and_trimmed_fl0() {
    let d0 = DualDisk::new();
    let p0 = PathBuf::from("m3_fill_zero");
    let l0 = Lane::create(&p0, opts(64 * 1024 * 1024), as_disk(&d0), reader()).expect("c");
    l0.close().expect("close");
    let hdr0 = read_seg_hdr(&d0, &p0, 1);
    let (fill0, _) = encode_filling(
        BLOCK_BYTES as u64,
        Lsn(0),
        Lsn(0),
        0,
        TEST_LANE_ID,
        hdr0.seed,
    )
    .expect("fill0");
    let tx1 = row_tx(1, 7, b"a", b"1");
    let (t1, _) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(1),
        last: Lsn(1),
        flushed: Lsn(0),
        before: 0,
        lane_id: TEST_LANE_ID,
        seed: hdr0.seed,
        contents: &tx1.records,
    })
    .expect("tx 1");
    let mut seg0 = d0.read_live(&p0.join(segment_filename(1)))[..BLOCK_BYTES].to_vec();
    seg0.extend_from_slice(&fill0);
    seg0.extend_from_slice(&t1);
    d0.write_synced(&p0.join(segment_filename(1)), seg0);
    let ok0 = Lane::open(&p0, opts(64 * 1024 * 1024), as_disk(&d0), reader()).expect("open");
    assert_eq!(ok0.newest(), Lsn(1));
    assert_eq!(
        d0.read_live(&p0.join(segment_filename(1))).len(),
        BLOCK_BYTES
    );
    ok0.close().expect("close");

    // 4. Trimmed lane with valid Filling frame claiming flushed == 0 ignores 0 (> 0).
    let dt = DualDisk::new();
    let pt = PathBuf::from("m3_trim_fl0");
    let lt = Lane::create(&pt, opts(SMALL_SEG), as_disk(&dt), reader()).expect("c");
    lt.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lt.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    let _ = lt.trim(Lsn(2)).expect("trim");
    lt.close().expect("close");
    let mt = read_manifest(&dt, &pt, "lane.a");
    let last_e = *mt.logs.last().expect("last");
    let hdr_t = read_seg_hdr(&dt, &pt, last_e.number);
    let (fill_zero_fl, _) = encode_filling(
        BLOCK_BYTES as u64,
        last_e.prev_lsn,
        Lsn(0),
        last_e.prev_hash,
        TEST_LANE_ID,
        hdr_t.seed,
    )
    .expect("fill flushed=0");
    let mut seg_t = dt.read_live(&pt.join(segment_filename(last_e.number)))[..BLOCK_BYTES].to_vec();
    seg_t.extend_from_slice(&fill_zero_fl);
    dt.write_synced(&pt.join(segment_filename(last_e.number)), seg_t);
    let ok_t = Lane::open(&pt, opts(SMALL_SEG), as_disk(&dt), reader()).expect("open trimmed fl=0");
    assert_eq!(ok_t.newest(), Lsn(2));
    ok_t.close().expect("close");
}

fn append_fill_then_tx2(out: &mut Vec<u8>, next_4k: usize, tx1_hash: u64, seed: u64, recs: &[u8]) {
    let (fill, fh) =
        encode_filling(next_4k as u64, Lsn(1), Lsn(1), tx1_hash, TEST_LANE_ID, seed).expect("fill");
    let (t2, _) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(2),
        last: Lsn(2),
        flushed: Lsn(1),
        before: fh,
        lane_id: TEST_LANE_ID,
        seed,
        contents: recs,
    })
    .expect("tx 2");
    out.extend_from_slice(&fill);
    out.extend_from_slice(&t2);
}

#[test]
fn sm1_manifest_generation_checked_add() {
    // 1. Open with generation == u64::MAX -> Io("manifest generation overflow").
    let d1 = DualDisk::new();
    let p1 = PathBuf::from("sm1_open");
    let l1 = Lane::create(&p1, opts(SMALL_SEG), as_disk(&d1), reader()).expect("c");
    l1.close().expect("close");
    let mut m1 = read_manifest(&d1, &p1, "lane.a");
    m1.generation = u64::MAX;
    write_manifest(&d1, &p1, "lane.a", &m1);
    write_manifest(&d1, &p1, "lane.b", &m1);
    let err = Lane::open(&p1, opts(SMALL_SEG), as_disk(&d1), reader())
        .err()
        .expect("must fail");
    assert_eq!(
        err,
        StoreError::Io("manifest generation overflow".to_owned())
    );

    // 2. Open with generation == u64::MAX - 1 -> rotate_segment hits overflow and stops lane.
    m1.generation = u64::MAX - 1;
    write_manifest(&d1, &p1, "lane.a", &m1);
    write_manifest(&d1, &p1, "lane.b", &m1);
    let l2 = Lane::open(&p1, opts(SMALL_SEG), as_disk(&d1), reader()).expect("open at MAX");
    assert_eq!(read_manifest(&d1, &p1, "lane.a").generation, u64::MAX);
    assert_eq!(l2.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk), Ok(()));
    assert!(matches!(
        l2.write(&[], Save::Disk),
        Err(StoreError::Stopped(ref s)) if s.contains("manifest generation overflow")
    ));

    // 3. Open 2-segment lane at u64::MAX -> trim hits overflow and stops lane.
    let d3 = DualDisk::new();
    let p3 = PathBuf::from("sm1_trim");
    let l3 = Lane::create(&p3, opts(SMALL_SEG), as_disk(&d3), reader()).expect("c");
    l3.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l3.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    l3.close().expect("close");
    let mut m3 = read_manifest(&d3, &p3, "lane.a");
    m3.generation = u64::MAX - 1;
    write_manifest(&d3, &p3, "lane.a", &m3);
    write_manifest(&d3, &p3, "lane.b", &m3);
    let l4 = Lane::open(&p3, opts(SMALL_SEG), as_disk(&d3), reader()).expect("open at MAX");
    assert!(matches!(
        l4.trim(Lsn(2)),
        Err(StoreError::Stopped(ref s)) if s.contains("manifest generation overflow")
    ));
}
