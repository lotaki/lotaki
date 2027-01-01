//! Pure wire codecs for the log, `lane.a`/`lane.b`, `reached` and group frames.

use crate::xxh3;
use crate::{Lsn, StoreError};
use std::fmt::{self, Debug, Formatter};

/// Fixed size of a 4 KiB log or `reached` header block.
pub const BLOCK_BYTES: usize = 4_096;
/// Fixed size of a group frame header (including the 8-byte checksum).
pub const GROUP_HEADER_BYTES: usize = 56;
/// Fixed size of a `LTKLOG01` header before zero padding.
pub const LOG_HEADER_BYTES: usize = 56;
/// Fixed size of a `LTKREACH` header before zero padding.
pub const REACHED_HEADER_BYTES: usize = 64;
/// Fixed size of a `LTKLANE1` header before log file entries and checksum.
pub const LANE_HEADER_BYTES: usize = 56;
/// Size of one log file entry inside `LTKLANE1`.
pub const LOG_ENTRY_BYTES: usize = 32;
/// Format version written in `LTKLANE1` and `LTKREACH`.
pub const FORMAT_VERSION: u32 = 0;
/// How old versions are kept in version 0.
pub const OLD_VERSION_MODE: u32 = 1;
/// Magic prefix of a group frame.
pub const GROUP_MAGIC: [u8; 4] = [0xA7, 0x4C, 0x47, 0x72];
/// Magic prefix of a log file header.
pub const LOG_MAGIC: [u8; 8] = *b"LTKLOG01";
/// Magic prefix of a `lane.a`/`lane.b` manifest.
pub const LANE_MAGIC: [u8; 8] = *b"LTKLANE1";
/// Magic prefix of a `reached` block.
pub const REACHED_MAGIC: [u8; 8] = *b"LTKREACH";
/// First byte of a store-generated Record 27 jump.
pub const SKIP_RECORD_KIND: u8 = 27;

/// An LSN paired with the checksum of the chain group that produced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogPoint {
    /// The LSN (0 before the first transaction).
    pub lsn: Lsn,
    /// The chain group checksum (0 when `lsn` is 0).
    pub hash: u64,
}

impl LogPoint {
    /// Point before any transaction exists.
    pub const ZERO: Self = Self {
        lsn: Lsn(0),
        hash: 0,
    };
}

impl Default for LogPoint {
    fn default() -> Self {
        Self::ZERO
    }
}

/// One log segment entry inside `lane.a` / `lane.b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogFileEntry {
    /// Monotonic segment number (`0000000001.log` is `1`, always `>= 1`).
    pub number: u64,
    /// LSN that the first group in this file starts at.
    pub first_lsn: Lsn,
    /// Last chain LSN before this file (differs from `first_lsn - 1` after Record 27).
    pub prev_lsn: Lsn,
    /// Checksum of the chain group at `prev_lsn` (0 when `prev_lsn` is 0).
    pub prev_hash: u64,
}

/// Decoded contents of `lane.a` or `lane.b`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaneManifest {
    /// Format version (`0` in version 0).
    pub version: u32,
    /// Lane ID.
    pub lane_id: u32,
    /// Database ID.
    pub db_id: [u8; 16],
    /// Current timeline ID.
    pub timeline: u64,
    /// Monotonic generation counter; higher readable copy wins at open.
    pub generation: u64,
    /// Old-version storage mode (`1` in version 0).
    pub old_version_mode: u32,
    /// Active log segments, strictly ascending by `number`, never empty.
    pub logs: Vec<LogFileEntry>,
}

/// Decoded contents of a 4 KiB `LTKLOG01` header.
/// `Debug` is written by hand and renders `seed` as `"<hidden>"`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct LogHeader {
    /// Lane ID.
    pub lane_id: u32,
    /// Segment number.
    pub number: u64,
    /// Database ID.
    pub db_id: [u8; 16],
    /// Per-file random seed for group checksums (never logged or formatted).
    pub seed: u64,
}

