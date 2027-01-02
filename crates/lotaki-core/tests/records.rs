//! Integration tests for piece 1.11a: log record codecs, `FormatReader`, and `groups.json`.

use lotaki_core::home::{
    ErasureEntry, ErasurePhase, MonthlyKey, TenantKeys, TimelineEntry, encode_meta_erasing,
    encode_meta_last_lsn, encode_meta_tenant_keys, encode_meta_timelines,
};
use lotaki_core::records::{
    CommitHeader, FormatReader, KeptEntry, KeyOpener, MAX_BROUGHT_DEPTH, NowSpec, Origin,
    OriginKind, OtherLine, Place, encode_branch_started, encode_clock, encode_combine,
    encode_commit, encode_delete, encode_erasure, encode_insert, encode_lane_opened,
    encode_layer_event, encode_once, encode_others, encode_range_drop, encode_restore_mark,
    encode_schema_event, encode_tenant_arrived, encode_tenant_left, encode_undo, encode_update,
};
use lotaki_core::row::{
    ColumnFlag, RawColumn, RowPart, encode_row_part, put_bytes, put_var_i64, put_var_u64,
};
use lotaki_store::key::{
    Direction, KeyType, KeyValue, MetaKey, OnceTarget, RowEntry, encode_value, index_key, link_key,
    meta_key, once_key, past_key, past_order_key, plugin_key, row_entry_key, row_part_key,
    unique_key,
};
use lotaki_store::{
    Change, Expect, Kind, Lsn, Memory, Reader, Save, Store, StoreError, Table, Tables, Transaction,
    Value,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

const GROUPS_JSON: &str = include_str!("../../../docs/spec/cases/format/groups.json");

// ---------------------------------------------------------------------------
// Minimal in-test JSON parser (zero external crates)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum RawJson {
    Null,
    Bool(bool),
    Int(i64),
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

    fn as_array(&self) -> &[RawJson] {
        match self {
            Self::Array(items) => items,
            other => panic!("expected JSON array, got {other:?}"),
        }
    }

    fn as_object(&self) -> &[(String, RawJson)] {
        match self {
            Self::Object(entries) => entries,
            other => panic!("expected JSON object, got {other:?}"),
        }
    }

    fn field(&self, key: &str) -> &RawJson {
        self.as_object()
            .iter()
            .find(|(k, _)| k == key)
            .map_or_else(|| panic!("missing JSON field `{key}`"), |(_, v)| v)
    }
}

struct RawJsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> RawJsonParser<'a> {
    fn parse(input: &'a str) -> RawJson {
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
        while let Some(&b) = self.bytes.get(self.pos) {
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
        assert_eq!(self.bump(), expected, "unexpected byte at {}", self.pos);
    }

    fn parse_value(&mut self) -> RawJson {
        self.skip_ws();
        match self.peek() {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => RawJson::Str(self.parse_string()),
            b't' => {
                self.expect_bytes(b"true");
                RawJson::Bool(true)
            }
            b'f' => {
                self.expect_bytes(b"false");
                RawJson::Bool(false)
            }
            b'n' => {
                self.expect_bytes(b"null");
                RawJson::Null
            }
            b'-' | b'0'..=b'9' => RawJson::Int(self.parse_int()),
            other => panic!("unexpected JSON byte {other} at {}", self.pos),
        }
    }

    fn expect_bytes(&mut self, lit: &[u8]) {
        let end = self.pos + lit.len();
        assert_eq!(&self.bytes[self.pos..end], lit);
        self.pos = end;
    }

    fn parse_object(&mut self) -> RawJson {
        self.expect(b'{');
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == b'}' {
            self.bump();
            return RawJson::Object(entries);
        }
        loop {
            self.skip_ws();
            let key = self.parse_string();
            self.skip_ws();
            self.expect(b':');
            let value = self.parse_value();
            entries.push((key, value));
            self.skip_ws();
            match self.bump() {
                b',' => {}
                b'}' => return RawJson::Object(entries),
                other => panic!("expected ',' or '}}', got {other}"),
            }
        }
    }

    fn parse_array(&mut self) -> RawJson {
        self.expect(b'[');
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == b']' {
            self.bump();
            return RawJson::Array(items);
        }
        loop {
            items.push(self.parse_value());
            self.skip_ws();
            match self.bump() {
                b',' => {}
                b']' => return RawJson::Array(items),
                other => panic!("expected ',' or ']', got {other}"),
            }
        }
    }

    fn parse_string(&mut self) -> String {
        self.expect(b'"');
        let mut out = String::new();
        loop {
            match self.bump() {
                b'"' => return out,
                b'\\' => match self.bump() {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4();
                        out.push(char::from_u32(u32::from(code)).unwrap());
                    }
                    other => panic!("bad JSON escape {other}"),
                },
                b => out.push(char::from(b)),
            }
        }
    }

    fn parse_hex4(&mut self) -> u16 {
        let mut val = 0_u16;
        for _ in 0..4 {
            let b = self.bump();
            let d = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => panic!("bad hex digit {b}"),
            };
            val = (val << 4) | d;
        }
        val
    }

    fn parse_int(&mut self) -> i64 {
        let start = self.pos;
        if self.peek() == b'-' {
            self.bump();
        }
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap();
        s.parse::<i64>().unwrap()
    }
}

fn from_hex(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2));
    let mut out = Vec::with_capacity(hex.len() / 2);
    let b = hex.as_bytes();
    let (pairs, _) = b.as_chunks::<2>();
    for &[hi_b, lo_b] in pairs {
        let hi = hex_nibble(hi_b);
        let lo = hex_nibble(lo_b);
        out.push((hi << 4) | lo);
    }
    out
}

fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => panic!("invalid hex byte {b}"),
    }
}

// ---------------------------------------------------------------------------
// Mock Tables and KeyOpener
// ---------------------------------------------------------------------------

#[derive(Default)]
struct MockTables {
    data: BTreeMap<(Table, Vec<u8>), Value>,
    ignored: BTreeSet<Table>,
    ops: RefCell<Vec<(String, Table)>>,
    fail_get: Option<StoreError>,
    fail_put: Option<StoreError>,
    fail_delete: Option<StoreError>,
    fail_drop_range: Option<StoreError>,
}

impl Tables for MockTables {
    fn needs(&self, table: Table) -> bool {
        !self.ignored.contains(&table)
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        self.ops.borrow_mut().push(("get".to_owned(), table));
        if let Some(err) = &self.fail_get {
            return Err(err.clone());
        }
        Ok(self.data.get(&(table, key.to_vec())).cloned())
    }

    fn put(&mut self, table: Table, key: &[u8], value: Value) -> Result<(), StoreError> {
        self.ops.borrow_mut().push(("put".to_owned(), table));
        if let Some(err) = &self.fail_put {
            return Err(err.clone());
        }
        let _ = self.data.insert((table, key.to_vec()), value);
        Ok(())
    }

    fn delete(&mut self, table: Table, key: &[u8]) -> Result<(), StoreError> {
        self.ops.borrow_mut().push(("delete".to_owned(), table));
        if let Some(err) = &self.fail_delete {
            return Err(err.clone());
        }
        let _ = self.data.remove(&(table, key.to_vec()));
        Ok(())
    }

    fn drop_range(&mut self, table: Table, from: &[u8], to: &[u8]) -> Result<(), StoreError> {
        self.ops.borrow_mut().push(("drop_range".to_owned(), table));
        if let Some(err) = &self.fail_drop_range {
            return Err(err.clone());
        }
        self.data
            .retain(|(t, k), _| *t != table || !(k.as_slice() >= from && k.as_slice() < to));
        Ok(())
    }
}

type OpenerCall = (u8, Vec<[u8; 16]>, Vec<u8>);

struct RecordingOpener {
    calls: Mutex<Vec<OpenerCall>>,
    result: Result<Vec<u8>, StoreError>,
}

impl RecordingOpener {
    fn new(result: Result<Vec<u8>, StoreError>) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            result,
        }
    }
}

impl KeyOpener for RecordingOpener {
    fn open(&self, tree: u8, key_ids: &[[u8; 16]], sealed: &[u8]) -> Result<Vec<u8>, StoreError> {
        self.calls
            .lock()
            .unwrap()
            .push((tree, key_ids.to_vec(), sealed.to_vec()));
        self.result.clone()
    }
}

// ---------------------------------------------------------------------------
// Wire builders and fixtures
// ---------------------------------------------------------------------------

fn text_rk(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    encode_value(KeyType::Text, KeyValue::Text(s), Direction::Asc, &mut out).unwrap();
    out
}

fn int_rk(n: i64) -> Vec<u8> {
    let mut out = Vec::new();
    encode_value(KeyType::Int, KeyValue::Int(n), Direction::Asc, &mut out).unwrap();
    out
}

fn zz(n: i64) -> Vec<u8> {
    let mut out = Vec::new();
    put_var_i64(n, &mut out);
    out
}

fn part0(version: u64, columns: Vec<RawColumn>) -> Vec<u8> {
    encode_row_part(
        0,
        &RowPart {
            version: Some(version),
            columns,
        },
    )
    .unwrap()
}

fn partn(part_no: u8, columns: Vec<RawColumn>) -> Vec<u8> {
    encode_row_part(
        part_no,
        &RowPart {
            version: None,
            columns,
        },
    )
    .unwrap()
}

fn plain_col(id: u16, bytes: &[u8]) -> RawColumn {
    RawColumn {
        id,
        flag: ColumnFlag::Plain,
        bytes: bytes.to_vec(),
    }
}

fn empty_col(id: u16) -> RawColumn {
    RawColumn {
        id,
        flag: ColumnFlag::Empty,
        bytes: Vec::new(),
    }
}

fn sealed_key_col(id: u16, fill: u8) -> RawColumn {
    RawColumn {
        id,
        flag: ColumnFlag::SealedKey,
        bytes: vec![fill; 44],
    }
}

fn sealed_list_col(id: u16, fill: u8) -> RawColumn {
    RawColumn {
        id,
        flag: ColumnFlag::SealedKeyList,
        bytes: vec![fill; 36],
    }
}

fn no_origin() -> Origin {
    Origin {
        layer: None,
        added_by: None,
    }
}

fn place(tenant: u64, table: u32, rk: Vec<u8>, part: u8) -> Place {
    Place {
        tenant,
        table,
        row_key: rk,
        part,
    }
}

fn now_plain(lsn: u64) -> NowSpec {
    NowSpec {
        kind: 1,
        lsn: Lsn(lsn),
        note: None,
    }
}

fn commit_header(tenants: Vec<u64>, record_count: u64) -> CommitHeader {
    CommitHeader {
        time_us: 1_790_000_000_000_000,
        tenants,
        who: vec![int_rk(1)],
        task: Vec::new(),
        before: 0,
        home_timeline: 77,
        home_lsn: Lsn(4),
        schema_version: 1,
        record_count,
    }
}

fn build_tx(tenants: Vec<u64>, records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = encode_commit(&commit_header(tenants, records.len() as u64)).unwrap();
    for r in records {
        out.extend_from_slice(r);
    }
    out
}

fn raw_record(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    put_bytes(payload, &mut out);
    out
}

fn raw_commit(tenants: &[u64], who: &[&[u8]], record_count: u64) -> Vec<u8> {
    let mut p = Vec::new();
    put_var_i64(1, &mut p);
    put_var_u64(tenants.len() as u64, &mut p);
    for &t in tenants {
        put_var_u64(t, &mut p);
    }
    put_var_u64(who.len() as u64, &mut p);
    for w in who {
        put_bytes(w, &mut p);
    }
    put_bytes(&[], &mut p);
    put_var_u64(0, &mut p);
    p.extend_from_slice(&77_u64.to_le_bytes());
    put_var_u64(4, &mut p);
    put_var_u64(1, &mut p);
    put_var_u64(record_count, &mut p);
    raw_record(1, &p)
}

fn raw_tx(tenants: &[u64], records: &[Vec<u8>]) -> Vec<u8> {
    let actor = int_rk(1);
    let mut out = raw_commit(tenants, &[&actor], records.len() as u64);
    for r in records {
        out.extend_from_slice(r);
    }
    out
}

fn raw_now(kind: u8, explicit_lsn: Option<u64>, note: Option<u64>) -> Vec<u8> {
    let mut b = kind;
    if explicit_lsn.is_some() {
        b |= 64;
    }
    if note.is_some() {
        b |= 128;
    }
    let mut out = vec![b];
    if let Some(l) = explicit_lsn {
        put_var_u64(l, &mut out);
    }
    if let Some(n) = note {
        put_var_u64(n, &mut out);
    }
    out
}

fn raw_place(origin: &[u8], tenant: u64, table: u32, rk: &[u8], part: u8) -> Vec<u8> {
    let mut out = origin.to_vec();
    put_var_u64(tenant, &mut out);
    put_var_u64(u64::from(table), &mut out);
    put_bytes(rk, &mut out);
    out.push(part);
    out
}

fn raw_unsealed_payload(key: &[u8], now: &[u8], contents: Option<&[u8]>, kept: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    put_bytes(key, &mut out);
    out.extend_from_slice(now);
    if let Some(c) = contents {
        put_bytes(c, &mut out);
    }
    out.extend_from_slice(kept);
    out
}

fn assert_damaged(res: &Result<(), StoreError>, label: &str) {
    assert!(
        matches!(res, Err(StoreError::Damaged(_))),
        "expected Damaged for {label}, got {res:?}"
    );
}

fn group_lsn_first(group: &[u8]) -> Lsn {
    Lsn(u64::from_le_bytes(group[8..16].try_into().unwrap()))
}

fn group_lsn_last(group: &[u8]) -> Lsn {
    Lsn(u64::from_le_bytes(group[16..24].try_into().unwrap()))
}

// ---------------------------------------------------------------------------
// 1. groups.json vectors
// ---------------------------------------------------------------------------

#[test]
fn groups_json_sample_two_commits() {
    let doc = RawJsonParser::parse(GROUPS_JSON);
    let group = from_hex(doc.field("group").as_str());
    let contents = from_hex(doc.field("contents").as_str());
    assert_eq!(group.len(), 1_111);
    assert_eq!(contents.len(), 1_055);
    assert_eq!(&group[56..], contents.as_slice());

    let reader = FormatReader::new();
    let (tx0_len, tx0_tenants) = reader.first(Lsn(6), &contents).expect("tx0 must parse");
    assert_eq!(tx0_tenants, vec![20]);
    let (tx1_len, tx1_tenants) = reader
        .first(Lsn(7), &contents[tx0_len..])
        .expect("tx1 must parse");
    assert_eq!(tx1_tenants, vec![20]);
    assert_eq!(tx0_len + tx1_len, contents.len());

    let mut tables = MockTables::default();
    reader
        .repeat(Lsn(6), &contents[..tx0_len], &mut tables)
        .expect("tx0 replay must succeed");
    assert_eq!(tables.data.len(), 2);

    // tx1 contains sealed Record 26 lines and reader has no KeyOpener.
    assert_damaged(
        &reader.repeat(Lsn(7), &contents[tx0_len..], &mut tables),
        "sample tx1 without KeyOpener",
    );
}

