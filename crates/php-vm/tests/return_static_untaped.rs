// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Returns checked against `: static` and `: self` in the returning
//! frame's class context on the untaped path (`Vm::return_simple`): `$this`
//! and `new static` pass as they are, an object of the parent class from a
//! subclass's call still fails. Expected output from `/usr/bin/php8.5 -n`.

use php_vm::{Vm, VmOptions};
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
fn static_and_self_returns_match_php() {
    let sink = Sink::default();
    let mut vm = Vm::new(&VmOptions::default(), Box::new(sink.clone()));
    let _ = vm.run_script(
        br#"<?php
class P {
    public function me(): static { return $this; }
    public function other(): static { return new P; }
    public function mine(): self { return $this; }
    public static function make(): static { return new static; }
}
class Q extends P {}
$q = new Q;
echo get_class($q->me()), " ", get_class($q->mine()), " ", get_class(Q::make()), " ", get_class(P::make()), "\n";
echo get_class((new P)->other()), "\n";
try { $q->other(); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"#,
        "t.php",
    );
    drop(vm);
    let out = String::from_utf8(sink.0.borrow().clone()).expect("UTF-8 output");
    assert_eq!(
        out,
        "Q Q Q P\nP\nP::other(): Return value must be of type Q, P returned\n"
    );
}
