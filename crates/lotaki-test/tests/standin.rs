//! Direct format and `at`-pointer tests for the temporary stand-in table files.
//!
//! Kept separate from `tests/log.rs` so piece 1.6 can remove this file without
//! editing the backend-independent log tests.

use lotaki_store::log::{
    BLOCK_BYTES, GroupKind, LogHeader, decode_group, decode_lane_manifest, decode_log_header,
    segment_filename,
};
use lotaki_store::{
    Change, Disk, DiskFile, Expect, Kind, Lane, LaneOptions, Lsn, OpenMode, Reader, Save, Store,
    StoreError, Table, Transaction, Value, xxh3,
};
use lotaki_test::store::{Simple, records};
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const STANDIN_MAGIC: [u8; 8] = *b"LTKSTND0";
const STANDIN_NAME: &str = "standin";
const TEST_DB_ID: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const TEST_LANE_ID: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    File(u64),
    Dir,
}

struct Inode {
    bytes: Vec<u8>,
    locked_by: Option<u64>,
}

struct MemInner {
    next_inode: u64,
    next_handle: u64,
    next_seed: u64,
    max_read_len: usize,
    inodes: HashMap<u64, Inode>,
    dirs: HashMap<PathBuf, BTreeMap<String, Entry>>,
}

impl MemInner {
    fn new() -> Self {
        let mut dirs = HashMap::new();
        dirs.insert(PathBuf::from("."), BTreeMap::new());
        dirs.insert(PathBuf::from("/"), BTreeMap::new());
        Self {
            next_inode: 1,
            next_handle: 1,
            next_seed: 0x9E37_79B9_7F4A_7C15,
            max_read_len: 0,
            inodes: HashMap::new(),
            dirs,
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

    fn write_raw(&mut self, path: &Path, bytes: Vec<u8>) {
        let norm = normalize(path);
        if let Some(Entry::File(id)) = self.entry(&norm) {
            if let Some(inode) = self.inodes.get_mut(&id) {
                inode.bytes = bytes;
            }
            return;
        }
        let (parent, name) = split_parent(&norm).expect("path has parent");
        self.ensure_dir(&parent);
        let id = self.next_inode;
        self.next_inode += 1;
        self.inodes.insert(
            id,
            Inode {
                bytes,
                locked_by: None,
            },
        );
        self.dirs
            .entry(parent)
            .or_default()
            .insert(name, Entry::File(id));
    }

    fn read_raw(&self, path: &Path) -> Vec<u8> {
        let Some(Entry::File(id)) = self.entry(path) else {
            panic!("missing {}", path.display());
        };
        self.inodes[&id].bytes.clone()
    }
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

struct MemDisk {
    inner: Arc<Mutex<MemInner>>,
}

impl MemDisk {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(Mutex::new(MemInner::new())),
        })
    }

    fn write_raw(&self, path: &Path, bytes: Vec<u8>) {
        self.inner.lock().expect("lock").write_raw(path, bytes);
    }

    fn read_raw(&self, path: &Path) -> Vec<u8> {
        self.inner.lock().expect("lock").read_raw(path)
    }

    fn reset_max_read_len(&self) {
        self.inner.lock().expect("lock").max_read_len = 0;
    }

    fn max_read_len(&self) -> usize {
        self.inner.lock().expect("lock").max_read_len
    }
}

struct MemFile {
    inner: Arc<Mutex<MemInner>>,
    inode_id: u64,
    handle_id: u64,
}

impl Drop for MemFile {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock()
            && let Some(inode) = inner.inodes.get_mut(&self.inode_id)
            && inode.locked_by == Some(self.handle_id)
        {
            inode.locked_by = None;
        }
    }
}

