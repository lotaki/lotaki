//! What a lane needs from storage.

use crate::{Lsn, StoreError};
use std::{ops::ControlFlow, sync::Arc};

/// The tables of a lane. The one that says where a tenant's transactions are in the log isn't here,
/// because the store fills it by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Table {
    /// What the lane knows about itself and its tenants.
    Meta,
    /// The rows.
    Row,
    /// Which row has a value that only one may have.
    Unique,
    /// The rows in the order of an index.
    Index,
    /// The links between rows.
    Link,
    /// What belongs to plugins.
    Plugin,
    /// Blocks of rows in columns.
    Block,
    /// Older values, for reading as of an earlier time.
    Past,
    /// The older values in the order in which they can go.
    PastOrder,
    /// What came with a tenant from another lane.
    Brought,
    /// The requests that may count only once.
    Once,
}

/// What a value says about its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// It's there, with these contents.
    Ordinary,
    /// It isn't there: a delete in a branch or a layer, which hides what the parent has.
    Absent,
    /// It was what the parent has until now. Only in `Past`, for a row that a branch wrote first.
    Inherited,
    /// It's new. Only in `PastOrder`, for a row that replaced nothing.
    Added,
}

/// What stands under a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    /// What it says about its key.
    pub kind: Kind,
    /// The LSN this value carries. Usually its transaction's. It's an earlier one if the value came
    /// with a tenant or was moved into `Past`, and the reveal's if it was folded from a layer.
    pub lsn: Lsn,
    /// Under which LSN its newest saved older value is in `Past`. `None` proves nothing.
    pub older: Option<Lsn>,
    /// The bytes. What they mean is up to the caller.
    pub contents: Vec<u8>,
}

/// What a change relies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    /// Blind write or delete: don't read what's there now. Used for derived and monotonic trees
    /// (`Index`, `Link`, `Plugin`, `Past`, `PastOrder`) once `Row`'s LSN is checked. The store takes
    /// it on every table and can't tell whether that was right. Whoever builds the transaction never
    /// uses it on `Row` or `Unique`, or a change could be lost.
    Any,
    /// Nothing may be under this key now. A value of the kind `Absent` is something.
    Absent,
    /// A value carrying this LSN has to stand under this key now.
    At(Lsn),
}

/// One thing that a transaction does to a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Puts a value under a key, in the place of what's there.
    Put {
        /// The table.
        table: Table,
        /// 1 to 4,096 bytes, below eight bytes `FF`.
        key: Vec<u8>,
        /// What has to be there before.
        expect: Expect,
        /// What's there afterwards.
        value: Value,
    },
    /// Takes away what's under a key.
    Delete {
        /// The table.
        table: Table,
        /// 1 to 4,096 bytes, below eight bytes `FF`.
        key: Vec<u8>,
        /// What has to be there before.
        expect: Expect,
    },
    /// Takes away everything from `from` up to and without `to`.
    DropRange {
        /// The table.
        table: Table,
        /// The first key that goes. The same bytes are fine as for a key.
        from: Vec<u8>,
        /// The first key that stays. It can also be eight bytes `FF`, and then everything goes.
        to: Vec<u8>,
    },
}

/// What's written as a whole or not at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transaction {
    /// Its place in the log.
    pub lsn: Lsn,
    /// Whom it's about, going up and never empty. The lane itself is tenant 0.
    pub tenants: Vec<u64>,
    /// The bytes for the log.
    pub records: Vec<u8>,
    /// What those records do to the tables.
    pub changes: Vec<Change>,
}

/// A transaction as the log has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logged {
    /// Its place in the log.
    pub lsn: Lsn,
    /// Whom it's about.
    pub tenants: Vec<u64>,
    /// The bytes, as they were written.
    pub records: Vec<u8>,
}

/// When a write has to be safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    /// On the disk, before `write` comes back.
    Disk,
    /// Later. A crash can lose it until the next flush.
    Soon,
}

/// Transactions from the log, oldest first. An error is something that went wrong while reading.
pub type Log = Box<dyn Iterator<Item = Result<Logged, StoreError>> + Send>;

/// The storage of one lane: a log, and the tables that follow from it.
pub trait Store: Send + Sync {
    /// Writes all of the group or none of it. Only one caller at a time, and a second one waits.
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError>;

    /// What was there after the newest transaction, held still for as long as you keep it.
    fn view(&self) -> Result<Arc<dyn View>, StoreError>;

    /// Flushed transactions after this one, oldest first.
    fn log(&self, after: Lsn) -> Result<Log, StoreError>;

    /// The same, only those that name this tenant.
    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError>;

    /// Makes everything safe that was written. Gives what `flushed` says afterwards.
    fn flush(&self) -> Result<Lsn, StoreError>;

    /// The newest transaction, or 0.
    fn newest(&self) -> Lsn;

    /// The newest transaction that's safe, or 0.
    fn flushed(&self) -> Lsn;

    /// The LSN the next transaction has to have. It's the limit once all numbers are used up.
    fn next(&self) -> Lsn;

    /// Raises `next`. It's how a lane goes above the numbers of a tenant that moves in.
    fn skip_to(&self, next: Lsn) -> Result<(), StoreError>;

    /// Forgets flushed transactions before this one, or fewer. Gives the LSN from which on all are
    /// still there.
    fn trim(&self, before: Lsn) -> Result<Lsn, StoreError>;
}

/// The tables at one moment.
pub trait View: Send + Sync {
    /// The newest transaction it shows.
    fn lsn(&self) -> Lsn;

    /// What's under this key.
    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError>;

    /// Keys from `from` up to and without `to`, in the order of their bytes, or the other way round.
    /// It ends when `each` says so.
    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError>;
}

/// How the version with files reads its log again.
pub trait Reader: Send + Sync {
    /// The length of the first transaction in these bytes, and its tenants. It takes every record
    /// apart. `lsn` is the one this transaction has, since many fields may not be above it. `None` if
    /// there's no whole one, or if a record doesn't fit its form.
    fn first(&self, lsn: Lsn, bytes: &[u8]) -> Option<(usize, Vec<u64>)>;

    /// Does to the tables what this one transaction did.
    fn repeat(&self, lsn: Lsn, records: &[u8], tables: &mut dyn Tables) -> Result<(), StoreError>;
}

/// The tables while the log is repeated. Each call sees what the ones before it did.
/// Repeating `put` or `delete` on the same key in one transaction is allowed here.
pub trait Tables {
    /// Whether this table still needs this transaction. If not, leave it alone, reading included.
    fn needs(&self, table: Table) -> bool;

    /// What's under this key.
    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError>;

    /// Puts a value under a key, in the place of what's there.
    fn put(&mut self, table: Table, key: &[u8], value: Value) -> Result<(), StoreError>;

    /// Takes away what's under a key.
    fn delete(&mut self, table: Table, key: &[u8]) -> Result<(), StoreError>;

    /// Takes away everything from `from` up to and without `to`.
    fn drop_range(&mut self, table: Table, from: &[u8], to: &[u8]) -> Result<(), StoreError>;
}
