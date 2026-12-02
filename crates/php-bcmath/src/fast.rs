// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Allocation-free fast paths for the procedural `bc*()` functions on small
//! operands (ref: ext/bcmath/libbcmath/src/{str2num,add,sub,multiply,div,
//! raise,raisemod,compare}.c).
//!
//! Operands whose significant digits fit a `u128` are computed with native
//! integer arithmetic and written straight into a stack buffer. Every
//! function returns `None` for anything unusual (malformed operand, a
//! division by zero, too many digits, an overflow, a negative exponent, a
//! large scale), and the caller then takes the general `BcNum` path, which
//! produces the errors. Results are the exact value libbcmath computes: the
//! exact result truncated to `scale` digits, printed like `bc_num2str_ex`.

// Every narrowing cast below is bounded by the digit limits.
#![allow(clippy::cast_possible_truncation)]

/// Most significant digits (integer digits without leading zeros plus
/// fractional digits without trailing zeros) a fast-path operand may have.
const MAX_DIGITS: usize = 30;
/// Largest `$scale` the fast path prints.
const MAX_SCALE: usize = 48;
const BUF_LEN: usize = 96;

const POW10: [u128; 39] = {
    let mut t = [1u128; 39];
    let mut i = 1;
    while i < 39 {
        t[i] = t[i - 1] * 10;
        i += 1;
    }
    t
};

/// A result of at most [`BUF_LEN`] bytes held on the stack.
#[derive(Clone, Copy, Debug)]
pub struct SmallOut {
    len: u8,
    buf: [u8; BUF_LEN],
}

impl SmallOut {
    /// The formatted number.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..usize::from(self.len)]
    }
}

/// The binary operations with a fast path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FastOp {
    /// `bcadd`.
    Add,
    /// `bcsub`.
    Sub,
    /// `bcmul`.
    Mul,
    /// `bcdiv`.
    Div,
    /// `bcmod`.
    Mod,
    /// `bcpow`.
    Pow,
}

/// A parsed operand: sign, all digits as one integer, fractional digit count.
#[derive(Clone, Copy)]
struct Num {
    neg: bool,
    mag: u128,
    scale: usize,
}

/// Parses like `bc_str2num` with automatic scale, or `None` when the string
/// is malformed or has too many digits for the fast path.
#[inline]
fn parse(s: &[u8]) -> Option<Num> {
    let (neg, rest) = match s.first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let dot = rest.iter().position(|&b| !b.is_ascii_digit());
    let (int, frac) = match dot {
        None => (rest, &rest[rest.len()..]),
        Some(p) if rest[p] == b'.' => (&rest[..p], &rest[p + 1..]),
        Some(_) => return None,
    };
    if !frac.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut end = frac.len();
    while end > 0 && frac[end - 1] == b'0' {
        end -= 1;
    }
    let frac = &frac[..end];
    let mut skip = 0;
    while skip < int.len() && int[skip] == b'0' {
        skip += 1;
    }
    let int = &int[skip..];
    let mut mag: u128 = 0;
    let mut sig = 0usize;
    for &b in int.iter().chain(frac) {
        let d = b - b'0';
        if sig > 0 || d != 0 {
            sig += 1;
        }
        mag = mag * 10 + u128::from(d);
        if sig > MAX_DIGITS {
            return None;
        }
    }
    Some(Num {
        neg: neg && mag != 0,
        mag,
        scale: frac.len(),
    })
}

/// `mag * 10^e`, or `None` on overflow.
#[inline]
fn scale_up(mag: u128, e: usize) -> Option<u128> {
    if e == 0 {
        Some(mag)
    } else if e < POW10.len() {
        mag.checked_mul(POW10[e])
    } else if mag == 0 {
        Some(0)
    } else {
        None
    }
}

/// `mag / 10^e` (digits truncated).
#[inline]
fn scale_down(mag: u128, e: usize) -> u128 {
    if e == 0 {
        mag
    } else if e >= POW10.len() {
        0
    } else if let Ok(m) = u64::try_from(mag) {
        if e <= 19 {
            u128::from(m / (POW10[e] as u64))
        } else {
            0
        }
    } else {
        mag / POW10[e]
    }
}

/// Writes the decimal digits of `n` right-aligned in `tmp`; returns the
/// index of the first digit.
#[inline]
fn write_digits(mut n: u128, tmp: &mut [u8; 40]) -> usize {
    const E19: u128 = 10_000_000_000_000_000_000;
    let mut i = 40;
    while n > u128::from(u64::MAX) {
        let r = (n % E19) as u64;
        n /= E19;
        let mut x = r;
        for _ in 0..19 {
            i -= 1;
            tmp[i] = b'0' + (x % 10) as u8;
            x /= 10;
        }
    }
    let mut x = n as u64;
    loop {
        i -= 1;
        tmp[i] = b'0' + (x % 10) as u8;
        x /= 10;
        if x == 0 {
            break;
        }
    }
    i
}

