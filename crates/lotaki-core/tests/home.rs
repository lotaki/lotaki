//! Integration tests for piece 1.10: schema, tenants, monotonic numbers, and `meta` in `home`.

use lotaki_core::home::{
    CUSTOMER_NUMBER_START, ColumnDef, ErasureEntry, ErasurePhase, FIRST_DYNAMIC_TENANT, Home,
    HomeError, IndexDef, LinkDef, MAX_TENANT_NAME_BYTES, MonthlyKey, NumberKind, Schema,
    TABLE_BRANCH_NEED, TABLE_CLOCK, TABLE_CONFIRM, TABLE_ERASED, TABLE_ERASING, TABLE_FILES_DUE,
    TABLE_GLOBAL_ENTRY, TABLE_GLOBAL_ROLE, TABLE_NUMBER_RANGE, TABLE_PLUGIN, TABLE_RECEIPT,
    TABLE_SCHEMA_VERSION, TABLE_TENANT, TENANT_HOME, TENANT_INSTALLATION, TENANT_LANE, TableDef,
    TenantInfo, TenantKeys, TenantSettings, TenantState, TimelineEntry, USER_TABLE_START,
    allocate_number_changes, decode_meta_erasing, decode_meta_last_lsn, decode_meta_tenant_keys,
    decode_meta_timelines, decode_schema, decode_tenant, encode_meta_erasing, encode_meta_last_lsn,
    encode_meta_tenant_keys, encode_meta_timelines, encode_schema, encode_tenant,
    fill_missing_defaults, first_number, max_number, put_schema_changes, put_tenant_changes,
    require_tenant, validate_schema,
};
use lotaki_core::row::{
    CellValue, ColumnFlag, ColumnType, JsonValue, RawColumn, RowError, RowPart, ScalarType,
    encode_cell, encode_row_part, put_bytes, put_var_u64, take_bytes, take_var_u64,
};
use lotaki_store::key::{
    Decimal, Direction, KeyError, KeyType, KeyValue, MetaKey, RowKeyColumn, encode_row_key,
    meta_key, row_part_key,
};
use lotaki_store::{
    Change, Expect, Kind, Lane, LaneOptions, Log, Lsn, Memory, OsDisk, Reader, Save, Store,
    StoreError, Table, Tables, Transaction, Value, View,
};
use std::error::Error;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GROUPS_JSON: &str = include_str!("../../../docs/spec/cases/format/groups.json");

const ALL_NUMBER_KINDS: [NumberKind; 10] = [
    NumberKind::TenantOrBranchOrLayer,
    NumberKind::Table,
    NumberKind::Index,
    NumberKind::Hook,
    NumberKind::ColumnKind,
    NumberKind::IndexKind,
    NumberKind::Permission,
    NumberKind::Role,
    NumberKind::Plugin,
    NumberKind::Lane,
];

const ALL_SCALAR_TYPES: [ScalarType; 9] = [
    ScalarType::Bool,
    ScalarType::Int,
    ScalarType::Date,
    ScalarType::Time,
    ScalarType::Float,
    ScalarType::Decimal { scale: 2 },
    ScalarType::Text,
    ScalarType::Bytes,
    ScalarType::Uuid,
];

// ---------------------------------------------------------------------------
// Minimal in-test JSON parser and hex helpers (matches rows.rs conventions)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum RawJson {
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
        let got = self.bump();
        assert_eq!(got, expected, "expected byte {expected} at {}", self.pos);
    }

    fn parse_value(&mut self) -> RawJson {
        self.skip_ws();
        match self.peek() {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => RawJson::Str(self.parse_string()),
            b't' => self.skip_lit(b"true", "true"),
            b'f' => self.skip_lit(b"false", "false"),
            b'n' => self.skip_lit(b"null", "null"),
            b'-' | b'0'..=b'9' => RawJson::Str(self.parse_number_text()),
            other => panic!("unexpected JSON byte {other} at {}", self.pos),
        }
    }

    fn skip_lit(&mut self, lit: &[u8], out: &str) -> RawJson {
        let end = self.pos + lit.len();
        assert_eq!(&self.bytes[self.pos..end], lit, "unexpected JSON literal");
        self.pos = end;
        RawJson::Str(out.to_owned())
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
            let val = self.parse_value();
            entries.push((key, val));
            self.skip_ws();
            match self.bump() {
                b',' => {}
                b'}' => return RawJson::Object(entries),
                other => panic!("expected ',' or '}}' in JSON object, got {other}"),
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
                other => panic!("expected ',' or ']' in JSON array, got {other}"),
            }
        }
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
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    other => panic!("unexpected JSON escape byte {other}"),
                }
            } else {
                out.push(char::from(b));
            }
        }
    }

    fn parse_number_text(&mut self) -> String {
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
        std::str::from_utf8(&self.bytes[start..self.pos])
            .expect("ASCII digits")
            .to_owned()
    }
}

fn decode_hex(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2), "odd hex length");
    let mut out = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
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

fn group_tx_lsn_and_records(hex: &str) -> (Lsn, Vec<(u8, Vec<u8>)>) {
    let raw = decode_hex(hex);
    assert_eq!(&raw[0..4], b"\xa7LGr");
    let contents_len = u32::from_le_bytes(raw[4..8].try_into().expect("len")) as usize;
    let first = u64::from_le_bytes(raw[8..16].try_into().expect("first"));
    let last = u64::from_le_bytes(raw[16..24].try_into().expect("last"));
    assert_eq!(first, last, "expected single-commit group");
    let mut slice = &raw[56..56 + contents_len];
    let mut recs = Vec::new();
    while !slice.is_empty() {
        let kind = slice[0];
        slice = &slice[1..];
        let body = take_bytes(&mut slice).expect("record body").to_vec();
        recs.push((kind, body));
    }
    (Lsn(first), recs)
}

fn extract_meta_lines_from_group(hex: &str) -> (Lsn, Vec<(u8, Vec<u8>)>) {
    let (lsn, recs) = group_tx_lsn_and_records(hex);
    let mut out = Vec::new();
    for (kind, body) in recs {
        if kind != 26 {
            continue;
        }
        let mut s = body.as_slice();
        let sets = take_var_u64(&mut s).expect("sets count");
        assert_eq!(sets, 0);
        let lines = take_var_u64(&mut s).expect("lines count");
        for _ in 0..lines {
            let flags = s[0];
            let tree = s[1];
            s = &s[2..];
            assert_eq!(flags, 0);
            assert_eq!(tree, 1);
            let key = take_bytes(&mut s).expect("meta key");
            let meta_id = key[8];
            let now = s[0];
            s = &s[1..];
            assert_eq!(now, 1);
            let payload = take_bytes(&mut s).expect("meta payload").to_vec();
            let kept = take_var_u64(&mut s).expect("kept count");
            assert_eq!(kept, 0);
            out.push((meta_id, payload));
        }
        assert!(s.is_empty(), "trailing record-26 bytes");
    }
    (lsn, out)
}

fn extract_record17_timelines(hex: &str) -> (Lsn, Vec<u8>) {
    let (lsn, recs) = group_tx_lsn_and_records(hex);
    let (_, body) = recs.into_iter().find(|(k, _)| *k == 17).expect("record 17");
    let mut s = body.as_slice();
    let _tenant = take_var_u64(&mut s).expect("tenant");
    s = &s[20..];
    let start = s;
    let count = take_var_u64(&mut s).expect("timeline count");
    for _ in 0..count {
        s = &s[8..];
        let _first = take_var_u64(&mut s).expect("first");
        let _last = take_var_u64(&mut s).expect("last");
        s = &s[4..];
    }
    let consumed = start.len() - s.len();
    let _tail = take_var_u64(&mut s).expect("trailing field");
    assert!(s.is_empty(), "trailing record-17 bytes");
    (lsn, start[..consumed].to_vec())
}

fn find_group<'a>(groups: &'a RawJson, section: &str, label_key: &str, label: &str) -> &'a str {
    groups
        .field(section)
        .as_array()
        .iter()
        .find(|entry| entry.field(label_key).as_str() == label)
        .unwrap_or_else(|| panic!("missing {section} entry `{label}`"))
        .field("group")
        .as_str()
}

// ---------------------------------------------------------------------------
// Local test-only Store record codec matching lotaki-test's Simple framing
// ---------------------------------------------------------------------------

const SIMPLE_TABLES: [Table; 11] = [
    Table::Meta,
    Table::Row,
    Table::Unique,
    Table::Index,
    Table::Link,
    Table::Plugin,
    Table::Block,
    Table::Past,
    Table::PastOrder,
    Table::Brought,
    Table::Once,
];

const SIMPLE_KINDS: [Kind; 4] = [Kind::Ordinary, Kind::Absent, Kind::Inherited, Kind::Added];

fn simple_put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn simple_put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    simple_put_u64(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn simple_records(tenants: &[u64], changes: &[Change]) -> Vec<u8> {
    let mut inner = Vec::new();
    simple_put_u64(&mut inner, tenants.len() as u64);
    for &t in tenants {
        simple_put_u64(&mut inner, t);
    }
    simple_put_u64(&mut inner, changes.len() as u64);
    for change in changes {
        match change {
            Change::Put {
                table,
                key,
                expect,
                value,
            } => {
                inner.extend_from_slice(&[0, *table as u8]);
                simple_put_bytes(&mut inner, key);
                match expect {
                    Expect::Any => inner.push(0),
                    Expect::Absent => inner.push(1),
                    Expect::At(lsn) => {
                        inner.push(2);
                        simple_put_u64(&mut inner, lsn.0);
                    }
                }
                inner.push(value.kind as u8);
                simple_put_u64(&mut inner, value.lsn.0);
                match value.older {
                    None => inner.push(0),
                    Some(lsn) => {
                        inner.push(1);
                        simple_put_u64(&mut inner, lsn.0);
                    }
                }
                simple_put_bytes(&mut inner, &value.contents);
            }
            Change::Delete { table, key, expect } => {
                inner.extend_from_slice(&[1, *table as u8]);
                simple_put_bytes(&mut inner, key);
                match expect {
                    Expect::Any => inner.push(0),
                    Expect::Absent => inner.push(1),
                    Expect::At(lsn) => {
                        inner.push(2);
                        simple_put_u64(&mut inner, lsn.0);
                    }
                }
            }
            Change::DropRange { table, from, to } => {
                inner.extend_from_slice(&[2, *table as u8]);
                simple_put_bytes(&mut inner, from);
                simple_put_bytes(&mut inner, to);
            }
        }
    }
    let mut all = vec![1];
    simple_put_bytes(&mut all, &inner);
    all
}

struct SimpleBytes<'a>(&'a [u8]);

impl<'a> SimpleBytes<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }

    fn num(&mut self) -> Option<u64> {
        let (&raw, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(u64::from_le_bytes(raw))
    }

    fn run(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.num()?).unwrap_or(usize::MAX);
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(head)
    }

    fn list<T>(&mut self, f: fn(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.num()?).map(|_| f(self)).collect()
    }

    fn expect(&mut self) -> Option<Expect> {
        match self.byte()? {
            0 => Some(Expect::Any),
            1 => Some(Expect::Absent),
            2 => Some(Expect::At(Lsn(self.num()?))),
            _ => None,
        }
    }

    fn change(&mut self) -> Option<Change> {
        let what = self.byte()?;
        let table = *SIMPLE_TABLES.get(usize::from(self.byte()?))?;
        let key = self.run()?.to_vec();
        match what {
            0 => {
                let expect = self.expect()?;
                let kind = *SIMPLE_KINDS.get(usize::from(self.byte()?))?;
                let lsn = Lsn(self.num()?);
                let older = match self.byte()? {
                    0 => None,
                    1 => Some(Lsn(self.num()?)),
                    _ => return None,
                };
                let contents = self.run()?.to_vec();
                Some(Change::Put {
                    table,
                    key,
                    expect,
                    value: Value {
                        kind,
                        lsn,
                        older,
                        contents,
                    },
                })
            }
            1 => Some(Change::Delete {
                table,
                key,
                expect: self.expect()?,
            }),
            2 => Some(Change::DropRange {
                table,
                from: key,
                to: self.run()?.to_vec(),
            }),
            _ => None,
        }
    }
}

fn decode_simple(bytes: &[u8]) -> Option<(Vec<u64>, Vec<Change>, &[u8])> {
    let mut all = SimpleBytes(bytes);
    if all.byte()? != 1 {
        return None;
    }
    let mut inner = SimpleBytes(all.run()?);
    let tenants = inner.list(SimpleBytes::num)?;
    let changes = inner.list(SimpleBytes::change)?;
    inner.0.is_empty().then_some((tenants, changes, all.0))
}

#[derive(Clone, Copy)]
struct SimpleReader;

impl Reader for SimpleReader {
    fn first(&self, _lsn: Lsn, bytes: &[u8]) -> Option<(usize, Vec<u64>)> {
        let (tenants, _, rest) = decode_simple(bytes)?;
        Some((bytes.len() - rest.len(), tenants))
    }

