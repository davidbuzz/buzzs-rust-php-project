# Stage 3.6: frame-index sites by class

Taken on e827f48a (2 Dec 2026). Line numbers drift: recheck each before
converting it. See `REDESIGN-FRAMES.md`, "Stage 3.6: the sites,
classified", for what each class needs. Not listed: plain `last()`,
`last_mut()`, `push`, `pop`, `clear`, `ensure_pooled`, `release_*` calls
(all LOCAL) and `FrameStack` itself (`vm.rs` ~848-1500).

## LOCAL (233): unchanged after the swap

- php-ext-zendtest/src/compile.rs:77,79 (push, `execute(base)`, truncate)
- php-ext-simplexml/src/host.rs:88 (top frame only)
- php-ext-intl/src/core.rs:178 (nearest builtin; the top is a builtin there)
- php-vm/src/include.rs:794,796,797,1041,1043,1048,1051,1079,1081,1084,1190,1464,1466,1469
- php-vm/src/generator.rs:294,295,348,349,371,405,472,495,746,940
- php-vm/src/classlink.rs:457; closure.rs:445; pfa.rs:783,785; props.rs:1929; errors.rs:185
- php-vm/src/observer.rs:333,363,365,390 (check their callers pass current-stack indices)
- php-vm/src/special.rs:1778,1779,1856,1858,1859,1871,1898
- php-vm/src/place.rs:1768,1830,1922,1958,1974,2014,2037,3208,5123,5222
- php-vm/src/vm.rs:4885,5060; lib.rs:355
- php-vm/src/exec.rs:1072,1077,1084,1091,1102,1132,1159,1160,1176,1178,1224,1250,1253,1258,1351,1538,1540,1568,2712,2713,3801,3806,3808,3810,3813,3832,3837,3838,3840-3843,3852
- php-vm/src/exec/tape.rs:2153,2575
- php-vm/src/call.rs:2357,2363,2529,2535,2578,2590,2595,2800,2803,2814,2823,2931,2934,2937,2939,2952,2968,2977,2982,3391,6184 (depth limit: per stack),3450,3485,3493,3589,3596,6231,6260,3731,3805,3817,3819,3905,3961,3973,4021,4027,4049,4050,4587,4594,4617,4656,4709,4750,4787,4799,4920,5036,5040,5041,5046,5047,5050,5069,5099,5102,5743,5770,6079,6262
- php-vm/src/exec/tape/calls.rs: 79 sites of the planned call protocol (caller `live-1`, callee pooled at `live`). 5501, 5585, 5858 use `pooled_at_mut(live - 1)` unchecked: a fiber stack must never be empty when they run (the hidden bottom frame ensures it).

## CALLER (60): correct with a hidden bottom frame per fiber stack

- php-ext-bcmath/src/number.rs:85; php-ext-gmp/src/lib.rs:83; php-ext-zendtest/src/util.rs:19,23 (`caller_strict`)
- php-ext-pdo/src/host.rs:182,188 (`used_ret`)
- php-ext-stdarr/src/funcs.rs:33,34; symtab.rs:51,52,82,116,127 (`CallerSymbols` keeps the caller's index: key by (stack, index))
- php-ext-stdmisc/src/text.rs:436 (may look two frames down)
- php-ext-zendtest/src/classes.rs:996,997; functions.rs:194,196 (marginal)
- php-vm/src/ext.rs:1244,1246; closure.rs:805,808; enums.rs:341,344; builtins/array.rs:116,120
- php-vm/src/builtins/core.rs:15,34,40,91,97,110,341,342,382,383,395,396,745,746,826,827,1805,1808,1956,1957,1958,1992,1994,2016,2074,2075,2156
- php-vm/src/exec.rs:3845,3846,3847 (symbol table of `fidx-1`)
- php-vm/src/call.rs:5187,5400 (`rev().nth(1)`, may look two down),5365 (`attribute_caller_site`)
- php-vm/src/vm.rs:5072 (`rebuild_symbol_table(idx)`: needs (stack, index))

## WALK (92): `walk_frames()`

Nearest-match searches (45), crossing only when the whole fiber stack is builtins:
- php-ext-intl/src/core.rs:414; php-ext-mysqli/src/props.rs:366; php-ext-pdo/src/host.rs:147; php-ext-session/src/host.rs:143
- php-ext-spl/src/dispatch.rs:734; host.rs:820; php-ext-stdmisc/src/ctx.rs:70; php-ext-streams/src/errors.rs:185; http.rs:52,55,139
- php-ext-zendtest/src/functions.rs:635,641
- php-vm/src/rtcache.rs:789; reflection.rs:593,599,601; ext.rs:1476,1482,1484; exceptions.rs:869,875,877,167,174,216
- php-vm/src/classlink.rs:218,336; builtins/core.rs:230,1850; typed_refs.rs:435; enums/callable.rs:51
- php-vm/src/props.rs:337,971,1119; errors.rs:88,117,141; reflection/attribute.rs:347; exec.rs:3944; call.rs:1094,1100,5206,5209,5395

Full walks and index keys (26):
- php-ext-streams/src/userfilter.rs:157,226
- php-vm/src/gc/collect.rs:198 (GC root scan: include `vm.resumers`)
- php-vm/src/props.rs:250; errors.rs:100
- php-vm/src/exceptions.rs:144,230,253,287,310,311,312,316,506,518,554,348,419 (backtrace; 348/419 compare `attribute_call_sites`/`trampoline_entry` with an index)
- php-vm/src/reflection/attribute.rs:558 (records `attribute_call_sites`); call.rs:3592 (records `trampoline_entry`)
- php-vm/src/builtins/dump.rs:566; place.rs:3361,3385; vm.rs:5114; reflection/misc.rs:365,375

ROOT, frame 0 taken as `{main}` (21): `root_frames()`, converted with the swap:
- php-vm/src/rtcache.rs:178 (`GlobalCv`); exec/tape.rs:3734 (`global_slot_addr`)
- php-vm/src/exec/spec.rs:1014,1077,1146,1217,1267 (cached global reads)
- php-vm/src/place.rs:1865,1887,1894,1895,6045,6049
- php-vm/src/vm.rs:5091,5093,5133,5134 (`main_is_global_top`),5148,5175,5241,5249

## FIBER (43): removed or rewritten

- php-vm/src/fiber.rs:92,267,290,291,307,323,325,330,339,340,343,344,365,377,408,409,420,460,464,557,569,618,622,872
- php-vm/src/gc/traverse.rs:378 (suspended `FiberData.frames`)
- php-vm/src/exceptions.rs:290 (`{detached fiber}` stop marker)
- php-vm/src/reflection/misc.rs:625,635 (`fiber_location`; a running non-innermost fiber reads the wrong top today),703,714-722,728,731,733,734 (`ReflectionFiber::getTrace`)
- php-ext-zendtest/src/observer.rs:95,96
