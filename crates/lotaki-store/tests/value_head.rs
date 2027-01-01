//! Integration tests for `lotaki_store::value` and `lotaki_store::xxh3` (128-bit).

use lotaki_store::key::table_number;
use lotaki_store::value::{
    AT_TREE_NO, POINT_KEY, decode_at_payload, decode_point, decode_value, encode_at_payload,
    encode_point, encode_value,
};
use lotaki_store::{Kind, Lsn, StoreError, Table, xxh3};
use std::fs;
use std::path::PathBuf;

const TREE_NAMES: [(u8, &str); 12] = [
    (1, "meta"),
    (2, "row"),
    (3, "unique"),
    (4, "index"),
    (5, "link"),
    (6, "plugin"),
    (7, "block"),
    (8, "past"),
    (9, "past_order"),
    (10, "at"),
    (11, "brought"),
    (12, "once"),
];

const SECRET_KEY_MARKER: &[u8] = b"SECRET_KEY_MARKER";
const SECRET_VAL_MARKER: &[u8] = b"SECRET_VAL_MARKER";

// ---------------------------------------------------------------------------
// Minimal in-test JSON parser and hex helpers (no external crates)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum RawJson {
    Null,
    Num(u64),
    Str(String),
    Array(Vec<RawJson>),
    Object(Vec<(String, RawJson)>),
}

impl RawJson {
    fn as_str(&self) -> &str {
        match self {
            Self::Str(s) => s,
            other => panic!("expected JSON string, got {other:?}"),
        }
    }

    fn as_u64(&self) -> u64 {
        match self {
            Self::Num(n) => *n,
            other => panic!("expected JSON number, got {other:?}"),
        }
    }

    fn as_opt_u64(&self) -> Option<u64> {
        match self {
            Self::Null => None,
            Self::Num(n) => Some(*n),
            other => panic!("expected JSON null or number, got {other:?}"),
        }
    }

    fn as_array(&self) -> &[RawJson] {
        match self {
            Self::Array(items) => items,
            other => panic!("expected JSON array, got {other:?}"),
        }
    }

    fn field(&self, key: &str) -> &RawJson {
        match self {
            Self::Object(entries) => entries
                .iter()
                .find(|(k, _)| k == key)
                .map_or_else(|| panic!("missing JSON field `{key}`"), |(_, v)| v),
            other => panic!("expected JSON object, got {other:?}"),
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> RawJson {
        let mut p = Self {
            bytes: input.as_bytes(),
            pos: 0,
        };
        let v = p.parse_value();
        p.skip_ws();
        assert_eq!(p.pos, p.bytes.len(), "trailing JSON bytes");
        v
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect_byte(&mut self, expected: u8) {
        let got = self.bytes.get(self.pos).copied();
        assert_eq!(got, Some(expected), "unexpected JSON byte at {}", self.pos);
        self.pos += 1;
    }

    fn parse_value(&mut self) -> RawJson {
        self.skip_ws();
        match self.bytes.get(self.pos).copied() {
            Some(b'"') => RawJson::Str(self.parse_string()),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(b'n') => self.parse_null(),
            Some(b'0'..=b'9') => RawJson::Num(self.parse_u64()),
            other => panic!("unexpected JSON start {other:?} at {}", self.pos),
        }
    }

    fn parse_null(&mut self) -> RawJson {
        let end = self.pos + 4;
        assert_eq!(self.bytes.get(self.pos..end), Some(&b"null"[..]));
        self.pos = end;
        RawJson::Null
    }

    fn parse_u64(&mut self) -> u64 {
        let start = self.pos;
        while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).expect("ascii digits");
        text.parse::<u64>().expect("valid u64")
    }

    fn parse_string(&mut self) -> String {
        self.expect_byte(b'"');
        let start = self.pos;
        while let Some(b) = self.bytes.get(self.pos).copied() {
            if b == b'"' {
                let s = std::str::from_utf8(&self.bytes[start..self.pos])
                    .expect("valid UTF-8 string")
                    .to_owned();
                self.pos += 1;
                return s;
            }
            assert_ne!(b, b'\\', "unexpected escape in test fixture");
            self.pos += 1;
        }
        panic!("unterminated JSON string");
    }

    fn parse_array(&mut self) -> RawJson {
        self.expect_byte(b'[');
        let mut items = Vec::new();
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return RawJson::Array(items);
        }
        loop {
            items.push(self.parse_value());
            self.skip_ws();
            match self.bytes.get(self.pos).copied() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return RawJson::Array(items);
                }
                other => panic!("unexpected array byte {other:?} at {}", self.pos),
            }
        }
    }

    fn parse_object(&mut self) -> RawJson {
        self.expect_byte(b'{');
        let mut entries = Vec::new();
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return RawJson::Object(entries);
        }
        loop {
            self.skip_ws();
            let k = self.parse_string();
            self.skip_ws();
            self.expect_byte(b':');
            let v = self.parse_value();
            entries.push((k, v));
            self.skip_ws();
            match self.bytes.get(self.pos).copied() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return RawJson::Object(entries);
                }
                other => panic!("unexpected object byte {other:?} at {}", self.pos),
            }
        }
    }
}

fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        other => panic!("invalid hex byte {other}"),
    }
}

fn from_hex(s: &str) -> Vec<u8> {
    let raw = s.as_bytes();
    assert_eq!(raw.len() % 2, 0, "odd hex length");
    let mut out = Vec::with_capacity(raw.len() / 2);
    for &[hi, lo] in raw.as_chunks::<2>().0 {
        out.push((hex_nibble(hi) << 4) | hex_nibble(lo));
    }
    out
}

fn to_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/spec/cases/format")
        .join(name)
}

fn load_json(name: &str) -> RawJson {
    let text = fs::read_to_string(fixture_path(name)).expect("read format fixture");
    JsonParser::parse(&text)
}

fn tree_no_from_name(name: &str) -> u8 {
    match name {
        "meta" => table_number(Table::Meta),
        "row" => table_number(Table::Row),
        "unique" => table_number(Table::Unique),
        "index" => table_number(Table::Index),
        "link" => table_number(Table::Link),
        "plugin" => table_number(Table::Plugin),
        "block" => table_number(Table::Block),
        "past" => table_number(Table::Past),
        "past_order" => table_number(Table::PastOrder),
        "at" => AT_TREE_NO,
        "brought" => table_number(Table::Brought),
        "once" => table_number(Table::Once),
        other => panic!("unknown fixture tree name `{other}`"),
    }
}

