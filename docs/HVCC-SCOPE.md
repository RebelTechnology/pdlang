# What pdlang's hvcc mode compiles of what hvcc compiles

The scope: every class of mainline hvcc's
`docs/reference/objects/supported.md` lowered in hvcc mode or listed with its open cause, and hvcc's `tests/*.py`
passing native + wasm in hvcc mode, gated in `full`, except the tests hvcc skips or comments out and the
oracle-blocked ones (hvcc's own build cannot serve as their oracle), each listed. This page is the census and the
order of the next steps. The census was first measured on an earlier pdlang tree, the image `pdlang-ci:c31`, mainline hvcc
v0.17.3 (`6fa166d`, the bind-mounted oracle checkout); it is gated in `full`.

## 1. Method

**The class table** is the compliance suite's `hvscope` family (`tests/cases/hvscope.mk`, its probes
`tests/patches/hvscope/phvs_*.pd`, written by `tests/tools/hvcc_scope.py --write`; tests/README.md): one row per object or
abstraction listed in supported.md's sections Message Objects, Signal Objects, Cyclone, Other externals and Supported
Abstractions (214 rows), each mapped to its suite row by a `# supported.md <row>, <section>: <name>` line, and
`make -C tests validate` fails when the mapped rows are not supported.md's (a new supported.md row fails the `tests`
leg until the generator writes its probe). Each row gets one typical probe:

| source of the box | rows | probe |
|---|---|---|
| vanilla Pd 0.56-5 creates it (`crates/pdlang-front/data/vanilla-0.56-5.tsv`) | 173 | `tests/tools/forms/vanilla.py`'s args probe unchanged: its typical creation arguments and partners, a `[loadbang]` into a control box's left inlet, `[sig~ 1]` into every signal inlet, every outlet observed; ports as Pd reports them when it opens the box |
| one of Pd's extra abstractions (hilbert~, complex-mod~, rev1~, rev2~, rev3~) | 5 | the same probe, the abstraction files (copied unchanged from the pinned Pd archive into `tests/patches/hvscope/`, `tests/PROVENANCE`) next to it; `hilbert~`'s row is `tests/cases/hvhilbert.mk`'s `philbert_abs-hvcc`, which loads it |
| an hvcc library abstraction (pd2hv `libs/cyclone`, `libs/else`, `libs/heavy`) | 23 | the same probe shape, ports read from the abstraction's top-level inlets / outlets |
| an hvcc built-in binop (cyclone's `equals~` ... `notequals~`, pd2hv `PdBinopObject`) | 6 | the same probe shape, two signal inlets, one signal outlet |
| shipped by neither hvcc nor Pd (the ELSE library's `else/above` ...) | 7 | the bare box, unconnected |

Three deliberate deviations from vanilla.py's probe, each from supported.md or hvcc itself: `expr~ $v1+1` instead of
Pd 0.56's saved `expr~ \$v1+1` (hvcc's expr~ parser rejects the escaped form: `arpeggio.NoMatch: Expected '-' or '~'
...`, first build of the census; hvcc's own tests/pd/signal_expr patches use `$v1`); `lop~ 1000` with its right inlet
unconnected ("right inlet does not support signals"; with `[sig~ 1]` there hvcc still generates C and pdlang refuses
it); the atom boxes as `#X floatatom` / `#X symbolatom` records.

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

**A symbol creation argument hvcc's generation fails.** pd2hv forces each argument a libs/pd abstraction passes to
a Heavy object's typed argument to that type (Python's `float()` for a `float`, `HeavyObject.force_arg_type`), so a
symbol there stops hvcc with `Heavy <obj> cannot convert argument "<name>" with value "<v>" to type float`. hvcc mode
refuses those boxes with that reason, connected or not, as hvcc's own verdict (control/classes.rs
`HV_FLOAT_ARG_CLASSES`): `phasor~` and `osc~` (Heavy `phasor`, argument 1), `sig~` (`var`), `env~` (`__env~f`,
arguments 1 and 2), `div` (`__intdiv`), `int`, `i`, `spigot` (`if`) and `pipe` (`__delay`), also when an
abstraction's `\$1` brings the symbol. The census (`[<class> foo]` and that `\$1` form, on hvcc's generation and
pdlang's three modes) measured every other class pdlang lowers with a typed creation argument: hvcc builds the ones
whose abstraction leaves the argument as text (`lop~`, `f`, `metro`, `line`, ...) or that it lowers through its own
object (`+`, `rpole~`, `cos~`, `table`), and hvcc mode keeps its result on them. The rows: `tests/cases/hvsymarg.mk`
and `pcra_e_phasor-hvcc` (`tests/cases/pcrarg.mk`). A box the signal lowering reaches first keeps that lowering's
own refusal (a fed `[osc~ foo]`, `hsya_oscfed-hvcc`).

