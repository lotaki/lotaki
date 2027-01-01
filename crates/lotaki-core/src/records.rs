//! Canonical version-0 log record encoders and `FormatReader`.

use crate::home::TimelineEntry;
use lotaki_store::{Lsn, Reader, StoreError, Tables};
use std::sync::Arc;

/// Maximum recursion depth when validating nested `Table::Brought` transactions.
pub const MAX_BROUGHT_DEPTH: usize = 4;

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
    _opener: Option<Arc<dyn KeyOpener>>,
}

impl FormatReader {
    /// Creates a `FormatReader` without a `KeyOpener` (sealed `Record 26` lines fail `repeat`).
    #[must_use]
    pub fn new() -> Self {
        Self { _opener: None }
    }

    /// Creates a `FormatReader` using `opener` to decrypt sealed `Record 26` lines on `repeat`.
    #[must_use]
    pub fn with_key_opener(opener: Arc<dyn KeyOpener>) -> Self {
        Self {
            _opener: Some(opener),
        }
    }
}

impl Default for FormatReader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader for FormatReader {
    fn first(&self, _lsn: Lsn, _bytes: &[u8]) -> Option<(usize, Vec<u64>)> {
        None
    }

    fn repeat(&self, _lsn: Lsn, _records: &[u8], _tables: &mut dyn Tables) -> Result<(), StoreError> {
        Err(StoreError::Damaged("stub".to_owned()))
    }
}

/// Encodes a canonical `Record 1` commit header.
pub fn encode_commit(_header: &CommitHeader) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 2` insert record.
pub fn encode_insert(
    _origin: Origin,
    _place: &Place,
    _now: NowSpec,
    _contents: &[u8],
    _kept: &[KeptEntry],
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 3` update (or `Record 23` when `computed` is `true`).
#[allow(clippy::too_many_arguments, reason = "matches brief 1.11 public signature")]
pub fn encode_update(
    _computed: bool,
    _origin: Origin,
    _place: &Place,
    _now: NowSpec,
    _is_delta: bool,
    _old_cols: &[u8],
    _new_part: &[u8],
    _kept: &[KeptEntry],
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 4` delete record.
pub fn encode_delete(
    _origin: Origin,
    _place: &Place,
    _now: NowSpec,
    _kept: &[KeptEntry],
    _old_contents: &[u8],
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 5` combine record.
#[allow(clippy::too_many_arguments, reason = "matches brief 1.11 public signature")]
pub fn encode_combine(
    _origin: Origin,
    _place: &Place,
    _now: NowSpec,
    _op: u8,
    _given: &[u8],
    _result: &[u8],
    _whole_part: Option<&[u8]>,
    _kept: &[KeptEntry],
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 9` write-key or transaction-identity record.
pub fn encode_once(_once_key_suffix: &[u8], _contents: &[u8]) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 22` range-drop record.
pub fn encode_range_drop(
    _tenant: u64,
    _tree: u8,
    _from: &[u8],
    _to: &[u8],
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 26` multi-tree record.
pub fn encode_others(
    _sets: &[Vec<[u8; 16]>],
    _lines: &[OtherLine],
    _tenants: &[u64],
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 28` lane-opened record.
pub fn encode_lane_opened(
    _new_timeline: u64,
    _prev_timeline: u64,
    _prev_last_lsn: Lsn,
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 10` branch-started record.
pub fn encode_branch_started(
    _branch: u64,
    _parent: u64,
    _start_lsn: Lsn,
    _home_timeline: u64,
    _home_lsn: Lsn,
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical layer or branch event (`kind` in `11..=16`).
pub fn encode_layer_event(
    _kind: u8,
    _layer: u64,
    _extra: Option<u8>,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 17` tenant-arrived record.
pub fn encode_tenant_arrived(
    _tenant: u64,
    _db_id: [u8; 16],
    _lane_id: u32,
    _timelines: &[TimelineEntry],
    _brought_count: u64,
    _tx_lsn: Lsn,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 18` tenant-left record.
pub fn encode_tenant_left(_tenant: u64, _new_lane: u32) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 19` or `Record 20` schema event.
pub fn encode_schema_event(
    _version: u64,
    _step_and_lane: Option<(u64, u32)>,
) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 21` erasure record.
pub fn encode_erasure(_key_ids: &[[u8; 16]], _places: &[Place]) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 24` undo record.
pub fn encode_undo(_timeline: u64, _target_lsn: Lsn, _tx_lsn: Lsn) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 25` clock record.
pub fn encode_clock(_mode: u8, _time_us: i64) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}

/// Encodes a canonical `Record 29` restore-mark removal record.
pub fn encode_restore_mark(_tenant: u64, _mark_id: [u8; 8]) -> Result<Vec<u8>, StoreError> {
    Err(StoreError::BadRecords)
}
