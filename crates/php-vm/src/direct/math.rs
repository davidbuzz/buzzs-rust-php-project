// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Direct leaf builtins: math, random and number-conversion functions.
//!
//! Not here (their libraries are not dependencies of this crate, or they
//! use state or notices): `ip2long`, `inet_pton`, `bc*`, `gmp_*`, `mt_rand`,
//! `rand`. `getrandmax` and `mt_getrandmax` are in the strings group.

use super::{str_value, Entry};
use crate::vm::Vm;
use php_runtime::numeric::str_to_f64;
use php_runtime::Value;
use php_stdstr::error::Notices;
use php_stdstr::math;

/// `pi()` (ref: `ext/standard/math.c` PHP_FUNCTION(pi)).
fn pi(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    args.is_empty()
        .then_some(Value::Float(std::f64::consts::PI))
}

/// `pow()` of ints and floats (ref: `Zend/zend_operators.c` `pow_function`);
/// a base of 0 with a negative exponent is deprecated, so the framed call
/// answers it.
#[allow(clippy::cast_precision_loss)]
fn pow(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    let [a, b] = args else {
        return None;
    };
    match (*a, *b) {
        (Value::Int(base), Value::Int(exp)) => {
            if *exp < 0 {
                if *base == 0 {
                    return None;
                }
                return Some(Value::Float((*base as f64).powf(*exp as f64)));
            }
            let (mut l1, mut l2, mut i) = (1i64, *base, *exp);
            if i == 0 {
                return Some(Value::Int(1));
            } else if l2 == 0 {
                return Some(Value::Int(0));
            }
            while i >= 1 {
                if i % 2 != 0 {
                    i -= 1;
                    match l1.checked_mul(l2) {
                        Some(r) => l1 = r,
                        None => {
                            let d = l1 as f64 * l2 as f64;
                            return Some(Value::Float(d * (l2 as f64).powf(i as f64)));
                        }
                    }
                } else {
                    i /= 2;
                    match l2.checked_mul(l2) {
                        Some(r) => l2 = r,
                        None => {
                            let d = l2 as f64 * l2 as f64;
                            return Some(Value::Float(l1 as f64 * d.powf(i as f64)));
                        }
                    }
                }
            }
            Some(Value::Int(l1))
        }
        (Value::Int(_) | Value::Float(_), Value::Int(_) | Value::Float(_)) => {
            let x = match a {
                Value::Int(i) => *i as f64,
                Value::Float(f) => *f,
                _ => return None,
            };
            let y = match b {
                Value::Int(i) => *i as f64,
                Value::Float(f) => *f,
                _ => return None,
            };
            if x == 0.0 && y < 0.0 {
                return None;
            }
            Some(Value::Float(x.powf(y)))
        }
        _ => None,
    }
}

/// `floatval()` of a scalar (ref: `ext/standard/type.c` PHP_FUNCTION(floatval)).
#[allow(clippy::cast_precision_loss)]
fn floatval(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    let [v] = args else {
        return None;
    };
    Some(Value::Float(match v {
        Value::Float(f) => *f,
        Value::Int(i) => *i as f64,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        Value::Str(s) => str_to_f64(s.as_bytes()),
        _ => return None,
    }))
}

/// A function of one int that gives a string (ref: `ext/standard/math.c`
/// PHP_FUNCTION(decbin), `decoct`, `dechex`).
macro_rules! of_int {
    ($name:ident, $f:path) => {
        fn $name(_vm: &Vm, args: &[&Value]) -> Option<Value> {
            let [Value::Int(n)] = args else {
                return None;
            };
            Some(str_value($f(*n)))
        }
    };
}

of_int!(decbin, math::decbin);
of_int!(decoct, math::decoct);
of_int!(dechex, math::dechex);

/// A function of one string that gives an int or float, when it gives no
/// notice and throws nothing (ref: `ext/standard/math.c`
/// PHP_FUNCTION(bindec), `hexdec`, `octdec`).
macro_rules! to_number {
    ($name:ident, $f:path) => {
        fn $name(_vm: &Vm, args: &[&Value]) -> Option<Value> {
            let [Value::Str(s)] = args else {
                return None;
            };
            let mut notices = Notices::new();
            let n = $f(s.as_bytes(), &mut notices).ok()?;
            if !notices.is_empty() {
                return None;
            }
            Some(match n {
                math::Number::Int(i) => Value::Int(i),
                math::Number::Float(f) => Value::Float(f),
            })
        }
    };
}

to_number!(bindec, math::bindec);
to_number!(hexdec, math::hexdec);
to_number!(octdec, math::octdec);

/// `base_convert()` (ref: `ext/standard/math.c` PHP_FUNCTION(base_convert)):
/// the bases in range and the digits valid, so it gives no notice and
/// throws nothing.
fn base_convert(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    let [Value::Str(s), Value::Int(from), Value::Int(to)] = args else {
        return None;
    };
    let mut notices = Notices::new();
    let r = math::base_convert(s.as_bytes(), *from, *to, &mut notices).ok()?;
    if !notices.is_empty() {
        return None;
    }
    Some(str_value(r))
}

pub(super) const ENTRIES: &[Entry] = &[
    (b"pi", pi),
    (b"pow", pow),
    (b"floatval", floatval),
    (b"decbin", decbin),
    (b"decoct", decoct),
    (b"dechex", dechex),
    (b"bindec", bindec),
    (b"hexdec", hexdec),
    (b"octdec", octdec),
    (b"base_convert", base_convert),
];
