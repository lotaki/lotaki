//! Integration tests for piece 1.3: file-backed `Lane` implementing `Store`.

use lotaki_store::log::{
    BLOCK_BYTES, FORMAT_VERSION, GROUP_HEADER_BYTES, GroupKind, GroupSpec, LaneManifest,
    LogFileEntry, LogHeader, ReachedBlock, SKIP_RECORD_KIND, decode_lane_manifest,
    decode_log_header, decode_reached, encode_filling, encode_group, encode_jump_payload,
    encode_lane_manifest, encode_log_header, encode_reached, segment_filename,
};
use lotaki_store::{
    Change, Disk, DiskFile, Expect, Kind, Lane, LaneOptions, Log, Lsn, OpenMode, OsDisk, Reader,
    Save, Store, StoreError, Table, Tables, Transaction, Value, View,
};
use lotaki_test::store::{FailureHarness, FailurePoint, Simple, records};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::OsStr;
use std::ops::ControlFlow;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TEST_DB_ID: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const OTHER_DB_ID: [u8; 16] = [9; 16];
const TEST_LANE_ID: u32 = 4;
const OTHER_LANE_ID: u32 = 9;
const SMALL_SEG: u64 = 4_096;

const TABLE_NAMES: [&str; 12] = [
    "meta",
    "row",
    "unique",
    "index",
    "link",
    "plugin",
    "block",
    "past",
    "past_order",
    "brought",
    "once",
    "at",
];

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

// ---------------------------------------------------------------------------
// FaultDisk: in-memory Disk with synced/unsynced state, locks, op log, faults
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FaultOp {
    WriteAt,
    SyncAll,
    SyncData,
    Rename,
    RemoveFile,
    SyncDir,
}

#[derive(Clone, Debug)]
enum PathMatch {
    Exact(PathBuf),
    FileName(String),
    EndsWith(String),
    Contains(String),
}

impl PathMatch {
    fn matches(&self, path: &Path) -> bool {
        match self {
            Self::Exact(want) => normalize_path(path) == normalize_path(want),
            Self::FileName(name) => path.file_name().and_then(OsStr::to_str) == Some(name.as_str()),
            Self::EndsWith(suffix) => path.to_string_lossy().ends_with(suffix.as_str()),
            Self::Contains(needle) => path.to_string_lossy().contains(needle.as_str()),
        }
    }
}

struct FaultRule {
    op: FaultOp,
    target: PathMatch,
    skip: usize,
    remaining: Option<usize>,
    message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DiskOp {
    CreateDirAll(PathBuf),
    OpenFile(PathBuf, OpenMode),
    WriteAt(PathBuf, u64, usize),
    SetLen(PathBuf, u64),
    SyncAll(PathBuf),
    SyncData(PathBuf),
    Rename(PathBuf, PathBuf),
    RemoveFile(PathBuf),
    RemoveDirAll(PathBuf),
    SyncDir(PathBuf),
}

impl DiskOp {
    fn is_mutation_inside(&self, dir: &Path) -> bool {
        let norm_dir = normalize_path(dir);
        let inside = |p: &Path| {
            let norm_p = normalize_path(p);
            norm_p == norm_dir || norm_p.starts_with(&norm_dir)
        };
        match self {
            Self::CreateDirAll(p)
            | Self::WriteAt(p, _, _)
            | Self::SetLen(p, _)
            | Self::RemoveFile(p)
            | Self::RemoveDirAll(p) => inside(p),
            Self::Rename(from, to) => inside(from) || inside(to),
            Self::OpenFile(_, _) | Self::SyncAll(_) | Self::SyncData(_) | Self::SyncDir(_) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    File(u64),
    Dir,
}

#[derive(Clone)]
struct Inode {
    synced: Vec<u8>,
    unsynced: Vec<u8>,
    locked_by: Option<u64>,
}

struct DirState {
    synced: BTreeMap<String, Entry>,
    unsynced: BTreeMap<String, Entry>,
}

impl DirState {
    fn new() -> Self {
        Self {
            synced: BTreeMap::new(),
            unsynced: BTreeMap::new(),
        }
    }
}

type SyncHook = Arc<dyn Fn(&Path) + Send + Sync>;

struct FaultInner {
    next_inode: u64,
    next_handle: u64,
    inodes: HashMap<u64, Inode>,
    dirs: HashMap<PathBuf, DirState>,
    op_log: Vec<DiskOp>,
    faults: Vec<FaultRule>,
    seeds: VecDeque<Result<u64, String>>,
    next_seed: u64,
    sync_hook: Option<SyncHook>,
    io_count: usize,
    io_countdown: Option<usize>,
}

impl FaultInner {
    fn new() -> Self {
        let mut dirs = HashMap::new();
        dirs.insert(PathBuf::from("."), DirState::new());
        dirs.insert(PathBuf::from("/"), DirState::new());
        Self {
            next_inode: 1,
            next_handle: 1,
            inodes: HashMap::new(),
            dirs,
            op_log: Vec::new(),
            faults: Vec::new(),
            seeds: VecDeque::new(),
            next_seed: 0x9E37_79B9_7F4A_7C15,
            sync_hook: None,
            io_count: 0,
            io_countdown: None,
        }
    }

    fn tick_io(&mut self) -> Result<(), StoreError> {
        self.io_count = self.io_count.saturating_add(1);
        if let Some(left) = self.io_countdown.as_mut() {
            if *left == 0 {
                self.io_countdown = None;
                return Err(StoreError::Io("injected io".to_owned()));
            }
            *left -= 1;
        }
        Ok(())
    }

    fn check_fault(&mut self, op: FaultOp, path: &Path) -> Result<(), StoreError> {
        let mut hit = None;
        for (idx, rule) in self.faults.iter_mut().enumerate() {
            if rule.op != op || !rule.target.matches(path) {
                continue;
            }
            if rule.skip > 0 {
                rule.skip -= 1;
                continue;
            }
            hit = Some(idx);
            break;
        }
        if let Some(idx) = hit {
            let msg = self.faults[idx].message.clone();
            match &mut self.faults[idx].remaining {
                Some(n) if *n <= 1 => {
                    self.faults.remove(idx);
                }
                Some(n) => {
                    *n -= 1;
                }
                None => {}
            }
            return Err(StoreError::Io(msg));
        }
        Ok(())
    }

    fn entry_unsynced(&self, path: &Path) -> Option<Entry> {
        let norm = normalize_path(path);
        if norm == Path::new(".") || norm == Path::new("/") {
            return Some(Entry::Dir);
        }
        let (parent, name) = split_parent(&norm)?;
        self.dirs.get(&parent)?.unsynced.get(&name).copied()
    }

    fn remove_subtree_unsynced(&mut self, path: &Path) {
        let norm = normalize_path(path);
        let mut stack = vec![norm];
        while let Some(dir_path) = stack.pop() {
            let children: Vec<(String, Entry)> = self
                .dirs
                .get(&dir_path)
                .map_or_default(|d| d.unsynced.iter().map(|(k, v)| (k.clone(), *v)).collect());
            for (name, entry) in children {
                if entry == Entry::Dir {
                    stack.push(join_norm(&dir_path, &name));
                }
            }
            self.dirs.remove(&dir_path);
        }
    }

    fn rename_dir_keys(&mut self, from: &Path, to: &Path) {
        let prefix = normalize_path(from);
        let dst_prefix = normalize_path(to);
        let matching: Vec<PathBuf> = self
            .dirs
            .keys()
            .filter(|k| *k == &prefix || k.starts_with(&prefix))
            .cloned()
            .collect();
        let mut moved = Vec::new();
        for old_key in matching {
            if let Some(val) = self.dirs.remove(&old_key) {
                let rel = old_key
                    .strip_prefix(&prefix)
                    .unwrap_or_else(|_| Path::new(""));
                let new_key = if rel.as_os_str().is_empty() {
                    dst_prefix.clone()
                } else {
                    dst_prefix.join(rel)
                };
                moved.push((new_key, val));
            }
        }
        for (k, v) in moved {
            self.dirs.insert(k, v);
        }
    }

    fn create_dir_all_inner(&mut self, path: &Path, synced: bool) {
        let norm = normalize_path(path);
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
            let parent_dir = self.dirs.entry(cur.clone()).or_insert_with(DirState::new);
            parent_dir.unsynced.insert(name.clone(), Entry::Dir);
            if synced {
                parent_dir.synced.insert(name, Entry::Dir);
            }
            self.dirs.entry(next.clone()).or_insert_with(DirState::new);
            cur = next;
        }
    }

    fn next_seed_value(&mut self) -> Result<u64, StoreError> {
        if let Some(res) = self.seeds.pop_front() {
            return res.map_err(StoreError::Io);
        }
        let mut x = self.next_seed;
        self.next_seed = self.next_seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 30;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        Ok(x.max(1))
    }

    fn collect_reachable(
        &self,
        root: &Path,
        live_dirs: &mut HashMap<PathBuf, DirState>,
        live_inodes: &mut HashMap<u64, Inode>,
    ) {
        let Some(src) = self.dirs.get(root) else {
            return;
        };
        let mut dst = DirState::new();
        dst.synced.clone_from(&src.synced);
        dst.unsynced.clone_from(&src.synced);
        let children: Vec<(String, Entry)> =
            src.synced.iter().map(|(k, v)| (k.clone(), *v)).collect();
        live_dirs.insert(root.to_path_buf(), dst);
        for (name, entry) in children {
            match entry {
                Entry::File(id) => {
                    if let Some(inode) = self.inodes.get(&id) {
                        live_inodes.insert(
                            id,
                            Inode {
                                synced: inode.synced.clone(),
                                unsynced: inode.synced.clone(),
                                locked_by: None,
                            },
                        );
                    }
                }
                Entry::Dir => {
                    let child = join_norm(root, &name);
                    self.collect_reachable(&child, live_dirs, live_inodes);
                }
            }
        }
    }

    fn alloc_inode(&mut self, synced: Vec<u8>, unsynced: Vec<u8>) -> u64 {
        let id = self.next_inode;
        self.next_inode += 1;
        self.inodes.insert(
            id,
            Inode {
                synced,
                unsynced,
                locked_by: None,
            },
        );
        id
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut is_abs = false;
    let mut parts: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::RootDir => {
                is_abs = true;
                parts.clear();
            }
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = parts.pop();
            }
            Component::Normal(s) => {
                parts.push(s.to_string_lossy().into_owned());
            }
            Component::Prefix(p) => {
                parts.push(p.as_os_str().to_string_lossy().into_owned());
            }
        }
    }
    if is_abs {
        let mut out = PathBuf::from("/");
        for part in parts {
            out.push(part);
        }
        out
    } else if parts.is_empty() {
        PathBuf::from(".")
    } else {
        let mut out = PathBuf::new();
        for part in parts {
            out.push(part);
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

struct FaultDisk {
    inner: Arc<Mutex<FaultInner>>,
}

impl FaultDisk {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(Mutex::new(FaultInner::new())),
        })
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, FaultInner> {
        self.inner.lock().expect("FaultDisk mutex poisoned")
    }

    fn fail_once(&self, op: FaultOp, target: PathMatch) {
        self.fail_after(0, op, target);
    }

    fn fail_after(&self, skip: usize, op: FaultOp, target: PathMatch) {
        self.lock_inner().faults.push(FaultRule {
            op,
            target,
            skip,
            remaining: Some(1),
            message: format!("injected {op:?} failure"),
        });
    }

    fn push_seed(&self, seed: Result<u64, String>) {
        self.lock_inner().seeds.push_back(seed);
    }

    fn set_sync_hook(&self, hook: Option<SyncHook>) {
        self.lock_inner().sync_hook = hook;
    }

    fn clear_op_log(&self) {
        self.lock_inner().op_log.clear();
    }

    fn take_op_log(&self) -> Vec<DiskOp> {
        std::mem::take(&mut self.lock_inner().op_log)
    }

    fn start_io_count(&self) {
        let mut inner = self.lock_inner();
        inner.io_count = 0;
        inner.io_countdown = None;
    }

    fn io_count(&self) -> usize {
        self.lock_inner().io_count
    }

    fn set_io_countdown(&self, n: Option<usize>) {
        let mut inner = self.lock_inner();
        inner.io_count = 0;
        inner.io_countdown = n;
    }

    fn clone_state(&self) -> Arc<Self> {
        let inner = self.lock_inner();
        let inodes = inner
            .inodes
            .iter()
            .map(|(&id, inode)| {
                (
                    id,
                    Inode {
                        synced: inode.synced.clone(),
                        unsynced: inode.unsynced.clone(),
                        locked_by: None,
                    },
                )
            })
            .collect();
        let dirs = inner
            .dirs
            .iter()
            .map(|(k, d)| {
                (
                    k.clone(),
                    DirState {
                        synced: d.synced.clone(),
                        unsynced: d.unsynced.clone(),
                    },
                )
            })
            .collect();
        Arc::new(Self {
            inner: Arc::new(Mutex::new(FaultInner {
                next_inode: inner.next_inode,
                next_handle: 1,
                inodes,
                dirs,
                op_log: Vec::new(),
                faults: Vec::new(),
                seeds: inner.seeds.clone(),
                next_seed: inner.next_seed,
                sync_hook: None,
                io_count: 0,
                io_countdown: None,
            })),
        })
    }

    fn kill(&self) {
        let mut inner = self.lock_inner();
        for inode in inner.inodes.values_mut() {
            inode.locked_by = None;
        }
    }

    fn power_cut(&self) {
        let mut inner = self.lock_inner();
        let mut live_dirs = HashMap::new();
        let mut live_inodes = HashMap::new();
        inner.collect_reachable(Path::new("."), &mut live_dirs, &mut live_inodes);
        inner.collect_reachable(Path::new("/"), &mut live_dirs, &mut live_inodes);
        live_dirs
            .entry(PathBuf::from("."))
            .or_insert_with(DirState::new);
        live_dirs
            .entry(PathBuf::from("/"))
            .or_insert_with(DirState::new);
        inner.dirs = live_dirs;
        inner.inodes = live_inodes;
    }

    fn sync_file_only(&self, path: &Path) {
        let mut inner = self.lock_inner();
        if let Some(Entry::File(id)) = inner.entry_unsynced(path)
            && let Some(inode) = inner.inodes.get_mut(&id)
        {
            inode.synced.clone_from(&inode.unsynced);
        }
    }

    fn read_bytes(&self, path: &Path) -> Vec<u8> {
        let inner = self.lock_inner();
        let Some(Entry::File(id)) = inner.entry_unsynced(path) else {
            panic!("missing file {}", path.display());
        };
        inner.inodes[&id].unsynced.clone()
    }

    fn write_bytes_synced(&self, path: &Path, bytes: Vec<u8>) {
        let mut inner = self.lock_inner();
        let norm = normalize_path(path);
        if let Some(Entry::File(id)) = inner.entry_unsynced(&norm) {
            if let Some(inode) = inner.inodes.get_mut(&id) {
                inode.synced.clone_from(&bytes);
                inode.unsynced = bytes;
            }
            return;
        }
        let (parent, name) = split_parent(&norm).expect("path has parent");
        inner.create_dir_all_inner(&parent, true);
        let id = inner.alloc_inode(bytes.clone(), bytes);
        let dir = inner.dirs.entry(parent).or_insert_with(DirState::new);
        dir.unsynced.insert(name.clone(), Entry::File(id));
        dir.synced.insert(name, Entry::File(id));
    }

    fn patch_bytes_synced(&self, path: &Path, offset: u64, data: &[u8]) {
        let mut bytes = self.read_bytes(path);
        let start = usize::try_from(offset).expect("offset fits usize");
        let end = start + data.len();
        if end > bytes.len() {
            bytes.resize(end, 0);
        }
        bytes[start..end].copy_from_slice(data);
        self.write_bytes_synced(path, bytes);
    }

    fn set_file_unsynced_only(&self, path: &Path, bytes: Vec<u8>) {
        let mut inner = self.lock_inner();
        let Some(Entry::File(id)) = inner.entry_unsynced(path) else {
            panic!("missing file {}", path.display());
        };
        if let Some(inode) = inner.inodes.get_mut(&id) {
            inode.unsynced = bytes;
        }
    }

    fn make_dir_synced(&self, path: &Path) {
        self.lock_inner().create_dir_all_inner(path, true);
    }

    fn remove_file_raw(&self, path: &Path) {
        let mut inner = self.lock_inner();
        let norm = normalize_path(path);
        if let Some((parent, name)) = split_parent(&norm)
            && let Some(dir) = inner.dirs.get_mut(&parent)
        {
            dir.unsynced.remove(&name);
            dir.synced.remove(&name);
        }
    }

    fn remove_dir_all_raw(&self, path: &Path) {
        let mut inner = self.lock_inner();
        let norm = normalize_path(path);
        if let Some((parent, name)) = split_parent(&norm)
            && let Some(dir) = inner.dirs.get_mut(&parent)
        {
            dir.unsynced.remove(&name);
            dir.synced.remove(&name);
        }
        inner.remove_subtree_unsynced(&norm);
    }

    fn exists_raw(&self, path: &Path) -> bool {
        self.lock_inner().entry_unsynced(path).is_some()
    }

    fn list_dir_raw(&self, path: &Path) -> Vec<String> {
        let inner = self.lock_inner();
        let norm = normalize_path(path);
        inner
            .dirs
            .get(&norm)
            .map_or_default(|d| d.unsynced.keys().cloned().collect())
    }

    fn snapshot_dir(&self, path: &Path) -> Vec<(String, Vec<u8>)> {
        let names = self.list_dir_raw(path);
        names
            .into_iter()
            .map(|name| {
                let bytes = self.read_bytes(&path.join(&name));
                (name, bytes)
            })
            .collect()
    }

    fn restore_dir(&self, path: &Path, files: &[(String, Vec<u8>)]) {
        for existing in self.list_dir_raw(path) {
            self.remove_file_raw(&path.join(existing));
        }
        self.make_dir_synced(path);
        for (name, bytes) in files {
            self.write_bytes_synced(&path.join(name), bytes.clone());
        }
    }

    fn first_table_file(&self, lane_path: &Path, table: &str) -> String {
        let dir = lane_path.join("tables").join(table);
        let entries = self.read_dir(&dir).expect("read table dir");
        assert!(!entries.is_empty(), "table {table} has no files");
        entries[0].clone()
    }
}

struct FaultFile {
    inner: Arc<Mutex<FaultInner>>,
    inode_id: u64,
    handle_id: u64,
    path: PathBuf,
    writable: bool,
}

impl Drop for FaultFile {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock()
            && let Some(inode) = inner.inodes.get_mut(&self.inode_id)
            && inode.locked_by == Some(self.handle_id)
        {
            inode.locked_by = None;
        }
    }
}

impl DiskFile for FaultFile {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
        inner.tick_io()?;
        let inode = inner
            .inodes
            .get(&self.inode_id)
            .ok_or_else(|| StoreError::Io("inode missing".to_owned()))?;
        let start =
            usize::try_from(offset).map_err(|_| StoreError::Io("offset overflow".to_owned()))?;
        let end = start
            .checked_add(buf.len())
            .ok_or_else(|| StoreError::Io("length overflow".to_owned()))?;
        let slice = inode
            .unsynced
            .get(start..end)
            .ok_or_else(|| StoreError::Io("unexpected eof".to_owned()))?;
        buf.copy_from_slice(slice);
        Ok(())
    }

    fn write_all_at(&self, offset: u64, buf: &[u8]) -> Result<(), StoreError> {
        if !self.writable {
            return Err(StoreError::Io("file is read-only".to_owned()));
        }
        let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
        inner.tick_io()?;
        inner
            .op_log
            .push(DiskOp::WriteAt(self.path.clone(), offset, buf.len()));
        inner.check_fault(FaultOp::WriteAt, &self.path)?;
        let inode = inner
            .inodes
            .get_mut(&self.inode_id)
            .ok_or_else(|| StoreError::Io("inode missing".to_owned()))?;
        let start =
            usize::try_from(offset).map_err(|_| StoreError::Io("offset overflow".to_owned()))?;
        let end = start
            .checked_add(buf.len())
            .ok_or_else(|| StoreError::Io("length overflow".to_owned()))?;
        if end > inode.unsynced.len() {
            inode.unsynced.resize(end, 0);
        }
        inode.unsynced[start..end].copy_from_slice(buf);
        Ok(())
    }

    fn file_len(&self) -> Result<u64, StoreError> {
        let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
        inner.tick_io()?;
        let inode = inner
            .inodes
            .get(&self.inode_id)
            .ok_or_else(|| StoreError::Io("inode missing".to_owned()))?;
        u64::try_from(inode.unsynced.len()).map_err(|_| StoreError::Io("len overflow".to_owned()))
    }

    fn set_len(&self, len: u64) -> Result<(), StoreError> {
        if !self.writable {
            return Err(StoreError::Io("file is read-only".to_owned()));
        }
        let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
        inner.tick_io()?;
        inner.op_log.push(DiskOp::SetLen(self.path.clone(), len));
        let inode = inner
            .inodes
            .get_mut(&self.inode_id)
            .ok_or_else(|| StoreError::Io("inode missing".to_owned()))?;
        let new_len =
            usize::try_from(len).map_err(|_| StoreError::Io("len overflow".to_owned()))?;
        inode.unsynced.resize(new_len, 0);
        Ok(())
    }

    fn sync_all(&self) -> Result<(), StoreError> {
        let hook = {
            let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
            inner.tick_io()?;
            inner.op_log.push(DiskOp::SyncAll(self.path.clone()));
            inner.check_fault(FaultOp::SyncAll, &self.path)?;
            inner.sync_hook.clone()
        };
        if let Some(cb) = hook {
            cb(&self.path);
        }
        let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
        let inode = inner
            .inodes
            .get_mut(&self.inode_id)
            .ok_or_else(|| StoreError::Io("inode missing".to_owned()))?;
        inode.synced.clone_from(&inode.unsynced);
        Ok(())
    }

    fn sync_data(&self) -> Result<(), StoreError> {
        let hook = {
            let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
            inner.tick_io()?;
            inner.op_log.push(DiskOp::SyncData(self.path.clone()));
            inner.check_fault(FaultOp::SyncData, &self.path)?;
            inner.sync_hook.clone()
        };
        if let Some(cb) = hook {
            cb(&self.path);
        }
        let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
        let inode = inner
            .inodes
            .get_mut(&self.inode_id)
            .ok_or_else(|| StoreError::Io("inode missing".to_owned()))?;
        inode.synced.clone_from(&inode.unsynced);
        Ok(())
    }

    fn try_lock_exclusive(&self) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().expect("FaultDisk mutex poisoned");
        inner.tick_io()?;
        let inode = inner
            .inodes
            .get_mut(&self.inode_id)
            .ok_or_else(|| StoreError::Io("inode missing".to_owned()))?;
        match inode.locked_by {
            None => {
                inode.locked_by = Some(self.handle_id);
                Ok(())
            }
            Some(holder) if holder == self.handle_id => Ok(()),
            Some(_) => Err(StoreError::Io("would block".to_owned())),
        }
    }
}

