# TODO — phprust (entire project)

The action-ordered work queue, by impact. It lists only work that is not finished: a
completed item is deleted, not ticked (finished work is in git history and
`FEATURE_GAP.md`). `FEATURE_GAP.md` is the per-area table with % and priority; its %
column is refreshed from a PHPT run by `scripts/update_feature_gap.py`.

Status: [ ] open · [~] in progress · [-] blocked/awaiting.
Last updated 26 Nov 2026.

## Where things stand

- **The deliverable** (README): the total runtime of ours on identical inputs, both at
  their defaults, is at most 1.10x C's, measured by `perf/bench/timing.py`. Measured
  22 Nov in the evidence run (`22-NOV-2026.full-test-run.log`, release build of `725007d4`)
  against `/usr/bin/php8.5` (PHP 8.5.12): **0.49x** wall-clock (1.637 s against 3.330 s),
  every one of the 31 inputs faster (0.33x `suite/calls.php` to 0.95x
  `suite/builtins.php`).
- **Conformance** (the same run, release binary): of 21,843 in-scope tests run, 21,827
  pass, 11 are XFAIL and 4 WARN, 1 fails (see C); 1,087 skip for host reasons
  (Windows-only, 32-bit-only, PDO drivers that are not installed, bundled-GD and
  older-library variants, online tests, readline, FPM); 1,134 are out of scope.
- **Per-workload guide**: `scripts/acceptance.sh` against the goal re-recorded from
  `/usr/bin/php8.5` (22 Nov, release build of `3fa1dfd7`, JIT on): 80/82 workloads within
  1.10x; over: `suite:builtins` 1.15, `zend:hash1` 1.12 (`zend:hash2` 1.09). Against the
  8.3 goal all 82 were within (21 Nov): 8.5 is 9% and 3% cheaper on those two.
- **Rust tests** (the same run, `cargo test --workspace --release`): 4,991 passed, 122
  ignored, 3 failed: `php-vm/tests/object_reuse.rs` asserted a count that only debug
  builds keep (fixed after the run: the count is checked in debug builds only).
- **Web servers**: end-to-end tests pass (22 Nov): nginx 1.24 -> FastCGI -> `php-cgi`
  (`crates/php-cli/tests/fastcgi.rs`, with a protocol test against `php-cgi -b`) and
  mod_php in Apache 2.4.58 (`crates/php-sapi-apache2/tests/apache_e2e.rs`: `apache2 -M`
  lists `php_module`, PHP through `http://127.0.0.1:<port>/`; the full mod_php test
  `--test httpd -- --ignored` passes every check). PHPT `sapi/cgi` and
  `sapi/cli`: 135 of 135 run pass.

## A. Next (22 Nov)

- [~] **FPM** (in scope since 22 Nov, owner): `php-fpm` is done (see FEATURE_GAP), with
  the end-to-end test `crates/php-cli/tests/fpm_e2e.rs` (nginx -> php-fpm). Open:
  - `get_browser()` is 30 times slower than C (1.1 s against 0.03 s on the test
    browscap.ini in a release build, 14 s in a debug build), so `gh12621.phpt` times
    out in debug runs (`php-stdmisc` browscap matching, not FPM).
  - The slowlog trace is written by the worker at its next safe point, so a builtin
    that blocks (`sleep()`) shows its caller, not itself (C reads the stopped worker
    by ptrace).
- [~] Re-derive the 8.3 data with 8.5.12 (owner, 22 Nov). Done: php-hash vectors, php-filter
  HTML/Unicode tables, php-ctype/php-json/php-filter `oracle.txt` (only filter's differed;
  its replay now matches 8.5 on every record). To do: the other oracle fixtures recorded
  from 8.3 (php-sodium, php-fileinfo, php-support fmt/ini cases,
  php-intl constants, php-mbstring and the php-stdstr/stdarr/stdmisc fixtures) with
  `/usr/bin/php8.5`, re-check the "(8.3)" expected outputs in the php-vm tests, and fix
  toward 8.5/master whatever then differs. About 70 lines still name 8.3 or 8.3.6.

## B. Performance beyond the benchmark inputs

- [ ] **Make the profile-guided build the one that is measured and shipped** (the owner's
  decision). `scripts/pgo-build.sh` (27 Nov, Rust 1.100.0, `4d54095d`) changes no source and
  gives, against the plain release build: all 82 acceptance workloads within 1.10x of C
  (`zend:hash1` 1.08, `suite:builtins` 1.06; the plain build has both at 1.12), their total
  instructions 10.0% lower (7.95 G against 8.83 G), and one page of a large framework
  application 8.8% lower with the repository's training and 12.6% lower with the
  application's own pages as extra training (911.7 M against 1,043.4 M instructions per
  request; CPU cycles about a sixth lower). The whole PHPT suite gives the same results on
  its binaries. Open: whether `run-all-tests.sh` and the CI release jobs build this way
  (two release builds and a training run instead of one build: about 20 minutes here),
  and what the CI artifact of the item in D is.

- [ ] The two workloads over the 8.5 goal: `suite:builtins` (1.15x: string builtins in a
  loop, see the Strings item below) and `zend:hash1` (1.12x: string keys built at run time
  and `isset()` on them); `zend:hash2` is at 1.09x.

The deliverable is met on the 31 inputs. These are shapes real applications run that the
inputs do not cover, measured 21 Nov in instructions per loop iteration (ours / C);
candidates for `perf/bench` and for work.

**Laravel**, a real application outside the acceptance set (measured 25 Nov on an
AArch64 WSL2 box, user-space instructions, ours with `BUZZS_JIT=0` — the trace JIT
moves it under 1% — against PHP 8.5.13 in `php:8.5-cli`, opcache off): `artisan
route:list` 4.28G against C's 1.62G (**2.64×**), `vendor/bin/phpunit tests/Unit`
179.5G against 49.9G (**3.60×**). Run cold against running with the scripts from
opcache's file cache: 2.6× against 4.2×, where compiling alone costs 1.4× of C —
the gap is running code, not compiling it. Callgrind of the file-cache route:list
(2.9G, 3.2M user calls): call machinery ~34% (~310 instructions of protocol per
call, where C's *whole* run averages 215 per user call), interpreter dispatch
~10%, refcounting and drops ~8%, strings ~7%, properties and objects ~6%, hash
tables ~6%. Per operation with the JIT off (ours / C 8.5, same day): integer work
is at C's level (empty loop 27/34, `$x + $i` 59/71); everything touching
reference-counted values runs 2–3× C (`$y = $s` 104/62, `$a['k']` 169/123, `$o->p`
189/84, `$o->arr['k']` 475/174, `$s . 'x'` 455/238, `isset($a['k'])` 231/118,
`$a['z'] ?? null` 578/174); each call costs ~690 instructions more than C's. (The
optimization log these came from, with its landed-change tables, is git history:
`perf/OPTIMIZATIONS.md`, removed 26 Nov.)

