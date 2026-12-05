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

/// Writes `files` (relative names) into a fresh directory, runs `main` as
/// `t.php` three times with `DIR` standing for that directory, and returns
/// the output with the directory written as `DIR` again.
fn run_with(tag: &str, files: &[(&str, &str)], main: &str) -> String {
    let dir = std::env::temp_dir().join(format!("phprust-{tag}-{}", std::process::id()));
    let d = dir.display().to_string();
    for (name, body) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("temp dir");
        }
        std::fs::write(path, body.replace("DIR", &d)).expect("include file");
    }
    let mut first: Option<String> = None;
    for _ in 0..3 {
        let sink = Sink::default();
        let options = VmOptions {
            ini: vec![("fatal_error_backtraces".to_string(), "0".to_string())],
        };
        let mut vm = Vm::new(&options, Box::new(sink.clone()));
        vm.run_script(main.replace("DIR", &d).as_bytes(), "t.php");
        drop(vm);
        let out = String::from_utf8(sink.0.borrow().clone()).expect("UTF-8 output");
        let out = out.replace(&d, "DIR");
        if let Some(f) = &first {
            assert_eq!(&out, f, "a later run differs");
        }
        first = Some(out);
    }
    let _ = std::fs::remove_dir_all(&dir);
    first.unwrap_or_default()
}

#[test]
fn included_files_share_the_calling_functions_variables() {
    let files = [
        ("inc/a.php", INC_A),
        ("inc/b.php", INC_B),
        ("inc/c.php", INC_C),
    ];
    assert_eq!(run_with("incdetach", &files, MAIN), EXPECTED);
}

/// An include made where a released frame of a function call waits in
/// the pool (`FrameStack::push_with_vars` readies it): the included
/// code still shares the caller's variables, `$this` and scopes, at
/// every depth and over repeated runs. Expected output from php8.5.
#[test]
fn includes_in_pooled_frames_share_the_callers_state() {
    let files = [
        (
            "f.php",
            r#"<?php $seen = isset($v) ? $v : "none"; $v = ($v ?? 0) + 1; return $seen;"#,
        ),
        (
            "g.php",
            r#"<?php return isset($this) ? "this" : "nothis" . $q;"#,
        ),
        (
            "m.php",
            "<?php return $this->p . self::class . static::class;",
        ),
    ];
    let main = r#"<?php
function g($x) { $y = $x * 2; return $y; }
function h() {
    $v = 10;
    for ($i = 0; $i < 3; $i++) { echo g($i), ':', (include 'DIR/f.php'), ':', $v, "\n"; }
    echo (function () { $q = 1; return include 'DIR/g.php'; })(), "\n";
}
class C { public $p = 5; function m() { g(1); return include 'DIR/m.php'; } }
class D extends C {}
h();
echo (new D)->m(), "\n";
$v = 7; echo (include 'DIR/f.php'), ' ', $v, "\n";
h();
"#;
    assert_eq!(
        run_with("incpool", &files, main),
        "0:10:11\n2:11:12\n4:12:13\nnothis1\n5CD\n7 8\n0:10:11\n2:11:12\n4:12:13\nnothis1\n"
    );
}

/// `zend_detach_symbol_table` deletes what an included file leaves
/// undefined; the caller adds its own variables back at the end.
#[test]
fn variables_an_include_leaves_undefined_move_to_the_end() {
    let files = [(
        "f.php",
        r#"<?php $n = 1; echo $later ?? "-", "\n";
"#,
    )];
    let main = r#"<?php
$a = 1; include 'DIR/f.php'; $later = 2;
foreach (get_defined_vars() as $k => $v) if ($k[0] != '_' && $k[0] != 'a' || $k == 'a') echo $k, ','; echo "\n";
function q() { $a = 1; eval('$e = 1; unset($a); echo $z ?? "";'); $a = 3; $z = 4; foreach (get_defined_vars() as $k => $v) echo $k, ','; echo "\n"; }
q();
"#;
    assert_eq!(
        run_with("variables_an_include", &files, main),
        r"-
a,n,later,
e,a,z,
"
    );
}

/// The same for `eval()`d code and `unset()` in included files (PHP's
/// CLI lists `argv`, `argc` and the superglobals first at global scope;
/// this VM has none).
#[test]
fn variables_eval_leaves_undefined_move_to_the_end() {
    let files = [(
        "u.php",
        r"<?php unset($x);
",
    )];
    let main = r#"<?php
function h() { $a = 1; $x = 2; $b = 3; require 'DIR/u.php'; foreach (get_defined_vars() as $k => $v) echo $k, ','; echo "\n"; $x = 5; foreach (get_defined_vars() as $k => $v) echo $k, ','; echo "\n"; }
h();
$a = 1; $x = 2; $b = 3; require 'DIR/u.php'; foreach (get_defined_vars() as $k => $v) echo $k, ','; echo "\n"; $x = 5; foreach (get_defined_vars() as $k => $v) echo $k, ','; echo "\n";
"#;
    assert_eq!(
        run_with("variables_eval_leave", &files, main),
        r"a,b,
a,b,v,k,x,
a,b,
a,b,v,k,x,
"
    );
}