fn kind_from_byte(b: u64) -> Kind {
    match b {
        1 => Kind::Ordinary,
        2 => Kind::Absent,
        3 => Kind::Inherited,
        4 => Kind::Added,
        other => panic!("unexpected fixture kind {other}"),
    }
}

fn build_raw_value(
    tree_no: u8,
    key: &[u8],
    kind_byte: u8,
    lsn: u64,
    older: Option<u64>,
    contents: &[u8],
) -> Vec<u8> {
    let mut head = Vec::with_capacity(17);
    head.push(kind_byte);
    head.extend_from_slice(&lsn.to_le_bytes());
    if let Some(old) = older {
        head.extend_from_slice(&old.to_le_bytes());
    }
    let mut hash_in = Vec::with_capacity(1 + key.len() + head.len() + contents.len());
    hash_in.push(tree_no);
    hash_in.extend_from_slice(key);
    hash_in.extend_from_slice(&head);
    hash_in.extend_from_slice(contents);
    let sum = xxh3::hash64(&hash_in);

    let mut out = Vec::with_capacity(head.len() + 8 + contents.len());
    out.extend_from_slice(&head);
    out.extend_from_slice(&sum.to_le_bytes());
    out.extend_from_slice(contents);
    out
}

fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push(u8::try_from(v & 0x7F).expect("masked") | 0x80);
        v >>= 7;
    }
    out.push(u8::try_from(v).expect("masked"));
}

fn assert_damaged_private(
    res: Result<impl std::fmt::Debug, StoreError>,
    expected_tree: Option<&str>,
    secrets: &[&[u8]],
) {
    let err = match res {
        Err(StoreError::Damaged(msg)) => {
            let full = StoreError::Damaged(msg);
            (full.to_string(), format!("{full:?}"))
        }
        other => panic!("expected Err(StoreError::Damaged), got {other:?}"),
    };
    let (display, debug) = err;
    assert!(
        !display.is_empty(),
        "damaged error message must be non-empty"
    );
    if let Some(tree) = expected_tree {
        assert!(
            display.contains(tree),
            "expected Display `{display}` to contain tree name `{tree}`"
        );
    }
    for &secret in secrets {
        if secret.is_empty() {
            continue;
        }
        if let Ok(s) = std::str::from_utf8(secret) {
            assert!(
                !display.contains(s),
                "Display `{display}` leaked secret text"
            );
            assert!(!debug.contains(s), "Debug `{debug}` leaked secret text");
        }
        let hex = to_hex_lower(secret);
        let hex_up = hex.to_ascii_uppercase();
        assert!(
            !display.contains(&hex) && !display.contains(&hex_up),
            "Display `{display}` leaked secret hex"
        );
        assert!(
            !debug.contains(&hex) && !debug.contains(&hex_up),
            "Debug `{debug}` leaked secret hex"
        );
    }
}

fn sample_bytes(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from(i.wrapping_mul(197).wrapping_add(41) & 0xFF).expect("masked"))
        .collect()
}

fn normal_key() -> Vec<u8> {
    let mut k = vec![0u8; 8];
    k.extend_from_slice(SECRET_KEY_MARKER);
    k
}

fn past_unique_key() -> Vec<u8> {
    let mut k = vec![0u8; 8];
    k.push(3);
    k.extend_from_slice(SECRET_KEY_MARKER);
    k
}

fn past_row_key() -> Vec<u8> {
    let mut k = vec![0u8; 8];
    k.push(2);
    k.extend_from_slice(SECRET_KEY_MARKER);
    k
}

// ---------------------------------------------------------------------------
// Constants and fixture vectors
// ---------------------------------------------------------------------------

#[test]
fn constants_match_spec() {
    assert_eq!(AT_TREE_NO, 10);
    assert_eq!(POINT_KEY, [0xFF; 8]);
}

#[test]
fn values_json_vectors_match_byte_for_byte() {
    let root = load_json("values.json");
    let entries = root.as_array();
    assert_eq!(entries.len(), 10);

    for (idx, item) in entries.iter().enumerate() {
        let tree_name = item.field("tree").as_str();
        let tree_no = tree_no_from_name(tree_name);
        let key = from_hex(item.field("key").as_str());
        let lsn = Lsn(item.field("lsn").as_u64());
        let kind = kind_from_byte(item.field("kind").as_u64());
        let older = item.field("older").as_opt_u64().map(Lsn);
        let contents = from_hex(item.field("contents").as_str());
        let expected_wire = from_hex(item.field("value").as_str());

        let encoded = encode_value(tree_no, &key, kind, lsn, older, &contents);
        assert_eq!(
            encoded,
            Ok(expected_wire.clone()),
            "values.json[{idx}] encode mismatch"
        );

        let decoded = decode_value(tree_no, &key, &expected_wire);
        assert_eq!(
            decoded,
            Ok((kind, lsn, older, contents.as_slice())),
            "values.json[{idx}] decode mismatch"
        );

        if idx == 8 {
            assert_eq!(key, POINT_KEY);
            let point = decode_point(
                &contents,
                core::array::from_fn(|i| u8::try_from(i).expect("idx")),
                3,
            );
            let expected_hash = u64::from_le_bytes(
                from_hex("8fe402148ce49a0f")
                    .try_into()
                    .expect("8-byte hash"),
            );
            assert_eq!(point, Ok((Lsn(7), expected_hash)));
            let reencoded = encode_point(
                core::array::from_fn(|i| u8::try_from(i).expect("idx")),
                3,
                Lsn(7),
                expected_hash,
            );
            assert_eq!(reencoded, contents);
        }
    }
}

// covers: The disk returns a changed value
#[test]
fn damaged_values_json_vectors_are_rejected_privately() {
    let root = load_json("damaged_values.json");
    let entries = root.as_array();
    assert_eq!(entries.len(), 5);

    for item in entries {
        let tree_name = item.field("tree").as_str();
        let tree_no = tree_no_from_name(tree_name);
        let key = from_hex(item.field("key").as_str());
        let value = from_hex(item.field("value").as_str());

        assert_damaged_private(
            decode_value(tree_no, &key, &value),
            Some(tree_name),
            &[&key, b"c-9", &value],
        );
    }
}

