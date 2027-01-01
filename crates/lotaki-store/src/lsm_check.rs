//! Private-format checks for `lsm-tree` folders (`current`, `v<N>`, and `sfa` 1.0.0 trailers).

use crate::{Disk, OsDisk, StoreError, xxh3};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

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

fn damaged(table_name: &str, why: &str) -> StoreError {
    StoreError::Damaged(format!("{table_name}: {why}"))
}

fn ensure(ok: bool, table_name: &str, why: &str) -> Result<(), StoreError> {
    ok.then_some(()).ok_or_else(|| damaged(table_name, why))
}

fn require_file(path: &Path, table_name: &str) -> Result<u64, StoreError> {
    let meta = fs::symlink_metadata(path).map_err(|_| damaged(table_name, "missing file"))?;
    ensure(meta.is_file(), table_name, "expected regular file")?;
    Ok(meta.len())
}

fn require_dir(path: &Path, table_name: &str) -> Result<(), StoreError> {
    let meta = fs::symlink_metadata(path).map_err(|_| damaged(table_name, "missing folder"))?;
    ensure(meta.is_dir(), table_name, "expected folder")
}

fn parse_canonical_u64(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    s.parse::<u64>().ok()
}

fn parse_trailer(trailer: &[u8; 38]) -> ([u8; 6], u128, u64, u64) {
    let &[
        m0,
        m1,
        m2,
        m3,
        m4,
        m5,
        h0,
        h1,
        h2,
        h3,
        h4,
        h5,
        h6,
        h7,
        h8,
        h9,
        h10,
        h11,
        h12,
        h13,
        h14,
        h15,
        o0,
        o1,
        o2,
        o3,
        o4,
        o5,
        o6,
        o7,
        l0,
        l1,
        l2,
        l3,
        l4,
        l5,
        l6,
        l7,
    ] = trailer;
    (
        [m0, m1, m2, m3, m4, m5],
        u128::from_le_bytes([
            h0, h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11, h12, h13, h14, h15,
        ]),
        u64::from_le_bytes([o0, o1, o2, o3, o4, o5, o6, o7]),
        u64::from_le_bytes([l0, l1, l2, l3, l4, l5, l6, l7]),
    )
}

fn parse_toc_header(hdr: &[u8; 18]) -> (u64, u64, u16) {
    let &[
        s0,
        s1,
        s2,
        s3,
        s4,
        s5,
        s6,
        s7,
        l0,
        l1,
        l2,
        l3,
        l4,
        l5,
        l6,
        l7,
        n0,
        n1,
    ] = hdr;
    (
        u64::from_le_bytes([s0, s1, s2, s3, s4, s5, s6, s7]),
        u64::from_le_bytes([l0, l1, l2, l3, l4, l5, l6, l7]),
        u16::from_le_bytes([n0, n1]),
    )
}

fn parse_current(bytes: &[u8], table_name: &str) -> Result<(u64, u128), StoreError> {
    let Some((&raw, &[])) = bytes.split_first_chunk::<25>() else {
        return Err(damaged(table_name, "bad current size"));
    };
    let [
        v0,
        v1,
        v2,
        v3,
        v4,
        v5,
        v6,
        v7,
        h0,
        h1,
        h2,
        h3,
        h4,
        h5,
        h6,
        h7,
        h8,
        h9,
        h10,
        h11,
        h12,
        h13,
        h14,
        h15,
        tail,
    ] = raw;
    ensure(tail == 0, table_name, "bad current tag")?;
    Ok((
        u64::from_le_bytes([v0, v1, v2, v3, v4, v5, v6, v7]),
        u128::from_le_bytes([
            h0, h1, h2, h3, h4, h5, h6, h7, h8, h9, h10, h11, h12, h13, h14, h15,
        ]),
    ))
}

fn parse_tables_section(bytes: &[u8], table_name: &str) -> Result<Vec<u64>, StoreError> {
    let Some((&levels, mut rest)) = bytes.split_first() else {
        return Err(damaged(table_name, "truncated tables section"));
    };
    let mut ids = Vec::new();
    for _ in 0..levels {
        let Some((&runs, after_runs)) = rest.split_first() else {
            return Err(damaged(table_name, "truncated runs"));
        };
        rest = after_runs;
        for _ in 0..runs {
            let Some((&count_bytes, after_count)) = rest.split_first_chunk::<4>() else {
                return Err(damaged(table_name, "truncated table count"));
            };
            rest = after_count;
            let count = u32::from_le_bytes(count_bytes);
            let need = u64::from(count).checked_mul(33);
            ensure(
                need.is_some_and(|n| n <= rest.len() as u64),
                table_name,
                "table count too large",
            )?;
            let cap =
                usize::try_from(count).map_err(|_| damaged(table_name, "table count too large"))?;
            ids.reserve(cap);
            for _ in 0..count {
                let Some((&entry, after_entry)) = rest.split_first_chunk::<33>() else {
                    return Err(damaged(table_name, "truncated table entry"));
                };
                rest = after_entry;
                let [e0, e1, e2, e3, e4, e5, e6, e7, ..] = entry;
                ids.push(u64::from_le_bytes([e0, e1, e2, e3, e4, e5, e6, e7]));
            }
        }
    }
    ensure(rest.is_empty(), table_name, "trailing tables bytes")?;
    Ok(ids)
}

