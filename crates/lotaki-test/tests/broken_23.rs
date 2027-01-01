//! Broken-store tests proving `promise_23` catches every defect.

use lotaki_store::{
    Change, Expect, Kind, Log, Logged, Lsn, Save, Store, StoreError, Table, Transaction, Value,
    View,
};
use lotaki_test::store::{FailureHarness, FailurePoint, promise_23};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

const RESERVED: [u8; 8] = [0xFF; 8];
const FRAME_HEADER_BYTES: usize = 56;

type Rows = BTreeMap<(Table, Vec<u8>), Value>;

#[derive(Clone)]
struct Inner {
    rows: Rows,
    log: Vec<Logged>,
    newest: Lsn,
    flushed: Lsn,
    next: Lsn,
    oldest: Lsn,
    stopped: Option<String>,
    pending_fail: Option<FailurePoint>,
    max_group_bytes: usize,
}

struct RefStore {
    fault: &'static str,
    inner: Mutex<Inner>,
}

impl RefStore {
    fn new(fault: &'static str, max_group_bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            fault,
            inner: Mutex::new(Inner {
                rows: Rows::new(),
                log: Vec::new(),
                newest: Lsn(0),
                flushed: Lsn(0),
                next: Lsn(1),
                oldest: Lsn(1),
                stopped: None,
                pending_fail: None,
                max_group_bytes,
            }),
        })
    }

    fn harness(fault: &'static str) -> FailureHarness {
        let store = Self::new(fault, usize::MAX);
        let fail_store = Arc::clone(&store);
        FailureHarness {
            store,
            fail_next: Box::new(move |point| {
                fail_store.lock().pending_fail = Some(point);
            }),
            with_small_limit: Box::new(move |limit| Self::new(fault, limit)),
        }
    }

    fn is(&self, name: &str) -> bool {
        self.fault == name
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stop_err(state: &Inner) -> Option<StoreError> {
        state.stopped.clone().map(StoreError::Stopped)
    }

    fn take_fail(state: &mut Inner, want: FailurePoint) -> bool {
        if state.pending_fail == Some(want) {
            state.pending_fail = None;
            true
        } else {
            false
        }
    }

    fn check_group(
        &self,
        state: &Inner,
        group: &[Transaction],
        frame_bytes: usize,
    ) -> Result<Rows, StoreError> {
        if self.is("too_big_before_p10") && frame_bytes > state.max_group_bytes {
            return Err(StoreError::TooBig);
        }
        let mut rows = state.rows.clone();
        let mut expected = state.next;
        for tx in group {
            if tx.lsn.0 >= Lsn::LIMIT || expected.0 >= Lsn::LIMIT {
                return Err(StoreError::TooHigh);
            }
            if tx.lsn != expected {
                return Err(StoreError::OutOfOrder { next: expected });
            }
            let tenants_ok = !tx.tenants.is_empty()
                && tx.tenants.windows(2).all(|w| w[0] < w[1])
                && !tx.tenants.contains(&u64::MAX);
            if !tenants_ok {
                return Err(StoreError::BadTenants);
            }
            if tx.records.is_empty() || tx.records[0] == 27 {
                return Err(StoreError::BadRecords);
            }
            let mut seen = BTreeSet::new();
            for change in &tx.changes {
                if self.is("too_big_before_changes") && frame_bytes > state.max_group_bytes {
                    return Err(StoreError::TooBig);
                }
                if self.is("too_big_before_drop_range_p10")
                    && matches!(change, Change::DropRange { .. })
                    && frame_bytes > state.max_group_bytes
                {
                    return Err(StoreError::TooBig);
                }
                check_change(&mut rows, &mut seen, tx.lsn, change)?;
            }
            expected = Lsn(expected.0 + 1);
        }
        Ok(rows)
    }

    fn check_frame_size(&self, state: &mut Inner, group: &[Transaction]) -> Result<(), StoreError> {
        let size: usize = if self.is("too_big_only_first_tx") {
            group
                .first()
                .map_or(0, |tx| FRAME_HEADER_BYTES + tx.records.len())
        } else {
            group
                .iter()
                .map(|tx| {
                    let hdr = if self.is("too_big_ignores_header") {
                        0
                    } else {
                        FRAME_HEADER_BYTES
                    };
                    hdr + tx.records.len()
                })
                .sum()
        };
        if self.is("too_big_allowed") {
            return Ok(());
        }
        if size > state.max_group_bytes {
            if self.is("too_big_stops_store") {
                state.stopped = Some("too big".to_owned());
            }
            if self.is("too_big_mutates_next") {
                state.next = Lsn(state.next.0 + 1);
            }
            return Err(StoreError::TooBig);
        }
        Ok(())
    }

    fn handle_write_failure(
        &self,
        state: &mut Inner,
        save: Save,
        use_drop: bool,
    ) -> Result<(), StoreError> {
        let is_write = Self::take_fail(state, FailurePoint::LogWrite);
        if !is_write {
            return Ok(());
        }
        let tag = match (save, use_drop) {
            (Save::Soon, false) => "soon_log_write",
            (Save::Disk, false) => "disk_log_write",
            (Save::Soon, true) => "soon_drop_log_write",
            (Save::Disk, true) => "disk_drop_log_write",
        };
        if self.is(&format!("{tag}_ok")) {
            return Ok(());
        }
        if self.is(&format!("{tag}_io")) {
            state.stopped = Some("io".to_owned());
            return Err(StoreError::Io("io".to_owned()));
        }
        if !self.is(&format!("{tag}_no_stop")) {
            state.stopped = Some("log write".to_owned());
        }
        Err(StoreError::MaybeSaved("log write".to_owned()))
    }

    fn check_stopped_write(
        &self,
        state: &mut Inner,
        group: &[Transaction],
        save: Save,
    ) -> Result<bool, StoreError> {
        let Some(err) = Self::stop_err(state) else {
            return Ok(false);
        };
        let skip_stop = (self.is("stopped_empty_soon") && group.is_empty() && save == Save::Soon)
            || (self.is("stopped_empty_disk") && group.is_empty() && save == Save::Disk)
            || (self.is("stopped_valid_soon") && !group.is_empty() && save == Save::Soon)
            || (self.is("stopped_valid_disk") && !group.is_empty() && save == Save::Disk);
        let run_p10_first = self.is("stopped_checks_too_high")
            || self.is("stopped_checks_out_of_order")
            || self.is("stopped_checks_bad_tenants")
            || self.is("stopped_checks_bad_records")
            || self.is("stopped_checks_empty_key");
        if skip_stop {
            return Ok(false);
        }
        if !run_p10_first {
            if self.is("stopped_write_mutates") {
                state.next = Lsn(state.next.0 + 1);
            }
            return Err(err);
        }
        let is_target = match group.first() {
            Some(tx) if self.is("stopped_checks_too_high") => tx.lsn.0 >= Lsn::LIMIT,
            Some(tx) if self.is("stopped_checks_out_of_order") => tx.lsn != state.next,
            Some(tx) if self.is("stopped_checks_bad_tenants") => tx.tenants.is_empty(),
            Some(tx) if self.is("stopped_checks_bad_records") => tx.records.is_empty(),
            Some(tx) if self.is("stopped_checks_empty_key") => matches!(
                tx.changes.first(),
                Some(Change::Put { key, .. }) if key.is_empty()
            ),
            _ => false,
        };
        if is_target {
            let _ = self.check_group(state, group, 0)?;
        }
        Err(err)
    }

    fn apply_write_failure(&self, state: &mut Inner, group: &[Transaction], next_rows: Rows) {
        if self.is("fail_mutates_view") {
            state.rows = next_rows;
        }
        if self.is("fail_mutates_newest") {
            state.newest = group.last().unwrap().lsn;
        }
        if self.is("fail_mutates_flushed") {
            state.flushed = group.last().unwrap().lsn;
        }
        if self.is("fail_mutates_next") {
            state.next = Lsn(group.last().unwrap().lsn.0 + 1);
        }
        if self.is("fail_mutates_log") || self.is("fail_mutates_log_of") {
            for tx in group {
                state.log.push(Logged {
                    lsn: tx.lsn,
                    tenants: tx.tenants.clone(),
                    records: tx.records.clone(),
                });
            }
        }
    }

    fn apply_after_visible_write(&self, state: &mut Inner) -> Result<(), StoreError> {
        if !self.is("write_after_visible_no_stop") {
            state.stopped = Some("after visible".to_owned());
        }
        if self.is("write_after_visible_err") {
            return Err(StoreError::MaybeSaved("after visible".to_owned()));
        }
        if self.is("write_after_visible_not_flushed") {
            state.flushed = Lsn(2);
        }
        if self.is("write_after_visible_drops_c") {
            state.rows.remove(&(Table::Row, b"c".to_vec()));
        }
        if self.is("write_after_visible_corrupts_a") {
            state.rows.insert(
                (Table::Row, b"a".to_vec()),
                Value {
                    kind: Kind::Ordinary,
                    lsn: Lsn(1),
                    older: None,
                    contents: b"CORRUPTED".to_vec(),
                },
            );
        }
        if self.is("write_after_visible_drops_log") {
            state.log.pop();
        }
        if self.is("write_after_visible_corrupts_log")
            && let Some(last) = state.log.last_mut()
        {
            last.records.push(0xFF);
        }
        if self.is("write_after_visible_bad_newest") {
            state.newest = Lsn(2);
        }
        if self.is("write_after_visible_bad_next") {
            state.next = Lsn(3);
        }
        Ok(())
    }

    fn handle_sync_failure(
        &self,
        state: &mut Inner,
        save: Save,
        use_drop: bool,
    ) -> Result<(), StoreError> {
        let is_sync = Self::take_fail(state, FailurePoint::LogSync);
        if !is_sync {
            return Ok(());
        }
        let tag = if use_drop {
            if save == Save::Soon {
                "soon_drop_log_sync"
            } else {
                "disk_drop_log_sync"
            }
        } else {
            "disk_log_sync"
        };
        if self.is(&format!("{tag}_ok")) {
            return Ok(());
        }
        if !self.is(&format!("{tag}_no_stop")) {
            state.stopped = Some("log sync".to_owned());
        }
        Err(StoreError::MaybeSaved("log sync".to_owned()))
    }
}

