//! Integration tests for `lotaki_store::lsm_check`.

use lotaki_store::lsm_check::{
    CheckedTableDir, DEFAULT_MAX_TOC_BYTES, check_and_clean_tree_dir, check_sfa_file,
};
use lotaki_store::{StoreError, xxh3};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

const SECRET_DATA: &[u8] = b"SECRET_FILE_BYTES";
const SECRET_NAME: &str = "SECRET_FOREIGN_NAME";

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lotaki-lsm-check-{tag}-{}-{id}",
            std::process::id()
        ));
        if path.exists() || fs::symlink_metadata(&path).is_ok() {
            let _ = fs::remove_dir_all(&path);
        }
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

fn build_toc(sections: &[(&[u8], u64, u64)]) -> Vec<u8> {
    let mut toc = Vec::new();
    toc.extend_from_slice(b"TOC!");
    toc.extend_from_slice(
        &u32::try_from(sections.len())
            .expect("u32 count")
            .to_le_bytes(),
    );
    for &(name, start, len) in sections {
        toc.extend_from_slice(&start.to_le_bytes());
        toc.extend_from_slice(&len.to_le_bytes());
        toc.extend_from_slice(&u16::try_from(name.len()).expect("u16 name").to_le_bytes());
        toc.extend_from_slice(name);
    }
    toc
}

fn build_sfa_with_raw_toc(payload: &[u8], toc: &[u8]) -> Vec<u8> {
    let toc_offset = u64::try_from(payload.len()).expect("u64 offset");
    let toc_len = u64::try_from(toc.len()).expect("u64 toc len");
    let hash = xxh3::hash128(toc);
    let mut out = Vec::with_capacity(payload.len() + toc.len() + 38);
    out.extend_from_slice(payload);
    out.extend_from_slice(toc);
    out.extend_from_slice(b"SFA!\x01\x00");
    out.extend_from_slice(&hash.to_le_bytes());
    out.extend_from_slice(&toc_offset.to_le_bytes());
    out.extend_from_slice(&toc_len.to_le_bytes());
    out
}

fn build_sfa(sections: &[(&str, &[u8])]) -> Vec<u8> {
    let mut payload = Vec::new();
    let mut meta = Vec::with_capacity(sections.len());
    for &(name, data) in sections {
        let start = u64::try_from(payload.len()).expect("u64 start");
        let len = u64::try_from(data.len()).expect("u64 len");
        payload.extend_from_slice(data);
        meta.push((name.as_bytes(), start, len));
    }
    let toc = build_toc(&meta);
    build_sfa_with_raw_toc(&payload, &toc)
}

fn build_current(version_id: u64, version_bytes: &[u8]) -> Vec<u8> {
    let hash = xxh3::hash128(version_bytes);
    let mut out = Vec::with_capacity(25);
    out.extend_from_slice(&version_id.to_le_bytes());
    out.extend_from_slice(&hash.to_le_bytes());
    out.push(0x00);
    out
}

fn build_tables_section(levels: &[&[&[u64]]]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(u8::try_from(levels.len()).expect("u8 levels"));
    for runs in levels {
        out.push(u8::try_from(runs.len()).expect("u8 runs"));
        for ids in *runs {
            out.extend_from_slice(&u32::try_from(ids.len()).expect("u32 count").to_le_bytes());
            for &id in *ids {
                let mut entry = [0xAAu8; 33];
                entry[..8].copy_from_slice(&id.to_le_bytes());
                entry[8] = 0x00;
                out.extend_from_slice(&entry);
            }
        }
    }
    out
}

fn write_version_and_current(dir: &Path, version_id: u64, sections: &[(&str, &[u8])]) {
    let bytes = build_sfa(sections);
    fs::write(dir.join(format!("v{version_id}")), &bytes).expect("write version");
    fs::write(dir.join("current"), build_current(version_id, &bytes)).expect("write current");
}

fn write_healthy_tree(dir: &Path, version_id: u64, levels: &[&[&[u64]]]) -> Vec<u64> {
    let tables_dir = dir.join("tables");
    fs::create_dir_all(&tables_dir).expect("create tables dir");
    let tables_bytes = build_tables_section(levels);
    write_version_and_current(dir, version_id, &[("tables", &tables_bytes)]);

    let mut ids = Vec::new();
    for runs in levels {
        for run_ids in *runs {
            for &id in *run_ids {
                ids.push(id);
                let sst = build_sfa(&[("data", b"block")]);
                fs::write(tables_dir.join(id.to_string()), sst).expect("write sst");
            }
        }
    }
    ids
}

fn assert_damaged_only_table(
    res: Result<impl std::fmt::Debug, StoreError>,
    table_name: &str,
    secrets: &[&str],
) {
    let (display, debug) = match res {
        Err(StoreError::Damaged(msg)) => {
            let full = StoreError::Damaged(msg);
            (full.to_string(), format!("{full:?}"))
        }
        other => panic!("expected Err(StoreError::Damaged), got {other:?}"),
    };
    assert!(
        display.contains(table_name),
        "expected Display `{display}` to contain `{table_name}`"
    );
    for &secret in secrets {
        assert!(
            !display.contains(secret),
            "Display `{display}` leaked `{secret}`"
        );
        assert!(!debug.contains(secret), "Debug `{debug}` leaked `{secret}`");
    }
}

// ---------------------------------------------------------------------------
// Constants and check_sfa_file
// ---------------------------------------------------------------------------

#[test]
fn default_max_toc_bytes_is_16_mib() {
    assert_eq!(DEFAULT_MAX_TOC_BYTES, 16 * 1024 * 1024);
}

#[test]
fn check_sfa_file_accepts_empty_single_and_multiple_sections() {
    let tmp = TempDir::new("sfa-ok");

    let p0 = tmp.path().join("empty.sfa");
    fs::write(&p0, build_sfa(&[])).expect("write empty");
    assert_eq!(
        check_sfa_file(&p0, "row", DEFAULT_MAX_TOC_BYTES),
        Ok(Vec::new())
    );

    let p1 = tmp.path().join("one.sfa");
    fs::write(&p1, build_sfa(&[("meta", b"abcd")])).expect("write one");
    assert_eq!(
        check_sfa_file(&p1, "row", DEFAULT_MAX_TOC_BYTES),
        Ok(vec![("meta".to_owned(), 0, 4)])
    );

    let p2 = tmp.path().join("multi.sfa");
    fs::write(
        &p2,
        build_sfa(&[("alpha", b"12"), ("empty", b""), ("beta", b"34567")]),
    )
    .expect("write multi");
    assert_eq!(
        check_sfa_file(&p2, "row", DEFAULT_MAX_TOC_BYTES),
        Ok(vec![
            ("alpha".to_owned(), 0, 2),
            ("empty".to_owned(), 2, 0),
            ("beta".to_owned(), 2, 5),
        ])
    );
}

