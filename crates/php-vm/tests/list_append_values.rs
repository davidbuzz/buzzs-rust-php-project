// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Element writes of a list variable whose value is an array or an object
//! (`dims::assign_packed` takes them, and the trace JIT's `AssignDimIC`
//! helper reaches it): an array appended to itself, a temporary array, an
//! object from a variable and a temporary one, a plain element written
//! over with an array, appends after a negative key and after an unset
//! element, copy-on-write of an appended copy, an array behind a
//! reference, and array literals appended in a loop long enough for the
//! JIT. Expected output: PHP 8.5.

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
    let options = VmOptions::default();
    let mut vm = Vm::new(&options, Box::new(sink.clone()));
    vm.run_script(source.as_bytes(), "t.php");
    drop(vm);
    let output = sink.0.borrow().clone();
    String::from_utf8(output).expect("UTF-8 output")
}

#[test]
fn list_writes_of_arrays_and_objects() {
    let out = run(r##"<?php
class O { public $v; function __construct($v) { $this->v = $v; } }
function d($v) {
    if (is_array($v)) { $s = '['; foreach ($v as $k => $e) { $s .= $k . '=>' . d($e) . ','; } return $s . ']'; }
    if (is_object($v)) { return 'O(' . $v->v . ')'; }
    return (string) $v;
}
function run($round) {
    $a = [1, 2];
    $a[] = $a;
    $a[] = [3, 4];
    $o = new O(5);
    $a[] = $o;
    $a[] = new O(6);
    $a[0] = [7];
    $o->v = 50;
    echo d($a), "\n";
    $b = [];
    for ($i = 0; $i < 3; $i++) { $b[] = ['i' => $i, 'l' => "x$i", 'c' => [$i, $i + 1]]; }
    echo d($b), "\n";
    $c = [-5 => 1];
    $c[] = 2;
    $d = [1 => 'a'];
    unset($d[1]);
    $d[] = 'b';
    echo d($c), ' ', d($d), "\n";
    $e = [3, 4];
    $f = $e;
    $e[] = $f;
    $f[] = 9;
    echo d($e), ' ', d($f), "\n";
    $h = [1];
    $r = &$h;
    $h[] = [2];
    echo d($r), "\n";
}
for ($round = 0; $round < 2; $round++) { run($round); }
$x = [];
for ($i = 0; $i < 3000; $i++) {
    $x[] = ['k' => $i, 'o' => new O($i)];
    if ($i % 1000 == 0) { $x[] = $x[0]; $x[] = $x; }
}
echo count($x), ' ', $x[3005]['o']->v, ' ', $x[1]['k'], ' ', count($x[2]), ' ', d($x[2][0]), "\n";
"##);
    assert_eq!(
        out,
        r##"[0=>[0=>7,],1=>2,2=>[0=>1,1=>2,],3=>[0=>3,1=>4,],4=>O(50),5=>O(6),]
[0=>[i=>0,l=>x0,c=>[0=>0,1=>1,],],1=>[i=>1,l=>x1,c=>[0=>1,1=>2,],],2=>[i=>2,l=>x2,c=>[0=>2,1=>3,],],]
[-5=>1,-4=>2,] [2=>b,]
[0=>3,1=>4,2=>[0=>3,1=>4,],] [0=>3,1=>4,2=>9,]
[0=>1,1=>[0=>2,],]
[0=>[0=>7,],1=>2,2=>[0=>1,1=>2,],3=>[0=>3,1=>4,],4=>O(50),5=>O(6),]
[0=>[i=>0,l=>x0,c=>[0=>0,1=>1,],],1=>[i=>1,l=>x1,c=>[0=>1,1=>2,],],2=>[i=>2,l=>x2,c=>[0=>2,1=>3,],],]
[-5=>1,-4=>2,] [2=>b,]
[0=>3,1=>4,2=>[0=>3,1=>4,],] [0=>3,1=>4,2=>9,]
[0=>1,1=>[0=>2,],]
3006 2999 0 2 [k=>0,o=>O(0),]
"##
    );
}