impl Disk for FaultDisk {
    fn open_file(&self, path: &Path, mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError> {
        let norm = normalize_path(path);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        inner.op_log.push(DiskOp::OpenFile(norm.clone(), mode));
        let (parent, name) =
            split_parent(&norm).ok_or_else(|| StoreError::Io("invalid file path".to_owned()))?;
        let existing = inner
            .dirs
            .get(&parent)
            .ok_or_else(|| StoreError::Io("parent directory not found".to_owned()))?
            .unsynced
            .get(&name)
            .copied();

        let (inode_id, writable) = match (mode, existing) {
            (OpenMode::Read, Some(Entry::File(id))) => (id, false),
            (OpenMode::ReadWrite | OpenMode::OpenOrCreate, Some(Entry::File(id))) => (id, true),
            (OpenMode::CreateTruncate, Some(Entry::File(id))) => {
                if let Some(inode) = inner.inodes.get_mut(&id) {
                    inode.unsynced.clear();
                }
                (id, true)
            }
            (OpenMode::CreateNew, Some(_)) => {
                return Err(StoreError::Io("file already exists".to_owned()));
            }
            (OpenMode::Read | OpenMode::ReadWrite, None) => {
                return Err(StoreError::Io("file not found".to_owned()));
            }
            (OpenMode::OpenOrCreate | OpenMode::CreateNew | OpenMode::CreateTruncate, None) => {
                let id = inner.alloc_inode(Vec::new(), Vec::new());
                if let Some(dir) = inner.dirs.get_mut(&parent) {
                    dir.unsynced.insert(name, Entry::File(id));
                }
                (id, true)
            }
            (_, Some(Entry::Dir)) => {
                return Err(StoreError::Io("is a directory".to_owned()));
            }
        };

        let handle_id = inner.next_handle;
        inner.next_handle += 1;
        Ok(Arc::new(FaultFile {
            inner: Arc::clone(&self.inner),
            inode_id,
            handle_id,
            path: norm,
            writable,
        }))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        inner.op_log.push(DiskOp::CreateDirAll(norm.clone()));
        if let Some(Entry::File(_)) = inner.entry_unsynced(&norm) {
            return Err(StoreError::Io("not a directory".to_owned()));
        }
        inner.create_dir_all_inner(&norm, false);
        Ok(())
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<String>, StoreError> {
        let norm = normalize_path(path);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        let dir = inner
            .dirs
            .get(&norm)
            .ok_or_else(|| StoreError::Io("directory not found".to_owned()))?;
        Ok(dir.unsynced.keys().cloned().collect())
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        let norm_from = normalize_path(from);
        let norm_to = normalize_path(to);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        inner
            .op_log
            .push(DiskOp::Rename(norm_from.clone(), norm_to.clone()));
        inner.check_fault(FaultOp::Rename, &norm_to)?;
        inner.check_fault(FaultOp::Rename, &norm_from)?;
        let (from_parent, from_name) = split_parent(&norm_from)
            .ok_or_else(|| StoreError::Io("bad rename source".to_owned()))?;
        let (to_parent, to_name) =
            split_parent(&norm_to).ok_or_else(|| StoreError::Io("bad rename target".to_owned()))?;
        let entry = inner
            .dirs
            .get_mut(&from_parent)
            .and_then(|d| d.unsynced.remove(&from_name))
            .ok_or_else(|| StoreError::Io("source not found".to_owned()))?;
        if entry == Entry::Dir {
            inner.rename_dir_keys(&norm_from, &norm_to);
        }
        let target_dir = inner
            .dirs
            .get_mut(&to_parent)
            .ok_or_else(|| StoreError::Io("target parent not found".to_owned()))?;
        target_dir.unsynced.insert(to_name, entry);
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        inner.op_log.push(DiskOp::RemoveFile(norm.clone()));
        inner.check_fault(FaultOp::RemoveFile, &norm)?;
        let (parent, name) =
            split_parent(&norm).ok_or_else(|| StoreError::Io("bad path".to_owned()))?;
        let dir = inner
            .dirs
            .get_mut(&parent)
            .ok_or_else(|| StoreError::Io("parent not found".to_owned()))?;
        match dir.unsynced.get(&name).copied() {
            Some(Entry::File(_)) => {
                dir.unsynced.remove(&name);
                Ok(())
            }
            Some(Entry::Dir) => Err(StoreError::Io("is a directory".to_owned())),
            None => Err(StoreError::Io("file not found".to_owned())),
        }
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        inner.op_log.push(DiskOp::RemoveDirAll(norm.clone()));
        let (parent, name) =
            split_parent(&norm).ok_or_else(|| StoreError::Io("bad path".to_owned()))?;
        let dir = inner
            .dirs
            .get_mut(&parent)
            .ok_or_else(|| StoreError::Io("not found".to_owned()))?;
        match dir.unsynced.remove(&name) {
            Some(Entry::Dir) => {
                inner.remove_subtree_unsynced(&norm);
                Ok(())
            }
            Some(Entry::File(_)) => Err(StoreError::Io("not a directory".to_owned())),
            None => Err(StoreError::Io("not found".to_owned())),
        }
    }

    fn exists(&self, path: &Path) -> Result<bool, StoreError> {
        let norm = normalize_path(path);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        Ok(inner.entry_unsynced(&norm).is_some())
    }

    fn sync_dir(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        inner.op_log.push(DiskOp::SyncDir(norm.clone()));
        inner.check_fault(FaultOp::SyncDir, &norm)?;
        let dir = inner
            .dirs
            .get_mut(&norm)
            .ok_or_else(|| StoreError::Io("directory not found".to_owned()))?;
        dir.synced.clone_from(&dir.unsynced);
        Ok(())
    }

    fn random_seed(&self) -> Result<u64, StoreError> {
        let mut inner = self.lock_inner();
        inner.tick_io()?;
        inner.next_seed_value()
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lotaki_log_test_{prefix}_{}_{stamp}_{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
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

fn simple_reader() -> Arc<dyn Reader> {
    Arc::new(Simple)
}

fn make_val(lsn: u64, contents: &[u8]) -> Value {
    Value {
        kind: Kind::Ordinary,
        lsn: Lsn(lsn),
        older: None,
        contents: contents.to_vec(),
    }
}

fn put_change(table: Table, key: &[u8], lsn: u64, contents: &[u8]) -> Change {
    Change::Put {
        table,
        key: key.to_vec(),
        expect: Expect::Any,
        value: make_val(lsn, contents),
    }
}

fn make_tx(lsn: u64, tenants: &[u64], changes: Vec<Change>) -> Transaction {
    Transaction {
        lsn: Lsn(lsn),
        tenants: tenants.to_vec(),
        records: records(tenants, &changes),
        changes,
    }
}

fn row_tx(lsn: u64, tenant: u64, key: &[u8], contents: &[u8]) -> Transaction {
    make_tx(
        lsn,
        &[tenant],
        vec![put_change(Table::Row, key, lsn, contents)],
    )
}

fn coerce_disk(disk: Arc<FaultDisk>) -> Arc<dyn Disk> {
    disk
}

fn as_disk(disk: &Arc<FaultDisk>) -> Arc<dyn Disk> {
    coerce_disk(Arc::clone(disk))
}

fn create_lane(disk: &Arc<FaultDisk>, path: &str, options: LaneOptions) -> Arc<Lane> {
    Lane::create(path, options, as_disk(disk), simple_reader()).expect("create lane")
}

fn open_lane(
    disk: &Arc<FaultDisk>,
    path: &str,
    options: LaneOptions,
) -> Result<Arc<Lane>, StoreError> {
    Lane::open(path, options, as_disk(disk), simple_reader())
}

fn expect_lane_err(res: Result<Arc<Lane>, StoreError>, ctx: &str) -> StoreError {
    match res {
        Err(e) => e,
        Ok(_) => panic!("expected error for {ctx}, got Ok"),
    }
}

fn read_manifest(disk: &FaultDisk, path: &Path, name: &str) -> LaneManifest {
    let bytes = disk.read_bytes(&path.join(name));
    decode_lane_manifest(&bytes).expect("manifest decodes")
}

fn read_seg_header(disk: &FaultDisk, path: &Path, num: u64) -> LogHeader {
    let bytes = disk.read_bytes(&path.join(segment_filename(num)));
    let block: [u8; BLOCK_BYTES] = bytes[..BLOCK_BYTES].try_into().expect("header block");
    decode_log_header(&block).expect("segment header decodes")
}

fn read_reached_halves(disk: &FaultDisk, path: &Path) -> (ReachedBlock, ReachedBlock) {
    let bytes = disk.read_bytes(&path.join("reached"));
    assert_eq!(bytes.len(), 2 * BLOCK_BYTES);
    let a: [u8; BLOCK_BYTES] = bytes[..BLOCK_BYTES].try_into().expect("slot 0");
    let b: [u8; BLOCK_BYTES] = bytes[BLOCK_BYTES..].try_into().expect("slot 1");
    (
        decode_reached(&a).expect("reached slot 0 decodes"),
        decode_reached(&b).expect("reached slot 1 decodes"),
    )
}

fn scan_all_rows(view: &dyn View) -> Vec<(Table, Vec<u8>, Value)> {
    let mut out = Vec::new();
    for table in DATA_TABLES {
        view.scan(table, &[], None, false, &mut |k, v| {
            out.push((table, k.to_vec(), v.clone()));
            ControlFlow::Continue(())
        })
        .expect("scan succeeds");
    }
    out
}

fn collect_lsns(log: Result<Log, StoreError>) -> Vec<u64> {
    log.expect("log opens")
        .map(|item| item.expect("log entry").lsn.0)
        .collect()
}

fn assert_damaged_msg(res: Result<Arc<Lane>, StoreError>, ctx: &str) -> String {
    match res {
        Err(StoreError::Damaged(msg)) => msg,
        Err(other) => panic!("expected Damaged for {ctx}, got {other:?}"),
        Ok(_) => panic!("expected Damaged for {ctx}, got Ok"),
    }
}

fn write_custom_manifest(disk: &FaultDisk, path: &Path, name: &str, m: &LaneManifest) {
    let bytes = encode_lane_manifest(m).expect("manifest encodes");
    disk.write_bytes_synced(&path.join(name), bytes);
}

fn write_custom_reached(disk: &FaultDisk, path: &Path, a: &ReachedBlock, b: &ReachedBlock) {
    let mut buf = Vec::with_capacity(2 * BLOCK_BYTES);
    buf.extend_from_slice(&encode_reached(a));
    buf.extend_from_slice(&encode_reached(b));
    disk.write_bytes_synced(&path.join("reached"), buf);
}

fn write_custom_seg(disk: &FaultDisk, path: &Path, hdr: &LogHeader, tail: &[u8]) {
    let mut buf = Vec::with_capacity(BLOCK_BYTES + tail.len());
    buf.extend_from_slice(&encode_log_header(hdr));
    buf.extend_from_slice(tail);
    disk.write_bytes_synced(&path.join(segment_filename(hdr.number)), buf);
}

/// Walks a segment from byte 4096 and returns all decoded frames with their start offsets.
fn walk_segment_frames(
    bytes: &[u8],
    seed: u64,
    lane_id: u32,
) -> Vec<(usize, u64, GroupKind, Lsn, Lsn, Lsn)> {
    let mut out = Vec::new();
    let mut off = BLOCK_BYTES;
    while off < bytes.len() {
        let Ok(frame) = lotaki_store::log::decode_group(&bytes[off..], seed, lane_id) else {
            break;
        };
        out.push((
            off,
            frame.hash,
            frame.kind,
            frame.first,
            frame.last,
            frame.flushed,
        ));
        off += frame.wire_len;
    }
    out
}

fn last_chain_hash(frames: &[(usize, u64, GroupKind, Lsn, Lsn, Lsn)]) -> u64 {
    frames
        .iter()
        .rev()
        .find(|(_, _, kind, _, _, _)| *kind == GroupKind::Transactions)
        .expect("at least one Transactions frame")
        .1
}

/// Custom reader that can fail `first` or `repeat` on demand.
struct FailingReader {
    first_mode: AtomicU64,
    repeat_fail: AtomicBool,
}

impl FailingReader {
    fn new() -> Self {
        Self {
            first_mode: AtomicU64::new(0),
            repeat_fail: AtomicBool::new(false),
        }
    }
}

impl Reader for FailingReader {
    fn first(&self, lsn: Lsn, bytes: &[u8]) -> Option<(usize, Vec<u64>)> {
        match self.first_mode.load(Ordering::SeqCst) {
            0 => Simple.first(lsn, bytes),
            1 => None,
            2 => Some((0, vec![1])),
            3 => Some((bytes.len().saturating_sub(1), vec![1])),
            4 => Some((bytes.len(), vec![999])),
            5 => Some((bytes.len(), Vec::new())),
            6 => Some((bytes.len(), vec![5, 3])),
            7 => Some((bytes.len(), vec![5, 5])),
            9 => Some((bytes.len().saturating_add(1), vec![7])),
            _ => Some((bytes.len(), vec![u64::MAX])),
        }
    }

    fn repeat(&self, lsn: Lsn, recs: &[u8], tables: &mut dyn Tables) -> Result<(), StoreError> {
        if self.repeat_fail.load(Ordering::SeqCst) {
            return Err(StoreError::Damaged("repeat failed".to_owned()));
        }
        Simple.repeat(lsn, recs, tables)
    }
}

// ---------------------------------------------------------------------------
// 1. Store promises (1..=22, 23) and real OsDisk smoke test
// ---------------------------------------------------------------------------

#[test]
fn store_promises_on_lane() {
    let counter = AtomicU64::new(0);
    lotaki_test::store::all(&|| {
        let id = counter.fetch_add(1, Ordering::Relaxed);
        let disk = FaultDisk::new();
        let path = format!("p_{id}");
        create_lane(&disk, &path, opts(64 * 1024 * 1024))
    });

    lotaki_test::store::promise_23(&|| {
        let id = counter.fetch_add(1, Ordering::Relaxed);
        let disk = FaultDisk::new();
        let path = format!("f_{id}");
        let lane = create_lane(&disk, &path, opts(64 * 1024 * 1024));
        let disk_fail = Arc::clone(&disk);
        let disk_limit = Arc::clone(&disk);
        let limit_counter = Arc::new(AtomicU64::new(0));
        FailureHarness {
            store: lane,
            fail_next: Box::new(move |point| match point {
                FailurePoint::LogWrite => {
                    disk_fail.fail_once(FaultOp::WriteAt, PathMatch::EndsWith(".log".to_owned()));
                }
                FailurePoint::LogSync => {
                    disk_fail.fail_once(FaultOp::SyncData, PathMatch::EndsWith(".log".to_owned()));
                }
                FailurePoint::AfterVisible => {
                    disk_fail
                        .fail_once(FaultOp::WriteAt, PathMatch::FileName("reached".to_owned()));
                }
            }),
            with_small_limit: Box::new(move |limit| {
                let n = limit_counter.fetch_add(1, Ordering::Relaxed);
                let mut o = opts(64 * 1024 * 1024);
                o.max_group_bytes = limit;
                create_lane(&disk_limit, &format!("fl_{id}_{n}"), o)
            }),
        }
    });

    // Real OsDisk roundtrip with automatic cleanup on drop.
    let tmp = TempDir::new("os_lane");
    let lane_path = tmp.path().join("lane");
    let os_disk: Arc<dyn Disk> = Arc::new(OsDisk::new());
    let lane = Lane::create(
        &lane_path,
        opts(SMALL_SEG),
        Arc::clone(&os_disk),
        simple_reader(),
    )
    .expect("create on OsDisk");
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("disk write");
    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Soon)
        .expect("soon write");
    assert_eq!(lane.flush(), Ok(Lsn(2)));
    assert_eq!(lane.newest(), Lsn(2));
    assert_eq!(lane.flushed(), Lsn(2));
    let view = lane.view().expect("view");
    assert_eq!(
        view.get(Table::Row, b"k1")
            .expect("get")
            .map(|v| v.contents),
        Some(b"v1".to_vec())
    );
    drop(view);
    lane.close().expect("close");

    let reopened = Lane::open(
        &lane_path,
        opts(SMALL_SEG),
        Arc::clone(&os_disk),
        simple_reader(),
    )
    .expect("reopen on OsDisk");
    assert_eq!(reopened.newest(), Lsn(2));
    assert_eq!(reopened.flushed(), Lsn(2));
    let view = reopened.view().expect("reopened view");
    assert_eq!(
        view.get(Table::Row, b"k2")
            .expect("get")
            .map(|v| v.contents),
        Some(b"v2".to_vec())
    );
    drop(view);
    reopened.close().expect("close reopened");
}

// ---------------------------------------------------------------------------
// 2. Recovery rules 23 to 27
// ---------------------------------------------------------------------------

#[test]
fn recovery_23_unproven_tail_gets_new_seed_and_checksums() {
    let disk = FaultDisk::new();
    let lane_path = PathBuf::from("r23");
    let lane = create_lane(&disk, "r23", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let seg1_before = disk.read_bytes(&lane_path.join(segment_filename(1)));
    let proven_offset = seg1_before.len();
    assert_eq!(proven_offset % BLOCK_BYTES, 0);
    let hdr1 = read_seg_header(&disk, &lane_path, 1);

    // Two chained unproven Save::Soon writes land on disk without reached/tables/manifest knowing.
    let gen_before = read_manifest(&disk, &lane_path, "lane.a").generation;
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Soon)
        .expect("tx 2 soon");
    lane.write(&[row_tx(3, 7, b"c", b"3")], Save::Soon)
        .expect("tx 3 soon");
    disk.sync_file_only(&lane_path.join(segment_filename(1)));
    let seg1_with_tail = disk.read_bytes(&lane_path.join(segment_filename(1)));
    let old_frames = walk_segment_frames(&seg1_with_tail, hdr1.seed, TEST_LANE_ID);
    let (_, old_tx2_hash, _, _, _, _) = old_frames
        .iter()
        .copied()
        .find(|(_, _, k, f, _, _)| *k == GroupKind::Transactions && *f == Lsn(2))
        .expect("tx 2 in segment 1");
    let (_, old_tx3_hash, _, _, _, _) = old_frames
        .iter()
        .copied()
        .find(|(_, _, k, f, _, _)| *k == GroupKind::Transactions && *f == Lsn(3))
        .expect("tx 3 in segment 1");

    disk.power_cut();
    drop(lane);

    let reopened = open_lane(&disk, "r23", opts(64 * 1024 * 1024)).expect("reopen");
    assert_eq!(reopened.newest(), Lsn(3));
    assert_eq!(reopened.flushed(), Lsn(3));
    let manifest = read_manifest(&disk, &lane_path, "lane.a");
    assert_eq!(manifest.generation, gen_before + 1);
    assert_eq!(manifest.logs.len(), 2);
    assert_eq!(manifest.logs[1].number, 2);
    assert_eq!(manifest.logs[1].prev_lsn, Lsn(1));

    // Old segment truncated to exact proven byte offset.
    let seg1_after = disk.read_bytes(&lane_path.join(segment_filename(1)));
    assert_eq!(seg1_after.len(), proven_offset);

    // New segment has a different seed and new checksums chained off proven_lsn.
    let hdr2 = read_seg_header(&disk, &lane_path, 2);
    assert_ne!(hdr2.seed, hdr1.seed);
    let seg2 = disk.read_bytes(&lane_path.join(segment_filename(2)));
    let new_frames = walk_segment_frames(&seg2, hdr2.seed, TEST_LANE_ID);
    let tx_frames: Vec<_> = new_frames
        .iter()
        .copied()
        .filter(|(_, _, k, _, _, _)| *k == GroupKind::Transactions)
        .collect();
    assert_eq!(tx_frames.len(), 2);
    let (_, new_tx2_hash, _, f2, l2, fl2) = tx_frames[0];
    let (_, new_tx3_hash, _, f3, l3, fl3) = tx_frames[1];
    assert_eq!((f2, l2, fl2), (Lsn(2), Lsn(2), Lsn(1)));
    assert_eq!((f3, l3, fl3), (Lsn(3), Lsn(3), Lsn(1)));
    assert_ne!(new_tx2_hash, old_tx2_hash);
    assert_ne!(new_tx3_hash, old_tx3_hash);

    // `view()` and `log_of()` expose all carried-over entries at segment 2 with new hashes.
    let v = reopened.view().expect("view");
    for (k, want) in [(b"a", b"1"), (b"b", b"2"), (b"c", b"3")] {
        assert_eq!(
            v.get(Table::Row, k).expect("get").map(|x| x.contents),
            Some(want.to_vec())
        );
    }
    drop(v);
    assert_eq!(collect_lsns(reopened.log_of(7, Lsn(0))), vec![1, 2, 3]);

    // Writing a new transaction after carry-over and reopening proves active.len was updated.
    reopened
        .write(&[row_tx(4, 7, b"d", b"4")], Save::Disk)
        .expect("tx 4 after carry-over");
    reopened.close().expect("close");
    let after_next = open_lane(&disk, "r23", opts(64 * 1024 * 1024)).expect("reopen after tx 4");
    assert_eq!(after_next.newest(), Lsn(4));
    assert_eq!(after_next.flushed(), Lsn(4));
    assert_eq!(collect_lsns(after_next.log(Lsn(0))), vec![1, 2, 3, 4]);
    assert_eq!(collect_lsns(after_next.log_of(7, Lsn(0))), vec![1, 2, 3, 4]);
    let v4 = after_next.view().expect("view 4");
    assert_eq!(
        v4.get(Table::Row, b"d").expect("get d").map(|x| x.contents),
        Some(b"4".to_vec())
    );
    drop(v4);
    after_next.close().expect("close after tx 4");

    // Sub-case: unproven tail starts right after segment header (proven_lsn == prev_lsn == 0).
    let disk2 = FaultDisk::new();
    let p2 = PathBuf::from("r23_zero");
    let lane2 = create_lane(&disk2, "r23_zero", opts(64 * 1024 * 1024));
    disk2.fail_once(FaultOp::SyncData, PathMatch::EndsWith(".log".to_owned()));
    let err = lane2.write(&[row_tx(1, 7, b"x", b"y")], Save::Disk);
    assert!(matches!(err, Err(StoreError::MaybeSaved(_))));
    disk2.sync_file_only(&p2.join(segment_filename(1)));
    disk2.power_cut();
    drop(lane2);

    let reopened2 = open_lane(&disk2, "r23_zero", opts(64 * 1024 * 1024)).expect("reopen 2");
    assert_eq!(reopened2.newest(), Lsn(1));
    assert_eq!(reopened2.flushed(), Lsn(1));
    assert_eq!(
        disk2.read_bytes(&p2.join(segment_filename(1))).len(),
        BLOCK_BYTES
    );
    assert_eq!(collect_lsns(reopened2.log_of(7, Lsn(0))), vec![1]);
    reopened2.close().expect("close 2");
}

#[test]
fn recovery_24_new_folder_and_missing_files() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "r24", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    // `.new` folder is removed on open and create, non-`.new` sibling stays untouched.
    disk.make_dir_synced(Path::new("r24.new"));
    disk.make_dir_synced(Path::new("keep_me"));
    let reopened = open_lane(&disk, "r24", opts(64 * 1024 * 1024)).expect("open removes .new");
    assert!(!disk.exists_raw(Path::new("r24.new")));
    assert!(disk.exists_raw(Path::new("keep_me")));
    reopened.close().expect("close");

    disk.make_dir_synced(Path::new("r24_create.new"));
    let created = create_lane(&disk, "r24_create", opts(64 * 1024 * 1024));
    assert!(!disk.exists_raw(Path::new("r24_create.new")));
    assert!(disk.exists_raw(Path::new("keep_me")));
    created.close().expect("close created");

    // Missing exactly one manifest copy succeeds and repairs it.
    for (missing, survivor) in [("lane.a", "lane.b"), ("lane.b", "lane.a")] {
        let kept = read_manifest(&disk, Path::new("r24"), survivor);
        disk.remove_file_raw(&Path::new("r24").join(missing));
        let ok = open_lane(&disk, "r24", opts(64 * 1024 * 1024)).expect("one manifest ok");
        assert!(disk.exists_raw(&Path::new("r24").join(missing)));
        let repaired = read_manifest(&disk, Path::new("r24"), missing);
        assert_eq!(repaired.logs, kept.logs);
        assert_eq!(repaired.lane_id, kept.lane_id);
        assert_eq!(repaired.db_id, kept.db_id);
        assert_eq!(repaired.generation, kept.generation + 1);
        assert_ne!(repaired.timeline, kept.timeline);
        ok.close().expect("close");
    }

    // Missing reached -> Damaged.
    let saved_reached = disk.read_bytes(Path::new("r24/reached"));
    disk.remove_file_raw(Path::new("r24/reached"));
    let msg = assert_damaged_msg(
        open_lane(&disk, "r24", opts(64 * 1024 * 1024)),
        "missing reached",
    );
    assert!(msg.contains("reached"), "msg: {msg}");
    disk.write_bytes_synced(Path::new("r24/reached"), saved_reached);

    // Missing both manifests -> Damaged.
    let saved_a = disk.read_bytes(Path::new("r24/lane.a"));
    let saved_b = disk.read_bytes(Path::new("r24/lane.b"));
    disk.remove_file_raw(Path::new("r24/lane.a"));
    disk.remove_file_raw(Path::new("r24/lane.b"));
    let msg_both = assert_damaged_msg(
        open_lane(&disk, "r24", opts(64 * 1024 * 1024)),
        "missing both manifests",
    );
    assert!(
        msg_both.contains("lane.a") && msg_both.contains("lane.b"),
        "msg: {msg_both}"
    );
    disk.write_bytes_synced(Path::new("r24/lane.a"), saved_a);
    disk.write_bytes_synced(Path::new("r24/lane.b"), saved_b);

    // Missing manifest-named log segment -> Damaged.
    let saved_log = disk.read_bytes(&Path::new("r24").join(segment_filename(1)));
    disk.remove_file_raw(&Path::new("r24").join(segment_filename(1)));
    let msg = assert_damaged_msg(
        open_lane(&disk, "r24", opts(64 * 1024 * 1024)),
        "missing log",
    );
    assert!(msg.contains("0000000001.log"), "msg: {msg}");
    disk.write_bytes_synced(&Path::new("r24").join(segment_filename(1)), saved_log);

    // Missing any single table folder or its contents -> Damaged, no other table deleted.
    for t in TABLE_NAMES {
        let tdir = Path::new("r24/tables").join(t);
        let snap = disk.snapshot_dir(&tdir);
        for (name, _) in &snap {
            disk.remove_file_raw(&tdir.join(name));
        }
        let msg = assert_damaged_msg(
            open_lane(&disk, "r24", opts(64 * 1024 * 1024)),
            &format!("empty table {t}"),
        );
        assert!(msg.contains(t), "msg for empty {t}: {msg}");
        disk.remove_dir_all_raw(&tdir);
        let msg2 = assert_damaged_msg(
            open_lane(&disk, "r24", opts(64 * 1024 * 1024)),
            &format!("missing table {t}"),
        );
        assert!(msg2.contains(t), "msg for missing {t}: {msg2}");
        for other in TABLE_NAMES {
            if other != t {
                assert!(disk.exists_raw(&Path::new("r24/tables").join(other)));
            }
        }
        disk.restore_dir(&tdir, &snap);
    }

    // Missing tables/ directory -> Damaged.
    disk.remove_dir_all_raw(Path::new("r24/tables"));
    let msg = assert_damaged_msg(
        open_lane(&disk, "r24", opts(64 * 1024 * 1024)),
        "missing tables",
    );
    assert!(msg.contains("tables"), "msg: {msg}");
}

#[test]
fn recovery_25_sync_reached_before_writing() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("r25");
    let lane = create_lane(&disk, "r25", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k", b"v")], Save::Disk)
        .expect("tx 1");
    let (r0, r1) = read_reached_halves(&disk, &path);
    drop(lane);

    // Dirty manifest copy so open must repair it, and kill after updating only one half of reached.
    disk.remove_file_raw(&path.join("lane.b"));
    let newer = ReachedBlock {
        counter: r0.counter.max(r1.counter) + 1,
        ..r1
    };
    let mut reached_bytes = Vec::with_capacity(2 * BLOCK_BYTES);
    reached_bytes.extend_from_slice(&encode_reached(&r0));
    reached_bytes.extend_from_slice(&encode_reached(&newer));
    disk.set_file_unsynced_only(&path.join("reached"), reached_bytes);

    disk.kill();
    disk.clear_op_log();
    let reopened = open_lane(&disk, "r25", opts(64 * 1024 * 1024)).expect("open");
    let ops = disk.take_op_log();
    let reached_path = path.join("reached");
    let first_sync = ops
        .iter()
        .position(|op| matches!(op, DiskOp::SyncAll(p) if p == &reached_path))
        .expect("SyncAll on reached must occur");
    let first_mut = ops
        .iter()
        .position(|op| op.is_mutation_inside(&path))
        .expect("open repairs lane.b or writes segment");
    assert!(
        first_sync < first_mut,
        "reached SyncAll ({first_sync}) must precede first mutation ({first_mut}): {ops:?}"
    );

    // Unsynced reached half was synced on open, so it survives a subsequent power cut.
    disk.kill();
    disk.power_cut();
    drop(reopened);
    let after_cut = open_lane(&disk, "r25", opts(64 * 1024 * 1024)).expect("reopen after cut");
    let (a, b) = read_reached_halves(&disk, &path);
    assert!(a.counter >= newer.counter && b.counter >= newer.counter);
    after_cut.close().expect("close");
}

#[test]
fn recovery_26_jump_bounds() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "r26", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k", b"1")], Save::Disk)
        .expect("tx 1");
    assert_eq!(lane.skip_to(Lsn(Lsn::LIMIT)), Err(StoreError::TooHigh));
    assert_eq!(lane.skip_to(Lsn(Lsn::LIMIT + 5)), Err(StoreError::TooHigh));
    assert_eq!(
        lane.skip_to(Lsn(1)),
        Err(StoreError::Backwards { next: Lsn(2) })
    );

    // Skip to 10, write real tx at 10, verify Record 27 jump works.
    lane.skip_to(Lsn(10)).expect("skip to 10");
    lane.write(&[row_tx(10, 7, b"k10", b"10")], Save::Disk)
        .expect("tx 10");
    let prev_tl = lane.timeline();
    assert_eq!(lane.newest(), Lsn(10));
    assert_eq!(lane.flushed(), Lsn(10));

    // Skip to near limit and write a real tx at LIMIT - 1, then skip_to(LIMIT) still TooHigh.
    lane.skip_to(Lsn(Lsn::LIMIT - 1))
        .expect("skip to LIMIT - 1");
    lane.write(&[row_tx(Lsn::LIMIT - 1, 7, b"klast", b"last")], Save::Disk)
        .expect("tx LIMIT - 1");
    assert_eq!(lane.next(), Lsn(Lsn::LIMIT));
    assert_eq!(lane.skip_to(Lsn(Lsn::LIMIT)), Err(StoreError::TooHigh));
    lane.close().expect("close");

    // Reopen preserves previous_timeline with last real tx LSN.
    let reopened = open_lane(&disk, "r26", opts(64 * 1024 * 1024)).expect("reopen");
    assert_eq!(
        reopened.previous_timeline(),
        Some((prev_tl, Lsn(Lsn::LIMIT - 1)))
    );
    reopened.close().expect("close");

    // Trailing Record 27 survives reopen cleanly.
    let disk2 = FaultDisk::new();
    let p2 = PathBuf::from("r26_tail");
    let lane2 = create_lane(&disk2, "r26_tail", opts(64 * 1024 * 1024));
    lane2
        .write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let tl2 = lane2.timeline();
    lane2.close().expect("close");

    let hdr = read_seg_header(&disk2, &p2, 1);
    let mut seg = disk2.read_bytes(&p2.join(segment_filename(1)));
    let frames = walk_segment_frames(&seg, hdr.seed, TEST_LANE_ID);
    let last_hash = last_chain_hash(&frames);
    let jump_payload = encode_jump_payload(Lsn(2), Lsn(50)).expect("jump payload");
    let (jump_frame, jump_hash) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(2),
        last: Lsn(2),
        flushed: Lsn(1),
        before: last_hash,
        lane_id: TEST_LANE_ID,
        seed: hdr.seed,
        contents: &jump_payload,
    })
    .expect("jump frame");
    let (fill, _) = encode_filling(
        (seg.len() + jump_frame.len()) as u64,
        Lsn(2),
        Lsn(1),
        jump_hash,
        TEST_LANE_ID,
        hdr.seed,
    )
    .expect("fill");
    seg.extend_from_slice(&jump_frame);
    seg.extend_from_slice(&fill);
    disk2.write_bytes_synced(&p2.join(segment_filename(1)), seg);

