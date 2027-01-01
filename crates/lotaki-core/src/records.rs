//! Canonical version-0 log record encoders and `FormatReader`.

use crate::home::{
    TimelineEntry, decode_meta_erasing, decode_meta_last_lsn, decode_meta_tenant_keys,
    decode_meta_timelines, encode_meta_timelines, take_meta_timelines,
};
use crate::row::{
    ColumnFlag, RowPart, decode_row_part, merge_row_part, put_bytes, put_var_i64, put_var_u64,
    take_bytes, take_var_i64, take_var_u64,
};
use lotaki_store::key::{
    check_range_bounds, check_tree_key, past_key, table_from_number, table_number,
};
use lotaki_store::{Kind, Lsn, Reader, StoreError, Table, Tables, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Maximum recursion depth when validating nested `Table::Brought` transactions.
pub const MAX_BROUGHT_DEPTH: usize = 4;

const MAX_ROW_KEY_BYTES: usize = 1_024;
const MIN_SEALED_LINE_BYTES: usize = 28;
const MIN_WHO_BYTES: usize = 2;
const MIN_KEPT_BYTES: usize = 2;
const MIN_SET_BYTES: usize = 17;
const MIN_LINE_BYTES: usize = 4;
const MIN_PLACE_BYTES: usize = 5;

/// Decoded `Record 1` commit header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitHeader {
    /// Monotonic UTC timestamp in microseconds since 1970-01-01 (`time_us` zigzag `s`).
    pub time_us: i64,
    /// Strictly ascending, non-empty tenant numbers (`< u64::MAX`; `0` and `1` are valid).
    pub tenants: Vec<u64>,
    /// Non-empty actor row keys (each `1..=1,024` bytes); index `0` is the caller.
    pub who: Vec<Vec<u8>>,
    /// Opaque task ID assigned by Lotaki (never arbitrary text); may be empty.
    pub task: Vec<u8>,
    /// How many changes came before this one (`0` for direct caller writes).
    pub before: u64,
    /// The `home` timeline (`u64` LE on the wire) seen when preparing this transaction.
    pub home_timeline: u64,
    /// The `home` LSN seen when preparing this transaction (`0` allowed).
    pub home_lsn: Lsn,
    /// Schema version under which this transaction was prepared (`0` allowed).
    pub schema_version: u64,
    /// Exact number of records following this commit header.
    pub record_count: u64,
}

/// Actor category recorded in `Origin::added_by`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginKind {
    /// Change added by a hook (`1`).
    Hook = 1,
    /// Change added by a worker (`2`).
    Worker = 2,
    /// Change added by an action (`3`).
    Action = 3,
    /// Change added by a trigger (`4`).
    Trigger = 4,
    /// Change added by Lotaki itself (`5`).
    Core = 5,
}

/// Origin metadata carried by records `2..=5` and `23`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    /// Layer ID when staged (`flag & 1`).
    pub layer: Option<u64>,
    /// Creator kind and number when not added directly by the caller (`flag & 2`).
    pub added_by: Option<(OriginKind, u64)>,
}

/// Place target for row records `2..=5`, `21`, and `23`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Tenant, branch, or layer number (`< u64::MAX`).
    pub tenant: u64,
    /// Table number (`u32`).
    pub table: u32,
    /// Encoded row key (`1..=1,024` bytes).
    pub row_key: Vec<u8>,
    /// Row part number (`0..=127` for row parts, `128..=255` for row entries).
    pub part: u8,
}

/// Value state written after a record (`now` header group).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NowSpec {
    /// `0` deleted, or `1..=4` value kind.
    pub kind: u8,
    /// LSN carried by the value (`tx_lsn` when omitted on the wire).
    pub lsn: Lsn,
    /// Optional LSN pointing at the newest saved older value in `Table::Past`.
    pub note: Option<Lsn>,
}

/// One entry carried in a record's `kept` list for `Table::Past`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptEntry {
    /// LSN under which this entry is filed in `Table::Past`.
    pub at: Lsn,
    /// Value kind (`1..=3`).
    pub kind: u8,
    /// LSN carried inside the stored `Table::Past` value.
    pub carried: Lsn,
    /// Optional LSN pointing at an even older entry in `Table::Past`.
    pub note: Option<Lsn>,
    /// Contents bytes (present when `kind == 1`, or `kind == 2` on `unique`).
    pub contents: Vec<u8>,
}

/// One line inside `Record 26`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OtherLine {
    /// Unsealed line carrying tree, key, `now`, optional contents, and `kept`.
    Open {
        /// Target tree number (`1..=6`, `8`, `9`, or `11`).
        tree: u8,
        /// Owning tenant number (present iff `commit.tenants.len() > 1`).
        owner: Option<u64>,
        /// True when `flag & 4` marks a row entry (`part >= 128`).
        is_entry: bool,
        /// Encoded tree key bytes.
        key: Vec<u8>,
        /// Resulting value state.
        now: NowSpec,
        /// Value contents bytes (empty unless required by `now.kind` and tree).
        contents: Vec<u8>,
        /// Entries filed into `Table::Past`.
        kept: Vec<KeptEntry>,
    },
    /// Sealed line referencing one key-ID set in `Record 26`.
    Sealed {
        /// Zero-based index into `Record 26`'s `sets` list.
        set_index: u64,
        /// Owning tenant number (present iff `commit.tenants.len() > 1`).
        owner: Option<u64>,
        /// Target tree number (`3..=6`, `8`, or `9`).
        tree: u8,
        /// Sealed bytes (at least 28 bytes).
        sealed: Vec<u8>,
    },
}

/// Hook opening sealed `Record 26` lines once the key store is attached.
///
/// Returned unsealed bytes are `key (b) + now + contents (b, if full) + kept`,
/// matching `format.md` line 183.
pub trait KeyOpener: Send + Sync {
    /// Opens `sealed` for `tree` using `key_ids` and returns the unsealed line payload.
    fn open(&self, tree: u8, key_ids: &[[u8; 16]], sealed: &[u8]) -> Result<Vec<u8>, StoreError>;
}

/// Version-0 `lotaki_store::Reader` implementing `first` and `repeat`.
pub struct FormatReader {
    opener: Option<Arc<dyn KeyOpener>>,
}

impl FormatReader {
    /// Creates a `FormatReader` without a `KeyOpener` (sealed `Record 26` lines fail `repeat`).
    #[must_use]
    pub fn new() -> Self {
        Self { opener: None }
    }

    /// Creates a `FormatReader` using `opener` to decrypt sealed `Record 26` lines on `repeat`.
    #[must_use]
    pub fn with_key_opener(opener: Arc<dyn KeyOpener>) -> Self {
        Self {
            opener: Some(opener),
        }
    }
}

impl Default for FormatReader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader for FormatReader {
    fn first(&self, lsn: Lsn, bytes: &[u8]) -> Option<(usize, Vec<u64>)> {
        parse_tx_with_depth(bytes, lsn, 0, None, None).ok()
    }

    fn repeat(&self, lsn: Lsn, records: &[u8], tables: &mut dyn Tables) -> Result<(), StoreError> {
        let (consumed, _) =
            parse_tx_with_depth(records, lsn, 0, Some(tables), self.opener.as_deref())?;
        ensure(
            consumed == records.len(),
            "trailing bytes after transaction",
        )?;
        Ok(())
    }
}

struct TxCtx<'a> {
    lsn: Lsn,
    tenants: &'a [u64],
    depth: usize,
    opener: Option<&'a dyn KeyOpener>,
}

type Seen = BTreeMap<(u8, Vec<u8>), bool>;

fn bad(why: &'static str) -> StoreError {
    StoreError::Damaged(why.to_owned())
}

fn ensure(ok: bool, why: &'static str) -> Result<(), StoreError> {
    ok.then_some(()).ok_or_else(|| bad(why))
}

fn as_bad_records<T>(res: Result<T, StoreError>) -> Result<T, StoreError> {
    res.map_err(|_| StoreError::BadRecords)
}