#[test]
fn check_sfa_file_accepts_toc_larger_than_4096_and_enforces_exact_cap() {
    let tmp = TempDir::new("sfa-large-toc");

    // 200 sections named "sec_000".."sec_199": 8 + 200 * (18 + 7) = 5008 bytes (> 4096).
    let names: Vec<String> = (0..200).map(|i| format!("sec_{i:03}")).collect();
    let sections: Vec<(&str, &[u8])> = names.iter().map(|s| (s.as_str(), &b""[..])).collect();
    let bytes = build_sfa(&sections);
    let toc_len = 8 + 200 * 25_u64;
    assert!(toc_len > 4096);
    assert_eq!(bytes.len(), usize::try_from(toc_len + 38).expect("fit"));

    let path = tmp.path().join("large.sfa");
    fs::write(&path, bytes).expect("write large");
    let expected: Vec<(String, u64, u64)> = names.into_iter().map(|n| (n, 0, 0)).collect();
    assert_eq!(
        check_sfa_file(&path, "row", DEFAULT_MAX_TOC_BYTES),
        Ok(expected.clone())
    );
    assert_eq!(check_sfa_file(&path, "row", toc_len), Ok(expected));
    assert_damaged_only_table(
        check_sfa_file(&path, "row", toc_len - 1),
        "row",
        &[&tmp.path().to_string_lossy()],
    );

    // Also verify exact boundary on a tiny 1-section file (8 + 18 + 4 = 30 bytes).
    let tiny = tmp.path().join("tiny.sfa");
    fs::write(&tiny, build_sfa(&[("meta", b"x")])).expect("write tiny");
    assert_eq!(
        check_sfa_file(&tiny, "row", 30),
        Ok(vec![("meta".to_owned(), 0, 1)])
    );
    assert_damaged_only_table(
        check_sfa_file(&tiny, "row", 29),
        "row",
        &[&tmp.path().to_string_lossy()],
    );
}

// covers: Damaged file
#[test]
fn check_sfa_file_rejects_bad_trailers_and_offsets() {
    let tmp = TempDir::new("sfa-bad-trailer");
    let tmp_str = tmp.path().to_string_lossy().into_owned();

    // file_len < 38: 0, 1, 37.
    for len in [0usize, 1, 37] {
        let p = tmp.path().join(format!("short_{len}.sfa"));
        let mut data = SECRET_DATA.to_vec();
        data.resize(len, b'X');
        fs::write(&p, data).expect("write short");
        assert_damaged_only_table(
            check_sfa_file(&p, "row", DEFAULT_MAX_TOC_BYTES),
            "row",
            &["SECRET_FILE_BYTES", &tmp_str],
        );
    }

    // toc_len < 8: 0, 7.
    for toc_len in [0u64, 7] {
        let toc = vec![0u8; usize::try_from(toc_len).expect("small")];
        let p = tmp.path().join(format!("toc_short_{toc_len}.sfa"));
        fs::write(&p, build_sfa_with_raw_toc(SECRET_DATA, &toc)).expect("write");
        assert_damaged_only_table(
            check_sfa_file(&p, "row", DEFAULT_MAX_TOC_BYTES),
            "row",
            &["SECRET_FILE_BYTES", &tmp_str],
        );
    }

    // Wrong magic, version, checksum kind, and hash mismatch.
    let valid = build_sfa(&[("tables", SECRET_DATA)]);
    let t = valid.len() - 38;
    for (name, patch_off, patch_bytes) in [
        ("bad_magic", t, &b"SFB!\x01\x00"[..]),
        ("bad_ver", t + 4, &b"\x02"[..]),
        ("bad_sum_kind", t + 5, &b"\x01"[..]),
        ("bad_hash", t + 6, &b"\xFF"[..]),
        ("bad_toc_body", t - 1, &b"Z"[..]),
    ] {
        let mut bad = valid.clone();
        bad[patch_off..patch_off + patch_bytes.len()].copy_from_slice(patch_bytes);
        let p = tmp.path().join(format!("{name}.sfa"));
        fs::write(&p, bad).expect("write bad");
        assert_damaged_only_table(
            check_sfa_file(&p, "row", DEFAULT_MAX_TOC_BYTES),
            "row",
            &["SECRET_FILE_BYTES", &tmp_str],
        );
    }

    // toc_offset + toc_len + 38 != file_len (too small, too large, overflow).
    for (name, off, len) in [
        ("too_small", 0u64, 8u64),
        (
            "too_large",
            1,
            u64::try_from(valid.len() - 38).expect("fit"),
        ),
        ("overflow_len", 0, u64::MAX),
        ("overflow_add38", u64::MAX - 37, 8),
    ] {
        let mut bad = valid.clone();
        bad[t + 22..t + 30].copy_from_slice(&off.to_le_bytes());
        bad[t + 30..t + 38].copy_from_slice(&len.to_le_bytes());
        let p = tmp.path().join(format!("{name}.sfa"));
        fs::write(&p, bad).expect("write offset");
        assert_damaged_only_table(
            check_sfa_file(&p, "row", DEFAULT_MAX_TOC_BYTES),
            "row",
            &["SECRET_FILE_BYTES", &tmp_str],
        );
    }
}