    fn repeat(&self, _lsn: Lsn, records: &[u8], tables: &mut dyn Tables) -> Result<(), StoreError> {
        let Some((_, changes, [])) = decode_simple(records) else {
            return Err(StoreError::Damaged("bad simple record".to_owned()));
        };
        for change in changes {
            let (Change::Put { table, .. }
            | Change::Delete { table, .. }
            | Change::DropRange { table, .. }) = change;
            if !tables.needs(table) {
                continue;
            }
            match change {
                Change::Put { key, value, .. } => tables.put(table, &key, value)?,
                Change::Delete { key, .. } => tables.delete(table, &key)?,
                Change::DropRange { from, to, .. } => tables.drop_range(table, &from, &to)?,
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Custom View/Store wrappers for injecting invalid LSNs and Store errors
// ---------------------------------------------------------------------------

struct OverrideView {
    inner: Arc<dyn View>,
    overrides: Vec<(Table, Vec<u8>, Value)>,
    get_error: Option<StoreError>,
    scan_error: Option<StoreError>,
}

impl View for OverrideView {
    fn lsn(&self) -> Lsn {
        self.inner.lsn()
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        if let Some(err) = &self.get_error {
            return Err(err.clone());
        }
        if let Some((_, _, v)) = self
            .overrides
            .iter()
            .find(|(t, k, _)| *t == table && k == key)
        {
            return Ok(Some(v.clone()));
        }
        self.inner.get(table, key)
    }

    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        if let Some(err) = &self.scan_error {
            return Err(err.clone());
        }
        self.inner.scan(table, from, to, backwards, each)
    }
}

struct OverrideStore {
    inner: Arc<Memory>,
    overrides: Vec<(Table, Vec<u8>, Value)>,
    next_override: Option<Lsn>,
    write_error: Mutex<Option<StoreError>>,
    view_error: Option<StoreError>,
    get_error: Option<StoreError>,
    scan_error: Option<StoreError>,
}

impl OverrideStore {
    fn with_meta(inner: Arc<Memory>, tenant: u64, meta: MetaKey, value: Value) -> Arc<Self> {
        let key = meta_key(tenant, meta).expect("meta key");
        Arc::new(Self {
            inner,
            overrides: vec![(Table::Meta, key, value)],
            next_override: None,
            write_error: Mutex::new(None),
            view_error: None,
            get_error: None,
            scan_error: None,
        })
    }

    fn with_next(inner: Arc<Memory>, next: Lsn) -> Arc<Self> {
        Arc::new(Self {
            inner,
            overrides: Vec::new(),
            next_override: Some(next),
            write_error: Mutex::new(None),
            view_error: None,
            get_error: None,
            scan_error: None,
        })
    }

    fn with_write_error(inner: Arc<Memory>, err: StoreError) -> Arc<Self> {
        Arc::new(Self {
            inner,
            overrides: Vec::new(),
            next_override: None,
            write_error: Mutex::new(Some(err)),
            view_error: None,
            get_error: None,
            scan_error: None,
        })
    }

    fn with_view_error(inner: Arc<Memory>, err: StoreError) -> Arc<Self> {
        Arc::new(Self {
            inner,
            overrides: Vec::new(),
            next_override: None,
            write_error: Mutex::new(None),
            view_error: Some(err),
            get_error: None,
            scan_error: None,
        })
    }

    fn with_get_error(inner: Arc<Memory>, err: StoreError) -> Arc<Self> {
        Arc::new(Self {
            inner,
            overrides: Vec::new(),
            next_override: None,
            write_error: Mutex::new(None),
            view_error: None,
            get_error: Some(err),
            scan_error: None,
        })
    }

    fn with_scan_error(inner: Arc<Memory>, err: StoreError) -> Arc<Self> {
        Arc::new(Self {
            inner,
            overrides: Vec::new(),
            next_override: None,
            write_error: Mutex::new(None),
            view_error: None,
            get_error: None,
            scan_error: Some(err),
        })
    }
}

impl Store for OverrideStore {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        if let Some(err) = self.write_error.lock().expect("lock").take() {
            return Err(err);
        }
        self.inner.write(group, save)
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        if let Some(err) = &self.view_error {
            return Err(err.clone());
        }
        Ok(Arc::new(OverrideView {
            inner: self.inner.view()?,
            overrides: self.overrides.clone(),
            get_error: self.get_error.clone(),
            scan_error: self.scan_error.clone(),
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        self.inner.log(after)
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        self.inner.log_of(tenant, after)
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        self.inner.flush()
    }

    fn newest(&self) -> Lsn {
        self.inner.newest()
    }

    fn flushed(&self) -> Lsn {
        self.inner.flushed()
    }

    fn next(&self) -> Lsn {
        self.next_override.unwrap_or_else(|| self.inner.next())
    }

    fn skip_to(&self, next: Lsn) -> Result<(), StoreError> {
        self.inner.skip_to(next)
    }

    fn trim(&self, before: Lsn) -> Result<Lsn, StoreError> {
        self.inner.trim(before)
    }
}

// ---------------------------------------------------------------------------
// Fixture builders
// ---------------------------------------------------------------------------

fn home_of<T: Store + 'static>(store: &Arc<T>) -> Home {
    let s: Arc<T> = Arc::clone(store);
    Home::new(s)
}

fn col_def(number: u16, name: &str, ty: ColumnType) -> ColumnDef {
    ColumnDef {
        number,
        name: name.to_owned(),
        ty,
        optional: false,
        sealed: false,
        personal: false,
        default_bytes: None,
    }
}

fn minimal_schema(version: u64) -> Schema {
    Schema {
        version,
        tables: vec![TableDef {
            number: USER_TABLE_START,
            name: "items".to_owned(),
            shared: false,
            row_key_columns: vec![1],
            columns: vec![
                col_def(1, "id", ColumnType::Scalar(ScalarType::Int)),
                col_def(2, "title", ColumnType::Scalar(ScalarType::Text)),
            ],
            indexes: vec![IndexDef {
                number: 1,
                name: "by_title".to_owned(),
                unique: false,
                columns: vec![2],
            }],
            links: Vec::new(),
        }],
    }
}

fn sample_tenant(id: u64, name: &str) -> TenantInfo {
    TenantInfo {
        id,
        name: name.to_owned(),
        lasting_id: [0x11; 16],
        lane: 1,
        needing_lanes: vec![2, 5],
        state: TenantState::Open,
        settings: TenantSettings {
            version: 0,
            payload: Vec::new(),
        },
    }
}

fn write_raw(mem: &Memory, table: Table, key: Vec<u8>, kind: Kind, contents: Vec<u8>) -> Lsn {
    let lsn = mem.next();
    let tx = Transaction {
        lsn,
        tenants: vec![TENANT_HOME],
        records: vec![0x01],
        changes: vec![Change::Put {
            table,
            key,
            expect: Expect::Any,
            value: Value {
                kind,
                lsn,
                older: None,
                contents,
            },
        }],
    };
    mem.write(&[tx], Save::Disk).expect("write raw change");
    lsn
}

fn write_raw_part(mem: &Memory, key: Vec<u8>, version: u64, cols: Vec<RawColumn>) -> Lsn {
    let part = RowPart {
        version: Some(version),
        columns: cols,
    };
    let bytes = encode_row_part(0, &part).expect("encode raw part");
    write_raw(mem, Table::Row, key, Kind::Ordinary, bytes)
}

fn tenant_key(id: u64) -> Vec<u8> {
    let rk = encode_row_key(&[RowKeyColumn {
        ty: KeyType::Decimal { scale: 0 },
        value: KeyValue::Decimal(Decimal::new(i128::from(id), 0).expect("u64 decimal")),
        dir: Direction::Asc,
        sealed: false,
    }])
    .expect("row key");
    row_part_key(TENANT_HOME, TABLE_TENANT, &rk, 0).expect("tenant key")
}

fn schema_key(version: u64) -> Vec<u8> {
    let rk = encode_row_key(&[RowKeyColumn {
        ty: KeyType::Decimal { scale: 0 },
        value: KeyValue::Decimal(Decimal::new(i128::from(version), 0).expect("u64 decimal")),
        dir: Direction::Asc,
        sealed: false,
    }])
    .expect("row key");
    row_part_key(TENANT_HOME, TABLE_SCHEMA_VERSION, &rk, 0).expect("schema key")
}

fn number_range_key(kind: NumberKind) -> Vec<u8> {
    let rk = encode_row_key(&[RowKeyColumn {
        ty: KeyType::Int,
        value: KeyValue::Int(i64::from(kind as u8)),
        dir: Direction::Asc,
        sealed: false,
    }])
    .expect("row key");
    row_part_key(TENANT_HOME, TABLE_NUMBER_RANGE, &rk, 0).expect("number range key")
}

fn plain_col(id: u16, bytes: Vec<u8>) -> RawColumn {
    RawColumn {
        id,
        flag: ColumnFlag::Plain,
        bytes,
    }
}

fn unique_temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("lotaki-home-{label}-{}-{id}", std::process::id()))
}

fn put_u16_le(v: u16, out: &mut Vec<u8>) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u32_le(v: u32, out: &mut Vec<u8>) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn varint_bytes(v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    put_var_u64(v, &mut out);
    out
}

fn valid_schema_prefix_for_huge_count() -> Vec<u8> {
    let mut out = Vec::new();
    put_var_u64(1, &mut out);
    out
}

fn build_corrupt_30_byte_key(table: u32, mark: u8, prefix8: [u8; 8], id: u64, part: u8) -> Vec<u8> {
    let mut key = Vec::with_capacity(30);
    key.extend_from_slice(&TENANT_HOME.to_be_bytes());
    key.extend_from_slice(&table.to_be_bytes());
    key.push(mark);
    key.extend_from_slice(&prefix8);
    key.extend_from_slice(&id.to_be_bytes());
    key.push(part);
    key
}

fn single_col_part_bytes(version: u64, payload: Vec<u8>) -> Vec<u8> {
    encode_row_part(
        0,
        &RowPart {
            version: Some(version),
            columns: vec![plain_col(1, payload)],
        },
    )
    .expect("part")
}

fn bad_single_col_shapes(valid_payload: &[u8]) -> Vec<Vec<RawColumn>> {
    vec![
        vec![
            plain_col(1, valid_payload.to_vec()),
            plain_col(2, Vec::new()),
        ],
        vec![plain_col(2, valid_payload.to_vec())],
        Vec::new(),
        vec![RawColumn {
            id: 1,
            flag: ColumnFlag::Empty,
            bytes: Vec::new(),
        }],
        vec![RawColumn {
            id: 1,
            flag: ColumnFlag::Erased,
            bytes: Vec::new(),
        }],
        vec![RawColumn {
            id: 1,
            flag: ColumnFlag::SealedKey,
            bytes: vec![0; 44],
        }],
        vec![RawColumn {
            id: 1,
            flag: ColumnFlag::SealedKeyList,
            bytes: vec![0; 36],
        }],
        vec![RawColumn {
            id: 1,
            flag: ColumnFlag::StoredElsewhere,
            bytes: vec![1],
        }],
    ]
}

fn assert_bad_schema(s: &Schema, label: &str) {
    assert!(
        matches!(validate_schema(s), Err(HomeError::InvalidSchema(_))),
        "{label} should fail validate_schema"
    );
    assert!(
        matches!(encode_schema(s), Err(HomeError::InvalidSchema(_))),
        "{label} should fail encode_schema"
    );
}

fn assert_bad_schema_contains(s: &Schema, needle: &str, label: &str) {
    assert_bad_schema(s, label);
    assert!(
        matches!(
            validate_schema(s),
            Err(HomeError::InvalidSchema(ref msg)) if msg.contains(needle)
        ),
        "{label} should report {needle:?} in InvalidSchema"
    );
}

fn opt_col_def(
    number: u16,
    name: &str,
    ty: ColumnType,
    default_bytes: Option<Vec<u8>>,
) -> ColumnDef {
    ColumnDef {
        number,
        name: name.to_owned(),
        ty,
        optional: true,
        sealed: false,
        personal: false,
        default_bytes,
    }
}

fn def_col_def(number: u16, name: &str, ty: ColumnType, default_bytes: Vec<u8>) -> ColumnDef {
    ColumnDef {
        number,
        name: name.to_owned(),
        ty,
        optional: false,
        sealed: false,
        personal: false,
        default_bytes: Some(default_bytes),
    }
}

// ---------------------------------------------------------------------------
// Constants and required case tags
// ---------------------------------------------------------------------------

#[test]
fn constants_and_number_kind_bounds() {
    assert_eq!(TENANT_LANE, 0);
    assert_eq!(TENANT_HOME, 1);
    assert_eq!(TENANT_INSTALLATION, 2);
    assert_eq!(FIRST_DYNAMIC_TENANT, 16);
    assert_eq!(CUSTOMER_NUMBER_START, 1 << 31);
    assert_eq!(USER_TABLE_START, 1024);
    assert_eq!(MAX_TENANT_NAME_BYTES, 255);

    assert_eq!(TABLE_TENANT, 1);
    assert_eq!(TABLE_NUMBER_RANGE, 2);
    assert_eq!(TABLE_SCHEMA_VERSION, 3);
    assert_eq!(TABLE_PLUGIN, 4);
    assert_eq!(TABLE_GLOBAL_ROLE, 5);
    assert_eq!(TABLE_GLOBAL_ENTRY, 6);
    assert_eq!(TABLE_BRANCH_NEED, 7);
    assert_eq!(TABLE_CONFIRM, 8);
    assert_eq!(TABLE_ERASED, 9);
    assert_eq!(TABLE_ERASING, 10);
    assert_eq!(TABLE_FILES_DUE, 11);
    assert_eq!(TABLE_RECEIPT, 12);
    assert_eq!(TABLE_CLOCK, 13);

    let expected: [(NumberKind, u8, u64, u64); 10] = [
        (NumberKind::TenantOrBranchOrLayer, 1, 16, u64::MAX - 1),
        (
            NumberKind::Table,
            2,
            1024,
            u64::from(CUSTOMER_NUMBER_START - 1),
        ),
        (
            NumberKind::Index,
            3,
            1,
            u64::from(CUSTOMER_NUMBER_START - 1),
        ),
        (NumberKind::Hook, 4, 1, u64::from(CUSTOMER_NUMBER_START - 1)),
        (
            NumberKind::ColumnKind,
            5,
            1,
            u64::from(CUSTOMER_NUMBER_START - 1),
        ),
        (
            NumberKind::IndexKind,
            6,
            1,
            u64::from(CUSTOMER_NUMBER_START - 1),
        ),
        (
            NumberKind::Permission,
            7,
            1,
            u64::from(CUSTOMER_NUMBER_START - 1),
        ),
        (NumberKind::Role, 8, 1, u64::from(CUSTOMER_NUMBER_START - 1)),
        (NumberKind::Plugin, 9, 1, u64::from(u16::MAX)),
        (NumberKind::Lane, 10, 1, u64::from(u32::MAX)),
    ];
    for (kind, disc, first, max) in expected {
        assert_eq!(kind as u8, disc);
        assert_eq!(first_number(kind), first);
        assert_eq!(max_number(kind), max);
    }
}

#[test]
fn covers_no_tenant_given() {
    // covers: No tenant given
    assert_eq!(require_tenant(None), Err(HomeError::MissingTenant));
    assert_eq!(require_tenant(Some(FIRST_DYNAMIC_TENANT)), Ok(16));
    assert_eq!(require_tenant(Some(TENANT_HOME)), Ok(1));
}

#[test]
fn covers_tenant_name_typed_wrong() {
    // covers: A tenant name typed wrong
    let mem = Arc::new(Memory::new());
    let home = home_of(&mem);
    let acme = sample_tenant(16, "acme");
    let lsn = home.put_tenant(&acme, Expect::Absent).expect("put acme");
    assert_eq!(lsn, Lsn(1));

    assert_eq!(
        home.resolve_tenant_by_name("acne"),
        Err(HomeError::TenantNotFound)
    );
    assert_eq!(
        home.resolve_tenant_by_name("Acme"),
        Err(HomeError::TenantNotFound)
    );
    assert_eq!(
        home.resolve_tenant_by_name("home"),
        Err(HomeError::TenantNotFound)
    );
    assert_eq!(
        home.resolve_tenant_by_name("installation"),
        Err(HomeError::TenantNotFound)
    );
    assert_eq!(home.list_tenants().expect("list").len(), 1);
    assert_eq!(home.resolve_tenant_by_name("acme"), Ok(acme));
}

#[test]
fn covers_row_level_security_via_key_prefix_and_single_home_path() {
    // covers: Row-level security in Postgres, and refusing a database user that skips it
    let mem = Arc::new(Memory::new());
    let home = home_of(&mem);
    let t1 = sample_tenant(16, "alpha");
    let t2 = sample_tenant(17, "beta");
    let _ = home.put_tenant(&t1, Expect::Absent).expect("alpha");
    let _ = home.put_tenant(&t2, Expect::Absent).expect("beta");

    let k1 = tenant_key(16);
    let k2 = tenant_key(17);
    assert_eq!(&k1[0..8], &TENANT_HOME.to_be_bytes());
    assert_eq!(&k2[0..8], &TENANT_HOME.to_be_bytes());
    assert_ne!(k1, k2);
    assert_eq!(home.resolve_tenant_by_name("alpha"), Ok(t1));
    assert_eq!(home.resolve_tenant_by_name("beta"), Ok(t2));
    assert_eq!(
        home.resolve_tenant_by_name("home"),
        Err(HomeError::TenantNotFound)
    );
    assert_eq!(home.get_tenant(TENANT_LANE), Err(HomeError::TenantNotFound));
    assert_eq!(home.get_tenant(TENANT_HOME), Err(HomeError::TenantNotFound));
    assert_eq!(
        home.get_tenant(TENANT_INSTALLATION),
        Err(HomeError::TenantNotFound)
    );
}

// ---------------------------------------------------------------------------
// groups.json meta 1..=4 vectors and record-17 timeline damaged entries
// ---------------------------------------------------------------------------

#[test]
fn groups_json_right_and_damaged_meta_vectors() {
    let groups = RawJsonParser::parse(GROUPS_JSON);
    let right_hex = find_group(&groups, "right", "what", "`meta`");
    let (tx_lsn, lines) = extract_meta_lines_from_group(right_hex);
    assert_eq!(tx_lsn, Lsn(7));
    assert_eq!(lines.len(), 4);

    let (id1, b1) = &lines[0];
    assert_eq!(*id1, 1);
    let last = decode_meta_last_lsn(b1, tx_lsn).expect("meta 1");
    assert_eq!(last, Lsn(7));
    assert_eq!(encode_meta_last_lsn(last, tx_lsn).expect("enc meta 1"), *b1);

    let (id2, b2) = &lines[1];
    assert_eq!(*id2, 2);
    let timelines = decode_meta_timelines(b2, tx_lsn).expect("meta 2");
    assert_eq!(
        timelines,
        vec![TimelineEntry {
            timeline: 0,
            first: Lsn(1),
            last: None,
            lane: 0,
        }]
    );
    assert_eq!(
        encode_meta_timelines(&timelines, tx_lsn).expect("enc meta 2"),
        *b2
    );

    let (id3, b3) = &lines[2];
    assert_eq!(*id3, 3);
    let keys = decode_meta_tenant_keys(b3).expect("meta 3");
    assert_eq!(
        keys,
        TenantKeys {
            sealing_key_id: [0; 16],
            fingerprint_key_id: [0; 16],
            access_log_key_id: [0; 16],
            question_keys: vec![MonthlyKey {
                month: 684,
                key_id: [1; 16],
            }],
        }
    );
    assert_eq!(encode_meta_tenant_keys(&keys).expect("enc meta 3"), *b3);

    let (id4, b4) = &lines[3];
    assert_eq!(*id4, 4);
    let erasing = decode_meta_erasing(b4).expect("meta 4");
    assert_eq!(
        erasing,
        vec![
            ErasureEntry {
                key_id: [1; 16],
                phase: ErasurePhase::Scrubbing,
            },
            ErasureEntry {
                key_id: [2; 16],
                phase: ErasurePhase::Quiet,
            },
        ]
    );
    assert_eq!(encode_meta_erasing(&erasing).expect("enc meta 4"), *b4);
}

#[test]
fn groups_json_damaged_meta_and_record17_vectors() {
    let groups = RawJsonParser::parse(GROUPS_JSON);
    let bad_closed_hex = find_group(
        &groups,
        "damaged",
        "why",
        "the same closed timeline in `meta`",
    );
    let (bad_lsn, bad_lines) = extract_meta_lines_from_group(bad_closed_hex);
    assert_eq!(bad_lines[0].0, 2);
    assert!(matches!(
        decode_meta_timelines(&bad_lines[0].1, bad_lsn),
        Err(HomeError::InvalidTimeline(_))
    ));

    let future_hex = find_group(
        &groups,
        "damaged",
        "why",
        "a last LSN of a tenant that is still to come",
    );
    let (future_lsn, future_lines) = extract_meta_lines_from_group(future_hex);
    assert_eq!(future_lines[0].0, 1);
    assert_eq!(
        decode_meta_last_lsn(&future_lines[0].1, future_lsn),
        Err(HomeError::InvalidMetaLsn(99))
    );

    let bad_m3_hex = find_group(
        &groups,
        "damaged",
        "why",
        "`meta` 3 with a key ID of 15 bytes",
    );
    let (_, bad_m3_lines) = extract_meta_lines_from_group(bad_m3_hex);
    assert_eq!(bad_m3_lines[0].0, 3);
    assert_eq!(
        decode_meta_tenant_keys(&bad_m3_lines[0].1),
        Err(HomeError::Truncated)
    );

    let bad_m4_phase_hex = find_group(&groups, "damaged", "why", "`meta` 4 with phase 0");
    let (_, bad_m4_phase_lines) = extract_meta_lines_from_group(bad_m4_phase_hex);
    assert_eq!(bad_m4_phase_lines[0].0, 4);
    assert!(matches!(
        decode_meta_erasing(&bad_m4_phase_lines[0].1),
        Err(HomeError::InvalidMetaErasure(_))
    ));

    let bad_m4_len_hex = find_group(
        &groups,
        "damaged",
        "why",
        "`meta` 4 with a key ID of 15 bytes",
    );
    let (_, bad_m4_len_lines) = extract_meta_lines_from_group(bad_m4_len_hex);
    assert_eq!(bad_m4_len_lines[0].0, 4);
    assert_eq!(
        decode_meta_erasing(&bad_m4_len_lines[0].1),
        Err(HomeError::Truncated)
    );

    let bad_m4_order_hex = find_group(&groups, "damaged", "why", "`meta` 4 with keys out of order");
    let (_, bad_m4_order_lines) = extract_meta_lines_from_group(bad_m4_order_hex);
    assert_eq!(bad_m4_order_lines[0].0, 4);
    assert!(matches!(
        decode_meta_erasing(&bad_m4_order_lines[0].1),
        Err(HomeError::InvalidMetaErasure(_))
    ));

    for label in [
        "a tenant without a timeline",
        "a last timeline that is closed",
        "two open timelines",
        "timelines that overlap",
    ] {
        let hex = find_group(&groups, "damaged", "why", label);
        let (lsn, raw) = extract_record17_timelines(hex);
        assert!(
            matches!(
                decode_meta_timelines(&raw, lsn),
                Err(HomeError::InvalidTimeline(_))
            ),
            "expected InvalidTimeline for `{label}`"
        );
    }
}

// ---------------------------------------------------------------------------
// meta 1..=4 edge cases and differential grid
// ---------------------------------------------------------------------------

#[test]
fn meta_last_lsn_bounds_and_wire_errors() {
    assert_eq!(encode_meta_last_lsn(Lsn(1), Lsn(1)), Ok(vec![1]));
    assert_eq!(decode_meta_last_lsn(&[1], Lsn(1)), Ok(Lsn(1)));
    assert_eq!(encode_meta_last_lsn(Lsn(5), Lsn(5)), Ok(varint_bytes(5)));
    assert_eq!(
        encode_meta_last_lsn(Lsn(Lsn::LIMIT - 1), Lsn(Lsn::LIMIT - 1))
            .and_then(|b| decode_meta_last_lsn(&b, Lsn(Lsn::LIMIT - 1))),
        Ok(Lsn(Lsn::LIMIT - 1))
    );

    for bad_tx in [Lsn(0), Lsn(Lsn::LIMIT), Lsn(Lsn::LIMIT + 1)] {
        assert_eq!(
            encode_meta_last_lsn(Lsn(1), bad_tx),
            Err(HomeError::Key(KeyError::BadLsn))
        );
        assert_eq!(
            decode_meta_last_lsn(&[1], bad_tx),
            Err(HomeError::Key(KeyError::BadLsn))
        );
    }
    assert_eq!(
        encode_meta_last_lsn(Lsn(0), Lsn(5)),
        Err(HomeError::InvalidMetaLsn(0))
    );
    assert_eq!(
        decode_meta_last_lsn(&[0], Lsn(5)),
        Err(HomeError::InvalidMetaLsn(0))
    );
    assert_eq!(
        encode_meta_last_lsn(Lsn(6), Lsn(5)),
        Err(HomeError::InvalidMetaLsn(6))
    );
    assert_eq!(
        decode_meta_last_lsn(&[6], Lsn(5)),
        Err(HomeError::InvalidMetaLsn(6))
    );
    assert_eq!(
        decode_meta_last_lsn(&[1, 0], Lsn(5)),
        Err(HomeError::TrailingBytes)
    );
    assert_eq!(
        decode_meta_last_lsn(&[0x81, 0x00], Lsn(5)),
        Err(HomeError::Row(RowError::NonCanonical))
    );
    assert_eq!(
        decode_meta_last_lsn(&[], Lsn(5)),
        Err(HomeError::Row(RowError::Truncated))
    );
}

#[test]
fn meta_timelines_differential_grid_and_wire_errors() {
    let tx_grid = [0, 1, 2, 5, Lsn::LIMIT - 1, Lsn::LIMIT];
    let first_grid = [0, 1, 2, 3, 5, Lsn::LIMIT - 1];
    let last_grid = [
        None,
        Some(0),
        Some(1),
        Some(2),
        Some(5),
        Some(Lsn::LIMIT - 1),
    ];

    for tx_raw in tx_grid {
        let tx = Lsn(tx_raw);
        let tx_ok = (1..Lsn::LIMIT).contains(&tx_raw);
        // Single-entry grid.
        for first_raw in first_grid {
            for last_raw in last_grid {
                let entry = TimelineEntry {
                    timeline: 99,
                    first: Lsn(first_raw),
                    last: last_raw.map(Lsn),
                    lane: 3,
                };
                let want_ok = tx_ok && first_raw >= 1 && first_raw <= tx_raw && last_raw.is_none();
                let res = encode_meta_timelines(&[entry], tx);
                if want_ok {
                    let enc = res.expect("single timeline should encode");
                    assert_eq!(decode_meta_timelines(&enc, tx), Ok(vec![entry]));
                } else if !tx_ok {
                    assert_eq!(res, Err(HomeError::Key(KeyError::BadLsn)));
                } else {
                    assert!(matches!(res, Err(HomeError::InvalidTimeline(_))));
                }
            }
        }
    }
}

#[test]
fn meta_timelines_two_entry_and_wire_errors() {
    let tl = |timeline, first, last: Option<u64>, lane| TimelineEntry {
        timeline,
        first: Lsn(first),
        last: last.map(Lsn),
        lane,
    };
    let two_ok = vec![tl(10, 1, Some(2), 0), tl(0, 3, None, 0)];
    let enc_two = encode_meta_timelines(&two_ok, Lsn(5)).expect("two timelines");
    assert_eq!(decode_meta_timelines(&enc_two, Lsn(5)), Ok(two_ok));

    let bad_two_cases = [
        [tl(1, 1, Some(3), 1), tl(2, 3, None, 2)],
        [tl(1, 1, Some(4), 1), tl(2, 3, None, 2)],
        [tl(1, 3, Some(2), 1), tl(2, 4, None, 2)],
        [tl(1, 1, Some(0), 1), tl(2, 2, None, 2)],
        [tl(1, 1, Some(5), 1), tl(2, 5, None, 2)],
        [tl(1, 1, None, 1), tl(2, 2, None, 2)],
    ];
    for case in bad_two_cases {
        assert!(matches!(
            encode_meta_timelines(&case, Lsn(5)),
            Err(HomeError::InvalidTimeline(_))
        ));
    }

    assert!(matches!(
        encode_meta_timelines(&[], Lsn(5)),
        Err(HomeError::InvalidTimeline(_))
    ));
    assert_eq!(
        decode_meta_timelines(&[], Lsn(5)),
        Err(HomeError::Row(RowError::Truncated))
    );
    assert_eq!(
        decode_meta_timelines(&[0x81, 0x00], Lsn(5)),
        Err(HomeError::Row(RowError::NonCanonical))
    );
    assert!(matches!(
        decode_meta_timelines(&varint_bytes(0), Lsn(5)),
        Err(HomeError::InvalidTimeline(_))
    ));
    let mut forged = varint_bytes(u64::MAX);
    forged.extend_from_slice(&[0; 14]);
    assert_eq!(
        decode_meta_timelines(&forged, Lsn(5)),
        Err(HomeError::Truncated)
    );
    // Truncated fixed slices inside an entry.
    for cut in 1..enc_two.len() {
        let res = decode_meta_timelines(&enc_two[..cut], Lsn(5));
        assert!(
            matches!(
                res,
                Err(HomeError::Truncated | HomeError::Row(RowError::Truncated))
            ),
            "cut {cut} unexpectedly returned {res:?}"
        );
    }
    let mut trailing = enc_two;
    trailing.push(0);
    assert_eq!(
        decode_meta_timelines(&trailing, Lsn(5)),
        Err(HomeError::TrailingBytes)
    );

    // Multi-byte varint exhaustion inside entry 0 leaves entry 1 short at take_u64_le.
    let mut entry1_short = varint_bytes(2);
    entry1_short.extend_from_slice(&1_u64.to_le_bytes());
    entry1_short.extend_from_slice(&varint_bytes(1 << 60));
    entry1_short.extend_from_slice(&varint_bytes(1 << 60));
    entry1_short.extend_from_slice(&1_u32.to_le_bytes());
    assert_eq!(
        decode_meta_timelines(&entry1_short, Lsn(Lsn::LIMIT - 1)),
        Err(HomeError::Truncated)
    );

    // Truncated varint/lane fields after passing MIN_TIMELINE_BYTES = 14.
    let mut trunc_first = varint_bytes(1);
    trunc_first.extend_from_slice(&1_u64.to_le_bytes());
    trunc_first.extend_from_slice(&[0x80; 6]);
    assert_eq!(
        decode_meta_timelines(&trunc_first, Lsn(5)),
        Err(HomeError::Row(RowError::Truncated))
    );

    let mut trunc_last = varint_bytes(1);
    trunc_last.extend_from_slice(&1_u64.to_le_bytes());
    trunc_last.extend_from_slice(&varint_bytes(1));
    trunc_last.extend_from_slice(&[0x80; 5]);
    assert_eq!(
        decode_meta_timelines(&trunc_last, Lsn(5)),
        Err(HomeError::Row(RowError::Truncated))
    );

    let mut trunc_lane = varint_bytes(1);
    trunc_lane.extend_from_slice(&1_u64.to_le_bytes());
    trunc_lane.extend_from_slice(&varint_bytes(1 << 20));
    trunc_lane.extend_from_slice(&varint_bytes(0));
    trunc_lane.extend_from_slice(&[0; 2]);
    assert_eq!(
        decode_meta_timelines(&trunc_lane, Lsn(1 << 21)),
        Err(HomeError::Truncated)
    );
}

#[test]
fn meta_tenant_keys_and_erasing_edge_cases() {
    let empty_keys = TenantKeys {
        sealing_key_id: [0; 16],
        fingerprint_key_id: [0x11; 16],
        access_log_key_id: [0x22; 16],
        question_keys: Vec::new(),
    };
    let enc = encode_meta_tenant_keys(&empty_keys).expect("empty keys");
    assert_eq!(decode_meta_tenant_keys(&enc), Ok(empty_keys));

    let edge_keys = TenantKeys {
        sealing_key_id: [0; 16],
        fingerprint_key_id: [0; 16],
        access_log_key_id: [0; 16],
        question_keys: vec![
            MonthlyKey {
                month: 0,
                key_id: [0; 16],
            },
            MonthlyKey {
                month: u64::MAX,
                key_id: [0xFF; 16],
            },
        ],
    };
    let enc_edge = encode_meta_tenant_keys(&edge_keys).expect("edge keys");
    assert_eq!(decode_meta_tenant_keys(&enc_edge), Ok(edge_keys));

    for bad_months in [[5_u64, 5], [5, 4]] {
        let bad = TenantKeys {
            sealing_key_id: [0; 16],
            fingerprint_key_id: [0; 16],
            access_log_key_id: [0; 16],
            question_keys: vec![
                MonthlyKey {
                    month: bad_months[0],
                    key_id: [1; 16],
                },
                MonthlyKey {
                    month: bad_months[1],
                    key_id: [2; 16],
                },
            ],
        };
        assert!(matches!(
            encode_meta_tenant_keys(&bad),
            Err(HomeError::InvalidMetaKeys(_))
        ));
    }

    assert_eq!(decode_meta_tenant_keys(&[0; 15]), Err(HomeError::Truncated));
    assert_eq!(decode_meta_tenant_keys(&[0; 31]), Err(HomeError::Truncated));
    assert_eq!(decode_meta_tenant_keys(&[0; 47]), Err(HomeError::Truncated));
    let mut forged_m3 = vec![0; 48];
    forged_m3.extend_from_slice(&varint_bytes(u64::MAX));
    forged_m3.extend_from_slice(&[0; 17]);
    assert_eq!(
        decode_meta_tenant_keys(&forged_m3),
        Err(HomeError::Truncated)
    );

    // Truncated month varint and key_id after passing MIN_MONTHLY_KEY_BYTES = 17.
    let mut trunc_month_m3 = vec![0; 48];
    trunc_month_m3.extend_from_slice(&varint_bytes(2));
    let max_month = varint_bytes(u64::MAX);
    let entry0_len = max_month.len() + 16;
    trunc_month_m3.extend_from_slice(&max_month);
    trunc_month_m3.extend_from_slice(&[1; 16]);
    trunc_month_m3.resize(trunc_month_m3.len() + (34 - entry0_len), 0x80);
    assert_eq!(
        decode_meta_tenant_keys(&trunc_month_m3),
        Err(HomeError::Row(RowError::Truncated))
    );

    let mut trunc_key_id_m3 = vec![0; 48];
    trunc_key_id_m3.extend_from_slice(&varint_bytes(1));
    trunc_key_id_m3.extend_from_slice(&varint_bytes(1 << 20));
    trunc_key_id_m3.extend_from_slice(&[2; 14]);
    assert_eq!(
        decode_meta_tenant_keys(&trunc_key_id_m3),
        Err(HomeError::Truncated)
    );

    // Well-formed wire bytes with non-ascending months fail validate_monthly_keys.
    let mut unsorted_m3 = vec![0; 48];
    unsorted_m3.extend_from_slice(&varint_bytes(2));
    unsorted_m3.extend_from_slice(&varint_bytes(5));
    unsorted_m3.extend_from_slice(&[1; 16]);
    unsorted_m3.extend_from_slice(&varint_bytes(5));
    unsorted_m3.extend_from_slice(&[2; 16]);
    assert!(matches!(
        decode_meta_tenant_keys(&unsorted_m3),
        Err(HomeError::InvalidMetaKeys(_))
    ));

    let mut trailing_m3 = enc_edge;
    trailing_m3.push(0);
    assert_eq!(
        decode_meta_tenant_keys(&trailing_m3),
        Err(HomeError::TrailingBytes)
    );
    let mut bad_varint_m3 = vec![0; 48];
    bad_varint_m3.extend_from_slice(&[0x81, 0x00]);
    assert_eq!(
        decode_meta_tenant_keys(&bad_varint_m3),
        Err(HomeError::Row(RowError::NonCanonical))
    );
}

#[test]
fn meta_erasing_edge_cases() {
    // meta 4
    let empty_erasing: Vec<ErasureEntry> = Vec::new();
    let enc_e = encode_meta_erasing(&empty_erasing).expect("empty erasing");
    assert_eq!(decode_meta_erasing(&enc_e), Ok(empty_erasing));

    let zero_erasing = vec![
        ErasureEntry {
            key_id: [0; 16],
            phase: ErasurePhase::Scrubbing,
        },
        ErasureEntry {
            key_id: [0xFF; 16],
            phase: ErasurePhase::Quiet,
        },
    ];
    let enc_z = encode_meta_erasing(&zero_erasing).expect("zero erasing");
    assert_eq!(decode_meta_erasing(&enc_z), Ok(zero_erasing));

    for bad_pair in [([1_u8; 16], [1_u8; 16]), ([2; 16], [1; 16])] {
        let bad = vec![
            ErasureEntry {
                key_id: bad_pair.0,
                phase: ErasurePhase::Scrubbing,
            },
            ErasureEntry {
                key_id: bad_pair.1,
                phase: ErasurePhase::Quiet,
            },
        ];
        assert!(matches!(
            encode_meta_erasing(&bad),
            Err(HomeError::InvalidMetaErasure(_))
        ));
    }

    let mut phase3 = varint_bytes(1);
    phase3.extend_from_slice(&[1; 16]);
    phase3.push(3);
    assert!(matches!(
        decode_meta_erasing(&phase3),
        Err(HomeError::InvalidMetaErasure(_))
    ));
    let mut forged_m4 = varint_bytes(u64::MAX);
    forged_m4.extend_from_slice(&[0; 17]);
    assert_eq!(decode_meta_erasing(&forged_m4), Err(HomeError::Truncated));
    let mut trailing_m4 = enc_z;
    trailing_m4.push(0);
    assert_eq!(
        decode_meta_erasing(&trailing_m4),
        Err(HomeError::TrailingBytes)
    );
    assert_eq!(
        decode_meta_erasing(&[0x81, 0x00]),
        Err(HomeError::Row(RowError::NonCanonical))
    );
}

// ---------------------------------------------------------------------------
// NumberKind allocation and TABLE_NUMBER_RANGE checks
// ---------------------------------------------------------------------------

#[test]
fn allocate_number_across_all_ten_kinds_and_exhaustion() {
    for kind in ALL_NUMBER_KINDS {
        let mem = Arc::new(Memory::new());
        let home = home_of(&mem);
        let first = first_number(kind);
        let max = max_number(kind);
        let exhausted = max + 1;

        assert_eq!(home.allocate_number(kind), Ok(first));
        assert_eq!(home.allocate_number(kind), Ok(first + 1));

        let key = number_range_key(kind);
        let _ = write_raw_part(&mem, key.clone(), 5, vec![plain_col(1, varint_bytes(max))]);
        assert_eq!(home.allocate_number(kind), Ok(max));
        let stored = mem
            .view()
            .expect("view")
            .get(Table::Row, &key)
            .expect("get")
            .expect("exists");
        assert_eq!(
            stored.contents,
            single_col_part_bytes(6, varint_bytes(exhausted))
        );

        let next_before = mem.next();
        assert_eq!(
            home.allocate_number(kind),
            Err(HomeError::RangeExhausted(kind))
        );
        assert_eq!(mem.next(), next_before, "exhausted range must not write");
    }
}

#[test]
fn allocate_number_rejects_corrupt_ranges_and_bad_lsn() {
    let mem = Memory::new();
    let view = mem.view().expect("view");
    assert_eq!(
        allocate_number_changes(&*view, NumberKind::Table, Lsn(0)),
        Err(HomeError::Key(KeyError::BadLsn))
    );
    assert_eq!(
        allocate_number_changes(&*view, NumberKind::Table, Lsn(Lsn::LIMIT)),
        Err(HomeError::Key(KeyError::BadLsn))
    );

    let kind = NumberKind::Table;
    let key = number_range_key(kind);
    let first_bytes = varint_bytes(first_number(kind));
    let mut bad_values: Vec<(Kind, Vec<u8>)> = vec![
        (Kind::Absent, Vec::new()),
        (Kind::Inherited, Vec::new()),
        (Kind::Added, Vec::new()),
        (
            Kind::Ordinary,
            single_col_part_bytes(1, varint_bytes(first_number(kind) - 1)),
        ),
        (
            Kind::Ordinary,
            single_col_part_bytes(1, varint_bytes(max_number(kind) + 2)),
        ),
        (
            Kind::Ordinary,
            single_col_part_bytes(u64::MAX, first_bytes.clone()),
        ),
        (
            Kind::Ordinary,
            single_col_part_bytes(1, [first_bytes.clone(), vec![0]].concat()),
        ),
        (Kind::Ordinary, single_col_part_bytes(1, vec![0x80])),
        (Kind::Ordinary, vec![0x00]),
        (Kind::Ordinary, vec![0xFF, 0xFF]),
    ];
    for cols in bad_single_col_shapes(&first_bytes) {
        bad_values.push((
            Kind::Ordinary,
            encode_row_part(
                0,
                &RowPart {
                    version: Some(1),
                    columns: cols,
                },
            )
            .expect("bad col part"),
        ));
    }
    bad_values.push((
        Kind::Ordinary,
        encode_row_part(
            0,
            &RowPart {
                version: Some(1),
                columns: vec![RawColumn {
                    id: 1,
                    flag: ColumnFlag::Reserved(6),
                    bytes: vec![1],
                }],
            },
        )
        .expect("reserved"),
    ));

    for (raw_kind, contents) in bad_values {
        let store = Arc::new(Memory::new());
        let _ = write_raw(&store, Table::Row, key.clone(), raw_kind, contents);
        let home = Home::new(store);
        assert_eq!(
            home.allocate_number(kind),
            Err(HomeError::InvalidNumberRange(kind))
        );
    }
}

// ---------------------------------------------------------------------------
// Schema validation, wire codec, and fill_missing_defaults
// ---------------------------------------------------------------------------

fn all_types_schema() -> Schema {
    let cell = |ty, val| encode_cell(ty, &val).expect("cell");
    let dec0_ty = ColumnType::Scalar(ScalarType::Decimal { scale: 0 });
    let dec38_ty = ColumnType::Scalar(ScalarType::Decimal { scale: 38 });
    let dec0 = cell(
        dec0_ty,
        CellValue::Decimal(Decimal::new(42, 0).expect("dec0")),
    );
    let dec38 = cell(
        dec38_ty,
        CellValue::Decimal(Decimal::new(12345, 38).expect("dec38")),
    );
    let json_b = cell(ColumnType::Json, CellValue::Json(JsonValue::Bool(true)));
    let arr_ty = ColumnType::Array(ScalarType::Int);
    let arr_b = cell(
        arr_ty,
        CellValue::Array(vec![Some(CellValue::Int(7)), None]),
    );
    let cols = vec![
        col_def(1, "k_int", ColumnType::Scalar(ScalarType::Int)),
        col_def(2, "k_date", ColumnType::Scalar(ScalarType::Date)),
        col_def(3, "k_time", ColumnType::Scalar(ScalarType::Time)),
        col_def(4, "k_dec0", dec0_ty),
        col_def(5, "k_dec38", dec38_ty),
        col_def(6, "k_uuid", ColumnType::Scalar(ScalarType::Uuid)),
        col_def(7, "k_text", ColumnType::Scalar(ScalarType::Text)),
        col_def(8, "v_bool", ColumnType::Scalar(ScalarType::Bool)),
        col_def(9, "v_float", ColumnType::Scalar(ScalarType::Float)),
        col_def(10, "v_bytes", ColumnType::Scalar(ScalarType::Bytes)),
        def_col_def(11, "v_arr", arr_ty, arr_b),
        col_def(
            12,
            "v_arr_dec",
            ColumnType::Array(ScalarType::Decimal { scale: 38 }),
        ),
        def_col_def(13, "v_json", ColumnType::Json, json_b),
        ColumnDef {
            number: 14,
            name: "personal_only".to_owned(),
            ty: ColumnType::Scalar(ScalarType::Text),
            optional: false,
            sealed: false,
            personal: true,
            default_bytes: None,
        },
        opt_col_def(15, "opt_default", dec0_ty, Some(dec0)),
        opt_col_def(16, "opt_fk", dec38_ty, Some(dec38)),
        // Non-NFC, control chars, spaces, and >255 bytes are allowed in schema names.
        col_def(
            17,
            &format!(" cafe\u{0301}\n{} ", "x".repeat(260)),
            ColumnType::Scalar(ScalarType::Text),
        ),
    ];
    Schema {
        version: 1,
        tables: vec![
            TableDef {
                number: USER_TABLE_START,
                name: "shared_target".to_owned(),
                shared: true,
                row_key_columns: vec![1],
                columns: vec![col_def(1, "id", dec38_ty)],
                indexes: vec![IndexDef {
                    number: 7,
                    name: "same_name".to_owned(),
                    unique: true,
                    columns: vec![1],
                }],
                links: vec![LinkDef {
                    number: 7, // index and link may share the same number
                    name: "self_shared".to_owned(),
                    target_table: USER_TABLE_START,
                    source_columns: vec![1],
                }],
            },
            TableDef {
                number: USER_TABLE_START + 1,
                name: "all_types".to_owned(),
                shared: false,
                row_key_columns: vec![1, 2, 3, 4, 5, 6, 7],
                columns: cols,
                indexes: vec![IndexDef {
                    number: 8,
                    name: "same_name".to_owned(),
                    unique: false,
                    columns: vec![8, 9, 10],
                }],
                links: vec![LinkDef {
                    number: 8,
                    name: "self_shared".to_owned(),
                    target_table: USER_TABLE_START,
                    source_columns: vec![16], // optional FK to shared target allowed
                }],
            },
        ],
    }
}

#[test]
fn schema_round_trip_all_types_and_rules() {
    let schema = all_types_schema();

    validate_schema(&schema).expect("valid schema");
    let encoded = encode_schema(&schema).expect("encode schema");
    assert_eq!(decode_schema(&encoded), Ok(schema));

    for cut in 0..encoded.len() {
        let res = decode_schema(&encoded[..cut]);
        assert!(
            matches!(
                res,
                Err(HomeError::Truncated | HomeError::Row(RowError::Truncated))
            ),
            "cut {cut} returned {res:?}"
        );
    }
    let mut trailing = encoded;
    trailing.push(0);
    assert_eq!(decode_schema(&trailing), Err(HomeError::TrailingBytes));
}

#[test]
fn schema_validation_rejects_table_and_column_errors() {
    let assert_bad = assert_bad_schema;

    // Version 0
    assert_bad(&minimal_schema(0), "version 0");

    // Table number bounds and order
    let mut s = minimal_schema(1);
    s.tables[0].number = USER_TABLE_START - 1;
    assert_bad(&s, "table below USER_TABLE_START");

    let mut s = minimal_schema(1);
    s.tables[0].number = CUSTOMER_NUMBER_START;
    assert_bad(&s, "table at CUSTOMER_NUMBER_START");

    let mut s = minimal_schema(1);
    let mut t2 = s.tables[0].clone();
    t2.name = "other".to_owned();
    t2.indexes.clear();
    s.tables.push(t2);
    assert_bad(&s, "duplicate/unsorted table number");

    let mut s = minimal_schema(1);
    s.tables[0].name = String::new();
    assert_bad(&s, "empty table name");

    let mut s = minimal_schema(1);
    let mut t2 = s.tables[0].clone();
    t2.number = USER_TABLE_START + 1;
    t2.indexes.clear();
    s.tables.push(t2);
    assert_bad(&s, "duplicate table name");

    // Columns empty, zero, unsorted, duplicate name, invalid default, scale 39
    let mut s = minimal_schema(1);
    s.tables[0].columns.clear();
    assert_bad(&s, "empty columns");

    let mut s = minimal_schema(1);
    s.tables[0].columns[0].number = 0;
    s.tables[0].row_key_columns = vec![0];
    assert_bad(&s, "column number 0");

    let mut s = minimal_schema(1);
    s.tables[0].columns.swap(0, 1);
    assert_bad(&s, "unsorted columns");

    let mut s = minimal_schema(1);
    s.tables[0].columns[1].name = String::new();
    assert_bad(&s, "empty column name");

    let mut s = minimal_schema(1);
    s.tables[0].columns[1].name = "id".to_owned();
    assert_bad(&s, "duplicate column name");

    for ty in [
        ColumnType::Scalar(ScalarType::Decimal { scale: 39 }),
        ColumnType::Array(ScalarType::Decimal { scale: 39 }),
    ] {
        let mut s = minimal_schema(1);
        s.tables[0].columns[1].ty = ty;
        assert_bad(&s, "decimal scale 39");
    }

    for (sealed, personal) in [(true, false), (false, true)] {
        let mut s = minimal_schema(1);
        s.tables[0].columns[1].sealed = sealed;
        s.tables[0].columns[1].personal = personal;
        s.tables[0].columns[1].default_bytes = Some(b"ok".to_vec());
        assert_bad(&s, "default on sealed/personal");
    }

    for bad_default in [
        vec![0xFF],
        b"cafe\xcc\x81".to_vec(), // non-NFC
    ] {
        let mut s = minimal_schema(1);
        s.tables[0].columns[1].default_bytes = Some(bad_default);
        assert_bad(&s, "bad text default");
    }

    let mut s = minimal_schema(1);
    s.tables[0].columns[1].ty = ColumnType::Scalar(ScalarType::Decimal { scale: 2 });
    s.tables[0].columns[1].default_bytes = Some(vec![0; 17]);
    assert_bad(&s, "bad decimal default");

    let mut s = minimal_schema(1);
    s.tables[0].columns[1].ty = ColumnType::Json;
    s.tables[0].columns[1].default_bytes = Some(vec![9]);
    assert_bad(&s, "bad json default");
}

#[test]
fn schema_validation_rejects_row_key_errors() {
    let assert_bad = assert_bad_schema;
    // Row key checks
    let mut s = minimal_schema(1);
    s.tables[0].row_key_columns.clear();
    assert_bad(&s, "empty row_key_columns");

    let mut s = minimal_schema(1);
    s.tables[0].row_key_columns = vec![1, 1];
    assert_bad(&s, "duplicate row_key_columns");

    let mut s = minimal_schema(1);
    s.tables[0].row_key_columns = vec![99];
    assert_bad(&s, "missing row_key_columns");

    for (opt, sealed, personal) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut s = minimal_schema(1);
        s.tables[0].columns[0].optional = opt;
        s.tables[0].columns[0].sealed = sealed;
        s.tables[0].columns[0].personal = personal;
        assert_bad(&s, "optional/sealed/personal in row key");
    }

    for bad_ty in [
        ColumnType::Scalar(ScalarType::Bool),
        ColumnType::Scalar(ScalarType::Float),
        ColumnType::Scalar(ScalarType::Bytes),
        ColumnType::Array(ScalarType::Int),
        ColumnType::Json,
    ] {
        let mut s = minimal_schema(1);
        s.tables[0].columns[0].ty = bad_ty;
        assert_bad(&s, "disallowed row key type");
    }
}

#[test]
fn schema_validation_rejects_index_errors() {
    let assert_bad = assert_bad_schema;
    // Index checks
    let mut s = minimal_schema(1);
    s.tables[0].indexes[0].number = 0;
    assert_bad(&s, "index number 0");

    let mut s = minimal_schema(1);
    s.tables[0].indexes[0].number = CUSTOMER_NUMBER_START;
    assert_bad(&s, "index at CUSTOMER_NUMBER_START");

    let mut s = minimal_schema(1);
    s.tables[0].indexes.push(IndexDef {
        number: 1,
        name: "other".to_owned(),
        unique: false,
        columns: vec![1],
    });
    assert_bad_schema_contains(
        &s,
        "strictly ascending",
        "unsorted/dup index number in table",
    );

    let mut s = minimal_schema(1);
    s.tables[0].indexes[0].name = String::new();
    assert_bad(&s, "empty index name");

    let mut s = minimal_schema(1);
    s.tables[0].indexes.push(IndexDef {
        number: 2,
        name: "by_title".to_owned(),
        unique: false,
        columns: vec![1],
    });
    assert_bad(&s, "dup index name in table");

    let mut s = minimal_schema(1);
    s.tables[0].indexes[0].columns.clear();
    assert_bad(&s, "empty index columns");

    let mut s = minimal_schema(1);
    s.tables[0].indexes[0].columns = vec![1, 1];
    assert_bad(&s, "dup index columns");

    let mut s = minimal_schema(1);
    s.tables[0].indexes[0].columns = vec![99];
    assert_bad(&s, "missing index column");

    for bad_ty in [ColumnType::Json, ColumnType::Array(ScalarType::Text)] {
        let mut s = minimal_schema(1);
        s.tables[0].columns[1].ty = bad_ty;
        assert_bad(&s, "non-scalar index column");
    }

    // Global index number uniqueness across tables
    let mut s = minimal_schema(1);
    let mut t2 = s.tables[0].clone();
    t2.number = USER_TABLE_START + 1;
    t2.name = "items2".to_owned();
    t2.indexes[0].name = "other".to_owned();
    s.tables.push(t2);
    assert_bad(&s, "global duplicate index number");
}

fn two_table_with_link(link: LinkDef, shared_src: bool, shared_dst: bool) -> Schema {
    let dec2 = ColumnType::Scalar(ScalarType::Decimal { scale: 2 });
    Schema {
        version: 1,
        tables: vec![
            TableDef {
                number: USER_TABLE_START,
                name: "dst".to_owned(),
                shared: shared_dst,
                row_key_columns: vec![1],
                columns: vec![col_def(1, "id", dec2)],
                indexes: Vec::new(),
                links: Vec::new(),
            },
            TableDef {
                number: USER_TABLE_START + 1,
                name: "src".to_owned(),
                shared: shared_src,
                row_key_columns: vec![1],
                columns: vec![
                    col_def(1, "id", ColumnType::Scalar(ScalarType::Int)),
                    col_def(2, "fk", dec2),
                ],
                indexes: Vec::new(),
                links: vec![link],
            },
        ],
    }
}

#[test]
fn schema_validation_rejects_link_errors() {
    let assert_bad = assert_bad_schema;
    let good_link = LinkDef {
        number: 1,
        name: "to_dst".to_owned(),
        target_table: USER_TABLE_START,
        source_columns: vec![2],
    };

    let mut l = good_link.clone();
    l.number = 0;
    assert_bad(&two_table_with_link(l, false, false), "link number 0");

    let mut l = good_link.clone();
    l.number = CUSTOMER_NUMBER_START;
    assert_bad(
        &two_table_with_link(l, false, false),
        "link at CUSTOMER_NUMBER_START",
    );

    let mut l = good_link.clone();
    l.name = String::new();
    assert_bad(&two_table_with_link(l, false, false), "empty link name");

    let mut l = good_link.clone();
    l.target_table = USER_TABLE_START + 99;
    assert_bad(
        &two_table_with_link(l, false, false),
        "missing target table",
    );

    let mut l = good_link.clone();
    l.source_columns.clear();
    assert_bad(
        &two_table_with_link(l, false, false),
        "empty source_columns",
    );

    let mut l = good_link.clone();
    l.source_columns = vec![2, 2];
    assert_bad(&two_table_with_link(l, false, false), "dup source_columns");

    let mut l = good_link.clone();
    l.source_columns = vec![99];
    assert_bad(&two_table_with_link(l, false, false), "missing source col");

    let mut l = good_link.clone();
    l.source_columns = vec![1, 2];
    assert_bad(&two_table_with_link(l, false, false), "link len mismatch");

    let mut s = two_table_with_link(good_link.clone(), false, false);
    s.tables[1].columns[1].ty = ColumnType::Scalar(ScalarType::Decimal { scale: 3 });
    assert_bad(&s, "link decimal scale mismatch");

    let mut s = two_table_with_link(good_link.clone(), false, false);
    s.tables[1].columns[1].sealed = true;
    assert_bad(&s, "link source sealed");

    let mut s = two_table_with_link(good_link.clone(), false, false);
    s.tables[1].columns[1].personal = true;
    assert_bad(&s, "link source personal");

    assert_bad(
        &two_table_with_link(good_link.clone(), true, false),
        "shared to non-shared link",
    );

    let mut s = two_table_with_link(good_link.clone(), false, true);
    validate_schema(&s).expect("non-shared to shared link allowed");
    s.tables[1].links.push(LinkDef {
        number: 1,
        name: "other".to_owned(),
        target_table: USER_TABLE_START,
        source_columns: vec![2],
    });
    assert_bad_schema_contains(
        &s,
        "strictly ascending",
        "unsorted/dup link number in table",
    );

    let mut s = two_table_with_link(good_link.clone(), false, true);
    s.tables[1].links.push(LinkDef {
        number: 2,
        name: "to_dst".to_owned(),
        target_table: USER_TABLE_START,
        source_columns: vec![2],
    });
    assert_bad(&s, "dup link name in table");

    let mut s = two_table_with_link(good_link.clone(), false, true);
    s.tables[0].links.push(LinkDef {
        source_columns: vec![1],
        ..good_link
    });
    assert_bad(&s, "global duplicate link number");
}

#[test]
fn schema_wire_errors_and_preallocation_bounds() {
    // 1. All ScalarType wire tags round-trip cleanly.
    for (i, st) in ALL_SCALAR_TYPES.iter().enumerate() {
        let mut s = minimal_schema(1);
        s.tables[0].columns[1].ty = ColumnType::Scalar(*st);
        s.tables[0].indexes.clear();
        let enc = encode_schema(&s).expect("encode scalar");
        let dec = decode_schema(&enc).expect("decode scalar");
        assert_eq!(
            dec.tables[0].columns[1].ty,
            ColumnType::Scalar(*st),
            "idx {i}"
        );
    }

    // 2. Forged huge counts across all 6 vector fields.
    let mut forged_tables = valid_schema_prefix_for_huge_count();
    forged_tables.extend_from_slice(&varint_bytes(u64::MAX));
    forged_tables.extend_from_slice(&[0; 22]);
    assert_eq!(decode_schema(&forged_tables), Err(HomeError::Truncated));

    let mut base_tbl = valid_schema_prefix_for_huge_count();
    base_tbl.push(1);
    put_u32_le(USER_TABLE_START, &mut base_tbl);
    put_bytes(b"t", &mut base_tbl);
    base_tbl.push(0);

    let mut forged_rk = base_tbl.clone();
    forged_rk.extend_from_slice(&varint_bytes(u64::MAX));
    forged_rk.extend_from_slice(&[0; 2]);
    assert_eq!(decode_schema(&forged_rk), Err(HomeError::Truncated));

    let mut with_rk = base_tbl;
    with_rk.push(1);
    put_u16_le(1, &mut with_rk);

    let mut forged_cols = with_rk.clone();
    forged_cols.extend_from_slice(&varint_bytes(u64::MAX));
    forged_cols.extend_from_slice(&[0; 9]);
    assert_eq!(decode_schema(&forged_cols), Err(HomeError::Truncated));

    // L4 (R3): 10 empty 8-byte ColumnDefs (80 bytes total; 80 / 9 = 8 < 10) -> Truncated.
    let mut ten_empty_cols = with_rk.clone();
    ten_empty_cols.push(10);
    for n in 1..=10_u16 {
        put_u16_le(n, &mut ten_empty_cols);
        ten_empty_cols.extend_from_slice(&[0, 2, 0, 0, 0, 0]);
    }
    assert_eq!(decode_schema(&ten_empty_cols), Err(HomeError::Truncated));

    let mut with_col = with_rk;
    with_col.push(1);
    put_u16_le(1, &mut with_col);
    put_bytes(b"id", &mut with_col);
    with_col.extend_from_slice(&[0, 2, 0, 0, 0, 0]); // Scalar(Int)

    let mut forged_idx = with_col.clone();
    forged_idx.extend_from_slice(&varint_bytes(u64::MAX));
    forged_idx.extend_from_slice(&[0; 10]);
    assert_eq!(decode_schema(&forged_idx), Err(HomeError::Truncated));

    let mut forged_idx_cols = with_col.clone();
    forged_idx_cols.push(1);
    put_u32_le(1, &mut forged_idx_cols);
    put_bytes(b"ix", &mut forged_idx_cols);
    forged_idx_cols.push(0);
    forged_idx_cols.extend_from_slice(&varint_bytes(u64::MAX));
    forged_idx_cols.extend_from_slice(&[0; 2]);
    assert_eq!(decode_schema(&forged_idx_cols), Err(HomeError::Truncated));

    let mut with_no_idx = with_col.clone();
    with_no_idx.push(0);

    let mut forged_links = with_no_idx.clone();
    forged_links.extend_from_slice(&varint_bytes(u64::MAX));
    forged_links.extend_from_slice(&[0; 13]);
    assert_eq!(decode_schema(&forged_links), Err(HomeError::Truncated));

    let mut forged_link_cols = with_no_idx.clone();
    forged_link_cols.push(1);
    put_u32_le(1, &mut forged_link_cols);
    put_bytes(b"lk", &mut forged_link_cols);
    put_u32_le(USER_TABLE_START, &mut forged_link_cols);
    forged_link_cols.extend_from_slice(&varint_bytes(u64::MAX));
    forged_link_cols.extend_from_slice(&[0; 2]);
    assert_eq!(decode_schema(&forged_link_cols), Err(HomeError::Truncated));

    // Entry 0 consumes the MIN_INDEX_BYTES/MIN_LINK_BYTES budget, truncating entry 1's number.
    let mut idx1_short = with_col;
    idx1_short.push(2);
    put_u32_le(1, &mut idx1_short);
    put_bytes(&[b'a'; 14], &mut idx1_short);
    idx1_short.push(0);
    idx1_short.push(1);
    put_u16_le(1, &mut idx1_short);
    assert_eq!(decode_schema(&idx1_short), Err(HomeError::Truncated));

    let mut link1_short = with_no_idx;
    link1_short.push(2);
    put_u32_le(1, &mut link1_short);
    put_bytes(&[b'l'; 14], &mut link1_short);
    put_u32_le(USER_TABLE_START, &mut link1_short);
    link1_short.push(1);
    put_u16_le(1, &mut link1_short);
    assert_eq!(decode_schema(&link1_short), Err(HomeError::Truncated));

    // Well-formed wire schema with version 0 fails validate_schema.
    assert!(matches!(
        decode_schema(&[0, 0]),
        Err(HomeError::InvalidSchema(_))
    ));
}

#[test]
fn schema_wire_rejects_invalid_tags() {
    // Invalid UTF-8, bool byte 2, Option tag 2, ColumnType tag 3, ScalarType tag 0/10, scale 39.
    let mut bad_utf8 = valid_schema_prefix_for_huge_count();
    bad_utf8.push(1);
    put_u32_le(USER_TABLE_START, &mut bad_utf8);
    put_bytes(&[0xFF], &mut bad_utf8);
    bad_utf8.push(0);
    assert_eq!(decode_schema(&bad_utf8), Err(HomeError::Truncated));

    let mut bad_utf8_padded = bad_utf8;
    bad_utf8_padded.resize(bad_utf8_padded.len() + 22, 0);
    assert!(matches!(
        decode_schema(&bad_utf8_padded),
        Err(HomeError::InvalidSchema(_))
    ));

    let mut bad_bool = valid_schema_prefix_for_huge_count();
    bad_bool.push(1);
    put_u32_le(USER_TABLE_START, &mut bad_bool);
    put_bytes(b"t", &mut bad_bool);
    bad_bool.push(2);
    assert_eq!(decode_schema(&bad_bool), Err(HomeError::Truncated));

    let mut bad_bool_padded = bad_bool;
    bad_bool_padded.resize(bad_bool_padded.len() + 22, 0);
    assert!(matches!(
        decode_schema(&bad_bool_padded),
        Err(HomeError::InvalidSchema(_))
    ));

    for (ty_tag, scalar_tag, opt_tag) in [(3_u8, 2_u8, 0_u8), (0, 0, 0), (0, 10, 0), (0, 2, 2)] {
        let mut buf = valid_schema_prefix_for_huge_count();
        buf.push(1);
        put_u32_le(USER_TABLE_START, &mut buf);
        put_bytes(b"t", &mut buf);
        buf.push(0);
        buf.push(1);
        put_u16_le(1, &mut buf);
        buf.push(1);
        put_u16_le(1, &mut buf);
        put_bytes(b"id", &mut buf);
        buf.push(ty_tag);
        if ty_tag < 2 {
            buf.push(scalar_tag);
        }
        buf.extend_from_slice(&[0, 0, 0, opt_tag]);
        buf.extend_from_slice(&[0, 0]);
        assert!(matches!(
            decode_schema(&buf),
            Err(HomeError::InvalidSchema(_))
        ));
    }

    let mut bad_scale = valid_schema_prefix_for_huge_count();
    bad_scale.push(1);
    put_u32_le(USER_TABLE_START, &mut bad_scale);
    put_bytes(b"t", &mut bad_scale);
    bad_scale.extend_from_slice(&[0, 1, 1, 0, 1, 1, 0]);
    put_bytes(b"d", &mut bad_scale);
    bad_scale.extend_from_slice(&[0, 6, 39, 0, 0, 0, 0, 0, 0]);
    assert!(matches!(
        decode_schema(&bad_scale),
        Err(HomeError::InvalidSchema(_))
    ));
}

fn defaults_table(text_default: Vec<u8>, opt_default: Vec<u8>) -> TableDef {
    TableDef {
        number: USER_TABLE_START,
        name: "t".to_owned(),
        shared: false,
        row_key_columns: vec![1],
        columns: vec![
            col_def(1, "id", ColumnType::Scalar(ScalarType::Int)),
            def_col_def(
                2,
                "def_req",
                ColumnType::Scalar(ScalarType::Text),
                text_default.clone(),
            ),
            opt_col_def(
                3,
                "keep_empty",
                ColumnType::Scalar(ScalarType::Int),
                Some(opt_default.clone()),
            ),
            def_col_def(
                4,
                "keep_erased",
                ColumnType::Scalar(ScalarType::Text),
                text_default.clone(),
            ),
            def_col_def(
                5,
                "keep_sealed",
                ColumnType::Scalar(ScalarType::Text),
                text_default.clone(),
            ),
            def_col_def(
                6,
                "keep_sealed_list",
                ColumnType::Scalar(ScalarType::Text),
                text_default.clone(),
            ),
            def_col_def(
                7,
                "keep_elsewhere",
                ColumnType::Scalar(ScalarType::Text),
                text_default.clone(),
            ),
            def_col_def(
                8,
                "keep_reserved",
                ColumnType::Scalar(ScalarType::Text),
                text_default,
            ),
            opt_col_def(9, "opt_none", ColumnType::Scalar(ScalarType::Text), None),
            opt_col_def(
                10,
                "opt_def_absent",
                ColumnType::Scalar(ScalarType::Int),
                Some(opt_default),
            ),
        ],
        indexes: Vec::new(),
        links: Vec::new(),
    }
}

#[test]
fn fill_missing_defaults_preserves_flags() {
    let text_default = encode_cell(
        ColumnType::Scalar(ScalarType::Text),
        &CellValue::Text("fallback".to_owned()),
    )
    .expect("text default");
    let opt_default =
        encode_cell(ColumnType::Scalar(ScalarType::Int), &CellValue::Int(42)).expect("int default");
    let table = defaults_table(text_default.clone(), opt_default.clone());

    let mut part = RowPart {
        version: Some(1),
        columns: vec![
            plain_col(1, vec![2]),
            RawColumn {
                id: 3,
                flag: ColumnFlag::Empty,
                bytes: Vec::new(),
            },
            RawColumn {
                id: 4,
                flag: ColumnFlag::Erased,
                bytes: Vec::new(),
            },
            RawColumn {
                id: 5,
                flag: ColumnFlag::SealedKey,
                bytes: vec![5; 44],
            },
            RawColumn {
                id: 6,
                flag: ColumnFlag::SealedKeyList,
                bytes: vec![6; 36],
            },
            RawColumn {
                id: 7,
                flag: ColumnFlag::StoredElsewhere,
                bytes: vec![7],
            },
            RawColumn {
                id: 8,
                flag: ColumnFlag::Reserved(6),
                bytes: vec![8],
            },
            plain_col(99, vec![99]),
        ],
    };

    fill_missing_defaults(&table, &mut part).expect("fill defaults");
    let ids: Vec<u16> = part.columns.iter().map(|c| c.id).collect();
    assert_eq!(ids, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 99]);
    assert_eq!(part.columns[1], plain_col(2, text_default));
    assert_eq!(part.columns[2].flag, ColumnFlag::Empty);
    assert_eq!(part.columns[3].flag, ColumnFlag::Erased);
    assert_eq!(part.columns[4].flag, ColumnFlag::SealedKey);
    assert_eq!(part.columns[5].flag, ColumnFlag::SealedKeyList);
    assert_eq!(part.columns[6].flag, ColumnFlag::StoredElsewhere);
    assert_eq!(part.columns[7].flag, ColumnFlag::Reserved(6));
    assert_eq!(part.columns[8].flag, ColumnFlag::Empty);
    assert_eq!(part.columns[9], plain_col(10, opt_default));
    assert_eq!(part.columns[10], plain_col(99, vec![99]));
}