/// Prints `±mag / 10^mag_scale` at `scale` fractional digits (truncating),
/// dropping the sign of a value that prints as zero (`bc_num2str_ex`).
fn emit(neg: bool, mag: u128, mag_scale: usize, scale: usize) -> Option<SmallOut> {
    if scale > MAX_SCALE {
        return None;
    }
    let (mag, mag_scale) = if mag_scale > scale {
        (scale_down(mag, mag_scale - scale), scale)
    } else {
        (mag, mag_scale)
    };
    let mut tmp = [0u8; 40];
    let start = write_digits(mag, &mut tmp);
    let digits = &tmp[start..];
    let mut out = SmallOut {
        len: 0,
        buf: [b'0'; BUF_LEN],
    };
    let mut n = 0;
    if neg && mag != 0 {
        out.buf[0] = b'-';
        n = 1;
    }
    if digits.len() > mag_scale {
        let int_len = digits.len() - mag_scale;
        out.buf[n..n + int_len].copy_from_slice(&digits[..int_len]);
        n += int_len;
        if scale > 0 {
            out.buf[n] = b'.';
            n += 1;
            out.buf[n..n + mag_scale].copy_from_slice(&digits[int_len..]);
            n += scale;
        }
    } else {
        // The integer part is `0`, followed by `mag_scale - digits.len()`
        // leading fractional zeros (the buffer is pre-filled with `0`).
        n += 1;
        if scale > 0 {
            out.buf[n] = b'.';
            n += 1;
            let lead = mag_scale - digits.len();
            out.buf[n + lead..n + mag_scale].copy_from_slice(digits);
            n += scale;
        }
    }
    out.len = u8::try_from(n).ok()?;
    Some(out)
}

/// `bcadd`, `bcsub`, `bcmul`, `bcdiv`, `bcmod` and `bcpow` on small
/// operands.
pub fn binary(op: FastOp, a: &[u8], b: &[u8], scale: usize) -> Option<SmallOut> {
    if scale > MAX_SCALE {
        return None;
    }
    let x = parse(a)?;
    let y = parse(b)?;
    match op {
        FastOp::Add | FastOp::Sub => {
            let ynf = if op == FastOp::Sub { !y.neg } else { y.neg };
            let ynf = ynf && y.mag != 0;
            let s = x.scale.max(y.scale);
            let m1 = scale_up(x.mag, s - x.scale)?;
            let m2 = scale_up(y.mag, s - y.scale)?;
            let (neg, mag) = if x.neg == ynf {
                (x.neg, m1.checked_add(m2)?)
            } else if m1 >= m2 {
                (x.neg, m1 - m2)
            } else {
                (ynf, m2 - m1)
            };
            emit(neg, mag, s, scale)
        }
        FastOp::Mul => {
            let mag = x.mag.checked_mul(y.mag)?;
            emit(x.neg != y.neg, mag, x.scale + y.scale, scale)
        }
        FastOp::Div => {
            if y.mag == 0 {
                return None;
            }
            let num = scale_up(x.mag, scale + y.scale)?;
            let den = scale_up(y.mag, x.scale)?;
            emit(x.neg != y.neg, num / den, scale, scale)
        }
        FastOp::Mod => {
            if y.mag == 0 {
                return None;
            }
            let s = x.scale.max(y.scale);
            let m1 = scale_up(x.mag, s - x.scale)?;
            let m2 = scale_up(y.mag, s - y.scale)?;
            emit(x.neg, m1 % m2, s, scale)
        }
        FastOp::Pow => {
            if y.scale != 0 || y.neg || y.mag > 128 {
                return None;
            }
            let e = y.mag as usize;
            let mut p: u128 = 1;
            for _ in 0..e {
                p = p.checked_mul(x.mag)?;
            }
            emit(x.neg && e & 1 == 1, p, x.scale * e, scale)
        }
    }
}

/// `bcpowmod` on small integer operands.
pub fn powmod(base: &[u8], expo: &[u8], modulus: &[u8], scale: usize) -> Option<SmallOut> {
    const LIMIT: u128 = 1 << 62;
    if scale > MAX_SCALE {
        return None;
    }
    let b = parse(base)?;
    let e = parse(expo)?;
    let m = parse(modulus)?;
    if b.scale != 0 || e.scale != 0 || e.neg || m.scale != 0 || m.mag == 0 {
        return None;
    }
    if b.mag >= LIMIT || m.mag >= LIMIT || e.mag > u128::from(u64::MAX) {
        return None;
    }
    if m.mag == 1 {
        return emit(false, 0, 0, scale);
    }
    let md = m.mag as i128;
    let mut power = b.mag as i128;
    if b.neg {
        power = -power;
    }
    let mut temp: i128 = 1;
    let mut ex = e.mag as u64;
    while ex != 0 {
        if ex & 1 == 1 {
            temp = (temp * power) % md;
        }
        power = (power * power) % md;
        ex >>= 1;
    }
    emit(temp < 0, temp.unsigned_abs(), 0, scale)
}

/// `bccomp` on small operands: both truncated to `scale` digits, then
/// compared.
pub fn comp(a: &[u8], b: &[u8], scale: usize) -> Option<i64> {
    let trunc = |n: Num| -> Num {
        if n.scale > scale {
            let mag = scale_down(n.mag, n.scale - scale);
            Num {
                neg: n.neg && mag != 0,
                mag,
                scale,
            }
        } else {
            n
        }
    };
    let x = trunc(parse(a)?);
    let y = trunc(parse(b)?);
    let s = x.scale.max(y.scale);
    let m1 = scale_up(x.mag, s - x.scale)?;
    let m2 = scale_up(y.mag, s - y.scale)?;
    let ord = match (x.neg, y.neg) {
        (false, true) => std::cmp::Ordering::Greater,
        (true, false) => std::cmp::Ordering::Less,
        (false, false) => m1.cmp(&m2),
        (true, true) => m2.cmp(&m1),
    };
    Some(match ord {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    })
}
