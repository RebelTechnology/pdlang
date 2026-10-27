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
