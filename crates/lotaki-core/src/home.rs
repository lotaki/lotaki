//! Schema, tenants, monotonic numbers, and `meta` codecs for `home` (tenant `1`).

pub use crate::home_schema::{
    ColumnDef, IndexDef, LinkDef, Schema, TableDef, decode_schema, encode_schema,
    fill_missing_defaults, validate_schema,
};
use crate::home_schema::{
    bad_schema, check_ascending, decode_schema as decode_schema_bytes, ensure_home, take_byte,
    take_count, take_fixed, take_fixed_vec, take_u32_le, take_u64_le, take_utf8,
};
use crate::row::{
    ColumnFlag, RowError, decode_row_part, put_bytes, put_var_u64, take_bytes, take_var_u64,
};
use lotaki_store::key::{KeyError, MetaKey, is_nfc_17, meta_key};
use lotaki_store::{
    Change, Expect, Kind, Lsn, Save, Store, StoreError, Table, Transaction, Value, View,
};
use std::fmt::{self, Debug, Display, Formatter};
use std::ops::ControlFlow;
use std::sync::Arc;

/// Internal tenant number for the lane itself.
pub const TENANT_LANE: u64 = 0;
/// Internal tenant number for `home`.
pub const TENANT_HOME: u64 = 1;
/// Internal tenant number for installation-wide records.
pub const TENANT_INSTALLATION: u64 = 2;
/// First tenant number that may be assigned to a customer tenant, branch, or layer.
pub const FIRST_DYNAMIC_TENANT: u64 = 16;
/// Start of the upper-half range used for customer-defined runtime tables and fields.
pub const CUSTOMER_NUMBER_START: u32 = 1 << 31;
/// First table number reserved for user-declared schema tables.
pub const USER_TABLE_START: u32 = 1024;
/// Maximum byte length of a tenant name.
pub const MAX_TENANT_NAME_BYTES: usize = 255;

/// Core `home` table for tenant records.
pub const TABLE_TENANT: u32 = 1;
/// Core `home` table for monotonic number ranges.
pub const TABLE_NUMBER_RANGE: u32 = 2;
/// Core `home` table for schema versions.
pub const TABLE_SCHEMA_VERSION: u32 = 3;
/// Core `home` table for plugins.
pub const TABLE_PLUGIN: u32 = 4;
/// Core `home` table for global roles.
pub const TABLE_GLOBAL_ROLE: u32 = 5;
/// Core `home` table for global entries.
pub const TABLE_GLOBAL_ENTRY: u32 = 6;
/// Core `home` table for branch needs.
pub const TABLE_BRANCH_NEED: u32 = 7;
/// Core `home` table for confirmations.
pub const TABLE_CONFIRM: u32 = 8;
/// Core `home` table for finished erasures.
pub const TABLE_ERASED: u32 = 9;
/// Core `home` table for active erasures.
pub const TABLE_ERASING: u32 = 10;
/// Core `home` table for files due for removal.
pub const TABLE_FILES_DUE: u32 = 11;
/// Core `home` table for receipts.
pub const TABLE_RECEIPT: u32 = 12;
/// Core `home` table for clocks.
pub const TABLE_CLOCK: u32 = 13;

const MIN_TIMELINE_BYTES: usize = 14;
const MIN_MONTHLY_KEY_BYTES: usize = 17;
const MIN_ERASURE_BYTES: usize = 17;
const DECIMAL_NON_NEG_PREFIX: [u8; 8] = [0x80, 0, 0, 0, 0, 0, 0, 0];

fn bad_tenant(why: &'static str) -> HomeError {
    HomeError::InvalidTenant(why.to_owned())
}

fn bad_timeline(why: &'static str) -> HomeError {
    HomeError::InvalidTimeline(why.to_owned())
}

fn bad_meta_keys(why: &'static str) -> HomeError {
    HomeError::InvalidMetaKeys(why.to_owned())
}

fn bad_meta_erasure(why: &'static str) -> HomeError {
    HomeError::InvalidMetaErasure(why.to_owned())
}

fn check_lsn(lsn: Lsn) -> Result<(), HomeError> {
    ensure_home(
        (1..Lsn::LIMIT).contains(&lsn.0),
        HomeError::Key(KeyError::BadLsn),
    )
}

/// Which monotonic counter in `home` is being allocated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NumberKind {
    /// Tenant, branch, or layer identifier.
    TenantOrBranchOrLayer = 1,
    /// User-declared table identifier.
    Table = 2,
    /// Index identifier.
    Index = 3,
    /// Hook identifier.
    Hook = 4,
    /// Column kind identifier.
    ColumnKind = 5,
    /// Index kind identifier.
    IndexKind = 6,
    /// Permission identifier.
    Permission = 7,
    /// Role identifier.
    Role = 8,
    /// Plugin identifier (`0` is `core`).
    Plugin = 9,
    /// Lane identifier.
    Lane = 10,
}

/// Returns the first valid value for `kind` before any allocation.
#[must_use]
pub const fn first_number(kind: NumberKind) -> u64 {
    match kind {
        NumberKind::TenantOrBranchOrLayer => FIRST_DYNAMIC_TENANT,
        NumberKind::Table => 1024,
        NumberKind::Index
        | NumberKind::Hook
        | NumberKind::ColumnKind
        | NumberKind::IndexKind
        | NumberKind::Permission
        | NumberKind::Role
        | NumberKind::Plugin
        | NumberKind::Lane => 1,
    }
}

