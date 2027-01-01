//! Recording in-memory disk, fault injection, poison tracking, and cut replay.

use super::RigError;
use lotaki_store::{Disk, DiskFile, OpenMode, StoreError};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
        f.write_str("stub")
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

/// In-memory `Disk` that records operations and supports fault injection and cut replay.
pub struct RecordingDisk {
    _seed: u64,
}

impl fmt::Debug for RecordingDisk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("stub")
    }
}

impl RecordingDisk {
    /// Creates an empty recording disk seeded with `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self { _seed: seed }
    }

    /// Returns a snapshot of every recorded operation in issue order.
    #[must_use]
    pub fn ops(&self) -> Vec<DiskOp> {
        panic!("not implemented")
    }

    /// Returns a snapshot of recorded operations and poison events.
    #[must_use]
    pub fn trace(&self) -> RecordedTrace {
        panic!("not implemented")
    }

    /// Returns an isolated deep clone with file locks cleared and no fault armed.
    #[must_use]
    pub fn fresh_clone(&self) -> Arc<RecordingDisk> {
        panic!("not implemented")
    }

    /// Returns an isolated deep clone that fails the 0-indexed `nth` call matching `kind` once.
    #[must_use]
    pub fn with_fault(
        &self,
        _kind: FaultKind,
        _nth: usize,
        _model: KernelWriteModel,
    ) -> Arc<RecordingDisk> {
        panic!("not implemented")
    }

    /// Returns `Some((kind, nth))` once the armed fault has fired, or `None` otherwise.
    #[must_use]
    pub fn fault_fired(&self) -> Option<(FaultKind, usize)> {
        panic!("not implemented")
    }

    /// Returns `(path, synced_len)` relative to normalized `root` for files extending past sync.
    pub fn unflushed_ranges(&self, _root: &Path) -> Result<Vec<UnflushedRange>, RigError> {
        panic!("not implemented")
    }

    /// Writes `state` into missing or empty `dir`, returning total file bytes written.
    pub fn materialize_to(&self, _dir: &Path, _state: MaterializeState) -> Result<u64, RigError> {
        panic!("not implemented")
    }

    /// Replays `trace` and `spec`, remapping `source_root` into `dir`, and returns a post-reboot
    /// `RecordingDisk` with clean poison state and `synced == unsynced`.
    pub fn materialize_cut(
        _trace: &RecordedTrace,
        _source_root: &Path,
        _spec: &CutSpec,
        _dir: &Path,
    ) -> Result<Arc<RecordingDisk>, RigError> {
        panic!("not implemented")
    }

    #[allow(
        dead_code,
        clippy::unused_self,
        reason = "stub implemented for run_power_cuts Reopen #2"
    )]
    pub(crate) fn synced_remapped_clone(
        &self,
        _source_root: &Path,
        _dir: &Path,
    ) -> Result<Arc<RecordingDisk>, RigError> {
        Err(RigError::InvalidConfig("stub".to_owned()))
    }
}

impl Disk for RecordingDisk {
    fn open_file(&self, _path: &Path, _mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError> {
        panic!("not implemented")
    }

    fn create_dir_all(&self, _path: &Path) -> Result<(), StoreError> {
        panic!("not implemented")
    }

    fn read_dir(&self, _path: &Path) -> Result<Vec<String>, StoreError> {
        panic!("not implemented")
    }

    fn rename(&self, _from: &Path, _to: &Path) -> Result<(), StoreError> {
        panic!("not implemented")
    }

    fn remove_file(&self, _path: &Path) -> Result<(), StoreError> {
        panic!("not implemented")
    }

    fn remove_dir_all(&self, _path: &Path) -> Result<(), StoreError> {
        panic!("not implemented")
    }

    fn exists(&self, _path: &Path) -> Result<bool, StoreError> {
        panic!("not implemented")
    }

    fn sync_dir(&self, _path: &Path) -> Result<(), StoreError> {
        panic!("not implemented")
    }

    fn random_seed(&self) -> Result<u64, StoreError> {
        panic!("not implemented")
    }
}