impl Debug for LogHeader {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogHeader")
            .field("lane_id", &self.lane_id)
            .field("number", &self.number)
            .field("db_id", &self.db_id)
            .field("seed", &"<hidden>")
            .finish()
    }
}

/// Decoded contents of one 4 KiB half of `reached`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReachedBlock {
    /// Format version (`0` in version 0).
    pub version: u32,
    /// Lane ID.
    pub lane_id: u32,
    /// Database ID.
    pub db_id: [u8; 16],
    /// Monotonic update counter.
    pub counter: u64,
    /// Last flushed chain LSN.
    pub lsn: Lsn,
    /// Checksum of the chain group at `lsn` (0 when `lsn` is 0).
    pub group_hash: u64,
}

/// Kind field of a group frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    /// Kind 1: transactions or a single Record 27 jump.
    Transactions,
    /// Kind 2: zero-filled padding up to the end of a 4 KiB block.
    Filling,
    /// Kind 3: zero-filled quiet mark in its own 4 KiB block.
    Quiet,
}

/// Parameters for `encode_group`.
/// `Debug` is written by hand and renders `seed` as `"<hidden>"`.
#[derive(Clone, Copy)]
pub struct GroupSpec<'a> {
    /// Group frame kind.
    pub kind: GroupKind,
    /// First LSN in this frame (`last + 1` for `Filling` and `Quiet`).
    pub first: Lsn,
    /// Last LSN in this frame.
    pub last: Lsn,
    /// Last flushed chain LSN before this frame (always `< first`).
    pub flushed: Lsn,
    /// Checksum of the previous chain group.
    pub before: u64,
    /// Lane ID.
    pub lane_id: u32,
    /// Per-file seed from the segment header.
    pub seed: u64,
    /// Frame payload bytes.
    pub contents: &'a [u8],
}

impl Debug for GroupSpec<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("GroupSpec")
            .field("kind", &self.kind)
            .field("first", &self.first)
            .field("last", &self.last)
            .field("flushed", &self.flushed)
            .field("before", &self.before)
            .field("lane_id", &self.lane_id)
            .field("seed", &"<hidden>")
            .field("contents_len", &self.contents.len())
            .finish()
    }
}

/// Decoded group frame borrowing its payload from the input slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupFrame<'a> {
    /// Group frame kind.
    pub kind: GroupKind,
    /// First LSN.
    pub first: Lsn,
    /// Last LSN.
    pub last: Lsn,
    /// Flushed chain LSN recorded in the frame header.
    pub flushed: Lsn,
    /// Checksum of the previous chain group.
    pub before: u64,
    /// Checksum stored in bytes `48..56`.
    pub hash: u64,
    /// Lane ID.
    pub lane_id: u32,
    /// Frame payload slice.
    pub contents: &'a [u8],
    /// Total encoded frame length (`56 + contents.len()`).
    pub wire_len: usize,
}

const LANE_MIN_BYTES: usize = LANE_HEADER_BYTES.wrapping_add(8);
const QUIET_PAYLOAD_BYTES: usize = BLOCK_BYTES.wrapping_sub(GROUP_HEADER_BYTES);
#[allow(clippy::cast_possible_truncation, reason = "Unix 32/64-bit")]
const MAX_U32: usize = u32::MAX as usize;
#[allow(clippy::cast_possible_truncation, reason = "validated <= u32::MAX")]
fn to_u32(n: usize) -> u32 {
    n as u32
}
#[allow(clippy::cast_possible_truncation, reason = "Unix 32/64-bit")]
fn to_usize(n: u32) -> usize {
    n as usize
}
fn u32_le(b: &[u8], i: usize) -> u32 {
    b.get(i..i.saturating_add(4))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}
