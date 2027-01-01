//! Recording in-memory disk, fault injection, poison tracking, and cut replay.

use super::RigError;
use crate::model::SplitMix64;
use lotaki_store::{Disk, DiskFile, OpenMode, StoreError};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

const REL_ROOT_ID: u64 = 0;
const ABS_ROOT_ID: u64 = 1;
const PARTIAL_FAULT_BYTES: usize = 512;

/// Disk durability model used when generating power-cut images.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskOrder {
    /// Only operations covered by `sync_all`/`sync_data` (and `sync_dir` for folder entries) survive.
    StrictFlushedOnly,
    /// Unflushed file writes survive in issue order up to a prefix; folder entries need `sync_dir`.
    OrderedWrites,
    /// Folder entry creations, renames, and removals survive immediately; file data needs sync.
    DirEntriesImmediate,
}

/// How an unflushed write may tear during a power cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TearGranularity {
    /// Keep or drop the full write operation.
    WholeOp,
    /// Allow tearing at 512-byte sector boundaries.
    Sector512,
    /// Allow tearing at 4096-byte block boundaries.
    Block4096,
}

/// Kernel behavior when a `Disk` or `DiskFile` call fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelWriteModel {
    /// Unwritten pages or entries stay visible in cache and are poisoned against later syncs.
    KeepUnwrittenReadable,
    /// Unwritten pages or entries revert immediately to `synced` on failure.
    DropUnwritten,
}

/// Which `Disk` or `DiskFile` call a fault rule targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// `Disk::open_file`.
    OpenFile,
    /// `Disk::create_dir_all`.
    CreateDirAll,
    /// `Disk::read_dir`.
    ReadDir,
    /// `Disk::rename`.
    Rename,
    /// `Disk::remove_file`.
    RemoveFile,
    /// `Disk::remove_dir_all`.
    RemoveDirAll,
    /// `Disk::exists`.
    Exists,
    /// `Disk::sync_dir`.
    SyncDir,
    /// `Disk::random_seed`.
    RandomSeed,
    /// `DiskFile::read_exact_at`.
    ReadExactAt,
    /// `DiskFile::write_all_at`.
    WriteAllAt,
    /// `DiskFile::file_len`.
    FileLen,
    /// `DiskFile::set_len`.
    SetLen,
    /// `DiskFile::sync_all`.
    SyncAll,
    /// `DiskFile::sync_data`.
    SyncData,
    /// `DiskFile::try_lock_exclusive`.
    TryLockExclusive,
}

impl FaultKind {
    const fn index(self) -> usize {
        self as usize
    }
}

/// One recorded mutating, sync, or entropy operation stored in call order.
#[derive(Clone, PartialEq, Eq)]
pub enum DiskOp {
    /// Recorded `create_dir_all`.
    CreateDirAll {
        /// Normalized directory path.
        path: PathBuf,
    },
    /// Recorded `open_file`.
    OpenFile {
        /// Normalized file path.
        path: PathBuf,
        /// Mode requested when opening.
        mode: OpenMode,
        /// Unique handle identifier.
        handle: u64,
        /// Inode identifier backing this handle.
        inode: u64,
    },
    /// Recorded `write_all_at` carrying only bytes actually applied.
    WriteAllAt {
        /// Handle issuing the write.
        handle: u64,
        /// Target inode.
        inode: u64,
        /// Normalized path at open time.
        path: PathBuf,
        /// Byte offset written.
        offset: u64,
        /// Bytes applied to the inode.
        bytes: Vec<u8>,
    },
    /// Recorded `set_len`.
    SetLen {
        /// Handle issuing the truncation or extension.
        handle: u64,
        /// Target inode.
        inode: u64,
        /// Normalized path at open time.
        path: PathBuf,
        /// New file length in bytes.
        len: u64,
    },
    /// Recorded `rename`.
    Rename {
        /// Source path.
        from: PathBuf,
        /// Destination path.
        to: PathBuf,
    },
    /// Recorded `remove_file`.
    RemoveFile {
        /// Path unlinked.
        path: PathBuf,
    },
    /// Recorded `remove_dir_all`.
    RemoveDirAll {
        /// Directory tree removed.
        path: PathBuf,
    },
    /// Recorded `sync_data`.
    SyncData {
        /// Handle issuing the sync.
        handle: u64,
        /// Target inode.
        inode: u64,
        /// Normalized path at open time.
        path: PathBuf,
    },
    /// Recorded `sync_all`.
    SyncAll {
        /// Handle issuing the sync.
        handle: u64,
        /// Target inode.
        inode: u64,
        /// Normalized path at open time.
        path: PathBuf,
    },
    /// Recorded `sync_dir`.
    SyncDir {
        /// Directory path synced.
        path: PathBuf,
    },
    /// Recorded `random_seed` (redacted in `Debug`).
    RandomSeed {
        /// Seed value returned.
        value: u64,
    },
}

impl fmt::Debug for DiskOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateDirAll { path } => {
                f.debug_struct("CreateDirAll").field("path", path).finish()
            }
            Self::OpenFile {
                path,
                mode,
                handle,
                inode,
            } => f
                .debug_struct("OpenFile")
                .field("path", path)
                .field("mode", mode)
                .field("handle", handle)
                .field("inode", inode)
                .finish(),
            Self::WriteAllAt {
                handle,
                inode,
                path,
                offset,
                bytes,
            } => f
                .debug_struct("WriteAllAt")
                .field("handle", handle)
                .field("inode", inode)
                .field("path", path)
                .field("offset", offset)
                .field("bytes", bytes)
                .finish(),
            Self::SetLen {
                handle,
                inode,
                path,
                len,
            } => f
                .debug_struct("SetLen")
                .field("handle", handle)
                .field("inode", inode)
                .field("path", path)
                .field("len", len)
                .finish(),
            Self::Rename { from, to } => f
                .debug_struct("Rename")
                .field("from", from)
                .field("to", to)
                .finish(),
            Self::RemoveFile { path } => f.debug_struct("RemoveFile").field("path", path).finish(),
            Self::RemoveDirAll { path } => {
                f.debug_struct("RemoveDirAll").field("path", path).finish()
            }
            Self::SyncData {
                handle,
                inode,
                path,
            } => f
                .debug_struct("SyncData")
                .field("handle", handle)
                .field("inode", inode)
                .field("path", path)
                .finish(),
            Self::SyncAll {
                handle,
                inode,
                path,
            } => f
                .debug_struct("SyncAll")
                .field("handle", handle)
                .field("inode", inode)
                .field("path", path)
                .finish(),
            Self::SyncDir { path } => f.debug_struct("SyncDir").field("path", path).finish(),
            Self::RandomSeed { .. } => f
                .debug_struct("RandomSeed")
                .field("value", &format_args!("<hidden>"))
                .finish(),
        }
    }
}

/// One poison mark emitted by a failed call under `KeepUnwrittenReadable`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PoisonMark {
    /// Failed `sync_data`/`sync_all`: poisons all currently dirty bytes and length delta.
    FileDirty {
        /// Target inode.
        inode: u64,
    },
    /// Failed `write_all_at`: poisons `[from_offset, from_offset + len)` and optionally length.
    FileRange {
        /// Target inode.
        inode: u64,
        /// Start offset of the poisoned range (including any zero hole).
        from_offset: u64,
        /// Length of the poisoned range in bytes.
        len: u64,
        /// Whether `synced.len()` is frozen against later sync promotion.
        poisons_len: bool,
    },
    /// Failed `sync_dir`: poisons all currently dirty directory entries in `path`.
    DirDirty {
        /// Directory path.
        path: PathBuf,
    },
}

/// Recorded operations plus ordered poison events from failed calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedTrace {
    /// Recorded operations in call order.
    pub ops: Vec<DiskOp>,
    /// Poison events sorted by non-decreasing `at_op_count` in `0..=ops.len()`.
    pub poison_events: Vec<(usize, PoisonMark)>,
}

impl RecordedTrace {
    /// Wraps `ops` with no poison events.
    #[must_use]
    pub fn from_ops(ops: Vec<DiskOp>) -> Self {
        Self {
            ops,
            poison_events: Vec::new(),
        }
    }
}

/// Which layer `RecordingDisk::materialize_to` writes to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterializeState {
    /// Write only synced files and directory entries.
    SyncedOnly,
    /// Write unsynced files and directory entries as currently visible.
    IncludeUnsynced,
}

/// Exact specification for reproducing a single power-cut state from a trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutSpec {
    /// Inclusive 0-indexed horizon into `trace.ops`.
    pub cut_index: usize,
    /// Durability ordering model.
    pub order: DiskOrder,
    /// Tear granularity applied to unflushed writes.
    pub tear: TearGranularity,
    /// Strictly ascending indices in `0..=cut_index` naming surviving unflushed ops.
    pub surviving_unflushed: Vec<usize>,
    /// Optional torn length (`< bytes.len()`) applied to the last surviving unflushed write.
    pub tear_len: Option<u64>,
    /// Deterministic seed used when reproducing choices.
    pub seed: u64,
}

/// Byte offset from which bytes on `path` lie past the last recorded flush.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnflushedRange {
    /// Path relative to the normalized root.
    pub path: PathBuf,
    /// Starting byte offset of the unflushed tail.
    pub from_offset: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Synced,
    Unsynced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirEntry {
    File(u64),
    Dir(u64),
}

