//! Integration tests for piece 1.31: xxh3, wire codecs, `LaneOptions`, and `OsDisk`.

use lotaki_store::log::{
    BLOCK_BYTES, FORMAT_VERSION, GROUP_HEADER_BYTES, GROUP_MAGIC, GroupKind, GroupSpec,
    LANE_HEADER_BYTES, LANE_MAGIC, LOG_ENTRY_BYTES, LOG_HEADER_BYTES, LaneManifest, LogFileEntry,
    LogHeader, LogPoint, OLD_VERSION_MODE, REACHED_HEADER_BYTES, ReachedBlock, SKIP_RECORD_KIND,
    decode_group, decode_jump_payload, decode_lane_manifest, decode_log_header, decode_reached,
    encode_filling, encode_group, encode_jump_payload, encode_lane_manifest, encode_log_header,
    encode_reached, segment_filename,
};
use lotaki_store::{Disk, LaneOptions, Lsn, OpenMode, OsDisk, StoreError, xxh3};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TEST_DB_ID: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const TEST_LANE_ID: u32 = 3;
const TEST_SEED: u64 = 81_985_529_216_486_895;

fn vector_text(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/spec/cases/format")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn decode_hex(hex: &str) -> Vec<u8> {
    assert!(
        hex.len().is_multiple_of(2),
        "hex string has odd length: {}",
        hex.len()
    );
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        out.push((nibble(bytes[i]) << 4) | nibble(bytes[i + 1]));
    }
    out
}

fn nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => panic!("invalid hex byte: {b}"),
    }
}

fn json_string_field<'a>(json: &'a str, key: &str) -> &'a str {
    let needle = format!("\"{key}\"");
    let start = json
        .find(&needle)
        .unwrap_or_else(|| panic!("missing JSON key {key}"));
    let after_key = &json[start + needle.len()..];
    let colon = after_key.find(':').expect("missing ':' after JSON key");
    let rest = after_key[colon + 1..]
        .trim_start()
        .strip_prefix('"')
        .expect("expected string value in JSON");
    let end = rest.find('"').expect("unterminated JSON string");
    &rest[..end]
}

fn json_u64_field(json: &str, key: &str) -> u64 {
    let needle = format!("\"{key}\"");
    let start = json
        .find(&needle)
        .unwrap_or_else(|| panic!("missing JSON key {key}"));
    let after_key = &json[start + needle.len()..];
    let colon = after_key.find(':').expect("missing ':' after JSON key");
    let trimmed = after_key[colon + 1..].trim_start();
    let end = trimmed
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(trimmed.len());
    trimmed[..end]
        .parse::<u64>()
        .unwrap_or_else(|e| panic!("bad u64 for {key}: {e}"))
}

fn json_string_array<'a>(json: &'a str, key: &str) -> Vec<&'a str> {
    let needle = format!("\"{key}\"");
    let start = json
        .find(&needle)
        .unwrap_or_else(|| panic!("missing JSON key {key}"));
    let after_key = &json[start + needle.len()..];
    let open = after_key.find('[').expect("missing '[' for JSON array");
    let close = after_key[open..]
        .find(']')
        .expect("missing ']' for JSON array");
    extract_quoted_strings(&after_key[open + 1..open + close])
}

fn extract_quoted_strings(slice: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = slice;
    while let Some(open) = rest.find('"') {
        let after = &rest[open + 1..];
        let close = after.find('"').expect("unterminated JSON string");
        out.push(&after[..close]);
        rest = &after[close + 1..];
    }
    out
}

fn parse_xxh3_rows(json: &str) -> Vec<(usize, [u64; 4])> {
    let needle = "\"hashes\"";
    let start = json.find(needle).expect("missing hashes key");
    let after = &json[start + needle.len()..];
    let outer_open = after.find('[').expect("missing outer '['");
    let mut rest = &after[outer_open + 1..];
    let mut rows = Vec::new();
    while let Some(inner_open) = rest.find('[') {
        let inner_after = &rest[inner_open + 1..];
        let inner_close = inner_after.find(']').expect("missing inner ']'");
        let body = &inner_after[..inner_close];
        let comma = body.find(',').expect("missing comma after length");
        let len = body[..comma]
            .trim()
            .parse::<usize>()
            .expect("bad length integer");
        let hexes = extract_quoted_strings(&body[comma + 1..]);
        assert_eq!(hexes.len(), 4, "expected 4 hashes for length {len}");
        let mut expected = [0u64; 4];
        for (slot, hex) in expected.iter_mut().zip(hexes) {
            *slot = u64::from_str_radix(hex, 16).expect("bad hash hex");
        }
        rows.push((len, expected));
        rest = &inner_after[inner_close + 1..];
    }
    rows
}

fn parse_damaged_entries(json: &str) -> Vec<(String, String)> {
    let needle = "\"damaged\"";
    let start = json.find(needle).expect("missing damaged key");
    let after = &json[start + needle.len()..];
    let arr_open = after.find('[').expect("missing damaged '['");
    let arr_close = after[arr_open + 1..]
        .find(']')
        .expect("missing damaged ']'");
    let mut rest = &after[arr_open + 1..arr_open + 1 + arr_close];
    let mut entries = Vec::new();
    while let Some(obj_open) = rest.find('{') {
        let obj_after = &rest[obj_open + 1..];
        let obj_close = obj_after.find('}').expect("missing damaged '}'");
        let obj = &obj_after[..obj_close];
        let group = json_string_field(obj, "group").to_owned();
        let why = json_string_field(obj, "why").to_owned();
        entries.push((why, group));
        rest = &obj_after[obj_close + 1..];
    }
    entries
}

fn assert_damaged<T: std::fmt::Debug>(res: &Result<T, StoreError>, context: &str) {
    assert!(
        matches!(res, Err(StoreError::Damaged(_))),
        "expected StoreError::Damaged for {context}, got {res:?}"
    );
}

fn assert_io<T>(res: &Result<T, StoreError>, context: &str) {
    match res {
        Err(StoreError::Io(_)) => {}
        Err(other) => panic!("expected StoreError::Io for {context}, got Err({other:?})"),
        Ok(_) => panic!("expected StoreError::Io for {context}, got Ok(_)"),
    }
}

fn rehash_unseeded(bytes: &mut [u8], sum_offset: usize) {
    let sum = xxh3::hash64(&bytes[..sum_offset]);
    bytes[sum_offset..sum_offset + 8].copy_from_slice(&sum.to_le_bytes());
}

fn rehash_frame(frame: &mut [u8], seed: u64) {
    let body_hash = xxh3::hash64_with_seed(&frame[GROUP_HEADER_BYTES..], seed);
    let sum = xxh3::hash64_with_seed(&frame[..48], body_hash);
    frame[48..GROUP_HEADER_BYTES].copy_from_slice(&sum.to_le_bytes());
}

