//! Key encoding, Unicode 17.0.0 NFC, and tree-key checks.

use crate::nfc_tables::{CCC_RANGES, COMPOSE, DECOMP_PAIR, DECOMP_SINGLE};
use crate::{Lsn, Table};
use std::fmt::{self, Debug, Display, Formatter};

const MAX_PART: usize = 1_024;
const MAX_KEY: usize = 4_096;
const POINT: [u8; 8] = [0xFF; 8];
const TEN_POW_37: i128 = 10_i128.pow(37);
const TEN_POW_38: u128 = 10_u128.pow(38);
const TABLES: [(Table, u8, &str, u8); 11] = [
    (Table::Meta, 1, "meta", 0),
    (Table::Row, 2, "row", 6),
    (Table::Unique, 3, "unique", 5),
    (Table::Index, 4, "index", 6),
    (Table::Link, 5, "link", 6),
    (Table::Plugin, 6, "plugin", 7),
    (Table::Block, 7, "block", 5),
    (Table::Past, 8, "past", 0),
    (Table::PastOrder, 9, "past_order", 0),
    (Table::Brought, 11, "brought", 0),
    (Table::Once, 12, "once", 0),
];

/// Maps `Table` to its version-0 tree number in `format.md` (`1..=9`, `11`, `12`; `10` is the store's internal `at`).
#[must_use]
pub fn table_number(table: Table) -> u8 {
    TABLES.iter().find(|x| x.0 == table).map_or(0, |x| x.1)
}
/// Inverse of `table_number` (`None` for `0`, `10` and `13..=255`).
#[must_use]
pub fn table_from_number(tree_no: u8) -> Option<Table> {
    TABLES.iter().find(|x| x.1 == tree_no).map(|x| x.0)
}
fn table_name(t: Table) -> &'static str {
    TABLES.iter().find(|x| x.0 == t).map_or("", |x| x.2)
}
fn min_rest(t: Table) -> Option<usize> {
    TABLES
        .iter()
        .find(|x| x.0 == t && x.3 > 0)
        .map(|x| usize::from(x.3))
}

/// Sort order of one column inside a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Ascending order.
    Asc,
    /// Descending order.
    Desc,
}

/// Exact fixed-scale base-10 decimal (`unscaled * 10^-scale`), shared by keys and row cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal {
    unscaled: i128,
    scale: u8,
}

impl Decimal {
    /// Maximum number of base-10 digits in a decimal value.
    pub const MAX_DIGITS: u8 = 38;
    /// Maximum base-10 scale.
    pub const MAX_SCALE: u8 = 38;

    /// Creates a checked decimal value.
    pub fn new(unscaled: i128, scale: u8) -> Result<Self, KeyError> {
        ensure(scale <= Self::MAX_SCALE, KeyError::ScaleOutOfRange)?;
        ensure(
            unscaled.unsigned_abs() < TEN_POW_38,
            KeyError::DecimalOverflow,
        )?;
        Ok(Self { unscaled, scale })
    }

    /// Parses a decimal string at `scale`.
    pub fn parse(text: &str, scale: u8) -> Result<Self, KeyError> {
        ensure(scale <= Self::MAX_SCALE, KeyError::ScaleOutOfRange)?;
        let (neg, s) = text.strip_prefix('-').map_or((false, text), |r| (true, r));
        let (w, fo) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
        let ok = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
        let f = match fo {
            None => "",
            Some(x) if scale > 0 && x.len() <= usize::from(scale) && ok(x) => x,
            _ => return Err(KeyError::BadDecimalText),
        };
        ensure(
            ok(w) && (w.len() == 1 || !w.starts_with('0')),
            KeyError::BadDecimalText,
        )?;
        let pad = std::iter::repeat_n(b'0', usize::from(scale).wrapping_sub(f.len()));
        let mag = w
            .bytes()
            .chain(f.bytes())
            .chain(pad)
            .try_fold(0_i128, |a, b| {
                let d = i128::from(b.wrapping_sub(b'0'));
                (a < TEN_POW_37).then(|| a.wrapping_mul(10).wrapping_add(d))
            })
            .ok_or(KeyError::DecimalOverflow)?;
        Ok(Self {
            unscaled: if neg { mag.wrapping_neg() } else { mag },
            scale,
        })
    }

