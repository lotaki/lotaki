//! Records in a simple form of its own, so that they mean something in the checks, and the `Reader`
//! that takes them apart.
//!
//! One transaction is a byte that's always 1, the length of what follows as 8 bytes, the tenants and
//! the changes. Without the 1, a length of 27 would look like the store's own record for skipped
//! numbers. A list or a run of bytes has its length in front. All numbers have 8 bytes, little-endian.

use lotaki_store::{Change, Expect, Kind, Lsn, Reader, StoreError, Table, Tables, Value};

/// The first byte of every transaction.
const BEGIN: u8 = 1;

/// In the order of the enum, because a table is written as its place in there.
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

/// The same for the kinds.
const KINDS: [Kind; 4] = [Kind::Ordinary, Kind::Absent, Kind::Inherited, Kind::Added];

/// Writes one transaction in the simple form. It takes whatever it's given: keys of any length, the
/// wrong order, the same key twice.
#[must_use]
pub fn records(tenants: &[u64], changes: &[Change]) -> Vec<u8> {
    let mut inside = Vec::new();
    put_number(&mut inside, tenants.len() as u64);
    for &tenant in tenants {
        put_number(&mut inside, tenant);
    }
    put_number(&mut inside, changes.len() as u64);
    for change in changes {
        put_change(&mut inside, change);
    }
    let mut all = vec![BEGIN];
    put_bytes(&mut all, &inside);
    all
}

fn put_number(to: &mut Vec<u8>, number: u64) {
    to.extend(number.to_le_bytes());
}

fn put_bytes(to: &mut Vec<u8>, bytes: &[u8]) {
    put_number(to, bytes.len() as u64);
    to.extend(bytes);
}

fn put_change(to: &mut Vec<u8>, change: &Change) {
    match change {
        Change::Put {
            table,
            key,
            expect,
            value,
        } => {
            to.extend([0, *table as u8]);
            put_bytes(to, key);
            put_expect(to, *expect);
            to.push(value.kind as u8);
            put_number(to, value.lsn.0);
            put_older(to, value.older);
            put_bytes(to, &value.contents);
        }
        Change::Delete { table, key, expect } => {
            to.extend([1, *table as u8]);
            put_bytes(to, key);
            put_expect(to, *expect);
        }
        Change::DropRange {
            table,
            from,
            to: end,
        } => {
            to.extend([2, *table as u8]);
            put_bytes(to, from);
            put_bytes(to, end);
        }
    }
}

fn put_expect(to: &mut Vec<u8>, expect: Expect) {
    match expect {
        Expect::Any => to.push(0),
        Expect::Absent => to.push(1),
        Expect::At(lsn) => {
            to.push(2);
            put_number(to, lsn.0);
        }
    }
}

fn put_older(to: &mut Vec<u8>, older: Option<Lsn>) {
    match older {
        None => to.push(0),
        Some(lsn) => {
            to.push(1);
            put_number(to, lsn.0);
        }
    }
}

/// The `Reader` for what [`records`] writes. It looks at the form and at none of the promises.
/// Otherwise the version with files would say `BadRecords` where another mistake has to come back.
///
/// So it has no use for the `lsn` it's given: a value with an LSN above that one fits the form, and
/// the store has to say `BadValue`.
#[derive(Clone, Copy, Debug)]
pub struct Simple;

impl Reader for Simple {
    fn first(&self, _lsn: Lsn, bytes: &[u8]) -> Option<(usize, Vec<u64>)> {
        let (tenants, _, rest) = transaction(bytes)?;
        Some((bytes.len() - rest.len(), tenants))
    }

    fn repeat(&self, _lsn: Lsn, records: &[u8], tables: &mut dyn Tables) -> Result<(), StoreError> {
        // All of it is read before the first change, so records that are damaged change nothing.
        let Some((_, changes, [])) = transaction(records) else {
            let reason = "the records aren't one whole transaction in the simple form";
            return Err(StoreError::Damaged(reason.to_owned()));
        };
        for change in changes {
            let (Change::Put { table, .. }
            | Change::Delete { table, .. }
            | Change::DropRange { table, .. }) = change;
            if !tables.needs(table) {
                continue;
            }
            match change {
                Change::Put { key, value, .. } => tables.put(table, &key, value)?,
                Change::Delete { key, .. } => tables.delete(table, &key)?,
                Change::DropRange { from, to, .. } => tables.drop_range(table, &from, &to)?,
            }
        }
        Ok(())
    }
}

/// The tenants and the changes of the first transaction, and the bytes after it.
fn transaction(bytes: &[u8]) -> Option<(Vec<u64>, Vec<Change>, &[u8])> {
    let mut all = Bytes(bytes);
    if all.byte()? != BEGIN {
        return None;
    }
    let mut inside = Bytes(all.run()?);
    let tenants = inside.list(Bytes::number)?;
    let changes = inside.list(Bytes::change)?;
    inside.0.is_empty().then_some((tenants, changes, all.0))
}

/// What's still to be read. Each function takes something off the front, or gives `None` if it isn't
/// there.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (&byte, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(byte)
    }

    fn number(&mut self) -> Option<u64> {
        let (&number, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(u64::from_le_bytes(number))
    }

    /// A run of bytes with its length in front.
    fn run(&mut self) -> Option<&'a [u8]> {
        // A length that no `usize` can hold is longer than what's here, and so is the highest one.
        let length = usize::try_from(self.number()?).unwrap_or(usize::MAX);
        let (run, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(run)
    }

    /// A list with its length in front. It ends at the first thing that isn't there, and it sets no
    /// memory aside before, so a huge length does no harm.
    fn list<T>(&mut self, one: fn(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.number()?).map(|_| one(self)).collect()
    }

    fn change(&mut self) -> Option<Change> {
        let what = self.byte()?;
        let table = *TABLES.get(usize::from(self.byte()?))?;
        let key = self.run()?.to_vec();
        match what {
            0 => Some(Change::Put {
                table,
                key,
                expect: self.expect()?,
                value: self.value()?,
            }),
            1 => Some(Change::Delete {
                table,
                key,
                expect: self.expect()?,
            }),
            2 => Some(Change::DropRange {
                table,
                from: key,
                to: self.run()?.to_vec(),
            }),
            _ => None,
        }
    }

    fn expect(&mut self) -> Option<Expect> {
        match self.byte()? {
            0 => Some(Expect::Any),
            1 => Some(Expect::Absent),
            2 => Some(Expect::At(Lsn(self.number()?))),
            _ => None,
        }
    }

    fn value(&mut self) -> Option<Value> {
        Some(Value {
            kind: *KINDS.get(usize::from(self.byte()?))?,
            lsn: Lsn(self.number()?),
            older: self.older()?,
            contents: self.run()?.to_vec(),
        })
    }

    /// `None` if it can't be read, and `Some(None)` if there's no older value.
    #[allow(
        clippy::option_option,
        reason = "one says whether it can be read, and the other is what it says"
    )]
    fn older(&mut self) -> Option<Option<Lsn>> {
        match self.byte()? {
            0 => Some(None),
            1 => Some(Some(Lsn(self.number()?))),
            _ => None,
        }
    }
}
