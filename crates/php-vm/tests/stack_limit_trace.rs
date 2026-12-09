// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! The stack-size error of a callback a builtin calls is made with the
//! callback's frame on the stack, as php-src's (`zend_call_function`):
//! `#0 [internal function]: {closure}(...)` heads its trace, though none of
//! the callback's code ran. Expected output from `/usr/bin/php8.5 -n -d
//! zend.max_allowed_stack_size=512K`.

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
fn callback_frame_heads_the_stack_size_error_trace() {
    const STACK: usize = 64 << 20;
    let out = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(|| {
            let sink = Sink::default();
            let options = VmOptions {
                ini: vec![(
                    "zend.max_allowed_stack_size".to_string(),
                    "512K".to_string(),
                )],
            };
            let mut vm = common::vm_with_stdlib(&options, Box::new(sink.clone()));
            vm.set_native_stack_size(STACK);
            vm.run_script(
                br#"<?php
function f() { return array_map(function () { return f(); }, [1]); }
try { f(); } catch (Error $e) {
    $t = explode("\n", $e->getTraceAsString());
    echo $t[0], "\n", $t[1], "\n";
}
"#,
                "t.php",
            );
            drop(vm);
            let out = sink.0.borrow().clone();
            String::from_utf8_lossy(&out).into_owned()
        })
        .expect("spawn")
        .join()
        .expect("join");
    assert_eq!(
        out,
        "#0 [internal function]: {closure:f():2}(1)\n#1 t.php(2): array_map(Object(Closure), Array)\n"
    );
}
