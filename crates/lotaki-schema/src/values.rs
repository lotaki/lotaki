//! Typed row identifiers, foreign-key links, and guarded field wrappers.

use crate::error::SchemaError;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::fmt::{self, Debug, Display, Formatter};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

const ENTROPY_POOL_BYTES: usize = 512;

static ID_STATE: AtomicU64 = AtomicU64::new(0);
static NEXT_POOL_ID: AtomicU64 = AtomicU64::new(1);

struct EntropyPool {
    buf: [u8; ENTROPY_POOL_BYTES],
    pos: usize,
    refills: u64,
}

impl EntropyPool {
    fn refill(&mut self) {
        let _ok = File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(&mut self.buf))
            .is_ok();
        self.refills = self.refills.wrapping_add(1);
        let mut state = current_unix_nanos()
            ^ u64::from(std::process::id()).rotate_left(32)
            ^ NEXT_POOL_ID
                .fetch_add(1, AtomicOrdering::Relaxed)
                .rotate_left(17)
            ^ self.refills.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let (chunks, _) = self.buf.as_chunks_mut::<8>();
        for chunk in chunks {
            let mixed = splitmix64(&mut state).to_le_bytes();
            for (dst, src) in chunk.iter_mut().zip(mixed) {
                *dst ^= src;
            }
        }
        self.pos = 0;
    }

    fn next_8(&mut self) -> [u8; 8] {
        if self.pos >= ENTROPY_POOL_BYTES {
            self.refill();
        }
        let out = self
            .buf
            .get(self.pos..self.pos.wrapping_add(8))
            .and_then(|slice| <[u8; 8]>::try_from(slice).ok())
            .unwrap_or([0_u8; 8]);
        self.pos = self.pos.wrapping_add(8);
        out
    }
}

thread_local! {
    static ENTROPY_POOL: RefCell<EntropyPool> = const {
        RefCell::new(EntropyPool {
            buf: [0_u8; ENTROPY_POOL_BYTES],
            pos: ENTROPY_POOL_BYTES,
            refills: 0,
        })
    };
}

fn current_unix_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let [m0, m1, m2, m3, m4, m5, ..] = millis.to_le_bytes();
    u64::from_le_bytes([m0, m1, m2, m3, m4, m5, 0, 0])
}

fn current_unix_nanos() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let [n0, n1, n2, n3, n4, n5, n6, n7, ..] = nanos.to_le_bytes();
    u64::from_le_bytes([n0, n1, n2, n3, n4, n5, n6, n7])
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn next_random_bytes() -> [u8; 8] {
    ENTROPY_POOL.with(|pool| pool.borrow_mut().next_8())
}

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
    /// The timestamp prefix and sub-millisecond sequence share a single packed `AtomicU64`
    /// `(ms << 12) | seq` updated via `try_update`. Whenever live Unix milliseconds exceed the
    /// stored millisecond (`prev >> 12`), the state resets to `(now_ms << 12) | seq_seed` using a
    /// random value in `0..=2047` drawn separately from the payload random bytes. Otherwise the
    /// packed value increments by 1 so sequential identifiers strictly increase even beyond 4,096
    /// identifiers per millisecond and never move backward. Random bytes come from a thread-local
    /// 512-byte `/dev/urandom` pool (refilled once per 32 identifiers per thread) mixed by XOR
    /// with `SplitMix64` output seeded from Unix nanoseconds, process ID, a process-wide pool ID,
    /// and a per-thread refill counter.
    #[must_use]
    pub fn new() -> Self {
        let now_ms = current_unix_ms();
        let seq_seed = u64::from_le_bytes(next_random_bytes()) & 0x07FF;
        let mut tick = 0_u64;
        let _updated = ID_STATE
            .try_update(AtomicOrdering::AcqRel, AtomicOrdering::Acquire, |prev| {
                let next = if now_ms > (prev >> 12) {
                    (now_ms << 12) | seq_seed
                } else {
                    prev.wrapping_add(1)
                };
                tick = next;
                Some(next)
            })
            .is_ok();
        let [_, _, t0, t1, t2, t3, t4, t5] = (tick >> 12).to_be_bytes();
        let [_, _, _, _, _, _, s_hi, s_lo] = tick.to_be_bytes();
        let [r0, r1, r2, r3, r4, r5, r6, r7] = next_random_bytes();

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
            r4,
            r5,
            r6,
            r7,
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
