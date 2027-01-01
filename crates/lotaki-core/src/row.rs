//! Canonical row part, column flag, scalar cell and array encoding.

pub use crate::json::{JsonValue, decode_json, encode_json, parse_and_encode_json};
use CellValue as V;
use ColumnFlag as F;
use ColumnRead as R;
use ColumnType as T;
use RowError as E;
use ScalarType as S;
use lotaki_store::key::{Decimal, is_nfc_17, nfc_17};
use std::collections::BTreeMap;
use std::fmt::{self, Debug, Display, Formatter};

pub(crate) const TEN_POW_38: u128 = 10_u128.pow(38);
const MAX_PART_NO: u8 = 127;

pub(crate) fn ensure(ok: bool, err: RowError) -> Result<(), RowError> {
    ok.then_some(()).ok_or(err)
}
pub(crate) fn low_byte(v: u64) -> u8 {
    let [b, ..] = v.to_le_bytes();
    b
}
pub(crate) fn usize_len(len: usize) -> u64 {
    len as u64
}
pub(crate) fn to_len(v: u64) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}
pub(crate) fn take_count(input: &mut &[u8], shift: u32) -> Result<usize, RowError> {
    let count = to_len(take_var_u64(input)?);
    ensure(count <= (input.len() >> shift), RowError::Truncated)?;
    Ok(count)
}

/// Writes `v` 7 bits at a time, lowest first, in shortest form (1 to 10 bytes).
pub fn put_var_u64(mut v: u64, out: &mut Vec<u8>) {
    while v > 0x7F {
        out.push((low_byte(v) & 0x7F) | 0x80);
        v >>= 7;
    }
    out.push(low_byte(v));
}

/// Reads a canonical unsigned 64-bit varint and advances `input`.
pub fn take_var_u64(input: &mut &[u8]) -> Result<u64, RowError> {
    let (mut val, mut shift) = (0_u64, 0_u32);
    loop {
        let (&b, rest) = input.split_first().ok_or(RowError::Truncated)?;
        *input = rest;
        if shift == 63 {
            ensure(b <= 0x01, RowError::VarintOverflow)?;
            ensure(b == 0x01, RowError::NonCanonical)?;
            return Ok(val | (1_u64 << 63));
        }
        val |= u64::from(b & 0x7F) << shift;
        if b < 0x80 {
            ensure(b != 0 || shift == 0, RowError::NonCanonical)?;
            return Ok(val);
        }
        shift = shift.wrapping_add(7);
    }
}

/// Writes a zigzag-encoded signed 64-bit integer (`0 -> 0, -1 -> 1, 1 -> 2, -2 -> 3`).
pub fn put_var_i64(v: i64, out: &mut Vec<u8>) {
    put_var_u64((v.cast_unsigned() << 1) ^ (v >> 63).cast_unsigned(), out);
}

/// Reads a zigzag-encoded signed 64-bit integer and advances `input`.
pub fn take_var_i64(input: &mut &[u8]) -> Result<i64, RowError> {
    let zz = take_var_u64(input)?;
    Ok(((zz >> 1) ^ (zz & 1).wrapping_neg()).cast_signed())
}

/// Writes `bytes` prefixed by its length as a canonical varint.
pub fn put_bytes(bytes: &[u8], out: &mut Vec<u8>) {
    put_var_u64(usize_len(bytes.len()), out);
    out.extend_from_slice(bytes);
}

/// Reads length-prefixed bytes, checking remaining input length before slicing.
pub fn take_bytes<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], RowError> {
    let len = to_len(take_var_u64(input)?);
    let (head, rest) = input.split_at_checked(len).ok_or(RowError::Truncated)?;
    *input = rest;
    Ok(head)
}