#[derive(Clone, Default)]
struct DirState {
    synced: BTreeMap<String, DirEntry>,
    unsynced: BTreeMap<String, DirEntry>,
    poisoned_names: BTreeSet<String>,
}

impl DirState {
    fn entries(&self, layer: Layer) -> &BTreeMap<String, DirEntry> {
        match layer {
            Layer::Synced => &self.synced,
            Layer::Unsynced => &self.unsynced,
        }
    }

    fn revert_to_synced(&mut self) {
        self.unsynced.clone_from(&self.synced);
    }

    fn poison_dirty(&mut self) {
        let mut names = BTreeSet::new();
        for name in self.synced.keys().chain(self.unsynced.keys()) {
            if self.synced.get(name) != self.unsynced.get(name) {
                names.insert(name.clone());
            }
        }
        self.poisoned_names.extend(names);
    }

    fn sync_non_poisoned(&mut self) -> Vec<String> {
        let keys: Vec<String> = self
            .synced
            .keys()
            .chain(self.unsynced.keys())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut promoted = Vec::new();
        for name in keys {
            if self.poisoned_names.contains(&name) {
                continue;
            }
            match self.unsynced.get(&name).copied() {
                Some(entry) => {
                    self.synced.insert(name.clone(), entry);
                }
                None => {
                    self.synced.remove(&name);
                }
            }
            promoted.push(name);
        }
        promoted
    }

    fn sync_only(&self) -> Self {
        Self {
            synced: self.synced.clone(),
            unsynced: self.synced.clone(),
            poisoned_names: BTreeSet::new(),
        }
    }

    fn clear_poison(&mut self) {
        self.poisoned_names.clear();
    }
}

#[derive(Clone, Default)]
struct InodeData {
    synced: Vec<u8>,
    unsynced: Vec<u8>,
    poisoned_ranges: Vec<(u64, u64)>,
    poison_len_frozen: bool,
}

fn u64_to_usize(value: u64) -> usize {
    usize::try_from(value).expect("u64 fits in usize")
}

impl InodeData {
    fn revert_to_synced(&mut self) {
        self.unsynced.clone_from(&self.synced);
    }

    fn apply_write(&mut self, offset: u64, bytes: &[u8]) -> Result<(u64, u64), StoreError> {
        let prev_len = self.unsynced.len() as u64;
        if bytes.is_empty() {
            return Ok((prev_len, prev_len));
        }
        let end_u64 = offset
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| StoreError::Io("write offset overflow".to_owned()))?;
        let end = u64_to_usize(end_u64);
        let start = u64_to_usize(offset);
        if end > self.unsynced.len() {
            self.unsynced.resize(end, 0);
        }
        self.unsynced[start..end].copy_from_slice(bytes);
        Ok((prev_len, end_u64))
    }

    fn apply_set_len(&mut self, len: u64) {
        self.unsynced.resize(u64_to_usize(len), 0);
    }

    fn poison_range(&mut self, from_offset: u64, len: u64, poisons_len: bool) {
        if let Some(end) = from_offset.checked_add(len)
            && len > 0
        {
            self.poisoned_ranges.push((from_offset, end));
        }
        if poisons_len {
            self.poison_len_frozen = true;
        }
    }

    fn poison_dirty(&mut self) {
        let common = self.synced.len().min(self.unsynced.len());
        let mut run_start: Option<usize> = None;
        for i in 0..common {
            if self.synced[i] != self.unsynced[i] {
                if run_start.is_none() {
                    run_start = Some(i);
                }
            } else if let Some(s) = run_start.take() {
                self.poisoned_ranges.push((s as u64, i as u64));
            }
        }
        if let Some(s) = run_start {
            self.poisoned_ranges.push((s as u64, common as u64));
        }
        if self.unsynced.len() != self.synced.len() {
            let lo = self.synced.len().min(self.unsynced.len()) as u64;
            let hi = self.synced.len().max(self.unsynced.len()) as u64;
            self.poisoned_ranges.push((lo, hi));
            self.poison_len_frozen = true;
        }
    }

    fn is_poisoned(&self, idx: u64) -> bool {
        self.poisoned_ranges
            .iter()
            .any(|&(start, end)| idx >= start && idx < end)
    }

    fn sync_non_poisoned(&mut self) {
        let new_len = if self.poison_len_frozen {
            self.synced.len()
        } else {
            self.unsynced.len()
        };
        if new_len != self.synced.len() {
            self.synced.resize(new_len, 0);
        }
        let copy_len = new_len.min(self.unsynced.len());
        if self.poisoned_ranges.is_empty() {
            self.synced[..copy_len].copy_from_slice(&self.unsynced[..copy_len]);
            return;
        }
        for i in 0..copy_len {
            if !self.is_poisoned(i as u64) {
                self.synced[i] = self.unsynced[i];
            }
        }
    }

    fn sync_only(&self) -> Self {
        Self {
            synced: self.synced.clone(),
            unsynced: self.synced.clone(),
            poisoned_ranges: Vec::new(),
            poison_len_frozen: false,
        }
    }

    fn clear_poison(&mut self) {
        self.poisoned_ranges.clear();
        self.poison_len_frozen = false;
    }
}

#[derive(Clone)]
struct PendingFileOp {
    op_idx: usize,
    ranges: Vec<(u64, u64)>,
    touches_len: bool,
}

#[derive(Clone)]
struct PendingDirOp {
    op_idx: usize,
    remaining: BTreeSet<(u64, String)>,
}

#[derive(Clone)]
struct FaultRule {
    kind: FaultKind,
    nth: usize,
    model: KernelWriteModel,
}

#[derive(Clone)]
pub(crate) struct DiskSnapshot {
    dirs: BTreeMap<u64, DirState>,
    inodes: BTreeMap<u64, InodeData>,
    next_dir_id: u64,
    next_inode: u64,
    next_handle: u64,
}

#[derive(Clone)]
struct DiskState {
    dirs: BTreeMap<u64, DirState>,
    inodes: BTreeMap<u64, InodeData>,
    next_dir_id: u64,
    next_inode: u64,
    next_handle: u64,
    locks: BTreeMap<u64, u64>,
    ops: Vec<DiskOp>,
    poison_events: Vec<(usize, PoisonMark)>,
    rng: SplitMix64,
    fault_counts: [usize; 16],
    armed_fault: Option<FaultRule>,
    fault_fired: Option<(FaultKind, usize)>,
    faulted_path: PathBuf,
    faulted_at_op_count: Option<usize>,
}

impl DiskState {
    fn new(seed: u64) -> Self {
        let mut dirs = BTreeMap::new();
        dirs.insert(REL_ROOT_ID, DirState::default());
        dirs.insert(ABS_ROOT_ID, DirState::default());
        Self {
            dirs,
            inodes: BTreeMap::new(),
            next_dir_id: 2,
            next_inode: 1,
            next_handle: 1,
            locks: BTreeMap::new(),
            ops: Vec::new(),
            poison_events: Vec::new(),
            rng: SplitMix64::new(seed),
            fault_counts: [0; 16],
            armed_fault: None,
            fault_fired: None,
            faulted_path: PathBuf::new(),
            faulted_at_op_count: None,
        }
    }

    fn snapshot(&self) -> DiskSnapshot {
        DiskSnapshot {
            dirs: self.dirs.clone(),
            inodes: self.inodes.clone(),
            next_dir_id: self.next_dir_id,
            next_inode: self.next_inode,
            next_handle: self.next_handle,
        }
    }

    fn from_snapshot(snap: DiskSnapshot, seed: u64) -> Self {
        Self {
            dirs: snap.dirs,
            inodes: snap.inodes,
            next_dir_id: snap.next_dir_id,
            next_inode: snap.next_inode,
            next_handle: snap.next_handle,
            locks: BTreeMap::new(),
            ops: Vec::new(),
            poison_events: Vec::new(),
            rng: SplitMix64::new(seed),
            fault_counts: [0; 16],
            armed_fault: None,
            fault_fired: None,
            faulted_path: PathBuf::new(),
            faulted_at_op_count: None,
        }
    }

    fn check_fault(&mut self, kind: FaultKind, path: &Path) -> Option<KernelWriteModel> {
        let idx = self.fault_counts[kind.index()];
        self.fault_counts[kind.index()] = idx + 1;
        let rule = self.armed_fault.as_ref()?;
        if rule.kind == kind && rule.nth == idx {
            let model = rule.model;
            self.fault_fired = Some((kind, idx));
            self.faulted_at_op_count = Some(self.ops.len());
            self.faulted_path = if kind == FaultKind::RandomSeed {
                PathBuf::new()
            } else {
                normalize_path(path)
            };
            self.armed_fault = None;
            Some(model)
        } else {
            None
        }
    }

    fn alloc_dir(&mut self) -> u64 {
        let id = self.next_dir_id;
        self.next_dir_id += 1;
        self.dirs.insert(id, DirState::default());
        id
    }

    fn alloc_inode(&mut self) -> u64 {
        let id = self.next_inode;
        self.next_inode += 1;
        self.inodes.insert(id, InodeData::default());
        id
    }

    fn alloc_handle(&mut self) -> u64 {
        let id = self.next_handle;
        self.next_handle += 1;
        id
    }

    fn resolve_dir(&self, path: &Path, layer: Layer) -> Option<u64> {
        resolve_dir_in(&self.dirs, path, layer)
    }