fn check_key(table: Table, key: &[u8]) -> Result<(), StoreError> {
    if key.is_empty() {
        return Err(StoreError::EmptyKey { table });
    }
    if key.len() > 4096 {
        return Err(StoreError::KeyTooLong { table });
    }
    if key >= RESERVED.as_slice() {
        return Err(StoreError::Reserved { table });
    }
    Ok(())
}

fn check_expect(rows: &Rows, table: Table, key: &[u8], expect: Expect) -> Result<(), StoreError> {
    let there = rows.get(&(table, key.to_vec())).map(|v| v.lsn);
    let ok = match expect {
        Expect::Any => true,
        Expect::Absent => there.is_none(),
        Expect::At(lsn) => there == Some(lsn),
    };
    if ok {
        Ok(())
    } else {
        Err(StoreError::Replaced {
            table,
            key: key.to_vec(),
            there,
        })
    }
}

fn check_value(table: Table, key: &[u8], lsn: Lsn, val: &Value) -> Result<(), StoreError> {
    let names_row = table == Table::Unique || (table == Table::Past && key.get(8) == Some(&3));
    let contents_ok = match val.kind {
        Kind::Ordinary => true,
        Kind::Absent => val.contents.is_empty() != names_row,
        Kind::Inherited | Kind::Added => val.contents.is_empty(),
    };
    let lsn_ok = |x: Lsn| x >= Lsn(1) && x <= lsn;
    if contents_ok && lsn_ok(val.lsn) && val.older.is_none_or(lsn_ok) {
        Ok(())
    } else {
        Err(StoreError::BadValue {
            table,
            key: key.to_vec(),
        })
    }
}

