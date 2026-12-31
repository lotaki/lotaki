//! `records` and `Simple`: what one writes, the other reads, and it takes nothing else.

use lotaki_store::{Change, Expect, Kind, Lsn, Reader, StoreError, Table, Tables, Value};
use lotaki_test::store::{Simple, records};
use std::collections::BTreeMap;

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

/// `Simple` doesn't use it, so any will do.
const LSN: Lsn = Lsn(9);

/// What `Simple` asked for, one after the other.
#[derive(Clone, Debug, PartialEq)]
enum Call {
    Put(Table, Vec<u8>, Value),
    Delete(Table, Vec<u8>),
    DropRange(Table, Vec<u8>, Vec<u8>),
}

/// Tables that hold what's put into them, and keep a list of the calls.
#[derive(Default)]
struct Small {
    done: Vec<Call>,
    /// These don't need the transaction any more.
    ready: Vec<Table>,
    /// After so many calls, every other one is an error.
    full_after: Option<usize>,
    held: BTreeMap<(Table, Vec<u8>), Value>,
}

impl Small {
    fn call(&mut self, table: Table, call: Call) -> Result<(), StoreError> {
        assert!(
            !self.ready.contains(&table),
            "{table:?} was to be left alone"
        );
        if self.full_after == Some(self.done.len()) {
            return Err(StoreError::Io("full".to_owned()));
        }
        self.done.push(call);
        Ok(())
    }

    fn keys(&self) -> Vec<(Table, &[u8])> {
        let keys = self.held.keys();
        keys.map(|(table, key)| (*table, key.as_slice())).collect()
    }
}

impl Tables for Small {
    fn needs(&self, table: Table) -> bool {
        !self.ready.contains(&table)
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        assert!(self.needs(table), "{table:?} was to be left alone");
        Ok(self.held.get(&(table, key.to_vec())).cloned())
    }

    fn put(&mut self, table: Table, key: &[u8], value: Value) -> Result<(), StoreError> {
        self.call(table, Call::Put(table, key.to_vec(), value.clone()))?;
        self.held.insert((table, key.to_vec()), value);
        Ok(())
    }

    fn delete(&mut self, table: Table, key: &[u8]) -> Result<(), StoreError> {
        self.call(table, Call::Delete(table, key.to_vec()))?;
        self.held.remove(&(table, key.to_vec()));
        Ok(())
    }

    fn drop_range(&mut self, table: Table, from: &[u8], to: &[u8]) -> Result<(), StoreError> {
        self.call(table, Call::DropRange(table, from.to_vec(), to.to_vec()))?;
        self.held.retain(|(other, key), _| {
            *other != table || key.as_slice() < from || key.as_slice() >= to
        });
        Ok(())
    }
}

fn value(contents: &[u8]) -> Value {
    Value {
        kind: Kind::Ordinary,
        lsn: Lsn(3),
        older: None,
        contents: contents.to_vec(),
    }
}

fn put(table: Table, key: &[u8], contents: &[u8]) -> Change {
    Change::Put {
        table,
        key: key.to_vec(),
        expect: Expect::Any,
        value: value(contents),
    }
}

fn delete(table: Table, key: &[u8]) -> Change {
    Change::Delete {
        table,
        key: key.to_vec(),
        expect: Expect::Any,
    }
}

fn drop_range(table: Table, from: &[u8], to: &[u8]) -> Change {
    Change::DropRange {
        table,
        from: from.to_vec(),
        to: to.to_vec(),
    }
}

/// One of each change, with every field that a change can have.
fn one_of_each() -> Vec<Change> {
    vec![
        Change::Put {
            table: Table::Past,
            key: b"key".to_vec(),
            expect: Expect::At(Lsn(5)),
            value: Value {
                kind: Kind::Absent,
                lsn: Lsn(6),
                older: Some(Lsn(4)),
                contents: b"row".to_vec(),
            },
        },
        Change::Delete {
            table: Table::Row,
            key: b"gone".to_vec(),
            expect: Expect::Absent,
        },
        drop_range(Table::Index, b"a", b"b"),
    ]
}

