# Call frames and the call protocol: prototype measurements (issue #45, step 1)

Branch `perf/redesign-frames` on 70713cc0. aarch64, instruction counts
(`instructions:u`), JIT off for the micro-benchmarks
(`percall.sh ... mwbench/mc2.php`, loop subtracted), JIT on (the default)
for the applications. Binaries: release with line tables
(`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`); the baseline build of
70713cc0 measures the same as `php-rb39` (f 584 vs 583).

## Where a plain call goes (baseline, `f($i)`, body `return $x + 1`)

Per call, by ELF symbol (address-based count from callgrind
`--dump-instr=yes`; callgrind's own function names mislabel inlined code
here, so the counts were re-attributed through `nm`):

| Part | Instructions |
|---|---:|
| `run_tape`: core exit at `CallInit`, the `WHY_CALL` arm, a frame-loop round (`frames.last_mut`, reload, `tape.get`, `JitCtx::maybe_for_tape`, `St`), core re-entry; the same again at `Return` (`break`, `match ops.get(at)`, `flush`, plain test), plus the callee's `Add`/`Return` dispatch and the caller's assignment | 220 |
| `calls::call_plain` (plan lookup, guards, two passes over the arguments, frame readying, field stores) | 201 |
| `Vm::return_plain::<false>` (tests, result move, `release_plain`, pop) | 163 |
| **total** | **584** (C 8.5: 132) |

By kind: loads 144, branches 137, compares 56, moves 59, arithmetic 69,
spills 46, stores 34, prologue/epilogue saves 27. No single step is
large: the cost is ~12 steps of 15-40 instructions each.

Inside `call_plain`, the second argument pass (`plan_arg` returning
`Option<Value>`, then `CvSlot::replace` and the drop test of the old
value) was ~50 of the 201, mostly moves of the `Option<Value>` through the
stack.

## Approaches tried

| Variant | f | g | alt (f+g) | empty loop | Laravel unit | MW Api |
|---|---:|---:|---:|---:|---:|---:|
| baseline 70713cc0 | 584 | 629 | 1,485 | 45 | 133.35G | 271.52G |
| P1: call and return made inside `run_core` (new arms in the core loop, `St` reassigned, callee/caller tape taken up there) | 618 | 660 | 1,551 | 49 | | |
| P2: P1 with `call_plain`/`return_plain` inlined into the core's helpers | 587 | 626 | 1,486 | 49 | | |
| P3: P2 + lean argument pass | 559 | 569 | 1,409 | 50 | | |
| P4: P3 + callee entry cached in the plan | 546 | 557 | 1,379 | 49 | | |
| P5: P4 + return type check reads the scopes lazily | 540 | 553 | 1,370 | 49 | **138.13G (+3.6%)** | **280.01G (+3.1%)** |
| A1: frame switch in `run_tape`'s inner loop (core untouched) + lean argument pass + lazy scopes | 514 | 530 | 1,316 | 45 | 132.21G (-0.86%) | 268.51G (-1.11%) |
| **A2 (committed): A1, and a return the loop declined still gets the base-frame attempt after it** | **512** | **528** | **1,316** | **46** | **131.87G (-1.11%)** | **268.20G (-1.22%)** |

Methods and static calls with A2 (JIT off; baseline in brackets): `$this->m()`
684 (757), `$o->m()` 705 (778), `self::s()` 627 (700), `O::s()` 570 (644).

(Apps: each binary measured twice, alternating with the baseline; the
readings of each binary agree to 0.02%. PHPT on Zend/tests, tests/lang,
tests/classes, ext/standard general_functions + array, ext/spl,
ext/reflection: 0 of 8,888 results changed.)

### P1-P5: the call inside the core loop (rejected)

`run_core` got an extra parameter (`CoreEnv`: VM, base, whether a call is
being prepared) and two arms: a `CallInit` with a plan made the call
through an out-of-line `core_call` and continued in the callee with the
`St` and instruction pointer it returned; the `Exit` of an `Op::Return`
(marked in its `k`) did the same through `core_return`. Exits of the core
after such a switch were handed to `run_tape` as a pending stop, handled
once the new frame's locals were looked up.

What it showed:

* The frame-loop round trips really are ~125 per call: `run_tape` went
  from 220 to 95 per call.
* But the out-of-line helpers cost what they saved (76 + 82 per call in
  P1: prologues, the frame and tape looked up again, `Core` returned
  through memory).
* Worst: the empty loop went from 45 to 49 instructions per iteration
  in every variant. Adding a parameter and making `st` loop-carried
  changed `run_core`'s register allocation, and that tax on every tape
  instruction cost the applications 3-4%. This is the trap
  `perf-call-path-experiments` describes (code added near `run_core`
  slows every instruction), now measured: +4 per loop iteration costs
  more than -45 per call gives back.

### A: switch frames in `run_tape`'s inner loop (kept)

`run_core` stays as it was. In `run_tape`'s inner loop, after a planned
call (`call_plain`) and after a plain return (`return_plain::<false>`),
the new current frame's op array, tape and resume instruction are looked
up (`take_up`: safe point due? tape decoded and without live JIT tables?
frame `usable`?) and the loop goes on with `c`, `ops`, `lits`, `tbase`,
`fp` and `p` replaced (`continue`), instead of a round through the outer
`'frames` loop. A JIT-hooked tape (`jctx` is `Some`) on either side keeps
the old path. A return the inner loop declines is not tried again after
the loop.

Combined with:

* the lean argument pass in `call_planned`: each argument written into
  the (released, undefined) compiled variable with `ptr::write`, read by
  kind in one match, without `Option<Value>` round trips (f -25, g -60);
* `return_plain`'s return-type closure capturing the scopes by reference
  (read only for a declared type).

Covered: every call a plan makes (functions, methods, static calls), every
return of a plain frame to a caller above the run's base, on tapes the
JIT does not hook. Not covered: calls made through `run_call` (prepared,
unplanned), builtins, the base frame of a nested execution, JIT-hooked
tapes (those take the old path).

## What remains of the 512, and what the next step must remove

After A2, per call of `f` (callgrind, by symbol): `run_tape` 184 (was
220; ~25 of it is the callee's `Add` and `Return` dispatch and the
caller's assignment), `call_plain` 175 (was 201), `return_plain` 154 (was
163). On the alternating ruler (`f` then `g`, per pair): `call_plain`
442, `run_tape` 360, `return_plain` 303, `ready_frame_slow` 211.

The plain call is still ~4x C. With the frame switch done, the remaining
cost is in the frame itself:

