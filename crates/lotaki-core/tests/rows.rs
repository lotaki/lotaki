//! Integration tests for piece 1.8: row parts, column flags, cells, arrays and canonical JSON.

use lotaki_core::row::{
    CellValue, ColumnFlag, ColumnRead, ColumnType, JsonValue, RawColumn, RowError, RowPart,
    ScalarType, checked_add_decimal, checked_add_i64, checked_mul_decimal_int, checked_mul_i64,
    checked_sub_decimal, checked_sub_i64, decode_cell, decode_json, decode_row_part, encode_cell,
    encode_json, encode_row_part, merge_row_part, parse_and_encode_json, put_bytes, put_var_i64,
    put_var_u64, take_bytes, take_var_i64, take_var_u64,
};
use lotaki_store::key::Decimal;
use std::error::Error;

const MAX_DECIMAL_UNSCALED: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;
const TEN_POW_38_I128: i128 = 100_000_000_000_000_000_000_000_000_000_000_000_000;

const CELLS_JSON: &str = include_str!("../../../docs/spec/cases/format/cells.json");
const DAMAGED_CELLS_JSON: &str = include_str!("../../../docs/spec/cases/format/damaged_cells.json");
const ROWS_JSON: &str = include_str!("../../../docs/spec/cases/format/rows.json");
const DAMAGED_ROWS_JSON: &str = include_str!("../../../docs/spec/cases/format/damaged_rows.json");
const ARRAYS_JSON: &str = include_str!("../../../docs/spec/cases/format/arrays.json");
const JSON_VECTORS: &str = include_str!("../../../docs/spec/cases/format/json.json");
const DAMAGED_JSON: &str = include_str!("../../../docs/spec/cases/format/damaged_json.json");
const DAMAGED_JSON_BYTES: &str =
    include_str!("../../../docs/spec/cases/format/damaged_json_bytes.json");
const GROUPS_JSON: &str = include_str!("../../../docs/spec/cases/format/groups.json");
const NFC_JSON: &str = include_str!("../../../docs/spec/cases/format/nfc.json");

// ---------------------------------------------------------------------------
// Minimal in-test JSON parser (zero external crates; supports surrogate pairs)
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

    fn as_i64(&self) -> i64 {
        match self {
            Self::Int(n) => *n,
            other => panic!("expected JSON integer, got {other:?}"),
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
        assert_eq!(&self.bytes[self.pos..end], lit, "unexpected JSON literal");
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
        while let Some(&b) = self.bytes.get(self.pos) {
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

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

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

fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0x0F)]));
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
    let Some((num_str, den_str)) = spec.split_once('/') else {
        return Decimal::parse(spec, scale)
            .unwrap_or_else(|e| panic!("Decimal::parse failed for {spec}: {e}"));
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
    decode_hex(hex).try_into().expect("uuid must be 16 bytes")
}

fn dec(unscaled: i128, scale: u8) -> Decimal {
    Decimal::new(unscaled, scale).expect("valid test decimal")
}

fn parse_scalar_type(kind: &[RawJson]) -> ScalarType {
    match kind[0].as_str() {
        "bool" => ScalarType::Bool,
        "int" => ScalarType::Int,
        "date" => ScalarType::Date,
        "time" => ScalarType::Time,
        "float" => ScalarType::Float,
        "decimal" => {
            assert_eq!(kind[1].as_i64(), i64::from(Decimal::MAX_DIGITS));
            let scale = u8::try_from(kind[2].as_i64()).expect("scale fits u8");
            ScalarType::Decimal { scale }
        }
        "text" => ScalarType::Text,
        "bytes" => ScalarType::Bytes,
        "uuid" => ScalarType::Uuid,
        other => panic!("unknown scalar kind {other}"),
    }
}

fn parse_cell_value(ty: ScalarType, raw: &RawJson) -> CellValue {
    match (ty, raw) {
        (ScalarType::Bool, RawJson::Bool(b)) => CellValue::Bool(*b),
        (ScalarType::Int, RawJson::Int(n)) => CellValue::Int(*n),
        (ScalarType::Date, RawJson::Int(n)) => {
            CellValue::Date(i32::try_from(*n).expect("date fits i32"))
        }
        (ScalarType::Time, RawJson::Int(n)) => CellValue::Time(*n),
        (ScalarType::Float, RawJson::Str(s)) => CellValue::Float(parse_float(s)),
        (ScalarType::Decimal { scale }, RawJson::Str(s)) => {
            CellValue::Decimal(parse_rational_decimal(s, scale))
        }
        (ScalarType::Text, RawJson::Str(s)) => CellValue::Text(s.clone()),
        (ScalarType::Bytes, RawJson::Str(hex)) => CellValue::Bytes(decode_hex(hex)),
        (ScalarType::Uuid, RawJson::Str(hex)) => CellValue::Uuid(parse_uuid(hex)),
        other => panic!("cell type/value mismatch: {other:?}"),
    }
}

fn assert_cell_eq(got: &CellValue, want: &CellValue, label: &str) {
    match (got, want) {
        (CellValue::Float(a), CellValue::Float(b)) => {
            assert_eq!(
                a.to_bits(),
                b.to_bits(),
                "{label}: float bits differ ({a:?} vs {b:?})"
            );
        }
        (CellValue::Array(a), CellValue::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{label}: array lengths differ");
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                match (x, y) {
                    (None, None) => {}
                    (Some(vx), Some(vy)) => assert_cell_eq(vx, vy, &format!("{label}[{i}]")),
                    _ => panic!("{label}[{i}]: {x:?} vs {y:?}"),
                }
            }
        }
        (CellValue::Json(a), CellValue::Json(b)) => assert_json_eq(a, b, label),
        _ => assert_eq!(got, want, "{label}"),
    }
}

fn assert_json_eq(got: &JsonValue, want: &JsonValue, label: &str) {
    match (got, want) {
        (JsonValue::Float(a), JsonValue::Float(b)) => {
            assert_eq!(
                a.to_bits(),
                b.to_bits(),
                "{label}: JSON float bits differ ({a:?} vs {b:?})"
            );
        }
        (JsonValue::List(a), JsonValue::List(b)) => {
            assert_eq!(a.len(), b.len(), "{label}: JSON list lengths differ");
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                assert_json_eq(x, y, &format!("{label}[{i}]"));
            }
        }
        (JsonValue::Object(a), JsonValue::Object(b)) => {
            assert_eq!(a.len(), b.len(), "{label}: JSON object lengths differ");
            for (i, ((ka, va), (kb, vb))) in a.iter().zip(b.iter()).enumerate() {
                assert_eq!(ka, kb, "{label}: JSON object key[{i}] differs");
                assert_json_eq(va, vb, &format!("{label}.{ka}"));
            }
        }
        _ => assert_eq!(got, want, "{label}"),
    }
}

fn flag_from_num(n: u8) -> ColumnFlag {
    match n {
        0 => ColumnFlag::Plain,
        1 => ColumnFlag::Empty,
        2 => ColumnFlag::SealedKey,
        3 => ColumnFlag::SealedKeyList,
        4 => ColumnFlag::Erased,
        5 => ColumnFlag::StoredElsewhere,
        6..=15 => ColumnFlag::Reserved(n),
        other => panic!("unexpected flag number {other}"),
    }
}

fn col(id: u16, flag: ColumnFlag, bytes: Vec<u8>) -> RawColumn {
    RawColumn { id, flag, bytes }
}

fn parse_row_columns(raw: &RawJson) -> Vec<RawColumn> {
    let mut cols: Vec<RawColumn> = raw
        .as_object()
        .iter()
        .map(|(k, v)| {
            let id = k.parse::<u16>().expect("column id fits u16");
            let pair = v.as_array();
            let flag = flag_from_num(u8::try_from(pair[0].as_i64()).expect("flag fits u8"));
            let bytes = decode_hex(pair[1].as_str());
            col(id, flag, bytes)
        })
        .collect();
    cols.sort_by_key(|c| c.id);
    cols
}

fn var_u64_bytes(v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    put_var_u64(v, &mut out);
    out
}

fn var_u64_literal(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while v > 127 {
        out.push(u8::try_from((v & 0x7F) | 0x80).expect("byte"));
        v >>= 7;
    }
    out.push(u8::try_from(v).expect("byte"));
    out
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

    fn usize_below(&mut self, upper: usize) -> usize {
        let idx = self.next_u64() % u64::try_from(upper).expect("upper fits u64");
        usize::try_from(idx).expect("index fits usize")
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(u8::try_from(self.next_u64() & 0xFF).expect("byte"));
        }
        out
    }
}

fn skip_ref_varint(bytes: &[u8], pos: &mut usize) -> u64 {
    let mut val = 0_u64;
    let mut shift = 0_u32;
    loop {
        let b = bytes[*pos];
        *pos += 1;
        val |= u64::from(b & 0x7F) << shift;
        if b < 0x80 {
            return val;
        }
        shift += 7;
    }
}

// Extracts the raw row-part payload bytes from a Record 2 insert inside `groups.json`.
fn extract_record2_row_payload(group_hex: &str) -> Vec<u8> {
    let bytes = decode_hex(group_hex);
    assert_eq!(&bytes[..4], &[0xA7, 0x4C, 0x47, 0x72]);
    let mut pos = 56;
    assert_eq!(bytes[pos], 1, "expected Record 1 commit");
    pos += 1;
    let r1_len = usize::try_from(skip_ref_varint(&bytes, &mut pos)).expect("r1 len");
    pos += r1_len;
    assert_eq!(bytes[pos], 2, "expected Record 2 insert row part");
    pos += 1;
    let r2_len = usize::try_from(skip_ref_varint(&bytes, &mut pos)).expect("r2 len");
    let r2_end = pos + r2_len;
    let origin = bytes[pos];
    pos += 1;
    assert_eq!(origin, 0, "expected plain origin");
    let _tenant = skip_ref_varint(&bytes, &mut pos);
    let _table = skip_ref_varint(&bytes, &mut pos);
    let rk_len = usize::try_from(skip_ref_varint(&bytes, &mut pos)).expect("rk len");
    pos += rk_len;
    let part = bytes[pos];
    pos += 1;
    assert_eq!(part, 0, "expected part 0");
    let now = bytes[pos];
    pos += 1;
    assert_eq!(now, 1, "expected now kind 1");
    let body_len = usize::try_from(skip_ref_varint(&bytes, &mut pos)).expect("body len");
    let body = bytes[pos..pos + body_len].to_vec();
    pos += body_len;
    assert_eq!(bytes[pos], 0, "expected empty kept");
    pos += 1;
    assert_eq!(pos, r2_end, "record 2 end mismatch");
    body
}

// ---------------------------------------------------------------------------
// 1. Canonical varints, zigzag integers and length-prefixed bytes
// ---------------------------------------------------------------------------

#[test]
fn varint_u64_edges_and_errors() {
    let cases: &[(u64, &[u8])] = &[
        (0, &[0x00]),
        (1, &[0x01]),
        (127, &[0x7F]),
        (128, &[0x80, 0x01]),
        (16_383, &[0xFF, 0x7F]),
        (16_384, &[0x80, 0x80, 0x01]),
        (
            1_u64 << 63,
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01],
        ),
        (
            u64::MAX,
            &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
        ),
    ];
    for &(v, want) in cases {
        let mut buf = Vec::new();
        put_var_u64(v, &mut buf);
        assert_eq!(buf, want, "put_var_u64({v})");
        buf.extend_from_slice(&[0xAA, 0xBB]);
        let mut slice = buf.as_slice();
        assert_eq!(take_var_u64(&mut slice), Ok(v), "take_var_u64({v})");
        assert_eq!(slice, &[0xAA, 0xBB]);
    }

    let errors: &[(&[u8], RowError)] = &[
        (&[], RowError::Truncated),
        (&[0x80], RowError::Truncated),
        (&[0x80; 9], RowError::Truncated),
        (&[0x80; 10], RowError::VarintOverflow),
        (
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02],
            RowError::VarintOverflow,
        ),
        (
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0xFF],
            RowError::VarintOverflow,
        ),
        (
            &[
                0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01,
            ],
            RowError::VarintOverflow,
        ),
        (&[0x80, 0x00], RowError::NonCanonical),
        (&[0x81, 0x80, 0x00], RowError::NonCanonical),
        (
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00],
            RowError::NonCanonical,
        ),
    ];
    for &(input, want) in errors {
        let mut slice = input;
        assert_eq!(
            take_var_u64(&mut slice),
            Err(want),
            "take_var_u64({input:02x?})"
        );
    }
}

