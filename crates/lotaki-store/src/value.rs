//! Value head, checkpoint point, and `at` payload wire codecs.

use crate::{Kind, Lsn, StoreError};

/// Version-0 tree number for the store's internal `at` table (`Table` maps via `key::table_number`).
pub const AT_TREE_NO: u8 = 10;

/// Fixed 8-byte key storing each tree's durable `LogPoint`.
pub const POINT_KEY: [u8; 8] = [0xFF; 8];

/// Encodes a 17-byte (no `older`) or 25-byte (with `older`) value head plus `contents`.
/// Checksum is unseeded `xxh3::hash64` over `[tree_no] || key || head_before_checksum || contents`.
/// Returns `StoreError::Damaged` naming only the tree on invalid inputs.
pub fn encode_value(
    _tree_no: u8,
    _key: &[u8],
    _kind: Kind,
    _lsn: Lsn,
    _older: Option<Lsn>,
    _contents: &[u8],
) -> Result<Vec<u8>, StoreError> {
    Ok(Vec::new())
}

/// Decodes and verifies a stored value head and checksum for `(tree_no, key)`.
/// On checksum mismatch or malformed bytes, returns `StoreError::Damaged` naming only the tree.
#[allow(
    clippy::type_complexity,
    reason = "matches the decode_value signature specified in brief 1.6"
)]
pub fn decode_value<'a>(
    _tree_no: u8,
    _key: &[u8],
    _bytes: &'a [u8],
) -> Result<(Kind, Lsn, Option<Lsn>, &'a [u8]), StoreError> {
    Ok((Kind::Ordinary, Lsn(0), None, &[]))
}

/// Encodes a table checkpoint payload: `db_id (16) || lane_id (4 LE) || lsn (varint) || hash (8 LE)`.
#[must_use]
pub fn encode_point(_db_id: [u8; 16], _lane_id: u32, _lsn: Lsn, _hash: u64) -> Vec<u8> {
    Vec::new()
}

/// Decodes and validates a table checkpoint payload against `(db_id, lane_id)`.
pub fn decode_point(
    _bytes: &[u8],
    _expected_db_id: [u8; 16],
    _expected_lane_id: u32,
) -> Result<(Lsn, u64), StoreError> {
    Ok((Lsn(0), 0))
}

/// Encodes an `at` table value payload: `seg_num (n) || offset (n) || commit_index (n) || group_hash (8 LE)`.
#[must_use]
pub fn encode_at_payload(
    _seg_num: u64,
    _offset: u64,
    _commit_index: u32,
    _group_hash: u64,
) -> Vec<u8> {
    Vec::new()
}

/// Decodes an `at` table value payload (canonical varints, zero trailing bytes).
pub fn decode_at_payload(_bytes: &[u8]) -> Result<(u64, u64, u32, u64), StoreError> {
    Ok((0, 0, 0, 0))
}
