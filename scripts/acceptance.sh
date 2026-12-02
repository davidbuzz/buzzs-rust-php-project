#!/bin/bash
# Performance acceptance check: builds the profile-guided release `php`
# (scripts/pgo-build.sh, the project's standard release build), then runs
# perf/bench/acceptance.py, which counts user-space instructions per workload
# (Zend/bench.php tests, Zend/micro_bench.php sections, perf/bench/suite/*.php,
# perf/bench/*.php micro-ops) for our php and compares each count against the
# recorded goal — the instruction counts measured for the C implementation
# (/usr/bin/php8.5) in perf/bench/goal.tsv. Fails when any workload exceeds
# 1.10x its goal.
#
# Usage: scripts/acceptance.sh [acceptance.py options: --record | --filter RX]
# Env:   PHP_BIN=<path>       skip the build and check this binary
#        ACCEPTANCE_BUILD=plain  build with plain `cargo build --release -p php-cli`
#                             instead (minutes instead of ~35; for quick edit-and-measure
#                             loops, not for the numbers a pull request reports)
#        CARGO_TARGET_DIR     build directory (default: the workspace's target/, so the
#                             binary is target/release/php, as `cargo build --release` makes it)
#        ACCEPTANCE_SET       zend,micro,suite,ops (default: all)
#        BACKEND=callgrind    use valgrind instead of `sudo -n perf stat`
# Exit:  0 every workload within goal, 1 over goal / failing workload, 2 build or setup error.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
if [ -z "${PHP_BIN:-}" ]; then
    if [ "${ACCEPTANCE_BUILD:-pgo}" = plain ]; then
        (cd "$root" && cargo build --release -p php-cli) || exit 2
        PHP_BIN=${CARGO_TARGET_DIR:-$root/target}/release/php
    else
        "$root/scripts/pgo-build.sh" || {
            echo "acceptance: the profile-guided build failed (ACCEPTANCE_BUILD=plain builds without it)" >&2
            exit 2
        }
        PHP_BIN=${CARGO_TARGET_DIR:-$root/target}/release/php
    fi
fi
[ -x "$PHP_BIN" ] || { echo "acceptance: $PHP_BIN is not executable" >&2; exit 2; }
python3 -I "$root/perf/bench/acceptance.py" "$PHP_BIN" "$@"