fn padded_block(prefix: &[u8]) -> [u8; BLOCK_BYTES] {
    let mut block = [0u8; BLOCK_BYTES];
    block[..prefix.len()].copy_from_slice(prefix);
    block
}

fn base_manifest() -> LaneManifest {
    LaneManifest {
        version: FORMAT_VERSION,
        lane_id: TEST_LANE_ID,
        db_id: TEST_DB_ID,
        timeline: 77,
        generation: 9,
        old_version_mode: OLD_VERSION_MODE,
        logs: vec![
            LogFileEntry {
                number: 6,
                first_lsn: Lsn(1),
                prev_lsn: Lsn(0),
                prev_hash: 0,
            },
            LogFileEntry {
                number: 7,
                first_lsn: Lsn(5_000),
                prev_lsn: Lsn(8),
                prev_hash: 99,
            },
        ],
    }
}

fn raw_manifest_bytes(manifest: &LaneManifest) -> Vec<u8> {
    let count = manifest.logs.len();
    let count_u32 = u32::try_from(count).expect("manifest entry count fits u32");
    let mut out = Vec::with_capacity(LANE_HEADER_BYTES + count * LOG_ENTRY_BYTES + 8);
    out.extend_from_slice(&LANE_MAGIC);
    out.extend_from_slice(&manifest.version.to_le_bytes());
    out.extend_from_slice(&manifest.lane_id.to_le_bytes());
    out.extend_from_slice(&manifest.db_id);
    out.extend_from_slice(&manifest.timeline.to_le_bytes());
    out.extend_from_slice(&manifest.generation.to_le_bytes());
    out.extend_from_slice(&manifest.old_version_mode.to_le_bytes());
    out.extend_from_slice(&count_u32.to_le_bytes());
    for entry in &manifest.logs {
        out.extend_from_slice(&entry.number.to_le_bytes());
        out.extend_from_slice(&entry.first_lsn.0.to_le_bytes());
        out.extend_from_slice(&entry.prev_lsn.0.to_le_bytes());
        out.extend_from_slice(&entry.prev_hash.to_le_bytes());
    }
    let sum = xxh3::hash64(&out);
    out.extend_from_slice(&sum.to_le_bytes());
    out
}

fn raw_frame_from_spec(kind_num: u32, spec: &GroupSpec<'_>) -> Vec<u8> {
    let len_u32 = u32::try_from(spec.contents.len()).expect("contents fit u32");
    let mut frame = Vec::with_capacity(GROUP_HEADER_BYTES + spec.contents.len());
    frame.extend_from_slice(&GROUP_MAGIC);
    frame.extend_from_slice(&len_u32.to_le_bytes());
    frame.extend_from_slice(&spec.first.0.to_le_bytes());
    frame.extend_from_slice(&spec.last.0.to_le_bytes());
    frame.extend_from_slice(&spec.flushed.0.to_le_bytes());
    frame.extend_from_slice(&spec.before.to_le_bytes());
    frame.extend_from_slice(&spec.lane_id.to_le_bytes());
    frame.extend_from_slice(&kind_num.to_le_bytes());
    frame.extend_from_slice(&0u64.to_le_bytes());
    frame.extend_from_slice(spec.contents);
    rehash_frame(&mut frame, spec.seed);
    frame
}

fn assert_group_invalid(kind_num: u32, spec: &GroupSpec<'_>, label: &str) {
    assert_damaged(&encode_group(spec), &format!("encode {label}"));
    let raw = raw_frame_from_spec(kind_num, spec);
    assert_damaged(
        &decode_group(&raw, spec.seed, spec.lane_id),
        &format!("decode {label}"),
    );
}

fn check_log_header_vectors(log_prefix: &[u8]) {
    assert_eq!(log_prefix.len(), LOG_HEADER_BYTES);
    let log_header = LogHeader {
        lane_id: TEST_LANE_ID,
        number: 7,
        db_id: TEST_DB_ID,
        seed: TEST_SEED,
    };
    let expected_log_block = padded_block(log_prefix);
    let encoded_log = encode_log_header(&log_header);
    assert_eq!(encoded_log, expected_log_block);
    let decoded_log = decode_log_header(&encoded_log).expect("valid log header decodes");
    assert_eq!(decoded_log, log_header);

    let mut bad = encoded_log;
    bad[0] ^= 0x01;
    rehash_unseeded(&mut bad, 48);
    assert_damaged(&decode_log_header(&bad), "log bad magic");

    for idx in [12usize, 13usize, 14usize, 15usize] {
        let mut bad = encoded_log;
        bad[idx] = 1;
        rehash_unseeded(&mut bad, 48);
        assert_damaged(
            &decode_log_header(&bad),
            &format!("log non-zero reserved byte {idx}"),
        );
    }

    let mut bad = encoded_log;
    bad[16..24].copy_from_slice(&0u64.to_le_bytes());
    rehash_unseeded(&mut bad, 48);
    assert_damaged(&decode_log_header(&bad), "log number == 0");

    for idx in [20usize, 48usize, 55usize] {
        let mut bad = encoded_log;
        bad[idx] ^= 0x80;
        assert_damaged(
            &decode_log_header(&bad),
            &format!("log bad checksum byte {idx}"),
        );
    }

    for idx in [56usize, BLOCK_BYTES - 1] {
        let mut bad = encoded_log;
        bad[idx] = 0x01;
        assert_damaged(
            &decode_log_header(&bad),
            &format!("log non-zero padding byte {idx}"),
        );
    }
}

fn check_lane_manifest_valid_cases(lane_vec: &[u8]) -> Vec<u8> {
    let manifest = base_manifest();
    let encoded_lane = encode_lane_manifest(&manifest).expect("valid manifest encodes");
    assert_eq!(encoded_lane, lane_vec);
    assert_eq!(
        decode_lane_manifest(&encoded_lane).expect("valid manifest decodes"),
        manifest
    );

    let valid_cases = [
        manifest_with_logs(vec![log_entry(1, Lsn::LIMIT, Lsn::LIMIT - 1, 42)]),
        manifest_with_logs(vec![log_entry(1, 1, 0, 0), log_entry(2, 10, 0, 0)]),
        manifest_with_logs(vec![log_entry(1, 1, 0, 0), log_entry(2, 10, 5, 11)]),
        manifest_with_logs(vec![log_entry(1, 5, 0, 0), log_entry(2, 5, 0, 0)]),
    ];
    for case in valid_cases {
        let bytes = encode_lane_manifest(&case).expect("boundary manifest encodes");
        assert_eq!(
            decode_lane_manifest(&bytes).expect("boundary manifest decodes"),
            case
        );
    }
    encoded_lane
}