#[test]
fn fill_missing_defaults_is_atomic_and_validates_ids() {
    // Atomicity on MissingRequiredColumn
    let mut missing_req = RowPart {
        version: Some(1),
        columns: vec![plain_col(99, vec![1])],
    };
    let before = missing_req.clone();
    let req_table = TableDef {
        number: USER_TABLE_START,
        name: "t".to_owned(),
        shared: false,
        row_key_columns: vec![1],
        columns: vec![
            ColumnDef {
                number: 1,
                name: "opt".to_owned(),
                ty: ColumnType::Scalar(ScalarType::Int),
                optional: true,
                sealed: false,
                personal: false,
                default_bytes: None,
            },
            col_def(2, "req", ColumnType::Scalar(ScalarType::Int)),
        ],
        indexes: Vec::new(),
        links: Vec::new(),
    };
    assert_eq!(
        fill_missing_defaults(&req_table, &mut missing_req),
        Err(HomeError::MissingRequiredColumn {
            table: USER_TABLE_START,
            column: 2,
        })
    );
    assert_eq!(missing_req, before);

    // Invalid table.columns (empty, zero, unsorted, dup)
    let mut empty_table = req_table.clone();
    empty_table.columns.clear();
    assert!(matches!(
        fill_missing_defaults(&empty_table, &mut missing_req),
        Err(HomeError::InvalidSchema(_))
    ));
    assert_eq!(missing_req, before);

    let mut zero_table = req_table.clone();
    zero_table.columns[0].number = 0;
    assert!(matches!(
        fill_missing_defaults(&zero_table, &mut missing_req),
        Err(HomeError::InvalidSchema(_))
    ));

    let mut dup_table = req_table.clone();
    dup_table.columns[1].number = 1;
    assert!(matches!(
        fill_missing_defaults(&dup_table, &mut missing_req),
        Err(HomeError::InvalidSchema(_))
    ));

    let mut unsorted_table = req_table.clone();
    unsorted_table.columns.swap(0, 1);
    assert!(matches!(
        fill_missing_defaults(&unsorted_table, &mut missing_req),
        Err(HomeError::InvalidSchema(_))
    ));

    // Invalid part.columns (zero, unsorted, dup)
    for bad_cols in [
        vec![plain_col(0, vec![])],
        vec![plain_col(2, vec![]), plain_col(1, vec![])],
        vec![plain_col(1, vec![]), plain_col(1, vec![])],
    ] {
        let mut p = RowPart {
            version: Some(1),
            columns: bad_cols,
        };
        let p_before = p.clone();
        assert_eq!(
            fill_missing_defaults(&req_table, &mut p),
            Err(HomeError::Row(RowError::BadColumnId))
        );
        assert_eq!(p, p_before);
    }
}

