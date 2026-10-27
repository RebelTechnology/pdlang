# pdlang — Plan (MUTABLE; the judge revises this each cycle)

> Goals are fixed in `CHARTER.md`. This plan is *how* we pursue them and **will
> change** as we learn. Revised by the judge each cycle. Version it in the
> heading.

**Plan version:** 4 (judge, post-cycle-3)
**Current phase:** Phase 1 — Three targets on the slice (native DONE, wasm32 DONE; now OWL/thumbv7em)
**Last updated:** 2026-10-27 (cycle 3 judge ruling)

> **Cycle-3 status (judge):** ACCEPT. **Slice 0 → wasm32 is independently
> verified end-to-end — a SECOND target now actually RUNS pdlang's own IR.** I
> confirmed the toolchain is real (ran `wasmtime --version` = wasmtime-cli
> 13.0.0, `wasm-ld --version` = LLD 11.0.0, wasi-sdk-12 clang 11.0.0 — all
> execute on this host), rebuilt pdlang fresh (`cargo build` 8.09s exit 0,
> llvm-sys 110.0.4 / inkwell 0.4.0), and **emitted the wasm object MYSELF** via
> `pdlang render-emit-wasm`. Read `emit_object_for_triple` in `lib.rs`: it is
> pure inkwell (`TargetMachine::write_to_file(FileType::Object)`) reusing the
> SAME `build_slice0_module` — **not clang** (D8 honored). The emitted object is
> `file format wasm`, defines `pdlang_render` in CODE, datalayout `p:32:32`
> (true wasm32), **0 fast-math flags** (C2), `llvm.fma.f32`/`fabs` present. I
> linked it against the non-DSP shim (which imports `pdlang_render` as `*UND*` —
> the DSP comes solely from pdlang's object) and **ran `render.wasm` under
> wasmtime → exactly 384000 bytes = 96000 f32** (test-osc.pd geometry). Ran the
> candidate oracle on MY OWN wasm build: `candidate len 96000 == hvcc 96000`
> (length asserted first), `snr_cluster(hvcc, pdlang_wasm) = inf dB`, PASS, exit
> 0. I did NOT trust the `inf`: I diffed my wasm buffer against a real hvcc
> build0 render — **max |diff| = 0.000e+00, 0 of 96000 samples differ**
> (bit-identical, non-silent peak 0.9997, all nonzero), and the oracle
> discriminates (wasm vs wasm×1.001 = 60 dB, not inf). So **G1 holds on the wasm
> output** and **G2's second target is a real RUN, not "it links"** (D7). The inf
> is genuine for this deterministic patch (same IR, same f32 lowering as native),
> not a vacuous artifact. **One real reproducibility snag found:**
> `harness/wasm_candidate.sh` needs an **unexported** env var `PDLANG_WASM` with
> no default, so the candidate path silently fails (rc=1 → harness exit 5) for
> anyone who doesn't already have it set — the engineer's result was real but the
> launcher is not self-contained. Folded into standing Task B2 (the CI entry point
> must set its own env). Focus advances to the **third target: OWL/thumbv7em**.
> **Standing Tasks B1 (git) and B2 (CI tiers) are now scheduled into cycle 4** —
> the tree has grown wasm files and B1 (R7) must land before the ARM build matrix
> is added.
>
> **Cycle-2 status (judge):** ACCEPT. **Slice 0 (native) is independently
> verified end-to-end.** I re-ran `cargo build` (8.25s, exit 0, llvm-sys
> 110.0.4), `pdlang render-emit` (verifier-clean; the DSP `.ll` is real inkwell IR
> — phasor `lshr`/`or`/`bitcast`, polynomial `fmul`s, and `llvm.fma.f32` +
> `llvm.fabs.f32` intrinsics, **no fast-math flags**), linked pdlang's `.o` with
> the non-DSP C shim and ran it (384000 bytes = 96000 f32, exact geometry), and
> re-ran the candidate-mode harness (`snr_cluster(hvcc, pdlang) = inf dB`, lengths
> asserted 96000==96000, PASS). I did NOT trust the `inf`: I loaded both buffers
> and confirmed pdlang is **non-silent** (peak 0.9997, energy 47960) and
> **sample-for-sample identical to hvcc build0** (max diff 0.0, 0 samples differ),
> and that the oracle still discriminates (pdlang vs pdlang×1.001 = 60 dB, not
> inf). So **G1 holds on pdlang's own native output** and **G3's IR signal path
> is proven** (machine code shows `vfmadd213ss`/`vfmadd231ss` with the x2/x3/x5
> muls kept separate — true FMA, no contraction). The inf is a legitimate
> property of this deterministic patch, not a bug or a vacuous artifact. Focus
> advances to **Phase 1**: the SAME slice → wasm32 (then OWL).
>
> **Cycle-1 status (judge):** ACCEPT. Foundations independently verified —
> toolchain truth (`docs/TOOLCHAIN.md`), the SNR-cluster oracle (hvcc-vs-hvcc =
> inf dB on test-osc.pd, 1% perturbation = 40 dB so it discriminates), and the
> inkwell plumbing (verifier-clean native `.o`, three triples construct).

## Strategy (from the design docs & KB)

Emit **LLVM IR directly via inkwell (Rust)**; do **not** use MLIR for v1. Keep
hvcc as the parity oracle. Prove the architecture on a **one-oscillator vertical
slice end-to-end across all three targets** before widening object coverage.
Ship the runtime as **bitcode**, LTO it with the patch. Gate everything on an
**SNR-cluster parity harness** plus a **cycles/sample + ELF-size benchmark**.

## Phases (roadmap, not contract)

- **Phase 0 — Foundations & vertical slice** *(DONE, cycles 1–2)*
  - Toolchain truth, inkwell plumbing, SNR oracle — all verified (cycle 1).
  - Vertical Slice 0: `osc~→dac~` → native renderer emitted as real LLVM IR;
    `snr_cluster(hvcc, pdlang) = inf dB` (bit-identical), independently verified
    (cycle 2). First proof of G1 on pdlang's own output and G3's IR signal path.
- **Phase 1 — Three targets on the slice** *(current)*. Same Slice-0 graph →
  wasm32 *(DONE, cycle 3 — a real wasmtime run clusters with hvcc, inf dB;
  independently verified)*, then **OWL/thumbv7em** *(current)* — needs an ARM
  linker + the OwlProgram platform wrapper. Flush out the ARM wrapper + on-device
  (or emulated) render early.
- **Phase 2 — Fusion + vectorized math, measured.** Prove the perf thesis on the
  slice vs hvcc (cycles/sample), with fast-math opt-in + parity held.
- **Phase 3 — Object breadth.** Port objects in dependency order (signal math →
  filters → tables/delays → control → MIDI → expr), differential-testing each
  against hvcc, until `tests/pd/**` passes = feature parity (G1). The native Pd
  **parser** (G3's parser half) lands here — Slice 0/1 hand-construct the graph.
- **Phase 4 — Harden.** Full benchmark matrix, reproducible build, docs, OwlProgram
  corpus on-device.

## Current focus (what the next cycle's tasks serve)

Phase 1, **Slice 0 → OWL/thumbv7em** (the third and last slice target), **plus
the two standing infra tasks now that the tree has grown wasm files**. Native and
wasm32 are both proven (G1 parity + G3 IR path on each; G2's one-IR-many-targets
mechanism demonstrated by `emit_object_for_triple` reusing the SAME
`build_slice0_module`). The honest ordering is unchanged and reconfirmed cycle 3:
**codegen is not the blocker, link + run is.** The TargetMachine for
`thumbv7em-none-eabihf` already constructs (cycle 1); what is ABSENT is
`arm-none-eabi-*` (linker + newlib) and the OwlProgram platform wrapper, and
there is no on-device target here — so a *run* likely means an emulator
(`qemu-system-arm`/`qemu-arm`) or an on-device path if one can be reached. As with
wasm, cycle 4's FIRST job is to establish an ARM **link-and-run** path and prove
it on a trivial module BEFORE any DSP; only then emit Slice 0 to a thumbv7em
object via pdlang's OWN TargetMachine (D8), link with the ARM wrapper, run, and
feed the render to the candidate oracle (new target, same equal-length-first
contract — R5 re-applies). **A blocked-at-install ARM result is an honest, valid
outcome** (OWL is integration-heavy per R4); do NOT fake a thumb parity number or
pass a wasm/native rebuild off as an ARM run (C6).

Scheduled alongside: **Task B1 (git init in place)** must land this cycle BEFORE
the ARM build matrix grows (closes R7; the tree now carries wasm artifacts that
are unversioned), and **Task B2 (two-tier CI + first real unit test + clippy
component)** — fixing the `PDLANG_WASM`-not-self-contained snag the judge found in
`wasm_candidate.sh` by having the CI entry point set its own env.

## Open risks (judge maintains)

- **R1** Cross-target **link + run** is the blocker, not codegen (re-confirmed
  every cycle). **wasm is now RESOLVED (cycle 3):** a working user-space wasm
  toolchain is installed at `$HOME/.local/wasm-toolchain/` — **wasi-sdk-12
  (`wasm-ld` = LLD 11.0.0, clang 11.0.0)** + **wasmtime-cli 13.0.0**; the judge
  re-ran all three `--version` and linked+ran pdlang's own wasm object. *Note for
  reproducibility:* wasi-sdk 16/20 need glibc 2.27 (host is **2.26**), so
  **wasi-sdk-12 is the pinned working linker**; py-wasmtime must be 1.0.1 on
  py3.7 (the standalone `wasmtime` CLI is the robust runner). **ARM is now the
  live blocker:** `arm-none-eabi-gcc`/newlib ABSENT, no OWL SDK/platform wrapper,
  and no on-device ARM target here. *Mitigation:* cycle 4 task 4.1 is an
  install-ARM-linker-+-prove-a-trivial-thumb-module-runs step (likely via
  `qemu-arm`/`qemu-system-arm` since there is no board) BEFORE any thumb parity
  claim. Prefer user-space installs; record exactly what fails — a blocked ARM
  cycle is an honest outcome (R4).
- **R2** *(CLOSED, cycle 2)* Matching hvcc's `osc~` numerically. Resolved: hvcc's
  osc~ is an integer-phase phasor + 5th-order polynomial sine with true `fmaf`
  (NOT a wavetable — Plan's original premise was wrong); pdlang reproduces it
  bit-for-bit (inf dB). Documented in `docs/SLICE0-OSC-NOTES.md`, verified.
- **R3** *(CLOSED, cycle 2)* FP parity non-determinism on the slice. For this
  deterministic patch pdlang is bit-identical to hvcc; the oracle is proven to
  discriminate (60 dB on a 0.1% perturbation). Non-determinism re-opens only when
  a patch with RNG/`[random]` or a cross-target FP path enters (track per patch).
- **R4** *(now LIVE, cycle 4)* Bare-metal/OWL integration-heavy — the current
  target. Needs `arm-none-eabi-*` (+newlib), the OwlProgram platform wrapper, and
  a way to actually RUN (no board here → likely `qemu`). Expect this to be the
  hardest slice target; a diagnosed install-blocked result is acceptable (C6).
- **R5** *(wasm CHECKED, cycle 3; re-applies to ARM)* Render-geometry contract.
  The candidate oracle asserts equal length before SNR; the **wasm** renderer
  matched 96000==96000 (judge-reproduced), and `wasm_candidate.sh` additionally
  asserts the requested geometry == the shim's compiled-in 48000/480/100 before
  emitting (exit 7 on mismatch — never a mislabelled buffer). **The same
  length-first assertion must be re-checked for the thumb/ARM renderer** — an ARM
  run writing a different layout must fail as geometry, not pass as parity.
- **R6** Input-less driver suffices for Slice 0/`osc~→dac~` — unchanged. Patches
  needing signal *inputs* still need an input-feeding driver (defer).
- **R7** *(SCHEDULED into cycle 4 as Task B1)* Durability: still **no git repo
  under `pdlang/`** — all artifacts (now including the new wasm files) are
  on-disk only, unversioned, not portable. **Must land this cycle BEFORE the ARM
  build matrix grows.** `git init` in place (C3, no clone), commit owner pinned to
  `martin@rebeltech.org` (D9).
- **R8** *(new, cycle 3)* **Harness reproducibility: `wasm_candidate.sh` is not
  self-contained** — it requires an unexported env var `PDLANG_WASM` with no
  default, so the harness candidate path silently fails (rc=1 → harness exit 5)
  for any worker who hasn't exported it. The engineer's PASS was real, but a judge
  running the documented command verbatim gets a false "candidate failed". *Fix:*
  Task B2's CI entry point (`ci/run.sh full`) must set `PDLANG_WASM`/`WASMTIME`
  itself (and the build env), so a fresh shell reproduces the gate with one
  command. Low severity (no goal at risk) but it undermines the "every claim is a
  re-runnable command" discipline, so close it with B2.

## Decisions log (append-only; judge maintains)

- D0 (setup): Rust + inkwell, direct LLVM IR, no MLIR for v1 — per KB verdict.
- D1 (setup): hvcc is the parity oracle; SNR-cluster, per-target, never bitwise.
- D2 (setup): vertical-slice-first; `osc~→dac~` is Slice 0.
- D3 (cycle 1, judge): LLVM major pinned to **11** (`inkwell llvm11-0`,
  `llvm-sys 110.0.4`, `LLVM_SYS_110_PREFIX=/usr`) — the only LLVM installable via
  yum here. Revisit only if a later-LLVM feature is needed and installable.
- D4 (cycle 1, judge): Slice 0 may **hand-construct** the `osc~→dac~` graph in
  Rust; the native Pd parser (G3's parser half) is deferred to Phase 3 breadth.
  Rationale: prove the IR→audio→parity path first (vertical slice) before the
  parser; both are required for G3 eventually, but the slice de-risks the harder
  (codegen/parity) half first.
- D5 (cycle 1, judge): Target sequence **native → wasm → OWL**, driven by linker
  availability (R1), not by target difficulty alone.
- D6 (cycle 2, judge): hvcc's `osc~` is confirmed a **phasor + 5th-order
  polynomial sine with true fmaf**, not a wavetable. pdlang reproduces it via
  `llvm.fma.f32`/`llvm.fabs.f32` intrinsics (true FMA, no contraction), giving
  bit-identical output. This is the canonical osc~ recipe for the parser later.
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
- D11 (cycle 3, judge): **The pinned wasm toolchain for this host is wasi-sdk-12
  (`wasm-ld`=LLD 11) + wasmtime-cli 13.0.0**, installed under
  `$HOME/.local/wasm-toolchain/`. wasi-sdk 16/20 are rejected (host glibc 2.26 <
  required 2.27); py-wasmtime is pinned to 1.0.1 for py3.7. Treat the standalone
  `wasmtime` CLI as the canonical runner. Reusing LLVM major 11 for the wasm
  linker (same as D3) is a happy accident worth keeping.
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