/// Returns the highest allocatable value (inclusive) for `kind`.
#[must_use]
pub const fn max_number(kind: NumberKind) -> u64 {
    match kind {
        NumberKind::TenantOrBranchOrLayer => u64::MAX.wrapping_sub(1),
        NumberKind::Table
        | NumberKind::Index
        | NumberKind::Hook
        | NumberKind::ColumnKind
        | NumberKind::IndexKind
        | NumberKind::Permission
        | NumberKind::Role => 2_147_483_647,
        NumberKind::Plugin => 65_535,
        NumberKind::Lane => 4_294_967_295,
    }
}

/// Lifecycle state of a tenant stored in `home`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TenantState {
    /// Tenant is arriving on a lane.
    Arriving = 1,
    /// Tenant is open for reads and writes.
    Open = 2,
    /// Tenant is moving between lanes.
    Moving = 3,
    /// Tenant awaits a restore decision.
    WaitingRestoreDecision = 4,
    /// Tenant is closed.
    Closed = 5,
    /// Tenant deletion is in progress.
    BeingDeleted = 6,
    /// Tenant has been deleted.
    Deleted = 7,
}

/// Versioned tenant settings payload stored inside `TenantInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TenantSettings {
    /// Format version (`0` in version 0).
    pub version: u64,
    /// Version-specific settings bytes (empty in version 0).
    pub payload: Vec<u8>,
}

/// A tenant record in `home`'s `tenant` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TenantInfo {
    /// Assigned tenant identifier (`FIRST_DYNAMIC_TENANT..u64::MAX`).
    pub id: u64,
    /// Normalized, trimmed, non-empty tenant name (`<= MAX_TENANT_NAME_BYTES`).
    pub name: String,
    /// Immutable 16-byte lasting identity for this tenant.
    pub lasting_id: [u8; 16],
    /// Current lane hosting this tenant (`>= 1`).
    pub lane: u32,
    /// Lanes the tenant has left that can still need one of its lines (disjoint from `lane`).
    pub needing_lanes: Vec<u32>,
    /// Current tenant lifecycle state.
    pub state: TenantState,
    /// Versioned settings payload.
    pub settings: TenantSettings,
}

/// One stretch of a tenant's history in a single lane (`meta` `2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineEntry {
    /// Timeline identifier.
    pub timeline: u64,
    /// First LSN in this timeline.
    pub first: Lsn,
    /// Last LSN in this timeline, or `None` when open (final entry only).
    pub last: Option<Lsn>,
    /// Lane number carrying this stretch.
    pub lane: u32,
}

/// One monthly `questions` key entry in `meta` `3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonthlyKey {
    /// Months since January 1970 (strictly ascending).
    pub month: u64,
    /// 16-byte key identifier.
    pub key_id: [u8; 16],
}

/// A tenant's own key IDs stored in `meta` `3`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TenantKeys {
    /// 16-byte sealing key identifier.
    pub sealing_key_id: [u8; 16],
    /// 16-byte fingerprint key identifier.
    pub fingerprint_key_id: [u8; 16],
    /// 16-byte access-log key identifier.
    pub access_log_key_id: [u8; 16],
    /// Monthly question key identifiers in strictly ascending month order.
    pub question_keys: Vec<MonthlyKey>,
}

/// Phase of an unfinished erasure in `meta` `4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErasurePhase {
    /// Step 2 scrubbing before record 21 finishes the pass.
    Scrubbing = 1,
    /// Quiet after record 21; no new sealed lines may use this key.
    Quiet = 2,
}

/// One unfinished erasure entry in `meta` `4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ErasureEntry {
    /// Key ID (strictly ascending across entries).
    pub key_id: [u8; 16],
    /// Erasure phase (`Scrubbing` or `Quiet`).
    pub phase: ErasurePhase,
}

fn is_reserved_tenant_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("home") || name.eq_ignore_ascii_case("installation")
}

fn is_invisible_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}'
    )
}

fn is_valid_tenant_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_TENANT_NAME_BYTES
        && name.trim() == name
        && is_nfc_17(name)
        && !name
            .chars()
            .any(|c| c.is_control() || is_invisible_format_char(c))
}

fn validate_tenant(info: &TenantInfo) -> Result<(), HomeError> {
    ensure_home(
        (FIRST_DYNAMIC_TENANT..u64::MAX).contains(&info.id),
        bad_tenant("tenant ID out of range"),
    )?;
    ensure_home(
        is_valid_tenant_name(&info.name),
        bad_tenant("invalid tenant name"),
    )?;
    ensure_home(
        !is_reserved_tenant_name(&info.name),
        HomeError::ReservedTenantName,
    )?;
    ensure_home(
        info.lasting_id != [0; 16],
        bad_tenant("lasting ID cannot be zero"),
    )?;
    ensure_home(info.lane >= 1, bad_tenant("lane must be at least 1"))?;
    let mut prev_lane = 0_u32;
    for &lane in &info.needing_lanes {
        ensure_home(
            lane > prev_lane && lane != info.lane,
            bad_tenant("invalid needing lanes"),
        )?;
        prev_lane = lane;
    }
    ensure_home(
        info.settings.version == 0 && info.settings.payload.is_empty(),
        bad_tenant("invalid tenant settings"),
    )?;
    Ok(())
}

