//! Keeps a lane's log and its tables. It doesn't know what a row is.

/// A place in a lane's log. 0 is before the first transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Lsn(pub u64);

impl Lsn {
    /// Every LSN is below this.
    pub const LIMIT: u64 = 1 << 48;

    /// The one after this, or `None` if it wouldn't be below the limit.
    #[must_use]
    pub fn next(self) -> Option<Lsn> {
        let next = self.0.checked_add(1)?;
        (next < Lsn::LIMIT).then_some(Lsn(next))
    }
}