fn frame_record(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len().saturating_add(6));
    out.push(kind);
    put_bytes(payload, &mut out);
    out
}

fn take_fixed<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], StoreError> {
    let (head, rest) = input
        .split_first_chunk::<N>()
        .ok_or_else(|| bad("truncated"))?;
    *input = rest;
    Ok(*head)
}

fn take_u8(input: &mut &[u8]) -> Result<u8, StoreError> {
    take_fixed::<1>(input).map(|[b]| b)
}

fn take_u32_le(input: &mut &[u8]) -> Result<u32, StoreError> {
    take_fixed::<4>(input).map(u32::from_le_bytes)
}

fn take_u64_le(input: &mut &[u8]) -> Result<u64, StoreError> {
    take_fixed::<8>(input).map(u64::from_le_bytes)
}

fn take_var_u64_s(input: &mut &[u8]) -> Result<u64, StoreError> {
    take_var_u64(input).map_err(|_| bad("bad varint"))
}

fn take_var_i64_s(input: &mut &[u8]) -> Result<i64, StoreError> {
    take_var_i64(input).map_err(|_| bad("bad zigzag varint"))
}

fn take_bytes_s<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], StoreError> {
    take_bytes(input).map_err(|_| bad("bad byte slice"))
}

fn take_count(input: &mut &[u8], min_bytes: usize) -> Result<usize, StoreError> {
    let n = usize::try_from(take_var_u64_s(input)?).unwrap_or(usize::MAX);
    ensure(
        n <= input.len().checked_div(min_bytes).unwrap_or(0),
        "count exceeds remaining bytes",
    )?;
    Ok(n)
}

fn check_lsn(lsn: Lsn) -> Result<(), StoreError> {
    ensure(lsn.0 > 0 && lsn.0 < Lsn::LIMIT, "lsn out of range")
}

fn check_earlier(lsn: Lsn, tx_lsn: Lsn) -> Result<(), StoreError> {
    ensure(lsn.0 > 0 && lsn < tx_lsn, "lsn not earlier than tx")
}

fn check_tenant(t: u64) -> Result<(), StoreError> {
    ensure(t < u64::MAX, "invalid tenant number")
}

fn take_tenant_no(input: &mut &[u8]) -> Result<u64, StoreError> {
    let t = take_var_u64_s(input)?;
    check_tenant(t)?;
    Ok(t)
}

fn check_tenants(tenants: &[u64]) -> Result<(), StoreError> {
    ensure(!tenants.is_empty(), "empty tenants")?;
    let mut prev: Option<u64> = None;
    for &t in tenants {
        check_tenant(t)?;
        ensure(prev.is_none_or(|p| t > p), "tenants not strictly ascending")?;
        prev = Some(t);
    }
    Ok(())
}

fn check_row_key(rk: &[u8]) -> Result<(), StoreError> {
    ensure(
        !rk.is_empty() && rk.len() <= MAX_ROW_KEY_BYTES,
        "invalid row key",
    )
}

fn check_ids(ids: &[[u8; 16]]) -> Result<(), StoreError> {
    ensure(!ids.is_empty(), "empty key id set")?;
    let mut prev: Option<[u8; 16]> = None;
    for &id in ids {
        ensure(
            prev.is_none_or(|p| id > p),
            "key ids not strictly ascending",
        )?;
        prev = Some(id);
    }
    Ok(())
}

fn put_ids(ids: &[[u8; 16]], out: &mut Vec<u8>) -> Result<(), StoreError> {
    check_ids(ids)?;
    put_var_u64(ids.len() as u64, out);
    for id in ids {
        out.extend_from_slice(id);
    }
    Ok(())
}

fn take_ids(input: &mut &[u8]) -> Result<Vec<[u8; 16]>, StoreError> {
    let count = take_count(input, 16)?;
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        ids.push(take_fixed::<16>(input)?);
    }
    check_ids(&ids)?;
    Ok(ids)
}

fn kind_from_u8(byte: u8) -> Result<Kind, StoreError> {
    match byte {
        1 => Ok(Kind::Ordinary),
        2 => Ok(Kind::Absent),
        3 => Ok(Kind::Inherited),
        4 => Ok(Kind::Added),
        _ => Err(bad("invalid value kind")),
    }
}

fn check_seal_len(flag: u8, len: usize) -> Result<(), StoreError> {
    let min = match flag {
        2 => 44,
        3 => 36,
        _ => 0,
    };
    ensure(len >= min, "sealed value too short")
}

fn is_sealed_col(flag: ColumnFlag) -> bool {
    matches!(flag, ColumnFlag::SealedKey | ColumnFlag::SealedKeyList)
}

fn read_part(part: u8, bytes: &[u8]) -> Result<Option<RowPart>, StoreError> {
    if part > 127 {
        return Ok(None);
    }
    decode_row_part(part, bytes)
        .map(Some)
        .map_err(|_| bad("bad row part"))
}

fn sealed_both(old: &RowPart, new: &RowPart) -> Result<(), StoreError> {
    for col in &new.columns {
        if is_sealed_col(col.flag)
            && old
                .columns
                .iter()
                .any(|o| o.id == col.id && o.flag == ColumnFlag::Plain)
        {
            return Err(bad("old value of sealed column is open"));
        }
    }
    Ok(())
}

fn put_origin(origin: Origin, out: &mut Vec<u8>) -> Result<(), StoreError> {
    let mut flag = 0_u8;
    if origin.layer.is_some() {
        flag |= 1;
    }
    if origin.added_by.is_some() {
        flag |= 2;
    }
    out.push(flag);
    if let Some(layer) = origin.layer {
        check_tenant(layer)?;
        put_var_u64(layer, out);
    }
    if let Some((kind, num)) = origin.added_by {
        out.push(kind as u8);
        put_var_u64(num, out);
    }
    Ok(())
}

fn take_origin(input: &mut &[u8]) -> Result<(), StoreError> {
    let flag = take_u8(input)?;
    ensure(flag <= 3, "invalid origin flag")?;
    if flag & 1 != 0 {
        let _layer = take_tenant_no(input)?;
    }
    if flag & 2 != 0 {
        let kind = take_u8(input)?;
        ensure((1..=5).contains(&kind), "invalid origin kind")?;
        let _num = take_var_u64_s(input)?;
    }
    Ok(())
}

fn place_key(place: &Place) -> Result<Vec<u8>, StoreError> {
    check_tenant(place.tenant)?;
    check_row_key(&place.row_key)?;
    let mut key = Vec::with_capacity(place.row_key.len().saturating_add(13));
    key.extend_from_slice(&place.tenant.to_be_bytes());
    key.extend_from_slice(&place.table.to_be_bytes());
    key.extend_from_slice(&place.row_key);
    key.push(place.part);
    Ok(key)
}

fn put_place(place: &Place, out: &mut Vec<u8>) -> Result<Vec<u8>, StoreError> {
    let key = place_key(place)?;
    put_var_u64(place.tenant, out);
    put_var_u64(u64::from(place.table), out);
    put_bytes(&place.row_key, out);
    out.push(place.part);
    Ok(key)
}

fn take_place(input: &mut &[u8], with_origin: bool) -> Result<(Vec<u8>, u8), StoreError> {
    if with_origin {
        take_origin(input)?;
    }
    let tenant = take_tenant_no(input)?;
    let table = u32::try_from(take_var_u64_s(input)?).map_err(|_| bad("table out of range"))?;
    let rk = take_bytes_s(input)?;
    check_row_key(rk)?;
    let part = take_u8(input)?;
    let mut key = Vec::with_capacity(rk.len().saturating_add(13));
    key.extend_from_slice(&tenant.to_be_bytes());
    key.extend_from_slice(&table.to_be_bytes());
    key.extend_from_slice(rk);
    key.push(part);
    Ok((key, part))
}