**The suites table**: per `tests/*.py`, its test methods (`hvcc_scope.py --suites`), the ones
hvcc skips or comments out, the oracle-blocked ones, the `ci/run.sh` leg that runs them, whether `full` runs that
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
run-time queue route. `tabplay~` lowers as Pd's class, an hvcc-mode vanilla row (`docs/DESIGN-compat.md`):
judged against libpd in the compliance test suite (`tests/cases/tabsig.mk`), not against hvcc. hvcc mode lowers `tabread~` and `tabread4~` (hvcc's own libs/pd graphs,
`lower/resolve.rs` `resolve_hv_tabread`; gated vs hvcc's own C in the compliance test suite, `tests/cases/tabsighv.mk`); over a
table control `tabwrite` boxes write on the run-time queue they read its queue cells (`tests/cases/hvtabw.mk`). It lowers
`tabwrite~` (libs/pd/tabwrite~.pd's control part on the run-time queue, `QSim::send_hv_tabw`, and
`__tabwrite_stoppable~f` in the signal loop, `lower/eval/tabsig.rs` `hv_tabw_sample`; the two readers read the table it
writes; gated in `tests/cases/tabsighv.mk`). `tabosc4~` lowers as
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
gated by test_bitsafe and measured on bitsafe probes no longer in the tree, NaN / +-inf / denormal / after `/~ 0`, inf dB
native and wasm). `popmenu` / `else/popmenu` lower as libs/else/popmenu.pd builds them (`inlet -> float 0 -> outlet`,
the same body as `knob`; the GUI send name is argument 7, the receive name argument 6, PdParser.py:575-587 at 6fa166d;
`control/desugar.rs` `GUI_NAME_ARGS` and `else_knob_as_knob`; hvcc mode only: in the pd modes it is ELSE's compiled
object and stays refused; popmenu probes no longer in the tree, inf dB native and wasm, traces equal to
hvcc's on the host-parameter oracle). `hilbert~` lowers as Pd's extra abstraction builds it (four constant-argument
`biquad~`, each fed a `[msg clear]` into inlet 0 from the abstraction's control inlet): hvcc mode drops a symbol-only
message into a constant-argument `biquad~` inlet 0 (`control/plan.rs` `hv_biquad_drops_ctl_msg`,
`control/sim.rs`, `lower/resolve.rs` `resolve_fanin`), because hvcc's libs/pd/biquad~.pd receivers
(`sBiquad_k_onMessage`, `cBinop_k_onMessage`) act only on a float, so the symbol leaves the loadbang-seeded
creation-arg coefficients unchanged — the filter pdlang already folds; gated vs hvcc by the compliance suite's
`tests/cases/hvhilbert.mk` rows (`philbert_abs`, `philbert_clearfire`), exact and line-exact native and wasm32. A float /
list message into a `biquad~` inlet changes a coefficient at run time and stays refused. The 8 rows hvcc itself does not compile: `pdnam~` (it needs a `.nam` model file; hvcc's checkout has
none: `FileNotFoundError`) and the seven ELSE abstractions `else/above`, `else/add`, `else/avg`, `else/car2pol`,
`else/sysrt.in`, `else/sysrt.out`, `else/trig2bang` (neither hvcc nor Pd ships them: hvcc "Don't know how to parse
object", pdlang `unknown`). They need the user's abstraction or model; pdlang refuses `pdnam~` as an unsupported class.

## 3. Where pdlang refuses what hvcc compiles (0 rows)

None: every row hvcc generates C for lowers in hvcc mode. The last one, `tabplay~`, lowers as an hvcc-mode vanilla row:
Pd's class, judged against libpd, listed with its measured difference from hvcc in `docs/DESIGN-compat.md`.

A `biquad~` fed a FLOAT / LIST message into an inlet still refuses as "a message edge into a signal-only object"
(a run-time coefficient message changes the filter); the hilbert~ census row does not hit it because its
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
renders only) and the OWL library patches gamAray and modulAtron (`tests/tools/plib/gate-patches.txt`). The pd modes keep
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
one in its writer's feedback loop) and the OWL library patch Pluck (`tests/tools/plib/gate-patches.txt`). The model was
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

The methods per `tests/*.py` and the legs that pass them:

| tests/*.py | methods | hvcc skips / comments out | oracle-blocked | leg | in `full` | native | wasm |
|---|---|---|---|---|---|---|---|
| test_control.py | 108 | test_select | test_list_store2 (documented, not run: hvcc's own emcc build prints garbage, hvN = G, hvE != G; `docs/DESIGN-control-runtime.md`; p52e, the same patch with numeric lists, is a row of `tests/cases/ctlprobe.mk`, `ctlprobe-p52e_list_store2_numeric-hvcc`) | tests (the `ctlvec-test-*-hvcc` rows of `tests/cases/ctlvec.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc; the 5 expect-error vectors `refused` / `warned` rows, test_empty_message a trace row) | yes | 106 of 108 (107 run) | 106 of 108 (107 run) |
| test_control_expr.py | 48 | test_complex_expr2 (commented out) | - | tests (the `ctlexpr-test-*-hvcc` rows of `tests/cases/ctlexpr.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 47 of 48 (47 run) | 47 of 48 (47 run) |
| test_midi.py | 14 | test_midiin | test_midiin (`tests/tools/midi_vectors.py --all`: hvcc's native build prints 0 of the golden's 465 lines) | tests (the `hvmidi-test-*-hvcc` rows of `tests/cases/hvmidi.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_midi_out.py | 14 | test_midiout (no golden file) | - | tests (the `hvmidi-test-*out*-hvcc` rows of `tests/cases/hvmidi.mk`, the host sends in the trace) | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_signal.py | 2 | - | - | sweep (corpus rows verbatim_test-line, verbatim_test-phasor-control; SNR vs hvcc, not vs hvcc's golden .wav) | yes (`sweep_quick`) | 2 of 2 (2 run) | 2 of 2 (2 run) |
| test_signal_cyclone.py | 14 | test_bit_shift | - | tests (the `hvcyclone-test-*-hvcc` rows of `tests/cases/hvcyclone.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_signal_expr.py | 50 | test_var_types, test_complex_expr2 (commented out) | - | tests (the `sigexpr-test-*-hvcc` rows of `tests/cases/sigexpr.mk`, vs hvcc's own C; HV_SIMD_NONE, gcc) | yes | 48 of 50 (48 run) | 48 of 50 (48 run) |
| test_speed.py | 2 | the whole module (`raise unittest.SkipTest()`) | - | bench (the speed/ rows of the benchmark scripts, a number, not a pass); the patches' parity: tests (the `hvctl-test-*-hvcc` rows of `tests/cases/hvctl.mk`, test-00/01/03-fire and test-10..15-obj-*, trace and audio vs hvcc's own C) | no | - | - |
| test_speed_avx.py | 1 | the whole module | - | bench (the same tests/pd/speed patches) | no | - | - |
| **total** (without the speed files) | **250** | | | | | **242 of 250 (243 run)** | **242 of 250 (243 run)** |

The 1 method hvcc runs that no gated leg passes: **test_list_store2** (oracle-blocked, above); **test_poly** (`poly`,
lowered from hvcc's libs/pd/poly.pd, embedded in the front end) is the row `ctlvec-test-poly-hvcc`. The `ctlvec` leg (hvcc's side
only, not in `full`) also finds hvcc defects: test_inlet DIFF on HV_SIMD_SSE, test_array_long and test_threshold
crash under HV_SIMD_SSE_FMA / AVX; pdlang's hvcc mode compares with HV_SIMD_NONE, where all three MATCH.

## 5. Proposed order of the next steps

1. **The table objects in hvcc mode**: `tabread~` and `tabread4~` are done (over a
   table nothing writes, and over a table control `tabwrite` boxes write on the run-time queue, read from the
   queue's cells of the table as hvcc's `__tabread~if` reads the HvTable its `cTabwrite` writes (`tests/cases/hvtabw.mk`);
   a table a loadbang-only `tabwrite` writes is read from the queue's cells too; a table an `array set` or a
   `soundfiler` writes, a `set` into a reader and an
   `@hv_table` are still refused, each with its cause), and `tabwrite~` with the readers over the table it writes (one writer per table, its readers all before it or all after it in hvcc's signal order; the writer
   and the `tabread~` / `tabread4~` readers may each be in a signal sub-patch, which hvcc runs contiguously at its
   place in its parent's order (`HvGraphs::before`; `tests/cases/tabsighv.mk` p358); beside a delay line inside a
   signal sub-patch too (docs/DESIGN-delay.md section 13; p359), but for a writer whose readers run after it and
   whose input reads a delay line while one of its readers feeds a delay-line object; a `set`, a second writer, an `@hv_table` and readers on both sides are
   refused, each with its cause), and `tabosc4~` over the same tables (a `set`, a table a control object other than
   `tabwrite` writes, a table control `tabwrite` boxes write in a patch the run-time queue does not hold, a
   table of fewer than 2 points, a signal into the phase inlet and, as for `expr~`, a delay line inside a signal
   sub-patch in the same patch are refused, each with its cause). `tabplay~` is done as an
   hvcc-mode vanilla row: hvcc mode reuses the pd modes' lowering (`q_tabplay_target`, `pd_tabplay`) over hvcc's
   own table rules, with a message into inlet 0 (`bang`, a float onset, `stop`) on the hvcc run-time queue plan
   (`hv_tabw_queue_plan`) and its done outlet a control outlet as in Pd; over a table control `tabwrite` boxes write it
   plays the hvcc queue's cells of the table (`tests/cases/hvtabo.mk`); it is judged against libpd in the compliance test
   suite (`tests/cases/tabsig.mk`, 12 rows, bit-identical but one at 133.36 dB), and its measured difference from hvcc and the six `p149` / `p150` rows hvcc mode does not pass
   are listed in `docs/DESIGN-compat.md`.
   A message sent to a table's name (an `[s NAME]`, a message box's `; NAME ...` part, `sinesum` included) is no
   writer of the table in hvcc mode: hvcc gives a table no receiver (pd2hv's PdTableObject.py; hv2ir groups only
   `__receive` objects under a name), so the message reaches the `[r NAME]` boxes alone and the readers
   (`tabread~`, `tabread4~`, `tabosc4~`) and a `tabwrite~` keep the saved `#A` points (`lower/eval/tabsig.rs`
   `hv_writer_of`; `tests/cases/hvplib.mk`; complexoscV2/buchla_sweep_u.pd matches hvcc). The pd modes keep the refusal.
   Beside the tables, two hv2ir removals the OWL library relies on are lowered (`lower/resolve.rs`): a `hip~` /
   `lop~` with nothing connected to its signal inlet reads hvcc's zero buffer (`HV_ZERO_INLET_CLASSES`; another class
   keeps "no connection into ..."), and an `s~` fed only by a `*~` hvcc deletes (k 0, nothing on its right inlet) reads
   +0 when its `r~` feeds only `dac~`s or `*~`s into `dac~`s (`hv_dead_send`); ChiptuneGroovebox_v2.pd matches hvcc.
2. **The OWL library's host-input couplings** (MIDI couplings, host parameters beside a signal edge),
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
4. **Run-time messages into the signal graph**: `hilbert~` is done: hvcc mode drops a
   symbol-only message into a constant-argument `biquad~` inlet 0 (its `[msg clear]`), matching hvcc's libs/pd
   biquad~.pd receivers, which act only on a float (`control/plan.rs` `hv_biquad_drops_ctl_msg`, `control/sim.rs`,
   `lower/resolve.rs` `resolve_fanin`; the `tests/cases/hvhilbert.mk` rows `philbert_abs-hvcc` /
   `philbert_clearfire-hvcc`, exact and line-exact native and wasm32). A FLOAT / LIST coefficient message into a `biquad~` inlet, which
   changes the filter at run time, stays refused (`tests/patches/hvhilbert/` `philbert_floatmsg` / `philbert_listmsg`), as does every
   message into another signal-only object; the pd modes keep their `set` / `clear` refusal. Still open: `lop~`'s
   signal right inlet.
5. **The small classes**: `bitsafe~` is done (test_bitsafe is the row `hvcyclone-test-bitsafe-hvcc` of `tests/cases/hvcyclone.mk`). `poly` is done in hvcc mode: the
   front end builds the box from hvcc's libs/pd/poly.pd, embedded verbatim (`crates/pdlang-front/src/hvcc_poly.pd`; a
   `poly.pd` found in the file's dir or on `-I` wins, as in hvcc), and the run-time queue lowers its body (a synchronous
   counting loop through a `spigot`, `$0-` voice tables written and read by control `tabwrite` / `tabread` across
   canvases). test_poly is the suite row `ctlvec-test-poly-hvcc` (`tests/cases/ctlvec.mk`) and the 15 rows
   `hvctl-ppoly270_*-hvcc` of `tests/cases/hvctl.mk` (voice allocation with
   and without stealing, a repeated pitch, a note-off of a pitch not held, velocity 0, `stop`, `clear`, `poly 1 1`,
   `poly 64 1`, `poly` and `poly 3` with fewer arguments, two boxes, one inside an abstraction used twice, one fed from
   host parameters and an event) are exact vs hvcc's own C (trace and audio); the libpd and pdlang modes refuse
   the box. A host-fed `poly` whose patch also sends `clear` from a host event was refused by the run-time
   queue when this was measured (its depth refusal: the message chain nested more than 256 boxes deep in a loop
   through poly.pd's `f`: poly.pd's `Clear` counting loop is unrolled, `docs/DESIGN-control-runtime.md` section 86;
   the loop texts name the user boxes, section 100.5 there); with `stop` only, or
   load-driven, it builds.
   The counting loop (`crates/pdlang-control/testdata/polycount/`, probes `pc223a`-`i`) builds on the run-time queue as a
   `QStmt::Loop`: `qsim.rs` `send_loop` gates the loop to the WIDENED counting-loop shape only, and a finite,
   exactly-unrollable recursion (the vanilla `until`) keeps unrolling into its plain program byte-for-byte
   (`ActiveKey::widened_hdr`). The suite rows `hvctl-pc223a_n0_print-hvcc` .. `hvctl-pc223d_twice_print-hvcc`
   (static), `hvctl-pc223g_n8_both-hvcc` (a print and a `sig~`) and `hvctl-pc223h_host_print-hvcc` (host-fed, through
   the widened loop; `tests/cases/hvctl.mk`) are exact vs hvcc's own C, trace and audio. `pc223i` (host-fed `sig~`)
   compiles but has no print to trace. The load-fed `sig~` probes `pc223e`/`f` do not compile: their signal path takes
   the static load-time schedule, which refuses the `spigot` ("value computation is not modelled"), though the queue
   builds the loop.
   Control `tabwrite` / `tabread` over a plain-named table lower in hvcc mode:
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
   The `$0-` tables of an abstraction instance lower: `crates/pdlang-control/testdata/hvtabqabs/`
   (five lowered probes `hq230a`-`e`, the suite rows `hvctl-hq230a_write_read-hvcc` .. `hvctl-hq230e_two_instances-hvcc`
   of `tests/cases/hvctl.mk`, exact vs hvcc's own C, native and wasm32; one refused probe `hq230f`). The loader resolves `table \$0-t \$1` of each abstraction instance to its own name (`$0` of the
   instance, from 1001) and the parser flattens the instance into its own canvas (node index / `SUB_BASE`), so each
   instance's table has its own name. Lowered: such a table in an abstraction instance or a plain sub-patch
   (`hq230a`-`d`); two instances of one abstraction own two tables with two names and two cell ranges (`hq230e`).
   Tables accessed across canvases lower (`docs/DESIGN-control-runtime.md` section 82): hvcc takes a table as one public name whichever
   canvas holds the `table`, `tabwrite` and `tabread` boxes (hvcc native and emcc print the same trace on all five
   shapes, `crates/pdlang-control/testdata/hvtabqabs/probes/hq230g_*`, the suite rows `hvctl-hq230g_*-hvcc`: a top table with its accesses in a `pd sub`; the
   `$0-` table of an abstraction with its accesses in a `pd sub`; two sub-patches, one writing and one reading and
   writing; the top table written by an abstraction; the top table written at the top and read in a `pd sub`), and the
   loader has already resolved `$0` per abstraction instance, so the resolved name keys the cells. The rule: the
   name resolves to one declared table (a second declaration is refused by `table_defs`), accesses from any canvas.
   The spliced poly.pd builds on the queue (`queue-diag --all`: `queue: OK`, 4892 flat statements, far below
   `MAX_QUEUE_STMTS`; also for `polyx 64 1`) and prints hvcc's trace on test-poly.pd line for line (the suite row
   `ctlvec-test-poly-hvcc`).
   `symbolatom` is done: in hvcc mode it is
   libs/pd/symbolatom.pd's `__var` started as hash(`symbolatom`), lowered toward print-only successors
   (the suite rows `hvctl-psa_load-hvcc` and `hvctl-psa_arith-hvcc`). `else/popmenu` is done
   (section 2).
6. **Gate the census**: done. The census rows are the compliance suite's `hvscope` rows (`tests/cases/hvscope.mk`,
   run by the `tests` leg of `full`), each compared with hvcc's own C, so a row that moves is seen; the scope's acceptance
   is this page with every refused row gone or listed.