/// The calls that these changes have to lead to.
fn calls(changes: &[Change]) -> Vec<Call> {
    let one = |change: &Change| match change.clone() {
        Change::Put {
            table, key, value, ..
        } => Call::Put(table, key, value),
        Change::Delete { table, key, .. } => Call::Delete(table, key),
        Change::DropRange { table, from, to } => Call::DropRange(table, from, to),
    };
    changes.iter().map(one).collect()
}

/// Writes them and reads them again. `Simple` has to ask for the same changes in the same order.
#[track_caller]
fn there_and_back(tenants: &[u64], changes: &[Change]) {
    let bytes = records(tenants, changes);
    let whole = Some((bytes.len(), tenants.to_vec()));
    assert_eq!(Simple.first(LSN, &bytes), whole, "{changes:?}");
    let mut tables = Small::default();
    assert_eq!(Simple.repeat(LSN, &bytes, &mut tables), Ok(()));
    assert_eq!(tables.done, calls(changes));
}

/// These bytes aren't a transaction, and `Simple` says so without touching a table.
#[track_caller]
fn refused(bytes: &[u8]) {
    assert_eq!(Simple.first(LSN, bytes), None, "{bytes:?}");
    damaged(bytes);
}

#[track_caller]
fn damaged(bytes: &[u8]) {
    let mut tables = Small::default();
    let answer = Simple.repeat(LSN, bytes, &mut tables);
    assert!(matches!(answer, Err(StoreError::Damaged(_))), "{bytes:?}");
    assert_eq!(tables.done, []);
}

/// A transaction with these bytes after its length.
fn around(inside: &[u8]) -> Vec<u8> {
    [&[1], number(inside.len()).as_slice(), inside].concat()
}

fn number(number: usize) -> [u8; 8] {
    (number as u64).to_le_bytes()
}

/// A transaction without tenants and with one change, made of these bytes.
fn with_change(change: &[u8]) -> Vec<u8> {
    around(&[&number(0), &number(1), change].concat())
}

/// Byte by byte, because a mistake that's in the writer and in the reader shows nowhere else.
#[test]
fn the_form_byte_by_byte() {
    let inside = [
        &number(2)[..], // tenants
        &number(7),
        &[0, 1, 0, 0, 0, 0, 0, 0], // tenant 256
        &number(3),                // changes
        &[0, 7],                   // a value for `Past`
        &number(3),
        b"key",
        &[2],
        &number(5),
        &[1], // `Absent`
        &number(6),
        &[1],
        &number(4),
        &number(3),
        b"row",
        &[1, 1], // one that goes from `Row`
        &number(4),
        b"gone",
        &[1],
        &[2, 3], // a range of `Index`
        &number(1),
        b"a",
        &number(1),
        b"b",
    ]
    .concat();
    assert_eq!(records(&[7, 256], &one_of_each()), around(&inside));
}

#[test]
fn without_changes_and_without_tenants() {
    assert_eq!(records(&[], &[]), around(&[0; 16]));
    there_and_back(&[], &[]);
    there_and_back(&[0], &[]);
    there_and_back(&[1, 2, u64::MAX], &[]);
}

/// Every table has a byte of its own, in each kind of change.
#[test]
fn every_table_goes_there_and_back() {
    for table in TABLES {
        there_and_back(&[1], &[put(table, b"key", b"contents")]);
        there_and_back(&[1], &[delete(table, b"key")]);
        there_and_back(&[1], &[drop_range(table, b"from", b"to")]);
    }
}

#[test]
fn every_kind_and_every_older_goes_there_and_back() {
    for kind in [Kind::Ordinary, Kind::Absent, Kind::Inherited, Kind::Added] {
        for older in [None, Some(Lsn(0)), Some(Lsn(2)), Some(Lsn(u64::MAX))] {
            for contents in [&b""[..], b"contents"] {
                let value = Value {
                    kind,
                    lsn: Lsn(3),
                    older,
                    contents: contents.to_vec(),
                };
                let change = Change::Put {
                    table: Table::Row,
                    key: b"key".to_vec(),
                    expect: Expect::Any,
                    value,
                };
                there_and_back(&[1], &[change]);
            }
        }
    }
}