impl DiskFile for MemFile {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().expect("lock");
        inner.max_read_len = inner.max_read_len.max(buf.len());
        let start = usize::try_from(offset).map_err(|_| StoreError::Io("overflow".to_owned()))?;
        let end = start + buf.len();
        let slice = inner.inodes[&self.inode_id]
            .bytes
            .get(start..end)
            .ok_or_else(|| StoreError::Io("eof".to_owned()))?;
        buf.copy_from_slice(slice);
        Ok(())
    }

    fn write_all_at(&self, offset: u64, buf: &[u8]) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().expect("lock");
        let inode = inner.inodes.get_mut(&self.inode_id).expect("inode");
        let start = usize::try_from(offset).map_err(|_| StoreError::Io("overflow".to_owned()))?;
        let end = start + buf.len();
        if end > inode.bytes.len() {
            inode.bytes.resize(end, 0);
        }
        inode.bytes[start..end].copy_from_slice(buf);
        Ok(())
    }

    fn file_len(&self) -> Result<u64, StoreError> {
        let inner = self.inner.lock().expect("lock");
        u64::try_from(inner.inodes[&self.inode_id].bytes.len())
            .map_err(|_| StoreError::Io("overflow".to_owned()))
    }

    fn set_len(&self, len: u64) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().expect("lock");
        let n = usize::try_from(len).map_err(|_| StoreError::Io("overflow".to_owned()))?;
        inner
            .inodes
            .get_mut(&self.inode_id)
            .expect("inode")
            .bytes
            .resize(n, 0);
        Ok(())
    }

    fn sync_all(&self) -> Result<(), StoreError> {
        Ok(())
    }

    fn sync_data(&self) -> Result<(), StoreError> {
        Ok(())
    }

    fn try_lock_exclusive(&self) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().expect("lock");
        let inode = inner.inodes.get_mut(&self.inode_id).expect("inode");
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

