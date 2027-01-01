//! Crate-private stand-in table persistence (`LTKSTND0`), replaced in piece 1.6.

use crate::log::LogPoint;
use crate::{Disk, DiskFile, Kind, Lsn, OpenMode, StoreError, Table, Value, xxh3};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub(crate) const STANDIN_FILE: &str = "standin";
pub(crate) const AT_INDEX: usize = 11;
pub(crate) const TABLE_NAMES: [&str; 12] = [
    "meta",
    "row",
    "unique",
    "index",
    "link",
    "plugin",
    "block",
    "past",
    "past_order",
    "brought",
    "once",
    "at",
];
const MAGIC: [u8; 8] = *b"LTKSTND0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AtLoc {
    pub(crate) seg_num: u64,
    pub(crate) offset: u64,
    pub(crate) commit_index: u32,
    pub(crate) group_hash: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TableDump {
    pub(crate) point: LogPoint,
    pub(crate) rows: BTreeMap<Vec<u8>, Value>,
    pub(crate) at: BTreeMap<(u64, u64), AtLoc>,
}

pub(crate) trait TableBackend: Send + Sync {
    fn load(
        &self,
        dir: &Path,
        is_at: bool,
        db_id: [u8; 16],
        lane_id: u32,
    ) -> Result<TableDump, StoreError>;
    fn save(
        &self,
        dir: &Path,
        is_at: bool,
        db_id: [u8; 16],
        lane_id: u32,
        dump: &TableDump,
    ) -> Result<(), StoreError>;
}

pub(crate) struct StandinBackend {
    pub(crate) disk: Arc<dyn Disk>,
}

pub(crate) fn table_name(table: Table) -> &'static str {
    match table {
        Table::Meta => "meta",
        Table::Row => "row",
        Table::Unique => "unique",
        Table::Index => "index",
        Table::Link => "link",
        Table::Plugin => "plugin",
        Table::Block => "block",
        Table::Past => "past",
        Table::PastOrder => "past_order",
        Table::Brought => "brought",
        Table::Once => "once",
    }
}

pub(crate) fn table_ref<T>(arr: &[T; 11], table: Table) -> &T {
    let [
        meta,
        row,
        unique,
        index,
        link,
        plugin,
        block,
        past,
        past_order,
        brought,
        once,
    ] = arr;
    match table {
        Table::Meta => meta,
        Table::Row => row,
        Table::Unique => unique,
        Table::Index => index,
        Table::Link => link,
        Table::Plugin => plugin,
        Table::Block => block,
        Table::Past => past,
        Table::PastOrder => past_order,
        Table::Brought => brought,
        Table::Once => once,
    }
}

pub(crate) fn table_mut<T>(arr: &mut [T; 11], table: Table) -> &mut T {
    let [
        meta,
        row,
        unique,
        index,
        link,
        plugin,
        block,
        past,
        past_order,
        brought,
        once,
    ] = arr;
    match table {
        Table::Meta => meta,
        Table::Row => row,
        Table::Unique => unique,
        Table::Index => index,
        Table::Link => link,
        Table::Plugin => plugin,
        Table::Block => block,
        Table::Past => past,
        Table::PastOrder => past_order,
        Table::Brought => brought,
        Table::Once => once,
    }
}

#[allow(clippy::cast_possible_truncation, reason = "Unix 32/64-bit")]
pub(crate) fn to_usize(n: u32) -> usize {
    n as usize
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "keys <= 4096 bytes, group counts fit in 32-bit log frames, and temporary stand-in values fit in u32"
)]
pub(crate) fn to_u32(n: usize) -> u32 {
    n as u32
}

#[allow(clippy::cast_possible_truncation, reason = "64-bit Unix file sizes")]
pub(crate) fn len_to_usize(n: u64) -> usize {
    n as usize
}

pub(crate) fn damaged(why: &str) -> StoreError {
    StoreError::Damaged(why.to_owned())
}

pub(crate) fn check(ok: bool, why: &str) -> Result<(), StoreError> {
    ok.then_some(()).ok_or_else(|| damaged(why))
}

