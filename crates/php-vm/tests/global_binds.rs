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


/// `global` binds made inside the tape's core (`bind_global_in_core`):
/// several functions binding the same globals in a hot loop, a re-bind
/// inside a loop, a global unset and redefined through `$GLOBALS` between
/// two binds in one function, a reference taken to a bound global, a
/// global first defined by the bind, and one defined by the main script
/// between two calls. Expected output: PHP 8.5.
#[test]
fn global_binds_in_the_core() {
    let src = r#"<?php
$a = 1; $b = [1, 2]; $c = "x";
function f() { global $a, $b; $a++; $b[] = $a; return count($b); }
function g() { global $c; $c .= "y"; return $c; }
function h() { global $a; unset($GLOBALS['a']); $GLOBALS['a'] = 100; global $a; return $a; }
function k() { global $d; $d = ($d ?? 0) + 1; return $d; }
function r() { global $a; $x = &$a; $x += 10; return $a; }
function loop() { $s = 0; for ($i = 0; $i < 50; $i++) { global $a; $s += $a; } return $s; }
$t = 0;
for ($i = 0; $i < 3000; $i++) {
    $t += f(); g();
    if ($i == 1500) { echo h(), "\n"; }
    $t += k() + r() % 7 + loop() % 3;
    if ($i == 2000) { $a = 5; $c = "reset"; }
}
echo $t, " ", $a, " ", count($b), " ", strlen($c), " ", $d, "\n";
function m() { global $zz; return isset($zz) ? $zz : "unset"; }
echo m(), "\n"; $zz = "now"; echo m(), "\n";
"#;
    let expected = r#"100
9021005 10994 3002 1004 3000
unset
now
"#;
    assert_eq!(run(src), expected);
}