impl Disk for MemDisk {
    fn open_file(&self, path: &Path, mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError> {
        let norm = normalize(path);
        let mut inner = self.inner.lock().expect("lock");
        let (parent, name) = split_parent(&norm).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let existing = inner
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
                inner.inodes.get_mut(&id).expect("inode").bytes.clear();
                id
            }
            (OpenMode::CreateNew, Some(_)) => return Err(StoreError::Io("exists".to_owned())),
            (OpenMode::Read | OpenMode::ReadWrite, None) => {
                return Err(StoreError::Io("missing".to_owned()));
            }
            (_, None) => {
                let id = inner.next_inode;
                inner.next_inode += 1;
                inner.inodes.insert(
                    id,
                    Inode {
                        bytes: Vec::new(),
                        locked_by: None,
                    },
                );
                inner
                    .dirs
                    .entry(parent)
                    .or_default()
                    .insert(name, Entry::File(id));
                id
            }
            (_, Some(Entry::Dir)) => return Err(StoreError::Io("is dir".to_owned())),
        };
        let handle_id = inner.next_handle;
        inner.next_handle += 1;
        Ok(Arc::new(MemFile {
            inner: Arc::clone(&self.inner),
            inode_id,
            handle_id,
        }))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        self.inner.lock().expect("lock").ensure_dir(path);
        Ok(())
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<String>, StoreError> {
        let norm = normalize(path);
        let inner = self.inner.lock().expect("lock");
        let dir = inner
            .dirs
            .get(&norm)
            .ok_or_else(|| StoreError::Io("no dir".to_owned()))?;
        Ok(dir.keys().cloned().collect())
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        let nf = normalize(from);
        let nt = normalize(to);
        let mut inner = self.inner.lock().expect("lock");
        let (fp, fn_) = split_parent(&nf).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let (tp, tn) = split_parent(&nt).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let entry = inner
            .dirs
            .get_mut(&fp)
            .and_then(|d| d.remove(&fn_))
            .ok_or_else(|| StoreError::Io("missing".to_owned()))?;
        if entry == Entry::Dir {
            let keys: Vec<PathBuf> = inner
                .dirs
                .keys()
                .filter(|k| *k == &nf || k.starts_with(&nf))
                .cloned()
                .collect();
            let mut moved = Vec::new();
            for k in keys {
                if let Some(v) = inner.dirs.remove(&k) {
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
                inner.dirs.insert(k, v);
            }
        }
        inner
            .dirs
            .get_mut(&tp)
            .ok_or_else(|| StoreError::Io("no parent".to_owned()))?
            .insert(tn, entry);
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize(path);
        let mut inner = self.inner.lock().expect("lock");
        let (p, n) = split_parent(&norm).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        let _ = inner
            .dirs
            .get_mut(&p)
            .and_then(|d| d.remove(&n))
            .ok_or_else(|| StoreError::Io("missing".to_owned()))?;
        Ok(())
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize(path);
        let mut inner = self.inner.lock().expect("lock");
        let (p, n) = split_parent(&norm).ok_or_else(|| StoreError::Io("bad".to_owned()))?;
        if let Some(d) = inner.dirs.get_mut(&p) {
            d.remove(&n);
        }
        let keys: Vec<PathBuf> = inner
            .dirs
            .keys()
            .filter(|k| *k == &norm || k.starts_with(&norm))
            .cloned()
            .collect();
        for k in keys {
            inner.dirs.remove(&k);
        }
        Ok(())
    }

    fn exists(&self, path: &Path) -> Result<bool, StoreError> {
        Ok(self.inner.lock().expect("lock").entry(path).is_some())
    }

    fn sync_dir(&self, _path: &Path) -> Result<(), StoreError> {
        Ok(())
    }

    fn random_seed(&self) -> Result<u64, StoreError> {
        let mut inner = self.inner.lock().expect("lock");
        let mut x = inner.next_seed;
        inner.next_seed = inner.next_seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        Ok(x.max(1))
    }
}

fn coerce_disk(disk: Arc<MemDisk>) -> Arc<dyn Disk> {
    disk
}

fn as_disk(disk: &Arc<MemDisk>) -> Arc<dyn Disk> {
    coerce_disk(Arc::clone(disk))
}

fn opts() -> LaneOptions {
    LaneOptions {
        db_id: TEST_DB_ID,
        lane_id: TEST_LANE_ID,
        max_segment_bytes: 64 * 1024 * 1024,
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

fn seal_standin(mut body: Vec<u8>) -> Vec<u8> {
    let sum = xxh3::hash64(&body);
    body.extend_from_slice(&sum.to_le_bytes());
    body
}

fn standin_header(
    magic: [u8; 8],
    lane_id: u32,
    db_id: [u8; 16],
    point_lsn: u64,
    point_hash: u64,
    count: u64,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&magic);
    out.extend_from_slice(&lane_id.to_le_bytes());
    out.extend_from_slice(&db_id);
    out.extend_from_slice(&point_lsn.to_le_bytes());
    out.extend_from_slice(&point_hash.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out
}

fn push_entry(
    out: &mut Vec<u8>,
    key: &[u8],
    kind: u8,
    lsn: u64,
    has_older: u8,
    older_raw: u64,
    body: &[u8],
) {
    out.extend_from_slice(&u32::try_from(key.len()).expect("kl").to_le_bytes());
    out.extend_from_slice(key);
    out.push(kind);
    out.extend_from_slice(&lsn.to_le_bytes());
    out.push(has_older);
    out.extend_from_slice(&older_raw.to_le_bytes());
    out.extend_from_slice(&u32::try_from(body.len()).expect("bl").to_le_bytes());
    out.extend_from_slice(body);
}

#[derive(Clone, Copy)]
struct AtSpec {
    tenant: u64,
    at_lsn: u64,
    entry_lsn: u64,
    kind: u8,
    has_older: u8,
    older_raw: u64,
    seg_num: u64,
    offset: u64,
    commit_index: u32,
    group_hash: u64,
}

fn encode_at_entry(out: &mut Vec<u8>, s: AtSpec) {
    let mut key = [0u8; 16];
    key[..8].copy_from_slice(&s.tenant.to_be_bytes());
    key[8..].copy_from_slice(&s.at_lsn.to_be_bytes());
    let mut body = [0u8; 28];
    body[..8].copy_from_slice(&s.seg_num.to_le_bytes());
    body[8..16].copy_from_slice(&s.offset.to_le_bytes());
    body[16..20].copy_from_slice(&s.commit_index.to_le_bytes());
    body[20..28].copy_from_slice(&s.group_hash.to_le_bytes());
    push_entry(
        out,
        &key,
        s.kind,
        s.entry_lsn,
        s.has_older,
        s.older_raw,
        &body,
    );
}

fn assert_open_damaged(disk: &Arc<MemDisk>, name: &str, label: &str) {
    let res = Lane::open(name, opts(), as_disk(disk), reader());
    assert!(
        matches!(res, Err(StoreError::Damaged(_))),
        "expected Damaged for {label}"
    );
}

fn read_tx1_loc(disk: &MemDisk, path: &Path) -> (u64, u64, u64) {
    let m = decode_lane_manifest(&disk.read_raw(&path.join("lane.a"))).expect("manifest");
    let seg_num = m.logs[0].number;
    let seg = disk.read_raw(&path.join(segment_filename(seg_num)));
    let hdr_blk: [u8; BLOCK_BYTES] = seg[..BLOCK_BYTES].try_into().expect("hdr");
    let hdr: LogHeader = decode_log_header(&hdr_blk).expect("decode hdr");
    let frame = decode_group(&seg[BLOCK_BYTES..], hdr.seed, TEST_LANE_ID).expect("tx1");
    assert_eq!(frame.kind, GroupKind::Transactions);
    (
        seg_num,
        u64::try_from(BLOCK_BYTES).expect("off"),
        frame.hash,
    )
}

#[test]
fn standin_decode_rejections() {
    let disk = MemDisk::new();
    let lane = Lane::create("sd", opts(), as_disk(&disk), reader()).expect("create");
    lane.close().expect("close");
    let row_path = Path::new("sd/tables/row").join(STANDIN_NAME);
    let at_path = Path::new("sd/tables/at").join(STANDIN_NAME);

    check_bad_row_standin(&disk, &row_path);
    disk.write_raw(
        &row_path,
        seal_standin(standin_header(
            STANDIN_MAGIC,
            TEST_LANE_ID,
            TEST_DB_ID,
            0,
            0,
            0,
        )),
    );
    check_bad_at_standin(&disk, &at_path);
}

fn check_bad_row_standin(disk: &Arc<MemDisk>, row_path: &Path) {
    let zero_hdr = || standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 0);
    let bad_row_cases: Vec<(&str, Vec<u8>)> = vec![
        ("short < 8", vec![1, 2, 3]),
        (
            "bad magic",
            seal_standin(standin_header(
                *b"BADMAGIC",
                TEST_LANE_ID,
                TEST_DB_ID,
                0,
                0,
                0,
            )),
        ),
        ("bad sum", {
            let mut b = seal_standin(zero_hdr());
            let last = b.len() - 1;
            b[last] ^= 1;
            b
        }),
        (
            "bad lane_id",
            seal_standin(standin_header(STANDIN_MAGIC, 99, TEST_DB_ID, 0, 0, 0)),
        ),
        (
            "bad db_id",
            seal_standin(standin_header(
                STANDIN_MAGIC,
                TEST_LANE_ID,
                [7; 16],
                0,
                0,
                0,
            )),
        ),
        (
            "zero lsn nonzero hash",
            seal_standin(standin_header(
                STANDIN_MAGIC,
                TEST_LANE_ID,
                TEST_DB_ID,
                0,
                42,
                0,
            )),
        ),
        ("truncated header", seal_standin(zero_hdr()[..20].to_vec())),
        ("trailing bytes", {
            let mut b = zero_hdr();
            b.push(0);
            seal_standin(b)
        }),
        ("truncated key len", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            b.extend_from_slice(&[1, 2]);
            seal_standin(b)
        }),
        ("truncated key", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            b.extend_from_slice(&5u32.to_le_bytes());
            b.extend_from_slice(b"ab");
            seal_standin(b)
        }),
        ("truncated fixed fields", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            b.extend_from_slice(&1u32.to_le_bytes());
            b.push(b'a');
            b.extend_from_slice(&[0u8; 10]);
            seal_standin(b)
        }),
        ("truncated body", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            b.extend_from_slice(&1u32.to_le_bytes());
            b.push(b'a');
            b.push(1);
            b.extend_from_slice(&1u64.to_le_bytes());
            b.push(0);
            b.extend_from_slice(&0u64.to_le_bytes());
            b.extend_from_slice(&10u32.to_le_bytes());
            b.extend_from_slice(b"short");
            seal_standin(b)
        }),
    ];
    for (label, bytes) in bad_row_cases {
        disk.write_raw(row_path, bytes);
        assert_open_damaged(disk, "sd", label);
    }
    check_bad_row_entries(disk, row_path);
}