    fn resolve_entry(&self, path: &Path, layer: Layer) -> Option<(u64, String, Option<DirEntry>)> {
        let norm = normalize_path(path);
        let name = norm.file_name()?.to_string_lossy().into_owned();
        let parent_id = self.resolve_dir(&parent_of(&norm), layer)?;
        let entry = self
            .dirs
            .get(&parent_id)
            .expect("resolved dir exists")
            .entries(layer)
            .get(&name)
            .copied();
        Some((parent_id, name, entry))
    }

    fn path_exists(&self, path: &Path, layer: Layer) -> bool {
        let norm = normalize_path(path);
        if norm == Path::new(".") || norm == Path::new("/") {
            return true;
        }
        self.resolve_entry(&norm, layer)
            .is_some_and(|(_, _, entry)| entry.is_some())
    }

    fn ensure_dir_chain(
        &mut self,
        path: &Path,
        synced: bool,
    ) -> Result<Vec<(u64, String)>, StoreError> {
        let norm = normalize_path(path);
        let mut cur = root_id_for(&norm);
        let mut created = Vec::new();
        for comp in norm.components() {
            let Component::Normal(raw) = comp else {
                continue;
            };
            let name = raw.to_string_lossy().into_owned();
            let existing = self.dirs[&cur].unsynced.get(&name).copied();
            match existing {
                Some(DirEntry::Dir(next)) => cur = next,
                Some(DirEntry::File(_)) => {
                    return Err(StoreError::Io(format!(
                        "path component is a file: {}",
                        norm.display()
                    )));
                }
                None => {
                    let next = self.alloc_dir();
                    let dir = self.dirs.get_mut(&cur).expect("dir exists");
                    dir.unsynced.insert(name.clone(), DirEntry::Dir(next));
                    if synced {
                        dir.synced.insert(name.clone(), DirEntry::Dir(next));
                    } else {
                        created.push((cur, name));
                    }
                    cur = next;
                }
            }
        }
        Ok(created)
    }

    fn revert_dir_of(&mut self, path: &Path) {
        if let Some(parent_id) = self.resolve_dir(&parent_of(path), Layer::Unsynced)
            && let Some(dir) = self.dirs.get_mut(&parent_id)
        {
            dir.revert_to_synced();
        }
    }

    fn collect_unflushed(&self, dir_id: u64, rel: &Path, out: &mut Vec<UnflushedRange>) {
        let dir = self.dirs.get(&dir_id).expect("dir exists");
        for (name, &entry) in &dir.unsynced {
            let child_rel = rel.join(name);
            match entry {
                DirEntry::Dir(sub_id) => self.collect_unflushed(sub_id, &child_rel, out),
                DirEntry::File(inode) => {
                    let data = self.inodes.get(&inode).expect("inode exists");
                    let synced_len = data.synced.len();
                    if data.unsynced.len() > synced_len
                        && data.unsynced[..synced_len] == data.synced[..]
                    {
                        out.push(UnflushedRange {
                            path: child_rel,
                            from_offset: synced_len as u64,
                        });
                    }
                }
            }
        }
    }

    fn write_dir_to_os(&self, dir_id: u64, target: &Path, layer: Layer) -> Result<u64, RigError> {
        let dir = self.dirs.get(&dir_id).expect("dir exists");
        fs::create_dir_all(target).map_err(rig_io)?;
        let mut total = 0u64;
        for (name, &entry) in dir.entries(layer) {
            let child = target.join(name);
            match entry {
                DirEntry::Dir(sub_id) => {
                    total += self.write_dir_to_os(sub_id, &child, layer)?;
                }
                DirEntry::File(inode) => {
                    let bytes = match layer {
                        Layer::Synced => self.inodes[&inode].synced.as_slice(),
                        Layer::Unsynced => self.inodes[&inode].unsynced.as_slice(),
                    };
                    fs::write(&child, bytes).map_err(rig_io)?;
                    total += bytes.len() as u64;
                }
            }
        }
        Ok(total)
    }
}

pub(crate) fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        if !matches!(comp, Component::CurDir) {
            out.push(comp.as_os_str());
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

pub(crate) fn parent_of(path: &Path) -> PathBuf {
    let norm = normalize_path(path);
    match norm.parent() {
        Some(p) if !p.as_os_str().is_empty() => normalize_path(p),
        _ => PathBuf::from("."),
    }
}

pub(crate) fn new_dir_of(path: &Path) -> Result<PathBuf, RigError> {
    let norm = normalize_path(path);
    let Some(name) = norm.file_name() else {
        return Err(RigError::InvalidConfig(format!(
            "path lacks file_name: {}",
            norm.display()
        )));
    };
    let mut new_name = name.to_os_string();
    new_name.push(".new");
    Ok(normalize_path(&parent_of(&norm).join(new_name)))
}

fn root_id_for(norm: &Path) -> u64 {
    if norm.is_absolute() {
        ABS_ROOT_ID
    } else {
        REL_ROOT_ID
    }
}

pub(crate) fn rig_io<E: fmt::Display>(err: E) -> RigError {
    RigError::Io(err.to_string())
}

fn fault_err(kind: FaultKind) -> StoreError {
    StoreError::Io(format!("injected fault: {kind:?}"))
}

fn validate_empty_or_missing_dir(dir: &Path) -> Result<(), RigError> {
    match fs::symlink_metadata(dir) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(rig_io(err)),
        Ok(meta) => {
            if !meta.is_dir() {
                return Err(RigError::InvalidConfig(format!(
                    "target is not a directory: {}",
                    dir.display()
                )));
            }
            if fs::read_dir(dir).map_err(rig_io)?.next().is_some() {
                return Err(RigError::InvalidConfig(format!(
                    "target directory is not empty: {}",
                    dir.display()
                )));
            }
            Ok(())
        }
    }
}

pub(crate) struct PathMap {
    src: PathBuf,
    src_new: PathBuf,
    src_parent: PathBuf,
    dst: PathBuf,
    dst_new: PathBuf,
    dst_parent: PathBuf,
}

impl PathMap {
    pub(crate) fn new(source_root: &Path, dir: &Path) -> Result<Self, RigError> {
        let src = normalize_path(source_root);
        let dst = normalize_path(dir);
        let src_new = new_dir_of(&src)?;
        let dst_new = new_dir_of(&dst)?;
        Ok(Self {
            src_parent: parent_of(&src),
            dst_parent: parent_of(&dst),
            src,
            src_new,
            dst,
            dst_new,
        })
    }

    fn remap(&self, path: &Path, allow_parent: bool) -> Result<PathBuf, RigError> {
        let norm = normalize_path(path);
        if norm == self.src {
            return Ok(self.dst.clone());
        }
        if let Ok(rel) = norm.strip_prefix(&self.src) {
            return Ok(normalize_path(&self.dst.join(rel)));
        }
        if norm == self.src_new {
            return Ok(self.dst_new.clone());
        }
        if let Ok(rel) = norm.strip_prefix(&self.src_new) {
            return Ok(normalize_path(&self.dst_new.join(rel)));
        }
        if allow_parent && norm == self.src_parent {
            return Ok(self.dst_parent.clone());
        }
        Err(RigError::InvalidConfig(format!(
            "unmapped path outside source_root: {}",
            norm.display()
        )))
    }
}

fn resolve_dir_in(dirs: &BTreeMap<u64, DirState>, path: &Path, layer: Layer) -> Option<u64> {
    let norm = normalize_path(path);
    let mut cur = root_id_for(&norm);
    for comp in norm.components() {
        if let Component::Normal(name) = comp {
            let name = name.to_string_lossy();
            match dirs
                .get(&cur)
                .expect("dir exists")
                .entries(layer)
                .get(name.as_ref())?
            {
                DirEntry::Dir(next) => cur = *next,
                DirEntry::File(_) => return None,
            }
        }
    }
    Some(cur)
}

fn remap_snapshot(snap: &DiskSnapshot, map: &PathMap, synced_only: bool) -> DiskSnapshot {
    let mut out = DiskState::new(0);
    out.next_dir_id = snap.next_dir_id;
    out.next_inode = snap.next_inode;
    out.next_handle = snap.next_handle;
    out.ensure_dir_chain(&map.dst_parent, true)
        .expect("empty disk has no file components");

    // Internal invariant: remap_snapshot only runs on live snapshots created by replay_phase1.
    let src_pid =
        resolve_dir_in(&snap.dirs, &map.src_parent, Layer::Unsynced).expect("src parent exists");
    let dst_parent_id = out
        .resolve_dir(&map.dst_parent, Layer::Synced)
        .expect("dst parent created");

    let src_parent_dir = &snap.dirs[&src_pid];
    let dst_parent_dir = out.dirs.get_mut(&dst_parent_id).expect("dst parent");
    for (src_path, dst_path) in [(&map.src, &map.dst), (&map.src_new, &map.dst_new)] {
        let src_name = src_path
            .file_name()
            .expect("validated file_name")
            .to_string_lossy()
            .into_owned();
        let dst_name = dst_path
            .file_name()
            .expect("validated file_name")
            .to_string_lossy()
            .into_owned();
        if let Some(&entry) = src_parent_dir.synced.get(&src_name) {
            dst_parent_dir.synced.insert(dst_name.clone(), entry);
            if synced_only {
                dst_parent_dir.unsynced.insert(dst_name.clone(), entry);
            }
        }
        if !synced_only && let Some(&entry) = src_parent_dir.unsynced.get(&src_name) {
            dst_parent_dir.unsynced.insert(dst_name, entry);
        }
    }

    for (&id, dir) in &snap.dirs {
        if id == REL_ROOT_ID || id == ABS_ROOT_ID || id == src_pid {
            continue;
        }
        let cloned = if synced_only {
            dir.sync_only()
        } else {
            dir.clone()
        };
        out.dirs.insert(id, cloned);
    }
    for (&id, data) in &snap.inodes {
        let cloned = if synced_only {
            data.sync_only()
        } else {
            data.clone()
        };
        out.inodes.insert(id, cloned);
    }
    out.snapshot()
}

