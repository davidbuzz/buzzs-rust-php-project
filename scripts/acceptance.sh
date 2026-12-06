#!/bin/bash
# Performance acceptance check: builds the release `php`, then runs
# perf/bench/acceptance.py, which counts user-space instructions per workload
# (Zend/bench.php tests, Zend/micro_bench.php sections, perf/bench/suite/*.php,
# perf/bench/*.php micro-ops) for our php and compares each count against the
# recorded goal — the instruction counts measured for the C implementation
# (/usr/bin/php8.5) in perf/bench/goal.tsv. Fails when any workload exceeds
# 1.10x its goal.
#
# Usage: scripts/acceptance.sh [acceptance.py options: --record | --filter RX]
# Env:   PHP_BIN=<path>       skip the build and check this binary
#        ACCEPTANCE_BUILD=pgo build the profile-guided release (scripts/pgo-build.sh,
#                             about 35 minutes) instead of `cargo build --release -p php-cli`
#        ACCEPTANCE_BUILD=nopie build a non-PIE release (scripts/nopie-build.sh)
#        CARGO_TARGET_DIR     build directory (default: the workspace's target/, so the
#                             binary is target/release/php, as `cargo build --release` makes it)
#        ACCEPTANCE_SET       zend,micro,suite,ops (default: all)
#        BACKEND=callgrind    use valgrind instead of `sudo -n perf stat`
# Exit:  0 every workload within goal, 1 over goal / failing workload, 2 build or setup error.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
if [ -z "${PHP_BIN:-}" ]; then
    if [ "${ACCEPTANCE_BUILD:-plain}" = pgo ]; then
        "$root/scripts/pgo-build.sh" || {
            echo "acceptance: the profile-guided build failed" >&2
            exit 2
        }
    elif [ "${ACCEPTANCE_BUILD:-plain}" = nopie ]; then
        "$root/scripts/nopie-build.sh" || {
            echo "acceptance: the non-PIE build failed" >&2
            exit 2
        }
        host=$(rustc -vV | sed -n 's/^host: //p')
        PHP_BIN=${CARGO_TARGET_DIR:-$root/target/nopie}/$host/release/php
    else
        (cd "$root" && cargo build --release -p php-cli) || exit 2
    fi
    PHP_BIN=${PHP_BIN:-${CARGO_TARGET_DIR:-$root/target}/release/php}
fi
[ -x "$PHP_BIN" ] || { echo "acceptance: $PHP_BIN is not executable" >&2; exit 2; }
python3 -I "$root/perf/bench/acceptance.py" "$PHP_BIN" "$@"
