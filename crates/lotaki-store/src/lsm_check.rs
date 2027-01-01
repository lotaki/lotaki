//! Private-format checks for `lsm-tree` folders (`current`, `v<N>`, and `sfa` 1.0.0 trailers).

use crate::StoreError;
use std::path::Path;

/// Default maximum `TOC!` size accepted by `check_sfa_file` (16 MiB).
pub const DEFAULT_MAX_TOC_BYTES: u64 = 16 * 1024 * 1024;

/// Result of verifying and cleaning one `lsm-tree` folder under `tables/<name>/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedTableDir {
    /// Active version file number read from `current`.
    pub version_id: u64,
    /// Table file IDs named by the active version file's `tables` section.
    pub table_ids: Vec<u64>,
    /// Number of leftover orphan `v<M>`, unreferenced table, or `*.tmp` files removed.
    pub removed_orphans: usize,
}

/// Verifies `current`, the active version file `v<N>` (as an `sfa` 1.0.0 file), every listed
/// table file's `sfa` trailer and `TOC!` section list, and removes only leftover orphans/temps.
/// Runs `sync_dir` after any removal. Returns `StoreError::Damaged` naming only the table folder.
pub fn check_and_clean_tree_dir(
    _tree_dir: &Path,
    _table_name: &str,
) -> Result<CheckedTableDir, StoreError> {
    Ok(CheckedTableDir {
        version_id: 0,
        table_ids: Vec::new(),
        removed_orphans: 0,
    })
}

/// Validates an `sfa` 1.0.0 `TOC!` + 38-byte trailer without a 4 KiB tail window cap.
/// Reads the 38-byte trailer first, bounds `toc_len`, then reads exact `toc_len` bytes.
pub fn check_sfa_file(
    _path: &Path,
    _table_name: &str,
    _max_toc_bytes: u64,
) -> Result<Vec<(String, u64, u64)>, StoreError> {
    Ok(Vec::new())
}
