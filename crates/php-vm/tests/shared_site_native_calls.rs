// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! A planned call site in code several classes share (an inherited or a
//! trait method's `static::name()` / `self::name()`, a method call on
//! receivers of several classes) whose callee is compiled whole to
//! machine code after a hot loop: the call keeps going to the function
//! the site resolves to for each class, not to the one it was planned
//! for (Carbon's `isImmutable()`, `return !static::isMutable();`, answered
//! `CarbonImmutable` with `Carbon::isMutable()`). Expected output: PHP 8.5.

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

fn run(source: &str) -> String {
    let sink = Sink::default();
    let mut vm = Vm::new(&VmOptions::default(), Box::new(sink.clone()));
    vm.run_script(source.as_bytes(), "t.php");
    drop(vm);
    let output = sink.0.borrow().clone();
    String::from_utf8(output).expect("UTF-8 output")
}

#[test]
fn shared_call_sites_keep_their_class_after_a_hot_loop() {
    let out = run(r##"<?php
trait Mut {
    public static function isMutable(): bool { return false; }
    public static function isImmutable(): bool { return !static::isMutable(); }
    public function __set($n, $v) { if ($this->isImmutable()) { throw new Exception(static::class . " is immutable"); } }
}
class TM { use Mut; public static function isMutable(): bool { return true; } }
class TI { use Mut; }
class P {
    public static function isMutable(): bool { return false; }
    public static function isImmutable(): bool { return !static::isMutable(); }
    public static function viaSelf(): bool { return self::isMutable(); }
}
class M extends P { public static function isMutable(): bool { return true; } }
class I extends P {}
class A { public function k(): int { return 1; } }
class B extends A { public function k(): int { return 2; } }
function f(A $o): int { return $o->k(); }
$s = 0;
for ($i = 0; $i < 3000; $i++) {
    $s += TM::isImmutable() ? 1 : 2;
    $s += M::isImmutable() ? 1 : 2;
    $s += M::viaSelf() ? 1 : 2;
    $s += f(new A);
}
echo $s, "\n";
var_dump(TI::isImmutable(), TM::isImmutable(), I::isImmutable(), P::isImmutable(), M::isImmutable(), I::viaSelf());
echo f(new B), f(new A), "\n";
try { $ti = new TI; $ti->year = 1; echo "no throw\n"; } catch (Exception $e) { echo $e->getMessage(), "\n"; }
try { $tm = new TM; $tm->year = 1; echo "no throw\n"; } catch (Exception $e) { echo $e->getMessage(), "\n"; }
"##);
    assert_eq!(out, "21000\nbool(true)\nbool(false)\nbool(true)\nbool(true)\nbool(false)\nbool(false)\n21\nTI is immutable\nno throw\n");
}
