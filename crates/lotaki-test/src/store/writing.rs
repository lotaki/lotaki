//! The promises about writing.

use super::helpers::{
    TABLES, accepts, delete, delete_if, drop_range, put, put_value, refuses, shown, takes,
    transaction, transaction_of, value,
};
use lotaki_store::{Change, Expect, Kind, Logged, Lsn, Save, Store, StoreError, Table, Value};
use std::{slice::from_ref, sync::Arc};

/// The first key that belongs to the store.
const RESERVED: [u8; 8] = [0xFF; 8];

/// A group is applied as a whole or not at all, and the next right one is accepted.
pub fn promise_1(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let first = transaction(1, vec![put(Table::Row, b"a"), put(Table::Link, b"b")]);
    let second = transaction(2, vec![put(Table::Row, b"c")]);
    store.write(from_ref(&first), Save::Disk).unwrap();
    store.write(from_ref(&second), Save::Soon).unwrap();
    let before = shown(&*store);

    // Each group begins with things that are fine, and only the end of it is wrong.
    let fine = || {
        vec![
            put(Table::Row, b"d"),
            delete(Table::Row, b"a"),
            drop_range(Table::Link, b"a", b"z"),
        ]
    };
    let third = transaction(3, fine());
    let mut no_records = transaction(4, fine());
    no_records.records.clear();
    let mut wrong_change = fine();
    wrong_change.push(put(Table::Meta, b""));
    for wrong in [
        transaction(Lsn::LIMIT, fine()),
        transaction(5, fine()),
        transaction_of(4, &[], fine()),
        no_records,
        transaction(4, wrong_change),
    ] {
        for save in [Save::Soon, Save::Disk] {
            assert!(store.write(&[third.clone(), wrong.clone()], save).is_err());
            assert_eq!(shown(&*store), before);
        }
    }

    // What the wrong groups left in the log would only be seen once it's flushed.
    store.write(from_ref(&third), Save::Disk).unwrap();
    let after = shown(&*store);
    assert_eq!(after.keys(Table::Row), [b"c", b"d"]);
    assert_eq!(after.keys(Table::Link), [b""; 0]);
    let log = [first, second, third].map(|one| Logged {
        lsn: one.lsn,
        tenants: one.tenants,
        records: one.records,
    });
    assert_eq!(after.log, log);
}

/// The LSNs follow each other from `next` on, and all are below the limit.
pub fn promise_2(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let store = &*store;
    let group = |lsns: &[u64]| -> Vec<_> {
        lsns.iter()
            .map(|lsn| transaction(*lsn, Vec::new()))
            .collect()
    };
    let out_of_order = |lsns: &[u64], next| {
        let mistake = StoreError::OutOfOrder { next: Lsn(next) };
        refuses(store, "another LSN", &group(lsns), &mistake);
    };
    let too_high = |lsns: &[u64]| {
        refuses(
            store,
            "an LSN that's too high",
            &group(lsns),
            &StoreError::TooHigh,
        );
    };

    out_of_order(&[0], 1);
    out_of_order(&[2], 1);
    accepts(store, "the first one", &group(&[1]));
    accepts(store, "three at once", &group(&[2, 3, 4]));
    out_of_order(&[4], 5);
    out_of_order(&[5, 7], 6);
    out_of_order(&[5, 5], 6);
    out_of_order(&[Lsn::LIMIT - 1], 5);
    too_high(&[Lsn::LIMIT]);
    too_high(&[u64::MAX]);

    store.skip_to(Lsn(10)).unwrap();
    out_of_order(&[5], 10);
    accepts(store, "after a skip", &group(&[10]));

    let last = Lsn::LIMIT - 1;
    store.skip_to(Lsn(last)).unwrap();
    too_high(&[last, Lsn::LIMIT]);
    too_high(&[last, 11]);
    accepts(store, "the last one", &group(&[last]));
    too_high(&[11]);
    store.flush().unwrap();
    let lsns: Vec<_> = shown(store).log.iter().map(|one| one.lsn.0).collect();
    assert_eq!(lsns, [1, 2, 3, 4, 10, last]);
}

