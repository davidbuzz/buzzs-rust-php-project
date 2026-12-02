// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Direct leaf builtins: date, info, class and other functions.

use super::{str_value, Entry};
use crate::vm::Vm;
use php_bcmath::{BcError, BcMath};
use php_runtime::{Value, ZStr};

/// `checkdate(int $month, int $day, int $year)`
/// (ref: `ext/date/php_date.c` `PHP_FUNCTION(checkdate)`).
fn checkdate(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    let [Value::Int(m), Value::Int(d), Value::Int(y)] = args else {
        return None;
    };
    const DAYS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let (m, d, y) = (*m, *d, *y);
    if !(1..=32767).contains(&y) || !(1..=12).contains(&m) || d < 1 {
        return Some(Value::Bool(false));
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = DAYS[usize::try_from(m - 1).ok()?] + i64::from(leap && m == 2);
    Some(Value::Bool(d <= last))
}

/// `hash_equals(string $known, string $user)`
/// (ref: `ext/hash/hash.c` `PHP_FUNCTION(hash_equals)`).
fn hash_equals(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    let [Value::Str(known), Value::Str(user)] = args else {
        return None;
    };
    Some(Value::Bool(php_hash::hash_equals(
        known.as_bytes(),
        user.as_bytes(),
    )))
}

/// `get_debug_type(mixed $value)` of a non-resource
/// (ref: `Zend/zend_builtin_functions.c` `ZEND_FUNCTION(get_debug_type)`).
fn get_debug_type(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    let [v] = args else {
        return None;
    };
    let name = match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Str(_) => "string",
        Value::Array(_) => "array",
        Value::Object(o) => {
            let c = crate::object::class_of(o);
            if c.flags & crate::class::cflags::ANON == 0 {
                return Some(Value::Str(c.name.clone()));
            }
            let parent = c
                .parent
                .as_ref()
                .map(|p| p.name.to_string_lossy())
                .or_else(|| c.interfaces.first().map(|i| i.name.to_string_lossy()));
            return Some(str_value(
                format!("{}@anonymous", parent.unwrap_or_else(|| "class".into())).into_bytes(),
            ));
        }
        _ => return None,
    };
    Some(Value::Str(ZStr::from(name)))
}

/// `phpversion()` without an extension name
/// (ref: `ext/standard/info.c` `PHP_FUNCTION(phpversion)`).
fn phpversion(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    args.is_empty()
        .then(|| Value::Str(ZStr::from(crate::PHP_VERSION)))
}

/// `get_error_handler()`
/// (ref: `Zend/zend_builtin_functions.c` `ZEND_FUNCTION(get_error_handler)`).
fn get_error_handler(vm: &Vm, args: &[&Value]) -> Option<Value> {
    if !args.is_empty() {
        return None;
    }
    Some(
        vm.error_handlers
            .last()
            .map_or(Value::Null, |h| h.callback.clone()),
    )
}

/// `get_exception_handler()`
/// (ref: `Zend/zend_builtin_functions.c` `ZEND_FUNCTION(get_exception_handler)`).
fn get_exception_handler(vm: &Vm, args: &[&Value]) -> Option<Value> {
    if !args.is_empty() {
        return None;
    }
    Some(vm.exception_handlers.last().cloned().unwrap_or(Value::Null))
}

/// `get_include_path()` (ref: `ext/standard/basic_functions.c`).
fn get_include_path(vm: &Vm, args: &[&Value]) -> Option<Value> {
    if !args.is_empty() {
        return None;
    }
    Some(
        vm.ini
            .ini_get("include_path")
            .map_or(Value::Bool(false), str_value),
    )
}

/// The longest result `str_repeat()` builds here: the handler checks the
/// memory limit for a larger one, so only a small one is answered.
const STR_REPEAT_MAX: usize = 256;

/// `str_repeat(string $string, int $times)` of a small result
/// (ref: `ext/standard/string.c` `PHP_FUNCTION(str_repeat)`).
fn str_repeat(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    let [Value::Str(s), Value::Int(times)] = args else {
        return None;
    };
    let times = *times;
    if times < 0 {
        return None;
    }
    if s.is_empty() || times == 0 {
        return Some(Value::Str(ZStr::empty()));
    }
    if times == 1 {
        return Some(Value::Str(s.clone()));
    }
    let total = s.len().checked_mul(usize::try_from(times).ok()?)?;
    if total > STR_REPEAT_MAX {
        return None;
    }
    let mut buf = [0u8; STR_REPEAT_MAX];
    for chunk in buf[..total].chunks_exact_mut(s.len()) {
        chunk.copy_from_slice(s.as_bytes());
    }
    let out = ZStr::from(&buf[..total]);
    if s.is_valid_utf8() {
        out.mark_valid_utf8();
    }
    Some(Value::Str(out))
}

/// The longest operand and the largest scale the `bc*()` functions answer
/// here (a larger one is the handler's, which checks the memory limit).
const BC_MAX_LEN: usize = 256;
const BC_MAX_SCALE: i64 = 1000;
/// `bcpow()`: the longest base and exponent answered (the result has at
/// most `32 * 99` digits).
const BC_POW_BASE_LEN: usize = 32;
const BC_POW_EXPO_LEN: usize = 2;

/// An operand's bytes: a string (an int would be a `TypeError` under
/// `strict_types`).
fn bc_operand(v: &Value) -> Option<&[u8]> {
    match v {
        Value::Str(s) => Some(s.as_bytes()).filter(|b| b.len() <= BC_MAX_LEN),
        _ => None,
    }
}

