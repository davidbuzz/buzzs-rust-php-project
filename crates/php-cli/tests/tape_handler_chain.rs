// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! The tape's handler chain (`php_vm::exec::tape::chain`, `BUZZS_CHAIN=1`):
//! calls of leaf functions made and returned from as handlers. The script
//! takes every way through the call and the return: scalar arguments from
//! variables, temporaries and literals (made in the handler), a string
//! argument (the general light call), an overflow and a `null + 1` in the
//! callee (the handler declines: the light frame becomes a real one), an
//! unused result, a loop in the leaf, a thrown `TypeError`. The output
//! must be the one without the chain, with the JIT off and compiling at
//! once. Expected output from `/usr/bin/php8.5 -n`.

use std::path::PathBuf;
use std::process::Command;

fn run(path: &PathBuf, env: &[(&str, &str)]) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_php"));
    cmd.arg("-n")
        .arg(path)
        .env_remove("BUZZS_CHAIN")
        .env_remove("BUZZS_JIT");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("spawn php");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn leaf_calls_run_the_same_on_the_handler_chain() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tape_handler_chain.php");
    std::fs::write(&path, SCRIPT).expect("write script");
    let off = run(&path, &[("BUZZS_JIT", "0")]);
    let on = run(&path, &[("BUZZS_JIT", "0"), ("BUZZS_CHAIN", "1")]);
    let on_jit = run(&path, &[("BUZZS_JIT_HOT", "1"), ("BUZZS_CHAIN", "1")]);
    let _ = std::fs::remove_file(&path);
    assert_eq!(off, EXPECTED);
    assert_eq!(on, EXPECTED);
    assert_eq!(on_jit, EXPECTED);
}

const SCRIPT: &str = r###"<?php
function inc($a) { return $a + 1; }
function two($a, $b) { $t = $a + 3; return $t + 1; }
function nores($a) { return $a + 1; }
function cnt($n) { $s = 0; for ($i = 0; $i < $n; $i++) { $s = $s + 2; } return $s + 0; }
function run() {
    $x = 5; $f = 1.5; $r = null; $big = PHP_INT_MAX; $s = "7"; $n = null; $b = true;
    for ($i = 0; $i < 50; $i++) {
        $r = inc($x);                 // int
        $q = inc($f);                 // float
        $o = inc($big);               // overflow: the handler declines
        $t = inc($s);                 // a string argument: the general call
        $u = inc($i + 1);             // a temporary argument
        $v = inc(41);                 // a literal argument
        $w = two($i, $x);             // two arguments, a variable in the callee
        nores($i);                    // result unused
        $c = cnt(4);                  // a loop in the leaf
        $z = inc($n);                 // null + 1: the callee's add declines
        $y = inc($b);                 // true + 1
    }
    var_dump($r, $q, $o, $t, $u, $v, $w, $c, $z, $y, $i);
    try { inc([]); } catch (TypeError $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
    $k = 0;
    for ($i = 0; $i < 30; $i++) { $k = inc($k); $k = inc($k); }
    echo $k, "\n";
}
run();
"###;

const EXPECTED: &str = r###"int(6)
float(2.5)
float(9.223372036854776E+18)
int(8)
int(51)
int(42)
int(53)
int(8)
int(1)
int(2)
int(50)
TypeError: Unsupported operand types: array + int
60
"###;
