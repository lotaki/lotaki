//! Fixed-scale base-10 decimals and exact intermediate multiplication results.

use crate::error::{SchemaError, overflow_panic};
use lotaki_core::row::{checked_add_decimal, checked_mul_decimal_int, checked_sub_decimal};
use lotaki_store::key::{Decimal as CoreDecimal, KeyError};
use std::cmp::Ordering;
use std::fmt::{self, Display, Formatter};
use std::ops::{Add, Mul, Neg, Sub};
use std::str::FromStr;

const TEN_POW_38_LIMBS: [u64; 5] = [0x098a_2240_0000_0000, 0x4b3b_4ca8_5a86_c47a, 0, 0, 0];
const TEN_POW_76_LIMBS: [u64; 5] = [
    0,
    0x7775_a5f1_7195_1000,
    0x0764_b4ab_e865_2979,
    0x161b_cca7_1199_15b5,
    0,
];

const fn u128_to_limbs(value: u128) -> [u64; 2] {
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
    ] = value.to_le_bytes();
    [
        u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]),
        u64::from_le_bytes([b8, b9, b10, b11, b12, b13, b14, b15]),
    ]
}

const fn limbs_to_u128(lo: u64, hi: u64) -> u128 {
    let [a0, a1, a2, a3, a4, a5, a6, a7] = lo.to_le_bytes();
    let [b0, b1, b2, b3, b4, b5, b6, b7] = hi.to_le_bytes();
    u128::from_le_bytes([
        a0, a1, a2, a3, a4, a5, a6, a7, b0, b1, b2, b3, b4, b5, b6, b7,
    ])
}

fn mul_acc(acc: u64, x: u64, y: u64, carry: u64) -> (u64, u64) {
    let wide = u128::from(acc)
        .wrapping_add(u128::from(x).wrapping_mul(u128::from(y)))
        .wrapping_add(u128::from(carry));
    let [lo, hi] = u128_to_limbs(wide);
    (lo, hi)
}

fn mul_5x2(a: [u64; 5], b: [u64; 2]) -> [u64; 7] {
    let [a0, a1, a2, a3, a4] = a;
    let [b0, b1] = b;
    let (r0, c) = mul_acc(0, a0, b0, 0);
    let (r1, c) = mul_acc(0, a1, b0, c);
    let (r2, c) = mul_acc(0, a2, b0, c);
    let (r3, c) = mul_acc(0, a3, b0, c);
    let (r4, r5) = mul_acc(0, a4, b0, c);
    let (r1, c) = mul_acc(r1, a0, b1, 0);
    let (r2, c) = mul_acc(r2, a1, b1, c);
    let (r3, c) = mul_acc(r3, a2, b1, c);
    let (r4, c) = mul_acc(r4, a3, b1, c);
    let (r5, r6) = mul_acc(r5, a4, b1, c);
    [r0, r1, r2, r3, r4, r5, r6]
}

fn limbs_lt(a: [u64; 5], b: [u64; 5]) -> bool {
    let [a0, a1, a2, a3, a4] = a;
    let [b0, b1, b2, b3, b4] = b;
    [a4, a3, a2, a1, a0] < [b4, b3, b2, b1, b0]
}

fn div_limb_10(rem: u64, limb: u64) -> (u64, u64) {
    let wide = (u128::from(rem) << 64) | u128::from(limb);
    let [q_lo, _] = u128_to_limbs(wide.wrapping_div(10));
    let [r_lo, _] = u128_to_limbs(wide.wrapping_rem(10));
    (q_lo, r_lo)
}

fn div_rem_10(limbs: [u64; 5]) -> ([u64; 5], u8) {
    let [l0, l1, l2, l3, l4] = limbs;
    let (q4, r) = div_limb_10(0, l4);
    let (q3, r) = div_limb_10(r, l3);
    let (q2, r) = div_limb_10(r, l2);
    let (q1, r) = div_limb_10(r, l1);
    let (q0, r) = div_limb_10(r, l0);
    let [rem, ..] = r.to_le_bytes();
    ([q0, q1, q2, q3, q4], rem)
}

