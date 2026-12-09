// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Stack traces as strings (`Exception::getTraceAsString`, `__toString`,
//! `debug_print_backtrace`), built as bytes: arguments of each kind,
//! escaped and truncated strings (`zend.exception_string_param_max_len`),
//! named arguments, and a function name that is not UTF-8, kept byte for
//! byte. Expected output (`trace_strings.out`) from `/usr/bin/php8.5 -n`.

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
fn trace_strings_match_php() {
    let sink = Sink::default();
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(include_bytes!("trace_strings.php"), "t.php");
    drop(vm);
    let out = sink.0.borrow().clone();
    assert_eq!(out, include_bytes!("trace_strings.out"));
}
