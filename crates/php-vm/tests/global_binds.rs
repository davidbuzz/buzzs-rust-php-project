// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! `global` statements on their warm path (`Vm::bind_global_cached`)
//! whose proof about the global-scope frame is remembered
//! (`Vm::global_proof`): the main script changing, unsetting and
//! re-referencing the variable between binds, binds from deep calls,
//! `$GLOBALS` writes and reference rebinding in a function, a top-level
//! `eval` frame defining and unsetting it, a fiber suspended while the
//! main script changes it, `extract()`. Expected output: PHP 8.5.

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

#[test]
fn global_binds_follow_the_global_scope() {
    let out = run(r##"<?php
function show() { global $x, $y; $r = var_export($x ?? 'unset', true) . ' ' . var_export($y ?? 'unset', true); $x = ($x ?? '') . '.'; return $r; }
function setref() { global $x; $GLOBALS['x'] = &$GLOBALS['z']; }
function deep($n) { return $n ? deep($n - 1) : show(); }
for ($i = 0; $i < 4; $i++) echo show(), "\n";
$x = 5;
for ($i = 0; $i < 3; $i++) echo deep(3), "\n";
$z = 'zz';
setref();
for ($i = 0; $i < 3; $i++) echo show(), "\n";
$x = 'main';
echo show(), "\n";
eval('$y = \'inc-y\';
for ($i = 0; $i < 3; $i++) { echo show(), "\\n"; }
$x = \'inc-x\';
echo show(), "\\n";
unset($x);
echo show(), "\\n";
');
echo show(), ' ', var_export($x, true), "\n";
unset($x);
for ($i = 0; $i < 3; $i++) echo show(), "\n";
$f = new Fiber(function () { for ($i = 0; $i < 3; $i++) { echo 'f ', show(), "\n"; Fiber::suspend(); } });
$f->start();
$x = 'between';
$f->resume();
unset($x);
$f->resume();
$x = [1];
$f->resume();
echo show(), "\n";
eval('$x = "ev"; echo show(), "\n"; echo show(), "\n";');
extract(['x' => 'extracted']);
echo show(), "\n";
$GLOBALS['x'] = 'gl';
echo show(), "\n";
function g2() { global $x; $x = 'from-g2'; }
g2(); g2();
echo var_export($x, true), ' ', show(), "\n";
"##);
    assert_eq!(
        out,
        r##"'unset' 'unset'
'.' 'unset'
'..' 'unset'
'...' 'unset'
5 'unset'
'5.' 'unset'
'5..' 'unset'
'zz' 'unset'
'zz.' 'unset'
'zz..' 'unset'
'main' 'unset'
'main.' 'inc-y'
'main..' 'inc-y'
'main...' 'inc-y'
'inc-x' 'inc-y'
'unset' 'inc-y'
'.' 'inc-y' '..'
'unset' 'inc-y'
'.' 'inc-y'
'..' 'inc-y'
f '...' 'inc-y'
f 'between' 'inc-y'
f 'unset' 'inc-y'

Warning: Array to string conversion in t.php on line 2
array (
  0 => 1,
) 'inc-y'
'ev' 'inc-y'
'ev.' 'inc-y'
'extracted' 'inc-y'
'gl' 'inc-y'
'from-g2' 'from-g2' 'inc-y'
"##
    );
}