#[test]
fn groups_json_all_28_right_entries() {
    let doc = RawJsonParser::parse(GROUPS_JSON);
    let rights = doc.field("right").as_array();
    assert_eq!(rights.len(), 28);

    let reader = FormatReader::default();
    for (idx, item) in rights.iter().enumerate() {
        let group = from_hex(item.field("group").as_str());
        let tx = &group[56..];
        let what = item.field("what").as_str();
        let expected_tenants = match idx {
            15 => vec![20, 21],
            22 => vec![u64::MAX - 1],
            _ => vec![20],
        };
        assert_eq!(
            reader.first(Lsn(7), tx),
            Some((tx.len(), expected_tenants.clone())),
            "right[{idx}] ({what}) failed first"
        );

        // Trailing garbage bytes leave consumed == tx.len() in first and fail repeat.
        let mut with_tail = tx.to_vec();
        with_tail.extend_from_slice(&[0x01, 0x00]);
        assert_eq!(
            reader.first(Lsn(7), &with_tail),
            Some((tx.len(), expected_tenants)),
            "right[{idx}] ({what}) failed first with tail"
        );
        let mut tail_tables = MockTables::default();
        assert_damaged(
            &reader.repeat(Lsn(7), &with_tail, &mut tail_tables),
            &format!("right[{idx}] trailing bytes"),
        );

        let mut tables = MockTables::default();
        if matches!(idx, 0 | 1 | 5 | 6 | 7) {
            // Delta Record 3/5 requires an existing Ordinary row on empty tables.
            assert_damaged(
                &reader.repeat(Lsn(7), tx, &mut tables),
                &format!("right[{idx}] delta on empty table"),
            );
            let rk = text_rk("c-9");
            let part = u8::from(idx == 5);
            let key = row_part_key(20, 1024, &rk, part).unwrap();
            let base = if part == 0 {
                part0(1, vec![plain_col(1, b"c-9"), plain_col(3, &zz(1))])
            } else {
                partn(1, vec![sealed_key_col(2, 0)])
            };
            let _ = tables.data.insert(
                (Table::Row, key),
                Value {
                    kind: Kind::Ordinary,
                    lsn: Lsn(5),
                    older: None,
                    contents: base,
                },
            );
            reader
                .repeat(Lsn(7), tx, &mut tables)
                .unwrap_or_else(|e| panic!("right[{idx}] ({what}) seeded repeat failed: {e}"));
        } else if matches!(idx, 14 | 15) {
            assert_damaged(
                &reader.repeat(Lsn(7), tx, &mut tables),
                &format!("right[{idx}] sealed without KeyOpener"),
            );
        } else {
            reader
                .repeat(Lsn(7), tx, &mut tables)
                .unwrap_or_else(|e| panic!("right[{idx}] ({what}) repeat failed: {e}"));
        }
    }
}

#[test]
fn groups_json_all_record_level_damaged_entries() {
    let doc = RawJsonParser::parse(GROUPS_JSON);
    let damaged = doc.field("damaged").as_array();
    assert_eq!(damaged.len(), 135);

    let reader = FormatReader::new();

    // damaged[3]: more LSNs than commits (2 valid commits, first = 6, last = 9).
    let d3 = from_hex(damaged[3].field("group").as_str());
    let first3 = group_lsn_first(&d3);
    let last3 = group_lsn_last(&d3);
    assert_eq!((first3, last3), (Lsn(6), Lsn(9)));
    let body3 = &d3[56..];
    let (n0, _) = reader.first(first3, body3).expect("d3 tx0 parses");
    let (n1, _) = reader
        .first(Lsn(first3.0 + 1), &body3[n0..])
        .expect("d3 tx1 parses");
    assert_eq!(n0 + n1, body3.len());
    assert_ne!(2_u64, last3.0 - first3.0 + 1);

    // damaged[4]: a record that stops (tx0 ok, tx1 truncated).
    let d4 = from_hex(damaged[4].field("group").as_str());
    let body4 = &d4[56..];
    let (ok_len, _) = reader.first(Lsn(6), body4).expect("d4 tx0 parses");
    assert_eq!(reader.first(Lsn(7), &body4[ok_len..]), None);

    // damaged[7..=134]: every record-level damaged entry rejected by first and repeat.
    for (idx, item) in damaged.iter().enumerate().skip(7) {
        let group = from_hex(item.field("group").as_str());
        let lsn = group_lsn_first(&group);
        let tx = &group[56..];
        let why = item.field("why").as_str();
        assert_eq!(
            reader.first(lsn, tx),
            None,
            "damaged[{idx}] ({why}) unexpectedly passed first"
        );
        let mut tables = MockTables::default();
        assert_damaged(
            &reader.repeat(lsn, tx, &mut tables),
            &format!("damaged[{idx}] ({why})"),
        );
    }
}

// ---------------------------------------------------------------------------
// 2. FormatReader LSN bounds, reserved/unknown kinds, framing, and OOM guards
// ---------------------------------------------------------------------------

#[test]
fn reader_rejects_bad_lsns_reserved_kinds_and_framing_errors() {
    let reader = FormatReader::new();
    let empty_tx = raw_tx(&[20], &[]);

    for bad_lsn in [Lsn(0), Lsn(Lsn::LIMIT), Lsn(Lsn::LIMIT + 1)] {
        assert_eq!(reader.first(bad_lsn, &empty_tx), None);
        assert_damaged(
            &reader.repeat(bad_lsn, &empty_tx, &mut MockTables::default()),
            "bad lsn",
        );
    }

    // Reserved kinds 6, 7, 8 and unknown kinds 0, 30, 50, 127 rejected.
    for kind in [0_u8, 6, 7, 8, 30, 50, 127] {
        let tx = raw_tx(&[20], &[raw_record(kind, &[])]);
        assert_eq!(reader.first(Lsn(7), &tx), None, "kind {kind}");
        assert_damaged(
            &reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
            &format!("kind {kind}"),
        );
    }

    // Skippable kinds 128, 200, 255 accepted and touch no tables.
    for kind in [128_u8, 200, 255] {
        let tx = raw_tx(&[20], &[raw_record(kind, b"future")]);
        assert_eq!(reader.first(Lsn(7), &tx), Some((tx.len(), vec![20])));
        let mut tables = MockTables::default();
        reader.repeat(Lsn(7), &tx, &mut tables).unwrap();
        assert!(tables.ops.borrow().is_empty());
    }

    // Record 27 jump rejected inside a transaction.
    let jump_tx = raw_tx(&[20], &[raw_record(27, &[99])]);
    assert_eq!(reader.first(Lsn(7), &jump_tx), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &jump_tx, &mut MockTables::default()),
        "jump inside tx",
    );

    // Non-canonical varint length in record header.
    let non_canon = vec![1, 0x80, 0x00];
    assert_eq!(reader.first(Lsn(7), &non_canon), None);

    // Empty input, missing commit record, truncated record, fewer records than record_count,
    // and extra Record 1 before record_count completes.
    let actor = int_rk(1);
    let fewer = raw_commit(&[20], &[&actor], 2);
    let mut extra_commit = raw_commit(&[20], &[&actor], 1);
    extra_commit.extend_from_slice(&raw_commit(&[20], &[&actor], 0));
    let mut with_skip = raw_commit(&[20], &[&actor], 1);
    with_skip.extend_from_slice(&raw_record(200, b"ok"));
    for bad in [
        Vec::new(),
        raw_record(200, b"no commit"),
        with_skip[..with_skip.len() - 1].to_vec(),
        fewer,
        extra_commit,
    ] {
        assert_eq!(reader.first(Lsn(7), &bad), None);
        assert_damaged(
            &reader.repeat(Lsn(7), &bad, &mut MockTables::default()),
            "framing error",
        );
    }

    // Huge varint counts must fail fast without allocating.
    let mut huge_tenants = Vec::new();
    put_var_i64(1, &mut huge_tenants);
    put_var_u64(u64::MAX, &mut huge_tenants);
    let huge_tx = raw_record(1, &huge_tenants);
    assert_eq!(reader.first(Lsn(7), &huge_tx), None);

    let mut huge_sets = Vec::new();
    put_var_u64(u64::MAX, &mut huge_sets);
    let huge_26 = raw_tx(&[20], &[raw_record(26, &huge_sets)]);
    assert_eq!(reader.first(Lsn(7), &huge_26), None);

    let mut huge_ids = Vec::new();
    put_var_u64(u64::MAX, &mut huge_ids);
    let huge_21 = raw_tx(&[20], &[raw_record(21, &huge_ids)]);
    assert_eq!(reader.first(Lsn(7), &huge_21), None);
}

// ---------------------------------------------------------------------------
// 3. Record 9, Record 22, Record 26, and KeyOpener edge cases
// ---------------------------------------------------------------------------

#[test]
fn record_9_once_validation_and_replay() {
    let reader = FormatReader::new();
    let actor = int_rk(1);
    let suffix = once_key(
        20,
        OnceTarget::WriteKey {
            fingerprint: [0xAB; 16],
            actor_row_key: &actor,
        },
    )
    .unwrap()[8..]
        .to_vec();
    let tx_suffix = once_key(20, OnceTarget::TxIdentity([0xCD; 18])).unwrap()[8..].to_vec();

    let make_contents = |expiry: i64, status: u8, flag: u8, answer: Option<&[u8]>, tail: &[u8]| {
        let mut c = Vec::new();
        put_var_i64(expiry, &mut c);
        c.extend_from_slice(&[0x11; 16]);
        c.push(status);
        c.push(flag);
        if let Some(a) = answer {
            put_bytes(a, &mut c);
        }
        c.extend_from_slice(tail);
        c
    };

    // Valid negative expiry and all answer flags 0..=4.
    let valid_cases = [
        (suffix.clone(), make_contents(-999, 1, 0, Some(b"ok"), &[])),
        (tx_suffix.clone(), make_contents(10, 2, 1, None, &[])),
        (suffix.clone(), make_contents(0, 1, 2, Some(&[7; 44]), &[])),
        (suffix.clone(), make_contents(1, 2, 3, Some(&[8; 36]), &[])),
        (tx_suffix.clone(), make_contents(2, 1, 4, None, &[])),
    ];
    for (k, c) in valid_cases {
        let rec = encode_once(&k, &c).unwrap();
        let tx = build_tx(vec![20], &[rec]);
        assert_eq!(reader.first(Lsn(7), &tx), Some((tx.len(), vec![20])));
        let mut tables = MockTables::default();
        reader.repeat(Lsn(7), &tx, &mut tables).unwrap();
        let mut expected_key = 20_u64.to_be_bytes().to_vec();
        expected_key.extend_from_slice(&k);
        assert_eq!(
            tables.data.get(&(Table::Once, expected_key)),
            Some(&Value {
                kind: Kind::Ordinary,
                lsn: Lsn(7),
                older: None,
                contents: c,
            })
        );
    }

    // Invalid cases rejected by both encode_once and FormatReader.
    let invalid_cases = [
        (suffix.clone(), make_contents(1, 0, 1, None, &[])), // status 0
        (suffix.clone(), make_contents(1, 3, 1, None, &[])), // status 3
        (suffix.clone(), make_contents(1, 1, 5, None, &[])), // flag 5
        (suffix.clone(), make_contents(1, 1, 2, Some(&[7; 43]), &[])), // seal 43
        (suffix.clone(), make_contents(1, 1, 3, Some(&[8; 35]), &[])), // seal 35
        (suffix.clone(), make_contents(1, 1, 1, None, &[0])), // trailing byte
        (b"\x02short".to_vec(), make_contents(1, 1, 1, None, &[])), // bad suffix
    ];
    for (k, c) in invalid_cases {
        assert_eq!(encode_once(&k, &c), Err(StoreError::BadRecords));
        let mut p = Vec::new();
        put_bytes(&k, &mut p);
        put_bytes(&c, &mut p);
        let tx = raw_tx(&[20], &[raw_record(9, &p)]);
        assert_eq!(reader.first(Lsn(7), &tx), None);
    }

    // Multi-tenant commit containing Record 9 rejected.
    let rec = encode_once(&tx_suffix, &make_contents(1, 1, 1, None, &[])).unwrap();
    let multi = build_tx(vec![20, 21], &[rec]);
    assert_eq!(reader.first(Lsn(7), &multi), None);
}

#[test]
fn record_22_range_drop_rules_and_decision_11() {
    let reader = FormatReader::new();
    let t20 = 20_u64.to_be_bytes();
    let t21 = 21_u64.to_be_bytes();
    let t22 = 22_u64.to_be_bytes();

    // Decision 11: matches format_reference.py line 506 (allows record.tenant = 21 inside [20]).
    let from21 = [t21.as_slice(), &5_u32.to_be_bytes()].concat();
    let to22 = t22.to_vec();
    let r21 = encode_range_drop(21, 4, &from21, &to22).unwrap();
    let tx21 = build_tx(vec![20], &[r21]);
    assert_eq!(reader.first(Lsn(7), &tx21), Some((tx21.len(), vec![20])));

    // Multi-tenant rejected; tree 10 (at) rejected; t == u64::MAX rejected; bad bounds rejected.
    let r20 = encode_range_drop(20, 4, &t20, &t21).unwrap();
    assert_eq!(
        reader.first(Lsn(7), &build_tx(vec![20, 21], std::slice::from_ref(&r20))),
        None
    );
    assert_eq!(
        encode_range_drop(20, 10, &t20, &t21),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_range_drop(
            u64::MAX,
            2,
            &u64::MAX.to_be_bytes(),
            &u64::MAX.to_be_bytes()
        ),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_range_drop(20, 2, &t21, &t20),
        Err(StoreError::BadRecords)
    );

    // Record 22 with t = 20 and bounds of tenant 21 rejected (matches damaged[34]).
    let mut bad_p = Vec::new();
    put_var_u64(20, &mut bad_p);
    bad_p.push(4);
    put_bytes(&from21, &mut bad_p);
    put_bytes(&to22, &mut bad_p);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(22, &bad_p)])),
        None
    );

    // Valid replay drops keys in [from, to) only when Table is needed.
    let mut block_from = t20.to_vec();
    block_from.extend_from_slice(&5_u32.to_be_bytes());
    block_from.extend_from_slice(&1_u64.to_be_bytes());
    let mut block_to = t20.to_vec();
    block_to.extend_from_slice(&5_u32.to_be_bytes());
    block_to.extend_from_slice(&9_u64.to_be_bytes());
    let mut tables = MockTables::default();
    let k_in = [block_from.as_slice(), b"a"].concat();
    let k_out = [block_to.as_slice(), b"b"].concat();
    let v = Value {
        kind: Kind::Ordinary,
        lsn: Lsn(3),
        older: None,
        contents: Vec::new(),
    };
    let _ = tables.data.insert((Table::Block, k_in.clone()), v.clone());
    let _ = tables.data.insert((Table::Block, k_out.clone()), v);
    let rec_block = encode_range_drop(20, 7, &block_from, &block_to).unwrap();
    reader
        .repeat(Lsn(7), &build_tx(vec![20], &[rec_block]), &mut tables)
        .unwrap();
    assert!(!tables.data.contains_key(&(Table::Block, k_in)));
    assert!(tables.data.contains_key(&(Table::Block, k_out)));
}

