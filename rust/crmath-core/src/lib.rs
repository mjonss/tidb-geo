//! Pinned CORE-MATH (commit `b464d7d`) binary64 elementary math bindings.
//!
//! This crate vendors the exact same CORE-MATH revision (`b464d7d`) as Go
//! `github.com/mjonss/crmath`, compiled with portable baseline codegen (no
//! `-march=native`) and `-ffp-contract=off`.
//!
//! Upstream `printf` + `exit(1)` paths in `atan2/tint.h` and `pow/pow.c` are
//! replaced so a host process (such as TiKV) can never be aborted by any
//! binary64 input: `atan2` dispatches extreme 151-bit-tie cases to a 512-bit
//! pure-Rust fallback (`crmath_atan2_fallback`) that matches Go `crmath.Atan2`
//! bit-for-bit.

extern "C" {
    fn cr_sin(x: f64) -> f64;
    fn cr_cos(x: f64) -> f64;
    fn cr_sincos(x: f64, s: *mut f64, c: *mut f64);
    fn cr_tan(x: f64) -> f64;
    fn cr_asin(x: f64) -> f64;
    fn cr_acos(x: f64) -> f64;
    fn cr_atan(x: f64) -> f64;
    fn cr_atan2(y: f64, x: f64) -> f64;
    fn cr_atanh(x: f64) -> f64;
    fn cr_exp(x: f64) -> f64;
    fn cr_log(x: f64) -> f64;
    fn cr_log2(x: f64) -> f64;
    fn cr_log10(x: f64) -> f64;
    fn cr_pow(x: f64, y: f64) -> f64;
}

#[inline]
pub fn sin(x: f64) -> f64 {
    unsafe { cr_sin(x) }
}

#[inline]
pub fn cos(x: f64) -> f64 {
    unsafe { cr_cos(x) }
}

#[inline]
pub fn sincos(x: f64) -> (f64, f64) {
    let mut s = 0.0f64;
    let mut c = 0.0f64;
    unsafe { cr_sincos(x, &mut s, &mut c) };
    (s, c)
}

#[inline]
pub fn tan(x: f64) -> f64 {
    unsafe { cr_tan(x) }
}

#[inline]
pub fn asin(x: f64) -> f64 {
    unsafe { cr_asin(x) }
}

#[inline]
pub fn acos(x: f64) -> f64 {
    unsafe { cr_acos(x) }
}

#[inline]
pub fn atan(x: f64) -> f64 {
    unsafe { cr_atan(x) }
}

#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    unsafe { cr_atan2(y, x) }
}

#[inline]
pub fn atanh(x: f64) -> f64 {
    unsafe { cr_atanh(x) }
}

#[inline]
pub fn exp(x: f64) -> f64 {
    unsafe { cr_exp(x) }
}

#[inline]
pub fn log(x: f64) -> f64 {
    unsafe { cr_log(x) }
}

#[inline]
pub fn log2(x: f64) -> f64 {
    unsafe { cr_log2(x) }
}

#[inline]
pub fn log10(x: f64) -> f64 {
    unsafe { cr_log10(x) }
}

#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    unsafe { cr_pow(x, y) }
}

// ============================================================================
// Pure-Rust 512-bit atan2 fallback for extreme 151-bit ties in atan2/tint.h
// ============================================================================

/// Non-negative 512-bit normalized binary floating-point number.
/// When `!zero`, `limbs[7] >= 1 << 63` and the represented value is
/// `(sum_{i=0..8} limbs[i] * 2^(64*i)) * 2^(exp - 512)`.
#[derive(Clone, Copy, Debug)]
struct BigFloat {
    limbs: [u64; 8],
    exp: i32,
    zero: bool,
}

const PI_512: BigFloat = BigFloat {
    limbs: [
        0x4fe1_356d_6d51_c246,
        0x302b_0a6d_f25f_1437,
        0xef95_19b3_cd3a_431b,
        0x514a_0879_8e34_04dd,
        0x020b_bea6_3b13_9b22,
        0x2902_4e08_8a67_cc74,
        0xc4c6_628b_80dc_1cd1,
        0xc90f_daa2_2168_c234,
    ],
    exp: 2,
    zero: false,
};

const PI_HALF_512: BigFloat = BigFloat {
    limbs: PI_512.limbs,
    exp: 1,
    zero: false,
};