fn tenant_state_from_byte(byte: u8) -> Result<TenantState, HomeError> {
    match byte {
        1 => Ok(TenantState::Arriving),
        2 => Ok(TenantState::Open),
        3 => Ok(TenantState::Moving),
        4 => Ok(TenantState::WaitingRestoreDecision),
        5 => Ok(TenantState::Closed),
        6 => Ok(TenantState::BeingDeleted),
        7 => Ok(TenantState::Deleted),
        _ => Err(HomeError::InvalidTenantState(byte)),
    }
}

/// Checks that a caller supplied a tenant ID (returns `HomeError::MissingTenant` on `None`).
pub fn require_tenant(tenant: Option<u64>) -> Result<u64, HomeError> {
    tenant.ok_or(HomeError::MissingTenant)
}

/// Encodes a validated `TenantInfo` deterministically.
pub fn encode_tenant(info: &TenantInfo) -> Result<Vec<u8>, HomeError> {
    validate_tenant(info)?;
    let mut out = Vec::new();
    put_var_u64(info.id, &mut out);
    put_bytes(info.name.as_bytes(), &mut out);
    out.extend_from_slice(&info.lasting_id);
    out.extend_from_slice(&info.lane.to_le_bytes());
    put_var_u64(info.needing_lanes.len() as u64, &mut out);
    for &lane in &info.needing_lanes {
        out.extend_from_slice(&lane.to_le_bytes());
    }
    out.push(info.state as u8);
    put_var_u64(info.settings.version, &mut out);
    put_bytes(&info.settings.payload, &mut out);
    Ok(out)
}

/// Decodes and validates a `TenantInfo` from canonical wire bytes.
pub fn decode_tenant(bytes: &[u8]) -> Result<TenantInfo, HomeError> {
    let mut rest = bytes;
    let id = take_var_u64(&mut rest)?;
    let name = take_utf8(&mut rest, bad_tenant)?;
    let lasting_id = take_fixed::<16>(&mut rest)?;
    let lane = take_u32_le(&mut rest)?;
    let needing_lanes = take_fixed_vec(&mut rest, u32::from_le_bytes)?;
    let state = tenant_state_from_byte(take_byte(&mut rest)?)?;
    let version = take_var_u64(&mut rest)?;
    let payload = take_bytes(&mut rest)?.to_vec();
    ensure_home(rest.is_empty(), HomeError::TrailingBytes)?;
    let info = TenantInfo {
        id,
        name,
        lasting_id,
        lane,
        needing_lanes,
        state,
        settings: TenantSettings { version, payload },
    };
    validate_tenant(&info)?;
    Ok(info)
}

/// Encodes `meta` `1`: the tenant's last LSN as a canonical varint.
pub fn encode_meta_last_lsn(last: Lsn, tx_lsn: Lsn) -> Result<Vec<u8>, HomeError> {
    check_lsn(tx_lsn)?;
    ensure_home(
        (1..=tx_lsn.0).contains(&last.0),
        HomeError::InvalidMetaLsn(last.0),
    )?;
    let mut out = Vec::new();
    put_var_u64(last.0, &mut out);
    Ok(out)
}

/// Decodes `meta` `1`, refusing invalid `tx_lsn`, `0`, values above `tx_lsn`, and trailing bytes.
pub fn decode_meta_last_lsn(bytes: &[u8], tx_lsn: Lsn) -> Result<Lsn, HomeError> {
    check_lsn(tx_lsn)?;
    let mut rest = bytes;
    let last = take_var_u64(&mut rest)?;
    ensure_home(rest.is_empty(), HomeError::TrailingBytes)?;
    ensure_home(
        (1..=tx_lsn.0).contains(&last),
        HomeError::InvalidMetaLsn(last),
    )?;
    Ok(Lsn(last))
}

fn validate_timelines(entries: &[TimelineEntry], tx_lsn: Lsn) -> Result<(), HomeError> {
    ensure_home(!entries.is_empty(), bad_timeline("empty timeline list"))?;
    let mut prev_end = 0_u64;
    let last_idx = entries.len().wrapping_sub(1);
    for (idx, entry) in entries.iter().enumerate() {
        ensure_home(
            entry.first.0 > prev_end && entry.first.0 <= tx_lsn.0,
            bad_timeline("timeline start out of order or range"),
        )?;
        if idx == last_idx {
            ensure_home(
                entry.last.is_none(),
                bad_timeline("final timeline must be open"),
            )?;
        } else {
            let Some(end) = entry.last else {
                return Err(bad_timeline("non-final timeline must be closed"));
            };
            ensure_home(
                (entry.first.0..=tx_lsn.0).contains(&end.0),
                bad_timeline("timeline end out of range"),
            )?;
            prev_end = end.0;
        }
    }
    Ok(())
}

