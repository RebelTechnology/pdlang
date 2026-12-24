# DESIGN — Pd externals: the externals runtime, the descriptor, the two seams

Pd modes only (`-fcompat=libpd`,
`-fcompat=pdlang`): hvcc has no such classes and keeps refusing them. A third-party external is pre-existing compiled C that
pdlang LINKS and never emits; pdlang emits the call sites and the host-placed state, the externals runtime (the host side of `m_pd.h`)
is hand-written C, and clang builds the external and the runtime. Arbitrary user-supplied externals stay out: only a curated,
generator-processed set with committed descriptors is in scope. `docs/PROPOSAL-EXTERNALS.md` is the earlier sketch; this
document supersedes its sections 3 and 4 where they differ.

**Sources and how every number was made.** pdlang files are cited as `path:line` of this tree; Pd files as `src/<file>.c` /
`extra/<dir>/<file>.c` of Pd 0.56-5 (`f009fd8d`, `sh tests/tools/pd_src.sh`); cyclone is `pd-cyclone` `9bc7fd1`
(cyclone's upstream checkout: `cyclone_objects/binaries/{audio,control}/*.c`, `shared/`); ELSE is
`pd-else` `ea4610c`.
Measured with the spike's scripts, kept outside this tree; each is cited by file name:
`proto/` (`shim.c`, `descgen.c`, `build.sh`, `run_all.sh`, `oracle_lets.sh`, `bob_ser.sh`: the prototype of section 4),
`census_api.py` (the `m_pd.h` calls per source file), `coverage.py` + `rule.py` + `tiers.py` + `census_table.py` (the selection rule of 1.8),
`armbuild.sh`, `gccbuild.sh`, `wasmbuild.sh` (the cross-compile checks), `plan_files_check.sh` (every file the build plan names).
The image's `libpd.a` is a `-ffast-math` build (`docs/TOOLCHAIN.md`); `ar t /opt/libpd/lib/libpd.a` holds `bob~.o bonk~.o
choice.o fiddle~.o loop~.o lrshift~.o pique.o pd~.o sigmund~.o stdout.o`, and `libpd_init` calls their `*_setup` (`nm z_libpd.o`
shows `bob_tilde_setup`, `choice_setup`, `lrshift_tilde_setup`, ... undefined in it). Unknowns are listed in section 7.

## 1. Answers

Each answer: the decision, what it rests on, what stays unknown.

### 1.1 `getbytes` / `resizebytes` / `freebytes` against a host-placed block

**Decision.** An external's memory is served by two host-placed ctx blocks per instance, sized at compile time from the
descriptor: `ext<K>_obj` (the object struct, `class_new`'s `size` argument: `pd_new` returns this block) and `ext<K>_heap` (a
bump-and-free-list arena behind `getbytes` / `getzbytes` / `resizebytes` / `freebytes`). The heap size is
`heap_ctor + heap_msg`, both words of the descriptor:

- `heap_ctor` is what the constructor and the `dsp` method allocate. It is a function of the creation arguments (a pitch
  tracker's window length, a delay line's size), so the descriptor holds it as a **size rule over the creation arguments**
  (`const N`, `arg<i> * c`, `arg<i> * c + d`, `count * c [+ d]` over the number of arguments for a class that copies
  them, ELSE's `initmess`; a table of the arguments the committed patches use), found by the generator
  (section 2.3), which runs the constructor and `dsp` for several argument vectors and refuses a class whose measured peak is
  not matched by one rule at every probe. A vector may hold symbol atoms (ELSE's `pluck~ -in`, `initmess -2.5 foo`): a
  symbol position takes no `arg<i>` rule (the rule is fitted over the positions where every vector has a float), and
  `count` counts it as an argument. pdlang evaluates the rule at compile time on the patch's constant creation
  arguments (they are patch text after `$` expansion). A class whose size depends on a run-time value, or on an argument the
  rule does not cover, is refused with the arguments named (as a size not known at descriptor time is refused). A
  creation flag whose float sizes the heap (`rand.hist -size 1000`) has its own rule, the descriptor's `flags` line
  (2.3), measured from the manifest's `ctorflag` lines.
- `heap_msg` is what message methods may allocate later (`choice`'s `add` grows its template vector with `resizebytes`,
  `extra/choice/choice.c:67-68`; nothing bounds how many `add`s a patch sends). It is a per-class cap written in the
  descriptor by the person who audits the class (default 16 KiB): a compile-time cap where Pd is unbounded. An
  allocation that does not fit is **not served**: the externals runtime posts once per instance (`pdlang: <class> heap full (<n> bytes
  requested), message dropped`) and abandons the method call by `longjmp` to the frame the call site set, which undoes
  the call: the instance keeps the struct and the blocks it had before the message (1.1b, R3; a failed `add` changes
  nothing). Listed as a `docs/DESIGN-compat.md` deviation row with a probe (section 3). The instances' heaps are one heap
  per ctx, which the host gives `pdlang_init_blocks` (at least the compiler's minimum, `pdlang_heap_size()`; `pdlang_init`
  places that after the last block) and which the start lays out (1.1a; docs/DESIGN-extrt-host.md section 5, "ctx ABI 3:
  one host-placed heap", steps 1 and 2).
- An external that allocates **in `perform`** (`dsp_add`'s routine): the runtime serves it from the same heap (a perform-time
  `getbytes` is legal C), but an allocation that does not fit in `perform` returns the call, zeroes the unit's outputs for
  that tick and posts once. The generator runs a short audio probe (zero, noise and a ramp input, 16 ticks) with allocation
  tracing and writes `alloc_in_perform: yes/no` in the descriptor; `yes` is accepted only with a `heap_perform` cap and is a
  second deviation row. None of the five classes of 1.7 allocates in `perform` (`lrshift~`, `avg~`: not at all; `bob~`,
  `peakamp~`, `choice`: only `getbytes` / `resizebytes` in the constructor or a message method).
- `malloc`, `calloc`, `realloc`, `free` called directly by an external are the runtime's, served from the same heap
  (`externals/build.sh` and the generator compile a class with `-Dmalloc=pdlang_ext_malloc` ..., 2.2), so the heap
  measurement counts their blocks and the module still allocates nothing. A class whose C reallocs or frees a block it
  took with `getbytes` (ELSE's `limit`) is named in its library's manifest and compiled with a `getbytes` that writes
  `malloc`'s header (1.1b, R2), so its `heap_ctor` counts that header.
- The class and symbol tables (`class_new`, `class_addmethod`, `gensym`) live in the ctx too, in one `ext_rt` block per ctx
  (caps of the native and wasm32 library: 32 classes, 64 methods per class, 256 symbols; the Cortex-M library's are in 1.1a).
  `setup` runs once per `pdlang_init`, so a second `pdlang_init` on the same ctx rebuilds them (STATE-ABI: init
  "also RESETS all state", `docs/STATE-ABI.md:66`).

*Rests on.* `docs/STATE-ABI.md:56-66,117-125` (the host allocates the ctx; blocks are addressed through a table stored at
init, so a ctx holds absolute pointers already and is not relocatable after init: an external's pointers are no new
restriction); `docs/DESIGN-memory.md` 2.1 and 6 and `lower/rt.rs:56,120,253,440` (`StateAlloc`: a slot of 256 words or more
gets a block of its own); `docs/DESIGN-block-unit.md` 5 (units' host-placed buffers); the prototype's arena
(`proto/shim.c`: the peak of each class's constructor is in `proto_desc_out.txt`: 80 B `avg~`, 144 B `peakamp~`, 80 B
`lrshift~`, 256 B `bob~`, 80 B `choice`, each including the object struct and the let records). *Unknown:* the heap
peak of `sigmund~`-sized classes (a 4096-point window); `heap_msg` defaults for the 124 admitted cyclone classes (33 of them
allocate: 1.8), set when each is audited.

### 1.1a The externals runtime's pools in the Cortex-M library

The runtime's state is a header and its tables, laid out in one block from counts (docs/DESIGN-extrt-host.md 1.1), which the
runtime reaches only through its current-state pointer (`S` in `externals/extrt/extrt.c`). The patch gives the block, sized by
the compiler for its boxes, and starts the runtime on it with `pdlang_ext_start_block` (docs/STATE-ABI.md "C externals as
units"): a ctx module's `pdlang_init` on its ctx's `externals` block (docs/DESIGN-extrt-host.md "E4a, measured": 4,224 B on arm
for `lrshift~` and `bob~`), a render-ABI module's `pdlang_render`, which has no blocks, on a zero-initialised, 16-aligned array
of the module of the same size (`ext.block`). The runtime holds no state and no pool of its own, so one runtime serves every
patch of its target, and the RAM a patch pays for the runtime is its block plus the runtime's fixed storage: on arm the `.bss`
of `extrt.o` is 1,380 B (the setup pool `K` 1,104 B, the state before a start `extrt_refused` 192 B, a dummy canvas 64 B, the
host's hooks 16 B; `make -C tests extlib` fails at 2,048 B; docs/DESIGN-extrt-host.md "E4b, measured"), against the 144 KiB of
patch RAM of an OWL2 pedal.

A patch's counts (`ExtClass::extrt_counts`, `crates/pdlang-control/src/control/ext.rs`; `PDLANG_EXT_COUNTS` of the header
`-emit-header` writes) are computed from its boxes' descriptors (the boxes are the module's `pdlang_ext_new_floats` / `pdlang_ext_new_atoms` calls), but
for the three tables no descriptor bounds:

| Count | The patch's value |
|---|---|
| `heap_bytes` | the minimum of the ctx's one heap, the host's (`pdlang_heap_size()`) and not in the externals block: the boxes' heaps (`heap_ctor` for the box's arguments + `heap_msg`) each rounded up to 16 and added, plus with more than one box with a heap the constructor's heap of each box a constant `peak` message grows, rounded up to 16 (`ExtClass::heap_minimum`, `control/ext_q.rs`); 0 when no box has a heap |
| `obj_bytes` | each box's `size` rounded up to 16 (what `pd_new` takes), added |
| `classes`, `inst` | the patch's classes (each setup makes one class: `ext_pool_check.sh` checks it for every lowered class) and boxes |
| `lets` | the larger of the inlets past each box's first (an `inlet_new` each) and the outlets, added |
| `methods` | the most method-table entries of one class: its `methods` but the five slot names (`bang`, `float`, `symbol`, `list` are filed in slots; `anything` is `class_addanything`'s) |
| `sig` | the most signal lets of one box |
| `clocks` | the boxes' `clocks` added |
| `syms`, `sym_chars`, `chain_words` | the target's: 256, 4,096 and 160 on native and wasm32, 128, 1,024 and 24 on thumbv7em (the `-DMAX_SYMS`, `-DSYM_CHARS`, `-DCHAIN_WORDS` of the `arm` case of `externals/build.sh`, which size nothing in the library: they are the values the compiler mirrors) |

Each table but the heap is at least 1. No descriptor bounds the symbols a class interns or the words its `dsp` method gives `dsp_add`
(measured on the 65 pdlang-cyclone classes, each alone in a runtime: 1 to 7 symbols of at most 40 characters, and a chain of the
signal count + 3 or + 4 words, but that is each class's own code). The other counts were checked the same way: for each of those
65 classes the runtime's method-table entries, signal records, clocks and object pool equal what its descriptor gives. A block laid
out for one patch's counts holds that patch only; run with another, the run-time checks above post the pool or table that is too
small and count it in that ctx's `pdlang_ext_failed(ctx)`.

`externals/ext_pool_check.sh` holds the classes to the thumbv7em values of the three: a host program that includes `extrt.c`
(built for introspection, `-DEXTRT_DESCRIBE`, whose static state holds any class), runs the `<class>_setup` of all 56 classes in
one runtime, then creates one instance of each and runs its `dsp` method; the check reads the values out of the `arm` case of
`externals/build.sh`, prints each one's measured use against it, and exits 1 naming one the 56 classes outgrow, so a class added
later cannot silently outgrow the device's symbol table or chain. The object pool, the methods of one class, the signals of one
instance and the heap are information lines: the compiler sizes them per patch. `make -C tests extlib` (`tests/tools/extlib.sh`,
the `tests` leg) runs it:

| Table (arm value) | native, wasm32 | arm | The use it holds |
|---|---|---|---|
| `MAX_SYMS` x 12 B and `SYM_CHARS` (checked) | 256, 4,096 | 128, 1,024 | 77 symbols and 542 characters interned by the 56 setups and one instance of each; a patch's run-time `pdlang_ext_send` selectors add a few |
| `CHAIN_WORDS` of one instance's perform chain (4 B; checked) | 160 | 24 | 11 words: `svf~` and `scale~`; a longer chain is refused with `pdlang: dsp chain full` |
| named methods of one class (information) | per patch | per patch | 7: `onepole~` (`bang`, `float` and the like are slots, not counted) |
| signal records of one instance (information) | per patch | per patch | 7: `svf~` and `scale~` (their signal lets) |
| the object structs (information) | per patch | per patch | the largest `size` of a lowered class is 176 B (`bob~`), 22,528 B for the 128 instances a patch holds |
| `EXTRT_KEEP_BYTES`, `MAX_KEEP`, the setup pool (`K`, the library's own; 2.2) | 1,048,576, 32 | 1,024, 4 | no lowered class allocates in its setup |
| the heap (information) | per patch | per patch | `choice` is `heap_ctor` 16 + `heap_msg` 16,384 = 16,400 B, `scale` 32 + 16 = 48 B, every other class 0 (`externals/descriptors/*.desc`) |

The instances of a ctx share one heap, sized for each box's descriptor's `heap_ctor + heap_msg` (`heap_ctor` grown by the
constant messages of a method with a `msgheap` rule, 1.1b) rounded up to 16 and added (the count `heap_bytes` above). The
patch gives it to the start, `pdlang_ext_start_block(block, bytes, &counts, sr, ctx, heap, heap_bytes)`: the heap the host
gives `pdlang_init_blocks` (`heap`, `heap_bytes`; `pdlang_init` places `pdlang_heap_size()` bytes after the last block; the
render ABI a zeroed 16-aligned module array, `ext.heap`), which a host may place apart and make larger (USER-GUIDE.md
"C externals"). A method call that needs more than the heap has free is dropped and undone as in 1.1. A host that gives
a heap below the counts' `heap_bytes` is not refused: the start posts `pdlang: the externals heap is <n> bytes,
the patch's boxes need at least <m>` and counts it in the block's failures (`pdlang_extrt_failed`, the ctx's
`pdlang_ext_failed(ctx)`), and the boxes allocate from what it has. `pdlang_heap_stats(ctx, &stats)` (over the runtime's
`pdlang_extrt_heap_stats(block, &stats)`) reads the heap's size, the bytes in use, the peak, the allocations refused and
the method calls dropped for it.

**A pool too small is seen by the host, not by the patch.** A constructor that outgrows the object pool or the heap during
`pdlang_init` is abandoned (`pdlang: <class> object pool full (<n> bytes requested), call abandoned`, or `heap full`), and so is a
box of a class the library lacks or whose lets differ from its descriptor: each leaves its box inert (it does nothing, its
outputs stay zero), is posted once and counted in `pdlang_ext_failed(ctx)` (that ctx's failures only), and the rest of the
patch runs. These posts are made outside any method call, so they reach only the ctx's print hook: the host sets it with
`pdlang_ext_set_print(ctx, print, ud)` before `pdlang_init` (the runtime keeps it for the ctx's address across starts), and
tests `pdlang_ext_failed(ctx)` and `pdlang_ext_inert(ctx, k)` after it; the object defines the three (prefixed under
`--symbol-prefix`) over the runtime's `pdlang_extrt_*`, and the header `-emit-header` writes for a patch with externals
declares them (STATE-ABI.md "C externals as units"). Posts inside a method
call keep going to that call's hook, the module's (`pdlang_host_print`). `make -C tests extlib` pins it with
`externals/test_extrt_init.c`: `pdlang_init`'s calls for a `bob~` box on the native runtime (`build.sh --extrt-only`), started on a block for
`bob~`'s counts, post nothing and fail nothing, and on a block for the same counts with a 128-byte object pool (`bob~` is 176 B)
post `pdlang: bob~ object pool full (176 bytes requested), call abandoned` to the host's hook and count 1.

**A device's RAM.** OwlProgram's OWL2 link script ends the stack at the patch RAM's start + 80 KiB, so with a runtime of fixed
pools (80,768 B of static state before the per-patch block) an `avg~` patch had no stack there ([OWL-PROFILING.md](OWL-PROFILING.md)
11.1, which measured 48,268 B of stack left with a runtime of that patch's own pools, a state of 3,184 B). The library no longer
holds that state: the patch's block takes its place, sized for the patch's counts as that measurement's state was; the stack on
the device with the block has not been measured. `--extrt-flags` (`externals/build.sh`) still sets the setup pool by hand
(`-DEXTRT_KEEP_BYTES=<n> -DMAX_KEEP=<k>`) and adds compiler flags.

The arm runtime formats its posts with its own formatter (`extrt_vformat`, compiled with `-DEXTRT_NO_STDIO`) in place of
`vsnprintf`, so the library references no libc stdio, heap or syscall; native and wasm32 keep `vsnprintf`, whose lines are gated
against libpd. The formatter does what a post needs: `%d %i %u %x %X %c %s %%`, the `l` and `z` length modifiers, a width, the `-` and `0`
flags, a precision, and `%f %e %g` of a double converted exactly (glibc's digits, `inf` and `nan` as glibc prints them), up to a
precision of 40; `externals/test_extrt_fmt.c` compares it with `vsnprintf` on every format the runtime and the classes use, on integers,
strings and the whole range of doubles. `externals/build.sh arm` also compiles the runtime with `-Werror`: GCC's warning that
`va_arg(ap, t_atomtype)` names a type the default argument promotions change belongs to no `-W` option, and the object it
writes aborts at run time.

### 1.1b Messages that grow an instance's heap

Six ELSE classes allocate in a message method past what their constructor took, so with `heap_msg 0` (each one's descriptor
today) a heap sized for the constructor cannot serve the message. The sources are ELSE at ea4610c (`Source/...`, each vendored
unchanged under pdlang-else's `src/`). "Today" is pdlang's behaviour measured with probe rows run as the `else-ext` leg runs its
rows (vs libpd running ELSE's C, both pd modes), each with its `-extlib` row (the build linked with the library
`externals/build.sh` makes, whose `malloc` / `realloc` are the runtime's), or read from the C where it says so.

| Class (`heap_ctor`) | Message | What its C allocates | Bound in Pd | pdlang today |
|---|---|---|---|---|
| `mov.avg~` (864) | `size <n>` | `realloc(x_buf, 8 * n * nchans)` (`Audio/mov.avg~.c:34-47`, the call at :39); `dsp` calls it again when the block size or channel count changes (:93-102) | `n` clamped to 1..192,000,000 (`MAVG_MAXBUF`, :6, :37-38): up to 1.5 GB a channel; a realloc, so the peak is the largest size and nothing leaks | built (step 4): `size 400, n 300` from a loadbang is exact, audio and trace, its `-extlib` rows too (the box's heap 3,264 bytes: pdlang-else's `pel_hp_avg_grow`). A `size` of a run-time value past the constructor's heap is dropped (`pdlang: mov.avg~ heap full (3216 bytes requested), message dropped` for a 400), the buffer stays 100 samples and a following `n 300` clamps to 100: the audio differs from frame 100 (the drop undone: the struct and the buffer as before it). A shrinking `size 50, n 80` is exact, audio and trace (`resizebytes` shrinks the buffer, the last block of the heap the constructor filled, in place: pdlang-else's `pel_hp_avg_shrink`) |
| `mov.rms~` (8256) | `size <n>` | the same code (`Audio/mov.rms~.c:37-49`, :41) | the same (:7, :39-40) | read from the C: as `mov.avg~`; its default of 1024 samples fills the heap at creation, so every `size` of a run-time value past it is dropped |
| `allpass.rev~` (1072) | `size <ms>` | two reallocs of `8 * n * nchans`, `n = ceil(ms * sr / 1000) + 1`, at least 64 (`allpass_rev_sz`, `Audio/allpass.rev~.c:36-49`, :42-45), from `size` (:140-145) and from `dsp` when the sample rate or channel count changes (:125, :135) | `n` up to 2^32 - 2 (`ALLPASS_REV_MAXD`, :7): 34 GB a buffer | built (step 4): `size 30` from a loadbang is exact, its `-extlib` rows too (the box's heap 47,216 bytes at the default `--max-sample-rate` of 96 kHz, 24,176 at 48 kHz: pdlang-else's `pel_hp_apr_size`). A `size 30` of a run-time value at 48 kHz is dropped (11544 bytes requested); `allpass_rev_size` stores the new maximum delay (`x_maxdel`, :143) before it allocates, and the undone call puts the old one back with the struct, so the instance keeps its 64-sample buffers and their maximum: a 20 ms delay is clipped to it, and the output differs from Pd from frame 0 (max 1.9), the same on native and wasm32 (a 30 ms maximum kept with 64-sample buffers would read them through a negative index converted to `unsigned`, undefined in C) |
| `sequencer~` (4112) | `set <list>` | `malloc(4096)` (`MAXLEN` 1024 floats) at each call, the old block never freed (`Audio/sequencer~.c:24-38`, :28, :33) | none: 4 KiB more at each `set`; a list past 1024 values writes past the block | built (step 4): one `set 5 6 7` from a loadbang is exact, its `-extlib` rows too (the box's heap 8,224 bytes: pdlang-else's `pel_hp_seq_set`). A `set` the loadbang does not make (a metro's) adds nothing: past the constructor's heap it is dropped (4112 bytes requested: the constructor's block fills the heap) and undone, `x_index`, which it reset (:26), put back: the old sequence plays on, and the output is 1 where Pd's is 5 |
| `impseq~` (4112) | `set <list>` | the same (`Audio/impseq~.c:23-37`, :27, :32) | the same | read from the C: as `sequencer~` |
| `limit` (528: 512 and `malloc`'s header) | a list (or anything) of more than 32 atoms while it is closed | `realloc(x_message, sizeof(t_atom) * ac)` of the block its constructor took with `getbytes` (`Control/limit.c:73-76`, :138; `INISIZE` 32, :7) | the longest message the patch sends it while closed; it only grows | built (R2, D2: below): a 40-atom list while closed is stored as in Pd, its native and `-extlib` rows exact and with no post vs libpd (pdlang-else's `pel_hp_limit_quiet`); its `heap_msg` of 1,024 bytes is free room right after the block, which a `realloc` grows into in place: lists of up to 96 atoms; a longer one is dropped as in 1.1. Before R2 `pdlang_ext_realloc` refused the block (`pdlang: limit: realloc of a block malloc did not make, call abandoned`, at every call) whatever the heap's size. A connection from `limit`'s outlet (`c:anything`) is refused at build time (`ext-outlet-shape`), so only an unconnected `limit` builds |

**What a drop does.** A failed allocation inside a method does not return 0 to the class: `pool_fail` (`externals/extrt/extrt.c`)
posts once per instance and `longjmp`s out of the method, and the runtime undoes the call (R3, built: below), so the
instance keeps the struct and the blocks it had before the message, as a class that allocates before it changes its
state keeps them (`choice_add`, `mov.avg~`, which never reaches its own `if(!buf) return;`, :40-41). `allpass.rev~`
(`x_maxdel` first) and `sequencer~` / `impseq~` (`x_index` first) change state before they allocate: the undo puts it
back, where the drop alone would leave a state Pd never has.

**The suite's native rows do not see it.** `tests/tools/render.sh` builds a row's classes with libc's allocator (its `-pdlang` /
`-libpd` rows; only `getbytes` and `resizebytes` are the runtime's), so the four probes above whose class allocates with `malloc`
or `realloc` pass `exact` and `trace` vs libpd there; only the `-extlib` rows show the shipping behaviour. The `limit` probe
aborted both of those native builds (`realloc(): invalid pointer`: libc's `realloc` given a block of the runtime's heap) until
D2: `render.sh` now builds a `getbytes-header` class with the allocator's flags (R2, below), so its native rows run the
runtime's `realloc` and `getbytes`, as its `-extlib` rows do.

**The bounds.** The class clamps (1.5 GB, 34 GB) bound nothing a device or a host block can hold, so for `size` the bound is the
patch's: a constant `[size 400(` needs one 3,216-byte block, and the peak is the largest size sent (a realloc). `limit` is bounded
by the patch too: a list into an external has a length known at build time (a list of run-time length is refused, section 3), so
the longest list reaching its inlet is known. `set` is unbounded in time even with constant arguments: every call leaks 4 KiB, so
a `[metro] -> [set 1 2 3(` needs a cap whatever the compiler knows.

**Options.**

- **O1, a per-box `heap_msg` from the patch's constant messages.** The descriptor gains a message rule per growing method, over
  the message's float arguments as `heap_ctor`'s rules are over the creation arguments: `msgheap size arg0 * 8 + 64 peak` (a
  realloc: the box needs its largest) and `msgheap set const 4112 each` (a leak: per call). The generator measures each rule by
  sending the method several argument vectors after the constructor (the measured peak counts in-place growth: `mov.avg~`'s buffer
  is its heap's last block). The compiler evaluates the rules on the constant messages that reach the box (message boxes, the
  static loadbang schedule, `$` arguments folded) and gives the box that heap; an `each` rule counts only when the number of
  sends is known (a loadbang path), else the box falls to O2 / O3. Exact where Pd is, with no deviation, for a patch that sizes
  its boxes with constants; nothing for a run-time value. Cost: `crates/pdlang-control/src/control/ext.rs` (the grammar,
  `instance_heap`), `ext_q.rs` (the heap at the call site's box), `tests/tools/ext_descgen.py` and its self-test, the six descriptors
  and `manifest.txt` of pdlang-else (its pin moves once), about six unit tests; rows: one per class kind in pdlang-else, each
  with its `-extlib` rows.
- **O2, a per-class cap in the descriptor.** `heap_msg` already exists: the manifest gives each of the six a number (say
  `mov.avg~` 38,416 B: 4,800 samples, 100 ms at 48 kHz) and an overflow stays the `ext-heap-cap` deviation (one post, the message
  dropped). Cost: pdlang-else's `manifest.txt` and six descriptors, one overflow row per class (a `trace-extra` deviation line).
  But every box pays its class's cap whether or not it grows (eight `mov.avg~` boxes: 300 KB, against an OWL2 pedal's 144 KiB of
  patch RAM), and the number is a guess about patches.
- **O3, a build flag for the cap,** is not taken: run-time values and repeated leaks are served by one heap per ctx that
  the host gives at init, the compiler predicting only its minimum (docs/DESIGN-extrt-host.md section 5, "ctx ABI 3: one
  host-placed heap").
- **O4, refusing by name a box whose growing method may exceed the cap** (a run-time value, or a constant past it). Cost: one
  refusal in `ext_q.rs`, a descriptor mark, one refused row per class. It refuses patches vanilla runs (`AGENTS.md` section 2:
  every patch vanilla accepts), where a cap with one post keeps the rest of the patch running. Not taken.

Three runtime defects stand whichever option is taken, each a step below: R1, a smaller `size` needing the old and the
new block at once (`resizebytes` only grew in place); R2, a `realloc` or `free` of a `getbytes` block is refused
(`alloc_block`), which Pd's libc build allows (its `getbytes` is `calloc`); R3, a dropped message leaving the object as
the method left it at the failed allocation. For R2, every heap block carrying `malloc`'s one-unit header
would move the measured `heap_ctor` of 175 descriptors (172 of pdlang-else, two of pdlang-cyclone, one built in) by 16 bytes a
live block; a class whose C reallocs a `getbytes` block (`limit`) is instead compiled with `-Dgetbytes=` a runtime
`getbytes` that writes the header, named by a manifest line, so only its descriptor moves (R2, built: below).

R1 and R3 are built (step 1, `externals/extrt/extrt.c`, tested by `externals/test_extrt_heap.c` under `make -C tests
extlib`). R1: `heap_try_resize` keeps a block whose new size is in the same 16-byte units, gives back the tail of a
smaller one (a free) and grows a larger one into the free chunk right after it, so `resizebytes` takes a second block
only to grow past that chunk. R3: every method call (`pdlang_ext_call`, `pdlang_ext_send`, a clock's firing) runs in
`run_method`, whose frame holds a `struct atomic`: a copy of the object struct, the pieces of heap the call took (each
block it allocated, each region a block grew into in place), the frees it made, deferred to its return (a block, or a
shrink's tail), and the runtime's header words it rewrote (a `malloc` block's size on an in-place `realloc`, its mark on a
`free`). On a dropped call (any `longjmp` out of the method: a full heap, a refused `realloc`) the words and the struct are
put back, the pieces freed and the deferred frees not made, so the object keeps its old blocks and their contents. The
record holds at most 8 pieces, 8 frees and 8 words and copies a struct of at most 256 bytes (`ATOMIC_BLOCKS`,
`ATOMIC_COPY`; `mov.avg~`'s struct is 104 bytes on x86_64 and 60 on thumbv7em and wasm32). A call is not undone, and its
post says why after `message dropped` (`(not undone: ...)`; the post is still once per instance), when it passes the
record or the struct passes 256 bytes, when a method of the same instance runs inside it (an outlet hook calling back),
or when an allocation fails while the call holds deferred frees: those are then made at once and the allocation is
tried again, so a method that frees a block and allocates another in its place gets the heap it got before the frees
were deferred. The record lives on the C stack, in `run_method`'s frame and nowhere else (no field of `struct extrt` or
`inst_t`, so `ExtrtCounts::block_bytes` does not move): `struct atomic` is 480 bytes on thumbv7em and wasm32 and 672 on
x86_64 (measured with each target's compiler), once per method call in progress (a call made from an outlet hook nests one more, beside the 2 KiB atom buffer
of `pdlang_ext_call_f` on a 32-bit target). Constructors, `dsp` and `perform` are not undone (their frames have no
record; their frees are made at once). The contents of other blocks a method wrote before failing are not restored;
none of the six writes one before its allocation. A dropped call that is not undone, and a `perform` whose tick a full
heap skips, leave the object in a state no Pd run reaches (a pointer the method set before its allocation failed, a
count of blocks it never got), so the instance is made inert there (`lose_inst`: `inst_t.inert`, one more
`pdlang_extrt_failed`): no later method call, clock firing or `perform` of it runs (its signal outlets are zeroed each tick), and the
post that says the call was dropped or the tick skipped ends `; the instance is inert from now on` (posted even when the
instance's heap-full post was already made, so the change is named once). A class whose descriptor says how such a
state is reached (a `leaks` line, 2.3) is refused by name at compile time instead; the inert instance is the runtime's
net for one the descriptor does not describe (`externals/test_extrt_inert.c`).

R2 and D2 are built (step 2). `externals/extrt/extrt.c` defines a second `getbytes` family, `pdlang_ext_hdr_getbytes`,
`_getzbytes`, `_freebytes` and `_resizebytes`: `pdlang_ext_malloc`, `pdlang_ext_free` and `pdlang_ext_realloc` under Pd's
names (the size `freebytes` and `resizebytes` are given is not read: the header holds the block's). A library's manifest
names a class on a `getbytes-header <class>` header line (repeatable; `tests/tools/ext_descgen.py` `read_manifest`), and the three
builds of a class compile that one with `-Dgetbytes=pdlang_ext_hdr_getbytes` (and the other three) beside the allocator's
flags: the generator (`HDR_GETBYTES_FLAGS`), `externals/build.sh --classes` (it reads the `manifest.txt` of its `--src`
folder, and takes the class by its name or its setup's, as the suite's `-extlib` libraries list it) and, D2, the suite's
native `-libpd` / `-pdlang` rows (`tests/tools/render.sh`, from `$ROOT_DIR/manifest.txt`, with the allocator's flags too, so
libc's allocator never sees a runtime block). Every other class keeps the headerless `getbytes`. pdlang-else names `limit`:
its `heap_ctor` moved from 512 to 528, one header unit for its one live block, and no other descriptor of either externals
repository moved. With `heap_msg 0` the heap holds that block alone, so the `realloc` of a 40-atom list was dropped (`limit
heap full (656 bytes requested)`); its manifest's `heap_msg` became 1,024 bytes, free room right after the block, which the
`realloc` grows into in place (R1's `heap_try_resize`), so a closed `limit` stores lists of up to 96 atoms (1,552 bytes with
the header).
`externals/test_extrt_heap.c` pins it: a header `getbytes` block grows by `realloc`, keeps its contents and is freed whole by
the header `freebytes`; a plain `getbytes` block given to `realloc` is still refused, with its post.

**Recommendation: O1 for constant messages, R1-R3, and for run-time values and repeated leaks the host's heap of
docs/DESIGN-extrt-host.md section 5; not O2's per-class guess as a default (a class's `heap_msg` stays 0 unless its auditor
has a reason), not O3, not O4.** A patch that sizes its boxes with constants then matches Pd exactly; one that sizes them at
run time gets the heap its host gives and one post per box past it. The steps, one change each:

| Step | Files | Rows | Check |
|---|---|---|---|
| 1. R1 and R3: in-place shrink, atomic method calls (built: above) | `externals/extrt/extrt.c`, a test of `externals/test_extrt_heap.c` (a shrink served in place; a failed second allocation restoring the struct and the first block) | pdlang-else: `mov.avg~`'s shrinking `size` with its `-extlib` rows (`exact`, `trace`): `pel_hp_avg_shrink` | `make -C tests extlib`; the `else-ext` and `cyclone-ext` legs; `tests` |
| 2. R2: a `getbytes` with the header for a named class, and D2 (built: above) | `extrt.c`, `externals/build.sh`, `tests/tools/ext_descgen.py`, `tests/tools/render.sh` (a named class built with the allocator's flags), pdlang-else's `manifest.txt` and `descriptors/limit.desc` | pdlang-else: an unconnected `limit` given a 40-atom list while closed (its native rows no longer abort; `-extlib` exact, no post) | the `else-ext` leg |
| 3. O1's descriptor rules and the generator (built: 2.3, `msgheap`) | `ext.rs` (`msgheap` parsed, `ExtClass`), `ext_tests.rs`, `tests/tools/ext_descgen.py`, `tests/tools/test_ext_descgen.py`, section 2.3 here; pdlang-else's six descriptors regenerated, as measured: `mov.avg~` and `mov.rms~` `size arg0 * 8 + 64 peak`, `allpass.rev~` `size arg0 * 768 + 1136 peak sr`, `sequencer~` and `impseq~` `set const 4112 each`, `limit` `list count * 16 + 16 peak ; anything count * 16 + 16 peak` | none | `quick`; the `else-ext` leg's descriptor check |
| 4. O1's per-box heap (built: below) | `ext.rs` (`ExtClass::box_heap`, `MsgHeap::eval`), `queue.rs` (`QueuePlan::ext_calls`), `ext_q.rs` (`box_heaps`), `crates/pdlang-codegen/src/lower/unit/ext.rs` (the carve), the driver's header counts, their tests | pdlang-else: `mov.avg~ size`, `allpass.rev~ size`, `sequencer~ set` from a loadbang, each with its `-extlib` rows `exact` and `trace` vs libpd: `pel_hp_avg_grow`, `pel_hp_apr_size`, `pel_hp_seq_set` | the `else-ext` leg; `tests`; an irdiff of both pd modes with `--base-tree`: `differing-outside-new=0` |

The heap for run-time values and the deviation's text are the steps of docs/DESIGN-extrt-host.md section 5 ("ctx ABI 3:
one host-placed heap"), in place of a flag and a step of their own here.

Step 4 is built. A box's heap is `ExtClass::box_heap` (`crates/pdlang-control/src/control/ext.rs`): the larger of
`heap_ctor` for its creation arguments and every `peak` rule's size over a constant message of its method, plus every
`each` rule's size once for each such call that runs once, plus `heap_msg`. The calls are read from the built run-time
queue plan (`QueuePlan::ext_calls`, `queue.rs`): every `ExtCall` of a method in every target's body, its outlet arms
and nested bodies included, a call whose arguments are all constants being a message of the rule; a call runs once
when it is in the loadbang's body (target 0) outside every `Loop` and `Reentrant` body (an `If` arm or an outlet arm
keeps it so), so a `[metro] -> [set ...(` counts its first tick, which runs from the loadbang that starts it, and no
other. A call with a run-time argument adds nothing (docs/DESIGN-extrt-host.md section 5), and so does one a rule reads no size from (an
atom it lacks, a negative one: the classes clamp it up to a size their constructor's heap holds). The method is the one
the queue resolved by Pd's default rules, so a float into a class with a `list` method and no `float` one is a `list`
call of one atom; `limit` has a `float` method, which has no rule, so a float into it adds nothing. `sr` rules are evaluated at the build's `--max-sample-rate` (96 kHz by default, 48 kHz on
thumbv7em). `ext_q.rs` `box_heaps` gives the heap of every box of the plan, and `ExtClass::heap_minimum` beside it the
ctx's one heap: those heaps each rounded up to 16 and added, plus, when more than one box has a heap, the constructor's
heap (rounded up to 16) of each box a constant `peak` message grows past it, whose `realloc` may hold the old block beside
the new one while another box's block sits past it. The lowering (`lower/unit/ext.rs` `emit_init`) makes it
`pdlang_heap_size()` and the heap `pdlang_init` places (the render ABI sizes `ext.heap` by it), and puts it in the counts
(`ExtClass::extrt_counts_with_heap`), and the header (`crates/pdlang-driver/src/driver/header.rs` `ext_counts`) reads
the counts from the module's `ext.counts`, as the boxes' messages are not in their creation calls. With no
message `box_heap` is `ExtClass::instance_heap`, so every row whose boxes get no constant message of a `msgheap` method
builds as before; `limit`'s `pel_hp_limit_quiet` (its 40-atom lists: 656 bytes past `heap_ctor`'s 528, plus its 1,024
of `heap_msg`) moves from 1,552 to 1,680 bytes, its rows still exact. pdlang-else's `pel_hp_avg_grow` (`mov.avg~ size
400, n 300`), `pel_hp_apr_size` (`allpass.rev~ size 30`) and `pel_hp_seq_set` (`sequencer~ set 5 6 7`, a metro
stepping it) send them from a loadbang: each row's `-libpd`, `-pdlang` and `-extlib` rows (native and wasm32) are
`exact` and `trace` vs libpd, and its thumbv7em build links.

### 1.2 The control seam: the queue calls a method, an outlet injects back

**Decision.** One new statement and one new target kind; **no change to the unrolling, no raised cap, no injection buffer
for the method path.** Exact change in 2.6. In short:

- `QStmt::ExtCall { inst, method, args }`: the queue calls the externals runtime, which finds the method of the class's table (`bang`,
  `float`, `list`, `symbol`, `anything` or a named one) and calls it. The method is **resolved at compile time**: the
  simulator knows the message shape (`QAtom`s) and the class's method list, and applies Pd's own default rules
  (`src/m_class.c:298-390`: `pd_defaultbang`, `pd_defaultfloat`, `pd_defaultsymbol`, `pd_defaultlist`, `pd_defaultanything`) to
  pick the method, so the run-time call carries a method index, not a selector.
- `outlet_float` / `outlet_bang` / `outlet_list` / `outlet_symbol` / `outlet_anything` inside the method call the pdlang-emitted
  dispatcher through a callback table the init code writes into the ext block. The dispatcher runs the downstream of that
  outlet **at once, depth first**, as Pd's `outlet_float` does (`src/m_obj.c:601-610`): it is a `QStmt::Call` of a shared
  procedure `QProc` that the simulator built for `(instance, outlet, message shape)` with the message's floats as parameters
  (the existing mechanism of `QProc`, `queue.rs:279-287`, `queue_gen.rs:54-100`). So the order of everything an external
  emits is the order of its `outlet_*` calls and each emission's downstream is complete before the next, exactly as in Pd, with
  no buffer and therefore no overflow to report in this path.
- What cannot be static is **which** outlet and **which shape** fire; the descriptor declares the shapes each outlet may emit
  (`out 0 float`, `out 0 list 3`, `out 1 bang`), the simulator builds one procedure per declared shape, and the dispatcher is a
  `switch` over `(instance, outlet, shape)`. An emission whose shape is not declared is dropped with one post per instance
  (`pdlang: <class> outlet <n> emitted a message of an undeclared shape, dropped`): a deviation row. The five classes of 1.7 emit floats only
  (`avg~`, `peakamp~`, `choice`: `outlet_float`; `lrshift~`, `bob~`: signal outlets).
- **Re-entrancy is refused at build time**, not run: if the downstream procedure of an outlet reaches a `QStmt::ExtCall` of the
  same instance (a feedback loop through the external), the simulator refuses it by name. Pd would recurse until its own stack
  limit (`stackcount_add`, `src/m_obj.c:604`); pdlang's unrolling cannot. Loops through other objects are refused by the
  existing `MAX_DEPTH` / queue-size checks (`qsim.rs:1229-1231`).
- Time order inside a tick needs nothing new: a method call runs at the dispatch's own timestamp `ts` like every body.

*Why not the host-message path* (an external as a "host": `QStmt::HostSend` out, `pdlang_send` back): it needs no new
statement, but the messages come back as queue nodes delivered FIFO after the current dispatch, not depth first, so a chain
through two externals reorders against Pd; host targets carry at most four floats and a bang (`queue.rs:174-177`, the
`plain_host` shape); and every outlet would add a hashed name to `pdlang_param_info`. Rejected; kept as the fallback if the
`ExtCall` arm cannot be made to pass the analyses of 2.6.

*Rests on.* `crates/pdlang-control/src/control/queue.rs:163-277` (`QStmt`), `:279-319` (`QProc`, `QTarget`),
`qsim.rs:1221-1250` (`send_inner`: the per-class `is_*_box` branches, the `MAX_DEPTH` check, the run-time symbol refusal that an
external does not pass through `takes_sym_id`), `queue_gen.rs:2106-2116` (a `Call` is an LLVM call of `pdlang_q_p<j>`),
`build_queue::bq_passes`: pass 0 (fully unrolled) runs before pass 1 (memo) and every analysis reads
pass 0, so **the `ExtCall` arm and the ext-out procedures must be visible to pass 0's analyses** (a busy-key, a cell
reachability, `MAX_QUEUE_STMTS` / `MAX_QUEUE_FLAT_STMTS` counting): DE5's first step reads `build_queue.rs` `bq_passes` and the
nine files `git grep -ln 'QStmt::StoreAt\|QE::CellAt' crates` names, and adds the arm to each. *Unknown:* whether an analysis
that walks only `QTarget::body` (not `procs`) under-counts the ext-out procedures; found out by DE5's first test, a patch
whose external's downstream holds a `[delay]`.

### 1.3 The externals runtime: the `m_pd.h` census

The runtime implements the functions Pd's own `m_pd.h` (unmodified, vendored; `struct _signal`, `t_atom`, `t_object` layouts are
therefore Pd's) declares. Census of what the candidates call (`census_api.py` over each source; `census_table.py` for the
cyclone files; counts are source FILES that call the function, `class_new` = one per class file):

| Function | 1.7's five | 109 admitted cyclone files | Behaviour |
|---|---|---|---|
| `class_new`, `gensym`, `pd_new`, `outlet_new` | 5 | 109 | real: class and symbol tables, struct allocation, let records |
| `class_addmethod` | 5 | 82 | real: method table with Pd's arg-type list (`A_FLOAT`, `A_DEFFLOAT`, `A_SYMBOL`, `A_DEFSYM`, `A_GIMME`, `A_CANT`) |
| `dsp_add` | 4 | 47 | real: records `(routine, args)`; `perform` walks the chain |
| `outlet_float` | 3 | 56 | real: the callback of 1.2 |
| `class_addbang`, `class_doaddfloat` (`class_addfloat`), `class_addlist`, `class_addsymbol`, `class_addanything` | 2 / 0 / 1 / 0 / 0 | 51 / 66 / 29 / 13 / 15 | real: the five default-method slots |
| `inlet_new` / `floatinlet_new` / `symbolinlet_new` / `signalinlet_new` / `inlet_free` | 2 / 0 / 0 / 0 / 0 | 46 / 18 / 0 / 0 / 14 | real: let records (kind, message selector the inlet forwards) |
| `outlet_bang` / `outlet_list` / `outlet_symbol` / `outlet_anything` / `outlet_free` | 0 | 14 / 20 / 8 / 6 / 7 | real (symbol and anything shapes: a later DE10.. batch, 1.2) |
| `class_domainsignalin` (`CLASS_MAINSIGNALIN`), `nullfn` (the `"signal"` method) | 2 / 2 | 13 / 34 | real: the main inlet is a signal inlet (`src/m_class.c:632-640`, `:836-841`) |
| `getbytes`, `resizebytes`, `freebytes` | 1 | 27, 13, 30 | real: the arena of 1.1 |
| `atom_getfloat`, `atom_getfloatarg`, `atom_getsymbol`, `atom_getsymbolarg`, `atom_getintarg` | 0, 1, 0, 0, 0 | 5, 28, 2, 16, 1 | real, a few lines each |
| `post`, `pd_error`, `bug` | 2, 0, 0 | 6, 41, 1 | real: formatted by `vsnprintf` into the print hook (1.6 and section 3) |
| `sys_getsr`, `sys_getblksize` | 1, 0 | 9, 2 | real: the sample rate `pdlang_init` was given, 64 |
| `clock_new`, `clock_delay`, `clock_free` | 1 | 8 | real: the queue (2.7) |
| `clock_unset`, `clock_getlogicaltime`, `clock_gettimesince` | 0 | 2, 3, 1 | real: logical time only |
| `signal_setmultiout` | 1 | 1 | real, one channel only: a call with `nchans != 1` refuses the instance at run time, so the generator refuses a class whose `dsp` makes one for a creation vector it probes, and pdlang refuses at compile time the shapes a descriptor's `multiout` line lists (2.3) |
| `pd_float`, `pd_free`, `pd_error` self-sends | 0 | 24, 3, 41 | real when the target is a runtime object, which is the only kind an external can reach |
| `obj_list` | 0 | 0 | real: Pd's list rule (`src/m_obj.c:296-315`), the one a patchable class with no `list` method takes; ELSE's `pluck~` calls it from its own |
| `class_sethelpsymbol`, `class_setsavefn`, `class_setpropertiesfn`, `canvas_getcurrent`, `canvas_update_dsp`, `canvas_dirty` | 0 | 13, ... | stubs (no-ops; `canvas_getcurrent` returns a dummy) |
| data: `s_float`, `s_signal`, `s_`, `s_list`, `s_bang`, `s_anything`, `s_symbol`, `pd_compatibilitylevel` (56) | 2, 1, 0, 0, 0, 0, 0, 1 | 50, 42, 13, 19, 13, 11, 2, 0 | real; `gensym("signal")` must return `&s_signal` (the prototype failed until it did) |

72 function and data names in all (`EXTRT` in pdlang-cyclone's `census/ext_census.py`), plus `pd_compatibilitylevel`. **Behaviours that need real code, the
rest being stubs:** `clock_*` (a queue node per clock), symbol interning (a table in the ctx), atom lists (`t_atom` as Pd's
header declares it), `post` / `pd_error` (printf into the print hook), the creation-argument marshalling of `pd_typedmess`
(`src/m_class.c:1001-1198`, up to `MAXPDARG` 5 typed arguments; the runtime ports that switch, the licence allows it). **Refused
with a diagnostic** (each a category of 1.8, none a stub): the GUI (`sys_vgui`, `glist_*`, `class_setwidget`, `gfxstub_*`), files
(`canvas_open`, `open_via_path`, `sys_fopen`, `binbuf_read` / `write`, `fopen`), threads (`pthread_*`), named state (`pd_bind` /
`pd_unbind` / `pd_findbyclass` / `garray_*`; the design for the table calls, a per-ctx table registry, is
docs/DESIGN-extrt-tables.md: its first step is built, `pd_findbyclass` of `garray_class`, `garray_getfloatwords`,
`garray_npoints` and no-op `garray_usedindsp` / `garray_redraw` over the tables the module registers by
`pdlang_ext_table`, for a class whose descriptor has the `tables creation` line (`tables creation ch` for a class
that reads the channel its creation atoms give), ELSE's `tabreader~`, `tabreader`, `conv.filt~`, `shaper~`,
`wavetable~` and `wt~`, each table registered where Pd makes it among the boxes' constructors; every other class calling them
stays refused for the first it calls), pointers (`class_addpointer`, `outlet_pointer`), patch-topology reads
(`linetraverser_*`, `obj_findsignalscalar`), the wall clock (`sys_getrealtime`, `time`), `malloc`, stdio (but
`fprintf`, the runtime's `pdlang_ext_eprintf`, which drops the stream and posts the line). *Unknown:* the size of
the production runtime: the prototype's `proto/shim.c` is 270 lines (235 of code) for the five classes' lets, methods, arena, atoms,
`dsp_add` chain and a clock list; the estimate for the full set (the `pd_typedmess` port, the default-method rules, the symbol
pool, the callback table, `setjmp` frames, `t_signal` building) is 900-1200 lines of C (an estimate, not measured).

### 1.4 The descriptor generator

**Decision.** The generator is the **runtime built in a logging mode**, driven by a small host program, plus the real
libpd as a cross-check. It runs once at integration time on a dev host; pdlang never runs C at compile time and the
descriptors are committed (`externals/descriptors/<class>.desc`, text).

1. Compile the external's source and `shim.c` with the host `cc` against Pd's own `m_pd.h` (the prototype does exactly this:
   `proto/build.sh`).
2. Run `<class>_setup()`, then the class's constructor with each creation-argument vector the manifest lists, through the same
   marshalling the runtime uses. The externals runtime logs every `class_new` (name, `size`, flags, argument types), `class_addmethod` /
   `class_add*` (selector, argument types), `class_domainsignalin`, `inlet_new` / `floatinlet_new` / `signalinlet_new` (kind and
   forwarded selector), `outlet_new` (the type hint symbol, `&s_signal` or other), `clock_new` (count), and `getbytes` /
   `resizebytes` (sizes, peak). The output of one run is the transcript below; `proto_desc_out.txt` holds the five. The
   generator's build of the runtime holds 256 method-table entries per class (`ext_descgen.py` `DESCRIBE_METHODS`; ELSE's
   `pm6~` adds 66): a setup past them posts `method table full`, and the class is refused, naming it, rather than described
   without its last methods.
3. Optionally run a short audio probe (`dsp`, 16 ticks of zero, noise and ramp, `perform` each) with allocation tracing, for
   `alloc_in_perform` and for a perform-time outlet call (`outlet_*` in `perform` sets `emits_from_perform`).
4. **Cross-check against vanilla Pd**: the same classes are created by real libpd (`tests/tools/forms/pd_classes.c` extended with
   the external's `*_setup`, `proto/oracle_lets.sh`) and the inlet and outlet kinds are compared (`obj_issignalinlet`,
   `obj_issignaloutlet`, `obj_ninlets`, `obj_noutlets`: `src/m_obj.c:879-921`). Any difference refuses the descriptor.

The descriptor is

```
class              avg~
setup              avg_tilde_setup
library            cyclone 9bc7fd1  cyclone_objects/binaries/audio/avg.c  sha256 <hex>  licence BSD-3
pd                 0.56-5 f009fd8d  extrt 1
creation           (none)                  # argument types as class_new lists them: A_DEFFLOAT ...
inlets             s                       # one token per let, inlet 0 first: s signal, c control; c:<selector> names
                                           #   the message the let forwards (peakamp~: `s c:ft1`); no value: a class
                                           #   with no inlet (CLASS_NOINLET, ELSE's closebang), whose methods only Pd
                                           #   itself calls (`loadbang`), a connection into it refused as Pd refuses it
outlets            c:float                 # s signal, c:<type symbol> control (`c:float`; `c:anything` for outlet_new(o, 0))
methods            bang signal dsp(!)      # the fixed slots set, then the table as registered; ! = A_CANT, (none) if empty
size               64                      # class_new's size argument
heap_ctor          const 0                 # a size rule (const N / argI * c [+ d] / count * c [+ d]) over the heap peak of constructor + dsp
heap_msg           0                       # the audited message-time cap (choice: 16384)
clocks             0
alloc_in_perform   no
emits_from_perform no
variadic           none                    # or: outlets = arg0 + 1 ; or: table [args] in <lets> out <lets> ; ...
inlet_scalars      1=arg0:0                # optional: the value a signal inlet starts at (below); absent when none gets one
sends              bang=0:1,1:1 clear=none # optional: the most messages each method sends from each outlet (below); control classes only
close_sends        loadbang=0:1            # optional, format 6: what `loadbang` with LB_CLOSE sends (below); closebang's line
msgheap            size arg0 * 8 + 64 peak # optional, last: the heap each growing message method takes (2.3); a manifest names the class
leaks              -suspoint attack        # optional, format 7, after the rest: a call that leaks once its trigger is on (2.3), refused by name; envgen~'s line
needs              init_sine_table fm~ ... # optional, format 8, last: what the class reads and only the listed classes make (2.3); xmod~'s line
heap_pow2          -size pow2 4 ...        # optional, format 9, last: the constructor's heap over two flags' floats in place of heap_ctor (2.3); fdn.rev~'s line
tables             method list             # optional; `method <selector>` format 10: a table only a method's message names (2.3); sigmund~'s line
aliases            fiddle                  # optional, format 10: the class's other box names (2.3); fiddle~'s line
```

The two format 10 forms (`tables method`, `aliases`) are written by the generator but not yet read by the compiler,
whose newest format is 9: no descriptor the compiler embeds or a library's leg reads holds one.

One `key value` pair per line, the key padded to 19 columns; the file has no comments (the `#` text above is this document's).

**`inlet_scalars`** (optional). A constructor can give a signal inlet its first scalar value with `pd_float((t_pd *)x->x_inlet, f)`
(`maximum~ 5` compares with 5 until a signal or a float arrives: Pd reads an unconnected signal inlet as the constant signal of
its scalar, `obj_findsignalscalar`, `src/m_obj.c` at f009fd8d lines 126-131 and 929-946). The runtime keeps the last float a signal
inlet received (its description prints `inlet_scalar <inlet> <value>`, for the generator and the host driver; at run time it
fills only a `ctor` inlet and the main inlet, below), and the generator derives the line by running the constructor with no arguments, with two argument vectors
that differ at every position, with each prefix of the first, and with one argument held at values below 1. The vectors have
five atoms, cut to the longest prefix of both the constructor takes: ELSE's `pm2~`, `pm4~` and `pm6~` fail for a second float
(`improper args`) and are run with one, and a constructor that takes no argument is explained by its no-argument run alone
(`const`). An entry is
`<inlet>=arg<i>:<default>`: the inlet's scalar is creation argument `i` (the default is its value when the argument is absent: 0 for
`maximum~`, but 1 and 24 for `degrade~`'s ratio and bit depth); `:min<m>` after it is a lower bound the constructor applies
(`downsamp~` keeps its factor at 1 or more); `<inlet>=arglast:<default>[:min<m>]` is the last creation argument whatever its
position, or the default with none (`glide~` and `smooth~` read every float they are given and keep the last: `glide~ 5 20` glides
over 20 ms); `<inlet>=const:<value>` is a value the arguments do not change. These four are the compiler's to compute: an inlet
nothing reaches whose scalar is not 0 gets a constant `sig~` of it, and the `sig~` a float drives starts at it
(`lower/unit/ext.rs`, `ext_unit_inlets`). A value the runs do not explain (the argument truncated, as `rand.f~`'s bounds by
`atom_getintarg`, or times two, a clamp from above, an inlet whose index moves with an argument, as `xfade~`'s mix inlet with
its channel count) is `<inlet>=ctor`: the constructor's own. The compiler cannot compute it, so the runtime supplies it: for a `ctor`
inlet no signal edge reaches, `emit_init` passes a `k` in place of its `s` in the let kinds of `pdlang_ext_new_floats`, and the
runtime fills that inlet's input vector with the scalar the inlet holds before each `perform` (Pd's `dsp_add_scalarcopy` of an
unconnected inlet's scalar, `src/d_ugen.c` lines 900-910). A signal into a `ctor` inlet replaces it, as in Pd. A float into one
(or a list of one float, or a `float` message) is a call edge, not a `sig~`: the queue or the static schedule writes it into the
inlet through the runtime (`pdlang_ext_call` with `EXT_INLET_METHOD + <inlet>`, 2.6), which sets the inlet's scalar as Pd's
`inlet_float` of a signal inlet does (`src/m_obj.c` lines 126-131), and the runtime's fill reads it from the next `perform` on; a
message that is provably no float (a bang, a symbol) is refused, as for any signal inlet past the first. An inlet the constructor
makes only for some arguments (past the inlets of the no-argument instance, the shape the descriptor records) gets no entry.
The main signal inlet has no entry either: its scalar is the object's `CLASS_MAINSIGNALIN` field, not an inlet record, and the
compiler treats it as a `ctor` inlet: when only calls reach it, its let is `k` and the runtime fills it from that field (zeros for a
class without one, a `signal` method), the constructor's value Pd reads there (`xmod~ 220` runs at 220 Hz; 2.5).

A class that asks which of its inlets are connected (ELSE's and cyclone's "magic", `Source/Shared/magic.c`: a walk of its
canvas's connections with `linetraverser_start` / `linetraverser_next` for a signal outlet into its inlet, then the
unconnected inlet's scalar from `obj_findsignalscalar`, a float there taken once and the scalar set back to NaN) gets
`<inlet>=ctor` for every signal inlet, its main one included, whatever the scalar runs give: the generator follows the
class's calls (`reached_symbols`, through the manifest's shared objects) to `linetraverser_start`. So an inlet no signal
edge reaches is a `k`, which the runtime's traverser reports as unconnected (it reports one connection for each `s` of the
kinds `pdlang_ext_new` got), and a float into it is the runtime's write of its scalar, as in Pd. A float or any other message
into such a class's main inlet is a call (`is_call_edge`): a `CLASS_MAINSIGNALIN` field takes the float, and the runtime
fills a `k` main inlet from that field before each `perform` (zeros for a main inlet declared by a `signal` method). The
headers such a class includes, `m_imp.h` and `g_canvas.h`, are the runtime's own (`externals/include`): they declare the
traverser, `obj_findsignalscalar` and a few canvas functions and leave `t_class` and `t_glist` opaque, so a source that
reads a class's or a canvas's fields does not compile and a canvas function the runtime does not define is refused by name.
`control/ext.rs` validates the line: the inlet must be a signal inlet of the class and listed once, the argument must be a float
the creation types list (any position for an `A_GIMME` constructor; for `arglast` an `A_GIMME` constructor or one of floats only),
the numbers finite.

**`sends`** (optional; written for every class with no signal let and a fixed let shape). The control seam (2.6) runs each of a class's
arms at most once per call, so a class whose call sends more than one message cannot be lowered until the descriptor says how many.
The line holds one entry per method, in the order of `methods`: `<selector>=<outlet>:<count>[,<outlet>:<count>...]`, the most messages
one call of the method sends from each outlet that sends any, or `<selector>=none` for a method that sends nothing (`accum`'s `ft1`);
a class that sends one message per outlet per call keeps the key too, so that a reader never infers. A count is a positive integer or
`unbounded` where it depends on the state the object holds (`flush`'s `bang` ends every note held, and a pitch's count is a byte). The
bound a lowering reads is, for each method, its outlets' counts added (an upper bound for a method that sends from one outlet or the
other on each call, `split`), the largest over the methods, with no bound where a count is unbounded. The generator measures it: for
each method, on a fresh instance after a state-building sequence (a value written to every inlet but the first, then a stream of floats
to the first, and the same with no value written), it sends a bang twice, floats on both sides of any stored value, a list of three
floats, a longer one and an empty one, and a named method's own arguments (a method an inlet forwards, `c:ft1`, through that inlet),
the first of these sent twice in a row (a bang's two are that pair; `loadbang`'s once, the one call a compiled patch makes),
and takes the largest number of `emit` lines of each outlet; a count that grows when the state-building sequence runs four times or
with the length of a list is `unbounded`, and a float to an inlet that is not a method's that sends is refused (the line has no word
for it). Each count above one is read against the class's own `outlet_*` calls (the tests cite them), and a
measured count that disagrees with the source is a finding. `control/ext.rs` validates the line: a selector must be one of `methods`
and listed once, every method must be listed, an outlet must be a control outlet of the class and listed once for its method, a count
a positive integer or `unbounded`; `ExtClass::messages_per_call` returns the bound (`None` for unbounded, and for a descriptor without
the line, which a caller must also refuse). The externals census derived its "Messages per call" column from the
same line. A `loadbang` probe goes to the object itself (the describe driver's `call N loadbang ...`,
`tests/tools/ext_descgen_driver.c`), as Pd's canvas sends the method to a box, not through an inlet: a class with no inlet of its own
(CLASS_NOINLET, ELSE's `closebang`) takes no message into an inlet 0.

**`close_sends`** (optional, after `sends`; format 6; written only for a class whose close-time call sends). Pd calls a
box's `loadbang` method with `LB_CLOSE` (2) when its sub-patch or abstraction is deleted as the patch closes
(`glist_delete` calling `canvas_closebang` for a box of `canvas_class`, src/g_graph.c:80-83 and src/g_canvas.c:1207 at
f009fd8d), never on a root canvas (src/g_clone.c:423). The line is that call's `sends` entry, `loadbang=<outlet>:<count>
[,...]` (ELSE's `closebang`: `loadbang=0:1`); the generator (`measure_close_sends`) sends `loadbang 2` to a fresh
instance at each creation vector, and writes nothing when no call sends (ELSE's `lb`, `loadbanger` and `initmess`, the
other described classes with the method; no cyclone class has it). pdlang builds no close-time call: in libpd / pdlang
mode a box of such a class is refused by name outside the root canvas (`ext_q.rs` `close_call_refusal`, the canvas read
from the index the box has as parsed), `` `closebang` in a sub-patch or an abstraction: Pd calls the `loadbang` method
of the C external with `LB_CLOSE` when the patch closes, and pdlang builds no close-time call `` (pdlang-else's
`pel_cb_sub`, `pel_cb_abs`), and builds on the root
canvas, where Pd makes no such call. The parser refuses the line for a class with no `loadbang` method, an entry for
another selector and `loadbang=none`.

`library` names the vendored file's upstream path, commit and sha256 (`externals/PROVENANCE` holds the same); a class the
generator describes from a user's file (`--class --setup --src`) reads `library byo <file> sha256 <hex> licence unknown`.

**Variadic externals** (the let shape depends on creation arguments): the manifest lists the argument vectors to probe (floats and
symbols: `-;0 400 3000;-in` for ELSE's `pluck~`), the generator records the shape at each and fits, per let direction whose
count varies, one of `arg<i> + c` (never at a position where a vector has a symbol) or `count(args) + c` (`variadic outlets =
arg0 + 1`; items are joined by ` ; `); if no form fits at every probe, the descriptor holds the
measured **table**, one `[args] in <inlet tokens> out <outlet tokens>` row per probed vector (`[-]` for none), and pdlang
refuses a patch whose creation arguments are not a table row ("creation arguments (N) are not covered by the descriptor of
`<class>`"). The `inlets` / `outlets` lines hold the shape at the first vector. A row is matched by the atoms the constructor
is handed (all of them for `A_GIMME`, else those up to the last creation type: Pd drops the rest), by their count and,
position by position, float or symbol (`ExtClass::table_row`). The lowering builds a class with the lets of its `inlets` /
`outlets` lines only (but for a box whose outlets its creation atoms choose by a rule the compiler holds, Pd's `fiddle~`, or
its creation words by the descriptor's `words` line, Pd's `sigmund~`: `ExtClass::box_outlets`, docs/DESIGN-extra-fft.md 5,
or for a box whose table row has parts of its own, below), so an instance whose row has other lets and no parts is
refused too, naming them and the lines' ("creation arguments (3) give `pak 1 2 3` the lets `in c c c out c:list` ...: a C external with lets other than its `inlets` / `outlets`
lines (`in c c out c:list2`) is not lowered in libpd / pdlang mode"); both are `ExtClass::check_shape`, called beside the
creation check for every external box (`ext_boxes`, which the signal units' lowering also reads, and the queue's call of a
box), reached or not. The generator measures what the lines describe at the vectors of the first one's shape: `sends` and the
list lengths of a class whose lets there are all control, and the `heap_ctor` rule (`pak`'s heap grows with its arguments
past the two of the no-argument instance, where no one rule fits every vector); a row of that shape is written with the
lines' tokens, any other with its lets as created (a `c:list` outlet there carries no length, which the reader takes only in
a row). The count forms (`outlets = arg0 + 1`) are still refused by the reader. None of the five is variadic; cyclone's `pak`
is the first user (`[pak]` and `[pak 1 2]` lowered, `[pak 1 2 3]` refused).

**A table row with parts, format 24.** A class its library's manifest lists under `tablelets` (`--tablelets` for one
class) has, in each row of other lets than the lines', what else differs there, in the form of a `letshapes` row (2.11):

    variadic table [-] in c c:float out c:list1 c:list1 ; [*] in ... ; [* *] in c c:float out c:list1 c:list1 c:list1 heap 48 sends list=0:1,1:1,2:1 ...

`heap <bytes>` is on every such row and marks it, then come `scalars`, `proxies` and `sends` as far as the class has
them (`outshapes` is read, and no generator writes it). `ExtClass::box_lets` gives a box of the row the row's lets and
parts, so every reader of a `letshapes` box reads these too, `check_shape` builds it, and `ctor_heap` counts the row's
heap. A row without parts keeps the meaning above. The atom `*` in a row's `[...]` is a float or a symbol
(`RowAtom::Any`): `routeall a b`, `routeall 1 2` and `routeall a 2` are one row, where a row of each combination of kinds
would be 2^n. The format moves since a reader of format 23 reads `heap` and what follows as outlet tokens and `*` as a symbol.

The reader (`parse_table_parts`, which shares `parse_row_lets` with `letshapes`) refuses, naming the row, what it refuses
in a `letshapes` row, and also: parts or a `*` in a descriptor of an earlier format; parts on a row of the lines' lets
(the class's own lines give them); parts on a class with a `letvalues` or `words` line or a `CREATION_RULES` entry,
which would be a second source of its lets; and two rows that one box would match, a `*` meeting either kind.

The generator measures each vector at several values of the same kinds (`row_variants`: 1..n in every rotation, 100 at
each atom in turn with 0 at the others, 0, -1, 2.5 and 100 at every atom, and names at each `*`), since a row claims its
lets for all values. It writes the largest heap and counts, and refuses the class when the lets, the proxy inlets or the
scalars differ between two values: the values set them, not the count, and that class needs `letvalues`. It refuses a
class of a `sends` line with an outlet no probe sends from, whose entry would claim that nothing leaves there, and a class
without a `list` method whose row has a `c:list1` outlet that sends more atoms than one. ELSE's `routeall`, `match~`,
`chance` and `chance~` have rows of one to five arguments and `pack2` of one to eight; more are refused as not covered.
`pack2 5` is a box of one proxy inlet that sends one atom whatever it gets, so the long-list refusal, which is for a class
that sends the list it got, does not hold for it. `limit` stays without parts: `limit 100 1` has two outlets and `limit
100 0` one, so its lets are its second argument's value's. Cyclone's `pak` is not listed.

**Cross-check and refusal on mismatch** (proposal section 4, item 5), at four places: (a) the generator's libpd comparison
(above); (b) **link time**: pdlang emits an undefined reference to `<setup>` and to the runtime's entry points, so a missing symbol
is a link error naming it, and the object carries a runtime ABI version cell the runtime checks at init; (c) **init time**: the
object's init code passes the let shape it compiled against (the descriptor's, constant) to `pdlang_ext_new`, which compares it
with the lets the constructor actually created; a difference makes `pdlang_ext_new` return failure, the instance inert (its
outputs zero, its methods no-ops) with one post, and sets the ext failure cell a test reads (`pdlang_init` returns void,
`docs/STATE-ABI.md:14`, so the failure cannot be its return value); (d) the leg's negative probe, a tampered descriptor, which
must fail. (b) and (c) are the memory-safety guard: a wrong let kind never reaches a `perform`.

### 1.5 Targets: where the C is compiled and linked

**Decision.** pdlang emits only its own object through `TargetMachine` (AGENTS.md section 3: unchanged). The external's C and the
runtime are compiled by clang for the target as **non-DSP, non-emitted pieces** into one static library per
target, `externals/build.sh <target> <outdir>` (a new script modelled on `examples/host-c/build.sh:41-60`), and the host links
that library with the patch object, as it already links its own C. `-emit-header` gains an `externals` section naming the
setup symbols and the library the object needs.

| Target | Compiler (all in the image) | Libc | Measured |
|---|---|---|---|
| native | `/opt/llvm/bin/clang` (the image's) | glibc | the prototype builds with the host `cc` (gcc 7) too |
| wasm32 | wasi-sdk 34 `clang --target=wasm32-wasip1 --sysroot=/opt/wasi-sdk/share/wasi-sysroot` | wasi-libc | `wasmbuild.sh`: all five compile; undefined besides Pd's API: `log` (choice) and wasm's own `__indirect_function_table`, `__stack_pointer` |
| thumbv7em | `/opt/llvm/bin/clang --target=thumbv7em-none-eabihf -mcpu=cortex-m4 -mfpu=fpv4-sp-d16 -mfloat-abi=hard -Os -isystem /opt/arm-gnu/arm-none-eabi/include`; the OWL toolchain's `arm-none-eabi-gcc` builds the same sources too | newlib | `armbuild.sh`, `gccbuild.sh` |

thumbv7em, `-Os`, `.text + .data` bytes (clang / gcc): `lrshift~` 494 / 410, `avg~` 400 / 340, `peakamp~` 796 / 622, `choice`
1173 / 929, `bob~` 2238 / 2096. The undefined symbols besides Pd's API (`arm_compile_out.txt`): `lrshift~` `__aeabi_memclr4`; `avg~`
none; `peakamp~` `__aeabi_d2f / dmul / f2d`; `choice` the same plus `log`, `sqrt`; `bob~` soft-double helpers (`__aeabi_dadd` ...):
Cortex-M4's FPU is single precision and `bob~` computes in `double` (`extra/bob~/bob~.c:9`), so it links and is slow there. A
class that calls files, threads or `malloc` does not link on the device; the rule of 1.8 refuses them for every target, so one
admitted set serves all three. The libm the external links (`log`, `sqrt`, `cos` ...) is the target's libm, not pdlang's
`-fmath=host` hooks (those apply to emitted code only): the OWL link needs newlib's libm, an open flash-size question
(section 7, U6). Of the eight Pd `extra/` externals, `bonk~` (files: `canvas_open`, `fopen`), `pd~` (processes, `binbuf`) and `pique`
(a table: `garray_*`, `pd_findbyclass`) do not cross-compile to run on the device; `sigmund~`, `fiddle~`, `loop~` compile
(`armbuild.sh`); `loop~` needs nothing further; `sigmund~` and `fiddle~` are built in, their FFT tables in the externals heap (`fiddle~` refused for thumbv7em, its analysis's stack frame); the steps that build both: docs/DESIGN-extra-fft.md.

### 1.6 The oracle: libpd with the real external, and the leg

**Decision.** The oracle is libpd running the real external, in `-fcompat=libpd` and `-fcompat=pdlang`; hvcc mode keeps its
refusal and has no row. The built-in classes' rows (`lrshift~` `p251`, `bob~` `p252`, `choice` `p259`) are the compliance
suite's `tests/cases/externals.mk` (and `loop~` `p301`, in `tests/cases/extpath.mk`, and `sigmund~` `p366` and `fiddle~` `p368`, in `tests/cases/extfft.mk`): every row `exact` (bit for bit) with a line-exact trace in both pd modes, against the
suite's libpd oracle (`tests/oracle/`), the compiled patch linked with the externals runtime and the class's C by `tests/tools/render.sh`.
A class compiled from a descriptor loaded with `--ext-path` (`byogain~`, `p365`, whose C libpd does not carry: the
oracle links it, the patch's `ORACLE_C` argument) is a row family of the suite too, in `tests/cases/extpath.mk`, held to
the same `exact` and line-exact trace (each patch's `EXT_PATH` argument gives the descriptor folder, `tests/README.md`). An externals library's rows (`cyclone-ext`, `else-ext`), whose classes libpd lacks, are a
family of the same suite kept in the library's repository (`tests/README.md` "Running another repository's rows"): its
probes of control and signal behaviour (`tests/pd`), its signal probes (`tests/signal`) and its library patches
(`tests/lib`), each `exact` and `trace` in both pd modes against vanilla Pd running the real external, a check below
that a line of the family's `deviations.tsv`.

How libpd gets the real external: three of the five (`lrshift~`, `bob~`, `choice`) are **already in the image's libpd**
(`libpd_init` runs their `*_setup`), so their oracle needs nothing. For a cyclone class (`avg~`, `peakamp~`, and every cyclone
class of 1.8) the suite's linked-C oracle (`tests/oracle/libpd_c.c`, a row's `ORACLE_C` argument) is built with the class's C
compiled against the image's `m_pd.h` and its `*_setup` called after `libpd_init`, while libpd's start-up print hook still
drops every post (a class's setup-time posts belong to loading the class, and pdlang runs no setup). The pdlang side of a
row is linked by `tests/tools/render.sh` with `externals/extrt/extrt.c` and the same C for each `<class>_setup` the
compiled object imports. The
prototype did the same on `tests/tools/forms/pd_classes.c` (`proto/oracle_lets.sh`): `avg~`, `peakamp~` created by libpd with the
cyclone objects linked, the lets read through `obj_issignalinlet`, identical to the runtime's (4.1).

The expected margin: the external's C is the same in both sides; pdlang's build compiles it without fast-math, libpd's copy
of the extras is compiled `-ffast-math`. `proto/bob_ser.sh` compiles `bob~`'s C both ways and runs it through the runtime over 25 600
samples of sine plus noise: **inf dB** (bit-equal, host gcc 7, x86_64). So the bar is expected to hold with room for the
`-ffast-math` classes. Measured against the image's `libpd.a` build of `lrshift~` (12 rows, shifts 0, 1, 16, 63, 64, 100, -5,
-64, no argument, a chain of two, a host message and a sub-patch, over `phasor~`, `osc~` and `noise~`): **inf dB** with the
print trace line-exact in both pd modes. Not measured against the image's `bob~`, nor for `choice`'s `log` / `sqrt`.

**A `clock_delay`-based external is judged like any other: by its outputs in logical time.** Pd's clocks run on the logical
clock, not the wall clock (`src/m_sched.c:147-160`; `sched_tick` runs every clock with `settime < next_sys_time` before the DSP
tick, `:365-388`), so `peakamp~`'s `clock_delay(x_clock, 0)` from `perform` fires at the next tick start in libpd, deterministically.
pdlang schedules it the same way (2.7), and the oracle compares its float output and its downstream `print` lines. An external
that reads the wall clock (`sys_getrealtime`, `time`, `clock_gettime`) has no deterministic oracle and is refused (1.8). The
deviation row for tick-start host messages already exists: `docs/DESIGN-compat.md`, row `sample-clock`, the sentence "Block
units: a patch with a block unit delivers host messages at the start of the next 64-sample tick, as libpd mode does"; the
externals' rows are in section 3.

### 1.7 The first five externals

| External | Source (licence) | Lets in -> out | Kind | Why | thumbv7em `-Os` |
|---|---|---|---|---|---|
| **`lrshift~`** | `extra/lrshift~/lrshift~.c`, 80 lines (Pd, BSD) | `s` -> `s` | signal-only | the smallest signal external: one creation float, `CLASS_MAINSIGNALIN`, `dsp_add`, no state, no method; calls `signal_setmultiout` with one channel; already in libpd | 494 B |
| **`bob~`** | `extra/bob~/bob~.c`, 258 lines (Pd, BSD, "BSD license" in the file) | `sss` -> `s` | signal lets, five message methods (`saturation`, `oversample`, `clear`, `print`, `error`) | a real stateful filter: three signal inlets by `inlet_new`, `double` Runge-Kutta, `pd_compatibilitylevel`, `post`; shows methods on a signal object; already in libpd | 2238 B (soft double) |
| **`choice`** | `extra/choice/choice.c`, 128 lines (Pd, MSP's permission notice, retained in the file) | `c` -> `c:float` | control-only | `A_GIMME` method (`add`), `list` method, `resizebytes` in a message method (the heap-cap case), `post` in `print`, `log` / `sqrt`; already in libpd | 1173 B |
| **`avg~`** | cyclone `.../audio/avg.c`, 64 lines (BSD-3) | `s` -> `c:float` | MIXED, minimal | a signal inlet by the `"signal"` method and a control outlet fired by `bang`: the smallest mixed object; no allocation, no clock | 400 B |
| **`peakamp~`** | cyclone `.../audio/peakamp.c`, 109 lines (BSD-3) | `sc` -> `c:float` | MIXED with a clock | `inlet_new(&s_float, "ft1")` a named control inlet, `sys_getsr()` in the constructor, `clock_delay(x_clock, 0)` from `perform`, `bang`; the clock case | 796 B |

Coverage:

| | signal-only | control-only | mixed | native | wasm32 | thumbv7em | in libpd already | needs a clock | allocates |
|---|---|---|---|---|---|---|---|---|---|
| `lrshift~` | yes | | | built | built | built, 494 B | yes | | |
| `bob~` | (yes, + methods) | | | built, run in the externals runtime | built | built, soft double | yes | | ctor |
| `choice` | | yes | | built, run in the runtime | built (`log`) | built (`log`, `sqrt`) | yes | | message |
| `avg~` | | | yes | built, run in the runtime | built | built, 400 B | no (cyclone) | | |
| `peakamp~` | | | yes | built, run in the runtime | built | built | no (cyclone) | yes | ctor |

"built" = compiled for the target by `armbuild.sh` / `wasmbuild.sh` / the host `cc`; "run in the runtime" = executed through the
prototype's `descgen` (4.1). All five cross-compile to thumbv7em, so the device path can be proven on any; the plan proves it on
`avg~` (smallest, no libm) and lists `bob~` and `choice` as needing the soft-double and libm link. Every oracle is
deterministic: no GUI, no files, no threads, no wall-clock reads; `peakamp~`'s clock is logical. Rejected for these five: `bonk~`
(files, `canvas_open`; `clock_gettimesince`), `pd~` (a subprocess), `pique` (`garray_*`), `sigmund~` / `fiddle~` (1938 / 1838
lines, `mayer_realfft`, `pd_fft`, `garray`; candidates for a later cyclone-style batch), `loop~` (signal-only, 169 lines,
adds nothing `lrshift~` + `bob~` do not).

### 1.8 The target library, the rule, the counts

**Library: cyclone.** One licence for the whole library (`pd-cyclone/LICENSE.txt`, standard improved BSD, copyright notices kept
in each file); 192 class source files in `cyclone_objects/binaries/{audio,control}` and 11 shared C files; 6 files use
`CLASS_MULTICHANNEL`. ELSE: 373 class source files in `Source/{Audio,Control}`, **190** of them `CLASS_MULTICHANNEL`, 28 GUI, mixed
licences (the repository holds BSD, CC, FFTEASE, GNU, LGPL, MIT and WTFPL texts; the sources name GPL, BSD, MIT), so a
whole-library import needs a licence decision that cyclone does not. ELSE stays the follow-on library (its mono-capable classes
admit through the same rule).

**Selection rule** (driven by the generator's coverage; each step a command):

1. Population: the compiled cyclone classes the 2026-11-12 inventory records as unknown to pdlang.
   `awk -F'\t' '$1=="cyclone" && $3=="compiled" && $4=="" && $5 ~ /^unknown/' library-objects.tsv | wc -l` -> **201** (of 232
   compiled non-vanilla names; 28 are hvcc-lowered already, 3 refused; vanilla-named classes are not in scope).
2. For each class, its source file and the closure of the `shared/` C files it links. `python3 -I coverage.py $PD
   $CYCLONE $OUT` compiles the 192 files with the host `cc` against Pd's `m_pd.h` (191 compile; `scope_dialog.c` is a Tcl
   string) and the 11 shared files, and takes `nm -u` of each object: the Pd API it calls plus libc / libm.
3. A class is **admitted** if none of its undefined symbols is in a refusal category and every Pd API symbol is in the externals runtime set
   (72 names, `EXTRT` in pdlang-cyclone's `census/ext_census.py`); otherwise it is refused with its first cause. `python3 -I rule.py library-objects.tsv
   cov_cyclone_files.tsv $CYCLONE --list` prints the per-class result.

Result (`rule_cyclone_out.txt`):

| Outcome | Classes (of 201) | Cause (symbols) |
|---|---|---|
| **admitted** | **124** (in 109 source files) | the runtime set |
| refused: GUI | 22 | `sys_vgui`, `sys_gui`, `gfxstub_*`, `glist_*`, `class_setwidget`, `sys_hostfontsize` |
| refused: patch topology | 12 | `linetraverser_*`, `obj_nexttraverseoutlet`, `obj_findsignalscalar`, `canvas_setcurrent` |
| refused: proxy inlets | 11 | `class_addpointer` (the `bondo`, `buddy`, `gate`, `switch` proxy-inlet pattern, `Append`, `wave~`) |
| refused: named state | 9 | `pd_bind`, `pd_unbind`, `pd_findbyclass`, `garray_*`, `pd_pushsym` |
| refused: stdio / os | 7 | `stderr`, `fprintf`, `time`, `rand`, `sys_getrealtime` |
| refused: heap | 7 | `malloc`, `calloc`, `realloc`, `free` |
| refused: text / binbuf | 2 | `binbuf_*`, `atom_string` |
| not mapped to a file | 7 | `!-`, `!-~`, `!/`, `!/~`, `%~`, `+=~` (aliases made in `cyclone_lib.c`) and `cyclone` (the library class) |

124 + 22 + 12 + 11 + 9 + 7 + 7 + 2 + 7 = 201. Among the admitted: control 75, mixed (a `dsp_add` and a control outlet call) 33,
signal 16; 8 use a clock; 33 allocate (`getbytes` / `resizebytes`). The count is a function of the runtime set, so the rule is
**driven by coverage**: `python3 -I tiers.py ...` gives the tiers (`tiers_out.txt`): the 25 API names the five classes of 1.7
need admit **14** classes; the message surface (50 names: all `outlet_*`, `floatinlet_new`, `class_add*`, `atom_*`, `pd_error`)
**76**; the full set (72 names) **124**. DE9 and the batches add the runtime functions in that order and re-run the rule.
Refused classes get a diagnostic naming the category and the first symbol, and are listed in `docs/EXTERNALS.md` (new, DE9).
Not an estimate: each number above is the output of the command beside it; they depend on the inventory's file and the two
checkouts' commits named at the top. Two caveats (section 7): the rule is static (a class the generator then cannot describe,
e.g. a variadic with no fit, leaves the admitted set at DE9), and "admitted" means *can be described and linked*, not that its
output has been compared with libpd: that is each batch's own probes.

## 2. Mechanism

### 2.1 The pieces

```
 patch (.pd) ──► pdlang (Rust, emits IR) ──► patch.o  ── calls ──►  <setup>(), pdlang_ext_new / _dsp / _call ...
                     ▲                                                     │ undefined symbols, resolved at link
 externals/descriptors/<class>.desc  (committed, generated once)            ▼
                                                  externals/lib<target>.a = extrt.c + the external's C (clang, per target)
```

pdlang's output for a patch with an external: the **descriptor-driven let shape** in the node tables, a **unit** (signal lets)
or **queue statements** (control lets), one `ext<K>_*` state group per instance, and an init sequence. It emits no C and no
function-pointer table of its own units.

### 2.2 The externals runtime

`externals/extrt/extrt.c` (hand-written, one file) implements `m_pd.h`'s declared API (1.3) over fixed pools: there is no
`malloc`, every table (classes, symbols, the instances, the hooks, the frame stack) lives in one static `struct extrt`
(`S`), and `getbytes` / `resizebytes` / `freebytes` are served from its fixed heap. So are a class's own
`malloc` / `calloc` / `realloc` / `free`: `externals/build.sh` and the generator compile the class with
`-Dmalloc=pdlang_ext_malloc` (and the other three), whose blocks carry their size and a mark in a header of one heap unit; a
`free` or `realloc` of a pointer without the mark (a block `getbytes` made, which Pd's libc build allows) posts and abandons
the call instead of corrupting the heap, unless the class is one its library's manifest names on a `getbytes-header` line,
compiled with a `getbytes` that writes the header (1.1b, R2). The first object a constructor makes with `pd_new` is the instance's, from the object
pool; a further one (a proxy, or a second object of the class the constructor returns in place of its first, as ELSE's
`listspread` does) comes from the heap, so `heap_ctor` counts it, and an outlet made on any object but the returned one is
refused (`outlet_new on another object`). An `inlet_new` whose destination is not the owner is a proxy inlet: the runtime
keeps it when the instance owns the destination (it lies inside the owner's object, `class_new`'s size from its start, as
ELSE's `pack2-inlet` and `op proxy` structs embedded in their owner do, or in the instance's heap, as `selector`'s
`pd_new`'d `_selector_proxy` is), and refuses any other (`inlet_new to another object`, and a `from` other than 0 as
before); a destination whose first word is no class of the runtime's table is refused when the constructor returns (`inlet_new
to an object of no class`). Pd's API has no ctx
argument (libpd without `PDINSTANCE` has the same global), so two threads must not run two ctxs of a patch with externals at
once (section 3). A function `m_pd.h` declares that a class must not use here (GUI, files, threads, named state, stdio, the
wall clock) is not defined, so a class that calls one fails to resolve it, and the descriptor generator names that
symbol as its refusal cause: `tests/tools/ext_descgen.py` reads `nm -u` of the class's object against the runtime's defined symbols
(libc's functions link natively, so a link error could not name them). One clock call is served: a class's `time` is
compiled as `pdlang_ext_time` (with the allocator's `-D` flags), which reads 0. ELSE's `get_seed` (Source/Shared/random.c)
seeds a generator with `time(NULL) * n` when it is given no seed, so under the runtime such a class draws the same numbers on
every run, where Pd's differ from run to run (Pd's own run is no oracle then); with a seed (`-seed 1`) both draw the same.

- **Shared sources.** A library's helpers that several classes call (ELSE's `Source/Shared/random.c`, `buffer.c`) are a
  manifest's `shared` lines (`tests/tools/ext_descgen.py` `read_manifest`). The generator compiles each once, with the classes'
  flags and `-ffunction-sections -fdata-sections`, links them into every class's driver with `-Wl,--gc-sections`, and links
  them into the libpd oracle of `--check`; `externals/build.sh --shared SOURCE` puts each into the library once (a patch's
  link with `-Wl,--gc-sections` keeps only the functions its classes reach). `refusal_symbol` follows a class's undefined
  symbols into the shared objects section by section (each section's relocations, depth first, `objdump -t -r`), so a class
  is refused by name for what the helpers it reaches call (`buffer.c`'s `buffer_get` calls `pd_findbyclass` and
  `garray_getfloatwords`: `wt2d~`, which has no manifest `tables` line, is `calls garray_class`), and not for what the
  source's other functions call (`sin~`
  reaches only `init_sine_table` and `read_sintab`).
- **The setup pool.** In Pd a class's setup runs once per process; a compiled patch runs every setup again at each
  start (`pdlang_ext_start_block`), which clears `S`. What a setup allocates (`getbytes` in mode `SETUP`) comes from the setup pool `K`
  (`EXTRT_KEEP_BYTES`, 1 MiB natively, `MAX_KEEP` blocks), outside `S`, which no start clears: a table a setup makes once and
  caches in a static (`buffer.c`'s `if(sintable) return;`, 131,080 B for ELSE's sine table) still holds its values at the
  second start, and a second start gives the first start's output (`externals/test_extrt_keep.c`). A setup that allocates at
  every start gets the block it got the first time (the same setup function, the same place in its sequence of allocations,
  the same size), zeroed, so the pool does not fill. A block of the pool is never freed, and it is not in `heap_ctor` (sin~'s
  is `const 0`); a setup the pool cannot hold fails with `pdlang: a class setup allocates <n> bytes, which the setup pool (<m>
  bytes, <k> blocks) does not hold`. No descriptor names the setup pool: it is the library's own, of the target's size (`K`, the one pool the
  library still holds).
- **The per-patch pools.** The heap and the object pool are tables of the patch's block, sized by its counts (1.1a): ELSE's
  `comb.rev~` takes `heap_ctor` 768,080 B, `giga.rev~` 906,064 B, `comb.filt~` 1,473,648 B at their default sizes,
  `filterdelay~` 4,194,432 B (a delay line of 2^20 floats), and `pink~`'s struct is 163,936 B, each its box's share of its
  patch's block. The module never allocates: the block is the host's (a ctx block) or the module's (the render ABI's array).
  The introspection build of the runtime (`-DEXTRT_DESCRIBE`, the descriptor generator's) keeps a static state of an 8 MiB heap
  and a 1 MiB object pool, which holds each of them.

Its entry points (all `pdlang_ext_*`, called from the emitted IR or a host): `start_block` (the block, its counts, the sample rate; `reset`, the introspection
build's start on its static state, one heap the instances share), `heap` (the next instance's heap),
`hooks` (the print and outlet callbacks), `setup` (a class's setup function), `find_class`, `new` / `new_floats` (with the let
kinds the caller compiled against: a difference leaves the instance inert, every later call a no-op and its outputs zero,
counted by `failed`; `inert` asks), `dsp`, `perform` / `perform_f` (`perform` with the outlet hook of `call_f`), `method_index`, `call` / `call_f` (a method with float arguments and the
hooks of that one call), `send` (a message to an inlet by selector), `set_systime`, `clock_pending`, `clock_take`,
`clock_fire` / `clock_fire_f` / `clock_fire_a`, `run_clocks`, and, compiled with `-DEXTRT_DESCRIBE`, `describe` (the introspection the
generator reads). A `frame` (a `jmp_buf`, the mode `SETUP` / `INIT` / `METHOD` / `PERFORM`, the instance) is pushed by each
call into the external and popped on return (re-entrancy is refused at build time, 1.2). An allocation the heap cannot serve
leaves the call by `longjmp` with one post naming the class (`heap full (N bytes requested)`, then `message dropped` in a
method, `tick skipped` in `perform`, `call abandoned` otherwise).

- **Tables.** 32 classes and 128 instances (`MAX_CLASSES`, `MAX_INST`), 256 inlets and 256 outlets; `ext_boxes`
  (`control/ext_q.rs`) refuses a patch past any of them at build time (`extrt_cap_refusal`: "the externals runtime's table of C external
  <what> holds <n> per patch").
- **The heap** holds only what the external allocates (the object struct and the let records are fixed pools), so a
  descriptor's `heap_ctor` may be `const 0` (`choice`: `const 16`, `getbytes(0)` is one 16-byte unit). `resizebytes` keeps a
  block whose size stays in its 16-byte units, shrinks one in place (its tail freed), grows one in place when the free
  chunk right after it is big enough, and otherwise allocates the new block before it frees the old one. A method call is
  undone when it is dropped (1.1b, R3: `run_method`'s record).
- **The buffers of a call.** `pdlang_ext_call_f` copies its floats into a stack array of `PDLANG_EXT_CALL_MAX` (256) `t_atom`
  and runs nothing for a longer call; the compiler refuses a message that would call a method with more floats
  (`EXT_CALL_MAX_FLOATS`, `PD_EXT_LIST_REFUSAL`). The outlet hook passes at most `PDLANG_EXT_OUTLET_MAX` (64) floats of a
  message, and passes its atoms, not whether the external called `outlet_float` or `outlet_list` (Pd's `pd_defaultlist`
  treats a list of one float as a float downstream too).
- **A write into an inlet.** A method index from `PDLANG_EXT_INLET_METHOD` (`1 << 30`) on is a write into inlet `method -
  PDLANG_EXT_INLET_METHOD`: `pdlang_ext_call` sends the float to that inlet as a `float` message, so a `floatinlet_new` inlet
  stores it in the object's slot and a signal inlet takes it as its scalar (what the fill of a `k` inlet reads, 1.4) (the
  queue's `EXT_INLET_METHOD` is the same number, 2.6).
- **A message into a proxy inlet.** A method index `PDLANG_EXT_INLET_METHOD + ((m + 1) << PDLANG_EXT_PROXY_SHIFT) + k`
  (the shift 8: an inlet below 256, the runtime's 64) calls method `m` (0..=4 the slots, `5 + i` the table's `i`-th entry,
  as for the instance) of the proxy class on inlet `k`'s destination with the call's floats, as Pd's `inlet_list` /
  `inlet_anything` hand an inlet's message to `pd_typedmess` of its destination; the call runs nothing (`result` 0) when
  inlet `k` is no proxy inlet or `m` is past the proxy class's methods. The plain `INLET_METHOD + k`, with no method bits,
  stays the float write above, so the encoding needs no ABI version: the lowering passes the index through untouched.
  The describe build prints `proxy_class <k> <name>` and `proxy_methods <k> <methods>` for each proxy inlet `k` (the
  `methods` line's form), which the generator writes as the descriptor's `proxy_inlets` (2.3).

### 2.3 The descriptor

1.4. The compiler reads descriptors through `crates/pdlang-control/src/control/ext.rs` (new: parse, validate, the class table;
no LLVM, so `tests/tools/check_layers.py` is unaffected), builds the patch's list of external boxes (`ext_boxes`, `control/ext_q.rs`:
instance, class, constant creation atoms, the size rule evaluated), makes the front end know the class (the driver leaves
the descriptor classes out of its unknown-class diagnostics in libpd / pdlang mode, `driver/mod.rs` `class_diagnostics`),
and gives each node its let shape. A descriptor class is consulted in `libpd` / `pdlang` mode only; in
`hvcc` mode the class is refused as before.

**The format.** A descriptor's optional `format <n>` line names the descriptor format it is written in; with no such line
it is format 1, the format of every descriptor the generator writes without a `flags`, `heap_args`, `heap_sr`, `tables`,
`close_sends`, `leaks`, `needs`, `heap_pow2`, `aliases`, `fft_points`, `words`, `heap_shape`, `letshapes`, `listsends`,
`symatoms`, `outshapes`, `echoparts` or `stored` line. The compiler reads formats 1 to its newest (`FORMAT_MAX`, 24), and
pairs each key with the format that introduced it (`KEYS`, one table): format 2 added `flags`, format 3 `heap_args`,
format 4 `heap_sr`, format 5 `tables`, format 6 `close_sends`, format 7 `leaks`, format 8 `needs`, format 9
`heap_pow2` (and the `flags` line's `hangs` entry, which the parser refuses in a descriptor of an earlier format), format 10 `aliases`, `fft_points` and
`words` (and the `tables method <selector>` form and a `flags` entry's `ilog2` rule), format 11 `heap_shape`, format 12
`letshapes` and format 13 `listsends` (both 2.11), format 14 the `tables method <selector> atoms <k>...` form
(docs/DESIGN-extra-bonk-pique.md 5.5, P1), which an older reader would refuse as an unknown key, but whose
`format` line it refuses first, and format 15 `symatoms` (2.12), the same way. The rest are 2.13's: format 16
`outshapes`, format 17 its given selector, format 18 a `symatoms` slot's `*`, format 19 `echoparts`, format 20 `stored`,
format 21 `echoparts`' `*` and `whole` and the `stored bang` line, format 22 a `symatoms` `list` or `anything` slot
beside a `listsends` rule that places the atoms, and format 23 an `echoparts` line beside a `listsends` entry of the
`list` method. Format 24 is 1.4's `variadic table` row with parts or a `*`.
The `format` line is read first,
wherever it stands: a value above the newest is refused before any other key is looked at, ``descriptor of `<class>`: key
`format`: format <n> is newer than this pdlang reads (<newest>): a newer pdlang reads it``, so a descriptor written for a
newer pdlang names its format rather than the first key that format added; a value that is not a positive integer is
refused as a malformed value, and a key of a later format than the descriptor declares by name. The format moves when a key
is added whose meaning an older reader would miss; the generator writes the `format` line only for a descriptor that uses
such a key (`ext_descgen.py` `LATER_KEYS`, the keys of formats 2 to 20 above, and a constant per form of a line that an
older reader of its key refuses or misreads, `HANGS_FORMAT` to `SYMATOMS_DEALT_FORMAT`; a key the generator writes
before the reader's `KEYS` table holds it is listed in `UNREAD_KEYS`, none today). It is apart from the `pd` line, which names the
runtime the measurements were made with and does not move with the format.

The parser refuses, with a text naming the class and the key, a missing, repeated or unknown key, a malformed value, a `pd`
line other than `0.56-5 f009fd8d extrt 1`, `alloc_in_perform yes` and a `variadic` other than `none` and a `table` (1.4: a
table whose first row is not the `inlets` / `outlets` lines, or two of whose rows one instance would match, is refused too).
`SizeRule::eval` refuses
a size rule's argument that is missing, a symbol or negative, and a size that is negative or does not fit 32 bits.
`ExtClass::check_creation` is Pd's `pd_typedmess` marshalling for the object maker: each argument of the type `class_new`
listed, a required one present, a float where a symbol is wanted only as 0 (an unfilled `$`); a box that fails is refused with
Pd's reason (Pd posts `bad arguments for message '<class>' to object 'objectmaker'` and does not create it). Arguments past
the last type are never looked at, so they are accepted and dropped (`[peakamp~ 1 2]` drops the `2`, as Pd does); an
`A_GIMME` constructor is handed every atom. A box's atoms reach the constructor as Pd's binbuf holds them, floats and
symbols in order: `pdlang_ext_new_floats` for a box of floats, `pdlang_ext_new_atoms` (docs/STATE-ABI.md) for one with a
symbol, the symbols the module's constant texts (the loader's realisation: `$0-x` is `1001-x`, an abstraction's `$1` its
instance's argument), interned by the runtime's `gensym`. `ExtClass::symbol_args_refusal` refuses a symbol at or before an
atom a positional rule reads as a float (an `inlet_scalars` `arg<j>` entry, any symbol for `arglast`, a `letvalues` entry, a
`multiout` `arg<i>` entry), because the generator measured those rules with float atoms and a flag before the atom moves
the value the constructor reads (`autofade~ lin 10 2`).

An outlet token is `c:<type>`, the type the constructor gave `outlet_new`; a `list` outlet carries its length, `c:list<N>`, 1
to 64 (`LIST_OUTLET_MAX`, the runtime's outlet hook): the generator (`ext_descgen.py` `list_outlets`) writes it from the atom
count of every message the class sent out of the outlet while `measure_sends` probed it, and refuses the class, naming the
outlet, when that count is not one constant; the reader refuses `c:list`, `c:list0`, `c:list65` and `c:list02` by name. An
untyped outlet (`outlet_new(.., 0)`, `c:anything`) that sent one atom for every call whose message carried at most one is
written `c:list1` (`scale`); a class with a `list` method and a `c:list1` outlet sends a list as long as the one it got
(`ExtClass::sends_the_list_it_got`), so the queue refuses a list of two or more floats into it (`PD_EXT_LONG_LIST_REFUSAL`).
A float outlet (`outlet_new(.., &s_float)`) out of which the class sends lists (`outlet_list`, ELSE's `noteinfo`) is written
by what it sends: `c:list<N>` when every message from it has the same N >= 2 atoms; one that also sends a bang, a float or a
list of another length is refused, naming the outlet and the lengths. A bang outlet (`outlet_new(.., &s_bang)`, `c:bang`:
ELSE's `chance` and `tempo`) sends no atom (`outlet_bang`); the queue sends a bang downstream of it; one out of which the
class sent atoms while it was probed is written by what it sends, as an untyped one is: `c:list1` when it sends one atom
for every message of at most one, else `c:anything` (ELSE's `changed` sends the message it got out of its bang outlet when
it is the last one again, which the repeated first probe shows: `c:anything`, so a connection from it is refused, below). A list
outlet (`outlet_new(.., &s_list)`) that sends lists of differing lengths, one atom for every call whose message carried one,
is written `c:list1` as an untyped one is (`op`, `changed`). A connected outlet of
any other type (`c:anything`, `c:symbol`) is refused (`PD_EXT_OUTLET_REFUSAL`).

**`proxy_inlets`** (optional, before `sends`; absent when the class makes no proxy inlet). One entry per proxy inlet (2.2),
`<inlet>=<proxy class>:<method>,<method>...`: the inlet (a `c` one, which forwards every message), the proxy class's name
(escaped as a selector is, below: `op\x20proxy`) and its methods as the `methods` line writes them. ELSE's `pack2`:
`proxy_inlets 0=pack2-inlet:float,symbol,list,set(g) 1=pack2-inlet:float,symbol,list,set(g)` (its main inlet is a proxy
too, `CLASS_NOINLET`). `control/ext.rs` refuses an inlet past the class's, one that is not a `c` inlet, one listed twice and
a malformed entry. The class's `sends` line then also holds `<inlet>:<selector>=...` entries, one per proxy method, measured
as the class's own are (the generator probes each through the proxy inlet). The queue (2.6) resolves a message into a proxy
inlet against the proxy class's methods with Pd's rules (a proxy class has no `obj_list`, so a list it has no `list` or
`anything` method for is Pd's no-method post) and calls it with the proxy method index above; the counts (1.1a) add one
class per distinct proxy class and one inlet record per proxy inlet (the main one too, when it is a proxy).

**`multiout`** (optional, before `letvalues`; written only for a class its library's manifest lists under `multiout`). Pd gives a class's
signal outlets as many channels as its `dsp` method passes `signal_setmultiout`; pdlang's signals have one, and the
externals runtime's `signal_setmultiout` with another count only sets the instance's refusal and posts (2.2), at run time,
where nothing can refuse the patch any more, so a class that Pd makes multichannel for some creation atoms or messages
would compile and differ from Pd. The line names those shapes, measured by the generator (`ext_descgen.py`
`measure_multiout`) with the instance made as a compiled patch makes it (`newlets`, every signal inlet unconnected) and
0 to 3 float atoms: `args=<n>` when creation atoms holding more than n floats make the output multichannel,
`m:<selector>=<n>` for each method whose message of more than n atoms does at the next `dsp` (a class asks for one with
`canvas_update_dsp`, which the runtime does not run: the generator runs `dsp` again), and `unconnected=<k>` first when a
mono signal into signal inlet k alone gives each of those shapes one channel. ELSE's `ffdelay~` takes one channel per
leading float and per atom of a `time` list, unless a signal reaches its right inlet (`Source/Audio/ffdelay~.c`
`ffdelay_dsp`): `multiout unconnected=1 args=1 m:time=1`. The compiler refuses, naming the class, the box and the count,
an instance with more float creation atoms than `args` (`ext_boxes`, every route: the static schedule's, the queue's and
`dev queue-diag`, reached or not) and a message of a listed method with more atoms than its `n` (the queue's call,
`pd_ext_q`; every message the queue sends has its atom count at compile time, a `time $1 5` too), each only while no
signal edge reaches inlet k (the rule the lowering passes the runtime its `s` / `k` inlet kinds by). Every float atom
counts, so a flag's value does too: `ffdelay~ -size 100 10` is refused though Pd's has one channel. A message that would
bring the count back to one afterwards (a float into `ffdelay~`'s right inlet, a one-atom `time`) does not lift the
refusal. The reader refuses an inlet that is not a signal one, a selector that is not a method or is listed twice (per
form), an `arg<i>` given twice, a line with no `args`, `arg<i>`, `m:` or `v:` entry and the line on a class with no
signal outlet. The generator probes only the classes the
manifest lists; ELSE's lists every class a probe of all of them showed multichannel for two or more float atoms, 60 in
all: the oscillators and noises whose `list` sets one frequency per channel (`saw~`, `sine~`, `lfnoise~`, the seven
`bl.*`, `gendyn~`, ... 40 classes: `unconnected=0 m:list=1`, a signal into the left inlet giving Pd's output that
signal's one channel), `formant~`, `paf~` and `vosim~` (`m:list=1` with `m:cf=1`, and `m:bw=1` for the first two), the
filters whose `freq`, `reson`, `slope`, `db`, `attack` or `decay` list sets one coefficient per channel (`bandpass~`,
`lowshelf~`, `formlet~`, ... 12 classes: `m:freq=1 m:reson=1` and the like), `tempo~` (`m:tempo=1 m:set=1 m:swing=1`),
`get~` (`args=1 m:list=1`), `mtx.mc~` (`args=1`), `op~` (`unconnected=1 args=1`) and `ffdelay~`. Every float counts the
other way too: `mtx.mc~ 2 1` (two inputs, one output) is refused though Pd's output has one channel.

A shape whose channel count is one atom's value has value entries, probed with one atom of each of 1 to 4: `arg<i>=<n>`
when creation atom i (after i atoms of 1) above n makes the output multichannel, `v:<selector>=<n>` for each method whose
first atom above n does, and `vunconnected=<k>` (after `unconnected`, or first) when a mono signal into signal inlet k
gives each value shape one channel. The value shapes have a condition of their own because a class may take one shape's
count from its input and not the other's: ELSE's `dust~` takes its `list`'s channels only with nothing into its inlet
and its `ch` always (`Source/Audio/dust~.c` `dust_dsp`): `multiout unconnected=0 m:list=1 v:ch=1`; `brown~`'s
`vunconnected=0 v:ch=1`, `repeat~`'s `arg0=1 v:float=1`. The compiler refuses, naming the class, the box, the argument
or method and the value, a creation atom above its bound (`ext_boxes`, every route) and a message of a listed method
whose first atom is a constant above its bound or a run-time value (the queue's call: a `QV` local, which pdlang does
not bound), each only while no signal edge reaches inlet k of `vunconnected`; a value is compared before Pd truncates
it, so `repeat~ 1.5` is refused though Pd's has one channel, and a value of 1 builds. ELSE's manifest lists the 19
classes a probe of all of them showed multichannel for one value above 1: `ch` into `white~`, `pink~`, `brown~`,
`lfnoise~` and 10 more noises (`v:ch=1`), `n` into `group~`, `xgate.mc~` and `xselect.mc~` (`v:n=1`; `arg0=1` for the
first two), `outs` into `mtx.mc~` (`v:outs=1`, and `arg1=1` beside its `args=1`) and a float into `repeat~` (whose
float method the queue does not call: the entry names the shape; pdlang-else's `docs/INVENTORY.md` names each class).

A creation flag that takes a list of floats has an entry of its own: `f:<flag>=<n>` when the flag followed by more than
n floats makes the output multichannel, probed for each flag of the class's manifest `ctorflag` lines with 1 to 3
floats after it, and only for a class with no `args` entry (which counts a flag's floats among the others). ELSE's
`wavetable~` and `wt~` take one channel per frequency of `-mc 220 330` as of a `list 220 330`: `multiout unconnected=0
m:list=1 f:-mc=1`; the compiler refuses the box, naming the flag and its count of floats, while no signal reaches
inlet k of `unconnected`.
A creation flag `-<sel>` of a `v:<sel>` entry sets what the method does (`white~ -ch 2` is `white~`'s `ch 2`,
`xselect.mc~ -n 2` its `n 2`): `ExtClass::multiout_args_refusal` refuses the flag followed by a float above the entry's
bound or by no float, naming the entry, and builds `-ch 1`; a flag of no entry (`-seed 1`) builds.

**`letvalues`** (optional, after `multiout`; written only for a class its library's manifest lists under `letvalues`).
The lowering builds only the lets of the `inlets` / `outlets` lines, which the generator measured at the first vector,
and a constructor that makes its inlets and outlets from a creation value makes others for another value: ELSE's
`xfade~ 2` has five signal inlets and two outlets where `xfade~` has three and one (`Source/Audio/xfade~.c`
`xfade_new`), so with `variadic none` it compiled with the default lets, dropped the connections to its second outlet
and differed from Pd. The line lists, per float creation atom the constructor sets the lets from, the ranges of values
that give the lines' lets, `arg<i>=<range>[,<range>...]`, each range `v` (one value), `<b`, `<=b` (no lower bound),
`a..<b`, `a..<=b`, `a<..<b` or `a<..<=b` (`ExtClass` `LetRange`), ascending and disjoint. The generator
(`ext_descgen.py` `measure_letvalues`, the instance made with `new` and described before any `dsp`) measures each of
the first three float atoms, the atoms before it 1, on a grid: each integer k from -2 to 8, k - 2^-8 and k + 2^-8, and
-100. A constructor that truncates its value (`(int) f`) has the same lets on each [k, k+1), one that compares the
float itself (`i < n`) on each (k, k+1]; so the lets at k + 2^-8 and k + 1 - 2^-8 stand for the whole open piece
between two integers, those at -100 and -2 - 2^-8 for everything below -2, and the integer's own lets say which piece
it belongs to. A class whose lets differ inside a piece, or whose integer has lets of neither neighbour (the last, 8,
aside: nothing above it is measured), is refused: the grid cannot place its steps. The pieces with the lines' lets,
joined, are the entry's ranges, the last one ending at 8 at most (nothing past the grid is claimed); an atom no value
gives those lets at, or every value does, is no entry (the argument count sets them there: the manifest's vectors make
a `variadic table`). ELSE's `xfade~` is `letvalues arg0=<2` (`xfade_new`: `channels = (int) f1`, below 1 is 1),
`spread~` `arg0=<3 arg1=<3` (values below 2 are 2, `spread_new`), `autofade2~` `arg2=<2` (after the fade-in and
fade-out times), `xgate2~` and `pan~` `arg0=<=2` (a float outlet count, below 2 is 2, and the outlet loop runs while
`i < n`, so 2.5 makes three), `select~` `arg0=2..<3` (below 1 is one signal inlet), `listspread` `arg0=<1,2..<3` (1
makes one outlet, below 1 two). `ExtClass::check_shape` refuses, after the table's check and naming the class, the box,
the argument, the value and the line with its ranges in words (`lists only values below 2 there`), an instance whose
atom of an entry is a float in none of the entry's ranges (`xfade~ 2`, `xfade~ 2.5`; `ext_boxes`, every route, reached
or not, and the queue's call), and builds one whose value is in a range (`xfade~ 0`, `xfade~ 1.5`, `rotate~ -1`, which
Pd clips or truncates to the lines' lets); an instance with fewer atoms has the lines' lets and builds. A value is
compared as Pd's box holds it, rounded to a 32-bit float. An instance with a symbol at or before the entry's atom is
refused by `ExtClass::symbol_args_refusal` (its atoms sit at other positions than the probes'). The reader refuses
an entry that is not `arg<i>=<range>[,<range>...]`, a range that is not one of the forms above with finite bounds or
is empty (`2..<2`, `3..<=2`), ranges not ascending and disjoint, entries not ascending by atom and, for a typed
constructor, an atom that is not one of its `A_FLOAT` / `A_DEFFLOAT` arguments. ELSE's manifest lists 20 classes: the 18 a
probe of every described class (0 to 3 float atoms, and each value 1 to 4 of the first three) showed with other lets
at a value, `xfade~`, `rotate~`, `spread~`,
`mtx~`, `select~`, `unmerge~`, `xgate2~`, `xselect2~`, `pan~`, `autofade~`, `autofade2~`, `delace`, `shift`, `unmerge`,
`selector`, `robin`, `router`, `listspread`, and `xgate~` and `xselect~` (`arg0=<2` each: an outlet, or an inlet, per
channel); the 6 whose argument count sets their lets (`chance~` and `chance`, an
outlet per probability; `match~` and `routeall`, one per value and one more; `limit`, `pack2`) have a `variadic table`,
which refuses a count no row has: the rows of the five other than `limit` have parts and build (1.4), and `limit`'s, of 0
to 2 atoms, has none, so its row of other lets is refused.
Only `select~` of these calls `signal_setmultiout` (its outlet takes the selected input's channels, one in pdlang's
build); none needs a `multiout` line. `ext_descgen.py --survey --manifest M --desc-dir D` checks a library's
descriptors against this: it creates each described class at 0 to 5 float creation atoms and at each value 1 to 4, 0,
-1, 0.5, 1.5 and 2.5 of its first five (the atoms before it 1), and prints each class with a shape `check_shape` builds
(its `variadic table` and its `letvalues` line read back by `parse_letvalues`, the inverse of `letvalue_ranges`)
whose lets are not the lines', or whose constructor crashes, then a summary line. Over ELSE's descriptors it names
only `rand.hist`, whose constructor crashes under the runtime at `rand.hist 1 1 -1` (in vanilla Pd at any weight of
-1 or below when the weights do not sum to 0; the ELSE repository's docs/INVENTORY.md has the rule); over cyclone's,
no class. The design that lowers the other values, from a measurement of each class's lets at every grid value and
a census of the refused boxes, is 2.11; its `letshapes` line (format 12, after `letvalues`, written only for a class
its library's manifest lists under `letshapes`) holds those lets per row of values, which the reader reads
(`ExtClass::box_lets`) and `check_shape` builds (2.11, build steps 2 and 3). Its `listsends` line (format 13, after
`letshapes`, written only for a class its library's manifest lists under `listsends`) holds, for a class that sends the
list it got, what a float or a list of any length sends, one rule per method (2.11, *Lists: the design*), which the
reader reads (`ExtClass::list_sends`, `ListRule::calls`) and no consumer reads yet.

**`msgheap`** (optional, last; written only for a class its library's manifest names on a `msgheap` line). The heap a
message method takes past the constructor's (1.1b, O1), one entry per such method in the order of `methods`, joined by
` ; `: `<selector> <rule> <kind>`, or `<selector> <rule> <kind> sr`. The rule is `heap_ctor`'s grammar over the
message: `arg<i>` its float atom `i`, `count` the number of its atoms. The kind is `peak` for a method that resizes what
it holds (a second call takes nothing more): the rule is then the instance's whole heap after one call, the
constructor's blocks included, so a box needs the largest over the constant messages that reach it, never less than
`heap_ctor`; or `each` for one that keeps more at every call (a block it never frees): the rule is what one call adds,
counted once per call. `sr` marks a rule whose argument is a duration whose sample count grows with the sample rate: the
rule is the one at 48 kHz (`MsgHeap::SR`), and a rate R evaluates it at `ceil(ceil(a) * R / 48000)` for the argument
a. pdlang sets the rate at run time and carves the heap at build time, so the evaluator takes R from
`--max-sample-rate` (docs/CLI.md, default 96 kHz), the rate the build is sized for. Every argument is rounded up to an
integer before a rule is evaluated (the classes truncate it, `mov.avg~`'s `(unsigned int)f`, or round it up,
`allpass.rev~`'s `ceil`), so a rule that grows with its argument is an upper bound: exact at whole arguments, and with
`sr` exact at whole milliseconds at 48 and 96 kHz, otherwise above the need by less than (1 + R / 48000) times the slope
(2,304 bytes for `allpass.rev~` at 96 kHz; at 44.1 kHz its `size 10` needs 8,176 bytes and the rule gives 8,816). A rule
measured at one rate without the term would give `allpass.rev~` half its need at 96 kHz (`size 10`: 16,496 bytes against
8,816), and one measured at 96 kHz twice its need at 48 kHz, the rate of an OWL pedal. `control/ext.rs` reads the line into
`ExtClass::msgheap` (`MsgHeap`) and refuses, naming the class, the key and the entry, a selector that is not one of
`methods` or is listed twice, a rule `SizeRule::parse` does not read, a kind other than `peak` and `each`, an entry of
fewer than three words and `sr` on a rule with no argument (`const`, `count`). The line is format 1, as every optional
key but `flags`: a reader that does not know it refuses the descriptor by name (`unknown key`), so none misreads it. A box's heap
is these rules over the constant messages the patch sends the method (`ExtClass::box_heap`, `MsgHeap::eval`: 1.1b, step
4), never less than `heap_ctor` and `heap_msg` (`ExtClass::instance_heap`, a box with no such message).

The generator (`ext_descgen.py` `measure_msgheap`) takes a manifest line `msgheap <class> <selector> <vector>;<vector>...`
per method (a vector `-` is the message with no atom, a word `<k>*<atom>` k copies of the atom) and, for each vector,
makes a fresh instance (the class's first creation vector, or the atoms of a `msgheap-state <class> <atoms> , <message>
...` line, whose messages it sends first: `limit 10 , bang`, a `limit` closed by a first message, the only state in
which it stores, and grows for, the next one), runs `dsp` and sends the message three times, reading the runtime's
`heap_hi` (the heap's extent, so a `realloc` that moves its block counts the old block and the new one) after each: a
second and third call that take nothing make `peak`, three equal steps `each`, a first call that takes nothing past the
instance's heap or other steps are a refusal naming the message. It fits the values with `heap_ctor`'s `fit_rule` (a
refusal naming the class and the method when no rule fits), at 48 kHz and at 96 kHz: the same rule at both is written
as it is, one of the same argument with twice the slope and the same offset gets `sr`, any other is a refusal. A vector
of more than 64 atoms, the most the driver's `msg` command passes, is refused rather than measured cut. ELSE's manifest
names the six classes of 1.1b's table: `mov.avg~` `size arg0 * 8 + 64 peak` (`size 200;400;1000`), `mov.rms~` the same
(`size 2000;4000;8000`, past its default of 1,024 samples), `allpass.rev~` `size arg0 * 768 + 1136 peak sr` (`size
10;30;100`: two buffers of 8 bytes a sample, the 64-sample ones held while they are reallocated), `sequencer~` and
`impseq~` `set const 4112 each` (`set 5 6 7;1;-`, and `1 0 1;1;-`), `limit` `list count * 16 + 16 peak ; anything count *
16 + 16 peak` (lists and messages of 40, 48 and 64 atoms after `limit 10 , bang`: `limit_anything` reallocs for both).
The methods that take nothing were read in the C: `mov.avg~` / `mov.rms~` `n`, `allpass.rev~` `gain`, `sequencer~` /
`impseq~` `goto` (the last measured too: no growth).

**`leaks`** (optional, after every other key; format 7; written only for a class its library's manifest names on a `leak` line). A
method that takes a heap block on each call and never frees it, once a creation flag or a message has turned that on:
no fixed heap serves it, and the call the heap drops is past the runtime's record (1.1b), so the box is refused rather
than sized. The value is `<trigger> <call>` entries joined by ` ; ` (`envgen~`: `-suspoint attack ; suspoint attack`,
the sustain point after which each attack keeps the release segments' block, `envgen_attack`). A trigger `-<word>` is a
creation flag: `ExtClass::leak_flag_refusal` refuses a box whose atoms hold that flag followed by anything but the float
0 (the class's own default, no leak); any other trigger is a method, and `ExtClass::leak_msg_refusal` refuses a message
of that selector into the box, a constant one or one the queue resolves at run time (`pd_ext_q`). Both refuse on every
route (`ext_boxes` and `pd_ext_q`, id `LEAK_REFUSAL`) with a text naming the call, the trigger and why. The parser
refuses, naming the class and the entry, an entry that is not two words, a call or a method trigger that is not one of
the class's methods, a trigger that is neither a flag nor a method, and a trigger listed twice. The generator
(`ext_descgen.py` `measure_leaks`) takes a manifest line `leak <class> <trigger> <value> [, <message>]... , <call>`:
on a fresh instance it sends the trigger (a flag as a creation argument, a method as a message) and the messages, then
the call three times; the entry is written when each call takes the same bytes again, more than none, and the class is
refused, naming the trigger, when the steps differ or (without the trigger) the call grows the heap anyway, which is a
`msgheap` line's job.

**`needs`** (optional, last; format 8; written only for a class its library's manifest names on a `needs` line). The class
reads what a function of its library's shared code makes, and neither its setup nor its constructor calls that function:
ELSE's `xmod~` reads buffer.c's sine table (`read_sintab`), which `init_sine_table` makes in the setups of `fm~`, `pm~`,
`sine~` and others. Pd links a library's classes into one binary, so a box of one of those classes makes the table for
every class; with none, `xmod~` reads a null table and crashes Pd. pdlang's module calls the setups of every class of the
patch before any constructor, so a patch with a maker box runs as Pd does. The value is `<function> <class>...`, the
classes whose code reaches the function. `ExtClass::needs_refusal` refuses, in `ext_boxes` (the compile, `dev queue-diag
--all` and `blockers.py`), the first box of such a class in a patch with no box of one of them, naming the class,
the function, the number of makers and the first three: `` `xmod~` reads the table `init_sine_table` makes (its
descriptor's `needs` line), which its own code never makes, and no box of the patch is of one of the 27 classes that make
it (`balance~`, `fbsine~`, `fm~`, ...), so the C external would read a missing table; it is not lowered in libpd / pdlang
mode ``. `dev route` prints the control route, which for a patch on the static route or none runs no box check of a C
external: as for the other descriptor refusals, it says `static` or `none` there. The parser refuses a function that is
not a C name and a line with no class. The generator (`ext_descgen.py`) takes a manifest line `needs <class> <function>`:
it runs the function before the class's setup in its probes (the driver's setup list), and `needs_makers` lists the other
classes of the manifest whose object, with the shared objects it reaches, calls the function (only a source whose text
names it is compiled); a line no other class answers is refused.

**`flags`** (optional, after `msgheap`; format 2; written only for a class its library's manifest names on a `ctorflag`
line). What a creation flag does that the float creation vectors do not show: `heap_ctor` is fitted over the manifest's
vectors, and a flag's float can grow the constructor's allocation past it (`rand.hist -size 1000` allocates two arrays
of 4 bytes an element, 8,000 bytes, where `heap_ctor` is `const 1024`, its default of 128 elements). Entries joined by
` ; `, in the manifest's order:

- `<flag> heap <rule>` or `<flag> heap <rule> sr`: the instance's whole heap after its constructor, `dsp` and 16 ticks
  with the creation atoms `<flag> <v>` alone is the rule over `v` (`arg0`; `const N` or `arg0 * c [+ d]`, `heap_ctor`'s
  grammar), `sr` as a `msgheap` rule's (the float a duration: `ffdelay~ -size <ms>`, `-size heap arg0 * 192 + 4144
  sr`), every float rounded up (`MsgHeap::eval`);
- `<flag> refused`: with the flag the instance has other lets than the first vector's, or, for a class with a `sends`
  line, other `sends` or outlet tokens (`rand.f -n 3`: a bang sends a list of three floats from its float outlet, which
  the lowering's arm for a `c:float` outlet does not take);
- `<flag> hangs` (format 9): with the flag the constructor never returns (ELSE's `fdn.rev~` reads `-exp` without moving
  past it, so its loop over the creation atoms never ends, in Pd too); `ExtClass::ctor_heap` refuses the box wherever
  the flag stands, before any heap rule, code `class-not-lowered` (``has the flag `-exp` at creation argument 2: with
  it the constructor of `fdn.rev~` never returns``). The generator writes it from a manifest line `ctorhang <class>
  <flag>` (`measure_ctorhang`: the instance made with the first vector's atoms and the flag must still run after
  `CTORHANG_SECONDS`, 10 s; one that returns is refused naming the flag);
- `<a> <b> pair A B C D`: two flags of `heap` entries given together, the heap `A x y + B x + C y + D` for the floats
  `x` after `<a>` and `y` after `<b>` (`rand.hist`'s `-eq` fills a table of `eq` entries per element: `-size -eq pair 4 8
  0 0`, so `rand.hist -seed 1 -size 1000 -eq 1` takes 12,000 bytes).

A box's constructor heap (`ExtClass::ctor_heap`) is the largest of `heap_ctor` over its atoms, each `heap` entry over the
float after its flag (a flag given twice at its larger float), and, when the atoms hold two flags of `heap` entries,
their `pair` entry, each at `--max-sample-rate` (an upper bound: `-eq 2` alone, measured at the default size, gives 2,048
bytes where the pair gives 1,600 at size 100). It is what `pdlang_heap_size()` counts for the box with `heap_msg` and the
`msgheap` rules (`ExtClass::box_heap`, `ExtClass::instance_heap_at`). Refused by name: a flag of a `heap` entry with no
float after it (``has the flag `-size` with no float after it at creation argument 0: the heap of `rand.hist` was
measured with `-size <float>` only``), two flags of `heap` entries with no `pair` entry (``measured them one at a
time``), three of them, a rule's size past 32 bits, and a `refused` flag wherever it is (`symbol_args_refusal`: ``has
the flag `-n` at creation argument 2: with it the constructor of `rand.f` makes other lets, or its outlets send other
messages``). A flag the line does not name keeps lowering as it did (`-seed`, `-u`). The parser refuses, naming the
class, the key and the entry, a word that is not `-` and one more character, a flag or a pair listed twice, a `heap`
rule other than `const N` or one over `arg0`, `sr` on a `const` rule, a pair whose flags have no `heap` entry before
it, a coefficient that is not an integer and an entry of another shape.

The generator (`ext_descgen.py` `measure_flags`) takes a manifest line `ctorflag <class> <flag> <value>;<value>...` per
flag and, for each value, makes the instance with `<flag> <value>` alone: other lets or sends at any value make
`refused` (`flag_lines_differ`); otherwise it fits the heaps (`flag_heap`) with `fit_rule` at 48 and 96 kHz, `sr` as for
`msgheap` (`sr_suffix`), and writes no entry for a `const` rule no larger than the first vector's heap (the flag sizes
nothing). For each two flags it wrote `heap` entries for, it measures the grid of their values together and writes the
`pair` entry when the same integers fit every point at both rates (`fit_pair`); otherwise none, so pdlang refuses the
two together. ELSE's manifest names the `-size` of `comb.rev~`, `fbdelay~`, `fbdelay2~` and `ffdelay~` (`1000;2000;4000`
ms, past the 48,000-sample buffer `fbdelay~` keeps whatever its size, so the rule is an upper bound below 1,000 ms),
`mov.avg~` and `mov.rms~` (`100;1000;3000`), `rand.hist`'s `-size` and `-eq`, and the `-n` of `rand.f` and `rand.i`
(both `refused`). `comb.rev~`, `fbdelay~` and `fbdelay2~` take a flag only before their floats, where
`symbol_args_refusal` refuses it already (their `inlet_scalars` read `arg0`), as it does `balance~ -mc` and
`pan4~ -mc`; every other ELSE class whose source parses `-ch`, `-mc` or `-n` has a `multiout` line.

**`heap_args`** (optional, after `flags`; format 3; written only for a class whose manifest vectors measure a sizing
float creation atom). The creation-atom heap rule: what a float creation atom does to the heap that one `heap_ctor` rule
over every vector does not fit (`mov.avg~ 5000` takes 40,064 bytes, its `heap_ctor` with no atom `const 864`; the C
externals library build, whose `malloc` and `realloc` are the runtime's, ran out of heap without it, `pdlang: mov.avg~
heap full (40016 bytes requested), call abandoned`, while the default build's C, compiled with libc's allocator, did
not). Entries joined by ` ; `, ascending by atom, each atom once:

- `arg<i> heap <rule>` and `arg<i> heap <rule> sr`: the instance's whole heap after its constructor and `dsp` with the
  float `v` at creation atom `i` is the rule over `v` (`const N`, or `arg<i> * c [+ d]` with `c` of 0 or more), `sr` as a
  `msgheap` rule's (a duration: `comb.rev~`'s `arg0 heap arg0 * 768 + 80 sr`).
- `arg<i> upto V heap const H`: a size no one rule follows (the C caps it, or it grows other than linearly): `H` is the
  largest heap measured, at values up to `V` (`allpass.filt~`'s `arg0 upto 100000 heap const 10288`, its sections capped
  at 64).

A box's constructor heap (`ExtClass::ctor_heap`) takes, beside `heap_ctor` and the `flags` entries, each entry over the
largest float atom from position `i` on, rounded up and scaled to the build's `--max-sample-rate` as a `msgheap` rule
(`MsgHeap::eval`); no float there, or only negative ones, adds nothing (`heap_ctor` holds the class's default). The
largest float is an upper bound where a flag stands before the atom or the class takes a later float as the size
(`mov.avg~ 10 5000` sizes 5,000 samples, ELSE's loop keeping the last). Refused by name: a float past an entry's `upto`
(``creation argument <k> (<v>) sizes the heap of `<class>`, which its descriptor's `heap_args` line measured from 0 to
<V> at creation argument <i> on, so it is not lowered in libpd / pdlang mode``), and a size past 32 bits. The parser
refuses a malformed entry, a rule that reads another atom or has a negative slope, `sr` on a `const` rule, and entries
out of order, naming the class, the key and the entry.

The generator (`ext_descgen.py` `measure_heap_args`) writes the line where `fit_rule` over every vector fails and the
row holds the empty vector and vectors that differ at one float atom alone: `heap_ctor` is the empty vector's heap, and
the others' heaps (`flag_heap`) are fitted over that atom at 48 and 96 kHz, `sr` when the slope doubles (`sr_suffix`).
An affine rule's offset is raised to cover what the 15 values past the largest measured one take at both rates
(`HEAP_ARGS_SLACK`: the runtime gives out 16-byte units, so `c * x` rounds up by another amount at each `x`); where no
rule fits at a rate, it writes the largest heap measured `upto` the largest value. Each vector's heap is checked
against the larger of `heap_ctor` and the entry. ELSE's manifest measures `mov.avg~` and `rand.hist` / `rand.u`
(`-;1000;3000;5000`), `mov.rms~`, `rms~` and `vu~` (`-;2000;3000;5000`), `comb.rev~`, `allpass.rev~`, `fbdelay~`,
`fbdelay2~`, `ffdelay~` and `mtx.mc~` (`-;1000;2000;4000`, the delays `sr`), `limit~`'s atom 1 (`-;0 1000;0 2000;0 4000`,
`sr`) and `allpass.filt~` (`-;10;1000;100000`, `upto`); a probe of every described class at one float of 1 to 5,000 in
each of its first four positions found no other class whose float creation atom sizes its heap past its descriptor's
rules (the others' larger heaps come with lets their `letvalues` or `variadic table` refuse, or a constructor that
refuses the float) but `op~`, which copies its float arguments: its vectors `-;1;1000` fit `heap_ctor count * 16 + 16`.

**`heap_sr <D>`** (optional, after `heap_args`; format 4; written only where `D` > 0). The sample-rate heap rule: the
heap `heap_ctor` gives, measured at 48 kHz, grows by `D` bytes per 48 kHz above 48 kHz (a default buffer of
`ms * sr / 1000` samples: `comb.rev~` takes 768,080 bytes at 48 kHz and 1,536,080 at 96 kHz with no creation atom,
`heap_ctor const 768080`, `heap_sr 768000`). A box's constructor heap (`ExtClass::ctor_heap`) at the build's
`--max-sample-rate` R takes `heap_ctor` plus `ceil(D * (R - 48000) / 48000)` for R above 48 kHz and `heap_ctor` alone at
or below it (an upper bound there), before the larger of that, the `flags` entries and the `heap_args` entries is
taken; a size past 32 bits is refused naming the key. Without it the C externals library build run at 96 kHz ran out of
heap (`pdlang: comb.rev~ heap full (768024 bytes requested), call abandoned`). The parser refuses a value that is not a
non-negative integer, naming the class and the key.

The generator (`ext_descgen.py` `measure_heap_sr`) measures the empty vector's heap (`flag_heap`, its posts tolerated)
at 48, 96 and 192 kHz for a row that holds the empty vector, and writes `D` as the least integer for which the rule
covers each rate's heap (`heap_sr_eval`, the reader's sum); a heap that grows by more than its 96 kHz step per 48 kHz,
past the 16-byte rounding of each step, is refused by name, the rule would not hold between the rates. A class with
`D` = 0 has no line and keeps its format. ELSE's `comb.filt~` and `comb.rev~` (768,000), `fbdelay~`, `fbdelay2~`
and `pluck~` (384,000), `ffdelay~` (192,000), `giga.rev~` (713,408: its 192 kHz heap 112 bytes below the rule) and
`limit~` (288) have the line; no cyclone class's heap moves with the rate.

**`heap_pow2`** (optional, last; format 9; written only for a class its library's manifest names on `heappow2` lines).
A constructor whose heap is a power of two of one flag's float beside a line of another's, each with a default the bare
box takes: ELSE's `fdn.rev~ -size n -max m` mallocs 2^n floats (n 23 by default, clipped to 16..30 after its loop) and
five blocks of m delay lines (m 1024 by default, raised to 4), so the bare box takes 32 MiB, which no vector the
runtime's 8 MiB heap holds can measure, and the rules above, linear in one atom over a `heap_ctor` that is the bare
box's and that a flag only raises, do not fit it. Entries joined by ` ; `:

- `<flag> pow2 <c> default <d> clip <lo> <hi>`: `c x 2^n`; `<flag> line <c> default <d> clip <lo> <hi>` or `<flag> line
  <c> default <d> min <lo>`: `c x n`. `n` is the float after the flag truncated to an integer, as `(int)` reads it (a
  flag given twice at its larger float, an upper bound for a constructor that keeps the last), `d` when the atoms hold
  no such flag, then clipped to the bounds;
- `const K`, then `upto U`, last: the constant the terms leave, and the most heap the externals runtime measured the
  line in (its introspection build's heap, `EXTRT_HEAP_BYTES`).

A box's constructor heap (`ExtClass::ctor_heap`) is the line's sum in place of `heap_ctor`, which holds the sum at the
defaults (the parser refuses another `heap_ctor` and the line in a descriptor of a format below 9); `heap_sr`, the
`flags` heap entries and `heap_args` are taken beside it as for any class. `fdn.rev~`'s line, `-size pow2 4 default 23
clip 16 30 ; -max line 28 default 1024 min 4 ; const 112 ; upto 8388608`, gives `fdn.rev~ -size 20` 4,223,088 bytes.
Refused by name, at the box (`ext_boxes`, every route: the public build and `dev queue-diag` print it), a sum past `upto`
(``its descriptor's `heap_pow2` line gives 33583216 bytes of heap, past the 8388608 the externals runtime measured the
line in``: the bare box, and `-size 21` at 8,417,392), code `class-not-lowered`, and a flag of a term with no float after
it (the constructor fails there), code `bad-argument`. The native build's `t_int` is 8 bytes (`fdn.rev~`'s `m + 1`
taps), wasm32's and thumbv7em's 4, so the rule measured natively is an upper bound on those targets. The parser refuses,
naming the class, the key and the entry, a malformed entry, a negative factor or lower bound, a default outside the
bounds, a `pow2` term with no `clip` or one above 62, a flag listed twice, and `const` / `upto` missing or out of order.

The generator (`ext_descgen.py` `measure_heap_pow2`) reads a manifest line `heappow2 <class> <flag> pow2|line default
<d> clip <lo> <hi>|min <lo> values <v>;...` per flag, the default and bounds as the class's source reads them, and
makes the instance with every flag at once at each point of the grid of their values (`fdn.rev~`'s class row has the
vector `-size 16`, which fits, so the class's other lines are measured there): each factor is the step between the
first two values of its flag, the constant what the first point leaves, and the sum must give every point's heap at 48
and 96 kHz and each flag one below its lower bound the heap at the bound (the clip); otherwise the class is refused
naming the point. `heap_ctor` becomes the sum at the defaults, `upto` the runtime's heap. ELSE's manifest measures
`fdn.rev~`'s `-size` at 16, 17, 18 and `-max` at 16, 256, 1024, exact at all nine points.

**`tables method <selector>`** (format 10; written only for a class its library's manifest names on a `tables <class>
method <selector>` line; not yet read by the compiler). A class that looks a Pd table up only in one method, by a name
the message gives at run time, as Pd's `sigmund~` does in its `list` method (`sigmund_list`: `list <table> <npts>
<onset> <sr>`, `pd_findbyclass` then `garray_getfloatwords`): the class may reach the runtime's table calls, as a
`tables creation` class may, but its creation atoms name no table, so it is probed with no table-name vector. The
introspection build counts each instance's table lookups (`pd_findbyclass` of `garray_class`) in its own calls, the
description's `table_finds`, and the generator refuses the class when its constructor, `dsp` or perform looks one up
(``tables: the class looks a table up outside its `<selector>` method``) or the selector is none of its methods
(``tables: `<selector>` is not one of the methods of the class (...)``); whether the method itself reaches a table is
not probed (its arguments are the class's own), only that the class reaches the table calls (`refusal_symbol`). The
compiler is to refuse a message to that method by name (a run-time table name, docs/DESIGN-extrt-tables.md E-T4).

**`aliases`** (format 10; written for a class whose setup adds a creator of its constructor; not yet read by the
compiler). `class_addcreator(newmethod, name, types...)`, which Pd's `fiddle~` calls to add `fiddle` (fiddle~.c line
1510), is defined in the runtime in every build: each creator a setup adds is a record of the setup pool (its name
copied, its constructor and its creation types), listed once over the starts a compiled patch makes, and
`pdlang_ext_new` makes a box of a creator's name with the class whose constructor it names, marshalled by the creator's
types and given its name as Pd's creator is. The describe build prints `aliases <name>...`, the creators of the class's
constructor and creation types, and `creators other_types <name>...` those of other types. The generator writes the
`aliases` line, after checking that a box of each name, at the first creation vector, is made with the class's lets
(``a box of its creator `<name>` is not made as one of the class``), and refuses a class with a creator of other types
(``a creator of its constructor takes other creation arguments than the class``), which no descriptor line describes.

**`heap_shape`** (optional, after `words`; format 11; written for a class whose creation shape adds heap past the
default shape's: a float atom its manifest row names, or the outlet words of a `words` line). Every other heap rule
was measured at the default shape, and a constructor that makes a buffer or grows an array for each record or outlet
its atoms ask for takes more: Pd's `fiddle~ 1024 1 20 100` keeps 100 peaks out, an 8-byte record each
(`sigfiddle_doinit`, the fourth atom truncated and clipped to 0..100), and `sigmund~ pitch env note` grows its outlet
array (`t_resizebytes`) by one 16-byte unit for each word past two. Terms joined by ` ; `, each added once to the
larger of the other rules:

- `arg<i> clip <lo> <hi> heap <rule>`: the float at creation atom `i` truncated to an integer, as `(int)` reads it (0
  when absent or a symbol), clipped to `lo..hi`, is the count `n`; the rule is `const N` or `arg<i> * c [+ d]`;
- `words heap <rule>`: the count `n` is the creation atoms that are words of the `words` line giving outlets (a refused
  word's box is never built); the rule is `const N` or `words * c [+ d]`.

A term gives `c n + d` bytes, or 0 where that is negative, so an offset below 0 leaves the counts that add nothing at 0:
`fiddle~`'s `arg3 clip 0 100 heap arg3 * 8 + -8` (an upper bound on the 16-byte units of its peaks buffer, exact at odd
counts: `fiddle~ 1024 1 20 100` takes 784 bytes past the default, the term 792) and `sigmund~`'s `words heap words * 16
+ -32` (exact). A word a flag reads as its value counts too, an upper bound. `ExtClass::ctor_heap` adds the terms after
every other rule; a sum past 32 bits is refused naming the key. The parser refuses, naming the class, the key and the
entry, a malformed term, a rule over another count, a negative slope, a clip whose lower bound is above its upper one,
`arg` terms not ascending by atom or after the `words` term, a term listed twice, a `words` term with no `words` line
and, for a typed constructor, an `arg` term on an atom that is not one of its float arguments.

The generator (`ext_descgen.py` `measure_heap_shape`) measures each term's heap past the default shape's (the empty
vector's, `flag_heap`) at 48 and 96 kHz, the same at both or a refusal (a term has no `sr` form): an `arg` term, from the
class's `heap_shape` entry `(i, lo, hi)` in the core's `MANIFEST` (the clip as the C reads it), at each integer of `lo..hi` with the atoms
before `i` 0 (an absent `A_DEFFLOAT`), and at `lo - 1`, `hi + 1`, `2 hi + 1` and a fraction, which must take the heap of
their bound or integer, else a refusal naming the atom (``atom <i> is not truncated and clipped to <lo>..<hi>``); the
`words` term at 1 to `HEAP_SHAPE_WORDS` (12) copies of each word whose outlets the `words` line gives and with every word
once. `fit_shape` fits the rule, the slope rounded up between the smallest and the largest count past 0 and the least
offset that bounds every point; a shape that adds nothing has no term, and a class with no term no line. Each term must
add the same heap at its largest count to each sized vector of the row with fewer atoms (an `arg` term) and after each
`ctorflag` flag at its largest value (the `words` term), else a refusal: it would not add to those rules. `fiddle~`'s
entry is `(3, 0, 100)`; a library manifest (cyclone's, ELSE's) has no line for either term, so their descriptors have no
`heap_shape` line.

Two more measurements change no key. A setup's posts are not the class's (libpd's start-up print hook drops them, 1.6):
the driver gives the posts its `setup` command makes as `setuppost` rows, which no measurement that refuses a run with a
post (`flags`, `msgheap`, a failed constructor's text) reads; the method-table check still reads them. And a signal
class's list outlet that a clock sends from (fiddle~'s pitch lists, sent by the clock its perform sets after each
analysis) is measured with the lists its perform routine sends (`measure_perform_lists`): the emits of a method or a
clock run in the blocks after each probe message, told from that message's own by the driver's `mark` rows; a clock's
lists do not make `emits_from_perform yes`.

A selector in a let (`c:<selector>`), a method or a `sends` entry is written as it is when it is printable ASCII with none of
`\ " ( ) : = ,`; otherwise each other byte is `\xHH` (a form feed `\x0c`: sig2float~'s `inlet_new(.., gensym("\f"))` and its
method of that name), and the empty selector (`gensym("")`: ELSE's `separate`) is `""` (`ext_descgen.py` `escape_selector`,
`ext.rs` `unescape_selector`). The reader keeps the selector itself, so a forwarding inlet finds its method by name and every
method keeps its index in the runtime's table (`ExtClass::table_methods`); a `\` that starts no `\xHH`, a lone `"` and bytes
that are not UTF-8 are refused. The generator reads the driver's rows split at newlines only and a description's words at
single spaces, so a selector holding another whitespace byte stays one word.

### 2.4 The handle and the state block

One instance = one `t_object`-headed struct in `ext<K>_obj` (Pd's own layout, the external reads `x->x_obj.ob_outlet` and its
own fields), its heap `ext<K>_heap`, a `t_signal` array and a perform chain record in `ext<K>_sig` (a signal external only):
`n_in + n_out` `t_signal` structs whose `s_vec` point at the instance's `unit<K>_in<E>` / `unit<K>_out<P>` vectors
(`lower/unit.rs:15-16`; an output's may be an input's, 2.5), `s_n` 64, `s_sr` the init rate, `s_nchans` 1; `dsp_add` routines recorded as `(fn, args[<=16])`, at most
8 per instance. Names appear in `pdlang_block_info` (`docs/STATE-ABI.md`). Init order, Pd's: the externals runtime's `setup` of
every class used, every constructor in box order (`ext_new`), the patch's `loadbang` messages, then every unit's `dsp` method in
instance order, then ticks, whose first fires the clocks the loadbangs set (a `[delay 0]`'s) before its `perform`s. Pd opens a
patch with DSP suspended and starts it after the loadbangs (`glob_evalfile`, `src/g_canvas.c:2277-2289` at f009fd8d:
`pd_doloadbang`, then `canvas_resume_dsp`), even when the host sent `pd dsp 1` before it opened the patch, as the oracle's does
(`tests/tools/pd_io_driver.c:147-152`); a clock set at load fires in the first `sched_tick`, after DSP started. In a patch on the
run-time queue the loadbang messages are its target 0, the queue's first node, which runs at time 0 before any other: its last
call is the module's internal `ext.dsp(ctx)`, holding the units' `pdlang_ext_dsp` calls (`lower/unit/ext.rs` `emit_init`,
`lower/queue_gen.rs`), so a `dsp` method reads what a load-time message set (`fiddle~`'s `npoints`, its attack and vibrato
bins; docs/DESIGN-extra-fft.md step 4b) and a message from a `[delay 0]` the loadbang starts reaches the instance after it. A
patch with no queue sends no message to an external, and `pdlang_init` makes the `dsp` calls after the constructors.
Pd gives an unconnected signal inlet a scalar
vector filled from the field `CLASS_MAINSIGNALIN` names, which the constructor may set (ELSE's `xmod~ 220`, `fm~`, `pm~`: their
frequency): for a main inlet nothing reaches, the let kinds mark it `k` and the runtime fills it from that field before each
`perform` (2.5); a float message into the inlet is its constant signal by the existing machinery that makes a float into a unit's
inlet one (`docs/DESIGN-block-unit.md` 4), and the runtime also stores a control float into that field as
`pd_floatforsignal` does (`src/m_class.c:819-826`). *Unknown:* whether an external reads that field itself in `perform`; the
five do not; checked per class by the generator's audio probe. A class that declares its main signal inlet with a `signal`
method instead (`class_addmethod(c, nullfn, gensym("signal"), 0)`, which the descriptor's `methods` lists: cyclone's `trunc~`,
`avg~`, `delta~`) has no such field (Pd's `c_floatsignalin` -1, `src/m_class.c:634-638`; the runtime's `sigin` -1): the inlet reads 0
when nothing is connected, and a float into it is no scalar but a message `pd_defaultfloat` passes on (`src/m_class.c:338-352`),
to the list method when the class has one, else to the default anything method, which posts `<class>: no method for 'float'`.
The lowering does the same: such a float is a call edge (`lower/unit/ext.rs` `main_inlet_takes_no_float`), never a `sig~`,
and the queue calls the list method or posts that line (2.5's unit-call bullet). The scalar of an `inlet_new` signal inlet is not in that field: a
constructor that gives it one (`pd_float` on the inlet it made) has it recorded in the descriptor's `inlet_scalars` (1.4), and the
lowering, not the runtime, makes it the inlet's constant signal: an inlet nothing reaches whose scalar is not 0 gets a `sig~` of it, and
the message-driven `sig~` of a float message into the inlet starts at it (`lower/unit/ext.rs` `ext_unit_inlets`), so a signal or a
float that arrives replaces it as in Pd. A scalar the descriptor records as the constructor's own (`<inlet>=ctor`, 1.4) is the
one the runtime keeps: for such an inlet no signal reaches, the let kinds the module passes mark it `k`, and `pdlang_ext_perform`
fills its input vector with the inlet's scalar before the perform chain runs, every block, as Pd copies it; a float into the
inlet is the queue's write of that scalar (1.4), the one control value the module gives the runtime at run time.

### 2.5 The signal seam

The unit-body-kind hook of `DESIGN-block-unit.md` 2.6 made concrete. `UnitClass` (`lower/unit.rs:96-100`) is `{ n_in, n_out,
body: UnitBody }` with `UnitBody::Emitted(UnitBodyFn) | External | Region | Shift(i64)`, and `unit_class(patch, name)`
(`unit.rs:105`) reads the patch's descriptor table. The body of an `External` unit is one call, `pdlang_ext_perform(inst)`,
emitted where the emitted bodies are called; the cut, levels, taps, `UnitOut` seeds and the cycle check apply to the external as
to `fft~`. The instance number of a box is its index among every external box of the patch in node order (`ext_boxes`, unit and
control boxes alike), the number `UnitInst::ext_inst`, `QStmt::ExtCall::inst` and the init sequence read. `pdlang_init` runs
`emit_init` (`lower/unit/ext.rs`): `pdlang_ext_start_block` on the patch's block and its one heap (the block `externals
heap`, or NULL when no box has a heap), `pdlang_ext_setup` per class, then per box `pdlang_ext_new_floats`, then `pdlang_ext_dsp` per
unit, which a patch on the run-time queue makes after its load-time messages instead (2.4). Two additions the external needs and
`fft~` did not:

- **A unit with no signal outlet** (`avg~`, `peakamp~`) is never read by a tree, so the walk of `build_plan` never reaches it.
  `bgm_feedback_close` (`lower/build.rs`) interns it as a **sink unit** whatever reads it: instantiated, its inlet fed in its
  level's segment (the zero vector when nothing is connected), called once per tick, as Pd's DSP chain runs it; a segment that
  holds an external runs its units in `delay::pd_dsp_order` (`unit.rs`), since no tree orders a sink.
- **A unit is a call target when a message calls its method** (`bob~`'s `saturation 3` or `clear`, `loop~`'s `set 0.5` or a
  bang, `zerox~`'s `set 2`, `follow~`'s `reset`; a mixed class, 2.10, also by its clock or a connected outlet: `avg~`,
  `peakamp~`): it is a queue target when a message edge reaches it (`ext_q.rs` `is_pd_ext_target`). `ext_unit_inlets`
  (`lower/unit/ext.rs`, `is_call_edge`) leaves as an edge into the box a message into the main signal inlet that is provably
  not a float (a message box that is not one number, a bang from a `loadbang`, `metro` or `delay`) and any message into a
  control inlet of the unit (a `floatinlet_new` one, `c:float`: `lastvalue~`'s right inlet, the queue's write); a message
  that may be a float into a signal inlet whose scalar is the constructor's own (`<inlet>=ctor`, 1.4: `xfade~ 1 0.3`'s mix
  inlet), the queue's write of that scalar; for a class
  whose main inlet is a `signal` method with no float method (2.4: `trunc~`, `avg~`) every message into that inlet, a float
  included, which the queue gives to the list method or answers with Pd's `no method for 'float'` post, the inlet reading 0
  or its signal connection; for a mixed class with neither, also a message of a type the build cannot know (`[r x]`). Into a
  `CLASS_MAINSIGNALIN` inlet (`bob~`, `maximum~`) it turns a provable float, and for a unit that is not mixed a message of
  unknown type, into the inlet's constant signal. The resolver reads only a unit's signal connections as
  its input (`resolve.rs`), and the call's arms skip the unit's signal outlets. The queue runs the call in control time
  before the next tick's `perform`, as Pd does (`src/m_sched.c` `sched_tick`: the clocks due, then `dsp_tick`), and a
  `[loadbang]` call before the first tick. Refused, naming the class: a message that is not a float into a signal inlet past
  the first (`ext_unit_inlets`: Pd's `inlet_wrong` posts `inlet: expected 'signal'`), a float or list of floats that reaches
  a `CLASS_MAINSIGNALIN` main inlet from a message box that also calls a method (`PD_EXT_UNIT_FLOAT_REFUSAL`: Pd's scalar), a
  float beside a signal connection there (the control check's `signal-only object` text), and 2.6's refusals (a
  symbol argument: `set foo`).
- **A main signal inlet that only calls reach** (no signal edge, no float message that is its constant signal) reads the
  object's `CLASS_MAINSIGNALIN` field, as Pd's `obj_findsignalscalar` gives it (`src/m_obj.c` lines 929-946): `extrt_in_lets`
  (`lower/unit/ext.rs`) marks it `k` in the let kinds, and the runtime fills its input vector from that field before each
  `perform` (zeros for a main inlet declared by a `signal` method). An unconnected `xmod~ 220 0.3 330 0.2` runs at its 220 Hz.
- **A main inlet with a float method** (the descriptor's `methods` holds `float`: in Pd a float there is a call, not a
  signal): `ext_unit_inlets` refuses any edge into inlet 0 of such a class that is not a signal ("the main inlet of `<class>`
  has a float method, which a message would call, and the float method of a C external is not lowered yet"), and an edge
  out of a control outlet of a unit class that only that float method sends from ("that outlet only sends from the float
  method of `<class>`"). A class that sends from `perform` (`ExtClass::sends_from_perform`: `emits_from_perform yes`
  and a message outlet, ELSE's `adsr~`) is the exception: a message into its main inlet is a call edge
  (`is_call_edge`) and its message outlets are the arms of its calls and of its perform target (2.7).
- **A unit that emits control messages from `perform`** runs through its perform target (2.7); a `perform` that sets a
  clock (`peakamp~`) is 2.7's too.
- **An output vector re-inhabits a freed input vector**, as Pd computes in place. `ugen_doit` (`src/d_ugen.c:917-941` at
  f009fd8d) dereferences the box's input signals in inlet order before it makes its outputs, so an input whose last
  reference the box holds goes onto the free list of its size; the outputs are made after (`signal_new`, lines 942-960, or
  for a `CLASS_MULTICHANNEL` class the `dsp` method's `signal_setmultiout`, lines 596-601, which the ELSE classes call in
  outlet order), and `signal_new` (lines 511-534) pops that LIFO list: outlet 0 gets the last input freed, outlet 1 the one
  before, and so on. A `perform` that writes an output before it reads an input reads what it wrote: ELSE's `mix~` clears
  its outputs before it reads its gain and pan, `rotate.mc~` its output before its position, and `xselect2.mc~` adds into
  its output. The lowering gives such an output the input's `unit<K>_in<E>` buffer as its `unit<K>_out<P>`
  (`lower/unit/ext.rs` `out_vecs`, allocated in `unit.rs` `alloc_bufs`), so `pdlang_ext_dsp` hands the external the same
  vector twice. The runtime writes those ctx words through pointers it kept from `pdlang_ext_dsp`, none based on the
  process call's `noalias` ctx (`docs/STATE-ABI.md` "Aliasing"), so `emit_perform` stores the ctx pointer to a volatile
  stack slot right before each `pdlang_ext_perform`: the ctx is captured there and LLVM takes the call to read and write
  any ctx word (without it, a copy of an input stored before the call was forwarded past it to a read of the output that
  re-inhabits the input: cyclone's `trunc~` -> `delta~` -> `phasewrap~` chain). An input is freed at the unit when no signal reaches its inlet (Pd's fresh scalar-copy signal, lines
  889-915), when two or more do (their sum, lines 1009-1036), or when the one outlet that reaches it has no other
  connection. Not freed: a signal through a sub-patch's `inlet~` or `outlet~`, which Pd borrows (`src/g_io.c:172-180,
  571-581`) and frees only after the outputs are made. *Not modelled* (the output keeps a buffer of its own): an outlet with
  several connections, freed at its last consumer in Pd's DSP order (at this unit only if it is last); the copy a switched or
  reblocked canvas's `outlet~` makes; and an outlet past the inputs freed here, which in Pd gets a vector another box freed
  earlier, still holding that box's last block. An instance whose `perform` never runs (inert, or its `dsp` refused) has
  every vector zeroed before each block by the runtime (`extrt.c` `zero_vecs`), so its outputs stay zero although they may be
  its inputs' vectors.

A patch with a signal external takes the unit rules unchanged: a host call of any length (the staging of
`docs/DESIGN-block-unit.md` 2.3), host messages at the tick start (section 3), the DSP-loop check; an external in a reblocked
canvas is refused by the region's class rule (`region_signal_ok`), but `lrshift~`, which the region emits itself
(`UnitBody::Shift`).

### 2.6 The control seam: the exact change

In `crates/pdlang-control/src/control/queue.rs`:

```rust
ExtCall { inst: u32, method: u32, args: Vec<QV>, arms: Vec<QExtArm> },   // a QStmt
pub struct QExtArm { pub outlet: u32, pub nfloats: u32, pub param: u32, pub body: Vec<QStmt> }
pub struct QExt { pub node: usize, pub class: String, pub setup: String, pub creation: Vec<f64>,
                  pub in_lets: String, pub out_lets: String, pub heap: u32 }
pub struct QExtClock { pub inst: u32, pub clock: u32, pub cell: u32, pub target: u32 }   // 2.7
// QueuePlan: pub exts: Vec<QExt>, pub ext_clocks: Vec<QExtClock>; both empty on a plan without an external
pub const EXT_CLOCK_METHOD: u32 = 1 << 31;   // method - EXT_CLOCK_METHOD: a clock of the instance fires
pub const EXT_INLET_METHOD: u32 = 1 << 30;   // method - EXT_INLET_METHOD: a write into that inlet (no method, no arms)
```

`ExtCall` carries the downstream of each connected outlet as an arm: the floats the external sends out of `outlet` are bound to
the locals `param ..` (`nfloats` of them: one for a `c:float` outlet, N for `c:list<N>`, none for `c:bang`, whose arm sends a bang) and `body` runs at once, depth first,
as Pd's `outlet_float` does (`src/m_obj.c:601-610`). The arms are part of the statement, so every walker of a dispatch body (the
delay bound, the cell analyses, the size count, the pending-slot count) sees what the external's outlets reach as it sees an
`If` arm; the timing rules (Rule I / T / T4) do not walk arms. Where a timing rule is consulted, `bounds::ext_arm_refusal`
refuses a plan whose arm writes a cell or enqueues; Rule I's facts for the `makefilename` names take the cells the arms write as
any value (`bounds::ext_arm_effects`) and refuse, naming the box, an arm that enqueues or reaches a name input
(docs/DESIGN-control-runtime.md, S2 `loopcells`). Each arm is taken to run at most once per call. The arms run in the order the
external sends. `QueuePlan::exts` holds the boxes in box order (2.5's numbering).

The simulator side is `control/ext_q.rs`. `resolve_ext_msg` picks the method at build time with Pd's rules for a message the
class has no exact method for (`src/m_class.c:298-415`): 0..=4 the class's bang / float / symbol / list / anything slot, `5 +
i` the `i`-th entry of its method table; a bang into a class with a list method is the empty list, a float a one-atom list, a
list of one float the float method when there is no list method. A message into an inlet past the first is a method call only
where the inlet forwards a selector (`peakamp~`'s `ft1`: a float, or a list as its first float, calls `ft1`; a bang is
dropped, as Pd's `inlet_wrong` drops it, minus the post); a `floatinlet_new` inlet (written `c:float`, the class's own `float`
slot: `rdiv`'s right inlet) takes a float, or a list of one, as an `ExtCall` of `EXT_INLET_METHOD + k` with one argument and
no arms (Pd's `floatinlet_class` `float` method, `*slot = f`, `src/m_obj.c:247-250`) and drops any other message as
`inlet_wrong` does; so does a unit's signal inlet whose scalar is the constructor's own (`<inlet>=ctor`: `inlet_float` sets
the signal inlet's scalar, `src/m_obj.c:126-131`). Refused, naming the class: a message that is not a bang, a float, a list of floats or a class method with
float arguments (`PD_EXT_MSG_REFUSAL`; also a list of two or more floats into the main inlet of a class with more than one
inlet and no `list` method, which Pd's `obj_list` would spread over the inlets); a message into any other inlet
(`PD_EXT_INLET_REFUSAL`); a feedback path from an outlet back into the same instance (`PD_EXT_REENTER_REFUSAL`: Pd recurses to
its stack limit; the arms are generated with the instance marked busy); a call of more than 256 floats (2.2); a connected
outlet that is neither `c:float`, `c:bang` nor `c:list<N>` (`PD_EXT_OUTLET_REFUSAL`). A message with no method for it (a bang into a
class with no bang, list or anything method; a selector of no method of a class with no `anything` method: `clear` into
`lrshift~`) calls nothing and is Pd's `pd_defaultanything` post, `<class>: no method for '<selector>'`, a queue `error` print
(`no_method_qpost`). The same calls reach a unit (2.5). The reference machine (`queue.rs`'s interpreter) takes an `ExtHost`
(`QueuePlan::run_ext`, `run_ext_ticks`) that answers a call with the messages the external sends, so a unit test runs a
scripted external with no C (`ext_q_tests.rs`).

Lowering (`lower/queue_gen/ext.rs`): an `ExtCall` is a call of `pdlang_ext_call_f(frame, outf, post, inst, method, argc,
floats)`; `outf` and `post` are internal functions (`pdlang_q_xo<n>` per call site, `pdlang_q_xpost` per module) that read the
frame (`base`, `pctx`, `ts`) and run the arm of `(outlet, argc)`, or hand the line to `pdlang_host_print` as a print labelled
`pdlang_post` (`ext-post`). A function pointer is right here: the callee is an external's C, which cannot name an internal LLVM
function.

The files a statement change touches (`git grep -ln 'QStmt::StoreAt\|QE::CellAt' crates`): `lower/queue_gen.rs`,
`control/{bounds,build_queue,qsim,queue,range,t4,text}.rs` and the test file `mtabrange_tests.rs`; with `QueuePlan`
fields, also `control.rs`, `lower/abi.rs`, `lower/build.rs`, `lower/queue_init.rs` (the `tabp_dones` users).

### 2.7 Clocks, and messages an external emits from `perform`

Two contexts call `outlet_*` and `clock_*`: a message method or clock callback (**method context**, the queue is dispatching)
and `perform` (**perform context**, inside a unit call).

- **The clock.** Each `clock_new` of an instance is a `QExtClock` (`QueuePlan::ext_clocks`): one state cell (the pending
  node's index plus one, 0 when the clock is not set), one dispatch target and two queue nodes of capacity (the running node
  stays the head of the list while its callback sets the clock again). The target's body is `QStmt::ExtCall` with the method
  `EXT_CLOCK_METHOD + clock`, whose arms are what the callback sends out of an outlet, so every walker of a body sees the
  downstream as it does a method's; the IR runs it as `pdlang_ext_clock_fire_f`.
- **The module owns the firing.** The externals runtime only records what the external did to a clock (`clock_set` / `clock_delay` /
  `clock_unset` mark it `touched`). After every `pdlang_ext_perform` of an instance with clocks (at Pd's tick end `A`) and after
  every call or firing of one (at the dispatched node's time), the module asks `pdlang_ext_clock_take(inst, n)` (untouched,
  unset, or the delay in Pd time units), and `ext_clock_sync` (`lower/queue_gen/ext.rs`) takes the clock's pending node off the
  list (`pdlang_q_unlink`) and queues a new one with `pdlang_q_ins` at `time + delay`: Pd's `clock_set` and `clock_unset`
  (`src/m_sched.c:88-95`), one function for both contexts. `pdlang_ext_set_systime` gives the runtime the same logical time
  before each entry, so `clock_getlogicaltime` and `clock_delay` read Pd's; a method call sets it for every instance, one
  with no clock too (ELSE's `elapsed` reads `clock_getlogicaltime` / `clock_gettimesince` with none). A clock a `perform` sets with delay 0 is a node at
  `A`: it runs at the next tick start before that tick's signal, ordered by time and then insertion among the other due nodes
  (`tabplay~`'s done clock is queued the same way, `build_pd_tabpdone_kernel`). A host message at a clock's tick start runs
  before the clock: `pdlang_q_ins_host` puts a host message before the equal-time nodes a signal-side clock queued.
- **An outlet called from `perform`.** A class whose descriptor says `emits_from_perform yes` and that has a message
  outlet, wired (`control/ext_q.rs` `sends_from_perform_wired`), gets one more `QExtClock`, its perform target: the clock
  `ExtClass::PERFORM_CLOCK`, whose body is the `ExtCall` `EXT_CLOCK_METHOD + PERFORM_CLOCK` with the message outlets'
  downstream as its arms. Its unit's call in `pdlang_process` (`emit_perform`, `lower/unit/ext.rs`) is the call of that
  target with the queue's current time set to the tick end `A` (and restored after), and the target lowers to
  `pdlang_ext_perform_f(block, ud, outf, inst)`: `perform` with the outlet hook of `pdlang_ext_call_f`, so each
  `outlet_*` the routine makes runs its arms at once, in order, as Pd's `outlet_float` runs the downstream inside
  `dsp_tick` (`src/m_sched.c` `sched_tick`), at the logical time `A`. Nothing is buffered, so there is no count limit.
  The instance's real clocks are synced after it as after any call. What it delivers into runs before the next signal
  object of the tick in pdlang but wherever the DSP order falls in Pd, so the downstream must be a box no signal
  computation of the tick reads: `perform_send_refusal` walks the message graph from the message outlets (each `send` to
  its receives) and passes a float, trigger, select, route, moses, spigot, change, swap, pack, unpack, an arithmetic or
  comparison box, an inlet / outlet, a message box without `;` and a number box, and ends at a print or a timed box
  (`del`, `metro`, `pipe`: their output is a later queue message, as their clock is in Pd); any other box (a signal
  object, a table, another external, a message box that sends to a name) refuses the patch naming that box
  (`PD_EXT_PERFORM_SEND_REFUSAL`). The reference machine (`control/queue.rs`) does not model the perform target.
  ELSE's `envgen~` sends its status from `perform` (an attack a signal gate starts) and from its clock (the end of its
  last segment): its perform target and its clock target both have its status outlet's downstream as their arms, and in
  one tick the perform target's sends run at the tick end `A`, the clock's at the next tick start, as in Pd. With a
  sustain point (`-suspoint N`, `suspoint N`) each attack takes a heap block for the release segments that it never
  frees (`envgen_attack`), which the instance's heap, sized for the constructor, cannot serve (1.1b), so its descriptor's
  `leaks` line (2.3) names both triggers and the box is refused by name: `-suspoint` with a value other than 0 among its
  creation arguments, or a `suspoint` message into it (rows `pel_egs_flag`, `pel_egs_flagm`, `pel_egs_msg`, refused).
  Built anyway (a descriptor without the line), the dropped attack leaves the instance inert with one post (1.1b), not a
  crash.
  A list a signal class sends from `perform` has its length on the outlet token as a control class's has (`c:list2`, 2.3):
  the generator's `sends` measurement covers control classes alone, so for a class with signal lets and a list outlet
  `measure_perform_lists` (`tests/tools/ext_descgen.py`) makes an instance with a constant input of 1, sends it each of its
  probe floats with 64 blocks after each, and takes the atom counts of what `perform` sent; a class that sends one is
  `emits_from_perform yes` whatever its probe with no message showed. ELSE's `xgate~` and `xselect~` send `<channel> 0`
  when a channel's fade-out ends (rows `pel_xg_gate`, `pel_xs_sel`, the lists exact in both pd modes); their channel
  count is their creation argument 0 (`letvalues arg0=<2`), so `xgate~ 2` and `xselect~ 2` are refused by name
  (`pel_xg_refused_n`, `pel_xs_refused_n`).
- **A clock that sends beside a signal outlet.** A unit with a clock, a signal outlet and a message outlet
  (`ExtClass::sends_from_clock`: ELSE's `ramp~`, whose `perform` sets its clock with delay 0 at each wrap, clip or reset,
  and whose clock bangs the message outlet) is a plain unit: its clock target's arms are the message outlet's downstream,
  and the clock's firing is the queue node `ext_clock_sync` queues after the unit's `perform`, at the next tick start before
  that tick's signal, where Pd's `sched_tick` fires it. Every message into its main signal inlet is a call
  (`lower/unit/ext.rs` `is_call_edge`): `ramp~`'s float sets its phase, its bang restarts it, as Pd's dispatch gives a
  float to the class's float method for a main inlet declared by a `signal` method.

### 2.8 Build, link, header

`externals/`: `extrt/extrt.c`, `include/m_pd.h` (Pd's, vendored with its licence), `src/<library>/<class>.c`
(vendored unmodified with licence and a `PROVENANCE` line: upstream path, commit, sha256), `descriptors/<class>.desc`,
`build.sh`. `pdlang -c -emit-header` lists the setup symbols and the ext ABI version in the header (`driver/header.rs`);
`examples/host-c/build.sh` is unchanged (`tone.pd` has no external) and the harness builds the classes it links itself
(`tests/tools/plibpd.py` `ext_link_objects`: a class libpd.a also defines with libpd.a's own flags, `-O3 -ffast-math`, so both
sides run the same code; any other with `EXT_LINKED_FLAGS`, IEEE `-O2`, as the oracle driver builds it, since a fast-math
build may fold a NaN away); a user's build is `externals/build.sh` (2.9).

### 2.9 The built library, the header and what linking costs (measured)

`sh externals/build.sh native|wasm32|arm <outdir>` writes `<outdir>/libpdlang_ext.a`: one object per class of
`PD_LOWERED_EXTERNALS` and `PD_LOWERED_CONTROL_EXTERNALS` and no runtime (the patch object carries it;
`build.sh --extrt-only` writes the runtime alone, `libpdlang_extrt.a`, for an object built with `-fextrt=external`), all with the harness's `EXT_LINKED_FLAGS` (`-O2`, IEEE) plus
`-ffunction-sections -fdata-sections`, and `<outdir>/classes.txt`. **21 of 21 classes build for each of native, wasm32 and
arm.** One class did not at first: `phasewrap~` on wasm32 and arm, `error: use of undeclared identifier 'SHARED_LOWOFFSET'`
(cyclone's `shared.h` names the byte order of a `double` only for Linux, the BSDs and Windows); `build.sh` passes
`-DSHARED_HIOFFSET=1 -DSHARED_LOWOFFSET=0` for those two little-endian targets, with no change to the vendored file. A class
that fails to compile is named with its first error in `classes.txt` and the script exits 1; the compliance suite's library build (`make -C tests extlib`, the `-extlib` rows) fails then.

- **wasm32 flags** (settled; `docs/TOOLCHAIN.md`): `-mllvm -wasm-enable-sjlj -mexception-handling -mllvm -wasm-use-legacy-eh=false`
  for the library; wasmtime 50 refuses the legacy `try` form clang emits by default. wasi-sdk 34's sysroot carries
  `libsetjmp.a`, so the runtime keeps its `setjmp` / `longjmp` and the host links `-lsetjmp`. The `choice` patch
  (`pextlib_f_choice_heapfull`) reaches the heap-full exit under wasmtime and posts the same line as natively, so no
  other exit mechanism was needed.
- **Renders.** The ctx hosts (`pdlang_ctx_shim.c`, `pdlang_ctx_shim_wasm.c`) are the render hosts of a ctx module: the
  `pdlang_render` hosts speak the render ABI, which refuses a patch with a block unit (`avg~ ... does not build the render
  ABI (use the ctx ABI) yet`). Six patches (`avg~` from `phasor~` and `noise~`, `lrshift~` from `phasor~`, `noise~` and
  `sig~`, `choice`) render **equal bit for bit native vs wasm32** (94 blocks of 512 frames: a ctx with a unit takes
  multiples of 64, and 480 is not one: it renders silence). Native is built with `-march=x86-64`; the default
  `-march=native` can use fused multiply-add, which wasm32 does not. Only the `choice` patch links libm (`log`, `sqrt`:
  glibc natively, wasi-libc on wasm32) and it renders equal too; a class that calls `log`, `pow` or `fmod` in the
  rendered path would differ by what the two libraries differ by (U6), which is why the patches avoid `osc~`'s cosine table.
- **The header.** `-emit-header` declares the `pdlang_ext_*` imports (`header.rs`
  `EXT_IMPORTS`, from the signatures of `extrt.c`), with the comment block that names each class, its setup symbol and
  the library. A patch without externals gets the header byte for byte as before (a unit test on `examples/host-c/tone.pd`).
- **Linking for thumbv7em.** An `avg~` patch (`-fmath=host -fprecision=single`) links with `arm-none-eabi-gcc`; sizes and the
  soft-double and libm calls of each class are in `docs/OWL-PROFILING.md` section 11. `.text` +14,552 bytes over the same
  graph without the external (`--gc-sections`), `.bss` +175,256 (the runtime's state), no soft-double helper the baseline lacks.
- **An integer pair for the clock entries.** `pdlang_ext_set_systime` and `pdlang_ext_clock_take` take
  and return a `double`; in the `peakamp~` image the soft-double calls of the clock path are in `clock_delay`,
  `pdlang_ext_clock_fire`, `pdlang_ext_clock_take`, `peakamp_dsp` / `peakamp_new` and two functions of the object. The helper
  *set* the link holds does not change (the object's own double queue time under `-fprecision=single` and any stdio need the
  same helpers), so an integer pair would save no code size; it would save the calls per tick of a patch that has a clock
  class, which is a cycle count not measured on the pedal. Revisit it when a pedal run of a `peakamp~` patch shows those calls.

### 2.10 The descriptor path

A user's own external reaches the compiler as a descriptor file, without a change to the compiler: `pdlang -c
--ext-path=<dir> patch.pd` (repeatable, also `--ext-path <dir>`; the render commands take it too, which `tests/tools/plibpd.py
--pdlang-arg=--ext-path=<dir>` passes).

- **Search order.** After the load, `compile::build` (`crates/pdlang-codegen/src/compile.rs`, `with_ext_path`) hands the
  class names of the loaded patch's boxes (abstractions and sub-patches inlined) to `ExtClass::load_ext_path`
  (`crates/pdlang-control/src/control/ext.rs`): for each name, the first `<dir>/<class>.desc` in command-line order is read,
  validated by the same `parse_descriptor` as the built-in ones and registered. Only the descriptor of a class a box names
  is read: one that fails validation (an unknown key, a newer format) fails only a patch that uses its class, never
  another compile that searches its directory; `ext_class` then answers a loaded descriptor
  before a built-in one, so a loaded descriptor of a built-in class replaces it, with one `pdlang: warning:` naming both
  files. A descriptor equal to the built-in one (a directory holding a copy of `externals/descriptors/`) is not
  registered: the class stays built in, with no warning. This runs before the driver's class check (a loaded class is a
  known one) and the lowering. A name `cyclone/<class>` is searched for as `<class>` (`control/desugar.rs`
  `lib_prefixed_external`, exported as `cyclone_prefixed_external`, renames the box once the class is known), so a patch
  that writes only the prefixed name finds the descriptor. libpd / pdlang mode only: hvcc mode loads nothing and
  refuses the class as before.
- **The library prefix.** Pd searches its path for a box `<lib>/<class>` as the file `<class>` in the folder `<lib>`, and
  the external it loads registers that longer name beside `<class>` (src/m_class.c:467-478 at f009fd8d): `[else/order]`
  is ELSE's `order`. So any name `<lib>/<class>` (one `/`, neither part empty, `control/ext.rs` `lib_prefixed_class`) is
  searched for as `<class>`, and its descriptor is taken only when the descriptor's library (`ExtClass::library_name`,
  the first word of its `library` line: `else`, `cyclone`) is `<lib>`; the desugar then renames the box `<class>`
  (`lib_prefixed_external`) and the driver's class check knows it. `<lib>/<class>` with a descriptor of another
  library keeps the name and stays an unknown class, as Pd finds no file there. `cyclone/` keeps its older, wider rule
  above (any lowered `<class>`, a cyclone signal class pdlang lowers excepted), and `else/knob` / `else/popmenu` stay
  pdlang's own GUIs (`crates/pdlang-front/src/pdtree.rs`). A bare box, or a `<lib>/` box of the class's library, is the
  external over a kernel of pdlang's of the name (the record below). A name with any other separator, or one that
  starts with a dot, is not searched for. The ELSE family's rows `pel_p_order` / `pel_p_ceil` (pdlang-else) write
  `else/order` and `else/ceil~`; their oracle registers the prefixed creators (pdlang-else's `tests/suite/prefix.c`).
- **ELSE's canvas-reading classes** (`dollsym`, `receiver`, `sender`, `var`, `canvas.edit`, `format`, `canvas.setname`): their census, options and build steps are [DESIGN-else-canvas.md](DESIGN-else-canvas.md).
  `canvas.setname` is built in the pd modes with no descriptor: the control layer reads its name as a canvas's and
  removes the box (`control/desugar/canvasmeth.rs`), the canvas GUI methods sent to that name are dropped with the
  `canvas-gui-method` warning and every other message, and a box wired into it, is refused by name; its C
  (`canvas.setname.c`, which reads the canvas's struct) is linked only into the oracle of pdlang-else's `pel_t_*` rows.
- **ELSE classes pdlang lowers itself.** Three ELSE classes need no descriptor: `knob`, a GUI value box
  (`docs/VANILLA-SCOPE.md`), `args`, an abstraction's creation arguments, and `default`, an abstraction's fallback
  message (below). ELSE's `args.c` does not build against
  the externals runtime (it reads the canvas's struct) and its list outlet's length is per instance, which no descriptor holds; but
  every instance's arguments are known when the loader inlines the abstraction. So in libpd / pdlang mode the loader
  (`crates/pdlang-front/src/pdtree/elseargs.rs`) replaces the box by vanilla boxes that send on a bang what `args`
  sends: `[list append <args>]` with no separator (`outlet_list` of the arguments; none, a list of no atoms), and in
  break mode (`[args <sep>]`) a message box of one message per segment, as `args_break` cuts them (`list <atoms>` for a
  first segment that does not start with the separator, `<-sep...> <atoms>` for each other). The arguments are the
  ones of the abstraction holding the box, through any sub-patch, or of the one `depth` owners up (a float argument),
  the walk stopping at the top-level patch, whose arguments are none (args.c `args_new`; measured in libpd: a depth
  past the root sends a bang). A box something other than a bang may reach is refused (`else-args-input`): only
  `loadbang`, ELSE's `lb` / `loadbanger`, `bng` and a `trigger` bang outlet are taken as its input, as any other
  message (a float, a symbol, a list) replaces the arguments at run time (args.c `args_list`). The rule for the name:
  `else/args` is ELSE's class always (Pd creates it from ELSE's folder); a bare `args` is ELSE's only when the compile's
  `--ext-path` holds a descriptor of the library `else` (the driver reads the directories' `library` lines,
  `pdtree::elseargs::ext_libraries`), as vanilla Pd without ELSE posts "args ... couldn't create": with no ELSE
  descriptor it stays an unknown class. hvcc mode keeps the box as before. The ELSE family's `pel_a_args_*` rows
  (pdlang-else) link ELSE's `args.c` into the oracle (its `scripts/gen_suite.py` `LOWERED_BY_PDLANG`).

  `[default <atoms>]` (ELSE's `default.c`) stores a message at creation (nothing with no arguments; a first symbol is
  its selector, a first float makes it the list of every argument); its left inlet sends that message on a bang and
  passes every other message through unchanged, and a message into its right inlet (a proxy, which no descriptor
  holds) replaces the stored message. With the right inlet unconnected the stored message never changes, so in libpd /
  pdlang mode the loader (`crates/pdlang-front/src/pdtree/elsedefault.rs`) replaces the box by a `[pd default]`
  sub-patch at its place, `[inlet] -> [route bang]`, the bang outlet into a message box of the stored message (`bang`
  for none, the float alone for one float, `list <atoms>` for more atoms led by a float, `<selector> <atoms>`
  otherwise) and the reject outlet and the message box into `[outlet]`: Pd's `route bang` sends a list of no atoms to
  its bang case and every other message to its reject outlet as it came (src/x_connective.c `route_list`,
  `route_anything` at f009fd8d), which is `default_any`'s pass-through, and a list of one float reaches every receiver
  as the float does (src/m_class.c `pd_defaultlist`, src/m_obj.c `inlet_list`). A box with a connected right inlet is
  refused (`else-default-input`). The rule for the name is `args`'s: `else/default` always, a bare `default` only with
  an ELSE descriptor on `--ext-path`; hvcc mode keeps the box. The ELSE family's `pel_d_default_*` rows (pdlang-else)
  link ELSE's `default.c` into the oracle.
- **The `loadbang` method.** Pd sends `loadbang` with `LB_LOAD` (0) to every object of a canvas that has the method,
  after the canvas's sub-patches, in the canvas's object order (`canvas_loadbangsubpatches`, src/g_canvas.c:1157-1173): a
  vanilla `[loadbang]` and an external's method share one walk. In libpd / pdlang mode a lowered C external whose
  descriptor lists `loadbang` (`initmess`) gets that call: the desugar
  (`control/desugar/extload.rs` `lower_ext_loadbang`) makes the box's node a `[loadbang]` that sends the message
  `loadbang 0` into the external, moved to a new index with its edges and nesting, so the init order
  (`hvinit::pd_init_order`, Pd's load-time walk) fires it where Pd sends the box its `loadbang`, and the run-time queue
  delivers the message as a call of the method. The runtime's `g_canvas.h` defines `LB_LOAD`, `LB_INIT` and `LB_CLOSE`
  with Pd's values; `LB_INIT` and `LB_CLOSE` are never sent to a C external, and a box of a class whose `LB_CLOSE`
  call sends (the descriptor's `close_sends` line, section 2.3) is refused by name in a sub-patch or an abstraction,
  where Pd makes that call when the patch closes. The descriptor generator probes the method with `loadbang 0`
  (`tests/tools/ext_descgen.py` `send_probes`) and `loadbang 2` (`measure_close_sends`), each to the object itself. The same desugar drops a connection from an
  outlet a C external's descriptor does not list, with a `dropped-connection` warning, as Pd's `canvas_connect` fails it.
- **ELSE's `lb` / `loadbanger`, lowered to vanilla boxes.** Decided: the desugar lowers these two classes itself
  (`extload.rs` `lower_else_lb`; the form and the refusals in `control/ext_q.rs` `else_lb_form`,
  `else_lb_init_escape`), and their C is not called; their descriptors stay, so the bare names are ELSE's classes when
  the library is loaded. Why not the C with a variadic outlet count in the descriptor: the constructor call carries the
  symbol creation arguments `-init` and `-fin`, but `-init` needs a bang at a time no C call of pdlang's has (`LB_INIT`). Vanilla boxes give all three forms. The box
  becomes a `[t b ... b]` of its N outlets (`loadbanger_bang` bangs them from the last to the first; every message
  into the box bangs them, as into the trigger), fed by a `[loadbang]`: at the box's index without a flag (Pd's
  `LB_LOAD` walk sends it there, among the canvas's `[loadbang]`s), through a `[del 0]` with `-fin` (its
  `clock_delay(x_clock, 0)` set in that walk, so it fires after the walk, among the other time-0 clocks in the order
  they were set), and for `-init` in an init canvas, a canvas no box holds whose parent is
  `hvinit::INIT_CANVAS_PARENT`: `pd_init_order` fires its loadbangs after the creation-time ones and before every
  other, in index order. Pd sends `LB_INIT` when it has read a file (`canvas_initbang`, src/g_canvas.c:1188-1201, from
  `binbuf_evalfile`, src/m_binbuf.c:1500): an abstraction instance's when the instance is created, the root file's
  last, every one before the `LB_LOAD` walk; each file's walk enters its `[pd]` sub-patches first. That order is the
  load-time walk's canvas ranks (`hvinit::pd_canvas_ranks`), so the init loadbangs are numbered by rank and box index.
  N follows `loadbanger_new`: truncated, clipped to 1..64; a connection from an outlet past N is dropped with a
  `dropped-connection` warning. Refused by name (`ext_q::ext_boxes`): creation arguments the constructor rejects
  ("[loadbanger]: improper args", no box: a third argument, a symbol after the count, a symbol other than the two
  flags), and an `-init` inside an abstraction whose bang may reach what does not exist yet when Pd sends it: a box
  outside the instance (through an outlet into the parent: the parent's `#X connect` lines come later), a send to a
  receiver outside the instance (it may be created later), or a send whose name is set at run time; a box outside
  is refused on any inlet, a cold one too. Within the instance everything exists, so an `-init` that stays inside it
  is exact. The walk stops at an inlet of a box inside the instance that only stores (`ext_q::inlet_only_stores`, each
  class from Pd's source: the right inlet of `f` / `i`, of the two-operand arithmetic, comparison and bitwise boxes, of
  `list split` / `append` / `prepend`): the value waits there, as in Pd, for a message the parent sends later (ELSE's
  `insert.pd` keeps its creation argument so, `lb -init` -> `args` -> `list split 1` -> `route float` into the right
  inlets of `list split $1` and `list prepend`). The hot inlet of the same box goes on, and a C external's other
  inlets stop nothing (its descriptor does not say they only store). Not modelled: a message `loadbang` sent
  into the box (it acts as the flags say in Pd; here it bangs as any message), and a table named by a box an
  abstraction's `-init` reaches but defined outside the instance after it. Rows: pdlang-else `tests/pd/pel_i_*`,
  `tests/pd/pel_ic_*` (the stores).
- **ELSE's `initmess`, `sr~` and `nyquist~`, lowered to vanilla boxes.** Decided: the desugar lowers these too
  (`extload/elseinit.rs`; the forms and the refusals in `control/ext_q.rs` `initmess_msgs`, `else_initmess_plan`,
  `else_sr_form`, `else_sr_refusal`), for lb's reasons: `initmess` outputs an `anything` message of symbol creation
  arguments (neither a float outlet nor float arguments, which is all the runtime's calls carry), and `sr~` /
  `nyquist~` call `value_get`, which the runtime lacks, and bang on `LB_INIT`. `initmess` keeps its descriptor; `sr~`
  / `nyquist~` have none and are ELSE's as `args` is (`else/<class>` always, the bare name with an ELSE descriptor
  loaded, `pdtree::elseargs::else_init_class`). `initmess` becomes a `[loadbang]` at its index (Pd's `LB_LOAD` walk
  sends `initmess_loadbang` there, among the canvas's `[loadbang]`s) into a message box that takes its edges and holds
  the messages `initmess_send` makes of the arguments (`Source/Control/initmess.c:18-133`, ported as it reads: a first
  symbol is the selector, else `list`; a symbol starting with `,` starts the next outlet message, one starting with
  `;` the messages to the receiver named next; a part that starts with a float is a `list`; a lone `list` selector
  before a part is a bang; no arguments: no output and the box goes), its `;` parts made `[s NAME]` boxes as every
  message box's are (`desugar.rs` `lower_pd_sends`). The arguments are the box's, `$` words already the instance's.
  A bang into it outputs again, as `initmess_output` does. `sr~` / `nyquist~` become an `lb -init` of one outlet
  (`lower_else_lb`, so the init numbering and the escape refusal are lb's) into `[samplerate~]` (Pd's `canvas_getsr`,
  which is `sys_getsr()` in a canvas that is not resampled), then `[* 0.5]` for `nyquist~`, `[/ 1000]` for `-khz` /
  `-ms` and `[swap 1] -> [/]` for `-ms` / `-sec`. ELSE writes `sr *= 0.001` (a float times the double 0.001, rounded
  to float) and `1./sr`: the float quotient `sr / 1000` is the same float for every float `sr` (`sr / 1000` lies at
  least 2^-34 of its size from any float rounding midpoint, the double product within 2^-52 of it), and a double
  quotient rounded to float is the float quotient (a double holds more than twice a float's bits); `[* 0.001]` is
  not (`48000 * 0.001f` rounds to 48.000004, ELSE's to 48; `44100 * 0.001f` to 44.100002, ELSE's to 44.099998). Refused by name (`ext_q::ext_boxes`): a message
  into any of the three from a box that may send more than a bang (`elseargs::bang_only_source` or `[bang(`: their
  methods `hz` / `khz` / `ms` / `sec` / `click` and Pd's "no method" post are not lowered), an `initmess` argument
  holding a `$` that is not the instance's, a `;` part to a name no `[r]` holds (the C sends to a name only when
  something holds it), a `[value]` name argument of `sr~` / `nyquist~` (`value_setfloat` on each output), their
  improper arguments (a float; a third argument to `sr~`), a canvas resampled by its or an owner's `block~` /
  `switch~` (their `dsp` method outputs the canvas's rate again when DSP starts), and an `sr~` / `nyquist~` inside an
  abstraction whose output leaves the instance (lb's `-init` rule). A root-file `sr~` / `nyquist~` passes the
  driver's class check only with `class_diagnostics` (`crates/pdlang-driver/src/driver/mod.rs`) taking
  `else_init_class` as it takes `args`. Rows: pdlang-else `tests/pd/pel_j_*`.
- **ELSE's `message` and `click`.** Decided: the desugar lowers `message` to a vanilla message box and drops `click`
  (`extload/elseinit.rs` `lower_else_message`, `lower_else_click`; the forms and refusals in `control/ext_q.rs`
  `else_message_plan`, `else_click_refusal`), before `initmess`. Neither has a descriptor: `message`'s `anything`
  method calls `canvas_realizedollar`, and `click`'s setup adds a `click` method to Pd's canvas class (`struct
  _glist`, which the runtime does not have); both are ELSE's as `sr~` is (`else/<class>` always, the bare name with an
  ELSE descriptor loaded, `pdtree::elseargs::else_init_class`, so the driver's root-file class check and
  `tests/tools/absdeps.py` know them in the pd modes; hvcc mode leaves them unknown). `message`
  (`Source/Control/message.c`) stores its creation arguments (a first symbol the selector, else `list`) and on each
  bang (and `click`) sends them through `message_send`, which is `initmess_send` with only its comments changed
  (`initmess_msgs`); with no arguments it sends a bang. A box whose every input is a bang (`bang_only_inputs`) and
  whose right inlet is unconnected becomes, at its own index, a message box of those messages, its `;` parts made
  `[s NAME]` boxes (`lower_pd_sends`): a message box sent a bang sends its `,` parts out of its outlet and then each
  `;` part to its receiver, which is what `message_send` does for the same atoms; `message_output`'s copy of the atoms
  before the first send changes nothing observable. Refused by name (`ext_q::ext_boxes`, which the static schedule
  reaches first through `is_pd_ext_target`): a connection into the right inlet (its proxy replaces the stored
  message), a message into the left inlet that may be more than a bang (`anything` replaces it, then sends it), and
  `initmess`'s argument and `;` refusals. `click` (`Source/Control/click.c`, `CLASS_NOINLET`, one bang outlet) bangs
  only from `click_click`, the canvas method Pd's editor calls on a mouse click on the abstraction's box: nothing on a
  headless device sends it, so the box becomes a comment, its connections are dropped and a `never-fires` warning
  names it. What only it fed stays and never fires (the dead-chain pass, `desugar/neverfire.rs`, drops a chain only
  where it holds a refused box). A patch that sends to a canvas name (`[s pd-...]`, a `; pd-...` part) keeps every
  `click` box and refuses it by name: a `click` message there reaches `click_click`. Pd's `class_addmethod` on
  `canvas_class` posts nothing (the oracle's trace of `pel_k_click`). Rows: pdlang-else `tests/pd/pel_k_*`.
- **A loaded class over pdlang's own kernel.** Pd loads an external for a class it does not have built in, so a bare box
  name that a loaded descriptor describes is that external even where pdlang lowers a cyclone transcendental of the name
  itself (`tanh~`, `atan2~`, `poltocar~`, `cartopol~`, the `UNOPS` of `crates/pdlang-control/src/cyclone_classes.rs`):
  ELSE's `cartopol~` with ELSE's descriptor runs ELSE's C. `cyclone/<name>` keeps the kernel (its descriptor is not
  searched for), and so does hvcc mode, which loads no descriptor. The load records the bare names it found a descriptor
  for on its thread (`cyclone_classes::set_ext_path_classes`; the driver builds a patch's modes at once, a thread each; a
  compile without `--ext-path` clears it, `crates/pdlang-codegen/src/compile.rs` `build`), and
  `is_cyclone_unop` / `is_cyclone_trig2` / `lower/signal.rs` `cyclone_unop` answer no for them. A patch with both spellings
  is the external for the bare box only, as Pd finds the external by the bare name and cyclone's class by the prefixed
  one: the desugar does not rename `cyclone/<name>` for a cyclone signal class pdlang lowers
  (`cyclone_prefixed_external`, `cyclone_classes::is_cyclone_signal_class`), so `cyclone/tanh~` keeps the kernel beside
  ELSE's bare `tanh~`.
- **The exact file name.** A descriptor is found by its exact file name, whatever the filesystem's case rule: each
  directory is listed once per compile (`read_dir`; one that cannot be listed is an error naming it), and a dir holds
  `<class>.desc` only when one of its entries has that name byte for byte (`desc_in_listing`). Opening
  `<dir>/<class>.desc` directly would, on a case-insensitive filesystem (macOS's default APFS), give vanilla's `clip~`
  cyclone's `Clip~.desc`, and the compile would stop on the `class` key check; with the listing `clip~` stays vanilla's
  built-in class and `Clip~` loads its descriptor, each its own class (`extpath_tests.rs`
  `vanilla_clip_and_cyclone_clip_are_two_classes`; the listing test pins the macOS case on any host).
- **The registry is the compile's.** A compile (`compile::build`'s load, the `dev` commands' `diag_patch`) starts its
  thread's registry empty (`start_ext_registry`) before it loads, so two compiles of one process, one after the other or at
  once on two threads (a library user, a test binary), each see only their own loads and the built-in classes; the
  registry stays the thread's after the compile, for the header the driver writes from it. The control plan runs on a
  thread of its own (`ControlPlan::build`, `static_refusal`, a larger stack), which takes the caller's registry as it takes
  the compile's other settings. A loaded descriptor is leaked once and interned (a load of an equal one takes that entry),
  so the `&'static ExtClass` a lookup returns stays valid and compiling the same descriptors again takes no more memory.
  A load on a thread that has started no compile (a unit test calling `ExtClass::load_ext_path` itself) registers its
  classes process-wide, for every such thread: unit tests load
  classes under names no other test uses: the fixture descriptors `crates/pdlang-control/testdata/extpath/fixtures/pfx*.desc`
  (one per shape the lowering builds: a signal unit with inlet scalars, a mixed unit with and without a clock, control
  classes with forwarding and float inlets, list outlets of one and two atoms; no C defines them, the tests read the IR,
  the queue plan and the header) or descriptors a test writes to a temp dir.
- **The derived kinds.** Lowerability is read from the descriptor's lets (`ExtClass::kind`), not from a class list: a class
  with a signal let is a unit (the signal seam, 2.5); one with no signal let is a control class (the queue calls it, 2.6);
  a unit with no signal outlet is also a call target (mixed) when it has a clock or a message outlet, so that what it
  sends reaches the patch only as messages (`avg~`, `peakamp~`). Every unit, mixed or not, takes a call of a
  method a message into it names (2.5: the queue calls the unit's instance; only a mixed unit's outlets are arms of the
  call). A clock is taken after each call and fired from the queue whatever the kind (`lower/unit/ext.rs`,
  `control/ext_q.rs`: keyed on the descriptor's `clocks`), so a unit with a clock whose outlets are all signals is a
  plain unit: its clock can send nothing the patch reads (ELSE's `ffdelay~`, whose clock only calls
  `canvas_update_dsp`). Such a unit is never mixed: a mixed unit's outlets are read as message edges, and its signal
  outlet would then be refused as a message into the signal object it feeds. A class that sends from `perform` is the kind its
  lets make it, its sends run by its perform target (2.7). A class that
  has a clock, a signal outlet and a message outlet (`ExtClass::sends_from_clock`: ELSE's `ramp~`, whose clock bangs
  its message outlet, and `envgen~`) is a plain unit too: its clock's sends are the arms of its clock target, and the
  queue calls the methods of its main inlet, its float method included (2.7). `externals/descriptors/` holds the embedded descriptors
  byte for byte, and they derive `bob~` and `lrshift~` units and `choice` a control class (a unit test,
  `extpath_tests.rs`). No reader uses a class list: every one asks the descriptor (`ExtClass::is_unit`,
  `is_control`, `is_mixed`; `control/build_queue.rs` `pd_ctl_outlet`, `lower/delay.rs` `ctl_outlet`, `lower/resolve.rs`),
  and the harness reads the kind a library manifest gives (`tests/tools/ext_descgen.py` `MANIFEST` for the core's classes).
- **Errors.** A `<dir>` that is not a directory, in every mode (`the --ext-path directory '<dir>' does not exist or is not
  a directory`: a mistyped folder that silently loses a class is worse than for `-I`); a descriptor that fails validation
  (`<file>: ` and `parse_descriptor`'s text, which names the class and the key, or the format, 2.3); a file named for another class (key
  `class`); a class the lowering cannot build (`kind`'s reason). A class with no descriptor anywhere keeps the
  `unsupported object class` error, with the note `no '<class>.desc' in the --ext-path directories (...)` (in hvcc mode the
  note says that hvcc mode reads none).
- **What a user links.** `-emit-header` names a loaded class's setup symbol and its descriptor's `library` line, says it is
  not in `libpdlang_ext.a` (which holds the built-in classes only) and that the user links its own C, and declares its
  setup function apart from the built-in classes'. For a class the library does not build, the user compiles the external's C
  with `-DPD` (as Pd's `extra/makefile.subdir` does; Pd's `loop~.c` defines its class only under it, and
  `tests/tools/ext_descgen.py` compiles with it too) and `-I externals/include`, and links it beside the object, which
  carries the runtime the external calls (docs/USER-GUIDE.md, "Your own external").
- **The test external.** `byogain~` (`crates/pdlang-control/testdata/extpath/src/byogain~.c`, this project's own, GPL-3.0-or-later):
  one signal inlet and outlet, the signal times a gain, its float creation argument or its `gain` method's; no vanilla,
  cyclone or ELSE class has its name, and neither `externals/descriptors/`, `externals/build.sh` nor libpd holds it.
  Its descriptor is `crates/pdlang-control/testdata/extpath/descriptors/byogain~.desc`, written by `ext_descgen.py --class
  'byogain~' --setup byogain_tilde_setup --src crates/pdlang-control/testdata/extpath/src/byogain~.c` (`test_ext_descgen.py`
  checks it byte for byte). The 5 `p365` patches of the suite's `tests/cases/extpath.mk` (`tests/patches/extpath/`)
  render it bit for bit as libpd does with the same C linked in (`exact`) with a line-exact trace in both pd modes.
  `crates/pdlang-control/testdata/extpath/byo/loop~.desc` is the bring-your-own path's descriptor of Pd's `loop~` (its `library`
  line `byo`, the built-in one's but for it), kept out of that folder: a folder holding it would replace the built-in
  descriptor, with the `ext-descriptor-override` warning.
- **Its methods.** A message that calls a method of a loaded unit (`byogain~`'s `gain 0.3` from a `loadbang`, a host's
  `gain $1`) is a call on the run-time queue, as for every unit (2.5), as are the built-in `loop~`'s `set 0.5` and
  bang: the suite renders them bit for bit as libpd does (`p365c`, `p365d`; `tests/cases/xmeth.mk`), and keeps `set
  foo` (a symbol argument) refused.
- **Not done.** `dev queue-diag` does not take `--ext-path`.
- **The cyclone repo.** The cyclone externals also live in their own repository, `pdlang-cyclone` (beside
  this one), written to be copied as the template of another externals library: the vendored C verbatim under `src/` with
  `PROVENANCE` and `licenses/` (the repo's own files are GPL-3.0-or-later), `manifest.txt` (one row per class: setup, source,
  upstream path, licence, kind, `heap_msg`, creation-argument vectors; and the library's include directories, cross-target
  flags and library name: everything library-specific), `descriptors/` (committed), `tests/signal`, `tests/pd` and `tests/lib`
  (patches that create a cyclone class), `tests/suite/` (those patches as a family of the compliance suite, written by its
  `scripts/gen_suite.py`) and a Makefile with no cyclone logic. Its targets run in this project's image with `PDLANG=<checkout>` and write only under `O=`: `descriptors`
  (`tests/tools/ext_descgen.py --manifest`, the bring-your-own path over a whole manifest: the 65 descriptors equal
  `externals/descriptors/` byte for byte), `check-descriptors`, `check-lets` (`ext_descgen.py --check --manifest`), `lib
  TARGET=native|wasm32|arm` (`externals/build.sh --classes`: the classes alone, linked after the patch object, which
  carries the runtime), `check-provenance` and `check`. This tree pins the repo's git tree in `ci/cyclone.pin` and mounts it
  read-only from `PDLANG_CYCLONE_SRC`; the leg `cyclone-ext` (not in `quick` or `full`, which never read the repo) checks the
  pin, runs `make check`, the arm pool checks and the repo's `make suite`: its family through `make -C tests validate
  check` with `--ext-path=<repo>/descriptors` and the repo's C, the `tests/lib` patches also linked with a library of their
  classes alone and no runtime library (`ci/README.md`). The leg is one for every externals library repo (`ci/run.sh`'s `ext_lib`,
  given the repo's label, its variable and its pin file): the pdlang-else repo, built on this template, is pinned in
  `ci/else.pin`, mounted from `PDLANG_ELSE_SRC` and run by `else-ext`. The cyclone repo also
  holds cyclone's census (`census/ext_census.py`, its `docs/EXTERNALS.md`) and the tests of its classes through the runtime.
  Pd's `extra/` classes (`lrshift~`, `bob~`, `loop~`, `choice`, `sigmund~`, `fiddle~`) stay here: they are vanilla Pd's and the core's
  built-in externals, `byogain~` the core's test external for the descriptor and link path.
- **What the core holds.** The compiler embeds only Pd's `extra/` descriptors (`DESCRIPTORS` of `control/ext.rs`: `bob~`,
  `choice`, `fiddle~`, `loop~`, `lrshift~`, `sigmund~`; `externals/descriptors/` holds those six and `externals/build.sh` builds them, every
  class with `-DPD` as Pd's `extra/makefile.subdir` does, beside the core's one shared source, Pd's FFT entry points
  over Ooura's FFT, `externals/src/pd/fft.c`, which `sigmund~` calls: docs/DESIGN-extra-fft.md 2.1): a cyclone class
  lowers only from a descriptor loaded with `--ext-path` (the pdlang-cyclone repo's `descriptors/`), and a box of one
  without it is an `unknown object class`. The core's tests and legs create no cyclone class: the unit tests use the
  built-ins (`loop~`'s descriptor also under other names), `byogain~` and the fixture descriptors (above), and the compliance suite's `tests/cases/externals.mk` (its `-extlib` rows and `make -C tests extlib` among them) the built-ins. The
  compiler reads no class name of an externals library: a method a descriptor lists is a call (`scale`'s `classic`
  among them, measured against libpd by the repo's `p273a33_scale_classic` row). The class lists of `classes.rs`
  (`PD_LOWERED_EXTERNALS`, `PD_LOWERED_CONTROL_EXTERNALS`, `PD_LOWERED_MIXED_EXTERNALS`) are read by no test, harness
  or compiler path, and leave with the next change to that file.

### 2.11 Per-value lets

A class of a `letvalues` line (2.3) is built only at the values that give the lets of its `inlets` / `outlets` lines;
every other value is refused by `ExtClass::check_shape`. This section designs the lowering of the other values from
measurements: each class's lets, proxies, inlet scalars, heap and sends at every value of the generator's grid, and a
census of the boxes that meet the refusal. The first three steps are built (the `letshapes` line, its reader and the
generator's measurement of it; then the control classes built at a row's value, their lets read per box; then the
signal classes): a box of a class of one `letvalues` entry is lowered at a value of a row (`router 5`, `selector 6`,
`xfade~ 2`, `select~ 7`). The steps are at the end. A claim marked *hypothesis* was not measured.

**What was measured.** ELSE's manifest (pdlang-else) lists 20 classes under `letvalues`: the 18 of 2.3 and `xgate~`,
`xselect~` (`arg0=<2` each: an outlet, or an inlet, per channel). A measurement script kept outside this repository
imports the descriptor generator and builds each class under the externals runtime as `--survey` does (the
generator's driver: the constructor and `describe`, no `dsp`), then creates it at each value of the `letvalues` grid
(the integers -2..8, each +- 2^-8, and -100) in each entry's atom, the atoms before it 1, and at 12, 16, 32, 64, 100
and 1000 past the grid; it records the inlets and outlets as created, the proxy inlets, the constructor's inlet
scalars and the heap (`heap_hi`), and, for a class with a `sends` line, `measure_sends` at that value with the outlet
tokens `list_outlets` writes from it (`c:list<N>`), for a signal class with a list outlet `measure_perform_lists`. The
two classes with two entries (`mtx~`, `spread~`) are also created on the integer grid 0..8 x 0..8 of both atoms. All
20 took 30 s of wall time; a probe of single instances checked the sends findings below against the emitted messages.

**What the measurements show.**

- At every value the lets are one class's lets with one let repeated: a count of `a * n + b` of one token, where `n`
  is the value truncated (`(int) f`) and clipped below, or for `xgate2~` and `pan~` the value itself rounded up (their
  outlet loop runs while `i < n` on the float), with a fixed prefix and suffix. The kinds never change with the value
  (a signal class stays a signal class, `xgate~`'s list outlet stays last), so `ExtClass::kind` is the class's at every
  value. Measured over the grid and past it; every value past 8 the script reached gave the same rule, `xfade~`'s
  ending at 64 (`xfade_new` clips its channels there, so `xfade~ 1000` is `xfade~ 64`); at 1000 every other
  constructor failed under the driver (its heap), and `selector 64` was made but the driver did not describe it.

  | Class (atom) | Least n (any value below gives it) | Lets at n | Heap at n = 2, 3, 4, 8 (bytes) |
  |---|---|---|---|
  | `xfade~` (0) | 1 | in `s`x(2n+1), out `s`xn; the mix inlet's scalar on inlet 2n | 80, 128, 160, 320 |
  | `select~` (0) | 1 | in `s`xn, out `s` | 0 |
  | `xselect~` (0) | 1 | in `s`xn, out `s c:list2` | 16, 32, 32, 64 |
  | `xgate~` (0) | 1 | in `s`, out `s`xn `c:list2` | 16, 32, 32, 64 |
  | `unmerge~` (0) | 2 | in `s`, out `s`x(n+1) | 0 |
  | `rotate~` (0) | 2 | in `s`x(n+1), out `s`xn; the position's scalar on inlet n | 98464, 131264, 164080, 295296 |
  | `xselect2~` (0) | 2 | in `s`x(n+2), out `s`; the scalar on inlet n+1 | 16, 32, 32, 64 |
  | `xgate2~`, `pan~` (0) | 2, rounded up | outlets `s`xn; the inlets the lines' | 16, 32, 32, 64; `pan~` 49248, 49264, 49264, 49296 |
  | `autofade~` (1), `autofade2~` (2) | 1 | in `s`x(n+1), out `s`xn | 544, 832, 1088, 2176 |
  | `shift` (0) | 1 | out `c:float`xn | 32, 48, 48, 96 |
  | `robin` (0) | 1 | out `c:list1`xn | 16, 32, 32, 64 |
  | `router` (0) | 2 | in `c c:float`, out `c:list1`xn (past outlet 1 measured by a row's `sends`, below) | 16, 32, 32, 64 |
  | `delace` (0) | 2 | out `c:list1`, then `c:anything`x(n-1) | 16, 32, 32, 64 |
  | `unmerge` (0) | 2 | in `c c:float`, out `c:list1`, then `c:anything`xn | 32, 32, 48, 80 |
  | `listspread` (0) | 2 (and 1 at 1) | out `c:anything`xn | 80, 96, 96, 128 |
  | `selector` (0) | 2 | in `c`x(n+1): the left, then n proxies of `_selector_proxy` (`float`, `anything`) | 176, 272, 352, 704 |
  | `mtx~` (0, 1) | 1 | in `s`xn0, out `s`xn1 | 352 at 1 x 1, 2256 at 8 x 1, 464 at 1 x 8, 3200 at 8 x 8 |
  | `spread~` (0, 1) | 2 | in `s`x(n0+1), out `s`xn1; the scalar on inlet n0 | 48 at 2 x 2, 112 at 8 x 2, 96 at 2 x 8, 160 at 8 x 8 |

  The heap grows with n (the runtime's blocks are rounded to 16 bytes). For `xgate2~` and `pan~` it also steps
  inside a piece their lets hold on ((k, k+1]): 16 bytes at 2 + 2^-8, 32 at 3 - 2^-8 and at 3 for `xgate2~`, so a
  piece's heap is the largest measured over its points, the piece's upper end among them (*hypothesis*: the heap
  does not fall as the value grows, so that bound holds between the points). `mtx~`'s heap is not the sum of its
  atoms' (3200 bytes at 8 x 8, 2368 summed: a cell per inlet and outlet pair); `spread~`'s is (160 both ways).
- `sends` per value. `shift`'s measured sends are right at every value (each outlet `k:1` for `bang`, `float` and
  `shift`). For the others the generator's probes reach only the first lets, and their counts at larger values are
  wrong: `robin` sends one message per call from the next outlet (seven floats into `robin 3` came out of outlets
  0, 1, 2, 0, 1, 2, 0), but its outlets past the first were measured `unbounded` or not at all (`measure_sends` takes
  an outlet whose count goes from 0 after one round of state-building messages to 1 after four for one that grows);
  `delace`, `unmerge` and `listspread` send one message per outlet per `list` (`delace 4` given 9 atoms: four lists of
  2 or 3), measured `unbounded` on the outlets the short probe list (3 atoms) does not reach (the same test, between
  the short and the long list); `router` and `selector` open the outlet or input a float into their last inlet names,
  and the generator sends that inlet only 1 and 100, so `router`'s outlets past 1 were never sent from (written
  `c:anything` instead of `c:list1`; *hypothesis*: each is `c:list1` as outlets 0 and 1 are) and `selector`'s
  inputs past the second measured `none` (a 2 into the last inlet of `selector 3` opens its third input, inlet 2,
  which then passes a float: measured). `selector`'s last proxy is the control inlet at every n (`p_id > p_n` in
  `selector_proxy_float`), so its entries are `none` and every other proxy's are `0:1`. Past 12 the perform-list
  probe of `xgate~` and `xselect~` saw no list from their status outlet (*hypothesis*: a channel's fade outlasts the
  probe's 64 blocks at those counts).
- What reads the per-value lets beyond the lets themselves: the inlet scalars move with the inlets (`xfade~`'s mix
  inlet is inlet 2n, `rotate~`'s position inlet n; `pan~`'s and `xgate2~`'s stay), and the heap (`heap_ctor` is a
  `const` for each of the 20) grows with n.

**The census.** Every `#X obj` box of the 20 classes (a bare name or `else/`) in ELSE's abstractions (porres/pd-else
at `ea4610c`, `Abstractions/`, 347 `.pd` files, read on the host) and in the FFT corpus (27 files), classified by
`check_shape`'s rule (the generator's `letvalues_build`): 256 boxes in 104 ELSE files, of which `check_shape` builds 220
and refuses 36, in 27 files; no box has a `$` argument or a symbol at or before an entry's atom; the FFT corpus has
none of the 20. Per class (refused, by value; built):

| Class | Refused (value: boxes) | Built |
|---|---|---|
| `select~` | 1: 5, 3: 3, 4: 1, 5: 1, 7: 1 (11 boxes, 7 files) | 13 (2: 10, no atom: 3) |
| `xselect~` | 2: 7 (5 files) | 0 |
| `router` | 3: 4, 5: 2 (6 boxes, 5 files) | 179 (no atom: 158, 1: 2, 2: 19) |
| `unmerge` | 3: 5 (4 files) | 23 (no atom: 18, 2: 5) |
| `xfade~` | 2: 4 (4 files) | 1 |
| `xgate~` | 2: 1, 4: 1 | 0 |
| `selector` | 6: 1 | 3 |
| `autofade2~` | none | 1 |

Every refused value is at most 7, inside the measured grid. `select~ 1` is refused because `select~`'s lines are its
default of two inputs (`arg0=2..<3`), so the one-input value is another shape.

**The descriptor form: a `letshapes` line, format 12.** A new optional line after `letvalues`, written only for a
class with a `letvalues` line of one entry, lists the pieces of that entry's grid whose lets are not the lines', each
with everything that differs there:

    letshapes arg0=2..<3 in s s s s s out s s heap 80 scalars 4=ctor ; arg0=3..<4 in ... ; arg0=8 in ...

A row is `arg<i>=<range> in <lets> out <lets>`, then `heap <bytes>` (the largest over the piece's points), `scalars
<entries>` (the `inlet_scalars` grammar over the row's inlets), `proxies <entries>` (the `proxy_inlets` grammar) and
`sends <entries>` (the `sends` grammar, proxy entries included), in that order: `heap` on every row, `sends` on every
row of a class with a `sends` line, `scalars` and `proxies` on a row that has any; rows are joined by ` ; ` as
`variadic table` rows are.

The generator (`ext_descgen.py` `measure_letshapes`) writes the line only for a class its library's manifest lists
under `letshapes` (a `letshapes <class>` header line, or `--letshapes` beside `--letvalues` for one class), and refuses
it for a class not listed under `letvalues`, whose `letvalues` line is not one entry, or whose `variadic` or `words`
line gives its outlets. Over the grid of the entry's atom (`letvalue_pieces`, the atoms before it 1) it writes one row
per run of adjacent pieces whose lets are neither the lines' nor a failed constructor's (`letvalue_runs`; `xfade~`'s
integer 2 and its (2, 3) are the row `2..<3`): the lets as the constructor made them at the run's first point; the
heap the largest of the constructor's (`heap_hi`) over the run's points (`piece_points`: k for an integer, k + 2^-8
and k + 1 - 2^-8 for the piece between); `<inlet>=ctor` for each signal inlet the constructor gave a scalar at a
point of the run (the runtime gives the inlet the constructor's value, as for the lines' `ctor` entries); the proxy
inlets, refused when they differ between the run's points; and the `sends` below, measured at every point of the
run, whose message lengths give the list outlets theirs (`list_outlets`), or, for a signal class with a list outlet,
`measure_perform_lists`. No manifest lists a class under `letshapes` until step 2, so every committed descriptor is
as without the key. A per-value table rather than a rule (`in s*(2n+1)`)
because it claims only measured values, as `letvalues` does, and every refused box of the census is inside the grid;
a rule would extrapolate past 8, where only a few points were measured and the clips differ by class (64, 512, 4096
in ELSE's sources). The key is format 12 (`KEYS`, `FORMAT_MAX` 12), as every new key has a format: a reader of format
11 refuses such a descriptor by its `format` line before it reads a key, rather than miss the rows. `letvalues` keeps
its meaning and its refusal text (the lines' ranges); a value in a row is the row's shape, and a value in neither
stays refused by `check_shape` with its current text.

The reader (`control/ext.rs`, beside `parse_letvalues`) refuses, naming the class, the key and the row: a row whose
atom is not the `letvalues` entry's (or a class whose `letvalues` line has two entries: their joint heap is not
measured, below); a range of the `LetRange` grammar that is not ascending and disjoint from the other rows' and from
the entry's `letvalues` ranges, or that reaches above the grid's last integer (8); lets the `inlets` / `outlets`
grammar does not read, a list outlet with no length (`c:list`; a `variadic table` row may have one, a row may not: the
queue builds an arm of N floats for it), and a row whose lets derive another `kind` than the lines'; `scalars` or
`proxies` entries past the row's inlets or on an inlet of the wrong kind; `sends` entries naming a selector that is no
method (or proxy method) or an outlet past the row's outlets; a row with no `heap` (the generator writes it on every
row), with no `sends` on a class with a `sends` line, or with `sends` on a class without one; a row not of the form
above (its parts out of order or one given twice among them). A row on a class with a `words` line, a `variadic
table` or a `CREATION_RULES` entry is refused: none of the 20 has one, and `box_outlets` would have two sources for
the outlets. The refusal is ``descriptor of `<class>`: key `letshapes`: row `<row>`: <why>`` (the unit tests of
`control/ext_letshapes_tests.rs` pin each).

**The API.** `ExtClass::box_lets(&self, args) -> BoxLets<'_>`: the lets, proxies, inlet scalars, sends and heap of a
box, the row's (`ExtClass::letshapes`, a `LetShape` each) when atom i of the entry is a float in a row's range
(rounded to a 32-bit float as `check_shape` compares it) and every atom before it a float, else the class's, `heap`
then `None` (the class's heap rules give it); each field borrows from the row or the class, so no class's lets are
copied. `box_outlets` is its outlets (with the `CREATION_RULES` and `words` cases as they are). Built.
`check_shape` builds a value in a row for every class, a unit's too, and a value in no row stays refused with its
`letvalues` text (`router 9`, `select~ 9`). Built.

**The consumers.** Every reader of a class's lets is listed here by function, from `git grep -n
'box_outlets\|\.outlets\b\|\.inlets\b\|proxy_inlets'` over `crates`, `harness` and `tests/tools`, and the readers of
`proxies`, `sends`, `inlet_scalars` and `signal_lets`; each that takes the class where the box is needed reads
`box_lets` instead.

- Per box already, through `box_outlets`: `ext_q.rs` `ext_boxes` (the runtime's outlet cap and `out_lets`), `ext_arms`,
  `sends_from_perform_wired`, `perform_send_refusal`, `pd_ext_q` (the outlet an edge leaves); `extload.rs`
  `missing_ext_outlet`; `lower/unit/ext.rs` `ext_unit_inlets`, `freed_here`; `ext.rs` `extrt_counts_with_heap`, and
  `box_heap` through it.
- The class's lets, to be the box's: `ext.rs` `inlet_records` (the inlets and proxy 0, for the runtime's inlet cap:
  `ext_boxes`, `extrt_counts_with_heap`), `proxy` (`ext_q.rs` `is_ext_call_inlet`, `pd_ext_q`), `inlet_scalar` and
  `ctor_scalar` (an inlet index past the lines' at `xfade~ 2`), `symbol_args_refusal` (its inlet scalars),
  `sends_the_list_it_got` (`resolve_ext_msg`), `messages_per_call` (the queue's bound per call), `check_shape` and
  `heap_ctor_bytes` / `box_heap` (the row's heap); `ext_q.rs` `ext_boxes` (`in_lets`, the empty-inlets test),
  `forwarded_selector`, `writes_float`, `resolve_ext_msg` (the inlet count), `pd_ext_q` (the inlet bound, `sig_main`,
  the inlet kinds); `lower/unit.rs` `unit_class` (`n_in` / `n_out` by name, from the lines), read per box by
  `unit_class_at` and by `resolve.rs` `resolve_edge_class` (the outlet bound of a block unit's edge);
  `lower/unit/ext.rs` `is_call_edge` (the inlet's kind) and `ext_unit_inlets` (its loop over the signal inlets).
  Built for the control readers: `inlet_records`, `proxy`, `sends_the_list_it_got` and `messages_per_call` take the
  box's creation atoms, and `inlet_scalar`, `symbol_args_refusal`, `ctor_heap` (so `heap_ctor_bytes`, `box_heap` and
  `instance_heap`) and `extrt_counts_with_heap`'s inlet and signal counts read `box_lets`; in `ext_q.rs`
  `forwarded_selector`, `writes_float` and `resolve_ext_msg` take the atoms, and `ext_boxes` and `pd_ext_q` read the
  box's inlets. Built for the unit readers: `ctor_scalar` takes the box's creation atoms and reads `box_lets` (its
  callers in `ext_q.rs` `writes_float` and `resolve_ext_msg`, and in `lower/unit/ext.rs` `is_call_edge` and
  `extrt_in_lets`), `unit_class_at` gives a C external's `n_in` / `n_out` from the box's lets (`unit_class` keeps
  the lines', a reader that asks only whether a class is a unit), `resolve_edge_class` bounds a unit's outlet by
  `unit_class_at`, and `is_call_edge` and `ext_unit_inlets` read the box's inlets. `extload.rs`
  `missing_ext_outlet` was per box already.
- Class-level and unchanged, because the reader keeps the kinds: `ext.rs` `kind`, `sends_from_perform`,
  `sends_from_clock`; `lower/unit/ext.rs` `main_inlet_takes_no_float` (the first inlet); `resolve.rs` `fold_fanin`,
  `build.rs` `bgm_feedback_close`, `delay.rs` `signal_loop_check` and `pd_order_src` (whether a class is a unit, or
  has no signal outlet); `words_lets_refusal` and `check_table` (no row on such a class).
- The generator: `tests/tools/ext_descgen.py` `describe_class` (writes the line), `proxy_entries` (each row's proxies),
  `survey_expect` / `survey_class` (`--survey` compares the instance's lets at a row's value with the row's, read by
  `letshape_rows`). Built.
- The grep's other hits are not a class's lets: the expression boxes' `inlets` (`sigexpr.rs`, `sigexpr/inlets.rs`,
  `eval.rs` `eval_expr`, `ctlexpr.rs`, `desugar.rs` `sigmeth_class`), `text.rs`'s sequencer outlets, `clone.rs`
  `router`, `plans.rs`'s `adc~` channels and the unit tests.

**`sends` per value.** The row's `sends` are measured at the row's points, with two changes to `measure_sends` that
only a row's measurement makes (`first_reach`, `inlet_values`; the class's own `sends` line is measured as before, so
no committed descriptor moves): an outlet counts as growing only when its count after the short list, or after one
round of state, is not 0 (a count going from 0 to 1 is an outlet first reached, not one that grows); and the inlet
values take each integer 0..n-1 beside `SEND_INLET_VALUES`, n the row's largest point rounded up
(`row_inlet_values`), so `router`'s right inlet and `selector`'s control proxy open every outlet and input. The
generator's self-test pins both on a synthetic class shaped as `router` and `delace` (a float out of the outlet its
right inlet names, a list's atom k out of outlet k): at its value 4 the class's measurement gives `float=0:1,1:1
list=0:1,1:1,2:1,3:unbounded`, a row's `float=0:1,1:1,2:1,3:1 list=0:1,1:1,2:1,3:1`. ELSE's descriptors,
regenerated with their rows (pdlang-else's manifest lists the seven control classes under `letshapes`), confirm it for
six of them at every row (3..8, `shift`'s and `robin`'s from 2, `listspread`'s at 1 and from 3): `shift`, `delace`,
`unmerge` and `listspread` send `k:1` from each outlet, `router` `c:list1` from each (its outlets' token measured), and
`selector`'s data proxies `0:1` and its control proxy `none`. `robin` is measured `k:1` on each outlet but at 6, where
outlets 2 and 3 have no entry, and at 7, where outlet 1 has none: its `anything` sends one message per call from the
outlet its index names and steps the index, so the probe's messages reach the outlets in turn and its rounds of state
skip some (*hypothesis*); each call sends one message, which the row's other entries bound
(`messages_per_call` 4 at 6), and the queue builds a call's arms from the box's outlets, not from its `sends`. A
row's `sends` replace the class's for the box, and `messages_per_call` is then the row's.

**`unmerge` and `PD_EXT_LONG_LIST_REFUSAL`.** The two do not meet in one rule. `unmerge` (and `delace`) have a `list`
method and a `c:list1` first outlet at every value, so `sends_the_list_it_got` holds at every row and `resolve_ext_msg`
refuses a list of two or more floats into `unmerge 3` as into `unmerge` (`ext_q.rs` `PD_EXT_LONG_LIST_REFUSAL`; its
text names `scale`, another class). The rows make `unmerge 3` build for a float, a bang or a one-float list, which
cut nothing (a float into `unmerge 3` sends that float from outlet 0). What it sends for a longer list is a function
of the list's length L, the group size s (creation atom 1, or the float of its right inlet at run time) and n:
`unmerge 3` given 12 atoms sends floats 1, 2, 3 from outlets 0..2 and a list of 9 from outlet 3; given 2 atoms, two
floats. The queue knows L at compile time, so a per-outlet rule over (L, s, n) would make each outlet's length a
constant there; no descriptor line holds such a rule, and the right inlet's s is a run-time value. So the long-list
refusal stays for `unmerge` and `delace` until a separate design of list-splitting rules (a step below). Measured:
`unmerge 3` and `delace 3` given `[1 2 3(` are refused with `PD_EXT_LONG_LIST_REFUSAL`'s text in both pd modes, and
each builds for a float (its first outlet sends it), against libpd running ELSE's C. The rows moved the census's 5
`unmerge 3` boxes past the lets refusal; where every `unmerge` box stops now, and what reaches it, is measured below
(*Lists: the census*), and the design of the lists they are refused for follows it.

**Lists: the classes.** `sends_the_list_it_got` holds for 20 classes of pdlang-else's committed descriptors (a `list`
method and a `c:list1` outlet, at every value: the `letshapes` rows of `delace` and `unmerge` keep outlet 0
`c:list1`, and `routeall`'s table rows every outlet): `ceil`, `cents2ratio`, `delace`, `floor`,
`fold`, `hz2rad`, `loop`, `op`, `quantizer`, `rad2hz`, `ratio2cents`, `rescale`, `rint`, `routeall`, `sign`, `sort`,
`tanh`, `trunc`, `unmerge` and `wrap2`; and one of pdlang-cyclone's, `scale` (not measured here). A list of two or
more floats into any of them is refused with `PD_EXT_LONG_LIST_REFUSAL`; a float, a bang and a list of one float
build.

**Lists: the census.** The ELSE abstraction census (`docs/DESIGN-else-canvas.md` section 1) rerun on a release
build of this tree, pdlang-else at its pin: the 126 targets (ELSE's `Abstractions/Audio` and
`Abstractions/Merda/Modules`, each compiled as a top-level patch in pdlang mode, every refusal listed by
`blockers.py`, `--max 1000`, 60 s a compile) and the 72 other abstractions that
hold a box of the 20 classes, compiled the same way; then every `#X obj` box of the 20 classes in ELSE's
abstractions (porres/pd-else at `ea4610c`, help files left out: 414 boxes in 123 files, none of `ceil`, `floor`,
`trunc`, `hz2rad`, `rad2hz` or `delace`) matched to the rows at its file and line, its inlets' feeders read from the
file. 190 of the 198 compiles ran to their end, 8 stopped (2 timed out, 6 at a box or an error the census cannot
neutralise); 5,057 rows. Measured:

- Six rows meet `PD_EXT_LONG_LIST_REFUSAL`, on five boxes: the three `else/loop` boxes of `bl.osc~` (`[pd square]`,
  `[pd tri]`, `[pd saw2]`), each sent `[1 $1(` (a list of two whose second atom is the instance's run-time value);
  `brane.m~`'s `else/unmerge 2 1` (fed by `else/default 1 1`); `sequencer`'s `else/unmerge` (fed by `else/order`,
  whose outlet is `c:list2`), in its own compile and in `pattern`'s.
- No row of any other class of the 20 is the long-list refusal: the boxes the compiles reach stop at the runtime's
  cap of 128 instances (33 `loop`, 7 `rescale`, 1 `op`), at `routeall`'s creation atoms outside its `variadic table`
  (4 boxes: `creation arguments (N) are not covered by the descriptor`), or have no row (built, or sent nothing).
- The 28 `unmerge` boxes: 3 at the long-list refusal (above), 1 at the instance cap (`frac2dec`'s first, inside
  `pitch.shift~`), 24 with no row: no compile sends them a message. The right inlet (the group size's) is
  unconnected on all 28, so the group size is the creation atom 1 at every box: 0 (or absent, a group of 1) on 23, 1
  on 2, 3 on `multi.vsl`'s `unmerge 3 3`, 4 on `zbiplot`'s `unmerge 2 4`. Every box has its outlets 0 and 1
  connected; the extra (last) outlet is connected on 3 (`morph`'s and both of `multi.vsl`'s).

| Box (file:line) | Creation atoms | Fed by (inlet 0) | Stop | List length at compile time |
|---|---|---|---|---|
| `sequencer`:52 | (none) | `else/order` (`c:list2`) | long list (own compile and `pattern`'s) | yes: 2 |
| `brane.m~`:4288 | 2 1 | `else/default 1 1` | long list | yes (*hypothesis*: 2, the default's atoms) |
| `frac2dec`:119 | 3 | `t l b` <- `else/router` <- an inlet | instance cap (in `pitch.shift~`) | no: an instance's sender |
| `frac2dec`:120 | 3 | `t l b` (as above) | no row | no: an instance's sender |
| `batch.rec~`:36, `batch.write~`:25 | 3; 2 | `route bang symbol float list` <- `else/args` | no row | no: the instance's creation atoms |
| `morph`:47 | 2 1 | `list split 1`, `route bang -exp` <- `else/args` | no row | no: the instance's creation atoms |
| `clock`:154 | (none) | `else/router` <- `r $0-s-args` | no row | no |
| `dur2beat`:74, `notedur2ratio`:75 | (none) | an inlet | no row | no: an instance's sender |
| `dur2beat`:84, `notedur2ratio`:85 | (none) | `else/routetype list symbol` | no row | no |
| `dur2beat`:85, :89, `notedur2ratio`:86, :90 | (none) | `else/separate :` (a symbol split) | no row | no: the symbol's |
| `frac.add`:22, `frac.mul`:17 | (none) | an inlet | no row | no: an instance's sender |
| `multi.vsl`:404, :473 | 2; 3 3 | an inlet | no row | no: an instance's sender |
| `pattern`:115 | 3 | `else/separate /` | no row | no: the symbol's |
| `score`:806, :844 | (none) | `else/separate .`, `else/separate +` | no row | no: the symbol's |
| `score`:810, :828 | (none) | `t l l` | no row | no |
| `score2`:758, :864 | (none) | `text get $0-score` | no row | no: the text's line |
| `zbiplot`:456 | 2 4 | `route coeff list` <- an inlet | no row | no: an instance's sender |

The hypotheses this answers: the group size is a creation atom with the right inlet unconnected at every box
(measured); the lists' lengths are compile-time constants where a compile sends the box a list (the 2 `unmerge`
boxes and the 3 `loop` boxes of the long-list rows, each a list of 2: `else/order`'s `c:list2`, the `[1 $1(` box;
*hypothesis* for `brane.m~`'s), and the 24 `unmerge` boxes no compile sends a message are fed by an
inlet, a symbol split, a text line or the instance's creation atoms, whose lengths the queue does not know at build
time (by reading the abstractions: *hypothesis* that no compile models them, as the census sent those boxes
nothing). The `loop` boxes are not a length question: `loop` given two floats counts from the first to the second,
one float a message (below), so its count is the instance's value.

**Lists: what each class sends, measured.** Each class was created in a scratch patch under libpd running ELSE's C
(the externals repo's oracle build, both pd modes) and sent, through `[r u]` from one loadbang'd message box, an
empty list, a float and lists of 2 up to 12 distinct floats (`1 2 ... L`), each outlet printed: 64 patches, 530
messages, every one compared with the rule below by a script kept outside this repository (`unmerge` and `delace`
atom for atom, the others by outlet, order and length): 0 differ. L is the list's length, n the box's group outlets.

| Class (grid) | What a list of L >= 1 sends | An empty list (a bang) |
|---|---|---|
| `unmerge n s` (n 2..4 x s 0..3, bare; s 2 and 2.5 into the right inlet) | g = max(1, trunc s); first outlet n the atoms past n*g, when there are any; then outlets n-1 down to 0 each the atoms [i*g, min(L, (i+1)*g)), none when that is empty; a float for one atom, a list for more | nothing |
| `delace n` (n 2..4, bare) | size = ceil(L/n), step = ceil(L/size); outlets n-1 down to 0 each the atoms i, i+step, ... below L, none when i >= L. When step < n an atom goes out of two outlets (`delace 3` given 4: outlet 2 the third atom, outlet 0 the first and the third) | posts `delace: no method for 'bang'` |
| `delace -z n` (n 2..4) | as `delace n`, every outlet a list of size atoms, padded with 0 (`delace -z 3` given 1: outlets 2 and 1 send `0`) | posts |
| `ceil`, `floor`, `trunc`, `rint`, `sign`, `hz2rad`, `rad2hz`, `tanh` | one message of L atoms from outlet 0 | nothing |
| `cents2ratio`, `ratio2cents`, `fold`, `wrap2` | one message of L atoms from outlet 0 | one float (the last value's) |
| `rescale` | one message of L atoms from outlet 0 | posts `[rescale]: no method for bang` |
| `quantizer` | one message of L atoms from outlet 0 | an empty list from outlet 0 (Pd's print shows `bang`) |
| `op + a1 .. ak` (k 1..3; a list of 2 into the right inlet) | one message of max(L, k) atoms from outlet 0, k the right operand's length (its creation atoms, or the last list into its right inlet) | nothing |
| `sort` (default, `-1`) | L atoms from outlet 1 (the indices), then L from outlet 0 | the last list again, its length the last list's; before any list, posts `[sort]: empty buffer, no output` |
| `routeall 1 2`, `routeall` | one message of L atoms from the one outlet its atom's value picks (the unmatched last outlet otherwise) | a bang from the unmatched outlet |
| `loop` (`3`; `0 3`, `3 0`, `0 6 2`, `2 5`, `1 2 3 4`, `0 12`) | one float per count from the first atom to the second, by the step (a third atom sets it): 4 for `0 3`, `3 0` and `0 6 2`, 7 for `0 12` at step 2; a count from the values, not the length | a count from the last range |

The same patches with only an empty list and a float (what builds today), pdlang's trace against Pd's in both pd
modes: exact for 17 of the 19 patches (`unmerge 3`, `delace 3`, `sort`, `loop` and every one-outlet class but
`quantizer`), two differ. `quantizer` given a bang: Pd prints `o0: bang` (the empty list), pdlang nothing, with no
post: the runtime's empty list matched no arm of the `c:list1` outlet, and the outlet hook dropped a message no arm
took silently (`lower/queue_gen/ext.rs` `ext_out_fn`, `queue.rs` matching on outlet and count); step 5 part 3 built
both, `quantizer`'s `@0=0:0` arm sending the empty list on and a message no arm takes posting. `op + 10 20` given a
float: Pd sends `11.25 21.25`, pdlang posts `pdlang: op heap full (32 bytes requested), message dropped` (its
`heap_msg` is 0: the output buffer it grows to two atoms, 16 bytes an atom, is not measured), and a two-atom message
would match no arm of its `c:list1` outlet either; step 5 part 4 built both, the `float` entry's arm of two floats and
the buffer's heap. A bang into `unmerge` before any list, with outlets past the first
connected, is refused with `PD_EXT_OUTLET_REFUSAL` (they are `c:anything`, and its entry has no `@0` suffix, so the
empty list's call keeps the tokens' arms); a list builds by its `listsends` entry (*Its consumers*, below).

**Lists: the design.** The queue knows each message's length when it builds the call (`resolve_in` gets a fixed
`&[QAtom]`), and the outlet hook already runs the arm whose outlet and float count match the message (`ext_out_fn`;
the simulator's `find` on both), so several arms of one outlet, one per length, need no change there. What is
missing is the descriptor's word for what a list of L floats sends.

- *The form: a `listsends` line, format 13.* One entry per method a float or a list reaches (`float`, `list`), each
  a rule of a closed set, written only for a class a manifest lists under `listsends` and only when the rule
  predicts every measured call:

      listsends list=groups:1:1           (unmerge: group size atom 1, its float inlet 1)
      listsends list=deal                 (delace)
      listsends list=each:0               (ceil ... quantizer; sort: each:1,0)
      listsends list=one:0|1|2            (routeall 1 2: one of these, picked at run time)
      listsends float=widest:0 list=widest:0   (op: max(L, k), k the right operand's length)
      listsends list=split:0:1            (slice: cut at count atom 0, its float inlet 1)

  `each:<o>[,<o>...]`: one message of L atoms from each listed outlet, in that order. `one:<o>|<o>...`: one
  message of L atoms from one of them. `widest:<o>`: one message of max(L, k) atoms from outlet o, k the count of
  float creation atoms (1 when none), the class's proxy inlet 1 setting it at run time. `groups:<a>:<i>`: `unmerge`'s
  rule above, n the box's outlets less one, s creation atom a or the float last written into inlet i.
  `split:<a>:<i>`: ELSE `slice`'s (slice.c `slice_list`), n creation atom a or the float last written into inlet i
  (0 when neither), truncated toward zero: a float out of outlet 0 when n >= 0, else outlet 1; a longer list all out
  of outlet 0 when n is 0 or n >= L, else the atoms [n, L) out of outlet 1 and then [0, n) out of outlet 0, and for
  n < 0, m = -n, all out of outlet 1 when m >= L, else the last m atoms out of outlet 1 and then the others out of
  outlet 0. `deal`:
  `delace`'s, n the box's outlets. An entry may end `@0=<o>:<k>` (an empty list sends k atoms from outlet o:
  `quantizer`'s `@0=0:0`, `fold`'s `@0=0:1`); without it the empty list keeps today's path. The rule covers every
  L >= 1, a float being L = 1 (`op + 10 20` given a float sends two atoms). A rule rather than a table per length:
  the census's lists are of 2 atoms, but the queue builds lists of up to 256 floats (`EXT_CALL_MAX_FLOATS`), and each
  rule is the class's C read (unmerge.c `unmerge_list`, delace.c `delace_list`, the one-outlet classes' `ALLOCA` of
  `ac` atoms) and then measured over its grid, as `letshapes`'s rows are; a class whose calls fit no rule gets no
  line.
- *The generator's measurement* (built). `tests/tools/ext_descgen.py` `measure_listsends`, run as `ci/container.sh run
  python3 -I tests/tools/ext_descgen.py ...` like every descriptor: for each creation vector of the class
  (`listsends_vectors`: its vectors, each grid point of its `letshapes` rows, and the first vector with each of its
  creation atoms 0..2 set to each of 0..4 and -1..-3 and +- 2^-8) and each value of `LISTSENDS_INLET_VALUES`
  (`SEND_INLET_VALUES`, 0..4 and -1..-3, written as a float into every inlet past the first before the lists, as
  `measure_sends` writes them; the negative values pick `slice`'s other outlet and show its count truncated toward
  zero), an instance is sent an empty list and, for each L of 1..16, the L floats from each of the starts 1, 0, 2
  and 3 (`1 2 .. L`, `0 1 .. L-1`, ...: a list's values pick `routeall`'s outlet), and a class with a `float` method
  one float from each start (`listsends_calls`), each call's emissions (outlet, atoms) recorded. `fit_listsends`
  then tries the rules in the order `each`, `one`, `widest` (a class with an inlet 1), `groups`, `split` (each
  `c:float` inlet and each creation atom 0..2 for both) and `deal`, and writes the first that predicts every call of
  one or more atoms (`each`, `one`, `widest` by outlet, order and count; `groups`, `split` and `deal` atom for atom):
  `each` before `deal`, as a one-outlet class that sends the integers back (`ceil`) is `deal` atom for atom too, and
  `slice` at a positive count is `groups` too (its counts 0 and below fit only `split`). The
  empty list's calls give the suffix: none when they send nothing, `@0=<o>:<k>` when each sends one message of k
  atoms from outlet o, and none either, with a note, when they send another way (the empty list then keeps the path it
  has without the line). A method no rule fits gets no entry, and a class with no entry no line: it keeps the
  long-list refusal, and the generator prints the call by which every rule had missed one. The manifest key
  `listsends` (and `--listsends` for one class) is the opt-in, so every other descriptor is regenerated byte for byte,
  and the key is format 13 (`KEYS`, `FORMAT_MAX`, `LATER_KEYS`), as `letshapes` was 12. Behind the same opt-in,
  `listsends_msgheap` adds a `msgheap` entry for the `float` and `list` methods the manifest's `msgheap` lines do not
  name: the lists from the start 1 that take heap on a fresh instance (`msgheap_calls`), fitted by `measure_msgheap`
  as any entry. `tests/tools/test_ext_descgen.py` `test_listsends` self-tests it on synthetic classes shaped as
  `unmerge` (`groups:1:1`, after its `letshapes` row), `delace` (`deal`), `ceil` (`each:0`), `quantizer`
  (`each:0@0=0:0`), `op` (`float=widest:0 list=widest:0` and `msgheap list count * 16 + 16 peak`), `slice`
  (`split:0:1`) and `loop` (no line, the call printed). Behind the same opt-in, a list outlet (`outlet_new(..,
  &s_list)`) whose lengths differ and that sent one atom, or nothing, for a message of at most one atom is `c:list1`
  (`list_outlets`): `slice`'s outlet 1, which a float reaches only at a negative count, is refused without it.
  Measured on ELSE's 20 classes (a scratch manifest listing each under `listsends`, the sources at the pin):
  `unmerge` `list=groups:1:1`, `delace` `list=deal`, `sort` `list=each:1,0`, `quantizer` `list=each:0@0=0:0`,
  `cents2ratio`, `fold`, `ratio2cents` and `wrap2` `list=each:0@0=0:1`, the other nine one-outlet classes
  `list=each:0`, `op` `float=widest:0 list=widest:0` with `msgheap list count * 16 + 32 peak`, `routeall`
  `list=one:0|1|2|3` with no suffix (its empty list goes out of its last outlet, which its creation atoms move: the
  note), and `loop` no line (its counts are its values'); `slice` (its negative counts measured) `list=split:0:1`.
- *The reader* (built). `control/ext.rs`, beside `parse_letshapes`: `ListRule` per entry (`selector`, `ListKind`, the
  `@0` suffix as `empty`), `ExtClass::list_sends(args, selector) -> Option<&ListRule>` (none for a box that does not
  send the list it got) and `ListRule::calls(cls, args, l, writes) -> Result<Vec<(outlet, Vec<ListAtom>)>, &str>`,
  the messages of one call in Pd's order, each atom the list's atom at an index (`ListAtom::In`, `groups`, `split`
  and `deal`)
  or one the class makes (`ListAtom::Made`), from the box's outlets (`box_outlets`), its creation atoms and the writes
  the queue knows into its inlets (`(inlet, floats)`, the last one into an inlet its value); a `one:` rule's messages
  are the alternatives among the outlets the box has. The reader refuses, naming the class, the key and the entry: a
  class with no `list` method or no `c:list1` outlet at its lines or a `letshapes` row (the key is for the classes of
  `sends_the_list_it_got`), an entry not of the form, a rule it does not know, a selector other than `float` and
  `list`, one that is no method, one given twice, an outlet past every outlet of the lines, the `letshapes` rows and
  the `variadic table` rows (`split` sends from outlets 0 and 1), `groups` and `split` on a class with no `c:float`
  inlet i, `widest` on one with no inlet 1, and an `@0` message past `LIST_OUTLET_MAX` atoms; `calls` refuses
  `groups` and `split` on a box of fewer than two outlets, `deal` on a
  box with a symbol creation atom (`delace -z`), and an entry's outlet the box lacks. Unit tests in
  `control/ext_listsends_tests.rs`.
- *Its consumers* (built). `control/ext_q.rs`: `resolve_in`'s `long_list` is
  "`sends_the_list_it_got` and no `listsends` entry for `list`" (`resolve_ext_msg`): the refusal stays for `loop`,
  `scale` and any class not measured. A call of a method with an entry (`list_rule_of`: for a list of one or more
  floats, and for the empty list only when the entry has an `@0` suffix) has its arms from the rule
  (`ext_arms`, through `list_arm_shapes`; an arm of no float, `@0=<o>:0`'s, sends the empty list on, as Pd's
  `outlet_list` of no atom does): an arm per (outlet, length) of `calls` on each connected outlet, whatever
  the outlet's token (so `unmerge`'s and `delace`'s `c:anything` outlets build there without
  `PD_EXT_OUTLET_REFUSAL`), and none on an outlet the call does not send from; a call of any other method, the
  empty list of an entry without such a suffix, a proxy's call and a clock's keep the tokens. The queue knows the
  call's length L, so no outlet has two arms in one call (a `one:` rule's alternatives are on different outlets),
  and the hook's and the simulator's match on outlet and count needed no change. A call whose lengths depend on a
  run-time value is refused with `PD_EXT_LIST_RUNTIME_REFUSAL`, naming the class: a `groups` call of two or more
  floats into a box whose group-size inlet has a connection (`unmerge`'s inlet 1: the queue folds no message into a
  constant, so `calls` is given no writes and reads the creation atom), a `widest` call into a box of two or more
  right-operand floats whose inlet 1 has one (`op`'s proxy: a float there makes k 1), and a list of two or more
  floats into that proxy, which sets the right operand (a box of one right-operand float given floats there keeps
  its lengths and builds: pdlang-else's `pel_v_op`); a float into `unmerge` builds with its size inlet fed (one atom
  leaves outlet 0 whatever the size). A `split` call of two or more floats into a box whose count inlet has a
  connection is refused the same way (`slice`'s inlet 1 sets where the list is cut); a float into it builds, an arm of
  one float on each of outlets 0 and 1 (`list_arm_shapes`), as a `one:` rule's alternatives, the count's sign picking
  one at run time. A `one:` rule's outlet is picked at run time but its length is the call's own
  L, so it builds: an arm of L floats on each of its outlets. A connected outlet's arm longer than the hook's buffer
  (`LIST_OUTLET_MAX`, 64 floats, clipped by the runtime) is refused with `PD_EXT_LIST_ARM_REFUSAL`, naming the
  class; an unconnected outlet's message goes nowhere, as in Pd. `ListRule::calls` takes the box's outlets from its
  `variadic table` row when one matches its atoms (`routeall 1 2` has three; its row has parts, so the box builds,
  1.4). Unit tests in `control/ext_listsends_q_tests.rs` (declared from `ext_q.rs`). The `ext-outlet-shape`
  drop: a message from a connected outlet that matches no arm posts the same `pdlang: <class> outlet <n> emitted a
  message of an undeclared shape, dropped` line once per instance (`lower/queue_gen/ext.rs` `ext_out_fn`'s
  fall-through calls the runtime's `pdlang_ext_shape_drop`, which shares `posted_shape` with the non-float drop;
  `control/queue.rs`'s reference machine posts the same), so the deviation of `docs/DESIGN-compat.md`'s
  `ext-outlet-shape` row covers it and a rule wrong at some value shows in a trace; a message from an outlet with no
  arm (nothing connected) goes nowhere with no post, as in Pd.

What the design leaves refused (or dropped), each with its reason: a run-time group size (`unmerge`'s inlet 1
connected) or a run-time right operand (`op`'s inlet 1): a call's lengths would be one of up to L per outlet, an arm and a copy of
its downstream each (n+1) x L arms a call site; none of the census's boxes has either inlet connected. A list whose
length is known only at run time: no queue message has one (a message is a fixed atom list at build time), so the
boxes that make one are refused upstream as today (*hypothesis* for `else/separate` of a symbol and `text get`; the
census measured `list prepend`'s ``its length would be known only at run time`` refusal at its run-time right
inlet). Symbol atoms: `delace`, `unmerge`, `slice` and `routeall` take them (2.13, "Dealing classes
built" and "`routeall` built"). `loop`: its count is its values'. `sort`'s bang after a list of two or more is not
refused but dropped: the bang keeps the tokens' arms (one float), the list it sends again is as long as the last one,
which the queue does not track across call sites, so no arm takes it: the drop posts (pdlang-else's
`pel_ll_sort_drop`).
`delace -z`: refused before any list, by `check_shape` (the symbol `-z` at the `letvalues` entry's atom 0,
measured), and no census box has it. `routeall` with more creation atoms than its `variadic table`'s longest row (five):
refused by its creation atoms, not by the list.

**What stays refused, and why.** A value above the grid's last integer (8): not measured, and the clips differ by
class; the census has none. `mtx~` and `spread~` at any value outside their `letvalues` ranges: their two atoms'
joint heap is not a sum for `mtx~`, so a row per atom cannot give a box's heap, and the census has no box of either.
A list of two or more floats into a class of `sends_the_list_it_got` with no `listsends` entry (`loop`), and the
cases *Lists: the design* leaves refused. A patch whose boxes together pass the runtime's cap
of 256 inlets, or of 256 outlets (`ext_q.rs` `EXTRT_MAX_LETS`), refused by `ext_boxes` as today, a row's lets counted.
A `$` argument at an entry's atom is the instance's value once the loader inlines the abstraction, so it takes the row
of that value (none in the census).

**Build steps,** in order; each is one change with its own rows. Steps 1 to 3 and step 5 (its four parts) are
built; steps 4 and 6 wait for a census box (none of `mtx~`, `spread~` or a value above 8 was found). Step 5's part 2
moved the census's two `unmerge` boxes that met the long-list refusal (`sequencer`'s and `brane.m~`'s, each sent a
list of 2) past it, part 3 fixed `quantizer`'s deviation measured above and part 4 `op`'s.

1. *The `letshapes` line* (built). `crates/pdlang-control/src/control/ext.rs`: the key, format 12, the reader and its
   refusals, `LetShape`, `BoxLets`, `ExtClass::box_lets`, `box_outlets` through it; `check_shape` still refuses every
   value of a row, so no consumer reads a row yet. Its unit tests are `control/ext_letshapes_tests.rs` (each refusal's
   text; the fixture `crates/pdlang-control/testdata/extpath/fixtures/pfxshape~.desc`, shaped as `xfade~`, read and loaded; `box_lets`
   at a value of a row, outside every row and at a `letvalues` value). `tests/tools/ext_descgen.py`: `measure_letshapes`
   over `letvalue_pieces`, the two `measure_sends` changes for a row's measurement only, the `--letshapes` flag and
   the manifest key `letshapes` (the opt-in: a class not listed gets no line, so every committed descriptor of the
   core and of both libraries is regenerated byte for byte), `--survey` reading rows; `tests/tools/test_ext_descgen.py`
   self-tests each on two synthetic classes (one shaped as `xfade~`, whose heap steps inside a piece, one as `router`
   and `delace`). It moves no suite row and no IR (an irdiff of the default rows in both pd modes shows no difference).
2. *Control classes* (built). pdlang-else: its manifest lists `shift`, `robin`, `router`, `selector`, `listspread`,
   `delace` and `unmerge` under `letshapes`, their seven descriptors regenerated with their rows (format 12; the
   other 259 byte for byte as before), `docs/INVENTORY.md`, the pin moved once. pdlang: the control readers of the
   consumers above in `ext.rs` and `ext_q.rs` (`extload.rs` already per box), and `check_shape` building a row's
   value for a class with no signal let; unit tests in `control/ext_letshapes_tests.rs` (`router 5`'s and
   `selector 6`'s inlet records, proxies, bound per call and heap, `check_shape` at `shift 2`, `router 5`,
   `selector 6.5` and refusing `router 9` and the fixture unit's row value). Rows, each exact (audio and trace) against
   libpd running ELSE's C in both pd modes: the ELSE family's `pel_y_shift_refused_2`, `pel_y_selector_refused_3`,
   `pel_y_delace_refused_3`, `pel_y_unmerge_refused_3` become `pel_yl_shift_2`, `pel_yl_selector_3`,
   `pel_yl_delace_3` and `pel_yl_unmerge_3` (the last two with float inputs), and `pel_yl_robin_3`, `pel_yl_router_3`,
   `pel_yl_router_5`, `pel_yl_selector_6`, `pel_yl_listspread_1` and `pel_yl_listspread_4` are new; the
   `listspread` rows leave its outlets unconnected, printing nothing of theirs. Refused rows:
   `pel_yl_unmerge_refused_list` (the long-list refusal) and `pel_yl_router_refused_9` (past the grid,
   `check_shape`'s text). Moves the census's `router` (6: values 3 and 5) and `selector` (1: value 6)
   boxes past the lets refusal, measured by rule (each value is in a row, and the rows of those values build), and
   `unmerge`'s 5 to the long-list one (above). Where the moved boxes stop next is not measured.
3. *Signal classes* (built). pdlang-else: its manifest lists the 11 signal classes of one entry (`xfade~`,
   `rotate~`, `select~`, `unmerge~`, `xgate2~`, `xselect2~`, `pan~`, `autofade~`, `autofade2~`, `xgate~`,
   `xselect~`) under `letshapes`, their 11 descriptors regenerated with their rows (the other 255 byte for byte as
   before), `docs/INVENTORY.md`, the pin moved once. pdlang: `check_shape` builds a row's value for a unit;
   `ctor_scalar` reads the box's inlet scalars (`xfade~ 2`'s mix is inlet 4); `lower/unit.rs` `unit_class_at` gives
   the box's `n_in` / `n_out`, which `resolve.rs` `resolve_edge_class` bounds a unit's outlet by; `lower/unit/ext.rs`
   `is_call_edge`, `ext_unit_inlets` and `extrt_in_lets` read the box's inlets (`inlet_scalar` and the signal counts
   of `extrt_counts_with_heap` read `box_lets` from step 2; `fold_fanin` asks only whether a box is a unit). Unit
   tests: `control/ext_letshapes_tests.rs` `check_shape_builds_a_units_row_value` (the fixture `pfxshape~` at 2,
   2.5, 3 and 4 built, its ctor scalar and heap at the row; 5 refused with the `letvalues` text) and
   `lower/unit/letshape_tests.rs` (`unit_class_at`'s lets at each row, `unit_class`'s the lines'; an outlet past
   the lines' resolved and the box performed). Rows, each exact (audio and trace) against libpd running ELSE's C in
   both pd modes, a signal into the box's last inlet and its last outlet read: the 11 `pel_y_*_refused` /
   `pel_xg_refused_n` / `pel_xs_refused_n` rows and `pel_z_xfade_refused_2p5` became `pel_ys_xfade_2`,
   `pel_ys_xfade_2p5`, `pel_ys_rotate_3`, `pel_ys_select_3`, `pel_ys_unmergesig_3`, `pel_ys_autofade_2`,
   `pel_ys_autofade2_2`, `pel_ys_xgate2_3`, `pel_ys_xselect2_3`, `pel_ys_pan_3`, `pel_ys_xgate_2` and
   `pel_ys_xselect_2` (the last two floats opening and closing a channel, their status lists printed); new:
   `pel_ys_select_1`, `pel_ys_select_7`, the `-extlib` row `pel_ys_lib_select_3` (a heap of 0) and the refused
   `pel_ys_select_refused_9` (past the grid, `check_shape`'s text). `select~ 3 3` reads its third input, which only
   the row's lets give the unit, so its exact row is what shows the inputs past the lines are read. Moves the
   census's `select~` (11), `xselect~` (7), `xfade~` (4) and `xgate~` (2) boxes past the lets refusal, by rule
   (each value is in a row, and each class's rows build); where they stop next is not measured. No pdlang suite row
   holds these classes, so the default rows' IR does not move.
4. *`mtx~` and `spread~`.* A joint measurement of both atoms (heap, lets) and a row form over pairs of pieces, or a
   heap rule over both atoms; only when a census finds a box of either.
5. *Lists into the classes of `sends_the_list_it_got`* (*Lists: the design*), in four parts, each one change. The
   rows of each part are in pdlang-else's `else` family (`tests/suite/cases/else.mk`, `tests/suite/patches/else/`),
   shaped as the measurement's patches (a loadbang'd message box sending `; u <atoms>` per message into `[r u]`, each
   outlet into its own `[print]`, an `osc~` into `dac~` for the audio), each exact (audio and trace) against libpd
   running ELSE's C in both pd modes unless named refused.
   1. *The `listsends` line* (built). `crates/pdlang-control/src/control/ext.rs`: the key, format 13
      (`FORMAT_MAX`), its reader and refusals, `ListRule`, `ListKind`, `ListAtom`, `ExtClass::list_sends`,
      `ListRule::calls` (*The reader* above); no consumer reads it. `tests/tools/ext_descgen.py`: `measure_listsends`,
      the rules tried in order, the `@0` suffix, the manifest key and the `--listsends` flag (the opt-in: no class
      listed, so every committed descriptor of the core and both libraries regenerates byte for byte), the `float`
      and `list` heap (`listsends_msgheap`) behind the same opt-in (*The generator's measurement* above). Unit tests
      in `control/ext_listsends_tests.rs` (declared from `ext.rs`): each refusal's text, the reader's and `calls`';
      `calls` of `groups` (the fixture) and of `deal` against all 247 list calls of `unmerge` (n 2..4 x s 0..3,
      bare, and `unmerge 3` given 2 and 2.5 into inlet 1) and `delace` (n 2..4, bare) over L 0..12 measured under
      libpd running ELSE's C, atom for atom (`crates/pdlang-control/testdata/listsends/calls.txt`), every one equal;
      `each:1,0`, `one:0|1|2` (and a box of fewer outlets), `widest` (k 1..3, L 1..6, and a list into inlet 1) and
      `@0=0:0` / `@0=0:1`; the fixture descriptor `pfxgroups.desc` in `crates/pdlang-control/testdata/extpath/fixtures/` (a
      `groups:1:1` line) read and loaded. `tests/tools/test_ext_descgen.py` `test_listsends` (above). No row and no IR
      moves (an irdiff of the default rows in both pd modes shows no difference).
   2. *`unmerge`, `delace`, the one-outlet classes, `sort` and `routeall`* (built). pdlang-else: its manifest
      lists them under `listsends` (all of the 20 but `loop`, `op` and `quantizer`; the key documented in its
      header), their 17 descriptors regenerated (format 13, each the entry measured with the generator's rules
      above; the other 249 byte for byte), `docs/INVENTORY.md`, the pin moved once. pdlang `control/ext_q.rs`: the
      consumers (*Its consumers* above): `resolve_in`'s `long_list` false for a `list` method with an entry,
      `list_rule_of` and `list_arm_shapes` giving `ext_arms` an arm per (outlet, length) of `calls` on each connected
      outlet, an `@0=<o>:<k>` entry's k >= 1 arm for the empty list (k = 0 came with part 3),
      `PD_EXT_LIST_RUNTIME_REFUSAL` and `PD_EXT_LIST_ARM_REFUSAL`; `control/ext.rs` `ListRule::calls` reading a
      box's `variadic table` row for its outlets. Unit tests in `control/ext_listsends_q_tests.rs`, on ELSE's
      descriptors of `unmerge`, `delace`, `routeall`, `loop`, `fold` and `ceil` under fixture names:
      `resolve_ext_msg` of `[1 2 3(` into `unmerge 3` built and of `[0 3(` into `loop` refused with the long-list
      text; the arms of `unmerge 3` given 5 floats (outlet 3 two, outlets 2, 1, 0 one each, in that order) and the
      reference machine running them, of `delace 3` given 4 (outlet 2 one, outlets 1 and 0 two), of `routeall 1 2`
      given 3 (`list_arm_shapes`: three floats on each of its three outlets; a row without parts, whose box is refused)
      and of bare `routeall` given 3; `fold`'s empty list (one float); a connected inlet 1 refused with the new text,
      a float into the same box built; a 65-float arm on a connected outlet refused, 64 built, 65 on an unconnected
      one built with no arm. Rows (`pel_ll_*`, each exact, audio and trace, against libpd running ELSE's C in both pd
      modes): `pel_yl_unmerge_refused_list` became `pel_ll_unmerge_3` (`[1 2 3(`, every outlet connected) and
      `pel_so_refused_sort_list` became `pel_ll_sort` (lists only); new `pel_ll_unmerge_2_0`, `pel_ll_unmerge_3_1`,
      `pel_ll_unmerge_4_3` (lists of 2..14: its fifth outlet's extra atoms), `pel_ll_unmerge_bare`,
      `pel_ll_delace_2`, `pel_ll_delace_3`, `pel_ll_delace_4` (lists of 2..12), `pel_ll_ceil`, `pel_ll_rescale`,
      `pel_ll_fold` (its empty list, as a bang and as `list`, too), `pel_ll_routeall` (bare: outlet 0 and its
      unmatched outlet); refused `pel_ll_unmerge_refused_rin` (inlet 1 fed by a metro's counter: the run-time text)
      and `pel_ll_loop_refused_list` (`[0 3(`: the long-list text). The census's `sequencer` and `brane.m~` compiles
      rerun (pdlang mode, the static and the queue route): their `unmerge` rows are gone; `sequencer` stops next at
      `list prepend`'s run-time right inlet inside `else/group` (a message of 1 atom into a stored list of 0), on
      both routes, and `brane.m~`'s step that met `unmerge` meets a run-time symbol into a `list` (its remaining
      rows the base's, in another order). No pdlang suite row holds these classes, so the default rows' IR does not
      move.
   3. *The drop that posts, and `@0` arms* (built). `crates/pdlang-codegen/src/lower/queue_gen/ext.rs`
      `ext_out_fn`: past the arms, a message from an outlet with an arm calls `pdlang_ext_shape_drop(block, inst,
      outlet)` (`externals/extrt/extrt.c`: the `posted_shape` flag the non-float drop sets, so one post per instance
      for both; a new entry point beside the others, `EXTRT_ABI` still 4, in `docs/STATE-ABI.md` and the driver's
      header table); a hook with no arm imports nothing. `control/queue.rs`'s reference machine posts the same line,
      labelled `pdlang_post`, once per instance. `control/ext_q.rs`: `list_rule_of` takes the empty list for any
      `@0` suffix, and a rule's arm of 0 floats sends the empty list on (the queue's bare `list`), which every class
      takes as Pd does (a `print` prints `bang`), so the hypothesis that each class the census feeds takes it as a
      bang is not needed. pdlang-else: `quantizer` under `listsends`, its descriptor regenerated by the generator
      (`list=each:0@0=0:0`; the other 265 byte for byte), the pin moved once. Rows: `pel_ll_quantizer_bang` (a bang,
      a list of 3, `list` and a float into `quantizer 0.5`: the deviation measured above, exact); `pel_ll_sort_drop`
      (`sort` given a list of 3 and then a bang, its outlets through spigots closed before the bang: the second pair
      matches no arm, and the trace check `trace-extra` leaves out the one post, which stands where the bang is
      sent; its `tests/suite/deviations.tsv` lines name `ext-outlet-shape`). `docs/DESIGN-compat.md`'s
      `ext-outlet-shape` row names the case. Unit tests: `lower/queue_gen/ext_tests.rs` (the fall-through's one call
      of the post, guarded by the outlets that have an arm; none in a hook with no arm), `externals/test_extrt_shape.c`
      (once per instance, the flag shared with the non-float drop, a message of an outlet with no arm silent) and
      `control/ext_listsends_q_tests.rs` (`quantizer`'s empty list, the reference machine's post once per
      instance).
   4. *`op`* (built). pdlang-else: `op` under `listsends`, its descriptor regenerated by the generator
      (`listsends float=widest:0 list=widest:0` and `msgheap list count * 16 + 32 peak`, the heap after a list of
      L on a box of one right-operand float: its constructor's 32 bytes and the buffer of L atoms; no `float` entry,
      as a float into such a box sends one float with `outlet_float` and grows nothing; the other 265 descriptors
      byte for byte), the pin moved once. That entry does not bound a box of k >= 2 right-operand floats: `op.c`'s
      `op_dooutput` grows its buffer to max(L, k) atoms, a float being L = 1, which the generator's instances of one
      operand float do not reach (the heap-full drop above). pdlang `control/ext_q.rs` `box_consts`: a call of a
      `widest` entry into a box whose rule sends two or more atoms for one float (k >= 2) is the `list` method's
      call of as many atoms as the rule sends (`widest_heap_call`), whatever its arguments' values, so a run-time
      float counts too; a box of k = 1 keeps its measured entries. Measured with the generator's own probe
      (`msgheap_calls`) for k 1..6, a float and lists of 1..6: the heap after a call is 32 + 16 max(L, k) bytes for
      k <= 4 (32 for a float into a box of k = 1), as built; from k = 5 the constructor takes 48 bytes (the k
      floats past one 16-byte unit), past `heap_ctor const 32`, which the generator's vectors (`-`, `5`) do not
      reach, so the heap pdlang gives such a box is 16 bytes short of its C's (no row has one). `control/ext_q.rs`
      `list_arm_shapes`: `op`'s proxy inlet 1 connected is `PD_EXT_LIST_RUNTIME_REFUSAL` for a call into inlet 0
      of a box of k >= 2 (*Its consumers* above), and a list of two or more floats into the proxy itself takes that
      text in place of the long-list one (`pd_ext_q`). Rows (each exact, audio and trace, against libpd running
      ELSE's C in both pd modes): `pel_ll_op_2_float` (floats into `op + 10 20`: the heap-full drop measured above,
      made exact), `pel_ll_op_1` (`op * 10`), `pel_ll_op_3` (`op - 10 20 30`; each the empty list, a float and
      lists of 1..6), refused `pel_ll_op_refused_rin` (a list into the right inlet: the run-time text). Unit tests
      in `control/ext_listsends_q_tests.rs`: `widest`'s arm lengths (k 1..3, L 1..6), a float into `op + 10 20` (an
      arm of two floats, the box's heap 64 bytes; a run-time float into `op + 10 20 30` 80), and the proxy refusal
      (a list into it after the empty list into inlet 0; a box of k = 2 given a float there; a box of k = 1 given
      one builds). No pdlang suite row holds `op`, so the default rows' IR does not move.
   5. *`slice`* (built). The rule `split:<a>:<i>` (*The form* above): `control/ext.rs` `ListKind::Split`, its parse
      and `ListRule::calls`; `control/ext_q.rs` `list_arm_shapes`, a list of two or more floats refused with
      `PD_EXT_LIST_RUNTIME_REFUSAL` when the count inlet is connected and a float given an arm of one float on each
      of outlets 0 and 1 there; `tests/tools/ext_descgen.py`: `listsends_predict`, `listsends_fits` and
      `listsends_rule_text` for the rule, `fit_listsends` trying it after `groups`, the counts -1..-3 (and +- 2^-8)
      in `LISTSENDS_ATOM_VALUES` and `LISTSENDS_INLET_VALUES` (without them no call of a negative count is measured
      and the n < 0 half of the rule would stand unmeasured; every other ELSE descriptor regenerates byte for byte
      with them), and `list_outlets`' `c:list1` for a `listsends` class's list outlet of several lengths that sends
      one atom or nothing for a float (`slice`'s outlet 1). No codegen change: the hook and the reference machine
      run the arms as built. pdlang-else: `src/control/slice.c` vendored, its manifest row under `listsends`, its
      descriptor written by the generator (`list=split:0:1`, outlets `c:list1 c:list1`; the other 266 byte for
      byte). Rows (each exact, audio and trace, against libpd running ELSE's C in both pd modes): `pel_sl_pos`
      (`slice 2`), `pel_sl_neg` (`slice -2`; each the empty list, a float and lists of 1..6), `pel_sl_zero` (bare:
      a float and a list of 3), `pel_sl_rin_float` (floats with inlet 1 fed -1, -0.5 and 3: the count's sign picks
      the outlet, -0.5 truncated to 0); refused `pel_sl_refused_rin` (a list of 3 with inlet 1 fed: the run-time
      text). Unit tests: `control/ext_listsends_tests.rs` (the parse of `split:0:1` and its refusals; `calls` at
      the counts 2, -2, 0 and 5 for L 1..6, inlet 1's float truncated toward zero, a box of one outlet refused),
      `control/ext_listsends_q_tests.rs` (`slice 2`'s and `slice -2`'s arms and the reference machine running
      them, the run-time refusal with inlet 1 connected and the float's two arms), `tests/tools/test_ext_descgen.py`
      `test_listsends` (a synthetic `slice`, `synsl`, fitted to `split:0:1`). No pdlang suite row holds `slice`, so
      the default rows' IR does not move.
6. *Past the grid.* The grid's last integer raised (each row is one piece more per integer), when a census finds a
   value above 8.

### 2.12 Symbol atoms into a method

A compiled patch calls a C external's method through `pdlang_ext_call_f`, whose atoms are floats
(`externals/extrt/extrt.c` `call_f_on`), from a queue `QStmt::ExtCall` of float values; `resolve_ext_msg`
(`crates/pdlang-control/src/control/ext_q.rs`) refuses a message holding a symbol atom (`PD_EXT_MSG_REFUSAL`) and
`ExtClass::message_refusal` (`control/ext.rs`) the `tables method` line's method. So `[64 pkre pkim 10(` cannot reach
`pique` (docs/DESIGN-extra-bonk-pique.md 5.5), whose `list` method reads two table names with `atom_getsymbolarg`
(Pd's `extra/pique/pique.c` lines 186-195; of a float it is the empty symbol), nor a symbol or `anything` message an
ELSE or cyclone class. This section decides the call, end to end; its first three steps, the runtime's entry, pique's
constant names and the `symatoms` line (on cyclone's `onebang`), are built.

**The call entry (built).** `int pdlang_ext_call_fs(void *block, void *ud, outf, post, int inst, int method, int argc,
const float *argv, const char *const *syms)`, beside `pdlang_ext_call_f` in `externals/extrt/extrt.c`: atom `i` is the
symbol `syms[i]` when `syms` and it are not NULL, else the float `argv[i]` (0 with no `argv`), the form
`pdlang_ext_new_atoms` gives a box's creation atoms, so a caller names no `t_atom` layout and the module passes its
floats as now plus one array of C strings. It is `call_f_on` with that atom loop (its own function, so
`pdlang_ext_call_f`'s float-only path is unchanged), then the same `pdlang_ext_call`: the bound (256 atoms,
`PDLANG_EXT_CALL_MAX`, a longer call runs nothing and returns 0), the outlet and print hooks of the one call, the
method numbering (0-4 the fixed slots, `5 + i` a table entry, the inlet and proxy forms) and the result are
`pdlang_ext_call_f`'s. pique's `list` is `class_addlist`, the fixed `list` slot 3 (`pdlang_ext_method_index`), not an
entry of its method table. A call the runtime would not run (an instance the block lacks or one inert, a negative
method, past the bound) interns nothing and posts nothing. The entry is new beside the others, none of which changes,
so `EXTRT_ABI` stays 4 (its rule, extrt.c: the number moves with a change to an entry a compiled patch calls): an
object that imports it fails to link with a runtime without it, naming `pdlang_ext_call_fs`. It builds for native,
wasm32 and thumbv7em (`make -C tests extlib`: each runtime alone defines it, `T pdlang_ext_call_fs` in each
`obj/extrt.o`; the thumbv7em one under `-Werror -DEXTRT_NO_STDIO`), and the arm `.bss` check holds.

*Measured on pique's own C* (`externals/test_extrt_callsym.c`, run by `tests/tools/extlib.sh`: Pd's `pique.c`
vendored unmodified as `externals/src/pd/pique.c`, compiled apart, two 64-point tables registered with
`pdlang_ext_table` holding 5.2's cells as Pd reads them from the patch's `#A` lines, the outlet hook printing each list
with `%g` as `[print PK]` does): `list 64 pkre pkim 10` into `pique` and into `pique 2` prints Pd's two lines, `PK: 0
3974.16 0.999641 -0.305793 0.951721` and `PK: 1 8991.04 0.500899 0.394784 0.308294` (Pd's trace of the patch, libpd
mode); `64 nosuch pkim 10` posts Pd's `error: nosuch: missing or bad array` to the call's print hook and sends
nothing; the same atoms as floats through `pdlang_ext_call_f`, or `pdlang_ext_call_fs` with a NULL `syms`, are the
float-only call (pique posts `error: : missing or bad array`, its names the empty symbol); a hundred calls naming
`pkre` and `pkim` take no table entry; on a symbol table that holds only the class's and the tables' names, `nosuch` is
`&s_` with the table's post, `pdlang: symbol table full, 'nosuch' not interned`, then pique's own post, as creation
does past a full table (`test_extrt_atoms.c`).

**Where a constant name is interned: at each call.** The entry looks each name up with `gensym` at the call. The
other form, interning once at init and keeping the `t_symbol` pointers, needs an init entry and a word per name in the
ctx that points into its `externals` block, and saves the lookup. Measured (a call loop over the same runtime, 10^6
calls of the 4-atom message, x86-64 `cc -O2`, CPU seconds; the "at init" form built from pointers interned once,
with the same hooks): with the table holding 5 names, the lookup of the two names adds 131-133 ns a call (`pique`'s
`list` on one peak 280 ns against 147 ns; a `list` method that does nothing 150 against 18), about 66 ns a name; with
205 names in the table before them, 1,614-1,624 ns a call, about 810 ns a name (gensym compares the builtin names, then
each entry in turn). A call carrying symbols is one control message, so even the full table's cost is 0.12% of a
64-sample tick at 48 kHz (1,333 us) per call on this host; thumbv7em was not measured (no device run; the lookup is
`strcmp` over the table, no soft-double). At each call it is: the ctx holds no pointer, there is no init entry, and
the rule is creation's. The module stays static: the lookup allocates nothing, the table is the `externals` block's, sized at the
target's values (`ExtClass::extrt_counts`: no descriptor bounds it, `externals/ext_pool_check.sh` holds the built-in
classes' setups to the thumbv7em caps), and a module's constant names take one entry each, the first time a call
names one, for the life of the state. A table already full gives `&s_` with one post, as at creation; the compiler
adds no count of the names (it adds none for creation symbols either).

**Which atoms may be symbols: the descriptor's.** What a class does with a symbol is its own C, which the runtime runs
as Pd does; what the compiler relies on is what the descriptor measured (the arms of `sends` / `listsends`, the
`msgheap`, the outlets' floats). The generator probes a method with floats, but a typed `s` / `S` argument with the
symbol `x` and the `symbol` slot with `symbol x` (`tests/tools/ext_descgen.py` `method_probes`), and it records an emitted
message's atom count only, not whether its atoms were floats, while the outlet hook of a compiled call takes floats
only (a symbol out is dropped with one post, `ext-outlet-shape`). So a symbol atom is admitted only where the
descriptor says the method was measured with a name there and sent floats:

- *Format 14's table atoms (pique, now).* `tables method <selector> atoms <k>...` (`ExtClass::table_atoms`) names the
  atoms of the method's message that are table names, measured with the two probe tables' names (P1). A constant
  name at each of them is admitted; every other atom of that message stays a float.
- *A `symatoms` line, format 15 (built for the `symbol` and `anything` slots).* `symatoms <selector>=<k>[,<k>...]
  ...`, one entry per method, the atoms (0 the first argument; for the `anything` slot 0 is the selector) a constant
  symbol may take. The generator writes it only for a class its library's manifest lists under `symatoms <class>`
  (`tests/tools/ext_descgen.py` `MANIFEST_CLASS_KEYS`, the BYO path's `--symatoms`), as `listsends` is opted into: the
  probes run on the classes a library names, so no descriptor of this tree, ELSE's or cyclone's other classes moves
  (each library's `make check-descriptors` holds them byte for byte), and a class is admitted by its library's
  choice of rows to prove it. `measure_symatoms` probes each of the `symbol` and `anything` slots the class has with a
  name at atom 0 (`symbol x`; for `anything` a selector that is no method, `x 1 2 3` and a bare `x`), on a fresh
  instance of each creation vector, each probe twice, then twice again after the `sends` measurement's float stream,
  and writes `<slot>=0` where every probe runs, posts nothing, sends only bangs and floats, each message of its
  outlet's atom count (`c:bang` 0, `c:float` 1, `c:list<N>` N: what the queue's arms bind, `ext_arms`), and takes no
  heap past the heap before it (a slot with a `msgheap` entry is not admitted); a slot it leaves out is printed as a
  note (`externals: <class>: symatoms <slot>: not admitted: ...`), and a listed class with neither slot or with a
  signal let is refused. The `sends` line's counts are not the bound: they are measured in the states its own sequence
  reaches, and onebang's records only its right outlet (the sequence's first float closes it before each probe),
  while the queue runs an arm per message whatever their number. The other atoms of an `anything`, A_GIMME or `list`
  method are not probed, so no line admits a name there yet. The compiler reads the line into `ExtClass::symatoms`
  (`KEYS`, `FORMAT_MAX` 15; an entry not `<selector>=<k>[,<k>...]` with the atoms ascending, a selector that is no
  method or one given twice is refused naming the key), and `ExtClass::symbol_atoms` answers the union of the two
  lines; a descriptor without it admits no symbol but its table atoms. Measured on cyclone's `onebang` (its `symbol`
  and `anything` methods both call its bang method): `symatoms symbol=0 anything=0`, every other cyclone and ELSE
  descriptor byte for byte as before.

**What the control side admits, and what stays refused.** `resolve_in` (`control/ext_q.rs`) takes a `QAtom::Sym`
where the class admits a symbol at that atom (`ExtClass::symbol_atoms(selector)`, the union of the two lines) and
returns, beside the method and the floats (a symbol's slot holding `QV::K(0.0)`), the names by atom. The two slots
are routed first (`slot_symbol_call`), with the atoms the runtime's `call_index` reads: `symbol <name>` calls slot 2
with the name as atom 0 when `symbol_atoms("symbol")` holds 0, and a message whose selector is no method of a class
with an `anything` method calls slot 4 with the selector as atom 0 and its floats after it when
`symbol_atoms("anything")` holds 0 (`foo 1 2` is method 4, floats `[0, 1, 2]`, names `[foo, -, -]`; a bare `foo` one
atom), as Pd's `pd_typedmess` sends them. A message with a symbol anywhere else keeps `PD_EXT_MSG_REFUSAL`, and so do
a `symbol` of no name or of a float, a name past atom 0 of an `anything` message, and both slots of a class without
the line. A proxy inlet admits no name (onebang's right inlet stays refused). A run-time symbol into such a box (a
`makefilename` output, directly or through a `symbol $1` or `$1 1 2` message) is refused before this, by the queue's
own check (`a run-time symbol ... into this object is not lowered by the run-time queue`); a `[symbol]` box the queue
folds to a constant is a constant name. `message_refusal` does not refuse a `tables method` message of a
class with table atoms (sigmund~'s, which has none, stays refused); `table_atoms_refusal` (`ext_q.rs`, run on each
message into the box's main inlet) refuses, by name:

- a table atom that is a value only the running patch knows (a `$` argument of the message box that the queue does
  not fold to a constant, a `QAtom::Id` run-time symbol, an atom of a list built at run time): `` `pique`: atom <k> of
  the `list` message names a table only the running patch knows, which is not built `` (a run-time list or symbol
  reaches no C external). Measured: a `$1` a run-time float carries ([random] into `[64 $1 pkim 10(`) and a list
  [list prepend] / [list append] build reach this refusal (p381f, p381g); a run-time symbol ([makefilename]) or a
  list holding one is refused before it, by the queue's own symbol checks; a `$1` the queue folds (`[symbol pkre(`
  into the box) is a constant name and admitted;
- a name whose table has a run-time writer other than one `tabwrite~` that names it alone and that no `set` re-targets
  (`message_table`, `control/ext.rs`: a second `tabwrite~`, a `set` to or from the table, a `soundfiler`, ...):
  `` `pique`: atom <k> of the `list` message names the table `<name>`, which `<writer>` (node <n>) writes at run time:
  <why>; a table a message names may have one writer, a `tabwrite~` of that table alone `` (p391p_two, p391p_setaway,
  p391p_setto). A `tabwrite~` no message reaches is no writer (p381h). A control `tabwrite` or `array set` into the
  table is refused first by the table-access check, which counts the message into `pique` as a second writer (p381i);

and admits a constant name no table of the patch has (`nosuch`): the runtime finds none and the class posts Pd's
error (p381d). A constant float at a table atom is admitted too: Pd's `atom_getsymbolarg` reads it as the empty
symbol and pique posts `error: : missing or bad array`, as the runtime does. Each constant table name of a call that a patch's `#X array` holds is registered once in `pdlang_init` with
`pdlang_ext_table` (its saved cells, as for `tables creation`), after every creation, a name a creation reader also
reads registered once; a message runs after the load, so no lookup sees the order. A table its one `tabwrite~` fills
is registered there with its own cells in the ctx, by `pdlang_ext_table_live`, and each lookup reads the cells as they
stand (docs/DESIGN-extra-bonk-pique.md 5.5 P3). A run-time symbol (`QAtom::Id`) at
an admitted atom stays refused (the module would pass the id's text from its string table; a later step).

**The statement.** `QStmt::ExtCall` gains `syms: Vec<Option<String>>`: empty for a float-only call (every call today,
so every plan, its equality and its IR stay as they are), else one entry per atom of `args`, `Some(name)` where the
atom is a symbol. Every construction and every full destructuring of the statement names it; the files (`git grep
-ln 'ExtCall' crates`, the 22 that mention it, of which these build or read all its fields): `control/queue.rs` (the
variant, `QueuePlan::ext_calls`, whose `ExtCallSite` gains `syms`, and the reference machine's `walk_ext`),
`control/ext_q.rs` (the four builders: `pd_ext_q`'s proxy and main calls, the two clock calls with `Vec::new()`; and
the pattern of its in-file test `a_method_message_into_a_unit_is_one_call_with_its_float_arguments`),
`control/build_queue.rs` (three rewrites, `syms` copied), `control/bounds.rs` (one
rewrite), `control/qsim.rs` (one), the tests `control/bounds_slot_tests.rs` and `control/ext_q_tests.rs` (one
pattern each without `..`), and `codegen/lower/queue_gen.rs` (the dispatch to `ext_call`). The other files match
`ExtCall { arms, .. }` and need no edit. The reference machine's `ExtHost` gains `call_atoms(inst, method, args,
syms)`, whose default answers a call with no symbol by `call` and panics on one, so the existing scripts are
unchanged and a test of a symbol call scripts its answer.

**The codegen.** `lower/queue_gen/ext.rs` `ext_call`: a call with `syms` passes, beside the float array it builds now
(0.0 at a symbol's slot), a private constant `[argc x ptr]` array per call site, `null` at a float atom and at each
symbol the address of a private constant C string, one per distinct name in the module, and calls
`pdlang_ext_call_fs(block, frame, outf, post, inst, method, argc, argv, syms)` in place of `pdlang_ext_call_f`; a
float-only call is unchanged. No per-call store, no ctx word, no new block: the ctx ABI's layout does not move.
`lower/unit/ext.rs` registers the call's tables (above).

**The header and the ABI.** `crates/pdlang-driver/src/driver/header.rs` `EXT_IMPORTS`, after `pdlang_ext_call_f`:
`int pdlang_ext_call_fs(void *block, void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const
float *argv), void (*post)(void *ud, int level, const char *line), int inst, int method, int argc, const float *argv,
const char *const *syms);`, "As pdlang_ext_call_f, for a message with a symbol atom: atom i is the symbol syms[i]
(looked up in the ctx's symbol table at the call) when that is not NULL, else the float argv[i]. A runtime without
this entry fails the link naming it." (a module imports it only when a call carries a symbol, as the header lists
only the entries a module declares). docs/STATE-ABI.md's "C externals as units" table: a row after
`pdlang_ext_call_f`'s, its "Called" a queue target's call of a message with a constant symbol atom, its "With" the
runtime's comment above and `EXTRT_ABI` 4, and the entry named among the calls that pass the block first.

**What an object holds of it now.** A compiled externals row's `-c` object (`p250_e_lrshiftbob`, libpd mode, the
default `-fextrt`, base against this tree): the IR (`-emit-llvm`) is byte for byte the base's, so no irdiff moves; the
object carries the embedded runtime, so it gains the entry's definition, `T pdlang_ext_call_fs`, with its COMDAT group
on native and thumbv7em (`pdlang_extrt_4.pdlang_ext_call_fs`), and grows by 1,096 B native, 606 B wasm32 and 760 B
thumbv7em; no module calls it until step 2.

**Census.** The described classes' `methods` lines, by what can carry a symbol (a typed `s` / `S` argument, the
`symbol` or `anything` slot, an A_GIMME method, a `list` slot): pdlang's 7 descriptors 3 (bonk~'s `read(s)` /
`write(s)`, the files, stay refused by name; choice and sigmund~ through gimme / `list`), ELSE's 266 135 (typed `s` 8,
`symbol` 4, `anything` 12, gimme 92, `list` 84), cyclone's 67 10 (`symbol` 2, `anything` 2, gimme 4, `list` 8). What
the rule lifts beside pique, read from the descriptors (the generator's `symatoms` measurement is step 3's): ELSE's
typed `s` methods are each a table renamed by a message (`set` of `conv.filt~`, `shaper~`, `tabreader`, `tabreader~`;
`table` of `wavetable~`, `wt2d~`, `wt~`), which `renames_table` refuses whatever the atom; `separate`, `break`,
`limit`, `symbol2any` (ELSE) and `listfunnel` (cyclone) send symbols out of their outlets (`c:list1`, `c:anything`,
`c:list2` carrying the name), past the float-only outlet hook; cyclone's `onebang` takes `symbol` and `anything` and
sends a bang out of its second outlet (`sends ... symbol=1:1 anything=1:1`, outlets `c:bang c:bang`), the one class
these lines show the rule lifts; the 92 gimme and 84 `list` classes are lifted atom by atom as step 3 measures them
(how many of them read a symbol is not known until then).

**Build steps.**

1. *The runtime's entry* (built). `externals/extrt/extrt.c` (`pdlang_ext_call_fs`), `externals/test_extrt_callsym.c`
   (new), `externals/src/pd/pique.c` (vendored unmodified) and its `externals/PROVENANCE` line,
   `tests/tools/extlib.sh` (the test's lines). No row.
2. *Constant names into a `tables method` message: pique* (built; docs/DESIGN-extra-bonk-pique.md 5.5 P2). Owns
   `crates/pdlang-control/src/control/queue.rs`, `ext_q.rs`, `ext.rs` (`symbol_atoms`, `message_refusal`,
   `DESCRIPTORS`), `build_queue.rs`, `bounds.rs`, `qsim.rs`, `bounds_slot_tests.rs`, `ext_q_tests.rs`,
   `crates/pdlang-codegen/src/lower/queue_gen.rs`, `queue_gen/ext.rs` (and its `ext_tests.rs`), `lower/unit/ext.rs`,
   `crates/pdlang-driver/src/driver/header.rs` (and `driver/tests.rs`'s header assertion), `docs/STATE-ABI.md`, and
   P2's own files (`externals/build.sh` `CLASSES`, `tests/tools/ext_descgen.py` `MANIFEST`, `externals/descriptors/
   pique.desc`, `crates/pdlang-front/src/pdtree.rs`, `tests/cases/extpique.mk` and its patches,
   `tests/cases/vanilla.mk` (the `pvan_pique*` refusals that move), `docs/STATUS.md`,
   `docs/OBJECTS.md`, `docs/VANILLA-SCOPE.md`). Rows: P2's (both pd modes, native `exact` and line-exact vs libpd;
   5.2's two peaks, `pique 2`, `errthresh 0.5`, a missing table, `pique 1`; refused: a `$1` name, a name from a list
   built at run time, a table a `tabwrite` writes; wasm32 and thumbv7em `-extlib` link rows). Unit tests: a symbol
   call's IR (one `pdlang_ext_call_fs`, its constant array, no `pdlang_ext_call_f`), a float-only patch's IR
   unchanged, `resolve_in`'s admission and refusals, the reference machine's symbol call. Its pd-mode irdiffs: the new
   rows `tag=new`, `differing-outside-new=0`. Measured (release builds against the base, `--sel 'pique'
   --allow-lift`): libpd and pdlang mode each `new-rows=9 lifted=2 moved=2 differing-outside-new=0`, the lifted
   comparisons `pvan_pique_a` (drv, arm) and the moved ones `pvan_pique` (its refusal now the run-time table name);
   hvcc mode's default rows `differing=0` with `--drop-mode-help` (4,813 comparisons, the suite's 3,316).
3. *The `symatoms` line* (built for the two slots, on cyclone's `onebang`). `tests/tools/ext_descgen.py` (the manifest
   key, `measure_symatoms`, the line, `LATER_KEYS` 15) and its self-test (`test_symatoms`: a class as onebang admitted
   at both slots, one that sends the name on as a symbol at neither, one admitted at `symbol` alone),
   `crates/pdlang-control/src/control/ext.rs` (the key, format 15, `parse_symatoms`, `symbol_atoms` the union),
   `control/ext_q.rs` (`slot_symbol_call`); no codegen change: `lower/queue_gen/ext.rs` `ext_call` passes `syms` for
   any method number. pdlang-cyclone's manifest lists `symatoms onebang`; its rows `p384a_onebang_sym` (`symbol foo`
   closed, then open after `bang1`) and `p384b_onebang_any` (`foo 1 2` and a bare `foo`, closed and open) are exact
   and line-exact vs libpd running cyclone's C in both pd modes, and `p384c_onebang_refused_runsym` (a
   `makefilename` name through `symbol $1`) is refused. Next: ELSE's classes, each listed in its manifest with its
   rows, and the atoms past the selector of an A_GIMME, `list` or `anything` method.
4. *Symbols out of an outlet* (`separate`, `break`, `listfunnel`, `limit`, `symbol2any`): an outlet hook that takes
   atoms of either type, designed in 2.13.

### 2.13 Symbols out of an outlet

A compiled call's outlet hook takes floats only. `emit` (`externals/extrt/extrt.c`), which `outlet_bang`, `_float`,
`_symbol`, `_list` and `_anything` all call, hands the running call's hook (`S.cout`, a `pdlang_ext_outf_fn`) the
message's floats, at most `PDLANG_EXT_OUTLET_MAX` (64), and drops a message holding any other atom with one post per
instance (`pdlang: <class> outlet <n> emitted a message of an undeclared shape, dropped`); the selector reaches only
the process hook of `pdlang_ext_hooks` (`H.out`), so a message of floats under another selector (`mantissa 0 1 ...`)
reaches the compiled hook as a bare float list. At build time `ext_arms` (`crates/pdlang-control/src/control/ext_q.rs`)
refuses a connection from an outlet whose descriptor type is not `float`, `bang` or `list<N>`
(`PD_EXT_OUTLET_REFUSAL`, docs/DESIGN-compat.md `ext-outlet-shape`), and the module's hook (`ext_out_fn`,
`crates/pdlang-codegen/src/lower/queue_gen/ext.rs`) runs the arm whose outlet and float count match, any other message
of a wired outlet dropped with `pdlang_ext_shape_drop`'s post. The generator types an outlet `c:anything`
(`outlet_new(.., 0)` or `&s_anything`) unless every probe sent one atom from it (`c:list1`; `list_outlets`,
`tests/tools/ext_descgen.py`), and its driver prints each emitted message's selector and atoms without their types
(`tests/tools/ext_descgen_driver.c` `on_out`: a float `%.9g`, a symbol its name). This section decides the outlet end to
end: what each blocked class sends, the hook, the descriptor line, what the queue builds and the steps; its first class
is ELSE's `float2bits`, which sends constant selectors and floats and takes no symbol in.

**Census.** Every class below is read from its C (ELSE at ea4610c, `Source/Control/<class>.c`; cyclone at 9bc7fd1);
"echo" is a symbol the class was given (a message's atom, a creation atom) sent on, "made" one it builds from text with
`gensym` at run time, "constant" a name of its own C.

| Class | What its outlets send (source lines) | Step that lifts it |
|---|---|---|
| `float2bits` | bang / float: `list` of 32 floats (39); `split`: `mantissa` 23 floats, `exponent` 8, `sign` 1 (27-29); constant selectors, float atoms, no symbol in | 1 |
| `factor` | floats only: a float for 1 (20), else a list of its 1 to 24 prime factors (37), `pd_error` out of range (16): its outlet is `c:anything` for the lengths, not for a symbol | 2 |
| `listspread` | per atom of a list, a float or an echoed symbol (48, 50), a bang for a one-atom list (33): a bang and a float on one outlet | 2 (floats), 3 (symbols) |
| `symbol2any` | the parts of the symbol it got, split at a space: bang for the empty symbol (99), a float (86), a list (88), an `anything` whose selector is the first part (92); a part is `gensym` of a copy (34, 37), or a float where `strtod` reads it whole and it is no hex (32-39), so a name with no space that is no number comes back as itself (an echo), a name `strtod` reads (`7`, `inf`) as a float, and a name holding a space makes new ones (step 3's design, measured) | 3 |
| `break` | the message it got cut at its symbols, each symbol a selector (`outlet_anything`, 22-66): echo | 3 |
| `delace`, `unmerge`, `routeall` | the list they got, dealt or grouped, symbols echoed (`delace.c` 32-34, `unmerge.c` 19-55, `routeall.c` 46-135); their float lists are lowered today by their `listsends` rules | 3 (a symbol atom past atom 0 of a list into the call, 2.12's next step, first) |
| `changed` | the message it got, on either outlet (`changed.c` 37, 65, 69): echo; a float reaches its `anything` method (Pd's `pd_defaultfloat`, `src/m_class.c` 338-350 at f009fd8d: no `list` method) | 3 (its `anything` call first) |
| `limit` | the message it got, at once or from its clock (`limit.c` 27-57, `limit_tick`): echo | 4 |
| `hot` | each slot's stored message (`hot.c` 43-57): echo; its pointer slot stores and sends nothing (48-50) | 5, then 3 |
| `routetype` | the message it got, on the outlet of its type (`routetype.c` 25-76), a pointer through `outlet_pointer` (53, 55) | 5, then 3 |
| `listfunnel` (cyclone) | `list <index> <atom>` per atom, a symbol atom echoed (`listfunnel.c` 54-62; descriptor `c:list2`) | 3 |
| `separate` | the parts of its input split at its separator, each `gensym(buf)` (42, 45): made (`-` splits `a-b`, a constant name) | none before the run-time pool (DESIGN-symbols.md S6) |
| `osc.route` | the address past a matched prefix as a selector, `gensym(nextSlash)` (284): made | none before S6 |
| `osc.format` | a list of the packet's bytes (793), floats whose count the strings' lengths set; `atom_string` (272-621) builds it | none: a list of run-time length (DESIGN-symbols.md Q4) |
| `pipe2` | the message it got, from one clock per message made in the method (78, 98); `atom_string` only in the constructor's post (112) | none: a clock per message is its own blocker |
| `lace`, `merge`, `spread`, `unique`, `voices` | lists whose length the inputs set (`lace.c` 61, `merge.c` 49, `spread.c` 43-54, `unique.c` 55-56, `voices.c` 77-311); a symbol only echoed | none of these steps: a `listsends` rule each |
| `initmess` | its creation atoms as messages (26-126) | none needed: pdlang's desugaring lowers it (`control/desugar/extload/elseinit.rs`) |

So 3 of the 24 make a symbol (`separate`, `osc.route`, and `symbol2any` for a name with a space); the rest send C
constants, floats or echoes. `hot` needs only `class_addpointer` defined: no patch sends it a pointer and its pointer
branch sends nothing. `routetype` also calls `outlet_pointer`; both are declared in `externals/include/m_pd.h` (475,
586) and defined nowhere under `externals/`.

**Pd, measured (libpd running ELSE's `float2bits.c`, both pd modes; a probe kept outside the tree).** A loadbang sends
`0.5`, then `split`, into `[float2bits]` wired to `[print f2b]`; Pd's trace:

    f2b: 0 0 1 1 1 1 1 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
    f2b: mantissa 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
    f2b: exponent 0 1 1 1 1 1 1 0
    f2b: sign 0

and with `-2` into `[route mantissa exponent sign]`, its three outlets and the reject printed: `rej: 1 1 0 ...` (the
32-float list matches no case), `man:` 23 zeros, `exp: 1 0 0 0 0 0 0 0`, `sgn: 1`. pdlang refuses both patches at
`float2bits` (object 6): `a connection from an outlet of a C external that sends neither a float, a bang nor a list
of floats is not lowered in libpd / pdlang mode`, raised by `ext_arms` (`control/ext_q.rs`).

**The hook.** A new hook type and one new call entry, beside the others, in `externals/extrt/extrt.c`:
`typedef void (*pdlang_ext_outa_fn)(void *ud, int inst, int outlet, int mode, const char *sel, int argc, const float
*argv, const char *const *syms)` and `int pdlang_ext_call_a(void *block, void *ud, pdlang_ext_outa_fn outa,
pdlang_ext_print_fn pr, int inst, int method, int argc, const float *argv, const char *const *syms)`. The call's atoms
are `pdlang_ext_call_fs`'s (2.12); `outa` gets each message as its selector (Pd's: `bang`, `float`, `symbol`, `list`
or an `anything`'s, the `t_symbol`'s `s_name`), its floats (0 at a symbol) and, only when an atom is a symbol, `syms`
with the name at a symbol and NULL at a float (NULL when every atom is a float, so a float message costs no array).
`emit` tries `S.couta` first: up to 64 atoms on the stack, a pointer atom (no compiled patch makes one) dropped with
the existing post, a longer message clipped as the float hook clips it (the descriptor never declares one). The four
entries that set `S.cout` today (`pdlang_ext_call_f`, `_call_fs`, `_perform_f`, `_clock_fire_f`) clear `S.couta` for
their frame and restore it, so a float call nested inside an atom hook keeps its own hook; their signatures and what
their hooks get do not change. So `EXTRT_ABI` stays 4 (its rule: the number moves with a change to an entry a compiled
patch calls; an object importing the new one fails to link with a runtime without it, naming it). Rejected: a
selector argument added to `pdlang_ext_outf_fn`, which changes every compiled call and moves the ABI to 5.

**A symbol out becomes an id where a consumer needs one.** A selector the module only tests is never an id: each arm
compares it with its own constant (a private constant C string per distinct selector, the compare inline, no libc). A
symbol atom, or a selector the queue passes on as a run-time selector, becomes its id of the plan's static table
(`QueuePlan::syms`, DESIGN-symbols.md section 1) by a binary search over a new private rodata index of the ids sorted
by string, `pdlang_qsymsort`, beside `pdlang_qsyms` / `pdlang_qsymoff` (`qsym_globals_named`,
`lower/queue_gen.rs`). The compiler puts in the table every constant symbol a C external box of the plan receives (its
creation atoms and the constant names of the messages into it, the only symbols such a box can get: a run-time symbol
into it is `PD_EXT_MSG_REFUSAL`, `resolve_in`), so an echo is always found. A made symbol is not in the table, and an
outlet the descriptor marks as sending one is refused at build time until the run-time pool (S6) interns it: a name
the module could not map is not dropped at run time with a post. Measured (a lookup loop on the host, x86-64 `cc -O2`
(GCC 7.3.1), CPU seconds, 2·10^7 lookups, the four selectors last in the table): an arm's compare against its 4
constants 4.9 ns a hit and 3.8 a miss; over a table of 5 names a linear walk 6.1 ns, the binary search 6.5-6.8; over
205 names the linear walk 174 ns a hit and 284 a miss, the binary search 12.0-12.4 and 15.4-15.5, an FNV-1a hash
14.0 and 9.7. The binary search over 205 names costs under 1% of 2.12's `gensym` of two names at a call over a table
of that size (1,614-1,624 ns), and about 0.001% of a 64-sample tick at 48 kHz per symbol. thumbv7em was not measured (no device run; the
search is byte compares over rodata, no soft-double).

**The descriptor: an `outshapes` line, format 16.** `outshapes <outlet>=<shape>[,<shape>...] ...`, a shape
`<selector>:<atoms>`, `<atoms>` the atoms in order as run-length entries joined by `+`, `f<n>` floats, `s<n>` symbols
the class was given, `c<name>` one constant symbol of its C, `n<n>` symbols it made, `-` none (`0=list:f32,mantissa:f23,
exponent:f8,sign:f1` for `float2bits`; `tag:s1+ck+f1` a symbol given, the constant `k`, a float: the `+` keeps a
`c<name>` from running into the next entry). The generator writes it only for a class its library's manifest lists under
`outshapes <class>` (`MANIFEST_CLASS_KEYS`, `tests/tools/ext_descgen.py`), as `symatoms` and `listsends` are opted in, so no
other descriptor of this tree, ELSE's or cyclone's moves (each library's `make check-descriptors`). `measure_outshapes`
runs the class's method probes and its `sends` sequence with the driver printing each atom's type (a `-t` option of
`tests/tools/ext_descgen_driver.c`, `f:<v>` / `s:<name>`, passed only for a listed class), and records each connected
outlet's distinct (selector, atom types) pairs; a symbol atom is `s` when its name is one the probes gave the instance
(creation atoms included), `c` when it is the same name whatever the probes gave, else `n`. A selector holding `,`,
`:` or `=`, a shape of more than 64 atoms or more than 32 shapes on an outlet is refused naming the class. The token
of a listed outlet stays as it is (`c:anything`), so the reader's `outlets` line is unchanged; the compiler reads the
line into `ExtClass::outshapes` (`crates/pdlang-control/src/control/ext.rs`: `KEYS`, `FORMAT_MAX` 16; a shape not of
that form, an outlet past the class's or given twice is refused naming the key), and the generator's `LATER_KEYS`
gains `outshapes` 16. A shape the probes never reached is not in the line; the class sending one at run time is the
existing drop and post (`ext-outlet-shape`), the deviation row's text gaining "a shape its descriptor's `outshapes`
does not list".

**The control side.** `ext_arms` builds, for a wired outlet with `outshapes`, one arm per shape, its message the
constant selector and the bound atoms as a message box would send them: `bang:-` a bang, `float:f1` a float,
`list:f<n>` the floats, any other selector `QAtom::Sym(<selector>)` then the floats (`mantissa` and 23 locals). The
arm gains the selector it matches: `QExtArm::sel: Option<String>` (`control/queue.rs`), `None` on every arm built
today (matched by count only, whatever the selector: unchanged), `Some` on a shape arm; `ExtHost` gains `call_sel`,
answering (outlet, selector, floats), whose default wraps `call_atoms` with no selector, and `walk_ext` matches a
`Some` arm by outlet, selector and count. What the arm sends goes to the downstream through the queue's own `emit`,
so the boxes that take it are those that take the same constant message from a message box (`print`, `route` with
symbol cases, `t a`, a `list` object, `s` with a constant name, a message box's `$k`), each refusing what it refuses
of a message box today. Step 3 binds a symbol atom (`s`, `c`) as `QAtom::Id(QV::L(..))` and a symbol selector as a
run-time selector; S1's consumers take them (`print`, `sel` / `select`, `route`, `symbol`, `t s` / `t a`, `pack s`,
`spigot`, `send`, a message box's `$k`), every other object refuses them with `QUEUE_SYMID_REFUSAL`
(`control/symvals.rs`), and another C external with `PD_EXT_MSG_REFUSAL` (`control/ext_q.rs` `resolve_in`). Stays
refused by name, in `ext_arms`: an outlet with neither a lowered token nor `outshapes` (`PD_EXT_OUTLET_REFUSAL`); a
shape with an `n` atom (a new `PD_EXT_OUTLET_MADE_REFUSAL`: `a C external that makes a symbol at run time and sends
it out of an outlet is not lowered in libpd / pdlang mode (the run-time symbol pool is not built)`); until step 3 a
shape with any symbol atom; until step 4 a shape arm reached from a clock's callback or a perform routine (the call
entries there keep the float hook).

**The codegen.** `ext_out_fn` (`lower/queue_gen/ext.rs`): a call with a `Some` arm is built with the atom hook's
signature (`ptr ud, i32 inst, i32 outlet, i32 mode, ptr sel, i32 argc, ptr argv, ptr syms`); each arm tests outlet,
count and, for a `Some` arm, the selector; a `None` arm of that call keeps its count-only test; the drop branch is
today's. Every arm of such a call holds floats only and also needs a null `syms` (one `icmp` of the hook's last
parameter, and-ed into each arm's match): `emit` passes a symbol atom as float 0 with its name in `syms`, so without
the test a message `mantissa foo` would match `mantissa:f1` and send `mantissa 0` on; with it the message takes the
drop post, as an unmatched count does. `ext_call` then calls `pdlang_ext_call_a` with that hook, passing `syms` as `_call_fs` does (null for a
float-only message); every call without a `Some` arm calls `_call_f` / `_call_fs` as now, so no module that builds
today changes. `crates/pdlang-driver/src/driver/header.rs` `EXT_IMPORTS` lists the entry after `pdlang_ext_call_fs`
(a module imports it only when a call has a shape arm), and docs/STATE-ABI.md's "C externals as units" table gains its
row, `EXTRT_ABI` 4.

**Build steps.**

1. *The atom hook and constant selectors: `float2bits`.* Owns `externals/extrt/extrt.c` (`pdlang_ext_outa_fn`,
   `extrt_couta`, `emit`, `pdlang_ext_call_a`, the four entries' save and restore), a new `externals/test_extrt_callsel.c`
   and its lines in `tests/tools/extlib.sh`, `tests/tools/ext_descgen_driver.c` (`-t`), `tests/tools/ext_descgen.py`
   (`outshapes`, `measure_outshapes`, `LATER_KEYS`) and `tests/tools/test_ext_descgen.py`,
   `crates/pdlang-control/src/control/ext.rs` (`KEYS`, `FORMAT_MAX`, `ExtClass::outshapes`) and `ext_tests.rs`,
   `control/queue.rs` (`QExtArm::sel`, `ExtHost::call_sel`, `walk_ext`), `control/ext_q.rs` (`ext_arms`) and
   `ext_q_tests.rs`, the other builders of `QExtArm` (`control/build_queue.rs`, `bounds.rs`, `qsim.rs`, which copy
   `sel`), `crates/pdlang-codegen/src/lower/queue_gen/ext.rs` (`ext_out_fn`, `ext_call`) and its `ext_tests.rs`,
   `crates/pdlang-driver/src/driver/header.rs` and `driver/tests.rs`'s header assertion, docs/STATE-ABI.md,
   docs/DESIGN-compat.md (the `ext-outlet-shape` row), docs/STATUS.md and docs/OBJECTS.md, and `ci/else.pin`; in
   pdlang-else `manifest.txt` (`outshapes float2bits`), `descriptors/float2bits.desc`, `scripts/gen_probes.py`
   (`float2bits` leaves `NO_ROW`), its rows and `docs/INVENTORY.md`. Rows (exact and line-exact vs libpd running
   ELSE's C, both pd modes): the two probes above, `set` then a bang, a float into the right inlet then `split`, and
   their `-extlib` rows; unit tests: a shape arm's IR (one `pdlang_ext_call_a`, the selector compares, no
   `pdlang_ext_call_f`), a float-only patch's IR unchanged, the reference machine's selector arms. Its pd-mode irdiffs:
   the new rows `tag=new`, `differing-outside-new=0`; hvcc mode `differing=0`.

   **Step 1 built.** As designed, with two changes. The atom hook is not a member of the state's header: it is the
   runtime's per-thread `extrt_couta`, saved, set and restored by each entry as the header's `cout` is, because a
   member grows `struct extrt` (312 to 320 bytes on x86-64, 208 to 216 on wasm32 and thumbv7em, measured with
   `sizeof` in a unit including `extrt.c` on each target) and with it every patch's externals block
   (`EXTRT_RECORDS_*`, `control/ext.rs`), so the block of every patch with a C external would move; outside it no
   block moves. And a shape's atom runs are joined by `+` (above). The generator measures `float2bits`
   `0=list:f32,mantissa:f23,exponent:f8,sign:f1`, its only descriptor change in either library (each library's
   `make check-descriptors`); `test_ext_descgen.py`'s two-class fixture gives `0=list:f4,hi:f2,lo:f2,tag:s1+ck+f1,made:n1`
   and the refusal of a selector holding `:`. pdlang-else's rows `pel_fb_split` (0.5 into `float2bits`, then `split`),
   `pel_fb_route` (-2, then `split`, through `route mantissa exponent sign`), `pel_fb_set` (`set 3` then a bang into
   `float2bits 1`) and `pel_fb_rin` (1.5 into the right inlet, then `split`) are exact and line-exact vs libpd running
   ELSE's C in both pd modes, and the first two also linked with the library (native, wasm32 bit for bit,
   thumbv7em linked). The thumbv7em IR of `pel_fb_route` holds no `strcmp`: each shape arm's selector is an inline
   chain of byte compares (`xo.sel` blocks) against the module's constant, and the object's `strcmp` is the runtime's
   own. `externals/test_extrt_callsel.c` (in `make -C tests extlib`) runs `float2bits`' four messages through the
   hook, a float call nested in it keeping its own hook, a symbol atom's name, a pointer atom dropped with one post
   and a message of 70 atoms clipped to 64.
2. *Several float shapes on one outlet: `factor`, `listspread`.* `tests/tools/ext_descgen.py` (a manifest line of extra
   float probes for `outshapes`, `factor`'s powers of two that reach each length 1 to 24; `outshapes` inside a
   `letshapes` entry), `control/ext.rs` (that entry's parse), pdlang-else's manifest, descriptors and rows. No runtime
   or codegen change.

   **Step 2 built.** The manifest line is `outprobes <class> <selector> <vector>;<vector>...`, read as a `msgheap`
   line is (`<k>*<atom>` words, each selector of a class once) and only for a class its manifest lists under
   `outshapes`; `measure_outshapes` sends its messages into the first inlet of one more instance (`outprobe_set`),
   after the `sends` probes' instances, and the generator's `--class` form takes them as `--outprobe`. Measured:
   `factor`'s `sends` probes alone reach `list:f4`, `list:f6` (the stream's 60 and 144), `float:f1` (1.5) and
   `list:f10` (100000), and its powers of two 2^0 to 2^24 the other 21 lengths, 25 shapes on the outlet. Two changes
   from the design. `listspread` needs the line too: its `sends` probes reach `bang:-` only from its last outlet (the
   stream's floats, clipped to the last), never from another, so its manifest sends it the floats 1 to 8 (a bang
   from each outlet of every row); no probe sends it a symbol. And a row's shapes are not only the row's runs of the
   class's: `measure_letshapes` measures `outshapes <entries>` after the row's `sends` with `measure_outshapes` at
   the row's points and the row's inlet values (`row_inlet_values`), and the reader requires it on every row of a
   class with the `outshapes` line and refuses it on a class without, naming the row; the class's line is read
   before the rows, which `LetShape::outshapes` holds over the row's outlets, and `ext_arms` takes the box's
   (`ExtClass::box_lets`). The descriptor stays at format 16: a reader of format 16 without the row's entry refuses
   the row as a malformed `sends` (measured on an earlier build with pdlang-else's new `listspread.desc`), so no box
   builds on a misread; `factor.desc` reads as it did. A `list:f1` arm (a prime) sends its one float as a message
   box's `list 7` does, printed `fac: 7` as Pd prints it. pdlang-else's rows `pel_fac_a` (1, 7, 12, 65536),
   `pel_fac_24` (2^24: 24 twos), `pel_fac_prime` (1048583, a prime, then 1048584), `pel_lsp_a` (`listspread 3`),
   `pel_lsp_d` (no argument, two outlets: a bang clipped to the last, an index 0 clipped to 1) and `pel_lsp_1`
   (`listspread 1`: atoms past its one outlet dropped) are exact and line-exact vs libpd running ELSE's C in both pd
   modes, the first and the fourth also linked with the library; no other descriptor of either library moved.
3. *Symbol atoms that echo, and run-time selectors: `symbol2any`, then `break`, `listfunnel`.* `tests/tools/ext_descgen.py`
   (`s` / `c` / `n`; `measure_symatoms` admitting a slot whose messages are its outlets' `outshapes`, so
   `symbol2any`'s `symbol` slot is admitted), `control/ext_q.rs` (`QAtom::Id` arms, the table entries of a box's
   constant symbols, `PD_EXT_OUTLET_MADE_REFUSAL`), `control/symvals.rs` (`SymTab` order), `lower/queue_gen.rs`
   (`pdlang_qsymsort`), `lower/queue_gen/ext.rs` (the search), their tests; then the list and `anything` classes
   (`delace`, `unmerge`, `routeall`, `changed`, `listspread`'s symbols) behind 2.12's atoms past atom 0. `break` and
   `listfunnel`: "Step 3 for `break` and `listfunnel` (design)" below (names past atom 0, names as constants in the
   arms, `break`'s `echoparts` line).

   **Step 3 for `symbol2any` (design).** *Pd, measured* (libpd running ELSE's `symbol2any.c`, both pd modes; probes
   kept outside the tree, a loadbang sending each name, then a bang, into `[symbol2any]` wired to `[print s2a]`, or
   to `[route float list]` / `[route bang float list symbol]` with a `print` per outlet to show each message's type).
   `symbol foo` then a bang prints `s2a: foo` twice (the bang sends the last again); the empty symbol (`[symbol(`)
   then a bang `s2a: bang` twice; `symbol foo\ 1` (a name holding a space) `s2a: foo 1` twice. Through the route:
   `foo` reaches the reject outlet as `foo` (an `anything` of no atom), `foo\ 1` as `foo 1`, `0x10` as `0x10` (a hex
   name stays a symbol, `ishex`), `1\ foo` the `list` outlet as `1 foo`, and the names `7` (from `[makefilename
   %d]`) and `inf` the `float` outlet as `7` and `inf`: `strtod` reads them whole. A name that is one of Pd's own
   selectors is no echo downstream: `bang` reaches the `bang` outlet, `float` the `float` outlet as `0`, `list` the
   `bang` outlet, `symbol` the `symbol` outlet as the empty symbol (Pd's `pd_typedmess` calls the method the selector
   names), while `-` reaches the reject outlet as `-`. pdlang refuses every one of these patches at `symbol2any`'s
   input, in both pd modes: ``a message into a C external other than a bang, a float, a list of floats or a message
   of one of its methods with float arguments (a symbol, `anything` or a run-time symbol: not lowered yet) is not
   lowered in libpd / pdlang mode`` (`PD_EXT_MSG_REFUSAL`). So the echo is not a property of every name without a
   space: the build step echoes only the names below and refuses the rest.

   *The selector in `outshapes`.* `measure_outshapes` writes a selector as it is: with `outshapes symbol2any` added,
   the generator's `--class` form (`--outshapes --symatoms`) gives `outshapes 0=bang:-,x:-`, `x` the name its `symbol
   x` probe gave, and the note ``symatoms `symbol`: not admitted: `symbol x` into `symbol2any `: it sends `x` from
   outlet 0``. Today's reader takes `x:-` as the constant selector `x`, which no patch's message matches (any other
   name would be dropped with the shape post): a misread, so no manifest lists `outshapes symbol2any` before the
   generator classifies selectors. It classifies a selector as it does a symbol atom: one the probes gave (`given`)
   and that follows the renamed run (`x`, then `w`: `OUTSHAPE_RENAME`) is written `(s)`, one the class makes `(n)`
   (refused at build time, `PD_EXT_OUTLET_MADE_REFUSAL`), one that stays the same the constant it is today. `(` is
   one of `SELECTOR_SPECIAL`, so no literal selector is written `(s)`; a line holding one is format 17 (`FORMAT_MAX`
   17, the writer's `format` line), since a format-16 reader would read `(s)` as a literal selector and refuses a
   format-17 descriptor by its `format` line. `symbol2any` then measures `0=bang:-,(s):-`. No probe reaches a float
   or a list shape (the driver types an atom by its text, so none sends the symbol `7`): a name that would make one
   is refused at build time (below), never dropped at run time.

   *The slot.* `measure_symatoms` leaves the `symbol` slot out because the call sends a selector other than a float
   one (`symatoms_fits`). It admits a slot when each message of the probes' calls fits a shape of its outlet's
   `outshapes` line (an `(s)` selector fitting when it is the probe's own name), giving `symatoms symbol=0`;
   `slot_symbol_call` (`control/ext_q.rs`) then calls the `symbol` method with the constant name as atom 0, as it
   does cyclone's `onebang`, and a bang calls the `bang` method as now.

   *The arm.* `QExtArm::sel` becomes a selector match: a constant (each `Some` arm today) or the given selector
   (`(s)`). For a `(s):-` shape `ext_arms` builds an arm of no float that matches any selector, its message the
   run-time selector bound to a local (`QAtom::Id(QV::L(..))`, no atom after it), behind the `bang:-` arm so that a
   bang stays a bang. `ext_out_fn` tests outlet, `argc == 0` and a null `syms` for it, compares no selector bytes,
   and looks the selector up in the sorted index (`pdlang_qsymsort`, the binary search above); a miss goes to the
   drop post. A C external box gets only constant names (a run-time symbol into it is `PD_EXT_MSG_REFUSAL`) and the
   compiler puts each in the table, so the lookup always finds the echo. `walk_ext` and `ExtHost::call_sel` match
   the given selector the same way.

   *Downstream.* S1's consumers take the run-time selector (`control/symvals.rs`): `print` prints the name, `route`
   matches it as `route_anything`, `symbol` stores and sends it, `t a` / `t b`, `spigot`, `send` and the case
   outlets of a `sel` pass it on, and a message box's `$k` finds no atom. `sel` / `select` and a `trigger` outlet
   other than `a` / `b` refuse a run-time selector by their own texts, every other object with `QUEUE_SYMID_REFUSAL`,
   another C external with `PD_EXT_MSG_REFUSAL`.

   *Names refused at build time.* The queue treats a run-time selector spelling `bang`, `float`, `symbol` or `list`
   as an ordinary selector where Pd calls that method (symvals.rs), and `symbol2any` makes a float of a name
   `strtod` reads. So a constant name into a slot whose outlet has an `(s)` shape is admitted only when it is plain:
   its first byte a letter or `_`, the others letters, digits, `_`, `-` or `.`, and it is none of `bang`, `float`,
   `symbol`, `list`, `pointer` and, in any case, `inf`, `infinity`, `nan` (the only words `strtod` reads whole that
   start with a letter). Any other constant name (holding a space, led by a digit, a sign or a dot, a selector of
   Pd's) is refused naming the box with `PD_EXT_OUTLET_MADE_REFUSAL`: the class's output is made from the name's
   text. The empty symbol is the `bang:-` shape. The rule is the compiler's, not the class's, and conservative for
   every class with an `(s)` shape (`0x10`, which `symbol2any` echoes, is refused); the generator's `symbol x` probe
   checks that a plain name echoes.

   *Files* (each grepped at this tree): `tests/tools/ext_descgen.py` (`measure_outshapes`: the selector's class;
   `symatoms_fits` / `measure_symatoms`: a slot admitted by its outlets' shapes; the format-17 `format` line) and
   `tests/tools/test_ext_descgen.py`; `crates/pdlang-control/src/control/ext.rs` (`parse_outshapes`, `OutShape::sel` a
   constant or the given selector, `FORMAT_MAX`, `KEYS`) and `ext_tests.rs`; `control/queue.rs` (`QExtArm::sel`,
   `walk_ext`, `ExtHost::call_sel`); `control/ext_q.rs` (`ext_arms`, `shape_message`, the plain-name check in
   `slot_symbol_call`) and `ext_q_tests.rs`; the builders that copy `sel` (`control/build_queue.rs`, `bounds.rs`,
   `qsim.rs`); `control/symvals.rs` (`SymTab`: the names into a C external box); `lower/queue_gen.rs`
   (`qsym_globals_named`: `pdlang_qsymsort`); `lower/queue_gen/ext.rs` (`ext_out_fn`: the given-selector arm and
   the search) and its `ext_tests.rs`; docs/DESIGN-compat.md (`ext-outlet-shape`), docs/STATUS.md and
   docs/OBJECTS.md, `ci/else.pin`. In pdlang-else: `manifest.txt` (`outshapes symbol2any`, `symatoms symbol2any`),
   `descriptors/symbol2any.desc` (regenerated), `scripts/gen_probes.py` (`symbol2any` leaves `NO_ROW`), its rows
   (`tests/suite/cases/else.mk` by `scripts/gen_suite.py`) and `docs/INVENTORY.md`.

   *Rows* (pdlang-else, the prefix `pel_s2a_` free): `pel_s2a_sym` (`symbol foo` then a bang), `pel_s2a_empty` (a
   bang before any name, the empty symbol, then a bang), `pel_s2a_route` (`symbol foo` and `symbol bar` into `[route
   foo bar]`, a `print` per outlet) and `pel_s2a_t` (`symbol foo` through `[t a a]` into two prints), exact and
   line-exact vs libpd running ELSE's C in both pd modes, the first also linked with the library (`-extlib`);
   `pel_s2a_refused_space` (`symbol foo\ 1`), `pel_s2a_refused_kw` (`symbol float`) and `pel_s2a_refused_num`
   (`symbol inf`), each refused with `PD_EXT_OUTLET_MADE_REFUSAL`. Unit tests: the `(s)` parse and its format, the
   given-selector arm's IR (no selector compare, the null and count tests, the search call), a float-only call's IR
   unchanged, the reference machine's echo through `call_sel`, and the generator's selector classes in
   `test_ext_descgen.py`'s fixture.

   *Definition of Done.* The rows above pass (the refused ones naming the text); `bash ci/gate.sh else-ext` passes
   at the moved pin with no other descriptor of either library moved (each library's `make check-descriptors`); the
   pd-mode irdiffs `differing-outside-new=0` with the new rows `tag=new`, hvcc mode `differing=0`; docs/STATUS.md,
   docs/OBJECTS.md and pdlang-else's inventory name `symbol2any` lowered for plain names. Sized for one task; `break`
   (its selectors and symbol atoms in one message, a `s` atom past atom 0) and `listfunnel` (a `list2` of an index
   and an echoed atom) are the later parts of this step.

   **Step 3 built for `symbol2any`.** As designed, with these changes. *The heap:* `symbol2any_symbol` copies the
   name into a `getbytes` block and frees it before it returns, so with `heap_msg 0` the probes measure `it takes heap
   (256 -> 272 bytes)` and the slot stays out. The manifest's `heap_msg` for `symbol2any` is 256, and
   `symatoms_fits` allows a call a heap high-water up to the class's `heap_msg` above the one before it (a share taken
   and given back), while `measure_symatoms` sends each probe twice and refuses a slot whose high-water grows from
   the first call to the second (`it keeps heap`). The plain-name check bounds the name by the same share: its copy,
   `len + 1` bytes rounded up to the runtime's 16-byte unit, must fit in `heap_msg`, so a name of 256 bytes or more
   is refused with `PD_EXT_OUTLET_MADE_REFUSAL` (one of 255 echoes). *The table:* `SymTab`'s order is unchanged; the
   box's creation symbols and each constant name a call into a class with an `(s)` shape carries are interned by
   `ext_q.rs` (`intern_box_names`, `intern_call_names`), and `qsym_search` (`lower/queue_gen.rs`) builds
   `pdlang_qsymsort`, the table's ids sorted by their bytes, beside `qsym_globals` with the search
   `pdlang_q_symfind` (no libc), only in a module with a given-selector arm. *The arm:* `QExtArm::sel` is
   `Option<QExtSel>` (`Const` or `Given`); `ext_out_fn` binds the found id, as its `f32` value, to the arm's local.
   *The selector classes:* `OutSel` (`control/ext.rs`) parses `(s)` and `(n)`; a `(n)` shape makes a symbol (refused
   at build time as an `n` atom is), any other selector holding `(` or `)` is malformed, and a selector class below
   format 17 is refused naming the key. *The empty symbol:* `symbol` of no atom (`[symbol(`) calls an admitted
   `symbol` slot with the empty name, as Pd's `pd_typedmess` calls it with `&s_` (it was `PD_EXT_MSG_REFUSAL`); for
   `symbol2any` that sends a bang. No change in `symvals.rs`, `build_queue.rs`, `bounds.rs` or `qsim.rs`: the arm's
   selector is copied whole and the run-time selector is S1's. pdlang-else's `scripts/gen_suite.py` writes the three
   refused rows' `tests/suite/deviations.tsv` entries.

   Measured. The generator gives `symbol2any.desc` `format 17`, `heap_msg 256`, `symatoms symbol=0` and `outshapes
   0=bang:-,(s):-`, its only descriptor change in either library (pdlang-else's `make check-descriptors`, 267
   descriptors, and pdlang-cyclone's, 72, at the new generator); `test_ext_descgen.py`'s `synecho` (an echo as
   `symbol2any`'s) gives `0=bang:-,(s):-` with the slot admitted, `synmade` (a name it makes, as the selector)
   `0=(n):-` with the slot left out. pdlang-else's `pel_s2a_sym` (`s2a: foo` twice), `pel_s2a_empty` (`s2a: bang`
   three times), `pel_s2a_route` (`rej: baz`, `foo: bang`, `bar: bang`) and `pel_s2a_t` (`right: foo`, `left: foo`)
   are exact and line-exact vs libpd running ELSE's C in both pd modes, `pel_s2a_sym` also linked with the library;
   `pel_s2a_refused_space`, `pel_s2a_refused_kw` and `pel_s2a_refused_num` are refused naming the box with
   `PD_EXT_OUTLET_MADE_REFUSAL` (the rows' run: 28 checks of 17 rows passed). Unit tests: the `(s)` / `(n)` parse and
   their format (`ext_tests.rs`), the reference machine's echo, route and `t a a`, the empty symbol and the refused
   names (`ext_q_tests.rs`), the given-selector arm's IR (`queue_gen/ext_tests.rs`), the generator's selector
   classes, `outshape_fits` and the heap share (`test_ext_descgen.py`). Left in this step: `break` and `listfunnel`.

   **Step 3 for `break` and `listfunnel` (design).** *Pd, measured* (libpd running ELSE's `break.c` and cyclone's
   `listfunnel.c`, both pd modes; probes kept outside the tree, a loadbang into a message box of the inputs below,
   `\,` between them, into the class wired to a `[print]`; Pd posts no error in any). `[break -]`: `-a 1 2 -b x 3 -c`
   prints `-a 1 2`, `-b x 3`, `-c` (each part `outlet_anything` with its first atom as the selector, `break.c` 30-67);
   `foo 1 -b 2` `foo 1`, `-b 2` (the first part keeps the message's selector, which is never tested); `foo -b` `foo`,
   `-b`; the list `1 2 -b 3` `1 2`, `-b 3`; `list -b 3` only `-b 3` (a first part of no atom under `list` is not sent,
   49-57); `-a -b -c` `-a`, `-b`, `-c`; `-a` itself; `symbol -x` `-x`, an `anything` of no atom, and `symbol foo` `symbol
   foo` (`break_symbol` tests the name, 19-28); `5` `5`; a bang `bang` (Pd's `pd_defaultbang` calls the `anything`
   method of a class with no `list` one, with the selector `bang`, `src/m_class.c` 303-308 at f009fd8d; a list of two
   or more atoms likewise reaches it under `list`, `pd_defaultlist` 374-415); `[symbol(` `symbol ` (the empty
   symbol); `[5(` into `[$1 -b 2(` `5`, `-b 2`. `[break]` (no creation symbol) passes each message on whole: `-a 1 2 -b x
   3 -c`, `symbol foo`, `1 2 -b`, `5`, `bang`. `[break s]`: `a 1 symbol x 2 s 3` prints `a 1`, `symbol x` (the part
   `symbol x 2` reaches `print`'s symbol method, as from a message box), `s 3`, and `a sym` `a`, `sym` (a prefix test:
   `strncmp` over the creation symbol's length); `[break --]`: `-a --b 1 --c` `-a`, `--b 1`, `--c`, and `x -y --` `x
   -y`, `--`. `[listfunnel]`: `1 foo 3` prints `0 1`, `1 foo`, `2 3` (`listfunnel_list` to `_anything`, one `list
   <index> <atom>` per atom, the atom copied whole, `listfunnel.c` 45-63, 81-85); `foo 1 2` `0 foo`, `1 1`, `2 2`;
   `symbol bar` `0 bar`; `5` `0 5`; `list a 7` `0 a`, `1 7`; a bang and the empty list nothing (`pd_defaultbang` calls
   the `list` method of a class that has one, here with no atom); through `[route 0 1 2]`, `1 foo 3` prints `r0: 1`,
   `r1: foo`, `r2: 3`. `[listfunnel 10]`: `1 2` `10 1`, `11 2`; after `offset 3`, `a b` `3 a`, `4 b`, and `4.5` `3
   4.5`. So every symbol either class sends is the selector or an atom of the message the same call got, sent on (no
   `gensym` of new text, no state holding a name): `break`'s messages are runs of that message, `listfunnel`'s an
   index and one of its atoms. pdlang refuses each of these patches at the class's input in both pd modes with
   `PD_EXT_MSG_REFUSAL`, but the float-only ones: `5` and `-2.5` into `[break -]` (its `c:list1` outlet's one-float
   arm) and `1 2 3`, `7`, `offset 2`, `8 9` into `[listfunnel]` (`0 1`, `1 2`, `2 3`, `0 7`, `2 8`, `3 9`: its `c:list2`
   arm) build and are exact and line-exact vs libpd running the C in both pd modes. `listfunnel`'s
   `list=0:unbounded anything=0:unbounded` bounds nothing the queue builds (no caller reads
   `ExtClass::messages_per_call`; an arm runs once per message, whatever their number), and stays: a call carries at
   most 256 atoms (`EXT_CALL_MAX_FLOATS`), so it sends at most 256 messages.

   *The constant messages downstream, measured.* Every name these classes send is a constant of the patch (a run-time
   symbol into a C external is refused before the call), so an arm can send its message on as a message box of the
   same constants does. A vanilla probe of those messages from message boxes (`-a 1 2`, `-b x 3`, `symbol x 2`, `list 1
   foo`, `list -b 3`, `sym`, `list 1 2` into `[print]`; `list 0 1`, `list 1 foo`, `list 2 3` into `[route 0 1 2]`) is
   exact and line-exact vs libpd in both pd modes today. So, unlike `symbol2any` (whose bang sends again a name an
   earlier call gave, an id of the plan's table), these classes' arms carry their names as constants: no table entry,
   no search, and each consumer of a constant message takes them.

   *The descriptor lines, measured* (the generator's `--class` form on each class's C with `--outshapes --symatoms`).
   `listfunnel`: `symatoms symbol=0 anything=0`, `outshapes 0=list:f2,list:f1+s1,list:f1+canything`; `break`: `symatoms
   symbol=0` with the note ``symatoms `anything`: not admitted: `x 1 2 3` into `break `: it sends `x 1 2 3` from outlet
   0, no shape of its `outshapes` entry`` and `outshapes 0=float:f1,symbol:s1,anything:f3,anything:f9,anything:-`. Both
   misread the `anything` slot: `method_probes` sends it under the selector `anything`, which `outshape_runs`' second
   run does not rename (it renames the atoms after the selector), so the echoed selector reads as a constant of the C.
   With that slot probed under `x` (a name that is no method, as `symatoms_probes` picks it), the rename applied to the
   selector too and `x` among `measure_outshapes`' given names (a prototype kept outside the tree), `listfunnel`
   measures `outshapes 0=list:f2,list:f1+s1` and `break` (the empty creation vector) `0=float:f1,symbol:s1,(s):f3,
   (s):f9,(s):-`, each `symatoms symbol=0 anything=0`; no descriptor of either library moves (no class listed under
   `outshapes` has an `anything` method). `break`'s manifest vectors are the empty one alone, so no probe cuts a
   message; given `--args x` and the probe `y 1 x 2 xa 3 b`, its line grows a shape per cut (`y:f1+s1+f1+s1+f1+s1`,
   `y:f1+s1`, `(n):f1+s1`, ...: the creation symbol is not renamed, the second run cuts elsewhere and its names read
   as made). `break`'s shapes are those of the message it got, which no finite line holds: `listfunnel` takes the
   `outshapes` line, `break` a new one (below).

   *Input atoms.* 2.12's `symatoms` admits a name at atom 0 of the `symbol` and `anything` slots. Both classes take a
   name at any atom: `listfunnel`'s `list` slot (`1 foo 3`, `list a 7`) and `anything` slot (`a b`), `break`'s
   `anything` slot (`-a 1 2 -b x 3 -c`). A new entry form `<slot>=*`, every atom of the slot's messages, which
   `parse_symatoms` (`control/ext.rs`) reads as the atoms 0 to 255 (`EXT_CALL_MAX_FLOATS`), so `ExtClass::symbol_atoms`,
   `resolve_in` and `slot_symbol_call` (`control/ext_q.rs`), which test each symbol atom's index against it, take it
   unchanged; the runtime's atom loop (`call_atoms_on`, `externals/extrt/extrt.c`, behind `pdlang_ext_call_fs` and
   `_call_a`) already makes atom `i` a symbol wherever `syms[i]` is set. `measure_symatoms` (`SYMATOMS_SLOTS` gaining
   `list`) writes `*` for a slot where, beside today's probes, a name at each atom of `SEND_LISTS`' short list fits
   (`list x 2 3`, `list 1 x 3`, `list 1 2 x`, `list x y z`; `x y 2`, `x 1 y`, `x y z` for `anything`), `outshape_fits`
   taking the set of names a probe gave, and `0` where only atom 0 does. A reader of format 17 refuses `*` as a
   malformed entry: a line holding one is format 18 (`FORMAT_MAX` 18, the generator's `desc_text`).

   *The arms: names as constants.* `QExtArm` (`control/queue.rs`) gains `syms: Vec<Option<String>>`, as
   `QStmt::ExtCall` has: empty for an arm of floats (every arm built today, so every plan and its IR stay as they are),
   else one entry per atom, `Some(name)` at an atom that is that constant name; `nfloats` stays the hook's `argc`, a
   name's slot bound to no local. The arm's message is the one a message box of those atoms sends (`shape_message`
   with names: `list 1 foo` the atoms `1 foo`, a list led by a name keeping `list`), `QExtArm::takes` and `walk_ext`
   match the names, and `ExtHost` answers a call's messages with their names (`call_msg`: outlet, selector, atoms; its
   default from `call_sel` with none). `ext_out_fn` (`lower/queue_gen/ext.rs`): an arm with `syms` tests a non-null
   `syms` and per atom a null entry at a float, and at a name the entry's bytes against the constant's up to its NUL
   (the selector's inline `xo.sel` compare, per atom, no libc); an arm without keeps today's null test. The call runs
   on `pdlang_ext_call_a` as a shape arm's does: no runtime, header or ABI change. The builders that copy an arm
   (`control/build_queue.rs` three, `bounds.rs`, `qsim.rs`) copy `syms`.

   *`listfunnel`: an `s` atom, one arm per name.* For a shape holding `s` atoms `ext_arms` builds one arm per
   assignment of the box's names to them: its creation symbols and every constant name of every call into it (an
   `anything` call's selector, a symbol atom, `symbol`'s name, the empty one of `[symbol(`), the set
   `intern_box_names` / `intern_call_names` collect for `symbol2any`, so an echo of an earlier call's name is covered
   too. For `[1 foo 3(` the arms are `list:f2` (sending `0 1` and `2 3` on, as today) and `list` of a float and `foo`. A
   `c<name>` atom is that constant; an `n` atom stays `PD_EXT_OUTLET_MADE_REFUSAL`. Each arm holds its own downstream,
   so more than 64 arms on one outlet of a call is refused naming the box with a new `PD_EXT_ECHO_REFUSAL`: ``a message
   into a C external that sends the names it was given on, for which an outlet would need more than 64 arms, is not
   lowered in libpd / pdlang mode``.

   *`break`: an `echoparts` line, format 19.* `echoparts <outlet>...`: each message the class sends from that outlet on
   a method call is a part of the message the call got, written as atoms with its selector first (`float 5`, `list 1 2
   -b 3`, `symbol -x`, `bang`, as `pd_typedmess` and Pd's defaults hand the method its selector), a part a run of them
   that starts at the selector or a symbol atom and ends before a symbol atom or at the end, sent with its first atom as
   the selector. The generator writes it only for a class its manifest lists under `echoparts <class>`
   (`MANIFEST_CLASS_KEYS`), that class's `outprobes` lines read as for `outshapes`: `measure_echoparts` sends the
   `sends` sequence, the method probes and the `outprobes` messages on each creation vector, each call between two
   marks (as `measure_symatoms` does), with the driver's `-t`, and writes an outlet where every message out of it is a
   part of its call's message (types and values: a float's `%.9g`, a name's text); a message that is no part is a note
   naming it, and no line is written. The outlet's token stays (`c:list1`), and for a listed class `symatoms_fits`
   takes a part as fitting and `measure_symatoms` adds the forms Pd's defaults send its `anything` method (`bang`,
   `list 1 2 3`, `list x 1`), so `break` measures `symatoms symbol=0 anything=*`. The compiler reads the line into
   `ExtClass::echoparts` (`KEYS` `("echoparts", 19)`, `FORMAT_MAX` 19; an outlet past the class's, given twice or with
   an `outshapes` entry too is refused naming the key); the generator's `LATER_KEYS` gains `echoparts` 19.

   *`break`'s input: Pd's defaults.* `resolve_floats` refuses a bang or a list of two or more atoms into a class with an
   `anything` method and no `bang` / `list` one. For a class whose `symatoms` admits `anything=0` (and each name of the
   list), `resolve_in` calls slot 4 with `bang` or `list` as atom 0 and the list's atoms after it, which the runtime's
   `call_index` hands the method (`call_any`), as `pd_defaultbang` / `pd_defaultlist` do; a float and a one-atom list
   keep their `float` / `symbol` calls. A class without the line keeps the refusal (`selector`).

   *`break`'s arms: the parts.* On a method call of a box with an `echoparts` outlet, `ext_arms` builds one arm per
   distinct part of that call's message (k symbol atoms past the selector give at most (k+1)(k+2)/2: ten for `-a 1 2
   -b x 3 -c`), its selector the part's first atom (`QExtSel::Const`), its atoms the part's (floats bound, names in
   `syms`), its message the part as a message box sends it (`-b x 3`, `symbol x 2`, `list 1 2`, a bang for `bang`). The
   arms are a superset (`[break -]` sends three of the ten): a part the class does not send costs code, never a
   message, and a message no arm matches takes today's drop post (`ext-outlet-shape`), which the `echoparts`
   measurement keeps to the parts. A float call (method 1) keeps today's token arm, so `pel_c_break` (floats into
   `[break]`) and every module that builds today stay byte for byte. More than 64 arms (ten symbol atoms give 66), or
   a part of more than 64 atoms (the hook's buffer, `PDLANG_EXT_OUTLET_MAX`, clips it), is `PD_EXT_ECHO_REFUSAL`.

   *Downstream.* An arm's message is constant but for its floats (the arm's locals), so the queue's `emit` hands it to
   what takes that message from a message box (`print` and `route` measured above; `t a`, `sel` with symbol cases, the
   `list` objects, `s`, a message box's `$k`, another C external through `resolve_in`), each refusing what it refuses
   of a message box; no run-time id is made, so no `QUEUE_SYMID_REFUSAL` is reached.

   *Names refused at build time.* None by their text: a part's selector spelling `bang`, `float`, `symbol` or `list`
   is a constant selector, which the queue sends as `pd_typedmess` does (`symbol x 2` above), unlike `symbol2any`'s
   run-time selector, so `echo_name_admitted` stays `symbol2any`'s (its `echo` is an `(s)` shape's). Refused: a
   run-time symbol into either box (the queue's own check, as `p384c_onebang_refused_runsym`), `PD_EXT_ECHO_REFUSAL`
   above, and what 2.12 refuses (neither class has a proxy inlet).

   *Build steps*, each one task, A before B (B's arms are A's):

   A. *`listfunnel`: names past atom 0 and `s` atoms as constants.* Files (each grepped at this tree):
   `tests/tools/ext_descgen.py` (`outshape_runs` and `measure_outshapes`' given names: the `anything` slot under `x`,
   renamed; `SYMATOMS_SLOTS`, `symatoms_probes`, `measure_symatoms`: `list` and the `*` probes; `outshape_fits`: a set of
   names; `desc_text`: format 18 for `=*`) and `tests/tools/test_ext_descgen.py` (a fixture as `listfunnel` measuring `list=*
   anything=*` and `0=list:f2,list:f1+s1`; `synsb`'s and `synecho`'s lines as now); `crates/pdlang-control/src/control/
   ext.rs` (`parse_symatoms`: `*`; `FORMAT_MAX` 18) and `ext_tests.rs` (`a_newer_format_is_refused_before_any_key_check`
   at 19, "reads (18)"); `control/queue.rs` (`QExtArm::syms`, `takes`, `walk_ext`, `ExtHost::call_msg`);
   `control/ext_q.rs` (`ext_arms`: the names' arms, `shape_message` with names, `PD_EXT_ECHO_REFUSAL`) and
   `ext_q_tests.rs`; `control/build_queue.rs`, `bounds.rs`, `qsim.rs` (`syms` copied);
   `crates/pdlang-codegen/src/lower/queue_gen/ext.rs` (`ext_out_fn`: the per-atom tests) and its `ext_tests.rs`;
   `crates/pdlang-driver/src/driver/extpath_tests.rs` (`a_used_descriptor_of_a_newer_format_is_refused_naming_both_formats`
   at 19, "reads (18)"); docs/STATUS.md, docs/OBJECTS.md, `ci/cyclone.pin`. In pdlang-cyclone: `manifest.txt`
   (`outshapes listfunnel`, `symatoms listfunnel`), `descriptors/listfunnel.desc` (format 18, `symatoms symbol=0 list=*
   anything=*`, `outshapes 0=list:f2,list:f1+s1`), its rows (`tests/pd/`, `tests/suite/cases/cyclone.mk` by
   `scripts/gen_suite.py`) and `docs/EXTERNALS.md`'s `listfunnel` sentence. Rows (`p386` free in pdlang-cyclone's
   `tests/`): `p386a_listfunnel_mix` (`1 foo 3`), `p386b_listfunnel_any` (`foo 1 2`, `symbol bar`, `5`, a bang, the empty
   list, `list a 7`), `p386c_listfunnel_off` (`listfunnel 10`, `1 2`, `offset 3`, `a b`, `4.5`), `p386d_listfunnel_route`
   (`1 foo 3` through `route 0 1 2`) and `p386e_listfunnel_float` (floats only, built today), exact and line-exact vs
   libpd running cyclone's C in both pd modes, the first also linked with the library (`-extlib`); refused:
   `p386f_listfunnel_refused_runsym` (a `makefilename` name through `symbol $1`: the queue's own text) and
   `p386g_listfunnel_refused_names` (a list of 64 distinct names: 65 arms, `PD_EXT_ECHO_REFUSAL`). Tests that pin
   today's refusals: of `git grep -n 'a message into a C external other than'` (the `loop~` row of `tests/cases/xmeth.mk`,
   `pfxavg~`'s in `lower/unit/ext.rs`, pdlang-else's `pel_v_refused_changed` and `pel_v_refused_selector_main`) none
   is of a class with a `symatoms` line, so none moves; `symatoms_admit_a_constant_name_into_the_symbol_and_anything_slots`
   (`ext_q_tests.rs`) keeps its `anything=0` refusals. *Definition of Done:* the rows pass (the refused ones naming
   the text); `bash ci/gate.sh cyclone-ext` at the moved pin, no other descriptor of either library moved (each
   library's `make check-descriptors`); the pd-mode irdiffs `differing-outside-new=0` with the new rows `tag=new`,
   hvcc mode `differing=0`; unit tests: `*`'s parse and format, a name arm's IR (the per-atom tests, no search), a
   float-only call's IR unchanged, the reference machine's `list 1 foo`.

   **Step 3 A built for `listfunnel`.** As designed, with these changes. *The names:* an outlet's name arms are built
   from the box's creation symbols and the names of the call being lowered (its `anything` selector, its symbol atoms,
   `symbol`'s name), not every call's: `listfunnel` holds no name, so what one call sends on is that call's atoms, and
   another call's name would only add arms that never match. *The probes:* `measure_symatoms` probes the `list` slot and
   the `*` forms (`list 1 x 3`, `list 1 2 x`, `list x y z`; an `anything` message with `y` at atom 1 and 2, and two
   names) only for a class with an `outshapes` manifest line: `onebang`, whose methods bang, would measure `list=*
   anything=*` too and its descriptor move. A slot that fits at atom 0 and not past it is still written `=0`, with a
   note naming the probe. `outshape_sets` sends an `anything` probe under a selector the class has no method for, so
   its name is the probe's and measures as `s`, not `c<name>`. *The parse:* `*` is atoms 0 to 255
   (`SYMATOMS_ALL_ATOMS`, the hook's `EXT_CALL_MAX_FLOATS`), and a `=*` entry in a descriptor below format 18 is refused
   naming the key. *The reference machine:* `ExtHost::call_msg` returns each message's names per atom (`ExtMsg`); its
   default is `call_sel`'s messages with no names, and `walk_ext` uses it when an arm has a selector. *The IR:* the
   selector's inline compare is one helper, `bytes_eq` (`lower/queue_gen/ext.rs`), which both the selector and each name
   atom use, the selector keeping its value names (`xo.sel`, ...), so a module without a name arm is byte for byte as
   before. pdlang-cyclone's manifest makes `listfunnel` a `control` class.

   Measured. The generator gives `listfunnel.desc` `format 18`, `symatoms symbol=0 list=* anything=*` and `outshapes
   0=list:f2,list:f1+s1` (it gave `format 16`, `symbol=0 anything=0` and a third shape `list:f1+canything`, the
   `anything` probe's own selector), its only descriptor change in either library (pdlang-cyclone's `make
   check-descriptors`, 72 descriptors, and pdlang-else's, 267, at the new generator); `test_ext_descgen.py`'s `synfun`
   (a class as `listfunnel`) gives the same two lines, and with no `outshapes` line no slot. `p386a_listfunnel_mix` (`0
   1`, `1 foo`, `2 3`), `p386b_listfunnel_any` (`0 foo`, `1 1`, `2 2`, `0 bar`, `0 5`, `0 a`, `1 7`),
   `p386c_listfunnel_off` (`10 1`, `11 2`, `3 a`, `4 b`, `3 4.5`), `p386d_listfunnel_route` (`r0: 1`, `r1: foo`, `r2:
   3`) and `p386e_listfunnel_float` are exact and line-exact vs libpd running cyclone's C in both pd modes,
   `p386a_listfunnel_mix` also linked with the library; `p386f_listfunnel_refused_runsym` is refused with the queue's
   run-time symbol text and `p386g_listfunnel_refused_names` with `PD_EXT_ECHO_REFUSAL` (`cyclone-ext`: 1,556 rows,
   3,086 checks; 1,539 and 3,056 before). Unit tests: `*`'s parse and format (`ext_tests.rs`), the reference machine's
   `1 foo 3`, `list a 7`, the 64-arm bound and an arm taking a message by its names (`ext_q_tests.rs`), a name arm's IR
   (one compare per atom, no search, no libc) and a float-only call's IR (`queue_gen/ext_tests.rs`), the generator's
   `*` probes and format (`test_ext_descgen.py`). The release irdiffs vs the base, default rows, are `differing=0` in
   hvcc, libpd and pdlang mode (4,817, 6,345 and 6,305 comparisons).

   B. *`break`: the `echoparts` line and Pd's defaults.* Files: `tests/tools/ext_descgen.py` (`echoparts`,
   `measure_echoparts`, `MANIFEST_CLASS_KEYS`, `outprobes` read for it, `symatoms_fits` taking a part, the default-form
   probes, `LATER_KEYS` 19) and `tests/tools/test_ext_descgen.py` (a fixture as `break` written `echoparts 0`, one sending a
   part under another selector: no line); `control/ext.rs` (`KEYS`, `FORMAT_MAX` 19, `ExtClass::echoparts`) and
   `ext_tests.rs` (the newer-format test at 20); `control/ext_q.rs` (`resolve_floats` / `resolve_in`: a bang and a list
   into slot 4; `ext_arms`: the parts' arms) and `ext_q_tests.rs`; `driver/extpath_tests.rs` (at 20); docs/STATUS.md,
   docs/OBJECTS.md, `ci/else.pin`. In pdlang-else: `manifest.txt` (`echoparts break`, `symatoms break`, `break`'s vectors
   `-;x;xy`, `outprobes break y 1 x 2 xa 3 b;x;1 x;x x` and `outprobes break list 1 2 x 3;x 3`: the cuts at a one- and a
   two-byte prefix, a list's empty first part), `descriptors/break.desc` (regenerated: format 19, `symatoms symbol=0
   anything=*`, `echoparts 0`), `scripts/gen_suite.py` (the refused rows' `tests/suite/deviations.tsv` entries), its rows
   and `docs/INVENTORY.md`. Rows (`pel_brk_` free): `pel_brk_a` (`-a 1 2 -b x 3 -c`), `pel_brk_first` (`foo 1 -b 2`, `foo
   -b`, `1 2 -b 3`, `list -b 3`, `-a -b -c`, `-a`), `pel_brk_slot` (`symbol -x`, `symbol foo`, `5`, a bang, `[symbol(`),
   `pel_brk_none` (`[break]`), `pel_brk_kw` (`[break s]`, `[break --]`) and `pel_brk_dollar` (`[5(` into `[$1 -b 2(`),
   exact and line-exact vs libpd running ELSE's C in both pd modes, the first also `-extlib`; refused:
   `pel_brk_refused_runsym` (the queue's own text) and `pel_brk_refused_parts` (ten symbol atoms past the selector: 66
   arms, `PD_EXT_ECHO_REFUSAL`); `pel_c_break` passes unchanged. Tests that pin today's refusals: none of the grep's
   (above) moves, the routes holding only for a class admitting `anything=0`. *Definition of Done:* the rows pass;
   `bash ci/gate.sh else-ext` at the moved pin, no other descriptor moved; the pd-mode irdiffs
   `differing-outside-new=0`, the new rows `tag=new` and `pel_c_break` not differing, hvcc mode `differing=0`; unit
   tests: `echoparts`' parse and format, the ten part arms of `-a 1 2 -b x 3 -c` (by IR), the two routes, a float call's
   IR unchanged.

   **Step 3 B built for `break`.** As designed, with these changes. *The outlet's token:* given the vectors `x` and
   `xy`, `break`'s outlet would no longer measure `c:list1` but `c:anything`, for `[break x]` sends the bare selector
   `x` for `symbol x`, a message of no atom. The token of an `echoparts` outlet is read for a float call alone, whose
   one part is that float, so `list_outlets` keeps it `c:list1` for an outlet of the line. *The outlets:* each outlet
   is measured by itself; one that sends a message that is no part is left out of the line, with the note naming the
   message, and with none left no line is written. *One line or the other:* a class a manifest lists under both
   `outshapes` and `echoparts` is refused by the generator, beside the reader's refusal of an outlet in both lines.
   *The routes:* `default_any_call` (`control/ext_q.rs`) holds them all, behind the class admitting a name at atom 0 of
   its `anything` slot and having no `list` method: a bang goes under `bang` only where there is no `bang` method; the
   empty list to the bang method where there is one, else under `list`; a list of one name to the `symbol` method where
   there is one (`pd_defaultlist`'s order), else under `list`; a longer list under `list`, each name at an atom the slot
   admits. A class with an echoed selector (`symbol2any`'s `(s)`) does not take them: its names go through
   `echo_name_admitted`. *The arms:* parts that differ only in their floats are one arm, which binds them, so the 64 are
   distinct parts; an arm of floats alone holds no `syms`. A message through a proxy inlet, which is no method of the
   box's class, keeps the token's arm. `control/queue.rs`, `build_queue.rs`, `bounds.rs`, `qsim.rs` and
   `lower/queue_gen/ext.rs` are as A left them: a part's arm is a selector and names, which they take already.

   Measured. The generator gives `break.desc` `format 19`, `outlets c:list1` as before, `symatoms symbol=0 anything=*`
   and `echoparts 0`, the only descriptor of either library to change (`make check-descriptors`: pdlang-else's 267,
   pdlang-cyclone's 72). `pel_brk_a` (`-a 1 2`, `-b x 3`, `-c`), `pel_brk_first`, `pel_brk_slot`, `pel_brk_none`,
   `pel_brk_kw` and `pel_brk_dollar` (`5`, `-b 2`) are exact and line-exact vs libpd running ELSE's C in both pd modes,
   `pel_brk_a` also linked with the library, for wasm32 and thumbv7em too; `pel_brk_refused_runsym` is refused with the
   queue's run-time symbol text and `pel_brk_refused_parts` (66 arms) with `PD_EXT_ECHO_REFUSAL`; `pel_c_break` passes
   unchanged (`else-ext`: 1,381 rows, 2,566 checks; 1,362 and 2,532 before; `cyclone-ext` at its pin: 1,556 and 3,086,
   as before). Unit tests: `echoparts`' parse, format and refusals (`ext_tests.rs`); the parts the reference machine
   sends, the routes, a class without the line refused as before, 55 arms built and 66 refused, a part of 64 atoms
   built and one of 65 refused (`ext_q_tests.rs`); the ten arms' IR, a float call's as without the line
   (`queue_gen/ext_tests.rs`); the generator's line for a class as `break`, none for one that sends its parts under
   another selector (`test_ext_descgen.py`). The release irdiffs vs the base, default rows, are `differing=0` in hvcc,
   libpd and pdlang mode (4,817, 6,353 and 6,313 comparisons). Step 3 is built; steps 4 and 5 are left.

   What stays refused after both: a run-time symbol into either class (the run-time symbol pool, DESIGN-symbols.md S6),
   a call needing more than 64 arms on an outlet, and one of the census's other echo classes, `routetype`; `changed`,
   `robin` and `router` are built ("Echo classes built" below), and so are `delace`, `unmerge`, `slice` and
   `listspread`'s symbols ("Dealing classes built") and `routeall` ("`routeall` built").
4. *The clock and perform forms: `limit`.* `pdlang_ext_clock_fire_a` and `pdlang_ext_perform_a` in
   `externals/extrt/extrt.c`, `ext_clock_targets` (`control/ext_q.rs`) and the clock call in `lower/queue_gen/ext.rs`,
   `header.rs`, docs/STATE-ABI.md.
5. *The pointer slots: `hot`, `routetype`.* `class_addpointer` (a slot no compiled call reaches) and `outlet_pointer`
   (a drop with the shape post) in `externals/extrt/extrt.c`, then the generator's run and pdlang-else's manifest;
   their echoes ride on step 3.

   **Messages stored and sent later (`hot`, `limit`).** *Pd, measured* (Pd 0.56-5 f009fd8d with ELSE ea4610c, both pd
   modes): each inlet of `hot` keeps the last message it got (a fresh one holds the float 0), and a message into any
   inlet, a bang too (which is not kept), sends every slot's message, right to left: `foo 4` into the left inlet prints
   `r: 0`, `l: foo 4`, a later `7 8` into the right `r: 7 8`, `l: foo 4`. `set foo 1` keeps `foo 1` and sends nothing;
   `set` alone empties the slot, which then sends nothing. `limit 100` sends a message at once when it is open, keeps
   the last one that comes while it is closed (`5 6`, `foo 4`, `bar`, a bang) and sends it from its clock. So what a
   call or a clock sends is no part of the message that call got, as step 3's echoes are, but some earlier message into
   the box: a finite set, known at build time, when every source of those messages is.

   *The descriptor: a `stored` line, format 20.* `stored <when> <map> [bang] [set] [zero]`: `<when>` is `call` (any
   method call sends what the slots hold: `hot`) or `clock` (a method call sends its own message or nothing, the clocks
   what the slot holds: `limit`); `<map>` is `*=*` (each outlet sends what the inlet of its number keeps) or
   `<outlet>=<inlet>` entries joined by `,`; `bang`: a bang is kept and sent like any message (without it a bang is not
   kept); `set`: `set` keeps the message after it and sends nothing of its own; `zero`: a fresh slot sends the float 0.
   `hot` is `stored call *=* set zero`, `limit` `stored clock 0=0 bang`. The generator measures it for a class its
   manifest lists under `stored <class>` and writes no line, with a note, when a probe disagrees.

   *The arms.* For an outlet of the line a `call` call and a clock have one arm per distinct message (the selector, and
   each atom a float or a constant name) the inlet can get, each sending that message on as a message box does (step 3's
   constant selectors and names); a call of a `clock` class has the arm of its own message alone. When every one is a
   float or a list of floats, the arms match by count on the float hook, as an outlet token's do. The set is found by
   running the queue's own dispatch once over the whole graph, on state that is put back after: from the loadbangs, the
   receives a host can send to (their float lists and the bang), the signal objects' outlets and the clocks of the other
   externals, each message a box sends is delivered to what it is wired to until no box gets a new one, every float a
   run-time value. So a box that lowers at all takes part, with no table of what each class sends.

   *What is refused.* The set is checked, not trusted: a message that reaches such a box while code is generated and is
   not in its set is refused by name (`PD_EXT_STORED_REFUSAL`), so a message the run missed is never stored and later
   dropped or sent as another. Also refused, as before: a run-time symbol into the box, more than 64 distinct messages
   on an outlet or one of more than 64 atoms (`PD_EXT_ECHO_REFUSAL`), and a feedback path into the box. A pointer has no
   source in a patch pdlang builds: `class_addpointer` files no slot and `outlet_pointer` is dropped with the shape post.

   **Step 5 built for `hot`.** As designed, with this change to the runtime: `hot`'s constructor makes its proxies
   before its own object, so `pd_new` takes an object of a class with no constructor from the heap wherever it comes,
   and the first of a class with one from the object pool, which the box's `size` counts (it took the first object of
   any class). No other descriptor of either library moves. `hot`'s says `heap_ctor const 4352`, `letvalues arg0=<3`
   with a `letshapes` row for each of 3 to 8 slots, `symatoms list=* anything=* set=*` and the `stored` line. The walk
   (`QSim::kept_messages`, `control/ext_q.rs`) needs one hook in the sim: while it runs, `QSim::emit` records a message
   instead of delivering it (`qsim.rs`). pdlang-else's rows `pel_hot_f`, `_mix`, `_run`, `_set`, `_bang`, `_kinds` (four
   slots, every form of `set`, names) and `_src` (messages from `route`, `pack`, `list`, `spigot`, a send and a `;`
   message) are exact and line-exact vs libpd running ELSE's C in both pd modes, `pel_hot_mix` also linked with the
   library, for wasm32 and thumbv7em too. `pel_hot_refused_made` is refused with `PD_EXT_STORED_REFUSAL`: a name made
   from a number (`tone$1`), even one a constant message gives, since the walk takes every float as a run-time value.

   **Step 4 built for `limit`.** `pdlang_ext_clock_fire_a` fires a clock on the atom hook when an arm of it has a
   selector; a clock whose messages are floats and float lists alone keeps `pdlang_ext_clock_fire_f`. The rows
   `pel_lim_f`, `_mix`, `_run` and `_kinds` (names, lists, `set 5`, its time changed) are exact and line-exact in both
   pd modes, and `pel_c_limit` and `pel_hp_limit_quiet` pass unchanged. `limit 100 1`, whose second outlet sends the
   messages it ignores, stays refused for its lets (`variadic table`): its two outlets would each need an entry of the
   `stored` map of that shape alone, which the line, one for the class, does not give.

   Both steps: `else-ext` has 1,408 rows and 2,618 checks (1,381 and 2,566 before), `cyclone-ext` at its pin 1,556 and
   3,086, as before. Unit tests: the line's parse, format and refusals (`ext_tests.rs`); each inlet's arms and what the
   reference machine sends, a message outside the set refused, a class without the line as before, 64 messages built
   and 65 refused, the union on `limit`'s clock alone (`ext_q_tests.rs`); the arms' IR, a float-only box's as without
   the line (`queue_gen/ext_tests.rs`); the clock entry in the header (`driver/tests.rs`); the generator's line for
   three synthetic classes (`test_ext_descgen.py`); a pointer method, a proxy made first and the clock's atom hook
   (`externals/test_extrt_callsel.c`). The release irdiffs vs the base, default rows, are `differing=0` in hvcc, libpd
   and pdlang mode (4,817, 6,371 and 6,331 comparisons).

   What is left of the two steps: `pdlang_ext_perform_a` (no class of either library keeps a message and sends it from
   `perform`), and `routetype`, which the generator now describes, by a count of its creation words, but does not
   describe right: each word makes an outlet of one type (`f`, `b`, `s`, `l`, `a`), which sends the messages of that
   type alone, and the last outlet the rest. Its descriptor would need a line that maps a creation word to its outlet's
   kind and to the method whose message that outlet echoes, and arms that echo the call's own message on that outlet.

   **Echo classes built (`robin`, `router`, `changed`).** *Pd, measured* (Pd 0.56-5 f009fd8d with ELSE ea4610c, both pd
   modes). None of the three has a `float`, `symbol` or `list` method, so Pd's defaults (`src/m_class.c`) hand their
   `anything` method every message: `5` as `float 5`, `symbol a` as itself, and a list through `pd_defaultlist`, which
   gives a one-atom list to a `float` or `symbol` method and, with none, leaves it `list 5`; a bang goes to a `bang`
   method (`changed`), else to `anything` under `bang`. `router` and `changed` send that message on as they got it,
   `list 5` as `list 5`; `robin` sends a list of one atom or none as the float, the symbol or the bang it stands for.
   `robin` sends each message from its next outlet, `router` from the one its right inlet names. `changed` sends a
   message that differs from the last from its left outlet and one like it from its right (a float `5` and `list 5`
   differ), a bang the last message from the left one; its right inlet keeps a message, a bang and the empty list too,
   and sends nothing; a fresh box holds the message its creation atoms spell (`[changed foo 1]`: `foo 1`, `[changed 5]`:
   `float 5`, `[changed 1 2]`: `list 1 2`, `[changed]`: the empty selector).

   *The rule: `echoparts` for whole messages and every outlet, format 21.* `echoparts <outlet>...|* [whole]`. `whole`:
   each message out of the line's outlets is the call's message whole, or for a list of one atom or none the message
   that stands for, so an outlet has one arm, or two, per call where parts need one for each run of atoms, and a
   message of many names builds. `*`: every outlet of every box, those of the `letshapes` rows with it (`robin 6`), for
   which a list of indices has no form. The generator writes `whole` when every message it measured is whole, and `*`
   for a class with rows when it saw each outlet of the class and of each row send and send only that; else no line, and
   a note. The probes of an outlet's messages are the `sends` sequence, each method's probes, the forms Pd's defaults
   make and, so that `robin` reaches every outlet, as many floats as the box has outlets, each probe twice in a row so
   that `changed` reaches its second. A row's `sends` still leaves out an outlet the `sends` sequence does not end on
   (`robin 6`'s 2 and 3); nothing reads those counts for an arm, and `robin 6` is exact on all six.

   *The input.* `default_any_call` (`control/ext_q.rs`) calls slot 4 with `float`, `symbol` or `list` as atom 0 for a
   class with no method for the message, where its `symatoms` admits a name there; a class without the line keeps
   `PD_EXT_MSG_REFUSAL`. A box's `list 5` out of an arm stays a list to the box after it, as a message box's does: a
   `changed` after another tells it from `5`.

   *`changed`: `stored bang <map> [args]`, format 21.* `<when>` is `bang`: a bang into the first inlet, not kept, sends
   from each outlet of the map the last message kept, whichever inlet got it (`0=0,0=1`: the map gives an outlet each of
   its inlets); any other message into the first inlet is kept and sent itself or not at all; one into another inlet is
   kept and sends nothing. `args`: a fresh box keeps its creation atoms' message. It is for a class with a `bang` method
   and no `list` one, and it stands beside an `echoparts` line for the outlets that send only the call's own message:
   `changed` is `echoparts 1 whole`, `stored bang 0=0,0=1 args`. So a bang has one arm per distinct message either inlet
   can have kept (the walk of `stored`, which a message sent on from an `echoparts` outlet now crosses), another
   message into the left inlet the arm of itself on each outlet, and one into the right inlet none. The generator writes
   the line when that model gives every message of its probes, each into each inlet twice and before a bang, on a fresh
   instance of each creation vector.

   *What is refused.* A run-time symbol into any of the three, a message of more than 64 atoms, and for `changed` what
   `stored` refuses: more than 64 distinct messages for a bang, a source whose messages are not all known at build
   time, a feedback path into the box. `routetype` and `selector`'s main inlet stay refused, each for want of its own
   line: `selector` sends a message by its atom's value.

   Rows: `pel_rob_*` (8), `pel_rou_*` (5) and `pel_chg_*` (9), exact and line-exact vs libpd running ELSE's C in both pd
   modes, `pel_rob_mix` and `pel_chg_mix` also linked with the library, for wasm32 and thumbv7em too;
   `pel_rob_refused_runsym` is refused. `pel_c_robin`, `pel_c_router` and `pel_c_changed` (a `metro`'s counter),
   `pel_v_changed` and `pel_v_chg_out1` are exact too. No other descriptor of either library moves. Unit tests: the
   lines' parse, formats and refusals (`ext_tests.rs`); the routes, the arms of a row's outlets, a bang's arms, a fresh
   box's, one box after another, and a class without the lines as before (`ext_q_tests.rs`); the generator's lines for
   four synthetic classes, two of which get none (`test_ext_descgen.py`). `else-ext` has 1,464 rows and 2,732 checks
   (1,408 and 2,618 before), `cyclone-ext` at its pin 1,556 and 3,086, as before; the release irdiffs vs the base,
   default rows, are `differing=0` in hvcc, libpd and pdlang mode (4,817, 6,501 and 6,461 comparisons).

   **Dealing classes built (`delace`, `unmerge`, `slice`, `listspread`).** *Pd, measured* (Pd 0.56-5 f009fd8d with
   ELSE ea4610c, both pd modes). `delace` has a `list` method alone. A list `1 foo 3 bar` into it sends `list foo bar`
   from outlet 1, then `1 3` from outlet 0; one atom leaves as a list of one, which a `changed` after it tells from the
   atom. `foo 1` posts `delace: no method for 'foo'` and sends nothing. `unmerge 2 2` cuts that list in `3 bar`, then
   `1 foo`; its `anything` method is its `list` with the selector as atom 0 (`foo 1 2` is the list `foo 1 2`).
   `listspread 3` sends an atom an outlet from the last down, `symbol bar`, `3`, `symbol foo`. A name as its first atom posts
   `[listspread]: 1st list element cannot be a symbol` and sends nothing. `slice` has a `list` method alone: `slice 2`
   sends `foo 3 bar` as `bar` from outlet 1, then `foo 3` from outlet 0, `slice -2` cuts two atoms from the end, and a
   name alone leaves from the outlet the sign of the count picks. `symbol a` into any of the four is the list `a`
   (`pd_defaultsymbol`, `src/m_class.c`), and a bang the empty list, which sends nothing from `delace`, `unmerge` and
   `slice`.

   *The rule: `symatoms` beside `listsends`, format 22.* `delace`, `unmerge` and `slice` have a `listsends` rule that
   says which atom of the call each atom sent is (`deal`, `groups`, `split`: `ListKind::names_atoms`).
   Beside such a rule `symatoms list=*` says that an atom may be a name and leaves where the rule puts it, and
   `anything=*` that the `anything` method is that rule's list with the selector first; no line lists an outlet's names.
   The line needs a format since a reader of format 21 would take it, build the call's arms for floats alone and drop
   each message with a name. The generator (`measure_symatoms`) writes a slot when each message of
   `symatoms_dealt_probes` (one to nine atoms, a name first, in the middle, last and at every atom, no two atoms alike)
   sends what the rule gives, atom for atom and in order, on an instance of each creation vector and of each `letshapes`
   row, and after a float into the rule's inlet. `listspread` needs no new form: its `outshapes` gets `symbol:s1` on
   each outlet from the manifest's `outprobes` lists of names, and its `list` slot is `*` (format 18), a probe that posts
   and sends nothing being allowed for a class with an `outshapes` line: the compiled call runs the class's C, which
   posts the same.

   *The arms.* A call with names has, per message of the rule, an arm under `list` with each name at its atom
   (`named_list_arms`, `control/ext_q.rs`); a message of one atom has a second under `float` or `symbol`, as a class may
   send either. A call with no name keeps its arms, so its IR does not move. The empty list into a class of such a rule
   has no arm; before, a bang into `delace` or `unmerge` was refused for its `c:anything` outlet. `unmerge` copies an
   `anything` message (`msgheap anything count * 16 + 96 peak`), so a box's heap counts the atoms of a call whose
   arguments are run-time values too, for every rule that reads their count alone.

   *A word no method takes.* For a class with no method for a word and no `anything` method, Pd's `class_new` default
   posts `<class>: no method for 'foo'` and calls nothing, whatever atoms follow it. The compiler gives that post for
   `foo 1 a` as for `foo 1` (`resolve_in`, `control/ext_q.rs`), for every C external, with or without a `symatoms`
   line. It is for a word alone: a `list`, `float`, `symbol`, `bang` or `pointer` message with a name in it that the
   class has no method for keeps `PD_EXT_MSG_REFUSAL`, since Pd hands it on by its defaults and posts another text
   (`list a 1` into a class with a `bang` method alone: `no method for 'symbol'`).

   *What is refused.* A run-time symbol into any of the four. A list of two or more atoms into `unmerge` or `slice` with
   its size or count inlet fed: the outlet of each atom is then known only at run time.

   Rows: `pel_del_*` (5), `pel_unm_*` (6) and `pel_lsp_sym`, `_bad`, `_one` and `_run`, exact and line-exact vs libpd
   running ELSE's C in both pd modes, `pel_del_mix`, `pel_unm_mix` and `pel_lsp_sym` also linked with the library, for
   wasm32 and thumbv7em too; `pel_del_refused_runsym` is refused. No other descriptor of either library moves. Unit
   tests: the format and its refusal (`ext_tests.rs`); the arms of the three rules, the one-atom, `symbol`, `anything`
   and empty forms, a fed count, `listspread`'s arms, the heap of a run-time atom, and the classes without the line
   refused as before (`ext_q_tests.rs`); the arms' IR, a float list's as without the line (`queue_gen/ext_tests.rs`);
   the generator's lines for two synthetic classes, and none for two that send a name as the float 0
   (`test_ext_descgen.py`). `else-ext` has 1,505 rows and 2,812 checks (1,464 and 2,732 before), `cyclone-ext` at its
   pin 1,556 and 3,086, as before; the release irdiffs vs the base, default rows, are `differing=0` in hvcc, libpd and
   pdlang mode (4,817, 6,577 and 6,537 comparisons).

   `slice` and the post have rows of their own: `pel_sl_mix` (also linked with the library), `pel_sl_names_neg`,
   `pel_sl_names_zero`, `pel_sl_one`, `pel_sl_run`, `pel_sl_chain`, `pel_sl_rin_sym` and `pel_sl_post`, and
   `pel_del_word`, `pel_lsp_word` and `pel_ceil_word` for the word in three other classes.

   **`routeall` built.** *Pd, measured* (the same Pd and ELSE, both pd modes). `routeall` has a `list` and an `anything`
   method, one outlet per creation atom (one, for the float 0, with none) and a last one for what matches none. It
   sends each message whole from one outlet: the first whose creation atom is the message's atom at the index of its
   right inlet (0 at first; for an `anything` message atom 0 is the selector). `routeall foo` sends `foo 1 bar 2` as it
   is, and `list foo 1` as that list; `routeall 1` sends `1 a 2` as `list 1 a 2`. A creation atom `list`, `symbol` or
   `bang` takes the messages of that kind, and `float` each list that begins with a float (`atom_getsymbol` of a float
   is `float`). A float reaches the `list` method as a list of one (`pd_defaultfloat`) and leaves so, as `list 60`,
   which a `changed` after it tells from the atom; a name alone leaves as `symbol a` and the empty list as a bang.

   *The rule: `echoparts <every outlet> whole` beside `listsends list=one:...`, format 23.* `routeall` keeps its
   `listsends` rule (one message of L atoms from one of the outlets), and `echoparts 0 1 whole` says that the message is
   the call's own. Which outlet sends is the class's C at run time; every outlet has the arms, as for `robin`, so no line
   says how the creation atoms pick one. A call whose atoms are two floats or more takes the rule's arms, so its IR does
   not move; every other call takes `echo_whole`'s: a message with names one arm on each outlet, a message of one atom
   or none the `list` it reaches the class as and what that list stands for. `whole` had that `list` form already
   (`router` sends it), so the line needs no mark for it; the generator did not look for it from a class with a `list`
   method, whose bang, float and symbol are lists by Pd's defaults (`message_forms`). Beside a rule of the `list` method
   the line is of every outlet and `whole`, or the generator refuses the class and the compiler the descriptor: the rule
   gives a list no names, and an outlet left out would have no arm for them. The line needs a format since a reader of
   format 22 would refuse the names its `symatoms list=* anything=*` admits and send a list of one atom on as the atom.
   A creation atom that is a name builds by the descriptor's row of the vector `x`; a word no row spells has that row's
   lets, as one float has the row of `1`.

   *What is refused.* A run-time symbol, as for the others.

   *Two to five creation atoms.* The `variadic table` has a row of each count with parts (1.4), every atom `*`, and
   `echoparts * whole` counts the row's outlets, so each outlet has the arms above. Which atom picks an outlet stays the
   C's. Rows `p392t_rta_2` to `_5`, `_mix` and `_index` of pdlang-else, exact and line-exact in both pd modes.

   Rows: `pel_rta_mix` (also linked with the library), `pel_rta_one`, `pel_rta_types`, `pel_rta_index`, `pel_rta_run`
   and `pel_rta_chain`, exact and line-exact vs libpd running ELSE's C in both pd modes, and `pel_rta_refused_runsym`.
   Unit tests: the line beside a rule, its format and its refusals (`ext_tests.rs`); the arms of each form, a float
   list's as without the lines, a word no method takes (`ext_q_tests.rs`); the names compared on both outlets, a float
   list's IR as without the lines (`queue_gen/ext_tests.rs`); the generator's lines for a synthetic class, and its
   refusal of one that sends another selector from an outlet (`test_ext_descgen.py`). With `slice`'s rows and the
   post's, `else-ext` has 1,547 rows and 2,894 checks (1,505 and 2,812 before), `cyclone-ext` at its pin 1,556 and
   3,086, as before; of the two libraries' descriptors only `slice`'s and `routeall`'s move. The release irdiffs vs the
   base, default rows, are `differing=0` in hvcc, libpd and pdlang mode (4,817, 6,695 and 6,655 comparisons).

## 3. Deviations and constraints

**Deviation rows** (`docs/DESIGN-compat.md`; `PDLANG_DEVIATIONS`, `crates/pdlang-front/src/compat.rs`, gates those that are pdlang-mode only):

1. **Host messages at the tick start** in a patch with a signal external (a unit): the existing `sample-clock` row's
   "Block units" sentence applies unchanged (libpd mode does this anyway). A patch whose externals have **no signal let**
   (`choice`) has no unit, no cut, and keeps sample-accurate delivery.
2. `ext-heap-cap`: a message-time allocation beyond `heap_msg` is dropped with one post; Pd's allocation never fails
   (the ELSE classes whose messages grow their heap, and how their cap is to be set: 1.1b).
3. `ext-outlet-shape`: an emission of a shape the descriptor did not declare is dropped with one post.
4. `ext-perform-out`: a message an external emits from `perform` is delivered at the tick end `A`, right after the
   unit's perform, before the tick's later signal objects; Pd runs it wherever the box falls in the DSP order. Only a
   downstream no signal computation reads is built (2.7), so the two orders give the same output.
5. `ext-no-reentry`: a feedback path from an external's outlet to its own inlet through control objects is refused at compile time
   (Pd recurses to its stack limit).
6. `ext-post`: `post` / `pd_error` text goes to the print hook as a console line; compared by value like every console post.

**What a patch with an external cannot do.** Use it in `-fcompat=hvcc`; create or load an external at run time; use a class the
selection rule refuses (GUI, files, threads, named state, proxy inlets, wall clock); send a run-time symbol or a list
of run-time length into a method (`QUEUE_SYMID_REFUSAL`, `qsim.rs:1238`);
put a signal external in a `switch~` or reblocked canvas (refused by name until the region unit exists); feed it a multichannel
signal (pdlang's signals are mono: one channel); run two ctxs of the patch concurrently on two threads (the externals runtime's current-ctx
pointer); expect the external's `getbytes` to fail; expect `post` ordering relative to `[print]` beyond the queue's own order;
supply an external of its own (arbitrary externals remain out of scope: a descriptor the generator wrote and the project
committed is the only entry).

**Constraints inherited:** one host-allocated ctx, no internal allocation, caps where Pd is unbounded; `n % 64 == 0` per
`pdlang_process` call for a patch with a signal external until the staging queue lands; DSP-loop check and `delread~`-pair refusal
(`lower/delay/unit_pairs.rs`) apply to external units; no fast-math in pdlang's output (the external's C is compiled without it).

## 4. The prototype

### 4.1 What was built and what it showed

`proto/shim.c` (270 lines, 235 of code) + `proto/descgen.c` (34 lines) implement the externals runtime of 1.4 for five real sources, compiled
unmodified against Pd's own `m_pd.h` with the host `cc`. Each class's `setup` and constructor ran and the descriptor printed;
real libpd (harness `pd_classes.c` + the cyclone setups) created the same objects and the lets matched in every one of the
five (`proto_desc_out.txt` vs `proto_oracle_out.txt`): `avg~` `s`/`c`, `peakamp~` `sc`/`c`, `lrshift~` `s`/`s`, `bob~` `sss`/`s`,
`choice` `c`/`c`. A run mode drove `avg~` (3 ticks of a ramp, then `bang`: 0.815 = the mean absolute value, `proto_run_out.txt`) and
`peakamp~ 10` (10 ticks: `clock_delay` called from `perform`, the clock fired, `outlet_float` 1.13) through `dsp`, `perform`,
a message method and a clock.

**Beyond the census** the five needed: the macro-hidden functions (`class_doaddfloat` behind `class_addfloat`,
`class_domainsignalin` behind `CLASS_MAINSIGNALIN`, the casting wrappers `class_addbang` etc. which a definition must `#undef`),
the data symbols (`s_float`, `s_signal`, `pd_compatibilitylevel`), and two behaviours the census cannot show, each of which cost
a failed run: `gensym("signal")` must be the same pointer as `&s_signal` (without it `lrshift~`'s outlet and `avg~`'s main inlet read as
control), and `dsp_add`'s chain keeps the routine as `w[0]` with the arguments after it (`perform` reads `w[1]`). A class
creation call that takes a typed float needs a typed call (the prototype covers none / one / two float arguments; the runtime proper
ports Pd's marshalling). The runtime stayed within 270 lines for five classes.

### 4.2 Not shown

`outlet_*` into a downstream (the prototype prints the call), the ctx-resident tables, `setjmp` frames, `pd_typedmess`
marshalling beyond floats, `inlet_new` with a destination other than the owner (the proxy pattern, refused), and anything on the
device. The `bob~` SER of 1.6 is host `cc` against host `cc`, not against libpd.

## 5. Build plan

A class with a descriptor (built in, `externals/descriptors/`, or loaded from `--ext-path`, 2.10) whose kind the lowering
builds is a lowered external (`is_lowered_external`, `crates/pdlang-control/src/control/classes.rs`); its rows vs libpd
with the real external loaded are the compliance suite's `tests/cases/externals.mk`, and an externals library's rows
are its leg's suite family (`cyclone-ext`, `else-ext`).

## 6. Escalations

The design's open questions are in section 7.

## 7. Questions, unknowns and defects found

- **U1** The production runtime's size (estimate 900-1200 lines) and the real cost of the `pd_typedmess` port.
- **U2** Whether the `ExtCall` arm survives every analysis that reads pass 0 of `bq_passes` (1.2).
- **U3** The `-ffast-math` margin against the image's own `libpd.a` build of `bob~` and `choice`: only the host-gcc `bob~` run is measured (inf).
- **U4** How `post` / `pd_error` text reaches the trace in pdlang (the print hook's label and atom form): the leg compares console posts by value, so the form is free; line-exact is open.
- **U5** Whether any external reads the `CLASS_MAINSIGNALIN` field in `perform` (2.4).
- **U6** OWL: the block size a pdlang patch is called with, the device time of any external, the flash cost of newlib's libm and soft-double (the unit design's U2, still open).
- **U7** The 7 unmapped cyclone names, and the admitted classes the generator may still fail to describe (a variadic with no fitting size rule, a perform-time allocation).
- **U8** `sigmund~`-class heap rules (arguments a 4096-point window): the first variadic-size class, not among the five of 1.7.
- **U9** `proxy inlets`: an `inlet_new` to an object the instance owns forwards its messages (2.2, 2.3, 2.6); one to an object it does not own is still refused.
- **U10** Pd's order between `loadbang` and an object's `dsp` method when a patch opens with DSP already on (2.4).
- **U11** Whether `pdlang_ext_*` calls from a unit body need the object's `--symbol-prefix`; the callback table makes the externals runtime -> pdlang direction prefix-free, the pdlang -> runtime names are prefixed by the build script (`externals/build.sh`).
- **D1 (defect in the inventory)** `libinv` counts `lrshift~`, `bob~`, `choice`, `loop~`, `sigmund~`, `bonk~`, `fiddle~`, `pique` as vanilla (`vanilla-0.56-5.tsv:251-260` "refused: unsupported object class"), though they are externals shipped in `extra/`: the three Pd-extra classes of 1.7 are therefore already "known" and refused today by name, not unknown.
- **D2 (defect in the suite's native build)** `tests/tools/render.sh` compiles a row's classes with libc's allocator while
  `getbytes` is the runtime's, so a class that `realloc`s or `free`s a `getbytes` block (ELSE's `limit` given a list of more
  than 32 atoms while closed) aborts the row's native build (`realloc(): invalid pointer`), and a class's `malloc` growth never
  meets its heap's cap there (1.1b): only the `-extlib` rows build a class as a target does.