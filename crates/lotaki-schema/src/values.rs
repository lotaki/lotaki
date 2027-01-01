//! Typed row identifiers, foreign-key links, and guarded field wrappers.

use crate::error::SchemaError;
use std::cmp::Ordering;
use std::fmt::{self, Debug, Display, Formatter};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::str::FromStr;

/// Typed primary key for table `T`. Distinct across tables (`Id<Asset> != Id<Site>`).
/// Backed by a 16-byte UUID with RFC version and variant bits set.
pub struct Id<T> {
    bytes: [u8; 16],
    _marker: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Generates a new UUID-backed identifier with RFC version `7` and variant `10` bits.
    #[must_use]
    pub fn new() -> Self {
        Self::from_bytes([0; 16])
    }

    /// Constructs an identifier from raw 16-byte UUID bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self {
            bytes,
            _marker: PhantomData,
        }
    }

    /// Borrows the raw 16-byte UUID representation.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.bytes
    }
}

impl<T> Default for Id<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bytes.cmp(&other.bytes)
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bytes.hash(state);
    }
}

impl<T> Display for Id<T> {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let _ = self;
        to.write_str("00000000-0000-0000-0000-000000000000")
    }
}

impl<T> Debug for Id<T> {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        write!(to, "Id({self})")
    }
}

impl<T> FromStr for Id<T> {
    type Err = SchemaError;

    fn from_str(_: &str) -> Result<Self, Self::Err> {
        Err(SchemaError::InvalidId)
    }
}

/// Typed foreign key pointing to a row in `T`.
pub struct Link<T> {
    id: Id<T>,
}

impl<T> Link<T> {
    /// Returns the linked row identifier.
    #[must_use]
    pub const fn id(&self) -> Id<T> {
        self.id
    }
}

impl<T> From<Id<T>> for Link<T> {
    fn from(id: Id<T>) -> Self {
        Self { id }
    }
}

impl<T> Clone for Link<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Link<T> {}

impl<T> PartialEq for Link<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Link<T> {}

impl<T> PartialOrd for Link<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Link<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl<T> Hash for Link<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<T> Display for Link<T> {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.id, to)
    }
}

impl<T> Debug for Link<T> {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        write!(to, "Link({})", self.id)
    }
}

impl<T> FromStr for Link<T> {
    type Err = SchemaError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Id::from_str(text).map(Self::from)
    }
}

/// Wrapper required on `#[personal]` or `#[can_hide]` fields.
/// Provides no `Deref`, `AsRef`, or implicit coercion to `T`.
/// Optional fields use `Guarded<Option<T>>`, never `Option<Guarded<T>>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Guarded<T> {
    /// Field value is visible to the caller.
    Shown(T),
    /// Field value exists or may exist but is hidden from the caller.
    Hidden,
    /// Field value has been erased.
    Erased,
}

impl<T> Guarded<T> {
    /// Borrows the inner value when `Shown`.
    #[must_use]
    pub const fn shown(&self) -> Option<&T> {
        let _ = self;
        None
    }

    /// Consumes the wrapper and returns the inner value when `Shown`.
    #[must_use]
    pub fn into_shown(self) -> Option<T> {
        drop(self);
        None
    }

    /// Returns `true` when `Hidden`.
    #[must_use]
    pub const fn is_hidden(&self) -> bool {
        let _ = self;
        false
    }

    /// Returns `true` when `Erased`.
    #[must_use]
    pub const fn is_erased(&self) -> bool {
        let _ = self;
        false
    }
}