/// Encodes `meta` `2` timelines.
pub fn encode_meta_timelines(entries: &[TimelineEntry], tx_lsn: Lsn) -> Result<Vec<u8>, HomeError> {
    check_lsn(tx_lsn)?;
    validate_timelines(entries, tx_lsn)?;
    let mut out = Vec::new();
    put_var_u64(entries.len() as u64, &mut out);
    for entry in entries {
        out.extend_from_slice(&entry.timeline.to_le_bytes());
        put_var_u64(entry.first.0, &mut out);
        put_var_u64(entry.last.map_or(0, |l| l.0), &mut out);
        out.extend_from_slice(&entry.lane.to_le_bytes());
    }
    Ok(out)
}

pub(crate) fn take_meta_timelines(
    bytes: &[u8],
    tx_lsn: Lsn,
) -> Result<(Vec<TimelineEntry>, usize), HomeError> {
    check_lsn(tx_lsn)?;
    let mut rest = bytes;
    let count = take_count(&mut rest, MIN_TIMELINE_BYTES)?;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let timeline = take_u64_le(&mut rest)?;
        let first = Lsn(take_var_u64(&mut rest)?);
        let last_raw = take_var_u64(&mut rest)?;
        let lane = take_u32_le(&mut rest)?;
        entries.push(TimelineEntry {
            timeline,
            first,
            last: (last_raw != 0).then_some(Lsn(last_raw)),
            lane,
        });
    }
    validate_timelines(&entries, tx_lsn)?;
    Ok((entries, bytes.len().wrapping_sub(rest.len())))
}

/// Decodes `meta` `2` timelines.
pub fn decode_meta_timelines(bytes: &[u8], tx_lsn: Lsn) -> Result<Vec<TimelineEntry>, HomeError> {
    let (entries, consumed) = take_meta_timelines(bytes, tx_lsn)?;
    ensure_home(consumed == bytes.len(), HomeError::TrailingBytes)?;
    Ok(entries)
}

fn validate_monthly_keys(entries: &[MonthlyKey]) -> Result<(), HomeError> {
    check_ascending(entries.iter().map(|e| e.month), || {
        bad_meta_keys("months must be strictly ascending")
    })
}

/// Encodes `meta` `3` tenant key IDs.
pub fn encode_meta_tenant_keys(keys: &TenantKeys) -> Result<Vec<u8>, HomeError> {
    validate_monthly_keys(&keys.question_keys)?;
    let mut out = Vec::new();
    out.extend_from_slice(&keys.sealing_key_id);
    out.extend_from_slice(&keys.fingerprint_key_id);
    out.extend_from_slice(&keys.access_log_key_id);
    put_var_u64(keys.question_keys.len() as u64, &mut out);
    for entry in &keys.question_keys {
        put_var_u64(entry.month, &mut out);
        out.extend_from_slice(&entry.key_id);
    }
    Ok(out)
}

/// Decodes `meta` `3` tenant key IDs.
pub fn decode_meta_tenant_keys(bytes: &[u8]) -> Result<TenantKeys, HomeError> {
    let mut rest = bytes;
    let sealing_key_id = take_fixed::<16>(&mut rest)?;
    let fingerprint_key_id = take_fixed::<16>(&mut rest)?;
    let access_log_key_id = take_fixed::<16>(&mut rest)?;
    let count = take_count(&mut rest, MIN_MONTHLY_KEY_BYTES)?;
    let mut question_keys = Vec::with_capacity(count);
    for _ in 0..count {
        question_keys.push(MonthlyKey {
            month: take_var_u64(&mut rest)?,
            key_id: take_fixed::<16>(&mut rest)?,
        });
    }
    ensure_home(rest.is_empty(), HomeError::TrailingBytes)?;
    validate_monthly_keys(&question_keys)?;
    Ok(TenantKeys {
        sealing_key_id,
        fingerprint_key_id,
        access_log_key_id,
        question_keys,
    })
}

fn validate_erasing(entries: &[ErasureEntry]) -> Result<(), HomeError> {
    check_ascending(entries.iter().map(|e| e.key_id), || {
        bad_meta_erasure("key IDs must be strictly ascending")
    })
}

/// Encodes `meta` `4` unfinished erasure entries.
pub fn encode_meta_erasing(entries: &[ErasureEntry]) -> Result<Vec<u8>, HomeError> {
    validate_erasing(entries)?;
    let mut out = Vec::new();
    put_var_u64(entries.len() as u64, &mut out);
    for entry in entries {
        out.extend_from_slice(&entry.key_id);
        out.push(entry.phase as u8);
    }
    Ok(out)
}

/// Decodes `meta` `4` unfinished erasure entries.
pub fn decode_meta_erasing(bytes: &[u8]) -> Result<Vec<ErasureEntry>, HomeError> {
    let mut rest = bytes;
    let count = take_count(&mut rest, MIN_ERASURE_BYTES)?;
    let (chunks, _) = rest.as_chunks::<MIN_ERASURE_BYTES>();
    let mut entries = Vec::with_capacity(count);
    for &chunk in chunks.iter().take(count) {
        let [key_id @ .., phase_byte] = chunk;
        let phase = match phase_byte {
            1 => ErasurePhase::Scrubbing,
            2 => ErasurePhase::Quiet,
            _ => return Err(bad_meta_erasure("invalid erasure phase")),
        };
        entries.push(ErasureEntry { key_id, phase });
    }
    rest = rest
        .get(count.wrapping_mul(MIN_ERASURE_BYTES)..)
        .unwrap_or_default();
    ensure_home(rest.is_empty(), HomeError::TrailingBytes)?;
    validate_erasing(&entries)?;
    Ok(entries)
}