/// An empty group does nothing, and a transaction without changes counts.
pub fn promise_3(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let nothing = || {
        let before = shown(&*store);
        for save in [Save::Soon, Save::Disk] {
            store.write(&[], save).unwrap();
            assert_eq!(shown(&*store), before);
        }
    };
    nothing();
    takes(&*store, "one change", vec![put(Table::Row, b"a")]);
    nothing();
    let rows = shown(&*store).rows;

    let empty = transaction(2, Vec::new());
    store.write(from_ref(&empty), Save::Disk).unwrap();
    let after = shown(&*store);
    assert_eq!(after.rows, rows);
    assert_eq!(
        (after.newest, after.flushed, after.next),
        (Lsn(2), Lsn(2), Lsn(3))
    );
    let logged = Logged {
        lsn: empty.lsn,
        tenants: empty.tenants,
        records: empty.records,
    };
    assert_eq!(after.log.last(), Some(&logged));
}

/// Changes are applied in order, and each sees what the ones before it did.
pub fn promise_4(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let carries = |lsn| Value {
        lsn: Lsn(lsn),
        ..value(Kind::Ordinary, b"x")
    };
    let row = Table::Row;
    let put_if = |key: &[u8], expect, lsn| put_value(row, key, expect, carries(lsn));
    let group = [
        transaction(1, vec![put_if(b"a", Expect::Absent, 1), put(row, b"b")]),
        transaction(2, vec![put_if(b"a", Expect::At(Lsn(1)), 2)]),
        transaction(3, vec![delete_if(row, b"a", Expect::At(Lsn(2)))]),
        transaction(4, vec![put_if(b"a", Expect::Absent, 4), put(row, b"c")]),
        // Together the two ranges take away all there is.
        transaction(
            5,
            vec![drop_range(row, b"a", b"c"), drop_range(row, b"b", b"d")],
        ),
        transaction(
            6,
            vec![
                put_if(b"a", Expect::Absent, 6),
                put_if(b"d", Expect::Any, 6),
            ],
        ),
        transaction(7, vec![put_if(b"a", Expect::At(Lsn(6)), 7)]),
        transaction(8, vec![delete_if(row, b"d", Expect::At(Lsn(6)))]),
    ];
    accepts(&*store, "each one relies on the one before it", &group);
    assert_eq!(shown(&*store).rows, [(row, b"a".to_vec(), carries(7))]);
}

/// `expect` is about what stands under the key now.
pub fn promise_5(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let store = &*store;
    let key = b"a";
    let kinds = [
        None,
        Some(Kind::Ordinary),
        Some(Kind::Absent),
        Some(Kind::Inherited),
        Some(Kind::Added),
    ];
    for (table, kind) in TABLES
        .into_iter()
        .flat_map(|table| kinds.map(|kind| (table, kind)))
    {
        let contents: &[u8] = match (table, kind) {
            (Table::Unique, Some(Kind::Absent)) => b"row",
            _ => b"",
        };
        // It carries 2, and its older value is under 1.
        let there = kind.map(|kind| Value {
            lsn: Lsn(2),
            older: Some(Lsn(1)),
            ..value(kind, contents)
        });
        let lsn = there.as_ref().map(|value| value.lsn);
        let what = format!("{table:?} with {kind:?}");
        let prepare = || {
            let change = match &there {
                Some(value) => put_value(table, key, Expect::Any, value.clone()),
                None => delete(table, key),
            };
            takes(store, &what, vec![change]);
        };
        for (expect, fits) in [
            (Expect::Any, true),
            (Expect::Absent, there.is_none()),
            (Expect::At(Lsn(2)), there.is_some()),
            (Expect::At(Lsn(1)), false),
        ] {
            let new = value(Kind::Ordinary, b"new");
            let changes = [
                (
                    put_value(table, key, expect, new.clone()),
                    Some(new.clone()),
                ),
                (delete_if(table, key, expect), None),
            ];
            for (change, after) in changes {
                prepare();
                if fits {
                    takes(store, &what, vec![change]);
                    assert_eq!(store.view().unwrap().get(table, key).unwrap(), after);
                } else {
                    let mistake = StoreError::Replaced {
                        table,
                        key: key.to_vec(),
                        there: lsn,
                    };
                    let group = [transaction(store.next().0, vec![change])];
                    refuses(store, &what, &group, &mistake);
                }
            }
        }
    }
}

/// One transaction names a key of a table once.
pub fn promise_6(open: &dyn Fn() -> Arc<dyn Store>) {
    names_once(&*open());
    names_twice(&*open());
}