fn check_lane_manifest_rejections(encoded_lane: &[u8]) {
    assert_damaged(&decode_lane_manifest(&[]), "lane empty");
    assert_damaged(&decode_lane_manifest(&encoded_lane[..63]), "lane < 64");
    assert_damaged(
        &decode_lane_manifest(&encoded_lane[..encoded_lane.len() - 1]),
        "lane 1 byte short",
    );
    let mut with_trailing = encoded_lane.to_vec();
    with_trailing.push(0);
    assert_damaged(&decode_lane_manifest(&with_trailing), "lane trailing byte");

    let mut huge_count = encoded_lane[..64].to_vec();
    huge_count[52..56].copy_from_slice(&u32::MAX.to_le_bytes());
    rehash_unseeded(&mut huge_count, 56);
    assert_damaged(&decode_lane_manifest(&huge_count), "lane count == u32::MAX");

    let mut bad_magic = encoded_lane.to_vec();
    bad_magic[0] ^= 0x01;
    let sum_off = bad_magic.len() - 8;
    rehash_unseeded(&mut bad_magic, sum_off);
    assert_damaged(&decode_lane_manifest(&bad_magic), "lane bad magic");

    for idx in [16usize, encoded_lane.len() - 1] {
        let mut bad_sum = encoded_lane.to_vec();
        bad_sum[idx] ^= 0x01;
        assert_damaged(
            &decode_lane_manifest(&bad_sum),
            &format!("lane bad checksum byte {idx}"),
        );
    }

    let invalid = invalid_manifest_cases();
    for (label, manifest) in invalid {
        assert_damaged(&encode_lane_manifest(&manifest), &format!("encode {label}"));
        let raw = raw_manifest_bytes(&manifest);
        assert_damaged(&decode_lane_manifest(&raw), &format!("decode {label}"));
    }
}

fn log_entry(number: u64, first_lsn: u64, prev_lsn: u64, prev_hash: u64) -> LogFileEntry {
    LogFileEntry {
        number,
        first_lsn: Lsn(first_lsn),
        prev_lsn: Lsn(prev_lsn),
        prev_hash,
    }
}

fn manifest_with_logs(logs: Vec<LogFileEntry>) -> LaneManifest {
    LaneManifest {
        logs,
        ..base_manifest()
    }
}

fn invalid_manifest_cases() -> Vec<(&'static str, LaneManifest)> {
    vec![
        (
            "version 1",
            LaneManifest {
                version: 1,
                ..base_manifest()
            },
        ),
        (
            "old_version_mode 0",
            LaneManifest {
                old_version_mode: 0,
                ..base_manifest()
            },
        ),
        (
            "old_version_mode 2",
            LaneManifest {
                old_version_mode: 2,
                ..base_manifest()
            },
        ),
        ("count 0", manifest_with_logs(Vec::new())),
        (
            "entry number 0",
            manifest_with_logs(vec![log_entry(0, 1, 0, 0)]),
        ),
        (
            "duplicate segment numbers",
            manifest_with_logs(vec![log_entry(6, 1, 0, 0), log_entry(6, 5_000, 8, 99)]),
        ),
        (
            "decreasing segment numbers",
            manifest_with_logs(vec![log_entry(7, 1, 0, 0), log_entry(6, 5_000, 8, 99)]),
        ),
        (
            "prev_lsn == first_lsn",
            manifest_with_logs(vec![log_entry(1, 5, 5, 1)]),
        ),
        (
            "prev_lsn > first_lsn",
            manifest_with_logs(vec![log_entry(1, 5, 6, 1)]),
        ),
        (
            "prev_lsn == Lsn::LIMIT",
            manifest_with_logs(vec![log_entry(1, Lsn::LIMIT + 1, Lsn::LIMIT, 1)]),
        ),
        (
            "first_lsn == Lsn::LIMIT + 1",
            manifest_with_logs(vec![log_entry(1, Lsn::LIMIT + 1, Lsn::LIMIT - 1, 1)]),
        ),
        (
            "prev_lsn == 0 with non-zero prev_hash",
            manifest_with_logs(vec![log_entry(1, 1, 0, 1)]),
        ),
        (
            "decreasing prev_lsn across entries",
            manifest_with_logs(vec![log_entry(1, 10, 5, 1), log_entry(2, 20, 4, 2)]),
        ),
        (
            "decreasing first_lsn across entries",
            manifest_with_logs(vec![log_entry(1, 100, 0, 0), log_entry(2, 5, 0, 0)]),
        ),
    ]
}

fn check_reached_vectors(reached_prefix: &[u8]) {
    assert_eq!(reached_prefix.len(), REACHED_HEADER_BYTES);
    let reached = ReachedBlock {
        version: FORMAT_VERSION,
        lane_id: TEST_LANE_ID,
        db_id: TEST_DB_ID,
        counter: 12,
        lsn: Lsn(7),
        group_hash: 1_124_462_347_264_648_335,
    };
    let expected_reached = padded_block(reached_prefix);
    let encoded_reached = encode_reached(&reached);
    assert_eq!(encoded_reached, expected_reached);
    assert_eq!(
        decode_reached(&encoded_reached).expect("valid reached decodes"),
        reached
    );

    let zero_reached = ReachedBlock {
        lsn: Lsn(0),
        group_hash: 0,
        ..reached
    };
    let zero_encoded = encode_reached(&zero_reached);
    assert_eq!(
        decode_reached(&zero_encoded).expect("zero reached decodes"),
        zero_reached
    );

    let mut bad = encoded_reached;
    bad[0] ^= 0x01;
    rehash_unseeded(&mut bad, 56);
    assert_damaged(&decode_reached(&bad), "reached bad magic");

    let mut bad = encoded_reached;
    bad[8..12].copy_from_slice(&1u32.to_le_bytes());
    rehash_unseeded(&mut bad, 56);
    assert_damaged(&decode_reached(&bad), "reached version 1");

    for idx in [20usize, 56usize, 63usize] {
        let mut bad = encoded_reached;
        bad[idx] ^= 0x01;
        assert_damaged(
            &decode_reached(&bad),
            &format!("reached bad checksum byte {idx}"),
        );
    }

    for idx in [64usize, BLOCK_BYTES - 1] {
        let mut bad = encoded_reached;
        bad[idx] = 1;
        assert_damaged(
            &decode_reached(&bad),
            &format!("reached non-zero padding byte {idx}"),
        );
    }

    let mut bad = encoded_reached;
    bad[40..48].copy_from_slice(&0u64.to_le_bytes());
    bad[48..56].copy_from_slice(&1u64.to_le_bytes());
    rehash_unseeded(&mut bad, 56);
    assert_damaged(&decode_reached(&bad), "reached lsn == 0 with non-zero hash");

    let max_valid_reached = ReachedBlock {
        lsn: Lsn(Lsn::LIMIT - 1),
        group_hash: 99,
        ..reached
    };
    let max_valid_encoded = encode_reached(&max_valid_reached);
    assert_eq!(
        decode_reached(&max_valid_encoded).expect("reached at LIMIT - 1 decodes"),
        max_valid_reached
    );

    for (label, bad_lsn) in [
        ("reached lsn == Lsn::LIMIT", Lsn::LIMIT),
        ("reached lsn == u64::MAX", u64::MAX),
    ] {
        let mut bad = encoded_reached;
        bad[40..48].copy_from_slice(&bad_lsn.to_le_bytes());
        bad[48..56].copy_from_slice(&99u64.to_le_bytes());
        rehash_unseeded(&mut bad, 56);
        assert_damaged(&decode_reached(&bad), label);
    }
}

