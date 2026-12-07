// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Planned calls of functions the JIT compiles whole (`calls::call_native_whole`,
//! leaf state `LEAF_NATIVE`): int and float arguments from variables,
//! literals and temporaries, recursion, an int overflow the machine code
//! hands back (the interpreted body then makes the call), a string, a
//! reference and an array argument (made the usual way). The JIT as
//! configured (on by default on x86-64 Linux). Expected output: PHP 8.5.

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

/// Runs `source` as `t.php` with run-tests.php's `fatal_error_backtraces=0`.
fn run(source: &str) -> String {
    let sink = Sink::default();
    let options = VmOptions {
        ini: vec![("fatal_error_backtraces".to_string(), "0".to_string())],
    };
    let mut vm = Vm::new(&options, Box::new(sink.clone()));
    vm.run_script(source.as_bytes(), "t.php");
    drop(vm);
    let output = sink.0.borrow().clone();
    String::from_utf8(output).expect("UTF-8 output")
}

const SRC: &str = r##"<?php
function add($a, $b) { return $a + $b; }
function fib($n) { return $n < 2 ? $n : fib($n - 1) + fib($n - 2); }
function sq($x) { return $x * $x; }
function big($a) { return $a * 4611686018427387904; }
$s = 0; $f = 0.0;
for ($i = 0; $i < 3000; $i++) {
    $s += add($i, 3); $s += add($i, -$i); $f += sq($i * 0.5);
    $t = add($i, 1) + add(2, $i);
    $s += $t;
}
echo $s, ' ', $f, "\n";
echo fib(20), "\n";
for ($i = 0; $i < 300; $i++) { $b = big($i); }
var_dump($b, big(1), big(0));
var_dump(add('3', 4), add(1.5, 2), add(PHP_INT_MAX, 1), sq(3037000500));
$r = 5; $rr = &$r; var_dump(add($r, 1));
try { add([], 1); } catch (TypeError $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
"##;

const EXPECTED: &str = r##"13513500 2248875125
6765
float(1.378894119509789E+21)
int(4611686018427387904)
int(0)
int(7)
float(3.5)
float(9.223372036854776E+18)
float(9.22337203700025E+18)
int(6)
TypeError: Unsupported operand types: array + int
"##;

#[test]
fn native_whole_calls_match_php() {
    assert_eq!(run(SRC), EXPECTED);
}