// covers: The disk returns a changed value
#[test]
fn single_byte_flip_anywhere_fails_checksum() {
    let key = normal_key();
    let contents = SECRET_VAL_MARKER;
    let wire_with_older = build_raw_value(2, &key, 0x81, 10, Some(5), contents);
    assert_eq!(
        decode_value(2, &key, &wire_with_older),
        Ok((Kind::Ordinary, Lsn(10), Some(Lsn(5)), contents))
    );

    // Flip tree_no.
    assert_damaged_private(
        decode_value(3, &key, &wire_with_older),
        Some("unique"),
        &[&key, SECRET_KEY_MARKER, SECRET_VAL_MARKER, &wire_with_older],
    );

    // Flip each byte of key.
    for i in 0..key.len() {
        let mut flipped_key = key.clone();
        flipped_key[i] ^= 0x01;
        assert_damaged_private(
            decode_value(2, &flipped_key, &wire_with_older),
            Some("row"),
            &[&flipped_key, &key[8..], SECRET_VAL_MARKER, &wire_with_older],
        );
    }

    // Flip each byte of wire (kind_byte, lsn, older, checksum, contents).
    for i in 0..wire_with_older.len() {
        let mut flipped = wire_with_older.clone();
        flipped[i] ^= 0x01;
        assert_damaged_private(
            decode_value(2, &key, &flipped),
            Some("row"),
            &[&key, SECRET_KEY_MARKER, SECRET_VAL_MARKER, &flipped],
        );
    }
}

// ---------------------------------------------------------------------------
// Tree number, LSN, older, truncation, and kind-byte rules
// ---------------------------------------------------------------------------

#[test]
fn tree_number_validation() {
    let key = normal_key();
    for bad_tree in [0u8, 13, 255] {
        assert_damaged_private(
            encode_value(
                bad_tree,
                &key,
                Kind::Ordinary,
                Lsn(1),
                None,
                SECRET_VAL_MARKER,
            ),
            None,
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER],
        );
        let raw = build_raw_value(bad_tree, &key, 1, 1, None, SECRET_VAL_MARKER);
        assert_damaged_private(
            decode_value(bad_tree, &key, &raw),
            None,
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER, &raw],
        );
    }

    for (tree_no, _name) in TREE_NAMES {
        let encoded = encode_value(tree_no, &key, Kind::Ordinary, Lsn(1), None, b"ok");
        let expected = build_raw_value(tree_no, &key, 1, 1, None, b"ok");
        assert_eq!(encoded, Ok(expected.clone()), "tree {tree_no} encode");
        assert_eq!(
            decode_value(tree_no, &key, &expected),
            Ok((Kind::Ordinary, Lsn(1), None, &b"ok"[..])),
            "tree {tree_no} decode"
        );
    }
}

#[test]
fn lsn_and_older_bounds_checked_on_encode_and_decode() {
    let key = normal_key();
    let short_key = [0xFFu8; 7];

    for bad_lsn in [Lsn(0), Lsn(Lsn::LIMIT), Lsn(u64::MAX)] {
        assert_damaged_private(
            encode_value(2, &key, Kind::Ordinary, bad_lsn, None, SECRET_VAL_MARKER),
            Some("row"),
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER],
        );
        let raw = build_raw_value(2, &key, 1, bad_lsn.0, None, SECRET_VAL_MARKER);
        assert_damaged_private(
            decode_value(2, &key, &raw),
            Some("row"),
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER, &raw],
        );
    }

    // Lsn(0) is also rejected on keys shorter than 8 bytes like [0xFF; 7].
    assert_damaged_private(
        encode_value(2, &short_key, Kind::Ordinary, Lsn(0), None, b""),
        Some("row"),
        &[&short_key],
    );
    let raw_short = build_raw_value(2, &short_key, 1, 0, None, b"");
    assert_damaged_private(
        decode_value(2, &short_key, &raw_short),
        Some("row"),
        &[&short_key],
    );

    // Lsn(LIMIT) and Lsn(u64::MAX) rejected even on POINT_KEY.
    for bad_lsn in [Lsn(Lsn::LIMIT), Lsn(u64::MAX)] {
        assert_damaged_private(
            encode_value(2, &POINT_KEY, Kind::Ordinary, bad_lsn, None, b""),
            Some("row"),
            &[&POINT_KEY],
        );
        let raw_pt = build_raw_value(2, &POINT_KEY, 1, bad_lsn.0, None, b"");
        assert_damaged_private(
            decode_value(2, &POINT_KEY, &raw_pt),
            Some("row"),
            &[&POINT_KEY],
        );
    }

    // older == Some(0) and older > lsn rejected.
    for (lsn, older) in [(5u64, 0u64), (5, 6), (1, 2)] {
        assert_damaged_private(
            encode_value(2, &key, Kind::Ordinary, Lsn(lsn), Some(Lsn(older)), b""),
            Some("row"),
            &[SECRET_KEY_MARKER],
        );
        let raw = build_raw_value(2, &key, 0x81, lsn, Some(older), b"");
        assert_damaged_private(
            decode_value(2, &key, &raw),
            Some("row"),
            &[SECRET_KEY_MARKER],
        );
    }

    // Valid older == lsn and older < lsn (with older >= 1).
    for (lsn, older) in [(5u64, 5u64), (5, 1), (Lsn::LIMIT - 1, Lsn::LIMIT - 1)] {
        let expected = build_raw_value(2, &key, 0x81, lsn, Some(older), b"x");
        assert_eq!(
            encode_value(2, &key, Kind::Ordinary, Lsn(lsn), Some(Lsn(older)), b"x"),
            Ok(expected.clone())
        );
        assert_eq!(
            decode_value(2, &key, &expected),
            Ok((Kind::Ordinary, Lsn(lsn), Some(Lsn(older)), &b"x"[..]))
        );
    }
}