fn group_spec(
    kind: GroupKind,
    first: u64,
    last: u64,
    flushed: u64,
    contents: &[u8],
) -> GroupSpec<'_> {
    GroupSpec {
        kind,
        first: Lsn(first),
        last: Lsn(last),
        flushed: Lsn(flushed),
        before: 0,
        lane_id: TEST_LANE_ID,
        seed: TEST_SEED,
        contents,
    }
}

fn check_filling_and_quiet_boundaries() {
    let at_limit_fill = GroupSpec {
        before: 7,
        ..group_spec(
            GroupKind::Filling,
            Lsn::LIMIT,
            Lsn::LIMIT - 1,
            Lsn::LIMIT - 1,
            &[0u8; 16],
        )
    };
    let (fill_bytes, fill_hash) = encode_group(&at_limit_fill).expect("filling at limit encodes");
    let fill_frame = decode_group(&fill_bytes, TEST_SEED, TEST_LANE_ID).expect("decodes");
    assert_eq!(fill_frame.first, Lsn(Lsn::LIMIT));
    assert_eq!(fill_frame.last, Lsn(Lsn::LIMIT - 1));
    assert_eq!(fill_frame.hash, fill_hash);

    let quiet_payload = vec![0u8; BLOCK_BYTES - GROUP_HEADER_BYTES];
    let at_limit_quiet = GroupSpec {
        before: 7,
        ..group_spec(
            GroupKind::Quiet,
            Lsn::LIMIT,
            Lsn::LIMIT - 1,
            Lsn::LIMIT - 1,
            &quiet_payload,
        )
    };
    let (quiet_bytes, quiet_hash) = encode_group(&at_limit_quiet).expect("quiet at limit encodes");
    assert_eq!(quiet_bytes.len(), BLOCK_BYTES);
    let quiet_frame = decode_group(&quiet_bytes, TEST_SEED, TEST_LANE_ID).expect("decodes");
    assert_eq!(quiet_frame.kind, GroupKind::Quiet);
    assert_eq!(quiet_frame.first, Lsn(Lsn::LIMIT));
    assert_eq!(quiet_frame.last, Lsn(Lsn::LIMIT - 1));
    assert_eq!(quiet_frame.flushed, Lsn(Lsn::LIMIT - 1));
    assert_eq!(quiet_frame.hash, quiet_hash);
    assert_eq!(quiet_frame.wire_len, BLOCK_BYTES);

    for (kind, kind_num, payload_len) in [
        (GroupKind::Filling, 2u32, 16usize),
        (GroupKind::Quiet, 3u32, BLOCK_BYTES - GROUP_HEADER_BYTES),
    ] {
        let zeros = vec![0u8; payload_len];
        for (label, first, last, flushed) in [
            ("first == last", 5u64, 5u64, 4u64),
            ("first == last + 2", 7, 5, 5),
            ("last == u64::MAX", u64::MAX, u64::MAX, 0),
            ("first > Lsn::LIMIT", Lsn::LIMIT + 1, Lsn::LIMIT, Lsn::LIMIT),
            ("flushed == first", 6, 5, 6),
            ("flushed > first", 6, 5, 7),
        ] {
            let spec = group_spec(kind, first, last, flushed, &zeros);
            assert_group_invalid(kind_num, &spec, &format!("{kind:?} {label}"));
        }

        for bad_idx in [0usize, payload_len - 1] {
            let mut dirty = zeros.clone();
            dirty[bad_idx] = 1;
            let spec = group_spec(kind, 6, 5, 5, &dirty);
            assert_group_invalid(kind_num, &spec, &format!("{kind:?} dirty byte {bad_idx}"));
        }
    }

    for bad_len in [4_039usize, 4_041usize] {
        let zeros = vec![0u8; bad_len];
        assert_group_invalid(
            3,
            &group_spec(GroupKind::Quiet, 6, 5, 5, &zeros),
            &format!("quiet len {bad_len}"),
        );
    }

    assert_group_invalid(
        3,
        &group_spec(GroupKind::Quiet, 6, 5, 4, &quiet_payload),
        "quiet flushed != last",
    );
}

fn check_encode_filling_offsets() {
    for (offset, expected_len) in [
        (0u64, 4_096usize),
        (4_096, 4_096),
        (4_040, 56),
        (4_041, 4_151),
        (4_095, 4_097),
        (100, 3_996),
        (4_200, 3_992),
    ] {
        let (bytes, hash) = encode_filling(offset, Lsn(5), Lsn(4), 12, TEST_LANE_ID, TEST_SEED)
            .unwrap_or_else(|e| panic!("encode_filling failed at offset {offset}: {e}"));
        assert_eq!(
            (offset + u64::try_from(expected_len).expect("len fits u64")) % 4_096,
            0,
            "offset {offset} aligned"
        );
        assert_eq!(bytes.len(), expected_len, "offset {offset} wire_len");
        let frame = decode_group(&bytes, TEST_SEED, TEST_LANE_ID).expect("filling decodes");
        assert_eq!(frame.kind, GroupKind::Filling);
        assert_eq!(frame.first, Lsn(6));
        assert_eq!(frame.last, Lsn(5));
        assert_eq!(frame.flushed, Lsn(4));
        assert_eq!(frame.before, 12);
        assert_eq!(frame.lane_id, TEST_LANE_ID);
        assert_eq!(frame.hash, hash);
        assert_eq!(frame.wire_len, expected_len);
        assert!(frame.contents.iter().all(|b| *b == 0));
    }

    let (zero_bytes, _) =
        encode_filling(0, Lsn(0), Lsn(0), 0, TEST_LANE_ID, TEST_SEED).expect("filling at 0");
    let zero_frame = decode_group(&zero_bytes, TEST_SEED, TEST_LANE_ID).expect("filling 0 decodes");
    assert_eq!((zero_frame.first, zero_frame.last), (Lsn(1), Lsn(0)));

    assert_damaged(
        &encode_filling(0, Lsn(Lsn::LIMIT), Lsn(0), 0, TEST_LANE_ID, TEST_SEED),
        "encode_filling last == Lsn::LIMIT",
    );
    assert_damaged(
        &encode_filling(0, Lsn(u64::MAX), Lsn(0), 0, TEST_LANE_ID, TEST_SEED),
        "encode_filling last == u64::MAX",
    );
    assert_damaged(
        &encode_filling(0, Lsn(5), Lsn(6), 0, TEST_LANE_ID, TEST_SEED),
        "encode_filling flushed == last + 1",
    );
}