fn is_temp_file(name: &str) -> bool {
    #[allow(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "temp files use exact lowercase .tmp suffix"
    )]
    name.ends_with(".tmp")
}

fn scan_dir(
    dir: &Path,
    table_name: &str,
    mut classify: impl FnMut(&str, &fs::Metadata, PathBuf) -> Result<(), StoreError>,
) -> Result<(), StoreError> {
    for entry in fs::read_dir(dir).map_err(|_| damaged(table_name, "unreadable folder"))? {
        let entry = entry.map_err(|_| damaged(table_name, "unreadable entry"))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| damaged(table_name, "non-utf8 entry"))?;
        let path = entry.path();
        let meta =
            fs::symlink_metadata(&path).map_err(|_| damaged(table_name, "unreadable stat"))?;
        classify(&name, &meta, path)?;
    }
    Ok(())
}

/// Verifies `current`, the active version file `v<N>` (as an `sfa` 1.0.0 file), every listed
/// table file's `sfa` trailer and `TOC!` section list, and removes only leftover orphans/temps.
/// Runs `sync_dir` after any removal. Returns `StoreError::Damaged` naming only the table folder.
pub fn check_and_clean_tree_dir(
    tree_dir: &Path,
    table_name: &str,
) -> Result<CheckedTableDir, StoreError> {
    require_dir(tree_dir, table_name)?;
    let current_path = tree_dir.join("current");
    let cur_len = require_file(&current_path, table_name)?;
    ensure(cur_len == 25, table_name, "bad current size")?;
    let cur_bytes =
        fs::read(&current_path).map_err(|_| damaged(table_name, "unreadable current"))?;
    let (version_id, expected_hash) = parse_current(&cur_bytes, table_name)?;

    let version_path = tree_dir.join(format!("v{version_id}"));
    let sections = check_sfa_file(&version_path, table_name, DEFAULT_MAX_TOC_BYTES)?;
    let Some(&(_, tables_start, tables_len)) = sections.iter().find(|(n, _, _)| n == "tables")
    else {
        return Err(damaged(table_name, "missing tables section"));
    };
    let version_bytes =
        fs::read(&version_path).map_err(|_| damaged(table_name, "unreadable version"))?;
    ensure(
        xxh3::hash128(&version_bytes) == expected_hash,
        table_name,
        "version checksum mismatch",
    )?;
    let t_start =
        usize::try_from(tables_start).map_err(|_| damaged(table_name, "bad tables offset"))?;
    let t_end = tables_start
        .checked_add(tables_len)
        .and_then(|end| usize::try_from(end).ok())
        .ok_or_else(|| damaged(table_name, "bad tables range"))?;
    let tables_bytes = version_bytes
        .get(t_start..t_end)
        .ok_or_else(|| damaged(table_name, "tables out of bounds"))?;
    let table_ids = parse_tables_section(tables_bytes, table_name)?;

    let tables_dir = tree_dir.join("tables");
    require_dir(&tables_dir, table_name)?;

    let mut to_remove = Vec::new();
    scan_dir(tree_dir, table_name, |name, meta, path| {
        if name == "tables" {
            ensure(meta.is_dir(), table_name, "tables is not a folder")
        } else if name == "current" {
            ensure(meta.is_file(), table_name, "current is not a file")
        } else if let Some(m) = name.strip_prefix('v').and_then(parse_canonical_u64) {
            ensure(meta.is_file(), table_name, "version is not a file")?;
            if m != version_id {
                to_remove.push(path);
            }
            Ok(())
        } else if is_temp_file(name) {
            ensure(meta.is_file(), table_name, "temp is not a file")?;
            to_remove.push(path);
            Ok(())
        } else {
            Err(damaged(table_name, "unexpected entry"))
        }
    })?;

    let referenced: BTreeSet<u64> = table_ids.iter().copied().collect();
    scan_dir(&tables_dir, table_name, |name, meta, path| {
        if let Some(id) = parse_canonical_u64(name) {
            ensure(meta.is_file(), table_name, "table is not a file")?;
            if !referenced.contains(&id) {
                to_remove.push(path);
            }
            Ok(())
        } else if is_temp_file(name) {
            ensure(meta.is_file(), table_name, "table temp is not a file")?;
            to_remove.push(path);
            Ok(())
        } else {
            Err(damaged(table_name, "unexpected table entry"))
        }
    })?;

    for &id in &referenced {
        let path = tables_dir.join(id.to_string());
        check_sfa_file(&path, table_name, DEFAULT_MAX_TOC_BYTES)?;
    }

    let removed_orphans = to_remove.len();
    for path in &to_remove {
        fs::remove_file(path).map_err(|_| damaged(table_name, "cannot remove orphan"))?;
    }
    if removed_orphans > 0 {
        let disk = OsDisk::new();
        disk.sync_dir(tree_dir)?;
        disk.sync_dir(&tables_dir)?;
    }

    Ok(CheckedTableDir {
        version_id,
        table_ids,
        removed_orphans,
    })
}

