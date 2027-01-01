//! Keeps a lane's log and its tables. It doesn't know what a row is.

mod check;
mod disk;
mod error;
pub mod key;
mod lane;
pub mod log;
pub mod lsm_check;
mod memory;
mod nfc_tables;
mod standin;
mod store;
pub mod value;
pub mod xxh3;

pub use disk::{Disk, DiskFile, LaneOptions, OpenMode, OsDisk};
pub use error::StoreError;
pub use lane::Lane;
pub use memory::Memory;
pub use store::{
    Change, Expect, Kind, Log, Logged, Reader, Save, Store, Table, Tables, Transaction, Value, View,
};

/// A place in a lane's log. 0 is before the first transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Lsn(pub u64);

impl Lsn {
    /// Every LSN is below this. A store's `next` can be the limit itself, once the numbers are used up.
    pub const LIMIT: u64 = 1 << 48;

    /// The one after this, or `None` if it wouldn't be below the limit.
    #[must_use]
    pub fn next(self) -> Option<Lsn> {
        let next = self.0.checked_add(1)?;
        (next < Lsn::LIMIT).then_some(Lsn(next))
    }
}
