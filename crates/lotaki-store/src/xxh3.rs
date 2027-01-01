//! 64-bit and 128-bit xxh3, matching `spec/cases/format/xxh3.json`.

const SECRET: [u8; 192] = [
    0xb8, 0xfe, 0x6c, 0x39, 0x23, 0xa4, 0x4b, 0xbe, 0x7c, 0x01, 0x81, 0x2c, 0xf7, 0x21, 0xad, 0x1c,
    0xde, 0xd4, 0x6d, 0xe9, 0x83, 0x90, 0x97, 0xdb, 0x72, 0x40, 0xa4, 0xa4, 0xb7, 0xb3, 0x67, 0x1f,
    0xcb, 0x79, 0xe6, 0x4e, 0xcc, 0xc0, 0xe5, 0x78, 0x82, 0x5a, 0xd0, 0x7d, 0xcc, 0xff, 0x72, 0x21,
    0xb8, 0x08, 0x46, 0x74, 0xf7, 0x43, 0x24, 0x8e, 0xe0, 0x35, 0x90, 0xe6, 0x81, 0x3a, 0x26, 0x4c,
    0x3c, 0x28, 0x52, 0xbb, 0x91, 0xc3, 0x00, 0xcb, 0x88, 0xd0, 0x65, 0x8b, 0x1b, 0x53, 0x2e, 0xa3,
    0x71, 0x64, 0x48, 0x97, 0xa2, 0x0d, 0xf9, 0x4e, 0x38, 0x19, 0xef, 0x46, 0xa9, 0xde, 0xac, 0xd8,
    0xa8, 0xfa, 0x76, 0x3f, 0xe3, 0x9c, 0x34, 0x3f, 0xf9, 0xdc, 0xbb, 0xc7, 0xc7, 0x0b, 0x4f, 0x1d,
    0x8a, 0x51, 0xe0, 0x4b, 0xcd, 0xb4, 0x59, 0x31, 0xc8, 0x9f, 0x7e, 0xc9, 0xd9, 0x78, 0x73, 0x64,
    0xea, 0xc5, 0xac, 0x83, 0x34, 0xd3, 0xeb, 0xc3, 0xc5, 0x81, 0xa0, 0xff, 0xfa, 0x13, 0x63, 0xeb,
    0x17, 0x0d, 0xdd, 0x51, 0xb7, 0xf0, 0xda, 0x49, 0xd3, 0x16, 0x55, 0x26, 0x29, 0xd4, 0x68, 0x9e,
    0x2b, 0x16, 0xbe, 0x58, 0x7d, 0x47, 0xa1, 0xfc, 0x8f, 0xf8, 0xb8, 0xd1, 0x7a, 0xd0, 0x31, 0xce,
    0x45, 0xcb, 0x3a, 0x8f, 0x95, 0x16, 0x04, 0x28, 0xaf, 0xd7, 0xfb, 0xca, 0xbb, 0x4b, 0x40, 0x7e,
];

const P32_0: u64 = 0x9E37_79B1;
const P32_1: u64 = 0x85EB_CA77;
const P32_2: u64 = 0xC2B2_AE3D;
const P64_0: u64 = 0x9E37_79B1_85EB_CA87;
const P64_1: u64 = 0xC2B2_AE3D_27D4_EB4F;
const P64_2: u64 = 0x1656_67B1_9E37_79F9;
const P64_3: u64 = 0x85EB_CA77_C2B2_AE63;
const P64_4: u64 = 0x27D4_EB2F_1656_67C5;
const MIX_A: u64 = 0x1656_6791_9E37_79F9;
const MIX_B: u64 = 0x9FB2_1C65_1E98_DF25;

fn u32_le(b: &[u8], i: usize) -> u32 {
    b.get(i..i.saturating_add(4))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn u64_le(b: &[u8], i: usize) -> u64 {
    b.get(i..i.saturating_add(8))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u64::from_le_bytes)
}

fn mul64_to128(a: u64, b: u64) -> (u64, u64) {
    let p = u128::from(a).wrapping_mul(u128::from(b));
    #[allow(
        clippy::cast_possible_truncation,
        reason = "extracting low and high 64-bit halves of u128 product"
    )]
    (p as u64, (p >> 64) as u64)
}

fn fold(a: u64, b: u64) -> u64 {
    let (lo, hi) = mul64_to128(a, b);
    lo ^ hi
}

fn mix(mut h: u64) -> u64 {
    h = (h ^ (h >> 37)).wrapping_mul(MIX_A);
    h ^ (h >> 32)
}

