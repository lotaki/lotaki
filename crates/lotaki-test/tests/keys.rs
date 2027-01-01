//! Integration tests for piece 1.7: key encoding, Unicode 17.0.0 NFC, and tree-key checks.

use lotaki_store::key::{
    CheckedKey, Decimal, Direction, IndexColumn, KeyError, KeyType, KeyValue, MetaKey, OnceTarget,
    RowEntry, RowKeyColumn, at_key, brought_key, check_at_key, check_range_bounds, check_tree_key,
    encode_index_values, encode_row_key, encode_value, index_key, is_nfc_17, link_key, meta_key,
    nfc_17, once_key, past_key, past_order_key, plugin_key, row_entry_key, row_part_key,
    table_from_number, table_number, unique_key,
};
use lotaki_store::{Lsn, Table};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fs;
use std::path::Path;

struct CountingAlloc;

thread_local! {
    static ALLOC_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static ALLOC_BYTES: Cell<usize> = const { Cell::new(0) };
}

fn record_alloc(size: usize) {
    let _ = ALLOC_ACTIVE.try_with(|active| {
        if active.get() {
            let _ = ALLOC_BYTES.try_with(|bytes| {
                bytes.set(bytes.get().saturating_add(size));
            });
        }
    });
}

// SAFETY: Every allocation, deallocation, and reallocation delegates directly to `std::alloc::System`
// with unchanged layout and pointer invariants; TLS counting only reads and updates thread-local cells.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size());
        // SAFETY: Forwarded unchanged from caller to `System::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size());
        // SAFETY: Forwarded unchanged from caller to `System::alloc_zeroed`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Forwarded unchanged from caller to `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_alloc(new_size);
        // SAFETY: Forwarded unchanged from caller to `System::realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

struct ActiveGuard;

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        ALLOC_ACTIVE.with(|active| active.set(false));
    }
}

fn measure_alloc<T>(f: impl FnOnce() -> T) -> (T, usize) {
    ALLOC_BYTES.with(|bytes| bytes.set(0));
    ALLOC_ACTIVE.with(|active| active.set(true));
    let guard = ActiveGuard;
    let out = f();
    drop(guard);
    let used = ALLOC_BYTES.with(Cell::get);
    (out, used)
}

const ALL_TABLES: [(Table, u8, &str); 11] = [
    (Table::Meta, 1, "meta"),
    (Table::Row, 2, "row"),
    (Table::Unique, 3, "unique"),
    (Table::Index, 4, "index"),
    (Table::Link, 5, "link"),
    (Table::Plugin, 6, "plugin"),
    (Table::Block, 7, "block"),
    (Table::Past, 8, "past"),
    (Table::PastOrder, 9, "past_order"),
    (Table::Brought, 11, "brought"),
    (Table::Once, 12, "once"),
];

const INNER_TABLES: [(Table, u8, usize); 6] = [
    (Table::Row, 2, 14),
    (Table::Unique, 3, 13),
    (Table::Index, 4, 14),
    (Table::Link, 5, 14),
    (Table::Plugin, 6, 15),
    (Table::Block, 7, 13),
];

const TEN_POW_38: u128 = 100_000_000_000_000_000_000_000_000_000_000_000_000;
const MAX_DECIMAL_UNSCALED: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

// ---------------------------------------------------------------------------
// Minimal in-test JSON parser (supports \uXXXX and UTF-16 surrogate pairs)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    fn as_str(&self) -> &str {
        match self {
            Self::Str(s) => s,
            other => panic!("expected JSON string, got {other:?}"),
        }
    }

    fn as_i64(&self) -> i64 {
        match self {
            Self::Int(n) => *n,
            other => panic!("expected JSON integer, got {other:?}"),
        }
    }

    fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            other => panic!("expected JSON bool, got {other:?}"),
        }
    }

    fn as_array(&self) -> &[Json] {
        match self {
            Self::Array(items) => items,
            other => panic!("expected JSON array, got {other:?}"),
        }
    }

    fn as_object(&self) -> &BTreeMap<String, Json> {
        match self {
            Self::Object(map) => map,
            other => panic!("expected JSON object, got {other:?}"),
        }
    }

    fn field(&self, key: &str) -> &Json {
        self.as_object()
            .get(key)
            .unwrap_or_else(|| panic!("missing JSON field `{key}`"))
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> Json {
        let mut parser = Self {
            bytes: input.as_bytes(),
            pos: 0,
        };
        let value = parser.parse_value();
        parser.skip_ws();
        assert_eq!(parser.pos, parser.bytes.len(), "trailing JSON bytes");
        value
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

    fn peek(&self) -> u8 {
        self.bytes[self.pos]
    }

    fn bump(&mut self) -> u8 {
        let b = self.bytes[self.pos];
        self.pos += 1;
        b
    }

    fn expect(&mut self, expected: u8) {
        let got = self.bump();
        assert_eq!(got, expected, "expected byte {expected} at {}", self.pos);
    }

    fn parse_value(&mut self) -> Json {
        self.skip_ws();
        match self.peek() {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => Json::Str(self.parse_string()),
            b't' => {
                self.expect_bytes(b"true");
                Json::Bool(true)
            }
            b'f' => {
                self.expect_bytes(b"false");
                Json::Bool(false)
            }
            b'n' => {
                self.expect_bytes(b"null");
                Json::Null
            }
            b'-' | b'0'..=b'9' => Json::Int(self.parse_int()),
            other => panic!("unexpected JSON byte {other} at {}", self.pos),
        }
    }

    fn expect_bytes(&mut self, lit: &[u8]) {
        let end = self.pos + lit.len();
        assert_eq!(&self.bytes[self.pos..end], lit, "unexpected JSON literal");
        self.pos = end;
    }

    fn parse_object(&mut self) -> Json {
        self.expect(b'{');
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == b'}' {
            self.bump();
            return Json::Object(map);
        }
        loop {
            self.skip_ws();
            let key = self.parse_string();
            self.skip_ws();
            self.expect(b':');
            let val = self.parse_value();
            map.insert(key, val);
            self.skip_ws();
            match self.bump() {
                b',' => {}
                b'}' => return Json::Object(map),
                other => panic!("expected ',' or '}}' in JSON object, got {other}"),
            }
        }
    }

    fn parse_array(&mut self) -> Json {
        self.expect(b'[');
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == b']' {
            self.bump();
            return Json::Array(items);
        }
        loop {
            items.push(self.parse_value());
            self.skip_ws();
            match self.bump() {
                b',' => {}
                b']' => return Json::Array(items),
                other => panic!("expected ',' or ']' in JSON array, got {other}"),
            }
        }
    }

    fn parse_hex4(&mut self) -> u16 {
        let slice = &self.bytes[self.pos..self.pos + 4];
        self.pos += 4;
        let text = std::str::from_utf8(slice).expect("valid hex escape UTF-8");
        u16::from_str_radix(text, 16).expect("valid hex escape digits")
    }

    fn parse_string(&mut self) -> String {
        self.expect(b'"');
        let mut out = String::new();
        loop {
            let b = self.bump();
            if b == b'"' {
                return out;
            }
            if b == b'\\' {
                match self.bump() {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let first = self.parse_hex4();
                        if (0xD800..=0xDBFF).contains(&first) {
                            self.expect(b'\\');
                            self.expect(b'u');
                            let second = self.parse_hex4();
                            assert!(
                                (0xDC00..=0xDFFF).contains(&second),
                                "expected low surrogate, got {second:#x}"
                            );
                            let high = u32::from(first - 0xD800);
                            let low = u32::from(second - 0xDC00);
                            let cp = 0x1_0000 + (high << 10) + low;
                            out.push(char::from_u32(cp).expect("valid surrogate pair scalar"));
                        } else {
                            assert!(
                                !(0xDC00..=0xDFFF).contains(&first),
                                "unexpected lone low surrogate {first:#x}"
                            );
                            out.push(
                                char::from_u32(u32::from(first)).expect("valid BMP scalar value"),
                            );
                        }
                    }
                    other => panic!("unexpected JSON escape byte {other}"),
                }
            } else if b < 0x80 {
                out.push(char::from(b));
            } else {
                let start = self.pos - 1;
                let width = match b {
                    0xC0..=0xDF => 2,
                    0xE0..=0xEF => 3,
                    0xF0..=0xF7 => 4,
                    _ => panic!("invalid UTF-8 lead byte {b:#x}"),
                };
                let end = start + width;
                let chunk = std::str::from_utf8(&self.bytes[start..end]).expect("valid UTF-8 char");
                out.push_str(chunk);
                self.pos = end;
            }
        }
    }

    fn parse_int(&mut self) -> i64 {
        let start = self.pos;
        if self.peek() == b'-' {
            self.bump();
        }
        while let Some(b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).expect("ASCII int");
        text.parse::<i64>()
            .unwrap_or_else(|e| panic!("bad JSON int {text}: {e}"))
    }
}

fn load_vector_json(name: &str) -> Json {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/spec/cases/format")
        .join(name);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    JsonParser::parse(&text)
}

fn decode_hex(hex: &str) -> Vec<u8> {
    assert!(
        hex.len().is_multiple_of(2),
        "hex string has odd length {}",
        hex.len()
    );
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        out.push((nibble(pair[0]) << 4) | nibble(pair[1]));
    }
    out
}

fn nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => panic!("invalid hex byte {b}"),
    }
}

fn parse_codepoints(spec: &str) -> String {
    let mut out = String::new();
    for part in spec.split_whitespace() {
        let cp = u32::from_str_radix(part, 16)
            .unwrap_or_else(|e| panic!("bad codepoint hex {part}: {e}"));
        out.push(char::from_u32(cp).unwrap_or_else(|| panic!("invalid scalar {cp:#x}")));
    }
    out
}

fn parse_rational_decimal(spec: &str, scale: u8) -> Decimal {
    let (num_str, den_str) = match spec.split_once('/') {
        Some((n, d)) => (n, d),
        None => (spec, "1"),
    };
    let num = num_str
        .parse::<i128>()
        .unwrap_or_else(|e| panic!("bad decimal numerator {num_str}: {e}"));
    let den = den_str
        .parse::<u128>()
        .unwrap_or_else(|e| panic!("bad decimal denominator {den_str}: {e}"));
    let power = 10_u128.pow(u32::from(scale));
    assert_eq!(
        power % den,
        0,
        "denominator {den} does not divide 10^{scale}"
    );
    let factor = i128::try_from(power / den).expect("factor fits i128");
    let unscaled = num
        .checked_mul(factor)
        .unwrap_or_else(|| panic!("rational {spec} overflows i128 at scale {scale}"));
    Decimal::new(unscaled, scale).unwrap_or_else(|e| panic!("Decimal::new failed for {spec}: {e}"))
}

fn parse_float(spec: &str) -> f64 {
    match spec {
        "inf" => f64::INFINITY,
        "-inf" => f64::NEG_INFINITY,
        other => other
            .parse::<f64>()
            .unwrap_or_else(|e| panic!("bad float {other}: {e}")),
    }
}

fn parse_uuid(hex: &str) -> [u8; 16] {
    let bytes = decode_hex(hex);
    bytes.try_into().expect("uuid must be 16 bytes")
}

fn dec(unscaled: i128, scale: u8) -> Decimal {
    Decimal::new(unscaled, scale).expect("valid test decimal")
}

fn be_u64(v: u64) -> [u8; 8] {
    v.to_be_bytes()
}