fn check_bad_row_entries(disk: &Arc<MemDisk>, row_path: &Path) {
    let bad_entry_cases: Vec<(&str, Vec<u8>)> = vec![
        ("unsorted keys", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 2);
            push_entry(&mut b, b"b", 1, 1, 0, 0, b"");
            push_entry(&mut b, b"a", 1, 1, 0, 0, b"");
            seal_standin(b)
        }),
        ("duplicate keys", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 2);
            push_entry(&mut b, b"a", 1, 1, 0, 0, b"");
            push_entry(&mut b, b"a", 1, 1, 0, 0, b"");
            seal_standin(b)
        }),
        ("has_older > 1", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            push_entry(&mut b, b"a", 1, 1, 2, 0, b"");
            seal_standin(b)
        }),
        ("has_older 0 with nonzero older", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            push_entry(&mut b, b"a", 1, 1, 0, 5, b"");
            seal_standin(b)
        }),
        ("invalid kind 0", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            push_entry(&mut b, b"a", 0, 1, 0, 0, b"");
            seal_standin(b)
        }),
        ("invalid kind 5", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            push_entry(&mut b, b"a", 5, 1, 0, 0, b"");
            seal_standin(b)
        }),
    ];
    for (label, bytes) in bad_entry_cases {
        disk.write_raw(row_path, bytes);
        assert_open_damaged(disk, "sd", label);
    }
}

