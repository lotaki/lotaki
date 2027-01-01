//! Schema, tenants, monotonic numbers, and `meta` codecs for `home` (tenant `1`).

pub use crate::home_schema::{
    ColumnDef, IndexDef, LinkDef, Schema, TableDef, decode_schema, encode_schema,
    fill_missing_defaults, validate_schema,
};
use crate::row::RowError;
use lotaki_store::key::KeyError;
use lotaki_store::{Change, Expect, Lsn, Store, StoreError, View};
use std::fmt::{self, Debug, Display, Formatter};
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
    let _ = kind;
    0
}

/// Returns the highest allocatable value (inclusive) for `kind`.
#[must_use]
pub const fn max_number(kind: NumberKind) -> u64 {
    let _ = kind;
    0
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

/// Checks that a caller supplied a tenant ID (returns `HomeError::MissingTenant` on `None`).
pub fn require_tenant(_tenant: Option<u64>) -> Result<u64, HomeError> {
    Err(HomeError::Truncated)
}

/// Encodes a validated `TenantInfo` deterministically.
pub fn encode_tenant(_info: &TenantInfo) -> Result<Vec<u8>, HomeError> {
    Err(HomeError::Truncated)
}

/// Decodes and validates a `TenantInfo` from canonical wire bytes.
pub fn decode_tenant(_bytes: &[u8]) -> Result<TenantInfo, HomeError> {
    Err(HomeError::Truncated)
}

/// Encodes `meta` `1`: the tenant's last LSN as a canonical varint.
pub fn encode_meta_last_lsn(_last: Lsn, _tx_lsn: Lsn) -> Result<Vec<u8>, HomeError> {
    Err(HomeError::Truncated)
}

/// Decodes `meta` `1`, refusing invalid `tx_lsn`, `0`, values above `tx_lsn`, and trailing bytes.
pub fn decode_meta_last_lsn(_bytes: &[u8], _tx_lsn: Lsn) -> Result<Lsn, HomeError> {
    Err(HomeError::Truncated)
}

/// Encodes `meta` `2` timelines.
pub fn encode_meta_timelines(
    _entries: &[TimelineEntry],
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, HomeError> {
    Err(HomeError::Truncated)
}

/// Decodes `meta` `2` timelines.
pub fn decode_meta_timelines(_bytes: &[u8], _tx_lsn: Lsn) -> Result<Vec<TimelineEntry>, HomeError> {
    Err(HomeError::Truncated)
}

/// Encodes `meta` `3` tenant key IDs.
pub fn encode_meta_tenant_keys(_keys: &TenantKeys) -> Result<Vec<u8>, HomeError> {
    Err(HomeError::Truncated)
}

/// Decodes `meta` `3` tenant key IDs.
pub fn decode_meta_tenant_keys(_bytes: &[u8]) -> Result<TenantKeys, HomeError> {
    Err(HomeError::Truncated)
}

/// Encodes `meta` `4` unfinished erasure entries.
pub fn encode_meta_erasing(_entries: &[ErasureEntry]) -> Result<Vec<u8>, HomeError> {
    Err(HomeError::Truncated)
}

/// Decodes `meta` `4` unfinished erasure entries.
pub fn decode_meta_erasing(_bytes: &[u8]) -> Result<Vec<ErasureEntry>, HomeError> {
    Err(HomeError::Truncated)
}

/// Builds the `Store` changes to insert or update a tenant record.
pub fn put_tenant_changes(
    _view: &dyn View,
    _info: &TenantInfo,
    _expect: Expect,
    _lsn: Lsn,
) -> Result<Vec<Change>, HomeError> {
    Err(HomeError::Truncated)
}

/// Builds the `Store` changes to allocate and persist the next monotonic number for `kind`.
pub fn allocate_number_changes(
    _view: &dyn View,
    _kind: NumberKind,
    _lsn: Lsn,
) -> Result<(u64, Vec<Change>), HomeError> {
    Err(HomeError::Truncated)
}

/// Builds the `Store` changes to store a validated, strictly newer schema version.
pub fn put_schema_changes(
    _view: &dyn View,
    _schema: &Schema,
    _lsn: Lsn,
) -> Result<Vec<Change>, HomeError> {
    Err(HomeError::Truncated)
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

    /// Looks up a tenant by exact NFC name. Never creates a tenant.
    pub fn resolve_tenant_by_name(&self, _name: &str) -> Result<TenantInfo, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Returns a tenant by ID, or `HomeError::TenantNotFound` if missing.
    pub fn get_tenant(&self, _id: u64) -> Result<TenantInfo, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Returns every tenant record in ascending ID order.
    pub fn list_tenants(&self) -> Result<Vec<TenantInfo>, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Inserts or updates a tenant record using `Expect::Absent` or `Expect::At`.
    pub fn put_tenant(&self, _info: &TenantInfo, _expect: Expect) -> Result<Lsn, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Allocates and persists the next monotonic number for `kind`.
    pub fn allocate_number(&self, _kind: NumberKind) -> Result<u64, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Reads the latest stored schema version, if any.
    pub fn current_schema(&self) -> Result<Option<Schema>, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Reads a specific schema version (`version >= 1`).
    pub fn schema_version(&self, _version: u64) -> Result<Option<Schema>, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Validates and stores a new schema version (strictly ascending).
    pub fn put_schema(&self, _schema: &Schema) -> Result<Lsn, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Reads `meta` `1` for `tenant` from the attached `Store`.
    pub fn meta_last_lsn(&self, _tenant: u64) -> Result<Option<Lsn>, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Reads `meta` `2` for `tenant` from the attached `Store`.
    pub fn meta_timelines(&self, _tenant: u64) -> Result<Option<Vec<TimelineEntry>>, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Reads `meta` `3` for `tenant` from the attached `Store`.
    pub fn meta_tenant_keys(&self, _tenant: u64) -> Result<Option<TenantKeys>, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
    }

    /// Reads `meta` `4` for `tenant` from the attached `Store`.
    pub fn meta_erasing(&self, _tenant: u64) -> Result<Option<Vec<ErasureEntry>>, HomeError> {
        let _ = &self.store;
        Err(HomeError::Truncated)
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