const BAD_JUMPS: &[(&str, u64, &[u8])] = &[
    ("from == target", 5, &[SKIP_RECORD_KIND, 1, 5]),
    ("from > target", 6, &[SKIP_RECORD_KIND, 1, 5]),
    (
        "target == Lsn::LIMIT",
        5,
        &[
            SKIP_RECORD_KIND,
            7,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x40,
        ],
    ),
    ("wrong tag 26", 1, &[26, 1, 5]),
    ("wrong tag 28", 1, &[28, 1, 5]),
    ("empty", 1, &[]),
    ("len == 0", 1, &[SKIP_RECORD_KIND, 0]),
    ("target == 0", 1, &[SKIP_RECORD_KIND, 1, 0]),
    ("truncated len", 1, &[SKIP_RECORD_KIND]),
    ("truncated payload", 1, &[SKIP_RECORD_KIND, 2, 0x05]),
    ("non-minimal len", 1, &[SKIP_RECORD_KIND, 0x81, 0x00, 0x05]),
    ("non-minimal target", 1, &[SKIP_RECORD_KIND, 2, 0x85, 0x00]),
    (
        "10-byte non-minimal at shift 63",
        1,
        &[
            SKIP_RECORD_KIND,
            10,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x00,
        ],
    ),
    (
        "10-byte u64::MAX at shift 63",
        1,
        &[
            SKIP_RECORD_KIND,
            10,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0x01,
        ],
    ),
    (
        "10-byte continuation at shift 63",
        1,
        &[
            SKIP_RECORD_KIND,
            10,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
        ],
    ),
    (
        "overlong varint",
        1,
        &[
            SKIP_RECORD_KIND,
            10,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x02,
        ],
    ),
    (
        "trailing byte after varint",
        1,
        &[SKIP_RECORD_KIND, 2, 0x05, 0x00],
    ),
    (
        "trailing byte after frame payload",
        1,
        &[SKIP_RECORD_KIND, 1, 0x05, 0x00],
    ),
    ("unterminated varint", 1, &[SKIP_RECORD_KIND, 1, 0x80]),
];

fn check_bad_jump_payloads() {
    for &(label, from, bytes) in BAD_JUMPS {
        assert_damaged(&decode_jump_payload(Lsn(from), bytes), label);
    }
}

fn check_jump_boundaries() {
    for (from, target) in [
        (1u64, 2u64),
        (8, 5_000),
        (1, 127),
        (1, 128),
        (Lsn::LIMIT - 2, Lsn::LIMIT - 1),
    ] {
        let encoded = encode_jump_payload(Lsn(from), Lsn(target)).expect("jump encodes");
        let decoded = decode_jump_payload(Lsn(from), &encoded).expect("jump decodes");
        assert_eq!(decoded, Lsn(target));
    }

    for (from, target) in [(5u64, 5u64), (6, 5), (5, Lsn::LIMIT), (5, u64::MAX)] {
        assert_damaged(
            &encode_jump_payload(Lsn(from), Lsn(target)),
            &format!("encode_jump_payload({from}, {target})"),
        );
    }

    check_bad_jump_payloads();

    let jump_payload = [SKIP_RECORD_KIND, 1, 10];
    assert_group_invalid(
        1,
        &group_spec(GroupKind::Transactions, 8, 9, 7, &jump_payload),
        "jump with first != last",
    );
    let jump_plus_record = [SKIP_RECORD_KIND, 1, 10, 1, 0];
    assert_group_invalid(
        1,
        &group_spec(GroupKind::Transactions, 8, 8, 7, &jump_plus_record),
        "jump followed by another record",
    );
}

