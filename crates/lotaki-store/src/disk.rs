//! Pluggable filesystem trait, Unix `OsDisk`, and `LaneOptions`.

use crate::StoreError;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_BYTES: u64 = 64 * 1024 * 1024;
const DEFAULT_GROUP_BYTES: usize = 64 * 1024 * 1024;

/// How `Disk::open_file` opens a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    /// Open an existing file for reading only.
    Read,
    /// Open an existing file for reading and writing.
    ReadWrite,
    /// Open a file for reading and writing, creating it without truncating if missing.
    OpenOrCreate,
    /// Create a new file for reading and writing; fail if it already exists.
    CreateNew,
    /// Create or truncate a file for reading and writing.
    CreateTruncate,
}

/// Minimal file interface used by `Lane` so tests can inject errors and power cuts.
/// An open handle must remain readable after `Disk::remove_file` unlinks its path (promise 19).
pub trait DiskFile: Send + Sync {
    /// Reads all bytes starting at `offset` until `buf` is filled.
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), StoreError>;
    /// Writes all bytes of `buf` starting at `offset`.
    fn write_all_at(&self, offset: u64, buf: &[u8]) -> Result<(), StoreError>;
    /// Returns the file's current length in bytes.
    fn file_len(&self) -> Result<u64, StoreError>;
    /// Truncates or extends the file to `len` bytes.
    fn set_len(&self, len: u64) -> Result<(), StoreError>;
    /// Flushes data and metadata to durable storage.
    fn sync_all(&self) -> Result<(), StoreError>;
    /// Flushes file data to durable storage.
    fn sync_data(&self) -> Result<(), StoreError>;
    /// Takes an exclusive non-blocking lock on the file.
    fn try_lock_exclusive(&self) -> Result<(), StoreError>;
}

/// Minimal filesystem interface used by `Lane`.
pub trait Disk: Send + Sync {
    /// Opens or creates a file at `path`.
    fn open_file(&self, path: &Path, mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError>;
    /// Creates `path` and any missing parent directories.
    fn create_dir_all(&self, path: &Path) -> Result<(), StoreError>;
    /// Lists entry names directly inside `path`. Non-UTF-8 Unix names are converted lossily.
    fn read_dir(&self, path: &Path) -> Result<Vec<String>, StoreError>;
    /// Atomically renames `from` to `to`.
    fn rename(&self, from: &Path, to: &Path) -> Result<(), StoreError>;
    /// Removes a file. Already-open `DiskFile` handles stay readable until dropped.
    fn remove_file(&self, path: &Path) -> Result<(), StoreError>;
    /// Removes a directory and all of its contents.
    fn remove_dir_all(&self, path: &Path) -> Result<(), StoreError>;
    /// Returns whether `path` exists.
    fn exists(&self, path: &Path) -> Result<bool, StoreError>;
    /// Flushes a directory entry update to durable storage.
    fn sync_dir(&self, path: &Path) -> Result<(), StoreError>;
    /// Returns 8 unpredictable random bytes for a new log file's seed.
    fn random_seed(&self) -> Result<u64, StoreError>;
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "passed directly to Result::map_err"
)]
fn io_err<E: std::fmt::Display>(err: E) -> StoreError {
    StoreError::Io(err.to_string())
}

struct OsDiskFile(File);

impl DiskFile for OsDiskFile {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), StoreError> {
        FileExt::read_exact_at(&self.0, buf, offset).map_err(io_err)
    }

    fn write_all_at(&self, offset: u64, buf: &[u8]) -> Result<(), StoreError> {
        FileExt::write_all_at(&self.0, buf, offset).map_err(io_err)
    }

    fn file_len(&self) -> Result<u64, StoreError> {
        self.0.metadata().map(|m| m.len()).map_err(io_err)
    }

    fn set_len(&self, len: u64) -> Result<(), StoreError> {
        self.0.set_len(len).map_err(io_err)
    }

    fn sync_all(&self) -> Result<(), StoreError> {
        self.0.sync_all().map_err(io_err)
    }

    fn sync_data(&self) -> Result<(), StoreError> {
        self.0.sync_data().map_err(io_err)
    }

    fn try_lock_exclusive(&self) -> Result<(), StoreError> {
        self.0.try_lock().map_err(io_err)
    }
}

/// Real Unix filesystem implementation of `Disk` (macOS and Linux).
#[derive(Clone, Debug, Default)]
pub struct OsDisk {
    entropy: Option<PathBuf>,
}