fn intersect_ranges(a: &[(u64, u64)], b: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut hits = Vec::new();
    for &(s, e) in a {
        for &(ps, pe) in b {
            let lo = s.max(ps);
            let hi = e.min(pe);
            if lo < hi {
                hits.push((lo, hi));
            }
        }
    }
    hits.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (s, e) in hits {
        if let Some(last) = merged.last_mut()
            && s <= last.1
        {
            last.1 = last.1.max(e);
        } else {
            merged.push((s, e));
        }
    }
    merged
}

fn poison_inode_mut(
    state: &mut DiskState,
    inode: u64,
    at: usize,
) -> Result<&mut InodeData, RigError> {
    state.inodes.get_mut(&inode).ok_or_else(|| {
        RigError::InvalidConfig(format!("poison inode {inode} absent before op {at}"))
    })
}

fn apply_poison_mark(
    state: &mut DiskState,
    mark: &PoisonMark,
    at: usize,
    map: &PathMap,
) -> Result<(), RigError> {
    match mark {
        PoisonMark::FileDirty { inode } => {
            poison_inode_mut(state, *inode, at)?.poison_dirty();
        }
        PoisonMark::FileRange {
            inode,
            from_offset,
            len,
            poisons_len,
        } => {
            poison_inode_mut(state, *inode, at)?.poison_range(*from_offset, *len, *poisons_len);
        }
        PoisonMark::DirDirty { path } => {
            let mapped = map
                .remap(path, true)
                .expect("validated in validate_trace_poison");
            if let Some(dir_id) = state.resolve_dir(&mapped, Layer::Unsynced) {
                state
                    .dirs
                    .get_mut(&dir_id)
                    .expect("dir exists")
                    .poison_dirty();
            }
        }
    }
    Ok(())
}

fn validate_trace_poison(trace: &RecordedTrace, map: &PathMap) -> Result<(), RigError> {
    let mut prev_at = 0usize;

    for (idx, &(at, ref mark)) in trace.poison_events.iter().enumerate() {
        if idx > 0 && at < prev_at {
            return Err(RigError::InvalidConfig(
                "poison_events are not sorted by at_op_count".to_owned(),
            ));
        }
        if at > trace.ops.len() {
            return Err(RigError::InvalidConfig(format!(
                "poison at_op_count {at} exceeds trace length {}",
                trace.ops.len()
            )));
        }
        prev_at = at;

        match mark {
            PoisonMark::FileDirty { .. } => {}
            PoisonMark::FileRange {
                from_offset, len, ..
            } => {
                if from_offset.checked_add(*len).is_none() {
                    return Err(RigError::InvalidConfig(
                        "poison FileRange offset + len overflows u64".to_owned(),
                    ));
                }
            }
            PoisonMark::DirDirty { path } => {
                let _ = map.remap(path, true)?;
            }
        }
    }
    Ok(())
}

fn validate_op_paths(op: &DiskOp, map: &PathMap) -> Result<(), RigError> {
    let paths: [Option<(&Path, bool)>; 2] = match op {
        DiskOp::Rename { from, to } => [Some((from, false)), Some((to, false))],
        DiskOp::SyncDir { path } => [Some((path, true)), None],
        DiskOp::RandomSeed { .. } => [None, None],
        DiskOp::CreateDirAll { path }
        | DiskOp::OpenFile { path, .. }
        | DiskOp::WriteAllAt { path, .. }
        | DiskOp::SetLen { path, .. }
        | DiskOp::RemoveFile { path }
        | DiskOp::RemoveDirAll { path }
        | DiskOp::SyncData { path, .. }
        | DiskOp::SyncAll { path, .. } => [Some((path, false)), None],
    };
    for (p, allow_parent) in paths.into_iter().flatten() {
        let _ = map.remap(p, allow_parent)?;
    }
    Ok(())
}

fn remap_path_ok(map: &PathMap, path: &Path, allow_parent: bool) -> PathBuf {
    map.remap(path, allow_parent).expect("validated op path")
}

fn remap_op(op: &DiskOp, map: &PathMap) -> DiskOp {
    match op {
        DiskOp::CreateDirAll { path } => DiskOp::CreateDirAll {
            path: remap_path_ok(map, path, false),
        },
        DiskOp::OpenFile {
            path,
            mode,
            handle,
            inode,
        } => DiskOp::OpenFile {
            path: remap_path_ok(map, path, false),
            mode: *mode,
            handle: *handle,
            inode: *inode,
        },
        DiskOp::WriteAllAt {
            handle,
            inode,
            path,
            offset,
            bytes,
        } => DiskOp::WriteAllAt {
            handle: *handle,
            inode: *inode,
            path: remap_path_ok(map, path, false),
            offset: *offset,
            bytes: bytes.clone(),
        },
        DiskOp::SetLen {
            handle,
            inode,
            path,
            len,
        } => DiskOp::SetLen {
            handle: *handle,
            inode: *inode,
            path: remap_path_ok(map, path, false),
            len: *len,
        },
        DiskOp::Rename { from, to } => DiskOp::Rename {
            from: remap_path_ok(map, from, false),
            to: remap_path_ok(map, to, false),
        },
        DiskOp::RemoveFile { path } => DiskOp::RemoveFile {
            path: remap_path_ok(map, path, false),
        },
        DiskOp::RemoveDirAll { path } => DiskOp::RemoveDirAll {
            path: remap_path_ok(map, path, false),
        },
        DiskOp::SyncData {
            handle,
            inode,
            path,
        } => DiskOp::SyncData {
            handle: *handle,
            inode: *inode,
            path: remap_path_ok(map, path, false),
        },
        DiskOp::SyncAll {
            handle,
            inode,
            path,
        } => DiskOp::SyncAll {
            handle: *handle,
            inode: *inode,
            path: remap_path_ok(map, path, false),
        },
        DiskOp::SyncDir { path } => DiskOp::SyncDir {
            path: remap_path_ok(map, path, true),
        },
        DiskOp::RandomSeed { value } => DiskOp::RandomSeed { value: *value },
    }
}

fn apply_rename_unsynced(
    state: &mut DiskState,
    from: &Path,
    to: &Path,
) -> Result<Vec<(u64, String)>, StoreError> {
    let from_norm = normalize_path(from);
    let to_norm = normalize_path(to);
    let (from_pid, from_name, Some(entry)) = state
        .resolve_entry(&from_norm, Layer::Unsynced)
        .ok_or_else(|| StoreError::Io(format!("rename source missing: {}", from_norm.display())))?
    else {
        return Err(StoreError::Io(format!(
            "rename source missing: {}",
            from_norm.display()
        )));
    };
    let (to_pid, to_name, _) = state
        .resolve_entry(&to_norm, Layer::Unsynced)
        .ok_or_else(|| {
            StoreError::Io(format!(
                "rename target parent missing: {}",
                to_norm.display()
            ))
        })?;
    if from_norm == to_norm {
        return Ok(Vec::new());
    }
    state
        .dirs
        .get_mut(&from_pid)
        .expect("from parent")
        .unsynced
        .remove(&from_name);
    state
        .dirs
        .get_mut(&to_pid)
        .expect("to parent")
        .unsynced
        .insert(to_name.clone(), entry);
    Ok(vec![(from_pid, from_name), (to_pid, to_name)])
}

pub(crate) struct Phase1Summary {
    pub(crate) unflushed_data_ops: Vec<usize>,
    dir_entry_ops: BTreeSet<usize>,
    sync_or_entropy_ops: BTreeSet<usize>,
    flushed_ops: BTreeSet<usize>,
    state: DiskState,
    data_ops: BTreeMap<usize, Phase2Op>,
    max_inode: u64,
    max_handle: u64,
}

