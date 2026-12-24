# DESIGN — Live control in a region: messages into and out of a reblocked canvas in libpd / pdlang mode

A *region* is a sub-canvas whose `block~ N [overlap]` reblocks it (`docs/DESIGN-block-unit.md` 2.4): pdlang lowers it as
one block unit whose inner graph runs over `N` samples every `P = N / (64 overlap)` ticks. *Live control* is any
message that reaches the region's signal objects after load (a host float, a clock, a `bang~` of the region), or that
leaves them (`bang~`). It is the first refusal of three FFT corpus patches (I04 noisegate, I05 compressor, I06
timbre.stamp) and the second of the fourth (I07 phase vocoder), in both pd modes. hvcc mode has no region (the region
checks run in pd mode only, `crates/pdlang-codegen/src/lower/switch.rs:216`) and is untouched by everything below.

Pd's source is cited at f009fd8d, pdlang's at the tree this document was first written on.

## 1. Pd's behaviour (measured)

The probes (the region-control probe set, no longer in the tree): 45 rows, each region a one-canvas abstraction,
rendered by `run.sh` in libpd for 48128 frames at 48 kHz with the host called one 64-frame tick at a time, so a host
event at sample `S` is sent before tick `floor(S / 64)`. `analyse.py` prints what each row pins
(`libpd/analyse.txt`); every row exits 0 and posts nothing but libpd's banner (`libpd/<row>.txt`).

**Two facts of Pd's source carry everything below.** (F1) A reblocked canvas changes when its *signal* objects run,
nothing else: `block_prolog` skips the canvas's DSP chain unless its phase is 0 and `block_epilog` loops it `frequency`
times (`src/d_ugen.c:301-338`, phase and counts set at `:1136-1154`); its control objects are ordinary objects that run
when a message reaches them. (F2) Messages run only between two DSP ticks: `sched_tick` (`src/m_sched.c:365-390`) runs
every clock due before the next tick, then the queued messages, then `dsp_tick`; libpd's host messages arrive between
`libpd_process_*` calls, so between ticks too. A DSP object reads its control state when its perform routine runs: `*~ k`
its `x_g` (`src/d_arithmetic.c:374` the float inlet, `:423` the read), `clip~` its `x_lo` / `x_hi` once a perform
(`src/d_math.c:32-33` the float inlets, `:47` the read).

### 1(a) A float into a region box's scalar inlet

Rows `prc_{mul,clip,expr}_{1024_4,1024_1,256_1,64_1}{a,b,c}`: `sig~ 1` into a region holding `*~ 1` (a float into its
right inlet), `clip~ -10 10` (into its lower bound) or I05 / I06's squelch shape `[r] -> [expr 0.01*$f1*$f1] -> clip~`
(into its upper bound), each channel one region with its own receive. The fitted first run (`libpd/analyse.txt`):

| block | load | host @0 (before tick 0) | @100 (tick 1) | @700 (tick 10) | @512 (tick 8) | @1536 (tick 24) |
|---|---|---|---|---|---|---|
| `1024 4` (P 4) | run at tick 0 | 0 | 4 | 12 | 8 | 24 |
| `1024 1` (P 16) | 0 | 0 | 16 | 16 | 16 | 32 |
| `256 1` (P 4) | 0 | 0 | 4 | 12 | 8 | 24 |
| `64 1` (no region) | 0 | 0 | 1 | 10 | 8 | 24 |

The same for all three forms and every block shape: **a value that arrives before tick `t` applies from the region's
first run at a tick `>= t`**, and the output of every frame equals the region model of `DESIGN-block-unit.md` 2.4 with
that one change (the fit is exact to 1e-6 on all 48128 frames). A load-time float applies from the first run. Nothing
of a run is split: a run reads one value (F2: no message runs during `dsp_tick`).

### 1(b) `bang~` in a region and the control it drives