impl OsDisk {
    /// Creates an `OsDisk` reading random seeds from `/dev/urandom`.
    #[must_use]
    pub fn new() -> Self {
        Self { entropy: None }
    }

    /// Creates an `OsDisk` reading random seeds from `path` (for error-path tests).
    #[must_use]
    pub fn with_entropy_path(path: impl Into<PathBuf>) -> Self {
        Self {
            entropy: Some(path.into()),
        }
    }
}

impl Disk for OsDisk {
    fn open_file(&self, path: &Path, mode: OpenMode) -> Result<Arc<dyn DiskFile>, StoreError> {
        let mut opts = OpenOptions::new();
        opts.read(true);
        match mode {
            OpenMode::Read => {}
            OpenMode::ReadWrite => {
                opts.write(true);
            }
            OpenMode::OpenOrCreate => {
                opts.write(true).create(true);
            }
            OpenMode::CreateNew => {
                opts.write(true).create_new(true);
            }
            OpenMode::CreateTruncate => {
                opts.write(true).create(true).truncate(true);
            }
        }
        let file = opts.open(path).map_err(io_err)?;
        Ok(Arc::new(OsDiskFile(file)))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        fs::create_dir_all(path).map_err(io_err)
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<String>, StoreError> {
        fs::read_dir(path)
            .map_err(io_err)?
            .map(|e| {
                e.map(|x| x.file_name().to_string_lossy().into_owned())
                    .map_err(io_err)
            })
            .collect()
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        fs::rename(from, to).map_err(io_err)
    }

    fn remove_file(&self, path: &Path) -> Result<(), StoreError> {
        fs::remove_file(path).map_err(io_err)
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), StoreError> {
        fs::remove_dir_all(path).map_err(io_err)
    }

    fn exists(&self, path: &Path) -> Result<bool, StoreError> {
        fs::exists(path).map_err(io_err)
    }

    fn sync_dir(&self, path: &Path) -> Result<(), StoreError> {
        let dir = if path.as_os_str().is_empty() {
            Path::new(".")
        } else {
            path
        };
        File::open(dir).and_then(|f| f.sync_all()).map_err(io_err)
    }

    fn random_seed(&self) -> Result<u64, StoreError> {
        let path = self.entropy.as_deref().unwrap_or(Path::new("/dev/urandom"));
        let mut buf = [0u8; 8];
        File::open(path)
            .and_then(|mut f| f.read_exact(&mut buf))
            .map_err(io_err)?;
        Ok(u64::from_le_bytes(buf))
    }
}

/// Configuration for creating or opening a `Lane`.
#[derive(Clone, Copy, Debug)]
pub struct LaneOptions {
    /// Identifier of the database this lane belongs to.
    pub db_id: [u8; 16],
    /// Lane number within the database.
    pub lane_id: u32,
    /// Soft roll size for a log file (default: 64 MiB; minimum valid: 4,096 bytes).
    pub max_segment_bytes: u64,
    /// Hard maximum encoded size of one group's frame(s), excluding alignment `Filling`
    /// (default: 64 MiB; minimum valid: 57 bytes).
    pub max_group_bytes: usize,
    /// Interval at which the background thread flushes `reached` (default: 1 s; must be non-zero).
    pub reach_interval: Duration,
    /// Size of the `spare` reservation file (default: 64 MiB; `0` omits it in tiny tests).
    pub spare_bytes: u64,
}

impl LaneOptions {
    /// Validates `max_segment_bytes >= 4_096`, `max_group_bytes >= 57` and `reach_interval > 0`.
    /// Returns `StoreError::Io("invalid lane options".to_owned())` on failure.
    pub fn validate(&self) -> Result<(), StoreError> {
        if self.max_segment_bytes < 4_096
            || self.max_group_bytes < 57
            || self.reach_interval.is_zero()
        {
            return Err(StoreError::Io("invalid lane options".to_owned()));
        }
        Ok(())
    }
}

impl Default for LaneOptions {
    fn default() -> Self {
        Self {
            db_id: [0; 16],
            lane_id: 0,
            max_segment_bytes: DEFAULT_BYTES,
            max_group_bytes: DEFAULT_GROUP_BYTES,
            reach_interval: Duration::from_secs(1),
            spare_bytes: DEFAULT_BYTES,
        }
    }
}