// covers: Damaged file
#[test]
fn check_sfa_file_rejects_malformed_toc_entries_and_non_regular_paths() {
    let tmp = TempDir::new("sfa-bad-toc");
    let tmp_str = tmp.path().to_string_lossy().into_owned();

    // Wrong TOC! magic.
    let mut bad_magic = build_toc(&[]);
    bad_magic[..4].copy_from_slice(b"TOD!");

    // count = u32::MAX (must fail without allocating).
    let mut huge_count = Vec::new();
    huge_count.extend_from_slice(b"TOC!");
    huge_count.extend_from_slice(&u32::MAX.to_le_bytes());

    // Truncated entry header (17 bytes instead of 18).
    let mut trunc_hdr = Vec::new();
    trunc_hdr.extend_from_slice(b"TOC!");
    trunc_hdr.extend_from_slice(&1u32.to_le_bytes());
    trunc_hdr.extend_from_slice(&[0u8; 17]);

    // Truncated section name.
    let mut trunc_name = Vec::new();
    trunc_name.extend_from_slice(b"TOC!");
    trunc_name.extend_from_slice(&1u32.to_le_bytes());
    trunc_name.extend_from_slice(&0u64.to_le_bytes());
    trunc_name.extend_from_slice(&0u64.to_le_bytes());
    trunc_name.extend_from_slice(&4u16.to_le_bytes());
    trunc_name.extend_from_slice(b"ab");

    // Invalid UTF-8 section name.
    let bad_utf8 = build_toc(&[(b"\xff\xfe", 0, 0)]);

    // Duplicate section names.
    let dup = build_toc(&[(b"dup", 0, 0), (b"dup", 0, 0)]);

    // Section start + len > toc_offset, and u64::MAX overflow.
    let past_end = build_toc(&[(b"a", 0, 1)]);
    let sec_overflow = build_toc(&[(b"a", u64::MAX, 1)]);

    // Trailing extra byte after count entries.
    let mut trailing = build_toc(&[(b"a", 0, 0)]);
    trailing.push(0x00);

    for (name, toc) in [
        ("magic", bad_magic),
        ("huge_count", huge_count),
        ("trunc_hdr", trunc_hdr),
        ("trunc_name", trunc_name),
        ("bad_utf8", bad_utf8),
        ("dup", dup),
        ("past_end", past_end),
        ("sec_overflow", sec_overflow),
        ("trailing", trailing),
    ] {
        let p = tmp.path().join(format!("{name}.sfa"));
        fs::write(&p, build_sfa_with_raw_toc(b"", &toc)).expect("write bad toc");
        assert_damaged_only_table(
            check_sfa_file(&p, "row", DEFAULT_MAX_TOC_BYTES),
            "row",
            &[&tmp_str],
        );
    }

    // Missing path, directory path, symlink to valid file, dangling symlink.
    let missing = tmp.path().join("missing.sfa");
    assert_damaged_only_table(
        check_sfa_file(&missing, "row", DEFAULT_MAX_TOC_BYTES),
        "row",
        &[&tmp_str],
    );
    let sub = tmp.path().join("dir.sfa");
    fs::create_dir(&sub).expect("create dir");
    assert_damaged_only_table(
        check_sfa_file(&sub, "row", DEFAULT_MAX_TOC_BYTES),
        "row",
        &[&tmp_str],
    );
    let target = tmp.path().join("target.sfa");
    fs::write(&target, build_sfa(&[])).expect("write target");
    let link_ok = tmp.path().join("link_ok.sfa");
    symlink(&target, &link_ok).expect("symlink ok");
    assert_damaged_only_table(
        check_sfa_file(&link_ok, "row", DEFAULT_MAX_TOC_BYTES),
        "row",
        &[&tmp_str],
    );
    let link_dangling = tmp.path().join("link_dangling.sfa");
    symlink(tmp.path().join("nope"), &link_dangling).expect("symlink dangling");
    assert_damaged_only_table(
        check_sfa_file(&link_dangling, "row", DEFAULT_MAX_TOC_BYTES),
        "row",
        &[&tmp_str],
    );
}

// ---------------------------------------------------------------------------
// check_and_clean_tree_dir: current and v<N> tables section
// ---------------------------------------------------------------------------

#[test]
fn healthy_tree_accepts_v0_v42_and_table_shapes() {
    for (tag, version_id, levels, expected_ids) in [
        ("v0-l1r0", 0u64, &[&[][..]][..], vec![]),
        ("v42-l1r0", 42, &[&[][..]][..], vec![]),
        (
            "v7-empty-levels",
            1,
            &[
                &[][..],
                &[][..],
                &[][..],
                &[][..],
                &[][..],
                &[][..],
                &[][..],
            ][..],
            vec![],
        ),
        (
            "v42-multi",
            42,
            &[&[&[0u64, 1][..], &[5][..]][..], &[&[10, 11][..]][..]][..],
            vec![0, 1, 5, 10, 11],
        ),
    ] {
        let tmp = TempDir::new(tag);
        let ids = write_healthy_tree(tmp.path(), version_id, levels);
        assert_eq!(ids, expected_ids);
        let got = check_and_clean_tree_dir(tmp.path(), "row");
        assert_eq!(
            got,
            Ok(CheckedTableDir {
                version_id,
                table_ids: expected_ids,
                removed_orphans: 0,
            }),
            "healthy case {tag}"
        );
    }
}