// ---------------------------------------------------------------------------
// TenantInfo codec and validation rules
// ---------------------------------------------------------------------------

#[test]
fn tenant_round_trip_all_states_and_validation_rules() {
    for (i, state) in [
        TenantState::Arriving,
        TenantState::Open,
        TenantState::Moving,
        TenantState::WaitingRestoreDecision,
        TenantState::Closed,
        TenantState::BeingDeleted,
        TenantState::Deleted,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(state as u8, u8::try_from(i + 1).expect("1..=7"));
        let mut t = sample_tenant(16, "caf\u{00E9}");
        t.state = state;
        let enc = encode_tenant(&t).expect("encode tenant");
        assert_eq!(decode_tenant(&enc), Ok(t));
    }

    let max_name = "a".repeat(MAX_TENANT_NAME_BYTES);
    let max_t = sample_tenant(u64::MAX - 1, &max_name);
    let enc_max = encode_tenant(&max_t).expect("encode 255-byte name");
    assert_eq!(decode_tenant(&enc_max), Ok(max_t));

    // Precedence: id bounds checked before reserved name.
    let mut bad_id_and_reserved = sample_tenant(TENANT_HOME, "HOME");
    assert!(matches!(
        encode_tenant(&bad_id_and_reserved),
        Err(HomeError::InvalidTenant(_))
    ));
    for bad_id in [0, 15, u64::MAX] {
        bad_id_and_reserved.id = bad_id;
        bad_id_and_reserved.name = "valid".to_owned();
        assert!(matches!(
            encode_tenant(&bad_id_and_reserved),
            Err(HomeError::InvalidTenant(_))
        ));
    }

    // Invalid names (empty, 256, untrimmed, non-NFC, control, invisible format).
    let mut bad_names = vec![
        String::new(),
        "a".repeat(MAX_TENANT_NAME_BYTES + 1),
        " acme".to_owned(),
        "acme ".to_owned(),
        "home ".to_owned(),
        "home\u{200B}".to_owned(),
        "cafe\u{0301}".to_owned(),
        "a\0b".to_owned(),
        "a\nb".to_owned(),
        "a\tb".to_owned(),
        "a\x7fb".to_owned(),
    ];
    for ch in [
        '\u{200B}', '\u{200F}', '\u{202A}', '\u{202E}', '\u{2060}', '\u{206F}', '\u{FEFF}',
    ] {
        bad_names.push(format!("a{ch}b"));
    }
    for name in bad_names {
        let t = sample_tenant(16, &name);
        assert!(
            matches!(encode_tenant(&t), Err(HomeError::InvalidTenant(_))),
            "expected InvalidTenant for name {name:?}"
        );
    }

    for reserved in ["home", "HOME", "installation", "InStAlLaTiOn"] {
        assert_eq!(
            encode_tenant(&sample_tenant(16, reserved)),
            Err(HomeError::ReservedTenantName)
        );
    }

    // lasting_id, lane, needing_lanes, settings
}

