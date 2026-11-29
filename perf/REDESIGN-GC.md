# The cycle collector: measurements and a cheaper structure (issue #45, step 3)

Branch `perf/redesign-gc` on be87fb3f. aarch64, instruction counts
(`instructions:u`), release builds with line tables
(`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`).

## What the collector does on the MediaWiki Api ruler

`mwmeasure.sh <bin> includes --filter 'MediaWiki\\Tests\\Api'` (1,634
tests), with a pass trace (`BUZZS_GC_TRACE`, a local patch, not committed)
and `gcstat2.php` prepended:

| | |
|---|---:|
| collections (`gc_status()['runs']`) | 129 |
| passes traced (2 are full: the prepend's final `gc_collect_cycles()` and one test) | 131 |
| object roots per pass, mean / median / max | 9,334 / 5,767 / 63,365 |
| array and reference roots per pass, mean / median | 5,593 / 3,086 |
| nodes visited, total | 38.85M |
| nodes visited per pass, mean / median / max | 296,582 / 203,550 / 1,609,420 |
| edges recorded, total | 109.7M (2.8 per node) |
| garbage found, total | 2.76M (7.1% of the nodes) |
| threshold at the end | 99,790 |

So 93% of what a run visits is live: the cost of a run is the live graph
reachable from the roots (the service container, caches, the test case
objects), and the threshold (master's `gc_adjust_threshold`, live/8)
keeps the number of runs down as that graph grows. php-src visits the
same nodes (its `gc_mark_roots` walks everything reachable from the
roots); what differs is the constant per node.

At 12% of the run (perf: `gc_run` 6.9%, `intern_obj` 2.3%, `intern_arr`
1.9%, `buffer_obj_data` 1.0%, `released_array` 0.3%), the collector costs
~32G instructions for 38.85M nodes: ~840 instructions per node visited,
or ~290 per edge.

## Per node on the synthetic graph (`mwbench/gcb.php 100000`)

One explicit `gc_collect_cycles()` over 100,000 objects with arrays
(337,505 nodes, 475,002 edges; per run = (runs 4 - runs 1) / 3):

| | per run | per node |
|---|---:|---:|
| C 8.5 (`perf-docker.sh`) | 35.3M | 105 |
| ours, be87fb3f | 155.1M | 460 |

callgrind, by function, per run (be87fb3f):

| Part | Instructions |
|---|---:|
| `gc_run` body (build loop, `expand`, `analyze`, the free/forget loops, all inlined) | 93.8M |
| `Graph::push_node` (chunked node list, `flags` and `internal` pushes) | 23.6M |
| `drop_glue::<Handle>` (releasing the graph's handle of every node) | 9.5M |
| `Graph::intern_obj` (downcast, index lookup, handle clone) | 8.6M |
| `Graph::set_obj_node` | 5.2M |
| drop of the upgraded roots / live-object handles | 5.1M |
| `Graph::intern_arr` | 3.7M |
| `object::live_objects` (full runs only) | 2.7M |
| drop of the node list | 2.0M |

By source line the largest are the per-value `match` of `intern` (18 per
node: each property and element visited, scalars included), the pushes
(`raw_vec` growth tests, ~25), the slice index checks of the per-node
side tables (~25) and the handle clones/drops (~40).

perf's sampled attribution (`perf record -e instructions:u`) puts much of
`gc_run` on the array iteration lines; that is skid after cache-missing
loads, not instructions — use callgrind for the breakdown.

## Design

The graph is the right shape for the analysis (php-src's trial deletion
becomes an edge count per node, then liveness spread along recorded
edges, without decrementing counts the `Rc` model cannot decrement), and
the order it gives (BFS) is what the destructor, object-id and
`gc_status()` emulation depends on. So the structure stays; what goes is
the per-node overhead around it, in this order:

1. **Unowned nodes** (commit 1). The graph holds no handle: a node is a
   bitwise copy of the handle it was found through (`ManuallyDrop`, never
   dropped), valid because a pass runs no PHP code while the graph is
   used. The handles the pass itself takes (roots upgraded from the weak
   buffers, the live objects of a full run, zombies of the re-run) are
   kept until the analysis is over and counted in `internal` as edges, so
   `external = strong - internal` as before. The garbage nodes (7% on MW)
   are turned into owned handles before the pass releases its own and
   before any destructor runs. Removes a clone and a release per node
   (and the drop glue walk over live nodes). Expected ~40/node.
2. **One mark word per node.** `flags` (u8) and `internal` (u32) become
   one `u32` (three flag bits, the count above them): one push and one
   bounds check fewer per node, one fewer per edge counted. Expected
   ~15/node.
3. **Object nodes found from the object.** A `gc_node` word in
   `ObjectData` (php-src's `GC_INFO`/colour bits) holding the node index
   with the run's stamp, instead of `obj_index` by handle (a resize to
   the largest handle on each run and a random access into a second
   table). Expected ~10/node on object-heavy graphs.
4. **Leaf arrays without a node.** A refcount-1 array whose elements are
   all scalars and strings has no outgoing edge and exactly one holder:
   it is live exactly when its holder is, and garbage exactly when its
   holder is. It needs no node, no edge and no liveness step, only to be
   counted: in `visited` (the threshold) and, when its holder turns out
   garbage, in the collected count (php-src counts arrays). A per-node
   "leaf arrays held" counter carries both. The order of the remaining
   nodes changes, but the order of objects (destructors, ids, buffer
   slots) does not, as arrays take no root buffer slot except as garbage
   placeholders, whose count would also be kept. The riskiest step; it
   needs its own PHPT and probe-script check. Expected the largest
   saving on MW, where most arrays are small option and config tables.
5. **Skipping live subgraphs** (php-src does not) would change `visited`
   and so the run count; out of bounds while the threshold must match
   master.

Behaviour that must not move: node order (BFS from the roots in slot
order), `visited` (the threshold), the destructor order (`white_order`,
`remove_nested`), the free order, and the counts in `gc_status()`.

## Results

| Step | gcb per run | MW Api (2 rounds) | Laravel unit (2 rounds) |
|---|---:|---:|---:|
| be87fb3f | 155.1M | 262.229G / 262.233G | 129.288G / 129.287G |
| 1. unowned nodes (b2bb2ab2) | 144.4M (-6.9%) | 260.565G / 260.591G (-0.63%) | 129.189G / 129.189G (-0.08%) |
| 87b113e6 (step 1 + the frame header view) | 144.4M | 260.578G / 260.563G | 129.194G / 129.193G |
| 2. one mark word (e1208216) | 140.75M (-2.5%) | 260.214G / 260.162G (-0.15%) | 129.172G / 129.143G (-0.03%) |
| 3. object node index in the header | not done | | |
| 4. leaf arrays without a node (37571551) | 125.5M (-10.8%) | 258.936G / 259.011G (-0.47%) | 129.173G / 129.170G (0) |
| A. only unowned handles in the nodes (08b4f97b) | 114.8M (-8.5%) | 257.688G / 257.717G (-0.48%) | 129.121G / 129.121G (-0.04%) |
| d2b0d332 (steps 1-4, A integrated) | 114.8M | 257.564G / 257.589G | 129.089G / 129.089G |
| B1. exact "in the root buffer" mark | 114.8M (0) | 255.411G / 255.386G (-0.85%) | 128.794G / 128.794G (-0.23%) |

C 8.5 on gcb: 35.3M a collection. After step A we are at 3.25x (from 4.4x).

Step 1 first measured *worse* (165.1M): with the graph's `intern` no
longer inlined into the expansion, every scalar property paid a call.
`Graph::edge` now tests the tag inline and calls out only for objects,
arrays and references.

Checks for step 1: PHPT on the 17 directories (Zend/tests with its gc
tests, tests/lang, tests/classes, ext/standard's general_functions,
array, strings, class_object, serialize, ext/spl, simplexml, dom, date,
reflection, zend_test, pcre, mbstring, json): 0 of 12,636 results
changed against be87fb3f; `mwbench/gc2.php`..`gc7.php`, every case 1-20:
output identical; `cargo test -p php-vm`: only the known
`float_math_matches_the_handlers` failure; no new clippy warning in the
gc modules.

The same checks passed for steps 2 and 4 (step 4's PHPT run covers
Zend/tests/gc_*, Zend/tests/gc/ and ext/standard/tests/general_functions/gc_*),
plus `gcwork/probe/leaf.php`: `gc_collect_cycles()` results, `gc_status()`
without the times, destructor order and object ids, over leaf arrays
under plain and destructor objects, in automatic and full runs.

Step 3 was dropped. It saves about nothing: a header read in place of one
bounds-checked load per object edge, paid back by a pass clearing the
header after each run. `ObjectData` is at its 104-byte budget, so the
index would live in `oflags`' 23 free bits, and a pass that unwinds
without clearing them leaves indexes a later pass would trust (a memory
safety risk unless every lookup is checked again, which costs the saving).

Step 4's first version rebuilt the graph with a node per array whenever
garbage had a pending destructor (the destructor phase walks garbage
arrays for their buffer slots). On MW that is most runs: +4.5% on the
ruler. The version committed gives each leaf an id after the nodes,
used only by those walks, and needs no rebuild.

## What is left (after step 4)

perf on the MW Api ruler (`php-gc-4b`, `instructions:u` sampled; per-symbol
shares, so skid within a function does not matter):

| Symbol | Share |
|---|---:|
| `gc_run` (collection, everything inlined: build, analyze, free) | 7.05% |
| `buffer_obj_data` (buffering an object root, mutator side) | 1.41% |
| `released_array` + `ref_roots::array_released` | 0.40% |
| `Graph::intern_arr` | 0.39% |
| `root_shared_obj` + `RootBuffer::insert_new` + `RootBuffer::remove` | 0.56% |

gcb per collection (callgrind): `gc_run` body 85.4M, `push_node` 17.5M,
`RawVec<u32>::grow_one` 9.2M (callgrind's label for pushes inlined into
the analysis), `intern_arr` 6.5M, `live_objects` 2.7M (full runs only).

Step A dropped the node handle's owned and placeholder variants (no drop
glue in the node list; the expansion copies the unowned handle instead
of moving it out and back). The free phase takes its owned handles into
a list of its own, in node order, releasing the node chunks as it walks
them. Reserving the vectors from the previous pass's size was left out:
it would move `memory_get_peak_usage()` for little.

The root buffer (option B) keeps its `Weak` handles. A raw entry would
dangle: during an automatic run the roots buffered since it became due
(`late` in `gc_safe_point`) are held outside `GcState`, and an object
freed during the run (destructors, the free phase) removes its entry
only from `s.roots` and `s.frozen`; `append` then skips the dead entry
by its weak count. A free while the state is borrowed is another "freed
without notice" path (`drop_dead`).

### B1: the root buffer's "already buffered" test

callgrind on the `ApiParseTest` slice (73 tests, 44.7G): 11.95M releases
of shared object handles reached `root_shared_obj`, and 94% of them found
the object buffered already, at ~74 instructions each (the state's TLS
and `RefCell`, the `by_handle` lookup and slot compare); php-src's
`GC_INFO` test is ~5. `oflags::GC_ROOTED` marks exactly the objects of
`GcState::roots`: set by `insert_new` and `append`, cleared by `release`,
and moved with the buffer by `RootBuffer::set_current` (freeze, thaw, the
due run's swap, request startup). A release of a marked object is a flag
test inline. The mark mirrors what `contains` answered, so an object in
the frozen or late buffer is buffered again exactly as before; MW's run,
threshold and root counts are unchanged (129 runs, threshold 99,815,
18,397 roots at the end, both binaries). A debug assertion compares the
mark with the buffer at every buffering: no mismatch in the php-vm tests
or under a debug build over Zend/tests, tests/classes and
general_functions (6,374 tests, results identical to the release build).

The entries keep a pointer to their object's data for the mark (read only
while the weak handle says the object is alive): a first version upgraded
the weak handle for each mark change and cost +32.6M on a synthetic build
of 100,000 objects with 40,000 roots (`gcwork/st.php`); with the pointer it
is +5.4M there (the marks moved with the buffer at each due run), against
-2.2G on MW Api.