    let r2 = open_lane(&disk2, "r26_tail", opts(64 * 1024 * 1024)).expect("open trailing jump");
    assert_eq!(r2.next(), Lsn(50));
    assert_eq!(r2.newest(), Lsn(1));
    assert_eq!(r2.flushed(), Lsn(1));
    assert_eq!(r2.previous_timeline(), Some((tl2, Lsn(1))));
    assert_eq!(collect_lsns(r2.log(Lsn(0))), vec![1]);
    assert_eq!(collect_lsns(r2.log_of(7, Lsn(0))), vec![1]);
    r2.write(&[row_tx(50, 7, b"b", b"50")], Save::Disk)
        .expect("tx 50");
    assert_eq!(r2.newest(), Lsn(50));
    assert_eq!(collect_lsns(r2.log(Lsn(0))), vec![1, 50]);
    assert_eq!(collect_lsns(r2.log_of(7, Lsn(0))), vec![1, 50]);
    r2.close().expect("close r2");

    check_crafted_bad_jumps();
}

fn encode_raw_varint(mut v: u64) -> Vec<u8> {
    let mut body = Vec::new();
    while v >= 0x80 {
        let low = u8::try_from(v & 0x7F).expect("masked 7 bits");
        body.push(low | 0x80);
        v >>= 7;
    }
    body.push(u8::try_from(v).expect("final 7 bits"));
    body
}

fn check_crafted_bad_jumps() {
    // Crafted Record 27 with target <= last or target >= Lsn::LIMIT -> Damaged on open.
    for (label, target) in [("eq", 2u64), ("lt", 1u64), ("limit", Lsn::LIMIT)] {
        let bad_disk = FaultDisk::new();
        let bp = PathBuf::from(format!("r26_bad_{label}"));
        let bl = create_lane(
            &bad_disk,
            &format!("r26_bad_{label}"),
            opts(64 * 1024 * 1024),
        );
        bl.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
            .expect("tx 1");
        bl.close().expect("close");
        let bhdr = read_seg_header(&bad_disk, &bp, 1);
        let mut bseg = bad_disk.read_bytes(&bp.join(segment_filename(1)));
        let bframes = walk_segment_frames(&bseg, bhdr.seed, TEST_LANE_ID);
        let prev_hash = last_chain_hash(&bframes);
        let body = encode_raw_varint(target);
        let mut raw_jump = vec![SKIP_RECORD_KIND, u8::try_from(body.len()).expect("len")];
        raw_jump.extend_from_slice(&body);
        // Build frame bypassing validate_group by patching header and rehashing.
        let mut frame = Vec::with_capacity(GROUP_HEADER_BYTES + raw_jump.len());
        frame.extend_from_slice(&lotaki_store::log::GROUP_MAGIC);
        frame.extend_from_slice(&(u32::try_from(raw_jump.len()).expect("len")).to_le_bytes());
        frame.extend_from_slice(&2u64.to_le_bytes());
        frame.extend_from_slice(&2u64.to_le_bytes());
        frame.extend_from_slice(&1u64.to_le_bytes());
        frame.extend_from_slice(&prev_hash.to_le_bytes());
        frame.extend_from_slice(&TEST_LANE_ID.to_le_bytes());
        frame.extend_from_slice(&1u32.to_le_bytes());
        let body_sum = lotaki_store::xxh3::hash64_with_seed(&raw_jump, bhdr.seed);
        let sum = lotaki_store::xxh3::hash64_with_seed(&frame[..48], body_sum);
        frame.extend_from_slice(&sum.to_le_bytes());
        frame.extend_from_slice(&raw_jump);
        bseg.extend_from_slice(&frame);
        bad_disk.write_bytes_synced(&bp.join(segment_filename(1)), bseg);
        let msg = assert_damaged_msg(
            open_lane(
                &bad_disk,
                &format!("r26_bad_{label}"),
                opts(64 * 1024 * 1024),
            ),
            label,
        );
        assert!(msg.contains("bad jump"), "bad jump {label}: {msg}");
    }
}

#[test]
fn recovery_27_log_reaches_back_to_every_table() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("r27");
    let lane = create_lane(&disk, "r27", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let lag_snap = disk.snapshot_dir(&path.join("tables/row"));
    let lag_at_snap = disk.snapshot_dir(&path.join("tables/at"));

    // Write enough flushed transactions to roll into segment 2 and 3.
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    lane.write(&[row_tx(3, 7, b"c", b"3")], Save::Disk)
        .expect("tx 3");
    assert!(read_manifest(&disk, &path, "lane.a").logs.len() >= 2);
    let trimmed = lane.trim(Lsn(3)).expect("trim");
    assert!(trimmed >= Lsn(2));
    lane.close().expect("close");

    // Restoring a table lagging behind oldest.prev_lsn fails naming that table.
    let saved_row = disk.snapshot_dir(&path.join("tables/row"));
    disk.restore_dir(&path.join("tables/row"), &lag_snap);
    let msg = assert_damaged_msg(open_lane(&disk, "r27", opts(SMALL_SEG)), "lagging row");
    assert!(msg.contains("row"), "msg: {msg}");
    disk.restore_dir(&path.join("tables/row"), &saved_row);

    disk.restore_dir(&path.join("tables/at"), &lag_at_snap);
    let msg_at = assert_damaged_msg(open_lane(&disk, "r27", opts(SMALL_SEG)), "lagging at");
    assert!(msg_at.contains("at"), "msg: {msg_at}");
    // Confirm manifest refusing oldest.prev_lsn > 0 when table point is 0.
    let zero_disk = FaultDisk::new();
    let zp = PathBuf::from("r27_zero");
    let zl = create_lane(&zero_disk, "r27_zero", opts(SMALL_SEG));
    let zero_meta = zero_disk.snapshot_dir(&zp.join("tables/meta"));
    zl.write(&[row_tx(1, 7, b"x", b"1")], Save::Disk)
        .expect("tx 1");
    zl.write(&[row_tx(2, 7, b"y", b"2")], Save::Disk)
        .expect("tx 2");
    let _ = zl.trim(Lsn(2)).expect("trim");
    zl.close().expect("close");
    zero_disk.restore_dir(&zp.join("tables/meta"), &zero_meta);
    let msg_zero = assert_damaged_msg(
        open_lane(&zero_disk, "r27_zero", opts(SMALL_SEG)),
        "zero point",
    );
    assert!(msg_zero.contains("meta"), "msg: {msg_zero}");

    // Exact boundary oldest.prev_lsn == table.point.lsn opens cleanly, and a Record 27 jump
    // advances table points so a segment ending in Record 27 can be trimmed once tables pass it.
    let jdisk = FaultDisk::new();
    let jp = PathBuf::from("r27_jump");
    let jl = create_lane(&jdisk, "r27_jump", opts(SMALL_SEG));
    jl.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    jl.skip_to(Lsn(10)).expect("skip 10");
    jl.write(&[row_tx(10, 7, b"b", b"10")], Save::Disk)
        .expect("tx 10");
    jl.trim(Lsn(10)).expect("flush tables at 10");
    let seg_before_jump_trim = read_manifest(&jdisk, &jp, "lane.a").logs[0].number;
    assert!(seg_before_jump_trim >= 2);
    jl.close().expect("close jl");
    let jr = open_lane(&jdisk, "r27_jump", opts(SMALL_SEG)).expect("exact boundary opens");
    assert_eq!(jr.newest(), Lsn(10));
    jr.close().expect("close jr");

    // Trailing Record 27 jump placed in its own segment is trimmed after tables pass it.
    check_recovery_27_jump_trim();
}

