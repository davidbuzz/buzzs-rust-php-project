// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! `$obj->name = v` creating a dynamic property through the property cache
//! (`create_dynamic` in `place/propcache.rs`), and the cases it leaves to
//! the generic walk: the deprecation of a class without
//! `#[AllowDynamicProperties]`, `__set`, enums and readonly classes, a
//! parent's private static of the same name, a reference into a property,
//! and the order of properties re-added after `unset`. Each write runs three
//! times so the cache fill and the hits both run. Expected output from
//! `/usr/bin/php8.5 -n`.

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

fn run(source: &str) -> String {
    let sink = Sink::default();
    let mut vm = common::vm_with_stdlib(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(source.as_bytes(), "t.php");
    drop(vm);
    let output = sink.0.borrow().clone();
    String::from_utf8(output).expect("UTF-8 output")
}

#[test]
fn creating_dynamic_properties_matches_php() {
    let out = run(r#"<?php
class P { private static $s = 1; function f($o){ for($i=0;$i<3;$i++){ try { $o->s = $i; } catch (Error $e) { echo $e->getMessage(), "\n"; } } } }
#[AllowDynamicProperties] class C extends P {}
class D {}
class M { function __set($n,$v){ echo "set $n\n"; } }
#[AllowDynamicProperties] class E { public $a = 1; }
enum En { case A; }
readonly class R {}
function mk($o) { for ($i = 0; $i < 3; $i++) { $o->x = $i; $o->{"k$i"} = $i; $o->y = [$i]; } return $o; }
function tryset($o) { for ($i = 0; $i < 3; $i++) { try { $o->x = $i; } catch (Error $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } } }
var_dump(mk(new stdClass), mk(new E), mk(new D));
mk(new M);
tryset(En::A);
tryset(new R);
(new P)->f(new C);
var_dump(new C);
$o = new stdClass; $r = &$o->z; for ($i = 0; $i < 3; $i++) { $o->z = $i; } var_dump($r);
for ($i = 0; $i < 3; $i++) { $q = new stdClass; $q->b = 1; $q->a = 2; unset($q->b); $q->b = 3; foreach ($q as $k => $v) echo "$k=$v "; echo "\n"; }
"#);
    assert_eq!(
        out,
        r#"
Deprecated: Creation of dynamic property D::$x is deprecated in t.php on line 9

Deprecated: Creation of dynamic property D::$k0 is deprecated in t.php on line 9

Deprecated: Creation of dynamic property D::$y is deprecated in t.php on line 9

Deprecated: Creation of dynamic property D::$k1 is deprecated in t.php on line 9

Deprecated: Creation of dynamic property D::$k2 is deprecated in t.php on line 9
object(stdClass)#1 (5) {
  ["x"]=>
  int(2)
  ["k0"]=>
  int(0)
  ["y"]=>
  array(1) {
    [0]=>
    int(2)
  }
  ["k1"]=>
  int(1)
  ["k2"]=>
  int(2)
}
object(E)#2 (6) {
  ["a"]=>
  int(1)
  ["x"]=>
  int(2)
  ["k0"]=>
  int(0)
  ["y"]=>
  array(1) {
    [0]=>
    int(2)
  }
  ["k1"]=>
  int(1)
  ["k2"]=>
  int(2)
}
object(D)#3 (5) {
  ["x"]=>
  int(2)
  ["k0"]=>
  int(0)
  ["y"]=>
  array(1) {
    [0]=>
    int(2)
  }
  ["k1"]=>
  int(1)
  ["k2"]=>
  int(2)
}
set x
set k0
set y
set x
set k1
set y
set x
set k2
set y
Error: Cannot create dynamic property En::$x
Error: Cannot create dynamic property En::$x
Error: Cannot create dynamic property En::$x
Error: Cannot create dynamic property R::$x
Error: Cannot create dynamic property R::$x
Error: Cannot create dynamic property R::$x

Notice: Accessing static property C::$s as non static in t.php on line 2

Notice: Accessing static property C::$s as non static in t.php on line 2

Notice: Accessing static property C::$s as non static in t.php on line 2
object(C)#1 (0) {
}
int(2)
a=2 b=3 
a=2 b=3 
a=2 b=3 
"#
    );
}