fn check_bad_at_standin(disk: &Arc<MemDisk>, at_path: &Path) {
    let base_at = |kind, has_older, older_raw, entry_lsn| {
        let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
        encode_at_entry(
            &mut b,
            AtSpec {
                tenant: 7,
                at_lsn: 1,
                entry_lsn,
                kind,
                has_older,
                older_raw,
                seg_num: 1,
                offset: 4096,
                commit_index: 0,
                group_hash: 1,
            },
        );
        seal_standin(b)
    };
    let bad_at_cases: Vec<(&str, Vec<u8>)> = vec![
        ("at kind != 0", base_at(1, 0, 0, 1)),
        ("at short key", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            push_entry(&mut b, &[0u8; 15], 0, 1, 0, 0, &[0u8; 28]);
            seal_standin(b)
        }),
        ("at short body", {
            let mut b = standin_header(STANDIN_MAGIC, TEST_LANE_ID, TEST_DB_ID, 0, 0, 1);
            push_entry(&mut b, &[0u8; 16], 0, 0, 0, 0, &[0u8; 27]);
            seal_standin(b)
        }),
        ("at has_older != 0", base_at(0, 1, 0, 1)),
        ("at older_raw != 0", base_at(0, 0, 9, 1)),
        ("at lsn mismatch", base_at(0, 0, 0, 2)),
    ];
    for (label, bytes) in bad_at_cases {
        disk.write_raw(at_path, bytes);
        assert_open_damaged(disk, "sd", label);
    }
}