pub(crate) fn put_minimal_signed(v: i128, out: &mut Vec<u8>) {
    let be = v.to_be_bytes();
    let mut slice = be.as_slice();
    while let [a, rest @ ..] = slice
        && let [b, ..] = rest
        && ((*a == 0x00 && b & 0x80 == 0) || (*a == 0xFF && b & 0x80 != 0))
    {
        slice = rest;
    }
    out.extend_from_slice(slice);
}

pub(crate) fn take_minimal_signed(bytes: &[u8]) -> Result<i128, RowError> {
    let (&a, rest) = bytes.split_first().ok_or(RowError::Truncated)?;
    ensure(bytes.len() <= 16, RowError::Overflow)?;
    if let Some(&b) = rest.first() {
        let dup = (a == 0x00 && b & 0x80 == 0) || (a == 0xFF && b & 0x80 != 0);
        ensure(!dup, RowError::NonCanonical)?;
    }
    let init = if a & 0x80 != 0 { -1_i128 } else { 0_i128 };
    Ok(bytes.iter().fold(init, |v, &x| (v << 8) | i128::from(x)))
}

/// The nine scalar types that can stand in a cell or inside an array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScalarType {
    /// Boolean value (array tag `1`).
    Bool,
    /// Signed 64-bit integer (array tag `2`).
    Int,
    /// Days since 1970-01-01 (array tag `3`).
    Date,
    /// Microseconds since 1970-01-01 UTC (array tag `4`).
    Time,
    /// 64-bit IEEE-754 floating-point number (array tag `5`).
    Float,
    /// Fixed-scale base-10 decimal (array tag `6`).
    Decimal {
        /// Number of digits after the decimal point.
        scale: u8,
    },
    /// Unicode 17.0.0 NFC UTF-8 text (array tag `7`).
    Text,
    /// Raw byte sequence (array tag `8`).
    Bytes,
    /// 16-byte UUID (array tag `9`).
    Uuid,
}

impl ScalarType {
    /// Returns the `format.md#values` array item tag (`1..=9`).
    #[must_use]
    pub const fn array_tag(self) -> u8 {
        match self {
            Self::Bool => 1,
            Self::Int => 2,
            Self::Date => 3,
            Self::Time => 4,
            Self::Float => 5,
            Self::Decimal { .. } => 6,
            Self::Text => 7,
            Self::Bytes => 8,
            Self::Uuid => 9,
        }
    }
}

/// Column type for encoding and decoding a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColumnType {
    /// Single scalar value.
    Scalar(ScalarType),
    /// Array of nullable scalar values.
    Array(ScalarType),
    /// Canonical JSON document.
    Json,
}

fn check_scale(ty: ColumnType) -> Result<(), E> {
    let sc = match ty {
        T::Scalar(S::Decimal { scale }) | T::Array(S::Decimal { scale }) => scale,
        _ => 0,
    };
    ensure(sc <= Decimal::MAX_SCALE, E::ScaleOutOfRange)
}

/// Checked `i64` addition returning `RowError::Overflow` on overflow.
pub fn checked_add_i64(a: i64, b: i64) -> Result<i64, RowError> {
    a.checked_add(b).ok_or(RowError::Overflow)
}
/// Checked `i64` subtraction returning `RowError::Overflow` on overflow.
pub fn checked_sub_i64(a: i64, b: i64) -> Result<i64, RowError> {
    a.checked_sub(b).ok_or(RowError::Overflow)
}
/// Checked `i64` multiplication returning `RowError::Overflow` on overflow.
pub fn checked_mul_i64(a: i64, b: i64) -> Result<i64, RowError> {
    a.checked_mul(b).ok_or(RowError::Overflow)
}

fn finish_dec(u: Option<i128>, scale: u8) -> Result<Decimal, RowError> {
    Decimal::new(u.ok_or(RowError::Overflow)?, scale).map_err(|_| RowError::Overflow)
}