    /// Returns the unscaled integer coefficient.
    #[must_use]
    pub fn unscaled(self) -> i128 {
        self.unscaled
    }
    /// Returns the decimal scale.
    #[must_use]
    pub fn scale(self) -> u8 {
        self.scale
    }
}

/// Expected type of a key column, carrying the column's fixed decimal `scale` where needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyType {
    /// Boolean value.
    Bool,
    /// Signed 64-bit integer.
    Int,
    /// Days since 1970-01-01.
    Date,
    /// Microseconds since 1970-01-01 UTC.
    Time,
    /// Fixed-scale decimal.
    Decimal {
        /// Number of digits after the decimal point.
        scale: u8,
    },
    /// 64-bit IEEE-754 floating-point number.
    Float,
    /// 16-byte UUID.
    Uuid,
    /// UTF-8 text normalized to Unicode 17.0.0 NFC.
    Text,
    /// Raw byte string.
    Bytes,
}

/// A value that can stand inside a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyValue<'a> {
    /// Empty (null) value.
    Null,
    /// Boolean value.
    Bool(bool),
    /// Signed 64-bit integer.
    Int(i64),
    /// Days since 1970-01-01.
    Date(i32),
    /// Microseconds since 1970-01-01 UTC.
    Time(i64),
    /// Fixed-scale decimal.
    Decimal(Decimal),
    /// 64-bit IEEE-754 floating-point number.
    Float(f64),
    /// 16-byte UUID.
    Uuid([u8; 16]),
    /// UTF-8 text.
    Text(&'a str),
    /// Raw bytes.
    Bytes(&'a [u8]),
}

/// One column of a row's primary key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowKeyColumn<'a> {
    /// Expected column type.
    pub ty: KeyType,
    /// Column value.
    pub value: KeyValue<'a>,
    /// Sort order.
    pub dir: Direction,
    /// True if the column is marked personal or tenant-sealed in the schema.
    pub sealed: bool,
}

/// One column of an index or unique rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndexColumn<'a> {
    /// Expected column type.
    pub ty: KeyType,
    /// Column value.
    pub value: KeyValue<'a>,
    /// Sort order.
    pub dir: Direction,
}

/// The four items stored in `Table::Meta` (`1..=4`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetaKey {
    /// Last LSN of the tenant.
    LastLsn = 1,
    /// List of timelines.
    Timelines = 2,
    /// IDs of the tenant's own keys.
    TenantKeys = 3,
    /// Unfinished erasures.
    UnfinishedErasures = 4,
}

/// Fixed-length entry kinds on parts `128..=255` of `Table::Row`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowEntry {
    /// Kind 1: document edit number.
    DocEdit(u64),
    /// Kind 2: document snapshot number.
    DocSnapshot(u64),
    /// Kind 3: merging item, key, or tag identity.
    MergeItem([u8; 18]),
    /// Kind 4: removed-place marker identity.
    MergeMarker([u8; 18]),
}

/// The two key shapes of `Table::Once`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnceTarget<'a> {
    /// Kind 1: write-key fingerprint and caller's actor row key.
    WriteKey {
        /// 16-byte domain fingerprint.
        fingerprint: [u8; 16],
        /// Caller's actor row key.
        actor_row_key: &'a [u8],
    },
    /// Kind 2: 18-byte transaction identity.
    TxIdentity([u8; 18]),
}

/// What `check_tree_key` learns about a valid key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckedKey {
    /// The table whose contents this key carries.
    pub content_table: Table,
    /// Row part when `content_table == Table::Row`.
    pub row_part: Option<u8>,
    /// The LSN at the end of a `Past` or `PastOrder` key.
    pub filed_at: Option<Lsn>,
}

fn ensure(ok: bool, e: KeyError) -> Result<(), KeyError> {
    ok.then_some(()).ok_or(e)
}
fn bsearch<K: Ord, V: Copy>(s: &[V], k: &K, f: fn(&V) -> K) -> Option<V> {
    let i = s.binary_search_by_key(k, f).ok()?;
    s.get(i).copied()
}
fn ccc_of(cp: u32) -> u8 {
    let i = CCC_RANGES.partition_point(|&(s, _, _)| s <= cp);
    let r = CCC_RANGES.get(i.wrapping_sub(1));
    r.filter(|&&(_, e, _)| i > 0 && cp <= e).map_or(0, |x| x.2)
}

