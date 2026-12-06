// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! A builtin a JIT trace calls without a frame of its own still names
//! itself in its diagnostics (`strtok(): ...`, `Vm::frameless_builtin`).
//! The trace is compiled after two back edges (`BUZZS_JIT_HOT=2`), so
//! every warning after the first loop iterations comes from it. Expected
//! output: PHP 8.5.

use std::io::Write;
use std::process::{Command, Stdio};

fn run_jit(source: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_php"))
        .args([
            "-n",
            "-d",
            "memory_limit=1G",
            "-d",
            "display_errors=1",
            "-d",
            "error_reporting=-1",
        ])
        .env("BUZZS_JIT_HOT", "2")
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

#[test]
fn a_traced_builtin_call_names_itself_in_warnings() {
    let out = run_jit(
        r#"<?php
foreach (["\0", "\0", "\0"] as $s) {
    strtok($s, "\0");
    for ($c = 1; $c <= 5; $c++) { $r = strtok("\0"); var_dump(strtok("\0")); }
}
"#,
    );
    let warnings: Vec<&str> = out.lines().filter(|l| l.starts_with("Warning")).collect();
    assert_eq!(warnings.len(), 30, "{out}");
    for w in warnings {
        assert!(
            w.starts_with(
                "Warning: strtok(): Both arguments must be provided when starting tokenization in"
            ),
            "{w}"
        );
    }
}