1. **Readying a pooled frame for a changed callee** (alt ruler: 1,316 for
   two calls vs 514 + 530 = 1,044 alone: ~135 per call). The frames are
   pooled per depth; 83% of planned calls in the apps find the pooled
   frame last used by another function: four `Vec` fits, three `Rc`
   exchanges (`func`, `ufunc`, `code` all hold the same function), the
   variable store's names. A contiguous VM-stack frame sized from the op
   array (php-src's `zend_vm_stack_push_call_frame`) has none of this.
2. **Field resets at release** (~15 stores in `release_plain`) for fields
   every entry writes again: write on entry, not on exit.
3. **The temporaries loop at return** (~25): php-src frees no TMP at
   return because every TMP is consumed by its user; ours can hold
   values.
4. **Twelve layers of `Option`/bounds tests** on `Vec` slots: with slots
   at fixed offsets after a frame header, the checks become offsets.
5. **Prologues** of `call_plain` and `return_plain` (~32): they are
   out of line because inlining them into `run_tape` spilled the
   loop's registers (measured before, `call-plans-design`).

## Recommendation

* Keep approach A (commit on this branch): it is the
  `ZEND_VM_ENTER`/`ZEND_VM_LEAVE` part of the protocol, it moves both
  apps by 1.1-1.2%, and it does not touch `run_core`. It is ready for
  review as it is (tests, clippy on the changed lines and PHPT pass);
  the JIT-on micro battery (x86 acceptance) was not run on this box.
* Never add state or arms to `run_core` for calls: the 4-instruction
  loop tax outweighs any per-call saving at application call densities.
* The next step that can reach the issue's exit criterion (≤ 200) is the
  frame layout, not the protocol: a contiguous slot block per call on a
  VM stack (header with raw `*const UserFunction`/op array pointers kept
  alive by the function table or the closure the frame holds, CVs and
  TMPs at fixed offsets), so that readying is a pointer bump and the
  `St` of the callee is `frame + const`. Items 1-4 above go away together;
  measured separately (cold state behind a pointer, lazy vars, this
  prototype's lean loop) each moves the ruler by 5-25 only.

## Step 2: the frame layout, prototyped as a light frame (28 Nov 2026)

Base a5887085, release builds in this worktree's target dir (`php-b2`:
f 513, g 529, alt 1,315, `$this->m()` 685, `$o->m()` 705, `self::s()` 627;
Laravel unit 131.58G, MW Api 266.87G).

### What was built

A partial switch is possible for one class of calls only: a callee whose
tape, from its first op to its returns, has nothing but instructions that
need neither the `Frame` nor the VM (`leaf_safe`: the numeric core rows,
jumps, `Return`). For those, a planned function call (`calls::light_call`)
puts the callee's compiled variables and temporaries at fixed offsets of
one preallocated slot block (`Vm::light_slots`, 64 slots), copies the
arguments there, stores the caller's resume point and nothing else: no
pooled frame is readied, no `Frame` field written, no `Rc` touched, no
frame pushed. `light_run` runs the callee's tape on that block with its own
copy of `run_core`, and its `Return` (`calls::light_return`) moves the
value to the caller's slot and forgets the scalars. Anything else the
callee stops at (an overflowing `+`, a poll, an undefined variable, a
value whose release could run user code) turns the light frame into the
real frame it stands for (`calls::light_materialize`) and the normal path
goes on from that op. Methods, closures, typed or defaulted parameters
and declared return types are not covered (they need `$this`, the scopes
or the frame's handles, i.e. the `Frame` itself).

The full diff is `perf/light-frame-prototype.diff` (the variant that
measured best on the apps, L6; not committed as code).

### Numbers

| Variant | f | g | alt | empty loop | methods | Laravel unit | MW Api |
|---|---:|---:|---:|---:|---:|---:|---:|
| baseline a5887085 | 513 | 529 | 1,315 | 46 | 685 / 705 / 627 | 131.58G | 266.87G |
| L1/L3: light frame run by `run_tape`'s own core (state checked at each core stop) | 454 | 483 | 967 | 51 | | 135.60G (+3.0%) | 275.33G (+3.2%) |
| L4: light frame on its own core (`light_run`), one test in `run_tape` | 416 | 449 | 893 | 46 | | 133.30G (+1.3%) | 270.74G (+1.5%) |
| L5: L4, the "may be a leaf" test inline | 419 | 453 | 899 | 45 | 706 / 726 / – | 132.19G (+0.46%) | 268.07G (+0.44%) |
| L6: `run_tape` untouched, the light run inside `call_plain` | 491 | 524 | 1,042 | 45 | 688 / 708 / 632 | 131.65G (+0.05%) | 267.06G (+0.07%) |

(Output of a battery of leaf, overflow, string/array/object-returning and
undefined-variable cases is identical to the baseline and to C 8.5, JIT
on and off.)

Per call of `f` in L4 (callgrind by symbol): `light_call` 133,
`light_return` 113 (+14 drop glue), `light_run` 98 (its prologue, the
`St`, the callee's own `Add` and dispatch, ~25 of it), `run_tape` 48.

### What this shows

* **The layout is worth it where it applies.** With no frame to ready or
  release, the alternating ruler drops by a third (1,315 -> 893): the
  ~105 per call of readying a pooled frame for another function and the
  ~15 field resets are gone, as predicted. `f` drops by a fifth
  (513 -> 416) even though `light_call`/`light_return` are still written
  as generic, checked Rust; straight-line versions should bring a leaf
  call to ~250.
* **It does not reach the apps as a side path.** Leaf functions are rare
  in Laravel and MediaWiki (their calls are methods reading properties),
  so the light path cannot win there, and every attempt to test for it
  costs the calls that are not leaves: 1.3% with an out-of-line test in
  `run_tape`, 0.45% with an inline one (~20 instructions per method call
  of register shuffling in `run_tape`, as before: the loop is fragile
  under any change), ~0.05% with the test moved into `call_plain`.
* **Core-loop changes are taxed again.** Running the light frame on
  `run_tape`'s core (L1-L3) changed its register allocation: the empty
  loop went 46 -> 51 and the apps lost 3%. Giving the light frame a core
  of its own (a second instance of the `run_core` loop in `light_run`)
  removed the tax entirely. That is the useful technique for any further
  fast path: run it on its own copy of the core, never add state to
  `run_tape`'s.

### Recommendation

The light frame stays a prototype (no app gain). The layout itself should
be done for real, for every user frame, because the cost it removes
(readying, releasing, `Rc` traffic, `Option`/bounds checks per slot) is
exactly the cost of the calls apps make, methods included. As a side
path it can only ever cover leaves.

What the full change takes (estimate):

1. A VM stack of slot blocks: frame header (raw `*const UserFunction`,
   op array, `$this`, scope, called class as handles owned by the frame,
   flags word, `ip`, return target, argument count, cold pointer) plus
   CVs and TMPs at fixed offsets; frames addressed by index or pointer;
   the pool and `ready_*`/`release_*`/`reinit_*` functions removed.
2. `Frame` users: `.cvs`/`.tmps` are touched at ~740 sites in 38 files,
   `vm.frames` at ~320, `Frame` named ~830 times (backtraces, reflection,
   `func_get_args`, `compact`/`extract`, symbol-table attach,
   generators/fibers, the GC's frame scan, exceptions, the JIT's slot
   bases). Most become accessor calls on a frame view; the symbol table,
   generators (frames moved into `GenData`) and fibers (own stacks) need
   real design.
3. Builtin frames on the same stack (header only), the call protocol
   (`call_plain`, `enter`, `push_*_from_native`) and returns rewritten
   against it; the light frame's `light_run` technique for the hot path.

That is several weeks for one person, done in stages behind the existing
API (first a `FrameView` accessor layer over today's `Frame`, then the
storage swap), with the PHPT dirs and both apps measured at each stage.

## Frame migration, stage 1: the slot accessor layer (28 Nov 2026)

Base 2b46fe36. The migration to one contiguous slot block per call starts
with an accessor layer, so that the storage swap changes one module.

### The API (`crates/php-vm/src/vm.rs`)

`Frame` no longer has `cvs` and `tmps` fields. It has `slots: FrameSlots`,
whose two vectors are private to `vm.rs`:

| Accessor | Gives |
|---|---|
| `f.slots.cvs()` / `f.slots.cvs_mut()` | `&[CvSlot]` / `&mut [CvSlot]` |
| `f.slots.tmps()` / `f.slots.tmps_mut()` | `&[Value]` / `&mut [Value]` |
| `f.slots.split_mut()` | `(&mut [CvSlot], &mut [Value])`: one op reads one kind and writes the other |
| storage, `vm.rs` only | `from_vecs`, `fit_cvs`/`fit_tmps` (readying), `cut_*`, `clear_*_buffer`, `shrink_released_*` (pool release) |
| `tmps_storage_mut()` | `#[doc(hidden)]`, only for the frame-pool tests (capacity checks) |

Why a field of its own rather than methods on `Frame`: a borrow of
`f.slots` leaves `f.code`, `f.this`, `f.iters`, ... free, just as the two
vector fields did. With accessors on `Frame`, a slot borrow would lock the
whole frame, and about 30 functions that hold a literal or `$this` while
writing a slot would need restructuring. Only four functions in the whole
crate held a variable and a temporary at once; they now use `split_mut`.

Everything returns slices, so the accessors compile to the same loads as
before. Measured against a release build of 2b46fe36 (JIT off per call;
apps JIT on, each measured twice alternating):

| | baseline 2b46fe36 | step 1 (6e823433) | step 2 (01cb0b89) |
|---|---:|---:|---:|
| f | 514 | 512 | 513 |
| alt (f+g) | 1,317 | 1,315 | 1,316 |
| `$this->m()` / `$o->m()` / `self::s()` | 684 / 705 / 628 | 686 / 706 / 628 | 685 / 706 / 627 |
| empty loop | 45-46 | 45-46 | 45-46 |
| Laravel unit | 131.486-131.488G | 131.490G (+0.003%) | 131.482G (-0.004%) |
| MW Api | 266.874-266.898G | 266.871-266.888G (noise) | 266.859-266.898G (noise) |

PHPT on the 17 directories: 0 of 12,636 results changed against the
baseline binary. `cargo test -p php-vm`: only the known float-math
failure. No clippy warning on a changed line.

### What is migrated and what is not

* All ~540 slot accesses outside `vm.rs`, in 30 files (the tape and its
  families, `exec.rs`/`hot.rs`/spec helpers, `call.rs`, `place.rs`, the
  generators, closures, reflection, the GC's frame scan, the JIT's
  frame-reading helpers, `php-ext-stdarr`'s symbol table, the tests), are
  migrated. The compiler enforces it: the vectors are private.
* Inside `vm.rs`, every slot read and write goes through the accessors,
  including the symbol-table attach and sync, the frame build from a
  symbol table and the release loops. The only code that touches the
  vectors is `FrameSlots`' own methods (the sizing and pool operations
  above) and `vm.rs`'s unit tests.
* Not behind the layer yet: the *sizing policy*. `FrameStack`'s pool
  (`push_in_place`, `reinit_*`, `ready_released_for`, `clear_for_reuse`,
  `release_*`, `drop_pool`) still decides when a frame's slots are
  resized, kept or given back, by calling the `FrameSlots` methods.
  Stage 2 replaces that policy, not just the storage.

### How the stage-2 storage swap plugs in

`FrameSlots` becomes `{ base: *mut Slot, ncv: u32, ntmp: u32 }` (or a
block index), pointing into the VM stack, a `Vec<MaybeUninit<Slot>>`
grown in chunks that never move (php-src's `zend_vm_stack` pages). The
accessors build their slices from it. Pushing a call means bumping the
stack top by `ncv + ntmp` slots and initialising them (CVs undefined,
TMPs null). Popping means releasing the counted values and lowering the
top; nothing is kept for the next call, so the pool's readying and release
functions mostly go away. The hard parts:

1. **Symbol table attach** (`attach_symbol_table`, sync, `extract`,
   `$$x`, `get_defined_vars`): it maps CV slots into a `VarStore`. It
   already works on `cvs_mut()` slices, so it is unaffected as long as a
   frame's slot block does not move while attached. It does not: blocks
   only move with their frame.
2. **Generators**: a generator's frame lives in `GenData` as a
   `Box<Frame>` and is swapped onto the stack at each resume
   (`push_boxed`/`pop_boxed`). Its slots cannot live on the shared stack
   between resumes. A generator's `FrameSlots` must own a heap block (a
   second variant, or a block allocated off-stack at creation), and
   `push_boxed` pushes only the header. This is also step 2 of the issue
   ("generators keep their frame in place").
3. **Fibers**: a fiber's frames are moved off the shared stack on
   suspension (`split_off`/`drain`/`extend` in `fiber.rs`). Slot pointers
   into the VM stack would dangle. Each fiber needs its own VM stack
   segment (php-src gives every fiber its own `zend_vm_stack`), so the
   stack must be per execution context, not per `Vm`.
4. **GC frame scan** (`gc/traverse.rs`, `gc/collect.rs`, `gc::cvs_released`):
   it reads slices through the accessors and keeps working unchanged. Only
   frames saved by fibers and generators need their blocks visited, as
   today.
5. **JIT slot bases**: the tape core and the traces take raw `cvs`/`tmps`
   base pointers (`St`, the trace ABI `f(st.cvs, st.tmps, frame)`). Those
   become `base` and `base + ncv`, the same ABI. A trace that calls a
   function (not done today) would have to reload them after the stack
   grows, unless chunks never move, which is why the stack must be
   chunked.
6. **Frame headers**: `Frame` itself (≈280 bytes, ~30 fields) stays in
   `FrameStack.vec` in stage 2. Moving the header into the block, with
   raw function and op-array pointers and a flags word, is a separate
   stage 3. It touches the ~320 `vm.frames` uses (backtraces, reflection,
   `func_get_args`, exceptions), which should first get their own
   accessor layer (`FrameStack` already hides most of it behind
   `last`/`get`/`iter`).

Effort: stage 2 (slots on a chunked VM stack, generators owning blocks,
per-fiber stack segments) is about one to two weeks. Stage 3 (headers in
the block, protocol rewrite, the light-frame core technique on the hot
path) is several more.

### The frame stack behind its own layer (stage 1, part 2)

Base f2265649. The ~320 direct `vm.frames` uses now go through
`FrameStack` methods only; its storage (`vec`, `live`) is private to
`vm.rs`, and it no longer derefs to `[Frame]`.

| Accessor | For |
|---|---|
| `len()`, `is_empty()`, `last()`/`last_mut()`, `first()`/`first_mut()`, `get(i)`/`get_mut(i)`, `stack[i]` (`Index<usize>`) | the live frames, by depth |
| `iter()` / `iter_mut()` → `FrameIter` / `FrameIterMut` | walks (backtraces, the GC's frame scan, `debug_backtrace`, the symbol-table sync); newtypes over the slice iterators, double-ended and exact-size, so callers never see a slice. An `impl Iterator` return was tried first: the borrow it holds lasts to the end of scope (it might have a destructor), which broke two extensions' code. |
| `both_mut(i)` / `both(i)` | frames `i-1` and `i`, both present: a call's caller and the released frame it readies, a return's caller and callee |
| `pair_mut(i)` | the same as two options (three call sites that use one side alone) |
| `pooled(i)`, `pooled_mut(i)`, `pooled_at(i)`, `pooled_at_mut(i)` | a frame live or released (the pool slot a call is readied in) |
| `enter_pooled(live)`, `leave_released()` | the readied frame becomes the top; the released top leaves the live frames |
| `split_pooled_mut(i)` | the planned call and the plain return only: `both_mut`'s pair left an unfolded null test there (+2 to +6 per call, the register-allocation lottery), so those two keep the raw split |
| `push`, `pop`, `truncate`, `push_in_place`, `push_builtin`, `ensure_pooled`, `release_*`, `pop_cleared_top`, `push_boxed`/`pop_boxed`, `drop_pool` | as before (they were already methods) |

Not behind the layer: whole-stack moves. Fibers (`fiber.rs`: `insert`,
`splice`, `drain`, `split_off`, `extend`) and the reflection call that
runs code under a borrowed stack (`reflection/misc.rs`: `split_off`,
`drain`, `From<Vec<Frame>>`) move `Frame` values in and out of
`Vec<Frame>`s. Moving the headers onto a VM stack makes those moves of
stack segments; they are the fiber design question listed above.

Measured (release build of f2265649 as baseline, JIT off per call, apps
JIT on, each twice alternating):

| | baseline f2265649 | part 1 (`vec`/`live` private) | part 2 (no `Deref`) |
|---|---:|---:|---:|
| f / alt | 513 / 1,316 | 513 / 1,317 | 513 / 1,317 |
| `$this->m()` / `$o->m()` / `self::s()` | 685 / 706 / 628 | 685 / 706 / 628 | 684 / 705 / 628 |
| empty loop | 45-46 | 45-46 | 45-46 |
| Laravel unit | 131.479-131.480G | 131.425G (-0.04%) | 131.425G (-0.04%) |
| MW Api | 266.57-266.88G | 266.77G (-0.04%) | 266.42-266.46G (-0.06%) |

(The MediaWiki baseline moved from 266.85G to 266.57G between the two
rounds: the box's disk filled up in between. Each column is compared with
the baseline readings alternating with it.)

PHPT on the 17 directories: 0 of 12,636 results changed against the
baseline binary. `cargo test -p php-vm`: only the known float-math
failure. `cargo test --workspace --no-run` builds; it was run without
debug info (`CARGO_PROFILE_DEV_DEBUG=0`), because with it the test
binaries of the whole workspace are ~60G and filled the disk once. No
clippy warning on a changed line.

## Stage 2a: generators keep their frame in place (28 Nov 2026)

Base 875797cb. Each frame on `FrameStack` is now in a heap block of its
own (`vec: Vec<Box<Frame>>`), which never moves while the frame lives, as
php-src's generator `execute_data` stays in its own allocation. A
generator's frame stays in the generator's box. Resuming it swaps that box
with the pool's released frame at that depth (`push_boxed`), and `yield`
swaps them back (`pop_boxed`): two pointers move, not two 280-byte frames.
The generator's return now also puts the pool frame back
(`generator::take_spare`), instead of dropping it and growing the pool at
the next call there. Creation, frames lent for a `yield from` chain or an
exception made inside the generator, and the destructor's hidden frame
move the box too (`push_box`/`pop_box`). Fibers' stashed frames are
`Vec<Box<Frame>>` as well (`split_off`, `drain`, `splice`, `extend` move
pointers).

This is not the "generator's slots in a heap block of its own" variant.
Slots are still the frame's own vectors, and in stage 2b only plain
frames' slots move to the VM stack. The header was the expensive part,
because it is what was swapped.

Measured (release, JIT off per iteration, apps JIT on; `rd/gen.php`:
`gen` = `foreach` over a 3-`yield` generator, `genk` = with keys and a
local `foreach`, `from` = `yield 0; yield from gen()`, `send` = one
`send()`, `fiber` = one `resume()`/`suspend()`, `deep` = one `next()`
from 20 frames down):

| | 875797cb | stage 2a | |
|---|---:|---:|---:|
| gen / genk / from | 15,317 / 14,993 / 37,699 | 13,695 / 13,684 / 32,864 | -10.6% / -8.7% / -12.8% |
| send / fiber / deep | 3,597 / 29,384 / 2,948 | 3,243 / 26,722 / 2,594 | -9.8% / -9.1% / -12.0% |
| f / alt | 513-514 / 1,316-1,317 | 519-520 / 1,326 | +6 / +10 |
| `$this->m()` / `$o->m()` / `self::s()` | 685 / 707 / 628 | 693-694 / 714-716 / 637-638 | +9 / +8 / +10 |
| empty loop | 45 | 45-46 | |
| Laravel unit | 131.425-131.428G | 131.186-131.188G | -0.18% |
| MW Api | 266.56-266.58G | 265.47-265.53G | -0.40% |

The apps were measured three times against the base, each time
alternating with it. Two rounds were on the build without fibers' boxed
stashes, and one on the build with them. Those builds also passed the two
frames of the planned call and the plain return to an inner function,
which was dropped afterwards (see below). The final build's per-call
counts equal theirs to within one instruction.

**The cost is on every call.** The planned call and the plain return now
reach the caller's and the callee's frames through two pointers, not at
one base and `+280`. The compiler can no longer address both from one
register, so the callee's pointer is spilled (`call_plain` +5,
`return_plain` +2, from callgrind and the annotated assembly). Reading
each box once (`.map(|f| &mut **f)` at the split) is needed: without it
the counts were f 529 and alt 1,351. Passing the two frames to an inner
function as `noalias` arguments was tried and changed nothing, so it was
not kept. Both apps still come out ahead: in them, generator resumes are
frequent enough to outweigh 5 to 10 instructions per call.

Alternative measured and dropped: keeping `Vec<Frame>` and making the
swap cheaper (three `memcpy`s through a stack buffer instead of
`mem::swap`'s word-at-a-time exchange, which costs ~235 instructions for
a frame, plus the pool frame put back at the return). gen 15,318 ->
15,195 (-0.8%), with the ruler unchanged. The swaps were not the
expensive part. The memcpys, the pool's growth and the frame drops
around them were, and only moving pointers removes them.

Where 2b plugs in: with frames that never move, a plain frame's slot
block on the chunked VM stack can be addressed from the frame (or the
frame put in the block's head, stage 3) without any of the pool's
readying. The per-call cost above is the first thing stage 2b's protocol
should take back: the planned call's own view of the stack (one base
pointer for the caller's and the callee's blocks) is what the inline
layout had.

## Stage 2b, revised: cheaper readying instead of a slot stack (28 Nov 2026)

Base 63344f3f (2a integrated). The chunked slot stack for plain frames
was prototyped and dropped (branch `proto/slot-stack`, 18a42e81). It had
f 520 -> 574 and alt 1,326 -> 1,379. Today's pool already makes a call
of the same function nearly free: its released frame keeps its slots
sized and cleared. A stack makes every call pay for the bump,
initialising the block and lowering it again. It also does not bring
back one base for the caller's and callee's headers. The stack belongs
in stage 3, with the headers in the same block.

What was done instead:

1. **High-water slot vectors** (4b7a4184). `FrameSlots` is a view (pointer
   and length) of the first `ncv`/`ntmp` elements of its vectors. The
   elements past it are released slots kept for a later call that needs
   more. Fitting a released frame to another function is a length store
   (`fit_tmps`/`fit_cvs`); growing past the mark is out of line.
2. **The changed-callee readying out of line of its own** (33fe9d40):
   `ready_frame_slow` keeps only `ready_released_for`, and the rest moves
   to `ready_frame_cold`, so its prologue saves fewer registers.
   `forget_released` cuts with one length store.

Measured (release, JIT off per iteration, apps JIT on, two rounds
alternating with the base):

| | 63344f3f | 4b7a4184 | 33fe9d40 |
|---|---:|---:|---:|
| f / alt | 519 / 1,327 | 516 / 1,287 | 516 / 1,282 |
| `$this->m()` / `$o->m()` / `self::s()` | 696 / 716 / 639 | 688 / 708 / 633 | 686 / 707 / 633 |
| gen / send / fiber | 13,696 / 3,244 / 26,723 | | 13,695 / 3,235 / 27,029 |
| Laravel unit | 130.763-130.764G | | 129.822-129.823G (-0.72%) |
| MW Api | 264.78-264.82G | | 263.16-263.17G (-0.62%) |

PHPT on the 17 directories: 0 of 12,636 results changed against the base
binary.

Tried and dropped:

- **Passing `run_tape`'s current-frame pointer** to `call_plain` and
  `return_plain` (the caller's or the returning frame not looked up
  again). f went 516 -> 518 and `$this->m()` 686 -> 695: the extra
  argument cost more in register allocation than the lookup.
- **Release-time resets of the fields every planned entry rewrites**
  (`ip`, `ret`, `caller_strict`, `direct_argc`, `direct`, `plain`). Not
  done: the generic and builtin readying paths (`push_in_place`,
  `push_builtin`, `ready_frame`) rely on them being reset (a stale
  `direct_argc` alone changes `func_num_args()` and backtraces). Moving
  the resets there moves the stores to the builtin call, which apps make
  more often.

f stays 3 above the goal of 513. What is left there is the 2a two-pointer
cost, which only one base for both headers (stage 3) removes. The `Rc`
traffic for `code`/`ufunc`/`func` (three exchanges per changed callee,
~20 instructions) is still there. Removing it means deriving `ufunc` from
`func` (59 uses) or a frame header with raw function pointers (stage 3).
The fiber micro is 1.1% worse (not looked into; `FrameSlots`, and so
every frame, grew by two pointers and two lengths, 24 bytes).

## Stage 3: the plan (headers and slots in one block)

Goal: one block per call, `[header | compiled variables | temporaries]`,
reached from a single base pointer. The header holds raw handles (the
function, its op array) owned through one counted reference, and the
caller and callee of a planned call or a plain return are addressed from
the same base. The end state is the light-frame prototype's numbers for
every call (L4: f 416, alt 893; the straight-line estimate is ~250 per
leaf call), not only for leaves. Each sub-step below is measurable alone
on the ruler (f / alt / the three method calls) and the two apps. Every
one keeps today's API: `Frame` fields that move become accessors first.

| Step | What | Expected per call |
|---|---|---|
| 3.1 | **One function handle.** `ufunc` stops being a field and is derived from `func` (`Frame::ufunc()`, `Func::User`). It was always the same `Rc` (every writer sets both), so a changed callee's readying makes one `Rc` exchange less, and the generic user call one clone and drop less. | alt −5 to −10 per pair; f ±1 (the accessor tests the variant) |
| 3.2 | **The op array borrowed from the function.** `code` becomes a handle that borrows `uf.code` in a user frame (raw pointer, valid while `func` holds the function) and owns an `Rc` only for main, include, eval and builtin frames. The readying of a changed callee makes no `Rc` exchange for it. Every write of `func` updates `code` with it (one setter). | alt −10 to −15 per pair |
| 3.3 | **Headers in a depth-indexed arena.** The pooled frames live in chunks of frames that never move (64 a chunk), one per depth, and the live frames are reached through a pointer array (a generator's or a suspended fiber's frame overrides its depth's pointer, as `push_boxed` does today). The planned call and the plain return find the callee at arena slot `live`, and the caller one frame below it when the pointer array says so (one test), so both are addressed from one base. | f −4 to −7 (2a's two-pointer cost back), methods likewise |
| 3.4 | **Slots in the arena slot.** Each arena slot carries an inline area for a few compiled variables and temporaries (spilled to today's high-water vectors when a function needs more). `St` (the tape core's slot bases) becomes the frame pointer plus constants for most calls, and the view's loads and bounds tests go. | −5 to −10 (view loads, `Option`/bounds tests per slot) |
| 3.5 | **The VM stack proper.** Variable-size blocks `[header | cvs | tmps]` are bump-allocated on chunked pages (`zend_vm_stack`), and the pool and its readying and release states are removed: CVs are initialised on push, as `i_init_func_execute_data` does. A generator's block is on the heap (it outlives the call), and each fiber has its own stack segment. The light frame's own-core technique (`light_run`) is applied to the hot path. This step makes the per-call init cheaper than the pool's readying, which the 2b prototype showed it was not with separate headers. | toward f ~420 (L4), alt ~900 |
| 3.6 | **Variadic declarations take the planned call** (independent of the above). A plan for `function v(...$a)` collects the extra arguments into the variadic array at the call, so the frame is plain and returns through `return_plain` instead of being materialised and leaving through `return_simple`. | a 3-argument variadic call ~3,200 → ~900 |

**3.1, done.** Base 50e92558; release builds, JIT off per iteration, apps
JIT on, two rounds alternating with the base:

| | 50e92558 | 3.1 |
|---|---:|---:|
| f / alt | 516 / 1,283 | 514 / 1,257 |
| `$this->m()` / `$o->m()` / `self::s()` | 687 / 708 / 632 | 687 / 709 / 634 |
| gen / send / fiber | 13,696 / 3,236 / 27,030 | 13,705 / 3,238 / 26,935 |
| Laravel unit | 129.722G | 129.550-129.551G (-0.13%) |
| MW Api | 263.18G | 262.69-262.77G (-0.17%) |

Deriving `ufunc` on every read (a test of `func`'s variant) first cost the
method calls +8 (`call_plain` +5, `return_plain` +2). An uncounted copy of
the function's address (`ufn`), set by the only two writers of `func`
(`set_func`, `take_func`), serves the hot tests instead: the planned
call's "same function" test and the plain return's declared type. PHPT on
the 17 directories plus ext/intl (the change reaches php-ext-intl's and
php-ext-simplexml's reads): 0 of 13,232 results changed.

**3.2, done** (def20ea6). `Frame::code` is a `CodeHandle`, an
`Rc<OpArray>` the frame may hold uncounted. The readying of a released
frame for another function (`borrow_user_code`) takes the new function's
code as a bitwise copy of the function's own handle, never dropped.
Every other change of `func` (`set_func`, `take_func`) first makes a
borrowed code owned, so it never outlives its function. `CodeHandle` is
not `Clone`: `.clone()` gives a counted `Rc`. Measured against 3.1 (same
method):

| | 3.1 | 3.2 |
|---|---:|---:|
| f / alt | 514 / 1,257 | 511 / 1,240 |
| `$this->m()` / `$o->m()` / `self::s()` | 687 / 709 / 634 | 684 / 705 / 631 |
| gen / send / fiber | 13,705 / 3,238 / 26,935 | 13,708 / 3,247 / 27,049 |
| Laravel unit | 129.550G | 129.425G (-0.10%) |
| MW Api | 262.67-262.68G | 262.44G (-0.09%) |

PHPT (17 directories + ext/intl): 0 of 13,232 changed. Since 50e92558,
3.1 and 3.2 together: f 516 -> 511, alt 1,283 -> 1,240, Laravel -0.23%,
MW Api -0.28%.

Order: 3.1 and 3.2 are small and pay on the apps' changed-callee calls
(83% of planned calls). 3.3 and 3.4 are the layout. 3.5 is the large one,
done last, when the frame users all go through accessors. 3.6 can go at
any time.

## Stage 3.4/3.5: design of the VM stack (3.3 skipped)

3.3 (a depth-indexed arena of headers) was dropped before it was built.
It could win back at most ~4 per call: 2a's +7, less the adjacency test.
That needed per-entry slot tracking for generators, which take over a
depth, and for fibers, which drain the resumer's frames out of the middle
of the stack.

### Block layout

One block per call on a chunked VM stack (256 KiB pages, the
`slot_stack::SlotStack` of the 2b prototype, branch `proto/slot-stack`):

```
base -> [ Header (hot, ~64 bytes) | cvs: ncv x 16 bytes | tmps: ntmp x 16 bytes ]
```

The header holds what every call writes or every hot op reads:

* the caller's result target `ret: u32` and `ip`;
* `func: *const UserFunction` and `code: *const OpArray`, raw, kept alive
  by one counted handle (the 3.1/3.2 arrangement: the function's handle,
  the code borrowed; owned only for main, include and eval);
* `this: Option<Obj>`, plus `scope` and `called` (raw, the class table
  holds them);
* `argc: u32`, the flags (`ZEND_CALL_INFO`), and `prev: *mut Header`
  (`EX(prev_execute_data)`);
* `cold: *mut FrameCold` for the rest, allocated on first use: named
  arguments, the generator, a caught exception, `@` masks, the
  symbol-table mapping, iterators, finally states, pending calls, the
  extra-argument buffer, statics, the closure, builtin and magic names,
  and the variable store.

`St` (the tape core's slot bases) becomes `base + size_of::<Header>()`
and `+ 16 * ncv`, computed from the frame pointer instead of loaded.

### What lives where

| Frame | Where |
|---|---|
| user functions and methods (planned, prepared, generic) | a block on the VM stack |
| a generator's frame | a heap block of the same layout, made by `ZEND_GENERATOR_CREATE` (the call's block copied there once). Resuming links it in through `prev` and copies nothing |
| a fiber's frames | blocks on the fiber's own VM stack (php-src's `zend_fiber_vm_stack`). The frame chain is the `prev` list, so a fiber's frames never sit in the middle of another stack. The resumer's frames stay put, and the fiber prefix stash and fillers (`fiber_install_prefix`) go away |
| builtin frames (`push_builtin`) | a header-only block on the current stack |
| main, include, eval and const-expr frames | blocks with `code` owned. Main's slots are mapped to the global symbol table as today: `attach_symbol_table` already works on the slot slices |

### The FrameStack methods

| Today | Then |
|---|---|
| `len`, `is_empty`, `get(i)`, `stack[i]`, `iter`, `first`, `last` | a depth counter, and walks over `prev`. Index access becomes a walk; its users are cold (backtraces, the GC's frame scan, `func_get_args` of a caller), except `last`, which is the current-frame register |
| `push`, `push_in_place`, `push_builtin`, `ensure_pooled`, `enter_pooled` | `push_block(code)`: bump, then initialise the header |
| `pop`, `release_*`, `pop_cleared_top`, `leave_released`, `truncate`, `clear` | release slots and handles, then lower the top (`zend_vm_stack_free_call_frame`) |
| `push_boxed`/`pop_boxed`/`push_box`/`pop_box` | link or unlink a heap block |
| `drain`, `split_off`, `splice`, `insert`, `extend`, `into_vec`, `From` | gone: fibers switch stacks and chains instead of moving frames |
| `pooled*`, `both*`, `pair_mut`, `drop_pool` | gone with the pool |

### What the measured cuts show

* **A block per call costs more than today's pool** (2b prototype,
  branch `proto/slot-stack`: planned calls' slots on the stack,
  f 520 -> 574). Pushing a block pays a bump, the slot initialisation
  and the lower. The pool readies a frame for the same function with one
  test, and since 2b (high-water vectors) a changed callee with a few
  length stores.
* **Packing the frame's flags into one word gains nothing** (3.4a,
  branch `proto/flags-word`). All eleven booleans became one `u16`, the
  planned call's entry became one store, its release one
  read-modify-write, and its releasability test one mask. Measured:
  f 511 -> 511, alt 1,240 -> 1,244, methods ±1. The compiler had already
  merged the byte stores, so per-line profiles overstated what the flags
  cost.
* **Leaf calls without any `Frame`** (the light frame, L4) reach f 416,
  alt 893. That is the ceiling of a slim header for calls that need no
  frame state.

So the gain of 3.4/3.5 does not come from the layout or the flags. It
comes from not doing work per call at all: no handles to exchange, no
slot vectors, no released state to restore, the tape's `St` derived from
the frame pointer, and the callee's tape taken up without the
`take_up` reload. The light frame did exactly that for leaves.

### Estimate

Done fully, with the header at C's ~10 stores and the light frame's
own-core path for every user call, a plain call should land between L4's
416 and C's ~250, against today's 511. That is −20% to −50% per call.
Calls are a large part of the apps' instructions, but not most of them.
My rough expectation for the apps is −2% to −5%, unverified: no prototype
has covered non-leaf calls, because every frame user needs a `Frame` today.

Effort: the header view (the ~830 `Frame` uses through accessors that a
block header can serve) takes 3–4 days, before anything gets faster. The
stack itself (blocks, the `prev` chain, generator heap blocks, per-fiber
stacks, the pool removed, the reflection paths over suspended fibers,
the GC's frame scan) takes one to two weeks more. There is no small cut
that measures it: a mixed stack needs every frame consumer to accept both
kinds of frame, which is the header view itself.

### The header view, done (1 Dec 2026, branch `perf/frame-header-view`)

Every `Frame` field but `slots` is private, reached through accessors
(e8128998 iterators and finally states, 45e8294d the flags, 57da5b45
pending calls, closure and statics, ea2dbf61 the argument buffer,
1b9db3e4 the code, 744fa70b the rest). Where a user needs two fields at
once, a split accessor lends them apart (`slots_iters_mut`,
`calls_slots_code_mut`, `closure_slots_mut`, `slots_args_mut`,
`slots_code_mut`). `slots` stays a public field on purpose: `FrameSlots`
already hides its storage behind raw bases (`cvs()`, `tmps_mut()`,
`split_mut()`), so 3.4 repoints those bases into the block and its ~990
users do not change.

Every step measured neutral against its parent: laravel-routes and
kit-routes within 0.01%, MW Api +0.03% (layout), JIT-off per call
identical. One defect was caught by PHPT and fixed (d15e9cc3): turning a
bool field into a getter makes `std::mem::take(&mut f.flag())` take from
a temporary, which compiles. The converted flags were searched for that
pattern; ext/zend_test and ext/opcache are now part of the gate.

## Calls by name, class constants and call plans (29 Nov 2026)

Measured with the usual ruler: user-space instructions, two alternating
rounds of Laravel unit and MediaWiki Api, the per-call micro (JIT off),
PHPT on the 17 directories plus ext/intl.

### Landed

| Commit | What | Laravel unit | MW Api |
|---|---|---|---|
| iterator methods per class | SPL's `valid`/`current`/... looked up once per class (`Class::named_method`); the four shared entries of `call_method_by_name` thrashed (1,145,291 of 1,146,350 calls missed in ApiParseTest) | −0.03% | −0.13% |
| `get_declared_*` cache | `Versioned` class table and order; the lists reused while both are unchanged (PHPUnit asks after every file it loads) | −0.03% | −0.88% (both) |
| anonymous classes at compile time | `get_declared_classes()` order and `class_exists()` as php-src (a correctness fix) | −0.02% | −0.01% |
| `self::` constants substituted | `zend_try_ct_eval_class_const` for the class being compiled; ApiParseTest's class-constant ops −48% | −0.18% | −0.57% |
| class-constant hit copied in place | the cache hit without a guard, a `Weak::as_ptr` or an `Option<Value>` through the stack | −0.02% | −0.05% |

### The call/return pair against C (JIT off, per call)

| | ours | C 8.5 |
|---|---|---|
| `f($i)` | 513 | 132 |
| alt | 1,227 | 294 |
| `$this->m()` | 691 | 176 |
| `$o->m()` | 729 | 194 |
| `self::s()` | 633 | 210 |

`f()`: `call_plain` 221, `return_plain` 198, `run_tape` 95 (the call's
dispatch, the callee's ops, the caller's next op). The call and return
family is ~14% of Laravel unit and ~15% of MW Api; `run_call` (calls
without a plan) alone is 5.4% and 3.0%.

### Census: why a user call has no plan (MW Api / Laravel unit, calls)

`call_plain` succeeds 46.1M / 18.6M times and declines 3.5M / 1.4M; the
calls through `run_call` instead: 10.3M / 2.4M (plus `new`).

| Reason | MW Api | Laravel |
|---|---|---|
| the object's class calls another method than the plan's (decline) | 3.12M | 0.91M |
| a `FetchClassConst` between the call's start and its `Send` | 2.55M | 0.51M |
| no plan yet: the JIT has not settled the callee, or the method site never builds one | 1.38M | 0.68M |
| other ops between start and `Send` (`Rope`, `Coalesce`, `FetchObjProp`, `Bin`, `Cast`) | ~1.0M | ~0.2M |
| a `Send` of a place the plan cannot read | 0.51M | 0.01M |
| an argument undefined or a reference / a parameter type refusing it | 0.30M | 0.13M |

### Measured, waiting to land (perf/call-plans-3)

- Class-constant argument kind (`PLAN_CCONST`): a `FetchClassConst` into
  the temporary the next `Send` passes is read from its cache entry by
  the plan; a miss hands the call back. Laravel −0.13%, MW Api +0.005%
  (noise), PHPT 0 changed (measured on the previous base).
- Polymorphic method plans (`Plan::alts`): up to three further plans per
  method site, one per method, made from the site's method cache as
  objects of such classes come; tried out of line from the tape's call
  exit after `call_plain` declines, so that the planned call itself is
  unchanged (the first version, which branched inside `call_planned`,
  cost the plain call 8–10 instructions in register spills). The
  alternatives live in the plan, so `Tape::clear_plans` empties them.
  Ruler unchanged; the apps are not measured yet on the final version.

### Tried and dropped

- A plan site waiting for its callee's JIT fate looked at again only
  every 32 calls (it worked its plan out on every call): Laravel
  +0.035%, MW Api −0.03%. The extra cost is spread over unchanged code
  (an inlining shift in the one-unit LTO build), but it costs an app, so
  it stays out; it may ride along with a change that more than pays.
- Arguments of a planned call read without a bounds test each (one
  length test up front, `get_unchecked` after): Laravel +0.05%, MW Api
  +0.13%, `f()` +6. The compiler already folds the per-element tests;
  the up-front test and the re-derived slices cost more.
- Not built, from the line-level profile: a lazy release state (~8
  stores a call, but every consumer of a released frame would have to
  restore the header, and `caller_strict`, `direct`, `plain` are public
  fields with 170+ uses), a header template copied from the plan (the
  same fields regrouped), a result move specialised on the plan's
  `dst` (~2 compares). The census pools remove whole unplanned calls
  (hundreds of instructions each) and came first.

### Next

- Measure `PLAN_CCONST` and the polymorphic plans on perf/call-plans-3.
- Other ops between a call's start and its sends (`Rope`, `Coalesce`,
  `FetchObjProp`): ~1.0M MW calls.
- Method sites that never build a plan (`site_accessor != 1`), and the
  JIT wait, without a cost to Laravel.

Measured apart on fa471d70 (29 Nov, evening): the class-constant argument kind alone gives Laravel unit 122.200G → 122.022G (−0.15%) and MW Api 238.401G → 237.604G (−0.33%), and it landed. Together with the polymorphic method plans the pair gave Laravel +0.013% and MW Api −0.18%, so the polymorphic plans cost both apps. They wait on `poly3b` (3276f783): find the cost first.

## Stage 3.6 plan: fibers on their own frame stacks (2 Dec 2026)

Measured on `perf/statics-plain` (1cbd4226, x86, callgrind, JIT off):
`f2($x, $y)` 667 (C 169), `$o->m($x, $y)` 793 (C 221). Per call of `f2`:
`call_plain` ~260, `run_tape`'s share ~114, `return_plain` ~173, the
result store ~46. No source line of the three is above 9 instructions:
the trims left (kind-free argument copy, done in 1cbd4226: −18) are worth
a few each, as 3.4a found for the flags.

The block stack (3.4/3.5) cannot start while fibers move frames: today a
resumed fiber's frames are spliced into `vm.frames` at the index `base`
they started at (`fiber_switch_in`), with filler frames or a stash of the
resumer's frames (`fiber_install_prefix`) so that indices line up, and
`ReflectionFiber` splits and re-joins the vector (`reflection/misc.rs`).
A block stack has no middle to splice into. So this stage comes first:

1. **A fiber owns a `FrameStack`.** Resuming swaps it in as `vm.frames`
   (`std::mem::swap`, nothing moved) and keeps the resumer's stack in a
   chain (`vm.resumers: Vec<FrameStack>`, php-src's
   `stack_bottom->prev_execute_data = EG(current_execute_data)`).
   Suspending swaps back. No fillers, no stash.
2. **Indices become per stack.** The ~200 index sites in 34 files
   (`frames.len()` 117, `frames[i]`/`get(i)` 77, 22 `base: usize`
   parameters, `tape_base` 18, `running_fiber_bases`) fall in three
   groups:
   * the run loops' bottom frame (`base`, `tape_base`): an index into the
     current stack, which is what they already are while their loop runs
     (a loop below a fiber switch is suspended on its coroutine until the
     switch back);
   * walkers over every frame (backtraces, the GC's frame scan,
     `func_get_args` of a caller, `debug_backtrace`, the observer): walk
     the current stack, then each resumer's, newest first;
   * fiber bookkeeping (`d.base`, `running_fiber_bases`): gone; a fiber's
     frames are its whole stack.
3. **Checks:** Zend/tests/fibers, ext/reflection (ReflectionFiber), the
   GC tests with fibers, ext/zend_test's observer fiber tests, plus the
   usual gate. Expected to be neutral on the apps (no fibers there) and
   cheaper per fiber switch.

Estimate: two to three days. Then 3.4: blocks on each stack, header and
slots in one block, generators' frames in heap blocks.

### Stage 3.6: the sites, classified (2 Dec 2026)

A full pass over `crates/*/src` (multi-line forms included) found 428
frame-index sites, not ~200: **233 LOCAL, 60 CALLER, 92 WALK, 43 FIBER**.
The list, by file and line, is `perf/stage36-sites.md` (taken on
e827f48a; recheck line numbers before use). Decisions it forces:

* **Each fiber stack starts with a hidden builtin frame** (php-src's
  `zend_fiber_function` frame; today `fiber_start_internal` pushes it on
  the resumer's side). With it, the 60 CALLER sites (`len - 2`: strict
  types of the caller, `func_get_args`, `get_called_class`, `compact`,
  `extract`, `Closure::getCurrent`, ...) see what php-src sees at a
  fiber's bottom and need no change.
* **A root-stack handle for the global scope.** 21 sites take frame 0 as
  `{main}` (`main_is_global_top`, `global_scope_top`, `GlobalCv`,
  `global_slot_addr`, the cached global reads in `exec/spec.rs`,
  `store_in_globals`, `bind_global_cached`). Inside a fiber they would
  read the fiber's first frame as the global scope, silently. They get
  `Vm::root_frames()` (the outermost resumer stack, or `vm.frames` when
  no fiber runs) and must be converted in the same commit as the swap.
* **A chain walker for the 92 WALK sites:** `Vm::walk_frames()` (the
  current stack top-down, then each resumer's). 45 are nearest-match
  searches (nearest user frame for `static::`, strict types, the error
  location); they only cross when every frame of the fiber stack is a
  builtin (`new Fiber('intdiv')`), which is observable in error
  file/line. 26 are full walks (backtraces, the GC root scan, symbol
  table mirrors) or keys into side tables.
* **Index-keyed side tables become (stack, index)**: `attribute_call_sites`,
  `trampoline_entry`, `CallerSymbols.frame`, `cv_root.frame`, and the
  depth markers `including`, `QUIET_AT`, `PENDING_NONVAR_REF` (a fiber
  switch inside their window is unlikely, but possible).
* **Per stack:** the 50,000-frame limit; the frame pool (each fiber stack
  pools its own frames); `drop_pool` before `memory_get_usage()` must
  drop every stack's pool. The GC root scan covers `vm.resumers` too.

Order: (1) add the hidden bottom frame on the fiber side, behaviour
unchanged; (2) `walk_frames` / `root_frames` / (stack, index) keys,
introduced while there is still one stack, so each conversion is checked
by the gate on its own; (3) the swap itself, deleting fillers, stash,
`base` and `running_fiber_bases`. Checks per step: Zend/tests/fibers,
ext/reflection, ext/zend_test (observer fiber tests), the GC tests, the
usual gate, and `new Fiber('<builtin>')` error locations against C.

### Stage 3.6 progress (2 Dec 2026, branch `perf/frame-stack`)

* Step 1 (a2e0029a): every fiber's frames start with a nameless internal
  frame. It exposed `get_called_class()` (and `get_class()` /
  `get_parent_class()` without arguments) looking only at `len - 2`; they
  now walk past unscoped internal frames as `zend_get_called_scope` /
  `zend_get_executed_scope` do (`new Fiber('get_called_class')` gives
  "Fiber", as in C; a Rust test pins it).
* Step 2a (ce42404c): the 21 ROOT sites read `Vm::root_frames()` /
  `root_frames_mut()` / `root_is_current()`. One site needing a split
  borrow reads the field and is marked `ROOT (stage 3.6)`.
* Step 2b (2933a718): the 41 `frames.iter().rev()` searches call
  `Vm::walk_frames()` (concrete `Rev<FrameIter>`: an opaque iterator
  kept borrows alive across later `&mut vm` uses).
* Each step: PHPT gate 0 of 12,630 changed; Laravel and the global/call
  micros unchanged.

* Step 2c (badd0deb): chain indices. `Vm::chain_len()` /
  `chain_frame(i)` / `chain_frame_mut(i)` number every frame oldest
  first (root stack first, then each resumed stack); `chain_base()` turns
  a current-stack index into a chain index. The backtrace, the argument
  lists it reads, `attribute_call_sites` and `trampoline_entry` use them;
  `func_get_args()` passes `chain_base() + idx`. The order-free full
  walks use `walk_frames()` / `walk_frames_mut()`.
* Step 2d (77568878): `nearest_code_frame()` and
  `rebuild_chain_symbol_table()` for the HTTP wrapper's and zend_test's
  `set_local_var`. `rebuild_symbol_table(idx)` stays a current-stack
  index (CallerSymbols: the caller is on the current stack, a fiber's
  bottom frame included).

Step 3, the swap, changes only these accessors' bodies plus fiber.rs and
ReflectionFiber: `FiberData` holds a `FrameStack`; `fiber_switch_in`
swaps it with `vm.frames` and pushes the resumer's stack on
`vm.resumers`; `root_frames()` is `resumers.first()` or `frames`;
`walk_frames()` chains `frames` then `resumers` newest first (a struct
without drop); `chain_len()` sums, `chain_frame(i)` indexes through
`resumers` then `frames`; `chain_base()` is the resumers' total;
`root_is_current()` is `resumers.is_empty()`. Deleted: fillers, stash,
`base`, `SLACK`, `running_fiber_bases` (the zend_test observer marks a
fiber's bottom by its nameless frame instead). Still to check then: the
GC scan of suspended fibers' stacks (`gc/traverse.rs`), `drop_pool`
before `memory_get_usage()` for every stack, the 50,000-frame limit per
stack, and the depth markers (`including`, `QUIET_AT`,
`PENDING_NONVAR_REF`) across a switch.

* Step 3 (the swap): `FiberData::stacks` holds a suspended fiber's
  `FrameStack` (plus the stacks of fibers suspended with it, a
  `_ZendTestFiber` inside a `Fiber` or the reverse: one stack per running
  fiber, so running fiber `k` of `vm.fibers` runs on chain stack `k + 1`).
  `fiber_switch_in` swaps it in as `vm.frames` and pushes the resumer's
  on `vm.resumers`; on the way back it splits them off again and frees
  their spare frames (`FrameStack::drop_spare`: a suspended fiber keeps
  no pool). Deleted: fillers, stash, `base`, `SLACK`,
  `running_fiber_bases` (zend_test's observer reads
  `Vm::fiber_stack_starts()`, chain indices). `walk_frames()` is a chain
  of the current stack and the resumers' (`FrameWalk`, a nameable
  `Chain<Rev, FlatMap<.., fn>>`), `ReflectionFiber::getTrace()` swaps the
  fiber's stack in alone. `memory_get_usage()` drops every resumer's
  pool. One reader still walked the current stack only (the
  "[no active file]" test of `init_throwable`), found by `new
  Fiber('intdiv')`; a Rust test pins it and backtraces of a fiber resumed
  from deeper stacks. The 50,000-frame guard is per stack now (a fiber's
  is bounded by its native stack long before); the depth markers
  (`including`, `QUIET_AT`, `PENDING_NONVAR_REF`) hold current-stack
  depths and are only compared while their stack is current.
* Measured after step 3 (release, x86 callgrind; base d1d78546, before
  stage 3.6): Laravel route:list 739.92M → 740.08M (+0.02%), PHPUnit
  1,318.63M → 1,318.99M (+0.03%); JIT-off micros `f2` 685 → 667 and
  `$o->m` 812 → 793 (1cbd4226's all-variable arguments), `global $x`
  1,156 → 1,180 (+24: choosing the root stack, `resumers.first()` or
  `frames`, costs registers across `bind_global_cached`; a const-generic
  split for the no-fiber case won only 2 and was dropped).
* 742e5f50: `QUIET_AT`, `PENDING_NONVAR_REF` and `including` hold
  `Vm::frame_key()` (the running frame's address) instead of a depth, which
  could match a frame of another stack after a switch. Gate 0 of 12,630
  changed.

## Where Laravel's PHPUnit run goes, against C (2 Dec 2026, after 3.6)

Callgrind, x86, release, `appcg.sh` setup; C 8.5 with the same INI scan
dir plus its own conf.d (opcache off in the CLI: both compile every file).

| | ours | C 8.5 |
|---|---|---|
| total | 1,318.9M | 982.9M (ours 1.34x) |
| startup (`-r ''`) | 21.4M | 56.3M |
| lexer, exclusive | 243M | 247M (`lex_scan`) |
| parser, exclusive | 313M (+ validator ~39M incl.) | 188M (`zendparse`) |
| compiler, exclusive | 226M | (in unnamed statics; `pass_two` 23M) |
| allocator + memcpy | 183M | ~90M (`_emalloc`/`_efree`/memcpy) |
| executing (`run_tape` and the call ops) | ~79M | (`execute_ex` 9.6M excl.) |

`compile_source` is 74% of our run. The frame work (3.4/3.5) acts on
the ~15% that executes; the parser (+125M against C, spread thinly: no
source line above ~6M) and allocation (+90M) are the larger gaps. The
lexer is at parity. First cut: indentation skipped eight bytes at a time
(`skip_spaces`, SWAR), lexing 263.9M -> 260.6M on the 1,889 files,
token and AST hashes unchanged.

Outside compiling, the same run (callgrind `--toggle-collect` on
`compile_source_default` / `compile_file`): ours 342M, C 136M (startup
included: 21M vs 56M). Executing and calling is ~141M of ours; class
linking ~29M, name hashing ~25M, allocation ~22M, tape lowering ~12M,
path resolution ~11M, a long tail after. So the frame work (3.4/3.5)
does have a ~100M target in the apps; the parser has a similar one.

Validator trims (parse of the 1,889 files, with the lexer cut above:
622.9M -> 615.6M, hashes unchanged, gate 0 of 12,630 changed): a
method's context records constructor/destructor as a flag instead of a
lower-cased copy of its name (one allocation per method), and literal
leaves are answered before `expr_full`'s large prologue (its entry and
exit were the validator's two costliest lines).

Class-linking trims (Laravel PHPUnit, the 1,453 classes it links):
`variance::check_class` 10.95M -> 8.68M. `interface_method_protos` walked
every method of `method_order`, inherited ones included, with a name
lookup each, to find methods taken from interfaces; a walk over the
table's values now finds that most classes have none. The hook check
skips a parent's unhooked properties before looking them up, and
`#[\Override]` validation walks the methods by name only when one is
marked (its constant and property checks still run: a first version
returned early and failed 26 override tests, caught by the gate).
Totals with the lexer and validator cuts, against 3.6's d598f9b9 base
build: route:list 740.08M -> 733.35M (-0.91%), PHPUnit 1,318.99M ->
1,307.76M (-0.85%). Gate 0 of 12,630 changed.

Name tables hashed with the strings' own hash (`ZStrHasher`): `ZStr`
feeds `ZSTR_HASH` (cached in a block, a multiplication in a word) to
the hasher, and every `ZStr`-keyed map in php-vm (`NameMap`, `NameSet`,
`cv_index`, the side tables) uses `ZStrBuildHasher`, which hashes a
`&[u8]` probe to the same value. Laravel route:list 733.35M -> 732.81M,
PHPUnit 1,307.76M -> 1,306.24M (-0.12%, less than the 12.6M the byte
hashing cost: probes by bytes still hash them, and fresh strings
compute their hash once). Gate 0 of 12,630 changed; per-call micros
unchanged. A `ZStr`-keyed map under any other hasher must not be
probed by `&[u8]` (the doc of `impl Hash for ZStr`).

Boxed errors in the front end: `PResult<T>` (parser, validator) and
`CResult<T>` (compiler) carry `Box<ParseError>` / `Box<CompileError>`.
Inline, the 56-64-byte error made every result larger than two
registers, so each `Ok(())` and `?` went through memory. Parse of the
1,889 files 615.6M -> 610.6M (hashes unchanged); Laravel route:list
732.81M -> 727.54M, PHPUnit 1,306.24M -> 1,297.10M (-0.70%). Gate 0 of
12,630 changed.

Tried and dropped (2 Dec 2026): the lexer's `next_kind` inlined into the
parser's token fetch (`front_slow`), to save the call's register spills
(~13 instructions a token at its entry and exit): parse 610.6M -> 632.3M
(+3.5%), the scanner's register allocation is worse inside the bigger
function. Raising the parser's scratch-list keep limit (64 -> 4096):
no change. Runtime profile after the boxed errors: no single item above
the interpreter's own (`run_tape` 16.6M); the ZStr->ZStr `get` that
shows 8.4M is the method tables' lookup folded with it (identical code).

## The profile-guided build, measured (2 Dec 2026, on 15432a1b)

`scripts/pgo-build.sh` (training: Zend/bench.php, micro_bench, perf/bench/suite,
and the php-src test folders; nothing of Laravel), against the plain release
build of the same commit, x86 callgrind:

| | plain | PGO | C 8.5 |
|---|---|---|---|
| Laravel route:list | 727.54M | 689.44M (-5.2%) | |
| Laravel PHPUnit | 1,297.10M | 1,232.84M (-5.0%) | 982.9M |
| acceptance, 82 workloads, geomean vs C | 0.353x | 0.348x | 1 |
| acceptance, worst workload | | zend:ary2 0.98x | |

The apps gain most (the front end and the cold paths are laid out for
the paths taken); the benchmark workloads, mostly JIT-compiled, 1.5% on
the geomean. A handful of per-op `ops:` rows read 1-2 instructions more
(abs 12 -> 13, userfunc 14 -> 15). PHPT gate with the PGO binary: 0 of
12,630 changed. Acceptance passes either way.

## Runtime outside compiling, by subsystem against C (2 Dec 2026)

Inclusive costs outside `compile_source_default` / `compile_file`
(Laravel PHPUnit, plain release 521934a2). C: `execute_ex` 76.5M of
which class binding (`do_bind_class`) 7.4M, `tsrm_realpath` 9.4M,
startup with its `dlopen`s ~56M. Ours: `run_tape` 119.8M, class
declaration and linking ~32M of own work for 1,453 classes
(`build_class` 17.3M: hash-map building spread over hashbrown and the
string code, no `classlink.rs` line above 0.15M; `check_class` 8.6M;
override and inheritance checks 4M), path resolution 10M (C 9.4M).
The JIT changes nothing here (`BUZZS_JIT=0`: 1,294.4M vs 1,295.5M):
this is cold code, run a few times each. Class linking is a contained
~20M target (one subsystem, one crate); the interpreter's cold-path
cost (tape lowering 12.9M, plan building, first-call caches) is the
other.

Class linking, first attempt (dropped): methods' lower-cased names made
once at compile time (`MethodDecl::lc_name`) instead of at each link:
Laravel PHPUnit 1,295.43M -> 1,295.11M (-0.02%). In these apps every
class is compiled once and linked once, so moving work from link to
compile saves nothing; only removing it does. The ~32M of own linking
work splits into trait binding 5.2M (`trait_method_copy` per used trait
method), method/property/constant table building ~6M (hashbrown inserts
and the parent's entries re-probed one by one), `check_class` 8.6M
(3,068 obligations at ~1,150 each, 40k method-table probes), property
declaration clones 1M. The structural cut is to start a child's tables
from the parent's (a hashbrown clone: control bytes copied, entries
refcounted) instead of re-inserting each inherited member, which needs
the own-before-inherited override logic and the trait binder to tell
inherited entries apart (today they rely on the table holding only own
and trait members while they run).

Class linking, inherited tables copied: a child's method table and its
constant list/map start as a clone of the parent's (when the parent has
no private constants); the trait binder treats an entry whose scope is
not the class as absent until inheritance runs, and the declaration
order gets only the names that are new. Laravel PHPUnit 1,295.43M ->
1,293.83M (-0.12%), route:list 727.04M -> 725.18M (-0.26%); PHPT gate
0 of 12,630 changed.

Signature checks (`check_class`, 8.65M for 3,068 obligations): types
without class-like members are compared by mask alone (no `Ty` built,
no allocation); the child's class is looked up only when a prototype
member needs it (a return type naming the parent's class needs none,
as in C); display names are made only for a message; the interfaces a
method is checked against are filtered once per class. Laravel PHPUnit
1,293.83M -> 1,292.23M (-0.12%), route:list 725.18M -> 724.13M; PHPT
gate 0 of 12,630 changed.

Trait method copies share their parameter list: `UserFunction::params`
is an `Rc<Vec<ParamInfo>>`, so `trait_method_copy` (once per class and
trait method) bumps a count instead of cloning every `ParamInfo` with
its types, defaults and attributes (1.6M in PHPUnit). `Rc<[ParamInfo]>`
was tried first: converting each compiled function's Vec into it
copies the elements again (+1.3M at compile time), cancelling the gain.
Laravel PHPUnit 1,292.25M -> 1,291.46M (-0.06%), route:list 724.13M ->
723.24M; PHPT gate 0 of 12,630 changed.

Link-time checks that walked the whole method table: the abstract-method
check probes it per name only when a walk over its values finds an
abstract method (−1.85M); `check_override` looks for `#[\Override]` in the
declaration's and the used traits' methods, not the inherited ones;
`check_interface_methods` makes display names only for an error; own
property declarations are borrowed (`Cow`), not cloned, in `build_class`
(together −2.66M). Laravel PHPUnit 1,291.46M -> 1,286.96M (−0.35%),
route:list 723.24M -> 720.27M; PHPT gate 0 of 12,630 changed (all but
the `Cow` change; that one: 2,372 class/trait/property/reflection tests).

Property tables: the parent's property map is cloned whole when it has
no private entry, and each declaration looks up the property and static
maps once (it probed them up to six times). PHPUnit 1,286.96M ->
1,286.53M, route:list 720.27M -> 719.91M; gate 0 of 12,630 changed.

Where the rest is (PHPUnit, 2 Dec 2026): C spends 847M in `compile_file`
(zendparse 523M of it, lex_scan 292M inclusive) and 136M on everything
else. Ours: compiling 967M (parsing 608M, +85M; lowering 346M, +22M),
everything else 320M (+184M). Our lexer (`next_kind` 167M +
`scan_label` 40M) is below C's `lex_scan`: the front-end gap is in the
parser and the AST, and the largest single gap is now outside compiling.

Runtime outside compiling, by area (PHPUnit; full profile minus one
with `--toggle-collect='*compile_source_default*'`): 323M, against C's
136M (`--toggle-collect=compile_file`; C's execute_ex itself 11M,
malloc+emalloc ~20M, dynamic linking 21M). Ours: interpreter and calls
120M, allocation and drops 41M, uncategorised VM helpers 66M (builtin
call glue, `discard`, `read`, `place_fetch`, ...), class linking 18M,
string/memory primitives 16M, builtin registration and signatures 15M
(`sig_head`, `ClassBuilder::register`, php_dom `is_subclass_uncached`
2.2M), include path resolution 13.6M (`vcwd::Walk::resolve` 6.4M),
tape lowering 11.5M, hashing 9M. Startup alone is close (empty script:
22.8M vs 20.0M). No single item dominates: the gap is spread over the
cold-code paths of the interpreter.

ext/dom's subclass matrix (built on the first `is_subclass` question,
which Laravel's PHPUnit run asks): each class's row is now itself plus
its parent's and interfaces' rows, instead of ~2,400 pairwise walks with
a linear name search per step. PHPUnit 1,286.53M -> 1,284.28M; a test
checks every pair against the old walk.

Looked at and left: include path resolution (`tsrm_realpath` 10.0M,
C 13.2M), startup (empty script 22.8M vs C 19.9M, spread over class
registration and dynamic linking), parser token buffer (`front_slow`
~77 instructions per token, already field-by-field; prologue/epilogue
~12M) and compiler Vec growth (~20M over a dozen vectors, 1-3M each).

Parser token handoff (`front_slow`, 77 instructions a token, 67M in
PHPUnit): a token scanned into the empty buffer is noted as the front
token straight away (its kind known, no doc comment possible) instead
of being re-read from the ring; it is written to the head slot without
the room check and ring arithmetic; the lexer's value is taken only
when there is one (`Lexer::has_value`), not copied out on every token.
Parsing the 1,889 Laravel files: 610.68M -> 597.33M; tokens and ASTs
identical (`parse_files check`). Laravel PHPUnit 1,284.28M ->
1,270.85M (-1.05%), route:list 719.92M -> 712.23M; gate 0 of 12,630
changed. Left: function entry/exit 14 a token, lexer state tests ~9.

`front_slow` saved six registers a token for its rare paths: those are
now out of line (`push_lexed_slow`, `front_apply`, both cold), and the
source slice is read again after the scan, so only `self` is live across
it. Parsing the Laravel files 597.33M -> 593.43M (identical output);
PHPUnit 1,270.85M -> 1,266.95M, route:list 712.23M -> 710.01M; gate 0
of 12,630 changed.

The lookahead ring's head index is masked where it is used (it always
is below the ring size), so reading the current token has no bounds
check: parsing 593.43M -> 589.51M; PHPUnit 1,266.95M -> 1,263.10M,
route:list 710.01M -> 707.81M; gate 0 of 12,630 changed. Tried and
dropped: one `plain_lexing` flag for the two tests before each scan
(+0.8M); growing the parse region's last block in place on realloc
(-0.03M: the growing vector is rarely the last block).
Also dropped: `memchr` for phar's include-time filename probe
(`has_marker_in_filename`, `util::find`): PHPUnit +0.05M, the paths are
too short for it to pay.

Interned-string table: first size 8,192 slots (was 1,024), skipping
three early rehashes (the table grew 7 times compiling Laravel's
PHPUnit run, 2.9M): PHPUnit 1,263.10M -> 1,262.78M, route:list
707.81M -> 707.60M, empty script +3.8K. Measured and dropped: a tape
built after twice as many untaped ops as the function has (PHPUnit
-0.5M, route:list 0; 4x: +0.3M/+0.7M), so the threshold stays.

`Compiler::lit_str` interns the bytes directly (`ZStr::intern`) instead
of building a counted string that `lit_idx` then interns (and frees,
when the string was interned already): PHPUnit 1,262.78M -> 1,259.89M,
route:list 707.60M -> 705.35M; gate 0 of 12,630 changed. The same for
string literals in expressions (`ExprKind::String`) changed nothing
(±0.03M) and was dropped.

Lexer: `next_kind` cleared the last token's value and error by
assignment every token, running their drop glue (~9 instructions a
token); both are tested first (almost always empty already). Parsing
the Laravel files 589.51M -> 585.04M (identical output); PHPUnit
1,259.89M -> 1,255.43M, route:list 705.35M -> 702.75M; gate 0 of
12,630 changed.

Compile-side line profile (release with line tables, compiling only,
939M): no line of our own above ~5M. The largest items are library
lines: `?` moving 72-byte `Expr` results up the recursive descent
(result.rs, 24M, all in the parser), drop glue (19M, half of it the
lexer's, now fixed), the counting allocator's accounting (atomics
11M, relaxed loads/stores). The `?` cost is the case for a smaller
`Expr` (boxed rare kinds, 72 -> 32-40 bytes).

Parser: skip the calls that would do nothing. A primary is passed to
`parse_postfix` only when it is parenthesized or a postfix token
follows, and to `finish_variable` only when it is a variable; an
operand goes to `parse_binary_loop` only when an operator, `?`,
`instanceof` or `|>` follows. Each skipped call moved the 72-byte
`Expr` in and out. Parsing the Laravel files 585.04M -> 575.42M
(identical output); PHPUnit 1,255.43M -> 1,245.83M (-0.77%),
route:list 702.75M -> 696.57M; gate 0 of 12,630 changed. The two
helpers must be `inline(always)` (as plain `inline` they stay calls:
+6.6M). `#[inline]` on `parse_unary` changed nothing.

`parse_expr_bp` returns the operand's result as it came when nothing
follows (no `?` unwrapping it and `Ok` re-wrapping it, two copies of
the 72-byte `Expr`): parsing 575.42M -> 573.78M; PHPUnit 1,245.83M ->
1,244.13M, route:list 696.57M -> 695.53M; gate 0 of 12,630 changed.

Positional arguments and array items built in place (php-parser `parse_args_into` skips `parse_argument` for an argument that cannot be named, spread or `?`; `parse_array_pair` pushes its `ArrayItem` into the list instead of returning it): parsing the 1,889 Laravel files 573.78M → 571.93M; Laravel route:list 695.53M → 694.35M, PHPUnit 1,244.13M → 1,242.31M. Token/AST hash unchanged, PHPT gate unchanged.

### Runtime profile after c703ebab (2 Dec 2026, profiling build, Laravel PHPUnit)

Full run 1,376.0M, inside `compile_source_default` 1,025.1M, outside 351.3M (C: 136M).
Self costs outside compiling: no function above 9.3M (`run_tape`), `memcpy` 9.0M from
hundreds of callers (none above 0.9M), then a long tail of 1–4M items. Inclusive:
interpreter + calls ~120M, class declare/link ~50M, builtin calls ~43M, includes 39M
(path resolution 10M, at or below C's), tape building 12.9M (`lower_op` 32,802 ops at
~245 each; hottest line 1.4M), SPL iterator method calls ~15M, DOM methods ~6M, dynamic
linking at startup ~6M. PHP's `realpath()` is 1,248 calls at ~3,800 each through
`tsrm_realpath`, the same path C takes. Nothing here is a single fix; the gap is the
per-op and per-call cost of code that runs a few times.

### Where the gap to C is, profile-guided build at 9a354500 (3 Dec 2026, Laravel PHPUnit)

Total 1,165.2M vs C 982.9M. **Compiling is at C's level**: inside
`compile_source_default` 861.0M vs C's `compile_file` 846.5M (+1.7%). The gap is
running the code: 304.2M vs C's 136.3M.

C's runtime is mostly fixed costs we do not pay (dynamic linking of its shared
extensions ~25M, allocation ~20M); its whole interpreter, `execute_ex`, costs
~11M of its own. Ours, runtime only: `run_tape` 17.6M, `Vm::run` 16.5M (code
without a tape), `return_plain` 7.4M, `step_ext` 7.2M, `run_call` 6.6M,
`call_plain` 5.7M, `push_simple_ucall` 4.6M, `op_send` 3.8M, `run_steps` 3.7M:
about 75M. About 45,000 user calls (34,108 `return_plain` + 10,661
`return_simple`) at ~690 instructions of call-path code each. Then class
linking ~30M (C ~7M), tape building ~12M, include paths ~14M.

Line profiles of these are flat (no line above ~1M): the cost is the layering
(`Vm::run` -> `hot::run_steps` -> `step_ext`, entries into `run_tape`, call
plans, frame set-up and release) rather than any one step. Closing it needs
the interpreter loop and call path restructured (one dispatch loop over one
instruction form, frames in one stack block), not further trims; the
`target/perfwork/buckets.py` and `rtdiff.py` scripts reproduce the split.

#### Op counts (temporary counters, not committed; Laravel PHPUnit, 3 Dec 2026)

About 380,000 dispatches: 98,000 iterations of `Vm::run`'s op loop and 281,000
tape instructions (the same with the JIT off). At ~75M of interpreter and call
path self cost that is ~200 instructions per dispatch; C's `execute_ex` runs
the same code in ~11M.

The tape hands control back ~79,000 times: `TOp::Exit` 51,800 (an op it has no
instruction for), `Ext` 19,600, `VmOp` 7,900, each a round trip through
`run_tape`'s exit, `Vm::run`'s checks and a later re-entry. Ops in the general
loop: `FramelessICall` 13,977, `Nop` 13,833, `Send` 8,549, `ArrayAdd` 8,318,
`Bin` 7,622, `DoCall` 6,644, `Return` 5,199, `InitStaticCall` 3,179, `AssignCv`
2,683, `InitMethodCall` 2,663, `FetchObjProp` 2,553, `AssignObjProp` 2,349,
`InitFCall` 2,204, `Free` 2,024, `Include` 1,998, `DeclareClass` 1,809. Tape:
`CallInit` 36,548, `JmpZT` 22,153, `Jmp` 14,621, `FeFetchV` 13,696, `FramelessQ`
13,293, `AssignT` 8,767, `FetchObjProp` 8,557, `StaticProp` 7,747.

Plan, in measurable steps: (1) tape rows for the general-loop ops above
(builtin calls not yet taken, `ArrayAdd`, `Send`, `Bin`, `AssignCv`), so a
function's ops stay on the tape instead of exiting; (2) `Nop`s skipped when the
tape is built (and by the general loop's jump targets); (3) then the call path
on the tape (`DoCall`/`Return` rows that make the frame switch in place), and
only after that the frame layout.

#### The remaining builtin-call exits (73b70322, 3 Dec 2026)

After 73b70322 the frameless calls no longer decline, but 13,254 still leave
the tape: 13,138 of them are the two `str_starts_with()` of one loop,
PHPUnit's `TextUI\Application::preload()`, which walks Composer's class map
(about 7,000 entries) and does `require_once` inside the loop. A `require`
in a function attaches a symbol table to its frame (the included file runs
in that scope), and a frame with a symbol table is not `usable()` by the
tape: the whole loop runs in `hot::run_steps`, which hands every op it has
no step for back to `Vm::run`. So one such loop costs ~10M.

C keeps one copy of each variable (the symbol table holds `INDIRECT`
pointers to the CV slots), so attaching a table changes nothing for its
handlers. Ours keeps the value in both places and syncs on every write,
which is why the tape refuses such frames. Letting the tape run in them
means making its CV-writing rows sync (or making the table point at the
slots, as C does): the next structural step on this path.

#### After the symbol-table fixes (29c2e824, 5c0952bb, 3 Dec 2026)

Laravel PHPUnit, profile-guided build: 1,154.5M -> **1,143.6M** (C 982.9M,
1.16x); route:list 649.1M. A function that includes a file now gets its
variables back into its slots when the include returns, so PHPUnit's
preload loop stays on the tape.

Runtime only (profiling build, compile excluded): 326M. Call counts from
callgrind: `run_tape` entered 19,004 times (the ~79,000 tape exits above
are gone but for these), `step_ext` 27,476, `run_steps` 1,992;
`return_plain` 33,751 (~200 instructions of its own each), tape
`call_plain` 22,199, general-loop `push_simple_ucall` 16,230, `op_do_call`
5,725, `op_init_method_call_op` 3,698, `op_send` 3,402.

Measured and set aside (small or already at C's shape):
- class linking: 1,453 classes, ~28M (`build_class` 13.8M inclusive, mostly
  method/property table inserts inlined from hashbrown; `check_class` 7.5M;
  trait binding 6M): ~19k instructions a class. A 2x gain here is ~1%.
- include paths: 3,202 `tsrm_realpath` calls, ~3,100 instructions each
  (FNV key of the full path, one `lstat` for the file, cache hits for its
  directories), the same walk as php-src's.
- tape building: 32,802 ops lowered, ~11M.

The remaining gap is still the call path and dispatch (step 3 of the plan
above): `return_plain` + `call_plain` + `push_simple_ucall` + `run_call`
self costs are ~20M for ~56,000 calls and returns, against ~120
instructions a call in C's handlers.

Also measured (3 Dec 2026): opcache's `ensure_system_id` hashed every
builtin name once a request although opcache is off for the CLI (1.5M,
fixed in 9792b84a: PHPUnit and route:list -1.5M each). openssl's cipher
calls cost ~3M more than C's per request, all of it OpenSSL's one-time
initialisation, which C pays at startup instead. `array_literal_add`
(run-once config arrays, 8,174 elements) costs ~360 instructions an
element against C's few dozen: `array_key`'s numeric test of literal keys
(~106) and the generic operand reads; ~1M in all. `obj_walk`'s large
inclusive cost in callgrind is recursion through `__set`, not its own.

#### Cold code and when to build a tape (3 Dec 2026)

A reproducible cold-code workload: `target/perfwork/interp/cold.php`
(generated: 1,500 classes with a constructor, a static factory and two
small methods, and 1,500 functions with a two-element `foreach`, each
called twice). Runtime with compiling excluded: ours 127.5M, C 30.5M
(compiling 238.7M vs 194.5M; our empty script's startup is ~23M of the
127.5M). Its largest item is tape building: 19.1M (~340 instructions an
op lowered).

`Tape::ready` tapes any op array with a backward jump at once. Making
loops wait for 2-3x their op count in hot ops instead: cold.php runtime
127.5M -> 118.8M (-7%), Laravel PHPUnit -3.9M, acceptance unchanged (like
for like, within 0.03%). But then seven php-vm tests fail, because loops
run in the general loop longer, and it differs from the tape in what PHP
can observe: `debug_zval_refcount` (refcount 1 where php-src says 2,
`possible_roots_are_php_srcs`), object handle reuse (`spl_object_id`,
the `object_reuse` tests) and `memory_get_usage` (`literal_memory_is_returned`).
Those differences also exist today in loop-free code run once. Fixing
them comes first; the threshold change then follows (keeping loops taped
at once and raising only the loop-free threshold gains nothing: Laravel
-0.2M, cold.php worse).

Correction (same day): the seven failures were not differences PHP code can
see. Five `object_reuse` tests and one tape unit test assert counters of
the tape's own fast paths (objects made in a block at hand, call plans),
whose loops of 3-8 iterations no longer get a tape; their PHP output was
php-src's. The seventh, `literal_memory_is_returned`, was debug-build
bookkeeping (`vm::note_borrow`'s table of borrowed op arrays) counted as
request memory, now persistent. Those tests now opt into the old rule
(`php_vm::set_loops_at_once`), and the threshold change is in: loops wait
for twice their op count in hot ops, loop-free op arrays three times.

#### The first run of code (3 Dec 2026)

Where the cold-code gap comes from, measured per first call: 2,000
functions or classes, each run once, minus a baseline that compiles the
same and calls an empty function instead (`target/perfwork/interp/firstcall/`,
`k_X.php` minus `k0_X.php`, divided by 2,000; release build vs php8.5 -n):

| first run of                                   | ours  | C     |
|------------------------------------------------|-------|-------|
| a function of ~15 arithmetic/assignment ops    | 4,776 | 1,272 |
| a function building and reading a small array  | 5,797 | 1,533 |
| a function calling three builtins              | 4,601 | 1,535 |
| `new P(1, 2)` + `->sum()` (two declared props) | 7,531 | 1,164 |
| a function setting two stdClass dynamic props  | 12,388| 2,010 |

Hot loops are far below C (a two-call loop: 71 instructions an iteration
vs C's 420); the first run is 3.5-6x C. php-src pays almost nothing extra
the first time: its handlers fill a run-time cache slot on a miss with a
pointer store. Ours, per first property access: `prop_cache_fill` ~640
(a ~100-byte `PropCacheEntry` built, moved four times, the site's cache
vector allocated on the op array's first fill, weak handles taken) plus
the generic place walk the miss falls back to (~2,900 for a dynamic
property: `place_assign` -> `resolve_place_ex` -> `write_place` ->
`obj_walk` -> `write_property_ex`); per first instantiation
`class_defaults` ~660 (C builds the default table when linking); per op
in `Vm::run` ~200 instructions of dispatch.

So the remaining gap is a first-run problem, not a hot-path one. The
large step this asks for: misses that fill and retry in one pass (no
generic place walk after a cache miss on a plain object), a compact cache
entry (class pointer, slot, flags: what `CACHE_POLYMORPHIC_PTR` holds),
class defaults built at link time, and a general loop with less per-op
overhead.

`check_class` returned early only after walking a class's methods; for a
class with no parent and no interface it now stops before (1,000
instructions a class).

#### C's runtime by function (debug symbols, 3 Dec 2026)

With php8.5-cli's debug symbols, Laravel PHPUnit outside compiling splits
as: C `php_module_startup` 46.0M (26M of it `dlopen` of the shared
extensions), `zend_execute` of the script **76.5M**, shutdown ~3M; ours:
startup ~23M, `Vm::execute` **268.2M**. The script's execution is 3.5x C.
Inside C's 76.5M: the VM's own handlers ~18M self (`zend_vm_execute.h`,
`zend_execute.c/.h`), class linking ~9.6M (`zend_do_link_class`),
`realpath` caching ~9M (`tsrm_realpath`, the same as ours), allocation
~12M, hashing and strings ~10M. Builtins cost the same on both sides
(`realpath()` 5.5M vs 6.2M, `openssl_encrypt` 4.3M vs 4.3M). Ours spreads
over the call path (`call.rs` 11.8M, `tape/calls.rs` 10.2M self), the
tape (16.2M), frames (`vm.rs` 13.9M), strings (12.4M: lowercasing names,
interning, hashing at run time where php-src keeps lowercased literals),
class linking (~28M): no single item is above 2% of the gap.

#### Untaped code ran every second hot op generically (31622135)

Before an op array has its tape, `Vm::run` still handed a hot op followed
by another hot op to `run_tape`, which returned at once (no tape), and
`Vm::run` took the returned op for a declined one: it ran as the generic
op (`bin_slow` for `$d = $c * 2`). Every pair also cost a `run_tape` round
trip and was counted twice towards the tape threshold. Fixed: Laravel
PHPUnit -4.2M (plain), cold.php -12.8M, the first call of a 15-op
arithmetic function 4,776 -> 3,571 instructions (C 1,272).

Note on the per-call figures (`firstcall/k_X.php` minus `k0_X.php`): they
move when the baseline (an empty function called 2,000 times) moves; check
the absolute count of `k_X.php` too before calling a change a regression.

#### New dynamic properties from the property cache (d41e9acf)

`$o->name = v` for a property the object does not have yet missed the
cache and walked the generic place path (~2,900 instructions). For classes
that allow dynamic properties without `__set`, hooks, enum or readonly
flags, the cache entry now inserts into the dynamic table itself.
First-call props: 14,575 -> 8,731 instructions per call (C 2,010).

What the 8,731 still is (per call of `$o = new stdClass; $o->x = $a;
$o->y = $b; return $o->x + $o->y;`): ~1,000 per first write of a site
(entry built by `cache_entry_for`, stored by `store_entry`, the dynamic
table created), ~680 per first read, `new stdClass` ~1,035 (of which the
class-cache slot vector allocation ~280 and the name lookup ~245), return
~730, call setup and the rest ~1,300.

Laravel PHPUnit runtime (outside compiling, plain profiling build): 314M.
Class linking proper: `build_class` 13.8M (1,453 classes, ~9,500 each),
`variance::check_class` 7.0M (~4,800 each; 3,068 signature obligations at
~880), trait binding ~6M; C's `zend_do_inheritance_ex` +
`do_interface_implementation` are ~6M together. The 797 property writes
that still reach `write_property_ex` are mostly property hooks running
user code (3.5M of 4.8M).

PGO, d41e9acf: Laravel PHPUnit 1,131.5M (31622135: 1,131.6M), route:list
644.4M (644.5M). Laravel hardly creates dynamic properties; the change
helps code building `stdClass` objects, not this app.

#### Compiling is level with C under PGO; the gap is execution (3 Dec 2026)

Laravel PHPUnit, PGO d41e9acf, collected inside `compile_source_default`:
861M (C `compile_file` 847M). Outside it: ~270M against C's 136M. Of
that, our interpreter loops (`Vm::run`, `run_tape`, `step_ext`) ~40M and
the call/return functions (`push_simple_ucall`, `call_plain`, `run_call`,
`return_plain`, `return_simple`) ~26M (~500 instructions a call and
return), against ~18M for C's whole executor (handlers + `execute_ex`).
Class linking ~15M (C ~6M); path resolution even (ours 7M, C 7M).

Tried: tape threshold 6x the op count instead of 3x: Laravel +1.3M,
cold.php unchanged; kept 3x.

c28b5cb1 (variance shortcut for repeated class names, compile-time
lower-case method names): Laravel -1.4M. 2be2449c (one-walk
`compute_call_shape`, address hasher for `bound_decls`, no `TypeDecl`
clone in `coerce_prop_with`): Laravel -1.3M, cold.php -2.2M.

#### Exit without dropping classes (ac67ded8)

`Vm::discard` (the CLI's fast shutdown) dropped every user class one by
one after emptying its values (~3,000 instructions a class), and the
kept links of `classlink` dropped them again at thread exit: 7M of
Laravel PHPUnit's runtime profile, against 2.2M for C's
`destroy_zend_class`. Both are leaked now, as the internal entries were
already. Laravel PHPUnit -4.1M, route:list -2.2M, cold.php -2.0M.
Startup without an ini (`php -n` of an empty script) is level with C:
18.45M (PGO) vs 18.63M.

PGO, ac67ded8 (with c28b5cb1 and 2be2449c): Laravel PHPUnit 1,125.4M
(d41e9acf: 1,131.5M; C 982.9M), route:list 641.1M (644.4M).

#### The interpreted call is the target: ~650 vs C's 169 per call (3 Dec 2026)

`target/perfwork/micro.sh BIN fcall` (JIT off, `$r = f2($x, $y)` in a
loop, per iteration): ours 641 (PGO) / 667 (plain), C 169. Unchanged for
many commits (php-keys, php-tape3, php-pgo-73b7 ... php-pgo-c4 all give
641/667). The JIT hides it in hot loops; Laravel's calls (~50k per
PHPUnit run) mostly take this path. Profile of the loop (profiling
build, per iteration):

| part | instructions |
|---|---|
| `calls::call_plain` (planned call: plan slot `RefCell` borrow, observer/depth/getter tests, argument checks and copies, frame readying, ~12 frame field stores) | ~245 |
| `Vm::return_plain` (frame-stack split, return-type test, value move, `release_plain`: tmps in fours, cvs, ~10 field resets, `pop_cleared_top`) | ~173 |
| `$r = <result>` (`scalar::assign_cv_any`, a string) | ~46 |
| `run_tape` dispatch, `$i++`, `$i < N`, the call/return glue (`usable`, safe point, `ops.get(at)` re-checks) | ~150 |

No single line costs more than ~9; it is the number of steps. Halving it
needs the redesign, not tuning: a call site whose plan was checked once
binding straight into a frame laid out by the plan (no per-call
re-validation of what cannot change while the plan stands: `observer`,
`getter`, `fetches`, `typed`, `uf_addr`), the call state packed into one
word set by the call and cleared by the return in one store each, and the
return of a plain frame handled inside `run_tape` without going back
through `ops.get(at)`/`f.plain()`/`Op::Return` decoding.

Tried this round, no gain: phar's include filter probe with `memchr`
(Laravel +0.1M); reverted.

#### Per-op comparison with C, JIT off (3 Dec 2026, `cmp.sh`, plain build)

Worst ratios: func_get_args 3,007 vs 508 (after the extra-arguments commit: extra arguments
now take the plain call; the rest is `func_get_args` itself), compact/
extract 7,817 vs 1,151, global 1,180 vs 251, ret_false 593 vs 144, the
call family (fcall/scall/mcall/closure) 3.4-3.9x. Below C: concat,
concat_assign, dim_read, substr, strtolower. 9d57b905 (string
assignments inline on the tape): fcall 667 -> 624, concat 519 -> 476.
Next by ratio: `global`, `compact`/`extract`, `static_var` (3.5x).

#### Name lookups by cached hash, compiler place lines (3 Dec 2026)

491f2a77: `global` binding compares names as `ZStr` (global 1,180 ->
1,135). cccc05aa: `compact`/`extract` find the caller's compiled
variables with `OpArray::cv_named_str` (cached hash, handle compare)
and `extract` assigns in one lookup: compact_extract 7,817 -> 6,834 (C
1,151; the rest is the native call and the symbol-table protocol;
neither function shows in the Laravel profile). The compiler's
`take_place_lines` allocates room for the next segment's line instead
of growing from empty: Laravel PHPUnit 1,195.98M -> 1,194.90M (plain).

Where Laravel's runtime goes, against C (runtime = all - compile):
path resolution is below C (`vcwd` 10.1M vs `tsrm_realpath` 13.2M);
class linking is ~2x (`build_class` 13.8M + `check_class` 7.0M + trait
binding ~6M for 1,453 classes, against ~12M of zend_inheritance.c),
spread over hash lookups, `Rc` handles and allocations with no line
above 0.15M. The variance check already takes its shortcuts
(`builtin_only`, `named_in_proto`); the 1,208 `class_subtype_of_type`
calls left need real lookups. Vector growth (`finish_grow`, 152k calls)
is mostly compiling outside `compile_source_default` (lazy bodies).

PGO, ae224579: Laravel PHPUnit 1,124.5M (ac67ded8: 1,125.4M; C 982.9M),
route:list 640.7M (641.1M). Binary `target/perfwork/php-pgo-c5`.

Tried, not kept: the planned call testing its variable arguments as it
copies them (one pass instead of a check pass then a copy pass), for a
frame the same function's last return released (undone by
`unbind_planned` on an undefined or reference argument): fcall 624 ->
611, but Laravel PHPUnit 1,194.90M -> 1,195.07M (plain): most of its
calls ready a frame another function released, which pays the extra
tests without the gain. Patch kept in `target/perfwork/fused-args.patch`
(with its test) should the readying change.

Tape::ready inlined (count inline, first-count loop test out of line):
Laravel PHPUnit 1,194.90M -> 1,193.30M, route:list -1.0M, cold.php
-1.8M (plain). Note on comparing runtime with C: C links a class whose
parent is already known while compiling (`zend_try_early_bind` inside
`compile_file`), so its "runtime" (total minus `compile_file`) leaves
out linking that ours does at run time; compare inclusive totals
(e.g. `php_array_walk` 131.1M vs our `array_walk` 139.6M, profiling
build) rather than runtime splits.

b88f7ef3: untaped returns (`Vm::return_simple`) test `: static`/`: self`
with the frame's scope and called class, as `return_plain` does; before,
`return $this` / `new static` from a `: static` method took
`return_generic` (~370 instructions). cold.php -1.25M, Laravel +0.1M
(its such returns are taped already).

Leads not yet taken (Laravel PHPUnit profile, 3 Dec): memcpy is 48.8M
in total (4%), most of it compiling: `region_realloc` from vector growth
(4.8M, 7.7k large reallocs), the lexer's `scan_label` (2.5M, 170k
copies), `finish_fn`/`compile_body` boxing (3.4M). The untaped call
(`push_simple_ucall`, ~380 a call in cold.php) and return are tuned
line by line already: what is left is the number of fields a call
touches.

#### Lower-casing without memcpy (3 Dec 2026)

4db2984e: the lexer's keyword lookup lower-cases while copying (a
variable-length `copy_from_slice` was a `memcpy` call per label, 170k
in Laravel PHPUnit): Laravel -3.2M, route:list -1.6M. e3654935: the
same for php-vm's name helpers (`with_lc`, `with_lower`,
`class_declared`, now `compiler::lower_into`): Laravel -1.3M,
route:list -0.8M (plain). Look for more of this: a short copy of
variable length into a stack buffer is an out-of-line `memcpy`.

PGO, e3654935: Laravel PHPUnit 1,119.7M (ae224579: 1,124.5M; C 982.9M),
route:list 638.0M (640.7M); acceptance passes (82 workloads).
Binary `target/perfwork/php-pgo-c6`.

Next lead (compiling, ~3M of Laravel PHPUnit): `memcpy` calls for
moves of large values out of the compiler's functions:
`compile_body` returns a whole `UserFunction` that `Rc::new` then moves
again (decl.rs:570 and :2231, 13.8k + 13.2k copies), the parameter
tuple of the body compile (:955, 27.6k) and `resolve_type`'s
`CResult<TypeDecl>` (:977, 20.5k). Building the `Rc<UserFunction>` in
its final place, and making `CResult`'s error small (boxed) so a
`Result<TypeDecl>` is no bigger than a `TypeDecl`, should remove most
of them. Check `size_of` of `TypeDecl`, `CompileError` and
`UserFunction` first.

fceae4c1: `TypeDecl`'s lazily built `ClassRefs` boxed, 144 -> 104 bytes
(LLVM copies up to 128 bytes inline; past that each move is a `memcpy`
call): Laravel PHPUnit 1,188.93M -> 1,185.26M, route:list -1.9M,
cold.php -1.9M (plain); typed-call micros unchanged. Sizes measured
(3 Dec): parser `ArrayItem` 160 (an inline `Option<Expr>` key; boxing
it would add an allocation per keyed element, not tried), `Param` 256,
`ClassMember` 224, php-vm `UserFunction` 336 (moved twice per compiled
function), `PendingCall` 216 (its pushes show only 0.17M of memcpy),
`Frame` 312, `Op` 32, `Expr` 72, `Stmt` 96.

#### PGO builds vary from build to build (3 Dec 2026)

Two PGO builds of the same commit (9a4b32e5) differ: Laravel PHPUnit
1,125.1M and 1,115.9M, route:list 641.1M and 636.1M; the binaries
differ. Laravel is not in the training set, so its code layout and
inlining follow profile counts that change from run to run (parallel
training, timing). A single PGO build is not a measurement of a change
to within ~1%: judge changes on plain builds (reproducible to ~0.05M)
and report PGO numbers as a range or the best of two builds. Binaries:
`target/perfwork/php-pgo-c7` (1,125.1M), `php-pgo-c7b` (1,115.9M).

#### Compiler lookups (3 Dec 2026, plain builds)

92596c16: `lit_idx` finds an existing string literal by handle and
cached hash (`LitStrs::get_str`; 170k lookups in Laravel PHPUnit):
1,185.26M -> 1,181.03M, route:list -2.9M. f3291c96: `try_fold` inline,
its folder called only for kinds it folds (the stack check, which is
the compiler's stack limit, still runs for every expression):
-> 1,179.43M, route:list -0.7M.

Seen and left: vector growth is 29M of the run in total (2.5%), but
the bodies' op/line/literal vectors are already sized from the source,
and what is left is first allocations (`Place::segs`, 18k) and a few
huge array literals; `specialise` (14M) and `thread_short_circuits`
(7.4M) are linear scans at a few instructions an op (merging passes
is the way to cut them); `Compiler::cv` scans at most 16 names.

Tried, not kept: `FnCtx::find_cv` comparing a per-variable key (length
and first eight bytes as a word, in a parallel vector) before the bytes:
Laravel PHPUnit +3.1M (1,179.43M -> 1,182.49M), the key vector's
allocation per function costing more than the `memcmp` calls it saved.
`Compiler::cv` (143k calls, 15.8M inclusive) is 6.5M of its own; the
rest is the new variables' names and the comparisons.

Compiling against C, profiling build (no PGO): parse+validate 564M vs
`zendparse` 523M (lexing included in both); the rest of compiling 343M
vs C's 324M (`zend_compile_top_stmt` 288M, `pass_two` 44M,
`zend_ast_destroy` 26M). The parse region (bump allocator) serves 740k
allocations at ~28 instructions (21M): fewer AST allocations, not a
faster bump, is what would cut it.

2786795d: `FnCtx::places` reserved from the body's source length (one
per 40 bytes), like ops/lines/literals: Laravel PHPUnit 1,179.43M ->
1,178.39M. Doc comments are most of `lex_from`'s copies (owned, as C's
are). Left: `Place::segs` first allocations (18k; plain-variable places
have none, so reserving up front would waste).

#### Runtime profile at 82073b5e: nothing left that a small change fixes (3 Dec 2026)

Laravel PHPUnit, profiling build, runtime (all minus compiling) 280.3M.
Checked, and each is near its floor or already below C:

- Dynamic linking: our whole `php -r ''` start is 21.2M (ld.so 6.3M),
  C's 56.3M (ld.so 25.7M). Lazy binding would not pay: the libraries
  (ICU, OpenSSL, libxml2) are BIND_NOW themselves.
- Parse region: `alloc_while_region` is ~24 instructions per block
  including the call (owner test, bump, store); inlining it at every
  allocation site would save ~5 of them (~3.7M) for a lot of code.
- Class linking, 1,453 classes: `build_class` 12.7M (8.7k a class),
  `check_class` 6.1M (one `Obligation::check` ~460 per method checked,
  the signature comparison itself), trait binding 5.6M. The method-table
  lookups (`HashMap<ZStr,_>::get`, 31k from `check_class`, 26k from
  `build_class`) cost ~56 each.
- Planned calls: `return_plain` 31.5k returns at ~307 inclusive,
  `call_plain` 20.4k; untaped `push_simple_ucall` 22.7k, `return_simple`
  14.4k at ~430 inclusive. Together ~25M of their own.
- `global $v; return $v['x'];` (micro `global`, 1,180 vs C 251): the
  bind is the cached one (~135), the read through the reference the
  ref-lean path (~120 with a literal key), the rest the call.

So the gap (ours ~280M vs C's ~136M at runtime) is the number of steps
per call and per op, not any one hot function: the call-path redesign
described under "The interpreted call is the target" is what is left.

#### What the call-path redesign could gain on Laravel (3 Dec 2026)

The `fcall` micro (one function called 200k times) overstates the call
path for applications. Laravel PHPUnit makes ~52k user calls per run;
the call and return functions' own cost there (runtime, profiling
build) is `return_plain` 7.1M, `call_plain` 5.6M, `push_simple_ucall`
4.7M, `run_call` 3.9M, `return_simple` 3.3M: ~25M, 2% of the run.
Readying a pooled frame for another function (`ready_frame_slow`) is
only 3.4M of it. Halving the whole path would gain ~1%: worth doing for
the micro benchmarks and hot loops the JIT does not take, but it does
not close Laravel's gap (~280M vs C's ~136M at runtime), which has no
part larger than a few percent.

`call_plain` in the micro, instruction by instruction (245 per call):
no dead work; ~20 for the plan slot `RefCell` borrow and the
prologue/epilogue (6 saved registers), ~40 for the argument checks and
copies of two variables, ~30 frame field stores, the rest tests of the
plan's kind, `$this`, `typed`, `defaults`, `bound` and the observer.

Method-table lookups (`HashMap<ZStr, _>::get`, one instantiation by
identical code folding): ~45 instructions on a first-probe hit with a
cached hash, of which 14 are the saved-register prologue/epilogue the
miss path needs; a hand-inlined first-probe check before the call would
save ~1.5M on Laravel.

#### Includes: path check by word, frame readied in the pool (3 Dec 2026)

aeeb86c1: `is_normalized_absolute` (every include) scans eight bytes at
a time for a `/` followed by `/` or `.`, where it split the path into
segments: Laravel PHPUnit 1,178.39M -> 1,177.23M (plain).

`FrameStack::push_with_vars`: an included file's (or `eval()`'s) frame
is readied in the released frame pooled at its depth
(`Frame::reinit_with_vars`, `with_vars`'s work on the kept buffers),
where `push` dropped that frame (~690 instructions) and `with_vars`
built a new one (~600); the next call at that depth then also finds a
frame. -> 1,174.87M, route:list -0.76M; PHPT gate unchanged.

Class linking against C (Laravel PHPUnit): C links 754 classes at run
time for ~3.8M (the rest bound while compiling); we link 1,453 at
~16k each (`build_class` 12.7M, `check_class` 6.1M). The per-class
work is spread over clones and inserts building the class from its
declaration, which C does while compiling: no single fix.

c852cb25, 5af7c8d3: the linking checks walked each class's whole method
table (inherited methods included) three times: `check_class`'s own
count, `interface_method_protos`' test, `link_class`'s abstract test.
`variance::scan_methods` walks it once (the abstract flag tested before
a scope upgrade): -> 1,174.26M (plain), route:list 670.27M.

Builtin calls' own overhead (Laravel PHPUnit, runtime): `call_native`
(tape) ~500 instructions a call (3.3k calls), `call_builtin_pooled`
~350 (5.6k), `call_builtin_impl` ~690 (2.2k): ~5M, spread over ~100
lines each (no line above ~17 a call), like the user call path.
`realpath()` (1,228 calls, 6.2M) is level with C's `zif_realpath`.

#### Execution outside includes against C; two dead ends (3 Dec 2026)

Laravel PHPUnit, inclusive totals compiling included (profiling build,
`rtfn.py ALL /tmp/empty.cg N --incl`, an empty profile as the second
argument): our `run_top_level` 1,150M against C's
`php_execute_script` 923M; of it the includes (file handling plus
compiling) are 939M (`op_include`) against 858M
(`zend_include_or_eval`), compiling alone 910M against 847M. So what
runs outside includes is ours ~211M against C's ~65M (3.2x); C's lower
total "runtime" figure (136M) also holds 46M of module startup
(dlopen) we do not pay. C's `execute_ex` costs only ~11M of its own at
runtime: its calls, returns and dispatch together cost less than our call/return
functions alone (~25M for ~52k calls: `return_plain` ~223 a return
on Laravel, `call_plain`, `push_simple_ucall`, `run_call`,
`return_simple`). Linking stays ~1.2x C inclusive (`link_class` 272M
against `zend_do_link_class` 231M, parents' autoloading included).

Tried, no gain (plain builds, reverted):
- `concat_in` building results of up to 48 bytes on the stack, then
  one exact allocation, where `ZStrBuilder` grows a 64-byte block and
  frees or shrinks it: Laravel -0.03M, the first-run arithmetic micro
  -0.2%.
- The parse region resizing a realloc'd block in place when it is the
  last block carved: Laravel +0.03M. The parser allocates child nodes
  between a vector's pushes, so the vector being grown is almost never
  the last block (`region_realloc`'s 30.7k calls, 5.3M).

#### One-time setup costs (3 Dec 2026)

Setup done once per process hides in the runtime profile among the
per-call costs; `rtfn.py ALL /tmp/empty.cg N --incl | grep -E
"OnceLock|call_once|lazy"` lists it (the Laravel PHPUnit profile covers
two processes, so it shows twice).

- e76e851e: the strtotime scanner was compiled from its re2c rules into
  an NFA and determinised lazily on the first date parse (~2M
  instructions; C's re2c scanner is code). The DFA is now built ahead
  of time into `crates/php-date/src/parse/*.dfa` (1,688 states, 80 byte
  classes): `new DateTime(str)` 2.0M -> 50k (C 26k); Laravel PHPUnit
  1,173.59M -> 1,172.08M (plain).
- 14774af6: `php_xsl::class::constants` initialised libxslt (EXSLT,
  module functions) at registration, ~0.76M per process; it now waits
  for the first processor: -> 1,171.29M, an empty script 21.11M ->
  20.35M. PHPT gate unchanged (new113.json).
- Left: builtin signatures parsed from stub strings on first use
  (`OnceCell<Signature>` 3.25M over the run, `sig_head` 1.39M at
  startup; C's arginfo is static data); `zend_test` registered in every
  process (0.57M; C loads it only when asked, and
  `extension_loaded("zend_test")` differs, but the PHPT runner relies
  on it); OpenSSL's library init on first use (~2.5M per process, C
  pays ~1.6M at module startup).

#### Literals without a reuse table (3 Dec 2026)

3f858bf1: the compiler looked every string literal up in a table of
its op array's strings to reuse an equal one's slot (`LitStrs`, then a
`NameMap` insert per new string): ~24M of Laravel PHPUnit's compiling
(`lit_idx` ~300 instructions a call from `compile_expr_body`). php-src's
`zend_add_literal` appends every literal; only opcache's optimizer
shares equal ones (our optimizer's `compact` pass does too). Laravel
PHPUnit 1,171.29M -> 1,154.71M, route:list 667.70M -> 659.03M (plain);
PHPT gate unchanged (new114.json); acceptance passes, 82/82. Call
sites naming the same function no longer share a run-time cache slot
(neither do php-src's per-opline caches).

Compiling against C (profiling build, self): the lexer is level
(`lex_scan` 247M against `next_kind` 163M + `scan_label` 39M + comments,
strings, `memchr` ~30M), the parser too. Left on our side: `memcpy`
33M against 18M, `specialise` 14M + `thread_short_circuits` 7M (C has
no such pass without opcache), `finish_fn` 14M.

Not taken: builtin signatures are parsed from stub text on first use
(~3.3k instructions each, 487 in a Laravel run: ~1.6M); a faster parse
would save under 1M, prebuilt data needs every extension's stubs at
build time.

#### Reused function buffers; compiling after (3 Dec 2026)

dc5453b4: each function's ops, lines and literals started small, grew
by reallocation and were shrunk to their length at the end (`trim`,
`pass_two`'s `erealloc`): ~11M of Laravel PHPUnit's compiling. The
compiler keeps the emptied vectors of finished functions for the next
one of the file and copies a finished function's out at their length:
1,154.71M -> 1,150.75M, route:list 659.03M -> 655.65M (plain); PHPT gate
unchanged (new115.json). The allocator already keeps a block when a
resize stays in its size class (`raw_realloc`), so the shrinks were
real moves.

Fresh compile-only profile (`/tmp/cp/lv9-{all,comp}.cg`, profiling
build at dc5453b4): no item left above ~1% besides the lexer and the
parser, which are level with C's (`next_kind` 163M + `scan_label` 39M
+ pieces against `lex_scan` 247M + `zendlex` 16M). `specialise` (14M)
and `thread_short_circuits` (7.4M) are linear passes, ~14 and ~3
instructions an op over ~1M ops; merging `specialise`'s three passes
could save a few M but must keep the third pass reading the
specialised successors. Token drops (`drop_glue::<Tok>`, 4.5M) are ~17
instructions each, spread over the parser.

PGO at dc5453b4 (`target/perfwork/php-pgo-c10`, one build): Laravel
PHPUnit 1,087.82M (b1c215cf's: 1,111.07M; C 982.9M, so 10.7% above),
route:list 618.92M (633.57M).

#### Two more dead ends (3 Dec 2026, plain builds against 1,150.75M)

- `TAPE_AFTER` (how many times its op count a loop-free op array runs
  untaped): 5 gives Laravel PHPUnit +0.5M; 2 gives +0.04M and cold.php
  +6%. 3 stays.
- `specialise`'s three passes fused into one loop (the step and branch
  fusions done as the first pass goes, lagged two ops so they see the
  same ops): output unchanged (PHPT gate identical), but Laravel +6.0M
  with the fusions inlined, +0.5M with them out of line behind two tag
  tests (cold.php compiling +0.3M). The separate passes are tight
  loops; the profiling build's per-line figures for them (~3M) were
  mostly the iterator's attribution, not removable work.

#### Where the gap is now, and the workloads still above C (3 Dec 2026)

Laravel PHPUnit under PGO (php-pgo-c10), compiling only
(`--toggle-collect=*compile_source_default*`): 831.4M against C's
`compile_file` 847M: compiling is below C. The whole gap is execution:
1,087.8M - 831.4M = 256M against C's 136M (of which 46M is C's module
startup, which we don't pay). It is the interpreter core (`run_tape`
13.9M + `Vm::run` 10.2M + `step_ext` 5.6M, against `execute_ex` ~11M
with C's calls and returns inside it) plus the call path (~25M), then
class linking: the frame redesign.

On Laravel 73% of planned calls ready a frame another function released
(`ready_frame_slow`, ~88 instructions each: cheap); `call_plain`'s own
cost is ~273 a call (method plans' class and scope checks), against the
micro's 245. OpenSSL's init is the same call as C's
(`OPENSSL_init_ssl(OPENSSL_INIT_LOAD_CONFIG)`), only done on first use.

Acceptance workloads above 1.0x C (3f858bf1, plain): `zend:matrix` 1.06,
`micro:x_eq_str_0` 1.05, `ops:new_obj` 1.03, `suite:builtins` 1.02.
`x_eq_str_0` (`$x = $str[1]` in a loop): the JIT refuses the loop
("array row not inlinable": its plan inlines array reads only), so it
runs on the tape at 122 instructions an iteration against C's 117:
`fetch_dim_int` 76 (offset decode, the string arm of
`fetch_packed_into_cv`, `ZStr::from_byte`, `store_plain_into`'s slot
tests, each 4-9) and dispatch 46. Either the JIT learns string offsets
or the tape path loses ~10 instructions.

#### zend:matrix below C (3 Dec 2026)

c64693ab: the trace's two-offset read (`jit_row_fetch_dims`, called
twice an iteration of `mmult`'s inner loop) decoded its place on every
call; the plan now passes the two offset variables' slots in the
helper's word. A multiplication: 9.29M -> 8.25M (C 8.82M); acceptance
`zend:matrix` 1.06 -> 0.94. Left above 1.0x C: `micro:x_eq_str_0`
1.05 (`$str[1]`: the JIT's plan refuses string offsets), `ops:new_obj`
1.03, `suite:builtins` 1.02.

#### Doctrine DBAL `tests/Platforms`: what left the tape (5 Dec 2026)

A PHPUnit run of 1,644 tests (`app-tests/apps/doctrine-dbal`, profiling
build under callgrind): ours 7,846M, C 2,583M. Five commits took it to
7,235M (-7.8%), WordPress unchanged (2,278.8M -> 2,277.9M):

| commit | what | DBAL |
|---|---|---|
| aeb25b78 | `<`/`<=` of two strings (`rel_strings_in`): 753k character-class tests of a SQL tokenizer went through `bin_slow` | -383M |
| 51a3626e | a one-argument frameless builtin as a callback (`array_map('strtoupper', ...)`) answered by `frameless_inline`: ~1,270 -> ~150 a callback | -77M |
| b2713128 | `new self(...)` prepared on the tape (`new_self_object`); `declined_vm_step` may now enter a frame (`ENTERED`, tested inside the rare `CALL_THREW` branch: a separate branch cost WordPress +1.5M by layout alone) | -53M |
| 8b6454dd | constructors of up to 16 arguments prepared (`MAX_CTOR_ARGS`; `materialize` puts more than 6 in `call.args`): PHPUnit's 12-argument `GarbageCollectorStatus` on every test event | -80M |
| b34f3d17 | the calling scope's own private/protected constructor in the pending-call path too (`new_with_ctor_in`): `new self(...$m)` into a variadic constructor | -18M |

How they were found: an `eprintln!` probe (behind an environment
variable) at the entry of `declined_vm_step` and `step_slow` printing the
op's `Debug` and the frame's scope class, counted with `sort | uniq -c`
over a native (not valgrind) run. The same probe on WordPress (after
b34f3d17) finds ~135k declined or slow steps per measured round, spread
over dozens of shapes (nested `isset` ~5k, `Send` of a dimension ~4k,
`===`/`!==` of temporaries ~3k each): ~1.8% of the run if every one were
removed. Small fixes are exhausted there too; what remains of DBAL's gap
is the call path itself (see "The interpreted call is the target"), plus
autoloading and compiling.

#### Light frames for static and instance methods; the non-leaf call (6 Dec 2026)

d6286858 and 429313aa run leaf static methods (`C::name()`) and leaf
methods of a variable's object or `$this` on light frames, as leaf
functions were (`light_call` repeats `call_planned`'s receiver/scope
tests; `light_materialize` gives a real frame `$this`, scope and called
class). JIT off, per call: fcall 519 -> 500, scall 673 -> 460, mcall
765 -> 535. Applications barely move (WordPress -1.4M): their callees
are rarely leaves.

The non-leaf call is the next target. `target/perfwork/interp/mcallp.php`
(`$r = $d->mp($y, $x)`, `mp` returning `$this->p + $a`): ours 933 per
call, C 262. Split: `call_plain` (with `call_planned` inlined) 336,
`run_tape` 285 (dispatch of the loop and the callee's three ops),
`return_plain` 231, `fetch_prop` 93. Line by line nothing costs more
than ~10; the field resets of `release_plain` are one instruction each
(packing them into one word saves ~5 a return, not worth it alone).

Why a light frame cannot take `mp`: the property read (`fetch_prop` and
the other frame-taking rows) reads `$this`, the op array's places and the
property cache through the `Frame`, and a light run's `St::f` is the
caller's. Letting such rows run light means giving them `$this` and the
code through `St` instead of the frame: the frame-layout part of the
redesign. In WordPress the call path is large (`return_plain` inclusive
~660 per return over 355k returns, `run_call` 281M), so that is where a
real gain is.

Tried and reverted (6 Dec 2026): "frame leaves". A body of leaf rows plus
the frame-only property rows (`FetchObjProp`, `AssignObjProp`, ... which
take `(frame, inst)` alone) made its planned call as usual and then ran
at once in a core of its own on the entered frame (`frame_leaf_run`:
`St` from the frame, `vm`/`prep` null), returning through
`return_plain`. mcallp 933 -> 913 (`run_tape` 285 -> 152, the new run
104, `return_plain` unchanged at 231), but WordPress +1.6M and MediaWiki
+1.5M: application methods leave such a body early often enough that the
extra core setup is paid on top of the tape's own switch. What would pay
is the return: 231 of the 913 go to `return_plain` and `release_plain`
for a frame the call itself just readied.

#### Design: the call frame split into a hot header and a cold rest (6 Dec 2026)

State: `Frame` (vm.rs) is one pooled `Box<Frame>` per depth with ~30
fields: the slots (`FrameSlots`, raw pointers into the frame's own
buffers), `this`/`closure`/`scope`/`called`/`func`/`ufn`/`code`, nine
flags (`direct`, `plain`, `released_direct`, `is_ctor`, `caller_strict`,
`called_from_internal`, `scopes_borrowed`, `code_borrowed`, `observed`,
...), and the rarely used parts (`iters`, `fins`, `calls`, `args`,
`vars_store`, `statics`, `cold`, `builtin_name`, `magic_name`). Every
call readies it field by field and every return checks and resets it
field by field (`release_plain`, `plain_releasable`, `clear_scopes`,
`pop_cleared_top`), and every row takes `&Frame` for `$this`, the op
array and the slots. Measured: no step costs more than ~10, the call
path is ~800 instructions of a non-leaf method call against C's ~260,
and in WordPress returns alone average ~660 inclusive.

Target, in phases, each measured on its own (micro `fcall`, `mcall`,
`mcallp`; WordPress, MediaWiki, DBAL; acceptance), each kept only if the
applications do not get slower:

1. **Call state in one word.** `direct`, `plain`, `released_direct`,
   `is_ctor`, `caller_strict`, `called_from_internal`, `scopes_borrowed`
   and `direct_argc` packed into a `u64` with accessors of the same names:
   the planned call sets it with one store, `release_plain` clears it
   with one, `plain_releasable` tests one mask. Alone ~5-10 per call;
   it is the base for 3.
2. **Rows read `$this` and the op array through `St`.** Add `this:
   *const Obj` and `code: *const Code` to `St`, filled where `St` is
   built (`run_tape`'s reload, `light_run`); change the property rows'
   lean paths (`plain_key_lean`, `plain_obj`, `fetch_prop_lean`,
   `assign_plain`) to take them instead of `&Frame`. Then the light
   frame can take methods that touch `$this`'s properties (the reverted
   "frame leaf" without its extra core setup): `mcallp`-shaped methods
   (getters with arithmetic, setters, `$this->n++`) skip the frame
   entirely.
3. **The planned return inside `run_tape`.** For a frame entered by a
   planned call (state word says so) whose `Return` the tape reaches:
   the result moved, the slots released by the frame's own counts, the
   handles released, the state word cleared, `live -= 1`, `St` reloaded
   for the caller, without `return_plain`'s re-derivation of what the
   call already established (`placed`, `plain_releasable`, the result
   slot test, `return_parts_mut`).
4. **Check each call site once.** The plan already records the callee;
   the per-call tests that cannot change while the plan stands
   (`observer` is a VM-wide switch: invalidate plans when it flips;
   `getter`, `fetches`, `typed`, `uf_addr`) move to plan validation.

Dead ends so far: the frame-leaf nested core (above), packing alone
without 3, a hand-inlined method-table probe (~1.5M on Laravel).

#### Phase 1 landed: the call state word (6 Dec 2026)

`Frame::call_state: u64` holds `is_ctor`, `caller_strict`,
`called_from_internal`, `direct`, `plain` and `released_direct` as the
`CS_*` bits and `direct_argc` in the high 32 bits (`scopes_borrowed`
stays apart: its release has its own logic). Every release group is one
store (`= 0`, `= CS_RELEASED`, or `&= CS_PLAIN` where `plain` was kept),
and the entries that matter (`call_plain`, `light_materialize`, the
prepared call `enter`, the native call of a plain declaration) set the
whole word once through `Frame::set_entered`.

Measured on the profiling build against 7848e4ca (/tmp/{wp,mw,dbal}186.cg):
the packing with the old per-flag setters made the applications
*slower* (WordPress +0.7M, MediaWiki +0.7M, DBAL +3.8M: each setter
became a read-modify-write of the word). With `set_entered`: WordPress
2,276.5M -> 2,276.4M, MediaWiki 1,646.3M -> 1,644.8M, DBAL Platforms
7,234.8M -> 7,230.5M; micro benchmarks unchanged (fcall 500, mcall 535,
getter 370). Small, as expected: it is the base for phase 3, whose
return reads and clears the word in one go.

#### Where a planned return goes in WordPress (6 Dec 2026, /tmp/wp186.cg)

357,768 `return_plain` calls, 236.6M inclusive (~660 each), but most of
that is the values the return releases: `release_rooted_cv` 516k calls
(123M, of which `release_rooted_value` 97.7M freeing 74,782 arrays).
`return_plain`'s own instructions, its inlined pieces summed across
files, are ~104M, ~290 a return: the compiled-variable loop
(`release_cv_in_place`'s tag dispatch, ~27 a return: application
functions have many variables), the temporaries in fours (~6), the slot
slices (~20M across call and return), the caller's result slot and the
return-type test, `pop_cleared_top`. No piece is above ~30 a return; the
loops over the slots are what C's `i_free_compiled_variables` does too
(C frees temporaries at their last use instead, which needs the
compiler's live ranges). So phase 3 as designed (skip re-deriving what
the call knew) can save tens of instructions a return, not hundreds:
~10M on WordPress at best. The larger part of the gap is the number of
steps a call and a return take through generic code, i.e. a different
frame layout (one contiguous VM stack, as C's), not this one tuned.

Tried and not kept: `call_plain` and `light_materialize` leaving the
clear of `released_direct` (a read-modify-write of the word) to
`set_entered`'s store. mcallp 935 -> 924, WordPress -1.0M, but MediaWiki
+0.5M and DBAL +0.2M (code layout): not a gain the applications show.

#### Census: what phase 2 would reach (6 Dec 2026, WordPress, probe build)

Every planned call that is not run on a light frame, classified by
why (a probe in `light_settle`/`leaf_of`, one measured request round
of the four pages, 265k planned calls):

- 133k are refused before the body is looked at (`defaults` 34.6k,
  `Relative` 29.5k, argument not bound 18.1k, `fetches` 17.8k, a method
  of a non-variable object 14.6k, ...), and every one of those bodies
  makes a call or runs a row that needs the VM: none would be a leaf
  if the refusal were lifted. The getters among them (2.2k) have their
  own path.
- Of the bodies `leaf_of` looks at, those that fail only on property
  rows of `$this` or a variable (the rows phase 2 would admit) take
  3.9k calls, 1.5% (MediaWiki: ~2.8%). Everything else calls something
  (`CallInit`/`CallSend`/`DoCall`), binds globals or statics, or runs a
  VM step.

So phase 2 would save ~300 instructions on ~4k calls, ~1M on WordPress
and ~2M on MediaWiki: not worth the rows' second frame view and the
risk the frame-leaf attempt showed. Not pursued. The calls that cost
are non-leaf calls; their price is the generic frame (`call_plain`
~230 and `return_plain` ~290 own instructions a call in WordPress,
against C's ~150 for the pair), which only a different frame layout
changes.

## WordPress against C, item by item (6 Dec 2026, after 603654ad)

Profiling build, one measured round of `/`, `/?p=1`, `/?s=hello`,
`/?feed=rss2` (wpprof.sh): ours 2,274.5M (/tmp/wp189.cg), C 731.9M
(/tmp/wpc.cg, php8.5 with opcache). Same work where it can be counted:
array duplications 138.4k (`ZArray::separate`) against C's 135.6k
`zend_array_dup`, so copy-on-write is not separating more than C.
What each costs instead:

| item | calls | ours | C | per call, ours / C |
|---|---|---|---|---|
| array duplication | 138k | 48.2M | 30.4M | 348 / 224 |
| alloc + free (counting allocator over its heap) | 872k pairs | 85.5M | (not separated in C's profile) | ~98 / ~40 (estimate) |
| `global $x` bind (`bind_global_row`) | 173k | ~48M | ~7M (micro) | 280 / ~38 |
| planned call + return (own code) | 285k / 358k | ~175M | | ~520 / ~150 a pair |

Each of these was already tuned at the instruction level (the comments
in `HashTable::clone`, `ThreadAlloc`, `bind_global_cached`, the
`fe_fetch_*` steps record the rounds); what is left in each is
structural:

- the allocator: a thread-local lookup (`ATTACHED`) and the owner and
  layout tests on every allocation and free, where `emalloc` reads one
  global heap pointer and a size-class bin;
- `global`: the bind proves on every call that the main script's own
  variable of the name has not diverged from the global table's slot
  (php-src has no such copy: its main frame's variables *are* the
  table's slots, `zend_attach_symbol_table`);
- calls: the pooled frame's per-call readying and per-return release
  (see the phase notes above).

No single remaining function is above ~2% of the request outside these;
small fixes now gain well under 0.1% each (the last ones: include_path
scan, -8.5M on MediaWiki; return of a reference CV, -1.1M on WordPress).

## Nested calls go the generic way (6 Dec 2026)

`BUZZS_CALL_STATS=1` on WordPress (one request round of the four
pages): 178k `Send`s and 63k `InitFCall`s run as declined steps
(`hot::step_ext`), the generic call protocol: a `PendingCall` pushed on
the frame, each argument sent by its own step out of the core, then
`push_simple_ucall`. The functions: `array_merge` 10.3k, `array_all`
7.3k, `apply_filters` 4.0k, `__` 2.1k, `add_action`/`add_filter` 3.5k,
`preg_replace` 1.6k, `implode`, `sprintf`, ... Their sites are not
lowered as prepared calls because `stays_prepared` refuses a call with
another call between its start and its `DoCall`: the tape has one
prepared-call slot, so `f(g($x))`'s outer call cannot stay prepared
while the inner one runs.

Micro `target/perfwork/interp/nested.php` (`$r = f2(f1($x), $y)`, JIT
off): ours 1,607 instructions an iteration against C's 291; the same
loop with one call (`fcall`) is 500. Profile per iteration: `step_ext`
322 (three steps: the init and two sends, ~107 each), `run_tape` 494
(its exits and re-entries among them), `push_simple_ucall` 254,
`PendingCall` push 39, `return_plain` 169, the inner call on a light
frame ~570.

Next step, designed but not started: defer the outer call of a nest.
php-src's `INIT_FCALL` of a function already resolved has no effect a
program can see before the arguments are evaluated, so the outer call
can be made at its `DoCall` with the plan's machinery when:
- a row at the outer `InitFCall` only checks that the name resolves (the
  site's cache hit; a miss is the generic start, as now: an undefined
  function must fail before the inner calls run);
- every argument sent before the last inner `DoCall` is a literal or a
  temporary (a compiled variable sent early must be read early: the
  inner call may change it through a reference or `global`);
- the plan's own conditions hold (no named or unpacked arguments, ...).
A decline at the `DoCall` then starts the generic call there and sends
the arguments from where the plan reads them, which is what the steps
would have done, in the same order. Expected: the outer call costs a
planned call (~500 with its arguments) instead of ~1,100; WordPress has
~63k such calls a request round (~35M, 1.5%).

Tried on the generic protocol itself (6 Dec 2026, not kept, nested
micro 1,607 before):
- `TOp::Ext` rows run in the core (`hot::step_ext` called there when no
  prepared call is pending, instead of the way out to `run_tape` and
  back): 1,591. The exits are cheap; the steps are not (~107 each:
  `step_ext`'s dispatch, `init_fcall_in`/`send_in` on the
  `PendingCall`).
- `push_simple_ucall` setting the call state with one store
  (`Frame::set_entered`) instead of six read-modify-writes: 1,603.
Neither changes the picture: the outer call's ~1,100 is spread over the
pending call's machinery. Only putting the outer call on the planned
path (the deferral above) removes it.

### Landed instead: the arguments first, in the compiler (02d42425, 0405d179)

Rather than deferring the outer call in the tape, the compiler computes a
known function's arguments up to its last call argument before the outer
`InitFCall` (`Compiler::early_call_args`): a variable among them is copied
into a temporary, so a later argument's call cannot change what is sent.
It applies only when every one of those arguments is positional, by value,
and a literal, a variable, a dimension/property read or a call. A known
function cannot be undefined when the call runs, so its `InitFCall` cannot
throw. A pending call shows in no backtrace, and deprecations and
argument-count errors come with the `DoCall`. Checked against 8.5: argument
order, destructors when a later argument throws, warnings, by-reference
notices (`crates/php-vm/tests/early_call_args.php`). Compilations that
opcache dumps keep php-src's order (`CompileOptions::dumped`).

| | before | after | C |
|---|---|---|---|
| `f2(f1($x), $y)` /iteration | 1,607 | 906 | 291 |
| `strrev(f1($x))` | 2,044 | 958 | 384 |
| `str_repeat($x, f1($y))` | 2,739 | 1,542 | 556 |
| WordPress | 2,270.6M | 2,258.0M | 731.9M |
| MediaWiki | 1,632.4M | 1,631.6M | |
| DBAL Platforms | 7,230.7M | 7,212.5M | |

Extending it to user functions (0405d179) left the applications unchanged:
their nested calls are mostly builtins around a call.

Then closures and array literals (ca68e2c9): `InitArray` and `MakeClosure`
run with the VM, so `array_all($a, function () {...})` and
`implode(',', [...])` were refused the same way. WordPress 2,258.0M ->
2,251.1M, DBAL Platforms 7,212.5M -> 7,154.7M, MediaWiki 1,631.6M ->
1,633.4M (spread over many functions, none above 0.2M: noise). Generic
`InitFCall`s in a WordPress round: 62.0k -> 42.7k. Of the rest, ~32.7k
reach their `DoCall` with nothing in between: cold code, run before its
tape is ready, which always takes the generic protocol. The others call
user functions of other files, which the compiler does not know under
opcache (`ZEND_COMPILE_IGNORE_OTHER_FILES`, as php-src): only the
deferral at run time described above would cover those.

## Cold code: execution against C's `execute_ex` (6 Dec 2026, on 800bec8a)

`target/perfwork/interp/cold.php`: 1,500 classes and functions, each
function run twice (3,000 runs; 18,000 user calls, 3,000 `new`, each
call site met once or twice). Profiling build, callgrind:

| | ours | C |
|---|---|---|
| whole run | 366.1M | |
| inside compiling (`--toggle-collect=*compile_source_default*`) | 266.2M | |
| executing (`Vm::execute` / `--toggle-collect=execute_ex`) | 62.7M | 11.3M |
| per function run | ~20.9k | ~3.8k |

The 5.5x is execution, not declarations or startup. Ours, inclusive,
per event:

| item | count | ours | per event |
|---|---|---|---|
| `step_ext` (generic steps: init, sends) | 72,000 | 10.5M | ~145 |
| `return_simple` | 18,000 | 9.3M | ~518 |
| `push_simple_ucall` | 18,000 | 7.4M | ~410 |
| `assign_obj_prop_dim_fast` (`$this->items[$k] = $v`) | | 5.3M | |
| `op_init_static_call` (`C0::make`, half misses) | 3,000 | 4.4M | ~1,470 |
| `op_init_method_call_op` (first calls of `$o->add`/`get`) | 3,000 | 4.4M | ~1,460 |
| `op_new` | 3,000 | 3.6M | ~1,200 |
| `Vm::run`'s own dispatch | | 11.8M | |

C's `ZEND_INIT_STATIC_METHOD_CALL` costs 517k for the same 3,000 calls
(misses included: ~250 a miss). Ours a miss: `static_call_fill` ~850
(`put_member` ~620: a member slot vector allocated per site),
`resolve_class_spec` ~690 (~290 of it growing the class cache),
`cache_static_site` ~476 (growing `fcall_cache` to literals + ops,
`Option<CachedFunc>` filled one by one), `static_method_call_ex` ~330.
php-src allocates a function's whole run-time cache once
(`init_func_run_time_cache`, sized at compile time) and a miss only
fills a slot. Our caches are separate vectors (`fcall_cache`,
`method_cache`, the class cache, member slots), each grown and filled
element by element at its first miss in every function.

Candidates, in order:
1. One run-time cache per op array, sized by the compiler (slot counts
   per kind known at compile time), allocated once at the first call:
   the per-site misses then cost a lookup and a store, as in C.
2. The generic call's per-call cost (`step_ext` ~145 a step,
   `push_simple_ucall` ~410, `return_simple` ~518, against C's whole
   function run of ~3.8k with seven calls in it): the frame layout.

Where the generic protocol's cost is, and two tries (6 Dec 2026, on
1843861b, profiling builds):
- On WordPress, the cache-miss path is small: every call-starting op
  together (`op_init_fcall`, `op_init_method_call_op`,
  `op_init_static_call`, `op_new`) is ~15M inclusive; one run-time cache
  per op array would gain under 0.5% there. The generic protocol is the
  larger item: `step_ext` 53.4M, `return_simple` 22.0M,
  `push_simple_ucall` 14.7M (~4% of the request), mostly in code run
  before its tape is ready.
- `step_ext`'s own entry, dispatch and exit cost ~25 instructions a
  step (a large function); its sends are cheap. `return_simple`'s own
  code is ~270 a return; the rest is freeing the frame's objects, which
  C pays as well.
- `TAPE_AFTER` (loop-free op arrays taped after this many times their
  op count in hot ops), against 3 (WordPress 2,251.1M, MediaWiki
  1,633.4M, cold.php 366.1M):
  - 2: WordPress 2,257.3M (+6.2M), MediaWiki 1,628.8M (-4.6M), cold.php
    398.7M (+32.6M). Not kept.
  - 4: WordPress 2,249.6M (-1.5M), MediaWiki 1,630.5M (-2.9M), cold.php
    366.1M (unchanged: its functions run twice). At the noise level, and
    Laravel, which the threshold was tuned for, not measured. Not kept.

## Temporaries: 14 per function where php-src has 2 (6 Dec 2026)

The planned call and return are now WordPress's largest call items
(profile wp194: `return_plain` ~82M of its own code, ~230 a return;
`call_plain` 36.9M). A return sweeps every temporary of the frame
(`Frame::release_direct_tmps`, four at a time): `is_counted` 6.1M, the
loop over the slice ~7.4M, `release_tmp_in_place` 3.0M, ~16M a request
round (~0.7%).

php-src keeps few temporaries: opcache's `zend_optimize_temporary_variables`
gives each one a slot for the interval from its first definition to its
last use (a backward scan), so slots are shared. Ours only drops unused
ones (`optimizer::compact::compact_tmps`, pass 9) and runs only with
opcache; the compiler numbers every temporary afresh (`Compiler::tmp`).
Measured on 520 functions of seven WordPress files (formatting, plugin,
class-wp-hook, l10n, post, general-template, option), through the dump
path's own port of the php-src pass (`dump::passes::compact_tmps`):
ours 14.0 temporaries a function on average (max 262), php-src's 2.0.

Plan: interval-based slot reuse in pass 9 (and in plain compiles, where
no optimizer runs), as php-src does. Expected: the return's sweep from
~4 chunks to ~1 (~10-12M on WordPress, ~0.5%), smaller frames to ready,
less memory. What it needs first, and why it was not done in passing:
- one exact definition/use enumeration for every op (today pass 9 marks
  uses through `for_each_operand`/`def_tmp`/`array_build_tmp`/`FeFetch`/
  places/live ranges but remaps definitions through a hand-written list
  of op kinds; gh24577 was a miss there). Reuse makes any miss a wrong
  value instead of a wasted slot;
- multi-slot temporaries (ropes: `rope_slots`), `TmpKeep` operands, the
  finally/`FAST_CALL` rule php-src has, live ranges remapped;
- handlers that store into a temporary assuming it is empty (a forgotten
  old value would leak once slots are shared); a debug assertion on every
  temporary store would find them;
- the whole gate, opcache's dump tests (which already print php-src's
  numbering), and the apps.

### Landed: shared temporary slots (fd0e2079)

`optimizer::compact::share_tmps`, php-src's `zend_optimize_temporary_variables`:
each temporary gets a slot for the span from its first to its last
occurrence, and spans that do not overlap share one. It runs after every
optimizer pass (they read a temporary as written once) and before
specialisation (whose ops the remapping does not know), so only where
the optimizer runs (opcache). Not where opcache dumps the ops (they
renumber the compiler's temporaries themselves). Three rules
came from failures:
- a sent temporary is read when the call is made (prepared and direct
  calls take their arguments from the slots at the `DoCall`), so it
  lives to the op that ends its call (two stream-wrapper tests);
- a value live into a loop lives to the loop's back edge;
- a function with a `try` keeps its slots: after a caught exception a
  temporary the throwing op was to consume still holds its value (php-src
  frees it while unwinding, `cleanup_live_vars`; ours keeps it until the
  frame is released), and a later temporary in the slot would free it at
  another point (the order of freed object handles changed in
  zend_object_init_with_constructor_classes_without_constructor).

WordPress (opcache on) 2,251.1M -> 2,228.3M (-1.0%), MediaWiki
1,633.4M -> 1,617.1M (-1.0%). Found on the way, fixed apart (ac47323b):
a builtin a JIT trace called had no frame, so its warnings lost their
`name(): ` origin. The gate never compiles a trace (1,000 back edges);
`--env BUZZS_JIT_HOT=2` does.

Tried and dropped: the same sharing in a compile without the optimizer
(after jump threading, before specialisation). Correct (gate 0 changed,
JIT at 2 back edges clean) but slower: DBAL Platforms 7,154.6M ->
7,180.1M (+0.36%), MediaWiki 1,617.1M -> 1,624.1M.

Measured apart afterwards, the guess at the time (the tape's fast stores
into a temporary, which require it to hold a scalar, declining more
often into a shared slot) was wrong: counting the declines and the stale
values `put_tmp`/`set_tmp` overwrite gave the same numbers with sharing
on and off. The cost is the pass itself. DBAL's suite compiles every
file on each run, without the optimizer. The first version's `HashMap`
remaps (SipHash), per-op `Vec`s and a forward search per send cost
~30M, against the runtime it saves: `return_plain` -10.3M and small
gains elsewhere. Rewritten with vectors indexed by temporary, closures
instead of per-op buffers, and the calls paired in the same scan, the
pass costs ~17M (allocation included) for those 1,672 functions. That is
still more than the ~11M it saves, so the plain-compile variant stays
dropped. Under opcache a function is compiled once and runs on every
request, and the cheaper pass makes that compile cheaper too.

## `global $x` on WordPress: what the warm bind pays, and why only the table model removes it (6 Dec 2026, c451a40b)

Profiling build, /tmp/wp197.cg: 172.6k binds, nearly all on the warm path
(`bind_global_row` -> `Vm::bind_global_cached`; the generic
`attach_globals_symbol_table` runs 6.5k times, 1.3M). The warm bind's own
code, its inlined pieces summed across files, is 40.6M: ~235 instructions
a bind (the glob.php micro: ~107, its main frame is not attached). C: ~38.

Where the 235 go: no line above ~4 a bind. About a third is the
cache and the table slot (literal, `global_slot_cache`, the borrow, the
name compare, the reference). The rest proves that the main frame's copy
has not diverged: `global_scope_top` (the hint, the root stack),
`vars_store`/`symtab_slots_of` identity, the main frame's variable of the
name (`global_main_cv`, then its name compare, then its value against
the reference), and finally the store into the function's variable. In
WordPress the global scope's newest frame is an attached `include` frame
with recorded slots, which is the longest of these paths.

A cheaper proof does not exist in the current model. A "nothing changed
since the last proof" generation counter would need every write to a
main-frame compiled variable to bump it. Those writes go through the
tape's unchecked CV stores, and one ordinary case breaks the proof:
`$x = 5` in the main script while its `$x` is undefined and the table
holds the function's reference.

What removes it is php-src's model (`zend_attach_symbol_table`,
`IS_INDIRECT`). Note the direction: the *table's* entries point at the
running frame's compiled variables, not the frame's slots into the
table. The other direction (a global-scope frame's `FrameSlots::cv_ptr`
into the store's slots) only works for a frame whose variables are in
the table's order: the main script's. WordPress's global-scope code runs
in `include` frames with their own variable order, and those frames are
the ones that take the longest proof. Hence:
1. a `VarStore` slot can be an indirection to a frame's `CvSlot`
   (attach writes them, detach turns them back into values, in
   `zend_detach_symbol_table`'s order). The frames' slot buffers do not
   move while they run, so the pointers stay valid between attach and
   detach;
2. every read and write of a store slot follows the indirection: ~84
   direct `.slots` accesses in php-vm (60 in place.rs) and
   php-ext-stdarr's `symtab.rs` go through accessors first (a
   mechanical step, measurable on its own: it must cost nothing);
   `global_slot_addr`/`jit::C_GREAD` and the run-time caches of
   global slots (`global_slot_cache`, `rtcache::GlobalSlot`) resolve it;
3. `sync_cvs_to_symtab`, `sync_from_symbol_table` and the attach copy
   become no-ops for attached frames;
4. `bind_global_cached` reduces to cache, slot (following the
   indirection), make-reference, store. `global_main_cv` and the
   `global_scope_top` walk go away from it;
5. checks: everything that lists or deletes variables
   (`VarStore::defined`, `delete_undefined`, the include/eval
   detach/reattach order), `$GLOBALS` writes, `extract`, the GC's
   traversal of the store (an indirection is not a second root), and
   the `memory_get_usage` constraints (bug79881) that shaped `FrameCold`.

Expected: ~150 a bind on WordPress (~25M, ~1.1%), the same on MediaWiki
in proportion to its binds, plus the generic syncs that remain. Step 2
alone is a large mechanical change; the whole goes on a branch of its
own, measured at each step.

Allocator, looked at in the same round (/tmp/wp197.cg, server build): the
fast paths are ~38 instructions a small allocation and ~40 a free
(`objdump` of `__rust_alloc`/`__rust_dealloc`), 871k of each per round.
What is left above `emalloc`/`efree`: the attached-thread test and TLS
heap load (~6), the layout's size/align arithmetic (~8, C gets a size
only), the limit and peak tests (~8), the statistics counters (~2). At
most ~10-15M on WordPress; not started.

## The yardstick for the frame layout: a non-leaf call (6 Dec 2026)

The benchmark, run with `BUZZS_JIT=0` under callgrind, minus the same
loop with an empty body:

```php
<?php
function g($a) { return $a; }
function f($a, $b) { $c = g($a); return $c; }
function bench() {
  $x = 'xyz'; $y = 5;
  for ($i = 0; $i < 200000; $i++) { $r = f($x, $y); }
}
bench();
```
 Ours 1,115 instructions an iteration, C 330
(`fcall.php`, the leaf call alone: ours 500, C 169). So the outer,
non-leaf call costs ours ~615 against C's ~160.

By function, per iteration (profiling build): `run_tape` 379 (both
frames' instructions and the switches between them, the loop's ~90
included), `call_plain` 293 (the outer ~245, the inner ~50 before its
light frame), `light_run` 253 (the inner leaf), `return_plain` 206 (the
outer). Line by line no step is above ~15; ~43 of `call_plain`'s are
inlined code without line information. This is the same picture as the
WordPress census above: the cost is the number of steps, not one of
them. The layout change (a frame as a header plus its slots in one
contiguous stack, readied by a bump and a few header stores, released by
one loop over its slots) is measured against this file first.

## Option 1 tried: the plain return inside the core (6 Dec 2026)

Branch `perf/call-in-loop` (579e3152, not for merging). `run_core`'s `Exit`
arm makes a plain frame's return itself through an `#[inline(never)]`
helper (`core_return`: `return_plain`, then `take_up`, then the caller's
bases put into the core's state), so the core no longer leaves and comes
back in for each return. Nonleaf micro, profiling build, JIT off:

| | nonleaf | fcall | mcall |
|---|---|---|---|
| before (2f02a071) | 1,115 | 500 | 535 |
| `&mut st` into the helper | 1,231 | 542 | 577 |
| `st` by value, state handed back | 1,257 | 540 | 575 |

`core_return` costs ~89 instructions a return: it repeats the checks and
the `take_up` that `run_tape`'s arm does. And `run_tape` itself grew by
~30 an iteration, because the core's state is now a loop-carried value
rather than constants. Leaving the core and re-entering it was cheap all
along: the cost is inside `call_plain` and `return_plain` (the steps the
layout change targets), not in the switch around them. Moving the call
into the core (the other half of option 1) would carry the same
loop-carried-state cost plus `call_plain`'s, so it was not pursued.

## Option 2, S1 tried: one slot block per frame (6 Dec 2026)

Branch `perf/slot-block` (3f52e03d, not for merging). `FrameSlots` holds
one `Vec<RawSlot>` (a union of `Value` and `CvSlot`): slots `..hcv` are
compiled variables, `hcv..` temporaries, the accessors unchanged. It is
the first step toward the `[header | cvs | tmps]` block and one base
register in `St` (S2). Fitting a released frame to another function now
moves the boundary over the released slots between the two counts, each
one rewritten as the other kind (`move_boundary`); before, it was two
length stores.

| | before (b96a8e04) | S1 |
|---|---|---|
| nonleaf / fcall / mcall | 1,115 / 500 / 535 | 1,115 / 500 / 535 |
| WordPress | 2,228.4M | 2,246.6M (+0.8%) |
| MediaWiki | 1,614.7M | 1,636.4M (+1.3%) |
| DBAL | 7,154.8M | 7,250.0M (+1.3%) |

On WordPress, `move_boundary` alone is +16.4M: 83% of planned calls
change the callee, and nearly every change moves the boundary. The micro
calls one function per site and never pays it. Acceptance passed; the
php-vm tests showed only the 5 known failures; the gate was stopped once
the apps had lost.

This is the third measurement of the same fact (2b's slot stack:
f 520 -> 574; 3.4a's flags word: no gain): with a pooled frame, any per-call
work proportional to the slot count costs more than the pool's
high-water length stores. A single-base block only pays if the calls
that change their callee stop paying for the change: two vectors (as
today) avoid it, or a block whose temporaries live at a fixed offset
(for example, after the largest variable count the frame has held) with
no boundary to move. S2 (one base register in `St`) cannot be measured
without S1 in some form, so it waits for such a layout.

## A fresh look: where the 3x on WordPress comes from (6 Dec 2026)

WordPress (four pages, warm, profiling build of b96a8e04): ours
2,228.4M, C 731.9M (opcache, JIT off). Neither compiles in these
requests. Tape building and cache clearing are ~1.5%; 90% of ours is
inside `run_tape`.

The per-op micros against C (`cmp.sh`, JIT off, empty loop subtracted,
no opcache on either side) split the ops into three groups:

| group | examples (ours / C, instructions) | ratio |
|---|---|---|
| scalar ops | `$a = $b` 22 / 28, `$a = $b + $c` 32 / 38, `concat` 478 / 543, `strtolower`, `substr` | 0.8-1.0 |
| rich ops: objects, array elements, type tests | `prop_read` 128 / 49, `prop_write` 211 / 62, `is_array` 81 / 37, `instanceof` 114 / 55, `identical` 103 / 57, `dim_write` 176 / 95, `array_key_exists` 208 / 92 | 1.8-3.4 |
| calls and returns | `fcall` 500 / 169, `ret_null` 621 / 171, `mcall` 535 / 221, `closure` 1,025 / 253, `func_get_args` 3,156 / 508, `global` 1,126 / 251 | 2.4-6 |

So the core loop and dispatch are not the problem: the simplest ops beat
C. WordPress is made of the other two groups. Their cost is not one
expensive step but a fixed run-time tax of checks C settles at compile
time or never needs. `fetch_prop_to` (a property read with a cache hit,
~105 instructions against C's ~25), line by line:
- is a symbol table attached to the frame (`symtab_attached`, tested in
  136 places: our variables and the symbol table are separate copies to
  keep in sync, where php-src's table entries point at the variable
  slots);
- is it a builtin frame, and what is the calling scope (recomputed from
  the frame on every access, where C compares one class pointer cached
  in the op's run-time cache slot);
- the object's borrow flag and lazy flag (`RefCell`-style aliasing
  checks C does not have);
- bounds checks on the slot slices, and `Option` wrapping of each
  variable.

Each costs 1-6 instructions, and together they double the op. The same
shape shows in WordPress's array writes: `assign_dims` (~1,200 an
execution, 92k executions) tries a plain path that refuses any array
value (WordPress writes arrays: `$wp_filter[$hook][$prio][$id] = [...]`),
then a wide path that computes the keys again (`write_keys_in` twice,
12.3M). `unset_dims` looks every key up twice (`contains_key`, then
`get_mut`/`remove`), ~425 of its own an execution.

Where WordPress's time goes, by group (inclusive, overlapping):
array-element ops ~420M, calls and returns ~600M (with the builtins they
run), freeing ~150M (C ~70M), properties ~100M, `global` binds ~85M
(C ~7M).

What would close it, in order of size:
1. Calls and returns (3-4x): the frame work per call. Options 1 and 2
   (above) did not pay as small steps.
2. The rich ops' check tax: decide at tape-build or frame-entry time
   what each op now tests at run time. A frame with a symbol table runs
   another tape (no per-op `symtab_attached`); the scope is a constant
   of the op array; the property and element fast paths take any value
   and compute their keys once. Each op is a small change and measurable
   alone; together they cover the 2x on ~600M.
3. Freeing and allocation (~2x of ~200M).

First item of 2, as a demonstration (branch `perf/type-check`):
`type_mask::matches` mapped the tag to its bit through a nine-arm match
in an out-of-line recursive function; inlined as a table lookup with the
reference and resource cases out of line, `is_array` goes 81 -> 75 and
four type checks per iteration -22 (C: `(1 << Z_TYPE_P(v)) & mask`).

### First batch of the rich-op work (6 Dec 2026)

| change | WordPress |
|---|---|
| type checks: the tag's bit by a table lookup, inline (`is_array` micro 81 -> 75) | -6.1M (`type_mask::matches`) |
| nested array writes (`$a[k1][k2] = [...]`) compute their keys once: the plain path refused array values after computing them, the wide path computed them again | ~-20M net |
| `unset($a[k1][k2])` on an unshared array: one lookup per key, not `contains_key` then `get_mut` | -1.9M |
| `call_user_func` of a function name: a site that already remembers a function keeps it (no cache rewrite per miss) | small |
| a tape row for `isset()`/`empty()` of a temporary's elements (was the generic step) | -3.6M |

WordPress 2,228.4M -> 2,208.9M (-0.9%), MediaWiki 1,614.7M ->
1,614.5M, DBAL 7,154.8M -> 7,154.2M. Gate 0 of 12,630 changed,
acceptance passes, php-vm tests only the 5 known failures, clippy clean.
Next in the same vein, measured but not done: a property write re-reads
its operands from the op array (`assign_prop`, ~9 a write); callback
misses build a `PendingCall` and copy it into a prepared call (~3M);
`global` binds (85M against C's ~7M) need the table model.

### Property writes: two tries that did not pay (6 Dec 2026)

MediaWiki against C (same three pages, opcache, C's JIT off): ours
1,614.5M, C 481.9M (`/tmp/mwc.cg`), the same 3.35x as WordPress. Its
property writes: 137k a round, `assign_prop` ~185 of its own code each
(34.2M; C's `ZEND_ASSIGN_OBJ_SPEC_UNUSED_CONST_OP_DATA_CV` 4.5M).
- The operands in the tape row instead of re-reading the `Op` from the
  op array (~9 instructions a write in the line profile): `prop_write`
  micro 211 -> 215. The row decode costs what the op read did.
- `assign_prop` inlined into the family handler `prop_in` (one call
  level, its prologue and epilogue, less): 211 -> 211.
Neither kept. Per line, the write is the cache key and scope test, the
value's type acceptance, the object slots' borrow flag, the copy and the
old value's release, none above ~10.

### `global`, measured to its ceiling, and warm-up (6 Dec 2026, on 6a0ccd27)

- `global $x` on WordPress is `bind_global_row` 43.8M inclusive (the
  ~85M quoted before counted `bind_global_cached` twice), against C's
  ~7M. Its main-frame proof, removed altogether in a throwaway build
  (incorrect, a ceiling only): WordPress 2,208.9M -> 2,190.0M (-0.86%);
  `global.php` micro 1,126 -> 999 (C 251). A correct memo of the proof
  would win part of that, with a silent wrong value for any missed
  invalidation: not pursued. The rest of the bind is the reference
  itself, which php-src makes too.
- An element read through a `global`'s reference (`$gv['x']`): 184
  instructions (`fetch_dim_key` refuses the reference, then
  `fetch_dim_key_any`), C ~25, mostly the lookup, copy and store
  themselves; restructuring would save ~20-30 of them.
- Warm-up: tapes are built after an op array has run 2-3x its op count,
  counted across requests. WordPress after 8 warm-up rounds instead of
  2: 2,199.2M against 2,208.9M (-0.4%). The measurement is close to
  steady state; warm-up is not the gap. (`target/perfwork/wpprofn.sh`,
  `ROUNDS=n`.)

### Check-free handlers, a ceiling on property reads (6 Dec 2026, on a9af9e53)

The question: how close to C does a handler get once the checks
tape-build time could prove are gone? Measured on `$r = $obj->p`
(`prop_read` micro, JIT off; ours 128, C 49), branch `exp/prop-proto`
(f36c6dbb keeps the sound version).

| step | prop_read |
|---|---|
| head | 128 |
| avoidable checks removed (builtin frame, cache borrow/bounds, alternates, scope, slots borrow/bounds, symbol table; unsound, ceiling only) | 100 |
| that path inlined into `run_tape`, type-ID test skipped | 69 |
| sound version: every check kept, inlined into `run_tape` | 109 |
| C | 49 |

- The handler call protocol (prologue/epilogue, `Br` result and its
  branch back in `run_tape`) is worth about as much as all the checks:
  ~25 instructions an out-of-line handler.
- The checks a correct handler keeps are ~10 of 2-6 instructions each;
  none dominates.
- What separates even the 69 from C's 49: the `Obj` type-ID downcast
  (6), `Option<Value>` slots and the tag-dispatched copy (jump table,
  ~8; C copies 16 bytes and tests one refcounted bit), the CV/slot
  tag tests.
- Scaled to WordPress: `$cv = $obj->p` runs only 9k times a profile.
  `fetch_prop`, `isset_dim_lean` and `fe_fetch_v` (the frequent ones,
  ~0.9M calls) inlined the same way (`target/perfwork/inline3.patch`):
  `isset_dim` 149 -> 138, `prop_read` 128 -> 105, but `fcall`/`mcall`
  +4 (register pressure in `run_tape`); estimated net on WordPress
  ~+0.2%. Not kept.
- WordPress by layer (exclusive, wp206 vs C): hash tables 170M vs 142M,
  allocator 96M vs 49M, strings/mem 49M vs 26M, pcre level; the VM's own
  code 1,705M vs C's 387M (`execute_ex` + `zend_*`). `run_tape` alone is
  275M exclusive; it makes 6.0M out-of-line handler calls a profile.
  The gap is the VM's per-op code, spread over many handlers; removing
  checks or the call protocol one handler at a time gains <0.5% each.
  Closing it needs every frequent handler cheaper at once (a value
  representation with a uniform refcount bit, handlers that tail-call
  the next instead of returning to a loop), which is the redesign, not
  a series of trims.

### Uniform value copies (6 Dec 2026, 2b083c83)

`Value::clone` has been php-src's `ZVAL_COPY` for a while (16 bytes, one
tag-range test, one bit test, one increment: `addref_raw`), but a dozen
copy helpers in the VM (`write_copy`, `clone_value`, `cv_value`,
`push_copy`, `copy_of`, `cached_copy`, ...) still matched each scalar
tag by hand, from when the clone was an out-of-line call. The match
compiles to a jump table in front of the same copy. Replaced by the
clone: `fcall`/`mcall` micros -28, `scall` -16, `prop_write` -9,
`prop_read`/`dim_read` -5/-6. WordPress 2,208.9M -> 2,200.6M (-0.38%),
MediaWiki 1,614.5M -> 1,608.1M (-0.40%), DBAL 7,154.8M -> 7,141.3M
(-0.19%); acceptance passes, gate unchanged.

### Survey of what is left (6 Dec 2026, on c7086da1)

Measured on WordPress (wp208) against C (wpc), per operation:

- Allocator: about as many allocations as C (871k vs ~770k), 96M vs 49M.
  The hot paths are already zend_mm's shape: `__rust_alloc` ~33
  instructions on an attached thread (C `_emalloc_56` ~26), free ~45
  (C ~17, which knows the size class from the call site; ours tests the
  chunk map and the owner). Room ~0.4%, not taken.
- Array frees: about as many as C (280k vs 249k); the per-element
  release loop is already tag-tested in place. Scalar/string arms in
  `gc::release_element` made it slower (+11 a micro iteration).
- Returns: `return_plain` 246 instructions of its own a return (87.6M),
  spread over the CV release loop (~12M), the result move and tests, the
  frame's fields; plus 122M in `release_rooted_cv`, nearly all freeing
  the locals' arrays, which C does too.
- `isset($a[k])`: 113 of its own a call on WordPress (micro 149 vs C
  127): the lookup, ~16 of call protocol, the key test. Spread.
- Calls (`fcall` micro 472 vs C 169): `light_run` 279 a call for a leaf
  `return $a;` (entry tests ~35, argument copies ~25 each, setup ~35,
  return ~60), `run_tape` 157, `call_plain` 49. `FrameStack::last_mut`
  was an out-of-line call (540k a profile): inlined as one index
  (calls -7, `nested` -14; WordPress/MediaWiki/DBAL -0.01..-0.04%).

No single operation holds more than ~1% of WordPress any more; the gap
is the sum of per-op overheads of 1.5-3x across the VM's handlers.

### Tail-call dispatch, measured (6 Dec 2026, branch `exp/tailcall`)

Nightly rustc 1.102 (`#![feature(explicit_tail_calls)]`), built with
`cargo +nightly` into `target/nightly`. The prototype generates, from
`tape_ops!`'s own arm bodies, one function per tape instruction that
ends in `become TC[next.op](st, ctx, ip)` (a table of function
pointers); the rows it does not cover (calls, echo, VM rows) fall back
to the loop core. `BUZZS_TC=1` switches it on, so one binary measures
both. Micros, JIT off, loop mode -> tail-call mode:

| micro | loop | tail calls | + prop fast path in its function |
|---|---|---|---|
| prop_read | 121 | 136 | 113 |
| prop_write | 201 | 216 | |
| dim_read | 119 | 134 | |
| isset_dim | 147 | 175 | |
| coalesce | 225 | 281 | |
| foreach_kv | 825 | 935 | |
| nested | 925 | 1,032 | |

- As-is, every row is slower: each instruction's function still calls
  the out-of-line handler (its prologue and epilogue), and adds its own
  (callee-saved registers, because the slow path calls out) plus the
  table jump: a layer added, not removed.
- With the fast path inside the instruction's function (the sound
  `fetch_prop_to_quick`), `prop_read` 121 -> 113; inlined into the
  loop instead it was 109 (at the cost of +4 on calls). The tail-call
  dispatch costs about what the loop's does: the saving is the
  register-pressure side effect only, ~8-12 instructions an
  instruction where a fast path exists.
- Ceiling for WordPress: ~6M handler calls x ~10 = ~60M (~2.7%), after
  converting every frequent handler to an inline fast path, on a
  nightly toolchain. C's 49 for the same read stays out of reach: what
  remains is the work of the read itself (cache key, class, slot, copy)
  in our data layout.

Not pursued: nightly-only, a rewrite of every handler, for under 3%.

### The JIT on WordPress (6 Dec 2026, on 1758fb7e)

`BUZZS_JIT_DEBUG=1` on the WordPress paths (3 rounds, profiling build):
the trace JIT compiles nothing that matters there. Loops: 26 regions
counted hot, 25 rejected by the planner (rows not whitelisted:
`AssignObjProp`, `FetchObjProp`, `EqLitJmpC/T`, `ConcatCv/T`, calls,
`FramelessQ`, `ClassConst`, `KeyExistsC`, ...). Whole functions: 1,299
attempts refused at the first row that is not an int row, by
`BindGlobalV` 162, `CallInit` 122, `TypeCheckJmpC` 116, `AssignLitC` 94,
`FetchObjProp` 69, `IssetJmpC` 62, `VmOp` 42, `IssetDimL` 42,
`FramelessQ` 40, `StaticProp` 30. Making the JIT count on applications
means machine code for these ~30 row kinds, each with inline guards on
what the run-time caches hold (class address, slot, function) rather
than a call to the interpreter's handler: a call-out per row would only
save dispatch, bounded by the tail-call measurement above (~2.7%). The
specialised form could beat C's interpreter (the property read without
cache-entry loads was 69 even unspecialised), but it is weeks of work
on a 17k-line JIT.

### The optimizer's share (6 Dec 2026, on 6819a45e)

WordPress with `-d opcache.optimization_level=0` against the default:
C 792.4M -> 731.9M (its optimizer saves 7.6%), ours 2,247.0M ->
2,200.4M (2.1%). Our port's output was compared with C's
(`opt_debug_level=0x20000`) over 20 WordPress files: 73,446 ops against
72,521 (+1.3%). The one systematic difference: php-src's compiler
(`zend_compile_binary_op`) emits `TYPE_CHECK` for `===`/`!==` against
`null`/`false`/`true`; ours does so for `=== null` only (our 8-bit type
mask cannot say `false` alone). Not a speed lever: the tape's literal
comparison row costs what the fused type check does (`if ($x !==
false)` 49 instructions an iteration, `if (!is_bool($x))` 48). It only
makes our opcache dumps differ from C's (no php-src test covers it). So
the optimizer is not where the gap is either: C's handlers do the same
ops at a third of our cost.

### What the loop JIT's rows are worth (6 Dec 2026, on a35af4ae)

The same micros with the trace JIT on (`BUZZS_JIT=1`; the loop is hot,
so the whole loop is machine code), instructions an iteration above the
empty loop:

| micro | interpreter | loop JIT | C |
|---|---|---|---|
| prop_read | 123 | 31 | 49 |
| prop_write | 203 | 24 | 62 |
| dim_read | 121 | 85 | — |
| isset_dim | 149 | 141 | 127 |

The JIT's property rows (inline class/slot guards, no handler call)
beat C's interpreter by 1.6-2.6x; rows it runs by calling the
interpreter's handler (`isset`, most dims) gain only the dispatch. So
native rows with inline cache guards are the lever, as estimated; what
keeps them off WordPress is that they exist only inside hot loops,
which WordPress barely has. A method JIT (whole functions, compiled
after N calls) reusing these row emitters, with native forms for the
blockers listed above (`global`, calls, type checks, literal
assignments, `isset`), is the path to parity or better.

### Calls under the loop JIT, and an unplanned-site fix (6 Dec 2026, 18d97643)

Calls with the JIT on (`BUZZS_JIT=1`, the default), instructions an
iteration: `getter` 38 (inlined into the compiled loop; JIT off 365,
C 182), `mcallp` 50 (917), `fcall` 476 (465: `f2($x, $y)` with a string
is not inlined), `nested` 866 (855). Inlined into a trace, a method call
beats C by ~5x: the method-JIT route keeps that for hot functions.

`mcall` was 1,287 with the JIT on against 500 off: a method short
enough for the frameless accessor path never reached `jit::native_call`,
the only counter of the JIT's compile-whole decision, so it stayed
undecided; `plan_store` leaves an undecided callee's sites unplanned, so
every call paid the plan attempt and the accessor scan. 18d97643 counts
the accessor's calls as non-int ones (`not_int_argument`): 1,287 -> 511.
WordPress/MediaWiki/DBAL unchanged (-0.0..-0.02%; no such site on their
paths).

The JIT's net on the applications: WordPress 2,196.8M with it off
against 2,200.4M on (+0.16%), MediaWiki 1,603.0M against 1,607.6M
(+0.29%), nearly all `run_tape` (the instantiation with the back-edge
hook). Not chased.

### Method JIT: what the trace planner's rows cover (6 Dec 2026, branch `exp/jit-cover`)

`BUZZS_JIT_COVER=1` (experimental branch) scans each function's tape
once, on its 50th entry (run-time caches warm), as one region from its
first row to its last, with the loop planner's own row planners, and
prints every row they have no code for. WordPress, 6 rounds of the four
paths:

- 1,260 functions audited; **22 coverable whole** (1.7%). Of the 410
  entered 1,000+ times, 7.
- Missing row kinds per function: 1 kind in 73 functions, 2 in 279,
  3 in 199, 4 in 144, 5 in 123, 6+ in 423.
- By functions containing the kind: calls (`CallInit` 1,098, `CallSend`
  1,040: the planner only inlines leaf callees), `Ext` 561, `VmOp` 378,
  `EqLitJmpC/T` 232/169, `FetchObjProp` 217 (refused where its cache or
  shape does not fit), `BindGlobalV` 204, `AssignObjProp` 133,
  `AssignDimC/IC` 127/112, `UnaryT` 126, `TypeCheckX` 100, then a long
  tail (`FramelessQ`, dims, constants, `RopeT`, `FeFree*`, ...).

So the gate to a method JIT is not more row kinds first: it is real
(non-inlined) calls from compiled code, in 87% of functions, which
needs a call protocol from machine code into the interpreter's frames
and back (frame push, argument stores, resumption after a callee that
throws or is itself interpreted). With that, 30-40 row kinds bring the
hot functions in. Estimate: the call protocol 1-2 weeks, the rows
several more. Not started.

### Method JIT, step 1 designed: calls out of machine code (6 Dec 2026)

What exists to build on: the trace's memory model (every slot written
through, so any row boundary is a valid interpreter state), helper rows
with the VM at hand (`TRACE_VM`, `jit_row_vm_read`), and nested
executions that run a user function's body on the tape and return its
value (`Vm::run_base_on_tape`, `return_plain::<true>`,
`tape_base_value`: the path native code already uses for callbacks).

The protocol, as a new row class `C_UCALL` covering a call site's
`CallInit`, `CallSend`s and `DoCall`:

1. Machine code stores nothing extra: the arguments are slots already.
   It calls one helper `jit_row_ucall(frame, row)`.
2. The helper does what `run_call` + `call_plain` do for the site's call
   plan (prepare, arguments into the pooled frame, push), then runs the
   callee as a nested execution with `tape_base` set (so the callee's
   own hot calls stay on the tape, and a JIT-compiled callee runs its
   own machine code), and stores the result into the site's temporary.
3. Answers: 0 done (continue at the next row); 1 declined before
   anything happened (side exit to the `CallInit`, the interpreter makes
   the call: unplanned site, by-reference arguments, generators,
   observers, a full stack); 2 threw after the call began (a new exit
   kind, `Target::Throw(at)`: the trace returns with the exception left
   pending in the VM and the frame's `ip` at the `DoCall`, and
   `back_edge`/`run_tape` hand it to the usual unwinding, which finds the
   same frames and the same live temporaries as an interpreted call).
4. Safe point after the call, as `run_tape` polls after a call.

Costs and limits: one native stack frame per nested call level (C's
internal callbacks have the same; the existing stack limit check
applies); a callee that `exit()`s or yields leaves through answer 2's
path. Nothing observable changes: the frames pushed are the
interpreter's own, so backtraces, `debug_backtrace()`, `func_get_args()`
and destructor order are the same.

First milestone, measurable alone: `C_UCALL` in loops (the trace
planner refuses any non-inlinable call today: `CallInit` in 25 of the 26
hot WordPress regions). Then the compile-whole entry (region = function
body, entered from `call_plain`'s planned call after N calls) on top.

Coverage curve from the same audit (WordPress, functions coverable whole
by the loop planner's rows plus the kinds added, in order of how many
functions contain them; hot = entered 1,000+ times, of 410):

| added | coverable | hot |
|---|---|---|
| nothing (today) | 22 | 7 |
| calls (`C_UCALL`) | 268 | 54 |
| + `Ext` | 359 | 84 |
| + 5 kinds (to `BindGlobalV`) | 496 | 123 |
| + 13 kinds | 637 | 163 |
| + 21 kinds | 791 | 228 |
| + 29 kinds | 940 | 281 |
| + 40 kinds | 1,113 | 347 |

Calls alone multiply the coverable functions by 12; half the hot ones
need about 25 further row kinds. (Counts are functions, not time: the
next measurement would weigh each by its share of the profile.)

### Step 1 measured before building it (6 Dec 2026)

The first milestone was to be measurable alone, so its best case was
measured first. `nonleaf` (a loop calling `f($x, $y)`, which calls
`g($a)`: the planner refuses `f`) costs 1,085 instructions an iteration
with the JIT off, 1,096 with it on, and 329 under C. Nearly all of it
is the two calls themselves: `call_plain` and `light_run` for the calls,
and `return_plain` for the returns. A `C_UCALL` row runs those same
paths through its helper (`call_pending_ex`), so it saves only the
loop's own dispatch, about 10 instructions of the 1,085. On WordPress
it saves less: the 25 refused regions also hold `BindGlobalV`,
`TypeCheckJmpC`, `AssignLitC` and `FetchObjProp` rows. Step 1 is
groundwork for the compiled function bodies of the whole method JIT, not
a speed step of its own, and it was not built.

Where the calls' time goes on WordPress (chain 210 profile, 2,200.4M):

| function | self | calls | per call |
|---|---|---|---|
| `Vm::return_plain` | 87.6M | 358k | 245 (plus 122.6M under `release_rooted_cv`, 97M of it array and object frees) |
| `calls::call_plain` | 70.3M | | |
| `tape::run_call` (builtin call sites) | 34.2M | 365k | 94, of which ~15 prologue |
| `calls::ready_frame_slow` | 16.1M | 254k | 63 (frame of another function: two thirds of calls) |

Together with the smaller helpers, call and return code is ~12% of
WordPress. A plain call with the JIT off costs 465 instructions (`fcall`;
C 169). The cost is spread across these functions' many lines: per-CV
release tests, cache tests, prologues. No one line is worth a change of
its own. Halving it means not running these generic paths per call:
compiled callers and callees that agree on where the arguments and the
result are (the method JIT), or a callee frame laid out by the compiler
so that entry and exit become a few stores. Both are the multi-week
redesign described above.

### What a JIT buys on WordPress: C's own, measured (6 Dec 2026)

Same four warm requests, `wpprof.sh` under callgrind, C PHP 8.5:
`opcache.jit=disable` 731.1M, `opcache.jit=tracing` (64M buffer) 605.2M.
C's tracing JIT, years of work over an interpreter already 3x
faster than ours, saves 17% on WordPress. Its machine code still calls
the same runtime helpers for calls, arrays, strings and properties.
Ours would too. A method JIT of ours could gain more than 17%, because
its native rows skip our heavier handler entry (the loop JIT's
prop_read 31 against the handler's 123). But WordPress at 2,200M is 3x
C without its JIT. Even a 40% gain (beyond what C reaches) leaves 1,320M,
1.8x C. The JIT cannot close the gap by itself. The per-op cost of the
interpreter and the runtime helpers is the gap, and any JIT keeps
calling those helpers.

Calls measured the same way (`nonleaf`, real frame for `f`): entry
(`call_plain`/`call_planned`) ~236 instructions, return (`return_plain`)
~206, against C's 329 for the micro's two calls together. Both are already
one specialised sequence each, with the cost flat across their lines
(prologue and spills ~17 a call). No restructuring in Rust found more
than ~1%.

### Top WordPress functions against C's (6 Dec 2026, chain 210 vs C JIT off)

| ours | M | per call | C counterpart | M |
|---|---|---|---|---|
| `isset_dim_lean` | 45.2 | 113 (400k) | ISSET_ISEMPTY_DIM handlers (+ part of `zend_hash_find`) | ~23 |
| `bind_global_cached` | 38.8 | 224 (173k) | BIND_GLOBAL, inside `execute_ex` | small |
| alloc + dealloc | 82.0 | | `_emalloc`/`_efree`/`_emalloc_56` | 32.3 |
| `HashTable::clone` | 25.2 | | `zend_array_dup` | 16.9 |
| `in_array_identical` | 15.6 | | `_php_search_array` + `zend_is_identical` | 45.5 (ours better) |

`isset_dim_lean` is C's algorithm already (one lookup with the stored
hash, a type test): the extra ~50 a call is spread across its lines (CV
tag match 9, prologue 7, ...). `bind_global_cached` is 224 a call
because our main-script variables are not views into the global table,
as C's are (IS_INDIRECT): each bind proves that the main frame's
variable of that name is undefined or shares the reference. That takes
the global-scope frame from a hint, compares the stores and the code,
looks up the cached CV index and compares names. A design where the
main frame's CVs live in the global table (C's layout) removes the proof
along with `sync_cvs_to_symtab`, but touches every main-frame CV access.
The `global` micro (a call, `global $gv`, `$gv['x']`, return) is 1,110
against C's 251: bind 235, return 182, call 151, the element read
through the reference 175 (`fetch_dim_key_any`: the lean row takes no
reference).

### Statics through the GOT: a non-PIE build (6 Dec 2026)

The release `php` (PIE, linked by rust-lld) holds 216,890 loads through
the GOT in its 5.57M instructions. LLVM reaches every static defined in
another crate through its GOT slot (`mov slot(%rip),%r; mov (%r),...`),
and the linker does not fold the extra load. The allocator's free path
alone has three of them (`THREADED`, `SIZE_INFO`, `CHUNK_MAP`). GCC
building C PHP as a PIE assumes the executable's own globals are local
and reaches them directly. The same code built with
`RUSTFLAGS="-C relocation-model=static"` (`--target
x86_64-unknown-linux-gnu`, `CARGO_TARGET_DIR=target/nopie`) leaves
25,513 GOT loads:

| | PIE | non-PIE | |
|---|---|---|---|
| Zend/bench.php (JIT off) | 8,558M | 8,128M | -5.0% |
| WordPress (4 requests) | 2,200.4M | 2,132.1M | -3.1% |
| MediaWiki (3 requests) | 1,607.6M | 1,564.8M | -2.7% |
| micros fcall / global / prop_read / isset_dim / concat | 465 / 1,110 / 123 / 149 / 480 | 449 / 1,089 / 120 / 144 / 471 | -2..-3.5% |

The costs:
- Without PIE, the executable's image loses ASLR, a hardening Ubuntu
  applies to its own `php`.
- The flag must not reach `php-sapi-apache2` (a cdylib: mod_php needs
  PIC) or proc-macros. A workspace `rustflags` setting does reach them,
  so it needs either per-binary builds with `--target` (cargo applies
  `RUSTFLAGS` only to target artefacts then) or a build script.
- Nightly's `-Z direct-access-external-data=yes` would keep PIE and remove
  the GOT loads; it is not available on the stable toolchain.

Not landed: the build change and the hardening trade are the owner's
call. DBAL, acceptance and the PHPT gate have not been run on the
non-PIE build.

Where the non-PIE gain comes from (measured after): not the GOT. The
GOT slots are almost all function addresses (`call *slot(%rip)`, the
same instruction count as a direct call). Data loads through the GOT are
~5.8k sites. Nightly's `-Z direct-access-external-data=yes` (PIE kept)
leaves 191,538 GOT references and bench.php at 8,551M (8,558M before):
no gain. The gain is in `match` jump tables. In a PIE each takes `lea
table(%rip)`, `movslq (table,idx,4)`, `add`, `jmp *%r` (6,085 such
indirect jumps in the release binary). Without PIE 5,373 of them are one
`jmp *table(,idx,8)`. Our dispatch and value-tag `match`es are such
tables throughout. C's VM dispatches through the handler address each
opline holds and takes the table cost far less often. Keeping PIE and
getting most of the gain would mean the hottest `match`es (the tape
dispatch first) jumping through stored addresses instead of a table. No
compiler option makes PIC jump tables absolute. Fat LTO (which would make
statics internal) needs more than 8 GB for the link here and was not
measured.

Per function, PIE minus non-PIE on WordPress (68.2M in all): `run_tape`
26.3M (the `match inst.op` dispatch), `drop_glue::<Value>` 7.5M (the
tag `match`), `__rust_dealloc`/`__rust_alloc` 6.1M, `free_array_with`
4.0M, then ~1M each in `return_plain`, `step_ext`, `run_call`, `Vm::run`,
`type_check_jmp_cv`. Stable Rust cannot jump to a stored address inside
a function, so with PIE kept every `match` pays the table form. The way
around it is threaded handlers (function pointers, ideally tail calls),
measured earlier in this document as slower on stable and ~2.7% at best
on nightly. Recovering this gain with PIE kept is therefore not cheap. The
non-PIE build is the practical form of it.

Opt-in since 6 Dec 2026: `scripts/nopie-build.sh` (output in
`target/nopie/x86_64-unknown-linux-gnu/release/`) and
`ACCEPTANCE_BUILD=nopie scripts/acceptance.sh`. Verified on that build:
acceptance PASS (all workloads), DBAL 7,137.3M -> 6,927.1M (-2.9%), PHPT
gate 12,630 tests with one change: `Zend/tests/zend_mm_chunk_alloc_mmap_failure.phpt`
runs only on non-PIE builds and failed. Our address-space cap set the
hard `RLIMIT_AS` too, so the test's `posix_setrlimit()` could not raise it.
`memcap::limit_memory` now lowers the soft limit only and keeps the
inherited hard limit, as C (which sets no cap) reports it. The test
passes, and `posix_getrlimit()` shows the hard limit C shows on PIE builds
too.

### The dispatch in machine code (6 Dec 2026, release PIE)

`run_tape` (62 KB) has one central dispatch: `movzwl (%rcx),%eax; lea
table(%rip),%rdx; movslq (%rdx,%rax,4),%rcx; add %rdx,%rcx; jmp *%rcx`,
and every handler arm jumps back to it. Per op that is 5 instructions plus
the jump back, against C's `jmp *opline->handler` (one load and one jump,
replicated in each handler). Without PIE the table costs two (`movzwl;
jmp *table(,%rax,8)`). Stable Rust has no way to reach C's form: no
computed goto, no way to put a label's address into the tape, no
guaranteed tail calls (`become` is nightly; measured in this document at
~2.7% WordPress for a full rewrite). An interpreter-core redesign on
stable Rust therefore cannot change the dispatch shape. What it can change
is what each handler does, which this document has worked through op by
op. The remaining structural levers are the non-PIE build (opt-in) and
generated machine code (the JIT, bounded above).

### Fresh PGO profile, and PGO with non-PIE (6 Dec 2026)

`PGO_KEEP=1 scripts/pgo-build.sh` at 836182f8: Zend/bench.php 8,558M ->
7,774M (-9.2%), WordPress 2,200.4M -> 2,088.1M (-5.1%). The same profile
applied to the non-PIE build (`--target x86_64-unknown-linux-gnu`,
`-C relocation-model=static`) gave 8,171M / 2,131.2M, the non-PIE figure
without any PGO gain. The profile did not match. A build with `--target`
has other symbol hashes than the profiled one built without it, so no
function found its counts. Combining the two needs the training build
made the same way (`pgo-build.sh` taught to build non-PIE with `--target`
in both of its builds); not measured yet.

PGO and non-PIE combined (`PGO_NOPIE=1 scripts/pgo-build.sh`, both
stages built with `--target` and the static model; same training):
Zend/bench.php 7,399M (-13.5% against 8,558M plain), WordPress 2,033.5M
(-7.6%), MediaWiki 1,506.5M (-6.3%). The gains add up: PGO alone
-9.2% / -5.1%, non-PIE alone -5.0% / -3.1% / -2.7%.
Verified on the combined build: acceptance PASS (all workloads), DBAL
tests/Platforms 7,137.3M -> 6,426.8M (-10.0%; DBAL's suite is part of
the PGO training, so this figure is flattered), PHPT gate 12,630 tests
with no new failure (the only change: `zend_mm_chunk_alloc_mmap_failure.phpt`
SKIP -> PASS, as it runs on non-PIE builds only).

## Stage 3.5 restarted: where a non-leaf call goes today (7 Dec 2026, `perf/vm-stack` off 0cd0a5bf)

Micros in `/tmp/vs/` (`mi.sh BIN`; JIT off, 200,000 calls, loop
subtracted). `g($x, $y)` and `$o->m($x, $y)` are non-leaf (a call in a
branch never taken), so they take the planned call, not the light frame:

| | ours | C 8.5 |
|---|---|---|
| `f2($x, $y)` (leaf, light frame) | 473 | 169 |
| `g($x, $y)` (non-leaf) | 728 | 242 |
| `$o->m($x, $y)` (non-leaf method) | 852 | 294 |

Profiling build, callgrind, `g()` per call (708 under `run_tape`):

| Part | Instructions |
|---|---|
| `call_plain`: plan slot lookup, `RefCell` borrow, leaf/getter/observer/depth tests | ~86 |
| `call_plain`: argument tests 23, copies 13, `enter` 17, inlined accessors and slice views ~98 | ~151 |
| `return_plain`: the frame's release (`release_plain`, `pop_cleared_top`: Frame methods) | ~65 |
| `return_plain`: placement tests, result slot, return type test, value move | ~138 |
| `run_tape`: the rows (caller's call row, the callee's 5 ops) | ~91 |
| `run_tape`: inlined helpers around the rows and the switch | ~137 |
| `run_tape`: the frame switch (`take_up`, the `WHY_CALL`/`WHY_EXIT` arms) | ~40 |

The frame's own storage work, the part a VM stack replaces (readying,
which is one test for a same-function call, `enter`, the release, the
pop), is about **100 of 708**. The proposed first cut (planned calls'
blocks on a VM stack, the pool kept as fallback) is the 2b prototype
again, which measured f 520 -> 574: a bump, the slot initialisation and
the lower cost more than the pool's one-test readying. It would not
measure the stage's claimed gain, so it was not built.

What 3.5 would really have to remove is the protocol around the storage:
the plan lookup and guards on entry (~86), the return's placement and
type tests (~138), the helper code around the rows and the switch
(~180). Those come from the call being made *by the interpreter for the
interpreter* (every call re-proves what the site already knew), not from
where the slots live. The same holds for compiled code: a JIT-to-JIT call
would check the callee once at compile time and keep the frame pointer
in a register, so it needs the cheap frame header but none of the
protocol above.

Revised order:
1. A call protocol in which the plan's tests are proven once per site
   (callee identity, argument kinds, return type taking the value) and
   the call row carries the result: the interpreter's planned call
   shrinks to the copies, `enter` and the switch. Measurable on `g()`
   alone, no storage change.
2. Then the block stack (3.5 as designed), when the protocol no longer
   dominates and the storage's ~100 is the bulk of what is left.

### Protocol cuts, first round (7 Dec 2026, `perf/vm-stack`)

| Commit | What | leaf / g() / m() | Laravel routes / tests |
|---|---|---|---|
| base 0cd0a5bf | | 465 / 708 / 832 | 707.01M / 1,247.67M |
| 96dd1281 | `call_plain` takes the plan slot `run_tape`'s site test found | 454 / 697 / 820 | -0.13M / -0.20M |
| 46b1553f | the plan borrowed once (the test hands its `Ref` over); `take_up` skips `usable` for a frame a planned call entered (`fresh` already assumed it) and polls `run_tape`'s flag (`zts`: no thread-local per switch) | 437 / 681 / 805 | -0.21M / -0.25M |

Per-line profiles of what is left show no item above ~12 instructions:
the call's entry is a prologue/epilogue (~20) and a dozen guards of 2-6
each; the return's checks are ~25 tests of 1-4 each plus the slot
releases (~21, C does those too). Cuts of this kind may take another
50-80 per call. The rest is structural: each planned call and return
leaves `run_core` (`Out`, the `why` match), runs out-of-line protocol
functions, rebuilds `St` and enters the core again. A call row that
stays inside the core (the callee's bases derived from a frame pointer,
the plan's tests proven per site) is where the VM-stack work and a
JIT-to-JIT call meet.

### Calls switched inside the core: measured, slower (7 Dec 2026, `exp/core-calls` 4f97544c)

Tried: a planned call row and a plain return made from inside
`run_core` (`call_in_core`, `return_in_core`: `call_plain` /
`return_plain`, then `take_up`, then the core's `St` swapped for the new
frame's), so that a call never leaves the core. `run_tape` follows a
frame switched in the core by comparing the top frame with its own.

| | 46b1553f | in-core |
|---|---|---|
| leaf / g() / m() | 437 / 681 / 805 | 471 / 768 / 892 |
| empty loop, per iteration | | +3 (`mut st`: the core's state became loop-carried) |
| `run_tape` self, g() per call | 279 | 187 |
| `call_in_core` + `return_in_core` self | | 89 + 93 |

So leaving and re-entering the core costs only ~46 instructions per
switch (~92 per call): the core's exit, `Out`, the `why` match and
rebuilding `St`. The out-of-line helpers cost twice that, because they
redo the plan lookup and `take_up` without `run_tape`'s registers and
pay their own prologue and a result through memory. Inlining them into
the core would put their registers on every row (the earlier inlining
experiments: +4 a call, ~+0.2% WP). Not pursued.

What this settles: the "structural" part (leaving the core per call) is
at most ~92 of g()'s 681. The bulk is inside `call_plain` (~221) and
`return_plain` (~203): setting up and releasing the frame's fields and
the per-call guards. That is the work a slim block header (3.5) and
per-site proofs remove, so 3.5 goes back to being the next step, with
the header kept to what C's `zend_execute_data` holds.

### Stage 3.5's premise checked at instruction level (7 Dec 2026)

Instruction-level callgrind of the release build (`--dump-instr=yes`
joined with `objdump`; script `/tmp/vs/insprof.py CG BIN FUNC`), `g()`
per call at 46b1553f:

* `call_plain` (221): prologue/epilogue 22; guards ~45 (observer, depth,
  getter, leaf, fetches, kind, typed, all_cv, defaults, bound, the pool's
  bounds); the argument test loop ~12 and copy loop ~20 per argument
  (bounds test, tag test, refcount test, a copy through the stack). The
  **frame header writes are ~10 stores** (`ret`, `ip`, call state, the
  released mark, the caller's `ip`, the depth): already C's count.
* `return_plain` (203): prologue/epilogue 15; placement and
  `plain_releasable` guards ~40; the result move ~15; the temporaries'
  and variables' release loops ~35 (C frees the variables too); the
  header's release ~25 (scopes, `$this`/closure tests, `ip`, `ret`,
  state, the pop).

So a slimmer header cannot give the −20% to −50% the stage was costed
at: the header is ~35 of 681. What is left over C is guards that re-prove
per call what the site knows, out-of-line prologues, and indirection
(VM -> frame vector -> boxed frame -> slot pointers). The bump-allocated
block stack would save the frame vector's indexing (~8 per side) at
best. Stage 3.5 as designed is therefore shelved; the lever is
specialising the protocol per site shape.

First such cut, `call_simple` (a plan's shape settled when it is made:
a function, variables only, no types/defaults/variadics/fetches/getter):
g() 681 -> 620; methods and leaves unchanged; Laravel +0.003% (its calls
are methods: noise or layout).
WordPress (4 warm requests, php-server, two rounds): 2,188.17M ->
2,186.26M (**−0.087%**). Next of the same kind: a `simple` method plan
(receiver a variable or `$this`, the plan's class, borrowed scopes),
which is where Laravel's and MediaWiki's planned calls are; then the
return's guards settled per frame shape in the same way.

### `call_simple_method` (7 Dec 2026)

The same shape settled for methods: receiver a variable or `$this`, the
method with a scope, arguments variables only, no types, defaults,
variadics, fetches or getter. The receiver's class is compared with the
plan's; another class is handed to `call_planned` (which knows the
plan's other classes), so polymorphic sites lose nothing. `$this` is set
with the scopes borrowed, as the general path does.

| | before | after |
|---|---|---|
| `$o->m($x, $y)` / `$this->m($x, $y)` | 807 / 791 | 724 / 708 |
| Laravel route:list / PHPUnit | 706.64M / 1,247.15M | 706.42M / 1,246.86M (−0.03% / −0.023%) |
| WordPress, 4 warm requests | 2,186.26M | 2,184.90M (−0.06%; valid, see the second correction below) |

Test: `crates/php-vm/tests/simple_calls.rs` (copy-on-write arguments,
reference and undefined arguments, recursion, four classes at one site,
`$this` receivers, a private method, a receiver turning `null`,
destructor order), output from PHP 8.5.

Left on the call side: method plans with literal or temporary
arguments, and typed parameters (a per-plan "types accept the kinds seen"
proof would need the argument kinds guarded, which the copy loop's tag
test can do). On the return side, the guards (~40) and the header's
release (~25) are the next candidates for the same treatment: a frame
entered by a simple call knows it has no closure, no extra arguments and
borrowed scopes.

### Correction, and `call_plain` without a prologue (7 Dec 2026)

Commit a3654fc8 announced `call_simple_method` but held only its test:
a clean-up after `cargo fmt` reverted `calls.rs` before it was staged.
Its micro, Laravel and PHPT figures were taken from the build before the
revert and stand; its WordPress figure compared two builds of the same
source and is void. (Second correction below: it was not.)

The code landed again together with a thin `call_plain`: with the
general path inlined into it, its prologue and epilogue cost every
planned call ~16 instructions around two tests and a tail jump. It is
now tests and tail calls into `call_leaf`, `call_simple`,
`call_simple_method` and `call_general` (6 instructions).

| | 46b1553f | now |
|---|---|---|
| leaf / g() / m() / `$this->m()` | 437 / 681 / 805 / 789 | 431 / 601 / 703 / 687 |
| Laravel route:list / PHPUnit (two rounds) | 706.62M / 1,247.11M | 706.37M / 1,246.79M (−0.035% / −0.026%) |
| WordPress, three rounds each (means) | 2,188.56M | 2,184.70M (**−0.18%**; `call_simple` alone 2,186.31M) |

`call_simple` itself is 133 instructions per call (entry/exit 16,
guards ~14, ~11 per argument checked, ~16 per argument copied, header
~15): the call side is at this design's floor. Left: `return_plain`
(~200: placement and releasable guards ~40, result ~15, slot releases
~35, header release ~25, entry/exit 15) and the two frame switches in
`run_tape` (~140 with `take_up`). A return-side shape bit was costed and
dropped: the return-type lookup it would skip is ~8 instructions against
a ~3-instruction bit test.

### Second correction: `php-server` is a `php-cli` binary (7 Dec 2026)

`cargo build --release -p php-cli-server` does not relink
`target/release/php-server`: that executable belongs to the `php-cli`
crate (`crates/php-cli/Cargo.toml`). Every WordPress server above was
copied after a build of `-p php-cli-server`, so each one was whatever
the last `-p php-cli` release build had linked:

* "Protocol cuts, first round": `srv-base` and `srv-new` are the same
  file (`cmp`). Its WordPress line (+0.006%) is void.
* `call_simple` (−0.087%) and `call_simple_method` (−0.06%): each server
  came from the `php-cli` build of the code measured, so both stand; the
  "same source differs by 1.1–1.6M" claim above is withdrawn.
* The three-round comparison (2,188.56M -> 2,184.70M, −0.18%) stands:
  `srv-fin` was built with `-p php-cli`.

Build servers with `cargo build --release -p php-cli`.

### Simple shapes widened: literals, no arguments, defaults (7 Dec 2026)

A census of the planned calls that still took the general path on
WordPress (a throwaway counter in `call_general`, 24 warm requests,
1.26M calls) showed the simple shapes missing most of them for reasons
the shapes can carry: literal arguments (197k function calls, 104k with
defaults too), no argument at all (`all_cv` is false for none: 110k
`$this->m()`, 70k `f()`), defaults filled in (55k + 42k + 25k). Other
large groups, not covered yet: `self::`/`parent::` static calls (114k
+ 53k with fetches), fetched arguments (111k), variadics (109k), method
calls on a temporary receiver (86k + 20k).

The shapes now take arguments that are variables or literals (or none)
and bind the plan's defaults as `call_planned` does. The per-argument
kind test cost a two-variable call ~20 instructions, so all-variable
plans keep their own loops (`Plan::all_cv`).

| | before | after |
|---|---|---|
| leaf / g() / m() / `$this->m()` | 431 / 601 / 703 / 687 | 431 / 605 / 713 / 697 |
| Laravel route:list / PHPUnit (two rounds) | 706.38M / 1,246.79M | 706.25M / 1,246.62M |
| WordPress, three rounds (means) | 2,184.81M | 2,176.31M (**−0.39%**) |

The micros pay 4-10 for the defaults test and layout; the apps gain from
coverage. Test: the second case of `crates/php-vm/tests/simple_calls.rs`.
PHPT with `BUZZS_JIT_HOT=1` showed 2-3 load-dependent failures (OOM
tests, `runtime_compile_time_binary_operands`), different from run to
run, all passing alone.

Next by the census: `self::`/`parent::` static calls (no receiver,
borrowed scopes: `plan_static_handles`), then temporary receivers.

### Static calls take a simple shape too (7 Dec 2026)

`Name::m()`, `self::`, `parent::` and `static::` calls with variable or
literal arguments (the census's 114k `self::` group) now go through
`call_simple_static`: the handles from `plan_static_handles` (counted,
as the general path takes them: no new lifetime argument), the
arguments and defaults as for `call_simple`, without `call_planned`'s
other guards. The three shape flags became one `Shape` enum worked out
by `simple_shape` (one match in `call_nonleaf`).

| | before | after | C |
|---|---|---|---|
| `self::s($x, $y)` | 821 | 725 | 315 |
| Laravel route:list / PHPUnit (two rounds) | 706.25M / 1,246.61M | 706.08M / 1,246.36M |
| WordPress, three rounds (means) | 2,176.29M | 2,174.13M (**−0.10%**) |

Test: the third case of `crates/php-vm/tests/simple_calls.rs` (late
static binding forwarded by `self::`/`parent::`/`static::`, `parent::`
instance calls with `$this`, one site reached from three classes,
static variables, an instance method called statically).

Over the day (base 0cd0a5bf -> now): WordPress 2,188.0M -> 2,174.1M
(−0.64%); g() 708 -> 605, m() 832 -> 712, `self::s()` 821 -> 725.
Next by the census: temporary receivers (`a()->m()`, ~106k), then
fetched arguments (~111k) and variadics (~109k).

### Temporary receivers: measured, not landed (7 Dec 2026, `exp/tmp-receiver`)

`a()->m()` / `(new D)->m()` with simple arguments through
`call_simple_method::<true>` (`Shape::MethodTmp`: an instantiation of
its own, the receiver's handle cloned into the frame and the temporary
released after, which runs nothing). Correct (destructor at the return,
before the result is used, as in C: test case on the branch), and the
micro gains (temporary receiver 715 -> 656). But the apps do not:
WordPress −0.88M / −0.63M / −0.06M (mean −0.5M, one binary's own spread),
Laravel flat, and `$this->m()` 698 -> 705 (layout). The census's 106k
calls are over 24 requests: ~18k in the four measured, at ~60 each
~1M at best. Not landed. Next by the census: fetched arguments and
variadics, larger groups whose per-call saving is larger too.

### Place arguments take the simple shapes (7 Dec 2026)

Census of `call_general` on the current code (24 warm WordPress
requests): 440k calls left of 1.26M before the simple shapes. Largest
groups: functions with a place argument 119k, variadic functions 106k,
temporary receivers 86k, `self::`/`parent::` with a place argument 53k.

Function and static calls whose arguments include places
(`f($a['k'])`, `f($this->p)`, `self::s($this->p)`) now take
`Shape::FunctionFetch` / `Shape::StaticFetch`: the places read first by
`Frame::send_place_hit`, in `call_planned`'s order (a read may release
a consumed temporary), into a buffer that only the fetching entry
points allocate. With the buffer in the shared function, the plain
shapes paid ~80 instructions a call for its setup and drop, so the body
is `inline(always)` with an `Option` buffer and four out-of-line entry
points.

| | before | after |
|---|---|---|
| `g($arr['k'], $y)` | 916 | 822 |
| g() / m() / `self::s()` | 608 / 714 / 724 | 608 / 714 / 724 |
| Laravel route:list / PHPUnit (two rounds) | 706.08M / 1,246.32M | 706.06M / 1,246.34M |
| WordPress, three rounds (means) | 2,174.02M | 2,171.10M (**−0.14%**) |

Test: the fifth case of `simple_calls.rs` (elements, properties, nested
dimensions, `$this->p` to functions and `self::`/`static::`, an
undefined key or property with its warning, `__get`, `ArrayAccess`,
string offsets, a reference element).

Day total (0cd0a5bf -> now): WordPress 2,188.0M -> 2,171.1M (−0.77%).
Next: variadic functions (106k).

### Variadic calls take the simple shapes (7 Dec 2026)

The census's second group (106k `fn+variadic`): the shapes no longer
require `bound == n`; after `set_entered` the extras go to the argument
buffer by `variadic_extras_of`, as in `call_planned`.

| | before | after |
|---|---|---|
| `v($x, $y, $x)` (`function v($a, ...$r)`) | 1,697 | 1,613 (C: the array is built by `RECV_VARIADIC` in both) |
| g() / m() / `self::s()` | 608 / 714 / 724 | 611 / 717 / 727 (the extras test) |
| Laravel route:list / PHPUnit (two rounds) | 706.06M / 1,246.30M | 706.08M / 1,246.36M (+0.005%) |
| WordPress, three rounds (means) | 2,171.53M | 2,168.89M (**−0.12%**) |

A variadic call's cost is mostly building `...$r` (RECV_VARIADIC and
the buffer), not the call. Test: the sixth case of `simple_calls.rs`.

Day total (0cd0a5bf -> now): WordPress 2,188.0M -> 2,168.9M (−0.87%);
Laravel route:list 707.01M -> 706.08M (−0.13%), PHPUnit 1,247.67M ->
1,246.36M (−0.11%).

### The return side, instruction by instruction (7 Dec 2026)

`return_plain` for g() is 203 instructions: prologue/epilogue 15;
placement and observer 8; the frame lookup with bounds 6;
`plain_releasable` 10; the result slot 8; the return-type lookup 7; the
operand dispatch 5; the value test and move ~22; the temporaries ~25
and variables ~26 released (C frees its variables too); `$this`,
closure, extra arguments and scopes ~16; the header stores 3; the pop
~9. No item is above ~25, and the large ones are work C does too.

Landed: the pop stores the count `return_plain` already knows
(`FrameStack::pop_cleared_at`) instead of reloading and testing it
(the release runs code the compiler cannot see through). Micros −1 per
call; WordPress 2,168.91M -> 2,168.22M (−0.03%, three rounds, every one
lower).

Costed and not built: a "no return type" call-state bit set by the
simple shapes (saves ~5 on the return, costs ~2 on the call); an
unguarded plan borrow on the call (~5, needs an unsafe argument that no
mutation of the site's plan slot can happen during the call); caching
the caller's tape across a call in `run_tape` (run-long locals there
cost WP +1.2% before). Together under ~0.1% of WordPress.

Conclusion of the day: the call/return protocol is at its floor for
this design (g() 611 vs C 242; the rest is spread over ~30 items of
3-25 instructions each, on both sides and in the two frame switches).
The remaining gap is the interpreter's per-op overhead and the
protocol's structure, which a call made from machine code into machine
code (the method JIT's prerequisite) would replace as a whole.

### Per-op candidates on WordPress, after the call work (7 Dec 2026)

Self cost on the four warm requests (2,168.4M, release `php-server`),
the largest after `run_tape` (12.6%) and `return_plain` (4.0%), with
calls and cost per call (`/tmp/vs/calls.py`):

| Function | Calls | Per call | Against C |
|---|---|---|---|
| `isset_dim_lean` | 400k | 117 | `isset($arr['key'])` micro 149 vs C 127 (C without opcache; opcache removes the loop's body): near parity |
| `fetch_dim_key` | 250k | 181 | |
| `bind_global_cached` | 173k | 225 | C's `ZEND_BIND_GLOBAL` ~40-60; `fglobal()` micro 1,039 vs C 251 |
| `HashTable::clone` | 141k | 257 | at parity per copy (4 Dec survey) |
| `fe_fetch_v` | 318k | 86 | |
| `ready_frame_slow` | 255k | 78 | 64 straight-line instructions in the alternating micro: the slot fits and the function-handle swap |
| `generic_now` / `direct_now` | 89k / 67k | 748 / 985 | builtin calls, including the builtins' own work |

`bind_global_cached`'s 235 instructions (micro) are straight-line,
with no item above ~45: the frame and literal lookup, the global table
and name check, the main-frame lookup (two tests, `global_top_hint`),
the main-frame checks, the main variable cache, and the slot
comparison. The cost is the design: the main script's compiled
variables and the global table are separate stores, so each `global`
proves the two still agree; C's main frame keeps its variables in the
table (`INDIRECT` slots after `zend_attach_symbol_table`) and its bind
is a cache hit and a reference. A cheaper proof (an epoch bumped by
anything that can change main's variables while a function runs:
`$GLOBALS` writes mirrored into an attached main frame, `unset`,
top-level include/eval frames, the attach and sync paths) is possible,
~120 a bind or ~0.9% of WordPress at best, but needs every such writer
listed and tested. Not attempted as a tuning step; it is a design item
of its own.

So no single per-op function is a large lever either: the gap to C is
spread over the interpreter's ops, the call/return protocol and the
global-variable design, each needing a structural change.

### Freeing, allocation and array literals against C (7 Dec 2026, srv-pop)

Same four WordPress pages; ours 2,168.4M (`/tmp/vs/wpp.cg`), C 731.1M
(`/tmp/vs/wpc.cg`, opcache, JIT off).

- **Array frees: same count, ~2x the cost.** Ours 242k
  (`free_array_with` 105k top + 95.5k nested, `free_array` 42k), C 249k
  (`zend_array_destroy` 146k + 103k nested). Top-level inclusive ~134M
  against C's ~45-80M. `free_array_with`'s element loop is ~10
  instructions an element (C ~6), plus two deallocations a table
  (box and data). No count to cut.
- **Allocator.** `__rust_alloc` 845k calls at 45, `__rust_dealloc` 846k
  at 51 (3.7% of the request, self). The threaded dealloc's 48
  instructions line by line: `THREADED` load, TLS `ATTACHED`, layout
  to size class (alignment test, rounding, table), chunk-map bit test,
  chunk header heap compare, free-list push, `owned` charge, `frees`
  bump. Only the bump and a test or two are optional (~5 a call,
  ~0.2%); the chunk-map test is what makes reading the chunk header
  sound for blocks from `inner`/mimalloc.
- **Array literals** (`array_add*`, ~20M inclusive, 0.9%): a
  string-keyed add costs 114 own + 51 `add_new_str` against C's
  ~81 (`ADD_ARRAY_ELEMENT` handler + `zend_hash_update`), but only
  ~90k adds a round: ~0.2% at best.
- `HashTable::clone` 138k (C `zend_array_dup` 136k), 257 a copy:
  parity per copy (see 4 Dec).

Micro `/tmp/vs/afree.php` (build and drop a five-element literal with a
nested two-element array, JIT off): ours 1,244 an iteration, C 591;
the build side is ~2/3 of the difference.

None of these is above ~0.5% of WordPress as a mechanical cut; the
list of per-op levers is exhausted at this size. What is left is the
structural work already listed: the `global` table model, the per-op
check tax decided at tape-build time, and machine-code calls.

### Nested array writes: lookups and empty arrays (7 Dec 2026)

- `HashTable::lookup_ex` searched up to four times (`contains_key`,
  `get_mut`, the insert's own search, `get_mut` again); now one search
  for a hit and none more for a new key. The leaf of `assign_dims` /
  `assign_dims_wide` goes through it once. WordPress 2,168.2M ->
  2,151.3M (-0.78%), Laravel -0.01%.
- Separating the shared empty array (`$a = []; $a[k] = v`) cloned the
  empty table (~53 instructions); now a new table, as C's
  `zend_new_array`. WordPress 2,151.3M -> 2,149.8M (-0.08%), Laravel
  -0.01%.

Micro `/tmp/vs/ndim.php` (`$a['x'][$k] = $i; $b = []; $b[$k]['n'] =
$i;`, JIT off): 2,228 -> 1,923 an iteration, C 847. Left: key
computation (`write_keys_in`, ~122 a write, building owned
`ArrayKey`s where C reads the operand in place), the handler's own
~155, and the first string key's hash allocation (`hash_grow` from
zero capacity, ~106).

### Generic call starts on WordPress, by site (7 Dec 2026, af2f41bc)

`BUZZS_CALL_STATS` with a throwaway per-site counter in `step_ext`
(three request rounds): 82k `InitFCall`s start the generic way (27k a
round, 62k to user functions), and 371k `Send`s go through `step_ext`
(also to methods: `get` 40k, `__construct` 38k, sends of pending calls
pushed by tape rows). The top sites, and what keeps them off a plan:

| site | calls (3 rounds) | in the arguments |
|---|---|---|
| `array_merge( $path, static::PROPERTIES_METADATA[...] )` (class-wp-theme-json 4473) | 9.2k | class constant with a dimension |
| `apply_filters( "option_{$option}", maybe_unserialize( $value ), $option )` (option.php 256) | 5.5k | a rope and a call |
| `translate_settings_using_i18n_schema( $i18n_schema->$key, ... )` | 5.7k | dynamic property |
| `block_has_support( $t, array( '...', $feature ), $d )` | 3.2k | array literal |
| `preg_replace( ..., trim( ... ) )` | 3.1k | a call |
| `sanitize_post_field( $field, $post->$field, (int) $post->ID, ... )` | 2.7k | dynamic property, cast |

Tried: letting `stays_prepared` take array-literal rows (as
`user_call_stays_prepared` does). The call then goes the prepared
path (`prepare`/`send`/`generic_now`/`run_call`), which for a user
function is slower than the generic one: a cross-file
`g($i, ['k', $i])` micro 1,061 -> 1,143. Not kept. A plan
(`plan_sends`) accepts only sends between the init and the `DoCall`,
so these sites need the deferral designed above (the outer call made at
its `DoCall`, temporaries computed in between read from their slots);
sized at ~27k calls a round x ~600 instructions, ~0.75% of WordPress at
most, spread over many argument shapes.

### `global` bind: the main-frame proof remembered (7 Dec 2026)

`Vm::bind_global_cached` proved on every bind which frame is the
global scope's newest, that its table attachment and recorded slots
fit, and where its variable of the name is. Now that proof is kept per
cache entry (`Vm::global_proof`: epoch, name, frame index, variable)
and only the variable's value (undefined, or the bound reference) is
compared again. It lapses through a thread-local epoch
(`bump_global_scope_epoch`), bumped when:
- the root stack pops below the watched frame's callees
  (`FrameStack::lowered`, a compare on each frame release; the frame can
  run again, include another file, ...);
- a fiber switches stacks (the resumer's frames may run without a pop);
- a table is attached or detached (`attach_symbol_table`,
  `detach_symbol_table`, `set_symtab_attached`,
  `attach_globals_symbol_table`), and at request reset.

WordPress 2,149.8M -> 2,146.4M (-0.16%, 3 rounds; 17.7k bumps for
173k binds, bind 225 -> 194 inclusive); Laravel +0.016% (the compare
on each release). Micro `fglobal` 840 -> 798. What is left in the bind
(~130 straight-line) is the literal, cache entry, `RefCell` borrow of
the table, name check, reference clone and store: the table model's
part. Test `crates/php-vm/tests/global_binds.rs` (main script changes,
unsets and rebinds the variable between binds, deep calls, `$GLOBALS`
reference rebinding, a top-level `eval`, a fiber, `extract()`).

### Deferring the outer call of a nest: what stands in the way (7 Dec 2026)

The design above (make the outer call at its `DoCall`, arguments read
from the temporaries their `Send`s name) meets two obstacles found
while sizing it:
- opcache's optimizer reuses temporaries by liveness
  (`optimizer/compact.rs`, `compact_tmps`), and a temporary is dead
  after its `Send`: `f(g($a), h($b))` may compute `h`'s result into the
  temporary `g`'s result was sent from. The deferral needs
  `compact_tmps` (and the `live_tmps` ranges) to keep a sent temporary
  live until its call's `DoCall` when the tape may defer that call.
- an exception from an inner call: php-src releases the outer call's
  sent arguments in `cleanup_unfinished_calls` before the live
  temporaries (`cleanup_live_vars`), so destructors of arguments and
  of other live temporaries run in that order; the deferred arguments,
  sitting in temporaries, must be released first, in send order.
Both are design work (a compiler/optimizer contract and an unwinding
rule), each needing tests against 8.5's destructor order; with the
gain capped at ~0.75% of WordPress, not started.

### Acceptance after the day's work (7 Dec 2026, 0599ec23, plain release)

`BACKEND=callgrind acceptance.py ... --goal target/perfwork/goal-x86.tsv`:
PASS, 83 of 83 within 1.10x C. Closest: `suite:page_render` 1.09,
`ops:new_obj` 1.05, `suite:builtins` 1.02. Against the 2 Dec plain run
(`target/perfwork/acc-plain.txt`), `zend:mandel2` is +11% and
`suite:arrays` +7%, but the branch's base (0cd0a5bf) counts the same
as HEAD for these and for `page_render` (within 0.01%): they moved
between 2 and 6 Dec, not here. Worth a bisect before `page_render`
crosses 1.10.

### `suite:page_render`: where its margin goes (7 Dec 2026, corrected)

Correction to the acceptance note above: that run scored against
`target/perfwork/goal-x86.tsv` (the goal file of the 2 Dec runs, for a
like-for-like comparison). Against the official `perf/bench/goal.tsv`
the same counts give `page_render` 1.061, `zend:hash2` 1.012,
`ops:new_obj` 1.012, everything else below 1.0 (plain build; the
criterion's PGO build is faster still). No workload is near 1.10.

Ours 678.8M, C 662.3M (callgrind, opcache off). Micros against C (JIT
off, per item):

| | ours | C |
|---|---|---|
| `htmlspecialchars($s)` (`direct_now`) | 362 | 475 |
| `htmlspecialchars($row['n'])` (`direct_send`) | 597 | 598 |
| `"row $r of {$it}"` | 586 | 431 |
| `number_format($x, 2)` | 1,538 | 2,021 |
| `echo` of an item into `ob_start()` | ~312 | ~240 |

So the direct builtin call glue is not the margin (an earlier version
of this note said it was: `direct_send` re-reads the ops twice, but
that is ~30-50 instructions a call, and the builtins themselves beat
C's). The gaps are `echo` into a buffer (~28 an item in the page:
`echo_op_fast` -> `append_to_top` -> `memcpy`, two out-of-line calls
where C has `php_output_write`'s) and interpolation (`rope_in`,
~150). Neither is a structural item; each is ~1-2% of this workload.
A fresh `ob_start()` buffer also grows on its first write
(`write_quiet` -> `reserve`, ~275), where C allocates it at
`ob_start()`: only matters for many short-lived buffers.

### Method JIT, step 1: the build plan (6 Dec 2026, branch `exp/method-jit`)

Started on the user's go ("build method jit"). The pieces already in the
tree, found while planning:

- **Template row:** `jit_row_builtin` (`jit.rs`), planned by
  `plan_builtin_row` as a `C_ROW` covering `CallInit`..`DoCall`, with a
  leaked per-site record (`BuiltinSite`: sent operands, result slot,
  resume `ip`) in `lit_b` and the helper's address in `lit_a`. A user
  call gets the same shape: `plan_ucall_row` for a `CallInit` whose
  `fcall_cache` cell holds a `Func::User` with a call plan (the sites
  `plan_store` decided), value sends only, no observer
  (`OBSERVER_ON`), not a generator.
- **The call:** the helper runs what `run_call` + `call_plain` do for the
  site's plan and then the callee as a nested execution on the tape
  (`Vm::run_base_on_tape`, `return_plain::<true>`, `tape_base_value`),
  storing the result as `BuiltinSite::finish` does.
- **A throw must never re-run the call.** `jit_row_builtin` answers
  `false` on `Err` (a side exit to the `CallInit`, which re-runs it):
  acceptable only for its pure builtins. The user row instead uses the
  path `run_call` already has: the throw goes into `Vm::tape_throw`, and
  `run_tape` returns `(DoCall index, hot::THREW)` (`CALL_THREW`,
  `tape.rs` ~2609). From a trace: the helper stores the throw and a
  marker of the `DoCall` index, raises the safe point
  (`interrupt::request_safe_point`-style), and answers done; the row's
  poll (`inc: true`) leaves the trace through the existing
  `Target::Poll` exit, and `run_tape`'s `WHY_POLL` arm (~2729) checks the
  marker first and returns `hot::THREW` at the `DoCall`. No new exit
  kind, no change to the emitter.
- **Declines** (nothing done yet: by-ref sends, unplanned site, full
  stack, `error_handlers`, pending memory limit): answer `false`, the
  ordinary side exit to the `CallInit`.

Measure first on `nonleaf` and the 26 hot WordPress loop regions
(`BUZZS_JIT_DEBUG=1`); the step's own gain is small (~10 instructions a
call, see "Step 1 measured"), its point is that compiled function bodies
(step 2) can contain calls.

### Method JIT, step 1 built and measured (7 Dec 2026, branch `exp/method-jit`)

`plan_ucall_row` + `jit_row_ucall` (`jit.rs`): a `C_ROW` for a plain
user-function call whose site cache holds a `Func::User` (value
arguments, no generator, `#[\Deprecated]`, `#[\NoDiscard]` or by-reference
return, no observer), only in a function body without a symbol table,
and never in a trace that also has rows resting on what a callee can
reach (`C_GREAD`, static and instance property rows, inlined calls). A
throw goes to `Vm::jit_threw`; the row answers done, its poll leaves the
trace and `safe_point_checks` raises the throw with the frame's `ip` past
the `DoCall`. The call is never run twice.

Correct: with `BUZZS_JIT_UCALL=1 BUZZS_JIT_HOT=1`, Zend/tests +
tests/lang 5,978 pass, 0 fail; the scripts of `/tmp/uc` (throws caught
inside the loop, uncaught, `finally`, `exit()`, destructors, backtraces,
`strict_types`, undefined arguments) print the same with the row on and
off. `nonleaf`'s loop, refused before, compiles.

Slow: `nonleaf` 244.0M (row off) -> 511.0M (row on), ~1,330 instructions
a call more. The helper calls through `Vm::call_pending_ex`, the general
path for calls from Rust (interrupt check, argument normalisation, a
nested `Vm::execute` with its own entry and exit), where the interpreter's
planned call is `call_plain` + `light_run` on the same tape loop. So the
row is off by default (`BUZZS_JIT_UCALL=1` turns it on).

Next, before anything else: enter the callee as `run_call` does for the
site's call plan (`calls::call_plain` readying the pooled frame from the
sent slots) and run it with `run_base_on_tape` directly, skipping
`call_pending_ex`'s generic preparation. Target: the row at or below the
interpreted call's cost (~1,085 an iteration of `nonleaf`). Only then
does step 2 (compiled function bodies) have a call to build on.

### Step 1 through the planned entry (7 Dec 2026)

`ucall_planned`: the row calls `calls::call_plain` with the site's call
plan (the interpreter's own entry: pooled frame readied from the caller's
slots, a leaf on a light frame), then runs a pushed callee with
`Vm::execute_inner` (the row checks depth and the native stack first and
declines to the interpreter instead; nested executions are capped at 32).
`call_pending_ex` stays the fallback. `nonleaf`: 511M -> 304M -> 295M,
against 244M for the interpreted call (all release, callgrind).

The remaining +256 a call is the nested execution itself (per call:
`run_tape` entered again ~130, `run_base_on_tape` ~42, the row's helpers
~90, base return), which the interpreter never pays: it makes the call
inside its running loop. So no trace row that nests an execution can
beat the interpreter; step 1 stays opt-in (`BUZZS_JIT_UCALL=1`), correct
(Zend/tests + tests/lang forced on: 0 failures), as the call protocol's
correctness scaffold (throws, `exit`, backtraces, the guard rule). Gains
need step 2: a compiled callee entered from compiled code directly,
with its frame set up by the caller's code and no `run_tape` in between.
That is where the method JIT's weeks are.

### Step 2 scoped against the code (7 Dec 2026)

Reading the planner and emitter for "region = function body":

- **Mechanically close.** Exits to any instruction exist
  (`Target::Stub(idx)`), so `return` rows could be exits back to the
  interpreter; a straight body runs the head once and leaves by a stub.
  What would change: a body mode in `plan`/`plan_scan` (no backward close,
  `Return*` rows as exits), JIT tables for tapes without loops (today
  only `has_loop_close` tapes get them; counting every tape cost ~0.25% on
  MediaWiki when tried), an entry hook where `run_tape` enters a fresh
  frame (calling `back_edge` with the body's last row as `at`), and an
  exemption from `UNPRODUCTIVE_LIMIT` (a body always runs one "iteration").
- **It cannot pay while bodies make calls.** 87% of WordPress functions
  call something; from a body trace each call is a step-1 row, +256
  instructions over the interpreted call (the nested execution). And
  without calls, 22 of 1,260 functions (7 of 410 hot) are coverable.
- **The crux is re-entry.** For compiled code to call compiled code
  directly (no `run_tape` in between), a callee that side-exits to the
  interpreter must, when it returns, resume the *caller's trace* after
  the call. Traces have one external entry, the head, where the slot
  guards run (`entries` are internal jump labels only; the guard model is
  "checked at the head, holds for the iteration"). Re-entry after a call
  needs an external entry per call-return point with its own guard set,
  or the caller finishing interpreted (then every callee side exit sends
  the whole caller to the interpreter: a deoptimisation cascade).

So step 2's order is: (1) per-call-return entries with their own guards
in the emitter; (2) direct compiled-to-compiled calls (frame pushed by a
helper, callee body called as a function, its exit handled by (1));
(3) body mode and the entry hook; (4) the ~25 native row kinds. Nothing
before (3) is measurable on applications; (1)-(3) are the weeks of the
estimate. Step 1's row and its throw protocol (`jit_threw`) are what (2)
falls back on.

### Step 2, piece 1: re-entry after a call (7 Dec 2026, branch `exp/method-jit`)

Built: a compiled loop takes a fourth argument, the entry (0: the head;
else the instruction index of a resume row). After the entry guards the
prologue jumps to that row's label (`Plan::resume`: the rows right after
user-call rows; x86-64). With `BUZZS_JIT_REENTER=1` (on top of
`BUZZS_JIT_UCALL=1`) a call row whose resume row exists does not nest an
execution. It records a `Reenter` (frame, tape, resume row, trace code,
closing row) and side-exits to its `CallInit`. The interpreter makes the
call on its own path, and `run_tape`, taking the caller frame up again at
the resume row, re-enters the trace there (`jit::take_reenter`,
`jit::reenter`). Such exits do not count as unproductive. Correct:
Zend/tests + tests/lang with both switches and `BUZZS_JIT_HOT=1`:
0 failures; `/tmp/uc` scripts identical; php-vm jit unit tests pass.

Measured (release, callgrind), the first gain of this work:

| micro | interpreter | call row nested | leave + re-enter |
|---|---|---|---|
| `nonleaf` (loop is just the call) | 243.8M | 296.4M | 301.8M |
| `work` (call + 10 int statements) | 341.4M | 308.4M (-9.7%) | 316.2M (-7.4%) |

A loop that calls pays once it has enough native rows around the call
(break-even somewhere between `nonleaf`'s 2 and `work`'s 10). The
re-entry path costs ~+290 a call over the interpreter (trace exit
through `back_edge_slow`, the frame taken up again, guards on entry) and
is the piece direct compiled-to-compiled calls (piece 2) build on: a
callee that side-exits returns to the caller through it.

Next: (a) plan call rows only in regions with enough native rows (count
them in `plan_scan`), then measure WordPress / MediaWiki / DBAL to see
whether that heuristic may become the default; (b) piece 2.

### Call rows on by default, with a rule (7 Dec 2026, b17af3ef)

Unset `BUZZS_JIT_UCALL` now plans user-call rows only in regions with at
least 8 rows of their own machine code per call row (`=1` always, `=0`
never). Release, callgrind, default vs `=0`: `nonleaf` 243.8M either
way; call + 10 int statements 341.4M -> 308.4M (-9.7%); WordPress
2,191.42M vs 2,191.43M (no region meets the rule); MediaWiki within its
noise (two runs each: 1,604.4 / 1,605.9M vs 1,607.8 / 1,605.3M); DBAL
tests/Platforms 7,134.27M vs 7,134.26M. Acceptance PASS. So: safe on, a
gain only for loops doing real int work around a call. Application gains
still need native rows for what WordPress loops do (object properties,
strings, arrays, `global`) and piece 2.

### WordPress loops under the trace JIT, with call rows (7 Dec 2026)

24 warm WordPress requests, `BUZZS_JIT_DEBUG=1`, release: about 30 loop
regions are attempted and none compiles. WordPress loops are mostly
`foreach`, and a tape whose loops all hold a `foreach` step gets no
tables (`iterates`, 85417c24, written when `FeFetchV/KV` had no planner
row; they are handler rows now, only `FeFetchA` has none).

`BUZZS_JIT_FOREACH=1` (experiment) gives by-value `foreach` loops their
tables again: 21 regions compile; refusals are then led by calls the
call row does not take (64: method calls, dynamic calls), `EqLitJmpC`
17, spec rows 16, VM ops 14, `KeyExistsC` 10, `IssetObjPropDim` 8. But
WordPress gets slower, 2,191.7M -> 2,204.6M (+0.59%): the frames of the
tapes that now have tables run the hooked `run_core::<true>` (`run_tape`
+7.9M) and count back edges (`back_edge*` +3.3M), and the 21 traces,
mostly handler rows, save less than that. Off by default.

So the loop JIT is not WordPress's route even with calls allowed: its
loops are short and their rows are handler calls. What WordPress runs is
function bodies (calls ~12% of its time, the rest spread per op): the
method JIT's pieces 2-3 (direct compiled calls, body traces) and native
rows for property, array and string operations are the route, as above.

### Body traces: what blocks WordPress function bodies (7 Dec 2026)

Before writing the body-mode planner (piece 3), the `BUZZS_JIT_COVER=1`
audit (cherry-picked onto `exp/method-jit`, now with user-call rows and
the op kind in the reason) scanned every WordPress function on its 50th
entry with the planner's rows, `Recv*` and the return excepted. 24
requests, release: 1,534 functions, 158 coverable whole; of the 627 that
run 1,000 times or more, **25** are coverable (22 of 1,260 before call
rows). 37 hot functions have one blocking op kind, 97 have ten or more.

Hot functions containing each blocker (a function counts once per kind):
`CallInit` 505 (plain `f()` the call rows refuse: builtins with nested or
many-temporary arguments, non-user callees; then method and static
calls), `CallSend` 482 and `Ext Send` (the sends of a call whose
arguments are computed between them, which the tape leaves as separate
rows), `Ext` 304 (`Send`, `InitFCall`, `RecvInit`, `FetchClassConst`),
`VmOp` 229 (`FramelessICall`, `Unset`, `Defined`), `EqLitJmpC/T`
154/128, `FetchObjProp` 116, `BindGlobalV` 96, `AssignDimC` 91,
`TypeCheckX` 78, `AssignObjProp` 73, `AssignObjPropDim` 68, `FetchDimC`
64, then a tail of ~30 kinds at 15-60 functions each.

So a body planner would plan almost nothing today: a body trace needs a
row for every op it holds, and calls alone (fused or split into
`CallInit`/`CallSend`/`DoCall` rows) are in 80% of the hot functions.
The order of work this gives: (1) a generic call row for every call
shape, split sends included (the interpreter's call path, as
`call_pending_ex` already is for the user-call row's fallback), which is
piece 2's call protocol in its slow form; (2) a generic row for any op
the tape leaves to the VM (`Ext`, `VmOp`), so that a body never has to be
refused for a rare op; (3) only then native rows by the counts above.
(1) and (2) alone make bodies plannable but no faster (a trace of handler
rows ran slower than the tape, see `helper_only`); the speed comes from
(3), about 30 row kinds with inline-cache guards, as estimated before.
That is weeks of work; it stays on `exp/method-jit`.

The refused calls by shape (1,557 call sites in hot WordPress functions,
`call_refusal` in the audit: init op / what the site's `fcall_cache`
holds on the function's 50th entry / argument shape): `InitFCall` with
an **empty cache cell and plain value arguments 589**, method calls 343
(`InitMethodCall`, 1-2 plain arguments mostly), static calls 133,
builtins whose arguments are computed between the sends ("split": an
element or property read, a rope) 128, user functions with plain
arguments still refused 94, builtins with plain arguments 85.

The empty cells are the cheapest lever: those sites call through the
tape's call plan (or a namespaced name's fallback) and never fill
`fcall_cache`, which is the only place `plan_ucall_row` and
`plan_builtin_row` look for the callee. Reading the callee from the call
plan (`row.k == CALL_PLAN`, site `row.p`) as well is the first step of
the generic call row; method and static calls (476 sites) need the
receiver/class resolution rows next.

Follow-up (7 Dec 2026): the empty cells are not a lookup gap. They are
call sites that have not run yet on the function's 50th entry (untaken
branches: `redirect_canonical` alone holds 151). The JIT's planners now
share `calls::fcall_callee` with the call plan, so a namespaced name
with a global fallback (`strlen()` inside `namespace A;`) plans as well
(WordPress audit unchanged, DBAL tests/Platforms 17,034.1M vs 17,034.4M,
no region compiles there either way). The lever for call sites is a call
row that resolves its callee when it runs (the generic call row), not a
planner lookup.

### The generic call row (7 Dec 2026)

`jit_row_gcall` / `plan_gcall_row`: a `C_ROW` for a call whose callee
the planner does not know, or that is a method call on a variable or
`$this`, or a `self::`/`parent::`/`static::` call, followed by value
sends and its `DoCall`. When the row runs, the init op's generic fast
path (`hot::step_ext`, on the site's run-time cache hit) readies the
call; the row pops it, refuses anything but a plain user function
(closures, `__call`, named arguments, by-reference parameters or return,
`#[\Deprecated]`, `#[\NoDiscard]`), copies the arguments and makes the
call with `call_pending_ex`. A refusal drops the readied call, which
undoes the init op exactly (receivers are variables or `$this`, copied,
never a moved temporary), and side-exits to the `CallInit`. It counts
as a call row for the 8-native-rows rule.

WordPress audit: 38 of 625 hot functions plannable whole (25 before).
Release, callgrind, rows default vs `BUZZS_JIT_UCALL=0` (4 WordPress /
3 MediaWiki requests): WordPress 4,466.66M vs 4,466.48M, MediaWiki
3,492.46M vs 3,491.98M (noise; no WordPress region compiles under the
rule). A by-reference-parameter method, an undefined argument, a
throwing callee and a receiver replaced mid-loop match PHP 8.5 with the
rows forced on; Zend objects/closures/namespaces/function_arguments/
static_variables/traits/generators PHPT with `BUZZS_JIT_HOT=1
BUZZS_JIT_UCALL=1`: 0 new failures. Next on the list: a generic row for
`Ext`/`VmOp` ops, then the split-send calls, then native rows.

### Calls made in steps (7 Dec 2026)

A call whose arguments are computed between its sends (`f($i + 1,
g($x))`) is not one row: its init op, each send and its `DoCall` are rows
of their own, with the argument rows between them. `plan_split_row`
makes each a one-op `C_ROW`: the init op (as the generic call row takes
them) and by-value sends (`Val`/`CallResult` of a literal, variable or
temporary) through `hot::step_ext` (`jit_row_step`), which keeps the
call being built on the frame's stack of pending calls exactly as the
interpreter's generic path does, and the `DoCall` (`jit_row_docall`)
through `call_pending_ex` for a plain user function. A decline changes
nothing and side-exits to that op: the interpreter finds the pending
calls as its own steps would have left them. By-reference sends
(`Place`) stay refused: they may turn a variable into a reference, which
the trace's guards rule out. A `DoCall` row counts as a call for the
8-native-rows rule.

WordPress audit: 49 of 625 hot functions plannable whole (38 before).
Rows default vs `BUZZS_JIT_UCALL=0`: WordPress 4,467.05M vs 4,466.59M
(+0.01%: planning gets further before it refuses; still no region
compiles under the rule), MediaWiki 3,492.64M vs 3,492.72M. With the
rows forced on and `BUZZS_JIT_HOT=1`: all of Zend/tests, 0 new
failures; a throw inside a half-built call matches PHP 8.5.

What still blocks the 576 others is now led by property and array rows
(`FetchObjProp`, `AssignDimC`, `FetchDimC`, `AssignObjProp`), literal
compares (`EqLitJmpC/T`), `BindGlobalV`, `TypeCheckX` and frameless
builtins (`FramelessQ`, `Strlen` rows): the native-row list.

Two follow-ups (7 Dec 2026): the cover audit paired some frames with
another function's tape (its hook's `tape` is not refreshed on every
frame switch: 492 of 1,292 audited functions); it now skips a tape that
is not the op array's, which leaves 370 hot functions, **33** of them
plannable whole. The leading refusal was then `f($v)` of a callee not
known at compile time (`Send` of a `Place`, 155 hot functions):
`plan_split_row` takes it for a plain variable (`send_in` copies it for a
by-value parameter and declines a by-reference one before changing
anything). Left after it: `RecvInit` (the parameter prologue, before a
body trace's start), frameless builtin calls, `unset`, `isset`, `defined`,
literal compares, array/property rows, `global`.

### Rows for ops the VM runs (7 Dec 2026)

The audit now leaves the parameter prologue (`Recv*`) out, a body
trace's start being after it: at d8793b2c (split calls with `Place`
sends) **55 of 372** hot WordPress functions were plannable whole.

`plan_vm_row` / `jit_row_vmop`: a frameless builtin call
(`FramelessICall`, with the `Nop`s of its folded sends), `isset`/`empty`,
`defined()` and `instanceof`, run with `run_vm_op` as the tape's `VmOp`
exit runs them. Each writes only its result temporary (a frameless
call's temporary arguments are counted consumed). A decline changes
nothing and side-exits to the op; a throw (`CALL_THREW`, in
`Vm::tape_throw`) goes to `jit_threw` with the frame's `ip` at the op.
Frameless calls and `isset`/`empty` may run user code (an error handler,
`__isset`, `offsetExists`) and count as call rows for the rule that
keeps property and inlined-call rows out of such traces. `unset` and
closures stay refused (they change a variable's type or make it a
reference).

WordPress audit: **60 of 370** hot functions plannable whole. Rows
default vs `BUZZS_JIT_UCALL=0`: WordPress 4,465.56M vs 4,466.10M,
MediaWiki 3,490.19M vs 3,491.70M. Forced on with `BUZZS_JIT_HOT=1`:
Zend/tests and ext/standard strings + array PHPT 0 new failures;
deprecations, a `TypeError` (lines) and `__isset` counts from compiled
rows match PHP 8.5.

Leading blockers now: `EqLitJmpC/T` (literal compares, ~100/77 hot
functions), `VmOp` rest (`Unset`, `Assign`, `Fetch`, `MakeClosure`),
`CallSend`/`CallInit` rest (by-reference sends, `New`), `AssignDimC`,
`BindGlobalV`, `FetchObjProp`, `TypeCheckX`.

### Literal compares (7 Dec 2026)

`EqLitJmpC/T/K` (`$x == null`, `=== true`, `!= 'str'`, `== []`, as the
tape fused them) are `C_ROWBR` rows over the tape's own handler
(`scalar::eq_lit_jmp`, through `jit_row_eq_lit_jmp`): fall, jump or
decline (an undefined variable, a numeric string, an object: the
interpreted compare, nothing changed); the temporary form releases its
operand, as the handler does. WordPress audit: **76 of 371** hot
functions plannable whole (60 before). WordPress 4,466.26M (previous
build 4,465.56M: planner work and build-to-build layout, no WordPress
region compiles), MediaWiki 3,490.64M (3,490.19M). Zend/tests 0 new
failures with the rows forced on.

Leading blockers now: by-reference-capable sends of a dimension or
property (`f($a['k'])`, `Send` of a `Place` with segments) and the rest
of the calls (91 + 68 hot functions), `VmOp` rest (`Unset`, `Assign`,
`Fetch`), `AssignDimC` 63, `BindGlobalV` 59 (the sole blocker of 18),
`FetchObjProp` 54, `TypeCheckX` 44.

### Body traces, first cut (7 Dec 2026, opt-in `BUZZS_JIT_BODY=1`)

`plan_body` plans a function body from its first op after the
parameters to its last op: no back edge, `return` rows are `C_EXIT`
(a stub exit at the op; the interpreter makes the return), the loop-only
close checks skipped. `compile_region` is `attempt`'s compile without
the loop context. `body_enter` (inline switch test, out-of-line body)
is called at the top of `run_tape`'s loop: when the frame starts at the
body's head (frames a call plan enters start there; frames entered the
generic way run their `Recv*` first and are not entered), it counts
entries in the tape's `body_runs`, compiles at 1,000
(`BUZZS_JIT_HOT`), runs the trace and maps its exits as the back edge
does (disarm: off for good; replan: counted again; a poll exit returns
for the safe point; 32 side exits in a row switch the body off).

Locals are undefined at a body's entry, so the loop rule "every slot read
as an int has an exact guard" fails them. First rule: a slot whose
first guarded access in the body's straight start (before its first
label or branch) is a write takes the weak guard (scalar or nothing),
and an arithmetic row there storing into a variable not looked at
before stores the int's tag as well (`Plan::tag_stores`; such rows store
only the payload of an exact-guarded slot). Locals first assigned after
a branch still get the exact guard and fail at the entry: the next step
is a dominance rule (the first write dominates every access, from a
per-row record of the slots each row touches).

Checked: all of Zend/tests with `BUZZS_JIT_BODY=1 BUZZS_JIT_HOT=1
BUZZS_JIT_UCALL=1`: 0 new failures; a test script of int work, a
local changing type and a function with no return matches PHP 8.5.

Follow-up (7 Dec 2026): the straight-start rule is replaced by a
dominance rule (`body_locals`): `add_slot`/`add_defined` log each
row's variable accesses (`TOUCH`), dominators are computed over the
region's rows (fall-through and jump edges), and a variable with one
write-only row dominating every other access takes the weak guard (a
payload-only `a op b` row, `J_ARITH_CV`/`J_NUMBIN_D`, stores the tag:
`payload_dst`). Bodies may be up to 1,024 rows (`MAX_BODY`); no resume
rows in body mode. The entry test moved from every interpreter step to
every frame switch, behind an inline pre-check (`body_due`: switched on,
not refused, at the head).

Release, callgrind: a body the whole-function int compiler refuses
(`strlen`, a user call, a branch and a loop; 1M calls) 6,406M -> 5,268M
(**-17.8%**). WordPress with `BUZZS_JIT_BODY=1` 4,471.49M vs 4,467.96M
off (+0.08%: most hot WordPress bodies are refused or are handler rows).
Off: WordPress 4,467.96M, MediaWiki 3,492.85M (before the body code
4,466.26M / 3,490.64M: +0.04% / +0.06%, partly build layout; the
pre-check still runs on returns to a caller, not only on entries).
Zend/tests with `BUZZS_JIT_BODY=1 BUZZS_JIT_HOT=1 BUZZS_JIT_UCALL=1`:
0 new failures.

Known limits: a call result stored in a variable later read as an int
refuses the body (needs a check row); an entry guard failure switches a
body off for good (one call with a float argument does it); the head's
poll reports the closing `return` as its row.

Second follow-up (7 Dec 2026):
- The body check runs only on a frame just entered (a call made by
  `run_tape`, or the first frame of a run), not on returns to a caller.
- A failed entry guard no longer switches a body off for good: it counts
  with side exits toward the 32-in-a-row limit.
- `$v = <temporary of unknown kind>` (a call's result) into a variable
  the plan reads as an int: planned again with that assignment checking
  for an `Int` (`J_ASSIGN_T`'s checked form, side exit otherwise) instead
  of moving any value (`INT_ASSIGN`); loops get it too.

Release, callgrind: the micro with a call result read as an int (refused
before) 6,387M -> 5,256M (-17.7%); the earlier micro 6,414M -> 5,268M.
Default path: WordPress 4,467.97M, MediaWiki 3,492.98M (the previous
build 4,467.96M / 3,492.85M). WordPress with bodies 4,471.34M (+0.08%):
150 bodies planned, 26 compiled, 96 entries failing their guards, 5
switched off; the refusals are spread over static calls, property
writes, the call-row ratio rule, by-reference sends, array rows,
`$x = '<literal>'` (`AssignL`), `global`, `isset($o->p[..])`,
constants, `TypeCheck`, `count`. Zend/tests with bodies, call rows and
`BUZZS_JIT_HOT=1`: 0 new failures.

## Method JIT, body traces: where it stands (7 Dec 2026, `exp/method-jit` 9f93208b)

- Default path back at base (f19e7ff9): WP +0.01%, MW ~+0.1% (MW varies ~3M run to run), DBAL tests/Platforms +0.07%. Two traps found on the way: the cover audit formatted a name per tape segment (WP 4.47G instead of 2.23G: every WP/MW figure on this branch between e57555db and 006ae6f9 is void), and any run-long local in `run_tape` (a hooks byte, even a `first` bool) cost WP +1.2% / DBAL +2% in register pressure. Hooks are now one flag word read per frame switch.
- Bodies on (`BUZZS_JIT_BODY=1`): WP +0.37%, MW +0.68%, DBAL +0.49%. 150 bodies planned on WP, 24 compiled, 0 guard failures (property writes from variables go through the handler row), 3 switched off. The entry test (`body_enter_on`, 2.7M) and run_tape's switch path (3.8M) cost more than the 24 small bodies save.
- New row coverage this round: `A::m()` through `op_init_static_call`; temporary receivers (`a()->m()`, the handle held until the call is made). Both removed their refusals (14 and ~8) without compiling one more body: each body has several blockers.
- Cover audit (230 hot WP functions, 46 coverable whole): blockers by function count CallSend 67 (Place sends with segments), VmOp 46, Ext 39, FetchObjProp 38, AssignDimC 38, TypeCheckX 37, AssignObjProp 35, AssignObjPropDim 35, BindGlobalV 32, UnaryT 30, FetchObjPropDim 29; sole blocker in at most 7 functions (BindGlobalV). Bodies pay only once some 15-20 row kinds are covered *and* the rows are native rather than helper calls; one kind at a time shows no gain.

### Handler-row bodies cannot win (7 Dec 2026, 0e93d7d5)

- Bodies now write array elements with literal keys/values through the keyed handler row (`plan_dim_key_write`) and take the property handler rows over the guarded native ones (a native row's class/int guard side-exits on every entry it misses: polymorphic receivers, string values). WP: 27 bodies compiled (was 24), 2 switched off; default path at base (WP 2,191.4M, MW 1,607.1M).
- But a micro whose body is all handler rows (`w()` in /tmp/uc/g/t14.php: literal-key array writes, property reads/writes on two classes) is *slower* with the body: the tape's dispatch between those handlers was already negligible (run_tape self did not drop), and the body adds its entry test (~23 instructions per call) and its own code (~33). Bodies gain only where rows are native code that replaces handler work.
- So the method JIT's next step is not coverage but native generic rows, each with an inline fallback to its handler on a guard miss (instead of a side exit): a property read copying any value (class guard, slot load, inline addref), a property write of any value (old value released out of line), string-key array reads/writes with a cached bucket, sends/receives of any value. The int-only native rows (C_PROP/C_PROPW) are of little use on WP, whose properties hold strings, arrays and objects.

### The row-call ABI is the bottleneck (7 Dec 2026, f6b4f685)

- New: bodies read properties of any value inline (`Plan::prop_any`, `emit_prop_any`: class/scope/slot guards, ZVAL_COPY with inline addref, the handler row in place on a miss). Correct (COW, reference slots, `__get` after unset, typed-uninit error, destructor order: /tmp/uc/g/t15, t16), PHPT gate clean, default path at base. Saves ~4 instructions per read; t14 with bodies still +0.5% vs off.
- Why: every handler row a trace emits is `push rdi; push rsi; push r8; push r10; push r11; mov rax, r10; movabs rcx, inst; xor edx, edx; mov rdi, rax; mov rsi, rcx; mov ecx, imm; movabs rax, fn; call rax; pop r11; pop r10; pop r8; pop rsi; pop rdi; test; jcc; cmp byte [r11], 0; jcc` — ~22 instructions around each call, because the trace keeps its bases (cvs `rdi`, tmps `rsi`, counter `r8`, frame `r10`, poll flag `r11`) in caller-saved registers. The tape's own dispatch between the same handlers is cheaper. Per t14 call: entry test 23, run_tape switch path 13, the body's code ~37 plus the row overhead inside the handlers' calls.
- So the next lever for any body (and for loop traces with many handler rows) is the trace ABI: keep cvs/tmps/frame/poll in callee-saved registers (rbx, rbp, r12-r15: r12/r13 need SIB/disp care, every `rm3` base encoding changes) so a handler row is `mov rdi, frame; lea rsi, [inst]; call rel32; test; jcc` (~6). That would save ~15 instructions per handler row, ~300 per call for a 20-row body, against a fixed ~60 per call. Only after that do coverage and native rows pay.

### Trace ABI change, and why body traces are parked (7 Dec 2026, 942912a2)

- Traces now enter through a trampoline that saves rbx/rbp/r12/r13 and mirrors the bases there (cvs, tmps, frame, poll); a handler row saves only r8 and restores the rest by moves (10 push/pop -> 1 push/pop + 4 moves). PHPT gate clean with the JIT default, with BUZZS_JIT_HOT=1 and with bodies on; WP 2,191.8M, MW 1,606.9M, DBAL 7,139.5M (all at base: WP/MW loops rarely compile). The bigger saving (bases permanently in callee-saved registers, every rm3/raw encoding changed) is still open.
- Bodies are mostly entered by planned calls through `take_up` (ZEND_VM_ENTER), which bypasses the frame-switch hook: t14's `w()` ran its body on 253 of ~2,000 calls. Routing body candidates around `take_up` (a flag test there) made the body run on 1,997 calls but cost the default path WP +0.5%, MW +0.7%, DBAL +0.75% (one flag read per planned call, inlined into run_tape), and t14 with bodies got *worse* (69.74M vs 68.81M off, ~465 instructions per call): the frame-loop entry costs more than the body saves. Reverted.
- Verdict: body traces entered from the interpreter's frame switch cannot pay on this design. A method JIT that pays needs calls made *from* machine code into machine code (the callee's body entered by the caller's trace or a JIT-to-JIT call protocol, no interpreter frame switch in between) plus native generic rows. Parked: `BUZZS_JIT_BODY` stays opt-in.

### `exp/method-jit` merged with `perf/vm-stack` (7 Dec 2026, branch `perf/vm-stack-mjit`)

The two lines of 7 Dec (call protocol specialisation; trace call rows,
generic rows and body traces) merged without code conflicts; one
semantic one: `call_plain` takes the borrowed plan now, so the JIT's
`ucall_planned` goes through `calls::planned` as the tape does.
WordPress 2,146.7M -> 2,142.4M (-0.21%, 3 rounds, JIT default),
Laravel +0.02%. Suite 2,543 passed; PHPT gate clean with the JIT
default, `BUZZS_JIT_HOT=1`, and `BUZZS_JIT_HOT=1 BUZZS_JIT_BODY=1`.
This is the base for the next method-JIT step: calls made from machine
code into machine code (the verdict above).

### Calls into machine code: the first piece (7 Dec 2026, perf/vm-stack-mjit)

Measured first (micro `/tmp/vs/jc.php`: `$s += g($i)` with `g($a) {
return $a + 1; }`, and `h()` doing a little work and calling `g`;
instructions a call, empty loop subtracted):

| | g | h |
|---|---|---|
| ours, JIT off (planned call) | 343 | 1,014 |
| ours, JIT on, before | 799 | 1,511 |
| ours, JIT on, after | 312 | 1,006 |
| C, JIT off | 109 | 432 |
| C, tracing JIT | 33 | 124 |

With the JIT on, calls got *slower*: a function compiled whole
(`jit::native_call`, here `g`) had its call sites left unplanned on
purpose, so every call took the prepared path (`prepare`, `run_call`,
`compiled`), ~750 instructions around a native body of a few dozen.
Now such a site gets a plan with leaf state `LEAF_NATIVE`, which takes
`call_plain`'s existing leaf branch (no test added to other calls), and
`call_native_whole` passes the int/float arguments from the caller's
variables, literals and temporaries straight to the machine code, with
no frame readied; anything else (a string, a reference, the code
declining on overflow) makes the call the usual way. Neutral on
WordPress (+0.01%, noise), Laravel (-0.004%) and the zend/suite
acceptance sets (their hot calls of such functions are inside compiled
loops already); the gain is for interpreted callers. Test
`crates/php-vm/tests/native_whole_calls.rs`.

What the rest of the work needs (design, not started), against C's
tracing JIT at 33 a call:
1. A JIT-to-JIT calling convention for functions compiled whole beyond
   pure int/float ones: arguments in registers or the callee's slot
   block, the callee's compiled variables in a VM-stack block the
   caller reserves (stage 3.5's block, which the interpreter path could
   not pay for, pays when no interpreter frame is made), the return
   value in a register pair (tag, payload).
2. Deoptimisation: a callee that leaves machine code mid-body must
   materialise a real `Frame` from its block (the pattern
   `light_materialize` already follows for light frames), and the
   caller's trace must resume at its `DoCall` (`REENTER` exists for
   trace call rows).
3. Exceptions and destructors: a throw inside native code unwinds by
   materialising frames up to the handler (php-src's JIT does the same
   through `zend_jit_exception_in_interrupt_handler`).
4. Coverage: the ~30 row kinds WordPress bodies need (`BindGlobalV`,
   `CallInit`, `TypeCheckJmpC`, `FetchObjProp`, ...), each with a
   native fast path and a call-out fallback, after 1-3, since body
   traces entered from the interpreter cannot pay (see above).

### A trace's call row enters the callee's body directly (7 Dec 2026)

`jit::body_direct`, called from `ucall_planned` after `call_plain`
readied the callee's frame: when the callee's body trace is compiled it
runs at once on that frame (`body_enter` with a local `prep`, flushed
after), and a body that leaves at its `Return` is returned from in place
(`Vm::return_plain::<false>(val, before - 1, ..)`), with no nested
execution; anything else sets the frame's ip to where the body left and
the nested execution goes on from there, as before.

Micro `/tmp/vs/bt/bf.php` (a loop inside a function calling `k($o, $i)`:
three property reads and adds; per call, empty loop subtracted):

| | per call |
|---|---|
| interpreter (`BUZZS_JIT=0`) | 1,050 |
| call row, no bodies (`BUZZS_JIT_UCALL=1`) | 1,279 |
| call row + body via nested execution (before) | 1,175 |
| call row + body entered directly (`body_direct`) | 967 |
| C, no JIT | 398 |

First time a body run from machine code beats the interpreter. The
interpreted profile of the same call: `call_plain` 153, `return_plain`
289 (incl. releasing `$o`), `fetch_prop` 93 per read. What remains of
the 967 is the frame protocol on both sides (~440) plus the call row's
own glue; the next cut is a body-only frame (no pooled `Frame` readied:
arguments into a slot block, return without `release_plain` for
scalars). `bt.php` (loop at top level) gets no call row at all:
`plan_ucall_row` refuses frames without a user function.

Gates: suite 2,544 passed; PHPT gate folders clean (0 new failures)
with `BUZZS_JIT_HOT=1 BUZZS_JIT_BODY=1 BUZZS_JIT_UCALL=1`, run folder
by folder (all nine in one runner was OOM-killed at 8.8G while /tmp's
tmpfs held 7G); `/tmp/vs/bd/e.php` (throw inside a body, string and
array results, a destructor receiver, a property turning float
mid-loop) matches php8.5 with the JIT off, on, and with bodies at
`HOT=1`. Default path: only call rows test the (cached) `body_on()`
flag, after the callee's frame is readied; bodies stay opt-in.

Where the 967 go (callgrind, per call): the frame protocol
`call_plain` 153 + `return_plain` 289 (incl. `release_rooted_cv` 43 for
`$o`) = 442; the glue between trace and body `jit_row_ucall` 63 +
`ucall_planned` 78 + `body_direct` 107 + `body_enter_on` 100 = 348;
the body's machine code ~147 (three property reads with class guards,
three adds, the trampoline). Instruction-level, `body_direct` and
`body_enter_on` are straight-line already (prologues, the `St`, the
thread-locals `TRACE_VM`/`CUR_TRACE`, the exit word decoding): fusing
the four glue layers into one entry is worth ~60-100, not more. The
lever is the frame: a callee entered from machine code does not need a
pooled `Frame` readied and released by the interpreter's protocol.
Next step (design step 1 above): a body-only frame - the call row
writes the arguments into a slot block, the body runs on it, and its
`return` stores the result into the caller's slot and releases only
the slots its plan says may hold refcounted values; a `Frame` is
materialised from the block only when the body leaves early (the
`light_materialize` pattern). Target for `k()`: ~150 (body) + ~100
(entry/return) against C's 398.

### Planned calls enter bodies (7 Dec 2026, leaf state `LEAF_BODY`)

The interpreter's planned call bypasses the frame-switch hook that
enters body traces (`take_up`), so a body ran on about one call in ten;
testing for bodies there cost the default path WP +0.5% (above). Now a
plan settled as no light leaf while bodies are on gets leaf state
`LEAF_BODY` (`calls::not_light`), which rides `call_plain`'s existing
leaf branch: `call_body` readies the frame as usual, then
`jit::body_direct` runs the body (counting and compiling it once hot)
and returns in place. A refused body turns the plan back to state 2.
Bodies off: no plan gets the state, default path unchanged (WP
2,142.0M vs 2,142.3M before).

- `k()` from an interpreted top-level loop: 1,094 -> 1,007 per call
  with bodies (JIT default 1,090).
- WordPress with bodies on: 2,165.5M vs 2,142.1M off (+1.1%, 2 rounds
  each, alike within 0.1M); bodies on was +0.37% before, when they ran
  on one call in ten. Entering WP's bodies on every call makes the loss
  bigger: they are mostly handler rows (see "Handler-row bodies cannot
  win"), and each entry pays the glue (~350) and the exit decoding.
- So the order stands: native generic rows (property read/write of any
  value, string-key array access, sends) before bodies can pay on
  WordPress; the call side is now ready for them. Next measurement: per
  WP body, entries x (body cost - interpreted cost), from
  `BUZZS_JIT_DEBUG=1` exits and a callgrind per body region, to pick
  the rows that matter.

Gates: suite 2,544 passed; PHPT gate folders clean with
`BUZZS_JIT_HOT=1 BUZZS_JIT_BODY=1` at `-j 4` (at `-j 6` the runner was
OOM-killed twice at 4.5-5.3G while /tmp's tmpfs held 7.5G and other
builds ran; alone, Zend/tests peaks at 369M).

Fix (same day): `body_direct` turned away a body not compiled yet
(`body_fn` 0) before `body_enter` could count it, so under `LEAF_BODY`
such a body never got hot, compiled or refused, and its plans kept the
detour (196k `call_body` calls a WP round); calls entering a callee past
its body's head (defaulted parameters) never settled either. Now an
uncompiled body is entered (counted), and `call_body` turns a plan back
to state 2 for a refused body or an entry past the head. WordPress with
bodies on: +1.1% -> +0.7% (2,157.8M vs 2,142.4M off, 2 rounds); default
path unchanged. What is left of the loss: `body_enter_on` reached 84k
times a round, ~1,700 of them running a body (23 compiled): counting
towards the hot limit of functions called a few times per request, plus
the glue. Next: cheaper counting (or count only functions already hot
as calls), then native generic rows.

## WordPress against C, top-down (7 Dec 2026, server built from b7921fbd, JIT default)

Per measured round (4 requests, callgrind): ours 2,142M, C 731M (no
JIT), C with its tracing JIT 605M (-17%). So even a JIT as good as C's
would leave us at ~2.4x C-without-JIT: the method JIT is not the lever
for the gap; per-op work is.

Dispatch counts (executions of indirect jumps, `/tmp/vs/jmpcount.py`
on `--dump-instr` profiles): C's `execute_ex` 8.83M dispatches at 18.7
instructions each (165M, handler bodies inlined); ours `run_tape` 8.78M
at 30.5 (268M), plus `Vm::run` 0.51M, `step_ext` 0.38M, `run_call`
0.36M, `run_vm_op` 0.24M. Same number of operations as C: no compiler
or optimizer gap to speak of. The dispatch loops are +103M of the
1,411M gap; the rest is work outside them.

Builtins are near parity: `json_decode` 21.2M vs C 26.7M,
`preg_replace` 21.5M vs 20.9M, `preg_match` 12.9M vs ~12.9M,
`array_keys` 9.3M vs 6.9M; behind: `array_map` 13.8M vs 4.1M (its
callbacks), `array_merge` ~15M vs 7.4M. C's `zif_*` total ~120M plus
frameless calls ~100M. Request lifecycle small on both sides
(`declare_class` 2.5M, shutdown 1M), except `include::clear_function`:
27,169 calls, 9.6M a round, no counterpart in C (worth a look).

So, per operation of user code: C ~(165M + ~350M helpers) / 8.8M ~ 58
instructions; ours ~(2,142M - ~250M builtins) / 10.3M ~ 180: ~3x, spread
over the flat profile (run_tape 268M, return_plain 88M, isset_dim_lean
45M, dealloc/alloc 79M, run_call 34M, bind_global_cached 31M, Value
drop 28M, fe_fetch 26M, free_array 40M, call_simple_plain 24M, array
clone 24M, ...). The per-op micros measured earlier (prop read 128 vs
49, call+return 611 vs 242, isset_dim 149 vs 127) agree with this
order. Next: an op-kind ledger - for each frequent WordPress op kind,
count x (our cost - C's cost) - to rank where the 1.2G goes, instead
of the method JIT.

### The op ledger: C's WordPress cost per opcode family (7 Dec 2026)

C's hybrid VM inlines every handler into `execute_ex`; its DWARF keeps
each `HYBRID_CASE` label with an address (`readelf --debug-dump=info`
on the `php8.5-cli-dbgsym` file, `DW_TAG_label`). `/tmp/vs/cledger.py
CG` maps every instruction of `execute_ex` in a `--dump-instr` profile
to the nearest label before it: per handler the execution count (its
most-run instruction; inflated where a handler loops), its own
instructions and the inclusive cost of its out-of-line calls. Families
(operand variants merged): `target/tmp/c-families.txt` next to the
profiles. Source lines do not work: Ubuntu's build does not line up
with the php-8.5.4 tag's `zend_vm_execute.h`.

Ours against C on the same round (ours: inclusive cost of the helper
functions, `calls.py`):

| family | ours | C |
|---|---|---|
| return (`return_plain`; C leave helper + RETURN) | 358k x 610 = 218M (88M own) | ~56M |
| `global` (`bind_global_row` + `bind_global_cached`) | 168k x 220 = 37M | 170k x 34 = 5.8M |
| isset on a dimension (`isset_dim_lean` + `isset_dims`) | 400k x 117 + 14M = 61M | 526k x 80 = 42M |
| foreach fetch (`fe_fetch_v`/`kv`/`kv_any`) | 70M | `FE_FETCH_R` 500k x 23 = 12M |
| property read (`fetch_prop`) | 200k x 104 = 21M | `FETCH_OBJ_R` 260k x 31 = 8M |
| nested array writes (`assign_dims*`) | 85M | all `ASSIGN_DIM` 61M |
| builtin calls (`direct_now` + `generic_now` + `call_native`) | 212M incl. | `DO_ICALL` 131M + frameless ~97M |

Largest gaps first: return (~160M), foreach fetch (~58M), `global`
(~31M), isset dims (~19M), property reads (~13M).

`global` on the hit path, instruction by instruction: ~140 in
`bind_global_cached` (frame/literal lookups, the name compare, the
slot's reference, the proof: epoch, main frame, main's variable; then
the bind) + 25 in the row. C needs 34 because main's compiled
variables point into the symbol table (one store, nothing to prove).
Plan: a per-site cache (the epoch, the global slot index, the
reference's address), checked before anything else; the name compare
stays (a freed reference's address can be reused by another name;
holding a strong count instead would show in `debug_zval_dump`).
Expected ~20M of the 31M.

### Where the return gap goes; freeing small arrays (7 Dec 2026)

Of `return_plain`'s 218M on WordPress, 88M is its own (the protocol)
and 122M releasing locals (`release_rooted_cv`, 524k calls), 97M of
that destroying 75k arrays (`gc::release_rooted_value`, ~1,290 each;
`free_array_with` 107M incl., `release_element` 80M, dealloc 10.5M).
C destroys arrays too (`rc_dtor_func` / `zend_array_destroy`, 45-68M),
so part of the gap is the same work attributed elsewhere.

Per array freed (micro `/tmp/vs/fr/{int,str,arr}.php`: 200 arrays of
100 elements, freed on reassignment; inclusive cost of the free):
ints 1,210 vs C ~600; strings 2,310 vs C 4,987 (ours ahead); 100
one-element arrays 19,110 vs C 10,957, i.e. 155 vs ~100 per small
array. The loss is the fixed cost per array, and two frees through the
allocator are most of it (~48 instructions each through
`CountingAlloc<MiHeap>`). WordPress: 846k allocs x 45 + 846k frees x 51 =
81M (+ realloc 7.9M) vs C's ~1.0M `_emalloc*` (27-46 each) and ~0.9M
`_efree*` (17-33) ~50M: the same number of calls, ~48 vs ~28 each.

Correction (same day): that lever exists already. `php-memlimit`'s
`heap.rs` is a port of zend_mm's small bins (free-list pop/push on the
request thread). On WordPress the fast paths are ~40 (alloc) and ~45
(free) straight-line instructions: the installed flag (through the GOT
in the plain PIE build; direct in the standard non-PIE PGO build), the
thread's heap, the layout's size class (C's `_efree_56` has it at
compile time), the chunk-map test (Rust frees blocks of either heap),
the owner test, the push, the accounting and two event counters
(`allocs`/`frees`, read only by tests and `is_active`: 1 instruction a
call, ~0.08%). Remaining lever ~5-10 instructions a call (~0.4%): not
worth a structural change.

Summary of the ledger after this pass: the cheap levers are spent; what
is left is structural. Calls and returns: `return_plain` alone ~245
instructions of its own per return against C's ~60 (RETURN + leave
helper own), ~66M (3%), plus the call side (~150 vs C ~70); this is
the frame design (the shelved VM stack, stage 3.5). Globals: two stores
for main's variables (~31M, 1.5%). `foreach` fetch (~58M, 2.5%) and the
array helpers are per-op ratios of 2-4x without a single waste.

### Core exits on WordPress; `global` bound in the core (7 Dec 2026)

`run_tape`'s core is re-entered ~1.68M times a WordPress round (each
exit and re-entry ~20-40 instructions: the slot bases reloaded, the
exit path's checks), on top of a 6-instruction dispatch (C ~3). Exits
by reason/row/op a round (temporary counter, not committed): Return
386k, InitFCall 318k, `global` (BindGlobalV) 165k, Send 137k,
InitMethodCall 89k, DoCall 78k, RecvVariadic 46k, InitStaticCall 44k.

`global` left the core only because its handler needs the VM, which
the core has (`St::vm`, as `echo` uses it): `bind_global_in_core` runs
`bind_global`'s warm path in place (the bind stores into the
variable's slot, releases at most a value whose release runs nothing,
runs no user code, so the core's slot bases stay valid). WordPress
2,142.2M -> 2,133.3M (-0.42%, 3 alternating rounds, alike within
0.7M). Test `global_binds_in_the_core` (crates/php-vm/tests/
global_binds.rs). Next by the same measure: the Send exits of prepared
(unplanned) calls, `RecvVariadic`, then whatever of calls/returns can
switch frames without leaving the core.

Plain sends in the core (same day): a `Send` of the prepared call
(`St::prep`) that `run_call` would pass with `calls::send` / `send_ref`
is passed in place (`send_in_core`; quick and direct builtins keep
their own sends, which make the call). WordPress 2,133.5M -> 2,128.5M
(-0.23%, 3 alternating rounds). Test `crates/php-vm/tests/core_sends.rs`.
Day total for the core exits: WordPress 2,142.2M -> 2,128.5M (-0.64%).

### Request-end cache clearing (7 Dec 2026)

`include::clear_function` is the one WordPress ledger item with no C
counterpart: 27.2k calls, 9.6M a round (0.45%). The split:
`Code::clear_caches` costs 8.1M. Of that, 4.7M is the drops of the cache
entries of the ~8k op arrays that ran (`Option<CachedFunc>` 126k entries at
12 each, `PropCacheEntry` 41k at 31, `RuntimeCache::clear` 8k at 117, plans
8k). The rest is their per-element clear loops (~370 own instructions per
op array that ran) and ~16 for each one that did not. `clear_function`'s own
walk over params and attributes is 1.5M. The drops release the `Weak` pins of
classes and functions, so they are needed while the caches hold `Weak`s.
C resets its run-time cache with a memset because it pins nothing. A list of
the codes that ran (filled at `mark_used`) would save only the walk, ~1.8M
(0.08%), and it would need the function's statics and keep-marked semantics
carried along. Not done: at most ~0.1-0.2% even with cheaper drops.

### `foreach` steps and `global` binds, instruction level (8 Dec 2026)

`fe_fetch_v` (318k steps a WordPress round): ~61 straight-line
instructions a step against C's `FE_FETCH_R` ~23: prologue/epilogue
~12, the symbol-table and iterator-slot tests, the `Option<ForeachIter>`
niche tests, the table's layout word, the hole and end tests, the
string's interned/count test and the old value's tag test. No item
above ~6. `fe_fetch_kv` declines to `fe_fetch_kv_any` on ~70% of its
steps (the loop variables hold strings or arrays), which costs 137.
Both are the per-op ratio the ledger already lists, not one waste.

`bind_global_cached` (174k binds, 193 inclusive, plus ~17 in
`bind_global_in_core`; C ~34): the frame and literal lookups (~16), the
literal-keyed slot cache (~8), the table's `RefCell` borrow and slot
checks (~15), the name compare (13 when the handles differ, which they
do in ~90% of binds: the table's names come from main's compiled
variables, the literal is the function's own string), the remembered
proof (~25 plus a 13-instruction closure), the reference's clone and
the store into the cleared slot (~20), prologue/epilogue ~16.
The globals table's names only grow (`VarNames::to_mut` is used for a
`push` alone; `share` and the clears touch only empty or unique
private tables; request reset makes a new table and bumps the epoch).
So a per-site cache (in the code's run-time cache: epoch, slot index)
could skip the literal, the slot cache and the name compare soundly:
~30 instructions, ~5M (0.24%). The main-frame check stays (main's
variable is rebound only while main runs, which bumps the epoch, but
the current proof re-reads it on every bind and that reasoning was not
re-established). Not built: the per-site table and its audit for 0.24%.

Direct builtins in the core (same day, `direct_now_in_core`): a
`CALL_DIRECT` site's call (`run_call`'s `calls::direct_now`) made inside
the core when no prepared call waits. 57.6k calls a round leave the
core no more, ~20 instructions each: WordPress 2,128.4M -> 2,127.2M
(-0.05%, 3 alternating rounds, lower in each). Such sites with plain
sends are `CALL_PLAN` sites too (their plan settles to none), so the
arm builds the plan first as `run_call` does; a first version that
skipped plan sites never fired and cost +0.14% in code layout alone.
Test `crates/php-cli/tests/direct_calls_in_core.rs` (CLI with every
extension; JIT on and off).

### Last mechanical candidates checked (8 Dec 2026)

* `return_plain` own: ~200 a WordPress return (instruction level, 160
  straight-line + the temporaries' scan ~15 + the variables' loop ~7 a
  variable), as recorded before: no item above ~25.
* GC root buffer: `ref_roots::array_released` (111k a round, ~62
  straight-line: the collection countdown, a free slot's reuse, the
  store, the counter, the mark, as `gc_possible_root`) and
  `array_freed` (102k, ~48): at most ~2-4M over C's.
* `global` per-site cache (above): the literal's address is still
  needed for the proof, so only the slot cache and the name compare go,
  ~15 a bind, ~2.6M (0.12%). Not built.

Every remaining item of this kind is <=0.25%. WordPress stands at
2,127M against C's 731M; the gap is spread over every op (dispatch
30.5 vs 18.7 a dispatch on the same 8.8M dispatches, handler bodies
2-4x C's) rather than concentrated, so only a change of execution model
moves it: machine code for whole function bodies that calls machine
code directly (JIT-to-JIT calls and native generic rows, the parked
method-JIT step 2), or C's frame layout (one block of variables and
temporaries, temporaries freed by their consumer, main's variables in
the symbol table).

### Can a method JIT pay on WordPress? Operations per entry (8 Dec 2026)

Throwaway census (not committed: a counter per op array at each tape
dispatch in `run_core`, entries counted by its `Return` dispatches;
table `target/tmp/opsper-wp.txt` of the worktree), WordPress warm
rounds, JIT default, 21.0M dispatches over 1,634 op arrays:

| ops per entry | share of dispatches | entries | functions |
|---|---|---|---|
| <10 | 12.4% | 506k | 824 |
| 10-19 | 22.0% | 319k | 291 |
| 20-29 | 16.2% | 130k | 126 |
| 30-99 | 18.6% | 73k | 199 |
| 100-499 | 11.1% | 12k | 76 |
| >=500 | 18.7% | 2.3k | 29 |
| no `Return` (main, includes) | 1.1% | | 89 |

Half of all dispatches are in functions that run fewer than 30 ops a
call. A compiled body saves at most ~12 dispatch instructions an op, so
it cannot repay even a cheap entry (~60, a JIT-to-JIT call) there, and
today's ~350 of glue not at all. The functions with 100+ ops a call
(30%) are loops: `WP_Theme_JSON::sanitize` alone (class-wp-theme-json.php:1276,
5,050 ops a call) is 7.5% of all dispatches, five theme-json functions
~15%. That is the loop trace JIT's ground, not a method JIT's.

The loop JIT on the same run (`BUZZS_JIT_DEBUG=1`): 26 loops got hot,
all 26 rejected by the planner, with 1-16 blocking op kinds each
(median 9): calls (`DoCall` 16 regions, sends 14), `FramelessQ` 14,
`Return` 9, `ConcatCv`, `StrlenC`, `EqLitJmpC/T`, `AssignLitC`,
`FeFetchKV`, `CountC`, `FetchObjProp`, `IssetDimL`, ... Only two
regions have a single blocker (`FramelessQ`). Compiling WordPress's
loops therefore needs most of the ~30 native rows at once.

Estimate of the two remaining structural routes, per WordPress round:
* Loop traces covering the 100+-op functions (~30% of dispatches,
  ~2.6M): weeks of native rows; an upper bound of ~10% if half of
  those ops' cost goes (C's own JIT gains 17% on WordPress overall).
* The call/return protocol (C's frame layout): ~358k calls a round at
  ~600 (call ~200-250, return ~245 own, two frame switches ~90) against
  C's ~130: ~170M, ~8%. It pays on every short function (the 50%
  above), and on MediaWiki and Laravel alike.
A method JIT (compiled bodies with JIT-to-JIT calls) is the weakest of
the three on this workload: the method-JIT route is not pursued.

Correction (same day): the "C's frame layout" route above is not open
as an incremental change. It was measured before and lost each time:
2b's slot stack (f 520 -> 574), option 1 (return inside the core,
nonleaf 1,115 -> 1,231), option 2 S1 (one slot block per frame, WP
+0.8%, MW +1.3%: 83% of planned calls change the callee, and per-call
work in the slot count costs more than the pool's length stores), 3.4a
(flags word, no gain). The ~8% is the size of the call/return gap, not
what a layout change removes. What remains: (a) native loop rows for
WordPress's hot loops (~10% at most, all-or-nothing: median 9 blockers
a loop), (b) a new executor written C's way from the start (frames on a
VM stack of 16-byte slots, temporaries freed by their consumer, main's
variables in the symbol table), months, or (c) no further WordPress
work: the acceptance criterion (83/83 workloads <= 1.10x C) passes.

## Cycles, not instructions (8 Dec 2026, branch `perf/cycles`)

Everything above ranks work by instruction counts. On application
requests that ruler misses about 40% of the time. WordPress, one round
of four warm requests, `php-server` against `/usr/bin/php8.5` with
opcache (CPU time: `perf/bench/app-rounds.sh`; the misses: callgrind's
cache and branch simulation, `perf/bench/cycles.sh`; this VM has no
hardware counters):

| | C | ours, plain | ours, PGO non-PIE |
|---|---|---|---|
| instructions | 733M | 2,132M (2.9x) | 2,034M |
| CPU time | ~100 ms | ~370 ms (3.7x) | ~340 ms (3.4x) |
| first-level instruction-cache misses | 7.3M | 77.8M | 55.9M - 65M |
| last-level data-read misses | 0.10M | 1.12M | 1.23M |
| conditional branches mispredicted (simple predictor) | 8.4M | 32.2M | 34.4M |
| `CEst` = Ir + 10 L1m + 10 Bm + 100 LLm | 1.08G | 3.77G (3.5x) | 3.48G |

`CEst` follows the CPU time; the instruction count does not. C's JIT
gains nothing on WordPress in CPU time (99.7 against 100 ms).

### Code layout: BOLT (`scripts/bolt-build.sh`, `PGO_BOLT=1 scripts/pgo-build.sh`)

The hot code is spread over a 32 MB text segment (C: 8.7 MB). LLVM BOLT
rewrites the linked executable from a branch profile of its own
instrumented copy: hot functions together, the common path straight,
cold parts split away. CPU time a round:

| build, trained on | WordPress | MediaWiki |
|---|---|---|
| non-PIE, WordPress | 350 -> 299 ms (-15%) | 439 -> 378 (-14%) |
| PGO non-PIE (6 Dec profile), WordPress | 341 -> 301 ms (-12%) | 411 -> 368 (-10%) |
| `PGO_NOPIE=1 PGO_BOLT=1 scripts/pgo-build.sh` (fresh profile), MediaWiki | 334 -> 309 ms (-7.5%) | 394 -> 342 (-13%) |

Instructions -0.8%; instruction-cache misses 65M -> 41M. The gain holds
on the application the profile did not see. A PIE build does not
survive the rewrite (BOLT 21 fails on its thread-local relocations: a
segmentation fault when the first thread starts), so BOLT goes with the
non-PIE build only. `pgo-build.sh` trains `php-server` on MediaWiki and
leaves WordPress, which the measurements serve, unseen: the last row is
the honest pair (the application trained on gains ~13%, the other
~7.5%). The rewritten `php` of that build passes Zend/tests,
ext/standard/tests/array and ext/json like the build before the rewrite
(6,635 passed, none failed, no change against the baseline).

### Request-end cache clearing: where its misses are, and its bound (not built)

`CompiledUnit::clear_runtime_caches` (at each cached include, through
`opcache_precompiled_hook`) is 0.5% of the instructions and 40% of the
last-level data-read misses: 444k of 1,116k a round, with 612k
first-level misses (line-level profile of a `--profile profiling`
build). `Vm::request_reset` adds 141k (its passes over the function and
class tables, reading each function's `used` mark).

Two parts, told apart by an experiment (throwaway: `mem::forget` in
place of the drop of each cache box, chosen by an environment mask;
`perf/bench/cycles.sh`, deterministic):

| not dropped | last-level misses | `CEst` |
|---|---|---|
| (all dropped, as built) | 1.66M | 3,682M |
| `fcall_cache` | 1.59M | 3,673M |
| `class_cache` | 1.64M | 3,676M |
| `prop_cache` | 1.61M | 3,675M |
| `method_cache` | 1.51M | 3,665M |
| the run-time cache's boxes | 1.66M | 3,681M |
| the call plans | 1.64M | 3,679M |
| all six | 1.47M | 3,658M (-0.65%) |

* Dropping the entries of the ~8k codes that ran (each owns counts in
  objects that are cold by then: `Weak<Class>`, `Rc<UserFunction>`, a
  name) is worth 0.65% of `CEst` at most, 0.46% of it the method cache.
  That is the whole prize of caches that own nothing (raw pointers
  checked against a request epoch), which would change what keeps a
  class or function alive for every cache reader. Not worth it. (CPU
  time cannot show it either way: the forgetting build leaks, and runs
  ~3% slower for that.)
* The rest, ~250k last-level misses, is the walk itself: for each of the
  27k functions of the included units, its `UserFunction`, its `Code`
  (the `used` mark sits at the end of it), its parameters and
  attributes, ~9 cold lines a function to find that it did not run.
  (The first reading of the profile put these under the drops: the
  `ptr/mod.rs` lines inlined into `Code::clear_caches` are the reads of
  the marks.) With `request_reset`'s pass that is ~0.75-1.1% of `CEst`
  for a clear that visits only what ran.

What a clear proportional to the codes that ran needs: a per-thread
list a code joins when it is first marked (`CodeHandle::new`'s rare
store) and leaves when dropped (an index beside the mark, or `eval` in
a loop keeps a million dead entries), emptied when the request ends;
the include-time walk then stays only for a unit cleared a second time
in one request (the `keep` case). What stands in the way is not the
list but what else the walk does: it clears the static variables of
functions no table holds (closures, property hooks), which a list of
`Code`s cannot reach (the mark is set with only the code at hand, and
`Code` has no room for a pointer under its size guard), and it runs on
paths with no request end between two uses of a unit (a second `Vm` on
one thread, the file cache's load). A cached list of raw pointers per
unit (one line a function instead of nine) fails on the same kind of
question: `DeclTable`'s vectors are replaced whole by the file cache
(`persistence.rs`, `bytecode_cache/graph.rs`), and nothing ties a
`ClassDecl`'s methods to the list. Each variant is a soundness design
for ~1% of estimated cycles that CPU time on this box (resolution ~1%)
cannot confirm; none was built. (Clearing cannot be skipped: WordPress
answers 500 without it.)

#### Built: a flat list of a unit's codes (9 Dec 2026)

Of the variants above, the per-unit list was built after all, with the
soundness question answered by ownership instead of by invalidation:
`include::ClearList` is made by the old walk on a unit's first clear and
holds, besides the `(code, function)` pointers, its own `Rc`s of the
unit's main function and of every element of the declaration table, so
no pointer outlives what it points at; it is rebuilt when one of the
table's vectors has another buffer or length (the file cache's
replacement). Statics of hooks and closures are reached as before (the
list is the walk's own output). Clearing runs from a clone of the `Rc`,
so a destructor that includes the unit again finds a list intact.

WordPress, a round (`perf/bench/cycles.sh`, plain release build):

| | `CEst` | LL misses | of them in `CompiledUnit::clear_runtime_caches` |
|---|---|---|---|
| walk | 3,771M | 1.66M | 447k |
| list | 3,751M (-0.53%) | 1.53M | 337k |

What is left under the clear (304k) is `Code::clear_caches` of the codes
that ran: the entry drops bounded at 0.65% above.

### The return path's branches: line level (not built)

Under callgrind's predictor the release of a frame's variables is where
a return mispredicts: `release_cv_in_place`'s `match slot` 848k of 4.7M
executions a round (18%), the "is it counted" tests behind it
(`wrapping_sub(TAG_HANDLE) < HANDLE_TAGS` 608k of 3.4M, `rc.addr() & 3
== 0` 400k of 2.7M, shared with every other release and copy), the
slot loops' ends; ~2.5M with `release_rooted_cv`, of 32M in all. For
scale, the hash lookup's chain walk and key compare mispredict 680k.

These are one decision a variable (nothing, a scalar, something
counted) seen as two or three branches. Folding them into one test
would lower callgrind's count, not a processor's: after the first
misprediction the dependent branches are fetched with the right
history. php-src's `i_free_compiled_variables` makes the same decision
per variable. The whole of it is 0.7% of `CEst` under the pessimistic
predictor, a fraction of that on hardware, and there are no hardware
counters here to see it. Left as it is.

### Shrinking the code: what the compiler can do, and how wide the hot code is (8 Dec 2026)

The text segment is 33 MB against C's 8.7 MB. Does a smaller build miss
the instruction cache less? Non-PIE release builds of `php-server`,
WordPress, a round (`perf/bench/cycles.sh`, `app-rounds.sh`):

| build | text | instructions | I1 misses | `CEst` | CPU |
|---|---|---|---|---|---|
| `opt-level = 3` (as built) | 33.2 MB | 2,063M | 77.0M | 3,678M | 352 ms |
| `opt-level = 2` | 31.6 MB | 2,094M | 77.0M | 3,699M | 353 ms |
| `opt-level = "s"` | 25.5 MB | 2,256M | 80.0M | 3,908M | 377 ms |
| `"s"`, but php-vm, php-runtime, php-memlimit at 3 | 27.2 MB | 2,118M | 77.3M | 3,744M | 363 ms |
| `opt-level = 3` + BOLT (trained on MediaWiki) | | 2,055M | 48.5M | 3,367M | 311 ms |
| the same with BOLT's `-hugify` | | | | | 310 ms |

No. Optimizing for size removes a quarter of the text and not one
instruction-cache miss; it adds instructions. The misses do not come
from the size of the executable, and no profile setting is changed.
Huge pages for the hot text show nothing either.

What they come from (`perf/bench/hotset.py` on a `--dump-instr=yes`
profile: the 64-byte lines of code that carry a share of the
instructions):

| share of instructions | ours | C |
|---|---|---|
| 50% | 30 KB | 9 KB |
| 90% | 256 KB in 652 functions | 71 KB in 298 functions |
| 99% | 762 KB | 230 KB |

A request runs through 3.6x as much distinct code as C's, the same
factor as its instruction count, and a first-level cache holds 32-48 KB.
It is not one large function: `run_tape`'s hot part is 11 KB (C's
`execute_ex` 13 KB); the rest is a tail of hundreds of helpers of
1-5 KB each. By area, of the 256 KB:

| | hot code | functions |
|---|---|---|
| calls and returns | 68 KB | 98 |
| arrays | 51 KB | 117 |
| properties, objects, classes | 29 KB | 75 |
| dispatch loops | 19 KB | 9 |
| strings, memcpy | 16 KB | 69 |
| allocation, freeing, GC | 11 KB | 65 |
| pcre, json, hashes | 11 KB | 24 |
| other | 53 KB | 195 |

Calls and returns alone are as wide as everything C runs. That is the
other side of the per-shape call protocols (`call_simple_plain`,
`call_simple_method`, `call_simple_static_plain`, `call_simple_fetching`,
`leaf_now`, `direct_now`, `direct_send`, `generic_now`, `call_native`,
`call_general`, ...): each shape saved instructions and added a path,
and the instruction count, the only ruler then, could not see the cost.
So:

* the layout pass (BOLT) is the remedy for the width there is: it puts
  the 256 KB side by side (77M -> 48.5M misses);
* a change that adds a specialised path must now be judged by `CEst`
  as well as by `Ir`: an instruction saved costs a tenth of a miss
  caused;
* narrowing the hot code means fewer paths an operation, which is the
  executor's design (the call protocol first), not a build setting.

### Why the misses follow the path length, not the number of paths (8 Dec 2026)

By area, the first-level instruction-cache misses of the plain build
(77.8M a WordPress round): calls and returns 23.4M (30%), arrays 12.5M,
dispatch loops 11.9M, properties and classes 6.6M, strings 4.2M,
allocation 3.5M, other 13.9M. Calls and returns: ~65 misses for each of
the 358k calls, about as many as the 64-byte lines one call and its
return run through. With a hot set of 256 KB against a 32 KB cache,
nearly every line a call touches has been evicted since the last call.
So the misses count the lines an operation runs through, that is its
instructions: fewer call shapes would not lower them (and the
size-optimised build, denser but longer, did not), shorter paths and a
denser layout of the path taken do. The second is what the profile-fed
steps give.

### What the profile-fed steps are trained on (8 Dec 2026)

WordPress, a round, `php-server` (WordPress is never trained on):

| build | instructions | I1 misses | `CEst` | CPU |
|---|---|---|---|---|
| non-PIE | 2,063M | 77.0M | 3,678M | 352 ms |
| + BOLT trained on 3 MediaWiki pages | 2,055M | 48.5M | 3,367M | 311 ms |
| + BOLT trained on 10 kinds of MediaWiki pages | 2,055M | 47.7M | 3,356M | 306 ms |
| + BOLT trained on WordPress itself (the bound) | 2,047M | 42.0M | 3,265M | 293 ms |
| + BOLT, 3 pages, with `-icf -plt=hot -peepholes -indirect-call-promotion -jump-tables=move -frame-opt=hot` | 2,074M | 48.7M | 3,376M | 307 ms |
| PGO (benchmarks and php-src tests) | 2,009M | 60.1M | 3,450M | 330 ms |
| PGO with MediaWiki pages through `php-server` in the training | 1,966M | 56.5M | 3,366M | 315 ms |
| the same + BOLT (`PGO_NOPIE=1 PGO_BOLT=1 scripts/pgo-build.sh` as it is now) | 1,959M | 47.1M | 3,249M | 302 ms |
| (PGO + BOLT before the pages were in the PGO training) | 2,005M | 48.0M | 3,305M | 308 ms |

* The PGO training never ran a request through the server: no script
  cache hit, no request end, no application code as a server runs it.
  Ten kinds of MediaWiki pages in it (`pgo-build.sh`, when
  `timing_apps.py` installed MediaWiki) take 2.1% of WordPress's
  instructions and 4.5% of its CPU time; MediaWiki itself 396 -> 357 ms.
* More kinds of pages for BOLT help a little; more BOLT passes do not.
  Training on the measured application itself would give another 3%:
  that part is the application's own mix of builtins and paths, and is
  what a site gets by passing its own pages in `PGO_TRAIN`/`BOLT_TRAIN`.
* The rewritten `php` of the final build passes Zend/tests,
  ext/standard/tests/array and ext/json (6,635 passed, none failed).

### What still reaches `run_call` on WordPress (9 Dec 2026, census, not built)

After BOLT, `run_call` has the most first-level instruction-cache misses
of any function (2.68M of 47.8M a round, ~12 an entry; 224 KB of code
with what is inlined into it) on ~220k entries a round, ~225 instructions
of its own each: ~2.4% of `CEst`. A throwaway counter at its entry
(op, `k`, `e`, the site's plan state, the function's name), 14 rounds:

| what | entries | per round |
|---|---|---|
| `Send` into a pending call | 726k | 52k |
| `InitFCall` `CALL_PLAN`, site decided "no plan" (builtins, by-reference user functions) | 697k | 50k |
| `InitFCall` without a plan mark | 348k | 25k |
| `InitUserCall` | 331k | 24k |
| `InitFCall` `CALL_PLAN`, plan missing (first call after the request clear) | 223k | 16k |
| `InitMethodCall` `CALL_PLAN` | 163k | 12k |
| `SendArray` | 156k | 11k |
| `InitFCall` with a plan that `call_plain` declined | 74k | 5k |

The "no plan" builtins by name: `array_all` 102k and
`preg_replace_callback` 27k (user callbacks), `next` 90k and `end` 19k
(by-reference pointer moves; `in_place_site` covers pops, pushes, sorts
and `preg_match` only), `preg_match` without `$matches` 62k, then a long
tail (`array_filter`, `function_exists`, `realpath`, `sprintf`,
`strip_tags`, `get_object_vars`, `file_exists`, `strtr`, each <15k).
`next`/`end` in place would take ~8k calls a round off this path, ~0.15%
of `CEst`; each other name is less. The plans rebuilt in every request
(`plan_build_fcall`, 16k calls a round, 0.28% of `CEst` with its misses)
are the cost of clearing plans at the request end; keeping them needs
the epoch-checked caches weighed above. No single item here is worth
more than ~0.3%.

`next`/`prev`/`end`/`reset` of a variable done in place (as `array_pop`
is: `in_place_site` + `arr_mut_plain`) was built and measured: output
identical to C on ten edge cases, all tests green, WordPress `CEst`
3,751M -> 3,756M, instructions +2M. WordPress's hot `next()` is
`next($this->iterations[$nesting_level])` (`WP_Hook::apply_filters` and
`do_action`), a property-and-dim place, which a variable-only path
declines after its checks. A place path needs the write-fetch semantics
of properties (readonly, hooks, `__get`, `ArrayAccess`) for ~0.15%: not
done, reverted.

### MediaWiki: the request clear is the largest item left (9 Dec 2026)

MediaWiki, four requests (`/index.php?title=Article`, RecentChanges, the
parse API, history), `perf/bench/cycles.sh`, plain release build with the
flat clear list:

| | ours | C |
|---|---|---|
| `CEst` | 4,343M | 1,065M (ours 4.1x; WordPress 3.5x) |
| instructions | 2,097M | 627M |
| last-level data-read misses | 3.19M | 0.32M (10x) |
| first-level instruction misses | 101.2M | 10.9M |

Of the last-level misses, the request clear has ~1.14M:
`CompiledUnit::clear_runtime_caches` (inclusive) 890k on 18,733 codes
that ran (~30 a code, in `Code::clear_caches`: the cache entries' count
decrements on cold functions and classes, `PropCacheEntry` and
`MemberSlot` drops, `RuntimeCache::clear`), `Vm::request_reset` 251k.
With their first-level misses and instructions that is ~3.7% of
MediaWiki's `CEst`, against the 0.65% bounded on WordPress above. So the
non-owning caches weighed above (raw pointers whose validity follows
from the request's tables, cleared without touching their targets) are
worth more than WordPress showed: the largest single item measured on
either application. The soundness questions are those listed above
(what owns a function or class while a cache names it, units cleared
twice in a request, the file cache's replaced tables); they need a
design before code.

#### What each cache's drops cost on MediaWiki (9 Dec 2026, forget experiment)

The WordPress experiment above, repeated on MediaWiki (four requests,
`cycles.sh`, deterministic): a throwaway build that `mem::forget`s
instead of dropping the caches chosen by an environment mask.

| forgotten | `CEst` | LL misses |
|---|---|---|
| none | 4,336M | 3.23M |
| `fcall_cache` | 4,307M (-0.67%) | 2.98M |
| `method_cache` | 4,307M (-0.67%) | 2.94M |
| `rt_cache` | 4,316M (-0.46%) | 3.13M |
| `prop_cache` | 4,317M (-0.44%) | 3.11M |
| `class_cache` | 4,328M (-0.18%) | 3.19M |
| call plans | 4,329M (-0.16%) | 3.20M |
| all six | 4,271M (-1.5%) | 2.75M |

(The single figures overlap: the caches name the same cold functions and
classes.) So caches that own nothing are worth at most 1.5% on MediaWiki
and ~0.65% on WordPress. The rest of the request clear's ~3.7% is the
read of each code that ran (its cache fields, ~6 lines of `Code`) at the
next include, when they are cold; clearing a code lazily when it first
runs in a request (its lines are loaded then anyway) would save that,
and pays only together with non-owning entries (else the lazy clear
drops the same cold targets).

Design, not built:

1. Entries that own nothing. `CachedFuncKind::User(Weak)`, the
   `Weak<Class>`es of `class_cache`, `PropCacheEntry`, `MemberSlot` and
   `MethodCallCacheEntry`, the plans' `Weak<UserFunction>`: raw pointers.
   `CachedFuncKind::Builtin(Rc)` can stay (builtins are never cold).
   `MemberSlot`'s `Target::Value` (a class constant's value, owned) and
   `Target::StaticProp`'s `Rc` cell need a pointer into the class's own
   storage, which must then never be reallocated within a request.
2. The invariant that makes them sound: an entry is read only in the
   request that wrote it, and nothing it names is freed before that
   request ends. Functions and classes leave their tables only in
   `request_reset`; what must be checked case by case: closures and
   hooks (their `UserFunction` lives in an object that can die
   mid-request: no cache may name them), anonymous and `eval`-declared
   classes, a unit cleared twice in one request (the `keep` case), the
   file cache's replaced declaration tables, persistent declarations
   (`InstalledImage`), a second `Vm` on one thread. Address reuse within
   a request is then impossible because nothing named is freed.
3. Lazy clearing: `Code::used: Cell<bool>` becomes the request epoch the
   code last ran in; `CodeHandle::new`'s test compares it with the
   thread's epoch (one load more a call) and clears on a mismatch; the
   include-time list walk goes. With 1., the clear frees only the boxes.
4. Gate: tests for each case of 2. (a debug build that checks every raw
   read against a set of live addresses), the full PHPT gate, both
   applications measured.

Bound: ~1.5% (1.) + up to ~2% (3.) of MediaWiki's `CEst`, under 1.5% of
WordPress's. Cost: ~120 cache read/write sites in 10 files, and an
unsound case is undefined behaviour instead of a stale answer.

#### First step built and measured: function-cache entries by address (9 Dec 2026, reverted)

`CachedFuncKind::User` held a `UserRef`: a `Weak` as before, or, for a
function found in the function table by name (four sites), its address
and a thread request epoch (bumped where `request_reset` drops the
table, at `Vm` creation and in `Vm::discard`), checked in `upgrade()`.
Tests: an epoch unit test and a cached unit calling `f()` declared from
another file in each request; all green. `cycles.sh`:

| | before | after |
|---|---|---|
| MediaWiki | 4,351M | 4,335M (-0.37%) |
| WordPress | 3,751M | 3,755M (+0.1%; instructions +3.3M) |

The epoch test is a thread-local read on every cached-function lookup,
on the call path; on WordPress it costs more than the count decrements
it saves at the clear. Not kept (patch: `target/clr/named-userref.patch`
in the perf/cycles worktree). A version that pays would need the epoch
at hand without a thread-local read (the frame's code, the VM), which is
the lazy per-code clear of the design above, not a per-cache change.

#### MediaWiki's own items, by function (9 Dec 2026, not built)

Past the executor, the request clear and `eval`'s compile (ours 51.8M
against C's `compile_string` 38.1M: 1.36x, below the 4x average), the
largest MediaWiki-specific items are each under ~0.5% of its `CEst`:
`Frame::sync_cvs_to_symtab` 8.7M (2.3k global-scope includes a request,
`attach_globals_symbol_table`; C attaches its symbol table the same
way), `HashMap<ZStr, ZStr>::get` 8.9M with 30k last-level misses (class
name lookups from `declare_class`, `callable_check_func`,
`static_method_call_ex`, `request_reset`, ~100 instructions each),
SHA-256 9.3M (C's SSE2 transform 7.2M). No library function is far
behind C's. Nothing here is worth a change on its own.

#### Built: lazy clearing of the run-time caches (9 Dec 2026)

Step 3 of the design above, without step 1 (the caches still own what
they hold, so nothing here depends on the invariant for soundness).
`Code::epoch` is the request its caches belong to; `CodeHandle::new`
(every frame taking a code) and the two frameless accessor reads of a
callee's property cache (`calls.rs`) call `Code::ensure_epoch`, which
empties the caches on a mismatch. `bump_request_epoch` (with the JIT's
`func_table_version`) runs in `request_reset` before the tables let go,
at `Vm` creation and in `Vm::discard`. `request_reset` empties the frame
pool, so the first run of a code in a request always passes a frame
start. The include-time walk keeps only functions with static variables
(their statics; a closure's or hook's are reached only there). As in
C's opcache, a unit included again in the same request keeps its caches.

| | before | after |
|---|---|---|
| MediaWiki `CEst` | 4,351M (LL 3.24M) | 4,300M (-1.2%; LL 2.80M) |
| WordPress `CEst` | 3,751M (LL 1.53M) | 3,750M (LL 1.44M; instructions +5.9M, the epoch test on each frame start) |

Tests: php-vm 753, the suite 2,582 (incl. the request-reset tests with
cached units across requests), PHPT 8,508 passed / 0 failed (Zend,
opcache, reflection, general functions, tests/). Next, step 1
(non-owning entries, now read only after an epoch check at frame start)
is bounded at -1.5% of MediaWiki by the forget experiment.

#### Step 1 after lazy clearing: no gain (9 Dec 2026, reverted)

Non-owning function-cache entries (`UserRef::Named`, the address only,
read without a per-read check since the frame start's `ensure_epoch`
emptied older entries; a debug assertion on every read found no stale
read in php-vm's tests, the suite and 12,674 PHPT tests) on top of the
lazy clear:

| | lazy clear | + by-address function entries |
|---|---|---|
| MediaWiki `CEst` | 4,300M | 4,310M |
| WordPress `CEst` | 3,750M | 3,750M |

The forget experiment's bound was measured with the eager clear, when
every entry's target was cold. A lazy clear drops an entry when its code
is about to run, and the code is about to call the functions its entries
name: the decrements now land on lines the run loads anyway. So the
other caches' non-owning variants are not expected to pay either, and
step 1 is not pursued.

### Loop route, first step looked at again (9 Dec 2026)

Coverage audit (`BUZZS_JIT_COVER=1`) and `BUZZS_JIT_DEBUG=1` on three
warm WordPress rounds, perf/cycles 31e519c7:
* The largest refused region, 651 rows (`WP_HTML_Tag_Processor::parse_next_tag`,
  refused as "too big", limit 128), is not hot: the function is outside
  the dispatch census's top 25. Its 171 audit blockers are 8 kinds
  (`$this->p` writes 77, reads 42, class constants 32, `!`/`(bool)`,
  `&&`/`||` jumps), most of them cold branches whose caches were still
  empty at the audit's 50th entry.
* The hottest loop function, `WP_Theme_JSON::sanitize` (7.5% of
  dispatches), never reaches the loop JIT: all its loops are by-value
  `foreach`, which get no hot-loop tables (`iterates`) unless
  `BUZZS_JIT_FOREACH=1`, and that measured WP +0.59% on 7 Dec (handler
  rows save less than the hook and counting cost). Its audit lists 39
  blockers of 7 kinds: class constants (`static::VALID_*`) 21, `unset`
  of a nested element 5, element writes 5, `TypeCheck` 3, `KeyExists` 2,
  place sends 3.
* So the smallest piece of route (a) that can pay is `foreach` loops
  with native rows for FeReset/FeFetch, class-constant reads,
  nested `unset` and keyed element writes at once, guarded by the same
  measurement; less than that is measured to lose.

### `foreach` traces measured again, and what the loop route can earn (9 Dec 2026)

`BUZZS_JIT_FOREACH=1` at 31e519c7, WordPress, one warm round under
`perf/bench/cycles.sh`: Ir 2,134.5M -> 2,152.6M (+0.85%), CEst 3,770M ->
3,814M (+1.2%). Function by function the +17.8M is the watching, not
the traces: `run_tape` +9.5M (the hooked interpreter), `back_edge` +2.2M,
`back_edge_slow` +1.6M, trace code +2.0M; the `foreach` step called
from traces is 0.11M, i.e. almost no hot iteration runs compiled. Of
191 regions planned, 145 are refused, each on its first of several
blockers (place sends, class constants, element rows, `TypeCheck`,
`KeyExists`, `FeFreeOnReturn`, `IssetObjPropDim`, ...), 37 compile.

The ceiling, for the hottest case: `WP_Theme_JSON::sanitize` is 7.5% of
dispatches, about 650k a round (the census's 21M dispatches are ~2.4
rounds of ~8.7M). A trace of handler rows saves the dispatch, ~12
instructions an op: ~8M, 0.4% of a round; native rows for every op,
perhaps ~25-30 an op: ~1%. Its ops are mostly array copies and
`unset` separations whose cost is in the runtime, which no trace
removes. The hook alone costs ~0.6% (the +13M above, before any trace
pays). So compiling all of WordPress's `foreach` loops natively, weeks
of rows, nets on the order of 1-2% — far below the "~10%" bound written
above, which assumed half of every op's cost goes. The loop route is
not worth its cost on WordPress; what remains is (b) a new executor
built C's way, or (c) stopping WordPress work here.

## Lazy decoding of cached function bodies (10 Dec 2026)

A profile of `artisan route:list` against C (on the local branch `exp/core2`) named the item: a request that loads Laravel from the
file cache decodes 9,196 function bodies and calls about 1,250 of them.
The bytecode cache now leaves a function's body encoded until something
asks for its code.

What changed (php-vm only; cache `FORMAT_VERSION` 6):

- The encoder writes the leaf data of an op array — ops, lines, literals,
  places, variable names, static-variable, try and liveness tables — as one
  length-prefixed part. Nothing in it refers to the unit's graph (functions,
  classes, declaration tables), so the id tables are read as before.
- The decoder keeps that part as bytes (`PendingCode`: the bytes, the
  image's strings, and the eager rest: counts, file name, declarations).
  `UserFunction.code` became `UserFunction::code()`: one load and a test
  when the code is there, a decode on the first call otherwise
  (`LazyCode`, shared through `SharedCode` by the copies of a trait's
  method). Code of constant expressions is decoded at load, with errors
  reported as a bad cache entry. A malformed body found at first use
  panics: by then the script cannot be compiled instead; the image's
  checksum is what guards that case.
- `BUZZS_LAZY_CODE_STATS=1` prints a line per body loaded and per body
  decoded.

Measured on `artisan route:list`, second run from the file cache,
callgrind, same output as C:

| | instructions |
|---|---|
| before | 253.4M |
| lazy bodies (ops, lines, literals, places) | 223.2M |
| + names and tables in the lazy part | 216.8M (−14.5%) |
| C, for reference | 163M |

2,081 of 9,196 bodies are decoded: 661 are the files' main code, ~1,190
are called, 99 belong to constant expressions, the rest are static
closures cached at creation (`mark_used`) and a few signature checks that
print a file and line. Closure creation asked the code only for its number
of static variables; that is answered from the eager part now
(`UserFunction::num_statics`), which saved 208 decodes.

A bug this exposed: an empty array that is a hash (not a list) was
encoded as such and rebuilt as a list, and the decoder then refused the
whole entry ("array layout mismatch"). With eager decoding that was silent:
the script was compiled again on every request (php-src's
`ext/standard/tests/file/file.inc` is one such file). With lazy bodies it
became a panic at the first call, 60 failing tests. Fixed in
`decode_array`, and `encode` now decodes its own image completely before
handing it out, so a disagreement between encoder and decoder means "not
stored", never a failure at first use.

Checks: php-vm unit tests 756, php-cli suite 2,593, and Zend/tests, tests,
ext/standard, spl, reflection, json, pcre, date with the file cache on,
twice (fill, then use): 12,617 of 12,618, the one failure
(`Zend/tests/bug72594.phpt`) being the same with the eager decoder.

What is left of the load (49M + 10M lazy of the 217M): the functions'
eager part (name, parameters with types, attributes, doc comment: 28M
inclusive), the classes (26M inclusive, containing most of the functions),
and the string table (14M: every string of a unit is made a `ZStr` at
load). The next cuts in the same direction would be a lazy string table
and classes decoded at first link — both larger changes than this one,
because class tables are graph data.

Tried next and dropped (10 Dec 2026): a lazy string table (each string
made a `ZStr` when first read). `artisan route:list` from the file cache
216.4M -> 220.8M, worse: the allocation count did not move, so nearly
every string of a unit is read by the eager part (names, types, class
tables) anyway, and the index, the copy of the table and the per-read test
are pure cost. The string table is needed work, not a lever. What remains
is the class and function-header decode, which only pays if classes are
decoded at first link.

Census for lazy classes (10 Dec 2026), `artisan route:list` from the file
cache: 616 class declarations are decoded and 586 of them are linked; the
30 that are not are anonymous classes inside files loaded for something
else. The autoloader already is the lazy loader: a file is included
because its class is wanted, so there is nothing to skip. Classes decoded
at first link: dropped. What a class needs at link time (method names,
signatures for the variance checks) is also most of each function's eager
part, so that is needed work too. The cache load is at its floor for this
image format; a further cut would need an image that is used in place
(C's shared memory layout) instead of decoded.

## Cached Laravel after lazy bodies: where the instructions are (10 Dec 2026)

`artisan route:list` from the file cache, callgrind, self cost grouped by
function name (`--auto=no`; with auto-annotation on, a binary with debug
sources has its lines counted twice — the "C 163M" quoted above was that
sum; valgrind's own count for C is 127.9M).

| group | ours | C |
|---|---|---|
| dynamic linking at process start | 6.2M | 29.0M |
| cache load and decode | 34.1M | 33.4M (23M of it the checksum) |
| executor (dispatch, calls, returns, op helpers) | 63.1M | 10.3M |
| allocation | 22.0M | 15.6M |
| strings and interning | 16.8M | 4.4M |
| class declare and link | 13.8M | 4.3M |
| builtins and extensions | 13.5M | 2.3M |
| memcpy, memset, memcmp | 11.6M | 2.6M |
| hash tables | 3.2M | 5.3M |
| everything else | 32.1M | 20.6M |
| total | 216.4M | 127.9M |

The cache load is now level with C. Without process start the run is 210M
against 99M, and half of that gap is the executor group: 63M against 10M.
It is a long tail, not one function: `run_tape` 8.7M, `return_plain` 4.7M,
`Vm::run` 6.6M, `step_ext` 3.6M, `push_simple_ucall` 3.5M, then some
hundred entries under 2M each. (The names are grouped by pattern, so the
boundary between "executor" and "builtins" is rough on both sides.)

### Cold and warm: the request itself is 3.6x C (10 Dec 2026)

The "strings and interning" group above is not a topic of its own: 6M of
it is interning the 30,572 strings of the loaded units (cache load), 5M is
method-table lookups of `build_class` and the variance checks (class
link), the rest is scattered. No lever there.

What separates load from execution: `perf/bench/laravel/route_list_n.php N`
boots the application and runs `route:list` N times in one process (same
output each time). Instructions, file cache, callgrind:

| | N=1 | N=2 | N=3 | one warm request |
|---|---|---|---|---|
| ours | 216.8M | 291.6M | 368.0M | ~75.6M |
| C | 128.1M | 147.9M | 169.4M | ~20.6M |

So the first request is 141M of loading on our side against 107M on C's
(29M of C's being dynamic linking), a ratio of 1.3, and the request
proper is 75.6M against 20.6M, a ratio of 3.6. That is the same picture
as WordPress (2,168M against 731M): about 23,000 user calls per request
at ~3,250 instructions each, against ~900 in C. The warm request's
largest entries are `run_tape` 10.1M, `return_plain` 5.2M, `Vm::run`
2.7M, `push_simple_ucall` 2.6M, `step_ext` 2.4M, `run_call` 2.2M and a
tail of 32M in entries under 0.35M; C's whole executor is about 6M.

Consequence: for a deployed Laravel (a server process, classes loaded
once), the load work done today is a one-time cost and the request is
where the factor is. It is the execution-model gap recorded under
"Last mechanical candidates", not something a cache change reaches.

### The warm Laravel request by op and by group (10 Dec 2026)

Census (throwaway counters in `run_tape`'s loop and `Vm::run`'s, N=3 minus
N=2): one warm `route:list` is about 230,000 dispatches and 24,000 user
calls, nine ops per call.

| where | dispatches | largest kinds |
|---|---|---|
| tape core loop | 178,700 | Exit 36,700, CallInit 24,000, Ext 14,100, JmpZT 10,200, AssignT 5,900, VmOp 5,500 |
| `step_ext` | 26,200 | Send 13,200, InitMethodCall 4,600, RecvInit 3,100, New 1,500, InitFCall 1,100 |
| `Vm::run` (old loop) | 24,600 | Send 5,300, InitStaticCall 2,900, DoCall 2,300, Return 1,500, InitMethodCall 1,300 |
| `run_vm_op` | 5,500 | MakeClosure 3,100, Unset 500, RecvVariadic 450 |

Self cost of the same request, grouped by function name:

| group | instructions |
|---|---|
| calls and returns (protocol, frames, sends, receives) | 25.3M |
| tape core loop | 10.1M |
| other tape handlers | 8.1M |
| old interpreter loop, `step_ext`, VM ops | 6.9M |
| objects, properties, classes, closures | 5.2M |
| allocation, drops | 5.8M |
| builtins | 2.8M |
| everything else | 12.9M |
| total | 77.1M |

Reading: the ops themselves are not the factor (56 instructions per tape
dispatch). A third of the request is call protocol, at about 1,050
instructions per call, against 611 for the plain call of the micro
benchmark: Laravel's calls are not the shapes specialised for WordPress.
(The 36,700 `Exit`s are mostly returns, not calls leaving the tape: see
the census below.) Sends and method-call inits run in `step_ext` or the
old loop; `RecvInit` (default
values), typed parameters (`param_accepts`), `new`, static calls and
closure creation (3,400 per request) are all on the general path. So the
next lever on this workload is the one that paid on WordPress, widened to
these shapes — a census of `call_general` by plan shape on this script —
before any change of execution model.

### Laravel's calls by shape (10 Dec 2026)

Census of the warm request (throwaway counters, kept as
`target/tmp/census-calls.patch` in the worktree): about 27,000 user calls.

| path | calls | |
|---|---|---|
| planned, simple shape | 9,600 | method 5,750, static 3,200, function 440, static with places 190 |
| planned, `call_general` | 6,500 | typed parameters 4,500 (1,360 of them on a temporary receiver), temporary receiver untyped 840, getter 1,130, place argument on a method 400 |
| not planned (`push_simple_ucall`) | 10,200 | below |
| `push_user_call` | 650 | |

The unplanned 10,200 by what stands between the init and the call:

| what | calls |
|---|---|
| a closure made as an argument (`->each(function ...)`) | 3,275 (2,300 on a temporary receiver) |
| a nested call as an argument | 2,000 |
| place arguments only, static call or `new` | 1,245 + 600 + ~450 |
| literal or no arguments only | ~1,600 |
| other computed arguments (array literals, concatenation, `??`) | ~1,000 |
| `new` in all | 1,170; argument unpacking 86 |

By init kind: method on a temporary 2,650, static 2,570, method on a
variable 1,420, method on `$this` 1,180, `new` 1,170, function 1,050,
dynamic 180.

So three shapes cover most of what is off the fast paths: typed
parameters in a plan (4,500), a closure or a nested call computed between
the sends (5,300), and a temporary receiver (about 4,800 across both
tables, overlapping the other two).

### What each shape costs, and typed parameters tried (10 Dec 2026)

`perf/bench/laravel/shapes/*.php N`: a loop of `$o->m(arg)` where `m`
calls a leaf method; instructions per iteration (two user calls), JIT off:

| argument or receiver | ours | C | ours over the plain case | C over its plain case |
|---|---|---|---|---|
| a variable | 1,060 | 345 | | |
| typed parameters and return (`string`) | 1,557 | 395 | +497 | +50 |
| a closure made in the argument | 3,087 | 887 | +2,027 | +542 |
| a nested call as the argument | 2,011 | 511 | +951 | +166 |
| receiver `(clone $o)` | 1,736 | 708 | +676 | +363 |

Where the differences are (profile diffs against the plain case):

- typed: the type test itself is 27 instructions a call
  (`param_accepts`). The rest is the leaf callee losing its light frame
  (`light_settle` bars typed plans: a real frame and `return_plain`
  instead, +230) and `call_general` instead of `call_simple_method`
  (+200 for the two calls).
- closure argument: about 560 for the unplanned call (`step_ext` sends,
  `init_method_call_in`, `push_simple_ucall`) and about 1,400 for making
  and freeing the closure object: three allocations (object block, its
  extra box, the closure data), GC registration of the native state,
  `make_closure` through `run_vm_op`.

Tried: typed plans on the simple shapes (`simple_shape` without the
`!typed` test, a `typed_args_pass` after `simple_args_pass`). Micro 1,557
-> 1,508; the warm Laravel request 76.43M -> 76.68M: nothing. Laravel's
typed calls are not leaves, and `call_general` with its test in the loop
is about as cheap as a simple shape plus a separate type pass. Reverted.

Upper bound of the whole shape programme on this workload: 27,000 calls
at the micro floor of 611 would be 16.5M against the 25.3M measured for
calls and returns, 12% of the warm request, leaving it at 3.2x C. The
gap is the per-call floor itself (611 against C's 242) and the per-object
cost (a closure: 1,400 against about 450), not the choice of path.

### Closure objects in one allocation (10 Dec 2026)

A closure was an object block, its `ObjExtra` and a boxed `ClosureData`.
It is now made by `object::new_native_object` (the data in the object's
block, as `zend_closure`); the seven places that borrowed the boxed state
directly read it through `object::internal_ref`. `NativeBlock`'s drop
tells weak references and maps first, lets the state go, and frees the
handle last, as `zend_objects_store_del` does (two php-src tests pin the
two orders: `partial_application/variation_nocall_002.phpt` and
`gh8962.phpt`).

Micro (`shapes/clos.php`): 3,087 -> 2,710 per iteration. Laravel: N=2
291.6M -> 290.3M, N=3 368.0M -> 366.4M; the warm request 76.4M -> 76.1M
(-0.4%). Less than the micro promised (3,400 closures a request): most
of Laravel's closures capture variables or `$this`, whose cost is the
captures, not the block. Checks: 12,886 php-src tests (Zend, reflection,
spl, standard, date, intl, tests), php-vm 756, php-cli suite 2,593.
Clippy was not run on this change.

## The execution-model question, with the Laravel numbers (10 Dec 2026)

A design note, no code. It puts what this file has measured next to the
warm Laravel request, to say what each route can and cannot earn.

**The facts, each measured above.**

1. A warm Laravel request is 76M instructions against C's 20.6M (3.6x);
   WordPress is 2,168M against 731M (3.0x). The acceptance criterion
   (83/83 workloads within 1.10x of C) passes; neither application
   request is in that set.
2. Of the 76M: calls and returns 25M (27,000 calls at ~930), the tape's
   loop 10M, its handlers 8M, the old loop and its fallbacks 7M, objects
   5M, allocation 6M, the rest 15M. C's whole executor is ~6M. So with
   every call free the request would still be 2.5x C: the factor is in
   every group, a third of it in calls.
3. Per call: php-vm 387-611, C 148-242, the kernel (`exp/core2`) 84-90.
   A leaf on php-vm's light frame still costs 416 (call 133, return 113,
   entering a core 98, leaving `run_tape` 48): the cost is how the call
   code is written and one core entry per call, not where the slots are.
4. What lost, and must not be tried again in the same form: the slot
   stack (2b), the return or the call inside the big-match core (state
   becomes loop-carried: +90 to +120 a call), one slot block per pooled
   frame (S1: +0.8 to +1.3% on the applications), the flags word (3.4a),
   a method JIT (half of all dispatches are in functions under 30 ops a
   call), the kernel as a second executor per callee (a call across the
   bridge 1,057 against 464), typed plans on the simple shapes, a lazy
   string table.
5. What the kernel showed that php-vm does not have: handlers as
   functions that jump to the next one with `ip`, `fp` and the state as
   arguments (no loop-carried state, the call and the return are
   handlers like any other), frames as a bump of a slot stack, values
   let go without a call.

**The routes.**

*A. Stop here.* The criterion passes. The cache load is level with C;
a deployed application is at 3-3.6x C per request, with no incremental
item above ~1% left on either application.

*B. Calls and returns as handlers, on nested light frames.* The one
combination not yet tried: php-vm's tape in handler form (5), with the
simple-shape call and the plain return as handlers that never leave it,
on light frames that nest (today only a leaf gets one), a real `Frame`
made only when something asks for one (a throw, a backtrace,
`func_get_args`, a generator, a fiber, the debugger hooks). It removes
the core entries and exits (3) without the loop-carried state that sank
option 1 (4), and without S1's boundary cost, because a light frame's
slots are bumped, not pooled. Ceiling on Laravel: the simple and typed
plans are 16,000 of 27,000 calls; at ~250 instead of ~930 that is 11M,
14% of the warm request (3.6x -> 3.1x), about 6% of WordPress. Cost:
the handler form touches all of `run_tape` (some 170 arms), and every
reader of `vm.frames` must be able to ask for a real frame ("Stage 3.6:
the sites, classified" lists them). Three to five weeks, and the first
measurable result comes only after the handler form exists. A cheap
first test exists, though: the handler form alone, for the existing
light leaf call, on the `fcall` micro (416 today); if a leaf call does
not get under ~250 there, B is dead and has cost two or three days.

*C. The kernel's design as php-vm's executor throughout.* The only
route that addresses every group in (2), and the only one that could
reach parity. It is `exec/` and `call.rs` again (some 70,000 lines) on
the existing classes, objects and builtins: months, with the
applications slower or unchanged until most of a request's call tree
runs in it (the bridge measurement). Not recommended as a next step;
B's handler form is its first piece anyway, so B's cheap test is also
the first evidence for or against C.

**Recommendation.** A, or B's two-to-three-day test with its kill
criterion (a light leaf call under 250 on `fcall`). Not C before that
test, and no further incremental work on the applications.

## Route C, step 1 result and what a warm Laravel request is made of (10 Dec 2026)

Step 1 (handler chain, scalar leaf call and return in line): the leaf call micro went
466 -> 225 instructions per iteration (C 193). The gate is passed; Laravel did not move,
and the census below says why.

One warm `route:list` request (run(3) - run(2), 77.1M instructions, C 21.4M) makes
**25,798 calls**. By call site:

| site                                  | calls | share |
|---------------------------------------|------:|------:|
| `$this->m()`                          | 5,599 | 21.7% |
| no plan (builtins, dynamic, closures) | 5,256 | 20.4% |
| not a planned kind (`k` 0 or 2)       | 4,418 | 17.1% |
| `$var->m()`                           | 3,645 | 14.1% |
| `C::m()`                              | 2,274 |  8.8% |
| `expr->m()`                           | 2,223 |  8.6% |
| `self::`/`parent::`/`static::`        | 1,906 |  7.4% |
| function by name                      |   477 |  1.8% |

**No call is a light leaf call** (0 of 25,798): of the planned callees 42% make a call
themselves, 34% send arguments, 27% init a method call, 23% assign a variable, 18% read a
property, 17% create an object, 11% run a `foreach`; 5,826 have a return type and 4,531
typed parameters. Light frames (a callee of numeric ops only, never nested) are the wrong
base for application code: the chain has to make calls onto real frames.

Where the 77.1M go (self cost): `run_tape` 13.3%, `return_plain` 6.8%,
`push_simple_ucall` 3.3%, `step_ext` 3.2%, `run_call` 2.8%, `Vm::run` 2.5%, then a flat
tail (nothing else above 2%). Everything that is call or return protocol adds up to about
17.5M = 23% (about 680 per call, as the micros say). So:

- free calls would save at most 23% of the request; C-priced calls (about 240) about 15%;
- the other 77% is a flat tail of per-operation cost, each about 3x C's.

The gap to C (3.6x) is therefore not a call problem with a per-op remainder, but per-op
cost everywhere, which is what the kernel's value and frame layout addresses and what no
single handler does. Consequence for the order of work: step 2 is not "nest light frames"
but "the chain runs real frames": the handler set has to cover the ops of the census
above (Send/DoCall/InitMethodCall, AssignCv, FetchObjProp, New, FeFetch, TypeCheck) on
the frame the engine already has, before any of it shows in a request.
