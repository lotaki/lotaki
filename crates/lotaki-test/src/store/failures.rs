//! Checks for promise 23: what happens when a write or flush fails on disk.

use super::helpers::{
    Shown, drop_range, put, put_value, refuses, shown, transaction, transaction_of, value,
};
use lotaki_store::{Expect, Kind, Logged, Lsn, Save, Store, StoreError, Table, Transaction, Value};
use std::{fmt::Debug, sync::Arc};

/// Tenant used across promise 23 checks.
const TENANT: u64 = 7;

/// Limit passed to `with_small_limit` (above the 89-byte minimal `Simple` frame).
const SMALL_LIMIT: usize = 128;

/// Which failure `FailureHarness` injects on the next matching operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailurePoint {
    /// Fail the log `write_all_at` during `write` or `flush`.
    LogWrite,
    /// Fail the log `sync_data` during `write` or `flush`.
    LogSync,
    /// Fail a post-visibility step (segment rotation, manifest update, table flush, or `reached` write).
    AfterVisible,
}

/// Gives `promise_23` a store it can fail on demand.
pub struct FailureHarness {
    /// The store under test.
    pub store: Arc<dyn Store>,
    /// Schedules `point` to fail once on the next matching call.
    pub fail_next: Box<dyn Fn(FailurePoint) + Send + Sync>,
    /// Returns a store with a small `max_group_bytes` limit (`promise_23` passes `limit >= 128`,
    /// valid under `LaneOptions::validate()` and above a minimal 89-byte `Simple` transaction).
    pub with_small_limit: Box<dyn Fn(usize) -> Arc<dyn Store> + Send + Sync>,
}

/// Everything observable through read calls on a store.
#[derive(Debug, PartialEq, Eq)]
struct State {
    shown: Shown,
    view_lsn: Lsn,
    get_a: Option<Value>,
    get_b: Option<Value>,
    get_c: Option<Value>,
    log_of: Vec<Logged>,
}