fn check_change(
    rows: &mut Rows,
    seen: &mut BTreeSet<(Table, Vec<u8>)>,
    lsn: Lsn,
    change: &Change,
) -> Result<(), StoreError> {
    match change {
        Change::Put {
            table,
            key,
            expect,
            value,
        } => {
            check_key(*table, key)?;
            if !seen.insert((*table, key.clone())) {
                return Err(StoreError::TwiceInOne {
                    table: *table,
                    key: key.clone(),
                });
            }
            check_value(*table, key, lsn, value)?;
            check_expect(rows, *table, key, *expect)?;
            rows.insert((*table, key.clone()), value.clone());
        }
        Change::Delete { table, key, expect } => {
            check_key(*table, key)?;
            if !seen.insert((*table, key.clone())) {
                return Err(StoreError::TwiceInOne {
                    table: *table,
                    key: key.clone(),
                });
            }
            check_expect(rows, *table, key, *expect)?;
            rows.remove(&(*table, key.clone()));
        }
        Change::DropRange { table, from, to } => {
            check_key(*table, from)?;
            if to.is_empty() {
                return Err(StoreError::EmptyKey { table: *table });
            }
            if to.len() > 4096 {
                return Err(StoreError::KeyTooLong { table: *table });
            }
            if to.as_slice() > RESERVED.as_slice() {
                return Err(StoreError::Reserved { table: *table });
            }
            rows.retain(|(t, k), _| t != table || k < from || k >= to);
        }
    }
    Ok(())
}

