// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Direct leaf builtins: pure functions the tape evaluates at the call
//! site, from the sent values, without readying an `Args` record or
//! running the extension's handler (the C VM's frameless call; ref:
//! `Zend/zend_vm_def.h` `ZEND_FRAMELESS_ICALL_*`).
//!
//! A function here answers only the argument shapes for which its handler
//! reports nothing and throws nothing (`None` for any other, which the
//! framed call then settles), and computes what the handler computes.
//!
//! The functions are in groups, one file each; a group has at most
//! [`GROUP_SIZE`] entries, and a function's leaf class is [`BASE`] plus
//! `GROUP_SIZE` times its group's number plus its index in the group.

use crate::vm::Vm;
use php_runtime::{Value, ZStr};

mod arrays;
mod math;
mod mbstring;
mod misc;
mod strings;
mod text;

/// One direct function: the VM (read only: the sent values borrow its frame), the sent values, the result or `None` (not a shape
/// it answers).
pub(super) type DirectFn = fn(&Vm, &[&Value]) -> Option<Value>;

/// A group's entry: the function's lower-case name and its evaluation.
pub(super) type Entry = (&'static [u8], DirectFn);

/// A string result.
fn str_value(bytes: Vec<u8>) -> Value {
    Value::Str(ZStr::from(bytes))
}

/// The most entries of a group.
pub(crate) const GROUP_SIZE: u8 = 32;

/// The first leaf class of a direct function.
pub(crate) const BASE: u8 = 64;

/// The groups, in the order of their numbers.
const GROUPS: [&[Entry]; 6] = [
    strings::ENTRIES,
    text::ENTRIES,
    arrays::ENTRIES,
    math::ENTRIES,
    misc::ENTRIES,
    mbstring::ENTRIES,
];

/// The leaf class of the direct function named `lc`, if there is one.
pub(crate) fn class_of(lc: &[u8]) -> Option<u8> {
    for (g, entries) in GROUPS.iter().enumerate() {
        if let Some(i) = entries.iter().position(|(name, _)| *name == lc) {
            let g = u8::try_from(g).ok()?;
            let i = u8::try_from(i).ok()?;
            return Some(BASE + g * GROUP_SIZE + i);
        }
    }
    None
}

/// The result of the direct function of leaf class `id` on `args`, `None`
/// when the shape is not one it answers.
#[inline]
pub(crate) fn eval(vm: &Vm, id: u8, args: &[&Value]) -> Option<Value> {
    let k = id.checked_sub(BASE)?;
    let entries = GROUPS.get(usize::from(k / GROUP_SIZE))?;
    let (_, f) = entries.get(usize::from(k % GROUP_SIZE))?;
    f(vm, args)
}

/// Whether `args` have a shape the direct function of leaf class `id`
/// answers (it has no effect to evaluate it: the callers that run the
/// handler instead only need the gate).
pub(crate) fn shape_ok(vm: &Vm, id: u8, args: &[&Value]) -> bool {
    eval(vm, id, args).is_some()
}