#[test]
fn record_26_key_opener_and_independent_past_gating() {
    let rk = text_rk("c-9");
    let ik = index_key(20, 5, &text_rk("todo"), &rk).unwrap();
    let key_id = [0x42_u8; 16];
    let sealed_bytes = vec![0xEE_u8; 48];
    let kept_entry_bytes = vec![];
    let mut kept_wire = vec![1_u8, 1 | 64]; // 1 entry, Ordinary with explicit at
    put_var_u64(4, &mut kept_wire); // at = 4
    put_var_u64(2, &mut kept_wire); // carried = 2 (distinct from at!)
    put_bytes(&kept_entry_bytes, &mut kept_wire);

    let unsealed = raw_unsealed_payload(&ik, &raw_now(1, None, Some(4)), Some(&[]), &kept_wire);
    let opener = Arc::new(RecordingOpener::new(Ok(unsealed)));
    let cloned = Arc::clone(&opener);
    let reader = FormatReader::with_key_opener(cloned);

    let rec = encode_others(
        &[vec![key_id]],
        &[OtherLine::Sealed {
            set_index: 0,
            owner: None,
            tree: 4,
            sealed: sealed_bytes.clone(),
        }],
        &[20],
        Lsn(7),
    )
    .unwrap();
    let tx = build_tx(vec![20], &[rec]);
    assert_eq!(reader.first(Lsn(7), &tx), Some((tx.len(), vec![20])));

    let mut tables = MockTables::default();
    reader.repeat(Lsn(7), &tx, &mut tables).unwrap();
    assert_eq!(
        *opener.calls.lock().unwrap(),
        vec![(4, vec![key_id], sealed_bytes.clone())]
    );
    assert_eq!(
        tables.data.get(&(Table::Index, ik.clone())),
        Some(&Value {
            kind: Kind::Ordinary,
            lsn: Lsn(7),
            older: Some(Lsn(4)),
            contents: Vec::new(),
        })
    );
    let pk = past_key(Table::Index, &ik, Lsn(4)).unwrap();
    assert_eq!(
        tables.data.get(&(Table::Past, pk.clone())),
        Some(&Value {
            kind: Kind::Ordinary,
            lsn: Lsn(2), // carried, NOT at (4)
            older: None,
            contents: Vec::new(),
        })
    );

    // Independent gating: Index ignored, Past needed.
    let mut past_only = MockTables::default();
    let _ = past_only.ignored.insert(Table::Index);
    reader.repeat(Lsn(7), &tx, &mut past_only).unwrap();
    assert!(
        past_only
            .ops
            .borrow()
            .iter()
            .all(|(_, t)| *t == Table::Past)
    );
    assert!(past_only.data.contains_key(&(Table::Past, pk)));

    // Independent gating: Index needed, Past ignored.
    let mut idx_only = MockTables::default();
    let _ = idx_only.ignored.insert(Table::Past);
    reader.repeat(Lsn(7), &tx, &mut idx_only).unwrap();
    assert!(
        idx_only
            .ops
            .borrow()
            .iter()
            .all(|(_, t)| *t == Table::Index)
    );
    assert!(idx_only.data.contains_key(&(Table::Index, ik)));
}

#[test]
fn record_26_key_opener_errors_and_bad_payloads() {
    let rk = text_rk("c-9");
    let ik = index_key(20, 5, &text_rk("todo"), &rk).unwrap();
    let key_id = [0x42_u8; 16];
    let sealed_bytes = vec![0xEE_u8; 48];
    let rec = encode_others(
        &[vec![key_id]],
        &[OtherLine::Sealed {
            set_index: 0,
            owner: None,
            tree: 4,
            sealed: sealed_bytes.clone(),
        }],
        &[20],
        Lsn(7),
    )
    .unwrap();
    let tx = build_tx(vec![20], &[rec]);

    let err_opener = Arc::new(RecordingOpener::new(Err(StoreError::Io(
        "key fail".to_owned(),
    ))));
    let err_reader = FormatReader::with_key_opener(err_opener);
    assert_eq!(
        err_reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
        Err(StoreError::Io("key fail".to_owned()))
    );

    let ik21 = index_key(21, 5, &text_rk("todo"), &rk).unwrap();
    let wrong_owner_payload = raw_unsealed_payload(&ik21, &raw_now(1, None, None), Some(&[]), &[0]);
    let wrong_reader =
        FormatReader::with_key_opener(Arc::new(RecordingOpener::new(Ok(wrong_owner_payload))));
    let mt_rec = encode_others(
        &[vec![key_id]],
        &[OtherLine::Sealed {
            set_index: 0,
            owner: Some(20),
            tree: 4,
            sealed: sealed_bytes,
        }],
        &[20, 21],
        Lsn(7),
    )
    .unwrap();
    assert_damaged(
        &wrong_reader.repeat(
            Lsn(7),
            &build_tx(vec![20, 21], &[mt_rec]),
            &mut MockTables::default(),
        ),
        "wrong owner inside opened payload",
    );

    let with_tail = raw_unsealed_payload(&ik, &raw_now(1, None, None), Some(&[]), &[0, 0xFF]);
    let tail_reader = FormatReader::with_key_opener(Arc::new(RecordingOpener::new(Ok(with_tail))));
    assert_damaged(
        &tail_reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
        "trailing bytes in opened payload",
    );

    let trunc_reader =
        FormatReader::with_key_opener(Arc::new(RecordingOpener::new(Ok(vec![1, 2]))));
    assert_damaged(
        &trunc_reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
        "truncated opened payload",
    );

    let bad_seen = raw_unsealed_payload(&ik, &raw_now(1, None, Some(7)), Some(&[]), &[0]);
    let seen_reader = FormatReader::with_key_opener(Arc::new(RecordingOpener::new(Ok(bad_seen))));
    assert_damaged(
        &seen_reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
        "Seen violation in opened payload",
    );
}

#[test]
fn record_26_flags_and_branch_owner() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let ix = index_key(20, 5, &text_rk("x"), &rk).unwrap();

    // Invalid flags 5, 7, 8 rejected.
    for bad_flag in [5_u8, 7, 8] {
        let mut p = vec![0, 1, bad_flag, 4];
        put_bytes(&ix, &mut p);
        p.extend_from_slice(&raw_now(1, None, None));
        put_bytes(&[], &mut p);
        p.push(0);
        assert_eq!(
            reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(26, &p)])),
            None
        );
    }

    // flag & 4 on index or past wrapping index rejected.
    for (tree, key) in [
        (4_u8, ix),
        (
            8_u8,
            past_key(
                Table::Index,
                &index_key(20, 5, &text_rk("x"), &rk).unwrap(),
                Lsn(5),
            )
            .unwrap(),
        ),
    ] {
        let rec = encode_others(
            &[],
            &[OtherLine::Open {
                tree,
                owner: None,
                is_entry: true,
                key,
                now: now_plain(if tree == 8 { 5 } else { 7 }),
                contents: Vec::new(),
                kept: Vec::new(),
            }],
            &[20],
            Lsn(7),
        );
        assert_eq!(rec, Err(StoreError::BadRecords));
    }

    // Branch/layer owner key prefix absent from commit.tenants is allowed in multi-tenant commit.
    let branch_ix = index_key(23, 5, &text_rk("x"), &rk).unwrap();
    let branch_rec = encode_others(
        &[],
        &[OtherLine::Open {
            tree: 4,
            owner: Some(20),
            is_entry: false,
            key: branch_ix,
            now: now_plain(7),
            contents: Vec::new(),
            kept: Vec::new(),
        }],
        &[20, 21],
        Lsn(7),
    )
    .unwrap();
    let branch_tx = build_tx(vec![20, 21], &[branch_rec]);
    assert_eq!(
        reader.first(Lsn(7), &branch_tx),
        Some((branch_tx.len(), vec![20, 21]))
    );
}

#[test]
fn record_26_forbidden_sealed_trees_and_delete() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let uk = unique_key(20, 5, &text_rk("x")).unwrap();

    // Sealed lines forbidden for trees 1, 2, 7, 10, 11, 12.
    for tree in [1_u8, 2, 7, 10, 11, 12] {
        assert_eq!(
            encode_others(
                &[vec![[1; 16]]],
                &[OtherLine::Sealed {
                    set_index: 0,
                    owner: None,
                    tree,
                    sealed: vec![0; 40]
                }],
                &[20],
                Lsn(7),
            ),
            Err(StoreError::BadRecords)
        );
    }

    // Record 26 now.kind == 0 deletes from target table.
    let mut tables = MockTables::default();
    let mut uk_body = Vec::new();
    put_bytes(&rk, &mut uk_body);
    let _ = tables.data.insert(
        (Table::Unique, uk.clone()),
        Value {
            kind: Kind::Ordinary,
            lsn: Lsn(2),
            older: None,
            contents: uk_body,
        },
    );
    let del_u = encode_others(
        &[],
        &[OtherLine::Open {
            tree: 3,
            owner: None,
            is_entry: false,
            key: uk.clone(),
            now: NowSpec {
                kind: 0,
                lsn: Lsn(7),
                note: None,
            },
            contents: Vec::new(),
            kept: Vec::new(),
        }],
        &[20],
        Lsn(7),
    )
    .unwrap();
    reader
        .repeat(Lsn(7), &build_tx(vec![20], &[del_u]), &mut tables)
        .unwrap();
    assert!(!tables.data.contains_key(&(Table::Unique, uk)));
}

#[test]
fn record_26_kinds_and_brought_depth() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full = row_part_key(20, 1024, &rk, 0).unwrap();
    let entry = row_entry_key(20, 1024, &rk, 128, 3, RowEntry::DocEdit(9)).unwrap();
    let po_key = past_order_key(Lsn(5), Table::Row, &full, Lsn(7)).unwrap();
    let past_inh_key = past_key(Table::Row, &full, Lsn(6)).unwrap();
    let kind_rec = encode_others(
        &[],
        &[
            OtherLine::Open {
                tree: 2,
                owner: None,
                is_entry: true,
                key: entry.clone(),
                now: now_plain(7),
                contents: b"opaque".to_vec(),
                kept: Vec::new(),
            },
            OtherLine::Open {
                tree: 8,
                owner: None,
                is_entry: false,
                key: past_inh_key.clone(),
                now: NowSpec {
                    kind: 3,
                    lsn: Lsn(6),
                    note: None,
                },
                contents: Vec::new(),
                kept: Vec::new(),
            },
            OtherLine::Open {
                tree: 9,
                owner: None,
                is_entry: false,
                key: po_key.clone(),
                now: NowSpec {
                    kind: 4,
                    lsn: Lsn(7),
                    note: None,
                },
                contents: Vec::new(),
                kept: Vec::new(),
            },
        ],
        &[20],
        Lsn(7),
    )
    .unwrap();
    let mut ktables = MockTables::default();
    reader
        .repeat(Lsn(7), &build_tx(vec![20], &[kind_rec]), &mut ktables)
        .unwrap();
    assert_eq!(
        ktables.data.get(&(Table::Row, entry)).unwrap().kind,
        Kind::Ordinary
    );
    assert_eq!(
        ktables.data.get(&(Table::Past, past_inh_key)).unwrap().kind,
        Kind::Inherited
    );
    assert_eq!(
        ktables.data.get(&(Table::PastOrder, po_key)).unwrap().kind,
        Kind::Added
    );
}

#[test]
fn record_26_brought_depth_limit_and_multi_tx_rejection() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let row_body = part0(1, vec![plain_col(1, b"c-9")]);
    let mut inner = build_tx(
        vec![20],
        &[encode_insert(
            no_origin(),
            &place(20, 1024, rk, 0),
            now_plain(2),
            &row_body,
            &[],
            Lsn(2),
        )
        .unwrap()],
    );
    for depth in 1..=MAX_BROUGHT_DEPTH {
        let at_lsn = Lsn(2 + depth as u64);
        let outer_lsn = Lsn(3 + depth as u64);
        let bkey = [20_u64.to_be_bytes().as_slice(), &at_lsn.0.to_be_bytes()].concat();
        let rec = encode_others(
            &[],
            &[OtherLine::Open {
                tree: 11,
                owner: None,
                is_entry: false,
                key: bkey,
                now: now_plain(outer_lsn.0),
                contents: inner.clone(),
                kept: Vec::new(),
            }],
            &[20],
            outer_lsn,
        )
        .unwrap();
        inner = build_tx(vec![20], &[rec]);
        assert_eq!(
            reader.first(outer_lsn, &inner),
            Some((inner.len(), vec![20])),
            "brought depth {depth}"
        );
    }
    let bkey5 = [20_u64.to_be_bytes().as_slice(), &7_u64.to_be_bytes()].concat();
    assert_eq!(
        encode_others(
            &[],
            &[OtherLine::Open {
                tree: 11,
                owner: None,
                is_entry: false,
                key: bkey5,
                now: now_plain(8),
                contents: inner,
                kept: Vec::new()
            }],
            &[20],
            Lsn(8),
        ),
        Err(StoreError::BadRecords)
    );
    let two_inner = [raw_tx(&[20], &[]), raw_tx(&[20], &[])].concat();
    let bk_two = [20_u64.to_be_bytes().as_slice(), &4_u64.to_be_bytes()].concat();
    assert_eq!(
        encode_others(
            &[],
            &[OtherLine::Open {
                tree: 11,
                owner: None,
                is_entry: false,
                key: bk_two,
                now: now_plain(7),
                contents: two_inner,
                kept: Vec::new()
            }],
            &[20],
            Lsn(7),
        ),
        Err(StoreError::BadRecords)
    );
}