fn put_now(now: NowSpec, allowed: &[u8], tx_lsn: Lsn, out: &mut Vec<u8>) -> Result<(), StoreError> {
    check_lsn(tx_lsn)?;
    ensure(allowed.contains(&now.kind), "now kind not allowed")?;
    if now.kind == 0 {
        ensure(
            now.lsn == tx_lsn && now.note.is_none(),
            "bad deleted now spec",
        )?;
        out.push(0);
        return Ok(());
    }
    ensure(now.lsn.0 > 0 && now.lsn <= tx_lsn, "now lsn out of range")?;
    if let Some(note) = now.note {
        ensure(note.0 > 0 && note <= tx_lsn, "now note out of range")?;
    }
    let explicit_lsn = now.lsn < tx_lsn;
    let mut b = now.kind;
    if explicit_lsn {
        b |= 64;
    }
    if now.note.is_some() {
        b |= 128;
    }
    out.push(b);
    if explicit_lsn {
        put_var_u64(now.lsn.0, out);
    }
    if let Some(note) = now.note {
        put_var_u64(note.0, out);
    }
    Ok(())
}

fn take_now(input: &mut &[u8], allowed: &[u8], tx_lsn: Lsn) -> Result<NowSpec, StoreError> {
    let b = take_u8(input)?;
    if b == 0 && allowed.contains(&0) {
        return Ok(NowSpec {
            kind: 0,
            lsn: tx_lsn,
            note: None,
        });
    }
    let kind = b & 63;
    ensure(kind != 0, "now kind not allowed")?;
    let _ = kind_from_u8(kind)?;
    ensure(allowed.contains(&kind), "now kind not allowed")?;
    let lsn = if b & 64 != 0 {
        let l = Lsn(take_var_u64_s(input)?);
        check_earlier(l, tx_lsn)?;
        l
    } else {
        tx_lsn
    };
    let note = if b & 128 != 0 {
        let n = Lsn(take_var_u64_s(input)?);
        ensure(n.0 > 0 && n <= tx_lsn, "now note out of range")?;
        Some(n)
    } else {
        None
    };
    Ok(NowSpec { kind, lsn, note })
}

fn kept_has_body(kind: u8, of: u8) -> bool {
    kind == 1 || (kind == 2 && of == 3)
}

fn check_fits(now: NowSpec, kept: &[KeptEntry]) -> Result<(), StoreError> {
    if now.kind != 0 && !kept.is_empty() {
        ensure(
            now.note == kept.last().map(|e| e.at),
            "note does not match last kept entry",
        )?;
    }
    Ok(())
}

fn check_kept_fields(
    at: Lsn,
    kind: u8,
    carried: Lsn,
    note: Option<Lsn>,
    tx_lsn: Lsn,
    allowed: &[u8],
    prev_at: Option<Lsn>,
) -> Result<(), StoreError> {
    ensure(allowed.contains(&kind), "kept kind not allowed")?;
    ensure(at.0 > 0 && at <= tx_lsn, "kept at lsn out of range")?;
    ensure(
        carried.0 > 0 && carried <= at,
        "kept carried lsn out of range",
    )?;
    if let Some(n) = note {
        ensure(n.0 > 0 && n <= carried, "kept note out of range")?;
    }
    ensure(
        prev_at.is_none_or(|p| at > p),
        "kept entries not strictly ascending",
    )?;
    if kind == 3 {
        ensure(carried == at, "inherited carried mismatch")?;
    }
    Ok(())
}

fn put_kept(
    kept: &[KeptEntry],
    tx_lsn: Lsn,
    allowed: &[u8],
    of: u8,
    part: u8,
    out: &mut Vec<u8>,
) -> Result<(), StoreError> {
    put_var_u64(kept.len() as u64, out);
    let mut prev_at: Option<Lsn> = None;
    for entry in kept {
        check_kept_fields(
            entry.at,
            entry.kind,
            entry.carried,
            entry.note,
            tx_lsn,
            allowed,
            prev_at,
        )?;
        let explicit_at = entry.at < tx_lsn;
        let mut b = entry.kind;
        if explicit_at {
            b |= 64;
        }
        if entry.note.is_some() {
            b |= 128;
        }
        out.push(b);
        if explicit_at {
            put_var_u64(entry.at.0, out);
        }
        put_var_u64(entry.carried.0, out);
        if let Some(note) = entry.note {
            put_var_u64(note.0, out);
        }
        if kept_has_body(entry.kind, of) {
            check_tree_contents(of, part, &entry.contents, &[], tx_lsn, 0)?;
            put_bytes(&entry.contents, out);
        } else {
            ensure(entry.contents.is_empty(), "unexpected kept contents")?;
        }
        prev_at = Some(entry.at);
    }
    Ok(())
}

fn take_kept(
    input: &mut &[u8],
    tx_lsn: Lsn,
    allowed: &[u8],
    of: u8,
    part: u8,
) -> Result<Vec<KeptEntry>, StoreError> {
    let count = take_count(input, MIN_KEPT_BYTES)?;
    let mut out = Vec::with_capacity(count);
    let mut prev_at: Option<Lsn> = None;
    for _ in 0..count {
        let b = take_u8(input)?;
        let kind = b & 63;
        let at = if b & 64 != 0 {
            let l = Lsn(take_var_u64_s(input)?);
            check_earlier(l, tx_lsn)?;
            l
        } else {
            tx_lsn
        };
        let carried = Lsn(take_var_u64_s(input)?);
        let note = if b & 128 != 0 {
            Some(Lsn(take_var_u64_s(input)?))
        } else {
            None
        };
        check_kept_fields(at, kind, carried, note, tx_lsn, allowed, prev_at)?;
        let contents = if kept_has_body(kind, of) {
            let body = take_bytes_s(input)?;
            check_tree_contents(of, part, body, &[], tx_lsn, 0)?;
            body.to_vec()
        } else {
            Vec::new()
        };
        out.push(KeptEntry {
            at,
            kind,
            carried,
            note,
            contents,
        });
        prev_at = Some(at);
    }
    Ok(out)
}

fn seen_record(
    seen: &mut Seen,
    tree: u8,
    key: &[u8],
    now: NowSpec,
    kept: &[KeptEntry],
    tx_lsn: Lsn,
) -> Result<(), StoreError> {
    let slot = (tree, key.to_vec());
    let prev = seen.get(&slot).copied();
    ensure(prev.is_none() || kept.is_empty(), "kept twice for one key")?;
    let has_tx_kept = prev.unwrap_or(false);
    if now.kind != 0 && now.note == Some(tx_lsn) && kept.is_empty() {
        ensure(has_tx_kept, "note to current tx with nothing kept")?;
    }
    let now_has = has_tx_kept || kept.iter().any(|e| e.at == tx_lsn);
    let _ = seen.insert(slot, now_has);
    Ok(())
}

fn write_kept(
    table: Table,
    key: &[u8],
    kept: &[KeptEntry],
    tables: &mut dyn Tables,
) -> Result<(), StoreError> {
    if !tables.needs(Table::Past) {
        return Ok(());
    }
    for entry in kept {
        let pk = past_key(table, key, entry.at).map_err(|_| bad("invalid past key"))?;
        tables.put(
            Table::Past,
            &pk,
            Value {
                kind: kind_from_u8(entry.kind)?,
                lsn: entry.carried,
                older: entry.note,
                contents: entry.contents.clone(),
            },
        )?;
    }
    Ok(())
}

fn write_target(
    table: Table,
    key: &[u8],
    now: NowSpec,
    contents: Vec<u8>,
    tables: &mut dyn Tables,
) -> Result<(), StoreError> {
    if !tables.needs(table) {
        return Ok(());
    }
    if now.kind == 0 {
        tables.delete(table, key)
    } else {
        tables.put(
            table,
            key,
            Value {
                kind: kind_from_u8(now.kind)?,
                lsn: now.lsn,
                older: now.note,
                contents,
            },
        )
    }
}