#[test]
fn tenant_rejects_invalid_lanes_settings_and_wire() {
    let mut t = sample_tenant(16, "acme");
    t.lasting_id = [0; 16];
    assert!(matches!(
        encode_tenant(&t),
        Err(HomeError::InvalidTenant(_))
    ));

    let mut t = sample_tenant(16, "acme");
    t.lane = 0;
    assert!(matches!(
        encode_tenant(&t),
        Err(HomeError::InvalidTenant(_))
    ));

    for bad_lanes in [
        vec![0],
        vec![5, 2],
        vec![2, 2],
        vec![1], // overlaps info.lane
    ] {
        let mut t = sample_tenant(16, "acme");
        t.needing_lanes = bad_lanes;
        assert!(matches!(
            encode_tenant(&t),
            Err(HomeError::InvalidTenant(_))
        ));
    }

    let mut t = sample_tenant(16, "acme");
    t.settings.version = 1;
    assert!(matches!(
        encode_tenant(&t),
        Err(HomeError::InvalidTenant(_))
    ));

    let mut t = sample_tenant(16, "acme");
    t.settings.payload = vec![1];
    assert!(matches!(
        encode_tenant(&t),
        Err(HomeError::InvalidTenant(_))
    ));

    // Wire errors: invalid state 0/8, invalid UTF-8, huge needing_lanes count, truncated, trailing.
    let valid_wire = encode_tenant(&sample_tenant(16, "acme")).expect("valid");
    let state_offset = 1 + 1 + 4 + 16 + 4 + 1 + 8;
    for bad_state in [0_u8, 8] {
        let mut buf = valid_wire.clone();
        buf[state_offset] = bad_state;
        assert_eq!(
            decode_tenant(&buf),
            Err(HomeError::InvalidTenantState(bad_state))
        );
    }
    let mut bad_utf8 = Vec::new();
    put_var_u64(16, &mut bad_utf8);
    put_bytes(&[0xFF], &mut bad_utf8);
    bad_utf8.extend_from_slice(&[1; 16]);
    put_u32_le(1, &mut bad_utf8);
    bad_utf8.push(0);
    bad_utf8.push(TenantState::Open as u8);
    put_var_u64(0, &mut bad_utf8);
    put_bytes(&[], &mut bad_utf8);
    assert!(matches!(
        decode_tenant(&bad_utf8),
        Err(HomeError::InvalidTenant(_))
    ));

    let mut forged = Vec::new();
    put_var_u64(16, &mut forged);
    put_bytes(b"acme", &mut forged);
    forged.extend_from_slice(&[1; 16]);
    put_u32_le(1, &mut forged);
    forged.extend_from_slice(&varint_bytes(u64::MAX));
    forged.extend_from_slice(&[0; 4]);
    assert_eq!(decode_tenant(&forged), Err(HomeError::Truncated));

    for cut in 0..valid_wire.len() {
        let res = decode_tenant(&valid_wire[..cut]);
        assert!(
            matches!(
                res,
                Err(HomeError::Truncated | HomeError::Row(RowError::Truncated))
            ),
            "cut {cut} returned {res:?}"
        );
    }
    let mut trailing = valid_wire;
    trailing.push(0);
    assert_eq!(decode_tenant(&trailing), Err(HomeError::TrailingBytes));
}

