//! `Memory`: every promise of a store, and what's only true for this one. A store with files may flush
//! earlier and keep more, so none of that is in the checks that both have to pass.

use lotaki_store::{
    Change, Expect, Kind, Log, Lsn, Memory, Reader, Save, Store, StoreError, Table, Tables,
    Transaction, Value, View,
};
use lotaki_test::store::{Simple, records};
use std::{collections::BTreeMap, ops::ControlFlow, sync::Arc};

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

fn put(table: Table, key: &[u8], expect: Expect, lsn: u64) -> Change {
    Change::Put {
        table,
        key: key.to_vec(),
        expect,
        value: Value {
            kind: Kind::Ordinary,
            lsn: Lsn(lsn),
            older: None,
            contents: format!("written by {lsn}").into_bytes(),
        },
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

fn transaction(lsn: u64, tenants: &[u64], changes: Vec<Change>) -> Transaction {
    Transaction {
        lsn: Lsn(lsn),
        tenants: tenants.to_vec(),
        records: records(tenants, &changes),
        changes,
    }
}

/// One of tenant 1, with a key of its own.
fn plain(lsn: u64) -> Transaction {
    let change = put(Table::Row, &lsn.to_be_bytes(), Expect::Absent, lsn);
    transaction(lsn, &[1], vec![change])
}

/// The LSNs that a log gives.
#[track_caller]
fn lsns(log: Result<Log, StoreError>) -> Vec<u64> {
    let logged = log.expect("a log");
    logged
        .map(|one| one.expect("a transaction").lsn.0)
        .collect()
}

/// What `newest`, `flushed` and `next` say.
fn numbers(store: &Memory) -> [u64; 3] {
    [store.newest(), store.flushed(), store.next()].map(|lsn| lsn.0)
}

#[test]
fn it_keeps_every_promise() {
    lotaki_test::store::all(&|| Arc::new(Memory::new()));
}

#[test]
fn the_default_one_is_empty_too() {
    let store = Memory::default();
    assert_eq!(numbers(&store), [0, 0, 1]);
    assert_eq!(contents(&*store.view().unwrap()), BTreeMap::new());
    assert_eq!(lsns(store.log(Lsn(0))), []);
    assert_eq!(store.write(&[plain(1)], Save::Disk), Ok(()));
    assert_eq!(numbers(&store), [1, 1, 2]);
}

/// `Memory` counts as if it had a disk, so a caller that forgets to flush finds out in a test.
#[test]
fn soon_flushes_nothing_until_flush() {
    let store = Memory::new();
    assert_eq!(store.write(&[plain(1), plain(2)], Save::Soon), Ok(()));
    assert_eq!(store.write(&[plain(3)], Save::Soon), Ok(()));
    assert_eq!(numbers(&store), [3, 0, 4]);
    assert_eq!(lsns(store.log(Lsn(0))), []);
    assert_eq!(lsns(store.log_of(1, Lsn(0))), []);
    // Reading and skipping don't flush either.
    assert_eq!(contents(&*store.view().unwrap()).len(), 3);
    assert_eq!(store.skip_to(Lsn(10)), Ok(()));
    assert_eq!(numbers(&store), [3, 0, 10]);

    assert_eq!(store.flush(), Ok(Lsn(3)));
    assert_eq!(numbers(&store), [3, 3, 10]);
    assert_eq!(lsns(store.log(Lsn(0))), [1, 2, 3]);
    assert_eq!(lsns(store.log_of(1, Lsn(0))), [1, 2, 3]);
    assert_eq!(store.write(&[plain(10)], Save::Soon), Ok(()));
    assert_eq!(numbers(&store), [10, 3, 11]);
    assert_eq!(lsns(store.log(Lsn(0))), [1, 2, 3]);
}

#[test]
fn soon_flushes_nothing_until_the_next_group_that_is_flushed() {
    let ranges = [
        drop_range(Table::Row, b"a", b"b"),
        // It drops nothing, and it's still a range.
        drop_range(Table::Row, b"b", b"a"),
    ];
    for range in ranges {
        let store = Memory::new();
        assert_eq!(store.write(&[plain(1)], Save::Soon), Ok(()));
        assert_eq!(numbers(&store), [1, 0, 2]);
        assert_eq!(store.write(&[plain(2)], Save::Disk), Ok(()));
        assert_eq!(numbers(&store), [2, 2, 3]);
        assert_eq!(store.write(&[plain(3)], Save::Soon), Ok(()));
        assert_eq!(numbers(&store), [3, 2, 4]);
        // The range is in the middle one, and the whole group is flushed.
        let group = [plain(4), transaction(5, &[1], vec![range]), plain(6)];
        assert_eq!(store.write(&group, Save::Soon), Ok(()));
        assert_eq!(numbers(&store), [6, 6, 7]);
        assert_eq!(lsns(store.log(Lsn(0))), [1, 2, 3, 4, 5, 6]);
        assert_eq!(store.write(&[plain(7)], Save::Soon), Ok(()));
        assert_eq!(numbers(&store), [7, 6, 8]);
    }
}

#[test]
fn an_empty_or_a_wrong_group_flushes_nothing() {
    let store = Memory::new();
    assert_eq!(store.write(&[plain(1)], Save::Soon), Ok(()));
    assert_eq!(store.write(&[], Save::Disk), Ok(()));
    assert_eq!(numbers(&store), [1, 0, 2]);
    let range = drop_range(Table::Row, b"a", b"b");
    let wrong = [transaction(2, &[1], vec![range]), plain(4)];
    for save in [Save::Disk, Save::Soon] {
        let answer = store.write(&wrong, save);
        assert_eq!(answer, Err(StoreError::OutOfOrder { next: Lsn(3) }));
        assert_eq!(numbers(&store), [1, 0, 2]);
    }
    assert_eq!(lsns(store.log(Lsn(0))), []);
}

/// 1 to 3, 10 and 11 are flushed, and 12 isn't. In between, 4 to 9 are skipped.
fn with_a_gap() -> Memory {
    let store = Memory::new();
    let first = [plain(1), plain(2), plain(3)];
    assert_eq!(store.write(&first, Save::Disk), Ok(()));
    assert_eq!(store.skip_to(Lsn(10)), Ok(()));
    assert_eq!(store.write(&[plain(10), plain(11)], Save::Disk), Ok(()));
    assert_eq!(store.write(&[plain(12)], Save::Soon), Ok(()));
    store
}

/// `trim` gave `oldest`. `last_gone` is the last transaction that's forgotten then, or 0.
#[track_caller]
fn trimmed(store: &Memory, oldest: u64, last_gone: u64) {
    for after in 0..=13 {
        let left = [1, 2, 3, 10, 11].into_iter().filter(|&lsn| lsn > after);
        // Nobody wrote for tenant 2, and that makes no difference.
        for (tenant, left) in [(None, left.collect()), (Some(2), vec![])] {
            let log = match tenant {
                None => store.log(Lsn(after)),
                Some(tenant) => store.log_of(tenant, Lsn(after)),
            };
            if after < last_gone {
                let oldest = Lsn(oldest);
                assert_eq!(log.err(), Some(StoreError::Trimmed { oldest }), "{after}");
            } else {
                assert_eq!(lsns(log), left, "after {after}");
            }
        }
    }
    // The tables and the numbers don't care.
    assert_eq!(numbers(store), [12, 11, 13]);
    assert_eq!(contents(&*store.view().unwrap()).len(), 6);
}

/// Each one in a store of its own.
#[test]
fn trim_forgets_exactly_what_it_is_asked_to() {
    for (before, oldest, last_gone) in [
        (0, 1, 0), // it never goes below 1
        (1, 1, 0),
        (2, 2, 1),
        (3, 3, 2),
        (4, 4, 3),
        (7, 7, 3), // skipped numbers don't count as forgotten
        (10, 10, 3),
        (11, 11, 10),
        (12, 12, 11),
        (13, 12, 11), // the one after `flushed`, since 12 isn't flushed
        (Lsn::LIMIT, 12, 11),
        (u64::MAX, 12, 11),
    ] {
        let store = with_a_gap();
        assert_eq!(store.trim(Lsn(before)), Ok(Lsn(oldest)), "before {before}");
        trimmed(&store, oldest, last_gone);
    }
}

#[test]
fn trim_never_goes_back() {
    let store = with_a_gap();
    for (before, oldest, last_gone) in [
        (3, 3, 2),
        (2, 3, 2),
        (0, 3, 2),
        (3, 3, 2),
        (8, 8, 3),
        (6, 8, 3),
        (u64::MAX, 12, 11),
        (1, 12, 11),
    ] {
        assert_eq!(store.trim(Lsn(before)), Ok(Lsn(oldest)), "before {before}");
        trimmed(&store, oldest, last_gone);
    }
    // What wasn't flushed is still there, and can go once it is.
    assert_eq!(store.flush(), Ok(Lsn(12)));
    assert_eq!(lsns(store.log(Lsn(11))), [12]);
    assert_eq!(store.trim(Lsn(u64::MAX)), Ok(Lsn(13)));
    assert_eq!(lsns(store.log(Lsn(12))), []);
    let oldest = Lsn(13);
    let gone = store.log(Lsn(11)).err();
    assert_eq!(gone, Some(StoreError::Trimmed { oldest }));
}

/// The one after `flushed` is one higher, also if the next transaction gets a much higher number.
#[test]
fn trim_stays_right_above_flushed() {
    let store = Memory::new();
    assert_eq!(store.trim(Lsn(5)), Ok(Lsn(1)));
    assert_eq!(store.skip_to(Lsn(3)), Ok(()));
    assert_eq!(store.trim(Lsn(5)), Ok(Lsn(1)));
    assert_eq!(store.write(&[plain(3)], Save::Soon), Ok(()));
    assert_eq!(store.trim(Lsn(5)), Ok(Lsn(1)));
    assert_eq!(store.flush(), Ok(Lsn(3)));
    assert_eq!(store.skip_to(Lsn(20)), Ok(()));
    assert_eq!(store.trim(Lsn(3)), Ok(Lsn(3)));
    // Nothing was ever there before 3, so nothing is gone.
    assert_eq!(lsns(store.log(Lsn(0))), [3]);
    assert_eq!(store.trim(Lsn(20)), Ok(Lsn(4)));
    assert_eq!(store.write(&[plain(20)], Save::Disk), Ok(()));
    assert_eq!(lsns(store.log(Lsn(3))), [20]);
    let oldest = Lsn(4);
    let gone = store.log(Lsn(2)).err();
    assert_eq!(gone, Some(StoreError::Trimmed { oldest }));
}

/// The one after the last transaction there can be is the limit, which is no LSN of a transaction.
#[test]
fn trim_works_at_the_limit() {
    let store = Memory::new();
    let last = Lsn::LIMIT - 1;
    assert_eq!(store.skip_to(Lsn(last)), Ok(()));
    assert_eq!(store.write(&[plain(last)], Save::Disk), Ok(()));
    assert_eq!(store.trim(Lsn(u64::MAX)), Ok(Lsn(Lsn::LIMIT)));
    assert_eq!(lsns(store.log(Lsn(last))), []);
    let oldest = Lsn(Lsn::LIMIT);
    let gone = store.log(Lsn(last - 1)).err();
    assert_eq!(gone, Some(StoreError::Trimmed { oldest }));
}

/// Only a `Reader` could see that these are wrong, and `Memory` has none.
#[test]
fn it_looks_at_nothing_in_the_records_but_the_first_byte() {
    let whole = plain(1).records;
    let others = [
        whole[..whole.len() - 1].to_vec(),
        [whole.clone(), whole].concat(),
        records(&[8], &[]),
        vec![0],
        vec![1, 27],
        vec![26],
        vec![28, 27, 27],
        vec![255; 100],
    ];
    let store = Memory::new();
    for (lsn, records) in (1..).zip(&others) {
        let mut one = plain(lsn);
        one.records.clone_from(records);
        assert_eq!(store.write(&[one], Save::Disk), Ok(()), "{records:?}");
    }
    let log = store.log(Lsn(0)).unwrap();
    let logged: Vec<Vec<u8>> = log.map(|one| one.unwrap().records).collect();
    assert_eq!(logged, others);
}

/// A store with files could say `TooBig` to such a group, and `Stopped` after something went wrong.
/// `Memory` takes the group, and what went wrong is over at once.
#[test]
fn it_is_never_too_big_and_never_stops() {
    let store = Memory::new();
    let mut empty = plain(1);
    empty.records.clear();
    let wrong = [
        (empty, StoreError::BadRecords),
        (transaction(1, &[], vec![]), StoreError::BadTenants),
        (plain(2), StoreError::OutOfOrder { next: Lsn(1) }),
        (plain(Lsn::LIMIT), StoreError::TooHigh),
    ];
    for (one, error) in wrong {
        assert_eq!(store.write(&[one], Save::Disk), Err(error));
        assert_eq!(store.flush(), Ok(Lsn(0)));
    }
    assert_eq!(
        store.skip_to(Lsn(0)),
        Err(StoreError::Backwards { next: Lsn(1) })
    );
    assert_eq!(store.skip_to(Lsn(Lsn::LIMIT)), Err(StoreError::TooHigh));

    let mut big = plain(1);
    big.records.resize(16 << 20, 0);
    let group = [big, plain(2)];
    assert_eq!(store.write(&group, Save::Disk), Ok(()));
    assert_eq!(numbers(&store), [2, 2, 3]);
    let first = store.log(Lsn(0)).unwrap().next().unwrap().unwrap();
    assert!(first.records == group[0].records, "other records came back");
}

/// All that a view shows.
fn contents(view: &dyn View) -> BTreeMap<(Table, Vec<u8>), Value> {
    let mut all = BTreeMap::new();
    for table in TABLES {
        let mut each = |key: &[u8], value: &Value| {
            all.insert((table, key.to_vec()), value.clone());
            ControlFlow::Continue(())
        };
        view.scan(table, &[], None, false, &mut each).unwrap();
    }
    all
}

/// Tables that need every transaction, as after a crash that lost all of them.
#[derive(Default)]
struct Lost(BTreeMap<(Table, Vec<u8>), Value>);

impl Tables for Lost {
    fn needs(&self, _table: Table) -> bool {
        true
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        Ok(self.0.get(&(table, key.to_vec())).cloned())
    }

    fn put(&mut self, table: Table, key: &[u8], value: Value) -> Result<(), StoreError> {
        self.0.insert((table, key.to_vec()), value);
        Ok(())
    }

    fn delete(&mut self, table: Table, key: &[u8]) -> Result<(), StoreError> {
        self.0.remove(&(table, key.to_vec()));
        Ok(())
    }

    fn drop_range(&mut self, table: Table, from: &[u8], to: &[u8]) -> Result<(), StoreError> {
        self.0.retain(|(other, key), _| {
            *other != table || key.as_slice() < from || key.as_slice() >= to
        });
        Ok(())
    }
}

/// A version with files builds its tables again this way, so it gets what was there before.
#[test]
fn repeating_the_log_builds_the_same_tables() {
    let store = Memory::new();
    let everywhere = |keys: [&[u8]; 4]| {
        let of_table = move |table| keys.map(|key| put(table, key, Expect::Absent, 1));
        TABLES.into_iter().flat_map(of_table).collect()
    };
    let hidden = Value {
        kind: Kind::Absent,
        lsn: Lsn(2),
        older: Some(Lsn(1)),
        contents: b"the row".to_vec(),
    };
    let hide = Change::Put {
        table: Table::Unique,
        key: b"a".to_vec(),
        expect: Expect::At(Lsn(1)),
        value: hidden.clone(),
    };
    let bare = |kind, key: &[u8]| Change::Put {
        table: Table::Meta,
        key: key.to_vec(),
        expect: Expect::Any,
        value: Value {
            kind,
            lsn: Lsn(3),
            older: None,
            contents: vec![],
        },
    };
    let group = [
        transaction(1, &[1, 2], everywhere([b"a", b"b", b"c", b"\xFF"])),
        transaction(
            2,
            &[1],
            vec![
                hide,
                put(Table::Row, b"b", Expect::At(Lsn(1)), 2),
                delete(Table::Row, b"c", Expect::At(Lsn(1))),
                delete(Table::Link, b"not there", Expect::Any),
                drop_range(Table::Index, b"a", b"c"),
                drop_range(Table::Index, b"b", b"bb"),
                drop_range(Table::Block, b"a", &[0xFF; 8]),
                drop_range(Table::Past, b"c", b"a"),
            ],
        ),
        transaction(
            3,
            &[2],
            vec![
                put(Table::Row, b"c", Expect::Absent, 3),
                put(Table::Index, b"b", Expect::Absent, 3),
                bare(Kind::Absent, b"a"),
                bare(Kind::Inherited, b"b"),
                bare(Kind::Added, b"c"),
            ],
        ),
        transaction(4, &[0], vec![]),
    ];
    let mut lost = Lost::default();
    let mut sizes = Vec::new();
    for one in &group {
        assert_eq!(store.write(std::slice::from_ref(one), Save::Disk), Ok(()));
        // What the log gives, and nothing that this test still has in its hands.
        let mut log = store.log(Lsn(one.lsn.0 - 1)).unwrap();
        let logged = log.next().unwrap().unwrap();
        assert!(log.next().is_none());
        let first = Simple.first(logged.lsn, &logged.records);
        assert_eq!(first, Some((logged.records.len(), logged.tenants)));
        let repeated = Simple.repeat(logged.lsn, &logged.records, &mut lost);
        assert_eq!(repeated, Ok(()));
        let shown = contents(&*store.view().unwrap());
        assert_eq!(lost.0, shown, "after {:?}", one.lsn);
        sizes.push(shown.len());
    }
    // So the two weren't the same only because both were empty.
    assert_eq!(sizes, [44, 37, 39, 39]);
    let key = (Table::Unique, b"a".to_vec());
    assert_eq!(lost.0.get(&key), Some(&hidden));
}