struct SnapshotView {
    lsn: Lsn,
    rows: Rows,
    corrupt_get: Option<&'static [u8]>,
}

impl View for SnapshotView {
    fn lsn(&self) -> Lsn {
        self.lsn
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        if self.corrupt_get == Some(key) {
            return Ok(Some(Value {
                kind: Kind::Ordinary,
                lsn: Lsn(1),
                older: None,
                contents: b"bad".to_vec(),
            }));
        }
        Ok(self.rows.get(&(table, key.to_vec())).cloned())
    }

    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        let items: Vec<_> = self
            .rows
            .iter()
            .filter(|((t, k), _)| {
                *t == table && k.as_slice() >= from && to.is_none_or(|end| k.as_slice() < end)
            })
            .collect();
        let iter: Box<dyn Iterator<Item = _>> = if backwards {
            Box::new(items.into_iter().rev())
        } else {
            Box::new(items.into_iter())
        };
        for ((_, k), v) in iter {
            if each(k, v).is_break() {
                break;
            }
        }
        Ok(())
    }
}

impl Store for RefStore {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let mut state = self.lock();
        let _ = self.check_stopped_write(&mut state, group, save)?;
        if group.is_empty() {
            return Ok(());
        }
        let frame_bytes: usize = group
            .iter()
            .map(|tx| FRAME_HEADER_BYTES + tx.records.len())
            .sum();
        let next_rows = self.check_group(&state, group, frame_bytes)?;
        self.check_frame_size(&mut state, group)?;

        let use_drop = group
            .iter()
            .flat_map(|tx| &tx.changes)
            .any(|c| matches!(c, Change::DropRange { .. }));
        let must_flush = save == Save::Disk || (use_drop && !self.is("soon_drop_skips_sync"));

        if let Err(err) = self.handle_write_failure(&mut state, save, use_drop) {
            self.apply_write_failure(&mut state, group, next_rows);
            return Err(err);
        }

        if must_flush && let Err(err) = self.handle_sync_failure(&mut state, save, use_drop) {
            if self.is("sync_fail_hides_soon") {
                state.rows.remove(&(Table::Row, b"b".to_vec()));
            }
            return Err(err);
        }

