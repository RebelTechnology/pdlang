# DESIGN — The block unit: one internal boundary for FFT objects and reblocked canvases in libpd / pdlang mode (spike; G6, DEL5)

Status: design and measurement only; no compiler file changed. hvcc mode is out of scope (hvcc has no FFT class,
`docs/HVCC-SCOPE.md`). Third-party externals are a non-goal here: section 2.6 only keeps the signal-edge part of the
seam open for a unit whose body is code pdlang did not emit (`docs/PROPOSAL-EXTERNALS.md` reuses it later).

**Sources and how every number was made.** pdlang files are at project main `6689185c`; Pd files are cited as
`src/<file>.c` of Pd 0.56-5 (`f009fd8d`, `sh harness/pd_src.sh`). Every cited line was opened. Measured with the
census and probe scripts kept in the spike's evidence directory (named below): `census.py`, `census_summary.py`,
`census_classes.py` (Python, no network), `fft/fftprobe.c` + `fft/build_fftprobe.sh` (C driver linked against the image's
`/opt/libpd/lib/libpd.a`), `fft/armsize.sh` (arm-none-eabi-gcc 13, `-mcpu=cortex-m4 -mfpu=fpv4-sp-d16`), `latency/`
(`pd_render_driver` against libpd), `refusals/` (pdlang's debug build). Unknowns are listed in section 7 (C6).

## 1. Census (measured)

`census.py` parses `#N canvas` / `#X restore` nesting and `#X obj` lines of every `*.pd` under a root; the canvas of a box is
the innermost open canvas; each row lists the chain of enclosing canvases with the `block~` / `switch~` each holds
(arguments: block size, overlap, upsample). Raw rows: `else_all.txt`, `plib_all.txt`, `fm_all.txt`; totals:
`else_summary.txt`.

| Library | `.pd` files scanned | FFT-class boxes |
|---|---|---|
| ELSE `ea4610c` (`/work/pd-libs/pd-else`) | 1592 | 127 boxes in 51 files |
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
`harness/forms/vanilla-0.56-5.tsv`, lines 196-200, and need no reblocking), then the reblocked canvas.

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
bit for bit in libpd's own render (`harness/plibpd.py --rows`, 48 kHz, 64-frame blocks; `-fcompat=libpd` and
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
pdlang writes a delay line before the last segment only in the first ...". A `vd~` Pd sorts after its writer inside a
canvas below a tick keeps its own refusal (`unit/subtick_tests.rs`). Tests: `lower/unit/vdline_tests.rs` (the lifted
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
it now sets that inlet's Pd scalar (`control/desugar.rs` `pd_sigscalar_inlet`, rows p340), and clickstrings1 renders
53.50 dB in both pd modes (`ch=56.54/53.50`).

Cause 2, fixed: the run-time queue sent a `set ...` message into a message box as a trigger, so the box output its
own atoms instead of replacing them with the message's atoms and sending nothing (Pd's `message_set`, `src/g_text.c`).
The queue now models `set` for a box of float atoms alone (no `$k`, `,`, `;` or `send`) that a message box starting
with `set` is wired into: one state cell per atom, a `set` of as many floats stores them, any other message outputs
them (`control/qsim.rs` `pd_msg_set` / `pd_msg_cells`, rows p342; `add*` and the other shapes are refused by name).
clickstrings1 renders 166.91 dB in libpd mode (`ch=171.74/166.91`) and 166.59 dB in pdlang mode (`ch=170.84/166.59`),
the Pd-equivalent variant's figures, and compiles with no refusal in either mode. What it was, measured before the fix
(the static schedule already modelled `set`, `sim.rs` `pd_msg_method`): clickstrings1 feeds two `line~` that way: the root's
`[set $1( -> [0.914062(` and `[set 1 $1( -> [1 343.75(` (the `tabread4~ $0sample2` read position) and `pd clix`'s
`[set 0 $1( -> [0 78.2812(` (the click envelope's decay). Its render is sample-exact up to the counter's first nonzero
step (891.09 ms, tick 668), the first time those boxes are re-filled, and differs from there on. A minimal patch,
`[metro 200] -> [0.25( -> [t b f]`, right outlet `[set $1(` into `[0.9(`, left outlet bangs it into `[sig~]`, renders
-8.30 dB vs libpd (the same with `[delay 100]`, which the static schedule runs, is inf). The Pd-equivalent variant
`git show 8549208c:harness/variant-specs/cs1_msgset.py` (each re-filled box -> `[f]` / `[pack]` holding the value on its cold inlet,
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
clock is one of these last-segment kernels; a region's `bang~` queues only in a tick its region ran (BT5b10).

### 2.3 Whole ticks, the host call and the K7 split

A unit sees the whole tick: the 64 input samples of tick `t` are all needed before any output sample of tick `t` exists, so a
zero-latency unit forces the tick to run as segments A, unit, B. What that means for the two places pdlang splits a tick:

- **Host call sizes.** `pdlang_process(ctx, float *const *out, n)` takes `n` per call (`docs/STATE-ABI.md` "Entry points"; the pd-mode probes are driven with host blocks of
  37, 64 and 480, `docs/DESIGN-pd-ticks.md` section 1), and a segmented tick cannot
  be split by a call boundary without latency. Rule (built, BT6): a patch with a unit processes whole ticks, and a staging in
  the ctx (`unit_stage_*`, `docs/STATE-ABI.md` "Calls of any length") lets a call take any `n`. Without `adc~` the patch
  computes ahead as a buffering libpd host does (`harness/pd_render_driver.c`'s `--host-block` emulation computes the whole
  ticks still needed): a call runs the ticks that cover it, the last one into a 64-frame output staging whose rest (0-63
  frames per channel) the next call hands over first, so the output is the 64-frame host's with no latency for every `n`.
  With `adc~` a tick cannot run ahead of its input: while every call is a multiple of 64 the ticks run straight (no
  latency); from the first call of another `n` on, the input is collected into a 64-frame staging and a tick runs when its
  64 input frames are in, the output 64 frames late. A host message is delivered at the start of the next tick computed
  after the send, which with computing ahead is what the buffering libpd host does.
- **K7 / K4 host messages (pdlang mode).** libpd mode delivers every message at a tick start, which a segmented tick
  matches. Pdlang mode (`docs/DESIGN-pd-ticks.md` "pdlang mode: host messages at their own sample") splits a run at a host
  message's sample (`abi.rs:343`). A split cannot be honoured across segments: a message delivered at sample `m` of segment A
  is visible to the consumers of segment B at samples `< m` too, because B runs after A has finished. What Pd does for a
  message arriving mid-tick is the tick-boundary rule (rule T, `docs/DESIGN-pd-ticks.md` section 1). So in a patch with a unit,
  pdlang mode delivers host messages at the next tick start, as libpd mode does: a deviation row in `docs/DESIGN-compat.md`,
  and a decision for the operator, who set K4 (host messages at their own sample): see section 7, question Q1. A unit does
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
`ifft~` of libpd's kernels against four candidates. SNR as `harness/sweep.py`'s (`10 log10(sum ref^2 / sum err^2)` over the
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
at `N / 2` each). Speed on Cortex-M4 is not measured (C6).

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
- **`harness/check_layers.py` / O1.** The guard scans only the front end and `control` (`FRONT_ROOTS`, `CONTROL_ROOTS`): it
  forbids them `lower`, `inkwell` and (front) `crate::control`. Nothing in this design adds a use there; every task's DoD runs
  `python3 harness/check_layers.py`.
- **`pub` surface not to widen.** Everything new is `pub(super)` or `pub(in crate::lower)`, as `switch.rs` and `tabsig.rs` do
  (`lower/eval/tabsig.rs:3818`): the crate's public API (`compile.rs`, `lib.rs`) and `Patch` / `ControlPlan` stay as they are.
  No exported symbol was added (BT6 left `pdlang_block_quantum` out: a unit patch takes any `n`).
- **Ctx layout (D121, `docs/DESIGN-memory.md` 2.1 and 6).** `StateAlloc` (`lower/rt.rs:56`; `alloc_words` `:120`, `alloc_block_in`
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
- **Files and who owns them.** Checked with `git grep` at `6689185c`: `lower/rt.rs`, `lower/build.rs`, `lower/abi.rs`,
  `lower/eval.rs`, `lower/eval/tabsig.rs`, `crates/pdlang-driver/src/driver/header.rs`, `docs/STATE-ABI.md` exist; the ctx-ABI tests
  are `lower/tests.rs`, `lower/delay/precision_tests.rs`, `lower/eval/tr4float_cycle159_tests.rs` and
  `crates/pdlang-driver/src/driver/tests.rs` (PLAN.md "Ctx blocks"). A codegen step owns those alone: **BT1** (the cut: `abi.rs`,
  `build.rs`, `rt.rs`, `eval.rs`, `signal.rs`, `STATE-ABI.md`) and **BT4** (the region: the rings) are codegen steps; **BT2** and
  **BT3** add classes through the new `lower/unit/fft.rs` and need, from the shared files, only a line each in
  `lower/resolve.rs` / `delay.rs` (class tables): they can run in a cycle with no other codegen step; **BT6** touched
  `lower/unit.rs`, `lower/rt.rs`, `lower/abi.rs` and `STATE-ABI.md` (the staging slots) and is a codegen step.

## 6. Build tasks

Sizes are the spike's estimate (tool calls): none is measured. Each task: one topic, a Definition of Done of at most five
items, probes named, the Pd rule it implements. Every task runs `python3 harness/check_layers.py`, `gate worker`, and, as a
codegen step, `tests` (the table and vanilla-object rows) and `plibpd-gate` (PLAN.md "Ctx blocks").

**BT0 (independent of the seam, small, ~40 calls): refuse what is not built.** Two defects found while measuring (section 7, D1
and D2): a reblocking `block~` in a non-switch canvas is silently accepted in libpd and pdlang mode, and a signal cycle
overflows the stack. Owned files (by the guard names): `crates/pdlang-control/src/control/classes.rs` (`NEUTRAL_UNCONNECTED`,
`:459`), `lower/switch.rs`, the forms table row of `block~` (`harness/forms/vanilla-0.56-5.tsv:247`), the cycle check's home
file. DoD: a `block~` / `switch~` whose arguments do not keep 64 (`tabsig.rs:3822`, `block_args_keep_64`) is refused in the pd
modes with a text naming it, in any canvas; a true signal cycle exits with a refusal naming a member in all three modes;
`pblock256.pd` and `pcycle.pd` of the spike as probes (refusal rows).

**BT1 (FIRST seam task, ~150 calls): the cut with an identity unit.** Goal: the segment driver, taps, `Signal::UnitOut`,
the cycle check, one test-only unit class, and byte-identical IR for every patch without a unit.
- Owned files: `crates/pdlang-codegen/src/lower/abi.rs`, `build.rs`, `rt.rs`, `eval.rs`, `signal.rs`, `unit.rs` (new),
  `unit/unit_tests.rs` (new), `lower.rs` (the `mod unit;` line), `delay.rs` (`pd_order_src` and the cycle check),
  `docs/STATE-ABI.md`, `lower/rt/blocks_tests.rs`.
- Pd rule: `src/d_ugen.c:1259-1280`, `:1293-1334` (the order the sort gives, the loop check `:1307-1313`).
- Tests (unit): (1) a patch with no unit lowers to the same module text as the base (the IR compared inside the test for
  `osc~ -> *~ -> dac~`, a delay patch, an `s~` / `r~` patch, the three modes); (2) an identity unit (`#[cfg(test)]` class
  `block_unit_copy~`, one input one output) between `osc~` and `dac~` renders the `osc~` bit for bit; (3) the same with a
  fan-out (`osc~` to both the unit and `dac~`'s other channel: one phase advance per sample, the tap); (4) two identity units in
  series (levels 0, 1); (5) a unit inside a feedback through `delwrite~` / `delread~` builds, a true cycle is refused naming the
  unit; (6) `n = 64`, `512`, and a patch with a `line~` message mid-tick sees the tick's value in both segments.
- Probes: none vs libpd (the identity unit has no Pd class).
- DoD: (1) tests 1-6 pass, the ctx-ABI tests stay as they are; (2) irdiff, release, base = the commit the branch was rebased on:
  `ci/container.sh run bash harness/irdiff_mode.sh <mode> <base-bin> <branch-bin> <out>` for `hvcc`, `libpd`, `pdlang` on the default
  rows, each **0 differing rows** (copies of both binaries in the scratch, each run detached, about 12 minutes, log in the evidence
  dir, polled by its `.rc`); (3) `docs/STATE-ABI.md` documents the slot names and the `n % 64 == 0` requirement of a unit patch
  (a call with another `n` writes nothing; BT6 lifts it); (4) `check_layers.py` exit 0; (5) `gate worker` plus the full gate's `tests`
  and `plibpd-gate` unchanged.
- Irdiff plan in one line: three runs of `irdiff_mode.sh`, one per mode, expected 0 differing rows because no default row holds a
  unit and the new `SampleGraph` fields are empty; any differing row is a refactor error, fixed before anything else.

**BT2 (~120 calls): `fft~` and `ifft~` at the 64-point tick.** Classes `fft~`, `ifft~` (`src/d_fft.c:102-141`, `:84-99`; `fft~` =
`mayer_fft`, `ifft~` = `mayer_ifft`, unnormalised; the in-place copy cases `:122-141` are the same result). Generic radix-2
emitter, double (libpd mode) and float (pdlang mode); the signal inlets' scalar form (a float into inlet 0 is a constant signal,
`CLASS_MAINSIGNALIN`, `:158`) is the existing machinery. Owned: `lower/unit/fft.rs`, `lower/resolve.rs` (class table), `delay.rs`
(`pd_order_src`), `harness/forms/vanilla-0.56-5.tsv` (rows 196, 197), `docs/STATUS.md`, `docs/OBJECTS.md` (regenerated),
`docs/DESIGN-compat.md` (the float-kernel row), the block-unit rows (`tests/cases/blockunit.mk`, `tests/patches/blockunit/`,
`tests/deviations.tsv`). Probes (>= 8, prefix `p<n>`): fft of an `osc~` at 64; fft -> ifft round trip (gain
1/64); fft with a signal in the imaginary inlet; ifft of `phasor~` / `osc~` spectra; fft of a `hann`-windowed sine (a `cos~` of a
`phasor~`); fft feeding both `dac~` channels (re, im); a fan-out (the same `osc~` into the unit and `dac~`, the tap); two `fft~`
in series (levels 0, 1); the unit behind a `delwrite~` / `delread~` loop of 128 samples; a refused cycle (negative); a refused
`fft~` in a `switch~` canvas (negative). DoD: (1) both classes lowered in libpd and pdlang mode, hvcc mode keeps the refusal;
(2) every probe >= 120 dB (libpd mode expected inf) and line-exact in both modes; (3) rows 196-197 moved, `OBJECTS.md`
regenerated, the `tests` leg and `vanilla-inv` pass; (4) kernel SNR test in the unit tests at 64, 128, 1024 (the spike's numbers:
inf double, >= 135 dB float); (5) `gate worker`.

**BT3 (~100 calls): `rfft~`, `rifft~`, `framp~`.** `rfft~` (`:192-230`: transform, then `sigrfft_flip` of the upper half into the
imaginary outlet negated, zeros above bin `n/2`), `rifft~` (`:263-306`: re in `[0, n/2]`, im flipped into `[n/2+1, n)`, `mayer_realifft`
scaled by 2 in `d_fft_fftsg.c:223-224`), `framp~` (`:342-398`: the neighbour formula of the `while (n--)` loop, `sigsqrt_perform`
`d_math.c:295` is `sqrt` (inf dB class, as `sqrt~`)). Rows 198-200. Probes (>= 8): rfft of a sine at 64; rfft -> rifft round trip;
rifft of a hand spectrum; the packed layout (bin 0, bin `n/2` real only); framp~ of an rfft~ of a sine (frequency and amplitude
outlets); framp~ with a silent input (the `pow > 1e-19` branch); rfft~ with its right inlet's imaginary half-spectrum; rfft~ in series
with a gain and `rifft~`. DoD as BT2 for the three classes. Exit rows: all five `fft~` family rows lowered.

*Built.* `rfft~` and `rifft~` run `emit_fft` over the full 64 points (`lower/unit/fft.rs`: `emit_rfft` feeds the real signal and a
constant zero vector, then stores Pd's zeros above bin 32 and at the imaginary outlet's bins 0 and 32; `emit_rifft` rebuilds the
Hermitian spectrum from bins 0..=32 and `-im` mirrored, ignoring the imaginary parts of bins 0 and 32 and everything above bin 32);
a packed real transform would halve the arithmetic and is not done. `framp~` (`lower/unit/framp.rs`) is Pd's loop as a binary32
loop over samples 1..=30 with selects for the two branches, `pow > 1e-19` compared as a double, then `llvm.sqrt.f32`; it has no
float deviation, so it is the same code in every mode. `fft-float` covers `rfft~` / `rifft~`, except in a patch that holds a
`framp~`: its threshold tests (`pow <= 1e-19`, `|detune| > 2`) flip on a binary32 spectrum, so `build_plan` runs every transform of
that patch in binary64 in pdlang mode too (rows `p244n` .. `p244r`). A float on inlet 0 (and inlet 1) of
all five classes becomes a message-fed `sig~` in `insert_binop_vars`. Measured on `tests/cases/blockunit.mk` (13 `p244` rows and
`p243m_floatleft`): pdlang mode 137.26 .. 147.97 dB (`p244g_frampsilent` inf); libpd mode 2 rows inf (`p244a_rfftosc`,
`p244g_frampsilent`), the rows with a transform 176.94 .. 324.68 dB (an ulp where a result cancels: the radix-2 kernel is not
Ooura's `rdft`), and the three rows through `framp~`'s amplitude outlet 144.78 .. 147.03 dB: libpd.a's `-ffast-math` `sigsqrt_perform`
is vectorised with `rsqrtps` and a Newton step, one binary32 ulp from the IEEE square root, on 808 of 48128 samples of `p244m`
(`framp~` alone). All 14 rows have line-exact traces in both modes.

**BT4 (~150 calls): the reblocked canvas.** Static `block~ N [overlap]` / `switch~ N [overlap]` regions (`N` a multiple of 64,
`>= 64 * overlap`, no resampling, no offset, no run-time `set`; a load-time constant `set N O` folds in). Rule: `src/d_ugen.c:1113-1162`,
`:1217-1246`, `:1259-1280`, `:1333-1334`, `src/g_io.c:198-309`, `:457-666`. Codegen step (rings): `abi.rs`, `rt.rs`, `build.rs`, `eval.rs`,
`unit/region.rs`, `STATE-ABI.md`. Probes (>= 8, `tests/cases/blockunit.mk`): the `platency` rows (`block~ 256`, `block~ 1024 4`, `block~ 128`,
`switch~ 256`) with their `N - B` start; an inner gain; an inner stateful object (`osc~` phase advancing `N` per run); the
overlap-add of `block~ 512 4`; two regions in series; a region inside a region; refusals (`block~ 32`, `block~ 128 4`, `block~ 100`,
overlap 3, a run-time `set`, a root `block~ 1024`). DoD: Pd's `N - B` delay and overlap-add matched in both modes at >= 120 dB; the
refusals named; `gate worker` + the three legs; irdiff 0 differing rows for every row without a reblocking `block~`.

*Built (stages A and B; C refused by name).* A `block~ N [overlap]` over a sub-patch is a unit of `UnitBody::Region`
(`lower/unit/region.rs`): its inputs are the canvas's `inlet~`s (the parent's signals), its outputs the `outlet~`s, read in
the parent as `Signal::UnitOut(block node, port)`. The body is the ring procedure of 2.4, emitted at the tick boundary: the
tick's 64 samples into the inlet ring, every `N / overlap / 64` ticks a per-sample loop over `N` samples calling `eval_node`
on each outlet's inner tree (its `inlet~` leaves seeded from the ring under `unit_out_key(inlet node, 0)`) and adding into the
outlet ring, then 64 samples out. It does not call `emit_block_loop` for the inner graph: the inner class set (`osc~`
`phasor~` `noise~` `sig~` and the binops, constant arguments, signal wires) needs none of its header, queue or clock
machinery, and `eval_node` over a fresh memo per sample is the same lowering the outer loop uses (an `osc~`'s phase is the
ctx cell it always is, advancing `N` samples a run). The inner trees travel as extra entries after the parent's inputs in
`unit_inputs` (so the FMA pass sees them) and are never visited by the outer segments. Pd's start-up (phase 0 at the first
tick, the window the first run sees is zeros then the first 64 samples) is the model, and the 13 `p280` rows of
`tests/cases/blockunit.mk` match libpd in both pd modes, **inf dB** each, line-exact:
`p280a` pass-through at `block~ 256`, `p280b` `1024`, `p280c` `128`, `p280d` an inner `osc~` (no inlet: no delay), `p280e` an
inner `phasor~` plus a scaled input, `p280f` `block~ 512 2`, `p280g` `512 4`, `p280h` `256 4`, `p280i` two regions in series,
`p280j` two `inlet~` and two `outlet~`, `p280k` the tap beside the direct `osc~`, `p280l` a plain sub-patch inside the
region, `p280m` the region as an abstraction (the pd modes flatten an abstraction as a sub-patch). A region takes host
calls of any length through the unit patch's staging (2.3, BT6). Refused, each text naming the `block~` and the cause (unit tests in `unit/region_tests.rs`
per pd mode): the root canvas, a size that is not a multiple of 64 and not a power of two below 64 (100, 96, 63; the power of two is BT5b4d's), an overlap other than 1, 2, 4
(3, 8), a hop below 64 (`128 4`), resampling, an offset, a `set` or any message into the `block~`, two `block~` / `switch~` in
one canvas, a reblocked canvas inside another (stage C is not built), a float or message into an object of the canvas, a canvas
without an `outlet~`, any signal class outside the set (naming it), a reblocking `switch~` (BT4b). An `osc~` / `phasor~` in a
canvas with an overlap above 1 was refused here (Pd runs the canvas at overlap times the parent's sample rate,
`src/d_ugen.c:1143`); BT5b26 builds it at the canvas's rate. Limits kept: Pd takes a region's phase from the global tick count `u_phase` when the DSP chain is compiled
(`src/d_ugen.c:1154`, `:409`; `u_phase` counts every DSP tick since the process started and is never reset), so a host that
turned DSP on after ticks had run, or recompiles the chain mid-run, starts the runs at another phase; pdlang's tick counter
starts at 0 in `pdlang_init`, which is Pd's phase for a patch loaded and started on a fresh libpd (the harness). A region's
`inlet~` the parent leaves unconnected reads zeros, an `outlet~` nothing feeds outputs zeros; a canvas whose owner chain the
front end did not record (a plain sub-patch beside the region that holds a class outside the set) counts as below the
region and is checked too, so such a sibling can refuse a region it does not belong to.

**BT5 (~100 calls): FFT objects inside a region (pvoc shape).** The inner graph is segmented: `rfft~` / `rifft~` over `N` points, a
`hann` window table read by `tabread4~`, overlap 4. Probes (>= 8): `block~ 1024 4` and `block~ 2048 4` analysis-resynthesis (rfft -> rifft
with a windowed overlap-add; identity within 1/N), a spectral gain, `framp~` on the region's spectrum, a region with an `rfft~` and a
`delwrite~` loop of one block, and the refusals (an `fft~` in a canvas of length 100, `N` = 2). DoD as BT4.

*Built (BT5a: the FFT family in a region; BT5b1 and BT5b2 follow, BT5b3 is `tabwrite~`, `tabread4~` and the control side).* `fft~`, `ifft~`, `rfft~`, `rifft~` inside a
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
  `N` up to 4096 builds (a unit test), and the `N` = 2048 row (`p283c_rt2048`) compiles for `thumbv7em-none-eabihf` (31920
  bytes) and `wasm32` (29204 bytes) with no stack array of work vectors. The patch's own 64-point units keep the stack array.
- **Measured** (11 `p283` rows, `tests/cases/blockunit.mk`, worst channel dB vs libpd, libpd mode / pdlang
  mode, every row line-exact): `p283a` `rfft~ -> rifft~ * 1/N` of a non-aligned `osc~` at `block~ 512` 335.29 / 136.83, `p283b`
  `128` 200.34 / 137.65, `p283c` `2048` 332.95 / 135.62, `p283d` `block~ 1024 4` (scale 1 / 4N) 330.89 / 139.26, `p283e` a
  spectral gain of 0.5 on each outlet 335.29 / 136.83, `p283f` the packed half spectrum straight to two `outlet~`s inf / 139.03,
  `p283g` `fft~ -> ifft~` with `sig~ 0` at `block~ 256` 335.20 / 137.68, `p283h` two pairs in series 332.57 / 132.83, `p283i` a
  `noise~` read by the transform and directly 192.56 / 136.74, `p283j` the region beside the direct `osc~` and an outer 64-point
  pair 197.78 / 136.83, `p283k` `block~ 512 2` with `fft~ -> ifft~` 332.34 / 138.44. No row needs binary64 in pdlang mode.
- **Refused by name** (unit tests per pd mode in `unit/region_tests.rs`): a transform in a canvas whose `N` is not a power of two
  (`block~ 192`, `384`: Pd's own error and zero output), below 64 (`block~ 32`: a canvas below one tick refuses a class that reads the block length, BT5b4d), `tabread4~`, `tabsend~`,
  `expr~` and the other classes outside the set, a float or message into a transform in the canvas (the existing rule
  and text), and, as before, a reblocking `switch~`, a reblocked canvas inside another. (An `osc~` / `phasor~` at overlap above
  1, refused here then, is built since BT5b26.)

*Built (BT5b1: `sqrt~`, `clip~`, `framp~` and a read-only `tabreceive~` in a region).* The region's class set (`region_signal_ok`,
`unit/region.rs`) is `switch~`'s plus `sqrt~`, `clip~` and `tabreceive~`; `switch.rs` keeps its own list, so a `switch~` canvas
moves nowhere. `sqrt~` and `clip~` are per-sample and stateless: the inner loop's `eval_node` runs them as it does outside a region
(no new IR). `framp~` is a unit over the canvas's block (`region_unit_ok`: the transforms and `framp~`); `framp_body` takes `UnitCall::n`
for Pd's `n2 = N / 2` (bins `1 ..= N/2 - 2`, `1 / n2^2` before the square root, zeros elsewhere), and a patch holding `framp~` keeps
the binary64 transforms in pdlang mode as before. Unlike the transforms, `framp~` needs no power of two.
- **`tabreceive~`: index and cap.** Pd copies the first `min(points, n)` points of the table each run and writes zeros after them,
  `n` the canvas's block length. The resolver now gives `Signal::TabRecv` its canvas's block length (`tabsig::tabrecv_block`: 64
  outside every region, `N` strictly inside one by the front end's owner chain), `tabrecv_sample` caps the read at it, and the
  region's loop seeds the memo cell `TABRECV_TICK_KEY` with the sample's index in the window (`0..N`, a `sitofp` of the loop
  counter, only when the graph holds a `tabreceive~`) as the outer per-sample body does with 0..63. No ctx word is added
  (`docs/STATE-ABI.md` is unchanged).
- **The lifted refusal.** `pd_tabrecv` refused every `tabreceive~` of a patch holding any reblocking `block~` / `switch~`; it now
  refuses only the box it cannot place: a root-canvas `block~`, a reblocking `switch~`, a `block~` that is not a region, or a
  `tabreceive~` whose canvas has no owner chain recorded to the root. A region's `tabreceive~` and one outside every reblocked
  canvas lower (a plain canvas beside a region reads 64 points). A patch holding a block unit no longer refuses a read-only
  `tabreceive~` (`bgm_units`): a table a `tabsend~` or `tabwrite~` writes keeps that refusal.
- **Control layer.** `check_sig_subpatch` (`pdlang-control`, `control/classes.rs`) refuses a `tabreceive~` in a signal sub-patch with
  hvcc's order text in every mode; libpd / pdlang mode lifts it for a `tabreceive~` in the canvas of a reblocking `block~` or in a
  canvas with no signal let of its own, in a patch with no `tabsend~` (the patch of the cycle's evidence,
  `control-tabreceive-subpatch.patch`).
- **`clip~` in the pd modes.** Pd's `clip~` takes both bounds from `A_DEFFLOAT` arguments (`src/d_math.c:26`), so a missing bound
  is 0: no argument gives zeros and one argument `lo` limits to `[lo, 0]`. The lowering used hvcc's upper default 1 in every mode
  (a mismatch of -3 dB for no argument, measured against libpd outside a region too); the pd modes now default to 0. Pd's
  `x < lo ? lo : x > hi ? hi : x` equals the min / max pair only while `lo <= hi`, so a pd-mode `clip~` with a lower bound above
  the upper one (`clip~ 0.25`) is refused by name.
- **Measured** (13 `p284` rows, `tests/cases/blockunit.mk`, worst channel dB vs libpd, libpd mode /
  pdlang mode, every row line-exact): `p284a` `sqrt~` of a squared signal at `block~ 512` inf / inf, `p284b` `sqrt~` of negative
  samples inf / inf, `p284c` `clip~ -0.5 0.5` of a loud oscillator at `block~ 256` inf / inf, `p284d` `clip~` with no argument
  inf / inf, `p284e` `rfft~ -> framp~` at `block~ 512` 149.19 / 149.19, `p284f` at `block~ 1024 2` 147.33 / 147.33, `p284g`
  `framp~ -> rifft~` 171.96 / 171.96, `p284h` a 512-point Hann table at `block~ 512` inf / inf, `p284i` the table at `block~ 1024`
  (zeros after it) inf / inf, `p284j` a table of 100 points at `block~ 256` inf / inf, `p284k` no argument inf / inf, `p284l` a
  region and a plain canvas reading one table inf / inf, `p284m` `clip~ -0.5` at `block~ 512 2` inf / inf. The `framp~` rows sit
  below inf by the amplitude outlet's `sqrt` (libpd.a's vectorised `rsqrtps`, as in `p244`) and are equal in the two modes.
- **Refused by name** (unit tests per pd mode in `unit/region_tests.rs`): a `tabreceive~` over a table a `tabsend~` or a `tabwrite~`
  writes (the region's own refusals, BT5b2; over a table a control `tabwrite` / `array set` writes it is built, BT5b18), a pd-mode
  `clip~` with its lower bound above the
  upper one, a float or message into a region's `clip~` (the existing rule and text), and the classes of BT5b2 (`tabsend~`,
  `tabwrite~`, `expr~`, `tabread4~`) by the `block~` refusal, as before.

*Design (BT5b2: `expr~` and `tabsend~` across a region; the order Pd gives, measured).* `expr~` is per-sample code without state for
`$v` inlets (`sigexpr.rs`), so it joins the inner class set as `sqrt~` did (stage A). `tabsend~` is a store: Pd copies
`min(N, points)` samples of its input to the table's first points at each run of ITS canvas (`src/d_array.c:646-700`, `N` the
canvas's block length), and a `tabreceive~` copies `min(N', points)` points at each run of ITS canvas (`:734-775`); what a reader
sees follows the whole patch's DSP sort (`src/d_ugen.c:1259-1334`: the canvas's objects newest first, each with no signal input
starts a depth-first walk; a sub-canvas's chain is added where its box is scheduled, its `block~` prolog / epilog around it). The
orders were run against libpd (`plibpd`, 48 kHz, 94 x 512 frames, a `phasor~ 10` ramp of 4800 frames as the sender's input so a
sample's value names its frame; probes and decoder in the loop's evidence, `cycle280-worker1-68m7mgvz/order/`), each row at
both creation orders. What each reader sees:
- **One region, sender and receiver in its canvas** (`block~ 256`, table 512 points; rows `m1` .. `m6`): the sort is the canvas's
  own, so a receiver sorted before the sender copies the sample the sender stored at the PREVIOUS run (the table's loaded points
  before the first run), and one sorted after it the sample of the same window. Both are the sample-for-sample copy at the same
  window index, offset by one window (`N` frames) between the two orders. A table of 100 points stores and copies 100 points per
  window and the receiver writes zeros after them in both orders. At `block~ 512 2` the runs are 256 frames apart and the same
  rule holds per run. The sender's input is created before the receiver (its `inlet~` is walked last) for the receiver-first
  order.
- **A region's `tabsend~` read by a `tabreceive~` of a plain 64-sample canvas beside it** (`m7` .. `m9c`): the reader copies the
  first 64 points of the table each tick, which are the first 64 samples of the region's last window; they stay those of one
  window for `N / 64` ticks (frame lags 256, 320, 384, 448 over four ticks at `block~ 256`, then the next window's again).
  Sorted before the region the reader holds the window of the previous run at the run's own tick, sorted after it the current
  one: the same values one tick (64 frames) fresher (lags 192, 256, 320, 384).
- **A root-canvas `tabsend~` read by a region's `tabreceive~`** (`m10` .. `m12`): the sender stores its 64 points a tick, so the
  region's reader (which copies `min(N, points)` at its run, every `N / 64` ticks) sees the tick's 64 samples in window indices
  0..63 (the run tick's own when the sender is sorted first, the previous tick's otherwise: lag 0 and 64) and the table's loaded
  points, never written, from index 64 on.
- **Two regions of different `N`** (`m13` .. `m16`): the writer stores `min(N_A, points)` points and the reader copies
  `min(N_B, points)`; points the writer never stores keep their loaded values (the `block~ 256` writer and `block~ 512` reader
  show the loaded points in the second half of each window), the two runs falling on one tick at start-up in either order.

*Built (BT5b2: `expr~` and `tabsend~` + `tabreceive~` of one region).*
- **`expr~`** (stage A): `region_signal_ok` takes it; the inner loop's `eval_node` runs the box as outside a region (`$v` inlets from
  the canvas's signals, a constant expression, `;`-separated outlets), delivered `N - 64` frames late; an unconnected `$v` inlet is
  the zero buffer. The root's refusal of a `$f` / `$i` inlet holds in a region with its text (unit test per pd mode in
  `unit/region_tests.rs`; a message connection and the other forms the root refuses go through the same resolver). Measured
  `tests/cases/blockunit.mk` rows `p285a` .. `p285h`: J09's `expr~ 50 + 20 * log($v1)/log(10)` then `max~ 0` at `block~ 512` 150.15 dB in both
  modes (libm's `log` in binary32), every other row inf. `switch~` keeps its own class list.
- **`tabsend~` and `tabreceive~` in one region** (stage B, rows (i) and (iv)): `tabsig::pd_tabsend` / `pd_tabrecv` place both by
  their canvas's block length (`tabrecv_block`) and take a pair only in ONE canvas of one block length; a pair in the same canvas
  of 64 is the root's. `tabsend_runs_first` reads the canvas's own sort (`delay::pd_dsp_order_tab`). A receiver sorted after
  the sender evaluates the sender's input at the same window index (`TabFeed::Direct`); one sorted before it reads a ring of `N`
  words per receiver in the ctx (`reg<R>_tabring<K>`, `region::tab_rings`): the loop seeds the receiver's memo cell from the ring
  at the sample's index, and stores the sender's input (a `PD_BIGORSMALL` sample as 0, `tabsend_flush`) there after the sample,
  which is the previous run's sample at the next run. The ring starts as the table's loaded points. The receiver's zeros after
  `min(points, N)` come from `tabrecv_fed` with the canvas's block length (it was fixed at 64). The sender's input rides as an
  extra `unit_inputs` entry after the outlet trees. `control/classes.rs` lets both classes into a reblocking canvas of the pd modes
  and the bgm gate (`bgm_units`) no longer counts a `tabsend~` inside a region. Rows `p285i` .. `p285q` of
  `tests/cases/blockunit.mk` match libpd at **inf dB** in both modes, line-exact.
- **Refused by name, with what Pd does** (unit tests per pd mode): a region's `tabsend~` read outside its canvas or a reader of a
  `tabsend~` outside its canvas (`pd_tabrecv`: "written by `tabsend~` ... in a canvas of N samples and read in a canvas of N'"):
  the plain reader would hold the first 64 points of the last window for `N / 64` ticks, and the order across canvases is the
  whole patch's sort, which the region's own loop does not carry; a receiver sorted before its sender in a region that also holds
  a transform (`region::ring_refusal`: the cut loop's segments are not given the ring). Left for BT5b3, as before: `tabwrite~`,
  `tabread4~`, a control object in a region, a control reader of a table `tabsend~` writes, `osc~` / `phasor~` at overlap above 1
  (built by BT5b26).
- **Reported, not changed:** a `floatatom` or a control `tabread tt` with no incoming message inside a region COMPILES (probed in
  both pd modes: no diagnostic; neither is a signal object, and the region's message check fires only when a connection reaches
  a box). A message into any box of the canvas keeps the refusal "a float or message into `X` ... inside the reblocked canvas".

*BT5b3 Design (a table class in a plain signal sub-patch; the order Pd gives, measured).* A plain `pd` sub-patch (no
`block~`) is one object of its parent's DSP sort; the question was where its chain runs among the parent's objects. Measured on
libpd (`plibpd.py`, 48 rows, the evidence dir's `stageA/`: `gen_order.py` writes them, `decode.py` reads `pd.f32`): table `T`
of 64 or 200 points, all -1 at load, `tabwrite~ T` fed by `phasor~ 10` (sample `f` holds `f / 4800`) and started by a `loadbang`
bang, a reader (`tabreceive~`, `tabread~` over `phasor~ -> *~ n`, `tabread4~`) into `dac~`; `-1` in the output is a point the
writer had not stored when the reader read it.
- **A sub-patch with no signal let sorts at its `#N canvas` line.** The writer's `phasor~ 10 -> tabwrite~` in `pd w` (a control
  `inlet` for the bang), the reader in the root: with the sub-patch box created BEFORE the reader's boxes the reader runs first (tick 0
  all 64 samples `-1`, from tick 1 the written points; a 200-point table read by a ramp shows `-1` for the points the writer
  has not reached: ticks 0-2 all 64, tick 3 nine of them); with the box created AFTER the reader's the writer runs first (tick 0
  holds the written points, no `-1` ever). The same table written and read in the root gives the same two outputs, row for row
  (`root_*_wfirst` = `wsub_*_subfirst`, `root_*_wafter` = `wsub_*_subafter`, all of `tabreceive~`, `tabread~`, `tabread4~`, both
  sizes). Pd sorts from the last created object, so the later created one runs first among sources.