fn decompose_cp(cp: u32, out: &mut Vec<u32>) {
    if let Some(si) = cp.checked_sub(0xAC00).filter(|&i| i < 11_172) {
        let (l, r) = (si.wrapping_div(588), si.wrapping_rem(588));
        let (lc, vc) = (
            0x1100_u32.wrapping_add(l),
            0x1161_u32.wrapping_add(r.wrapping_div(28)),
        );
        out.extend([lc, vc]);
        if r.wrapping_rem(28) != 0 {
            out.push(0x11A7_u32.wrapping_add(r.wrapping_rem(28)));
        }
    } else if let Some((_, d)) = bsearch(DECOMP_SINGLE, &cp, |x| x.0) {
        decompose_cp(d, out);
    } else if let Some((_, a, b)) = bsearch(DECOMP_PAIR, &cp, |x| x.0) {
        decompose_cp(a, out);
        decompose_cp(b, out);
    } else {
        out.push(cp);
    }
}

fn compose_pair(a: u32, b: u32) -> Option<u32> {
    let li = a.checked_sub(0x1100).filter(|&i| i < 19);
    let vi = b.checked_sub(0x1161).filter(|&i| i < 21);
    if let Some((li, vi)) = li.zip(vi) {
        return Some(
            0xAC00_u32.wrapping_add(li.wrapping_mul(21).wrapping_add(vi).wrapping_mul(28)),
        );
    }
    let si = a
        .checked_sub(0xAC00)
        .filter(|&i| i < 11_172 && i.wrapping_rem(28) == 0);
    if let Some((_, ti)) = si.zip(b.checked_sub(0x11A7).filter(|&i| i > 0 && i < 28)) {
        return Some(a.wrapping_add(ti));
    }
    bsearch(COMPOSE, &(a, b), |x| (x.0, x.1)).map(|x| x.2)
}

/// Normalizes `text` to Unicode 17.0.0 NFC.
#[must_use]
pub fn nfc_17(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    let mut buf = Vec::with_capacity(text.len());
    text.chars()
        .for_each(|c| decompose_cp(u32::from(c), &mut buf));
    buf.chunk_by_mut(|&a, &b| ccc_of(a) != 0 && ccc_of(b) != 0)
        .for_each(|r| r.sort_by_key(|&c| ccc_of(c)));
    let (mut out, mut st, mut prev) = (Vec::with_capacity(buf.len()), None::<usize>, 0_u8);
    for cp in buf {
        let c = ccc_of(cp);
        let hit = st
            .filter(|_| prev == 0 || prev < c)
            .and_then(|i| out.get(i).and_then(|&s| compose_pair(s, cp)));
        if let Some((slot, m)) = st.and_then(|i| out.get_mut(i)).zip(hit) {
            *slot = m;
        } else {
            if c == 0 {
                st = Some(out.len());
            }
            prev = c;
            out.push(cp);
        }
    }
    out.into_iter().filter_map(char::from_u32).collect()
}

/// True when `text` is already in Unicode 17.0.0 NFC.
#[must_use]
pub fn is_nfc_17(text: &str) -> bool {
    text.is_ascii() || nfc_17(text) == text
}

fn dir_mask(d: Direction) -> u8 {
    u8::from(d == Direction::Desc).wrapping_neg()
}
fn be_u64(b: &[u8]) -> Option<u64> {
    <[u8; 8]>::try_from(b).ok().map(u64::from_be_bytes)
}
fn ok_scale(ty: KeyType) -> Result<(), KeyError> {
    ensure(
        !matches!(ty, KeyType::Decimal { scale } if scale > 38),
        KeyError::ScaleOutOfRange,
    )
}
fn ok_tenant(t: u64) -> Result<[u8; 8], KeyError> {
    (t != u64::MAX)
        .then_some(t.to_be_bytes())
        .ok_or(KeyError::ReservedTenant)
}
fn ok_lsn(l: Lsn) -> Result<u64, KeyError> {
    (l.0 > 0 && l.0 < Lsn::LIMIT)
        .then_some(l.0)
        .ok_or(KeyError::BadLsn)
}
fn ok_part(p: &[u8]) -> Result<(), KeyError> {
    ensure(!p.is_empty(), KeyError::EmptyKeyPart)?;
    ensure(p.len() <= MAX_PART, KeyError::TooLong)
}
fn push_body(out: &mut Vec<u8>, body: &[u8], dir: Direction) {
    let m = dir_mask(dir);
    out.push(1 ^ m);
    out.extend(body.iter().map(|&b| b ^ m));
}
fn push_esc(out: &mut Vec<u8>, raw: &[u8], dir: Direction) {
    let m = dir_mask(dir);
    out.push(1 ^ m);
    for &b in raw {
        out.push(b ^ m);
        if b == 0 {
            out.push(0xFF ^ m);
        }
    }
    out.extend_from_slice(&[m, m]);
}