fn mix64(mut h: u64) -> u64 {
    h = (h ^ (h >> 33)).wrapping_mul(P64_1);
    h = (h ^ (h >> 29)).wrapping_mul(P64_2);
    h ^ (h >> 32)
}

fn mix16(data: &[u8], di: usize, secret: &[u8], si: usize, seed: u64) -> u64 {
    let lo = u64_le(data, di) ^ u64_le(secret, si).wrapping_add(seed);
    let hi =
        u64_le(data, di.wrapping_add(8)) ^ u64_le(secret, si.wrapping_add(8)).wrapping_sub(seed);
    fold(lo, hi)
}

fn stripe(acc: &mut [u64; 8], data: &[u8], di: usize, secret: &[u8], si: usize) {
    for (k, [a0, a1]) in acc.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let off = k.wrapping_mul(16);
        let v0 = u64_le(data, di.wrapping_add(off));
        let v1 = u64_le(data, di.wrapping_add(off).wrapping_add(8));
        let x0 = v0 ^ u64_le(secret, si.wrapping_add(off));
        let x1 = v1 ^ u64_le(secret, si.wrapping_add(off).wrapping_add(8));
        *a0 = a0
            .wrapping_add(v1)
            .wrapping_add((x0 & 0xFFFF_FFFF).wrapping_mul(x0 >> 32));
        *a1 = a1
            .wrapping_add(v0)
            .wrapping_add((x1 & 0xFFFF_FFFF).wrapping_mul(x1 >> 32));
    }
}

fn mix32_b(
    mut acc: (u64, u64),
    data: &[u8],
    i1: usize,
    i2: usize,
    s: &[u8],
    si: usize,
    seed: u64,
) -> (u64, u64) {
    acc.0 = acc.0.wrapping_add(mix16(data, i1, s, si, seed));
    acc.0 ^= u64_le(data, i2).wrapping_add(u64_le(data, i2.wrapping_add(8)));
    acc.1 = acc
        .1
        .wrapping_add(mix16(data, i2, s, si.wrapping_add(16), seed));
    acc.1 ^= u64_le(data, i1).wrapping_add(u64_le(data, i1.wrapping_add(8)));
    acc
}

fn finish128(acc: (u64, u64), n64: u64, seed: u64) -> u128 {
    let lo = mix(acc.0.wrapping_add(acc.1));
    let hi = 0u64.wrapping_sub(mix(acc
        .0
        .wrapping_mul(P64_0)
        .wrapping_add(acc.1.wrapping_mul(P64_3))
        .wrapping_add(n64.wrapping_sub(seed).wrapping_mul(P64_1))));
    u128::from(lo) | (u128::from(hi) << 64)
}

fn long_acc(data: &[u8], seed: u64) -> ([u64; 8], [u8; 192]) {
    let len = data.len();
    let mut secret = SECRET;
    if seed != 0 {
        for (i, slot) in secret.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            let v = u64_le(&SECRET, i.wrapping_mul(8));
            let adj = if i & 1 == 0 {
                v.wrapping_add(seed)
            } else {
                v.wrapping_sub(seed)
            };
            *slot = adj.to_le_bytes();
        }
    }
    let mut acc = [P32_2, P64_0, P64_1, P64_2, P64_3, P32_1, P64_4, P32_0];
    let whole = len.wrapping_sub(1) >> 10;
    for b in 0..=whole {
        let stripes = if b < whole {
            16
        } else {
            len.wrapping_sub(1).wrapping_sub(whole.wrapping_mul(1024)) >> 6
        };
        let base = b.wrapping_mul(1024);
        for i in 0..stripes {
            stripe(
                &mut acc,
                data,
                base.wrapping_add(i.wrapping_mul(64)),
                &secret,
                i.wrapping_mul(8),
            );
        }
        if b < whole {
            for (k, a) in acc.iter_mut().enumerate() {
                let sec = u64_le(&secret, 128_usize.wrapping_add(k.wrapping_mul(8)));
                *a = ((*a ^ (*a >> 47)) ^ sec).wrapping_mul(P32_0);
            }
        }
    }
    stripe(&mut acc, data, len.wrapping_sub(64), &secret, 121);
    (acc, secret)
}

fn merge_accs(acc: &[u64; 8], secret: &[u8; 192], secret_off: usize, start: u64) -> u64 {
    let mut sum = start;
    for (k, [a0, a1]) in acc.as_chunks::<2>().0.iter().enumerate() {
        let off = secret_off.wrapping_add(k.wrapping_mul(16));
        sum = sum.wrapping_add(fold(
            a0 ^ u64_le(secret, off),
            a1 ^ u64_le(secret, off.wrapping_add(8)),
        ));
    }
    mix(sum)
}