fn write_fixed_decimal(to: &mut Formatter<'_>, neg: bool, digits: &str, scale: u8) -> fmt::Result {
    let scale_len = usize::from(scale);
    let sign = if neg { "-" } else { "" };
    if scale_len == 0 {
        return write!(to, "{sign}{digits}");
    }
    if let Some((whole, frac)) = digits
        .len()
        .checked_sub(scale_len)
        .filter(|&i| i > 0)
        .and_then(|i| digits.split_at_checked(i))
    {
        return write!(to, "{sign}{whole}.{frac}");
    }
    let zeros = "0".repeat(scale_len.saturating_sub(digits.len()));
    write!(to, "{sign}0.{zeros}{digits}")
}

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
    pub fn from_unscaled(unscaled: i128) -> Result<Self, SchemaError> {
        CoreDecimal::new(unscaled, S)
            .map(|inner| Self { inner })
            .map_err(|_| SchemaError::Overflow)
    }

    /// Returns the unscaled `i128` coefficient.
    #[must_use]
    pub fn unscaled(self) -> i128 {
        self.inner.unscaled()
    }

    /// Checked addition returning `SchemaError::Overflow` past 38 digits.
    pub fn checked_add(self, rhs: Self) -> Result<Self, SchemaError> {
        checked_add_decimal(self.inner, rhs.inner)
            .map(|inner| Self { inner })
            .map_err(|_| SchemaError::Overflow)
    }

    /// Checked subtraction returning `SchemaError::Overflow` past 38 digits.
    pub fn checked_sub(self, rhs: Self) -> Result<Self, SchemaError> {
        checked_sub_decimal(self.inner, rhs.inner)
            .map(|inner| Self { inner })
            .map_err(|_| SchemaError::Overflow)
    }

    /// Checked negation.
    pub fn checked_neg(self) -> Result<Self, SchemaError> {
        Self::from_unscaled(self.unscaled().wrapping_neg())
    }

    /// Checked multiplication by an `i64` returning `SchemaError::Overflow` past 38 digits.
    pub fn checked_mul_int(self, rhs: i64) -> Result<Self, SchemaError> {
        checked_mul_decimal_int(self.inner, rhs)
            .map(|inner| Self { inner })
            .map_err(|_| SchemaError::Overflow)
    }

    /// Exact decimal-by-decimal product returned as `UnroundedDecimal`.
    #[must_use]
    pub fn times<const R: u8>(self, rhs: Decimal<R>) -> UnroundedDecimal
    where
        Scale<R>: ValidScale,
    {
        let a = self.unscaled();
        let b = rhs.unscaled();
        let [lo, hi] = u128_to_limbs(a.unsigned_abs());
        let [r0, r1, r2, r3, r4, _, _] =
            mul_5x2([lo, hi, 0, 0, 0], u128_to_limbs(b.unsigned_abs()));
        let neg = (a < 0) != (b < 0);
        UnroundedDecimal::from_limbs([r0, r1, r2, r3, r4], neg, S.wrapping_add(R))
    }

    /// Converts to the underlying `lotaki_store::key::Decimal`.
    #[must_use]
    pub fn to_core(self) -> CoreDecimal {
        self.inner
    }

    /// Converts from `lotaki_store::key::Decimal`, returning `SchemaError::ScaleMismatch` if `value.scale() != S`.
    pub fn from_core(value: CoreDecimal) -> Result<Self, SchemaError> {
        if value.scale() == S {
            Ok(Self { inner: value })
        } else {
            Err(SchemaError::ScaleMismatch {
                expected: S,
                found: value.scale(),
            })
        }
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
        let raw = self.unscaled();
        let digits = raw.unsigned_abs().to_string();
        write_fixed_decimal(to, raw < 0, &digits, S)
    }
}

impl<const S: u8> FromStr for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Err = SchemaError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        CoreDecimal::parse(text, S)
            .map(|inner| Self { inner })
            .map_err(|err| match err {
                KeyError::DecimalOverflow => SchemaError::Overflow,
                _ => SchemaError::InvalidDecimal,
            })
    }
}

impl<const S: u8> Add for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    #[track_caller]
    fn add(self, rhs: Self) -> Self::Output {
        match self.checked_add(rhs) {
            Ok(value) => value,
            Err(_) => overflow_panic(),
        }
    }
}

impl<const S: u8> Sub for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    #[track_caller]
    fn sub(self, rhs: Self) -> Self::Output {
        match self.checked_sub(rhs) {
            Ok(value) => value,
            Err(_) => overflow_panic(),
        }
    }
}

impl<const S: u8> Neg for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    /// Negates the decimal without overflow.
    ///
    /// Because `|unscaled| < 10^38 < i128::MAX`, negation always stays in range; `.unwrap_or(self)`
    /// is a total-function fallback required because `std::ops::Neg` cannot return `Result` and
    /// `check.sh` forbids `unwrap`, `expect`, and `panic`.
    fn neg(self) -> Self::Output {
        Self::from_unscaled(self.unscaled().wrapping_neg()).unwrap_or(self)
    }
}

