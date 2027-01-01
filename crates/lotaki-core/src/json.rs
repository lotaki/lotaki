//! Canonical JSON value encoding and strict RFC 8259 parsing.

use crate::row::{
    RowError as E, TEN_POW_38, ensure, put_bytes, put_minimal_signed, put_var_i64, put_var_u64,
    take_bytes, take_count, take_minimal_signed, take_var_i64, take_var_u64, to_len, usize_len,
};
use JsonValue as J;
use lotaki_store::key::Decimal;
use std::cmp::Ordering::{self, Equal, Greater, Less};
use std::collections::BTreeMap;

const MAX_DEPTH: usize = 100;

/// JSON value matching `format.md#values` tags 0 to 8.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    /// JSON `null` (tag `0`).
    Null,
    /// JSON boolean (`false` is tag `1`, `true` is tag `2`).
    Bool(bool),
    /// Signed 64-bit integer (tag `3`).
    Int(i64),
    /// Finite IEEE-754 floating-point number (tag `4`).
    Float(f64),
    /// Exact base-10 decimal (`unscaled * 10^-scale`, tag `5`).
    Decimal {
        /// Signed unscaled coefficient.
        unscaled: i128,
        /// Number of digits after the decimal point.
        scale: u8,
    },
    /// Raw UTF-8 text without NFC normalization (tag `6`).
    Text(String),
    /// Ordered list of JSON values (tag `7`).
    List(Vec<JsonValue>),
    /// Object entries sorted by UTF-8 key bytes with unique names (tag `8`).
    Object(Vec<(String, JsonValue)>),
}