// ---------------------------------------------------------------------------
// Home tenant operations, resolve_tenant_by_name, and 30-byte key checks
// ---------------------------------------------------------------------------

#[test]
fn home_tenant_put_get_list_update_and_uniqueness() {
    let mem = Arc::new(Memory::new());
    let home = home_of(&mem);

    let view = mem.view().expect("view");
    let t16 = sample_tenant(16, "Acme");
    assert_eq!(
        put_tenant_changes(&*view, &t16, Expect::Absent, Lsn(0)),
        Err(HomeError::Key(KeyError::BadLsn))
    );
    assert_eq!(
        put_tenant_changes(&*view, &t16, Expect::Absent, Lsn(Lsn::LIMIT)),
        Err(HomeError::Key(KeyError::BadLsn))
    );
    assert_eq!(
        put_tenant_changes(&*view, &t16, Expect::Any, Lsn(1)),
        Err(HomeError::UnexpectedExpectAny)
    );
    assert!(matches!(
        put_tenant_changes(&*view, &t16, Expect::At(Lsn(1)), Lsn(1)),
        Err(HomeError::Store(StoreError::Replaced { there: None, .. }))
    ));

    let lsn1 = home.put_tenant(&t16, Expect::Absent).expect("insert 16");
    assert_eq!(lsn1, Lsn(1));
    assert_eq!(home.get_tenant(16), Ok(t16.clone()));

    // Byte-exact NFC uniqueness: "acme" differs from "Acme".
    let t17 = sample_tenant(17, "acme");
    let _ = home.put_tenant(&t17, Expect::Absent).expect("insert 17");
    assert_eq!(home.get_tenant(FIRST_DYNAMIC_TENANT + 1), Ok(t17.clone()));

    // Duplicate name across different IDs fails.
    let dup = sample_tenant(18, "Acme");
    assert_eq!(
        home.put_tenant(&dup, Expect::Absent),
        Err(HomeError::DuplicateTenantName)
    );

    // Expect::Absent on existing ordinary row -> StoreError::Replaced { there: Some(lsn1) }.
    assert_eq!(
        home.put_tenant(&t16, Expect::Absent),
        Err(HomeError::Store(StoreError::Replaced {
            table: Table::Row,
            key: tenant_key(16),
            there: Some(lsn1),
        }))
    );

    // Mismatched Expect::At on ordinary row -> StoreError::Replaced.
    assert_eq!(
        home.put_tenant(&t16, Expect::At(Lsn(99))),
        Err(HomeError::Store(StoreError::Replaced {
            table: Table::Row,
            key: tenant_key(16),
            there: Some(lsn1),
        }))
    );

    // Changing lasting_id fails.
    let mut bad_lasting = t16.clone();
    bad_lasting.lasting_id = [0x99; 16];
    assert!(matches!(
        home.put_tenant(&bad_lasting, Expect::At(lsn1)),
        Err(HomeError::InvalidTenant(_))
    ));

    // Updating same ID keeping its own name succeeds and bumps row version.
    let mut updated = t16.clone();
    updated.state = TenantState::Closed;
    updated.needing_lanes = vec![3];
    let lsn3 = home
        .put_tenant(&updated, Expect::At(lsn1))
        .expect("update 16");
    assert_eq!(home.get_tenant(16), Ok(updated.clone()));
    assert_eq!(home.list_tenants(), Ok(vec![updated, t17]));
    assert!(lsn3 > lsn1);

    // get_tenant bounds.
    assert_eq!(home.get_tenant(0), Err(HomeError::TenantNotFound));
    assert_eq!(home.get_tenant(15), Err(HomeError::TenantNotFound));
    assert_eq!(home.get_tenant(u64::MAX), Err(HomeError::TenantNotFound));
    assert_eq!(home.get_tenant(999), Err(HomeError::TenantNotFound));
}