impl<const S: u8> Mul<i64> for Decimal<S>
where
    Scale<S>: ValidScale,
{
    type Output = Self;

    #[track_caller]
    fn mul(self, rhs: i64) -> Self::Output {
        match self.checked_mul_int(rhs) {
            Ok(value) => value,
            Err(_) => overflow_panic(),
        }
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
    fn from_limbs(magnitude: [u64; 5], neg: bool, scale: u8) -> Self {
        Self {
            magnitude,
            neg: neg && magnitude != [0; 5],
            scale,
        }
    }

    fn round_to(self, target_scale: u8, half_away: bool) -> Result<i128, SchemaError> {
        let (mag, inc) = if target_scale > self.scale {
            let grow = u32::from(target_scale.wrapping_sub(self.scale));
            let factor = 10_u128.pow(grow);
            let [r0, r1, r2, r3, r4, r5, r6] = mul_5x2(self.magnitude, u128_to_limbs(factor));
            let low = [r0, r1, r2, r3, r4];
            if (r5 | r6) != 0 || !limbs_lt(low, TEN_POW_38_LIMBS) {
                return Err(SchemaError::Overflow);
            }
            (low, false)
        } else {
            let drop_digits = self.scale.wrapping_sub(target_scale);
            let mut mag = self.magnitude;
            let mut last_digit = 0_u8;
            let mut has_tail = false;
            for _ in 0..drop_digits {
                if last_digit != 0 {
                    has_tail = true;
                }
                let (q, rem) = div_rem_10(mag);
                mag = q;
                last_digit = rem;
            }
            if !limbs_lt(mag, TEN_POW_38_LIMBS) {
                return Err(SchemaError::Overflow);
            }
            let inc = last_digit > 5 || (last_digit == 5 && (half_away || !self.neg || has_tail));
            (mag, inc)
        };
        let [l0, l1, ..] = mag;
        let signed = limbs_to_u128(l0, l1)
            .wrapping_add(u128::from(inc))
            .cast_signed();
        Ok(if self.neg {
            signed.wrapping_neg()
        } else {
            signed
        })
    }

    fn checked_mul_raw(self, rhs_scale: u8, rhs_unscaled: i128) -> Result<Self, SchemaError> {
        let scale = self
            .scale
            .checked_add(rhs_scale)
            .filter(|&s| s <= 76)
            .ok_or(SchemaError::Overflow)?;
        let [r0, r1, r2, r3, r4, r5, r6] =
            mul_5x2(self.magnitude, u128_to_limbs(rhs_unscaled.unsigned_abs()));
        let low = [r0, r1, r2, r3, r4];
        if (r5 | r6) != 0 || !limbs_lt(low, TEN_POW_76_LIMBS) {
            return Err(SchemaError::Overflow);
        }
        Ok(Self::from_limbs(low, self.neg != (rhs_unscaled < 0), scale))
    }

    /// Returns the scale of this intermediate decimal.
    #[must_use]
    pub const fn scale(self) -> u8 {
        self.scale
    }

    /// Multiplies further; returns `SchemaError::Overflow` if `magnitude >= 10^76` or `scale > 76`.
    pub fn checked_mul<const R: u8>(self, rhs: Decimal<R>) -> Result<Self, SchemaError>
    where
        Scale<R>: ValidScale,
    {
        self.checked_mul_raw(R, rhs.unscaled())
    }

    /// Rounds to scale `S` using half-up (ties toward positive infinity).
    pub fn round_half_up<const S: u8>(self) -> Result<Decimal<S>, SchemaError>
    where
        Scale<S>: ValidScale,
    {
        self.round_to(S, false)
            .and_then(Decimal::<S>::from_unscaled)
    }

    /// Rounds to scale `S` using half away from zero.
    pub fn round_half_away_from_zero<const S: u8>(self) -> Result<Decimal<S>, SchemaError>
    where
        Scale<S>: ValidScale,
    {
        self.round_to(S, true).and_then(Decimal::<S>::from_unscaled)
    }
}

impl Display for UnroundedDecimal {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        if self.magnitude == [0; 5] {
            return write_fixed_decimal(to, false, "0", self.scale);
        }
        let mut mag = self.magnitude;
        let mut rev = Vec::with_capacity(76);
        while mag != [0; 5] {
            let (q, rem) = div_rem_10(mag);
            mag = q;
            rev.push(b'0'.wrapping_add(rem));
        }
        rev.reverse();
        let digits = String::from_utf8(rev).unwrap_or_default();
        write_fixed_decimal(to, self.neg, &digits, self.scale)
    }
}
