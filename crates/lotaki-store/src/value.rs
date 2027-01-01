//! Value head, checkpoint point, and `at` payload wire codecs.

use crate::key::table_from_number;
use crate::log::{decode_varint, encode_varint};
use crate::{Kind, Lsn, StoreError, Table, xxh3};

/// Version-0 tree number for the store's internal `at` table (`Table` maps via `key::table_number`).
pub const AT_TREE_NO: u8 = 10;

/// Fixed 8-byte key storing each tree's durable `LogPoint`.
pub const POINT_KEY: [u8; 8] = [0xFF; 8];

fn tree_name(tree_no: u8) -> &'static str {
    if tree_no == AT_TREE_NO {
        return "at";
    }
    match table_from_number(tree_no) {
        Some(Table::Meta) => "meta",
        Some(Table::Row) => "row",
        Some(Table::Unique) => "unique",
        Some(Table::Index) => "index",
        Some(Table::Link) => "link",
        Some(Table::Plugin) => "plugin",
        Some(Table::Block) => "block",
        Some(Table::Past) => "past",
        Some(Table::PastOrder) => "past_order",
        Some(Table::Brought) => "brought",
        Some(Table::Once) => "once",
        None => "unknown tree",
    }
}

fn valid_tree(tree_no: u8) -> bool {
    tree_no == AT_TREE_NO || table_from_number(tree_no).is_some()
}

fn damaged(why: &str) -> StoreError {
    StoreError::Damaged(why.to_owned())
}

fn damaged_tree(tree_no: u8, why: &str) -> StoreError {
    StoreError::Damaged(format!("{}: {why}", tree_name(tree_no)))
}

fn ensure(ok: bool, tree_no: u8, why: &str) -> Result<(), StoreError> {
    ok.then_some(()).ok_or_else(|| damaged_tree(tree_no, why))
}

fn ensure_plain(ok: bool, why: &str) -> Result<(), StoreError> {
    ok.then_some(()).ok_or_else(|| damaged(why))
}

fn exact_u64_le(bytes: &[u8], why: &str) -> Result<u64, StoreError> {
    let raw: [u8; 8] = bytes.try_into().map_err(|_| damaged(why))?;
    Ok(u64::from_le_bytes(raw))
}

fn value_checksum(
    tree_no: u8,
    key: &[u8],
    kind_byte: u8,
    lsn: Lsn,
    older: Option<Lsn>,
    contents: &[u8],
) -> u64 {
    let head_len = if older.is_some() { 17_usize } else { 9_usize };
    let cap = 1_usize
        .saturating_add(key.len())
        .saturating_add(head_len)
        .saturating_add(contents.len());
    let mut buf = Vec::with_capacity(cap);
    buf.push(tree_no);
    buf.extend_from_slice(key);
    buf.push(kind_byte);
    buf.extend_from_slice(&lsn.0.to_le_bytes());
    if let Some(old) = older {
        buf.extend_from_slice(&old.0.to_le_bytes());
    }
    buf.extend_from_slice(contents);
    xxh3::hash64(&buf)
}

fn validate_fields(
    tree_no: u8,
    key: &[u8],
    kind: Kind,
    lsn: Lsn,
    older: Option<Lsn>,
    contents: &[u8],
) -> Result<(), StoreError> {
    ensure(valid_tree(tree_no), tree_no, "unknown tree number")?;
    ensure(lsn.0 < Lsn::LIMIT, tree_no, "lsn out of range")?;
    if let Some(old) = older {
        ensure(old.0 != 0 && old.0 <= lsn.0, tree_no, "invalid older lsn")?;
    }
    if key.starts_with(&POINT_KEY) {
        ensure(
            kind == Kind::Ordinary && lsn.0 == 0 && older.is_none(),
            tree_no,
            "invalid internal value",
        )?;
        return match key.len() {
            8 => Ok(()),
            16 => ensure(
                contents.len() == 8
                    && matches!(tree_no, 3..=6)
                    && key.get(8..16) != Some(&POINT_KEY),
                tree_no,
                "invalid restore mark",
            ),
            _ => Err(damaged_tree(tree_no, "invalid internal key length")),
        };
    }
    ensure(lsn.0 != 0, tree_no, "zero lsn")?;
    match kind {
        Kind::Ordinary => Ok(()),
        Kind::Absent if tree_no == 3 || (tree_no == 8 && key.get(8) == Some(&3)) => {
            ensure(!contents.is_empty(), tree_no, "empty absent value")
        }
        Kind::Absent | Kind::Inherited | Kind::Added => {
            ensure(contents.is_empty(), tree_no, "unexpected value contents")
        }
    }
}