/// Validates an `sfa` 1.0.0 `TOC!` + 38-byte trailer without a 4 KiB tail window cap.
/// Reads the 38-byte trailer first, bounds `toc_len`, then reads exact `toc_len` bytes.
pub fn check_sfa_file(
    path: &Path,
    table_name: &str,
    max_toc_bytes: u64,
) -> Result<Vec<(String, u64, u64)>, StoreError> {
    let file_len = require_file(path, table_name)?;
    ensure(file_len >= 38, table_name, "truncated sfa file")?;
    let file = File::open(path).map_err(|_| damaged(table_name, "cannot open file"))?;
    let mut trailer = [0u8; 38];
    file.read_exact_at(&mut trailer, file_len.wrapping_sub(38))
        .map_err(|_| damaged(table_name, "cannot read trailer"))?;
    let (magic, expected_hash, toc_offset, toc_len) = parse_trailer(&trailer);
    ensure(magic == *b"SFA!\x01\x00", table_name, "bad sfa header")?;
    ensure(
        toc_len >= 8 && toc_len <= max_toc_bytes,
        table_name,
        "bad toc size",
    )?;
    ensure(
        toc_offset
            .checked_add(toc_len)
            .and_then(|n| n.checked_add(38))
            == Some(file_len),
        table_name,
        "bad toc range",
    )?;
    let toc_size = usize::try_from(toc_len).map_err(|_| damaged(table_name, "toc too large"))?;
    let mut toc = vec![0u8; toc_size];
    file.read_exact_at(&mut toc, toc_offset)
        .map_err(|_| damaged(table_name, "cannot read toc"))?;
    ensure(
        xxh3::hash128(&toc) == expected_hash,
        table_name,
        "bad toc checksum",
    )?;

    let Some((&toc_magic, rest)) = toc.split_first_chunk::<4>() else {
        return Err(damaged(table_name, "truncated toc"));
    };
    ensure(toc_magic == *b"TOC!", table_name, "bad toc magic")?;
    let Some((&count_bytes, mut rest)) = rest.split_first_chunk::<4>() else {
        return Err(damaged(table_name, "truncated toc"));
    };
    let count = u32::from_le_bytes(count_bytes);
    let need = u64::from(count).checked_mul(18);
    ensure(
        need.is_some_and(|n| n <= rest.len() as u64),
        table_name,
        "toc entry count too large",
    )?;
    let cap =
        usize::try_from(count).map_err(|_| damaged(table_name, "toc entry count too large"))?;
    let mut entries = Vec::with_capacity(cap);
    let mut seen = BTreeSet::new();
    for _ in 0..count {
        let Some((&hdr, after_hdr)) = rest.split_first_chunk::<18>() else {
            return Err(damaged(table_name, "truncated toc entry"));
        };
        let (start, len, name_len) = parse_toc_header(&hdr);
        let Some((name_bytes, after_name)) = after_hdr.split_at_checked(usize::from(name_len))
        else {
            return Err(damaged(table_name, "truncated section name"));
        };
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| damaged(table_name, "invalid section name"))?
            .to_owned();
        ensure(
            start.checked_add(len).is_some_and(|end| end <= toc_offset),
            table_name,
            "section out of bounds",
        )?;
        ensure(
            seen.insert(name.clone()),
            table_name,
            "duplicate section name",
        )?;
        entries.push((name, start, len));
        rest = after_name;
    }
    ensure(rest.is_empty(), table_name, "trailing toc bytes")?;
    Ok(entries)
}