fn u64_row_key(table: u32, id: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(30);
    out.extend_from_slice(&TENANT_HOME.to_be_bytes());
    out.extend_from_slice(&table.to_be_bytes());
    out.push(0x01);
    out.extend_from_slice(&DECIMAL_NON_NEG_PREFIX);
    out.extend_from_slice(&id.to_be_bytes());
    out.push(0x00);
    out
}

fn number_range_key(kind: NumberKind) -> Vec<u8> {
    let mut out = Vec::with_capacity(22);
    out.extend_from_slice(&TENANT_HOME.to_be_bytes());
    out.extend_from_slice(&TABLE_NUMBER_RANGE.to_be_bytes());
    out.push(0x01);
    out.extend_from_slice(&(i64::from(kind as u8).cast_unsigned() ^ (1_u64 << 63)).to_be_bytes());
    out.push(0x00);
    out
}

fn table_bounds(table: u32) -> (Vec<u8>, Vec<u8>) {
    let mut from = Vec::with_capacity(12);
    from.extend_from_slice(&TENANT_HOME.to_be_bytes());
    from.extend_from_slice(&table.to_be_bytes());
    let mut to = Vec::with_capacity(12);
    to.extend_from_slice(&TENANT_HOME.to_be_bytes());
    to.extend_from_slice(&table.wrapping_add(1).to_be_bytes());
    (from, to)
}