pub(crate) fn read_all(file: &dyn DiskFile) -> Result<Vec<u8>, StoreError> {
    let mut buf = vec![0u8; len_to_usize(file.file_len()?)];
    file.read_exact_at(0, &mut buf)?;
    Ok(buf)
}

pub(crate) fn write_atomic(
    disk: &dyn Disk,
    dir: &Path,
    name: &str,
    bytes: &[u8],
) -> Result<(), StoreError> {
    let (tmp, dst) = (dir.join(format!("{name}.tmp")), dir.join(name));
    let file = disk.open_file(&tmp, OpenMode::CreateTruncate)?;
    file.write_all_at(0, bytes)?;
    file.sync_all()?;
    drop(file);
    disk.rename(&tmp, &dst)?;
    disk.sync_dir(dir)
}

fn take_slice<'a>(cur: &mut &'a [u8], n: usize) -> Result<&'a [u8], StoreError> {
    let (head, rest) = cur
        .split_at_checked(n)
        .ok_or_else(|| damaged("truncated standin"))?;
    *cur = rest;
    Ok(head)
}

fn take<const N: usize>(cur: &mut &[u8]) -> Result<[u8; N], StoreError> {
    let (&head, rest) = cur
        .split_first_chunk::<N>()
        .ok_or_else(|| damaged("truncated standin"))?;
    *cur = rest;
    Ok(head)
}

fn push_entry(out: &mut Vec<u8>, key: &[u8], kind: u8, lsn: u64, older: Option<u64>, body: &[u8]) {
    out.extend_from_slice(&to_u32(key.len()).to_le_bytes());
    out.extend_from_slice(key);
    out.push(kind);
    out.extend_from_slice(&lsn.to_le_bytes());
    out.push(u8::from(older.is_some()));
    out.extend_from_slice(&older.unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&to_u32(body.len()).to_le_bytes());
    out.extend_from_slice(body);
}

fn encode_dump(is_at: bool, db_id: [u8; 16], lane_id: u32, dump: &TableDump) -> Vec<u8> {
    let count = if is_at {
        dump.at.len()
    } else {
        dump.rows.len()
    } as u64;
    let mut out = Vec::with_capacity(60);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&lane_id.to_le_bytes());
    out.extend_from_slice(&db_id);
    out.extend_from_slice(&dump.point.lsn.0.to_le_bytes());
    out.extend_from_slice(&dump.point.hash.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    if is_at {
        for (&(tenant, lsn), loc) in &dump.at {
            let mut key = [0u8; 16];
            let mut body = [0u8; 28];
            let ksrc = tenant.to_be_bytes().into_iter().chain(lsn.to_be_bytes());
            key.iter_mut().zip(ksrc).for_each(|(d, s)| *d = s);
            let bsrc = loc
                .seg_num
                .to_le_bytes()
                .into_iter()
                .chain(loc.offset.to_le_bytes())
                .chain(loc.commit_index.to_le_bytes())
                .chain(loc.group_hash.to_le_bytes());
            body.iter_mut().zip(bsrc).for_each(|(d, s)| *d = s);
            push_entry(&mut out, &key, 0, lsn, None, &body);
        }
    } else {
        for (key, val) in &dump.rows {
            let kind = match val.kind {
                Kind::Ordinary => 1,
                Kind::Absent => 2,
                Kind::Inherited => 3,
                Kind::Added => 4,
            };
            push_entry(
                &mut out,
                key,
                kind,
                val.lsn.0,
                val.older.map(|o| o.0),
                &val.contents,
            );
        }
    }
    out.extend_from_slice(&xxh3::hash64(&out).to_le_bytes());
    out
}

pub(crate) fn u32_le(b: &[u8], off: usize) -> u32 {
    b.get(off..off.saturating_add(4))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

pub(crate) fn u64_le(b: &[u8], off: usize) -> u64 {
    b.get(off..off.saturating_add(8))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u64::from_le_bytes)
}

fn u64_be(b: &[u8], off: usize) -> u64 {
    b.get(off..off.saturating_add(8))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u64::from_be_bytes)
}

