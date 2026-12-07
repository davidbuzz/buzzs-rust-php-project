// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Planned calls of the simple shapes (`calls::call_simple`,
//! `calls::call_simple_method`: arguments that are all variables, no
//! types, defaults or variadics), repeated over rounds so that the later
//! ones take that path: copy-on-write of an array argument, a reference
//! or undefined argument (the call made the usual way), recursion,
//! receivers of several classes at one site (handed to the general
//! planned call), `$this` as receiver, a private method, a receiver that
//! becomes `null`, and destructor order of an argument. Expected output:
//! PHP 8.5.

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
fn simple_planned_calls_behave_as_calls() {
    let out = run(r##"<?php
function g($a, $b) { $a[] = 'g'; return count($a) . ':' . (is_object($b) ? get_class($b) : var_export($b, true)); }
function rec($n, $acc) { if ($n === 0) { return $acc; } return rec($n - 1, $acc . $n); }
class D { public $n; function __construct($n) { $this->n = $n; } function __destruct() { echo "destruct {$this->n}\n"; } }
class P { public $v = 'p'; function m($a, $b) { return "P::m {$this->v} $a $b"; } function viaThis($a) { return $this->m($a, $a); }
  private function priv($a) { return "priv $a"; } function callPriv($a) { return $this->priv($a); } }
class Q extends P { public $v = 'q'; }
class R extends P { function m($a, $b) { return "R::m $a $b"; } }
class S { function m($a, $b) { return "S::m $a $b"; } }
for ($round = 0; $round < 4; $round++) {
  echo "round $round\n";
  $arr = [1, 2]; $obj = new D("r$round"); $s = "str"; $f = 1.5;
  echo g($arr, $s), ' ', g($arr, $obj), ' ', g($arr, $f), ' ', count($arr), "\n";
  $ref = 5; $alias = &$ref; echo g($arr, $ref), "\n"; unset($alias);
  if ($round === 2) { unset($s); }
  echo @g($arr, $s), "\n";
  echo rec(5, ''), "\n";
  $p = new P; $q = new Q; $r = new R; $t = new S;
  foreach ([$p, $q, $r, $t, $p] as $o) { echo $o->m($round, 'x'), "\n"; }
  echo $p->viaThis('t'), ' ', $q->viaThis('u'), ' ', $r->viaThis('w'), ' ', $p->callPriv('z'), "\n";
  $o = $round === 3 ? null : $p;
  try { echo $o->m(1, 2), "\n"; } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
  $tmp = new D("arg$round"); echo g([], $tmp), "\n"; $tmp = null;
  echo "end round $round\n";
}
"##);
    assert_eq!(
        out,
        r##"round 0
3:'str' 3:D 3:1.5 2
3:5
3:'str'
54321
P::m p 0 x
P::m q 0 x
R::m 0 x
S::m 0 x
P::m p 0 x
P::m p t t P::m q u u R::m w w priv z
P::m p 1 2
1:D
destruct arg0
end round 0
round 1
destruct r0
3:'str' 3:D 3:1.5 2
3:5
3:'str'
54321
P::m p 1 x
P::m q 1 x
R::m 1 x
S::m 1 x
P::m p 1 x
P::m p t t P::m q u u R::m w w priv z
P::m p 1 2
1:D
destruct arg1
end round 1
round 2
destruct r1
3:'str' 3:D 3:1.5 2
3:5
3:NULL
54321
P::m p 2 x
P::m q 2 x
R::m 2 x
S::m 2 x
P::m p 2 x
P::m p t t P::m q u u R::m w w priv z
P::m p 1 2
1:D
destruct arg2
end round 2
round 3
destruct r2
3:'str' 3:D 3:1.5 2
3:5
3:'str'
54321
P::m p 3 x
P::m q 3 x
R::m 3 x
S::m 3 x
P::m p 3 x
P::m p t t P::m q u u R::m w w priv z
Error: Call to a member function m() on null
1:D
destruct arg3
end round 3
destruct r3
"##
    );
}
