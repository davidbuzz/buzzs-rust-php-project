// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! `ReflectionParameter::__toString()` of default values that are
//! constant expressions: the parts `zend_eval_const_expr` folds (operations
//! on literals, casts, comparisons, `??`/`?:`/ternaries and `&&`/`||`
//! decided by a literal, array elements, spread literal arrays, array
//! union) shown as values in `zend_ast_export_zval`'s form, the rest
//! (constants, operations that would warn or throw, a float's string cast)
//! as written.

use std::io::Write;
use std::process::{Command, Stdio};

/// Runs `source` (from standard input) with no php.ini.
fn run(source: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_php"))
        .args(["-n", "-d", "memory_limit=1G", "-d", "display_errors=1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the CLI");
    child
        .stdin
        .take()
        .expect("CLI stdin")
        .write_all(source.as_bytes())
        .expect("write the script");
    let out = child.wait_with_output().expect("run the script");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Expected output: PHP 8.5.
#[test]
fn folded_defaults_in_a_namespace() {
    assert_eq!(run(NAMESPACED), NAMESPACED_EXPECTED);
}

/// Expected output: PHP 8.5 (`~'a'` is the byte 0x9E, read lossily).
#[test]
fn defaults_c_does_not_fold_and_value_forms() {
    assert_eq!(run(EDGES), EDGES_EXPECTED);
}

const NAMESPACED: &str = r#"<?php
namespace N;
const K = 3;
class C { const X = 2; }
function f($a = [PHP_EOL, -PHP_INT_MAX, PHP_INT_MAX, !true, K], $b = [1 + 2, C::X, 'a' . 'b', 1.5 * 2, -0.0], $c = null ?? K, $d = K ?? 1, $e = 0 ?: 7, $f = K ? 1 : 2, $g = true ? K : 2, $h = [...[1, 2], ...['a' => K]], $i = [1, 2][1], $j = 1 && 0, $k = 1 or K, $l = 1 xor 1, $m = [1 <=> 2, 'b' <=> 'a', 2 > 1, 1 >= 2], $n = "x\ty'z", $o = 1e100, $p = 0.1 + 0.2, $q = [true, null, false], $r = !K, $s = -K, $t = (int) '5', $u = C::X ?? 1, $v = 7 <=> K, $w = 1 / 3) {}
foreach ((new \ReflectionFunction('N\f'))->getParameters() as $p) echo $p, "\n";
"#;

const NAMESPACED_EXPECTED: &str = r#"Parameter #0 [ <optional> $a = [N\PHP_EOL, -N\PHP_INT_MAX, N\PHP_INT_MAX, false, N\K] ]
Parameter #1 [ <optional> $b = [3, \N\C::X, 'ab', 3.0, -0.0] ]
Parameter #2 [ <optional> $c = N\K ]
Parameter #3 [ <optional> $d = N\K ?? 1 ]
Parameter #4 [ <optional> $e = 7 ]
Parameter #5 [ <optional> $f = N\K ? 1 : 2 ]
Parameter #6 [ <optional> $g = N\K ]
Parameter #7 [ <optional> $h = [...[0 => 1, 1 => 2], ...['a' => N\K]] ]
Parameter #8 [ <optional> $i = 2 ]
Parameter #9 [ <optional> $j = false ]
Parameter #10 [ <optional> $k = true ]
Parameter #11 [ <optional> $l = false ]
Parameter #12 [ <optional> $m = [-1, 1, true, false] ]
Parameter #13 [ <optional> $n = 'x\ty'z' ]
Parameter #14 [ <optional> $o = 1.0E+100 ]
Parameter #15 [ <optional> $p = 0.3 ]
Parameter #16 [ <optional> $q = [true, NULL, false] ]
Parameter #17 [ <optional> $r = !N\K ]
Parameter #18 [ <optional> $s = -N\K ]
Parameter #19 [ <optional> $t = 5 ]
Parameter #20 [ <optional> $u = \N\C::X ?? 1 ]
Parameter #21 [ <optional> $v = 7 <=> N\K ]
Parameter #22 [ <optional> $w = 0.33333333333333 ]
"#;

const EDGES: &str = r#"<?php
const K = 1;
function f($a = [1 / 0, K], $b = ['a' + 1, K], $c = [[1] + [2], K], $d = ['1' => 2, '01' => 3, K], $e = [[1, 2][5] ?? 9, K], $f = [(string) 1.5, (array) 1, (bool) '0', K], $g = [false && K, K && false, true || K, K || true], $h = ["5" + 1, 1 + 1.5, 2 ** -1, 7 % 3, K], $i = [null, [null, 'x' => [true]], K], $j = [-PHP_INT_MAX - 1, PHP_INT_MAX + 1, K], $k = [1 <=> [], 'abc' == 0, '1e3' == '1000', K], $l = [K ? 1 + 1 : 2 * 2, K ?: 3 - 1], $m = [...[1, 'k' => 2], ...[3], K], $n = [10 / 4, 0.1 + 0.7, 1e15 * 10, -0.0 * 1, K], $o = ['a' . 1.0, 'b' . true . null, K], $p = [1 => 'x', 0 => 'y', K], $q = ['\\' . "'", K], $r = [~'a', -'1', +'x', K]) {}
foreach ((new ReflectionFunction('f'))->getParameters() as $p) echo $p, "\n";
"#;

const EDGES_EXPECTED: &str = r#"Parameter #0 [ <optional> $a = [1 / 0, K] ]
Parameter #1 [ <optional> $b = ['a' + 1, K] ]
Parameter #2 [ <optional> $c = [[0 => 1], K] ]
Parameter #3 [ <optional> $d = ['1' => 2, '01' => 3, K] ]
Parameter #4 [ <optional> $e = [[0 => 1, 1 => 2][5] ?? 9, K] ]
Parameter #5 [ <optional> $f = [(string)1.5, [0 => 1], false, K] ]
Parameter #6 [ <optional> $g = [false, K && false, true, K || true] ]
Parameter #7 [ <optional> $h = [6, 2.5, 0.5, 1, K] ]
Parameter #8 [ <optional> $i = [null, [0 => null, 'x' => [0 => true]], K] ]
Parameter #9 [ <optional> $j = [-PHP_INT_MAX - 1, PHP_INT_MAX + 1, K] ]
Parameter #10 [ <optional> $k = [-1, false, true, K] ]
Parameter #11 [ <optional> $l = [K ? 2 : 4, K ?: 2] ]
Parameter #12 [ <optional> $m = [...[0 => 1, 'k' => 2], ...[0 => 3], K] ]
Parameter #13 [ <optional> $n = [2.5, 0.8, 1.0E+16, -0.0, K] ]
Parameter #14 [ <optional> $o = ['a1', 'b1', K] ]
Parameter #15 [ <optional> $p = [1 => 'x', 0 => 'y', K] ]
Parameter #16 [ <optional> $q = ['\\\'', K] ]
Parameter #17 [ <optional> $r = ['�', -1, +'x', K] ]
"#;