// covers: Damaged file
#[test]
fn current_file_validation_rejects_corruption_and_non_regular_files() {
    let tmp_str_check = |p: &Path| p.to_string_lossy().into_owned();

    // Wrong lengths: 0, 24, 26.
    for len in [0usize, 24, 26] {
        let tmp = TempDir::new(&format!("cur-len-{len}"));
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        let mut cur = fs::read(tmp.path().join("current")).expect("read current");
        cur.resize(len, 0);
        fs::write(tmp.path().join("current"), cur).expect("write current");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[&tmp_str_check(tmp.path())],
        );
    }

    // Trailing byte != 0x00, bad checksum, flipped version_id.
    for (tag, off) in [("cur-tail", 24usize), ("cur-sum", 8), ("cur-ver", 0)] {
        let tmp = TempDir::new(tag);
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        if tag == "cur-ver" {
            // Write a valid v0 file with different bytes so the check hits hash mismatch, not missing v0.
            let v0_bytes = build_sfa(&[
                ("tables", &build_tables_section(&[&[][..]])),
                ("other", b"diff"),
            ]);
            fs::write(tmp.path().join("v0"), v0_bytes).expect("write v0");
        }
        let mut cur = fs::read(tmp.path().join("current")).expect("read current");
        cur[off] ^= 0x01;
        fs::write(tmp.path().join("current"), cur).expect("write current");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[&tmp_str_check(tmp.path())],
        );
    }

    // Missing current, directory current, symlink current (valid target and dangling).
    let tmp_miss = TempDir::new("cur-missing");
    let _ = write_healthy_tree(tmp_miss.path(), 1, &[&[][..]]);
    fs::remove_file(tmp_miss.path().join("current")).expect("remove current");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_miss.path(), "row"),
        "row",
        &[&tmp_str_check(tmp_miss.path())],
    );

    let tmp_dir = TempDir::new("cur-dir");
    let _ = write_healthy_tree(tmp_dir.path(), 1, &[&[][..]]);
    fs::remove_file(tmp_dir.path().join("current")).expect("remove current");
    fs::create_dir(tmp_dir.path().join("current")).expect("dir current");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_dir.path(), "row"),
        "row",
        &[&tmp_str_check(tmp_dir.path())],
    );

    let tmp_link = TempDir::new("cur-symlink");
    let _ = write_healthy_tree(tmp_link.path(), 1, &[&[][..]]);
    let real_cur = tmp_link.path().join("real.tmp");
    fs::rename(tmp_link.path().join("current"), &real_cur).expect("rename");
    symlink(&real_cur, tmp_link.path().join("current")).expect("symlink current");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_link.path(), "row"),
        "row",
        &[&tmp_str_check(tmp_link.path())],
    );
    assert!(
        real_cur.exists(),
        "verify-all-before-delete: real.tmp must remain"
    );

    let tmp_dangle = TempDir::new("cur-dangle");
    let _ = write_healthy_tree(tmp_dangle.path(), 1, &[&[][..]]);
    fs::remove_file(tmp_dangle.path().join("current")).expect("remove");
    symlink(
        tmp_dangle.path().join("nowhere"),
        tmp_dangle.path().join("current"),
    )
    .expect("dangling symlink");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_dangle.path(), "row"),
        "row",
        &[&tmp_str_check(tmp_dangle.path())],
    );
}

// covers: Damaged file
#[test]
fn version_file_and_tables_section_validation() {
    // Missing v<N>, directory v<N>, symlink v<N>.
    let tmp_miss = TempDir::new("ver-missing");
    let _ = write_healthy_tree(tmp_miss.path(), 2, &[&[][..]]);
    fs::remove_file(tmp_miss.path().join("v2")).expect("rm v2");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_miss.path(), "row"),
        "row",
        &[&tmp_miss.path().to_string_lossy()],
    );

    let tmp_dir = TempDir::new("ver-dir");
    let _ = write_healthy_tree(tmp_dir.path(), 2, &[&[][..]]);
    fs::remove_file(tmp_dir.path().join("v2")).expect("rm v2");
    fs::create_dir(tmp_dir.path().join("v2")).expect("dir v2");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_dir.path(), "row"),
        "row",
        &[&tmp_dir.path().to_string_lossy()],
    );

    let tmp_link = TempDir::new("ver-symlink");
    let _ = write_healthy_tree(tmp_link.path(), 2, &[&[][..]]);
    let moved = tmp_link.path().join("saved.tmp");
    fs::rename(tmp_link.path().join("v2"), &moved).expect("move v2");
    symlink(&moved, tmp_link.path().join("v2")).expect("symlink v2");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_link.path(), "row"),
        "row",
        &[&tmp_link.path().to_string_lossy()],
    );
    assert!(
        moved.exists(),
        "verify-all-before-delete: saved.tmp must remain"
    );

    // Damaged sfa trailer in v<N>, missing "tables" section.
    let tmp_sfa = TempDir::new("ver-bad-sfa");
    let _ = write_healthy_tree(tmp_sfa.path(), 2, &[&[][..]]);
    fs::write(tmp_sfa.path().join("v2"), SECRET_DATA).expect("corrupt v2");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_sfa.path(), "row"),
        "row",
        &["SECRET_FILE_BYTES", &tmp_sfa.path().to_string_lossy()],
    );

    let tmp_notbl = TempDir::new("ver-no-tables");
    let _ = write_healthy_tree(tmp_notbl.path(), 2, &[&[][..]]);
    write_version_and_current(tmp_notbl.path(), 2, &[("other", b"x")]);
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_notbl.path(), "row"),
        "row",
        &[&tmp_notbl.path().to_string_lossy()],
    );

    // Malformed tables sections.
    let mut trunc_entry = vec![1u8, 1u8];
    trunc_entry.extend_from_slice(&1u32.to_le_bytes());
    trunc_entry.extend_from_slice(&[0u8; 32]);

    let mut huge_count = vec![1u8, 1u8];
    huge_count.extend_from_slice(&u32::MAX.to_le_bytes());

    let mut bad_checksum_type = build_tables_section(&[&[&[1u64]]]);
    assert_eq!(bad_checksum_type[14], 0);
    bad_checksum_type[14] = 1;

    let mut trailing = build_tables_section(&[&[&[1u64]]]);
    trailing.push(0x99);

    for (tag, payload) in [
        ("empty", &[][..]),
        ("zero_levels", &[0x00][..]),
        ("empty_run", &[0x01, 0x01, 0x00, 0x00, 0x00, 0x00][..]),
        ("trunc_runs", &[1u8][..]),
        ("trunc_count", &[1u8, 1u8, 0, 0][..]),
        ("huge_count", &huge_count[..]),
        ("trunc_entry", &trunc_entry[..]),
        ("bad_checksum_type", &bad_checksum_type[..]),
        ("trailing", &trailing[..]),
    ] {
        let tmp = TempDir::new(&format!("tbl-{tag}"));
        let _ = write_healthy_tree(tmp.path(), 2, &[&[&[1u64]]]);
        write_version_and_current(tmp.path(), 2, &[("tables", payload)]);
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[&tmp.path().to_string_lossy()],
        );
    }
}

// ---------------------------------------------------------------------------
// Directory layout, canonical names, symlinks, foreign files, orphans, atomicity
// ---------------------------------------------------------------------------

