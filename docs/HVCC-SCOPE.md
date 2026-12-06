# What pdlang's hvcc mode compiles of what hvcc compiles (D7)

Cycle 162 (w3-hvscope, GOALS D7 step 1, G9), report-only then; gated in `full` since cycle 163 (D7 step 2). D7: every class of mainline hvcc's
`docs/reference/objects/supported.md` lowered in hvcc mode or listed with a backlog item, and hvcc's `tests/*.py`
passing native + wasm in hvcc mode, gated in `full`, except the tests hvcc skips or comments out and the D103
oracle-blocked ones, each listed. This page is the starting census and the order of D7's next steps. Measured on
project master b63cd4d7 + this branch (no `src/` change), the image `pdlang-ci:c31`, mainline hvcc v0.17.3
(`6fa166d`, the bind-mounted oracle checkout). Commands and wall times: `35ea9b65:harness/evidence/hvscope-cycle162/RESULTS.md`.

## 1. Method

**The class table** is the compliance suite's `hvscope` family (`tests/cases/hvscope.mk`, its probes
`tests/patches/hvscope/phvs_*.pd`, written by `harness/hvcc_scope.py --write`; tests/README.md): one row per object or
abstraction listed in supported.md's sections Message Objects, Signal Objects, Cyclone, Other externals and Supported
Abstractions (214 rows), each mapped to its suite row by a `# supported.md <row>, <section>: <name>` line, and
`make -C tests validate` fails when the mapped rows are not supported.md's (a new supported.md row fails the `tests`
leg until the generator writes its probe). Each row gets one typical probe:

| source of the box | rows | probe |
|---|---|---|
| vanilla Pd 0.56-5 creates it (`harness/forms/vanilla-0.56-5.tsv`) | 173 | `harness/forms/vanilla.py`'s args probe unchanged: its typical creation arguments and partners, a `[loadbang]` into a control box's left inlet, `[sig~ 1]` into every signal inlet, every outlet observed; ports as Pd reports them when it opens the box |
| one of Pd's extra abstractions (hilbert~, complex-mod~, rev1~, rev2~, rev3~) | 5 | the same probe, the abstraction files (copied unchanged from the pinned Pd archive into `tests/patches/hvscope/`, `tests/PROVENANCE`) next to it; `hilbert~`'s row is `tests/cases/hvhilbert.mk`'s `philbert_abs-hvcc`, which loads it |
| an hvcc library abstraction (pd2hv `libs/cyclone`, `libs/else`, `libs/heavy`) | 23 | the same probe shape, ports read from the abstraction's top-level inlets / outlets |
| an hvcc built-in binop (cyclone's `equals~` ... `notequals~`, pd2hv `PdBinopObject`) | 6 | the same probe shape, two signal inlets, one signal outlet |
| shipped by neither hvcc nor Pd (the ELSE library's `else/above` ...) | 7 | the bare box, unconnected |

Three deliberate deviations from vanilla.py's probe, each from supported.md or hvcc itself: `expr~ $v1+1` instead of
Pd 0.56's saved `expr~ \$v1+1` (hvcc's expr~ parser rejects the escaped form: `arpeggio.NoMatch: Expected '-' or '~'
...`, first build of this cycle; hvcc's own tests/pd/signal_expr patches use `$v1`); `lop~ 1000` with its right inlet
unconnected ("right inlet does not support signals"; with `[sig~ 1]` there hvcc still generates C and pdlang refuses
it, B70); the atom boxes as `#X floatatom` / `#X symbolatom` records.

The generator takes two verdicts on each probe: **hvcc** = `hvcc.compile_dataflow` in the image's hvcc venv
(`generates C`, or its first error) and **hvcc mode** = `pdlang -fcompat=hvcc --host-receive-all -c`, as the suite
builds an hvcc row. A probe the static route refuses is written in vanilla.py's idle `[r pin]` queue shape instead
when that builds (`log`). A probe hvcc compiles is a `-hvcc` row whose render is compared with hvcc's own C (the
suite's hvcc golden, `exact` and the print trace line for line, natively and as the derived wasm32 render and
thumbv7em link); a probe hvcc refuses is a `refused` row (pdlang's diagnostic) or a `warned` row (the bare
`else/...` boxes, which pdlang drops with a dropped-unknown-class warning), each with its `tests/deviations.tsv` line.
Measured on the rows today (`make -C tests check ROWS='phvs_*'`): 205 probes hvcc compiles, of which 201 render
exactly as hvcc's C; `cosh~` is one binary32 ulp below hvcc's correctly rounded `coshf(1)` on every sample (an `snr`
bar of 142.24 dB); and the `pd`, `inlet~` and `outlet~` probe (`sig~ 1` through `[pd: inlet~ -> *~ 1 -> outlet~]`)
is heard in hvcc mode, as in Pd, while hvcc's C renders silence (hvcc removes the identity `*~ 1`, leaves the emptied
sub-patch out of its signal order and adds zero for the dropped chain, whatever the source; not with `*~ 2` inside), so
those three rows are judged against libpd's golden: an hvcc-mode vanilla row, docs/DESIGN-compat.md "A constant or
oscillator through a pass-through sub-patch", with its measured difference from hvcc. The
control `expr` probe is `expr $f1+1`: for Pd's saved `expr \$f1+1` hvcc writes `return \((float)(args[0]))+1;`
into its C, which gcc rejects.

**The suites table** (`35ea9b65:harness/evidence/hvscope-cycle162/leg_counts.py`, from this cycle's leg logs in
`35ea9b65:harness/evidence/hvscope-cycle162/logs/`): per `tests/*.py`, its test methods (`hvcc_scope.py --suites`), the ones
hvcc skips or comments out, the D103 oracle-blocked ones, the `ci/run.sh` leg that runs them, whether `full` runs that
leg, and the methods that pass native and wasm, written "N of M (K run)" (M = methods including commented-out ones,
K = methods hvcc does not skip).

## 2. The class table: totals