fn u64_le(b: &[u8], i: usize) -> u64 {
    b.get(i..i.saturating_add(8))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u64::from_le_bytes)
}
fn err(why: &str) -> StoreError {
    StoreError::Damaged(why.to_owned())
}
fn check(ok: bool, why: &str) -> Result<(), StoreError> {
    ok.then_some(()).ok_or_else(|| err(why))
}
fn zero(b: &[u8]) -> bool {
    b.iter().all(|&x| x == 0)
}
fn db_id(b: &[u8], i: usize) -> [u8; 16] {
    b.get(i..i.saturating_add(16))
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0; 16])
}
fn put_at(dst: &mut [u8], i: usize, src: &[u8]) {
    for (d, s) in dst.iter_mut().skip(i).zip(src) {
        *d = *s;
    }
}
fn put32(o: &mut Vec<u8>, vs: &[u32]) {
    for &v in vs {
        o.extend_from_slice(&v.to_le_bytes());
    }
}
fn put64(o: &mut Vec<u8>, vs: &[u64]) {
    for &v in vs {
        o.extend_from_slice(&v.to_le_bytes());
    }
}
fn hash_prefix(b: &[u8], off: usize) -> Option<u64> {
    b.get(..off).map(xxh3::hash64)
}
fn seal<const N: usize>(b: &mut [u8; BLOCK_BYTES]) {
    let mut head = [0u8; N];
    for (d, s) in head.iter_mut().zip(b.iter()) {
        *d = *s;
    }
    put_at(b, N, &xxh3::hash64(&head).to_le_bytes());
}
fn verify_block(b: &[u8; BLOCK_BYTES], magic: [u8; 8], off: usize) -> Result<(), StoreError> {
    let sum_ok = hash_prefix(b, off).is_some_and(|s| s == u64_le(b, off));
    let pad_ok = b.get(off.wrapping_add(8)..).is_some_and(zero);
    check(
        b.get(..8) == Some(magic.as_slice()) && sum_ok && pad_ok,
        "bad block",
    )
}

/// Encodes a 4 KiB `LTKLOG01` header block.
#[must_use]
pub fn encode_log_header(h: &LogHeader) -> [u8; BLOCK_BYTES] {
    let mut b = [0u8; BLOCK_BYTES];
    put_at(&mut b, 0, &LOG_MAGIC);
    put_at(&mut b, 8, &h.lane_id.to_le_bytes());
    put_at(&mut b, 16, &h.number.to_le_bytes());
    put_at(&mut b, 24, &h.db_id);
    put_at(&mut b, 40, &h.seed.to_le_bytes());
    seal::<48>(&mut b);
    b
}

/// Decodes a 4 KiB `LTKLOG01` header block.
pub fn decode_log_header(block: &[u8; BLOCK_BYTES]) -> Result<LogHeader, StoreError> {
    verify_block(block, LOG_MAGIC, 48)?;
    let (lane_id, number) = (u32_le(block, 8), u64_le(block, 16));
    let (db_id, seed) = (db_id(block, 24), u64_le(block, 40));
    let ok = block.get(12..16).is_some_and(zero) && number != 0;
    check(ok, "bad log header")?;
    Ok(LogHeader {
        lane_id,
        number,
        db_id,
        seed,
    })
}

fn validate_manifest(m: &LaneManifest) -> Result<(), StoreError> {
    let ok = m.version == FORMAT_VERSION && m.old_version_mode == OLD_VERSION_MODE;
    let n = m.logs.len();
    check(ok && n > 0 && n <= MAX_U32, "lane head")?;
    let mut prev: Option<&LogFileEntry> = None;
    for e in &m.logs {
        let ok_lsn = e.prev_lsn.0 < e.first_lsn.0 && e.prev_lsn.0 < Lsn::LIMIT;
        let ok_lim = e.first_lsn.0 <= Lsn::LIMIT && (e.prev_lsn.0 != 0 || e.prev_hash == 0);
        let ok_ord = prev.is_none_or(|p| {
            e.number > p.number && e.prev_lsn.0 >= p.prev_lsn.0 && e.first_lsn.0 >= p.first_lsn.0
        });
        check(e.number != 0 && ok_lsn && ok_lim && ok_ord, "lane entry")?;
        prev = Some(e);
    }
    Ok(())
}