#[test]
fn record_26_link_plugin_and_open_past_gating() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");

    // Link and Plugin open lines, plus open-line independent Table::Past gating.
    let lk = link_key(20, 8, &rk, &rk).unwrap();
    let plk = plugin_key(20, 9, b"idx").unwrap();
    let open_kept = KeptEntry {
        at: Lsn(5),
        kind: 1,
        carried: Lsn(2),
        note: None,
        contents: b"old-plug".to_vec(),
    };
    let lp_rec = encode_others(
        &[],
        &[
            OtherLine::Open {
                tree: 5,
                owner: None,
                is_entry: false,
                key: lk.clone(),
                now: now_plain(7),
                contents: Vec::new(),
                kept: Vec::new(),
            },
            OtherLine::Open {
                tree: 6,
                owner: None,
                is_entry: false,
                key: plk.clone(),
                now: NowSpec {
                    kind: 1,
                    lsn: Lsn(7),
                    note: Some(Lsn(5)),
                },
                contents: b"new-plug".to_vec(),
                kept: vec![open_kept],
            },
        ],
        &[20],
        Lsn(7),
    )
    .unwrap();
    let lp_tx = build_tx(vec![20], &[lp_rec]);
    let mut lp_past_only = MockTables::default();
    let _ = lp_past_only.ignored.insert(Table::Link);
    let _ = lp_past_only.ignored.insert(Table::Plugin);
    reader.repeat(Lsn(7), &lp_tx, &mut lp_past_only).unwrap();
    assert!(
        lp_past_only
            .ops
            .borrow()
            .iter()
            .all(|(_, t)| *t == Table::Past)
    );
    let plk_past = past_key(Table::Plugin, &plk, Lsn(5)).unwrap();
    assert_eq!(
        lp_past_only.data.get(&(Table::Past, plk_past)),
        Some(&Value {
            kind: Kind::Ordinary,
            lsn: Lsn(2),
            older: None,
            contents: b"old-plug".to_vec(),
        })
    );
    let mut lp_no_past = MockTables::default();
    let _ = lp_no_past.ignored.insert(Table::Past);
    reader.repeat(Lsn(7), &lp_tx, &mut lp_no_past).unwrap();
    assert!(
        lp_no_past
            .ops
            .borrow()
            .iter()
            .all(|(_, t)| *t != Table::Past)
    );
    assert!(lp_no_past.data.contains_key(&(Table::Link, lk)));
    assert_eq!(
        lp_no_past.data.get(&(Table::Plugin, plk)).unwrap().contents,
        b"new-plug"
    );
}

#[test]
fn record_26_invalid_sets_and_owners() {
    let rk = text_rk("c-9");
    let ix = index_key(20, 5, &text_rk("x"), &rk).unwrap();
    let key_a = [1_u8; 16];
    let key_b = [2_u8; 16];
    let sealed_line = |set_index| OtherLine::Sealed {
        set_index,
        owner: None,
        tree: 4,
        sealed: vec![0; 40],
    };
    let open_ix = |owner| OtherLine::Open {
        tree: 4,
        owner,
        is_entry: false,
        key: ix.clone(),
        now: now_plain(7),
        contents: Vec::new(),
        kept: Vec::new(),
    };
    let invalid = [
        encode_others(&[vec![]], &[sealed_line(0)], &[20], Lsn(7)),
        encode_others(&[vec![key_b, key_a]], &[sealed_line(0)], &[20], Lsn(7)),
        encode_others(&[vec![key_a, key_a]], &[sealed_line(0)], &[20], Lsn(7)),
        encode_others(
            &[vec![key_a], vec![key_a]],
            &[sealed_line(0), sealed_line(1)],
            &[20],
            Lsn(7),
        ),
        encode_others(
            &[vec![key_a], vec![key_b]],
            &[sealed_line(0)],
            &[20],
            Lsn(7),
        ),
        encode_others(&[vec![key_a]], &[sealed_line(1)], &[20], Lsn(7)),
        encode_others(
            &[vec![key_a]],
            &[OtherLine::Sealed {
                set_index: 0,
                owner: None,
                tree: 4,
                sealed: vec![0; 27],
            }],
            &[20],
            Lsn(7),
        ),
        encode_others(&[], &[open_ix(None)], &[20, 21], Lsn(7)),
        encode_others(&[], &[open_ix(Some(20))], &[20], Lsn(7)),
        encode_others(&[], &[open_ix(Some(99))], &[20, 21], Lsn(7)),
        encode_others(&[], &[open_ix(None)], &[], Lsn(7)),
    ];
    for res in invalid {
        assert_eq!(res, Err(StoreError::BadRecords));
    }
}

#[test]
fn record_26_invalid_past_bounds() {
    let rk = text_rk("c-9");
    let full = row_part_key(20, 1024, &rk, 0).unwrap();
    let ix = index_key(20, 5, &text_rk("x"), &rk).unwrap();
    let row_body = part0(1, vec![plain_col(1, b"c-9")]);
    let line = |tree, key, now, contents| OtherLine::Open {
        tree,
        owner: None,
        is_entry: false,
        key,
        now,
        contents,
        kept: Vec::new(),
    };
    let invalid = [
        line(
            8,
            past_key(Table::Row, &full, Lsn(4)).unwrap(),
            now_plain(5),
            row_body.clone(),
        ),
        line(
            8,
            past_key(Table::Row, &full, Lsn(6)).unwrap(),
            NowSpec {
                kind: 1,
                lsn: Lsn(4),
                note: Some(Lsn(5)),
            },
            row_body,
        ),
        line(
            8,
            past_key(Table::Index, &ix, Lsn(6)).unwrap(),
            NowSpec {
                kind: 3,
                lsn: Lsn(6),
                note: None,
            },
            Vec::new(),
        ),
        line(
            8,
            past_key(Table::Row, &full, Lsn(6)).unwrap(),
            NowSpec {
                kind: 3,
                lsn: Lsn(5),
                note: None,
            },
            Vec::new(),
        ),
        line(
            9,
            past_order_key(Lsn(5), Table::Row, &full, Lsn(7)).unwrap(),
            now_plain(7),
            b"junk".to_vec(),
        ),
    ];
    for item in invalid {
        assert_eq!(
            encode_others(&[], &[item], &[20], Lsn(7)),
            Err(StoreError::BadRecords)
        );
    }
}

#[test]
fn record_26_invalid_brought_bounds() {
    let bk = |at: u64| [20_u64.to_be_bytes().as_slice(), &at.to_be_bytes()].concat();
    for (at, tenants) in [(0_u64, &[20][..]), (7, &[20][..]), (4, &[21][..])] {
        let item = OtherLine::Open {
            tree: 11,
            owner: None,
            is_entry: false,
            key: bk(at),
            now: now_plain(7),
            contents: raw_tx(tenants, &[]),
            kept: Vec::new(),
        };
        assert_eq!(
            encode_others(&[], &[item], &[20], Lsn(7)),
            Err(StoreError::BadRecords)
        );
    }
}

#[test]
fn record_26_meta_replay_and_brought() {
    let reader = FormatReader::new();
    let m1 = encode_meta_last_lsn(Lsn(6), Lsn(7)).unwrap();
    let m2 = encode_meta_timelines(
        &[TimelineEntry {
            timeline: 1,
            first: Lsn(1),
            last: None,
            lane: 1,
        }],
        Lsn(7),
    )
    .unwrap();
    let m3 = encode_meta_tenant_keys(&TenantKeys {
        sealing_key_id: [1; 16],
        fingerprint_key_id: [2; 16],
        access_log_key_id: [3; 16],
        question_keys: vec![MonthlyKey {
            month: 684,
            key_id: [4; 16],
        }],
    })
    .unwrap();
    let m4 = encode_meta_erasing(&[ErasureEntry {
        key_id: [5; 16],
        phase: ErasurePhase::Scrubbing,
    }])
    .unwrap();
    let meta_lines: Vec<OtherLine> = [
        (MetaKey::LastLsn, m1),
        (MetaKey::Timelines, m2),
        (MetaKey::TenantKeys, m3),
        (MetaKey::UnfinishedErasures, m4),
    ]
    .into_iter()
    .map(|(mk, body)| OtherLine::Open {
        tree: 1,
        owner: None,
        is_entry: false,
        key: meta_key(20, mk).unwrap(),
        now: now_plain(7),
        contents: body,
        kept: Vec::new(),
    })
    .collect();
    let meta_rec = encode_others(&[], &meta_lines, &[20], Lsn(7)).unwrap();
    let mut mtables = MockTables::default();
    reader
        .repeat(Lsn(7), &build_tx(vec![20], &[meta_rec]), &mut mtables)
        .unwrap();
    assert_eq!(mtables.data.len(), 4);

    let brought_key = [20_u64.to_be_bytes().as_slice(), &4_u64.to_be_bytes()].concat();
    let brought_body = raw_tx(&[20], &[]);
    let brought_rec = encode_others(
        &[],
        &[OtherLine::Open {
            tree: 11,
            owner: None,
            is_entry: false,
            key: brought_key.clone(),
            now: now_plain(7),
            contents: brought_body.clone(),
            kept: Vec::new(),
        }],
        &[20],
        Lsn(7),
    )
    .unwrap();
    let mut btables = MockTables::default();
    reader
        .repeat(Lsn(7), &build_tx(vec![20], &[brought_rec]), &mut btables)
        .unwrap();
    assert_eq!(
        btables.data.get(&(Table::Brought, brought_key)),
        Some(&Value {
            kind: Kind::Ordinary,
            lsn: Lsn(7),
            older: None,
            contents: brought_body
        })
    );
}

#[test]
fn record_26_meta_rejects_bad_payloads() {
    let mut bad_lsn = Vec::new();
    put_var_u64(8, &mut bad_lsn);
    let mut bad_tl = vec![1];
    bad_tl.extend_from_slice(&1_u64.to_le_bytes());
    put_var_u64(1, &mut bad_tl);
    put_var_u64(5, &mut bad_tl);
    bad_tl.extend_from_slice(&1_u32.to_le_bytes());
    let mut bad_er = vec![1];
    bad_er.extend_from_slice(&[1; 16]);
    bad_er.push(3);
    for (mk, body) in [
        (MetaKey::LastLsn, bad_lsn),
        (MetaKey::Timelines, bad_tl),
        (MetaKey::TenantKeys, vec![0; 47]),
        (MetaKey::UnfinishedErasures, bad_er),
    ] {
        assert_eq!(
            encode_others(
                &[],
                &[OtherLine::Open {
                    tree: 1,
                    owner: None,
                    is_entry: false,
                    key: meta_key(20, mk).unwrap(),
                    now: now_plain(7),
                    contents: body,
                    kept: Vec::new()
                }],
                &[20],
                Lsn(7)
            ),
            Err(StoreError::BadRecords)
        );
    }
}

// ---------------------------------------------------------------------------
// 4. All canonical encoders, delta/combine replay, Seen, Origin, and Memory
// ---------------------------------------------------------------------------

#[test]
fn canonical_commit_and_origin_validation() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"todo")]);

    // encode_commit invalid inputs.
    let mut bad = commit_header(vec![], 0);
    assert_eq!(encode_commit(&bad), Err(StoreError::BadRecords));
    bad = commit_header(vec![21, 20], 0);
    assert_eq!(encode_commit(&bad), Err(StoreError::BadRecords));
    bad = commit_header(vec![20, 20], 0);
    assert_eq!(encode_commit(&bad), Err(StoreError::BadRecords));
    bad = commit_header(vec![u64::MAX], 0);
    assert_eq!(encode_commit(&bad), Err(StoreError::BadRecords));
    bad = commit_header(vec![20], 0);
    bad.who.clear();
    assert_eq!(encode_commit(&bad), Err(StoreError::BadRecords));
    bad.who = vec![Vec::new()];
    assert_eq!(encode_commit(&bad), Err(StoreError::BadRecords));
    bad.who = vec![vec![1; 1_025]];
    assert_eq!(encode_commit(&bad), Err(StoreError::BadRecords));

    // Origin variants (none, layer, all 5 OriginKinds, both).
    let origins = [
        Origin {
            layer: None,
            added_by: None,
        },
        Origin {
            layer: Some(21),
            added_by: None,
        },
        Origin {
            layer: None,
            added_by: Some((OriginKind::Hook, 1)),
        },
        Origin {
            layer: None,
            added_by: Some((OriginKind::Worker, 2)),
        },
        Origin {
            layer: None,
            added_by: Some((OriginKind::Action, 3)),
        },
        Origin {
            layer: None,
            added_by: Some((OriginKind::Trigger, 4)),
        },
        Origin {
            layer: None,
            added_by: Some((OriginKind::Core, 5)),
        },
        Origin {
            layer: Some(21),
            added_by: Some((OriginKind::Hook, 9)),
        },
    ];
    for origin in origins {
        let ins = encode_insert(
            origin,
            &place(20, 1024, rk.clone(), 0),
            now_plain(7),
            &full0,
            &[],
            Lsn(7),
        )
        .unwrap();
        let tx = build_tx(vec![20], &[ins]);
        assert_eq!(reader.first(Lsn(7), &tx), Some((tx.len(), vec![20])));
    }

    // Invalid origin flag 4 and origin kind 0/6 rejected by FormatReader.
    for bad_origin in [vec![4_u8], vec![2, 0, 1], vec![2, 6, 1]] {
        let mut p = raw_place(&bad_origin, 20, 1024, &rk, 0);
        p.extend_from_slice(&raw_now(1, None, None));
        put_bytes(&full0, &mut p);
        p.push(0);
        assert_eq!(
            reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(2, &p)])),
            None
        );
    }
}

#[test]
fn canonical_insert_parts_and_sealed_check() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"todo")]);
    let sealed0 = part0(1, vec![sealed_key_col(1, 0x11)]);

    // encode_insert part 1 and part 128 opaque, plus invalid version 0 / sealed_both.
    let ins_p1 = encode_insert(
        no_origin(),
        &place(20, 1024, rk.clone(), 1),
        now_plain(7),
        &partn(1, vec![plain_col(2, b"x")]),
        &[],
        Lsn(7),
    )
    .unwrap();
    let ins_p128 = encode_insert(
        no_origin(),
        &place(20, 1024, rk.clone(), 128),
        now_plain(7),
        b"anything",
        &[],
        Lsn(7),
    )
    .unwrap();
    assert!(
        reader
            .first(Lsn(7), &build_tx(vec![20], &[ins_p1]))
            .is_some()
    );
    assert!(
        reader
            .first(Lsn(7), &build_tx(vec![20], &[ins_p128]))
            .is_some()
    );
    assert_eq!(
        encode_insert(
            no_origin(),
            &place(20, 1024, rk.clone(), 0),
            NowSpec {
                kind: 1,
                lsn: Lsn(7),
                note: Some(Lsn(5)),
            },
            &sealed0,
            &[KeptEntry {
                at: Lsn(5),
                kind: 1,
                carried: Lsn(4),
                note: None,
                contents: full0,
            }],
            Lsn(7),
        ),
        Err(StoreError::BadRecords)
    );
}