| supported.md section | rows | hvcc generates C | hvcc mode lowers (of those) | hvcc mode refuses (of those) |
|---|---|---|---|---|
| Message Objects | 108 | 108 | 108 | 0 |
| Signal Objects | 67 | 67 | 67 | 0 |
| Cyclone | 26 | 26 | 26 | 0 |
| Other externals | 3 | 2 | 2 | 0 |
| Supported Abstractions | 10 | 3 | 3 | 0 |
| **total** | **214** | **206** | **206** | **0** |

Of the 206 lowered rows, 205 lower plainly (`noise~` and `random` with the default seeds) and `log` only on the
run-time queue route. `tabplay~` lowers as Pd's class, an hvcc-mode vanilla row (D124, `docs/DESIGN-compat.md`):
judged against libpd in the compliance test suite (`tests/cases/tabsig.mk`), not against hvcc. Cycle 164 (w1-hvtabread, D7 step 3) lowered `tabread~` and `tabread4~` (hvcc's own libs/pd graphs,
`lower/resolve.rs` `resolve_hv_tabread`; gated vs hvcc's own C in the compliance test suite, `tests/cases/tabsighv.mk`); over a
table control `tabwrite` boxes write on the run-time queue they read its queue cells (`tests/cases/hvtabw.mk`). Cycle 165 (w1-hvtabwrite, D7 step 3) lowered
`tabwrite~` (libs/pd/tabwrite~.pd's control part on the run-time queue, `QSim::send_hv_tabw`, and
`__tabwrite_stoppable~f` in the signal loop, `lower/eval/tabsig.rs` `hv_tabw_sample`; the two readers read the table it
writes; gated in `tests/cases/tabsighv.mk`, 35ea9b65:harness/evidence/hvtabwrite-cycle165/RESULTS.md). `tabosc4~` lowers as
libs/pd/tabosc4~.pd builds it (a front-end split into the abstraction's `phasor~` and a reader of `phase * (n - 2)`
with linear interpolation, `lower/eval/tabsig.rs` `expand_hv_tabosc`; over a table nothing writes or one top-level
`tabwrite~` writes; the frequency as a message, a signal or a receive, the phase inlet; gated in `tests/cases/tabsighv.mk` by
its `p192` rows, bit-identical to hvcc's own C natively; inf dB native and wasm when lowered); over a table control
`tabwrite` boxes write on the run-time queue it reads the queue cells, as `tabread~` does, and so does `tabplay~`
(`tests/cases/hvtabo.mk`: `tabosc4~` vs hvcc's C, `tabplay~` vs libpd). A `tabread~` / `tabread4~` / `tabosc4~`
patch that needs the queue for nothing but such a table (a loadbang-only or `delay`-deferred `tabwrite`) goes to the
queue for the table's cells alone (`control/plan.rs` `hv_mtab_entry`; `hvtabo_osc0`); a `tabplay~` no message
reaches over such a table is still refused (lower's `pd_tabplay`). `bitsafe~` / `cyclone/bitsafe~`
lower as their libs/cyclone/bitsafe~.pd body's one op, `__bitsafe~f` (`lower/resolve.rs` `cyclone_un`; hvcc mode only;
gated by test_bitsafe and measured on the `5d0d5ee1:harness/testdata/bitsafe-cycle191/` probes, NaN / +-inf / denormal / after `/~ 0`, inf dB
native and wasm). `popmenu` / `else/popmenu` lower as libs/else/popmenu.pd builds them (`inlet -> float 0 -> outlet`,
the same body as `knob`; the GUI send name is argument 7, the receive name argument 6, PdParser.py:575-587 at 6fa166d;
`control/desugar.rs` `GUI_NAME_ARGS` and `else_knob_as_knob`; hvcc mode only: in the pd modes it is ELSE's compiled
object and stays refused; the `844c83ab:harness/testdata/popmenu-cycle194/` probes, inf dB native and wasm, traces equal to
hvcc's on the host-parameter oracle). `hilbert~` lowers as Pd's extra abstraction builds it (four constant-argument
`biquad~`, each fed a `[msg clear]` into inlet 0 from the abstraction's control inlet): hvcc mode drops a symbol-only
message into a constant-argument `biquad~` inlet 0 (cycle 222, w1-hilbert; `control/plan.rs` `hv_biquad_drops_ctl_msg`,
`control/sim.rs`, `lower/resolve.rs` `resolve_fanin`), because hvcc's libs/pd/biquad~.pd receivers
(`sBiquad_k_onMessage`, `cBinop_k_onMessage`) act only on a float, so the symbol leaves the loadbang-seeded
creation-arg coefficients unchanged — the filter pdlang already folds; gated vs hvcc by the compliance suite's
`tests/cases/hvhilbert.mk` rows (`philbert_abs`, `philbert_clearfire`), exact and line-exact native and wasm32. A float /
list message into a `biquad~` inlet changes a coefficient at run time and stays refused (B13). The 8 rows hvcc itself does not compile: `pdnam~` (it needs a `.nam` model file; hvcc's checkout has
none: `FileNotFoundError`) and the seven ELSE abstractions `else/above`, `else/add`, `else/avg`, `else/car2pol`,
`else/sysrt.in`, `else/sysrt.out`, `else/trig2bang` (neither hvcc nor Pd ships them: hvcc "Don't know how to parse
object", pdlang `unknown`). They need the user's abstraction or model; pdlang refuses `pdnam~` as an unsupported class.

## 3. Where pdlang refuses what hvcc compiles (0 rows)

None: every row hvcc generates C for lowers in hvcc mode. The last one, `tabplay~`, lowers as an hvcc-mode vanilla row
(D124): Pd's class, judged against libpd, listed with its measured difference from hvcc in `docs/DESIGN-compat.md`.

A `biquad~` fed a FLOAT / LIST message into an inlet still refuses as "a message edge into a signal-only object"
(B13: a run-time coefficient message changes the filter); the hilbert~ census row no longer hits it because its
`[msg clear]` is symbol-only and hvcc mode drops it (section 2).

**Phase messages.** A float into the phase inlet of `osc~` or `phasor~` (inlet 1; hvcc's `sPhasor_onMessage` /
`sPhasor_k_onMessage`, HvSignalPhasor.c) lowers in hvcc mode whatever its value and wherever it comes from: a constant
on the static loadbang schedule or on the run-time queue, or a value only known at run time (a host parameter or
receive, a counter), into a k-rate `phasor~` / `osc~` or a signal-frequency `osc~`. hvcc wraps it with `while (p <
0.0f) p += 1.0f; while (p > 1.0f) p -= 1.0f;` and converts `(hv_uint32_t)(p * 4294967296.0)`. For |p| < 2^24 those
loops end at one f32 rounding of the exact wrap (`p - floor(p)` for p < 0, `(p - ceil(p)) + 1` for p > 1), which the
run-time lowering computes with no loop (`control/msg.rs` `phasor_phase_bits`, `QStmt::HvPhase`). Where hvcc's C is
undefined, hvcc mode's rule is **phase 0**, the same point of the cycle as phase 1.0: a wrap that ends at exactly 1.0
(1.0 itself, every integer > 1, a negative a hair below an integer such as -1e-9), a NaN, an infinity and any |p| >=
2^24. hvcc's native (x86-64) build gives 0 for the first two and for the |p| >= 2^24 whose loops end (+-2^24,
+-(2^24 + 2)); on an infinity and on every other |p| >= 2^24 its loops never end (a step rounds back to p), so hvcc
renders nothing to compare with. hvcc's emcc build saturates the conversion to 0xffffffff instead (a `phasor~` then
outputs 1 - 2^-23 where the native build outputs 0): pdlang's wasm32 build follows the native one. Gated vs hvcc's
native C by the compliance suite's `tests/cases/hvphase.mk` (exact, native and wasm32; the infinity row compiles and
renders only) and the OWL library patches gamAray and modulAtron (`harness/plib/gate-patches.txt`). The pd modes keep
Pd's own phase path; their static schedule still refuses a phase whose hvcc wrap is undefined.

**Delay time messages.** A message into `delread~`'s delay-time inlet (inlet 0; hvcc's libs/pd/delread~.pd) lowers in
hvcc mode from every route: a loadbang message, a host parameter or receive, a `metro` chain. The queue keeps the ms
(the creation argument until a message with a float first atom stores another: `[t b a]` into `[* $2]`, whose right
inlet takes a float only, HvControlBinop.c) and a pending flag; any message sets the flag, so a bang or a symbol
re-seeks with the stored ms. At the message's own sample, before that sample's signal (HV_N_SIMD is 1 in the parity
build), the reader is re-seeked as the abstraction does: `D = max((sr / 1000) * ms, 1)` and `x = H - D` in float32,
`H` the table's head (`__tabhead`: the head after the last write, which right at a wrap of the write head is still the
line's size, since `__tabwrite~f`'s reset bang moves only its local head); `__tabread~f` takes `trunc(x)` for `x >= 0`
and `size - trunc(-x)` below (HvSignalTabread.c), so a fractional `D` delays `ceil(D)` or `floor(D)` samples by the
sign of `x`. The re-armed `__delay` timers then rewind the head to the table's start when it reaches the end and every
`size` samples after: the reader advances with the writer, as the static read head does (`lower/delay.rs`
`hv_delread_apply`). **Past the line**: a delay longer than the line wraps by hvcc's own arithmetic while `trunc(-x) <
size` (a delay up to the line plus the write head reads `size - trunc(D - H)`); from `trunc(-x) >= size` on, hvcc's
`size - h` wraps its u32 head, the timer's `size - head` is negative, `__delay` clamps it to 0 and rewinds the head to
the table's start at the same sample, before anything is read, so the reader reads from index 0. pdlang lowers that
rule as measured; a delay of 0 or below is hvcc's one sample. Gated vs hvcc's native C by the compliance suite's
`tests/cases/hvdelt.mk` (exact, native and wasm32: a loadbang message, a host parameter, a ramp of fractional delays,
0 ms and a negative delay, delays at and past the line, delays sent at the write head's wrap, two readers of one line,
one in its writer's feedback loop) and the OWL library patch Pluck (`harness/plib/gate-patches.txt`). The model was
checked sample by sample against hvcc's goldens before the lowering (each sample's delay measured from a delayed
`phasor~`). The pd modes keep Pd's own path (`sigdelread_float`, re-seeked at the next 64-sample tick).

**Send / receive words.** pd2hv's control send reads its name and an `@hv_param` / `@hv_event` second word
(`PdSendObject.py` 41-50), its receive its name and a second word that is `@hv_param`, `@hv_event` or a priority,
`int()` of the word when not zero (`PdReceiveObject.py` 52-63; `int()` of a word that is not an integer raises and is
caught); both read `@raw` / `@owl` anywhere, and ignore every other word. hvcc mode drops those words with an
`extra-arguments` warning (`control/desugar.rs` `drop_hvcc_bus_words`): `[s time x2]` (the OWL library's PolySequer),
`[s x 5]`, `[r x w]`, `[r x 2.5]` and `[r x 0]` are plain buses, gated vs hvcc's native C by the compliance suite's
`tests/cases/hvbw.mk` (exact + trace; hvcc's five goldens are identical). A box with a word starting with `@` keeps
its host-path meaning or its refusal, and a receiver priority (`[r x 5]`, hvcc's receiver order) stays refused
(`tests/cases/hvrefused.mk` `e06_recv_priority_arg`).

**A float into a table reader's index.** hvcc's `tabread~` / `tabread4~` are libs/pd abstractions whose left inlet is
an `[inlet~ -~>]` into a `min~`; a control float wired there does not reach the signal path: hvcc's C reads the
index from its zero buffer (`__hv_min_f(VIf(ZERO), ...)`), so the reader outputs the table's point 0 (`tabread4~`
too) whatever the float, where a `[sig~]` before the reader reads the indexed point (measured on a metro-fed counter,
both variants built by hvcc). The float goes nowhere in hvcc: the inlet's control outlet feeds only a
`__switchcase set` whose no-match outlet is unconnected. hvcc mode drops the edge the same way, with an
`ignored-signal-message` warning, when its source sends only floats (`control/desugar.rs` `hv_reader_index`), so the
reader reads point 0 as hvcc's does; a source that may also send `set` (a plain `[r x]`, a `[set u(` box) keeps its
edge and its refusal. The compliance suite's `tests/cases/hvtabrd.mk` gates both readers vs hvcc's native C (exact +
trace) and the same patches vs libpd (Pd's scalar inlet: the indexed point). The OWL library's Randelope (`[% 1] ->
[tabread~ array1]`) gets past that edge. The other libs/pd abstractions with an `[inlet~ -~>]` left inlet are
`biquad~`, `delwrite~`, `snapshot~`, `threshold~` and `tabwrite~` (their control edges are unchanged).

Not counted here, by design: a hand-written `pd @hv_obj <type>` box (an hvcc IR object such as `__rpole~f`, `var` or
`table`, which pd2hv turns into a Heavy object of `<type>`). hvcc's internal IR is a non-goal: pdlang compiles Pd
patches. Every mode refuses the first such box of a file at the box, with
"`` `pd @hv_obj <type> args...`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc's internal IR
(a `pd @hv_obj` box is supported only as hvcc's `log2` / `log10`) ``" (`pdtree.rs` `hv_ir_box`). The `log2` / `log10`
boxes of hvcc's own tests (`tests/pd/control/test-log2.pd`, `test-log10.pd`) still compile, and so do the `libs/pd`
expansions, which pdlang builds from its own templates, not from `pd @hv_obj` canvases. The OWL library patches this
refuses are HoldStill, Grost2, 1927v13, Dustbowl13 and SlowCollapse11.

## 4. The suites table

`leg_counts.py`'s output, this cycle's runs (logs in `35ea9b65:harness/evidence/hvscope-cycle162/logs/`):

| tests/*.py | methods | hvcc skips / comments out | D103 oracle-blocked | leg | in `full` | native | wasm |
|---|---|---|---|---|---|---|---|
| test_control.py | 108 | test_select | test_list_store2 (documented, not run: hvcc's own emcc build prints garbage, hvN = G, hvE != G; `docs/DESIGN-control-runtime.md`; p52e, the same patch with numeric lists, is a row of `tests/cases/ctlprobe.mk`, `ctlprobe-p52e_list_store2_numeric-hvcc`) | tests (the `ctlvec-test-*-hvcc` rows of `tests/cases/ctlvec.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc; the 5 expect-error vectors `refused` / `warned` rows, test_empty_message a trace row) | yes | 106 of 108 (107 run) | 106 of 108 (107 run) |
| test_control_expr.py | 48 | test_complex_expr2 (commented out) | - | tests (the `ctlexpr-test-*-hvcc` rows of `tests/cases/ctlexpr.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 47 of 48 (47 run) | 47 of 48 (47 run) |
| test_midi.py | 14 | test_midiin | test_midiin (`harness/midi_vectors.py --all`: hvcc's native build prints 0 of the golden's 465 lines) | tests (the `hvmidi-test-*-hvcc` rows of `tests/cases/hvmidi.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_midi_out.py | 14 | test_midiout (no golden file) | - | tests (the `hvmidi-test-*out*-hvcc` rows of `tests/cases/hvmidi.mk`, the host sends in the trace) | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_signal.py | 2 | - | - | sweep (corpus rows verbatim_test-line, verbatim_test-phasor-control; SNR vs hvcc, not vs hvcc's golden .wav) | yes (`sweep_quick`) | 2 of 2 (2 run) | 2 of 2 (2 run) |
| test_signal_cyclone.py | 14 | test_bit_shift | - | tests (the `hvcyclone-test-*-hvcc` rows of `tests/cases/hvcyclone.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_signal_expr.py | 50 | test_var_types, test_complex_expr2 (commented out) | - | tests (the `sigexpr-test-*-hvcc` rows of `tests/cases/sigexpr.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 48 of 50 (48 run) | 48 of 50 (48 run) |
| test_speed.py | 2 | the whole module (`raise unittest.SkipTest()`) | - | bench (the speed/ rows of the loop repo's `pdlang-tools/bench/bench_pd.py`, a number, not a pass); the patches' parity: tests (the `hvctl-test-*-hvcc` rows of `tests/cases/hvctl.mk`, test-00/01/03-fire and test-10..15-obj-*, trace and audio vs hvcc's own C) | no | - | - |
| test_speed_avx.py | 1 | the whole module | - | bench (the same tests/pd/speed patches) | no | - | - |
| **total** (without the speed files) | **250** | | | | | **242 of 250 (243 run)** | **242 of 250 (243 run)** |

The 1 method hvcc runs that no gated leg passes: **test_list_store2** (oracle-blocked, above); **test_poly** (`poly`,
lowered from hvcc's libs/pd/poly.pd, embedded in the front end) is the row `ctlvec-test-poly-hvcc`. The `ctlvec` leg (hvcc's side
only, not in `full`) also finds hvcc defects: test_inlet DIFF on HV_SIMD_SSE, test_array_long and test_threshold
crash under HV_SIMD_SSE_FMA / AVX (B32); pdlang's hvcc mode compares with HV_SIMD_NONE, where all three MATCH.

## 5. Proposed order of D7's next steps

1. **The table objects in hvcc mode**: `tabread~` and `tabread4~` are done (cycle 164, D7 step 3 first part: over a
   table nothing writes, and over a table control `tabwrite` boxes write on the run-time queue, read from the
   queue's cells of the table as hvcc's `__tabread~if` reads the HvTable its `cTabwrite` writes (`tests/cases/hvtabw.mk`);
   a table a loadbang-only `tabwrite` writes is read from the queue's cells too; a table an `array set` or a
   `soundfiler` writes, a `set` into a reader and an
   `@hv_table` are still refused, each with its cause), and `tabwrite~` with the readers over the table it writes (cycle 165, D7 step 3
   second part: one writer per table, its readers all before it or all after it in hvcc's signal order; the writer
   and the `tabread~` / `tabread4~` readers may each be in a signal sub-patch, which hvcc runs contiguously at its
   place in its parent's order (`HvGraphs::before`; `tests/cases/tabsighv.mk` p358); beside a delay line inside a
   signal sub-patch too (docs/DESIGN-delay.md section 13; p359), but for a writer whose readers run after it and
   whose input reads a delay line while one of its readers feeds a delay-line object; a `set`, a second writer, an `@hv_table` and readers on both sides are
   refused, each with its cause), and `tabosc4~` over the same tables (a `set`, a table a control object other than
   `tabwrite` writes, a table control `tabwrite` boxes write in a patch the run-time queue does not hold, a
   table of fewer than 2 points, a signal into the phase inlet and, as for `expr~`, a delay line inside a signal
   sub-patch in the same patch are refused, each with its cause). `tabplay~` is done as an
   hvcc-mode vanilla row (D124): hvcc mode reuses the pd modes' lowering (`q_tabplay_target`, `pd_tabplay`) over hvcc's
   own table rules, with a message into inlet 0 (`bang`, a float onset, `stop`) on the hvcc run-time queue plan
   (`hv_tabw_queue_plan`) and its done outlet a control outlet as in Pd; over a table control `tabwrite` boxes write it
   plays the hvcc queue's cells of the table (`tests/cases/hvtabo.mk`); it is judged against libpd in the compliance test
   suite (`tests/cases/tabsig.mk`, 12 rows, bit-identical but one at 133.36 dB), and its measured difference from hvcc and the six `p149` / `p150` rows hvcc mode does not pass
   are listed in `docs/DESIGN-compat.md`. B-OP7's `tabwrite~`
   loopers: the plib report in 35ea9b65:harness/evidence/hvtabwrite-cycle165/RESULTS.md section 4.
   A message sent to a table's name (an `[s NAME]`, a message box's `; NAME ...` part, `sinesum` included) is no
   writer of the table in hvcc mode: hvcc gives a table no receiver (pd2hv's PdTableObject.py; hv2ir groups only
   `__receive` objects under a name), so the message reaches the `[r NAME]` boxes alone and the readers
   (`tabread~`, `tabread4~`, `tabosc4~`) and a `tabwrite~` keep the saved `#A` points (`lower/eval/tabsig.rs`
   `hv_writer_of`; `tests/cases/hvplib.mk`; complexoscV2/buchla_sweep_u.pd matches hvcc). The pd modes keep the refusal.
   Beside the tables, two hv2ir removals the OWL library relies on are lowered (`lower/resolve.rs`): a `hip~` /
   `lop~` with nothing connected to its signal inlet reads hvcc's zero buffer (`HV_ZERO_INLET_CLASSES`; another class
   keeps "no connection into ..."), and an `s~` fed only by a `*~` hvcc deletes (k 0, nothing on its right inlet) reads
   +0 when its `r~` feeds only `dac~`s or `*~`s into `dac~`s (`hv_dead_send`); ChiptuneGroovebox_v2.pd matches hvcc.
2. **The OWL library's host-input couplings** (B-OP7: MIDI couplings, host parameters beside a signal edge),
   measured by `plib` / `plib-gate`, not by this census (its probes take no host input). The library's `pd @hv_obj`
   boxes are not among them: they are a non-goal, refused at the box (section 3).
3. **Control that reads a signal**: `env~` / `snapshot~` / `threshold~` / `sig2float~` where no route takes them, the
   general signal -> control edge. `samplerate~` is done: hvcc mode
   lowers it on the run-time queue from the verbatim libs/pd/samplerate~.pd (`[samplerate(` -> `system`, the run-time
   `(float) sr`; `control/plan.rs` `hv_samplerate_entry`): the suite rows `hvctl-psr_print-hvcc`, `hvctl-psr_msgs-hvcc`
   and `hvctl-psr_audio-hvcc` (into `sig~`; `tests/cases/hvctl.mk`), trace and audio exact vs hvcc's own C, native and
   wasm32.
   `bang~` is done: hvcc mode lowers it on the run-time queue from the verbatim libs/pd/bang~.pd (`[loadbang]` and
   `[r __hv_bang~]` into its outlet; `control/plan.rs` `hv_bang_entry`), and the module posts hvcc's per-process()
   `__hv_bang~` bang after each call, stamped with that call's start, so it runs first in the next call
   (`lower/build.rs` `wrap_ctx_process_hv_bang`, `lower/queue_init.rs` `emit_hv_bang_post`): the suite rows
   `hvctl-pbang_print-hvcc`, `hvctl-pbang_mix-hvcc` and `hvctl-pbang_audio-hvcc` (a counter into `sig~`), trace and
   audio exact vs hvcc's own C in the suite's 64-frame calls, native and wasm32 (a `bang~` print is stamped with the
   start of each host call, so its trace depends on the call size). A `bang~` beside a host parameter
   keeps the host-parameter refusal. The pd modes keep both classes refused.
4. **Run-time messages into the signal graph**: `hilbert~` is done (cycle 222, w1-hilbert): hvcc mode drops a
   symbol-only message into a constant-argument `biquad~` inlet 0 (its `[msg clear]`), matching hvcc's libs/pd
   biquad~.pd receivers, which act only on a float (`control/plan.rs` `hv_biquad_drops_ctl_msg`, `control/sim.rs`,
   `lower/resolve.rs` `resolve_fanin`; the `tests/cases/hvhilbert.mk` rows `philbert_abs-hvcc` /
   `philbert_clearfire-hvcc`, exact and line-exact native and wasm32). A FLOAT / LIST coefficient message into a `biquad~` inlet, which
   changes the filter at run time, stays refused (B13; `tests/patches/hvhilbert/` `philbert_floatmsg` / `philbert_listmsg`), as does every
   message into another signal-only object; the pd modes keep their `set` / `clear` refusal. Still open: `lop~`'s
   signal right inlet (B70).
5. **The small classes**: `bitsafe~` is done (test_bitsafe is the row `hvcyclone-test-bitsafe-hvcc` of `tests/cases/hvcyclone.mk`). `poly` is done in hvcc mode: the
   front end builds the box from hvcc's libs/pd/poly.pd, embedded verbatim (`crates/pdlang-front/src/hvcc_poly.pd`; a
   `poly.pd` found in the file's dir or on `-I` wins, as in hvcc), and the run-time queue lowers its body (a synchronous
   counting loop through a `spigot`, `$0-` voice tables written and read by control `tabwrite` / `tabread` across
   canvases). test_poly is the suite row `ctlvec-test-poly-hvcc` (`tests/cases/ctlvec.mk`) and the 15 rows
   `hvctl-ppoly270_*-hvcc` of `tests/cases/hvctl.mk` (voice allocation with
   and without stealing, a repeated pitch, a note-off of a pitch not held, velocity 0, `stop`, `clear`, `poly 1 1`,
   `poly 64 1`, `poly` and `poly 3` with fewer arguments, two boxes, one inside an abstraction used twice, one fed from
   host parameters and an event) are exact vs hvcc's own C (trace and audio); the libpd and pdlang modes refuse
   the box as before. A host-fed `poly` whose patch also sends `clear` from a host event was refused by the run-time
   queue when this was measured (its depth refusal: the message chain nested more than 256 boxes deep in a loop
   through poly.pd's `f`: poly.pd's `Clear` counting loop is unrolled, `docs/DESIGN-control-runtime.md` section 86;
   the loop texts now name the user boxes, section 100.5 there); with `stop` only, or
   load-driven, it builds. The notes that follow
   are the measurements that led there. The counting loop is measured, not lowered
   (`harness/testdata/polycount-cycle223/`): fed at load with no signal consumer it already passes (the static
   schedule simulates the finite recursion, `pc223a`-`d`); fed from a host parameter, or into a `sig~`
   (`pc223e`-`i`), the queue refused it in every mode, pd modes included, on `<` and on the `spigot`'s `@hv __if`;
   with the loop path forced off it still does, with the depth cause ("the run-time control queue's message chain is
   nested more than 256 boxes deep here", `qloop_real_tests.rs`). The
   queue's simulator (`QSim::send_inner`, `MAX_DEPTH`) unrolls a send chain symbolically and its memoised pass
   treats a send that reaches its own key as an internal error, so the loop needs a recursive procedure call
   or a loop statement in `QStmt` plus a change in the simulator (`qsim.rs`) and the statement set (`queue.rs`). hvcc runs the loop as plain C recursion (`cIf_<spigot>_sendMessage` -> right outlet to the
   outlet first, then `+ 1` -> `f` -> `t f f` ...), output 0 .. N-1 in ascending order, with the stack as
   its only depth limit: N = 10000 runs, N = 30000 and 100000 segfault (exit -11) on the image's 8 MB stack.
   Cycle 224 (w1-poly-count-loop, step 1 of 2) attempted shape A (the counting loop) and did not lower it: the
   blocker is not localised to the simulator, it is the queue's **flat-program invariant**. `build_queue::bq_passes`
   runs the generation twice: pass 0 (no memo) builds the FULLY UNROLLED flat body that every analysis reads
   (`QTarget::body`: the pending-slot fixed point in `bounds.rs`, the timing bounds in `t4.rs` / `timed.rs`, the
   range analysis in `range.rs`, the pipe bound in `pipebound.rs`, the flush check), and `share_plan` (build_queue.rs)
   CHECKS with `canon_text` that pass 1's shared body (`QStmt::Call` into `procs`) expands bit-for-bit back to pass 0's
   flat body. Pass 0 runs FIRST and refuses at `MAX_DEPTH` (256, `sim.rs`) before pass 1's busy-key path is ever
   reached, so the loop cannot be confined to a self-call in pass 1 (the suggested "a proc may call itself in tail
   position"): pass 0 must itself stop unrolling and emit a bounded loop. That makes a `QStmt::Loop` / `QStmt::Recur`
   (or a self tail-call) a cross-cutting change, not an additive one: (a) `QSim::send` / `send_plain` / `send_inner`
   (`qsim.rs`) must gain cycle detection on the active send key in BOTH passes plus a sound tail-position proof (the
   recursive send is the last statement on its path up to the loop header; the count flows as the message float
   parameter, not a cell, and the recursion sits inside the `spigot`'s `If` then-arm, so the proof must hold through
   nested `If`s); (b) the flat-body analyses above (`bounds.rs`, `t4.rs`, `range.rs`, `pipebound.rs`) and
   `share_plan` / `proc_flat_size` / `splice` / `canon_text` (build_queue.rs) must each reason over a loop whose trip
   count is a run-time host value, where today they assume a finite straight-line / branching body; (c) the IR walker
   `QGen::stmts` (`queue_gen.rs`) maps each local to an immutable SSA `FloatValue` and its `QStmt::If` lowering has
   every arm fall through to a merge block, so a loop-carried value needs alloca'd / phi'd mutable slots and the `If`
   arms need a terminator check (a `Recur` in a then-arm branches to the loop header, not the merge). The two
   `QStmt` variants were prototyped and reverted; the match-arm fan-out the task predicted was confirmed by building
   (non-exhaustive errors in `queue.rs`'s `QMachine::walk` and `build_queue.rs`, with `bounds.rs` / `t4.rs` /
   `range.rs` / `pipebound.rs` / `queue_gen.rs` behind them). Evidence: the loop repo's
   `evidence/cycle224-worker1-c1mt60dw/` (`queue-diag-before.txt`, the match-arm build log). Shape B (control
   `tabwrite` / `tabread` of the `$0`-named tables) is unchanged and still refused.
   Cycle 225 (w1-poly-loop-plan) did step A1 (the plan level, ESC22's A1/A2 split): `QStmt::Loop { carried, body }`
   and `QStmt::Recur(vals)` in `queue.rs` with the reference-machine semantics (a `Recur` rebinds the carried-float
   locals and jumps to the loop header, a `Recur`-less path falls out), the simulator's active-key cycle detection
   and tail-position proof (`qsim.rs` `send_loop` / `body_tail_recur_ok`, gated off by `QSim::allow_loops` so every
   real patch keeps its loop / depth refusal), the flat-body analyses' loop handling (the `build_queue.rs` structural
   transforms reason over a loop; `bounds.rs` / `t4.rs` / `timed.rs` / `range.rs` / `pipebound.rs` / `rule_t.rs`
   refuse a loop with a message naming each, since their fixed points assume a finite body), and the codegen error
   (no IR: `queue_gen.rs` / `queue_init.rs`). Proven by `control/qloop_tests.rs` on hand-built plans (N = 0, 1, 8
   output 0 .. N-1 ascending; a nested-`If` `Recur` accepted; a non-tail recursion refused). A2 (the IR task) lowers
   a `Loop` with alloca'd / phi'd loop-carried locals and a `Recur` as a branch to the loop header (the `If` lowering
   gains a terminator check), turns `allow_loops` on, and reaches `pc223e`-`i` parity.
   Step A2b (the control layer on real patches, still no IR and no real build changed then): the loop path builds every
   `pc223a`-`i` probe as a queue plan holding a `QStmt::Loop` when a unit test turns it on (`build_queue.rs`
   `LOOPS_TEST` / `loops_on`, carried onto `ControlPlan::build`'s thread; off in every real build until A3). The simulator
   folds the count to a constant at each step (`f` starts from a `0` message box), so `qsim.rs` `send_loop` WIDENS:
   a send matching an active key with its floats as wildcards marks it, and only when the exact (unrolled) attempt
   fails does the outermost marked header roll back (`LoopSnap`) and regenerate with each float bound to a fresh
   local, so a send that builds today keeps its program and a failed widening keeps the old error. The widened body
   is generated flat in both passes (pass 1's memo set aside; a busy-key hit marks its header to regenerate flat), so
   a `Loop` stays inline in the proc that holds it, a `Recur` is never in a `Call`, and `share_plan` checks it like
   any statement. `bounds.rs` accepts a loop whose body enqueues nothing (`bounds_loop_refusal`, the pending-slot
   fixed point and flush check count only queue statements) and refuses one that does by name; the timing rules
   (`bq_timing_bound`: `bounds.rs` timing bounds, Rule I `range.rs`, Rule T `rule_t.rs`, T4 `t4.rs` with
   `pipebound.rs`) and the pd-mode `makefilename` domains (Rule I) read the cells a loop writes as unknown and
   refuse a delay whose bound reads one, or a loop body with a timed statement (`bounds::loop_cells_unknown`,
   docs/DESIGN-control-runtime.md section 100.4 S2); `timed.rs` runs before the queue and never sees a loop. Proven by
   `control/qloop_real_tests.rs`: every probe's golden trace (`C: 0` .. `C: N-1`) on the reference machine, the
   `sig~` probes' last count, `pc223a`-`d`'s static schedule unchanged by the switch. A3 (w1-poly-loop-shaped) is
   done: `loops_on` returns `true` for every real build (`LOOPS_TEST` is now a force override, `None` = the real
   default on), and `qsim.rs` `send_loop` gates the loop to the WIDENED counting-loop shape only. A finite,
   exactly-unrollable recursion (the vanilla `until`) re-enters its exact header, which a re-entry no longer matches
   (`ActiveKey::widened_hdr`), so it keeps unrolling into its plain program byte-for-byte; only a loop formed through
   the widening retry pushes a `QStmt::Loop`. So the queue builds the loop for every `pc223a`-`i` probe (`dev
   queue-diag`: `queue: OK`), and the suite rows `hvctl-pc223a_n0_print-hvcc` .. `hvctl-pc223d_twice_print-hvcc`
   (static), `hvctl-pc223g_n8_both-hvcc` (a print and a `sig~`) and `hvctl-pc223h_host_print-hvcc` (host-fed, through
   the widened loop; `tests/cases/hvctl.mk`) are exact vs hvcc's own C, trace and audio. `pc223i` (host-fed `sig~`)
   compiles but has no print to trace. The load-fed `sig~` probes `pc223e`/`f` still do not compile: their signal path takes the
   static load-time schedule, which refuses the `spigot` ("value computation is not modelled"), though the queue
   builds the loop. Their future audio gating is B131's `.audio.txt` line.
   Shape B step B1 (control `tabwrite` / `tabread` over a plain-named table, hvcc mode) is done:
   the 10 suite rows `hvctl-hq229*-hvcc` (`tests/cases/hvctl.mk`, host-fed, trace, audio and descriptor exact vs
   hvcc's own C, native and wasm32). The queue splices libs/pd/tabwrite.pd and tabread.pd for a control `tabwrite` /
   `tabread` of a table the top patch declares (`queue_tabwrite`, `queue_tabread`); the table of a written name lives
   in queue cells (`bq_hv_mtab_init`, the pd-mode `QSim::mtab` machinery, `QStmt::StoreAt` / `QE::CellAt`; no new
   variant) and the two primitives follow hvcc's C, read in hvcc's `HvControlTabwrite.c` / `HvControlTabread.c`:
   `__tabwrite`'s index inlet takes a float `f >= 0` with `(hv_uint32_t) f` below the table's size (HV_N_SIMD 1, the
   build pdlang models: its length) and ignores any other value (the index stays); inlet 0 stores a float at the
   current index (0 at creation, no resize, no clamp); `__tabread` reads `buffer[(hv_uint32_t) f]` for a float already
   clamped to `0 .. n - 1` by tabread.pd's `max 0` / `min`, so an index never written reads the declared value
   (`hq229c`), a write index past the end or negative leaves the index alone (`hq229e`, `g`, `i`, `h`) and a read
   index past it or negative reads the end or the start. A `set` of the writer's own table is a no-op (`hq229j`).
   Still refused, each by name under `HV_TABWRITE_Q_REFUSAL` (`bq_hv_mtab_init`; unit tests in
   `control/hvtabq_tests.rs`): a `tabwrite` of a table the patch does not declare, of a zero-length table, of an
   `@hv_table`, with no or several arguments, a `$` the load left unresolved in the name, a table declared twice
   (`table_defs`), and in a patch that also has a `tabwrite~`; a
   `set` naming another table
   (`HV_TABWRITE_SET_REFUSAL`; a statically proven write past the end after a `set` keeps its static refusal,
   `r50_04`, `r50_09`). A signal reader (`tabread~` and kin) of a written table keeps its own refusal.
   Not probed: the index inlet's `hv_uint32_t` cast of a float of 2^32 or more (C undefined behaviour, as `r50_09`).
   Shape B step B2 (the `$0-` tables of an abstraction instance) is done: `crates/pdlang-control/testdata/hvtabqabs-cycle230/`
   (five lowered probes `hq230a`-`e`, the suite rows `hvctl-hq230a_write_read-hvcc` .. `hvctl-hq230e_two_instances-hvcc`
   of `tests/cases/hvctl.mk`, exact vs hvcc's own C, native and wasm32; one refused probe `hq230f`). The loader resolves `table \$0-t \$1` of each abstraction instance to its own name (`$0` of the
   instance, from 1001) and the parser flattens the instance into its own canvas (node index / `SUB_BASE`), so the
   rule was one predicate: the `table` object, every `tabwrite` and every `tabread` of the name sit in one canvas
   (`bq_hv_mtab_init`; lifted by shape C below). Lowered: that shape in an abstraction instance or a plain sub-patch
   (`hq230a`-`d`); two instances of one abstraction own two tables with two names and two cell ranges (`hq230e`).
   Shape measure (cycle 231, w1-poly-splice): with shapes A (the counting loop) and B1/B2 (same-canvas `$0-` tables)
   landed, poly.pd was re-spliced whole into test-poly.pd as a user abstraction and its queue refusals re-listed
   (`pdlang dev queue-diag --all -fcompat=hvcc`; the loop repo's `evidence/cycle231-worker1-czc7ufhb/qd-hvcc.log`,
   `step1-poly-census.md`). The cycle-191 census predated A and B and stopped at the first loop refusal; this one
   finds exactly **two shapes left**, both larger than one task:
   - **Shape C — cross-canvas voice tables** (12 `tabwrite` refusals): poly.pd declares `table $0-pitches`,
     `$0-used`, `$0-ids` in the `poly` instance's TOP canvas but writes and reads them with control `tabwrite` /
     `tabread` inside its `NoteOn` / `NoteOff` / `Stop` / `Clear` sub-patches, which inherit the parent `$0` (one
     shared instance). `bq_hv_mtab_init` (build_queue.rs) lowers a `$0-` table only when its declaration and every
     `tabwrite` / `tabread` share ONE canvas (`decl_canvas`, `node.index / SUB_BASE`). Lifting the same-canvas rule
     needs the parent/child canvas ancestry on the CONTROL path: the control `Patch` carries only `nesting` (depth +
     file serial, `plan.rs`), and the `canvases` / `hv_tree` parent trees are filled ONLY by the signal-path S5
     flattening (`pdparse.rs`), never for a control-only patch. So shape C needs new canvas-ancestry info in the
     control path (front-end territory, outside w1-poly-splice's owned files) plus a same-instance `$0` match. Size:
     comparable to shape B (cycles 229-230).
   - **Shape D — the voice-scan spigot loop** (1 `@hv __if` refusal): the per-voice scan fans a `spigot`-gated message
     loop across the N voices, reported then with the single size-or-loop text on the `spigot`'s `@hv __if` (node
     8388663). With the causes split, the poly probes that met it then (`tests/patches/vanobj/`
     `p275g_clear.pd`, hvcc mode, which now builds) read the depth refusal (the message chain nested more than 256
     boxes deep in a loop through poly.pd's `f`, inside its `spigot`): an unrolled loop, not `MAX_QUEUE_STMTS`
     (`docs/DESIGN-control-runtime.md` section 86). This is NOT the counting-loop shape the A3 loop path folds (that path is gated to the
     WIDENED `pd count` shape only, `qsim.rs` `send_loop`, `qloop_real_tests.rs`); poly's voice scan is a different
     synchronous spigot fan-out that inlines and blows past the cap. Folding it needs a new loop / outline recognition
     (a spigot-gated fan-out across a bounded voice count). Size: comparable to shape A (cycles 223-228). The two
     refusals are reported together by `queue-diag --all`, so shape D is present regardless of shape C.
   Shape C is done (the measure above is superseded; `docs/DESIGN-control-runtime.md` section 82): the canvas test
   in `bq_hv_mtab_init` was a safety predicate, not a need of the cells. hvcc takes a table as one public name whichever
   canvas holds the `table`, `tabwrite` and `tabread` boxes (hvcc native and emcc print the same trace on all five
   shapes, `crates/pdlang-control/testdata/hvtabqabs-cycle230/probes/hq230g_*`, the suite rows `hvctl-hq230g_*-hvcc`: a top table with its accesses in a `pd sub`; the
   `$0-` table of an abstraction with its accesses in a `pd sub`; two sub-patches, one writing and one reading and
   writing; the top table written by an abstraction; the top table written at the top and read in a `pd sub`), and the
   loader has already resolved `$0` per abstraction instance, so the resolved name keys the cells. The rule now: the
   name resolves to one declared table (a second declaration is refused by `table_defs`), accesses from any canvas.
   Shape D did not reproduce: on the base, `queue-diag --all` of the spliced poly.pd lists the twelve `tabwrite`
   refusals and then the `spigot`'s `@hv __if` "too large" refusal (listed only after `--all` removed the twelve
   boxes); on the branch it lists none (`queue: OK`, 4892 flat statements, far below `MAX_QUEUE_STMTS`; also for
   `polyx 64 1`), and the spliced abstraction prints hvcc's trace on test-poly.pd line for line (`param_vectors`: pdlang
   native and wasm vs hvcc native and emcc; now the suite row `ctlvec-test-poly-hvcc`). The box itself followed once its own rows were gated against hvcc
   (census 205 of 206).
   `symbolatom` is done (B78): in hvcc mode it is
   libs/pd/symbolatom.pd's `__var` started as hash(`symbolatom`), lowered toward print-only successors
   (`harness/forms/symbolatom.md`; the suite rows `hvctl-psa_load-hvcc` and `hvctl-psa_arith-hvcc`). `else/popmenu` is done
   (section 2).
6. **Gate the census**: done. The census rows are the compliance suite's `hvscope` rows (`tests/cases/hvscope.mk`,
   run by the `tests` leg of `full`), each compared with hvcc's own C, so a row that moves is seen; D7's acceptance
   is this page with every refused row gone or listed.