#[test]
fn directory_structure_and_non_canonical_names_rejected() {
    // Missing tree_dir, tree_dir is a file, tree_dir is a symlink.
    let base = TempDir::new("dir-root");
    let missing_dir = base.path().join("nope");
    assert_damaged_only_table(
        check_and_clean_tree_dir(&missing_dir, "row"),
        "row",
        &[&base.path().to_string_lossy()],
    );
    let as_file = base.path().join("file_tree");
    fs::write(&as_file, SECRET_DATA).expect("write file");
    assert_damaged_only_table(
        check_and_clean_tree_dir(&as_file, "row"),
        "row",
        &["SECRET_FILE_BYTES", &base.path().to_string_lossy()],
    );
    let real_tree = base.path().join("real_tree");
    let _ = write_healthy_tree(&real_tree, 1, &[&[][..]]);
    let link_tree = base.path().join("link_tree");
    symlink(&real_tree, &link_tree).expect("symlink tree_dir");
    assert_damaged_only_table(
        check_and_clean_tree_dir(&link_tree, "row"),
        "row",
        &[&base.path().to_string_lossy()],
    );
    let link_tree_slash = PathBuf::from(format!("{}/", link_tree.display()));
    assert_damaged_only_table(
        check_and_clean_tree_dir(&link_tree_slash, "row"),
        "row",
        &[&base.path().to_string_lossy()],
    );

    // Missing tables/, tables/ is a file, tables/ is a symlink.
    let t_miss = TempDir::new("tables-missing");
    let _ = write_healthy_tree(t_miss.path(), 1, &[&[][..]]);
    fs::remove_dir(t_miss.path().join("tables")).expect("rm tables");
    assert_damaged_only_table(
        check_and_clean_tree_dir(t_miss.path(), "row"),
        "row",
        &[&t_miss.path().to_string_lossy()],
    );

    let t_file = TempDir::new("tables-file");
    let _ = write_healthy_tree(t_file.path(), 1, &[&[][..]]);
    fs::remove_dir(t_file.path().join("tables")).expect("rm tables");
    fs::write(t_file.path().join("tables"), SECRET_DATA).expect("file tables");
    assert_damaged_only_table(
        check_and_clean_tree_dir(t_file.path(), "row"),
        "row",
        &["SECRET_FILE_BYTES", &t_file.path().to_string_lossy()],
    );

    let t_link = TempDir::new("tables-link");
    let _ = write_healthy_tree(t_link.path(), 1, &[&[][..]]);
    let moved_tables = t_link.path().join("real_tables");
    fs::rename(t_link.path().join("tables"), &moved_tables).expect("mv tables");
    symlink(&moved_tables, t_link.path().join("tables")).expect("symlink tables");
    assert_damaged_only_table(
        check_and_clean_tree_dir(t_link.path(), "row"),
        "row",
        &[&t_link.path().to_string_lossy()],
    );

    // Non-canonical names in tree_dir and tables/.
    for bad_ver in ["v01", "v00", "v+1", "v"] {
        let tmp = TempDir::new("noncanon-ver");
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        fs::write(tmp.path().join(bad_ver), build_sfa(&[])).expect("write bad ver");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[bad_ver, &tmp.path().to_string_lossy()],
        );
    }
    for bad_tbl in ["001", "00", "01"] {
        let tmp = TempDir::new("noncanon-tbl");
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        fs::write(tmp.path().join("tables").join(bad_tbl), build_sfa(&[])).expect("write bad tbl");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[bad_tbl, &tmp.path().to_string_lossy()],
        );
    }
}

#[test]
fn symlinks_subdirs_foreign_files_and_non_utf8_rejected_in_both_dirs() {
    for in_tables in [false, true] {
        let sub_tag = if in_tables { "tables" } else { "root" };

        // Foreign file with secret marker name.
        let tmp_foreign = TempDir::new(&format!("foreign-{sub_tag}"));
        let _ = write_healthy_tree(tmp_foreign.path(), 1, &[&[][..]]);
        let target_dir = if in_tables {
            tmp_foreign.path().join("tables")
        } else {
            tmp_foreign.path().to_path_buf()
        };
        let foreign_name = format!("{SECRET_NAME}.bin");
        fs::write(target_dir.join(&foreign_name), SECRET_DATA).expect("write foreign");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp_foreign.path(), "row"),
            "row",
            &[
                SECRET_NAME,
                "SECRET_FILE_BYTES",
                &tmp_foreign.path().to_string_lossy(),
            ],
        );

        // Plain foreign notes.txt.
        let tmp_notes = TempDir::new(&format!("notes-{sub_tag}"));
        let _ = write_healthy_tree(tmp_notes.path(), 1, &[&[][..]]);
        let td = if in_tables {
            tmp_notes.path().join("tables")
        } else {
            tmp_notes.path().to_path_buf()
        };
        fs::write(td.join("notes.txt"), b"hi").expect("write notes");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp_notes.path(), "row"),
            "row",
            &["notes.txt", &tmp_notes.path().to_string_lossy()],
        );

        // Unexpected subdirectory named foo.tmp.
        let tmp_sub = TempDir::new(&format!("subdir-{sub_tag}"));
        let _ = write_healthy_tree(tmp_sub.path(), 1, &[&[][..]]);
        let td = if in_tables {
            tmp_sub.path().join("tables")
        } else {
            tmp_sub.path().to_path_buf()
        };
        fs::create_dir(td.join("foo.tmp")).expect("mkdir foo.tmp");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp_sub.path(), "row"),
            "row",
            &["foo.tmp", &tmp_sub.path().to_string_lossy()],
        );

        // Symlink named foo.tmp to a valid file.
        let tmp_sym = TempDir::new(&format!("symtmp-{sub_tag}"));
        let _ = write_healthy_tree(tmp_sym.path(), 1, &[&[][..]]);
        let td = if in_tables {
            tmp_sym.path().join("tables")
        } else {
            tmp_sym.path().to_path_buf()
        };
        symlink(tmp_sym.path().join("current"), td.join("foo.tmp")).expect("symlink foo.tmp");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp_sym.path(), "row"),
            "row",
            &["foo.tmp", &tmp_sym.path().to_string_lossy()],
        );

        // Non-UTF-8 Unix filename ending in .tmp.
        let tmp_utf8 = TempDir::new(&format!("nonutf8-{sub_tag}"));
        let _ = write_healthy_tree(tmp_utf8.path(), 1, &[&[][..]]);
        let td = if in_tables {
            tmp_utf8.path().join("tables")
        } else {
            tmp_utf8.path().to_path_buf()
        };
        // APFS rejects invalid UTF-8 filenames; ext4/tmpfs allow creating them to test lsm_check.
        let bad_name = OsStr::from_bytes(b"\xff.tmp");
        if fs::write(td.join(bad_name), b"x").is_ok() {
            assert_damaged_only_table(
                check_and_clean_tree_dir(tmp_utf8.path(), "row"),
                "row",
                &[&tmp_utf8.path().to_string_lossy()],
            );
        }
    }
}