fn check_recovery_27_jump_trim() {
    let j2 = FaultDisk::new();
    let jp2 = PathBuf::from("r27_seg_jump");
    let jl2 = create_lane(&j2, "r27_seg_jump", opts(SMALL_SEG));
    jl2.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    jl2.close().expect("close jl2");
    let m_j2 = read_manifest(&j2, &jp2, "lane.a");
    let seg2_entry = *m_j2.logs.last().expect("last");
    let seg2_num = seg2_entry.number;
    let hdr_j2 = read_seg_header(&j2, &jp2, seg2_num);
    let mut seg_j2 = j2.read_bytes(&jp2.join(segment_filename(seg2_num)));
    let frames_j2 = walk_segment_frames(&seg_j2, hdr_j2.seed, TEST_LANE_ID);
    let prev_h = frames_j2
        .iter()
        .rev()
        .find(|(_, _, kind, _, _, _)| *kind == GroupKind::Transactions)
        .map_or(seg2_entry.prev_hash, |f| f.1);
    let jump_lsn = seg2_entry.first_lsn;
    let payload = encode_jump_payload(jump_lsn, Lsn(20)).expect("jump");
    let (jf, jh) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: jump_lsn,
        last: jump_lsn,
        flushed: seg2_entry.prev_lsn,
        before: prev_h,
        lane_id: TEST_LANE_ID,
        seed: hdr_j2.seed,
        contents: &payload,
    })
    .expect("jump frame");
    let (fill, _) = encode_filling(
        (seg_j2.len() + jf.len()) as u64,
        jump_lsn,
        seg2_entry.prev_lsn,
        jh,
        TEST_LANE_ID,
        hdr_j2.seed,
    )
    .expect("fill");
    seg_j2.extend_from_slice(&jf);
    seg_j2.extend_from_slice(&fill);
    j2.write_bytes_synced(&jp2.join(segment_filename(seg2_num)), seg_j2);
    let rj2 = open_lane(&j2, "r27_seg_jump", opts(SMALL_SEG)).expect("open jump seg");
    assert_eq!(rj2.next(), Lsn(20));
    rj2.write(&[row_tx(20, 7, b"b", b"20")], Save::Disk)
        .expect("tx 20");
    let trimmed_j2 = rj2.trim(Lsn(20)).expect("trim past jump seg");
    assert!(trimmed_j2 >= Lsn(2), "trimmed_j2={trimmed_j2:?}");
    let after_m = read_manifest(&j2, &jp2, "lane.a");
    assert!(after_m.logs[0].number > seg2_num);
    rj2.close().expect("close rj2");
}

// ---------------------------------------------------------------------------
// 3. All 11 cases.md rows for piece 1.3
// ---------------------------------------------------------------------------

// covers: The disk refuses a flush
#[test]
fn case_disk_refuses_flush() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_flush");
    let lane = create_lane(&disk, "c_flush", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    disk.fail_once(FaultOp::SyncData, PathMatch::EndsWith(".log".to_owned()));
    let res = lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk);
    assert!(matches!(res, Err(StoreError::MaybeSaved(_))));
    assert!(matches!(
        lane.write(&[], Save::Disk),
        Err(StoreError::Stopped(_))
    ));
    // Reads remain available while stopped.
    let v = lane.view().expect("view while stopped");
    assert_eq!(
        v.get(Table::Row, b"k1").expect("get").map(|x| x.contents),
        Some(b"v1".to_vec())
    );
    assert_eq!(collect_lsns(lane.log(Lsn(0))), vec![1]);
    // Simulate OS delivering bytes before power cut: reopen carries unproven tx 2 into new segment.
    disk.sync_file_only(&path.join(segment_filename(1)));
    disk.power_cut();
    drop(v);
    drop(lane);
    let reopened = open_lane(&disk, "c_flush", opts(64 * 1024 * 1024)).expect("reopen");
    assert_eq!(reopened.newest(), Lsn(2));
    assert_eq!(read_manifest(&disk, &path, "lane.a").logs.len(), 2);
    reopened.close().expect("close");
}

// covers: Files of an older copy, or of another database, get mixed in
#[test]
fn case_mixed_files_refused() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_mixed");
    let lane = create_lane(&disk, "c_mixed", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k", b"v")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    // Wrong db_id in manifest.
    let orig_a = disk.read_bytes(&path.join("lane.a"));
    let orig_b = disk.read_bytes(&path.join("lane.b"));
    let mut wrong_db = read_manifest(&disk, &path, "lane.a");
    wrong_db.db_id = OTHER_DB_ID;
    write_custom_manifest(&disk, &path, "lane.a", &wrong_db);
    write_custom_manifest(&disk, &path, "lane.b", &wrong_db);
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_mixed", opts(64 * 1024 * 1024)),
        "manifest db_id",
    );
    assert!(msg.contains("manifest options mismatch"), "msg: {msg}");
    disk.write_bytes_synced(&path.join("lane.a"), orig_a.clone());
    disk.write_bytes_synced(&path.join("lane.b"), orig_b.clone());

    // Wrong lane_id in manifest.
    let mut wrong_lane = read_manifest(&disk, &path, "lane.a");
    wrong_lane.lane_id = OTHER_LANE_ID;
    write_custom_manifest(&disk, &path, "lane.a", &wrong_lane);
    write_custom_manifest(&disk, &path, "lane.b", &wrong_lane);
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_mixed", opts(64 * 1024 * 1024)),
        "manifest lane_id",
    );
    assert!(msg.contains("manifest options mismatch"), "msg: {msg}");
    disk.write_bytes_synced(&path.join("lane.a"), orig_a);
    disk.write_bytes_synced(&path.join("lane.b"), orig_b);

    // Wrong db_id in segment header.
    let orig_seg = disk.read_bytes(&path.join(segment_filename(1)));
    let mut bad_hdr = read_seg_header(&disk, &path, 1);
    bad_hdr.db_id = OTHER_DB_ID;
    write_custom_seg(&disk, &path, &bad_hdr, &orig_seg[BLOCK_BYTES..]);
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_mixed", opts(64 * 1024 * 1024)),
        "seg db_id",
    );
    assert!(msg.contains("segment header mismatch"), "msg: {msg}");
    disk.write_bytes_synced(&path.join(segment_filename(1)), orig_seg);

    // Wrong lane_id in reached.
    let (r0, r1) = read_reached_halves(&disk, &path);
    let bad_r = ReachedBlock {
        lane_id: OTHER_LANE_ID,
        ..r0
    };
    write_custom_reached(&disk, &path, &bad_r, &bad_r);
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_mixed", opts(64 * 1024 * 1024)),
        "reached lane_id",
    );
    assert!(msg.contains("reached id mismatch"), "msg: {msg}");
    write_custom_reached(&disk, &path, &r0, &r1);

    // Foreign orphan `.log` file at number 2 with wrong db_id.
    write_custom_seg(
        &disk,
        &path,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: 2,
            db_id: OTHER_DB_ID,
            seed: 42,
        },
        &[],
    );
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_mixed", opts(64 * 1024 * 1024)),
        "foreign orphan log",
    );
    assert!(msg.contains("foreign orphan log"), "msg: {msg}");
    disk.remove_file_raw(&path.join(segment_filename(2)));

    // Swapped table file from another database.
    let other_lane = create_lane(
        &disk,
        "c_mixed_other",
        LaneOptions {
            db_id: OTHER_DB_ID,
            ..opts(64 * 1024 * 1024)
        },
    );
    other_lane.close().expect("close other");
    let foreign_tbl = disk.snapshot_dir(Path::new("c_mixed_other/tables/row"));
    disk.restore_dir(&path.join("tables/row"), &foreign_tbl);
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_mixed", opts(64 * 1024 * 1024)),
        "foreign table",
    );
    assert!(msg.contains("id"), "msg: {msg}");
}

// covers: Leftovers of an unfinished write after a power cut
#[test]
fn case_unfinished_write_leftovers() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_left");
    let lane = create_lane(&disk, "c_left", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    // Append truncated garbage bytes after the flushed quiet mark.
    let mut seg = disk.read_bytes(&path.join(segment_filename(1)));
    seg.extend_from_slice(&[0xA7, 0x4C, 0x47, 0x72, 0x10, 0x00, 0x00]);
    disk.write_bytes_synced(&path.join(segment_filename(1)), seg);

    let reopened =
        open_lane(&disk, "c_left", opts(64 * 1024 * 1024)).expect("open ignores partial tail");
    assert_eq!(reopened.newest(), Lsn(1));
    assert_eq!(reopened.flushed(), Lsn(1));
    assert_eq!(read_manifest(&disk, &path, "lane.a").logs.len(), 2);
    reopened.close().expect("close");
}

// covers: The end of the newest log file is gone, after a repair of the file system or a copy that stopped
#[test]
fn case_missing_log_end_refused() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_trunc");
    let lane = create_lane(&disk, "c_trunc", opts(64 * 1024 * 1024));
    for i in 1..=4u64 {
        lane.write(
            &[row_tx(i, 7, format!("k{i}").as_bytes(), b"v")],
            Save::Disk,
        )
        .expect("write");
    }
    lane.close().expect("close");

    // Truncate newest segment back to only its header block (readable end = 0, expected = 4, missing = 4).
    let saved_seg = disk.read_bytes(&path.join(segment_filename(1)));
    disk.write_bytes_synced(
        &path.join(segment_filename(1)),
        saved_seg[..BLOCK_BYTES].to_vec(),
    );
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_trunc", opts(64 * 1024 * 1024)),
        "truncated log",
    );
    assert!(
        msg.contains("table") || msg.contains("reached"),
        "source missing: {msg}"
    );
    assert!(
        msg.contains("readable end 0"),
        "readable end missing: {msg}"
    );
    assert!(msg.contains("expected LSN 4"), "expected missing: {msg}");
    assert!(msg.contains("missing 4"), "missing count missing: {msg}");

    // Hash mismatch with expected == readable_end (0 missing).
    disk.write_bytes_synced(&path.join(segment_filename(1)), saved_seg);
    let (r0, r1) = read_reached_halves(&disk, &path);
    let bad_hash = ReachedBlock {
        group_hash: r0.group_hash ^ 0xFFFF,
        ..r0
    };
    write_custom_reached(&disk, &path, &bad_hash, &bad_hash);
    let msg_hash = assert_damaged_msg(
        open_lane(&disk, "c_trunc", opts(64 * 1024 * 1024)),
        "hash mismatch",
    );
    assert!(msg_hash.contains("reached"), "source missing: {msg_hash}");
    assert!(
        msg_hash.contains("hash mismatch"),
        "hash mismatch detail: {msg_hash}"
    );
    assert!(
        msg_hash.contains("missing 0"),
        "0 missing detail: {msg_hash}"
    );
    write_custom_reached(&disk, &path, &r0, &r1);
}

// covers: Somebody stores a value that looks like a piece of the log
#[test]
fn case_crafted_value_ignored() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "c_craft", opts(64 * 1024 * 1024));
    let (crafted, _) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(99),
        last: Lsn(99),
        flushed: Lsn(98),
        before: 0,
        lane_id: TEST_LANE_ID,
        seed: 12345,
        contents: b"fake",
    })
    .expect("crafted frame");
    lane.write(&[row_tx(1, 7, b"evil", &crafted)], Save::Disk)
        .expect("write crafted value");
    lane.close().expect("close");

    let reopened = open_lane(&disk, "c_craft", opts(64 * 1024 * 1024)).expect("reopen");
    assert_eq!(reopened.newest(), Lsn(1));
    assert_eq!(reopened.flushed(), Lsn(1));
    let v = reopened.view().expect("view");
    assert_eq!(
        v.get(Table::Row, b"evil").expect("get").map(|x| x.contents),
        Some(crafted)
    );
    reopened.close().expect("close");
}

// covers: Only the tables of a lane are left, after a copy that stopped or a cleanup by hand
#[test]
fn case_only_tables_left_refused() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_tables");
    let lane = create_lane(&disk, "c_tables", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k", b"v")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    disk.remove_file_raw(&path.join("lane.a"));
    disk.remove_file_raw(&path.join("lane.b"));
    disk.remove_file_raw(&path.join("reached"));
    disk.remove_file_raw(&path.join(segment_filename(1)));

    let msg = assert_damaged_msg(
        open_lane(&disk, "c_tables", opts(64 * 1024 * 1024)),
        "only tables left",
    );
    assert!(
        msg.contains("reached") || msg.contains("lane.a"),
        "msg: {msg}"
    );
    for t in TABLE_NAMES {
        assert!(
            disk.exists_raw(&path.join("tables").join(t)),
            "table folder {t} must not be deleted"
        );
    }
}

// covers: One table folder comes from an older copy
#[test]
fn case_older_table_folder_refused() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_old_tbl");
    let lane = create_lane(&disk, "c_old_tbl", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    lane.trim(Lsn(1)).expect("flush tables at 1");
    let snap_at_1 = disk.snapshot_dir(&path.join("tables/row"));
    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk)
        .expect("tx 2");
    lane.trim(Lsn(1)).expect("flush tables at 2");
    let snap_at_2 = disk.snapshot_dir(&path.join("tables/row"));
    lane.write(&[row_tx(3, 7, b"k3", b"v3")], Save::Disk)
        .expect("tx 3");
    let trimmed = lane.trim(Lsn(3)).expect("trim");
    assert!(trimmed >= Lsn(2));
    lane.close().expect("close");

    // 1. Trimmed-past table point -> Damaged naming the table.
    let latest = disk.snapshot_dir(&path.join("tables/row"));
    disk.restore_dir(&path.join("tables/row"), &snap_at_1);
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_old_tbl", opts(SMALL_SEG)),
        "trimmed past",
    );
    assert!(msg.contains("row"), "msg: {msg}");

    // 2. Valid lag (>= oldest.prev_lsn) replays cleanly.
    assert!(trimmed <= Lsn(3), "trimmed={trimmed:?}");
    disk.restore_dir(&path.join("tables/row"), &snap_at_2);
    let ok = open_lane(&disk, "c_old_tbl", opts(SMALL_SEG)).expect("valid lag replays");
    let v = ok.view().expect("view");
    assert_eq!(
        v.get(Table::Row, b"k3").expect("get").map(|x| x.contents),
        Some(b"v3".to_vec())
    );
    drop(v);
    ok.close().expect("close");
    let _ = latest;

    // 3. Table from another history at same LSN -> hash mismatch Damaged naming table.
    let alt = create_lane(&disk, "c_old_tbl_alt", opts(SMALL_SEG));
    alt.write(&[row_tx(1, 7, b"z1", b"1")], Save::Disk)
        .expect("alt 1");
    alt.write(&[row_tx(2, 7, b"z2", b"2")], Save::Disk)
        .expect("alt 2");
    alt.write(&[row_tx(3, 7, b"z3", b"3")], Save::Disk)
        .expect("alt 3");
    alt.trim(Lsn(1)).expect("flush alt tables");
    alt.close().expect("close alt");
    let alt_row = disk.snapshot_dir(Path::new("c_old_tbl_alt/tables/row"));
    disk.restore_dir(&path.join("tables/row"), &alt_row);
    let msg2 = assert_damaged_msg(
        open_lane(&disk, "c_old_tbl", opts(SMALL_SEG)),
        "other history",
    );
    assert!(msg2.contains("row"), "msg: {msg2}");
}

// covers: The power goes while a lane is being made
#[test]
fn case_power_cut_making_lane() {
    let disk = FaultDisk::new();
    disk.fail_once(FaultOp::Rename, PathMatch::Exact(PathBuf::from("c_make")));
    let err = Lane::create(
        "c_make",
        opts(64 * 1024 * 1024),
        as_disk(&disk),
        simple_reader(),
    );
    assert!(matches!(err, Err(StoreError::Io(_))));
    disk.power_cut();
    assert!(!disk.exists_raw(Path::new("c_make")));

    // Next start creates the lane cleanly and removes any leftover .new directory.
    disk.make_dir_synced(Path::new("c_make.new"));
    let lane = create_lane(&disk, "c_make", opts(64 * 1024 * 1024));
    assert!(!disk.exists_raw(Path::new("c_make.new")));
    assert_eq!(lane.newest(), Lsn(0));
    lane.close().expect("close");
}

// covers: The program is killed and started again, and then the power goes
#[test]
fn case_kill_restart_then_power_cut() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "c_kill", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk)
        .expect("tx 2");
    // Kill without close or power cut.
    disk.kill();
    drop(lane);

    // Restart syncs reached first, writes quiet mark, updates both halves.
    let reopened = open_lane(&disk, "c_kill", opts(64 * 1024 * 1024)).expect("restart");
    assert_eq!(reopened.newest(), Lsn(2));
    assert_eq!(reopened.flushed(), Lsn(2));
    let (ra, rb) = read_reached_halves(&disk, Path::new("c_kill"));
    assert_eq!(ra, rb);
    assert_eq!(ra.lsn, Lsn(2));
    let cm = read_manifest(&disk, Path::new("c_kill"), "lane.a");
    let last_seg_num = cm.logs.last().expect("last").number;
    let last_hdr = read_seg_header(&disk, Path::new("c_kill"), last_seg_num);
    let last_seg = disk.read_bytes(&Path::new("c_kill").join(segment_filename(last_seg_num)));
    let last_frames = walk_segment_frames(&last_seg, last_hdr.seed, TEST_LANE_ID);
    assert!(
        last_frames
            .iter()
            .any(|(_, _, k, _, _, _)| *k == GroupKind::Quiet),
        "restart must write a Quiet mark"
    );
    // Now power goes right after restart.
    disk.kill();
    disk.power_cut();
    drop(reopened);

    let after = open_lane(&disk, "c_kill", opts(64 * 1024 * 1024)).expect("reopen after power cut");
    assert_eq!(after.newest(), Lsn(2));
    assert_eq!(after.flushed(), Lsn(2));
    let v = after.view().expect("view");
    assert_eq!(
        v.get(Table::Row, b"k2").expect("get").map(|x| x.contents),
        Some(b"v2".to_vec())
    );
    after.close().expect("close");
}

// covers: Someone's position is asked for before their write is on the disk
#[test]
fn case_position_waits_for_flush() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_pos");
    let lane = create_lane(&disk, "c_pos", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    let at_before = disk.snapshot_dir(&path.join("tables/at"));

    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Soon)
        .expect("tx 2 soon");
    assert_eq!(lane.newest(), Lsn(2));
    assert_eq!(lane.flushed(), Lsn(1));
    assert_eq!(collect_lsns(lane.log(Lsn(0))), vec![1]);
    assert_eq!(collect_lsns(lane.log_of(7, Lsn(0))), vec![1]);
    // Persisted `at` table must not contain tx 2 before flush.
    assert_eq!(disk.snapshot_dir(&path.join("tables/at")), at_before);

    assert_eq!(lane.flush(), Ok(Lsn(2)));
    assert_eq!(collect_lsns(lane.log(Lsn(0))), vec![1, 2]);
    assert_eq!(collect_lsns(lane.log_of(7, Lsn(0))), vec![1, 2]);
    lane.close().expect("close");
}

// covers: The last write before a crash goes bad while the lane is quiet afterwards
#[test]
fn case_last_write_corrupted_while_quiet() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("c_quiet");
    let lane = create_lane(&disk, "c_quiet", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    let hdr1 = read_seg_header(&disk, &path, 1);
    let seg1 = disk.read_bytes(&path.join(segment_filename(1)));
    let (tx1_off, _, _, _, _, _) = walk_segment_frames(&seg1, hdr1.seed, TEST_LANE_ID)
        .into_iter()
        .find(|(_, _, k, _, _, _)| *k == GroupKind::Transactions)
        .expect("tx 1 frame");
    drop(lane);

    // Reopen writes a Quiet mark in segment 2 after tx 1.
    let reopened = open_lane(&disk, "c_quiet", opts(64 * 1024 * 1024)).expect("open");
    reopened.close().expect("close");

    // Flip a byte inside tx 1 in segment 1; next open must refuse with Damaged.
    disk.patch_bytes_synced(
        &path.join(segment_filename(1)),
        (tx1_off + 20) as u64,
        &[0xFF],
    );
    let msg = assert_damaged_msg(
        open_lane(&disk, "c_quiet", opts(64 * 1024 * 1024)),
        "corrupted tx 1",
    );
    assert!(
        msg.contains("0000000001.log") && msg.contains("damaged"),
        "msg: {msg}"
    );
}

// ---------------------------------------------------------------------------
// 4. Extra targeted Lane tests
// ---------------------------------------------------------------------------

