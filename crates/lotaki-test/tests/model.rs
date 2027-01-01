//! Tests for `lotaki_test::model`: `SplitMix64`, `StoreDriveConfig`, `VersionedStore`, and
//! `drive_store` (including simulated crashes, legal file-store behaviors, and deliberately
//! broken stores that must be caught).

use lotaki_store::{
    Change, Expect, Kind, Log, Logged, Lsn, Memory, Save, Store, StoreError, Table, Transaction,
    Value, View,
};
use lotaki_test::model::{SplitMix64, StoreDriveConfig, StoreHarness, VersionedStore, drive_store};
use lotaki_test::store::records;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

const RESERVED: [u8; 8] = [0xFF; 8];
const SKIPPED_BYTE: u8 = 27;

fn value(kind: Kind, lsn: u64, older: Option<u64>, contents: &[u8]) -> Value {
    Value {
        kind,
        lsn: Lsn(lsn),
        older: older.map(Lsn),
        contents: contents.to_vec(),
    }
}

fn ordinary(lsn: u64, contents: &[u8]) -> Value {
    value(Kind::Ordinary, lsn, None, contents)
}

fn put(table: Table, key: &[u8], expect: Expect, val: Value) -> Change {
    Change::Put {
        table,
        key: key.to_vec(),
        expect,
        value: val,
    }
}

fn delete(table: Table, key: &[u8], expect: Expect) -> Change {
    Change::Delete {
        table,
        key: key.to_vec(),
        expect,
    }
}

fn drop_range(table: Table, from: &[u8], to: &[u8]) -> Change {
    Change::DropRange {
        table,
        from: from.to_vec(),
        to: to.to_vec(),
    }
}

fn tx(lsn: u64, tenants: &[u64], changes: Vec<Change>) -> Transaction {
    Transaction {
        lsn: Lsn(lsn),
        tenants: tenants.to_vec(),
        records: records(tenants, &changes),
        changes,
    }
}

fn plain(lsn: u64, key: &[u8], expect: Expect) -> Transaction {
    tx(
        lsn,
        &[1],
        vec![put(Table::Row, key, expect, ordinary(lsn, b"v"))],
    )
}

fn assert_panics(label: &str, f: impl FnOnce()) -> String {
    let err = catch_unwind(AssertUnwindSafe(f))
        .err()
        .unwrap_or_else(|| panic!("{label}: expected drive_store to panic, but it returned"));
    if let Some(msg) = err.downcast_ref::<&str>() {
        (*msg).to_owned()
    } else if let Some(msg) = err.downcast_ref::<String>() {
        msg.clone()
    } else {
        panic!("{label}: panic payload was not a string")
    }
}

fn drive_until_panic(label: &str, cfg: StoreDriveConfig, mut make: impl FnMut(u64) -> SimHarness) {
    for seed in 0..64_u64 {
        let mut harness = make(seed);
        if catch_unwind(AssertUnwindSafe(|| drive_store(seed, cfg, &mut harness))).is_err() {
            return;
        }
    }
    panic!("{label}: none of seeds 0..64 caused drive_store to panic");
}

#[derive(Clone, Copy, Default)]
struct Quirks {
    bits: u8,
}

impl Quirks {
    const EARLY_FLUSH_INTERIOR: u8 = 1 << 0;
    const CONSERVATIVE_TRIM: u8 = 1 << 1;
    const TRIMMED_ON_GAP: u8 = 1 << 2;
    const LOWER_OLDEST_ON_REOPEN: u8 = 1 << 3;
    const ALTERNATE_DROP_SKIP: u8 = 1 << 4;
    const KEEP_MID_CRASH: u8 = 1 << 5;
    const ALL: Self = Self { bits: 0x3F };

    const fn has(self, flag: u8) -> bool {
        (self.bits & flag) != 0
    }
}

type LiveTrees = Arc<Mutex<BTreeMap<Table, BTreeMap<Vec<u8>, Value>>>>;

#[derive(Clone, Copy)]
enum Fault {
    None,
    GetReturnsNone,
    GetReturnsModified,
    ScanSkipFirst,
    ScanSkipLast,
    ScanReverseBackward,
    ScanIgnoreBreak,
    ScanInclusiveTo,
    MutablePinnedView,
    PartialGroup,
    BadErrorPrecedence,
    DropRangeNoFlush,
    LogOfLeaksOtherTenant,
    LazyTrimmed,
    ForgetTrimmedError,
    CleanLosesSoon,
    CleanBadNext,
    CleanUnflushed,
    CleanIoError,
    CrashLosesFlushed,
    CrashMidGroup,
    CrashUnflushed,
    CrashIoError,
    FlushedMovesBack,
    TrimBelowPrev,
    TrimAboveBefore,
    TrimAboveFlushedPlusOne,
}

struct GroupRecord {
    txs: Vec<Transaction>,
    end_lsn: Lsn,
}

struct SimState {
    inner: Memory,
    live_trees: LiveTrees,
    groups: Vec<GroupRecord>,
    logged: BTreeMap<Lsn, Logged>,
    skips_at: BTreeMap<Lsn, Vec<Lsn>>,
    flushed: Lsn,
    last_write_soon_no_range: bool,
    oldest: Lsn,
    forgotten: Lsn,
    write_count: usize,
    clean_reopens: usize,
    crash_reopens: usize,
    reopen_toggle: bool,
    forced_args: Vec<Option<Lsn>>,
    chosen_crash_lsns: Vec<Lsn>,
    quirks: Quirks,
    fault: Fault,
    track_history: bool,
}

impl SimState {
    fn new(quirks: Quirks, fault: Fault, track_history: bool) -> Self {
        Self {
            inner: Memory::new(),
            live_trees: Arc::new(Mutex::new(BTreeMap::new())),
            groups: Vec::new(),
            logged: BTreeMap::new(),
            skips_at: BTreeMap::new(),
            flushed: Lsn(0),
            last_write_soon_no_range: false,
            oldest: Lsn(1),
            forgotten: Lsn(0),
            write_count: 0,
            clean_reopens: 0,
            crash_reopens: 0,
            reopen_toggle: false,
            forced_args: Vec::new(),
            chosen_crash_lsns: Vec::new(),
            quirks,
            fault,
            track_history,
        }
    }

    fn apply_live(&self, group: &[Transaction]) {
        let mut trees = self
            .live_trees
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for one in group {
            for change in &one.changes {
                match change {
                    Change::Put {
                        table, key, value, ..
                    } => {
                        trees
                            .entry(*table)
                            .or_default()
                            .insert(key.clone(), value.clone());
                    }
                    Change::Delete { table, key, .. } => {
                        trees.entry(*table).or_default().remove(key);
                    }
                    Change::DropRange { table, from, to } => {
                        trees
                            .entry(*table)
                            .or_default()
                            .retain(|k, _| k < from || k >= to);
                    }
                }
            }
        }
    }

    fn replay_prefix(&self, target: Lsn, include_mid: Option<&[Transaction]>) -> Memory {
        let fresh = Memory::new();
        for group in &self.groups {
            if group.end_lsn > target {
                break;
            }
            let first_lsn = group.txs[0].lsn;
            if first_lsn > fresh.next() {
                fresh.skip_to(first_lsn).unwrap();
            }
            fresh.write(&group.txs, Save::Disk).unwrap();
        }
        if let Some(prefix) = include_mid {
            let first_lsn = prefix[0].lsn;
            if first_lsn > fresh.next() {
                fresh.skip_to(first_lsn).unwrap();
            }
            fresh.write(prefix, Save::Disk).unwrap();
        }
        fresh
    }