- **What one request of a large framework application does** (counted 27 Nov with uprobes,
  `4d54095d`, Rust 1.100.0; per request, C beside it where it has a counterpart). The work is
  the same as C's; each piece costs more:
  - 133,195 user function returns. 90,005 of the calls ready their pooled frame the slow
    way (`ready_frame_slow`): the frame at that depth last ran another function, or a
    builtin (the next point). The
    "same function as last time" fast path, which every benchmark loop takes, is taken by
    about a third of an application's calls. `f($x, $y)` costs 1,081 instructions against
    C's 172 (`send_run` 256 for the two arguments, `run_tape` 220 re-entered, `return_simple`
    210, `run_call` 115, `enter` 97, `prepare` 90): about 900 more per call, 12% of the request.
  - Builtin and user calls alternate at nearly every call depth, which no benchmark loop
    does, and the pooled frame of that depth paid for it (27 Nov; fixed: the frame keeps
    its argument buffer, the builtin's quick release takes a frame a user function used,
    released slots are cut without their drop glue: the request went from 1,035.7 M to
    984.9 M instructions). What is left there: 90,010 of 111,158 prepared calls a request
    ready their frame the slow way (`ready_frame_slow` and `Frame::reinit_for_call`, about
    200 instructions each, 1.9% of the request), 60,440 because another user function ran
    in the frame last and 29,560 because a builtin did (it resets the slot vectors and the
    function handles). Letting a builtin borrow the frame and give it back as it was would
    help only the part of those 29,560 that call the same function again (0.3% of the
    request at best): not worth it. The slow path itself is flat bookkeeping (four slot
    vectors fitted, a dozen fields reset, three handles exchanged), which is the call
    protocol item below.
  - 52,570 `global $name` bindings at about 220 instructions each (1.1% of the request):
    `Vm::bind_global_cached` walks the global scope's frames (`global_scope_top`) and scans
    the top one's `symtab_slots` for the variable of that slot, on every binding. A name to
    variable lookup on the op array would make the scan one probe; the frame walk needs a
    cached top that stays right when the global scope's frames change.
  - 46,542 array copies and 101,722 array frees (C: 45,838 and 85,126), six to seven
    elements each, at five to eight times C's cycles apiece. Strings and arrays in keyed
    arrays are counted in line since `755a51da`; what is left is three allocations a table
    where C has two (buckets and hash index are separate blocks), the collector's own walk
    over a released array (`gc::released_array`, 32,854 a request, before the walk that
    frees it), and the layers a free passes through (`Rc::drop_slow`, the `Drop` impl, the
    field glue, the vector's `IntoIter`): `$r = []; $r[] = $i;` is 1,052 instructions
    against 323.
  - Kernel time, page faults and forks are the same order as C's: the request is user space.
- **Build settings measured on that page** (plain release build 1,043.4 M instructions a
  request): the profile-guided build 911.7 M (the item above); `panic = "abort"` 1,013.4 M
  (2.9% fewer, but an internal panic then aborts instead of unwinding through the
  `catch_unwind` at the FFI and fiber boundaries: the owner's call); `lto = "fat"` 1,034.4 M
  (0.9%: not worth its build); Rust 1.100.0 against 1.95.0 on the same source 0.4% fewer
  instructions and about 7% fewer cycles (taken on a loaded box: to be repeated).

- [ ] **The call protocol: bring one namespaced user call from ~850 instructions to
  C's 142.** The micro: `$s = f($i)` in a loop inside a function in `namespace App`
  (a method call likewise), the empty loop's cost subtracted; measured 25 Nov —
  `f($i)` 853 against C's 142, `$k->m($i)` 1,274 against 178; call machinery is a third of Laravel, ~310 per
  call. Landed already: `UserFunction`'s precomputed `CallShape` (everything that
  decides whether a call is plain — generator, by-ref, variadics, statics,
  `finally`, defaults, types — one word plus frame sizes, worked out at
  declaration) and the tape's direct frames (`Frame::direct`, `release_direct`).
  What is left is spread thin over ~8 layers of out-of-line functions, none over
  8 instructions a call: a `Frame` has ~30 fields, each checked, readied and
  reset per call, where php-src's `zend_execute_data` is one block the call
  fills in. Steps, in order: (a) the cold state out of the frame — the fields
  only rare paths use (named arguments, silence state, the symbol table's slot
  map, statics, the generator, the pending exception, magic-method and builtin
  names) behind one pointer, `None` in a plain frame, so readying and resetting
  touch a few words; (b) one slot block per frame — CVs and temporaries in one
  allocation sized from the op array (the tape already addresses both through
  `St::cvs`/`St::tmps` base pointers, so the tape does not change); (c) `send`
  writes arguments into the callee's CVs directly, as `SEND_VAL`/`SEND_VAR` do:
  untyped `RECV` becomes nothing, typed only the check. Design rule from the
  failed attempts below: nothing added inside `run_core` — the call ops already
  leave it (`WHY_CALL`) and every change stays behind that exit. The ruler is
  `perf/interp/call-micro.php`, one user call in a loop with the empty loop
  subtracted; measure with `perf stat -e instructions:u` at N and 11N
  (difference / 10N cancels startup), callgrind with
  `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` for per-function
  counts (subtract a `none` run), C under `docker run --user $(id -u):$(id -g)
  php:8.5-cli perf stat`; validate every step on the PHPT set and Laravel before
  the next one starts. With steps (a)–(c), around 400 is realistic.
- [ ] The structural decision past the protocol (the owner's to make): a plain call
  runs through those ~8 layers whatever any one function does — no micro-trim
  below moved Laravel, and on stable Rust a tape op cannot be its own function
  for free (`become` and `preserve_none` are unstable; the workspace is stable,
  `rust-version = 1.88`). Either a nightly toolchain for guaranteed tail calls —
  each op its own function with its own register allocation, as CPython 3.14's
  interpreter — or a baseline JIT: warm functions compiled once by a fast
  template compiler (the trace JIT's ~1M instructions per loop is too slow for a
  framework's thousands of functions), the call sequence emitted per call site
  with the callee and frame size known. Either needs the frame work above under
  it; a whole-function JIT removes only the ~10% dispatch while calls are ~34%,
  so the protocol comes first either way.
- [ ] Per-site caches the way php-src reads them: method calls, class constants
  and static properties use a cache per name with checks, where php-src reads one
  run-time cache slot per opline (the other runtime caches exist, see the
  FEATURE_GAP Executor row).
- [ ] Reference-counted values in the core loop: string comparison and assignment,
  property reads, the release of objects (the GC's possible-root check) — the
  out-of-line steps behind the 2–3× C figures above.
- [ ] Dead ends — do not retry without a new idea (all measured against Laravel;
  trust totals, not per-symbol percentages — the profiler's attribution on that
  box is skewed): fused call/return over the existing `Frame` (712 → 602 per call
  in a micro, net loss); a plain-frame state word in the core loop (calls
  −20–30%, loops +3–11% — anything added in `run_core` shares its register
  allocation); threaded dispatch on stable Rust; new arms in `hot::step_ext` /
  `run_tape` (the micros improve, Laravel gets 0.1–0.3% slower each time — fast
  paths belong in out-of-line handlers); moving `$this`/called into `Args` and
  skipping pools in `call_pure`; caching `ArrayAccess` methods on `Class`;
  batching a call's `Send`s (one argument per call has nothing to batch); one
  method-cache lookup per user method call (−150 in a micro, zero on Laravel);
  the fast return of `: static` objects (committed anyway: correct and cheap,
  −650 in a micro, zero on Laravel); fusing calls whose arity can never run in
  place (left unfused at compile time, `frameless_arity`). Fast paths picked from
  micro-benchmarks alone go nowhere: four in a row looked good and did nothing
  for Laravel. Measure the real workload first — the slow-op census patch
  `perf/census/op-census.diff` (temporary instrumentation, keep it out of
  commits): `git apply` it, build release, run with `DBG_OPS=1` for the ops
  reaching `Vm::run`'s generic dispatch plus `DBG_TAPE=1` for the tape's exits,
  counts print to stderr at exit, `git apply -R` to revert. And the standing
  lesson: Laravel code is namespaced — any fast path keyed on global function
  names misses it.

- [ ] Ordinary (not loop-hot) code, measured 23 Nov by `perf/interp/run.sh`: instructions
  per operation with our JIT off, ours / C 8.5. Calls: a plain call 1,141 / 172, a method
  1,339 / 225, a static method 1,088 / 182, a closure 1,284 / 257, defaults filled in
  1,799 / 216, `new` with a constructor 3,323 / 755; `call_user_func_array()` 6,206 / 553
  (the builtin -> nested `execute()` path; `PendingCall` moves show as `memmove`);
  `func_get_args()` 3,860 / 513; `is_callable()` 3,122 / 370. Variables: `static $n` 4,104
  / 264, `global $g` 2,044 / 262, `compact()`+`extract()` 17,990 / 1,277. Builtins: the
  frameless wrapper `frameless_icall_op` costs ~340 per call (`trim` 1,140 / 285); `implode`
  3,357 / 615 is mostly its own UTF-8 tracking; `preg_match` 4,775 / 597; `instanceof`
  446 / 59. Element and property reads and writes are near or under C. A large framework
  page (warm opcache, one process) runs 1,706 M instructions against C's 251 M; its
  profile is flat: the generic interpreter paths, the call protocol and hash-table work.
  Named arguments, spread and `compact`/`extract` run about 7× C in namespaced code
  (25 Nov).
- [ ] Code that runs with an attached symbol table (the top level of an included file, a
  function that uses `include`, `extract()`, `compact()` or `$$var`), 300 other variables
  in scope: an array write in a loop 12.0 ms against C's 2.1 (19.9 before 23 Nov's fixes;
  5.3 / 2.0 in a plain function), 200,000 calls of a small function 33.5 / 3.1 (0.6 / 2.7
  in a function: those calls take the generic `op_send`/`push_simple_ucall` path, not the
  tape's). 23 Nov removed the table round trip of writes in functions (024a945a), the
  global re-synchronisation after writes that do not touch `$GLOBALS` (7bf94dc6) and the
  name lookups of included files' frames (ff8f6d01); php-src points the attached frame's
  CVs into the table (`IS_INDIRECT`), so nothing is synchronised at all.
- [ ] Per-request state in long-running workers: since 23 Nov `php -S` (72a3245f),
  php-cgi's FastCGI loop and php-fpm (c3825834) keep one VM per worker and reset it
  (`Vm::request_reset`, as mod_php did) instead of a new VM per request (a one-line page
  22.0 M -> 1.9 M instructions; php-src 0.1 M). That exposed state that outlived the
  request (SPL's autoloader registry, 6599a1a1; objects freed after the store reset,
  6ab1cde9) and state dropped that php-src keeps (opcache's scripts, e2a8ca7e; PCRE's
  compiled patterns, 282cffca). 24 Nov: resource numbers restart per request, and
  request startup and shutdown follow `php_request_startup()` (the execution timer was
  never armed from INI, counted wall time and had no hard timeout; 4f90f9c0); caches
  keyed by a class or document address that outlived the object (SPL, DOM) and openssl
  callables kept past the request. The check: every php-src test script run in order on
  one `php -S` against a fresh server per script (scripts whose two fresh runs agree);
  still to do: act on its differences, and the remaining 1.8 M instructions of an empty
  request (`request_reset` rebuilds tables such as `CallBufs` and `ExtState`).
- [ ] Generators: `send()` 4,499 / 510, a `foreach` over a generator 2,556 / 450 (the
  frame is swapped onto the stack and back; the rest is the builtin-method call machinery
  around `send()` and the nested `execute()`).
- [ ] Calls and returns: a method that writes `$this->items[$k]` and returns `$this`
  2,498 / 479. Every return that is not a scalar from a variable or temporary of an
  untyped function goes through `call.rs::return_generic` (`return;`, a constructor's
  end, `return $this`, strings, arrays, typed returns).
- [ ] Objects: `new B(...)` with a constructor body 3,129 / 1,235 (`calls::new_over` and
  the site check fail for every class whose constructor has a body); `new S("abc", $i)`
  1,450 / 742 (an old object whose slots hold strings, arrays or objects is not made
  over in place); `__get` 3,700 / 589 (still the nested `execute`); a `foreach` over a
  user `Iterator` about 4× C (five method calls per element).
- [ ] Arrays: `['id' => $i, 'name' => 'x', 'n' => $i]` 1,858 / 559, `[$i, $i]`
  1,029 / 404, a `foreach` over an array of arrays 370 / 158, over a list of strings
  181 / 140, with keys over a hash 174 / 141 (the general steps of `fe_fetch_into`).
- [ ] Strings: `strtoupper()`/`strpos()`/`str_contains()` 3,251 / 1,717
  (`strs::frameless_quick_n` costs about 165 around a two- or three-argument builtin;
  `strtoupper()` & co. are handler calls); `strrpos` 1,803 / 294 and `mb_strrpos`
  2,354 / 540 are not frameless yet (25 Nov, namespaced).
- [ ] `unserialize()` about 5.3× C (25 Nov): the two-pass node tree; look at the
  representation before micro-fixing it.
- [ ] Trace JIT coverage (`crates/php-vm/src/exec/tape/jit.rs`): float arithmetic into a
  temporary or another variable leaves the trace; property access inside inlined callee
  bodies; `self::`/`static::` scope guards for call inlining; closures; native-call
  inlining; heapsort's outer loop (a `return` inside it) and `gen_random` (constants
  defined at run time, a `global`) stay interpreted; a `foreach` step is no trace row;
  strings and objects moved by a trace; a handler call from a trace saves and restores
  five registers (callee-saved registers for the trace's bases would spare that).
- [ ] Memory allocator (FEATURE_GAP 50%): the per-allocation cost (about 81 -> 30
  instructions) is a design estimate; profile the release build and set the % from it.
- [ ] Value layout (FEATURE_GAP 90%): one allocation per object (slots inline), the
  reference size (72 B against php's 32), the 12-byte-per-slot hash index. Peak
  memory matters to real apps: the Laravel unit tests need `memory_limit=1G` and
  the run holds 157 MB against C's 85 MB (25 Nov).
- [ ] With the JIT off (`BUZZS_JIT=0`, not the default): 25/82 workloads meet the goal;
  dim_read, dim_write and abs are among those over it. Low priority: the deliverable is
  measured at the default, JIT on.

## C. Conformance and features

- [ ] **The PHPT variants upstream's CI runs, whole in-scope suite, counted 27 Nov** on the
  release binaries of `d8241b31` (the default run has no failure). JIT off 21,498 pass, 1
  fail; opcache with `opcache.jit=tracing` 21,498, 5; opcache with the JIT off 21,499, 1;
  `--repeat 2` 19,506, 14 (12 of them fixed since: `c7a417c7`, `9c33f377`); the observer
  variant 21,497, 3. What is open:
  - `Zend/tests/stack_limit/stack_limit_010.phpt`, in every variant and in every CI job (it
    runs only with `STACK_LIMIT_DEFAULTS_CHECK=1`, which CI sets): it expects the stack
    `zend_call_stack_get()` detects to be the system's default (8 MB; 16 MB on GitHub's
    runners), and ours is the 256 MB the VM raises `RLIMIT_STACK` to (`main_stack.rs`). The
    owner's call: report the limit the process started with (it has to survive the
    re-execution), or keep the true figure and the failure.
  - opcache with the tracing JIT asked for (`-d opcache.enable_cli=1 -d opcache.jit=tracing
    -d opcache.jit_buffer_size=64M`): only `ext/opcache/tests/jit/gh13400` is left
    (`opcache_get_status()['jit']['buffer_free']` does not shrink in the parent after a
    forked child compiled: our `JitBuffer` is an accounting model nothing charges, as no
    machine code is generated for `opcache.jit`; a real figure needs a hot-function count
    and a counter in memory shared across `fork`). `jit/preload_restart_function_jit` and
    `jit/preload_restart_hot_counters` pass since the SAPIs preload (8 Dec, `6f965fdc`,
    `1fecd1eb`). (`jit/bug80426` is fixed: `458b370a`.)
  - The observer variant's `ext/openssl/tests/bug79881` and
    `ext/standard/tests/serialize/bug81142` pass on 8 Dec's debug and release builds.
- [ ] **Preloading, found with a Symfony application's preload file** (1,750 classes; it
  preloads and runs since `f81aea0d`). Open:
  - Preloaded code is installed in every request (`install_persistent_declarations`), where
    C keeps it in the class table: since 8 Dec the image is built once per thread and its
    classes keep their links (`classlink`), so a preload of 1,000 classes and 300 functions
    costs ~0.36 ms per request (was ~2.2 ms; release `php-cgi -T`); C ~0. What is left is
    declaring each class and function in the request's tables.
  - The SAPIs (8 Dec: `php -S`, php-cgi with `-b`, FPM preload too) do not write opcache's own
    log lines for preloading (`file_cache_only`, `preload_user` as root), and with
    `PHP_CLI_SERVER_WORKERS` each `php -S` worker runs the preload script itself (C: once,
    before it forks).
  - Not ours to fix: php-src master warns that a class implementing
    `SessionHandlerInterface` lacks `create_sid()` (8.5 does not), and a Symfony 8.1
    application in debug mode turns that warning into an exception.
- [ ] **curl's verbose log in a stream without a descriptor, while a handle is freed**
  (27 Nov). `CURLOPT_STDERR` given a `php://memory`, user-space or filtered stream writes
  through an `fopencookie()` FILE whose text reaches the stream by way of the running
  transfer (`Handler::stderr`). What libcurl prints outside a transfer (`* Closing
  connection` when a handle with a kept-alive connection is freed, or a multi handle is
  cleaned up) has no transfer to go through and is dropped; C writes it to the stream. A
  plain file and `php://temp` get it (they are written through a descriptor). Also not
  ported: C's FILE is buffered and reaches the stream at the stream's next seek, so
  `ftell()` straight after `curl_exec()` says 0 there and the log's length here.
- [ ] **The nightly's community job, read from the run of 27 Nov** (`b22a5d8f`, issue #27).
  A step of that job fails only on a crash or a timeout (an exit status above 128, as
  upstream), so a green step can hold failing tests: 115,511 tests ran in 234 suites, with
  394 errors and 96 failures in 25 of them. About 330 of those, and the one red step
  (`cache:clear` of the Symfony demo), were one fault, fixed since: the optimizer folded
  `$key ?? 0` in an arrow function as if the captured `$key` were an undefined local. The
  job runs with `opcache.enable_cli=1`, so it is the one place where whole applications
  run through the optimizer. Open, to be read again from the next run's log. (8 Dec,
  re-checked by hand against 8.5 with and without `opcache.enable_cli`, all the same now:
  Laravel `Collection::sortBy()` with several keys / closures, `Closure` instantiation through
  Reflection, Symfony Intl's `GzipStreamWrapper::require()` of small and 260 KB `.php.gz`
  maps and its `url_stat` warnings, and the string form of an attribute with `new
  MissingClass` in eval'd and deleted files. Probably fixed since 27 Nov; confirm from the
  next nightly.)
  - `mysqli.default_socket` has no default here, where `/usr/bin/php8.5` (Debian's build)
    has `/var/run/mysqld/mysqld.sock`, the default our `pdo_mysql.default_socket` already
    has. `mysqli_connect('localhost', ...)` therefore fails here ("No such file or
    directory") on a host where it connects under C. The WordPress step ended there
    before its first test and passed; the job now sets both sockets, as upstream's install
    action does, so that suite runs for the first time in the next nightly.
  - 9 Dec, full Symfony monorepo (fd7d1df4): HtmlSanitizer's new
    `testSanitizeDeeplyNestedHtml` (40,000 nested elements, ~80,000 calls deep) failed:
    the VM threw "Maximum call stack size ... reached" at 50,000 live frames, a backstop
    php-src does not have (its calls from PHP to PHP use no native stack; recursion ends
    at `memory_limit`: ~730,000 frames in 128M). Removed: deep recursion now ends with
    C's "Allowed memory size ... exhausted" fatal; HtmlSanitizer 941/941 as C (test
    `deep_recursion`). Our frames are ~590 bytes against C's 160-270, so the depth
    `memory_limit` allows is 2-3.5x smaller than C's (~228,000 in 128M); shrinking the
    frame is the shelved frame redesign (perf/REDESIGN-FRAMES.md).
  - Laravel, all 13 settled 9 Dec (laravel/framework e044a6d, run under C and ours with the
    job's ini): `FileFailedJobProviderTest`, `ProviderMakeCommandTest`, `RouteCachingTest`
    and `CompiledRouteCollectionTest` pass as under C (fixed). `ConfigCacheCommandTest`'s 3
    are the job's `opcache.file_update_protection=0` (C with it fails the same 3).
    `testSortByMany` (2) takes its `>= 8.6` branch under us (`usort` with
    `[collator_create(setlocale(LC_ALL, 0)), 'compare']`); with the composite locale string
    `LC_CTYPE=C.UTF-8;LC_NUMERIC=C;...` `collator_create()` returns null under C 8.5 too,
    so it is the test on any 8.6+ in that environment, not ours. Was:
  - Laravel, 13 of 16,853: `usort()` refusing the callback of `Collection::sortBy()` with
    several keys (2), cached routes not found (3), `config:cache` not failing on a value
    that cannot be serialized (3), `FileFailedJobProviderTest` counting and flushing (4),
    `ProviderMakeCommandTest` (1).
  - PHPUnit's own suite, 11 of 10,795, all in its property-based testing
    (`GeneratorDeriverTest`, 8: `Closure` is given a constructor to call, "Instantiation
    of class Closure is not allowed"; three end-to-end tests of it print something else).
  - ReactPHP async, 2: `AwaitTest::testAwaitShouldNotCreateAnyGarbageReferences...` counts
    collected cycles where it expects 0. Not ours (8 Dec): php-src master keeps a finished
    fiber's callable until the fiber is freed (fc76b3aae2, #23994), so `async()`'s fiber,
    whose closure captures `&$fiber`, becomes a cycle; 8.5 released it when the fiber
    returned. Master's own CLI gives the same counts as ours (test
    `fiber_callable_cycles`).
  - 9 Dec: the nightly of 9 Dec ran no suite: master (4 Dec) still reads
    `opcache.memory_consumption=256M` as bytes times 1 MB, and `php -v` dies at the job's
    "Enable JIT" step (fixed by `56fd42b0`, on #56's branch). Checked here instead, each
    component's tests installed with Composer and run under C and under ours with the job's
    ini: HtmlSanitizer 933 tests, as C, with and without the job's ini (the `UrlSanitizer`
    item below is fixed). Routing's 11 `CompiledUrlGeneratorDumperTest` errors are the job's
    `opcache.file_update_protection=0`: the test rewrites a file within the second and
    requires it again, and C with that setting fails the same 11 (not ours). Routing's
    `testDumpWithTooManyRoutes` still exceeds the default 128M (next item).
  - Symfony, the ~96 of the nightly, all settled 9 Dec (full monorepo fd7d1df4, each
    component under C and under ours with the same settings): Config, Security/Http, Ldap,
    Messenger, Intl give C's counts. FrameworkBundle's secrets vault (19),
    DependencyInjection's `AbstractKernelTest` (1 error + 6), AssetMapper (4) and Cache's
    `PhpArrayAdapter` (2) are the job's `opcache.file_update_protection=0`: C with the job's
    settings fails the same tests, ours without it passes them all. Cache's other
    differences are Ubuntu's php.ini `zend.assertions=-1` (C's 137 failures are tests that
    rely on `assert()`; with `-d zend.assertions=1` C gives 7262 tests, 4010 skipped, the
    same skip list as ours). VarDumper's 11 extra tests and 20 fewer skips under C are FFI's
    (out of scope: its data provider grows with FFI loaded). To compare C with ours, pass C
    the job's settings as `-d` options: `PHP_INI_SCAN_DIR` replaces Ubuntu's conf.d and
    drops C's extensions.
  - 9 Dec, Carbon (briannesbitt/Carbon fca5640, 6,402 tests): ours failed 20 more than C,
    all a trace-JIT fault (`1c1e8b40`: a body compiled whole was called from a shared
    `static::` site without the plan's class test); now C's 2 errors exactly. While
    reducing it: `(new A)->p = 1` and other writes to temporaries compiled (`ccbf161f`,
    master's rules, settled with `/home/agora/php-master`). Carbon's suite needs more than
    the default 128M under us (C: also run it with 1G to compare).
  - 9 Dec, Twig (9fe051e, 3,014 tests) as C. Guzzle (f815427): the same 50 errors as C (the
    Httplug tests need a server on port 10000); 3 tests skipped only under us were
    `curl_multi_remove_handle()` not running the progress callback libcurl makes while
    removing a running transfer (fixed); the other skip differences are master's OpenSSL
    session API (8.6+). Monolog's dependencies do not resolve under 8.5 (not run).
  - 9 Dec, PhpSpreadsheet (1836d65, 23,025 tests): ours ran out of 2G at about half the run
    (C: 447MB peak) and failed 13 MathTrig tests; three bugs, now fixed. A warm direct
    builtin site sent a reference variable as the reference (`$a = array_fill(0, 1, $a)` on a
    by-reference `$a` made an array holding itself; Calculation recursed through it). Our
    `to_list` (`array_values()`, `iterator_to_array($a, false)`) copied an element reference
    held only by the source, so writes to the list reached the source (the Matrix library's
    determinant). And `getimagesize()`'s SVG probe of a `<?php` file left a libxml error that the
    next libxml call printed (C's `XML_PARSE_NOERROR` drops it). Now ours: 0 errors, 0 failures,
    15 skipped. C: 58 errors and 23 failures, all from Ubuntu's C having no GD (JpGraph,
    drawings, metafiles).
  - 9 Dec, phpseclib (a519aab, unit suite, 3,386 tests): C's results exactly (200 skipped).
    Ours peaked at 780MB (C 148MB) and ran 4x longer: every `eval()` that only made a closure
    kept its unit for the whole request (EvalBarrett evals one ~60KB closure per modulus);
    now freed once run, as php-src frees the op array. What is left is speed:
    PrimeField's square-root test is 32G instructions vs C's 15.2G (JIT off): compiling the
    eval'd code 5.8G vs 4.4G, running it ~26G vs ~10.8G, the general interpreter gap on
    array-heavy code (as WordPress), not something specific to it. The functional suite needs
    SSH/SFTP servers (not run).
  - 9 Dec, the other 60 Symfony components (C with `-d zend.assertions=1`, ours without an
    ini): 55 give C's counts exactly. The 5 others are master or the host, not ours:
    HttpFoundation skips one test more (master's `session.use_strict_mode` default is 1,
    8.5's 0), HttpClient runs 3 more (`CURLOPT_SEEKFUNCTION` is new in master), Validator
    runs 13 more (Ubuntu's C has no GD here and reads the system tzdata without the
    `backward` links), Process's 1 C failure is the child PHP reading Ubuntu's
    `memory_limit=-1`. DomCrawler (4), Finder (1), Translation (1) and HttpClient (5) fail the
    same tests under C.
- [ ] **Memory per object and per array element** (8 Dec).
  9 Dec, PHPUnit's own suite (11,246 tests, 1 failure): the end-to-end test
  `coverage-no-tests-when-missing-coverage-driver.phpt` loads the whole suite (2,554 files,
  11.3 MB of source, 2,402 classes, 15,424 own methods) in a child under 128M: C peaks at
  118 MB (81 MB live at the end), ours at 159.5 MB (156 MB live). Split: loading the files
  alone takes C 55.9 MB and ours 76.3 MB (statements +15-50%, e.g. `foreach` 323 vs 218 B,
  own methods 1,287 vs 350 B; inheriting a method costs the same, ~60 B); the objects
  built at run time take C ~21 MB and ours ~75 MB. Arrays built at run time cost C's or
  less; every object is ~78 B more (empty object 140 vs 62 B, `TestCase` 3,137 vs 2,209),
  so the object header (`ObjectData` 80 B + Rc header) is the lever, with the compiled
  function item below. Reflection objects were 299 vs 123 B (now 227: `Refl::Type`'s
  `TypeDecl` shared, not inline).
  `10ca6938` (9 Dec): `ObjectData` 80 -> 48 bytes, the dynamic table and native state in
  one `ObjExtra` boxed on first write (`dynamic()`/`internal()` read, `*_w()` write; the
  shared empty one is never written). Empty object 140 -> 108 B (C 62), 2 props 171 -> 123
  (C 91), `TestCase` 3,137 -> 2,577 (C 2,209), Route (9 slots) 224-byte class (C 208).
  PHPUnit's test peaks at 151.8 MB (was 159.5, C 118): still over 128M; the rest is
  mostly compiled code (next item). Acceptance PASS, `micro:new_Foo` 0.95 of C. Left in
  the header: the 32-byte `Obj` block header (a `&'static TypeId` instead of the 16-byte
  id would save 8 more, but blocks would then start at 24 and every class-size table
  shifts: measured nothing yet).
 Symfony Routing's
  `CompiledUrlGeneratorDumperTest::testDumpWithTooManyRoutes` (32,770 routes) exhausts
  the default 128M under us; C peaks at 119 MB, we at 142 MB. Fixed so far: the AST's
  array item (key boxed, compile peak of the generated file 91.1 -> 69.6 MB, C 64.7) and
  SPL objects (file state boxed, `ArrayObject` 1,130 -> 394 bytes, C 298). Left:
  a bare object costs 128 bytes against C's 40 (`577a3abb` took it from 160 by
  moving the unset flags to a side table; a block is 32 B header + 96 B `ObjectData`
  + 16 B a slot, rounded to 32-byte size classes, so objects with an odd slot count
  gained nothing: 8 more bytes would need the `Slots` borrow/len as 32-bit, which the
  x86-64 and AArch64 JITs read as 64-bit, or the header's 16-byte `TypeId` as a
  reference), 32,770 `Route` objects +16.5 MB vs +11.6 MB, and the
  dumper's peak above what it keeps was ~17 MB vs C's ~9 MB: the collector's graph,
  now built in `php_memlimit::scratch` (`094a3c92`; before it, a `gc_collect_cycles()`
  under a limit 4 MB above the usage died where C goes on). The test still needs
  ~140 MB. `cec3a35a` (8 Dec) moved the lazy-object state to a side table by handle
  (dropped with the object's data, JIT guards test `oflags::LAZY`): a bare object 128 ->
  112 bytes, one property 160 -> 128 (C 40 / 56); acceptance PASS, `micro:new_Foo`
  0.90 -> 0.93 of C (a flag test per free). `6b165931` sizes blocks above eight slots to
  fill a size class exactly (9 slots 320 -> 256: `Route`). Still over 128M under PHPUnit
  (~134 MB). Breakdown 8 Dec, `target/tmp/rt/sfr.php` (the test's steps, peaks C 106.1 /
  ours 117.1 MB): baseline after boot +1.6 MB, 32,771 routes 15.2 vs 12.2 MB (+3.0;
  objects 256 vs C 192 for 9 props), the dump +2.4, compiling the generated file (2.4 MB,
  `rt/req.php` on `rt/large_gen.php`) peaks 71.8 vs 67.3 MB above start (+4.5) while what
  it keeps is equal (27.7 vs 27.5). The parser's item lists are already exact
  (`super::exact`) and tokens stream through a small buffer (`Parser::peek`): the lead
  left is the compiler's literal building (AST and folded arrays alive together).
  Its peak is compiling the generated file while 32,770 routes are live
  (compile peak 69.6 vs 64.7 MB, `Route` ~150 bytes more than C, baseline +2 MB). The Symfony checkout with
  tests is /home/agora/sf-src (`boot.php` puts its components ahead of the Laravel
  vendor); HtmlSanitizer's TextSanitizer tests pass (628/628, as C), and the Routing
  suite gives C's failure list except this one test.
  9 Dec, same steps standalone (`target/tmp/mem/stages.php` of perf/cycles, memory_limit
  1G), C / ours: boot 1.3 / 2.1 MB, 32,771 routes +11.6 / +14.4, dump +24.3 / +26.5,
  include of the generated file: keeps +26.3 / +26.4, peak 99.1 / 109.0 MB. Per value
  (32,768 kept in a list): arrays of 1-9 string keys and strings are equal or 8 bytes
  below C; an object of 9 untyped properties is 280 against 208 bytes, the whole of the
  routes' difference. Merging `ObjectData::dynamic` (16 B) and `internal` (24 B) behind
  one pointer saves 24 bytes, short of the 32-byte size class at 9 slots (no gain for
  `Route`); the rest is the 32-byte block header (the `TypeId`), read at fixed offsets
  by the JITs.
- [ ] **Lazy compilation of function bodies** (8 Dec, step 1 of 4 done: the census).
  Throwaway patch `target/tmp/census.patch` (`BUZZS_CENSUS=1`: every body `compile_body`
  makes, marked when a frame first runs it, or its accessor/constructor fold is worked out;
  wall-clock timers around include compile, parse and top-level bodies). Release build:

  | run | functions run | ops in run functions | compile / parse / bodies (ms) | wall |
  |---|---|---|---|---|
  | Laravel skeleton PHPUnit | 2,716 of 15,083 (18%) | 22% | 145 / 67 / 51 | 0.24 s |
  | Laravel `route:list` | 1,306 of 8,529 (15%) | 17% | 83 / 39 / 30 | 0.14 s |
  | WordPress `/` (CLI) | 1,625 of 6,295 (26%) | 28% | 134 / 65 / 53 | 0.29 s |
  | WordPress, 4 pages (server) | 1,834 of 6,295 (29%) | 32% | 438 / 70 / 345 | |
  | MediaWiki, 4 pages (server) | 4,787 of 13,273 (36%) | 44% | 495 / 92 / 357 | |

  Bodies are ~35-40% of include compile time in the CLI and ~70-80% in the server,
  where opcache's optimizer runs on them too (once per process). Ceiling of deferring
  never-run bodies: Laravel CLI ~40 ms of ~240 (~17% wall), WordPress CLI ~40 ms of
  290 (~14%), server first-request compile ~65-75% (later requests already reuse the
  cache). Memory: ~70-85% of compiled functions never get their op arrays. Next steps:
  (2) eager compile, defer optimizer + `Code` to first call (no diagnostic can move);
  (3) audit compiler diagnostics into `validate.rs`, then compile bodies on first call
  from the kept source span; (4) optional pre-parse without building body ASTs.
  Step 2 weighed (8 Dec), not started. What it pays: only the optimizer is deferred, and
  it runs only with opcache on, so the CLI gains nothing; the server gains on the one
  request per process that compiles a script before the SHM/file cache holds it:
  WordPress `/` first request 568 ms, 316 ms at `optimization_level=0`, so about 170 ms
  (68% of the ~250 ms optimizer time goes to bodies that never run). Steady state is
  untouched: warm requests (`/tmp/many.sh ours|c PORT N`) take 107-111 ms against C's
  30-32 ms with the optimizer on or off. That is the per-op gap of REDESIGN-FRAMES.md, not
  compile work. Without opcache ours is 170 ms per request.
  What it costs. There is no single first-run choke point:
  - `UserFunction::code` is a plain `Rc<Code>`, with ~800 `.code` readers in php-vm.
  - `call_shape`/`first_ops` are worked out from the optimized ops at declaration and
    choose the prologue-free call paths, so they would need `Cell`s and recomputation.
  - Frame sizes (`ready_frame_cold`) are read before `CodeHandle::new`. The tape
    (`lowered`) and the per-op caches in `Code` are sized from the ops.
  - The `OptContext` closures read compiler state that is gone after compilation: the
    file's functions and classes compiled so far, and the hoisted lists. The lazy form
    must snapshot their prefix lengths and hold a `Weak` to the unit's decls, or optimize
    differently from C's order.
  - The SHM and file cache encode the unit right after compiling, so pending bodies (the
    raw op array plus that snapshot) must be encodable through `bytecode_cache`.
  The one route without per-path hooks: a pending `Code` whose ops are a one-op stub
  (`optimize, swap the views, restart at op 0`), with frames sized for the unoptimized
  op array. That needs proof that the optimizer never grows the CV or tmp count, and
  that params keep CV 0..n. Several days of work, for a cold-start gain only. A cheaper
  win on the same metric is the optimizer's own cost (next item: ours ~250 ms, C ~128).
- [ ] **The optimizer's own cost** (8 Dec). WordPress's first request on a fresh server:
  ours 600 ms (317 with `opcache.optimization_level=0`), C 289 (161): our optimizer
  ~283 ms against C's ~128. Callgrind of the optimizer on one WordPress page
  (`--toggle-collect='php_vm::compiler::optimizer::optimize_op_array_with*'` on
  `/tmp/wp1.php` with `opcache.enable_cli=1`): 2.12G -> 1.72G after `fd5adc37` (two walks
  per assignment/place in `remove_unused_variables` made it quadratic) and the commit
  after it (no repeat of that pass after settled rounds; one successor buffer per
  reachability walk) and the Fx-hashing commit. With line tables nothing is hot line by
  line: what is left is many full walks per round, each with its own allocations.
  Check every such change against the optimized-code dumps of
  16,139 files: `target/tmp/optid/` (`dump.php files.txt` with
  `opcache.opt_debug_level=0x20000`, baseline `base.gz`; compare from the first `###`).
  Left, spread thin (exclusive): `run_block_pass` ~195M, `remove_unused_variables`
  ~180M, `run_sccp` ~127M, `optimize_rounds` ~125M, `run_dce` ~108M, `never_written`
  ~100M, alloc/free ~180M.
  Next: a build with line tables (`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`, own
  target dir) to see lines; then lazy optimization on first call (TODO above).
- [ ] **Memory per compiled function** (8 Dec). Statements cost about what C's do
  (127 vs 113 bytes for `$a = $b + $c * 1;`), but a function with one
  parameter costs ~1,137 bytes against C's 437 (a method 1,256 vs 612; from ~1,930 on
  8 Dec: `2c1ebbe8` boxed the return type, `0e7900fd` keeps the run-time caches as
  boxed slices, `a29a3a8e` boxes the op array's rarely used tables, `bdcdbaab` boxes
  each parameter's type, 96 bytes a parameter; `83ae5dfa` keeps `UserFunction` in the
  256-byte class, `38bd6600` `Code` in the 384 one, `64070bbc` `OpArray` in the 224 one, `1303a7a2` trims a vector with 16 spare bytes, `4e040c85` puts `UserFunction` in the 224
  one: closure uses, attributes and hook property boxed, the doc comment inline as
  nearly every real method has one; boxing it too, `caf20d1e`, made Laravel classes
  bigger): loading `Illuminate\Support\Collection`
  takes 999 KB vs 583 KB, Carbon 4.88 MB vs 3.4 MB, so a Laravel request starts
  ~2 MB higher. Per function: `UserFunction` 240 bytes (after `2c1ebbe8` boxed its
  104-byte return type), `Code` (its eleven caches are boxed slices since `0e7900fd`, 24 bytes each
  inline), `OpArray` 224 (256 class, since `a29a3a8e`), `ParamInfo` 96 per parameter (since `bdcdbaab`). Measure with a file of 2,000 `function fN($x) { return $x; }`.
  8 Dec allocation histogram of what is left (bytes asked per function, ~1,260 in all):
  `Rc<Code>` 448 (now 384 class), `Rc<UserFunction>` 248, `Rc<OpArray>` 240 (now 224 class), params 112,
  ops 96 (3 ops), and blocks of 64, 40, 12. Size tests guard the classes of `Code`,
  `OpArray` and `UserFunction`. What is left is structural: C has one `zend_op_array`
  (~230 bytes) and a lazily made run-time cache where we have `UserFunction`, `Code`
  (its caches made at compile time) and `OpArray`; merging them is the next step.
  Making `Code` (384 bytes) only at a function's first run would save it for every
  function never called, but `UserFunction.code` has ~430 uses (the JIT among them) and
  each call would test it: a planned refactor with acceptance checks, not a side step.
- [ ] **The stack trace of a memory-limit fatal** (27 Nov; mostly fixed 8 Dec, `43476605`).
  C (8.5 and master, checked with a master build: one frame, then `{main}`; master's
  `skip_frame` stops on `ZEND_HAS_OOM()`) lists the builtin that ran into the limit, with
  its arguments, as the error is raised at the call's interrupt check while its frame is
  current. Done for builtins called with a frame and for the reservations of stdstr, pcre,
  mbstring, hash, dom, fileinfo. Left: a builtin answered without a frame (`direct/`,
  `special::leaf`, e.g. a small `str_repeat('x', 100)` in a loop) still shows the user
  function (`#0 t.php(3): f(2)` where C has `str_repeat('x', 100)`): its pending violation is
  raised at the next instruction; it would need the call's frame made when one is pending.
  8 Dec: making a direct call that left a violation pending again the framed way
  (`direct::eval` returning `None`) did not change the trace of
  `$a[] = str_repeat("x", 100)` in a loop: here the limit is crossed elsewhere (the
  array's growth), while C crosses it taking a new 2 MB chunk inside `str_repeat`. The
  frame follows from where the accounting crosses, so this needs that to match first.
- [ ] **Reflection of internal functions against C** (27 Nov;
  `crates/php-cli/tests/differential/refldiff.py --ours BIN` dumps every parameter of
  every internal function and method under both and compares). 8 Dec, `eaa2d058`: of
  5,165 parameters both know, 8 differ from PHP 8.5, all php-src master's own stubs
  (followed on purpose): `trim()`/`ltrim()`/`rtrim()`/`chop()`'s `\f`,
  `openssl_encrypt()`/`openssl_decrypt()`'s `?string $aad`, `pcntl_signal()`'s `?bool`,
  `IntlBreakIterator::getPartsIterator(int)`. intl's `$timezone` now shows the stub's
  `IntlTimeZone|DateTimeZone|string|null` and is parsed as `object|string|null` (the
  `@zpp-object` signature marker). The defaults shown as values instead of the stub's
  text (77 on 27 Nov) are gone. What is left is to rerun it after stub changes.
- [ ] SAPIs (from PR #9, whose `php-sapi` crate gave every SAPI one `RequestInfo`): the
  SAPI-internal request structs (the CLI's `Request`, CGI's `RequestInfo`, the built-in
  server's `Request`, Apache's accessors) still exist; move them onto `RequestInfo` with a
  `SapiModule` trait after `sapi_module_struct`. `crates/php-vm/src/include.rs` still
  resolves include paths with `std::fs::canonicalize`, not the realpath cache
  (`tsrm_realpath`); measure before changing it, it is on the include path.
- [x] The opcache file cache in file-cache-only mode serves the first cached copy of an
  include the script rewrote within the same second
  (`Zend/tests/partial_application/cache_freed_declaring_site_005`): not a divergence. With
  `opcache.enable_cli=1 opcache.file_cache_only=1 opcache.file_update_protection=0
  opcache.validate_timestamps=0` php-src master prints the same 51 "got 1|B|C|D" lines as
  ours (checked 8 Dec, diff empty); with the defaults both print `Done`.
- [x] A long-running `php -S` after scripts that exhaust a lowered `memory_limit` (8 Dec:
  re-checked by replaying the 63 `Zend/tests/oom_*` scripts and
  `json_decode_oom_utf8_substitute` on one `php -S`, each test's `--INI--` applied with
  `ini_set()`). The server ends only for `oom_hard_limit_exceeded*`, which past the hard limit
  kill C's process too (`Termsig=9`); every soft-limit script ends just its request. The
  earlier deaths seen were a debug build outrunning the client's timeout.
- [x] The shared-server check's leftovers (8 Dec, release build, ours and master's `php -S`):
  `Zend/tests/gc/bug70805*` now match master on a shared server. `generators/gh9801` (endless
  `yield from` recursion under `memory_limit=16m`) gives line 4 on a server that already
  holds memory and line 3 (as C) on a fresh one or the CLI: which allocation of the
  recursion crosses the limit depends on the starting usage. C's generator creation (line 3)
  is far larger than its call frame, so it nearly always crosses there; ours are closer in
  size. A memory-accounting difference, not a server one; left.
- [x] `php -S` (CLI built-in web server row): its "Missing" note re-checked 8 Dec against
  php8.5's and master's `php -S`: session cookies matched; the header callback order and
  `headers_sent()`'s location fixed (`e0785ab7`); the aborted-connection bailout matches
  (test `aborted_connection_bails_out_unless_ignored`, passes under master's binary too).
- [x] `filter.default` filters per SAPI as php-src does (8 Dec): the CLI only its five
  script names, `php -S` only the request's variables, both leaving the environment raw and
  out of `INPUT_SERVER`; php-cgi everything (`Vm::server_input_filter_keys`). php-cgi's
  side is unchanged and unchecked against C (no php-cgi with ext/filter on this box).
- [ ] opcache's own JIT (`opcache.jit=tracing|function`) reports "JIT is not available",
  so 5 `ext/opcache/tests/jit` tests skip (bug80426, gh13400, gh21710,
  preload_restart_function_jit, preload_restart_hot_counters). C's CLI default has it
  disabled; our trace JIT is a separate thing.
- [ ] Needs host libraries this box does not have (the tests skip): sodium
  AEGIS/IPCrypt/XOF/ML-KEM (libsodium >= 1.0.19/1.0.21; 9 tests); `setlocale(LC_CTYPE)`
  table selection in ext/ctype (lc_ctype_inheritance needs a de_DE locale);
  newer-libzip paths (seekable streams, torrentzip, zstd).
- [ ] No test covers (FEATURE_GAP "Missing"): http `ftp://` proxying; ext/zip callbacks
  when a stream closes the last reference.
- [x] New php-src tests (pin cb90f9a2377): `ext/fileinfo` gh25051 and hwpx_mime pass since
  `439e2d5b` (the 5.48 `sfnt-font` and `msooxml` entries in `php-fileinfo`'s overlay);
  checked 8 Dec, ext/fileinfo with no baseline entries.

## D. Housekeeping

- [ ] Update this file after each evidence run.
- [ ] CI: reuse what php-src's GitHub Actions do (reviewed 24 Nov in `modules/php-src/.github`
  at the pin: `workflows/test-suite.yml`, `actions/*`). Our CI so far is
  `.github/workflows/aarch64-linux.yml`. Worth taking, roughly in this order:
  - The variants of a test run (`actions/test-linux`): the suite again with
    `-d opcache.enable_cli=1`, and with `--repeat 2` (every test twice in one process: the
    per-request state; `php --repeat` and the runner's `--repeat` exist); run-tests.php's
    `-g FAIL,BORK,LEAK,XLEAK --offline --show-slow 1000 --set-timeout 120` and the
    environment `SKIP_IO_CAPTURE_TESTS=1 STACK_LIMIT_DEFAULTS_CHECK=1
    RUN_RESOURCE_HEAVY_TESTS=1`.
  - `OPCACHE_VARIATION`: the file cache primed, then used (after shared memory, and with
    `opcache.file_cache_only=1` both ways). The runner needs `--file-cache-prime` and
    `--file-cache-use` (run-tests.php sets `opcache.file_cache`, `opcache.record_warnings=1`,
    `opcache.jit=0`, `opcache.validate_timestamps=0` when using, and skips the opcache tests).
  - The host setup that turns on tests that skip here (`actions/apt-x64`, `setup-x64`):
    the `de_DE` locale (`language-pack-de`, `locale-gen de_DE`: ext/ctype
    lc_ctype_inheritance), MySQL 8.4 as a service (mysqli and pdo_mysql against MySQL as
    well as MariaDB), the Caddy server for HTTP tests (`actions/setup-caddy`), newer
    library versions on a newer image (libsodium >= 1.0.19 for AEGIS/ML-KEM).
  - The 32-bit job (`LINUX_X32`): the 32-bit-only tests that skip here, on an
    `i686-unknown-linux-gnu` build.
  - `COMMUNITY`: the test suites of real projects run on the built `php` (AMPHP, Laravel,
    ReactPHP, Revolt, Symfony, PHPUnit, ...: `git clone --depth 1`, `composer install
    --ignore-platform-req=php+`, `vendor/bin/phpunit`), and the Symfony demo with preloading.
  - `BENCHMARKING`: `benchmark/benchmark.php` counts instructions under valgrind for
    `Zend/bench.php` and two framework applications through `php-cgi` (50 warm-ups, 50 runs),
    and php-src keeps every commit's numbers in `php/benchmarking-data`: a C baseline per
    commit to compare `perf/bench` with.
  - Scheduling (`workflows/test.yml`, `.github/matrix.php`): a nightly run of every job;
    pull-request labels (`CI: All jobs`) select the heavy ones.
  - Later: sanitizer jobs (ours would be nightly Rust's address sanitizer over the FFI
    code), macOS, Alpine (musl) and FreeBSD builds, the stale-PR and labeler workflows.
    Not applicable: stub/arginfo verification (`verify-generated-files`), the
    bundled-library checks, Windows builds, the C unit tests, the self-hosted benchmark
    (`real-time-benchmark.yml`).
- [ ] CI, low priority (owner, 26 Nov): the x86-64 and AArch64 release jobs keep the binaries
  they built (`php`, `php-cgi`, `php-fpm`) as a downloadable artifact for 90 days
  (`actions/upload-artifact` with `retention-days: 90`, named by architecture and commit), so
  that a past day's build can be fetched and measured without building it again. The jobs keep
  only the PHPT reports (14 days) and the benchmark's profiles (30 days) so far.
- [ ] (8 Dec: `-T` now runs on one module startup, the VM reset between runs as FastCGI's
  workers do; an empty request went from ~1.8 ms to ~0.04 ms in a release build; C ~0.005 ms.) CI `BENCHMARKING` counts too much for us: C's `php-cgi -T <warmup>,<runs>` switches
  callgrind's counting off for start-up and the warm-up runs (`CALLGRIND_STOP_INSTRUMENTATION`,
  `CALLGRIND_ZERO_STATS`, `CALLGRIND_START_INSTRUMENTATION` in `sapi/cgi/cgi_main.c`); ours
  (`crates/php-cli/src/cgi/main.rs`) does not, so start-up and the 50 warm-up runs are in the
  total that `benchmark.php` divides by 50. Our figures are comparable with each other from
  run to run, but not with php-src's in `php/benchmarking-data` (they are about twice the
  request's cost). Issue the three client requests, or count the measured runs alone.
- Rules that stay: never push unless the owner asks (`git push davidbuzz master`); JIT
  knobs are `BUZZS_*` (`BUZZS_JIT=0` off, `BUZZS_JIT_DEBUG=1` reports, `BUZZS_JIT_HOT=<n>`
  compiles a loop after n back edges instead of 1,000); after a JIT change also run the
  PHPT set with `--env BUZZS_JIT_HOT=100` and with `--env BUZZS_JIT=0`; PHPT runs use
  `-j 3`.
