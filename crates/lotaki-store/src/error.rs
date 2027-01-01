//! What can go wrong in a store.

use crate::{Lsn, Table};
use std::fmt::{self, Debug, Display, Formatter};

/// Why a store didn't do what it was asked to. The text never shows a key or its bytes, because a key
/// can hold somebody's name. That goes for `Debug` too, since `unwrap` and most logs print that one.
#[derive(Clone, PartialEq, Eq)]
pub enum StoreError {
    /// The LSN isn't below the limit, or there are none left.
    TooHigh,
    /// The transaction has another LSN than the next one.
    OutOfOrder {
        /// The LSN this transaction should have had.
        next: Lsn,
    },
    /// The tenants don't go up, one is no tenant, or there are none.
    BadTenants,
    /// The records are empty, begin with the store's own byte or don't fit their form.
    BadRecords,
    /// A key or an end of a range is empty.
    EmptyKey {
        /// The table it's for.
        table: Table,
    },
    /// A key or an end of a range has more than 4,096 bytes.
    KeyTooLong {
        /// The table it's for.
        table: Table,
    },
    /// The key is one of those that belong to the store.
    Reserved {
        /// The table it's for.
        table: Table,
    },
    /// One transaction names a key twice.
    TwiceInOne {
        /// The table.
        table: Table,
        /// The key that the later change names.
        key: Vec<u8>,
    },
    /// The LSNs or the contents of a value don't go together.
    BadValue {
        /// The table.
        table: Table,
        /// The key of the value.
        key: Vec<u8>,
    },
    /// Something else is under the key than the change relies on.
    Replaced {
        /// The table.
        table: Table,
        /// The key.
        key: Vec<u8>,
        /// The LSN that the value there carries, or `None` if nothing is there.
        there: Option<Lsn>,
    },
    /// The next LSN can't go down.
    Backwards {
        /// What it is now.
        next: Lsn,
    },
    /// The log has forgotten a transaction that was asked for.
    Trimmed {
        /// From this one on, all are still there.
        oldest: Lsn,
    },
    /// The group doesn't fit into the log.
    TooBig,
    /// An earlier write failed, so the store takes no more.
    Stopped(String),
    /// What's on the disk isn't what was written.
    Damaged(String),
    /// The disk gave an error.
    Io(String),
    /// A flush failed. The write may be there after opening again.
    MaybeSaved(String),
}

impl Display for StoreError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooHigh => write!(to, "an LSN has to be below {}", Lsn::LIMIT),
            Self::OutOfOrder { next } => {
                write!(to, "the next transaction has to have LSN {}", next.0)
            }
            Self::BadTenants => to.write_str("the tenants have to go up, and there has to be one"),
            Self::BadRecords => to.write_str("the records don't have the form they need"),
            Self::EmptyKey { table } => write!(to, "a key for {} is empty", name(*table)),
            Self::KeyTooLong { table } => write!(to, "a key for {} is too long", name(*table)),
            Self::Reserved { table } => {
                write!(to, "a key for {} is one of the store's own", name(*table))
            }
            Self::TwiceInOne { table, .. } => {
                let table = name(*table);
                write!(to, "one transaction names a key of {table} twice")
            }
            Self::BadValue { table, .. } => {
                let table = name(*table);
                write!(
                    to,
                    "the LSNs or the contents of a value for {table} are wrong"
                )
            }
            Self::Replaced {
                table, there: None, ..
            } => {
                write!(to, "nothing is there under a key of {}", name(*table))
            }
            Self::Replaced {
                table,
                there: Some(there),
                ..
            } => {
                let table = name(*table);
                write!(to, "a key of {table} has a value from LSN {} now", there.0)
            }
            Self::Backwards { next } => write!(to, "the next LSN is {} and can't go down", next.0),
            Self::Trimmed { oldest } => write!(to, "the log only goes back to LSN {}", oldest.0),
            Self::TooBig => to.write_str("the group doesn't fit into the log"),
            Self::Stopped(why) => write!(to, "the store takes no more writes: {why}"),
            Self::Damaged(why) => write!(to, "what's stored is damaged: {why}"),
            Self::Io(why) => write!(to, "the disk gave an error: {why}"),
            Self::MaybeSaved(why) => write!(to, "the write may be there or not: {why}"),
        }
    }
}

impl Debug for StoreError {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, to)
    }
}

impl std::error::Error for StoreError {}

/// The table's name in the format.
pub(crate) fn name(table: Table) -> &'static str {
    match table {
        Table::Meta => "meta",
        Table::Row => "row",
        Table::Unique => "unique",
        Table::Index => "index",
        Table::Link => "link",
        Table::Plugin => "plugin",
        Table::Block => "block",
        Table::Past => "past",
        Table::PastOrder => "past_order",
        Table::Brought => "brought",
        Table::Once => "once",
    }
}