/// Appends one encoded value, checking `value` against `ty`.
pub fn encode_value(
    ty: KeyType,
    value: KeyValue<'_>,
    dir: Direction,
    out: &mut Vec<u8>,
) -> Result<(), KeyError> {
    ok_scale(ty)?;
    match (ty, value) {
        (_, KeyValue::Null) => out.push(dir_mask(dir)),
        (KeyType::Bool, KeyValue::Bool(v)) => push_body(out, &[u8::from(v)], dir),
        (KeyType::Int, KeyValue::Int(v)) | (KeyType::Time, KeyValue::Time(v)) => {
            push_body(out, &(v.cast_unsigned() ^ (1_u64 << 63)).to_be_bytes(), dir);
        }
        (KeyType::Date, KeyValue::Date(v)) => {
            push_body(out, &(v.cast_unsigned() ^ (1_u32 << 31)).to_be_bytes(), dir);
        }
        (KeyType::Decimal { scale }, KeyValue::Decimal(d)) if d.scale == scale => {
            push_body(
                out,
                &(d.unscaled.cast_unsigned() ^ (1_u128 << 127)).to_be_bytes(),
                dir,
            );
        }
        (KeyType::Float, KeyValue::Float(v)) => {
            ensure(!v.is_nan(), KeyError::Nan)?;
            let b = (if v == 0.0 { 0.0 } else { v }).to_bits();
            push_body(
                out,
                &(if b >> 63 != 0 { !b } else { b | (1_u64 << 63) }).to_be_bytes(),
                dir,
            );
        }
        (KeyType::Uuid, KeyValue::Uuid(b)) => push_body(out, &b, dir),
        (KeyType::Text, KeyValue::Text(s)) => push_esc(out, nfc_17(s).as_bytes(), dir),
        (KeyType::Bytes, KeyValue::Bytes(b)) => push_esc(out, b, dir),
        _ => return Err(KeyError::TypeMismatch),
    }
    Ok(())
}

