//! Calendar dates, UTC timestamps, and fixed-length durations.

use crate::error::{DateRangeError, DurationRangeError, SchemaError, overflow_panic};
use crate::zone::Zone;
use std::fmt::{self, Display, Formatter};
use std::ops::{Add, Sub};
use std::str::FromStr;

const MIN_DAYS: i32 = -719_162;
const MAX_DAYS: i32 = 2_932_896;
const MICROS_PER_SEC: i64 = 1_000_000;
const MICROS_PER_MIN: i64 = 60_000_000;
const MICROS_PER_HOUR: i64 = 3_600_000_000;
const MICROS_PER_DAY: i64 = 86_400_000_000;

const fn i32_to_i64(value: i32) -> i64 {
    let [b0, b1, b2, b3] = value.to_le_bytes();
    let fill = if value < 0 { 0xFF } else { 0x00 };
    i64::from_le_bytes([b0, b1, b2, b3, fill, fill, fill, fill])
}

/// Converts a proleptic Gregorian `(year, month, day)` to days since `1970-01-01`.
pub(crate) const fn days_from_civil(year: i64, month: u8, day: u8) -> i64 {
    let y = if month <= 2 {
        year.wrapping_sub(1)
    } else {
        year
    };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from_le_bytes([month, 0, 0, 0, 0, 0, 0, 0]);
    let d = i64::from_le_bytes([day, 0, 0, 0, 0, 0, 0, 0]);
    let mp = if m > 2 {
        m.wrapping_sub(3)
    } else {
        m.wrapping_add(9)
    };
    let doy = 153_i64
        .wrapping_mul(mp)
        .wrapping_add(2)
        .wrapping_div(5)
        .wrapping_add(d)
        .wrapping_sub(1);
    let doe = yoe
        .wrapping_mul(365)
        .wrapping_add(yoe.wrapping_div(4))
        .wrapping_sub(yoe.wrapping_div(100))
        .wrapping_add(doy);
    era.wrapping_mul(146_097)
        .wrapping_add(doe)
        .wrapping_sub(719_468)
}

/// Converts days since `1970-01-01` to proleptic Gregorian `(year, month, day)`.
pub(crate) const fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let era_q = days.div_euclid(146_097);
    let era_r = days.rem_euclid(146_097);
    let shifted = era_r.wrapping_add(719_468);
    let era = era_q.wrapping_add(shifted.div_euclid(146_097));
    let doe = shifted.rem_euclid(146_097);
    let yoe = doe
        .wrapping_sub(doe.wrapping_div(1_460))
        .wrapping_add(doe.wrapping_div(36_524))
        .wrapping_sub(doe.wrapping_div(146_096))
        .wrapping_div(365);
    let y = yoe.wrapping_add(era.wrapping_mul(400));
    let doy = doe.wrapping_sub(
        365_i64
            .wrapping_mul(yoe)
            .wrapping_add(yoe.wrapping_div(4))
            .wrapping_sub(yoe.wrapping_div(100)),
    );
    let mp = 5_i64.wrapping_mul(doy).wrapping_add(2).wrapping_div(153);
    let d = doy
        .wrapping_sub(153_i64.wrapping_mul(mp).wrapping_add(2).wrapping_div(5))
        .wrapping_add(1);
    let m = if mp < 10 {
        mp.wrapping_add(3)
    } else {
        mp.wrapping_sub(9)
    };
    let year = if m <= 2 { y.wrapping_add(1) } else { y };
    let [month, ..] = m.to_le_bytes();
    let [day, ..] = d.to_le_bytes();
    (year, month, day)
}