#[test]
fn canonical_insert_part_127_and_kept_at_above_tx_lsn() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");

    // Part 127 is the highest non-opaque row part and must decode as a row part.
    assert_eq!(
        encode_insert(
            no_origin(),
            &place(20, 1024, rk.clone(), 127),
            now_plain(7),
            &[0xFF, 0xFF],
            &[],
            Lsn(7),
        ),
        Err(StoreError::BadRecords)
    );
    let mut bad_p127 = raw_place(&[0], 20, 1024, &rk, 127);
    bad_p127.extend_from_slice(&raw_now(1, None, None));
    put_bytes(&[0xFF, 0xFF], &mut bad_p127);
    bad_p127.push(0);
    let bad_tx_p127 = raw_tx(&[20], &[raw_record(2, &bad_p127)]);
    assert_eq!(reader.first(Lsn(7), &bad_tx_p127), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &bad_tx_p127, &mut MockTables::default()),
        "insert part 127 invalid row part",
    );

    let valid_p127 = partn(127, vec![plain_col(2, b"x")]);
    let ins_p127 = encode_insert(
        no_origin(),
        &place(20, 1024, rk.clone(), 127),
        now_plain(7),
        &valid_p127,
        &[],
        Lsn(7),
    )
    .unwrap();
    let tx_p127 = build_tx(vec![20], &[ins_p127]);
    assert_eq!(
        reader.first(Lsn(7), &tx_p127),
        Some((tx_p127.len(), vec![20]))
    );
    reader
        .repeat(Lsn(7), &tx_p127, &mut MockTables::default())
        .unwrap();

    // Kept entry with kind < 64, at > tx_lsn, carried <= tx_lsn, and now.note == Some(tx_lsn)
    // must be rejected by put_kept so take_kept cannot silently treat at as tx_lsn.
    let valid_part = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"todo")]);
    assert_eq!(
        encode_insert(
            no_origin(),
            &place(20, 1024, rk, 0),
            NowSpec {
                kind: 1,
                lsn: Lsn(7),
                note: Some(Lsn(7)),
            },
            &valid_part,
            &[KeptEntry {
                at: Lsn(8),
                kind: 1,
                carried: Lsn(7),
                note: None,
                contents: valid_part.clone(),
            }],
            Lsn(7),
        ),
        Err(StoreError::BadRecords)
    );
}

#[test]
fn canonical_update_round_trip_and_delta() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"todo")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"done")]);

    let upd_whole = encode_update(
        false,
        no_origin(),
        &place(20, 1024, rk.clone(), 0),
        NowSpec {
            kind: 1,
            lsn: Lsn(7),
            note: Some(Lsn(7)),
        },
        false,
        &full0,
        &full0_v2,
        &[KeptEntry {
            at: Lsn(7),
            kind: 1,
            carried: Lsn(5),
            note: None,
            contents: full0.clone(),
        }],
        Lsn(7),
    )
    .unwrap();
    let upd_computed = encode_update(
        true,
        no_origin(),
        &place(20, 1024, rk.clone(), 0),
        now_plain(7),
        true,
        &part0(1, vec![plain_col(2, b"todo")]),
        &part0(2, vec![plain_col(2, b"done")]),
        &[],
        Lsn(7),
    )
    .unwrap();
    assert_eq!(upd_computed[0], 23);
    assert!(
        reader
            .first(Lsn(7), &build_tx(vec![20], &[upd_whole]))
            .is_some()
    );
    let mut u_tables = MockTables::default();
    let _ = u_tables.data.insert(
        (Table::Row, row_k.clone()),
        Value {
            kind: Kind::Ordinary,
            lsn: Lsn(5),
            older: None,
            contents: full0,
        },
    );
    reader
        .repeat(
            Lsn(7),
            &build_tx(vec![20], std::slice::from_ref(&upd_computed)),
            &mut u_tables,
        )
        .unwrap();
    assert_eq!(
        u_tables
            .data
            .get(&(Table::Row, row_k.clone()))
            .unwrap()
            .contents,
        full0_v2
    );

    let mut abs_tables = MockTables::default();
    let _ = abs_tables.data.insert(
        (Table::Row, row_k),
        Value {
            kind: Kind::Absent,
            lsn: Lsn(5),
            older: None,
            contents: Vec::new(),
        },
    );
    assert_damaged(
        &reader.repeat(
            Lsn(7),
            &build_tx(vec![20], &[upd_computed]),
            &mut abs_tables,
        ),
        "delta update on Absent row",
    );
}

#[test]
fn canonical_update_errors() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"todo")]);
    let sealed0 = part0(1, vec![sealed_key_col(1, 0x11)]);
    let sealed0_v2 = part0(2, vec![sealed_key_col(1, 0x22)]);

    let upd_128 = encode_update(
        false,
        no_origin(),
        &place(20, 1024, rk.clone(), 128),
        now_plain(7),
        true,
        b"old",
        b"new",
        &[],
        Lsn(7),
    )
    .unwrap();
    let rk128 = [
        20_u64.to_be_bytes().as_slice(),
        &1024_u32.to_be_bytes(),
        &rk,
        &[128],
    ]
    .concat();
    let mut t128 = MockTables::default();
    let _ = t128.data.insert(
        (Table::Row, rk128),
        Value {
            kind: Kind::Ordinary,
            lsn: Lsn(5),
            older: None,
            contents: b"old".to_vec(),
        },
    );
    assert_damaged(
        &reader.repeat(Lsn(7), &build_tx(vec![20], &[upd_128]), &mut t128),
        "part 128 delta update",
    );

    let pl = place(20, 1024, rk, 0);
    assert!(
        encode_update(
            false,
            no_origin(),
            &pl,
            now_plain(7),
            false,
            &sealed0,
            &sealed0_v2,
            &[],
            Lsn(7)
        )
        .is_ok()
    );
    for (now, is_delta, old_b, new_b, kept) in [
        (now_plain(7), false, &full0[..], &sealed0_v2[..], &[][..]),
        (
            now_plain(7),
            true,
            &part0(1, vec![plain_col(2, b"a")]),
            &part0(2, vec![plain_col(3, b"b")]),
            &[],
        ),
        (
            NowSpec {
                kind: 1,
                lsn: Lsn(7),
                note: Some(Lsn(7)),
            },
            true,
            &part0(1, vec![plain_col(2, b"a")]),
            &part0(2, vec![plain_col(2, b"b")]),
            &[KeptEntry {
                at: Lsn(7),
                kind: 3,
                carried: Lsn(7),
                note: None,
                contents: Vec::new(),
            }],
        ),
    ] {
        assert_eq!(
            encode_update(
                false,
                no_origin(),
                &pl,
                now,
                is_delta,
                old_b,
                new_b,
                kept,
                Lsn(7)
            ),
            Err(StoreError::BadRecords)
        );
    }
}

#[test]
fn canonical_delete_round_trip_and_errors() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"todo")]);
    let del0 = encode_delete(
        no_origin(),
        &place(20, 1024, rk.clone(), 0),
        NowSpec {
            kind: 0,
            lsn: Lsn(7),
            note: None,
        },
        &[],
        &full0,
        Lsn(7),
    )
    .unwrap();
    let del2 = encode_delete(
        no_origin(),
        &place(20, 1024, rk.clone(), 0),
        NowSpec {
            kind: 2,
            lsn: Lsn(7),
            note: Some(Lsn(7)),
        },
        &[KeptEntry {
            at: Lsn(7),
            kind: 1,
            carried: Lsn(5),
            note: None,
            contents: full0.clone(),
        }],
        &[],
        Lsn(7),
    )
    .unwrap();
    assert_eq!(
        encode_delete(
            no_origin(),
            &place(20, 1024, rk, 0),
            NowSpec {
                kind: 0,
                lsn: Lsn(7),
                note: None
            },
            &[KeptEntry {
                at: Lsn(7),
                kind: 1,
                carried: Lsn(5),
                note: None,
                contents: full0.clone()
            }],
            &full0,
            Lsn(7),
        ),
        Err(StoreError::BadRecords)
    );
    let mut d_tables = MockTables::default();
    let _ = d_tables.data.insert(
        (Table::Row, row_k.clone()),
        Value {
            kind: Kind::Ordinary,
            lsn: Lsn(5),
            older: None,
            contents: full0,
        },
    );
    reader
        .repeat(Lsn(7), &build_tx(vec![20], &[del0]), &mut d_tables)
        .unwrap();
    assert!(!d_tables.data.contains_key(&(Table::Row, row_k.clone())));
    reader
        .repeat(Lsn(7), &build_tx(vec![20], &[del2]), &mut d_tables)
        .unwrap();
    let abs_val = d_tables.data.get(&(Table::Row, row_k)).unwrap();
    assert_eq!(abs_val.kind, Kind::Absent);
    assert_eq!(abs_val.contents, Vec::<u8>::new());
}

#[test]
fn canonical_combine_round_trip() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"done")]);
    let mut abs_tables = MockTables::default();
    let _ = abs_tables.data.insert(
        (Table::Row, row_k),
        Value {
            kind: Kind::Absent,
            lsn: Lsn(5),
            older: None,
            contents: Vec::new(),
        },
    );
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let r = partn(1, vec![plain_col(3, &zz(2))]);
    let pl = place(20, 1024, rk, 0);
    for op in 1..=4_u8 {
        let c = encode_combine(
            no_origin(),
            &pl,
            now_plain(7),
            op,
            &g,
            &r,
            Some(&full0_v2),
            &[],
            Lsn(7),
        )
        .unwrap();
        assert!(reader.first(Lsn(7), &build_tx(vec![20], &[c])).is_some());
    }
    let cg_list = partn(1, vec![sealed_list_col(3, 1)]);
    let cr_list = partn(1, vec![sealed_list_col(3, 2)]);
    let c_sealed = encode_combine(
        no_origin(),
        &pl,
        now_plain(7),
        4,
        &cg_list,
        &cr_list,
        None,
        &[],
        Lsn(7),
    )
    .unwrap();
    assert!(
        reader
            .first(Lsn(7), &build_tx(vec![20], &[c_sealed]))
            .is_some()
    );
    let c_delta =
        encode_combine(no_origin(), &pl, now_plain(7), 1, &g, &r, None, &[], Lsn(7)).unwrap();
    assert_damaged(
        &reader.repeat(
            Lsn(7),
            &build_tx(vec![20], std::slice::from_ref(&c_delta)),
            &mut MockTables::default(),
        ),
        "delta combine on empty row",
    );
    assert_damaged(
        &reader.repeat(Lsn(7), &build_tx(vec![20], &[c_delta]), &mut abs_tables),
        "delta combine on Absent row",
    );
}

#[test]
fn canonical_combine_errors() {
    let rk = text_rk("c-9");
    let pl = place(20, 1024, rk, 0);
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let r = partn(1, vec![plain_col(3, &zz(2))]);
    let empty = partn(1, vec![empty_col(3)]);
    let two = partn(1, vec![plain_col(1, b"a"), plain_col(2, b"b")]);
    let erased = partn(
        1,
        vec![RawColumn {
            id: 3,
            flag: ColumnFlag::Erased,
            bytes: Vec::new(),
        }],
    );
    let bad_id = partn(1, vec![plain_col(2, &zz(1))]);
    let p0_g = part0(1, vec![plain_col(3, &zz(1))]);
    let p0_r = part0(1, vec![plain_col(3, &zz(2))]);
    let kept = [KeptEntry {
        at: Lsn(7),
        kind: 2,
        carried: Lsn(5),
        note: None,
        contents: Vec::new(),
    }];
    let note7 = NowSpec {
        kind: 1,
        lsn: Lsn(7),
        note: Some(Lsn(7)),
    };
    for (now, op, given, res, k) in [
        (now_plain(7), 0_u8, &g[..], &r[..], &[][..]),
        (now_plain(7), 5, &g, &r, &[]),
        (now_plain(7), 1, &empty, &empty, &[]),
        (now_plain(7), 1, &two, &two, &[]),
        (now_plain(7), 1, &bad_id, &r, &[]),
        (now_plain(7), 1, &erased, &erased, &[]),
        (note7, 1, &g, &r, &kept),
        (now_plain(7), 1, &p0_g, &p0_r, &[]),
    ] {
        assert_eq!(
            encode_combine(no_origin(), &pl, now, op, given, res, None, k, Lsn(7)),
            Err(StoreError::BadRecords)
        );
    }
}

#[test]
fn seen_rules_enforce_kept_and_note_ordering() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"todo")]);
    let kept_tx = KeptEntry {
        at: Lsn(7),
        kind: 1,
        carried: Lsn(5),
        note: None,
        contents: full0,
    };
    let c_keep = encode_combine(
        no_origin(),
        &place(20, 1024, rk.clone(), 0),
        NowSpec {
            kind: 1,
            lsn: Lsn(7),
            note: Some(Lsn(7)),
        },
        1,
        &partn(1, vec![plain_col(3, &zz(1))]),
        &partn(1, vec![plain_col(3, &zz(2))]),
        None,
        std::slice::from_ref(&kept_tx),
        Lsn(7),
    )
    .unwrap();
    let c_note_only = encode_combine(
        no_origin(),
        &place(20, 1024, rk, 0),
        NowSpec {
            kind: 1,
            lsn: Lsn(7),
            note: Some(Lsn(7)),
        },
        1,
        &partn(1, vec![plain_col(3, &zz(1))]),
        &partn(1, vec![plain_col(3, &zz(3))]),
        None,
        &[],
        Lsn(7),
    )
    .unwrap();
    assert!(
        reader
            .first(
                Lsn(7),
                &build_tx(vec![20], &[c_keep.clone(), c_note_only.clone()])
            )
            .is_some()
    );
    assert_eq!(
        reader.first(Lsn(7), &build_tx(vec![20], &[c_keep.clone(), c_keep])),
        None
    );
    assert_eq!(
        reader.first(Lsn(7), &build_tx(vec![20], &[c_note_only])),
        None
    );
}