#[test]
fn options_and_path_rules() {
    let disk = FaultDisk::new();
    let d = as_disk(&disk);

    // Invalid options refused on create and open.
    for bad in [
        LaneOptions {
            max_segment_bytes: 4_095,
            ..opts(SMALL_SEG)
        },
        LaneOptions {
            max_group_bytes: 56,
            ..opts(SMALL_SEG)
        },
        LaneOptions {
            reach_interval: Duration::ZERO,
            ..opts(SMALL_SEG)
        },
    ] {
        assert!(matches!(
            Lane::create("bad_opt", bad, Arc::clone(&d), simple_reader()),
            Err(StoreError::Io(_))
        ));
        assert!(matches!(
            Lane::open("bad_opt", bad, Arc::clone(&d), simple_reader()),
            Err(StoreError::Io(_))
        ));
    }

    // Empty parent path (single component name) works and creates spare when spare_bytes > 0.
    let mut with_spare = opts(SMALL_SEG);
    with_spare.spare_bytes = 256;
    let lane = create_lane(&disk, "solo", with_spare);
    assert_eq!(lane.path(), Path::new("solo"));
    assert_eq!(disk.read_bytes(Path::new("solo/spare")).len(), 256);
    lane.close().expect("close");

    // Creating on an existing path fails with Io.
    assert!(matches!(
        Lane::create("solo", with_spare, Arc::clone(&d), simple_reader()),
        Err(StoreError::Io(_))
    ));

    // Opening without spare succeeds.
    disk.remove_file_raw(Path::new("solo/spare"));
    let reopened = open_lane(&disk, "solo", opts(SMALL_SEG)).expect("open without spare");
    reopened.close().expect("close");

    // Open on missing path or regular file fails with Io.
    assert!(matches!(
        open_lane(&disk, "missing_lane", opts(SMALL_SEG)),
        Err(StoreError::Io(_))
    ));
    disk.write_bytes_synced(Path::new("plain_file"), b"hello".to_vec());
    assert!(matches!(
        open_lane(&disk, "plain_file", opts(SMALL_SEG)),
        Err(StoreError::Io(_))
    ));
}

#[test]
fn locking_rules() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "locked", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"k", b"v")], Save::Disk)
        .expect("tx 1");
    let err = expect_lane_err(open_lane(&disk, "locked", opts(SMALL_SEG)), "already open");
    assert_eq!(err, StoreError::Io("lane is already open".to_owned()));

    // Holding a View after dropping Lane keeps the lane locked.
    let view = lane.view().expect("view");
    drop(lane);
    let err2 = expect_lane_err(
        open_lane(&disk, "locked", opts(SMALL_SEG)),
        "view holds lock",
    );
    assert_eq!(err2, StoreError::Io("lane is already open".to_owned()));
    drop(view);

    // Holding a Log iterator after dropping Lane keeps the lane locked.
    let lane2 = open_lane(&disk, "locked", opts(SMALL_SEG)).expect("reopen after view drop");
    let iter = lane2.log(Lsn(0)).expect("log");
    drop(lane2);
    let err3 = expect_lane_err(
        open_lane(&disk, "locked", opts(SMALL_SEG)),
        "log holds lock",
    );
    assert_eq!(err3, StoreError::Io("lane is already open".to_owned()));
    drop(iter);

    let lane3 = open_lane(&disk, "locked", opts(SMALL_SEG)).expect("reopen after log drop");
    lane3.close().expect("close");
}

#[test]
fn timeline_and_close_rules() {
    let disk = FaultDisk::new();
    disk.push_seed(Ok(100)); // seg 1 seed
    disk.push_seed(Ok(55)); // create timeline
    let lane = create_lane(&disk, "tl", opts(SMALL_SEG));
    assert_eq!(lane.timeline(), 55);
    assert_eq!(lane.previous_timeline(), None);
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    // Tie-break when random_seed() equals old_manifest.timeline (55).
    disk.push_seed(Ok(55));
    let reopened = open_lane(&disk, "tl", opts(SMALL_SEG)).expect("reopen");
    assert_eq!(reopened.timeline(), 56);
    assert_eq!(reopened.previous_timeline(), Some((55, Lsn(1))));

    // Close on one Arc clone causes mutating ops on another clone to return Stopped.
    let clone = Arc::clone(&reopened);
    reopened.close().expect("close");
    assert!(matches!(
        clone.write(&[], Save::Disk),
        Err(StoreError::Stopped(_))
    ));
    assert!(matches!(clone.flush(), Err(StoreError::Stopped(_))));
    assert!(matches!(clone.skip_to(Lsn(5)), Err(StoreError::Stopped(_))));
    assert!(matches!(clone.trim(Lsn(5)), Err(StoreError::Stopped(_))));
    assert!(matches!(
        open_lane(&disk, "tl", opts(SMALL_SEG)),
        Err(StoreError::Io(_))
    ));
    drop(clone);

    // Closing a stopped lane returns Err(Stopped).
    let lane2 = open_lane(&disk, "tl", opts(SMALL_SEG)).expect("reopen 2");
    disk.fail_once(FaultOp::SyncData, PathMatch::EndsWith(".log".to_owned()));
    let _ = lane2.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk);
    assert!(matches!(lane2.close(), Err(StoreError::Stopped(_))));
}

#[test]
fn manifest_repair_and_validation() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("man");
    let lane = create_lane(&disk, "man", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let tbl_file = disk.first_table_file(&path, "row");
    lane.close().expect("close");

    let m = read_manifest(&disk, &path, "lane.a");
    // Higher generation wins.
    let older = LaneManifest {
        generation: m.generation - 1,
        timeline: m.timeline.wrapping_add(1),
        ..m.clone()
    };
    write_custom_manifest(&disk, &path, "lane.b", &older);
    // Leftover temp files cleaned up on open.
    disk.write_bytes_synced(&path.join("lane.a.tmp"), b"tmp".to_vec());
    disk.write_bytes_synced(&path.join("lane.b.tmp"), b"tmp".to_vec());
    let tbl_tmp = path.join("tables/row").join(format!("{tbl_file}.tmp"));
    disk.write_bytes_synced(&tbl_tmp, b"tmp".to_vec());
    let ok = open_lane(&disk, "man", opts(SMALL_SEG)).expect("higher gen wins");
    assert_eq!(ok.previous_timeline(), Some((m.timeline, Lsn(1))));
    assert!(!disk.exists_raw(&path.join("lane.a.tmp")));
    assert!(!disk.exists_raw(&path.join("lane.b.tmp")));
    assert!(!disk.exists_raw(&tbl_tmp));
    ok.close().expect("close");

    // Equal generation with differing bytes -> Damaged.
    let m2 = read_manifest(&disk, &path, "lane.a");
    let diff = LaneManifest {
        timeline: m2.timeline.wrapping_add(7),
        ..m2.clone()
    };
    write_custom_manifest(&disk, &path, "lane.b", &diff);
    let msg = assert_damaged_msg(
        open_lane(&disk, "man", opts(SMALL_SEG)),
        "equal gen mismatch",
    );
    assert!(msg.contains("manifest generation conflict"), "msg: {msg}");

    // Neither manifest readable -> Damaged.
    disk.write_bytes_synced(&path.join("lane.a"), b"bad".to_vec());
    disk.write_bytes_synced(&path.join("lane.b"), b"bad".to_vec());
    let msg2 = assert_damaged_msg(open_lane(&disk, "man", opts(SMALL_SEG)), "both corrupt");
    assert!(msg2.contains("no readable manifest"), "msg: {msg2}");
}

#[test]
fn reached_validation_and_worker() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("rch");
    let mut o = opts(SMALL_SEG);
    o.reach_interval = Duration::from_millis(20);
    let lane = create_lane(&disk, "rch", o);
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    std::thread::sleep(Duration::from_millis(80));
    let (a, b) = read_reached_halves(&disk, &path);
    assert!(
        a.lsn == Lsn(1) || b.lsn == Lsn(1),
        "worker should sync reached"
    );

    // Pending update arriving during worker sync_all is flushed next.
    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let fired = Arc::new(AtomicBool::new(false));
    let entered_c = Arc::clone(&entered);
    let release_c = Arc::clone(&release);
    let fired_c = Arc::clone(&fired);
    disk.set_sync_hook(Some(Arc::new(move |p| {
        if p.file_name().and_then(OsStr::to_str) == Some("reached")
            && !fired_c.swap(true, Ordering::SeqCst)
        {
            entered_c.wait();
            release_c.wait();
        }
    })));
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    entered.wait();
    lane.write(&[row_tx(3, 7, b"c", b"3")], Save::Disk)
        .expect("tx 3 queued during sync_all");
    release.wait();
    std::thread::sleep(Duration::from_millis(80));
    disk.set_sync_hook(None);
    let (a2, b2) = read_reached_halves(&disk, &path);
    assert!(
        a2.lsn == Lsn(3) || b2.lsn == Lsn(3),
        "tx 3 flushed after tx 2"
    );
    lane.close().expect("close");

    // Wrong length (truncated & extended) -> Damaged.
    let orig = disk.read_bytes(&path.join("reached"));
    disk.write_bytes_synced(&path.join("reached"), orig[..BLOCK_BYTES].to_vec());
    let msg = assert_damaged_msg(open_lane(&disk, "rch", o), "reached short");
    assert!(msg.contains("bad reached length"), "msg: {msg}");
    let mut extended = orig.clone();
    extended.push(0);
    disk.write_bytes_synced(&path.join("reached"), extended);
    let msg = assert_damaged_msg(open_lane(&disk, "rch", o), "reached long");
    assert!(msg.contains("bad reached length"), "msg: {msg}");
    disk.write_bytes_synced(&path.join("reached"), orig);

    // Equal counter with different (lsn, hash) -> Damaged.
    let (r0, r1) = read_reached_halves(&disk, &path);
    let conflict = ReachedBlock {
        counter: r0.counter,
        lsn: Lsn(r0.lsn.0 + 1),
        group_hash: 999,
        ..r0
    };
    write_custom_reached(&disk, &path, &r0, &conflict);
    let msg = assert_damaged_msg(open_lane(&disk, "rch", o), "reached conflict");
    assert!(msg.contains("reached counter conflict"), "msg: {msg}");

    // One corrupt half with valid other half recovers and repairs both halves.
    let mut one_bad = encode_reached(&r0).to_vec();
    one_bad.extend_from_slice(&[0xFF; BLOCK_BYTES]);
    disk.write_bytes_synced(&path.join("reached"), one_bad);
    let ok = open_lane(&disk, "rch", o).expect("one good half recovers");
    let (na, nb) = read_reached_halves(&disk, &path);
    assert_eq!(na, nb);
    ok.close().expect("close");

    // Both halves corrupt -> Damaged.
    disk.write_bytes_synced(&path.join("reached"), vec![0xEE; 2 * BLOCK_BYTES]);
    let msg = assert_damaged_msg(open_lane(&disk, "rch", o), "both reached bad");
    assert!(msg.contains("no readable reached half"), "msg: {msg}");

    // Counter == u64::MAX overflow stops lane cleanly without modifying reached.
    let max_r = ReachedBlock {
        counter: u64::MAX,
        ..r1
    };
    write_custom_reached(&disk, &path, &max_r, &max_r);
    let err = expect_lane_err(open_lane(&disk, "rch", o), "overflow refused");
    assert!(matches!(err, StoreError::Io(_)));
}

#[test]
fn worker_sync_all_failure_stops_lane() {
    let disk = FaultDisk::new();
    let mut o = opts(SMALL_SEG);
    o.reach_interval = Duration::from_millis(20);
    let lane = create_lane(&disk, "wfail", o);
    disk.fail_once(FaultOp::SyncAll, PathMatch::FileName("reached".to_owned()));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1 durable");
    std::thread::sleep(Duration::from_millis(80));
    assert!(matches!(
        lane.write(&[], Save::Disk),
        Err(StoreError::Stopped(_))
    ));
}

#[test]
fn segment_rotation_and_header_only() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("rot");
    let lane = create_lane(&disk, "rot", opts(SMALL_SEG));
    // Save::Soon must NOT rotate even past max_segment_bytes.
    lane.write(&[row_tx(1, 7, b"a", &vec![b'x'; 5_000])], Save::Soon)
        .expect("soon large");
    assert_eq!(read_manifest(&disk, &path, "lane.a").logs.len(), 1);
    assert_eq!(lane.flush(), Ok(Lsn(1)));
    // Flushing alone doesn't rotate; next Save::Disk does.
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2 rotates");
    let m = read_manifest(&disk, &path, "lane.a");
    assert!(m.logs.len() >= 2);
    lane.close().expect("close");

    // Reopen creates header-only segment? Tamper segment 1's end before next log() verifies rule 6.
    let reopened = open_lane(&disk, "rot", opts(SMALL_SEG)).expect("reopen");
    let hdr1 = read_seg_header(&disk, &path, 1);
    let seg1 = disk.read_bytes(&path.join(segment_filename(1)));
    let (off, _, _, _, _, _) = walk_segment_frames(&seg1, hdr1.seed, TEST_LANE_ID)[0];
    disk.patch_bytes_synced(&path.join(segment_filename(1)), (off + 20) as u64, &[0xFF]);
    let mut it = reopened.log(Lsn(0)).expect("log starts");
    assert!(matches!(it.next(), Some(Err(StoreError::Damaged(_)))));
    let mut it_of = reopened.log_of(7, Lsn(0)).expect("log_of starts");
    assert!(matches!(it_of.next(), Some(Err(StoreError::Damaged(_)))));
}

#[test]
fn orphan_and_foreign_log_files() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("orph");
    let lane = create_lane(&disk, "orph", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    let trimmed = lane.trim(Lsn(2)).expect("trim");
    assert!(trimmed >= Lsn(2));
    lane.close().expect("close");

    let m = read_manifest(&disk, &path, "lane.a");
    let first = m.logs[0].number;
    let last = m.logs.last().expect("logs non-empty").number;

    // Non-canonical `.log` names -> Damaged.
    for bad in ["foo.log", "1.log", "0000000000.log"] {
        disk.write_bytes_synced(&path.join(bad), b"x".to_vec());
        let msg = assert_damaged_msg(open_lane(&disk, "orph", opts(SMALL_SEG)), bad);
        assert!(msg.contains("non-canonical log filename"), "msg: {msg}");
        disk.remove_file_raw(&path.join(bad));
    }

    // Number > last + 1 -> Damaged.
    let far = path.join(segment_filename(last + 2));
    write_custom_seg(
        &disk,
        &path,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: last + 2,
            db_id: TEST_DB_ID,
            seed: 7,
        },
        &[],
    );
    let msg = assert_damaged_msg(open_lane(&disk, "orph", opts(SMALL_SEG)), "last + 2");
    assert!(msg.contains("gap or future"), "msg: {msg}");
    disk.remove_file_raw(&far);

    // last + 1 with torn header is removed on open.
    let next_p = path.join(segment_filename(last + 1));
    disk.write_bytes_synced(&next_p, vec![0xAA; 100]);
    let ok = open_lane(&disk, "orph", opts(SMALL_SEG)).expect("torn last+1 removed");
    assert!(!disk.exists_raw(&next_p));
    ok.close().expect("close");

    // Re-read last after reopen.
    let last2 = read_manifest(&disk, &path, "lane.a")
        .logs
        .last()
        .expect("last")
        .number;
    let next_p2 = path.join(segment_filename(last2 + 1));
    write_custom_seg(
        &disk,
        &path,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: last2 + 1,
            db_id: TEST_DB_ID,
            seed: 9,
        },
        &[],
    );
    let ok2 = open_lane(&disk, "orph", opts(SMALL_SEG)).expect("matching last+1 removed");
    assert!(!disk.exists_raw(&next_p2));
    ok2.close().expect("close");

    // `< first` matching header removed on open; corrupt `< first` -> Damaged.
    assert!(first > 1, "expected trimmed first > 1, got {first}");
    let old_p = path.join(segment_filename(first - 1));
    disk.write_bytes_synced(&old_p, vec![0xBB; 100]);
    let msg = assert_damaged_msg(open_lane(&disk, "orph", opts(SMALL_SEG)), "corrupt < first");
    assert!(msg.contains("corrupt old orphan log"), "msg: {msg}");
    write_custom_seg(
        &disk,
        &path,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: first - 1,
            db_id: TEST_DB_ID,
            seed: 11,
        },
        &[],
    );
    let ok3 = open_lane(&disk, "orph", opts(SMALL_SEG)).expect("matching < first removed");
    assert!(!disk.exists_raw(&old_p));
    ok3.close().expect("close");
}

#[test]
fn damaged_filling_skip() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("dfill");
    let lane = create_lane(&disk, "dfill", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    lane.close().expect("close");

    let hdr = read_seg_header(&disk, &path, 1);
    let seg = disk.read_bytes(&path.join(segment_filename(1)));
    let frames = walk_segment_frames(&seg, hdr.seed, TEST_LANE_ID);
    let (fill_off, _, kind, _, _, _) = frames[1];
    assert_eq!(kind, GroupKind::Filling);
    assert!(BLOCK_BYTES - (fill_off % BLOCK_BYTES) >= GROUP_HEADER_BYTES);

    // Corrupt a byte inside the Filling frame; open skips to next 4K block (tx 2).
    let mut bad = seg.clone();
    bad[fill_off + 10] ^= 0xFF;
    disk.write_bytes_synced(&path.join(segment_filename(1)), bad);
    let ok = open_lane(&disk, "dfill", opts(64 * 1024 * 1024)).expect("skips damaged filling");
    assert_eq!(ok.newest(), Lsn(2));
    ok.close().expect("close");

    // Corrupt both filling and the next block -> Damaged.
    let mut bad2 = seg;
    bad2[fill_off + 10] ^= 0xFF;
    let next_4k = fill_off.next_multiple_of(BLOCK_BYTES);
    bad2[next_4k + 10] ^= 0xFF;
    disk.write_bytes_synced(&path.join(segment_filename(1)), bad2);
    let msg = assert_damaged_msg(
        open_lane(&disk, "dfill", opts(64 * 1024 * 1024)),
        "bad after filling",
    );
    assert!(
        msg.contains("expected LSN 2")
            && msg.contains("readable end 1")
            && msg.contains("missing 1"),
        "msg: {msg}"
    );
}

#[test]
fn max_group_bytes_scope() {
    let disk = FaultDisk::new();
    let tx = row_tx(1, 7, b"k", b"v");
    let tx_len = GROUP_HEADER_BYTES + tx.records.len();
    // Exact limit fits tx frame even though trailing Filling takes it to 4096 bytes.
    let mut o = opts(64 * 1024 * 1024);
    o.max_group_bytes = tx_len;
    let lane = create_lane(&disk, "mgb", o);
    lane.write(std::slice::from_ref(&tx), Save::Disk)
        .expect("filling excluded from max_group_bytes");

    // Record 27 + Transactions combined size IS checked against max_group_bytes.
    lane.skip_to(Lsn(10)).expect("skip to 10");
    let tx10 = row_tx(10, 7, b"k2", b"v2");
    assert_eq!(lane.write(&[tx10], Save::Disk), Err(StoreError::TooBig));
    assert_eq!(lane.newest(), Lsn(1));
    assert_eq!(lane.next(), Lsn(10));
    lane.close().expect("close");
}

#[test]
fn drop_range_persistence_and_failure() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "drop_r", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let drop_tx = make_tx(
        2,
        &[7],
        vec![Change::DropRange {
            table: Table::Row,
            from: b"a".to_vec(),
            to: b"z".to_vec(),
        }],
    );
    // DropRange with Save::Soon still forces a flush and persists tables/row on disk.
    let row_before = disk.snapshot_dir(Path::new("drop_r/tables/row"));
    lane.write(&[drop_tx], Save::Soon).expect("drop range soon");
    assert_eq!(lane.flushed(), Lsn(2));
    assert_ne!(
        disk.snapshot_dir(Path::new("drop_r/tables/row")),
        row_before,
        "tables/row must persist after DropRange with Save::Soon"
    );

    // Failure during DropRange table flush stops the lane while returning Ok(()).
    disk.fail_once(
        FaultOp::SyncAll,
        PathMatch::Contains("tables/row".to_owned()),
    );
    let drop_tx2 = make_tx(
        3,
        &[7],
        vec![Change::DropRange {
            table: Table::Row,
            from: b"a".to_vec(),
            to: b"z".to_vec(),
        }],
    );
    assert_eq!(lane.write(&[drop_tx2], Save::Disk), Ok(()));
    assert!(matches!(
        lane.write(&[], Save::Disk),
        Err(StoreError::Stopped(_))
    ));
}

