#!/usr/bin/env bash
# buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
# SPDX-License-Identifier: BSD-3-Clause
#
# The ruler of the execution-model work: user-space instructions of ONE WARM application
# request, for a binary (ours or /usr/bin/php8.5). A warm request is what a deployed
# application pays per request: classes loaded, code cached, caches filled.
#
#   perf/bench/warm.sh BIN            # prints: workload  load  warm
#
# laravel: `artisan route:list` of the test application, N times in one process
# (perf/bench/laravel/route_list_n.php) from a file cache; warm = run(3) - run(2),
# load = run(2) - 2 * warm. Counted with callgrind (the box is loaded and perf is not
# permitted here), each binary with its own cache directory under target/tmp/warm.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BIN=${1:?usage: warm.sh BIN}
TAG=$(echo "$BIN" | md5sum | cut -c1-8)
WORK=$ROOT/target/tmp/warm/$TAG
mkdir -p "$WORK/cache"
MEM=()
[ "$BIN" = /usr/bin/php8.5 ] && MEM=(-d memory_limit=1G)
OPTS=("${MEM[@]}" -d opcache.enable=1 -d opcache.enable_cli=1 -d opcache.file_cache_only=1
      -d opcache.validate_timestamps=0 -d "opcache.file_cache=$WORK/cache")
SCRIPT=$ROOT/perf/bench/laravel/route_list_n.php
count() {
    valgrind --tool=callgrind --callgrind-out-file="$WORK/cg.out" "$BIN" "${OPTS[@]}" "$SCRIPT" "$1" \
        >"$WORK/out.$1" 2>"$WORK/err.$1"
    grep -a '^summary:' "$WORK/cg.out" | awk '{print $2}'
}
# Fills the cache (a new binary recompiles everything on its first run).
"$BIN" "${OPTS[@]}" "$SCRIPT" 1 >/dev/null 2>&1 || true
two=$(count 2)
three=$(count 3)
warm=$((three - two))
printf 'laravel\t%d\t%d\t%s\n' $((two - 2 * warm)) "$warm" "$(cat "$WORK/out.3")"