/// Encodes a 17-byte (no `older`) or 25-byte (with `older`) value head plus `contents`.
/// Checksum is unseeded `xxh3::hash64` over `[tree_no] || key || head_before_checksum || contents`.
/// Returns `StoreError::Damaged` naming only the tree on invalid inputs.
pub fn encode_value(
    tree_no: u8,
    key: &[u8],
    kind: Kind,
    lsn: Lsn,
    older: Option<Lsn>,
    contents: &[u8],
) -> Result<Vec<u8>, StoreError> {
    validate_fields(tree_no, key, kind, lsn, older, contents)?;
    let base_kind = match kind {
        Kind::Ordinary => 1u8,
        Kind::Absent => 2,
        Kind::Inherited => 3,
        Kind::Added => 4,
    };
    let kind_byte = if older.is_some() {
        base_kind | 0x80
    } else {
        base_kind
    };
    let head_len = if older.is_some() { 17_usize } else { 9_usize };
    let sum = value_checksum(tree_no, key, kind_byte, lsn, older, contents);
    let mut out = Vec::with_capacity(head_len.saturating_add(8).saturating_add(contents.len()));
    out.push(kind_byte);
    out.extend_from_slice(&lsn.0.to_le_bytes());
    if let Some(old) = older {
        out.extend_from_slice(&old.0.to_le_bytes());
    }
    out.extend_from_slice(&sum.to_le_bytes());
    out.extend_from_slice(contents);
    Ok(out)
}

/// Decodes and verifies a stored value head and checksum for `(tree_no, key)`.
/// On checksum mismatch or malformed bytes, returns `StoreError::Damaged` naming only the tree.
#[allow(
    clippy::type_complexity,
    reason = "matches the decode_value signature specified in brief 1.6"
)]
pub fn decode_value<'a>(
    tree_no: u8,
    key: &[u8],
    bytes: &'a [u8],
) -> Result<(Kind, Lsn, Option<Lsn>, &'a [u8]), StoreError> {
    ensure(valid_tree(tree_no), tree_no, "unknown tree number")?;
    let Some((&kind_byte, _)) = bytes.split_first() else {
        return Err(damaged_tree(tree_no, "truncated value"));
    };
    let has_older = kind_byte & 0x80 != 0;
    let (lsn, older, after_head) = if has_older {
        let Some((
            &[
                _,
                l0,
                l1,
                l2,
                l3,
                l4,
                l5,
                l6,
                l7,
                o0,
                o1,
                o2,
                o3,
                o4,
                o5,
                o6,
                o7,
            ],
            rest,
        )) = bytes.split_first_chunk::<17>()
        else {
            return Err(damaged_tree(tree_no, "truncated value"));
        };
        (
            Lsn(u64::from_le_bytes([l0, l1, l2, l3, l4, l5, l6, l7])),
            Some(Lsn(u64::from_le_bytes([o0, o1, o2, o3, o4, o5, o6, o7]))),
            rest,
        )
    } else {
        let Some((&[_, l0, l1, l2, l3, l4, l5, l6, l7], rest)) = bytes.split_first_chunk::<9>()
        else {
            return Err(damaged_tree(tree_no, "truncated value"));
        };
        (
            Lsn(u64::from_le_bytes([l0, l1, l2, l3, l4, l5, l6, l7])),
            None,
            rest,
        )
    };
    let Some((&sum_bytes, contents)) = after_head.split_first_chunk::<8>() else {
        return Err(damaged_tree(tree_no, "truncated value"));
    };
    let kind = match kind_byte & 0x7F {
        1 => Kind::Ordinary,
        2 => Kind::Absent,
        3 => Kind::Inherited,
        4 => Kind::Added,
        _ => return Err(damaged_tree(tree_no, "unknown value kind")),
    };
    let want_sum = u64::from_le_bytes(sum_bytes);
    ensure(
        value_checksum(tree_no, key, kind_byte, lsn, older, contents) == want_sum,
        tree_no,
        "bad value checksum",
    )?;
    validate_fields(tree_no, key, kind, lsn, older, contents)?;
    Ok((kind, lsn, older, contents))
}