fn hash_long(data: &[u8], seed: u64) -> u64 {
    let (acc, secret) = long_acc(data, seed);
    merge_accs(&acc, &secret, 11, (data.len() as u64).wrapping_mul(P64_0))
}

fn hash_long128(data: &[u8], seed: u64) -> u128 {
    let n64 = data.len() as u64;
    let (acc, secret) = long_acc(data, seed);
    let lo = merge_accs(&acc, &secret, 11, n64.wrapping_mul(P64_0));
    let hi = merge_accs(&acc, &secret, 117, !n64.wrapping_mul(P64_1));
    u128::from(lo) | (u128::from(hi) << 64)
}

/// Unseeded 64-bit xxh3 digest.
#[must_use]
pub fn hash64(data: &[u8]) -> u64 {
    hash64_with_seed(data, 0)
}

/// Seeded 64-bit xxh3 digest.
#[must_use]
pub fn hash64_with_seed(data: &[u8], mut seed: u64) -> u64 {
    let n = data.len();
    let n64 = n as u64;
    let s = &SECRET;
    if n == 0 {
        return mix64(seed ^ u64_le(s, 56) ^ u64_le(s, 64));
    }
    if n < 4 {
        let b0 = u64::from(data.first().copied().unwrap_or(0));
        let bm = u64::from(data.get(n >> 1).copied().unwrap_or(0));
        let bl = u64::from(data.last().copied().unwrap_or(0));
        let v = (b0 << 16) | (bm << 24) | bl | (n64 << 8);
        return mix64(v ^ u64::from(u32_le(s, 0) ^ u32_le(s, 4)).wrapping_add(seed));
    }
    if n < 9 {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "low 32 bits byte-swapped per xxh3 spec"
        )]
        let swapped = u64::from((seed as u32).swap_bytes()) << 32;
        seed ^= swapped;
        let pair = u64::from(u32_le(data, n.wrapping_sub(4)))
            .wrapping_add(u64::from(u32_le(data, 0)) << 32);
        let mut h = pair ^ (u64_le(s, 8) ^ u64_le(s, 16)).wrapping_sub(seed);
        h = (h ^ h.rotate_left(49) ^ h.rotate_left(24)).wrapping_mul(MIX_B);
        h = (h ^ (h >> 35).wrapping_add(n64)).wrapping_mul(MIX_B);
        return h ^ (h >> 28);
    }
    if n < 17 {
        let a = u64_le(data, 0) ^ (u64_le(s, 24) ^ u64_le(s, 32)).wrapping_add(seed);
        let b =
            u64_le(data, n.wrapping_sub(8)) ^ (u64_le(s, 40) ^ u64_le(s, 48)).wrapping_sub(seed);
        return mix(n64
            .wrapping_add(a.swap_bytes())
            .wrapping_add(b)
            .wrapping_add(fold(a, b)));
    }
    if n < 129 {
        let mut h = n64.wrapping_mul(P64_0);
        for i in (0..=(n.wrapping_sub(1) >> 5)).rev() {
            h = h
                .wrapping_add(mix16(data, i.wrapping_mul(16), s, i.wrapping_mul(32), seed))
                .wrapping_add(mix16(
                    data,
                    n.wrapping_sub(i.wrapping_add(1).wrapping_mul(16)),
                    s,
                    i.wrapping_mul(32).wrapping_add(16),
                    seed,
                ));
        }
        return mix(h);
    }
    if n < 241 {
        let mut h = n64.wrapping_mul(P64_0);
        for i in 0..8_usize {
            h = h.wrapping_add(mix16(data, i.wrapping_mul(16), s, i.wrapping_mul(16), seed));
        }
        h = mix(h);
        for i in 8..(n >> 4) {
            h = h.wrapping_add(mix16(
                data,
                i.wrapping_mul(16),
                s,
                i.wrapping_sub(8).wrapping_mul(16).wrapping_add(3),
                seed,
            ));
        }
        return mix(h.wrapping_add(mix16(data, n.wrapping_sub(16), s, 119, seed)));
    }
    hash_long(data, seed)
}

/// Unseeded 128-bit xxh3 digest.
#[must_use]
pub fn hash128(data: &[u8]) -> u128 {
    hash128_with_seed(data, 0)
}