/// `$GLOBALS`, nested includes, an include that throws, loops.
#[test]
fn listing_order_after_includes_evals_and_throws() {
    let files = [
        (
            "g.php",
            r#"<?php $n2 = 1; unset($g1); if (0) { $never = 1; } include "DIR/h.php";
"#,
        ),
        (
            "h.php",
            r"<?php unset($w); $deep = 1;
",
        ),
        (
            "t.php",
            r#"<?php unset($t1); $t3 = "in"; $t2 .= "+"; throw new Exception("x");
"#,
        ),
    ];
    let main = r#"<?php
function keys($a) { $o = ''; foreach ($a as $k => $v) if ($k[0] != '_' && $k != 'argv' && $k != 'argc') $o .= "$k,"; return $o; }
$g1 = 1; $w = 2; $x = 3;
include 'DIR/g.php';
$g1 = 4; $w = 5;
echo keys($GLOBALS), "\n", keys(get_defined_vars()), "\n";
function f() { $t1 = 1; $t2 = 2; try { include 'DIR/t.php'; } catch (Exception $e) {} $t1 = 3; echo keys(get_defined_vars()), "\n";
  for ($i = 0; $i < 3; $i++) { include 'DIR/g.php'; $g1 = $i; } echo keys(get_defined_vars()), "\n"; }
f();
eval('unset($x); $ev = 1;'); $x = 9; echo keys(get_defined_vars()), "\n";
function e2() { $p = 1; $q = 2; eval('unset($p);'); $p = 3; echo keys(compact('p', 'q')), keys(get_defined_vars()), "\n"; }
e2(); e2();
"#;
    assert_eq!(
        run_with("listing_order_after_", &files, main),
        r"x,n2,deep,g1,w,
x,n2,deep,g1,w,
t2,e,t3,t1,
t2,e,i,t3,t1,n2,deep,g1,
n2,deep,g1,w,ev,x,
p,q,q,p,
p,q,q,p,
"
    );
}

/// Variables written by an include or `eval()` that throws are the
/// caller's afterwards.
#[test]
fn an_include_that_throws_leaves_its_writes() {
    let files = [(
        "t.php",
        r#"<?php unset($t1); $t3 = "in"; $t2 .= "+"; throw new Exception("x");
"#,
    )];
    let main = r"<?php
function f() { $t1 = 1; $t2 = 'a'; try { include 'DIR/t.php'; } catch (Exception $e) {} var_dump($t2, $t3 ?? null, isset($t1)); }
f();
$t1 = 1; $t2 = 'g'; try { include 'DIR/t.php'; } catch (Exception $e) {} var_dump($t2, $t3, isset($t1));
function h() { $a = 1; try { eval('$a = 2; $b = 3; throw new Exception;'); } catch (Exception $e) {} var_dump($a, $b); }
h();
";
    assert_eq!(
        run_with("an_include_that_thro", &files, main),
        r#"string(2) "a+"
string(2) "in"
bool(false)
string(2) "g+"
string(2) "in"
bool(false)
int(2)
int(3)
"#
    );
}

/// `global $v` from functions called at changing depths of top-level
/// includes, and from an include inside a function (whose frame is not
/// the global scope's): each binds the one global, whichever include
/// frame is the newest of the global scope (`Vm::scope_top_in` tries the
/// index it found last first). Expected output from PHP 8.5.
#[test]
fn global_statements_bind_across_include_depths() {
    let out = run_with(
        "globaldepth",
        &[
            (
                "a.php",
                "<?php\ng('a'); $v .= '+a'; g('a');\ninclude 'DIR/b.php';\ng('a2');\n",
            ),
            ("b.php", "<?php\n$v .= '+b'; g('b');\n"),
            (
                "c.php",
                "<?php\n$v = 'local'; g('c'); echo \"c sees $v\\n\";\n",
            ),
        ],
        r#"<?php
function g($w) { global $v; $v .= ".$w"; echo "$w: $v\n"; }
function h() { include 'DIR/c.php'; }
$v = 'm'; g('m');
include 'DIR/a.php';
g('m2'); h(); g('m3');
include 'DIR/b.php';
$f = function () { g('cl'); include 'DIR/b.php'; };
$f();
echo "end $v\n";
"#,
    );
    assert_eq!(
        out,
        "m: m.m\na: m.m.a\na: m.m.a+a.a\nb: m.m.a+a.a+b.b\na2: m.m.a+a.a+b.b.a2\n\
         m2: m.m.a+a.a+b.b.a2.m2\nc: m.m.a+a.a+b.b.a2.m2.c\nc sees local\n\
         m3: m.m.a+a.a+b.b.a2.m2.c.m3\nb: m.m.a+a.a+b.b.a2.m2.c.m3+b.b\n\
         cl: m.m.a+a.a+b.b.a2.m2.c.m3+b.b.cl\n\
         \nWarning: Undefined variable $v in DIR/b.php on line 2\n\
         b: m.m.a+a.a+b.b.a2.m2.c.m3+b.b.cl.b\nend m.m.a+a.a+b.b.a2.m2.c.m3+b.b.cl.b\n"
    );
}
