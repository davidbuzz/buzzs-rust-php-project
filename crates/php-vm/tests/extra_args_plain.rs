// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! A plain call with more arguments than the function declares
//! (`Vm::push_simple_ucall`): the extras are what `func_get_args()` and
//! `func_num_args()` see, with defaults, a typed parameter, and an extra
//! object argument released after the call's compiled variables at the
//! return. Expected output from `/usr/bin/php8.5 -n`.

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
fn extra_arguments_of_plain_calls_match_php() {
    let sink = Sink::default();
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(
        br#"<?php
function fargs() { return func_get_args(); }
function fn1($a) { return [func_num_args(), func_get_args(), $a]; }
function opt($a, $b = 5) { return [func_get_args(), $b]; }
function ty(int $a) { return func_get_args(); }
function holds($a) { $o = new stdClass; return func_num_args(); }
class D { function __destruct() { echo "destruct\n"; } }
function release_order($a) { echo "in\n"; }
for ($i = 0; $i < 4; $i++) {
    var_dump(fargs($i, "s$i"), fn1(1, 2, 3), opt(1), opt(1, 2, 3), ty("7", 8));
    release_order(1, new D);
    echo "after\n";
    $s = 'x' . $i; $r = fargs($s, [$s]); $s .= 'y'; var_dump($r);
}
"#,
        "t.php",
    );
    drop(vm);
    let out = String::from_utf8(sink.0.borrow().clone()).expect("UTF-8 output");
    assert_eq!(
        out,
        r#"array(2) {
  [0]=>
  int(0)
  [1]=>
  string(2) "s0"
}
array(3) {
  [0]=>
  int(3)
  [1]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [2]=>
  int(1)
}
array(2) {
  [0]=>
  array(1) {
    [0]=>
    int(1)
  }
  [1]=>
  int(5)
}
array(2) {
  [0]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [1]=>
  int(2)
}
array(2) {
  [0]=>
  int(7)
  [1]=>
  int(8)
}
in
destruct
after
array(2) {
  [0]=>
  string(2) "x0"
  [1]=>
  array(1) {
    [0]=>
    string(2) "x0"
  }
}
array(2) {
  [0]=>
  int(1)
  [1]=>
  string(2) "s1"
}
array(3) {
  [0]=>
  int(3)
  [1]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [2]=>
  int(1)
}
array(2) {
  [0]=>
  array(1) {
    [0]=>
    int(1)
  }
  [1]=>
  int(5)
}
array(2) {
  [0]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [1]=>
  int(2)
}
array(2) {
  [0]=>
  int(7)
  [1]=>
  int(8)
}
in
destruct
after
array(2) {
  [0]=>
  string(2) "x1"
  [1]=>
  array(1) {
    [0]=>
    string(2) "x1"
  }
}
array(2) {
  [0]=>
  int(2)
  [1]=>
  string(2) "s2"
}
array(3) {
  [0]=>
  int(3)
  [1]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [2]=>
  int(1)
}
array(2) {
  [0]=>
  array(1) {
    [0]=>
    int(1)
  }
  [1]=>
  int(5)
}
array(2) {
  [0]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [1]=>
  int(2)
}
array(2) {
  [0]=>
  int(7)
  [1]=>
  int(8)
}
in
destruct
after
array(2) {
  [0]=>
  string(2) "x2"
  [1]=>
  array(1) {
    [0]=>
    string(2) "x2"
  }
}
array(2) {
  [0]=>
  int(3)
  [1]=>
  string(2) "s3"
}
array(3) {
  [0]=>
  int(3)
  [1]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [2]=>
  int(1)
}
array(2) {
  [0]=>
  array(1) {
    [0]=>
    int(1)
  }
  [1]=>
  int(5)
}
array(2) {
  [0]=>
  array(3) {
    [0]=>
    int(1)
    [1]=>
    int(2)
    [2]=>
    int(3)
  }
  [1]=>
  int(2)
}
array(2) {
  [0]=>
  int(7)
  [1]=>
  int(8)
}
in
destruct
after
array(2) {
  [0]=>
  string(2) "x3"
  [1]=>
  array(1) {
    [0]=>
    string(2) "x3"
  }
}
"#
    );
}