#[test]
fn canonical_control_records_round_trip() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let tl = [TimelineEntry {
        timeline: 1,
        first: Lsn(1),
        last: None,
        lane: 1,
    }];
    let control = vec![
        encode_lane_opened(2, 1, Lsn(6), Lsn(7)).unwrap(),
        encode_lane_opened(2, 0, Lsn(0), Lsn(7)).unwrap(),
        encode_branch_started(23, 20, Lsn(6), 1, Lsn(1), Lsn(7)).unwrap(),
        encode_layer_event(11, 23, None).unwrap(),
        encode_layer_event(12, 23, None).unwrap(),
        encode_layer_event(13, 24, Some(1)).unwrap(),
        encode_layer_event(13, 24, Some(4)).unwrap(),
        encode_layer_event(14, 24, None).unwrap(),
        encode_layer_event(15, 24, Some(0)).unwrap(),
        encode_layer_event(15, 24, Some(1)).unwrap(),
        encode_layer_event(16, 25, None).unwrap(),
        encode_tenant_arrived(20, [1; 16], 3, &tl, 9, Lsn(7)).unwrap(),
        encode_tenant_left(20, 4).unwrap(),
        encode_schema_event(2, None).unwrap(),
        encode_schema_event(2, Some((1, 3))).unwrap(),
        encode_erasure(&[[1; 16], [2; 16]], &[place(20, 1024, rk, 0)]).unwrap(),
        encode_erasure(&[[1; 16]], &[]).unwrap(),
        encode_undo(1, Lsn(5), Lsn(7)).unwrap(),
        encode_clock(1, -500).unwrap(),
        encode_clock(2, 500).unwrap(),
        encode_restore_mark(20, [9; 8]).unwrap(),
    ];
    let control_tx = build_tx(vec![20], &control);
    assert_eq!(
        reader.first(Lsn(7), &control_tx),
        Some((control_tx.len(), vec![20]))
    );
    reader
        .repeat(Lsn(7), &control_tx, &mut MockTables::default())
        .unwrap();
}

#[test]
fn canonical_control_records_errors() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let tl = [TimelineEntry {
        timeline: 1,
        first: Lsn(1),
        last: None,
        lane: 1,
    }];
    let bad_tl1 = [TimelineEntry {
        timeline: 1,
        first: Lsn(1),
        last: Some(Lsn(5)),
        lane: 1,
    }];
    let bad_tl2 = [
        TimelineEntry {
            timeline: 1,
            first: Lsn(1),
            last: Some(Lsn(4)),
            lane: 1,
        },
        TimelineEntry {
            timeline: 2,
            first: Lsn(3),
            last: None,
            lane: 1,
        },
    ];
    let invalid = [
        encode_lane_opened(2, 1, Lsn(7), Lsn(7)),
        encode_branch_started(20, 20, Lsn(5), 1, Lsn(1), Lsn(7)),
        encode_branch_started(23, 20, Lsn(0), 1, Lsn(1), Lsn(7)),
        encode_branch_started(23, 20, Lsn(7), 1, Lsn(1), Lsn(7)),
        encode_layer_event(10, 23, None),
        encode_layer_event(17, 23, None),
        encode_layer_event(11, 23, Some(1)),
        encode_layer_event(13, 23, None),
        encode_layer_event(13, 23, Some(5)),
        encode_layer_event(15, 23, Some(2)),
        encode_layer_event(14, u64::MAX, None),
        encode_tenant_arrived(20, [1; 16], 3, &[], 0, Lsn(7)),
        encode_tenant_arrived(u64::MAX, [1; 16], 3, &tl, 0, Lsn(7)),
        encode_tenant_arrived(20, [1; 16], 3, &bad_tl1, 0, Lsn(7)),
        encode_tenant_arrived(20, [1; 16], 3, &bad_tl2, 0, Lsn(7)),
        encode_tenant_left(u64::MAX, 4),
        encode_erasure(&[], &[]),
        encode_erasure(&[[2; 16], [1; 16]], &[]),
        encode_erasure(&[[1; 16], [1; 16]], &[]),
        encode_erasure(&[[1; 16]], &[place(u64::MAX, 1024, rk, 0)]),
        encode_erasure(&[[1; 16]], &[place(20, 1024, Vec::new(), 0)]),
        encode_undo(1, Lsn(0), Lsn(7)),
        encode_undo(1, Lsn(7), Lsn(7)),
        encode_clock(0, 1),
        encode_clock(3, 1),
        encode_restore_mark(u64::MAX, [1; 8]),
    ];
    for res in invalid {
        assert_eq!(res, Err(StoreError::BadRecords));
    }
    let mark21 = encode_restore_mark(21, [1; 8]).unwrap();
    assert_eq!(reader.first(Lsn(7), &build_tx(vec![20], &[mark21])), None);
}

#[test]
fn replay_independent_past_gating() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let old_part = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let new_part = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let upd = encode_update(
        false,
        no_origin(),
        &place(20, 1024, rk, 0),
        NowSpec {
            kind: 1,
            lsn: Lsn(7),
            note: Some(Lsn(6)),
        },
        false,
        &old_part,
        &new_part,
        &[KeptEntry {
            at: Lsn(6),
            kind: 1,
            carried: Lsn(3),
            note: None,
            contents: old_part.clone(),
        }],
        Lsn(7),
    )
    .unwrap();
    let tx = build_tx(vec![20], &[upd]);

    let mut past_only = MockTables::default();
    let _ = past_only.ignored.insert(Table::Row);
    reader.repeat(Lsn(7), &tx, &mut past_only).unwrap();
    assert!(
        past_only
            .ops
            .borrow()
            .iter()
            .all(|(_, t)| *t == Table::Past)
    );
    let pk = past_key(Table::Row, &row_k, Lsn(6)).unwrap();
    assert_eq!(
        past_only.data.get(&(Table::Past, pk)),
        Some(&Value {
            kind: Kind::Ordinary,
            lsn: Lsn(3),
            older: None,
            contents: old_part
        })
    );

    let mut row_only = MockTables::default();
    let _ = row_only.ignored.insert(Table::Past);
    reader.repeat(Lsn(7), &tx, &mut row_only).unwrap();
    assert!(row_only.ops.borrow().iter().all(|(_, t)| *t == Table::Row));
    assert_eq!(
        row_only.data.get(&(Table::Row, row_k)).unwrap().contents,
        new_part
    );
}

#[test]
fn replay_store_error_propagation() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let old_part = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let new_part = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let pl = place(20, 1024, rk, 0);
    let upd = encode_update(
        false,
        no_origin(),
        &pl,
        NowSpec {
            kind: 1,
            lsn: Lsn(7),
            note: Some(Lsn(6)),
        },
        false,
        &old_part,
        &new_part,
        &[KeptEntry {
            at: Lsn(6),
            kind: 1,
            carried: Lsn(3),
            note: None,
            contents: old_part.clone(),
        }],
        Lsn(7),
    )
    .unwrap();
    let delta_upd = encode_update(
        false,
        no_origin(),
        &pl,
        now_plain(7),
        true,
        &part0(1, vec![plain_col(2, b"old")]),
        &part0(2, vec![plain_col(2, b"new")]),
        &[],
        Lsn(7),
    )
    .unwrap();
    let del = encode_delete(
        no_origin(),
        &pl,
        NowSpec {
            kind: 0,
            lsn: Lsn(7),
            note: None,
        },
        &[],
        &new_part,
        Lsn(7),
    )
    .unwrap();
    let drop_rec = encode_range_drop(20, 4, &20_u64.to_be_bytes(), &21_u64.to_be_bytes()).unwrap();
    let mut fail_get = MockTables {
        fail_get: Some(StoreError::Io("get fail".to_owned())),
        ..Default::default()
    };
    assert_eq!(
        reader.repeat(Lsn(7), &build_tx(vec![20], &[delta_upd]), &mut fail_get),
        Err(StoreError::Io("get fail".to_owned()))
    );
    let mut fail_put = MockTables {
        fail_put: Some(StoreError::Io("put fail".to_owned())),
        ..Default::default()
    };
    assert_eq!(
        reader.repeat(Lsn(7), &build_tx(vec![20], &[upd]), &mut fail_put),
        Err(StoreError::Io("put fail".to_owned()))
    );
    let mut fail_del = MockTables {
        fail_delete: Some(StoreError::Io("del fail".to_owned())),
        ..Default::default()
    };
    assert_eq!(
        reader.repeat(Lsn(7), &build_tx(vec![20], &[del]), &mut fail_del),
        Err(StoreError::Io("del fail".to_owned()))
    );
    let mut fail_drop = MockTables {
        fail_drop_range: Some(StoreError::Io("drop fail".to_owned())),
        ..Default::default()
    };
    assert_eq!(
        reader.repeat(Lsn(7), &build_tx(vec![20], &[drop_rec]), &mut fail_drop),
        Err(StoreError::Io("drop fail".to_owned()))
    );
}

#[test]
fn replay_matches_memory_store() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let new_part = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);

    // Match Memory store state after replaying an insert + index + unique.
    let ik = index_key(20, 5, &text_rk("new"), &rk).unwrap();
    let uk = unique_key(20, 6, &text_rk("new")).unwrap();
    let mut uk_val = Vec::new();
    put_bytes(&rk, &mut uk_val);
    let ins_rec = encode_insert(
        no_origin(),
        &place(20, 1024, rk, 0),
        now_plain(1),
        &new_part,
        &[],
        Lsn(1),
    )
    .unwrap();
    let oth_rec = encode_others(
        &[],
        &[
            OtherLine::Open {
                tree: 4,
                owner: None,
                is_entry: false,
                key: ik.clone(),
                now: now_plain(1),
                contents: Vec::new(),
                kept: Vec::new(),
            },
            OtherLine::Open {
                tree: 3,
                owner: None,
                is_entry: false,
                key: uk.clone(),
                now: now_plain(1),
                contents: uk_val.clone(),
                kept: Vec::new(),
            },
        ],
        &[20],
        Lsn(1),
    )
    .unwrap();
    let mem_tx_bytes = build_tx(vec![20], &[ins_rec, oth_rec]);

    let mut replayed = MockTables::default();
    reader.repeat(Lsn(1), &mem_tx_bytes, &mut replayed).unwrap();

    let mem = Memory::new();
    mem.write(
        &[Transaction {
            lsn: Lsn(1),
            tenants: vec![20],
            records: mem_tx_bytes,
            changes: vec![
                Change::Put {
                    table: Table::Row,
                    key: row_k.clone(),
                    expect: Expect::Absent,
                    value: Value {
                        kind: Kind::Ordinary,
                        lsn: Lsn(1),
                        older: None,
                        contents: new_part,
                    },
                },
                Change::Put {
                    table: Table::Index,
                    key: ik.clone(),
                    expect: Expect::Absent,
                    value: Value {
                        kind: Kind::Ordinary,
                        lsn: Lsn(1),
                        older: None,
                        contents: Vec::new(),
                    },
                },
                Change::Put {
                    table: Table::Unique,
                    key: uk.clone(),
                    expect: Expect::Absent,
                    value: Value {
                        kind: Kind::Ordinary,
                        lsn: Lsn(1),
                        older: None,
                        contents: uk_val,
                    },
                },
            ],
        }],
        Save::Disk,
    )
    .unwrap();
    let view = mem.view().unwrap();
    for (tbl, k) in [(Table::Row, row_k), (Table::Index, ik), (Table::Unique, uk)] {
        assert_eq!(
            replayed.data.get(&(tbl, k.clone())).cloned(),
            view.get(tbl, &k).unwrap()
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Coverage tests for remaining records.rs branches
// ---------------------------------------------------------------------------

fn record_payload(rec: &[u8]) -> (u8, &[u8]) {
    let kind = rec[0];
    let mut s = &rec[1..];
    let mut len = 0_usize;
    let mut shift = 0_u32;
    loop {
        let b = s[0];
        s = &s[1..];
        len |= usize::from(b & 0x7F) << shift;
        if b & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    assert_eq!(s.len(), len, "framed kind {kind}");
    (kind, s)
}

#[test]
fn records_cov_kind_origin_and_now_errors() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let pl = place(20, 1024, rk.clone(), 0);
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let r = partn(1, vec![plain_col(3, &zz(2))]);
    for bad_kind in [5_u8, 63] {
        let mut p2 = raw_place(&[0], 20, 1024, &rk, 0);
        p2.extend_from_slice(&raw_now(bad_kind, None, None));
        put_bytes(&full0, &mut p2);
        p2.push(0);
        let tx2 = raw_tx(&[20], &[raw_record(2, &p2)]);
        assert_eq!(reader.first(Lsn(7), &tx2), None);
        assert_damaged(
            &reader.repeat(Lsn(7), &tx2, &mut MockTables::default()),
            "kind r2",
        );
        let mut p26 = vec![0, 1, 0, 2];
        put_bytes(&row_k, &mut p26);
        p26.extend_from_slice(&raw_now(bad_kind, None, None));
        p26.push(0);
        let tx26 = raw_tx(&[20], &[raw_record(26, &p26)]);
        assert_eq!(reader.first(Lsn(7), &tx26), None);
        assert_damaged(
            &reader.repeat(Lsn(7), &tx26, &mut MockTables::default()),
            "kind r26",
        );
    }
    let bad_orig = Origin {
        layer: Some(u64::MAX),
        added_by: None,
    };
    let bad_now_k = NowSpec {
        kind: 64,
        lsn: Lsn(7),
        note: None,
    };
    let bad_now_l = NowSpec {
        kind: 1,
        lsn: Lsn(8),
        note: None,
    };
    for (orig, now, tx_lsn) in [
        (bad_orig, now_plain(7), Lsn(7)),
        (no_origin(), now_plain(0), Lsn(0)),
        (no_origin(), bad_now_k, Lsn(7)),
        (no_origin(), bad_now_l, Lsn(7)),
    ] {
        assert_eq!(
            encode_insert(orig, &pl, now, &full0, &[], tx_lsn),
            Err(StoreError::BadRecords)
        );
        assert_eq!(
            encode_update(false, orig, &pl, now, false, &full0, &full0_v2, &[], tx_lsn),
            Err(StoreError::BadRecords)
        );
        assert_eq!(
            encode_combine(orig, &pl, now, 1, &g, &r, None, &[], tx_lsn),
            Err(StoreError::BadRecords)
        );
    }
    for (orig, kind, lsn, note, tx_lsn) in [
        (bad_orig, 0, Lsn(7), None, Lsn(7)),
        (no_origin(), 0, Lsn(5), None, Lsn(7)),
        (no_origin(), 0, Lsn(7), Some(Lsn(7)), Lsn(7)),
        (no_origin(), 0, Lsn(0), None, Lsn(0)),
    ] {
        let n = NowSpec { kind, lsn, note };
        assert_eq!(
            encode_delete(orig, &pl, n, &[], &full0, tx_lsn),
            Err(StoreError::BadRecords)
        );
    }
}

#[test]
fn records_cov_kept_encoding_and_field_errors() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let pl = place(20, 1024, rk.clone(), 0);
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let r = partn(1, vec![plain_col(3, &zz(2))]);
    let n6 = NowSpec {
        kind: 1,
        lsn: Lsn(7),
        note: Some(Lsn(6)),
    };
    let bad_entries = [
        (6_u64, 64_u8, 5_u64, Vec::new()),
        (8, 2, 5, Vec::new()),
        (6, 2, 5, vec![1]),
    ]
    .map(|(at, kind, carried, contents)| KeptEntry {
        at: Lsn(at),
        kind,
        carried: Lsn(carried),
        note: None,
        contents,
    });
    for entry in &bad_entries {
        let k = std::slice::from_ref(entry);
        assert_eq!(
            encode_insert(no_origin(), &pl, n6, &full0, k, Lsn(7)),
            Err(StoreError::BadRecords)
        );
        assert_eq!(
            encode_update(
                false,
                no_origin(),
                &pl,
                n6,
                false,
                &full0,
                &full0_v2,
                k,
                Lsn(7)
            ),
            Err(StoreError::BadRecords)
        );
        assert_eq!(
            encode_combine(no_origin(), &pl, n6, 1, &g, &r, None, k, Lsn(7)),
            Err(StoreError::BadRecords)
        );
    }
    let del_n = NowSpec {
        kind: 2,
        lsn: Lsn(7),
        note: Some(Lsn(6)),
    };
    assert_eq!(
        encode_delete(
            no_origin(),
            &pl,
            del_n,
            std::slice::from_ref(&bad_entries[2]),
            &[],
            Lsn(7)
        ),
        Err(StoreError::BadRecords)
    );
    let kept_note = KeptEntry {
        at: Lsn(6),
        kind: 1,
        carried: Lsn(5),
        note: Some(Lsn(4)),
        contents: full0.clone(),
    };
    let ins_k = encode_insert(no_origin(), &pl, n6, &full0_v2, &[kept_note], Lsn(7)).unwrap();
    let ins_tx = build_tx(vec![20], &[ins_k]);
    assert_eq!(
        reader.first(Lsn(7), &ins_tx),
        Some((ins_tx.len(), vec![20]))
    );
    let mut tables = MockTables::default();
    reader.repeat(Lsn(7), &ins_tx, &mut tables).unwrap();
    let pk = past_key(Table::Row, &row_k, Lsn(6)).unwrap();
    assert_eq!(
        tables.data.get(&(Table::Past, pk)),
        Some(&Value {
            kind: Kind::Ordinary,
            lsn: Lsn(5),
            older: Some(Lsn(4)),
            contents: full0,
        })
    );
}

#[test]
fn records_cov_kept_field_bounds() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    for (at, carried, note) in [
        (6_u64, 0_u64, None),
        (6, 7, None),
        (6, 5, Some(0)),
        (6, 5, Some(6)),
    ] {
        let mut p = raw_place(&[0], 20, 1024, &rk, 0);
        p.extend_from_slice(&raw_now(1, None, Some(at)));
        put_bytes(&full0_v2, &mut p);
        p.push(1);
        p.push(2 | 64 | if note.is_some() { 128 } else { 0 });
        put_var_u64(at, &mut p);
        put_var_u64(carried, &mut p);
        if let Some(n) = note {
            put_var_u64(n, &mut p);
        }
        let tx = raw_tx(&[20], &[raw_record(2, &p)]);
        assert_eq!(reader.first(Lsn(7), &tx), None);
        assert_damaged(
            &reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
            "kept fields",
        );
    }
}

