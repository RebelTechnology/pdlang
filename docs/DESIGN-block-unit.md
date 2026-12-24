# DESIGN — The block unit: one internal boundary for FFT objects and reblocked canvases in libpd / pdlang mode (spike)

Scope: hvcc mode is out of scope (hvcc has no FFT class,
`docs/HVCC-SCOPE.md`). Third-party externals are a non-goal here: section 2.6 only keeps the signal-edge part of the
seam open for a unit whose body is code pdlang did not emit (`docs/PROPOSAL-EXTERNALS.md` reuses it later).

**Sources and how every number was made.** pdlang files are as the tree stood when this design was written; Pd files are cited as
`src/<file>.c` of Pd 0.56-5 (`f009fd8d`, `sh tests/tools/pd_src.sh`). Every cited line was opened. Measured with the
spike's census and probe scripts: `census.py`, `census_summary.py`,
`census_classes.py` (Python, no network), `fft/fftprobe.c` + `fft/build_fftprobe.sh` (C driver linked against the image's
`/opt/libpd/lib/libpd.a`), `fft/armsize.sh` (arm-none-eabi-gcc 13, `-mcpu=cortex-m4 -mfpu=fpv4-sp-d16`), `latency/`
(`pd_render_driver` against libpd), `refusals/` (pdlang's debug build). Unknowns are listed in section 7.

## 1. Census (measured)

`census.py` parses `#N canvas` / `#X restore` nesting and `#X obj` lines of every `*.pd` under a root; the canvas of a box is
the innermost open canvas; each row lists the chain of enclosing canvases with the `block~` / `switch~` each holds
(arguments: block size, overlap, upsample). Raw rows: `else_all.txt`, `plib_all.txt`, `fm_all.txt`; totals:
`else_summary.txt`.

| Library | `.pd` files scanned | FFT-class boxes |
|---|---|---|
| ELSE `ea4610c` (ELSE's upstream checkout, porres/pd-else) | 1592 | 127 boxes in 51 files |
| OWL PatchLibrary (`$PDLANG_PLIB_SRC`) | 120 | **0** |
| FascinationMachine (`$PDLANG_FM_SRC`) | 30 | **0** |

Of ELSE's 127: `rfft~` 81, `rifft~` 44, `fft~` 2, `ifft~` 0, `framp~` 0.

| ELSE part | boxes | files | classes |
|---|---|---|---|
| `Abstractions/` without Merda (the 2026-11-12 inventory) | **13** | 5 | `rfft~` 9, `rifft~` 4: reproduced exactly |
| `Abstractions/Merda/` | 6 | 1 (`brane.m~`) | `rfft~` 4, `rifft~` 2 |
| `Documentation/Help-files/` | 4 | 2 (`car2pol~-help`, `pol2car~-help`) | `rfft~` 2, `rifft~` 2 |
| `Documentation/Live-Electronics-Tutorial/` | 104 | 43 | `fft~` 2, `rfft~` 66, `rifft~` 36 |
| all | 127 | 51 | |

With Merda: 19 boxes in 6 abstractions; with Merda and the documentation: 127 in 51 files.

The 13 recorded abstraction boxes (the parent of an abstraction is whoever instantiates it, unknown from the file; the
tutorial patches that do are named in `else_all.txt`):

| Abstraction | Boxes | Depth | Canvas with the box | Enclosing `block~` / `switch~` | Block length source |
|---|---|---|---|---|---|
| `Extra/pvoc~.pd` | `rfft~` x2, `rifft~` | 0 | root | `block~ 2048 4` (root) | static |
| `Audio/pvoc.freeze~.pd` | `rfft~` x2, `rifft~` | 1 | `pd pvoc-freeze` | `switch~ 2048 4` (same canvas) | static |
| `Audio/spectrograph~.pd` | `rfft~` | 2 | `pd fft` inside `pd guts` | `block~ 1024` in `pd guts`; `pd fft` holds none and inherits it | static |
| `Audio/morph~.pd` | `rfft~` x2, `rifft~` | 0 | root | `block~` (no argument) + `set $1 4` from `r $0-size` (a loadbang `2048` and an `inlet`) | run time |
| `Audio/pvoc.live~.pd` | `rfft~` x2, `rifft~` | 1 | `pd pvoc` | `block~` (no argument) + `set $1 4` from `r $0-block` | run time |

Every one of the 13 sits in a canvas with a `block~` / `switch~`, and every one of those reblocks (overlap 4, a block length
above 64): **0 of 13 sit at the default 64-point block.** Merda's 6 sit in `pd PVoc-root` / `pd PVoc-harm` canvases with
`block~` (no argument, 6 of 6). Of the documentation's 104 tutorial boxes the innermost enclosing block is `block~ 4096` 13,
`block~ 2048 4` 15, `block~ 1024 4` 17, `block~ 512 4` 4, `block~ 128` 3, `block~ 32768 2` 2, `switch~ 32768` 1, a
no-argument `block~` 46 (not inspected for a `set`), a no-argument `switch~` 3 (does not reblock). The only boxes at the
default 64-point block are the 4 help-file boxes (`Help-files/car2pol~-help.pd`, `pol2car~-help.pd`: `rfft~`, `rifft~`).

**Which comes first: the reblocked canvas is the boundary the recorded use needs first; the FFT unit is the easy part on
top of it.** No recorded library box (OWL, FascinationMachine: none at all; ELSE's 13) is usable at the default block.
But the unit machinery (section 2) is the smaller of the two mechanisms and the reblocked canvas is built from it, so the
build order (section 6) is: the cut, then the FFT classes at the 64-point tick (they close the five `not lowered` rows of
`crates/pdlang-front/data/vanilla-0.56-5.tsv`, lines 196-200, and need no reblocking), then the reblocked canvas.

Two measured facts bound the payoff of the recorded boxes:
- A reblock length set at run time by `set` (morph~, pvoc.live~: 6 of the 13) is not lowerable as such: Pd's `block_set`
  suspends and resumes DSP (`src/d_ugen.c:176`, `:219`), rebuilding the graph and clearing the reblock buffers
  (`src/g_io.c:267`, `:563`). Only a load-time constant `set` (a message chain that is constant before DSP starts) can fold into
  the canvas's static length; a `set` reachable at run time is refused by name (as `lower/switch.rs:43` does today).
- FFT boxes are not the only missing class in those abstractions: `census_classes.py` (`else_classes.txt`) finds in the five
  files, besides the FFT boxes, `expr~` / `expr` (pvoc.freeze~, pvoc.live~, pvoc~), `lrshift~` (three of them), `bang~`
  (pvoc.live~), `makefilename` (pvoc~), `namecanvas` (spectrograph~), and ELSE helper abstractions (`else/hann~`,
  `else/mag~`, `else/car2pol~`, ...) whose own contents were not censused. Lowering the FFT classes and the reblocked canvas
  therefore does not by itself lower one ELSE abstraction (the verdicts are from the single-box forms table, so a box that is
  only refused as a lone top-level `inlet~` / `outlet~` is not counted).

## 2. The cut

### 2.1 What the lowering has today

- One fused loop. `emit_block_loop` (`crates/pdlang-codegen/src/lower/abi.rs:121`) emits `i.check` / `i.body` / `i.inc` /
  `i.end` (`:145-148`), called by the ctx ABI's `pdlang_process` (`emit_ctx_process`, `abi.rs:1949`, the call at `:2389`) and by
  the render ABI's block loop. Its inputs are the roots of a [`SampleGraph`] (`abi.rs:15`): `sig_l` / `sig_r` (the `dac~`
  channels), the delay inputs, the one-sample `var_inputs`, the 64-sample ring writers `blk_inputs`, the signal -> control
  inputs, the message-driven table writers.
- Evaluation is demand-driven per sample: `eval_node` (`lower/eval.rs:25`) lowers a `Signal` tree
  (`lower/signal.rs:239`) with a per-sample memo (`cache`, `abi.rs:376`), so a stateful node (an `osc~`, a filter) advances once
  per sample however many consumers it has. No signal edge has storage; a `Signal` is a scalar for the current sample.
- Edges that already cross a sample or a tick: the one-sample vars (`abi.rs:1406`), the delay rings (`lower/delay.rs`), and in
  the pd modes the 64-word previous-block rings. `bgm_blk_rings` (`lower/build.rs:3159`) allocates one zeroed `srblk<I>_buf`
  of 64 words per writer plus one `srblk_tick` cell (`build.rs:3239-3243`); the sample start loads `ring[tick]` into the memo
  (`abi.rs:842-872`: `cache.insert(key, ring[tick])`, the keys from `SendRecvPlan::seeded_reads`, `lower/sendrecv.rs:614`);
  the sample end stores each writer's input at `ring[tick]` and advances the tick (`abi.rs:1416-1442`). `SendRecvPlan` is at
  `lower/plans.rs:99` (`blocks` `:109`, `tab_rings` `:113`). The `tabreceive~` / `tabsend~` window uses the same tick cell
  (`TABRECV_TICK_KEY`, `lower/eval/tabsig.rs:3818`).
- Tick structure: `PD_BLOCK = 64` (`abi.rs:61`). `BlkKind` (`abi.rs:75`) / `block_loop_kind` (`abi.rs:93`) pick an outer loop over
  Pd's ticks with an inner run of up to 64 samples (`blk.hdr`, `abi.rs:232-348`; the inner counter `blk.jend`, `:351`). In libpd
  mode every delivery is at a tick start; in pdlang mode the header delivers at every run start and
  `emit_pdlang_host_run` (`lower/queue_init.rs:3251`, called `abi.rs:343`) ends a run at the sample where a host message is
  due. A patch with neither a queue nor a static schedule has no tick loop at all, one loop over `n`.
- The only canvas-scoped signal construct is the non-reblocking `switch~`: `lower_switches` (`lower/switch.rs:190`) wraps the
  canvas's `outlet~` signals in `Signal::Gate` (`lower/signal.rs:582`, `eval.rs:1059`).

### 2.2 The mechanism: taps and levels

A **unit** is a node class whose body is a block-rate function over vectors, not a per-sample expression. `fft~` family
(section 6) and the reblocked canvas (2.4) are units; so is, later, a call into code pdlang did not emit (2.6). A unit has
**input edges** (signal inlets it reads, whole vector) and **output ports**.

1. **Level.** For every node, `level(n)` is the largest number of units on any signal path from a source to `n`
   (a source has level 0; a unit's output port has the level of its deepest input plus 1). The unit graph is acyclic by
   construction (section 3). A patch without a unit has the single level 0.
2. **Segment.** Segment `k` is the per-sample loop over the nodes the units of level `k` read (their input roots), evaluated
   for the 64 samples of one tick with `emit_block_loop` itself, called once per segment with its own `SampleGraph` whose
   roots are that segment's: the unit input roots (new `SampleGraph::unit_feeds`, stored `in_buf[e][tick]`, like
   `blk_inputs`' ring write at `abi.rs:1416-1442`) and, in the last segment, the sinks (`dac~`, `s~`, writers, signal ->
   control). A new `Signal::UnitOut(node, port)` is a leaf: its lowering loads `out_buf[port][tick]` (the same load as the
   ring read at `abi.rs:857-865`).
3. **Tap.** A node evaluated in segment `k` whose value a later segment also needs (a fan-out from before the unit to after
   it: an `osc~` that feeds both an `fft~` and the `dac~`) is evaluated once, in the earlier segment, and its value stored in a
   64-float tap buffer `tap[node][tick]`; the later segment seeds its memo from the tap at the sample start
   (`cache.insert(key, tap[tick])`, exactly the `srblk` seeding at `abi.rs:866-872`). This keeps the one-advance-per-sample rule
   of 2.1 across segments. The resolver computes the tap set from the `Signal` trees' memo keys (`lower/memo.rs`
   `MemoKey`: a node's own output, or a family of its own for a value a lowering adds).
4. **Unit call.** Between segment `k` and segment `k + 1`, the emitter inlines a call of the unit's body over the 64-sample
   tick (`fft_body(ctx, in_bufs, out_bufs)`), at the tick boundary only.
5. **Driver.** For a patch with units, `emit_ctx_process` emits
   `for tick in 0..n/64 { for k in 0..=Lmax { segment_k(64 samples); unit_calls(level k) } }`, with `block_base = 64 * tick`.
   The first segment's header does the tick's message delivery and loads the message-written cells (what `blk.hdr` does
   today); later segments skip delivery and reuse the loaded values, so each segment sees the cells of the tick start. The
   sample clock (`ctl.now`) and the tick cells (`srblk_tick`, `pdvd_tick`) advance in the **last** segment only; earlier
   segments read the tick's sample index from the loop counter. Signal -> control kernels, `print`, `env~` and the other
   sinks run in the last segment, so their timestamps are the sample's own.

**A patch with no unit emits today's IR byte for byte:** the segment list has length 1, `emit_ctx_process` calls
`emit_block_loop` exactly as at `abi.rs:2389` with the unchanged `SampleGraph` (the new fields are empty), no unit slot is
allocated, no function is exported that was not. This is the gate of the first build task (irdiff 0 differing rows, section 6).

**Ordering inside one tick.** Moving the producers of a tick ahead of its consumers changes the per-sample interleave of a
state pair that both touch. The pairs are the existing ones; the rule is to let `pd_dsp_order` decide (`lower/delay.rs:608`,
`pd_canvas_sort` `:527`, `pd_writer_first` `:315`) with the unit classes added to its signal-only set (`pd_order_src`,
`delay.rs:574`) and to refuse by name any pair Pd orders within a tick across a segment boundary except those whose
semantics do not depend on the within-tick order: a previous-block `r~` / `catch~` read (`ReadKind::Block`, a 64-ring), and a
`delread~` whose delay is at least a tick (the `delwrite~` / `delread~` rule below).

**`delread~` and the tick (settled, U1).** `src/d_delay.c` (Pd 0.56-5, f009fd8d) fixes the delay a `delread~` has from the
DSP sort: `sigdelread_dsp` (`:284-285`) sets `x_zerodel` to 0 when the `delwrite~` was put on the chain earlier in the same
sort (`delwriter->x_sortno == ugen_getsortno()`) and to the block size otherwise, and `sigdelread_float` (`:243-247`) turns
the delay `R = (int)(0.5 + sr_ms * ms)` into `delsamps = R + n - x_zerodel`, clamped to `[n, c_n]` (`n` the block, 64).
`sigdelread_perform` (`:251-270`) reads `delsamps` behind the write phase, which already includes this tick's samples when the
writer ran first. So the lag behind the `delwrite~` input is `clamp(R, 0, c_n - 64)` for a reader sorted after its writer,
which can be below a tick, and `clamp(R, 64, c_n)` for a reader sorted before it, which never is. The probe (`osc~ 440 ->
delwrite~ d 100`, `osc~ -> dac~` left, `delread~ d <ms> -> dac~` right; the `delread~` created first, so Pd sorts the writer
first, or created last, so the reader first; 12 patches, one per cell) measures the lag of the right channel behind the left
bit for bit in libpd's own render (`tests/tools/plibpd.py --rows`, 48 kHz, 64-frame blocks; `-fcompat=libpd` and
`-fcompat=pdlang` render the same bits in every cell, `inf` dB):

| `delread~ d <ms>` (samples at 48 kHz) | writer sorted first: lag | reader sorted first: lag |
|---|---|---|
| 0 (0) | **0** | 64 |
| 0.5 (24) | **24** | 64 |
| 1 (48) | **48** | 64 |
| 1.3333333 (64) | 64 | 64 |
| 2 (96) | 96 | 96 |

A delay below a tick is therefore clamped to one tick only when the reader is sorted first; a reader sorted after its writer
has any lag from 0, and at a lag `d < 64` the sample it reads at frame `i` of a tick is the writer's input at frame `i - d`,
which is in the same tick for every `i >= d`.

**What the cut keeps and what it refuses.** A cut tick runs every delay read in segment 0 and writes a line in the last
segment unless the plan writes it in segment 0 (below), so a read of a line written last sees the previous ticks only. That
equals Pd's read exactly when the read reaches
no further forward than the last tick: a reader sorted first (lag `>= 64`) and any delay of at least a tick (the reader's
samples were all written before this tick starts). The pair the cut changes is a `delread~` that Pd sorts after its
`delwrite~` with a lag below a tick: the cut writes its line in segment 0, before the read, when the `delwrite~`'s input
reads no unit output ("Past the `*~`: a same-tick `delread~` beside the unit", section 6, and "A line written in segment
0" below); otherwise `bgm_units` refuses it (`lower/delay/unit_pairs.rs`), in
`-fcompat=libpd` and `-fcompat=pdlang`, naming the `delread~` and `delwrite~` nodes, the delay and the first unit
(`delread~ (node 0) reads delwrite~ (node 3) in the same tick: Pd runs the writer first, and the delay of 1 ms is 8 samples
at 8000 Hz, below one tick (64 samples); the block unit ... (node 2) cuts the tick ...`). The lag in samples grows with the
sample rate, which `pdlang_init` gives at run time, so the pair is judged at 8000 Hz, the lowest rate a delay is judged at
(`UNIT_PAIR_SR_FLOOR_HZ`): a delay of 8 ms or more is a tick at every rate. A `delwrite~` line shorter than a tick clamps the
lag below a tick (`c_n - 64`), so it is judged the same way (written in segment 0, or refused). Legal, built and bit-equal
to the same patch without the unit: a reader
Pd sorts before its writer at any delay (so a feedback loop through `delwrite~ d 100` / `delread~ d 2.6666667`, 128 samples,
as in `unit_inside_a_delay_feedback_renders_the_same`), a reader after its writer with a delay of at least a tick, and one
below a tick whose line segment 0 writes. A reader the graph never reaches is not checked. A refused pair's text ends with
why its line stays in the last segment ("its `delwrite~` reads the block unit ... (node N), so pdlang writes the line in the
tick's last segment"). The tests are `lower/delay/unit_pairs_tests.rs`.

**`vd~` in a cut tick.** A `vd~` reads at a run-time delay, so its pair is judged by where the cut evaluates it, not by its
delay. Pd's `sigvd_perform` (`src/d_delay.c` at f009fd8d) reads its interpolation point `b` `m = idel - fn + zerodel` samples
behind the sample its input arrives at and `a` one sample newer, with `idel >= fn + 1` (`delsamps >= 1.00001`), so
`m >= 1 + zerodel`: `zerodel` is 0 for a `vd~` Pd sorts after its `delwrite~` and the block length `N` for one sorted before
it. A `vd~` the last segment evaluates (its signal reaches no unit) runs beside its writer's store in that segment's
per-sample body, exactly as on a patch without a unit: built in either order. A `vd~` an earlier segment evaluates (its
signal reaches a unit) on a line written in the last segment reads before any of the tick's writes, with the write head
still at the tick's start, so its ring index adds the sample's place in the tick (`PdVdInst::ahead`, `pd_vd_ir`; the tick
index there comes from the loop counter): this equals Pd's read when every sample it can reach was written before the
tick, `m >= 65`, which holds for a `vd~` Pd sorts before its writer at block 64 (`m >= 65`) and fails for one sorted after
(`m >= 1`) or in a canvas below a tick (`m >= N + 1`): a **same-tick** `vd~`.

**A line written in segment 0.** A same-tick `vd~` needs its line's write beside its read. `unit::plan_lines` (called by
`lower/build.rs` `bgm_units`) writes a line in segment 0 when one of its same-tick `vd~`s is evaluated there, its
`delwrite~`'s input reads no unit output (segment 0 runs before every unit), and every `vd~` of the line stays in segment 0
once that input is a root there: the plan is rebuilt with the line's input among segment 0's roots (`build_plan`'s
`lines`) and out of the last segment's sinks, and `UnitPlan::del_first` marks the line. Moving a line can bring another
line's `vd~` into segment 0, so the walk repeats until no line moves; a line whose `vd~` the rebuilt plan evaluates in a
later segment goes back to the last. In `lower/abi.rs`'s delay block (`writes_here`) a flagged line's `write_table` runs in
the first segment, in Pd's per-sample order against its readers (both orders, and its input among that segment's roots);
`unit::early_vds` leaves its `vd~`s un-`ahead`, so they read as on a patch without a unit. A `delread~` of the line is
loaded in the first segment anyway. hvcc mode has no pd-mode `vd~` and keeps its refusals. What stays refused, by a text
that names why the line is written last (`unit::LastWrite`): "`` `vd~ d` (node 1) reads its delay line in the same tick:
Pd runs its `delwrite~` first, so it reads from 1 sample back, and its signal reaches the block unit ... (node 2), which a
cut tick runs before its line's writes: its `delwrite~` reads the block unit ... (node 4), so pdlang writes the line in the
tick's last segment; that read is not modelled ``"; "... its `vd~` (node 5) is evaluated in a later segment, so ..."; and,
for a same-tick `vd~` a later segment evaluates (between two units), "... it is evaluated in segment 2 of the tick's 3, and
pdlang writes a delay line before the last segment only in the first ...". A `vd~` inside a canvas below a tick whose
signal reaches a unit is refused by name in either order (`unit::early_vds`; BT5b4d builds both orders when it reaches
none). Tests: `lower/unit/vdline_tests.rs` (the lifted
shapes against the same patch without the unit and against Pd's read: `sig~ 0.5` at 48 kHz is 24 samples, read exactly;
`sig~ 0` reads `1` back with the writer first, `N + 1` back first in a `block~ N` canvas) and `sigctl_tests.rs`; gated
rows p337 (`tests/cases/blockunit.mk`).

The earlier segment need not be a unit's input. A `tabwrite~` Pd runs before every reader of its table is recorded in
segment 0 (so the readers, in a unit or the last segment, see the tick's writes), and its input is evaluated there: a
`vd~` in that input is an early `vd~` too, and its line is written in segment 0 as above; a refusal names the writer:
"`` ... and its signal reaches the `tabwrite~` (node 1048585) that Pd runs before its table's readers in the block unit
block~ (node 2097174), so a cut tick records that writer in its first segment, before the unit: <why the line is written
last>; that read is not modelled ``" (with no unit: "... before its readers"). This is clickstrings1's path, both pd modes: each
`block~ 1` resonator (`pd reson-a` ... `reson-d`: `inlet~ -> +~ -> delwrite~ $0resa 100`, `vd~ $0resa -> lop~ -> *~` back
into the `+~`, the `vd~` into the `outlet~`) reaches the root mix, which feeds `pd pvoclooprandom`'s `inlet~ ->
tabwrite~ $0-sample` (banged), read by the two `tabread4~ $0-sample` of `pd read-windows` inside `pd pddocpvoc`'s
`block~` unit; Pd sorts that `tabwrite~` before the unit (the `pd pddocpvoc` box is the first object of its canvas).
Built: each resonator's line is written in segment 0 (`sigctl_tests.rs` `a_block_1_vd_into_an_early_table_writer_is_built`;
rows `p337a_pvdtw_region` / `p337b_pvdtw_root`, inf vs libpd in both pd modes).

**clickstrings1 (measured).** It compiles in both pd modes and renders 17.77 dB vs libpd (`ch=20.82/17.77`; it has no
`print`, so its trace is `0/0`). The resonators are not the cause. Diagnostic variants (each rendered by plibpd on both
sides; they change Pd's output, so they locate rather than pin): every `random` a constant and `noise~` a `sig~ 0` gives
inf; the `random`s alone, inf; `noise~` alone, 34.71; the one `random 16` of `pd seq16-d` (the step it sets) a constant 0
or 7..15 gives inf, 1..6 below 25 dB. A step value is read only when the counter (`metro 125`, 8 steps a second) reaches it,
and a nonzero one triggers `pd clix` and the root's `t b f -> line~ -> tabread4~ $0sample2`; within the 1 s render the
counter reaches steps 1..7. Cause 1, fixed: a control float into `vcf~`'s signal inlet 1 was dropped in the pd modes;
it sets that inlet's Pd scalar (`control/desugar.rs` `pd_sigscalar_inlet`, rows p340), and clickstrings1 renders
53.50 dB in both pd modes (`ch=56.54/53.50`).

Cause 2, fixed: the run-time queue sent a `set ...` message into a message box as a trigger, so the box output its
own atoms instead of replacing them with the message's atoms and sending nothing (Pd's `message_set`, `src/g_text.c`).
The queue models `set` for a box of float atoms alone (no `$k`, `,`, `;` or `send`) that a message box starting
with `set` is wired into: a state cell per atom, a `set` of floats stores them, any other message outputs them
(`control/qsim.rs` `pd_msg_set` / `pd_msg_cells`, rows p342 and `tests/cases/mset.mk`; a `set` that changes the box's
count, docs/DESIGN-control-runtime.md section 105; `add*` and a symbol `set` are refused by name).
clickstrings1 renders inf dB in libpd mode (`ch=inf/inf`) and 177.28 dB in pdlang mode (`ch=177.95/177.28`), its
trace `0/0`, and compiles with no refusal in either mode. What it was, measured before the fix
(the static schedule already modelled `set`, `sim.rs` `pd_msg_method`): clickstrings1 feeds two `line~` that way: the root's
`[set $1( -> [0.914062(` and `[set 1 $1( -> [1 343.75(` (the `tabread4~ $0sample2` read position) and `pd clix`'s
`[set 0 $1( -> [0 78.2812(` (the click envelope's decay). Its render is sample-exact up to the counter's first nonzero
step (891.09 ms, tick 668), the first time those boxes are re-filled, and differs from there on. A minimal patch,
`[metro 200] -> [0.25( -> [t b f]`, right outlet `[set $1(` into `[0.9(`, left outlet bangs it into `[sig~]`, renders
-8.30 dB vs libpd (the same with `[delay 100]`, which the static schedule runs, is inf). The Pd-equivalent variant
(each re-filled box -> `[f]` / `[pack]` holding the value on its cold inlet,
`pd clix`'s fed through a `[t b]`) leaves Pd's render and trace byte-identical and takes clickstrings1 to 166.91 dB
(libpd mode) and 166.59 dB (pdlang mode). The `pdref` runner cannot render the row (hvcc fails on it), so the variant
is measured with plibpd on its `--dry-run` copy. The two remaining divergences an earlier note listed (`pd dualdelay1m`
from tick 666, `pd beatdelay1` from tick 0 sample 32) read pd.f32 (one 64-sample tick of L then of R) and the ctx render
(512 frames of L then of R) as interleaved; read as stored, every group is exact before tick 668 and the variant
leaves no divergence above 166 dB.

**Signal -> control objects in a cut tick.** The run-time queue's `env~`, `threshold~` and plain `snapshot~` kernels are sinks
of the last segment: their inputs are roots of that segment (a value an earlier segment computed reaches them through a tap),
and each runs once per sample after the tick's units, at the sample's own time, which the last segment's clock gives. Each
queues its message at the tick's end (Pd's clock, run at the next tick start, `docs/RESEARCH-pd-host-timing.md` rule S) or
stores its cell, as on a patch without a unit, and the first segment of the next tick delivers it, so the messages, their
times and their order (Pd's DSP order, `pd_sigctl_order`) are unchanged. The static schedule's `snapshot~` / `threshold~` (a
patch with no timing class) run on its timed plan, which a cut tick does not carry: refused by name ("a `snapshot~` /
`threshold~` of the static control schedule"); `vsnapshot~` and `print~` keep their own refusals (section 8). A `bang~`'s
clock is one of these last-segment kernels; a region's `bang~` queues only in a tick its region ran (BT5b10). So is the done
test of a queue-driven `tabplay~` whose done outlet is connected (`QueuePlan::tabp_dones`): the player's signal is a sink of
the last segment, which steps it once per sample (memoised with the `dac~` tree that reads it), reads its phase at each
sample's start (after the first segment applied the tick's play commands) and queues the done clock at the sample that reached
the play's end, in `pd_sigctl_order`. A player an earlier segment evaluates (its signal feeds a unit's input, or an early
`tabwrite~`'s) would have stepped through the whole tick before that test: refused by name ("`tabplay~` (node N) has its done
outlet connected and its signal is read before the tick's last segment ..."). A `tabplay~` inside a reblocked canvas is
refused by the control layer's region check. Rows: `tests/cases/tpdunit.mk` (`exact` + `trace`, both pd modes: a loadbang
player into a print beside the unit, a player re-triggered by its own done outlet, a metro-driven player, one whose signal
reaches nothing, each creation order of the unit and the player); unit tests `lower/unit/srunit_tests.rs`.

### 2.3 Whole ticks, the host call and the host-message split

A unit sees the whole tick: the 64 input samples of tick `t` are all needed before any output sample of tick `t` exists, so a
zero-latency unit forces the tick to run as segments A, unit, B. What that means for the two places pdlang splits a tick:

- **Host call sizes.** `pdlang_process(ctx, float *const *out, n)` takes `n` per call (`docs/STATE-ABI.md` "Entry points"; the pd-mode probes are driven with host blocks of
  37, 64 and 480, `docs/DESIGN-pd-ticks.md` section 1), and a segmented tick cannot
  be split by a call boundary without latency. Rule (built, BT6): a patch with a unit processes whole ticks, and a staging in
  the ctx (`unit_stage_*`, `docs/STATE-ABI.md` "Calls of any length") lets a call take any `n`. Without `adc~` the patch
  computes ahead as a buffering libpd host does (`tests/tools/pd_render_driver.c`'s `--host-block` emulation computes the whole
  ticks still needed): a call runs the ticks that cover it, the last one into a 64-frame output staging whose rest (0-63
  frames per channel) the next call hands over first, so the output is the 64-frame host's with no latency for every `n`.
  With `adc~` a tick cannot run ahead of its input: while every call is a multiple of 64 the ticks run straight (no
  latency); from the first call of another `n` on, the input is collected into a 64-frame staging and a tick runs when its
  64 input frames are in, the output 64 frames late. A host message is delivered at the start of the next tick computed
  after the send, which with computing ahead is what the buffering libpd host does.
- **Host messages (pdlang mode).** libpd mode delivers every message at a tick start, which a segmented tick
  matches. Pdlang mode (`docs/DESIGN-pd-ticks.md` "pdlang mode: host messages at their own sample") splits a run at a host
  message's sample (`abi.rs:343`). A split cannot be honoured across segments: a message delivered at sample `m` of segment A
  is visible to the consumers of segment B at samples `< m` too, because B runs after A has finished. What Pd does for a
  message arriving mid-tick is the tick-boundary rule (rule T, `docs/DESIGN-pd-ticks.md` section 1). So in a patch with a unit,
  pdlang mode delivers host messages at the next tick start, as libpd mode does: a deviation row in `docs/DESIGN-compat.md`
  (section 7, question Q1). A unit does
  not run on a "split" tick: the run structure inside a segment is not observable by the unit.

### 2.4 The reblocked canvas is the same mechanism with a different body

Pd's rule (`src/d_ugen.c`): a canvas with a `block~` runs its objects with block length `calcsize` (the first argument; 0 means
the parent's, `:1131`), every `period = calcsize / (B * overlap)` parent ticks or `frequency = B * overlap / calcsize` times a
tick (`:1139-1145`), and reblocks when the canvas is the root, the overlap is not 1, the length is not the parent's, or it
resamples (`:1155-1158`). A reblocking canvas gets `block_prolog` (`:301-321`: skip the block unless `phase == 0`) and
`block_epilog` (`:323-338`: loop `x_count = frequency` times), and each signal `inlet~` / `outlet~` of it a ring:

- inlet: `vinlet_doprolog` (`src/g_io.c:198-218`) appends the parent's `B` samples at `x_write`, shifting the buffer by
  `x_hop = period * B` when full; `vinlet_dspprolog` (`:223-309`) sizes it `max(B, N)` (`:258-270`) and starts `x_write` so that
  the first run sees zeros then the first `B` samples at the end (`:273-277`); the inner `vinlet_perform` (`:145-161`) reads
  `N` samples.
- outlet: `voutlet_perform` (`:457-477`) **adds** (`+=`) the inner block into a ring at `x_write`, wrapping, advancing by
  `x_hop`; `voutlet_doepilog` (`:480-493`) hands `B` samples to the parent per tick and zeroes them after reading
  (`*in = 0`); `voutlet_dspepilog` (`:601-666`) sets `x_write` / `x_read` / `x_hop` from the phase (`:624-641`).

In the unit model: the canvas is one **region unit** whose input edges are its `inlet~`s (segment feeds, 64 samples/tick),
whose output ports are its `outlet~`s, and whose body is: advance the inlet ring by the tick; on the ticks where the phase is
0 (every `period` ticks) run the **inner graph** over `N` samples as its own fused per-sample loop (`emit_block_loop` again,
bs = `N`, its own `SampleGraph`, its objects' state advancing `N` samples), add its outputs into the outlet ring; then emit
the tick's `B` samples. The inner graph is itself segmented (an `rfft~` inside it is a unit of the inner graph with
`N`-point vectors: `fft~` transforms the canvas block, `src/d_fft.c:102-141`, `length = sp[0]->s_length`). A canvas
without its own `block~` inside a reblocked canvas shares the block length of the nearest ancestor that has one: spectrograph~'s
`pd fft` inside `pd guts` (`block~ 1024`).

Measured against libpd (`latency/platency.pd`, `platency.out`, a step through an `inlet~ -> outlet~` canvas, 6 variants):

| Canvas | First non-zero output frame | Steady value |
|---|---|---|
| none (direct) / no `block~` / `block~ 32` | 0 | 1 |
| `block~ 256` | **192 = N - 64** | 1 |
| `block~ 1024 4` | **960 = N - 64** | 4 (overlap-add of four full windows) |
| `block~ 128 4` (hop 32 < 64) | 0 (ramp 1, 0, 3, 4 at 32-frame steps) | 4 |

So a reblocked canvas delays by `N - B` samples (not `N`): the inner block of the first run is computed in the tick that
delivers its last `B` input samples, and the epilog hands out its first `B`. Hop below 64 (`block~ 128 4`, `period 1`,
`frequency 2`) has a distinct, irregular start-up in Pd; it is refused in the first region task, not modelled.
A `switch~ N` that reblocks is the same canvas plus the on / off of `lower/switch.rs` (Pd: prolog and epilog also around a
switched canvas, `src/d_ugen.c:1276-1280`; not measured here).

Built (BT4): the region is one unit body, as sketched, but its inner loop is a plain `eval_node` loop over `N` samples, not
a second `emit_block_loop` (the class set is stateless / self-contained; the segmented inner graph of a canvas with a transform is BT5a's, below). For hop `H = N /
overlap` and `S = N / 64` the ring slots are `t mod S`, a run is due at `t mod (H / 64) == 0`, the window starts at ring word
`(64 (t + 1)) mod N` and the outlet accumulates at `(64 t + s) mod N`; this equals Pd's `x_write` / `x_read` / `x_hop`
arithmetic for phase 0, the case `block_prolog` has at the start of DSP (`u_phase` 0), which the `p280` rows match.

What the region task refuses by name, each mirroring a Pd rule: `N` not a multiple of 64 with an `inlet~` or `outlet~`
(`src/d_ugen.c:1217-1246`: "invalid reblocking ... canvas was not scheduled"); `N < 64` that is not a power of two with overlap 1 (that one is no region: BT5b4d); an overlap not a power of two
(`:193-197`); resampling (upsample / downsample argument; the resampler of `g_io.c:289-298`, `:651-662` is not built); an
offset argument; two `block~` / `switch~` in one canvas (`:1101-1111`, existing refusal `switch.rs:45`); a `set` message
reachable at run time; a root-canvas `block~ N` (the toplevel is always reblocked and sets the tick length of the whole
patch). An FFT in a canvas whose length is not a power of two or is below 4 is Pd's `fft: blocksize (%d) not a power of 2` /
`minimum 4 points` error plus zero output (`src/d_fft.c:111-119`, `:206-214`, `:280-288`); pdlang refuses it at compile time
(the canvas length is static).

### 2.5 Where the block-rate call sits

In `emit_ctx_process` and the render ABI's block loop, as the new driver of 2.2 item 5: the segments are `emit_block_loop`
calls (`abi.rs:121`), the unit calls are inline between them. `emit_block_loop` keeps its signature; `SampleGraph` gains
`unit_feeds` (roots stored into unit input buffers), `tap_stores` / `tap_seeds` (the tap lists), `seg` (header role: first /
middle / last, which decides delivery and the clock advance). Segment order is level order; inside a level, unit calls run in
the order `pd_dsp_order` gives their boxes, which also decides every tie (a unit fed by two lower-level units).

### 2.6 A unit whose body pdlang did not emit

The body of a unit is a function symbol plus its buffer layout: `(symbol, in vector count, out vector count, N, state
bytes)`. The FFT emitters (section 6) and the region emitter are the first two body kinds; a third, an external call, needs only
a new body kind and the ctx slot sizes it asks for. Nothing in 2.2-2.5 names `fft` or `block~`. Designed no further.

## 3. Feedback and latency

- **What refuses a signal cycle today.** Nothing general: a true signal cycle (`osc~ -> +~ -> *~ -> +~` right inlet,
  `refusals/pcycle.pd`) overflows the stack in `render-emit-ctx` in all three modes (exit 134, `refusals/run.out`; a debug
  build). The only cycle checks are the order models': `pd_writer_first` refuses "`<class>` (node N) is in a signal loop:
  Pd does not schedule it (DSP loop)" (`lower/delay.rs:486-492`) when the Pd sort leaves an object unscheduled. Pd's own
  message is `src/d_ugen.c:1311-1313` (`DSP loop detected (some tilde objects weren't scheduled)`, raised when
  `ugen_doit` left an object undone, `:1307-1309`); it also gives the output signals of the loop zeros (`:1316-1329`).
- **The unit's check.** Levels (2.2) need an acyclic unit graph, so the cut pass runs `pd_canvas_sort`'s reachability (the
  Pd sort, `delay.rs:527`) over the resolved graph with the unit boxes as ordinary signal objects and refuses an object left
  unscheduled with the same wording as `delay.rs:486-492`, naming the unit when a unit is one of them. The first build task
  puts this check before the levels, which also removes the stack overflow above for every patch with a unit (a patch without
  one keeps today's behaviour until the same check is made unconditional: see section 7, defect D2).
- **A unit behind a delay or a send / receive is legal**: `delwrite~` / `delread~` (a reader Pd sorts first, or a delay of at
  least a tick) and a previous-block `r~` / `catch~` read are values from an earlier tick (2.2 "Ordering inside one tick"), so
  the loop's tick edge breaks the cycle. A `delread~` Pd sorts after its `delwrite~` with a delay below a tick has its line
  written in segment 0 when the `delwrite~`'s input reads no unit output, and is refused by name otherwise (2.2,
  `lower/delay/unit_pairs.rs`). A same-tick `r~` read whose writer Pd sorts earlier cannot sit across a segment
  boundary: refused by name.
- **Latency.** `fft~` / `ifft~` / `rfft~` / `rifft~` / `framp~` at the root's 64-point block add none: Pd runs them in the same
  tick (`src/d_fft.c:102-141` performs in place on the tick's vectors). A reblocked canvas adds `N - B` (table in 2.4; Pd's
  own rule, the 192 / 960 above). Both are in Pd's DSP order, so a loop through a delay line measures the same latency in
  libpd and in pdlang; the probes of section 4 check it by reading both renders.

## 4. Verification

**The FFT algorithm.** The image's `libpd.a` contains `d_fft.o` and `d_fft_fftsg.o` (`fft/ar.txt`): Ooura's `fftsg`
(`src/d_fft_fftsg.c`), reached through the `mayer_fft` / `mayer_ifft` / `mayer_realfft` / `mayer_realifft` names of Mayer's
API (`d_fft_fftsg.c:181-225`; there is no `d_fft_mayer.c` in this Pd source, so an earlier note naming Mayer's code was wrong
about what runs). It runs in **double**: `FFTFLT` defaults to `double` (`d_fft_fftsg.c:27-29`) and the object holds 882 `mulsd` /
`addsd` lines and no `mulss` / `addss` (`fft/fftsg_libpd.dis`); the twiddles come from `cos` / `sin` at init
(`makewt`, vectorised libmvec symbols `_ZGVbN2v_cos` / `_ZGVbN2v_sin` in the object). Supported sizes: powers of two, at least
4 points (`ooura_init` `:80-123`, `d_fft.c:111` etc.).

**Is >= 90 dB reachable by another kernel? Yes, with 45 dB to spare, and a double kernel is bit-equal.** `fftprobe` compares,
on 6 sizes (64, 128, 512, 1024, 2048, 4096; 1024 / 2048 / 4096 are the censused sizes, 64 the default block) and 4 signals
(noise, a sine between bins, hann * noise, a sine plus 1e-5 noise; 72 rows of `fft/fftprobe.out`), `rfft~`, `rifft~`, `fft~`,
`ifft~` of libpd's kernels against four candidates. SNR as `tests/tools/sweep.py`'s (`10 log10(sum ref^2 / sum err^2)` over the
packed result):

| Candidate | Worst SNR vs libpd's output | Note |
|---|---|---|
| `r2d`: textbook iterative radix-2, **double** internals, twiddles from `cos` / `sin` | **inf (bit-equal) in 72 of 72 rows** | libpd's own output equals the exactly-rounded DFT (libpd vs a long-double naive DFT: inf in every row) |
| `odb`: Ooura `fftsg` compiled here with `FFTFLT=double` | inf in 72 of 72 | the check that the harness reproduces libpd.a |
| `r2f`: textbook radix-2, **float** internals, float twiddles | **136.49 dB** | 135-146 dB over all rows |
| `ofl`: Ooura `fftsg` compiled with `FFTFLT=float` | **135.52 dB** | what Pd's own float option would give |

A double-internal kernel needs none of Ooura's tables or structure to match libpd; "embed the same algorithm" is not needed.
A rare one-ulp flip (a double result within 1e-9 of a float rounding boundary) is possible at the output of a long render, so
the leg's bar is >= 120 dB with inf expected (below), not inf.

**Code size on Cortex-M4F** (`fft/armsize.out`, `-Os`, `-ffunction-sections`; the transitive closure of `cdft` + `rdft`, no
dct / dst / thread code): Ooura float 15.3 KB, Ooura double 31.9 KB (and the soft-double runtime is not counted: Cortex-M4's FPU
is single precision, so a double kernel is software arithmetic there), textbook radix-2 float + double together 0.9 KB
(float 0.4 KB; the twiddles are a constant table: `4 N` bytes in flash for an `N`-point transform, `N` floats of cos and sin
at `N / 2` each). Speed on Cortex-M4 is not measured.

**Modes.** `-fcompat=libpd` takes the double kernel (bit-equal to libpd); `-fcompat=pdlang` the float kernel (>= 135 dB
measured, a row in `docs/DESIGN-compat.md`, the project's "faster kernels virtually indistinguishable from vanilla Pd"), except
in a patch that holds a `framp~`, whose threshold tests a binary32 spectrum flips: that patch takes the double kernel in
pdlang mode too (`-fprecision=single` keeps the float kernel). On
Cortex-M the libpd mode double kernel works (soft double) but is slow; the float kernel is the pedal's. One generic emitter
parameterised by the internal float type produces both.

**The leg.** The vanilla-object rows of the compliance test suite (`tests/cases/vanobj.mk`, the `tests` leg) require every
row inf dB vs libpd (`exact`) with a line-exact trace (`trace`), in both pd modes. The libpd-mode double kernel meets that
today, the pdlang-mode float kernel cannot. So the block-unit rows (`tests/cases/blockunit.mk`) have the bar **`exact`, or
an `snr` bar >= 120 dB with its `tests/deviations.tsv` line, and a line-exact trace** in both modes, the libpd-mode rows
expected at inf; each `snr` bar is the row's measured dB rounded down to 0.01. Probe prefixes must
not repeat an object's name (`AGENTS.md` section 6).

**Latency probes** read both renders at the first non-zero sample and compare (the harness's first non-zero check is
`latency/lat.py`); the reblocked-canvas task adds the 192 / 960 table above as probe rows.

The probes of the first FFT task and of the others are in section 6.

## 5. Layering and ownership

- **Crate.** The cut pass, the segment driver, the unit emitters and the region emitter live in `crates/pdlang-codegen/src/lower/`
  (new `lower/unit.rs`, `lower/unit/fft.rs`, `lower/unit/region.rs`), the one layer that names `inkwell` besides the mid-end
  and the targets (`docs/ARCHITECTURE.md` section 2). The front end and `control` change only in class tables (the FFT classes
  are already known classes: `crates/pdlang-front/src/pdtree.rs:1180`) and, for regions, in nothing: the canvas of every
  flattened node is `index / SUB_BASE` (`crates/pdlang-front/src/pdparse.rs:504`), the canvas tree is `Patch::hv_tree`
  (`pdparse.rs:171`) and the `inlet~` / `outlet~` boundary is kept as the internal `@let` objects
  (`pdparse.rs:687-697`). That the pd-mode path keeps them the way the hvcc S5 flattening does is read from `switch.rs`'s use of
  `hv_tree`, not proven here: the region task's first step checks it (section 7, U5).
- **`tests/tools/check_layers.py` / O1.** The guard scans only the front end and `control` (`FRONT_ROOTS`, `CONTROL_ROOTS`): it
  forbids them `lower`, `inkwell` and (front) `crate::control`. Nothing in this design adds a use there; every step's checks run
  `python3 tests/tools/check_layers.py`.
- **`pub` surface not to widen.** Everything new is `pub(super)` or `pub(in crate::lower)`, as `switch.rs` and `tabsig.rs` do
  (`lower/eval/tabsig.rs:3818`): the crate's public API (`compile.rs`, `lib.rs`) and `Patch` / `ControlPlan` stay as they are.
  No exported symbol was added (BT6 left `pdlang_block_quantum` out: a unit patch takes any `n`).
- **Ctx layout (`docs/DESIGN-memory.md` 2.1 and 6).** `StateAlloc` (`lower/rt.rs:56`; `alloc_words` `:120`, `alloc_block_in`
  `:253`, `finish` `:440`; `BLOCK_MIN_WORDS` = 256 words `:30`) puts a slot of 256 words or more in a block of its own:
  - taps and unit input / output vectors for a 64-point tick (64 words each): hot block (the 1 KB rule), SAMPLE class;
  - an `N`-point frame (`N >= 256`): its own SAMPLE block per vector (one write and one read per sample: `per_sample` 2 for
    a region's rings, 1 for a frame), sorted after the hot and control blocks with the SAMPLE blocks smallest first
    (`DESIGN-memory.md` 3.3), so on OWL the first-fit heap puts the small ones in TCM and the 8 KB+ ones in D1;
  - twiddles and bit-reverse tables: constants (an `internal constant` global like `pdlang_tabsend<I>_seed`, `build.rs:3217-3226`),
    no ctx bytes;
  - transform scratch: one block of `2 * Nmax` words shared by all units of a ctx, CONTROL class (touched once per unit call);
  - the region's per-`inlet~` and per-`outlet~` ring: `max(B, N)` words each (`g_io.c:258-270`), SAMPLE.
  - Names: `unit<K>_in<E>`, `unit<K>_out<P>`, `tap<K>`, `unit_scratch`, `region<K>_in<E>` / `_out<P>` (appear in
    `pdlang_block_info`, `docs/STATE-ABI.md`).
- **Cortex-M4 memory** (single precision, 4 bytes a word; arithmetic from the buffers above, not a build: `rfft~` and `rifft~`
  3 N words each (an `N`-word vector on one side, two on the other), `fft~` / `ifft~` / `framp~` 4 N each, shared scratch 2 N,
  flash twiddles 4 N bytes, region rings 1 N per `inlet~` / `outlet~`):

  | Frame `N` | one `rfft~` + one `rifft~` | + scratch | pvoc-like region (2 `rfft~`, 1 `rifft~`, 2 rings, scratch) | flash twiddles |
  |---|---|---|---|---|
  | 1024 | 24 KB | 32 KB | 52 KB | 4 KB |
  | 2048 | 48 KB | 64 KB | 104 KB | 8 KB |
  | 4096 | 96 KB | 128 KB | 208 KB | 16 KB |

  OWL's heap is ITCM 56K, DTCM 80K, D1 512K, SDRAM 8M (`DESIGN-memory.md` 3.3): no pvoc-like region of these sizes
  fits DTCM; 1024 (52 KB) takes a tenth of D1, 4096 (208 KB) two fifths. Input vectors written in place of the unit's own
  output vectors (Pd's `copy_perform` trick, `src/d_fft.c:122-141`) would save `N` words per unit and is an optimisation, not the baseline (a tap shares the
  producer's value).
- **Files and which steps change them.** Checked with `git grep` on that tree: `lower/rt.rs`, `lower/build.rs`, `lower/abi.rs`,
  `lower/eval.rs`, `lower/eval/tabsig.rs`, `crates/pdlang-driver/src/driver/header.rs`, `docs/STATE-ABI.md` exist; the ctx-ABI tests
  are `lower/tests.rs`, `lower/delay/precision_tests.rs`, `lower/eval/tr4float_tests.rs` and
  `crates/pdlang-driver/src/driver/tests.rs`. A codegen step owns those alone: **BT1** (the cut: `abi.rs`,
  `build.rs`, `rt.rs`, `eval.rs`, `signal.rs`, `STATE-ABI.md`) and **BT4** (the region: the rings) are codegen steps; **BT2** and
  **BT3** add classes through the new `lower/unit/fft.rs` and need, from the shared files, only a line each in
  `lower/resolve.rs` / `delay.rs` (class tables): they can be built alongside any one codegen step; **BT6** touched
  `lower/unit.rs`, `lower/rt.rs`, `lower/abi.rs` and `STATE-ABI.md` (the staging slots) and is a codegen step.

## 6. Build tasks

What the block unit builds, step by step: for each step the Pd rule it implements (Pd 0.56-5's source, `f009fd8d`),
what the code does (file and function; `lower/` is `crates/pdlang-codegen/src/lower/`), what it refuses by name and
where its tests and suite rows are. Everything here is libpd and pdlang mode; hvcc mode keeps its refusals, text and IR
unless a step says otherwise.

**BT0: refuse what is not built.** A `block~` / `switch~` whose arguments do not keep 64 (`lower/eval/tabsig.rs`
`block_args_keep_64`) is refused in the pd modes with a text naming it, in any canvas (`lower/switch.rs`,
`BLOCK_REBLOCK_REFUSAL`; section 7, D1); a true signal cycle exits with a refusal naming a member in all three modes
(section 7, D2).

**BT1: the cut with an identity unit.** The segment driver, the taps, `Signal::UnitOut` and the cycle check of 2.2
(`lower/unit.rs`, `abi.rs`, `build.rs`, `rt.rs`, `eval.rs`, `signal.rs`; the order and the loop check are Pd's sort,
`src/d_ugen.c:1259-1280`, `:1293-1334`, the loop check `:1307-1313`). A patch with no unit lowers to the IR it has without
the machinery. The test-only class `block_unit_copy~` (`#[cfg(test)]`, one input, one output) is the identity unit the
unit tests (`lower/unit/unit_tests.rs`) put between `osc~` and `dac~`: it renders the `osc~` bit for bit, with a fan-out
(one phase advance per sample, the tap), two in series (levels 0, 1), inside a `delwrite~` / `delread~` feedback, and a
true cycle through it is refused naming the unit.

**BT2: `fft~` and `ifft~` at the 64-point tick.** Pd's `fft~` is `mayer_fft` and `ifft~` `mayer_ifft`, unnormalised
(`src/d_fft.c:102-141`, `:84-99`; the in-place copy cases `:122-141` give the same result). `lower/unit/fft.rs` emits a
generic radix-2 transform, in binary64 in libpd mode and binary32 in pdlang mode (`fft-float`, `docs/DESIGN-compat.md`). A
radix-2 kernel is not Ooura's own, so a result that cancels to near zero rounds to another binary32 neighbour than Pd's: the
rows of `tests/cases/blockunit.mk` that show it carry an `snr` bar and their `tests/deviations.tsv` line. A float into a
signal inlet is a constant signal (`CLASS_MAINSIGNALIN`, `:158`).

**BT3: `rfft~`, `rifft~`, `framp~`.** Pd's `rfft~` (`src/d_fft.c:192-230`) transforms, then `sigrfft_flip`s the upper half into
the imaginary outlet negated, zeros above bin `n/2`; `rifft~` (`:263-306`) takes re in `[0, n/2]`, im flipped into
`[n/2+1, n)`, `mayer_realifft` scaled by 2 (`d_fft_fftsg.c:223-224`); `framp~` (`:342-398`) is the neighbour formula of the
`while (n--)` loop, then `sqrt`.
`rfft~` and `rifft~` run `emit_fft` over the full 64 points (`lower/unit/fft.rs`: `emit_rfft` feeds the real signal and a
constant zero vector, then stores Pd's zeros above bin 32 and at the imaginary outlet's bins 0 and 32; `emit_rifft` rebuilds the
Hermitian spectrum from bins 0..=32 and `-im` mirrored, ignoring the imaginary parts of bins 0 and 32 and everything above bin 32);
a packed real transform would halve the arithmetic and is not done. `framp~` (`lower/unit/framp.rs`) is Pd's loop as a binary32
loop over samples 1..=30 with selects for the two branches, `pow > 1e-19` compared as a double, then `llvm.sqrt.f32`; it has no
float deviation, so it is the same code in every mode. `fft-float` covers `rfft~` / `rifft~`, except in a patch that holds a
`framp~`: its threshold tests (`pow <= 1e-19`, `|detune| > 2`) flip on a binary32 spectrum, so `build_plan` runs every transform of
that patch in binary64 in pdlang mode too (rows `p244n` .. `p244r`). A float on inlet 0 (and inlet 1) of
all five classes becomes a message-fed `sig~` in `insert_binop_vars`. libpd.a's `-ffast-math` `sigsqrt_perform` is vectorised
with `rsqrtps` and a Newton step, one binary32 ulp from the IEEE square root, so the rows through `framp~`'s amplitude outlet
carry an `snr` bar. Rows: the `p244` rows and `p243m_floatleft` of `tests/cases/blockunit.mk`.

**BT4: the reblocked canvas.** Pd's rule: `src/d_ugen.c:1113-1162`, `:1217-1246`, `:1259-1280`, `:1333-1334`,
`src/g_io.c:198-309`, `:457-666`.
A `block~ N [overlap]` over a sub-patch is a unit of `UnitBody::Region`
(`lower/unit/region.rs`): its inputs are the canvas's `inlet~`s (the parent's signals), its outputs the `outlet~`s, read in
the parent as `Signal::UnitOut(block node, port)`. The body is the ring procedure of 2.4, emitted at the tick boundary: the
tick's 64 samples into the inlet ring, every `N / overlap / 64` ticks a per-sample loop over `N` samples calling `eval_node`
on each outlet's inner tree (its `inlet~` leaves seeded from the ring under `unit_out_key(inlet node, 0)`) and adding into the
outlet ring, then 64 samples out. It does not call `emit_block_loop` for the inner graph: `eval_node` over a fresh memo per
sample is the same lowering the outer loop uses (an `osc~`'s phase is the ctx cell it always is, advancing `N` samples a
run). The inner trees travel as extra entries after the parent's inputs in `unit_inputs` (so the FMA pass sees them) and are
never visited by the outer segments. Pd's start-up (phase 0 at the first tick, the window the first run sees is zeros then
the first 64 samples) is the model. A region takes host calls of any length through the unit patch's staging (2.3, BT6).
Rows: the `p280` rows of `tests/cases/blockunit.mk` (pass-through at 128, 256 and 1024, inner `osc~` / `phasor~`, overlap 2
and 4, two regions in series, two `inlet~` and two `outlet~`, the tap, a plain sub-patch inside, the region as an
abstraction).
Refused, each text naming the `block~` and the cause (unit tests in `unit/region_tests.rs` per pd mode): the root canvas, a
size that is not a multiple of 64 and not a power of two below 64 (100, 96, 63; the power of two is BT5b4d's), an overlap
other than 1, 2, 4 (3, 8), a hop below 64 (`128 4`), resampling, an offset, a `set` or any message into the `block~` (a set
only load time sends is BT5b5's), two `block~` / `switch~` in one canvas, a reblocked canvas inside another, a float or
message into an object of the canvas (live control is BT5b9 .. BT5b13), a canvas without an `outlet~` (but BT5b4c's), any
signal class outside the region's set (`region_signal_ok`, naming it), a reblocking `switch~`.
Limits: Pd takes a region's phase from the global tick count `u_phase` when the DSP chain is compiled (`src/d_ugen.c:1154`,
`:409`; `u_phase` counts every DSP tick since the process started and is never reset), so a host that turned DSP on after
ticks had run, or recompiles the chain mid-run, starts the runs at another phase; pdlang's tick counter starts at 0 in
`pdlang_init`, which is Pd's phase for a patch loaded and started on a fresh libpd (the harness). A region's `inlet~` the
parent leaves unconnected reads zeros, an `outlet~` nothing feeds outputs zeros; a canvas whose owner chain the front end did
not record (a plain sub-patch beside the region that holds a class outside the set) counts as below the region and is checked
too, so such a sibling can refuse a region it does not belong to.

**BT5: FFT objects inside a region (pvoc shape).**

*Built (BT5a: the FFT family in a region).* `fft~`, `ifft~`, `rfft~`, `rifft~` inside a
`block~ N [overlap]` canvas are units of the canvas's own graph, over `N` points (Pd: the kernel length is the canvas's block,
`src/d_fft.c:102-141`). `build_plan` splits the resolver's units: those whose canvas lies strictly below a region's canvas
(`region::strictly_within`; a canvas whose owner chain the front end did not record is refused, not guessed) belong to that
region's inner `UnitPlan` (`region::Body::plan`), the rest to the patch's, so an `rfft~` in the canvas and one beside it (64
points) are two units. The inner plan is the same cut as the patch's (`unit::segment`, shared: levels, segments, taps, unit
seeds), with the sinks the canvas's `outlet~` trees and the loops over `N` samples: `region::emit_cut` emits per segment a
`for s in 0..N` loop (memo seeded from the `inlet~` rings, the earlier units' outputs and the taps; feeds stored into the units'
input buffers; the last segment adds the outlets into the rings as BT4 does), then the segment's kernels
(`emit_fft` / `emit_rfft` / `emit_rifft` with `n = N`, the float of the patch's units: binary64 in libpd mode, binary32 in pdlang
mode under `fft-float`). A canvas without a transform keeps BT4's single loop, byte for byte.
- **Taps: reused, `N` words.** A node one segment evaluates and a later segment reads (a `noise~` read by an `rfft~` and by an
  outlet; also a stateless node such as an `inlet~` gain the transform and an outlet both read) is stored once in an `N`-word
  `reg<R>_tap<T>` buffer and seeded into the later segment, exactly as the patch's taps are, so a stateful node advances once
  a sample (`p283i`); nothing is refused for fan-out.
- **Scratch: ctx, at every `N`.** The transforms' work vectors are `reg<R>_scratch` (`fft::scratch_words`: `2 N` floats of the
  kernel's type, `2 N` words more for `rifft~`'s rebuilt spectrum, the largest of the canvas's units, shared since units run one
  after another) instead of a stack array: 24576 words (96 KB) for a binary64 `rifft~` at `N` = 4096, 16384 words in binary32.
  `N` up to 4096 builds (a unit test). The patch's own 64-point units keep the stack array.
- **Rows:** the `p283` rows of `tests/cases/blockunit.mk` (`rfft~ -> rifft~` at 128 .. 2048 and `1024 4`, a spectral gain, the
  packed half spectrum to two `outlet~`s, `fft~ -> ifft~`, two pairs in series, the tap, the region beside the direct `osc~`
  and a 64-point pair, `512 2`).
- **Refused by name** (unit tests per pd mode in `unit/region_tests.rs`): a transform in a canvas whose `N` is not a power of two
  (`block~ 192`, `384`: Pd's own error and zero output), below 4 points (`block~ 2`: Pd posts `fft: minimum 4 points` and
  outputs zeros; from 4 to 32 points a canvas below one tick builds it, "Transforms below one tick"), the classes outside the set, a float or message into a transform in the canvas (the existing rule
  and text), a reblocking `switch~`, a reblocked canvas inside another.

*Built (BT5b1: `sqrt~`, `clip~`, `framp~` and a read-only `tabreceive~` in a region).* The region's class set (`region_signal_ok`,
`unit/region.rs`) is `switch~`'s plus the classes the steps below add; `switch.rs` keeps its own list, so a `switch~` canvas
moves nowhere. `sqrt~` and `clip~` are per-sample and stateless: the inner loop's `eval_node` runs them as it does outside a region
(no new IR). `framp~` is a unit over the canvas's block (`region_unit_ok`: the transforms and `framp~`); `framp_body` takes `UnitCall::n`
for Pd's `n2 = N / 2` (bins `1 ..= N/2 - 2`, `1 / n2^2` before the square root, zeros elsewhere), and a patch holding `framp~` keeps
the binary64 transforms in pdlang mode. Unlike the transforms, `framp~` needs no power of two.
- **`tabreceive~`: index and cap.** Pd copies the first `min(points, n)` points of the table each run and writes zeros after them,
  `n` the canvas's block length. The resolver gives `Signal::TabRecv` its canvas's block length (`tabsig::tabrecv_block`: 64
  outside every region, `N` strictly inside one by the front end's owner chain), `tabrecv_sample` caps the read at it, and the
  region's loop seeds the memo cell `TABRECV_TICK_KEY` with the sample's index in the window (`0..N`, a `sitofp` of the loop
  counter, only when the graph holds a `tabreceive~`) as the outer per-sample body does with 0..63. No ctx word is added.
- **Where `pd_tabrecv` refuses.** Only the box it cannot place: a root-canvas `block~`, a reblocking `switch~`, a `block~` that is
  not a region, or a `tabreceive~` whose canvas has no owner chain recorded to the root. A region's `tabreceive~` and one outside
  every reblocked canvas lower (a plain canvas beside a region reads 64 points), in a patch with a block unit too (`bgm_units`).
- **Control layer.** `check_sig_subpatch` (`pdlang-control`, `control/classes.rs`) refuses a `tabreceive~` in a signal sub-patch with
  hvcc's order text in every mode; libpd / pdlang mode lets through a `tabreceive~` in the canvas of a reblocking `block~` or in a
  canvas with no signal let of its own, in a patch with no `tabsend~`.
- **`clip~` in the pd modes.** Pd's `clip~` takes both bounds from `A_DEFFLOAT` arguments (`src/d_math.c:26`), so a missing bound
  is 0: no argument gives zeros and one argument `lo` limits to `[lo, 0]` (hvcc mode keeps hvcc's upper default 1). Pd's
  `x < lo ? lo : x > hi ? hi : x` equals the min / max pair only while `lo <= hi`, so a pd-mode `clip~` with a lower bound above
  the upper one (`clip~ 0.25`) is refused by name.
- **Rows:** the `p284` rows of `tests/cases/blockunit.mk` (`sqrt~`, `clip~` with and without arguments, `rfft~ -> framp~`,
  `framp~ -> rifft~`, `tabreceive~` over tables of the block's size, longer, shorter and with no argument, a region and a plain
  canvas reading one table). The `framp~` rows sit below inf by the amplitude outlet's `sqrt` (as `p244`).
- **Refused by name** (unit tests per pd mode in `unit/region_tests.rs`): a pd-mode `clip~` with its lower bound above the upper
  one, a float or message into a region's `clip~` (the region's message text, but BT5b9's), and a `tabreceive~` over a table
  another writer writes where BT5b2, BT5b4b and BT5b18 do not build it.

*Design (BT5b2: `expr~` and `tabsend~` across a region; the order Pd gives, measured).* `expr~` is per-sample code without state for
`$v` inlets (`sigexpr.rs`). `tabsend~` is a store: Pd copies
`min(N, points)` samples of its input to the table's first points at each run of ITS canvas (`src/d_array.c:646-700`, `N` the
canvas's block length), and a `tabreceive~` copies `min(N', points)` points at each run of ITS canvas (`:734-775`); what a reader
sees follows the whole patch's DSP sort (`src/d_ugen.c:1259-1334`: the canvas's objects newest first, each with no signal input
starts a depth-first walk; a sub-canvas's chain is added where its box is scheduled, its `block~` prolog / epilog around it).
Measured on libpd at both creation orders (a `phasor~ 10` ramp as the sender's input, so a sample's value names its frame):
- **One region, sender and receiver in its canvas:** the sort is the canvas's own, so a receiver sorted before the sender copies
  the sample the sender stored at the PREVIOUS run (the table's loaded points before the first run), and one sorted after it the
  sample of the same window. A table shorter than `N` stores and copies its points per window and the receiver writes zeros
  after them in both orders. With an overlap the same rule holds per run.
- **A region's `tabsend~` read by a `tabreceive~` of a plain 64-sample canvas beside it:** the reader copies the first 64 points
  of the table each tick, the first 64 samples of the region's last window, the same for `N / 64` ticks; sorted after the region
  it holds them one tick fresher.
- **A root-canvas `tabsend~` read by a region's `tabreceive~`:** the region's reader sees the tick's 64 samples in window indices
  0..63 (the run tick's own when the sender is sorted first, the previous tick's otherwise) and the table's loaded points,
  never written, from index 64 on.
- **Two regions of different `N`:** the writer stores `min(N_A, points)` points and the reader copies `min(N_B, points)`; points
  the writer never stores keep their loaded values.

*Built (BT5b2: `expr~` and `tabsend~` + `tabreceive~` of one region).*
- **`expr~`:** `region_signal_ok` takes it; the inner loop's `eval_node` runs the box as outside a region (`$v` inlets from
  the canvas's signals, a constant expression, `;`-separated outlets), delivered `N - 64` frames late; an unconnected `$v` inlet is
  the zero buffer. The root's refusal of a `$f` / `$i` inlet holds in a region with its text (unit test per pd mode in
  `unit/region_tests.rs`; BT5b22 reads a message-fed `$f` as a `$v`). Rows `p285a` .. `p285h` of `tests/cases/blockunit.mk`.
- **`tabsend~` and `tabreceive~` in one region:** `tabsig::pd_tabsend` / `pd_tabrecv` place both by their canvas's block length
  (`tabrecv_block`) and take a pair only in ONE canvas of one block length; a pair in the same canvas of 64 is the root's.
  `tabsend_runs_first` reads the canvas's own sort (`delay::pd_dsp_order_tab`). A receiver sorted after the sender evaluates the
  sender's input at the same window index (`TabFeed::Direct`); one sorted before it reads a ring of `N` words per receiver in the
  ctx (`reg<R>_tabring<K>`, `region::tab_rings`): the loop seeds the receiver's memo cell from the ring at the sample's index,
  and stores the sender's input (a `PD_BIGORSMALL` sample as 0, `tabsend_flush`) there after the sample, which is the previous
  run's sample at the next run. The ring starts as the table's loaded points. The receiver's zeros after `min(points, N)` come
  from `tabrecv_fed` with the canvas's block length. The sender's input rides as an extra `unit_inputs` entry after the outlet
  trees. `control/classes.rs` lets both classes into a reblocking canvas of the pd modes and `bgm_units` does not count a
  `tabsend~` inside a region. Rows `p285i` .. `p285q` of `tests/cases/blockunit.mk`.
- **Refused by name, with what Pd does** (unit tests per pd mode): a region's `tabsend~` read outside its canvas or a reader of a
  `tabsend~` outside its canvas (`pd_tabrecv`: "written by `tabsend~` ... in a canvas of N samples and read in a canvas of N'"):
  the plain reader would hold the first 64 points of the last window for `N / 64` ticks, and the order across canvases is the
  whole patch's sort, which the region's own loop does not carry. A control reader of a `tabsend~` table is BT5b19's. The two
  shapes below are the exceptions that are built.
- **Not refused:** a `floatatom` or a control `tabread tt` with no incoming message inside a region compiles (neither is a
  signal object, and the region's message check fires only when a connection reaches a box). A message into any box of the
  canvas keeps the refusal "a float or message into `X` ... inside the reblocked canvas" (but the shapes BT5b9 .. BT5b13 build).

*Built (a region's `tabreceive~` of a root `tabsend~`; a `tabsend~` below one tick read at the root).* libpd / pdlang mode
only; hvcc mode keeps its refusals and IR.
- **A region's `tabreceive~` of a 64-sample `tabsend~`** (`region::fed_sender`): the receiver's nearest blocked canvas is a
  region and the table's one `tabsend~` has no `block~` / `switch~` canvas on its chain to the root. The sender's input rides
  into the region as an extra input after its `inlet~`s (`Shape::fed`, `Shape::lets` counts the `inlet~`s alone), and the
  region keeps one copy of `N` words per fed receiver, appended after the rings in `tab_rings` (`reg<R>_fed<K>`), filled with
  the table's loaded points. Each tick the copy's first 64 words take the sender's input, flushed as `tabsend_flush` does:
  before the region runs when Pd sorts the sender first (`tabsend_pd_first`), after it otherwise, so a run reads the tick it
  runs in or the one before (`region::fed_copy`). The loop seeds the receiver's memo cell from the copy at the window index
  (`seed_fed`); from 64 on the copy keeps the loaded points, and `tabrecv_fed` writes zeros from `min(points, N)` on, as Pd's
  reader does. Rows `txb_r128r` (`block~ 128`, region first) and `txb_r256s` (`block~ 256 2`, sender first) of
  `tests/cases/tabxblk.mk`.
- **A `tabsend~` in a canvas below one tick** (`block~ N`, `N < 64`; `unit/subtab.rs`): Pd's canvas runs `64 / N` times a tick
  back to back, each run storing `min(N, points)` points from point 0, so after the tick point `j < N` holds the tick's
  input at `64 - N + j` and points from `N` on keep their loaded values. The front end (`loadfix::fold` -> `subtab::carry`)
  puts a `*~ 1` carrier before each connected such `tabsend~`, in its canvas with a fresh ordinal; the signal lowering
  (`nest::lag_inlets` -> `subtab::window_tabsends`) renames it to a one-in one-out block-unit class whose body
  (`UnitBody::Tail`) copies the tick's last `N` samples to 0..N and the table's loaded points `N..min(points, 64)` (zeros
  past them) after them. The carrier is a box of the control patch because the resolver's fan-in order (`inlet_order`) is
  built from it: a node added in the signal lowering alone has no inputs. The `tabsend~` then reads the 64-sample window like
  a root sender (`tabsend_block` gives 64) and a root `tabreceive~` reads it in either order (`tabsend_runs_first`).
  `control/classes.rs` (`in_sub_tick_canvas`) lets such a `tabsend~` into a signal sub-patch: a canvas whose nearest
  `block~` / `switch~` is one `block~ N`, `N` a power of two below 64, with no overlap, resampling or offset. Rows
  `txb_s32r` (receiver first) and `txb_s16s` (sender first, a 64-point table with saved points past 16).
- **Still refused:** a sub-tick `tabsend~` whose canvas sits inside another `block~` canvas below one tick (it runs a
  different number of times per tick: "reads the block length"); a delay line beside it in its canvas (the window is a block
  unit, which cuts the tick, and a cut tick's delay lines below one tick are not built); a sub-tick `tabsend~` whose input
  has queue cells, an unconnected one over a table with non-zero loaded points in `N..64`, and any reader of its table
  other than a 64-sample canvas's (`pd_tabrecv`: "... a reader below one tick not at all"), a region's included: the
  region's window would mix the tail rule with its own copy and is not built.

*BT5b3 Design (a table class in a plain signal sub-patch; the order Pd gives, measured).* A plain `pd` sub-patch (no
`block~`) is one object of its parent's DSP sort. Measured on libpd (table `T` of 64 or 200 points, all -1 at load,
`tabwrite~ T` fed by `phasor~ 10` and started by a `loadbang` bang, a reader `tabreceive~`, `tabread~` or `tabread4~` into
`dac~`; `-1` in the output is a point the writer had not stored when the reader read it):
- **A sub-patch with no signal let sorts at its `#N canvas` line.** With the writer's sub-patch box created BEFORE the reader's
  boxes the reader runs first (tick 0 all `-1`, from tick 1 the written points); with the box created AFTER the reader's the
  writer runs first (tick 0 holds the written points). The same table written and read in the root gives the same two
  outputs. Pd sorts from the last created object, so the later created one runs first among sources.
- **The reader in the sub-patch** (an `outlet~` to the root `dac~`) gives the same output again: the sub-patch box is a source
  at its creation place, whichever side holds the table class.
- **A sub-patch with a signal let** is not a source: it runs where its input does.
  This is what `delay::pd_dsp_order_nested` sorts (a child box is one object; its chain is added where the sort schedules it):
  `tabw_writer` asks `pd_dsp_order_tab` for the writer's and the readers' places, as at the root.
- **Built:** `tabw_writer` takes a writer in a sub-patch; `control/classes.rs` lets `tabwrite~`, `tabread~` and `tabread4~`
  through the signal-sub-patch order-class check in the pd modes (`pd_ordered_tab_class`: the lowering orders them), and a
  `tabreceive~` too when no `tabsend~` is in the patch (it copies a table nothing writes, or `pd_tabrecv` refuses the table).
  Every shape with the reader first lowers: rows `p286a` .. `p286n` of `tests/cases/vanobj.mk`. hvcc mode keeps its refusal.
- **Refused by name:** the writer sorted before its reader, unless it is BT5b4c's early writer: the reader sees the whole
  tick's writes, which the per-sample body cannot produce; for a writer in a sub-patch the text adds the measured order above.
  `tabosc4~`, `tabplay~`, `throw~` and `catch~` keep the signal-sub-patch order-class text.

*BT5b4a (a float into `clip~`'s main inlet; a `tabreceive~` over a written table).*
- **A float into the main inlet 0 of `clip~`** when no signal reaches it. Pd's `clip~` is `CLASS_MAINSIGNALIN` (`d_math.c`); an
  unconnected signal inlet is its scalar copied into a full vector every tick (`d_ugen.c` `dsp_add_scalarcopy`), so the float is
  a `sig~`'s output exactly, and `lo` / `hi` are read at the start of each perform. `expand_clip_main_controls`
  (`control/desugar.rs`, called from `lower/build.rs` before `expand_clip_controls`, so control edges into the bounds compose with
  it) puts a message-driven `sig~ 0` in front of a top-level `clip~` whose inlet 0 takes control edges only, the shape
  `expand_lop_controls` gives `lop~`; the queue drives that `sig~`, so the static (loadbang) and the run-time forms both lower.
  Refused: hvcc mode, a signal beside the control edge on inlet 0, a signal into a bound, a `clip~` in a sub-patch or a
  `block~` region, and every other signal-only class (`wrap~`, `abs~`).
- **A `tabreceive~` over a table one `tabwrite~` writes**, the receiver sorted before the writer in Pd's DSP order. Pd's receiver
  copies the table's first `min(points, 64)` points at its place in the tick, before the writer runs, so it sees the table as it
  stood at the tick's start; the lowered writer stages its tick's 64 stores and commits them after the tick's last sample, so a
  reader of the writer's slot at the sample's place in the tick (`Signal::TabRead` at the tick index, the memo's
  `TABRECV_TICK_KEY`) is exact for every `start` / `stop` / `bang` the queue delivers, a `metro` restart and a host bang
  included. `pd_tabrecv` returns the writer slot beside the sender; `tabw_writer` counts a `tabreceive~` among the readers it
  orders. Refused with the cause named: the writer sorted before the receiver (but BT5b12's early writer), a second writer, a
  `tabsend~` and a `tabwrite~` of one table, a `set` that re-targets the writer at the table or the receiver, a table shorter
  than a block (Pd zero-pads the copy), a `tabwrite~` nothing starts.
- **Rows:** prefix `p287`, `tests/cases/vanobj.mk`: `a` .. `h` for `clip~`, `i` .. `o` for the table.

*BT5b4b (a region's `tabreceive~` over a written table; a `tabwrite~` in a patch with a unit; a table filled at load).*
- **The order Pd gives, measured.** A `block~ 128` region reading a table a root or sub-patch `tabwrite~` writes: with the region's
  chain first (its carrier created after the writer's boxes: Pd walks the newest source first) the run copies the table as it
  stood at the START of the tick it runs in, exactly as a 64-sample receiver does (BT5b4a); with the writer first the run at the
  writer's first tick already holds that tick's points (BT5b12).
- **Region receiver over a written table.** A region runs between the first and the last segment of a tick (`unit::emit_tick_loop`),
  the writer's stores are staged per sample and committed at the tick's last sample of the last segment, so the receiver's read of
  the writer's slot at the window's sample index (`Signal::TabRead` at `TABRECV_TICK_KEY`, BT5b4a's shape) is Pd's copy with no new
  state. `tabw_writer`'s order check (`pd_dsp_order_tab`, which sorts each canvas on its own and puts a sub-patch's chain at its
  box) is the condition, for a receiver of another block length and for a writer or receiver in a sub-patch, and
  `region::holds_tabrecv` seeds the window index for the `TabRead` form too, in the single loop and in the cut loop of a region
  with a transform.
- **A `tabwrite~` in a patch with a unit.** `bgm_units` takes a non-empty `tab_ws`: each writer's input is a sink of the patch's
  last segment (`build_plan` sinks) and `emit_tick_loop` hands `SampleGraph::tab_ws` to that segment only, so the writer's
  `tabw_sample` runs once per sample, after the units. A `tabsend~` outside a region (but BT5b19's), a previous-block ring
  (`blk_sends`) keep the refusal; a done-connected `tabplay~` builds as a sink of the last segment (2.2 "Signal -> control
  objects in a cut tick").
- **A table filled at load.** `[loadbang] -> [const V( -> [s NAME]` (Pd's array method `const`, `garray_const`: every point `V`, 0
  with no argument) runs before the first tick, so `tabsig::loadfill_of` takes the table as `V` throughout: `writer_of_fill`
  passes such a send over (the pd modes' readers and writers only; the hvcc readers keep the refusal), and `table_of_skip` fills
  the data it returns. Every `s` box naming the table must be one of these, with a `const` message fed by `loadbang` alone and
  one value; any other message, source or value keeps the refusal that names the `s` box (a run-time `const` is BT5b20's).
- **Rows:** `p288a` .. `p288n` (receivers in regions of several sizes and overlaps, a table cut at the block, a `metro`, two
  receivers, a `start` / `stop`, a sub-patch receiver or writer, a host bang, two regions, a region beside a root receiver, a
  writer two sub-patches deep) and `p289a` .. `p289k` (the fills), `tests/cases/vanobj.mk`; unit tests in
  `unit/region_tests.rs`.
- **Refused by name.** Receivers on both sides of the writer; a table shorter than the region's block (Pd zero-pads the copy); a
  `set` re-targeting the writer or the receiver; a `tabwrite~` in a region (the `block~` refusal); a fill whose message is not
  `const`, has a second source or two values.

*BT5b4c (control boxes nothing fires, a `block~` canvas with no `outlet~`, a `tabwrite~` Pd runs before its readers).* The
shapes of the corpus patch `J09.bandlimited`: a root `phasor~ -> ... -> tabread4~` over a table a sub-patch writes, and graph
sub-patches no one fires.
- **The dead-source rule** (`lower/unit/dead.rs`, run first in `front_end_passes`). A compiled patch has no GUI, so a `bng`,
  `tgl`, `floatatom` or `symbolatom` with no receive name, no init flag and nothing wired into it never sends, and a message
  box with nothing wired into it never fires. A box of a reactive class (`f`, `float`, `i`, `t`, `sel`, `route`, `spigot`,
  `moses`, `+ - * /`, `pack`, `unpack`, `tabread`, `bng`, `tgl`, and the atoms and message boxes) whose every source is dead is
  dead; the fixpoint starts from the roots and stops at any class not listed (`loadbang`, `metro`, `r`, `inlet`, a signal object
  with a control outlet: all live), so a doubtful box is live. A named receive, an init flag or any wire from a live box makes
  a box live. Nothing is taken out of a patch for being dead except in three places:
  1. **A dead box inside a reblocking `block~` canvas that has a wire** is removed with its wires, so `region::check` does not
     read its edge as "a float or message into `X` inside the reblocked canvas". A box a live source reaches (a `loadbang`, an
     atom with a receive name) keeps that refusal and its text; an unwired dead box is left as it is.
  2. **A `tabwrite~` whose control wires all come from dead boxes** (and at least one does; its other wires are plain signal
     sources) is removed with its wires: nothing starts it, so it writes nothing and is not a second writer of its table
     (`tabw_writer`'s "has 2 writers" counts only the started ones). A second writer a live source can bang keeps the refusal.
     The dead boxes it leaves behind compile as they do in any patch.
  3. **A reblocking canvas with no `outlet~`** whose objects are all classes a region takes, with at least one `tabsend~`, and
     whose `tabsend~` tables no other box of the patch names (a symbol argument or a message token), has no effect anywhere:
     the ring machinery has no output side to build, so the canvas is dropped (its boxes and wires) before the check. A table
     another box names (a reader, a `tabreceive~`, a `tabread` a live source fires) keeps the refusal "without an `outlet~`
     is not built", as does a canvas with neither an `outlet~` nor a `tabsend~`. A dead `tabread` inside the canvas is removed
     by rule 1 first and does not count; one outside it names the table and keeps the refusal.
- **The order measured (BT5b3's method, `tabread~` / `tabread4~` readers).** Pd sorts from the last created object. A reader
  chain created BEFORE the writer's boxes (root writer) or before its sub-patch box runs after the writer, so the reader sees the
  whole tick's writes, tick 0 included.
- **The early writer** (`tabsig::tabw_early`, `TabW::early`). When every reader of a table (`tabread~` / `tabread4~` boxes the
  DSP order, `delay::pd_dsp_order_tab`, places; `tabreceive~` too, BT5b12) is sorted after its one message-driven writer, the
  writer's input tree and its `tabw_sample` run in segment 0 of a cut tick (`unit::build_plan`'s `early` roots; `emit_tick_loop`
  gives segment 0 those writers and the last segment the others), and `tabw_sample` commits the tick's staged stores at the
  segment's last sample, so the readers, evaluated in the last segment, see every store of the tick. A patch with such a writer
  and no unit is a cut tick of two segments; `bgm_units` builds it, so it is a ctx-ABI patch whose host calls of any length go
  through the staging of every cut tick (2.3, BT6). A writer whose input reads a block unit is BT5b21's. Refused with the order
  text (`tabw_writer`): readers on both sides of the writer, a reader of another class (`tabosc4~`, `tabplay~`) after it, and a
  writer whose own input reads a reader of an early writer's table (it would be evaluated in segment 0, before the stores).
- **The binop var's index.** `insert_binop_vars` numbers the `sig~` it puts in front of a control-fed binop inlet of the root
  canvas in the root canvas, in libpd / pdlang mode with sub-patches (one past the patch's highest index would be another
  canvas's range, and the order model would sort it as a box of that canvas); the vars of a sub-patch's binops keep their
  numbering (the sub-patch tree's snapshot order model, `hv_snap_order`, depends on it).
- **Rows** (`tests/cases/vanobj.mk`, prefix `p290`): the early writer in `p290a` .. `p290j`; the dropped canvas in `p290k`; the
  unfired cluster in a live `block~ 256` canvas in `p290l` (atoms and a `tabread`) and `p290m` (a `bng -> msg -> bng` chain);
  `p290e` adds the writer nothing starts. Unit tests: `unit/dead_tests.rs` (the dead set, the three removals, what a live
  source keeps refused) and `eval/tabreceive_tests.rs` (the early writer's render, readers on both sides, a block unit beside
  it).

*BT5b4d (a `block~ N` below 64: the feedback-delay canvas of `sprayloops` and `clickstrings1`; the order and the lag, measured).*
The canvas is `inlet~ -> +~ -> delwrite~ d`, a control `inlet` into `vd~ d`, `vd~ -> outlet~` and `vd~ -> lop~ -> *~ -> +~`
(right), under `block~ 1` (a power of two below 64, overlap 1, no resampling, no offset). `src/d_ugen.c:1131-1162` gives it
`frequency = 64 / N` runs a tick and `reblock`; `src/d_delay.c` makes the vector size of a delay line the first object's in the
DSP chain (`sigdelwrite_check`), which sets the line's length `c_n = ceil4(ms * sr / 1000) + N` (`sigdelwrite_update`), a `vd~`'s
`zerodel` (`N` for a `vd~` sorted before its writer, else 0), its `limit = c_n - N` and `fn = N - 1 - i`.
- **Measured against libpd.** (1) *Latency*: `phasor~ 100 -> pd c(inlet~ -> outlet~, block~ N) -> dac~` equals the direct ramp
  bit for bit for N = 1, 2, 4, 8, 16, 32 and 64: the canvas adds no delay, unlike `block~ N >= 128` (`N - 64`, 2.4). The values
  pass, a -0 does not: a reblocked canvas's `outlet~` adds its input into a buffer that `voutlet_doepilog` zeroes after each
  copy to the parent (`voutlet_perform`, `src/g_io.c`), so below 64 the parent reads `+0 + x` and a -0 leaves as +0
  (`block~ 64`, whose `outlet~` is borrowed, passes it on; `tests/cases/voutadd.mk`). The `64 / N`
  runs of a tick sit between the parent's objects before and after the canvas, so every message (a control `inlet`) lands before
  the first run: a message takes effect at the tick start. (2) *`vd~` lag*: a `phasor~ 0.5` ramp into `delwrite~ d 100`, a delay
  fed by a float at block starts:

  | delay (samples) | `vd~` sorted after its writer, any N | `vd~` sorted before its writer: N = 1 / 8 / 32 / 64 |
  |---|---|---|
  | 0 | 1 | 2 / 9 / 33 / 65 |
  | 1 | 1 | 2 / 9 / 33 / 65 |
  | 3 | 3 | 3 / 9 / 33 / 65 |
  | 4.8 | 4.8 | 4.8 / 9 / 33 / 65 |
  | 24 | 24 | 24 / 24 / 33 / 65 |
  | 64 | 64 | 64 / 64 / 64 / 65 |
  | 96, 960, 4752 | the delay | the delay |
  | 7200 (past the 100 ms line, `c_n = 4800 + N`) | 4800 (`c_n - N`) | 4801 / 4808 / 4832 / 4864 (`c_n`) |

  So the lag is `clamp(delay, 1, c_n - N)` for a writer first and `clamp(delay, N + 1, c_n)` for a reader first: `pd_vd_ir`'s
  `zerodel` / `fn` / `limit` with 64 replaced by `N`. With the `vd~` created before the `inlet~` that feeds the writer and no
  signal into it, Pd sorts it after the writer; created after, before it. The corpus canvas (a `vd~` that feeds its own writer)
  is a reader first, as `pd_writer_first` models it. (3) `lop~` is a per-sample filter of the cutoff cell and `+~`, `*~`, `sig~`
  are per-sample: none reads the block length, so their state advances 64 samples a tick in either case.
- **What is built.** `block~ N` of that shape (`region::sub_tick_n`) is no region unit: there is no ring, no latency and nothing
  to cut, so the canvas lowers as a plain sub-patch (the `lop~`, `*~`, `+~`, `vd~` and `delwrite~` of every other canvas, their
  control inlets as `insert_binop_vars` / `pd_filter_scalar_inlets` make them), except that each `outlet~` of a canvas Pd
  reblocks (its block differs from its parent's: `unit::nest::reblocks_below_tick`, a `block~ M` inside such a canvas
  included) is `+0 + x`, a plain `fadd` with no fast-math flag (`resolve_sig_let`), and only the delay lines differ: `DelayTable::bs`
  is the canvas's `N` (64 elsewhere), carried into `pd_size_ir` (`c_n = ceil4 + N`, the ring `S = c_n + 2`), the capacity
  (`pd_cap_at`), the `vd~` limit (`S - 1 - N`) and `pd_vd_ir` (`zerodel = N`, `fn = N - 1 - (tick mod N)`). A plain canvas keeps
  `bs` 64 and its IR byte for byte. Both orders are built: a `vd~` Pd sorts after its writer reads with `zerodel` 0 (the lag
  `clamp(delay, 1, c_n - N)`), one sorted before it with `zerodel` N; a writer-first `vd~` that pdlang's per-sample order
  would evaluate before the write stays refused (`DelayPlan::check_pd_order`, as on the root canvas). The allowed signal classes are the `switch~` set (`osc~ phasor~ noise~ sig~ *~ +~ -~ /~
  max~ min~`) with `lop~`, `vd~` / `delread4~` and `delwrite~` (`region::sub_tick_signal_ok`; BT5b16 adds `cos~`, `wrap~`,
  `samphold~` and `delread~`), and `clip~` and the raw filters `rpole~`, `cpole~`, `rzero~`, `rzero_rev~`, `czero~`,
  `czero_rev~`, `biquad~` (`d_math.c` `clip_perform`, `d_filter.c`: per-sample loops whose state the object carries
  from one run to the next, their coefficients a signal or a creation argument). An exact pd `osc~` there rounds its
  phase every `N` samples (BT5b26 "Below one tick"). `lop~`, `rpole~` and `cpole~` flush a `PD_BIGORSMALL` state to 0
  after each run of `N` samples, as Pd's perform does: build.rs lists each such filter with its canvas's `N`
  (`eval::PD_FILT_SUB_MD`), and its kernel counts and flushes per sample over `N` in every loop
  (`eval::pd_filt_period`); a filter elsewhere keeps its 64-sample count and its IR. The decay rows of
  `tests/cases/subtickk.mk` (`stk_rpdec16`, `stk_cpdec16`, `stk_lpdec16`, a decay to silence through the flush bounds)
  are exact, as are the rows of every other shape. `line~` there counts a ramp's ms in runs of `N` samples,
  `x_dspticktomsec = sr / (1000 N)`, and steps its value once a run, `inc = biginc / N` within it (`d_ctl.c`
  `sigline_dsp`, `sigline_perform`): `control::line_block` gives such a `line~` the block `N`, so its patch builds on the
  run-time queue (`QueuePlan::line_blocks`: the message's tick count at `N`), and the root loop steps its seven cells
  each sample as a perform over `N` samples, its place in the run `now & (N - 1)` (`QueueRt::sub_lines`,
  `rt::emit_pd_line_step`). libpd mode delivers at a tick start, which is a run's start; pdlang mode delivers a host
  message at its own sample, and a ramp it sends retargets at the next run's start, as a message between two runs does in
  Pd (a `stop` there takes the value of the run's start). Rows `stk_line1`, `stk_line8`, `stk_line16`, `stk_line32` (a
  load-time ramp retargeted 17 ms in by a `delay`) and `stk_linehost` (retargeted by a host message) are exact in both
  pd modes; `stk_linehost-pdlang-hb37`, the host's message inside a tick, is 34.27 dB, pdlang mode's sample clock
  (docs/DESIGN-compat.md `sample-clock`).
- **The control side** (`crates/pdlang-control/src/control/desugar.rs`). Pd's `vd~` has a main signal inlet, so a float into it
  is the delay (a constant signal); hvcc mode drops every message into `vd~` / `delread4~` (hvcc's behaviour: the plain
  `[inlet~]` of its abstraction). In libpd / pdlang mode the message reaches `insert_binop_vars` as it does for the transforms:
  a message-driven `sig~` feeds the inlet. That `sig~` is no Pd object: Pd keeps the float as the inlet's scalar, so a `vd~`
  (or `delread4~`) with no signal into it is a source of the DSP sort at its own place, and the rewrite lists the `sig~` in
  `Patch::tabosc_scalar_sigs`, which the DSP-order models drop. A float-fed `vd~` created before the `inlet~` (or, on the
  root canvas, the chain) that feeds its writer is therefore sorted after the writer, as in Pd (measured: rows
  `tests/cases/vdwf.mk`; unit tests `lower/delay/pdvdctl_tests.rs`).
- **Refused, each with a unit test naming the box and the cause** (`unit/subtick_tests.rs`, both pd modes): a class whose Pd code
  reads the block length (`tabreceive~`, `dac~`: "reads the block length"; `line~` is built, above, and `env~`, "`env~`
  below one tick"; a `tabsend~` is
  built but where its canvas runs less often than `64 / N` times a tick, BT5b2 "a `tabsend~` below one tick", and a
  transform or `framp~` from 4 points, "Transforms below one tick"); a signal
  object in a sub-patch of the canvas that reblocks it again (a plain sub-patch and a `block~ M` canvas with `M <= N` are
  built, BT5b16 "Nested"); two `block~` / `switch~` in one canvas; the canvas inside another `block~` canvas that is not itself
  below one tick (its block to divide); a message into the `block~`; a root-canvas `block~ N` (the toplevel's tick); a delay line
  named also outside the canvas (Pd takes the larger block among its boxes); a `vd~` (or a `delread~`) with no `delwrite~` of
  the canvas; a block that is not a power of two below 64, or an overlap, resampling or offset argument (`block~ 100`, `96`, `63`,
  `3`, `32 2`: "multiple of 64"). A patch that also holds a block unit builds such a canvas's `vd~` when the cut's last segment
  evaluates it and refuses it by name when its signal reaches a unit (2.2 "`vd~` in a cut tick").
- **Rows** (`tests/cases/vanobj.mk`): `p293` (`n1` .. `n32` of the corpus shape, a delay below the minimum lag, at it, past the
  line, a `noise~` source, a negative gain) and `p294` (no `lop~`, the outlet from the `lop~`, the delay changed by host floats,
  cutoff and gain changed, a short line under a longer delay, two canvases of N = 1 and 2 in series, a plain canvas of N = 64
  beside, a delay from a signal chain) and `tests/cases/vdwf.mk` (a float-fed `vd~` sorted after its writer at N = 1, 8, 32,
  64 and on the root canvas, a `delread4~`, the delay past the line from the first tick, and the root reader sorted first;
  each `exact` vs libpd in both pd modes), and `tests/cases/subtickk.mk` (`stk_`: `clip~`, `rpole~` and `cpole~` with
  argument and with signal coefficients, the five other raw filters, each at N = 1 and 16, and the two decay rows at
  16). Every delay of these rows is a whole number of samples: in pdlang mode a fractional
  delay runs `vd-float`'s binary32 interpolation, which the `snr` rows of `tests/cases/blockunit.mk` (`p307` / `p337`) hold.

*Transforms below one tick (`fft~`, `ifft~`, `rfft~`, `rifft~` and `framp~` in a `block~ N` canvas, `N` = 4 .. 32).* libpd /
pdlang mode; hvcc mode refuses the classes as before.
- **Pd's rule.** The canvas runs `64 / N` times a tick back to back at its place in its parent's chain (BT5b4d), and each run's
  transform reads the run's `N` input samples and writes its `N` outputs (`src/d_fft.c` `sigfft_dspx`, `sigrfft_dsp`,
  `sigrifft_dsp` at the canvas's `s_length`): the output is the `N`-point transform of each of the tick's consecutive
  `N`-sample chunks, with no latency. Below 4 points Pd posts `fft: minimum 4 points` and writes zeros (`d_fft.c` 111-119,
  209, 283). Measured against libpd: `osc~ 1000` into a canvas of one transform, `fft~ -> ifft~` or `rfft~ -> rifft~` is
  audible at N = 4 .. 32 and silent at N = 1 and 2.
- **What is built.** The canvas still lowers as a plain sub-patch; a transform in it is a block unit of the patch's tick whose
  body (`UnitBody::Chunked`, `lower/unit.rs`; `unit_class_at` picks it by `region::sub_tick_of_canvas`) runs the `N`-point
  kernel (`emit_fft` / `emit_rfft` / `emit_rifft`, its work vectors on the stack) `64 / N` times over the unit's vectors at
  offsets `0, N, 2N, ...`. The cut at the unit gives Pd's values: a node before the transform depends only on its earlier
  samples, so its segment's 64 samples are the runs' inputs, and a node after it reads the transform's chunk of the same
  run; the state of a `lop~` on either side advances 64 samples a tick in both. The float of the kernel is the patch's
  units' (binary64 in libpd mode, binary32 in pdlang mode under `fft-float`). `region::check_sub_tick` takes the four
  classes and `framp~` (`is_sub_tick_transform`).
- **Measured** (the rows below). libpd mode is exact but for `rfft~` at 32, `rfft~ -> rifft~` at 8 and 32 and the two
  canvases' row, where a few samples that cancel to near zero round to other binary32 neighbours than Pd's (182-282 dB);
  pdlang mode is 138-149 dB.
- **`framp~`.** Pd's `sigframp_dsp` (`src/d_fft.c:388-398`) runs `sigframp_perform` and `sigsqrt_perform` over half the
  canvas's `N` at each run, so `framp~` there is the same chunked block unit, its body `framp_body` (`unit/framp.rs`) over
  `N` points; at N = 4 its loop covers no bin and both outlets are zero, as in Pd. A patch that holds `framp~` keeps the
  binary64 transforms in pdlang mode (above), so both pd modes build the same code. Measured against libpd: the frequency
  outlet and an `fft~` beside it are exact, the amplitude outlet is up to two binary32 ulps from Pd's (libpd.a's
  `-ffast-math` `sigsqrt_perform`, as at 64 points, BT3), 141-147 dB; unit tests (`unit/subframp_tests.rs`) hold the
  output to Pd's loop over each chunk bit for bit. Below 4 points Pd posts `framp: minimum 4 points` and adds no perform
  routine, so neither outlet is written: refused ("which Pd does not run below 4 points (it posts `framp: minimum 4 points`
  and writes neither outlet)").
- **Refused by name** (unit tests per pd mode, `unit/subfft_tests.rs`, and for `framp~` `unit/subframp_tests.rs`): below 4
  points ("which Pd does not run below 4 points (it posts `fft: minimum 4 points` and outputs zeros)"; `framp~`'s text above);
  a transform in a sub-patch of the canvas or in a canvas below one
  tick inside another one ("a transform is built only in the `block~ N` canvas itself, inside no other canvas below one
  tick"); a delay line beside it in the canvas ("is a delay line beside `fft~` ...": the unit cuts the tick, and a delay line
  in a cut tick below one tick is not built). An overlap (`block~ 8 2`) keeps the reblocking text ("multiple of 64"), a canvas
  below one tick inside a region its nesting text.
- **Rows:** `tests/cases/subfft.mk` (`psff_`): each transform and each pair at N = 4, 8 and 32, a `block~ 16` canvas with a
  `lop~` before the transform and a `*~` and a `lop~` after it, two canvases of N = 4 and 32 beside each other, and the refused
  `block~ 2`; `tests/cases/subframp.mk` (`psfr_`): `rfft~ -> framp~` at N = 4 (exact), 8 and 32, one beside an `fft~` at
  N = 16, and the refused `block~ 2`.

*`env~` below one tick (`env~` in a `block~ N` canvas, `N` = 1 .. 32).* libpd / pdlang mode, on the run-time queue; hvcc
mode refuses the canvas as before.
- **Pd's rule.** `env_tilde_dsp` (`src/d_ctl.c:692-711`) rounds the period up to a multiple of the canvas's `N`
  (`x_realperiod`), and `env_tilde_perform` (`:654-690`) runs at each of the canvas's `64 / N` runs over that run's `N`
  samples: each window slot adds the run's weighted squares, `x_phase` loses `N`, and when it goes below 0 the result is
  `x_sumbuf[0]`, the slots shift and `clock_delay(x_clock, 0)` is called. That call moves a clock already set, so one message
  leaves a tick, at the next tick start, holding the tick's last result (Pd's traces: one line a tick for `env~ 32 16` at
  N = 16, four results a tick).
- **What is built.** The canvas lowers as a plain sub-patch (BT5b4d), and `env~`'s queue kernel stores the tick's 64 inputs as
  at the root (they are the canvas's own: its `inlet~` passes the parent's samples through). `QEnv::block`
  (`control::line_block`, set in `bq_env_targets`) carries `N`; at the tick's last sample `queue_init::emit_pd_env_sub` runs the
  perform `64 / N` times over the tick's consecutive `N`-sample chunks with the rounded period, and queues one `powtodb`
  message, at Pd's time `A`, when a run ended a period. libpd's build (`-ffast-math -O3`) sums a slot in four SSE lanes for
  `N >= 4`, reduced `old + ((a1 + a3) + (a0 + a2))` as at 64 samples, and in order below (`old + p0`, `old + (p0 + p1)`); the
  lane form with the unused lanes zero gives the in-order sums bit for bit (each product is `+0` or above). An `env~` at 64
  samples keeps its kernel and IR. `env~` beside a transform in the canvas (a chunked unit), in a `block~ M` canvas nested in
  the canvas (either way: `M < N`, or `N < M < 64`, which Pd runs once every `M / N` runs with its `inlet~` late, `nest.rs`),
  in a plain sub-patch of it (the canvas's `N`), and in a patch with a block unit elsewhere are built: their `env~` traces are
  line-exact vs libpd.
- **Measured** against libpd, both pd modes: every row's audio is exact but where a transform is heard (the transforms' own
  deviation), and every trace is line-exact. Unit tests (`unit/subenv_tests.rs`) hold the messages to a reference of Pd's
  perform at N = 1 .. 32 and its clock bit for bit, at host blocks of 64, 512, 32 and 37 frames, a nested `block~ 4` canvas
  and a plain sub-patch included.
- **Rows:** `tests/cases/subenv.mk` (`psen_`): `env~ 256 128` at N = 16, `env~ 32 16` at 16 (four results a tick), `env~
  128 50` at 4 (the period rounded to 52), `env~ 64 6` at 2, `env~ 32 5` at 1, `env~` at 32, `env~` in a `block~ 4` canvas
  inside a `block~ 16` one and in a `block~ 16` canvas inside a `block~ 4` one, beside an `rfft~ -> rifft~` at 16, and at 16 in
  a patch with a `block~ 256` unit.

*Signal -> control objects and `vd~` in a cut tick (the FFT corpus patch `sprayloops`).* The rules are 2.2's ("Signal ->
control objects in a cut tick" and "`vd~` in a cut tick"): the run-time queue's `env~`, `threshold~` and plain `snapshot~` are
sinks of the last segment, and a pd-mode `vd~` builds wherever its result equals Pd's. A delay object inside a sub-patch takes
the per-graph order (`DelayPlan::hv_seq`), whose reads, `vd~` evaluations and writes keep the segment rule (a `delread~` loaded
in the first segment, the writes in the last, a `vd~` in the segment whose roots reach it); a queue-driven `bp~` / `lop~` /
`hip~` / `vcf~` coefficient, which no tap carries (it is no tree's node), is loaded from its queue cell in each later segment
(the queue delivers only at the tick start); so is a filter's method carrier (`hip~`'s cutoff, `bp~`'s centre and q, `vcf~`'s
q, a `clear` count: `eval::PD_SIGMETH_MD`), which its kernel reads and no tree evaluates (`lower/abi/hipcarrier_tests.rs`,
rows `tests/cases/hipq.mk`). A `hip~` cutoff carrier no message reaches (its sources never fire, so the control plan gives
it no cell) holds the creation cutoff: the slot keeps that cutoff's constant coefficients (`build.rs` `carrier_driven`).
Unit tests `lower/unit/sigctl_tests.rs` (each shape renders the bits and prints of
the same patch with the identity unit replaced by `+~ 0`, both pd modes; each refusal's text). Rows: `p307`,
`tests/cases/blockunit.mk` (`env~` beside / after a `block~ 256` canvas and after a root transform, `threshold~`, a metro-banged
`snapshot~`, `vd~` sorted before its writer into the canvas, into a transform and with a moving delay, a `vd~` sorted after its
writer beside the canvas, a `vd~` resonator in a `block~ 1` canvas beside a transform, and `env~` plus `vd~` in one patch).
Refused, by name: the static schedule's `snapshot~` / `threshold~` (a patch with no timing class: its timed plan, which a cut tick
does not carry); a `vd~` whose signal reaches a unit when Pd runs its writer first or it runs in a canvas below a tick;
`vsnapshot~`, `print~`, `bang~` outside a region (section 8; a region's `bang~` is BT5b10's).

*BT5b5 (what a reblocked canvas takes from load time: the phase vocoder's `block~` and gain; the square-root classes).* hvcc mode
is untouched (the pass returns its patch as it is). The FFT corpus's phase-vocoder canvas (Pd's I07) has an argument-less
`block~` fed `[loadbang] -> [2048( -> [set $1 4(`, and the same `[2048(` into `[expr 2/(3*$f1)] -> [*~]` (right inlet).
- **Pd's rule.** `block_set` (`src/d_ugen.c:169-216`, the `set` method's four `A_DEFFLOAT` atoms at `:351`) stores the size,
  overlap, up-sampling and offset with DSP suspended, and the chain is built with them when DSP starts, so a `set` that only load
  time sends is the canvas's creation arguments (measured: libpd's output and trace of a canvas `set` at load are byte for byte
  those of the same canvas with the arguments written). A float into an unconnected signal inlet is that inlet's scalar, and into
  an argument binop's right inlet its scalar: constant for the run when only load time sends it.
- **What is built** (`lower/unit/loadfix.rs`, the first pass of `front_end_passes` after the bus-word drop, so every check that
  reads a `block~`'s arguments sees them, `classes.rs` `pd_ordered_tab_class` among them). A box is *load-only* when nothing but
  load time fires it: a `loadbang`; an `hsl` `vsl` `nbx` `tgl` `hradio` `vradio` with its init flag set and no receive name
  (`empty`), whose every source, if any, is load-only or dead (Pd sends its saved value at load, `radio_loadbang`
  `src/g_radio.c:524`, and a compiled patch has no GUI to click: `loadfix::is_init_gui`); or a message box, `t`, `f`, `i`,
  `expr`, `+ - * /`, `select` / `sel` (a bang from the matching case's outlet, else the float on, `sel2_float`
  `src/x_connective.c:419`), `pack` and a number box (BT5b24), a floatatom (BT5b8), `s` or `r` with at least one load-only
  source and every source load-only or dead (`unit/dead.rs`: a box with no GUI to fire it never sends); an `r NAME` through its
  `s NAME` boxes and `;` messages to NAME, when no live GUI or other box sends to NAME. (1) A sub-canvas `block~` whose every
  message source is load-only takes the last of its load-time messages, when each is `set` with up to four floats, as its
  arguments, and its message connections are dropped. (2) In a canvas that is then a region, inlet 1 of a `*~ +~ -~ /~ max~
  min~` whose every source is load-only (no signal) takes the last load-time float: as the box's argument when it has one, else
  as a `sig~ C` wired into that inlet. (3) The load-only boxes of such a canvas left with no connection out are dropped, and
  on any canvas a load-only box all of whose connections went into a folded sink or a dropped box (a root `select` chain
  left feeding nothing is no static schedule: it would be refused for its `select`). The
  messages are the static loadbang schedule's (`control/sim.rs`): `ControlPlan::build` runs on the load-only boxes upstream of
  the sinks (through `desugar_gui` when an init GUI is among them, as the build applies it later), each sink's connections
  into a `print` of its own, each kept bus wired from its senders to its one kept receive
  (the static schedule sends a patch with a receive to the run-time queue); a plan with any dispatch, timed plan or queue folds
  nothing. Two kept receives of one name are BT5b8's; a `;` message whose outlet or second part also reaches a sink is not
  modelled. The region set (`region_signal_ok`) also takes `rsqrt~`, `q8_rsqrt~` and `q8_sqrt~`, per-sample and stateless as
  at the root (`docs/STATUS.md` rows 86-87).
- **Kept refusals**, each with a unit test (`lower/unit/loadfix_tests.rs`, both pd modes): a `set` from a host receive (`r pin`)
  or through a clock (`del`) keeps the text of a message into the `block~`; a `set` fed by a load-only chain and a host receive
  at once is not folded; a load-time float into a root binop and every hvcc-mode patch come out of the pass unchanged. The
  folded shapes build the IR of their literal copy (`block~ N O`, `*~ C`, `sig~ C`; a comment box in place of each dropped
  box), so they render its bits.
- **Rows:** `p309`, `tests/cases/blockunit.mk` (set at load with overlap 1 and 4, through `s` / `r` and a `;` message, the
  `expr` float into an argument-less `*~`, floats into `*~ 0.9` and `+~` of a literal canvas, a `tabsend~` / `tabreceive~` pair
  in a set-at-load canvas, `rsqrt~` / `q8_rsqrt~` / `q8_sqrt~`, the phase vocoder's load chain around `rfft~ -> rifft~`).
- **Live control in a region** (read-windows: `bang~ -> f`, `+`, `/`, `*`, `pack -> [$1, $2 $3( -> line~ -> tabread4~`). What Pd
  runs once per region period, measured (libpd, `bang~ -> f -> + 1 -> print` inside a canvas and on the root): a `bang~` fires as
  a clock at the start of the tick after each run of its canvas (in `block~ 256 1` once every 4 ticks, after the tick in which
  the canvas ran; in `block~ 256 4` once a tick), so its chain runs between two runs and what it sends a `line~` of the canvas
  takes effect from the next run. A region with live control is then the region of 2.4 whose control cells (a `line~`'s target
  and ramp, a `tabread4~`'s table) are written by the run-time queue at the tick after each run, with the canvas's own time base
  for every `line~` (`N` samples a run at the canvas's rate, the parent's times the overlap, `src/d_ugen.c` 1143). That needs
  the queue's per-period dispatch and a region `line~`: BT5b9 .. BT5b13 build them, designed and measured in
  `docs/DESIGN-region-control.md`.

*BT5b6 (Pd's own `extra/output~.pd`: messages into a signal sub-patch's inlet, a straight and an empty `outlet~`).* hvcc mode
keeps every S5 refusal (no text or IR change).
- **Pd's rule** (src/m_obj.c `inlet_float`, `inlet_list`, `inlet_fwd`; src/g_io.c `vinlet_fwd`, `vinlet_newsig`; src/d_ugen.c
  fills an unconnected signal inlet from its scalar each block). A float into a sub-patch's signal inlet (a one-float list too)
  stores the inlet's scalar, the constant the inlet carries while no signal is connected to it; with a signal connected nothing
  reads it. Any other message (a bang, a symbol, a list of two or more atoms, any selector) goes to the `inlet~` object's
  `fwd` method, whose right outlet sends it on unchanged. The `inlet~` object's own inlet forwards to the canvas inlet, so a
  message into it from inside its canvas is the same.
- **Built** (`pdparse::pd_sig_let_messages`, run by the front end after the S5 flattening in the pd modes). Each kept `inlet~`'s
  message sources are read at compile time: a message box by its words (`pdparse::msg_box_let_kind`), `loadbang`, `bng`,
  `bang` and an all-bang `trigger` send no float, an `inlet~`'s right outlet never does, any other source may send both. A
  float source becomes an edge into the let, and the let, when no signal reaches it, a `sig~ 0` (its scalar starts at 0, the
  last float wins on the static schedule and on the run-time queue, the existing `sig~` cells); with a signal connected the
  float edge goes. A source that sends no float is wired, in place, to every receiver of the right outlet, in file order, and
  the outlet's edges go. A source that may send both into a let whose right outlet is connected is refused by name
  (`SIGSUB_PD_MIXED_MESSAGE_REFUSAL`). The S5 splice keeps an `inlet~` its parent does not feed when a box inside feeds it
  (output~'s right inlet: `[loadbang] -> [10000(`); a sub-patch with no signal object keeps a plain `outlet~` (Pd runs it);
  an `outlet~` with nothing connected inside is the constant 0 (`resolve_sig_let`).
- **Rows:** `p311a` .. `p311k`, `tests/cases/vanobj.mk` (a float with and without a signal connected, a float into the `inlet~`
  from inside at load, `level 0.5` / a bang / a symbol out of the right outlet into a `route`, a straight `inlet~ -> outlet~`, an
  empty `outlet~`, output~'s `pd switch` with a float and with a signal in its right inlet, output~'s two-inlet front).

*BT5b7 (output~'s volume display: a `set` into a `floatatom`, and the `set` boxes the table checks count).* hvcc mode is not
touched (no text or IR change).
- **Pd's rule** (src/g_text.c `gatom_set`, registered for the atom box's `set` selector): a float atom box takes `set`'s first
  atom through `atom_getfloat` (a symbol gives 0) and outputs nothing; a `set` with no atom does nothing. A float or a list
  (`gatom_list`) stores and outputs, a bang outputs. Pd's plain `float` class (src/x_connective.c) has no `set` method: a
  `set` into an `[f]` is Pd's "no method" error and stores nothing.
- **Built, the queue** (`QSim::pd_atom_box_set`, `control/qsim.rs`). `desugar_gui` turns a `floatatom` into an `f` at the
  same index and tags the `receive` / `send` it generates for the box's names with that index; the `__var` of the `f`'s
  expansion whose origin is such an index takes a `set` as `gatom_set` does (a `Store` of the first atom, 0 for a symbol, no
  output). A `set` into a plain `[f]`, into a floatatom with neither name (told apart from an `[f]` by nothing once
  desugared), and every hvcc-mode `set` keep `QUEUE_VALUE_REFUSAL`.
- **Built, the table checks** (`set_box_may_retarget`, `lower/eval/tabsig.rs`). A `set` box counts as one that may re-target a
  table writer (`writer_of_fill`) only if a walk from it reaches a table object (a writer, `tab*`, `array`): along its wires,
  through every class but those that output nothing of a `set` (`f` / `float` and so the floatatom, the binops and unops,
  `clip`, `moses`, `line`, `sig~`, `metro`, ...), through each `s` / `send` and each `;` part (a box of its own after
  `desugar_gui`) to the `r` / `receive` boxes of its name. A send whose name is chosen at run time (no name, a `$` name, its
  right inlet connected), a name another box binds (a table, a `value`), and `qlist` / `textfile` count as a reach. The
  `[set tab(` boxes wired only to signal readers / `tabwrite~` (`pd_sigset_box`) keep their own path.
- **Rows:** `p313a` .. `p313i`, `tests/cases/vanobj.mk` (`set` then a bang; `set`, a float, `set`, a bang; an empty `set`; `set
  foo`; output~'s set-gain shape; a metro counter `set`ting the atom between the bangs of a second metro; `set` boxes beside
  table readers and writers; a `[set tab(` box re-targeting a `tabread~`).

*BT5b8 (the FFT patches' load side: a number box and two receives on the way to a `block~`, a table resized at load, a `set`
into an `nbx`).* hvcc mode is not touched (no text or IR change: `loadfix::fold` returns an hvcc-mode patch as it is, and the
queue's `nbx` rule reads only pd-mode origins).
- **A number box on the way** (`loadfix::is_plain_atom`). Pd's `gatom_float` (src/g_text.c:767) stores the float and sends it on
  unchanged (it clips only a value dragged or typed in), so a floatatom with no receive name and no send name whose sources are
  load-only is load-only too. In the load schedule it is a `t a`, and what reaches it is collected beside the sinks' messages:
  anything but single floats (a bang outputs the stored value, a `set` stores without output) leaves the patch unfolded. On the
  static route the patch then meets the number box itself (a `f` there), which the static loadbang schedule does not model
  ("value computation is not modelled"); the run-time queue builds it.
- **Two receives of one name** (`loadfix::load_messages`, `downstream`). Pd sends to the receives of a name one after another, the
  last bound first (`pd_bind` puts a new binding at the head of the list, `bindlist_float` walks it from the head,
  src/m_pd.c). That order is not modelled: several kept receives of a name are taken only when what each one reaches
  (connections and sends, stopping at a sink and at a signal object) shares no box with what another reaches. Two receives
  into one sink keep the patch unfolded (a test pins it).
- **A name a GUI receives on is a host entry** (`loadfix::gui_receives`). A receive is load-only only if no number box,
  symbol box, list box or IEM GUI receives on its name: the host sets the GUI by that name (docs/DESIGN-control-runtime.md
  section 20), and every receive of it can then fire after load (under which receive rule: BT5b14).
- **A table resized at load** (`loadfix::fold_resizes`, the methods in `lower/unit/garrfold.rs`). An `#X array` whose
  senders load time fires (`s NAME` boxes and `;` parts of message boxes, fed by load-only boxes alone) send it, in Pd's load
  order, only `resize N`, `sinesum N p...`, `cosinesum N p...` and `normalize [f]` with constant atoms takes the size and points
  those leave as its `#A` data, so they hold from the first DSP tick. All `resize` (the senders agreeing): the last N, at least
  1, the first points kept (`garray_resize_long`, src/g_array.c:1327). With another method the messages run in the load
  trace's order (an outlet sends along its connections in the order they were made, `obj_connect`, src/m_obj.c) on the
  declared points: `sinesum` / `cosinesum` (`garray_dofo`, :955) resize to N + 3 (N 0 is 4096) and write every point's sum of
  the partials as libpd's `-ffast-math` build computes it (`garrfold.rs`'s module text: the reassociated argument
  `(j + 1) * (i * 2pi / N)`, two-lane sums from five partials on, there with libmvec's `sin` that the fold computes with
  glibc's); `normalize` (:1036) scales by `f / max |point|` (f <= 0 is 1; all zeros stay). The folded `s` boxes and `;`
  parts go, and the load-only boxes that fed only them. A sender that no load-only box reaches but through a clock
  (`delay`, `pipe`; a host receive) stays, and the table keeps the folded points under it: the run-time writer starts from
  them (`pd_mtab_init`): a run-time `normalize` runs on the table's queue cells when it arrives (`QStmt::Normalize`,
  docs/DESIGN-control-runtime.md section 102), every other run-time garray method keeps its refusal by name
  (`QSim::pd_garray_method_q`). The fold's `normalize` and the queue's are one function (`pd_garray_normalize`). Not
  folded, each keeping its refusal: a `sinesum` / `cosinesum` N that is no power of two (the refusal says why: Pd rounds
  N down and posts "rounding to M points" to the console, a line the trace would hold) or whose N + 3 is past
  `MAX_TABLE_LEN`, fewer than two atoms (Pd's error post), a symbol atom, another method (`read`, `const` beside a
  `resize`, ...), a sender load time and run time both fire, and two senders' `resize` sizes that disagree. A `;` resize is
  BT5b24's, its order against the table's other load-time uses BT5b25's.
- **A `set` into an `nbx`** (`QSim::pd_nbx_set`, `control/qsim.rs`). Pd's `my_numbox_set` (src/g_numbox.c:489, registered
  with one `A_FLOAT` at :773) stores the float and outputs nothing; atoms after it are not read. An empty `set` and a symbol
  first fail `pd_typedmess`'s `A_FLOAT` (src/m_class.c:1113): Pd posts "bad arguments for message 'set' to object 'nbx'" and
  keeps the value (measured on libpd). The queue takes a `set` into the `float 0` `desugar_gui` makes of an `nbx` whose
  generated `receive` / `send` boxes carry its index; a `set` with no float is refused by name (`PD_NBX_SET_REFUSAL`, pdlang
  prints no console post). An `nbx` with no name is not told apart from a plain `float` and keeps the queue's value refusal.
- **`; pd dsp N`.** Pd's `glob_dsp` (src/g_canvas.c:1530, `int newstate = atom_getfloat(argv)`) starts the computation only
  when it is off, and a compiled patch's is on from its first block with nothing to turn it off, so a box that sends `pd` only
  `dsp N` with N's integer part not 0 changes nothing (`lower/build/bangtilde_tests.rs`, its `dsp 1` case).
- **Rows:** `p315a` .. `p315i`, `tests/cases/vanobj.mk` (the number box into a block~'s `set` on the queue, two receives on
  both routes, a table resized at load read by `tabreceive~` and written by `tabwrite~`, shrunk and grown, a `set` then a bang
  into a named `nbx`, a metro counter `set`ting it between the bangs of a second metro, the compressor's load side), and
  `tests/cases/garrload.mk` (`garrload_a` .. `j`: each load-time method into a `tabread4~` table, one box's `sinesum` then
  `normalize`, `resize` then `sinesum`, a table with no saved points, a `[pd init]` loadbang into two boxes, a fan-out whose
  connection order is not its boxes' order, seven partials).

*BT5b9 (live control in a region, step 1: a float into a region's scalar inlet).* `docs/DESIGN-region-control.md` section 5
"Step 1": a run-time float into a region binop's right inlet or `clip~`'s bounds reaches the region through the binop's
message-driven `sig~`, whose value cell the region's run reads (the queue writes it only at a tick start, so a value applies
from the first run at or after the tick it precedes: Pd's rule), and the canvas's control boxes (`r`, `expr`, `f`, `+`, `t`, a
number box) build as at the root. Rows `p318`, `tests/cases/vanobj.mk`; a `bang~` beside output~'s `; pd dsp 1`: `p247l`.

*BT5b10 (live control in a region, step 2: `bang~` in a region).* `docs/DESIGN-region-control.md` section 5 "Step 2": a `bang~` of
a region (or of a plain sub-patch inside it) is a member that emits no sample; its clock kernel stays in the last segment's
`pd_sigctl_order` (Pd's DSP order, after the tick's units) and queues only in a tick its region ran, so it bangs once per run at
the next tick start. A `bang~` beside any block unit builds too (the clocks run in the last segment). Rows `p319`,
`tests/cases/vanobj.mk`.

*BT5b11 (`tabsend~` in a region's plain sub-patch, the dead recorder).* `docs/DESIGN-region-control.md` section 5 "Seam: I04L
renders": a `tabsend~` in a plain sub-patch below a region is a member of the region, ordered by Pd's DSP sort against its
table's `tabreceive~` in the region (a canvas or a sub-patch of it); a receiver sorted before its sender reads the region's ring
of `N` words, which a canvas with a transform carries too (every segment of the cut reads it, the last stores the sender's
input). A `tabwrite~` no message can start is dropped with its never-firing chain (the `adc~` that feeds only it, the
`samplerate~` resize chain), with one `never-fires` warning naming it. Rows `p321`, `tests/cases/vanobj.mk`, and the FFT rows of
`p321` in `tests/cases/blockunit.mk`.

*BT5b12 (the early writer before a region's `tabreceive~` readers, beside block units).* hvcc mode unchanged. The shape of the
corpus patches I05L and I06L: a Hann `tabwrite~` (in `pd hann-window`, created after `pd fft-analysis`) that Pd runs first, and
the region's two `tabreceive~` reading its table.
- **The order, measured (BT5b4b).** Pd's region copies its table as it stood when its chain runs; with the writer's chain first
  (its boxes, or its sub-patch box, created after the region and the region's carrier), the run at the writer's first tick
  already holds that tick's 64 points. `region_tests.rs`
  `a_region_receiver_sorted_after_its_writer_sees_the_ticks_writes` pins that shape against the measured trace.
- **The rule.** The early writer of BT5b4c (`tabsig::tabw_early`: every reader of its table sorted after its one message-driven
  writer, `delay::pd_dsp_order_tab`) takes `tabreceive~` readers beside `tabread~` / `tabread4~`: a root receiver (a sink of the
  last segment) and a receiver in a `block~` region (any block size and overlap a region takes). `bgm_units` builds it beside
  block units: segment 0 of the cut tick evaluates the early writers' inputs and the inputs of the units of level 0,
  `tabw_sample` commits the tick's stores at that loop's last sample, and the units of level 0 (a region among them) run after
  the loop, so a region's copy, every later segment and the last segment's readers see the whole tick's writes. Refused by name:
  readers on both sides of the writer (`tabw_writer`'s order text), a reader of another class (`tabosc4~`, `tabplay~`), a reader
  of its table that feeds a block unit the cut tick runs at or before the writer's segment ("feeds a block unit", evaluated in
  that loop or an earlier one, before the stores), a reader inside a region of a level below the writer's segment ("is in the
  region of `block~`", BT5b21), a writer whose input reads its own table's reader, a table shorter than the region's block. An
  early writer whose recorded signal reads a block unit records in the segment after that unit (BT5b21).
- **Rows:** `p323a` .. `p323l`, `tests/cases/vanobj.mk` (I05L's Hann chain at the root and in a sub-patch at several block sizes
  and overlaps, a `metro` writer, a host bang, the window applied twice, a root `tabread~` beside the region, a root `tabreceive~`
  with no region, two regions over one table), and `p323m` .. `p323t`, `tests/cases/blockunit.mk` (the two windows around
  `rfft~ -> rifft~`). Unit tests: `eval/tabreceive_tests.rs` (a block unit beside an early `tabread~` reader; the two segment-0
  refusals), `eval/tabrecv_written_tests.rs` (a root receiver after its writer; receivers on both sides),
  `unit/region_tests.rs`.

*BT5b13 (live control in a region, step 3: `line~` and `tabread4~` in a region).* `docs/DESIGN-region-control.md` section 5
"Step 3"; hvcc mode unchanged. A region's `line~` is a member stepped once a sample of the region's run on its queue cells, its
ramp counted in runs of the canvas (`x_dspticktomsec = sr * overlap / (1000 N)`, `inc = biginc / N`), not in the block loop; a
`tabread4~` is a member read per sample, its message-only onset a `sig~` value cell (at the root too) and a `set` its
table-select cell. Rows `p329`, `tests/cases/vanobj.mk`.

*BT5b14 (the load-time block size under the default receive rule, `lrshift~` in a region).* `docs/DESIGN-region-control.md`
section 5, seam "I07L's load-time block size"; hvcc mode unchanged (no region). The fold of BT5b5 (`unit/loadfix.rs`) counts a
GUI receiving the bus name as a host source only when the build exposes the name (`pdlang_control::control::name_exposed`, the
rule shared with `host.rs`): with an in-patch sender, only under `--host-receive-all` or when `--host-receive` names it. An IEM
GUI counts as a sender (its send and receive atoms are not told apart). `lrshift~` in a region is an emitted unit
(`UnitBody::Shift`, `unit/lrshift.rs`): Pd's `lrshift_tilde_dsp` clamp to `[-N, N]` and its left / right copy over the window;
the box stays an instance of the externals runtime created at init (its number is shared with the queue's `ExtCall`) that nothing performs. Unit
tests: `unit/lrshift_tests.rs` (the kernel bit for bit against a model of Pd's at 64 .. 2048 points, left, right, 0, clamped; a
region against its `lrshift~ 0` copy shifted per window), `unit/loadfix_tests.rs`
`a_gui_receive_the_patch_also_sends_to_is_no_host_entry_under_the_default_rule`. Rows `p331`: `tests/cases/vanobj.mk` and the
lock-shape rows of `tests/cases/blockunit.mk` (an `snr` bar where below inf).

*BT5b15 (a `send~` / `receive~` pair in a region: a previous-window feedback).* hvcc mode unchanged (no region). Pd's `send~`
copies its input into a buffer of its canvas's block length, storing 0 for a sample `PD_BIGORSMALL` flags (`sigsend_perform`,
`sigsend_fixbuf`, `src/d_global.c` 41-72), and `receive~` copies that buffer whole (`sigreceive_perform`, 131-149), so inside
one region the pair is BT5b2's `tabsend~` / `tabreceive~` of a table of `N` points:
- **The rule.** A `receive~` of a region (its canvas or a plain sub-patch below it) whose name's one `send~` is in the
  same region (`region::region_receive`) reads, when Pd's DSP sort runs the `send~` first (`delay::pd_writer_first`, the
  sort the root's `r~` uses), the sender's flushed input at the same sample of the window; otherwise the sender's input
  at that sample of the previous run of the canvas, zeros before the first run. Both orders measured against libpd: a
  `receive~` created after the `inlet~` that feeds the `send~`, or one the `send~`'s input depends on, is sorted first; one
  created before it, after.
- **The ring.** The resolver lowers the receiver as `Signal::TabRecv` over an `N`-point table (`resolve.rs`
  `resolve_receive_delay`): `TabFeed::Direct` (the sender's input) for the same run, `TabFeed::Ring` for the previous one.
  A previous-run receiver gets a `region::TabRing` of its canvas (`region::tab_rings`, no load-time points), so the loop and
  the cut of a canvas with a transform read and store it exactly as BT5b2's: every segment reads the ring at the sample,
  the last stores the sender's flushed input after every read of the run. A ring per receiver (two receivers of one
  sender keep two equal rings).
- **What stays refused**, by `region::check` (`sendrecv_refusal`), each a text naming the `block~`, both boxes and what
  Pd does: a pair across the region's edge (a root `send~` read in the region, a region `send~` read at the root or in a
  region of another `N`) is Pd's dimension mismatch, `sigreceive_set` (178-207) posting `receive~ NAME: dimensions 1xA
  don't match the send~ (1xB)` and the receiver outputting zeros; a pair across two regions of the same `N` (Pd binds it,
  and the order of the two canvases' runs is not modelled); two `send~` of one name ("multiply defined"); a multichannel
  `send~ NAME K`; a name that is not a symbol; an order `pd_writer_first` cannot decide. `throw~` / `catch~` in a region
  stay refused by the class rule.
- **Rows:** `tests/cases/region.mk` (`region-sendrecv-*`: each order at `256 1`, `256 4` and `2048 4`, two pairs beside `rfft~` /
  `rifft~` at `1024 4`, a `1e-25` input the `send~` flushes, two pairs of opposite orders on one `256 2` canvas, a receiver in a
  plain sub-patch). Unit tests: `unit/regionsr_tests.rs` (each order against its model at 128 and 256, overlap 2 and 4, the
  flush in each order, a receiver in a plain sub-patch, each refusal).

*BT5b16 (`cos~`, `wrap~`, `samphold~` and `delread~` in a canvas below one tick: the FFT corpus patch `qtfm1`'s feedback FM
operator).* hvcc mode unchanged (it never reads `block~`). The corpus abstraction `abs_fm_op1fb` is a `block~ 1` canvas:
`phasor~`, a `samphold~` sync, `-~`, `+~` (phase modulation), `*~` (feedback gain), `wrap~`, `cos~`, and a one-sample feedback
`cos~ -> delwrite~`, `delread~ -> *~ -> +~ -> wrap~ -> cos~` whose delay `samplerate~` sets at load (`1000 / sr` ms).
- **Pd's rule.** The three classes are per-sample loops with no use of the block length beyond the loop
  count: `cos~` (`src/d_osc.h` 22-71, `COSPERF`: its hand-unrolled loop computes one sample at its head and tail, so `n` = 1
  gives one), `wrap~` (`src/d_math.c` 373-403, `sigwrap_perform` / `sigwrap_perform8`, the same per-sample expression; the
  8-way one only when `n` is a multiple of 8), `samphold~` (`src/d_filter.c` 523-543: `x_lastin` / `x_lastout` carried in the
  object from run to run). A canvas of `block~ N` runs them `64 / N` times a tick on consecutive samples, so their output is
  their output at 64. `delread~` (`src/d_delay.c` 236-249, 274-300) computes `delsamps = (int)(0.5 + sr_ms * ms) + x_n -
  zerodel`, clamped to `[x_n, c_n]`, and reads `delsamps` behind the write phase; `x_n` is the canvas's block length and
  `zerodel` is 0 when the writer's `dsp` already ran in this sort (284-285) and else the line's vector size (`N`, every box
  of the line in the canvas, `sigdelwrite_check` 62-79). So the lag is `clamp(R, 0, c_n - N)` for a writer first and `clamp(R,
  N, c_n)` for a reader first, `R` the rounded delay: `delay::pd_delay_samples` with 64 replaced by `N`. The op1fb reader
  feeds its writer, so Pd sorts it first: `zerodel = 1`, `R = 1`, a lag of one sample at `block~ 1` (the abstraction's own
  comment).
- **What is built.** `region::sub_tick_signal_ok` admits the four classes; the canvas lowers as a plain sub-patch (BT5b4d).
  `PdRead::bs` carries the table's `DelayTable::bs` (`N`) into the reader's clamp at init (`pd_head_ir`) and at a queue
  message's tick-start re-seek (`pd_delread_apply`; Pd delivers messages between ticks, before the canvas's first run of the
  tick, as at the root): `delay::pd_delay_samples_bs`. Every other canvas keeps `bs` 64 and its IR.
- **Stays refused**, each with a unit test (`unit/subtick_tests.rs`, `delay/delreadq_tests.rs`): a `delread~` with no
  `delwrite~` of the canvas ("no `delwrite~` of the canvas writes"), a line also named outside the canvas (a `delread~` outside
  reading it: "name one delay line"), the classes that read the block length (`tabreceive~`, `dac~`; a `tabsend~`, a
  transform and `framp~` are built where BT5b2 and "Transforms below one tick" say, `line~` where BT5b4d says, and `env~`
  where "`env~` below one tick" says).
- **Rows:** `tests/cases/subtick.mk` (`exact` + `trace`, both pd modes): the operator (`psub_fmfb`, `psub_fmfb0`, `psub_fmns`),
  each class alone at `block~ 1` and `8` (`psub_cos1/8`, `psub_wrap1/8`, `psub_samphold1/8`), and `delread~`: a reader feeding
  its writer (`psub_delfb1/8`), a reader sorted first (`psub_del0b1`, `psub_del0a8`, `psub_del3a1/8`), a reader sorted after its
  writer (`psub_delwf1`, `psub_delwf8`) and a delay a metro changes (`psub_delmsg1`); the corpus operator beside its driver
  (`q1_op1fb`). Unit tests: the lag against the source's formula for N = 1 .. 64 and both orders, the rendered lag of both
  orders at N = 1 .. 32 and 0, 3 and 24 samples, each class's samples under `block~ 1`, `8`, `32` equal to `block~ 64`'s.
- **Nested.** A canvas below one tick may hold sub-patches; libpd and pdlang mode build three shapes, hvcc mode is unchanged
  (it never reads `block~`).
  - *A plain sub-patch or abstraction instance* (no `block~` / `switch~` of its own), any depth. Pd's `ugen_done_graph`
    (`src/d_ugen.c` 1162-1168: `calcsize = parent_vecsize`, `period = frequency = 1`) gives a canvas without `block~` its
    parent's block length and builds its DSP chain where the parent's
    sort reaches its box, its `inlet~` / `outlet~` passing the parent's vectors through: the sub-patch runs at `N` inside
    the canvas's run, as a plain sub-patch does at the root. So it lowers inline; `region::sub_tick_of_canvas` walks up
    through plain canvases to the nearest one with a `block~` / `switch~`, so an exact `osc~` there rounds its phase every
    `N` samples and a delay line takes `N`; `region::check_sub_tick` holds the sub-patch's objects to the canvas's rules
    (classes, delay lines named only inside the canvas, its sub-patches included). An abstraction's `$0` line is one more
    table name.
  - *A `block~ M` canvas inside a `block~ N` canvas, `M <= N < 64`.* Pd runs the inner canvas `N / M` times a run of the
    outer (`ugen_done_graph`'s `frequency = parent_vecsize * overlap * upsample / (calcsize * downsample)`, `src/d_ugen.c`
    1141-1152), with no latency; the outer runs `64 / N`
    times a tick, so the inner runs `64 / M` times a tick on consecutive samples, each run at the place of its box in the
    outer's sort. Both lower inline, each object at its own canvas's block length (`sub_tick_of_canvas` stops at the
    inner's `block~`): the inner's delay lines take `M`, its `osc~` rounds every `M` samples. Each canvas's own check
    applies: the inner one's owner walk stops at an owner below one tick, the outer one's at the root.
  - *A `block~ M` canvas inside a `block~ N` canvas, `N < M <= 64`* (`unit/nest.rs`). `ugen_done_graph` gives the inner
    canvas `period = M / N` (`src/d_ugen.c` 1141-1154): `block_prolog` runs it on the first of every `M / N` runs of the
    outer (its phase counts from the start of DSP), over `M` samples. Its `inlet~` (`vinlet_dspprolog`, `src/g_io.c`)
    collects the outer's samples into a buffer and hands the run the newest `M`, of which only the first `N` of the run's
    window have arrived, so the window starts `M - N` samples back; its `outlet~` (`voutlet_dspepilog`) hands the outer the
    run's samples `N` at a time from the same run on, so the output has no latency (measured: `osc~ 440` in `block~ 32`,
    `64` in `block~ 16` and in `block~ 128` in `block~ 32` is the plain cosine from sample 0; `lop~` of a root `osc~`
    through `block~ 32` in `block~ 16` is 16 samples late). With `M <= 64` every run falls inside one tick, after its
    messages, so the inner canvas's per-sample objects compute what Pd computes when they run sample by sample in the
    outer's loop on an input `M - N` samples late. So each signal `inlet~` of the inner canvas lowers as a block unit of
    one inlet that delays the tick's vector by `M - N` samples (the unit's second output keeps the last tick's input),
    the renamed box `lagged inlet~` only the signal lowering sees (the control plans and the class check read the
    `inlet~`); the canvas is otherwise inline, its delay lines and `osc~` at `M` (`sub_tick_of_canvas` stops at its
    `block~`; `M = 64` is the root's length). The lag composes: `block~ 32` in `block~ 8` in `block~ 16` reads 24 late.
  - *A `block~ M` canvas inside a `block~ N` canvas, `M > 64` a power of two, overlap 1*: a nested region (9.7, "NB1
    built").
  - *Stays refused*, positioned at the outer `block~`, or at the inner one when its check runs first, each text naming both
    block sizes: a `block~ M` with `M > 64` that is no power of two ("a block that is no power of two is not built
    there"); a delay line in a canvas below one tick beside a lagged `inlet~` or a nested region (the unit cuts the tick,
    whose segments read every line before any is written: "is a delay line beside a `block~ M` canvas"); a message into
    a lagged `inlet~` ("takes a message"); a resampling `block~` or `switch~`, or a `switch~` with an overlap, in a
    sub-patch of the canvas ("the sub-patch's block length is not built" / "reblocks it again"); and a canvas
    below one tick inside a reblocked canvas of 64 or more (`block~ 8` in `block~ 128`, `block~ 8` in a `block~ 64` that
    is inside `block~ 16`). Section 9.7 measures the `block~ M > 64`, overlap and `switch~` shapes against libpd (a
    message into a `block~ M > 64` canvas is heard at its next run, as in a root region, not early), gives their
    lowering (steps NB1-NB4, all built) and names what the delay line and the message need.
  - *Rows* (`tests/cases/subtick.mk`, both pd modes, `exact` + `trace`): `psub_nest32` / `psub_nest8` (a plain `[pd inner]`
    holding `lop~ 3000` in `block~ 32` / `8`), `psub_nestosc8` (an exact `osc~` and `lop~` in the plain sub-patch),
    `psub_nestdel8` (a `delread~` behind its `delwrite~` in the plain sub-patch), `psub_nest2lv4` (two levels of plain
    sub-patches), `psub_nestabs16` (two instances of the abstraction `psubabs_lpd`, `lop~ $1` and a `$0` delay line),
    `psub_nestb16` (`block~ 16` in `block~ 32`), `psub_nestb8` (`block~ 8` in `block~ 32`, a `$0` delay line inside). Unit
    tests (`unit/subtick_tests.rs`): the delay line one and two plain levels down renders the samples of the same line in the
    canvas itself, lag `N + 1`, at N = 1, 8, 32; `block~ M` in `block~ N` (8 in 32, 16 in 32, 1 in 4, 8 in 8) renders as the
    `block~ M` canvas directly under the root, lag `M + 1`; a pass-through `block~ M` in `block~ N` (16 and 64 in 8, 32
    in 16, 8 in 4, 32 in 1) renders the ramp `M - N` samples late; `block~ 192`, `block~ 16 2` and a delay line in
    `block~ 16` / `64` in `block~ 8`, and a `switch~` sub-patch, refused. The larger-inner rows (`tests/cases/nestmn.mk`,
    both pd modes, `exact` + `trace`): `pnst_osc32in16` (`osc~ 440` in `block~ 32` in `block~ 16`), `pnst_lop32in16` (a
    root FM `osc~` through the inner `inlet~` and `lop~`, plus the outer's own copy), `pnst_lop8in4` (`block~ 8` in
    `block~ 4`), `pnst_lop64in16` (`block~ 64` in `block~ 16`, 48 late), `pnst_2lv32in8` (`block~ 32` in `block~ 8` in
    `block~ 16`); unit tests `unit/nest_tests.rs` (which `inlet~` is lagged and by how much; the message refusal).

*BT5b17 (`cos~` and the never-fires drop in a reblocked canvas: `qtfm1`'s spectral blur `abs_monoblur4096`).* hvcc mode
unchanged (it never reads `block~`). The abstraction is a `block~ 4096 4 1` canvas: a windowed `rfft~ -> /~ -> tabsend~`, a
`bang~ -> t b b b -> until` loop over the frame (`tabread`, a running sum `tabwrite`n into a second table, a `max` -> `* 100`
-> `max 1` -> `$1 200` -> `line~` gain), `tabreceive~` of the sum times the `line~` times `cos~` of `noise~` phases -> `rifft~`
-> the window -> `outlet~`; its `pd tables` sub-patch holds the window's saved data and a rebuild chain (`bng -> samplerate~ ->
/ 1024 -> osc~ -> *~ -> +~ -> tabwrite~`) that never fires.
- **Pd's rule.** `cos~` is one perform over the canvas's vector (`src/d_osc.c` 159-170, `cos_dsp`), a table lookup per sample with
  no state and no use of the sample rate (`src/d_osc.h` 22-71, `COSPERF`), so a canvas run at overlap times the rate
  (`src/d_ugen.c` 1143) leaves its output unchanged: it is a region class at any overlap (`region::region_signal_ok`). The
  rebuild chain never sends on a headless device: an IEM `bng` with no receive name and its init flag clear never sends
  (`src/g_all_guis.c` `iem_inttosymargs`), `samplerate~` sends only when a bang reaches it, and the `tabwrite~` it ends in
  writes only after a `bang` / `start` (`src/d_array.c`), which never comes: the chain has no effect in Pd, so taking it out is
  exact.
- **What is built.** The never-fires drop (`desugar_gui`, the control layer's `desugar/neverfire.rs`) runs after the reblocking
  check, and `unit/dead.rs`'s `prune` (before the check) deletes the dead `bng` and writer first. For a reblocking canvas whose
  check still refuses, `prune` asks the drop for its boxes on its own input (`dead::never_fire_drops`: the connected objects
  `desugar_gui` turns into comments, its warnings not printed twice) and takes those inside the canvas out with their
  connections: a box the drop removes is not a member of its region. A canvas the check passes is never desugared there, so
  its IR is unchanged; the drop's own rule, warning text and hvcc mode are unchanged.
- **Rows:** `tests/cases/overlap.mk` (`cos~` alone at `block~ 256 4`, `1024 4` and `512 2`, the dead chain beside a live `*~`
  path at `256 4` (`pov_deadosc_4`) and `256` (`pov_deadosc_1`) and in a plain sub-patch below a `1024 4` canvas
  (`pov_deadosc_nest`), the blur's signal half at `1024 4` and, with the dead `pd tables` chain, `4096 4` (`pov_blurlite_*`,
  `snr 120` in pdlang mode: `fft-float`)). Unit tests: `unit/monoblur_tests.rs`.
- **Stays refused.** A live float into an `osc~` / `phasor~` in the canvas, at any overlap (a chain a receive can feed is not
  dropped). The blur's frame loop is BT5b18's `tabreceive~` and BT5b19's `tabread` of the `tabsend~` table.

*BT5b18 (a `tabreceive~` over a table a control `tabwrite` / `array set` writes, at the root and in a region).* hvcc mode unchanged
(`unsupported object class 'tabreceive~'` at the root, the signal sub-patch order text in a sub-patch).
- **Pd's rule** (`src/d_array.c`, `tabreceive_perform`): at each run of its canvas the receiver copies the first `min(points, N)`
  of the table's CURRENT points and writes zeros after them, `N` the canvas's block length; a control write (`tabwrite_float`,
  `array_set_list`) runs at message time, between DSP ticks, so it changes what the next run copies.
- **What is built.** The control layer (`pd_mtab_init`, `PD_MTAB_UNBUILT_READERS`, prims.rs) takes the receiver; `pd_tabrecv`
  (eval/tabsig.rs) returns the table's load-time points for a table of the queue plan's `mtabs`, and `tabrecv_sample` reads the
  table's queue cells (`mtab_buf`: the run of cells, or the table's own block from 1 KB) at the sample's place in the block, the
  region's loop index in a reblocked canvas (64 at the root). The cells change only between ticks, so a region's run (one point
  in time) copies the table as that tick holds it. A second writer (`tabwrite~`, `tabsend~`, `soundfiler`) of such a table keeps
  its refusal, as does a resize (`array size`) and an `array set` no queue schedules.
- **Rows:** `tests/cases/tabrecv.mk` (`exact` + `trace`, both pd modes: the root over 64, 40 and 200 points and an `array set`
  writer; `block~ 256 4 1` over 256, 100 and 600 points with the writer at the root, the writer and an `array set` inside the
  canvas, and a `bang~ -> until` writer there; `block~ 1024 2 1` over 1024 points). Unit tests: `eval/tabrecv_ctl_tests.rs` (the
  JIT against the queue's reference machine, both pd modes; the shapes still refused; hvcc mode).

*BT5b19 (a control `tabread` of a table one `tabsend~` writes, at the root and in a region: the blur's frame loop).* hvcc mode
unchanged (`*~ feeds tabsend~ which has no outgoing edge` at the root, the signal sub-patch order text in a sub-patch).
- **Pd's rule** (`src/d_array.c`, `tabsend_perform`): at each run of its canvas the sender stores `n = min(N, points)` samples of
  its input into points 0 .. n - 1, `N` the canvas's block length, each `PD_BIGORSMALL` sample as 0; points from n on keep their
  old values. A control `tabread` runs at message time, between DSP ticks, so it reads the points the last run stored (the
  load-time points before the first run). A `bang~` of a reblocked canvas fires after the tick in which the canvas ran (its clock
  is set in the run), so a frame loop it starts reads the window that run stored.
- **The store.** The table is queue cells, as one a control `tabwrite` writes (BT5b18; the queue side is
  `docs/DESIGN-control-runtime.md` section 90): the control layer lists it with its load-time points (`pd_sendtab_init`), the
  queue plan holds its cells and, under `pd_mtab_send_key(sender)`, the sender's entry for them. The sender writes the cells
  (`tabsig::mtab_buf`: the run of cells, or the table's own block from 1 KB), sample by sample, where the canvas's run computes
  its input; the queue reads them only between ticks, so it sees the last run's points, and the store needs no ring of its own:
  - **at the root** (a canvas of 64) the sender is a block-ring writer (`build.rs` `root_tabsend_stores`, interned before the
    rings' inputs resolve) whose ring input is the sender's own `Signal::TabRecv` fed its input: its evaluation (eval.rs) stores
    the flushed sample at the sample's place in the tick (`TABRECV_TICK_KEY`, which such a patch seeds), and yields what a
    `tabreceive~` after it would copy, which the ring then keeps for one before it;
  - **in a region** (`block~ N [O]`, no resampling) each `tabsend~` of the canvas or a plain sub-patch below it whose table a
    control `tabread` reads is a `region::TabStore`: its input is one more resolved input of the region after the rings'
    (`tab_stores`), a sink of the inner cut's last segment, stored at window sample `s` of each run (every `N / O` samples) into
    point `s`. A region holding such a store runs whether or not its `outlet~`s are read (Pd runs it).
  - `tabsig::tabsend_store` writes point `s` while `s < min(N, points)` and rewrites the last stored point with itself past
    that, so a sample needs no branch.
- **The reference machine** keeps the load-time points (no signal object runs there): the unit tests check the plan and the
  refusals (`control/tabsendread_tests.rs`), the JIT against Pd's rule on a constant input at the root (64 points of a
  100-point table stored, a 40-point table whole) and in a `block~ 128` canvas (`lower/eval/tabsendread_tests.rs`), and the
  suite rows judge the values against libpd.
- **Stays refused**, each with a unit test: two `tabsend~` of one table, a `tabsend~` beside any other writer (a control
  `tabwrite` / `array set`, a `tabwrite~`, a message or `send` to the table other than a `const`, which BT5b20 builds), a control
  `tabread4` and the `array` readers of the table, a signal reader other than `tabreceive~` beside it, and the static schedule (a
  `loadbang` reader builds on the run-time queue, reading the load-time points).
- **Beside a block unit** (a root `tabsend~`, or one in a canvas of 64 samples, and its root `tabreceive~` in a patch with a
  unit; `lower/build.rs` `bgm_units`): the cut tick keeps Pd's DSP order between the two. A receiver Pd runs after the sender
  reads the sender's input at the same sample, so the plan evaluates that input in the receiver's segment, after every unit it
  reads. A receiver Pd runs before it copies the point stored a tick ago: a leaf the first segment seeds from the sender's ring
  (`unit.rs` `is_ring_read`) and taps for a later one, while the ring's input (with its store into the queue cells a control
  `tabread` reads) is a sink of the last segment. Pd runs the receiver created after its sender first, and a sender fed by a unit
  after its receiver. A root `s~` / `r~` block send and a root `throw~` / `catch~` ring follow the same order: an `r~` Pd runs
  after its `s~` is the sender's input, evaluated in the reader's segment; one Pd runs before it is a block-ring read
  (`Signal::VarRead`, `lower/sendrecv.rs` `seeded_reads`), a leaf the first segment seeds from the sender's ring and taps for a
  later one, the ring's input a sink of the last segment. A `catch~` sums one term per `throw~`, each placed by its own throw's
  order (two rings, two inputs, or one of each). Pd starts its sort from the objects without signal inputs, the last created
  first, so a reader created after its sender reads the ring, and a sender fed by a unit runs before its reader only when the
  unit was created after both. A `tabplay~` whose done outlet is connected beside a unit builds, its done test a sink of the
  last segment (2.2 "Signal -> control objects in a cut tick"); one whose signal feeds a unit is refused by name. A `tabsend~`
  or `tabreceive~` in a canvas below a tick, or a receiver in a canvas of another
  block length than its sender's, keep theirs. Rows: `tests/cases/tsunit.mk` and `tests/cases/srunit.mk` (`exact`, the queue
  rows `trace` too, both pd modes; `srun_*`: each creation order of `s~` / `r~` and of two throws and a `catch~`, a sender fed
  by the unit, a reader into the unit, a loop through the ring, an `env~` of a ring read); unit tests
  `lower/unit/tsunit_tests.rs` and `lower/unit/srunit_tests.rs` (each shape's segment of each read).
- **Rows:** `tests/cases/tabsendread.mk` (`exact` + `trace`, both pd modes: the root over 64, 200 (its first 66 points filled at
  load) and 40 points, `1e-25` / `1e25` inputs stored as 0 and `1e-15` kept, a `loadbang` reader before the first run, a `$0`
  name read in a sub-patch; `block~ 256 4 1` with a `bang~` reader in the canvas, the blur's `bang~ -> until` loop, a reader at
  the root, tables of 600 (260 filled) and 100 points).

*BT5b20 (Pd's array method `const` sent to a table's name, and the blur's `[$0] -> [; $1-NAME const 0(` clear).* hvcc mode
unchanged (hvcc's `table` has no receiver).
- **Pd's rule** (`src/g_array.c`, `garray_const` ~942): a `const [g]` message sent to a table's name (a `;` part of a message box,
  `[s NAME]`, `[send NAME]`) sets every point to `g` (0 with none) at message time, between DSP ticks. A `tabsend~` of the table
  then overwrites points 0 .. `min(N, points) - 1` at the next run of its canvas (BT5b19), so the constant lasts until that run on
  those points and for good on the points past them.
- **What writes the cells, when.** A table a `[const ...(` message box sends to and something reads is run-time queue cells
  (control `prims.rs` `pd_const_tables`, listed by `pd_mtab_init`; a table one `tabsend~` writes and a control `tabread` reads is
  cells already, `pd_sendtab_init`), and the queue lowers the message to one statement, `QStmt::Fill` (every point of the cells
  set to `g`, a loop in `queue_gen.rs`), where the message arrives: on the loadbang chain before the first tick, at a `metro`'s
  time after it. So the cells have, in message order, the control writers (a `tabwrite`, an `array set`, the `const`) between
  ticks and the one `tabsend~` at each run of its canvas (its stores, BT5b19); a `tabreceive~` copies them at its own place in
  the DSP order (BT5b18), a control `tabread` reads them at message time. A list into such a table is `garray_list` on the cells
  (a `StoreAt` per point, from a constant start index). A `loadbang`-only fill (`[loadbang] -> [const V( -> [s NAME]`,
  `pd_loadfill_of`) keeps its constant table (the rows `p289*`). On the signal side the writer scans (`tabsig.rs`
  `writer_of_fill`, `pd_tabsend`, `non_receive_reader`) take a send of such a table as a writer of the cells
  (`pd_table_send_writes_cells`), not a second writer.
- **The blur's clear.** `[bang( -> [$0] -> [; $1-spect const 0(`: a `[$0]` box is Pd's `[float]` of its canvas's `$0`, which the
  loader resolves. A message box whose every source is one such box that only bangs reach (or nothing) gets that value as its
  `$1`, so a symbol token holding `$1` (`$1-spect`) is the name realised (`binbuf_realizedollsym`, `src/m_binbuf.c` ~530):
  `desugar.rs` `lower_pd_dollar0_msgs` rewrites the box before `lower_pd_sends`, and its `;` part becomes a constant send. Any
  other dollar symbol keeps the message-box refusal ("message atom `$2-x` ($0 / non-numeric $) is not supported").
- **The reference machine** runs `Fill` on its cells (`queue.rs`), so a control `tabread` after the `const` reads the constant
  there too (`control/constmsg_tests.rs`); a `tabsend~`'s stores are not modelled there (BT5b19).
- **Stays refused**, each with a unit test (`control/constmsg_tests.rs`, `lower/eval/tabrecv_written_tests.rs`,
  `lower/unit/loadfix_tests.rs`): any other `garray` method than `normalize` (docs/DESIGN-control-runtime.md section 102) into a
  table something reads ("a `sinesum` message sent to table `tl` (Pd's garray method changes the table's points at message time)
  is not lowered in libpd / pdlang mode (a list and `const` are)", the public diagnostic too, whatever route the patch took); a
  `const` whose argument is not one constant float; two `tabsend~` of the table or a `tabwrite~` beside it (their BT5b19 texts;
  a `soundfiler` keeps section 50's); a `const` into a `tabsend~` table no control `tabread` reads (the lowering's `tabsend~`
  check: "`s` sends a message to it"); a run-time `const` from a box other than a `[const ...(` message box ("a `const` sent at
  run time to table `tl` is not lowered ..."). A `const` / `normalize` into a load-time table a control `tabread` reads is never
  dropped silently.
- **Rows:** `tests/cases/constmsg.mk` (`exact` + `trace`, both pd modes: a load-time table on the queue (a bare `const`, a list fill
  at load beside it, `[send NAME]`) and on the static loadbang schedule, one a `tabreceive~` copies, a control `tabwrite` table, a
  root `tabsend~` table of 200 points (`;` and `[s NAME]`, a read right after the `const`), a `block~ 256 4 1` sender over 600
  points, the blur's clear in its shape).
- **A shared signal tree.** A signal outlet read by several consumers whose paths meet again (the FM operators of `qtfm1` chain
  `cos~`, `wrap~` and feedback) gives a tree that would grow by a constant factor per stage if each consumer had a copy. A
  `Signal`'s operands are shared (`Rc<Signal>`); `resolve_edge` (`lower/resolve.rs`) resolves each (source node, outlet) once
  (`SendRecvPlan::resolved`) and hands every consumer that value; `cos_expansion` builds each node once; `FmaPlan::apply`
  rewrites a shared operand once (a memo by address over all the roots); the walks over a tree (`Signal::find`, `unit_reads`,
  `ctl_leaves`, `holds_tabrecv`) go through `Signal::visit_once`, which visits a node once. The emitted IR is linear either way
  (emission is memoised per key). `lower/resolve/sharing_tests.rs` counts the distinct nodes of the trees.
- **A `*~` whose k is 0.** A `*~` with no argument and nothing on its right inlet is Pd's `x * 0` in the pd modes
  (docs/DESIGN-compat.md "A `*~` whose k is 0"); hvcc mode keeps hvcc's deletion of the box with its connections.
- **A same-tick `delread~` beside the unit.** A `delread~` whose writer Pd sorts first and whose delay is below a tick (at 8000 Hz)
  reads its line in the same tick (rev3~'s early reflections: four such pairs, each line as long as its delay). A cut tick
  writes a line in its first segment beside its reads when a same-tick `vd~` needs it (`unit::plan_lines`,
  `UnitPlan::del_first`, section "A line written in segment 0"), and loads every `delread~` in that segment, after the line's
  write when Pd sorts the writer first (`lower/abi.rs`'s delay block, `writes_here`). `plan_lines` also takes the lines such a
  reader reads (`delay::unit_pairs`) as lines that want segment 0, writes them there on the `vd~`'s condition (the `delwrite~`
  input reads no unit output; no `vd~` of the line is evaluated in a later segment), and `refuse_split_delay_pairs` refuses only
  a pair whose line stays in the last segment, naming why ("its `delwrite~` reads the block unit ... (node N), so pdlang writes
  the line in the tick's last segment"). Unit tests `lower/delay/unit_pairs_tests.rs` (the simple pair renders bit for bit as
  the same patch without the unit, both pd modes, at several delays and a clamped short line; the pair whose writer reads the
  unit stays refused with the reason). Rows: `tests/cases/revlift.mk` (the pairs on the root canvas and in sub-patches, rev3~'s
  four cascaded lines and a message-driven `phasor~` into a moved line through a `vd~`, each beside a `block~ 128` canvas;
  the `vd~` row in pdlang mode runs `vd-float`).
- **A `vd~` looked up in a segment.** The pd modes run a patch whose delay objects sit in a sub-patch in the per-graph order
  (`DelayPlan::hv_seq`, `lower/abi.rs` `emit_block_loop`); at each `vd~`'s place in that order the emission looks the `vd~` up in
  the segment's roots and stops at a node the sample's memo already holds (`find_unmemoised`): the `vd~` is evaluated at its
  place only where the segment's evaluation would reach it, never below a node the segment takes from a tap (a moved line's
  input over a `vd~` a queue-driven `phasor~` drives is evaluated in segment 0, its leaf seeded only there). In a tick that is
  not cut a memoised node's operands are memoised too, so the lookup evaluates nothing new there.
  `lower/unit/movedline_tests.rs` holds the shape (a moved line's input over a `vd~` a message-driven `phasor~` drives, in a
  sub-patch): it renders the bits of the patch without the unit.

*BT5b21 (the early writer that records a block unit's output).* hvcc mode unchanged (it refuses a `tabwrite~` in a signal
sub-patch before this rule). The shape of the corpus patch euclidean_patterns1: an early writer (BT5b12: Pd runs it before every
reader of its table) whose recorded signal is the output of a `block~ 4096 4` region.
- **Pd's order.** Pd's DSP sort runs a unit (a transform, a region) before every box its output reaches, so the writer runs after
  the units its input reads and before its readers: the readers see the tick's writes, which hold the units' output of the same
  tick.
- **The rule** (`unit::segment`). An early writer's input is a root of segment `1 + L`, `L` the deepest level among the units it
  reads (segment 0 when it reads none): that loop evaluates the input, after every unit of level `L` ran, and `tabw_sample`
  commits the tick's stores at its last sample (`SegPlan::tabws`; a middle segment steps the writer per sample on its own counter
  and command cell, as the last segment steps a late writer). The cut has at least one segment past every writer's, so a tick
  whose writer reads a unit of the deepest level gains a segment with no unit call between it and the last: the readers of the
  last segment, and the units of a level above `L` with the regions among them, run after the commit and see the whole tick. A
  writer that reads no unit keeps segment 0.
- **Refused by name** (`bgm_units`): a reader of the writer's table that feeds a unit of level `L + 1` or below ("its reader (node
  N) feeds a block unit": evaluated in the writer's loop or an earlier one, before the commit); a reader inside a region of a
  level below `L + 1` ("is in the region of `block~` (node N), which a cut tick runs before the writer's stores"); a `vd~` of
  segment `L + 1` reached through the writer's input names that segment (`unit::early_vds`).
- **Unit tests** (`lower/eval/tabreceive_tests.rs`): the identity unit into the writer (the reader sees the tick's `2 j / 64` from
  tick 0, bit-exact), the corpus seam at `block~` 256 2 and 1024 4 (the reader, reading point `j` at sample `j`, equals the
  region's output bit for bit), and the two refusals.
- **Rows:** `tests/cases/ewunit.mk`, `tests/patches/ewunit/` (prefix `pew`, both pd modes, traced: the seam at `block~` 1024 4 and
  512 2, the region one canvas deeper, two writer / reader tables, a `tabread~` reader, a host-bang writer, a `loadbang` writer at
  `block~ 256 1`, and two levels of root units (`rfft~ -> rifft~`) before the writer; pdlang mode under `fft-float`).
- **Unknown.** euclidean_patterns1 itself renders below the oracle's bar against libpd in both pd modes; both first differ at the
  same sample of tick 1, long before the region's first output (its latency is 4032 samples). What differs there is not known.

*BT5b22 (`abs~` in a region, a message-fed `expr~` inlet, an `adc~` beside a block unit: the shapes of the corpus patch morf2).*
hvcc mode is unchanged.
- **The region class list** (`region_signal_ok`, `unit/region.rs`) takes `abs~`: Pd's kernel is a per-sample `fabs` with no state
  and no use of the rate or the block length (`abs_tilde_perform`, `src/d_math.c` 802-836), so the inner loop's `eval_node` runs
  it as at the root, in a canvas of any overlap.
- **A float into a signal inlet in a region: an `expr~`'s.** Pd makes each `$vN` inlet of an `expr~` a signal inlet
  (`src/x_vexp_if.c` 391-399; the first is `CLASS_MAINSIGNALIN`): a float into one is its scalar (`iu_floatsignalvalue`,
  `src/m_obj.c` 80, 131), copied into the inlet's vector at every run of its canvas when no signal is connected
  (`dsp_add_scalarcopy`, `src/d_ugen.c` 900-912). A `$fN` inlet (N > 1) is a float inlet whose value the expression reads as an
  `ET_FLT` scalar; where every `$fN` of the box is a direct operand of a binary operator whose other operand reads a `$v`,
  Pd's `EVAL` (`src/x_vexp.c` 859-1020) computes `scalar OP element`, the value of the float broadcast to a vector. The
  pd-mode rewrite `sigexpr::pd_sig_expr_inlets` (`sigexpr/inlets.rs`, in `front_end_passes` before the region and `expr~`
  checks) reads each such `$fN` as `$vN` and puts a `sig~ 0` in front of each message-fed inlet, its message edges moved
  into it and the `sig~` listed in `tabosc_scalar_sigs` (Pd's DSP-order model drops it). In a region, `check` carries a
  float into such an inserted `sig~` as a value cell the region's run reads at its tick (as for the binop rewrite's
  `sig~`, BT5b9), so a load-time float, a GUI init through the canvas's control inlets and a `metro`'s counter all apply
  from the region's first run at or after the tick they precede. Every other `$fN` / `$iN` (N > 1: in a scalar subtree,
  an `if` condition, a function argument or a unary operand) keeps its text and gets the same `sig~` in front of its
  inlet; the lowering reads the `sig~`'s value as the scalar (docs/DESIGN-parser.md 3.8), so in a region it is the same
  value cell. A float into a user's own `sig~` in a region is its value cell too (Pd's `sig~` copies its float at each
  block, `src/d_ctl.c` 22-34). A `$f1` / `$i1` (Pd does not create the box), a signal or a non-float message into a
  `$f` / `$i` inlet, an inlet fed by both signals and messages and a message other than a float into a `$v` inlet or a
  `sig~` (a `set 4` box) keep their refusals (outside a region the box's text, in one the region's message text for a
  message into a signal object).
- **An `adc~` in a patch whose tick a block unit cuts.** `build_plan` builds it: the tick loop passes the input channels to the
  first segment only (`TickEnv::inp`), which reads the tick's sample at `block_base + i`; a later segment reads the `adc~`
  value from its tap (`is_seeded_leaf`).
- **Tests and rows:** unit tests `unit/regionexpr_tests.rs`, `unit/regionctl_tests.rs` (a user `sig~`) and
  `sigexpr/inlets_tests.rs`; `tests/cases/exprf.mk` (`exf_r*`, `$f` / `$i` reads in a `block~ 128` canvas, `exf_rsig*`, a
  user `sig~` there, each from a loadbang and from a metro); `tests/cases/morf.mk` (`pmorf_a` .. `pmorf_h`, hand-written shapes; `pmorf_e_fftsel-pdlang`, two `rfft~`, `abs~`, the `expr~` mask, `rifft~` at `block~ 1024 4`,
  runs `fft-float` under an `snr` bar).

*BT5b23 (a `select` and an init GUI on the way to a `block~`'s `set`: the load side of the corpus patch timbrestamp1).* hvcc mode
is unchanged (`loadfix::fold` returns an hvcc-mode patch as it is). timbrestamp1 sends a nameless `hradio`'s saved value (init
flag set) through `[select 0 1 2 3]` -> `[1024(` ... `[8192(` -> `[set $1 4(` into its FFT canvas's `block~`.
- **The rule** (BT5b5's load-only set, `unit/loadfix.rs`): `select` / `sel` passes a load-only message on (Pd's `sel2_float`,
  `src/x_connective.c:419`, bangs the matching case's outlet, else sends the float from the last one), and an `hsl` `vsl`
  `nbx` `tgl` `hradio` `vradio` with its init flag and no receive name is a load-only root (`is_init_gui`): Pd sends its
  value at load (`radio_loadbang`, `src/g_radio.c:524`; the flag is bit 0, `iem_inttosymargs`, `src/g_all_guis.c:901`) and a
  compiled patch has no GUI to click. The load schedule takes the GUI through `desugar_gui` (the control layer's
  `lower_iemgui_init` sends the value). A load-only box whose every connection went into a folded sink or a dropped box is
  dropped on any canvas (a root `select` left feeding nothing is refused by the static schedule). A GUI without the init
  flag, or with a receive name (the host sets it), keeps the patch unfolded and refused.
- **Tests and rows:** unit tests `unit/loadfix_tests.rs` (`a_select_at_load_passes_its_case_on_to_the_set`,
  `an_init_gui_at_load_is_a_load_time_root`, `a_gui_without_init_or_with_a_receive_name_keeps_the_refusal`);
  `tests/cases/timbre.mk` (hand-written: the `select` chain at `block~ 256` set to `1024 4`, an init `hradio` through a `select`
  at `block~ 128` set to `512 2`, an init `tgl` at `block~ 64` set to `512 4`, an init `nbx` at `block~ 1024` set to `512 4`
  around `rfft~` -> `rifft~`).

*BT5b24 (a load-time `;` resize is the table's size).* hvcc mode is unchanged (`fold_resizes` returns an hvcc-mode patch as it
is). The shape of timbrestamp1's abstraction: `[$0] -> [pack f f] -> [; $1-hannts1 resize $2(` at load, then a Hann fill by an
`until` -> `tabwrite` loop; three `tabreceive~` read the table in the FFT canvas.
- **Pd's rule.** A message box evaluates its `;` parts with the message it got as `$1 ... $N` (`binbuf_eval`, `src/m_binbuf.c`
  ~640-700): a dollar-symbol destination is realised by `binbuf_realizedollsym` (~530), a whole `$N` destination must be a symbol
  argument, and each part is sent to the realised name. `resize N` to an array is `garray_resize_long` (`src/g_array.c:1327`: N
  truncated, at least 1, the first points kept). Sent only at load, it has run before the first DSP tick, so the table has that
  size throughout.
- **The rule** (`unit/loadfix.rs` `fold_resizes`, BT5b5's load-only set): a table's senders are its `s NAME` boxes and every
  message box with a `;` part that may name it (a literal name, a dollar symbol one of whose realisations can be it,
  `pd_dollsym_matches`, or a whole `$N`). When each is fed by load-only boxes alone, the static loadbang schedule gives the
  messages each message box gets at load (`load_messages`, the box a sink); each message, a bang or a list of floats, is the
  box's arguments, its parts' destinations are realised (`pd_realize_dollsym`) and the parts to the table give its messages.
  When every sender's messages are `resize N` and agree, the table takes the size as BT5b8's `s` form does, the `s` boxes go and
  the parts are cut from their boxes; a box left with no part and an empty outlet part goes, and the load-only boxes that fed
  only it go after it (`[$0]`, `pack`). The load-only set takes `pack` (`pack_float` / `pack_list`, `src/x_connective.c`
  ~805-826: a message in the left inlet sends the list, the others store) and a box whose class is a number (`[$0]` as the
  loader writes it, `[1001]`: a `[float]` of that value).
- **Stays refused** (unit test `a_semicolon_resize_that_is_no_load_time_size_keeps_its_refusal`): a `;` resize a host receive can
  fire after load, a `;` part with another garray method beside a load-time resize, two load-time resizes that disagree (which
  comes last is not known to the fold), a box whose part goes to the table for one load message and elsewhere for another, or a
  message box that may name the table and gets no message at load. The resize is ordered against the table's other load-time
  readers and writers by BT5b25.
- **Tests and rows:** unit tests `unit/loadfix_tests.rs` (`a_load_time_semicolon_resize_is_the_tables_size`: the literal, the
  `[$0] -> pack` dollar and the fill-and-read shapes build the IR of the copy with the size written in;
  `a_semicolon_resize_beside_a_part_to_a_receive_keeps_that_part`); `tests/cases/tsresize.mk` (hand-written: the literal and
  dollar resizes with an `array size` print, the dollar resize to 256 before an `until` -> `tabwrite` ramp read by a
  `tabreceive~` at `block~ 256`, and a box whose second part goes to a `receive`).

*BT5b25 (a folded resize runs before the table's other load-time uses).* libpd and pdlang mode; hvcc mode is unchanged. A table
is sized from its load-time `resize` only when no load-time use of the table comes before it.
- **Pd's rule.** `resize N` resizes the array when the message arrives (`garray_resize_long`, `src/g_array.c:1327`); a `trigger`
  sends right to left (`trigger_list`, `src/x_connective.c` ~1040-1060) and each message runs depth first before the next, so a
  use of the table on an outlet right of the resize's sees the old size and contents.
- **The rule** (`unit/loadfix.rs` `fold_resizes`, `accessors`, `access_sinks`, `load_trace`): a use of the table is a control
  object (no `s` / `r`, no signal object) with the name as an argument (`expr`: a `NAME[` in one), or a message box whose outlet
  part holds the name (`[read f.wav NAME(` into `soundfiler`). Load time reaches a use at an inlet of a load-only use, at an inlet
  a load-only box feeds of a box that is not load-only and uses the table or reaches a use (an `until` of a fill loop, a
  `tabwrite`), or at a load-only `s` / `;` box one of whose receives does. The static loadbang schedule is run once with the
  table's senders and these inlets as sinks; its one trace across the sinks must have every message to a sender before the
  first message to a use, else the table stays unfolded (the build then refuses the second writer). A sender that itself
  reaches a use (a `;` part to a receive that writes the table) keeps it unfolded too: the order of its own parts is not in the
  trace. A use only run time reaches (a host receive, a clock, DSP) comes after load. A message into an inlet that only stores
  (`STORE_INLETS`: the inlets after the first of `int`, `float`, `pack`, the binops, `tabwrite`, `array get|set|...`, Pd's
  `floatinlet_new` / `symbolinlet_new`, and `until`'s stop inlet) is no use: timbrestamp1 sends `[0(` into its fill's `[int]`
  right inlet before the resize. A load-time message into a `delay` or `metro` that writes the table later counts as a use
  (conservative: the table stays unfolded and refused).
- **Tests and rows:** unit tests `unit/loadfix_tests.rs` (`a_load_time_use_of_the_table_before_its_resize_keeps_it_unfolded`: a
  `tabwrite` before the resize, an `array size` before a `;` resize and before an `[s NAME]` one;
  `a_resize_before_every_load_time_use_is_the_tables_size`: those shapes with the resize first, two resizes in one box, a store
  into `tabwrite`'s index inlet before the resize, timbrestamp1's resize-then-fill order); `tests/cases/rsorder.mk` (hand-written,
  both pd modes: the resize first through a `;` part, then two `tabwrite`, one past the new size, `array size`, `array get`, and
  through `[s NAME]`, exact and line-exact; the `tabwrite`-first, `array size`-before-`;`-resize and `array
  size`-before-`s`-resize shapes `refused`, each with its `tests/deviations.tsv` line).

*BT5b26 (`osc~` and `phasor~` at the canvas's rate in a reblocked canvas with an overlap above 1).* hvcc mode unchanged (it never
reads `block~`).
- **Pd's rule.** A canvas with an overlap `O` runs at `srate = parent_srate * realoverlap` (`src/d_ugen.c` 1143; the overlap is a
  power of two, `block_set` 193-197), its signals' `s_sr`. `phasor_dsp` takes `x_conv = 1./s_sr` and `osc_dsp`
  `x_conv = COSTABLESIZE/s_sr` (`src/d_osc.c` 116, 254), so the step per sample is `1 / O` of the root's at the same frequency.
  `osc~` rounds its phase at the end of each perform (`src/d_osc.h` 121-125): once a block of the canvas, `N` samples.
  `samplerate~` is not a rate user here: `canvas_getsr` scales the rate by a canvas's resampling only, not its overlap
  (`src/d_ugen.c` 222-240), so it reports the patch's rate in such a canvas.
- **What is built.** `region::check` takes the two classes; `region::rate_factor` is the overlap of the region holding a node (1
  elsewhere). A constant pd-mode `osc~` / `phasor~` takes its init-time step from `sr * O` (`build.rs` `bgm_osc_steps`, value
  `osc_canvas_sr`), and pdlang mode's 1-word rule (`pd_osc_1word_exact`) is checked at `max_sr * O`. A signal-frequency one
  (through the canvas's `inlet~`) multiplies its per-sample scale by `1 / O` in the region's run (`region::emit`,
  `reg.oscN_conv`): Pd's `(float)(1 / (sr * O))` is exactly the root's scale times `1 / O` (a power of two), and the ctx keeps
  one scale per mode, so the region scales it where it reads it. An exact pd `osc~` of the canvas starts each run with its block
  count at `64 - N` (`reg.osc.cnt`), so the kernel's rounding after its 64th counted sample falls after the run's `N`th, as Pd's.
- **Rows:** `tests/cases/overlap.mk` (`pov_*`, both pd modes, exact vs libpd: a constant `osc~` at several block sizes and
  overlaps 2 and 4, a constant `phasor~`, a signal-frequency `osc~` and `phasor~` through the `inlet~`; in pdlang mode
  `pov_osc_512_2` and `pov_osc_1024_2`, at or above `2 * max_sr / 512`, run the 1-word kernel; `pov_sr_256_4`, `samplerate~` in a
  `256 4` canvas). Unit tests: `unit/region_tests.rs` `an_oscillator_in_an_overlapped_region_steps_at_the_canvas_rate` (the
  scale, the run's count; at overlap 1 the count only), `unit/monoblur_tests.rs`
  `a_live_osc_beside_cos_lowers_at_an_overlap_above_1`.
- **Stays refused.** A float or message into an `osc~` / `phasor~` of a reblocked canvas, at any overlap ("a float or message
  into `osc~` (node K) inside the reblocked canvas is not built").
- **Overlap 1.** The rounding once a canvas block holds at overlap 1 too (`block~ N`, N above 64): `Body::new` collects the
  region's exact `osc~` slots at every overlap (the `1 / O` scale only above 1), so each run starts the block count at `64 - N`
  and the phase rounds after the run's `N`th sample, not after every 64. A constant step of at least `sr / 2^15` Hz is an f32 of
  at least 2^28 in 2^-43-cycle units, a multiple of 2^5, so 64 of them carry no bits below 2^-32 and either rounding renders the
  same there; a lower one (`osc~ 1.1`) and a signal-frequency step with low bits do not. Rows (`tests/cases/overlap.mk`):
  `pov_oscsig_128_1`, `pov_oscsig_256_1`, `pov_oscsig_1024_1` (20 to 120 Hz through the `inlet~`), `pov_osclow_256_1`
  (`osc~ 1.1`). Unit test: `unit/region_tests.rs` `an_exact_osc_in_a_region_of_overlap_1_rounds_once_a_canvas_block`
  (`block~ 128` and `256` against Pd's perform loop written out). `phasor~` needs nothing: `phasor_perform` keeps its double
  phase on the 2^-32-cycle grid at every sample and strips the integer part at the block's end without rounding (`src/d_osc.c`
  87-112).
- **Below one tick.** A canvas of `block~ N`, N below 64, lowers as a plain sub-patch (BT5b4d; its `outlet~` gives the parent
  `+0 + x`, so a -0 leaves as +0, as Pd's reblocking `outlet~` adds into a zeroed buffer), and Pd performs it `64 / N` times
  a tick, so its exact `osc~` rounds after every `N` samples. build.rs lists each such slot (an exact pd `osc~`, not a 1-word one,
  in a canvas `region::sub_tick_of_canvas` names) with its `N` in module named metadata (`kernels::PD_OSC_SUB_MD`, added only
  when one exists); `kernels::pd_osc_period` reads it, and `pd_osc_step` counts the slot's samples in word 3 and rounds after the
  `N`th, in every loop: the slot leaves the tick-run deferral (`eval::pd_osc_runs` is false for it, so `emit_tick_run_end`
  neither sets its count nor rounds it), as an `N`-sample period falls inside a tick run. The state layout is unchanged. Rows
  (`tests/cases/subtick.mk`, `exact` + `trace`, both pd modes): `psub_osc1`, `psub_osc8`, `psub_osc32` (20 to 120 Hz through the
  `inlet~` at `block~ 1`, `8`, `32`), `psub_osc16c` (`osc~ 1.1` at `block~ 16`), `psub_oscmsg4` (a metro-driven frequency and a
  phase message at `block~ 4`, the queue route), `psub_osc64` (the `block~ 64` control). Unit test: `unit/subtick_tests.rs`
  `an_exact_osc_below_one_tick_rounds_once_a_canvas_block` (`osc~ 1.1` at N = 1 .. 32 and the `block~ 64` control against Pd's
  perform loop written out, in one call and in 37-frame host blocks).

*Per-sample filters in a reblocked canvas.* hvcc mode is unchanged. The region set (`region_signal_ok`) takes `REGION_FILTERS`
(`unit/region.rs`): `lop~`, `hip~`, `bp~`, `vcf~`, `slop~`, `rpole~`, `rzero~`, `rzero_rev~`, `cpole~`, `czero~`, `czero_rev~`,
`biquad~` and `samphold~`. Pd's perform routine of each is one loop over the canvas's block length `n` with its state in the
object (`src/d_filter.c` 52-81, 170-222, 325-351, 410-435, 523-543, 599-618, 672-690, 744-762, 824-854, 917-944, 1007-1036,
1106-1155; `sigvcf_perform`, `src/d_osc.h` 131-192): nothing reads `n` but the loop count, so the region's inner loop runs each
through `eval_node` as at the root, `N` samples a run, the state in its filter slot carried across runs. Two things depend on
the canvas:
- **The block-end flush.** `lop~`, `hip~`, `bp~`, `vcf~`, `slop~`, `rpole~` and `cpole~` flush a `PD_BIGORSMALL` state to 0
  after the block's last sample (`biquad~` flushes per sample; `samphold~`, `rzero~`, `rzero_rev~`, `czero~`, `czero_rev~` have
  no flush). The pd kernels count 64 samples for it, so the region's run sets each such slot's block count to `64 - N` at its
  start (`Body::filt_slots`, `filt_count_word`, as `Body::osc_slots` does for `osc~`'s rounding): the flush falls after the
  run's `N`th sample. The state layout is unchanged.
- **The rate.** `lop~`, `hip~`, `bp~`, `vcf~` and `slop~` take a coefficient from `sp[0]->s_sr` at DSP time (`siglop_dsp`,
  `sighip_dsp`, `sigbp_dsp`, `slop_tilde_dsp` in `src/d_filter.c`, `sigvcf_dsp` in `src/d_osc.c` 330-336): at overlap 1 the
  patch's rate; at overlap `O > 1` Pd runs the canvas at `O` times it (`src/d_ugen.c` 1143). Their lowering takes the
  canvas's rate: `build.rs` `bgm_filt_pd` multiplies the run-time rate by `unit::region::rate_factor` (exact, `O` a power of
  two) before each slot's rate-derived word (`lop~`'s and `slop~`'s `x_conversion` / `x_coef`, `hip~`'s and `bp~`'s `x_sr`,
  `vcf~`'s `c_isr`), and every per-sample coefficient (a signal cutoff into `lop~`, `vcf~`'s centre, `slop~`'s signal inlets)
  reads that word, as `osc~` / `phasor~` take their step. The other eight take no rate. All thirteen lower at every overlap.
  hvcc mode builds no region: its filters keep the patch's rate.

A float into `lop~` / `hip~`'s cutoff (inlet 1) or `bp~`'s centre / q (inlets 1 / 2), with no signal into that inlet, builds in
both pd modes, from the run-time queue and at load (`region.rs` `filter_coef_inlet`). Pd reads `lop~`'s scalar cutoff once a
run (`siglop_perf_scalar`, `src/d_filter.c` 169-193) and computes `hip~` / `bp~`'s coefficients when the float arrives
(`sighip_ft1` 41-50, `sigbp_ft1` / `sigbp_ft2` 310-320) from the canvas's rate, so the filter takes the value at the canvas's
next run. The region's run reads the same cells the root's loop does (`abi.rs`): `seed_ctl` seeds `lop_coef_key` from the
queue's `lop_words` and `bp_coef_key` from `bp_words` for the body's filter slots, and the value carriers of the body's
filters' method inlets (`bp~`'s q, `eval.rs` `sigmeth_md`), from the queue's words or the static schedule's cells; the slot's
rate-derived word already holds the canvas's rate. Rows: `tests/cases/regfctl.mk` (`rfc_*`, `exact` + `trace` vs libpd in both
pd modes: `lop~` from the queue at `block~ 128` and `block~ 128 2`, at load at `block~ 128`, `hip~` at `block~ 256`, `bp~`'s
centre at `block~ 128` and its q at `block~ 128 2`).

Three more shapes build the same way (rows `tests/cases/regfmeth.mk`, `rfm_*`, `exact` + `trace` vs libpd in both pd modes,
from the queue at `block~ 128` and at `block~ 128 2` or at load). A float into `vcf~`'s q (inlet 2): Pd stores it when it arrives
(`sigvcf_ft1`, `src/d_osc.c` 323-328) and its kernel computes the coefficients from it each block; `seed_ctl` seeds
`vcf_coef_key` from the queue's `vcf_words`, as the root's loop reads them. A float into `rpole~` / `rzero~`'s coefficient
(inlet 1): a signal inlet whose float is its scalar (`sigrpole_new`, `src/d_filter.c` 591-593; `sigrzero_new` the same), which
the pd-mode desugar turns into a message-driven `sig~` in front of the inlet, a control leaf the region seeds like every
other. A `[clear(` box into `lop~` / `hip~` / `bp~` / `vcf~`'s left inlet (`siglop_clear` 165, `sighip_clear` 122: the state
`c_x` becomes 0 between DSP runs; `sigbp_clear` 320-323: `c_x1` and `c_x2`; `sigvcf_clear`, `src/d_osc.c` 345-349: `c_re` and
`c_im`): the desugar's count carrier (`eval.rs` `sigmeth_clear`, `sigmeth_clear_words`), which `seed_ctl` seeds as a filter method's
carrier, so the state is cleared at the canvas's next run.

The region check (`region.rs` `check`) runs before those desugar passes, so it names the shapes they turn into cells the
region's run reads; each other message into a region signal object keeps its refusal. Carried, besides the above (rows
`tests/cases/regmsg.mk`, `rgmi_*`, `exact` + `trace` vs libpd in both pd modes, from the queue at `block~ 128` or
`block~ 128 2`):
- `filter_coef_inlet` also takes `rzero_rev~`'s coefficient (inlet 1, `sigrzero_rev_new` 736-737) and `slop~`'s five right
  inlets (`slop_tilde_new`, `signalinlet_new`): signal inlets whose float is their scalar, a message-driven `sig~` in front
  of the inlet (`pd_filter_scalar_inlets`, `resolve.rs` `pd_slop_inlets`).
- `filter_main_scalar`: a float into the main inlet of `lop~`, `slop~`, `rpole~`, `rzero~` or `rzero_rev~` with no signal into
  it, which Pd keeps as the inlet's scalar (`CLASS_MAINSIGNALIN`) and copies into the inlet's signal each run: the desugar's
  `sig~` (`expand_lop_controls`, `pd_slop_inlets`, `pd_filter_scalar_inlets`).
- `filter_ignored_inlet`: a float into a filter's signal inlet a signal feeds (the main inlet of the eight filters, `lop~`'s
  cutoff, `slop~`'s right inlets, the raw filters' coefficient), which Pd ignores with no console line; the desugar drops
  its edge.
- `sends_only_clear`: a `[clear(` with arguments (`[clear 1(`), one message: `pd_typedmess` drops the atoms past those a
  method declares. A `vcf~` whose q is a carrier (loadbang-time floats on the static schedule,
  `docs/DESIGN-control-runtime.md` section 106) lowers its `clear` beside it; one whose q takes run-time messages lowers
  no `clear` (the run-time queue's q drive takes no carrier), so a `[clear(` into it is refused.
- `receive_only_clear`: a receive every source of which (`receive_sources`) is a `sends_only_clear` box. The receive is the
  carrier's source: the desugar wires it into the count carrier as it does a `[clear(` wired in (`desugar.rs`
  `receive_only_meth`, `names_meth_or_clear`), so Pd's `clear` through `[s]` / `[r]` clears the state at the canvas's next
  run, as at the root.
- `receive_clear_and_floats`: a receive into a filter's main inlet a signal also feeds, whose sources are `sends_only_clear`
  boxes and message boxes of one number, of both kinds. Pd calls `clear` for the first and ignores the float beside the
  signal. The desugar (`pd_mixed_clear_receives`, before `pd_sigmeth_inlets`) replaces the receive's edge into the filter
  with one from each `clear` box, which then feed the count carrier as boxes wired in; the floats' path ends at the receive.
- `filter_inlet_wrong`: a message box of one message led by a plain symbol other than a number, a `$` argument or a built-in
  selector (`[set 3(`) into a float inlet (`hip~`'s cutoff, `bp~`'s centre and q, `vcf~`'s q: `inlet_new(.., &s_float,
  ft1)`). Pd's inlet has no method for it: `inlet_wrong` (`src/m_obj.c`) posts `inlet: expected 'float' but got '<sel>'`
  and changes nothing. The desugar (`pd_filter_inlet_wrong`) re-points the edge into a hidden `[t b]` -> `[inlet: expected
  'float' but got '<sel>'(` -> `[print error]`, Pd's console line in the trace; the same holds at the root.
- `receive_inlet_wrong`: a receive into such an inlet every source of which is such a box, of one selector or several. The
  desugar re-points the receive's edge into the post (one selector, `receive_inlet_wrong_selector`) or each sender's edge
  into its `[s NAME]` into a post of its own selector (`spread_receive_inlet_wrong`).
- `receive_floats_beside_wrong`: a receive into such an inlet whose sources are such boxes or float sources. The desugar
  re-points each posting sender's edge into its `[s NAME]` (`mixed_receive_inlet_wrong` for one receive of one edge,
  else `spread_receive_inlet_wrong`: one edge per target of the name's receives, in Pd's bind order, newest-created
  receive first, a post for each filter inlet and the target itself for the rest), so only the floats reach the receive
  and its coefficient cells; the receive's other targets and a second receive of the name keep Pd's messages.
A float source is a box `sends_non_float` passes; a receive is one only when every box wired into a `[s NAME]` of its name is
(`may_send_non_float`, `receive_sources`); a receive another box may send to (a `;` part, a bare `[s]`, a GUI's send name) is
not. Still refused, by the region's existing text ("a float or message into `lop~` ... inside the reblocked canvas"): a
float into `hip~` / `bp~` / `vcf~`'s main inlet with no signal into it, a receive mixing `clear` and floats into a main
inlet no signal feeds (there the float is the inlet's scalar), any other message into a filter's main inlet, a `clear`
through a receive into a raw filter's coefficient (`rzero_rev~`), a `signal` message into `lop~`'s cutoff (handed to the
object), a built-in selector (`bang`, `list`, ...) into a coefficient inlet, and every float
into the complex filters' coefficients. Rows (`tests/cases/regfilt.mk`, `exact` + `trace` vs libpd in
both pd modes): `regfilt_lop128` (noise into `lop~ 500` at `block~ 128`), `regfilt_hip256`, `regfilt_series` (`lop~ -> hip~`
beside an `osc~` at `block~ 256`), `regfilt_flush` (a pulse into `lop~` and `rpole~ 0.5` at `block~ 512`: output samples below
1e-18 between the pulses, where the flush point shows), `regfilt_bp128`, `regfilt_vcf256` (an `osc~`-swept centre, both
outlets), `regfilt_slop128`, `regfilt_rpole256` (`rpole~ -> rzero~ -> rzero_rev~`), `regfilt_cpole128` (`cpole~ -> czero~ ->
czero_rev~`, both outlets), `regfilt_biquad256`, `regfilt_samphold128` (on a `phasor~`), `regfilt_overlap2` (`rpole~`, `biquad~`,
`samphold~` at `block~ 256 2`), `regfilt_lopx2`, `regfilt_hipx2`, `regfilt_bpx2`, `regfilt_vcfx2` (a `sig~` centre),
`regfilt_vcfswx2` (an `osc~`-swept centre), `regfilt_slopx2`, `regfilt_lopsigx2` (an `osc~`-swept signal cutoff), all at
`block~ 256 2`, and `regfilt_x4` (`lop~ -> hip~ -> bp~` beside a swept `vcf~ -> slop~` at `block~ 512 4`). Unit tests:
`unit/regionfilt_tests.rs` (each class lowers at overlap 1, 2 and 4; `lop~ 500` at `block~ 256 2` renders as
`*~ c -> rpole~ 1-c` with `c` Pd's coefficient at twice the patch's rate; `rpole~ 1` summing 1e-30 at `block~ 256` climbs to 256e-30 between flushes, once every 256 samples; a
float into a region `lop~`, `hip~` or `bp~` builds and one into `rpole~` keeps its refusal; `unit/regionctl_tests.rs` pins the
shapes that build and the ones still refused).

**BT6: ticks for hosts that do not call in multiples of 64, and the pdlang-mode message rule.** The staging of 2.3
(`lower/unit.rs` `Stage`, `emit_tick_loop`; unit tests `lower/unit/hostblock_tests.rs`); pdlang-mode host messages in a unit
patch deliver at the tick start (section 7, Q1). A unit patch takes any `n`; there is no `pdlang_block_quantum()`. Rows:
`tests/cases/hostblock.mk`, every `blockunit.mk` row without host events and a region, an overlap, a C-external, an `adc~` and a
host-event row, at host blocks of 37, 32 and 480 frames in both pd modes.

## 7. Questions, unknowns and defects found

- **Q1.** In pdlang mode a patch with an FFT unit (or any block unit) delivers host messages at the tick start, not at
  their own sample (2.3): pdlang mode's sample-accurate host-message rule cannot hold across segments. The alternative is
  to refuse every host message in a patch with a unit (not recommended) or to keep sample-accurate host messages and give
  up zero latency. Adopted: tick-start delivery, listed as a pdlang-mode deviation.
- **D1 (defect, measured).** `block~ 256` in a sub-patch (`refusals/pblock256.pd`: `osc~ -> pd{inlet~ -> outlet~, block~ 256} ->
  dac~`) lowers without a diagnostic in libpd and pdlang mode (`render-emit-ctx` exit 0, `refusals/run.out`) and renders
  **-2.74 dB** against libpd (`refusals/pdref_run.out`; libpd's output starts 192 frames late, section 2.4). The `block~` box is
  treated as output-neutral (`NEUTRAL_UNCONNECTED`, `crates/pdlang-control/src/control/classes.rs:459`); only `switch~`'s and
  `tabreceive~`'s reblocking are refused (`switch.rs:190-199`, `tabsig.rs:3838`). BT0 fixes it.
- **D2 (defect, measured).** A true signal cycle makes `render-emit-ctx` overflow the stack in all three modes (`refusals/pcycle.pd`,
  exit 134, debug build). BT0 / BT1.
- **U1 (settled).** Pd's `delread~` clamps a delay below one block only when it is sorted before its `delwrite~`; sorted after, it
  reads the writer's same-tick samples down to a lag of 0 (`src/d_delay.c:236-249`, `:284-285`; probe table in 2.2).
- **U2.** The block size a pdlang-built patch is called with on OWL; the Cortex-M4 time of an `N`-point transform (code size only
  was measured).
- **U3.** Whether any tutorial no-argument `block~` is later `set` (only morph~ and pvoc.live~ were inspected, both `set`).
- **U4.** Pd's multichannel signals (`CLASS_MULTICHANNEL`, `src/d_fft.c:156-164`, `:235`, `:311`): pdlang's signals are mono, so only
  one channel is designed.
- **U5 (settled, BT4).** The pd-mode flattening keeps the `inlet~` / `outlet~` boundary objects of a sub-patch as hvcc's S5
  flattening does: they are nodes `SUB_BASE * k + i` named `@let inlet~` / `@let outlet~`, the parent's wires end at them and
  the canvas's own wires start there. A region reads the sub-patch's lets as its unit's ports (`Shape::ins` / `outs` in node
  order) and drops no node.
- **U6.** The census counts boxes by text; an FFT class typed with a `$1`-built name or created by a message is not seen.

## 8. Control-side units: `print~`, `bang~`, `vsnapshot~` (spike)

Status: design and measurement only; no compiler file changed. Three vanilla classes act on the control side at a tick
(`print~` posts the tick's samples, `bang~` bangs once per tick, `vsnapshot~` reads a stored block at a message's offset).
pdlang files are as the tree stood when this section was written; Pd files are cited as `src/<file>.c` of Pd 0.56-5 (`f009fd8d`,
`sh tests/tools/pd_src.sh`), every cited line opened. Measured against libpd (`plibpd.py --mode libpd`, 48 kHz, 94 host blocks
of 512, plus `pd_io_driver` runs at host blocks 512 / 64 / 37 / 480 for host messages), 24 probes; the probes, specs, traces,
the scripts and the commands are kept with the spike, outside this tree (`probes/`, `traces/`, `hostrun/`, `scripts/`,
`commands.txt`; `census3.out`). pdlang refuses all 24 rows today (`plibpd-libpd.log`: the three classes' refusal texts of
`crates/pdlang-front/data/vanilla-0.56-5.tsv` lines 187, 233, 234, and "patch has no dac~ node" for a probe with no `dac~`), so every
measurement is libpd's; a pdlang-mode column is **unrun** (nothing to render). hvcc mode is unchanged by everything below
(`bang~` is lowered there as a bang per `process()` call, `queue_libs.rs` `LIB_BANG`; `print~` and `vsnapshot~` stay refused
there: hvcc rejects the classes).

### 8.1 The answer

| Class | Pd rule | Where the effect lands (measured) | Mechanism | Build |
|---|---|---|---|---|
| `bang~` | `d_misc.c:97-112`: perform `clock_delay(x_clock, 0)`; the clock's tick is `outlet_bang` | at the next tick start, before that tick's samples: **not** mid-chain | a signal-less per-tick clock kernel on the run-time queue (the `tabplay~` done bang with its condition always true) | CT1, first |
| `vsnapshot~` | `d_ctl.c:535-577`: perform copies the tick's block and stamps `x_time`; a bang reads that block at `(now - x_time)` samples | the previous tick's block at the message's own sample offset in its tick; a host message: index 0 | a signal-to-queue edge as `snapshot~` has, with a published 64-word block and one new `QE` | CT2 |
| `print~` | `d_misc.c:22-85`: a bang or float arms a count; perform posts the 64 samples | the tick's end, after every control line of that tick | a signal-to-queue kernel that posts through a new host hook | CT3, built |

None is a block unit (8.3). `print~` is the only one that needs a new host-facing entry, the string hook
`pdlang_host_print_str` (8.2).

### 8.2 Per class

#### `bang~`

- **Pd rule.** `bang_tilde_perform` (`d_misc.c:97-102`) is `clock_delay(x->x_clock, 0)`; the clock calls `outlet_bang`
  (`:109-112`). `clock_delay` sets the clock to `pd_systime + 0` (`m_sched.c:113-119`) and during `dsp_tick` `pd_systime` is the
  tick end `A` (`:386-389`), so the clock runs in the next `sched_tick` (`:365-377`) with `systime = A`: the bang is a control
  message at the next tick start, exactly as `threshold~` and `env~` (rule S, section "`env~` / `threshold~` -> control as
  built" of `docs/DESIGN-pd-ticks.md`) and the `tabplay~` done bang. The task statement's "from its place in the DSP chain, so
  downstream control runs mid-chain" is **not** what Pd does; the perform only sets a clock.
- **Measured** (`traces/p246ba_first` .. `p246bf_block256`; `p246b*`):
  - `ba_first`: `bang~ -> print B` posts `@1.333 B: bang`, `@2.667`, ... one per tick, 751 lines, the last `@1001.333`: tick 0
    runs DSP, its bang is stamped `A_1` and runs in tick 1's clock phase; tick 751's bang would run after the render ends.
  - `bb_loadbang`: `@0.000 lb: bang` (loadbang) precedes the first `bang~` line `@1.333`.
  - `bc_dsptoggle`: `del 10 -> [; pd dsp 0(`: the last bang is `@9.333`, none `@10.667`; `del 20 -> [; pd dsp 1(`: the first bang
    after is `@21.333`, the tick after the one that turned DSP on.
  - `bd_snaptab`: the sixth bang (`@8.000`, tick 6's start) bangs a `snapshot~` and a `tabwrite~` of one `phasor~` ramp
    (sample `n` has the value `n / 4096`): `snapshot~` prints 0.0935059 = 383 / 4096, the last sample of tick 5; `tabwrite~`,
    armed in the same clock phase, records tick 6 (`arr[0] = 0.09375` = 384 / 4096). So a bang~ is delivered after the last
    tick's samples and before this tick's: control it reaches reads the tick that just ended, and a table it arms records the
    tick that follows.
  - `be_two`: two `bang~` in one tick: `b2` (created second) before `b1`, every tick: the clocks run in DSP order, which Pd
    sorts last-created first (`print~` agrees, below); `lower::delay::pd_dsp_order` already gives that order to `env~` /
    `threshold~` / `tabplay~`.
  - `bf_block256`: a `bang~` in a canvas with `block~ 256` bangs every 4 ticks (`@1.333`, `@6.667`, `@12.000`, 188 lines): the
    clock follows the canvas's block period. A reblocked canvas is refused (BT4) before this matters.
- **Smallest mechanism.** A per-tick clock kernel, no signal read, no state cell, no host hook: `QBang { node, target }`
  (`queue.rs`, beside `QTabDone` `:359`), `SigCtl::Bang(k)` (`abi.rs:101`) and `build_pd_bang_kernel(base, x, ts)`, which at the
  tick's last sample calls `pd_queue_now` (`queue_init.rs:1907`) for the target that bangs the outlet's downstream
  (`build_pd_tabpdone_kernel`, `queue_init.rs:2456-2534`, minus its `fired` cell). The call runs in `pd_sigctl_order`
  (`abi.rs:1495`), Pd's DSP order, so the clocks of one tick queue in Pd's order. One node per `bang~` is added to the queue
  capacity (`build_queue.rs:2288`).
- **A node with no signal edge.** A `bang~` is never reached by the walk of `build_plan` or by a `sig_*` tree, so the resolver
  must instantiate it (a constant-zero root) and `pd_dsp_order` / `pd_order_src` (`delay.rs:574`, `:671`) must place it:
  this is the same "sink with no signal outlet is always instantiated and ordered" rule `docs/DESIGN-externals.md` 2.5 asks
  of `avg~`. CT1 builds it for a kernel; DE3 builds it for a unit.
- **Files** (the precedent, the done-bang of `tabplay~`, was 14 files: 6 in the control crate, 8 in codegen, 2 of those test
  files): control `queue.rs`, `build_queue.rs` (a `bq_bang_targets` beside `bq_tabpd_targets` `:1832`; `bq_probe_cells` `:1355`;
  capacity `:2288`), `qsim.rs` (`bangs_plan` beside `tabpd_plan` `:102`), `plan.rs` and `params.rs` (the queue entry,
  `c64_queue_entry` `params.rs:1520`, `pd_sigctl_src` `:1041`: a `bang~` is a control source; and the sites that list the
  signal classes with a control outlet, `params.rs:765`, `:782`), `desugar.rs` (the six `"snapshot~" | "threshold~" | "env~"`
  sites, `:543`, `:652`, `:775`, `:912`, `:1062`, `:1161`), `classes.rs` (`:802`: the pd modes stop skipping the class),
  `msg.rs` (`:65`: its refusal text keeps hvcc's), `control.rs` (`:232` re-export);
  codegen `queue_init.rs`, `abi.rs`, `build.rs` (`bgm_pd_sigctl_order` `:1298`; the `unsupported` list of `bgm_units`
  `:3823-3849` gains `bang~`), `delay.rs`, `eval/tabsig.rs` (`:211`, `:413` already name `bang~` a control outlet). No
  `unit_class(` caller (`build.rs:998`, `delay.rs:641`, `:659`, `resolve.rs:165`, `:521-522`, `unit.rs:291`) and no `QStmt`
  file changes: a bang~ target's body is the existing propagation of a bang.
- **Stays refused.** `bang~` in a patch with a block unit (the cut names it in `bgm_units`; `env~`, `threshold~` and
  `snapshot~` are built there as last-segment sinks, 2.2); in a reblocked or `switch~` canvas (the first is refused by `block~` already, the
  second was not measured); a `; pd dsp 0` / `dsp 1` toggle is not handled by the control crate (`git grep` finds no `dsp`
  message there), so the measured stop and resume of `bc_dsptoggle` has no pdlang counterpart. hvcc mode keeps its once-per-
  `process()` bang.
- **pdlang-mode host messages (Q1).** None: a `bang~` reads no host message and its bang is queued at the tick end in both pd
  modes, as `threshold~`'s (`docs/DESIGN-pd-ticks.md` "pdlang mode ... Unchanged"). The patch is not a unit patch, so section
  2.3 does not apply.

#### `vsnapshot~`

- **Pd rule.** `vsnapshot_tilde_perform` (`d_ctl.c:535-546`) copies the tick's block into `x_vec` and sets `x_time =
  clock_getlogicaltime()` = `pd_systime` = the tick end `A` during `dsp_tick` (`m_sched.c:147-150`, `:386-389`) and
  `x_gotone = 1`. `vsnapshot_tilde_bang` (`:563-577`) outputs `x_vec[idx]`, `idx = (int)(clock_gettimesince(x_time) *
  x_sampspermsec)` (`m_sched.c:156-159`: `(pd_systime - x_time) / TIMEUNITPERMSEC`, `x_sampspermsec = sr / 1000` as a binary32,
  `d_ctl.c:559`) clamped to `0 .. n - 1`, or `0` while `x_gotone` is 0. A message handled in tick `j` has `pd_systime = s`, its
  own exact time (`m_sched.c:372-373`), `A_j <= s < A_(j+1)`; the block in `x_vec` is tick `j - 1`'s, stamped `A_j`. So the
  object returns **the previous tick's block at the message's own offset inside its tick**, not "the value at the sample the
  message arrives in the current tick".
- **Measured** (`p246va_load` .. `p246vg_dspoff`; `hostrun/vf`): the signal is a `phasor~` ramp, sample `n` = `n / 4096`.
  - `va_load`: a bang from `loadbang`: `@0.000 V: 0` (`x_gotone` is 0, no tick has run).
  - `vb_metro`: `metro 1`: the first two bangs (`@0.000`, `@1.000`) print 0 (before the first DSP stamp), then every line is
    `block(j - 1)[floor((s - A_j) * 48 / 14112)]`: `@2.000` 0.0078125 = sample 32 of tick 0 (offset 0.667 ms = 32 samples).
    `scripts/check_vsnap_rule.py` evaluates the rule in Pd's own arithmetic (f64 time, binary32 tick, binary32
    `sr / 1000`) on 1003 `metro` lines, 3 `del` lines (10.2, 10.5, 11.9 ms: samples 425, 440, 507 = offsets 41, 56, 59 of the
    previous tick) and 2 `t b b` lines: **0 mismatches**.
  - `vd_two` / `ve_vs_snap`: two bangs in one tick read the same value (430); a `snapshot~` on the same bang returns the last
    sample of the tick before (447), `vsnapshot~` the sample at the offset (430).
  - `vf_host`: a host bang at a block start (`send vb`, host blocks of 512) reads index 0 of the previous tick (samples 1472,
    1984, 448 = 4544 mod 4096). `hostrun/vf`: host bangs at samples 1061, 1100, 2112, 3172 with host blocks 512 / 64 / 37 /
    480: libpd delivers each at a tick boundary decided by its host block (the first bang at `@21.333` at 512 and 64, `@22.667`
    at 37, `@20.000` at 480) and the value is always index 0 of the tick before (960 / 1024 / 1024 / 896 for the first bang at
    512 / 64 / 37 / 480), so the value depends on the host block size, not on the sample the host asked for.
  - `vg_dspoff`: after `; pd dsp 0` a bang returns index 63 of the last block that ran (`@20.000`: 0.0466309 = sample 191, tick
    2): the clamp. (The rule script does not model DSP off, so that one line mismatches by construction.)
- **Smallest mechanism.** A signal -> queue edge with `snapshot~`'s shape (`pd_snap_msg`, `qsim.rs:691`: a bang is a `Let` of
  a cell load and the float leaves the outlet in the same dispatch, depth first) and these differences: the kernel writes a
  64-word **stage** one sample per call and publishes it (copies it to a 64-word **held** block) at the tick's last sample; the
  bang loads `held[idx]` through a new `QE::PdVSnap(held)` beside `QE::PdTimer` (`queue.rs:70`, lowered at
  `queue_gen.rs:936` from the same `QP_CUR` cell), `idx = (int)((cur - A) / 14112 * (double)(sr / 1000.0f))` clamped to 0..63,
  `A` the queue's `QP_A` (`q_pd_now`, `queue_init.rs:683`: the last tick end, which is `x_time` while a tick's clocks run).
  The held block is zero before the first publish, so `x_gotone` needs no cell. Publishing (not reading the stage) keeps the
  value the previous whole tick's for a message delivered mid-tick in pdlang mode. The kernel reuses the `pdlang_qsnap<k>` call
  slot (`abi.rs:1464-1485`, `build.rs:1267-1291`) through a field on `QSnap` (`queue.rs:336`), so `abi.rs` does not change;
  the 128 cells sit in the queue block (below the 256-word block rule of `lower/rt.rs`).
  In libpd mode a host message has `cur = A`, so idx is 0, as measured; in pdlang mode, see E2.
- **Files.** control: `queue.rs` (`QSnap` field, `QE::PdVSnap`), `qsim.rs` (`pd_vsnap_msg`), `build_queue.rs`
  (`bq_snap_targets` `:1764-1790`), the class tables that list `snapshot~` (`classes.rs:287`, `:348`, `:559`; `desugar.rs:543`,
  `:652`, `:775`, `:912`, `:1062`, `:1161`; `params.rs:765`, `:782`, `:1090`; `plan.rs:1110`, `:1343`; `msg.rs:65`),
  codegen `queue_init.rs` (`build_snap_kernel` `:2540` gains the block branch), `queue_gen.rs`, `build.rs`, `delay.rs:671`
  (`pd_sigctl_src` family). Adding a `QE` variant touches every file that matches on `QE`: the nine of `git grep -ln
  'QStmt::StoreAt\|QE::CellAt' crates` (`queue_gen.rs`, `bag.rs`, `bounds.rs`, `build_queue.rs`, `qsim.rs`, `queue.rs`,
  `range.rs`, `t4.rs`, `text.rs`). No new `QStmt`, no `unit_class(` caller.
- **Stays refused.** The timed (static) path (`timed.rs:1067` handles `snapshot~` there; a `vsnapshot~` forces the queue
  entry, as an `env~` does); a patch with a block unit; a reblocked or `switch~` canvas (not measured: `x_n` and `x_vec` follow
  the canvas's block, `d_ctl.c:550-558`); a message other than `bang` (Pd has none: a float is the main signal inlet's scalar,
  which `insert_binop_vars` already makes a message-fed `sig~`).

#### `print~`

- **Pd rule.** `print_bang` sets `x_count = 1`, `print_float` sets `x_count = (int)max(f, 0)` (`d_misc.c:57-66`; the float
  method overrides the main signal inlet's scalar); `print_perform` (`:22-49`), when `x_count` is set, posts `name:` (the
  creation argument, else `print~`; `:71`), then the block as rows of 8 values, each `%.4g` followed by two spaces, and
  decrements `x_count`. The posts go through `startpost` / `endpost`, so libpd's print hook receives them as separate
  lines. Multichannel input prints a `channel N:` line per channel (`:34-38`; pdlang's signals are mono, U4).
- **Measured** (`p246pa_one` .. `p246pk_host`; each print~ is 9 lines: `A:` and 8 rows):
  - `pa_one`: `del 10 -> print~ A` (the ramp): nine lines `@10.667`, the first value 0.1094 = sample 448 (tick 7's start): the
    block of the tick in which the bang was handled, stamped with that tick's end `A_8`.
  - `pb_twosame` / `pj_rearm`: two bangs in one tick print once; a bang re-arms to 1, not +1 (`4` at tick 7, a bang at 12.5 ms:
    three prints, ticks 7, 8, 9, not four); `pc_twotick`: two bangs in two ticks print twice (`@10.667`, `@21.333`);
    `pd_float3`: the float `3` prints in three consecutive ticks (`@10.667`, `@12.000`, `@13.333`).
  - `pe_unnamed`: `print~:` as the header; `pf_silent`: an armed `print~` with nothing connected prints 64 zeros (`0  0 ...`).
  - `pg_order`: `t b b b` into `print before`, `print~ A`, `print after`: `before` and `after` (`@10.000`) both precede the
    `print~` lines (`@10.667`); `ph_next`: a control print at 10.2 ms precedes, one at 11 ms follows; control prints carry
    their message's own time `s`, `print~` the tick end.
  - `pi_dsporder`: three `print~` armed by one bang post `C`, `B`, `A`: last-created first, as `bang~` and Pd's sort.
  - `pk_host`, `hostrun/pk`: a host bang prints the control `print` at the tick boundary libpd delivers it and the `print~`
    block one tick later (`@22.667` / `@24.000` at host block 37, `@21.333` / `@22.667` at 512 and 64, `@20.000` / `@21.333` at 480).
- **Mechanism, as built.** A signal -> queue kernel on the `snapshot~` / `vsnapshot~` call slot (`QSnap::print`, the label;
  `build_print_kernel`): one count cell (a message's `Store` of 1 for a bang, of the float itself for a float, from the
  dispatch body: no new `QStmt`; the kernel reads the cell as Pd's `int`, `fptosi.sat`, so a negative, a fraction below 1
  and a NaN arm nothing and 2^31 saturates), a 64-word stage written one sample per call (0 when no signal reaches the
  inlet: a message-only `print~` posts zeros, `p260f_silent`) and the text buffer; at the tick's last sample, if the
  count is above 0 the kernel decrements it, builds the text and calls the host hook with the tick end `ts` (the
  kernel's `ts` is this sample + 1, the stamp the traces carry: 512 for `@10.667`). It posts from the signal side, not
  from a dispatch, so it lands after every control line of its tick, as measured. The call order of several `print~` is
  Pd's DSP order (`pd_dsp_order_tab`, applied to the `print~` call slots only), so they post last created first. The cells
  are not initialised (the stage is filled before it is read). A signal-only `print~` builds (it never posts), one with
  neither a signal nor a message is refused.
- **The host hook** (E1, 8.6). The existing hook `pdlang_host_print(ctx, label, ts, atoms, n)` is formatted by
  the host as `label: atoms`, with `%g` for a float (`tests/tools/pdlang_param_shim.c`): no label-less row and no `%.4g` with two
  spaces. A line-exact trace needs `print~`'s nine lines, so there is one new host-defined import, **`void
  pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s)`**, declared on first use like `pdlang_host_print` (a
  patch without `print~` gains no import and no host breaks) and never prefixed (STATE-ABI hooks rule). The module builds the
  nine lines in its own text buffer (no allocation) and the host only emits them; the harness shims print each line as
  `[@ <ms>] <line>`. The printf-like fallback (the host formats a float array) is not used.
  - **In-module formatter, measured.** The compiler emitted no text formatter before: the control `print` path
    (`print_call_args`) hands the host atoms and the host formats them (`%g`, above), so a `%.4g` kernel in IR is new code.
    `lower/fmt_g.rs` builds it (`fmt_g4_fn`, called by the `print~` kernel): an internal `i32 (ptr dst, float v)` that writes glibc's
    `snprintf("%.4g", (double)v)` text, no NUL, at most 10 bytes. Exact integer arithmetic only (a 160-bit big number in five
    32-bit limbs, 14 shift-subtract steps, round half to even on the exact binary value), no `double`, no libc / libm, no
    division wider than 32 bits, no allocation; its one constant is the 56-byte table of `5^0 .. 5^13`. Measured:
    all 2^32 bit patterns (NaNs included) equal glibc's text byte for byte, 0 mismatches in 434.6 s on 4 threads
    (`cargo test -p pdlang-codegen --release fmt_g4_exhaustive -- --ignored`). The -O2 function holds no `double`, calls
    only integer intrinsics that lower inline (`llvm.abs.i32`, `llvm.fshl.i32`, `llvm.umin.i32`, `llvm.usub.with.overflow.i32`),
    and its thumbv7em (cortex-m4), wasm32 and x86-64 objects have no undefined function symbol (`llvm-nm -u`; wasm32 lists the
    linker's own `__stack_pointer` global, the limb arrays live on the shadow stack). Size as an -O2 object: thumbv7em `.text`
    2228 B (776 instructions, helpers inlined) + `.rodata` 56 B; wasm32 `CODE` 2765 B + `DATA` 62 B; x86-64 `.text` 3805 B +
    `.rodata` 264 B. Native speed: 272.5 ns per call over 10^7 random patterns (glibc's `snprintf`: 163.0 ns on the same
    patterns). The instruction count of the longest thumbv7em path is not measured (the image has no Arm emulator).
  - **Cost of a `print~`, as built.** The same queue patch (`phasor~ -> dac~`, `loadbang -> del 10 -> print`, an idle
    `r pin -> print`) with and without one `print~` (fed by the `phasor~`, banged by the `del`), `-fcompat=pdlang`:
    thumbv7em (cortex-m4) `.text` 5978 -> 8718 B (+2740) and `.rodata` 49 -> 105 B (+56); wasm32 `CODE` 7703 -> 10687 B
    (+2984) and `DATA` +65; x86-64 `.text` 5963 -> 11019 B (+5056) and `.rodata` +636; `-fcompat=libpd` thumbv7em +2688 B
    `.text`. `llvm-nm -u` of both thumbv7em objects differs by one symbol, `pdlang_host_print_str` (the `__aeabi_memclr4` and
    `__aeabi_d*` helpers are in both, from the queue and the sample-clock arithmetic; wasm32 lists the linker's
    `__stack_pointer`, which the limb arrays of `fmt_g4` need). The text and stage are 260 queue cells for a one-byte
    label (1040 B in the hot block: a `print~` patch's `pdlang_block_info` is still one block, 8608 -> 9680 B here).
    Native speed: an armed tick (64 values, 522 bytes) takes about 8.0 us (-O2, a hook that counts) in both pd modes; an
    unarmed `print~` adds about 18 ns to the 53 ns of a 64-sample tick of `phasor~ -> dac~`. Verdict: about 2.7 KB of flash on Cortex-M4 (the formatter is 2.2 KB of it) for a debug-print object
    that exists only in a patch that uses `print~` (a patch's `.text` is 28-60 KB in the FascinationMachine rows of
    `OWL-PROFILING.md`).
- **Files.** control: `queue.rs` (`QSnap::print`, the cell constants, the reference machine's `run_print`), `qsim.rs`
  (`pd_print_msg`), `build_queue.rs` (cells, the dsp-message refusal), `params.rs` (`q_print_class`, `q_print_label`,
  `q_snap_node`), `classes.rs` (the shape, argument and label refusals), `plan.rs` (the queue entry); codegen `queue_init.rs`
  (`build_print_kernel`), `abi.rs` (the kernel's ctx argument), `build.rs` (the call order of several `print~`, the named
  block-unit refusal), `rt.rs` (the hook's declaration), `fmt_g.rs`; `driver/header.rs` (the hook list of `-emit-header`);
  `tests/tools/pdlang_param_shim.c` and the other hosts' shims; the probes `p260a_one` ..
  `p260o_override` (rows of `tests/cases/vanobj.mk`).
- **Stays refused.** Multichannel (a `channel N:` line per channel); a patch with a block unit; a reblocked or `switch~` canvas
  (not measured); a `; pd dsp` message in the patch; a message other than a bang or floats; a creation argument Pd refuses (a
  float other than 0: libpd posts `bad arguments for message 'print~' to object 'objectmaker'` and `couldn't create`) and a
  label of more than 64 bytes; `print~` in hvcc mode.

### 8.3 Why none of the three is a block unit

A unit (sections 2.2 and 2.5) is the cut of the tick into segments around a block-rate call whose result is a signal; its
price is a segmented tick (host calls of other lengths staged, BT6, and 64 frames late with `adc~`; host messages at tick start, Q1) and the refusal of
the signal -> control kernels a cut tick does not carry (`vsnapshot~`, `print~`, `bang~`; `env~`, `threshold~` and the queue's
`snapshot~` are last-segment sinks, 2.2). Making a class a unit would put that price on a patch that
needs none of it. The three need no cut: `vsnapshot~` and `print~` read one signal sample at a time and publish at the tick's
last sample, inside the fused loop where `snapshot~`, `env~` and `threshold~` already do; `bang~` reads no signal. The unit
body (`UnitCall`, `unit.rs:49-58`) also has no way to post text or to queue a message, so a unit route would need the
same host hook and `pd_queue_now` this section needs anyway. No `match` on a unit body exists to change (`UnitClass.body` is a
function pointer called at `unit.rs:523`) and none of the `unit_class(` callers (seven lines in four files, listed in 8.2) changes. Q1 (section 7) is not
triggered; a patch holding both a block unit and one of these classes is refused by name through the `unsupported` list of
`bgm_units` (`build.rs:3823-3849`), so no pdlang-mode timing changes for it. Carrying the kernels across segments (the kernel
calls only in the last segment) is a possible later step, needed only for a patch that combines them with `fft~` or a reblocked
canvas (ELSE's `pvoc.live~` is one: `bang~` inside `block~`); it would then take Q1's tick-start rule.

Host messages in pdlang mode (sample-accurate): `bang~` and `print~` need nothing (`print~`'s armed
count is read at the tick's last sample, so a bang at sample `m` of tick `k` prints at tick `k`'s end; libpd delivers the same
host bang at a boundary its host block decides, so the print can fall in the same tick (host block 512, `pk_host`) or a tick
later (host block 37), the effect `docs/DESIGN-compat.md` lists for every host message). `vsnapshot~` is the one
object whose output depends on the message's sample: E2.

### 8.4 Relation to `QStmt::ExtCall` (`docs/DESIGN-externals.md` 1.2, 2.6, 2.7)

Two designs, one shared primitive. The primitive is **a perform-time clock queued at `A` in Pd's DSP order**:
`pd_queue_now` called from a per-sample kernel slot in `pd_sigctl_order` (`build_pd_tabpdone_kernel`), which section 2.7 of
the externals design names for `clock_delay(c, 0)` from `perform` (`peakamp~`, DE7), plus the rule that a node with no signal
edge is still instantiated and ordered (2.5). CT1 builds exactly that and nothing else. What CT1 does **not** share: `QStmt::ExtCall`,
the callback table and the externals runtime, which belong to a method called from the queue and an outlet that re-enters it; `bang~`'s
body is the existing propagation of a bang. So the control seam of the externals design (DE5) is unaffected by CT1-CT3, and the first externals
compiler task (DE3, the signal seam) reuses nothing of them; DE7 (clocks) shrinks, because the slot, the clock-at-`A` call and
the signal-less ordering already exist and are tested. Nothing in this section depends on the externals design being built.

### 8.5 Build plan

The precedent for CT1's file count is the `tabplay~` done-bang (14 files, 891 changed lines, 355 of them tests). Each step
is built and checked on its own: one topic, at most five checks, the probes (at
least 8 per `p<digits>` prefix, the measured ones of 8.2 are the starting set; a probe with no signal path to a sink also
needs the `[r pin]` and `[*~ 0]` carrier of `AGENTS.md` section 6, and a `dac~`), the files it changes. Every step runs
`python3 tests/tools/check_layers.py`, `ci/gate.sh quick`, the probes as rows of the `tests` leg in both pd modes
(`tests/cases/vanobj.mk`, the patches in `tests/patches/vanobj/`), `plibpd-gate`, `fmpd-gate` (queue cells
are added) and an irdiff of the default rows in hvcc mode, **0 differing rows** (a patch without these classes emits today's
IR; hvcc mode lowers none of the three differently).

Order: **CT1, CT2, CT3**, one after another. CT2 does not need CT1's code, but both edit `queue.rs`, `build_queue.rs`, `qsim.rs`,
`classes.rs` and `desugar.rs`, so they are not built in parallel. CT3 needs decision E1 and CT2's stage kernel.

**CT1: `bang~`, the cheapest first build.** Pd rule `d_misc.c:97-133`, `m_sched.c:365-390`. Files: the control and
codegen files of 8.2 "Files", `docs/STATE-ABI.md` (one queue node per `bang~`), `docs/STATUS.md`, `docs/OBJECTS.md`
(regenerated), `crates/pdlang-front/data/vanilla-0.56-5.tsv` (row 234), the probes, `ci/run.sh`, a new test file
`crates/pdlang-codegen/src/lower/bang_tilde_tests.rs`. Checks: (1) `bang~` lowered in libpd and pdlang mode on the run-time queue,
hvcc mode keeps its lowering unchanged; (2) every probe inf dB / silent with a line-exact trace in both pd modes at host blocks
64, 512, 37; (3) the kernel's order against `env~`, `threshold~` and a second `bang~` in one tick is Pd's; (4) a `bang~` in a
patch with a block unit, in a reblocked canvas or beside a `; pd dsp` message is refused by a text naming it; (5) `ci/gate.sh quick`,
the form row and `docs/STATUS.md` moved, irdiff hvcc 0 rows. Probes (`p<n>`): `a_first` (751 bangs), `b_loadbang`, `c_snaptab` (the
sixth bang: snapshot~ and tabwrite~), `d_two` (b2 before b1), `e_envorder` (bang~ and `env~` created in both orders),
`f_throrder` (with `threshold~`), `g_del` (bang~ into `del 0` and `del 1`), `h_hostblock` (the same patch at host blocks 37 / 480),
`i_unit` (refused with an `rfft~`), `j_block` (refused in `block~ 256`).

**CT2: `vsnapshot~`.** Pd rule `d_ctl.c:510-594`, `m_sched.c:147-159`. Files: the control and codegen files of its
"Files" list, `docs/DESIGN-compat.md` (the pdlang-mode host-index row, if E2 is answered "formula"), `docs/STATE-ABI.md` (128
queue cells per `vsnapshot~`), `docs/STATUS.md`, `OBJECTS.md`, `vanilla-0.56-5.tsv` (row 187), probes, `ci/run.sh`. Checks: (1) a `bang`
into `vsnapshot~` (inlet 0 signal, outlet a float) lowered on the queue in both pd modes, the timed path refused by name;
(2) `check_vsnap_rule`-style unit test: the `QE` against Pd's arithmetic over the 1003-line `metro 1` set at 48 kHz and a 44.1 kHz
set (binary32 `sr / 1000` is inexact there), 0 mismatches; (3) every probe inf dB with a line-exact trace in both pd modes,
including host bangs at host blocks 512 / 64 / 37 / 480; (4) the three refusals named (block unit, reblocked canvas, a message
other than a bang that is not a float); (5) `ci/gate.sh quick`, irdiff hvcc 0 rows, `fmpd-gate`. Probes: `a_load` (0), `b_metro` (1 ms),
`c_del` (10.2 / 10.5 / 11.9 ms), `d_two`, `e_vs_snap`, `f_host` (block-start host bangs), `g_dspoff_refused`, `h_float_scalar`
(a float into the signal inlet), `i_44k` (44.1 kHz), `j_hostoffset` (host bangs at 1061 / 1100 / 2112 / 3172, host blocks 37 / 480).

**CT3: `print~`. Done:** built as 8.2 describes, with the string hook `pdlang_host_print_str` (E1 answered yes). Pd rule `d_misc.c:11-85`. Files: as `print~`'s "Files" list, `docs/STATE-ABI.md` (the new
hook, the count cell, the 64-word stage), `docs/USER-GUIDE.md` (a host that links a patch with `print~`), `docs/STATUS.md`,
`OBJECTS.md`, `vanilla-0.56-5.tsv` (row 233), probes, `ci/run.sh`. Checks: (1) `print~` (bang, float, named, unnamed) lowered in both pd
modes, hvcc mode keeps the refusal; (2) the shim and `examples/` define the hook and format `name:` plus rows of 8 `%.4g` with two
spaces; every probe's trace line-exact vs libpd in both pd modes; (3) the kernel posts after the control lines of its tick and in
Pd's order across `print~`s; (4) a patch without `print~` links with no new symbol (`nm` over the default rows' objects); (5)
`ci/gate.sh quick`, irdiff hvcc 0 rows. Probes: the eleven `p246p*` rows of 8.2 (`a_one`, `b_twosame`, `c_twotick`, `d_float3`, `e_unnamed`,
`f_silent`, `g_order`, `h_next`, `i_dsporder`, `j_rearm`, `k_host`).

**Not scheduled: CT4, the kernels across a cut.** Only a patch with a block unit and one of these classes needs it; the sole
recorded one (`pvoc.live~`) also needs BT4, BT5 and `expr~`. Revisit with BT5.

What stays refused, and why: multichannel `print~`; all three in a block-unit patch, a reblocked canvas or a `switch~` canvas. Value: `bang~` 17 boxes in 11 ELSE files (3
abstractions, which also need `block~` / FFT: `bang~` alone lowers none), `vsnapshot~` 7 boxes in 3 tutorial files, OWL and
FascinationMachine none of the three (`census3.out`). The three close three rows of the vanilla inventory (`crates/pdlang-front/data/vanilla-0.56-5.tsv`); CT1 is the cheap one and the pathfinder for DE7.

### 8.6 Decisions and unknowns

- **E1.** A host hook for `print~` (8.2): a new host-defined import, or refuse by design. Decided: the import, as a
  string hook (`pdlang_host_print_str`), the module formatting the text. Built (CT3).
- **E2.** `vsnapshot~` for a host message in pdlang mode: the index of the message's own sample (the sample-accurate rule applied to
  Pd's formula, one code path, a deviation row) or index 0 (libpd's value, not sample-accurate). Recommendation: the formula.
- **U7.** All measurements are 48 kHz; `x_sampspermsec` is binary32 (`d_ctl.c:559`), inexact at 44.1 kHz, so CT2's 44.1 kHz set
  is the check. **Unrun:** 44.1 and 32 kHz; `print~` / `vsnapshot~` / `bang~` in `switch~` and reblocked canvases (only `bang~` in
  `block~ 256` ran); `vsnapshot~` after a block-size change (`x_gotone` reset, `d_ctl.c:550-558`); multichannel `print~`; a
  `print~` creation argument other than a symbol or 0 beyond libpd's refusal to create it.
- **U8.** `QP_A` at dispatch time equals Pd's `x_time` by the comment of `q_pd_now` (`queue_init.rs:681-683`); CT2's first step
  proves it with the 1003-line set before any other code.

## 9. Reblocking `switch~` and resampling `block~` (design)

Status: design and measurement; of the build steps, SW1, SW2, SW3, RS1, RS2 and RS3 are built (9.3); down-sampling is designed in 9.6 (steps DS1-DS3), all three built. A new section, not a subsection of 2.4: 2.4 is the cut of a
region, and both shapes below reuse that cut unchanged; what they add is a gate around the run (9.3, SW1-SW3) and a rate
change at the region's edges (RS1-RS3). pdlang files are as the tree stood when this section was written; Pd files are cited
as `src/<file>.c` of Pd 0.56-5 (`f009fd8d`, `sh tests/tools/pd_src.sh`), every cited line opened. Measured against libpd
(`tests/tools/plibpd.py --mode libpd`, 48 kHz, 94 host blocks of 512, a host `[r sw]` receive driven from an events file at tick
`8b` for host block `b`); 17 probes, every probe valid in Pd and every `pd.trace.txt` empty. The probes, the census script,
the ring model (`pdsim.py`, a line-by-line port of the `g_io.c` ring code) and the outputs are kept outside this tree
(`census/`, `probes/`, `analysis.txt`). Input of the switch probes: a counter `[sig~ 1] -> [rpole~ 1]` (sample `n` holds
`n + 1`); channel B of each probe is the same canvas as a plain `block~` (or the plain input).

### 9.1 Census

Sources: `tests/corpus/corpus.txt` (182 patches), the FFT corpus of the test fixtures (27 patches), heavylib 0.5.0 (whole
tarball), Pd 0.56-5's `doc/`, ELSE upstream. A row is a `switch~` that `switch.rs` `args_ok` (`:369`) refuses, or a `block~` /
`switch~` whose third argument is not 0 or 1. pdlang's refusals were listed box by box in both pd modes (identical).

| Source | Reblocking `switch~` | Resampling `block~` |
|---|---|---|
| `tests/corpus/corpus.txt`, FFT corpus | 0 | 0 |
| heavylib `hv.filters/spectrolog.pd` (and its copy in `hv.filters.sig/`) | `switch~ 4096 2`, driven by the abstraction's `inlet` and `[loadbang] -> [1(` | 0 |
| Pd `doc/` | `block~-help.pd`: `switch~ 4096 1 1 0` and `switch~ 4096` (dead GUIs, dead `set` boxes); `3.phase-vocoder.pd`: `switch~ 2048 4` (`[r $0-running]`, floats) | `J07`, `J08`: `block~ 1024 1 16`; `inlet-outlet-help.pd`: `128 1 2`, `32 1 0.5`; `samplerate~-help.pd`: `64 1 0.5` (no signal object, built today) |
| ELSE | `pvoc.freeze~`: `switch~ 2048 4` (floats via `sel` / `pipe`); tutorials: `switch~ 128` (dead), `switch~ 1` (dead), `switch~ 32768` (a **bang** at load) | `64 1 16` x6, `64 1 2` x1 |

No row builds once its `switch~` or its resampling alone is built: each has another refusal (a class outside the region set,
`tabwrite~`, `powtodb~`, a float into `phasor~`, ELSE classes, no `outlet~`). The phase vocoder's `pd fft-analysis` is the
closest: as a `block~ 2048 4` it passes the region's class check (`region.rs` `check`, `:1165`) and only "a message into a
reblocking `block~`" (`:1286-1297`) remains, its own on / off. Shapes of the resampling rows, with `R = 64 * up / down` the
inner samples per parent tick (Pd's `re_parentvecsize`): `N == R` (`1024 1 16`, `128 1 2`, `32 1 0.5`) 3 rows; `N < R`
(`64 1 16` six, `64 1 2` one) 7; `N > R` (`64 1 0.5`) 1. None has an overlap above 1.

### 9.2 Pd's semantics

**Chain layout.** `ugen_done_graph` adds the `inlet~` prologs (`d_ugen.c:1259-1273`) before `block_prolog` (`:1276-1280`),
the body, `block_epilog` (`:1333-1335`), then the `outlet~` epilogs (`:1339-1350`); `x_blocklength` / `x_epiloglength` are set
at `:1353-1357`. `period = calcsize * down / (64 * overlap * up)`, the inner rate `sr * overlap * up / down`, the phase
`(u_phase + offset) & (period - 1)` (`:1130-1158`).

**Off.** `block_prolog` (`:301-321`), when off or when the phase is not 0, jumps `x_blocklength` words: past the body, onto the
`outlet~` epilogs. So a switched-off reblocked canvas still runs both rings every tick: `vinlet_doprolog` (`g_io.c:198-218`)
keeps filling the inlet ring, and `voutlet_doepilog` (`g_io.c:480-493`) keeps reading **and zeroing** the outlet ring. Only
the body stops, and its state (filters, phases, tables) freezes. Measured: `psw_off40` (`switch~ 1024`, off at tick 40, on at
tick 72) plays the lag-960 output to tick 47 (the last run's tail), zeros from tick 48 to 79, and from tick 80 on equals
`block~ 1024` sample for sample: the inlet ring held the samples of the off span. `psw_state` (`phasor~ 700` in a
`switch~ 512`): after each on span the phasor resumes from its frozen value (A(n) = B(n - 512) in the first span, B(n - 2560)
after the second).

**On.** `block_float` (`d_ugen.c:263-274`), off to on, bashes the phase to `u_phase & (period - 1)`. For a power-of-two
period this is `slot mod period` of the region's tick counter. Measured: `psw_on8` (`switch~ 1024`, period 16, on at tick 8):
the first run is at tick 16, then identical to `block~ 1024`. `psw_n128` (`switch~ 128`, on from load) equals `block~ 128`,
latency 64 = N - 64. `psw_n16` (`switch~ 16`, below one tick) on / off behaves like the non-reblocking gate: zeros at once.
`psw_p3` (`switch~ 192`, period 3): `u_phase & 2` is no tick phase; runs fall on ticks 8, 11, ... against the `block~`'s 9,
12, ..., with a rotated window (a pass-through hides it: A equals B from tick 8).

**Overlap above 1.** `voutlet_perform` (`g_io.c:457-477`) adds into the outlet ring at a write head that it advances by the
hop **per run** and resets at the ring's end, and `voutlet_dspepilog` sets that head once, at DSP start, from the block phase
(`:631`, hop `:635-636`, read head `:641`). A run skipped while off does not advance it. Measured: `psw_ov4c` (`switch~ 1024 4`,
a cosine input, on late) puts the output 16 ticks early (tick 47, not 63) and folds the windows, A = 3x(n - 3008) +
x(n - 7104). `pdsim.py` matches Pd bit for bit on all eight switch probes; with the head tied to the tick (an unswitched
region's addressing, `reg.wr0` at the tick's slot in `region.rs` `emit` and `emit_cut`) it differs by up to 6.08 on
`psw_ov4c` and 6.00 on `psw_bangov4`, and stays exact on every overlap-1 probe.

**Bang.** `block_bang` (`d_ugen.c:276-296`) runs the body once, at once, from `x_chainonset`: no prolog, no epilog, the inlet
buffer read in storage order (not the time order of a due run). Measured: `psw_bang24` (`switch~ 1024`, a bang at tick 24 while
off) outputs ticks 17..23 then 8..16 of the input during ticks 24..38, tick 39 is 1984 samples old, then zeros; after on at
tick 48 it equals `block~ 1024`. `psw_n16`: a bang gives 16 samples at the start of the next tick (tick 40 holds 2497..2512,
then zeros) and leaves the inner read / write positions rotated by 16. `psw_bangov4` matches the model.

**Resampling.** The `inlet~` / `outlet~` method is a creation argument (`symbol2resamplemethod`, `g_io.c:20-27`: `hold` 1,
`lin` / `linear` 2, `pad` 0; inlet `:334-342`, outlet `:697`); with none (`-1`) it is `pad` under compatibility below 0.44
and `hold` otherwise (`:289-291`, outlet `:651-653`). Downsampling is always decimation, `in[0], in[D], ...`
(`d_resample.c:9-24`, `:140-143`); upsampling is `pad` (`:26-46`, one sample then zeros), `hold` (`:48-70`) or linear
(`:72-98`, `1 - frac` in double and a one-sample state). The inlet ring is `max(R, N)` long (`g_io.c:258`), hop
`period * R` (`:273`). Measured, outputs taken back at the parent rate:

| Probe | Shape | Output |
|---|---|---|
| `prs_up2` | `block~ 64 1 2` (two runs a tick) | `hold`: the input; `lin`: `(x[n-1] + x[n]) / 2` |
| `prs_up2b` | same | `pad`: the input (decimation takes the padded sample); `phasor~ 3000` inside: steps of 0.0625 per parent sample |
| `prs_dn2` | `block~ 64 1 0.5` (period 2) | latency 64; inside, `hold` `1 1 3 3 ...`, `lin` `0.5 1 2 3 ...` |
| `prs_dn2b` | `block~ 32 1 0.5` (one run a tick) | no latency; `hold` `1 1 3 3`, `pad` `1 0 3 0` |
| `prs_16x`, `prs_16xb` | `block~ 1024 1 16`, `block~ 64 1 16` | the input; `phasor~ 1000` steps 1/48 per parent sample (drift 4.8e-7 over the run) |
| `prs_128` | `block~ 128 1 2`, `block~ 256 1 0.5` | the input; the second with latency 448 = N * down / up - 64 |

### 9.3 Build steps

Each step is one task with its own rows (new suite families, both pd modes, exact; the prefixes `psrb_` / `prsm_` are free).

**SW1. `switch~` below one tick.** The canvas is a sub-tick unit (`region.rs` `sub_tick_n`, `:579`, `check_sub_tick`, `:1523`);
the `switch~` gate is the existing `lower_switches` gate (`switch.rs:506`, a hidden `sig~` flag, the `outlet~`s wrapped in
`Signal::Gate`), which `psw_n16`'s on / off matches. Files: `lower/switch.rs` (`args_ok`), `lower/unit/region.rs`. Rows:
`psrb_n16` (on / off), `psrb_n1` (`switch~ 1`, a pass-through and a `rpole~`). Refusal kept: any bang source
(`SWITCH_BANG_REFUSAL`, `switch.rs:339`, widened to the stateless case: the rotation of `psw_n16` is observable).

*Built.* `region::sub_tick_switch_n` takes a sub-patch `switch~ N` whose arguments `sub_tick_n` takes for a `block~` (`N`
a power of two below 64, overlap 0 / 1, up-sampling 0 / 1, offset 0). `lower_switches` checks its canvas as a plain
`switch~`'s (the class refusals, `SWITCH_CLASS_REFUSAL`, the delay-line shapes) and then as a
canvas below one tick (`check_sub_tick`, which takes the `switch~` box and skips the edges into it): a class either
refuses keeps its refusal, so the canvas holds the intersection (the generators and arithmetic, `lop~`, `rpole~`,
`cpole~`, `rzero~`, `czero~` and their reverses, `biquad~`, `samphold~`, `cos~`, `wrap~`, `clip~`, `line~`, `env~`,
`delwrite~` / `delread~`; a message-driven `osc~` / `phasor~` too, whose phase steps only while the flag is on,
`tests/cases/swphs.mk` `swm_m_sub16`, `swm_n_osc16`); a `tabsend~` there is refused by name (`SWITCH_SUB_TICK_TABSEND_REFUSAL`: its window of the
canvas's last run and the switch's hold are not modelled together). As in SW2 the box becomes a `block~` of its
arguments marked with a hidden `sig~` flag that takes its float sources (`switch_to_flag`), so every later pass sees a
canvas below one tick (`sub_tick_of_canvas`: its filters flush after each `N` samples, its delay lines take `N`), and the
flag gates the canvas's exits as a plain `switch~`'s (`Patch::switched`, `Signal::Gate`). Every source sends floats only
or is a host-only receive, whose host bang the control plan refuses at the call through the box's mark, as SW2's; any
other source is `SWITCH_BANG_REFUSAL`, also on a canvas with no state. A `bang~`, a `set`, a second `block~` / `switch~`,
and such a canvas in a region, in a `switch~` canvas or in a canvas below one tick keep their refusals
(`SWITCH_CLASS_REFUSAL`, `SWITCH_SET_REFUSAL`, `SWITCH_TWO_REFUSAL`, `region.rs` `check`, `SWITCH_NESTED_REFUSAL`,
`check_sub_tick`'s nest rule). Rows (`tests/cases/swreblock.mk`, exact and trace-exact vs libpd in both pd modes):
`psrb_sub16` (`switch~ 16` beside `block~ 16`, on at tick 8, off at 32, on at 72 by host floats into its receive),
`psrb_sub1` (`switch~ 1` through `[f]`, a `rpole~` and a pass-through outlet) and `psrb_sub16b` (off from load, a host
bang at tick 24 that the host expects refused, `!sw`, then on at tick 48). Measured with `tests/tools/plibpd.py` in both pd
modes, exact and line-exact: the same canvas holding `lop~`, `osc~`, `biquad~`, `phasor~` into `samphold~`, `rzero~`
into `cpole~` and `wrap~ -> cos~ -> clip~`; a `line~` ramped by host messages under `switch~ 8`; a `delwrite~` /
`delread~` pair; an `env~` printing; a plain sub-patch with a `rpole~` under `switch~ 4`.

**SW2. Region `switch~`, overlap 1, power-of-two period.** The `switch~` is the region's block box; its float sources feed the
hidden flag as today, taken into the region call as a gate tap (the precedent: `unit_gate_flag`, `switch.rs:251`, into
`UnitInst::gate_tap`, `unit.rs:261`, `:620-630`). In `region.rs` `emit` the run's branch becomes `due && flag`
(`:2398-2405`); the inlet store (`:2388-2394`) and the outlet read and zero (`:2540-2557`) stay unconditional, which is
`block_prolog`'s jump (9.2 Off). `ran_this_tick` (`:513`) takes the flag. No `Signal::Gate` on the region's `outlet~`s: it
would cut the tail that Pd plays (`psw_off40`, ticks 40-47). The phase needs no cell: `slot mod period` is Pd's bash
(`psw_on8`). `check` (`:1286-1297`) exempts the float sources into the `switch~` itself. Files: `lower/switch.rs`
(`args_ok`, `lower_switches`, `check_reblocking` `:494`), `lower/unit/region.rs` (`params` `:636-702`, `check`, `emit`),
`lower/unit.rs` (the region call, `:1554-1563`). Rows: `psrb_on8`, `psrb_off40`, `psrb_n128`, `psrb_state` (the probes of 9.2,
`switch~ 1024` / `128` / `512`). Refusals kept: a bang source (`psw_bang24`: storage order, and in `pdlang` no inlet buffer
read outside a due run), a run-time `set` (`SWITCH_SET_REFUSAL`, `:309`), a period that is not a power of two (`psw_p3`), two
`switch~` in a canvas (`SWITCH_TWO_REFUSAL`, `:311`).

*Built.* `switch::region_switch_n` takes a sub-patch `switch~ N` (`N` a power of two above 64, overlap 0 / 1, up-sampling
0 / 1, offset 0); `lower_region_switch` checks it with `region.rs` `check` (which skips the edges into the `switch~`
itself), renames the box to the region's `block~` with its arguments, and moves its float sources onto a hidden `sig~`
of the canvas, the flag, named in the box's body (`region_switch_flag`, read into `Shape::flag`). No gate tap: the
region's `emit` reads the flag's value cell (the queue's state word or the static schedule's cell) once at the region
call (`switch_on`) and branches on `due && on`; the inlet stores and the outlet read and zero stay unconditional. A
flag no message reaches is the constant 0 (9.5 "Dead drivers"). `ran_this_tick` is unchanged: a `bang~` inside such a
canvas is refused (`SWITCH_REGION_BANG_TILDE_REFUSAL`). Every source of the `switch~` sends floats only or is a receive
only the host sends to; any other is `SWITCH_BANG_REFUSAL`, whatever the canvas holds. Such a receive takes the host's
floats but no bang: the control plan finds the flag by the box's mark (`REGION_SWITCH_MARK`) and builds no bang arm
for a receiver that reaches it (`build_queue.rs` `bq_feeds_region_flag`), so its index word has bit 16 clear and a host
bang answers 0 at the call (docs/DESIGN-host-abi.md section 5, `host-kind-refused`), where Pd would run the canvas
once (9.4). The rule is per receiver: a `[r sw]` that also feeds other boxes loses its whole bang. Rows (`tests/cases/swreblock.mk`, exact and trace-exact vs libpd in both pd modes): `psrb_on8`, `psrb_off40`,
`psrb_off41` (off at tick 41, on at 73: the same output as `psrb_off40`, the next due ticks being 48 and 80),
`psrb_off48` (off at tick 48, on at 80, each a due tick: the run of tick 48 skipped, that of tick 80 made),
`psrb_n128`, `psrb_n128h` (`switch~ 128` off at tick 42 and on at 76, due ticks that are no 512-frame host block's
start) and `psrb_state` (`switch~ 256`, as its probe file has it); `psrb_bang24` (off from load) and `psrb_bangon` (on
from load), each a host bang at tick 24 that the host expects refused (`!sw`).

**SW3. Region `switch~` with overlap above 1.** SW2 plus a run counter per switched region, `reg<R>_runs`, advanced only by a
run; the outlet's add head is `(runs * hop + s) mod N` in `emit` and `emit_cut` instead of `wr0` at the tick's slot (9.2
Overlap). Unswitched regions keep the tick head (it equals the run head when no run is skipped). Files:
`lower/unit/region.rs` (`emit`, `emit_cut`). Rows: `psrb_ov4c` (the late-start cosine probe), `psrb_ov4` (counter input).
This is the phase vocoder's shape (`switch~ 2048 4`).

*Built.* `switch::region_switch_n` also takes overlap 2 and 4 when the hop `N / O` is at least 64 (`switch~ 1024 8` and
`switch~ 128 4`, hop 32, keep `SWITCH_ARGS_REFUSAL`, as `block~ N 8` is refused). `region::alloc` gives a switched region
with an overlap above 1 the cell `reg<R>_runs` (docs/STATE-ABI.md), its runs modulo `O`; `emit` reads it in the run's
branch, adds the outlets at `runs * hop` (in `emit_cut` too) and stores `(runs + 1) mod O`. The inlet stores and the
outlet read and zero keep the tick's slot (Pd's read head advances per tick). Every other region is addressed as before,
its IR unchanged. The bang, `set`, `bang~` and two-`switch~` refusals of SW2 hold at every overlap. Rows
(`tests/cases/swreblock.mk`, events: on at tick 8, off at tick 200): `psrb_ov4` (`switch~ 4096 4` beside `block~ 4096 4`,
the counter input) and `psrb_ov4c` (the same canvas on an `osc~ 1000`, beside the input itself), exact and trace-exact
in both pd modes; `psrb_ov4f` (`osc~ 1000` through `rfft~ -> rifft~ -> *~ 0.001` under `switch~ 1024 4`, the `emit_cut`
path), exact in libpd mode and 135.05 dB in pdlang mode (the binary32 transform, DESIGN-compat.md `fft-float`). With
the add head at the tick's slot instead, `psrb_ov4` measured 23.03 dB and `psrb_ov4c` -5.54 dB in libpd mode.

**RS1. Resampling, one run a tick (`N == R`).** The inner rate is `sr * overlap * up / down`; `rate_factor` (`region.rs:1147`)
is a `usize` of the overlap alone and becomes a ratio (callers `build.rs:2660`, `build.rs:3597`, `control/samplerate.rs:156`).
The inlet edge resamples the 64 parent samples into the R inner ones by the `inlet~`'s method, the outlet edge decimates
(9.2 Resampling); both need the `inlet~` / `outlet~` method argument, which pdlang drops today (the kept lets are renamed,
`pdparse.rs:653-664`). `lin` keeps one sample of state per inlet. Files: `lower/unit/region.rs` (`params`: lift `:692-697`;
`emit`), `lower/build.rs`, `lower/control/samplerate.rs`, `pdparse.rs`. Rows: `prsm_1024x16` (J07's shape, `phasor~` and a
counter), `prsm_32d2` (`hold`, `pad`), `prsm_128u2`.

*Built, up-sampling only.* `region.rs` `params` takes a sub-patch `block~ N 1 U` with `U` a power of two above 1 and
`N = 64 U` (`resampling`): its period is 1 (Pd's `calcsize / (64 overlap upsample)`, `src/d_ugen.c:1139-1140`) and
`Shape::up` holds `U`, so `Shape::overlap` stays 1 and `Shape::rate` is `O U`. `rate_factor` returns that rate (still an
integer: down-sampling is not built), which the constant steps, the 1-word bound and the filter coefficients of
`build.rs` and the signal-frequency step scale of `emit` take; `samplerate~` needed no change (`samplerate.rs` already
multiplies the canvas factors, and prints 96000 in `prsm_128u2r`). Such a region keeps its slot at 0: each tick
`resample_ins` writes all `N` words of every `inlet~` ring from the tick's 64 samples by the inlet's method
(`Resample`, read from the kept let's arguments, which the front end keeps), the run reads and adds from word 0, and
`decimate_outs` copies word `U j` of each `outlet~` ring to sample `j`, then zeros the ring. So the output has no
latency. `lin` is exact: the image's `-ffast-math` `upsampling_perform_linear` computes the fraction as `(n + 1) *
(1 / U)` (exact for a power of two), the binary32 product `frac * b` widened to binary64 and added to
`(double) a * (1.0 - frac)`, one rounding to binary32, and `b + 0.0` where the fraction is whole; the region emits
those operations, and its previous-tick sample is one more word of the ring (`reg<R>_in<E>` has `N + 1` words for a
`lin` inlet, docs/STATE-ABI.md). A `line~` in such a canvas is refused by name (its ramp's rate there is not
modelled). Several runs a tick (`N < 64 U`) is RS2, one run every several ticks (`N > 64 U`) RS3. Kept refused, each by
its own text: down-sampling, an up-sampling with an overlap above 1, a factor that is no power of two, an offset, and a
resampling `switch~` (`SWITCH_ARGS_REFUSAL`). Rows (`tests/cases/rsblock.mk`, exact and trace-exact vs libpd in both
pd modes): `prsm_1024x16` (the counter through `*~ 0.5`, a `phasor~ 1000`), `prsm_1024x16l` (`lin`, the counter through
`rpole~ 0.9` and straight through), `prsm_128u2h`, `prsm_128u2p`, `prsm_128u2n`, `prsm_128u2l` (`hold`, `pad`, no
method, `lin` into `rpole~ 0.5` and `*~ 0.5`) and `prsm_128u2r` (`lop~ 5000`, an `osc~` driven by the counter, a
`samplerate~` printed at load).

**RS2. Several runs a tick (`N < R`).** RS1 plus a loop of `R / N` runs over the resampled block (`64 1 16`, the commonest
shape, six rows; `64 1 2`). Files: `lower/unit/region.rs` (`emit`). Rows: `prsm_64x16`, `prsm_64u2` (`hold`, `lin`, `pad`).

*Built.* `resampling` also takes `block~ N 1 U` with `64 <= N < R`, `R = 64 U`: Pd's period `N / R` rounds to 0 and is
set to 1, and its `frequency` `R / N` is the count `block_epilog` runs the body for each tick, the `inlet~` prologs and
`outlet~` epilogs once (`src/d_ugen.c:1138-1145`, `:321-336`). `Shape::runs` is that count (1 for every other region)
and `Shape::overlap` is 1 for any up-sampling canvas. The `inlet~` and `outlet~` rings take `R` words (`R + 1` for
`lin`; Pd's `max(R, N)`, `src/g_io.c:258`), `resample_ins` writes all `R` from the tick's 64 samples and
`decimate_outs` reads word `U j` of the `R` and zeroes them, as at `N == R`. Between them `emit` loops `R / N` runs,
run `k` reading the inlet words `k N .. k N + N - 1` and adding the outlets there (Pd's inlet read head and outlet
write head advance `N` a run, `src/g_io.c:145-161`, `:459-477`, `:634-636`), so the output has no latency. Each run
sets the block counts of the canvas's exact pd `osc~`s and flushing filters at its start (`Body::osc_slots`,
`filt_slots`), so the block-end rounding and flush fall once a run, and a transform's units run over each run's `N`
points. A `bang~` there needs nothing more: Pd's `bang_tilde_perform` re-arms one clock each run (`clock_delay(x_clock,
0)`, `src/d_misc.c`), which fires once after the tick, and a period-1 region queues it once a tick. A region with one run a tick emits the IR it did. Kept
refused, each by its own text (`region_tests.rs`): down-sampling, `N` below 64 with up-sampling
(`block~ 32 1 2`, the block-size refusal), an overlap above 1, a factor that is no power of two, an offset, a
resampling `switch~` and a `line~` in a resampling canvas. Rows (`tests/cases/rsblock.mk`, exact and trace-exact vs
libpd in both pd modes unless said): `prsm_64u2h`, `prsm_64u2p`, `prsm_64u2n`, `prsm_64u2l` (`block~ 64 1 2`, two
runs, `inlet~ hold` / `pad` / none / `lin`, the counter through `rpole~ 0.5` and `*~ 0.5`), `prsm_128x4` (`block~
128 1 4`, two runs), `prsm_64u2b` (`block~ 64 1 2` with a `bang~` into a `print`: one `bang` a tick),
`prsm_64x16` (`block~ 64 1 16`, sixteen runs, `*~ 0.5` and a `phasor~ 1000`) and `prsm_64u4f`
(`block~ 64 1 4`, `inlet~ lin`, `rfft~ -> rifft~ -> *~ 0.015625` and `rpole~ 0.9`: exact in libpd mode, 256.93 dB in
pdlang mode, the binary32 transform, DESIGN-compat.md `fft-float`). With the refusal lifted alone (the period set to 1,
RS1's code otherwise unchanged), the same probes measured 3.01 dB (`prsm_64x16` 0.08 dB, `prsm_64u4f` -19.17 dB) in libpd mode.

**RS3. Latency ring, up-sampling (`N > R`).** RS1 with the period `N / R` above 1 at the inner rate: the inlet ring holds `N`
resampled samples, the latency is `N / U - 64` parent samples (the rule `N * down / up - 64` of `prs_128`). Files:
`lower/unit/region.rs`. Rows: `prsm_256u2*`, `prsm_1024x2`, `prsm_512x4`. Down-sampling (`prs_dn2`, `prs_dn2b`, the
`block~ 256 1 0.5` of `prs_128`) is not this step: its inner rate `sr / D` makes `rate_factor` (a `usize`, 9.5) a
fraction for every caller; 9.6 designs it.

*Built.* `resampling` takes every `block~ N 1 U` with `U` a power of two above 1 and `N` a power of two of at least 64;
with `N > R` the period is `N / R` (Pd's `calcsize / (64 overlap upsample)`, `src/d_ugen.c:1139-1140`), `Shape::runs` is
1 and the rings are `N` words (`N + 1` for `lin`; Pd's `max(R, N)`, hop `period R`, `src/g_io.c:258`, `:273`). Such a
region is addressed as a plain one with `R` words a tick in place of 64 (`emit`'s `ring_up`): `reg<R>_slot` counts the
ticks modulo the period, `resample_ins` writes the tick's `R` words at `R t`, the run on a due tick (`t = 0`) reads the
ring oldest-first from `R (t + 1)` and adds the outlets at `R t`, and `decimate_outs` reads word `R t + U j` and zeroes
those `R` words. So the input is heard `N / U - 64` parent samples late, and an inner generator from the first tick, as
in Pd. A `bang~` needs nothing more: the slot is a plain region's, so `ran_this_tick` queues its clock after each run.
A region with `N <= R` emits the IR it did. Pd's rings at a block size that is no power of two (`block~ 192 1 4`, whose
libpd render crashes) are not modelled: refused by their own text. Kept refused, each by its own text (`region_tests.rs`,
`blocksafe_tests.rs`): down-sampling, `N` below 64 with up-sampling, an overlap above 1, a factor that is no power of
two, an offset, a resampling `switch~` and a `line~` in a resampling canvas. Rows (`tests/cases/rsblock.mk`, exact and
trace-exact vs libpd in both pd modes unless said): `prsm_256u2h`, `prsm_256u2p`, `prsm_256u2n`, `prsm_256u2l` (`block~
256 1 2`, one run every 2 ticks, `inlet~ hold` / `pad` / none / `lin`, the counter through `rpole~ 0.5` and `*~ 0.5`:
latency 64), `prsm_1024x2` (`block~ 1024 1 2`, period 8, latency 448), `prsm_512x4` (`block~ 512 1 4`, `*~ 0.5` and a
`phasor~ 1000` heard from tick 0), `prsm_256u2b` (a `bang~` into a `print`: a `bang` every 2 ticks, the first after
tick 0, 376 lines) and `prsm_256u2f` (`inlet~ lin`, `rfft~ -> rifft~ -> *~ 0.00390625` and `rpole~ 0.9`: 396.84 dB
in libpd mode, the transform's near-zero results of the window's zero half one binary32 neighbour off Pd's, and 221.23
dB in pdlang mode, the binary32 transform, DESIGN-compat.md `fft-float`; the `rpole~` side exact in both). With the
refusal lifted alone (the slot kept at 0), the same probes measured 3.97 to 52.74 dB in both pd modes.

### 9.6 Down-sampling (design)

A sub-patch `block~ N 1 f` with `0 < f < 1` down-samples by `D = (int)(1.0 / f)` (`block_set`, `src/d_ugen.c:190`: the
binary32 argument widened, divided in binary64, truncated, so `0.4` is `D = 2`); a `D` that is no power of two posts
"block~: downsampling not a power of 2" and runs the canvas with `D = 1` (`:198-202`), and at DSP time a `D` above the
parent's 64 is clamped to 64 (`:1137-1138`). `U` and `D` are never both above 1. With `R = 64 / D` inner samples a parent
tick (Pd's `re_parentvecsize`), Pd's period is `N D / 64` and its frequency `64 / (N D)`, each at least 1, and the inner
rate `sr / D` (`:1139-1144`); `N` must divide 64 or be a multiple of it (`:1217-1225`), so `N < 64` is the usual
shape: `N == R` is one run a tick (`inlet-outlet-help.pd`'s `32 1 0.5`, 9.1), `N < R` several runs a tick, `N > R`
one run every `N D / 64` ticks (`samplerate~-help.pd`'s `64 1 0.5`).

**Pd's edges.** The `inlet~` always decimates, `in[0], in[D], ...` of the tick (`resamplefrom_dsp` into
`resample_dsp`'s down-sampling branch, which takes no method, `src/d_resample.c:135-143`): an `inlet~ lin` decimates as
any. Its ring is `max(R, N)` words, hop `period R` (`src/g_io.c:258`, `:273`). The `outlet~` ring is `max(R, N)` words
(`:553`); each tick `voutlet_doepilog_resample` (`:498-512`) reads the tick's `R` words and zeroes them, and
`resampleto_dsp` (`src/d_resample.c:192-213`) up-samples them to the parent's 64 by the outlet's method
(`symbol2resamplemethod`, `src/g_io.c:697`; none is `hold`, `:651-653`): `pad`, `hold` or `lin`, RS1's three kernels
run the other way.

**Measured.** As 9.2 (`tests/tools/plibpd.py --mode libpd`, 48 kHz, 94 host blocks of 512), 15 probes kept outside this
tree, the counter `[sig~ 1] -> [rpole~ 1]` (sample `n` holds `n + 1`) into the canvas unless said. Each render was
compared, both channels over all 48128 frames, with a model: the inlet's decimation, the canvas's objects run on the
inner samples (Pd's loops written out in binary32, or a reference render), the outlet's up-sampling with RS1's `lin`
arithmetic, and the latency below. "Exact" is that compare.

| Probe | Shape | Output |
|---|---|---|
| `pds_32h` | `block~ 32 1 0.5`, `N == R = 32` | exact, no latency; `outlet~ hold` `1 1 3 3 5 5 ...`, `outlet~ lin` `0.5 1 2 3 4 5 ...` |
| `pds_32p` | same, `inlet~ lin` into `outlet~ pad`; `inlet~` into `outlet~` | exact; `pad` `1 0 3 0 5 0 ...`; no method is `hold`; the `inlet~ lin` decimates |
| `pds_q16` | `block~ 16 1 0.25`, `N == R = 16` | exact; `hold` `1 1 1 1 5 5 5 5 ...`, `lin` `0.25 0.5 0.75 1 2 3 ...` |
| `pds_16h` | `block~ 16 1 0.5`, `N < R`, two runs a tick | exact, no latency; a `rpole~ 0.5` carries its state across the runs (`1 1 3.5 3.5 6.75 6.75 ...`) |
| `pds_64h` | `block~ 64 1 0.5`, `N > R`, period 2 | exact, latency 64, then as `pds_32h` |
| `pds_q32` | `block~ 32 1 0.25`, period 2 | exact, latency 64 |
| `pds_d128` | `block~ 64 1 0.0078125`: `D = 128`, clamped to 64, `R = 1`, period 64 | exact, latency 4032; `lin` steps `1/64` |
| `pds_osc`, `pds_osc64` | `osc~ 1000`, `phasor~ 1000` in `block~ 32 1 0.5` / `64 1 0.5`, `outlet~ hold` | inner sample `k` is sample `k` of the root's `osc~ 2000` / `phasor~ 2000` (`pds_oscref`) bit for bit, the step `1000 / 24000`; at period 2 heard from tick 0 |
| `pds_lop` | `lop~ 2000` (left), `hip~ 2000` (right) in `block~ 32 1 0.5` | exact with the coefficients from 24000 (`siglop_dsp`, `sighip_dsp` read `s_sr`); from 48000 every sample differs (`0.5236` against `0.2618` at sample 0) |
| `pds_bp` | `bp~ 2000 5` in `block~ 32 1 0.5`; a `samplerate~` | `samplerate~` prints 24000; `bp~` (no model) `0.120110743 0.546584487 1.35185456 2.49895477 ...`, each held twice |
| `pds_lin4` | `osc~ 1000`, `phasor~ 700` in `block~ 16 1 0.25` into `outlet~ lin` | exact against the root's `osc~ 4000` / `phasor~ 2800` (`pds_linref`) up-sampled with RS1's `lin` arithmetic; all in binary32 2201 and 3104 samples differ, all in binary64 2212 and 3178 (one binary32 ulp each) |
| `pds_np3` | `block~ 64 1 0.3` (`D = 3`) | Pd posts the power-of-two error; the counter passes unchanged and `osc~ 1000` runs at 48 kHz |

So: an input is heard `N D - 64` parent samples late where `N D > 64` (`prs_dn2`'s 64 and `prs_128`'s 448 in 9.2 agree),
on time otherwise; an inner generator is heard from tick 0 at any period (its run's `N` samples fill the outlet ring that
the period's ticks read `R` at a time), as RS3's. The `lin` outlet is the routine RS1 read from the image's
`upsampling_perform_linear` (the `-ffast-math` object code: `1 / U` by `divss`, `frac * b` by `mulss` widened by
`cvtss2sd`, `(double) a * (1.0 - frac)` by `mulsd`, `addsd`, one `cvtsd2ss`), with `U = D`; its one sample of state is 0
at load and the tick's last inner sample after (`pds_lin4`'s first output, `0.25`, is a quarter of the first sample).

**The rate as a ratio.** `Shape` gains `down` (`D`, 1 for none) and `R = 64 U / D`; `Shape::rate` (`region.rs:1258`)
returns a `Rate { num, den }` (`O U` and `D`, powers of two, at most one of `U`, `D` above 1 and `O = 1` where either
is), with `factor() -> f64` (`num / den`, exact) and `is_one()`, and `rate_factor` (`:1267`) returns it. Each caller:

1. `build.rs:2688-2760`, the `osc~` / `phasor~` slots: `rate[i] > 1` (`:2703`) and `rate[i] != 1` (`:2750`, the
   sub-tick rounding's skip) become `!is_one()`; `slot_sr` multiplies `sr` by `factor()` (a power of two, so `sr / D`
   is exact, as Pd's `s_sr`); the pdlang-mode 1-word bound's `max_sr.saturating_mul(rate[i])` (`:2732`) becomes
   `max_sr * num / den`, the bound at the inner rate.
2. `build.rs:3634-3647`, `bgm_filt_pd`: the same for `lop~`, `hip~`, `bp~`, `vcf~`, `slop~` (`samphold~` keeps `sr`).
3. `region.rs:2785-2800`, the step scale of a signal-driven `osc~` / `phasor~` in `emit`: `1 / (O U)` becomes
   `den / num`.
4. `Shape::overlap` (`:1242`) returns 1 for any resampling canvas (`N / (64 period)` is below 1 there) and
   `Shape::runs` (`:1252`) is `(64 U / (N D)).max(1)`.
5. `control/samplerate.rs` needs no change: `block_factors` (`:83-115`) already truncates `1 / f` in binary64 and its
   rows `p238l_down` (`0.5`, `0.25`, `0.4`) and `p238m_nested` pin `samplerate~` under it.

The `line~` refusal (`region.rs:1339-1353`) keys on `up > 1`: it keys on any resampling, or a `line~` there would be
built with its ramp counted at the overlap's rate alone (`control::line_block`).

**pdlang's edges.** `params` (`:687`) refuses every `N` below 64 or no multiple of 64 (`:711-721`) and a hop below 64
(`:732-742`); for `D > 1` both take any power of two `N`. The rings stay `reg<R>_in<E>` / `reg<R>_out<P>` of
`max(R, N)` words (docs/STATE-ABI.md). `resample_ins` (`:2587`) writes, for `D > 1`, word `j` of the tick's `R` from
the parent's sample `D j`, with no method and no extra word. `decimate_outs` (`:2723`) becomes the outlet edge both
ways: for `D > 1` it up-samples the tick's `R` words to the parent's 64 by the outlet's `Resample` (`:2082`, read from
each `outlet~`'s kept arguments as `:2330-2332` reads the inlets'), then zeroes them; a `lin` outlet keeps its state
in one more word of its ring (`max(R, N) + 1`). The addressing is the up-sampling one with `R` words a tick in place of
`64 U`: `N == R` keeps the slot at 0 (RS1), `N < R` loops `R / N` runs, run `k` at words `k N` (RS2), `N > R` takes
the tick's slot modulo the period, `R` words at `R t` (RS3's `ring_up`, `:2841-2852`, whose `TICK * up` is `R`).

**Kept refused**, each by its own text: a `D` that is no power of two (Pd runs it unresampled after its error post,
`pds_np3`; today's "resamples down" text then gives way to the power-of-two one, a change of diagnostic each step
names); a `D` above 64 (the DSP clamps it to 64, but `canvas_getsr`, `src/d_ugen.c:222-240`, divides by the unclamped
`D`, so `samplerate~` and the kernels disagree; no corpus row); an overlap above 1, an offset, a resampling `switch~`
(`SWITCH_ARGS_REFUSAL`), a reblocked canvas inside the region (`region.rs` `check`), a `line~` (above), a `N` that is a
multiple of 64 and no power of two (as RS3), a transform below `N = 64` (the cut is measured at `N >= 64` only), and
up-sampling below `N = 64` as today.

**Build steps.** Each one task with its rows (new family `tests/cases/dsblock.mk`, patches `tests/patches/dsblock/`,
prefix `pdsm_`, free; each row exact and trace-exact vs libpd in both pd modes unless said). Each step's checks: its
rows; `bash ci/test.sh region samplerate`; the irdiffs of libpd and pdlang mode with `--base-tree <base> --allow-lift`
at `differing-outside-new=0`, every lifted row read; hvcc mode's at `differing=0`; `docs/STATUS.md`'s
`block~ N 1 U` row and its pd-mode `block~` refusal row ("resample down") and `docs/OBJECTS.md` moved together. The
files that raise, pin or test the refusal (`git grep 'resamples down'`) are `lower/unit/region.rs`,
`lower/unit/region_tests.rs` (1654-1656) and `lower/switch/blocksafe_tests.rs` (103).

**DS1. The ratio, one run a tick (`N == R`).** `params` sends a `D > 1` to `resampling` before its block-size and hop
checks; `resampling` takes `D` a power of two up to 64 with `N D == 64`, and gives the power-of-two text for any other
`D`; every other down-sampling keeps "resamples down". The ratio and its
callers (above), `down`, `R`, the inlet's decimation, the outlet's up-sampling with the `outlet~` methods and the `lin`
word, the `line~` refusal. Files: `lower/unit/region.rs`, `lower/unit/region_tests.rs` (a test of the `lin` outlet's
bits as `an_up_sampling_lin_inlet_takes_pds_arithmetic`; `the_resampling_shapes_not_built_keep_their_refusals` keeps
its three down-sampling rows and adds `block~ 16 1 0.5`, `64 1 0.3`, `64 1 0.0078125` and `128 2 0.5`),
`lower/build.rs`, `docs/STATE-ABI.md`, this document, `docs/STATUS.md`, `docs/OBJECTS.md`, the new family. Rows:
`pdsm_32d2h` (`pds_32h`), `pdsm_32d2p` (`pds_32p`), `pdsm_16d4h` (`pds_q16`), `pdsm_16d4l` (`pds_lin4`), `pdsm_32d2r`
(`pds_lop`), `pdsm_32d2s` (`pds_bp`, the `samplerate~` printed). The up-sampling rows' IR stays unchanged (the
irdiffs).

*DS1 built.* `params` hands a third argument whose `down_factor` (`(int)(1.0 / f)` of the binary32 argument) is
above 1 to `resampling` before its block-size and hop checks; `resampling` returns `(U, D)` and takes `D` a power of
two up to 64 with overlap 1 and `N D = 64`, its period 1. A `D` that is no power of two has its own text, naming `D`
and Pd's post ("a `block~` that resamples down by 3, a factor that is not a power of two, ... (Pd posts \"block~:
downsampling not a power of 2\" and runs the canvas unresampled)"); every other down-sampling keeps "resamples down".
So `block~ 16 1 0.5` and `block~ 32 1 0.25` (a block size below 64) moved from the block-size text to "resamples
down", and `block~ 64 1 0.3` to the power-of-two text. `Shape::down` holds `D`; `Shape::rate` returns
`Rate { num, den }` with `factor()` and `is_one()`, and `rate_factor` returns it. Its callers: `build.rs`' `osc~` /
`phasor~` slots (`slot_sr` multiplies `sr` by `factor()`, the 1-word bound is `max_sr * num / den`, the sub-tick
rounding's skip is `!is_one()`), `bgm_filt_pd` (the same), `emit`'s step scale (`D / (O U)`), and one site 9.6 did not
list, `Body::new`'s `rate() == 1` (the step-scale slots dropped at the patch's rate), now `is_one()`; no other use of
the factor as an integer remained. `Shape::overlap` is 1 and `Shape::runs` `(64 U / (N D)).max(1)` for any resampling
canvas. `resample_ins` keeps words `x[0], x[D], ...` of the tick for every `inlet~` method; `decimate_outs` hands a
down-sampling region to `upsample_outs`, which makes the parent's 64 samples from the tick's `R` words by each
`outlet~`'s `Resample` (read from its kept arguments as the inlets' are) and zeroes those words; its `lin` is RS1's
arithmetic, now one routine for both edges (`lin_point`), with `U = D` and the state in the outlet ring's word past its
`N` (`reg<R>_out<P>` has `N + 1` words for a `lin` outlet, docs/STATE-ABI.md). `emit` addresses the region as RS1's
(the slot at 0). The `line~` refusal keys on any resampling. One refusal beyond 9.6's list: at `N < 64` a block unit
(a transform, `framp~`, `lrshift~`), a `tabsend~` / `tabreceive~` and a `send~` / `receive~` are refused by name
("inside a `block~` canvas that resamples down to a block length of 32, below one tick (64), is not built"): their
windows of the canvas's block or of the parent's 64 samples are measured at `N >= 64` only, and a fed receiver's copy
takes 64 words. Rows (`tests/cases/dsblock.mk`, each patch the probe's own, whose libpd render is the probe's
`pd.f32` byte for byte): `pdsm_32d2h`, `pdsm_32d2p`, `pdsm_16d4h`, `pdsm_16d4l`, `pdsm_32d2r`, `pdsm_32d2s`, every one
exact and trace-exact vs libpd in both pd modes. In pdlang mode `pdsm_16d4l`'s `osc~ 1000` takes the `osc-1word`
kernel at the inner rate (the bound at 12 kHz) and is exact. `pdsm_32d2s` builds on the run-time queue (its
`samplerate~` is no static control target, `dev route`), as `prsm_128u2r` does. Release IR of every corpus, probe and
suite row against the tree before DS1: in libpd and pdlang mode only the six new rows differ (no row lifted or moved),
in hvcc mode none.

**DS2. Several runs a tick (`N < R`).** `resampling` takes `N < R`; the runs loop is RS2's. Files:
`lower/unit/region.rs`, `lower/unit/region_tests.rs` (the `block~ 16 1 0.5` refusal becomes a built shape), this
document, `docs/STATUS.md`, `docs/OBJECTS.md`, the family. Rows: `pdsm_16d2h` (`pds_16h`), `pdsm_8d4o` (`block~ 8 1
0.25`, two runs, `osc~ 1000` and `phasor~ 1000`), `pdsm_16d2b` (a `bang~` into a `print`: one `bang` a tick, as RS2's),
`pdsm_1d2` (`block~ 1 1 0.5`, 32 runs of one sample, a `rpole~ 0.5` and a pass-through); each measured against libpd
before it is pinned.

*DS2 built.* `resampling` takes `D` a power of two up to 64 with overlap 1 at every power-of-two `N`, so `N D < 64`
too (DS3 below takes the rest): its test asks `N` to be a power of two in place of `N D = 64`. Nothing else changed:
`params` already gave such a canvas period 1 and `Shape::runs` `64 / (N D)` runs a tick, and `emit` already looped
the runs as RS2's over the tick's `R = 64 / D` words, run `k` at words `k N`, the inlet's decimation and the outlet's
up-sampling (DS1) at the tick's edges. So `block~ 16 1 0.5`, `8 1 0.25` and `1 1 0.5` moved from "resamples down" to
built shapes. The window refusal below `N = 64` holds unchanged at several runs a tick ("inside a `block~` canvas
that resamples down to a block length of 16, below one tick (64), is not built"). Rows (`tests/cases/dsblock.mk`,
each patch the probe's own, whose libpd render is the probe's `pd.f32`): `pdsm_16d2h` (the `rpole~ 0.5` carries its
state across the two runs), `pdsm_8d4o`, `pdsm_16d2b` (751 print lines, one `bang` a tick) and `pdsm_1d2`, every one
exact and trace-exact vs libpd in both pd modes.

**DS3. The latency ring (`N > R`).** `resampling` takes every power-of-two `N` with `N D > 64`, addressed as RS3's
`ring_up` with `R` words a tick; "resamples down" stays the text of the down-sampling shapes still refused (*DS3
built*). Files: `lower/unit/region.rs`,
`lower/unit/region_tests.rs` (1654-1656 become built shapes), `lower/switch/blocksafe_tests.rs` (103: its
`block~ 256 1 0.5` lowers, so its fixture takes a shape still refused, `block~ 256 1 0.3`, its assertion the
power-of-two text, and `block~ 256 1 0.5` joins the shapes that lower), this document, `docs/STATUS.md`, `docs/OBJECTS.md`, the family. Rows: `pdsm_64d2h` (`pds_64h`,
latency 64), `pdsm_32d4h` (`pds_q32`), `pdsm_64d2o` (`pds_osc64`, the generators from tick 0), `pdsm_256d2`
(`block~ 256 1 0.5`, latency 448), `pdsm_64d64` (`block~ 64 1 0.015625`, `R = 1`, period 64, latency 4032),
`pdsm_64d2b` (a `bang~` every 2 ticks) and `pdsm_64d2f` (`rfft~ -> rifft~ -> *~ 0.015625` at `N = 64`, its check as
measured: RS3's `prsm_256u2f` was exact in neither pd mode, each with its `tests/deviations.tsv` line; in pdlang
mode DESIGN-compat.md `fft-float`).

*DS3 built.* The same test of `resampling` takes `N D > 64`: `params` already gave the period `N D / 64` and `emit`
already addressed such a region as RS3's `ring_up` with `R` words a tick (the tick's slot modulo the period, the
tick's `R` decimated words at `R t`, the run every `N D / 64` ticks over the ring oldest-first), so no other code
changed and an input is heard `N D - 64` parent samples late, as Pd's. `block~ 64 1 0.5`, `128 1 0.5`, `256 1 0.5`,
`64 1 0.25` and `32 1 0.25` moved from "resamples down" to built shapes, and a transform lowers at `N >= 64`.
"resamples down" keeps a site: the down-sampling shapes still refused, a `D` above 64 (`block~ 64 1 0.0078125`), an
overlap above 1 (`block~ 128 2 0.5`) and an `N` that is no power of two (`block~ 192 1 0.5`), each with its arguments in
the text ("`block~ 192 1 0.5`: a `block~` that resamples down (an argument below 1) is not built"); a `D` that is no power of two keeps its
own text (`block~ 64 1 0.3`, `256 1 0.3`: "resamples down by 3, a factor that is not a power of two, ..."). Rows:
`pdsm_64d2h`, `pdsm_32d4h`, `pdsm_64d2o` (the generators heard from tick 0), `pdsm_256d2` (latency 448),
`pdsm_64d64` (`R = 1`, period 64, latency 4032) and `pdsm_64d2b` (376 print lines, one `bang` every 2 ticks), every
one exact and trace-exact vs libpd in both pd modes; `pdsm_64d2f`'s left channel (the transform) is 191.32 dB in
libpd mode and 138.00 dB in pdlang mode, its right channel exact and its trace line-exact, so its rows check `snr`
at 180 and 130 dB, each with its `tests/deviations.tsv` line (libpd mode: the cancelling transform's results round
to other binary32 neighbours than Pd's, as `prsm_256u2f`; pdlang mode: `fft-float`). Release IR of every corpus, probe and
suite row against the tree before DS2 and DS3: in libpd and pdlang mode only the 11 new rows differ (no row lifted or
moved; `p238l_down` and `p238m_nested`'s `samplerate~` unchanged), in hvcc mode none.

### 9.7 Nested reblocks inside a canvas below one tick

Three shapes inside a `block~ N` canvas, `N < 64` (the "Nested" paragraph of BT5b16 builds a plain sub-patch and a
`block~ M` with `M <= 64`): a `block~ M` with `M > 64`, a `block~ M O` with an overlap, and a `switch~ M`. The pd
modes build all three (the "built" paragraphs below say where the code differs from the design); hvcc mode never reads
`block~`. Write `N` for the owner's block, `M` and `O` for the inner canvas's, `H = M / O`
its hop and `P` its period counted in runs of the owner.

**Pd's rule.** `ugen_done_graph` (`src/d_ugen.c` 1114-1158) takes the parent's length `N` as `parent_vecsize`, so `P =
M / (N O)` and `frequency = N O / M`, each at least 1 (1139-1145), and sets `x_phase = (u_phase + offset) & (P - 1)`
(1154), `u_phase` being the tick count (`dsp_tick`, 403-411: one increment a tick, not a run of the owner).
`block_prolog` (301-321) runs at each run of the owner: off, or a phase not 0, skips the body (the phase advancing modulo
`P`); else it runs the body `frequency` times (`block_epilog`, 323-338). The inner `inlet~` ring (`src/g_io.c`
`vinlet_dspprolog` 223-309) is `max(N, M)` words with hop `P N` (273) and a first write position from `prologphase =
(phase + P - 1) % P` (242), filled `N` a run of the owner by `vinlet_doprolog` (198-218), which shifts it by the hop
when full; the body reads `M` words from `x_read` (`vinlet_perform` 145-161). The `outlet~` ring (`voutlet_dspepilog`
601-666) is `max(N, M)` words: `voutlet_perform` (457-477) adds the run's `M` at a write head advanced by the hop (`P N`,
636; `N / frequency` where `P = 1` and `frequency > 1`) from `N` times `blockphase` (628), and `voutlet_doepilog`
(480-493) hands the owner `N` words a run and zeroes them. Both ring steps run whatever the switch state; only the body
is skipped. A `switch~` that does not reblock (`M = N`, `O = 1`) has no rings: its `outlet~` copies while on and its
epilog writes zeros while off (`x_justcopyout`, 527; 671-676). `block_float` (263-274), off to on, sets the phase to
`u_phase & (P - 1)`: the tick count, while the phase counts runs of the owner.

**Measured** (`tests/tools/plibpd.py --mode libpd`, 48 kHz, 94 host blocks of 512, the counter `[sig~ 1] -> [rpole~ 1]` as
in 9.2; a message at an odd tick from a `[delay 1.5 64 samp]` after a host send). Eleven probes, each valid in Pd (no
error post, every `pd.trace.txt` empty), and a port of the ring code above line by line (`block_prolog`,
`block_epilog`, `block_float`, the `inlet~` and `outlet~` steps, `rpole~` in binary32), which matches Pd on every
channel of every probe over all 48128 samples, bit for bit; probes, port and outputs are kept outside this tree.

| Probe | Shape | Output |
|---|---|---|
| `p385_g128` | `osc~ 440` in `block~ 128` in `block~ 32`, beside the same in a root `block~ 128` | equal bit for bit: the cosine from sample 0 (`1.0`, `0.99834102`, ...) |
| `p385_l128` | `osc~ 1000 -> lop~ 3000`, the same two places | equal bit for bit |
| `p385_c128` | the counter through `block~ 128` in `block~ 32`; through a root `block~ 128` | input `96 = M - N` samples late; the root's `64 = M - 64` |
| `p385_c256` | the counter through `block~ 256` in `block~ 16`; `block~ 64` in `block~ 16` (built) | `240` late; `48` |
| `p385_m128` | a `sig~` of messages at ticks 9, 17, 25, 32, 40, in `block~ 128` in `block~ 32` and in a root `block~ 128` | equal bit for bit: each value heard from the inner's next run, samples 640, 1152, 1664, 2048, 2560 (ticks 10, 18, 26, 32, 40) |
| `p385_ov32` | the counter through `block~ 32 2` in `block~ 16`; with `rpole~ 0.5` inside | `2 x(n - 16)`: overlap-add of two windows, `M - N` late; the `rpole~` runs over the overlapping windows (`17.000015 12.500008 12.250004 14.125002` from sample 16) |
| `p385_ovg` | `osc~ 440`, `sig~ 1` in `block~ 32 2` in `block~ 16` | from sample 0: `sig~` gives 1 for 16 samples (one window), then 2; `osc~` runs at 96 kHz (`0.99958426` at sample 1), the sum of the runs' 32-sample windows every 16 samples |
| `p385_sw32` | the counter through `switch~ 32` in `block~ 16`: on at tick 8, off 40, on 57; another on at 9, off 40, on 64 | on at an even tick equals `block~ 32` in `block~ 16` from that tick; on at 9 or 57 (`t & 1 = 1`) the first run is the owner's second of the tick, so the output starts 16 samples later (sample 592, 3664); off at 40 zeros at once after an aligned run, after the last run's 16-sample tail otherwise |
| `p385_sw128` | the same through `switch~ 128` in `block~ 32` | on at 8: equals `block~ 128` in `block~ 32` from tick 8; on at 9 (`9 & 3 = 1`): from sample 672 (tick 10.5); on at 57: from 3744 (tick 58.5) |
| `p385_swr` | `rpole~ 0.5` under `switch~ 32` in `block~ 16` and under `switch~ 128` in `block~ 32`, on at 9, off 40, on 64 | after the on at 9 both differ from the same canvas run on its aligned grid (its window read in ring order is rotated: the newest `N` samples first); after the on at 64 (aligned) both equal it within 23 samples |
| `p385_swle` | `rpole~ 0.5` under `switch~ 16` and under `switch~ 8` in `block~ 16`, on 9, off 24, on 41 | the two equal: zeros, then the gate's output at once; off: zeros at once; on: the `rpole~` resumes its frozen state (`4160` at tick 41) |

So the hypotheses: a signal-only `block~ M > 64` nest outputs what a root `block~ M` outputs, from sample 0, its input
`M - N` samples late; a message into it is not early: the inner canvas runs at the first run of the owner on a tick
`t` with `t mod (M / 64) = 0`, after that tick's messages, and holds its value until its next run, which is the root
region's rule (BT5b9) and not a per-sample one. An overlap inside the owner is the region's overlap-add with the
owner's run as its clock. A `switch~` is SW2's gate (the rings run while off, the body freezes), but its phase bash
counts ticks while the phase counts the owner's runs, so an on at a tick `t` with `t mod P` not equal to `(64 t / N) mod
P` runs the canvas on a shifted grid with a rotated window, for good (until an aligned on); with `M <= N` there is no
period and it is SW1's gate. A `switch~ 32` in `block~ 16` that nothing turns on renders all zero (a `switch~` starts
off, `switch_new`, 258-259).

**The lowering: a nested region.** A canvas below one tick lowers inline (a plain sub-patch at `N`); its `block~ M > 64`
canvas lowers as a region (2.4) whose parent is that canvas, a block unit at its place in the tick (as the lagged
`inlet~` is). The region's run is the root region's except for the owner's `N`: `Shape` gains `owner` (`N`, 64 for every
region today; from `sub_tick_of_canvas` of the canvas's parent), and `emit` addresses a region with `owner < 64` as Pd's
rings do. Owner run `j` (`j = (64 / N) t + i`, piece `i` of tick `t`) stores its `N` input samples at inlet word
`((j - 1) mod P) N`; a run due at owner run `j` (`j mod P = 0`, the slot cell counting owner runs modulo `P`) reads words
`0 .. M - 1` (the oldest first: Pd's storage order) and adds its output at outlet word 0 (the hop `P N` is the ring);
each owner run reads and zeroes outlet words `(j mod P) N ..` into its `N` output samples. So each tick stores its
pieces one by one and the run falls between piece 0 and piece 1: the input is `M - N` samples late and a generator is
heard from sample 0 (`p385_c128`, `p385_g128`). The rings stay `reg<R>_in<E>` / `reg<R>_out<P>` of `M` words and
`reg<R>_slot` counts owner runs (docs/STATE-ABI.md, a nested region's row). The run reads the region's value cells
(BT5b9's and the carriers after it: `sig~`, the filter coefficients and `clear`, `line~`, `set NAME`) at the region
call, after the tick's messages, which is Pd's rule (`p385_m128`). Regions whose owner is 64 keep their addressing
and IR. The overlap and the `switch~` reuse this addressing (NB2, NB4); a `switch~` changes only when a run is due.

Files, each grepped at this tree: `lower/unit/region.rs` (`check_sub_tick`'s nest walk, where `nest::nest_block_n`
decides today, takes a nested region's `block~`; `nested_refusal` keeps its arms for the shapes still refused, with
texts that no longer claim the early messages; `Shape`, `shape_of`, `params`, `alloc`, `emit`, `emit_cut`),
`lower/unit/nest.rs` (`delay_refusal` names a nested region as it names a lagged `inlet~`: it too cuts the tick; the
module doc), `lower/unit.rs` (to check, none expected: its unit plan's `owner` walk takes a region in any canvas
not inside another region), `lower/switch.rs` (`lower_switches`' `SWITCH_NESTED_REFUSAL` test and
`sub_tick_switch_n`'s users, NB3 and NB4), docs/STATE-ABI.md, this document, `docs/STATUS.md` (the `block~` row)
and `docs/OBJECTS.md`.

**Stays refused**, each by its own text naming both blocks: a block that is no power of two (`block~ 192` in `block~ 8`:
Pd's `& (P - 1)` phase with `P = 24`); resampling and an offset inside such a canvas (as at the root); a hop below the
owner's block (`H < N`, Pd's `frequency > 1` within a run of the owner, the root's "hop below one tick"; its own text
since NB2, naming the hop); a `line~` in a nested region whose block or hop is below one tick (NB2 built); a delay line
beside a nested region (the cut tick, as beside a lagged `inlet~`; NB1 built takes a `tabsend~` window or a transform
of the owner beside it, as beside a lagged `inlet~`), and a nested region whose owner is or is inside a lagged canvas;
a transform in a nested region; a `switch~ M` above its owner's block with an overlap; a `line~` in a `switch~` region
of a block of one tick or less (NB4 built);
`bang~` and every class `check_sub_tick` refuses in the canvas or below it (the inner canvas holds the
intersection of the region classes and the canvas-below-one-tick classes, as SW1's does); a nested region inside
another nested region, and a canvas below one tick inside a nested region; a bang into a nested `switch~`
(`SWITCH_BANG_REFUSAL`) and a `set` (`SWITCH_SET_REFUSAL`).

**Risks.** The phase origin: Pd's `x_phase` starts at `u_phase & (P - 1)` at DSP start; every region assumes 0, as 2.4
does, which a host that starts DSP later than load breaks. The split store adds `64 / N` stores a tick per inlet; a
`block~ 1` owner makes 64 (a cost, not a parity risk). A misaligned `switch~` (NB4) reads a rotated window: a design
that reads the oldest-first window instead matches Pd only after an aligned on (`p385_swr`). One difference is left: an
off and an on that both reach a `switch~` within one tick, while it is on. Pd's `block_float` sets the phase anew at
that on; the region sees only the flag's last value of the tick and keeps its phase. The two outputs differ when that
phase was not the one the tick count gives (measured in both modes: canvases on since an odd tick, turned off and on
within a later even one, 55.8 dB, equal up to that tick). The fix is a control-plan cell that counts the ons.

**Build steps.** Each one task with its rows (both pd modes, exact and trace-exact vs libpd unless said; the probe prefix
`p385_`; each step's checks: its rows, `bash ci/test.sh subtick nest region`, the libpd and pdlang irdiffs with
`--base-tree <base> --allow-lift` at `differing-outside-new=0` with every lifted row read, hvcc mode at `differing=0`,
and `docs/STATUS.md` / `docs/OBJECTS.md` moved together).

- **NB1. `block~ M > 64` (a power of two, overlap 1) in a canvas below one tick.** The nested region above, signal and
  carried messages. Family `tests/cases/nestreg.mk` (patches `tests/patches/nestreg/`): `p385_g128`, `p385_l128`,
  `p385_c128`, `p385_c256`, `p385_m128`, and `p385_mix` (`block~ 128` beside `block~ 64` in one `block~ 16`: a
  nested region beside a lagged `inlet~`). Moves: `unit/subtick_tests.rs`
  `a_larger_block_inside_a_canvas_below_one_tick_is_refused`'s first assertion (`block~ 128` in `block~ 8`: its fixture
  becomes `block~ 192`, its assertion that text), and a new test that `block~ 128` in `block~ 8` renders a ramp
  `120 = M - N` samples late; `unit/nest_tests.rs` unchanged (no lagged `inlet~` in a nested region). Done when the
  rows pass and `nestmn.mk`'s rows and IR are unchanged.
- **NB2. An overlap: `block~ M O` in `block~ N`, `O` 2 or 4, `H >= N`.** The pieces as NB1; the body runs once every
  `P = H / N` owner runs (`H = N`: every run), its window the newest `M` words oldest first (Pd's shifting ring), the
  add head `k H mod M` for run `k` (`voutlet_perform`'s hop); outlet rings of `max(M, N)` words, so `M < 64`
  (`block~ 32 2`) is a ring shorter than a tick, read per piece. A nested region's block and hop below 64 are taken
  apart from `params` (`nested_params`); the rate is `O` (`Shape::rate`, the `osc~` at 96 kHz of `p385_ovg`). Rows: `p385_ov32`,
  `p385_ovg`, `block~ 256 2` in `block~ 16` (`H = 128`) and `block~ 128 4` in `block~ 32` (`H = 32 = N`). Moves:
  that test's second assertion (`block~ 16 2` in `block~ 8`, `H = 8 = N`, now built: its fixture becomes
  `block~ 16 4`, `H = 4 < N`, and its assertion the hop text). Done when the rows pass.
- **NB3. `switch~ M` with `M <= N` (or no argument) in a canvas below one tick.** SW1's gate one level down: the flag,
  `Signal::Gate` on the canvas's exits, the state frozen while off (`p385_swle`); `lower_switches` takes a canvas
  below one tick inside one, `check_sub_tick`'s walk a `switch~` that `sub_tick_switch_n` (or `args_ok`, with no size)
  takes at `M <= N`. Rows: `p385_swle`, a `switch~` with no argument in `block~ 8` holding `delwrite~` / `delread~`.
  Moves: `a_larger_block_inside_a_canvas_below_one_tick_is_refused`'s last assertion (a plain `switch~` with a delay
  line in `block~ 8`, now built: its fixture becomes `switch~ 32` in `block~ 8` until NB4, then a bang source). Done
  when the rows pass, `tests/cases/swnest.mk` unchanged.
- **NB4. `switch~ M` with `M > N`, overlap 1.** NB1's nested region for every `M > N` (`M <= 64` too: the lagged
  `inlet~` cannot skip runs) with SW2's flag (`Shape::flag`, the rings unconditional) and Pd's phase: a cell of the
  owner-run phase, set at the call of the first tick the flag is on after off to `t & (P - 1)` (`t` the tick count; one
  more cell keeps the last tick's flag), advanced each owner run modulo `P`, the run due when it is 0. The storage-order
  addressing of NB1 then reads the rotated window Pd reads. Rows: `p385_sw32`, `p385_sw128`, `p385_swr`. Done when the
  rows pass; a `switch~` with an overlap or a hop below `N` keeps its refusal.

**NB1 built.** A `block~ M` (`M > 64` a power of two, overlap 1, no resampling, no offset: `nest::nest_region_m`) in a
canvas below one tick is a region whose `Shape::owner` is the owner's `N` (`nest::region_owner`; 64 for every other
region), taken by `check_sub_tick`'s nest walk. One change from the design above: `reg<R>_slot` counts ticks modulo
`M / 64`, as a root region's, not owner runs. `P = M / N` is a multiple of `64 / N`, so a due run is always the owner's
first of a tick, where Pd's owner-run phase and the tick slot are 0 together; the window (from word `64 (t + 1) mod M`,
oldest first), the add head and the output read stay the root region's, and `emit` changes only the inlet store: tick
sample `s` at word `(64 t + s + 64 - N) mod M`, the first `N` before the run, the other `64 - N` after it. Every region
whose owner is 64 keeps its IR. The three hypotheses held: no control-crate change (the value cells are read at the
region's call, `p385_m128` exact) and no `unit.rs` change (the unit plan places the region at its place in the tick,
`p385_mix` beside a lagged `inlet~`). Refusals: `nested_refusal`'s first arm is now a block above 64 that is no power
of two (`block~ 192` in `block~ 8`, "a block that is no power of two is not built there"); `nest::delay_refusal` names
a nested region as a lagged `inlet~` ("that canvas runs once every `P` runs of its owner as a block unit"); a
`tabsend~` in a nested region is refused as in a lagged canvas (its run is not the tick's last); and one new arm, a
nested region whose owner is or is inside a lagged canvas (`block~ 128` in `block~ 8` in `block~ 4`: Pd runs that
canvas's runs back to back at one run of its own owner, off the grid of the tick's pieces), "whose owner (`block~ 8`)
is or is inside a `block~ 8` canvas that Pd runs once every 2 runs of its own owner". A nested region in a `switch~`
canvas is refused first by `lower_switches` (a `block~` inside a `switch~` canvas). A transform or a `tabsend~` window
of the owner beside a nested region is taken as beside a lagged `inlet~` (both are units of the cut tick), with no row:
an `rfft~` beside `block~ 128` in `block~ 16` (a probe kept outside this tree) renders as libpd, exact in libpd mode
and 146 dB in pdlang mode (its FFT kernel); the `tabsend~` window is not measured.
Rows (`tests/cases/nestreg.mk`, both pd modes, `exact` + `trace`, all bit-exact): `p385_g128`, `p385_l128`,
`p385_c128`, `p385_c256`, `p385_m128` (the probe's `[delay 1.5 64 samp]` made `[delay 2]`, the same 96 samples: the pd
modes refuse a sample unit, and Pd's render is the same), `p385_mix`; `nestmn.mk`, `swnest.mk` and `subtick.mk` pass
unchanged. Unit tests (`unit/subtick_tests.rs`): a pass-through `block~ 128` in `block~ 8` lags the ramp 120 samples;
`block~ 192` in `block~ 8`, a delay line beside a nested region and a nested region in a lagged canvas are refused.
For the later steps: NB2 with a hop `H < 64` (`H = N` among them) runs more than once a tick, at owner runs past the first, so
its store is split per owner run (store piece `i`, run, read piece `i`) and its slot counts owner runs as designed
above; NB4's on at a misaligned tick runs at a piece past the first too, so it needs that owner-run slot as well.

**NB2 built.** A `block~ M O` (`M` a power of two, `O` 2 or 4, no resampling, no offset) whose hop `H = M / O` is at
least its owner's `N` is a nested region (`nest::nest_region_m`, `nest::region_owner_hop`; `region.rs`
`nested_params`), for any `M`, below 64 too (`block~ 32 2`). `Shape` gains `hop` (`H`; `64 period` for every other
region), and `Shape::overlap` is `N / hop` (it was `N / 64 period`, which is 0 at `M = 32`), so `Shape::rate`, an
existing method and no field, gives the `O` that `osc~` and the filters take (`p385_ovg`'s 96 kHz, `p385_ov128`'s
192 kHz); `Shape::runs` is 1 for every region that does not resample (it gave 2 at `M = 32`). No control-crate and no
`unit.rs` change. Two cases in `emit`. A hop of at least 64 (`block~ 256 2` in `block~ 16`) runs at the owner's
first run of a due tick, every `H / 64` ticks, and is NB1's split store with the root region's overlap-add: no new
code. A hop below 64 runs `64 / H` times a tick; as `H` divides 64 the due owner runs are the same pieces every tick
(those starting at a multiple of `H`), so, unlike NB1's forecast above, the slot still counts ticks (modulo
`max(M, 64) / 64`, 0 for `M <= 64`) and no owner-run cell is needed. The tick is a loop over groups of `H` samples:
store the group's first `N` input samples at ring word `w = (64 t + g H) mod M`, run (window from `(w + N) mod M`,
oldest first; add head `w`), store the group's other `H - N`, read and zero the group's `H` output words at `w`.
That is Pd's shifting `inlet~` ring and the hop-advanced `outlet~` head of the rule above, and a ring shorter than a
tick wraps per group. A `line~` in a nested region whose block or hop is below one tick is refused by its own text
(`control::line_block` takes neither: its ramp's rate there is not modelled). Refusals: a hop below the owner's block
(`H < N`, `p385_ovh`'s `block~ 16 4` in `block~ 8`) names the hop and both blocks, "its hop of 4 samples is below its
owner's block, so Pd runs it 2 times within one run of its owner"; `nest::delay_refusal` says "at every run of its
owner" for `H = N`. Rows (`tests/cases/nestreg.mk`, both pd modes, `exact` + `trace`, all bit-exact vs libpd):
`p385_ov32`, `p385_ovg`, `p385_ov256`, `p385_ov128`; the other `p385_` rows, `nestmn.mk`, `swnest.mk` and
`subtick.mk` pass unchanged. Unit tests (`unit/subtick_tests.rs`): a pass-through `block~ 16 2` in `block~ 8` gives
`2 4 6 ...` from sample 8 (`p385_ovn`, a probe kept outside this tree, renders that in libpd); the refusal test's
second assertion is now `block~ 16 4` in `block~ 8` and the hop text. For NB4: the group loop is the run-several-
times-a-tick addressing a `switch~ M` with `M <= 64` needs (`H = M`, groups of `M / N` owner runs); a misaligned on
moves the due piece within the group, which the group loop does not yet model (a phase cell choosing the piece, and
the ring read from that piece's word, as `p385_swr`'s rotated window).

**NB3 built.** A `switch~` with no block size, or a block `M` that divides its owner's (`M <= N`, overlap 1, no
resampling, no offset), in a canvas below one tick is a gate (`region.rs` `gated_nest`, asked by `check_sub_tick`'s nest
walk): the walk lets its canvas through and `lower_switches` does the rest as at the root, the plain `switch~`'s hidden
`sig~` or SW1's `block~ M` with a flag, `Signal::Gate` on the canvas's exits. No change in `switch.rs` and no new state.
A size is compared before `switch::args_ok` is asked: `switch~ 64`, no reblock at the root, is `M > N` here. A
`tabsend~` in such a canvas is refused by SW1's text (`SWITCH_SUB_TICK_TABSEND_REFUSAL`): its window unit is not modelled
together with the off state; the walk refuses it itself, because a hand-written `*~ 1` in front of the sender reads as
the carrier of that window. Other refusals are those of the parts: a `block~` canvas inside the gated one, a sized
`switch~` nested in another `switch~`, and `check_sub_tick`'s classes (`snapshot~` among them). A bang into a
`switch~` with no size keeps the root's rule (`bang_safe`), one into a sized one is refused.
Rows (`tests/cases/nestreg.mk`, both pd modes, `exact` + `trace`, all bit-exact vs libpd): `p385_swle`, `p385_swdl` (a
delay line inside), `p385_swgen`, `p385_swmsg` (a message while off), `p385_swlag` (inside a lagged canvas),
`p385_swsw` (a `switch~` in a `switch~`); `swnest.mk` unchanged. Probes kept outside this tree, exact in libpd mode and
at least 268 dB in pdlang mode: the gate beside a transform of its owner, before and after a lagged canvas and a nested
region, and on from load. Unit tests (`unit/subtick_tests.rs`): a gated counter in `block~ 16` goes on from its last
value; the `tabsend~` refusal.

**NB4 built.** A `switch~ M` whose block is above its owner's (`N < M`, `M` a power of two, overlap 1, no resampling, no
offset; `M <= 64` too) in a canvas below one tick is a nested region with a flag (`nest::nest_region_m`, which reads the
patch, as the owner's block decides). `lower_switches` sends it to the region route (`switch_to_flag`) before the
canvas-below-one-tick one, and writes the region's box as `block~ M -1` marked with the flag: an overlap below 1, which
Pd reads as 1, keeps every other reader from taking `block~ 32` for a canvas of its own (`nest::NEST_SWITCH_OVERLAP`).
Two changes from the design. One cell, not two: `reg<R>_phase` is 0 while the canvas was off in the last tick, else 1 +
Pd's phase; it takes the place of `reg<R>_runs`, which a region of overlap 1 does not have. And `reg<R>_slot` counts
ticks modulo `P = M / N` (not `M / 64`), the value an on sets the phase to. The tick is a loop over the owner's runs
(`region.rs` `emit_phased`), neither NB1's split store nor NB2's groups: run `j` stores its `N` input samples at word
`((j - 1) mod P) N`, runs the body when the phase is 0, with its window and add head at word 0, and reads and zeroes the
`N` words at `(j mod P) N`. That is Pd's code step for step, so an aligned on, a misaligned one (the rotated window) and
the tail of the last run after an off are no cases of their own. A `block~` nested region keeps its split store or
groups, and its IR. No control-crate, `unit.rs` or `abi.rs` change.
Refusals: a bang (`SWITCH_BANG_REFUSAL`) and a `set`; a delay line beside the region ("a delay line beside a `switch~
32` canvas") and a lagged owner ("in a `switch~ 32` canvas whose owner ..."); a `line~` in it at `M < 64`, by NB2's
text, and at `M = 64`, by its own (`control::line_block` gives a block of one tick the root's `line~`, whose step the
region's run does not have); a transform in it, as in any nested region; an overlap or a block that is no power of two
(`SWITCH_ARGS_REFUSAL`).
Rows (`tests/cases/nestreg.mk`, both pd modes, `exact` + `trace`, all bit-exact vs libpd): `p385_sw32`, `p385_sw128`,
`p385_swr`; the other `p385_` rows, `nestmn.mk`, `swnest.mk` and `subtick.mk` pass unchanged. Probes kept outside this
tree, bit-exact in both modes: `switch~ 4` in `block~ 1`, `switch~ 16` in `block~ 8`, `switch~ 64` in `block~ 32`, one
inside a plain sub-patch, one beside a `block~` nested region, on from load, and with `osc~`, `lop~`, `line~` (`M` 128
and 256) and a `sig~` of messages inside. Unit tests (`unit/subtick_tests.rs`): a pass-through on from load lags the
ramp `M - N` samples (`switch~ 64` in `block~ 8` among them); an on at an odd tick starts at the owner's second run with
each run's halves swapped, an on at an even tick in order; an off plays the last run out and the next on goes on from
the frozen state; the bang, delay-line and `line~` refusals.

Not designed here, each refused by its own text today and named with what it needs: a delay line beside a lagged
`inlet~` or a nested region (the cut tick's segments read every line before any is written: each line's ring would be
written in the segment of its `delwrite~` and read in a later one, by Pd's sort order across the cut); a message into a
lagged `inlet~` (Pd forwards it through the `inlet~`'s message outlet, `vinlet_fwd`, `src/g_io.c` 163-170, to the
canvas's boxes: a control edge beside the lag unit); and a `bang~` in a nested region (Pd's clock re-armed by each run,
`ran_this_tick` keyed on the owner's runs).

### 9.4 Shapes that stay refused

| Shape | Why |
|---|---|
| A bang into any `switch~` | `block_bang` runs outside the tick grid, reads the inlet buffer in storage order and, below one tick, rotates the positions (`psw_bang24`, `psw_n16`). A patch source of a bang is refused at compile time (`SWITCH_BANG_REFUSAL`); a host bang into the host-only receive of a region `switch~` or of one below one tick is refused at the call (`pdlang_send` answers 0; SW2, SW1). Below one tick the compile-time refusal holds also on a canvas with no state |
| A run-time `set` | resizes the rings and the period at run time (`d_ugen.c:1130-1158` runs at DSP start only) |
| A `switch~` period not a power of two | `u_phase & (period - 1)` is no tick phase (`psw_p3`) |
| Down-sampling (`block~ N 1 1/D`) with `D` above 64, an overlap above 1 or `N` no power of two | 9.6, DS1-DS3 built for `D` a power of two up to 64 and any power-of-two `N`: these shapes keep "resamples down", a `D` that is no power of two its own text; every refusal of 9.6 "Kept refused" and the window classes below `N = 64` (DS1 built) stay |
| Up-sampling at a block size that is no power of two | Pd's `max(R, N)` rings with a rounded-down period are not modelled; `block~ 192 1 4` crashes the libpd render |
| Resampling with overlap above 1, or inside a `switch~` | no corpus row; the ring heads of 9.2 and the resampler state interact untested |
| An offset argument (`region.rs:698-699`) | no corpus row; shifts the phase of the bash (`d_ugen.c:1130-1158`) |
| A root-canvas `block~` / `switch~` | the root is the patch's own tick (`BLOCK_REBLOCK_REFUSAL`, `switch.rs:306`) |
| Two `switch~` / `block~` in a canvas, nested reblocks | as today (`region.rs` `check`); inside a canvas below one tick, a `block~ M > 64` that is a power of two with overlap 1 is built (9.7, NB1), and a power-of-two `block~ M O` with `O` 2 or 4 and a hop `M / O` at least the owner's block (NB2); a hop below it keeps its own refusal. A `switch~` there is built with no size or one at most the owner's (NB3, a gate) and with a larger power of two and overlap 1 (NB4, a nested region) |

### 9.5 Risks

- **`lin` arithmetic.** `d_resample.c:72-98` mixes double and float; libpd is built with `-ffast-math`, so the exact order of
  operations must come from the library's disassembly, not the C, before `prsm_*` rows can be exact.
- **Flag timing.** Pd reads `x_switchon` once a tick, in `block_prolog` (`d_ugen.c:306`); the region must read its flag once,
  at the call, not per sample. SW2's rows put the float in host blocks of 512 and of 64 so that it lands on different ticks.
- **Dead drivers.** Four of the eight census `switch~` boxes are driven only by dead GUIs. A `switch~` starts **off**
  (`switch_new`, `d_ugen.c:258-259`; a `block~` starts on, `:163-164`), so under BT5b4c's dead-source rule such a canvas is
  silent for good while its rings still run; SW2 must build it so (the flag constant 0), not drop the `switch~`.
- **`rate_factor`.** A ratio of two powers of two since DS1 (`Rate { num, den }`, `O U` over `D`), each caller changed
  (9.6 "DS1 built"); a caller added later that compares `num` with 1 or multiplies by it alone, dropping `den`, is the
  risk left.
- **Phase origin.** The bash equals `slot mod period` only while `u_phase` and the region's slot both start at 0 at DSP
  start; a DSP restart that resets one and not the other breaks SW2.