fn decode_commit_payload(payload: &[u8]) -> Result<CommitHeader, StoreError> {
    let mut rest = payload;
    let time_us = take_var_i64_s(&mut rest)?;
    let tenant_count = take_count(&mut rest, 1)?;
    let mut tenants = Vec::with_capacity(tenant_count);
    for _ in 0..tenant_count {
        tenants.push(take_tenant_no(&mut rest)?);
    }
    check_tenants(&tenants)?;
    let who_count = take_count(&mut rest, MIN_WHO_BYTES)?;
    ensure(who_count != 0, "empty actor list")?;
    let mut who = Vec::with_capacity(who_count);
    for _ in 0..who_count {
        let actor = take_bytes_s(&mut rest)?;
        check_row_key(actor)?;
        who.push(actor.to_vec());
    }
    let task = take_bytes_s(&mut rest)?.to_vec();
    let before = take_var_u64_s(&mut rest)?;
    let home_timeline = take_u64_le(&mut rest)?;
    let home_lsn = Lsn(take_var_u64_s(&mut rest)?);
    let schema_version = take_var_u64_s(&mut rest)?;
    let record_count = take_var_u64_s(&mut rest)?;
    ensure(rest.is_empty(), "trailing bytes in commit record")?;
    Ok(CommitHeader {
        time_us,
        tenants,
        who,
        task,
        before,
        home_timeline,
        home_lsn,
        schema_version,
        record_count,
    })
}

/// Encodes a canonical `Record 1` commit header.
pub fn encode_commit(header: &CommitHeader) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_tenants(&header.tenants)?;
        ensure(!header.who.is_empty(), "empty actor list")?;
        let mut p = Vec::new();
        put_var_i64(header.time_us, &mut p);
        put_var_u64(header.tenants.len() as u64, &mut p);
        for &t in &header.tenants {
            put_var_u64(t, &mut p);
        }
        put_var_u64(header.who.len() as u64, &mut p);
        for actor in &header.who {
            check_row_key(actor)?;
            put_bytes(actor, &mut p);
        }
        put_bytes(&header.task, &mut p);
        put_var_u64(header.before, &mut p);
        p.extend_from_slice(&header.home_timeline.to_le_bytes());
        put_var_u64(header.home_lsn.0, &mut p);
        put_var_u64(header.schema_version, &mut p);
        put_var_u64(header.record_count, &mut p);
        Ok(frame_record(1, &p))
    })())
}

fn check_kept_sealed(
    part: u8,
    kept: &[KeptEntry],
    new_part: Option<&RowPart>,
) -> Result<(), StoreError> {
    let Some(new_part) = new_part else {
        return Ok(());
    };
    for entry in kept {
        if entry.kind == 1
            && let Some(old) = read_part(part, &entry.contents)?
        {
            sealed_both(&old, new_part)?;
        }
    }
    Ok(())
}

fn check_delta_kept_base(is_delta: bool, kept: &[KeptEntry]) -> Result<(), StoreError> {
    if is_delta && let Some(last) = kept.last() {
        ensure(last.kind == 1, "delta without full kept base")?;
    }
    Ok(())
}

fn check_combine_cols(given: &[u8], result: &[u8]) -> Result<RowPart, StoreError> {
    let a = decode_row_part(1, given).map_err(|_| bad("bad combine given"))?;
    let b = decode_row_part(1, result).map_err(|_| bad("bad combine result"))?;
    let ([ca], [cb]) = (a.columns.as_slice(), b.columns.as_slice()) else {
        return Err(bad("combine must have exactly one column"));
    };
    ensure(
        ca.id == cb.id
            && ca.flag == cb.flag
            && matches!(
                ca.flag,
                ColumnFlag::Plain | ColumnFlag::SealedKey | ColumnFlag::SealedKeyList
            ),
        "combine columns mismatch",
    )?;
    Ok(b)
}

fn check_update_parts(
    part: u8,
    is_delta: bool,
    old_cols: &[u8],
    new_part: &[u8],
) -> Result<Option<RowPart>, StoreError> {
    let old = read_part(part, old_cols)?;
    let new = read_part(part, new_part)?;
    if let (Some(old), Some(new)) = (old.as_ref(), new.as_ref()) {
        if is_delta {
            ensure(
                old.columns.len() == new.columns.len()
                    && old
                        .columns
                        .iter()
                        .zip(&new.columns)
                        .all(|(a, b)| a.id == b.id),
                "delta old and new columns differ",
            )?;
        }
        sealed_both(old, new)?;
    }
    Ok(new)
}

fn parse_row_change<'t>(
    kind: u8,
    payload: &[u8],
    ctx: &TxCtx<'_>,
    seen: &mut Seen,
    tables: Option<&mut (dyn Tables + 't)>,
) -> Result<(), StoreError> {
    let mut rest = payload;
    let (key, part) = take_place(&mut rest, true)?;
    let now = take_now(&mut rest, &[1], ctx.lsn)?;
    let (is_delta, is_combine, body, check_part) = match kind {
        2 => {
            let body = take_bytes_s(&mut rest)?;
            let new_part = read_part(part, body)?;
            (false, false, body, new_part)
        }
        3 | 23 => {
            let is_delta = match take_u8(&mut rest)? {
                0 => false,
                1 => true,
                _ => return Err(bad("invalid update mode")),
            };
            let old_cols = take_bytes_s(&mut rest)?;
            let body = take_bytes_s(&mut rest)?;
            let new_part = check_update_parts(part, is_delta, old_cols, body)?;
            (is_delta, false, body, new_part)
        }
        _ => {
            let op = take_u8(&mut rest)?;
            ensure((1..=4).contains(&op), "invalid combine op")?;
            let given = take_bytes_s(&mut rest)?;
            let res = take_bytes_s(&mut rest)?;
            let combined_col = check_combine_cols(given, res)?;
            let (is_whole, body, check_part) = match take_u8(&mut rest)? {
                0 => (false, res, Some(combined_col)),
                1 => {
                    let whole = take_bytes_s(&mut rest)?;
                    (true, whole, read_part(part, whole)?)
                }
                _ => return Err(bad("invalid combine mode")),
            };
            (!is_whole, true, body, check_part)
        }
    };
    let kept = take_kept(&mut rest, ctx.lsn, &[1, 2, 3], 2, part)?;
    ensure(rest.is_empty(), "trailing bytes in row record")?;
    check_fits(now, &kept)?;
    check_kept_sealed(part, &kept, check_part.as_ref())?;
    check_delta_kept_base(is_delta, &kept)?;
    seen_record(seen, 2, &key, now, &kept, ctx.lsn)?;
    if let Some(tables) = tables {
        if tables.needs(Table::Row) {
            let contents = if is_delta {
                ensure(part <= 127, "cannot merge delta onto entry part")?;
                let prev = tables
                    .get(Table::Row, &key)?
                    .filter(|v| v.kind == Kind::Ordinary)
                    .ok_or_else(|| bad("delta target missing or not ordinary"))?;
                let delta_has_version = !is_combine && part == 0;
                merge_row_part(part, &prev.contents, body, delta_has_version)
                    .map_err(|_| bad("delta merge failed"))?
            } else {
                body.to_vec()
            };
            write_target(Table::Row, &key, now, contents, tables)?;
        }
        write_kept(Table::Row, &key, &kept, tables)?;
    }
    Ok(())
}

fn check_delete_old(
    part: u8,
    now: NowSpec,
    kept: &[KeptEntry],
    old_contents: &[u8],
) -> Result<(), StoreError> {
    check_fits(now, kept)?;
    ensure(
        old_contents.is_empty() == kept.iter().any(|e| e.kind == 1),
        "old contents must stand in one place",
    )?;
    if !old_contents.is_empty() {
        let _ = read_part(part, old_contents)?;
    }
    Ok(())
}