fn check_transaction_boundaries() {
    let valid_tx = [1u8, 2, 3, 4];
    for (label, first, last, flushed, contents) in [
        ("empty payload", 1u64, 1u64, 0u64, &[][..]),
        ("first == 0", 0, 1, 0, &valid_tx),
        ("first > last", 5, 4, 3, &valid_tx),
        ("last == Lsn::LIMIT", 1, Lsn::LIMIT, 0, &valid_tx),
        ("flushed == first", 5, 5, 5, &valid_tx),
        ("flushed > first", 5, 5, 6, &valid_tx),
    ] {
        assert_group_invalid(
            1,
            &group_spec(GroupKind::Transactions, first, last, flushed, contents),
            &format!("tx {label}"),
        );
    }

    let valid_spec = group_spec(GroupKind::Transactions, 1, 1, 0, &valid_tx);
    let valid_raw = raw_frame_from_spec(1, &valid_spec);
    assert_damaged(
        &decode_group(&valid_raw, TEST_SEED, TEST_LANE_ID + 1),
        "wrong lane_id",
    );

    let mut bad_magic = valid_raw.clone();
    bad_magic[0] ^= 0x01;
    rehash_frame(&mut bad_magic, TEST_SEED);
    assert_damaged(
        &decode_group(&bad_magic, TEST_SEED, TEST_LANE_ID),
        "bad magic",
    );

    for bad_kind in [0u32, 4u32] {
        let raw = raw_frame_from_spec(bad_kind, &valid_spec);
        assert_damaged(
            &decode_group(&raw, TEST_SEED, TEST_LANE_ID),
            &format!("bad kind {bad_kind}"),
        );
    }

    assert_damaged(
        &decode_group(
            &valid_raw[..GROUP_HEADER_BYTES - 1],
            TEST_SEED,
            TEST_LANE_ID,
        ),
        "truncated frame < 56",
    );
    assert_damaged(
        &decode_group(&valid_raw[..valid_raw.len() - 1], TEST_SEED, TEST_LANE_ID),
        "declared len > remaining",
    );

    let mut huge_len = valid_raw[..GROUP_HEADER_BYTES].to_vec();
    huge_len[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_damaged(
        &decode_group(&huge_len, TEST_SEED, TEST_LANE_ID),
        "forged len == u32::MAX",
    );

    for flip_idx in [10usize, 48usize, GROUP_HEADER_BYTES] {
        let mut flipped = valid_raw.clone();
        flipped[flip_idx] ^= 0x01;
        assert_damaged(
            &decode_group(&flipped, TEST_SEED, TEST_LANE_ID),
            &format!("tx checksum mismatch byte {flip_idx}"),
        );
    }
}

fn check_filename_and_options() {
    assert_eq!(segment_filename(0), "0000000000.log");
    assert_eq!(segment_filename(1), "0000000001.log");
    assert_eq!(segment_filename(42), "0000000042.log");
    assert_eq!(segment_filename(9_999_999_999), "9999999999.log");
    assert_eq!(segment_filename(10_000_000_000), "10000000000.log");

    let defaults = LaneOptions::default();
    assert_eq!(defaults.max_segment_bytes, 64 * 1024 * 1024);
    assert_eq!(defaults.max_group_bytes, 64 * 1024 * 1024);
    assert_eq!(defaults.reach_interval, Duration::from_secs(1));
    assert_eq!(defaults.spare_bytes, 64 * 1024 * 1024);
    defaults.validate().expect("default options valid");

    let minimums = LaneOptions {
        max_segment_bytes: 4_096,
        max_group_bytes: 57,
        reach_interval: Duration::from_nanos(1),
        spare_bytes: 0,
        ..defaults
    };
    minimums.validate().expect("minimum options valid");

    let expected_err = Err(StoreError::Io("invalid lane options".to_owned()));
    assert_eq!(
        LaneOptions {
            max_segment_bytes: 4_095,
            ..minimums
        }
        .validate(),
        expected_err
    );
    assert_eq!(
        LaneOptions {
            max_group_bytes: 56,
            ..minimums
        }
        .validate(),
        expected_err
    );
    assert_eq!(
        LaneOptions {
            reach_interval: Duration::ZERO,
            ..minimums
        }
        .validate(),
        expected_err
    );
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "lotaki_test_1_31_{label}_{}_{}_{id}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn check_os_disk_files(disk: &OsDisk, dir: &Path) -> PathBuf {
    let file_path = dir.join("alpha.bin");
    let f = disk
        .open_file(&file_path, OpenMode::CreateNew)
        .expect("CreateNew succeeds");
    assert_io(
        &disk.open_file(&file_path, OpenMode::CreateNew),
        "CreateNew on existing file",
    );

    f.write_all_at(0, b"hello world").expect("write_all_at");
    assert_eq!(f.file_len().expect("file_len"), 11);
    f.write_all_at(6, b"WORLD").expect("positional overwrite");
    let mut buf = [0u8; 11];
    f.read_exact_at(0, &mut buf).expect("read_exact_at");
    assert_eq!(&buf, b"hello WORLD");

    let mut too_long = [0u8; 12];
    assert_io(&f.read_exact_at(0, &mut too_long), "read_exact_at past EOF");

    f.set_len(20).expect("set_len grow");
    assert_eq!(f.file_len().expect("file_len after grow"), 20);
    f.set_len(5).expect("set_len shrink");
    assert_eq!(f.file_len().expect("file_len after shrink"), 5);
    f.sync_data().expect("sync_data");
    f.sync_all().expect("sync_all");

    let reopened = disk
        .open_file(&file_path, OpenMode::OpenOrCreate)
        .expect("OpenOrCreate existing");
    assert_eq!(reopened.file_len().expect("len preserved"), 5);
    let mut head = [0u8; 5];
    reopened
        .read_exact_at(0, &mut head)
        .expect("read preserved");
    assert_eq!(&head, b"hello");

    let ooc = disk
        .open_file(&dir.join("ooc.bin"), OpenMode::OpenOrCreate)
        .expect("OpenOrCreate missing");
    assert_eq!(ooc.file_len().expect("new file len"), 0);
    ooc.write_all_at(0, b"ooc").expect("OpenOrCreate writes");
    let mut ooc_buf = [0u8; 3];
    ooc.read_exact_at(0, &mut ooc_buf)
        .expect("OpenOrCreate reads");
    assert_eq!(&ooc_buf, b"ooc");

    let missing = dir.join("missing.bin");
    assert_io(
        &disk.open_file(&missing, OpenMode::ReadWrite),
        "ReadWrite missing",
    );
    let rw = disk
        .open_file(&file_path, OpenMode::ReadWrite)
        .expect("ReadWrite existing");
    rw.write_all_at(0, b"HELLO").expect("ReadWrite writes");

    assert_io(&disk.open_file(&missing, OpenMode::Read), "Read missing");
    let ro = disk
        .open_file(&file_path, OpenMode::Read)
        .expect("Read existing");
    ro.read_exact_at(0, &mut head).expect("Read reads");
    assert_eq!(&head, b"HELLO");
    assert_io(&ro.write_all_at(0, b"x"), "write on Read handle");
    assert_io(&ro.set_len(1), "set_len on Read handle");

    let trunc = disk
        .open_file(&file_path, OpenMode::CreateTruncate)
        .expect("CreateTruncate existing");
    assert_eq!(trunc.file_len().expect("truncated to 0"), 0);
    trunc
        .write_all_at(0, b"fresh")
        .expect("CreateTruncate writes");
    let mut trunc_buf = [0u8; 5];
    trunc
        .read_exact_at(0, &mut trunc_buf)
        .expect("CreateTruncate reads");
    assert_eq!(&trunc_buf, b"fresh");
    let _ = disk
        .open_file(&dir.join("trunc.bin"), OpenMode::CreateTruncate)
        .expect("CreateTruncate missing");

    let lock_path = dir.join("lane.lock");
    let lock1 = disk
        .open_file(&lock_path, OpenMode::OpenOrCreate)
        .expect("open lock 1");
    let lock2 = disk
        .open_file(&lock_path, OpenMode::OpenOrCreate)
        .expect("open lock 2");
    lock1.try_lock_exclusive().expect("first lock succeeds");
    assert_io(&lock2.try_lock_exclusive(), "second lock contends");
    drop(lock1);
    lock2
        .try_lock_exclusive()
        .expect("lock succeeds after holder drops");
    drop(lock2);

    file_path
}

fn check_os_disk_dirs_and_entropy(disk: &OsDisk, dir: &Path, file_path: &Path) {
    let missing = dir.join("missing.bin");
    let trunc_new = dir.join("trunc.bin");
    let sub = dir.join("a/b");
    disk.create_dir_all(&sub).expect("create_dir_all");
    assert_io(
        &disk.create_dir_all(&file_path.join("child")),
        "create_dir_all under regular file",
    );

    let entries = disk.read_dir(dir).expect("read_dir");
    assert!(entries.contains(&"alpha.bin".to_owned()));
    assert!(entries.contains(&"a".to_owned()));
    assert_io(&disk.read_dir(&dir.join("nope")), "read_dir missing");

    let moved = dir.join("moved.bin");
    disk.rename(&trunc_new, &moved).expect("rename");
    assert!(disk.exists(&moved).expect("exists moved"));
    assert!(!disk.exists(&trunc_new).expect("old path gone"));
    assert_io(&disk.rename(&missing, &moved), "rename missing src");

    let unlink_path = dir.join("unlinked.bin");
    let keep = disk
        .open_file(&unlink_path, OpenMode::CreateNew)
        .expect("create unlinked.bin");
    keep.write_all_at(0, b"still readable").expect("write");
    disk.remove_file(&unlink_path).expect("remove_file");
    assert!(!disk.exists(&unlink_path).expect("unlinked path gone"));
    let mut still = [0u8; 14];
    keep.read_exact_at(0, &mut still)
        .expect("open handle readable after unlink");
    assert_eq!(&still, b"still readable");
    assert_io(&disk.remove_file(&unlink_path), "remove_file missing");

    let a_dir = dir.join("a");
    disk.remove_dir_all(&a_dir).expect("remove_dir_all");
    assert!(!disk.exists(&a_dir).expect("removed dir gone"));
    assert_io(&disk.remove_dir_all(&a_dir), "remove_dir_all missing");

    assert_io(&disk.exists(Path::new("bad\0name")), "exists with NUL");

    disk.sync_dir(dir).expect("sync_dir normal");
    disk.sync_dir(Path::new("")).expect("sync_dir empty path");
    assert_io(&disk.sync_dir(&dir.join("nope")), "sync_dir missing");

    let s1 = disk.random_seed().expect("random_seed 1");
    let s2 = disk.random_seed().expect("random_seed 2");
    assert_ne!(s1, s2, "consecutive random seeds must differ");
    let _ = OsDisk::default()
        .random_seed()
        .expect("default OsDisk random_seed");

    let missing_entropy = OsDisk::with_entropy_path(dir.join("no_entropy"));
    assert_io(&missing_entropy.random_seed(), "missing entropy path");

    let short_path = dir.join("short_entropy");
    fs::write(&short_path, [1u8, 2, 3, 4, 5, 6, 7]).expect("write short entropy");
    assert_io(
        &OsDisk::with_entropy_path(&short_path).random_seed(),
        "short 7-byte entropy file",
    );

    let exact_path = dir.join("exact_entropy");
    let exact_bytes = [0x11u8, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
    fs::write(&exact_path, exact_bytes).expect("write exact entropy");
    assert_eq!(
        OsDisk::with_entropy_path(&exact_path)
            .random_seed()
            .expect("exact 8-byte entropy"),
        u64::from_le_bytes(exact_bytes)
    );
}

#[test]
fn xxh3_vectors() {
    let text = vector_text("xxh3.json");
    let seed_strs = json_string_array(&text, "seeds");
    assert_eq!(seed_strs.len(), 4);
    let mut seeds = [0u64; 4];
    for (slot, s) in seeds.iter_mut().zip(seed_strs) {
        *slot = s.parse::<u64>().expect("valid seed u64");
    }

    let rows = parse_xxh3_rows(&text);
    assert_eq!(rows.len(), 397, "expected all 397 xxh3 test lengths");

    let max_len = rows.iter().map(|(len, _)| *len).max().expect("non-empty");
    let data: Vec<u8> = (0..max_len)
        .map(|i| {
            let v = i.wrapping_mul(167).wrapping_add(i >> 8).wrapping_add(13);
            u8::try_from(v & 0xFF).expect("masked byte fits u8")
        })
        .collect();

    for (len, expected) in rows {
        let slice = &data[..len];
        for (seed, want) in seeds.into_iter().zip(expected) {
            let got = xxh3::hash64_with_seed(slice, seed);
            assert_eq!(
                got, want,
                "xxh3::hash64_with_seed mismatch for len={len}, seed={seed}: got {got:016x}, want {want:016x}"
            );
            if seed == 0 {
                let got_unseeded = xxh3::hash64(slice);
                assert_eq!(
                    got_unseeded, want,
                    "xxh3::hash64 mismatch for len={len}: got {got_unseeded:016x}, want {want:016x}"
                );
            }
        }
    }
}

#[test]
fn files_vectors() {
    let text = vector_text("files.json");
    let log_prefix = decode_hex(json_string_field(&text, "log"));
    let lane_vec = decode_hex(json_string_field(&text, "lane"));
    let reached_prefix = decode_hex(json_string_field(&text, "reached"));

    check_log_header_vectors(&log_prefix);
    let encoded_lane = check_lane_manifest_valid_cases(&lane_vec);
    check_lane_manifest_rejections(&encoded_lane);
    check_reached_vectors(&reached_prefix);
}

fn check_group_damaged_vectors(text: &str, seed: u64, lane_id: u32) {
    let entries = parse_damaged_entries(text);
    for wanted in [
        "cut off",
        "with the random number of another file",
        "it says that more was flushed than there was",
        "a jump that goes back",
        "a jump past the limit",
    ] {
        let (_, hex) = entries
            .iter()
            .find(|(why, _)| why == wanted)
            .unwrap_or_else(|| panic!("missing damaged vector: {wanted}"));
        let bytes = decode_hex(hex);
        assert_damaged(&decode_group(&bytes, seed, lane_id), wanted);
    }
}

fn check_group_frame_roundtrip(
    label: &str,
    encoded: &[u8],
    expected: &[u8],
    got_hash: u64,
    want_hash: u64,
    seed: u64,
    lane_id: u32,
) {
    assert_eq!(encoded, expected, "{label} encoded bytes");
    assert_eq!(got_hash, want_hash, "{label} hash");
    let frame =
        decode_group(encoded, seed, lane_id).unwrap_or_else(|e| panic!("{label} decodes: {e}"));
    assert_eq!(frame.hash, want_hash, "{label} decoded hash");
    assert_eq!(frame.lane_id, lane_id, "{label} decoded lane_id");
    assert_eq!(frame.wire_len, expected.len(), "{label} wire_len");
}

#[test]
fn group_framing_vectors() {
    let text = vector_text("groups.json");
    let seed = json_string_field(&text, "seed")
        .parse::<u64>()
        .expect("valid seed");
    let lane_id = u32::try_from(json_u64_field(&text, "lane")).expect("lane fits u32");
    assert_eq!(seed, TEST_SEED);
    assert_eq!(lane_id, TEST_LANE_ID);

    let group_vec = decode_hex(json_string_field(&text, "group"));
    let contents_vec = decode_hex(json_string_field(&text, "contents"));
    let filling_vec = decode_hex(json_string_field(&text, "filling"));
    let jump_vec = decode_hex(json_string_field(&text, "jump"));

    let tx_spec = GroupSpec {
        before: 99,
        ..group_spec(GroupKind::Transactions, 6, 7, 5, &contents_vec)
    };
    let (encoded_group, group_hash) = encode_group(&tx_spec).expect("group encodes");
    check_group_frame_roundtrip(
        "group",
        &encoded_group,
        &group_vec,
        group_hash,
        1_124_462_347_264_648_335,
        seed,
        lane_id,
    );
    let dg = decode_group(&encoded_group, seed, lane_id).expect("group decodes");
    assert_eq!(
        (dg.kind, dg.first, dg.last, dg.flushed, dg.before),
        (GroupKind::Transactions, Lsn(6), Lsn(7), Lsn(5), 99)
    );
    assert_eq!(dg.contents, contents_vec.as_slice());

    let mut with_tail = encoded_group.clone();
    with_tail.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
    let prefix = decode_group(&with_tail, seed, lane_id).expect("prefix frame decodes");
    assert_eq!(
        (prefix.wire_len, prefix.contents),
        (group_vec.len(), contents_vec.as_slice())
    );

    let group_len = u64::try_from(group_vec.len()).expect("len fits u64");
    let (encoded_filling, filling_hash) =
        encode_filling(group_len, Lsn(7), Lsn(5), group_hash, lane_id, seed)
            .expect("filling encodes");
    check_group_frame_roundtrip(
        "filling",
        &encoded_filling,
        &filling_vec,
        filling_hash,
        11_892_294_041_612_303_328,
        seed,
        lane_id,
    );
    let df = decode_group(&encoded_filling, seed, lane_id).expect("filling decodes");
    assert_eq!(
        (df.kind, df.first, df.last, df.flushed, df.before),
        (GroupKind::Filling, Lsn(8), Lsn(7), Lsn(5), group_hash)
    );
    assert!(df.contents.iter().all(|b| *b == 0));

    let jump_payload = encode_jump_payload(Lsn(8), Lsn(5_000)).expect("jump payload encodes");
    assert_eq!(jump_payload, vec![SKIP_RECORD_KIND, 2, 0x88, 0x27]);
    assert_eq!(
        decode_jump_payload(Lsn(8), &jump_payload).expect("jump decodes"),
        Lsn(5_000)
    );
    let jump_spec = GroupSpec {
        before: group_hash,
        ..group_spec(GroupKind::Transactions, 8, 8, 7, &jump_payload)
    };
    let (encoded_jump, jump_hash) = encode_group(&jump_spec).expect("jump frame encodes");
    check_group_frame_roundtrip(
        "jump",
        &encoded_jump,
        &jump_vec,
        jump_hash,
        11_715_727_664_679_598_570,
        seed,
        lane_id,
    );
    let dj = decode_group(&encoded_jump, seed, lane_id).expect("jump decodes");
    assert_eq!(
        (dj.kind, dj.first, dj.last, dj.flushed, dj.before),
        (GroupKind::Transactions, Lsn(8), Lsn(8), Lsn(7), group_hash)
    );
    assert_eq!(dj.contents, jump_payload.as_slice());

    check_group_damaged_vectors(&text, seed, lane_id);
}

#[test]
fn codec_boundaries() {
    assert_eq!(LogPoint::default(), LogPoint::ZERO);
    assert_eq!(LogPoint::ZERO.lsn, Lsn(0));
    assert_eq!(LogPoint::ZERO.hash, 0);

    check_filling_and_quiet_boundaries();
    check_encode_filling_offsets();
    check_jump_boundaries();
    check_transaction_boundaries();
    check_filename_and_options();
}

#[test]
fn seed_hidden_in_debug() {
    let seed: u64 = 0x1234_5678_9abc_def0;
    let seed_dec = seed.to_string();
    let seed_hex = format!("{seed:x}");

    let header = LogHeader {
        lane_id: TEST_LANE_ID,
        number: 7,
        db_id: TEST_DB_ID,
        seed,
    };
    let header_dbg = format!("{header:?}");
    assert!(
        header_dbg.contains("<hidden>"),
        "LogHeader Debug: {header_dbg}"
    );
    assert!(!header_dbg.contains(&seed_dec), "seed leaked in decimal");
    assert!(!header_dbg.contains(&seed_hex), "seed leaked in hex");

    let spec = GroupSpec {
        kind: GroupKind::Transactions,
        first: Lsn(1),
        last: Lsn(1),
        flushed: Lsn(0),
        before: 0,
        lane_id: TEST_LANE_ID,
        seed,
        contents: &[1, 2, 3],
    };
    let spec_dbg = format!("{spec:?}");
    assert!(spec_dbg.contains("<hidden>"), "GroupSpec Debug: {spec_dbg}");
    assert!(!spec_dbg.contains(&seed_dec), "seed leaked in decimal");
    assert!(!spec_dbg.contains(&seed_hex), "seed leaked in hex");

    let empty_spec = GroupSpec {
        contents: &[],
        ..spec
    };
    let encode_err = encode_group(&empty_spec).expect_err("empty contents must fail");
    let encode_msg = format!("{encode_err} {encode_err:?}");
    assert!(
        !encode_msg.contains(&seed_dec),
        "seed leaked in encode error"
    );
    assert!(
        !encode_msg.contains(&seed_hex),
        "seed leaked in encode error"
    );

    let (encoded, _) = encode_group(&spec).expect("valid group encodes");
    let decode_err = decode_group(&encoded, seed ^ 1, TEST_LANE_ID).expect_err("wrong seed fails");
    let decode_msg = format!("{decode_err} {decode_err:?}");
    assert!(
        !decode_msg.contains(&seed_dec),
        "seed leaked in decode error"
    );
    assert!(
        !decode_msg.contains(&seed_hex),
        "seed leaked in decode error"
    );

    let mut bad_hdr = encode_log_header(&header);
    bad_hdr[48] ^= 0x01;
    let hdr_err = decode_log_header(&bad_hdr).expect_err("bad checksum fails");
    let hdr_msg = format!("{hdr_err} {hdr_err:?}");
    assert!(!hdr_msg.contains(&seed_dec), "seed leaked in header error");
    assert!(!hdr_msg.contains(&seed_hex), "seed leaked in header error");
}

#[test]
fn os_disk_ops() {
    let dir = TempDir::new("os_disk");
    let disk = OsDisk::new();
    let file_path = check_os_disk_files(&disk, dir.path());
    check_os_disk_dirs_and_entropy(&disk, dir.path(), &file_path);
}
