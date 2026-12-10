// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Frameless builtin calls (`strlen($s)`, `in_array('y', $a)`) in frames
//! with a symbol table attached (file-level code, `extract()`, `$$name`,
//! `compact()`, `global`, `$GLOBALS` writes, references): run in place
//! when every variable argument is defined in its slot, generically
//! otherwise (an undefined variable's warning and deprecation). Expected
//! output: PHP 8.5 (`php -n`).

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
fn frameless_calls_in_symbol_table_frames_read_current_values() {
    let src = r#"<?php
$s = "hello";
$a = ['x', 'y'];
echo strlen($s), " ", in_array('y', $a) ? 'T' : 'F', "\n";
$GLOBALS['s'] = "changed!";
echo strlen($s), " ", str_contains($s, 'ang') ? 'T' : 'F', "\n";
$n = 's';
$$n = "via varvar";
echo strlen($s), " ", strtoupper($s), "\n";
extract(['s' => 'extracted value', 'k' => 'new']);
echo strlen($s), " ", strlen($k), "\n";
$r = &$s;
$r = "by ref";
echo strlen($s), " ", str_starts_with($s, 'by') ? 'T' : 'F', "\n";
function f() {
    global $s;
    $s = "set in f";
    $loc = 'abc';
    $v = compact('loc');
    echo strlen($loc), " ", count($v), "\n";
    $name = 'loc';
    $$name = 'abcdef';
    echo strlen($loc), " ", in_array('abcdef', [$loc]) ? 'T' : 'F', "\n";
    extract(['loc' => 'xy']);
    echo strlen($loc), "\n";
}
f();
echo strlen($s), "\n";
echo @strlen($undef ?? ''), " ", str_repeat($s, 2), "\n";
unset($s);
echo @strlen((string) @$s), "\n";
$arr = [3, 1, 2];
echo implode(',', $arr), " ", max(1, 2), " ", min($arr), "\n";
foreach (['a', 'bb'] as $w) { echo strlen($w), ":", str_pad($w, 3, '-'), " "; }
echo "\n";
echo strlen($nope), "\n";
"#;
    let expected = r#"5 T
8 T
10 VIA VARVAR
15 3
6 T
3 1
6 T
2
8
0 set in fset in f
0
3,1,2 2 1
1:a-- 2:bb- 

Warning: Undefined variable $nope in t.php on line 36

Deprecated: strlen(): Passing null to parameter #1 ($string) of type string is deprecated in t.php on line 36
0
"#;
    for _ in 0..3 {
        assert_eq!(run(src), expected);
    }
}