fn lo32(v: u64) -> u32 {
    let [b0, b1, b2, b3, ..] = v.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

#[derive(Clone)]
struct Big(Vec<u32>);

impl Big {
    fn trim(&mut self) {
        while self.0.last() == Some(&0) {
            let _ = self.0.pop();
        }
    }
    fn u64(v: u64) -> Self {
        Self(if v >> 32 == 0 {
            vec![lo32(v)]
        } else {
            vec![lo32(v), lo32(v >> 32)]
        })
    }
    fn mul_add(&mut self, mul: u32, mut carry: u32) {
        for x in &mut self.0 {
            let p = u64::from(*x)
                .wrapping_mul(u64::from(mul))
                .wrapping_add(u64::from(carry));
            *x = lo32(p);
            carry = lo32(p >> 32);
        }
        if carry != 0 {
            self.0.push(carry);
        }
    }
    fn digits(ds: &[u8]) -> Self {
        ds.iter().fold(Self(Vec::new()), |mut a, &b| {
            a.mul_add(10, u32::from(b.wrapping_sub(b'0')));
            a
        })
    }
    fn mul_p10(&mut self, mut exp: u32) {
        while exp > 0 {
            let k = exp.min(9);
            self.mul_add(10_u32.pow(k), 0);
            exp = exp.wrapping_sub(k);
        }
    }
    fn shl(&mut self, bits: u32) {
        let (whole, rem) = (to_len(u64::from(bits >> 5)), bits & 31);
        let mut carry = 0_u32;
        for x in &mut self.0 {
            let next = x.checked_shr(32_u32.wrapping_sub(rem)).unwrap_or(0);
            *x = (*x << rem) | carry;
            carry = next;
        }
        if carry != 0 {
            self.0.push(carry);
        }
        self.0.splice(0..0, std::iter::repeat_n(0, whole));
    }
    fn cmp_b(&self, o: &Self) -> Ordering {
        let (a, b) = (&self.0, &o.0);
        a.len()
            .cmp(&b.len())
            .then_with(|| a.iter().rev().cmp(b.iter().rev()))
    }
    fn diff(&self, o: &Self) -> Self {
        let (big, sm) = if self.cmp_b(o) == Less {
            (o, self)
        } else {
            (self, o)
        };
        let (mut out, mut br) = (Vec::with_capacity(big.0.len()), 0_i64);
        for (i, &a) in big.0.iter().enumerate() {
            let d = i64::from(a)
                .wrapping_sub(i64::from(sm.0.get(i).copied().unwrap_or(0)))
                .wrapping_sub(br);
            br = i64::from(d < 0);
            out.push(lo32(d.wrapping_add(br << 32).cast_unsigned()));
        }
        let mut r = Self(out);
        r.trim();
        r
    }
}

fn scale(mut v: Big, p10: i32, p2: i32) -> Big {
    if p10 > 0 {
        v.mul_p10(p10.cast_unsigned());
    }
    if p2 > 0 {
        v.shl(p2.cast_unsigned());
    }
    v
}

fn canon_f64(neg: bool, ds: &[u8], adj: i32) -> Option<f64> {
    let mut s = if neg { "-".to_owned() } else { String::new() };
    s.extend(ds.iter().map(|&b| char::from(b)));
    s.push_str(&format!("e{adj}"));
    let signed: f64 = s.parse().unwrap_or(0.0);
    let val = signed.abs();
    (val.is_finite() && val != 0.0).then_some(())?;
    let bits = val.to_bits();
    let (eb, frac) = (lo32((bits >> 52) & 0x7FF), bits & ((1_u64 << 52) - 1));
    let (m, e2) = if eb == 0 {
        (frac, -1074)
    } else {
        (frac | (1 << 52), eb.cast_signed().wrapping_sub(1075))
    };
    let ctr = m << 2;
    let lo_n = ctr.wrapping_sub(if frac == 0 && eb > 1 { 1 } else { 2 });
    let (hi_n, inc, p2) = (ctr.wrapping_add(2), m & 1 == 0, e2.wrapping_sub(2));
    let (na, np) = (adj.wrapping_neg(), p2.wrapping_neg());
    let (lo, hi) = (scale(Big::u64(lo_n), na, p2), scale(Big::u64(hi_n), na, p2));
    let edge = |o: Ordering| o == Greater || (inc && o == Equal);
    let has = |x: &Big| edge(x.cmp_b(&lo)) && edge(hi.cmp_b(x));
    let (&last, pre) = ds.split_last().unwrap_or((&b'0', &[]));
    if !pre.is_empty() {
        let mut ql = Big::digits(pre);
        let mut q = ql.clone();
        ql.mul_add(10, 0);
        q.mul_add(1, 1);
        q.mul_add(10, 0);
        if has(&scale(ql, adj, np)) || has(&scale(q, adj, np)) {
            return None;
        }
    }
    let lhs = scale(Big::digits(ds), adj, np);
    let unit = scale(Big(vec![1]), adj, np);
    let ctr_s = scale(Big::u64(ctr), na, p2);
    let nb_d = match lhs.cmp_b(&ctr_s) {
        Equal => return Some(signed),
        Greater => lhs.diff(&lo),
        Less => hi.diff(&lhs),
    };
    if !edge(nb_d.cmp_b(&unit)) {
        return Some(signed);
    }
    let mut d2 = lhs.diff(&ctr_s);
    d2.shl(1);
    let c = d2.cmp_b(&unit);
    (c == Less || (c == Equal && (last.wrapping_sub(b'0') & 1) == 0)).then_some(signed)
}

fn trim_z(mut s: &[u8], lead: bool) -> &[u8] {
    while let Some((&b'0', r)) = if lead {
        s.split_first()
    } else {
        s.split_last()
    } {
        s = r;
    }
    s
}
fn parse_u128(ds: &[u8]) -> u128 {
    ds.iter().fold(0, |a, &b| {
        a.wrapping_mul(10)
            .wrapping_add(u128::from(b.wrapping_sub(b'0')))
    })
}
fn sign_i128(neg: bool, mag: u128) -> i128 {
    let v = mag.cast_signed();
    if neg { v.wrapping_neg() } else { v }
}
fn check_f64(f: f64) -> Result<f64, E> {
    ensure(!f.is_nan(), E::Nan)?;
    ensure(f.is_finite(), E::Overflow)?;
    Ok(f)
}
fn push_head(tag: u8, len: usize, out: &mut Vec<u8>) {
    out.push(tag);
    put_var_u64(usize_len(len), out);
}
fn push_f64(f: f64, out: &mut Vec<u8>) {
    out.extend(std::iter::once(4).chain(f.to_bits().to_be_bytes()));
}
fn push_dec(u: i128, scale: u8, out: &mut Vec<u8>) {
    let mut buf = Vec::new();
    put_minimal_signed(u, &mut buf);
    out.push(5);
    put_var_u64(u64::from(scale), out);
    put_bytes(&buf, out);
}
fn check_dec(u: i128, sc: u8) -> Result<(), E> {
    ensure(sc <= Decimal::MAX_SCALE, E::Overflow)?;
    ensure(
        u != 0 && (sc == 0 || u.wrapping_rem(10) != 0),
        E::NonCanonical,
    )?;
    let mag = u.unsigned_abs();
    ensure(mag < TEN_POW_38, E::Overflow)?;
    let t = mag.to_string();
    let st = trim_z(t.as_bytes(), false);
    let adj = i32::try_from(t.len().wrapping_sub(st.len()))
        .unwrap_or(0)
        .wrapping_sub(i32::from(sc));
    ensure(canon_f64(false, st, adj).is_none(), E::NonCanonical)
}

fn enc_into(v: &J, d: usize, out: &mut Vec<u8>) -> Result<(), E> {
    let nd = d.wrapping_add(1);
    match v {
        J::Null => out.push(0),
        J::Bool(b) => out.push(1_u8.wrapping_add(u8::from(*b))),
        J::Int(n) => {
            out.push(3);
            put_var_i64(*n, out);
        }
        J::Float(f) => push_f64(check_f64(*f)?, out),
        J::Decimal { unscaled, scale } => {
            check_dec(*unscaled, *scale)?;
            push_dec(*unscaled, *scale, out);
        }
        J::Text(s) => {
            out.push(6);
            put_bytes(s.as_bytes(), out);
        }
        J::List(items) => {
            ensure(d < MAX_DEPTH, E::TooDeep)?;
            push_head(7, items.len(), out);
            for x in items {
                enc_into(x, nd, out)?;
            }
        }
        J::Object(es) => {
            ensure(d < MAX_DEPTH, E::TooDeep)?;
            let mut s: Vec<_> = es.iter().map(|(k, v)| (k.as_bytes(), v)).collect();
            s.sort_by_key(|&(k, _)| k);
            let mut prev = None;
            for &(k, _) in &s {
                ensure(prev != Some(k), E::DuplicateJsonKey)?;
                prev = Some(k);
            }
            push_head(8, s.len(), out);
            for (k, x) in s {
                put_bytes(k, out);
                enc_into(x, nd, out)?;
            }
        }
    }
    Ok(())
}

/// Encodes a canonical `JsonValue` into bytes, refusing non-canonical values.
pub fn encode_json(value: &JsonValue) -> Result<Vec<u8>, E> {
    let mut out = Vec::new();
    enc_into(value, 0, &mut out)?;
    Ok(out)
}

fn take_str<'a>(input: &mut &'a [u8]) -> Result<(&'a [u8], &'a str), E> {
    let b = take_bytes(input)?;
    Ok((b, std::str::from_utf8(b).map_err(|_| E::InvalidUtf8)?))
}