const ONE_512: BigFloat = BigFloat {
    limbs: [0, 0, 0, 0, 0, 0, 0, 1u64 << 63],
    exp: 1,
    zero: false,
};

const THREE_HALVES_512: BigFloat = BigFloat {
    limbs: [0, 0, 0, 0, 0, 0, 0, 0xc000_0000_0000_0000],
    exp: 1,
    zero: false,
};

impl BigFloat {
    const ZERO: Self = Self {
        limbs: [0; 8],
        exp: 0,
        zero: true,
    };

    fn from_f64_abs(v: f64) -> Self {
        let bits = v.to_bits() & 0x7fff_ffff_ffff_ffff;
        if bits == 0 {
            return Self::ZERO;
        }
        let raw_exp = (bits >> 52) as i32;
        let frac = bits & ((1u64 << 52) - 1);
        let (mant, e) = if raw_exp == 0 {
            (frac, -1074)
        } else {
            ((1u64 << 52) | frac, raw_exp - 1023 - 52)
        };
        let lz = mant.leading_zeros();
        let mut limbs = [0u64; 8];
        limbs[7] = mant << lz;
        Self {
            limbs,
            exp: e + 64 - (lz as i32),
            zero: false,
        }
    }

    fn approx_f64(&self) -> f64 {
        if self.zero {
            return 0.0;
        }
        // Return value scaled into [0.5, 1.0) * 2^exp using top 53 bits.
        let m = (self.limbs[7] >> 11) as f64;
        // m is in [2^52, 2^53), so m * 2^-53 is in [0.5, 1.0).
        let base = m * f64::from_bits(0x3ca0_0000_0000_0000); // 2^-53
        // Scale by 2^exp via exponent bits (caller ensures |exp| < 500).
        let scale = f64::from_bits(((1023 + self.exp) as u64) << 52);
        base * scale
    }

