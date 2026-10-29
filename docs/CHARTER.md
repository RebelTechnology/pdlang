# pdlang — Charter (FIXED GOALS)

> **This document is immutable.** The PLAN (`PLAN.md`) may change every cycle;
> these GOALS do not. The judge measures progress against *this* file. Any
> proposal to change a goal must be escalated to the human operator (user),
> never changed autonomously.

## Project

**pdlang — Pure Data language compiler.** A native, LLVM-backed compiler that
ingests Pure Data (`.pd`) patches and emits optimized binaries for **native
(x86-64 / arm64)**, **wasm32**, and **bare-metal ARM (Cortex-M; OWL/Daisy)** —
a "clang for PD patches." It replaces the hvcc Python→C source-to-source pipeline
with a real compiler that emits LLVM IR directly.

## North-star goals (fixed)

- **G1 — Correctness / parity.** For every supported patch, pdlang output is
  perceptually identical to mainline hvcc's output, measured by the
  **SNR-cluster oracle** (> ~90 dB, seeds pinned, N rebuilds; never bitwise —
  hvcc and LLVM FP are both non-deterministic). "Feature parity" = pdlang passes
  hvcc's own `tests/pd/**` signal + control vectors under this oracle.
  **Maths exception (operator, D-OP1):** pdlang computes transcendental and
  other maths functions with the standard library (libm / LLVM intrinsics:
  `sinf cosf expf logf powf sqrtf ...`). New kernels never copy hvcc's own
  approximations; the ones already copied (the `osc~`/`cos~` polynomial) stay
  until BACKLOG B-OP4 makes the maths implementation selectable. Rows whose
  output depends on such a function may diverge slightly from hvcc and pass
  under the "libm" bar in C1 instead of the 90 dB bar.
- **G2 — Three targets from one IR.** The same front/middle end emits working
  binaries for native, wasm32, and bare-metal Cortex-M (OWL first), driven only
  by target triple + data layout + CPU/features. Proven by a real audio render
  on each target, not just "it links."
- **G3 — Real compiler, not a transpiler.** The signal hot path is lowered to
  **LLVM IR** (not generated C); the parser is a native (Rust) implementation,
  not the hvcc Python pipeline. No Python and no generated-C middle step in the
  shipping path.
- **G4 — Performance ≥ hvcc.** On a per-category benchmark (cycles/sample), pdlang
  is **no slower than hvcc** on every category and **meaningfully faster** on at
  least transcendental-heavy patches and bare-metal/OWL DSP-bound patches
  (the categories the research identified as real wins). Embedded code size
  (`.text`) is **no larger** than hvcc's.
- **G5 — Maintainable + verifiable.** Every component is built and tested;
  changes are gated by an automated parity + benchmark harness; the build is
  reproducible; the design and its decisions are documented.

## Non-goals (explicit)

- Not re-implementing the Pd GUI editor or runtime patching.
- Not inventing new DSP objects or better DSP algorithms — same graph, emitted
  better.
- Not adopting MLIR for v1 (see the knowledgebase verdict); plain LLVM IR via
  inkwell. Revisit only if graph-level scheduling becomes the core value.
- Not supporting every exotic Pd external on day one — parity is defined by the
  hvcc object surface, approached in dependency order.

## Hard constraints (invariants the judge enforces)

- **C1 — Parity oracle is SNR-cluster, per-target, never bitwise.**
  Libm bar (D-OP1): a row that diverges from hvcc only because pdlang uses
  libm where hvcc uses its own approximation passes if pdlang is at least as
  accurate as hvcc against a double-precision reference of the same patch, and
  stays above a sanity floor of 60 dB against hvcc. The row is tagged `libm` in
  the corpus and reported with its measured dB; it is never chased to inf. The
  first worker whose row needs this bar adds it to the harness.
- **C2 — Fast-math is opt-in per kernel**, never a global `-ffast-math`; any
  kernel using `reassoc`/`contract`/`afn` must still pass G1.
- **C3 — Git worktrees only; NEVER `cp`/rsync clones.** Parallelism within a
  cycle is allowed via `git worktree add` (shared object store, separate checkout
  dirs — not a copy) on feature branches `cycleN/<worker-id>`; a collector merges
  them back. What remains banned is DUPLICATING the tree (`cp -r`/rsync into
  `pdlang-master`, per-variant dirs, a portable clone that drifts) — the pattern
  that caused lost work. Worktrees live in the sibling dir `../pdlang-worktrees/`,
  never inside the repo, and are pruned (`git worktree remove`) after the judge
  accepts. *(Relaxed from "one worktree, no parallels" by operator user,
  2026-10-27, to enable the parallel fan-out loop — see Plan D14.)*
  **Branch/worktree ownership (Plan D22):** the **judge** owns the `master` branch
  and the **central worktree** (the repo root) — only the judge checks out,
  commits, or merges on master. Each **engineer worker** owns only its own branch
  `cycleN/<id>` and its own worktree under `../pdlang-worktrees/`. The **collector**
  owns the **integration branch** `cycleN/integration`. A role acting on refs it
  does not own is a C3 violation.
- **C4 — Every change builds and passes the harness before it counts as done.**
- **C5 — Destructive operations require human confirmation; no force-push to
  protected branches.**
- **C6 — Honesty: a dispatch receipt or a "should work" is NOT done. Only
  verified, measured results count. Unknowns are reported as unknown.**

## Definition of project success

pdlang compiles the hvcc `tests/pd/**` corpus and the OwlProgram patch set, passes
the SNR-cluster oracle on native + wasm + OWL (G1, G2), with the signal path in
LLVM IR and a Rust parser (G3), at CPU/size no worse than hvcc and faster on the
identified categories (G4), all under an automated, reproducible harness (G5).

## Authoritative resources

- Knowledgebase: `../owl-hvcc-migration/llvm-kb/` (LLVM frontends, MLIR verdict, optimization/lowering).
- Design: `../owl-hvcc-migration/analysis/` (frontend options, full `pdc` design, performance opportunities).
- Reference compiler (the parity oracle): mainline hvcc at `../owl-hvcc-migration/upstream/hvcc/`.
- hvcc fork (OWL extensions reference): `../OwlProgram/Tools/hvcc/`.