fn dec_from(input: &mut &[u8], d: usize) -> Result<JsonValue, E> {
    let (&tag, rest) = input.split_first().ok_or(E::Truncated)?;
    *input = rest;
    let nd = d.wrapping_add(1);
    match tag {
        0 => Ok(J::Null),
        1 | 2 => Ok(J::Bool(tag == 2)),
        3 => take_var_i64(input).map(J::Int),
        4 => {
            let (raw, tail) = input.split_first_chunk::<8>().ok_or(E::Truncated)?;
            *input = tail;
            check_f64(f64::from_be_bytes(*raw)).map(J::Float)
        }
        5 => {
            let sc = take_var_u64(input)?;
            ensure(sc <= u64::from(Decimal::MAX_SCALE), E::Overflow)?;
            let scale = u8::try_from(sc).unwrap_or(0);
            let unscaled = take_minimal_signed(take_bytes(input)?)?;
            check_dec(unscaled, scale)?;
            Ok(J::Decimal { unscaled, scale })
        }
        6 => take_str(input).map(|(_, s)| J::Text(s.to_owned())),
        7 => {
            ensure(d < MAX_DEPTH, E::TooDeep)?;
            let n = take_count(input, 0)?;
            (0..n)
                .try_fold(Vec::with_capacity(n), |mut v, _| {
                    v.push(dec_from(input, nd)?);
                    Ok(v)
                })
                .map(J::List)
        }
        8 => {
            ensure(d < MAX_DEPTH, E::TooDeep)?;
            let n = take_count(input, 1)?;
            let (mut es, mut prev) = (Vec::with_capacity(n), None::<&[u8]>);
            for _ in 0..n {
                let (kb, key) = take_str(input)?;
                if let Some(p) = prev {
                    ensure(kb != p, E::DuplicateJsonKey)?;
                    ensure(kb > p, E::NonCanonical)?;
                }
                prev = Some(kb);
                es.push((key.to_owned(), dec_from(input, nd)?));
            }
            Ok(J::Object(es))
        }
        _ => Err(E::BadJsonTag),
    }
}

