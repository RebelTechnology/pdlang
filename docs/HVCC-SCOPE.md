# What pdlang's hvcc mode compiles of what hvcc compiles (D7)

Cycle 162 (w3-hvscope, GOALS D7 step 1, G9), report-only then; gated in `full` since cycle 163 (D7 step 2). D7: every class of mainline hvcc's
`docs/reference/objects/supported.md` lowered in hvcc mode or listed with a backlog item, and hvcc's `tests/*.py`
passing native + wasm in hvcc mode, gated in `full`, except the tests hvcc skips or comments out and the D103
oracle-blocked ones, each listed. This page is the starting census and the order of D7's next steps. Measured on
project master b63cd4d7 + this branch (no `src/` change), the image `pdlang-ci:c31`, mainline hvcc v0.17.3
(`6fa166d`, the bind-mounted oracle checkout). Commands and wall times: `35ea9b65:harness/evidence/hvscope-cycle162/RESULTS.md`.

## 1. Method

**The class table** (`harness/hvcc-scope.tsv`, written by `harness/hvcc_scope.py --build`, re-measured by `--check`):
one row per object or abstraction listed in supported.md's sections Message Objects, Signal Objects, Cyclone, Other
externals and Supported Abstractions (214 rows). Each row gets one typical probe:

| source of the box | rows | probe |
|---|---|---|
| vanilla Pd 0.56-5 creates it (`harness/forms/vanilla-0.56-5.tsv`) | 173 | `harness/forms/vanilla.py`'s args probe unchanged: its typical creation arguments and partners, a `[loadbang]` into a control box's left inlet, `[sig~ 1]` into every signal inlet, every outlet observed; ports as Pd reports them when it opens the box |
| one of Pd's extra abstractions (hilbert~, complex-mod~, rev1~, rev2~, rev3~) | 5 | the same probe, the abstraction files (committed unchanged in `harness/testdata/hvscope-cycle162/pd-extra/` from the pinned Pd archive) next to it |
| an hvcc library abstraction (pd2hv `libs/cyclone`, `libs/else`, `libs/heavy`) | 23 | the same probe shape, ports read from the abstraction's top-level inlets / outlets |
| an hvcc built-in binop (cyclone's `equals~` ... `notequals~`, pd2hv `PdBinopObject`) | 6 | the same probe shape, two signal inlets, one signal outlet |
| shipped by neither hvcc nor Pd (the ELSE library's `else/above` ...) | 7 | the bare box, unconnected |

Three deliberate deviations from vanilla.py's probe, each from supported.md or hvcc itself: `expr~ $v1+1` instead of
Pd 0.56's saved `expr~ \$v1+1` (hvcc's expr~ parser rejects the escaped form: `arpeggio.NoMatch: Expected '-' or '~'
...`, first build of this cycle; hvcc's own tests/pd/signal_expr patches use `$v1`); `lop~ 1000` with its right inlet
unconnected ("right inlet does not support signals"; with `[sig~ 1]` there hvcc still generates C and pdlang refuses
it, B70); the atom boxes as `#X floatatom` / `#X symbolatom` records.

Two verdicts on the same probe file: **hvcc** = `hvcc.compile_dataflow` in the image's hvcc venv (`generates C`, or
its first error; Python's `random` pinned so the cRandom_init seeds are fixed) and **hvcc mode** = `pdlang
-fcompat=hvcc -c` (`lowered`, `refused: <first error line>`, `unknown` or `error`). A probe the static route refuses
is compiled again with vanilla.py's idle `[r pin]` queue variant (`lowered: on the run-time queue route only`: `log`);
hvcc mode seeds an unseeded `noise~` / `random` with its default now (docs/CLI.md `--noise-seed`), so no row needs a
seed retry. A lowered row means pdlang compiles the probe, not that its output was compared (the suites
below compare output).

**The suites table** (`35ea9b65:harness/evidence/hvscope-cycle162/leg_counts.py`, from this cycle's leg logs in
`35ea9b65:harness/evidence/hvscope-cycle162/logs/`): per `tests/*.py`, its test methods (`hvcc_scope.py --suites`), the ones
hvcc skips or comments out, the D103 oracle-blocked ones, the `ci/run.sh` leg that runs them, whether `full` runs that
leg, and the methods that pass native and wasm, written "N of M (K run)" (M = methods including commented-out ones,
K = methods hvcc does not skip).

## 2. The class table: totals

| supported.md section | rows | hvcc generates C | hvcc mode lowers (of those) | hvcc mode refuses (of those) |
|---|---|---|---|---|
| Message Objects | 108 | 108 | 107 | 1 |
| Signal Objects | 67 | 67 | 66 | 1 |
| Cyclone | 26 | 26 | 26 | 0 |
| Other externals | 3 | 2 | 2 | 0 |
| Supported Abstractions | 10 | 3 | 3 | 0 |
| **total** | **214** | **206** | **204** | **2** |

Of the 204 lowered rows, 203 lower plainly (`noise~` and `random` with the default seeds) and `log` only on the
run-time queue route. Cycle 164 (w1-hvtabread, D7 step 3) lowered `tabread~` and `tabread4~` (hvcc's own libs/pd graphs,
`lower/resolve.rs` `resolve_hv_tabread`; gated vs hvcc in `tabsig-hv`). Cycle 165 (w1-hvtabwrite, D7 step 3) lowered
`tabwrite~` (libs/pd/tabwrite~.pd's control part on the run-time queue, `QSim::send_hv_tabw`, and
`__tabwrite_stoppable~f` in the signal loop, `lower/eval/tabsig.rs` `hv_tabw_sample`; the two readers read the table it
writes; gated in `tabsig-hv`, 35ea9b65:harness/evidence/hvtabwrite-cycle165/RESULTS.md). `tabosc4~` lowers as
libs/pd/tabosc4~.pd builds it (a front-end split into the abstraction's `phasor~` and a reader of `phase * (n - 2)`
with linear interpolation, `lower/eval/tabsig.rs` `expand_hv_tabosc`; over a table nothing writes or one top-level
`tabwrite~` writes; the frequency as a message, a signal or a receive, the phase inlet; gated in `tabsig-hv` by the
`harness/testdata/hvtabosc-cycle192/` probes, inf dB native and wasm). `bitsafe~` / `cyclone/bitsafe~`
lower as their libs/cyclone/bitsafe~.pd body's one op, `__bitsafe~f` (`lower/resolve.rs` `cyclone_un`; hvcc mode only;
gated by test_bitsafe and the `harness/testdata/bitsafe-cycle191/` probes, NaN / +-inf / denormal / after `/~ 0`, inf dB
native and wasm). `popmenu` / `else/popmenu` lower as libs/else/popmenu.pd builds them (`inlet -> float 0 -> outlet`,
the same body as `knob`; the GUI send name is argument 7, the receive name argument 6, PdParser.py:575-587 at 6fa166d;
`control/desugar.rs` `GUI_NAME_ARGS` and `else_knob_as_knob`; hvcc mode only: in the pd modes it is ELSE's compiled
object and stays refused; the `harness/testdata/popmenu-cycle194/` probes, inf dB native and wasm, traces equal to
hvcc's on the host-parameter oracle). `hilbert~` lowers as Pd's extra abstraction builds it (four constant-argument
`biquad~`, each fed a `[msg clear]` into inlet 0 from the abstraction's control inlet): hvcc mode drops a symbol-only
message into a constant-argument `biquad~` inlet 0 (cycle 222, w1-hilbert; `control/plan.rs` `hv_biquad_drops_ctl_msg`,
`control/sim.rs`, `lower/resolve.rs` `resolve_fanin`), because hvcc's libs/pd/biquad~.pd receivers
(`sBiquad_k_onMessage`, `cBinop_k_onMessage`) act only on a float, so the symbol leaves the loadbang-seeded
creation-arg coefficients unchanged — the filter pdlang already folds; gated vs hvcc by the
`harness/testdata/hilbert-cycle222/` probes (`philbert_abs`, `philbert_clearfire`), inf dB native and wasm. A float /
list message into a `biquad~` inlet changes a coefficient at run time and stays refused (B13). The 8 rows hvcc itself does not compile: `pdnam~` (it needs a `.nam` model file; hvcc's checkout has
none: `FileNotFoundError`) and the seven ELSE abstractions `else/above`, `else/add`, `else/avg`, `else/car2pol`,
`else/sysrt.in`, `else/sysrt.out`, `else/trig2bang` (neither hvcc nor Pd ships them: hvcc "Don't know how to parse
object", pdlang `unknown`). They need the user's abstraction or model; pdlang refuses `pdnam~` as an unsupported class.

## 3. Where pdlang refuses what hvcc compiles (2 rows), by cause

| cause | rows | pdlang's first error (abridged) | backlog item |
|---|---|---|---|
| signal-rate table objects | `tabplay~` | done outlet into a control object: "signal edge from `tabplay~` outlet 1 into the control object `print`: B97, hvcc's done bang, is a signal-to-control dispatch pdlang does not lower in hvcc mode yet ..."; a driving message into its inlet 0: "message edge from `msg` into `tabplay~` inlet 0: pdlang does not lower `tabplay~` in hvcc mode yet (hvcc builds it from libs/pd/tabplay~.pd and `__tabread_stoppable~f`): it needs a run-time-queue signal target ... and the `__tabread_stoppable~f` player ..., which are one design" (see section 5 point 1 for the pieces left) | B88, B97 |
| control classes | `poly` | "hvcc builds `poly` from its libs/pd/poly.pd body; pdlang's run-time control queue now lowers its counting loop and its same-canvas voice tables, but two shapes remain unlowered: the voice tables ... are declared in the `poly` instance's top canvas and written and read ... inside its `NoteOn` / `NoteOff` / `Stop` / `Clear` sub-patches ...; and the per-voice scan fans a `spigot`-gated message loop across the voices into a dispatch program the queue refuses as too large" (measured by splicing poly.pd into test-poly.pd and listing the queue's refusals) | B52, B131; also the unrun test_poly vector |

A `biquad~` fed a FLOAT / LIST message into an inlet still refuses as "a message edge into a signal-only object"
(B13: a run-time coefficient message changes the filter); the hilbert~ census row no longer hits it because its
`[msg clear]` is symbol-only and hvcc mode drops it (section 2).

## 4. The suites table

`leg_counts.py`'s output, this cycle's runs (logs in `35ea9b65:harness/evidence/hvscope-cycle162/logs/`):

| tests/*.py | methods | hvcc skips / comments out | D103 oracle-blocked | leg | in `full` | native | wasm |
|---|---|---|---|---|---|---|---|
| test_control.py | 108 | test_select | test_list_store2 (documented, not run: hvcc's own emcc build prints garbage, hvN = G, hvE != G; `docs/DESIGN-control-runtime.md`; p52e, the same patch with numeric lists, is a row) | ctlvec-pdlang | yes | 105 of 108 (107 run) | 105 of 108 (107 run) |
| test_control_expr.py | 48 | test_complex_expr2 (commented out) | - | ctlexpr | yes | 47 of 48 (47 run) | 47 of 48 (47 run) |
| test_midi.py | 14 | test_midiin | test_midiin (`midivec --all`: hvcc's native build prints 0 of the golden's 465 lines) | midivec | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_midi_out.py | 14 | test_midiout (no golden file) | - | midivec | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_signal.py | 2 | - | - | sweep (corpus rows verbatim_test-line, verbatim_test-phasor-control; SNR vs hvcc, not vs hvcc's golden .wav) | yes (`sweep_quick`) | 2 of 2 (2 run) | 2 of 2 (2 run) |
| test_signal_cyclone.py | 14 | test_bit_shift | - | cyclone | yes | 13 of 14 (13 run) | 13 of 14 (13 run) |
| test_signal_expr.py | 50 | test_var_types, test_complex_expr2 (commented out) | - | sigexpr | yes | 48 of 50 (48 run) | 48 of 50 (48 run) |
| test_speed.py | 2 | the whole module (`raise unittest.SkipTest()`) | - | bench (bench_pd.py's speed/ rows, a number, not a pass) | no | - | - |
| test_speed_avx.py | 1 | the whole module | - | bench (the same tests/pd/speed patches) | no | - | - |
| **total** (without the speed files) | **250** | | | | | **241 of 250 (243 run)** | **241 of 250 (243 run)** |

The 2 methods hvcc runs that no gated leg passes: **test_poly** (`poly`, B52 / B131: refused with the inner shapes of
libs/pd/poly.pd, section 3) and **test_list_store2** (oracle-blocked, above). The `ctlvec` leg (hvcc's side
only, not in `full`) also finds hvcc defects: test_inlet DIFF on HV_SIMD_SSE, test_array_long and test_threshold
crash under HV_SIMD_SSE_FMA / AVX (B32); pdlang's hvcc mode compares with HV_SIMD_NONE, where all three MATCH.

## 5. Proposed order of D7's next steps

1. **The table objects in hvcc mode**: `tabread~` and `tabread4~` are done (cycle 164, D7 step 3 first part: over a
   table nothing writes; a table a control `tabwrite` writes, a `set` or a float into a reader and an `@hv_table` are
   still refused, each with its cause), and `tabwrite~` with the readers over the table it writes (cycle 165, D7 step 3
   second part: one writer per table at the top level, its readers all before it or all after it in hvcc's signal
   order; a `set`, a second writer, a writer in a sub-patch, an `@hv_table` and readers on both sides are refused, each
   with its cause), and `tabosc4~` over the same tables (a `set`, a table a control object writes, a table of fewer
   than 2 points, a signal into the phase inlet are refused, each with its cause). `tabplay~` is measured and still
   refused (cycle 232, evidence `cycle232-worker1-4i2ut3a9/MEASURE.md`): no piece is lowerable alone. Cycle 233
   (evidence `cycle233-worker1-r8z1ul8x/`) sharpened the refusal to a `tabplay~`-specific one naming the pieces left
   and did not land (a) / (b): keeping them out of an unverifiable half-build is the step-5 exit, since neither is
   observable (hence SNR-measurable against hvcc) without the other. A driving message into inlet 0 (`bang`, a float
   onset, `stop`) is refused "pdlang does not lower `tabplay~` in hvcc mode yet (hvcc builds it from
   libs/pd/tabplay~.pd and `__tabread_stoppable~f`): it needs a run-time-queue signal target ... and the
   `__tabread_stoppable~f` player ..., which are one design" (`control/plan.rs` `HV_TABPLAY_INLET_REFUSAL`); the done
   outlet into a control object is refused "B97, hvcc's done bang, is a signal-to-control dispatch ..."
   (`HV_TABPLAY_DONE_REFUSAL`). What remains is one design: (a) a queue signal target with cells for onset / length /
   stop / start from libs/pd/tabplay~.pd's control part (`__switchcase set bang stop`, the onset `__var` clamped by
   `max 0` / `min` (n - 1), the `slice 1 2` length; `__switchcase` and `slice 1 1` already exist in `libs.rs`), (b) a
   hvcc-mode `__tabread_stoppable~f` player in `eval/tabsig.rs` matched to `HvSignalTabread.c` (head / end / playing,
   negative-onset wrap, the per-`HV_N_SIMD`-block advance and end-stop), and (c) for the done-bang outlet B97's
   signal-to-control edge (a dispatch from the signal function with an in-block stamp; only the per-process
   `__hv_bang~` post exists). A shape with the done outlet unconnected still needs (a) and (b). The front end cannot
   splice tabplay~.pd to measure the pieces (it refuses `pd @hv_obj` boxes in a user abstraction). The pd modes already lower all five over constant and run-time tables (gated in
   `tabsig-pd` / `vanobj-pd`); hvcc mode needs hvcc's own semantics (C3: matched against hvcc). B-OP7's `tabwrite~`
   loopers: the plib report in 35ea9b65:harness/evidence/hvtabwrite-cycle165/RESULTS.md section 4.
2. **The OWL library's host-input couplings** (B-OP7: MIDI couplings, host parameters beside a signal edge, `pd
   @hv_obj`), measured by `plib` / `plib-gate`, not by this census (its probes take no host input).
3. **Control that reads a signal**: `env~` / `snapshot~` / `threshold~` / `sig2float~` where no route takes them, the
   general signal -> control edge, and `tabplay~`'s done-bang (B97). `samplerate~` is done: hvcc mode
   lowers it on the run-time queue from the verbatim libs/pd/samplerate~.pd (`[samplerate(` -> `system`, the run-time
   `(float) sr`; `control/plan.rs` `hv_samplerate_entry`), traces equal to hvcc's on the host-parameter oracle
   (`harness/testdata/srtilde-cycle219/` `psr_print`, `psr_msgs`) and `psr_audio` (into `sig~`) inf dB native and wasm.
   `bang~` is done: hvcc mode lowers it on the run-time queue from the verbatim libs/pd/bang~.pd (`[loadbang]` and
   `[r __hv_bang~]` into its outlet; `control/plan.rs` `hv_bang_entry`), and the module posts hvcc's per-process()
   `__hv_bang~` bang after each call, stamped with that call's start, so it runs first in the next call
   (`lower/build.rs` `wrap_ctx_process_hv_bang`, `lower/queue_init.rs` `emit_hv_bang_post`); traces equal to hvcc's on
   the host-parameter oracle over calls of 48 to 144 samples (`harness/testdata/bang-cycle220/` `pbang_print`,
   `pbang_mix`) and `pbang_audio` (a counter into `sig~`) inf dB native and wasm. A `bang~` beside a host parameter
   keeps the host-parameter refusal. The pd modes keep both classes refused.
4. **Run-time messages into the signal graph**: `hilbert~` is done (cycle 222, w1-hilbert): hvcc mode drops a
   symbol-only message into a constant-argument `biquad~` inlet 0 (its `[msg clear]`), matching hvcc's libs/pd
   biquad~.pd receivers, which act only on a float (`control/plan.rs` `hv_biquad_drops_ctl_msg`, `control/sim.rs`,
   `lower/resolve.rs` `resolve_fanin`; the `harness/testdata/hilbert-cycle222/` probes `philbert_abs` /
   `philbert_clearfire`, inf dB native and wasm). A FLOAT / LIST coefficient message into a `biquad~` inlet, which
   changes the filter at run time, stays refused (B13; `philbert_floatmsg` / `philbert_listmsg`), as does every
   message into another signal-only object; the pd modes keep their `set` / `clear` refusal. Still open: `lop~`'s
   signal right inlet (B70).
5. **The small classes**: `bitsafe~` is done (test_bitsafe is in the `cyclone` leg). `poly` needed four run-time queue
   shapes in hvcc mode: a synchronous counting loop through a `spigot` (libs/pd/poly.pd's `pd count`, shape A, done)
   and control `tabwrite` / `tabread` of `$0`-named tables written at run time (shape B, done for the same-canvas
   case); the cycle-231 re-measure (below) found two more still open — shape C (the voice tables used cross-canvas)
   and shape D (the voice-scan spigot loop that exceeds the dispatch cap). Only once all four are lowered can poly.pd's
   body be spliced like the other queue abstractions and test_poly join `ctlvec-pdlang` (B131). The counting loop is measured, not lowered
   (`harness/testdata/polycount-cycle223/`): fed at load with no signal consumer it already passes (the static
   schedule simulates the finite recursion, `pc223a`-`d`); fed from a host parameter, or into a `sig~`
   (`pc223e`-`i`), the queue refuses it ("the run-time control queue dispatch program is too large (or a
   synchronous message loop)", on `<` and on the `spigot`'s `@hv __if`) in every mode, pd modes included. The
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
   real patch keeps its `QUEUE_SIZE_REFUSAL`), the flat-body analyses' loop handling (the `build_queue.rs` structural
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
   `pipebound.rs`) and the pd-mode `makefilename` domains (Rule I) refuse a loop that writes a cell when consulted
   (`loop_writes_refusal`); `timed.rs` runs before the queue and never sees a loop. Proven by
   `control/qloop_real_tests.rs`: every probe's golden trace (`C: 0` .. `C: N-1`) on the reference machine, the
   `sig~` probes' last count, `pc223a`-`d`'s static schedule unchanged by the switch. A3 (w1-poly-loop-shaped) is
   done: `loops_on` returns `true` for every real build (`LOOPS_TEST` is now a force override, `None` = the real
   default on), and `qsim.rs` `send_loop` gates the loop to the WIDENED counting-loop shape only. A finite,
   exactly-unrollable recursion (the vanilla `until`) re-enters its exact header, which a re-entry no longer matches
   (`ActiveKey::widened_hdr`), so it keeps unrolling into its plain program byte-for-byte; only a loop formed through
   the widening retry pushes a `QStmt::Loop`. So the queue builds the loop for every `pc223a`-`i` probe (`dev
   queue-diag`: `queue: OK`), and the `param_vectors` leg gates the five print trace rows `pc223a`-`d` (static) and
   `pc223h` (host-fed, through the widened loop), each line-exact vs hvcc. `pc223i` (host-fed `sig~`) compiles but has
   no print to trace. The load-fed `sig~` probes `pc223e`/`f`/`g` still do not compile: their signal path takes the
   static load-time schedule, which refuses the `spigot` ("value computation is not modelled"), though the queue
   builds the loop. Their future audio gating is B131's `.audio.txt` line.
   Shape B step B1 (control `tabwrite` / `tabread` over a plain-named table, hvcc mode) is done:
   `harness/testdata/hvtabq-cycle229/` (10 probes, gated in `param_vectors` through `paramvec-rows.txt`, trace
   line-exact vs hvcc native and emcc). The queue splices libs/pd/tabwrite.pd and tabread.pd for a control `tabwrite` /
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
   Shape B step B2 (the `$0-` tables of an abstraction instance) is done: `harness/testdata/hvtabqabs-cycle230/`
   (five lowered probes `hq230a`-`e`, gated through `paramvec-rows.txt`, line-exact vs hvcc native and emcc; one refused
   probe `hq230f`). The loader resolves `table \$0-t \$1` of each abstraction instance to its own name (`$0` of the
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
     loop across the N voices into a dispatch program that exceeds `MAX_QUEUE_STMTS` (50_000, `params.rs`), reported
     as "the run-time control queue dispatch program is too large (or a synchronous message loop)" on the `spigot`'s
     `@hv __if` (node 8388663). This is NOT the counting-loop shape the A3 loop path folds (that path is gated to the
     WIDENED `pd count` shape only, `qsim.rs` `send_loop`, `qloop_real_tests.rs`); poly's voice scan is a different
     synchronous spigot fan-out that inlines and blows past the cap. Folding it needs a new loop / outline recognition
     (a spigot-gated fan-out across a bounded voice count). Size: comparable to shape A (cycles 223-228). The two
     refusals are reported together by `queue-diag --all`, so shape D is present regardless of shape C.
   Decision (step 5): neither shape is a small, independent, provable piece that lands within one task without
   touching non-owned front-end files (C) or building a new loop shape (D), so w1-poly-splice landed only the
   independent, safe, measured change — it sharpened `POLY_HV_REFUSAL` (`check_hv_poly`, `poly_tests.rs`) to name
   shapes C and D exactly and to stop claiming the now-built A and B as blocking — and left `poly` refused. The
   `hvcc-scope.tsv` census row and `test_poly`'s absence from `ctlvec-pdlang` are unchanged. `poly`'s row and refusal
   move only once BOTH shape C (cross-canvas voice tables) and shape D (the voice-scan spigot loop) are lowered, then
   poly.pd's body is spliced and test_poly joins `ctlvec-pdlang` (B131).
   Shape C is done (the measure above is superseded; `docs/DESIGN-control-runtime.md` section 82): the canvas test
   in `bq_hv_mtab_init` was a safety predicate, not a need of the cells. hvcc takes a table as one public name whichever
   canvas holds the `table`, `tabwrite` and `tabread` boxes (hvcc native and emcc print the same trace on all five
   shapes, `harness/testdata/hvtabqabs-cycle230/probes/hq230g_*`: a top table with its accesses in a `pd sub`; the
   `$0-` table of an abstraction with its accesses in a `pd sub`; two sub-patches, one writing and one reading and
   writing; the top table written by an abstraction; the top table written at the top and read in a `pd sub`), and the
   loader has already resolved `$0` per abstraction instance, so the resolved name keys the cells. The rule now: the
   name resolves to one declared table (a second declaration is refused by `table_defs`), accesses from any canvas.
   Shape D did not reproduce: on the base, `queue-diag --all` of the spliced poly.pd lists the twelve `tabwrite`
   refusals and then the `spigot`'s `@hv __if` "too large" refusal (listed only after `--all` removed the twelve
   boxes); on the branch it lists none (`queue: OK`, 4892 flat statements, far below `MAX_QUEUE_STMTS`; also for
   `polyx 64 1`), and the spliced abstraction prints hvcc's trace on test-poly.pd line for line (`param_vectors`: pdlang
   native and wasm vs hvcc native and emcc). `poly` itself stays refused, with `POLY_HV_REFUSAL` saying so (census
   204 of 206 unchanged): the box is admitted once its own rows (voice allocation with and without stealing, `stop`,
   `clear`, `poly N 0`) are gated against hvcc.
   `symbolatom` is done (B78): in hvcc mode it is
   libs/pd/symbolatom.pd's `__var` started as hash(`symbolatom`), lowered toward print-only successors
   (`harness/forms/symbolatom.md`, `harness/testdata/symbolatom-cycle221/`). `else/popmenu` is done
   (section 2).
6. **Gate the census**: done in cycle 163 (D7 step 2): the `hvcc-scope` leg (`hvcc_scope_run` in `ci/run.sh`, from
   `35ea9b65:harness/evidence/hvscope-cycle162/hvscope-leg.patch`) is a leg of `full`, so a row that moves is seen; D7's
   acceptance is this page with every refused row gone or listed.