/// Encodes a `LTKLANE1` manifest with trailing unseeded xxh3 checksum.
pub fn encode_lane_manifest(m: &LaneManifest) -> Result<Vec<u8>, StoreError> {
    validate_manifest(m)?;
    let n = m.logs.len();
    let mut o = Vec::with_capacity(
        n.saturating_mul(LOG_ENTRY_BYTES)
            .saturating_add(LANE_MIN_BYTES),
    );
    o.extend_from_slice(&LANE_MAGIC);
    put32(&mut o, &[m.version, m.lane_id]);
    o.extend_from_slice(&m.db_id);
    put64(&mut o, &[m.timeline, m.generation]);
    put32(&mut o, &[m.old_version_mode, to_u32(n)]);
    for e in &m.logs {
        let v = [e.number, e.first_lsn.0, e.prev_lsn.0, e.prev_hash];
        put64(&mut o, &v);
    }
    o.extend_from_slice(&xxh3::hash64(&o).to_le_bytes());
    Ok(o)
}

/// Decodes a `LTKLANE1` manifest.
pub fn decode_lane_manifest(b: &[u8]) -> Result<LaneManifest, StoreError> {
    let (body, sum_bytes) = b
        .len()
        .checked_sub(8)
        .and_then(|n| b.split_at_checked(n))
        .ok_or_else(|| err("bad lane"))?;
    let (hdr, entries) = body
        .split_at_checked(LANE_HEADER_BYTES)
        .ok_or_else(|| err("bad lane"))?;
    check(hdr.get(..8) == Some(LANE_MAGIC.as_slice()), "bad lane")?;
    let n = to_usize(u32_le(hdr, 52));
    let want = n
        .checked_mul(LOG_ENTRY_BYTES)
        .and_then(|v| v.checked_add(LANE_MIN_BYTES));
    check(want == Some(b.len()), "len")?;
    check(xxh3::hash64(body) == u64_le(sum_bytes, 0), "lane sum")?;
    let logs = entries
        .as_chunks::<LOG_ENTRY_BYTES>()
        .0
        .iter()
        .map(|c| LogFileEntry {
            number: u64_le(c, 0),
            first_lsn: Lsn(u64_le(c, 8)),
            prev_lsn: Lsn(u64_le(c, 16)),
            prev_hash: u64_le(c, 24),
        })
        .collect();
    let m = LaneManifest {
        version: u32_le(hdr, 8),
        lane_id: u32_le(hdr, 12),
        db_id: db_id(hdr, 16),
        timeline: u64_le(hdr, 32),
        generation: u64_le(hdr, 40),
        old_version_mode: u32_le(hdr, 48),
        logs,
    };
    validate_manifest(&m)?;
    Ok(m)
}

/// Encodes a 4 KiB `LTKREACH` block.
#[must_use]
pub fn encode_reached(r: &ReachedBlock) -> [u8; BLOCK_BYTES] {
    let mut b = [0u8; BLOCK_BYTES];
    put_at(&mut b, 0, &REACHED_MAGIC);
    put_at(&mut b, 8, &r.version.to_le_bytes());
    put_at(&mut b, 12, &r.lane_id.to_le_bytes());
    put_at(&mut b, 16, &r.db_id);
    put_at(&mut b, 32, &r.counter.to_le_bytes());
    put_at(&mut b, 40, &r.lsn.0.to_le_bytes());
    put_at(&mut b, 48, &r.group_hash.to_le_bytes());
    seal::<56>(&mut b);
    b
}