#[test]
fn home_tenant_rejects_corrupt_kinds_columns_keys_and_short_circuits_queries() {
    // 1. Kind::Absent, Inherited, Added rejected on Expect::Absent, Expect::At (even mismatched LSN), get, list, resolve.
    for bad_kind in [Kind::Absent, Kind::Inherited, Kind::Added] {
        let mem = Arc::new(Memory::new());
        let key = tenant_key(16);
        let _ = write_raw(&mem, Table::Row, key, bad_kind, Vec::new());
        let home = home_of(&mem);
        let t = sample_tenant(16, "acme");
        assert!(matches!(
            home.put_tenant(&t, Expect::Absent),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.put_tenant(&t, Expect::At(Lsn(99))),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.get_tenant(16),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.list_tenants(),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.resolve_tenant_by_name("acme"),
            Err(HomeError::InvalidTenant(_))
        ));
    }

    // 2. resolve_tenant_by_name short-circuits invalid/reserved queries even with corrupt row present;
    //    for valid queries, scans ALL of TABLE_TENANT even after an earlier match.
    let mem = Arc::new(Memory::new());
    let home = home_of(&mem);
    let _ = home
        .put_tenant(&sample_tenant(16, "alpha"), Expect::Absent)
        .expect("insert 16");
    let _ = write_raw(&mem, Table::Row, tenant_key(17), Kind::Absent, Vec::new());

    for short_circuit_query in [
        "",
        " acme",
        "acme ",
        "cafe\u{0301}",
        "a\0b",
        "a\u{200B}b",
        "a\u{FEFF}b",
        "home",
        "HOME",
        "installation",
        "InStAlLaTiOn",
    ] {
        assert_eq!(
            home.resolve_tenant_by_name(short_circuit_query),
            Err(HomeError::TenantNotFound),
            "query {short_circuit_query:?} must short-circuit"
        );
    }
    let overlong = "a".repeat(MAX_TENANT_NAME_BYTES + 1);
    assert_eq!(
        home.resolve_tenant_by_name(&overlong),
        Err(HomeError::TenantNotFound)
    );
    assert!(matches!(
        home.resolve_tenant_by_name("alpha"),
        Err(HomeError::InvalidTenant(_))
    ));

    // 3. Version u64::MAX overflow and payload ID mismatch on Expect::At.
    let mem = Arc::new(Memory::new());
    let enc16 = encode_tenant(&sample_tenant(16, "acme")).expect("enc");
    let lsn_ov = write_raw_part(&mem, tenant_key(16), u64::MAX, vec![plain_col(1, enc16)]);
    let home = home_of(&mem);
    assert!(matches!(
        home.put_tenant(&sample_tenant(16, "acme"), Expect::At(lsn_ov)),
        Err(HomeError::InvalidTenant(_))
    ));

    let mem = Arc::new(Memory::new());
    let enc17 = encode_tenant(&sample_tenant(17, "acme")).expect("enc");
    let _ = write_raw_part(&mem, tenant_key(16), 1, vec![plain_col(1, enc17)]);
    let home = home_of(&mem);
    assert!(matches!(
        home.get_tenant(16),
        Err(HomeError::InvalidTenant(_))
    ));
    assert!(matches!(
        home.list_tenants(),
        Err(HomeError::InvalidTenant(_))
    ));

    // 4. Single-column strictness on TABLE_TENANT (Reserved -> Row(ReservedFlag), others -> InvalidTenant).
}

#[test]
fn home_tenant_rejects_corrupt_columns_and_keys() {
    let valid_enc = encode_tenant(&sample_tenant(16, "acme")).expect("enc");
    for cols in bad_single_col_shapes(&valid_enc) {
        let mem = Arc::new(Memory::new());
        let lsn = write_raw_part(&mem, tenant_key(16), 1, cols);
        let home = home_of(&mem);
        assert!(matches!(
            home.get_tenant(16),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.list_tenants(),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.put_tenant(&sample_tenant(16, "acme"), Expect::At(lsn)),
            Err(HomeError::InvalidTenant(_))
        ));
    }
    let mem = Arc::new(Memory::new());
    let lsn_res = write_raw_part(
        &mem,
        tenant_key(16),
        1,
        vec![RawColumn {
            id: 1,
            flag: ColumnFlag::Reserved(6),
            bytes: vec![1],
        }],
    );
    let home = home_of(&mem);
    let expected_err = HomeError::Row(RowError::ReservedFlag { column: 1, flag: 6 });
    assert_eq!(home.get_tenant(16), Err(expected_err.clone()));
    assert_eq!(home.list_tenants(), Err(expected_err.clone()));
    assert_eq!(
        home.resolve_tenant_by_name("acme"),
        Err(expected_err.clone())
    );
    assert_eq!(
        home.put_tenant(&sample_tenant(16, "acme"), Expect::At(lsn_res)),
        Err(expected_err)
    );

    // 5. 30-byte key-shape checks on TABLE_TENANT scans.
    let bad_keys = [
        {
            let mut k = tenant_key(16);
            k.push(0);
            k
        },
        build_corrupt_30_byte_key(TABLE_TENANT, 0x00, [0x80, 0, 0, 0, 0, 0, 0, 0], 16, 0),
        build_corrupt_30_byte_key(TABLE_TENANT, 0xFE, [0x80, 0, 0, 0, 0, 0, 0, 0], 16, 0),
        build_corrupt_30_byte_key(
            TABLE_TENANT,
            0x01,
            [0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
            16,
            0,
        ),
        build_corrupt_30_byte_key(TABLE_TENANT, 0x01, [0x80, 0, 0, 0, 0, 0, 0, 0], 15, 0),
        build_corrupt_30_byte_key(TABLE_TENANT, 0x01, [0x80, 0, 0, 0, 0, 0, 0, 0], u64::MAX, 0),
        build_corrupt_30_byte_key(TABLE_TENANT, 0x01, [0x80, 0, 0, 0, 0, 0, 0, 0], 16, 1),
    ];
    for key in bad_keys {
        let mem = Arc::new(Memory::new());
        let _ = write_raw_part(&mem, key, 1, vec![plain_col(1, valid_enc.clone())]);
        let home = home_of(&mem);
        assert!(matches!(
            home.list_tenants(),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.resolve_tenant_by_name("acme"),
            Err(HomeError::InvalidTenant(_))
        ));
        assert!(matches!(
            home.put_tenant(&sample_tenant(20, "other"), Expect::Absent),
            Err(HomeError::InvalidTenant(_))
        ));
    }
}

// ---------------------------------------------------------------------------
// Home schema operations and 30-byte key checks
// ---------------------------------------------------------------------------

#[test]
fn home_schema_put_read_and_corrupt_checks() {
    let mem = Arc::new(Memory::new());
    let home = home_of(&mem);
    assert_eq!(home.current_schema(), Ok(None));
    assert_eq!(home.schema_version(0), Ok(None));
    assert_eq!(home.schema_version(1), Ok(None));

    let view = mem.view().expect("view");
    let s1 = minimal_schema(1);
    assert_eq!(
        put_schema_changes(&*view, &s1, Lsn(0)),
        Err(HomeError::Key(KeyError::BadLsn))
    );
    assert_eq!(
        put_schema_changes(&*view, &s1, Lsn(Lsn::LIMIT)),
        Err(HomeError::Key(KeyError::BadLsn))
    );

    let _ = home.put_schema(&s1).expect("put v1");
    assert_eq!(home.current_schema(), Ok(Some(s1.clone())));
    assert_eq!(home.schema_version(1), Ok(Some(s1.clone())));
    assert_eq!(home.schema_version(2), Ok(None));

    // Invalid schema is checked before SchemaVersionNotNew.
    let mut invalid_old = minimal_schema(1);
    invalid_old.tables.clear();
    let mut bad_old = minimal_schema(1);
    bad_old.tables[0].name = String::new();
    assert!(matches!(
        home.put_schema(&bad_old),
        Err(HomeError::InvalidSchema(_))
    ));
    assert!(validate_schema(&invalid_old).is_ok());

    assert_eq!(
        home.put_schema(&s1),
        Err(HomeError::SchemaVersionNotNew {
            current: 1,
            given: 1,
        })
    );
    let s5 = minimal_schema(5);
    let _ = home.put_schema(&s5).expect("put v5");
    assert_eq!(home.current_schema(), Ok(Some(s5.clone())));
    assert_eq!(
        home.put_schema(&minimal_schema(4)),
        Err(HomeError::SchemaVersionNotNew {
            current: 5,
            given: 4,
        })
    );

    // Kind::Absent / Inherited / Added rejected on schema_version and current_schema.
    for bad_kind in [Kind::Absent, Kind::Inherited, Kind::Added] {
        let mem = Arc::new(Memory::new());
        let _ = write_raw(&mem, Table::Row, schema_key(1), bad_kind, Vec::new());
        let home = home_of(&mem);
        assert!(matches!(
            home.current_schema(),
            Err(HomeError::InvalidSchema(_))
        ));
        assert!(matches!(
            home.schema_version(1),
            Err(HomeError::InvalidSchema(_))
        ));
        assert!(matches!(
            home.put_schema(&minimal_schema(2)),
            Err(HomeError::InvalidSchema(_))
        ));
    }

    // Single-column strictness on TABLE_SCHEMA_VERSION.
}

#[test]
fn home_schema_rejects_corrupt_columns_and_keys() {
    let s1 = minimal_schema(1);
    let s1_enc = encode_schema(&s1).expect("enc s1");
    for cols in bad_single_col_shapes(&s1_enc) {
        let mem = Arc::new(Memory::new());
        let _ = write_raw_part(&mem, schema_key(1), 1, cols);
        let home = home_of(&mem);
        assert!(matches!(
            home.current_schema(),
            Err(HomeError::InvalidSchema(_))
        ));
        assert!(matches!(
            home.schema_version(1),
            Err(HomeError::InvalidSchema(_))
        ));
    }
    let mem = Arc::new(Memory::new());
    let _ = write_raw_part(
        &mem,
        schema_key(1),
        1,
        vec![RawColumn {
            id: 1,
            flag: ColumnFlag::Reserved(7),
            bytes: vec![9],
        }],
    );
    let home = home_of(&mem);
    let want_err = HomeError::Row(RowError::ReservedFlag { column: 1, flag: 7 });
    assert_eq!(home.current_schema(), Err(want_err.clone()));
    assert_eq!(home.schema_version(1), Err(want_err));

    // Reverse-scan catches corrupt key sorting above current version; schema_version checks directly.
    let mem = Arc::new(Memory::new());
    let home = home_of(&mem);
    let _ = home.put_schema(&s1).expect("put v1");
    let _ = write_raw_part(
        &mem,
        build_corrupt_30_byte_key(
            TABLE_SCHEMA_VERSION,
            0xFE,
            [0x80, 0, 0, 0, 0, 0, 0, 0],
            1,
            0,
        ),
        1,
        vec![plain_col(1, s1_enc.clone())],
    );
    assert!(matches!(
        home.current_schema(),
        Err(HomeError::InvalidSchema(_))
    ));
    assert!(matches!(
        home.put_schema(&minimal_schema(2)),
        Err(HomeError::InvalidSchema(_))
    ));
    assert_eq!(home.schema_version(1), Ok(Some(s1.clone())));

    // Other 30-byte key-shape violations and key_version != schema.version.
    for key in [
        {
            let mut k = schema_key(1);
            k.push(0);
            k
        },
        build_corrupt_30_byte_key(
            TABLE_SCHEMA_VERSION,
            0x00,
            [0x80, 0, 0, 0, 0, 0, 0, 0],
            1,
            0,
        ),
        build_corrupt_30_byte_key(
            TABLE_SCHEMA_VERSION,
            0x01,
            [0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
            1,
            0,
        ),
        build_corrupt_30_byte_key(
            TABLE_SCHEMA_VERSION,
            0x01,
            [0x80, 0, 0, 0, 0, 0, 0, 0],
            0,
            0,
        ),
        build_corrupt_30_byte_key(
            TABLE_SCHEMA_VERSION,
            0x01,
            [0x80, 0, 0, 0, 0, 0, 0, 0],
            1,
            1,
        ),
        schema_key(2), // payload has version 1
    ] {
        let mem = Arc::new(Memory::new());
        let _ = write_raw_part(&mem, key, 1, vec![plain_col(1, s1_enc.clone())]);
        let home = home_of(&mem);
        assert!(matches!(
            home.current_schema(),
            Err(HomeError::InvalidSchema(_))
        ));
    }
}

// ---------------------------------------------------------------------------
// Home::meta_*, Store errors, and Lsn::LIMIT
// ---------------------------------------------------------------------------

#[test]
fn home_meta_readers_pass_value_lsn_and_reject_corrupt_kinds() {
    let mem = Arc::new(Memory::new());
    let home = home_of(&mem);
    assert_eq!(home.meta_last_lsn(16), Ok(None));
    assert_eq!(home.meta_timelines(16), Ok(None));
    assert_eq!(home.meta_tenant_keys(16), Ok(None));
    assert_eq!(home.meta_erasing(16), Ok(None));

    // Write valid meta 1..=4 at LSN 1..4.
    let m1 = encode_meta_last_lsn(Lsn(1), Lsn(1)).expect("m1");
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(16, MetaKey::LastLsn).expect("k1"),
        Kind::Ordinary,
        m1,
    );
    let m2_val = vec![TimelineEntry {
        timeline: 1,
        first: Lsn(1),
        last: None,
        lane: 1,
    }];
    let m2 = encode_meta_timelines(&m2_val, Lsn(2)).expect("m2");
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(16, MetaKey::Timelines).expect("k2"),
        Kind::Ordinary,
        m2,
    );
    let m3_val = TenantKeys {
        sealing_key_id: [1; 16],
        fingerprint_key_id: [2; 16],
        access_log_key_id: [3; 16],
        question_keys: vec![MonthlyKey {
            month: 684,
            key_id: [4; 16],
        }],
    };
    let m3 = encode_meta_tenant_keys(&m3_val).expect("m3");
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(16, MetaKey::TenantKeys).expect("k3"),
        Kind::Ordinary,
        m3,
    );
    let m4_val = vec![ErasureEntry {
        key_id: [5; 16],
        phase: ErasurePhase::Quiet,
    }];
    let m4 = encode_meta_erasing(&m4_val).expect("m4");
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(16, MetaKey::UnfinishedErasures).expect("k4"),
        Kind::Ordinary,
        m4,
    );

    assert_eq!(home.meta_last_lsn(16), Ok(Some(Lsn(1))));
    assert_eq!(home.meta_timelines(16), Ok(Some(m2_val)));
    assert_eq!(home.meta_tenant_keys(16), Ok(Some(m3_val)));
    assert_eq!(home.meta_erasing(16), Ok(Some(m4_val)));

    // Corrupt meta 1 and meta 2 with value.lsn = 1 while view.lsn() advances to 2.
}

#[test]
fn home_meta_readers_advance_past_value_lsn() {
    let mem = Arc::new(Memory::new());
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(16, MetaKey::LastLsn).expect("k1"),
        Kind::Ordinary,
        varint_bytes(2),
    );
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(17, MetaKey::LastLsn).expect("k"),
        Kind::Ordinary,
        vec![1],
    );
    let home = home_of(&mem);
    assert_eq!(home.meta_last_lsn(16), Err(HomeError::InvalidMetaLsn(2)));

    let mem = Arc::new(Memory::new());
    let future_tl = encode_meta_timelines(
        &[TimelineEntry {
            timeline: 1,
            first: Lsn(2),
            last: None,
            lane: 1,
        }],
        Lsn(2),
    )
    .expect("tl");
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(16, MetaKey::Timelines).expect("k2"),
        Kind::Ordinary,
        future_tl,
    );
    let _ = write_raw(
        &mem,
        Table::Meta,
        meta_key(17, MetaKey::LastLsn).expect("k"),
        Kind::Ordinary,
        vec![1],
    );
    let home = home_of(&mem);
    assert!(matches!(
        home.meta_timelines(16),
        Err(HomeError::InvalidTimeline(_))
    ));

    // value.lsn == 0 and Lsn::LIMIT via OverrideStore.
}

#[test]
fn home_meta_readers_reject_bad_lsn_and_kinds() {
    let mem = Arc::new(Memory::new());
    for bad_lsn in [Lsn(0), Lsn(Lsn::LIMIT)] {
        let s1 = OverrideStore::with_meta(
            Arc::clone(&mem),
            16,
            MetaKey::LastLsn,
            Value {
                kind: Kind::Ordinary,
                lsn: bad_lsn,
                older: None,
                contents: vec![1],
            },
        );
        assert_eq!(
            Home::new(s1).meta_last_lsn(16),
            Err(HomeError::Key(KeyError::BadLsn))
        );
        let s2 = OverrideStore::with_meta(
            Arc::clone(&mem),
            16,
            MetaKey::Timelines,
            Value {
                kind: Kind::Ordinary,
                lsn: bad_lsn,
                older: None,
                contents: encode_meta_timelines(
                    &[TimelineEntry {
                        timeline: 1,
                        first: Lsn(1),
                        last: None,
                        lane: 1,
                    }],
                    Lsn(1),
                )
                .expect("tl"),
            },
        );
        assert_eq!(
            Home::new(s2).meta_timelines(16),
            Err(HomeError::Key(KeyError::BadLsn))
        );
    }

    // Kind::Absent, Inherited, Added on all four meta keys.
    for bad_kind in [Kind::Absent, Kind::Inherited, Kind::Added] {
        let v = Value {
            kind: bad_kind,
            lsn: Lsn(1),
            older: None,
            contents: Vec::new(),
        };
        assert_eq!(
            Home::new(OverrideStore::with_meta(
                Arc::clone(&mem),
                16,
                MetaKey::LastLsn,
                v.clone()
            ))
            .meta_last_lsn(16),
            Err(HomeError::InvalidMetaLsn(0))
        );
        assert!(matches!(
            Home::new(OverrideStore::with_meta(
                Arc::clone(&mem),
                16,
                MetaKey::Timelines,
                v.clone()
            ))
            .meta_timelines(16),
            Err(HomeError::InvalidTimeline(_))
        ));
        assert!(matches!(
            Home::new(OverrideStore::with_meta(
                Arc::clone(&mem),
                16,
                MetaKey::TenantKeys,
                v.clone()
            ))
            .meta_tenant_keys(16),
            Err(HomeError::InvalidMetaKeys(_))
        ));
        assert!(matches!(
            Home::new(OverrideStore::with_meta(
                Arc::clone(&mem),
                16,
                MetaKey::UnfinishedErasures,
                v
            ))
            .meta_erasing(16),
            Err(HomeError::InvalidMetaErasure(_))
        ));
    }

    // Store::next() == Lsn(Lsn::LIMIT) and StoreError forwarding without retry.
}