#[test]
fn named_tempfile_pattern_and_type_rejected_in_both_dirs() {
    for in_tables in [false, true] {
        let sub_tag = if in_tables { "tables" } else { "root" };
        let target = |root: &Path| {
            if in_tables {
                root.join("tables")
            } else {
                root.to_path_buf()
            }
        };

        // Directory and symlink matching tempfile::NamedTempFile pattern (.tmpXXXXXX).
        let tmp_named_dir = TempDir::new(&format!("nameddir-{sub_tag}"));
        let _ = write_healthy_tree(tmp_named_dir.path(), 1, &[&[][..]]);
        fs::create_dir(target(tmp_named_dir.path()).join(".tmpAbCdEf")).expect("mkdir .tmpAbCdEf");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp_named_dir.path(), "row"),
            "row",
            &[".tmpAbCdEf", &tmp_named_dir.path().to_string_lossy()],
        );

        let tmp_named_sym = TempDir::new(&format!("namedsym-{sub_tag}"));
        let _ = write_healthy_tree(tmp_named_sym.path(), 1, &[&[][..]]);
        symlink(
            tmp_named_sym.path().join("current"),
            target(tmp_named_sym.path()).join(".tmpAbCdEf"),
        )
        .expect("symlink .tmpAbCdEf");
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp_named_sym.path(), "row"),
            "row",
            &[".tmpAbCdEf", &tmp_named_sym.path().to_string_lossy()],
        );

        // Invalid near-misses for tempfile::NamedTempFile pattern (.tmp + 6 ASCII alphanumeric).
        for bad_tmp in [".tmp", ".tmp12345", ".tmp1234567", ".tmp12_456"] {
            let tmp_near = TempDir::new(&format!("neartmp-{sub_tag}"));
            let _ = write_healthy_tree(tmp_near.path(), 1, &[&[][..]]);
            fs::write(target(tmp_near.path()).join(bad_tmp), b"partial")
                .expect("write near-miss tmp");
            assert_damaged_only_table(
                check_and_clean_tree_dir(tmp_near.path(), "row"),
                "row",
                &[bad_tmp, &tmp_near.path().to_string_lossy()],
            );
        }
    }
}

#[test]
fn healthy_cleanup_removes_only_orphans_and_temps() {
    let tmp = TempDir::new("cleanup");
    let _ = write_healthy_tree(tmp.path(), 2, &[&[&[0u64, 1]]]);

    let orphan_v = tmp.path().join("v99");
    let root_tmp = tmp.path().join("a.tmp");
    let root_named_tmp = tmp.path().join(".tmpAbCdEf");
    let orphan_tbl = tmp.path().join("tables").join("99");
    let tbl_tmp = tmp.path().join("tables").join("b.tmp");
    let tbl_named_tmp = tmp.path().join("tables").join(".tmp123XYZ");
    fs::write(&orphan_v, SECRET_DATA).expect("orphan v99");
    fs::write(&root_tmp, b"partial").expect("root tmp");
    fs::write(&root_named_tmp, b"partial").expect("root named tmp");
    fs::write(&orphan_tbl, SECRET_DATA).expect("orphan tbl 99");
    fs::write(&tbl_tmp, b"partial").expect("tbl tmp");
    fs::write(&tbl_named_tmp, b"partial").expect("tbl named tmp");

    let got = check_and_clean_tree_dir(tmp.path(), "row");
    assert_eq!(
        got,
        Ok(CheckedTableDir {
            version_id: 2,
            table_ids: vec![0, 1],
            removed_orphans: 6,
        })
    );

    assert!(!orphan_v.exists());
    assert!(!root_tmp.exists());
    assert!(!root_named_tmp.exists());
    assert!(!orphan_tbl.exists());
    assert!(!tbl_tmp.exists());
    assert!(!tbl_named_tmp.exists());
    assert!(tmp.path().join("current").exists());
    assert!(tmp.path().join("v2").exists());
    assert!(tmp.path().join("tables").join("0").exists());
    assert!(tmp.path().join("tables").join("1").exists());
}