/// `expect` is written, but it's ignored when a change is repeated: nothing is compared then. The
/// tables here are empty, so `At` would fit nothing.
#[test]
fn expect_is_in_the_records_and_changes_nothing() {
    let mut seen = Vec::new();
    for expect in [
        Expect::Any,
        Expect::Absent,
        Expect::At(Lsn(0)),
        Expect::At(Lsn(8)),
    ] {
        let key = b"key".to_vec();
        let table = Table::Unique;
        let changes = [
            Change::Put {
                table,
                key: key.clone(),
                expect,
                value: value(b"contents"),
            },
            Change::Delete { table, key, expect },
        ];
        there_and_back(&[1], &changes);
        let bytes = records(&[1], &changes);
        assert!(!seen.contains(&bytes), "{expect:?} looks like another one");
        seen.push(bytes);
    }
}

/// What a store has to refuse still has a form, so the store gets to see it.
#[test]
fn it_takes_what_breaks_the_promises() {
    let long = vec![255; 5000];
    let strange = Value {
        kind: Kind::Added,
        lsn: Lsn(u64::MAX),
        older: Some(Lsn(u64::MAX)),
        contents: b"none allowed".to_vec(),
    };
    there_and_back(
        &[5, 5, 1, u64::MAX],
        &[
            put(Table::Row, b"", b""),
            put(Table::Row, b"twice", b"one"),
            put(Table::Row, b"twice", b"two"),
            delete(Table::Row, b"twice"),
            put(Table::Row, &long, b"three"),
            Change::Put {
                table: Table::Row,
                key: vec![255; 8],
                expect: Expect::At(Lsn(u64::MAX)),
                value: strange,
            },
            drop_range(Table::Row, b"", b""),
            drop_range(Table::Row, b"z", b"a"),
        ],
    );
}

#[test]
fn the_changes_are_done_in_their_order() {
    let changes = [
        put(Table::Row, b"a", b"1"),
        put(Table::Row, b"b", b"1"),
        put(Table::Link, b"b", b"1"),
        put(Table::Row, b"c", b"1"),
        drop_range(Table::Row, b"a", b"c"),
        put(Table::Row, b"a", b"2"),
        delete(Table::Row, b"c"),
    ];
    let mut tables = Small::default();
    let bytes = records(&[1], &changes);
    assert_eq!(Simple.repeat(LSN, &bytes, &mut tables), Ok(()));
    assert_eq!(
        tables.keys(),
        [(Table::Row, &b"a"[..]), (Table::Link, b"b")]
    );
    let again = tables.get(Table::Row, b"a");
    assert_eq!(again, Ok(Some(value(b"2"))));
}

/// The first one ends where the second begins, and only a whole one counts.
#[test]
fn two_in_a_row() {
    let one = records(&[1, 2], &one_of_each());
    let two = records(&[3], &[delete(Table::Once, b"key")]);
    let both = [one.clone(), two.clone()].concat();
    for end in one.len()..=both.len() {
        let first = Simple.first(LSN, &both[..end]);
        assert_eq!(first, Some((one.len(), vec![1, 2])), "up to {end}");
    }
    let second = Simple.first(LSN, &both[one.len()..]);
    assert_eq!(second, Some((two.len(), vec![3])));
    // One call repeats one transaction, so two of them aren't what it was promised.
    damaged(&both);
    damaged(&[one, vec![0]].concat());
}

#[test]
fn one_that_is_cut_off_at_every_place() {
    let mut whole = one_of_each();
    whole.push(put(Table::Meta, b"last", b"contents"));
    for changes in [&whole[..], &whole[..1], &whole[1..2], &whole[2..3], &[]] {
        let bytes = records(&[1, 2], changes);
        for end in 0..bytes.len() {
            refused(&bytes[..end]);
        }
        // Now the length says that this is all. What's inside still isn't whole.
        let inside = &bytes[9..];
        for end in 0..inside.len() {
            refused(&around(&inside[..end]));
        }
        // And one byte too many inside.
        refused(&around(&[inside, &[0]].concat()));
    }
}

