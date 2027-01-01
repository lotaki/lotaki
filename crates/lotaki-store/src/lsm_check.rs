//! Private-format checks for `lsm-tree` folders (`current`, `v<N>`, and `sfa` 1.0.0 trailers).

use crate::{Disk, OsDisk, StoreError, xxh3};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};

/// Default maximum `TOC!` size accepted by `check_sfa_file` (16 MiB).
pub const DEFAULT_MAX_TOC_BYTES: u64 = 16 * 1024 * 1024;

const MAX_VERSION_FILE_BYTES: u64 = 64 * 1024 * 1024;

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

fn ok_or_damaged<T, E>(res: Result<T, E>, table_name: &str, why: &str) -> Result<T, StoreError> {
    res.map_err(|_| damaged(table_name, why))
}

fn open_verified_file(path: &Path, table_name: &str) -> Result<(File, u64), StoreError> {
    let lmeta = ok_or_damaged(fs::symlink_metadata(path), table_name, "missing file")?;
    let verified = if lmeta.is_file() {
        File::open(path)
            .and_then(|f| f.metadata().map(|m| (f, m)))
            .ok()
            .filter(|(_, m)| {
                m.is_file()
                    && m.dev() == lmeta.dev()
                    && m.ino() == lmeta.ino()
                    && m.len() == lmeta.len()
            })
    } else {
        None
    };
    let Some((file, fmeta)) = verified else {
        return Err(damaged(table_name, "cannot open regular file"));
    };
    Ok((file, fmeta.len()))
}

