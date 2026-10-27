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

pdlang runs an autonomous loop with a **parallel fan-out** inner stage:

```
   [JUDGE cycle N-1]  verify the finished cycle, then AUTHOR the next cycle as a
          │           fan-out plan: TASKS.md + progress/FANOUT.json (K workers,
          │           each with DISJOINT file ownership + its own git worktree)
          ▼
   [ENGINEER workers]  w1 ‖ w2 ‖ … ‖ wK  — run in parallel, ONE git worktree each
          │            (branch cycleN/<id>), build + quick-gate, commit, write a
          │            progress FRAGMENT + flip own status in FANOUT.json
          ▼
   [COLLECT / MERGE]  merge every worker branch to cycleN/integration, run the
          │           FULL gate on the MERGED tree, append ONE combined entry to
          │           PROGRESS.md, bump STATE.json → awaiting_judge
          ▼
   [JUDGE cycle N]  independently verify the merged result, score vs CHARTER,
          │         refresh COMPLIANCE-MATRIX.md, update PLAN.md, author cycle N+1
          └──────────────────────────────────────────────── (loop) ─────────────
```

The state machine lives in `progress/STATE.json` (`stage` ∈
{`awaiting_judge`, `fanout`, `awaiting_collect`}); `loop_dispatch.py` reads it
+ `FANOUT.json` and tells each cron wake who to be. **K=1 (serial) is the default
whenever tasks are not genuinely independent** — parallelism is an option the
judge earns by certifying disjoint file ownership, never the default.

- **Engineer worker** executes its OWN assigned task from `FANOUT.json` inside its
  OWN git worktree, owning a DISJOINT set of files. It writes only its worktree +
  its fragment `progress/fragments/<id>.md` + its own status in `FANOUT.json`.
  It NEVER writes a shared file (PLAN/PROGRESS/STATE/TASKS/CHARTER/MATRIX/FANOUT).
- **Collector** merges the worker branches, runs the full gate on the merged tree,
  and writes the single durable PROGRESS entry. Only the judge and collector
  touch shared files.
- **Judge** does NOT trust any worker or the collector. It independently re-runs
  builds / the harness on the merged tree, checks artifacts, scores against the
  charter, refreshes the compliance matrix, revises `docs/PLAN.md` (goals never
  change), and authors the next cycle's `TASKS.md` + `FANOUT.json`. The judge that
  reviews cycle N is a FRESH wake, separate from that cycle's workers/collector —
  independence preserved.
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
| `progress/BENCH-HISTORY.md` | **append-only** (judge) | Cross-revision benchmark record (one row per accepted revision). Regression is TRACKED + FLAGGED, **never blocked** (D19). |
| `progress/RELEASES.md` | **append-only** (judge) | Milestone releases: each pins a revision SHA + benchmark snapshot + compliance rollup (D20). Cut per milestone, not per cycle. |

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
5. **Git worktrees only, feature branches, NEVER `cp`/rsync clones** (C3). Each
   parallel worker runs in its own `git worktree add` checkout on a
   `cycleN/<id>` branch; the collector merges them. Duplicating the tree is still
   banned. Commit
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
11. **Gate-safe toolchain downloads** (so an unattended wake doesn't trip the
    security gate on a false positive — see APPROVALS A3). The gate matches a whole
    multi-line shell command as ONE string, so a `curl … api.github.com/releases`
    probe folded into a multi-line helper (`check_ld() { … }`) over-matches a
    destructive/upload curl pattern. Instead: download to a FILE on one line
    (`curl -sSfL <url> -o <file>`), then run it as `bash <file>` / `./<file>` on a
    separate line. No piped `curl … | sh`, no multi-line `curl` helper functions,
    no `curl -w` reachability probes. (Proven 2026-10-27: a rust `rustup-init` file
    install in this exact shape passed the gate cleanly and restored the toolchain —
    A2.) Never reshape a command specifically to dodge the gate; this is the
    legitimate shape, not an evasion.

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
7. **Perf + compliance records (standing duties).** If emitted code changed,
   append a `progress/BENCH-HISTORY.md` row from a bench run you reproduced, with
   `Δ vs prev` and a `Regression?` flag — a regression is RECORDED, never a reason
   to reject (D19). Refresh the `COMPLIANCE-MATRIX.md` rollup. At a phase boundary
   or a human-named milestone, cut a release in `progress/RELEASES.md` pinning the
   SHA + benchmark snapshot + compliance rollup (D20).

---

*You are one worker in a long-running loop. Leave the project in a state the next
worker can pick up from `PROGRESS.md` alone. Be rigorous, be honest, move one
verifiable step.*