#[test]
fn varint_i64_zigzag_edges() {
    let cases: &[(i64, &[u8])] = &[
        (0, &[0x00]),
        (-1, &[0x01]),
        (1, &[0x02]),
        (-2, &[0x03]),
        (63, &[0x7E]),
        (-64, &[0x7F]),
        (64, &[0x80, 0x01]),
        (-65, &[0x81, 0x01]),
        (
            i64::MAX,
            &[0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
        ),
        (
            i64::MIN,
            &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
        ),
        (
            i64::MAX - 1,
            &[0xFC, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
        ),
        (
            i64::MIN + 1,
            &[0xFD, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
        ),
    ];
    for &(v, want) in cases {
        let mut buf = Vec::new();
        put_var_i64(v, &mut buf);
        assert_eq!(buf, want, "put_var_i64({v})");
        buf.push(0x55);
        let mut slice = buf.as_slice();
        assert_eq!(take_var_i64(&mut slice), Ok(v), "take_var_i64({v})");
        assert_eq!(slice, &[0x55]);
    }
    let mut bad = [0x80, 0x00].as_slice();
    assert_eq!(take_var_i64(&mut bad), Err(RowError::NonCanonical));
    let mut overflow = [0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02].as_slice();
    assert_eq!(take_var_i64(&mut overflow), Err(RowError::VarintOverflow));
    let mut empty = [].as_slice();
    assert_eq!(take_var_i64(&mut empty), Err(RowError::Truncated));
}

#[test]
fn put_and_take_bytes_edges() {
    for payload in [&[][..], &[0x00], &[0x00, 0xFF, 0x61], &[0x42; 130]] {
        let mut buf = Vec::new();
        put_bytes(payload, &mut buf);
        let mut expected = var_u64_literal(u64::try_from(payload.len()).expect("len"));
        expected.extend_from_slice(payload);
        assert_eq!(buf, expected);
        buf.extend_from_slice(&[0xEE]);
        let mut slice = buf.as_slice();
        assert_eq!(take_bytes(&mut slice), Ok(payload));
        assert_eq!(slice, &[0xEE]);
    }

    let mut short = [0x03, 0x01, 0x02].as_slice();
    assert_eq!(take_bytes(&mut short), Err(RowError::Truncated));

    let mut huge_max = var_u64_literal(u64::MAX);
    let mut huge_slice = huge_max.as_slice();
    assert_eq!(take_bytes(&mut huge_slice), Err(RowError::Truncated));

    huge_max = var_u64_literal(1_u64 << 40);
    let mut huge40 = huge_max.as_slice();
    assert_eq!(take_bytes(&mut huge40), Err(RowError::Truncated));

    let mut non_canon = [0x80, 0x00].as_slice();
    assert_eq!(take_bytes(&mut non_canon), Err(RowError::NonCanonical));

    let mut overflow = [0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02].as_slice();
    assert_eq!(take_bytes(&mut overflow), Err(RowError::VarintOverflow));

    let mut empty = [].as_slice();
    assert_eq!(take_bytes(&mut empty), Err(RowError::Truncated));
}

// ---------------------------------------------------------------------------
// 2. Scalar types, cells and checked arithmetic
// ---------------------------------------------------------------------------

#[test]
fn scalar_type_array_tags() {
    assert_eq!(ScalarType::Bool.array_tag(), 1);
    assert_eq!(ScalarType::Int.array_tag(), 2);
    assert_eq!(ScalarType::Date.array_tag(), 3);
    assert_eq!(ScalarType::Time.array_tag(), 4);
    assert_eq!(ScalarType::Float.array_tag(), 5);
    assert_eq!(ScalarType::Decimal { scale: 0 }.array_tag(), 6);
    assert_eq!(ScalarType::Decimal { scale: 38 }.array_tag(), 6);
    assert_eq!(ScalarType::Text.array_tag(), 7);
    assert_eq!(ScalarType::Bytes.array_tag(), 8);
    assert_eq!(ScalarType::Uuid.array_tag(), 9);
}

#[test]
fn cells_json_vectors_match_byte_for_byte() {
    let root = RawJsonParser::parse(CELLS_JSON);
    let entries = root.as_array();
    assert_eq!(entries.len(), 259, "expected 259 vectors in cells.json");

    for (idx, entry) in entries.iter().enumerate() {
        let scalar_ty = parse_scalar_type(entry.field("kind").as_array());
        let ty = ColumnType::Scalar(scalar_ty);
        let value = parse_cell_value(scalar_ty, entry.field("value"));
        let expected = decode_hex(entry.field("cell").as_str());

        let got = encode_cell(ty, &value)
            .unwrap_or_else(|e| panic!("cells.json[{idx}] encode failed: {e}"));
        assert_eq!(got, expected, "cells.json[{idx}] encode hex mismatch");

        let decoded = decode_cell(ty, &expected)
            .unwrap_or_else(|e| panic!("cells.json[{idx}] decode failed: {e}"));
        let expected_decoded = match &value {
            CellValue::Text(s) => CellValue::Text(lotaki_store::key::nfc_17(s)),
            other => other.clone(),
        };
        assert_cell_eq(&decoded, &expected_decoded, &format!("cells.json[{idx}]"));
    }
}

#[test]
fn damaged_cells_json_vectors_are_refused() {
    let root = RawJsonParser::parse(DAMAGED_CELLS_JSON);
    let entries = root.as_array();
    assert_eq!(
        entries.len(),
        17,
        "expected 17 vectors in damaged_cells.json"
    );

    let expected_errors = [
        RowError::NonCanonical,
        RowError::Truncated,
        RowError::TrailingBytes,
        RowError::NonCanonical,
        RowError::TrailingBytes,
        RowError::VarintOverflow,
        RowError::Overflow,
        RowError::Truncated,
        RowError::Nan,
        RowError::Nan,
        RowError::NonCanonical,
        RowError::NonCanonical,
        RowError::Truncated,
        RowError::Overflow,
        RowError::InvalidUtf8,
        RowError::NotNfc,
        RowError::Truncated,
    ];

    for (idx, (entry, want)) in entries.iter().zip(expected_errors.iter()).enumerate() {
        let ty = ColumnType::Scalar(parse_scalar_type(entry.field("kind").as_array()));
        let bytes = decode_hex(entry.field("cell").as_str());
        let got = decode_cell(ty, &bytes);
        assert_eq!(
            got,
            Err(*want),
            "damaged_cells.json[{idx}] ({})",
            entry.field("why").as_str()
        );
    }
}

// covers: Not-a-number, bad text, zero bytes
#[test]
fn float_cell_edges_and_nan_refusal() {
    let ty = ColumnType::Scalar(ScalarType::Float);
    for (val, want_bits) in [
        (0.0_f64, 0x0000_0000_0000_0000_u64),
        (-0.0_f64, 0x8000_0000_0000_0000_u64),
        (f64::INFINITY, 0x7FF0_0000_0000_0000_u64),
        (f64::NEG_INFINITY, 0xFFF0_0000_0000_0000_u64),
    ] {
        let bytes = encode_cell(ty, &CellValue::Float(val)).expect("encode float");
        assert_eq!(bytes, want_bits.to_be_bytes());
        let decoded = decode_cell(ty, &bytes).expect("decode float");
        assert_cell_eq(&decoded, &CellValue::Float(val), "float round trip");
    }

    assert_eq!(
        encode_cell(ty, &CellValue::Float(f64::NAN)),
        Err(RowError::Nan)
    );
    assert_eq!(
        encode_cell(ty, &CellValue::Float(-f64::NAN)),
        Err(RowError::Nan)
    );
    for nan_bits in [
        0x7FF8_0000_0000_0000_u64,
        0x7FF0_0000_0000_0001_u64,
        0xFFF8_0000_0000_0000_u64,
        0xFFF8_0000_0000_0001_u64,
    ] {
        assert_eq!(
            decode_cell(ty, &nan_bits.to_be_bytes()),
            Err(RowError::Nan),
            "nan bits {nan_bits:#x}"
        );
    }
    assert_eq!(decode_cell(ty, &[0; 7]), Err(RowError::Truncated));
    assert_eq!(decode_cell(ty, &[0; 9]), Err(RowError::TrailingBytes));

    // Also verify text/bytes/JSON invalid UTF-8, NaN and embedded 0x00 in one case test.
    assert_eq!(
        decode_cell(ColumnType::Scalar(ScalarType::Text), &[0x61, 0xFF]),
        Err(RowError::InvalidUtf8)
    );
    assert_eq!(
        decode_json(&decode_hex("047ff8000000000000")),
        Err(RowError::Nan)
    );
    assert_eq!(
        decode_json(&decode_hex("060261ff")),
        Err(RowError::InvalidUtf8)
    );
    let zero_text = "a\0b";
    let enc_text = encode_cell(
        ColumnType::Scalar(ScalarType::Text),
        &CellValue::Text(zero_text.to_owned()),
    )
    .expect("encode text with NUL");
    assert_eq!(enc_text, b"a\0b");
    assert_eq!(
        decode_cell(ColumnType::Scalar(ScalarType::Text), &enc_text),
        Ok(CellValue::Text(zero_text.to_owned()))
    );
    let enc_bytes = encode_cell(
        ColumnType::Scalar(ScalarType::Bytes),
        &CellValue::Bytes(vec![0x00, 0x01, 0x00]),
    )
    .expect("encode bytes with NUL");
    assert_eq!(enc_bytes, vec![0x00, 0x01, 0x00]);
    let enc_json = parse_and_encode_json("\"a\\u0000b\"").expect("encode json with NUL");
    assert_eq!(enc_json, decode_hex("0603610062"));
    assert_eq!(
        decode_json(&enc_json),
        Ok(JsonValue::Text("a\0b".to_owned()))
    );
}

// covers: Money
#[test]
fn decimal_cell_edges_and_error_order() {
    let cases: &[(i128, u8, &str)] = &[
        (0, 0, "00"),
        (0, 2, "00"),
        (1, 2, "01"),
        (-1, 2, "ff"),
        (127, 0, "7f"),
        (128, 0, "0080"),
        (-128, 0, "80"),
        (-129, 0, "ff7f"),
        (200, 2, "00c8"),
        (-56, 2, "c8"),
        (MAX_DECIMAL_UNSCALED, 0, "4b3b4ca85a86c47a098a223fffffffff"),
        (-MAX_DECIMAL_UNSCALED, 0, "b4c4b357a5793b85f675ddc000000001"),
        (MAX_DECIMAL_UNSCALED, 38, "4b3b4ca85a86c47a098a223fffffffff"),
        (
            -MAX_DECIMAL_UNSCALED,
            38,
            "b4c4b357a5793b85f675ddc000000001",
        ),
    ];
    for &(u, scale, hex) in cases {
        let ty = ColumnType::Scalar(ScalarType::Decimal { scale });
        let val = CellValue::Decimal(dec(u, scale));
        let want = decode_hex(hex);
        assert_eq!(encode_cell(ty, &val), Ok(want.clone()), "({u}, {scale})");
        assert_eq!(decode_cell(ty, &want), Ok(val), "decode ({u}, {scale})");
    }

    // Scale out of range is checked before TypeMismatch and Truncated.
    let bad_ty = ColumnType::Scalar(ScalarType::Decimal { scale: 39 });
    assert_eq!(
        encode_cell(bad_ty, &CellValue::Bool(true)),
        Err(RowError::ScaleOutOfRange)
    );
    assert_eq!(decode_cell(bad_ty, &[]), Err(RowError::ScaleOutOfRange));
    assert_eq!(
        encode_cell(
            ColumnType::Array(ScalarType::Decimal { scale: 39 }),
            &CellValue::Bool(false)
        ),
        Err(RowError::ScaleOutOfRange)
    );
    assert_eq!(
        decode_cell(ColumnType::Array(ScalarType::Decimal { scale: 39 }), &[]),
        Err(RowError::ScaleOutOfRange)
    );

    let d2 = ColumnType::Scalar(ScalarType::Decimal { scale: 2 });
    assert_eq!(
        encode_cell(d2, &CellValue::Decimal(dec(10, 3))),
        Err(RowError::TypeMismatch)
    );
    assert_eq!(
        encode_cell(d2, &CellValue::Int(10)),
        Err(RowError::TypeMismatch)
    );

    assert_eq!(decode_cell(d2, &[]), Err(RowError::Truncated));
    assert_eq!(decode_cell(d2, &[0x00; 17]), Err(RowError::Overflow));
    assert_eq!(
        decode_cell(d2, &decode_hex("0100000000000000000000000000000000")),
        Err(RowError::Overflow)
    );
    assert_eq!(
        decode_cell(d2, &decode_hex("4b3b4ca85a86c47a098a224000000000")),
        Err(RowError::Overflow)
    );
    assert_eq!(
        decode_cell(d2, &decode_hex("b4c4b357a5793b85f675ddc000000000")),
        Err(RowError::Overflow)
    );
    assert_eq!(decode_cell(d2, &[0x00, 0x01]), Err(RowError::NonCanonical));
    assert_eq!(decode_cell(d2, &[0x00, 0x00]), Err(RowError::NonCanonical));
    assert_eq!(decode_cell(d2, &[0xFF, 0xFF]), Err(RowError::NonCanonical));
    assert_eq!(decode_cell(d2, &[0xFF, 0x80]), Err(RowError::NonCanonical));
}

#[test]
fn date_time_bool_int_uuid_and_type_mismatches() {
    let bool_ty = ColumnType::Scalar(ScalarType::Bool);
    assert_eq!(decode_cell(bool_ty, &[]), Err(RowError::Truncated));
    assert_eq!(decode_cell(bool_ty, &[0, 1]), Err(RowError::TrailingBytes));
    assert_eq!(decode_cell(bool_ty, &[2]), Err(RowError::NonCanonical));

    let date_ty = ColumnType::Scalar(ScalarType::Date);
    assert_eq!(
        decode_cell(date_ty, &var_u64_literal(1_u64 << 32)),
        Err(RowError::Overflow)
    );
    assert_eq!(
        decode_cell(date_ty, &var_u64_literal((1_u64 << 32) + 1)),
        Err(RowError::Overflow)
    );
    assert_eq!(
        encode_cell(date_ty, &CellValue::Date(i32::MAX)).and_then(|b| decode_cell(date_ty, &b)),
        Ok(CellValue::Date(i32::MAX))
    );
    assert_eq!(
        encode_cell(date_ty, &CellValue::Date(i32::MIN)).and_then(|b| decode_cell(date_ty, &b)),
        Ok(CellValue::Date(i32::MIN))
    );

    let int_ty = ColumnType::Scalar(ScalarType::Int);
    assert_eq!(
        decode_cell(int_ty, &[0x80, 0x00, 0x00]),
        Err(RowError::NonCanonical)
    );
    assert_eq!(
        decode_cell(int_ty, &[0x00, 0x00]),
        Err(RowError::TrailingBytes)
    );
    let time_ty = ColumnType::Scalar(ScalarType::Time);
    assert_eq!(
        decode_cell(time_ty, &[0x80, 0x00]),
        Err(RowError::NonCanonical)
    );
    assert_eq!(
        decode_cell(time_ty, &[0x00, 0x00]),
        Err(RowError::TrailingBytes)
    );

    let uuid_ty = ColumnType::Scalar(ScalarType::Uuid);
    assert_eq!(decode_cell(uuid_ty, &[0; 15]), Err(RowError::Truncated));
    assert_eq!(decode_cell(uuid_ty, &[0; 17]), Err(RowError::TrailingBytes));
    assert_eq!(decode_cell(uuid_ty, &[7; 16]), Ok(CellValue::Uuid([7; 16])));

    let mismatches = [
        (bool_ty, CellValue::Int(0)),
        (int_ty, CellValue::Bool(false)),
        (date_ty, CellValue::Int(0)),
        (time_ty, CellValue::Int(0)),
        (ColumnType::Scalar(ScalarType::Float), CellValue::Int(0)),
        (
            ColumnType::Scalar(ScalarType::Text),
            CellValue::Bytes(vec![]),
        ),
        (
            ColumnType::Scalar(ScalarType::Bytes),
            CellValue::Text(String::new()),
        ),
        (uuid_ty, CellValue::Bytes(vec![0; 16])),
        (ColumnType::Json, CellValue::Bool(true)),
    ];
    for (ty, val) in mismatches {
        assert_eq!(encode_cell(ty, &val), Err(RowError::TypeMismatch));
    }
}

// covers: é typed two different ways
#[test]
fn text_bytes_and_nfc_17_edges() {
    let text_ty = ColumnType::Scalar(ScalarType::Text);
    let bytes_ty = ColumnType::Scalar(ScalarType::Bytes);
    let decomposed = "e\u{0301}";
    let composed = "\u{00E9}";
    let enc_decomposed =
        encode_cell(text_ty, &CellValue::Text(decomposed.to_owned())).expect("encode text");
    let enc_composed =
        encode_cell(text_ty, &CellValue::Text(composed.to_owned())).expect("encode composed");
    assert_eq!(enc_decomposed, vec![0xC3, 0xA9]);
    assert_eq!(enc_decomposed, enc_composed);
    assert_eq!(
        decode_cell(text_ty, decomposed.as_bytes()),
        Err(RowError::NotNfc)
    );
    assert_eq!(decode_cell(text_ty, &[0xFF]), Err(RowError::InvalidUtf8));
    assert_eq!(
        encode_cell(bytes_ty, &CellValue::Bytes(decomposed.as_bytes().to_vec())),
        Ok(vec![0x65, 0xCC, 0x81])
    );
    assert_eq!(
        parse_and_encode_json("\"e\\u0301\""),
        Ok(vec![0x06, 0x03, 0x65, 0xCC, 0x81])
    );

    // Sample real Unicode 17.0.0 NFC entries from nfc.json.
    let nfc_root = RawJsonParser::parse(NFC_JSON);
    let changes = nfc_root.field("changes").as_array();
    for idx in [0, changes.len() / 2, changes.len() - 1] {
        let pair = changes[idx].as_array();
        let src = parse_codepoints(pair[0].as_str());
        let dst = parse_codepoints(pair[1].as_str());
        assert_eq!(
            encode_cell(text_ty, &CellValue::Text(src.clone())),
            Ok(dst.as_bytes().to_vec()),
            "nfc.json changes[{idx}]"
        );
        assert_eq!(
            decode_cell(text_ty, src.as_bytes()),
            Err(RowError::NotNfc),
            "nfc.json changes[{idx}] must be refused on decode"
        );
        assert_eq!(
            decode_cell(text_ty, dst.as_bytes()),
            Ok(CellValue::Text(dst)),
            "nfc.json changes[{idx}] dst"
        );
    }
}

// covers: A number that gets too big
#[test]
fn checked_i64_and_decimal_arithmetic_and_money() {
    assert_eq!(checked_add_i64(40, 2), Ok(42));
    assert_eq!(checked_add_i64(i64::MAX, 1), Err(RowError::Overflow));
    assert_eq!(checked_add_i64(i64::MIN, -1), Err(RowError::Overflow));
    assert_eq!(checked_sub_i64(10, 25), Ok(-15));
    assert_eq!(checked_sub_i64(i64::MIN, 1), Err(RowError::Overflow));
    assert_eq!(checked_sub_i64(i64::MAX, -1), Err(RowError::Overflow));
    assert_eq!(checked_mul_i64(-6, 7), Ok(-42));
    assert_eq!(checked_mul_i64(i64::MIN, -1), Err(RowError::Overflow));
    assert_eq!(checked_mul_i64(i64::MAX, 2), Err(RowError::Overflow));
    assert_eq!(checked_mul_i64(i64::MIN, 1), Ok(i64::MIN));
    assert_eq!(checked_mul_i64(0, i64::MIN), Ok(0));

    // Money: 0.10 + 0.20 == 0.30, negative cents, exact multiplication.
    assert_eq!(checked_add_decimal(dec(10, 2), dec(20, 2)), Ok(dec(30, 2)));
    assert_eq!(checked_sub_decimal(dec(10, 2), dec(25, 2)), Ok(dec(-15, 2)));
    assert_eq!(
        checked_add_decimal(dec(-100, 2), dec(-250, 2)),
        Ok(dec(-350, 2))
    );
    assert_eq!(checked_mul_decimal_int(dec(1999, 2), 3), Ok(dec(5997, 2)));

    // 38-digit boundary checks.
    assert_eq!(
        checked_add_decimal(dec(MAX_DECIMAL_UNSCALED - 1, 0), dec(1, 0)),
        Ok(dec(MAX_DECIMAL_UNSCALED, 0))
    );
    assert_eq!(
        checked_add_decimal(dec(MAX_DECIMAL_UNSCALED, 0), dec(1, 0)),
        Err(RowError::Overflow)
    );
    assert_eq!(
        checked_sub_decimal(dec(-MAX_DECIMAL_UNSCALED + 1, 0), dec(1, 0)),
        Ok(dec(-MAX_DECIMAL_UNSCALED, 0))
    );
    assert_eq!(
        checked_sub_decimal(dec(-MAX_DECIMAL_UNSCALED, 0), dec(1, 0)),
        Err(RowError::Overflow)
    );
    assert_eq!(
        checked_sub_decimal(dec(MAX_DECIMAL_UNSCALED, 0), dec(-1, 0)),
        Err(RowError::Overflow)
    );

    // Scale mismatch must return TypeMismatch even when magnitudes would overflow.
    assert_eq!(
        checked_add_decimal(dec(MAX_DECIMAL_UNSCALED, 0), dec(MAX_DECIMAL_UNSCALED, 1)),
        Err(RowError::TypeMismatch)
    );
    assert_eq!(
        checked_sub_decimal(dec(MAX_DECIMAL_UNSCALED, 0), dec(-MAX_DECIMAL_UNSCALED, 1)),
        Err(RowError::TypeMismatch)
    );

    // Multiply decimal by i64 boundaries.
    assert_eq!(checked_mul_decimal_int(dec(0, 2), i64::MIN), Ok(dec(0, 2)));
    assert_eq!(
        checked_mul_decimal_int(dec(1, 2), i64::MIN),
        Ok(dec(i128::from(i64::MIN), 2))
    );
    assert_eq!(
        checked_mul_decimal_int(dec(MAX_DECIMAL_UNSCALED, 0), 1),
        Ok(dec(MAX_DECIMAL_UNSCALED, 0))
    );
    assert_eq!(
        checked_mul_decimal_int(dec(MAX_DECIMAL_UNSCALED, 0), -1),
        Ok(dec(-MAX_DECIMAL_UNSCALED, 0))
    );
    assert_eq!(
        checked_mul_decimal_int(dec(MAX_DECIMAL_UNSCALED, 0), 2),
        Err(RowError::Overflow)
    );
    assert_eq!(
        checked_mul_decimal_int(dec(MAX_DECIMAL_UNSCALED / 2 + 1, 0), 2),
        Err(RowError::Overflow)
    );
    assert_eq!(
        checked_mul_decimal_int(dec(10_i128.pow(20), 0), i64::MIN),
        Err(RowError::Overflow)
    );
}

// ---------------------------------------------------------------------------
// 3. Arrays
// ---------------------------------------------------------------------------

#[test]
fn arrays_json_vectors_match_byte_for_byte() {
    let root = RawJsonParser::parse(ARRAYS_JSON);
    let entries = root.as_array();
    assert_eq!(entries.len(), 4, "expected 4 vectors in arrays.json");

    for (idx, entry) in entries.iter().enumerate() {
        let item_ty = parse_scalar_type(entry.field("kind").as_array());
        let ty = ColumnType::Array(item_ty);
        let items: Vec<Option<CellValue>> = entry
            .field("items")
            .as_array()
            .iter()
            .map(|raw| match raw {
                RawJson::Null => None,
                other => Some(parse_cell_value(item_ty, other)),
            })
            .collect();
        let expected = decode_hex(entry.field("bytes").as_str());
        let value = CellValue::Array(items);

        let got = encode_cell(ty, &value)
            .unwrap_or_else(|e| panic!("arrays.json[{idx}] encode failed: {e}"));
        assert_eq!(got, expected, "arrays.json[{idx}] encode mismatch");

        let decoded = decode_cell(ty, &expected)
            .unwrap_or_else(|e| panic!("arrays.json[{idx}] decode failed: {e}"));
        assert_cell_eq(&decoded, &value, &format!("arrays.json[{idx}]"));
    }
}

#[test]
fn array_all_scalar_types_round_trip() {
    let samples = [
        (
            ScalarType::Bool,
            vec![
                None,
                Some(CellValue::Bool(false)),
                Some(CellValue::Bool(true)),
            ],
        ),
        (
            ScalarType::Int,
            vec![
                Some(CellValue::Int(i64::MIN)),
                None,
                Some(CellValue::Int(i64::MAX)),
            ],
        ),
        (ScalarType::Date, vec![Some(CellValue::Date(-1))]),
        (ScalarType::Time, vec![Some(CellValue::Time(42))]),
        (
            ScalarType::Float,
            vec![
                Some(CellValue::Float(-0.0)),
                Some(CellValue::Float(f64::INFINITY)),
            ],
        ),
        (
            ScalarType::Decimal { scale: 2 },
            vec![Some(CellValue::Decimal(dec(-56, 2))), None],
        ),
        (
            ScalarType::Text,
            vec![
                Some(CellValue::Text(String::new())),
                Some(CellValue::Text("a\0b".to_owned())),
            ],
        ),
        (
            ScalarType::Bytes,
            vec![
                Some(CellValue::Bytes(vec![])),
                Some(CellValue::Bytes(vec![0, 255])),
            ],
        ),
        (ScalarType::Uuid, vec![Some(CellValue::Uuid([0xAB; 16]))]),
    ];
    for (item_ty, items) in samples {
        let ty = ColumnType::Array(item_ty);
        let val = CellValue::Array(items);
        let enc = encode_cell(ty, &val).expect("encode array");
        assert_eq!(enc[0], item_ty.array_tag());
        let dec_val = decode_cell(ty, &enc).expect("decode array");
        assert_cell_eq(&dec_val, &val, "array sample");
    }
}

#[test]
fn array_errors_and_forged_count() {
    let int_arr = ColumnType::Array(ScalarType::Int);
    assert_eq!(decode_cell(int_arr, &[]), Err(RowError::Truncated));
    assert_eq!(
        decode_cell(int_arr, &[0x07, 0x00]),
        Err(RowError::TypeMismatch)
    );
    assert_eq!(
        decode_cell(int_arr, &[0x02, 0x00, 0xFF]),
        Err(RowError::TrailingBytes)
    );
    assert_eq!(
        decode_cell(int_arr, &[0x02, 0x01, 0x05, 0x01]),
        Err(RowError::Truncated)
    );
    assert_eq!(
        encode_cell(
            int_arr,
            &CellValue::Array(vec![Some(CellValue::Array(vec![]))])
        ),
        Err(RowError::TypeMismatch)
    );
    assert_eq!(
        encode_cell(
            int_arr,
            &CellValue::Array(vec![Some(CellValue::Json(JsonValue::Null))])
        ),
        Err(RowError::TypeMismatch)
    );
    assert_eq!(
        encode_cell(
            int_arr,
            &CellValue::Array(vec![Some(CellValue::Bool(true))])
        ),
        Err(RowError::TypeMismatch)
    );
    assert_eq!(
        encode_cell(int_arr, &CellValue::Int(1)),
        Err(RowError::TypeMismatch)
    );

    // Forged huge item counts must return Truncated without oversized allocation.
    let mut forged = vec![0x02];
    forged.extend_from_slice(&var_u64_literal(u64::MAX));
    assert_eq!(decode_cell(int_arr, &forged), Err(RowError::Truncated));

    let mut forged40 = vec![0x02];
    forged40.extend_from_slice(&var_u64_literal(1_u64 << 40));
    assert_eq!(decode_cell(int_arr, &forged40), Err(RowError::Truncated));

    assert_eq!(
        encode_cell(
            ColumnType::Array(ScalarType::Float),
            &CellValue::Array(vec![Some(CellValue::Float(f64::NAN))])
        ),
        Err(RowError::Nan)
    );
    assert_eq!(
        decode_cell(
            ColumnType::Array(ScalarType::Text),
            &[0x07, 0x01, 0x04, b'e', 0xCC, 0x81]
        ),
        Err(RowError::NotNfc)
    );
    assert_eq!(
        decode_cell(
            ColumnType::Array(ScalarType::Text),
            &[0x07, 0x01, 0x02, 0xFF]
        ),
        Err(RowError::InvalidUtf8)
    );
}

// ---------------------------------------------------------------------------
// 4. Canonical JSON
// ---------------------------------------------------------------------------

#[test]
fn json_vectors_match_byte_for_byte() {
    let root = RawJsonParser::parse(JSON_VECTORS);
    let entries = root.as_array();
    assert_eq!(entries.len(), 37, "expected 37 vectors in json.json");

    for (idx, entry) in entries.iter().enumerate() {
        let json_text = entry.field("json").as_str();
        let expected = decode_hex(entry.field("bytes").as_str());

        let encoded = parse_and_encode_json(json_text).unwrap_or_else(|e| {
            panic!("json.json[{idx}] ({json_text}) parse_and_encode failed: {e}")
        });
        assert_eq!(
            encoded, expected,
            "json.json[{idx}] ({json_text}) hex mismatch"
        );

        let decoded = decode_json(&expected)
            .unwrap_or_else(|e| panic!("json.json[{idx}] ({json_text}) decode failed: {e}"));
        let reencoded = encode_json(&decoded)
            .unwrap_or_else(|e| panic!("json.json[{idx}] ({json_text}) re-encode failed: {e}"));
        assert_eq!(
            reencoded, expected,
            "json.json[{idx}] ({json_text}) re-encode mismatch"
        );

        let wrapped = encode_cell(ColumnType::Json, &CellValue::Json(decoded.clone()))
            .expect("encode json cell");
        assert_eq!(wrapped, expected);
        let unwrapped = decode_cell(ColumnType::Json, &expected).expect("decode json cell");
        assert_cell_eq(
            &unwrapped,
            &CellValue::Json(decoded),
            &format!("json.json[{idx}]"),
        );
    }

    // Spot-check key semantic details from json.json.
    assert_json_eq(
        &decode_json(&decode_hex("048000000000000000")).expect("decode -0.0"),
        &JsonValue::Float(-0.0),
        "-0.0 bits",
    );
    assert_json_eq(
        &decode_json(&decode_hex("040000000000000000")).expect("decode +0.0"),
        &JsonValue::Float(0.0),
        "+0.0 bits",
    );
    assert_eq!(
        decode_json(&decode_hex("060365cc81")),
        Ok(JsonValue::Text("e\u{0301}".to_owned()))
    );
}

#[test]
fn damaged_json_text_vectors_are_refused() {
    let root = RawJsonParser::parse(DAMAGED_JSON);
    let entries = root.as_array();
    assert_eq!(entries.len(), 7, "expected 7 vectors in damaged_json.json");

    let expected = [
        RowError::DuplicateJsonKey,
        RowError::TooDeep,
        RowError::Overflow,
        RowError::Overflow,
        RowError::Overflow,
        RowError::Overflow,
        RowError::Overflow,
    ];
    for (idx, (entry, want)) in entries.iter().zip(expected.iter()).enumerate() {
        let json_text = entry.field("json").as_str();
        assert_eq!(
            parse_and_encode_json(json_text),
            Err(*want),
            "damaged_json.json[{idx}] ({})",
            entry.field("why").as_str()
        );
    }
}

#[test]
fn damaged_json_bytes_vectors_are_refused() {
    let root = RawJsonParser::parse(DAMAGED_JSON_BYTES);
    let entries = root.as_array();
    assert_eq!(
        entries.len(),
        22,
        "expected 22 vectors in damaged_json_bytes.json"
    );

    let expected = [
        RowError::NonCanonical,
        RowError::NonCanonical,
        RowError::NonCanonical,
        RowError::Overflow,
        RowError::Overflow,
        RowError::Nan,
        RowError::NonCanonical,
        RowError::VarintOverflow,
        RowError::NonCanonical,
        RowError::Overflow,
        RowError::Truncated,
        RowError::Truncated,
        RowError::Truncated,
        RowError::InvalidUtf8,
        RowError::InvalidUtf8,
        RowError::TrailingBytes,
        RowError::Truncated,
        RowError::NonCanonical,
        RowError::DuplicateJsonKey,
        RowError::BadJsonTag,
        RowError::Truncated,
        RowError::TooDeep,
    ];
    for (idx, (entry, want)) in entries.iter().zip(expected.iter()).enumerate() {
        let bytes = decode_hex(entry.field("bytes").as_str());
        assert_eq!(
            decode_json(&bytes),
            Err(*want),
            "damaged_json_bytes.json[{idx}] ({})",
            entry.field("why").as_str()
        );
    }
}

#[test]
fn json_number_and_decimal_boundaries() {
    let exact_hex = [
        (
            "100000000000000000000000000000000000000",
            "0447d2ced32a16a1b1",
        ),
        (
            "99999999999999999999999999999999999999",
            "0500104b3b4ca85a86c47a098a223fffffffff",
        ),
        ("9007199254740993", "038280808080808020"),
        ("9007199254740993.0", "05000720000000000001"),
        ("123456789012345678900.0", "05000906b14e9f812f366c34"),
        ("1e+5", "0440f86a0000000000"),
        ("1e00005", "0440f86a0000000000"),
        (
            "0.000000000000000000000000000000000000005",
            "0437fb38fb9daa78e4",
        ),
        ("-9223372036854775808", "03ffffffffffffffffff01"),
        ("-9223372036854775809", "050009ff7fffffffffffffff"),
        ("0.00000", "040000000000000000"),
        ("-0.00000", "048000000000000000"),
    ];
    for (text, hex) in exact_hex {
        assert_eq!(
            parse_and_encode_json(text),
            Ok(decode_hex(hex)),
            "parse_and_encode_json({text})"
        );
    }

    let huge_exp = format!("1e{}", "9".repeat(5_000));
    let huge_neg_exp = format!("1e-{}", "9".repeat(5_000));
    let cancel_exp = format!("1{}e-5000", "0".repeat(5_000));
    let zero_pos_exp = format!("0e{}", "9".repeat(5_000));
    let zero_neg_exp = format!("-0e{}", "9".repeat(5_000));

    assert_eq!(parse_and_encode_json(&huge_exp), Err(RowError::Overflow));
    assert_eq!(
        parse_and_encode_json(&huge_neg_exp),
        Err(RowError::Overflow)
    );
    assert_eq!(
        parse_and_encode_json(&cancel_exp),
        Ok(decode_hex("043ff0000000000000"))
    );
    assert_eq!(
        parse_and_encode_json(&zero_pos_exp),
        Ok(decode_hex("040000000000000000"))
    );
    assert_eq!(
        parse_and_encode_json(&zero_neg_exp),
        Ok(decode_hex("048000000000000000"))
    );

    for bad in ["9e-325", "1e-326", "1e309", "1e310"] {
        assert_eq!(
            parse_and_encode_json(bad),
            Err(RowError::Overflow),
            "expected Overflow for {bad}"
        );
    }
}

#[test]
fn encode_json_strict_decimal_and_float_bijection() {
    let exact_dec = JsonValue::Decimal {
        unscaled: 9_007_199_254_740_993,
        scale: 0,
    };
    let enc = encode_json(&exact_dec).expect("encode decimal");
    assert_eq!(enc, decode_hex("05000720000000000001"));
    assert_eq!(decode_json(&enc), Ok(exact_dec));

    for valid in [
        JsonValue::Decimal {
            unscaled: -MAX_DECIMAL_UNSCALED,
            scale: 0,
        },
        JsonValue::Decimal {
            unscaled: MAX_DECIMAL_UNSCALED,
            scale: 38,
        },
    ] {
        let bytes = encode_json(&valid).expect("valid boundary decimal");
        assert_eq!(decode_json(&bytes), Ok(valid));
    }

    for (val, want) in [
        (
            JsonValue::Decimal {
                unscaled: 50,
                scale: 1,
            },
            RowError::NonCanonical,
        ),
        (
            JsonValue::Decimal {
                unscaled: 10,
                scale: 0,
            },
            RowError::NonCanonical,
        ),
        (
            JsonValue::Decimal {
                unscaled: 0,
                scale: 0,
            },
            RowError::NonCanonical,
        ),
        (
            JsonValue::Decimal {
                unscaled: 0,
                scale: 38,
            },
            RowError::NonCanonical,
        ),
        (
            JsonValue::Decimal {
                unscaled: 0,
                scale: 100,
            },
            RowError::Overflow,
        ),
        (
            JsonValue::Decimal {
                unscaled: 10,
                scale: 39,
            },
            RowError::Overflow,
        ),
        (
            JsonValue::Decimal {
                unscaled: TEN_POW_38_I128,
                scale: 0,
            },
            RowError::Overflow,
        ),
        (
            JsonValue::Decimal {
                unscaled: -TEN_POW_38_I128,
                scale: 0,
            },
            RowError::Overflow,
        ),
        (JsonValue::Float(f64::NAN), RowError::Nan),
        (JsonValue::Float(f64::INFINITY), RowError::Overflow),
        (JsonValue::Float(f64::NEG_INFINITY), RowError::Overflow),
    ] {
        assert_eq!(encode_json(&val), Err(want), "encode_json({val:?})");
    }

    assert_eq!(
        encode_json(&JsonValue::Float(-0.0)),
        Ok(decode_hex("048000000000000000"))
    );
    assert_eq!(
        encode_json(&JsonValue::Float(0.0)),
        Ok(decode_hex("040000000000000000"))
    );
}

#[test]
fn encode_json_object_key_sorting_and_duplicates() {
    // Duplicate key error must be checked before encoding child values (even Float(NaN)).
    let dup_with_nan = JsonValue::Object(vec![
        ("a".to_owned(), JsonValue::Float(f64::NAN)),
        ("a".to_owned(), JsonValue::Null),
    ]);
    assert_eq!(encode_json(&dup_with_nan), Err(RowError::DuplicateJsonKey));

    // Keys sort by raw UTF-8 bytes; raw UTF-8 text is not NFC-normalized.
    let obj = JsonValue::Object(vec![
        ("\u{00E9}".to_owned(), JsonValue::Int(1)),
        ("z".to_owned(), JsonValue::Text("e\u{0301}".to_owned())),
        ("a\0".to_owned(), JsonValue::Null),
        ("a".to_owned(), JsonValue::Bool(false)),
        (String::new(), JsonValue::Bool(true)),
    ]);
    let enc_obj = encode_json(&obj).expect("encode object");
    let decoded = decode_json(&enc_obj).expect("decode object");
    let expected_sorted = JsonValue::Object(vec![
        (String::new(), JsonValue::Bool(true)),
        ("a".to_owned(), JsonValue::Bool(false)),
        ("a\0".to_owned(), JsonValue::Null),
        ("z".to_owned(), JsonValue::Text("e\u{0301}".to_owned())),
        ("\u{00E9}".to_owned(), JsonValue::Int(1)),
    ]);
    assert_json_eq(&decoded, &expected_sorted, "sorted object");
}

#[test]
fn json_rfc8259_syntax_checks() {
    assert_eq!(
        parse_and_encode_json(" \t\r\n[ \t\r\n1 , \t\r\ntrue ] \t\r\n"),
        Ok(decode_hex("0702030202"))
    );
    let escaped = "\"\\\"\\\\\\/\\b\\f\\n\\r\\t\\u0000\\u0041\\u00e9\\uD83D\\uDE00\"";
    let want_str = "\"\\/\u{0008}\u{000C}\n\r\t\0A\u{00E9}\u{1F600}";
    let enc_escaped = parse_and_encode_json(escaped).expect("escaped json string");
    assert_eq!(
        decode_json(&enc_escaped),
        Ok(JsonValue::Text(want_str.to_owned()))
    );

    let bad_inputs = [
        "",
        "   ",
        "\x0bnull",
        "\x0cnull",
        "\u{00A0}null",
        "\"\\x41\"",
        "\"\\a\"",
        "\"\\u123\"",
        "\"\\uZZZZ\"",
        "\"\\uD800\"",
        "\"\\uDC00\"",
        "\"\\uDC00\\uD800\"",
        "\"\\uD800\\u0041\"",
        "01",
        "-01",
        "+1",
        ".5",
        "1.",
        "1e",
        "1e+",
        "1e-",
        "-",
        "[1,]",
        "{\"a\":1,}",
        "{a:1}",
        "'a'",
        "NaN",
        "Infinity",
        "-Infinity",
        "true false",
        "1 2",
    ];
    for bad in bad_inputs {
        assert_eq!(
            parse_and_encode_json(bad),
            Err(RowError::BadJsonSyntax),
            "expected BadJsonSyntax for {bad:?}"
        );
    }

    for ctrl in 0_u8..=0x1F {
        let raw = format!("\"{}\"", char::from(ctrl));
        assert_eq!(
            parse_and_encode_json(&raw),
            Err(RowError::BadJsonSyntax),
            "unescaped control byte {ctrl:#x}"
        );
    }
}

#[test]
fn decode_json_explicit_edges_and_forged_counts() {
    let mut len17_zeros = decode_hex("050011");
    len17_zeros.extend_from_slice(&[0; 17]);
    let mut pow38_16 = decode_hex("050010");
    pow38_16.extend_from_slice(&decode_hex("4b3b4ca85a86c47a098a224000000000"));

    let cases: Vec<(Vec<u8>, RowError)> = vec![
        (decode_hex("052700"), RowError::Overflow),
        (len17_zeros, RowError::Overflow),
        (pow38_16, RowError::Overflow),
        (decode_hex("050000"), RowError::Truncated),
        (decode_hex("05000100"), RowError::NonCanonical),
        (decode_hex("0501010a"), RowError::NonCanonical),
        (decode_hex("05000105"), RowError::NonCanonical),
        (decode_hex("0500020001"), RowError::NonCanonical),
        (decode_hex("050002ffff"), RowError::NonCanonical),
        (decode_hex("0501020064"), RowError::NonCanonical),
        (decode_hex("047ff0000000000000"), RowError::Overflow),
        (decode_hex("04fff0000000000000"), RowError::Overflow),
        (decode_hex("047ff8000000000000"), RowError::Nan),
        (decode_hex("038000"), RowError::NonCanonical),
        (
            decode_hex("0380808080808080808002"),
            RowError::VarintOverflow,
        ),
        (decode_hex("0601ff"), RowError::InvalidUtf8),
        (decode_hex("0603eda080"), RowError::InvalidUtf8),
        (decode_hex("0802016200016100"), RowError::NonCanonical),
        (decode_hex("0802016100016100"), RowError::DuplicateJsonKey),
        (decode_hex("070100ff"), RowError::TrailingBytes),
        (decode_hex("070200"), RowError::Truncated),
        (decode_hex("09"), RowError::BadJsonTag),
        (Vec::new(), RowError::Truncated),
    ];
    for (bytes, want) in cases {
        assert_eq!(
            decode_json(&bytes),
            Err(want),
            "decode_json({})",
            encode_hex(&bytes)
        );
    }

    let mut huge_list = vec![0x07];
    huge_list.extend_from_slice(&var_u64_literal(u64::MAX));
    assert_eq!(decode_json(&huge_list), Err(RowError::Truncated));

    let mut huge_obj = vec![0x08];
    huge_obj.extend_from_slice(&var_u64_literal(u64::MAX));
    assert_eq!(decode_json(&huge_obj), Err(RowError::Truncated));
}

#[test]
fn json_depth_100_and_101_for_lists_and_objects() {
    let list100 = format!("{}null{}", "[".repeat(100), "]".repeat(100));
    let list101 = format!("{}null{}", "[".repeat(101), "]".repeat(101));
    let list101_empty = format!("{}{}", "[".repeat(101), "]".repeat(101));
    let obj100 = format!("{}null{}", "{\"a\":".repeat(100), "}".repeat(100));
    let obj101 = format!("{}null{}", "{\"a\":".repeat(101), "}".repeat(101));
    let obj101_empty = format!("{}{{}}{}", "{\"a\":".repeat(100), "}".repeat(100));

    let mut bin_list100 = [0x07, 0x01].repeat(100);
    bin_list100.push(0x00);
    let mut bin_list101 = [0x07, 0x01].repeat(100);
    bin_list101.extend_from_slice(&[0x07, 0x00]);
    let mut bin_obj100 = [0x08, 0x01, 0x01, b'a'].repeat(100);
    bin_obj100.push(0x00);
    let mut bin_obj101 = [0x08, 0x01, 0x01, b'a'].repeat(100);
    bin_obj101.extend_from_slice(&[0x08, 0x00]);

    assert_eq!(parse_and_encode_json(&list100), Ok(bin_list100.clone()));
    assert_eq!(parse_and_encode_json(&list101), Err(RowError::TooDeep));
    assert_eq!(
        parse_and_encode_json(&list101_empty),
        Err(RowError::TooDeep)
    );
    assert_eq!(parse_and_encode_json(&obj100), Ok(bin_obj100.clone()));
    assert_eq!(parse_and_encode_json(&obj101), Err(RowError::TooDeep));
    assert_eq!(parse_and_encode_json(&obj101_empty), Err(RowError::TooDeep));

    let decoded_list = decode_json(&bin_list100).expect("depth 100 list decode");
    assert_eq!(encode_json(&decoded_list), Ok(bin_list100));
    assert_eq!(decode_json(&bin_list101), Err(RowError::TooDeep));

    let decoded_obj = decode_json(&bin_obj100).expect("depth 100 object decode");
    assert_eq!(encode_json(&decoded_obj), Ok(bin_obj100));
    assert_eq!(decode_json(&bin_obj101), Err(RowError::TooDeep));

    let nested_list101 = JsonValue::List(vec![decoded_list]);
    assert_eq!(encode_json(&nested_list101), Err(RowError::TooDeep));
    let nested_obj101 = JsonValue::Object(vec![("a".to_owned(), decoded_obj)]);
    assert_eq!(encode_json(&nested_obj101), Err(RowError::TooDeep));
}

// ---------------------------------------------------------------------------
// 5. Row parts, RawColumn::read, merge_row_part and 50,000 random rows
// ---------------------------------------------------------------------------

#[test]
fn rows_json_vectors_match_byte_for_byte() {
    let root = RawJsonParser::parse(ROWS_JSON);
    let entries = root.as_array();
    assert_eq!(entries.len(), 4, "expected 4 vectors in rows.json");

    for (idx, entry) in entries.iter().enumerate() {
        let columns = parse_row_columns(entry.field("columns"));
        let expected = decode_hex(entry.field("row").as_str());

        for part_no in [1_u8, 2, 127] {
            let part = RowPart {
                version: None,
                columns: columns.clone(),
            };
            let got = encode_row_part(part_no, &part)
                .unwrap_or_else(|e| panic!("rows.json[{idx}] part {part_no} encode failed: {e}"));
            assert_eq!(got, expected, "rows.json[{idx}] part {part_no} mismatch");
            let decoded = decode_row_part(part_no, &expected)
                .unwrap_or_else(|e| panic!("rows.json[{idx}] part {part_no} decode failed: {e}"));
            assert_eq!(decoded, part, "rows.json[{idx}] part {part_no} round trip");
        }

        for version in [1_u64, 127, 128, u64::MAX] {
            let mut want0 = var_u64_literal(version);
            want0.extend_from_slice(&expected);
            let part0 = RowPart {
                version: Some(version),
                columns: columns.clone(),
            };
            assert_eq!(encode_row_part(0, &part0), Ok(want0.clone()));
            assert_eq!(decode_row_part(0, &want0), Ok(part0));
        }
    }
}

#[test]
fn damaged_rows_json_vectors_are_refused() {
    let root = RawJsonParser::parse(DAMAGED_ROWS_JSON);
    let entries = root.as_array();
    assert_eq!(entries.len(), 8, "expected 8 vectors in damaged_rows.json");

    let expected = [
        RowError::Truncated,
        RowError::Truncated,
        RowError::BadColumnId,
        RowError::BadColumnId,
        RowError::TrailingBytes,
        RowError::NonCanonical,
        RowError::BadColumnId,
        RowError::Truncated,
    ];

    for (idx, (entry, want)) in entries.iter().zip(expected.iter()).enumerate() {
        let bytes = decode_hex(entry.field("row").as_str());
        for part_no in [1_u8, 42, 127] {
            assert_eq!(
                decode_row_part(part_no, &bytes),
                Err(*want),
                "damaged_rows.json[{idx}] ({}) on part {part_no}",
                entry.field("why").as_str()
            );
        }
        let mut with_ver = vec![0x01];
        with_ver.extend_from_slice(&bytes);
        assert_eq!(
            decode_row_part(0, &with_ver),
            Err(*want),
            "damaged_rows.json[{idx}] ({}) on part 0",
            entry.field("why").as_str()
        );
    }
}

#[test]
fn groups_json_part_zero_version_errors() {
    let root = RawJsonParser::parse(GROUPS_JSON);
    let damaged = root.field("damaged").as_array();

    let v0_entry = &damaged[88];
    assert_eq!(v0_entry.field("why").as_str(), "a row of version 0");
    let v0_payload = extract_record2_row_payload(v0_entry.field("group").as_str());
    assert_eq!(
        decode_row_part(0, &v0_payload),
        Err(RowError::BadRowVersion)
    );

    let v64_entry = &damaged[89];
    assert_eq!(
        v64_entry.field("why").as_str(),
        "a row version of 2 to the 64th"
    );
    let v64_payload = extract_record2_row_payload(v64_entry.field("group").as_str());
    assert_eq!(
        decode_row_part(0, &v64_payload),
        Err(RowError::VarintOverflow)
    );
}

#[test]
fn row_part_header_and_column_id_validation() {
    let empty_part = RowPart {
        version: None,
        columns: vec![],
    };
    assert_eq!(
        encode_row_part(
            128,
            &RowPart {
                version: Some(0),
                columns: vec![]
            }
        ),
        Err(RowError::BadRowPartNumber)
    );
    assert_eq!(
        decode_row_part(128, &[0x00]),
        Err(RowError::BadRowPartNumber)
    );
    assert_eq!(
        encode_row_part(0, &empty_part),
        Err(RowError::BadRowVersion)
    );
    assert_eq!(
        encode_row_part(
            0,
            &RowPart {
                version: Some(0),
                columns: vec![]
            }
        ),
        Err(RowError::BadRowVersion)
    );
    assert_eq!(
        encode_row_part(
            1,
            &RowPart {
                version: Some(1),
                columns: vec![]
            }
        ),
        Err(RowError::BadRowVersion)
    );
    assert_eq!(decode_row_part(0, &[]), Err(RowError::Truncated));
    assert_eq!(decode_row_part(1, &[]), Err(RowError::Truncated));

    let bad_id_parts = [
        vec![col(0, ColumnFlag::Empty, vec![])],
        vec![
            col(2, ColumnFlag::Empty, vec![]),
            col(2, ColumnFlag::Empty, vec![]),
        ],
        vec![
            col(3, ColumnFlag::Empty, vec![]),
            col(2, ColumnFlag::Empty, vec![]),
        ],
    ];
    for columns in bad_id_parts {
        assert_eq!(
            encode_row_part(
                1,
                &RowPart {
                    version: None,
                    columns
                }
            ),
            Err(RowError::BadColumnId)
        );
    }
    assert_eq!(
        decode_row_part(1, &decode_hex("0180804000")),
        Err(RowError::BadColumnId)
    );
}

#[test]
fn row_part_flags_seals_and_error_order() {
    for bad_flag in [0_u8, 5, 16, 255] {
        assert_eq!(
            encode_row_part(
                1,
                &RowPart {
                    version: None,
                    columns: vec![col(7, ColumnFlag::Reserved(bad_flag), vec![])]
                }
            ),
            Err(RowError::BadColumnFlag {
                column: 7,
                flag: bad_flag
            })
        );
    }
    for rf in 6_u8..=15 {
        let part = RowPart {
            version: None,
            columns: vec![col(10, ColumnFlag::Reserved(rf), vec![1, 2, 3])],
        };
        let bytes = encode_row_part(1, &part).expect("encode reserved flag");
        assert_eq!(decode_row_part(1, &bytes), Ok(part));
    }
    for flag in [ColumnFlag::Empty, ColumnFlag::Erased] {
        assert_eq!(
            encode_row_part(
                1,
                &RowPart {
                    version: None,
                    columns: vec![col(4, flag, vec![1])]
                }
            ),
            Err(RowError::NonEmptyFlagBytes { column: 4 })
        );
    }
    assert_eq!(
        encode_row_part(
            1,
            &RowPart {
                version: None,
                columns: vec![col(5, ColumnFlag::SealedKey, vec![0; 43])]
            }
        ),
        Err(RowError::SealTooShort { column: 5 })
    );
    assert_eq!(
        encode_row_part(
            1,
            &RowPart {
                version: None,
                columns: vec![col(6, ColumnFlag::SealedKeyList, vec![0; 35])]
            }
        ),
        Err(RowError::SealTooShort { column: 6 })
    );
    let ok_seals = RowPart {
        version: None,
        columns: vec![
            col(5, ColumnFlag::SealedKey, vec![0x11; 44]),
            col(6, ColumnFlag::SealedKeyList, vec![0x22; 36]),
        ],
    };
    let enc_seals = encode_row_part(1, &ok_seals).expect("encode valid seals");
    assert_eq!(decode_row_part(1, &enc_seals), Ok(ok_seals));

    assert_eq!(
        encode_row_part(
            1,
            &RowPart {
                version: None,
                columns: vec![
                    col(1, ColumnFlag::Reserved(5), vec![]),
                    col(2, ColumnFlag::Empty, vec![9]),
                ]
            }
        ),
        Err(RowError::BadColumnFlag { column: 1, flag: 5 })
    );

    let huge = var_u64_bytes(u64::MAX);
    assert_eq!(decode_row_part(1, &huge), Err(RowError::Truncated));
    let mut huge0 = vec![0x01];
    huge0.extend_from_slice(&huge);
    assert_eq!(decode_row_part(0, &huge0), Err(RowError::Truncated));
    assert_eq!(
        decode_row_part(1, &[0x00, 0x00]),
        Err(RowError::TrailingBytes)
    );
}

#[test]
fn raw_column_read_covers_every_flag_and_error_order() {
    let int_ty = ColumnType::Scalar(ScalarType::Int);
    let bad_scale = ColumnType::Scalar(ScalarType::Decimal { scale: 39 });
    let bad_arr_scale = ColumnType::Array(ScalarType::Decimal { scale: 39 });

    let plain = col(1, ColumnFlag::Plain, vec![0x02]);
    assert_eq!(plain.read(int_ty), Ok(ColumnRead::Value(CellValue::Int(1))));
    assert_eq!(
        col(1, ColumnFlag::Plain, vec![0x80, 0x00]).read(int_ty),
        Err(RowError::NonCanonical)
    );

    assert_eq!(
        col(2, ColumnFlag::Empty, vec![]).read(int_ty),
        Ok(ColumnRead::Empty)
    );
    assert_eq!(
        col(2, ColumnFlag::Empty, vec![0]).read(int_ty),
        Err(RowError::NonEmptyFlagBytes { column: 2 })
    );

    assert_eq!(
        col(3, ColumnFlag::Erased, vec![]).read(int_ty),
        Ok(ColumnRead::Erased)
    );
    assert_eq!(
        col(3, ColumnFlag::Erased, vec![0]).read(int_ty),
        Err(RowError::NonEmptyFlagBytes { column: 3 })
    );

    let seal44 = vec![0xAA; 44];
    let c_seal = col(4, ColumnFlag::SealedKey, seal44.clone());
    assert_eq!(c_seal.read(int_ty), Ok(ColumnRead::SealedKey(&seal44)));
    assert_eq!(
        col(4, ColumnFlag::SealedKey, vec![0xAA; 43]).read(int_ty),
        Err(RowError::SealTooShort { column: 4 })
    );

    let seal36 = vec![0xBB; 36];
    let c_list = col(5, ColumnFlag::SealedKeyList, seal36.clone());
    assert_eq!(c_list.read(int_ty), Ok(ColumnRead::SealedKeyList(&seal36)));
    assert_eq!(
        col(5, ColumnFlag::SealedKeyList, vec![0xBB; 35]).read(int_ty),
        Err(RowError::SealTooShort { column: 5 })
    );

    let marker = vec![1, 2, 3, 4];
    let c_elsewhere = col(6, ColumnFlag::StoredElsewhere, marker.clone());
    assert_eq!(
        c_elsewhere.read(int_ty),
        Ok(ColumnRead::StoredElsewhere(&marker))
    );

    for rf in 6_u8..=15 {
        assert_eq!(
            col(9, ColumnFlag::Reserved(rf), vec![0x42]).read(int_ty),
            Err(RowError::ReservedFlag {
                column: 9,
                flag: rf
            })
        );
    }
    for bad_flag in [0_u8, 5, 16, 255] {
        assert_eq!(
            col(9, ColumnFlag::Reserved(bad_flag), vec![]).read(int_ty),
            Err(RowError::BadColumnFlag {
                column: 9,
                flag: bad_flag
            })
        );
    }

    // Decimal { scale: 39 } returns ScaleOutOfRange on every single flag.
    let all_flag_cols = [
        col(1, ColumnFlag::Plain, vec![]),
        col(2, ColumnFlag::Empty, vec![1]),
        col(3, ColumnFlag::Erased, vec![1]),
        col(4, ColumnFlag::SealedKey, vec![]),
        col(5, ColumnFlag::SealedKeyList, vec![]),
        col(6, ColumnFlag::StoredElsewhere, vec![]),
        col(7, ColumnFlag::Reserved(6), vec![]),
        col(8, ColumnFlag::Reserved(0), vec![]),
    ];
    for c in &all_flag_cols {
        assert_eq!(c.read(bad_scale), Err(RowError::ScaleOutOfRange));
        assert_eq!(c.read(bad_arr_scale), Err(RowError::ScaleOutOfRange));
    }
}

#[test]
fn merge_row_part_part_zero_deltas() {
    let old0 = encode_row_part(
        0,
        &RowPart {
            version: Some(5),
            columns: vec![
                col(1, ColumnFlag::Plain, vec![0x02]),
                col(2, ColumnFlag::Plain, b"old".to_vec()),
                col(10, ColumnFlag::Reserved(7), vec![0xDE, 0xAD]),
            ],
        },
    )
    .expect("old0");

    let delta0_v9 = encode_row_part(
        0,
        &RowPart {
            version: Some(9),
            columns: vec![
                col(2, ColumnFlag::Empty, vec![]),
                col(3, ColumnFlag::Erased, vec![]),
            ],
        },
    )
    .expect("delta0_v9");
    let merged0 = merge_row_part(0, &old0, &delta0_v9, true).expect("merge0 with version");
    assert_eq!(
        decode_row_part(0, &merged0),
        Ok(RowPart {
            version: Some(9),
            columns: vec![
                col(1, ColumnFlag::Plain, vec![0x02]),
                col(2, ColumnFlag::Empty, vec![]),
                col(3, ColumnFlag::Erased, vec![]),
                col(10, ColumnFlag::Reserved(7), vec![0xDE, 0xAD]),
            ],
        })
    );

    // Lower delta version is allowed (matches `combined()` in format_reference.py).
    let delta0_v2 = encode_row_part(
        0,
        &RowPart {
            version: Some(2),
            columns: vec![col(1, ColumnFlag::Plain, vec![0x04])],
        },
    )
    .expect("delta0_v2");
    let merged0_low = merge_row_part(0, &old0, &delta0_v2, true).expect("merge0 lower version");
    assert_eq!(
        decode_row_part(0, &merged0_low).expect("decode").version,
        Some(2)
    );

    // Part 0 without delta version (Record 5 combine) keeps old version.
    let delta_no_ver = encode_row_part(
        1,
        &RowPart {
            version: None,
            columns: vec![col(1, ColumnFlag::Plain, vec![0x06])],
        },
    )
    .expect("delta_no_ver");
    let merged0_keep =
        merge_row_part(0, &old0, &delta_no_ver, false).expect("merge0 without version");
    assert_eq!(
        decode_row_part(0, &merged0_keep),
        Ok(RowPart {
            version: Some(5),
            columns: vec![
                col(1, ColumnFlag::Plain, vec![0x06]),
                col(2, ColumnFlag::Plain, b"old".to_vec()),
                col(10, ColumnFlag::Reserved(7), vec![0xDE, 0xAD]),
            ],
        })
    );
}

#[test]
fn merge_row_part_part_one_and_errors() {
    let old0 = encode_row_part(
        0,
        &RowPart {
            version: Some(5),
            columns: vec![col(1, ColumnFlag::Plain, vec![0x02])],
        },
    )
    .expect("old0");
    let delta0_v9 = encode_row_part(
        0,
        &RowPart {
            version: Some(9),
            columns: vec![col(2, ColumnFlag::Empty, vec![])],
        },
    )
    .expect("delta0_v9");
    assert_eq!(
        merge_row_part(0, &old0, &[0x00, 0x00], true),
        Err(RowError::BadRowVersion)
    );
    let mut bad_v64 = decode_hex("80808080808080808002");
    bad_v64.push(0x00);
    assert_eq!(
        merge_row_part(0, &old0, &bad_v64, true),
        Err(RowError::VarintOverflow)
    );

    let old1 = encode_row_part(
        1,
        &RowPart {
            version: None,
            columns: vec![
                col(1, ColumnFlag::Plain, vec![1]),
                col(5, ColumnFlag::Reserved(15), vec![9, 8]),
            ],
        },
    )
    .expect("old1");
    let delta1 = encode_row_part(
        1,
        &RowPart {
            version: None,
            columns: vec![
                col(1, ColumnFlag::Erased, vec![]),
                col(2, ColumnFlag::Empty, vec![]),
            ],
        },
    )
    .expect("delta1");
    let merged1 = merge_row_part(1, &old1, &delta1, false).expect("merge1");
    assert_eq!(
        decode_row_part(1, &merged1),
        Ok(RowPart {
            version: None,
            columns: vec![
                col(1, ColumnFlag::Erased, vec![]),
                col(2, ColumnFlag::Empty, vec![]),
                col(5, ColumnFlag::Reserved(15), vec![9, 8]),
            ],
        })
    );
    assert_eq!(
        merge_row_part(1, &old1, &delta0_v9, true),
        Err(RowError::BadRowVersion)
    );
    assert_eq!(
        merge_row_part(128, &old1, &delta1, true),
        Err(RowError::BadRowPartNumber)
    );
}

#[test]
fn remaining_row_error_paths() {
    // Bad varint on an array item length.
    let int_arr = ColumnType::Array(ScalarType::Int);
    assert_eq!(
        decode_cell(int_arr, &[0x02, 0x01, 0x80, 0x00]),
        Err(RowError::NonCanonical)
    );
    assert_eq!(
        decode_cell(int_arr, &[0x02, 0x01, 0x80]),
        Err(RowError::Truncated)
    );

    // Short seals inside decode_row_part (43 bytes for SealedKey, 35 for SealedKeyList).
    let mut short_key = vec![0x01];
    put_var_u64((5_u64 << 4) | 2, &mut short_key);
    put_bytes(&[0xAA; 43], &mut short_key);
    assert_eq!(
        decode_row_part(1, &short_key),
        Err(RowError::SealTooShort { column: 5 })
    );

    let mut short_list = vec![0x01];
    put_var_u64((6_u64 << 4) | 3, &mut short_list);
    put_bytes(&[0xBB; 35], &mut short_list);
    assert_eq!(
        decode_row_part(1, &short_list),
        Err(RowError::SealTooShort { column: 6 })
    );

    // Corrupt old_part_bytes in merge_row_part.
    assert_eq!(
        merge_row_part(0, &[], &[0x00], false),
        Err(RowError::Truncated)
    );
    assert_eq!(
        merge_row_part(1, &[0x00, 0x00], &[0x00], false),
        Err(RowError::TrailingBytes)
    );
}

#[test]
fn remaining_json_error_paths() {
    // Bad varint on tag-5 decimal scale.
    assert_eq!(
        decode_json(&[0x05, 0x80, 0x00]),
        Err(RowError::NonCanonical)
    );
    assert_eq!(decode_json(&[0x05, 0x80]), Err(RowError::Truncated));

    // Invalid UTF-8 or truncated bytes on tag-8 object key.
    assert_eq!(
        decode_json(&[0x08, 0x01, 0x01, 0xFF, 0x00]),
        Err(RowError::InvalidUtf8)
    );
    assert_eq!(
        decode_json(&[0x08, 0x01, 0x02, 0x61]),
        Err(RowError::Truncated)
    );

    let bad_syntax = [
        "[1",
        "{\"a\":1",
        "{\"a\"",
        "[1 2]",
        "{\"a\":1 \"b\":2}",
        "\"\\u12",
        "\"abc",
        "\"\\",
        "\"\\uD800\\x\"",
        "\"\\uD800\\u123\"",
        "\"\\uD800\\uZZZZ\"",
        "1x",
        "1e999999999x",
        "nul",
        "fals",
        "tru",
        "{\"a\" 1}",
    ];
    for input in bad_syntax {
        assert_eq!(
            parse_and_encode_json(input),
            Err(RowError::BadJsonSyntax),
            "expected BadJsonSyntax for {input:?}"
        );
    }
}

#[test]
fn fifty_thousand_seeded_random_rows_round_trip_and_truncations() {
    let mut rng = Rng(0x2026_1231_0001_0008);
    let edge_ids = [1_u16, 2, 127, 128, 300, 16_384, 65_534, 65_535];

    for i in 0..50_000_usize {
        let part_no = if i % 5 == 0 {
            0_u8
        } else {
            1 + u8::try_from(rng.usize_below(127)).expect("part")
        };
        let version = if part_no == 0 {
            let v = match i % 20 {
                0 => 1,
                5 => 128,
                10 => u64::MAX,
                _ => rng.next_u64() | 1,
            };
            Some(v)
        } else {
            None
        };

        let col_count = rng.usize_below(6);
        let mut ids = Vec::with_capacity(col_count);
        while ids.len() < col_count {
            let id = if rng.usize_below(4) == 0 {
                edge_ids[rng.usize_below(edge_ids.len())]
            } else {
                1 + u16::try_from(rng.usize_below(65_535)).expect("id")
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids.sort_unstable();

        let columns = ids
            .into_iter()
            .map(|id| {
                let (flag, bytes) = match rng.usize_below(8) {
                    0 => {
                        let len = rng.usize_below(6);
                        (ColumnFlag::Plain, rng.bytes(len))
                    }
                    1 => (ColumnFlag::Empty, Vec::new()),
                    2 => {
                        let len = 44 + rng.usize_below(8);
                        (ColumnFlag::SealedKey, rng.bytes(len))
                    }
                    3 => {
                        let len = 36 + rng.usize_below(8);
                        (ColumnFlag::SealedKeyList, rng.bytes(len))
                    }
                    4 => (ColumnFlag::Erased, Vec::new()),
                    5 => {
                        let len = rng.usize_below(6);
                        (ColumnFlag::StoredElsewhere, rng.bytes(len))
                    }
                    _ => {
                        let rf = 6 + u8::try_from(rng.usize_below(10)).expect("rf");
                        let len = rng.usize_below(6);
                        (ColumnFlag::Reserved(rf), rng.bytes(len))
                    }
                };
                col(id, flag, bytes)
            })
            .collect();

        let part = RowPart { version, columns };
        let encoded = encode_row_part(part_no, &part)
            .unwrap_or_else(|e| panic!("random row {i} part {part_no} encode failed: {e}"));
        let decoded = decode_row_part(part_no, &encoded)
            .unwrap_or_else(|e| panic!("random row {i} part {part_no} decode failed: {e}"));
        assert_eq!(decoded, part, "random row {i} round trip");

        for cut in 0..encoded.len() {
            assert!(
                decode_row_part(part_no, &encoded[..cut]).is_err(),
                "random row {i} cut at {cut}/{} was accepted",
                encoded.len()
            );
        }

        let mut trailing = encoded;
        trailing.push(0x00);
        assert_eq!(
            decode_row_part(part_no, &trailing),
            Err(RowError::TrailingBytes),
            "random row {i} trailing byte"
        );
    }
}

// ---------------------------------------------------------------------------
// 6. Error Display, Debug and privacy
// ---------------------------------------------------------------------------

#[test]
fn row_error_display_debug_and_privacy() {
    let all_variants = [
        RowError::Truncated,
        RowError::TrailingBytes,
        RowError::NonCanonical,
        RowError::VarintOverflow,
        RowError::ScaleOutOfRange,
        RowError::Overflow,
        RowError::Nan,
        RowError::InvalidUtf8,
        RowError::NotNfc,
        RowError::TypeMismatch,
        RowError::TooDeep,
        RowError::DuplicateJsonKey,
        RowError::BadJsonSyntax,
        RowError::BadJsonTag,
        RowError::BadRowPartNumber,
        RowError::BadRowVersion,
        RowError::BadColumnId,
        RowError::BadColumnFlag {
            column: 12,
            flag: 16,
        },
        RowError::NonEmptyFlagBytes { column: 13 },
        RowError::SealTooShort { column: 14 },
        RowError::ReservedFlag {
            column: 15,
            flag: 9,
        },
    ];
    for err in all_variants {
        let disp = err.to_string();
        let dbg = format!("{err:?}");
        assert!(!disp.is_empty(), "empty Display for {err:?}");
        assert_eq!(disp, dbg, "Display and Debug must match");
        assert!(err.source().is_none());
    }

    // Sentinel values passed into failing operations must never leak into error text.
    let secret_text = "secret-marker";
    let secret_num = "987654321";
    let err_json = parse_and_encode_json("{\"secret-marker\":987654321,\"secret-marker\":1}")
        .expect_err("duplicate key");
    let err_bad_json =
        parse_and_encode_json("{\"secret-marker\":987654321").expect_err("bad syntax");
    let err_not_nfc = decode_cell(
        ColumnType::Scalar(ScalarType::Text),
        b"secret-markere\xcc\x81",
    )
    .expect_err("not nfc");
    let err_utf8 = decode_cell(
        ColumnType::Scalar(ScalarType::Text),
        b"secret-marker\xde\xad\xbe\xef",
    )
    .expect_err("invalid utf8");
    let err_num_overflow = checked_mul_i64(987_654_321, i64::MAX).expect_err("overflow");

    for err in [
        err_json,
        err_bad_json,
        err_not_nfc,
        err_utf8,
        err_num_overflow,
    ] {
        let text = format!("{err} | {err:?}");
        assert!(!text.contains(secret_text), "leaked secret text: {text}");
        assert!(!text.contains(secret_num), "leaked secret number: {text}");
        assert!(!text.contains("deadbeef"), "leaked raw hex: {text}");
    }
}

// ---------------------------------------------------------------------------
// 7. Round 1 review (S1, L1) and mutant-killing regressions
// ---------------------------------------------------------------------------

const ASYMMETRIC_POWERS_OF_TWO: &[(i32, &str, u64)] = &[
    (-1017, "7.120236347223045e-307", 0x0060_0000_0000_0000),
    (-1007, "7.291122019556398e-304", 0x0100_0000_0000_0000),
    (-957, "8.209073602596753e-289", 0x0420_0000_0000_0000),
    (-921, "5.641232424577593e-278", 0x0660_0000_0000_0000),
    (-808, "5.858190679279809e-244", 0x0d70_0000_0000_0000),
    (-791, "7.678447687145631e-239", 0x0e80_0000_0000_0000),
    (-788, "6.142758149716505e-238", 0x0eb0_0000_0000_0000),
    (-778, "6.290184345309701e-235", 0x0f50_0000_0000_0000),
    (-705, "5.940911144672375e-213", 0x13e0_0000_0000_0000),
    (-695, "6.083493012144512e-210", 0x1480_0000_0000_0000),
    (-662, "5.225680706521042e-200", 0x1690_0000_0000_0000),
    (-652, "5.351097043477547e-197", 0x1730_0000_0000_0000),
    (-549, "5.426657103235053e-166", 0x1da0_0000_0000_0000),
    (-509, "5.966672584960166e-154", 0x2020_0000_0000_0000),
    (-496, "4.887898181599368e-150", 0x20f0_0000_0000_0000),
    (-489, "6.256509672447191e-148", 0x2160_0000_0000_0000),
    (-383, "5.075883674631299e-116", 0x2800_0000_0000_0000),
    (-366, "6.653062250012736e-111", 0x2910_0000_0000_0000),
    (-296, "7.854549544476363e-90", 0x2d70_0000_0000_0000),
    (-140, "7.174648137343064e-43", 0x3730_0000_0000_0000),
    (-97, "6.310887241768095e-30", 0x39e0_0000_0000_0000),
    (-77, "6.617444900424222e-24", 0x3b20_0000_0000_0000),
    (-44, "5.684341886080802e-14", 0x3d30_0000_0000_0000),
    (-24, "5.960464477539063e-08", 0x3e70_0000_0000_0000),
    (89, "6.189700196426902e+26", 0x4580_0000_0000_0000),
    (122, "5.316911983139664e+36", 0x4790_0000_0000_0000),
    (132, "5.444517870735016e+39", 0x4830_0000_0000_0000),
    (172, "5.986310706507379e+51", 0x4ab0_0000_0000_0000),
    (182, "6.129982163463556e+54", 0x4b50_0000_0000_0000),
    (275, "6.070840288205404e+82", 0x5120_0000_0000_0000),
    (305, "6.518515124270356e+91", 0x5300_0000_0000_0000),
    (345, "7.167183174968974e+103", 0x5580_0000_0000_0000),
    (378, "6.156563468186638e+113", 0x5790_0000_0000_0000),
    (398, "6.455624695217272e+119", 0x58d0_0000_0000_0000),
    (405, "8.263199609878108e+121", 0x5940_0000_0000_0000),
    (481, "6.243497100631985e+144", 0x5e00_0000_0000_0000),
    (534, "5.623642243178996e+160", 0x6150_0000_0000_0000),
    (544, "5.758609657015292e+163", 0x61f0_0000_0000_0000),
    (554, "5.896816288783659e+166", 0x6290_0000_0000_0000),
    (574, "6.183260036827614e+172", 0x63d0_0000_0000_0000),
    (594, "6.483618076376552e+178", 0x6510_0000_0000_0000),
    (710, "5.386379163185535e+213", 0x6c50_0000_0000_0000),
    (803, "5.334411546303884e+241", 0x7220_0000_0000_0000),
    (863, "6.150157786156811e+259", 0x75e0_0000_0000_0000),
    (896, "5.282945311356653e+269", 0x77f0_0000_0000_0000),
    (976, "6.386688990511104e+293", 0x7cf0_0000_0000_0000),
];

#[test]
fn s1_asymmetric_powers_of_two_encode_and_reject_tag_five() {
    assert_eq!(ASYMMETRIC_POWERS_OF_TWO.len(), 46);
    for &(k, text, bits) in ASYMMETRIC_POWERS_OF_TWO {
        assert_eq!(2.0_f64.powi(k).to_bits(), bits, "expected bits for 2^{k}");
        let mut want_pos = vec![0x04];
        want_pos.extend_from_slice(&bits.to_be_bytes());
        assert_eq!(
            parse_and_encode_json(text),
            Ok(want_pos),
            "2^{k} ({text}) must encode as tag 4 float"
        );
        let neg_text = format!("-{text}");
        let mut want_neg = vec![0x04];
        want_neg.extend_from_slice(&(bits | (1_u64 << 63)).to_be_bytes());
        assert_eq!(
            parse_and_encode_json(&neg_text),
            Ok(want_neg),
            "-2^{k} ({neg_text}) must encode as tag 4 float"
        );
    }

    // Exact neighbor right below 2^-24 rounds to 0x3e6fffffffffffff, not 2^-24.
    assert_eq!(
        parse_and_encode_json("5.960464477539062e-08"),
        Ok(decode_hex("043e6fffffffffffff"))
    );

    // All 8 signed powers of two inside decimal bounds must reject tag 5 and JsonValue::Decimal.
    let in_bounds: &[(i128, u8, &str)] = &[
        (5_684_341_886_080_802, 29, "051d071431e0fae6d722"),
        (-5_684_341_886_080_802, 29, "051d07ebce1f051928de"),
        (5_960_464_477_539_063, 23, "051707152d02c7e14af7"),
        (-5_960_464_477_539_063, 23, "051707ead2fd381eb509"),
        (
            618_970_019_642_690_200_000_000_000,
            0,
            "05000c020000000000000e904bf000",
        ),
        (
            -618_970_019_642_690_200_000_000_000,
            0,
            "05000cfdfffffffffffff16fb41000",
        ),
        (
            5_316_911_983_139_664_000_000_000_000_000_000_000,
            0,
            "050010040000000000001b8f41886072000000",
        ),
        (
            -5_316_911_983_139_664_000_000_000_000_000_000_000,
            0,
            "050010fbffffffffffffe470be779f8e000000",
        ),
    ];
    for &(unscaled, scale, hex) in in_bounds {
        assert_eq!(
            decode_json(&decode_hex(hex)),
            Err(RowError::NonCanonical),
            "decode_json({hex}) must reject tag 5"
        );
        assert_eq!(
            encode_json(&JsonValue::Decimal { unscaled, scale }),
            Err(RowError::NonCanonical),
            "encode_json({unscaled}, {scale}) must reject Decimal"
        );
    }
}

#[test]
fn nfc_json_all_entries_match_unicode_17() {
    let text_ty = ColumnType::Scalar(ScalarType::Text);
    let root = RawJsonParser::parse(NFC_JSON);
    assert_eq!(root.field("unicode").as_str(), "17.0.0");

    for section in ["changes", "pairs", "mixed"] {
        let rows = root.field(section).as_array();
        for (idx, row) in rows.iter().enumerate() {
            let pair = row.as_array();
            let src = parse_codepoints(pair[0].as_str());
            let dst = parse_codepoints(pair[1].as_str());
            assert_eq!(
                encode_cell(text_ty, &CellValue::Text(src.clone())),
                Ok(dst.as_bytes().to_vec()),
                "nfc.json {section}[{idx}] encode src"
            );
            let expected_src_decode = if src == dst {
                Ok(CellValue::Text(dst.clone()))
            } else {
                Err(RowError::NotNfc)
            };
            assert_eq!(
                decode_cell(text_ty, src.as_bytes()),
                expected_src_decode,
                "nfc.json {section}[{idx}] decode src"
            );
            assert_eq!(
                decode_cell(text_ty, dst.as_bytes()),
                Ok(CellValue::Text(dst)),
                "nfc.json {section}[{idx}] decode dst"
            );
        }
    }
}

#[test]
fn round_one_mutant_regression_assertions() {
    assert_eq!(parse_and_encode_json("2e308"), Err(RowError::Overflow));

    let dec1 = parse_and_encode_json("1.0000000000000011").expect("1.0000000000000011");
    assert_eq!(dec1, decode_hex("0510072386f26fc1000b"));
    assert_eq!(
        decode_json(&dec1),
        Ok(JsonValue::Decimal {
            unscaled: 10_000_000_000_000_011,
            scale: 16,
        })
    );

    let dec2 = parse_and_encode_json("288230376151714430.0").expect("288230376151714430.0");
    assert_eq!(dec2, decode_hex("0500080400000000000a7e"));
    assert_eq!(
        decode_json(&dec2),
        Ok(JsonValue::Decimal {
            unscaled: 288_230_376_151_714_430,
            scale: 0,
        })
    );

    let flt = parse_and_encode_json("288230376151712830.0").expect("288230376151712830.0");
    assert_eq!(flt, decode_hex("044390000000000011"));
    assert_json_eq(
        &decode_json(&flt).expect("decode float"),
        &JsonValue::Float(2.882_303_761_517_128_3e17),
        "288230376151712830.0",
    );

    assert_eq!(decode_json(&[8, 2, 0, 99]), Err(RowError::Truncated));

    let delta0_v9 = encode_row_part(
        0,
        &RowPart {
            version: Some(9),
            columns: vec![col(2, ColumnFlag::Empty, vec![])],
        },
    )
    .expect("delta0_v9");
    assert_eq!(
        merge_row_part(1, &[], &delta0_v9, true),
        Err(RowError::BadRowVersion)
    );
    assert_eq!(
        merge_row_part(1, &[], &[], true),
        Err(RowError::BadRowVersion)
    );
}