#[allow(
    clippy::too_many_lines,
    reason = "single-pass Phase 1 replay keeps poison and pending-op accounting together"
)]
pub(crate) fn replay_phase1(
    base: Option<&DiskSnapshot>,
    trace: &RecordedTrace,
    map: &PathMap,
    cut_index: usize,
) -> Result<Phase1Summary, RigError> {
    if trace.ops.is_empty() {
        return Err(RigError::InvalidConfig("trace.ops is empty".to_owned()));
    }
    if cut_index >= trace.ops.len() {
        return Err(RigError::InvalidConfig(format!(
            "cut_index {cut_index} out of bounds for len {}",
            trace.ops.len()
        )));
    }
    validate_trace_poison(trace, map)?;

    let mut state = if let Some(snap) = base {
        DiskState::from_snapshot(remap_snapshot(snap, map, false), 0)
    } else {
        let mut fresh = DiskState::new(0);
        fresh
            .ensure_dir_chain(&map.dst_parent, true)
            .expect("empty disk has no file components");
        fresh
    };

    let mut max_inode = base.map_or(0, |b| b.next_inode.saturating_sub(1));
    let mut max_handle = base.map_or(0, |b| b.next_handle.saturating_sub(1));
    let mut flushed_ops = BTreeSet::new();
    let mut dir_entry_ops = BTreeSet::new();
    let mut sync_or_entropy_ops = BTreeSet::new();
    let mut unflushed_data_ops = Vec::new();
    let mut data_ops: BTreeMap<usize, Phase2Op> = BTreeMap::new();
    let mut pending_file: BTreeMap<u64, Vec<PendingFileOp>> = BTreeMap::new();
    let mut pending_dir: Vec<PendingDirOp> = Vec::new();
    let mut pe_idx = 0usize;

    for (i, raw_op) in trace.ops[..=cut_index].iter().enumerate() {
        while pe_idx < trace.poison_events.len() && trace.poison_events[pe_idx].0 == i {
            apply_poison_mark(&mut state, &trace.poison_events[pe_idx].1, i, map)?;
            pe_idx += 1;
        }
        validate_op_paths(raw_op, map)?;
        let op = remap_op(raw_op, map);
        match &op {
            DiskOp::CreateDirAll { path } => {
                dir_entry_ops.insert(i);
                let created = state
                    .ensure_dir_chain(path, false)
                    .map_err(|e| RigError::InvalidConfig(e.to_string()))?;
                if created.is_empty() {
                    flushed_ops.insert(i);
                } else {
                    pending_dir.push(PendingDirOp {
                        op_idx: i,
                        remaining: created.into_iter().collect(),
                    });
                }
            }
            DiskOp::OpenFile {
                path,
                mode,
                handle,
                inode,
            } => {
                max_handle = max_handle.max(*handle);
                max_inode = max_inode.max(*inode);
                let (parent_id, name, existing) =
                    state.resolve_entry(path, Layer::Unsynced).ok_or_else(|| {
                        RigError::InvalidConfig(format!(
                            "parent missing for OpenFile: {}",
                            path.display()
                        ))
                    })?;
                match existing {
                    Some(DirEntry::File(target_inode)) => {
                        if *mode == OpenMode::CreateTruncate {
                            let data = state.inodes.entry(target_inode).or_default();
                            let prev_len = data.unsynced.len() as u64;
                            data.unsynced.clear();
                            data_ops.insert(i, Phase2Op::Truncate(target_inode));
                            pending_file
                                .entry(target_inode)
                                .or_default()
                                .push(PendingFileOp {
                                    op_idx: i,
                                    ranges: if prev_len > 0 {
                                        vec![(0, prev_len)]
                                    } else {
                                        Vec::new()
                                    },
                                    touches_len: prev_len > 0,
                                });
                        } else {
                            sync_or_entropy_ops.insert(i);
                        }
                    }
                    Some(DirEntry::Dir(_)) => {
                        return Err(RigError::InvalidConfig(format!(
                            "OpenFile targets directory: {}",
                            path.display()
                        )));
                    }
                    None => {
                        dir_entry_ops.insert(i);
                        state.inodes.entry(*inode).or_default();
                        state
                            .dirs
                            .get_mut(&parent_id)
                            .expect("parent dir")
                            .unsynced
                            .insert(name.clone(), DirEntry::File(*inode));
                        pending_dir.push(PendingDirOp {
                            op_idx: i,
                            remaining: BTreeSet::from([(parent_id, name)]),
                        });
                    }
                }
            }
            DiskOp::WriteAllAt {
                handle,
                inode,
                offset,
                bytes,
                ..
            } => {
                max_handle = max_handle.max(*handle);
                max_inode = max_inode.max(*inode);
                let data = state.inodes.entry(*inode).or_default();
                let (prev_len, end) = data
                    .apply_write(*offset, bytes)
                    .map_err(|e| RigError::InvalidConfig(e.to_string()))?;
                data_ops.insert(
                    i,
                    Phase2Op::Write {
                        inode: *inode,
                        offset: *offset,
                        bytes: bytes.clone(),
                        ranges: None,
                    },
                );
                pending_file.entry(*inode).or_default().push(PendingFileOp {
                    op_idx: i,
                    ranges: if *offset < end {
                        vec![(*offset, end)]
                    } else {
                        Vec::new()
                    },
                    touches_len: end > prev_len,
                });
            }
            DiskOp::SetLen {
                handle, inode, len, ..
            } => {
                max_handle = max_handle.max(*handle);
                max_inode = max_inode.max(*inode);
                let data = state.inodes.entry(*inode).or_default();
                let prev_len = data.unsynced.len() as u64;
                data.apply_set_len(*len);
                data_ops.insert(
                    i,
                    Phase2Op::SetLen {
                        inode: *inode,
                        len: *len,
                    },
                );
                let lo = (*len).min(prev_len);
                let hi = (*len).max(prev_len);
                pending_file.entry(*inode).or_default().push(PendingFileOp {
                    op_idx: i,
                    ranges: if lo < hi { vec![(lo, hi)] } else { Vec::new() },
                    touches_len: *len != prev_len,
                });
            }
            DiskOp::Rename { from, to } => {
                dir_entry_ops.insert(i);
                let dirty = apply_rename_unsynced(&mut state, from, to)
                    .map_err(|e| RigError::InvalidConfig(e.to_string()))?;
                if dirty.is_empty() {
                    flushed_ops.insert(i);
                } else {
                    pending_dir.push(PendingDirOp {
                        op_idx: i,
                        remaining: dirty.into_iter().collect(),
                    });
                }
            }
            DiskOp::RemoveFile { path } | DiskOp::RemoveDirAll { path } => {
                dir_entry_ops.insert(i);
                if let Some((parent_id, name, Some(_))) = state.resolve_entry(path, Layer::Unsynced)
                {
                    state
                        .dirs
                        .get_mut(&parent_id)
                        .expect("parent dir")
                        .unsynced
                        .remove(&name);
                    pending_dir.push(PendingDirOp {
                        op_idx: i,
                        remaining: BTreeSet::from([(parent_id, name)]),
                    });
                } else {
                    flushed_ops.insert(i);
                }
            }
            DiskOp::SyncData { handle, inode, .. } | DiskOp::SyncAll { handle, inode, .. } => {
                max_handle = max_handle.max(*handle);
                max_inode = max_inode.max(*inode);
                sync_or_entropy_ops.insert(i);
                if let Some(data) = state.inodes.get_mut(inode) {
                    data.sync_non_poisoned();
                    let frozen = data.poison_len_frozen;
                    let mut unpromoted = data.poisoned_ranges.clone();
                    if frozen {
                        unpromoted.push((data.synced.len() as u64, u64::MAX));
                    }
                    if let Some(list) = pending_file.get_mut(inode) {
                        let mut kept = Vec::new();
                        for mut p in list.drain(..) {
                            let next_ranges = intersect_ranges(&p.ranges, &unpromoted);
                            if (p.touches_len && frozen) || !next_ranges.is_empty() {
                                if !next_ranges.is_empty() {
                                    p.ranges = next_ranges;
                                    if let Some(Phase2Op::Write { ranges, .. }) =
                                        data_ops.get_mut(&p.op_idx)
                                    {
                                        *ranges = Some(p.ranges.clone());
                                    }
                                }
                                kept.push(p);
                            } else {
                                flushed_ops.insert(p.op_idx);
                            }
                        }
                        *list = kept;
                    }
                }
            }
            DiskOp::SyncDir { path } => {
                sync_or_entropy_ops.insert(i);
                if let Some(dir_id) = state.resolve_dir(path, Layer::Unsynced) {
                    let promoted = state
                        .dirs
                        .get_mut(&dir_id)
                        .expect("dir")
                        .sync_non_poisoned();
                    for pend in &mut pending_dir {
                        for name in &promoted {
                            pend.remaining.remove(&(dir_id, name.clone()));
                        }
                    }
                    let mut kept = Vec::new();
                    for pend in pending_dir.drain(..) {
                        if pend.remaining.is_empty() {
                            flushed_ops.insert(pend.op_idx);
                        } else {
                            kept.push(pend);
                        }
                    }
                    pending_dir = kept;
                }
            }
            DiskOp::RandomSeed { .. } => {
                sync_or_entropy_ops.insert(i);
            }
        }
    }

    while pe_idx < trace.poison_events.len() && trace.poison_events[pe_idx].0 == cut_index + 1 {
        apply_poison_mark(
            &mut state,
            &trace.poison_events[pe_idx].1,
            cut_index + 1,
            map,
        )?;
        pe_idx += 1;
    }

    for i in 0..=cut_index {
        if !dir_entry_ops.contains(&i)
            && !sync_or_entropy_ops.contains(&i)
            && !flushed_ops.contains(&i)
        {
            unflushed_data_ops.push(i);
        }
    }

    Ok(Phase1Summary {
        unflushed_data_ops,
        dir_entry_ops,
        sync_or_entropy_ops,
        flushed_ops,
        state,
        data_ops,
        max_inode,
        max_handle,
    })
}

#[derive(Clone)]
enum Phase2Op {
    Truncate(u64),
    Write {
        inode: u64,
        offset: u64,
        bytes: Vec<u8>,
        ranges: Option<Vec<(u64, u64)>>,
    },
    SetLen {
        inode: u64,
        len: u64,
    },
}