fn decode_dump(
    bytes: &[u8],
    is_at: bool,
    db_id: [u8; 16],
    lane_id: u32,
) -> Result<TableDump, StoreError> {
    let Some((body, sum_b)) = bytes.split_last_chunk::<8>() else {
        return Err(damaged("standin short"));
    };
    let mut cur = body;
    let hdr = take::<52>(&mut cur)?;
    check(hdr.get(..8) == Some(MAGIC.as_slice()), "standin magic")?;
    check(
        xxh3::hash64(body) == u64::from_le_bytes(*sum_b),
        "standin sum",
    )?;
    check(
        u32_le(&hdr, 8) == lane_id && hdr.get(12..28) == Some(db_id.as_slice()),
        "standin id",
    )?;
    let point = LogPoint {
        lsn: Lsn(u64_le(&hdr, 28)),
        hash: u64_le(&hdr, 36),
    };
    check(point.lsn.0 != 0 || point.hash == 0, "standin zero point")?;
    let count = u64_le(&hdr, 44);
    let mut dump = TableDump {
        point,
        ..TableDump::default()
    };
    let mut prev: Option<Vec<u8>> = None;
    for _ in 0..count {
        let kl = to_usize(u32::from_le_bytes(take::<4>(&mut cur)?));
        let key = take_slice(&mut cur, kl)?;
        check(prev.as_deref().is_none_or(|p| p < key), "standin key order")?;
        let fld = take::<22>(&mut cur)?;
        let kind = fld.first().copied().unwrap_or(0);
        let lsn = Lsn(u64_le(&fld, 1));
        let has_older = fld.get(9).copied().unwrap_or(0);
        let older_raw = u64_le(&fld, 10);
        check(
            has_older <= 1 && (has_older == 1 || older_raw == 0),
            "standin older",
        )?;
        let body = take_slice(&mut cur, to_usize(u32_le(&fld, 18)))?;
        if is_at {
            let (Ok(k), Ok(b)) = (<[u8; 16]>::try_from(key), <[u8; 28]>::try_from(body)) else {
                return Err(damaged("standin at entry"));
            };
            check(
                kind == 0 && has_older == 0 && older_raw == 0,
                "standin at entry",
            )?;
            let (tenant, at_lsn) = (u64_be(&k, 0), u64_be(&k, 8));
            check(at_lsn == lsn.0, "standin at lsn")?;
            let loc = AtLoc {
                seg_num: u64_le(&b, 0),
                offset: u64_le(&b, 8),
                commit_index: u32_le(&b, 16),
                group_hash: u64_le(&b, 20),
            };
            dump.at.insert((tenant, at_lsn), loc);
        } else {
            let k = match kind {
                1 => Kind::Ordinary,
                2 => Kind::Absent,
                3 => Kind::Inherited,
                4 => Kind::Added,
                _ => return Err(damaged("standin kind")),
            };
            let val = Value {
                kind: k,
                lsn,
                older: (has_older == 1).then_some(Lsn(older_raw)),
                contents: body.to_vec(),
            };
            dump.rows.insert(key.to_vec(), val);
        }
        prev = Some(key.to_vec());
    }
    check(cur.is_empty(), "standin trailing bytes")?;
    Ok(dump)
}

impl TableBackend for StandinBackend {
    fn load(
        &self,
        dir: &Path,
        is_at: bool,
        db_id: [u8; 16],
        lane_id: u32,
    ) -> Result<TableDump, StoreError> {
        let f = self
            .disk
            .open_file(&dir.join(STANDIN_FILE), OpenMode::Read)?;
        decode_dump(&read_all(&*f)?, is_at, db_id, lane_id)
    }

    fn save(
        &self,
        dir: &Path,
        is_at: bool,
        db_id: [u8; 16],
        lane_id: u32,
        dump: &TableDump,
    ) -> Result<(), StoreError> {
        write_atomic(
            &*self.disk,
            dir,
            STANDIN_FILE,
            &encode_dump(is_at, db_id, lane_id, dump),
        )
    }
}