fn snapshot(store: &dyn Store) -> State {
    let view = store.view().unwrap();
    let log_of = store
        .log_of(TENANT, Lsn(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    State {
        shown: shown(store),
        view_lsn: view.lsn(),
        get_a: view.get(Table::Row, b"a").unwrap(),
        get_b: view.get(Table::Row, b"b").unwrap(),
        get_c: view.get(Table::Row, b"c").unwrap(),
        log_of,
    }
}

fn assert_maybe_saved<T: Debug>(res: &Result<T, StoreError>, what: &str) {
    assert!(
        matches!(res, Err(StoreError::MaybeSaved(_))),
        "{what}: expected MaybeSaved, got {res:?}"
    );
}

fn assert_stopped_err<T: Debug>(res: &Result<T, StoreError>, what: &str) {
    assert!(
        matches!(res, Err(StoreError::Stopped(_))),
        "{what}: expected Stopped, got {res:?}"
    );
}

fn assert_stopped(store: &dyn Store, expected: &State, what: &str) {
    let next = expected.shown.next;
    let valid = transaction(next.0, vec![put(Table::Row, b"z")]);
    let bad_high = transaction_of(Lsn::LIMIT, &[], vec![put(Table::Row, b"")]);
    let bad_order = transaction(100, vec![]);
    let bad_tenants = transaction_of(next.0, &[], vec![]);
    let bad_records = Transaction {
        lsn: next,
        tenants: vec![TENANT],
        records: vec![],
        changes: vec![],
    };
    let bad_key = transaction(next.0, vec![put(Table::Row, b"")]);

    for save in [Save::Soon, Save::Disk] {
        assert_stopped_err(&store.write(&[], save), &format!("{what}: empty {save:?}"));
        assert_stopped_err(
            &store.write(std::slice::from_ref(&valid), save),
            &format!("{what}: valid {save:?}"),
        );
    }
    for (label, bad) in [
        ("too high", bad_high),
        ("out of order", bad_order),
        ("bad tenants", bad_tenants),
        ("bad records", bad_records),
        ("empty key", bad_key),
    ] {
        assert_stopped_err(
            &store.write(&[bad], Save::Disk),
            &format!("{what}: {label}"),
        );
    }
    assert_stopped_err(&store.flush(), &format!("{what}: flush"));
    for target in [0, 100, Lsn::LIMIT] {
        assert_stopped_err(
            &store.skip_to(Lsn(target)),
            &format!("{what}: skip_to({target})"),
        );
    }
    for before in [1, 10] {
        assert_stopped_err(&store.trim(Lsn(before)), &format!("{what}: trim({before})"));
    }
    assert_eq!(
        snapshot(store),
        *expected,
        "{what}: reads changed after stop"
    );
}

fn logged(tx: &Transaction) -> Logged {
    Logged {
        lsn: tx.lsn,
        tenants: tx.tenants.clone(),
        records: tx.records.clone(),
    }
}

fn seed_store(
    open: &dyn Fn() -> FailureHarness,
    with_soon: bool,
) -> (FailureHarness, Vec<Transaction>) {
    let harness = open();
    let tx1 = transaction(1, vec![put(Table::Row, b"a")]);
    assert_eq!(
        harness.store.write(std::slice::from_ref(&tx1), Save::Disk),
        Ok(()),
        "seed disk write"
    );
    let mut seeded = vec![tx1];
    if with_soon {
        let tx2 = transaction(2, vec![put(Table::Row, b"b")]);
        assert_eq!(
            harness.store.write(std::slice::from_ref(&tx2), Save::Soon),
            Ok(()),
            "seed soon write"
        );
        seeded.push(tx2);
    }
    (harness, seeded)
}

fn check_soon_log_write(open: &dyn Fn() -> FailureHarness) {
    let (harness, _) = seed_store(open, false);
    let before = snapshot(&*harness.store);
    (harness.fail_next)(FailurePoint::LogWrite);
    let tx2 = transaction(2, vec![put(Table::Row, b"b")]);
    assert_maybe_saved(
        &harness.store.write(&[tx2], Save::Soon),
        "soon write hitting LogWrite",
    );
    assert_eq!(
        snapshot(&*harness.store),
        before,
        "soon write hitting LogWrite changed visible state"
    );
    assert_stopped(&*harness.store, &before, "soon write hitting LogWrite");
}

fn check_write_failure(
    open: &dyn Fn() -> FailureHarness,
    point: FailurePoint,
    save: Save,
    use_drop: bool,
    what: &str,
) {
    let (harness, _) = seed_store(open, true);
    let before = snapshot(&*harness.store);
    (harness.fail_next)(point);
    let change = if use_drop {
        drop_range(Table::Row, b"a", b"b")
    } else {
        put(Table::Row, b"c")
    };
    let tx3 = transaction(3, vec![change]);
    assert_maybe_saved(&harness.store.write(&[tx3], save), what);
    assert_eq!(
        snapshot(&*harness.store),
        before,
        "{what}: changed visible state"
    );
    assert_stopped(&*harness.store, &before, what);
}

fn check_flush_failure(open: &dyn Fn() -> FailureHarness, point: FailurePoint, what: &str) {
    let (harness, _) = seed_store(open, true);
    let before = snapshot(&*harness.store);
    (harness.fail_next)(point);
    assert_maybe_saved(&harness.store.flush(), what);
    assert_eq!(
        snapshot(&*harness.store),
        before,
        "{what}: changed visible state"
    );
    assert_stopped(&*harness.store, &before, what);
}

fn check_flush_after_visible(open: &dyn Fn() -> FailureHarness) {
    let (harness, seeded) = seed_store(open, true);
    let expected_log: Vec<Logged> = seeded.iter().map(logged).collect();
    (harness.fail_next)(FailurePoint::AfterVisible);
    assert_eq!(
        harness.store.flush(),
        Ok(Lsn(2)),
        "flush hitting AfterVisible"
    );
    let after = snapshot(&*harness.store);
    assert_eq!(after.shown.newest, Lsn(2), "flush AfterVisible newest");
    assert_eq!(after.shown.flushed, Lsn(2), "flush AfterVisible flushed");
    assert_eq!(after.shown.next, Lsn(3), "flush AfterVisible next");
    assert_eq!(after.view_lsn, Lsn(2), "flush AfterVisible view lsn");
    assert_eq!(after.shown.log, expected_log, "flush AfterVisible log");
    assert_eq!(after.log_of, expected_log, "flush AfterVisible log_of");
    assert_eq!(
        after.get_a,
        Some(value(Kind::Ordinary, b"a")),
        "flush AfterVisible key a"
    );
    assert_eq!(
        after.get_b,
        Some(value(Kind::Ordinary, b"b")),
        "flush AfterVisible key b"
    );
    assert_stopped(&*harness.store, &after, "flush hitting AfterVisible");
}

fn check_write_after_visible(open: &dyn Fn() -> FailureHarness) {
    let (harness, mut seeded) = seed_store(open, true);
    (harness.fail_next)(FailurePoint::AfterVisible);
    let tx3 = transaction(3, vec![put(Table::Row, b"c")]);
    seeded.push(tx3.clone());
    let expected_log: Vec<Logged> = seeded.iter().map(logged).collect();
    assert_eq!(
        harness.store.write(&[tx3], Save::Disk),
        Ok(()),
        "write hitting AfterVisible"
    );
    let after = snapshot(&*harness.store);
    assert_eq!(after.shown.newest, Lsn(3), "write AfterVisible newest");
    assert_eq!(after.shown.flushed, Lsn(3), "write AfterVisible flushed");
    assert_eq!(after.shown.next, Lsn(4), "write AfterVisible next");
    assert_eq!(after.view_lsn, Lsn(3), "write AfterVisible view lsn");
    assert_eq!(after.shown.log, expected_log, "write AfterVisible log");
    assert_eq!(after.log_of, expected_log, "write AfterVisible log_of");
    assert_eq!(
        after.get_a,
        Some(value(Kind::Ordinary, b"a")),
        "write AfterVisible key a"
    );
    assert_eq!(
        after.get_b,
        Some(value(Kind::Ordinary, b"b")),
        "write AfterVisible key b"
    );
    assert_eq!(
        after.get_c,
        Some(value(Kind::Ordinary, b"c")),
        "write AfterVisible key c"
    );
    assert_stopped(&*harness.store, &after, "write hitting AfterVisible");
}

fn oversized_p10_cases() -> Vec<(&'static str, Vec<Transaction>, StoreError)> {
    let big = [0u8; 256];
    let table = Table::Row;
    let big_val = |k: &[u8]| put_value(table, k, Expect::Any, value(Kind::Ordinary, &big));
    vec![
        (
            "TooHigh",
            vec![transaction(Lsn::LIMIT, vec![big_val(b"a")])],
            StoreError::TooHigh,
        ),
        (
            "OutOfOrder",
            vec![transaction(3, vec![big_val(b"a")])],
            StoreError::OutOfOrder { next: Lsn(2) },
        ),
        (
            "BadTenants",
            vec![transaction_of(2, &[], vec![big_val(b"a")])],
            StoreError::BadTenants,
        ),
        (
            "BadRecords",
            vec![Transaction {
                lsn: Lsn(2),
                tenants: vec![TENANT],
                records: vec![27; 256],
                changes: vec![],
            }],
            StoreError::BadRecords,
        ),
        (
            "EmptyKey",
            vec![transaction(2, vec![big_val(b"")])],
            StoreError::EmptyKey { table },
        ),
        (
            "KeyTooLong",
            vec![transaction(2, vec![put(table, &[0u8; 4097])])],
            StoreError::KeyTooLong { table },
        ),
        (
            "Reserved",
            vec![transaction(2, vec![big_val(&[0xFF; 8])])],
            StoreError::Reserved { table },
        ),
        (
            "TwiceInOne",
            vec![transaction(2, vec![put(table, b"a"), big_val(b"a")])],
            StoreError::TwiceInOne {
                table,
                key: b"a".to_vec(),
            },
        ),
        (
            "BadValue",
            vec![transaction(
                2,
                vec![put_value(
                    table,
                    b"a",
                    Expect::Any,
                    value(Kind::Added, &big),
                )],
            )],
            StoreError::BadValue {
                table,
                key: b"a".to_vec(),
            },
        ),
        (
            "Replaced",
            vec![transaction(
                2,
                vec![put_value(
                    table,
                    b"a",
                    Expect::At(Lsn(9)),
                    value(Kind::Ordinary, &big),
                )],
            )],
            StoreError::Replaced {
                table,
                key: b"a".to_vec(),
                there: None,
            },
        ),
        (
            "second tx OutOfOrder",
            vec![transaction(2, vec![]), transaction(4, vec![big_val(b"a")])],
            StoreError::OutOfOrder { next: Lsn(3) },
        ),
    ]
    .into_iter()
    .chain(oversized_drop_range_cases())
    .collect()
}

fn oversized_drop_range_cases() -> Vec<(&'static str, Vec<Transaction>, StoreError)> {
    let big = [0u8; 256];
    let table = Table::Row;
    vec![
        (
            "DropRange EmptyKey from",
            vec![transaction(2, vec![drop_range(table, b"", &big)])],
            StoreError::EmptyKey { table },
        ),
        (
            "DropRange KeyTooLong from",
            vec![transaction(2, vec![drop_range(table, &[0u8; 4097], b"z")])],
            StoreError::KeyTooLong { table },
        ),
        (
            "DropRange Reserved from",
            vec![transaction(2, vec![drop_range(table, &[0xFF; 8], &big)])],
            StoreError::Reserved { table },
        ),
        (
            "DropRange EmptyKey to",
            vec![transaction(2, vec![drop_range(table, &big, b"")])],
            StoreError::EmptyKey { table },
        ),
        (
            "DropRange KeyTooLong to",
            vec![transaction(2, vec![drop_range(table, b"a", &[0u8; 4097])])],
            StoreError::KeyTooLong { table },
        ),
        (
            "DropRange Reserved to",
            vec![transaction(
                2,
                vec![drop_range(table, &[0xFE; 256], &[0xFF; 9])],
            )],
            StoreError::Reserved { table },
        ),
    ]
}

fn check_small_limit(open: &dyn Fn() -> FailureHarness) {
    let harness = open();
    let store = (harness.with_small_limit)(SMALL_LIMIT);
    let minimal = transaction(1, vec![]);
    assert_eq!(
        store.write(&[minimal], Save::Disk),
        Ok(()),
        "minimal group under small limit"
    );
    let before = snapshot(&*store);
    let table = Table::Row;

    for (what, group, mistake) in oversized_p10_cases() {
        refuses(&*store, what, &group, &mistake);
    }

    // `records.len()` is 96 (< 128), while the 56-byte frame header brings it to 152 (> 128).
    let mid = [0u8; 32];
    let over = transaction(
        2,
        vec![put_value(
            table,
            b"a",
            Expect::Any,
            value(Kind::Ordinary, &mid),
        )],
    );
    refuses(
        &*store,
        "valid group over max_group_bytes",
        &[over],
        &StoreError::TooBig,
    );
    // Two transactions that each fit alone (56 + 64 = 120 <= 128), while combined (56 + 128 = 184) exceed 128.
    let pair = [
        transaction(2, vec![put(table, b"p")]),
        transaction(3, vec![put(table, b"q")]),
    ];
    refuses(
        &*store,
        "two-tx group over max_group_bytes",
        &pair,
        &StoreError::TooBig,
    );
    assert_eq!(
        snapshot(&*store),
        before,
        "oversized group changed visible state"
    );

    let small = transaction(2, vec![put(table, b"ok")]);
    assert_eq!(
        store.write(&[small], Save::Disk),
        Ok(()),
        "valid small write after TooBig"
    );
    let after = snapshot(&*store);
    assert_eq!(after.shown.newest, Lsn(2), "after TooBig newest");
    assert_eq!(after.shown.flushed, Lsn(2), "after TooBig flushed");
    assert_eq!(after.shown.next, Lsn(3), "after TooBig next");
    assert_eq!(after.shown.keys(table), [b"ok"], "after TooBig row visible");
}

/// Checks every sentence of promise 23 in `docs/briefs/1.2.md`.
/// Panics if any requirement is violated.
pub fn promise_23(open: &dyn Fn() -> FailureHarness) {
    check_soon_log_write(open);
    for (point, save, use_drop, what) in [
        (
            FailurePoint::LogWrite,
            Save::Disk,
            false,
            "disk write hitting LogWrite",
        ),
        (
            FailurePoint::LogSync,
            Save::Disk,
            false,
            "disk write hitting LogSync",
        ),
        (
            FailurePoint::LogWrite,
            Save::Soon,
            true,
            "soon drop_range hitting LogWrite",
        ),
        (
            FailurePoint::LogSync,
            Save::Soon,
            true,
            "soon drop_range hitting LogSync",
        ),
        (
            FailurePoint::LogWrite,
            Save::Disk,
            true,
            "disk drop_range hitting LogWrite",
        ),
        (
            FailurePoint::LogSync,
            Save::Disk,
            true,
            "disk drop_range hitting LogSync",
        ),
    ] {
        check_write_failure(open, point, save, use_drop, what);
    }
    check_flush_failure(open, FailurePoint::LogWrite, "flush hitting LogWrite");
    check_flush_failure(open, FailurePoint::LogSync, "flush hitting LogSync");
    check_flush_after_visible(open);
    check_write_after_visible(open);
    check_small_limit(open);
}
