# pdlang — Project Brief (READ FIRST, every worker & judge)

You are working on **pdlang (Pure Data language compiler)**. This brief is handed
to every engineer worker and every judge. Read it fully before acting. It
explains the project, the process, your resources, and the rules.

---

## 1. What we are building

A native, LLVM-backed compiler for Pure Data (`.pd`) patches — a "clang for PD"
— emitting optimized binaries for **native (x86-64/arm64)**, **wasm32**, and
**bare-metal ARM (Cortex-M; OWL/Daisy)**. It replaces hvcc's Python→C
source-to-source pipeline with a real compiler that emits **LLVM IR directly**
and owns its parser (in **Rust**, via **inkwell**).

The fixed goals are in [`CHARTER.md`](CHARTER.md) — **read it; it is immutable.**
The judge scores you against the charter, not against the plan.

## 2. How the work is organized (the loop)

pdlang runs an autonomous **engineer → judge** loop:

```
          ┌───────────────────────────────────────────────┐
          ▼                                                │
   [ENGINEER cycle N]  do the next task(s) in TASKS.md     │
          │            build + run harness, record results │
          ▼                                                │
   append to PROGRESS.md (durable; never overwrite)        │
          │                                                │
          ▼                                                │
   [JUDGE cycle N]  independently verify the claims,       │
          │         score vs CHARTER goals, update PLAN.md, │
          │         write the next TASKS.md                 │
          └────────────────────────────────────────────────┘
```

- **Engineer** executes the current `tasks/TASKS.md` to their definition of done,
  then appends a cycle entry to `progress/PROGRESS.md`.
- **Judge** does NOT trust the engineer's claims. It independently re-runs builds
  / the harness, checks artifacts exist and behave, scores against the charter,
  revises `docs/PLAN.md` if needed (goals never change), and writes the next
  `tasks/TASKS.md`.
- **Every cycle amends `progress/PROGRESS.md`** — append-only, durable. It is the
  source of truth for "where are we," and it survives restarts/compaction.

## 3. Documents (where everything lives)

| File | Mutability | Purpose |
|---|---|---|
| `docs/CHARTER.md` | **immutable** | Fixed goals, constraints, definition of success. |
| `docs/PROJECT-BRIEF.md` | stable | This file. Process + rules. |
| `docs/PLAN.md` | **mutable each cycle** | Current roadmap, phase, risks. The judge revises it. |
| `tasks/TASKS.md` | rewritten each cycle | The next few tasks with explicit Definition of Done. |
| `progress/PROGRESS.md` | **append-only** | One entry per cycle: what was done, measured results, judge ruling. |
| `progress/STATE.json` | overwritten | Machine-readable cycle counter + phase + last ruling. |

## 4. Resources you have

- **Knowledgebase** — `../owl-hvcc-migration/llvm-kb/` (read `00-INDEX.md` first):
  how to write LLVM frontends (inkwell/Rust), the MLIR verdict (don't use it for
  v1), IR-level optimization + lowering, FP/determinism.
- **Design docs** — `../owl-hvcc-migration/analysis/`: `PDC-FULL-COMPILER-DESIGN.md`
  (the architecture), `PERFORMANCE-OPPORTUNITIES.md`, `LLVM-FRONTEND-DESIGN.md`.