fn require_dir(path: &Path, table_name: &str) -> Result<(), StoreError> {
    let meta = ok_or_damaged(fs::symlink_metadata(path), table_name, "missing folder")?;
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

fn parse_current(bytes: &[u8; 25], table_name: &str) -> Result<(u64, u128), StoreError> {
    let &[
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
    ] = bytes;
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
    ensure(levels > 0, table_name, "zero levels")?;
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
            ensure(count > 0, table_name, "empty run")?;
            ensure(
                u64::from(count).saturating_mul(33) <= rest.len() as u64,
                table_name,
                "table count too large",
            )?;
            let cap = usize::try_from(count).unwrap_or(usize::MAX);
            let byte_len = cap.wrapping_mul(33);
            let (chunk, tail) = rest.split_at_checked(byte_len).unwrap_or((&[], &[]));
            ids.reserve(cap);
            for entry in chunk.as_chunks::<33>().0 {
                let &[e0, e1, e2, e3, e4, e5, e6, e7, ctype, ..] = entry;
                ensure(ctype == 0, table_name, "bad table checksum type")?;
                ids.push(u64::from_le_bytes([e0, e1, e2, e3, e4, e5, e6, e7]));
            }
            rest = tail;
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
    let has_tmp_suffix = name.len() > 4 && name.ends_with(".tmp");
    has_tmp_suffix
        || name
            .strip_prefix(".tmp")
            .is_some_and(|r| r.len() == 6 && r.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn scan_dir(
    dir: &Path,
    table_name: &str,
    mut classify: impl FnMut(&str, &fs::Metadata, PathBuf) -> Result<(), StoreError>,
) -> Result<(), StoreError> {
    let entries = ok_or_damaged(
        fs::read_dir(dir).and_then(Iterator::collect::<std::io::Result<Vec<_>>>),
        table_name,
        "unreadable folder",
    )?;
    for entry in entries {
        let raw_name = entry.file_name();
        // Non-UTF-8 names map to "", which never matches any allowed entry or *.tmp and fails closed as Damaged.
        let name = raw_name.to_str().unwrap_or("");
        let path = entry.path();
        let meta = ok_or_damaged(fs::symlink_metadata(&path), table_name, "unreadable stat")?;
        classify(name, &meta, path)?;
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
    let tree_dir = tree_dir.components().as_path();
    require_dir(tree_dir, table_name)?;
    let current_path = tree_dir.join("current");
    let (cur_file, cur_len) = open_verified_file(&current_path, table_name)?;
    let mut cur_buf = [0u8; 25];
    let cur_ok = cur_len == 25 && cur_file.read_exact_at(&mut cur_buf, 0).is_ok();
    ensure(cur_ok, table_name, "bad or unreadable current")?;
    let (version_id, expected_hash) = parse_current(&cur_buf, table_name)?;

    let version_path = tree_dir.join(format!("v{version_id}"));
    let (ver_file, ver_len) = open_verified_file(&version_path, table_name)?;
    let sections = check_sfa_opened(&ver_file, ver_len, table_name, DEFAULT_MAX_TOC_BYTES)?;
    let Some(&(_, tables_start, tables_len)) = sections.iter().find(|(n, _, _)| n == "tables")
    else {
        return Err(damaged(table_name, "missing tables section"));
    };
    ensure(
        ver_len <= MAX_VERSION_FILE_BYTES,
        table_name,
        "version file too large",
    )?;
    let ver_size = usize::try_from(ver_len).unwrap_or(0);
    let mut version_bytes = vec![0u8; ver_size];
    let ver_ok = ver_file.read_exact_at(&mut version_bytes, 0).is_ok();
    ensure(
        ver_ok && ver_size as u64 == ver_len && xxh3::hash128(&version_bytes) == expected_hash,
        table_name,
        "version checksum mismatch",
    )?;
    let t_start = usize::try_from(tables_start).unwrap_or(usize::MAX);
    let t_end = tables_start
        .checked_add(tables_len)
        .and_then(|end| usize::try_from(end).ok())
        .unwrap_or(0);
    let tables_bytes = version_bytes.get(t_start..t_end).unwrap_or(&[]);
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
        ok_or_damaged(fs::remove_file(path), table_name, "cannot remove orphan")?;
    }
    let synced = if removed_orphans > 0 {
        let disk = OsDisk::new();
        let first = disk.sync_dir(tree_dir);
        let second = disk.sync_dir(&tables_dir);
        first.and(second)
    } else {
        Ok(())
    };
    synced.map(|()| CheckedTableDir {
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
    let (file, file_len) = open_verified_file(path, table_name)?;
    check_sfa_opened(&file, file_len, table_name, max_toc_bytes)
}

fn check_sfa_opened(
    file: &File,
    file_len: u64,
    table_name: &str,
    max_toc_bytes: u64,
) -> Result<Vec<(String, u64, u64)>, StoreError> {
    let mut trailer = [0u8; 38];
    let trailer_ok = file_len >= 38
        && file
            .read_exact_at(&mut trailer, file_len.wrapping_sub(38))
            .is_ok();
    ensure(trailer_ok, table_name, "truncated or unreadable sfa file")?;
    let (magic, expected_hash, toc_offset, toc_len) = parse_trailer(&trailer);
    ensure(magic == *b"SFA!\x01\x00", table_name, "bad sfa header")?;
    let toc_size = usize::try_from(toc_len).unwrap_or(0);
    ensure(
        (8..=max_toc_bytes).contains(&toc_len) && toc_size as u64 == toc_len,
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
    let mut toc = vec![0u8; toc_size];
    let toc_ok = file.read_exact_at(&mut toc, toc_offset).is_ok();
    ensure(
        toc_ok && xxh3::hash128(&toc) == expected_hash,
        table_name,
        "bad toc checksum",
    )?;

    ensure(
        toc.get(..4) == Some(b"TOC!".as_slice()),
        table_name,
        "bad toc magic",
    )?;
    let count = u32::from_le_bytes(
        toc.get(4..8)
            .and_then(|s| s.try_into().ok())
            .unwrap_or([0; 4]),
    );
    let mut rest = toc.get(8..).unwrap_or(&[]);
    ensure(
        u64::from(count).saturating_mul(18) <= rest.len() as u64,
        table_name,
        "toc entry count too large",
    )?;
    let cap = usize::try_from(count).unwrap_or(usize::MAX);
    let mut entries = Vec::with_capacity(cap);
    let mut seen = BTreeSet::new();
    while entries.len() < cap {
        let Some((&hdr, after_hdr)) = rest.split_first_chunk::<18>() else {
            break;
        };
        let (start, len, name_len) = parse_toc_header(&hdr);
        let Some((name_bytes, after_name)) = after_hdr.split_at_checked(usize::from(name_len))
        else {
            return Err(damaged(table_name, "truncated section name"));
        };
        let name = ok_or_damaged(
            std::str::from_utf8(name_bytes),
            table_name,
            "invalid section name",
        )?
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
    ensure(entries.len() == cap, table_name, "truncated toc entry")?;
    ensure(rest.is_empty(), table_name, "trailing toc bytes")?;
    Ok(entries)
}
