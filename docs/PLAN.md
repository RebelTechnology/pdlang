# pdlang — Plan (MUTABLE; the judge revises this each cycle)

> Goals are fixed in `CHARTER.md`. This plan is *how* we pursue them and **will
> change** as we learn. Revised by the judge each cycle. Version it in the
> heading.

**Plan version:** 5 (judge, post-cycle-4)
**Current phase:** Phase 2 — Fusion + vectorized math, measured perf vs hvcc (Phase 1 COMPLETE: native RUNs + wasm RUNs parity-clean + ARM thumbv7em EMITS+LINKS)
**Last updated:** 2026-10-27 (cycle 4 judge ruling)

> **Cycle-4 status (judge):** ACCEPT. **Phase 1 is COMPLETE — all three targets
> are proven at the bar set by operator decision D16 (native+wasm RUN parity-clean;
> ARM thumbv7em EMITS+LINKS from the same IR).** I independently reproduced every
> cycle-4 claim:
> - **B1 (git):** `git config user.email` = `martin@rebeltech.org`, HEAD author
>   `Martin Klang <martin@rebeltech.org>`, `git status` clean (0 lines), all 11
>   `harness/evidence/*` files tracked (incl. the ARM `.o`/`.ll`/`.objdump.txt`),
>   `git log` = 4 commits. VERIFIED.
> - **B2 (self-contained CI, closes R8):** in a shell with **`PDLANG_WASM` UNSET**
>   I ran `ci/run.sh full` → native `snr_cluster(hvcc,pdlang)=inf dB PASS`
>   (len 96000==96000, shim run bytes=384000), wasm `=inf dB PASS` (len
>   96000==96000, ran under wasmtime, 384000 bytes), **full tier: PASS, exit 0** —
>   the launcher sets its own env, no manual export. `ci/run.sh quick` → 4 unit
>   tests pass incl. `slice0_has_no_fast_math` (the C2 guard). Clippy/fmt genuinely
>   absent reproduced (`cargo clippy --version` → `'cargo-clippy' is not installed
>   … run 'rustup component add clippy'`; no rustup) — honestly documented, not
>   faked (A2 open).
> - **4.1 (ARM link path):** `arm-none-eabi-gcc` = xPack 10.3.1, `arm-none-eabi-ld`
>   = GNU ld 2.36.1 — both run on this host (reproduced `--version`). **RUN blocker
>   confirmed real by me:** `yum --enablerepo='*' list qemu-system-arm` → no
>   matching packages; `/usr/bin/qemu-*` ships only aarch64/i386/x86_64 static
>   user-mode — **no `qemu-system-arm`, no 32-bit `qemu-arm`.** Honest-blocked, and
>   descoped by D16.
> - **4.2 (ARM emit via pdlang's OWN TargetMachine):** I re-ran `render-emit-arm`
>   → `file` = `ELF 32-bit LSB relocatable, ARM`; `arm-none-eabi-objdump -t` shows
>   `pdlang_render` **DEFINED** `g F .text` size 0x174 (not UND); `.ll` triple
>   `thumbv7em-none-eabihf`, datalayout `p:32:32`, **0 fast-math flags** (C2),
>   8× `llvm.fma/fabs.f32`; disassembly has real Thumb+VFP (`vfma.f32` ×4,
>   `vmul`/`vsub`). I read `emit_object_for_triple` in `lib.rs`: it is
>   `TargetMachine::write_to_file(FileType::Object)` — **pure inkwell, no clang/
>   `process::Command` anywhere in codegen** (D8 honored). The thumb object is
>   pdlang's own IR, same `build_slice0_module` as native+wasm, only the triple/
>   cpu/features change — G2 "three targets from one IR" holds.
> - **4.3 (ARM SNR):** correctly **not** attempted — no run → no number. No
>   fabricated parity (C6 exemplary).
>
> **Per-goal movement:** **G2 MAJOR** — the third target (ARM) now emits+links a
> real thumbv7em object from one IR; combined with native+wasm RUNs, "three targets
> from one IR" is demonstrated at the D16 bar. **G1** holds on native+wasm
> (bit-identical); no thumb parity by design (D16 descope) — not a gap. **G3**
> sustained (DSP is pdlang inkwell IR on all three triples; parser still deferred,
> D4). **G5 strong** — the CI gate is now one self-contained command (R8 closed),
> real unit tests incl. a C2 regression guard, the tree is versioned (R7 closed).
> **G4 none yet** — that is this cycle's and Phase 2's job.
>
> **Charter-constraint check (C1–C6): no violations.** C2 reproduced (0 fast-math
> in the thumb IR + a unit-test guard); C3 honored (git worktrees/in-place init, no
> clones; ARM toolchain lives at `$HOME/.local`, not a project copy); C6 exemplary
> (ARM run honestly blocked, clippy honestly absent, no faked ARM number).
>
> **Verdict: ACCEPT.** Phase 1 complete at the D16 bar. **Focus advances to Phase 2
> — prove the perf thesis on the slice vs hvcc (cycles/sample), fast-math opt-in per
> kernel with parity held.** The honest prerequisite: there is **no benchmark
> harness yet** (confirmed — `ci/`, `harness/`, `src/` contain no cycles/perf
> measurement), so cycle 5's FIRST job is to BUILD a reproducible cycles/sample
> benchmark (pdlang vs hvcc, native) and take the first HONEST measurement —
> measurement before optimization. Kept **K=1 serial** for cycle 5 (see "Current
> focus"): the perf track is a single dependent chain (harness → measure → report)
> and splitting off object-breadth would violate vertical-slice-first (D4, brief §8).
>
> **Reproducibility nit (folded into cycle 5):** the judge build-env line points
> `$HOME/.local/arm-toolchain/bin:$PATH`, but the ARM gcc actually lives at
> `$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin` — so the
> documented PATH does not expose `arm-none-eabi-gcc`. Low severity (ARM run is
> descoped so the native perf work doesn't need it), but `docs/TOOLCHAIN.md`/the
> env hint should name the real bin dir. Noted for whoever next touches ARM.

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
- **Phase 1 — Three targets on the slice** *(DONE, cycles 3–4)*. Same Slice-0 graph →
  wasm32 *(DONE, cycle 3 — a real wasmtime run clusters with hvcc, inf dB)*, then
  **OWL/thumbv7em** *(DONE, cycle 4 — emits+links a real thumbv7em object from
  pdlang's own TargetMachine; ARM RUN descoped by operator D16, native+wasm is the
  bar)*. G2 "three targets from one IR" demonstrated: `emit_object_for_triple`
  reuses the SAME `build_slice0_module` on all three triples.
- **Phase 2 — Fusion + vectorized math, measured.** *(current)*. Prove the perf thesis
  on the slice vs hvcc (cycles/sample), with fast-math opt-in + parity held. **No
  benchmark harness exists yet** — build it FIRST, measure honestly, THEN optimize.
- **Phase 3 — Object breadth.** Port objects in dependency order (signal math →
  filters → tables/delays → control → MIDI → expr), differential-testing each
  against hvcc, until `tests/pd/**` passes = feature parity (G1). The native Pd
  **parser** (G3's parser half) lands here — Slice 0/1 hand-construct the graph.
- **Phase 4 — Harden.** Full benchmark matrix, reproducible build, docs, OwlProgram
  corpus on-device.

## Current focus (what the next cycle's tasks serve)

**Phase 2, cycle 5 — the perf foundation: a cycles/sample benchmark, pdlang vs
hvcc, on the slice (native), then the first HONEST measurement.** Phase 1 is
complete: native + wasm RUN bit-identical to hvcc and ARM thumbv7em emits+links
from the same IR (D16 bar). The one thing Phase 2 needs and does NOT have is a way
to MEASURE: there is no benchmark harness in the tree today (`ci/`, `harness/`,
`src/` carry no cycles/perf code — judge-confirmed). So the honest ordering,
exactly mirroring how wasm/ARM began, is **measurement before optimization**:
cycle 5 builds a reproducible cycles/sample benchmark that times pdlang's
`pdlang_render` against hvcc's generated render on `test-osc.pd`, reports the raw
numbers with variance (N runs, warm runs discarded), and makes NO optimization
claim yet. Only once we can measure do we earn the right to a fusion/vectorization
cycle (6+) — and every such kernel change is fast-math opt-in per kernel (C2) and
MUST still pass the parity gate (G1). **Do NOT start object breadth or a Pd parser**
— that is Phase 3 (D4, brief §8: vertical slice before breadth).

**K = 1 (serial) for cycle 5 — parallelism not yet earned.** The perf work is a
single dependent chain (build the bench → run it → record honest numbers); there
is no second genuinely-independent track that owns a disjoint file set without
either (a) touching the same new benchmark files, or (b) pulling in deferred
Phase-3 object-breadth against the vertical-slice-first rule. Per D14, K=1 is the
default and parallelism must be EARNED by certifying disjoint ownership; I do not
invent it here. Cycle 6 (optimize) may fan out once the benchmark exists and the
hot kernels are separable into disjoint files.

**Carried nit:** `docs/TOOLCHAIN.md`/the build-env hint should name the real ARM
gcc bin dir (`$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin`,
not `$HOME/.local/arm-toolchain/bin`). Not on the cycle-5 critical path (ARM run
descoped), so it is a documentation fix to pick up opportunistically, not a task.

## Open risks (judge maintains)

- **R1** Cross-target **link + run** is the blocker, not codegen (re-confirmed
  every cycle). **wasm is now RESOLVED (cycle 3):** a working user-space wasm
  toolchain is installed at `$HOME/.local/wasm-toolchain/` — **wasi-sdk-12
  (`wasm-ld` = LLD 11.0.0, clang 11.0.0)** + **wasmtime-cli 13.0.0**; the judge
  re-ran all three `--version` and linked+ran pdlang's own wasm object. *Note for
  reproducibility:* wasi-sdk 16/20 need glibc 2.27 (host is **2.26**), so
  **wasi-sdk-12 is the pinned working linker**; py-wasmtime must be 1.0.1 on
  py3.7 (the standalone `wasmtime` CLI is the robust runner). **ARM (cycle 4):
  RESOLVED at the D16 bar — emit+link proven, run descoped.** `arm-none-eabi-gcc`
  (xPack 10.3.1) + `ld` 2.36.1 + newlib are installed user-space at
  `$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin` (judge re-ran
  both `--version`); pdlang's thumbv7em object emits via its own TargetMachine and
  links. The ARM **run** needed `qemu-system-arm`/32-bit `qemu-arm`, which are
  absent from every Amazon Linux 2 repo (judge-confirmed) — and operator D16
  **descoped the ARM run**: native+wasm RUNs are the Phase-1 bar, so this is no
  longer a blocker. The live focus is now **Phase 2 perf measurement** (R9), not
  cross-target link+run.
- **R2** *(CLOSED, cycle 2)* Matching hvcc's `osc~` numerically. Resolved: hvcc's
  osc~ is an integer-phase phasor + 5th-order polynomial sine with true `fmaf`
  (NOT a wavetable — Plan's original premise was wrong); pdlang reproduces it
  bit-for-bit (inf dB). Documented in `docs/SLICE0-OSC-NOTES.md`, verified.
- **R3** *(CLOSED, cycle 2)* FP parity non-determinism on the slice. For this
  deterministic patch pdlang is bit-identical to hvcc; the oracle is proven to
  discriminate (60 dB on a 0.1% perturbation). Non-determinism re-opens only when
  a patch with RNG/`[random]` or a cross-target FP path enters (track per patch).
- **R4** *(RESOLVED — descoped, cycle 4)* Bare-metal/OWL integration-heavy. The
  thumbv7em object emits+links from pdlang's own TargetMachine (cycle 4), but no
  emulator here can RUN a freestanding Cortex-M image (`qemu-system-arm` absent
  from all repos; `qemu-user-static` has no 32-bit `qemu-arm` and runs Linux ELFs
  anyway). Operator D16 descoped ARM-run validation ("native and wasm is fine for
  now"). Re-open only if the operator re-prioritises OWL hardware; approval item
  A1 is resolved-by-descope.
- **R5** *(wasm CHECKED, cycle 3; re-applies to ARM)* Render-geometry contract.
  The candidate oracle asserts equal length before SNR; the **wasm** renderer
  matched 96000==96000 (judge-reproduced), and `wasm_candidate.sh` additionally
  asserts the requested geometry == the shim's compiled-in 48000/480/100 before
  emitting (exit 7 on mismatch — never a mislabelled buffer). The thumb/ARM
  re-check is **moot for now** (ARM run descoped, D16); the contract re-applies to
  any NEW runnable target or input-fed patch. The benchmark harness (R9) must also
  assert it renders the same 96000-sample geometry before timing, so a perf number
  is never taken on a mis-sized buffer.
- **R6** Input-less driver suffices for Slice 0/`osc~→dac~` — unchanged. Patches
  needing signal *inputs* still need an input-feeding driver (defer).
- **R7** *(CLOSED, cycle 4)* Durability. `git init` landed in place (owner
  `martin@rebeltech.org`, `.gitignore`, `harness/evidence/` tracked, 4 commits,
  clean tree — judge-verified). All artifacts now versioned. Convention: each
  cycle commits at exit as `martin@rebeltech.org`, local history only (no remote
  unless the operator names one).
- **R8** *(CLOSED, cycle 4)* Harness reproducibility. `ci/run.sh {quick|full}`
  now sets its own env including `PDLANG_WASM`; the judge ran `ci/run.sh full` in
  a **PDLANG_WASM-unset** shell → native inf dB + wasm inf dB, exit 0. The "every
  claim is a one-command re-run" discipline holds.
- **R9** *(NEW, cycle 5 — Phase 2's central risk)* **Perf is unmeasured and the
  harness does not exist yet.** G4 ("≥ hvcc everywhere, meaningfully faster on
  transcendental/DSP-bound") cannot be asserted until there is a reproducible
  cycles/sample benchmark comparing pdlang's `pdlang_render` to hvcc's render on
  the same patch. *Risks to guard:* (a) a noisy/one-shot timing read as a result —
  require N runs, discard warmup, report median + spread; (b) measuring unequal
  work — assert the same 96000-sample render (R5) and the same block geometry on
  both sides; (c) an optimization that silently breaks parity — every fast-math/
  fusion kernel stays opt-in (C2) and must re-pass `ci/run.sh full` (G1) in the
  SAME cycle it lands. *Mitigation:* cycle 5 builds the benchmark and takes the
  first HONEST baseline only — no optimization, no perf claim — exactly as wasm/ARM
  started with "prove the path before the payload."
- **R10** *(NEW, low severity, cycle 4)* Doc/env nit: the documented build-env PATH
  (`$HOME/.local/arm-toolchain/bin`) does not contain `arm-none-eabi-gcc` (the real
  dir is `.../xpack-arm-none-eabi-gcc-10.3.1-2.3/bin`). Harmless while ARM is
  descoped; fix `docs/TOOLCHAIN.md`/the env hint when ARM is next touched.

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
- D17 (cycle 4, judge): **Phase 1 is COMPLETE at the D16 bar; Phase 2 opens with
  measurement, not optimization.** All three targets are proven to their required
  level — native + wasm RUN bit-identical to hvcc (inf dB, judge-reproduced), ARM
  thumbv7em EMITS+LINKS from the same `build_slice0_module` via pdlang's own
  inkwell TargetMachine (D8), ARM run descoped (D16). G2 "three targets from one
  IR" holds. The next cycle (5) does NOT optimize: it BUILDS the cycles/sample
  benchmark (pdlang `pdlang_render` vs hvcc render, native, N runs, median+spread,
  same 96000-sample geometry asserted) and records the first HONEST baseline. Perf
  claims (G4) and fast-math/fusion kernels (C2, parity-gated) come in cycle 6+,
  each re-passing `ci/run.sh full` in the same cycle it lands. Rationale: the same
  "prove the measurement path before the payload" discipline that de-risked wasm
  and ARM — you cannot claim "≥ hvcc" without a reproducible way to measure it, and
  there is no benchmark harness in the tree today.