#[test]
fn truncated_values_and_invalid_kind_bytes_rejected() {
    let key = normal_key();

    // Valid 17-byte (no older) and 25-byte (with older) empty-content values.
    let raw17 = build_raw_value(2, &key, 1, 7, None, b"");
    assert_eq!(raw17.len(), 17);
    assert_eq!(
        decode_value(2, &key, &raw17),
        Ok((Kind::Ordinary, Lsn(7), None, &b""[..]))
    );
    let raw25 = build_raw_value(2, &key, 0x81, 7, Some(3), b"");
    assert_eq!(raw25.len(), 25);
    assert_eq!(
        decode_value(2, &key, &raw25),
        Ok((Kind::Ordinary, Lsn(7), Some(Lsn(3)), &b""[..]))
    );

    // Truncated without 0x80: len 0, 1, 16.
    for len in [0usize, 1, 16] {
        let mut buf = vec![0x01u8; len];
        if len >= 2 {
            buf[1] = 1;
        }
        assert_damaged_private(
            decode_value(2, &key, &buf),
            Some("row"),
            &[SECRET_KEY_MARKER],
        );
    }
    // Truncated with 0x80: len 0, 1, 16, 17, 24.
    for len in [0usize, 1, 16, 17, 24] {
        let mut buf = vec![0x81u8; len];
        if len >= 2 {
            buf[1] = 1;
        }
        assert_damaged_private(
            decode_value(2, &key, &buf),
            Some("row"),
            &[SECRET_KEY_MARKER],
        );
    }

    // Invalid kind_byte & 0x7F in {0, 5, 127}, with and without 0x80.
    for base in [0u8, 5, 127] {
        for flag in [0u8, 0x80] {
            let older = (flag != 0).then_some(1);
            let raw = build_raw_value(2, &key, base | flag, 1, older, b"");
            assert_damaged_private(
                decode_value(2, &key, &raw),
                Some("row"),
                &[SECRET_KEY_MARKER],
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Kind/contents rules
// ---------------------------------------------------------------------------

#[test]
fn kind_contents_rules_enforced_on_encode_and_decode() {
    let key = normal_key();
    let p_unique = past_unique_key();
    let p_row = past_row_key();
    let p_short = [0u8; 8];

    // Ordinary accepts empty and non-empty.
    for c in [&b""[..], &b"abc"[..]] {
        let raw = build_raw_value(2, &key, 1, 4, None, c);
        assert_eq!(
            encode_value(2, &key, Kind::Ordinary, Lsn(4), None, c),
            Ok(raw.clone())
        );
        assert_eq!(
            decode_value(2, &key, &raw),
            Ok((Kind::Ordinary, Lsn(4), None, c))
        );
    }

    // Absent requiring non-empty contents: Unique (3) and Past (8) with key[8] == 3.
    for (tree_no, name, k) in [(3u8, "unique", &key[..]), (8, "past", &p_unique[..])] {
        assert_damaged_private(
            encode_value(tree_no, k, Kind::Absent, Lsn(4), None, b""),
            Some(name),
            &[SECRET_KEY_MARKER],
        );
        let raw_bad = build_raw_value(tree_no, k, 2, 4, None, b"");
        assert_damaged_private(
            decode_value(tree_no, k, &raw_bad),
            Some(name),
            &[SECRET_KEY_MARKER],
        );
        let raw_ok = build_raw_value(tree_no, k, 2, 4, None, b"rk");
        assert_eq!(
            encode_value(tree_no, k, Kind::Absent, Lsn(4), None, b"rk"),
            Ok(raw_ok.clone())
        );
        assert_eq!(
            decode_value(tree_no, k, &raw_ok),
            Ok((Kind::Absent, Lsn(4), None, &b"rk"[..]))
        );
    }

    // Absent requiring empty contents: Row (2), Index (4), Link (5), Plugin (6), At (10), Past len 8, Past key[8] == 2.
    for (tree_no, name, k) in [
        (2u8, "row", &key[..]),
        (4, "index", &key[..]),
        (5, "link", &key[..]),
        (6, "plugin", &key[..]),
        (AT_TREE_NO, "at", &key[..]),
        (8, "past", &p_short[..]),
        (8, "past", &p_row[..]),
    ] {
        assert_damaged_private(
            encode_value(tree_no, k, Kind::Absent, Lsn(4), None, SECRET_VAL_MARKER),
            Some(name),
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER],
        );
        let raw_bad = build_raw_value(tree_no, k, 2, 4, None, SECRET_VAL_MARKER);
        assert_damaged_private(
            decode_value(tree_no, k, &raw_bad),
            Some(name),
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER],
        );
        let raw_ok = build_raw_value(tree_no, k, 2, 4, None, b"");
        assert_eq!(
            encode_value(tree_no, k, Kind::Absent, Lsn(4), None, b""),
            Ok(raw_ok.clone())
        );
        assert_eq!(
            decode_value(tree_no, k, &raw_ok),
            Ok((Kind::Absent, Lsn(4), None, &b""[..]))
        );
    }

    // Inherited (3) and Added (4) require empty contents.
    for (kind, kb) in [(Kind::Inherited, 3u8), (Kind::Added, 4u8)] {
        assert_damaged_private(
            encode_value(8, &p_row, kind, Lsn(4), None, SECRET_VAL_MARKER),
            Some("past"),
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER],
        );
        let raw_bad = build_raw_value(8, &p_row, kb, 4, None, SECRET_VAL_MARKER);
        assert_damaged_private(
            decode_value(8, &p_row, &raw_bad),
            Some("past"),
            &[SECRET_KEY_MARKER, SECRET_VAL_MARKER],
        );
        let raw_ok = build_raw_value(8, &p_row, kb, 4, None, b"");
        assert_eq!(
            encode_value(8, &p_row, kind, Lsn(4), None, b""),
            Ok(raw_ok.clone())
        );
        assert_eq!(
            decode_value(8, &p_row, &raw_ok),
            Ok((kind, Lsn(4), None, &b""[..]))
        );
    }
}

// ---------------------------------------------------------------------------
// POINT_KEY and restore-mark rules
// ---------------------------------------------------------------------------

#[test]
fn point_key_length_and_checkpoint_rules() {
    // Keys starting with POINT_KEY with length 9, 15, 17 rejected.
    for len in [9usize, 15, 17] {
        let mut k = vec![0xFF; 8];
        k.resize(len, 0x42);
        assert_damaged_private(
            encode_value(3, &k, Kind::Ordinary, Lsn(0), None, &[0u8; 8]),
            Some("unique"),
            &[&k],
        );
        let raw = build_raw_value(3, &k, 1, 0, None, &[0u8; 8]);
        assert_damaged_private(decode_value(3, &k, &raw), Some("unique"), &[&k]);
    }

    // Checkpoint (len == 8): accepts all trees 1..=12 with Ordinary, lsn=0, older=None.
    for (tree_no, name) in TREE_NAMES {
        let contents = encode_point([1u8; 16], 9, Lsn(5), 0x1234);
        let raw = build_raw_value(tree_no, &POINT_KEY, 1, 0, None, &contents);
        assert_eq!(
            encode_value(tree_no, &POINT_KEY, Kind::Ordinary, Lsn(0), None, &contents),
            Ok(raw.clone()),
            "checkpoint {name}"
        );
        assert_eq!(
            decode_value(tree_no, &POINT_KEY, &raw),
            Ok((Kind::Ordinary, Lsn(0), None, contents.as_slice())),
            "checkpoint decode {name}"
        );
    }

    // Checkpoint rejects Absent/Inherited/Added, lsn=1, older=Some(1).
    for (kind, kb) in [(Kind::Absent, 2u8), (Kind::Inherited, 3), (Kind::Added, 4)] {
        assert_damaged_private(
            encode_value(2, &POINT_KEY, kind, Lsn(0), None, b""),
            Some("row"),
            &[&POINT_KEY],
        );
        let raw = build_raw_value(2, &POINT_KEY, kb, 0, None, b"");
        assert_damaged_private(
            decode_value(2, &POINT_KEY, &raw),
            Some("row"),
            &[&POINT_KEY],
        );
    }
    assert_damaged_private(
        encode_value(2, &POINT_KEY, Kind::Ordinary, Lsn(1), None, b""),
        Some("row"),
        &[&POINT_KEY],
    );
    let raw_lsn1 = build_raw_value(2, &POINT_KEY, 1, 1, None, b"");
    assert_damaged_private(
        decode_value(2, &POINT_KEY, &raw_lsn1),
        Some("row"),
        &[&POINT_KEY],
    );
    assert_damaged_private(
        encode_value(2, &POINT_KEY, Kind::Ordinary, Lsn(0), Some(Lsn(1)), b""),
        Some("row"),
        &[&POINT_KEY],
    );
    let raw_older = build_raw_value(2, &POINT_KEY, 0x81, 0, Some(1), b"");
    assert_damaged_private(
        decode_value(2, &POINT_KEY, &raw_older),
        Some("row"),
        &[&POINT_KEY],
    );
}

#[test]
fn restore_mark_rules_enforced_on_encode_and_decode() {
    let mut mark_key = POINT_KEY.to_vec();
    mark_key.extend_from_slice(&20u64.to_be_bytes());
    let mark_val = [1u8, 2, 3, 4, 5, 6, 7, 8];

    // Valid trees: 3, 4, 5, 6.
    for (tree_no, name) in [(3u8, "unique"), (4, "index"), (5, "link"), (6, "plugin")] {
        let raw = build_raw_value(tree_no, &mark_key, 1, 0, None, &mark_val);
        assert_eq!(
            encode_value(tree_no, &mark_key, Kind::Ordinary, Lsn(0), None, &mark_val),
            Ok(raw.clone()),
            "restore mark {name}"
        );
        assert_eq!(
            decode_value(tree_no, &mark_key, &raw),
            Ok((Kind::Ordinary, Lsn(0), None, &mark_val[..])),
            "restore mark decode {name}"
        );
    }

    // Invalid trees: 1, 2, 7, 8, 9, 10, 11, 12.
    for (tree_no, name) in [
        (1u8, "meta"),
        (2, "row"),
        (7, "block"),
        (8, "past"),
        (9, "past_order"),
        (10, "at"),
        (11, "brought"),
        (12, "once"),
    ] {
        assert_damaged_private(
            encode_value(tree_no, &mark_key, Kind::Ordinary, Lsn(0), None, &mark_val),
            Some(name),
            &[&mark_key, &mark_val],
        );
        let raw = build_raw_value(tree_no, &mark_key, 1, 0, None, &mark_val);
        assert_damaged_private(
            decode_value(tree_no, &mark_key, &raw),
            Some(name),
            &[&mark_key, &mark_val],
        );
    }

    // Reserved tenant_be == [0xFF; 8] rejected.
    let reserved_key = [0xFFu8; 16];
    assert_damaged_private(
        encode_value(3, &reserved_key, Kind::Ordinary, Lsn(0), None, &mark_val),
        Some("unique"),
        &[&reserved_key, &mark_val],
    );
    let raw_res = build_raw_value(3, &reserved_key, 1, 0, None, &mark_val);
    assert_damaged_private(
        decode_value(3, &reserved_key, &raw_res),
        Some("unique"),
        &[&reserved_key, &mark_val],
    );
}

#[test]
fn restore_mark_length_kind_and_lsn_rules_enforced() {
    let mut mark_key = POINT_KEY.to_vec();
    mark_key.extend_from_slice(&20u64.to_be_bytes());
    let mark_val = [1u8, 2, 3, 4, 5, 6, 7, 8];

    // Bad contents lengths 7 and 9 rejected.
    for bad_val in [&[0u8; 7][..], &[0u8; 9][..]] {
        assert_damaged_private(
            encode_value(4, &mark_key, Kind::Ordinary, Lsn(0), None, bad_val),
            Some("index"),
            &[&mark_key],
        );
        let raw_len = build_raw_value(4, &mark_key, 1, 0, None, bad_val);
        assert_damaged_private(
            decode_value(4, &mark_key, &raw_len),
            Some("index"),
            &[&mark_key],
        );
    }

    // Kind::Absent, lsn=1, older=Some(1) rejected.
    assert_damaged_private(
        encode_value(3, &mark_key, Kind::Absent, Lsn(0), None, &mark_val),
        Some("unique"),
        &[&mark_key, &mark_val],
    );
    let raw_abs = build_raw_value(3, &mark_key, 2, 0, None, &mark_val);
    assert_damaged_private(
        decode_value(3, &mark_key, &raw_abs),
        Some("unique"),
        &[&mark_key],
    );

    assert_damaged_private(
        encode_value(3, &mark_key, Kind::Ordinary, Lsn(1), None, &mark_val),
        Some("unique"),
        &[&mark_key, &mark_val],
    );
    let raw_lsn = build_raw_value(3, &mark_key, 1, 1, None, &mark_val);
    assert_damaged_private(
        decode_value(3, &mark_key, &raw_lsn),
        Some("unique"),
        &[&mark_key],
    );

    assert_damaged_private(
        encode_value(
            3,
            &mark_key,
            Kind::Ordinary,
            Lsn(0),
            Some(Lsn(1)),
            &mark_val,
        ),
        Some("unique"),
        &[&mark_key, &mark_val],
    );
    let raw_old = build_raw_value(3, &mark_key, 0x81, 0, Some(1), &mark_val);
    assert_damaged_private(
        decode_value(3, &mark_key, &raw_old),
        Some("unique"),
        &[&mark_key],
    );
}

// ---------------------------------------------------------------------------
// encode_point / decode_point
// ---------------------------------------------------------------------------

#[test]
fn point_payload_round_trips_and_rejects_bad_inputs() {
    let db_id: [u8; 16] = *b"SECRET_POINT_KEY";
    let lane_id = 7u32;

    for (lsn, hash) in [
        (Lsn(0), 0u64),
        (Lsn(1), u64::MAX),
        (Lsn(Lsn::LIMIT - 1), 42u64),
    ] {
        let enc = encode_point(db_id, lane_id, lsn, hash);
        let mut expected = Vec::new();
        expected.extend_from_slice(&db_id);
        expected.extend_from_slice(&lane_id.to_le_bytes());
        encode_varint(lsn.0, &mut expected);
        expected.extend_from_slice(&hash.to_le_bytes());
        assert_eq!(enc, expected);
        assert_eq!(decode_point(&enc, db_id, lane_id), Ok((lsn, hash)));
    }

    let valid = encode_point(db_id, lane_id, Lsn(12), 99);
    // Wrong db_id and wrong lane_id.
    let mut wrong_db = db_id;
    wrong_db[0] ^= 0x01;
    assert_damaged_private(decode_point(&valid, wrong_db, lane_id), None, &[&db_id]);
    assert_damaged_private(decode_point(&valid, db_id, lane_id + 1), None, &[&db_id]);

    // lsn == Lsn::LIMIT and (lsn == 0 && hash != 0).
    let at_limit = encode_point(db_id, lane_id, Lsn(Lsn::LIMIT), 0);
    assert_damaged_private(decode_point(&at_limit, db_id, lane_id), None, &[&db_id]);
    let zero_with_hash = encode_point(db_id, lane_id, Lsn(0), 1);
    assert_damaged_private(
        decode_point(&zero_with_hash, db_id, lane_id),
        None,
        &[&db_id],
    );

    // Non-canonical varint [0x80, 0x00].
    let mut non_canon = db_id.to_vec();
    non_canon.extend_from_slice(&lane_id.to_le_bytes());
    non_canon.extend_from_slice(&[0x80, 0x00]);
    non_canon.extend_from_slice(&0u64.to_le_bytes());
    assert_damaged_private(decode_point(&non_canon, db_id, lane_id), None, &[&db_id]);

    // Overflow varints: 10 bytes of 0x80, and 10th byte 0x02.
    for varint in [
        &[0x80u8; 10][..],
        &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02][..],
    ] {
        let mut buf = db_id.to_vec();
        buf.extend_from_slice(&lane_id.to_le_bytes());
        buf.extend_from_slice(varint);
        buf.extend_from_slice(&0u64.to_le_bytes());
        assert_damaged_private(decode_point(&buf, db_id, lane_id), None, &[&db_id]);
    }

    // Truncated bytes (0, 15, 19, 20, 27).
    let base29 = encode_point(db_id, lane_id, Lsn(1), 5);
    assert_eq!(base29.len(), 29);
    for len in [0usize, 15, 19, 20, 27] {
        assert_damaged_private(
            decode_point(&base29[..len], db_id, lane_id),
            None,
            &[&db_id],
        );
    }

    // Trailing extra byte.
    let mut trailing = valid;
    trailing.push(0x00);
    assert_damaged_private(decode_point(&trailing, db_id, lane_id), None, &[&db_id]);
}

