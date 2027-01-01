//! Round 1 review and mutant regression tests for `lotaki_test::model`.

use lotaki_store::{
    Change, Kind, Log, Logged, Lsn, Memory, Save, Store, StoreError, Table, Transaction, Value,
    View,
};
use lotaki_test::model::{StoreDriveConfig, StoreHarness, drive_store};
use std::collections::BTreeMap;
use std::ops::{Bound, ControlFlow};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const RESERVED: [u8; 8] = [0xFF; 8];
const MAX_KEY: usize = 4_096;

type LiveTrees = Arc<Mutex<BTreeMap<Table, BTreeMap<Vec<u8>, Value>>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    ViewLsnZeroEmpty,
    ViewLsnFrozenAtFirst,
    ViewLsnCorruptedOnPinned,
    MutablePinnedView,
    CrashOldestOneWithTrimmedErr,
    CleanOldestOneWithTrimmedErr,
    CrashOldestEqGoneWithTrimmedErr,
    CleanOldestEqGoneWithTrimmedErr,
    CrashOldestAboveOld,
    CrashNewestAboveOld,
    ScanFromEqToReturnsEntry,
    ScanIgnoresToBetweenKeys,
    ScanIgnoresToAboveAllKeys,
    FlushErr,
    TrimInStepErr,
    TrimInReopenErr,
    ViewInViewsErr,
    ViewInWriteErr,
    GetErr,
    ScanErr,
    LogItemErr,
    EmptyKeyPut,
    EmptyKeyDelete,
    EmptyKeyRangeFrom,
    EmptyKeyRangeTo,
    KeyTooLongTo,
    ReservedTo,
    FromReservedBeforeToTooLong,
    EmptyRecords,
    BadTenantsUnsorted,
    BadTenantsDuplicate,
    BadTenantsMax,
    PastByte8Eq3AbsentEmpty,
    DeleteAfterDropRange,
    EarlyFlushDuringLog,
    EarlyFlushDuringTrim,
    TrimAboveBefore,
    TrimAboveFlushedPlusOne,
    LowerOldestOnCrashReopen,
    LogTrimmedAtOldestMinusOne,
    RejectAnyInvalidGroup,
    ForbidReopen,
}

struct GroupRec {
    txs: Vec<Transaction>,
    end_lsn: Lsn,
}

#[derive(Clone, Copy, Default)]
struct Flags(u8);

impl Flags {
    const NEWEST_BUMP: u8 = 1 << 0;
    const JUST_REOPENED: u8 = 1 << 1;
    const JUST_FAILED_WRITE: u8 = 1 << 2;
    const SAW_EXTRA: u8 = 1 << 3;
    const DECLINE_FIRST_CRASH: u8 = 1 << 4;
    const CAN_REOPEN: u8 = 1 << 5;

    const fn has(self, bit: u8) -> bool {
        (self.0 & bit) != 0
    }

    const fn set(&mut self, bit: u8, on: bool) {
        if on {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }

    fn take(&mut self, bit: u8) -> bool {
        let was = self.has(bit);
        self.set(bit, false);
        was
    }
}

struct MiniState {
    inner: Memory,
    live: LiveTrees,
    groups: Vec<GroupRec>,
    logged: BTreeMap<Lsn, Logged>,
    skips_at: BTreeMap<Lsn, Vec<Lsn>>,
    flushed: Lsn,
    oldest: Lsn,
    gone: Lsn,
    oldest_override: Option<Lsn>,
    frozen_view: Option<Arc<dyn View>>,
    crash_calls: usize,
    call2_flushed: Option<Lsn>,
    forced_seen: Vec<Option<Lsn>>,
    fault: Fault,
    flags: Flags,
}

impl MiniState {
    fn new(fault: Fault, can_reopen: bool) -> Self {
        let mut flags = Flags::default();
        flags.set(Flags::CAN_REOPEN, can_reopen);
        Self {
            inner: Memory::new(),
            live: Arc::new(Mutex::new(BTreeMap::new())),
            groups: Vec::new(),
            logged: BTreeMap::new(),
            skips_at: BTreeMap::new(),
            flushed: Lsn(0),
            oldest: Lsn(1),
            gone: Lsn(0),
            oldest_override: None,
            frozen_view: None,
            crash_calls: 0,
            call2_flushed: None,
            forced_seen: Vec::new(),
            fault,
            flags,
        }
    }

