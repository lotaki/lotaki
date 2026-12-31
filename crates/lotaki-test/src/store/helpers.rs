//! Small things that the checks about writing share.

use super::records;
use lotaki_store::{
    Change, Expect, Kind, Logged, Lsn, Save, Store, StoreError, Table, Transaction, Value,
};
use std::ops::ControlFlow;

/// Every table there is.
pub(super) const TABLES: [Table; 11] = [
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

/// A transaction of tenant 7.
pub(super) fn transaction(lsn: u64, changes: Vec<Change>) -> Transaction {
    transaction_of(lsn, &[7], changes)
}

/// A transaction of these tenants.
pub(super) fn transaction_of(lsn: u64, tenants: &[u64], changes: Vec<Change>) -> Transaction {
    let records = records(tenants, &changes);
    Transaction {
        lsn: Lsn(lsn),
        tenants: tenants.to_vec(),
        records,
        changes,
    }
}

/// A value of this kind that carries LSN 1, which is fine in every transaction.
pub(super) fn value(kind: Kind, contents: &[u8]) -> Value {
    Value {
        kind,
        lsn: Lsn(1),
        older: None,
        contents: contents.to_vec(),
    }
}

/// Puts an ordinary value under this key, whatever is there.
pub(super) fn put(table: Table, key: &[u8]) -> Change {
    put_value(table, key, Expect::Any, value(Kind::Ordinary, key))
}

/// Puts this value under this key.
pub(super) fn put_value(table: Table, key: &[u8], expect: Expect, value: Value) -> Change {
    Change::Put {
        table,
        key: key.to_vec(),
        expect,
        value,
    }
}

/// Takes away what's under this key, whatever it is.
pub(super) fn delete(table: Table, key: &[u8]) -> Change {
    delete_if(table, key, Expect::Any)
}

/// Takes away what's under this key.
pub(super) fn delete_if(table: Table, key: &[u8], expect: Expect) -> Change {
    Change::Delete {
        table,
        key: key.to_vec(),
        expect,
    }
}

/// Takes away a range.
pub(super) fn drop_range(table: Table, from: &[u8], to: &[u8]) -> Change {
    Change::DropRange {
        table,
        from: from.to_vec(),
        to: to.to_vec(),
    }
}

/// All that a store shows.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) rows: Vec<(Table, Vec<u8>, Value)>,
    pub(super) log: Vec<Logged>,
    pub(super) newest: Lsn,
    pub(super) flushed: Lsn,
    pub(super) next: Lsn,
}

impl Shown {
    /// The keys of one table.
    pub(super) fn keys(&self, table: Table) -> Vec<&[u8]> {
        self.rows
            .iter()
            .filter(|row| row.0 == table)
            .map(|row| row.1.as_slice())
            .collect()
    }
}

/// Reads everything out of a store.
pub(super) fn shown(store: &dyn Store) -> Shown {
    let mut rows = Vec::new();
    let view = store.view().unwrap();
    for table in TABLES {
        view.scan(table, &[], None, false, &mut |key, value| {
            rows.push((table, key.to_vec(), value.clone()));
            ControlFlow::Continue(())
        })
        .unwrap();
    }
    Shown {
        rows,
        log: store.log(Lsn(0)).unwrap().map(Result::unwrap).collect(),
        newest: store.newest(),
        flushed: store.flushed(),
        next: store.next(),
    }
}

/// Writes a group that has to be fine.
pub(super) fn accepts(store: &dyn Store, what: &str, group: &[Transaction]) {
    assert_eq!(store.write(group, Save::Soon), Ok(()), "{what}");
}

/// Writes one transaction with these changes, and it has to be fine.
pub(super) fn takes(store: &dyn Store, what: &str, changes: Vec<Change>) {
    accepts(store, what, &[transaction(store.next().0, changes)]);
}

/// Writes a group that has a mistake. The store has to name it, and nothing may change.
pub(super) fn refuses(store: &dyn Store, what: &str, group: &[Transaction], mistake: &StoreError) {
    let before = shown(store);
    for save in [Save::Soon, Save::Disk] {
        assert_eq!(store.write(group, save).as_ref(), Err(mistake), "{what}");
    }
    assert_eq!(shown(store), before, "{what}");
}
