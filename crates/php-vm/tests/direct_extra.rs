// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! The seventh direct-leaf group (`direct/extra.rs`): `htmlspecialchars`,
//! `ucfirst`, `trim`, `str_pad`, `str_split`, `levenshtein`,
//! `similar_text`, `version_compare` and friends, called three times so
//! that the later rounds run from the tape. Shapes the direct function
//! declines (warnings, `ValueError`s) must still report exactly as the
//! generic path does. Expected output (`direct_extra.out`) from
//! `/usr/bin/php8.5`.

use super::common;

use php_vm::VmOptions;
use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

#[derive(Clone, Default)]
struct Sink(Rc<RefCell<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn extra_group_matches_php() {
    let sink = Sink::default();
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("direct_extra.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(out, include_bytes!("direct_extra.out"));
}

#[test]
fn arguments_beside_a_computed_one_match_php() {
    let sink = Sink::default();
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("direct_tail_args.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(out, include_bytes!("direct_tail_args.out"));
}

/// `htmlspecialchars()` of ASCII text with the default flags takes the
/// two-pass fast path; other flags, non-ASCII bytes, invalid UTF-8, an
/// unsupported `default_charset` (its warning on every call) and a
/// single-byte one still give what php8.5 gives.
#[test]
fn htmlspecialchars_fast_path_matches_php() {
    let sink = Sink::default();
    // Short loops: taped at once, so that the tape's call paths run.
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("direct_htmlspecialchars.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(out, include_bytes!("direct_htmlspecialchars.out"));
}

/// Direct builtin calls whose leading literal arguments are counted when
/// the call is prepared (`implode(', ', ...)`): the result when the
/// direct function answers, and the generic call (with the literal sent)
/// when it does not (an object piece, a nested array's warning, a
/// TypeError), as php8.5 gives them.
#[test]
fn leading_literal_arguments_match_php() {
    let sink = Sink::default();
    // Short loops: taped at once, so that the tape's call paths run.
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("direct_lead_lits.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(out, include_bytes!("direct_lead_lits.out"));
}

/// `explode()` with every kind of limit (none, 0, 1, below, at and above
/// the number of pieces, negative), a separator that does not occur, an
/// empty string and multi-byte separators: the direct function's list
/// built to size, the string itself when nothing splits, as php8.5 gives
/// them.
#[test]
fn explode_limits_match_php() {
    let sink = Sink::default();
    // Short loops: taped at once, so that the tape's call paths run.
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("direct_explode.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(out, include_bytes!("direct_explode.out"));
}

/// Callbacks given by name (`array_map('f', $a)`, `'strtoupper'`,
/// `[$obj, 'm']`, `'C::s'`): a lowercase name of a declared function takes
/// the builtin call's fast path without the generic argument check, and a
/// resolved plain user function is called like a closure of it. Uppercase,
/// `\`-prefixed and unknown names, by-reference callbacks, throws,
/// backtraces, `static::`, generators and type errors as php8.5 gives
/// them.
#[test]
fn named_callbacks_match_php() {
    let sink = Sink::default();
    // Short loops: taped at once, so that the tape's call paths run.
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("named_callbacks.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(include_bytes!("named_callbacks.out"))
    );
}

/// `$cv[$key] = v` with an array, an object or a temporary array as the
/// value (the tape's string-key write takes them since it stores any value
/// but a reference): an array stored into itself is separated, a stored
/// array keeps its own copy, an object its handle, a reference's value is
/// copied. Expected output from `/usr/bin/php8.5`.
#[test]
fn assign_key_values_match_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("assign_key_values.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("assign_key_values.out")
    );
}

/// `$this->str[$i]` reads of a string property (the tape's property
/// element read takes an int offset inside the string, from the end when
/// negative; the rest warns on the general path). Expected output from
/// `/usr/bin/php8.5`.
#[test]
fn prop_str_offsets_match_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("prop_str_offsets.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("prop_str_offsets.out")
    );
}

/// `isset($o->$name)` / `empty($o->$name)` / `isset($this->$name)` with
/// the name in a variable or a temporary (the place walk's short path to
/// the property test): visibility from inside and outside, `__isset()` and
/// `__get()`, dynamic and numeric names, a reference base, an undefined
/// name variable's warning. Expected output from `/usr/bin/php8.5`.
#[test]
fn isset_dyn_props_match_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("isset_dyn_props.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("isset_dyn_props.out")
    );
}

/// `<`, `<=`, `>`, `>=` of two strings (the generic interpreter's string
/// fast path): bytes, or numbers when both strings are numeric.
#[test]
fn str_relational_match_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("str_relational.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("str_relational.out")
    );
}

/// Builtins as callbacks (`array_map('strtoupper', ...)`): the frameless
/// functions' inline results, and the framed call for the other values.
#[test]
fn builtin_callbacks_match_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("builtin_callbacks.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("builtin_callbacks.out")
    );
}

/// `new self(...)` on the tape: the scope's own private and protected
/// constructors, and the errors of an inherited private constructor, an
/// abstract class and a missing scope.
#[test]
fn new_self_matches_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("new_self.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(String::from_utf8_lossy(&out), include_str!("new_self.out"));
}

/// Constructors of more than six arguments prepared on the tape, and
/// given back to the generic call (a typed parameter rejecting a value,
/// extra arguments) with all of them.
#[test]
fn ctor_many_args_match_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("ctor_many_args.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("ctor_many_args.out")
    );
}

/// `new self(...)` and `new C` inside `C` into a private or protected
/// constructor that is not a plain call (variadic, unpacked arguments),
/// and the same constructors from other scopes (errors).
#[test]
fn new_own_ctor_matches_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("new_own_ctor.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("new_own_ctor.out")
    );
}

/// Leaf static methods (`C::name()`) on light frames, and the real frame
/// made for one that warns or throws: its class and method in messages
/// and traces.
#[test]
fn static_leaf_matches_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("static_leaf.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("static_leaf.out")
    );
}

/// Leaf methods (`$obj->name()`, `$this->name()`) on light frames: a site
/// that sees another class, private and protected methods, and the real
/// frame made for one that warns or throws.
#[test]
fn method_leaf_matches_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("method_leaf.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("method_leaf.out")
    );
}

/// Methods whose body reads and writes `$this`'s properties (frame
/// leaves, run on their frame at the call): hits, and the rows that
/// leave the body mid-way (undefined property, `__get`, a typed or
/// readonly property, an offset of null).
#[test]
fn frame_leaf_matches_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("frame_leaf.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("frame_leaf.out")
    );
}

/// A planned return of a variable bound by reference (`global`, `static`,
/// a `&` parameter): its value copied out of the reference, with and
/// without a declared return type, used and unused.
#[test]
fn return_ref_cv_matches_php() {
    let sink = Sink::default();
    php_vm::set_loops_at_once(true);
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("return_ref_cv.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("return_ref_cv.out")
    );
}

/// Calls among the arguments of an internal function, computed before its
/// `InitFCall` (`Compiler::early_call_args`): the arguments still run in
/// order, a variable is sent as it was before a later argument changed it,
/// undefined-variable warnings and by-reference notices keep their place.
#[test]
fn early_call_args_match_php() {
    let sink = Sink::default();
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("early_call_args.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(
        String::from_utf8_lossy(&out),
        include_str!("early_call_args.out")
    );
}