#[test]
fn home_write_forwards_store_errors_and_limit() {
    let mem = Arc::new(Memory::new());
    let limit_home = Home::new(OverrideStore::with_next(Arc::clone(&mem), Lsn(Lsn::LIMIT)));
    assert_eq!(
        limit_home.put_tenant(&sample_tenant(16, "acme"), Expect::Absent),
        Err(HomeError::Key(KeyError::BadLsn))
    );
    assert_eq!(
        limit_home.allocate_number(NumberKind::Table),
        Err(HomeError::Key(KeyError::BadLsn))
    );
    assert_eq!(
        limit_home.put_schema(&minimal_schema(1)),
        Err(HomeError::Key(KeyError::BadLsn))
    );

    let ooo_home = Home::new(OverrideStore::with_write_error(
        Arc::clone(&mem),
        StoreError::OutOfOrder { next: Lsn(5) },
    ));
    assert_eq!(
        ooo_home.put_tenant(&sample_tenant(16, "acme"), Expect::Absent),
        Err(HomeError::Store(StoreError::OutOfOrder { next: Lsn(5) }))
    );
    let rep_home = Home::new(OverrideStore::with_write_error(
        Arc::clone(&mem),
        StoreError::Replaced {
            table: Table::Row,
            key: vec![1],
            there: Some(Lsn(2)),
        },
    ));
    assert_eq!(
        rep_home.allocate_number(NumberKind::Table),
        Err(HomeError::Store(StoreError::Replaced {
            table: Table::Row,
            key: vec![1],
            there: Some(Lsn(2)),
        }))
    );
    let rep_schema_home = Home::new(OverrideStore::with_write_error(
        Arc::clone(&mem),
        StoreError::Replaced {
            table: Table::Row,
            key: vec![1],
            there: None,
        },
    ));
    assert_eq!(
        rep_schema_home.put_schema(&minimal_schema(1)),
        Err(HomeError::Store(StoreError::Replaced {
            table: Table::Row,
            key: vec![1],
            there: None,
        }))
    );
    // Also exercise Lsn::LIMIT via real Memory::skip_to(Lsn::LIMIT - 1).
    let real_mem = Arc::new(Memory::new());
    real_mem
        .skip_to(Lsn(Lsn::LIMIT - 1))
        .expect("skip to LIMIT-1");
    let real_home = home_of(&real_mem);
    assert_eq!(real_home.allocate_number(NumberKind::Table), Ok(1024));
    assert_eq!(real_mem.next(), Lsn(Lsn::LIMIT));
    assert_eq!(
        real_home.allocate_number(NumberKind::Table),
        Err(HomeError::Key(KeyError::BadLsn))
    );
}

#[test]
fn home_tenant_and_schema_reject_corrupt_row_parts_and_payloads() {
    // Corrupt row part bytes and corrupt inner tenant payload.
    let mem = Arc::new(Memory::new());
    let _ = write_raw(&mem, Table::Row, tenant_key(16), Kind::Ordinary, vec![0x00]);
    let home = home_of(&mem);
    assert!(matches!(
        home.get_tenant(16),
        Err(HomeError::InvalidTenant(_))
    ));
    assert!(matches!(
        home.list_tenants(),
        Err(HomeError::InvalidTenant(_))
    ));

    let mem = Arc::new(Memory::new());
    let _ = write_raw_part(&mem, tenant_key(16), 1, vec![plain_col(1, vec![0xFF])]);
    let home = home_of(&mem);
    assert_eq!(
        home.get_tenant(16),
        Err(HomeError::Row(RowError::Truncated))
    );
    assert_eq!(
        home.list_tenants(),
        Err(HomeError::Row(RowError::Truncated))
    );

    // Well-formed wire tenant with id 0 fails validate_tenant inside decode_tenant.
    let mut bad_wire_tenant = varint_bytes(0);
    put_bytes(b"ok", &mut bad_wire_tenant);
    bad_wire_tenant.extend_from_slice(&[1; 16]);
    put_u32_le(1, &mut bad_wire_tenant);
    bad_wire_tenant.extend_from_slice(&[0, 2, 0, 0]);
    assert!(matches!(
        decode_tenant(&bad_wire_tenant),
        Err(HomeError::InvalidTenant(_))
    ));

    // Invalid tenant passed to put_tenant_changes fails encode_tenant before reading the view.
    let view = mem.view().expect("view");
    assert!(matches!(
        put_tenant_changes(&*view, &sample_tenant(1, "bad"), Expect::Absent, Lsn(1)),
        Err(HomeError::InvalidTenant(_))
    ));

    // Corrupt row part bytes and corrupt inner schema payload.
    let mem = Arc::new(Memory::new());
    let _ = write_raw(&mem, Table::Row, schema_key(1), Kind::Ordinary, vec![0x00]);
    let home = home_of(&mem);
    assert!(matches!(
        home.current_schema(),
        Err(HomeError::InvalidSchema(_))
    ));
    assert!(matches!(
        home.schema_version(1),
        Err(HomeError::InvalidSchema(_))
    ));

    let mem = Arc::new(Memory::new());
    let _ = write_raw_part(&mem, schema_key(1), 1, vec![plain_col(1, vec![0xFF])]);
    let home = home_of(&mem);
    assert_eq!(
        home.current_schema(),
        Err(HomeError::Row(RowError::Truncated))
    );
    assert_eq!(
        home.schema_version(1),
        Err(HomeError::Row(RowError::Truncated))
    );
}

#[test]
fn home_reads_and_meta_forward_store_and_key_errors() {
    let mem = Arc::new(Memory::new());
    // Reserved tenant key u64::MAX fails meta_key inside read_meta.
    let meta_home = home_of(&mem);
    assert_eq!(
        meta_home.meta_last_lsn(u64::MAX),
        Err(HomeError::Key(KeyError::ReservedTenant))
    );
    assert_eq!(
        meta_home.meta_timelines(u64::MAX),
        Err(HomeError::Key(KeyError::ReservedTenant))
    );
    assert_eq!(
        meta_home.meta_tenant_keys(u64::MAX),
        Err(HomeError::Key(KeyError::ReservedTenant))
    );
    assert_eq!(
        meta_home.meta_erasing(u64::MAX),
        Err(HomeError::Key(KeyError::ReservedTenant))
    );

    // StoreError propagation from store.view().
    let store_err = HomeError::Store(StoreError::BadRecords);
    let view_err_home = Home::new(OverrideStore::with_view_error(
        Arc::clone(&mem),
        StoreError::BadRecords,
    ));
    assert_eq!(
        view_err_home.put_tenant(&sample_tenant(16, "acme"), Expect::Absent),
        Err(store_err.clone())
    );
    assert_eq!(
        view_err_home.allocate_number(NumberKind::Table),
        Err(store_err.clone())
    );
    assert_eq!(
        view_err_home.put_schema(&minimal_schema(1)),
        Err(store_err.clone())
    );
    assert_eq!(view_err_home.get_tenant(0), Err(HomeError::TenantNotFound));
    assert_eq!(
        view_err_home.get_tenant(FIRST_DYNAMIC_TENANT - 1),
        Err(HomeError::TenantNotFound)
    );
    assert_eq!(
        view_err_home.get_tenant(u64::MAX),
        Err(HomeError::TenantNotFound)
    );
    assert_eq!(view_err_home.get_tenant(16), Err(store_err.clone()));
    assert_eq!(view_err_home.list_tenants(), Err(store_err.clone()));
    assert_eq!(view_err_home.current_schema(), Err(store_err.clone()));
    assert_eq!(view_err_home.schema_version(1), Err(store_err.clone()));
    assert_eq!(view_err_home.meta_last_lsn(16), Err(store_err.clone()));
    assert_eq!(view_err_home.meta_timelines(16), Err(store_err.clone()));
    assert_eq!(view_err_home.meta_tenant_keys(16), Err(store_err.clone()));
    assert_eq!(view_err_home.meta_erasing(16), Err(store_err.clone()));

    // StoreError propagation from view.get().
    let get_err_store = OverrideStore::with_get_error(Arc::clone(&mem), StoreError::BadRecords);
    let get_err_view = get_err_store.view().expect("view");
    assert_eq!(
        put_tenant_changes(
            &*get_err_view,
            &sample_tenant(16, "acme"),
            Expect::Absent,
            Lsn(1)
        ),
        Err(store_err.clone())
    );
    assert_eq!(
        allocate_number_changes(&*get_err_view, NumberKind::Table, Lsn(1)),
        Err(store_err.clone())
    );
    let get_err_home = Home::new(get_err_store);
    assert_eq!(get_err_home.get_tenant(16), Err(store_err.clone()));
    assert_eq!(get_err_home.schema_version(1), Err(store_err.clone()));
    assert_eq!(get_err_home.meta_last_lsn(16), Err(store_err.clone()));
    assert_eq!(get_err_home.meta_timelines(16), Err(store_err.clone()));
    assert_eq!(get_err_home.meta_tenant_keys(16), Err(store_err.clone()));
    assert_eq!(get_err_home.meta_erasing(16), Err(store_err.clone()));

    // StoreError propagation from view.scan().
    let scan_err_home = Home::new(OverrideStore::with_scan_error(
        Arc::clone(&mem),
        StoreError::BadRecords,
    ));
    assert_eq!(scan_err_home.list_tenants(), Err(store_err.clone()));
    assert_eq!(
        scan_err_home.resolve_tenant_by_name("acme"),
        Err(store_err.clone())
    );
    assert_eq!(scan_err_home.current_schema(), Err(store_err.clone()));
    assert_eq!(scan_err_home.put_schema(&minimal_schema(1)), Err(store_err));
}

// ---------------------------------------------------------------------------
// Real Lane persistence test (uses local SimpleReader + OsDisk in temp dir)
// ---------------------------------------------------------------------------

#[test]
fn lane_round_trip_with_change_builders() {
    let dir = unique_temp_dir("lane");
    let opts = LaneOptions {
        db_id: [0x42; 16],
        lane_id: 1,
        max_segment_bytes: 64 * 1024,
        max_group_bytes: 64 * 1024,
        reach_interval: Duration::from_secs(10),
        spare_bytes: 0,
    };
    let disk: Arc<dyn lotaki_store::Disk> = Arc::new(OsDisk::new());
    let reader: Arc<dyn Reader> = Arc::new(SimpleReader);

    let lane = Lane::create(&dir, opts, Arc::clone(&disk), Arc::clone(&reader)).expect("create");
    let l1 = lane.next();
    let v1 = lane.view().expect("v1");
    let (tid, c1) =
        allocate_number_changes(&*v1, NumberKind::TenantOrBranchOrLayer, l1).expect("alloc");
    assert_eq!(tid, FIRST_DYNAMIC_TENANT);
    lane.write(
        &[Transaction {
            lsn: l1,
            tenants: vec![TENANT_HOME],
            records: simple_records(&[TENANT_HOME], &c1),
            changes: c1,
        }],
        Save::Disk,
    )
    .expect("write alloc");

    let tenant = sample_tenant(tid, "lane-tenant");
    let l2 = lane.next();
    let v2 = lane.view().expect("v2");
    let c2 = put_tenant_changes(&*v2, &tenant, Expect::Absent, l2).expect("tenant changes");
    lane.write(
        &[Transaction {
            lsn: l2,
            tenants: vec![TENANT_HOME],
            records: simple_records(&[TENANT_HOME], &c2),
            changes: c2,
        }],
        Save::Disk,
    )
    .expect("write tenant");

    let schema = minimal_schema(1);
    let l3 = lane.next();
    let v3 = lane.view().expect("v3");
    let c3 = put_schema_changes(&*v3, &schema, l3).expect("schema changes");
    lane.write(
        &[Transaction {
            lsn: l3,
            tenants: vec![TENANT_HOME],
            records: simple_records(&[TENANT_HOME], &c3),
            changes: c3,
        }],
        Save::Disk,
    )
    .expect("write schema");
    drop(v1);
    drop(v2);
    drop(v3);
    lane.close().expect("close lane");

    let reopened = Lane::open(&dir, opts, disk, reader).expect("reopen lane");
    let home = home_of(&reopened);
    assert_eq!(home.get_tenant(tid), Ok(tenant.clone()));
    assert_eq!(home.resolve_tenant_by_name("lane-tenant"), Ok(tenant));
    assert_eq!(home.current_schema(), Ok(Some(schema)));
    reopened.close().expect("close reopened");
    std::fs::remove_dir_all(&dir).expect("remove temp lane dir");
}

// ---------------------------------------------------------------------------
// HomeError traits, Display == Debug, From conversions, and redaction
// ---------------------------------------------------------------------------

#[test]
fn home_error_traits_and_redaction() {
    let secret = "SECRET-VALUE-DO-NOT-PRINT";
    let all = [
        HomeError::MissingTenant,
        HomeError::TenantNotFound,
        HomeError::ReservedTenantName,
        HomeError::DuplicateTenantName,
        HomeError::InvalidTenantState(9),
        HomeError::InvalidTenant("bad field".to_owned()),
        HomeError::InvalidSchema("bad table".to_owned()),
        HomeError::SchemaVersionNotNew {
            current: 5,
            given: 3,
        },
        HomeError::MissingRequiredColumn {
            table: 1024,
            column: 2,
        },
        HomeError::InvalidNumberRange(NumberKind::Table),
        HomeError::InvalidTimeline("bad range".to_owned()),
        HomeError::InvalidMetaLsn(7),
        HomeError::InvalidMetaKeys("bad months".to_owned()),
        HomeError::InvalidMetaErasure("bad phase".to_owned()),
        HomeError::UnexpectedExpectAny,
        HomeError::RangeExhausted(NumberKind::Lane),
        HomeError::TrailingBytes,
        HomeError::Truncated,
        HomeError::from(KeyError::BadLsn),
        HomeError::from(RowError::Truncated),
        HomeError::from(StoreError::BadRecords),
    ];
    assert_eq!(all.len(), 21);

    for err in &all {
        let disp = format!("{err}");
        let dbg = format!("{err:?}");
        assert_eq!(disp, dbg);
        assert_ne!(disp, "");
        assert!(err.source().is_none());
    }

    // Ensure secret tenant name, column name, and default bytes never leak into errors.
    let bad_tenant = sample_tenant(1, secret);
    let err = encode_tenant(&bad_tenant).expect_err("bad id");
    assert!(!format!("{err}").contains(secret));
    assert!(!format!("{err:?}").contains(secret));

    let mut bad_schema = minimal_schema(1);
    bad_schema.tables[0].columns[1].name = secret.to_owned();
    bad_schema.tables[0].columns[1].default_bytes = Some(secret.as_bytes().to_vec());
    bad_schema.tables[0].columns[1].sealed = true;
    let err = validate_schema(&bad_schema).expect_err("bad schema");
    assert!(!format!("{err}").contains(secret));
    assert!(!format!("{err:?}").contains(secret));
}
