// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! A function's variables after an included file returns into it: the
//! include works on the function's symbol table (created, changed, unset
//! and referenced variables, a returned value), and the function goes on
//! reading them through its slots, `$$name`, `compact()` and
//! `get_defined_vars()`. Expected output: PHP 8.5 (`php -n`).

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

const MAIN: &str = r#"<?php
$dir = 'DIR';
function run(array $files) {
    $dir = $GLOBALS['dir'];
    $list = [];
    $word = 'w';
    foreach ($files as $i => $f) {
        if (!str_starts_with($f, 'inc/')) { continue; }
        $r = require $dir . '/' . $f;
        echo $i, ":", is_int($r) ? 'int' : $r, " ", $count ?? '-', " ", count($list), " ", isset($fromA) ? 'A' : '-', "\n";
        $word .= 'x';
    }
    $name = 'newOnly';
    echo $$name ?? 'missing', "\n";
    $c = compact('newOnly', 'count', 'word');
    foreach ($c as $k => $v) { echo $k, '=', $v, ' '; }
    echo "\n";
    echo count(get_defined_vars()), "\n";
    foreach ($list as $v) { echo $v, ','; }
    echo " ", IncB::X, "\n";
    $sum = 0;
    for ($k = 0; $k < 5; $k++) { $sum += strlen($word) + $k; }
    echo $sum, "\n";
}
run(['inc/a.php', 'x', 'inc/b.php', 'inc/a.php', 'inc/c.php', 'inc/a.php']);
function g() { $v = 1; require $GLOBALS['dir'] . '/inc/a.php'; $i = 9; require $GLOBALS['dir'] . '/inc/a.php'; var_dump($count, $fromA, $v); }
$i = 0;
g();
"#;
const INC_A: &str = r#"<?php
$count = ($count ?? 0) + 1;
$fromA = "set by a ($i)";
"#;
const INC_B: &str = r#"<?php
$ref = &$list;
$ref[] = "b$i";
$newOnly = "only in b";
class IncB { const X = 1; }
"#;
const INC_C: &str = r"<?php
unset($fromA);
return strtoupper($word ?? 'none');
";

const EXPECTED: &str = "0:int 1 0 A
2:int 1 1 A
3:int 2 1 A
4:WXXX 2 1 -
5:int 3 1 A
only in b
newOnly=only in b count=3 word=wxxxxx 
15
b2, 1
40

Warning: Undefined variable $i in DIR/inc/a.php on line 3
int(2)
string(12) \"set by a (9)\"
int(1)
";

#[test]
fn included_files_share_the_calling_functions_variables() {
    let dir = std::env::temp_dir().join(format!("phprust-incdetach-{}", std::process::id()));
    let inc = dir.join("inc");
    std::fs::create_dir_all(&inc).expect("temp dir");
    for (name, body) in [("a.php", INC_A), ("b.php", INC_B), ("c.php", INC_C)] {
        std::fs::write(inc.join(name), body).expect("include file");
    }
    let d = dir.display().to_string();
    for _ in 0..3 {
        let sink = Sink::default();
        let options = VmOptions {
            ini: vec![("fatal_error_backtraces".to_string(), "0".to_string())],
        };
        let mut vm = Vm::new(&options, Box::new(sink.clone()));
        vm.run_script(MAIN.replace("DIR", &d).as_bytes(), "t.php");
        drop(vm);
        let out = String::from_utf8(sink.0.borrow().clone()).expect("UTF-8 output");
        assert_eq!(out.replace(&d, "DIR"), EXPECTED);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
