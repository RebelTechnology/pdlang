# pdlang design: the compatibility switch `-fcompat=hvcc|libpd|pdlang`

The compiler has ONE switch for every place where vanilla Pd and hvcc behave differently, with three modes,
`hvcc|libpd|pdlang`:

* The switch is `-fcompat=hvcc|libpd|pdlang`, on the public driver (`docs/CLI.md`) and on the internal `render-emit-*` commands.
  `-fcompat=pd` is a usage error that names `libpd`; any other earlier spelling has no alias and is an unknown value
  like any other.
* `hvcc` reproduces hvcc: the output of every release before this switch, byte for byte. It is the reference of the hvcc
  parity gate, so every gate row keeps its inf.
* `libpd` follows vanilla Pd 0.56-5's own kernels and rules exactly, at any cost. The "pd mode" of older notes is this
  mode.
* `pdlang` is `libpd` mode with faster kernels that are virtually indistinguishable from vanilla Pd, each deviation
  listed in "pdlang-mode deviations" below; it rounds `*~` -> `+~` as Pd does. It is the default: no `-fcompat=` means
  `pdlang`, and every hvcc gate passes `-fcompat=hvcc` explicitly.
* There is no `owl` mode: the OWL pedal's build is a mode with the device flags ("The OWL target and the device flags"
  below); `-fcompat=owl` is a usage error that names them.
* The `pipe` refusals in `control/qsim.rs` and the `delread~` refusals in `lower/delay.rs` say `under -fcompat=libpd or
  pdlang`.

The measured differences are in `docs/RESEARCH-pd-vs-hvcc-kernels.md`. The parser's `pdtree::Compat` is a separate, internal
axis (how a `.pd` file is read) and is not part of this switch.

## hvcc-mode vanilla rows

`-fcompat=hvcc` reproduces hvcc where that matters for performance. A row whose hvcc behaviour buys no performance
may follow vanilla Pd in hvcc mode instead: it is judged against libpd, not hvcc, and listed here with its measured difference
from hvcc. Moving a row that is not listed is an accident (hvcc-mode output moves only for a measured hvcc-parity fix): the hvcc irdiff differs only on the patches
that hold a listed object.

### `tabplay~`

hvcc mode lowers `tabplay~` as Pd's class does (`pd_tabplay`, `q_tabplay_target`): the same run-time queue cells and
the same player as libpd mode, over hvcc mode's own table rules (`hv_table_of`: a size-less `table` is hvcc's, one
message-driven `tabwrite~` may write the table and takes its run-time slot). A patch with a message into `tabplay~`
takes the hvcc run-time queue plan (`hv_tabw_queue_plan`); its done outlet is a control outlet, as Pd's `outlet_new(&s_bang)`.
A `tabplay~` no message drives never plays and its done connections are dropped, in every mode. In a patch with a
message-driven `tabplay~` the queue is delivered a tick at a time, as Pd runs it: a message due inside a 64-sample tick is
applied at the tick's first sample (`emit_queue_delivery`, `tabplay_apply`), and the done bang is sent at the first sample
of the tick after the play ends (`build_pd_tabpdone_kernel`). A patch without a queue-driven `tabplay~` is unchanged.

Measured against libpd (the `-hvcc` rows of `tests/cases/tabsig.mk`, judged against the libpd golden): 12 rows, all
audible, bit-identical except `p149g_host` (hvcc's `tabwrite~` writing the table `tabplay~` reads, 133.36 dB, its
`tests/deviations.tsv` line), every print trace line-exact.

Difference from hvcc (`ci/probe.sh`, dB of pdlang's hvcc mode against hvcc native and against hvcc under emcc: the same on
both; the number of differing samples of 48128 in parentheses): hvcc starts a play at the message's own sample and fires its
done bang inside `process()`; Pd, and so hvcc mode, at the 64-sample tick start. The offset in samples is unmeasured.

| row | dB vs hvcc | row | dB vs hvcc |
|---|---|---|---|
| `p149a_load` | inf | `p150a_print` | inf |
| `p149b_list` | -4.28 (11227) | `p150b_loop` | -22.21 (92444) |
| `p149c_float` | -0.94 (33676) | `p150c_count` | -1.35 (22440) |
| `p149d_stop` | 8.98 (30304) | `p150d_stop` | 1.78 (27536) |
| `p149e_pastend` | -6.27 (19964) | `p150e_pastend` | -1.44 (6395) |
| `p149g_host` | inf | `p149h_two` | 2.03 (53136) |

The six probe rows of `p149` / `p150` that hvcc mode does not pass against libpd, none for a `tabplay~` cause (the
suite has no `-hvcc` row for them, `tests/cases/tabsig.mk`):

* `p149f_default`: hvcc's size-less `table` has 0 points, Pd's has 100; hvcc mode refuses a zero-length table.
* `p150f_written`: the table is written from `osc~ 1234`, whose hvcc kernel is not Pd's (66.43 dB vs libpd).
* `p150g_delorder`, `p150h_delorder2`, `p150i_tpdel`: `delread~ ... 0` ms; hvcc mode refuses "delay time 0 ms must be a
  positive finite number", though hvcc builds them.
* `p150j_nosig`: `threshold~` beside `tabplay~`; the hvcc run-time queue lowers no `threshold~` (its refusal text names
  `tabwrite~`).

### A constant or oscillator through a pass-through sub-patch

A sub-patch whose only signal object is an identity, `[pd: inlet~ -> *~ 1 -> outlet~]`, is silent in hvcc's C. hvcc
removes an identity binop with a constant argument (`*~ 1`, `/~ 1`, `+~ 0`, `-~ 0`: `HLangBinop.reduce`,
`hvcc/core/hv2ir/HLangBinop.py` 101-112 at 6fa166d0) and wires its input straight to its output. The sub-graph is then
its `__inlet` and `__outlet` only, so `HeavyGraph.does_process_signal` (`HeavyGraph.py` 789-793) is false,
`order_signal_objects` (805) leaves it out of the parent's signal order, its `assign_signal_buffers` never runs, and its
outlet keeps the zero buffer. The generated `process()` still computes the source into a buffer, then adds `ZERO` to the
`dac~` output (`__hv_add_f(VIf(ZERO), VIf(O0), VOf(O0))`). Any source is dropped this way: `sig~ 1`, `osc~ 100` and
`adc~ 1` alike. A sub-patch that keeps a signal object (`*~ 2`, `lop~ 100`) is in the signal order and is heard in hvcc.

hvcc mode lowers the identity and the sub-patch as Pd does, so the chain is heard: the silence buys no
performance (hvcc computes the source and throws it away), it drops an audible chain. A sub-patch that holds no signal
object at all (a bare `inlet~ -> outlet~`) is not this row: hvcc mode refuses it, naming hvcc's zero buffer
(`SIGSUB_ZERO_REFUSAL`, `crates/pdlang-control/src/control/classes.rs`).

Suite rows: `phvs_pd-hvcc`, `phvs_inlet_s-hvcc` and `phvs_outlet_s-hvcc` (`tests/cases/hvscope.mk`, one probe:
`sig~ 1 -> [pd p145w: inlet~ -> *~ 1 -> outlet~] -> dac~`, beside a `*~ 0` carrier), judged against libpd's golden:
bit-identical, the print trace line-exact.

Measured (`tests/tools/pdref.py --pdlang-arg=-fcompat=hvcc`: dB of pdlang's hvcc mode against libpd and against hvcc
native; `ci/probe.sh` gives the same against hvcc under emcc). Where hvcc's render is all zero the SER against it is not
defined: the cell gives pdlang's RMS on the left channel (the right is silent in every render) instead.

| variant | dB vs libpd | vs hvcc native |
|---|---|---|
| the suite probe (`sig~ 1`, `*~ 1` inside) | inf | hvcc silent: pdlang RMS 1.0 |
| the same without the `*~ 0` carrier | inf | hvcc silent: pdlang RMS 1.0 |
| `+~ 0` inside in place of `*~ 1` | inf | hvcc silent: pdlang RMS 1.0 |
| `osc~ 100` source, `*~ 1` inside | 66.56 | hvcc silent: pdlang RMS 0.7068 (Pd 0.7071) |
| `adc~ 1` source, `*~ 1` inside | not rendered | hvcc's C adds `ZERO`; pdlang's IR writes the input to the left output |
| `*~ 2` inside | inf | inf |
| `lop~ 100` inside | 148.33 | inf |
| a bare `inlet~ -> outlet~` (`sig~ 1`, `osc~ 100`, `adc~ 1`, or `sig~ 1` with a `*~ 1` after it) | refused | hvcc silent |

The `osc~` variant's 66.56 dB is hvcc mode's `osc~` kernel, which is hvcc's, not Pd's (as `p150f_written` above). The
render drivers take no audio input, so the `adc~` variants are read from hvcc's C and pdlang's IR only.

### `poly` (hvcc mode keeps hvcc's behaviour)

hvcc mode builds `poly` from hvcc's `libs/pd/poly.pd` and is judged against hvcc, so it keeps two behaviours that differ
from Pd's (libpd and pdlang mode lower Pd's class, `docs/DESIGN-control-runtime.md` section 83). Measured on the 16
`tests/patches/hvctl/hvctl-ppoly270_*_x.pd` probes (`ppoly270_testpoly_x` is the suite's `ctlvec-test-poly`), Pd's
print trace against hvcc's golden: 11 are equal, five differ (`hostfed`, `noarg`, `stop`, `stopclear_steal`, `two`), from these two:

* `stop`: Pd's `poly_flushvoice` stamps each flushed voice with a new serial (`src/x_midi.c:1032`, called by `poly_stop`,
  `:1089-1091`), and a note takes the vacant voice with the smallest serial (`:1050`), so after a `stop` the voices
  come back in the order the `stop` flushed them and a never-used voice (serial 0, `:1015`) before any of them. hvcc, as
  its goldens measure it (inferred from the traces, not read from poly.pd's wiring), leaves a voice's serial at its last
  note on: after `stop` a note takes the voice whose last note was oldest, and a never-used voice ties with it and loses
  to the lower index. Rows `stop` (65 takes voice 4 in Pd, 1 in hvcc), `stopclear_steal`, `hostfed`, `two`.
* a bare `poly`: Pd makes one voice for a count below 1 (`:1011`) and prints; hvcc's has none (its `$1` defaults to 0 in
  the sub-patches that hold no `@hv_arg`) and prints nothing. Row `noarg`.

## How the value travels

One value, never per-object flags:

1. The driver (`crates/pdlang-driver/src/driver/opts.rs`, `parse_compat`) and the render commands
   (`crates/pdlang-driver/src/lib.rs`, `split_compat`,
   stripped from anywhere in the argv like `--noise-seed=`) parse `-fcompat=<v>` into `pdparse::CompatMode`
   (`Hvcc`, `Libpd`, `Pdlang`; `Pdlang` is the `#[default]`, also for a `Patch` built without the
   driver, so a unit test that checks hvcc's output parses with `pdparse::parse_patch_hvcc` or sets `Hvcc`). A bad value is a usage error naming it, as `-fdiagnostics-format=`.
2. It is stored on the patch, `Patch::compat` (like `Patch::random_seeds`), so every lowering entry point sees it without a new
   parameter.
3. The lowering asks it where a rule differs, in `lower/build.rs`: each `phasor~` and `osc~` slot gets
   `OscInstance::pd = (compat.rules().kernels() == Kernels::Pd)`, and a module with an `osc~` or `cos~` gets Pd's cosine table (step 2). The per-form
   code (`eval.rs`, `abi.rs`, `rt.rs`, `queue_gen.rs`, `kernels.rs`) reads that slot flag or the table's presence.
   Where `compat.rules().faster_kernel(FasterKernel::Osc1Word)` and the module has a pd `osc~` slot, `build.rs` also adds the module
   named metadata `pdlang.pd_osc_1word` (`kernels::PD_OSC1_MD`, as `noise~`'s `PD_NOISE_MD`) before any `osc~` step is
   lowered; the `osc~` kernels in `kernels.rs` read its presence, so no other file asks. The metadata
   lists the 1-word `osc~` nodes only (`kernels::pd_osc_1word_node`), and each call site passes the slot's choice to the
   kernel (`osc_sample` / `pd_osc_step`); every other `osc~` gets `libpd` mode's step.

In `hvcc` mode the switch emits no new IR anywhere.

## Step 1: `phasor~`

Pd (`d_osc.c:87-116`) keeps the phase as a double offset by 3*2^19, which is a 32-bit fraction on a 2^-32 grid. Each sample it
outputs the fraction rounded to the nearest float (which can be exactly 1.0f), then adds the float32 product `in * conv`,
`conv = (float)(1./sr)`; the double add rounds that step to the nearest 2^-32 unit. hvcc truncates the step toward zero and
outputs the top 23 bits, truncated.

libpd mode keeps hvcc's 4-byte uint32 phase (one IR for every target, no double arithmetic per sample) and changes the two
roundings:

* **Step:** `inc = rint((float)(f * (float)(1/sr)) * 2^32)` mod 2^32 (`kernels.rs` `freq_to_inc_pd`, `pd_conv32`, `pd_step`).
  The scale by 2^32 is exact in f32, so `f * ((float)(1/sr) * 2^32)` is Pd's product times 2^32.
* **Output:** `out = (float)phase * 2^-32`: `uitofp` rounds to nearest, the scale is exact (`phasor_sample_mode`,
  `pd_phase_out`).

Every form takes it: a constant frequency (the init increment), a message-driven frequency on the static schedule
(`rt.rs` `CtlOp::PhasorFreq`) and on the run-time queue (`queue_gen.rs` `QStmt::SetInc` on the cells listed in `pd_cells`), and a
signal-rate frequency inlet (`eval.rs` `Signal::PhasorSig`, the per-sample step, with its own init constant `pdphs_conv32` in the
persistent-state ABI).

Ties: when `|f * conv| < 2^-9` the scaled product can end in exactly .5. Pd rounds the sum `phase + step` to even, pdlang rounds
the step to even. Both agree while the phase is even, which holds from phase 0 under a constant frequency (an even tie step
keeps it even); unit tests cover four tie frequencies. After a frequency change on an odd phase, pdlang can sit one 2^-32 unit
from Pd (a constant offset, about -190 dB); this is not measured on a patch.

**Above sr/2.** Pd 0.56-5 `d_osc.c`: `dphase = x_phase + UNITBIT32` per block (:93,
`UNITBIT32` = 3*2^19 :16), and per sample the high word of the copy `tf` is reset to UNITBIT32's (:104), `dphase += *in *
conv` (:105), `out = tf.tf_d - UNITBIT32` (:106); only the copy is wrapped, `dphase` itself runs on to the block end, where
`x_phase` takes the wrapped fraction (:109-110). While `dphase` stays in UNITBIT32's binade [2^20, 2^21) (unit 2^-32), that is
exactly a uint32 phase plus `RNE(phase + x)` with `x = (float)(in * conv) * 2^32`, mod 2^32, for ANY step: the binade holds
while a block's steps sum to less than 2^19 cycles, i.e. |f| < 8192 * sr at block 64. pdlang's `pd_step` (`kernels.rs`)
reduces `x` mod 2^32 in float (`x - ((x + 1.5*2^55) - 1.5*2^55)`, exact for |x| <= 2^54), rounds the remainder and maps the
2^31 tie to 0x80000000, with no 64-bit conversion; a direct conversion to i32 would overflow
from |f| = sr/2 (C UB in hvcc's `(int)(in * f2sc)`). One form serves the per-sample step and the
init / message increment. Steps at or above 2^23 units (|f| >=
sr/512) are integers and can be odd, so a signal-rate phasor~ reaches odd phases; the per-sample form therefore passes the
phase's low bit and takes a tie (`x` = k + 1/2) to the neighbour that makes the SUM even, as Pd does (probe q4 at 160 dB
without it, inf with it). Beyond 8192 * sr, non-finite input, and a constant or message frequency with a tie step reached on an
odd phase are not matched (the last as in the Ties paragraph).

Measured: `libpd` mode is bit-identical to the libpd library on all 52 rows of a
phasor~ sweep (hvcc mode: 25 rows below 90 dB, down to 8.76 dB); emits and links for thumbv7em-none-eabihf (no `.f64`
instruction) and wasm32.

Not covered: the phase inlet (inlet 1) keeps hvcc's rule in both modes; on thumbv7em the signal-rate pd form calls
`rintf` per sample (FPv4-SP has no VRINT; not benchmarked).

## Step 2: `osc~` and `cos~` on Pd's cosine table

Pd (`d_osc.c:182-193`, `d_osc.h` COSPERF / OSCPERF) reads a table of 2048+1 floats `cos(2*pi*i/2048)` (computed in double,
stored to float, exact 1 / 0 / -1 at the quarter points) with linear interpolation, `f1 + frac * (f2 - f1)` in float. hvcc
mode keeps hvcc's polynomial (`osc~`) and series (`cos~`); libpd mode uses Pd's table and rules.

* **The table** is one private constant `[2049 x float]` global per module, `pdlang.pd_costab` (`kernels.rs`
  `emit_pd_cos_table`, rodata: 8196 B). `build.rs` emits it when the patch is in libpd mode and has an `osc~` or a `cos~`. Its
  presence in the module is what selects Pd's kernels in every lowering that reads an osc~ or a cos~, including those in
  `abi.rs` that call `osc_sample` directly, so no signature changes.
* **`cos~`:** `t = in * 2048.f`, index = floor(t) mod 2048, fraction = t - floor(t), the lerp (`pd_cos_out`; floor by
  `fptosi.sat` and a compare, no libm call). The lowering still builds hvcc's series tree (`resolve.rs`, `cos_expansion`);
  `eval.rs` recognises its root by the series' own memo keys (`filters.rs` `cos_expansion_input`) and emits the table read of
  the cos~'s input instead. pdlang's index is defined while |t| < 2^24, Pd's while |t| < 2^19.
* **`osc~` phase.** Pd keeps the phase in table units as a double offset by 3*2^19, a 2^-32 grid = 2^-43 cycles, adds the float
  product `in * conv` (`conv = 2048.f / sr`, which is 2^11 times step 1's `(float)(1./sr)`), and at the end of each 64-sample block
  wraps it with `dphase + (UNITBIT32 * 2048 - UNITBIT32)`, a double near 3*2^30 whose ULP is 2^-21 table units: the phase is
  rounded to 2^-32 cycles once per block. A libpd-mode osc~ slot has 4 state words (`kernels.rs` `PD_OSC_WORDS`): the usual uint32
  phase (2^-32 cycles; every other reader and writer, e.g. a phase message, sees only it), the 11 bits below it, the low 11 bits
  of the constant increment (`inc` holds the bits above), and the sample count in the 64-sample block. Per sample: output from
  the 43-bit phase (index = top 11 bits; fraction = the next 32 bits, rounded to float by `uitofp` like Pd's double), add the
  step with carry, and after the 64th sample round to 2^-32 cycles (nearest, ties to even). All i32 arithmetic.
* **Steps:** a constant frequency (`build.rs`) and a frequency on the run-time queue (`queue_gen.rs` `QStmt::SetInc`, a new
  osc~ cell rule; `rt.rs` lists only phasor~ cells in `pd_cells`) take `freq_to_inc_pd_osc`: `rint((float)(f * conv) * 2^32)`
  in table units, split into (inc, low 11 bits). A queue message sets both, the low 11 bits in a second queue
  cell after the osc~'s increment cell (`QueuePlan::pd_osc_lo`, read per sample by `abi.rs`; libpd mode only), so a
  message-driven frequency is Pd's whole step.
  A signal-rate frequency (`eval.rs` `Signal::OscSig`) splits `in * conv` per sample in float, exact, after removing whole
  cycles, so any frequency works, including |f| >= sr/2 (Pd's double takes any step; hvcc's int conversion overflows).
* **Left on hvcc's phase step:** a message-driven frequency on the **static schedule** (`loadbang -> [f( -> osc~`,
  `rt.rs` `CtlOp::OscFreq`): its increment is hvcc's truncated step, so its phase drifts from Pd's
  (measured 81.82 dB at 1234.567 Hz / 48 kHz over 1 s); its output is Pd's table. The phase inlet (inlet 1) keeps hvcc's rule
  in both modes, as in step 1.

Measured: `libpd` mode is bit-identical to the libpd library on 25 of 43 renders (constant,
signal-rate, queue-driven and phasor-driven osc~, cos~, the test-osc vector) and >= 90 dB on 10 more, where other objects
differ slightly; the 8 below 90 dB are the static-schedule frequency above, Pd's 64-sample message tick (step 3) and two
non-osc~ behaviours. hvcc mode: 448 of 448 IR comparisons identical on the 112 corpus rows with `osc~` / `cos~`. One `osc~`
on thumbv7em: `.text` 232 -> 324 B, plus the 8196 B table in `.rodata`.

`*~` -> `+~` is two roundings in libpd and pdlang mode, as Pd does: there `FmaPlan` (with hvcc's identity-binop
reduce and its unverified-shape errors) returns an empty plan, and the FM unit test checks Pd's two roundings; the
split is faster on Cortex-M4 (`llvm-mca` 3.0 vs 5.0 cycles per pair). hvcc mode fuses the pair into one `fma`
(hvcc's `fma_replacement`, `plans.rs`).

## Step 5: `noise~` on Pd's generator and seeding

Pd 0.56-5 (`src/d_osc.c:365-420`): one `int` state
per `noise~`; per sample the output is taken from the state, `(float)((val & 0x7fffffff) - 0x40000000) * 2^-30`, then
`val = val * 435898247 + 382842987` (wrapping). Each `noise_new` seeds `x_val = (init *= 1319)` from one process-wide
`static int init = 307`, so the k-th noise~ a fresh Pd creates starts at `307 * 1319^(k+1)`. Its only message is
`seed <n>` (`x_val = (int)n`). hvcc multiplies by 16807 first and outputs `(float)x * 4.65661e-10f`, seeded from its
per-build `random`.

Under `-fcompat=libpd`:
- `eval.rs` (`Signal::Noise`) lowers Pd's recurrence and scaling. It is selected by named metadata `pdlang.pd_noise`
  (`PD_NOISE_MD`) that `build.rs` adds to a libpd-mode module with a noise~ slot, so the slot list passed through
  `abi.rs` keeps its type. The metadata emits no code.
- `build.rs` ranks noise~s in Pd's creation order (the file's `#X obj` order: node index for a flat patch, the file
  position in `Patch::nesting` when sub-patches are flattened, since flattening numbers a sub-patch's nodes after its
  parent's) and starts rank k at `pd_noise_init_state(k)`. No `--noise-seed` is needed; when one is given (same count
  rule) seed k is noise~ k's raw state, as Pd's `seed` message sets it, without Pd's float rounding of the message.
- pdlang still accepts no message into noise~ (an edge into it is a hard error, both modes); Pd accepts `seed`.
- Limit: pdlang models a fresh Pd process creating this patch's noise~s first; a Pd process that created noise~s
  before (another patch) continues the counter.

hvcc mode keeps hvcc's generator and ranks the noise~s in the same file order, the order of the `cRandom_init` calls in
hvcc's constructor (the contents of a sub-patch or an abstraction where it appears); rank k's seed, listed or
`pd_noise_init_state(k)`, goes through `cRandom_init` (`tests/cases/absseed.mk`).

`tests/tools/pdref.py` in libpd mode gives a noise~ row's pdlang render no `--noise-seed=` and bands the row by sample-wise SNR
(its Pd renders are reproducible: one patch per driver process). Measured: the fresh probes are bit-identical to libpd
(one and two noise~s, a sub-patch between two, noise~ unfiltered); of the 31 corpus noise~ renders 14 are inf, 13 are
>= 90 dB (filters that keep hvcc's arithmetic) and 4 are below 60 dB for causes outside noise~ (their noise-free
controls are also below 60 dB). hvcc mode: 2025 of 2025 IR comparisons identical on all 400 corpus rows.

## Where the later steps plug in

Each later step adds a `CompatMode::follows_pd()` branch (true in `libpd` and `pdlang`) at the one place its rule is lowered, reading `Patch::compat` (or a slot flag set
from it in `build.rs`), and leaves `hvcc` mode's IR unchanged (the same irdiff check):

| Step | Behaviour (RESEARCH section) | Where |
|---|---|---|
| 2 | `osc~` / `cos~`: Pd's 2048-point cosine table instead of hvcc's polynomial ("osc~ and cos~") | `kernels.rs` `osc_sample` and the `cos~` lowering in `eval.rs`; `osc~`'s phase also takes Pd's step from step 1 |
| 3 | the 64-sample message tick and `line~`'s block ramp ("line~ and message timing"; design `docs/DESIGN-pd-ticks.md`) | the control plan and the run-time queue (`control/`, `lower/abi.rs` message delivery) |
| 4 | `delread~` / `delwrite~` delay rounding ("delread~ / delwrite~") | `lower/` delay lines |
| 5 | `noise~`: Pd's own generator and seeding (done, "Step 5" above) | the `noise~` kernel (`eval.rs`) and its seeds (`build.rs`) |

## pdlang-mode deviations

`-fcompat=pdlang` is `libpd` except at the deviations listed here. Each is a
faster kernel that stays virtually indistinguishable from libpd: >= 90 dB SNR against libpd on every row it touches, with
spectrum and phase very close (`tests/tools/pdref.py --spectrum`). Nothing else may differ between `pdlang` and `libpd`.

The phase is measured by `tests/tools/pdref.py --phase` (report-only: no phase bar is set yet), per channel of pdlang's
render against libpd's. The cross-spectrum of the two renders (4096-point frames, 7-term Blackman-Harris window, 50%
overlap; a render without a clear fundamental below 90 dB is first aligned by its best integer lag) gives three
numbers: the phase difference of the fundamental and of harmonics 2-10 at least -60 dBc loud, in radians (the
argument of the cross-spectrum summed over the tone's lobe); the sub-sample lag, in samples (the cross-spectrum's
phase slope over the bins within 60 dB of the loudest); and the drift, the fundamental's phase difference (else the
lag) in eight equal segments of the render, as a least-squares slope per second. A pure phase error d alone gives an
SNR of -20 log10(d) dB (90 dB is 3.2e-5 rad), so the SNR bar already bounds one render's phase; the drift is the
number a render's length hides: a constant frequency error of e Hz grows the phase difference by 2 pi e rad every
second, measured linear (a 1-word `osc~` through `samphold~`: 3.2e-5 rad within one second, at most 1.3e-8 rad off
the line), so 10 minutes multiply it by 600. Each number has a floor, the same measure between two copies of libpd's
render moved by independent random half-ulp (binary32) errors (the largest of three seeded draws): at or below it,
a number is not resolved, and on renders above about 150 dB the floor is the measure (`vd-float` below). The
fundamental of the tone measures is the largest peak above the lowest 9 bins (105 Hz at 48 kHz): an `osc~` below that, e.g.
an LFO through `mtof~`, is read at one of its harmonics.

`sample-clock` is sample-accurate for host messages only: what the patch schedules itself runs at Pd's tick starts,
so it meets the bar on every pdref row. A host message at a non-zero offset lands at its own sample, by design (its row
below).

Every deviation meets the bar. `osc-1word` is chosen per `osc~` at compile time and only where it is Pd's step
exactly, so it does not drift and meets the bar like every other deviation: every pdref, driven-library and
FascinationMachine row is libpd mode's number in pdlang mode (its row below); the deviation lists hold no `osc-1word`
line.

In source the modes are one value, `CompatMode` (`crates/pdlang-front/src/compat.rs`, re-exported as `pdparse::CompatMode`). A Pd rule asks `CompatMode::follows_pd()` (true in `libpd` and
`pdlang`) or its question in `CompatMode::rules()` (`ModeRules`, `docs/DESIGN-mode-rules.md`). The deviations are ONE table, `compat::PDLANG_DEVIATIONS` (a `const` slice of `Deviation { name, kernel }`). A kernel
site asks `compat.rules().kernels()` whether Pd's or hvcc's kernel computes the object, and the lowering of a deviating
kernel asks `compat.rules().faster_kernel(FasterKernel::<Variant>)`, which is true only in `pdlang` mode; each
`FasterKernel` variant's `name()` is its table name, and a unit test keeps the table and the variants in step
(`sample-clock` is the clock's answer, `ModeRules::clock`). Adding a kernel deviation is one table entry, its
`FasterKernel` variant, the `faster_kernel` branch at its kernel, and one row below, in the same change.

Each row gives:

| Column | Meaning |
|---|---|
| Deviation | the `Deviation::name`, also the deviation name in the pdref gate's deviations file (`<row> <deviation-name> <reason>`, read by `tests/tools/pdref_baseline.py --deviations`) |
| Kernel | the object or kernel it changes, and how (e.g. `osc~`: 1-word phase) |
| SNR vs libpd | the worst per-row SNR of `pdlang` mode against libpd over the rows it touches, and over which sample rates / block sizes |
| Spectrum | the worst third-octave band difference and spur level (`pdref.py --spectrum`) |
| Phase | the worst phase or lag difference against libpd |
| Gate rows | the rows listed under this name in the gate's deviations file (rows that fall below libpd's result by design) |

| Deviation | Kernel | SNR vs libpd | Spectrum | Phase | Gate rows |
|---|---|---|---|---|---|
| `osc-1word` | `osc~`, chosen per object at compile time: an `osc~` with nothing connected to its left inlet whose constant step has no bits below 2^-32 cycles at every sample rate up to `--max-sample-rate` (\|f32(f) * conv43(max_sr)\| >= 2^34, i.e. \|f\| >= max_sr/512: 187.5 Hz at the native default 96 kHz, 93.75 Hz at ARM's 48 kHz; negative frequencies by \|f\|; `kernels::pd_osc_1word_exact`) runs hvcc's 1-word (32-bit) phase and step `(int)(in * f2sc)`, on Pd's 2048-point table with Pd's lerp, no block-end rounding. Phase messages into its right inlet keep it 1-word: a run-time-queue phase is Pd's 43-bit phase rounded to 2^-32 cycles at once, where Pd rounds it at the end of the tick, so the tick a phase with non-zero low 11 bits lands in differs (\|f\| below about 2^-9, or a negative one just below a whole cycle: `[1e-05( -> osc~ 300` 178.97 dB vs libpd; docs/DESIGN-control-runtime.md section 89). Every other `osc~` (signal-driven, static-schedule or run-time-queue frequency, or a constant below the bound) runs `libpd` mode's exact 43-bit kernel, the queue's low-11-bit step cell included. `cos~` and `phasor~` are unchanged | identical to `libpd` mode (bit for bit) on every `osc~`, by construction: the 1-word step equals Pd's exactly where it is chosen (but for the tick of such a phase message, above). Probes vs libpd inf / inf (constant 440, 10, -440 Hz, 440 Hz with phase messages, a signal-driven sweep through sr/512, a message-driven `osc~` at 10 / 150 / 30 / 400 Hz, one module with a 1-word and two exact `osc~`); all 250 pdref rows, 37 audible driven-library rows and 6 FascinationMachine rows equal `libpd` mode's number. A host running above `--max-sample-rate` can get the 1-word drift (at most sr * 2047 / 2^43 Hz) on a 1-word `osc~` between max_sr/512 and sr/512 | `libpd` mode's (bit-identical output) | `libpd` mode's (`pdref.py --phase` over the 192 renders of the pdref corpus rows and probes holding an `osc~`, 4 more refused in both pd modes: every render libpd mode's but the 25 that also hold a `vd~`, which are `vd-float`'s). Measured without the per-object choice, the 1-word kernel on every constant `osc~` (a measurement build: no build ships it; signal- and message-driven `osc~` keep the exact kernel, whose step is computed there): 40 renders move, 21 below 90 dB (lowest `mt2` 28.43 dB; each a 0.3-7 Hz `osc~` modulating a pitch, a delay time or a level), the fundamental phase difference 6.5e-7 rad median, 0.054 rad at most (`mt4`, 90.50 dB, a 5.5 Hz `osc~` through `mtof~` read at a high harmonic), the lag at most 0.93 samples (`l3_nonpos_osc`, 37.62 dB), the drift 3.5e-5 rad/s median, 0.1 rad/s at most (`mt4`), each far above its floor. Where the measured tone is a 1-word `osc~`'s own (`k3_samphold_noise_negphasor`, 99.6 Hz) the drift is 3.51e-5 rad/s (5.6e-6 Hz, linear within 1.3e-8 rad), inside the bound sr * 2047 / 2^43 = 1.1e-5 Hz; where a slow `osc~` modulates a delay or a frequency the phase difference swings with the modulation (`v3_mod` up to 7.8e-4 rad in one second) | none (all inf in pdlang mode). Cost: the 1-word kernel where it applies (x86 `test-osc` 1.68, `d1_dac2` 0.93 ns/sample; Cortex-M4 llvm-mca 20.75 cycles/sample for `osc~ 440`), `libpd` mode's elsewhere (47.51 cycles/sample for `osc~ 10`; `speed/test-14-obj-osc`, a chain of signal-driven `osc~`, 279.69 ns/sample, 112.35 with the 1-word kernel on every `osc~`, FM I-V 1.08-1.18x the time with the 1-word kernel on every `osc~`, about `libpd` mode's; `docs/BENCH.md` "pdlang mode's per-object `osc~` choice") |
| `sample-clock` (pdlang mode's clock counts samples; sample accuracy for host messages only) | the run-time queue's and the static schedule's times: an i64 count of 2^-16 Pd time units (`control::SClock`) instead of Pd's f64 logical time (14112 units per ms), so an f32 ms (at most 21 fraction bits) is exact, `ms * (14112 << 16)` from f32 and integer instructions, and so is a sample (`us = (14112000 << 16) / sr`) at 22.05, 44.1, 48, 88.2 and 96 kHz; the tick end grows by libpd mode's binary32 `TPT` (times 2^16, an i64 and 32 more fraction bits, `control::SClockTick`), so equal Pd times stay equal and every tick start is Pd's. A host message (`pdlang_send`) is set at the next sample's start plus its delay and delivered at its own sample `(s + (us >> 7)) / us` (rule P's 1/128-sample slack), so `delay_ms` = k samples lands at offset k of the next buffer (a fixed one-buffer latency); what the patch schedules itself (`del`, `metro`, `pipe`, `line`, feedback loops, the static schedule) follows Pd's tick rule on the sample clock: it runs at the start of the 64-sample tick that holds its time. A node a host message's body schedules into the current tick runs at once; a patch node after a host message still waiting in its tick waits for it (time order). A host `line~` ramp starts at its offset (`PdLine::msg_mid`), a host `stop` holds the current output; at a tick start `line~` keeps rule L. A host output (`pdlang_host_send`) and a `print` report the node's own sample. `env~` / `threshold~` outputs and `snapshot~`'s value keep their tick timing. `vsnapshot~` applies Pd's formula `(int)((now - x_time) * sr / 1000)` to the message's own time, one code path in both pd modes: a host bang reads the previous tick's block at index 0 in libpd mode (the message runs at the tick start) and, in pdlang mode, at its own offset in the tick (`m mod 64` of its sample, with rule P's slack), where a patch's own `del` / `metro` message reads Pd's index (the slack moves only a time within 1/128 sample below a sample boundary). `print~` arms a count that its kernel reads at the tick's last sample, so a host message at sample `m` of tick `k` posts at tick `k`'s end in pdlang mode and, in libpd mode, at the end of the tick that holds the message's delivery; a float into it sets the count to the integer part of `max(f, 0)` through a conversion that saturates at 2^31 - 1 and reads a NaN as 0, where Pd's `x_count = f` is C's `(int)` of a float, undefined behaviour for a NaN or a value past the int range (x86 gives INT_MIN, which is nonzero and posts). `timer` reads `(float)(cur - start) / (float)(14112 << 16)` in f32. Gated by the clock's answer, `Clock::SampleClock` (`ModeRules::clock`), in `build_queue` and the plan's `PdTicks::sclock`. pdlang mode runs per block, as libpd mode: the 64-sample block loop delivers at each run start what the per-sample loop delivers at that sample, and a run ends at the tick end, the buffer end or the sample where the queue's waiting host message is due (`emit_pdlang_host_run`); a timed plan stays per sample. A host float into a `switch~` (the hidden `sig~` cell its canvas's gate reads, `lower::switch`) switches the canvas at the message's own sample, so the canvas starts or stops (its `outlet~`s, its state) up to 63 samples before libpd's next tick start (by construction; not measured at a non-zero offset); a patch message switches it at a tick start, as libpd mode. Block units: a patch with a block unit delivers host messages at the start of the next 64-sample tick, as libpd mode does, not at the message's own sample; where: `lower/unit.rs`, `lower/abi.rs` `emit_block_loop`. Measured: libpd mode takes a message at the start of the tick that holds its due sample, pdlang mode at the first tick start at or after it, so a message due inside a tick lands one tick later in pdlang mode than in libpd mode, and the two agree for a message due at a tick start (the harness hosts' 512-frame buffers); tested by `a_unit_patch_takes_host_messages_at_the_tick_start` | at or above the bar: no message from the patch moves against libpd, and pdref sends no host messages. On the 29 pdref gate rows a per-sample patch clock moves, pdlang mode is inf on 26, `r1_dac2_sigdel` 150.49, `r4_sig_bp_step` 102.46, `s5_filter` 93.70 dB; 0 rows fall below 90 dB. Driven OWL library (`plibpd`, host messages at offset 0 of 512-sample buffers): on the 7 rows a per-sample patch clock moves, `addi_seq` inf, `_Lich_tuplet_trigger_sequencer` inf, `_LICH_2LFO_GATER` 115.47, `_LICH_Margot_Chorus` 154.93, `Fascination_III` 100.61, `5_oscillator` 19.24, `Liches_Brew_v1` -3.40 dB (the last two low for causes outside the clock); the `Liches_Brew_v1` and `MagusCVTrigger` traces stay line-exact. A host message at a non-zero offset moves audio by design (up to 63 samples before libpd's next tick start, never later) | where a row moves it is libpd's again (byte-identical on the 26 inf rows) | a host message at offset k lands k samples into the buffer, libpd at the tick start holding it; with offsets of zero on tick-aligned buffers pdlang and libpd timing agree (unit tests); so do the host-switched `switch~` probes `p155d_host` / `p155h_root` (offsets 0, inf dB vs libpd in both pd modes). Metro times within 0.01 sample of Pd's logical time over 1100 periods (unit test). `metro` / `del` / two-metro ties equal libpd mode bit for bit at 22.05-96 kHz over 1000-3000 periods, reference machine and JIT (`sclk441_tests`); no pdref row moves in either pd mode (250 rows, 17 at 44.1 kHz); fmpd at 44.1 kHz (report only): FascinationMachineII@1s 92.07 dB, @4s 80.18 dB, inf (libpd's number) without `osc-1word` | none |
| `vd-float` (pdlang mode's per-sample double maths in `vd~` is the pd modes' main cost on the OWL pedal) | `vd~` / `delread4~` (`delay.rs` `pd_vd_ir`, gated by `faster_kernel(FasterKernel::VdFloat)` into `PdVd::float`): Pd's interpolation `b + frac * (cminusb - 0.1666667f * (1.-frac) * (...))` with the same terms in libpd's GCC order, in binary32 throughout: `1 - frac` (exact in binary32: `frac` is a multiple of 2^-23 in [0, 1)), `k = om * 0.1666667f`, `nh * k`, `+ cminusb`, `* frac`, `+ b`, one rounding each, no fusing. `libpd` mode keeps Pd's double term (the C's `1.` literal) bit for bit. No float-only form equals Pd's double result for every input (`nh * k` needs 72 bits and Pd rounds it at 53; a float-float evaluation still differs on 12 of 1e8 random inputs). Cost: Cloud_Delay (4 `vd~`) pdlang mode's per-sample path 44 -> 0 soft-float calls, Cortex-M4 llvm-mca 601 cycles + 44 `__aeabi_*` calls -> 464 cycles; Granular_Delay 64 -> 13 calls, PD_Phaser 24 -> 2, Flanjoe 32 -> 8 (the rest are not `vd~`'s); x86-64 (report only): FMI-III slightly faster, FMIV 58.8 -> 72.3 ns/sample, cause not pinned (`docs/BENCH.md` "`vd~` / `delread4~` in binary32 in pdlang mode") | pdref: 31 of the 45 vd~ corpus rows and probes are 148.91-302.69 dB (inf in libpd mode) (worst `j23_sweep_filt` 148.91), integer-delay rows stay inf; driven OWL library: Fascination_I 175.16, Fascination_III 168.87, Flanjoe 141.14, PD_Phaser 139.75, `_LICH_Margot_Chorus` 154.32, Granular_Delay 149.90, FmDroneDelay 171.94 dB (inf in libpd mode); FascinationMachineII@4s 194.22 dB (inf in libpd mode), the other FM I-V rows unmoved; 0 rows below 90 dB | third-octave band difference 0.00 dB on every moved row (max over all bands), largest harmonic / spur level difference 0.21 dB (`v8_first`, a harmonic below -140 dBc) | at the binary32 floor (`pdref.py --phase`, the 31 renders of the pdref corpus rows and probes holding a `vd~` / `delread4~`: 21 corpus rows at their geometries and 3 probes; 5 bit-identical, 46 channels measured): fundamental phase difference <= 4.8e-10 rad, harmonics 2-10 <= 7.3e-8 rad, lag <= 2.2e-8 samples, drift <= 2.2e-9 rad/s (tonal) and 4.0e-8 samples/s (other), every one within twice its floor (fundamental floor 9.8e-11 .. 1.8e-9 rad, harmonics 2.3e-8 .. 5.5e-7 rad, lag 1.2e-9 .. 5.1e-8 samples) but on `j23_sweep_filt` (148.91 dB, the lowest row), 2.6-3.4 times its floor: 4.1e-10 rad, 3.3e-9 samples, 2.2e-9 rad/s. The SNR's bound, 10^(-148.91/20) ≈ 3.6e-8 rad, is about 90 times the measured phase difference; libpd mode is bit-identical on all 31 | fmpd: `FascinationMachineII@4s` (194.22 dB, listed because the gate holds every row to its baseline within 0.1 dB); pdref and plibpd: none (every moved row stays in its >= 90 dB band) |
| `vline-time` (follows from `sample-clock`; no kernel of its own) | `vline~` (`lower/queue_gen.rs` `QStmt::PdVline`, `lower/eval/vline.rs`): a segment's start time is `clock_gettimesince` of the message's delivery, which pdlang mode's queue holds on the sample clock (an exact i64, `sample-clock`), read as `cur / (14112 << 16)` in double; Pd's logical time is a double that rounds each `clock_delay` sum (`metro`, `del`), so a start time can sit a few double ulps from Pd's and a ramp's samples move in the last binary32 bit. The perform's own time is Pd's double in both pd modes (pdlang mode keeps Pd's `SYSTIMEPERTICK` sum per box, `VL_SYS`), and the arithmetic is libpd.a's in double, so a load-time sequence is exact. libpd mode reads Pd's f64 clock and is exact | `pvl_metro` (a `metro 3.7` sequence) 148.40 dB, `pvl_del` (a `del` chain) 196.85 dB; the other 12 `pvl_*` rows and the probes `v1_static` / `v2_queue` inf (`v2_queue` a `metro 7.3` and a `del 2.9`) | third-octave band difference 0.0000 dB on both rows (`pdref.py`'s `spectrum_report` over the suite's renders) | SER >= 148.40 dB bounds the phase difference by 3.8e-8 rad | `tests/deviations.tsv` `pvl_metro-pdlang`, `pvl_del-pdlang` (`snr` 148 / 196) |
| `fft-float` (DESIGN-block-unit.md section 4: a binary64 kernel is bit-equal to libpd's, a binary32 one is not, and Cortex-M4's FPU is single precision) | `fft~` / `ifft~` / `rfft~` / `rifft~` (`lower/unit/fft.rs`, gated by `faster_kernel(FasterKernel::FftFloat)` into `UnitInst::float`, off in a patch that holds `framp~`): an iterative radix-2 decimation-in-time transform over the tick's 64 points, unnormalised, forward `exp(-i ...)`, inverse `exp(+i ...)`, in binary32 throughout (binary32 twiddles from an `internal constant` table computed at compile time, one rounding per operation, no fusing). Pd's `mayer_fft` / `mayer_ifft` (`src/d_fft_fftsg.c`, Ooura's `cdft`) compute in double: libpd mode runs the same emitter in binary64 and rounds once to binary32 at the store, as does `-fprecision=single` in binary32. `rfft~` / `rifft~` (`mayer_realfft` / `mayer_realifft`, Ooura's `rdft`) run that emitter over the real signal, or over the Hermitian extension of the half spectrum, and pack or unpack Pd's layout (zeros above bin 32 and at the imaginary outlet's bins 0 and 32); `framp~` is binary32 arithmetic in Pd and has no deviation. A transform inside a reblocked canvas (`block~ N`, N = 128 .. 4096, `unit/region.rs`) is the same emitter over the canvas's N points (Pd's kernel length is the canvas's block, `src/d_fft.c:102-141`), its work vectors in the ctx; the 11 `p283` rows (`tests/cases/blockunit.mk`) are 132.83 .. 139.26 dB in pdlang mode (worst channel; the N = 2048 round trip 135.62 dB), so none runs in binary64, and 192.56 dB .. inf in libpd mode. Code size on Cortex-M4F (`-Os`, spike): about 0.4 KB for the binary32 transform against Ooura's 15.3 KB (float) / 31.9 KB (double, soft-double runtime not counted) | the 12 `p243` probes (`tests/cases/blockunit.mk`) vs libpd, worst channel: 136.99 .. 144.26 dB (`p243h_series`, a transform of a transform, lowest; every other row >= 138.03 dB); libpd mode on the same rows: 8 of 12 inf, the rest 267.45 .. 309.84 dB (one to 21 samples of 48128 differ by an ulp of a result that cancels to near zero: 1e-6 .. 1e-11 against peaks of 30, the radix-2 and Ooura's split-radix round such results to different binary32 neighbours); kernel tests against a naive f64 DFT at 64 and 1024 points: binary64 inf, binary32 >= 135 dB. `rfft~` / `rifft~` / `framp~`: the 14 further rows `p243m_floatleft` and `p244*` (the same directory), pdlang mode 137.26 .. 147.97 dB (`p244j_delayloop`, `rfft~` and `rifft~` in a feedback loop, lowest; `p244g_frampsilent` inf), libpd mode 2 of 14 rows inf (`p244a_rfftosc`, `p244g_frampsilent`), the three `framp~` rows 144.78 .. 147.03 dB (below), the other nine 176.94 .. 324.68 dB (an ulp of a result that cancels to near zero, as for `fft~`); kernel tests: `rfft~` / `rifft~` against a naive f64 DFT at 64 and 1024 points, binary64 >= 200 dB, binary32 >= 130 dB, and `framp~` bit for bit against Pd's loop. A patch that holds a `framp~` keeps binary64 transforms in pdlang mode (`build_plan`: every `fft~` / `ifft~` / `rfft~` / `rifft~` of the patch, `-fprecision=single` aside), so the pdlang row for that chain equals libpd mode and is no deviation: `framp~` zeroes a bin where `pow <= 1e-19` or `\|detune\| > 2`, and a binary32 spectrum moves bins across those tests (a 777 Hz sine into `rfft~` -> `framp~`: 4.31 dB on the frequency outlet, a 200 - 6000 Hz `line~` sweep: 18.98 dB, the same patches in libpd mode 145.81 .. 147.68 dB; with the transforms forced to binary64 in pdlang mode the same rows are identical to libpd mode's, the frequency outlet inf). The five further rows `p244n` .. `p244r` (`p244n_twotone` has no `framp~` and stays binary32, 137.98 dB; the four `framp~` rows 145.81 .. 190.14 dB in both modes, the frequency outlet inf) hold it. `framp~` alone (`p244m_frampdirect`, two oscillators into it) is 144.78 dB in both modes: libpd.a's `-ffast-math` build of `sigsqrt_perform` (`src/d_math.c:295`, which `framp~` runs over its first half) is vectorised with `rsqrtps` and a Newton step, so 808 of 48128 samples of the amplitude outlet differ by one binary32 ulp from the IEEE square root pdlang emits; the frequency outlet is inf | third-octave band difference 0.000 dB on every row (`pdref.py`'s `spectrum_report` over the plibpd renders, 4096-point Welch), the spur levels equal to 0.03 dB and the harmonic levels equal on the tonal rows (`p243b_roundtrip`: H2-10 at -156 dBc, below binary32's floor, 1.02 dB apart); the same on the 14 further rows (0.000 dB on every row; `p244h_gain` H2-10 -163 / -155 dBc) | SER >= 136.99 dB bounds the phase difference by 10^(-136.99/20) = 1.41e-7 rad on every row (1.37e-7 rad at 137.26 dB on the 14 further rows) | `tests/cases/blockunit.mk` holds each pdlang-mode row's `snr` bar (its dB rounded down to 0.01, at least 120) and `tests/deviations.tsv` its `fft-float` line; plibpd and pdref gate rows: none (no corpus row holds an FFT-family object) |
| `minmax-nm` (the Cortex-M7 has `vmaxnm` / `vminnm`, and Pd's compare-and-select there is a `vcmp` / `vmrs` / `vsel` chain: Wavefolder on the M7 pedal measured more than twice libpd's cycles against the `maxnum` form) | `max~` / `min~` / `clip~` (`Signal::PdMax` / `PdMin` / `PdClip`, `eval.rs`, gated by `faster_kernel(FasterKernel::MinmaxNm)` in `resolve.rs`): libpd mode's compare-and-select, Pd's `f > g ? f : g` / `f < g ? f : g` (`src/d_arithmetic.c`) with its operands in the order libpd's `-ffast-math` objects take them (two signals `r > l ? r : l`; a scalar right operand `l > k ? l : k`: the argument, or the floats sent to a right inlet with no signal connected, which Pd's `any_binop_dsp` runs through the scalar routine too) and `CLIP_DO` as libpd's `-ffast-math` `clip_perform` orders it, `lo <= f ? (f < hi ? f : hi) : lo` (`src/d_math.c`), with `nnan nsz` on each compare and select, so LLVM picks the target's own min / max where it has one: Cortex-M7 `vmaxnm` / `vminnm`, x86-64 `maxss` / `minss` (`maxps` / `minps` vectorised), wasm32 `f32.max` / `f32.min`; on the Cortex-M4 (no min / max instruction) it stays a compare and a select, never a libm call. A `clip~` with constant bounds in order tests the lower bound on the inner select (`lo <= min(f, hi)`, the same for every non-NaN input), so its outer select is one max that LLVM cannot merge into the arithmetic after it (Wavefolder's `clip~ 1 100 -> *~ -1 -> +~ 1`), on every target with a float min / max instruction (the Cortex-M7, x86-64, arm64, wasm32: `compile::has_float_min_max`, which the driver sets from `--target` and `-mcpu=`). On the Cortex-M4F (`-mcpu=cortex-m4` or no `-mcpu`) such a `clip~` keeps libpd mode's unflagged compare-and-select: with the flags, reordered or not, LLVM makes its selects a min and a max, each a compare of its own there, where libpd mode's compares of one input are shared by the `clip~` that read it (Wavefolder's process function: 23 `vcmp` / `vmrs` pairs flagged, 17 unflagged as libpd mode's, sample loop 137 against 125 instructions; the pedal measured 31,130 against 24,203 cycles per block). A `clip~` with equal constant bounds is the bound for every input in Pd and keeps libpd mode's unflagged IR, which LLVM folds to that constant. The value differs from Pd's only where a NaN or a signed zero reaches the object: the flags let LLVM assume neither, so a NaN input gives an unspecified value (natively `clip~` gives `hi` for a NaN where Pd gives `lo`; `max~` / `min~` natively still give Pd's value) and a zero's sign may be either. libpd mode keeps the unflagged IR on every target (its objects unchanged byte for byte), hvcc mode keeps `llvm.maxnum` / `llvm.minnum` | native: every row that holds one of them is bit-identical to the build without the flags: the 16 gated plibpd rows with a `max~` / `min~` / `clip~` (Wavefolder, Kick_Drum, 5_oscillator, the Fascination rows, PD_Phaser, ...: 0 rows moved, Wavefolder inf), the pdref corpus (0 rows fell or moved in either pd mode), the `tests/cases/maxnm.mk` ordinary-input rows (`pmx_g` .. `pmx_i`, exact) and the existing NaN / signed-zero rows `p346*` (exact); one row differs, `p348a_nan` (a NaN into `clip~`) | unchanged (no row with an ordinary input moved) | unchanged | none below exact: `tests/cases/vanobj.mk` `p348a_nan` (a NaN into `clip~`) and the NaN and signed-zero rows of `tests/cases/maxnm.mk` (`pmx_a` .. `pmx_f`) and `tests/cases/maxmsg.mk` (`pmxm_a`, `pmxm_b`, `pmxm_c`, `pmxm_e`: messages on the right inlet) run in libpd mode only, where Pd's value is kept bit for bit |

The bar holds per kernel, not per patch. Each deviation meets it where
it is measured, at the deviating kernel's own output, but a patch that feeds a deviating kernel's output back into its own
input, frame after frame, amplifies the difference, and its output may fall far below 90 dB vs libpd although every kernel in
it meets its bar. euclidean_patterns1 (FFT corpus) is such a patch: its phase vocoder feeds its phase back from frame to frame
(`tabsend~` / `tabreceive~`) through `vd~` and the transforms, so `vd-float` (164 dB at the `vd~` outlet) and `fft-float`
(137-148 dB on the transform rows) compound: the patch renders 25.77 dB vs Pd in pdlang mode and 139.24 dB in libpd mode
(the driven-library leg's first channel). This is accepted as it is: no code change, no per-patch opt-out and no flag. Such a patch is judged in libpd
mode, and `-fcompat=libpd` is the exact mode for it; pdlang mode's bar is the kernel's.

What a 1-word `osc~` does where its step has low bits (below sr/512: 93.75 Hz at 48 kHz, 86.13 Hz at 44.1 kHz): the
oscillator runs at a slightly wrong frequency, forever. Pd's step has 11 bits below 2^-32 cycles there (`steplo`,
0-2047); the 1-word step drops them, so the tone is slow by `sr * steplo / 2^43` Hz (at most 11 µHz at 48 kHz) and its
phase falls behind libpd's without bound (about 2 degrees in 10 minutes). It shows in FM, where a slow modulator's
phase error moves the carrier, and in filters whose centre a slow `osc~` sweeps. Such an `osc~` runs `libpd` mode's
exact kernel, so none of this happens in a build whose host keeps sr <= `--max-sample-rate`: the 1-word kernel runs
only where its step has no low bits at every such rate, and there it is `libpd`'s exactly. `-fcompat=libpd` keeps Pd's
43-bit phase on every `osc~`.

How the choice is made (`crates/pdlang-codegen/src/lower/build.rs`, `crates/pdlang-codegen/src/lower/kernels.rs`): the sample rate is a run-time value
(`pdlang_init`), so the compile-time test uses the largest rate the build is for, `--max-sample-rate` (96 kHz native, 48 kHz
ARM). Pd's step in 2^-43-cycle units is the f32 `x43 = f * conv43`, `conv43 = (float)(1/sr) * 2^43`; it only grows as sr
falls, and an f32 of magnitude >= 2^34 is a multiple of 2^11, so `|x43(max_sr)| >= 2^34` means no low bits at any sr up to
max_sr, and hvcc's truncation `(int)(in * f2sc)` equals Pd's rounding there. Checked with both the f64 and the f32
reciprocal of max_sr, and below 2^62 (the init-time i64 conversion). A slot that passes, with nothing in its left inlet, is
listed in the module's named metadata `pdlang.pd_osc_1word` (one node per `osc~`, its node index), which the kernels read;
it is narrower than the exact-step rule at a host rate below max_sr (at 48 kHz on a native build, a constant `osc~` between 93.75 and 187.5 Hz runs the
exact kernel, with the same output). The slot layout (`PD_OSC_WORDS`) is unchanged. A queue-driven `osc~` has the
low-11-bit step cell in pdlang mode too (`pd_osc_lo_mode`), so such a patch's ctx is `libpd` mode's size.

## Abstraction search order differs by mode (parser, intended)

This is a hvcc-vs-pd-modes parser divergence, not a libpd-vs-pdlang kernel deviation, so it has no row in the table above.
The order in which `-I <dir>` / `declare -path` folders are searched for an abstraction `C.pd` is kept per mode:

- `hvcc`: hvcc's `-p` list, searched LAST first (the last `-I` wins). A root `declare -path D` is joined to the root file's dir only.
- `libpd` / `pdlang`: Pd's global path, searched in order (the first `-I` wins). A root `declare -path D` with no `D` beside the root
  falls back to the first `-I` dir holding `D`.

So the same patch on the same paths can load a different file for a duplicated abstraction in hvcc mode than in the pd modes.
Source quotes: `docs/DESIGN-parser.md` section 2.20. Pinned by the unit tests `two_include_dirs_hvcc_last_wins_pd_modes_first_wins`
and `declare_path_relative_to_include_in_pd_modes_only` (`crates/pdlang-front/src/pdtree/incpath_tests.rs`).

The pd modes do NOT implement Pd's full canvas-local order (section 2.20, "Not modelled"): Pd searches a canvas's declared dirs before
its own dir, does not search the root file's dir from inside an abstraction, and honours an abstraction's own `declare -path`.
Probes (no longer in the tree) show libpd and pdlang picking different files in each of the three cases.
Across the corpus, the OWL library and FascinationMachine no real abstraction load is affected (0 of 246 examined).
Pd's full canvas-local order is deferred: the three cases stay a known gap, not a permanent one, to be revisited when a
real input or user report hits one of them.

## `$0` (both pd modes)

Not a kernel deviation (`PDLANG_DEVIATIONS`): the front end's, the same in `libpd` and `pdlang` mode. Both pd modes count
`$0` as Pd does (`crates/pdlang-front/src/pdtree.rs` `Expander::expand`): the root canvas and its sub-patches are 1001, and
each user-abstraction instance takes the next number, depth first in file order. Pd makes a canvas environment, and so a
`$0`, for the root patch and for each abstraction instance only (`src/g_canvas.c` 495-506 at f009fd8d): a vanilla box is a
built-in and takes none, so hvcc's library cost (`HVCC_LIB_COST`, the `$0` numbers hvcc's library abstractions take) is not
counted. Pd's own number is `ce_dollarzero`, a counter over every canvas environment made since Pd started
(`canvas_getdollarzero`, `src/g_canvas.c:273-280`), so it starts from what the host loaded before the patch, and the k-th
instance is the root's number + k in Pd as in pdlang: the two differ by one constant per load. A root
`[loadbang] -> [f $0] -> [print]` beside two instances of an abstraction holding the same prints 1001, 1002 and 1003 in both
pd modes, 1003, 1004 and 1005 in the compliance suite's libpd host, and 1001, 1005 and 1009 in hvcc mode, where each
`loadbang`, `f` and `print` takes a number of hvcc's counter. A host names a `$0` receive by pdlang's expanded name (`1002-x`), which it finds in
`pdlang_param_info` (docs/DESIGN-host-abi.md section 4). A `$0` inside a name (a delay
line, a signal bus, a send / receive, a table) only makes the name unique to its canvas, and such a patch matches libpd exactly
(`tests/cases/dollar0.mk`, the `pdz` rows: two abstraction instances with their own lines, the root canvas's names in a
sub-patch as the Patch Library's Pluck has them). A box that uses the number itself (`[f $0]`, `[symbol $0-x]`,
`[print $0-x]`) gets the `dollar-zero-value` warning (docs/CLI.md "Warnings"), and its output differs from Pd's by that
constant (the `pdzv_f` rows: audio exact, print `a: 1001` vs Pd's `a: 1003`). hvcc mode's `$0` is hvcc's own counter: no warning.
A message box's `$0` is what Pd sends there, 0 (a message box evaluates with no current canvas, `src/m_binbuf.c:726`),
in libpd and pdlang mode, on the static schedule and the run-time queue: `[$0 7(` sends `0 7`, `[symbol $0-x(` sends
`symbol 0-x`, a `;` part's receiver `$0-r` names `0-r`, and a symbol that also holds a `$N` (`$0-$1`) is realised with 0
for `$0` where dollar symbols are (the static schedule; the queue refuses it). This is Pd's own value, so no warning
(`tests/cases/msgdollar0.mk`, the `pmd0` rows). hvcc mode keeps its refusal.

## `clone` (both pd modes)

Not a kernel deviation (`PDLANG_DEVIATIONS`): the front end's, the same in `libpd` and `pdlang` mode. The loader expands a
`clone` into a `[pd]` sub-patch of its instances and a router of vanilla boxes for its control ports
(`crates/pdlang-front/src/pdtree/clone.rs`, `docs/DESIGN-clone.md` 3.2). A signal inlet reaches every instance and a
signal outlet is the instances' sum, added in Pd's instance order by a `[+~]` chain (`docs/DESIGN-clone.md` 3.4, 3.5;
the `p378` rows and `p369j_sig2`: exact vs libpd, both pd modes; a message an instance sends through its `outlet~` is
refused as through any sub-patch's). A message the router delivers is delivered as
Pd's `clone` delivers it (the `p369` rows of `tests/cases/clone.mk`: inf dB and line-exact vs libpd, both pd modes);
where Pd drops a message, so does pdlang, and two things differ:

| Deviation | Pd | `libpd` / `pdlang` mode | Pinned by |
|---|---|---|---|
| `clone-errors` | a message with no instance number (a bang, a selector other than `all` and the clone's methods), or with a number out of range, posts `error: clone: no instance number in message`, `error: clone: instance number <n> out of range` or `error: clone-inlet: no method for '<sel>'` (src/g_clone.c:73-89) | the message is dropped with no post | the rows `p369b_msgs`, `p369c_start1`, `p369n_inlets2` (`trace-except` those posts) |
| `clone-fraction` | a fractional instance number is cast to an int (`1.7 5` reaches instance 1, `-0.5 5` instance 0; src/g_clone.c:80) | `route` matches whole numbers only: the message is dropped with no post | the row `p369r_frac` (`trace-except` Pd's lines of the fractional numbers) |

The `$0` of each instance is its own and counted as any abstraction instance's (the section above). `all`, `next`,
`this` and `set` are lowered, `all bang ...`, `next bang ...`, `this bang ...` and a bare `all list` / `next list` /
`this list` too (rows `p376*`; a `bang` with arguments reaches the instances as the bang Pd's first receiver takes it
for, as every box in the pd modes takes one, rows `p377*`), unless a message box wired into the clone also sends the
bare method or another box is wired to it; a message box wired into the clone
that sends one of those, `fwd`, `resize`, a bare `set` or `set <symbol>` is refused by name (`docs/DESIGN-clone.md`
section 2); the same message made at run time (a `$1` selector, a `[list]` built message) cannot be seen and is
dropped, where Pd acts on it.

## Static capacities (both pd modes)

Every mode is static: one fixed, host-allocated ctx, no allocation inside an object. Where Pd grows a buffer without bound, `libpd` and `pdlang` mode hold a compile-time
capacity, and a write past it is a known deviation from Pd, listed here. These are not `pdlang`-mode kernel deviations
(`PDLANG_DEVIATIONS`): both pd modes have them, and a patch that stays under the capacity matches libpd exactly.

| Deviation | Object | Pd | `libpd` / `pdlang` mode | Pinned by |
|---|---|---|---|---|
| `vline-cap` | `vline~`'s segment list (control/vline.rs `vline_cap`, docs/DESIGN-vline.md) | the list of pending segments is unbounded (`t_getbytes` per segment, `src/d_ctl.c:339`) | a ring of `cap` segments per box, `cap` the most local messages of any message box wired straight into its left inlet and at least 32 (`VLINE_MIN_CAP`); an insertion that would keep `cap` segments before the new one drops the new segment (the list is unchanged, the right inlets still reset), and the box's first drop posts `vline~: segment list full, segment dropped`; Pd posts nothing and keeps the segment. A box that never holds more than `cap` pending segments is Pd's (the `pvl_*` rows, inf dB and line-exact vs libpd) | `control/vline_tests.rs` `an_insertion_past_the_cap_drops_the_new_segment`, `the_cap_counts_a_message_box_s_segments`; the `pvl_cap` row (42 segments pending at load, the 33rd and later dropped; they start after the render, so the audio is exact and only the post differs, no `trace` check) |
| `text-line-cap` | a `text` written at run time (`text set` / `insert`, `text define`'s `set` / `addline`; control/text.rs `TEXT_LINE_CAP`, `--text-line-cap=<n>`) | the binbuf grows (`binbuf_resize`) | at most `n` lines per text (`--text-line-cap=<n>`, 1..1024, default 64; state cells and code grow linearly with `n`): a write that would make line `n` + 1 (an `insert`, a `set` past the end, an `addline` / `set` line) does nothing, and the first such write of the text posts `error: text NAME: line capacity <n> full: write dropped`; Pd posts nothing and keeps the line. A text that never holds more than `n` lines is Pd's (the p199 probes at the default, inf dB and line-exact vs libpd; probes at `--text-line-cap=128`, inf dB and line-exact vs libpd) | `control/text3_tests.rs` `a_write_past_the_capacity_is_dropped_and_posted_once` (70 inserts: 64 lines, one post), `a_smaller_capacity_drops_the_write_past_it_and_posts_once`, `a_larger_capacity_holds_lines_past_the_default`; `control/text5_tests.rs` `a_sequence_and_a_search_reach_a_line_past_the_default_capacity`; the default-cap overflow is not a row of `tests/cases/vanobj.mk` (it differs from libpd by design) |
| `bag-cap` | `bag` (control/bag.rs `BAG_CAP`) | the list grows without bound (`bag_newelem`) | at most 32 elements per bag (36 queue cells and a few hundred statements per send; a fixed constant, no option): an add that would make element 33 (a float with a nonzero velocity, not a unique duplicate) does nothing, and the first such add of the box posts `error: bag: capacity 32 full: element dropped`; Pd posts nothing and keeps the element. A removal frees a slot. A bag that never holds more than 32 elements is Pd's (the p245 probes, inf dB and line-exact vs libpd) | `control/bag_tests.rs` `a_full_bag_drops_the_adds_and_posts_once` (35 adds: 32 elements, one post), `a_removal_makes_room_after_a_full_bag_dropped_an_add`; the overflow is not a row of `tests/cases/vanobj.mk` (it differs from libpd by design) |
| `poly-cap` | `poly` (control/poly.rs `POLY_CAP`) | the voice count is any int (`poly_new`) and a `resize` changes it at run time | at most 16 voices per poly (`8 + 3n` queue cells, about 14 statements per voice for a note on, `stop` one flush per voice; a fixed constant, no option): `poly N` with N past 16 is refused by name when the plan is built (the count is a creation constant), and `resize` is refused by name. The serial counter is the queue's f32: exact to 2^24 notes and flushes, then it stops advancing (the lowest vacant index wins ties) and the box's first float after that posts `error: poly: serial counter past 2^24: voice order approximate`; Pd's counts to 2^32. A poly within both is Pd's (the p275 probes, inf dB and line-exact vs libpd) | `control/poly_tests.rs` `a_voice_count_past_the_cap_is_refused_by_name`, `resize_and_every_other_message_the_poly_has_no_method_for_are_refused_by_name`, `random_streams_follow_pds_poly_on_voice_counts_up_to_the_cap` (16 voices); the serial limit is not a probe (2^24 messages) |
| `delay-pool-cap` | a `pipe` (or any run-time queue delay) whose pending count no rule bounds by the pool cap (256 by default; `--max-pending-messages=<n>`, 1..4096, docs/CLI.md): fed by `env~`, a host receive or a chain without a timing rule, or proven above the cap (control/build_queue.rs `bq_delay_bounds`, `QDelay::capped`, pipebound.rs `pd_delay_slots_max`, its default `PD_DELAY_SLOTS_MAX`) | `pipe` keeps any number of pending messages (`pipe_list` allocates a hang per message) | the box keeps a pool of exactly the cap's pending messages (that many queue slots, below 8 too, and one posted-flag cell): a schedule into a full pool is dropped, and the first drop of the box posts `error: pipe: pending capacity <cap> full: message dropped` (256 by default); Pd posts nothing and keeps it. A count proven at most 8 is never capped, at any cap. A delivered message frees its slot. The compile prints one `pdlang: warning:` line per capped box, naming the box, its node and the cap (`QueuePlan::capped_warnings`). The cap is the last resort: a patch whose queue builds without it (with its in-patch-sent receives as host receivers, or without them) keeps that plan unchanged. A delay a rule bounds by the cap keeps its proven pool (no warning); a flushed delay is never capped (it keeps its refusal); hvcc mode caps such a delay at hvcc's own 8 slots instead, dropping silently (no post) as hvcc's `__delay` built without asserts does (`QDelay::silent_cap`, docs/DESIGN-delay.md section 11). The loadbang-only static timed path (control/timed.rs) has no cap in the pd modes: a delay there keeps every pending message, as Pd's does; in hvcc mode a schedule into its 8 full slots is dropped silently and the box gets this warning too (`TimedPlan::capped_warnings`; docs/DESIGN-control-runtime.md section 13 "A full delay"). A pipe that never holds more than the cap is Pd's (the p299 probes, inf dB and line-exact vs libpd). Why 256: on an OWL Genius (a device run) TralfamadorianDelay overflowed a cap of 64 after about 3 s and did not overflow 256 in 30 s; a native C host does not reproduce that load (at every pot / button setting the pipe never fills in 30 s), and its object bytes are about flat in the cap | `control/sprayloops_tests.rs` `a_full_pool_drops_and_posts_once` (a pipe 1000 behind a 1 ms metro: one post, at the 257th tick), `unbounded_pipes_are_capped_in_pd_modes`, `a_cap_of_4_keeps_4_and_drops_the_5th`, `a_cap_of_256_keeps_256`, `a_proven_bound_below_the_cap_keeps_its_pool`; `lower/delay/sprayloops_tests.rs` `compiled_capped_pool_drops_as_the_reference_run` (the compiled queue's trace is the reference run's), `compiled_pool_keeps_the_flag_cap` (at caps 4, 64 and 256); the overflow is not a row of `tests/cases/vanobj.mk` (it differs from libpd by design) |
| `message-depth` | a synchronous message loop or procedure that nests outlet calls (the run-time queue's counted loops, control/qsim.rs `QSim::outlet_guard`; `--max-message-depth=<n>`, 1..1000, docs/CLI.md; `PD_STACKITER`, `PD_STACKITER_ARM`) | an event's outlet call that would be its 1000th nested one sets `overflow`: it and every later outlet call of the event post `error: stack overflow` and deliver nothing until the event's outermost outlet call returns (`STACKITER`, `stackcount_add`, src/m_obj.c :357-387, :572-583) | the same rule at `n` nested calls: Pd's 1000 by default (no deviation), 128 by default for `--target=thumbv7em-none-eabihf`, so on the device a loop stops with Pd's post at the 128th nested outlet call. Why: each nested level of such a loop is a native call of its procedure function, and on thumbv7em one is 224 to 456 bytes (each `pdlang_q_r<n>`'s prologue, docs/DESIGN-control-runtime.md 100.3 "Native stack": `msgloop-karl` 224-240, `msgloop-karlk` 352, `msgloop-tgl` 256-456, `msgloop-ureent` 368, `msgloop-deept` 272). A level is at least two outlet calls, so 128 allows at most 64 levels, at most 64 x 456 B = 29 KB (`msgloop-deept`, 4 calls a level: 32 levels, 8.7 KB), where Pd's 1000 allows 500 levels, 228 KB, past OWL2's whole patch region (`owl2.ld`: `_estack` at `PATCHRAM` + 80K). Counted where today's 1000 is counted: a loop-free chain is not (it recurses no deeper than its boxes, at most `MAX_DEPTH` 256), so under a limit below 256 such a chain past it delivers where Pd would post. With no flag a native or wasm32 build is byte-identical to one before the option. hvcc mode accepts the flag and ignores it (hvcc's C recursion has no limit; a capped hvcc mode is not built) | `control/stackiter_tests.rs` `max_message_depth_moves_the_limit` (msgloop-deep, -deept, -deepn and a counted `until` of 2000 at 128, 65 and 1000, on the reference machine); `driver/msgdepth_tests.rs` (msgloop-deep's IR: 8 tests of the limit at 1000 native, 128 thumbv7em, the flag on either; none in hvcc mode); `driver/opts.rs` `max_message_depth_is_parsed`; rows `msgloop-deep` / `-deept` / `-deepn` / `-subcnt` (native, Pd's 1000) |
| `queue-targets-cap` | the run-time control queue's dispatch targets (control/params.rs `MAX_QUEUE_TARGETS`, 1024; control/qsim.rs `QSim::target`, `targets_full`): one per delay box and message shape (a `metro`, `delay`, `pipe`, ... and each message shape it schedules), per host receiver and float count, per `env~` / `snapshot~` / `threshold~` / `tabplay~` / `bang~` outlet and per external clock; a `clone`'s instances each take their own (docs/DESIGN-clone.md 3.7) | a patch holds any number of clocks and receivers | a patch whose queue would need a 1025th target is refused when the plan is built, at the box that needs it: "the run-time control queue would need more than 1024 dispatch targets (one per delay and message shape, host receiver and float count, env~ / snapshot~ / threshold~ / tabplay~ / bang~ outlet and external clock)" (control/host.rs `QUEUE_TARGETS_REFUSAL`; a fixed constant, no option; a host receiver is charged one target per float count, and a plan may instead leave its in-patch-sent receives out of the host receivers, docs/DESIGN-host-abi.md). A `clone` of 1023 instances with one `metro` each builds, 1024 do not; a loadbang message takes no target; no table or context is sized by the bound | rows `p379e_m256` (`clone -s 1 p379_gr 256`, exact vs libpd), `p379a_g50` (50 instances, exact vs libpd); `control/qsize_causes_tests.rs` (the text's number is `MAX_QUEUE_TARGETS`) |

## Host receivers (every mode)

Not a kernel deviation (`PDLANG_DEVIATIONS`) and not a capacity: a choice of the public driver's interface, the same in
`hvcc`, `libpd` and `pdlang` mode.

| Deviation | Object | hvcc / libpd | the public driver | Pinned by |
|---|---|---|---|---|
| `host-receive` | a plain `r` / `receive` (no extern attribute, no MIDI input name, not a value GUI's receive nothing sends to; control/host.rs `plain_host_recvs_all`, `--host-receive`) | hvcc and libpd let a host address any connected receive (hvcc's receiver switch, libpd's `libpd_float` to any bound name) | pdlang does so only for the names listed (`--host-receive=<name>,...`) or with `--host-receive-all`. Any other connected receive is internal: one with an in-patch sender has no `pdlang_send` target and no `pdlang_param_info` entry; one with none never fires, warned `unexposed-receive`, and is compiled as a comment box, and so is each control box only such receives feed (directly or through each other; control/host.rs `without_unexposed_recvs`): a signal box below one keeps that inlet unconnected and takes its creation argument, as in Pd. The patch's own behaviour is unchanged; only the host's entry points differ. The `render-emit-*` commands (the harness) take the same rule; a harness row whose host messages address plain receives, a probe that keeps an idle receive to stay on the run-time queue, and every row compared with hvcc pass `--host-receive-all` | `driver/tests.rs` `attributed_midi_and_host_fed_gui_receives_are_host_entries`, `named_receives_and_host_receive_all_are_host_entries`, `an_unexposed_receive_never_fires_and_has_no_entry`, `an_unused_host_receive_name_warns_and_the_w_flags_apply`; `lib.rs` `render_emit_takes_the_public_receive_rule`; `control/unexposed_chain_tests.rs`; pdlang-codegen `lib.rs` `an_unexposed_receives_chain_compiles_as_comments` |
| `host-send` | a plain `s` / `send` (no extern attribute, no MIDI output send) or a `;` part to a name `--host-send=<name>,...` lists (control/host.rs `named_host_sends`) | hvcc has no such flag: only an extern send (`@hv_param`, ...) calls its send hook; libpd delivers a message to a name the host bound (`libpd_bind`) beside the patch's receives | pdlang calls `pdlang_host_send` with the name's type-5 entry for each message such a send makes, before the in-patch receives, as libpd's bound receiver (bound after the patch's, so first in Pd's bind list) gets it, and in hvcc mode as for an extern send; a message sent while the patch loads (a loadbang's) reaches the host too, as a receiver the host binds before the open gets it (in Pd that one is after the patch's receives in the bind list, so a load-time message to a name a receive of the patch also binds reaches that receive first; pdlang calls the host first then too). A bang or 1 to 4 floats; any other message is refused at compile time. Without the flag nothing changes. A name no send uses warns `unused-host-send` | rows `phab_hsend`, `phab_hsfed` and `phab_hsmsgf` (load-time sends) (libpd, pdlang; `tests/oracle/libpd_hostsend.c --sends` binds the names before the open and again after it); `lower/host_output_tests.rs` `host_send_flag_calls_the_hook_with_the_names_entry` (hvcc, pdlang); `driver/tests.rs` `host_send_names_a_plain_send_and_an_unused_name_warns` |
| `host-kind-refused` (libpd and pdlang mode) | a host receiver's message kinds past floats: a bang today (docs/DESIGN-host-abi.md sections 2 and 5) | libpd's `libpd_bang` (and `libpd_symbol`, `libpd_message`) to a bound name always delivers: the receive passes the message on, and a box with no method for it posts "no method for ..." | a receiver takes a bang only where its bang arm compiles on the run-time queue; where it does not, the arm is left out and `pdlang_send` answers 0 at the call (the entry's kind mask) and nothing runs, where Pd would deliver the bang. In a census of 64 boxes behind an `@hv_param` receive in pdlang mode, every box whose float arms compiled took the bang (33 boxes in its second round), so no patch is known to hit it. A receiver that reaches a region `switch~`'s flag (a host-only `[r sw]` into a `switch~ N` that reblocks its canvas) is built no bang arm at all, its floats kept: Pd's bang runs the canvas once, off the tick grid (`block_bang`, src/d_ugen.c:276-296 at f009fd8d), which the region does not model (docs/DESIGN-block-unit.md 9.3 SW2) | `control/hostrecv_tests.rs` `a_bang_arm_that_fails_is_left_out` (a test fault), `pd_modes_give_every_host_receiver_a_bang`; pdlang-codegen `lower/abi/send_index_tests.rs` `pd_modes_take_a_bang_by_mask`, `a_region_switch_receive_takes_no_host_bang`; `tests/cases/hostabi.mk` `phab_h3bang`; `tests/cases/swreblock.mk` `psrb_bang24`, `psrb_bangon` |
| `host-atom-cap` (every mode) | a host message of more atoms than `--max-host-atoms=N` (1..12, default 4) takes, or one with a symbol after its first atom (in hvcc mode: a typed element list with a bang or symbol element) past 4 atoms (docs/DESIGN-host-abi.md section 3) | libpd's `libpd_list` / `libpd_message` and hvcc's `hv_sendMessageToReceiver` deliver a message of any length | `pdlang_send` answers 0 and nothing runs; a receiver's dispatch has one arm per message shape it takes, so the cap bounds its code and each queue node's payload (N + 1 words). Within the cap every message is delivered as Pd and hvcc deliver it | `crates/pdlang-codegen/src/lower/abi/send_index_tests.rs` `max_host_atoms_takes_a_selector_past_4_atoms`; `tests/cases/hostabi.mk` `phab_list6` (N = 8, every mode) and `phab_list6d` (the default: its 6-atom events refused) |
| `host-list-first-float` (libpd and pdlang mode) | a host list into the main inlet of a class without a list method, in a build with `--host-atoms=float`, or into a `lop~` that also gets `clear`, or an `fexpr~` that gets a method from the same source (docs/DESIGN-control-runtime.md section 27 item 9) | Pd's `obj_list` sends atoms 2.. to the inlets 1.., then atom 1 to the main inlet | the main inlet takes the list's first float and the others are lost: `lop~` and `fexpr~` with an `ignored-signal-message` warning that names the box, `--host-atoms=float` without one (it asks for the smallest object, for a host that sends single floats). An `[unpack f f]` in the patch sets each inlet. Every other host list is spread as in Pd | `control/desugar/mainlist_tests.rs` `a_host_list_beside_clear_into_lop_keeps_its_first_float_and_warns`, `a_host_list_beside_a_method_into_fexpr_keeps_its_first_float_and_warns`, `a_build_for_single_floats_spreads_no_host_list`; `tests/cases/hostlist.mk` `p392h_float` |

## Host GUI boxes (`-fhost-gui`, both pd modes)

Not kernel deviations (`PDLANG_DEVIATIONS`): where an editor build's box table (docs/DESIGN-host-gui.md, docs/STATE-ABI.md
"Host GUI input and display") does less than Pd's mouse, keyboard and display do on the same box. Without the flag none
of them applies. The rest of the mode's behaviour holds under the flag: a user action is a host message, so its timing
is `pdlang_send`'s (pdlang mode's `sample-clock` above: sample-accurate, where Pd's GUI acts between ticks).

| Deviation | Box | vanilla Pd (libpd) | pdlang under `-fhost-gui` | Pinned by |
|---|---|---|---|---|
| `gui-unlowered-box` | a listed box whose form the build lowers as without the flag: a `symbolatom` or `listbox` with a send or receive name (`control/hostgui.rs` `lower_listed_atom_boxes` takes only unnamed ones; a `listbox` fed in the patch and a `bng` with a send / receive name stay refusals of the build) | the box takes typed input and shows its value | `pdlang_gui_input` on it answers 0 and `pdlang_host_gui` never reports it; the compile warns `host-gui-box` with the box's index and id (`-Werror=host-gui-box` refuses the patch) | row `phg_dead` (`tests/cases/hostgui.mk`, libpd and pdlang: the warning, the refused input, the working floatatom beside it); `lower/abi/hostgui_tests.rs` `a_listed_box_without_its_target_or_display_entry_is_warned`; `driver/tests.rs` `host_gui_warns_of_a_listed_box_it_does_not_lower` |
| `gui-listbox-cap` | a `listbox` | `gatom_list` takes a list of any length | the host's list is at most `min(--max-host-atoms, 4)` atoms (`control/hostgui.rs` `LISTBOX_MAX`): one input arm per count and kinds of atoms (30 at 4), each compiled for its kinds; a longer list is refused (0) | row `phg_atoms` (5 atoms refused); `lower/abi/hostgui_tests.rs` `the_atom_boxes_take_symbols_and_lists_and_a_knobs_float_is_clipped` |
| `gui-symbol-table` | a `symbolatom` or `listbox` given a symbol | any symbol (`gensym`) | a symbol the plan's symbol table does not name is refused (0), as `pdlang_send`'s, until the run-time symbol pool (docs/DESIGN-symbols.md section 5, S6); a patch names its symbols in a message box | row `phg_atoms` (`nope` refused); the same unit test |
| `gui-knob-loadbang` | ELSE's `knob` (not a vanilla class: [VANILLA-SCOPE.md](VANILLA-SCOPE.md) "Classes outside vanilla Pd that the pd modes lower") with its loadbang flag set (argument 27, `x_lb`) | `knob_loadbang` outputs the knob's value at load (ELSE `Source/Control/knob.c:2242-2245`) | the flag is not read (`control/hostgui.rs` reads the knob's range, its load value and its infinite mode only): the knob does not output at load; its first report still shows the load value | none: the GUI oracle does not load ELSE, so the knob has no row (by inspection of the lowering) |

## MIDI output values (both pd modes)

`noteout`, `ctlout`, `bendout`, `pgmout`, `touchout`, `polytouchout` and `midiout` end in the host sends of hvcc's
abstractions (`__hv_noteout`, ...: type-5 entries, docs/DESIGN-host-abi.md section 4) in every mode, with the same send
names and value order. hvcc mode expands hvcc's abstractions verbatim, which pass each value on as it arrives. The pd
modes expand their own copies (`control/libs.rs` `PD_LIB_NOTEOUT` ...), which send what libpd's MIDI hooks receive
(Pd's `src/x_midi.c` `noteout_float` ... `midiout_list` and libpd's `src/s_libpdmidi.c` at f009fd8d): each value
truncated toward zero and clamped, a pitch, velocity, controller, value, touch or program to 0..127, a bend + 8192 to
0..16383 (the abstraction's form of the hook's -8192..8191), a byte to 0..255; a program `(int)(program - 1)`; the channel
`(int)(channel - 1)`, 0 below 0, past 65535 the hook's port field clamped to 4095 (65520 plus the channel's low four
bits). `midiout` sends one `__hv_midiout` message `<byte> <port>` per float atom of a list, in order, as Pd passes the
port with each byte: the port is `(int)(port - 1)`, 0 below 1, clamped to 0..4095 (the argument, or the last float
into the port inlet, which sends nothing); a symbol atom of a list is skipped, and a bang or a `symbol foo` sends
nothing, with no post. A message with another selector (`foo 1`, `foo`) sends nothing and posts Pd's error `midiout: no
method for 'foo'` (`pd_defaultanything`, src/m_class.c). The port inlet is Pd's float inlet: a float or a one-float
list (`list 7`) sets the port, and any other message posts `inlet: expected 'float' but got '<sel>'` (`inlet_wrong`,
src/m_obj.c) and keeps the port, `<sel>` being `symbol` for a `symbol foo`, `bang` for a bang, `list` for a list of two
or more atoms (`list 3 4`, `3 4`, `list foo bar`; `pd_defaultlist`, src/m_class.c) and the selector of an anything
(`foo`, `foo 2`). Each post is the console's `error: ...` line, from the lib's `[print error]`; a host bang into a
receive feeding the port inlet posts too. Two shapes differ: the lib's `route` reads the empty list (`[list(`) as a bang
and a one-symbol list (`list foo`) as a symbol, as Pd's `route` does, so they post `'bang'` and `'symbol'` where Pd's
float inlet posts `'list'`. hvcc mode keeps hvcc's port send, `__hv_midioutport`, and refuses a symbol into
the port. Pinned by rows `pmido_*` (`tests/cases/pdmidi.mk`, against the MIDI oracle, which prints the midibyte hook's
port and Pd's posts; `pmido_sym`, `pmido_psym`, `pmido_pany`, `pmido_plist` the error posts), `control/midiout_tests.rs`
`pd_<class>_truncates_and_clamps`, `pd_midiout_sends_bytes_truncated_and_clamped`,
`pd_midiout_sends_the_port_with_each_byte`, `pd_midiout_skips_a_symbol_atom`,
`pd_midiout_posts_no_method_for_a_symbol_selector`, `pd_midiout_port_posts_inlet_wrong_and_keeps_the_port`,
`pd_midiout_port_posts_an_anythings_selector_and_keeps_the_port`,
`pd_midiout_port_posts_list_for_a_list_and_takes_a_one_float_list` and
`pd_midiout_port_empty_and_one_symbol_lists_post_bang_and_symbol`, and
`lower/host_output_tests.rs` `jit_equals_reference_midiout_and_user_sends`.

## A `*~` whose k is 0 (both pd modes)

A `*~` with k 0 and nothing connected to its right inlet (`[*~]`, `[*~ 0]`, `[*~ foo]`) is deleted by hvcc with its
connections (`InletOrder::dropped`, `lower/plans.rs`), so hvcc mode reads it as +0 into a `dac~` or the right inlet of
`+~ -~ /~ max~ min~ pow~` and refuses every other consumer. Vanilla Pd keeps the box: its unconnected right inlet reads
0 (`src/d_arithmetic.c` `times_new` / `times_perform` / `scalartimes_perform` at f009fd8d), so its output is `x * 0`,
-0 for a negative `x` and NaN for an infinite or NaN one. `libpd` and `pdlang` mode lower that product for every consumer
hvcc mode refuses (a left inlet, a filter, a `delwrite~`, a fan-in; `lower/resolve.rs` `resolve_edge`), and keep hvcc's
+0 for a lone connection into a `dac~` or such a right inlet: every static probe's `[*~ 0]` carrier into `dac~` is that
shape, so its upstream code is still dropped and no other row's IR moves. The two agree for every finite `x` (the
`dac~` adds into a zeroed output, so a -0 leaves as +0, in Pd too, and `a + -0`, `a - -0`, `max` / `min` with -0,
`a ^ -0` and Pd's `/~`, which outputs 0 for a 0 divisor, give `a`'s value either way); they differ for a non-finite
`x`: the kept +0 is 0 where Pd outputs NaN.

| Deviation | Object | Pd | `libpd` / `pdlang` mode | Pinned by | Evidence |
|---|---|---|---|---|---|
| `mulzero-kept` | a `*~` with k 0 and nothing on its right inlet whose one consumer is a `dac~` or the right inlet of `+~ -~ /~ max~ min~ pow~`, fed a non-finite signal | `x * 0`: NaN | +0 (hvcc's deletion) | `lower/binop_tests.rs` `deleted_mul_is_plus_zero` (an inf input, every mode); the product elsewhere: `pd_modes_mul_into_a_left_inlet_is_x_times_0`, `pd_modes_mul_of_inf_is_nan_and_a_fanin_adds_it`, `lower/pow_tests.rs` `pd_modes_mul_into_the_base_is_x_times_0`, rows `tests/cases/mulzero.mk` | `pmz_infd` (`[sig~ 1000] -> [exp~] -> [*~] -> [dac~]`): every one of its 48128 left samples is 0.0 in both pd modes where libpd's is NaN (`make try ... CHECK=exact`) |

## `int` of a NaN or of a value outside int64's range (both pd modes)

Pd's `int` / `i` outputs and sends `(t_float)(int64_t)f` (`src/x_connective.c:38-53` at f009fd8d, `pdint_bang`,
`pdint_float`, `pdint_send`). C leaves that cast undefined for a NaN and for |f| >= 2^63, so its value is the target's:
libpd as the image builds it (x86-64) computes it with `cvttss2si` + `cvtsi2ss` (`objdump -d` of `x_connective.o` from
`/opt/libpd/lib/libpd.a`: `pdint_float` at 0x40, `pdint_bang` at 0x60), which gives the integer indefinite, -2^63
(printed `-9.22337e+18`), for every such value. `libpd` and `pdlang` mode give that value on every target: the
template (`control/expand.rs` `pd_int_tmpl`) clamps the value to `c` in [-2^63, 2^63] with Pd's compare-and-select
`max` / `min` (`f > k ? f : k` gives the bound for a NaN), truncates it as `floor(c) + (c < 0) * (c != floor(c))` and
adds `(c < 2^63) * 2^64 - 2^64` (+0 in range, so 2^63 gives -2^63), and the `send` method computes the same on the
run-time queue (`control/qsim.rs` `pd_value_method_q`) and on the static schedule (`control/sim.rs` `pd_int64_cast`);
there is no bare `fptosi` (poison out of range) and no `llvm.fptosi.sat` (INT64_MAX / 0). hvcc mode keeps
libs/pd/int.pd, with no clamp.

| Deviation | Object | Pd | `libpd` / `pdlang` mode | Pinned by | Evidence |
|---|---|---|---|---|---|
| `int-cast-target` | `int` / `i` fed a NaN, +-inf or a value with \|f\| >= 2^63 (float method, bang, `send`) | the target's C cast: -2^63 on x86-64 (the oracle); a Pd built for AArch64 (`fcvtzs`, which saturates) gives 9.22337e+18 for a value >= 2^63 and 0 for a NaN; a 32-bit ARM Pd calls its runtime's float-to-int64 routine (`__aeabi_f2lz`), whose value there is that library's (neither run on an ARM Pd here) | -2^63 for every such value on every target, the x86-64 oracle's value | `control/pdint_tests.rs` `the_queue_gives_the_integer_indefinite_out_of_range_and_for_nan`, `the_static_schedule_gives_the_integer_indefinite_out_of_range`, `a_nan_through_the_float_and_send_methods_gives_the_integer_indefinite`; rows `tests/cases/pdint.mk` `pdint_r_big` .. `pdint_v_nanm` (exact + trace in both pd modes) | the rows' patches (1e30, -1e30, 9.3e18, -9.3e18 and a NaN through the float method and `send`, static, host-banged and `metro`-fed): line-exact vs libpd in both pd modes |

## C externals on the run-time queue (both pd modes)

`choice` and `avg~` are called as method calls from the run-time queue (`docs/DESIGN-externals.md` 1.2); their outlet runs the
downstream at once, depth first, as Pd's `outlet_float` does. These are the lowering's rows, the same in `libpd` and
`pdlang` mode, and none is a `PDLANG_DEVIATIONS` kernel deviation. Only `ext-heap-cap` makes the patch send something
libpd does not (libpd has no cap), so it is the one whose row (`p259z_heap_cap`, `tests/cases/externals.mk`) checks
the trace with that post left out (`trace-extra`); `ext-post` is carried by `p259d_print`.

| Deviation | Object | Pd | `libpd` / `pdlang` mode | Pinned by | Evidence |
|---|---|---|---|---|---|
| `ext-heap-cap` | a C external that allocates when a message arrives (`choice`'s `add` grows its template vector with `resizebytes`) | allocation never fails: `add` keeps every template | the ctx's C externals allocate from one heap the host gives at init (`pdlang_init_blocks`'s `heap`; `pdlang_init` places `pdlang_heap_size()` bytes, the compiler's minimum: each box's constructor, the constant messages the patch sends it and its descriptor's cap; `choice`: 16 + 16384 = 16,400 bytes, 44 bytes a template, so 372 templates). An allocation past it is not served: the heap the host gave was full. The message is dropped with one post per box, `pdlang: choice heap full (16412 bytes requested), message dropped`, and undone, so the box keeps the struct and the blocks it had (`choice`'s earlier templates stay, and a later `list` answers from them); nothing crashes. A host that gives more heap serves more | `p259z_heap_cap` and `pextlib_f_choice_heapfull` (`tests/cases/externals.mk`, both built with the minimum; a `[metro 1]` sends about 750 `add`s: the post at 372 ms, then `idx: 0` at 800 ms; the rows check the audio, `exact` vs libpd in both pd modes, and the trace with pdlang's post, which Pd does not make, left out: `trace-extra`, their `tests/deviations.tsv` lines); pdlang-else's `pel_hq_avg_size` (a run-time `size 4000` into `mov.avg~`, past the minimum of 864 bytes: dropped in its library build, `trace-extra`) and `pel_hq_avg_size_room` (the same patch given a heap of 32,928 bytes, `HOST_HEAP`: exact); `externals/extrt/extrt.c` `heap_alloc` | |
| `ext-post` | `post` / `pd_error` text of a C external (`choice`'s `print`) | one console line per call | the line reaches the host's print hook as a print labelled `pdlang_post` whose one atom is the line, at the dispatch's time; `plibpd.py` reads it back as the console line, so the trace is line-exact | `p259d_print` (3 lines, line-exact in both modes; `tests/host.c` writes a `pdlang_post` print as the console line) | `tests/cases/externals.mk` |
| `ext-no-reentry` | a feedback path from a C external's outlet back to the same instance through control objects | Pd recurses until its stack limit | refused at build time naming the class: `a message reaching a C external again from its own outlet ... is not lowered in libpd / pdlang mode` | `control/ext_q_tests.rs` `a_feedback_path_into_the_same_instance_is_refused_by_name` | |
| `ext-outlet-shape` | a C external that sends a message of a shape the queue does not build (a symbol, `anything`, a list, or a number of floats no arm of its connected outlet takes: ELSE's `sort` given a bang sends its last list again, whose length the queue does not keep across calls; a shape its descriptor's `outshapes` does not list, a symbol atom where its shape has a float included, a selector of an `(s)` shape the plan's symbol table lacks) out of an outlet | the message reaches the downstream | the message is dropped with one post `pdlang: <class> outlet <n> emitted a message of an undeclared shape, dropped`, once per instance (the runtime's, or `pdlang_ext_shape_drop` from the outlet hook); an outlet nothing is connected to stays silent; a connection from an outlet whose descriptor type is not `float`, `bang` or `list<N>` and that has no `outshapes` entry is refused at build time | `control/ext_q.rs` `PD_EXT_OUTLET_REFUSAL`, `lower/queue_gen/ext.rs` `ext_out_fn`; `choice` sends floats only; pdlang-else's `pel_ll_sort_drop`, `pel_fb_*` (`float2bits`' shapes, each matched by its selector) and `pel_s2a_*` (`symbol2any`'s `(s)` shape, its selector found in the table's sorted index) | |

A patch whose control externals have no signal inlet or outlet keeps the sample-accurate host messages of pdlang mode: no unit, no cut. The `p259o_host_float` row sends host floats at host block starts, which are tick starts, so it
shows the same in both modes; a message between ticks is delivered at its own sample in pdlang mode and at the next
tick start in libpd mode, as for every queue object (`sample-clock`). `avg~` has a signal inlet, so a patch with one is
a unit patch (a cut tick): its host messages arrive at the tick start in both modes (the `sample-clock` row's block
units sentence), which `p260o_host_bang` shows: a host float into `[r abang]` -> `[t b]` -> `[avg~]` is line-exact and
inf dB in both modes. `avg~` is a call target as `choice` is (its `bang`, its float outlet): the rows above hold for it,
and its downstream runs depth first from the call (`p260i_order_ab` .. `p260l_delay_chain_ba`).

## Inexact build flags

`-fmath=host` and `-fprecision=single` (in `libpd` / `pdlang` mode) make a build inexact: its output cannot match the
mode's reference bit for bit, by design. The rule:

* A build is named by its spec, `mode[+flag...]`. A spec with `fmath=host`, or with `fprecision=single` in a pd mode,
  is inexact; every other spec, the default build of every mode included, is exact. `hvcc+fprecision=single` is hvcc
  mode itself (hvcc mode is single precision).
* An exact build runs the exact gates of this document (the SNR cluster, the deviations above), unchanged. An inexact
  build never does: it runs only the tolerance leg, which compares its render with the default build of the same
  mode by `tests/tools/inexact/tolerance.py` (SER, max absolute / relative error, pitch error in cents, phase, spectrum)
  against per-kernel limits (`tests/tools/inexact/limits.tsv`). The default build never takes the tolerance path.
* An inexact build's kernels are not deviations: they are not listed in "pdlang-mode deviations" and need not meet
  90 dB against libpd; a pitch kernel is held to cents, an amplitude kernel to relative error.

The design (the leg's rows and references, the limits and their margins, `-fprecision=single`'s sites, CLI and build
steps) is [DESIGN-inexact.md](DESIGN-inexact.md). The measured kernels (`tests/tools/inexact/kernel_err.c`, 2^22 inputs
per domain, against Pd's double expression; `-fmath=host` with OwlProgram's kernels as the OWL host maps them,
`tests/tools/inexact/owl_hostmath.c`, on the firmware's table sizes and on OwlProgram's fallback tables):

| Object (domain) | `-fmath=host`, firmware tables (pow 2048, log 16384) | fallback tables (pow 64, log 256) | `-fprecision=single` |
|---|---|---|---|
| mtof~ (MIDI 0..127) | 0.303 cents | 9.39 cents | 7.3e-4 cents |
| ftom~ (8.18 Hz..12.5 kHz) | 0.0534 cents | 3.38 cents | 1.4e-3 cents |
| dbtorms~ (0..120 dB) | rel 1.75e-4 (1.5e-3 dB) | rel 5.4e-3 (0.047 dB) | rel 9.8e-7 |
| rmstodb~ (1e-5..10) | 2.7e-4 dB | 0.017 dB | 1.2e-5 dB |
| exp~ ([-10, 10]) | rel 1.75e-4 | rel 5.4e-3 | as Pd (rel 6.0e-8) |
| `expr~ pow($v1, 1.5)` ([1e-6, 1]) | rel 2.18e-4 | rel 8.2e-3 | as Pd (rel 6.0e-8) |
| `expr~ sin($v1)` ([-pi, pi]) | abs 1.9e-5 (CMSIS, no table) | abs 1.9e-5 | abs 3.3e-8 (Pd 3.0e-8) |

The firmware-table numbers are within 10% of a pedal measurement (mtof~ 0.30, ftom~ 0.05 cents, exp
1.7e-4) except pow, whose inner log is the log table on the device (DESIGN-inexact.md section 3).

## The OWL target and the device flags

The OWL pedal has no compatibility mode of its own. Its build is `pdlang` (or `hvcc`) mode with
`--target=thumbv7em-none-eabihf`, the two inexact flags and `-ffast-math`:

* **`-fmath=host`**: the object calls the host maths imports `pdlang_expf`, `pdlang_logf`, `pdlang_powf`,
  `pdlang_sinf`, `pdlang_cosf`, ... in place of inline libm / LLVM intrinsics. The host maps them: the OWL wrapper
  (OwlProgram `feature/pdlang`, `PdlangSource/PdlangPatch.cpp`) to `fast_*` / CMSIS with the tables loaded from
  firmware; another host to its own kernels or to libm. pdlang embeds no table data. DESIGN-owl-mode.md section 2.1
  measures each OWL kernel's error against libm, the spec of what the OWL wrapper's map produces. Gate: tolerance
  ("Inexact build flags" above).
* **`-fprecision=single`**: binary32 where Pd computes in double, in the pd modes (hvcc mode is binary32 already), so
  the Cortex-M4F, which has no double FPU, issues no soft-double `__aeabi_d*` calls for the moved kernels. Gate:
  tolerance; design in [DESIGN-inexact.md](DESIGN-inexact.md) section 5.
* **`-ffast-math`**: in hvcc mode the `nnan` flag on every `llvm.maxnum.f32` / `llvm.minnum.f32` call (`compile.rs`
  `mark_minmax_nnan`), so FPv4-SP computes max / min inline; the pd modes ignore it with a warning.

`-fcompat=owl` is a usage error whose note names this build:
`pdlang: error: invalid value 'owl' in '-fcompat=owl'`, `pdlang: note: the OWL build is -fcompat=pdlang or -fcompat=hvcc
with --target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math`.