#[test]
fn reader_validation_on_write_and_open() {
    let disk = FaultDisk::new();
    let reader = Arc::new(FailingReader::new());
    let d = as_disk(&disk);
    let r_owned = Arc::clone(&reader);
    let r: Arc<dyn Reader> = r_owned;
    let lane =
        Lane::create("rd", opts(64 * 1024 * 1024), Arc::clone(&d), Arc::clone(&r)).expect("create");
    let tx = row_tx(1, 7, b"a", b"1");
    for mode in 1..=4u64 {
        reader.first_mode.store(mode, Ordering::SeqCst);
        assert_eq!(
            lane.write(std::slice::from_ref(&tx), Save::Disk),
            Err(StoreError::BadRecords)
        );
    }
    reader.first_mode.store(0, Ordering::SeqCst);
    lane.write(&[tx], Save::Disk).expect("valid write");
    assert_eq!(lane.newest(), Lsn(1));
    lane.close().expect("close");

    // Reader::first failing on checksum-valid group during open -> Damaged.
    for mode in [1u64, 2, 3, 5, 6, 7, 8] {
        reader.first_mode.store(mode, Ordering::SeqCst);
        let res = Lane::open("rd", opts(64 * 1024 * 1024), Arc::clone(&d), Arc::clone(&r));
        assert!(matches!(res, Err(StoreError::Damaged(_))), "mode {mode}");
    }
    reader.first_mode.store(0, Ordering::SeqCst);

    // Reader::repeat error propagates on open when a table needs replay.
    let path = PathBuf::from("rd");
    let lane2 =
        Lane::open("rd", opts(64 * 1024 * 1024), Arc::clone(&d), Arc::clone(&r)).expect("reopen");
    let snap = disk.snapshot_dir(&path.join("tables/row"));
    lane2
        .write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    lane2.close().expect("close");
    disk.restore_dir(&path.join("tables/row"), &snap);
    reader.repeat_fail.store(true, Ordering::SeqCst);
    let res = Lane::open("rd", opts(64 * 1024 * 1024), Arc::clone(&d), Arc::clone(&r));
    assert!(matches!(res, Err(StoreError::Damaged(_))));
}

#[test]
fn log_and_log_of_edges_and_trim_across_jump() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "trimj", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 8, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    // Open iterator keeps reading even after trim deletes its segment.
    let it = lane.log(Lsn(0)).expect("open log");
    lane.skip_to(Lsn(20)).expect("skip 20");
    lane.write(&[row_tx(20, 7, b"c", b"20")], Save::Disk)
        .expect("tx 20");
    let oldest = lane
        .trim(Lsn(100))
        .expect("trim keeps newest real tx segment");
    assert!(oldest <= Lsn(20));
    assert_eq!(collect_lsns(Ok(it)), vec![1, 2]);
    assert!(matches!(lane.log(Lsn(0)), Err(StoreError::Trimmed { .. })));
    assert_eq!(collect_lsns(lane.log(Lsn(20))), Vec::<u64>::new());
    assert_eq!(collect_lsns(lane.log_of(7, Lsn(20))), Vec::<u64>::new());
    assert_eq!(
        collect_lsns(lane.log_of(7, oldest.0.checked_sub(1).map_or(Lsn(0), Lsn))),
        vec![20]
    );
    lane.close().expect("close");
}

#[test]
fn damaged_error_hides_seed_and_keys() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("secret");
    let secret_seed: u64 = 0x5152_5354_5556_5758;
    let secret_key = b"alice_private_ssn";
    disk.push_seed(Ok(secret_seed));
    let lane = create_lane(&disk, "secret", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, secret_key, b"val")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    let seg_path = path.join(segment_filename(1));
    disk.patch_bytes_synced(&seg_path, BLOCK_BYTES as u64 + 10, &[0xFF]);
    let msg = assert_damaged_msg(
        open_lane(&disk, "secret", opts(64 * 1024 * 1024)),
        "corrupt",
    );
    assert!(!msg.contains(&secret_seed.to_string()), "seed dec leaked");
    assert!(
        !msg.contains(&format!("{secret_seed:x}")),
        "seed hex leaked"
    );
    assert!(!msg.contains("alice_private_ssn"), "key leaked");
}

#[test]
fn table_file_corruption_via_read_dir() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("tcor");
    let lane = create_lane(&disk, "tcor", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k", b"v")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    let file_name = disk.first_table_file(&path, "row");
    let full = path.join("tables/row").join(&file_name);
    let orig = disk.read_bytes(&full);

    // Flipped magic byte.
    let mut bad_magic = orig.clone();
    bad_magic[0] ^= 0x01;
    disk.write_bytes_synced(&full, bad_magic);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tcor", opts(64 * 1024 * 1024)),
        "bad magic",
    );
    assert!(msg.contains("magic"), "msg: {msg}");

    // Flipped checksum byte.
    let mut bad_sum = orig.clone();
    let last_idx = bad_sum.len() - 1;
    bad_sum[last_idx] ^= 0x80;
    disk.write_bytes_synced(&full, bad_sum);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tcor", opts(64 * 1024 * 1024)),
        "bad checksum",
    );
    assert!(msg.contains("sum"), "msg: {msg}");

    // Truncated file.
    disk.write_bytes_synced(&full, orig[..orig.len() - 1].to_vec());
    let msg = assert_damaged_msg(
        open_lane(&disk, "tcor", opts(64 * 1024 * 1024)),
        "truncated",
    );
    assert!(
        msg.contains("truncated") || msg.contains("sum"),
        "msg: {msg}"
    );

    // Extra trailing byte.
    let mut extra = orig.clone();
    extra.push(0);
    disk.write_bytes_synced(&full, extra);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tcor", opts(64 * 1024 * 1024)),
        "extra byte",
    );
    assert!(msg.contains("sum"), "msg: {msg}");

    disk.write_bytes_synced(&full, orig);
}

#[test]
fn partial_table_lag_replay_and_save_soon_isolation() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("replay");
    let lane = create_lane(&disk, "replay", opts(64 * 1024 * 1024));
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    let snap_row = disk.snapshot_dir(&path.join("tables/row"));
    let snap_at = disk.snapshot_dir(&path.join("tables/at"));

    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk)
        .expect("tx 2");
    lane.write(&[row_tx(3, 8, b"k3", b"v3")], Save::Disk)
        .expect("tx 3");
    let expected = scan_all_rows(&*lane.view().expect("view"));

    // Unflushed Save::Soon must never reach persisted table files.
    let table_snap_before = disk.snapshot_dir(&path.join("tables/row"));
    lane.write(&[row_tx(4, 7, b"k4", b"v4")], Save::Soon)
        .expect("tx 4 soon");
    assert_eq!(
        disk.snapshot_dir(&path.join("tables/row")),
        table_snap_before
    );

    disk.power_cut();
    drop(lane);

    // Restore lagging row & at tables and verify clean replay.
    disk.restore_dir(&path.join("tables/row"), &snap_row);
    disk.restore_dir(&path.join("tables/at"), &snap_at);
    let reopened = open_lane(&disk, "replay", opts(64 * 1024 * 1024)).expect("replay ok");
    assert_eq!(reopened.newest(), Lsn(3));
    assert_eq!(reopened.flushed(), Lsn(3));
    assert_eq!(scan_all_rows(&*reopened.view().expect("view")), expected);
    assert_eq!(collect_lsns(reopened.log_of(7, Lsn(0))), vec![1, 2]);
    assert_eq!(collect_lsns(reopened.log_of(8, Lsn(0))), vec![3]);
    reopened.close().expect("close");
}

#[test]
fn failed_open_releases_lock() {
    let disk = FaultDisk::new();
    let lane = create_lane(&disk, "fopen", opts(64 * 1024 * 1024));
    lane.close().expect("close");
    disk.fail_once(FaultOp::SyncAll, PathMatch::FileName("reached".to_owned()));
    assert!(matches!(
        open_lane(&disk, "fopen", opts(64 * 1024 * 1024)),
        Err(StoreError::Io(_))
    ));
    let reopened = open_lane(&disk, "fopen", opts(64 * 1024 * 1024)).expect("lock released");
    reopened.close().expect("close");
}

#[test]
fn trailing_damage_forward_scan() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("tdam");
    let lane = create_lane(&disk, "tdam", opts(64 * 1024 * 1024));
    // Group with 2 transactions: LSN 1 and 2 in one frame.
    let g = vec![row_tx(1, 7, b"a", b"1"), row_tx(2, 7, b"b", b"2")];
    lane.write(&g, Save::Disk).expect("group 1..=2");
    lane.close().expect("close");

    let hdr = read_seg_header(&disk, &path, 1);
    let base_seg = disk.read_bytes(&path.join(segment_filename(1)));
    let frames = walk_segment_frames(&base_seg, hdr.seed, TEST_LANE_ID);
    let last_hash = last_chain_hash(&frames);

    // 1. max_claimed_flushed pointing beyond last_chain_lsn -> Damaged.
    let (bad_fl_frame, _) =
        encode_filling(0, Lsn(10), Lsn(9), last_hash, TEST_LANE_ID, hdr.seed).expect("fill");
    let mut seg1 = base_seg.clone();
    seg1.extend_from_slice(&[0xFF; 64]);
    let pad1 = seg1.len().next_multiple_of(BLOCK_BYTES) - seg1.len();
    seg1.resize(seg1.len() + pad1, 0);
    seg1.extend_from_slice(&bad_fl_frame);
    disk.write_bytes_synced(&path.join(segment_filename(1)), seg1);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tdam", opts(64 * 1024 * 1024)),
        "claimed beyond",
    );
    assert!(
        msg.contains("claimed flushed")
            && msg.contains("expected LSN 9")
            && msg.contains("readable end 2")
            && msg.contains("missing 7"),
        "msg: {msg}"
    );

    // 2. max_claimed_flushed pointing inside a multi-tx group (LSN 1) -> Damaged.
    let (mid_frame, _) =
        encode_filling(0, Lsn(2), Lsn(1), last_hash, TEST_LANE_ID, hdr.seed).expect("mid fill");
    let mut seg2 = base_seg.clone();
    seg2.extend_from_slice(&[0xFF; 64]);
    let pad2 = seg2.len().next_multiple_of(BLOCK_BYTES) - seg2.len();
    seg2.resize(seg2.len() + pad2, 0);
    seg2.extend_from_slice(&mid_frame);
    disk.write_bytes_synced(&path.join(segment_filename(1)), seg2);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tdam", opts(64 * 1024 * 1024)),
        "claimed mid-group",
    );
    assert!(
        msg.contains("claimed flushed")
            && msg.contains("invalid chain boundary")
            && msg.contains("LSN 1")
            && msg.contains("readable end 2")
            && msg.contains("missing 0"),
        "msg: {msg}"
    );

    // 3. Valid max_claimed_flushed == 2 raises proven_lsn and survives reopen.
    let (ok_frame, _) =
        encode_filling(0, Lsn(2), Lsn(2), last_hash, TEST_LANE_ID, hdr.seed).expect("ok fill");
    let mut seg3 = base_seg;
    seg3.extend_from_slice(&[0xFF; 64]);
    let pad3 = seg3.len().next_multiple_of(BLOCK_BYTES) - seg3.len();
    seg3.resize(seg3.len() + pad3, 0);
    seg3.extend_from_slice(&ok_frame);
    disk.write_bytes_synced(&path.join(segment_filename(1)), seg3);
    let ok = open_lane(&disk, "tdam", opts(64 * 1024 * 1024)).expect("valid claimed flushed");
    assert_eq!(ok.newest(), Lsn(2));
    assert_eq!(ok.flushed(), Lsn(2));
    ok.close().expect("close");
}

#[test]
fn header_only_segments_and_two_block_filling_skip() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("ho");
    let lane = create_lane(&disk, "ho", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let hdr1 = read_seg_header(&disk, &path, 1);
    let seg1 = disk.read_bytes(&path.join(segment_filename(1)));
    let tx1_hash = walk_segment_frames(&seg1, hdr1.seed, TEST_LANE_ID)[0].1;
    let m1 = read_manifest(&disk, &path, "lane.a");
    let seg2_num = m1.logs.last().expect("logs").number + 1;
    lane.close().expect("close");

    // Append header-only final segment matching tx 1 end.
    write_custom_seg(
        &disk,
        &path,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: seg2_num,
            db_id: TEST_DB_ID,
            seed: 555,
        },
        &[],
    );
    let mut m_ho = read_manifest(&disk, &path, "lane.a");
    m_ho.generation += 1;
    m_ho.logs.push(LogFileEntry {
        number: seg2_num,
        first_lsn: Lsn(2),
        prev_lsn: Lsn(1),
        prev_hash: tx1_hash,
    });
    write_custom_manifest(&disk, &path, "lane.a", &m_ho);
    write_custom_manifest(&disk, &path, "lane.b", &m_ho);
    let ok = open_lane(&disk, "ho", opts(SMALL_SEG)).expect("header-only final segment valid");
    assert_eq!(ok.newest(), Lsn(1));
    ok.close().expect("close");

    // Damaged Filling with < 56 bytes left in 4K block skips to next_4k + 4096 (two-block skip).
    check_two_block_filling_skip();
}

fn check_two_block_filling_skip() {
    let disk2 = FaultDisk::new();
    let p2 = PathBuf::from("ho2");
    let l2 = create_lane(&disk2, "ho2", opts(64 * 1024 * 1024));
    l2.close().expect("close");
    let hdr = read_seg_header(&disk2, &p2, 1);
    // Craft a tx 1 ending at offset 4096 + 4060 (only 36 bytes left in the 4K block).
    let base_tx = row_tx(1, 7, b"k", b"v");
    let mut pad_len = 4_060usize.saturating_sub(GROUP_HEADER_BYTES + base_tx.records.len());
    let mut val_bytes = vec![b'z'; pad_len];
    let mut tx1 = row_tx(1, 7, b"k", &val_bytes);
    let mut frame_len = GROUP_HEADER_BYTES + tx1.records.len();
    if frame_len > 4_060 {
        pad_len = pad_len.saturating_sub(frame_len - 4_060);
        val_bytes.truncate(pad_len);
        tx1 = row_tx(1, 7, b"k", &val_bytes);
        frame_len = GROUP_HEADER_BYTES + tx1.records.len();
    }
    let (tx1_frame, tx1_h) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(1),
        last: Lsn(1),
        flushed: Lsn(0),
        before: 0,
        lane_id: TEST_LANE_ID,
        seed: hdr.seed,
        contents: &tx1.records,
    })
    .expect("tx 1 frame");
    let fill_off = (BLOCK_BYTES + frame_len) as u64;
    let rem = BLOCK_BYTES - ((BLOCK_BYTES + frame_len) % BLOCK_BYTES);
    assert!(rem < GROUP_HEADER_BYTES, "rem={rem}");
    let (mut fill_frame, fill_h) =
        encode_filling(fill_off, Lsn(1), Lsn(0), tx1_h, TEST_LANE_ID, hdr.seed).expect("fill");
    let fill_off_usize = usize::try_from(fill_off).expect("offset fits usize");
    assert_eq!((fill_off_usize + fill_frame.len()) % BLOCK_BYTES, 0);
    assert!(fill_frame.len() > BLOCK_BYTES, "two-block filling");
    // Corrupt the filling frame.
    fill_frame[10] ^= 0xFF;
    let quiet_payload = vec![0u8; BLOCK_BYTES - GROUP_HEADER_BYTES];
    let (quiet_frame, _) = encode_group(&GroupSpec {
        kind: GroupKind::Quiet,
        first: Lsn(2),
        last: Lsn(1),
        flushed: Lsn(1),
        before: tx1_h,
        lane_id: TEST_LANE_ID,
        seed: hdr.seed,
        contents: &quiet_payload,
    })
    .expect("quiet frame");
    let _ = fill_h;
    let mut seg = Vec::new();
    seg.extend_from_slice(&tx1_frame);
    seg.extend_from_slice(&fill_frame);
    seg.extend_from_slice(&quiet_frame);
    write_custom_seg(&disk2, &p2, &hdr, &seg);
    let r = ReachedBlock {
        version: FORMAT_VERSION,
        lane_id: TEST_LANE_ID,
        db_id: TEST_DB_ID,
        counter: 1,
        lsn: Lsn(1),
        group_hash: tx1_h,
    };
    write_custom_reached(&disk2, &p2, &r, &r);
    let mut m2 = read_manifest(&disk2, &p2, "lane.a");
    m2.generation += 1;
    write_custom_manifest(&disk2, &p2, "lane.a", &m2);
    write_custom_manifest(&disk2, &p2, "lane.b", &m2);
    let ok2 = open_lane(&disk2, "ho2", opts(64 * 1024 * 1024)).expect("two-block skip to Quiet");
    assert_eq!(ok2.newest(), Lsn(1));
    ok2.close().expect("close");
}

#[test]
fn trim_ordering_and_reached_halves() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("trord");
    let lane = create_lane(&disk, "trord", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    lane.write(&[row_tx(3, 7, b"c", b"3")], Save::Disk)
        .expect("tx 3");
    disk.clear_op_log();
    let _ = lane.trim(Lsn(3)).expect("trim");
    let ops = disk.take_op_log();
    let reached_path = path.join("reached");
    let lane_a = path.join("lane.a");
    let lane_b = path.join("lane.b");
    let first_reached_sync = ops
        .iter()
        .position(|op| matches!(op, DiskOp::SyncAll(p) if p == &reached_path))
        .expect("reached sync");
    let man_a_rename = ops
        .iter()
        .position(|op| matches!(op, DiskOp::Rename(_, to) if to == &lane_a))
        .expect("lane.a rename");
    let man_b_rename = ops
        .iter()
        .position(|op| matches!(op, DiskOp::Rename(_, to) if to == &lane_b))
        .expect("lane.b rename");
    let first_log_rm = ops
        .iter()
        .position(|op| matches!(op, DiskOp::RemoveFile(p) if p.extension().and_then(OsStr::to_str) == Some("log")))
        .expect("log removal");
    assert!(first_reached_sync < man_a_rename);
    assert!(man_a_rename < man_b_rename);
    assert!(man_b_rename < first_log_rm);
    lane.close().expect("close");
}

#[test]
fn gap_segment_and_bad_orphan_headers() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("gap");
    let lane = create_lane(&disk, "gap", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let hdr1 = read_seg_header(&disk, &path, 1);
    let seg1 = disk.read_bytes(&path.join(segment_filename(1)));
    let tx1_hash = walk_segment_frames(&seg1, hdr1.seed, TEST_LANE_ID)[0].1;
    lane.close().expect("close");

    // Build a manifest jumping segment numbers 1 -> 3 (leaving gap at 2).
    let mut m = read_manifest(&disk, &path, "lane.a");
    let last_num = m.logs.last().expect("logs").number;
    let gap_num = last_num + 1;
    let top_num = last_num + 2;
    write_custom_seg(
        &disk,
        &path,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: top_num,
            db_id: TEST_DB_ID,
            seed: 77,
        },
        &[],
    );
    m.generation += 1;
    m.logs.push(LogFileEntry {
        number: top_num,
        first_lsn: Lsn(2),
        prev_lsn: Lsn(1),
        prev_hash: tx1_hash,
    });
    write_custom_manifest(&disk, &path, "lane.a", &m);
    write_custom_manifest(&disk, &path, "lane.b", &m);
    // Unreferenced file in the gap must be refused as Damaged.
    write_custom_seg(
        &disk,
        &path,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: gap_num,
            db_id: TEST_DB_ID,
            seed: 88,
        },
        &[],
    );
    let msg = assert_damaged_msg(open_lane(&disk, "gap", opts(SMALL_SEG)), "gap segment");
    assert!(msg.contains("gap or future"), "msg: {msg}");
}

#[test]
fn table_kinds_and_truncation_via_read_dir() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("tkinds");
    let lane = create_lane(&disk, "tkinds", opts(64 * 1024 * 1024));
    let tx = make_tx(
        1,
        &[7],
        vec![
            Change::Put {
                table: Table::Row,
                key: b"k_abs".to_vec(),
                expect: Expect::Any,
                value: Value {
                    kind: Kind::Absent,
                    lsn: Lsn(1),
                    older: Some(Lsn(1)),
                    contents: Vec::new(),
                },
            },
            Change::Put {
                table: Table::Past,
                key: b"k_inh".to_vec(),
                expect: Expect::Any,
                value: Value {
                    kind: Kind::Inherited,
                    lsn: Lsn(1),
                    older: None,
                    contents: Vec::new(),
                },
            },
            Change::Put {
                table: Table::PastOrder,
                key: b"k_add".to_vec(),
                expect: Expect::Any,
                value: Value {
                    kind: Kind::Added,
                    lsn: Lsn(1),
                    older: None,
                    contents: Vec::new(),
                },
            },
        ],
    );
    lane.write(&[tx], Save::Disk).expect("write kinds");
    let _ = lane.trim(Lsn(1)).expect("persist tables");
    lane.close().expect("close");

    let reopened = open_lane(&disk, "tkinds", opts(64 * 1024 * 1024)).expect("reopen kinds");
    let v = reopened.view().expect("view");
    let k_abs = v.get(Table::Row, b"k_abs").expect("row").expect("k_abs");
    assert_eq!(k_abs.kind, Kind::Absent);
    assert_eq!(k_abs.older, Some(Lsn(1)));
    assert_eq!(
        v.get(Table::Past, b"k_inh").expect("past").map(|x| x.kind),
        Some(Kind::Inherited)
    );
    assert_eq!(
        v.get(Table::PastOrder, b"k_add")
            .expect("past_order")
            .map(|x| x.kind),
        Some(Kind::Added)
    );
    drop(v);
    reopened.close().expect("close reopened");

    let tbl_file = disk.first_table_file(&path, "row");
    let full = path.join("tables/row").join(tbl_file);
    let orig = disk.read_bytes(&full);
    assert!(orig.len() > 60, "table file len {}", orig.len());
    for trunc_len in [4usize, 60, orig.len().saturating_sub(12)] {
        disk.write_bytes_synced(&full, orig[..trunc_len].to_vec());
        let msg = assert_damaged_msg(
            open_lane(&disk, "tkinds", opts(64 * 1024 * 1024)),
            &format!("truncated table len {trunc_len}"),
        );
        assert!(!msg.is_empty(), "empty msg for trunc_len {trunc_len}");
    }
    disk.write_bytes_synced(&full, orig);
}

