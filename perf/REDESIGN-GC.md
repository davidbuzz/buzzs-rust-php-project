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
| 1. unowned nodes (6e6b7b15) | 144.4M (-6.9%) | 260.565G / 260.591G (-0.63%) | 129.189G / 129.189G (-0.08%) |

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

Step 2 (the mark word) is written but not built or measured:
`~/.cache/phprust-scratch/gcwork/step2-markword.diff` (on 6e6b7b15).