/// Checked `Decimal` addition returning `RowError::TypeMismatch` on scale mismatch
/// or `RowError::Overflow` when the result exceeds 38 digits.
pub fn checked_add_decimal(a: Decimal, b: Decimal) -> Result<Decimal, RowError> {
    ensure(a.scale() == b.scale(), RowError::TypeMismatch)?;
    finish_dec(a.unscaled().checked_add(b.unscaled()), a.scale())
}
/// Checked `Decimal` subtraction returning `RowError::TypeMismatch` on scale mismatch
/// or `RowError::Overflow` when the result exceeds 38 digits.
pub fn checked_sub_decimal(a: Decimal, b: Decimal) -> Result<Decimal, RowError> {
    ensure(a.scale() == b.scale(), RowError::TypeMismatch)?;
    finish_dec(a.unscaled().checked_sub(b.unscaled()), a.scale())
}
/// Checked `Decimal` multiplication by an `i64` returning `RowError::Overflow`
/// when the result exceeds 38 digits.
pub fn checked_mul_decimal_int(a: Decimal, rhs: i64) -> Result<Decimal, RowError> {
    finish_dec(a.unscaled().checked_mul(i128::from(rhs)), a.scale())
}

/// Decoded value stored in a single column cell.
#[derive(Clone, Debug, PartialEq)]
pub enum CellValue {
    /// Boolean value.
    Bool(bool),
    /// Signed 64-bit integer.
    Int(i64),
    /// Days since 1970-01-01.
    Date(i32),
    /// Microseconds since 1970-01-01 UTC.
    Time(i64),
    /// 64-bit IEEE-754 floating-point number.
    Float(f64),
    /// Fixed-scale decimal value.
    Decimal(Decimal),
    /// UTF-8 text normalized to Unicode 17.0.0 NFC.
    Text(String),
    /// Raw byte string.
    Bytes(Vec<u8>),
    /// 16-byte UUID.
    Uuid([u8; 16]),
    /// Array of nullable scalar values.
    Array(Vec<Option<CellValue>>),
    /// Canonical JSON value.
    Json(JsonValue),
}

fn encode_scalar(ty: ScalarType, value: &CellValue, out: &mut Vec<u8>) -> Result<(), E> {
    match (ty, value) {
        (S::Bool, V::Bool(v)) => out.push(u8::from(*v)),
        (S::Int, V::Int(v)) | (S::Time, V::Time(v)) => put_var_i64(*v, out),
        (S::Date, V::Date(v)) => put_var_i64(i64::from(*v), out),
        (S::Float, V::Float(v)) => {
            ensure(!v.is_nan(), E::Nan)?;
            out.extend_from_slice(&v.to_bits().to_be_bytes());
        }
        (S::Decimal { scale }, V::Decimal(d)) if d.scale() == scale => {
            put_minimal_signed(d.unscaled(), out);
        }
        (S::Text, V::Text(s)) => out.extend_from_slice(nfc_17(s).as_bytes()),
        (S::Bytes, V::Bytes(b)) => out.extend_from_slice(b),
        (S::Uuid, V::Uuid(b)) => out.extend_from_slice(b),
        _ => return Err(E::TypeMismatch),
    }
    Ok(())
}

fn take_fixed<const N: usize>(bytes: &[u8]) -> Result<[u8; N], E> {
    let (raw, rest) = bytes.split_first_chunk::<N>().ok_or(E::Truncated)?;
    ensure(rest.is_empty(), E::TrailingBytes)?;
    Ok(*raw)
}