#[test]
fn at_entry_mismatch_errors_in_log_of() {
    let disk = MemDisk::new();
    let lane_path = PathBuf::from("at_err");
    let lane = Lane::create("at_err", opts(), as_disk(&disk), reader()).expect("create");
    lane.write(&[row_tx(1, 7, b"k", b"v")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk)
        .expect("tx 2");
    lane.trim(Lsn(1)).expect("persist");
    lane.close().expect("close");
    let (seg_num, tx_off, tx_hash) = read_tx1_loc(&disk, &lane_path);
    let at_path = lane_path.join("tables/at").join(STANDIN_NAME);
    // Keep the persisted `point` from the real `at` file (LSN 2 + tx 2 hash).
    let orig_at = disk.read_raw(&at_path);
    let point_lsn = u64::from_le_bytes(orig_at[28..36].try_into().expect("point_lsn"));
    let point_hash = u64::from_le_bytes(orig_at[36..44].try_into().expect("point_hash"));
    assert_eq!(point_lsn, 2);

    let cases = [
        ("missing segment", 7u64, 1u64, 99u64, tx_off, 0u32, tx_hash),
        ("wrong hash", 7, 1, seg_num, tx_off, 0, tx_hash ^ 0xFF),
        ("commit_index oob", 7, 1, seg_num, tx_off, 5, tx_hash),
        ("wrong lsn", 7, 2, seg_num, tx_off, 0, tx_hash),
        ("wrong tenant", 8, 1, seg_num, tx_off, 0, tx_hash),
    ];
    for (label, tenant, at_lsn, seg, off, ci, hash) in cases {
        let mut b = standin_header(
            STANDIN_MAGIC,
            TEST_LANE_ID,
            TEST_DB_ID,
            point_lsn,
            point_hash,
            1,
        );
        encode_at_entry(
            &mut b,
            AtSpec {
                tenant,
                at_lsn,
                entry_lsn: at_lsn,
                kind: 0,
                has_older: 0,
                older_raw: 0,
                seg_num: seg,
                offset: off,
                commit_index: ci,
                group_hash: hash,
            },
        );
        disk.write_raw(&at_path, seal_standin(b));
        let opened = Lane::open("at_err", opts(), as_disk(&disk), reader()).expect("open");
        let mut it = opened.log_of(tenant, Lsn(0)).expect("log_of");
        assert!(
            matches!(it.next(), Some(Err(StoreError::Damaged(_)))),
            "expected Damaged for {label}"
        );
        assert!(
            it.next().is_none(),
            "iterator must end after error for {label}"
        );
        drop(it);
        opened.close().expect("close");
    }
}

#[test]
fn s3_at_offset_magic_and_length_bounds() {
    let disk = MemDisk::new();
    let lane_path = PathBuf::from("s3_at");
    let lane = Lane::create("s3_at", opts(), as_disk(&disk), reader()).expect("create");
    lane.write(&[row_tx(1, 7, b"k", &[0u8; 64])], Save::Disk)
        .expect("tx 1");
    lane.trim(Lsn(1)).expect("persist");
    lane.close().expect("close");

    let m = decode_lane_manifest(&disk.read_raw(&lane_path.join("lane.a"))).expect("manifest");
    let seg_num = m.logs[0].number;
    let seg_path = lane_path.join(segment_filename(seg_num));
    let seg = disk.read_raw(&seg_path);
    let seg_len = u64::try_from(seg.len()).expect("len");
    let at_path = lane_path.join("tables/at").join(STANDIN_NAME);
    let orig_at = disk.read_raw(&at_path);
    let point_lsn = u64::from_le_bytes(orig_at[28..36].try_into().expect("point_lsn"));
    let point_hash = u64::from_le_bytes(orig_at[36..44].try_into().expect("point_hash"));

    // Append a crafted frame header with GROUP_MAGIC + 16 MiB length after each open
    // (because open truncates unproven trailing bytes back to the proven boundary).
    let base_seg = seg;
    let craft_off = seg_len;
    let mut fake_hdr = [0u8; 56];
    fake_hdr[..4].copy_from_slice(&lotaki_store::log::GROUP_MAGIC);
    fake_hdr[4..8].copy_from_slice(&16_777_216u32.to_le_bytes());

    let cases = [
        ("past eof offset", 999_999u64, "at offset out of range"),
        (
            "truncated header remaining",
            seg_len + 46,
            "at offset truncated",
        ),
        ("bad group magic", 0u64, "at bad group magic"),
        (
            "huge frame length past eof",
            craft_off,
            "at frame exceeds segment",
        ),
    ];
    for (label, off, want_msg) in cases {
        let mut b = standin_header(
            STANDIN_MAGIC,
            TEST_LANE_ID,
            TEST_DB_ID,
            point_lsn,
            point_hash,
            1,
        );
        encode_at_entry(
            &mut b,
            AtSpec {
                tenant: 7,
                at_lsn: 1,
                entry_lsn: 1,
                kind: 0,
                has_older: 0,
                older_raw: 0,
                seg_num,
                offset: off,
                commit_index: 0,
                group_hash: 1,
            },
        );
        disk.write_raw(&seg_path, base_seg.clone());
        disk.write_raw(&at_path, seal_standin(b));
        let opened = Lane::open("s3_at", opts(), as_disk(&disk), reader()).expect("open");
        let mut with_fake = disk.read_raw(&seg_path);
        // Place fake_hdr right at `craft_off` (append if open didn't grow past `craft_off`).
        if with_fake.len() < usize::try_from(craft_off).expect("off") {
            with_fake.resize(usize::try_from(craft_off).expect("off"), 0);
        }
        let write_at = usize::try_from(craft_off).expect("off");
        if write_at + fake_hdr.len() > with_fake.len() {
            with_fake.resize(write_at + fake_hdr.len(), 0);
        }
        with_fake[write_at..write_at + fake_hdr.len()].copy_from_slice(&fake_hdr);
        let cur_len = with_fake.len();
        disk.write_raw(&seg_path, with_fake);
        disk.reset_max_read_len();
        let mut it = opened.log_of(7, Lsn(0)).expect("log_of");
        let got = it.next();
        match got {
            Some(Err(StoreError::Damaged(ref msg))) => {
                assert!(
                    msg.contains(want_msg),
                    "{label}: expected {want_msg:?} in {msg:?}"
                );
            }
            other => panic!("expected Damaged({want_msg:?}) for {label}, got {other:?}"),
        }
        assert!(
            disk.max_read_len() <= cur_len,
            "{label}: read buffer exceeded segment size: {} > {cur_len}",
            disk.max_read_len()
        );
        drop(it);
        opened.close().expect("close");
    }
}