fn parse_row_delete<'t>(
    payload: &[u8],
    ctx: &TxCtx<'_>,
    seen: &mut Seen,
    tables: Option<&mut (dyn Tables + 't)>,
) -> Result<(), StoreError> {
    let mut rest = payload;
    let (key, part) = take_place(&mut rest, true)?;
    let now = take_now(&mut rest, &[0, 2], ctx.lsn)?;
    let kept = take_kept(&mut rest, ctx.lsn, &[1, 2, 3], 2, part)?;
    let old_contents = take_bytes_s(&mut rest)?;
    ensure(rest.is_empty(), "trailing bytes in delete record")?;
    check_delete_old(part, now, &kept, old_contents)?;
    seen_record(seen, 2, &key, now, &kept, ctx.lsn)?;
    if let Some(tables) = tables {
        write_target(Table::Row, &key, now, Vec::new(), tables)?;
        write_kept(Table::Row, &key, &kept, tables)?;
    }
    Ok(())
}

/// Encodes a canonical `Record 2` insert record.
pub fn encode_insert(
    origin: Origin,
    place: &Place,
    now: NowSpec,
    contents: &[u8],
    kept: &[KeptEntry],
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        let mut p = Vec::new();
        put_origin(origin, &mut p)?;
        let _key = put_place(place, &mut p)?;
        put_now(now, &[1], tx_lsn, &mut p)?;
        let new_part = read_part(place.part, contents)?;
        put_bytes(contents, &mut p);
        put_kept(kept, tx_lsn, &[1, 2, 3], 2, place.part, &mut p)?;
        check_fits(now, kept)?;
        check_kept_sealed(place.part, kept, new_part.as_ref())?;
        Ok(frame_record(2, &p))
    })())
}

/// Encodes a canonical `Record 3` update (or `Record 23` when `computed` is `true`).
#[allow(
    clippy::too_many_arguments,
    reason = "matches brief 1.11 public signature"
)]
pub fn encode_update(
    computed: bool,
    origin: Origin,
    place: &Place,
    now: NowSpec,
    is_delta: bool,
    old_cols: &[u8],
    new_part: &[u8],
    kept: &[KeptEntry],
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        let mut p = Vec::new();
        put_origin(origin, &mut p)?;
        let _key = put_place(place, &mut p)?;
        put_now(now, &[1], tx_lsn, &mut p)?;
        p.push(u8::from(is_delta));
        let checked_new = check_update_parts(place.part, is_delta, old_cols, new_part)?;
        put_bytes(old_cols, &mut p);
        put_bytes(new_part, &mut p);
        put_kept(kept, tx_lsn, &[1, 2, 3], 2, place.part, &mut p)?;
        check_fits(now, kept)?;
        check_kept_sealed(place.part, kept, checked_new.as_ref())?;
        check_delta_kept_base(is_delta, kept)?;
        Ok(frame_record(if computed { 23 } else { 3 }, &p))
    })())
}

/// Encodes a canonical `Record 4` delete record.
pub fn encode_delete(
    origin: Origin,
    place: &Place,
    now: NowSpec,
    kept: &[KeptEntry],
    old_contents: &[u8],
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        let mut p = Vec::new();
        put_origin(origin, &mut p)?;
        let _key = put_place(place, &mut p)?;
        put_now(now, &[0, 2], tx_lsn, &mut p)?;
        put_kept(kept, tx_lsn, &[1, 2, 3], 2, place.part, &mut p)?;
        check_delete_old(place.part, now, kept, old_contents)?;
        put_bytes(old_contents, &mut p);
        Ok(frame_record(4, &p))
    })())
}

/// Encodes a canonical `Record 5` combine record.
#[allow(
    clippy::too_many_arguments,
    reason = "matches brief 1.11 public signature"
)]
pub fn encode_combine(
    origin: Origin,
    place: &Place,
    now: NowSpec,
    op: u8,
    given: &[u8],
    result: &[u8],
    whole_part: Option<&[u8]>,
    kept: &[KeptEntry],
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        ensure((1..=4).contains(&op), "invalid combine op")?;
        let mut p = Vec::new();
        put_origin(origin, &mut p)?;
        let _key = put_place(place, &mut p)?;
        put_now(now, &[1], tx_lsn, &mut p)?;
        p.push(op);
        let col_part = check_combine_cols(given, result)?;
        put_bytes(given, &mut p);
        put_bytes(result, &mut p);
        let check_part = match whole_part {
            None => {
                p.push(0);
                Some(col_part)
            }
            Some(whole) => {
                p.push(1);
                let parsed = read_part(place.part, whole)?;
                put_bytes(whole, &mut p);
                parsed
            }
        };
        put_kept(kept, tx_lsn, &[1, 2, 3], 2, place.part, &mut p)?;
        check_fits(now, kept)?;
        check_kept_sealed(place.part, kept, check_part.as_ref())?;
        check_delta_kept_base(whole_part.is_none(), kept)?;
        Ok(frame_record(5, &p))
    })())
}

fn check_once_contents(contents: &[u8]) -> Result<(), StoreError> {
    let mut v = contents;
    let _expiry = take_var_i64_s(&mut v)?;
    let _fp = take_fixed::<16>(&mut v)?;
    let status = take_u8(&mut v)?;
    ensure(matches!(status, 1 | 2), "invalid once status")?;
    let flag = take_u8(&mut v)?;
    ensure(flag <= 4, "invalid once answer flag")?;
    if !matches!(flag, 1 | 4) {
        let answer = take_bytes_s(&mut v)?;
        check_seal_len(flag, answer.len())?;
    }
    ensure(v.is_empty(), "trailing bytes in once contents")
}

fn parse_once<'t>(
    payload: &[u8],
    ctx: &TxCtx<'_>,
    tables: Option<&mut (dyn Tables + 't)>,
) -> Result<(), StoreError> {
    let [tenant] = ctx.tenants else {
        return Err(bad("once requires single tenant"));
    };
    let mut rest = payload;
    let suffix = take_bytes_s(&mut rest)?;
    let contents = take_bytes_s(&mut rest)?;
    ensure(rest.is_empty(), "trailing bytes in once record")?;
    let mut key = Vec::with_capacity(suffix.len().saturating_add(8));
    key.extend_from_slice(&tenant.to_be_bytes());
    key.extend_from_slice(suffix);
    let _ =
        check_tree_key(Table::Once, &key, ctx.lsn, false).map_err(|_| bad("invalid once key"))?;
    check_once_contents(contents)?;
    if let Some(tables) = tables
        && tables.needs(Table::Once)
    {
        tables.put(
            Table::Once,
            &key,
            Value {
                kind: Kind::Ordinary,
                lsn: ctx.lsn,
                older: None,
                contents: contents.to_vec(),
            },
        )?;
    }
    Ok(())
}

/// Encodes a canonical `Record 9` write-key or transaction-identity record.
pub fn encode_once(once_key_suffix: &[u8], contents: &[u8]) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        let mut key = Vec::with_capacity(once_key_suffix.len().saturating_add(8));
        key.extend_from_slice(&0_u64.to_be_bytes());
        key.extend_from_slice(once_key_suffix);
        let _ = check_tree_key(Table::Once, &key, Lsn(1), false)
            .map_err(|_| bad("invalid once key"))?;
        check_once_contents(contents)?;
        let mut p = Vec::new();
        put_bytes(once_key_suffix, &mut p);
        put_bytes(contents, &mut p);
        Ok(frame_record(9, &p))
    })())
}

fn resolve_range_table(tenant: u64, tree: u8, from: &[u8], to: &[u8]) -> Result<Table, StoreError> {
    ensure(tree != 10, "range drop forbids at tree")?;
    let table = table_from_number(tree).ok_or_else(|| bad("unknown range tree"))?;
    check_range_bounds(tenant, table, from, to).map_err(|_| bad("invalid range bounds"))?;
    Ok(table)
}