    fn read_log(&self, after: Lsn, tenant: Option<u64>) -> Result<Log, StoreError> {
        let forget_trimmed = matches!(self.fault, Fault::ForgetTrimmedError);
        let lazy_trimmed = matches!(self.fault, Fault::LazyTrimmed);
        let leak_tenant = matches!(self.fault, Fault::LogOfLeaksOtherTenant);

        let must_trim = after < self.forgotten;
        let gap_trim = self.quirks.has(Quirks::TRIMMED_ON_GAP)
            && self.oldest.0 > 1
            && after.0.saturating_add(1) < self.oldest.0;
        if (must_trim || gap_trim) && !forget_trimmed {
            let err = StoreError::Trimmed {
                oldest: self.oldest,
            };
            if lazy_trimmed {
                return Ok(Box::new(std::iter::once(Err(err))));
            }
            return Err(err);
        }
        let items: Vec<Logged> = self
            .logged
            .values()
            .filter(|entry| entry.lsn > after && entry.lsn <= self.flushed)
            .filter(|entry| {
                if leak_tenant {
                    true
                } else {
                    tenant.is_none_or(|t| entry.tenants.contains(&t))
                }
            })
            .cloned()
            .collect();
        Ok(Box::new(items.into_iter().map(Ok)))
    }

    fn apply_clean_reopen(&mut self) {
        let newest = self.inner.newest();
        let flushed_before = self.flushed;
        if matches!(self.fault, Fault::CleanLosesSoon) {
            self.inner = self.replay_prefix(flushed_before, None);
            self.flushed = flushed_before;
            return;
        }
        let fresh = self.replay_prefix(newest, None);
        if matches!(self.fault, Fault::CleanUnflushed) {
            self.inner = fresh;
            self.flushed = flushed_before;
            return;
        }
        let target_next = if matches!(self.fault, Fault::CleanBadNext)
            && newest.0.saturating_add(5) < Lsn::LIMIT
        {
            Lsn(newest.0 + 5)
        } else {
            let drop_skip = self.quirks.has(Quirks::ALTERNATE_DROP_SKIP) && self.reopen_toggle;
            self.reopen_toggle = !self.reopen_toggle;
            if drop_skip {
                self.skips_at.remove(&newest);
                Lsn(newest.0.saturating_add(1))
            } else {
                self.skips_at
                    .get(&newest)
                    .and_then(|list| list.last().copied())
                    .unwrap_or(Lsn(newest.0.saturating_add(1)))
            }
        };
        if target_next > fresh.next() {
            fresh.skip_to(target_next).unwrap();
        }
        if self.quirks.has(Quirks::LOWER_OLDEST_ON_REOPEN)
            && self.forgotten.0 > 0
            && self.oldest.0 > self.forgotten.0.saturating_add(1)
        {
            self.oldest = Lsn(self.forgotten.0 + 1);
        }
        self.flushed = newest;
        self.inner = fresh;
    }

    fn apply_crash_reopen(&mut self, cut_ticket: u64, forced_newest: Option<Lsn>) -> bool {
        let old_flushed = self.flushed;
        let old_newest = self.inner.newest();
        match self.fault {
            Fault::CrashLosesFlushed => {
                if old_flushed.0 == 0 {
                    return false;
                }
                let cut = self
                    .groups
                    .iter()
                    .rev()
                    .map(|g| g.end_lsn)
                    .find(|&lsn| lsn < old_flushed)
                    .unwrap_or(Lsn(0));
                self.inner = self.replay_prefix(cut, None);
                self.flushed = cut;
                self.logged.retain(|&lsn, _| lsn <= cut);
                return true;
            }
            Fault::CrashMidGroup => {
                let mid = self.groups.iter().find(|g| {
                    g.txs.len() >= 2 && g.txs[0].lsn > old_flushed && g.end_lsn <= old_newest
                });
                let Some(group) = mid else {
                    return false;
                };
                let cut = group.txs[0].lsn;
                let prev_end = self
                    .groups
                    .iter()
                    .filter(|g| g.end_lsn < cut)
                    .map(|g| g.end_lsn)
                    .next_back()
                    .unwrap_or(Lsn(0));
                let first_slice = group.txs[..1].to_vec();
                self.inner = self.replay_prefix(prev_end, Some(&first_slice));
                self.flushed = cut;
                self.logged.retain(|&lsn, _| lsn <= cut);
                return true;
            }
            _ => {}
        }

        let mut candidates = vec![old_flushed];
        for g in &self.groups {
            if g.end_lsn > old_flushed && g.end_lsn <= old_newest {
                candidates.push(g.end_lsn);
            }
        }
        let target = if let Some(forced) = forced_newest {
            forced
        } else if self.quirks.has(Quirks::KEEP_MID_CRASH) && candidates.len() >= 3 {
            candidates[1]
        } else {
            let idx = usize::try_from(cut_ticket % (candidates.len() as u64))
                .expect("index bounded by candidates.len()");
            candidates[idx]
        };
        let fresh = self.replay_prefix(target, None);
        let drop_skip = self.quirks.has(Quirks::ALTERNATE_DROP_SKIP) && self.reopen_toggle;
        self.reopen_toggle = !self.reopen_toggle;
        let next = if drop_skip {
            self.skips_at.remove(&target);
            Lsn(target.0.saturating_add(1))
        } else {
            self.skips_at
                .get(&target)
                .and_then(|list| list.last().copied())
                .unwrap_or(Lsn(target.0.saturating_add(1)))
        };
        if next > fresh.next() {
            fresh.skip_to(next).unwrap();
        }
        self.groups.retain(|g| g.end_lsn <= target);
        self.logged.retain(|&lsn, _| lsn <= target);
        self.skips_at.retain(|&newest, _| newest <= target);
        self.inner = fresh;
        self.flushed = if matches!(self.fault, Fault::CrashUnflushed) && target > old_flushed {
            old_flushed
        } else {
            target
        };
        self.chosen_crash_lsns.push(target);
        true
    }
}

struct SimStore(Arc<Mutex<SimState>>);