fn is_leap_year(year: i64) -> bool {
    year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

fn days_in_month(year: i64, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn ascii_digit(byte: u8) -> Option<u8> {
    byte.is_ascii_digit().then(|| byte.wrapping_sub(b'0'))
}

fn parse_two(hi: u8, lo: u8) -> Option<u8> {
    ascii_digit(hi)
        .zip(ascii_digit(lo))
        .map(|(h, l)| h.wrapping_mul(10).wrapping_add(l))
}

fn parse_four_year(a: u8, b: u8, c: u8, d: u8) -> Option<i32> {
    parse_two(a, b)
        .zip(parse_two(c, d))
        .map(|(hi, lo)| i32::from(hi).wrapping_mul(100).wrapping_add(i32::from(lo)))
}

const fn try_scaled(count: i64, unit: i64) -> Result<DurationSpan, DurationRangeError> {
    match count.checked_mul(unit) {
        Some(micros) => Ok(DurationSpan::from_micros(micros)),
        None => Err(DurationRangeError),
    }
}

#[track_caller]
fn unwrap_duration(res: Result<DurationSpan, DurationRangeError>) -> DurationSpan {
    match res {
        Ok(span) => span,
        Err(_) => overflow_panic(),
    }
}

/// Proleptic Gregorian calendar day stored as days since `1970-01-01` across years `1..=9999`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    days: i32,
}

impl Date {
    /// Constructs a validated calendar date in years `1..=9999`.
    pub fn from_ymd(year: i32, month: u8, day: u8) -> Result<Self, SchemaError> {
        let y = i64::from(year);
        let _jan1 = Self::from_days_since_epoch(
            i32::try_from(days_from_civil(y, 1, 1)).unwrap_or(i32::MAX),
        )?;
        if !(1..=days_in_month(y, month)).contains(&day) {
            return Err(SchemaError::InvalidDate);
        }
        let [d0, d1, d2, d3, ..] = days_from_civil(y, month, day).to_le_bytes();
        Ok(Self {
            days: i32::from_le_bytes([d0, d1, d2, d3]),
        })
    }

    /// Constructs a date from days since `1970-01-01`, returning `DateRangeError` outside years `1..=9999`.
    pub const fn from_days_since_epoch(days: i32) -> Result<Self, DateRangeError> {
        if days >= MIN_DAYS && days <= MAX_DAYS {
            Ok(Self { days })
        } else {
            Err(DateRangeError)
        }
    }

    /// Internal constructor emitted by `date!` after compile-time validation.
    #[doc(hidden)]
    #[must_use]
    pub const fn from_days_since_epoch_unchecked(days: i32) -> Self {
        Self { days }
    }

    /// Returns days since `1970-01-01`.
    #[must_use]
    pub const fn days_since_epoch(self) -> i32 {
        self.days
    }

    /// Returns `(year, month, day)`.
    #[must_use]
    pub const fn ymd(self) -> (i32, u8, u8) {
        let (y, m, d) = civil_from_days(i32_to_i64(self.days));
        let [y0, y1, y2, y3, ..] = y.to_le_bytes();
        (i32::from_le_bytes([y0, y1, y2, y3]), m, d)
    }

    /// Returns `23:59:59.999999` local time in `zone` converted to UTC, handling DST gaps and folds.
    pub fn end_of_day(self, zone: Zone) -> Result<Time, SchemaError> {
        Ok(Time::from_unix_micros(zone.end_of_day_utc(self.days)))
    }
}

impl Display for Date {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.ymd();
        write!(to, "{year:04}-{month:02}-{day:02}")
    }
}

impl FromStr for Date {
    type Err = SchemaError;

    /// Parses a fixed-width `YYYY-MM-DD` date.
    ///
    /// Length and ASCII digit syntax are validated before year bounds `1..=9999`
    /// (`SchemaError::DateOutOfRange`), which are validated before month and day validity
    /// (`SchemaError::InvalidDate`), matching `Date::from_ymd`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let Ok(raw) = <[u8; 10]>::try_from(text.as_bytes()) else {
            return Err(SchemaError::InvalidDate);
        };
        let [y0, y1, y2, y3, s0, m0, m1, s1, d0, d1] = raw;
        let Some(((year, month), day)) = (s0 == b'-' && s1 == b'-')
            .then(|| {
                parse_four_year(y0, y1, y2, y3)
                    .zip(parse_two(m0, m1))
                    .zip(parse_two(d0, d1))
            })
            .flatten()
        else {
            return Err(SchemaError::InvalidDate);
        };
        Self::from_ymd(year, month, day)
    }
}

/// UTC timestamp stored as `i64` microseconds since `1970-01-01T00:00:00Z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    micros: i64,
}

impl Time {
    /// Constructs a timestamp from Unix microseconds.
    #[must_use]
    pub const fn from_unix_micros(micros: i64) -> Self {
        Self { micros }
    }

    /// Returns Unix microseconds.
    #[must_use]
    pub const fn unix_micros(self) -> i64 {
        self.micros
    }

    /// Adds `span`, returning `SchemaError::Overflow` outside `i64`.
    pub fn checked_add(self, span: DurationSpan) -> Result<Self, SchemaError> {
        self.micros
            .checked_add(span.micros)
            .map(Self::from_unix_micros)
            .ok_or(SchemaError::Overflow)
    }

    /// Subtracts `span`, returning `SchemaError::Overflow` outside `i64`.
    pub fn checked_sub(self, span: DurationSpan) -> Result<Self, SchemaError> {
        self.micros
            .checked_sub(span.micros)
            .map(Self::from_unix_micros)
            .ok_or(SchemaError::Overflow)
    }