/// Encodes a table checkpoint payload: `db_id (16) || lane_id (4 LE) || lsn (varint) || hash (8 LE)`.
#[must_use]
pub fn encode_point(db_id: [u8; 16], lane_id: u32, lsn: Lsn, hash: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(38);
    out.extend_from_slice(&db_id);
    out.extend_from_slice(&lane_id.to_le_bytes());
    encode_varint(&mut out, lsn.0);
    out.extend_from_slice(&hash.to_le_bytes());
    out
}

/// Decodes and validates a table checkpoint payload against `(db_id, lane_id)`.
pub fn decode_point(
    bytes: &[u8],
    expected_db_id: [u8; 16],
    expected_lane_id: u32,
) -> Result<(Lsn, u64), StoreError> {
    let Some((&db_id, rest)) = bytes.split_first_chunk::<16>() else {
        return Err(damaged("truncated checkpoint"));
    };
    let Some((&lane_bytes, rest)) = rest.split_first_chunk::<4>() else {
        return Err(damaged("truncated checkpoint"));
    };
    ensure_plain(db_id == expected_db_id, "checkpoint database mismatch")?;
    ensure_plain(
        u32::from_le_bytes(lane_bytes) == expected_lane_id,
        "checkpoint lane mismatch",
    )?;
    let (lsn_raw, rest) = decode_varint(rest)?;
    let hash = exact_u64_le(rest, "bad checkpoint hash")?;
    ensure_plain(lsn_raw < Lsn::LIMIT, "checkpoint lsn out of range")?;
    ensure_plain(lsn_raw != 0 || hash == 0, "nonzero hash at lsn zero")?;
    Ok((Lsn(lsn_raw), hash))
}

/// Encodes an `at` table value payload: `seg_num (n) || offset (n) || commit_index (n) || group_hash (8 LE)`.
#[must_use]
pub fn encode_at_payload(seg_num: u64, offset: u64, commit_index: u32, group_hash: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(38);
    encode_varint(&mut out, seg_num);
    encode_varint(&mut out, offset);
    encode_varint(&mut out, u64::from(commit_index));
    out.extend_from_slice(&group_hash.to_le_bytes());
    out
}

/// Decodes an `at` table value payload (canonical varints, zero trailing bytes).
pub fn decode_at_payload(bytes: &[u8]) -> Result<(u64, u64, u32, u64), StoreError> {
    let (seg_num, rest) = decode_varint(bytes)?;
    let (offset, rest) = decode_varint(rest)?;
    let (commit_raw, rest) = decode_varint(rest)?;
    let group_hash = exact_u64_le(rest, "bad at payload hash")?;
    ensure_plain(seg_num != 0, "zero segment number")?;
    let commit_index = u32::try_from(commit_raw).map_err(|_| damaged("commit index overflow"))?;
    Ok((seg_num, offset, commit_index, group_hash))
}