#[test]
fn records_cov_overflow_varint_and_encoder_errors() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let mut bad_tbl = vec![0_u8];
    put_var_u64(20, &mut bad_tbl);
    put_var_u64(u64::from(u32::MAX) + 1, &mut bad_tbl);
    put_bytes(&rk, &mut bad_tbl);
    bad_tbl.push(0);
    bad_tbl.extend_from_slice(&raw_now(1, None, None));
    put_bytes(&full0, &mut bad_tbl);
    bad_tbl.push(0);
    let tx_tbl = raw_tx(&[20], &[raw_record(2, &bad_tbl)]);
    assert_eq!(reader.first(Lsn(7), &tx_tbl), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &tx_tbl, &mut MockTables::default()),
        "table overflow",
    );

    let bad_zz = [0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02];
    let tx_suffix = once_key(20, OnceTarget::TxIdentity([0xCD; 18])).unwrap()[8..].to_vec();
    let mut p9 = Vec::new();
    put_bytes(&tx_suffix, &mut p9);
    put_bytes(&bad_zz, &mut p9);
    let mut p25 = vec![1_u8];
    p25.extend_from_slice(&bad_zz);
    for tx in [
        raw_record(1, &bad_zz),
        raw_tx(&[20], &[raw_record(9, &p9)]),
        raw_tx(&[20], &[raw_record(25, &p25)]),
    ] {
        assert_eq!(reader.first(Lsn(7), &tx), None);
        assert_damaged(
            &reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
            "bad zigzag",
        );
    }

    let ix = index_key(20, 5, &text_rk("x"), &rk).unwrap();
    let bad_kept = KeptEntry {
        at: Lsn(6),
        kind: 2,
        carried: Lsn(5),
        note: None,
        contents: vec![1],
    };
    let n6 = NowSpec {
        kind: 1,
        lsn: Lsn(7),
        note: Some(Lsn(6)),
    };
    let bad_k = NowSpec {
        kind: 64,
        lsn: Lsn(7),
        note: None,
    };
    assert_eq!(
        encode_others(&[], &[], &[20], Lsn(0)),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_others(&[], &[], &[u64::MAX], Lsn(7)),
        Err(StoreError::BadRecords)
    );
    for (tree, now, contents, kept) in [
        (99_u8, now_plain(7), &[][..], &[][..]),
        (4, bad_k, &[], &[]),
        (4, now_plain(7), b"x", &[]),
        (4, n6, &[], std::slice::from_ref(&bad_kept)),
    ] {
        let line = OtherLine::Open {
            tree,
            owner: None,
            is_entry: false,
            key: ix.clone(),
            now,
            contents: contents.to_vec(),
            kept: kept.to_vec(),
        };
        assert_eq!(
            encode_others(&[], &[line], &[20], Lsn(7)),
            Err(StoreError::BadRecords)
        );
    }
    let tl = [TimelineEntry {
        timeline: 1,
        first: Lsn(1),
        last: None,
        lane: 1,
    }];
    assert_eq!(
        encode_lane_opened(2, 1, Lsn(0), Lsn(0)),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_branch_started(23, 20, Lsn(1), 1, Lsn(1), Lsn(0)),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_tenant_arrived(20, [1; 16], 3, &tl, 0, Lsn(0)),
        Err(StoreError::BadRecords)
    );
    assert_eq!(encode_undo(1, Lsn(1), Lsn(0)), Err(StoreError::BadRecords));
}

#[test]
fn records_cov_row_modes_merge_and_past_put_errors() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let row_k = row_part_key(20, 1024, &rk, 0).unwrap();
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let r = partn(1, vec![plain_col(3, &zz(2))]);
    let pl = place(20, 1024, rk.clone(), 0);
    for kind in [3_u8, 23] {
        let mut p = raw_place(&[0], 20, 1024, &rk, 0);
        p.extend_from_slice(&raw_now(1, None, None));
        p.push(2);
        put_bytes(&full0, &mut p);
        put_bytes(&full0_v2, &mut p);
        p.push(0);
        let tx = raw_tx(&[20], &[raw_record(kind, &p)]);
        assert_eq!(reader.first(Lsn(7), &tx), None);
        assert_damaged(
            &reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
            "update mode",
        );
    }
    let mut pc = raw_place(&[0], 20, 1024, &rk, 0);
    pc.extend_from_slice(&raw_now(1, None, None));
    pc.push(1);
    put_bytes(&g, &mut pc);
    put_bytes(&r, &mut pc);
    pc.extend_from_slice(&[2, 0]);
    let tx_cm = raw_tx(&[20], &[raw_record(5, &pc)]);
    assert_eq!(reader.first(Lsn(7), &tx_cm), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &tx_cm, &mut MockTables::default()),
        "combine mode",
    );
    let delta_upd = encode_update(
        false,
        no_origin(),
        &pl,
        now_plain(7),
        true,
        &part0(1, vec![plain_col(2, b"old")]),
        &part0(2, vec![plain_col(2, b"new")]),
        &[],
        Lsn(7),
    )
    .unwrap();
    let delta_comb =
        encode_combine(no_origin(), &pl, now_plain(7), 1, &g, &r, None, &[], Lsn(7)).unwrap();
    for rec in [delta_upd, delta_comb] {
        let mut corrupt = MockTables::default();
        let _ = corrupt.data.insert(
            (Table::Row, row_k.clone()),
            Value {
                kind: Kind::Ordinary,
                lsn: Lsn(3),
                older: None,
                contents: vec![0xFF, 0xFF],
            },
        );
        assert_damaged(
            &reader.repeat(Lsn(7), &build_tx(vec![20], &[rec]), &mut corrupt),
            "corrupt merge base",
        );
    }
}

#[test]
fn records_cov_put_errors_and_delete_fits() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let pl = place(20, 1024, rk.clone(), 0);
    let past_err = StoreError::Io("past fail".to_owned());
    let kept_old = KeptEntry {
        at: Lsn(6),
        kind: 1,
        carried: Lsn(4),
        note: None,
        contents: full0.clone(),
    };
    let n6 = NowSpec {
        kind: 1,
        lsn: Lsn(7),
        note: Some(Lsn(6)),
    };
    let d6 = NowSpec {
        kind: 2,
        lsn: Lsn(7),
        note: Some(Lsn(6)),
    };
    let ins_k = encode_insert(
        no_origin(),
        &pl,
        n6,
        &full0_v2,
        std::slice::from_ref(&kept_old),
        Lsn(7),
    )
    .unwrap();
    let del_k = encode_delete(no_origin(), &pl, d6, &[kept_old], &[], Lsn(7)).unwrap();
    for rec in [ins_k, del_k] {
        let mut t = MockTables {
            fail_put: Some(past_err.clone()),
            ..Default::default()
        };
        let _ = t.ignored.insert(Table::Row);
        assert_eq!(
            reader.repeat(Lsn(7), &build_tx(vec![20], &[rec]), &mut t),
            Err(past_err.clone())
        );
    }
    let plk = plugin_key(20, 9, b"idx").unwrap();
    let oth_k = encode_others(
        &[],
        &[OtherLine::Open {
            tree: 6,
            owner: None,
            is_entry: false,
            key: plk.clone(),
            now: n6,
            contents: b"new".to_vec(),
            kept: vec![KeptEntry {
                at: Lsn(6),
                kind: 1,
                carried: Lsn(4),
                note: None,
                contents: b"old".to_vec(),
            }],
        }],
        &[20],
        Lsn(7),
    )
    .unwrap();
    for ignore in [Table::Plugin, Table::Past] {
        let mut t = MockTables {
            fail_put: Some(past_err.clone()),
            ..Default::default()
        };
        let _ = t.ignored.insert(ignore);
        assert_eq!(
            reader.repeat(
                Lsn(7),
                &build_tx(vec![20], std::slice::from_ref(&oth_k)),
                &mut t
            ),
            Err(past_err.clone())
        );
    }
    let tx_suffix = once_key(20, OnceTarget::TxIdentity([0xCD; 18])).unwrap()[8..].to_vec();
    let mut once_c = Vec::new();
    put_var_i64(1, &mut once_c);
    once_c.extend_from_slice(&[0x11; 16]);
    once_c.extend_from_slice(&[1, 1]);
    let once_rec = encode_once(&tx_suffix, &once_c).unwrap();
    let mut t_once = MockTables {
        fail_put: Some(past_err.clone()),
        ..Default::default()
    };
    assert_eq!(
        reader.repeat(Lsn(7), &build_tx(vec![20], &[once_rec]), &mut t_once),
        Err(past_err)
    );
}

#[test]
fn records_cov_delete_seen_and_r26_fits() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let plk = plugin_key(20, 9, b"idx").unwrap();
    let mut p_del_seen = raw_place(&[0], 20, 1024, &rk, 0);
    p_del_seen.extend_from_slice(&raw_now(2, None, Some(7)));
    p_del_seen.push(0);
    put_bytes(&full0, &mut p_del_seen);
    let tx_del_seen = raw_tx(&[20], &[raw_record(4, &p_del_seen)]);
    assert_eq!(reader.first(Lsn(7), &tx_del_seen), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &tx_del_seen, &mut MockTables::default()),
        "delete seen",
    );
    let mut p_oth_fit = vec![0, 1, 0, 6];
    put_bytes(&plk, &mut p_oth_fit);
    p_oth_fit.extend_from_slice(&raw_now(1, None, None));
    put_bytes(b"new", &mut p_oth_fit);
    p_oth_fit.extend_from_slice(&[1, 1 | 64]);
    put_var_u64(6, &mut p_oth_fit);
    put_var_u64(4, &mut p_oth_fit);
    put_bytes(b"old", &mut p_oth_fit);
    let tx_oth_fit = raw_tx(&[20], &[raw_record(26, &p_oth_fit)]);
    assert_eq!(reader.first(Lsn(7), &tx_oth_fit), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &tx_oth_fit, &mut MockTables::default()),
        "r26 fits",
    );
}

#[test]
fn records_cov_bad_parts_and_trailing_bytes() {
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let pl = place(20, 1024, rk.clone(), 0);
    let del2 = NowSpec {
        kind: 2,
        lsn: Lsn(7),
        note: None,
    };
    let del0 = NowSpec {
        kind: 0,
        lsn: Lsn(7),
        note: None,
    };
    let k = [KeptEntry {
        at: Lsn(6),
        kind: 1,
        carried: Lsn(4),
        note: None,
        contents: full0.clone(),
    }];
    assert_eq!(
        encode_combine(
            no_origin(),
            &pl,
            now_plain(7),
            1,
            &g,
            &[0xFF, 0xFF],
            None,
            &[],
            Lsn(7)
        ),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_update(
            false,
            no_origin(),
            &pl,
            now_plain(7),
            false,
            &full0,
            &[0xFF, 0xFF],
            &[],
            Lsn(7)
        ),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_delete(no_origin(), &pl, del2, &k, &[], Lsn(7)),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_delete(no_origin(), &pl, del0, &[], &[0xFF, 0xFF], Lsn(7)),
        Err(StoreError::BadRecords)
    );
    assert_eq!(
        encode_range_drop(20, 99, &20_u64.to_be_bytes(), &21_u64.to_be_bytes()),
        Err(StoreError::BadRecords)
    );
}