// covers: Damaged file
#[test]
fn verify_all_before_delete_keeps_orphans_on_every_defect() {
    enum Defect {
        CurrentHashMismatch,
        MissingTablesSection,
        ZeroLevels,
        EmptyRun,
        BadChecksumType,
        CorruptTable,
        MissingTable,
        DirTable,
        SymlinkTable,
        ForeignFile,
        SymlinkInTables,
    }

    for (tag, defect) in [
        ("cur-hash-mismatch", Defect::CurrentHashMismatch),
        ("missing-tables-sec", Defect::MissingTablesSection),
        ("zero-levels", Defect::ZeroLevels),
        ("empty-run", Defect::EmptyRun),
        ("bad-checksum-type", Defect::BadChecksumType),
        ("corrupt-tbl", Defect::CorruptTable),
        ("missing-tbl", Defect::MissingTable),
        ("dir-tbl", Defect::DirTable),
        ("sym-tbl", Defect::SymlinkTable),
        ("foreign", Defect::ForeignFile),
        ("sym-in-tables", Defect::SymlinkInTables),
    ] {
        let tmp = TempDir::new(&format!("atomic-{tag}"));
        let _ = write_healthy_tree(tmp.path(), 2, &[&[&[1u64]]]);

        let orphan_v = tmp.path().join("v99");
        let root_tmp = tmp.path().join("a.tmp");
        let orphan_tbl = tmp.path().join("tables").join("99");
        let tbl_tmp = tmp.path().join("tables").join("b.tmp");
        fs::write(&orphan_v, b"old").expect("orphan v99");
        fs::write(&root_tmp, b"tmp").expect("root tmp");
        fs::write(&orphan_tbl, b"old").expect("orphan 99");
        fs::write(&tbl_tmp, b"tmp").expect("tbl tmp");

        let tbl1 = tmp.path().join("tables").join("1");
        match defect {
            Defect::CurrentHashMismatch => {
                let mut cur = fs::read(tmp.path().join("current")).expect("read current");
                cur[8] ^= 0x01;
                fs::write(tmp.path().join("current"), cur).expect("write current");
            }
            Defect::MissingTablesSection => {
                write_version_and_current(tmp.path(), 2, &[("other", b"x")]);
            }
            Defect::ZeroLevels => {
                write_version_and_current(tmp.path(), 2, &[("tables", &[0x00])]);
            }
            Defect::EmptyRun => {
                write_version_and_current(
                    tmp.path(),
                    2,
                    &[("tables", &[0x01, 0x01, 0x00, 0x00, 0x00, 0x00])],
                );
            }
            Defect::BadChecksumType => {
                let mut tbl = build_tables_section(&[&[&[1u64]]]);
                assert_eq!(tbl[14], 0);
                tbl[14] = 1;
                write_version_and_current(tmp.path(), 2, &[("tables", &tbl)]);
            }
            Defect::CorruptTable => fs::write(&tbl1, SECRET_DATA).expect("corrupt tbl1"),
            Defect::MissingTable => fs::remove_file(&tbl1).expect("rm tbl1"),
            Defect::DirTable => {
                fs::remove_file(&tbl1).expect("rm tbl1");
                fs::create_dir(&tbl1).expect("dir tbl1");
            }
            Defect::SymlinkTable => {
                let real = tmp.path().join("tables").join("real.tmp");
                fs::rename(&tbl1, &real).expect("mv tbl1");
                symlink(&real, &tbl1).expect("symlink tbl1");
            }
            Defect::ForeignFile => {
                fs::write(tmp.path().join(SECRET_NAME), SECRET_DATA).expect("foreign");
            }
            Defect::SymlinkInTables => {
                symlink(&tbl1, tmp.path().join("tables").join("link.tmp")).expect("sym");
            }
        }

        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[
                SECRET_NAME,
                "SECRET_FILE_BYTES",
                &tmp.path().to_string_lossy(),
            ],
        );

        assert!(orphan_v.exists(), "{tag}: v99 must remain");
        assert!(root_tmp.exists(), "{tag}: a.tmp must remain");
        assert!(orphan_tbl.exists(), "{tag}: tables/99 must remain");
        assert!(tbl_tmp.exists(), "{tag}: tables/b.tmp must remain");
    }
}

struct RestoreMode {
    path: PathBuf,
    mode: u32,
}

impl RestoreMode {
    fn set(path: &Path, new_mode: u32, restore_mode: u32) -> Self {
        fs::set_permissions(path, fs::Permissions::from_mode(new_mode)).expect("set permissions");
        Self {
            path: path.to_path_buf(),
            mode: restore_mode,
        }
    }
}

impl Drop for RestoreMode {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(self.mode));
    }
}

// covers: Damaged file
#[test]
fn oversized_version_file_rejected_before_reading_and_keeps_orphans() {
    const MAX_VERSION_FILE_BYTES: u64 = 64 * 1024 * 1024;
    let tmp = TempDir::new("ver-oversized");
    let _ = write_healthy_tree(tmp.path(), 2, &[&[&[1u64]]]);

    let orphan_v = tmp.path().join("v99");
    let root_tmp = tmp.path().join("a.tmp");
    let orphan_tbl = tmp.path().join("tables").join("99");
    let tbl_tmp = tmp.path().join("tables").join("b.tmp");
    fs::write(&orphan_v, b"old").expect("orphan v99");
    fs::write(&root_tmp, b"tmp").expect("root tmp");
    fs::write(&orphan_tbl, b"old").expect("orphan 99");
    fs::write(&tbl_tmp, b"tmp").expect("tbl tmp");

    let file_len = MAX_VERSION_FILE_BYTES + 1;
    let toc = build_toc(&[(b"tables", 0, 1)]);
    let toc_len = u64::try_from(toc.len()).expect("u64 toc len");
    let toc_offset = file_len - 38 - toc_len;
    let toc_hash = xxh3::hash128(&toc);
    let mut tail = toc;
    tail.extend_from_slice(b"SFA!\x01\x00");
    tail.extend_from_slice(&toc_hash.to_le_bytes());
    tail.extend_from_slice(&toc_offset.to_le_bytes());
    tail.extend_from_slice(&toc_len.to_le_bytes());

    let v2_path = tmp.path().join("v2");
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&v2_path)
        .expect("create sparse v2");
    file.write_all_at(&tail, toc_offset)
        .expect("write sparse tail");
    drop(file);
    assert_eq!(
        fs::metadata(&v2_path).expect("stat sparse v2").len(),
        file_len
    );

    // Dummy hash avoids computing xxh3 over 64 MiB; the size bound must fire before reading v2.
    fs::write(tmp.path().join("current"), build_current(2, b"ignored")).expect("write current");

    let res = check_and_clean_tree_dir(tmp.path(), "row");
    let display = match &res {
        Err(StoreError::Damaged(msg)) => msg.clone(),
        other => panic!("expected Err(StoreError::Damaged), got {other:?}"),
    };
    assert_damaged_only_table(res, "row", &[&tmp.path().to_string_lossy()]);
    assert!(
        !display.contains("checksum"),
        "expected version size rejection before reading/hashing v2, got `{display}`"
    );

    assert!(orphan_v.exists(), "v99 must remain");
    assert!(root_tmp.exists(), "a.tmp must remain");
    assert!(orphan_tbl.exists(), "tables/99 must remain");
    assert!(tbl_tmp.exists(), "tables/b.tmp must remain");
}

#[test]
fn accepts_version_file_above_1_mib_and_below_64_mib() {
    let tmp = TempDir::new("ver-2mib-ok");
    fs::create_dir_all(tmp.path().join("tables")).expect("create tables dir");
    let tables = build_tables_section(&[&[][..]]);
    let padding = vec![0u8; 2 * 1024 * 1024];
    write_version_and_current(tmp.path(), 2, &[("tables", &tables), ("other", &padding)]);

    assert_eq!(
        check_and_clean_tree_dir(tmp.path(), "row"),
        Ok(CheckedTableDir {
            version_id: 2,
            table_ids: vec![],
            removed_orphans: 0,
        })
    );
}