/// Decodes canonical JSON bytes into a `JsonValue`, refusing non-canonical input.
pub fn decode_json(bytes: &[u8]) -> Result<JsonValue, E> {
    let mut rest = bytes;
    let value = dec_from(&mut rest, 0)?;
    ensure(rest.is_empty(), E::TrailingBytes)?;
    Ok(value)
}

fn skip_ws(input: &mut &[u8]) {
    while let Some((&(b' ' | b'\t' | b'\r' | b'\n'), r)) = input.split_first() {
        *input = r;
    }
}
fn expect(input: &mut &[u8], want: u8) -> Result<(), E> {
    let (&b, r) = input.split_first().ok_or(E::BadJsonSyntax)?;
    ensure(b == want, E::BadJsonSyntax)?;
    *input = r;
    Ok(())
}
fn parse_items<T>(
    input: &mut &[u8],
    close: u8,
    mut next: impl FnMut(&mut &[u8]) -> Result<T, E>,
) -> Result<Vec<T>, E> {
    skip_ws(input);
    let mut out = Vec::new();
    if let Some(t) = input.strip_prefix(std::slice::from_ref(&close)) {
        *input = t;
        return Ok(out);
    }
    loop {
        skip_ws(input);
        out.push(next(input)?);
        skip_ws(input);
        let (&sep, r) = input.split_first().ok_or(E::BadJsonSyntax)?;
        *input = r;
        if sep == close {
            return Ok(out);
        }
        ensure(sep == b',', E::BadJsonSyntax)?;
    }
}
fn hex4(input: &mut &[u8]) -> Result<u16, E> {
    let (&bs, r) = input.split_first_chunk::<4>().ok_or(E::BadJsonSyntax)?;
    *input = r;
    bs.iter().try_fold(0_u16, |a, &b| {
        let n = match b {
            b'0'..=b'9' => u16::from(b.wrapping_sub(b'0')),
            b'a'..=b'f' => u16::from(b.wrapping_sub(b'a')).wrapping_add(10),
            b'A'..=b'F' => u16::from(b.wrapping_sub(b'A')).wrapping_add(10),
            _ => return Err(E::BadJsonSyntax),
        };
        Ok((a << 4) | n)
    })
}
fn parse_str(input: &mut &[u8]) -> Result<Vec<u8>, E> {
    expect(input, b'"')?;
    let mut out = Vec::new();
    loop {
        let (&b, r) = input.split_first().ok_or(E::BadJsonSyntax)?;
        *input = r;
        match b {
            b'"' => return Ok(out),
            0x00..=0x1F => return Err(E::BadJsonSyntax),
            b'\\' => {
                let (&e, after) = input.split_first().ok_or(E::BadJsonSyntax)?;
                *input = after;
                if e == b'u' {
                    let u1 = hex4(input)?;
                    let cp = if (0xD800..=0xDBFF).contains(&u1) {
                        expect(input, b'\\')?;
                        expect(input, b'u')?;
                        let u2 = hex4(input)?;
                        ensure((0xDC00..=0xDFFF).contains(&u2), E::BadJsonSyntax)?;
                        0x1_0000_u32
                            .wrapping_add(u32::from(u1.wrapping_sub(0xD800)) << 10)
                            .wrapping_add(u32::from(u2.wrapping_sub(0xDC00)))
                    } else {
                        ensure(!(0xDC00..=0xDFFF).contains(&u1), E::BadJsonSyntax)?;
                        u32::from(u1)
                    };
                    let mut buf = [0_u8; 4];
                    out.extend_from_slice(
                        char::from_u32(cp)
                            .unwrap_or('\0')
                            .encode_utf8(&mut buf)
                            .as_bytes(),
                    );
                } else {
                    let i = b"\"\\/bfnrt"
                        .iter()
                        .position(|&x| x == e)
                        .ok_or(E::BadJsonSyntax)?;
                    out.push(*b"\"\\/\x08\x0c\n\r\t".get(i).unwrap_or(&0));
                }
            }
            _ => out.push(b),
        }
    }
}
fn take_digits<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], E> {
    let start = *input;
    while let Some((&b, r)) = input.split_first() {
        if !b.is_ascii_digit() {
            break;
        }
        *input = r;
    }
    let n = start.len().wrapping_sub(input.len());
    ensure(n > 0, E::BadJsonSyntax)?;
    Ok(start.split_at_checked(n).map_or(&[], |(d, _)| d))
}
type Num<'a> = (bool, &'a [u8], Option<&'a [u8]>, Option<(bool, &'a [u8])>);
fn num_syntax<'a>(input: &mut &'a [u8]) -> Result<Num<'a>, E> {
    let neg = input.strip_prefix(b"-").map(|r| *input = r).is_some();
    let whole = take_digits(input)?;
    ensure(
        whole.len() == 1 || whole.first() != Some(&b'0'),
        E::BadJsonSyntax,
    )?;
    let frac = input
        .strip_prefix(b".")
        .map(|r| {
            *input = r;
            take_digits(input)
        })
        .transpose()?;
    let exp = input
        .strip_prefix(b"e")
        .or_else(|| input.strip_prefix(b"E"))
        .map(|r| {
            *input = r;
            let en = input.strip_prefix(b"-").map(|t| *input = t).is_some();
            if !en && let Some(t) = input.strip_prefix(b"+") {
                *input = t;
            }
            take_digits(input).map(|ds| (en, ds))
        })
        .transpose()?;
    if let Some(&b) = input.first() {
        ensure(b" \t\r\n,]}".contains(&b), E::BadJsonSyntax)?;
    }
    Ok((neg, whole, frac, exp))
}
fn enc_num(input: &mut &[u8], out: &mut Vec<u8>) -> Result<(), E> {
    let (neg, whole, frac, exp_opt) = num_syntax(input)?;
    if frac.is_none() && exp_opt.is_none() && !(neg && whole == b"0") && whole.len() <= 19 {
        let mag = parse_u128(whole);
        if mag <= (1_u128 << 63).wrapping_sub(u128::from(!neg)) {
            out.push(3);
            put_var_i64(i64::try_from(sign_i128(neg, mag)).unwrap_or(0), out);
            return Ok(());
        }
    }
    let fs = frac.unwrap_or(&[]);
    let digits = [whole, fs].concat();
    let no_lead = trim_z(&digits, true);
    let st = trim_z(no_lead, false);
    if st.is_empty() {
        push_f64(if neg { -0.0 } else { 0.0 }, out);
        return Ok(());
    }
    let off = (no_lead.len().wrapping_sub(st.len()) as i128).wrapping_sub(fs.len() as i128);
    let exp = if let Some((en, er)) = exp_opt {
        let em = trim_z(er, true);
        let lim = off
            .wrapping_add(st.len() as i128)
            .wrapping_sub(1)
            .unsigned_abs()
            .saturating_add(400);
        ensure(em.len() <= 20, E::Overflow)?;
        let mag = parse_u128(em);
        ensure(mag <= lim, E::Overflow)?;
        sign_i128(en, mag)
    } else {
        0
    };
    let adj = exp.wrapping_add(off);
    let top = adj.wrapping_add(st.len() as i128).wrapping_sub(1);
    ensure((-325..=309).contains(&top), E::Overflow)?;
    let ai = i32::try_from(adj).unwrap_or(0);
    if let Some(f) = canon_f64(neg, st, ai) {
        push_f64(f, out);
        return Ok(());
    }
    let (sc, pad) = if ai >= 0 {
        (0, to_len(u64::from(ai.cast_unsigned())))
    } else {
        (u8::try_from(ai.unsigned_abs()).unwrap_or(u8::MAX), 0)
    };
    ensure(sc <= 38 && st.len().saturating_add(pad) <= 38, E::Overflow)?;
    let mag = parse_u128(st).wrapping_mul(10_u128.pow(u32::try_from(pad).unwrap_or(0)));
    push_dec(sign_i128(neg, mag), sc, out);
    Ok(())
}