fn decode_scalar(ty: ScalarType, bytes: &[u8]) -> Result<CellValue, E> {
    match ty {
        S::Bool => match bytes {
            [] => Err(E::Truncated),
            [0] => Ok(V::Bool(false)),
            [1] => Ok(V::Bool(true)),
            [_] => Err(E::NonCanonical),
            _ => Err(E::TrailingBytes),
        },
        S::Int | S::Time | S::Date => {
            let mut rest = bytes;
            let v = take_var_i64(&mut rest)?;
            ensure(rest.is_empty(), E::TrailingBytes)?;
            match ty {
                S::Int => Ok(V::Int(v)),
                S::Time => Ok(V::Time(v)),
                _ => i32::try_from(v).map(V::Date).map_err(|_| E::Overflow),
            }
        }
        S::Float => {
            let v = f64::from_be_bytes(take_fixed::<8>(bytes)?);
            ensure(!v.is_nan(), E::Nan)?;
            Ok(V::Float(v))
        }
        S::Decimal { scale } => Decimal::new(take_minimal_signed(bytes)?, scale)
            .map(V::Decimal)
            .map_err(|_| E::Overflow),
        S::Text => {
            let s = std::str::from_utf8(bytes).map_err(|_| E::InvalidUtf8)?;
            ensure(is_nfc_17(s), E::NotNfc)?;
            Ok(V::Text(s.to_owned()))
        }
        S::Bytes => Ok(V::Bytes(bytes.to_vec())),
        S::Uuid => Ok(V::Uuid(take_fixed::<16>(bytes)?)),
    }
}

/// Encodes `value` according to `ty` in its canonical cell form.
pub fn encode_cell(ty: ColumnType, value: &CellValue) -> Result<Vec<u8>, E> {
    check_scale(ty)?;
    match (ty, value) {
        (T::Scalar(s), _) => {
            let mut out = Vec::new();
            encode_scalar(s, value, &mut out)?;
            Ok(out)
        }
        (T::Array(item_ty), V::Array(items)) => {
            let (mut out, mut buf) = (vec![item_ty.array_tag()], Vec::new());
            put_var_u64(usize_len(items.len()), &mut out);
            for item in items {
                match item {
                    None => out.push(0),
                    Some(v) => {
                        buf.clear();
                        encode_scalar(item_ty, v, &mut buf)?;
                        put_var_u64(usize_len(buf.len()).wrapping_add(1), &mut out);
                        out.extend_from_slice(&buf);
                    }
                }
            }
            Ok(out)
        }
        (T::Json, V::Json(v)) => encode_json(v),
        _ => Err(E::TypeMismatch),
    }
}

/// Decodes canonical cell bytes according to `ty`.
pub fn decode_cell(ty: ColumnType, bytes: &[u8]) -> Result<CellValue, E> {
    check_scale(ty)?;
    match ty {
        T::Scalar(s) => decode_scalar(s, bytes),
        T::Array(item_ty) => {
            let (&tag, mut rest) = bytes.split_first().ok_or(E::Truncated)?;
            ensure(tag == item_ty.array_tag(), E::TypeMismatch)?;
            let n = take_count(&mut rest, 0)?;
            let mut items = Vec::with_capacity(n);
            for _ in 0..n {
                let raw = take_var_u64(&mut rest)?;
                if raw == 0 {
                    items.push(None);
                } else {
                    let (b, a) = rest
                        .split_at_checked(to_len(raw.wrapping_sub(1)))
                        .ok_or(E::Truncated)?;
                    rest = a;
                    items.push(Some(decode_scalar(item_ty, b)?));
                }
            }
            ensure(rest.is_empty(), E::TrailingBytes)?;
            Ok(V::Array(items))
        }
        T::Json => decode_json(bytes).map(V::Json),
    }
}

/// The 4-bit column flag in a row part (`0..=15`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColumnFlag {
    /// Flag `0`: plain cell bytes.
    Plain,
    /// Flag `1`: empty (null), with no length and no bytes.
    Empty,
    /// Flag `2`: single-key sealed value (at least 44 bytes).
    SealedKey,
    /// Flag `3`: key-list sealed value (at least 36 bytes).
    SealedKeyList,
    /// Flag `4`: erased value, with no length and no bytes.
    Erased,
    /// Flag `5`: phase-10 row-entry marker with length and bytes.
    StoredElsewhere,
    /// Flags `6..=15`: reserved flag carrying length and bytes kept on copy.
    Reserved(u8),
}

