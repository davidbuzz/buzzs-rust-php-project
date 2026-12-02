// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Direct leaf builtins: functions of strings that give a string
//! (ref: `ext/standard/string.c`, `url.c`, `base64.c`).

use super::{str_value, Entry};
use crate::vm::Vm;
use php_runtime::{Value, ZStr};

/// A function of one string whose handler cannot report.
macro_rules! of_string {
    ($name:ident, $body:expr) => {
        fn $name(_vm: &Vm, args: &[&Value]) -> Option<Value> {
            let [Value::Str(s)] = args else {
                return None;
            };
            let f: fn(&ZStr) -> Value = $body;
            Some(f(s))
        }
    };
}

of_string!(strrev, |s| str_value(php_stdstr::transform::strrev(
    s.as_bytes()
)));
of_string!(bin2hex, |s| str_value(php_stdstr::transform::bin2hex(
    s.as_bytes()
)));
of_string!(str_rot13, |s| str_value(php_stdstr::transform::str_rot13(
    s.as_bytes()
)));
of_string!(base64_encode, |s| str_value(
    php_stdstr::base64::base64_encode(s.as_bytes())
));
of_string!(urlencode, |s| str_value(php_stdstr::url::urlencode(
    s.as_bytes()
)));
of_string!(rawurlencode, |s| str_value(php_stdstr::url::rawurlencode(
    s.as_bytes()
)));
of_string!(urldecode, |s| str_value(php_stdstr::url::urldecode(
    s.as_bytes()
)));
of_string!(rawurldecode, |s| str_value(php_stdstr::url::rawurldecode(
    s.as_bytes()
)));
of_string!(addslashes, |s| {
    if php_stdstr::slashes::needs_addslashes(s.as_bytes()) {
        str_value(php_stdstr::slashes::addslashes(s.as_bytes()))
    } else {
        Value::Str(s.clone())
    }
});
of_string!(stripslashes, |s| {
    if php_stdstr::search::find_byte(s.as_bytes(), b'\\').is_some() {
        str_value(php_stdstr::slashes::stripslashes(s.as_bytes()))
    } else {
        Value::Str(s.clone())
    }
});

/// `mt_getrandmax()`, `getrandmax()`.
fn getrandmax(_vm: &Vm, args: &[&Value]) -> Option<Value> {
    args.is_empty().then_some(Value::Int(2_147_483_647))
}

pub(super) const ENTRIES: &[Entry] = &[
    (b"strrev", strrev),
    (b"bin2hex", bin2hex),
    (b"str_rot13", str_rot13),
    (b"base64_encode", base64_encode),
    (b"urlencode", urlencode),
    (b"rawurlencode", rawurlencode),
    (b"urldecode", urldecode),
    (b"rawurldecode", rawurldecode),
    (b"addslashes", addslashes),
    (b"stripslashes", stripslashes),
    (b"mt_getrandmax", getrandmax),
    (b"getrandmax", getrandmax),
];