fn validate_cut_spec(p1: &Phase1Summary, spec: &CutSpec) -> Result<Vec<Phase2Op>, RigError> {
    for pair in spec.surviving_unflushed.windows(2) {
        if pair[0] >= pair[1] {
            return Err(RigError::InvalidConfig(
                "surviving_unflushed must be strictly ascending".to_owned(),
            ));
        }
    }
    if spec.surviving_unflushed.iter().any(|&i| i > spec.cut_index) {
        return Err(RigError::InvalidConfig(
            "surviving_unflushed entry exceeds cut_index".to_owned(),
        ));
    }
    if spec.tear == TearGranularity::WholeOp && spec.tear_len.is_some() {
        return Err(RigError::InvalidConfig(
            "tear_len is invalid under TearGranularity::WholeOp".to_owned(),
        ));
    }
    match spec.order {
        DiskOrder::StrictFlushedOnly => {
            if !spec.surviving_unflushed.is_empty() {
                return Err(RigError::InvalidConfig(
                    "StrictFlushedOnly requires empty surviving_unflushed".to_owned(),
                ));
            }
        }
        DiskOrder::OrderedWrites => {
            for &idx in &spec.surviving_unflushed {
                if p1.sync_or_entropy_ops.contains(&idx)
                    || p1.flushed_ops.contains(&idx)
                    || p1.dir_entry_ops.contains(&idx)
                {
                    return Err(RigError::InvalidConfig(format!(
                        "invalid surviving_unflushed op {idx} under OrderedWrites"
                    )));
                }
            }
            if p1.unflushed_data_ops.len() < spec.surviving_unflushed.len()
                || p1.unflushed_data_ops[..spec.surviving_unflushed.len()]
                    != spec.surviving_unflushed[..]
            {
                return Err(RigError::InvalidConfig(
                    "OrderedWrites requires a prefix of unflushed data ops".to_owned(),
                ));
            }
        }
        DiskOrder::DirEntriesImmediate => {
            for &idx in &spec.surviving_unflushed {
                if p1.sync_or_entropy_ops.contains(&idx)
                    || p1.flushed_ops.contains(&idx)
                    || p1.dir_entry_ops.contains(&idx)
                {
                    return Err(RigError::InvalidConfig(format!(
                        "invalid surviving_unflushed op {idx} under DirEntriesImmediate"
                    )));
                }
            }
        }
    }

    build_phase2_ops(p1, spec)
}

fn build_phase2_ops(p1: &Phase1Summary, spec: &CutSpec) -> Result<Vec<Phase2Op>, RigError> {
    let tear_target = if let Some(tear_len) = spec.tear_len {
        let (last_write, write_len) = spec
            .surviving_unflushed
            .iter()
            .rev()
            .find_map(|&idx| match &p1.data_ops[&idx] {
                Phase2Op::Write { bytes, .. } => Some((idx, bytes.len())),
                Phase2Op::Truncate(_) | Phase2Op::SetLen { .. } => None,
            })
            .ok_or_else(|| {
                RigError::InvalidConfig(
                    "tear_len requires a surviving unflushed WriteAllAt".to_owned(),
                )
            })?;
        if tear_len >= write_len as u64 {
            return Err(RigError::InvalidConfig(format!(
                "tear_len {tear_len} must be < write length {write_len}"
            )));
        }
        Some((last_write, u64_to_usize(tear_len)))
    } else {
        None
    };

    let mut ops = Vec::with_capacity(spec.surviving_unflushed.len());
    for &idx in &spec.surviving_unflushed {
        let mut op = p1.data_ops[&idx].clone();
        if let Some((target_idx, len)) = tear_target
            && target_idx == idx
            && let Phase2Op::Write { bytes, .. } = &mut op
        {
            bytes.truncate(len);
        }
        ops.push(op);
    }
    Ok(ops)
}

fn write_cut_trees(state: &DiskState, dst: &Path, dst_new: &Path) -> Result<(), RigError> {
    for target in [dst, dst_new] {
        if let Some(dir_id) = state.resolve_dir(target, Layer::Synced) {
            state.write_dir_to_os(dir_id, target, Layer::Synced)?;
        }
    }
    Ok(())
}

/// In-memory `Disk` that records operations and supports fault injection and cut replay.
pub struct RecordingDisk {
    state: Arc<Mutex<DiskState>>,
}

impl fmt::Debug for RecordingDisk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let st = self.state.lock().expect("recording disk lock");
        f.debug_struct("RecordingDisk")
            .field("seed", &format_args!("<hidden>"))
            .field("ops", &st.ops)
            .finish()
    }
}

impl RecordingDisk {
    /// Creates an empty recording disk seeded with `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            state: Arc::new(Mutex::new(DiskState::new(seed))),
        }
    }

    /// Returns a snapshot of every recorded operation in issue order.
    #[must_use]
    pub fn ops(&self) -> Vec<DiskOp> {
        self.state.lock().expect("recording disk lock").ops.clone()
    }

    /// Returns a snapshot of recorded operations and poison events.
    #[must_use]
    pub fn trace(&self) -> RecordedTrace {
        let st = self.state.lock().expect("recording disk lock");
        RecordedTrace {
            ops: st.ops.clone(),
            poison_events: st.poison_events.clone(),
        }
    }

    /// Returns an isolated deep clone with file locks cleared and no fault armed.
    #[must_use]
    pub fn fresh_clone(&self) -> Arc<RecordingDisk> {
        let mut cloned = self.state.lock().expect("recording disk lock").clone();
        cloned.locks.clear();
        cloned.armed_fault = None;
        cloned.fault_fired = None;
        cloned.faulted_path.clear();
        cloned.faulted_at_op_count = None;
        Arc::new(Self {
            state: Arc::new(Mutex::new(cloned)),
        })
    }

    /// Returns an isolated deep clone that fails the 0-indexed `nth` call matching `kind` once.
    #[must_use]
    pub fn with_fault(
        &self,
        kind: FaultKind,
        nth: usize,
        model: KernelWriteModel,
    ) -> Arc<RecordingDisk> {
        let mut cloned = self.state.lock().expect("recording disk lock").clone();
        cloned.locks.clear();
        cloned.fault_fired = None;
        cloned.faulted_path.clear();
        cloned.faulted_at_op_count = None;
        cloned.fault_counts[kind.index()] = 0;
        cloned.armed_fault = Some(FaultRule { kind, nth, model });
        Arc::new(Self {
            state: Arc::new(Mutex::new(cloned)),
        })
    }

    /// Returns `Some((kind, nth))` once the armed fault has fired, or `None` otherwise.
    #[must_use]
    pub fn fault_fired(&self) -> Option<(FaultKind, usize)> {
        self.state.lock().expect("recording disk lock").fault_fired
    }

    pub(crate) fn faulted_at_op_count(&self) -> Option<usize> {
        self.state
            .lock()
            .expect("recording disk lock")
            .faulted_at_op_count
    }

    pub(crate) fn faulted_path(&self) -> PathBuf {
        self.state
            .lock()
            .expect("recording disk lock")
            .faulted_path
            .clone()
    }

    pub(crate) fn synced_exists(&self, path: &Path) -> bool {
        self.state
            .lock()
            .expect("recording disk lock")
            .path_exists(path, Layer::Synced)
    }

    pub(crate) fn live_snapshot(&self) -> DiskSnapshot {
        self.state.lock().expect("recording disk lock").snapshot()
    }

    /// Returns `(path, synced_len)` relative to normalized `root` for files extending past sync.
    pub fn unflushed_ranges(&self, root: &Path) -> Result<Vec<UnflushedRange>, RigError> {
        let norm = normalize_path(root);
        let st = self.state.lock().expect("recording disk lock");
        let dir_id = st.resolve_dir(&norm, Layer::Unsynced).ok_or_else(|| {
            RigError::InvalidConfig(format!("root directory not found: {}", norm.display()))
        })?;
        let mut out = Vec::new();
        st.collect_unflushed(dir_id, Path::new(""), &mut out);
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    /// Writes `state` into missing or empty `dir`, returning total file bytes written.
    pub fn materialize_to(&self, dir: &Path, state: MaterializeState) -> Result<u64, RigError> {
        validate_empty_or_missing_dir(dir)?;
        let layer = match state {
            MaterializeState::SyncedOnly => Layer::Synced,
            MaterializeState::IncludeUnsynced => Layer::Unsynced,
        };
        let st = self.state.lock().expect("recording disk lock");
        let abs_entries = st.dirs[&ABS_ROOT_ID].entries(layer);
        let rel_entries = st.dirs[&REL_ROOT_ID].entries(layer);
        for name in abs_entries.keys() {
            if rel_entries.contains_key(name) {
                return Err(RigError::InvalidConfig(format!(
                    "relative and absolute roots collide on entry {name}"
                )));
            }
        }
        let rel_bytes = st.write_dir_to_os(REL_ROOT_ID, dir, layer)?;
        let abs_bytes = if abs_entries.is_empty() {
            0
        } else {
            st.write_dir_to_os(ABS_ROOT_ID, dir, layer)?
        };
        Ok(rel_bytes + abs_bytes)
    }

    /// Replays `trace` and `spec`, remapping `source_root` into `dir`, and returns a post-reboot
    /// `RecordingDisk` with clean poison state and `synced == unsynced`.
    pub fn materialize_cut(
        trace: &RecordedTrace,
        source_root: &Path,
        spec: &CutSpec,
        dir: &Path,
    ) -> Result<Arc<RecordingDisk>, RigError> {
        Self::materialize_cut_from(None, trace, source_root, spec, dir)
    }

    pub(crate) fn materialize_cut_from(
        base: Option<&DiskSnapshot>,
        trace: &RecordedTrace,
        source_root: &Path,
        spec: &CutSpec,
        dir: &Path,
    ) -> Result<Arc<RecordingDisk>, RigError> {
        let map = PathMap::new(source_root, dir)?;
        validate_empty_or_missing_dir(&map.dst)?;
        validate_empty_or_missing_dir(&map.dst_new)?;

        let p1 = replay_phase1(base, trace, &map, spec.cut_index)?;
        let phase2_ops = validate_cut_spec(&p1, spec)?;

        let mut post = p1.state;
        // Phase 2: start from Phase 1's synced baseline (keeping dir entries under DirEntriesImmediate).
        if spec.order == DiskOrder::DirEntriesImmediate {
            for dir_state in post.dirs.values_mut() {
                dir_state.synced.clone_from(&dir_state.unsynced);
            }
        } else {
            for dir_state in post.dirs.values_mut() {
                dir_state.revert_to_synced();
            }
        }
        for inode_data in post.inodes.values_mut() {
            inode_data.revert_to_synced();
        }
        // Apply surviving unflushed data ops in issue order (skipping FileRange whose write did not survive).
        for op in phase2_ops {
            match op {
                Phase2Op::Truncate(inode) => {
                    post.inodes
                        .get_mut(&inode)
                        .expect("inode exists")
                        .unsynced
                        .clear();
                }
                Phase2Op::Write {
                    inode,
                    offset,
                    bytes,
                    ranges,
                } => {
                    let data = post.inodes.get_mut(&inode).expect("inode exists");
                    if let Some(sub_ranges) = ranges {
                        let write_end = offset + bytes.len() as u64;
                        for (rs, re) in sub_ranges {
                            let cs = rs.max(offset);
                            let ce = re.min(write_end);
                            if cs < ce {
                                let s = u64_to_usize(cs - offset);
                                let e = u64_to_usize(ce - offset);
                                let _ = data
                                    .apply_write(cs, &bytes[s..e])
                                    .expect("validated in phase 1");
                            }
                        }
                    } else {
                        let _ = data
                            .apply_write(offset, &bytes)
                            .expect("validated in phase 1");
                    }
                }
                Phase2Op::SetLen { inode, len } => {
                    post.inodes
                        .get_mut(&inode)
                        .expect("inode exists")
                        .apply_set_len(len);
                }
            }
        }
        // Post-reboot cut image: promote applied bytes into synced and clear all pre-cut poison (R3-S1).
        for dir_state in post.dirs.values_mut() {
            dir_state.synced.clone_from(&dir_state.unsynced);
            dir_state.clear_poison();
        }
        for inode_data in post.inodes.values_mut() {
            inode_data.synced.clone_from(&inode_data.unsynced);
            inode_data.clear_poison();
        }
        post.ops.clear();
        post.poison_events.clear();
        post.locks.clear();
        post.faulted_at_op_count = None;
        post.rng = SplitMix64::new(spec.seed);
        post.next_inode = p1.max_inode.saturating_add(1).max(1);
        post.next_handle = p1.max_handle.saturating_add(1).max(1);

        write_cut_trees(&post, &map.dst, &map.dst_new)?;
        Ok(Arc::new(Self {
            state: Arc::new(Mutex::new(post)),
        }))
    }

    // Internal invariant: called only by run_power_cuts_from with fresh scratch dirs.
    pub(crate) fn synced_remapped_clone(
        &self,
        source_root: &Path,
        dir: &Path,
    ) -> Arc<RecordingDisk> {
        let map = PathMap::new(source_root, dir).expect("valid reopen2 paths");
        validate_empty_or_missing_dir(&map.dst).expect("empty reopen2 dir");
        validate_empty_or_missing_dir(&map.dst_new).expect("empty reopen2 new dir");
        let st = self.state.lock().expect("recording disk lock");
        let snap = st.snapshot();
        let mut rng = st.rng;
        let seed = rng.next_u64();
        drop(st);
        let remapped = remap_snapshot(&snap, &map, true);
        let out = DiskState::from_snapshot(remapped, seed);
        write_cut_trees(&out, &map.dst, &map.dst_new).expect("write reopen2 trees");
        Arc::new(Self {
            state: Arc::new(Mutex::new(out)),
        })
    }
}