const FLAG_MAP: [ColumnFlag; 6] = [
    F::Plain,
    F::Empty,
    F::SealedKey,
    F::SealedKeyList,
    F::Erased,
    F::StoredElsewhere,
];

fn flag_nibble(column: u16, flag: ColumnFlag) -> Result<u8, E> {
    match flag {
        F::Reserved(f) if (6..=15).contains(&f) => Ok(f),
        F::Reserved(f) => Err(E::BadColumnFlag { column, flag: f }),
        other => {
            let pos = FLAG_MAP.iter().position(|&x| x == other).unwrap_or(0);
            Ok(u8::try_from(pos).unwrap_or(0))
        }
    }
}

fn flag_from_nibble(n: u8) -> ColumnFlag {
    FLAG_MAP
        .get(usize::from(n))
        .copied()
        .unwrap_or(F::Reserved(n))
}

fn is_empty_flag(flag: ColumnFlag) -> bool {
    matches!(flag, F::Empty | F::Erased)
}

fn check_empty(col: &RawColumn) -> Result<(), E> {
    ensure(
        col.bytes.is_empty(),
        E::NonEmptyFlagBytes { column: col.id },
    )
}

fn check_seal_len(col: &RawColumn) -> Result<(), E> {
    // SealedKey: 16 key ID + 12 nonce + 16 tag = 44; SealedKeyList: 8 list ID + 12 nonce + 16 tag = 36.
    let min = match col.flag {
        F::SealedKey => 44,
        F::SealedKeyList => 36,
        _ => 0,
    };
    ensure(col.bytes.len() >= min, E::SealTooShort { column: col.id })
}

/// Result of reading a `RawColumn` under a `ColumnType`.
#[derive(Clone, Debug, PartialEq)]
pub enum ColumnRead<'a> {
    /// Decoded plain cell value.
    Value(CellValue),
    /// Empty (null) column.
    Empty,
    /// Erased column.
    Erased,
    /// Raw single-key sealed payload.
    SealedKey(&'a [u8]),
    /// Raw key-list sealed payload.
    SealedKeyList(&'a [u8]),
    /// Raw phase-10 stored-elsewhere marker bytes.
    StoredElsewhere(&'a [u8]),
}

/// One encoded column entry inside a `RowPart`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawColumn {
    /// Column number (`1..=65_535`), strictly ascending inside a row part.
    pub id: u16,
    /// Column flag (`0..=15`).
    pub flag: ColumnFlag,
    /// Raw column payload (empty for `Empty` and `Erased`).
    pub bytes: Vec<u8>,
}

impl RawColumn {
    /// Interprets this column under `ty`, checking scale, flag payload rules and seal lengths.
    pub fn read(&self, ty: ColumnType) -> Result<ColumnRead<'_>, E> {
        check_scale(ty)?;
        match self.flag {
            F::Plain => decode_cell(ty, &self.bytes).map(R::Value),
            F::Empty => check_empty(self).map(|()| R::Empty),
            F::Erased => check_empty(self).map(|()| R::Erased),
            F::SealedKey => check_seal_len(self).map(|()| R::SealedKey(&self.bytes)),
            F::SealedKeyList => check_seal_len(self).map(|()| R::SealedKeyList(&self.bytes)),
            F::StoredElsewhere => Ok(R::StoredElsewhere(&self.bytes)),
            F::Reserved(f) => Err(E::ReservedFlag {
                column: self.id,
                flag: flag_nibble(self.id, F::Reserved(f))?,
            }),
        }
    }
}

/// A decoded row part (`0..=127`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowPart {
    /// Row version (`>= 1`) for part `0`, or `None` for parts `1..=127`.
    pub version: Option<u64>,
    /// Columns ordered by strictly ascending `id`.
    pub columns: Vec<RawColumn>,
}