        state.rows = next_rows;
        for tx in group {
            state.log.push(Logged {
                lsn: tx.lsn,
                tenants: tx.tenants.clone(),
                records: tx.records.clone(),
            });
            state.newest = tx.lsn;
            state.next = Lsn(tx.lsn.0 + 1);
        }
        if must_flush {
            state.flushed = state.newest;
            if Self::take_fail(&mut state, FailurePoint::AfterVisible) {
                self.apply_after_visible_write(&mut state)?;
            }
        }
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let state = self.lock();
        let corrupt_get = if state.stopped.is_some() && self.is("stopped_get_a_bad") {
            Some(b"a".as_slice())
        } else if state.stopped.is_some() && self.is("stopped_get_b_bad") {
            Some(b"b".as_slice())
        } else if state.stopped.is_some() && self.is("stopped_get_c_bad") {
            Some(b"c".as_slice())
        } else {
            None
        };
        let lsn = if state.stopped.is_some() && self.is("stopped_view_lsn_bad") {
            Lsn(0)
        } else {
            state.newest
        };
        Ok(Arc::new(SnapshotView {
            lsn,
            rows: state.rows.clone(),
            corrupt_get,
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        let state = self.lock();
        let leak = state.stopped.is_some() && self.is("fail_mutates_log");
        let items: Vec<_> = state
            .log
            .iter()
            .filter(|one| one.lsn > after && (leak || one.lsn <= state.flushed))
            .cloned()
            .map(Ok)
            .collect();
        Ok(Box::new(items.into_iter()))
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        let state = self.lock();
        let leak = state.stopped.is_some() && self.is("fail_mutates_log_of");
        let items: Vec<_> = state
            .log
            .iter()
            .filter(|one| {
                one.lsn > after
                    && (leak || one.lsn <= state.flushed)
                    && one.tenants.contains(&tenant)
                    && !(state.stopped.is_some() && self.is("stopped_log_of_empty"))
            })
            .cloned()
            .map(Ok)
            .collect();
        Ok(Box::new(items.into_iter()))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let mut state = self.lock();
        if let Some(err) = Self::stop_err(&state)
            && !self.is("stopped_flush_ok")
        {
            return Err(err);
        }
        if Self::take_fail(&mut state, FailurePoint::LogWrite) {
            if self.is("flush_log_write_ok") {
                state.flushed = state.newest;
                return Ok(state.flushed);
            }
            if !self.is("flush_log_write_no_stop") {
                state.stopped = Some("flush write".to_owned());
            }
            return Err(StoreError::MaybeSaved("flush write".to_owned()));
        }
        if Self::take_fail(&mut state, FailurePoint::LogSync) {
            if self.is("flush_log_sync_ok") {
                state.flushed = state.newest;
                return Ok(state.flushed);
            }
            if !self.is("flush_log_sync_no_stop") {
                state.stopped = Some("flush sync".to_owned());
            }
            return Err(StoreError::MaybeSaved("flush sync".to_owned()));
        }
        state.flushed = state.newest;
        if Self::take_fail(&mut state, FailurePoint::AfterVisible) {
            if !self.is("flush_after_visible_no_stop") {
                state.stopped = Some("flush after visible".to_owned());
            }
            if self.is("flush_after_visible_err") {
                return Err(StoreError::MaybeSaved("flush after visible".to_owned()));
            }
            if self.is("flush_after_visible_old_ret") {
                return Ok(Lsn(1));
            }
            if self.is("flush_after_visible_not_flushed") {
                state.flushed = Lsn(1);
            }
            if self.is("flush_after_visible_drops_log") {
                state.log.pop();
            }
            if self.is("flush_after_visible_corrupts_a") {
                state.rows.insert(
                    (Table::Row, b"a".to_vec()),
                    Value {
                        kind: Kind::Ordinary,
                        lsn: Lsn(1),
                        older: None,
                        contents: b"CORRUPTED".to_vec(),
                    },
                );
            }
            if self.is("flush_after_visible_corrupts_log")
                && let Some(last) = state.log.last_mut()
            {
                last.records.push(0xFF);
            }
        }
        Ok(state.flushed)
    }

    fn newest(&self) -> Lsn {
        self.lock().newest
    }

    fn flushed(&self) -> Lsn {
        self.lock().flushed
    }

    fn next(&self) -> Lsn {
        self.lock().next
    }

    fn skip_to(&self, next: Lsn) -> Result<(), StoreError> {
        let mut state = self.lock();
        if let Some(err) = Self::stop_err(&state) {
            let skip = (self.is("stopped_skip_0") && next == Lsn(0))
                || (self.is("stopped_skip_100") && next == Lsn(100))
                || (self.is("stopped_skip_limit") && next == Lsn(Lsn::LIMIT));
            if !skip {
                return Err(err);
            }
        }
        if next.0 >= Lsn::LIMIT {
            return Err(StoreError::TooHigh);
        }
        if next < state.next {
            return Err(StoreError::Backwards { next: state.next });
        }
        state.next = next;
        Ok(())
    }

    fn trim(&self, before: Lsn) -> Result<Lsn, StoreError> {
        let mut state = self.lock();
        if let Some(err) = Self::stop_err(&state) {
            let skip = (self.is("stopped_trim_1") && before == Lsn(1))
                || (self.is("stopped_trim_10") && before == Lsn(10));
            if !skip {
                return Err(err);
            }
        }
        let oldest = before.min(Lsn(state.flushed.0 + 1)).max(state.oldest);
        state.log.retain(|one| one.lsn >= oldest);
        state.oldest = oldest;
        Ok(oldest)
    }
}

fn check_caught(fault: &'static str) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        promise_23(&|| RefStore::harness(fault));
    }));
    assert!(
        result.is_err(),
        "promise_23 did not catch broken store fault: {fault}"
    );
}

