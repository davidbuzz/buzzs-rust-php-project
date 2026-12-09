// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Planned calls of the simple shapes (`calls::call_simple`,
//! `calls::call_simple_method`: arguments that are variables or
//! literals, or none, no types or variadics), repeated over rounds so
//! that the later ones take that path: copy-on-write of an array
//! argument, a reference or undefined argument (the call made the usual
//! way), recursion, receivers of several classes at one site (handed to
//! the general planned call), `$this` as receiver, a private method, a
//! receiver that becomes `null`, destructor order of an argument;
//! literal arguments, calls without arguments, defaults filled in, and
//! too few arguments; static calls (`calls::call_simple_static`):
//! `Name::`, `self::`, `parent::` and `static::` with late static binding
//! forwarded, `parent::` and `self::` instance calls passing `$this`, one
//! site reached from several classes, static variables, and an instance
//! method called statically; arguments read from places
//! (`Shape::FunctionFetch`, `Shape::StaticFetch`): array elements,
//! properties, nested dimensions, `$this->p` to a function and to
//! `self::`/`static::`, an undefined key or property (its warning, the
//! call made the usual way), `__get`, `ArrayAccess`, string offsets and a
//! reference in the element; variadic functions, static and instance
//! methods (extras into the argument buffer): none, some and many
//! extras, `func_get_args()`, defaults before the variadic, an object
//! extra's destructor, place and reference arguments. Expected output:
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

