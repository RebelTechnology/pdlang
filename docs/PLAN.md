# pdlang — Plan (MUTABLE; the judge revises this each cycle)

> Goals are fixed in `CHARTER.md`. This plan is *how* we pursue them and **will
> change** as we learn. Revised by the judge each cycle. Version it in the
> heading.

**Plan version:** 64 (judge, post-cycle-62)
**Current phase:** **Phase 3 — breadth.**
**pdlang passes 99 of hvcc's 108 `tests/test_control.py` run vectors** line-exact vs golden AND hvcc `HV_SIMD_NONE`, native + wasm, ARM link,
and gates the 6 expect vectors (105 of 108 gated). Left: test_poly (`poly`, B52, parked: needs a non-flat `libs/pd` expander + run-time tables)
and two ORACLE-BLOCKED vectors (D103): test_select (B53) and test_list_store2 (B43: hvcc's own emcc build ≠ golden). hvcc's `test_signal.py`
(2 vectors) passes; its other `tests/pd/signal` patches have no `dac~` and are not test vectors. **`test_midi.py`: 13 of 14** MATCH (host input
through `pdlang_send_message`; test_midiin oracle-blocked, D103). **`test_midi_out.py`: 13 of 13** non-skipped vectors MATCH (host output through
`pdlang_host_send`; test_midiout @SkipTest upstream, `midiout` refused). **`test_signal_cyclone.py`: 12 of 13** non-skipped vectors MATCH (only
test_bitsafe, `expr~`, Phase 5). Not started: the `expr` suites (Phase 5). **74 signal objects + 89 control
objects (matrix count, aliases once); 12 verbatim `tests/pd/signal` patches + 99 verbatim control vectors + 26 MIDI vectors + 12 cyclone vectors,
all gated.**
Gate: corpus 247 rows (gated leg 164-196 s at N=1), `sweep-err` 193, `sweep-neg` 17, `ctlvec-pdlang` 99 run vectors + 6 expect rows + 117 probes +
17 negatives + 20 long-render rows (261 rows), `cyclone` (12 test_signal_cyclone vectors + 13 probes + 2 negatives, 27 rows), `midivec` (13 test_midi + 13 test_midi_out vectors + 15 probes + 2 negatives, 43 rows), `paramvec` (45 host-parameter / run-time-control / audio-input / signal sub-patch probes, 30 with audio incl. OwlProgram HeavyTest.pd, witch-template.pd and template.pd, + 6 negatives + 2 OWL descriptor rows, 53 rows), `cli_hygiene`, `pdtree_corpus` (quick; asserts Hvcc ≠ Pdparse = the D1 + D2 + S5 carriers), `model`
tier (delay + control + timed legs, 15 timed rows); non-gating `inexact=1` (`o3_neg_hi`, B40) / `nonfinite=11` (B30). The tree front end
(`pdtree::load_patch_file`, `Compat::Hvcc`, abstractions flattened, `#X array` records finalized as pd2hv does) feeds ONE graph-walking lowering
pass (`slice0::build_graph_module`, GUI value objects desugared first by `control::desugar_gui`) with TWO state ABIs: `pdlang_render` (the oracle
path) and the host-owned `pdlang_ctx_size` / `pdlang_init` / `pdlang_process` (`docs/STATE-ABI.md`, incl. control-table storage 4s and the
deferred `list store` `send` delivery 4qa-4qe, signal → control cells 4qf-4qk), plus the optional `pdlang_host_print` import; the control
simulator / queue planner lives in `Project/src/control.rs`. Signal → control (`snapshot~`, `threshold~`, a sub-patch `inlet~`'s control half)
runs on the timed path only (several root `snapshot~`s since cycle 56; values reach `print`). A `receive` with no in-patch sender never fires and prints a clang-style `warning:` (D102), except the MIDI input
receivers, which the host drives through `pdlang_send_message(ctx, hash, delay_ms, atoms, n)` (STATE-ABI "Host message input"). A send to an
`__hv_<x>out` name (the MIDI output objects) calls the optional host import `pdlang_host_send(ctx, hash, ts_samples, floats, n)` (STATE-ABI
"Host output"); **host parameters (cycle 58):** `r <name> @hv_param [min max default type]` / `@hv_event` / `@raw` / `@owl` receives are host
receivers driven through `pdlang_send_message` (floats, or a bang for `@hv_event`), the matching sends call `pdlang_host_send`, and
`pdlang_param_info(index, *info)` exports a descriptor equal to hvcc's metadata (STATE-ABI "Host parameters"). **Run-time control into the
signal graph (cycle 59):** pd2hv's `var` at a control-only vanilla signal binop inlet (+ hv2ir `fc`, the arg-less `+~`/`-~` k = 0), and the
run-time queue writing ctx cells (the var's value; `osc~`'s phase increment) read by the HV_SIMD_NONE per-sample loop after that sample's due
messages (STATE-ABI "Run-time control into the signal graph"); run-time `pow`. **OwlProgram `HeavyTest.pd` runs** (audio inf dB + send-hook /
`print` trace, native + wasm). **Cycle 60:** the same coupling WITHOUT a host parameter (an in-patch `metro` / `del` source takes the run-time
queue path), and every hvcc ControlBinop / ControlUnop evaluated on the queue as HvControlBinop.c / HvControlUnop.c (libm `nobuiltin` / exact
intrinsics, D-OP1). **Audio input (cycle 61):** `adc~` on the ctx ABI only for a patch that has it (`pdlang_process_in(ctx, in, out, n)` +
`pdlang_num_inputs()`, STATE-ABI "Audio input"; every other patch byte-identical), fed by `param_vectors.py` one shared f32 input read bit-for-bit
by pdlang, hvcc native and emcc; the render ABI (sweep path) still refuses `adc~` (B73). **All three local OwlProgram Pd patches run** —
HeavyTest.pd, witch-template.pd, template.pd: audio inf dB + trace + descriptor, native + wasm. Gated by `ci/run.sh paramvec` (42 rows, 21 with
audio). **Signal sub-patches (cycle 62, B-OP3 S5):** `inlet~` / `outlet~` in `pd` sub-canvases (nested) and in user abstractions are
flattened in pdlang's own front end as hvcc does (x-ranked lets per canvas, a let = a pass-through, fan-in in hvcc's fold order); the root-level
refusal is kept; hvcc's speed patches `test-00-fire.pd` / `test-01-fire.pd` now stop at `env~` / `random` (S5 leftovers: B74).
**`test_signal_cyclone.py`: 12 of 13**
non-skipped vectors MATCH (comparison + bitwise, cycle 56; the transcendental ops as `nobuiltin` libm calls — hvcc's HV_SIMD_NONE calls the same
libm, so no row needs the libm bar — and pd2hv's `var` for a control-only comparison inlet, cycle 57); left: test_bitsafe (`expr~`, Phase 5).
Several root `snapshot~`s per patch run in hvcc's signal order; a timed tree too large for the bound is retried with an 8 kHz sample-rate floor
(STATE-ABI "Cycle 56").
**Toolchain:** pinned container `ci/Dockerfile`, image `pdlang-ci:c30` = `sha256:de3392f0…cfb1` (LLVM 23.1.4 + `inkwell =0.11.0` `llvm23-1`, Rust
1.99.1, wasi-sdk 34.0, wasmtime 50.0.0, ARM GNU 15.2.1-1.1, gcc 13.3.0, Python 3.12.3 hvcc venv, emcc 6.0.13). `ci/run.sh` re-execs itself through
`ci/container.sh`.
**Oracles (C1, per target):** native = hvcc C built by gcc 13.3; wasm = hvcc C built by emcc 6.0.13 under wasmtime 50 (D54); ARM = emit +
hard-float link only (D16). Control vectors: hvcc's golden trace + hvcc `HV_SIMD_NONE` stdout, line-exact (long-render rows: hvcc native + emcc
only); expect rows: hvcc's own notification + a pdlang refusal naming the cause. Maths: the libm bar (CHARTER C1, D-OP1) for rows that differ
only by libm vs hvcc's approximation — no row uses it yet. **hvcc references are built ONCE per run (N=1, operator 2026-10-29)**; the judge runs
one stability sweep (`ci/run.sh sweep --n 4 --emcc-n 2`) whenever a cycle changes the hvcc pin, the container or the harness code that builds
hvcc — last run cycle 61 (243/243 inf).
**Bench:** see BENCH-HISTORY row 62 — no emit change on the bench path (numbers carried from row 53).
**Next: cycle 63 (K=1):** `w1-fire1` — hvcc's own speed patch `tests/pd/speed/test-01-fire.pd`, blockers in order (quoted first): `random`
with hvcc's per-build seed (B54) on the run-time queue, run-time `bp~` centre frequency and `line~` targets from the queue (B70), `#X msg`
with `,`; target: test-01-fire a full run row MATCHING hvcc native + emcc (seeds read from hvcc's build), or its next blocker measured;
every other patch byte-identical. Toward a G4 benchmark on hvcc's own performance patches.
Phase 2 stays CHARACTERIZED; IR opt / fast-math = Phase 4; DevX suite (clang-style CLI/diagnostics, D57, B57) = Phase 4; `expr` family Phase 5 (D26).
Open risks **R15** (cross-target numerics), **R19** (scratch isolation), **R26** (control layer), **R28** (hvcc's speed patches, run-time
control into filters / ramps). APPROVALS queue EMPTY. No open operator request.
**Last updated:** 2026-10-30 (cycle 62 judge ruling, Plan v64)

## Strategy (from the design docs & KB)

Emit **LLVM IR directly via inkwell (Rust)**; do **not** use MLIR for v1. Keep
hvcc as the parity oracle. Prove the architecture on a **one-oscillator vertical
slice end-to-end across all three targets** before widening object coverage.
Ship the runtime as **bitcode**, LTO it with the patch. Gate everything on an
**SNR-cluster parity harness** plus a **cycles/sample + ELF-size benchmark**.

## Phases (roadmap, not contract)

- **Phase 0 — Foundations & vertical slice** *(DONE)*. `osc~→dac~` emitted as real LLVM IR, inf dB vs hvcc.
- **Phase 1 — Three targets on the slice** *(DONE)*. Native, wasm32 and thumbv7em from one IR; ARM is emit + link
  only (D16).
- **Phase 2 — Fusion + vectorized math** *(CHARACTERIZED)*. Benchmark harness and baseline exist; IR optimisation and
  fast-math move to Phase 4 (D28).
- **Phase 3 — Object breadth + native Pd patch parser** *(CURRENT)*. Port objects in hvcc dependency order (signal
  math → filters → tables/delays → control → MIDI), each differential-tested against hvcc, until hvcc's
  `tests/pd/**` vectors pass = feature parity (G1), **excluding the `expr` family** (`expr`, `expr~`, `fexpr~`;
  Phase 5, D26). The front end is the `pdlex` / `pdtree` tree parser (BACKLOG B-OP3). Grammar + engine survey in
  `docs/RESEARCH-parsers-and-grammars.md` (Part A, patch EBNF).
- **Phase 4 — Harden.** Full benchmark matrix, reproducible build, docs, OwlProgram
  corpus on-device, **plus validation + benchmarking against VANILLA PURE DATA**
  (not just hvcc) — vanilla Pd is the ground-truth reference implementation, added
  as a THIRD renderer via libpd (`libpd_process_float` where the hvcc driver calls
  `hv_processInline`) in the existing SNR-cluster oracle + bench harness, yielding a
  ground-truth `snr(pd, pdlang)` and a `pd`-vs-`pdlang` cycles/sample number (D27).
  How: `docs/RESEARCH-vanilla-pd-validation.md`.
  **Plus the DevX test suite (D57, operator):** build the LLM-judged developer-experience suite from
  `docs/PROPOSAL-DEVX-SUITE.md` (suite v0 first), produce the baseline DevX report on the then-current pdlang, and let that
  report drive the clang-style CLI and diagnostics work.
- **Phase 5 — The `expr` family (own phase, D26).** `expr`/`expr~`/`fexpr~` is an
  embedded expression *language* with its own grammar, ~40 functions, typed slots
  (`$f/$i/$v/$s`) and (for `fexpr~`) a per-sample feedback recurrence — a second
  compiler inside pdlang. It gets a dedicated phase, built as pdlang's OWN parser +
  LLVM-IR emitter. **Explicitly NOT** by integrating or wrapping hvcc's expr
  compiler (no hvcc expr→C→bitcode stopgap, reversing the earlier "prebuilt bitcode
  first" note): the deliverable is a native expression front end that lowers
  straight to inkwell IR, same proven recipe as the osc~ slice, parity-gated by the
  SNR oracle against hvcc's `tests/test_signal_expr.py` / `test_control_expr.py`
  vectors. **First step is a RESEARCH SPIKE** (see D26) on existing Rust/LLVM
  expression engines before any build — seeded by `docs/RESEARCH-parsers-and-grammars.md`
  (Part B expr EBNF, Part C engine survey).

## Current focus (what the next cycle's tasks serve)

*(Replace this section each cycle: it holds only the next cycle's focus. Past cycles are in PROGRESS.md.)*

**hvcc's speed patch test-01-fire.pd (G1 breadth toward G4; B54 + B70 + `#X msg` with `,`; R28) — cycle 63, K=1 serial: w1-fire1.**
- **w1-fire1 (G1, G3, toward G4).** After S5, hvcc's `tests/pd/speed/test-01-fire.pd` (a `delay` loop drawing `random` values into `line~`
  envelopes and `bp~` centre frequencies over `noise~`, in four signal sub-patches) stops at `random`; its next measured blockers are a run-time
  `+` into `bp~` inlet 1 and an `#X msg` with `,` (into `line~`). hvcc bakes each `random`'s seed into its C (`cRandom_init(..., seed)`, like
  `noise~`), so an oracle exists when the harness reads the build's seeds. Quote first (ControlRandom, the `bp~` coefficient update on a
  message, `line~`'s message forms, a message box with `,`), then lower in order on the run-time queue; every other patch byte-identical.
  Target: test-01-fire a full run audio row MATCHING hvcc native + emcc, or the exact next blocker measured; fresh probes per lowered class.

**Do NOT this cycle:** `env~` and `moses` (test-00 / test-02 blockers, next), B74, the render-ABI `adc~` (B73), B71, `expr~` / test_bitsafe,
`midiout`, `poly` (B52), run-time table access, B43 / B53 / test_midiin (oracle-blocked, D103), B61, B63, B64, B65 (b)-(d) (f), B68, the
clang-style CLI beyond new refusal texts (D57, B57), IR opt / fast-math (B22), > 2 output channels (B28), B-OP1, B-OP4, B55, B58.

## Open risks (judge maintains)

*(Open risks only. When a risk closes, remove it and record the closure in the PROGRESS ruling.)*

- **R28** *(OPEN — hvcc's speed patches, cycle 62 judge)* hvcc's own performance patches (`tests/pd/speed/test-0*-fire.pd`) are the natural
  G4 benchmark, but they need run-time control into filters and ramps (`random` → `bp~` frequency, message boxes with `,` → `line~`), `env~` and
  `moses`, and their `random` / `noise~` outputs need the build's seeds read from hvcc's C. Never a wrong output today (refused). Scheduled
  cycle 63 (w1-fire1: test-01-fire first).

- **R15** *(OPEN — cross-target numerics)* **Transcendentals use each target's libm.** Native lowers to glibc, wasm to
  wasi-libc / emcc, ARM to newlib at link time; control unops/binops are folded at compile time with the host glibc.
  Under D-OP1 small differences from hvcc are accepted under the C1 libm bar: measure and report them, never work around
  them. Known: glibc `fmaxf(-0,+0)` = −0 vs wasi/emcc +0 → refused (B41); signal `(int)(in*f2sc)` at |f| ≥ sr/2 is C UB
  and native vs emcc hvcc differ (B40); ARM newlib agreement unmeasured.

- **R19** *(OPEN, cycle 24 — infra)* **Harness/CI scratch dirs are keyed on `KIROCREW_SCRATCH`, not per process.** `harness.py` uses
  `$KIROCREW_SCRATCH/pdlang_harness` and `ci/run.sh` uses `$KIROCREW_SCRATCH/pdlang_ci_build` + a shared `CARGO_TARGET_DIR`; two concurrent
  runs in one scratch collide (judge cycle 24: overlapping runs returned "NO RESULT", never a false pass). Parallel workers share their
  parent's scratch. *Mitigation (no infra edit needed):* every parallel worker exports `KIROCREW_SCRATCH=$KIROCREW_SCRATCH/<worker-id>`
  before ANY build/harness/CI command (cycle-25 tasks carry this). A per-process harness dir is a later infra change (operator).

- **R26** *(OPEN — G1 breadth)* **The remaining hvcc verbatim tests need more of the control/message layer.** Lowered so
  far: the static loadbang schedule, the run-time ctx queue (`metro`, control `line`, `del`), `print`, value / routing /
  list / timed objects, abstractions with `$0` / `$N`, loadbang order, control tables, GUI value objects, receives with no
  in-patch sender (never fire, warning), `list store` `send` (deferred delivery). `snapshot~` / `threshold~` / the `inlet~` control half (timed path). 99 of hvcc's 108 control run vectors and
  12 verbatim `tests/pd/signal` patches are gated. Host message input (MIDI input receivers, cycle 54) and host output (MIDI output sends,
  cycle 55) lowered; several root `snapshot~`s, the cyclone comparison / bitwise signal objects and the B62 sample-rate-floor retry (cycle 56);
  the cyclone transcendental objects and control-only comparison inlets (cycle 57); host parameters `@hv_param` / `@hv_event` / `@raw` /
  `@owl` on the control-only run-time queue + the descriptor (cycle 58); a run-time control value into a signal binop var / `fc` /
  `osc~` frequency in a host-parameter patch, run-time `pow` (cycle 59, OwlProgram HeavyTest.pd runs); the same coupling without a host
  parameter + every ControlBinop / ControlUnop on the run-time queue (cycle 60); `adc~` audio input on the ctx ABI (cycle 61); signal sub-patches (cycle 62).
  Still open: the render-ABI `adc~` (B73), the other queue → signal targets (B70), the text-keyed no-parameter eligibility (B71), `midiout`, `poly` (needs a non-flat
  `libs/pd` expander + run-time table access), signal-rate table objects, signal → control on the run-time queue path, `env~`, `moses`
  (B19, B39, B49, B52–B58, B61, B65, B74). Tables are folded at compile time only (no run-time table access yet). Mitigation: model each new class first
  (`harness/control_model.py`), then lower it and gate the verbatim vectors as they land; every judge writes fresh probes from
  the quoted hvcc code (j23 found B59, j27 found B61, j30 found B62, j38 found B65, j44 found B69, j46 found B71).

## Decisions (binding only; judge maintains)

*(Only decisions that still bind the loop. Add a decision only when it sets a lasting rule or direction;
cycle rulings, merge notes and evidence go in PROGRESS.md, and the next cycle's plan goes in Current focus and
TASKS.md. Remove a decision when it is superseded or done; git history keeps it. Earlier entries removed in the
operator cleanup of 2026-10-29 are in git history before that commit; a removed D-number cited elsewhere is
explained by that cycle's ruling in PROGRESS.md / PROGRESS-ARCHIVE.md.)*

- D0 (setup): Rust + inkwell, direct LLVM IR, no MLIR for v1 — per KB verdict.
- D1 (setup): hvcc is the parity oracle; SNR-cluster, per-target, never bitwise.
- D7 (cycle 2, judge): For a cross-target slice, **the parity claim requires a
  real RUN on that target**, not just an object emit. wasm "it links" ≠ done;
  Phase-1 wasm is not accepted until its render feeds the candidate oracle. (G2
  is "a real audio render on each target", per charter.)
- D8 (cycle 2, judge): pdlang must emit the wasm object via **its own inkwell
  `TargetMachine`** (the G3 path), not via clang `--target=wasm32`; clang is only
  acceptable for the non-DSP shim, exactly as the native shim is C/Rust glue.
- D9 (operator, 2026-10-27): **git commit owner is `martin@rebeltech.org`** (set
  repo-local, not global). Every pdlang commit is authored by that identity.
  Standing Task B1.
- D10 (operator, 2026-10-27): **Two-tier verification gate** (standing Task B2):
  `quick` = fmt/clippy + `cargo test` (every change); `full` = quick + SNR-cluster
  audio comparison vs the hvcc baseline, per target (before a cycle is accepted /
  an object is added). Engineer runs `quick` during work; judge runs `full` before
  ACCEPT and must not accept a cycle whose `full` tier is red.
- D12 (cycle 3, judge): **Cross-target harness launchers must be self-contained.**
  `wasm_candidate.sh` needs an unexported `PDLANG_WASM`, so the documented
  candidate command fails for a fresh shell (R8). Going forward every candidate
  launcher and the CI entry point (Task B2) sets its own env (toolchain paths +
  artifact paths), so any worker reproduces a parity gate with one command and no
  manual `export`. The ARM launcher must follow this from the start.
- D13 (operator, 2026-10-27): **The judge maintains a Language Compliance Matrix**
  (`docs/COMPLIANCE-MATRIX.md`) — per Pd object: parser status (G3) and audio
  verification status (G1), per target. It is a STANDING judge duty, refreshed
  once per judge cycle from VERIFIED evidence only (C6), and survives the judge's
  per-cycle rewrite of `TASKS.md` because it is governed here. Object surface =
  hvcc `core/hv2ir/HLang*.py` + `generators/ir2c/`. Seeded mid-cycle-4 by operator
  request; first judge-owned refresh due the next judge wake. It is the concrete,
  per-object scoreboard for G1+G3 breadth and for catching silent drift.
- D14 (operator, 2026-10-27): **Parallel fan-out loop + C3 relaxed to git
  worktrees.** user authorized the judge to fan out several INDEPENDENT workers
  per cycle, each in its own `git worktree` (not a `cp` clone). Protocol: the judge
  authors `progress/FANOUT.json` (K workers, each a DISJOINT `owns_files` set + a
  `cycleN/<id>` branch + a worktree under `../pdlang-worktrees/`); `loop_dispatch.py`
  is a state machine over `STATE.json.stage` ∈ {awaiting_judge, fanout,
  awaiting_collect}; a COLLECTOR merges the branches to `cycleN/integration`, runs
  the full gate on the merged tree, and writes the single PROGRESS entry; a fresh
  judge then reviews. Invariants: (a) only the judge + collector write shared files
  (PLAN/PROGRESS/STATE/TASKS/CHARTER/MATRIX/FANOUT); a worker writes only its
  worktree + `progress/fragments/<id>.md` + its own FANOUT status. (b) K=1 serial
  is the default; parallelism requires the judge to CERTIFY disjoint ownership.
  (c) worktrees pruned after ACCEPT. (d) the judge reviewing cycle N is a fresh
  wake, never one of N's workers — independence preserved. Charter C3 reworded
  accordingly (the one charter change, by operator escalation per the Charter's
  own amendment rule).
- D15 (operator, 2026-10-27): **The judge bubbles operator-action blockers up to
  user via an approval queue.** `progress/APPROVALS.md` is an append-only queue
  (shared file — judge-only writes, per D14) of blockers that ONLY the human
  operator can clear (an install the agent can't do, a host-env change, physical
  hardware, a policy/security decision). STANDING judge duty, every cycle: (1) open
  a new item for any such blocker this cycle, with needs / why-the-agent-can't /
  blocks / smallest-next-step — never silently absorb an operator-action blocker as
  merely "honest-blocked"; (2) if any item is open, actively `send_message` user
  (dashboard notification) naming the open ids, so it reaches the bell and does not
  sit unseen in a file; (3) mark items `resolved` (date + how) once cleared and
  verified, never delete. Distinct from an ordinary engineering blocker the loop
  can work through itself — only true operator actions go here. Seeded mid-cycle-4
  by operator request with A1 (no `qemu-system-arm`), A2 (rustup/clippy absent),
  A3 (security gate over-matches multi-line toolchain-download probes).
- D16 (operator, 2026-10-27): **ARM-RUN validation descoped — native + wasm is the
  bar for now.** user: "Going forward, skip QEMU validation: native and wasm is
  fine for now." Effect: Phase 1 "all three targets on the slice" is **COMPLETE
  when native RUNs + wasm RUNs parity-clean AND ARM (thumbv7em) EMITS + LINKS**
  (all verified cycle 4) — the ARM *execution*/SNR step (old tasks 4.1-run/4.2-run/
  4.3, approval item A1) is dropped and A1 is resolved-by-descope. Goals unchanged:
  G2 "three targets from one IR" still holds (ARM is a real emitted+linked
  thumbv7em object from pdlang's own TargetMachine); only the ARM *run*-based G1
  parity check is deferred. The judge must NOT gate Phase-1 acceptance on an ARM
  run, must NOT spend cycles chasing qemu/OWL, and may advance to Phase 2 (fusion +
  vectorized math, measured perf vs hvcc) once native+wasm are solid. Re-open ARM
  run only if the operator re-prioritises OWL hardware.
- D19 (operator, 2026-10-27): **Benchmark regression is TRACKED, not BLOCKED.** The
  judge keeps an append-only cross-revision benchmark record at
  `progress/BENCH-HISTORY.md` — one row per accepted revision (cycle + SHA) per
  benchmarked patch, with `Δ vs prev` and a `Regression?` flag. A revision that is
  measurably slower than the previous one for the same patch is **still accepted** if
  it holds parity (G1) and meets its DoD; the slowdown is recorded and flagged with a
  one-line cause, NEVER used to fail the cycle. The hard gate stays parity + DoD only
  (C4/D10); perf is a tracked signal, not an enforced gate, until the Phase-4 G4
  verdict. Rationale (operator): regressions must be *visible across revisions* so a
  later cycle or the human can decide whether to pay one back — but an auto-block on
  perf would fight the opt-in/parity-first discipline (a parity-preserving revert is
  the right call even when it is slower). The judge maintains this every cycle that
  changes emitted code; docs/infra-only cycles carry prior numbers forward.
- D20 (operator, 2026-10-27): **Each milestone gets a RELEASE with a pinned benchmark
  + compliance record.** The judge records milestone releases at
  `progress/RELEASES.md` — cut at a **phase boundary or a human-named milestone**
  (NOT every cycle). Each release pins: the revision (SHA + cycle, local annotated
  tag `pdlang-m<N>`, `martin@rebeltech.org`, NO push — D9), a **benchmark snapshot**
  (the BENCH-HISTORY rows as of that SHA), and a **compliance record** (the rollup
  table copied from COMPLIANCE-MATRIX.md as of that SHA). A release is a durable
  comparable RECORD ("at milestone M: covered X objects, ran at Y ns/sample"), not a
  deploy — nothing is published. The judge cuts **M1 (Phase 1: three targets on the
  osc~ slice)** retroactively from the cycle-4/5 state on its next wake, then M2 at
  Phase-2 completion, from evidence it reproduced itself (C6).
- D21 (operator, 2026-10-27): **The judge MERGES the accepted integration branch to
  `master` on ACCEPT — the loop's missing invariant.** Root cause of the cycle-6
  block: the loop had NO step that ever advanced `master` through accepted work. The
  collector was told "do NOT merge to master" and the judge's accept only revised
  docs + authored the next fanout, so `master` moved only via direct operator commits
  (cycle-4 era + the A2/A3 commits). Cycle 5's entire deliverable lived solely on
  `cycle5/integration`, never merged down. R11 then correctly said "base cycle 6 on
  master HEAD" (to carry A2/A3 forward) — but master lacked cycle 5, so cycle 6 forked
  off a base missing its own foundation, which `w1-opt` hit and honestly reported as
  BLOCKED. **Fix:** on an ACCEPT verdict (and only then), the judge does
  `git checkout master && git merge --no-ff cycleN/integration`, so master is always
  the accepted tip and "base next cycle on master" (the FANOUT `base_branch` default)
  becomes TRUE by construction. If master diverged (operator commits during the
  cycle), the judge reconciles FIRST — merge master's unique commits into integration
  (or rebase), re-run `ci/run.sh full` to confirm parity holds, then merge to master;
  if reconciliation conflicts non-trivially or breaks parity, leave master untouched
  and record a blocker (C5). PARTIAL/REJECT never merges. Local-only, no force-push,
  no push (D9/C5). Worktree pruning moves to this same ACCEPT step. Wired into
  `loop_dispatch.py` (JUDGE PART 1 merge step + COLLECT no-merge note). **Cycle 6 is
  the first cycle this applies to:** its judge wake must reconcile cycle5/integration
  (which carries cycle 5 + the D19/D20/D21 governance commit `3ed5a60`) with master's
  A2/A3 commits, land the result on master, and re-base cycle 6 on that — before the
  optimization task can run.
- D22 (operator, 2026-10-27): **Explicit branch/worktree ownership per role.** To
  remove ambiguity about who may touch what: the **JUDGE** owns the `master` branch
  and the **central worktree** (repo root) — the only role that checks out, commits,
  or merges on master (this is where verify + merge-on-ACCEPT, D21, happen). Each
  **ENGINEER worker** owns ONLY its own branch `cycleN/<id>` and its own worktree
  under `../pdlang-worktrees/` — never master, integration, the central worktree, or
  another worker's refs. The **COLLECTOR** owns the **integration branch**
  `cycleN/integration` — it merges worker branches into integration (in the central
  worktree, lent by the judge) but never advances master. Codified in Charter C3,
  the dispatcher docstring, and all three role prompts in `loop_dispatch.py`. A role
  operating outside its owned refs is a C3 violation to report, not a shortcut.
- D26 (operator, 2026-10-27): **The `expr` family gets its own Phase 5; build a
  native parser + IR emitter, do NOT integrate hvcc's expr compiler; first step is a
  research spike.** Three parts, per user:
  (1) **Scope move.** `expr`/`expr~`/`fexpr~` is pulled OUT of Phase 3's object-breadth
  sweep and given a dedicated **Phase 5** (after Phase 4 harden). Rationale: expr is an
  embedded expression *language* with its own grammar, ~40 functions, typed slots
  (`$f/$i/$v/$s`) and a per-sample feedback recurrence for `fexpr~` — a compiler inside
  the compiler, not an object to port, so it does not belong in the breadth pass.
  (2) **Approach change — reverses the earlier "prebuilt bitcode first" note.** Phase 5
  is about building pdlang's OWN expr parser and LLVM-IR emitter. Do **NOT** integrate,
  wrap, or shell out to hvcc's expr→C compiler as a bitcode stopgap. The deliverable is
  a native Rust front end (grammar → AST → inkwell IR, scalar for `expr`/control, vector
  per-sample for `expr~`, serial-recurrence for `fexpr~`), parity-gated by the SNR
  oracle against hvcc's `tests/test_signal_expr.py` / `test_control_expr.py` vectors —
  same proven recipe as the osc~ slice, one layer down. This supersedes the
  COMPLIANCE-MATRIX note that said "keep as prebuilt bitcode initially"; the matrix
  should be updated to reflect the native-from-the-start Phase-5 plan.
  (3) **First step = RESEARCH SPIKE (before any build).** Phase 5 opens with a survey of
  existing Rust and LLVM expression engines/parsers (e.g. Rust crates: `pest`, `lalrpop`,
  `chumsky`, `nom`, `rhai`/`evalexpr`-style expression evaluators; LLVM-side: any
  reusable expression-to-IR lowering, the Kaleidoscope pattern, MLIR affine/arith if ever
  revisited) — evaluate fit, licensing, maintenance, and whether to reuse vs hand-write,
  written up as a Phase-5 research note before committing to an implementation. The osc~
  AST→IR recipe is the fallback baseline if nothing off-the-shelf fits.
  Phase 3's object list no longer lists expr; its patch-grammar parser (G3) is unaffected
  and still lands in Phase 3.
- D27 (operator, 2026-10-27): **Validate & benchmark against VANILLA PURE DATA, not
  just hvcc (Phase 4).** hvcc is a reference *compiler* with its own numeric quirks;
  vanilla Pd (Miller Puckette's `pd`) is the ground-truth reference implementation,
  and hvcc↔Pd are not guaranteed to agree. Phase 4 (harden) adds vanilla Pd as a THIRD
  reference renderer, preferably via **libpd** — whose per-block entry point
  `libpd_process_float()` is the direct analog of hvcc's `hv_processInline()` (Bela
  integration notes), so it plugs into the EXISTING SNR-cluster oracle + bench harness
  as a sibling of `render_driver.c`, reusing the geometry assertion, warmup/median/
  spread, and `ci/run.sh` tiers. Deliverables: a ground-truth `snr(pd, pdlang)`
  validation (the real G1 fidelity number — expected below the hvcc↔pdlang `inf dB`,
  since Pd and hvcc are different engines; that gap is the point), an informative
  `snr(pd, hvcc)`, and a `pd`-vs-`pdlang` cycles/sample column in BENCH-HISTORY (the
  comparison a Pd user actually cares about, G4). `pd -nogui -nrt` + `writesf~` is the
  cross-check fallback. BSD-3; deterministic-by-SNR-cluster (Pd is not bitwise-stable
  either); **Phase-4 scope only**, not a Phase-1/2 gate. Full method + caveats:
  `docs/RESEARCH-vanilla-pd-validation.md`. (Charter Definition of Success already
  names the OwlProgram corpus + SNR oracle; this makes vanilla Pd an explicit reference
  alongside hvcc — no goal change, G1/G4 unchanged.)
- D28 (operator, 2026-10-27): **Drop the like-for-like opt requirement; accept
  hvcc-`-O2`-vs-pdlang-unoptimised; defer the LLVM-15 bump to Phase-4 hardening.**
  Resolves the open A4 decision. Operator: *"I'm not interested in precise
  like-for-like comparison, having hvcc -O2 against pdlang unoptimised is fine"* and
  *"consider bumping to llvm 15 in a hardening / refinement phase, not now."*
  Consequences: (1) the R9(d) debug-vs-`-O2` asymmetry is **accepted and documented,
  not a blocker** — perf numbers are reported with the asymmetry stated plainly (C6),
  and **G4 is no longer gated on an IR mid-end**. (2) R12 ("real G4 gate = IR mid-end,
  A4-blocked") is **retired** as a blocker: there is no A4 gate anymore; perf work
  proceeds on the current toolchain. (3) The **LLVM 11 -> ≥15 bump** (A4 option b —
  gets the IR-pass C-API + `LLVMSetFastMathFlags`, which also unblocks the original
  per-kernel fast-math lever) moves to **Phase 4 (harden/refine)** as a planned
  refinement, NOT pursued in Phase 2. (4) `opt -O2` shell-out (A4 option a) is not
  needed and may stay declined under D8. APPROVALS A4 -> resolved; queue empty. Net:
  the loop is unblocked — Phase 2 can wind down (perf characterized, not maximized) and
  the project can move toward Phase 3 breadth + the patch parser, with real
  optimization revisited in Phase 4 after the LLVM bump.
  *(Its LLVM-bump clause is done: LLVM 23 since cycle 29, B6.)*
- D31 (operator, 2026-10-27): **No self-trigger; a fixed 10-minute schedule drives
  every hand-off (supersedes D23).** D23's self-trigger (each role firing
  `kirocrew cron trigger 773ba43e` as its last step) proved unreliable in practice —
  wakes repeatedly fell back to the scheduled tick because a role either ran under a
  pre-fix prompt or did not execute the final shell step, so the "less waiting" goal
  was not actually met and the cadence was unpredictable. Operator decision: REMOVE
  the self-trigger entirely. Every role now does its work, sets STATE.json to the
  next stage, and STOPS — it never fires the cron and never continues into the next
  role. The loop cron interval is set to **every 10 minutes** (was 23m), so each
  hand-off advances on the next tick (≤10 min idle, bounded and predictable). The
  independence guarantee is unchanged and in fact simpler: every role is a fresh
  scheduled wake, no role continues in its own session. The dispatcher still has no
  lock of its own; overlap is impossible because the cron session serializes one turn
  at a time and a due tick that lands on a running wake is deferred, and the
  dispatcher is idempotent (a redundant wake with no actionable stage resolves to
  `idle` and does nothing). Wired: cron message + all three role prompts + dispatcher
  docstring cadence note. NB D23's CLI-vs-MCP trigger analysis is now moot.
- D33 (operator, 2026-10-27): **STATE.json + FANOUT.json become the untracked,
  single-copy CONTROL PLANE; they live only in the central worktree and are never
  committed or merged.** Root cause fixed: STATE/FANOUT were git-tracked, so each
  branch carried its own copy. The collector wrote `awaiting_judge` on
  `cycleN/integration`, but `loop_dispatch.py whoami` runs in the CENTRAL worktree on
  master and read master's STALE copy — so after the D31 self-trigger was removed, a
  scheduled wake never saw that the cycle had advanced to the judge, and the loop
  STALLED at the collect->judge hand-off (observed on cycle 9: integration at
  `awaiting_judge` while the central worktree still read cycle-8 `fanout`, and whoami
  mis-resolved to an already-finished engineer). Fix: `.gitignore` both files,
  `git rm --cached` them, and make every role read/write them IN PLACE at the central
  absolute paths ({ROOT}/progress/STATE.json, {ROOT}/progress/FANOUT.json) with NO
  git add/commit/merge. There is now exactly ONE copy, always current, readable from
  any checked-out branch — so a scheduled wake always sees the true stage and the
  no-trigger cadence (D31) actually works. PROGRESS.md and all source stay tracked and
  versioned as before; only the two control files move off git. Parallel engineers
  flip their own status with a read-modify-write on the single central FANOUT (race
  note unchanged). Wired: .gitignore, dispatcher docstring + path block, judge PART 2
  STATE/FANOUT write, collector step 5, engineer status-flip step. Operator
  observation: this is the design flaw D31 exposed rather than created — the
  self-trigger had been masking it by carrying control implicitly across branches.
- D54 (operator, 2026-10-28 — answers the D52 oracle question): **the wasm oracle becomes hvcc-on-wasm, built with emscripten.**
  The baseline wasm audio is produced by compiling hvcc's generated C with **emscripten/emcc** (not wasi-sdk, not native gcc/glibc) and running
  it. pdlang-wasm parity (G1 wasm leg, C1 per-target) is then measured against THAT render. Native and ARM oracles are unchanged.
  - Toolchain (verified present by the operator session, nothing to install): Docker image `owlprogram:develop` ships emsdk at `/opt/emsdk`
    (`emcc` 6.0.13, `/opt/emsdk/upstream/emscripten/emcc`; emsdk's own `node` is in the image). Host wasmtime v13 is at
    `~/.local/wasm-toolchain/wasmtime-v13.0.0-x86_64-linux/wasmtime`. Installing emsdk on the dev machine is also acceptable if Docker is awkward;
    record the exact version either way (TOOLCHAIN.md) and pin it.
  - Suggested shape (the judge/engineer decide the details): `emcc -O2 -sSTANDALONE_WASM` (or node-run output) of hvcc's C + the existing
    render driver, run under the same harness `--candidate`/reference contract and geometry; keep the native-hvcc wasm comparison available as a
    secondary number during the transition so the switch is auditable.
  - Consequences to re-evaluate when the new oracle lands: R20's correctly-rounded fma helper (keep if emcc's `fmaf` is also CR — measure; if
    hvcc-on-emcc differs, parity is against hvcc-on-emcc), BACKLOG B1/R21 (`expf` — likely resolves or reframes against emcc's libm), and every
    existing wasm `inf dB` row in COMPLIANCE-MATRIX must be re-proven against the new oracle before it is claimed again (C6).
  - Operator measurement (2026-10-28, `harness/evidence/operator-emcc-fmaf/`): 2,000,002 near-halfway triples (+ the two rust-lang/libm#263
    known-bad triples) vs glibc `fmaf`: **emcc 6.0.13 `fmaf` 0 mismatches** (node and `-sSTANDALONE_WASM` under wasmtime v13); **wasi-sdk-12
    `fmaf` 7,705 mismatches** incl. both #263 triples. The bug is musl's pre-1.2.3 `fmaf` (FE_TOWARDZERO recompute, a no-op on wasm); wasi-libc
    took musl 1.2.3 in May 2022 (commit 5d8a140), after wasi-sdk-12. Known + fixed upstream — nothing to file. Hence under the emcc oracle the
    pdlang CR helper still agrees bit-for-bit (both are correctly rounded); it is kept for correctness, and B2 (its call cost) could later be
    removed by linking a fixed libc `fmaf` (newer wasi-sdk or emcc's) instead.
  - Priority: this is an **oracle-correctness** change, not backlog — schedule it in the next cycle the judge authors (it may run alongside
    breadth only if file ownership is disjoint).
- D57 (operator, 2026-10-28): **the DevX test suite (`docs/PROPOSAL-DEVX-SUITE.md`) is ADOPTED and belongs to Phase 4 (Harden).**
  Do not schedule it before Phase 4 opens. In Phase 4, build suite v0 (runner, rubric, judge prompt, calibration set, and
  scenarios A01–A02, A07–A08, C01–C06, D01, D05), run it to produce the baseline report, then use that report to plan the
  clang-style CLI and diagnostics work (proposal §8). Later suite versions (v1 multi-file / integration, v2 runtime debugging
  plus the regression gate) follow as the features they test land. The operator's answers in proposal §10 bind: a separate
  DevX judge; held-out scenarios curated by the operator outside the repo; no CLI or diagnostics work before the baseline;
  embedded target B03 on hold until pdlang is a working baseline compiler.
- D59 (operator, 2026-10-28): **PROGRESS.md keeps only the last cycle; older entries are archived verbatim.** At 332 KB / 4,479 lines,
  PROGRESS.md was too large for every role to read on every wake. After appending its ruling for cycle N, the judge runs
  `python3 loop_dispatch.py archive-progress <N-1>`, which moves every entry of cycles < N-1 verbatim and in order to
  `progress/PROGRESS-ARCHIVE.md` (append-only, judge-owned, tracked). It checks that no line is lost and does nothing on a rerun.
  The judge commits both files with its ruling on every verdict and must never move or summarise entries by hand. All roles read
  PROGRESS.md fully and grep the archive only for a specific past cycle. The first run (cycle 30 judge) moves cycles 0-28.
- D82 (operator, 2026-10-28): **Operator changes arrive on per-change `user-session-<id>` branches; the single `session` branch is retired.
  The crate directory `src/` is renamed `Project/` (so the code is `Project/src/*.rs`, not `src/src/*.rs`).** Supersedes D32's branch model.
  (1) Each user-prompted change is committed on a new branch `user-session-<id>` (`<id>` = a login or other short identifier, e.g.
  `user-session-user-1029a`), created off master, usually in its own worktree `../pdlang-worktrees/user-session-<id>`. (2) Judge PART 0
  classifies every `user-session-*` branch BEFORE merging anything: branches already an ancestor of master are removed (`git worktree remove`,
  then `git branch -d`; never forced); the rest are merged into master. A branch is NEVER merged and removed in the same wake: one merged in
  this wake is removed by a later wake. A branch with no commits of its own yet (reflog has only its creation) is skipped: the operator is still
  working on it. (3) The PART-1 step that rebased `session` onto the new master is deleted. The `session` branch and worktree were removed.
  (4) Rename: every live reference (ci/run.sh, harness/bench.sh, harness/sweep.py, docs, tasks, README, the dispatcher) now says `Project/`.
  Verbatim history (PROGRESS.md, PROGRESS-ARCHIVE.md, progress/fragments/, harness/evidence/) is left as recorded: there `src/src/X` means
  today's `Project/src/X`.
- D102 (cycle 51, judge): **a `receive` with no in-patch sender is a host entry point that pdlang's current ABI never drives.**
  hvcc keeps such a receive as an extern receiver the host may address (`hv_sendMessageToReceiver`); its own tests never send, so the
  observable trace is "never fires". pdlang has no message-input entry point (B60), so it lowers that receive as one that never fires,
  and MUST print a clang-style `warning:` naming the receive and that host message input is not implemented, so nothing is silently lost.
  "No in-patch sender" must be PROVEN: any object that can send to a name chosen at run time (`list store` `send`, `s` without an argument or
  with its right inlet fed, a `;` part with a `$` receiver) makes every unproven receive stay refused (a wrong "never fires" is a silent wrong
  trace, the B50 class: test_list_store2's `r foo` is fed by `list store send foo`).
  `@hv_param` / `@hv_event` receives (explicit host parameters, the OWL path) are B60's host entry points (lowered cycle 58); D102's
  never-fires rule holds only for a PLAIN `r` whose name is no extern. *(Lowered cycle 52: one warning per name; the only run-time-named sender, `list store` `send`, is simulated.)*
- D103 (cycle 52, judge): **an ORACLE-BLOCKED vector is neither a target nor a count.** When hvcc's OWN build of a verbatim test disagrees
  with the upstream golden on a target (hvN ≠ G or hvE ≠ G, reproduced or read from a worker log and recorded), the vector has no valid
  oracle on that target (C1 is per target): it is not scheduled, it does not count toward "N of 108", and pdlang keeps refusing the shape
  that triggers hvcc's bug rather than reproducing either output. It is listed as oracle-blocked with its BACKLOG item (today: test_select
  B53, test_list_store2 B43). A pin bump that fixes hvcc reopens it. A UAF-free twin probe (e.g. p52e) proves the rest of the patch.
- D-OP1 (operator, 2026-10-29): **Maths uses the standard library; small divergence from hvcc is accepted.** New
  kernels compute maths with libm / LLVM intrinsics, never by copying hvcc's approximations. Rows that differ only for
  that reason pass the C1 libm bar (CHARTER). The approximations already copied (the `osc~`/`cos~` polynomial) stay
  until BACKLOG B-OP4 makes the maths implementation selectable (libm, hvcc, OWL fast maths).
- D-OP2 (operator, 2026-10-29): **a daily loop auditor.** `AUDITOR.md` and `audit/` belong to the auditor: no loop role reads or edits them.
  Its `user-session-auditor-*` branches are operator changes, landed by judge PART 0 like any other `user-session-*` branch (D82).