#[test]
fn right_store_passes_promise_23() {
    promise_23(&|| RefStore::harness(""));
}

#[test]
fn catches_write_and_sync_failures() {
    for fault in [
        "soon_log_write_ok",
        "soon_log_write_io",
        "soon_log_write_no_stop",
        "disk_log_write_ok",
        "disk_log_write_no_stop",
        "disk_log_sync_ok",
        "disk_log_sync_no_stop",
        "soon_drop_log_write_ok",
        "soon_drop_log_write_no_stop",
        "soon_drop_log_sync_ok",
        "soon_drop_log_sync_no_stop",
        "soon_drop_skips_sync",
        "disk_drop_log_write_ok",
        "disk_drop_log_write_no_stop",
        "disk_drop_log_sync_ok",
        "disk_drop_log_sync_no_stop",
        "fail_mutates_view",
        "fail_mutates_newest",
        "fail_mutates_flushed",
        "fail_mutates_next",
        "fail_mutates_log",
        "fail_mutates_log_of",
        "sync_fail_hides_soon",
    ] {
        check_caught(fault);
    }
}

#[test]
fn catches_flush_and_after_visible_failures() {
    for fault in [
        "flush_log_write_ok",
        "flush_log_write_no_stop",
        "flush_log_sync_ok",
        "flush_log_sync_no_stop",
        "flush_after_visible_no_stop",
        "flush_after_visible_err",
        "flush_after_visible_old_ret",
        "flush_after_visible_not_flushed",
        "flush_after_visible_drops_log",
        "flush_after_visible_corrupts_a",
        "flush_after_visible_corrupts_log",
        "write_after_visible_no_stop",
        "write_after_visible_err",
        "write_after_visible_not_flushed",
        "write_after_visible_drops_c",
        "write_after_visible_corrupts_a",
        "write_after_visible_drops_log",
        "write_after_visible_corrupts_log",
        "write_after_visible_bad_newest",
        "write_after_visible_bad_next",
    ] {
        check_caught(fault);
    }
}

#[test]
fn catches_stopped_and_read_regressions() {
    for fault in [
        "stopped_empty_soon",
        "stopped_empty_disk",
        "stopped_valid_soon",
        "stopped_valid_disk",
        "stopped_checks_too_high",
        "stopped_checks_out_of_order",
        "stopped_checks_bad_tenants",
        "stopped_checks_bad_records",
        "stopped_checks_empty_key",
        "stopped_write_mutates",
        "stopped_flush_ok",
        "stopped_skip_0",
        "stopped_skip_100",
        "stopped_skip_limit",
        "stopped_trim_1",
        "stopped_trim_10",
        "stopped_get_a_bad",
        "stopped_get_b_bad",
        "stopped_get_c_bad",
        "stopped_view_lsn_bad",
        "stopped_log_of_empty",
    ] {
        check_caught(fault);
    }
}

#[test]
fn catches_small_limit_regressions() {
    for fault in [
        "too_big_before_p10",
        "too_big_before_changes",
        "too_big_before_drop_range_p10",
        "too_big_ignores_header",
        "too_big_only_first_tx",
        "too_big_allowed",
        "too_big_stops_store",
        "too_big_mutates_next",
    ] {
        check_caught(fault);
    }
}