// ---------------------------------------------------------------------------
// encode_at_payload / decode_at_payload
// ---------------------------------------------------------------------------

#[test]
fn at_payload_round_trips_and_rejects_bad_inputs() {
    let secret_hash = u64::from_le_bytes(*b"SECRHASH");
    for (seg, off, cidx, hash) in [
        (1u64, 0u64, 0u32, 0u64),
        (u64::MAX, u64::MAX, u32::MAX, 0xDEAD_BEEF_CAFE_BABEu64),
        (42, 4096, 7, 123_456),
    ] {
        let enc = encode_at_payload(seg, off, cidx, hash);
        let mut expected = Vec::new();
        encode_varint(seg, &mut expected);
        encode_varint(off, &mut expected);
        encode_varint(u64::from(cidx), &mut expected);
        expected.extend_from_slice(&hash.to_le_bytes());
        assert_eq!(enc, expected);
        assert_eq!(decode_at_payload(&enc), Ok((seg, off, cidx, hash)));
    }

    // seg_num == 0 rejected.
    let seg_zero = encode_at_payload(0, 0, 0, secret_hash);
    assert_damaged_private(decode_at_payload(&seg_zero), None, &[b"SECRHASH"]);

    // commit_index > u32::MAX rejected.
    let mut big_cidx = Vec::new();
    encode_varint(1, &mut big_cidx);
    encode_varint(0, &mut big_cidx);
    encode_varint(u64::from(u32::MAX) + 1, &mut big_cidx);
    big_cidx.extend_from_slice(b"SECRHASH");
    assert_damaged_private(decode_at_payload(&big_cidx), None, &[b"SECRHASH"]);

    // Non-canonical varints in each of the 3 varint fields.
    let non_canon_cases: [&[u8]; 3] = [
        &[0x81, 0x00, 0x00, 0x00],
        &[0x01, 0x80, 0x00, 0x00],
        &[0x01, 0x00, 0x80, 0x00],
    ];
    for prefix in non_canon_cases {
        let mut buf = prefix.to_vec();
        buf.extend_from_slice(b"SECRHASH");
        assert_damaged_private(decode_at_payload(&buf), None, &[b"SECRHASH"]);
    }

    // Truncated varints and short hash (< 8 bytes).
    for bad in [
        &[][..],
        &[0x81][..],
        &[0x01, 0x80][..],
        &[0x01, 0x00, 0x80][..],
        &[0x01, 0x00, 0x00][..],
        &[0x01, 0x00, 0x00, 1, 2, 3, 4, 5, 6, 7][..],
    ] {
        assert_damaged_private(decode_at_payload(bad), None, &[b"SECRHASH"]);
    }

    // Trailing extra byte.
    let mut trailing = encode_at_payload(1, 0, 0, secret_hash);
    trailing.push(0x00);
    assert_damaged_private(decode_at_payload(&trailing), None, &[b"SECRHASH"]);
}

