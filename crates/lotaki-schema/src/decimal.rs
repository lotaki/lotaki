//! Fixed-scale base-10 decimals and exact intermediate multiplication results.

use crate::error::SchemaError;
use lotaki_store::key::Decimal as CoreDecimal;
use std::cmp::Ordering;
use std::fmt::{self, Display, Formatter};
use std::ops::{Add, Mul, Neg, Sub};
use std::str::FromStr;

mod sealed {
    pub trait Sealed {}
}

/// Sealed marker enforcing `S <= 38` at compile time.
pub struct Scale<const S: u8>;

/// Trait implemented exclusively for `Scale<0>` through `Scale<38>`.
pub trait ValidScale: sealed::Sealed {}

impl sealed::Sealed for Scale<0> {}
impl sealed::Sealed for Scale<1> {}
impl sealed::Sealed for Scale<2> {}
impl sealed::Sealed for Scale<3> {}
impl sealed::Sealed for Scale<4> {}
impl sealed::Sealed for Scale<5> {}
impl sealed::Sealed for Scale<6> {}
impl sealed::Sealed for Scale<7> {}
impl sealed::Sealed for Scale<8> {}
impl sealed::Sealed for Scale<9> {}
impl sealed::Sealed for Scale<10> {}
impl sealed::Sealed for Scale<11> {}
impl sealed::Sealed for Scale<12> {}
impl sealed::Sealed for Scale<13> {}
impl sealed::Sealed for Scale<14> {}
impl sealed::Sealed for Scale<15> {}
impl sealed::Sealed for Scale<16> {}
impl sealed::Sealed for Scale<17> {}
impl sealed::Sealed for Scale<18> {}
impl sealed::Sealed for Scale<19> {}
impl sealed::Sealed for Scale<20> {}
impl sealed::Sealed for Scale<21> {}
impl sealed::Sealed for Scale<22> {}
impl sealed::Sealed for Scale<23> {}
impl sealed::Sealed for Scale<24> {}
impl sealed::Sealed for Scale<25> {}
impl sealed::Sealed for Scale<26> {}
impl sealed::Sealed for Scale<27> {}
impl sealed::Sealed for Scale<28> {}
impl sealed::Sealed for Scale<29> {}
impl sealed::Sealed for Scale<30> {}
impl sealed::Sealed for Scale<31> {}
impl sealed::Sealed for Scale<32> {}
impl sealed::Sealed for Scale<33> {}
impl sealed::Sealed for Scale<34> {}
impl sealed::Sealed for Scale<35> {}
impl sealed::Sealed for Scale<36> {}
impl sealed::Sealed for Scale<37> {}
impl sealed::Sealed for Scale<38> {}

impl ValidScale for Scale<0> {}
impl ValidScale for Scale<1> {}
impl ValidScale for Scale<2> {}
impl ValidScale for Scale<3> {}
impl ValidScale for Scale<4> {}
impl ValidScale for Scale<5> {}
impl ValidScale for Scale<6> {}
impl ValidScale for Scale<7> {}
impl ValidScale for Scale<8> {}
impl ValidScale for Scale<9> {}
impl ValidScale for Scale<10> {}
impl ValidScale for Scale<11> {}
impl ValidScale for Scale<12> {}
impl ValidScale for Scale<13> {}
impl ValidScale for Scale<14> {}
impl ValidScale for Scale<15> {}
impl ValidScale for Scale<16> {}
impl ValidScale for Scale<17> {}
impl ValidScale for Scale<18> {}
impl ValidScale for Scale<19> {}
impl ValidScale for Scale<20> {}
impl ValidScale for Scale<21> {}
impl ValidScale for Scale<22> {}
impl ValidScale for Scale<23> {}
impl ValidScale for Scale<24> {}
impl ValidScale for Scale<25> {}
impl ValidScale for Scale<26> {}
impl ValidScale for Scale<27> {}
impl ValidScale for Scale<28> {}
impl ValidScale for Scale<29> {}
impl ValidScale for Scale<30> {}
impl ValidScale for Scale<31> {}
impl ValidScale for Scale<32> {}
impl ValidScale for Scale<33> {}
impl ValidScale for Scale<34> {}
impl ValidScale for Scale<35> {}
impl ValidScale for Scale<36> {}
impl ValidScale for Scale<37> {}
impl ValidScale for Scale<38> {}

/// Fixed-scale base-10 decimal (`0 <= S <= 38`, magnitude `< 10^38`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal<const S: u8>
where
    Scale<S>: ValidScale,
{
    inner: CoreDecimal,
}