#[test]
fn orphan_non_active_version_dir_and_symlink_rejected() {
    let tmp_dir = TempDir::new("orphan-v99-dir");
    let _ = write_healthy_tree(tmp_dir.path(), 1, &[&[][..]]);
    let v99_dir = tmp_dir.path().join("v99");
    fs::create_dir(&v99_dir).expect("mkdir v99");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_dir.path(), "row"),
        "row",
        &["v99", &tmp_dir.path().to_string_lossy()],
    );
    assert!(v99_dir.is_dir());
    assert!(tmp_dir.path().join("current").exists());
    assert!(tmp_dir.path().join("v1").exists());

    let tmp_link = TempDir::new("orphan-v99-symlink");
    let _ = write_healthy_tree(tmp_link.path(), 1, &[&[][..]]);
    let v99_link = tmp_link.path().join("v99");
    symlink(tmp_link.path().join("current"), &v99_link).expect("symlink v99");
    assert_damaged_only_table(
        check_and_clean_tree_dir(tmp_link.path(), "row"),
        "row",
        &["v99", &tmp_link.path().to_string_lossy()],
    );
    assert!(
        fs::symlink_metadata(&v99_link)
            .expect("lstat v99")
            .file_type()
            .is_symlink()
    );
    assert!(tmp_link.path().join("current").exists());
    assert!(tmp_link.path().join("v1").exists());
}

// covers: Damaged file
#[test]
fn check_sfa_file_rejects_short_second_toc_entry_after_valid_first() {
    let tmp = TempDir::new("sfa-short-entry2");
    let tmp_str = tmp.path().to_string_lossy().into_owned();

    // count = 2, rest = 18 (entry 1 hdr) + 20 (entry 1 name) + 16 (short entry 2) = 54 bytes.
    // 2 * 18 == 36 <= 54 passes the pre-check, entry 1 parses cleanly, then 16 < 18 bytes remain.
    let mut toc = Vec::with_capacity(8 + 54);
    toc.extend_from_slice(b"TOC!");
    toc.extend_from_slice(&2u32.to_le_bytes());
    toc.extend_from_slice(&0u64.to_le_bytes());
    toc.extend_from_slice(&0u64.to_le_bytes());
    toc.extend_from_slice(&20u16.to_le_bytes());
    toc.extend_from_slice(&[b'a'; 20]);
    toc.extend_from_slice(&[0u8; 16]);
    assert_eq!(toc.len(), 62);

    let p = tmp.path().join("short_entry2.sfa");
    fs::write(&p, build_sfa_with_raw_toc(b"", &toc)).expect("write short entry 2");
    assert_damaged_only_table(
        check_sfa_file(&p, "row", DEFAULT_MAX_TOC_BYTES),
        "row",
        &[&tmp_str, "aaaaaaaaaaaaaaaaaaaa", "short_entry2.sfa"],
    );
}

#[test]
fn permission_errors_return_damaged_without_leaking_paths_or_bytes() {
    // read_dir error on tables/ (0o000: stat succeeds, read_dir fails with EACCES).
    {
        let tmp = TempDir::new("perm-readdir");
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        let tables_dir = tmp.path().join("tables");
        let secret_file = tables_dir.join(format!("{SECRET_NAME}.bin"));
        fs::write(&secret_file, SECRET_DATA).expect("write secret");
        let _guard = RestoreMode::set(&tables_dir, 0o000, 0o755);
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[
                SECRET_NAME,
                "SECRET_FILE_BYTES",
                &tmp.path().to_string_lossy(),
            ],
        );
    }

    // symlink_metadata error in scan_dir (0o400: read_dir succeeds, child lstat fails with EACCES).
    {
        let tmp = TempDir::new("perm-lstat");
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        let tables_dir = tmp.path().join("tables");
        fs::write(tables_dir.join("99"), SECRET_DATA).expect("write orphan 99");
        let _guard = RestoreMode::set(&tables_dir, 0o400, 0o755);
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &["99", "SECRET_FILE_BYTES", &tmp.path().to_string_lossy()],
        );
    }

    // File::open error on current (0o000: lstat succeeds with len 25, open fails with EACCES).
    {
        let tmp = TempDir::new("perm-open-current");
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        let current_path = tmp.path().join("current");
        let _guard = RestoreMode::set(&current_path, 0o000, 0o644);
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &[&tmp.path().to_string_lossy()],
        );
    }

    // File::open error on sfa file (0o000: lstat succeeds with len >= 38, open fails with EACCES).
    {
        let tmp = TempDir::new("perm-open-sfa");
        let sfa_path = tmp.path().join("unreadable.sfa");
        fs::write(&sfa_path, build_sfa(&[("data", SECRET_DATA)])).expect("write sfa");
        let _guard = RestoreMode::set(&sfa_path, 0o000, 0o644);
        assert_damaged_only_table(
            check_sfa_file(&sfa_path, "row", DEFAULT_MAX_TOC_BYTES),
            "row",
            &[
                "unreadable.sfa",
                "SECRET_FILE_BYTES",
                &tmp.path().to_string_lossy(),
            ],
        );
    }

    // fs::remove_file error on orphan table file (0o555: verification passes, unlink fails with EACCES).
    {
        let tmp = TempDir::new("perm-remove-orphan");
        let _ = write_healthy_tree(tmp.path(), 1, &[&[][..]]);
        let tables_dir = tmp.path().join("tables");
        let orphan_tbl = tables_dir.join("99");
        fs::write(&orphan_tbl, SECRET_DATA).expect("write orphan 99");
        let _guard = RestoreMode::set(&tables_dir, 0o555, 0o755);
        assert_damaged_only_table(
            check_and_clean_tree_dir(tmp.path(), "row"),
            "row",
            &["99", "SECRET_FILE_BYTES", &tmp.path().to_string_lossy()],
        );
        assert!(
            orphan_tbl.exists(),
            "orphan 99 must remain after failed unlink"
        );
    }
}