fn decode_u64_key(
    table: u32,
    key: &[u8],
    min_id: u64,
    max_id: u64,
    on_err: fn(&'static str) -> HomeError,
) -> Result<u64, HomeError> {
    let Ok(raw) = <[u8; 30]>::try_from(key) else {
        return Err(on_err("invalid row key length"));
    };
    let (prefix, tail) = raw.split_at(21);
    let id = tail
        .first_chunk::<8>()
        .map_or(0, |&b| u64::from_be_bytes(b));
    let ok = prefix.get(..8) == Some(TENANT_HOME.to_be_bytes().as_slice())
        && prefix.get(8..12) == Some(table.to_be_bytes().as_slice())
        && prefix.get(12) == Some(&0x01)
        && prefix.get(13..21) == Some(DECIMAL_NON_NEG_PREFIX.as_slice())
        && tail.last() == Some(&0)
        && (min_id..=max_id).contains(&id);
    ensure_home(ok, on_err("invalid row key"))?;
    Ok(id)
}

fn decode_single_col_part(
    contents: &[u8],
    propagate_reserved: bool,
    on_err: &dyn Fn(&'static str) -> HomeError,
) -> Result<(u64, Vec<u8>), HomeError> {
    let part = decode_row_part(0, contents).map_err(|_| on_err("corrupt row part"))?;
    let version = part.version.unwrap_or(0);
    let [col] = part.columns.as_slice() else {
        return Err(on_err("expected single column"));
    };
    if col.id != 1 {
        return Err(on_err("expected column 1"));
    }
    match col.flag {
        ColumnFlag::Plain => Ok((version, col.bytes.clone())),
        ColumnFlag::Reserved(flag) if propagate_reserved => {
            Err(HomeError::Row(RowError::ReservedFlag {
                column: col.id,
                flag,
            }))
        }
        _ => Err(on_err("expected plain column 1")),
    }
}

fn encode_single_col_part(version: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len().saturating_add(16));
    put_var_u64(version, &mut out);
    out.extend_from_slice(&[1, 0x10]);
    put_bytes(payload, &mut out);
    out
}

fn row_put(key: Vec<u8>, expect: Expect, lsn: Lsn, contents: Vec<u8>) -> Change {
    Change::Put {
        table: Table::Row,
        key,
        expect,
        value: Value {
            kind: Kind::Ordinary,
            lsn,
            older: None,
            contents,
        },
    }
}

fn decode_tenant_value(expected_id: u64, value: &Value) -> Result<(u64, TenantInfo), HomeError> {
    ensure_home(
        value.kind == Kind::Ordinary,
        bad_tenant("unexpected row kind"),
    )?;
    let (version, payload) = decode_single_col_part(&value.contents, true, &bad_tenant)?;
    let info = decode_tenant(&payload)?;
    ensure_home(
        info.id == expected_id,
        bad_tenant("tenant ID does not match key"),
    )?;
    Ok((version, info))
}

fn decode_schema_value(expected_version: u64, value: &Value) -> Result<Schema, HomeError> {
    ensure_home(
        value.kind == Kind::Ordinary,
        bad_schema("unexpected row kind"),
    )?;
    let (_version, payload) = decode_single_col_part(&value.contents, true, &bad_schema)?;
    let schema = decode_schema_bytes(&payload)?;
    ensure_home(
        schema.version == expected_version,
        bad_schema("schema version does not match key"),
    )?;
    Ok(schema)
}

fn scan_tenants(view: &dyn View) -> Result<Vec<TenantInfo>, HomeError> {
    let (from, to) = table_bounds(TABLE_TENANT);
    let mut out = Vec::new();
    let mut err = None;
    view.scan(
        Table::Row,
        &from,
        Some(&to),
        false,
        &mut |key, value| match decode_u64_key(
            TABLE_TENANT,
            key,
            FIRST_DYNAMIC_TENANT,
            u64::MAX.wrapping_sub(1),
            bad_tenant,
        )
        .and_then(|id| decode_tenant_value(id, value))
        {
            Ok((_version, info)) => {
                out.push(info);
                ControlFlow::Continue(())
            }
            Err(e) => {
                err = Some(e);
                ControlFlow::Break(())
            }
        },
    )?;
    if let Some(e) = err {
        return Err(e);
    }
    Ok(out)
}

fn latest_schema(view: &dyn View) -> Result<Option<Schema>, HomeError> {
    let (from, to) = table_bounds(TABLE_SCHEMA_VERSION);
    let mut found = None;
    view.scan(Table::Row, &from, Some(&to), true, &mut |key, value| {
        found = Some(
            decode_u64_key(TABLE_SCHEMA_VERSION, key, 1, u64::MAX, bad_schema)
                .and_then(|version| decode_schema_value(version, value)),
        );
        ControlFlow::Break(())
    })?;
    found.transpose()
}

/// Builds the `Store` changes to insert or update a tenant record.
pub fn put_tenant_changes(
    view: &dyn View,
    info: &TenantInfo,
    expect: Expect,
    lsn: Lsn,
) -> Result<Vec<Change>, HomeError> {
    check_lsn(lsn)?;
    let expected_lsn = match expect {
        Expect::Any => return Err(HomeError::UnexpectedExpectAny),
        Expect::Absent => None,
        Expect::At(at) => Some(at),
    };
    let payload = encode_tenant(info)?;
    let key = u64_row_key(TABLE_TENANT, info.id);
    let new_version = match (expected_lsn, view.get(Table::Row, &key)?) {
        (None, None) => 1,
        (None, Some(v)) => {
            ensure_home(v.kind == Kind::Ordinary, bad_tenant("unexpected row kind"))?;
            return Err(HomeError::Store(StoreError::Replaced {
                table: Table::Row,
                key,
                there: Some(v.lsn),
            }));
        }
        (Some(_), None) => {
            return Err(HomeError::Store(StoreError::Replaced {
                table: Table::Row,
                key,
                there: None,
            }));
        }
        (Some(want_lsn), Some(v)) => {
            ensure_home(v.kind == Kind::Ordinary, bad_tenant("unexpected row kind"))?;
            if v.lsn != want_lsn {
                return Err(HomeError::Store(StoreError::Replaced {
                    table: Table::Row,
                    key,
                    there: Some(v.lsn),
                }));
            }
            let (old_version, old_info) = decode_tenant_value(info.id, &v)?;
            ensure_home(
                old_info.lasting_id == info.lasting_id,
                bad_tenant("tenant lasting ID cannot change"),
            )?;
            old_version
                .checked_add(1)
                .ok_or_else(|| bad_tenant("tenant row version overflow"))?
        }
    };
    for row in scan_tenants(view)? {
        ensure_home(
            row.id == info.id || row.name != info.name,
            HomeError::DuplicateTenantName,
        )?;
    }
    let contents = encode_single_col_part(new_version, &payload);
    Ok(vec![row_put(key, expect, lsn, contents)])
}

/// Builds the `Store` changes to allocate and persist the next monotonic number for `kind`.
pub fn allocate_number_changes(
    view: &dyn View,
    kind: NumberKind,
    lsn: Lsn,
) -> Result<(u64, Vec<Change>), HomeError> {
    check_lsn(lsn)?;
    let key = number_range_key(kind);
    let first = first_number(kind);
    let max = max_number(kind);
    let exhausted = max.wrapping_add(1);
    let (expect, next_free, new_version) = match view.get(Table::Row, &key)? {
        None => (Expect::Absent, first, 1),
        Some(v) => {
            ensure_home(
                v.kind == Kind::Ordinary,
                HomeError::InvalidNumberRange(kind),
            )?;
            let (old_version, payload) = decode_single_col_part(&v.contents, false, &|_| {
                HomeError::InvalidNumberRange(kind)
            })?;
            let mut rest = payload.as_slice();
            let stored =
                take_var_u64(&mut rest).map_err(|_| HomeError::InvalidNumberRange(kind))?;
            ensure_home(
                rest.is_empty() && (first..=exhausted).contains(&stored),
                HomeError::InvalidNumberRange(kind),
            )?;
            let next_version = old_version
                .checked_add(1)
                .ok_or(HomeError::InvalidNumberRange(kind))?;
            (Expect::At(v.lsn), stored, next_version)
        }
    };
    ensure_home(next_free <= max, HomeError::RangeExhausted(kind))?;
    let mut payload = Vec::new();
    put_var_u64(next_free.wrapping_add(1), &mut payload);
    let contents = encode_single_col_part(new_version, &payload);
    Ok((next_free, vec![row_put(key, expect, lsn, contents)]))
}

/// Builds the `Store` changes to store a validated, strictly newer schema version.
pub fn put_schema_changes(
    view: &dyn View,
    schema: &Schema,
    lsn: Lsn,
) -> Result<Vec<Change>, HomeError> {
    check_lsn(lsn)?;
    let payload = encode_schema(schema)?;
    if let Some(latest) = latest_schema(view)?
        && latest.version >= schema.version
    {
        return Err(HomeError::SchemaVersionNotNew {
            current: latest.version,
            given: schema.version,
        });
    }
    let key = u64_row_key(TABLE_SCHEMA_VERSION, schema.version);
    let contents = encode_single_col_part(1, &payload);
    Ok(vec![row_put(key, Expect::Absent, lsn, contents)])
}

/// Typed reader and writer for the `home` tables inside a `Store`.
pub struct Home {
    store: Arc<dyn Store>,
}

impl Home {
    /// Wraps a `Store` holding tenant `1` (`home`), or any lane's `Store` when calling `meta_*`.
    #[must_use]
    pub fn new(store: Arc<dyn Store>) -> Self {
        Self { store }
    }

    fn write_home<T>(
        &self,
        build: impl FnOnce(&dyn View, Lsn) -> Result<(T, Vec<Change>), HomeError>,
    ) -> Result<T, HomeError> {
        let lsn = self.store.next();
        let view = self.store.view()?;
        let (out, changes) = build(&*view, lsn)?;
        let tx = Transaction {
            lsn,
            tenants: vec![TENANT_HOME],
            records: vec![0x01],
            changes,
        };
        self.store.write(&[tx], Save::Disk)?;
        Ok(out)
    }

    fn read_meta<T>(
        &self,
        tenant: u64,
        which: MetaKey,
        bad_kind: impl FnOnce() -> HomeError,
        decode: impl FnOnce(&Value) -> Result<T, HomeError>,
    ) -> Result<Option<T>, HomeError> {
        let view = self.store.view()?;
        let key = meta_key(tenant, which)?;
        let Some(value) = view.get(Table::Meta, &key)? else {
            return Ok(None);
        };
        ensure_home(value.kind == Kind::Ordinary, bad_kind())?;
        decode(&value).map(Some)
    }

    /// Looks up a tenant by exact NFC name. Never creates a tenant.
    pub fn resolve_tenant_by_name(&self, name: &str) -> Result<TenantInfo, HomeError> {
        if !is_valid_tenant_name(name) || is_reserved_tenant_name(name) {
            return Err(HomeError::TenantNotFound);
        }
        self.list_tenants()?
            .into_iter()
            .find(|t| t.name == name)
            .ok_or(HomeError::TenantNotFound)
    }

    /// Returns a tenant by ID, or `HomeError::TenantNotFound` if missing.
    pub fn get_tenant(&self, id: u64) -> Result<TenantInfo, HomeError> {
        if id < FIRST_DYNAMIC_TENANT || id == u64::MAX {
            return Err(HomeError::TenantNotFound);
        }
        let view = self.store.view()?;
        let key = u64_row_key(TABLE_TENANT, id);
        let Some(value) = view.get(Table::Row, &key)? else {
            return Err(HomeError::TenantNotFound);
        };
        let (_version, info) = decode_tenant_value(id, &value)?;
        Ok(info)
    }

    /// Returns every tenant record in ascending ID order.
    pub fn list_tenants(&self) -> Result<Vec<TenantInfo>, HomeError> {
        let view = self.store.view()?;
        scan_tenants(&*view)
    }

    /// Inserts or updates a tenant record using `Expect::Absent` or `Expect::At`.
    pub fn put_tenant(&self, info: &TenantInfo, expect: Expect) -> Result<Lsn, HomeError> {
        self.write_home(|view, lsn| put_tenant_changes(view, info, expect, lsn).map(|c| (lsn, c)))
    }

    /// Allocates and persists the next monotonic number for `kind`.
    pub fn allocate_number(&self, kind: NumberKind) -> Result<u64, HomeError> {
        self.write_home(|view, lsn| allocate_number_changes(view, kind, lsn))
    }

    /// Reads the latest stored schema version, if any.
    pub fn current_schema(&self) -> Result<Option<Schema>, HomeError> {
        let view = self.store.view()?;
        latest_schema(&*view)
    }

    /// Reads a specific schema version (`version >= 1`).
    pub fn schema_version(&self, version: u64) -> Result<Option<Schema>, HomeError> {
        if version == 0 {
            return Ok(None);
        }
        let view = self.store.view()?;
        let key = u64_row_key(TABLE_SCHEMA_VERSION, version);
        let Some(value) = view.get(Table::Row, &key)? else {
            return Ok(None);
        };
        decode_schema_value(version, &value).map(Some)
    }

    /// Validates and stores a new schema version (strictly ascending).
    pub fn put_schema(&self, schema: &Schema) -> Result<Lsn, HomeError> {
        self.write_home(|view, lsn| put_schema_changes(view, schema, lsn).map(|c| (lsn, c)))
    }

    /// Reads `meta` `1` for `tenant` from the attached `Store`.
    pub fn meta_last_lsn(&self, tenant: u64) -> Result<Option<Lsn>, HomeError> {
        self.read_meta(
            tenant,
            MetaKey::LastLsn,
            || HomeError::InvalidMetaLsn(0),
            |v| decode_meta_last_lsn(&v.contents, v.lsn),
        )
    }

    /// Reads `meta` `2` for `tenant` from the attached `Store`.
    pub fn meta_timelines(&self, tenant: u64) -> Result<Option<Vec<TimelineEntry>>, HomeError> {
        self.read_meta(
            tenant,
            MetaKey::Timelines,
            || bad_timeline("unexpected meta row kind"),
            |v| decode_meta_timelines(&v.contents, v.lsn),
        )
    }

    /// Reads `meta` `3` for `tenant` from the attached `Store`.
    pub fn meta_tenant_keys(&self, tenant: u64) -> Result<Option<TenantKeys>, HomeError> {
        self.read_meta(
            tenant,
            MetaKey::TenantKeys,
            || bad_meta_keys("unexpected meta row kind"),
            |v| decode_meta_tenant_keys(&v.contents),
        )
    }

    /// Reads `meta` `4` for `tenant` from the attached `Store`.
    pub fn meta_erasing(&self, tenant: u64) -> Result<Option<Vec<ErasureEntry>>, HomeError> {
        self.read_meta(
            tenant,
            MetaKey::UnfinishedErasures,
            || bad_meta_erasure("unexpected meta row kind"),
            |v| decode_meta_erasing(&v.contents),
        )
    }
}

/// Errors returned by `home` operations. `Display` and `Debug` never include data values.
#[derive(Clone, PartialEq, Eq)]
pub enum HomeError {
    /// No tenant ID was supplied.
    MissingTenant,
    /// No tenant matched the lookup key.
    TenantNotFound,
    /// Tenant name is reserved (`"home"` or `"installation"`).
    ReservedTenantName,
    /// Another tenant already uses this name.
    DuplicateTenantName,
    /// Unknown `TenantState` byte.
    InvalidTenantState(u8),
    /// Invalid tenant record or key.
    InvalidTenant(String),
    /// Invalid schema definition, row, or key.
    InvalidSchema(String),
    /// Given schema version is not strictly newer than the stored version.
    SchemaVersionNotNew {
        /// Latest stored schema version.
        current: u64,
        /// Rejected candidate schema version.
        given: u64,
    },
    /// Required column is missing from a row part and has no default.
    MissingRequiredColumn {
        /// Table number.
        table: u32,
        /// Missing column number.
        column: u16,
    },
    /// Stored monotonic number range row is invalid.
    InvalidNumberRange(NumberKind),
    /// Invalid `meta` `2` timeline list.
    InvalidTimeline(String),
    /// Invalid `meta` `1` last LSN value.
    InvalidMetaLsn(u64),
    /// Invalid `meta` `3` tenant key IDs payload.
    InvalidMetaKeys(String),
    /// Invalid `meta` `4` unfinished erasures payload.
    InvalidMetaErasure(String),
    /// `Expect::Any` was passed where `Expect::Absent` or `Expect::At` is required.
    UnexpectedExpectAny,
    /// Monotonic number range has reached its exhausted sentinel.
    RangeExhausted(NumberKind),
    /// Unexpected bytes remained after the decoded value.
    TrailingBytes,
    /// Input ended before the expected bytes were present.
    Truncated,
    /// Underlying key error.
    Key(KeyError),
    /// Underlying row error.
    Row(RowError),
    /// Underlying store error.
    Store(StoreError),
}

impl Display for HomeError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingTenant => to.write_str("missing tenant"),
            Self::TenantNotFound => to.write_str("tenant not found"),
            Self::ReservedTenantName => to.write_str("reserved tenant name"),
            Self::DuplicateTenantName => to.write_str("duplicate tenant name"),
            Self::InvalidTenantState(b) => write!(to, "invalid tenant state {b}"),
            Self::InvalidTenant(why) => write!(to, "invalid tenant: {why}"),
            Self::InvalidSchema(why) => write!(to, "invalid schema: {why}"),
            Self::SchemaVersionNotNew { current, given } => {
                write!(to, "schema version {given} is not above {current}")
            }
            Self::MissingRequiredColumn { table, column } => {
                write!(to, "missing required column {column} in table {table}")
            }
            Self::InvalidNumberRange(kind) => write!(to, "invalid number range {kind:?}"),
            Self::InvalidTimeline(why) => write!(to, "invalid timeline: {why}"),
            Self::InvalidMetaLsn(v) => write!(to, "invalid meta last LSN {v}"),
            Self::InvalidMetaKeys(why) => write!(to, "invalid meta keys: {why}"),
            Self::InvalidMetaErasure(why) => write!(to, "invalid meta erasure: {why}"),
            Self::UnexpectedExpectAny => to.write_str("unexpected Expect::Any"),
            Self::RangeExhausted(kind) => write!(to, "number range exhausted {kind:?}"),
            Self::TrailingBytes => to.write_str("trailing bytes"),
            Self::Truncated => to.write_str("truncated input"),
            Self::Key(err) => Display::fmt(err, to),
            Self::Row(err) => Display::fmt(err, to),
            Self::Store(err) => Display::fmt(err, to),
        }
    }
}

impl Debug for HomeError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, to)
    }
}

impl std::error::Error for HomeError {}

impl From<KeyError> for HomeError {
    fn from(err: KeyError) -> Self {
        Self::Key(err)
    }
}

impl From<RowError> for HomeError {
    fn from(err: RowError) -> Self {
        Self::Row(err)
    }
}

impl From<StoreError> for HomeError {
    fn from(err: StoreError) -> Self {
        Self::Store(err)
    }
}