// ---------------------------------------------------------------------------
// xxh3::hash128 and xxh3::hash128_with_seed reference vectors
// ---------------------------------------------------------------------------

#[test]
fn xxh3_hash128_named_vectors() {
    let cases: [(&str, u128); 9] = [
        ("", 0x99aa_06d3_0147_98d8_6001_c324_468d_497f_u128),
        ("a", 0xa96f_af70_5af1_6834_e6c6_32b6_1e96_4e1f_u128),
        ("ab", 0x89c6_5ebc_828e_ebac_a873_719c_24d5_735c_u128),
        ("abc", 0x06b0_5ab6_733a_6185_78af_5f94_892f_3950_u128),
        ("hello", 0xb5e9_c1ad_071b_3e7f_c779_cfaa_5e52_3818_u128),
        (
            "hello world",
            0xdf8d_09e9_3f87_4900_a99b_8775_cc15_b6c7_u128,
        ),
        ("v0", 0x14a0_29fe_7c11_f50a_1510_e373_b29c_80c3_u128),
        ("v42", 0xfdab_8256_80e2_0236_4ac2_28b2_bfe8_9555_u128),
        ("TOC!", 0x0b9b_a5c6_6fd8_40f4_97dc_2934_c3f8_0eb5_u128),
    ];

    for (input, expected) in cases {
        assert_eq!(
            xxh3::hash128(input.as_bytes()),
            expected,
            "hash128({input:?})"
        );
        assert_eq!(
            xxh3::hash128_with_seed(input.as_bytes(), 0),
            expected,
            "hash128_with_seed({input:?}, 0)"
        );
    }
}