fn parse_range_drop<'t>(
    payload: &[u8],
    ctx: &TxCtx<'_>,
    tables: Option<&mut (dyn Tables + 't)>,
) -> Result<(), StoreError> {
    ensure(ctx.tenants.len() == 1, "range drop requires single tenant")?;
    let mut rest = payload;
    let tenant = take_tenant_no(&mut rest)?;
    let tree = take_u8(&mut rest)?;
    let from = take_bytes_s(&mut rest)?;
    let to = take_bytes_s(&mut rest)?;
    ensure(rest.is_empty(), "trailing bytes in range drop")?;
    let table = resolve_range_table(tenant, tree, from, to)?;
    if let Some(tables) = tables
        && tables.needs(table)
    {
        tables.drop_range(table, from, to)?;
    }
    Ok(())
}

/// Encodes a canonical `Record 22` range-drop record.
pub fn encode_range_drop(
    tenant: u64,
    tree: u8,
    from: &[u8],
    to: &[u8],
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        let _ = resolve_range_table(tenant, tree, from, to)?;
        let mut p = Vec::new();
        put_var_u64(tenant, &mut p);
        p.push(tree);
        put_bytes(from, &mut p);
        put_bytes(to, &mut p);
        Ok(frame_record(22, &p))
    })())
}

fn other_spec(tree: u8) -> Result<(&'static [u8], &'static [u8]), StoreError> {
    match tree {
        1 | 11 => Ok((&[0, 1], &[])),
        2 => Ok((&[0, 1, 2], &[1, 2, 3])),
        3..=6 => Ok((&[0, 1, 2], &[1, 2])),
        8 => Ok((&[0, 1, 2, 3], &[])),
        9 => Ok((&[0, 1, 4], &[])),
        _ => Err(bad("tree not allowed in record 26")),
    }
}

fn check_owner_and_key_tenant(
    owner: Option<u64>,
    key: &[u8],
    tenants: &[u64],
) -> Result<(), StoreError> {
    if let Some(ow) = owner {
        ensure(
            tenants.binary_search(&ow).is_ok(),
            "owner not in commit tenants",
        )?;
        ensure(
            key.first_chunk::<8>().is_some_and(|&kt_bytes| {
                let kt = u64::from_be_bytes(kt_bytes);
                kt == ow || tenants.binary_search(&kt).is_err()
            }),
            "key belongs to another commit tenant",
        )?;
    }
    Ok(())
}

fn check_tree_contents(
    of: u8,
    part: u8,
    body: &[u8],
    key: &[u8],
    tx_lsn: Lsn,
    depth: usize,
) -> Result<(), StoreError> {
    match of {
        1 => match key.get(8) {
            Some(1) => {
                let _ = decode_meta_last_lsn(body, tx_lsn).map_err(|_| bad("bad meta last lsn"))?;
            }
            Some(2) => {
                let _ =
                    decode_meta_timelines(body, tx_lsn).map_err(|_| bad("bad meta timelines"))?;
            }
            Some(3) => {
                let _ = decode_meta_tenant_keys(body).map_err(|_| bad("bad meta keys"))?;
            }
            _ => {
                let _ = decode_meta_erasing(body).map_err(|_| bad("bad meta erasing"))?;
            }
        },
        2 => {
            let _ = read_part(part, body)?;
        }
        3 => {
            let mut r = body;
            check_row_key(take_bytes_s(&mut r)?)?;
            ensure(r.is_empty(), "trailing bytes in unique contents")?;
        }
        4 | 5 => ensure(body.is_empty(), "index or link cannot hold contents")?,
        11 => {
            ensure(depth < MAX_BROUGHT_DEPTH, "brought nesting too deep")?;
            let ([ten_b, lsn_b], []) = key.as_chunks::<8>() else {
                return Err(bad("bad brought key"));
            };
            let brought_tenant = u64::from_be_bytes(*ten_b);
            let brought_lsn = Lsn(u64::from_be_bytes(*lsn_b));
            let (consumed, inner_tenants) =
                parse_tx_with_depth(body, brought_lsn, depth.wrapping_add(1), None, None)?;
            ensure(consumed == body.len(), "brought must hold one transaction")?;
            ensure(
                inner_tenants.binary_search(&brought_tenant).is_ok(),
                "brought transaction belongs to another tenant",
            )?;
        }
        _ => {}
    }
    Ok(())
}

fn check_past_now(tree: u8, of: u8, filed_at: Option<Lsn>, now: NowSpec) -> Result<(), StoreError> {
    if tree == 8 && now.kind != 0 {
        let at = filed_at.ok_or_else(|| bad("missing past filed lsn"))?;
        ensure(
            now.lsn <= at && now.note.is_none_or(|n| n <= now.lsn),
            "past value lsn out of range",
        )?;
        if now.kind == 3 {
            ensure(of == 2 && now.lsn == at, "invalid inherited past entry")?;
        }
    }
    Ok(())
}

fn parse_other_line_payload<'t>(
    rest: &mut &[u8],
    tree: u8,
    owner: Option<u64>,
    is_entry: bool,
    ctx: &TxCtx<'_>,
    seen: &mut Seen,
    tables: Option<&mut (dyn Tables + 't)>,
) -> Result<(), StoreError> {
    let (now_kinds, kept_kinds) = other_spec(tree)?;
    let table = table_from_number(tree).ok_or_else(|| bad("unknown tree"))?;
    let key = take_bytes_s(rest)?;
    check_owner_and_key_tenant(owner, key, ctx.tenants)?;
    let checked =
        check_tree_key(table, key, ctx.lsn, is_entry).map_err(|_| bad("invalid tree key"))?;
    let of = table_number(checked.content_table);
    let part = checked.row_part.unwrap_or(0);
    let now = take_now(rest, now_kinds, ctx.lsn)?;
    let full = now.kind == 1 || (now.kind == 2 && of == 3);
    let contents = if full { take_bytes_s(rest)? } else { &[] };
    let kept = take_kept(rest, ctx.lsn, kept_kinds, of, part)?;
    check_fits(now, &kept)?;
    check_past_now(tree, of, checked.filed_at, now)?;
    if full {
        if tree == 9 {
            ensure(contents.is_empty(), "past_order cannot hold contents")?;
        } else {
            check_tree_contents(of, part, contents, key, ctx.lsn, ctx.depth)?;
        }
    }
    seen_record(seen, tree, key, now, &kept, ctx.lsn)?;
    if let Some(tables) = tables {
        write_target(table, key, now, contents.to_vec(), tables)?;
        write_kept(table, key, &kept, tables)?;
    }
    Ok(())
}

fn parse_others<'t>(
    payload: &[u8],
    ctx: &TxCtx<'_>,
    seen: &mut Seen,
    mut tables: Option<&mut (dyn Tables + 't)>,
) -> Result<(), StoreError> {
    let mut rest = payload;
    let set_count = take_count(&mut rest, MIN_SET_BYTES)?;
    let mut sets = Vec::with_capacity(set_count);
    let mut distinct = BTreeSet::new();
    for _ in 0..set_count {
        let ids = take_ids(&mut rest)?;
        ensure(distinct.insert(ids.clone()), "duplicate key id set")?;
        sets.push(ids);
    }
    let line_count = take_count(&mut rest, MIN_LINE_BYTES)?;
    ensure(line_count != 0, "empty record 26")?;
    let mut used = vec![false; sets.len()];
    for _ in 0..line_count {
        let flag = take_u8(&mut rest)?;
        ensure(flag <= 6 && flag != 5, "invalid record 26 line flag")?;
        let set_index = if flag & 1 != 0 {
            Some(take_var_u64_s(&mut rest)?)
        } else {
            None
        };
        let owner = if flag & 2 != 0 {
            Some(take_tenant_no(&mut rest)?)
        } else {
            None
        };
        ensure(
            owner.is_some() == (ctx.tenants.len() > 1),
            "owner flag mismatch",
        )?;
        let tree = take_u8(&mut rest)?;
        let _ = other_spec(tree)?;
        if let Some(s) = set_index {
            ensure(!matches!(tree, 1 | 2 | 11), "tree cannot be sealed")?;
            let idx = usize::try_from(s).map_err(|_| bad("set index overflow"))?;
            let (Some(key_ids), Some(slot)) = (sets.get(idx), used.get_mut(idx)) else {
                return Err(bad("set index out of range"));
            };
            *slot = true;
            let sealed = take_bytes_s(&mut rest)?;
            ensure(
                sealed.len() >= MIN_SEALED_LINE_BYTES,
                "sealed line too short",
            )?;
            if let Some(ow) = owner {
                ensure(
                    ctx.tenants.binary_search(&ow).is_ok(),
                    "owner not in commit tenants",
                )?;
            }
            if let Some(tables) = tables.as_deref_mut() {
                let opener = ctx.opener.ok_or_else(|| bad("missing key opener"))?;
                let plain = opener.open(tree, key_ids, sealed)?;
                let mut plain_rest = plain.as_slice();
                parse_other_line_payload(
                    &mut plain_rest,
                    tree,
                    owner,
                    false,
                    ctx,
                    seen,
                    Some(tables),
                )?;
                ensure(plain_rest.is_empty(), "trailing bytes in opened line")?;
            }
        } else {
            parse_other_line_payload(
                &mut rest,
                tree,
                owner,
                flag & 4 != 0,
                ctx,
                seen,
                tables.as_deref_mut(),
            )?;
        }
    }
    ensure(used.into_iter().all(|u| u), "unused key id set")?;
    ensure(rest.is_empty(), "trailing bytes in record 26")
}