/// Transactions that name each key once, though it may look as if they didn't.
fn names_once(store: &dyn Store) {
    let row = Table::Row;
    let range = |from: &[u8], to: &[u8]| drop_range(row, from, to);
    let fine = [
        ("two keys", vec![put(row, b"a"), delete(row, b"ab")]),
        (
            "another table",
            vec![put(row, b"a"), put(Table::Link, b"a")],
        ),
        (
            "a range in another table",
            vec![
                put(row, b"b"),
                drop_range(Table::Link, b"a", b"c"),
                put(row, b"a"),
            ],
        ),
        (
            "beside a range after it",
            vec![put(row, b"a"), put(row, b"c"), range(b"b", b"c")],
        ),
        (
            "beside a range before it",
            vec![range(b"b", b"c"), put(row, b"a"), put(row, b"c")],
        ),
        ("two ranges", vec![range(b"a", b"c"), range(b"b", b"d")]),
        ("a range twice", vec![range(b"a", b"c"), range(b"a", b"c")]),
        (
            "a range with nothing in it",
            vec![
                put(row, b"b"),
                range(b"b", b"b"),
                range(b"c", b"a"),
                put(row, b"c"),
            ],
        ),
        (
            "an empty range before its key",
            vec![range(b"b", b"b"), put(row, b"b")],
        ),
        (
            "a reversed range before an interior key",
            vec![range(b"c", b"a"), put(row, b"b")],
        ),
    ];
    for (what, changes) in fine {
        takes(store, what, changes);
    }
}

/// Transactions that name a key twice. Split up into one for each change, all of them are fine.
fn names_twice(store: &dyn Store) {
    let row = Table::Row;
    let range = |from: &[u8], to: &[u8]| drop_range(row, from, to);
    let twice: [(&str, Vec<Change>, &[u8]); 10] = [
        ("put, put", vec![put(row, b"a"), put(row, b"a")], b"a"),
        ("put, delete", vec![put(row, b"a"), delete(row, b"a")], b"a"),
        ("delete, put", vec![delete(row, b"a"), put(row, b"a")], b"a"),
        (
            "delete, delete",
            vec![delete(row, b"a"), delete(row, b"a")],
            b"a",
        ),
        (
            "something in between",
            vec![put(row, b"a"), put(row, b"b"), put(row, b"a")],
            b"a",
        ),
        (
            "a put in a range before it",
            vec![range(b"a", b"c"), put(row, b"b")],
            b"b",
        ),
        (
            "a delete where a range before it begins",
            vec![range(b"a", b"c"), delete(row, b"a")],
            b"a",
        ),
        (
            "in the first of two ranges",
            vec![range(b"a", b"c"), range(b"d", b"e"), put(row, b"b")],
            b"b",
        ),
        (
            "a put where a range after it begins",
            vec![put(row, b"b"), range(b"b", b"c")],
            b"b",
        ),
        (
            "a delete of nothing in a range after it",
            vec![delete(row, b"bb"), range(b"b", b"c")],
            b"bb",
        ),
    ];
    for (what, changes, key) in twice {
        let next = store.next().0;
        let mistake = StoreError::TwiceInOne {
            table: row,
            key: key.to_vec(),
        };
        refuses(store, what, &[transaction(next, changes.clone())], &mistake);
        let group: Vec<_> = (next..)
            .zip(changes)
            .map(|(lsn, change)| transaction(lsn, vec![change]))
            .collect();
        accepts(store, what, &group);
    }
}

