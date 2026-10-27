# pdlang CI — two-tier verification gate (Task B2 / Plan D10)

One self-contained entry point: `ci/run.sh`. It sets its **own** environment
(cargo/LLVM, the wasm toolchain paths, and `PDLANG_WASM`), so a fresh shell with
nothing exported reproduces either tier with a single command. This is the fix
for Plan **R8** (the cycle-3 `wasm_candidate.sh` needed a manual
`export PDLANG_WASM` and silently failed from a clean shell).

## Tiers

| Tier | Command | What it runs | When |
|---|---|---|---|
| **quick** | `ci/run.sh quick` | `cargo fmt --check` (if available) + `cargo clippy -D warnings` (if available) + `cargo test` | the engineer runs this during work, on every change |
| **full** | `ci/run.sh full` | **quick**, then per-target SNR-cluster parity vs the hvcc baseline for every slice target online today — **native** and **wasm32** (`test-osc.pd`, equal-length asserted first, `snr_cluster ≥ 90 dB`) | the **judge** runs this before ACCEPT; must not accept a red full |
| **bench** | `ci/run.sh bench` | native **cycles/sample measurement** — pdlang's `pdlang_render` vs the hvcc Heavy renderer on `test-osc.pd`, steady-loop only (warmup discarded, N timed reps), median+min+spread, equal-geometry asserted. Prints a table + ratio. **A NUMBER, not a pass/fail** — exits non-zero only on a harness error | run to take/refresh the perf baseline (cycle 5+); see `docs/BENCH.md` |

Add the **thumb** target to `full` once the ARM run path lands (Task 4.1 — today
the ARM render is blocked on a missing `qemu-system-arm`; see `docs/TOOLCHAIN.md`).

## Self-contained (the R8 fix)

`full` builds `render.wasm` itself and exports `PDLANG_WASM` before invoking the
harness, so you do **not** export anything by hand. Verify:

```bash
env -i HOME="$HOME" KIROCREW_SCRATCH="$KIROCREW_SCRATCH" PATH="/usr/bin:/bin" \
  bash ci/run.sh full      # PDLANG_WASM unset in the caller -> still PASS
```

## fmt / clippy on this host

`rustfmt` and `clippy` are **not installed** here: `rustup` was removed, and the
`~/.cargo/bin/{rustfmt,clippy-driver,cargo-fmt,cargo-clippy}` entries are dangling
symlinks to the missing `rustup`, so `rustup component add` cannot run. `quick`
therefore **skips** fmt/clippy with a printed `[skip] ... recorded, not silently
dropped` line and still runs `cargo test` as the hard gate. When a `rustup` (or
standalone rustfmt/clippy for this toolchain) is reinstalled, the tier picks them
up automatically — no script change needed.

## Loop convention

- Engineer: run `quick` while working; commit at cycle exit as
  `martin@rebeltech.org`.
- Judge: run `full` before ACCEPT; a red `full` blocks acceptance (D10).

## bench tier (cycle 5+) — MEASUREMENT, not a gate

`ci/run.sh bench` is **self-contained** (sets its own env like `full`, via
`harness/bench.sh`) and measures native **cycles/sample** for `test-osc.pd` on
both engines: pdlang's `pdlang_render` LLVM-IR hot loop vs the hvcc Heavy
renderer (the same one the parity oracle links). It times the **steady render
loop only** (warmup discarded, N≥10 timed reps), reports **median + min +
spread** in ns/sample and reference-TSC cycles/sample, **asserts equal 96000-
sample geometry before timing** (Plan R5), and prints the pdlang/hvcc ratio.

It is a **number, not a pass/fail** (C6): exit 0 on a clean run, non-zero **only**
on a harness error (build/link/geometry/hvcc failure). It makes **no
"faster/slower" claim** — that is a cycle-6+ conclusion (G4). Full method, clock
justification, reproduce command, baseline numbers, and the (non-binding,
parity-gated) cycle-6 optimization levers live in [`docs/BENCH.md`](../docs/BENCH.md).
Override run length with `BENCH_WARMUP` / `BENCH_REPS` (defaults 50 / 200).

```bash
ci/run.sh bench      # fresh shell, nothing exported -> builds both, measures, prints a table
```