#[test]
fn a_byte_that_means_nothing_is_refused() {
    let whole = records(&[1], &[]);
    for first in (0..=255).filter(|&first| first != 1) {
        refused(&[&[first], &whole[1..]].concat());
    }
    let nothing = number(0);
    // Right ones first, so that the wrong ones differ in one byte only.
    let put = |what, table, expect, kind, older| {
        let value = [&[kind][..], &nothing, &[older], &nothing].concat();
        with_change(&[&[what, table][..], &nothing, &[expect], &value].concat())
    };
    let whole = put(0, 10, 1, 3, 0);
    assert_eq!(Simple.first(LSN, &whole), Some((whole.len(), vec![])));
    for wrong in [3, 255] {
        refused(&put(wrong, 10, 1, 3, 0));
        refused(&put(0, 10, wrong, 3, 0));
    }
    for wrong in [11, 255] {
        refused(&put(0, wrong, 1, 3, 0));
    }
    for wrong in [4, 255] {
        refused(&put(0, 10, 1, wrong, 0));
    }
    for wrong in [2, 255] {
        refused(&put(0, 10, 1, 3, wrong));
    }
}

/// Neither a panic nor a try to get that much memory.
#[test]
fn a_huge_length_is_refused() {
    for huge in [u64::MAX, u64::MAX - 8, 1 << 63, 1 << 40, 1 << 32] {
        let huge = huge.to_le_bytes();
        refused(&[&[1], &huge[..], &[0; 16]].concat());
        refused(&around(&[&huge[..], &[0; 16]].concat())); // tenants
        refused(&around(&[&number(0)[..], &huge, &[0; 16]].concat())); // changes
        refused(&with_change(&[&[1, 0][..], &huge, b"key", &[0]].concat()));
    }
}

/// Every byte of a transaction, each time with another value. Whatever comes out, it isn't a panic,
/// and what it calls a transaction is no longer than what's there.
#[test]
fn no_bytes_make_it_panic() {
    let whole = records(&[1, 2], &one_of_each());
    for place in 0..whole.len() {
        for byte in 0..=255 {
            let mut bytes = whole.clone();
            bytes[place] = byte;
            let first = Simple.first(LSN, &bytes);
            let repeated = Simple.repeat(LSN, &bytes, &mut Small::default());
            assert_eq!(first.is_some(), repeated.is_ok(), "{byte} at {place}");
            assert!(first.is_none_or(|(length, _)| length == whole.len()));
        }
    }
}

/// After a crash each table can be at another point. `Small` panics if one is touched that's ready.
#[test]
fn a_table_that_does_not_need_it_is_left_alone() {
    let changes: Vec<Change> = TABLES
        .into_iter()
        .flat_map(|table| {
            [
                put(table, b"key", b"contents"),
                delete(table, b"other"),
                drop_range(table, b"x", b"y"),
            ]
        })
        .collect();
    let bytes = records(&[1], &changes);
    for split in 0..=TABLES.len() {
        let (ready, open) = TABLES.split_at(split);
        for (ready, open) in [(ready, open), (open, ready)] {
            let mut tables = Small {
                ready: ready.to_vec(),
                ..Small::default()
            };
            assert_eq!(Simple.repeat(LSN, &bytes, &mut tables), Ok(()));
            let expected = calls(&changes).into_iter().filter(|call| {
                let (Call::Put(table, ..) | Call::Delete(table, _) | Call::DropRange(table, ..)) =
                    call;
                open.contains(table)
            });
            assert_eq!(tables.done, Vec::from_iter(expected), "{ready:?} are ready");
        }
    }
}

/// An error from the tables comes back as it is, and nothing is done after it.
#[test]
fn an_error_from_the_tables_comes_back() {
    let changes = one_of_each();
    let bytes = records(&[1], &changes);
    for full_after in 0..changes.len() {
        let mut tables = Small {
            full_after: Some(full_after),
            ..Small::default()
        };
        let answer = Simple.repeat(LSN, &bytes, &mut tables);
        assert_eq!(answer, Err(StoreError::Io("full".to_owned())));
        assert_eq!(tables.done, calls(&changes[..full_after]));
    }
}