- **The reader in the sub-patch** (an `outlet~` to the root `dac~`, the root writer's boxes created before / after the sub-patch box)
  gives the same output again (`rsub_*`): the sub-patch box is a source at its creation place, whichever side holds the table class.
- **A sub-patch with a signal let** is not a source: it runs where its input does. `pd w { inlet, inlet~ -> tabwrite~ }` fed by a
  root `phasor~ 10` created before the reader's boxes: the reader first (`wsubsig_*_srcfirst`); after them: the writer first. A
  reader `inlet~ -> tabread~ -> outlet~` fed by a root ramp created after the writer's boxes: the reader first
  (`rsubsig_*_rampafter`); before them: the writer first.
  This is what `delay::pd_dsp_order_nested` already sorts (a child box is one object; its chain is added where the sort schedules it),
  so no order code moved: `tabw_writer` asks `pd_dsp_order_tab` for the writer's and the readers' places, as at the root.
- **Built:** the writer-in-a-sub-patch refusal of `tabw_writer` (`w.index >= SUB_BASE`) is gone; `control/classes.rs` lets `tabwrite~`,
  `tabread~` and `tabread4~` through the signal-sub-patch order-class check in the pd modes (`pd_ordered_tab_class`: the lowering
  orders them), and a `tabreceive~` too when no `tabsend~` is in the patch (it copies a table nothing writes, or `pd_tabrecv`
  refuses the table). Every shape with the reader first lowers at **inf dB** in both pd modes (rows `p286a` .. `p286n` of
  `tests/cases/vanobj.mk`: 64, 200 and 1000 points, `tabread~` / `tabread4~`, a writer or a reader in a sub-patch, signal lets,
  two readers, a writer two sub-patches deep, a metro re-starting the writer, a `tabreceive~` over a read-only table in a sub-patch
  with lets). hvcc mode keeps its refusal byte for byte.
- **Refused by name:** the writer sorted before its reader (`wsub_*_subafter`, `rsub_*_wafter`, ...), the pd-mode refusal of backlog `41da4592` /
  B112 (a): the reader sees the whole tick's writes, which the per-sample body cannot produce. Not lifted for a sub-patch writer:
  the block-unit machinery has no body for a table writer (`unit_class` names the FFT family, a region and the C externals; a
  `tabwrite~` would need its own `UnitBody` and a staging of the tick's stores), so nothing was built at 120 dB. The text now adds, for a
  writer in a sub-patch, the measured order above. A `tabreceive~` over a table a `tabwrite~` writes in a sub-patch keeps its
  refusal (`pd_tabrecv`; the root case is BT5b4a below); `tabosc4~`, `tabplay~`, `throw~` and `catch~` keep the
  signal-sub-patch order-class text.

*BT5b4a (a float into `clip~`'s main inlet; a `tabreceive~` over a written table).* Two lifts of libpd / pdlang mode, each the
first stopper of a corpus patch of the FFT reblocking work (J09.bandlimited, I03.resynthesis); hvcc mode keeps every refusal.
- **A float into the main inlet 0 of `clip~`** when no signal reaches it (`J09`'s `floatatom -> clip~ 1 999999`). Pd's `clip~` is
  `CLASS_MAINSIGNALIN` (`d_math.c`); an unconnected signal inlet is its scalar copied into a full vector every tick
  (`d_ugen.c` `dsp_add_scalarcopy`), so the float is a `sig~`'s output exactly, and `lo` / `hi` are read at the start of each
  perform. `expand_clip_main_controls` (`control/desugar.rs`, called from `lower/build.rs` before `expand_clip_controls`, so control
  edges into the bounds compose with it) puts a message-driven `sig~ 0` in front of a top-level `clip~` whose inlet 0 takes control
  edges only, the shape `expand_lop_controls` gives `lop~`; the queue already drives that `sig~`, so the static (loadbang) and the
  run-time forms both lower. Refused as before: hvcc mode, a signal beside the control edge on inlet 0, a signal into a bound,
  a `clip~` in a sub-patch or a `block~` region, and every other signal-only class (`wrap~`, `abs~`).
- **A `tabreceive~` over a table one `tabwrite~` writes**, the receiver sorted before the writer in Pd's DSP order (the writer's
  boxes created first). Pd's receiver copies the table's first `min(points, 64)` points at its place in the tick, before the writer
  runs, so it sees the table as it stood at the tick's start; the lowered writer stages its tick's 64 stores and commits them after
  the tick's last sample, so a reader of the writer's slot at the sample's place in the tick (`Signal::TabRead` at the tick
  index, the memo's `TABRECV_TICK_KEY`) is exact for every `start` / `stop` / `bang` the queue delivers, a `metro` restart and a
  host bang included. `pd_tabrecv` returns the writer slot beside the sender; `tabw_writer` counts a `tabreceive~` among the
  readers it orders. Refused with the cause named: the writer sorted before the receiver (the whole tick's writes, B112 (a)), a
  second writer, a `tabsend~` and a `tabwrite~` of one table, a `set` that re-targets the writer at the table or the receiver, a
  `tabwrite~` or a `tabreceive~` in a sub-patch, a receiver in a `block~` region, a table shorter than a block (Pd zero-pads the
  copy), a `tabwrite~` nothing starts.
- **Probes:** prefix `p287`, `harness/testdata/clipctl-cycle282/` (`gen_probes.py`): rows `a` .. `h` for `clip~`, `i` .. `o` for the
  table; all inf dB with a line-exact trace in both pd modes. I03.resynthesis keeps a refusal: its `tabreceive~` objects are in a
  `block~ 512` region and its `tabwrite~` in a sub-patch.

*BT5b4b (a region's `tabreceive~` over a written table; a `tabwrite~` in a patch with a unit; a table filled at load).* Three lifts
of libpd / pdlang mode that together compile and render the corpus patch `I03.resynthesis` (`pd fft-analysis` is a `block~ 512 4`
region reading a Hann table a `tabwrite~` of the sub-patch `pd Hann-window` writes and a gain table `[const 1(` fills at load);
hvcc mode keeps every refusal.
- **The order Pd gives, measured.** A `block~ 128` region (inlet~ from `sig~ 1`, `tabreceive~ tt` times it, `outlet~`) over a 512-point table
  of zeros, a `tabwrite~ tt` fed by `phasor~ 10` (point `p` holds `p / 4800`) started by `loadbang -> delay 128` at sample 6144,
  tick 96, a tick the region runs in (period 2) long after its input window is full of ones, so a run's output is `table[s]` and
  names the points it copied (`order/gen_order.py`, `decode_order.py` in the cycle's evidence; four rows, libpd 48 kHz, 94 x 512
  frames). With the carrier created AFTER the writer's boxes (Pd walks the newest source first, so the region's chain runs
  first) ticks 96 and 97 are silent (the run at tick 96 copied the unwritten table) and the run at tick 98 shows the first 128
  points; with the carrier created BEFORE them the writer runs first and tick 96 already holds the first 64 points. The writer in
  the root (`rf_root` / `wf_root`) and in a `pd w` sub-patch (`rf_sub` / `wf_sub`) give the same two outputs. So a region copies the
  table as it stood at the START of the tick it runs in, exactly as a 64-sample receiver does (BT5b4a), and in I03 the region
  (reached from `noise~`, created after `pd Hann-window`) runs before the writer: the first run (tick 0) copies the zeros of the
  unwritten table, the run at tick `2k` the points the writer stored in ticks `0 .. 2k - 1`.
- **Region receiver over a written table.** A region runs between the first and the last segment of a tick (`unit::emit_tick_loop`), the
  writer's stores are staged per sample and committed at the tick's last sample of the last segment, so the receiver's read of the writer's
  slot at the window's sample index (`Signal::TabRead` at `TABRECV_TICK_KEY`, the shape BT5b4a built for a canvas of 64) is Pd's copy
  with no new state. `pd_tabrecv` drops its two refusals (a canvas of another block length; a writer or receiver in a sub-patch):
  `tabw_writer`'s order check (`pd_dsp_order_tab`, which sorts each canvas on its own and puts a sub-patch's chain at its box) is the
  condition, and `region::holds_tabrecv` seeds the window index for the `TabRead` form too, in the single loop and in the cut loop of a
  region with a transform (I03's).
- **A `tabwrite~` in a patch with a unit.** `bgm_units` no longer refuses a non-empty `tab_ws`: each writer's input is a sink of the patch's
  last segment (`build_plan` sinks) and `emit_tick_loop` hands `SampleGraph::tab_ws` to that segment only (it was every segment's), so
  the writer's `tabw_sample` runs once per sample, after the units. A `tabsend~` outside a region, a previous-block ring
  (`blk_sends`) and a done-connected `tabplay~` keep the refusal.
- **A table filled at load.** `[loadbang] -> [const V( -> [s NAME]` (Pd's array method `const`, `garray_const`: every point `V`, 0 with no
  argument) runs before the first tick, so `tabsig::loadfill_of` takes the table as `V` throughout: `writer_of_fill` passes such a send
  over (the pd modes' readers and writers only; the hvcc readers keep the refusal), and `table_of_skip` fills the data it returns. Every
  `s` box naming the table must be one of these, with a `const` message fed by `loadbang` alone and one value; any other message,
  source or value keeps the refusal that names the `s` box.
- **Measured.** I03 over plibpd's 94 x 512 frames: libpd mode `inf` dB, pdlang mode 139.20 dB (the `fft-float` kernels of BT5a, as the
  `p283` rows); the rows `p288a` .. `p288n` (a receiver in `block~ 512`, `512 4`, `256 2`, a 1000-point table cut at 512, the Hann shape of
  I03, a `metro`, two receivers, a `start` / `stop`, a plain sub-patch receiver, a sub-patch writer, a host bang, two regions, a region
  beside a root receiver, a writer two sub-patches deep) and `p289a` .. `p289k` (the fills) are `inf` dB, line-exact, in both modes
  (`tests/cases/vanobj.mk`, the same rows).
- **Refused by name.** Receivers on both sides of the writer (a writer sorted before every receiver is the early writer of
  BT5b12); a table shorter than the
  region's block (Pd zero-pads the copy); a `set` re-targeting the writer or the receiver; a `tabwrite~` in a region (its refusal is the
  block~ one, as before); a fill whose message is not `const`, has a second source or two values.
- **The next blockers** (first refusal of each corpus patch after this change, libpd and pdlang mode; `first.sh` in the evidence):
  `J09.bandlimited` `block~` (node 7340039): a float or message into `tabread` (node 7340043) inside the reblocked canvas (unchanged);
  `I02.Hann.window` `block~` (node 1048586): reblocks `tabwrite~` (node 1048583), a writer inside a region (needs a window-length
  store: Pd's `tabwrite~` records `N` samples a run of its canvas); `I04.noisegate` `tabreceive~` (node 1048592) inside a signal
  sub-patch (the control layer's hvcc-order text, not lifted for this class in a sub-patch with signal lets); `e_vocoder-help` the
  unknown classes `soundoutput` / `soundinput` (abstractions the corpus lacks).

*BT5b4c (J09.bandlimited: control boxes nothing fires, a `block~` canvas with no `outlet~`, a `tabwrite~` Pd runs before its
readers).* Three lifts of libpd / pdlang mode that together compile and render the corpus patch `J09.bandlimited`; hvcc mode
keeps every refusal. The patch builds a band-limited sawtooth: a root `phasor~ -> ... -> tabread4~ $0-transition`, the table
written by `pd transition-table` (a `loadbang -> bng` chain starts the `tabwrite~` and phases a `phasor~`), and two graph
sub-patches no one fires (`pd graph` holds `pd fft`, a `block~ 512` canvas ending in `tabsend~ $0-fft` with a
`floatatom -> tabread $0-fft -> floatatom` cluster beside it).
- **The dead-source rule** (`lower/unit/dead.rs`, run first in `front_end_passes`). A compiled patch has no GUI, so a `bng`,
  `tgl`, `floatatom` or `symbolatom` with no receive name, no init flag and nothing wired into it never sends, and a message
  box with nothing wired into it never fires. A box of a reactive class (`f`, `float`, `i`, `t`, `sel`, `route`, `spigot`,
  `moses`, `+ - * /`, `pack`, `unpack`, `tabread`, `bng`, `tgl`, and the atoms and message boxes) whose every source is dead is
  dead; the fixpoint starts from the roots and stops at any class not listed (`loadbang`, `metro`, `r`, `inlet`, a signal object
  with a control outlet: all live), so a doubtful box is live. A named receive, an init flag or any wire from a live box makes
  a box live. Nothing is taken out of a patch for being dead except in three places:
  1. **A dead box inside a reblocking `block~` canvas that has a wire** is removed with its wires, so `region::check` no longer
     reads its edge as "a float or message into `X` inside the reblocked canvas". A box a live source reaches (a `loadbang`, an atom
     with a receive name) keeps that refusal and its text; an unwired dead box is left as it was.
  2. **A `tabwrite~` whose control wires all come from dead boxes** (and at least one does; its other wires are plain signal
     sources) is removed with its wires: nothing starts it, so it writes nothing and is not a second writer of its table
     (`tabw_writer`'s "has 2 writers" counts only the started ones; J09's alternate writer is started by `bng` boxes nothing
     fires). A second writer a live source can bang keeps the refusal. The dead boxes it leaves behind (the `bng` pair and a
     `msg` into an unreachable `phasor~`) compile as they do in any patch. Nothing in docs/DESIGN-compat.md differs from libpd.
  3. **A reblocking canvas with no `outlet~`** whose objects are all classes a region takes, with at least one `tabsend~`, and
     whose `tabsend~` tables no other box of the patch names (a symbol argument or a message token), has no effect anywhere:
     the ring machinery has no output side to build, so the canvas is dropped (its boxes and wires) before the check. A table
     another box names (a reader, a `tabreceive~`, a `tabread` a live source fires) keeps the refusal "without an `outlet~`
     is not built", as does a canvas with neither an `outlet~` nor a `tabsend~`. A dead `tabread` inside the canvas is removed
     by rule 1 first and does not count (J09's `$0-fft` reader); one outside it names the table and keeps the refusal.
- **The order measured (BT5b3's method, `tabread~` / `tabread4~` readers).** Pd sorts from the last created object. A reader
  chain created BEFORE the writer's boxes (root writer) or before its sub-patch box (a `pd w` whose box comes later, as in
  J09: `pd transition-table` is created after the root's `tabread4~`) runs after the writer, so the reader sees the whole tick's
  writes, tick 0 included: `p290a` .. `p290j` (root and sub-patch writers, 200, 256 and 1000 points, `tabread~`, `tabread4~`, a
  `metro`, a `start` / `stop`, a host bang, two readers) match libpd at `inf` dB in both pd modes, line-exact.
- **The early writer** (`tabsig::tabw_early`, `TabW::early`). When every reader of a table (`tabread~` / `tabread4~` boxes the
  DSP order, `delay::pd_dsp_order_tab`, places) is sorted after its one message-driven writer, the writer's input tree and its
  `tabw_sample` run in segment 0 of a cut tick (`unit::build_plan`'s `early` roots; `emit_tick_loop` gives segment 0 those
  writers and the last segment the others), and `tabw_sample` commits the tick's staged stores at the segment's last sample, so
  the readers, evaluated in the last segment, see every store of the tick. A patch with such a writer and no unit is a cut tick
  of two segments; `bgm_units` builds it, so it is a ctx-ABI patch whose host calls of any length go through the staging
  of every cut tick (2.3, BT6). Refused with the order text (`tabw_writer`, B112 (a)): readers on both sides of
  the writer, a reader of another class (`tabosc4~`, `tabplay~`) after it, and a writer whose own input reads a reader of
  an early writer's table (it would be evaluated in segment 0, before the stores). A `tabreceive~` reader and a patch that
  also holds a block unit build since BT5b12.
- **Probes** (`tests/cases/vanobj.mk`, prefix `p290`): the early writer in `p290a` .. `p290j`; the
  dropped canvas in `p290k` (J09's `pd g { pd fft }` shape, the unfired atoms and `tabread` beside it); the unfired cluster in a
  live `block~ 256` canvas in `p290l` (atoms and a `tabread`) and `p290m` (a `bng -> msg -> bng` chain); `p290e` adds the writer
  nothing starts. Unit tests: `unit/dead_tests.rs` (the dead set, the three removals, what a live source keeps refused) and
  `eval/tabreceive_cycle239_tests.rs` (the early writer's render, readers on both sides, a block unit beside it).
- **A defect found on the way.** `insert_binop_vars` numbered the `sig~` it puts in front of a control-fed binop inlet one past the
  highest index of the whole patch, which in a patch with sub-patches is another canvas's range: J09's `* 0.4 -> /~` var then
  sorted as a box of `pd graph` and the order model found a loop through it. In libpd / pdlang mode with sub-patches the var of a
  root-canvas binop is numbered in the root canvas; the vars of a sub-patch's binops keep their numbering (the sub-patch tree's
  snapshot order model, `hv_snap_order`, refuses Fascination_III and IV once they move).
- **Measured.** J09 over plibpd's 94 x 512 frames: **153.91 dB** in libpd and pdlang mode (audible, not `inf`). The residue is
  not the cut tick. Measured on variants (a `*~ 1` in place of `cos~`, the table read at integer points): the writer's `phasor~ 24`
  takes the phase message `-0.0005`, and the recorded second sample is `1.0` in pdlang where Pd's is `0.0` (the phase wraps),
  3.75 dB on those points; `cos~` hides it, because `cos~ 1.0` equals `cos~ 0.0`, and leaves the 153.91 dB. The cause is read from
  the code, not isolated: `phasor_phase_bits` (`control/msg.rs`, called by `sim.rs` and `qsim.rs`) wraps the message in `f32`
  (`p += 1.0`), where Pd keeps the double (`phasor_ft1`: `x_phase = f`, rounded to the `2^-32` grid), about 100 units apart, so
  the sum with the first step lands just below 1.0 and rounds to `1.0f`. `p290d` / `p290e` use the exact phase `-0.25` and match
  at `inf`. A phase message computed in the double for `phasor~` in the pd modes (the fraction of the float times `2^32`,
  rounded to nearest even, in the static schedule of `sim.rs` and the queue of `qsim.rs`) makes J09 `inf` dB in both modes,
  measured on a build with that change, with `quick`, `plibpd-gate` and the vanilla-object rows green.
- **The next blockers** (first refusal of each corpus patch after this change, libpd and pdlang mode; `harness/blockers.py`):
  `I02.Hann.window` `block~` (node 1048586): reblocks `tabwrite~` (node 1048583), a writer inside a region (a window-length store:
  Pd's `tabwrite~` records `N` samples a run of its canvas), then `pdcontrol` (node 5242881) of `set-dsp-tgl.pd`;
  `sprayloops` `block~` (node 2097156) reblocks `lop~` (node 2097157) in `pd resonator1/pd delayline`, then the static loadbang's
  `int` / `random` / `metro` objects; `clickstrings1` `block~` (node 13631492) reblocks `lop~` (node 13631493) in
  `pd resonator-a/pd reson-a` (the same shape in `resonator-b` and `-c`). The `lop~` in a `block~ 1` canvas is the next lift.

*BT5b4d (a `block~ N` below 64: the feedback-delay canvas of `sprayloops` and `clickstrings1`; the order and the lag, measured).*
One lift of libpd / pdlang mode; hvcc mode keeps every refusal. The canvas is `inlet~ -> +~ -> delwrite~ d`, a control `inlet`
into `vd~ d`, `vd~ -> outlet~` and `vd~ -> lop~ -> *~ -> +~` (right), control `inlets` into `lop~`'s cutoff and `*~`'s left inlet,
all under `block~ 1` (a power of two below 64, overlap 1, no resampling, no offset). `src/d_ugen.c:1131-1162` gives it
`frequency = 64 / N` runs a tick and `reblock`; `src/d_delay.c` makes the vector size of a delay line the first object's in the
DSP chain (`sigdelwrite_check`), which sets the line's length `c_n = ceil4(ms * sr / 1000) + N` (`sigdelwrite_update`), a `vd~`'s
`zerodel` (`N` for a `vd~` sorted before its writer, else 0), its `limit = c_n - N` and `fn = N - 1 - i`.
- **Measured against libpd** (`plibpd`, 48 kHz, 94 x 512 frames; patches `measure.py` in the cycle's evidence, outputs `m_read2.txt`).
  (1) *Latency*: `phasor~ 100 -> pd c(inlet~ -> outlet~, block~ N) -> dac~` equals the direct ramp **bit for bit** (max difference 0)
  for N = 1, 2, 4, 8, 16, 32 and 64: the canvas adds no delay, unlike `block~ N >= 128` (`N - 64`, 2.4). The 64 runs of a tick sit
  between the parent's objects before and after the canvas, so every message (a control `inlet`) lands before the first run: a
  message takes effect at the tick start. (2) *`vd~` lag*: a `phasor~ 0.5` ramp (1/96000 a frame) into `delwrite~ d 100`, a delay
  fed by a float at block starts, the lag read as `(ramp - vd~) * 96000`:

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

  (N = 2, 4, 16 follow the same rule: `m_read2.txt`.) So the lag is `clamp(delay, 1, c_n - N)` for a writer first and
  `clamp(delay, N + 1, c_n)` for a reader first: `pd_vd_ir`'s `zerodel` / `fn` / `limit` with 64 replaced by `N`. The two probes of
  the order: with the `vd~` created before the `inlet~` that feeds the writer and no signal into it, Pd sorts it after the
  writer; created after, before it. The corpus canvas (a `vd~` that feeds its own writer) is a reader first, as `pd_writer_first`
  models it. (3) `lop~` is a per-sample filter of the cutoff cell and `+~`,
  `*~`, `sig~` are per-sample: none reads the block length, so their state advances 64 samples a tick in either case.
- **What is built.** `block~ N` of that shape (`region::sub_tick_n`) is no region unit: there is no ring, no latency and nothing
  to cut, so the canvas lowers as a plain sub-patch (the `lop~`, `*~`, `+~`, `vd~` and `delwrite~` of every other canvas, their
  control inlets as `insert_binop_vars` / `pd_filter_scalar_inlets` make them), and only the delay lines differ: `DelayTable::bs`
  is the canvas's `N` (64 elsewhere), carried into `pd_size_ir` (`c_n = ceil4 + N`, the ring `S = c_n + 2`), the capacity
  (`pd_cap_at`), the `vd~` limit (`S - 1 - N`) and `pd_vd_ir` (`zerodel = N`, `fn = N - 1 - (tick mod N)`). A plain canvas keeps
  `bs` 64 and its IR byte for byte. The allowed signal classes are the `switch~` set (`osc~ phasor~ noise~ sig~ *~ +~ -~ /~
  max~ min~`) with `lop~`, `vd~` / `delread4~` and `delwrite~` (`region::sub_tick_signal_ok`; BT5b16 adds `cos~`, `wrap~`,
  `samphold~` and `delread~`). An exact pd `osc~` there rounds its phase every `N` samples (BT5b26 "Below one tick").
- **The control side** (a patch, not in this task's files: `control-vd-float.patch` in the cycle's evidence). Pd's `vd~` has a
  main signal inlet, so a float into it is the delay (a constant signal); the control layer dropped every message into
  `vd~` / `delread4~` in every mode (hvcc's behaviour: the plain `[inlet~]` of its abstraction), so a canvas with the corpus's
  `inlet -> vd~` had a zero delay. In libpd / pdlang mode the message now reaches `insert_binop_vars` as it does for the
  transforms: a message-driven `sig~` feeds the inlet. hvcc mode drops it as before. Without the patch the `p293` / `p294` rows
  whose delay comes from a control `inlet` render a zero delay (lag N + 1) against libpd's.
- **Refused, each with a unit test naming the box and the cause** (`unit/subtick_tests.rs`, both pd modes): a class whose Pd code
  reads the block length (`line~`, `env~`, `tabsend~`, `tabreceive~`, a transform, `dac~`: "reads the block length"); a signal
  object in a sub-patch of the canvas that reblocks it again (a plain sub-patch and a `block~ M` canvas with `M <= N` are
  built, BT5b16 "Nested"); two `block~` / `switch~` in one canvas; the canvas inside another `block~` canvas that is not itself
  below one tick (its block to divide); a message into the `block~`; a root-canvas `block~ N` (the toplevel's tick); a delay line named also outside the
  canvas (Pd takes the larger block among its boxes); a `vd~` (or, BT5b16, a `delread~`) with no `delwrite~` of the canvas; a `vd~` Pd sorts after its writer (`DelayPlan::build_vds`: the writer-first
  order of a non-feedback `vd~` measures 54..93 dB against libpd, at N = 64 as well, and is not built); a block that is not a
  power of two below 64, or an overlap, resampling or offset argument (`block~ 100`, `96`, `63`, `3`, `32 2`: "multiple of 64").
  A patch that also holds a block unit builds such a canvas's `vd~` when the cut's last segment evaluates it and refuses it by
  name when its signal reaches a unit (2.2 "`vd~` in a cut tick").
- **Measured** (rows of `tests/cases/vanobj.mk`, both pd modes, **inf dB and line-exact**): `p293` 11 rows (`n1` ..
  `n32` of the corpus shape, a delay below the minimum lag, at it, past the line, a `noise~` source, a negative gain) and `p294` 8
  rows (no `lop~`, the outlet from the `lop~`, the delay changed by host floats every 8 blocks, cutoff and gain changed, a 20 ms
  line under a 50 ms delay, two canvases of N = 1 and 2 in series, a plain canvas of N = 64 beside, a delay from a signal chain).
  Every delay of these rows is a whole number of samples: in pdlang mode a fractional delay runs `vd-float`'s binary32
  interpolation (the same shape with a flanger's `osc~`-modulated delay renders 168 dB), which the suite's `exact` bar (`inf`) leaves to
  an `snr` bar (`tests/cases/blockunit.mk`'s `p307` / `p337` rows).
- **The first refusal after this change** (`ci/container.sh run python3 harness/blockers.py sprayloops.pd clickstrings1.pd -I ...
  --mode pdlang --bin <pdlang> --max 8`): `sprayloops.pd` `int` (node 4), `random` (node 12), `pack` (node 16): "value
  computation is not modelled by the static loadbang" (the value classes of the `sim-value-fi` task); none of the 60 rows
  of a longer run names `lop~`, `vd~`, `delwrite~` or `block~ 1`. `clickstrings1.pd` `tabreceive~` (node 2097177), `tabsend~`
  (nodes 2097190, 2097191) "inside a signal sub-patch: hvcc runs a ..." in `pd pddocpvoc`, then `delread~` (nodes 31, 32, 33,
  67) "a patch with a message-driven `tabwrite~` is lowered ...", then a `block~` (node 2097174, the `pddocpvoc` canvas's).

*Signal -> control objects and `vd~` in a cut tick (the FFT corpus patch `sprayloops`).* Built, in libpd and pdlang mode (rules
in 2.2, "Signal -> control objects in a cut tick" and "`vd~` in a cut tick"): the run-time queue's `env~`, `threshold~` and
plain `snapshot~` as sinks of the last segment, and a pd-mode `vd~` wherever its result equals Pd's. Also made to hold in a
cut tick: a delay object inside a sub-patch takes the per-graph order (`DelayPlan::hv_seq`), whose reads, `vd~` evaluations
and writes now keep the segment rule (a `delread~` loaded in the first segment, the writes in the last, a `vd~` in the
segment whose roots reach it); a queue-driven `bp~` / `lop~` / `hip~` / `vcf~` coefficient, which no tap carries (it is no
tree's node), is loaded from its queue cell in each later segment (the queue delivers only at the tick start). Unit tests
`lower/unit/sigctl_tests.rs` (each lifted shape renders the bits and prints of the same patch with the identity unit replaced
by `+~ 0`, both pd modes; each kept refusal's text). Probes `p307` (11 rows, `tests/cases/blockunit.mk`):
`env~` beside / after a `block~ 256` canvas and after a root transform, `threshold~`, a metro-banged `snapshot~`, a `vd~`
sorted before its writer into the canvas, into a transform and with a moving delay, a `vd~` sorted after its writer beside the
canvas, a `vd~` resonator in a `block~ 1` canvas beside a transform, and `env~` plus `vd~` in one patch: libpd mode inf or
192-200 dB (the transform rows), pdlang mode 137-279 dB or inf, every trace line-exact. `sprayloops` (the corpus copy,
`harness/plibpd.py`): libpd mode **368.67 dB**, pdlang mode **147.73 dB**, traces line-exact (its first refusal had been the
root `env~`, then its four `vd~`; no further refusal). Still refused, by name: the static schedule's `snapshot~` / `threshold~`
(a patch with no timing class: its timed plan, which a cut tick does not carry); a `vd~` whose signal reaches a unit when Pd
runs its writer first or it runs in a canvas below a tick; `vsnapshot~`, `print~`, `bang~` (section 8).

*BT5b5 (what a reblocked canvas takes from load time: the phase vocoder's `block~` and gain; the square-root classes).* One lift
of libpd / pdlang mode; hvcc mode is untouched (the pass returns its patch as it is). The FFT corpus's phase-vocoder canvas
(`clickstrings1` and `euclidean_patterns1`'s `pd pvoclooprandom/pd pddocpvoc`, Pd's I07) has an argument-less `block~` fed
`[loadbang] -> [2048( -> [set $1 4(`, and the same `[2048(` into `[expr 2/(3*$f1)] -> [*~]` (right inlet).
- **Pd's rule.** `block_set` (`src/d_ugen.c:169-216`, the `set` method's four `A_DEFFLOAT` atoms at `:351`) stores the size,
  overlap, up-sampling and offset with DSP suspended, and the chain is built with them when DSP starts, so a `set` that only load
  time sends is the canvas's creation arguments. Measured once by render (libpd, `harness/plibpd.py`): libpd's output and trace of
  `p309a` (`[256( -> [set $1 1(`), `p309d` (a root `[; p309sz 256(` into `r p309sz -> [set $1 4(`) and `p309e` (`set` to `2048 4`
  beside the `expr` chain) are byte for byte those of the same canvas with `block~ 256 1`, `block~ 256 4` and `block~ 2048 4`
  written as arguments. A float into an unconnected signal inlet is that inlet's scalar, and into an argument binop's right
  inlet its scalar: constant for the run when only load time sends it.
- **What is built** (`lower/unit/loadfix.rs`, the first pass of `front_end_passes` after the bus-word drop, so every check that
  reads a `block~`'s arguments sees them, `classes.rs` `pd_ordered_tab_class` among them). A box is *load-only* when nothing but
  load time fires it: a `loadbang`; an `hsl` `vsl` `nbx` `tgl` `hradio` `vradio` with its init flag set and no receive name
  (`empty`), whose every source, if any, is load-only or dead (Pd sends its saved value at load, `radio_loadbang`
  `src/g_radio.c:524`, and a compiled patch has no GUI to click: `loadfix::is_init_gui`); or a message box, `t`, `f`, `i`,
  `expr`, `+ - * /`, `select` / `sel` (a bang from the matching case's outlet, else the float on, `sel2_float`
  `src/x_connective.c:419`), `s` or `r` with at least one load-only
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
  nothing. Two kept receives of one name (their order is Pd's binding order) and a `;` message whose outlet or second part
  also reaches a sink are not modelled. The region set (`region_signal_ok`) also takes `rsqrt~`, `q8_rsqrt~` and `q8_sqrt~`,
  per-sample and stateless as at the root (`docs/STATUS.md` rows 86-87).
- **Kept refusals**, each with a unit test (`lower/unit/loadfix_tests.rs`, both pd modes): a `set` from a host receive (`r pin`)
  or through a clock (`del`) keeps the text of a message into the `block~`; a `set` fed by a load-only chain and a host receive
  at once is not folded; a host float into a region's `*~` keeps `region.rs`'s "a float or message into `*~` ... inside the
  reblocked canvas"; read-windows' live control (`bang~ -> f -> + 1`) keeps the `block~`'s refusal; a load-time float into a
  root binop and every hvcc-mode patch come out of the pass unchanged. The folded shapes build the IR of their literal copy
  (`block~ N O`, `*~ C`, `sig~ C`; a comment box in place of each dropped box), so they render its bits.
- **Measured** (`p309` 9 rows, `tests/cases/blockunit.mk`): set at load with overlap 1 and 4, through
  `s` / `r` and a `;` message, the `expr` float into an argument-less `*~`, floats into `*~ 0.9` and `+~` of a literal canvas, a
  `tabsend~` / `tabreceive~` pair in a set-at-load canvas: inf dB in both pd modes; `rsqrt~` / `q8_rsqrt~` / `q8_sqrt~` 146.71 dB
  in both (the same chain on the root canvas measures 146.70: libpd.a's -ffast-math kernels); the phase vocoder's load chain
  around `rfft~ -> rifft~` 328.86 dB libpd, 139.46 dB pdlang (`fft-float`); every trace line-exact.
- **The corpus** (`harness/blockers.py`, libpd and pdlang mode give the same rows; I04-I07 with `-I` a copy of Pd's `extra/`). The
  first refusal, and for I04-I07, whose first rows are the `output~` abstraction's `inlet~`, the first row of the FFT canvas:

  | patch | before | after |
  |---|---|---|
  | `clickstrings1` | `tabsend~` (node 2097190) "inside a signal sub-patch ... not modelled for this class" (`pd_ordered_tab_class` saw no size) | `block~` (node 2097174) reblocks `bang~` (node 3145732) in `pd read-windows` |
  | `euclidean_patterns1` | `tabsend~` (node 48234535), the same | `block~` (node 48234518) reblocks `bang~` (node 49283076) in `pd read-windows` |
  | I04 `noisegate` | row 4: `tabsend~` (node 2097174) in `pd calculate-mask`, the same text | unchanged: the `set` is fed through a `floatatom` (no load-only class) |
  | I05 `compressor`, I06 `timbre.stamp` | row 4: `block~` "a patch with a message-driven `tabwrite~` ..." | unchanged: the size passes a `floatatom` on its way to `s window-size` |
  | I07 `phase.vocoder` | row 4: `block~` (node 1048600), the same text | unchanged: the size comes from a `[; window-size 2048 ...(` inside `pd fft-analysis`, which the control plan refuses on every route ("a message box with `;` remote messages inside a sub-patch") |

  No corpus patch renders yet. `clickstrings1`'s rows after the first: read-windows' `line~`, two `tabread4~`, its `+` (a
  float into a region box), then the `loadbang` into the canvas's `[2048(` (kept: it also feeds read-windows), both `tabsend~`
  again (with that `[2048(` neutralised the `block~` has no size), the queue's `block~` text, `env~`, a queue `until` loop.
- **The next blocker: live control in a region** (read-windows: `bang~ -> f`, `+`, `/`, `*`, `pack -> [$1, $2 $3( -> line~ ->
  tabread4~`). What Pd runs once per region period, measured (libpd, `bang~ -> f -> + 1 -> print` inside a canvas and on the
  root): in `block~ 256 1` the inner `bang~` prints at 1.333, 6.667, 12.000 ms ... (188 lines in 94 x 512 frames: once every
  4 ticks, after the tick in which the canvas ran, the first after tick 0), in `block~ 256 4` once a tick (751 lines, the root's
  count): a `bang~` fires as a clock at the start of the tick after each run of its canvas, so its chain runs between two runs and
  what it sends a `line~` of the canvas takes effect from the next run. A region with live control is then the region of 2.4 whose
  control cells (a `line~`'s target and ramp, a `tabread4~`'s table) are written by the run-time queue at the tick after each
  run, with the canvas's own time base for every `line~` (`N` samples a run at the canvas's rate, the parent's times the overlap,
  `src/d_ugen.c` 1143). That needs the queue's per-period dispatch and a region `line~`; neither is built here.
  The design of live control in a region, measured on libpd, and its build steps: `docs/DESIGN-region-control.md`.

*BT5b6 (Pd's own `extra/output~.pd`: messages into a signal sub-patch's inlet, a straight and an empty `outlet~`).* Every Pd
docs example I03-I07 and J09 ends in `output~`, and its three shapes were the first refusals of all six. Lifted in libpd and
pdlang mode; hvcc mode keeps every S5 refusal (no text or IR change).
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
  an `outlet~` with nothing connected inside is the constant 0 (`resolve_sig_let`; measured equal to libpd, p311h).
- **Probes** p311a-k (`tests/cases/vanobj.mk`): a float with and without a signal connected, a float into the
  `inlet~` from inside at load, `level 0.5` / a bang / a symbol out of the right outlet into a `route` (behind a `metro`: the
  static schedule does not lower `route`), a straight `inlet~ -> outlet~`, an empty `outlet~`, output~'s `pd switch` with a
  float and with a signal in its right inlet, output~'s two-inlet front. All 11 are inf dB and line-exact vs libpd in both pd
  modes. The release irdiffs vs the base lift one row besides them, `p86_sh07` (a float into a sub-patch inlet that a `sig~`
  feeds: dropped, as Pd does), >= 90 dB and line-exact vs libpd in both modes.
- **The corpus** (`harness/blockers.py`, `-I` a copy of Pd's `extra/`, each patch with `[loadbang] -> [level 1(` into its
  root `output~`; libpd and pdlang mode give the same rows):

  | patch | first refusal before | first refusal after |
  |---|---|---|
  | I03L `resynthesis` | `inlet~` (node 4194307) "a message through a signal sub-patch's `inlet~`" | `listbox` (node 8388621) in output~'s `pd color` |
  | I05L `compressor` | `inlet~` (node 3145731), the same | `block~` (node 1048603) "a patch with a message-driven `tabwrite~` ..." |
  | J09L `bandlimited` | `inlet~` (node 2097155), the same | `listbox` (node 6291469) in output~'s `pd color` |

  The two `listbox` boxes are the display chain another lift drops. With them turned into comments, I03L and J09L stop at
  the same next refusal: `@hv __var` (inside the `floatatom` of output~'s volume display) "a symbol stored by a value object
  ... is not lowered by the run-time queue". Before this part the `level` message never reached `pd set-gain`; now it does,
  and set-gain's `[set $1( -> [s $0-number-set]` into the `floatatom` (which only sets its display) is the run-time queue's
  value-object refusal (`control/qsim.rs`). I03L goes to the queue because its Hann-window `tabwrite~` takes messages.
  With the `floatatom` turned into a comment too (its receive takes only `set`, so it never sends: Pd-equivalent for the
  audio), `dev queue-diag` says `queue: OK` and I03L stops at the FFT canvas itself: `*~` (node 1048580) "has no scalar arg
  and no signal on inlet 1: `tabreceive~`" in `pd fft-analysis` (`block~ 512 4`), an overlapped region's `tabreceive~` into a
  `*~`. No corpus patch renders yet.

*BT5b7 (output~'s volume display: a `set` into a `floatatom`, and the `set` boxes the table checks count).* The two refusals
the end of BT5b6 names. Lifted in libpd and pdlang mode; hvcc mode is not touched (no text or IR change).
- **Pd's rule** (src/g_text.c `gatom_set`, registered for the atom box's `set` selector): a float atom box takes `set`'s first
  atom through `atom_getfloat` (a symbol gives 0) and outputs nothing; a `set` with no atom does nothing. A float or a list
  (`gatom_list`) stores and outputs, a bang outputs. Pd's plain `float` class (src/x_connective.c) has no `set` method: a
  `set` into an `[f]` is Pd's "no method" error and stores nothing.
- **Built, the queue** (`QSim::pd_atom_box_set`, `control/qsim.rs`). `desugar_gui` turns a `floatatom` into an `f` at the
  same index and tags the `receive` / `send` it generates for the box's names with that index; the `__var` of the `f`'s
  expansion whose origin is such an index takes a `set` as `gatom_set` does (a `Store` of the first atom, 0 for a symbol, no
  output). A `set` into a plain `[f]`, into a floatatom with neither name (told apart from an `[f]` by nothing once
  desugared), and every hvcc-mode `set` keep `QUEUE_VALUE_REFUSAL`.
- **Built, the table checks** (`set_box_may_retarget`, `lower/eval/tabsig.rs`). A `set` message box made every table writer
  "may be re-targeted" (`writer_of_fill`), so output~'s `[set $1(`, whose only path is `[s $0-number-set]` -> the floatatom,
  made I03's `tabreceive~ $0-gain` and J09's `tabread4~ $0-transition` tables run-time written. Now a box counts only if a walk
  from it reaches a table object (a writer, `tab*`, `array`): along its wires, through every class but those that output
  nothing of a `set` (`f` / `float` and so the floatatom, the binops and unops, `clip`, `moses`, `line`, `sig~`, `metro`, ...),
  through each `s` / `send` and each `;` part (a box of its own after `desugar_gui`) to the `r` / `receive` boxes of its name. A
  send whose name is chosen at run time (no name, a `$` name, its right inlet connected), a name another box binds (a table, a
  `value`), and `qlist` / `textfile` count as a reach. The `[set tab(` boxes wired only to signal readers / `tabwrite~`
  (`pd_sigset_box`) keep their own path.
- **Probes** p313a-i (`tests/cases/vanobj.mk`): `set` then a bang; `set`, a float, `set`, a bang; an empty
  `set`; `set foo` (stores 0; Pd posts nothing); output~'s set-gain shape with the atom's send name read back; a metro counter
  `set`ting the atom between the bangs of a second metro; a `set` box into a floatatom beside a `tabreceive~` table and a
  loadbang-started `tabwrite~` of another table; the same tables beside a `set` box whose only path is `[r] -> [route set] ->
  [print]` (blocker 2 alone); a `[set tab(` box re-targeting a `tabread~` (unchanged). All 9 inf dB and line-exact vs libpd in
  both pd modes; the base build refuses all but p313h.
- **The corpus** (`harness/blockers.py`, `-I` a copy of Pd's `extra/`, each patch with `[loadbang] -> [level 1(` into its
  root `output~`, the unedited `output~.pd`; libpd and pdlang mode give the same rows):

  | patch | first refusal before | first refusal after |
  |---|---|---|
  | I03L `resynthesis` | `@hv __var` (node 9437211, output~'s floatatom) "a symbol stored by a value object ..." | none: compiles |
  | J09L `bandlimited` | `@hv __var` (node 11534378), the same | none: compiles |
  | I05L `compressor` | `block~` (node 1048603) "a patch with a message-driven `tabwrite~` ..." (its row 3 the same `@hv __var`) | the same `block~`; rows 3-5 now `*~` over a `tabreceive~` of the FFT canvas and two `tabwrite~` |
  | I07L `phase.vocoder` | `block~` (node 1048600), the same text (its row 5 `@hv __var`, output~'s) | the same `block~`; row 5 its own `@hv __var` (below) |

  I03L and J09L are the first corpus patches that render vs libpd (`harness/plibpd.py`, output~.pd beside each row): libpd
  mode inf dB and inf dB, pdlang mode 126.10 dB and inf dB, both audible, every trace line-exact.
- **The next blockers.** The FFT canvases of I04-I07: `block~` in a patch with a message-driven `tabwrite~`, then `soundfiler`
  (not lowered). I07L's own `@hv __var` (node 11534405, inside a `float`, root node 52) is the same shape on an IEM number
  box: in `pd fft-analysis`, `[r speed] -> [set $1( -> [s speed-set]` into the root `nbx` whose receive name that is (its
  neighbour `[r transpo] -> [set $1( -> [s transpo-set]` feeds a floatatom, lifted here); `desugar_gui` makes an `nbx` a
  `float 0`, which the queue refuses a `set` into. Pd's `my_numbox_set` (src/g_numbox.c) stores the float without output
  (it clips only at a compatibility level below 0.53), the floatatom's rule. The `receive` / `send` boxes `desugar_gui`
  generates for an `nbx` already carry its index, so the lift is `is_pd_atom_box_var` taking an `nbx`'s `float` too; its
  `set` is an `A_FLOAT` method; measured in BT5b8: an empty `set` and a symbol are both Pd's "bad arguments" post, the value
  kept.

*BT5b8 (the FFT patches' load side: a number box and two receives on the way to a `block~`, a table resized at load, a `set`
into an `nbx`).* Lifted in libpd and pdlang mode; hvcc mode is not touched (no text or IR change: `loadfix::fold` returns an
hvcc-mode patch as it is, and the queue's `nbx` rule reads only pd-mode origins).
- **A number box on the way** (`loadfix::is_plain_atom`). In I04-I06 the window size goes `[loadbang] -> [1024( -> [floatatom]
  -> [pd hann-window]`. Pd's `gatom_float` (src/g_text.c:767) stores the float and sends it on unchanged (it clips only a
  value dragged or typed in), so a floatatom with no receive name and no send name whose sources are load-only is load-only
  too. In the load schedule it is a `t a`, and what reaches it is collected beside the sinks' messages: anything but single
  floats (a bang outputs the stored value, a `set` stores without output) leaves the patch unfolded. On the static route the
  patch then meets the number box itself (a `f` there), which the static loadbang schedule does not model ("value computation
  is not modelled"); the run-time queue builds it.
- **Two receives of one name** (`loadfix::load_messages`, `downstream`). I05's `[r window-size]` feeds both the `block~`'s
  `set $1 4` and `[expr 2/(3*$f1)] -> *~ 0` (inlet 1) in one region. Pd sends to the receives of a name one after another, the
  last bound first (`pd_bind` puts a new binding at the head of the list, `bindlist_float` walks it from the head,
  src/m_pd.c). That order is not modelled: several kept receives of a name are taken only when what each one reaches
  (connections and sends, stopping at a sink and at a signal object) shares no box with what another reaches. Two receives
  into one sink keep the patch unfolded (a test pins it).
- **A name a GUI receives on is a host entry** (`loadfix::gui_receives`). A receive is load-only only if no number box,
  symbol box, list box or IEM GUI receives on its name: the host sets the GUI by that name (docs/DESIGN-control-runtime.md
  section 20), and every receive of it can then fire after load. I07's window size comes from the floatatom whose receive name
  is `window-size`, so I07's `block~` keeps its message and its refusal: a block size the host can change at run time.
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
  `resize`, ...), a sender load time and run time both fire, and two senders' `resize` sizes that disagree.
- **A `set` into an `nbx`** (`QSim::pd_nbx_set`, `control/qsim.rs`). Pd's `my_numbox_set` (src/g_numbox.c:489, registered
  with one `A_FLOAT` at :773) stores the float and outputs nothing; atoms after it are not read. An empty `set` and a symbol
  first fail `pd_typedmess`'s `A_FLOAT` (src/m_class.c:1113): Pd posts "bad arguments for message 'set' to object 'nbx'" and
  keeps the value. Measured on libpd (two scratch probes: `5`, `set 7`, `set`, a bang, `set 9 3`, a bang print 5, the post, 7,
  9; `5`, `set foo`, a bang print 5, the post, 5). The queue takes a `set` into the `float 0` `desugar_gui` makes of an `nbx`
  whose generated `receive` / `send` boxes carry its index; a `set` with no float is refused by name
  (`PD_NBX_SET_REFUSAL`, pdlang prints no console post). An `nbx` with no name is not told apart from a plain `float` and keeps
  the queue's value refusal.
- **Probes** p315a-i (`tests/cases/vanobj.mk`): the number box into a block~'s `set` (queue), two receives
  (static and queue), a table resized at load read by `tabreceive~` and written by `tabwrite~`, shrunk and grown, a `set` then
  a bang into a named `nbx`, a metro counter `set`ting it between the bangs of a second metro, and the compressor's load side
  (a number box into a sub-patch that resizes the Hann table and sets the region's `block~`). All 9 inf dB and line-exact vs
  libpd in both pd modes; the base build refuses all 9. `tests/cases/garrload.mk` (`garrload_a`-`j`): each load-time method
  into a `tabread4~` table, one box's `sinesum` then `normalize`, `resize` then `sinesum`, a table with no saved points, a
  `[pd init]` loadbang into two boxes, a fan-out whose connection order is not its boxes' order, seven partials; all exact
  and line-exact vs libpd in both pd modes.
- **The corpus** (`harness/blockers.py`, `-I` a copy of Pd's `extra/`, each patch with `[loadbang] -> [level 1(` into its root
  `output~`; libpd and pdlang mode give the same rows, before and after):

  | patch | first refusal before | first refusal after | rows after |
  |---|---|---|---|
  | I04L `noisegate` | `tabsend~` (node 2097174) in `pd calculate-mask`, "its place in Pd's DSP sort ... is not modelled" | `bang~` (node 2097156): `block~` (node 1048608) "reblocks its canvas ... would reblock the signal object `bang~`" | 16 |
  | I05L `compressor` | `block~` (node 1048603) "a patch with a message-driven `tabwrite~` ... does not lower this message" | `expr` (node 1048590): `block~` (node 1048603) "a float or message into `expr` ... inside the reblocked canvas is not built" | 7 |
  | I06L `timbre.stamp` | `block~` (node 1048612), the same | `expr` (node 1048595), the same text | 10 |
  | I07L `phase.vocoder` | `block~` (node 1048600), the same | the same `block~` (a host-set block size, above) | 7 |

  The `block~` of I04L, I05L and I06L now takes its size at load. What stands before `soundfiler`, and why:
  - I05L, I06L: `[r squelch] -> [expr 0.01*$f1*$f1] -> clip~` inlet 2 in the region. `squelch` is sent by a number box with a
    receive name (I05: `squelch-set`; I06: none, but a plain `r squelch` is a host receiver, D102): a run-time control into a
    region (BT5b5's live control in a region, not built).
  - I04L: `pd calculate-mask`'s mask loop (`bang~` -> counter -> `f` / `+` / `<` / two number boxes, `r make-mask`,
    `r mask-level`) is live control inside the region, the same; with it neutralised, its `tabsend~ $0-mask` keeps BT5b2's text
    (a `tabsend~` in a plain sub-patch of a region against the patch's other table writers). Lifting that `tabsend~` does not move
    I04L's first refusal, so it is left.
  - I07L: the host-set `block~` (above), then `read-windows`' two `tabread4~` taking messages in the region (BT5b5).
  After `soundfiler`:
  - I05L, I06L: the Hann table is no longer written by a message, so the reader's rows name the real cause: Pd runs the Hann
    writer (`pd hann-window`, a sub-patch created after the reader) before the region's `tabreceive~` in the DSP chain, so the
    reader sees the whole tick's writes, which pdlang's per-sample body cannot produce (it would need the writer's chain
    evaluated for the whole tick before the reader). Before, the same rows
    said "Pd's DSP order of this patch is not modelled"; which of the two folds (the `block~`'s `set`, the table's `resize`)
    gave the order was not isolated. The `$0-sample` tables are resized when the recorder starts (`pd insample`'s record inlet
    -> `samplerate~` -> `* 2` -> `[resize $1(`, at run time) and loaded by `soundfiler`: left with it.
  - I04L, I07L: `bang~` beside output~'s `\; pd dsp 1` (in `pd set-gain`, fired by the volume at load: not a dead box). Pd's
    `glob_dsp` (src/g_canvas.c:1530, `int newstate = atom_getfloat(argv)`) starts the computation only when it is off, and a
    compiled patch's is on from its first block with nothing to turn it off, so a box that sends `pd` only `dsp N` with N's
    integer part not 0 changes nothing. That lift is built and tested in a patch the Curator applies (it changes
    `lower/build/bangtilde_tests.rs`, whose `dsp 1` case would then build); with it I04L's and I07L's `bang~` rows go.
  - I07L: its Hann table is resized from the host-set window size, so it stays "written at run time".

  **Next blocker.** `soundfiler` (docs/DESIGN-soundfiler.md) for every patch, and before it live control in a region (BT5b5):
  I05L and I06L need only the squelch control, I04L the mask loop, I07L the host-set window size and the two `tabread4~`.
  Live control in a region is designed in `docs/DESIGN-region-control.md` (Pd's rule measured, build steps 1-3).

*BT5b9 (live control in a region, step 1: a float into a region's scalar inlet).* Lifted in libpd and pdlang mode
(`docs/DESIGN-region-control.md` section 5 "Step 1"): a run-time float into a region binop's right inlet or `clip~`'s bounds
reaches the region through the binop's message-driven `sig~`, whose value cell the region's run reads (the queue writes it
only at a tick start, so a value applies from the first run at or after the tick it precedes: Pd's rule), and the canvas's
control boxes (`r`, `expr`, `f`, `+`, `t`, a number box) build as at the root. Probes p318 (`tests/cases/vanobj.mk`),
inf dB and line-exact in both pd modes. I05L and I06L now stop at `soundfiler`; `bang~` beside output~'s `; pd dsp 1` builds
(row p247l), so I04L's and I07L's `dsp 1` rows are gone.

*BT5b10 (live control in a region, step 2: `bang~` in a region).* Lifted in libpd and pdlang mode
(`docs/DESIGN-region-control.md` section 5 "Step 2"): a `bang~` of a region (or of a plain sub-patch inside it) is a member
that emits no sample; its clock kernel stays in the last segment's `pd_sigctl_order` (Pd's DSP order, after the tick's
units) and queues only in a tick its region ran, so it bangs once per run at the next tick start. A `bang~` beside any
block unit builds too (the clocks run in the last segment). Probes p319 (`tests/cases/vanobj.mk`), inf dB and
line-exact in both pd modes; I04L's first refusal is now its `tabsend~` (node 2097174).

*BT5b11 (I04L renders: `tabsend~` in a region's plain sub-patch, the dead recorder).* Lifted in libpd and pdlang mode
(`docs/DESIGN-region-control.md` section 5 "Seam: I04L renders"): a `tabsend~` in a plain sub-patch below a region is a
member of the region, ordered by Pd's DSP sort against its table's `tabreceive~` in the region (a canvas or a sub-patch of
it); a receiver sorted before its sender reads the region's ring of `N` words, which a canvas with a transform now carries
too (every segment of the cut reads it, the last stores the sender's input). A `tabwrite~` no message can start is dropped
with its never-firing chain (the `adc~` that feeds only it, the `samplerate~` resize chain), with one `never-fires`
warning naming it. Probes p321 (`tests/cases/vanobj.mk`): 9 rows inf dB and line-exact in both pd modes, 8
FFT rows in `tests/cases/blockunit.mk` (line-exact; libpd 141.6-148.5 dB, pdlang 123.0-134.3 dB). I04L compiles in both pd modes with `-fembed-files`
(without it, its first refusal is `soundfiler`); an audible copy (the sample at 80 dB, a load-time `make-mask 300`, masking 1) renders at 127 dB (libpd)
and 123 dB (pdlang) vs libpd. With its noise source on, both modes measure 70.9 dB: `noise~ -> bp~ 10000 3` alone at the
root measures the same (a `bp~` gap, not the region).

*BT5b12 (I05L and I06L render: the early writer before a region's `tabreceive~` readers, beside block units).* Lifted in
libpd and pdlang mode; hvcc mode unchanged. I05L's and I06L's Hann `tabwrite~` (in `pd hann-window`, created after
`pd fft-analysis`) is the writer Pd runs first; the region's two `tabreceive~` read its table (backlog `41da4592`, B112 (a)).
- **The order, measured (BT5b4b).** Pd's region copies its table as it stood when its chain runs; with the writer's chain
  first (its boxes, or its sub-patch box, created after the region and the region's carrier), the run at the writer's first
  tick already holds that tick's 64 points (`rf_*` / `wf_*` of BT5b4b: tick 96 shows the first 64 points; with the region
  first, tick 96 is silent and tick 98 shows 128). `region_tests.rs`
  `a_region_receiver_sorted_after_its_writer_sees_the_ticks_writes` pins that shape against the measured trace.
- **The rule.** The early writer of BT5b4c (`tabsig::tabw_early`: every reader of its table sorted after its one
  message-driven writer, `delay::pd_dsp_order_tab`) now takes `tabreceive~` readers beside `tabread~` / `tabread4~`: a root
  receiver (a sink of the last segment) and a receiver in a `block~` region (any block size and overlap a region takes).
  `bgm_units` builds it beside block units: segment 0 of the cut tick evaluates the early writers' inputs and the inputs of
  the units of level 0, `tabw_sample` commits the tick's stores at that loop's last sample, and the units of level 0 (a
  region among them) run after the loop, so a region's copy, every later segment and the last segment's readers see the
  whole tick's writes. Refused by name: readers on both sides of the writer (`tabw_writer`'s order text), a reader of
  another class (`tabosc4~`, `tabplay~`), a reader of its table that feeds a block unit the cut tick runs at or before
  the writer's segment ("feeds a block unit", evaluated in that loop or an earlier one, before the stores), a reader
  inside a region of a level below the writer's segment ("is in the region of `block~`", BT5b21), a writer whose input
  reads its own table's reader (as before), a table shorter than the region's block. An early writer whose recorded
  signal reads a block unit (once refused, "reads the block unit") records in the segment after that unit (BT5b21).
- **Probes** (`tests/cases/vanobj.mk`, prefix `p323`): 12 rows, inf dB and line-exact in
  both pd modes, all refused by the base: I05L's Hann chain at the root and in a sub-patch at `block~ 1024 4`, `512 1`,
  `256 2`, `2048 4`; a `metro` writer (sub-patch and root), a host bang, the window applied twice (I05L's two receivers),
  a root `tabread~` beside the region, a root `tabreceive~` with no region, two regions over one table; and 8 FFT rows
  `p323m` .. `p323t` in `tests/cases/blockunit.mk` (I05L's two windows around `rfft~ -> rifft~`, the Hann writer created after the
  region, `block~` 1024 4, 512 2, 2048 4, 256 1, 512 1, 1024 1, 1024 2, 2048 2; line-exact, libpd
  323.6 dB .. inf, pdlang 137.9-139.3 dB), also refused by the base. Unit tests:
  `eval/tabreceive_cycle239_tests.rs` (a block unit beside an early `tabread~` reader; the two segment-0 refusals),
  `eval/tabrecv_written_tests.rs` (a root receiver after its writer; receivers on both sides), `unit/region_tests.rs`.
- **Measured** (plibpd, 94 x 512 frames, `-fembed-files`): I05L, the unedited copy, **128.85 dB** (libpd) and **117.27 dB**
  (pdlang mode), line-exact; I06L **126.71 dB** / **119.81 dB** on a copy whose `[loadbang] -> [level 1(` reaches
  `output~` (the corpus copy's appended connects name root boxes 39 / 40 of a canvas of 38 boxes, so Pd posts a failed
  connection and the copy is silent on both sides). `blockers.py` with `-fembed-files`: I04L, I05L and I06L compile in
  both pd modes (without it, `soundfiler` first); I07L's Hann `tabwrite~` (node 9437188) now passes the order check and
  stops at the run-time `s` to its table (node 9437200, the `resize` from the host-set size), after its rows 1-5.

*BT5b13 (live control in a region, step 3: `line~` and `tabread4~` in a region).* Lifted in libpd and pdlang mode
(`docs/DESIGN-region-control.md` section 5 "Step 3"); hvcc mode unchanged. A region's `line~` is a member stepped once a
sample of the region's run on its queue cells, its ramp counted in runs of the canvas (`x_dspticktomsec = sr * overlap /
(1000 N)`, `inc = biginc / N`), not in the block loop; a `tabread4~` is a member read per sample, its message-only onset a
`sig~` value cell (at the root too) and a `set` its table-select cell. Probes p329 (`tests/cases/vanobj.mk`):
14 rows inf dB and line-exact in both pd modes, all refused by the base. clickstrings1's and euclidean_patterns1's
read-windows rows are gone (`snapshot~` and a no-argument `select` are now their first refusals).

*BT5b14 (I07L: the load-time block size under the default receive rule, `lrshift~` in a region).* Lifted in libpd and
pdlang mode (`docs/DESIGN-region-control.md` section 5, seam "I07L's load-time block size"); hvcc mode unchanged (no
region). The fold of BT5b5 (`unit/loadfix.rs`) counts a GUI receiving the bus name as a host source only when the build
exposes the name (`pdlang_control::control::name_exposed`, D102's rule shared with `host.rs`): with an in-patch sender,
only under `--host-receive-all` or when `--host-receive` names it. An IEM GUI still counts as a sender (its send and
receive atoms are not told apart). `lrshift~` in a region is an emitted unit (`UnitBody::Shift`, `unit/lrshift.rs`): Pd's
`lrshift_tilde_dsp` clamp to `[-N, N]` and its left / right copy over the window; the box stays a shim instance created
at init (its number is shared with the queue's `ExtCall`) that nothing performs. Unit tests: `unit/lrshift_tests.rs` (the
kernel bit for bit against a model of Pd's at 64 .. 2048 points, left, right, 0, clamped; a region against its
`lrshift~ 0` copy shifted per window), `unit/loadfix_tests.rs`
`a_gui_receive_the_patch_also_sends_to_is_no_host_entry_under_the_default_rule`. Probes p331: 18
rows of `tests/cases/vanobj.mk` inf and line-exact in both pd modes, 8 lock-shape rows in
`tests/cases/blockunit.mk` (an `snr` bar where below inf); the base refuses all 26. Release irdiffs vs the base (default rows,
`--base-tree`): hvcc `differing-outside-new=0`; libpd and pdlang (`--allow-lift`) `lifted=0` and 4 differing comparisons,
`p330a_sel` / `p330c_select` (mul, ctx), which differ only in LLVM value numbering and differ run to run on the base
binary alone (a hash-order iteration, backlog `8aedb89b`).

*BT5b15 (a `send~` / `receive~` pair in a region: I07L's previous-window feedback).* Lifted in libpd and pdlang mode;
hvcc mode unchanged (no region). Pd's `send~` copies its input into a buffer of its canvas's block length, storing 0 for
a sample `PD_BIGORSMALL` flags (`sigsend_perform`, `sigsend_fixbuf`, `src/d_global.c` 41-72), and `receive~` copies that
buffer whole (`sigreceive_perform`, 131-149), so inside one region the pair is BT5b2's `tabsend~` / `tabreceive~` of a
table of `N` points:
- **The rule.** A `receive~` of a region (its canvas or a plain sub-patch below it) whose name's one `send~` is in the
  same region (`region::region_receive`) reads, when Pd's DSP sort runs the `send~` first (`delay::pd_writer_first`, the
  sort the root's `r~` uses), the sender's flushed input at the same sample of the window; otherwise the sender's input
  at that sample of the previous run of the canvas, zeros before the first run. Both orders measured against libpd
  (below): a `receive~` created after the `inlet~` that feeds the `send~`, or one the `send~`'s input depends on, is
  sorted first; one created before it, after.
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
- **Measured.** `tests/cases/region.mk` (`make -C tests check`): ten rows `region-sendrecv-*` in both pd modes, each order
  at `256 1`, `256 4` and `2048 4`, two pairs beside `rfft~` / `rifft~` at `1024 4` (I07L's shape), a `1e-25` input the
  `send~` flushes, two pairs of opposite orders on one `256 2` canvas, a receiver in a plain sub-patch: every row but the
  transform's exact vs libpd; the transform's 318.7 dB (libpd) and 138.8 dB (pdlang, `fft-float`), as a reblocked
  transform without the pairs (the same canvas with `sig~ 0` for the receivers: 516 libpd-mode samples an ulp apart where
  the result cancels to near zero). Unit tests: `unit/regionsr_tests.rs` (each order against its model at 128 and 256,
  overlap 2 and 4 built, the flush in each order, a receiver in a plain sub-patch, each refusal). Release irdiffs vs the
  base (default rows, `--base-tree`): hvcc, libpd and pdlang `differing-outside-new=0` (libpd / pdlang `lifted=0`: no
  irdiff row holds the pair). I07L (`blockers.py`, both pd modes, with and without `-fembed-files`): the `send~` row is
  gone; its only row is `soundfiler` in `pd insample` (with `-fembed-files` the run-time `soundfiler read`), then it
  compiles; the queue route (`--queue`) builds (`queue: OK`, its two couplings unchanged).

*BT5b16 (`cos~`, `wrap~`, `samphold~` and `delread~` in a canvas below one tick: the FFT corpus patch `qtfm1`'s feedback FM
operator).* Lifted in libpd and pdlang mode; hvcc mode unchanged (it never reads `block~`; its irdiff is 0 rows). The corpus
abstraction `abs_fm_op1fb` is a `block~ 1` canvas: `phasor~`, a `samphold~` sync, `-~`, `+~` (phase modulation), `*~`
(feedback gain), `wrap~`, `cos~`, and a one-sample feedback `cos~ -> delwrite~`, `delread~ -> *~ -> +~ -> wrap~ -> cos~` whose
delay `samplerate~` sets at load (`1000 / sr` ms).
- **Pd's rule** (source at f009fd8d). The three classes are per-sample loops with no use of the block length beyond the loop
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
- **Stays refused**, each with a unit test (`unit/subtick_tests.rs`, `delay/delreadq_cycle286_tests.rs`): a `delread~` with no
  `delwrite~` of the canvas ("no `delwrite~` of the canvas writes"), a line also named outside the canvas (a `delread~` outside
  reading it: "name one delay line"), the classes that read the block length (`line~`, `env~`, `tabsend~`, `tabreceive~`,
  transforms, `dac~`), and a `vd~` Pd sorts after its writer (BT5b4d).
- **Measured.** `tests/cases/subtick.mk` (`make -C tests check`, both pd modes, `exact` + `trace`, every row): the operator
  (`psub_fmfb`: sync, gain 0.3; `psub_fmfb0`: gain 0; `psub_fmns`: no sync, gain 0.7, the delay its creation argument 0 ms),
  each class alone at `block~ 1` and `8` (`psub_cos1/8`, `psub_wrap1/8`, `psub_samphold1/8`), and `delread~`: a reader feeding
  its writer (`psub_delfb1/8`, 0 ms), a reader sorted first (`psub_del0b1`, `psub_del0a8` 0 ms; `psub_del3a1/8` 3 samples), a
  reader sorted after its writer (`psub_delwf1` 0 ms, `psub_delwf8` 3 samples) and a delay a metro changes every 7 ms
  (`psub_delmsg1`); an exact `osc~` in the canvas (`psub_osc1`, `psub_osc8`, `psub_osc16c`, `psub_osc32`, `psub_oscmsg4`,
  the `psub_osc64` control: BT5b26 "Below one tick"). Unit tests: the lag against the source's formula for N = 1 .. 64
  and both orders, the rendered lag of both orders at N = 1 .. 32 and 0, 3 and 24 samples, each class's samples under
  `block~ 1`, `8`, `32` equal to `block~ 64`'s, and `an_exact_osc_below_one_tick_rounds_once_a_canvas_block`.
  The corpus operator beside its driver (`q1_op1fb`, the planner's probe in the cycle's evidence): inf dB, trace line-exact,
  both pd modes. `plibpd-gate` and the block-unit rows PASS (0 rows moved); release irdiffs vs the base: hvcc `differing=0`,
  libpd and pdlang `--sel 'block~'` `differing-outside-new=0`, `lifted=0` (no irdiff row holds these classes in a canvas below
  one tick).
- **The next blocker** (`blockers.py --queue`, both pd modes alike): `qtfm1`'s first row is now `block~` (object 45) in
  `root/pd monoblur4096/abs_monoblur4096`, `block~ 4096 4 1`: "reblocks its canvas (...), which is not built; it would reblock
  the signal object `cos~`" (the region's class rule: `cos~` is not a region class), then `tabsend~` there and `vline~`
  message refusals in `pd randomloopfm` (four up to the census's `--max 6`); the queue route refuses the same `block~ 4096 4 1` with the same text
  (`dev queue-diag`).
- **Nested.** A canvas below one tick may hold sub-patches; libpd and pdlang mode build two shapes, hvcc mode is unchanged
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
    applies: the inner one's owner walk stops at an owner below one tick of a block at least `M`, the outer one's at the
    root.
  - *Stays refused*, positioned at the outer `block~`, or at the inner one when its check runs first, each text naming both
    block sizes: a `block~ M` with `M > N` (a block larger than its owner's, which Pd buffers up with a latency; `block~ 64`
    in `block~ 32` too); a `switch~` or a reblocking `block~` (an overlap, resampling) in a sub-patch of the canvas ("the
    sub-patch's block length is not built" / "reblocks it again"); and, as before, a canvas below one tick inside a
    reblocked canvas of 64 or more (`block~ 8` in `block~ 128`). The next blocker of the larger-inner shape is the up-buffer:
    Pd's `inlet~` / `outlet~` of a canvas whose block is larger than its parent's collect and emit through a ring (the
    region unit's ring, BT5b4), which the sub-tick lowering has no place for.
  - *Measured* (`tests/cases/subtick.mk`, both pd modes vs libpd, `exact` + `trace`, every row exact): `psub_nest32` /
    `psub_nest8` (`osc~ 440 -> [pd outer]` with `block~ 32` / `8`, a plain `[pd inner]` holding `lop~ 3000`),
    `psub_nestosc8` (an exact `osc~` and `lop~` in the plain sub-patch, `block~ 8`), `psub_nestdel8` (a `delread~` behind its
    `delwrite~` in the plain sub-patch), `psub_nest2lv4` (two levels of plain sub-patches, `osc~` and `lop~` at the bottom,
    `block~ 4`), `psub_nestabs16` (two instances of the abstraction `psubabs_lpd`, `lop~ $1` and a `$0` delay line, in a
    `block~ 16` canvas), `psub_nestb16` (`block~ 16` in `block~ 32`: an exact `osc~` and `lop~`), `psub_nestb8`
    (`block~ 8` in `block~ 32`: an exact `osc~` and a `$0` delay line inside, `lop~` in the outer). Unit tests
    (`unit/subtick_tests.rs`): the delay line one and two plain levels down renders the samples of the same line in the
    canvas itself, lag `N + 1`, at N = 1, 8, 32; `block~ M` in `block~ N` (8 in 32, 16 in 32, 1 in 4, 8 in 8) renders as the
    `block~ M` canvas directly under the root, lag `M + 1`; `block~ 16` / `64` in `block~ 8` and a `switch~` sub-patch refused.

*BT5b17 (`cos~` and the never-fires drop in a reblocked canvas: `qtfm1`'s spectral blur `abs_monoblur4096`).* Lifted in
libpd and pdlang mode; hvcc mode unchanged (it never reads `block~`). The abstraction is a `block~ 4096 4 1` canvas: a
windowed `rfft~ -> /~ -> tabsend~`, a `bang~ -> t b b b -> until` loop over the frame (`tabread`, a running sum
`tabwrite`n into a second table, a `max` -> `* 100` -> `max 1` -> `$1 200` -> `line~` gain), `tabreceive~` of the sum times
the `line~` times `cos~` of `noise~` phases -> `rifft~` -> the window -> `outlet~`; its `pd tables` sub-patch holds the
window's saved data and a rebuild chain (`bng -> samplerate~ -> / 1024 -> osc~ -> *~ -> +~ -> tabwrite~`) that never fires.
- **Pd's rule** (source at f009fd8d). `cos~` is one perform over the canvas's vector (`src/d_osc.c` 159-170, `cos_dsp`),
  a table lookup per sample with no state and no use of the sample rate (`src/d_osc.h` 22-71, `COSPERF`), so a canvas run
  at overlap times the rate (`src/d_ugen.c` 1143) leaves its output unchanged: it is a region class at any overlap
  (`region::region_signal_ok`). The rebuild chain never sends on a headless device: an IEM `bng` with no receive name and
  its init flag clear never sends (`src/g_all_guis.c` `iem_inttosymargs`), `samplerate~` sends only when a bang reaches it,
  and the `tabwrite~` it ends in writes only after a `bang` / `start` (`src/d_array.c`), which never comes: the chain has no
  effect in Pd, so taking it out is exact.
- **What is built.** The never-fires drop (`desugar_gui`, the control layer's `desugar/neverfire.rs`) runs after the
  reblocking check, and `unit/dead.rs`'s `prune` (before the check) deletes the dead `bng` and writer first, so the check
  saw `samplerate~ -> / 1024 -> osc~` as members and refused the `osc~` (a float into it; at overlap above 1, before
  BT5b26, the `osc~` itself).
  Now `prune`, for a reblocking canvas whose check still refuses, asks the drop for its boxes on its own input
  (`dead::never_fire_drops`: the connected objects `desugar_gui` turns into comments, its warnings not printed twice) and
  takes those inside the canvas out with their connections: a box the drop removes is not a member of its region. A
  canvas the check passes is never desugared there, so its IR is unchanged; the drop's own rule, warning text and hvcc
  mode are unchanged.
- **Measured.** `tests/cases/overlap.mk` (`make -C tests validate check`, both pd modes): `cos~` alone at `block~ 256 4`,
  `1024 4` and `512 2` (with a quarter-phase second `cos~`), the dead chain beside a live `*~` path at `256 4`
  (`pov_deadosc_4`) and `256` (`pov_deadosc_1`), and in a plain sub-patch below a `1024 4` canvas whose live path reads the
  table it would rebuild (`pov_deadosc_nest`): exact vs libpd (inf dB). The blur's signal half (window, `rfft~`,
  `tabsend~` -> `tabreceive~`, `cos~` of a `noise~` phase and of that phase minus 0.25, `rifft~`, a loadbang `line~`
  gain) at `1024 4` and, with the dead `pd tables` chain, `4096 4` (`pov_blurlite_*`): libpd exact; pdlang 135.1 and
  133.7 dB (`snr 120`: the transforms run in binary32, `fft-float`). Unit tests: `unit/monoblur_tests.rs`. `plibpd-gate`
  and the block-unit rows PASS (0 rows moved); release irdiffs vs the base: hvcc `differing=0`, libpd and pdlang `--sel
  'block~'` `differing-outside-new=0`, `lifted=0` (no irdiff row holds these shapes).
- **Stays refused.** A live float into an `osc~` / `phasor~` in the canvas, at any overlap (a chain a receive can feed is
  not dropped; the `osc~` / `phasor~` itself at an overlap above 1 is built since BT5b26); the blur's frame loop itself (BT5b18 builds its `tabreceive~`, BT5b19 its `tabread`
  of the `tabsend~` table). The monoblur-like rows with that loop are not in `overlap.mk`.

*BT5b18 (a `tabreceive~` over a table a control `tabwrite` / `array set` writes, at the root and in a region).* Lifted in
libpd and pdlang mode; hvcc mode unchanged (`unsupported object class 'tabreceive~'` at the root, the signal sub-patch order
text in a sub-patch).
- **Pd's rule** (`src/d_array.c` at f009fd8d, `tabreceive_perform`): at each run of its canvas the receiver copies the first
  `min(points, N)` of the table's CURRENT points and writes zeros after them, `N` the canvas's block length; a control write
  (`tabwrite_float`, `array_set_list`) runs at message time, between DSP ticks, so it changes what the next run copies.
- **What is built.** The control layer (`pd_mtab_init`, `PD_MTAB_UNBUILT_READERS`, prims.rs) no longer refuses the receiver;
  `pd_tabrecv` (eval/tabsig.rs) returns the table's load-time points for a table of the queue plan's `mtabs`, and
  `tabrecv_sample` reads the table's queue cells (`mtab_buf`: the run of cells, or the table's own block from 1 KB) at the
  sample's place in the block, the region's loop index in a reblocked canvas (64 at the root). The cells change only between
  ticks, so a region's run (one point in time) copies the table as that tick holds it. A second writer (`tabwrite~`,
  `tabsend~`, `soundfiler`) of such a table keeps its refusal, as does a resize (`array size`) and an `array set` no queue
  schedules.
- **Measured.** `tests/cases/tabrecv.mk` (`make -C tests validate check`, both pd modes, `exact` + `trace` each): the root over
  64, 40 and 200 points and an `array set` writer; `block~ 256 4 1` over 256, 100 and 600 points with the writer at the root,
  the writer and an `array set` inside the canvas, and a `bang~ -> until` writer there (the blur's shape, small);
  `block~ 1024 2 1` over 1024 points. Unit tests: `eval/tabrecv_ctl_tests.rs` (the JIT against the queue's reference machine,
  both pd modes; the shapes still refused; hvcc mode).
- **The next blocker** (both pd modes alike). `qtfm1`'s census (`blockers.py --queue`) has no `tabreceive~` row: its one row
  is the root's `@hv __pd_random`. `abs_monoblur4096` alone (a scratch wrapper `osc~ -> *~ 0.5 -> [abs_monoblur4096] -> dac~`)
  stops at its frame loop's control `tabread $0-spect` (object 14, `abs_monoblur4096.pd:16`): "`tabread` over table `N-spect`:
  `tabsend~` (object 9) may write it (a second writer ...)". The table a `tabsend~` writes is no queue cell run: the
  lowering feeds each `tabreceive~` from the sender's input or a ring (BT5b2) and stores no table, so a control reader has
  nothing to read. Lifting it needs the sender's last stored window kept as cells the queue reads at message time (Pd's
  `tabsend~` stores `min(N, points)` points at each run of its canvas): a new cell kind in the queue plan (`plan.rs`,
  `build_queue.rs`, `qsim.rs`, `queue.rs`, `lower/queue_gen.rs`) whose values a signal object writes and the control
  reference machine cannot model, a design step. After it (`blockers.py` on the wrapper, the `tabread` turned into a
  comment): the two inlet messages `[; $1-spect const 0(` and `[; $1-spectsum const 0(` (a message addressing the
  `tabsend~` table and the control-written one; docs/DESIGN-control-runtime.md section 50 point 6), then the wrapper
  compiles (the `pd tables` rebuild chain is dropped, BT5b17).

*BT5b19 (a control `tabread` of a table one `tabsend~` writes, at the root and in a region: the blur's frame loop).*
Lifted in libpd and pdlang mode; hvcc mode unchanged (`*~ feeds tabsend~ which has no outgoing edge` at the root, the
signal sub-patch order text in a sub-patch).
- **Pd's rule** (`src/d_array.c` at f009fd8d, `tabsend_perform`): at each run of its canvas the sender stores `n = min(N,
  points)` samples of its input into points 0 .. n - 1, `N` the canvas's block length, each `PD_BIGORSMALL` sample as 0;
  points from n on keep their old values. A control `tabread` runs at message time, between DSP ticks, so it reads the
  points the last run stored (the load-time points before the first run). A `bang~` of a reblocked canvas fires after the
  tick in which the canvas ran (its clock is set in the run), so a frame loop it starts reads the window that run stored.
- **The store.** The table is queue cells, as one a control `tabwrite` writes (BT5b18; the queue side is
  `docs/DESIGN-control-runtime.md` section 90): the control layer lists it with its load-time points
  (`pd_sendtab_init`), the queue plan holds its cells and, under `pd_mtab_send_key(sender)`, the sender's entry for them.
  The sender writes the cells (`tabsig::mtab_buf`: the run of cells, or the table's own block from 1 KB), sample by
  sample, where the canvas's run computes its input; the queue reads them only between ticks, so it sees the last run's
  points, and the store needs no ring of its own:
  - **at the root** (a canvas of 64) the sender is a block-ring writer (`build.rs` `root_tabsend_stores`, interned
    before the rings' inputs resolve) whose ring input is the sender's own `Signal::TabRecv` fed its input: its
    evaluation (eval.rs) stores the flushed sample at the sample's place in the tick (`TABRECV_TICK_KEY`, which such a
    patch seeds), and yields what a `tabreceive~` after it would copy, which the ring then keeps for one before it;
  - **in a region** (`block~ N [O]`, no resampling) each `tabsend~` of the canvas or a plain sub-patch below it whose
    table a control `tabread` reads is a `region::TabStore`: its input is one more resolved input of the region after the
    rings' (`tab_stores`), a sink of the inner cut's last segment, stored at window sample `s` of each run (every `N /
    O` samples) into point `s`. A region holding such a store runs whether or not its `outlet~`s are read (Pd runs it).
  - `tabsig::tabsend_store` writes point `s` while `s < min(N, points)` and rewrites the last stored point with itself
    past that, so a sample needs no branch.
- **The reference machine** keeps the load-time points (no signal object runs there): the unit tests check the plan and
  the refusals (`control/tabsendread_tests.rs`), the JIT against Pd's rule on a constant input at the root (64 points of a
  100-point table stored, a 40-point table whole) and in a `block~ 128` canvas (`lower/eval/tabsendread_tests.rs`), and
  the suite rows judge the values against libpd.
- **Stays refused**, each with a unit test: two `tabsend~` of one table, a `tabsend~` beside any other writer (a control
  `tabwrite` / `array set`, a `tabwrite~`, a message or `send` to the table other than a `const`, which BT5b20 builds), a control `tabread4`
  and the `array` readers of the table, a signal reader other than `tabreceive~` beside it, and the static schedule (a
  `loadbang` reader builds on the run-time queue, reading the load-time points). A root `tabsend~` in a patch with a
  block unit keeps the cut tick's "table writers or `tabreceive~`" refusal.
- **Measured.** The planner's four probes (`pts_root`, `pts_blk`, `pts_loop`, `pts_out`): inf dB, traces line-exact, both
  pd modes. `tests/cases/tabsendread.mk` (`make -C tests validate check`, both pd modes, `exact` + `trace` each, 22 rows
  pass): the root over 64, 200 (its first 66 points filled at load) and 40 points, `1e-25` / `1e25` inputs stored as 0
  and `1e-15` kept, a `loadbang` reader before the first run, a `$0` name read in a sub-patch; `block~ 256 4 1` with a
  `bang~` reader in the canvas, the blur's `bang~ -> until` loop, a reader at the root, tables of 600 (260 filled) and
  100 points. `plibpd-gate` and `fmpd-gate` PASS (0 rows moved). Release irdiffs vs the base: hvcc `differing=0`; libpd and pdlang `--all --base-tree --allow-lift`
  `differing-outside-new=0`, `lifted=0`, `moved=0` (no irdiff row reads a `tabsend~` table with a control `tabread`).
- **The next blocker** (both pd modes alike). `abs_monoblur4096` alone (the scratch wrapper of BT5b18, `blockers.py
  --queue`): its first row is now the inlet message `[; $1-spect const 0(` (msg node 1048597): "`tabsend~` (object 9):
  ... table `1004-spect` has a second writer: a message box sends to a receiver named at run time (node 1048597)"; then
  `[; $1-spectsum const 0(` (1048599), then the wrapper compiles; the queue route is `queue: OK` (its `bang~` coupling).
  Pd's `const` message to a garray sets every point at message time, between ticks; for the `tabsend~` table the next
  run's store then overwrites the first `min(N, points)` points, so building it needs the message as a second writer of
  the sender's cells (a queue `StoreAt` loop over the table at the message's time). `qtfm1`'s census is unchanged: its
  one row is the root's `@hv __pd_random`.

*BT5b20 (Pd's array method `const` sent to a table's name, and the blur's `[$0] -> [; $1-NAME const 0(` clear).* Lifted in
libpd and pdlang mode; hvcc mode unchanged (hvcc's `table` has no receiver).
- **Pd's rule** (`src/g_array.c` at f009fd8d, `garray_const` ~942): a `const [g]` message sent to a table's name (a `;`
  part of a message box, `[s NAME]`, `[send NAME]`) sets every point to `g` (0 with none) at message time, between DSP
  ticks. A `tabsend~` of the table then overwrites points 0 .. `min(N, points) - 1` at the next run of its canvas
  (BT5b19), so the constant lasts until that run on those points and for good on the points past them.
- **What writes the cells, when.** A table a `[const ...(` message box sends to and something reads is run-time queue
  cells (control `prims.rs` `pd_const_tables`, listed by `pd_mtab_init`; a table one `tabsend~` writes and a control
  `tabread` reads is already cells, `pd_sendtab_init`), and the queue lowers the message to one statement,
  `QStmt::Fill` (every point of the cells set to `g`, a loop in `queue_gen.rs`), where the message arrives: on the
  loadbang chain before the first tick, at a `metro`'s time after it. So the cells have, in message order, the control
  writers (a `tabwrite`, an `array set`, the `const`) between ticks and the one `tabsend~` at each run of its canvas
  (its stores, BT5b19); a `tabreceive~` copies them at its own place in the DSP order (BT5b18), a control `tabread`
  reads them at message time. A list into such a table is `garray_list` on the cells (a `StoreAt` per point, from a
  constant start index). A `loadbang`-only fill (`[loadbang] -> [const V( -> [s NAME]`, `pd_loadfill_of`) keeps its
  constant table (the rows `p289*`). The signal side changes in one place: the writer scans (`tabsig.rs`
  `writer_of_fill`, `pd_tabsend`, `non_receive_reader`) take a send of such a table as a writer of the cells
  (`pd_table_send_writes_cells`), not a second writer.
- **The blur's clear.** `[bang( -> [$0] -> [; $1-spect const 0(`: a `[$0]` box is Pd's `[float]` of its canvas's `$0`,
  which the loader resolves. A message box whose every source is one such box that only bangs reach (or nothing) gets
  that value as its `$1`, so a symbol token holding `$1` (`$1-spect`) is the name realised (`binbuf_realizedollsym`,
  `src/m_binbuf.c` ~530): `desugar.rs` `lower_pd_dollar0_msgs` rewrites the box before `lower_pd_sends`, and its `;`
  part becomes a constant send. Any other dollar symbol keeps the message-box refusal ("message atom `$2-x` ($0 /
  non-numeric $) is not supported").
- **The reference machine** runs `Fill` on its cells (`queue.rs`), so a control `tabread` after the `const` reads the
  constant there too (`control/constmsg_tests.rs`); a `tabsend~`'s stores are not modelled there (BT5b19).
- **Stays refused**, each with a unit test (`control/constmsg_tests.rs`, `lower/eval/tabrecv_written_tests.rs`,
  `lower/unit/loadfix_tests.rs`): any other `garray` method than `normalize` (docs/DESIGN-control-runtime.md section
  102) into a table something reads ("a `sinesum` message sent to table `tl` (Pd's garray method changes the table's
  points at message time) is not lowered in libpd / pdlang mode (a list and `const` are)", the public diagnostic too,
  whatever route the patch took); a `const` whose argument is not
  one constant float; two `tabsend~` of the table or a `tabwrite~` beside it (their BT5b19 texts; a `soundfiler` keeps
  section 50's); a `const` into a `tabsend~` table no control `tabread` reads (the lowering's `tabsend~` check: "`s`
  sends a message to it"); a run-time `const` from a box other than a `[const ...(` message box ("a `const` sent at run
  time to table `tl` is not lowered ..."). Before, a `const` / `normalize` into a load-time table a
  control `tabread` reads was dropped silently (the reader kept the load points).
- **Measured.** The planner's probes `pcm_*` (both pd modes): `pcm_plainr`, `pcm_ldc`, `pcm_root`, `pcm_sconst`,
  `pcm_blk`, `pcm_ctl`, `pcm_ctlrv`, `pcm_plain`, `pcm_dolblk` compile and render inf dB / >= 90 dB with traces line-exact
  vs libpd; `pcm_plainn` and `pcm_ldn` are refused naming `normalize`; `pcm_plainl` (a run-time list into a load-time
  table) keeps its `garray_list` refusal and `pcm_dol` its plain-sub-patch `tabsend~` refusal. `tests/cases/constmsg.mk`
  (`make -C tests validate check`, both pd modes, `exact` + `trace` each, 18 rows pass; the `p289*` rows pass): a
  load-time table on the queue (a bare `const`, a list fill at load beside it, `[send NAME]`) and on the static loadbang
  schedule, one a `tabreceive~` copies, a control `tabwrite` table, a root `tabsend~` table of 200 points (`;` and `[s
  NAME]`, a read right after the `const`), a `block~ 256 4 1` sender over 600 points, the blur's clear in its shape.
  `plibpd-gate`, `fmpd-gate` and `vanilla-inv` PASS (0 rows moved). Release irdiffs vs the base: hvcc `differing=0`;
  libpd and pdlang `--all --base-tree --allow-lift` `differing=0`, `lifted=0`, `moved=0` (no irdiff row sends a `garray`
  method message to a table something reads).
- **The next blocker.** `abs_monoblur4096` compiles both ways in both pd modes (the scratch wrapper with its clear
  inlet unconnected, and fed by a `metro 500`: 141.9 dB libpd mode, 135.0 dB pdlang mode, traces line-exact). `qtfm1`'s
  census is unchanged: its one row is the root's `@hv __pd_random` ("a symbol stored by a value object (hvcc stores
  its hash) is not lowered by the run-time queue").
- **Past the `seed`: the signal tree.** A copy of `qtfm1` with its 13 `[seed \$1(` boxes turned into comments passes the
  run-time queue (`dev queue-diag --all`: `queue: OK`), and its compile then grew without bound (past 8 GB in 29 s,
  both pd modes). The shape that grew: a signal outlet read by several consumers whose paths meet again. The graph walk
  (`lower/resolve.rs` `resolve_edge`) built a fresh tree for each consumer of an outlet, and `cos_expansion` copied its
  input and the series' `x` / `x2` into every product, so the tree grew by a constant factor per stage: about 60 per
  chained `cos~` (the FM operators chain `cos~`, `wrap~` and feedback), 2 per `+~` fed on both inlets by one box. The
  emitted IR was already linear (emission is memoised per key), only the Rust-side tree was not. The fix: a `Signal`'s
  operands are shared (`Rc<Signal>`); `resolve_edge` resolves each (source node, outlet) once
  (`SendRecvPlan::resolved`) and hands every consumer that value; `cos_expansion` builds each node once;
  `FmaPlan::apply` rewrites a shared operand once (a memo by address over all the roots); the walks over a tree
  (`Signal::find`, `unit_reads`, `ctl_leaves`, `holds_tabrecv`) go through `Signal::visit_once`, which visits a node
  once. Measured (release, every mode, a 4 GB address-space cap): 16 chained `cos~` compile in 0.04-0.2 s at 60 MB peak
  (the base aborted at the cap with 4), 64 stacked `+~` diamonds in 45 ms at 52 MB (the base took 10 s and 2.7 GB with
  24); the IR of every irdiff row is unchanged in the three modes; `lower/resolve/sharing_tests.rs` counts the distinct
  nodes of the trees.
- **The next blocker** (the no-seed copy, both pd modes alike; its compile takes 9.9 s at 105 MB peak, most of it in
  the control layer's `build_queue` (`queue_libs::expand_queue`, run for `ControlPlan`'s `tabw_queue_plan` and
  `check_pd_table_lists`), not in the signal tree): a refusal, `*~` (object 41 of `pd ddly1` in `pd chorus2`,
  `qtfm1.pd:4350`) "has no scalar arg and no signal on inlet 1: `*~` (node 106954798) is deleted by hvcc with its
  connections (its k is 0 and nothing is connected to its right inlet): the effect on node 106954778 inlet 0 (*~) is not
  modelled". The right inlet's signal reaches a `*~` with no argument and nothing on its right inlet; hvcc deletes such
  a box with its connections, which hvcc mode keeps; the pd modes lower Pd's `x * 0` there (docs/DESIGN-compat.md "A `*~`
  whose k is 0"), and that refusal is gone.
- **Past the `*~`: a same-tick `delread~` beside the unit** (the unedited copy, its `seed` boxes as saved, both pd modes
  alike, capped at 8 GB: the static route's one refusal, and `dev queue-diag --all` says `queue: OK`): `rev3~.pd:412`, `[delread~
  $0-early1 1.42763]` in `pd early` / `pd read1` of `[rev3~ 100 90 3000 20]` (`qtfm1.pd:4163`), "delread~ (object 1)
  reads delwrite~ (node 67108865) in the same tick: Pd runs the writer first, and the delay of 1.42763 ms is 11 samples at
  8000 Hz, below one tick (64 samples); the block unit block~ (node 124780589) cuts the tick ..." (section "What the cut
  keeps and what it refuses"). rev3~'s early reflections are four such pairs (lines `$0-early1` .. `$0-early4`, each
  written in `pd write<k>` and read in `pd read<k>` 1.42763, 3.23873, 5.2345 and 7.82312 ms later, each line as long as
  its delay; Pd sorts each writer first, and every delay is below a tick at 8000 Hz), and no line's `delwrite~` input
  reads a unit output (the change below moves all four).
  - *The design that lifts it.* A cut tick already writes a line in its first segment beside its reads when a same-tick
    `vd~` needs it (`unit::plan_lines`, `UnitPlan::del_first`, section "A line written in segment 0"), and a cut tick loads
    every `delread~` in that segment, after the line's write when Pd sorts the writer first (`lower/abi.rs`'s delay block,
    `writes_here`). The same move lifts a same-tick `delread~`: `plan_lines` takes the lines such a reader reads
    (`delay::unit_pairs`: Pd sorts the writer first, a delay below a tick at 8000 Hz) as lines that want segment 0, writes
    them there on the `vd~`'s condition (the `delwrite~` input reads no unit output; no `vd~` of the line is evaluated in a
    later segment), and `refuse_split_delay_pairs` refuses only a pair whose line stays in the last segment, naming why
    ("its `delwrite~` reads the block unit ... (node N), so pdlang writes the line in the tick's last segment").
  - *Measured.* The change builds the simple pair bit for bit as the same patch without the unit, in both pd modes
    (`lower/delay/unit_pairs_tests.rs`): `osc~ 440 -> delwrite~ d 100`, `delread~ d <ms> -> dac~` right, `osc~ ->
    block_unit_copy~ -> dac~` left, `<ms>` 0, 0.5, 1, 2 and 7.9, and the clamped short line (`delwrite~ d 1`, `delread~ d
    10`); the pair whose writer reads the unit stays refused with the reason. The suite's `tests/cases/revlift.mk` holds
    the pairs on the root canvas and in sub-patches, rev3~'s four cascaded lines and a message-driven `phasor~` into a
    moved line through a `vd~`, each beside a `block~ 128` canvas: exact vs libpd in both pd modes, but for the `vd~` row
    in pdlang mode (`vd-float`, 152.37 dB, as the same patch without the `block~`).
  - *The panic the move exposed, and its cause.* With the lines moved, qtfm1's compile panicked in the last segment's
    emission, "control-driven node 115343367 must be pre-seeded in the sample" (`lower/eval.rs`), node 115343367 being
    rev3~'s queue-driven modulation `phasor~` (`[+ ] -> [phasor~]`). The evaluation that reached it was not one of the
    segment's own: the pd modes run a patch whose delay objects sit in a sub-patch in the per-graph order
    (`DelayPlan::hv_seq`, `lower/abi.rs` `emit_block_loop`), and at each `vd~`'s place in that order the emission
    looked the `vd~` up in the segment's roots with `Signal::find`, which descends through every node. In the last
    segment the roots reach rev3~'s modulated `vd~` only under nodes the segment takes from a tap (they feed the moved
    lines, so segment 0 evaluates them, the `vd~` and its `phasor~` with them); the walk (`unit::segment`) rightly gives
    the segment no tap for the `vd~` or the `phasor~`, but the lookup found the `vd~` below the tapped node and evaluated
    it again, down to a leaf only segment 0 seeds. The lookup now stops at a node the sample's memo already holds
    (`find_unmemoised`): the `vd~` is evaluated at its place only where the segment's evaluation would reach it. In a
    tick that is not cut, a memoised node with operands was evaluated with them (a `vd~` below it is memoised too), so
    the lookup's result evaluates nothing new there and the IR is unchanged. `lower/unit/movedline_tests.rs`
    holds the shape (a moved line's input over a `vd~` a message-driven `phasor~` drives, in a sub-patch): it panics with
    the move alone and renders the bits of the patch without the unit with the fix.
  - *qtfm1 now.* Its census (the unedited copy, both pd modes, capped at 8 GB) stops at "compiles"; the queue route
    says `queue: OK`, with the `bang~` -> `t` coupling in `abs_monoblur4096`. Rendered by `harness/plibpd.py` (pdref
    cannot: hvcc's generation fails on the patch) it is 117.95 dB vs libpd in libpd mode and 117.96 dB in pdlang mode
    (worst channel; 121.02 dB on the other), its trace line-exact.

*BT5b21 (euclidean_patterns1 renders: the early writer that records a block unit's output).* Lifted in libpd and pdlang
mode; hvcc mode unchanged (it refuses a `tabwrite~` in a signal sub-patch before this rule). euclidean_patterns1's
`[tabwrite~ $0bufferfx1r]` in `[pd bufferfx1s]` is an early writer (BT5b12: Pd runs it before every reader of its table)
whose recorded signal is the output of the `block~ 4096 4` region of `[pd pvoclooprandom]/[pd pddocpvoc]`.
- **Pd's order.** Pd's DSP sort runs a unit (a transform, a region) before every box its output reaches, so the writer
  runs after the units its input reads and before its readers: the readers see the tick's writes, which hold the
  units' output of the same tick.
- **The rule** (`unit::segment`). An early writer's input is a root of segment `1 + L`, `L` the deepest level among the
  units it reads (segment 0 when it reads none, as before): that loop evaluates the input, after every unit of level
  `L` ran, and `tabw_sample` commits the tick's stores at its last sample (`SegPlan::tabws`; a middle segment steps
  the writer per sample on its own counter and command cell, as the last segment steps a late writer). The cut has at
  least one segment past every writer's, so a tick whose writer reads a unit of the deepest level gains a segment with
  no unit call between it and the last: the readers of the last segment, and the units of a level above `L` with the
  regions among them, run after the commit and see the whole tick. A writer that reads no unit keeps segment 0 and the
  IR of every patch built before is unchanged.
- **Refused by name** (`bgm_units`): a reader of the writer's table that feeds a unit of level `L + 1` or below
  ("its reader (node N) feeds a block unit": evaluated in the writer's loop or an earlier one, before the commit); a
  reader inside a region of a level below `L + 1` ("is in the region of `block~` (node N), which a cut tick runs before
  the writer's stores"); a `vd~` of segment `L + 1` reached through the writer's input names that segment
  (`unit::early_vds`).
- **Unit tests** (`lower/eval/tabreceive_cycle239_tests.rs`, all refused by the base): the identity unit into the writer
  (the reader sees the tick's `2 j / 64` from tick 0, bit-exact), euclidean_patterns1's seam at `block~` 256 2 and
  1024 4 (the reader, reading point `j` at sample `j`, equals the region's output bit for bit), and the two refusals.
- **Probes** (`tests/cases/ewunit.mk`, `tests/patches/ewunit/`, prefix `pew`): 8 patches, 16 rows, both pd modes,
  traced, all refused by the base: the seam at `block~` 1024 4 and 512 2, the region one canvas deeper, two writer /
  reader tables, a `tabread~` reader, a host-bang writer, a `loadbang` writer at `block~ 256 1`, and two levels of root
  units (`rfft~ -> rifft~`) before the writer. libpd mode 191.38-335.07 dB, pdlang mode 136.90-139.09 dB (the
  transforms' binary32 neighbours; `fft-float`), traces line-exact.
- **euclidean_patterns1 now.** Its census (the unedited copy, both pd modes, capped at 8 GB) stops at "compiles"; the
  queue route says `queue: OK`. Rendered by `harness/plibpd.py`: 88.45 dB vs libpd in libpd mode (92.10 dB on the other
  channel) and 25.77 dB in pdlang mode (29.41 dB), its trace line-exact. Both modes first differ at the same sample,
  tick 1 (ch0, frame 95, 1.9e-9 of 0.018), long before the `block~ 4096 4` region's first output (its latency is
  4032 samples); what differs there is not known yet.

*BT5b22 (morf2 renders: `abs~` in a region, a message-fed `expr~` inlet, an `adc~` beside a block unit).* Three lifts of
libpd / pdlang mode; hvcc mode is unchanged.
- **The region class list** (`region_signal_ok`, `unit/region.rs`) takes `abs~`: Pd's kernel is a per-sample `fabs` with no
  state and no use of the rate or the block length (`abs_tilde_perform`, `src/d_math.c` 802-836), so the inner loop's
  `eval_node` runs it as at the root, in a canvas of any overlap.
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
  from the region's first run at or after the tick they precede. A user's own `sig~` fed by a message in a region keeps
  its refusal; a `$f` in a scalar subtree, an `if` condition, a function argument or a unary operand, a `$i`, a `$f1`, a
  box whose `$f` inlets no message reaches, a signal into a `$f` inlet, an inlet fed by both signals and messages and a
  message other than a float (a `set 4` box) keep the box's refusal (outside a region the `$f` or message text, in one
  the region's message text).
- **An `adc~` in a patch whose tick a block unit cuts.** `build_plan` no longer refuses it: the tick loop passes the
  input channels to the first segment only (`TickEnv::inp`), which reads the tick's sample at `block_base + i`; a later
  segment reads the `adc~` value from its tap (`is_seeded_leaf`).

Unit tests `unit/regionexpr_tests.rs` (each fails on the base: the `block~` / `$f` / `adc~` refusals) and
`sigexpr/inlets_tests.rs`. Suite rows `tests/cases/morf.mk` (`pmorf_a` .. `pmorf_h`, hand-written shapes): every row exact
and line-exact in both pd modes except `pmorf_e_fftsel-pdlang` (two `rfft~`, `abs~`, the `expr~` mask, `rifft~` at `block~
1024 4`: `fft-float`, 129.37 dB, bar 120). The FFT corpus patch morf2 compiles on both routes and renders (`harness/plibpd.py`,
`adc~` fed on both sides) at 397.9 dB vs libpd in libpd mode and 137.3 dB in pdlang mode, its trace line-exact.

*BT5b23 (timbrestamp1's load side: a `select` and an init GUI on the way to a `block~`'s `set`).* Lifted in libpd and pdlang
mode; hvcc mode is unchanged (`loadfix::fold` returns an hvcc-mode patch as it is). timbrestamp1 sends a nameless `hradio`'s
saved value (init flag set) through `[select 0 1 2 3]` -> `[1024(` ... `[8192(` -> `[set $1 4(` into its FFT canvas's `block~`.
- **The rule** (BT5b5's load-only set, `unit/loadfix.rs`): `select` / `sel` passes a load-only message on (Pd's `sel2_float`,
  `src/x_connective.c:419`, bangs the matching case's outlet, else sends the float from the last one), and an `hsl` `vsl`
  `nbx` `tgl` `hradio` `vradio` with its init flag and no receive name is a load-only root (`is_init_gui`): Pd sends its
  value at load (`radio_loadbang`, `src/g_radio.c:524`; the flag is bit 0, `iem_inttosymargs`, `src/g_all_guis.c:901`) and a
  compiled patch has no GUI to click. The load schedule takes the GUI through `desugar_gui` (the control layer's
  `lower_iemgui_init` sends the value). A load-only box whose every connection went into a folded sink or a dropped box is
  dropped on any canvas (a root `select` left feeding nothing is refused by the static schedule). A GUI without the init
  flag, or with a receive name (the host sets it), keeps the patch unfolded and refused.
- **Measured.** Unit tests `unit/loadfix_tests.rs` (`a_select_at_load_passes_its_case_on_to_the_set`,
  `an_init_gui_at_load_is_a_load_time_root`: each fails on the base; `a_gui_without_init_or_with_a_receive_name_keeps_the_refusal`).
  Suite rows `tests/cases/timbre.mk` (hand-written; each refused by the base in both pd modes): the `select` chain at `block~
  256` set to `1024 4`, an init `hradio` through a `select` at `block~ 128` set to `512 2`, an init `tgl` (nonzero 512) at
  `block~ 64` set to `512 4`, each exact and line-exact in both pd modes; an init `nbx` (512) at `block~ 1024` set to `512 4`
  around `rfft~` -> `rifft~`: 335.65 dB libpd, 140.73 dB pdlang (`fft-float`), line-exact.
- **timbrestamp1** (`harness/blockers.py --queue`, both pd modes): the `block~` row is gone; the first stop is the `msg`
  `[; $1-hannts1 resize $2(` (node 2097179, "message atom `$1-hannts1` ($0 / non-numeric $) is not supported"), then the
  patch compiles. A Pd-equivalent copy with `$0-hannts1` / `$1-hannts1` one literal name (`[$0]` kept; the table is local
  either way) stops at its window table: "`tabwrite` (node 2097164): `tabwrite` over table `tmbrhann`: `s` (node 3145765)
  may write it (a second writer ... of a table written at run time is not built yet)", the `;` `resize` beside the
  `until` -> `tabwrite` Hann fill (the queue adds "a `resize` message sent to table `tmbrhann`"). Both run at load only;
  folding them (a `;` resize fed by `[$0] -> [pack f f]`, a table written by a load-time `until` loop) is the next step.

*BT5b24 (timbrestamp1 renders: a load-time `;` resize is the table's size).* Lifted in libpd and pdlang mode; hvcc mode is
unchanged (`fold_resizes` returns an hvcc-mode patch as it is). timbrestamp1's abstraction sends `[$0] -> [pack f f] ->
[; $1-hannts1 resize $2(` at load, then fills the table with a Hann window by an `until` -> `tabwrite` loop; three
`tabreceive~` read it in the FFT canvas.
- **Pd's rule.** A message box evaluates its `;` parts with the message it got as `$1 ... $N` (`binbuf_eval`,
  `src/m_binbuf.c` ~640-700 at f009fd8d): a dollar-symbol destination is realised by `binbuf_realizedollsym` (~530), a
  whole `$N` destination must be a symbol argument, and each part is sent to the realised name. `resize N` to an array
  is `garray_resize_long` (`src/g_array.c:1327`: N truncated, at least 1, the first points kept). Sent only at load, it
  has run before the first DSP tick, so the table has that size throughout.
- **The rule** (`unit/loadfix.rs` `fold_resizes`, BT5b5's load-only set): a table's senders are its `s NAME` boxes and
  every message box with a `;` part that may name it (a literal name, a dollar symbol one of whose realisations can be
  it, `pd_dollsym_matches`, or a whole `$N`). When each is fed by load-only boxes alone, the static loadbang schedule
  gives the messages each message box gets at load (`load_messages`, the box a sink); each message, a bang or a list
  of floats, is the box's arguments, its parts' destinations are realised (`pd_realize_dollsym`) and the parts to the
  table give its messages. When every sender's messages are `resize N` and agree, the table takes the size as BT5b5's
  `s` form does, the `s` boxes go and the parts are cut from their boxes; a box left with no part and an empty outlet
  part goes, and the load-only boxes that fed only it go after it (`[$0]`, `pack`). The load-only set takes `pack`
  (`pack_float` / `pack_list`, `src/x_connective.c` ~805-826: a message in the left inlet sends the list, the others
  store) and a box whose class is a number (`[$0]` as the loader writes it, `[1001]`: a `[float]` of that value).
- **Stays refused** (unit test `a_semicolon_resize_that_is_no_load_time_size_keeps_its_refusal`): a `;` resize a host
  receive can fire after load, a `;` part with another garray method beside a load-time resize, two load-time resizes
  that disagree (which comes last is not known to the fold), a box whose part goes to the table for one load message and
  elsewhere for another, or a message box that may name the table and gets no message at load. The resize is ordered
  against the table's other load-time readers and writers by BT5b25 (timbrestamp1 resizes before its fill).
- **Measured.** Unit tests `unit/loadfix_tests.rs` (`a_load_time_semicolon_resize_is_the_tables_size`: the literal, the
  `[$0] -> pack` dollar and timbrestamp1's fill-and-read shapes build the IR of the copy with the size written in;
  `a_semicolon_resize_beside_a_part_to_a_receive_keeps_that_part`; both fail on the base). Suite rows
  `tests/cases/tsresize.mk` (hand-written, each refused by the base in both pd modes with the second-writer text): the
  literal and dollar resizes with an `array size` print, the dollar resize to 256 before an `until` -> `tabwrite` ramp
  read by a `tabreceive~` at `block~ 256`, and a box whose second part goes to a `receive`; each exact and line-exact
  in both pd modes.
- **timbrestamp1** (`harness/blockers.py --queue`, both pd modes): compiles, `queue: OK`. Rendered against libpd
  (`harness/plibpd.py`, `adc~` fed on both sides): 148.00 dB in libpd mode, 122.12 dB in pdlang mode (`fft-float`),
  its trace line-exact (the numbers of the literal-name variant without the `;` part, which kept the table at 4096
  points: a `tabreceive~` reads one block either way).

*BT5b25 (a folded resize runs before the table's other load-time uses).* libpd and pdlang mode; hvcc mode is unchanged.
BT5b24 sized a table from its load-time `resize` whatever came before it at load, so a load-time `tabwrite` past the new
size or an `array size` before the resize saw the new size where Pd's saw the old one (built and wrong).
- **Pd's rule.** `resize N` resizes the array when the message arrives (`garray_resize_long`, `src/g_array.c:1327` at
  f009fd8d); a `trigger` sends right to left (`trigger_list`, `src/x_connective.c` ~1040-1060) and each message runs
  depth first before the next, so a use of the table on an outlet right of the resize's sees the old size and contents.
- **The rule** (`unit/loadfix.rs` `fold_resizes`, `accessors`, `access_sinks`, `load_trace`): a use of the table is a
  control object (no `s` / `r`, no signal object) with the name as an argument (`expr`: a `NAME[` in one), or a message
  box whose outlet part holds the name (`[read f.wav NAME(` into `soundfiler`). Load time reaches a use at an inlet of
  a load-only use, at an inlet a load-only box feeds of a box that is not load-only and uses the table or reaches a use
  (an `until` of a fill loop, a `tabwrite`), or at a load-only `s` / `;` box one of whose receives does. The static
  loadbang schedule is run once with the table's senders and these inlets as sinks; its one trace across the sinks must
  have every message to a sender before the first message to a use, else the table stays unfolded (the build then
  refuses the second writer as before the fold). A sender that itself reaches a use (a `;` part to a receive that
  writes the table) keeps it unfolded too: the order of its own parts is not in the trace. A use only run time reaches
  (a host receive, a clock, DSP) comes after load. A message into an inlet that only stores (`STORE_INLETS`: the inlets
  after the first of `int`, `float`, `pack`, the binops, `tabwrite`, `array get|set|...`, Pd's `floatinlet_new` /
  `symbolinlet_new`, and `until`'s stop inlet) is no use: timbrestamp1 sends `[0(` into its fill's `[int]` right inlet
  before the resize. A load-time message into a `delay` or `metro` that writes the table later counts as a use
  (conservative: the table stays unfolded and refused).
- **Measured.** Unit tests `unit/loadfix_tests.rs`: `a_load_time_use_of_the_table_before_its_resize_keeps_it_unfolded`
  (a `tabwrite` before the resize, an `array size` before a `;` resize and before an `[s NAME]` one; fails on the
  base) and `a_resize_before_every_load_time_use_is_the_tables_size` (those shapes with the resize first, two resizes
  in one box, a store into `tabwrite`'s index inlet before the resize, timbrestamp1's resize-then-fill order). Suite
  rows `tests/cases/rsorder.mk` (hand-written, both pd modes): the resize first through a `;` part (then two
  `tabwrite`, one past the new size, `array size`, `array get`) and through `[s NAME]`, exact and line-exact; the
  `tabwrite`-first, `array size`-before-`;`-resize and `array size`-before-`s`-resize shapes `refused` (each built by
  the base, its trace not Pd's). irdiff in libpd and pdlang mode over every row: those three patches are the only
  differing rows; hvcc mode identical. timbrestamp1 keeps 148.00 dB (libpd mode) and 122.12 dB (pdlang mode), its
  trace line-exact.

*BT5b26 (`osc~` and `phasor~` at the canvas's rate in a reblocked canvas with an overlap above 1).* Lifted in libpd and
pdlang mode; hvcc mode unchanged (it never reads `block~`).
- **Pd's rule** (source at f009fd8d). A canvas with an overlap `O` runs at `srate = parent_srate * realoverlap`
  (`src/d_ugen.c` 1143; the overlap is a power of two, `block_set` 193-197), its signals' `s_sr`. `phasor_dsp` takes
  `x_conv = 1./s_sr` and `osc_dsp` `x_conv = COSTABLESIZE/s_sr` (`src/d_osc.c` 116, 254), so the step per sample is `1 / O`
  of the root's at the same frequency. `osc~` rounds its phase at the end of each perform (`src/d_osc.h` 121-125): once a
  block of the canvas, `N` samples. `samplerate~` is not a rate user here: `canvas_getsr` scales the rate by a canvas's
  resampling only, not its overlap (`src/d_ugen.c` 222-240), so it reports the patch's rate in such a canvas.
- **What is built.** `region::check` no longer refuses the two classes; `region::rate_factor` is the overlap of the region
  holding a node (1 elsewhere). A constant pd-mode `osc~` / `phasor~` takes its init-time step from `sr * O`
  (`build.rs` `bgm_osc_steps`, value `osc_canvas_sr`), and pdlang mode's 1-word rule (K6, `pd_osc_1word_exact`) is checked
  at `max_sr * O`. A signal-frequency one (through the canvas's `inlet~`) multiplies its per-sample scale by `1 / O` in the
  region's run (`region::emit`, `reg.oscN_conv`): Pd's `(float)(1 / (sr * O))` is exactly the root's scale times `1 / O`
  (a power of two), and the ctx keeps one scale per mode, so the region scales it where it reads it. An exact pd `osc~` of
  the canvas starts each run with its block count at `64 - N` (`reg.osc.cnt`), so the kernel's rounding after its 64th
  counted sample falls after the run's `N`th, as Pd's; without that a signal-frequency `osc~` whose step has bits below
  2^-32 cycles was 1 ulp off (`pov_oscsig_256_4`, `1024_4` before the count).
- **Measured.** `tests/cases/overlap.mk` (`make -C tests validate check ROWS='pov_*'`, both pd modes, exact vs libpd): a
  constant `osc~` at `block~ 256 2` (50 Hz), `256 4` (440), `512 2` (1000), `512 4` (100), `1024 2` (1000), `1024 4` (30),
  a constant `phasor~` at `256 4`, `512 2`, `1024 4`, a signal-frequency `osc~` at `256 4` (20 to 120 Hz), `512 2`, `1024 4`
  and `phasor~` at `256 2`, `512 4`, `1024 2`; the base refuses each of them. In pdlang mode `pov_osc_512_2` and
  `pov_osc_1024_2` (1000 Hz at overlap 2, at or above `2 * max_sr / 512`) run the 1-word kernel, every other `osc~` row the
  exact one: all exact. `pov_sr_256_4` (`samplerate~` in a `256 4` canvas) is exact and line-exact, as on the base. Unit
  tests: `unit/region_tests.rs` `an_oscillator_in_an_overlapped_region_steps_at_the_canvas_rate` (the scale, the run's
  count; at overlap 1 the count only), `unit/monoblur_tests.rs` `a_live_osc_beside_cos_lowers_at_an_overlap_above_1`.
- **Stays refused.** A float or message into an `osc~` / `phasor~` of a reblocked canvas, at any overlap ("a float or
  message into `osc~` (node K) inside the reblocked canvas is not built").
- **Overlap 1.** The rounding once a canvas block holds at overlap 1 too (`block~ N`, N above 64): `Body::new` collects
  the region's exact `osc~` slots at every overlap (the `1 / O` scale only above 1), so each run starts the block count
  at `64 - N` and the phase rounds after the run's `N`th sample, not after every 64. Before, a signal-frequency `osc~`
  whose step had low bits was 1 ulp off Pd (a `block~ 256` copy of `pov_oscsig_256_4`: 15204 samples differed, max
  1.49e-08). A constant step of at least `sr / 2^15` Hz is an f32 of at least 2^28 in 2^-43-cycle units, a multiple of
  2^5, so 64 of them carry no bits below 2^-32 and either rounding renders the same there; a lower one (`osc~ 1.1`)
  differed. Rows (`tests/cases/overlap.mk`, exact vs libpd in both pd modes, each failing on the base):
  `pov_oscsig_128_1`, `pov_oscsig_256_1`, `pov_oscsig_1024_1` (20 to 120 Hz through the `inlet~`), `pov_osclow_256_1`
  (`osc~ 1.1`). Unit test: `unit/region_tests.rs` `an_exact_osc_in_a_region_of_overlap_1_rounds_once_a_canvas_block`
  (`block~ 128` and `256` against Pd's perform loop written out). irdiff `--all` vs the base: hvcc mode identical;
  outside the new rows libpd mode moves only `p280d_innerosc` (`osc~ 330` in a `block~ 512`, still exact), pdlang mode
  none (that `osc~` runs the 1-word kernel there, which has no rounding). `phasor~` needs nothing: `phasor_perform` keeps its
  double phase on the 2^-32-cycle grid at every sample and strips the integer part at the block's end without rounding
  (`src/d_osc.c` 87-112).
- **Below one tick.** A canvas of `block~ N`, N below 64, lowers as a plain sub-patch (BT5b4d), and Pd performs it
  `64 / N` times a tick, so its exact `osc~` rounds after every `N` samples. build.rs lists each such slot (an exact pd
  `osc~`, not a 1-word one, in a canvas `region::sub_tick_of_canvas` names) with its `N` in module named metadata
  (`kernels::PD_OSC_SUB_MD`, added only when one exists); `kernels::pd_osc_period` reads it, and `pd_osc_step` counts
  the slot's samples in word 3 and rounds after the `N`th, in every loop: the slot leaves the tick-run deferral
  (`eval::pd_osc_runs` is false for it, so `emit_tick_run_end` neither sets its count nor rounds it), as an `N`-sample
  period falls inside a tick run. The state layout is unchanged. Before, such an `osc~` rounded every 64 samples (the
  rows below on the base: `psub_osc8` 25502 samples differ, max 1.49e-08; `psub_osc16c` 89800, max 3.13e-07; both pd
  modes). Rows (`tests/cases/subtick.mk`, `exact` + `trace` vs libpd in both pd modes, each failing `exact` on the
  base but the control): `psub_osc1`, `psub_osc8`, `psub_osc32` (20 to 120 Hz through the `inlet~` at `block~ 1`,
  `8`, `32`), `psub_osc16c` (`osc~ 1.1` at `block~ 16`), `psub_oscmsg4` (a metro-driven frequency and a phase message
  at `block~ 4`, the queue route), `psub_osc64` (the `block~ 64` control, exact on the base too). Unit test:
  `unit/subtick_tests.rs` `an_exact_osc_below_one_tick_rounds_once_a_canvas_block` (`osc~ 1.1` at N = 1 .. 32 and
  the `block~ 64` control against Pd's perform loop written out, in one call and in 37-frame host blocks).

*Per-sample filters in a reblocked canvas.* Lifted in libpd and pdlang mode; hvcc mode is unchanged. The region set
(`region_signal_ok`) takes `REGION_FILTERS` (`unit/region.rs`): `lop~`, `hip~`, `bp~`, `vcf~`, `slop~`, `rpole~`, `rzero~`,
`rzero_rev~`, `cpole~`, `czero~`, `czero_rev~`, `biquad~` and `samphold~`. Pd's perform routine of each is one loop over the
canvas's block length `n` with its state in the object (`src/d_filter.c` 52-81, 170-222, 325-351, 410-435, 523-543, 599-618,
672-690, 744-762, 824-854, 917-944, 1007-1036, 1106-1155; `sigvcf_perform`, `src/d_osc.h` 131-192): nothing reads `n` but the
loop count, so the region's inner loop runs each through `eval_node` as at the root, `N` samples a run, the state in its
filter slot carried across runs. Two things depend on the canvas:
- **The block-end flush.** `lop~`, `hip~`, `bp~`, `vcf~`, `slop~`, `rpole~` and `cpole~` flush a `PD_BIGORSMALL` state to 0
  after the block's last sample (`biquad~` flushes per sample; `samphold~`, `rzero~`, `rzero_rev~`, `czero~`, `czero_rev~` have
  no flush). The pd kernels count 64 samples for it, so the region's run sets each such slot's block count to `64 - N` at its
  start (`Body::filt_slots`, `filt_count_word`, as `Body::osc_slots` does for `osc~`'s rounding): the flush falls after the
  run's `N`th sample. The state layout is unchanged.
- **The rate.** `lop~`, `hip~`, `bp~`, `vcf~` and `slop~` take a coefficient from `sp[0]->s_sr` at DSP time (`siglop_dsp`,
  `sighip_dsp`, `sigbp_dsp`, `slop_tilde_dsp` in `src/d_filter.c`, `sigvcf_dsp` in `src/d_osc.c` 330-336): at overlap 1 the
  patch's rate, which their lowering takes; at overlap `O > 1` Pd runs the canvas at `O` times it (`src/d_ugen.c` 1143), which
  is not built for them: refused by name (`REGION_RATE_FILTERS`, "`lop~` (node N) inside a `block~` canvas of overlap 2 is not
  built"). The other eight take no rate and lower at every overlap.

Still refused, by the region's existing text ("a float or message into `lop~` ... inside the reblocked canvas"): a run-time
float or method (`clear`, `set`, `ft1`, a `bp~` / `vcf~` q) into a filter of the region. Pd reads `lop~`'s scalar cutoff at the
canvas's next run (`siglop_perf_scalar`) and `hip~` / `bp~`'s `ft1` coefficient is read there too, so it would be exact if the
region's run read the queue's coefficient cells (`lop_coef_key`, which the root and the cut-tick loops seed in `abi.rs`, the
region's `seed_ctl` does not), and the filter's method carriers. Rows (`tests/cases/regfilt.mk`, `exact` + `trace` vs libpd in
both pd modes, every one refused by the base): `regfilt_lop128` (noise into `lop~ 500` at `block~ 128`), `regfilt_hip256`,
`regfilt_series` (`lop~ -> hip~` beside an `osc~` at `block~ 256`), `regfilt_flush` (a pulse into `lop~` and `rpole~ 0.5` at
`block~ 512`: 620 output samples below 1e-18 between the pulses, where the flush point shows), `regfilt_bp128`,
`regfilt_vcf256` (an `osc~`-swept centre, both outlets), `regfilt_slop128`, `regfilt_rpole256` (`rpole~ -> rzero~ ->
rzero_rev~`), `regfilt_cpole128` (`cpole~ -> czero~ -> czero_rev~`, both outlets), `regfilt_biquad256`,
`regfilt_samphold128` (on a `phasor~`), `regfilt_overlap2` (`rpole~`, `biquad~`, `samphold~` at `block~ 256 2`). Unit
tests: `unit/regionfilt_tests.rs` (each class lowers; the rate classes refused at overlap 2, the others lowered; `rpole~ 1`
summing 1e-30 at `block~ 256` climbs to 256e-30 between flushes, once every 256 samples; a float into a region `lop~` keeps
its refusal).

**BT6 (~100 calls): ticks for hosts that do not call in multiples of 64, and the pdlang-mode message rule. Built.** The
staging of 2.3 (`lower/unit.rs` `Stage`, `emit_tick_loop`; unit tests `lower/unit/hostblock_tests.rs`); pdlang-mode host
messages in a unit patch deliver at the tick start (decision Q1). `pdlang_block_quantum()` is not built: no host needs it, a
unit patch takes any `n`. Rows: `tests/cases/hostblock.mk`, every `blockunit.mk` row without host events and a region, an
overlap, a C-external, an `adc~` and a host-event row, at host blocks of 37, 32 and 480 frames in both pd modes. Codegen step.

Order: BT0 first or alongside BT1 (no shared file except `switch.rs` / `classes.rs`); BT1 -> BT2 -> BT3 (close the five FFT rows,
G6); BT4 needs BT1 only; BT5 needs BT3 and BT4; BT6 needs BT1 and is needed before any unit patch runs on a host with a block size
other than a multiple of 64 (OWL's block size for a pdlang-built patch was not measured here, U2).

**Is the FFT cluster worth the seam?** Go, staged, with a limit. Costs: BT1 is the one expensive step (a refactor of the
tick driver whose safety net is the 0-row irdiff); BT2 + BT3 close 5 rows of the forms table (G6) and unlock no recorded library
patch (0 of the 127 ELSE boxes are at the default block except 4 in help files; OWL and FascinationMachine have none). The
reblocked canvas (BT4, BT5) is what the 13 recorded boxes sit in, and even then each ELSE abstraction needs `lrshift~`, `expr~`,
`bang~` or other classes that are not lowered (section 1). The alternatives are worse: a special-cased `fft~` with its own
buffers duplicates the tap mechanism BT4 needs; refusing FFT forever contradicts C5. Recommendation: schedule BT0, BT1, BT2, BT3;
hold BT4 and later until the Planner decides how much of ELSE's phase-vocoder family G6 should cover.

## 7. Questions, unknowns and defects found

- **Q1 (for the operator, via the Planner).** In pdlang mode a patch with an FFT unit (or any block unit) delivers host messages at
  the tick start, not at their own sample (2.3): the K4 sample-accurate rule cannot hold across segments. The alternative is to
  refuse every host message in a patch with a unit (not recommended) or to keep K4 and give up zero latency. Default adopted
  in this design: tick-start delivery, listed as a pdlang-mode deviation.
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

## 8. Control-side units: `print~`, `bang~`, `vsnapshot~` (spike; G6, DEL5)

Status: design and measurement only; no compiler file changed. Three vanilla classes act on the control side at a tick
(`print~` posts the tick's samples, `bang~` bangs once per tick, `vsnapshot~` reads a stored block at a message's offset).
pdlang files are at project main `741a8631`; Pd files are cited as `src/<file>.c` of Pd 0.56-5 (`f009fd8d`,
`sh harness/pd_src.sh`), every cited line opened. Measured against libpd (`plibpd.py --mode libpd`, 48 kHz, 94 host blocks
of 512, plus `pd_io_driver` runs at host blocks 512 / 64 / 37 / 480 for host messages), 24 probes; the probes, specs, traces,
the scripts and the commands are in the spike's evidence directory (`probes/`, `traces/`, `hostrun/`, `scripts/`,
`commands.txt`; `census3.out`). pdlang refuses all 24 rows today (`plibpd-libpd.log`: the three classes' refusal texts of
`harness/forms/vanilla-0.56-5.tsv` lines 187, 233, 234, and "patch has no dac~ node" for a probe with no `dac~`), so every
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
- **The host hook** (operator decision E1). The existing hook `pdlang_host_print(ctx, label, ts, atoms, n)` is formatted by
  the host as `label: atoms`, with `%g` for a float (`harness/pdlang_param_shim.c`): no label-less row and no `%.4g` with two
  spaces. A line-exact trace needs `print~`'s nine lines, so there is one new host-defined import, **`void
  pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s)`**, declared on first use like `pdlang_host_print` (a
  patch without `print~` gains no import and no host breaks) and never prefixed (STATE-ABI hooks rule). The module builds the
  nine lines in its own text buffer (K8: no allocation) and the host only emits them; the harness shims print each line as
  `[@ <ms>] <line>`. The printf-like fallback (the host formats a float array) is not used.
  - **In-module formatter, measured.** The compiler emitted no text formatter before: the control `print` path
    (`print_call_args`) hands the host atoms and the host formats them (`%g`, above), so a `%.4g` kernel in IR is new code.
    `lower/fmt_g.rs` builds it (`fmt_g4_fn`, called by the `print~` kernel): an internal `i32 (ptr dst, float v)` that writes glibc's
    `snprintf("%.4g", (double)v)` text, no NUL, at most 10 bytes. Exact integer arithmetic only (a 160-bit big number in five
    32-bit limbs, 14 shift-subtract steps, round half to even on the exact binary value), no `double`, no libc / libm, no
    division wider than 32 bits, no allocation; its one constant is the 56-byte table of `5^0 .. 5^13`. Measured (cycle 259):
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
  `harness/pdlang_param_shim.c` and the other hosts' shims; the probes `p260a_one` ..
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

Host messages in pdlang mode (operator decision K4: sample-accurate): `bang~` and `print~` need nothing (`print~`'s armed
count is read at the tick's last sample, so a bang at sample `m` of tick `k` prints at tick `k`'s end; libpd delivers the same
host bang at a boundary its host block decides, so the print can fall in the same tick (host block 512, `pk_host`) or a tick
later (host block 37), the K4 effect `docs/DESIGN-compat.md` already lists for every host message). `vsnapshot~` is the one
object whose output depends on the message's sample: E2.

### 8.4 Relation to `QStmt::ExtCall` (`docs/DESIGN-externals.md` 1.2, 2.6, 2.7)

Two designs, one shared primitive. The primitive is **a perform-time clock queued at `A` in Pd's DSP order**:
`pd_queue_now` called from a per-sample kernel slot in `pd_sigctl_order` (`build_pd_tabpdone_kernel`), which section 2.7 of
the externals design names for `clock_delay(c, 0)` from `perform` (`peakamp~`, DE7), plus the rule that a node with no signal
edge is still instantiated and ordered (2.5). CT1 builds exactly that and nothing else. What CT1 does **not** share: `QStmt::ExtCall`,
the callback table and the shim, which belong to a method called from the queue and an outlet that re-enters it; `bang~`'s
body is the existing propagation of a bang. So the control seam of DEL8 (DE5) is unaffected by CT1-CT3, and the first DEL8
compiler task (DE3, the signal seam) reuses nothing of them; DE7 (clocks) shrinks, because the slot, the clock-at-`A` call and
the signal-less ordering already exist and are tested. Nothing in this section depends on the externals design being built.

### 8.5 Build plan

Sizes are the spike's estimate (tool calls), none measured; the precedent for CT1's file count is the `tabplay~` done-bang
(14 files, 891 changed lines, 355 of them tests). Each task: one topic, at most five Definition-of-Done items, the probes (at
least 8 per `p<digits>` prefix, the measured ones of 8.2 are the starting set; a probe with no signal path to a sink also
needs the `[r pin]` and `[*~ 0]` carrier of `AGENTS.md` section 6, and a `dac~`), owned files. Every task runs
`python3 harness/check_layers.py`, `gate worker`, the probes as rows of the `tests` leg in both pd modes
(`tests/cases/vanobj.mk`, the patches in `tests/patches/vanobj/`), `plibpd-gate`, `fmpd-gate` (queue cells
are added) and an irdiff of the default rows in hvcc mode, **0 differing rows** (a patch without these classes emits today's
IR; hvcc mode lowers none of the three differently).

Order: **CT1, CT2, CT3**, one cycle each. CT2 does not need CT1's code, but both edit `queue.rs`, `build_queue.rs`, `qsim.rs`,
`classes.rs` and `desugar.rs`, so they do not run in parallel. CT3 needs decision E1 and CT2's stage kernel.

**CT1 (~80 calls): `bang~`, the cheapest first build.** Pd rule `d_misc.c:97-133`, `m_sched.c:365-390`. Owned: the control and
codegen files of 8.2 "Files", `docs/STATE-ABI.md` (one queue node per `bang~`), `docs/STATUS.md`, `docs/OBJECTS.md`
(regenerated), `harness/forms/vanilla-0.56-5.tsv` (row 234), `harness/testdata/ctlunit-<n>/probes/`, `ci/run.sh`, a new test file
`crates/pdlang-codegen/src/lower/bang_tilde_tests.rs`. DoD: (1) `bang~` lowered in libpd and pdlang mode on the run-time queue,
hvcc mode keeps its lowering unchanged; (2) every probe inf dB / silent with a line-exact trace in both pd modes at host blocks
64, 512, 37; (3) the kernel's order against `env~`, `threshold~` and a second `bang~` in one tick is Pd's; (4) a `bang~` in a
patch with a block unit, in a reblocked canvas or beside a `; pd dsp` message is refused by a text naming it; (5) `gate worker`,
the form row and `STATUS.md` moved, irdiff hvcc 0 rows. Probes (`p<n>`): `a_first` (751 bangs), `b_loadbang`, `c_snaptab` (the
sixth bang: snapshot~ and tabwrite~), `d_two` (b2 before b1), `e_envorder` (bang~ and `env~` created in both orders),
`f_throrder` (with `threshold~`), `g_del` (bang~ into `del 0` and `del 1`), `h_hostblock` (the same patch at host blocks 37 / 480),
`i_unit` (refused with an `rfft~`), `j_block` (refused in `block~ 256`).

**CT2 (~130 calls): `vsnapshot~`.** Pd rule `d_ctl.c:510-594`, `m_sched.c:147-159`. Owned: the control and codegen files of its
"Files" list, `docs/DESIGN-compat.md` (the pdlang-mode host-index row, if E2 is answered "formula"), `docs/STATE-ABI.md` (128
queue cells per `vsnapshot~`), `STATUS.md`, `OBJECTS.md`, `vanilla-0.56-5.tsv` (row 187), probes, `ci/run.sh`. DoD: (1) a `bang`
into `vsnapshot~` (inlet 0 signal, outlet a float) lowered on the queue in both pd modes, the timed path refused by name;
(2) `check_vsnap_rule`-style unit test: the `QE` against Pd's arithmetic over the 1003-line `metro 1` set at 48 kHz and a 44.1 kHz
set (binary32 `sr / 1000` is inexact there), 0 mismatches; (3) every probe inf dB with a line-exact trace in both pd modes,
including host bangs at host blocks 512 / 64 / 37 / 480; (4) the three refusals named (block unit, reblocked canvas, a message
other than a bang that is not a float); (5) `gate worker`, irdiff hvcc 0 rows, `fmpd-gate`. Probes: `a_load` (0), `b_metro` (1 ms),
`c_del` (10.2 / 10.5 / 11.9 ms), `d_two`, `e_vs_snap`, `f_host` (block-start host bangs), `g_dspoff_refused`, `h_float_scalar`
(a float into the signal inlet), `i_44k` (44.1 kHz), `j_hostoffset` (host bangs at 1061 / 1100 / 2112 / 3172, host blocks 37 / 480).

**CT3 (~110 calls): `print~`. Done:** built as 8.2 describes, with the string hook `pdlang_host_print_str` (E1 answered yes). Pd rule `d_misc.c:11-85`. Owned: as `print~`'s "Files" list, `docs/STATE-ABI.md` (the new
hook, the count cell, the 64-word stage), `docs/USER-GUIDE.md` (a host that links a patch with `print~`), `STATUS.md`,
`OBJECTS.md`, `vanilla-0.56-5.tsv` (row 233), probes, `ci/run.sh`. DoD: (1) `print~` (bang, float, named, unnamed) lowered in both pd
modes, hvcc mode keeps the refusal; (2) the shim and `examples/` define the hook and format `name:` plus rows of 8 `%.4g` with two
spaces; every probe's trace line-exact vs libpd in both pd modes; (3) the kernel posts after the control lines of its tick and in
Pd's order across `print~`s; (4) a patch without `print~` links with no new symbol (`nm` over the default rows' objects); (5) `gate
worker`, irdiff hvcc 0 rows. Probes: the eleven `p246p*` rows of 8.2 (`a_one`, `b_twosame`, `c_twotick`, `d_float3`, `e_unnamed`,
`f_silent`, `g_order`, `h_next`, `i_dsporder`, `j_rearm`, `k_host`).

**Not scheduled: CT4, the kernels across a cut.** Only a patch with a block unit and one of these classes needs it; the sole
recorded one (`pvoc.live~`) also needs BT4, BT5 and `expr~`. Revisit with BT5.

What stays refused, and why: multichannel `print~`; all three in a block-unit patch, a reblocked canvas or a `switch~` canvas. Value: `bang~` 17 boxes in 11 ELSE files (3
abstractions, which also need `block~` / FFT: `bang~` alone lowers none), `vsnapshot~` 7 boxes in 3 tutorial files, OWL and
FascinationMachine none of the three (`census3.out`). The three close three DEL5 rows; CT1 is the cheap one and the pathfinder for DE7.

### 8.6 Decisions and unknowns

- **E1 (operator, via the Curator).** A host hook for `print~` (8.2): a new host-defined import, or refuse by design.
  Answered: the import, as a string hook (`pdlang_host_print_str`), the module formatting the text. Built (CT3).
- **E2 (operator).** `vsnapshot~` for a host message in pdlang mode: the index of the message's own sample (K4's rule applied to
  Pd's formula, one code path, a deviation row) or index 0 (libpd's value, not sample-accurate). Recommendation: the formula.
- **U7.** All measurements are 48 kHz; `x_sampspermsec` is binary32 (`d_ctl.c:559`), inexact at 44.1 kHz, so CT2's 44.1 kHz set
  is the check. **Unrun:** 44.1 and 32 kHz; `print~` / `vsnapshot~` / `bang~` in `switch~` and reblocked canvases (only `bang~` in
  `block~ 256` ran); `vsnapshot~` after a block-size change (`x_gotone` reset, `d_ctl.c:550-558`); multichannel `print~`; a
  `print~` creation argument other than a symbol or 0 beyond libpd's refusal to create it.
- **U8.** `QP_A` at dispatch time equals Pd's `x_time` by the comment of `q_pd_now` (`queue_init.rs:681-683`); CT2's first step
  proves it with the 1003-line set before any other code.