struct RecordingFile {
    state: Arc<Mutex<DiskState>>,
    handle: u64,
    inode: u64,
    path: PathBuf,
    writable: bool,
}

impl RecordingFile {
    fn sync_file(&self, kind: FaultKind, sync_all: bool) -> Result<(), StoreError> {
        let mut st = self.state.lock().expect("recording disk lock");
        if let Some(model) = st.check_fault(kind, &self.path) {
            match model {
                KernelWriteModel::KeepUnwrittenReadable => {
                    st.inodes
                        .get_mut(&self.inode)
                        .expect("inode exists")
                        .poison_dirty();
                    let at = st.ops.len();
                    st.poison_events
                        .push((at, PoisonMark::FileDirty { inode: self.inode }));
                }
                KernelWriteModel::DropUnwritten => {
                    st.inodes
                        .get_mut(&self.inode)
                        .expect("inode exists")
                        .revert_to_synced();
                }
            }
            return Err(fault_err(kind));
        }
        st.inodes
            .get_mut(&self.inode)
            .expect("inode exists")
            .sync_non_poisoned();
        let op = if sync_all {
            DiskOp::SyncAll {
                handle: self.handle,
                inode: self.inode,
                path: self.path.clone(),
            }
        } else {
            DiskOp::SyncData {
                handle: self.handle,
                inode: self.inode,
                path: self.path.clone(),
            }
        };
        st.ops.push(op);
        Ok(())
    }
}

impl Drop for RecordingFile {
    fn drop(&mut self) {
        let mut st = self.state.lock().expect("recording disk lock");
        if st.locks.get(&self.inode) == Some(&self.handle) {
            st.locks.remove(&self.inode);
        }
    }
}

impl DiskFile for RecordingFile {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), StoreError> {
        let mut st = self.state.lock().expect("recording disk lock");
        if st.check_fault(FaultKind::ReadExactAt, &self.path).is_some() {
            return Err(fault_err(FaultKind::ReadExactAt));
        }
        if buf.is_empty() {
            return Ok(());
        }
        let end_u64 = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| StoreError::Io("read offset overflow".to_owned()))?;
        let data = st.inodes.get(&self.inode).expect("inode exists");
        let start = u64_to_usize(offset);
        let end = u64_to_usize(end_u64);
        if end > data.unsynced.len() {
            return Err(StoreError::Io("unexpected end of file".to_owned()));
        }
        buf.copy_from_slice(&data.unsynced[start..end]);
        Ok(())
    }

    fn write_all_at(&self, offset: u64, buf: &[u8]) -> Result<(), StoreError> {
        let mut st = self.state.lock().expect("recording disk lock");
        if !self.writable {
            let _ = st.check_fault(FaultKind::WriteAllAt, &self.path);
            return Err(StoreError::Io("file opened read-only".to_owned()));
        }
        if let Some(model) = st.check_fault(FaultKind::WriteAllAt, &self.path) {
            match model {
                KernelWriteModel::KeepUnwrittenReadable => {
                    if buf.is_empty() {
                        return Err(fault_err(FaultKind::WriteAllAt));
                    }
                    let applied_len = buf.len().min(PARTIAL_FAULT_BYTES);
                    let applied = &buf[..applied_len];
                    let Some(end_u64) = offset.checked_add(applied_len as u64) else {
                        return Err(fault_err(FaultKind::WriteAllAt));
                    };
                    let data = st.inodes.get_mut(&self.inode).expect("inode exists");
                    let prev_unsynced_len = data.unsynced.len() as u64;
                    let synced_len = data.synced.len() as u64;
                    let _ = data
                        .apply_write(offset, applied)
                        .expect("offset checked above");
                    let from_offset = offset.min(prev_unsynced_len);
                    let poisons_len = end_u64 > synced_len;
                    data.poison_range(from_offset, end_u64 - from_offset, poisons_len);
                    st.ops.push(DiskOp::WriteAllAt {
                        handle: self.handle,
                        inode: self.inode,
                        path: self.path.clone(),
                        offset,
                        bytes: applied.to_vec(),
                    });
                    let at = st.ops.len();
                    st.poison_events.push((
                        at,
                        PoisonMark::FileRange {
                            inode: self.inode,
                            from_offset,
                            len: end_u64 - from_offset,
                            poisons_len,
                        },
                    ));
                }
                KernelWriteModel::DropUnwritten => {
                    st.inodes
                        .get_mut(&self.inode)
                        .expect("inode exists")
                        .revert_to_synced();
                }
            }
            return Err(fault_err(FaultKind::WriteAllAt));
        }
        let data = st.inodes.get_mut(&self.inode).expect("inode exists");
        let _ = data.apply_write(offset, buf)?;
        st.ops.push(DiskOp::WriteAllAt {
            handle: self.handle,
            inode: self.inode,
            path: self.path.clone(),
            offset,
            bytes: buf.to_vec(),
        });
        Ok(())
    }

    fn file_len(&self) -> Result<u64, StoreError> {
        let mut st = self.state.lock().expect("recording disk lock");
        if st.check_fault(FaultKind::FileLen, &self.path).is_some() {
            return Err(fault_err(FaultKind::FileLen));
        }
        Ok(st
            .inodes
            .get(&self.inode)
            .map_or(0, |d| d.unsynced.len() as u64))
    }

    fn set_len(&self, len: u64) -> Result<(), StoreError> {
        let mut st = self.state.lock().expect("recording disk lock");
        if !self.writable {
            let _ = st.check_fault(FaultKind::SetLen, &self.path);
            return Err(StoreError::Io("file opened read-only".to_owned()));
        }
        if let Some(model) = st.check_fault(FaultKind::SetLen, &self.path) {
            if model == KernelWriteModel::DropUnwritten {
                st.inodes
                    .get_mut(&self.inode)
                    .expect("inode exists")
                    .revert_to_synced();
            }
            return Err(fault_err(FaultKind::SetLen));
        }
        st.inodes
            .get_mut(&self.inode)
            .expect("inode exists")
            .apply_set_len(len);
        st.ops.push(DiskOp::SetLen {
            handle: self.handle,
            inode: self.inode,
            path: self.path.clone(),
            len,
        });
        Ok(())
    }

    fn sync_all(&self) -> Result<(), StoreError> {
        self.sync_file(FaultKind::SyncAll, true)
    }

    fn sync_data(&self) -> Result<(), StoreError> {
        self.sync_file(FaultKind::SyncData, false)
    }

    fn try_lock_exclusive(&self) -> Result<(), StoreError> {
        let mut st = self.state.lock().expect("recording disk lock");
        if st
            .check_fault(FaultKind::TryLockExclusive, &self.path)
            .is_some()
        {
            return Err(fault_err(FaultKind::TryLockExclusive));
        }
        if let Some(&owner) = st.locks.get(&self.inode)
            && owner != self.handle
        {
            return Err(StoreError::Io("file is already locked".to_owned()));
        }
        st.locks.insert(self.inode, self.handle);
        Ok(())
    }
}