/// Seeded 128-bit xxh3 digest.
#[must_use]
pub fn hash128_with_seed(data: &[u8], mut seed: u64) -> u128 {
    let n = data.len();
    let n64 = n as u64;
    let s = &SECRET;
    if n == 0 {
        let lo = mix64(seed ^ u64_le(s, 64) ^ u64_le(s, 72));
        let hi = mix64(seed ^ u64_le(s, 80) ^ u64_le(s, 88));
        return u128::from(lo) | (u128::from(hi) << 64);
    }
    if n < 4 {
        let c0 = u32::from(data.first().copied().unwrap_or(0));
        let cm = u32::from(data.get(n >> 1).copied().unwrap_or(0));
        let cl = u32::from(data.last().copied().unwrap_or(0));
        #[allow(clippy::cast_possible_truncation, reason = "n is in 1..=3")]
        let input_lo = (c0 << 16) | (cm << 24) | cl | ((n as u32) << 8);
        let input_hi = input_lo.swap_bytes().rotate_left(13);
        let flip_lo = u64::from(u32_le(s, 0) ^ u32_le(s, 4)).wrapping_add(seed);
        let flip_hi = u64::from(u32_le(s, 8) ^ u32_le(s, 12)).wrapping_sub(seed);
        let lo = mix64(u64::from(input_lo) ^ flip_lo);
        let hi = mix64(u64::from(input_hi) ^ flip_hi);
        return u128::from(lo) | (u128::from(hi) << 64);
    }
    if n < 9 {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "low 32 bits byte-swapped per xxh3 spec"
        )]
        let swapped = u64::from((seed as u32).swap_bytes()) << 32;
        seed ^= swapped;
        let input_64 = u64::from(u32_le(data, 0))
            .wrapping_add(u64::from(u32_le(data, n.wrapping_sub(4))) << 32);
        let keyed = input_64 ^ (u64_le(s, 16) ^ u64_le(s, 24)).wrapping_add(seed);
        let (mut lo, mut hi) = mul64_to128(keyed, P64_0.wrapping_add(n64 << 2));
        hi = hi.wrapping_add(lo << 1);
        lo ^= hi >> 3;
        lo = (lo ^ (lo >> 35)).wrapping_mul(MIX_B);
        lo ^= lo >> 28;
        hi = mix(hi);
        return u128::from(lo) | (u128::from(hi) << 64);
    }
    if n < 17 {
        let flip_lo = (u64_le(s, 32) ^ u64_le(s, 40)).wrapping_sub(seed);
        let flip_hi = (u64_le(s, 48) ^ u64_le(s, 56)).wrapping_add(seed);
        let input_lo = u64_le(data, 0);
        let mut input_hi = u64_le(data, n.wrapping_sub(8));
        let (mut mlo, mut mhi) = mul64_to128(input_lo ^ input_hi ^ flip_lo, P64_0);
        mlo = mlo.wrapping_add(n64.wrapping_sub(1) << 54);
        input_hi ^= flip_hi;
        mhi = mhi.wrapping_add(
            input_hi.wrapping_add((input_hi & 0xFFFF_FFFF).wrapping_mul(P32_1.wrapping_sub(1))),
        );
        mlo ^= mhi.swap_bytes();
        let (rlo, mut rhi) = mul64_to128(mlo, P64_1);
        rhi = rhi.wrapping_add(mhi.wrapping_mul(P64_1));
        let lo = mix(rlo);
        let hi = mix(rhi);
        return u128::from(lo) | (u128::from(hi) << 64);
    }
    if n < 129 {
        let mut acc = (n64.wrapping_mul(P64_0), 0);
        for i in (0..=(n.wrapping_sub(1) >> 5)).rev() {
            acc = mix32_b(
                acc,
                data,
                i.wrapping_mul(16),
                n.wrapping_sub(i.wrapping_add(1).wrapping_mul(16)),
                s,
                i.wrapping_mul(32),
                seed,
            );
        }
        return finish128(acc, n64, seed);
    }
    if n < 241 {
        let mut acc = (n64.wrapping_mul(P64_0), 0);
        for i in 0..4_usize {
            let p = i.wrapping_mul(32);
            acc = mix32_b(acc, data, p, p.wrapping_add(16), s, p, seed);
        }
        acc.0 = mix(acc.0);
        acc.1 = mix(acc.1);
        for i in 4..(n >> 5) {
            let p = i.wrapping_mul(32);
            let si = 3_usize.wrapping_add(i.wrapping_sub(4).wrapping_mul(32));
            acc = mix32_b(acc, data, p, p.wrapping_add(16), s, si, seed);
        }
        acc = mix32_b(
            acc,
            data,
            n.wrapping_sub(16),
            n.wrapping_sub(32),
            s,
            103,
            0u64.wrapping_sub(seed),
        );
        return finish128(acc, n64, seed);
    }
    hash_long128(data, seed)
}