    fn apply_live(&self, group: &[Transaction]) {
        let mut trees = self.live.lock().unwrap_or_else(PoisonError::into_inner);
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

    fn replay(&self, target: Lsn) -> Memory {
        let fresh = Memory::new();
        for group in &self.groups {
            if group.end_lsn > target {
                break;
            }
            if group.txs[0].lsn > fresh.next() {
                fresh.skip_to(group.txs[0].lsn).unwrap();
            }
            fresh.write(&group.txs, Save::Disk).unwrap();
        }
        fresh
    }

    fn silent_flush(&mut self) {
        let newest = self.inner.newest();
        if newest > self.flushed {
            let _ = self.inner.flush();
            self.flushed = newest;
            self.flags.set(Flags::SAW_EXTRA, true);
        }
    }

    fn maybe_override_bad(
        &self,
        group: &[Transaction],
        err: &StoreError,
    ) -> Option<Result<(), StoreError>> {
        let mut expected = self.inner.next();
        for one in group {
            if one.lsn.max(expected).0 >= Lsn::LIMIT || one.lsn != expected {
                return None;
            }
            if let Some(res) = bad_head_override(self.fault, one, err) {
                return Some(res);
            }
            if !head_valid(one) {
                return None;
            }
            if let Some(res) = bad_change_override(self.fault, one, err) {
                return Some(res);
            }
            expected = Lsn(one.lsn.0.saturating_add(1));
        }
        None
    }

    fn read_log(&mut self, after: Lsn, tenant: Option<u64>) -> Result<Log, StoreError> {
        if self.fault == Fault::LogItemErr {
            return Ok(Box::new(std::iter::once(Err(StoreError::Io(
                "iter io".to_owned(),
            )))));
        }
        let eff_oldest = self.oldest_override.unwrap_or(self.oldest);
        let at_minus_one = self.fault == Fault::LogTrimmedAtOldestMinusOne
            && eff_oldest.0 > 1
            && after.0 == eff_oldest.0 - 1;
        if after < self.gone || at_minus_one {
            return Err(StoreError::Trimmed { oldest: eff_oldest });
        }
        let snapshot_flushed = self.flushed;
        if self.fault == Fault::EarlyFlushDuringLog {
            self.silent_flush();
        }
        let items: Vec<Logged> = self
            .logged
            .values()
            .filter(|e| e.lsn > after && e.lsn <= snapshot_flushed)
            .filter(|e| tenant.is_none_or(|t| e.tenants.contains(&t)))
            .cloned()
            .collect();
        Ok(Box::new(items.into_iter().map(Ok)))
    }
}

fn head_valid(one: &Transaction) -> bool {
    let tenants_ok = one.tenants.last().is_some_and(|t| *t != u64::MAX)
        && one.tenants.is_sorted_by(|a, b| a < b);
    let rec_ok = one.records.first().is_some_and(|b| *b != 27);
    tenants_ok && rec_ok
}

fn bad_head_override(
    fault: Fault,
    one: &Transaction,
    err: &StoreError,
) -> Option<Result<(), StoreError>> {
    let tenants = &one.tenants;
    match (fault, err) {
        (Fault::EmptyRecords, StoreError::BadRecords)
            if tenants.last().is_some_and(|t| *t != u64::MAX)
                && tenants.is_sorted_by(|a, b| a < b)
                && one.records.is_empty() =>
        {
            Some(Ok(()))
        }
        (Fault::BadTenantsUnsorted, StoreError::BadTenants)
            if tenants.windows(2).any(|w| w[0] > w[1]) =>
        {
            Some(Ok(()))
        }
        (Fault::BadTenantsDuplicate, StoreError::BadTenants)
            if tenants.windows(2).any(|w| w[0] == w[1]) =>
        {
            Some(Ok(()))
        }
        (Fault::BadTenantsMax, StoreError::BadTenants) if tenants.contains(&u64::MAX) => {
            Some(Ok(()))
        }
        _ => None,
    }
}

fn bad_change_override(
    fault: Fault,
    one: &Transaction,
    err: &StoreError,
) -> Option<Result<(), StoreError>> {
    let mut ranges: Vec<(Table, &[u8], &[u8])> = Vec::new();
    for change in &one.changes {
        match (fault, err, change) {
            (Fault::EmptyKeyPut, StoreError::EmptyKey { .. }, Change::Put { key, .. })
                if key.is_empty() =>
            {
                return Some(Ok(()));
            }
            (Fault::EmptyKeyDelete, StoreError::EmptyKey { .. }, Change::Delete { key, .. })
                if key.is_empty() =>
            {
                return Some(Ok(()));
            }
            (
                Fault::EmptyKeyRangeFrom,
                StoreError::EmptyKey { .. },
                Change::DropRange { from, .. },
            ) if from.is_empty() => return Some(Ok(())),
            (
                Fault::EmptyKeyRangeTo,
                StoreError::EmptyKey { .. },
                Change::DropRange { from, to, .. },
            ) if !from.is_empty() && to.is_empty() => return Some(Ok(())),
            (
                Fault::KeyTooLongTo,
                StoreError::KeyTooLong { .. },
                Change::DropRange { from, to, .. },
            ) if (1..=MAX_KEY).contains(&from.len())
                && from.as_slice() < RESERVED.as_slice()
                && to.len() > MAX_KEY =>
            {
                return Some(Ok(()));
            }
            (
                Fault::ReservedTo,
                StoreError::Reserved { .. },
                Change::DropRange { from, to, .. },
            ) if (1..=MAX_KEY).contains(&from.len())
                && from.as_slice() < RESERVED.as_slice()
                && to.as_slice() > RESERVED.as_slice() =>
            {
                return Some(Ok(()));
            }
            (
                Fault::FromReservedBeforeToTooLong,
                StoreError::Reserved { table },
                Change::DropRange { from, to, .. },
            ) if from.as_slice() >= RESERVED.as_slice() && to.len() > MAX_KEY => {
                return Some(Err(StoreError::KeyTooLong { table: *table }));
            }
            (
                Fault::PastByte8Eq3AbsentEmpty,
                StoreError::BadValue { .. },
                Change::Put {
                    table: Table::Past,
                    key,
                    value,
                    ..
                },
            ) if key.get(8) == Some(&3)
                && value.kind == Kind::Absent
                && value.contents.is_empty() =>
            {
                return Some(Ok(()));
            }
            (
                Fault::DeleteAfterDropRange,
                StoreError::TwiceInOne { .. },
                Change::Delete { table, key, .. },
            ) if ranges
                .iter()
                .any(|(t, f, end)| t == table && (*f..*end).contains(&key.as_slice())) =>
            {
                return Some(Ok(()));
            }
            _ => {}
        }
        if let Change::DropRange { table, from, to } = change
            && from < to
        {
            ranges.push((*table, from, to));
        }
    }
    None
}

struct MiniStore(Arc<Mutex<MiniState>>);

impl MiniStore {
    fn lock(&self) -> MutexGuard<'_, MiniState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Store for MiniStore {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let mut st = self.lock();
        if let Err(err) = st.inner.write(group, save) {
            assert_ne!(
                st.fault,
                Fault::RejectAnyInvalidGroup,
                "invalid group sent with inject_bad_groups=false: {err}"
            );
            st.flags.set(Flags::JUST_FAILED_WRITE, true);
            if let Some(res) = st.maybe_override_bad(group, &err) {
                return res;
            }
            return Err(err);
        }
        st.flags.set(Flags::JUST_FAILED_WRITE, false);
        let Some(last) = group.last() else {
            return Ok(());
        };
        if st.fault == Fault::MutablePinnedView {
            st.apply_live(group);
        }
        st.groups.push(GroupRec {
            txs: group.to_vec(),
            end_lsn: last.lsn,
        });
        for one in group {
            st.logged.insert(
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
        if save == Save::Disk || has_range {
            st.flushed = last.lsn;
        }
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let mut st = self.lock();
        if st.fault == Fault::ViewInViewsErr {
            return Err(StoreError::Io("view io".to_owned()));
        }
        if st.fault == Fault::ViewInWriteErr && st.flags.take(Flags::JUST_FAILED_WRITE) {
            return Err(StoreError::Io("post-write view io".to_owned()));
        }
        if st.fault == Fault::ViewLsnZeroEmpty {
            let empty = Memory::new().view()?;
            return Ok(empty);
        }
        if st.fault == Fault::ViewLsnFrozenAtFirst {
            if let Some(frozen) = &st.frozen_view {
                return Ok(Arc::clone(frozen));
            }
            let view = st.inner.view()?;
            if view.lsn().0 > 0 {
                st.frozen_view = Some(Arc::clone(&view));
            }
            return Ok(view);
        }
        let inner = st.inner.view()?;
        let live = (st.fault == Fault::MutablePinnedView).then(|| Arc::clone(&st.live));
        Ok(Arc::new(MiniView {
            inner,
            state: Arc::clone(&self.0),
            fault: st.fault,
            live,
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        self.lock().read_log(after, None)
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        self.lock().read_log(after, Some(tenant))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let mut st = self.lock();
        if st.fault == Fault::FlushErr {
            return Err(StoreError::Io("flush io".to_owned()));
        }
        let flushed = st.inner.flush()?;
        st.flushed = flushed;
        Ok(flushed)
    }

    fn newest(&self) -> Lsn {
        let st = self.lock();
        let n = st.inner.newest();
        if st.flags.has(Flags::NEWEST_BUMP) {
            Lsn(n.0.saturating_add(1))
        } else {
            n
        }
    }

    fn flushed(&self) -> Lsn {
        self.lock().flushed
    }

    fn next(&self) -> Lsn {
        self.lock().inner.next()
    }

    fn skip_to(&self, next: Lsn) -> Result<(), StoreError> {
        let mut st = self.lock();
        st.inner.skip_to(next)?;
        let newest = st.inner.newest();
        st.skips_at.entry(newest).or_default().push(next);
        Ok(())
    }

    fn trim(&self, before: Lsn) -> Result<Lsn, StoreError> {
        let mut st = self.lock();
        let in_reopen = st.flags.take(Flags::JUST_REOPENED);
        if st.fault == Fault::TrimInReopenErr && in_reopen {
            return Err(StoreError::Io("reopen trim io".to_owned()));
        }
        if st.fault == Fault::TrimInStepErr && !in_reopen {
            return Err(StoreError::Io("step trim io".to_owned()));
        }
        if st.fault == Fault::EarlyFlushDuringTrim {
            st.silent_flush();
        }
        if let Some(ov) = st.oldest_override
            && before == Lsn(0)
        {
            st.oldest = ov;
            st.oldest_override = None;
            return Ok(ov);
        }
        let prev = st.oldest;
        let max_allowed = Lsn(st.flushed.0.saturating_add(1));
        let mut next_oldest = before.min(max_allowed).max(prev);
        match st.fault {
            Fault::TrimAboveBefore => {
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
        st.oldest = next_oldest;
        st.oldest_override = None;
        let kept = st.logged.split_off(&next_oldest);
        let gone = std::mem::replace(&mut st.logged, kept);
        st.gone = gone.into_keys().next_back().unwrap_or(st.gone);
        Ok(next_oldest)
    }
}

struct MiniView {
    inner: Arc<dyn View>,
    state: Arc<Mutex<MiniState>>,
    fault: Fault,
    live: Option<LiveTrees>,
}

impl View for MiniView {
    fn lsn(&self) -> Lsn {
        let created = self.inner.lsn();
        if self.fault == Fault::ViewLsnCorruptedOnPinned {
            let cur = self
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .inner
                .newest();
            if cur > created {
                return Lsn(created.0.saturating_add(1));
            }
        }
        created
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        if self.fault == Fault::GetErr {
            return Err(StoreError::Io("get io".to_owned()));
        }
        if let Some(live) = &self.live {
            let trees = live.lock().unwrap_or_else(PoisonError::into_inner);
            return Ok(trees.get(&table).and_then(|t| t.get(key)).cloned());
        }
        self.inner.get(table, key)
    }

    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        if self.fault == Fault::ScanErr {
            return Err(StoreError::Io("scan io".to_owned()));
        }
        if let Some(live) = &self.live {
            scan_live(live, table, from, to, backwards, each);
            return Ok(());
        }
        match self.fault {
            Fault::ScanFromEqToReturnsEntry => {
                if let Some(end) = to
                    && from == end
                    && let Some(val) = self.inner.get(table, from)?
                {
                    let _ = each(from, &val);
                    return Ok(());
                }
                self.inner.scan(table, from, to, backwards, each)
            }
            Fault::ScanIgnoresToBetweenKeys => {
                scan_ignore_to_between(&*self.inner, table, from, to, backwards, each)
            }
            Fault::ScanIgnoresToAboveAllKeys => {
                scan_ignore_to_above(&*self.inner, table, from, to, backwards, each)
            }
            _ => self.inner.scan(table, from, to, backwards, each),
        }
    }
}

fn scan_live(
    live: &LiveTrees,
    table: Table,
    from: &[u8],
    to: Option<&[u8]>,
    backwards: bool,
    each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
) {
    if to.is_some_and(|end| from >= end) {
        return;
    }
    let trees = live.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(tree) = trees.get(&table) else {
        return;
    };
    let start = Bound::Included(from);
    let end = to.map_or(Bound::Unbounded, Bound::Excluded);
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
}

fn scan_ignore_to_between(
    inner: &dyn View,
    table: Table,
    from: &[u8],
    to: Option<&[u8]>,
    backwards: bool,
    each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
) -> Result<(), StoreError> {
    if let Some(end) = to
        && from < end
        && inner.get(table, end)?.is_none()
    {
        let mut has_below = false;
        inner.scan(table, from, Some(end), false, &mut |_, _| {
            has_below = true;
            ControlFlow::Break(())
        })?;
        let mut has_above = false;
        inner.scan(table, end, None, false, &mut |_, _| {
            has_above = true;
            ControlFlow::Break(())
        })?;
        if has_below && has_above {
            return inner.scan(table, from, None, backwards, each);
        }
    }
    inner.scan(table, from, to, backwards, each)
}

fn scan_ignore_to_above(
    inner: &dyn View,
    table: Table,
    from: &[u8],
    to: Option<&[u8]>,
    backwards: bool,
    each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
) -> Result<(), StoreError> {
    if let Some(end) = to
        && from < end
    {
        let mut has_below = false;
        inner.scan(table, from, Some(end), false, &mut |_, _| {
            has_below = true;
            ControlFlow::Break(())
        })?;
        let mut has_at_or_above = false;
        inner.scan(table, end, None, false, &mut |_, _| {
            has_at_or_above = true;
            ControlFlow::Break(())
        })?;
        if has_below && !has_at_or_above {
            let sentinel = Value {
                kind: Kind::Ordinary,
                lsn: Lsn(1),
                older: None,
                contents: vec![0xEE],
            };
            let _ = each(end, &sentinel);
            return Ok(());
        }
    }
    inner.scan(table, from, to, backwards, each)
}

struct MiniHarness {
    state: Arc<Mutex<MiniState>>,
}

impl MiniHarness {
    fn new(fault: Fault) -> Self {
        Self {
            state: Arc::new(Mutex::new(MiniState::new(fault, true))),
        }
    }

    fn no_reopen(fault: Fault) -> Self {
        Self {
            state: Arc::new(Mutex::new(MiniState::new(fault, false))),
        }
    }

    fn lock(&self) -> MutexGuard<'_, MiniState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn apply_oldest_fault(st: &mut MiniState, is_crash: bool) {
        match (st.fault, is_crash) {
            (Fault::CrashOldestOneWithTrimmedErr, true)
            | (Fault::CleanOldestOneWithTrimmedErr, false)
                if st.gone.0 >= 1 =>
            {
                st.oldest_override = Some(Lsn(1));
            }
            (Fault::CrashOldestEqGoneWithTrimmedErr, true)
            | (Fault::CleanOldestEqGoneWithTrimmedErr, false)
                if st.gone.0 >= 1 =>
            {
                st.oldest_override = Some(st.gone);
            }
            (Fault::CrashOldestAboveOld, true) => {
                st.oldest_override = Some(Lsn(st.oldest.0.saturating_add(1)));
            }
            (Fault::LowerOldestOnCrashReopen, true)
                if st.gone.0 > 0 && st.oldest.0 > st.gone.0.saturating_add(1) =>
            {
                st.oldest = Lsn(st.gone.0 + 1);
                st.flags.set(Flags::SAW_EXTRA, true);
            }
            _ => {}
        }
    }
}

impl StoreHarness for MiniHarness {
    fn current(&self) -> Arc<dyn Store> {
        Arc::new(MiniStore(Arc::clone(&self.state)))
    }

    fn reopen_clean(&mut self) -> Result<bool, StoreError> {
        let mut st = self.lock();
        assert_ne!(
            st.fault,
            Fault::ForbidReopen,
            "reopen_clean called with reopen=false"
        );
        if !st.flags.has(Flags::CAN_REOPEN) {
            return Ok(false);
        }
        let newest = st.inner.newest();
        st.flushed = st.inner.flush()?;
        let fresh = st.replay(newest);
        let next = st
            .skips_at
            .get(&newest)
            .and_then(|l| l.last().copied())
            .unwrap_or(Lsn(newest.0.saturating_add(1)));
        if next > fresh.next() {
            fresh.skip_to(next).unwrap();
        }
        st.inner = fresh;
        st.flags.set(Flags::JUST_REOPENED, true);
        Self::apply_oldest_fault(&mut st, false);
        Ok(true)
    }

    fn reopen_crash(
        &mut self,
        cut_ticket: u64,
        forced_newest: Option<Lsn>,
    ) -> Result<bool, StoreError> {
        let mut st = self.lock();
        assert_ne!(
            st.fault,
            Fault::ForbidReopen,
            "reopen_crash called with reopen=false"
        );
        if !st.flags.has(Flags::CAN_REOPEN) {
            return Ok(false);
        }
        st.forced_seen.push(forced_newest);
        st.crash_calls += 1;
        if st.flags.has(Flags::DECLINE_FIRST_CRASH) && st.crash_calls == 1 {
            return Ok(false);
        }
        if st.crash_calls == 2 && st.call2_flushed.is_none() {
            st.call2_flushed = Some(st.flushed);
        }
        let old_flushed = st.flushed;
        let old_newest = st.inner.newest();
        let mut candidates = vec![old_flushed];
        for g in &st.groups {
            if g.end_lsn > old_flushed && g.end_lsn <= old_newest {
                candidates.push(g.end_lsn);
            }
        }
        let target = if let Some(forced) = forced_newest {
            forced
        } else {
            let idx = usize::try_from(cut_ticket % (candidates.len() as u64))
                .expect("index bounded by candidates.len()");
            candidates[idx]
        };
        let fresh = st.replay(target);
        let next = st
            .skips_at
            .get(&target)
            .and_then(|l| l.last().copied())
            .unwrap_or(Lsn(target.0.saturating_add(1)));
        if next > fresh.next() {
            fresh.skip_to(next).unwrap();
        }
        st.groups.retain(|g| g.end_lsn <= target);
        st.logged.retain(|&lsn, _| lsn <= target);
        st.skips_at.retain(|&at, _| at <= target);
        st.inner = fresh;
        st.flushed = target;
        let bump = st.fault == Fault::CrashNewestAboveOld;
        st.flags.set(Flags::NEWEST_BUMP, bump);
        st.flags.set(Flags::JUST_REOPENED, true);
        Self::apply_oldest_fault(&mut st, true);
        Ok(true)
    }
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(m) = payload.downcast_ref::<&str>() {
        (*m).to_owned()
    } else if let Some(m) = payload.downcast_ref::<String>() {
        m.clone()
    } else {
        panic!("panic payload was not a string")
    }
}

fn expect_panic_containing(label: &str, cfg: StoreDriveConfig, fault: Fault, want: &str) {
    let mut last_msg = None;
    for seed in 0..32_u64 {
        let mut harness = MiniHarness::new(fault);
        if let Err(payload) =
            catch_unwind(AssertUnwindSafe(|| drive_store(seed, cfg, &mut harness)))
        {
            let msg = panic_text(payload.as_ref());
            if msg.contains(want) {
                return;
            }
            last_msg = Some((seed, msg));
        }
    }
    panic!("{label}: no seed in 0..32 panicked containing {want:?} (last={last_msg:?})");
}

fn expect_io_panic_with_trace(label: &str, cfg: StoreDriveConfig, fault: Fault) {
    for seed in 0..32_u64 {
        let mut harness = MiniHarness::new(fault);
        if let Err(payload) =
            catch_unwind(AssertUnwindSafe(|| drive_store(seed, cfg, &mut harness)))
        {
            let msg = panic_text(payload.as_ref());
            let seed_tag = format!("seed={seed}");
            assert!(
                msg.contains(&seed_tag),
                "{label}: missing {seed_tag}: {msg}"
            );
            assert!(msg.contains("step="), "{label}: missing step=: {msg}");
            assert!(
                msg.contains("replay_crash_at="),
                "{label}: missing replay_crash_at=: {msg}"
            );
            assert!(msg.contains("trace="), "{label}: missing trace=: {msg}");
            return;
        }
    }
    panic!("{label}: no seed in 0..32 panicked");
}

#[test]
fn s1_view_lsn_and_pinned_views_checked() {
    let cfg = StoreDriveConfig {
        steps: 120,
        ..StoreDriveConfig::QUICK
    };
    let no_reopen = StoreDriveConfig {
        reopen: false,
        ..cfg
    };
    expect_panic_containing("ViewLsnZeroEmpty", cfg, Fault::ViewLsnZeroEmpty, "view lsn");
    expect_panic_containing(
        "ViewLsnFrozenAtFirst",
        cfg,
        Fault::ViewLsnFrozenAtFirst,
        "view lsn",
    );
    expect_panic_containing(
        "ViewLsnCorruptedOnPinned",
        no_reopen,
        Fault::ViewLsnCorruptedOnPinned,
        "view lsn",
    );
    let mut hit = false;
    for seed in 0..32_u64 {
        let mut h = MiniHarness::no_reopen(Fault::MutablePinnedView);
        if catch_unwind(AssertUnwindSafe(|| drive_store(seed, no_reopen, &mut h))).is_err() {
            hit = true;
            break;
        }
    }
    assert!(hit, "MutablePinnedView with reopen=false did not panic");
}

#[test]
fn m1_reopen_oldest_and_newest_bounds_checked() {
    let cfg = StoreDriveConfig {
        steps: 200,
        max_group_len: 4,
        ..StoreDriveConfig::QUICK
    };
    for (label, fault, want) in [
        (
            "CrashOldestOneWithTrimmedErr",
            Fault::CrashOldestOneWithTrimmedErr,
            "reopen oldest",
        ),
        (
            "CleanOldestOneWithTrimmedErr",
            Fault::CleanOldestOneWithTrimmedErr,
            "reopen oldest",
        ),
        (
            "CrashOldestEqGoneWithTrimmedErr",
            Fault::CrashOldestEqGoneWithTrimmedErr,
            "reopen oldest",
        ),
        (
            "CleanOldestEqGoneWithTrimmedErr",
            Fault::CleanOldestEqGoneWithTrimmedErr,
            "reopen oldest",
        ),
        (
            "CrashOldestAboveOld",
            Fault::CrashOldestAboveOld,
            "reopen oldest",
        ),
        (
            "CrashNewestAboveOld",
            Fault::CrashNewestAboveOld,
            "crash newest",
        ),
    ] {
        expect_panic_containing(label, cfg, fault, want);
    }
}

#[test]
fn m2_scan_edge_cases_checked() {
    let cfg = StoreDriveConfig {
        steps: 200,
        max_group_len: 4,
        ..StoreDriveConfig::QUICK
    };
    for (label, fault) in [
        ("ScanFromEqToReturnsEntry", Fault::ScanFromEqToReturnsEntry),
        ("ScanIgnoresToBetweenKeys", Fault::ScanIgnoresToBetweenKeys),
        (
            "ScanIgnoresToAboveAllKeys",
            Fault::ScanIgnoresToAboveAllKeys,
        ),
    ] {
        expect_panic_containing(label, cfg, fault, "scan");
    }
}

#[test]
fn m3_fallible_calls_include_seed_step_and_trace() {
    let cfg = StoreDriveConfig {
        steps: 200,
        max_group_len: 4,
        ..StoreDriveConfig::QUICK
    };
    for (label, fault) in [
        ("FlushErr", Fault::FlushErr),
        ("TrimInStepErr", Fault::TrimInStepErr),
        ("TrimInReopenErr", Fault::TrimInReopenErr),
        ("ViewInViewsErr", Fault::ViewInViewsErr),
        ("ViewInWriteErr", Fault::ViewInWriteErr),
        ("GetErr", Fault::GetErr),
        ("ScanErr", Fault::ScanErr),
        ("LogItemErr", Fault::LogItemErr),
    ] {
        expect_io_panic_with_trace(label, cfg, fault);
    }
}

#[test]
fn m5_gen_bad_covers_all_validation_rules() {
    let cfg = StoreDriveConfig {
        steps: 240,
        max_group_len: 4,
        ..StoreDriveConfig::QUICK
    };
    for (label, fault) in [
        ("EmptyKeyPut", Fault::EmptyKeyPut),
        ("EmptyKeyDelete", Fault::EmptyKeyDelete),
        ("EmptyKeyRangeFrom", Fault::EmptyKeyRangeFrom),
        ("EmptyKeyRangeTo", Fault::EmptyKeyRangeTo),
        ("KeyTooLongTo", Fault::KeyTooLongTo),
        ("ReservedTo", Fault::ReservedTo),
        (
            "FromReservedBeforeToTooLong",
            Fault::FromReservedBeforeToTooLong,
        ),
        ("EmptyRecords", Fault::EmptyRecords),
        ("BadTenantsUnsorted", Fault::BadTenantsUnsorted),
        ("BadTenantsDuplicate", Fault::BadTenantsDuplicate),
        ("BadTenantsMax", Fault::BadTenantsMax),
        ("PastByte8Eq3AbsentEmpty", Fault::PastByte8Eq3AbsentEmpty),
        ("DeleteAfterDropRange", Fault::DeleteAfterDropRange),
    ] {
        let mut caught = false;
        for seed in 0..32_u64 {
            let mut h = MiniHarness::new(fault);
            if catch_unwind(AssertUnwindSafe(|| drive_store(seed, cfg, &mut h))).is_err() {
                caught = true;
                break;
            }
        }
        assert!(
            caught,
            "{label}: none of seeds 0..32 caused drive_store to panic"
        );
    }
}

#[test]
fn l1_replay_crash_at_kept_until_reopen_crash_returns_true() {
    let cfg = StoreDriveConfig {
        steps: 200,
        max_group_len: 4,
        ..StoreDriveConfig::QUICK
    };
    let mut picked = None;
    for seed in 0..32_u64 {
        let mut probe = MiniHarness::new(Fault::None);
        probe.lock().flags.set(Flags::DECLINE_FIRST_CRASH, true);
        drive_store(seed, cfg, &mut probe);
        let st = probe.lock();
        if st.forced_seen.len() >= 3
            && let Some(target) = st.call2_flushed
        {
            picked = Some((seed, target));
            break;
        }
    }
    let (seed, target) = picked.expect("expected a seed with >= 3 crash calls");
    let mut harness = MiniHarness::new(Fault::None);
    harness.lock().flags.set(Flags::DECLINE_FIRST_CRASH, true);
    let replay_cfg = StoreDriveConfig {
        replay_crash_at: Some(target),
        ..cfg
    };
    drive_store(seed, replay_cfg, &mut harness);
    let st = harness.lock();
    assert!(st.forced_seen.len() >= 3);
    assert_eq!(st.forced_seen[0], Some(target));
    assert_eq!(st.forced_seen[1], Some(target));
    assert!(st.forced_seen[2..].iter().all(Option::is_none));
}

#[test]
fn l2_silent_early_flushes_during_log_and_trim_are_accepted() {
    let cfg = StoreDriveConfig {
        steps: 120,
        ..StoreDriveConfig::QUICK
    };
    for (label, fault) in [
        ("EarlyFlushDuringLog", Fault::EarlyFlushDuringLog),
        ("EarlyFlushDuringTrim", Fault::EarlyFlushDuringTrim),
    ] {
        let mut saw_extra = false;
        for seed in 0..40_u64 {
            let mut h = MiniHarness::new(fault);
            drive_store(seed, cfg, &mut h);
            saw_extra |= h.lock().flags.has(Flags::SAW_EXTRA);
        }
        assert!(
            saw_extra,
            "{label}: early flush never fired across 40 seeds"
        );
    }
}

#[test]
fn l3_and_mutant_regression_checks() {
    let no_reopen = StoreDriveConfig {
        steps: 160,
        reopen: false,
        ..StoreDriveConfig::QUICK
    };
    expect_panic_containing("TrimAboveBefore", no_reopen, Fault::TrimAboveBefore, "trim");
    expect_panic_containing(
        "TrimAboveFlushedPlusOne",
        no_reopen,
        Fault::TrimAboveFlushedPlusOne,
        "trim",
    );
    expect_panic_containing(
        "LogTrimmedAtOldestMinusOne",
        no_reopen,
        Fault::LogTrimmedAtOldestMinusOne,
        "bad err",
    );

    let crash_cfg = StoreDriveConfig {
        steps: 160,
        ..StoreDriveConfig::QUICK
    };
    let mut saw_lower_crash = false;
    for seed in 0..40_u64 {
        let mut h = MiniHarness::new(Fault::LowerOldestOnCrashReopen);
        drive_store(seed, crash_cfg, &mut h);
        saw_lower_crash |= h.lock().flags.has(Flags::SAW_EXTRA);
    }
    assert!(
        saw_lower_crash,
        "LowerOldestOnCrashReopen never lowered oldest across 40 seeds"
    );

    let no_bad = StoreDriveConfig {
        steps: 100,
        inject_bad_groups: false,
        ..StoreDriveConfig::QUICK
    };
    for seed in 0..20_u64 {
        let mut h = MiniHarness::new(Fault::RejectAnyInvalidGroup);
        drive_store(seed, no_bad, &mut h);
    }

    let forbid_reopen = StoreDriveConfig {
        steps: 100,
        reopen: false,
        ..StoreDriveConfig::QUICK
    };
    for seed in 0..20_u64 {
        let mut h = MiniHarness::new(Fault::ForbidReopen);
        drive_store(seed, forbid_reopen, &mut h);
    }
}