/// Where a range begins and ends, and the keys that are left after it.
type Range<'a> = (&'a [u8], &'a [u8], &'a [&'a [u8]]);

/// Which bytes can be a key or the end of a range, and what a range drops.
pub fn promise_7(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let store = &*store;
    let last = [&RESERVED[..7], &[0xFE], &[0xFF; 4088]].concat();
    let beyond = [&RESERVED[..], &[0]].concat();
    for table in TABLES {
        let good: [&[u8]; 5] = [&[0], &[0; 4096], &[0xFF], &RESERVED[..7], &last];
        for key in good {
            takes(store, "a key", vec![put(table, key)]);
            assert!(store.view().unwrap().get(table, key).unwrap().is_some());
            takes(store, "a key to delete", vec![delete(table, key)]);
            takes(store, "from", vec![drop_range(table, key, &RESERVED)]);
            takes(store, "to", vec![drop_range(table, &[0], key)]);
        }

        let empty = StoreError::EmptyKey { table };
        let long = StoreError::KeyTooLong { table };
        let reserved = StoreError::Reserved { table };
        let refuse = |change, mistake| {
            let group = [transaction(store.next().0, vec![change])];
            refuses(store, "a wrong key", &group, mistake);
        };
        let bad: [(&[u8], _); 5] = [
            (&[], &empty),
            (&[0; 4097], &long),
            (&RESERVED, &reserved),
            (&beyond, &reserved),
            (&[0xFF; 4096], &reserved),
        ];
        for (key, mistake) in bad {
            refuse(put(table, key), mistake);
            refuse(delete(table, key), mistake);
            refuse(drop_range(table, key, b"b"), mistake);
            if key != RESERVED {
                refuse(drop_range(table, b"a", key), mistake);
            }
        }
    }

    let row = Table::Row;
    let keys: [&[u8]; 5] = [b"a", b"b", b"bb", b"c", &last];
    let mut changes: Vec<_> = keys.map(|key| put(row, key)).into();
    changes.push(put(Table::Link, b"b"));
    takes(store, "some keys", changes);
    let ranges: [Range; 4] = [
        (b"b", b"b", &keys),
        (b"c", b"a", &keys),
        (b"b", b"c", &[b"a", b"c", &last]),
        (b"b", &RESERVED, &[b"a"]),
    ];
    for (from, to, left) in ranges {
        takes(store, "a range", vec![drop_range(row, from, to)]);
        assert_eq!(shown(store).keys(row), left);
    }
    assert_eq!(shown(store).keys(Table::Link), [b"b"]);
}

/// Which LSNs and contents a value can have.
pub fn promise_8(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let store = &*store;
    let row = Table::Row;
    let check = |table, key: &[u8], value: Value, fits: bool| {
        let what = format!("{table:?} {key:?} {value:?}");
        let changes = vec![put_value(table, key, Expect::Any, value)];
        if fits {
            takes(store, &what, changes);
        } else {
            let mistake = StoreError::BadValue {
                table,
                key: key.to_vec(),
            };
            // The one after it could carry this LSN, but this one can't.
            let next = store.next().0;
            let group = [transaction(next, changes), transaction(next + 1, vec![])];
            refuses(store, &what, &group, &mistake);
        }
    };

    // The same goes for the LSN it carries and for the one of its older value.
    let now = |more| Lsn(store.next().0 + more);
    let carries = |lsn| Value {
        lsn,
        ..value(Kind::Ordinary, b"")
    };
    let has_older = |lsn| Value {
        older: Some(lsn),
        ..value(Kind::Ordinary, b"")
    };
    let both: [&dyn Fn(Lsn) -> Value; 2] = [&carries, &has_older];
    for with in both {
        check(row, b"a", with(Lsn(0)), false);
        check(row, b"a", with(now(1)), false);
        check(row, b"a", with(Lsn(1)), true);
        check(row, b"a", with(now(0)), true);
    }

    // The ninth byte of a key is 3 in some, and in one it's the last byte.
    let shorter = [3; 7];
    let short = [3; 8];
    let ninth = [1, 1, 1, 1, 1, 1, 1, 1, 3];
    let tenth = [3, 3, 3, 3, 3, 3, 3, 3, 2, 3];
    let keys: [&[u8]; 4] = [&shorter, &short, &ninth, &tenth];
    for (table, key) in TABLES
        .into_iter()
        .flat_map(|table| keys.map(|key| (table, key)))
    {
        let names_a_row = table == Table::Unique || (table == Table::Past && key == ninth);
        for (kind, without, with) in [
            (Kind::Ordinary, true, true),
            (Kind::Absent, !names_a_row, names_a_row),
            (Kind::Inherited, true, false),
            (Kind::Added, true, false),
        ] {
            check(table, key, value(kind, b""), without);
            check(table, key, value(kind, b"x"), with);
        }
    }
}

/// `tenants` goes up, names nobody twice, and is never empty.
pub fn promise_9(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let store = &*store;
    let good: [&[u64]; 4] = [&[0], &[u64::MAX - 1], &[0, 7], &[1, 2, u64::MAX - 1]];
    for (lsn, tenants) in (1..).zip(good) {
        let group = [transaction_of(lsn, tenants, Vec::new())];
        accepts(store, "right tenants", &group);
    }
    store.flush().unwrap();
    let log = shown(store).log;
    let logged: Vec<_> = log.iter().map(|one| one.tenants.as_slice()).collect();
    assert_eq!(logged, good);

    let bad: [&[u64]; 7] = [
        &[],
        &[7, 7],
        &[7, 1],
        &[1, 3, 2],
        &[1, 2, 2],
        &[u64::MAX],
        &[0, u64::MAX],
    ];
    for tenants in bad {
        let group = [transaction_of(5, tenants, Vec::new())];
        refuses(store, "wrong tenants", &group, &StoreError::BadTenants);
    }
}

/// Which mistake comes back when there are several.
pub fn promise_10(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    let store = &*store;
    let table = Table::Row;
    takes(store, "one key", vec![put(table, b"a")]);
    let limit = Lsn::LIMIT;

    let empty = StoreError::EmptyKey { table };
    let long = StoreError::KeyTooLong { table };
    let reserved = StoreError::Reserved { table };
    let twice = |key: &[u8]| StoreError::TwiceInOne {
        table,
        key: key.to_vec(),
    };
    let bad_value = StoreError::BadValue {
        table,
        key: b"a".to_vec(),
    };
    let replaced = StoreError::Replaced {
        table,
        key: b"a".to_vec(),
        there: Some(Lsn(1)),
    };
    let missing = StoreError::Replaced {
        table,
        key: b"b".to_vec(),
        there: None,
    };
    let out_of_order = StoreError::OutOfOrder { next: Lsn(2) };

    // Its value is wrong, and so is what it relies on.
    let wrong = |key: &[u8]| {
        let value = value(Kind::Added, b"x");
        put_value(table, key, Expect::At(Lsn(9)), value)
    };
    let relies = |key: &[u8]| delete_if(table, key, Expect::At(Lsn(9)));
    let range = |from: &[u8], to: &[u8]| drop_range(table, from, to);

    // One transaction with several mistakes. The first is about the whole of it.
    let whole = [
        (limit, &[][..], &b""[..], &StoreError::TooHigh),
        (3, &[], b"", &out_of_order),
        (2, &[], b"", &StoreError::BadTenants),
        (2, &[7], b"", &StoreError::BadRecords),
        (2, &[7], &[27], &StoreError::BadRecords),
        (2, &[7], &[27, 1], &StoreError::BadRecords),
    ];
    for (lsn, tenants, records, mistake) in whole {
        let mut one = transaction_of(lsn, tenants, vec![put(table, b"")]);
        one.records = records.to_vec();
        refuses(store, "a wrong transaction", &[one], mistake);
    }

    // Then its changes, one after another.
    let changes = [
        (vec![wrong(b"")], &empty),
        (vec![wrong(&[0xFF; 4097])], &long),
        (vec![wrong(&RESERVED)], &reserved),
        (vec![put(table, b"a"), wrong(b"a")], &twice(b"a")),
        (vec![range(b"a", b"b"), wrong(b"a")], &twice(b"a")),
        (vec![wrong(b"a")], &bad_value),
        (vec![relies(b"a"), wrong(b"")], &replaced),
        (vec![relies(b"b"), relies(b"a")], &missing),
        (vec![range(b"", &[0xFF; 4097])], &empty),
        (vec![range(&[0xFF; 4097], b"")], &long),
        (vec![range(&RESERVED, b"")], &reserved),
        (vec![range(b"a", &[0xFF; 4097])], &long),
        (vec![put(table, b"b"), range(b"", b"c")], &empty),
        (vec![put(table, b"b"), range(b"a", &[0xFF; 9])], &reserved),
        // A range names the first key in it. It isn't the first one that was named, nor what's there.
        (
            vec![
                put(table, b"d"),
                delete(table, b"c"),
                put(table, b"a"),
                put(Table::Meta, b"b"),
                range(b"b", b"e"),
            ],
            &twice(b"c"),
        ),
    ];
    for (changes, mistake) in changes {
        let group = [transaction(2, changes)];
        refuses(store, "wrong changes", &group, mistake);
    }

    // And all of a transaction comes before the next one.
    let group = [
        transaction(2, vec![relies(b"a")]),
        transaction_of(limit, &[], Vec::new()),
    ];
    refuses(store, "two wrong transactions", &group, &replaced);

    // And the same order holds inside the second transaction after a valid first one.
    let first = transaction_of(2, &[7], Vec::new());
    for (lsn, mistake) in [
        (4, StoreError::OutOfOrder { next: Lsn(3) }),
        (limit, StoreError::TooHigh),
    ] {
        let mut second = transaction_of(lsn, &[], vec![put(table, b"")]);
        second.records = Vec::new();
        refuses(
            store,
            "a second wrong transaction",
            &[first.clone(), second],
            &mistake,
        );
    }
}