#[test]
fn records_cov_trailing_bytes() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let actor = int_rk(1);
    let mut c1 = Vec::new();
    put_var_i64(1, &mut c1);
    put_var_u64(1, &mut c1);
    put_var_u64(20, &mut c1);
    put_var_u64(1, &mut c1);
    put_bytes(&actor, &mut c1);
    put_bytes(&[], &mut c1);
    put_var_u64(0, &mut c1);
    c1.extend_from_slice(&77_u64.to_le_bytes());
    put_var_u64(4, &mut c1);
    put_var_u64(1, &mut c1);
    put_var_u64(0, &mut c1);
    c1.push(0);
    assert_eq!(reader.first(Lsn(7), &raw_record(1, &c1)), None);
    let tx_suffix = once_key(20, OnceTarget::TxIdentity([0xCD; 18])).unwrap()[8..].to_vec();
    let mut once_c = Vec::new();
    put_var_i64(1, &mut once_c);
    once_c.extend_from_slice(&[0x11; 16]);
    once_c.extend_from_slice(&[1, 1]);
    let mut p9 = Vec::new();
    put_bytes(&tx_suffix, &mut p9);
    put_bytes(&once_c, &mut p9);
    p9.push(0);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(9, &p9)])),
        None
    );
    let mut p22 = Vec::new();
    put_var_u64(20, &mut p22);
    p22.push(4);
    put_bytes(&20_u64.to_be_bytes(), &mut p22);
    put_bytes(&21_u64.to_be_bytes(), &mut p22);
    p22.push(0);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(22, &p22)])),
        None
    );
    let uk = unique_key(20, 6, &text_rk("u")).unwrap();
    let mut uk_tail = Vec::new();
    put_bytes(&rk, &mut uk_tail);
    uk_tail.push(0);
    let line = OtherLine::Open {
        tree: 3,
        owner: None,
        is_entry: false,
        key: uk,
        now: now_plain(7),
        contents: uk_tail,
        kept: Vec::new(),
    };
    assert_eq!(
        encode_others(&[], &[line], &[20], Lsn(7)),
        Err(StoreError::BadRecords)
    );
}

#[test]
fn records_cov_inner_truncation_row_and_once() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let r = partn(1, vec![plain_col(3, &zz(2))]);
    let orig = Origin {
        layer: Some(21),
        added_by: Some((OriginKind::Hook, 9)),
    };
    let pl = place(20, 1024, rk, 0);
    let kept_exp = KeptEntry {
        at: Lsn(5),
        kind: 1,
        carried: Lsn(4),
        note: Some(Lsn(3)),
        contents: full0.clone(),
    };
    let tx_suffix = once_key(20, OnceTarget::TxIdentity([0xCD; 18])).unwrap()[8..].to_vec();
    let mut once_c = Vec::new();
    put_var_i64(1, &mut once_c);
    once_c.extend_from_slice(&[0x11; 16]);
    once_c.extend_from_slice(&[1, 0]);
    put_bytes(b"ok", &mut once_c);
    let n1 = NowSpec {
        kind: 1,
        lsn: Lsn(6),
        note: Some(Lsn(5)),
    };
    let n2 = NowSpec {
        kind: 2,
        lsn: Lsn(6),
        note: Some(Lsn(5)),
    };
    let n_no = NowSpec {
        kind: 1,
        lsn: Lsn(6),
        note: None,
    };
    let k_ref = std::slice::from_ref(&kept_exp);
    let samples = [
        encode_commit(&commit_header(vec![20], 0)).unwrap(),
        encode_insert(orig, &pl, n1, &full0_v2, k_ref, Lsn(7)).unwrap(),
        encode_update(
            false,
            orig,
            &pl,
            n1,
            false,
            &full0,
            &full0_v2,
            k_ref,
            Lsn(7),
        )
        .unwrap(),
        encode_update(true, orig, &pl, n_no, false, &full0, &full0_v2, &[], Lsn(7)).unwrap(),
        encode_delete(orig, &pl, n2, k_ref, &[], Lsn(7)).unwrap(),
        encode_combine(orig, &pl, n_no, 1, &g, &r, Some(&full0_v2), &[], Lsn(7)).unwrap(),
        encode_once(&tx_suffix, &once_c).unwrap(),
    ];
    for rec in &samples {
        let (kind, body) = record_payload(rec);
        for cut in 0..body.len() {
            let trunc = raw_record(kind, &body[..cut]);
            let tx = if kind == 1 {
                trunc
            } else {
                raw_tx(&[20], &[trunc])
            };
            assert_eq!(reader.first(Lsn(7), &tx), None, "kind {kind} cut {cut}");
            assert_damaged(
                &reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
                "row trunc",
            );
        }
    }
    for cut in 0..once_c.len() {
        let mut p9 = Vec::new();
        put_bytes(&tx_suffix, &mut p9);
        put_bytes(&once_c[..cut], &mut p9);
        let tx9 = raw_tx(&[20], &[raw_record(9, &p9)]);
        assert_eq!(reader.first(Lsn(7), &tx9), None, "r9 cut {cut}");
        assert_damaged(
            &reader.repeat(Lsn(7), &tx9, &mut MockTables::default()),
            "r9 trunc",
        );
    }
}

#[test]
fn records_cov_inner_truncation_control_and_r26() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let pl = place(20, 1024, rk, 0);
    let tl = [TimelineEntry {
        timeline: 1,
        first: Lsn(1),
        last: None,
        lane: 1,
    }];
    let plk = plugin_key(20, 9, b"p").unwrap();
    let key_id = [0x42_u8; 16];
    let r26 = encode_others(
        &[vec![key_id]],
        &[
            OtherLine::Sealed {
                set_index: 0,
                owner: Some(20),
                tree: 4,
                sealed: vec![0xAA; 32],
            },
            OtherLine::Open {
                tree: 6,
                owner: Some(20),
                is_entry: false,
                key: plk,
                now: now_plain(7),
                contents: b"v".to_vec(),
                kept: Vec::new(),
            },
        ],
        &[20, 21],
        Lsn(7),
    )
    .unwrap();
    let samples = [
        (
            vec![20],
            encode_branch_started(23, 20, Lsn(6), 1, Lsn(1), Lsn(7)).unwrap(),
        ),
        (vec![20], encode_layer_event(11, 23, None).unwrap()),
        (vec![20], encode_layer_event(13, 24, Some(1)).unwrap()),
        (vec![20], encode_layer_event(15, 24, Some(1)).unwrap()),
        (
            vec![20],
            encode_tenant_arrived(20, [1; 16], 3, &tl, 9, Lsn(7)).unwrap(),
        ),
        (vec![20], encode_tenant_left(20, 4).unwrap()),
        (vec![20], encode_schema_event(2, None).unwrap()),
        (vec![20], encode_schema_event(2, Some((1, 3))).unwrap()),
        (
            vec![20],
            encode_erasure(&[[1; 16]], std::slice::from_ref(&pl)).unwrap(),
        ),
        (
            vec![20],
            encode_range_drop(20, 4, &20_u64.to_be_bytes(), &21_u64.to_be_bytes()).unwrap(),
        ),
        (vec![20], encode_undo(1, Lsn(5), Lsn(7)).unwrap()),
        (vec![20], encode_clock(1, -500).unwrap()),
        (vec![20, 21], r26),
        (vec![20], encode_lane_opened(2, 1, Lsn(6), Lsn(7)).unwrap()),
        (vec![20], encode_restore_mark(20, [9; 8]).unwrap()),
    ];
    for (tenants, rec) in &samples {
        let (kind, body) = record_payload(rec);
        for cut in 0..body.len() {
            let tx = raw_tx(tenants, &[raw_record(kind, &body[..cut])]);
            assert_eq!(reader.first(Lsn(7), &tx), None, "kind {kind} cut {cut}");
            assert_damaged(
                &reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
                "ctrl trunc",
            );
        }
    }
}

#[test]
fn records_cov_malformed_counts_and_headers() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let ix = index_key(20, 5, &text_rk("x"), &rk).unwrap();
    let key_id = [0x42_u8; 16];
    let mut bad_who = Vec::new();
    put_var_i64(1, &mut bad_who);
    put_var_u64(1, &mut bad_who);
    put_var_u64(20, &mut bad_who);
    put_var_u64(u64::MAX, &mut bad_who);
    assert_eq!(reader.first(Lsn(7), &raw_record(1, &bad_who)), None);
    let mut bad_lines = vec![0_u8];
    put_var_u64(u64::MAX, &mut bad_lines);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(26, &bad_lines)])),
        None
    );
    let mut bad_places = Vec::new();
    put_var_u64(1, &mut bad_places);
    bad_places.extend_from_slice(&[1_u8; 16]);
    put_var_u64(u64::MAX, &mut bad_places);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(21, &bad_places)])),
        None
    );
    let mut bad_set = vec![
        0, 1, 1, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01, 4,
    ];
    put_bytes(&[0; 32], &mut bad_set);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(26, &bad_set)])),
        None
    );
    let mut bad_tree = vec![0, 1, 0, 99];
    put_bytes(&ix, &mut bad_tree);
    bad_tree.extend_from_slice(&raw_now(1, None, None));
    bad_tree.push(0);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(26, &bad_tree)])),
        None
    );
    let mut bad_owner = vec![1, 1];
    bad_owner.extend_from_slice(&key_id);
    bad_owner.extend_from_slice(&[1, 3, 0]);
    put_var_u64(u64::MAX, &mut bad_owner);
    bad_owner.push(4);
    put_bytes(&[0; 32], &mut bad_owner);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20, 21], &[raw_record(26, &bad_owner)])),
        None
    );
    let mut bad_orig = vec![1_u8];
    put_var_u64(u64::MAX, &mut bad_orig);
    let mut p_orig = raw_place(&bad_orig, 20, 1024, &rk, 0);
    p_orig.extend_from_slice(&raw_now(1, None, None));
    put_bytes(&full0, &mut p_orig);
    p_orig.push(0);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(2, &p_orig)])),
        None
    );
    for bad_now in [
        raw_now(1, Some(7), None),
        raw_now(1, Some(0), None),
        raw_now(1, None, Some(8)),
        raw_now(1, None, Some(0)),
    ] {
        let mut p = raw_place(&[0], 20, 1024, &rk, 0);
        p.extend_from_slice(&bad_now);
        put_bytes(&full0, &mut p);
        p.push(0);
        assert_eq!(
            reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(2, &p)])),
            None
        );
    }
    for bad_at in [0_u64, 7] {
        let mut p = raw_place(&[0], 20, 1024, &rk, 0);
        p.extend_from_slice(&raw_now(1, None, Some(bad_at)));
        put_bytes(&full0_v2, &mut p);
        p.extend_from_slice(&[1, 2 | 64]);
        put_var_u64(bad_at, &mut p);
        put_var_u64(1, &mut p);
        assert_eq!(
            reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(2, &p)])),
            None
        );
    }
    let mut bad_ids = vec![1, 1];
    bad_ids.extend_from_slice(&[1; 15]);
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(26, &bad_ids)])),
        None
    );
    assert_eq!(
        reader.first(Lsn(7), &raw_tx(&[20], &[raw_record(21, &[0, 0])])),
        None
    );
}

#[test]
fn records_cov_final_reachable_edges() {
    let reader = FormatReader::new();
    let rk = text_rk("c-9");
    let full0 = part0(1, vec![plain_col(1, b"c-9"), plain_col(2, b"old")]);
    let full0_v2 = part0(2, vec![plain_col(1, b"c-9"), plain_col(2, b"new")]);
    let g = partn(1, vec![plain_col(3, &zz(1))]);
    let r = partn(1, vec![plain_col(3, &zz(2))]);

    // take_kept: count = 2 where entry 1 leaves 0 bytes (L590) or 1 byte `2 | 64` (L593).
    for (entry1, tail) in [
        (&[2_u8 | 64 | 128, 5, 4, 3][..], &[][..]),
        (&[2_u8 | 64, 5, 4][..], &[2 | 64][..]),
    ] {
        let mut p = raw_place(&[0], 20, 1024, &rk, 0);
        p.extend_from_slice(&raw_now(1, None, Some(6)));
        put_bytes(&full0_v2, &mut p);
        p.push(2);
        p.extend_from_slice(entry1);
        p.extend_from_slice(tail);
        let tx = raw_tx(&[20], &[raw_record(2, &p)]);
        assert_eq!(reader.first(Lsn(7), &tx), None);
        assert_damaged(
            &reader.repeat(Lsn(7), &tx, &mut MockTables::default()),
            "take_kept eof",
        );
    }

    // Record 5 combine mode 1 with corrupt whole row part (L862).
    let mut pc = raw_place(&[0], 20, 1024, &rk, 0);
    pc.extend_from_slice(&raw_now(1, None, None));
    pc.push(1);
    put_bytes(&g, &mut pc);
    put_bytes(&r, &mut pc);
    pc.push(1);
    put_bytes(&[0xFF, 0xFF], &mut pc);
    pc.push(0);
    let tx_c = raw_tx(&[20], &[raw_record(5, &pc)]);
    assert_eq!(reader.first(Lsn(7), &tx_c), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &tx_c, &mut MockTables::default()),
        "combine whole",
    );

    // Record 4 delete with trailing byte (L926).
    let mut pd = raw_place(&[0], 20, 1024, &rk, 0);
    pd.extend_from_slice(&raw_now(0, None, None));
    pd.push(0);
    put_bytes(&full0, &mut pd);
    pd.push(0);
    let tx_d = raw_tx(&[20], &[raw_record(4, &pd)]);
    assert_eq!(reader.first(Lsn(7), &tx_d), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &tx_d, &mut MockTables::default()),
        "delete tail",
    );

    // Record 26 unique contents with truncated varint length or empty row key (L1220).
    let uk = unique_key(20, 6, &text_rk("u")).unwrap();
    for bad_contents in [vec![0x80], vec![0]] {
        let bad_uk = OtherLine::Open {
            tree: 3,
            owner: None,
            is_entry: false,
            key: uk.clone(),
            now: now_plain(7),
            contents: bad_contents,
            kept: Vec::new(),
        };
        assert_eq!(
            encode_others(&[], &[bad_uk], &[20], Lsn(7)),
            Err(StoreError::BadRecords)
        );
    }

    // Record 26 sealed line with truncated varint set_index (L1320).
    let bad_si = [0, 1, 1, 0x80, 0x80, 0x80, 0x80];
    let tx_si = raw_tx(&[20], &[raw_record(26, &bad_si)]);
    assert_eq!(reader.first(Lsn(7), &tx_si), None);
    assert_damaged(
        &reader.repeat(Lsn(7), &tx_si, &mut MockTables::default()),
        "r26 set_index varint",
    );

    // encode_other_line unexpected contents when now.kind == 2 on Index (L1456).
    let ix = index_key(20, 5, &text_rk("x"), &rk).unwrap();
    let bad_body = OtherLine::Open {
        tree: 4,
        owner: None,
        is_entry: false,
        key: ix,
        now: NowSpec {
            kind: 2,
            lsn: Lsn(7),
            note: None,
        },
        contents: b"x".to_vec(),
        kept: Vec::new(),
    };
    assert_eq!(
        encode_others(&[], &[bad_body], &[20], Lsn(7)),
        Err(StoreError::BadRecords)
    );
}