impl Disk for RecordingDisk {
    fn open_file(&self, path: &Path, mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError> {
        let norm = normalize_path(path);
        let mut st = self.state.lock().expect("recording disk lock");
        if let Some(model) = st.check_fault(FaultKind::OpenFile, &norm) {
            if model == KernelWriteModel::DropUnwritten {
                st.revert_dir_of(&norm);
            }
            return Err(fault_err(FaultKind::OpenFile));
        }
        let (parent_id, name, existing) = st
            .resolve_entry(&norm, Layer::Unsynced)
            .ok_or_else(|| StoreError::Io(format!("parent not found: {}", norm.display())))?;
        let inode = match (mode, existing) {
            (
                OpenMode::Read | OpenMode::ReadWrite | OpenMode::OpenOrCreate,
                Some(DirEntry::File(id)),
            ) => id,
            (OpenMode::Read | OpenMode::ReadWrite, None) => {
                return Err(StoreError::Io(format!(
                    "file not found: {}",
                    norm.display()
                )));
            }
            (OpenMode::CreateNew, Some(_)) => {
                return Err(StoreError::Io(format!(
                    "file already exists: {}",
                    norm.display()
                )));
            }
            (OpenMode::CreateTruncate, Some(DirEntry::File(id))) => {
                st.inodes
                    .get_mut(&id)
                    .expect("inode exists")
                    .unsynced
                    .clear();
                id
            }
            (OpenMode::OpenOrCreate | OpenMode::CreateNew | OpenMode::CreateTruncate, None) => {
                let id = st.alloc_inode();
                st.dirs
                    .get_mut(&parent_id)
                    .expect("parent dir")
                    .unsynced
                    .insert(name, DirEntry::File(id));
                id
            }
            (_, Some(DirEntry::Dir(_))) => {
                return Err(StoreError::Io(format!(
                    "path is a directory: {}",
                    norm.display()
                )));
            }
        };
        let handle = st.alloc_handle();
        st.ops.push(DiskOp::OpenFile {
            path: norm.clone(),
            mode,
            handle,
            inode,
        });
        Ok(Arc::new(RecordingFile {
            state: Arc::clone(&self.state),
            handle,
            inode,
            path: norm,
            writable: mode != OpenMode::Read,
        }))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut st = self.state.lock().expect("recording disk lock");
        if let Some(model) = st.check_fault(FaultKind::CreateDirAll, &norm) {
            if model == KernelWriteModel::DropUnwritten {
                st.revert_dir_of(&norm);
            }
            return Err(fault_err(FaultKind::CreateDirAll));
        }
        let _ = st.ensure_dir_chain(&norm, false)?;
        st.ops.push(DiskOp::CreateDirAll { path: norm });
        Ok(())
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<String>, StoreError> {
        let norm = normalize_path(path);
        let mut st = self.state.lock().expect("recording disk lock");
        if st.check_fault(FaultKind::ReadDir, &norm).is_some() {
            return Err(fault_err(FaultKind::ReadDir));
        }
        let dir_id = st
            .resolve_dir(&norm, Layer::Unsynced)
            .ok_or_else(|| StoreError::Io(format!("directory not found: {}", norm.display())))?;
        Ok(st.dirs[&dir_id].unsynced.keys().cloned().collect())
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        let from_norm = normalize_path(from);
        let to_norm = normalize_path(to);
        let mut st = self.state.lock().expect("recording disk lock");
        if let Some(model) = st.check_fault(FaultKind::Rename, &from_norm) {
            if model == KernelWriteModel::DropUnwritten {
                st.revert_dir_of(&from_norm);
                st.revert_dir_of(&to_norm);
            }
            return Err(fault_err(FaultKind::Rename));
        }
        let _ = apply_rename_unsynced(&mut st, &from_norm, &to_norm)?;
        st.ops.push(DiskOp::Rename {
            from: from_norm,
            to: to_norm,
        });
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut st = self.state.lock().expect("recording disk lock");
        if let Some(model) = st.check_fault(FaultKind::RemoveFile, &norm) {
            if model == KernelWriteModel::DropUnwritten {
                st.revert_dir_of(&norm);
            }
            return Err(fault_err(FaultKind::RemoveFile));
        }
        let (parent_id, name, entry) = st
            .resolve_entry(&norm, Layer::Unsynced)
            .ok_or_else(|| StoreError::Io(format!("file not found: {}", norm.display())))?;
        if !matches!(entry, Some(DirEntry::File(_))) {
            return Err(StoreError::Io(format!("not a file: {}", norm.display())));
        }
        st.dirs
            .get_mut(&parent_id)
            .expect("parent dir")
            .unsynced
            .remove(&name);
        st.ops.push(DiskOp::RemoveFile { path: norm });
        Ok(())
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut st = self.state.lock().expect("recording disk lock");
        if let Some(model) = st.check_fault(FaultKind::RemoveDirAll, &norm) {
            if model == KernelWriteModel::DropUnwritten {
                st.revert_dir_of(&norm);
            }
            return Err(fault_err(FaultKind::RemoveDirAll));
        }
        let (parent_id, name, entry) = st
            .resolve_entry(&norm, Layer::Unsynced)
            .ok_or_else(|| StoreError::Io(format!("directory not found: {}", norm.display())))?;
        if !matches!(entry, Some(DirEntry::Dir(_))) {
            return Err(StoreError::Io(format!(
                "not a directory: {}",
                norm.display()
            )));
        }
        st.dirs
            .get_mut(&parent_id)
            .expect("parent dir")
            .unsynced
            .remove(&name);
        st.ops.push(DiskOp::RemoveDirAll { path: norm });
        Ok(())
    }

    fn exists(&self, path: &Path) -> Result<bool, StoreError> {
        let norm = normalize_path(path);
        let mut st = self.state.lock().expect("recording disk lock");
        if st.check_fault(FaultKind::Exists, &norm).is_some() {
            return Err(fault_err(FaultKind::Exists));
        }
        Ok(st.path_exists(&norm, Layer::Unsynced))
    }

    fn sync_dir(&self, path: &Path) -> Result<(), StoreError> {
        let norm = normalize_path(path);
        let mut st = self.state.lock().expect("recording disk lock");
        if let Some(model) = st.check_fault(FaultKind::SyncDir, &norm) {
            match model {
                KernelWriteModel::KeepUnwrittenReadable => {
                    if let Some(dir_id) = st.resolve_dir(&norm, Layer::Unsynced)
                        && let Some(dir) = st.dirs.get_mut(&dir_id)
                    {
                        dir.poison_dirty();
                    }
                    let at = st.ops.len();
                    st.poison_events
                        .push((at, PoisonMark::DirDirty { path: norm }));
                }
                KernelWriteModel::DropUnwritten => {
                    if let Some(dir_id) = st.resolve_dir(&norm, Layer::Unsynced)
                        && let Some(dir) = st.dirs.get_mut(&dir_id)
                    {
                        dir.revert_to_synced();
                    }
                }
            }
            return Err(fault_err(FaultKind::SyncDir));
        }
        let dir_id = st
            .resolve_dir(&norm, Layer::Unsynced)
            .ok_or_else(|| StoreError::Io(format!("directory not found: {}", norm.display())))?;
        let _ = st
            .dirs
            .get_mut(&dir_id)
            .expect("dir exists")
            .sync_non_poisoned();
        st.ops.push(DiskOp::SyncDir { path: norm });
        Ok(())
    }

    fn random_seed(&self) -> Result<u64, StoreError> {
        let mut st = self.state.lock().expect("recording disk lock");
        if st
            .check_fault(FaultKind::RandomSeed, Path::new(""))
            .is_some()
        {
            return Err(fault_err(FaultKind::RandomSeed));
        }
        let value = st.rng.next_u64();
        st.ops.push(DiskOp::RandomSeed { value });
        Ok(value)
    }
}