    /// Computes `self - earlier`, returning `SchemaError::Overflow` outside `i64`.
    pub fn checked_since(self, earlier: Time) -> Result<DurationSpan, SchemaError> {
        self.micros
            .checked_sub(earlier.micros)
            .map(DurationSpan::from_micros)
            .ok_or(SchemaError::Overflow)
    }
}

impl Display for Time {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let days = self.micros.div_euclid(MICROS_PER_DAY);
        let sod = self.micros.rem_euclid(MICROS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let secs = sod.wrapping_div(MICROS_PER_SEC);
        let frac = sod.wrapping_rem(MICROS_PER_SEC);
        let hour = secs.wrapping_div(3_600);
        let rem_secs = secs.wrapping_rem(3_600);
        let minute = rem_secs.wrapping_div(60);
        let second = rem_secs.wrapping_rem(60);
        let sign = if year < 0 { "-" } else { "" };
        let abs_year = year.unsigned_abs();
        let frac_part = if frac == 0 {
            String::new()
        } else {
            let frac_text = format!("{frac:06}");
            format!(".{}", frac_text.trim_end_matches('0'))
        };
        write!(
            to,
            "{sign}{abs_year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{frac_part}Z"
        )
    }
}

fn parse_rfc3339_year(bytes: &[u8]) -> Result<(i64, &[u8]), SchemaError> {
    let (neg_year, rest) = bytes
        .strip_prefix(b"-")
        .map_or((false, bytes), |r| (true, r));
    let Some((year_bytes, after_year)) = rest
        .iter()
        .position(|&b| b == b'-')
        .and_then(|pos| rest.split_at_checked(pos))
    else {
        return Err(SchemaError::InvalidTime);
    };
    if year_bytes.len() < 4 || (year_bytes.len() > 4 && year_bytes.first() == Some(&b'0')) {
        return Err(SchemaError::InvalidTime);
    }
    if !year_bytes.iter().all(u8::is_ascii_digit) {
        return Err(SchemaError::InvalidTime);
    }
    let year_abs = year_bytes.iter().fold(0_i64, |acc, &b| {
        acc.saturating_mul(10)
            .saturating_add(i64::from(b.wrapping_sub(b'0')))
    });
    if neg_year && year_abs == 0 {
        return Err(SchemaError::InvalidTime);
    }
    let year = if neg_year {
        year_abs.wrapping_neg()
    } else {
        year_abs
    };
    Ok((year, after_year))
}

struct ParsedDateTime<'a> {
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    tail: &'a [u8],
}

fn parse_rfc3339_datetime(year: i64, after_year: &[u8]) -> Option<ParsedDateTime<'_>> {
    after_year
        .split_first_chunk::<15>()
        .and_then(|(fixed, tail)| {
            let [
                b'-',
                m0,
                m1,
                b'-',
                d0,
                d1,
                b'T',
                h0,
                h1,
                b':',
                n0,
                n1,
                b':',
                s0,
                s1,
            ] = *fixed
            else {
                return None;
            };
            parse_two(m0, m1)
                .zip(parse_two(d0, d1))
                .zip(parse_two(h0, h1))
                .zip(parse_two(n0, n1))
                .zip(parse_two(s0, s1))
                .filter(|&((((m, d), h), n), s)| {
                    (1..=days_in_month(year, m)).contains(&d) && h <= 23 && n <= 59 && s <= 59
                })
                .map(|((((month, day), hour), minute), second)| ParsedDateTime {
                    month,
                    day,
                    hour,
                    minute,
                    second,
                    tail,
                })
        })
}

fn parse_rfc3339_frac(tail: &[u8]) -> Result<(i64, &[u8]), SchemaError> {
    let Some(after_dot) = tail.strip_prefix(b".") else {
        return Ok((0, tail));
    };
    let count = after_dot.iter().take_while(|b| b.is_ascii_digit()).count();
    if !(1..=6).contains(&count) {
        return Err(SchemaError::InvalidTime);
    }
    let (frac_bytes, rest) = after_dot
        .split_at_checked(count)
        .unwrap_or((&[], after_dot));
    let mut frac_micros = 0_i64;
    let mut mult = 100_000_i64;
    for &b in frac_bytes {
        let d = i64::from(b.wrapping_sub(b'0'));
        frac_micros = frac_micros.wrapping_add(d.wrapping_mul(mult));
        mult = mult.wrapping_div(10);
    }
    Ok((frac_micros, rest))
}