Rows `prc_bang_{256_1,1024_4,128_4,64_1}`: `bang~ -> [f] x [+ 1] -> print` and into the region's own `*~`. In `256 1`
and `1024 4` the region prints 188 times, at 1.333, 6.667, 12.000 ms ... (ticks 1, 5, 9 ...: once every 4 ticks, the
tick after each run); in `64 1` and in `128 4` (two runs a tick) 751 times, once a tick. `bang_tilde_perform`
(`src/d_misc.c:97-102`) is `clock_delay(x_clock, 0)`: it runs once per run of its canvas, the clock fires at the next
`sched_tick` (its logical time is the tick of the run, `m_sched.c:369-374`), and a second run in the same tick resets the
same clock, so a canvas that runs twice a tick still bangs once. The output check holds for every row with a hop of a
tick or more: **the run at tick `t` uses the value the last bang before tick `t` sent**, so what a `bang~` chain writes
into its own region takes effect from the next run. `prc_bang_i04` (I04's mask loop, counted not copied: `bang~ ->
spigot -> f / + 1 -> t f f -> < / sel 0`, `+ 1 -> expr 1/$f1 -> *~`) prints its weights 1, 0.5, 0.333 ... at ticks 13,
17, 21 ... after the host float at sample 700 (tick 10) and the last, 0.142857 then 0, at tick 37; the output's first
change is at frame 1024, the run at tick 16, the first run after the first weight.

### 1(c) `line~` and `tabread4~` set by messages inside a region

Rows `prc_line_{256_1,1024_4}`: a host bang at 700 into `[1 50( -> line~` in the region and the same at the root, each
read at its runs' (ticks') last sample by a `snapshot~` its own `bang~` bangs. `line_tilde_dsp` (`src/d_ctl.c:186-194`)
takes `x_dspticktomsec = s_sr / (1000 s_n)` from the canvas's signal, whose `s_sr` is the parent's rate times the
overlap (`src/d_ugen.c:1143`) and `s_n = N`; the ramp is consumed in perform (`d_ctl.c:101-108`, `nticks` truncated) and
steps once a run, `x_1overn = 1 / N` a sample. Measured: the region's ramp starts at the run at tick 12 (the first run
after the message) and reaches 1 after 9 runs (`int(50 * 48000 * 4 / (1000 * 1024)) = int(9.375)` in `1024 4`, the same
9 in `256 1`), the per-sample increment `1 / (9 N)` (0.000109 in `1024 4`, 0.000434 in `256 1`); the root's ramp starts
at tick 10 and takes 37 ticks (`int(50 * 0.75)`). Both ramps last about 48 ms of the parent's time; the region's is
quantised to its hop.

`prc_tab_256_1`: a region's `tabread4~ prc_ta` at index 3 gets `set prc_tb` from a host bang at 700 and an onset float 2
at 1500. Its output becomes 103 at frame 768 (the run at tick 12) and 105 at frame 1536 (tick 24): `tabread4_tilde_set`
(`src/d_array.c:579-586`) re-targets at the message, the onset is the second signal inlet's scalar read in perform
(`:534`, `:550`), so both apply from the next run, the rule of 1(a).

`prc_i07_1024_4` (I07's read-windows, counted not copied: `bang~ -> f / + 2` into `tabread4~`'s onset, `bang~ -> f 16
-> pack f 5.333 -> [0, $1 $2( -> line~` into its index, at `1024 4`) prints its onsets 0, 2, 4 ... at ticks 1, 5, 9 ...;
the output first rises above the clamped index 1 at frame 321 = 256 + 65 (the run at tick 4, the one after the first
bang, ramping `16 / 1024` a sample: one run's ramp, since
`int(5.333 * 0.1875) = 0`, which Pd makes 1).

One more rate, read but not probed: `samplerate~` in a region reports `canvas_getsr` (`src/d_ugen.c:222-239`), which
multiplies only by the up / down-sampling factors, so 48000 in an overlapped region, not the `line~` rate above. I07's
read-windows feeds `samplerate~` into its `/` and `pack`.

### 1(d) A message between two runs of one region in one tick

None in Pd: the two runs of a canvas with `frequency 2` run back to back inside one `dsp_tick` (`block_epilog` jumps back
to the chain, `src/d_ugen.c:323-338`), and no message runs inside a tick (F2). `prc_bang_128_4` shows the consequence:
one bang a tick for two runs. No corpus case needs more: every corpus region has a hop of at least one tick (I04-I06
`block~ 1024 4` set at load, I07 `2048 4` at load, hop 256 and 512; I07's size is also host-reachable, through its
number box with receive name `window-size`, which section 3 keeps refused), and pdlang already refuses a hop below 64
by name (section 3).

### 1(e) The census: every live-control form of I04L-I07L

The refusal lister, a tool kept outside this repository that removes each refused box and compiles again, was run on
copies of the patches (each patch with `[loadbang] -> [level 1(` into its
`output~`), `-I` Pd's `extra/`, a release build of that tree, each region kept (`loadfix` applied): libpd and pdlang mode
give the same rows. The forms, read from the patches (node = canvas `* 1048576 +` box):

| patch | box (node) | fed by | writes | the kernel reads it |
|---|---|---|---|---|
| I04L | `r mask-level -> *~` (1048577) inlet 1, `pd fft-analysis` | host (`r`, a host receiver under the default receive rule); the root number box's clickable `0` / `15` | a scalar inlet | yes, per run |
| I04L | `r make-mask -> t b f -> [0( / / / floatatom -> <` (2097165 ...) in `pd calculate-mask` | host (`r`), the root's clickable `[; make-mask 2000(` | control state only (`<`'s limit, `f`) | no |
| I04L | `bang~` (2097156) `-> spigot -> f / + 1 -> t f f -> < -> spigot, sel 0 -> [0(` and `+ 1 -> expr 1/$f1 -> floatatom` into `*~` (2097161) inlet 1 | `bang~` of the region, once a run | a scalar inlet (the running mean's weight) | yes |
| I04L | `r window-msec -> / 4 -> floatatom`, `/` | load (`pd hann-window`'s `s window-msec`) | control only | no |
| I04L | `r window-size -> floatatom -> [set $1 4( -> block~` | load (folded, BT5b8) | the block size | at build |
| I05L | `r squelch -> expr 0.01*$f1*$f1` (1048590) `-> clip~` (1048587) inlet 2 | the root number box (receive `squelch-set`, send `squelch`), set at load by `[loadbang] -> [; squelch-set 10(`; host by both names | a scalar inlet (the upper bound) | yes |
| I05L | `r window-size -> [set $1 4( -> block~`; `-> expr 2/(3*$f1) -> *~ 0` inlet 1 | load (folded) | block size; a scalar | at build |
| I06L | `r squelch -> expr` (1048595) `-> clip~` (1048592) inlet 2 | the root number box (send `squelch`) set to 30 by `[loadbang] -> [30(`; host by `r squelch` | a scalar inlet | yes |
| I06L | the `window-size` pair of I05L | load (folded) | block size; a scalar | at build |
| I07L | `r window-size -> [set $1 4( -> block~` (1048600) | `[loadbang] -> [; window-size 2048 ...(`; the root number box whose receive name is `window-size` is a host entry only under `--host-receive-all` or `--host-receive=window-size` (the default receive rule, section 6 Q1) | the block size | at build: folded to `2048 4` under the default receive rule, else refused |
| I07L | `r window-size -> expr 2/(3*$f1) -> *~` (1048588) inlet 1; `r lock -> *~` (1048620, 1048621) inlet 1 | load and host; host | scalar inlets | yes |
| I07L | read-windows `bang~` (2097158) `-> f` (location) `-> + / * ... -> -` (2097213) `-> tabread4~` (2097201, 2097202) inlet 1 | `bang~`, once a run; `r speed`, `r location`, `r transpo`, `r auto`, `r rewind` (host) | a table point (the onset) | yes |
| I07L | read-windows `- -> b -> f -> pack f f -> [0 \, $1 $2( -> line~` (2097159) `-> tabread4~` index, `-~` | `bang~`, once a run | a `line~` target and ramp | yes |
| I07L | read-windows `/ 4 -> -~` (2097215) inlet 1, `samplerate~` (2097208, 2097224) `-> / ...` | load and host (`window-size`) | a scalar; control | yes; no |
| I07L | read-windows `r location -> t b f -> int -> sel 0 -> del 300`, `[; location $1(`, `[; rewind bang; speed $1(` | host, a clock | control, and sends to the names above | no |

No corpus region takes a `set` into a `tabread4~`, a message into a stateful signal object (`osc~`, `phasor~`), or a
`vline~`; I07's two `tabread4~` read the root's `$0-sample` tables, which `soundfiler` fills.

## 2. The mechanism

### 2.1 What a region reads, who writes it, when

| form | ctx cells the region's kernel reads | writer | when (Pd's rule, 1(a)-(c)) |
|---|---|---|---|
| a float into a binop's scalar inlet (`*~ +~ -~ /~ max~ min~`) | the value cell of the message-driven `sig~` that `insert_binop_vars` (`crates/pdlang-control/src/control/desugar.rs:943`) puts in front of the inlet (`CtlRt::sigs`, `crates/pdlang-codegen/src/lower/rt.rs:806`, `:1121`) | the run-time queue's `QStmt::Store` (`control/queue.rs:208`); a load-only float: `loadfix` writes it in as the argument (`lower/unit/loadfix.rs:438`) | the tick start; every run at that tick or later reads it |
| a float into `clip~`'s bounds | the same cells: `expand_clip_controls` (`desugar.rs`) gives each such bound inlet a message-driven `sig~`, which Pd's `CLIP_DO` (`Signal::PdClip`) reads as that bound (section 6 Q2) | the same | the same |
| a float into `tabread4~`'s onset (inlet 1) | a `sig~` value cell, as `tabosc_scalar_inlets` (`lower/build.rs:344`) gives `tabosc4~`'s frequency inlet (`tabread4_onset_inlets`, step 3) | the queue | the same |
| a float into an `expr~`'s `$v` / `$f` / `$i` inlet (N > 1 for `$f` / `$i`), or into a user's own `sig~` | the value cell of the `sig~` (the one `sigexpr::pd_sig_expr_inlets`, `lower/sigexpr/inlets.rs`, puts in front of the inlet, or the user's), which the `expr~` reads as the inlet's vector or its scalar (Pd's `sig~` copies its float at each block, `src/d_ctl.c` 22-34) | the queue; a load-time float: the static schedule | the same |
| `set` into `tabread4~` | the table-select cell of `pd_sigset_box` (`lower/eval/tabsig.rs:208`) | the queue | the same |
| `line~` in the region | a pd-mode `line~`'s seven cells (`crates/pdlang-control/src/control/pdline.rs:5-9`) | the queue (target, ramp ticks); the kernel (value, inc, ticks left) | the message at the tick start; the ramp consumed and stepped at each run |
| `bang~` in the region | none (no state cell, `control/queue.rs:521-529`) | its kernel queues its target | at the end of each tick in which the region ran |

**No per-period dispatch is needed for writes into a region.** In a patch with a block unit the queue delivers only at the
tick start (a cut tick takes no mid-tick split, `lower/abi.rs:427`; "the queue delivers only at the tick start (the first
segment)", `:973`; the libpd-mode tick is `sched_tick`'s model, `:1877`), in both pd modes, and `region::emit`
(`lower/unit/region.rs:898`) runs the inner loop inside that tick, after the delivery, only when the slot says the run is
due (`reg.run`, `:939-952`). A cell read in the run's loop therefore holds the value of the last message before this
tick, which is 1(a)'s rule exactly. The run reads the cell once a sample, which equals Pd's once-a-run read because no
delivery happens during the tick. The phrase "the queue's per-period dispatch" of `DESIGN-block-unit.md` BT5b5 reduces to
one thing: a region's `bang~` (and, later, any other signal -> control object in a region) fires only at the end of a tick
in which its region ran.

### 2.2 What the lowering changes

1. **The region check** (`lower/unit/region.rs:507-530`). Today every edge from a non-signal box into any box of the
   canvas (`!is_signal(s)`, `:519`, `is_signal` at `:323`) is "a float or message into `X` ... inside the reblocked canvas
   is not built", control boxes included: `expr`, `f`, `+`, `floatatom` in I04-I06 are refused for being in the canvas,
   though Pd runs them as at the root (F1). The check keeps only edges whose destination is a *signal* object of the
   canvas, and of those refuses what no cell carries: a message into a signal object's inlet other than the scalar
   inlets of the binops, `clip~`'s bounds, later `tabread4~`'s onset and `set`, and a float into `lop~` / `hip~`'s cutoff
   or `bp~`'s centre / q (their coefficient cells, which `seed_ctl` seeds into the run's memo as the root's loop does,
   `docs/DESIGN-block-unit.md` section 6, "Per-sample filters in a reblocked canvas"); a message into `osc~` / `phasor~`
   (their phase inlets are state, not a scalar); a non-float message into a scalar inlet (Pd's "no method" error).
2. **The `sig~` var's canvas** (`desugar.rs:1052-1061`). A root binop's var takes the next free root index; a sub-patch
   binop's takes one past the highest index of the whole patch (`first`), which `canvas_of` (`region.rs:150`, `index /
   SUB_BASE`) puts in the last canvas. A region's membership (`within`, `strictly_within`, `region.rs:273`, `:292`), its
   inner graph's owner (`lower/unit.rs:345`) and the per-canvas DSP order read `canvas_of`, so the var of a binop
   inside a region must take its region canvas's next free index, as the root case does. (A var outside its binop's
   canvas is harmless today only because no region takes a message.)
3. **Order of the passes** (`lower/build.rs:278-357`): `check_reblocking` runs inside `lower_switches` (`build.rs:305`,
   `switch.rs:202-208`, `:224`), before `expand_clip_controls` (`:329`) and `insert_binop_vars` (`:333`); it sees the
   message edges themselves, which is what item 1 reads. `loadfix::fold` (`:300`) keeps folding the load-only floats
   first, so a load-only form never reaches the queue.
4. **`bang~` in a region.** The queue already builds a pd-mode `bang~`'s target (`bq_bang_targets`,
   `crates/pdlang-control/src/control/build_queue.rs:2135-2171`) and its kernel `pdlang_qbang<k>` queues it at a tick's
   last sample (`lower/queue_init.rs:2704-2747`), called once a sample from the root's block loop in Pd's DSP order
   (`SigCtl::Bang`, `lower/abi.rs:1583-1640`). A region's `bang~` takes the same target and kernel and the same call, in
   the cut tick's last segment, which runs after the tick's units (the region's run among them), so its place among the
   tick's clocks is its place in `pd_sigctl_order`; the call passes its `ts` only in a tick its region ran, and 1 (no
   tick's last sample: the kernel queues nothing) in the others. (A call from the region's run block would queue the
   clock before every last-segment clock, also those Pd sorts before the region: row `p319h_bang_root`, a root `bang~`
   that Pd bangs first.) The region check lets `bang~` into the canvas as a member that emits no sample (not through
   `region_signal_ok`, whose classes `unit/dead.rs` reads as signal sources), and its chain is a queue target like the
   root's.
5. **`line~` in a region.** The pd-mode kernel (`emit_pd_line_sample`, `rt.rs:1260-1266`) keys the tick start and the
   tick's last sample on `now & 63` and takes `x_dspticktomsec = sr / 64000` (`pdline.rs:11-13`, `pd_nticks_val_ir`,
   `rt.rs:1199-1203`). A region `line~` keys both on the run's sample `s` (0 and `N - 1`), steps `inc = biginc / N` and
   computes `nticks` with `sr * overlap / (1000 N)`: the queue's message stores the ms in `retarget` as it does at the root
   and the region kernel converts it at the run (the f32 product Pd makes, `d_ctl.c:103`). `line~` joins
   `region_signal_ok`.
6. **`tabread4~` in a region.** Per sample and stateless (a table read), it joins `region_signal_ok` with the rules it
   has at the root (`lower/eval/tabsig.rs`): its onset inlet's scalar a `sig~` cell (a new pass beside
   `tabosc_scalar_inlets`, also lifting I07's root-side queue text "does not lower this message into a signal object
   (from node 2097213 into inlet 1)"), a `set` through `pd_sigset_box`.

Nothing changes in the ring arithmetic of 2.4 or in hvcc mode. The static loadbang schedule keeps refusing a region with
live control (a host receive sends a patch to the run-time queue, and every corpus patch here is on the queue for its
message-driven `tabwrite~` anyway).

## 3. Refusals kept, and warnings

Kept, by name (text unchanged unless marked new):
- A run-time block size: `region.rs:511-517` "a `set` message into a reblocking `block~` (a run-time block size) is not
  built"; on the queue route I07 meets the queue's own text first: "`block~` (node 1048600): a patch with a
  message-driven `tabwrite~` is lowered on the run-time queue, which does not lower this message into a signal object
  (from node 1048606 into inlet 0)". A host-set window resizes the canvas, its rings and its transforms: not built. I07
  meets it only under `--host-receive-all` or `--host-receive=window-size`: under the default receive rule its number
  box is no host entry and the load-time `set` is folded (section 5, seam "I07L's load-time block size").
- A hop below one tick: "`block~ 128 4`: the hop of 32 samples is below one tick (64), whose start-up is not built"
  (measured on `prc_bang_128_4`, `census/prb_libpd.txt`).
- A message into a region's signal object that no cell carries (item 1 of 2.2): the existing text, with the
  destination now always a signal object: "`block~` (node B): a float or message into `X` (node N) inside the reblocked
  canvas is not built (its kernel runs at the canvas's block size, which the message's tick does not reach)". Of the
  region filters, a float into `lop~` / `hip~`'s cutoff and `bp~`'s centre / q builds (rows `tests/cases/regfctl.mk`), and
  a float into `vcf~`'s q or `rpole~` / `rzero~`'s coefficient and a `[clear(` into `lop~` / `hip~` / `bp~` / `vcf~` (rows
  `tests/cases/regfmeth.mk`, `tests/cases/fltclr.mk`), also through `[s]` / `[r]`, and a `set` into a float inlet or
  `lop~`'s signal cutoff (`expected 'signal'`; a `signal` selector is no such message there, the inlet hands it to the
  object), Pd's post (`tests/cases/regmsg.mk`, `tests/cases/lopset.mk`; `docs/DESIGN-block-unit.md`, the region check's
  carried shapes), also through `[s]` / `[r]` when every box sending to the name sends one message of one such selector
  (`tests/cases/rgsetr.mk`; a receive that a float or another selector also reaches keeps this text in a region; on
  the root canvas a receive with that one filter target, the only receive of its name, that a float and such boxes
  reach posts for each such box while the float sets the cutoff, `lopset.mk`'s `lpsr_hipmix`); a float into an unfed
  `hip~` / `bp~` / `vcf~` left inlet keeps this text (`unit/regionctl_tests.rs`).
- New: a signal -> control object other than `bang~` in a region (`snapshot~`, `env~`, `threshold~`, `vsnapshot~`,
  `print~`): "`block~` (node B): `X` (node N) inside the reblocked canvas sends to control once a run, which is not built
  for this class". `line~` and `tabread4~` build since step 3.
- A `line~` in a region with an overlap or rate pdlang cannot reproduce in f32 (none known): none planned.
- New (step 3): a region `line~` that segments on both sides of one of its canvas's transforms read: "`line~` (node N):
  inside a reblocked canvas with a transform, read on both sides of one of its units: its ramp steps once a run, which a
  value read by two segments of the run is not built for". A float into a region `tabread4~`'s index inlet keeps the
  message text above; `tabread4~` under `switch~` keeps its class text.

Warnings: none. Pd posts nothing for any form above (`libpd/<row>.txt` hold only the banner and the prints), so pdlang
adds no `-W` name (`docs/CLI.md` "Warnings").

## 4. The rows that pin it

plibpd rows (`tests/tools/plibpd.py`, both pd modes, inf dB and line-exact the bar), named `prc_*`. plibpd sends host events only at its 512-frame block starts, so a row takes them from row `c`'s
offsets (512 = before tick 8, 1536 = tick 24) as `send NAME 0 v` lines after the 1st and 3rd `process 512`; the `b` rows
(100, 700) stay libpd-only references of the rule.

| step | rows (from the region-control probe set, each with an `.events.txt` and the idle `[r pin]` a gated row needs) | expected |
|---|---|---|
| 1 | `prc_mul_{1024_4,1024_1,256_1}{a,c}`, `prc_clip_*{a,c}`, `prc_expr_*{a,c}` (18 rows); the `_64_1` rows as the no-region control | inf dB, line-exact, both pd modes |
| 1 | a scalar into a region binop fed by a control chain inside the canvas (I05's `r -> expr -> clip~` is `prc_expr_*`) and by a root number box with a receive name (I05's shape: new row `prc_expr_atom`) | the same |
| 2 | `prc_bang_{256_1,1024_4,64_1}`, `prc_bang_i04` (events: a host float at 512 in place of 700) | the same; the trace's prints at the logical times of `libpd/<row>.txt` |
| 3 | `prc_line_{256_1,1024_4}` (host bang at 512), `prc_tab_256_1` (at 512 and 1536), `prc_i07_1024_4` | the same |

Corpus outcomes (the refusal lister, both pd modes, the copies of 1(e)): after step 1 the first refusal of I05L and I06L is
`soundfiler` (or, with `sf-embed` merged, the `$0-sample` table rows of section 5); I04L's first is its `bang~`
(`BLOCK_REBLOCK_REFUSAL`) until step 2, then its `tabsend~` (BT5b2's text); I07L's first stays the host-set `block~`.
No corpus patch renders before `soundfiler` is built and the rows of section 5 after it are lifted.

## 5. Build steps

**Step 1: a scalar into a region (I05L, I06L's squelch; I04L's `mask-level`, I07L's `lock`).**
Owned: `crates/pdlang-codegen/src/lower/unit/region.rs`, `lower/unit/region_tests.rs`, a new `lower/unit/regionctl_tests.rs`
(declared from `region.rs`), `crates/pdlang-control/src/control/desugar.rs` (the var's canvas, 2.2 item 2),
the region-control probes (events files, the plibpd rows), `tests/baselines/` (the new rows),
`docs/DESIGN-block-unit.md` (a BT line), `docs/STATUS.md` / `docs/OBJECTS.md` if a row moves.
Definition of Done:
1. The region check refuses only 2.2 item 1's edges; control boxes in a region build; unit tests pin each kept text.
2. The vars of a region's binops (and `clip~`'s bounds) are in its canvas; a unit test reads their `canvas_of`.
3. The step-1 rows of section 4 inf dB and line-exact in both pd modes (plibpd), the base refusing each.
4. The refusal lister on I04L-I07L: I05L's and I06L's first refusal is no longer live control (logs kept).
5. `ci/gate.sh quick` passes; the release irdiffs of both pd modes `differing-outside-new=0` with `--allow-lift`.

*Done.* The region check (`region.rs` `check`) refuses a message only when its destination is a signal object of the
canvas and no value cell carries it (`scalar_cell_inlet`: a binop's right inlet or `clip~`'s bounds, every edge into the
inlet a message, the left inlet fed by signals, numeric arguments; `sends_non_float`: a message box other than one number
or `$1`, a bang source, a `symbol` / `list` box, a `trigger` outlet other than `f` / `a`); the canvas's control boxes build.
`insert_binop_vars` and `expand_clip_controls` give the vars of a region's binops and `clip~` bounds their canvas's next free
index (`desugar.rs` `region_canvases`, `next_in_canvas`); every other sub-patch keeps its numbering. The region's run seeds
those vars' value cells into its memo (`region.rs` `seed_ctl`: the queue's words, or a static plan's cells), read once a
sample, written only at the tick start. The new text of section 3 for a signal -> control object was not needed: none of
`snapshot~`, `env~`, `threshold~`, `vsnapshot~`, `print~` is a region member (`region_signal_ok`), so each keeps
`BLOCK_REBLOCK_REFUSAL`, as `bang~`, `line~` and `tabread4~` do. Rows `tests/cases/vanobj.mk` (p318, 19: the
18 of section 4 and `p318s_expr_atom`, I05's number box) are inf dB and line-exact in both pd modes; the base refuses each.
The refusal lister (both pd modes): I05L's and I06L's first refusal is `soundfiler`, with `-fembed-files` their `tabread4~` over a
run-time-written table; I04L's is its `bang~` (step 2), then `tabsend~` (its `*~` 1048577 row is gone); I07L's the host-set
`block~`.

**Step 2: `bang~` in a region (I04L's mask loop, I07L's read-windows clock).**
Owned: `region.rs`, `lower/abi.rs` (the `SigCtl::Bang` call skipped for a region's `bang~`), `lower/queue_init.rs` (the
kernel called from the run), `lower/unit/regionctl_tests.rs`, the probe dir, baselines. Needs step 1.
Definition of Done:
1. A region's `bang~` fires its target once per tick in which its region ran, at that tick's end, in Pd's clock order.
2. The step-2 rows inf dB and line-exact in both pd modes.
3. Unit tests: a two-region patch (periods 4 and 16) prints the logical times of `libpd`; a `bang~` beside a region
   unchanged.
4. The refusal lister: I04L's first refusal is no longer `bang~`.
5. `ci/gate.sh quick`, `fmpd-gate` (queue cells move) and the irdiffs as step 1.

*Done.* A region's `bang~` boxes (its canvas's and those of the plain sub-patches below it, `region.rs` `Shape::bangs`) are
members of the region; each keeps its queue target and kernel and its call in the last segment's `pd_sigctl_order`, which
`abi.rs` gates on `region::ran_this_tick` (the region's slot after its run is a multiple of the period plus 1), so the
clock is queued at the end of each tick the region ran and fires at the next tick start, in Pd's DSP order among the
tick's clocks. The cut tick's refusal of `bang~` beside a block unit is lifted (its clocks already ran in the last
segment). Rows `tests/cases/vanobj.mk` p319 (9: `bang_{256_1,1024_4,64_1,512_2,2048_4}`, `bang_i04` with
host floats at 512 and 19968, two regions of periods 4 and 16, a root `bang~` beside a region, a `bang~` in a plain
sub-canvas of a region) are inf dB and line-exact in both pd modes; the base refuses the 8 region rows. The refusal lister
(both pd modes, with and without `-fembed-files`): I04L's first refusal is its `tabsend~` (node 2097174); I05L-I07L
unchanged. The release irdiffs vs the base (default rows, 9098 comparisons each) are identical in all three modes:
libpd and pdlang `new-rows=1 differing-new=0 lifted=0 differing-outside-new=0` (`--allow-lift`), hvcc `new-rows=1
differing-new=0 differing-outside-new=0`.

**Step 3: `line~` and `tabread4~` in a region (I07L's read-windows).**
Owned: `region.rs`, `lower/rt.rs` (a region `line~` sample), `crates/pdlang-control/src/control/pdline.rs` (the rate),
`lower/eval/tabsig.rs` and `lower/build.rs` (the onset `sig~` pass), tests, probes, baselines. Needs step 2.
Definition of Done:
1. A region `line~` steps once a run at `sr * overlap / (1000 N)` ticks a ms (unit test vs `PdLine` with N and the rate).
2. `tabread4~`'s onset float and `set` build in a region and at the root (the queue's "does not lower this message"
   text lifted for the onset).
3. The step-3 rows inf dB and line-exact in both pd modes.
4. The refusal lister: I07L's rows 2-3 (the `tabread4~` onsets) gone; its first refusal the host-set `block~`.
5. `ci/gate.sh quick`, `fmpd-gate`, the irdiffs as step 1.

*Done.* `line~` and `tabread4~` are region members (`region_signal_ok`); the region check takes every message into a
`line~`, a constant `set NAME` into a `tabread4~`'s inlet 0 (`pd_sigset_box`) and floats into its onset (`scalar_cell_inlet`).
A region's `line~` is on the run-time queue (`control/plan.rs` sends a patch with one there; the static schedule's
`line~` steps at the root's block): `QueuePlan::line_blocks` names its cells and block (`pdline.rs` `line_block`, the
nearest `block~` / `switch~` canvas up the owner chain), the queue's message counts the ramp with
`pd_line_nticks_at` (`x_dspticktomsec = ((float) sr * overlap) / (1000 N)`) and takes no mid-tick ramp, the block loop
skips it (`QueueRt::region_lines`) and the region's run steps it once a sample (`rt.rs` `emit_pd_line_step`: the
prologue at the run's sample 0, `inc = (1 / N) biginc`, the update at sample `N - 1`; `PdLine::sample_of` is its model).
With a transform it steps in the one segment of the cut that reads it (a `line~` two segments read is refused, section
3). A `tabread4~` whose onset takes messages only gets a message-driven `sig~ 0` in front of it (`tabsig.rs`
`tabread4_onset_inlets`, at the root too), in its reader's own canvas (so in its region), listed with the `tabosc4~`
ones for Pd's DSP-order model; the region's run seeds its value cell as a binop's. A `set` reaches the reader's
table-select cell as at the root. Unit tests (`lower/unit/regionline_tests.rs`): the JIT'd region `line~` equals the
`PdLine` model over the ring bit for bit at `256 1`, `1024 4` and `2048 4` (9, 9 and 4 runs for 50 ms; the root's 37
ticks unchanged), a jump, a ramp below one run, a load-time ramp; `tabread4~` builds with each form, its onset var in
its canvas; a root onset float on both routes; the kept texts. Rows `tests/cases/vanobj.mk` p329 (14):
`line_{256_1,1024_4,2048_4,512_2}`, `lineshort_1024_4` (2 ms), `linelong_1024_1` (400 ms), `jump_{1024_4,256_1}` (a
ramp, `[0, 1 50(`, `stop`), `tab_{256_1,1024_4}` (`set` at 512, onset 2 at 1536), `tabline_{1024_4,2048_4}`
(clickstrings1's `line~ -> tabread4~`), `i07_1024_4` (I07's read-windows, counted) and `rootonset` (a root onset set by
the host) are inf dB and line-exact in both pd modes; the base refuses all 14. The refusal lister (both pd modes):
clickstrings1's and euclidean_patterns1's rows 1-4 (the read-windows `line~`, two `tabread4~`, the `-~` artefact) are
gone; clickstrings1's first refusal is the run-time-queue `snapshot~` in `pd clix` (object 6), euclidean_patterns1's a
`select` with no argument (object 198); I07L's first stays its host-set `block~` (now named through its message-driven
`tabwrite~`). A pd-mode queue `line~` that no message reaches (its receive unexposed) now outputs Pd's initial 0 at the
root and in a region (it panicked before). The release irdiffs vs the base (default rows, 9253 comparisons each): hvcc
identical (`new-rows=19 differing-new=0 differing-outside-new=0`); libpd and pdlang `new-rows=19 differing-new=26
lifted=0 differing-outside-new=8`, the 8 the four kinds of the region-control probes' `prc_line_256_1` / `prc_line_1024_4`,
refused on both sides, whose `BLOCK_REBLOCK_REFUSAL` now names the region's `snapshot~` (object 5, still refused,
section 3) where it named its `line~` (object 2).

**Seam: I04L renders (a `tabsend~` in a plain sub-patch of a region, a `tabwrite~` that never fires).**
*Done.* Two lifts, libpd / pdlang mode; hvcc mode unchanged.
1. A `tabsend~` in a plain sub-patch below a region (I04L's `pd calculate-mask` in `pd fft-analysis`) is a region member:
   the class check takes it when the nearest canvas up its owner chain holding a `block~` / `switch~` holds a reblocking
   `block~` (`classes.rs` `in_reblocked_canvas`), and the table model pairs a sender and a receiver of one region, in its
   canvas or a sub-patch of it (`tabsig.rs` `region_canvas`). Pd runs a plain sub-patch as one box of its parent's chain,
   so the patch's DSP sort orders the two (`tabsend_runs_first`). A receiver sorted before its sender reads the region's
   ring (`region.rs` `tab_rings`, now over the region's sub-patches too), which a canvas with a transform carries as well:
   every segment of the cut reads the ring at the sample, and the last stores the sender's input after the outlets
   (`unit.rs` `inner_plan` takes the rings' stores as last-segment sinks). A `tabsend~` in a plain sub-patch of the root,
   or below a `switch~` canvas, keeps the class check's text.
2. A `tabwrite~` at least one message reaches, all of them from never-firing boxes, is dead (Pd's `tabwrite~` starts idle,
   `src/d_array.c`), with each signal box whose every output reaches a dead box (the recorder's `adc~ 1`; `noise~` stays)
   and `samplerate~` (reactive: it sends only on a bang). A dead chain is dropped when it holds a refused box or, when no
   message box starts it (a message box stands for its author's click), a `tabwrite~` or a send to a table's name
   (`neverfire.rs`); its `never-fires` warning names each `tabwrite~`. I04L's chain is the root
   `bng` (box 30) into `pd insample`'s record inlet: 12 boxes.
Rows `tests/cases/vanobj.mk` p321: `send_{1024_4,256_1,2048_4}`, `ring_{1024_4,512_2}` (the second over a
table shorter than the block), `nest_1024_4`, `ringnest_256_1`, `rec` and `sr` (the dead recorder and `samplerate~` chains
beside a load-time table read) inf dB and line-exact in both pd modes; 8 FFT rows `i04_1024_4` and
`fft_{512_1,1024_1,2048_4,256_1,512_2,1024_2,2048_2}` (I04L's fft-analysis beside a Hann `tabwrite~` set at load) in
`tests/cases/blockunit.mk`, line-exact, libpd 141.6-148.5 dB, pdlang 123.0-134.3 dB (the transform chain without the mask
measures 140.6 dB in libpd mode: the window and transform, not the ring), each an `snr` bar there.
The base refuses all 17. I04L (unedited, `-fembed-files`) compiles in both pd modes; an audible copy (the sample at 80 dB through
`pd test-signal`'s inlet, a load-time `make-mask 300` and masking level 1) renders at 127 dB (libpd) and 123 dB (pdlang).
With the noise source on, both modes measure 70.9 dB, as `noise~ -> bp~ 10000 3` alone at the root does: a `bp~` gap
(backlog). The refusal lister with `-fembed-files`: I04L compiles; I05L's and I06L's first row is now the Hann writer sorted
before its region reader (`*~` 1048581 / 1048584 over `tabwrite~` 9437188 / 13631492, an open item); I07L's is
unchanged (`soundfiler read` at run time).

**Seam: I05L and I06L render (the early writer before a region's `tabreceive~`).** *Done* (docs/DESIGN-block-unit.md
BT5b12), libpd / pdlang mode; hvcc mode unchanged. `pd hann-window` is created after `pd fft-analysis`, so Pd runs the
Hann `tabwrite~` before the region and the region's two `tabreceive~` copy the tick's writes. The early writer (its input
and stores segment 0 of the cut tick, committed before the units of level 0 run) now takes `tabreceive~` readers, in the
root and in a region, and a patch with block units; readers on both sides of the writer keep the order refusal. Rows
`p323a` .. `p323l` (`tests/cases/vanobj.mk`): inf dB, line-exact in both pd modes; `p323m` .. `p323t`
(`tests/cases/blockunit.mk`, I05L's windows around `rfft~ -> rifft~` at eight block sizes): an `snr` bar each. I05L (unedited,
`-fembed-files`) renders at 128.85 dB (libpd) and 117.27 dB (pdlang) vs libpd: its `squelch` comes from the load-time
`[; squelch-set 10(` through the root number box, so the unedited copy is audible. I06L's corpus copy is silent on both
sides (its appended `[loadbang] -> [level 1(` connects name root boxes 39 / 40 of a canvas of 38: Pd posts "connection
failed"); with the two connects renumbered it renders at 126.71 dB / 119.81 dB. The refusal lister with `-fembed-files`: I04L,
I05L and I06L compile in both pd modes; I07L's rows 1-5 are unchanged and its Hann `tabwrite~` (row 6) now stops at the
run-time `s` to its table (node 9437200, the `resize` from the host-set window size) instead of the order text.

**Seam: I07L's load-time block size and `lrshift~` in a region.** *Done* (docs/DESIGN-block-unit.md BT5b14), libpd /
pdlang mode; hvcc mode unchanged. Under the default receive rule (section 6, Q1) a value GUI's
receive that the patch also sends to is no host entry, so I07L's root number box receiving `window-size` is a readout,
the click-only `[512(` .. `[4096(` boxes never fire (`unit/dead.rs`), and `pd fft-analysis`'s `block~` takes the
load-time `set 2048 4` with no warning (`unit/loadfix.rs`, which asks `pdlang_control::control::name_exposed`, the
receive rule, whether a GUI's receive is a host source). Under `--host-receive-all`, or with `--host-receive=window-size`, the
`block~` keeps its message and its refusal text (the queue's `tabwrite~` coupling). `lrshift~` inside a region runs Pd's
kernel (`extra/lrshift~/lrshift~.c`) over the canvas's block length as an emitted unit (`unit/lrshift.rs`); at the root
it stays the runtime-run external. Rows `p331a` .. `p331r` (`tests/cases/vanobj.mk`: the
fold at `256 1`, `1024 4`, `2048 4` under the default rule, as the suite builds every patch without host events; `lrshift~` 1, -1, 0,
N, -N - 5 at `256 1`, `512 2`, `1024 4`): inf dB and line-exact in both pd modes. `p331s` .. `p331z` (`tests/cases/blockunit.mk`, I07L's
lock shape: each part of `rfft~`'s spectrum plus its `lrshift~ 1` and `lrshift~ -1` into `rifft~`, eight block sizes):
libpd 293.8 dB .. inf, pdlang 133.4-137.2 dB (`fft-float`), an `snr` bar where below inf. The base refuses all 26.
The refusal lister on I07L (both pd modes): without `-fembed-files` its first row is now `block~` (object 24) naming `send~`
(node 1048631), the `send~ prev-real` / `receive~ prev-real` feedback of the previous window in `pd fft-analysis`, then
`soundfiler`; with `-fembed-files` the first row is the run-time `soundfiler read` (unchanged) and the second the same
`send~` text (was the `tabwrite~` coupling). The other corpus patches' first rows are unchanged.

**Seam: a `send~` / `receive~` pair in a region (I07L's previous-window feedback).** *Done* (docs/DESIGN-block-unit.md
BT5b15), libpd / pdlang mode; hvcc mode unchanged. A `receive~` whose `send~` is in its own region reads the sender's
window of the same run or, when Pd sorts it first, of the previous run (a ring of `N` words, as a `tabreceive~` before
its `tabsend~`); a pair across the region's edge is refused by a text naming Pd's dimension mismatch (zeros and an error
post). The refusal lister on I07L (both pd modes): its only row is now `soundfiler` in `pd insample` (with `-fembed-files` the
run-time `soundfiler read`), then it compiles.

**What stands after live control, and after `soundfiler`** (the census of 1(e), rows after the first; the owners):

| patch | after live control (steps 1-3) | after `soundfiler` (`sf-embed`) | owner |
|---|---|---|---|
| I04L | `soundfiler` only (seam "I04L renders": the `tabsend~` in `pd calculate-mask` builds, the never-firing recorder of `pd insample` with its `tabwrite~`, `adc~` and `resize` chain is dropped) | none (`-fembed-files`): compiles; the audible copy is >= 90 dB vs libpd, its noise source on 70.9 dB (`bp~ 10000 3`) | the `bp~` gap: backlog |
| I05L | none | none (`-fembed-files`): compiles (seam "I05L and I06L render": the Hann writer Pd runs before the region's `tabreceive~`); the unedited copy is >= 90 dB vs libpd | - |
| I06L | none | none (`-fembed-files`): compiles, as I05L; a copy with `output~`'s level connected is >= 90 dB vs libpd | - |
| I07L | `soundfiler` only (seam "a `send~` / `receive~` pair in a region": the pair in `pd fft-analysis` builds) | the run-time `soundfiler read` in `pd insample` (row 1), then compiles | `soundfiler` (docs/DESIGN-soundfiler.md) |

Order by patches moved: step 1 (I05L, I06L to `soundfiler`), then `sf-embed` and the Hann-writer order with
the run-time `resize` (both needed by I05L and I06L), then `adc~` beside a unit; step 2 then step 3 move I04L and I07L
only as far as their own later rows.

## 6. Open questions

**Q1. I07L's host-set window size.** Its `block~` size is 2048 at load (`[loadbang] -> [; window-size 2048 ...(`) and
also comes from the number box whose receive name is `window-size` (`I07.phase.vocoder.pd` line 452), so a host may
resize the canvas at run time to any size. Options: (A) keep refusing (I07L never renders); (B) compile for the
load-time size and ignore a run-time `window-size` (a `-W` warning at compile time: not Pd's behaviour once a host
sends it); (C) build a set of sizes named at compile time (an option) and switch at run time (rings and transforms per
size). *Decided* (option B'): under the default receive rule the number box is no host entry (the patch sends to its
receive name), so the load-time size is Pd's behaviour, with no deviation; `--host-receive-all` keeps A (section 5,
seam "I07L's load-time block size").

**Q2. `clip~` with a lower bound above the upper.** pd mode rewrites `clip~`'s control bounds into hvcc's `min~ -> max~`
pair (`desugar.rs:1128`), which gives the lower bound for any input when `lo > hi`; Pd's `CLIP_DO` (`src/d_math.c:38-39`)
gives `hi` for an input at or above `lo`. No corpus case sets `lo > hi`. Options: (A) a
probe and, if it differs, a pd-mode `clip~` cell pair in step 1; (B) a backlog item. Recommendation: B, unless step 1's
rows show it. Measured at the root (a loadbang sends 0.5 into the lower bound, then -0.25 into the upper, over `osc~ 330`):
0.01 dB vs libpd in both pd modes, as read; left to the backlog (step 1's rows keep `lo <= hi`). *Decided* (A, with
no corpus case): the pd modes lower Pd's `CLIP_DO` for a `clip~` whose bounds may be out of order, at the root and in a
region. A bound that takes floats gets a message-driven `sig~` of its own (`expand_clip_controls`, the box's argument
for that bound becomes the marker `@pd clip~ cell`), read at the block start as `clip_perform` reads `x_lo` / `x_hi`,
and the box becomes `Signal::PdClip`: libpd's `-ffast-math` `clip_perform`, `lo <= f ? (f < hi ? f : hi) : lo`, two
ordered compares and two selects (the same values as `CLIP_DO`, a NaN input giving `lo`). A constant `clip~` with
`lo > hi` (and a bare `clip~ 0.25`, `[0.25, 0]`) is `Signal::PdClip` too, and so is a constant one with `lo <= hi`
(the nest's `minnum` / `maxnum` differ from `clip_perform` for a NaN and a signed zero; rows `tests/patches/vanobj/p348*`
of `tests/cases/vanobj.mk`); hvcc mode keeps the nest and every refusal. The p334 rows of
`tests/cases/vanobj.mk` (constant, one argument, equal bounds, loadbang floats in either order, a `metro` swap, host floats, a
constant and a host-set `clip~` in a `block~ 256` region): inf and line-exact in both pd modes; the unit tests against
a model of `CLIP_DO` are `lower/resolve/pdclip_tests.rs`.
