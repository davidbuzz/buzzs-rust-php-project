// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Arguments of prepared calls passed inside the tape's core
//! (`send_in_core`): sends after an argument computed by a nested call,
//! by-reference parameters of defined, undefined and array-element
//! variables, temporaries, variadics, method and static calls. Expected
//! output: PHP 8.5.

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
fn sends_in_the_core_match_php() {
    let src = r#"<?php
function g($x) { return $x * 2; }
function f($a, $b, $c) { return "$a-$b-$c"; }
function r(&$x, $y) { $x .= $y; return strlen($x); }
function v($a, ...$rest) { return $a . ':' . implode(',', $rest); }
function arr(array $a, $k) { return $a[$k] ?? 'none'; }
class C { function m($a, $b) { return $a + $b; } static function s($a, &$b) { $b = $a; return $a; } }
$o = new C;
$out = [];
for ($i = 0; $i < 2000; $i++) {
    $s = "s$i";
    $out[] = f($i, g($i), $s . "x");
    $u = null;
    r($u, "a"); r($s, g(1));
    $arr = ['k' => $i];
    $out[] = r($arr['k'], "z");
    $out[] = v($i, g($i), $s, [1][0]);
    $out[] = arr($arr, 'k') . arr([1, 2], g(0));
    $out[] = $o->m($i, g($i)) + C::s(g($i), $t) + $t;
    unset($undef);
    r($undef, "q");
    $out[] = $undef;
}
echo count($out), " ", md5(implode("|", $out)), "\n";
echo implode("|", array_slice($out, -14)), "\n";
"#;
    let expected = r#"12000 5045a476af070fdcdcad7043a0266ef8
13979|q|1998-3996-s1998x|5|1998:3996,s19982,1|1998z1|13986|q|1999-3998-s1999x|5|1999:3998,s19992,1|1999z1|13993|q
"#;
    assert_eq!(run(src), expected);
}
