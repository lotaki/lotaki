//! Typed row identifiers, foreign-key links, and guarded field wrappers.

use crate::error::SchemaError;
use std::cmp::Ordering;
use std::fmt::{self, Debug, Display, Formatter};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

static ID_BASE_TICK: OnceLock<u64> = OnceLock::new();
static ID_SEQ: AtomicU64 = AtomicU64::new(0);

fn hex_nibble(byte: u8) -> Result<u8, SchemaError> {
    match byte {
        b'0'..=b'9' => Ok(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Ok(byte.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Ok(byte.wrapping_sub(b'A').wrapping_add(10)),
        _ => Err(SchemaError::InvalidId),
    }
}

fn parse_hex_pair(hi: u8, lo: u8) -> Result<u8, SchemaError> {
    Ok((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

/// Typed primary key for table `T`. Distinct across tables (`Id<Asset> != Id<Site>`).
/// Backed by a 16-byte UUID with RFC version and variant bits set.
pub struct Id<T> {
    bytes: [u8; 16],
    _marker: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Generates a new RFC 9562 UUID v7 identifier with version `7` and variant `10` bits.
    ///
    /// The timestamp prefix starts from process-start Unix milliseconds shifted left 12 bits and
    /// advances monotonically via an atomic sequence counter so sequential calls strictly increase
    /// even beyond 4,096 identifiers in a single millisecond.
    #[must_use]
    pub fn new() -> Self {
        let base = *ID_BASE_TICK.get_or_init(|| {
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis());
            let [m0, m1, m2, m3, m4, m5, ..] = millis.to_le_bytes();
            u64::from_le_bytes([m0, m1, m2, m3, m4, m5, 0, 0]) << 12
        });
        let tick = base.wrapping_add(ID_SEQ.fetch_add(1, AtomicOrdering::Relaxed));
        let [_, _, t0, t1, t2, t3, t4, t5] = (tick >> 12).to_be_bytes();
        let [_, _, _, _, _, _, s_hi, s_lo] = tick.to_be_bytes();

        let mut rand = [0_u8; 8];
        let seeded = u8::from(
            File::open("/dev/urandom")
                .and_then(|mut file| file.read_exact(&mut rand))
                .is_ok(),
        );
        let [r0, r1, r2, r3, r4, r5, r6, r7] = rand;
        let [p0, p1, p2, p3] = std::process::id().to_le_bytes();

        Self::from_bytes([
            t0,
            t1,
            t2,
            t3,
            t4,
            t5,
            0x70 | (s_hi & 0x0F),
            s_lo,
            (r0 & 0x3F) | 0x80,
            r1,
            r2,
            r3,
            r4 ^ p0,
            r5 ^ p1,
            r6 ^ p2,
            r7 ^ p3 ^ seeded,
        ])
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
        let [
            b0,
            b1,
            b2,
            b3,
            b4,
            b5,
            b6,
            b7,
            b8,
            b9,
            b10,
            b11,
            b12,
            b13,
            b14,
            b15,
        ] = self.bytes;
        write!(
            to,
            "{b0:02x}{b1:02x}{b2:02x}{b3:02x}-{b4:02x}{b5:02x}-{b6:02x}{b7:02x}-{b8:02x}{b9:02x}-{b10:02x}{b11:02x}{b12:02x}{b13:02x}{b14:02x}{b15:02x}"
        )
    }
}

impl<T> Debug for Id<T> {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        write!(to, "Id({self})")
    }
}

impl<T> FromStr for Id<T> {
    type Err = SchemaError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let Ok(raw) = <[u8; 36]>::try_from(text.as_bytes()) else {
            return Err(SchemaError::InvalidId);
        };
        let [
            a0,
            a1,
            a2,
            a3,
            a4,
            a5,
            a6,
            a7,
            h0,
            b0,
            b1,
            b2,
            b3,
            h1,
            c0,
            c1,
            c2,
            c3,
            h2,
            d0,
            d1,
            d2,
            d3,
            h3,
            e0,
            e1,
            e2,
            e3,
            e4,
            e5,
            e6,
            e7,
            e8,
            e9,
            e10,
            e11,
        ] = raw;
        if [h0, h1, h2, h3] != [b'-'; 4] {
            return Err(SchemaError::InvalidId);
        }
        let pairs = [
            (a0, a1),
            (a2, a3),
            (a4, a5),
            (a6, a7),
            (b0, b1),
            (b2, b3),
            (c0, c1),
            (c2, c3),
            (d0, d1),
            (d2, d3),
            (e0, e1),
            (e2, e3),
            (e4, e5),
            (e6, e7),
            (e8, e9),
            (e10, e11),
        ];
        let mut bytes = [0_u8; 16];
        for (slot, (hi, lo)) in bytes.iter_mut().zip(pairs) {
            *slot = parse_hex_pair(hi, lo)?;
        }
        Ok(Self::from_bytes(bytes))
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
        match self {
            Self::Shown(value) => Some(value),
            Self::Hidden | Self::Erased => None,
        }
    }

    /// Consumes the wrapper and returns the inner value when `Shown`.
    #[must_use]
    pub fn into_shown(self) -> Option<T> {
        match self {
            Self::Shown(value) => Some(value),
            Self::Hidden | Self::Erased => None,
        }
    }

    /// Returns `true` when `Hidden`.
    #[must_use]
    pub const fn is_hidden(&self) -> bool {
        matches!(self, Self::Hidden)
    }

    /// Returns `true` when `Erased`.
    #[must_use]
    pub const fn is_erased(&self) -> bool {
        matches!(self, Self::Erased)
    }
}
