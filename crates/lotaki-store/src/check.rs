//! What can be wrong with a transaction whatever is in the tables. Each check comes in the order in
//! which its mistake is reported.

use crate::{Change, Kind, Lsn, StoreError, Table, Transaction, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Excluded, Included};

/// The most bytes a key can have.
const LONGEST: usize = 4_096;
/// The keys from here on belong to the store.
const RESERVED: &[u8] = &[0xFF; 8];
/// The first byte of the store's own record, for numbers that were skipped.
const SKIPPED: u8 = 27;

/// Checks everything but the changes. `next` is the LSN this transaction has to have.
pub(crate) fn head(transaction: &Transaction, next: Lsn) -> Result<(), StoreError> {
    if transaction.lsn.max(next).0 >= Lsn::LIMIT {
        return Err(StoreError::TooHigh);
    }
    if transaction.lsn != next {
        return Err(StoreError::OutOfOrder { next });
    }
    let tenants = &transaction.tenants;
    let last = tenants.last();
    if last.is_none_or(|last| *last == u64::MAX) || !tenants.is_sorted_by(|a, b| a < b) {
        return Err(StoreError::BadTenants);
    }
    if transaction
        .records
        .first()
        .is_none_or(|first| *first == SKIPPED)
    {
        return Err(StoreError::BadRecords);
    }
    Ok(())
}

/// The keys and ranges that one transaction has named so far.
#[derive(Default)]
pub(crate) struct Named<'a> {
    keys: BTreeMap<Table, BTreeSet<&'a [u8]>>,
    ranges: Vec<(Table, &'a [u8], &'a [u8])>,
}

impl<'a> Named<'a> {
    /// Checks the next change of the transaction with this LSN, and remembers what it names.
    pub(crate) fn add(&mut self, change: &'a Change, lsn: Lsn) -> Result<(), StoreError> {
        match change {
            Change::Put {
                table, key, value, ..
            } => {
                self.add_key(*table, key)?;
                if !holds_together(*table, key, value, lsn) {
                    let (table, key) = (*table, key.clone());
                    return Err(StoreError::BadValue { table, key });
                }
                Ok(())
            }
            Change::Delete { table, key, .. } => self.add_key(*table, key),
            Change::DropRange { table, from, to } => self.add_range(*table, from, to),
        }
    }

    fn add_key(&mut self, table: Table, key: &'a [u8]) -> Result<(), StoreError> {
        length(table, key)?;
        if key >= RESERVED {
            return Err(StoreError::Reserved { table });
        }
        let dropped = |(there, from, to): &(Table, &[u8], &[u8])| {
            *there == table && (*from..*to).contains(&key)
        };
        if self.ranges.iter().any(dropped) || !self.keys.entry(table).or_default().insert(key) {
            let key = key.to_vec();
            return Err(StoreError::TwiceInOne { table, key });
        }
        Ok(())
    }

    fn add_range(&mut self, table: Table, from: &'a [u8], to: &'a [u8]) -> Result<(), StoreError> {
        length(table, from)?;
        if from >= RESERVED {
            return Err(StoreError::Reserved { table });
        }
        length(table, to)?;
        if to > RESERVED {
            return Err(StoreError::Reserved { table });
        }
        if from >= to {
            return Ok(());
        }
        let inside = (Included(from), Excluded(to));
        let keys = self.keys.entry(table).or_default();
        if let Some(key) = keys.range::<[u8], _>(inside).next() {
            let key = key.to_vec();
            return Err(StoreError::TwiceInOne { table, key });
        }
        self.ranges.push((table, from, to));
        Ok(())
    }
}

fn length(table: Table, key: &[u8]) -> Result<(), StoreError> {
    match key.len() {
        0 => Err(StoreError::EmptyKey { table }),
        1..=LONGEST => Ok(()),
        _ => Err(StoreError::KeyTooLong { table }),
    }
}

/// Whether the LSNs and the contents of a value are right for its place and its transaction.
fn holds_together(table: Table, key: &[u8], value: &Value, lsn: Lsn) -> bool {
    let known = |carried: Lsn| Lsn(1) <= carried && carried <= lsn;
    // These say which row they hide.
    let hides = match table {
        Table::Unique => true,
        Table::Past => key.get(8) == Some(&3),
        _ => false,
    };
    let contents = match value.kind {
        Kind::Ordinary => true,
        Kind::Absent => hides != value.contents.is_empty(),
        Kind::Inherited | Kind::Added => value.contents.is_empty(),
    };
    contents && known(value.lsn) && value.older.is_none_or(known)
}