    fn cmp_mag(&self, other: &Self) -> core::cmp::Ordering {
        use core::cmp::Ordering;
        match (self.zero, other.zero) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            (false, false) => {}
        }
        match self.exp.cmp(&other.exp) {
            Ordering::Equal => {
                for i in (0..8).rev() {
                    match self.limbs[i].cmp(&other.limbs[i]) {
                        Ordering::Equal => continue,
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
            ord => ord,
        }
    }

    fn shr_limbs(limbs: &[u64; 8], shift: u32) -> [u64; 8] {
        if shift >= 512 {
            return [0; 8];
        }
        let word_shift = (shift / 64) as usize;
        let bit_shift = shift % 64;
        let mut out = [0u64; 8];
        for i in 0..(8 - word_shift) {
            let lo = limbs[i + word_shift] >> bit_shift;
            let hi = if bit_shift != 0 && i + word_shift + 1 < 8 {
                limbs[i + word_shift + 1] << (64 - bit_shift)
            } else {
                0
            };
            out[i] = lo | hi;
        }
        out
    }

    fn normalize(mut limbs: [u64; 8], mut exp: i32) -> Self {
        let mut top = 7usize;
        while limbs[top] == 0 {
            if top == 0 {
                return Self::ZERO;
            }
            top -= 1;
        }
        let word_shift = 7 - top;
        if word_shift > 0 {
            for i in (word_shift..8).rev() {
                limbs[i] = limbs[i - word_shift];
            }
            for w in &mut limbs[..word_shift] {
                *w = 0;
            }
            exp -= (word_shift as i32) * 64;
        }
        let lz = limbs[7].leading_zeros();
        if lz > 0 {
            for i in (1..8).rev() {
                limbs[i] = (limbs[i] << lz) | (limbs[i - 1] >> (64 - lz));
            }
            limbs[0] <<= lz;
            exp -= lz as i32;
        }
        Self {
            limbs,
            exp,
            zero: false,
        }
    }

    fn add(&self, other: &Self) -> Self {
        if self.zero {
            return *other;
        }
        if other.zero {
            return *self;
        }
        let (big, small) = if self.exp >= other.exp {
            (self, other)
        } else {
            (other, self)
        };
        let shift = (big.exp - small.exp) as u32;
        if shift >= 512 {
            return *big;
        }
        let s = Self::shr_limbs(&small.limbs, shift);
        let mut out = [0u64; 8];
        let mut carry = 0u128;
        for i in 0..8 {
            let sum = (big.limbs[i] as u128) + (s[i] as u128) + carry;
            out[i] = sum as u64;
            carry = sum >> 64;
        }
        let mut exp = big.exp;
        if carry != 0 {
            for i in 0..7 {
                out[i] = (out[i] >> 1) | (out[i + 1] << 63);
            }
            out[7] = (out[7] >> 1) | (1u64 << 63);
            exp += 1;
        }
        Self {
            limbs: out,
            exp,
            zero: false,
        }
    }

    /// Computes `self - other`, assuming `self >= other`.
    fn sub(&self, other: &Self) -> Self {
        if other.zero {
            return *self;
        }
        let shift = (self.exp - other.exp) as u32;
        if shift >= 512 {
            return *self;
        }
        let s = Self::shr_limbs(&other.limbs, shift);
        let mut out = [0u64; 8];
        let mut borrow = 0u128;
        for i in 0..8 {
            let a = self.limbs[i] as u128;
            let b = (s[i] as u128) + borrow;
            if a >= b {
                out[i] = (a - b) as u64;
                borrow = 0;
            } else {
                out[i] = ((1u128 << 64) + a - b) as u64;
                borrow = 1;
            }
        }
        Self::normalize(out, self.exp)
    }

    fn mul(&self, other: &Self) -> Self {
        if self.zero || other.zero {
            return Self::ZERO;
        }
        let mut prod = [0u64; 16];
        for i in 0..8 {
            let mut carry = 0u128;
            let ai = self.limbs[i] as u128;
            for j in 0..8 {
                let acc = (prod[i + j] as u128) + ai * (other.limbs[j] as u128) + carry;
                prod[i + j] = acc as u64;
                carry = acc >> 64;
            }
            prod[i + 8] = carry as u64;
        }
        let mut exp = self.exp + other.exp;
        let mut out = [0u64; 8];
        if (prod[15] >> 63) != 0 {
            out.copy_from_slice(&prod[8..16]);
            if (prod[7] >> 63) != 0 {
                // Round up half-way
                let mut c = 1u128;
                for w in &mut out {
                    let s = (*w as u128) + c;
                    *w = s as u64;
                    c = s >> 64;
                }
                if c != 0 {
                    out[7] = 1u64 << 63;
                    exp += 1;
                }
            }
        } else {
            // Top bit is at bit 62 of prod[15]; shift left by 1
            for i in 0..8 {
                out[i] = (prod[i + 8] << 1) | (prod[i + 7] >> 63);
            }
            exp -= 1;
            if ((prod[7] >> 62) & 1) != 0 {
                let mut c = 1u128;
                for w in &mut out {
                    let s = (*w as u128) + c;
                    *w = s as u64;
                    c = s >> 64;
                }
                if c != 0 {
                    out[7] = 1u64 << 63;
                    exp += 1;
                }
            }
        }
        Self {
            limbs: out,
            exp,
            zero: false,
        }
    }

    fn div(&self, other: &Self) -> Self {
        if self.zero {
            return Self::ZERO;
        }
        // Binary restoring division on 512-bit normalized mantissas.
        // We compute q = floor((a_mant * 2^512) / b_mant), which lies in [2^511, 2^513).
        let mut rem = [0u64; 9];
        rem[..8].copy_from_slice(&self.limbs);
        let div = other.limbs;

        let ge = |r: &[u64; 9], d: &[u64; 8]| -> bool {
            if r[8] != 0 {
                return true;
            }
            for i in (0..8).rev() {
                if r[i] != d[i] {
                    return r[i] > d[i];
                }
            }
            true
        };
        let sub_in_place = |r: &mut [u64; 9], d: &[u64; 8]| {
            let mut borrow = 0u128;
            for i in 0..8 {
                let a = r[i] as u128;
                let b = (d[i] as u128) + borrow;
                if a >= b {
                    r[i] = (a - b) as u64;
                    borrow = 0;
                } else {
                    r[i] = ((1u128 << 64) + a - b) as u64;
                    borrow = 1;
                }
            }
            r[8] = r[8].wrapping_sub(borrow as u64);
        };
        let shl1 = |r: &mut [u64; 9]| {
            let mut carry = 0u64;
            for w in r.iter_mut() {
                let next = *w >> 63;
                *w = (*w << 1) | carry;
                carry = next;
            }
        };

        let mut exp = self.exp - other.exp;
        if ge(&rem, &div) {
            exp += 1;
        } else {
            shl1(&mut rem);
        }

        let mut q = [0u64; 8];
        for bit in (0..512).rev() {
            if ge(&rem, &div) {
                sub_in_place(&mut rem, &div);
                q[bit / 64] |= 1u64 << (bit % 64);
            }
            shl1(&mut rem);
        }
        // Round bit
        if ge(&rem, &div) {
            let mut c = 1u128;
            for w in &mut q {
                let s = (*w as u128) + c;
                *w = s as u64;
                c = s >> 64;
            }
            if c != 0 {
                q[7] = 1u64 << 63;
                exp += 1;
            }
        }
        Self {
            limbs: q,
            exp,
            zero: false,
        }
    }

    fn div_u64(&self, d: u64) -> Self {
        if self.zero {
            return Self::ZERO;
        }
        let d128 = d as u128;
        let mut q = [0u64; 8];
        let mut rem = 0u128;
        for i in (0..8).rev() {
            let cur = (rem << 64) | (self.limbs[i] as u128);
            q[i] = (cur / d128) as u64;
            rem = cur % d128;
        }
        let mut res = Self::normalize(q, self.exp);
        // Refill lost lower bits if shifted left
        let shift = (self.exp - res.exp) as u32;
        if shift > 0 && shift < 64 {
            let extra = ((rem << shift) / d128) as u64;
            res.limbs[0] |= extra;
        }
        res
    }

    /// Computes `sqrt(self)` for `self` in `[1, 2]` (used for `sqrt(1 + t^2)`).
    fn sqrt_unit(&self) -> Self {
        // Newton-Raphson on inverse sqrt: y <- y * (1.5 - 0.5 * a * y^2)
        // Starting from 53-bit f64, 4 iterations reach >512 bits.
        let a_f64 = self.approx_f64();
        let mut y = Self::from_f64_abs(1.0 / a_f64.sqrt());
        for _ in 0..4 {
            let y2 = y.mul(&y);
            let mut half_a_y2 = self.mul(&y2);
            half_a_y2.exp -= 1;
            let factor = THREE_HALVES_512.sub(&half_a_y2);
            y = y.mul(&factor);
        }
        self.mul(&y)
    }

    fn to_f64_rn(&self, neg: bool) -> f64 {
        let sign = if neg { 1u64 << 63 } else { 0 };
        if self.zero || self.exp <= -1075 {
            return f64::from_bits(sign);
        }
        if self.exp >= 1025 {
            return f64::from_bits(sign | 0x7ff0_0000_0000_0000);
        }
        let lower_nonzero = self.limbs[..7].iter().any(|&w| w != 0);
        if self.exp >= -1021 {
            let mut mant = self.limbs[7] >> 11;
            let round_bit = (self.limbs[7] >> 10) & 1;
            let sticky = ((self.limbs[7] & 0x3ff) != 0) || lower_nonzero;
            let mut exp = self.exp;
            if round_bit == 1 && (sticky || (mant & 1) == 1) {
                mant += 1;
                if mant == (1u64 << 53) {
                    mant >>= 1;
                    exp += 1;
                    if exp >= 1025 {
                        return f64::from_bits(sign | 0x7ff0_0000_0000_0000);
                    }
                }
            }
            let biased = ((exp - 1) + 1023) as u64;
            return f64::from_bits(sign | (biased << 52) | (mant & ((1u64 << 52) - 1)));
        }
        // Subnormal: -1074 <= exp <= -1022
        let sh = (-1021 - self.exp) as u32; // 1..=53
        let total = 11 + sh; // 12..=64
        let (mut mant, round_bit, sticky) = if total == 64 {
            (
                0u64,
                self.limbs[7] >> 63,
                ((self.limbs[7] & ((1u64 << 63) - 1)) != 0) || lower_nonzero,
            )
        } else {
            let rbit = (self.limbs[7] >> (total - 1)) & 1;
            let smask = (1u64 << (total - 1)) - 1;
            (
                self.limbs[7] >> total,
                rbit,
                ((self.limbs[7] & smask) != 0) || lower_nonzero,
            )
        };
        if round_bit == 1 && (sticky || (mant & 1) == 1) {
            mant += 1;
        }
        // If mant carried into 1<<52, biased exponent becomes 1 (smallest normal),
        // which is already the exact bit pattern of (1<<52)!
        f64::from_bits(sign | mant)
    }
}

/// Computes `atan(t)` for `0 < t <= 1` to ~500 bits of precision.
fn atan_512(mut t: BigFloat) -> BigFloat {
    // Argument halving: atan(t) = 2 * atan(t / (1 + sqrt(1 + t^2)))
    // Reduce until t < 2^-5 so Taylor series converges rapidly.
    let mut k = 0i32;
    while !t.zero && t.exp > -5 {
        let t2 = t.mul(&t);
        let one_plus_t2 = ONE_512.add(&t2);
        let denom = ONE_512.add(&one_plus_t2.sqrt_unit());
        t = t.div(&denom);
        k += 1;
    }

    // Taylor series: atan(t) = t - t^3/3 + t^5/5 - t^7/7 + ...
    let t2 = t.mul(&t);
    let mut power = t;
    let mut sum = t;
    let mut denom = 3u64;
    let mut sub_next = true;
    loop {
        power = power.mul(&t2);
        let term = power.div_u64(denom);
        if term.zero || term.exp < sum.exp - 500 {
            break;
        }
        if sub_next {
            sum = sum.sub(&term);
        } else {
            sum = sum.add(&term);
        }
        sub_next = !sub_next;
        denom += 2;
    }

    sum.exp += k;
    sum
}

/// Fallback invoked by vendored `atan2/tint.h` when 192-bit `tint_t` hits an
/// extreme tie (replaces upstream `printf` + `exit(1)`).
#[no_mangle]
pub extern "C" fn crmath_atan2_fallback(y: f64, x: f64) -> f64 {
    let neg_y = y.is_sign_negative();
    let neg_x = x.is_sign_negative();
    let ay = BigFloat::from_f64_abs(y);
    let ax = BigFloat::from_f64_abs(x);

    let res = match ay.cmp_mag(&ax) {
        core::cmp::Ordering::Less | core::cmp::Ordering::Equal => {
            let t = ay.div(&ax);
            let a = atan_512(t);
            if neg_x {
                PI_512.sub(&a)
            } else {
                a
            }
        }
        core::cmp::Ordering::Greater => {
            let t = ax.div(&ay);
            let a = atan_512(t);
            if neg_x {
                PI_HALF_512.add(&a)
            } else {
                PI_HALF_512.sub(&a)
            }
        }
    };

    res.to_f64_rn(neg_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All 25 unique (26 total in upstream `atan2.wc`) extreme 151-bit-tie
    /// inputs where upstream C `cr_atan2` (b464d7d) calls `exit(1)`.
    /// Expected IEEE 754 bit patterns independently verified to 300 decimal digits
    /// and matching Go `crmath.Atan2`.
    const ATAN2_EXTREME_WORST_CASES: &[(u64, u64, u64)] = &[
        (0x3cc8_0000_0000_0003, 0x3ff0_0000_0000_0003, 0x3cc7_ffff_ffff_ffff),
        (0x3cc7_ffff_ffff_fffd, 0x3fef_ffff_ffff_fffa, 0x3cc8_0000_0000_0002),
        (0x3ced_ffff_ffff_ffe2, 0x3fe3_ffff_ffff_ffe2, 0x3cf8_0000_0000_000c),
        (0x3cf4_ffff_ffff_ffeb, 0x3feb_ffff_ffff_ffd6, 0x3cf8_0000_0000_000c),
        (0x3cde_0000_0000_000f, 0x3fe4_0000_0000_000f, 0x3ce7_ffff_ffff_fffa),
        (0x3d0d_ffff_ffff_ffb5, 0x3fef_ffff_ffff_ff88, 0x3d0e_0000_0000_0026),
        (0x3cee_0000_0000_001e, 0x3fe4_0000_0000_001e, 0x3cf7_ffff_ffff_fff4),
        (0x3ceb_0000_0000_001b, 0x3fe2_0000_0000_001b, 0x3cf7_ffff_ffff_fff4),
        (0x3cd8_0000_0000_000c, 0x3fe0_0000_0000_000c, 0x3ce7_ffff_ffff_fffa),
        (0x3cf2_0000_0000_0012, 0x3fe8_0000_0000_0024, 0x3cf7_ffff_ffff_fff4),
        (0x3cc8_0000_0000_0006, 0x3fe0_0000_0000_0006, 0x3cd7_ffff_ffff_fffd),
        (0x3ce7_ffff_ffff_fff4, 0x3fef_ffff_ffff_ffe8, 0x3ce8_0000_0000_0006),
        (0x3ce2_0000_0000_0009, 0x3fe8_0000_0000_0012, 0x3ce7_ffff_ffff_fffa),
        (0x3ce1_ffff_ffff_fff7, 0x3fe7_ffff_ffff_ffee, 0x3ce8_0000_0000_0006),
        (0x3cea_ffff_ffff_ffe5, 0x3fe1_ffff_ffff_ffe5, 0x3cf8_0000_0000_000c),
        (0x3cd7_ffff_ffff_fffa, 0x3fef_ffff_ffff_fff4, 0x3cd8_0000_0000_0003),
        (0x3cf1_ffff_ffff_ffee, 0x3fe7_ffff_ffff_ffdc, 0x3cf8_0000_0000_000c),
        (0x3cf7_ffff_ffff_ffe8, 0x3fef_ffff_ffff_ffd0, 0x3cf8_0000_0000_000c),
        (0x3d01_ffff_ffff_ffe5, 0x3fef_ffff_ffff_ffb8, 0x3d02_0000_0000_000e),
        (0x3cdd_ffff_ffff_fff1, 0x3fe3_ffff_ffff_fff1, 0x3ce8_0000_0000_0006),
        (0x3cf5_0000_0000_0015, 0x3fec_0000_0000_002a, 0x3cf7_ffff_ffff_fff4),
        (0x3cf2_0000_0000_001b, 0x3fe0_0000_0000_0024, 0x3d01_ffff_ffff_fff3),
        (0x3cb8_0000_0000_0003, 0x3fe0_0000_0000_0003, 0x3cc7_ffff_ffff_ffff),
        (0x3ce8_0000_0000_0018, 0x3fe0_0000_0000_0018, 0x3cf7_ffff_ffff_fff4),
        (0x3cfe_0000_0000_004b, 0x3fe0_0000_0000_003c, 0x3d0d_ffff_ffff_ffdb),
    ];

    #[test]
    fn test_atan2_extreme_worst_cases_no_exit() {
        for &(yb, xb, want) in ATAN2_EXTREME_WORST_CASES {
            let y = f64::from_bits(yb);
            let x = f64::from_bits(xb);
            let got = atan2(y, x).to_bits();
            assert_eq!(
                got, want,
                "atan2({:#018x}, {:#018x}) = {:#018x}, want {:#018x}",
                yb, xb, got, want
            );
            // Also verify symmetry with negative y
            let got_neg = atan2(-y, x).to_bits();
            assert_eq!(got_neg, want | (1u64 << 63));
        }
    }

    #[test]
    fn test_atan2_fallback_matches_core_math_across_quadrants() {
        let pairs = [
            (0.3, 0.7),
            (0.7, 0.3),
            (-0.3, 0.7),
            (0.3, -0.7),
            (-0.3, -0.7),
            (1.0, 1.0),
            (1e-20, 1.0),
            (1.0, 1e-20),
            (1e-300, 1e-300),
            (f64::MIN_POSITIVE, 1.0),
            (1e-100, -1.0),
        ];
        for (y, x) in pairs {
            let got = crmath_atan2_fallback(y, x).to_bits();
            let want = atan2(y, x).to_bits();
            assert_eq!(
                got, want,
                "fallback({y:e}, {x:e}) = {got:#018x}, want {want:#018x}"
            );
        }
    }

    #[test]
    fn test_all_14_functions_smoke() {
        assert_eq!(sin(0.0).to_bits(), 0);
        assert_eq!(cos(0.0).to_bits(), 1.0f64.to_bits());
        let (s, c) = sincos(1.0);
        assert_eq!(s.to_bits(), sin(1.0).to_bits());
        assert_eq!(c.to_bits(), cos(1.0).to_bits());
        assert_eq!(tan(0.0).to_bits(), 0);
        assert_eq!(asin(0.0).to_bits(), 0);
        assert_eq!(acos(1.0).to_bits(), 0);
        assert_eq!(atan(0.0).to_bits(), 0);
        assert_eq!(atanh(0.0).to_bits(), 0);
        assert_eq!(exp(0.0).to_bits(), 1.0f64.to_bits());
        assert_eq!(log(1.0).to_bits(), 0);
        assert_eq!(log2(8.0).to_bits(), 3.0f64.to_bits());
        assert_eq!(log10(1000.0).to_bits(), 3.0f64.to_bits());
        assert_eq!(pow(2.0, 10.0).to_bits(), 1024.0f64.to_bits());
    }
}