/// Encodes `part` for `part_no` (`0..=127`) in canonical row-part form.
pub fn encode_row_part(part_no: u8, part: &RowPart) -> Result<Vec<u8>, E> {
    ensure(part_no <= MAX_PART_NO, E::BadRowPartNumber)?;
    let mut out = Vec::new();
    if part_no == 0 {
        put_var_u64(
            part.version.filter(|&v| v >= 1).ok_or(E::BadRowVersion)?,
            &mut out,
        );
    } else {
        ensure(part.version.is_none(), E::BadRowVersion)?;
    }
    put_var_u64(usize_len(part.columns.len()), &mut out);
    let mut prev_id = 0_u16;
    for col in &part.columns {
        ensure(col.id > prev_id, E::BadColumnId)?;
        let nib = flag_nibble(col.id, col.flag)?;
        let step = u64::from(col.id.wrapping_sub(prev_id));
        put_var_u64((step << 4) | u64::from(nib), &mut out);
        if is_empty_flag(col.flag) {
            check_empty(col)?;
        } else {
            check_seal_len(col)?;
            put_bytes(&col.bytes, &mut out);
        }
        prev_id = col.id;
    }
    Ok(out)
}

fn decode_row_part_with_version(has_version: bool, bytes: &[u8]) -> Result<RowPart, E> {
    let mut rest = bytes;
    let version = if has_version {
        let v = take_var_u64(&mut rest)?;
        ensure(v >= 1, E::BadRowVersion)?;
        Some(v)
    } else {
        None
    };
    let count = take_count(&mut rest, 0)?;
    let (mut columns, mut prev_id) = (Vec::with_capacity(count), 0_u64);
    for _ in 0..count {
        let header = take_var_u64(&mut rest)?;
        let step = header >> 4;
        ensure(step != 0, E::BadColumnId)?;
        let id_u64 = prev_id.saturating_add(step);
        let id = u16::try_from(id_u64).map_err(|_| E::BadColumnId)?;
        let flag = flag_from_nibble(low_byte(header) & 0x0F);
        let bytes = if is_empty_flag(flag) {
            vec![]
        } else {
            take_bytes(&mut rest)?.to_vec()
        };
        let col = RawColumn { id, flag, bytes };
        check_seal_len(&col)?;
        columns.push(col);
        prev_id = id_u64;
    }
    ensure(rest.is_empty(), E::TrailingBytes)?;
    Ok(RowPart { version, columns })
}

/// Decodes canonical row-part bytes for `part_no` (`0..=127`).
pub fn decode_row_part(part_no: u8, bytes: &[u8]) -> Result<RowPart, RowError> {
    ensure(part_no <= MAX_PART_NO, RowError::BadRowPartNumber)?;
    decode_row_part_with_version(part_no == 0, bytes)
}

/// Applies a changed-columns delta onto `old_part_bytes` for `part_no` (`0..=127`).
pub fn merge_row_part(
    part_no: u8,
    old_part_bytes: &[u8],
    delta_bytes: &[u8],
    delta_has_version: bool,
) -> Result<Vec<u8>, E> {
    ensure(part_no <= MAX_PART_NO, E::BadRowPartNumber)?;
    ensure(!(part_no > 0 && delta_has_version), E::BadRowVersion)?;
    let old = decode_row_part_with_version(part_no == 0, old_part_bytes)?;
    let delta = decode_row_part_with_version(delta_has_version, delta_bytes)?;
    let mut cols: BTreeMap<_, _> = old.columns.into_iter().map(|c| (c.id, c)).collect();
    cols.extend(delta.columns.into_iter().map(|c| (c.id, c)));
    let version = if delta_has_version {
        delta.version
    } else {
        old.version
    };
    let part = RowPart {
        version,
        columns: cols.into_values().collect(),
    };
    encode_row_part(part_no, &part)
}