/// Decodes a 4 KiB `LTKREACH` block.
pub fn decode_reached(block: &[u8; BLOCK_BYTES]) -> Result<ReachedBlock, StoreError> {
    verify_block(block, REACHED_MAGIC, 56)?;
    let (version, lane_id, db_id) = (u32_le(block, 8), u32_le(block, 12), db_id(block, 16));
    let (counter, lsn, group_hash) = (u64_le(block, 32), Lsn(u64_le(block, 40)), u64_le(block, 48));
    let ok = version == FORMAT_VERSION && lsn.0 < Lsn::LIMIT && (lsn.0 != 0 || group_hash == 0);
    check(ok, "bad reached")?;
    Ok(ReachedBlock {
        version,
        lane_id,
        db_id,
        counter,
        lsn,
        group_hash,
    })
}

#[allow(clippy::cast_possible_truncation, reason = "masked 7b or <0x80")]
pub(crate) fn encode_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7F) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub(crate) fn decode_varint(mut bytes: &[u8]) -> Result<(u64, &[u8]), StoreError> {
    let (mut val, mut shift) = (0u64, 0u32);
    loop {
        let (&b, rest) = bytes.split_first().ok_or_else(|| err("truncated varint"))?;
        bytes = rest;
        check(shift != 63 || b <= 1, "varint overflow")?;
        val |= u64::from(b & 0x7F) << shift;
        if b < 0x80 {
            check(b != 0 || shift == 0, "non-minimal varint")?;
            return Ok((val, bytes));
        }
        shift = shift.wrapping_add(7);
    }
}

/// Encodes a lone Record 27 jump payload (`[27, len, varint(target)]`).
pub fn encode_jump_payload(from: Lsn, target: Lsn) -> Result<Vec<u8>, StoreError> {
    check(target.0 > from.0 && target.0 < Lsn::LIMIT, "bad jump")?;
    let mut body = Vec::with_capacity(10);
    encode_varint(&mut body, target.0);
    let mut out = Vec::with_capacity(body.len().wrapping_add(2));
    out.push(SKIP_RECORD_KIND);
    encode_varint(&mut out, body.len() as u64);
    out.extend_from_slice(&body);
    Ok(out)
}

/// Decodes a lone Record 27 jump payload and checks `from < target < Lsn::LIMIT`.
pub fn decode_jump_payload(from: Lsn, bytes: &[u8]) -> Result<Lsn, StoreError> {
    let Some((&SKIP_RECORD_KIND, after_tag)) = bytes.split_first() else {
        return Err(err("tag"));
    };
    let (len, after_len) = decode_varint(after_tag)?;
    check(len == after_len.len() as u64, "jump len")?;
    let (target, rem) = decode_varint(after_len)?;
    let ok = rem.is_empty() && target > from.0 && target < Lsn::LIMIT;
    check(ok, "bad jump")?;
    Ok(Lsn(target))
}

fn validate_group(
    k: GroupKind,
    first: Lsn,
    last: Lsn,
    flushed: Lsn,
    c: &[u8],
) -> Result<(), StoreError> {
    use GroupKind::{Filling, Quiet, Transactions};
    check(flushed.0 < first.0 && c.len() <= MAX_U32, "bad group")?;
    match k {
        Filling | Quiet => {
            let q_ok = k != Quiet || (c.len() == QUIET_PAYLOAD_BYTES && flushed == last);
            let ok = last.0.checked_add(1) == Some(first.0) && first.0 <= Lsn::LIMIT;
            check(ok && q_ok && zero(c), "bad pad")
        }
        Transactions => {
            let ok = !c.is_empty() && first.0 != 0 && first.0 <= last.0 && last.0 < Lsn::LIMIT;
            check(ok, "bad tx")?;
            if c.first() == Some(&SKIP_RECORD_KIND) {
                check(first == last, "jump lsn span")?;
                decode_jump_payload(first, c)?;
            }
            Ok(())
        }
    }
}