/// Encodes a canonical `Record 26` multi-tree record.
pub fn encode_others(
    sets: &[Vec<[u8; 16]>],
    lines: &[OtherLine],
    tenants: &[u64],
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_lsn(tx_lsn)?;
        check_tenants(tenants)?;
        ensure(!lines.is_empty(), "empty record 26")?;
        let mut p = Vec::new();
        put_var_u64(sets.len() as u64, &mut p);
        let mut distinct = BTreeSet::new();
        for set in sets {
            put_ids(set, &mut p)?;
            ensure(distinct.insert(set.as_slice()), "duplicate key id set")?;
        }
        put_var_u64(lines.len() as u64, &mut p);
        let mut used = vec![false; sets.len()];
        for line in lines {
            encode_other_line(line, tenants, tx_lsn, &mut used, &mut p)?;
        }
        ensure(used.into_iter().all(|u| u), "unused key id set")?;
        Ok(frame_record(26, &p))
    })())
}

fn encode_other_line(
    line: &OtherLine,
    tenants: &[u64],
    tx_lsn: Lsn,
    used: &mut [bool],
    out: &mut Vec<u8>,
) -> Result<(), StoreError> {
    match line {
        OtherLine::Sealed {
            set_index,
            owner,
            tree,
            sealed,
        } => {
            ensure(
                owner.is_some() == (tenants.len() > 1),
                "owner flag mismatch",
            )?;
            let _ = other_spec(*tree)?;
            ensure(!matches!(tree, 1 | 2 | 11), "tree cannot be sealed")?;
            let idx = usize::try_from(*set_index).map_err(|_| bad("set index overflow"))?;
            let slot = used
                .get_mut(idx)
                .ok_or_else(|| bad("set index out of range"))?;
            *slot = true;
            ensure(
                sealed.len() >= MIN_SEALED_LINE_BYTES,
                "sealed line too short",
            )?;
            let mut flag = 1_u8;
            if owner.is_some() {
                flag |= 2;
            }
            out.push(flag);
            put_var_u64(*set_index, out);
            if let Some(ow) = *owner {
                check_tenant(ow)?;
                ensure(
                    tenants.binary_search(&ow).is_ok(),
                    "owner not in commit tenants",
                )?;
                put_var_u64(ow, out);
            }
            out.push(*tree);
            put_bytes(sealed, out);
        }
        OtherLine::Open {
            tree,
            owner,
            is_entry,
            key,
            now,
            contents,
            kept,
        } => {
            ensure(
                owner.is_some() == (tenants.len() > 1),
                "owner flag mismatch",
            )?;
            let (now_kinds, kept_kinds) = other_spec(*tree)?;
            let table = table_from_number(*tree).ok_or_else(|| bad("unknown tree"))?;
            check_owner_and_key_tenant(*owner, key, tenants)?;
            let checked = check_tree_key(table, key, tx_lsn, *is_entry)
                .map_err(|_| bad("invalid tree key"))?;
            let of = table_number(checked.content_table);
            let part = checked.row_part.unwrap_or(0);
            let mut flag = 0_u8;
            if owner.is_some() {
                flag |= 2;
            }
            if *is_entry {
                flag |= 4;
            }
            out.push(flag);
            if let Some(ow) = *owner {
                check_tenant(ow)?;
                put_var_u64(ow, out);
            }
            out.push(*tree);
            put_bytes(key, out);
            put_now(*now, now_kinds, tx_lsn, out)?;
            let full = now.kind == 1 || (now.kind == 2 && of == 3);
            if full {
                if *tree == 9 {
                    ensure(contents.is_empty(), "past_order cannot hold contents")?;
                } else {
                    check_tree_contents(of, part, contents, key, tx_lsn, 0)?;
                }
                put_bytes(contents, out);
            } else {
                ensure(contents.is_empty(), "unexpected line contents")?;
            }
            put_kept(kept, tx_lsn, kept_kinds, of, part, out)?;
            check_fits(*now, kept)?;
            check_past_now(*tree, of, checked.filed_at, *now)?;
        }
    }
    Ok(())
}

fn parse_control(kind: u8, payload: &[u8], ctx: &TxCtx<'_>) -> Result<(), StoreError> {
    let mut rest = payload;
    match kind {
        10 => {
            let branch = take_tenant_no(&mut rest)?;
            let parent = take_tenant_no(&mut rest)?;
            ensure(branch != parent, "branch of itself")?;
            check_earlier(Lsn(take_var_u64_s(&mut rest)?), ctx.lsn)?;
            let _home_timeline = take_u64_le(&mut rest)?;
            let _home_lsn = take_var_u64_s(&mut rest)?;
        }
        11 | 12 | 14 | 16 => {
            let _layer = take_tenant_no(&mut rest)?;
        }
        13 => {
            let _layer = take_tenant_no(&mut rest)?;
            ensure((1..=4).contains(&take_u8(&mut rest)?), "bad layer kind")?;
        }
        15 => {
            let _layer = take_tenant_no(&mut rest)?;
            ensure(take_u8(&mut rest)? <= 1, "bad fold step")?;
        }
        17 => {
            let _tenant = take_tenant_no(&mut rest)?;
            let _db_id = take_fixed::<16>(&mut rest)?;
            let _lane_id = take_u32_le(&mut rest)?;
            let (_, consumed) =
                take_meta_timelines(rest, ctx.lsn).map_err(|_| bad("bad timelines"))?;
            rest = rest.get(consumed..).ok_or_else(|| bad("truncated"))?;
            let _brought_count = take_var_u64_s(&mut rest)?;
        }
        18 => {
            let _tenant = take_tenant_no(&mut rest)?;
            let _new_lane = take_u32_le(&mut rest)?;
        }
        19 => {
            let _version = take_var_u64_s(&mut rest)?;
        }
        20 => {
            let _version = take_var_u64_s(&mut rest)?;
            let _step = take_var_u64_s(&mut rest)?;
            let _lane = take_u32_le(&mut rest)?;
        }
        21 => {
            let _ids = take_ids(&mut rest)?;
            let count = take_count(&mut rest, MIN_PLACE_BYTES)?;
            for _ in 0..count {
                let _ = take_place(&mut rest, false)?;
            }
        }
        24 => {
            let _timeline = take_u64_le(&mut rest)?;
            check_earlier(Lsn(take_var_u64_s(&mut rest)?), ctx.lsn)?;
        }
        25 => {
            ensure(matches!(take_u8(&mut rest)?, 1 | 2), "bad clock mode")?;
            let _time_us = take_var_i64_s(&mut rest)?;
        }
        28 => {
            let _new_tl = take_u64_le(&mut rest)?;
            let _prev_tl = take_u64_le(&mut rest)?;
            ensure(take_var_u64_s(&mut rest)? < ctx.lsn.0, "bad prev last lsn")?;
        }
        29 => {
            let tenant = take_tenant_no(&mut rest)?;
            ensure(ctx.tenants == [tenant], "restore mark of another tenant")?;
            let _mark_id = take_fixed::<8>(&mut rest)?;
        }
        _ => return Err(bad("unknown or forbidden record kind")),
    }
    ensure(rest.is_empty(), "trailing bytes in control record")
}