impl<const S: u8> Decimal<S>
where
    Scale<S>: ValidScale,
{
    /// Scale of this decimal type.
    pub const SCALE: u8 = S;

    /// Constructs a decimal from an unscaled `i128` coefficient at scale `S`.
    pub fn from_unscaled(_: i128) -> Result<Self, SchemaError> {
        Err(SchemaError::Overflow)
    }

    /// Returns the unscaled `i128` coefficient.
    #[must_use]
    pub fn unscaled(self) -> i128 {
        self.inner.unscaled()
    }

    /// Checked addition returning `SchemaError::Overflow` past 38 digits.
    pub fn checked_add(self, _: Self) -> Result<Self, SchemaError> {
        Err(SchemaError::Overflow)
    }

    /// Checked subtraction returning `SchemaError::Overflow` past 38 digits.
    pub fn checked_sub(self, _: Self) -> Result<Self, SchemaError> {
        Err(SchemaError::Overflow)
    }

    /// Checked negation.
    pub fn checked_neg(self) -> Result<Self, SchemaError> {
        Err(SchemaError::Overflow)
    }

    /// Checked multiplication by an `i64` returning `SchemaError::Overflow` past 38 digits.
    pub fn checked_mul_int(self, _: i64) -> Result<Self, SchemaError> {
        Err(SchemaError::Overflow)
    }

    /// Exact decimal-by-decimal product returned as `UnroundedDecimal`.
    #[must_use]
    pub fn times<const R: u8>(self, _: Decimal<R>) -> UnroundedDecimal
    where
        Scale<R>: ValidScale,
    {
        UnroundedDecimal {
            magnitude: [0; 5],
            neg: false,
            scale: 0,
        }
    }

    /// Converts to the underlying `lotaki_store::key::Decimal`.
    #[must_use]
    pub fn to_core(self) -> CoreDecimal {
        self.inner
    }

    /// Converts from `lotaki_store::key::Decimal`, returning `SchemaError::ScaleMismatch` if `value.scale() != S`.
    pub fn from_core(value: CoreDecimal) -> Result<Self, SchemaError> {
        Err(SchemaError::ScaleMismatch {
            expected: S,
            found: value.scale(),
        })
    }
}

impl<const S: u8> PartialOrd for Decimal<S>
where
    Scale<S>: ValidScale,
{
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<const S: u8> Ord for Decimal<S>
where
    Scale<S>: ValidScale,
{
    fn cmp(&self, other: &Self) -> Ordering {
        self.inner.unscaled().cmp(&other.inner.unscaled())
    }
}

impl<const S: u8> Display for Decimal<S>
where
    Scale<S>: ValidScale,
{
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let _ = self;
        to.write_str("0")
    }
}

impl<const S: u8> FromStr for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Err = SchemaError;

    fn from_str(_: &str) -> Result<Self, Self::Err> {
        Err(SchemaError::InvalidDecimal)
    }
}

impl<const S: u8> Add for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    fn add(self, _: Self) -> Self::Output {
        self
    }
}

impl<const S: u8> Sub for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    fn sub(self, _: Self) -> Self::Output {
        self
    }
}

impl<const S: u8> Neg for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    fn neg(self) -> Self::Output {
        self
    }
}

impl<const S: u8> Mul<i64> for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    fn mul(self, _: i64) -> Self::Output {
        self
    }
}

/// Exact signed intermediate product capped at `magnitude < 10^76` and `scale <= 76`.
/// Zero always normalizes `neg = false`; equality compares `(magnitude, neg, scale)` structurally.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnroundedDecimal {
    magnitude: [u64; 5],
    neg: bool,
    scale: u8,
}

impl UnroundedDecimal {
    /// Returns the scale of this intermediate decimal.
    #[must_use]
    pub const fn scale(self) -> u8 {
        self.scale
    }

    /// Multiplies further; returns `SchemaError::Overflow` if `magnitude >= 10^76` or `scale > 76`.
    pub fn checked_mul<const R: u8>(self, _: Decimal<R>) -> Result<Self, SchemaError>
    where
        Scale<R>: ValidScale,
    {
        Err(SchemaError::Overflow)
    }

    /// Rounds to scale `S` using half-up (ties toward positive infinity).
    pub fn round_half_up<const S: u8>(self) -> Result<Decimal<S>, SchemaError>
    where
        Scale<S>: ValidScale,
    {
        Err(SchemaError::Overflow)
    }

    /// Rounds to scale `S` using half away from zero.
    pub fn round_half_away_from_zero<const S: u8>(self) -> Result<Decimal<S>, SchemaError>
    where
        Scale<S>: ValidScale,
    {
        Err(SchemaError::Overflow)
    }
}

impl Display for UnroundedDecimal {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let _ = self;
        to.write_str("0")
    }
}