#[test]
fn path_and_reader_and_trailing_edges() {
    let disk = FaultDisk::new();
    for bad_path in [Path::new("/"), Path::new("")] {
        let res = Lane::create(bad_path, opts(SMALL_SEG), as_disk(&disk), simple_reader());
        assert!(matches!(res, Err(StoreError::Io(_))));
    }

    // Reader returning len > rem.len() on open -> Damaged.
    let reader = Arc::new(FailingReader::new());
    let r_owned = Arc::clone(&reader);
    let r_dyn: Arc<dyn Reader> = r_owned;
    let lane = Lane::create(
        "rlen",
        opts(64 * 1024 * 1024),
        as_disk(&disk),
        Arc::clone(&r_dyn),
    )
    .expect("create");
    lane.write(&[row_tx(1, 7, b"k", b"v")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");
    reader.first_mode.store(9, Ordering::SeqCst);
    assert!(matches!(
        Lane::open("rlen", opts(64 * 1024 * 1024), as_disk(&disk), r_dyn),
        Err(StoreError::Damaged(_))
    ));

    // Trailing bytes with GROUP_MAGIC and content length larger than remaining bytes.
    let mut oversized_hdr = vec![0u8; GROUP_HEADER_BYTES];
    oversized_hdr[..4].copy_from_slice(&lotaki_store::log::GROUP_MAGIC);
    oversized_hdr[4..8].copy_from_slice(&9_999u32.to_le_bytes());
    let path2 = PathBuf::from("tmagic2");
    let lane3 = create_lane(&disk, "tmagic2", opts(64 * 1024 * 1024));
    lane3
        .write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    let hdr3 = read_seg_header(&disk, &path2, 1);
    let mut seg3 = disk.read_bytes(&path2.join(segment_filename(1)));
    let frames3 = walk_segment_frames(&seg3, hdr3.seed, TEST_LANE_ID);
    let last_hash3 = last_chain_hash(&frames3);
    seg3.extend_from_slice(&oversized_hdr);
    let pad3 = seg3.len().next_multiple_of(BLOCK_BYTES) - seg3.len();
    seg3.resize(seg3.len() + pad3, 0);
    let (ok_frame3, _) =
        encode_filling(0, Lsn(1), Lsn(1), last_hash3, TEST_LANE_ID, hdr3.seed).expect("ok fill 3");
    seg3.extend_from_slice(&ok_frame3);
    disk.write_bytes_synced(&path2.join(segment_filename(1)), seg3);
    disk.kill();
    drop(lane3);
    let reopened = open_lane(&disk, "tmagic2", opts(64 * 1024 * 1024)).expect("open");
    assert_eq!(reopened.flushed(), Lsn(1));
    reopened.close().expect("close");
}

#[test]
fn reached_update_both_waits_and_overflows() {
    // 1. update_both waits while worker is flushing inside sync_all.
    let disk = FaultDisk::new();
    let mut o = opts(SMALL_SEG);
    o.reach_interval = Duration::from_millis(20);
    let lane = create_lane(&disk, "rwait", o);
    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let fired = Arc::new(AtomicBool::new(false));
    let (ec, rc, fc) = (
        Arc::clone(&entered),
        Arc::clone(&release),
        Arc::clone(&fired),
    );
    disk.set_sync_hook(Some(Arc::new(move |p| {
        if p.file_name().and_then(OsStr::to_str) == Some("reached")
            && !fc.swap(true, Ordering::SeqCst)
        {
            ec.wait();
            rc.wait();
        }
    })));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    entered.wait();
    let lane_close = Arc::clone(&lane);
    let close_join = std::thread::spawn(move || lane_close.close());
    std::thread::sleep(Duration::from_millis(25));
    release.wait();
    drop(lane);
    close_join
        .join()
        .expect("close thread")
        .expect("close succeeds");
    disk.set_sync_hook(None);

    // 2. counter == u64::MAX - 1 before open -> open lands on u64::MAX -> next write queue overflows.
    let disk2 = FaultDisk::new();
    let p2 = PathBuf::from("rovl1");
    let l2 = create_lane(&disk2, "rovl1", o);
    l2.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l2.close().expect("close");
    let (r0, _) = read_reached_halves(&disk2, &p2);
    let near_max = ReachedBlock {
        counter: u64::MAX - 1,
        ..r0
    };
    write_custom_reached(&disk2, &p2, &near_max, &near_max);
    let r2 = open_lane(&disk2, "rovl1", o).expect("open hits u64::MAX");
    r2.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("write durable before reached overflow");
    assert!(matches!(
        r2.write(&[], Save::Disk),
        Err(StoreError::Stopped(_))
    ));
    assert!(matches!(r2.close(), Err(StoreError::Stopped(_))));

    // 3. Worker post-sync drain hits counter overflow cleanly.
    let disk3 = FaultDisk::new();
    let p3 = PathBuf::from("rovl2");
    let l3 = create_lane(&disk3, "rovl2", o);
    l3.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l3.close().expect("close");
    let (q0, _) = read_reached_halves(&disk3, &p3);
    let near_max2 = ReachedBlock {
        counter: u64::MAX - 2,
        ..q0
    };
    write_custom_reached(&disk3, &p3, &near_max2, &near_max2);
    let r3 = open_lane(&disk3, "rovl2", o).expect("open hits u64::MAX - 1");
    let entered3 = Arc::new(Barrier::new(2));
    let release3 = Arc::new(Barrier::new(2));
    let fired3 = Arc::new(AtomicBool::new(false));
    let (e3, rel3, f3) = (
        Arc::clone(&entered3),
        Arc::clone(&release3),
        Arc::clone(&fired3),
    );
    disk3.set_sync_hook(Some(Arc::new(move |p| {
        if p.file_name().and_then(OsStr::to_str) == Some("reached")
            && !f3.swap(true, Ordering::SeqCst)
        {
            e3.wait();
            rel3.wait();
        }
    })));
    r3.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2 stages u64::MAX");
    entered3.wait();
    r3.write(&[row_tx(3, 7, b"c", b"3")], Save::Disk)
        .expect("tx 3 queued during sync_all");
    release3.wait();
    std::thread::sleep(Duration::from_millis(80));
    disk3.set_sync_hook(None);
    assert!(matches!(
        r3.write(&[], Save::Disk),
        Err(StoreError::Stopped(_))
    ));
}

#[test]
fn manifest_reached_segment_and_temp_variants() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("mvar");
    let lane = create_lane(&disk, "mvar", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    let m = read_manifest(&disk, &path, "lane.a");
    let newer = LaneManifest {
        generation: m.generation + 1,
        timeline: m.timeline.wrapping_add(11),
        ..m.clone()
    };

    // lane.a higher generation than lane.b.
    write_custom_manifest(&disk, &path, "lane.a", &newer);
    write_custom_manifest(&disk, &path, "lane.b", &m);
    let l1 = open_lane(&disk, "mvar", opts(SMALL_SEG)).expect("lane.a wins");
    assert_eq!(l1.previous_timeline(), Some((newer.timeline, Lsn(1))));
    l1.close().expect("close");

    // lane.b higher generation than lane.a.
    let m2 = read_manifest(&disk, &path, "lane.a");
    let newer2 = LaneManifest {
        generation: m2.generation + 1,
        timeline: m2.timeline.wrapping_add(13),
        ..m2.clone()
    };
    write_custom_manifest(&disk, &path, "lane.a", &m2);
    write_custom_manifest(&disk, &path, "lane.b", &newer2);
    let l2 = open_lane(&disk, "mvar", opts(SMALL_SEG)).expect("lane.b wins");
    assert_eq!(l2.previous_timeline(), Some((newer2.timeline, Lsn(1))));
    l2.close().expect("close");

    // Only lane.b present, r0.counter < r1.counter, and leftover lane.a.tmp cleaned up.
    disk.remove_file_raw(&path.join("lane.a"));
    disk.write_bytes_synced(&path.join("lane.a.tmp"), b"stale".to_vec());
    let (r0, r1) = read_reached_halves(&disk, &path);
    let r1_newer = ReachedBlock {
        counter: r0.counter + 1,
        ..r1
    };
    write_custom_reached(&disk, &path, &r0, &r1_newer);
    let l3 = open_lane(&disk, "mvar", opts(SMALL_SEG)).expect("only lane.b and r1 newer");
    assert!(!disk.exists_raw(&path.join("lane.a.tmp")));
    assert!(disk.exists_raw(&path.join("lane.a")));
    l3.close().expect("close");

    // Segment truncated to < 4096 bytes -> Damaged.
    let seg_name = segment_filename(read_manifest(&disk, &path, "lane.a").logs[0].number);
    disk.write_bytes_synced(&path.join(&seg_name), vec![0u8; 512]);
    let msg = assert_damaged_msg(open_lane(&disk, "mvar", opts(SMALL_SEG)), "short segment");
    assert!(msg.contains("short segment header"), "msg: {msg}");
}

struct ReplayOpsReader;

impl Reader for ReplayOpsReader {
    fn first(&self, lsn: Lsn, bytes: &[u8]) -> Option<(usize, Vec<u64>)> {
        Simple.first(lsn, bytes)
    }

    fn repeat(&self, lsn: Lsn, recs: &[u8], tables: &mut dyn Tables) -> Result<(), StoreError> {
        if tables.needs(Table::Row) {
            let _ = tables.get(Table::Row, b"k1")?;
            if lsn == Lsn(2) {
                tables.delete(Table::Row, b"k1")?;
                return Ok(());
            }
            if lsn == Lsn(3) {
                tables.drop_range(Table::Row, b"k2", b"k9")?;
                return Ok(());
            }
        }
        Simple.repeat(lsn, recs, tables)
    }
}

#[test]
fn replay_tables_get_delete_drop_range() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("repops");
    let reader: Arc<dyn Reader> = Arc::new(ReplayOpsReader);
    let lane = Lane::create(
        "repops",
        opts(64 * 1024 * 1024),
        as_disk(&disk),
        Arc::clone(&reader),
    )
    .expect("create");
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    lane.trim(Lsn(1)).expect("flush at 1");
    let snap = disk.snapshot_dir(&path.join("tables/row"));
    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk)
        .expect("tx 2");
    lane.write(
        &[make_tx(
            3,
            &[7],
            vec![Change::DropRange {
                table: Table::Row,
                from: b"k2".to_vec(),
                to: b"k9".to_vec(),
            }],
        )],
        Save::Disk,
    )
    .expect("tx 3");
    lane.close().expect("close");

    // Restore lagging row table so open replays txs 2 and 3 via ReplayOpsReader.
    disk.restore_dir(&path.join("tables/row"), &snap);
    let reopened =
        Lane::open("repops", opts(64 * 1024 * 1024), as_disk(&disk), reader).expect("reopen");
    let v = reopened.view().expect("view");
    assert_eq!(v.get(Table::Row, b"k1").expect("k1"), None);
    assert_eq!(v.get(Table::Row, b"k2").expect("k2"), None);
    drop(v);
    reopened.close().expect("close");
}

#[test]
fn log_of_rotate_flush_and_trim_fault_paths() {
    // 1. log_of returning Trimmed when after + 1 < oldest, and TenantLogIter returning None after Err.
    let disk = FaultDisk::new();
    let path = PathBuf::from("lft");
    let lane = create_lane(&disk, "lft", opts(SMALL_SEG));
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    lane.write(&[row_tx(3, 7, b"c", b"3")], Save::Disk)
        .expect("tx 3");
    let oldest = lane.trim(Lsn(3)).expect("trim");
    assert!(oldest >= Lsn(2));
    assert!(matches!(
        lane.log_of(7, Lsn(0)),
        Err(StoreError::Trimmed { .. })
    ));

    // Corrupt active segment frame so TenantLogIter yields Err(Damaged) then None.
    let seg_num = read_manifest(&disk, &path, "lane.a").logs[0].number;
    let hdr = read_seg_header(&disk, &path, seg_num);
    let seg_bytes = disk.read_bytes(&path.join(segment_filename(seg_num)));
    let (tx_off, _, _, _, _, _) = walk_segment_frames(&seg_bytes, hdr.seed, TEST_LANE_ID)[0];
    let mut it = lane
        .log_of(7, oldest.0.checked_sub(1).map_or(Lsn(0), Lsn))
        .expect("log_of");
    disk.patch_bytes_synced(
        &path.join(segment_filename(seg_num)),
        (tx_off + 20) as u64,
        &[0xFF],
    );
    assert!(matches!(it.next(), Some(Err(StoreError::Damaged(_)))));
    assert!(it.next().is_none());
    drop(it);
    lane.close().expect("close");

    // 2. write past max_segment_bytes with Rename failure on lane.a -> Ok(()), next call Stopped.
    let d_rot = FaultDisk::new();
    let l_rot = create_lane(&d_rot, "rotf", opts(SMALL_SEG));
    d_rot.fail_once(FaultOp::Rename, PathMatch::FileName("lane.a".to_owned()));
    assert_eq!(l_rot.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk), Ok(()));
    assert!(matches!(
        l_rot.write(&[], Save::Disk),
        Err(StoreError::Stopped(_))
    ));

    // 3. flush() on an unaligned Save::Soon write hitting WriteAt -> MaybeSaved.
    let d_fl = FaultDisk::new();
    let l_fl = create_lane(&d_fl, "flw", opts(64 * 1024 * 1024));
    l_fl.write(&[row_tx(1, 7, b"a", b"1")], Save::Soon)
        .expect("soon");
    d_fl.fail_once(FaultOp::WriteAt, PathMatch::EndsWith(".log".to_owned()));
    assert!(matches!(l_fl.flush(), Err(StoreError::MaybeSaved(_))));

    check_trim_fault_paths();
}

fn check_trim_fault_paths() {
    // 4. trim faults: row save, at save, reached SyncAll, lane.a Rename, remove_file, sync_dir.
    let cases = [
        (
            "row",
            FaultOp::WriteAt,
            PathMatch::Contains("tables/row".to_owned()),
        ),
        (
            "at",
            FaultOp::WriteAt,
            PathMatch::Contains("tables/at".to_owned()),
        ),
        (
            "reached",
            FaultOp::SyncAll,
            PathMatch::FileName("reached".to_owned()),
        ),
        (
            "man_a",
            FaultOp::Rename,
            PathMatch::FileName("lane.a".to_owned()),
        ),
        (
            "rm_log",
            FaultOp::RemoveFile,
            PathMatch::EndsWith(".log".to_owned()),
        ),
        (
            "sync_dir",
            FaultOp::SyncDir,
            PathMatch::Exact(PathBuf::from("tr_sync_dir")),
        ),
    ];
    for (label, op, target) in cases {
        let dt = FaultDisk::new();
        let name = format!("tr_{label}");
        let lt = create_lane(&dt, &name, opts(SMALL_SEG));
        lt.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
            .expect("tx 1");
        lt.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
            .expect("tx 2");
        dt.fail_once(op, target);
        let res = lt.trim(Lsn(2));
        assert!(
            matches!(res, Err(StoreError::Stopped(_))),
            "trim fault {label}: got {res:?}"
        );
    }

    // Specifically hit final sync_dir after remove_file (skip 2 manifest sync_dirs).
    let d_sd = FaultDisk::new();
    let l_sd = create_lane(&d_sd, "tr_final_sd", opts(SMALL_SEG));
    l_sd.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l_sd.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    d_sd.fail_after(
        2,
        FaultOp::SyncDir,
        PathMatch::Exact(PathBuf::from("tr_final_sd")),
    );
    assert!(matches!(l_sd.trim(Lsn(2)), Err(StoreError::Stopped(_))));
}

#[test]
fn lane_extra_branch_coverage() {
    let disk = FaultDisk::new();
    // 1. Lane::open("/") hits new_dir_of("/") error.
    assert!(matches!(
        Lane::open(
            Path::new("/"),
            opts(SMALL_SEG),
            as_disk(&disk),
            simple_reader()
        ),
        Err(StoreError::Io(_))
    ));

    // 2. Valid-checksummed Transactions frame with wrong before hash or wrong first LSN -> Damaged.
    let p_cb = PathBuf::from("cb");
    let l_cb = create_lane(&disk, "cb", opts(64 * 1024 * 1024));
    l_cb.close().expect("close");
    let hdr = read_seg_header(&disk, &p_cb, 1);
    let tx1 = row_tx(1, 7, b"k", b"v");
    let (bad_before, _) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(1),
        last: Lsn(1),
        flushed: Lsn(0),
        before: 123,
        lane_id: TEST_LANE_ID,
        seed: hdr.seed,
        contents: &tx1.records,
    })
    .expect("bad before");
    write_custom_seg(&disk, &p_cb, &hdr, &bad_before);
    let msg = assert_damaged_msg(open_lane(&disk, "cb", opts(64 * 1024 * 1024)), "bad before");
    assert!(msg.contains("log chain break"), "msg: {msg}");
    let (bad_first, _) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(2),
        last: Lsn(2),
        flushed: Lsn(0),
        before: 0,
        lane_id: TEST_LANE_ID,
        seed: hdr.seed,
        contents: &tx1.records,
    })
    .expect("bad first");
    write_custom_seg(&disk, &p_cb, &hdr, &bad_first);
    let msg = assert_damaged_msg(open_lane(&disk, "cb", opts(64 * 1024 * 1024)), "bad first");
    assert!(msg.contains("log chain break"), "msg: {msg}");

    // 3. Valid Filling frame right at offset 4096 (last_chain.lsn == entry.prev_lsn).
    let (fill0, _) = encode_filling(
        BLOCK_BYTES as u64,
        Lsn(0),
        Lsn(0),
        0,
        TEST_LANE_ID,
        hdr.seed,
    )
    .expect("fill0");
    write_custom_seg(&disk, &p_cb, &hdr, &fill0);
    let ok0 = open_lane(&disk, "cb", opts(64 * 1024 * 1024)).expect("fill at 4096");
    ok0.close().expect("close");

    // 4. Non-final segment cleanly truncated before reaching next_entry -> Damaged.
    let p_nf = PathBuf::from("nf_end");
    let l_nf = create_lane(&disk, "nf_end", opts(SMALL_SEG));
    l_nf.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l_nf.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    l_nf.close().expect("close");
    let hdr_nf = read_seg_header(&disk, &p_nf, 1);
    write_custom_seg(&disk, &p_nf, &hdr_nf, &[]);
    let msg = assert_damaged_msg(
        open_lane(&disk, "nf_end", opts(SMALL_SEG)),
        "seg ended early",
    );
    assert!(
        msg.contains("0000000001.log")
            && msg.contains("0000000002.log")
            && msg.contains("ended")
            && msg.contains("missing 1"),
        "msg: {msg}"
    );

    // 5. lane.a and lane.b both valid with different lane_id -> Damaged.
    check_lane_extra_manifest_and_reached(&disk);
}

fn check_lane_extra_manifest_and_reached(disk: &Arc<FaultDisk>) {
    let p_mid = PathBuf::from("mid");
    let l_mid = create_lane(disk, "mid", opts(SMALL_SEG));
    l_mid.close().expect("close");
    let ma = read_manifest(disk, &p_mid, "lane.a");
    let mb_bad = LaneManifest {
        lane_id: OTHER_LANE_ID,
        ..ma.clone()
    };
    write_custom_manifest(disk, &p_mid, "lane.b", &mb_bad);
    let msg = assert_damaged_msg(
        open_lane(disk, "mid", opts(SMALL_SEG)),
        "manifest id mismatch",
    );
    assert!(msg.contains("manifest id mismatch"), "msg: {msg}");

    // 6. reached half 0 corrupt & half 1 valid; half 0 counter > half 1 counter.
    write_custom_manifest(disk, &p_mid, "lane.b", &ma);
    let (_r0, r1) = read_reached_halves(disk, &p_mid);
    let mut bad0 = vec![0xCC; BLOCK_BYTES];
    bad0.extend_from_slice(&encode_reached(&r1));
    disk.write_bytes_synced(&p_mid.join("reached"), bad0);
    let ok_r1 = open_lane(disk, "mid", opts(SMALL_SEG)).expect("half 1 recovers");
    ok_r1.close().expect("close");
    let (nr0, nr1) = read_reached_halves(disk, &p_mid);
    let r0_hi = ReachedBlock {
        counter: nr1.counter + 1,
        ..nr0
    };
    write_custom_reached(disk, &p_mid, &r0_hi, &nr1);
    let ok_r0 = open_lane(disk, "mid", opts(SMALL_SEG)).expect("half 0 wins");
    ok_r0.close().expect("close");
}