fn parse_record<'t>(
    kind: u8,
    payload: &[u8],
    ctx: &TxCtx<'_>,
    seen: &mut Seen,
    tables: Option<&mut (dyn Tables + 't)>,
) -> Result<(), StoreError> {
    match kind {
        2 | 3 | 5 | 23 => parse_row_change(kind, payload, ctx, seen, tables),
        4 => parse_row_delete(payload, ctx, seen, tables),
        9 => parse_once(payload, ctx, tables),
        22 => parse_range_drop(payload, ctx, tables),
        26 => parse_others(payload, ctx, seen, tables),
        128..=255 => Ok(()),
        _ => parse_control(kind, payload, ctx),
    }
}

fn parse_tx_with_depth<'t>(
    bytes: &[u8],
    tx_lsn: Lsn,
    depth: usize,
    mut tables: Option<&mut (dyn Tables + 't)>,
    opener: Option<&dyn KeyOpener>,
) -> Result<(usize, Vec<u64>), StoreError> {
    check_lsn(tx_lsn)?;
    let (&first_kind, mut cursor) = bytes
        .split_first()
        .ok_or_else(|| bad("empty transaction"))?;
    ensure(first_kind == 1, "transaction must start with commit")?;
    let payload = take_bytes_s(&mut cursor)?;
    let header = decode_commit_payload(payload)?;
    let ctx = TxCtx {
        lsn: tx_lsn,
        tenants: &header.tenants,
        depth,
        opener,
    };
    let mut seen = Seen::new();
    for _ in 0..header.record_count {
        let (&kind, after_kind) = cursor.split_first().ok_or_else(|| bad("missing record"))?;
        ensure(kind != 1, "unexpected commit inside transaction")?;
        cursor = after_kind;
        let rec_payload = take_bytes_s(&mut cursor)?;
        parse_record(kind, rec_payload, &ctx, &mut seen, tables.as_deref_mut())?;
    }
    Ok((bytes.len().wrapping_sub(cursor.len()), header.tenants))
}

/// Encodes a canonical `Record 28` lane-opened record.
pub fn encode_lane_opened(
    new_timeline: u64,
    prev_timeline: u64,
    prev_last_lsn: Lsn,
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_lsn(tx_lsn)?;
        ensure(prev_last_lsn < tx_lsn, "prev_last_lsn not earlier")?;
        let mut p = Vec::new();
        p.extend_from_slice(&new_timeline.to_le_bytes());
        p.extend_from_slice(&prev_timeline.to_le_bytes());
        put_var_u64(prev_last_lsn.0, &mut p);
        Ok(frame_record(28, &p))
    })())
}

/// Encodes a canonical `Record 10` branch-started record.
pub fn encode_branch_started(
    branch: u64,
    parent: u64,
    start_lsn: Lsn,
    home_timeline: u64,
    home_lsn: Lsn,
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_lsn(tx_lsn)?;
        check_tenant(branch)?;
        check_tenant(parent)?;
        ensure(branch != parent, "branch of itself")?;
        check_earlier(start_lsn, tx_lsn)?;
        let mut p = Vec::new();
        put_var_u64(branch, &mut p);
        put_var_u64(parent, &mut p);
        put_var_u64(start_lsn.0, &mut p);
        p.extend_from_slice(&home_timeline.to_le_bytes());
        put_var_u64(home_lsn.0, &mut p);
        Ok(frame_record(10, &p))
    })())
}

/// Encodes a canonical layer or branch event (`kind` in `11..=16`).
pub fn encode_layer_event(kind: u8, layer: u64, extra: Option<u8>) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_tenant(layer)?;
        let mut p = Vec::new();
        put_var_u64(layer, &mut p);
        match (kind, extra) {
            (11 | 12 | 14 | 16, None) => {}
            (13, Some(v @ 1..=4)) | (15, Some(v @ 0..=1)) => p.push(v),
            _ => return Err(bad("invalid layer event")),
        }
        Ok(frame_record(kind, &p))
    })())
}

/// Encodes a canonical `Record 17` tenant-arrived record.
pub fn encode_tenant_arrived(
    tenant: u64,
    db_id: [u8; 16],
    lane_id: u32,
    timelines: &[TimelineEntry],
    brought_count: u64,
    tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_lsn(tx_lsn)?;
        check_tenant(tenant)?;
        let tl_bytes =
            encode_meta_timelines(timelines, tx_lsn).map_err(|_| bad("bad timelines"))?;
        let mut p = Vec::new();
        put_var_u64(tenant, &mut p);
        p.extend_from_slice(&db_id);
        p.extend_from_slice(&lane_id.to_le_bytes());
        p.extend_from_slice(&tl_bytes);
        put_var_u64(brought_count, &mut p);
        Ok(frame_record(17, &p))
    })())
}

/// Encodes a canonical `Record 18` tenant-left record.
pub fn encode_tenant_left(tenant: u64, new_lane: u32) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_tenant(tenant)?;
        let mut p = Vec::new();
        put_var_u64(tenant, &mut p);
        p.extend_from_slice(&new_lane.to_le_bytes());
        Ok(frame_record(18, &p))
    })())
}

/// Encodes a canonical `Record 19` or `Record 20` schema event.
pub fn encode_schema_event(
    version: u64,
    step_and_lane: Option<(u64, u32)>,
) -> Result<Vec<u8>, StoreError> {
    let mut p = Vec::new();
    put_var_u64(version, &mut p);
    let kind = if let Some((step, lane)) = step_and_lane {
        put_var_u64(step, &mut p);
        p.extend_from_slice(&lane.to_le_bytes());
        20
    } else {
        19
    };
    Ok(frame_record(kind, &p))
}

/// Encodes a canonical `Record 21` erasure record.
pub fn encode_erasure(key_ids: &[[u8; 16]], places: &[Place]) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        let mut p = Vec::new();
        put_ids(key_ids, &mut p)?;
        put_var_u64(places.len() as u64, &mut p);
        for place in places {
            let _key = put_place(place, &mut p)?;
        }
        Ok(frame_record(21, &p))
    })())
}

/// Encodes a canonical `Record 24` undo record.
pub fn encode_undo(timeline: u64, target_lsn: Lsn, tx_lsn: Lsn) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_lsn(tx_lsn)?;
        check_earlier(target_lsn, tx_lsn)?;
        let mut p = Vec::new();
        p.extend_from_slice(&timeline.to_le_bytes());
        put_var_u64(target_lsn.0, &mut p);
        Ok(frame_record(24, &p))
    })())
}

/// Encodes a canonical `Record 25` clock record.
pub fn encode_clock(mode: u8, time_us: i64) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        ensure(matches!(mode, 1 | 2), "invalid clock mode")?;
        let mut p = Vec::new();
        p.push(mode);
        put_var_i64(time_us, &mut p);
        Ok(frame_record(25, &p))
    })())
}

/// Encodes a canonical `Record 29` restore-mark removal record.
pub fn encode_restore_mark(tenant: u64, mark_id: [u8; 8]) -> Result<Vec<u8>, StoreError> {
    as_bad_records((|| {
        check_tenant(tenant)?;
        let mut p = Vec::new();
        put_var_u64(tenant, &mut p);
        p.extend_from_slice(&mark_id);
        Ok(frame_record(29, &p))
    })())
}
