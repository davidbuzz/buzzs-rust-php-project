#!/bin/bash
# buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
# Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
#
# Profile-guided release build: the release binaries (php, php-cgi, php-fpm), compiled a
# second time with a record of how PHP code actually ran in the first, so that the compiler
# lays out and inlines the interpreter for the paths requests take. Nothing in the source
# changes; the result is the same program, faster.
#
#   1. an instrumented release build, in target/pgo/gen (its own build directory)
#   2. training: that build runs php-src's Zend/bench.php and Zend/micro_bench.php,
#      perf/bench/suite, and the php-src test folders ordinary application code leans on
#      (Zend, tests, ext/standard, spl, pcre, json, date, mbstring), with the JIT on and off,
#      then Doctrine DBAL's test suite when app-tests has fetched it
#   3. the optimised release build from the merged profile, in target/release as usual
#
# Usage: scripts/pgo-build.sh
# Env:   PGO_TRAIN=<command>  one more training step: run by `sh -c` after the others, with
#                             PGO_PHP, PGO_PHP_CGI and PGO_PHP_FPM set to the instrumented
#                             binaries (serve your own application's pages with them, for
#                             example). A long-running server must end through its own exit
#                             path (SIGINT or SIGTERM, not SIGKILL): the profile is written then.
#        PGO_APPS=0           leave out the app suite (Doctrine DBAL's tests, used when
#                             app-tests/apps/doctrine-dbal has been fetched)
#        PGO_JOBS=<n>         PHPT workers during training (default 3)
#        PGO_KEEP=1           keep target/pgo (the instrumented build and the raw profiles)
#        PGO_NOPIE=1          both builds non-PIE, as scripts/nopie-build.sh makes them
#                             (`--target <host>`, `-C relocation-model=static`; both builds
#                             alike, or the profile matches no function); the result is in
#                             target/nopie/<host>/release instead of target/release
# Needs: the compiler's llvm-profdata (`rustup component add llvm-tools`) and the php-src
#        tests (scripts/fetch-phpt-tests.sh).
# Note:  a later plain `cargo build --release` builds without the profile again: the profile
#        is passed in RUSTFLAGS, which this script sets for its own builds only.
# Exit:  0 built, 2 setup or build error.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root" || exit 2
host=$(rustc -vV | sed -n 's/^host: //p')
profdata=$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata
[ -x "$profdata" ] || { echo "pgo-build: no llvm-profdata for this compiler: run 'rustup component add llvm-tools'" >&2; exit 2; }
[ -f modules/php-src/Zend/bench.php ] || { echo "pgo-build: no php-src tests: run scripts/fetch-phpt-tests.sh" >&2; exit 2; }
work=$root/target/pgo
raw=$work/raw
rm -rf "$raw" "$work/php.profdata"
mkdir -p "$raw" || exit 2
jobs=${PGO_JOBS:-3}
# PGO_NOPIE: the same target triple and code model in both builds (the symbol names, by
# which the profile is matched, differ between a build with `--target` and one without).
extra="" tgt=() gen=$work/gen/release out_dir=${CARGO_TARGET_DIR:-$root/target} out=$out_dir/release
if [ -n "${PGO_NOPIE:-}" ]; then
    extra=' -C relocation-model=static' tgt=(--target "$host")
    gen=$work/gen/$host/release out_dir=$root/target/nopie out=target/nopie/$host/release
fi

echo "pgo-build: 1/3 instrumented build ($(rustc --version))"
# -vp-counters-per-site: room for the value profile (the targets of indirect calls) of a
# program this size; with the default the runtime runs out and says so on every exit.
RUSTFLAGS="-Cprofile-generate=$raw -Cllvm-args=-vp-counters-per-site=8$extra" \
    cargo build --release -p php-cli --target-dir "$work/gen" "${tgt[@]}" || exit 2
# The runner is built plainly: it only starts the tests.
cargo build --release -p phpt-runner || exit 2

echo "pgo-build: 2/3 training"
# %8m: every process merges its counts into one of a pool of eight files of its binary.
# (With one file, %m, a process killed while writing - a test timed out or killing
# itself - left it truncated, and the whole training was lost: "truncated profile data",
# "no profile can be merged". Now the merge below skips a damaged file and keeps the rest.)
export LLVM_PROFILE_FILE="$raw/%8m.profraw"
for jit in 1 0; do
    for script in modules/php-src/Zend/bench.php modules/php-src/Zend/micro_bench.php perf/bench/suite/*.php; do
        BUZZS_JIT=$jit "$gen/php" -d memory_limit=1G "$script" > /dev/null 2>&1
    done
done
# The tests are run for the code they exercise, not for their verdicts (the profiling
# runtime may write to a test's output).
env -u LANGUAGE "${CARGO_TARGET_DIR:-$root/target}/release/phpt-runner" --php "$gen/php" -j "$jobs" -q --no-artifacts \
    --env "LLVM_PROFILE_FILE=$raw/%8m.profraw" \
    modules/php-src/Zend/tests modules/php-src/tests modules/php-src/ext/standard/tests \
    modules/php-src/ext/spl/tests modules/php-src/ext/pcre/tests modules/php-src/ext/json/tests \
    modules/php-src/ext/date/tests modules/php-src/ext/mbstring/tests > "$work/train-phpt.log" 2>&1
echo "pgo-build: tests run for training: $(grep -c '' "$work/train-phpt.log") lines of output in $work/train-phpt.log"
# An application test suite, for the paths of compile-heavy framework code that the benchmarks
# and the php-src tests barely take (many files compiled once, autoloading, class linking).
# Doctrine DBAL's suite, when app-tests has fetched it. Never Laravel: app-tests'
# laravel-skeleton is what the app measurements run, and training on it would flatter them.
# Measured on 2 Dec 2026 (c703ebab): Laravel route:list -1.1%, PHPUnit -1.2%; acceptance unchanged.
dbal=$root/app-tests/apps/doctrine-dbal
if [ "${PGO_APPS:-1}" != 0 ] && [ -x "$dbal/vendor/bin/phpunit" ]; then
    echo "pgo-build: app suite doctrine-dbal"
    (cd "$dbal" && "$gen/php" -d memory_limit=1G vendor/bin/phpunit --do-not-cache-result > /dev/null 2>&1)
elif [ "${PGO_APPS:-1}" != 0 ]; then
    echo "pgo-build: no app suite: 'app-tests/run-all-app-tests.sh --fetch-only doctrine-dbal' adds one (about -1% on framework code)"
fi
if [ -n "${PGO_TRAIN:-}" ]; then
    echo "pgo-build: PGO_TRAIN"
    PGO_PHP=$gen/php PGO_PHP_CGI=$gen/php-cgi PGO_PHP_FPM=$gen/php-fpm sh -c "$PGO_TRAIN"
fi
unset LLVM_PROFILE_FILE
[ -n "$(ls "$raw")" ] || { echo "pgo-build: the training wrote no profile" >&2; exit 2; }
# --failure-mode=all: a damaged file is reported and left out; only fails when none merges.
"$profdata" merge --failure-mode=all -o "$work/php.profdata" "$raw" || exit 2

echo "pgo-build: 3/3 optimised build"
RUSTFLAGS="-Cprofile-use=$work/php.profdata$extra" \
    cargo build --release -p php-cli --target-dir "$out_dir" "${tgt[@]}" || exit 2
[ -n "${PGO_KEEP:-}" ] || rm -rf "$work/gen" "$raw"
echo "pgo-build: done: $out/php, php-cgi and php-fpm are profile-guided builds (profile: $work/php.profdata)"