impl SimStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, SimState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Store for SimStore {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let mut state = self.lock();
        if let Err(err) = state.inner.write(group, save) {
            if matches!(state.fault, Fault::PartialGroup) && group.len() >= 2 {
                let _ = state.inner.write(&group[..1], save);
                return Err(err);
            }
            if matches!(state.fault, Fault::BadErrorPrecedence)
                && let Some(wrong) = reversed_error(&state.inner, group)
            {
                return Err(wrong);
            }
            return Err(err);
        }
        let Some(last) = group.last() else {
            return Ok(());
        };
        if matches!(state.fault, Fault::MutablePinnedView) {
            state.apply_live(group);
        }
        if state.track_history {
            state.groups.push(GroupRecord {
                txs: group.to_vec(),
                end_lsn: last.lsn,
            });
        }
        for one in group {
            state.logged.insert(
                one.lsn,
                Logged {
                    lsn: one.lsn,
                    tenants: one.tenants.clone(),
                    records: one.records.clone(),
                },
            );
        }
        let has_range = group
            .iter()
            .flat_map(|one| &one.changes)
            .any(|c| matches!(c, Change::DropRange { .. }));
        state.write_count += 1;
        state.last_write_soon_no_range = save == Save::Soon && !has_range;
        if save == Save::Disk || (has_range && !matches!(state.fault, Fault::DropRangeNoFlush)) {
            state.flushed = last.lsn;
        } else if state.quirks.has(Quirks::EARLY_FLUSH_INTERIOR)
            && !has_range
            && state.write_count.is_multiple_of(2)
            && let Some(prev_end) = state.groups.iter().rev().nth(1).map(|g| g.end_lsn)
            && prev_end > state.flushed
        {
            state.flushed = prev_end;
        }
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let state = self.lock();
        let inner = state.inner.view()?;
        let live_trees = if matches!(state.fault, Fault::MutablePinnedView) {
            Some(Arc::clone(&state.live_trees))
        } else {
            None
        };
        Ok(Arc::new(SimView {
            inner,
            fault: state.fault,
            live_trees,
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        self.lock().read_log(after, None)
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        self.lock().read_log(after, Some(tenant))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let mut state = self.lock();
        let flushed = state.inner.flush()?;
        state.flushed = flushed;
        state.last_write_soon_no_range = false;
        Ok(flushed)
    }

    fn newest(&self) -> Lsn {
        self.lock().inner.newest()
    }

    fn flushed(&self) -> Lsn {
        let state = self.lock();
        if matches!(state.fault, Fault::FlushedMovesBack)
            && state.last_write_soon_no_range
            && state.flushed.0 > 0
        {
            return Lsn(state.flushed.0 - 1);
        }
        state.flushed
    }

    fn next(&self) -> Lsn {
        self.lock().inner.next()
    }

    fn skip_to(&self, next: Lsn) -> Result<(), StoreError> {
        let mut state = self.lock();
        state.inner.skip_to(next)?;
        let newest = state.inner.newest();
        state.skips_at.entry(newest).or_default().push(next);
        Ok(())
    }

    fn trim(&self, before: Lsn) -> Result<Lsn, StoreError> {
        let mut state = self.lock();
        let prev = state.oldest;
        let max_allowed = Lsn(state.flushed.0.saturating_add(1));
        let requested = if state.quirks.has(Quirks::CONSERVATIVE_TRIM) {
            Lsn(before.0 - (before.0 % 4))
        } else {
            before
        };
        let mut next_oldest = requested.min(max_allowed).max(prev);
        match state.fault {
            Fault::TrimBelowPrev if prev.0 > 1 => next_oldest = Lsn(prev.0 - 1),
            Fault::TrimAboveBefore if before.0 < prev.0.max(before.0).saturating_add(1) => {
                let candidate = before.max(prev).0.saturating_add(1);
                if candidate <= max_allowed.0 {
                    next_oldest = Lsn(candidate);
                }
            }
            Fault::TrimAboveFlushedPlusOne if max_allowed.0 < Lsn::LIMIT => {
                next_oldest = Lsn(max_allowed.0.saturating_add(1));
            }
            _ => {}
        }
        state.oldest = next_oldest;
        let kept = state.logged.split_off(&next_oldest);
        let gone = std::mem::replace(&mut state.logged, kept);
        state.forgotten = gone.into_keys().next_back().unwrap_or(state.forgotten);
        Ok(next_oldest)
    }
}

struct SimView {
    inner: Arc<dyn View>,
    fault: Fault,
    live_trees: Option<LiveTrees>,
}

impl View for SimView {
    fn lsn(&self) -> Lsn {
        self.inner.lsn()
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        if let Some(live) = &self.live_trees {
            let trees = live.lock().unwrap_or_else(PoisonError::into_inner);
            return Ok(trees.get(&table).and_then(|t| t.get(key)).cloned());
        }
        let found = self.inner.get(table, key)?;
        match (self.fault, found) {
            (Fault::GetReturnsNone, Some(_)) => Ok(None),
            (Fault::GetReturnsModified, Some(mut val)) => {
                val.contents.push(0xAA);
                Ok(Some(val))
            }
            (_, other) => Ok(other),
        }
    }

    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        if let Some(live) = &self.live_trees {
            if to.is_some_and(|end| from >= end) {
                return Ok(());
            }
            let trees = live.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(tree) = trees.get(&table) else {
                return Ok(());
            };
            let start = std::ops::Bound::Included(from);
            let end = to.map_or(std::ops::Bound::Unbounded, std::ops::Bound::Excluded);
            let mut range = tree.range::<[u8], _>((start, end));
            while let Some((k, v)) = if backwards {
                range.next_back()
            } else {
                range.next()
            } {
                if each(k, v).is_break() {
                    break;
                }
            }
            return Ok(());
        }
        match self.fault {
            Fault::ScanSkipFirst => {
                let mut skipped = false;
                self.inner.scan(table, from, to, backwards, &mut |k, v| {
                    if !skipped {
                        skipped = true;
                        return ControlFlow::Continue(());
                    }
                    each(k, v)
                })
            }
            Fault::ScanSkipLast => {
                let mut items = Vec::new();
                self.inner.scan(table, from, to, backwards, &mut |k, v| {
                    items.push((k.to_vec(), v.clone()));
                    ControlFlow::Continue(())
                })?;
                let _ = items.pop();
                for (k, v) in &items {
                    if each(k, v).is_break() {
                        break;
                    }
                }
                Ok(())
            }
            Fault::ScanReverseBackward => self.inner.scan(table, from, to, false, each),
            Fault::ScanIgnoreBreak => self.inner.scan(table, from, to, backwards, &mut |k, v| {
                let _ = each(k, v);
                ControlFlow::Continue(())
            }),
            Fault::ScanInclusiveTo => {
                let mut extra = None;
                if let Some(end) = to
                    && from < end
                {
                    self.inner.scan(table, end, None, false, &mut |k, v| {
                        extra = Some((k.to_vec(), v.clone()));
                        ControlFlow::Break(())
                    })?;
                }
                if backwards
                    && let Some((k, v)) = &extra
                    && each(k, v).is_break()
                {
                    return Ok(());
                }
                let mut broke = false;
                self.inner.scan(table, from, to, backwards, &mut |k, v| {
                    if each(k, v).is_break() {
                        broke = true;
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                })?;
                if !backwards
                    && !broke
                    && let Some((k, v)) = &extra
                {
                    let _ = each(k, v);
                }
                Ok(())
            }
            _ => self.inner.scan(table, from, to, backwards, each),
        }
    }
}

struct SimHarness {
    state: Arc<Mutex<SimState>>,
    can_reopen: bool,
}

impl SimHarness {
    fn memory_only() -> Self {
        Self {
            state: Arc::new(Mutex::new(SimState::new(
                Quirks::default(),
                Fault::None,
                false,
            ))),
            can_reopen: false,
        }
    }

    fn with(quirks: Quirks, fault: Fault) -> Self {
        Self {
            state: Arc::new(Mutex::new(SimState::new(quirks, fault, true))),
            can_reopen: true,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SimState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl StoreHarness for SimHarness {
    fn current(&self) -> Arc<dyn Store> {
        Arc::new(SimStore(Arc::clone(&self.state)))
    }

    fn reopen_clean(&mut self) -> Result<bool, StoreError> {
        if !self.can_reopen {
            return Ok(false);
        }
        let mut state = self.lock();
        if matches!(state.fault, Fault::CleanIoError) {
            return Err(StoreError::Io("clean reopen failed".to_owned()));
        }
        if !matches!(state.fault, Fault::CleanLosesSoon | Fault::CleanUnflushed) {
            let flushed = state.inner.flush()?;
            state.flushed = flushed;
        }
        state.apply_clean_reopen();
        state.clean_reopens += 1;
        Ok(true)
    }

    fn reopen_crash(
        &mut self,
        cut_ticket: u64,
        forced_newest: Option<Lsn>,
    ) -> Result<bool, StoreError> {
        if !self.can_reopen {
            return Ok(false);
        }
        let mut state = self.lock();
        state.forced_args.push(forced_newest);
        if matches!(state.fault, Fault::CrashIoError) {
            return Err(StoreError::Io("crash reopen failed".to_owned()));
        }
        if !state.apply_crash_reopen(cut_ticket, forced_newest) {
            return Ok(false);
        }
        state.crash_reopens += 1;
        Ok(true)
    }
}

fn holds_together(table: Table, key: &[u8], val: &Value, lsn: Lsn) -> bool {
    let known = |carried: Lsn| Lsn(1) <= carried && carried <= lsn;
    let hides = match table {
        Table::Unique => true,
        Table::Past => key.get(8) == Some(&3),
        _ => false,
    };
    let contents = match val.kind {
        Kind::Ordinary => true,
        Kind::Absent => hides != val.contents.is_empty(),
        Kind::Inherited | Kind::Added => val.contents.is_empty(),
    };
    contents && known(val.lsn) && val.older.is_none_or(known)
}

fn reversed_error(store: &Memory, group: &[Transaction]) -> Option<StoreError> {
    let mut expected = store.next();
    for one in group {
        if one.records.first().is_none_or(|b| *b == SKIPPED_BYTE) {
            return Some(StoreError::BadRecords);
        }
        if one.tenants.last().is_none_or(|t| *t == u64::MAX)
            || !one.tenants.is_sorted_by(|a, b| a < b)
        {
            return Some(StoreError::BadTenants);
        }
        if one.lsn != expected {
            return Some(StoreError::OutOfOrder { next: expected });
        }
        if one.lsn.max(expected).0 >= Lsn::LIMIT {
            return Some(StoreError::TooHigh);
        }
        if let Some(err) = reversed_change_error(&one.changes, one.lsn) {
            return Some(err);
        }
        expected = Lsn(one.lsn.0.saturating_add(1));
    }
    None
}

fn reversed_change_error(changes: &[Change], lsn: Lsn) -> Option<StoreError> {
    let mut keys: BTreeMap<Table, BTreeSet<&[u8]>> = BTreeMap::new();
    let mut ranges: Vec<(Table, &[u8], &[u8])> = Vec::new();
    for change in changes {
        match change {
            Change::Put {
                table, key, value, ..
            } => {
                if !holds_together(*table, key, value, lsn) {
                    return Some(StoreError::BadValue {
                        table: *table,
                        key: key.clone(),
                    });
                }
                if let Some(err) = reversed_key_error(*table, key, &mut keys, &ranges) {
                    return Some(err);
                }
            }
            Change::Delete { table, key, .. } => {
                if let Some(err) = reversed_key_error(*table, key, &mut keys, &ranges) {
                    return Some(err);
                }
            }
            Change::DropRange { table, from, to } => {
                if let Some(err) = check_bound_reversed(*table, to, true) {
                    return Some(err);
                }
                if let Some(err) = check_bound_reversed(*table, from, false) {
                    return Some(err);
                }
                if from < to {
                    let set = keys.entry(*table).or_default();
                    let start = std::ops::Bound::Included(from.as_slice());
                    let end = std::ops::Bound::Excluded(to.as_slice());
                    if let Some(existing) = set.range::<[u8], _>((start, end)).next() {
                        return Some(StoreError::TwiceInOne {
                            table: *table,
                            key: (*existing).to_vec(),
                        });
                    }
                    ranges.push((*table, from, to));
                }
            }
        }
    }
    None
}

fn check_bound_reversed(table: Table, key: &[u8], is_to: bool) -> Option<StoreError> {
    let reserved = if is_to {
        key > RESERVED.as_slice()
    } else {
        key >= RESERVED.as_slice()
    };
    if reserved {
        return Some(StoreError::Reserved { table });
    }
    if key.len() > 4_096 {
        return Some(StoreError::KeyTooLong { table });
    }
    if key.is_empty() {
        return Some(StoreError::EmptyKey { table });
    }
    None
}

fn reversed_key_error<'a>(
    table: Table,
    key: &'a [u8],
    keys: &mut BTreeMap<Table, BTreeSet<&'a [u8]>>,
    ranges: &[(Table, &'a [u8], &'a [u8])],
) -> Option<StoreError> {
    let dropped = ranges
        .iter()
        .any(|(t, from, to)| *t == table && (*from..*to).contains(&key));
    if dropped || !keys.entry(table).or_default().insert(key) {
        return Some(StoreError::TwiceInOne {
            table,
            key: key.to_vec(),
        });
    }
    check_bound_reversed(table, key, false)
}

#[test]
fn splitmix64_matches_reference_vectors_and_helpers() {
    let mut g0 = SplitMix64::new(0);
    let expected_0 = [
        0xE220_A839_7B1D_CDAF,
        0x6E78_9E6A_A1B9_65F4,
        0x06C4_5D18_8009_454F,
        0xF88B_B8A8_724C_81EC,
        0x1B39_896A_51A8_749B,
    ];
    let got_0 = [
        g0.next_u64(),
        g0.next_u64(),
        g0.next_u64(),
        g0.next_u64(),
        g0.next_u64(),
    ];
    assert_eq!(got_0, expected_0);

    let mut g42 = SplitMix64::new(42);
    let g42_copy = g42;
    assert_eq!(g42, g42_copy);
    assert_ne!(format!("{g42:?}"), "");
    let expected_42 = [
        0xBDD7_3226_2FEB_6E95,
        0x28EF_E333_B266_F103,
        0x4752_6757_130F_9F52,
        0x581C_E1FF_0E4A_E394,
        0x09BC_585A_2448_23F2,
    ];
    let got_42 = [
        g42.next_u64(),
        g42.next_u64(),
        g42.next_u64(),
        g42.next_u64(),
        g42.next_u64(),
    ];
    assert_eq!(got_42, expected_42);
    assert_ne!(g42, g42_copy);

    let mut rng = SplitMix64::new(123);
    for _ in 0..32 {
        assert_eq!(rng.below(1), 0);
    }
    let mut seen4 = [false; 4];
    let mut seen7 = [false; 7];
    let mut seen_true = false;
    let mut seen_false = false;
    for _ in 0..256 {
        let b4 = rng.below(4);
        assert!(b4 < 4);
        seen4[b4] = true;
        let b7 = rng.below(7);
        assert!(b7 < 7);
        seen7[b7] = true;
        assert!(!rng.chance(0, 10));
        assert!(rng.chance(10, 10));
        assert!(rng.chance(12, 10));
        if rng.chance(1, 2) {
            seen_true = true;
        } else {
            seen_false = true;
        }
    }
    assert!(seen4.into_iter().all(|v| v));
    assert!(seen7.into_iter().all(|v| v));
    assert!(seen_true && seen_false);
}

#[test]
fn store_drive_config_constants_match_brief() {
    assert_eq!(
        StoreDriveConfig::QUICK,
        StoreDriveConfig {
            steps: 80,
            max_group_len: 3,
            max_changes_per_tx: 5,
            key_pool: 32,
            pinned_views: 4,
            inject_bad_groups: true,
            reopen: true,
            replay_crash_at: None,
        }
    );
    assert_eq!(
        StoreDriveConfig::DEEP,
        StoreDriveConfig {
            steps: 400,
            max_group_len: 6,
            max_changes_per_tx: 12,
            key_pool: 128,
            pinned_views: 8,
            inject_bad_groups: true,
            reopen: true,
            replay_crash_at: None,
        }
    );
    assert_ne!(StoreDriveConfig::QUICK, StoreDriveConfig::DEEP);
}

#[test]
fn versioned_store_basics_flushing_and_skip_to() {
    let mut model = VersionedStore::new();
    let default_model = VersionedStore::default();
    assert_eq!(model.newest(), Lsn(0));
    assert_eq!(model.min_flushed(), Lsn(0));
    assert_eq!(model.next(), Lsn(1));
    assert_eq!(default_model.newest(), Lsn(0));
    assert_eq!(default_model.min_flushed(), Lsn(0));
    assert_eq!(default_model.next(), Lsn(1));
    assert_eq!(model.get_at(Lsn(0), Table::Row, b"a"), None);
    assert_eq!(model.scan_at(Lsn(0), Table::Row, b"", None, false), vec![]);
    assert_ne!(format!("{model:?}"), "");

    // Empty group is a no-op even with Save::Disk.
    assert_eq!(model.write(&[], Save::Disk), Ok(()));
    assert_eq!(
        (model.newest(), model.min_flushed(), model.next()),
        (Lsn(0), Lsn(0), Lsn(1))
    );

    // Save::Soon leaves min_flushed unchanged.
    assert_eq!(
        model.write(&[plain(1, b"a", Expect::Absent)], Save::Soon),
        Ok(())
    );
    assert_eq!(
        (model.newest(), model.min_flushed(), model.next()),
        (Lsn(1), Lsn(0), Lsn(2))
    );

    // Save::Disk advances min_flushed.
    assert_eq!(
        model.write(&[plain(2, b"b", Expect::Absent)], Save::Disk),
        Ok(())
    );
    assert_eq!(
        (model.newest(), model.min_flushed(), model.next()),
        (Lsn(2), Lsn(2), Lsn(3))
    );

    // Save::Soon with an empty DropRange still advances min_flushed.
    let soon_range = tx(3, &[1], vec![drop_range(Table::Row, b"z", b"a")]);
    assert_eq!(model.write(&[soon_range], Save::Soon), Ok(()));
    assert_eq!(
        (model.newest(), model.min_flushed(), model.next()),
        (Lsn(3), Lsn(3), Lsn(4))
    );

    // skip_to normal, equal (no-op), backwards, and TooHigh.
    assert_eq!(model.skip_to(Lsn(4)), Ok(()));
    assert_eq!(model.skip_to(Lsn(10)), Ok(()));
    assert_eq!(
        (model.newest(), model.min_flushed(), model.next()),
        (Lsn(3), Lsn(3), Lsn(10))
    );
    assert_eq!(
        model.skip_to(Lsn(9)),
        Err(StoreError::Backwards { next: Lsn(10) })
    );
    assert_eq!(model.skip_to(Lsn(Lsn::LIMIT)), Err(StoreError::TooHigh));
    assert_eq!(model.skip_to(Lsn(u64::MAX)), Err(StoreError::TooHigh));

    // Near Lsn::LIMIT.
    let last = Lsn::LIMIT - 1;
    assert_eq!(model.skip_to(Lsn(last)), Ok(()));
    assert_eq!(
        model.write(&[plain(last, b"end", Expect::Absent)], Save::Disk),
        Ok(())
    );
    assert_eq!(model.next(), Lsn(Lsn::LIMIT));
    assert_eq!(model.skip_to(Lsn(Lsn::LIMIT)), Err(StoreError::TooHigh));
    assert_eq!(model.write(&[], Save::Disk), Ok(()));
    assert_eq!(
        model.write(&[plain(1, b"nope", Expect::Absent)], Save::Soon),
        Err(StoreError::TooHigh)
    );
    assert_eq!(
        model.write(&[plain(Lsn::LIMIT, b"nope", Expect::Absent)], Save::Soon),
        Err(StoreError::TooHigh)
    );
}

#[test]
fn versioned_store_head_validation_and_precedence() {
    let mut model = VersionedStore::new();
    let empty_key = put(Table::Row, b"", Expect::Absent, ordinary(1, b""));

    // TooHigh before OutOfOrder.
    let too_high = tx(Lsn::LIMIT, &[], vec![]);
    assert_eq!(
        model.write(&[too_high], Save::Disk),
        Err(StoreError::TooHigh)
    );

    // OutOfOrder before BadTenants.
    let ooo = tx(2, &[], vec![]);
    assert_eq!(
        model.write(&[ooo], Save::Disk),
        Err(StoreError::OutOfOrder { next: Lsn(1) })
    );

    // BadTenants before BadRecords.
    for bad_tenants in [
        vec![],
        vec![2, 1],
        vec![1, 1],
        vec![0, u64::MAX],
        vec![u64::MAX],
    ] {
        let mut bad = tx(1, &bad_tenants, vec![empty_key.clone()]);
        bad.records.clear();
        assert_eq!(model.write(&[bad], Save::Disk), Err(StoreError::BadTenants));
    }

    // BadRecords before change errors.
    for bad_records in [vec![], vec![SKIPPED_BYTE], vec![SKIPPED_BYTE, 1, 2]] {
        let mut bad = tx(1, &[0], vec![empty_key.clone()]);
        bad.records = bad_records;
        assert_eq!(model.write(&[bad], Save::Disk), Err(StoreError::BadRecords));
    }

    // Valid records starting with non-27 pass.
    let mut ok = tx(1, &[0, 5], vec![]);
    ok.records = vec![1, SKIPPED_BYTE];
    assert_eq!(model.write(&[ok], Save::Disk), Ok(()));
    assert_eq!(model.newest(), Lsn(1));

    // TooHigh when next is already at LIMIT.
    assert_eq!(model.skip_to(Lsn(Lsn::LIMIT - 1)), Ok(()));
    assert_eq!(
        model.write(&[tx(Lsn::LIMIT - 1, &[1], vec![])], Save::Disk),
        Ok(())
    );
    assert_eq!(
        model.write(&[tx(1, &[1], vec![])], Save::Disk),
        Err(StoreError::TooHigh)
    );
}

#[test]
fn versioned_store_key_and_range_bounds() {
    let mut model = VersionedStore::new();
    let long = vec![0x01; 4_097];
    let exact_max = vec![0x02; 4_096];
    let reserved_long = vec![0xFF; 4_097];
    let above_reserved = [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];
    let just_below = [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE];

    // Key length and reserved precedence on Put / Delete.
    let bad_keys = [
        (vec![], StoreError::EmptyKey { table: Table::Row }),
        (long.clone(), StoreError::KeyTooLong { table: Table::Row }),
        (
            reserved_long.clone(),
            StoreError::KeyTooLong { table: Table::Row },
        ),
        (
            RESERVED.to_vec(),
            StoreError::Reserved { table: Table::Row },
        ),
    ];
    for (k, expected) in bad_keys {
        let bad_put = tx(
            1,
            &[1],
            vec![put(Table::Row, &k, Expect::At(Lsn(9)), ordinary(0, b""))],
        );
        assert_eq!(model.write(&[bad_put], Save::Disk), Err(expected.clone()));
        let bad_del = tx(1, &[1], vec![delete(Table::Row, &k, Expect::At(Lsn(9)))]);
        assert_eq!(model.write(&[bad_del], Save::Disk), Err(expected));
    }

    // DropRange checks from (Empty, TooLong, Reserved) then to (Empty, TooLong, Reserved).
    let bad_ranges = [
        (
            vec![],
            above_reserved.to_vec(),
            StoreError::EmptyKey { table: Table::Row },
        ),
        (
            long.clone(),
            vec![],
            StoreError::KeyTooLong { table: Table::Row },
        ),
        (
            RESERVED.to_vec(),
            vec![],
            StoreError::Reserved { table: Table::Row },
        ),
        (
            b"a".to_vec(),
            vec![],
            StoreError::EmptyKey { table: Table::Row },
        ),
        (
            b"a".to_vec(),
            long,
            StoreError::KeyTooLong { table: Table::Row },
        ),
        (
            b"a".to_vec(),
            above_reserved.to_vec(),
            StoreError::Reserved { table: Table::Row },
        ),
    ];
    for (from, to, expected) in bad_ranges {
        let bad = tx(1, &[1], vec![drop_range(Table::Row, &from, &to)]);
        assert_eq!(model.write(&[bad], Save::Disk), Err(expected));
    }

    // Max length, just-below-reserved, to == [0xFF; 8], overlapping ranges, different tables,
    // and empty ranges all succeed.
    let valid = tx(
        1,
        &[1],
        vec![
            put(Table::Row, &exact_max, Expect::Absent, ordinary(1, b"ok")),
            put(Table::Row, &just_below, Expect::Absent, ordinary(1, b"ok")),
            put(Table::Index, b"a", Expect::Absent, ordinary(1, b"ok")),
            drop_range(Table::Meta, b"a", b"c"),
            drop_range(Table::Meta, b"b", &RESERVED),
            drop_range(Table::Row, b"z", b"a"),
            put(
                Table::Row,
                &RESERVED[..7],
                Expect::Absent,
                ordinary(1, b"ok"),
            ),
        ],
    );
    assert_eq!(model.write(&[valid], Save::Disk), Ok(()));
}

#[test]
fn versioned_store_twice_in_one_rules() {
    let mut model = VersionedStore::new();
    // Duplicate key, key in earlier range, range over earlier keys (lowest byte),
    // TwiceInOne before BadValue before Replaced.
    let dup_key = tx(
        1,
        &[1],
        vec![
            put(Table::Row, b"k", Expect::Absent, ordinary(1, b"")),
            put(Table::Row, b"k", Expect::At(Lsn(99)), ordinary(0, b"")),
        ],
    );
    assert_eq!(
        model.write(&[dup_key], Save::Disk),
        Err(StoreError::TwiceInOne {
            table: Table::Row,
            key: b"k".to_vec(),
        })
    );
    let del_after_put = tx(
        1,
        &[1],
        vec![
            put(Table::Row, b"k", Expect::Absent, ordinary(1, b"")),
            delete(Table::Row, b"k", Expect::At(Lsn(99))),
        ],
    );
    assert_eq!(
        model.write(&[del_after_put], Save::Disk),
        Err(StoreError::TwiceInOne {
            table: Table::Row,
            key: b"k".to_vec(),
        })
    );
    let key_in_range = tx(
        1,
        &[1],
        vec![
            drop_range(Table::Row, b"b", b"e"),
            delete(Table::Row, b"b", Expect::Any),
        ],
    );
    assert_eq!(
        model.write(&[key_in_range], Save::Disk),
        Err(StoreError::TwiceInOne {
            table: Table::Row,
            key: b"b".to_vec(),
        })
    );
    let range_hits_lowest = tx(
        1,
        &[1],
        vec![
            put(Table::Row, b"d", Expect::Absent, ordinary(1, b"")),
            put(Table::Row, b"c", Expect::Absent, ordinary(1, b"")),
            drop_range(Table::Row, b"b", b"e"),
        ],
    );
    assert_eq!(
        model.write(&[range_hits_lowest], Save::Disk),
        Err(StoreError::TwiceInOne {
            table: Table::Row,
            key: b"c".to_vec(),
        })
    );
    // Boundary `to` is exclusive and same key in another tx of the same group is allowed.
    let group_ok = [
        tx(
            1,
            &[1],
            vec![
                drop_range(Table::Row, b"a", b"c"),
                put(Table::Row, b"c", Expect::Absent, ordinary(1, b"edge")),
            ],
        ),
        tx(
            2,
            &[1],
            vec![put(
                Table::Row,
                b"c",
                Expect::At(Lsn(1)),
                ordinary(2, b"updated"),
            )],
        ),
    ];
    assert_eq!(model.write(&group_ok, Save::Disk), Ok(()));
}

#[test]
fn versioned_store_bad_value_rules() {
    let mut model = VersionedStore::new();
    let past_len8 = [0_u8; 8];
    let past_b8_2 = [0, 0, 0, 0, 0, 0, 0, 0, 2];
    let past_b8_3 = [0, 0, 0, 0, 0, 0, 0, 0, 3];

    let bad_values = [
        (Table::Row, b"a".as_slice(), ordinary(0, b"")),
        (Table::Row, b"a", ordinary(2, b"")),
        (Table::Row, b"a", value(Kind::Ordinary, 1, Some(0), b"")),
        (Table::Row, b"a", value(Kind::Ordinary, 1, Some(2), b"")),
        (Table::Unique, b"u", value(Kind::Absent, 1, None, b"")),
        (Table::Row, b"r", value(Kind::Absent, 1, None, b"x")),
        (
            Table::Past,
            past_b8_3.as_slice(),
            value(Kind::Absent, 1, None, b""),
        ),
        (
            Table::Past,
            past_len8.as_slice(),
            value(Kind::Absent, 1, None, b"x"),
        ),
        (
            Table::Past,
            past_b8_2.as_slice(),
            value(Kind::Absent, 1, None, b"x"),
        ),
        (Table::Meta, b"m", value(Kind::Inherited, 1, None, b"x")),
        (Table::PastOrder, b"p", value(Kind::Added, 1, None, b"x")),
    ];
    for (table, key, bad_val) in bad_values {
        // BadValue comes before Replaced.
        let bad = tx(1, &[1], vec![put(table, key, Expect::At(Lsn(9)), bad_val)]);
        assert_eq!(
            model.write(&[bad], Save::Disk),
            Err(StoreError::BadValue {
                table,
                key: key.to_vec(),
            })
        );
    }

    // Valid values across all kinds, plus older == tx.lsn.
    let ok = tx(
        1,
        &[1],
        vec![
            put(
                Table::Unique,
                b"u",
                Expect::Absent,
                value(Kind::Absent, 1, Some(1), b"row1"),
            ),
            put(
                Table::Row,
                b"r",
                Expect::Absent,
                value(Kind::Absent, 1, None, b""),
            ),
            put(
                Table::Past,
                &past_b8_3,
                Expect::Absent,
                value(Kind::Absent, 1, None, b"hidden"),
            ),
            put(
                Table::Past,
                &past_len8,
                Expect::Absent,
                value(Kind::Absent, 1, None, b""),
            ),
            put(
                Table::Past,
                &past_b8_2,
                Expect::Absent,
                value(Kind::Absent, 1, None, b""),
            ),
            put(
                Table::Meta,
                b"m",
                Expect::Absent,
                value(Kind::Inherited, 1, None, b""),
            ),
            put(
                Table::PastOrder,
                b"p",
                Expect::Absent,
                value(Kind::Added, 1, None, b""),
            ),
        ],
    );
    assert_eq!(model.write(&[ok], Save::Disk), Ok(()));
}

#[test]
fn versioned_store_replaced_and_atomicity() {
    let mut model = VersionedStore::new();
    let seed_absent = tx(
        1,
        &[1],
        vec![put(
            Table::Row,
            b"r",
            Expect::Absent,
            value(Kind::Absent, 1, None, b""),
        )],
    );
    assert_eq!(model.write(&[seed_absent], Save::Disk), Ok(()));

    // Replaced checks (including Expect::Absent against Kind::Absent).
    let absent_hits = tx(
        2,
        &[1],
        vec![put(Table::Row, b"r", Expect::Absent, ordinary(2, b"x"))],
    );
    assert_eq!(
        model.write(&[absent_hits], Save::Disk),
        Err(StoreError::Replaced {
            table: Table::Row,
            key: b"r".to_vec(),
            there: Some(Lsn(1)),
        })
    );
    let at_missing = tx(
        2,
        &[1],
        vec![delete(Table::Row, b"none", Expect::At(Lsn(1)))],
    );
    assert_eq!(
        model.write(&[at_missing], Save::Disk),
        Err(StoreError::Replaced {
            table: Table::Row,
            key: b"none".to_vec(),
            there: None,
        })
    );
    let at_wrong = tx(2, &[1], vec![delete(Table::Row, b"r", Expect::At(Lsn(2)))]);
    assert_eq!(
        model.write(&[at_wrong], Save::Disk),
        Err(StoreError::Replaced {
            table: Table::Row,
            key: b"r".to_vec(),
            there: Some(Lsn(1)),
        })
    );

    // Atomicity when tx 2 fails in a 2-tx group with DropRange in tx 1.
    let failing_group = [
        tx(
            2,
            &[1],
            vec![
                drop_range(Table::Row, b"a", b"m"),
                put(Table::Row, b"new", Expect::Absent, ordinary(2, b"temp")),
            ],
        ),
        tx(
            3,
            &[1],
            vec![delete(Table::Row, b"missing", Expect::At(Lsn(1)))],
        ),
    ];
    assert_eq!(
        model.write(&failing_group, Save::Disk),
        Err(StoreError::Replaced {
            table: Table::Row,
            key: b"missing".to_vec(),
            there: None,
        })
    );
    assert_eq!(
        (model.newest(), model.min_flushed(), model.next()),
        (Lsn(1), Lsn(1), Lsn(2))
    );
    assert_eq!(model.get_at(Lsn(2), Table::Row, b"new"), None);

    // Expect::At matching Kind::Absent and Expect::Any succeed.
    let ok_expect = tx(
        2,
        &[1],
        vec![
            put(
                Table::Row,
                b"r",
                Expect::At(Lsn(1)),
                ordinary(2, b"replaced"),
            ),
            delete(Table::Row, b"never", Expect::Any),
        ],
    );
    assert_eq!(model.write(&[ok_expect], Save::Disk), Ok(()));
    assert_eq!(
        model.get_at(Lsn(2), Table::Row, b"r"),
        Some(&ordinary(2, b"replaced"))
    );
    assert_eq!(
        model.get_at(Lsn(1), Table::Row, b"r"),
        Some(&value(Kind::Absent, 1, None, b""))
    );
}

#[test]
fn versioned_store_snapshots_and_scans() {
    let mut model = VersionedStore::new();
    let g1 = [tx(
        1,
        &[1],
        vec![
            put(Table::Row, b"a", Expect::Absent, ordinary(1, b"a1")),
            put(Table::Row, b"b", Expect::Absent, ordinary(1, b"b1")),
            put(Table::Row, b"c", Expect::Absent, ordinary(1, b"c1")),
        ],
    )];
    assert_eq!(model.write(&g1, Save::Disk), Ok(()));
    assert_eq!(model.skip_to(Lsn(5)), Ok(()));
    let g5 = [tx(
        5,
        &[1],
        vec![
            put(Table::Row, b"b", Expect::At(Lsn(1)), ordinary(5, b"b5")),
            delete(Table::Row, b"c", Expect::At(Lsn(1))),
            put(Table::Row, b"d", Expect::Absent, ordinary(5, b"d5")),
        ],
    )];
    assert_eq!(model.write(&g5, Save::Soon), Ok(()));
    let g6 = [tx(6, &[1], vec![drop_range(Table::Row, b"a", b"d")])];
    assert_eq!(model.write(&g6, Save::Soon), Ok(()));

    // Querying skipped LSN 3 sees snapshot 1 unchanged.
    assert_eq!(
        model.get_at(Lsn(3), Table::Row, b"b"),
        Some(&ordinary(1, b"b1"))
    );
    assert_eq!(model.get_at(Lsn(3), Table::Row, b"d"), None);
    assert_eq!(
        model.get_at(Lsn(5), Table::Row, b"b"),
        Some(&ordinary(5, b"b5"))
    );
    assert_eq!(model.get_at(Lsn(5), Table::Row, b"c"), None);
    assert_eq!(model.get_at(Lsn(99), Table::Row, b"a"), None);
    assert_eq!(
        model.get_at(Lsn(99), Table::Row, b"d"),
        Some(&ordinary(5, b"d5"))
    );
    assert_eq!(model.get_at(Lsn(99), Table::Once, b"d"), None);

    // Forward, backward, exclusive `to`, open `to`, and empty ranges.
    assert_eq!(
        model.scan_at(Lsn(3), Table::Row, b"a", Some(b"c"), false),
        vec![
            (b"a".to_vec(), ordinary(1, b"a1")),
            (b"b".to_vec(), ordinary(1, b"b1")),
        ]
    );
    assert_eq!(
        model.scan_at(Lsn(3), Table::Row, b"a", Some(b"c"), true),
        vec![
            (b"b".to_vec(), ordinary(1, b"b1")),
            (b"a".to_vec(), ordinary(1, b"a1")),
        ]
    );
    assert_eq!(
        model.scan_at(Lsn(5), Table::Row, b"b", None, false),
        vec![
            (b"b".to_vec(), ordinary(5, b"b5")),
            (b"d".to_vec(), ordinary(5, b"d5")),
        ]
    );
    assert_eq!(
        model.scan_at(Lsn(5), Table::Row, b"b", None, true),
        vec![
            (b"d".to_vec(), ordinary(5, b"d5")),
            (b"b".to_vec(), ordinary(5, b"b5")),
        ]
    );
    assert_eq!(
        model.scan_at(Lsn(3), Table::Row, b"c", Some(b"c"), false),
        vec![]
    );
    assert_eq!(
        model.scan_at(Lsn(3), Table::Row, b"d", Some(b"a"), false),
        vec![]
    );
    assert_eq!(model.scan_at(Lsn(3), Table::Once, b"", None, false), vec![]);
}

#[test]
fn drive_store_quick_200_seeds_on_memory() {
    for seed in 0..200_u64 {
        let mut harness = SimHarness::memory_only();
        drive_store(seed, StoreDriveConfig::QUICK, &mut harness);
    }
}

#[test]
fn drive_store_accepts_config_variations_and_deep_seed() {
    let mut h1 = SimHarness::memory_only();
    drive_store(
        1,
        StoreDriveConfig {
            steps: 60,
            max_group_len: 1,
            max_changes_per_tx: 3,
            key_pool: 16,
            pinned_views: 0,
            inject_bad_groups: false,
            reopen: false,
            replay_crash_at: None,
        },
        &mut h1,
    );
    let mut h2 = SimHarness::with(Quirks::default(), Fault::None);
    drive_store(7, StoreDriveConfig::DEEP, &mut h2);
    let state = h2.lock();
    assert!(state.clean_reopens > 0);
    assert!(state.crash_reopens > 0);
}

#[test]
fn drive_store_accepts_simulated_reopens_and_legal_file_store_quirks() {
    let mut total_clean = 0;
    let mut total_crash = 0;
    for seed in 0..40_u64 {
        let mut harness = SimHarness::with(Quirks::ALL, Fault::None);
        drive_store(
            seed,
            StoreDriveConfig {
                steps: 120,
                ..StoreDriveConfig::QUICK
            },
            &mut harness,
        );
        let state = harness.lock();
        total_clean += state.clean_reopens;
        total_crash += state.crash_reopens;
    }
    assert!(total_clean > 0);
    assert!(total_crash > 0);
}

#[test]
fn drive_store_replays_exact_crash_lsn_and_prints_trace_on_panic() {
    let cfg = StoreDriveConfig {
        steps: 160,
        ..StoreDriveConfig::QUICK
    };
    let mut replay_seed = None;
    let mut replay_target = None;
    for seed in 0..32_u64 {
        let mut harness = SimHarness::with(Quirks::default(), Fault::None);
        drive_store(seed, cfg, &mut harness);
        let state = harness.lock();
        if state.chosen_crash_lsns.len() >= 2 {
            replay_seed = Some(seed);
            replay_target = Some(state.chosen_crash_lsns[0]);
            break;
        }
    }
    let seed = replay_seed.expect("expected a seed with at least two crash reopens");
    let target = replay_target.expect("expected a recorded crash LSN");

    let replay_cfg = StoreDriveConfig {
        replay_crash_at: Some(target),
        ..cfg
    };
    let mut replay = SimHarness::with(Quirks::default(), Fault::None);
    drive_store(seed, replay_cfg, &mut replay);
    {
        let state = replay.lock();
        assert_eq!(state.forced_args[0], Some(target));
        assert!(state.forced_args[1..].iter().all(Option::is_none));
        assert_eq!(state.chosen_crash_lsns[0], target);
    }

    // Verify panic message after a crash contains seed, step, and replay_crash_at trace.
    let mut found = false;
    for s in 0..64_u64 {
        let harness = SimHarness::with(Quirks::default(), Fault::CrashUnflushed);
        let state_ref = Arc::clone(&harness.state);
        let mut h = harness;
        let res = catch_unwind(AssertUnwindSafe(|| drive_store(s, cfg, &mut h)));
        if let Err(payload) = res {
            let crashed_at = state_ref
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .chosen_crash_lsns
                .clone();
            if let Some(first_lsn) = crashed_at.first() {
                let msg = if let Some(m) = payload.downcast_ref::<&str>() {
                    (*m).to_owned()
                } else if let Some(m) = payload.downcast_ref::<String>() {
                    m.clone()
                } else {
                    panic!("panic payload was not a string")
                };
                assert!(msg.contains("seed"), "missing seed in panic: {msg}");
                assert!(
                    msg.contains(&s.to_string()),
                    "missing seed value {s} in panic: {msg}"
                );
                assert!(msg.contains("step"), "missing step in panic: {msg}");
                assert!(
                    msg.contains("replay_crash_at"),
                    "missing replay_crash_at in panic: {msg}"
                );
                assert!(
                    msg.contains(&first_lsn.0.to_string()),
                    "missing crash LSN {} in panic: {msg}",
                    first_lsn.0
                );
                found = true;
                break;
            }
        }
    }
    assert!(found, "expected a crash-trace panic across seeds 0..64");
}

#[test]
fn drive_store_catches_broken_get_and_scan() {
    let cfg = StoreDriveConfig {
        steps: 120,
        ..StoreDriveConfig::QUICK
    };
    let cases = [
        ("get returns none", Fault::GetReturnsNone),
        ("get returns modified value", Fault::GetReturnsModified),
        ("scan skips first key", Fault::ScanSkipFirst),
        ("scan skips last key", Fault::ScanSkipLast),
        ("scan reverses backward order", Fault::ScanReverseBackward),
        ("scan ignores break", Fault::ScanIgnoreBreak),
        ("scan treats to as inclusive", Fault::ScanInclusiveTo),
    ];
    for (label, fault) in cases {
        drive_until_panic(label, cfg, |_| SimHarness::with(Quirks::default(), fault));
    }
}

#[test]
fn drive_store_catches_broken_views_atomicity_precedence_and_flush() {
    let cfg = StoreDriveConfig {
        steps: 160,
        max_group_len: 4,
        ..StoreDriveConfig::QUICK
    };
    let cases = [
        ("mutable pinned view", Fault::MutablePinnedView),
        ("partial group on tx 2 failure", Fault::PartialGroup),
        ("wrong error precedence", Fault::BadErrorPrecedence),
        ("drop range soon not flushed", Fault::DropRangeNoFlush),
        ("flushed moves backwards", Fault::FlushedMovesBack),
        ("trim below previous", Fault::TrimBelowPrev),
        ("trim above before", Fault::TrimAboveBefore),
        (
            "trim above flushed plus one",
            Fault::TrimAboveFlushedPlusOne,
        ),
    ];
    for (label, fault) in cases {
        drive_until_panic(label, cfg, |_| SimHarness::with(Quirks::default(), fault));
    }
}

#[test]
fn drive_store_catches_broken_logs_and_reopens() {
    let cfg = StoreDriveConfig {
        steps: 180,
        max_group_len: 4,
        ..StoreDriveConfig::QUICK
    };
    let cases = [
        ("log_of leaks other tenant", Fault::LogOfLeaksOtherTenant),
        ("lazy Trimmed on iterator next", Fault::LazyTrimmed),
        ("forgets Trimmed error", Fault::ForgetTrimmedError),
        ("reopen_clean loses soon write", Fault::CleanLosesSoon),
        ("reopen_clean bad next", Fault::CleanBadNext),
        ("reopen_clean unflushed", Fault::CleanUnflushed),
        ("reopen_clean IO error", Fault::CleanIoError),
        ("reopen_crash loses flushed", Fault::CrashLosesFlushed),
        ("reopen_crash mid group", Fault::CrashMidGroup),
        ("reopen_crash unflushed", Fault::CrashUnflushed),
        ("reopen_crash IO error", Fault::CrashIoError),
    ];
    for (label, fault) in cases {
        drive_until_panic(label, cfg, |_| SimHarness::with(Quirks::default(), fault));
    }

    // Confirm assert_panics returns a panic message mentioning seed on CleanIoError.
    let mut found_msg = None;
    for seed in 0..64_u64 {
        let mut h = SimHarness::with(Quirks::default(), Fault::CleanIoError);
        if catch_unwind(AssertUnwindSafe(|| drive_store(seed, cfg, &mut h))).is_err() {
            let mut h2 = SimHarness::with(Quirks::default(), Fault::CleanIoError);
            found_msg = Some(assert_panics("clean IO error", || {
                drive_store(seed, cfg, &mut h2);
            }));
            break;
        }
    }
    let msg = found_msg.expect("expected CleanIoError panic across seeds 0..64");
    assert!(msg.contains("seed"), "missing seed in panic: {msg}");
}
