// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! `memory_get_usage()` after an include whose code is released when it has
//! run (a file that declares nothing). The run-time caches of an op array
//! are outside the counted heap, as php-src's `run_time_cache` is; released
//! as counted memory they took the usage down by a cache per included file:
//! to 0 after Zend/tests/runtime_compile_time_binary_operands.phpt's
//! include, where `/usr/bin/php8.5` reports what the script holds. Usage
//! here must not fall below what it was before the include (php-src: it
//! rises by a few hundred bytes).

use std::path::PathBuf;
use std::process::Command;

#[test]
fn an_included_files_caches_do_not_lower_the_usage() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("include_cache_memory");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create dir");
    // A method call, a function call, a constant, a class and a property
    // on every line: a slot in each cache.
    let mut inc = String::from("<?php\n");
    for i in 0..1000 {
        inc.push_str(&format!(
            "$e = new Error('x{i}'); $n += $e->getCode() + strlen(PHP_EOL) + $o->p; unset($e);\n"
        ));
    }
    std::fs::write(dir.join("inc.php"), inc).expect("write include");
    let main = dir.join("main.php");
    std::fs::write(&main, SCRIPT).expect("write script");
    let out = Command::new(env!("CARGO_BIN_EXE_php"))
        .arg("-n")
        .arg(&main)
        .output()
        .expect("spawn php");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "n=2000 kept\nn=4000 kept\n"
    );
}

const SCRIPT: &str = r#"<?php
$o = new stdClass; $o->p = 1; $n = 0;
for ($i = 0; $i < 2; $i++) {
    $before = memory_get_usage();
    include __DIR__ . '/inc.php';
    $after = memory_get_usage();
    echo "n=$n ", $after >= $before ? "kept" : "fell by " . ($before - $after), "\n";
}
"#;
