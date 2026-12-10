#!/bin/bash
# buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
# Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
#
# Estimated cycles of warm application requests: instructions plus the cost
# of what instruction counts cannot show, cache misses and mispredicted
# branches. callgrind simulates both (`--cache-sim=yes --branch-sim=yes`),
# so the figure is as repeatable on a loaded box as `Ir` is, and needs no
# hardware counters (this VM has none).
#
#   CEst = Ir + 10 x (L1 misses) + 10 x (mispredicted branches) + 100 x (last-level misses)
#
# (kcachegrind's formula). On WordPress it tracks user CPU time: 8 Dec 2026,
# ours/C = 3.5 by CEst, 3.7 by CPU time, 2.9 by instructions.
#
# Usage: perf/bench/cycles.sh SERVER [APP [PATH...]]
#   SERVER  our php-server, or /usr/bin/php8.5 (served by `php -S`, opcache on, JIT off)
#   APP     wordpress (default) or mediawiki, as perf/bench/timing_apps.py installed it
#           in target/timing-apps of the main checkout (CYCLES_APPS=<dir> for another)
#   PATH    the request paths of one round (default: WordPress's four)
# Env:   CYCLES_KEEP=<file>  keep the callgrind profile there (for
#                            `callgrind_annotate --show=I1mr --sort=I1mr FILE`)
#        CYCLES_TOP=<n>      also print the n functions with the most of each kind of miss
# Two warm-up rounds, then one measured round. Prints one line of totals.
set -euo pipefail
server=$1; app=${2:-wordpress}; shift; shift || true
[ $# -gt 0 ] || set -- / '/?p=1' '/?s=hello' '/?feed=rss2'
root=$(cd "$(dirname "$0")/../.." && pwd)
apps=${CYCLES_APPS:-$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")/target/timing-apps}
docroot=$apps/$app
[ -d "$docroot" ] || { echo "cycles: no $docroot (perf/bench/timing_apps.py installs it)" >&2; exit 2; }
# The applications answer with a redirect on any port but the one they were installed for.
case $app in wordpress) port=8795 ;; mediawiki) port=8796 ;; *) echo "cycles: unknown app $app" >&2; exit 2 ;; esac
out=${CYCLES_KEEP:-$(mktemp "${TMPDIR:-/tmp}/cycles.XXXXXX")}
cd "$docroot"
if [[ $(basename "$server") == php8.5 ]]; then
    srvargs=(-d opcache.enable=1 -d opcache.jit=disable -S "127.0.0.1:$port" -t "$docroot")
else
    srvargs=(-l "127.0.0.1:$port" -t "$docroot" --walk-paths --php-threads 1)
fi
valgrind --tool=callgrind --cache-sim=yes --branch-sim=yes --instr-atstart=no \
    --callgrind-out-file="$out" \
    "$server" -d memory_limit=1G -d opcache.enable_cli=1 -d zend.assertions=-1 \
    -d display_errors=0 -d log_errors=0 -d error_reporting=E_ALL \
    -d output_buffering=4096 -d date.timezone=UTC "${srvargs[@]}" >/dev/null 2>&1 </dev/null &
srv=$!
trap 'kill -INT $srv 2>/dev/null || true' EXIT
for _ in $(seq 240); do (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null && break; sleep 0.5; done
round() { for p in "$@"; do curl -s -o /dev/null -m 300 -w '%{http_code}\n' "http://127.0.0.1:$port$p"; done; }
round "$@" >/dev/null; round "$@" >/dev/null
callgrind_control -i on "$srv" >/dev/null 2>&1
codes=$(round "$@" | sort -u | tr '\n' ' ')
callgrind_control -i off "$srv" >/dev/null 2>&1
kill -INT "$srv"; wait "$srv" 2>/dev/null || true
trap - EXIT
[ "$codes" = "200 " ] || echo "cycles: warning: status codes $codes" >&2
callgrind_annotate "$out" 2>/dev/null | python3 -c '
import re, sys
ev = tot = None
for l in sys.stdin:
    if l.startswith("Events shown:"): ev = l.split()[2:]
    elif "PROGRAM TOTALS" in l: tot = [int(x.replace(",", "")) for x in re.findall(r"([\d,]+) \(", l)]
t = dict(zip(ev, tot))
l1 = t["I1mr"] + t["D1mr"] + t["D1mw"]; ll = t["ILmr"] + t["DLmr"] + t["DLmw"]; bm = t["Bcm"] + t["Bim"]
cest = t["Ir"] + 10 * l1 + 10 * bm + 100 * ll
m = lambda k: "%.1fM" % (t[k] / 1e6)
print("CEst %.0fM = Ir %s + misses %.0fM  (I1 %s  D1 %.1fM  LL %.2fM  branch: cond %s ind %s)" % (
    cest / 1e6, m("Ir"), (cest - t["Ir"]) / 1e6, m("I1mr"), (t["D1mr"] + t["D1mw"]) / 1e6, ll / 1e6, m("Bcm"), m("Bim")))
'
if [ -n "${CYCLES_TOP:-}" ]; then
    for e in I1mr DLmr Bcm; do
        echo "== $e"
        callgrind_annotate --show=$e --sort=$e "$out" 2>/dev/null | sed -n '/file:function/,$p' | sed -n "3,$((CYCLES_TOP + 2))p" |
            sed -E 's# [^ ]*/([^/ ]+:)# \1#; s/ \[.*//' | cut -c1-150
    done
fi
[ -n "${CYCLES_KEEP:-}" ] || rm -f "$out"