/// Errors produced when encoding, decoding or validating rows, cells, arrays and JSON.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RowError {
    /// Input ended before the expected bytes were present.
    Truncated,
    /// Unexpected bytes remained after the encoded value.
    TrailingBytes,
    /// Input was not written in its single canonical form.
    NonCanonical,
    /// Unsigned varint exceeded 64 bits.
    VarintOverflow,
    /// Decimal scale exceeded 38.
    ScaleOutOfRange,
    /// Integer, date, decimal or float value exceeded allowed bounds.
    Overflow,
    /// Floating-point value was `NaN`.
    Nan,
    /// Text bytes were not valid UTF-8.
    InvalidUtf8,
    /// Row text was not in Unicode 17.0.0 NFC.
    NotNfc,
    /// Value did not match the declared `ColumnType` or scales differed.
    TypeMismatch,
    /// JSON nesting depth exceeded 100 containers.
    TooDeep,
    /// JSON object contained a duplicate key.
    DuplicateJsonKey,
    /// JSON input did not conform to RFC 8259.
    BadJsonSyntax,
    /// JSON binary tag exceeded 8.
    BadJsonTag,
    /// Row part number exceeded 127.
    BadRowPartNumber,
    /// Row version was missing, zero or present on a non-zero part.
    BadRowVersion,
    /// Column ID was zero, unsorted, duplicated or above 65,535.
    BadColumnId,
    /// In-memory `ColumnFlag::Reserved` value lay outside `6..=15`.
    BadColumnFlag {
        /// Column number carrying the invalid flag.
        column: u16,
        /// Out-of-range flag value.
        flag: u8,
    },
    /// `Empty` or `Erased` column carried non-empty payload bytes.
    NonEmptyFlagBytes {
        /// Column number carrying unexpected bytes.
        column: u16,
    },
    /// Sealed column payload was shorter than its minimum header and tag length.
    SealTooShort {
        /// Column number whose seal payload was too short.
        column: u16,
    },
    /// Caller asked to read a column carrying a reserved flag (`6..=15`).
    ReservedFlag {
        /// Column number carrying the reserved flag.
        column: u16,
        /// Reserved flag value (`6..=15`).
        flag: u8,
    },
}

impl Display for RowError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => to.write_str("row input is truncated"),
            Self::TrailingBytes => to.write_str("row input has trailing bytes"),
            Self::NonCanonical => to.write_str("row value is not canonical"),
            Self::VarintOverflow => to.write_str("varint exceeds 64 bits"),
            Self::ScaleOutOfRange => to.write_str("decimal scale exceeds 38"),
            Self::Overflow => to.write_str("row value overflows allowed bounds"),
            Self::Nan => to.write_str("floating-point value is NaN"),
            Self::InvalidUtf8 => to.write_str("text bytes are not valid UTF-8"),
            Self::NotNfc => to.write_str("row text is not NFC"),
            Self::TypeMismatch => to.write_str("value does not match column type"),
            Self::TooDeep => to.write_str("JSON nesting exceeds maximum depth"),
            Self::DuplicateJsonKey => to.write_str("JSON object contains a duplicate key"),
            Self::BadJsonSyntax => to.write_str("JSON text is not valid RFC 8259"),
            Self::BadJsonTag => to.write_str("JSON value tag is unknown"),
            Self::BadRowPartNumber => to.write_str("row part number is out of range"),
            Self::BadRowVersion => to.write_str("row version is invalid"),
            Self::BadColumnId => to.write_str("column ID is invalid"),
            Self::BadColumnFlag { .. } => to.write_str("column flag is invalid"),
            Self::NonEmptyFlagBytes { .. } => to.write_str("empty or erased column has bytes"),
            Self::SealTooShort { .. } => to.write_str("sealed column payload is too short"),
            Self::ReservedFlag { .. } => to.write_str("column uses a reserved flag"),
        }
    }
}

impl Debug for RowError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, to)
    }
}

impl std::error::Error for RowError {}
