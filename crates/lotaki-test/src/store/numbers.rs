//! `newest`, `flushed` and `next`, and what raises them: promises 14 to 16.

use super::reading::{drop_range, everything, put, transaction, value};
use lotaki_store::{Change, Lsn, Save, Store, StoreError, Table, Transaction};
use std::sync::Arc;

/// A transaction of tenant 1 that puts one row, under its own number.
fn row(lsn: u64) -> Transaction {
    let change = put(Table::Row, &lsn.to_be_bytes(), value(lsn, b"row"));
    transaction(lsn, &[1], vec![change])
}

/// `newest` and `flushed` are transactions that were written, and `next` comes after them.
pub fn promise_14(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let is = |newest, flushed: &[u64], next| {
        assert_eq!(
            store.newest(),
            Lsn(newest),
            "newest isn't the last transaction"
        );
        assert!(
            flushed.contains(&store.flushed().0),
            "flushed isn't a transaction that it can be"
        );
        assert_eq!(store.next(), Lsn(next), "next isn't the one after it");
    };
    is(0, &[0], 1);
    store.write(&[row(1)], Save::Disk).unwrap();
    is(1, &[1], 2);
    store.write(&[row(2), row(3)], Save::Soon).unwrap();
    is(3, &[1, 2, 3], 4);
    store.skip_to(Lsn(10)).unwrap();
    is(3, &[1, 2, 3], 10);
    store.flush().unwrap();
    is(3, &[3], 10);
    store.write(&[row(10)], Save::Soon).unwrap();
    is(10, &[3, 10], 11);
    store.flush().unwrap();
    is(10, &[10], 11);
}

/// `skip_to` raises `next`, never lowers it, and does nothing else.
pub fn promise_15(open: &dyn Fn() -> Arc<dyn Store>) {
    const LAST: u64 = Lsn::LIMIT - 1;
    let too_high = [Lsn::LIMIT, Lsn::LIMIT + 1, u64::MAX];
    let store = open();
    let rest = || {
        let log: Vec<_> = store.log(Lsn(0)).unwrap().collect();
        let view = store.view().unwrap();
        (
            store.newest(),
            store.flushed(),
            log,
            view.lsn(),
            everything(&*view),
        )
    };
    let skip = |to, answer: Result<(), StoreError>, next| {
        let before = rest();
        assert_eq!(store.skip_to(Lsn(to)), answer, "what skip_to answers");
        assert_eq!(store.next(), Lsn(next), "next after skip_to");
        assert_eq!(rest(), before, "skip_to changes something else");
    };
    let backwards = |next| Err(StoreError::Backwards { next: Lsn(next) });

    // Before raising anything, 0 is backwards and the limit is too high.
    skip(0, backwards(1), 1);
    for high in too_high {
        skip(high, Err(StoreError::TooHigh), 1);
    }

    // First in an empty store, then after a transaction, and then up to the end.
    for (to, after) in [(5, 6), (20, 21), (LAST, Lsn::LIMIT)] {
        skip(to, Ok(()), to);
        skip(to, Ok(()), to);
        for lower in [to - 1, 1, 0] {
            skip(lower, backwards(to), to);
        }
        for high in too_high {
            skip(high, Err(StoreError::TooHigh), to);
        }
        let early = store.write(&[row(to - 1)], Save::Disk);
        assert_eq!(
            early,
            Err(StoreError::OutOfOrder { next: Lsn(to) }),
            "a skipped number"
        );
        assert_eq!(
            store.write(&[row(to)], Save::Disk),
            Ok(()),
            "the number it was raised to"
        );
        assert_eq!(
            store.next(),
            Lsn(after),
            "next after the number it was raised to"
        );
    }
    // Now `next` is the limit, and nothing goes any more.
    for high in too_high {
        skip(high, Err(StoreError::TooHigh), Lsn::LIMIT);
    }
    skip(LAST, backwards(Lsn::LIMIT), Lsn::LIMIT);
    for lsn in [1, LAST, Lsn::LIMIT] {
        let answer = store.write(&[row(lsn)], Save::Disk);
        assert_eq!(
            answer,
            Err(StoreError::TooHigh),
            "a write when no number is left"
        );
    }
    assert_eq!(
        store.write(&[], Save::Disk),
        Ok(()),
        "an empty group when no number is left"
    );
}

/// `Disk`, `flush` and a range bring `flushed` up to `newest`. `Soon` may leave it behind.
pub fn promise_16(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let all = |newest, why| {
        assert_eq!(
            store.flushed(),
            Lsn(newest),
            "flushed is behind after {why}"
        );
    };
    let flush = |newest| {
        assert_eq!(store.flush(), Ok(Lsn(newest)), "what flush gives");
        all(newest, "flush");
    };
    let soon = |group: &[Transaction]| {
        let before = store.flushed();
        store.write(group, Save::Soon).unwrap();
        assert!(store.flushed() >= before, "flushed goes down after Soon");
    };
    let range = |lsn, from: &[u8], to: &[u8]| -> Transaction {
        let changes: Vec<Change> = vec![drop_range(Table::Row, from, to)];
        transaction(lsn, &[1], changes)
    };
    flush(0);
    store.write(&[row(1)], Save::Disk).unwrap();
    all(1, "Disk");
    soon(&[row(2), row(3)]);
    flush(3);
    flush(3);
    soon(&[row(4)]);
    store.write(&[row(5), row(6)], Save::Disk).unwrap();
    all(6, "Disk");
    soon(&[row(7)]);
    soon(&[range(8, &[0], &[1]), row(9)]);
    all(9, "a range");
    // It counts too if it drops nothing.
    soon(&[row(10), range(11, &[1], &[0])]);
    all(11, "a range");
}
