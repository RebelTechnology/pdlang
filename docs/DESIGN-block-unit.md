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
   of 2.1 across segments. The resolver computes the tap set from the `Signal` trees' node keys (memo keys are node
   indices).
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

**What the cut keeps and what it refuses.** A cut tick runs every delay read in segment 0 and every write in the last
segment, so every read of a patch with a unit sees the previous ticks only. That equals Pd's read exactly when the read reaches
no further forward than the last tick: a reader sorted first (lag `>= 64`) and any delay of at least a tick (the reader's
samples were all written before this tick starts). The only pair the cut changes is a `delread~` that Pd sorts after its
`delwrite~` with a lag below a tick, and `bgm_units` refuses it before the plan is built (`lower/delay/unit_pairs.rs`), in
`-fcompat=libpd` and `-fcompat=pdlang`, naming the `delread~` and `delwrite~` nodes, the delay and the first unit
(`delread~ (node 0) reads delwrite~ (node 3) in the same tick: Pd runs the writer first, and the delay of 1 ms is 8 samples
at 8000 Hz, below one tick (64 samples); the block unit ... (node 2) cuts the tick ...`). The lag in samples grows with the
sample rate, which `pdlang_init` gives at run time, so the pair is judged at 8000 Hz, the lowest rate a delay is judged at
(`UNIT_PAIR_SR_FLOOR_HZ`): a delay of 8 ms or more is a tick at every rate. A `delwrite~` line shorter than a tick clamps the
lag below a tick (`c_n - 64`), so it is refused too. Legal, built and bit-equal to the same patch without the unit: a reader
Pd sorts before its writer at any delay (so a feedback loop through `delwrite~ d 100` / `delread~ d 2.6666667`, 128 samples,
as in `unit_inside_a_delay_feedback_renders_the_same`), and a reader after its writer with a delay of at least a tick. A
reader the graph never reaches is not checked. Because the cut puts all reads in the first segment and all writes in the
last, no pair shares a segment: a patch with a unit has no pair the cut leaves whole, and the rule above is the whole
condition. The tests are `lower/delay/unit_pairs_tests.rs`.

### 2.3 Whole ticks, the host call and the K7 split

A unit sees the whole tick: the 64 input samples of tick `t` are all needed before any output sample of tick `t` exists, so a
zero-latency unit forces the tick to run as segments A, unit, B. What that means for the two places pdlang splits a tick:

- **Host call sizes.** `pdlang_process(ctx, out, n)` takes `n` per call (`docs/STATE-ABI.md:15`; the pd-mode probes are driven with host blocks of
  37, 64 and 480, `docs/DESIGN-pd-ticks.md` section 1), and a segmented tick cannot
  be split by a call boundary without latency. Rule: a patch with a unit processes ticks; a call with `n % 64 == 0` and the
  tick phase 0 gives Pd's own output with no added latency (the harness hosts, `harness/plibpd.py`, call 512 frames). Any other
  `n` needs a staging queue in the ctx (input and output FIFO of up to 63 frames per channel): the host sees the latency a
  buffering libpd host has (`harness/pd_render_driver.c`'s `--host-block` emulation computes the whole ticks still needed). The
  first build task requires `n % 64 == 0`; the staging is its own task (section 6, BT6).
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

What the region task refuses by name, each mirroring a Pd rule: `N` not a multiple of 64 with an `inlet~` or `outlet~`
(`src/d_ugen.c:1217-1246`: "invalid reblocking ... canvas was not scheduled"); `N < 64`; an overlap not a power of two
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
  the loop's tick edge breaks the cycle. A `delread~` Pd sorts after its `delwrite~` with a delay below a tick is refused by
  name (2.2, `lower/delay/unit_pairs.rs`). A same-tick `r~` read whose writer Pd sorts earlier cannot sit across a segment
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

**The leg.** `vanobj-pd` (`ci/run.sh:1675-1850`, probe dirs in `VANOBJ_PD_PROBES` `:1802`) requires every probe inf dB vs libpd
with a line-exact trace, at least 8 probes per prefix (`:1827`), in both pd modes. The libpd-mode double kernel meets that
today, the pdlang-mode float kernel cannot. So the first FFT task adds a sibling leg `blockunit-pd` (same runner,
`harness/plibpd.py`, own probe dirs `harness/testdata/blockunit-<n>/probes/`) with the bar **>= 120 dB and a line-exact trace**
in both modes, the libpd-mode rows expected at inf; a baseline file keeps each row's measured value. Probe prefixes must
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
  The only exported symbol that may appear is `pdlang_block_quantum` (BT6, only for a patch with a unit).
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
  `lower/resolve.rs` / `delay.rs` (class tables): they can run in a cycle with no other codegen step; **BT6** touches
  `driver/header.rs` and `STATE-ABI.md` (the `pdlang_block_quantum` entry and the staging slots) and is a codegen step.

## 6. Build tasks

Sizes are the spike's estimate (tool calls): none is measured. Each task: one topic, a Definition of Done of at most five
items, probes named, the Pd rule it implements. Every task runs `python3 harness/check_layers.py`, `gate worker`, and, as a
codegen step, `tabsig-pd`, `vanobj-pd` and `plibpd-gate` (PLAN.md "Ctx blocks").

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
  (a call with another `n` writes nothing; BT6 lifts it); (4) `check_layers.py` exit 0; (5) `gate worker` plus the full gate's `tabsig-pd`,
  `vanobj-pd`, `plibpd-gate` unchanged.
- Irdiff plan in one line: three runs of `irdiff_mode.sh`, one per mode, expected 0 differing rows because no default row holds a
  unit and the new `SampleGraph` fields are empty; any differing row is a refactor error, fixed before anything else.

**BT2 (~120 calls): `fft~` and `ifft~` at the 64-point tick.** Classes `fft~`, `ifft~` (`src/d_fft.c:102-141`, `:84-99`; `fft~` =
`mayer_fft`, `ifft~` = `mayer_ifft`, unnormalised; the in-place copy cases `:122-141` are the same result). Generic radix-2
emitter, double (libpd mode) and float (pdlang mode); the signal inlets' scalar form (a float into inlet 0 is a constant signal,
`CLASS_MAINSIGNALIN`, `:158`) is the existing machinery. Owned: `lower/unit/fft.rs`, `lower/resolve.rs` (class table), `delay.rs`
(`pd_order_src`), `harness/forms/vanilla-0.56-5.tsv` (rows 196, 197), `docs/STATUS.md`, `docs/OBJECTS.md` (regenerated),
`docs/DESIGN-compat.md` (the float-kernel row), `ci/run.sh` (the `blockunit-pd` leg), `harness/testdata/blockunit-<n>/probes/`,
`harness/baselines/blockunit-pd-<mode>.txt`. Probes (>= 8, prefix `p<n>`): fft of an `osc~` at 64; fft -> ifft round trip (gain
1/64); fft with a signal in the imaginary inlet; ifft of `phasor~` / `osc~` spectra; fft of a `hann`-windowed sine (a `cos~` of a
`phasor~`); fft feeding both `dac~` channels (re, im); a fan-out (the same `osc~` into the unit and `dac~`, the tap); two `fft~`
in series (levels 0, 1); the unit behind a `delwrite~` / `delread~` loop of 128 samples; a refused cycle (negative); a refused
`fft~` in a `switch~` canvas (negative). DoD: (1) both classes lowered in libpd and pdlang mode, hvcc mode keeps the refusal;
(2) every probe >= 120 dB (libpd mode expected inf) and line-exact in both modes; (3) rows 196-197 moved, `OBJECTS.md`
regenerated, `forms-gate` and `vanilla-inv` pass; (4) kernel SNR test in the unit tests at 64, 128, 1024 (the spike's numbers:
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
all five classes becomes a message-fed `sig~` in `insert_binop_vars`. Measured on `blockunit-pd` (13 `p244` rows and
`p243m_floatleft`): pdlang mode 137.26 .. 147.97 dB (`p244g_frampsilent` inf); libpd mode 2 rows inf (`p244a_rfftosc`,
`p244g_frampsilent`), the rows with a transform 176.94 .. 324.68 dB (an ulp where a result cancels: the radix-2 kernel is not
Ooura's `rdft`), and the three rows through `framp~`'s amplitude outlet 144.78 .. 147.03 dB: libpd.a's `-ffast-math` `sigsqrt_perform`
is vectorised with `rsqrtps` and a Newton step, one binary32 ulp from the IEEE square root, on 808 of 48128 samples of `p244m`
(`framp~` alone). All 14 rows have line-exact traces in both modes.

**BT4 (~150 calls): the reblocked canvas.** Static `block~ N [overlap]` / `switch~ N [overlap]` regions (`N` a multiple of 64,
`>= 64 * overlap`, no resampling, no offset, no run-time `set`; a load-time constant `set N O` folds in). Rule: `src/d_ugen.c:1113-1162`,
`:1217-1246`, `:1259-1280`, `:1333-1334`, `src/g_io.c:198-309`, `:457-666`. Codegen step (rings): `abi.rs`, `rt.rs`, `build.rs`, `eval.rs`,
`unit/region.rs`, `STATE-ABI.md`. Probes (>= 8, `blockunit-pd`): the `platency` rows (`block~ 256`, `block~ 1024 4`, `block~ 128`,
`switch~ 256`) with their `N - B` start; an inner gain; an inner stateful object (`osc~` phase advancing `N` per run); the
overlap-add of `block~ 512 4`; two regions in series; a region inside a region; refusals (`block~ 32`, `block~ 128 4`, `block~ 100`,
overlap 3, a run-time `set`, a root `block~ 1024`). DoD: Pd's `N - B` delay and overlap-add matched in both modes at >= 120 dB; the
refusals named; `gate worker` + the three legs; irdiff 0 differing rows for every row without a reblocking `block~`.

**BT5 (~100 calls): FFT objects inside a region (pvoc shape).** The inner graph is segmented: `rfft~` / `rifft~` over `N` points, a
`hann` window table read by `tabread4~`, overlap 4. Probes (>= 8): `block~ 1024 4` and `block~ 2048 4` analysis-resynthesis (rfft -> rifft
with a windowed overlap-add; identity within 1/N), a spectral gain, `framp~` on the region's spectrum, a region with an `rfft~` and a
`delwrite~` loop of one block, and the refusals (an `fft~` in a canvas of length 100, `N` = 2). DoD as BT4.

**BT6 (~100 calls): ticks for hosts that do not call in multiples of 64, and the pdlang-mode message rule.** The staging FIFO of
2.3 and `pdlang_block_quantum()`; pdlang-mode host messages in a unit patch deliver at the tick start (decision Q1). Probes: the
`blockunit-pd` rows rerun at `--pd-host-block` 37, 32 and 480; a host message mid-tick in both pd modes. Codegen step.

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
- **U5.** That the pd-mode flattening keeps the `inlet~` / `outlet~` boundary objects of a canvas as hvcc's S5 flattening does
  (section 5): the first step of BT4.
- **U6.** The census counts boxes by text; an FFT class typed with a `$1`-built name or created by a message is not seen.