/// Encodes a group frame and returns the frame bytes plus its checksum.
pub fn encode_group(s: &GroupSpec<'_>) -> Result<(Vec<u8>, u64), StoreError> {
    use GroupKind::{Filling, Quiet, Transactions};
    validate_group(s.kind, s.first, s.last, s.flushed, s.contents)?;
    let kind = match s.kind {
        Transactions => 1,
        Filling => 2,
        Quiet => 3,
    };
    let mut o = Vec::with_capacity(GROUP_HEADER_BYTES.saturating_add(s.contents.len()));
    o.extend_from_slice(&GROUP_MAGIC);
    put32(&mut o, &[to_u32(s.contents.len())]);
    put64(&mut o, &[s.first.0, s.last.0, s.flushed.0, s.before]);
    put32(&mut o, &[s.lane_id, kind]);
    let sum = xxh3::hash64_with_seed(&o, xxh3::hash64_with_seed(s.contents, s.seed));
    o.extend_from_slice(&sum.to_le_bytes());
    o.extend_from_slice(s.contents);
    Ok((o, sum))
}

/// Encodes a `Filling` frame starting at `file_offset` to reach the end of a 4 KiB block.
#[allow(clippy::cast_possible_truncation, reason = "masked 12 bits")]
pub fn encode_filling(
    off: u64,
    last: Lsn,
    flushed: Lsn,
    before: u64,
    lane_id: u32,
    seed: u64,
) -> Result<(Vec<u8>, u64), StoreError> {
    let first = Lsn(last.0.checked_add(1).ok_or_else(|| err("overflow"))?);
    let pad = BLOCK_BYTES
        .wrapping_sub(((off & 4_095) as usize).wrapping_add(GROUP_HEADER_BYTES) & 4_095)
        & 4_095;
    let zeros = vec![0u8; pad];
    let (kind, contents) = (GroupKind::Filling, zeros.as_slice());
    let spec = GroupSpec {
        kind,
        first,
        last,
        flushed,
        before,
        lane_id,
        seed,
        contents,
    };
    encode_group(&spec)
}

/// Decodes one group frame from the front of `bytes`.
pub fn decode_group(bytes: &[u8], seed: u64, lane: u32) -> Result<GroupFrame<'_>, StoreError> {
    use GroupKind::{Filling, Quiet, Transactions};
    let (h, rest) = bytes
        .split_at_checked(GROUP_HEADER_BYTES)
        .ok_or_else(|| err("short"))?;
    check(h.get(..4) == Some(GROUP_MAGIC.as_slice()), "bad magic")?;
    let n = to_usize(u32_le(h, 4));
    let (contents, _) = rest.split_at_checked(n).ok_or_else(|| err("truncated"))?;
    let (hash, body) = (u64_le(h, 48), xxh3::hash64_with_seed(contents, seed));
    let sum_ok = h
        .get(..48)
        .is_some_and(|p| xxh3::hash64_with_seed(p, body) == hash);
    check(sum_ok, "sum")?;
    let ki = to_usize(u32_le(h, 44).wrapping_sub(1));
    let kind = *[Transactions, Filling, Quiet]
        .get(ki)
        .ok_or_else(|| err("kind"))?;
    let lane_id = u32_le(h, 40);
    check(lane_id == lane, "wrong lane")?;
    let (first, last, flushed) = (Lsn(u64_le(h, 8)), Lsn(u64_le(h, 16)), Lsn(u64_le(h, 24)));
    validate_group(kind, first, last, flushed, contents)?;
    let (before, wire_len) = (u64_le(h, 32), GROUP_HEADER_BYTES.wrapping_add(n));
    Ok(GroupFrame {
        kind,
        first,
        last,
        flushed,
        before,
        hash,
        lane_id,
        contents,
        wire_len,
    })
}

/// Formats a segment number as `0000000001.log`.
#[must_use]
pub fn segment_filename(number: u64) -> String {
    format!("{number:010}.log")
}