fn parse_rfc3339_offset(tail: &[u8]) -> Result<i64, SchemaError> {
    match tail {
        [b'Z'] => Ok(0),
        [sign @ (b'+' | b'-'), oh0, oh1, b':', om0, om1] => {
            let Some((oh, om)) = parse_two(*oh0, *oh1)
                .zip(parse_two(*om0, *om1))
                .filter(|&(oh, om)| oh <= 23 && om <= 59)
            else {
                return Err(SchemaError::InvalidTime);
            };
            let abs_off = i64::from(oh)
                .wrapping_mul(MICROS_PER_HOUR)
                .wrapping_add(i64::from(om).wrapping_mul(MICROS_PER_MIN));
            Ok(if *sign == b'+' {
                abs_off
            } else {
                abs_off.wrapping_neg()
            })
        }
        _ => Err(SchemaError::InvalidTime),
    }
}

impl FromStr for Time {
    type Err = SchemaError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (year, after_year) = parse_rfc3339_year(text.as_bytes())?;
        let Some(dt) = parse_rfc3339_datetime(year, after_year) else {
            return Err(SchemaError::InvalidTime);
        };
        let (frac_micros, tail) = parse_rfc3339_frac(dt.tail)?;
        let offset_micros = parse_rfc3339_offset(tail)?;
        if !(-290_309..=294_248).contains(&year) {
            return Err(SchemaError::Overflow);
        }
        let days = i128::from(days_from_civil(year, dt.month, dt.day));
        let tod = i128::from(dt.hour)
            .wrapping_mul(i128::from(MICROS_PER_HOUR))
            .wrapping_add(i128::from(dt.minute).wrapping_mul(i128::from(MICROS_PER_MIN)))
            .wrapping_add(i128::from(dt.second).wrapping_mul(i128::from(MICROS_PER_SEC)))
            .wrapping_add(i128::from(frac_micros));
        let total = days
            .wrapping_mul(i128::from(MICROS_PER_DAY))
            .wrapping_add(tod)
            .wrapping_sub(i128::from(offset_micros));
        let micros = i64::try_from(total).map_err(|_| SchemaError::Overflow)?;
        Ok(Self { micros })
    }
}

impl Add<DurationSpan> for Time {
    type Output = Self;

    #[track_caller]
    fn add(self, span: DurationSpan) -> Self::Output {
        match self.checked_add(span) {
            Ok(value) => value,
            Err(_) => overflow_panic(),
        }
    }
}

impl Sub<DurationSpan> for Time {
    type Output = Self;

    #[track_caller]
    fn sub(self, span: DurationSpan) -> Self::Output {
        match self.checked_sub(span) {
            Ok(value) => value,
            Err(_) => overflow_panic(),
        }
    }
}

impl Sub<Time> for Time {
    type Output = DurationSpan;

    #[track_caller]
    fn sub(self, earlier: Time) -> Self::Output {
        match self.checked_since(earlier) {
            Ok(span) => span,
            Err(_) => overflow_panic(),
        }
    }
}

/// Fixed signed duration stored in microseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DurationSpan {
    micros: i64,
}

impl DurationSpan {
    /// Constructs a duration from microseconds.
    #[must_use]
    pub const fn from_micros(micros: i64) -> Self {
        Self { micros }
    }

    /// Returns microseconds.
    #[must_use]
    pub const fn as_micros(self) -> i64 {
        self.micros
    }
}

/// Converts whole days into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_days(count: i64) -> Result<DurationSpan, DurationRangeError> {
    try_scaled(count, MICROS_PER_DAY)
}

/// Converts whole hours into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_hours(count: i64) -> Result<DurationSpan, DurationRangeError> {
    try_scaled(count, MICROS_PER_HOUR)
}

/// Converts whole minutes into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_minutes(count: i64) -> Result<DurationSpan, DurationRangeError> {
    try_scaled(count, MICROS_PER_MIN)
}

/// Converts whole seconds into a `DurationSpan`, returning `DurationRangeError` on overflow.
pub const fn try_seconds(count: i64) -> Result<DurationSpan, DurationRangeError> {
    try_scaled(count, MICROS_PER_SEC)
}

/// Converts whole days into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
#[track_caller]
pub fn days(count: i64) -> DurationSpan {
    unwrap_duration(try_days(count))
}

/// Converts whole hours into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
#[track_caller]
pub fn hours(count: i64) -> DurationSpan {
    unwrap_duration(try_hours(count))
}

/// Converts whole minutes into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
#[track_caller]
pub fn minutes(count: i64) -> DurationSpan {
    unwrap_duration(try_minutes(count))
}

/// Converts whole seconds into a `DurationSpan`, panicking on `i64` microsecond overflow.
#[must_use]
#[track_caller]
pub fn seconds(count: i64) -> DurationSpan {
    unwrap_duration(try_seconds(count))
}