fn be_u32(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

fn be_u16(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

fn concat(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in parts {
        out.extend_from_slice(p);
    }
    out
}

fn encode_one(ty: KeyType, value: KeyValue<'_>, dir: Direction) -> Vec<u8> {
    let mut out = Vec::new();
    encode_value(ty, value, dir, &mut out).expect("value encodes");
    out
}

fn sample_row_key() -> Vec<u8> {
    concat(&[&[0x01], b"c-9", &[0x00, 0x00]])
}

fn sample_inner_key(table: Table, tenant: u64) -> Vec<u8> {
    let t = be_u64(tenant);
    match table {
        Table::Row => concat(&[&t, &be_u32(1024), &sample_row_key(), &[0]]),
        Table::Unique => concat(&[&t, &be_u32(5), &sample_row_key()]),
        Table::Index => concat(&[&t, &be_u32(5), &[0x01, b'x', 0x00, 0x00], &sample_row_key()]),
        Table::Link => concat(&[&t, &be_u32(5), &sample_row_key(), &sample_row_key()]),
        Table::Plugin => concat(&[&t, &be_u32(5), &[0x01, 0x00, 0x00]]),
        Table::Block => concat(&[&t, &be_u32(5), &[0x42]]),
        other => panic!("not an inner table: {other:?}"),
    }
}

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.0 = x;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    fn range(&mut self, upper: usize) -> usize {
        let idx = self.next_u64() % u64::try_from(upper).expect("upper fits u64");
        usize::try_from(idx).expect("index fits usize")
    }

    fn chance(&mut self, pct: u64) -> bool {
        (self.next_u64() % 100) < pct
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(u8::try_from(self.next_u64() & 0xFF).expect("byte"));
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Table numbers
// ---------------------------------------------------------------------------

#[test]
fn table_numbers_round_trip() {
    let mut mapped = HashSet::new();
    for (table, num, _) in ALL_TABLES {
        assert_eq!(table_number(table), num, "table_number({table:?})");
        assert_eq!(
            table_from_number(num),
            Some(table),
            "table_from_number({num})"
        );
        mapped.insert(num);
    }
    for n in 0..=u8::MAX {
        if !mapped.contains(&n) {
            assert_eq!(table_from_number(n), None, "unmapped tree number {n}");
        }
    }
    assert_eq!(table_from_number(0), None);
    assert_eq!(table_from_number(10), None);
    assert_eq!(table_from_number(13), None);
    assert_eq!(table_from_number(255), None);
}

// ---------------------------------------------------------------------------
// Spec JSON vectors: keys.json and tree_keys.json
// ---------------------------------------------------------------------------

#[test]
fn keys_json_vectors_match_byte_for_byte() {
    let root = load_vector_json("keys.json");
    let entries = root.as_array();
    assert_eq!(entries.len(), 270, "expected 270 vectors in keys.json");

    for (idx, entry) in entries.iter().enumerate() {
        let kind = entry.field("kind").as_array();
        let kind_name = kind[0].as_str();
        let dir = if entry.field("descending").as_bool() {
            Direction::Desc
        } else {
            Direction::Asc
        };
        let expected = decode_hex(entry.field("key").as_str());
        let raw_val = entry.field("value");

        let (ty, owned_bytes): (KeyType, Vec<u8>) = match kind_name {
            "bool" => (KeyType::Bool, Vec::new()),
            "int" => (KeyType::Int, Vec::new()),
            "date" => (KeyType::Date, Vec::new()),
            "time" => (KeyType::Time, Vec::new()),
            "decimal" => {
                assert_eq!(kind[1].as_i64(), i64::from(Decimal::MAX_DIGITS));
                let scale = u8::try_from(kind[2].as_i64()).expect("scale fits u8");
                (KeyType::Decimal { scale }, Vec::new())
            }
            "float" => (KeyType::Float, Vec::new()),
            "uuid" => (KeyType::Uuid, Vec::new()),
            "text" => (KeyType::Text, Vec::new()),
            "bytes" => {
                let bytes = match raw_val {
                    Json::Null => Vec::new(),
                    Json::Str(hex) => decode_hex(hex),
                    other => panic!("unexpected bytes vector value {other:?}"),
                };
                (KeyType::Bytes, bytes)
            }
            other => panic!("unknown kind {other}"),
        };

        let val = match (ty, raw_val) {
            (_, Json::Null) => KeyValue::Null,
            (KeyType::Bool, Json::Bool(b)) => KeyValue::Bool(*b),
            (KeyType::Int, Json::Int(n)) => KeyValue::Int(*n),
            (KeyType::Date, Json::Int(n)) => {
                KeyValue::Date(i32::try_from(*n).expect("date fits i32"))
            }
            (KeyType::Time, Json::Int(n)) => KeyValue::Time(*n),
            (KeyType::Decimal { scale }, Json::Str(s)) => {
                KeyValue::Decimal(parse_rational_decimal(s, scale))
            }
            (KeyType::Float, Json::Str(s)) => KeyValue::Float(parse_float(s)),
            (KeyType::Uuid, Json::Str(hex)) => KeyValue::Uuid(parse_uuid(hex)),
            (KeyType::Text, Json::Str(s)) => KeyValue::Text(s),
            (KeyType::Bytes, Json::Str(_)) => KeyValue::Bytes(&owned_bytes),
            other => panic!("vector {idx} type/value mismatch: {other:?}"),
        };

        let got = encode_one(ty, val, dir);
        assert_eq!(
            got, expected,
            "keys.json vector {idx} ({kind_name}, {dir:?})"
        );
    }
}

fn checked_key(content_table: Table, row_part: Option<u8>, filed_at: Option<Lsn>) -> CheckedKey {
    CheckedKey {
        content_table,
        row_part,
        filed_at,
    }
}

fn col_rk(ty: KeyType, value: KeyValue<'_>, dir: Direction, sealed: bool) -> RowKeyColumn<'_> {
    RowKeyColumn {
        ty,
        value,
        dir,
        sealed,
    }
}

fn col_ix(ty: KeyType, value: KeyValue<'_>, dir: Direction) -> IndexColumn<'_> {
    IndexColumn { ty, value, dir }
}

#[test]
fn tree_keys_json_vectors_match_and_validate() {
    let root = load_vector_json("tree_keys.json");
    let entries = root.as_array();
    assert_eq!(entries.len(), 6, "expected 6 vectors in tree_keys.json");

    let rk = encode_row_key(&[col_rk(
        KeyType::Text,
        KeyValue::Text("c-9"),
        Direction::Asc,
        false,
    )])
    .expect("row key c-9");
    let actor = encode_row_key(&[col_rk(
        KeyType::Int,
        KeyValue::Int(1),
        Direction::Asc,
        false,
    )])
    .expect("actor row key 1");
    let todo = encode_index_values(
        &[col_ix(
            KeyType::Text,
            KeyValue::Text("todo"),
            Direction::Asc,
        )],
        false,
    )
    .expect("index values ok")
    .expect("index values non-null");

    let row_k = row_part_key(20, 1024, &rk, 0).expect("row part key");
    let entry_k =
        row_entry_key(20, 1024, &rk, 128, 3, RowEntry::DocEdit(9)).expect("row entry key");
    let index_k = index_key(20, 5, &todo, &rk).expect("index key");
    let past_k = past_key(Table::Row, &row_k, Lsn(300)).expect("past key");
    let order_k = past_order_key(Lsn(250), Table::Row, &row_k, Lsn(300)).expect("past_order key");
    let fp: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let once_k = once_key(
        20,
        OnceTarget::WriteKey {
            fingerprint: fp,
            actor_row_key: &actor,
        },
    )
    .expect("once key");

    let built = [
        (
            "row",
            Table::Row,
            false,
            row_k,
            checked_key(Table::Row, Some(0), None),
        ),
        (
            "row",
            Table::Row,
            true,
            entry_k,
            checked_key(Table::Row, Some(128), None),
        ),
        (
            "index",
            Table::Index,
            false,
            index_k,
            checked_key(Table::Index, None, None),
        ),
        (
            "past",
            Table::Past,
            false,
            past_k,
            checked_key(Table::Row, Some(0), Some(Lsn(300))),
        ),
        (
            "past_order",
            Table::PastOrder,
            false,
            order_k,
            checked_key(Table::Row, Some(0), Some(Lsn(300))),
        ),
        (
            "once",
            Table::Once,
            false,
            once_k,
            checked_key(Table::Once, None, None),
        ),
    ];

    for (idx, (entry, (tree_name, table, is_entry, key_bytes, expected_checked))) in
        entries.iter().zip(built.iter()).enumerate()
    {
        assert_eq!(entry.field("tree").as_str(), *tree_name);
        let expected_hex = decode_hex(entry.field("key").as_str());
        assert_eq!(*key_bytes, expected_hex, "tree_keys.json vector {idx}");
        let checked = check_tree_key(*table, key_bytes, Lsn(300), *is_entry)
            .unwrap_or_else(|e| panic!("check_tree_key failed on vector {idx}: {e}"));
        assert_eq!(checked, *expected_checked, "tree_keys.json checked {idx}");
    }
}

// ---------------------------------------------------------------------------
// Unicode 17.0.0 NFC tests
// ---------------------------------------------------------------------------

// covers: é typed two different ways
#[test]
fn nfc_vectors_and_e_acute_equivalence() {
    let decomposed = "e\u{0301}";
    let composed = "\u{00E9}";
    assert_eq!(nfc_17(decomposed), composed);
    assert_eq!(nfc_17(composed), composed);
    assert!(!is_nfc_17(decomposed));
    assert!(is_nfc_17(composed));
    assert_eq!(
        encode_one(KeyType::Text, KeyValue::Text(decomposed), Direction::Asc),
        encode_one(KeyType::Text, KeyValue::Text(composed), Direction::Asc)
    );
    assert_eq!(
        encode_one(KeyType::Text, KeyValue::Text(decomposed), Direction::Desc),
        encode_one(KeyType::Text, KeyValue::Text(composed), Direction::Desc)
    );
    assert_ne!(
        encode_one(
            KeyType::Bytes,
            KeyValue::Bytes(decomposed.as_bytes()),
            Direction::Asc
        ),
        encode_one(
            KeyType::Bytes,
            KeyValue::Bytes(composed.as_bytes()),
            Direction::Asc
        )
    );

    let root = load_vector_json("nfc.json");
    assert_eq!(root.field("unicode").as_str(), "17.0.0");

    let changes = root.field("changes").as_array();
    assert_eq!(changes.len(), 1_120);
    for (idx, row) in changes.iter().enumerate() {
        let pair = row.as_array();
        let src = parse_codepoints(pair[0].as_str());
        let dst = parse_codepoints(pair[1].as_str());
        assert_eq!(nfc_17(&src), dst, "nfc changes[{idx}]");
        assert!(!is_nfc_17(&src), "nfc changes[{idx}] src must not be NFC");
        assert!(is_nfc_17(&dst), "nfc changes[{idx}] dst must be NFC");
    }

    let pairs = root.field("pairs").as_array();
    assert_eq!(pairs.len(), 1_046);
    for (idx, row) in pairs.iter().enumerate() {
        let pair = row.as_array();
        let src = parse_codepoints(pair[0].as_str());
        let dst = parse_codepoints(pair[1].as_str());
        assert_eq!(nfc_17(&src), dst, "nfc pairs[{idx}]");
        assert_eq!(is_nfc_17(&src), src == dst, "is_nfc_17 pairs[{idx}]");
        assert!(is_nfc_17(&dst), "is_nfc_17 pairs[{idx}] dst");
    }

    let classes = root.field("classes").as_object();
    assert_eq!(classes.len(), 55);

    let mixed = root.field("mixed").as_array();
    assert_eq!(mixed.len(), 2_000);
    for (idx, row) in mixed.iter().enumerate() {
        let pair = row.as_array();
        let src = parse_codepoints(pair[0].as_str());
        let dst = parse_codepoints(pair[1].as_str());
        assert_eq!(nfc_17(&src), dst, "nfc mixed[{idx}]");
        assert_eq!(is_nfc_17(&src), src == dst, "is_nfc_17 mixed[{idx}]");
        assert!(is_nfc_17(&dst), "is_nfc_17 mixed[{idx}] dst");
    }
}

#[test]
fn nfc_hangul_and_fast_paths() {
    const S_BASE: u32 = 0xAC00;
    const L_BASE: u32 = 0x1100;
    const V_BASE: u32 = 0x1161;
    const T_BASE: u32 = 0x11A7;
    const N_COUNT: u32 = 21 * 28;
    const T_COUNT: u32 = 28;
    const S_COUNT: u32 = 11_172;

    let mut buf = String::with_capacity(16);
    let mut syl_str = String::with_capacity(4);
    for s_index in 0..S_COUNT {
        let syllable = char::from_u32(S_BASE + s_index).expect("valid Hangul syllable");
        let l = char::from_u32(L_BASE + s_index / N_COUNT).expect("valid L Jamo");
        let v = char::from_u32(V_BASE + (s_index % N_COUNT) / T_COUNT).expect("valid V Jamo");
        let t_index = s_index % T_COUNT;

        syl_str.clear();
        syl_str.push(syllable);
        assert!(is_nfc_17(&syl_str), "Hangul syllable {s_index} is NFC");
        assert_eq!(nfc_17(&syl_str), syl_str);

        buf.clear();
        buf.push(l);
        buf.push(v);
        if t_index == 0 {
            assert!(!is_nfc_17(&buf), "LV {s_index} is not NFC");
            assert_eq!(nfc_17(&buf), syl_str, "LV {s_index} composes");
        } else {
            let t = char::from_u32(T_BASE + t_index).expect("valid T Jamo");
            let lv = char::from_u32(S_BASE + s_index - t_index).expect("valid LV");
            buf.push(t);
            assert!(!is_nfc_17(&buf), "LVT {s_index} is not NFC");
            assert_eq!(nfc_17(&buf), syl_str, "LVT {s_index} composes");

            buf.clear();
            buf.push(lv);
            buf.push(t);
            assert!(!is_nfc_17(&buf), "LV+T {s_index} is not NFC");
            assert_eq!(nfc_17(&buf), syl_str, "LV+T {s_index} composes");
        }
    }

    // Non-composing Hangul neighbors and blocked Jamo.
    for kept in [
        "\u{1100}\u{1160}",
        "\u{1100}\u{1176}",
        "\u{10FF}\u{1161}",
        "\u{1113}\u{1161}",
        "\u{AC00}\u{11A7}",
        "\u{AC00}\u{11C3}",
        "\u{D7A4}\u{11A8}",
        "\u{AC00}\u{1161}",
        "\u{1100}\u{11A8}",
        "\u{1161}\u{11A8}",
        "\u{AC01}\u{11A8}",
        "\u{1100}\u{0300}\u{1161}",
        "\u{AC00}\u{0300}\u{11A8}",
    ] {
        assert!(is_nfc_17(kept), "expected NFC for {kept:?}");
        assert_eq!(nfc_17(kept), kept);
    }

    // Empty, ASCII fast path, long ASCII prefix before non-NFC/NFC, and unassigned scalars.
    assert!(is_nfc_17(""));
    assert_eq!(nfc_17(""), "");
    let ascii = "\0hello world\x7f".repeat(20);
    assert!(is_nfc_17(&ascii));
    assert_eq!(nfc_17(&ascii), ascii);

    let long_nfc = format!("{}\u{00E9}", "a".repeat(200));
    assert!(is_nfc_17(&long_nfc));
    assert_eq!(nfc_17(&long_nfc), long_nfc);

    let long_non_nfc = format!("{}e\u{0301}", "a".repeat(200));
    assert!(!is_nfc_17(&long_non_nfc));
    assert_eq!(nfc_17(&long_non_nfc), long_nfc);

    for unassigned in ["\u{0378}", "\u{0379}", "\u{10FFFF}", "\u{E0FFF}"] {
        assert!(is_nfc_17(unassigned));
        assert_eq!(nfc_17(unassigned), unassigned);
    }
    assert_eq!(
        nfc_17("\u{10FFFF}\u{0300}\u{0316}"),
        "\u{10FFFF}\u{0316}\u{0300}"
    );
    assert!(!is_nfc_17("\u{10FFFF}\u{0300}\u{0316}"));
    assert!(is_nfc_17("\u{10FFFF}\u{0316}\u{0300}"));
    // ccc 220 does not block ccc 230: reorders and composes 'a' + U+0300 into U+00E0.
    assert_eq!(nfc_17("a\u{0300}\u{0316}"), "\u{00E0}\u{0316}");
    assert_eq!(nfc_17("a\u{0316}\u{0300}"), "\u{00E0}\u{0316}");
    assert!(!is_nfc_17("a\u{0300}\u{0316}"));
    assert!(!is_nfc_17("a\u{0316}\u{0300}"));
    assert!(is_nfc_17("\u{00E0}\u{0316}"));
    // Equal combining class 230 blocks composition with starter 'a'.
    assert_eq!(nfc_17("a\u{030B}\u{0300}"), "a\u{030B}\u{0300}");
    assert!(is_nfc_17("a\u{030B}\u{0300}"));
}

#[test]
fn nfc_extra_table_test_classes_not_in_changes() {
    let root = load_vector_json("nfc.json");
    let changes: HashSet<u32> = root
        .field("changes")
        .as_array()
        .iter()
        .map(|row| u32::from_str_radix(row.as_array()[0].as_str(), 16).expect("hex cp"))
        .collect();

    let classes = root.field("classes").as_object();
    let mut reps: Vec<(u16, char)> = Vec::with_capacity(classes.len());
    let mut non_change_chars: Vec<(u16, char)> = Vec::new();
    for (cls_str, list) in classes {
        let cls = cls_str.parse::<u16>().expect("ccc integer");
        let mut rep: Option<char> = None;
        for item in list.as_array() {
            let cp = u32::from_str_radix(item.as_str(), 16).expect("class cp hex");
            if !changes.contains(&cp) {
                let ch = char::from_u32(cp).expect("valid class scalar");
                if rep.is_none() {
                    rep = Some(ch);
                }
                non_change_chars.push((cls, ch));
            }
        }
        reps.push((cls, rep.expect("class has representative outside changes")));
    }
    assert_eq!(reps.len(), 55);
    assert_eq!(non_change_chars.len(), 964);

    let mut inp = String::with_capacity(16);
    let mut exp = String::with_capacity(16);
    for (cls_c, ch) in non_change_chars {
        for &(cls_r, rep) in &reps {
            for (first_cls, first, second_cls, second) in
                [(cls_c, ch, cls_r, rep), (cls_r, rep, cls_c, ch)]
            {
                inp.clear();
                inp.push('\u{10FFFF}');
                inp.push(first);
                inp.push(second);

                exp.clear();
                exp.push('\u{10FFFF}');
                if first_cls <= second_cls {
                    exp.push(first);
                    exp.push(second);
                } else {
                    exp.push(second);
                    exp.push(first);
                }

                assert_eq!(
                    nfc_17(&inp),
                    exp,
                    "class reorder failed for ({first_cls}, U+{:X}) and ({second_cls}, U+{:X})",
                    first as u32,
                    second as u32
                );
                assert_eq!(is_nfc_17(&inp), inp == exp);
            }
        }
    }
}

#[test]
fn nfc_extra_table_test_all_other_scalars_between_marks() {
    let root = load_vector_json("nfc.json");
    let mut excluded = HashSet::new();
    for row in root.field("changes").as_array() {
        let cp = u32::from_str_radix(row.as_array()[0].as_str(), 16).expect("change cp hex");
        excluded.insert(cp);
    }
    for list in root.field("classes").as_object().values() {
        for item in list.as_array() {
            let cp = u32::from_str_radix(item.as_str(), 16).expect("class cp hex");
            excluded.insert(cp);
        }
    }

    let mut buf = String::with_capacity(16);
    let mut checked = 0usize;
    for cp in 0..=0x10_FFFF_u32 {
        if (0xD800..=0xDFFF).contains(&cp) || excluded.contains(&cp) {
            continue;
        }
        let ch = char::from_u32(cp).expect("valid Unicode scalar");
        buf.clear();
        buf.push('\u{0346}');
        buf.push(ch);
        buf.push('\u{0316}');
        assert!(
            is_nfc_17(&buf),
            "expected U+{cp:04X} to stay starter between U+0346 and U+0316"
        );
        assert_eq!(
            nfc_17(&buf),
            buf,
            "U+{cp:04X} changed between U+0346 and U+0316"
        );
        checked += 1;
    }
    assert_eq!(checked, 1_109_980);
}

#[test]
fn nfc_extra_table_test_composing_pair_seconds() {
    let root = load_vector_json("nfc.json");
    let mut single_pairs: Vec<(char, char, char)> = Vec::new();
    let mut seen_seconds = HashSet::new();
    let mut seconds: Vec<char> = Vec::new();

    for row in root.field("pairs").as_array() {
        let pair = row.as_array();
        let src = parse_codepoints(pair[0].as_str());
        let dst = parse_codepoints(pair[1].as_str());
        let dst_chars: Vec<char> = dst.chars().collect();
        if dst_chars.len() == 1 {
            let src_chars: Vec<char> = src.chars().collect();
            assert_eq!(src_chars.len(), 2);
            let a = src_chars[0];
            let b = src_chars[1];
            single_pairs.push((a, b, dst_chars[0]));
            if seen_seconds.insert(b) {
                seconds.push(b);
            }
        }
    }
    assert_eq!(single_pairs.len(), 961);
    assert_eq!(seconds.len(), 72);

    let mut lhs = String::with_capacity(16);
    let mut rhs = String::with_capacity(16);
    for (a, b, target) in single_pairs {
        for &second in &seconds {
            lhs.clear();
            lhs.push(target);
            lhs.push(second);

            rhs.clear();
            rhs.push(a);
            rhs.push(b);
            rhs.push(second);

            assert_eq!(
                nfc_17(&lhs),
                nfc_17(&rhs),
                "pair mismatch U+{:X} U+{:X} -> U+{:X} followed by U+{:X}",
                a as u32,
                b as u32,
                target as u32,
                second as u32
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Decimal::new and Decimal::parse
// ---------------------------------------------------------------------------

#[test]
fn decimal_new_bounds_and_accessors() {
    assert_eq!(Decimal::MAX_DIGITS, 38);
    assert_eq!(Decimal::MAX_SCALE, 38);

    let zero = Decimal::new(0, 0).expect("0 at scale 0");
    assert_eq!(zero.unscaled(), 0);
    assert_eq!(zero.scale(), 0);

    let max_pos = Decimal::new(MAX_DECIMAL_UNSCALED, 38).expect("10^38 - 1 at scale 38");
    assert_eq!(max_pos.unscaled(), MAX_DECIMAL_UNSCALED);
    assert_eq!(max_pos.scale(), 38);

    let max_neg = Decimal::new(-MAX_DECIMAL_UNSCALED, 38).expect("-(10^38 - 1) at scale 38");
    assert_eq!(max_neg.unscaled(), -MAX_DECIMAL_UNSCALED);
    assert_eq!(max_neg.scale(), 38);

    assert_eq!(Decimal::new(0, 39), Err(KeyError::ScaleOutOfRange));
    assert_eq!(Decimal::new(i128::MAX, 39), Err(KeyError::ScaleOutOfRange));
    assert_eq!(Decimal::new(i128::MIN, 39), Err(KeyError::ScaleOutOfRange));

    let ten_38 = i128::try_from(TEN_POW_38).expect("10^38 fits i128");
    assert_eq!(Decimal::new(ten_38, 0), Err(KeyError::DecimalOverflow));
    assert_eq!(Decimal::new(-ten_38, 0), Err(KeyError::DecimalOverflow));
    assert_eq!(Decimal::new(ten_38, 38), Err(KeyError::DecimalOverflow));
    assert_eq!(Decimal::new(i128::MAX, 0), Err(KeyError::DecimalOverflow));
    assert_eq!(Decimal::new(i128::MIN, 0), Err(KeyError::DecimalOverflow));
}

#[test]
fn decimal_parse_valid_and_rejected_cases() {
    let valid_cases = [
        ("0", 0u8, 0i128),
        ("-0", 0, 0),
        ("0.0", 2, 0),
        ("-0.00", 2, 0),
        ("0.05", 2, 5),
        ("-0.05", 2, -5),
        ("1.2", 3, 1200),
        ("1.23", 2, 123),
        ("-42", 4, -420_000),
    ];
    for (text, scale, want) in valid_cases {
        let got = Decimal::parse(text, scale)
            .unwrap_or_else(|e| panic!("Decimal::parse({text:?}, {scale}) failed: {e}"));
        assert_eq!(got.unscaled(), want, "parse({text:?}, {scale})");
        assert_eq!(got.scale(), scale);
    }

    let min_frac = format!("0.{}1", "0".repeat(37));
    assert_eq!(Decimal::parse(&min_frac, 38).expect("10^-38").unscaled(), 1);
    let zero_38 = format!("0.{}", "0".repeat(38));
    assert_eq!(Decimal::parse(&zero_38, 38).expect("0.0*38").unscaled(), 0);
    let max_int = "9".repeat(38);
    assert_eq!(
        Decimal::parse(&max_int, 0).expect("9*38").unscaled(),
        MAX_DECIMAL_UNSCALED
    );
    let min_int = format!("-{}", "9".repeat(38));
    assert_eq!(
        Decimal::parse(&min_int, 0).expect("-9*38").unscaled(),
        -MAX_DECIMAL_UNSCALED
    );

    // ScaleOutOfRange runs before syntax checks.
    assert_eq!(Decimal::parse("+1", 39), Err(KeyError::ScaleOutOfRange));
    assert_eq!(Decimal::parse("", 39), Err(KeyError::ScaleOutOfRange));

    let bad_syntax_40x = format!("{}x", "1".repeat(40));
    let bad_syntax_40frac = format!("{}.123", "1".repeat(40));
    for (text, scale) in [
        ("+1", 0u8),
        (".5", 2),
        ("1.", 2),
        ("1e3", 0),
        ("1.500", 2),
        ("00", 0),
        ("01", 0),
        ("-01", 0),
        ("", 0),
        ("-", 0),
        (" 1", 0),
        ("1 ", 0),
        ("1.2", 0),
        ("1..2", 2),
        ("-00", 2),
        (bad_syntax_40x.as_str(), 0),
        (bad_syntax_40frac.as_str(), 2),
    ] {
        assert_eq!(
            Decimal::parse(text, scale),
            Err(KeyError::BadDecimalText),
            "parse({text:?}, {scale})"
        );
    }

    let over_39 = "1".repeat(39);
    let over_scaled = format!("1{}", "0".repeat(38));
    for (text, scale) in [
        (over_39.as_str(), 0u8),
        (over_scaled.as_str(), 38),
        ("10000000000000000000000000000000000000", 1),
    ] {
        assert_eq!(
            Decimal::parse(text, scale),
            Err(KeyError::DecimalOverflow),
            "overflow parse({text:?}, {scale})"
        );
    }
    check_decimal_parse_review_edges();
}

fn check_decimal_parse_review_edges() {
    for (text, scale) in [
        ("\u{0661}", 0u8),
        ("\u{2212}1", 0),
        ("1\0", 0),
        ("1_0", 0),
        ("0.0", 0),
        ("1.00", 1),
        ("-00.5", 1),
        ("01.5", 1),
        ("-01.5", 1),
        ("0.", 1),
        (".0", 1),
        (".", 1),
        ("-.", 1),
        ("--1", 0),
        ("1.2.3", 2),
    ] {
        assert_eq!(
            Decimal::parse(text, scale),
            Err(KeyError::BadDecimalText),
            "edge parse({text:?}, {scale})"
        );
    }
    let neg_zero_38 = format!("-0.{}", "0".repeat(38));
    let parsed_zero = Decimal::parse(&neg_zero_38, 38).expect("-0.0*38 valid");
    assert_eq!(parsed_zero.unscaled(), 0);
    assert_eq!(parsed_zero.scale(), 38);

    let one_over_38 = format!("1.{}", "0".repeat(38));
    assert_eq!(
        Decimal::parse(&one_over_38, 38),
        Err(KeyError::DecimalOverflow)
    );
}

// ---------------------------------------------------------------------------
// encode_value, encode_row_key, encode_index_values
// ---------------------------------------------------------------------------

// covers: Not-a-number, bad text, zero bytes
#[test]
fn encode_value_rejections_nan_nuls_and_out_unchanged() {
    let nan_bits = [
        0x7FF8_0000_0000_0000_u64, // quiet NaN
        0xFFF8_0000_0000_0000_u64, // negative quiet NaN
        0x7FF0_0000_0000_0001_u64, // signaling NaN
        0xFFF0_0000_0000_0001_u64, // negative signaling NaN
        0x7FF8_1234_5678_9ABC_u64, // payload NaN
    ];
    for bits in nan_bits {
        for dir in [Direction::Asc, Direction::Desc] {
            let mut out = vec![0xAA, 0xBB];
            let err = encode_value(
                KeyType::Float,
                KeyValue::Float(f64::from_bits(bits)),
                dir,
                &mut out,
            );
            assert_eq!(err, Err(KeyError::Nan), "nan bits {bits:#x} {dir:?}");
            assert_eq!(out, vec![0xAA, 0xBB], "out unchanged on NaN");
        }
    }

    // Embedded zero bytes escape cleanly in Text and Bytes.
    assert_eq!(
        encode_one(KeyType::Text, KeyValue::Text("a\0\0b"), Direction::Asc),
        vec![0x01, b'a', 0x00, 0xFF, 0x00, 0xFF, b'b', 0x00, 0x00]
    );
    assert_eq!(
        encode_one(
            KeyType::Bytes,
            KeyValue::Bytes(&[0xFF, 0x00, 0xFE, 0x00]),
            Direction::Asc
        ),
        vec![0x01, 0xFF, 0x00, 0xFF, 0xFE, 0x00, 0xFF, 0x00, 0x00]
    );

    // -0.0 and +0.0 normalize identically.
    assert_eq!(
        encode_one(KeyType::Float, KeyValue::Float(-0.0), Direction::Asc),
        encode_one(KeyType::Float, KeyValue::Float(0.0), Direction::Asc)
    );
    assert_eq!(
        encode_one(KeyType::Float, KeyValue::Float(-0.0), Direction::Desc),
        encode_one(KeyType::Float, KeyValue::Float(0.0), Direction::Desc)
    );
    check_null_and_type_mismatches();
}

fn check_null_and_type_mismatches() {
    let all_types = [
        KeyType::Bool,
        KeyType::Int,
        KeyType::Date,
        KeyType::Time,
        KeyType::Decimal { scale: 2 },
        KeyType::Float,
        KeyType::Uuid,
        KeyType::Text,
        KeyType::Bytes,
    ];
    for ty in all_types {
        assert_eq!(
            encode_one(ty, KeyValue::Null, Direction::Asc),
            vec![0x00],
            "Null Asc {ty:?}"
        );
        assert_eq!(
            encode_one(ty, KeyValue::Null, Direction::Desc),
            vec![0xFF],
            "Null Desc {ty:?}"
        );
    }

    let mut out = vec![0xCC];
    assert_eq!(
        encode_value(
            KeyType::Decimal { scale: 39 },
            KeyValue::Null,
            Direction::Asc,
            &mut out
        ),
        Err(KeyError::ScaleOutOfRange)
    );
    assert_eq!(out, vec![0xCC]);

    assert_eq!(
        encode_value(
            KeyType::Decimal { scale: 2 },
            KeyValue::Decimal(dec(5, 3)),
            Direction::Asc,
            &mut out
        ),
        Err(KeyError::TypeMismatch)
    );
    assert_eq!(out, vec![0xCC]);

    let mismatches = [
        (KeyType::Bool, KeyValue::Int(0)),
        (KeyType::Int, KeyValue::Time(0)),
        (KeyType::Date, KeyValue::Int(0)),
        (KeyType::Time, KeyValue::Int(0)),
        (KeyType::Decimal { scale: 0 }, KeyValue::Int(0)),
        (KeyType::Float, KeyValue::Int(0)),
        (KeyType::Uuid, KeyValue::Bytes(&[0; 16])),
        (KeyType::Text, KeyValue::Bytes(b"")),
        (KeyType::Bytes, KeyValue::Text("")),
    ];
    for (ty, val) in mismatches {
        let mut buf = vec![0xDD];
        assert_eq!(
            encode_value(ty, val, Direction::Asc, &mut buf),
            Err(KeyError::TypeMismatch),
            "mismatch {ty:?} vs {val:?}"
        );
        assert_eq!(buf, vec![0xDD]);
    }
}

#[test]
fn encode_value_exact_primitives_and_floats() {
    assert_eq!(
        encode_one(KeyType::Bool, KeyValue::Bool(false), Direction::Asc),
        vec![0x01, 0x00]
    );
    assert_eq!(
        encode_one(KeyType::Bool, KeyValue::Bool(true), Direction::Asc),
        vec![0x01, 0x01]
    );
    assert_eq!(
        encode_one(KeyType::Bool, KeyValue::Bool(true), Direction::Desc),
        vec![0xFE, 0xFE]
    );
    assert_eq!(
        encode_one(KeyType::Int, KeyValue::Int(i64::MIN), Direction::Asc),
        vec![0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        encode_one(KeyType::Int, KeyValue::Int(i64::MAX), Direction::Asc),
        vec![0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]
    );
    assert_eq!(
        encode_one(KeyType::Date, KeyValue::Date(i32::MIN), Direction::Asc),
        vec![0x01, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        encode_one(KeyType::Date, KeyValue::Date(0), Direction::Asc),
        vec![0x01, 0x80, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        encode_one(KeyType::Date, KeyValue::Date(i32::MAX), Direction::Asc),
        vec![0x01, 0xFF, 0xFF, 0xFF, 0xFF]
    );
    assert_eq!(
        encode_one(KeyType::Time, KeyValue::Time(-1), Direction::Asc),
        vec![0x01, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]
    );
    assert_eq!(
        encode_one(
            KeyType::Decimal { scale: 2 },
            KeyValue::Decimal(dec(-1, 2)),
            Direction::Asc
        ),
        decode_hex("017fffffffffffffffffffffffffffffff")
    );
    let uuid = [1u8; 16];
    assert_eq!(
        encode_one(KeyType::Uuid, KeyValue::Uuid(uuid), Direction::Asc),
        concat(&[&[0x01], &uuid])
    );

    // Float boundary ordering across subnormals, normals, zeros, and infinities.
    let floats = [
        f64::NEG_INFINITY,
        f64::MIN,
        -f64::from_bits(0x0010_0000_0000_0000),
        -f64::from_bits(0x000F_FFFF_FFFF_FFFF),
        -f64::from_bits(1),
        -0.0,
        0.0,
        f64::from_bits(1),
        f64::from_bits(0x000F_FFFF_FFFF_FFFF),
        f64::from_bits(0x0010_0000_0000_0000),
        f64::MAX,
        f64::INFINITY,
    ];
    let encoded: Vec<Vec<u8>> = floats
        .iter()
        .map(|&f| encode_one(KeyType::Float, KeyValue::Float(f), Direction::Asc))
        .collect();
    for pair in encoded.windows(2) {
        assert!(pair[0] <= pair[1], "float ordering broken");
    }
    assert_eq!(encoded[5], encoded[6], "-0.0 equals +0.0");
    assert_ne!(encoded[4], encoded[5], "-5e-324 < 0");
    assert_ne!(encoded[6], encoded[7], "0 < 5e-324");
}

// covers: An email address used as a row's key
#[test]
fn encode_row_key_rules_and_precedence() {
    let asc = Direction::Asc;
    assert_eq!(
        encode_row_key(&[col_rk(
            KeyType::Text,
            KeyValue::Text("alex@example.test"),
            asc,
            true
        )]),
        Err(KeyError::PersonalInRowKey)
    );
    assert_eq!(encode_row_key(&[]), Err(KeyError::EmptyColumns));

    for disallowed in [KeyType::Bool, KeyType::Float, KeyType::Bytes] {
        assert_eq!(
            encode_row_key(&[col_rk(disallowed, KeyValue::Null, asc, true)]),
            Err(KeyError::NotAllowedInRowKey),
            "disallowed {disallowed:?} precedes sealed/null"
        );
    }

    // Precedence: ScaleOutOfRange -> NotAllowedInRowKey -> PersonalInRowKey -> NullInRowKey -> TypeMismatch -> Nan.
    assert_eq!(
        encode_row_key(&[col_rk(
            KeyType::Decimal { scale: 39 },
            KeyValue::Null,
            asc,
            true
        )]),
        Err(KeyError::ScaleOutOfRange)
    );
    assert_eq!(
        encode_row_key(&[col_rk(KeyType::Int, KeyValue::Null, asc, true)]),
        Err(KeyError::PersonalInRowKey)
    );
    assert_eq!(
        encode_row_key(&[col_rk(KeyType::Int, KeyValue::Bytes(b"bad"), asc, true)]),
        Err(KeyError::PersonalInRowKey)
    );
    assert_eq!(
        encode_row_key(&[col_rk(KeyType::Int, KeyValue::Null, asc, false)]),
        Err(KeyError::NullInRowKey)
    );
    assert_eq!(
        encode_row_key(&[col_rk(KeyType::Int, KeyValue::Text("wrong"), asc, false)]),
        Err(KeyError::TypeMismatch)
    );
    assert_eq!(
        encode_row_key(&[
            col_rk(KeyType::Int, KeyValue::Int(1), asc, false),
            col_rk(KeyType::Int, KeyValue::Null, asc, false),
        ]),
        Err(KeyError::NullInRowKey)
    );

    // Length boundaries: 1,024 valid, 1,025 and 3,000 TooLong, plus NUL escaping.
    let ok_1024 = "a".repeat(1_021);
    assert_eq!(
        encode_row_key(&[col_rk(KeyType::Text, KeyValue::Text(&ok_1024), asc, false)])
            .expect("1,024-byte row key")
            .len(),
        1_024
    );
    let too_long_1025 = "a".repeat(1_022);
    assert_eq!(
        encode_row_key(&[col_rk(
            KeyType::Text,
            KeyValue::Text(&too_long_1025),
            asc,
            false
        )]),
        Err(KeyError::TooLong)
    );
    let too_long_3000 = "a".repeat(3_000);
    assert_eq!(
        encode_row_key(&[col_rk(
            KeyType::Text,
            KeyValue::Text(&too_long_3000),
            asc,
            false
        )]),
        Err(KeyError::TooLong)
    );
    let nuls_ok = "\0".repeat(510);
    assert_eq!(
        encode_row_key(&[col_rk(KeyType::Text, KeyValue::Text(&nuls_ok), asc, false)])
            .expect("1,023-byte escaped row key")
            .len(),
        1_023
    );
    let nuls_bad = "\0".repeat(511);
    assert_eq!(
        encode_row_key(&[col_rk(KeyType::Text, KeyValue::Text(&nuls_bad), asc, false)]),
        Err(KeyError::TooLong)
    );
}

// covers: A long value in an indexed column
#[test]
fn encode_index_values_limits_unique_null_and_precedence() {
    let asc = Direction::Asc;
    let desc = Direction::Desc;
    assert_eq!(encode_index_values(&[], false), Err(KeyError::EmptyColumns));
    assert_eq!(encode_index_values(&[], true), Err(KeyError::EmptyColumns));

    let ok_1021 = vec![b'x'; 1_021];
    assert_eq!(
        encode_index_values(
            &[col_ix(KeyType::Bytes, KeyValue::Bytes(&ok_1021), asc)],
            false
        )
        .expect("1,024-byte index key")
        .expect("non-null")
        .len(),
        1_024
    );
    let bad_1022 = vec![b'x'; 1_022];
    assert_eq!(
        encode_index_values(
            &[col_ix(KeyType::Bytes, KeyValue::Bytes(&bad_1022), asc)],
            false
        ),
        Err(KeyError::TooLong)
    );

    // All 9 KeyTypes allowed in index values.
    let nine = [
        col_ix(KeyType::Bool, KeyValue::Bool(true), asc),
        col_ix(KeyType::Int, KeyValue::Int(-7), desc),
        col_ix(KeyType::Date, KeyValue::Date(12), asc),
        col_ix(KeyType::Time, KeyValue::Time(34), desc),
        col_ix(
            KeyType::Decimal { scale: 2 },
            KeyValue::Decimal(dec(125, 2)),
            asc,
        ),
        col_ix(KeyType::Float, KeyValue::Float(1.5), desc),
        col_ix(KeyType::Uuid, KeyValue::Uuid([7; 16]), asc),
        col_ix(KeyType::Text, KeyValue::Text("e\u{0301}"), asc),
        col_ix(KeyType::Bytes, KeyValue::Bytes(&[0, 1]), desc),
    ];
    let nine_enc = encode_index_values(&nine, true)
        .expect("all 9 types")
        .expect("non-null");
    assert_eq!(nine_enc.len(), 79);

    check_index_unique_precedence(&ok_1021);
}

fn check_index_unique_precedence(ok_1021: &[u8]) {
    let asc = Direction::Asc;
    let desc = Direction::Desc;
    let with_null = [
        col_ix(KeyType::Int, KeyValue::Int(1), asc),
        col_ix(KeyType::Text, KeyValue::Null, desc),
    ];
    assert_eq!(encode_index_values(&with_null, true), Ok(None));
    assert_eq!(
        encode_index_values(&with_null, false)
            .expect("non-unique null ok")
            .expect("Some")
            .len(),
        10
    );

    let null_int = col_ix(KeyType::Int, KeyValue::Null, asc);
    assert_eq!(
        encode_index_values(
            &[
                col_ix(KeyType::Decimal { scale: 39 }, KeyValue::Null, asc),
                null_int
            ],
            true
        ),
        Err(KeyError::ScaleOutOfRange)
    );
    assert_eq!(
        encode_index_values(
            &[col_ix(KeyType::Int, KeyValue::Text("bad"), asc), null_int],
            true
        ),
        Err(KeyError::TypeMismatch)
    );
    assert_eq!(
        encode_index_values(
            &[
                col_ix(KeyType::Float, KeyValue::Float(f64::NAN), asc),
                null_int
            ],
            true
        ),
        Err(KeyError::Nan)
    );
    let len_1020 = vec![b'z'; 1_020];
    assert_eq!(
        encode_index_values(
            &[
                col_ix(KeyType::Bytes, KeyValue::Bytes(&len_1020), asc),
                null_int
            ],
            true
        ),
        Ok(None)
    );
    assert_eq!(
        encode_index_values(
            &[
                col_ix(KeyType::Bytes, KeyValue::Bytes(ok_1021), asc),
                null_int
            ],
            true
        ),
        Err(KeyError::TooLong)
    );
}

// ---------------------------------------------------------------------------
// Tree key builders
// ---------------------------------------------------------------------------

#[test]
fn meta_at_brought_and_row_builders() {
    for (which, byte) in [
        (MetaKey::LastLsn, 1u8),
        (MetaKey::Timelines, 2),
        (MetaKey::TenantKeys, 3),
        (MetaKey::UnfinishedErasures, 4),
    ] {
        assert_eq!(meta_key(42, which), Ok(concat(&[&be_u64(42), &[byte]])));
        assert_eq!(meta_key(u64::MAX, which), Err(KeyError::ReservedTenant));
    }

    assert_eq!(at_key(u64::MAX, Lsn(0)), Err(KeyError::ReservedTenant));
    assert_eq!(at_key(1, Lsn(0)), Err(KeyError::BadLsn));
    assert_eq!(at_key(1, Lsn(Lsn::LIMIT)), Err(KeyError::BadLsn));
    assert_eq!(at_key(1, Lsn(1)), Ok(concat(&[&be_u64(1), &be_u64(1)])));
    assert_eq!(
        at_key(u64::MAX - 1, Lsn(Lsn::LIMIT - 1)),
        Ok(concat(&[&be_u64(u64::MAX - 1), &be_u64(Lsn::LIMIT - 1)]))
    );

    assert_eq!(brought_key(u64::MAX, Lsn(0)), Err(KeyError::ReservedTenant));
    assert_eq!(brought_key(1, Lsn(0)), Err(KeyError::BadLsn));
    assert_eq!(brought_key(1, Lsn(Lsn::LIMIT)), Err(KeyError::BadLsn));
    assert_eq!(
        brought_key(7, Lsn(Lsn::LIMIT - 1)),
        Ok(concat(&[&be_u64(7), &be_u64(Lsn::LIMIT - 1)]))
    );

    let rk_1024 = vec![0x01; 1_024];
    let rk_1025 = vec![0x01; 1_025];
    assert_eq!(
        row_part_key(u64::MAX, 1, &[], 200),
        Err(KeyError::ReservedTenant)
    );
    assert_eq!(row_part_key(1, 1, &[], 128), Err(KeyError::BadRowPart));
    assert_eq!(row_part_key(1, 1, &[], 255), Err(KeyError::BadRowPart));
    assert_eq!(row_part_key(1, 1, &[], 0), Err(KeyError::EmptyKeyPart));
    assert_eq!(row_part_key(1, 1, &rk_1025, 0), Err(KeyError::TooLong));
    assert_eq!(
        row_part_key(1, 2, &[0x01], 0),
        Ok(concat(&[&be_u64(1), &be_u32(2), &[0x01, 0]]))
    );
    assert_eq!(
        row_part_key(1, 2, &rk_1024, 127).expect("1024 ok").len(),
        12 + 1_024 + 1
    );

    let id18 = [0x5A; 18];
    assert_eq!(
        row_entry_key(u64::MAX, 1, &[], 0, 0, RowEntry::DocEdit(1)),
        Err(KeyError::ReservedTenant)
    );
    assert_eq!(
        row_entry_key(1, 1, &[], 0, 0, RowEntry::DocEdit(1)),
        Err(KeyError::BadRowPart)
    );
    assert_eq!(
        row_entry_key(1, 1, &[], 127, 0, RowEntry::DocEdit(1)),
        Err(KeyError::BadRowPart)
    );
    assert_eq!(
        row_entry_key(1, 1, &[], 128, 0, RowEntry::DocEdit(1)),
        Err(KeyError::EmptyKeyPart)
    );
    assert_eq!(
        row_entry_key(1, 1, &rk_1025, 128, 0, RowEntry::DocEdit(1)),
        Err(KeyError::TooLong)
    );
    for (part, entry, tail) in [
        (128u8, RowEntry::DocEdit(9), concat(&[&[1], &be_u64(9)])),
        (128, RowEntry::DocSnapshot(11), concat(&[&[2], &be_u64(11)])),
        (255, RowEntry::MergeItem(id18), concat(&[&[3], &id18])),
        (255, RowEntry::MergeMarker(id18), concat(&[&[4], &id18])),
    ] {
        assert_eq!(
            row_entry_key(3, 4, &rk_1024, part, 7, entry),
            Ok(concat(&[
                &be_u64(3),
                &be_u32(4),
                &rk_1024,
                &[part],
                &be_u16(7),
                &tail,
            ]))
        );
    }
}

#[test]
fn unique_index_link_and_plugin_builders() {
    let k1024 = vec![0x01; 1_024];
    let k1025 = vec![0x00; 1_025];

    assert_eq!(unique_key(u64::MAX, 1, &[]), Err(KeyError::ReservedTenant));
    assert_eq!(unique_key(1, 1, &[]), Err(KeyError::EmptyKeyPart));
    assert_eq!(unique_key(1, 1, &k1025), Err(KeyError::TooLong));
    assert_eq!(unique_key(1, 1, &[0x00]), Err(KeyError::EmptyInUnique));
    assert_eq!(unique_key(1, 1, &[0xFF]), Err(KeyError::EmptyInUnique));
    assert_eq!(
        unique_key(1, 1, &[0xFF, 0x01]),
        Err(KeyError::EmptyInUnique)
    );
    assert_eq!(
        unique_key(1, 2, &[0x01, 0x00]),
        Ok(concat(&[&be_u64(1), &be_u32(2), &[0x01, 0x00]]))
    );
    assert_eq!(
        unique_key(1, 2, &[0x01]),
        Ok(concat(&[&be_u64(1), &be_u32(2), &[0x01]]))
    );
    assert_eq!(
        unique_key(1, 2, &[0xFE]),
        Ok(concat(&[&be_u64(1), &be_u32(2), &[0xFE]]))
    );
    assert_eq!(unique_key(1, 2, &k1024).expect("1024").len(), 12 + 1_024);

    assert_eq!(
        index_key(u64::MAX, 1, &[], &[]),
        Err(KeyError::ReservedTenant)
    );
    assert_eq!(index_key(1, 1, &[], &[1]), Err(KeyError::EmptyKeyPart));
    assert_eq!(index_key(1, 1, &[1], &[]), Err(KeyError::EmptyKeyPart));
    assert_eq!(index_key(1, 1, &k1025, &[]), Err(KeyError::EmptyKeyPart));
    assert_eq!(index_key(1, 1, &k1025, &[1]), Err(KeyError::TooLong));
    assert_eq!(index_key(1, 1, &[1], &k1025), Err(KeyError::TooLong));
    assert_eq!(
        index_key(1, 1, &k1024, &k1024).expect("ok").len(),
        12 + 2_048
    );

    assert_eq!(
        link_key(u64::MAX, 1, &[], &[]),
        Err(KeyError::ReservedTenant)
    );
    assert_eq!(link_key(1, 1, &[], &[1]), Err(KeyError::EmptyKeyPart));
    assert_eq!(link_key(1, 1, &[1], &[]), Err(KeyError::EmptyKeyPart));
    assert_eq!(link_key(1, 1, &k1025, &[]), Err(KeyError::EmptyKeyPart));
    assert_eq!(link_key(1, 1, &k1025, &[1]), Err(KeyError::TooLong));
    assert_eq!(link_key(1, 1, &[1], &k1025), Err(KeyError::TooLong));
    assert_eq!(
        link_key(1, 1, &k1024, &k1024).expect("ok").len(),
        12 + 2_048
    );
    assert_eq!(
        link_key(7, 9, &[0x01, 0x02], &[0x01, 0x03]),
        Ok(concat(&[&be_u64(7), &be_u32(9), &[0x01, 0x02, 0x01, 0x03]]))
    );

    assert_eq!(
        plugin_key(u64::MAX, 1, &vec![b'a'; 3_000]),
        Err(KeyError::ReservedTenant)
    );
    assert_eq!(
        plugin_key(2, 3, b""),
        Ok(concat(&[&be_u64(2), &be_u32(3), &[0x01, 0x00, 0x00]]))
    );
    assert_eq!(
        plugin_key(2, 3, &[0x00]),
        Ok(concat(&[
            &be_u64(2),
            &be_u32(3),
            &[0x01, 0x00, 0xFF, 0x00, 0x00]
        ]))
    );
    assert_eq!(
        plugin_key(2, 3, &vec![b'a'; 1_021])
            .expect("encoded 1024")
            .len(),
        12 + 1_024
    );
    assert_eq!(plugin_key(2, 3, &vec![b'a'; 1_022]), Err(KeyError::TooLong));
    assert_eq!(
        plugin_key(2, 3, &vec![0x00; 510])
            .expect("encoded 1023")
            .len(),
        12 + 1_023
    );
    assert_eq!(plugin_key(2, 3, &vec![0x00; 511]), Err(KeyError::TooLong));
    assert_eq!(plugin_key(2, 3, &vec![b'a'; 3_000]), Err(KeyError::TooLong));
}

fn write_key_target(fingerprint: [u8; 16], actor_row_key: &[u8]) -> OnceTarget<'_> {
    OnceTarget::WriteKey {
        fingerprint,
        actor_row_key,
    }
}

#[test]
fn once_builder_boundaries() {
    let k1025 = vec![0x00; 1_025];
    let fp = [0x11; 16];
    let tx_id = [0x22; 18];

    assert_eq!(
        once_key(u64::MAX, OnceTarget::TxIdentity(tx_id)),
        Err(KeyError::ReservedTenant)
    );
    assert_eq!(
        once_key(5, OnceTarget::TxIdentity(tx_id)),
        Ok(concat(&[&be_u64(5), &[2], &tx_id]))
    );
    assert_eq!(
        once_key(u64::MAX, write_key_target(fp, &[])),
        Err(KeyError::ReservedTenant)
    );
    assert_eq!(
        once_key(5, write_key_target(fp, &[])),
        Err(KeyError::EmptyKeyPart)
    );
    assert_eq!(
        once_key(5, write_key_target(fp, &k1025)),
        Err(KeyError::TooLong)
    );
    for bad_actor in [
        &[0x01][..],
        &[0xFE],
        &[0x00, 0x01],
        &[0x02, 0x01],
        &[0xFD, 0x01],
        &[0xFF, 0x01],
    ] {
        assert_eq!(
            once_key(5, write_key_target(fp, bad_actor)),
            Err(KeyError::BadTreeKey { table: Table::Once }),
            "bad actor {bad_actor:?}"
        );
    }
    for lead in [0x01u8, 0xFE] {
        let short = [lead, 0x00];
        assert_eq!(
            once_key(5, write_key_target(fp, &short)),
            Ok(concat(&[&be_u64(5), &[1], &fp, &be_u16(2), &short]))
        );
        let max_actor = vec![lead; 1_024];
        assert_eq!(
            once_key(5, write_key_target(fp, &max_actor)),
            Ok(concat(&[&be_u64(5), &[1], &fp, &be_u16(1_024), &max_actor]))
        );
    }
}

#[test]
fn past_and_past_order_builders_boundaries_and_precedence() {
    for invalid in [
        Table::Meta,
        Table::Past,
        Table::PastOrder,
        Table::Brought,
        Table::Once,
    ] {
        assert_eq!(
            past_key(invalid, &[0xFF; 8], Lsn(0)),
            Err(KeyError::BadTreeKey { table: invalid })
        );
        assert_eq!(
            past_order_key(Lsn(0), invalid, &[0xFF; 8], Lsn(0)),
            Err(KeyError::BadTreeKey { table: invalid })
        );
    }

    // ReservedTenant checked even at len 8 before BadLsn and short inner length.
    for (table, _, _) in INNER_TABLES {
        assert_eq!(
            past_key(table, &[0xFF; 8], Lsn(0)),
            Err(KeyError::ReservedTenant)
        );
        assert_eq!(
            past_order_key(Lsn(0), table, &[0xFF; 8], Lsn(0)),
            Err(KeyError::ReservedTenant)
        );
    }

    // 7-byte [0xFF; 7] does not trigger ReservedTenant.
    assert_eq!(
        past_key(Table::Row, &[0xFF; 7], Lsn(5)),
        Err(KeyError::BadTreeKey { table: Table::Row })
    );
    assert_eq!(
        past_order_key(Lsn(3), Table::Row, &[0xFF; 7], Lsn(5)),
        Err(KeyError::BadTreeKey { table: Table::Row })
    );
    assert_eq!(
        past_key(Table::Row, &[0xFF; 7], Lsn(0)),
        Err(KeyError::BadLsn)
    );
    assert_eq!(
        past_order_key(Lsn(0), Table::Row, &[0xFF; 7], Lsn(5)),
        Err(KeyError::BadLsn)
    );

    // BadLsn checked before short inner length.
    assert_eq!(past_key(Table::Row, &[0; 8], Lsn(0)), Err(KeyError::BadLsn));
    assert_eq!(
        past_key(Table::Row, &[0; 8], Lsn(Lsn::LIMIT)),
        Err(KeyError::BadLsn)
    );
    assert_eq!(
        past_order_key(Lsn(0), Table::Row, &[0; 8], Lsn(5)),
        Err(KeyError::BadLsn)
    );
    assert_eq!(
        past_order_key(Lsn(5), Table::Row, &[0; 8], Lsn(5)),
        Err(KeyError::BadLsn)
    );
    assert_eq!(
        past_order_key(Lsn(6), Table::Row, &[0; 8], Lsn(5)),
        Err(KeyError::BadLsn)
    );
    assert_eq!(
        past_order_key(Lsn(1), Table::Row, &[0; 8], Lsn(Lsn::LIMIT)),
        Err(KeyError::BadLsn)
    );

    // Minimum inner lengths return BadTreeKey naming the inner table.
    for (table, tree_no, min_len) in INNER_TABLES {
        let too_short = vec![0u8; min_len - 1];
        let exact = vec![0u8; min_len];
        assert_eq!(
            past_key(table, &too_short, Lsn(5)),
            Err(KeyError::BadTreeKey { table }),
            "past short {table:?}"
        );
        assert_eq!(
            past_order_key(Lsn(3), table, &too_short, Lsn(5)),
            Err(KeyError::BadTreeKey { table }),
            "past_order short {table:?}"
        );
        assert_eq!(
            past_key(table, &exact, Lsn(5)),
            Ok(concat(&[&exact[..8], &[tree_no], &exact[8..], &be_u64(5)]))
        );
        assert_eq!(
            past_order_key(Lsn(3), table, &exact, Lsn(5)),
            Ok(concat(&[
                &exact[..8],
                &be_u64(3),
                &[tree_no],
                &exact[8..],
                &be_u64(5)
            ]))
        );
    }

    // Block total 4,096-byte cap and unvalidated inner content.
    check_past_block_and_unvalidated_inner();
}

fn check_past_block_and_unvalidated_inner() {
    let block_4079 = vec![0x01; 4_079];
    let block_4080 = vec![0x01; 4_080];
    let block_4087 = vec![0x01; 4_087];
    let block_4088 = vec![0x01; 4_088];
    assert_eq!(
        past_key(Table::Block, &block_4087, Lsn(2))
            .expect("past block 4087")
            .len(),
        4_096
    );
    assert_eq!(
        past_key(Table::Block, &block_4088, Lsn(2)),
        Err(KeyError::TooLong)
    );
    assert_eq!(
        past_order_key(Lsn(1), Table::Block, &block_4079, Lsn(2))
            .expect("past_order block 4079")
            .len(),
        4_096
    );
    assert_eq!(
        past_order_key(Lsn(1), Table::Block, &block_4080, Lsn(2)),
        Err(KeyError::TooLong)
    );

    let bad_unique = concat(&[&be_u64(1), &be_u32(2), &[0x00]]);
    assert!(past_key(Table::Unique, &bad_unique, Lsn(2)).is_ok());
    let bad_plugin = concat(&[&be_u64(1), &be_u32(2), &[0x02, 0x00, 0x00]]);
    assert!(past_key(Table::Plugin, &bad_plugin, Lsn(2)).is_ok());
    let overlong_row = concat(&[&be_u64(1), &be_u32(2), &vec![0x01; 1_040], &[128]]);
    assert!(past_key(Table::Row, &overlong_row, Lsn(2)).is_ok());
    assert!(past_order_key(Lsn(1), Table::Row, &overlong_row, Lsn(2)).is_ok());
}

// ---------------------------------------------------------------------------
// check_tree_key and check_at_key
// ---------------------------------------------------------------------------

#[test]
fn check_tree_key_global_meta_brought_once_and_at() {
    for bad_lsn in [Lsn(0), Lsn(Lsn::LIMIT), Lsn(u64::MAX)] {
        assert_eq!(
            check_tree_key(Table::Meta, &[], bad_lsn, false),
            Err(KeyError::BadLsn)
        );
        assert_eq!(check_at_key(&[], bad_lsn), Err(KeyError::BadLsn));
    }

    // Length bounds and [0xFF; 8] across all 11 tables.
    for (table, _, _) in ALL_TABLES {
        assert_eq!(
            check_tree_key(table, &[0u8; 8], Lsn(10), false),
            Err(KeyError::BadTreeKey { table })
        );
        assert_eq!(
            check_tree_key(table, &[0u8; 4_097], Lsn(10), false),
            Err(KeyError::BadTreeKey { table })
        );
        let reserved = concat(&[&[0xFF; 8], &[1]]);
        assert_eq!(
            check_tree_key(table, &reserved, Lsn(10), false),
            Err(KeyError::BadTreeKey { table })
        );
    }

    // Meta suffixes 0..=5 and length > 1.
    assert_eq!(
        check_tree_key(Table::Meta, &concat(&[&be_u64(1), &[1, 1]]), Lsn(10), false),
        Err(KeyError::BadTreeKey { table: Table::Meta })
    );
    for suffix in 0..=5u8 {
        let key = concat(&[&be_u64(1), &[suffix]]);
        let res = check_tree_key(Table::Meta, &key, Lsn(10), false);
        if (1..=4).contains(&suffix) {
            assert_eq!(
                res,
                Ok(CheckedKey {
                    content_table: Table::Meta,
                    row_part: None,
                    filed_at: None,
                })
            );
        } else {
            assert_eq!(res, Err(KeyError::BadTreeKey { table: Table::Meta }));
        }
    }

    // Brought length and LSN bounds.
    assert_eq!(
        check_tree_key(
            Table::Brought,
            &concat(&[&be_u64(1), &[0; 7]]),
            Lsn(5),
            false
        ),
        Err(KeyError::BadTreeKey {
            table: Table::Brought
        })
    );
    assert_eq!(
        check_tree_key(
            Table::Brought,
            &concat(&[&be_u64(1), &[0; 9]]),
            Lsn(5),
            false
        ),
        Err(KeyError::BadTreeKey {
            table: Table::Brought
        })
    );
    for (lsn, tx, ok) in [
        (0u64, 5u64, false),
        (1, 1, false),
        (1, 2, true),
        (4, 5, true),
        (5, 5, false),
    ] {
        let key = concat(&[&be_u64(1), &be_u64(lsn)]);
        let res = check_tree_key(Table::Brought, &key, Lsn(tx), false);
        assert_eq!(res.is_ok(), ok, "brought lsn={lsn} tx={tx}");
    }

    check_once_and_at_key();
}

fn check_once_and_at_key() {
    let fp = [0x09; 16];
    for len in [18usize, 19, 20] {
        let mut key = be_u64(1).to_vec();
        key.push(2);
        key.extend(vec![0xAA; len - 1]);
        assert_eq!(
            check_tree_key(Table::Once, &key, Lsn(5), false).is_ok(),
            len == 19,
            "once kind 2 rest len {len}"
        );
    }
    for kind in [0u8, 3, 255] {
        let key = concat(&[&be_u64(1), &[kind], &[0xAA; 18]]);
        assert_eq!(
            check_tree_key(Table::Once, &key, Lsn(5), false),
            Err(KeyError::BadTreeKey { table: Table::Once })
        );
    }
    for (declared, actual, lead, ok) in [
        (2u16, 2usize, 0x01u8, true),
        (2, 2, 0xFE, true),
        (2, 2, 0x00, false),
        (2, 2, 0x02, false),
        (2, 2, 0xFD, false),
        (2, 2, 0xFF, false),
        (1, 1, 0x01, false),
        (1024, 1024, 0x01, true),
        (1025, 1025, 0x01, false),
        (3, 2, 0x01, false),
        (2, 3, 0x01, false),
    ] {
        let actor = vec![lead; actual];
        let key = concat(&[&be_u64(1), &[1], &fp, &be_u16(declared), &actor]);
        assert_eq!(
            check_tree_key(Table::Once, &key, Lsn(5), false).is_ok(),
            ok,
            "once kind 1 declared={declared} actual={actual} lead={lead:#x}"
        );
    }

    assert_eq!(check_at_key(&[0; 15], Lsn(5)), Err(KeyError::BadAtKey));
    assert_eq!(check_at_key(&[0; 17], Lsn(5)), Err(KeyError::BadAtKey));
    assert_eq!(
        check_at_key(&concat(&[&[0xFF; 8], &be_u64(1)]), Lsn(5)),
        Err(KeyError::BadAtKey)
    );
    assert_eq!(
        check_at_key(&concat(&[&be_u64(1), &be_u64(0)]), Lsn(5)),
        Err(KeyError::BadAtKey)
    );
    assert_eq!(
        check_at_key(&concat(&[&be_u64(1), &be_u64(6)]), Lsn(5)),
        Err(KeyError::BadAtKey)
    );
    assert_eq!(
        check_at_key(&concat(&[&be_u64(0), &be_u64(1)]), Lsn(5)),
        Ok((0, Lsn(1)))
    );
    assert_eq!(
        check_at_key(&concat(&[&be_u64(u64::MAX - 1), &be_u64(5)]), Lsn(5)),
        Ok((u64::MAX - 1, Lsn(5)))
    );
}

#[test]
fn check_tree_key_entry_rejections_and_past_bounds() {
    let non_row_direct = [
        (Table::Meta, concat(&[&be_u64(1), &[1]])),
        (Table::Unique, sample_inner_key(Table::Unique, 1)),
        (Table::Index, sample_inner_key(Table::Index, 1)),
        (Table::Link, sample_inner_key(Table::Link, 1)),
        (Table::Plugin, sample_inner_key(Table::Plugin, 1)),
        (Table::Block, sample_inner_key(Table::Block, 1)),
        (Table::Brought, concat(&[&be_u64(1), &be_u64(2)])),
        (Table::Once, concat(&[&be_u64(1), &[2], &[0xAA; 18]])),
    ];
    for (table, key) in non_row_direct {
        assert_eq!(
            check_tree_key(table, &key, Lsn(10), true),
            Err(KeyError::BadTreeKey { table }),
            "is_entry rejected on {table:?}"
        );
    }
    for inner in [
        Table::Unique,
        Table::Index,
        Table::Link,
        Table::Plugin,
        Table::Block,
    ] {
        let inner_key = sample_inner_key(inner, 1);
        let pk = past_key(inner, &inner_key, Lsn(5)).expect("past key");
        assert_eq!(
            check_tree_key(Table::Past, &pk, Lsn(10), true),
            Err(KeyError::BadTreeKey { table: Table::Past })
        );
        let ok = past_order_key(Lsn(3), inner, &inner_key, Lsn(5)).expect("past_order key");
        assert_eq!(
            check_tree_key(Table::PastOrder, &ok, Lsn(10), true),
            Err(KeyError::BadTreeKey {
                table: Table::PastOrder
            })
        );
    }

    for bad_tree in [0u8, 1, 8, 9, 10, 11, 12, 255] {
        let pk = concat(&[&be_u64(1), &[bad_tree], &[0; 6], &be_u64(5)]);
        assert_eq!(
            check_tree_key(Table::Past, &pk, Lsn(10), false),
            Err(KeyError::BadTreeKey { table: Table::Past })
        );
        let ok = concat(&[&be_u64(1), &be_u64(3), &[bad_tree], &[0; 6], &be_u64(5)]);
        assert_eq!(
            check_tree_key(Table::PastOrder, &ok, Lsn(10), false),
            Err(KeyError::BadTreeKey {
                table: Table::PastOrder
            })
        );
    }
    assert_eq!(
        check_tree_key(Table::Past, &[0u8; 17], Lsn(10), false),
        Err(KeyError::BadTreeKey { table: Table::Past })
    );
    assert_eq!(
        check_tree_key(Table::PastOrder, &[0u8; 25], Lsn(10), false),
        Err(KeyError::BadTreeKey {
            table: Table::PastOrder
        })
    );
    let row_k = sample_inner_key(Table::Row, 1);
    for (filed, tx, ok) in [
        (0u64, 5u64, false),
        (1, 1, true),
        (5, 5, true),
        (6, 5, false),
    ] {
        let pk = concat(&[&row_k[..8], &[2], &row_k[8..], &be_u64(filed)]);
        assert_eq!(check_tree_key(Table::Past, &pk, Lsn(tx), false).is_ok(), ok);
    }
    for (moment, filed, tx, ok) in [
        (0u64, 5u64, 5u64, false),
        (1, 1, 1, false),
        (4, 5, 5, true),
        (5, 5, 5, false),
        (1, 6, 5, false),
    ] {
        let pk = concat(&[
            &row_k[..8],
            &be_u64(moment),
            &[2],
            &row_k[8..],
            &be_u64(filed),
        ]);
        assert_eq!(
            check_tree_key(Table::PastOrder, &pk, Lsn(tx), false).is_ok(),
            ok
        );
    }
}

#[test]
fn check_tree_key_row_parts_entries_and_overlap() {
    for (rk_len, part, ok) in [
        (0usize, 0u8, false),
        (1, 0, true),
        (1, 127, true),
        (1, 128, false),
        (1, 200, false),
        (1_024, 127, true),
        (1_025, 0, false),
    ] {
        let key = concat(&[&be_u64(1), &be_u32(2), &vec![0x01; rk_len], &[part]]);
        let res = check_tree_key(Table::Row, &key, Lsn(5), false);
        assert_eq!(res.is_ok(), ok, "row part rk_len={rk_len} part={part}");
        if ok {
            assert_eq!(res.expect("ok").row_part, Some(part));
        }
    }

    for (rk_len, part, kind, ok) in [
        (0usize, 128u8, 1u8, false),
        (1, 128, 1, true),
        (1, 129, 2, true),
        (1, 255, 1, true),
        (1, 127, 1, false),
        (1, 128, 0, false),
        (1, 128, 3, false),
        (1_024, 128, 1, true),
        (1_025, 128, 1, false),
    ] {
        let key = concat(&[
            &be_u64(1),
            &be_u32(2),
            &vec![0x01; rk_len],
            &[part],
            &be_u16(0),
            &[kind],
            &[0; 8],
        ]);
        let res = check_tree_key(Table::Row, &key, Lsn(5), true);
        assert_eq!(res.is_ok(), ok, "entry 1/2 len={rk_len} p={part} k={kind}");
        if ok {
            assert_eq!(res.expect("ok").row_part, Some(128));
        }
    }
    for (rk_len, part, kind, ok) in [
        (0usize, 128u8, 3u8, false),
        (1, 128, 3, true),
        (1, 200, 4, true),
        (1, 255, 3, true),
        (1, 127, 3, false),
        (1, 128, 2, false),
        (1, 128, 5, false),
        (1_024, 128, 4, true),
        (1_025, 128, 4, false),
    ] {
        let key = concat(&[
            &be_u64(1),
            &be_u32(2),
            &vec![0x01; rk_len],
            &[part],
            &be_u16(0),
            &[kind],
            &[0; 18],
        ]);
        let res = check_tree_key(Table::Row, &key, Lsn(5), true);
        assert_eq!(res.is_ok(), ok, "entry 3/4 len={rk_len} p={part} k={kind}");
        if ok {
            assert_eq!(res.expect("ok").row_part, Some(128));
        }
    }
    // Documented overlap: overlong kind-1 entry (rest.len() == 1,050) matches kind-3/4 check.
    let mut overlap_rk = vec![0x01; 1_034];
    overlap_rk[1_024] = 128; // lands at rest[len - 22]
    overlap_rk[1_027] = 3; // lands at rest[len - 19]
    let overlap_key = concat(&[
        &be_u64(1),
        &be_u32(2),
        &overlap_rk,
        &[128],
        &be_u16(0),
        &[1],
        &[0; 8],
    ]);
    assert_eq!(overlap_key.len(), 8 + 1_050);
    assert_eq!(
        check_tree_key(Table::Row, &overlap_key, Lsn(5), true),
        Ok(checked_key(Table::Row, Some(128), None))
    );
    check_row_entry_overlaps();
}

fn check_row_entry_overlaps() {
    let mut rk_1041 = vec![0x01; 1_025];
    rk_1041[1_015] = 128; // rest[len - 22]
    rk_1041[1_018] = 3; // rest[len - 19]
    let k_1041 = concat(&[
        &be_u64(1),
        &be_u32(2),
        &rk_1041,
        &[0],
        &be_u16(0),
        &[1],
        &[0; 8],
    ]);
    assert_eq!(k_1041.len(), 8 + 1_041);
    assert_eq!(
        check_tree_key(Table::Row, &k_1041, Lsn(5), true),
        Ok(checked_key(Table::Row, Some(128), None))
    );

    let mut rk_27 = vec![0x01; 11];
    rk_27[1] = 128; // rest[len - 22]
    rk_27[4] = 3; // rest[len - 19]
    let k_27 = concat(&[
        &be_u64(1),
        &be_u32(2),
        &rk_27,
        &[0],
        &be_u16(0),
        &[1],
        &[0; 8],
    ]);
    assert_eq!(k_27.len(), 8 + 27);
    assert_eq!(
        check_tree_key(Table::Row, &k_27, Lsn(5), true),
        Ok(checked_key(Table::Row, Some(128), None))
    );
}

#[test]
fn check_tree_key_unique_index_link_plugin_and_block() {
    for (vlen, lead, ok) in [
        (0usize, 0x01u8, false),
        (1, 0x00, false),
        (1, 0xFF, false),
        (1, 0x01, true),
        (1, 0xFE, true),
        (1_024, 0x01, true),
        (1_025, 0x01, false),
    ] {
        let key = concat(&[&be_u64(1), &be_u32(5), &vec![lead; vlen]]);
        assert_eq!(
            check_tree_key(Table::Unique, &key, Lsn(5), false).is_ok(),
            ok
        );
    }

    for table in [Table::Index, Table::Link] {
        for rest_len in [5usize, 6, 2_052, 2_053] {
            let key = concat(&[&be_u64(1), &vec![0x01; rest_len]]);
            assert_eq!(
                check_tree_key(table, &key, Lsn(5), false).is_ok(),
                (6..=2_052).contains(&rest_len)
            );
        }
    }

    let mut plugin_1024 = vec![0x01];
    plugin_1024.extend(vec![b'a'; 1_021]);
    plugin_1024.extend([0x00, 0x00]);
    let mut plugin_1025 = vec![0x01];
    plugin_1025.extend(vec![b'a'; 1_022]);
    plugin_1025.extend([0x00, 0x00]);
    for (body, ok) in [
        (&[0x01, 0x00, 0x00][..], true),
        (&[0x01, 0x00, 0xFF, 0x00, 0x00][..], true),
        (plugin_1024.as_slice(), true),
        (plugin_1025.as_slice(), false),
        (&[0x01, 0x00][..], false),
        (&[0x02, 0x00, 0x00][..], false),
        (&[0x01, 0x00, 0x01, 0x00, 0x00][..], false),
        (&[0x01, 0x01, 0x00][..], false),
        (&[0x01, 0x00, 0x00, 0x00][..], false),
        (&[0x01, 0x00, 0xFF, 0x00][..], false),
        (&[0x01, 0x00, 0x00, 0x01, 0x00, 0x00][..], false),
    ] {
        let key = concat(&[&be_u64(1), &be_u32(5), body]);
        assert_eq!(
            check_tree_key(Table::Plugin, &key, Lsn(5), false).is_ok(),
            ok
        );
    }

    for rest_len in [4usize, 5, 4_088, 4_089] {
        let key = concat(&[&be_u64(1), &vec![0x01; rest_len]]);
        assert_eq!(
            check_tree_key(Table::Block, &key, Lsn(5), false).is_ok(),
            (5..=4_088).contains(&rest_len)
        );
    }
    let pb_ok = concat(&[&be_u64(1), &[7], &vec![0x01; 4_079], &be_u64(2)]);
    assert!(check_tree_key(Table::Past, &pb_ok, Lsn(5), false).is_ok());
    let pb_bad = concat(&[&be_u64(1), &[7], &vec![0x01; 4_080], &be_u64(2)]);
    assert_eq!(
        check_tree_key(Table::Past, &pb_bad, Lsn(5), false),
        Err(KeyError::BadTreeKey { table: Table::Past })
    );
    let pob_ok = concat(&[&be_u64(1), &be_u64(1), &[7], &vec![0x01; 4_071], &be_u64(2)]);
    assert!(check_tree_key(Table::PastOrder, &pob_ok, Lsn(5), false).is_ok());
    let pob_bad = concat(&[&be_u64(1), &be_u64(1), &[7], &vec![0x01; 4_072], &be_u64(2)]);
    assert_eq!(
        check_tree_key(Table::PastOrder, &pob_bad, Lsn(5), false),
        Err(KeyError::BadTreeKey {
            table: Table::PastOrder
        })
    );
}

// ---------------------------------------------------------------------------
// check_range_bounds
// ---------------------------------------------------------------------------

#[test]
fn check_range_bounds_all_tables_and_inner_fields() {
    let t = 20u64;
    let own = be_u64(t);
    let after = be_u64(t + 1);

    // ReservedTenant checked before from >= to.
    assert_eq!(
        check_range_bounds(u64::MAX, Table::Row, &[0xFF; 8], &[0xFF; 8]),
        Err(KeyError::ReservedTenant)
    );
    // tenant == u64::MAX - 1 ending at [0xFF; 8] is valid and never overflows.
    assert_eq!(
        check_range_bounds(u64::MAX - 1, Table::Row, &be_u64(u64::MAX - 1), &[0xFF; 8]),
        Ok(())
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &own, &concat(&[&after, &[0]])),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &own, &own),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &after, &own),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &be_u64(t - 1), &after),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &own, &be_u64(t + 2)),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &[0u8; 7], &after),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &own, &[0u8; 7]),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(t, Table::Row, &own, &[0xFF; 8]),
        Err(KeyError::BadRange { table: Table::Row })
    );
    assert_eq!(
        check_range_bounds(0, Table::Row, &be_u64(0), &be_u64(1)),
        Ok(())
    );

    // Allowed suffix lengths per table.
    let lens_by_table: [(Table, &[usize], &[usize]); 11] = [
        (Table::Meta, &[0], &[1, 4, 8]),
        (Table::Once, &[0], &[1, 4, 8]),
        (Table::Row, &[0, 4], &[1, 3, 5, 8]),
        (Table::Unique, &[0, 4], &[1, 3, 5, 8]),
        (Table::Index, &[0, 4], &[1, 3, 5, 8]),
        (Table::Link, &[0, 4], &[1, 3, 5, 8]),
        (Table::Plugin, &[0, 4], &[1, 3, 5, 8]),
        (Table::Block, &[0, 4, 12], &[1, 5, 8, 13]),
        (Table::Past, &[0, 1, 5], &[2, 4, 6, 8]),
        (Table::PastOrder, &[0, 8, 9], &[1, 4, 7, 10]),
        (Table::Brought, &[0, 8], &[1, 4, 7, 9]),
    ];
    for (table, allowed, denied) in lens_by_table {
        assert_eq!(check_range_bounds(t, table, &own, &after), Ok(()));
        for &r in allowed {
            let mut from_s = vec![0x02; r];
            let mut to_s = vec![0x02; r];
            if table == Table::PastOrder && r >= 8 {
                from_s[..8].copy_from_slice(&be_u64(1));
                to_s[..8].copy_from_slice(&be_u64(2));
            } else if table == Table::Brought && r == 8 {
                from_s.copy_from_slice(&be_u64(1));
                to_s.copy_from_slice(&be_u64(2));
            } else if r > 0 {
                to_s[r - 1] = 0x03;
            }
            let from = concat(&[&own, &from_s]);
            let to = concat(&[&own, &to_s]);
            if from < to {
                assert_eq!(
                    check_range_bounds(t, table, &from, &to),
                    Ok(()),
                    "{table:?} allowed r={r}"
                );
            }
        }
        for &r in denied {
            let bad = concat(&[&own, &vec![0x02; r]]);
            assert_eq!(
                check_range_bounds(t, table, &own, &bad),
                Err(KeyError::BadRange { table }),
                "{table:?} denied to r={r}"
            );
            assert_eq!(
                check_range_bounds(t, table, &bad, &after),
                Err(KeyError::BadRange { table }),
                "{table:?} denied from r={r}"
            );
        }
    }

    check_range_inner_fields(t, &own, &after);
}

fn check_range_inner_fields(t: u64, own: &[u8], after: &[u8]) {
    for tree in [0u8, 1, 2, 7, 8, 9] {
        let from_1 = concat(&[own, &[tree]]);
        assert_eq!(
            check_range_bounds(t, Table::Past, &from_1, after).is_ok(),
            (2..=7).contains(&tree),
            "past from len 1 tree={tree}"
        );
        assert_eq!(
            check_range_bounds(t, Table::Past, own, &from_1).is_ok(),
            (2..=8).contains(&tree),
            "past to len 1 tree={tree}"
        );
        let from_5 = concat(&[own, &[tree], &be_u32(1)]);
        assert_eq!(
            check_range_bounds(t, Table::Past, &from_5, after).is_ok(),
            (2..=7).contains(&tree),
            "past from len 5 tree={tree}"
        );
        assert_eq!(
            check_range_bounds(t, Table::Past, own, &from_5).is_ok(),
            (2..=7).contains(&tree),
            "past to len 5 tree={tree}"
        );
    }

    for (m, from_ok, to_ok) in [
        (0u64, false, false),
        (1, true, true),
        (Lsn::LIMIT - 1, true, true),
        (Lsn::LIMIT, false, true),
        (Lsn::LIMIT + 1, false, false),
    ] {
        let b8 = concat(&[own, &be_u64(m)]);
        assert_eq!(
            check_range_bounds(t, Table::PastOrder, &b8, after).is_ok(),
            from_ok
        );
        assert_eq!(
            check_range_bounds(t, Table::PastOrder, own, &b8).is_ok(),
            to_ok
        );
    }
    for (m, tree, from_ok, to_ok) in [
        (0u64, 2u8, false, false),
        (1, 1, false, false),
        (1, 2, true, true),
        (1, 7, true, true),
        (1, 8, false, true),
        (Lsn::LIMIT - 1, 7, true, true),
        (Lsn::LIMIT - 1, 8, false, true),
        (Lsn::LIMIT, 2, false, false),
        (Lsn::LIMIT, 8, false, false),
        (Lsn::LIMIT + 1, 2, false, false),
    ] {
        let b9 = concat(&[own, &be_u64(m), &[tree]]);
        assert_eq!(
            check_range_bounds(t, Table::PastOrder, &b9, after).is_ok(),
            from_ok
        );
        assert_eq!(
            check_range_bounds(t, Table::PastOrder, own, &b9).is_ok(),
            to_ok
        );
    }

    for (lsn, from_ok, to_ok) in [
        (0u64, false, false),
        (1, true, true),
        (Lsn::LIMIT - 1, true, true),
        (Lsn::LIMIT, false, true),
        (Lsn::LIMIT + 1, false, false),
    ] {
        let b8 = concat(&[own, &be_u64(lsn)]);
        assert_eq!(
            check_range_bounds(t, Table::Brought, &b8, after).is_ok(),
            from_ok
        );
        assert_eq!(
            check_range_bounds(t, Table::Brought, own, &b8).is_ok(),
            to_ok
        );
    }
}

// ---------------------------------------------------------------------------
// Order preservation and prefix freedom (200k value tuples + 20k tree keys)
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum OwnedVal {
    Null,
    Bool(bool),
    Int(i64),
    Date(i32),
    Time(i64),
    Decimal(Decimal),
    Float(f64),
    Uuid([u8; 16]),
    Text { raw: String, nfc: String },
    Bytes(Vec<u8>),
}

impl OwnedVal {
    fn as_key_value(&self) -> KeyValue<'_> {
        match self {
            Self::Null => KeyValue::Null,
            Self::Bool(b) => KeyValue::Bool(*b),
            Self::Int(n) => KeyValue::Int(*n),
            Self::Date(d) => KeyValue::Date(*d),
            Self::Time(t) => KeyValue::Time(*t),
            Self::Decimal(d) => KeyValue::Decimal(*d),
            Self::Float(f) => KeyValue::Float(*f),
            Self::Uuid(u) => KeyValue::Uuid(*u),
            Self::Text { raw, .. } => KeyValue::Text(raw),
            Self::Bytes(b) => KeyValue::Bytes(b),
        }
    }

    fn cmp_value(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Null, Self::Null) => Ordering::Equal,
            (Self::Null, _) => Ordering::Less,
            (_, Self::Null) => Ordering::Greater,
            (Self::Bool(a), Self::Bool(b)) => a.cmp(b),
            (Self::Int(a), Self::Int(b)) | (Self::Time(a), Self::Time(b)) => a.cmp(b),
            (Self::Date(a), Self::Date(b)) => a.cmp(b),
            (Self::Decimal(a), Self::Decimal(b)) => a.unscaled().cmp(&b.unscaled()),
            (Self::Float(a), Self::Float(b)) => {
                let na = if *a == 0.0 { 0.0 } else { *a };
                let nb = if *b == 0.0 { 0.0 } else { *b };
                na.total_cmp(&nb)
            }
            (Self::Uuid(a), Self::Uuid(b)) => a.cmp(b),
            (Self::Text { nfc: a, .. }, Self::Text { nfc: b, .. }) => {
                a.as_bytes().cmp(b.as_bytes())
            }
            (Self::Bytes(a), Self::Bytes(b)) => a.cmp(b),
            _ => panic!("mismatched OwnedVal types"),
        }
    }
}

const TEXT_TOKENS: [(&str, &str); 9] = [
    ("a", "a"),
    ("b", "b"),
    ("\0", "\0"),
    ("\x01", "\x01"),
    ("\x7F", "\x7F"),
    ("\u{00E9}", "\u{00E9}"),
    ("e\u{0301}", "\u{00E9}"),
    ("\u{D7FF}", "\u{D7FF}"),
    ("\u{1F600}", "\u{1F600}"),
];

fn random_key_type(rng: &mut Rng) -> KeyType {
    match rng.range(11) {
        0 => KeyType::Bool,
        1 => KeyType::Int,
        2 => KeyType::Date,
        3 => KeyType::Time,
        4 => KeyType::Decimal { scale: 0 },
        5 => KeyType::Decimal { scale: 2 },
        6 => KeyType::Decimal { scale: 9 },
        7 => KeyType::Float,
        8 => KeyType::Uuid,
        9 => KeyType::Text,
        _ => KeyType::Bytes,
    }
}

fn random_value(rng: &mut Rng, ty: KeyType, allow_null: bool) -> OwnedVal {
    if allow_null && rng.chance(8) {
        return OwnedVal::Null;
    }
    match ty {
        KeyType::Bool => OwnedVal::Bool(rng.chance(50)),
        KeyType::Int => {
            let v = match rng.range(6) {
                0 => i64::MIN,
                1 => i64::MAX,
                2 => 0,
                3 => -1,
                4 => 1,
                _ => i64::from_ne_bytes(rng.next_u64().to_ne_bytes()),
            };
            OwnedVal::Int(v)
        }
        KeyType::Date => {
            let v = match rng.range(5) {
                0 => i32::MIN,
                1 => i32::MAX,
                2 => 0,
                3 => -1,
                _ => i32::from_ne_bytes(
                    u32::try_from(rng.next_u64() & 0xFFFF_FFFF)
                        .expect("u32")
                        .to_ne_bytes(),
                ),
            };
            OwnedVal::Date(v)
        }
        KeyType::Time => OwnedVal::Time(i64::from_ne_bytes(rng.next_u64().to_ne_bytes())),
        KeyType::Decimal { scale } => {
            let u = match rng.range(5) {
                0 => 0,
                1 => MAX_DECIMAL_UNSCALED,
                2 => -MAX_DECIMAL_UNSCALED,
                3 => i128::from(i64::from_ne_bytes(rng.next_u64().to_ne_bytes())),
                _ => {
                    let raw = (i128::from(rng.next_u64()) << 64) | i128::from(rng.next_u64());
                    let mag = i128::try_from(raw.unsigned_abs() % TEN_POW_38).expect("fits i128");
                    if rng.chance(50) { -mag } else { mag }
                }
            };
            OwnedVal::Decimal(dec(u, scale))
        }
        KeyType::Float => {
            let f = match rng.range(8) {
                0 => 0.0,
                1 => -0.0,
                2 => f64::INFINITY,
                3 => f64::NEG_INFINITY,
                4 => f64::from_bits(1),
                5 => -f64::from_bits(1),
                _ => loop {
                    let candidate = f64::from_bits(rng.next_u64());
                    if !candidate.is_nan() {
                        break candidate;
                    }
                },
            };
            OwnedVal::Float(f)
        }
        KeyType::Uuid => {
            let mut u = [0u8; 16];
            u[..8].copy_from_slice(&rng.next_u64().to_be_bytes());
            u[8..].copy_from_slice(&rng.next_u64().to_be_bytes());
            OwnedVal::Uuid(u)
        }
        KeyType::Text => {
            let n = rng.range(5);
            let mut raw = String::new();
            let mut nfc = String::new();
            for _ in 0..n {
                let (r, c) = TEXT_TOKENS[rng.range(TEXT_TOKENS.len())];
                raw.push_str(r);
                nfc.push_str(c);
            }
            OwnedVal::Text { raw, nfc }
        }
        KeyType::Bytes => {
            let alphabet = [0u8, 1, 254, 255, b'a'];
            let n = rng.range(5);
            let mut b = Vec::with_capacity(n);
            for _ in 0..n {
                b.push(alphabet[rng.range(alphabet.len())]);
            }
            OwnedVal::Bytes(b)
        }
    }
}

// covers: A key made of several columns
#[test]
fn random_multi_column_keys_preserve_order_and_prefix_freedom() {
    let mut rng = Rng(0x0123_4567_89AB_CDEF);
    let mut buf_a = Vec::with_capacity(128);
    let mut buf_b = Vec::with_capacity(128);
    let mut types = Vec::with_capacity(3);
    let mut dirs = Vec::with_capacity(3);
    let mut vals_a = Vec::with_capacity(3);
    let mut vals_b = Vec::with_capacity(3);

    for pair_idx in 0..200_000usize {
        let ncols = 1 + rng.range(3);
        types.clear();
        dirs.clear();
        vals_a.clear();
        vals_b.clear();
        for _ in 0..ncols {
            let ty = random_key_type(&mut rng);
            let dir = if rng.chance(30) {
                Direction::Desc
            } else {
                Direction::Asc
            };
            let a = random_value(&mut rng, ty, true);
            let b = if rng.chance(55) {
                a.clone()
            } else {
                random_value(&mut rng, ty, true)
            };
            types.push(ty);
            dirs.push(dir);
            vals_a.push(a);
            vals_b.push(b);
        }

        buf_a.clear();
        buf_b.clear();
        let mut want = Ordering::Equal;
        for i in 0..ncols {
            encode_value(types[i], vals_a[i].as_key_value(), dirs[i], &mut buf_a)
                .expect("encode a");
            encode_value(types[i], vals_b[i].as_key_value(), dirs[i], &mut buf_b)
                .expect("encode b");
            if want == Ordering::Equal {
                let c = vals_a[i].cmp_value(&vals_b[i]);
                want = if dirs[i] == Direction::Desc {
                    c.reverse()
                } else {
                    c
                };
            }
        }
        assert_eq!(buf_a.cmp(&buf_b), want, "order mismatch at pair {pair_idx}");
        if buf_a != buf_b {
            assert!(
                !buf_a.starts_with(&buf_b) && !buf_b.starts_with(&buf_a),
                "prefix violation at pair {pair_idx}"
            );
        }
    }
}

fn random_row_key_and_entry(
    rng: &mut Rng,
    ty: KeyType,
    dir: Direction,
    tenant: u64,
    table_id: u32,
    lsn_val: u64,
) -> (Vec<u8>, Vec<u8>, bool, Option<u8>) {
    let v1 = random_value(rng, ty, false);
    let rk = encode_row_key(&[col_rk(ty, v1.as_key_value(), dir, false)]).expect("random row key");
    let part = [0u8, 1, 127, 128, 129, 255][rng.range(6)];
    if part < 128 {
        let row_k = row_part_key(tenant, table_id, &rk, part).expect("row part");
        (rk, row_k, false, Some(part))
    } else {
        let entry = match rng.range(4) {
            0 => RowEntry::DocEdit(lsn_val),
            1 => RowEntry::DocSnapshot(lsn_val),
            2 => RowEntry::MergeItem(rng.bytes(18).try_into().expect("18")),
            _ => RowEntry::MergeMarker(rng.bytes(18).try_into().expect("18")),
        };
        let col = u16::try_from(rng.range(4)).expect("u16");
        let row_k = row_entry_key(tenant, table_id, &rk, part, col, entry).expect("row entry");
        (rk, row_k, true, Some(128))
    }
}

fn random_tree_key_set(
    rng: &mut Rng,
    ty: KeyType,
    dir: Direction,
) -> Vec<(Table, bool, Vec<u8>, CheckedKey)> {
    let tenant = 16 + u64::try_from(rng.range(3)).expect("u64");
    let table_id = 1 + u32::try_from(rng.range(3)).expect("u32");
    let lsn_val = [1u64, 256, 1 << 32, Lsn::LIMIT - 1][rng.range(4)];
    let lsn = Lsn(lsn_val);
    let (rk, row_k, is_entry, row_part) =
        random_row_key_and_entry(rng, ty, dir, tenant, table_id, lsn_val);
    let unique_k = unique_key(tenant, table_id, &rk).expect("unique");
    let index_k = index_key(tenant, table_id, &rk, &rk).expect("index");
    let link_k = link_key(tenant, table_id, &rk, &rk).expect("link");
    let plen = rng.range(8);
    let pbytes = rng.bytes(plen);
    let plugin_k = plugin_key(tenant, table_id, &pbytes).expect("plugin");
    let past_k = past_key(Table::Row, &row_k, lsn).expect("past");
    let order_lsn = Lsn(lsn_val.max(2));
    let order_k = past_order_key(Lsn(1), Table::Row, &row_k, order_lsn).expect("past_order");
    let once_k = if rng.chance(30) {
        let id: [u8; 18] = rng.bytes(18).try_into().expect("18");
        once_key(tenant, OnceTarget::TxIdentity(id)).expect("once tx")
    } else {
        let fp: [u8; 16] = rng.bytes(16).try_into().expect("16");
        once_key(
            tenant,
            OnceTarget::WriteKey {
                fingerprint: fp,
                actor_row_key: &rk,
            },
        )
        .expect("once wk")
    };
    let row_ck = checked_key(Table::Row, row_part, None);
    vec![
        (Table::Row, is_entry, row_k, row_ck),
        (
            Table::Unique,
            false,
            unique_k,
            checked_key(Table::Unique, None, None),
        ),
        (
            Table::Index,
            false,
            index_k,
            checked_key(Table::Index, None, None),
        ),
        (
            Table::Link,
            false,
            link_k,
            checked_key(Table::Link, None, None),
        ),
        (
            Table::Plugin,
            false,
            plugin_k,
            checked_key(Table::Plugin, None, None),
        ),
        (
            Table::Past,
            is_entry,
            past_k,
            checked_key(Table::Row, row_part, Some(lsn)),
        ),
        (
            Table::PastOrder,
            is_entry,
            order_k,
            checked_key(Table::Row, row_part, Some(order_lsn)),
        ),
        (
            Table::Once,
            false,
            once_k,
            checked_key(Table::Once, None, None),
        ),
    ]
}

#[test]
fn random_tree_keys_prefix_free_and_checkable() {
    let mut rng = Rng(0xFEDC_BA98_7654_3210);
    let tx_lsn = Lsn(Lsn::LIMIT - 1);
    for pair_idx in 0..2_500usize {
        // 2,500 * 8 trees = 20,000 random tree-key pairs sharing (ty, dir) schema per pair.
        let ty = if rng.chance(50) {
            KeyType::Text
        } else {
            KeyType::Int
        };
        let dir = if rng.chance(30) {
            Direction::Desc
        } else {
            Direction::Asc
        };
        let left = random_tree_key_set(&mut rng, ty, dir);
        let right = random_tree_key_set(&mut rng, ty, dir);
        for ((table, is_entry, a, want_a), (_, _, b, _)) in left.iter().zip(right.iter()) {
            assert_eq!(
                check_tree_key(*table, a, tx_lsn, *is_entry),
                Ok(*want_a),
                "check_tree_key failed on pair {pair_idx} {table:?}"
            );
            if a != b {
                assert!(
                    !a.starts_with(b) && !b.starts_with(a),
                    "tree-key prefix violation on pair {pair_idx} {table:?}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Error formatting and privacy
// ---------------------------------------------------------------------------

#[test]
fn key_errors_match_display_debug_and_leak_no_secrets() {
    let simple = [
        KeyError::TypeMismatch,
        KeyError::ScaleOutOfRange,
        KeyError::DecimalOverflow,
        KeyError::BadDecimalText,
        KeyError::Nan,
        KeyError::EmptyColumns,
        KeyError::NotAllowedInRowKey,
        KeyError::PersonalInRowKey,
        KeyError::NullInRowKey,
        KeyError::EmptyKeyPart,
        KeyError::EmptyInUnique,
        KeyError::TooLong,
        KeyError::ReservedTenant,
        KeyError::BadRowPart,
        KeyError::BadLsn,
        KeyError::BadAtKey,
    ];
    for err in simple {
        let disp = format!("{err}");
        let dbg = format!("{err:?}");
        assert_ne!(disp, "");
        assert_eq!(disp, dbg);
        let _: &dyn Error = &err;
    }

    for (table, _, name) in ALL_TABLES {
        for err in [KeyError::BadTreeKey { table }, KeyError::BadRange { table }] {
            let disp = format!("{err}");
            let dbg = format!("{err:?}");
            assert_eq!(disp, dbg);
            assert!(
                disp.contains(name),
                "error {disp:?} should contain table name {name:?}"
            );
            let _: &dyn Error = &err;
        }
    }

    let secret_text = "private-person@example.invalid";
    let secret_bytes = b"SECRETKEYBYTES";
    let secret_hex = "5345435245544b45594259544553";
    let errs = [
        Decimal::parse(secret_text, 2).expect_err("bad dec"),
        encode_row_key(&[RowKeyColumn {
            ty: KeyType::Text,
            value: KeyValue::Text(secret_text),
            dir: Direction::Asc,
            sealed: true,
        }])
        .expect_err("sealed"),
        encode_index_values(
            &[IndexColumn {
                ty: KeyType::Bytes,
                value: KeyValue::Bytes(&vec![b'Q'; 1_025]),
                dir: Direction::Asc,
            }],
            false,
        )
        .expect_err("too long"),
        unique_key(1, 1, &concat(&[&[0x00], secret_bytes])).expect_err("empty in unique"),
        plugin_key(1, 1, &vec![b'Z'; 1_025]).expect_err("plugin too long"),
        once_key(
            1,
            OnceTarget::WriteKey {
                fingerprint: [0xAB; 16],
                actor_row_key: secret_bytes,
            },
        )
        .expect_err("once bad lead"),
        check_tree_key(
            Table::Plugin,
            &concat(&[&be_u64(1), &be_u32(2), &[0x02], secret_bytes]),
            Lsn(5),
            false,
        )
        .expect_err("plugin check"),
        check_at_key(secret_bytes, Lsn(5)).expect_err("at check"),
        check_range_bounds(1, Table::Row, secret_bytes, b"ZZZZ").expect_err("range check"),
    ];
    for err in errs {
        let disp = format!("{err}");
        let dbg = format!("{err:?}");
        assert_eq!(disp, dbg);
        assert!(!disp.contains(secret_text), "leaked secret text: {disp}");
        assert!(!disp.contains("SECRETKEYBYTES"), "leaked secret bytes");
        assert!(!disp.contains(secret_hex), "leaked secret hex");
        assert!(!disp.contains("QQQ"), "leaked index bytes");
        assert!(!disp.contains("ZZZ"), "leaked plugin bytes");
        assert!(!disp.contains("abab"), "leaked fingerprint");
    }
}

// ---------------------------------------------------------------------------
// Pre-validation zero-allocation regression test (M1)
// ---------------------------------------------------------------------------

fn check_no_alloc(
    label: &'static str,
    expected: KeyError,
    failures: &mut Vec<String>,
    f: impl FnOnce() -> Result<Vec<u8>, KeyError>,
) {
    let (res, bytes) = measure_alloc(f);
    assert_eq!(res, Err(expected), "{label}");
    if bytes != 0 {
        failures.push(format!("{label}: allocated {bytes} bytes"));
    }
}

#[test]
fn rejected_tree_key_builders_do_not_allocate_before_validation() {
    let huge = vec![0x01u8; 4_096];
    let mut bad = Vec::new();
    let rt = KeyError::ReservedTenant;
    let tl = KeyError::TooLong;
    let brp = KeyError::BadRowPart;

    check_no_alloc("meta_key reserved", rt, &mut bad, || {
        meta_key(u64::MAX, MetaKey::LastLsn)
    });
    check_no_alloc("row_part_key bad part", brp, &mut bad, || {
        row_part_key(1, 1, &huge, 200)
    });
    check_no_alloc("row_part_key reserved", rt, &mut bad, || {
        row_part_key(u64::MAX, 1, &huge, 0)
    });
    check_no_alloc("row_part_key too long", tl, &mut bad, || {
        row_part_key(1, 1, &huge, 0)
    });
    check_no_alloc("row_entry_key bad part", brp, &mut bad, || {
        row_entry_key(1, 1, &huge, 0, 0, RowEntry::DocEdit(1))
    });
    check_no_alloc("row_entry_key too long", tl, &mut bad, || {
        row_entry_key(1, 1, &huge, 128, 0, RowEntry::DocEdit(1))
    });
    check_no_alloc("unique_key reserved", rt, &mut bad, || {
        unique_key(u64::MAX, 1, &huge)
    });
    check_no_alloc("unique_key too long", tl, &mut bad, || {
        unique_key(1, 1, &huge)
    });
    check_no_alloc(
        "unique_key empty mark",
        KeyError::EmptyInUnique,
        &mut bad,
        || unique_key(1, 1, &[0x00, 0x01]),
    );
    check_no_alloc("index_key reserved", rt, &mut bad, || {
        index_key(u64::MAX, 1, &huge, &huge)
    });
    check_no_alloc("index_key too long", tl, &mut bad, || {
        index_key(1, 1, &huge, &huge)
    });
    check_no_alloc("link_key reserved", rt, &mut bad, || {
        link_key(u64::MAX, 1, &huge, &huge)
    });
    check_no_alloc("link_key too long", tl, &mut bad, || {
        link_key(1, 1, &huge, &huge)
    });
    check_no_alloc("plugin_key reserved", rt, &mut bad, || {
        plugin_key(u64::MAX, 1, &huge)
    });
    check_no_alloc("at_key reserved", rt, &mut bad, || at_key(u64::MAX, Lsn(1)));
    check_no_alloc("brought_key reserved", rt, &mut bad, || {
        brought_key(u64::MAX, Lsn(1))
    });
    check_no_alloc("once_key reserved", rt, &mut bad, || {
        once_key(u64::MAX, write_key_target([0; 16], &huge))
    });
    check_no_alloc("once_key too long", tl, &mut bad, || {
        once_key(1, write_key_target([0; 16], &huge))
    });

    assert!(
        bad.is_empty(),
        "builders allocated before validation:\n{}",
        bad.join("\n")
    );
}