#[test]
fn lane_extra_branch_coverage_part2() {
    let disk = FaultDisk::new();

    // 7. < first orphan .log with wrong db_id -> Damaged; leftover lane.a.tmp/lane.b.tmp cleaned.
    let p_old = PathBuf::from("old_orph");
    let l_old = create_lane(&disk, "old_orph", opts(SMALL_SEG));
    l_old
        .write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l_old
        .write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    let _ = l_old.trim(Lsn(2)).expect("trim");
    l_old.close().expect("close");
    let first = read_manifest(&disk, &p_old, "lane.a").logs[0].number;
    assert!(first > 1);
    let old_seg = p_old.join(segment_filename(first - 1));
    write_custom_seg(
        &disk,
        &p_old,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: first - 1,
            db_id: OTHER_DB_ID,
            seed: 55,
        },
        &[],
    );
    let msg = assert_damaged_msg(
        open_lane(&disk, "old_orph", opts(SMALL_SEG)),
        "foreign < first",
    );
    assert!(msg.contains("foreign old orphan log"), "msg: {msg}");
    disk.remove_file_raw(&old_seg);
    disk.write_bytes_synced(&p_old.join("lane.a.tmp"), b"t".to_vec());
    disk.write_bytes_synced(&p_old.join("lane.b.tmp"), b"t".to_vec());
    let ok_clean = open_lane(&disk, "old_orph", opts(SMALL_SEG)).expect("cleans tmp");
    assert!(!disk.exists_raw(&p_old.join("lane.a.tmp")));
    assert!(!disk.exists_raw(&p_old.join("lane.b.tmp")));
    ok_clean.close().expect("close");

    // 8. flush() on an already 4 KiB-aligned Save::Soon write (empty fill in persist_segment).
    let p_al = PathBuf::from("aligned_fl");
    let l_al = create_lane(&disk, "aligned_fl", opts(64 * 1024 * 1024));
    let base_tx = row_tx(1, 7, b"k", b"");
    let pad_len = BLOCK_BYTES - (GROUP_HEADER_BYTES + base_tx.records.len());
    let final_tx = row_tx(1, 7, b"k", &vec![b'p'; pad_len]);
    assert_eq!(GROUP_HEADER_BYTES + final_tx.records.len(), BLOCK_BYTES);
    l_al.write(&[final_tx], Save::Soon).expect("aligned soon");
    assert_eq!(l_al.flush(), Ok(Lsn(1)));
    let _ = p_al;
    l_al.close().expect("close");

    // 9. FullLogIter skipping a non-final segment whose next.prev_lsn <= after.
    let l_sk = create_lane(&disk, "fskip", opts(SMALL_SEG));
    for i in 1..=4u64 {
        l_sk.write(
            &[row_tx(i, 7, format!("k{i}").as_bytes(), b"v")],
            Save::Disk,
        )
        .expect("write");
    }
    assert_eq!(collect_lsns(l_sk.log(Lsn(2))), vec![3, 4]);
    l_sk.close().expect("close");

    // 10. ReplayTables::drop_range keeping a key outside [from, to) while dropping one inside.
    check_replay_drop_range_keeps_outside(&disk);
}

fn check_replay_drop_range_keeps_outside(disk: &Arc<FaultDisk>) {
    let p_dr = PathBuf::from("rep_dr");
    let reader: Arc<dyn Reader> = Arc::new(ReplayOpsReader);
    let l_dr = Lane::create(
        "rep_dr",
        opts(64 * 1024 * 1024),
        as_disk(disk),
        Arc::clone(&reader),
    )
    .expect("create");
    l_dr.write(
        &[make_tx(
            1,
            &[7],
            vec![
                put_change(Table::Row, b"a_keep", 1, b"1"),
                put_change(Table::Row, b"k1", 1, b"1"),
                put_change(Table::Row, b"z_keep", 1, b"1"),
            ],
        )],
        Save::Disk,
    )
    .expect("tx 1");
    l_dr.trim(Lsn(1)).expect("flush at 1");
    let snap = disk.snapshot_dir(&p_dr.join("tables/row"));
    l_dr.write(&[row_tx(2, 7, b"k2", b"2")], Save::Disk)
        .expect("tx 2");
    l_dr.write(
        &[make_tx(
            3,
            &[7],
            vec![Change::DropRange {
                table: Table::Row,
                from: b"k2".to_vec(),
                to: b"k9".to_vec(),
            }],
        )],
        Save::Disk,
    )
    .expect("tx 3");
    l_dr.close().expect("close");
    disk.restore_dir(&p_dr.join("tables/row"), &snap);
    let r_dr = Lane::open("rep_dr", opts(64 * 1024 * 1024), as_disk(disk), reader).expect("reopen");
    let v = r_dr.view().expect("view");
    assert_eq!(
        v.get(Table::Row, b"a_keep")
            .expect("keep")
            .map(|x| x.contents),
        Some(b"1".to_vec())
    );
    assert_eq!(
        v.get(Table::Row, b"z_keep")
            .expect("keep hi")
            .map(|x| x.contents),
        Some(b"1".to_vec())
    );
    assert_eq!(v.get(Table::Row, b"k2").expect("drop"), None);
    drop(v);
    r_dr.close().expect("close");
}

#[test]
fn reader_repeat_error_propagates_on_open() {
    let disk = FaultDisk::new();
    let path = PathBuf::from("rr_err");
    let reader = Arc::new(FailingReader::new());
    let r_owned = Arc::clone(&reader);
    let r_dyn: Arc<dyn Reader> = r_owned;
    let lane = Lane::create(
        "rr_err",
        opts(64 * 1024 * 1024),
        as_disk(&disk),
        Arc::clone(&r_dyn),
    )
    .expect("create");
    lane.write(&[row_tx(1, 7, b"k1", b"v1")], Save::Disk)
        .expect("tx 1");
    lane.trim(Lsn(1)).expect("flush at 1");
    let snap = disk.snapshot_dir(&path.join("tables/row"));
    lane.write(&[row_tx(2, 7, b"k2", b"v2")], Save::Disk)
        .expect("tx 2");
    lane.trim(Lsn(1)).expect("flush at 2");
    lane.close().expect("close");

    disk.restore_dir(&path.join("tables/row"), &snap);
    reader.repeat_fail.store(true, Ordering::SeqCst);
    let err = expect_lane_err(
        Lane::open("rr_err", opts(64 * 1024 * 1024), as_disk(&disk), r_dyn),
        "repeat failure",
    );
    assert_eq!(err, StoreError::Damaged("repeat failed".to_owned()));
}

#[test]
fn io_error_sweep_all_paths() {
    sweep_create_io();
    sweep_open_recovery_io();
    sweep_open_quiet_io();
    sweep_write_flush_close_io();
}

fn sweep_create_io() {
    let mut o = opts(SMALL_SEG);
    o.spare_bytes = 4_096;
    let base = FaultDisk::new();
    base.make_dir_synced(Path::new("sw_c.new"));
    base.start_io_count();
    let probe = base.clone_state();
    probe.start_io_count();
    let ok = Lane::create("sw_c", o, as_disk(&probe), simple_reader()).expect("probe create");
    let total = probe.io_count();
    ok.close().expect("close probe");
    assert!(total > 0);
    for k in 0..total {
        let d = base.clone_state();
        d.set_io_countdown(Some(k));
        let res = Lane::create("sw_c", o, as_disk(&d), simple_reader());
        assert!(res.is_err(), "create sweep k={k}/{total} should fail");
    }
}

fn sweep_open_recovery_io() {
    let o = opts(SMALL_SEG);
    let base = FaultDisk::new();
    let p = PathBuf::from("sw_rec");
    let lane = create_lane(&base, "sw_rec", o);
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    let _ = lane.trim(Lsn(2)).expect("trim");
    let row_snap = base.snapshot_dir(&p.join("tables/row"));
    lane.write(&[row_tx(3, 7, b"c", b"3")], Save::Disk)
        .expect("tx 3");
    // Leave an unproven tail synced only to the active segment.
    let m = read_manifest(&base, &p, "lane.a");
    let first = m.logs[0].number;
    let last = m.logs[m.logs.len() - 1].number;
    lane.write(&[row_tx(4, 7, b"d", b"4")], Save::Soon)
        .expect("tx 4 soon");
    base.sync_file_only(&p.join(segment_filename(last)));
    base.power_cut();
    drop(lane);

    base.restore_dir(&p.join("tables/row"), &row_snap);
    base.make_dir_synced(Path::new("sw_rec.new"));
    base.write_bytes_synced(&p.join("lane.a.tmp"), b"tmp".to_vec());
    base.write_bytes_synced(&p.join("tables/row/stale.tmp"), b"tmp".to_vec());
    if first > 1 {
        write_custom_seg(
            &base,
            &p,
            &LogHeader {
                lane_id: TEST_LANE_ID,
                number: first - 1,
                db_id: TEST_DB_ID,
                seed: 123,
            },
            &[],
        );
    }
    write_custom_seg(
        &base,
        &p,
        &LogHeader {
            lane_id: TEST_LANE_ID,
            number: last + 1,
            db_id: TEST_DB_ID,
            seed: 456,
        },
        &[],
    );

    let probe = base.clone_state();
    probe.start_io_count();
    let ok = open_lane(&probe, "sw_rec", o).expect("probe open recovery");
    let total = probe.io_count();
    ok.close().expect("close probe");
    assert!(total > 0);
    for k in 0..total {
        let d = base.clone_state();
        d.set_io_countdown(Some(k));
        if let Ok(opened) = open_lane(&d, "sw_rec", o) {
            let _ = opened.close();
        }
        d.set_io_countdown(None);
        let check = open_lane(&d, "sw_rec", o);
        if let Ok(l) = check {
            let _ = l.close();
        }
    }
}

fn sweep_open_quiet_io() {
    let o = opts(SMALL_SEG);
    let base = FaultDisk::new();
    let lane = create_lane(&base, "sw_q", o);
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");

    let probe = base.clone_state();
    probe.start_io_count();
    let ok = open_lane(&probe, "sw_q", o).expect("probe open quiet");
    let total = probe.io_count();
    ok.close().expect("close probe");
    assert!(total > 0);
    for k in 0..total {
        let d = base.clone_state();
        d.set_io_countdown(Some(k));
        if let Ok(opened) = open_lane(&d, "sw_q", o) {
            let _ = opened.close();
        }
    }
}

fn sweep_write_flush_close_io() {
    let o = opts(SMALL_SEG);
    let base = FaultDisk::new();
    let lane = create_lane(&base, "sw_w", o);
    lane.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    lane.close().expect("close");
    let drop_tx = make_tx(
        2,
        &[7],
        vec![Change::DropRange {
            table: Table::Row,
            from: b"a".to_vec(),
            to: b"z".to_vec(),
        }],
    );

    // Measure write (DropRange + rotation)
    let pw = base.clone_state();
    let lw = open_lane(&pw, "sw_w", o).expect("pw open");
    pw.start_io_count();
    lw.write(std::slice::from_ref(&drop_tx), Save::Disk)
        .expect("pw write");
    let w_total = pw.io_count();
    lw.close().expect("pw close");
    for k in 0..w_total {
        let d = base.clone_state();
        let l = open_lane(&d, "sw_w", o).expect("w open");
        d.set_io_countdown(Some(k));
        let _ = l.write(std::slice::from_ref(&drop_tx), Save::Disk);
        d.set_io_countdown(None);
        let _ = l.close();
    }

    // Measure unaligned flush
    let pf = base.clone_state();
    let lf = open_lane(&pf, "sw_w", o).expect("pf open");
    lf.write(&[row_tx(2, 7, b"b", b"2")], Save::Soon)
        .expect("pf soon");
    pf.start_io_count();
    let _ = lf.flush().expect("pf flush");
    let f_total = pf.io_count();
    lf.close().expect("pf close");
    for k in 0..f_total {
        let d = base.clone_state();
        let l = open_lane(&d, "sw_w", o).expect("f open");
        l.write(&[row_tx(2, 7, b"b", b"2")], Save::Soon)
            .expect("f soon");
        d.set_io_countdown(Some(k));
        let _ = l.flush();
        d.set_io_countdown(None);
        let _ = l.close();
    }

    // Measure close
    let pc = base.clone_state();
    let lc = open_lane(&pc, "sw_w", o).expect("pc open");
    pc.start_io_count();
    lc.close().expect("pc close");
    let c_total = pc.io_count();
    for k in 0..c_total {
        let d = base.clone_state();
        let l = open_lane(&d, "sw_w", o).expect("c open");
        d.set_io_countdown(Some(k));
        let _ = l.close();
    }
}

struct FailOnCallReader {
    calls: AtomicU64,
    fail_on: AtomicU64,
}

impl FailOnCallReader {
    fn new(fail_on: u64) -> Self {
        Self {
            calls: AtomicU64::new(0),
            fail_on: AtomicU64::new(fail_on),
        }
    }
}

impl Reader for FailOnCallReader {
    fn first(&self, lsn: Lsn, bytes: &[u8]) -> Option<(usize, Vec<u64>)> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let target = self.fail_on.load(Ordering::SeqCst);
        if target > 0 && n == target {
            return None;
        }
        Simple.first(lsn, bytes)
    }

    fn repeat(&self, lsn: Lsn, recs: &[u8], tables: &mut dyn Tables) -> Result<(), StoreError> {
        Simple.repeat(lsn, recs, tables)
    }
}

#[test]
fn remaining_frame_header_and_iter_errors() {
    let disk = FaultDisk::new();
    // 1. Lane::create("/") when "/" does not exist yet hits new_dir_of("/") in create.
    {
        let fresh = FaultDisk::new();
        fresh.lock_inner().dirs.remove(Path::new("/"));
        assert!(matches!(
            Lane::create(
                Path::new("/"),
                opts(SMALL_SEG),
                as_disk(&fresh),
                simple_reader()
            ),
            Err(StoreError::Io(_))
        ));
    }

    // 2. tx count mismatch (first = 1, last = 2, only 1 tx inside contents).
    let p_cnt = PathBuf::from("tx_cnt");
    let l_cnt = create_lane(&disk, "tx_cnt", opts(64 * 1024 * 1024));
    l_cnt.close().expect("close");
    let hdr_cnt = read_seg_header(&disk, &p_cnt, 1);
    let tx1 = row_tx(1, 7, b"k", b"v");
    let (bad_cnt, _) = encode_group(&GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(1),
        last: Lsn(2),
        flushed: Lsn(0),
        before: 0,
        lane_id: TEST_LANE_ID,
        seed: hdr_cnt.seed,
        contents: &tx1.records,
    })
    .expect("bad count");
    write_custom_seg(&disk, &p_cnt, &hdr_cnt, &bad_cnt);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tx_cnt", opts(64 * 1024 * 1024)),
        "tx count",
    );
    assert!(msg.contains("tx count mismatch"), "msg: {msg}");

    // 3. Valid-checksummed Filling and Quiet frames with wrong before hash.
    let (bad_fill, _) = encode_filling(
        BLOCK_BYTES as u64,
        Lsn(0),
        Lsn(0),
        999,
        TEST_LANE_ID,
        hdr_cnt.seed,
    )
    .expect("bad fill");
    write_custom_seg(&disk, &p_cnt, &hdr_cnt, &bad_fill);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tx_cnt", opts(64 * 1024 * 1024)),
        "bad fill",
    );
    assert!(msg.contains("bad filling frame"), "msg: {msg}");
    let quiet_pad = vec![0u8; BLOCK_BYTES - GROUP_HEADER_BYTES];
    let (bad_quiet, _) = encode_group(&GroupSpec {
        kind: GroupKind::Quiet,
        first: Lsn(1),
        last: Lsn(0),
        flushed: Lsn(0),
        before: 999,
        lane_id: TEST_LANE_ID,
        seed: hdr_cnt.seed,
        contents: &quiet_pad,
    })
    .expect("bad quiet");
    write_custom_seg(&disk, &p_cnt, &hdr_cnt, &bad_quiet);
    let msg = assert_damaged_msg(
        open_lane(&disk, "tx_cnt", opts(64 * 1024 * 1024)),
        "bad quiet",
    );
    assert!(msg.contains("bad quiet frame"), "msg: {msg}");

    // 4. Corrupt 4 KiB header on an existing segment and on a < first orphan segment.
    let p_hdr = PathBuf::from("bad_hdr");
    let l_hdr = create_lane(&disk, "bad_hdr", opts(SMALL_SEG));
    l_hdr
        .write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l_hdr
        .write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    let _ = l_hdr.trim(Lsn(2)).expect("trim");
    l_hdr.close().expect("close");
    let first = read_manifest(&disk, &p_hdr, "lane.a").logs[0].number;
    assert!(first > 1);
    disk.write_bytes_synced(
        &p_hdr.join(segment_filename(first - 1)),
        vec![0xAB; BLOCK_BYTES],
    );
    let msg = assert_damaged_msg(
        open_lane(&disk, "bad_hdr", opts(SMALL_SEG)),
        "corrupt < first hdr",
    );
    assert!(msg.contains("bad block"), "msg: {msg}");
    disk.remove_file_raw(&p_hdr.join(segment_filename(first - 1)));
    disk.patch_bytes_synced(&p_hdr.join(segment_filename(first)), 10, &[0xFF]);
    let msg = assert_damaged_msg(
        open_lane(&disk, "bad_hdr", opts(SMALL_SEG)),
        "corrupt seg hdr",
    );
    assert!(msg.contains("bad block"), "msg: {msg}");

    check_iter_io_and_decode_errors();
}

fn check_iter_io_and_decode_errors() {
    // 5. FullLogIter / verify_seg read_all errors on a 2-segment lane.
    let d2 = FaultDisk::new();
    let l2 = create_lane(&d2, "it2", opts(SMALL_SEG));
    l2.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    l2.write(&[row_tx(2, 7, b"b", b"2")], Save::Disk)
        .expect("tx 2");
    for k in [0usize, 1] {
        let mut it_t = l2.log_of(7, Lsn(0)).expect("log_of");
        d2.set_io_countdown(Some(k));
        assert!(matches!(it_t.next(), Some(Err(StoreError::Io(_)))));
        d2.set_io_countdown(None);
    }
    l2.close().expect("close l2");

    // 6. FullLogIter read_all error and parse_group_txs error on a 1-segment lane.
    let d1 = FaultDisk::new();
    let r_toggle = Arc::new(FailOnCallReader::new(0));
    let r_owned = Arc::clone(&r_toggle);
    let r_dyn: Arc<dyn Reader> = r_owned;
    let l1 = Lane::create("it1", opts(64 * 1024 * 1024), as_disk(&d1), r_dyn).expect("create");
    l1.write(&[row_tx(1, 7, b"a", b"1")], Save::Disk)
        .expect("tx 1");
    for k in [0usize, 1] {
        let mut it_f = l1.log(Lsn(0)).expect("log");
        d1.set_io_countdown(Some(k));
        assert!(matches!(it_f.next(), Some(Err(StoreError::Io(_)))));
        d1.set_io_countdown(None);
    }
    // Fail on the 2nd reader.first call inside load_next (after walk_segment's 1st call).
    r_toggle.calls.store(0, Ordering::SeqCst);
    r_toggle.fail_on.store(2, Ordering::SeqCst);
    let mut it_p = l1.log(Lsn(0)).expect("log parse fail");
    assert!(matches!(it_p.next(), Some(Err(StoreError::Damaged(_)))));
    r_toggle.fail_on.store(0, Ordering::SeqCst);

    // 7. TenantLogIter file_len error (0), header read error (1), body read error (2), decode_group error, parse error.
    for k in [0usize, 1, 2] {
        let mut it_t = l1.log_of(7, Lsn(0)).expect("log_of");
        d1.set_io_countdown(Some(k));
        assert!(matches!(it_t.next(), Some(Err(StoreError::Io(_)))));
        d1.set_io_countdown(None);
    }
    r_toggle.calls.store(0, Ordering::SeqCst);
    r_toggle.fail_on.store(1, Ordering::SeqCst);
    let mut it_tp = l1.log_of(7, Lsn(0)).expect("log_of parse fail");
    assert!(matches!(it_tp.next(), Some(Err(StoreError::Damaged(_)))));
    r_toggle.fail_on.store(0, Ordering::SeqCst);

    let mut it_td = l1.log_of(7, Lsn(0)).expect("log_of decode fail");
    d1.patch_bytes_synced(
        &Path::new("it1").join(segment_filename(1)),
        BLOCK_BYTES as u64 + 60,
        &[0xFF],
    );
    assert!(matches!(it_td.next(), Some(Err(StoreError::Damaged(_)))));
}
