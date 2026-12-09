// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Builtins with a direct function and their arguments at hand, called
//! inside the tape's core (`direct_now_in_core`): warm sites over many
//! iterations, and the shapes the direct call declines and the framed
//! call handles (an argument object's `__toString` and destructor, an
//! autoloader, warnings through the error handler, errors thrown, an
//! error-suppressed call). With the trace JIT on and off.

use std::io::Write;
use std::process::{Command, Stdio};

/// Runs `source` (from standard input) with no php.ini and `BUZZS_JIT`.
fn run(source: &str, jit: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_php"))
        .args(["-n", "-d", "memory_limit=1G", "-d", "display_errors=1"])
        .env("BUZZS_JIT", jit)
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
fn direct_calls_in_the_core_match_php() {
    for jit in ["1", "0"] {
        assert_eq!(run(SOURCE, jit), EXPECTED, "BUZZS_JIT={jit}");
    }
}

const SOURCE: &str = r#"<?php
class D { public $n; function __construct($n) { $this->n = $n; } function __destruct() { echo "d{$this->n} "; } function __toString(): string { return "D{$this->n}"; } }
spl_autoload_register(function ($c) { echo "load $c "; });
set_error_handler(function ($no, $msg) { echo "E($msg) "; return true; });
function k($x) { return $x; }
$out = [];
for ($i = 0; $i < 1500; $i++) {
    $s = "a,b,$i";
    $out[] = implode('-', explode(',', $s));
    $out[] = str_pad($s, 10, '*', STR_PAD_LEFT) . str_repeat('x', $i % 3);
    $out[] = str_replace('a', 'z', $s) . substr_count($s, ',');
    $out[] = intdiv($i, 7) . ':' . fmod($i, 2.5) . ':' . max($i, 3);
    $out[] = array_sum(array_slice([1, 2, 3, $i], 1, 2));
    $out[] = in_array($i, [1, 2, 3]) ? 'y' : 'n';
    if ($i % 500 == 0) {
        $out[] = is_a(new D($i), 'D') ? 'isa' : 'not';
        $out[] = is_a(new D($i + 1), 'Missing', true) ? 'isa' : 'not';
        $out[] = str_repeat(new D($i + 2), 2);
        try { $out[] = str_pad('x', 3, 'ab', 7); } catch (ValueError $e) { $out[] = $e->getMessage(); }
        $out[] = is_a('Gone' . $i, 'D', true) ? 'isa' : 'not';
        $out[] = array_sum([1, [], 2]);
        $out[] = intdiv(1, 1) . @str_repeat('y', 2);
        try { $out[] = intdiv($i, 0); } catch (DivisionByZeroError $e) { $out[] = $e->getMessage(); }
        try { $out[] = str_repeat('x', -1); } catch (ValueError $e) { $out[] = $e->getMessage(); }
        $out[] = explode(',', k(null) ?? '') === [''] ? 'e' : 'f';
        $out[] = array_sum([1, 'x', 2]);
        echo "\n";
    }
}
echo count($out), " ", md5(implode("|", $out)), "\n";
echo implode("|", array_slice($out, -18)), "\n";
"#;

const EXPECTED: &str = r#"d0 d1 d2 load Gone0 E(array_sum(): Addition is not supported on type array) E(array_sum(): Addition is not supported on type string) 
d500 d501 d502 load Gone500 E(array_sum(): Addition is not supported on type array) E(array_sum(): Addition is not supported on type string) 
d1000 d1001 d1002 load Gone1000 E(array_sum(): Addition is not supported on type array) E(array_sum(): Addition is not supported on type string) 
9033 1f2fabefd62cec650ff3bea1ded91efc
a-b-1497|**a,b,1497|z,b,14972|213:2:1497|5|n|a-b-1498|**a,b,1498x|z,b,14982|214:0.5:1498|5|n|a-b-1499|**a,b,1499xx|z,b,14992|214:1.5:1499|5|n
"#;