const XXH3_SAMPLE_VECTORS: [(usize, u64, u128); 74] = [
    (
        0,
        0x0000_0000_0000_0000,
        0x99aa_06d3_0147_98d8_6001_c324_468d_497f,
    ),
    (
        0,
        0x0000_0000_0000_0001,
        0xd926_5cc5_3bb2_b9ae_6131_b78f_7538_23cd,
    ),
    (
        0,
        0x9e37_79b1_85eb_ca87,
        0x45ef_6ddc_7afb_225a_f9ec_e103_6ecb_b2ed,
    ),
    (
        0,
        0x0123_4567_89ab_cdef,
        0xa4cb_05db_bf09_907a_aaa2_87af_24a9_bb3a,
    ),
    (
        0,
        0xffff_ffff_ffff_ffff,
        0x5334_ec22_748b_5fcd_2d10_110a_247d_19dd,
    ),
    (
        1,
        0x0000_0000_0000_0000,
        0xdb09_4a14_4002_a31d_1d56_5839_5c3e_9e08,
    ),
    (
        2,
        0x0000_0000_0000_0000,
        0x4a57_b9ff_c932_d404_e59d_230d_3143_3e83,
    ),
    (
        3,
        0x0000_0000_0000_0000,
        0x94a2_d61b_5969_370e_a6c8_1b82_4297_6586,
    ),
    (
        4,
        0x0000_0000_0000_0000,
        0x0e16_16fe_5494_845d_c54d_46ef_e36d_a9f6,
    ),
    (
        5,
        0x0000_0000_0000_0000,
        0x22ba_eca7_8625_cbea_54b2_78dd_2740_8a2d,
    ),
    (
        7,
        0x0000_0000_0000_0000,
        0xd33a_a066_fd33_3f85_f828_8234_f087_12e4,
    ),
    (
        8,
        0x0000_0000_0000_0000,
        0x3148_fcde_a288_e56e_8664_2a8f_01b6_530b,
    ),
    (
        9,
        0x0000_0000_0000_0000,
        0x3d35_c505_c38b_f396_32da_bb26_13f2_6007,
    ),
    (
        12,
        0x0000_0000_0000_0000,
        0x4df9_8f96_3d05_7f98_3e4c_1dcc_ddab_9482,
    ),
    (
        16,
        0x0000_0000_0000_0000,
        0x0deb_d088_fb64_52de_722b_5a05_2d30_e688,
    ),
    (
        16,
        0x0000_0000_0000_0001,
        0x99c2_03e5_efcc_9451_bf6b_c4f7_87a5_54dd,
    ),
    (
        16,
        0x9e37_79b1_85eb_ca87,
        0x0e71_9454_6d32_90fa_f53f_06fe_81a5_16eb,
    ),
    (
        16,
        0x0123_4567_89ab_cdef,
        0x5547_0da5_b3f2_b868_7d88_306c_10b2_0b6e,
    ),
    (
        16,
        0xffff_ffff_ffff_ffff,
        0x2353_4936_ca6e_8b3e_2033_7284_5a86_ffcb,
    ),
    (
        17,
        0x0000_0000_0000_0000,
        0xf55b_07fd_5ae6_1918_af04_46e9_d2d8_63f1,
    ),
    (
        32,
        0x0000_0000_0000_0000,
        0xdc95_dc0a_d6b3_7ef7_551d_0b00_869a_5d71,
    ),
    (
        33,
        0x0000_0000_0000_0000,
        0xd60a_26a2_02ef_565a_8550_66a6_f4af_1a4a,
    ),
    (
        48,
        0x0000_0000_0000_0000,
        0xc5da_4ed6_25da_e06a_8866_3cb1_4697_9866,
    ),
    (
        64,
        0x0000_0000_0000_0000,
        0xbae5_1a8f_87ff_12ec_4230_2e7a_194e_bd8d,
    ),
    (
        65,
        0x0000_0000_0000_0000,
        0x0ea9_1397_0d3e_9136_3e0e_7ce6_269d_8659,
    ),
    (
        96,
        0x0000_0000_0000_0000,
        0x8c5f_56ac_bb75_6651_c88e_4033_e3de_819d,
    ),
    (
        97,
        0x0000_0000_0000_0000,
        0xd658_faba_a363_5ff2_9e86_26f5_4b8e_a82b,
    ),
    (
        128,
        0x0000_0000_0000_0000,
        0xf9b7_27e3_cfa7_f184_b834_c045_69f6_a262,
    ),
    (
        128,
        0x0000_0000_0000_0001,
        0xb6bb_514c_5c2e_7506_ddc6_22b4_6d5e_d225,
    ),
    (
        128,
        0x9e37_79b1_85eb_ca87,
        0x7e55_14c9_25fc_be32_3063_a83d_ba0f_98fd,
    ),
    (
        128,
        0x0123_4567_89ab_cdef,
        0xcfe8_4a41_abb7_6435_ce32_a637_add5_26c4,
    ),
    (
        128,
        0xffff_ffff_ffff_ffff,
        0x4675_446a_47ee_6deb_be5a_ac1b_3c72_0dd1,
    ),
    (
        129,
        0x0000_0000_0000_0000,
        0xcf0c_193b_e54f_91da_5f00_3c24_b981_1d5f,
    ),
    (
        144,
        0x0000_0000_0000_0000,
        0x28f6_00b8_8e35_ea79_7b38_a88b_1dd0_0afb,
    ),
    (
        160,
        0x0000_0000_0000_0000,
        0x81a6_0476_14db_d102_e27c_93af_f04e_915c,
    ),
    (
        192,
        0x0000_0000_0000_0000,
        0x714e_af3f_fc07_9f34_9a9a_cec9_7894_0f2a,
    ),
    (
        224,
        0x0000_0000_0000_0000,
        0xa05d_f8fc_bc20_2327_7eb1_5a4a_2c65_910c,
    ),
    (
        240,
        0x0000_0000_0000_0000,
        0x45ad_80a8_a9ef_b496_7a26_f084_e427_6e92,
    ),
    (
        240,
        0x0000_0000_0000_0001,
        0x6081_14fe_f9d7_29c6_c3c2_3bac_7618_7072,
    ),
    (
        240,
        0x9e37_79b1_85eb_ca87,
        0xebc0_84c7_651c_9b39_617f_8015_ff94_698e,
    ),
    (
        240,
        0x0123_4567_89ab_cdef,
        0x2a8f_7dec_624f_4626_0302_ba99_537a_0d21,
    ),
    (
        240,
        0xffff_ffff_ffff_ffff,
        0x2701_d1db_ab6b_40a5_6c16_4462_17e2_b6fc,
    ),
    (
        241,
        0x0000_0000_0000_0000,
        0xd8b7_6fa6_6ad7_90d2_69d1_de6e_4de7_fcd9,
    ),
    (
        241,
        0x0000_0000_0000_0001,
        0x6631_b247_7eae_4cee_5d3d_4132_cb57_0607,
    ),
    (
        241,
        0x9e37_79b1_85eb_ca87,
        0xa701_7770_ada3_4409_5e7c_120f_b482_2290,
    ),
    (
        241,
        0x0123_4567_89ab_cdef,
        0x94b6_2392_09a4_edc1_575a_52fd_a9a7_d6c0,
    ),
    (
        241,
        0xffff_ffff_ffff_ffff,
        0x6425_83ea_74d1_9d28_ece9_850c_aeae_3c71,
    ),
    (
        256,
        0x0000_0000_0000_0000,
        0x3edb_eaa8_13fb_0811_5236_07e4_8e72_f319,
    ),
    (
        304,
        0x0000_0000_0000_0000,
        0x11e7_fdf4_b162_920e_0f16_42e8_7904_732e,
    ),
    (
        512,
        0x0000_0000_0000_0000,
        0x1ddd_c887_e3d5_257f_8cd4_3646_a37e_9d10,
    ),
    (
        1024,
        0x0000_0000_0000_0000,
        0xbf86_99ce_1527_cc25_d964_7a08_d47e_002d,
    ),
    (
        1025,
        0x0000_0000_0000_0000,
        0x8615_e46a_d049_2c8e_f461_45f4_4096_85ca,
    ),
    (
        1025,
        0x0000_0000_0000_0001,
        0x94b4_d751_148b_c52d_37cd_31b6_8a09_c998,
    ),
    (
        1025,
        0x9e37_79b1_85eb_ca87,
        0xffaf_b724_c12e_8b7c_9d55_8284_c6ed_2ad8,
    ),
    (
        1025,
        0x0123_4567_89ab_cdef,
        0xb568_be65_0248_fe55_3482_a33d_9946_262d,
    ),
    (
        1025,
        0xffff_ffff_ffff_ffff,
        0x12b5_eae4_a661_9db5_081f_8004_c1fa_1f89,
    ),
    (
        1088,
        0x0000_0000_0000_0000,
        0x1b5e_bcbb_8360_22ae_4967_18e9_794d_55f2,
    ),
    (
        2048,
        0x0000_0000_0000_0000,
        0x9e49_edbf_fb25_282e_ab36_d784_e19c_84bb,
    ),
    (
        2049,
        0x0000_0000_0000_0000,
        0x812b_c625_2840_563f_7532_9b2d_0a95_20db,
    ),
    (
        2500,
        0x0000_0000_0000_0000,
        0x4f2d_86e7_e2c3_668c_bb89_9737_ecef_5592,
    ),
    (
        1,
        0x0123_4567_89ab_cdef,
        0x9ceb_8e58_95cf_0ae5_14f8_8f26_ec92_08ae,
    ),
    (
        2,
        0x0123_4567_89ab_cdef,
        0xb831_1715_d05b_cbe4_9bdd_a04a_94e1_01a3,
    ),
    (
        3,
        0x0123_4567_89ab_cdef,
        0xa934_ddaf_b196_2ab9_db07_0bb2_154b_878d,
    ),
    (
        4,
        0x0123_4567_89ab_cdef,
        0x394f_1851_1e93_60b0_0359_9bab_c097_ae4c,
    ),
    (
        8,
        0x0123_4567_89ab_cdef,
        0x9bde_a4d9_1a26_ccec_aee9_97a3_8b22_90a7,
    ),
    (
        9,
        0x0123_4567_89ab_cdef,
        0x1612_552b_9e85_42f4_1744_d8e0_d88a_c707,
    ),
    (
        17,
        0x0123_4567_89ab_cdef,
        0x5c4a_c370_68e0_b1d5_318a_b993_e14a_08ac,
    ),
    (
        33,
        0x0123_4567_89ab_cdef,
        0xe825_1fb6_5a89_bc4d_32c9_0eee_c756_4233,
    ),
    (
        65,
        0x0123_4567_89ab_cdef,
        0x696e_9dbc_2255_f785_106c_366e_82c5_f3f1,
    ),
    (
        97,
        0x0123_4567_89ab_cdef,
        0xc5b9_865c_1a69_d0ee_733a_dc51_3de2_7bba,
    ),
    (
        129,
        0x0123_4567_89ab_cdef,
        0xd068_22db_cf63_99b1_f3a2_7b06_494c_2cb0,
    ),
    (
        160,
        0x0123_4567_89ab_cdef,
        0x176e_8608_9805_3dcf_d966_c877_5912_a2d2,
    ),
    (
        224,
        0x0123_4567_89ab_cdef,
        0x42b0_9a93_2fd4_13e1_94c0_a4db_7447_db82,
    ),
    (
        2048,
        0x0123_4567_89ab_cdef,
        0x0c99_dcf6_e407_f011_5ef6_7d07_3fc1_013a,
    ),
];

#[test]
fn xxh3_hash128_sample_buffer_and_seed_vectors() {
    for (len, seed, expected) in XXH3_SAMPLE_VECTORS {
        let buf = sample_bytes(len);
        assert_eq!(
            xxh3::hash128_with_seed(&buf, seed),
            expected,
            "hash128_with_seed(len={len}, seed={seed:#x})"
        );
        if seed == 0 {
            assert_eq!(xxh3::hash128(&buf), expected, "hash128(len={len})");
        }
    }
}
