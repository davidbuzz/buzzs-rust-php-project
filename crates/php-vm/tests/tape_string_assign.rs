// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! The tape's variable assignments (`TOp::AssignC`, `TOp::AssignT`) with
//! strings on either side: counted strings copied and released inline,
//! in-word and interned ones copied as their bits, `$c = $c`, a copy
//! separated by `.=`, a scalar and an array over a string. The loop is
//! taped at once. Expected output from `/usr/bin/php8.5 -n`.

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
fn string_assignments_on_the_tape_match_php() {
    php_vm::set_loops_at_once(true);
    let sink = Sink::default();
    let mut vm = Vm::new(&VmOptions::default(), Box::new(sink.clone()));
    let _ = vm.run_script(
        br#"<?php
function f($a, $b) { return $a; }
function run() {
    $r = 'x'; $c = 'start'; $k = null;
    for ($i = 0; $i < 6; $i++) {
        $s = 'ab' . $i;          // a counted string
        $r = f($s, $i);          // a counted string over a string
        $t = $r;                 // a copy (refcount) over the previous copy
        $r = 'lit';              // a literal over a counted string
        $t .= '!';               // the copy separates
        $c = $t;                 // counted over counted
        $c = $c;                 // the same slot
        $k = $i;                 // a scalar over a string, then a string over it
        $k = $s;
        $r = f('xyz', 1);        // an interned string over a literal
        echo "$i $s $r $t $c $k\n";
    }
    $arr = [1]; $x = 'str'; $x = $arr; $arr[] = 2; echo $x[0], isset($x[1]) ? 'y' : 'n', $arr[1], "\n";
}
run();
"#,
        "t.php",
    );
    drop(vm);
    let out = String::from_utf8(sink.0.borrow().clone()).expect("UTF-8 output");
    assert_eq!(
        out,
        "0 ab0 xyz ab0! ab0! ab0\n1 ab1 xyz ab1! ab1! ab1\n2 ab2 xyz ab2! ab2! ab2\n3 ab3 xyz ab3! ab3! ab3\n4 ab4 xyz ab4! ab4! ab4\n5 ab5 xyz ab5! ab5! ab5\n1n2\n"
    );
}