/// Encodes a single-column or multi-column row key.
pub fn encode_row_key(columns: &[RowKeyColumn<'_>]) -> Result<Vec<u8>, KeyError> {
    ensure(!columns.is_empty(), KeyError::EmptyColumns)?;
    let mut out = Vec::new();
    for c in columns {
        ok_scale(c.ty)?;
        ensure(
            !matches!(c.ty, KeyType::Bool | KeyType::Float | KeyType::Bytes),
            KeyError::NotAllowedInRowKey,
        )?;
        ensure(!c.sealed, KeyError::PersonalInRowKey)?;
        ensure(!matches!(c.value, KeyValue::Null), KeyError::NullInRowKey)?;
        encode_value(c.ty, c.value, c.dir, &mut out)?;
    }
    ensure(out.len() <= MAX_PART, KeyError::TooLong)?;
    Ok(out)
}

/// Encodes index values.
pub fn encode_index_values(
    columns: &[IndexColumn<'_>],
    unique: bool,
) -> Result<Option<Vec<u8>>, KeyError> {
    ensure(!columns.is_empty(), KeyError::EmptyColumns)?;
    let (mut out, mut null) = (Vec::new(), false);
    for c in columns {
        encode_value(c.ty, c.value, c.dir, &mut out)?;
        null |= matches!(c.value, KeyValue::Null);
    }
    ensure(out.len() <= MAX_PART, KeyError::TooLong)?;
    Ok((!(unique && null)).then_some(out))
}

fn head(tb: [u8; 8], id: Option<u32>, cap: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(cap);
    out.extend_from_slice(&tb);
    if let Some(n) = id {
        out.extend_from_slice(&n.to_be_bytes());
    }
    out
}

fn row_head(t: u64, tbl: u32, rk: &[u8], part: u8, ent: bool) -> Result<Vec<u8>, KeyError> {
    let tb = ok_tenant(t)?;
    ensure((part >= 128) == ent, KeyError::BadRowPart)?;
    ok_part(rk)?;
    let mut out = head(tb, Some(tbl), rk.len().wrapping_add(34));
    out.extend(rk.iter().copied().chain([part]));
    Ok(out)
}

/// Builds a `Table::Meta` key.
pub fn meta_key(tenant: u64, which: MetaKey) -> Result<Vec<u8>, KeyError> {
    let mut out = head(ok_tenant(tenant)?, None, 9);
    out.push(which as u8);
    Ok(out)
}
/// Builds a `Table::Row` part key.
pub fn row_part_key(t: u64, table: u32, row_key: &[u8], part: u8) -> Result<Vec<u8>, KeyError> {
    row_head(t, table, row_key, part, false)
}
/// Builds a `Table::Row` entry key.
pub fn row_entry_key(
    tenant: u64,
    table: u32,
    row_key: &[u8],
    part: u8,
    column: u16,
    entry: RowEntry,
) -> Result<Vec<u8>, KeyError> {
    let mut out = row_head(tenant, table, row_key, part, true)?;
    out.extend_from_slice(&column.to_be_bytes());
    match entry {
        RowEntry::DocEdit(n) => out.extend([1].into_iter().chain(n.to_be_bytes())),
        RowEntry::DocSnapshot(n) => out.extend([2].into_iter().chain(n.to_be_bytes())),
        RowEntry::MergeItem(id) => out.extend([3].into_iter().chain(id)),
        RowEntry::MergeMarker(id) => out.extend([4].into_iter().chain(id)),
    }
    Ok(out)
}
/// Builds a `Table::Unique` key.
pub fn unique_key(tenant: u64, index: u32, values: &[u8]) -> Result<Vec<u8>, KeyError> {
    let tb = ok_tenant(tenant)?;
    ok_part(values)?;
    ensure(
        matches!(values.first(), Some(1..=254)),
        KeyError::EmptyInUnique,
    )?;
    let mut out = head(tb, Some(index), values.len().wrapping_add(12));
    out.extend_from_slice(values);
    Ok(out)
}
fn two_part(t: u64, id: u32, a: &[u8], b: &[u8]) -> Result<Vec<u8>, KeyError> {
    let tb = ok_tenant(t)?;
    ensure(!a.is_empty() && !b.is_empty(), KeyError::EmptyKeyPart)?;
    ensure(a.len().max(b.len()) <= MAX_PART, KeyError::TooLong)?;
    let mut out = head(tb, Some(id), a.len().wrapping_add(b.len()).wrapping_add(12));
    out.extend(a.iter().chain(b));
    Ok(out)
}
/// Builds a `Table::Index` key.
pub fn index_key(t: u64, index: u32, values: &[u8], row_key: &[u8]) -> Result<Vec<u8>, KeyError> {
    two_part(t, index, values, row_key)
}
/// Builds a `Table::Link` key.
pub fn link_key(t: u64, link: u32, target: &[u8], source: &[u8]) -> Result<Vec<u8>, KeyError> {
    two_part(t, link, target, source)
}
/// Builds a `Table::Plugin` key.
pub fn plugin_key(tenant: u64, index: u32, plugin_bytes: &[u8]) -> Result<Vec<u8>, KeyError> {
    let tb = ok_tenant(tenant)?;
    let enc_len = plugin_bytes.iter().try_fold(3_usize, |acc, &b| {
        let next = acc.wrapping_add(if b == 0 { 2 } else { 1 });
        (next <= MAX_PART).then_some(next)
    });
    let mut out = head(
        tb,
        Some(index),
        enc_len.ok_or(KeyError::TooLong)?.wrapping_add(12),
    );
    push_esc(&mut out, plugin_bytes, Direction::Asc);
    Ok(out)
}
fn build_past(m: Option<Lsn>, table: Table, old: &[u8], at: Lsn) -> Result<Vec<u8>, KeyError> {
    let min_r = min_rest(table).ok_or(KeyError::BadTreeKey { table })?;
    ensure(old.first_chunk() != Some(&POINT), KeyError::ReservedTenant)?;
    let at_v = ok_lsn(at)?;
    if let Some(mv) = m {
        ensure(ok_lsn(mv)? < at_v, KeyError::BadLsn)?;
    }
    let (ten, inner) = old
        .split_at_checked(8)
        .filter(|(_, r)| r.len() >= min_r)
        .ok_or(KeyError::BadTreeKey { table })?;
    let total = old.len().saturating_add(if m.is_some() { 17 } else { 9 });
    ensure(total <= MAX_KEY, KeyError::TooLong)?;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(ten);
    if let Some(mv) = m {
        out.extend_from_slice(&mv.0.to_be_bytes());
    }
    out.push(table_number(table));
    out.extend_from_slice(inner);
    out.extend_from_slice(&at_v.to_be_bytes());
    Ok(out)
}
/// Builds a `Table::Past` key.
pub fn past_key(table: Table, old_key: &[u8], replaced_at: Lsn) -> Result<Vec<u8>, KeyError> {
    build_past(None, table, old_key, replaced_at)
}
/// Builds a `Table::PastOrder` key.
pub fn past_order_key(m: Lsn, t: Table, old: &[u8], at: Lsn) -> Result<Vec<u8>, KeyError> {
    build_past(Some(m), t, old, at)
}
/// Builds an internal `at` tree key.
pub fn at_key(tenant: u64, lsn: Lsn) -> Result<Vec<u8>, KeyError> {
    let (tb, lv) = (ok_tenant(tenant)?, ok_lsn(lsn)?);
    let mut out = head(tb, None, 16);
    out.extend_from_slice(&lv.to_be_bytes());
    Ok(out)
}
/// Builds a `Table::Brought` key.
pub fn brought_key(tenant: u64, lsn: Lsn) -> Result<Vec<u8>, KeyError> {
    at_key(tenant, lsn)
}
/// Builds a `Table::Once` key.
pub fn once_key(tenant: u64, target: OnceTarget<'_>) -> Result<Vec<u8>, KeyError> {
    let tb = ok_tenant(tenant)?;
    match target {
        OnceTarget::WriteKey {
            fingerprint: fp,
            actor_row_key: rk,
        } => {
            ok_part(rk)?;
            ensure(
                rk.len() >= 2 && matches!(rk.first(), Some(1 | 0xFE)),
                KeyError::BadTreeKey { table: Table::Once },
            )?;
            let len = u16::try_from(rk.len()).unwrap_or(0);
            let mut out = head(tb, None, rk.len().wrapping_add(27));
            out.extend([1].into_iter().chain(fp).chain(len.to_be_bytes()));
            out.extend_from_slice(rk);
            Ok(out)
        }
        OnceTarget::TxIdentity(id) => {
            let mut out = head(tb, None, 27);
            out.extend([2].into_iter().chain(id));
            Ok(out)
        }
    }
}

fn valid_bytes_key(b: &[u8]) -> bool {
    let mid = b.strip_prefix(&[1]).and_then(|r| r.strip_suffix(&[0, 0]));
    let (true, Some(mid)) = (b.len() <= MAX_PART, mid) else {
        return false;
    };
    let mut it = mid.iter().copied();
    while let Some(x) = it.next() {
        if x == 0 && it.next() != Some(0xFF) {
            return false;
        }
    }
    true
}
fn valid_once(rest: &[u8]) -> bool {
    match rest.split_first() {
        Some((&2, tail)) => tail.len() == 18,
        Some((&1, tail)) => tail.split_first_chunk::<18>().is_some_and(|(h, a)| {
            h.last_chunk::<2>().is_some_and(|&b| {
                let n = usize::from(u16::from_be_bytes(b));
                (2..=MAX_PART).contains(&n) && a.len() == n && matches!(a.first(), Some(1 | 0xFE))
            })
        }),
        _ => false,
    }
}
fn valid_entry(r: &[u8]) -> bool {
    let n = r.len();
    let ok = |lo, hi, po, ko, ks: [u8; 2]| {
        (lo..=hi).contains(&n)
            && r.get(n.wrapping_sub(po)).is_some_and(|&p| p >= 128)
            && r.get(n.wrapping_sub(ko)).is_some_and(|k| ks.contains(k))
    };
    ok(17, 1_040, 12, 9, [1, 2]) || ok(27, 1_050, 22, 19, [3, 4])
}

/// Checks a key of any `Table`.
pub fn check_tree_key(
    table: Table,
    key: &[u8],
    tx: Lsn,
    entry: bool,
) -> Result<CheckedKey, KeyError> {
    let (limit, bad) = (ok_lsn(tx)?, KeyError::BadTreeKey { table });
    let (ten, mut r) = key.split_at_checked(8).unwrap_or((&[], &[]));
    ensure(key.len() <= MAX_KEY && ten != POINT && !r.is_empty(), bad)?;
    let (content_table, filed_at) = if matches!(table, Table::Past | Table::PastOrder) {
        let mut m = None;
        if table == Table::PastOrder {
            (m, r) = r
                .split_first_chunk::<8>()
                .map_or((None, r), |(mb, t)| (Some(u64::from_be_bytes(*mb)), t));
        }
        let parsed = r
            .split_first()
            .and_then(|(&no, a)| a.split_last_chunk::<8>().map(|(in_r, ab)| (no, in_r, *ab)))
            .and_then(|(no, in_r, ab)| {
                let tbl = table_from_number(no).filter(|&t| min_rest(t).is_some())?;
                let at = u64::from_be_bytes(ab);
                let ok_m = m.is_none_or(|v| v > 0 && v < at);
                (at > 0 && at <= limit && ok_m).then_some((tbl, in_r, Lsn(at)))
            });
        let (tbl, inner, at) = parsed.ok_or(bad)?;
        r = inner;
        (tbl, Some(at))
    } else {
        (table, None)
    };
    let n = r.len();
    let ok = match content_table {
        Table::Row if entry => valid_entry(r),
        Table::Row => (6..=1_029).contains(&n) && r.last().is_some_and(|&p| p < 128),
        Table::Unique if !entry => (5..=1_028).contains(&n) && matches!(r.get(4), Some(1..=254)),
        Table::Index | Table::Link if !entry => (6..=2_052).contains(&n),
        Table::Plugin if !entry => r.get(4..).is_some_and(valid_bytes_key),
        Table::Block if !entry => (5..=4_088).contains(&n),
        Table::Meta if !entry => matches!(r, [1..=4]),
        Table::Brought if !entry => be_u64(r).is_some_and(|l| l > 0 && l < limit),
        Table::Once if !entry => valid_once(r),
        _ => false,
    };
    ensure(ok, bad)?;
    let row_part = if content_table != Table::Row {
        None
    } else if entry {
        Some(128)
    } else {
        r.last().copied()
    };
    Ok(CheckedKey {
        content_table,
        row_part,
        filed_at,
    })
}

/// Checks a 16-byte key of the store's internal `at` tree.
pub fn check_at_key(key: &[u8], tx_lsn: Lsn) -> Result<(u64, Lsn), KeyError> {
    let (limit, bad) = (ok_lsn(tx_lsn)?, KeyError::BadAtKey);
    let raw = u128::from_be_bytes(<[u8; 16]>::try_from(key).map_err(|_| bad)?);
    let ten = u64::try_from(raw >> 64).unwrap_or(0);
    let lsn = u64::try_from(raw & u128::from(u64::MAX)).unwrap_or(0);
    ensure(ten != u64::MAX && lsn > 0 && lsn <= limit, bad)?;
    Ok((ten, Lsn(lsn)))
}

fn ok_area(a: u8, hi: bool) -> bool {
    (2..=7).contains(&a) || (hi && a == 8)
}
fn ok_b_lsn(raw: [u8; 8], hi: bool) -> bool {
    (1..=Lsn::LIMIT.wrapping_sub(u64::from(!hi))).contains(&u64::from_be_bytes(raw))
}
fn valid_bound(table: Table, r: &[u8], hi: bool) -> bool {
    match table {
        Table::Meta | Table::Once => r.is_empty(),
        Table::Row | Table::Unique | Table::Index | Table::Link | Table::Plugin => {
            matches!(r.len(), 0 | 4)
        }
        Table::Block => matches!(r.len(), 0 | 4 | 12),
        Table::Past => {
            matches!(r, [] | [_] | [_, _, _, _, _])
                && r.first().is_none_or(|&a| ok_area(a, hi && r.len() == 1))
        }
        Table::PastOrder => {
            r.is_empty()
                || r.split_first_chunk::<8>().is_some_and(|(m, t)| match t {
                    [] => ok_b_lsn(*m, hi),
                    [a] => ok_b_lsn(*m, false) && ok_area(*a, hi),
                    _ => false,
                })
        }
        Table::Brought => r.is_empty() || be_u64(r).is_some_and(|l| ok_b_lsn(l.to_be_bytes(), hi)),
    }
}

/// Checks `Record 22` range ends.
pub fn check_range_bounds(t: u64, table: Table, from: &[u8], to: &[u8]) -> Result<(), KeyError> {
    let own = ok_tenant(t)?;
    let ok = |b: &[u8], hi| {
        b.split_first_chunk::<8>()
            .is_some_and(|(&x, r)| x == own && valid_bound(table, r, hi))
    };
    let in_t = to == t.wrapping_add(1).to_be_bytes() || ok(to, true);
    ensure(
        from < to && ok(from, false) && in_t,
        KeyError::BadRange { table },
    )
}

/// Errors produced when building or checking keys.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    /// Column value does not match its declared `KeyType`.
    TypeMismatch,
    /// Decimal scale exceeds `Decimal::MAX_SCALE`.
    ScaleOutOfRange,
    /// Decimal coefficient exceeds 38 base-10 digits.
    DecimalOverflow,
    /// Decimal text fails syntax checks.
    BadDecimalText,
    /// Floating-point value is `NaN`.
    Nan,
    /// Column slice is empty.
    EmptyColumns,
    /// Column type cannot appear in a row key.
    NotAllowedInRowKey,
    /// Personal or sealed column cannot appear in a row key.
    PersonalInRowKey,
    /// Null value cannot appear in a row key.
    NullInRowKey,
    /// Key part is empty.
    EmptyKeyPart,
    /// Unique index key begins with a null value mark.
    EmptyInUnique,
    /// Encoded key or part exceeds its length limit.
    TooLong,
    /// Tenant number is `u64::MAX`.
    ReservedTenant,
    /// Row part number is outside the allowed half.
    BadRowPart,
    /// LSN is outside the allowed range.
    BadLsn,
    /// Key does not match the format of `table`.
    BadTreeKey {
        /// Table whose format failed.
        table: Table,
    },
    /// Key does not match the format of the internal `at` tree.
    BadAtKey,
    /// Range bounds do not match the format of `table`.
    BadRange {
        /// Table whose range format failed.
        table: Table,
    },
}

impl Display for KeyError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::TypeMismatch => to.write_str("column value does not match its key type"),
            Self::ScaleOutOfRange => to.write_str("decimal scale exceeds 38"),
            Self::DecimalOverflow => to.write_str("decimal value exceeds 38 digits"),
            Self::BadDecimalText => to.write_str("decimal text is not valid"),
            Self::Nan => to.write_str("floating-point key value is NaN"),
            Self::EmptyColumns => to.write_str("key has no columns"),
            Self::NotAllowedInRowKey => to.write_str("column type is not allowed in a row key"),
            Self::PersonalInRowKey => to.write_str("sealed column is not allowed in a row key"),
            Self::NullInRowKey => to.write_str("empty value is not allowed in a row key"),
            Self::EmptyKeyPart => to.write_str("key part is empty"),
            Self::EmptyInUnique => to.write_str("unique key starts with an empty value"),
            Self::TooLong => to.write_str("encoded key or part is too long"),
            Self::ReservedTenant => to.write_str("tenant number is reserved"),
            Self::BadRowPart => to.write_str("row part number is out of range"),
            Self::BadLsn => to.write_str("LSN is outside the allowed range"),
            Self::BadTreeKey { table } => write!(to, "bad {} key", table_name(*table)),
            Self::BadAtKey => to.write_str("bad at key"),
            Self::BadRange { table } => write!(to, "bad {} range", table_name(*table)),
        }
    }
}

impl Debug for KeyError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, to)
    }
}

impl std::error::Error for KeyError {}