fn parse_val(input: &mut &[u8], d: usize, out: &mut Vec<u8>) -> Result<(), E> {
    skip_ws(input);
    let (&b, rest) = input.split_first().ok_or(E::BadJsonSyntax)?;
    let nd = d.wrapping_add(1);
    match b {
        b'n' | b'f' | b't' => {
            let (tag, lit): (u8, &[u8]) = match b {
                b'n' => (0, b"null"),
                b'f' => (1, b"false"),
                _ => (2, b"true"),
            };
            *input = input.strip_prefix(lit).ok_or(E::BadJsonSyntax)?;
            out.push(tag);
        }
        b'"' => {
            out.push(6);
            put_bytes(&parse_str(input)?, out);
        }
        b'[' => {
            ensure(d < MAX_DEPTH, E::TooDeep)?;
            *input = rest;
            let items = parse_items(input, b']', |r| {
                let mut b = Vec::new();
                parse_val(r, nd, &mut b)?;
                Ok(b)
            })?;
            push_head(7, items.len(), out);
            out.extend(items.into_iter().flatten());
        }
        b'{' => {
            ensure(d < MAX_DEPTH, E::TooDeep)?;
            *input = rest;
            let mut es = BTreeMap::new();
            let _ = parse_items(input, b'}', |r| {
                let k = parse_str(r)?;
                skip_ws(r);
                expect(r, b':')?;
                let mut v = Vec::new();
                parse_val(r, nd, &mut v)?;
                ensure(es.insert(k, v).is_none(), E::DuplicateJsonKey)
            })?;
            push_head(8, es.len(), out);
            for (k, v) in es {
                put_bytes(&k, out);
                out.extend_from_slice(&v);
            }
        }
        b'-' | b'0'..=b'9' => enc_num(input, out)?,
        _ => return Err(E::BadJsonSyntax),
    }
    Ok(())
}

/// Parses strict RFC 8259 JSON text and encodes it into canonical bytes.
pub fn parse_and_encode_json(json_text: &str) -> Result<Vec<u8>, E> {
    let (mut rest, mut out) = (json_text.as_bytes(), Vec::new());
    parse_val(&mut rest, 0, &mut out)?;
    skip_ws(&mut rest);
    ensure(rest.is_empty(), E::BadJsonSyntax)?;
    Ok(out)
}