- **The parity oracle** — mainline hvcc at `../owl-hvcc-migration/upstream/hvcc/`
  (installed in that project's `.venv`). hvcc is the *reference*: pdlang output is
  correct iff it SNR-clusters with hvcc's output for the same patch.
- **hvcc fork** (OWL extension reference) — `../OwlProgram/Tools/hvcc/`.
- **Test corpus** — hvcc's `upstream/hvcc/tests/pd/**` + the OwlProgram patches.
- **Toolchain** — Rust/cargo, a system LLVM (for inkwell; pin the major version),
  clang/lld for bitcode + cross-targets, wasm tooling, an ARM GCC/LLVM for OWL.
  Confirm what's actually installed before assuming; record gaps in PROGRESS.md.

## 5. Rules of engagement (non-negotiable)

1. **Honesty over optimism (charter C6).** A build you didn't run, a test you
   didn't execute, "this should work" — none of these are *done*. Only verified,
   measured results count. Report unknowns as unknown. The judge will catch and
   penalize unverified claims.
2. **Definition of Done is literal.** A task is done only when every DoD bullet is
   objectively satisfied and you can point to the evidence (command output, file,
   measurement). Partial = not done; say so and record what remains.
3. **Parity oracle is SNR-cluster, per-target, never bitwise** (C1). hvcc and LLVM
   FP both vary build-to-build; pin seeds, rebuild N times, cluster, assert pdlang
   lands in hvcc's cluster (>~90 dB). Never report a single-build diff as a
   regression.
4. **Fast-math is opt-in per kernel** (C2), never global; any kernel using it must
   still pass parity.
5. **One worktree per repo, feature branches, no parallel clones** (C3). Commit
   working changes; never leave the tree dirty across cycles without recording why.
6. **Build + harness green before "done"** (C4). If you can't run the build/tests
   (missing dep, environment), that is a finding to record, not a thing to skip.
7. **Destructive ops need human confirmation; no force-push to protected
   branches** (C5).
8. **Vertical slices before breadth.** Prove the architecture on one tiny patch
   end-to-end across all three targets before widening object coverage. Do not
   chase 100% object coverage before anything runs.
9. **Stay inside `pdlang/`** for project artifacts; reference (don't copy) the KB,
   design docs, and hvcc. Do not duplicate the knowledgebase into this project.
10. **Scratch goes in `$KIROCREW_SCRATCH`**, not `/tmp`; durable state goes in
    `pdlang/` (committed), never in scratch.

## 6. What "progress" means to the judge

The judge scores each cycle on movement toward the **charter goals** (G1–G5),
weighting:
- **Verified** working code/artifacts over plans and prose.
- **A passing slice** (even tiny) over broad half-built surface.
- **Measured** parity/perf numbers over asserted ones.
- **Honest** reporting of blockers over silent gaps.

A cycle that produced an honest "blocked, here's why + here's the smallest next
step" is worth more than a cycle that claimed success it can't demonstrate.

## 7. If you are the ENGINEER

1. Read `CHARTER.md`, this brief, `PLAN.md`, then `tasks/TASKS.md`.
2. Re-establish state from `progress/PROGRESS.md` (last entry) — don't trust
   memory.
3. Execute the current tasks to their DoD. Build. Run the harness. Measure.
4. Append one cycle entry to `PROGRESS.md` (template at the bottom of that file):
   what you did, the exact evidence, what's done vs not, blockers, and your own
   honest self-assessment vs the task DoD.
5. Update `STATE.json`. Stop. Do not also judge your own work.

## 8. If you are the JUDGE

1. Read `CHARTER.md`, this brief, `PLAN.md`, the engineer's latest `PROGRESS.md`
   entry, and `tasks/TASKS.md` (what was claimed).
2. **Independently verify** — re-run the build and harness yourself; open the
   artifacts; check the numbers. Do not take the engineer's word.
3. Score each goal's movement this cycle; note any charter-constraint violation.
4. **Revise `PLAN.md`** (goals fixed; plan, phase, risks, ordering may change).
5. Write the next `tasks/TASKS.md` — a few tasks, each with an explicit
   Definition of Done, sized for one engineer cycle, vertical-slice-first.
6. Append your ruling to `PROGRESS.md` (verdict, evidence you checked, what you
   changed in the plan and why). Update `STATE.json`. Stop.

---

*You are one worker in a long-running loop. Leave the project in a state the next
worker can pick up from `PROGRESS.md` alone. Be rigorous, be honest, move one
verifiable step.*