#[test]
fn simple_planned_calls_with_literals_and_defaults() {
    let out = run(r##"<?php
function xp($v) { return var_export($v, true); }
function lits($a, $b, $c) { $a[] = 9; return xp([$a, $b, $c]); }
function none() { static $n = 0; return 'none' . ++$n; }
function dflt($a, $b = 'B', $c = [1], $d = null) { $c[] = $a; return xp([$a, $b, $c, $d]); }
function dfltc($a, $b = PHP_INT_MAX, $c = M_PI) { return "$a $b " . round($c, 2); }
function fargs($a, $b = 2) { return xp(func_get_args()) . func_num_args(); }
class T { public $v = 't'; private $log = [];
  function zero() { return "zero {$this->v}"; }
  function def($x, $y = 'dy') { $this->log[] = $x; return "$x $y " . count($this->log); }
  function run($i) { return $this->zero() . ' ' . $this->def($i) . ' ' . $this->def('lit', 5) . ' ' . $this->def($i, [1, 2][1]); } }
class U extends T { function zero() { return 'U zero'; } }
for ($round = 0; $round < 4; $round++) {
  echo "round $round\n";
  echo lits([1, 2], 'str', 3.5), ' ', lits([], null, true), "\n";
  echo none(), ' ', none(), "\n";
  $x = "x$round";
  echo dflt($x), ' ', dflt('l', 'b'), ' ', dflt($x, $x, [7], 'd'), "\n";
  echo dfltc($round), ' ', fargs($x), ' ', fargs(1, 3), "\n";
  $t = new T; $u = new U;
  foreach ([$t, $u, $t] as $o) { echo $o->zero(), ' | ', $o->def($round), ' | ', $o->run($round), "\n"; }
  try { echo lits(1, 2); } catch (ArgumentCountError $e) { echo get_class($e), "\n"; }
}
"##);
    assert_eq!(
        out,
        r##"round 0
array (
  0 => 
  array (
    0 => 1,
    1 => 2,
    2 => 9,
  ),
  1 => 'str',
  2 => 3.5,
) array (
  0 => 
  array (
    0 => 9,
  ),
  1 => NULL,
  2 => true,
)
none1 none2
array (
  0 => 'x0',
  1 => 'B',
  2 => 
  array (
    0 => 1,
    1 => 'x0',
  ),
  3 => NULL,
) array (
  0 => 'l',
  1 => 'b',
  2 => 
  array (
    0 => 1,
    1 => 'l',
  ),
  3 => NULL,
) array (
  0 => 'x0',
  1 => 'x0',
  2 => 
  array (
    0 => 7,
    1 => 'x0',
  ),
  3 => 'd',
)
0 9223372036854775807 3.14 array (
  0 => 'x0',
)1 array (
  0 => 1,
  1 => 3,
)2
zero t | 0 dy 1 | zero t 0 dy 2 lit 5 3 0 2 4
U zero | 0 dy 1 | U zero 0 dy 2 lit 5 3 0 2 4
zero t | 0 dy 5 | zero t 0 dy 6 lit 5 7 0 2 8
ArgumentCountError
round 1
array (
  0 => 
  array (
    0 => 1,
    1 => 2,
    2 => 9,
  ),
  1 => 'str',
  2 => 3.5,
) array (
  0 => 
  array (
    0 => 9,
  ),
  1 => NULL,
  2 => true,
)
none3 none4
array (
  0 => 'x1',
  1 => 'B',
  2 => 
  array (
    0 => 1,
    1 => 'x1',
  ),
  3 => NULL,
) array (
  0 => 'l',
  1 => 'b',
  2 => 
  array (
    0 => 1,
    1 => 'l',
  ),
  3 => NULL,
) array (
  0 => 'x1',
  1 => 'x1',
  2 => 
  array (
    0 => 7,
    1 => 'x1',
  ),
  3 => 'd',
)
1 9223372036854775807 3.14 array (
  0 => 'x1',
)1 array (
  0 => 1,
  1 => 3,
)2
zero t | 1 dy 1 | zero t 1 dy 2 lit 5 3 1 2 4
U zero | 1 dy 1 | U zero 1 dy 2 lit 5 3 1 2 4
zero t | 1 dy 5 | zero t 1 dy 6 lit 5 7 1 2 8
ArgumentCountError
round 2
array (
  0 => 
  array (
    0 => 1,
    1 => 2,
    2 => 9,
  ),
  1 => 'str',
  2 => 3.5,
) array (
  0 => 
  array (
    0 => 9,
  ),
  1 => NULL,
  2 => true,
)
none5 none6
array (
  0 => 'x2',
  1 => 'B',
  2 => 
  array (
    0 => 1,
    1 => 'x2',
  ),
  3 => NULL,
) array (
  0 => 'l',
  1 => 'b',
  2 => 
  array (
    0 => 1,
    1 => 'l',
  ),
  3 => NULL,
) array (
  0 => 'x2',
  1 => 'x2',
  2 => 
  array (
    0 => 7,
    1 => 'x2',
  ),
  3 => 'd',
)
2 9223372036854775807 3.14 array (
  0 => 'x2',
)1 array (
  0 => 1,
  1 => 3,
)2
zero t | 2 dy 1 | zero t 2 dy 2 lit 5 3 2 2 4
U zero | 2 dy 1 | U zero 2 dy 2 lit 5 3 2 2 4
zero t | 2 dy 5 | zero t 2 dy 6 lit 5 7 2 2 8
ArgumentCountError
round 3
array (
  0 => 
  array (
    0 => 1,
    1 => 2,
    2 => 9,
  ),
  1 => 'str',
  2 => 3.5,
) array (
  0 => 
  array (
    0 => 9,
  ),
  1 => NULL,
  2 => true,
)
none7 none8
array (
  0 => 'x3',
  1 => 'B',
  2 => 
  array (
    0 => 1,
    1 => 'x3',
  ),
  3 => NULL,
) array (
  0 => 'l',
  1 => 'b',
  2 => 
  array (
    0 => 1,
    1 => 'l',
  ),
  3 => NULL,
) array (
  0 => 'x3',
  1 => 'x3',
  2 => 
  array (
    0 => 7,
    1 => 'x3',
  ),
  3 => 'd',
)
3 9223372036854775807 3.14 array (
  0 => 'x3',
)1 array (
  0 => 1,
  1 => 3,
)2
zero t | 3 dy 1 | zero t 3 dy 2 lit 5 3 3 2 4
U zero | 3 dy 1 | U zero 3 dy 2 lit 5 3 3 2 4
zero t | 3 dy 5 | zero t 3 dy 6 lit 5 7 3 2 8
ArgumentCountError
"##
    );
}

#[test]
fn simple_planned_static_calls() {
    let out = run(r##"<?php
class A { public $v = 'a';
  static function who($x = 'd') { return static::class . "/$x"; }
  static function viaSelf($x) { return self::who($x) . ' ' . static::who() . ' ' . A::who($x, 1); }
  function inst($x) { return get_class($this) . ":{$this->v}:$x"; }
  function callInst($x) { return self::inst($x) . ' ' . static::inst('s'); }
  static function cnt() { static $n = 0; return ++$n; } }
class B extends A { public $v = 'b';
  static function who($x = 'bd') { return 'B!' . parent::who($x); }
  function inst($x) { return 'B>' . parent::inst($x); }
  static function viaParent($x) { return parent::viaSelf($x) . ' | ' . parent::who('lit'); } }
class C extends B { public $v = 'c'; }
function f($o, $round) { return $o->callInst($round); }
for ($round = 0; $round < 4; $round++) {
  echo "round $round\n";
  $x = "x$round";
  echo A::viaSelf($x), "\n", B::viaSelf($x), "\n", C::viaSelf($x), "\n";
  echo B::viaParent($x), "\n", C::viaParent($x), "\n";
  foreach ([new A, new B, new C] as $o) { echo f($o, $round), "\n"; }
  echo A::cnt(), B::cnt(), C::cnt(), "\n";
  $arr = [1]; echo A::who($arr === [1] ? 'arr' : 'no'), "\n";
  try { A::inst('static'); } catch (Error $e) { echo get_class($e), "\n"; }
}
"##);
    assert_eq!(
        out,
        r##"round 0
A/x0 A/d A/x0
B/x0 B!B/bd A/x0
C/x0 B!C/bd A/x0
B/x0 B!B/bd A/x0 | B/lit
C/x0 B!C/bd A/x0 | C/lit
A:a:0 A:a:s
B:b:0 B>B:b:s
C:c:0 B>C:c:s
123
A/arr
Error
round 1
A/x1 A/d A/x1
B/x1 B!B/bd A/x1
C/x1 B!C/bd A/x1
B/x1 B!B/bd A/x1 | B/lit
C/x1 B!C/bd A/x1 | C/lit
A:a:1 A:a:s
B:b:1 B>B:b:s
C:c:1 B>C:c:s
456
A/arr
Error
round 2
A/x2 A/d A/x2
B/x2 B!B/bd A/x2
C/x2 B!C/bd A/x2
B/x2 B!B/bd A/x2 | B/lit
C/x2 B!C/bd A/x2 | C/lit
A:a:2 A:a:s
B:b:2 B>B:b:s
C:c:2 B>C:c:s
789
A/arr
Error
round 3
A/x3 A/d A/x3
B/x3 B!B/bd A/x3
C/x3 B!C/bd A/x3
B/x3 B!B/bd A/x3 | B/lit
C/x3 B!C/bd A/x3 | C/lit
A:a:3 A:a:s
B:b:3 B>B:b:s
C:c:3 B>C:c:s
101112
A/arr
Error
"##
    );
}

#[test]
fn simple_planned_calls_with_place_arguments() {
    let out = run(r##"<?php
function f($a, $b = 'B') { if (is_array($a)) { $a[] = 'f'; return count($a) . $b; } return var_export($a, true) . $b; }
class M { private $d = ['x' => 'mx']; function __get($n) { return "magic $n"; } }
class AA implements ArrayAccess { function offsetExists($o): bool { return true; } function offsetGet($o): mixed { return "aa[$o]"; }
  function offsetSet($o, $v): void {} function offsetUnset($o): void {} }
class K { public $p = 'kp'; public $arr = ['k' => ['n' => 'deep']]; public ?K $next = null; const C = 'kc';
  static function s($a, $b = 'sb') { return "s:" . (is_array($a) ? count($a) : $a) . ":$b"; }
  function run($i) { return f($this->p) . ' ' . f($this->arr['k']['n'], $i) . ' ' . self::s($this->p) . ' ' . static::s($this->arr, 'l')
      . ' ' . f($this->next?->p) . ' ' . f(self::C); } }
class L extends K { public $p = 'lp'; }
for ($round = 0; $round < 4; $round++) {
  echo "round $round\n";
  $a = ['k' => 'v', 'arr' => [1, 2], 'n' => ['m' => 'nm']];
  echo f($a['k']), ' ', f($a['arr']), ' ', f($a['n']['m'], $a['k']), ' ', count($a['arr']), "\n";
  echo @f($a['missing']), "\n";
  $s = 'hello'; echo f($s[1]), ' ', f($s[-1]), "\n";
  $o = new K; $l = new L; $l->next = $o;
  echo $o->run($round), "\n", $l->run($round), "\n";
  echo f($o->p), ' ', f($l->next->p), ' ', f($o->arr['k']), "\n";
  $m = new M; echo f($m->zz), "\n";
  $aa = new AA; echo f($aa['q']), "\n";
  $r = 'ref'; $a['r'] = &$r; echo f($a['r']), "\n"; unset($a['r']);
  if ($round === 2) { unset($o->p); }
  echo @f($o->p), "\n";
  echo f($o->arr['k']['n']), K::s($o->arr['k']['n'], $a['k']), "\n";
}
"##);
    assert_eq!(
        out,
        r##"round 0
'v'B 3B 'nm'v 2
NULLB
'e'B 'o'B
'kp'B 'deep'0 s:kp:sb s:1:l NULLB 'kc'B
'lp'B 'deep'0 s:lp:sb s:1:l 'kp'B 'kc'B
'kp'B 'kp'B 2B
'magic zz'B
'aa[q]'B
'ref'B
'kp'B
'deep'Bs:deep:v
round 1
'v'B 3B 'nm'v 2
NULLB
'e'B 'o'B
'kp'B 'deep'1 s:kp:sb s:1:l NULLB 'kc'B
'lp'B 'deep'1 s:lp:sb s:1:l 'kp'B 'kc'B
'kp'B 'kp'B 2B
'magic zz'B
'aa[q]'B
'ref'B
'kp'B
'deep'Bs:deep:v
round 2
'v'B 3B 'nm'v 2
NULLB
'e'B 'o'B
'kp'B 'deep'2 s:kp:sb s:1:l NULLB 'kc'B
'lp'B 'deep'2 s:lp:sb s:1:l 'kp'B 'kc'B
'kp'B 'kp'B 2B
'magic zz'B
'aa[q]'B
'ref'B
NULLB
'deep'Bs:deep:v
round 3
'v'B 3B 'nm'v 2
NULLB
'e'B 'o'B
'kp'B 'deep'3 s:kp:sb s:1:l NULLB 'kc'B
'lp'B 'deep'3 s:lp:sb s:1:l 'kp'B 'kc'B
'kp'B 'kp'B 2B
'magic zz'B
'aa[q]'B
'ref'B
'kp'B
'deep'Bs:deep:v
"##
    );
}

#[test]
fn simple_planned_variadic_calls() {
    let out = run(r##"<?php
function j($v) { return str_replace(["\n", " "], "", var_export($v, true)); }
function v($a, ...$rest) { $rest[] = 'v'; return $a . ':' . j($rest) . ':' . func_num_args() . ':' . j(func_get_args()); }
function v0(...$all) { return count($all) . implode(',', array_map('strval', $all)); }
function vd($a, $b = 'B', ...$r) { return "$a $b " . count($r); }
class D { public $n; function __construct($n) { $this->n = $n; } function __destruct() { echo "destruct {$this->n}\n"; } }
class S { static function sv($x, ...$y) { return static::class . " $x " . count($y); } function mv(...$z) { return 'mv' . count($z); }
  function run($i) { return $this->mv($i, 'l', $i) . ' ' . self::sv($i, $i, 2) . ' ' . static::sv('only'); } }
class T extends S {}
for ($round = 0; $round < 4; $round++) {
  echo "round $round\n";
  $x = "x$round"; $arr = [1, 2];
  echo v($x), ' | ', v($x, 'l', 3), ' | ', v($x, $arr, $x, null, 1.5), "\n";
  echo v0(), ' ', v0($x), ' ', v0($x, 'b', 3, 4, 5, 6), "\n";
  echo vd($x), ' ', vd($x, 'b'), ' ', vd($x, 'b', 1, 2), "\n";
  echo (new S)->run($round), ' ', (new T)->run($round), "\n";
  $d = new D("arg$round"); echo v('a', $d, $d), "\n"; $d = null; echo "after d\n";
  $p = ['k' => 'pk']; echo v($p['k'], $p['k'], $arr), "\n";
  $ref = 1; $alias = &$ref; echo v($x, $ref), "\n"; unset($alias);
}
"##);
    assert_eq!(
        out,
        r##"round 0
x0:array(0=>'v',):1:array(0=>'x0',) | x0:array(0=>'l',1=>3,2=>'v',):3:array(0=>'x0',1=>'l',2=>3,) | x0:array(0=>array(0=>1,1=>2,),1=>'x0',2=>NULL,3=>1.5,4=>'v',):5:array(0=>'x0',1=>array(0=>1,1=>2,),2=>'x0',3=>NULL,4=>1.5,)
0 1x0 6x0,b,3,4,5,6
x0 B 0 x0 b 0 x0 b 2
mv3 S 0 2 S only 0 mv3 T 0 2 T only 0
a:array(0=>\D::__set_state(array('n'=>'arg0',)),1=>\D::__set_state(array('n'=>'arg0',)),2=>'v',):3:array(0=>'a',1=>\D::__set_state(array('n'=>'arg0',)),2=>\D::__set_state(array('n'=>'arg0',)),)
destruct arg0
after d
pk:array(0=>'pk',1=>array(0=>1,1=>2,),2=>'v',):3:array(0=>'pk',1=>'pk',2=>array(0=>1,1=>2,),)
x0:array(0=>1,1=>'v',):2:array(0=>'x0',1=>1,)
round 1
x1:array(0=>'v',):1:array(0=>'x1',) | x1:array(0=>'l',1=>3,2=>'v',):3:array(0=>'x1',1=>'l',2=>3,) | x1:array(0=>array(0=>1,1=>2,),1=>'x1',2=>NULL,3=>1.5,4=>'v',):5:array(0=>'x1',1=>array(0=>1,1=>2,),2=>'x1',3=>NULL,4=>1.5,)
0 1x1 6x1,b,3,4,5,6
x1 B 0 x1 b 0 x1 b 2
mv3 S 1 2 S only 0 mv3 T 1 2 T only 0
a:array(0=>\D::__set_state(array('n'=>'arg1',)),1=>\D::__set_state(array('n'=>'arg1',)),2=>'v',):3:array(0=>'a',1=>\D::__set_state(array('n'=>'arg1',)),2=>\D::__set_state(array('n'=>'arg1',)),)
destruct arg1
after d
pk:array(0=>'pk',1=>array(0=>1,1=>2,),2=>'v',):3:array(0=>'pk',1=>'pk',2=>array(0=>1,1=>2,),)
x1:array(0=>1,1=>'v',):2:array(0=>'x1',1=>1,)
round 2
x2:array(0=>'v',):1:array(0=>'x2',) | x2:array(0=>'l',1=>3,2=>'v',):3:array(0=>'x2',1=>'l',2=>3,) | x2:array(0=>array(0=>1,1=>2,),1=>'x2',2=>NULL,3=>1.5,4=>'v',):5:array(0=>'x2',1=>array(0=>1,1=>2,),2=>'x2',3=>NULL,4=>1.5,)
0 1x2 6x2,b,3,4,5,6
x2 B 0 x2 b 0 x2 b 2
mv3 S 2 2 S only 0 mv3 T 2 2 T only 0
a:array(0=>\D::__set_state(array('n'=>'arg2',)),1=>\D::__set_state(array('n'=>'arg2',)),2=>'v',):3:array(0=>'a',1=>\D::__set_state(array('n'=>'arg2',)),2=>\D::__set_state(array('n'=>'arg2',)),)
destruct arg2
after d
pk:array(0=>'pk',1=>array(0=>1,1=>2,),2=>'v',):3:array(0=>'pk',1=>'pk',2=>array(0=>1,1=>2,),)
x2:array(0=>1,1=>'v',):2:array(0=>'x2',1=>1,)
round 3
x3:array(0=>'v',):1:array(0=>'x3',) | x3:array(0=>'l',1=>3,2=>'v',):3:array(0=>'x3',1=>'l',2=>3,) | x3:array(0=>array(0=>1,1=>2,),1=>'x3',2=>NULL,3=>1.5,4=>'v',):5:array(0=>'x3',1=>array(0=>1,1=>2,),2=>'x3',3=>NULL,4=>1.5,)
0 1x3 6x3,b,3,4,5,6
x3 B 0 x3 b 0 x3 b 2
mv3 S 3 2 S only 0 mv3 T 3 2 T only 0
a:array(0=>\D::__set_state(array('n'=>'arg3',)),1=>\D::__set_state(array('n'=>'arg3',)),2=>'v',):3:array(0=>'a',1=>\D::__set_state(array('n'=>'arg3',)),2=>\D::__set_state(array('n'=>'arg3',)),)
destruct arg3
after d
pk:array(0=>'pk',1=>array(0=>1,1=>2,),2=>'v',):3:array(0=>'pk',1=>'pk',2=>array(0=>1,1=>2,),)
x3:array(0=>1,1=>'v',):2:array(0=>'x3',1=>1,)
"##
    );
}
