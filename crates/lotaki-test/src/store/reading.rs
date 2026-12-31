//! Views, scans and several writers at once: promises 11 to 13 and 22. The helpers for 14 to 21 are
//! here too.

use super::records::records;
use lotaki_store::{
    Change, Expect, Kind, Logged, Lsn, Save, Store, StoreError, Table, Transaction, Value, View,
};
use std::{
    ops::ControlFlow,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

/// The first key that belongs to the store. As the end of a range it means everything.
const END: [u8; 8] = [0xFF; 8];

/// In the order in which `Table` has them.
const TABLES: [Table; 11] = [
    Table::Meta,
    Table::Row,
    Table::Unique,
    Table::Index,
    Table::Link,
    Table::Plugin,
    Table::Block,
    Table::Past,
    Table::PastOrder,
    Table::Brought,
    Table::Once,
];

/// Does the work on a thread of its own. If it waits for a lock that nobody gives back, that's a
/// failure after a few seconds.
pub(super) fn in_time(work: impl FnOnce() + Send + 'static) {
    let (working, wait) = mpsc::channel::<()>();
    let worker = thread::spawn(move || {
        // It goes when the work is done, and also when it panics.
        let _working = working;
        work();
    });
    let ended = wait.recv_timeout(Duration::from_secs(5));
    assert_eq!(ended, Err(RecvTimeoutError::Disconnected), "it hangs");
    if let Err(panic) = worker.join() {
        resume_unwind(panic);
    }
}

/// An ordinary value.
pub(super) fn value(lsn: u64, contents: &[u8]) -> Value {
    Value {
        kind: Kind::Ordinary,
        lsn: Lsn(lsn),
        older: None,
        contents: contents.to_vec(),
    }
}

/// Puts a value into a table, whatever is there.
pub(super) fn put(table: Table, key: &[u8], value: Value) -> Change {
    Change::Put {
        table,
        key: key.to_vec(),
        expect: Expect::Any,
        value,
    }
}

/// Drops a range of a table.
pub(super) fn drop_range(table: Table, from: &[u8], to: &[u8]) -> Change {
    Change::DropRange {
        table,
        from: from.to_vec(),
        to: to.to_vec(),
    }
}

/// A transaction with the records that go with its changes.
pub(super) fn transaction(lsn: u64, tenants: &[u64], changes: Vec<Change>) -> Transaction {
    Transaction {
        lsn: Lsn(lsn),
        tenants: tenants.to_vec(),
        records: records(tenants, &changes),
        changes,
    }
}

/// How the log has to give this transaction back.
pub(super) fn logged(transaction: &Transaction) -> Logged {
    Logged {
        lsn: transaction.lsn,
        tenants: transaction.tenants.clone(),
        records: transaction.records.clone(),
    }
}

/// What a scan shows until it's told to end, which is after `most` keys.
fn scan(
    view: &dyn View,
    table: Table,
    (from, to): (&[u8], Option<&[u8]>),
    backwards: bool,
    most: usize,
) -> Vec<(Table, Vec<u8>, Value)> {
    let mut found = Vec::new();
    let each = &mut |key: &[u8], value: &Value| {
        found.push((table, key.to_vec(), value.clone()));
        if found.len() == most {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    view.scan(table, from, to, backwards, each).unwrap();
    found
}

/// All that's in the tables.
pub(super) fn everything(view: &dyn View) -> Vec<(Table, Vec<u8>, Value)> {
    TABLES
        .iter()
        .flat_map(|&table| scan(view, table, (&[], None), false, usize::MAX))
        .collect()
}

/// The view has to show this and nothing else, with `scan` and with `get`.
fn shows(view: &dyn View, lsn: u64, tables: &[(Table, Vec<u8>, Value)], when: &str) {
    assert_eq!(view.lsn(), Lsn(lsn), "the LSN of a view {when}");
    assert_eq!(everything(view), tables, "what a scan shows {when}");
    for (table, key, value) in tables {
        let found = view.get(*table, key).unwrap();
        assert_eq!(found.as_ref(), Some(value), "what get gives {when}");
    }
}

/// A view shows every transaction up to `newest`, as it was written, and it never changes.
pub fn promise_11(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    in_time(move || {
        let empty = store.view().unwrap();
        shows(&*empty, 0, &[], "of an empty store");

        // Each table has another value, so none can stand for another one.
        let with = |kind, older, contents: &[u8]| Value {
            kind,
            older,
            ..value(1, contents)
        };
        let mut tables = vec![
            (Table::Meta, b"k".to_vec(), value(1, b"meta")),
            (Table::Row, b"a".to_vec(), value(1, b"")),
            (Table::Row, b"b".to_vec(), with(Kind::Absent, None, b"")),
            (Table::Row, b"c".to_vec(), value(1, b"row")),
            (
                Table::Unique,
                b"k".to_vec(),
                with(Kind::Absent, None, b"row"),
            ),
            (Table::Index, b"k".to_vec(), with(Kind::Added, None, b"")),
            (Table::Link, b"l".to_vec(), with(Kind::Added, None, b"")),
            (Table::Plugin, b"k".to_vec(), value(1, b"plugin")),
            (
                Table::Block,
                b"k".to_vec(),
                with(Kind::Inherited, None, b""),
            ),
            (
                Table::Past,
                b"12345678\x03".to_vec(),
                with(Kind::Absent, Some(Lsn(1)), b"row"),
            ),
            (
                Table::PastOrder,
                b"k".to_vec(),
                with(Kind::Added, None, b""),
            ),
            (Table::Brought, b"k".to_vec(), value(1, b"brought")),
            (Table::Once, b"k".to_vec(), value(1, b"once")),
        ];
        let first = tables
            .iter()
            .map(|(table, key, value)| put(*table, key, value.clone()));
        let first = transaction(1, &[1], first.collect());
        // In the second one, a value from an earlier transaction and one with an older one.
        tables[1].2 = with(Kind::Ordinary, Some(Lsn(1)), b"moved");
        tables[3].2 = Value {
            lsn: Lsn(2),
            ..tables[1].2.clone()
        };
        let second = [1, 3].map(|at| put(Table::Row, &tables[at].1, tables[at].2.clone()));
        let second = transaction(2, &[1], second.to_vec());
        store.write(&[first], Save::Disk).unwrap();
        store.write(&[second], Save::Soon).unwrap();
        let view = store.view().unwrap();
        shows(&*view, 2, &tables, "after two writes");

        let mut third = vec![
            put(Table::Row, b"a", value(3, b"new")),
            Change::Delete {
                table: Table::Row,
                key: b"b".to_vec(),
                expect: Expect::Any,
            },
            drop_range(Table::Row, b"c", &END),
        ];
        let others = TABLES.iter().filter(|&&table| table != Table::Row);
        third.extend(others.map(|&table| drop_range(table, &[0], &END)));
        store
            .write(&[transaction(3, &[1], third)], Save::Disk)
            .unwrap();
        store.trim(Lsn(4)).unwrap();
        let after = [(Table::Row, b"a".to_vec(), value(3, b"new"))];
        shows(
            &*store.view().unwrap(),
            3,
            &after,
            "after everything else was dropped",
        );
        shows(&*empty, 0, &[], "that was made before anything was written");
        in_time(move || {
            shows(&*view, 2, &tables, "that was made before the drop");
            drop(store);
            shows(&*view, 2, &tables, "whose store is gone");
        });
    });
}

/// `get` and `scan` take any bytes, and a scan ends when it's told to.
pub fn promise_12(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let long = [b'b'; 4097];
    let last = [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0xFF];
    // In the order of their bytes.
    let keys: [&[u8]; 6] = [b"a", b"b", &long[1..], b"c", &END[1..], &last];
    let odd: [&[u8]; 7] = [b"", b"\0", b"aa", &long, &END, &[0xFF; 9], &[0xFF; 16]];
    let changes = keys.iter().map(|key| put(Table::Row, key, value(1, key)));
    store
        .write(&[transaction(1, &[1], changes.collect())], Save::Disk)
        .unwrap();
    let view = store.view().unwrap();

    for key in keys.iter().chain(&odd) {
        let there = keys.contains(key).then(|| value(1, key));
        assert_eq!(
            view.get(Table::Row, key),
            Ok(there),
            "what get gives for any bytes"
        );
    }
    let ends = keys.iter().chain(&odd).map(|key| Some(*key)).chain([None]);
    for (from, to) in ends
        .clone()
        .flatten()
        .flat_map(|from| ends.clone().map(move |to| (from, to)))
    {
        let inside = keys
            .iter()
            .filter(|key| **key >= from && to.is_none_or(|to| **key < to));
        let mut inside: Vec<_> = inside
            .map(|key| (Table::Row, key.to_vec(), value(1, key)))
            .collect();
        for backwards in [false, true] {
            for most in [1, 2, usize::MAX] {
                let found = scan(&*view, Table::Row, (from, to), backwards, most);
                let wanted = &inside[..most.min(inside.len())];
                assert_eq!(found, wanted, "what a scan shows between any bytes");
            }
            inside.reverse();
        }
    }
    // Every other table keeps reserved keys out of `get` and unbounded scans too.
    let reserved: [&[u8]; 3] = [&END, &[0xFF; 9], &[0xFF; 16]];
    for table in TABLES.into_iter().filter(|&table| table != Table::Row) {
        for key in reserved {
            assert_eq!(
                view.get(table, key),
                Ok(None),
                "what get gives for reserved bytes"
            );
        }
        for backwards in [false, true] {
            let found = scan(&*view, table, (b"", None), backwards, usize::MAX);
            assert!(found.is_empty(), "what a scan shows for reserved bytes");
        }
    }
}

/// `each` may panic, and it may use the store and the view.
pub fn promise_13(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    in_time(move || {
        let changes = [b"a", b"b"].map(|key| put(Table::Row, key, value(1, key)));
        store
            .write(&[transaction(1, &[1], changes.to_vec())], Save::Disk)
            .unwrap();
        let view = store.view().unwrap();
        for backwards in [false, true] {
            // This panics without printing anything. Whether it gets here isn't promised.
            let _ = catch_unwind(AssertUnwindSafe(|| {
                let each = &mut |_: &[u8], _: &Value| resume_unwind(Box::new(()));
                view.scan(Table::Row, &[], None, backwards, each)
            }));
            work(&*store, &*view);

            let mut seen = 0;
            let each = &mut |_: &[u8], _: &Value| {
                work(&*store, &*view);
                seen += 1;
                ControlFlow::Continue(())
            };
            view.scan(Table::Row, &[], None, backwards, each).unwrap();
            assert_eq!(
                seen, 2,
                "a scan doesn't show what the view has while somebody writes"
            );
        }
    });
}

/// Everything that a store and an older view can do.
fn work(store: &dyn Store, view: &dyn View) {
    let next = store.next();
    store.skip_to(Lsn(next.0 + 1)).unwrap();
    let lsn = store.next();
    let new = transaction(
        lsn.0,
        &[1],
        vec![put(Table::Row, b"c", value(lsn.0, b"new"))],
    );
    store.write(std::slice::from_ref(&new), Save::Soon).unwrap();
    assert_eq!(
        store.flush(),
        Ok(lsn),
        "what flush gives after or inside a scan"
    );
    assert_eq!(
        (store.newest(), store.flushed()),
        (lsn, lsn),
        "the numbers after or inside a scan"
    );
    store.trim(lsn).unwrap();
    for log in [store.log(next), store.log_of(1, next)] {
        let last = log.unwrap().last();
        assert_eq!(
            last,
            Some(Ok(logged(&new))),
            "the log after or inside a scan"
        );
    }
    let found = store.view().unwrap().get(Table::Row, b"c");
    assert_eq!(
        found,
        Ok(Some(value(lsn.0, b"new"))),
        "a new view after or inside a scan"
    );
    let old = scan(view, Table::Row, (b"a", None), false, usize::MAX);
    let old: Vec<_> = old.into_iter().map(|(_, key, _)| key).collect();
    assert_eq!(old, [b"a", b"b"], "the old view after or inside a scan");
}

/// Several threads write. Each group goes in whole or not at all, and nothing is lost.
pub fn promise_22(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    in_time(move || {
        let writers = [1, 2, 3, 4].map(|tenant| {
            let store = Arc::clone(&store);
            thread::spawn(move || {
                (0..8)
                    .flat_map(|turn| insist(&*store, tenant, turn))
                    .collect()
            })
        });
        let mut written: Vec<Transaction> = Vec::new();
        for writer in writers {
            let its: Vec<Transaction> = writer.join().unwrap_or_else(|panic| resume_unwind(panic));
            written.extend(its);
        }
        written.sort_by_key(|transaction| transaction.lsn);
        let lsns: Vec<u64> = written
            .iter()
            .map(|transaction| transaction.lsn.0)
            .collect();
        assert_eq!(
            lsns,
            (1..=64).collect::<Vec<_>>(),
            "every LSN is there once"
        );

        store.flush().unwrap();
        let log: Vec<_> = store.log(Lsn(0)).unwrap().map(Result::unwrap).collect();
        let wanted: Vec<_> = written.iter().map(logged).collect();
        assert_eq!(log, wanted, "the log has what each thread wrote");
        let mut found = everything(&*store.view().unwrap());
        found.sort_by_key(|(_, _, value)| value.lsn);
        let found = found
            .into_iter()
            .map(|(table, key, value)| put(table, &key, value));
        let found: Vec<_> = found.collect();
        let wanted: Vec<_> = written.into_iter().flat_map(|one| one.changes).collect();
        assert_eq!(found, wanted, "the tables have what each thread wrote");
    });
}

/// Writes a group of two, again and again until nobody else was faster.
fn insist(store: &dyn Store, tenant: u8, turn: u8) -> [Transaction; 2] {
    loop {
        let next = store.next().0;
        let group = [0, 1].map(|part| {
            let lsn = next + u64::from(part);
            let change = put(Table::Row, &[tenant, turn, part], value(lsn, b""));
            transaction(lsn, &[tenant.into()], vec![change])
        });
        let answer = store.write(&group, Save::Soon);
        let seen = store.view().unwrap().lsn().0;
        assert_eq!(seen % 2, 0, "a view shows half a group");
        if answer.is_ok() {
            return group;
        }
        let late = matches!(answer, Err(StoreError::OutOfOrder { next: now }) if now.0 > next);
        assert!(
            late,
            "a writer may only be told that somebody else was faster"
        );
    }
}