/// The `$scale` argument: absent or `null` is `bcmath.scale`.
fn bc_scale(vm: &Vm, arg: Option<&&Value>) -> Option<i64> {
    match arg {
        Some(Value::Int(s)) => Some(*s),
        None | Some(Value::Null) => Some(vm.ini_long("bcmath.scale")),
        _ => None,
    }
    .filter(|s| (0..=BC_MAX_SCALE).contains(s))
}

fn bc_state(scale: i64) -> BcMath {
    let mut bc = BcMath::new();
    bc.set_ini_scale(scale);
    bc
}

fn bc_string(r: Result<String, BcError>) -> Option<Value> {
    r.ok().map(|s| str_value(s.into_bytes()))
}

type BcBinary = fn(&BcMath, &[u8], &[u8], Option<i64>) -> Result<String, BcError>;

/// Shared body of `bcadd()` and the like: two operands and a scale.
fn bc_binary(vm: &Vm, args: &[&Value], f: BcBinary, max_len: usize) -> Option<Value> {
    if !(2..=3).contains(&args.len()) {
        return None;
    }
    let scale = bc_scale(vm, args.get(2))?;
    let a = bc_operand(args[0])?;
    let b = bc_operand(args[1])?;
    if a.len() > max_len || b.len() > max_len {
        return None;
    }
    bc_string(f(&bc_state(scale), a, b, Some(scale)))
}

/// `bcadd(string $num1, string $num2, ?int $scale = null)`
/// (ref: `ext/bcmath/bcmath.c` `PHP_FUNCTION(bcadd)`).
fn bcadd(vm: &Vm, args: &[&Value]) -> Option<Value> {
    bc_binary(vm, args, BcMath::bcadd, BC_MAX_LEN)
}

/// `bcsub(string $num1, string $num2, ?int $scale = null)`.
fn bcsub(vm: &Vm, args: &[&Value]) -> Option<Value> {
    bc_binary(vm, args, BcMath::bcsub, BC_MAX_LEN)
}

/// `bcmul(string $num1, string $num2, ?int $scale = null)`.
fn bcmul(vm: &Vm, args: &[&Value]) -> Option<Value> {
    bc_binary(vm, args, BcMath::bcmul, BC_MAX_LEN)
}

/// `bcdiv(string $num1, string $num2, ?int $scale = null)`.
fn bcdiv(vm: &Vm, args: &[&Value]) -> Option<Value> {
    bc_binary(vm, args, BcMath::bcdiv, BC_MAX_LEN)
}

/// `bcmod(string $num1, string $num2, ?int $scale = null)`.
fn bcmod(vm: &Vm, args: &[&Value]) -> Option<Value> {
    bc_binary(vm, args, BcMath::bcmod, BC_MAX_LEN)
}

/// `bcpow(string $num, string $exponent, ?int $scale = null)` of a small
/// result.
fn bcpow(vm: &Vm, args: &[&Value]) -> Option<Value> {
    if args
        .get(1)
        .is_none_or(|e| bc_operand(e).is_none_or(|e| e.len() > BC_POW_EXPO_LEN))
    {
        return None;
    }
    bc_binary(vm, args, BcMath::bcpow, BC_POW_BASE_LEN)
}

/// `bcsqrt(string $num, ?int $scale = null)`.
fn bcsqrt(vm: &Vm, args: &[&Value]) -> Option<Value> {
    if !(1..=2).contains(&args.len()) {
        return None;
    }
    let scale = bc_scale(vm, args.get(1))?;
    let n = bc_operand(args[0])?;
    bc_string(bc_state(scale).bcsqrt(n, Some(scale)))
}

/// `bccomp(string $num1, string $num2, ?int $scale = null)`.
fn bccomp(vm: &Vm, args: &[&Value]) -> Option<Value> {
    if !(2..=3).contains(&args.len()) {
        return None;
    }
    let scale = bc_scale(vm, args.get(2))?;
    let a = bc_operand(args[0])?;
    let b = bc_operand(args[1])?;
    let r = bc_state(scale).bccomp(a, b, Some(scale)).ok()?;
    Some(Value::Int(r))
}

/// `bcpowmod(string $num, string $exponent, string $modulus, ?int $scale = null)`
/// of small operands.
fn bcpowmod(vm: &Vm, args: &[&Value]) -> Option<Value> {
    if !(3..=4).contains(&args.len()) {
        return None;
    }
    let scale = bc_scale(vm, args.get(3))?;
    let n = bc_operand(args[0])?;
    let e = bc_operand(args[1])?;
    let m = bc_operand(args[2])?;
    if n.len() > 64 || e.len() > 64 || m.len() > 64 {
        return None;
    }
    bc_string(bc_state(scale).bcpowmod(n, e, m, Some(scale)))
}

pub(super) const ENTRIES: &[Entry] = &[
    (b"checkdate", checkdate),
    (b"hash_equals", hash_equals),
    (b"get_debug_type", get_debug_type),
    (b"phpversion", phpversion),
    (b"get_error_handler", get_error_handler),
    (b"get_exception_handler", get_exception_handler),
    (b"get_include_path", get_include_path),
    (b"str_repeat", str_repeat),
    (b"bcadd", bcadd),
    (b"bcsub", bcsub),
    (b"bcmul", bcmul),
    (b"bcdiv", bcdiv),
    (b"bcmod", bcmod),
    (b"bcpow", bcpow),
    (b"bcsqrt", bcsqrt),
    (b"bccomp", bccomp),
    (b"bcpowmod", bcpowmod),
];
