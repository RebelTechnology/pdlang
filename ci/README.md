# pdlang CI — containerised verification gate (Task B2 / Plan D10; cycle 29 B6 / D55)

One entry point: **`ci/run.sh`**. Since cycle 29 the gate runs **inside the pinned
build container** (`ci/Dockerfile`, driven by `ci/container.sh`). On the host,
`ci/run.sh` re-execs itself through `ci/container.sh run`, which builds the image
on first use; inside the image (`PDLANG_CONTAINER=1`) it runs the selected tier.
So the command you type is unchanged, and the host needs only **docker + bash**.
`bash ci/gate.sh <tier> [args]` runs the same tier with its log in scratch and prints only `ci/logsum.py`'s summary
(verdict lines, failing rows and tests, error blocks; `python3 ci/logsum.py --self-test` is in `quick`). Since cycle 133
every line starting `RESULT ` is passed through, so a new tier's result lines show without a logsum change.
`quick` does not build the debug `pdlang` a probe or `harness/pdref.py` run needs: run
`ci/container.sh run cargo build` (or `bash ci/gate.sh pdref-gate`) first.

```bash
ci/run.sh quick     # tool versions + cargo fmt --check + clippy -D warnings + cargo test
ci/run.sh full      # quick + emit/link (native, wasm, ARM) + committed-ref cmps + parity + quick corpus sweep
                    # + per mode of PDREF_GATE_MODES (cycle 111, D1): pdcheck + the gated pdref leg vs the pre-D1 baseline
                    #   + the gated driven OWL library leg (cycle 122, D2: harness/plibpd.py vs harness/baselines/plibpd-<mode>.json)
                    #   + the gated FascinationMachine vs libpd leg (cycle 130, D2: harness/fmpd.py vs harness/baselines/fmpd-<mode>.json)
                    # + vanilla-inv, then (cycle 163, D7 step 2) the hvcc-scope leg (harness/hvcc_scope.py --check)
ci/run.sh hvcc-scope # cycle 162 (D7 step 1): cargo build + full's hvcc-scope leg alone (a leg of full since cycle 163)ci/run.sh pdref-gate [--baseline FILE] # cycle 111: cargo build + full's gated pdref leg alone (--baseline: testing only)
ci/run.sh plibpd [plibpd.py args]      # cycle 122: REPORT-ONLY, the 45 gated OWL library patches, Pd vs pdlang, driven
ci/run.sh plibpd-gate [--baseline FILE] # cycle 122: cargo build + full's driven OWL library leg alone, per mode
                    #   (with --baseline, plibpd.py lists each row whose state / dB / trace moved, cycle 124)
ci/run.sh fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']
                    # cycle 130: cargo build + full's FascinationMachine I-V vs libpd leg alone, per mode (options: testing only)
ci/container.sh run bash harness/irdiff_mode.sh <mode> <master pdlang> <branch pdlang> [out] [--sel REGEX | --all]
                    # cycle 124: a branch's IR in one -fcompat mode vs master's, on the rows holding a selected object
                    #   (default the queue objects; --sel an object-name regex, e.g. 'cpole~|rpole~'; --all every row).
                    #   Not a tier. Exit 0 identical, 1 some row differs, 2 outside the image / a binary that does not run
                    #   cycle 126: each DIFF line ends `tag=own|abs|none` (the row's file holds a selected object /
                    #   only an abstraction it uses, found as Pd finds it / neither); after the per-kind lines, the
                    #   differing rows grouped by tag (`<tag> <row> <kinds>`) and a count per tag
bash harness/irdiff_mode.sh --tag [--sel REGEX | --all] PATCH...
                    # cycle 126: only the tags, `<tag> <patch>` per PATCH (runs anywhere, no pdlang)
ci/run.sh bench     # native cycles/sample measurement (a NUMBER, not a gate)
ci/run.sh sweep     # cargo build + harness/sweep.py --corpus (every corpus patch, all targets, both oracles)
ci/run.sh sweep-neg # cargo build + sweep.py --quick on the NEGATIVE corpus (exactly the expect=fail rows must fail)
ci/run.sh sweep-err # cargo build + sweep.py on the EXPECTED-ERROR corpus (every refused shape still refused, rc 15 + message)
ci/run.sh model     # delay_model.py --emcc + control_model.py --emcc --schedule --mutants (sample-exact specs)
                    # + control_timed_model.py --hvcc --emcc --mutants (cycle 44: timed control traces)
ci/run.sh ctlvec    # NON-GATING: hvcc tests/pd/control vectors (hvcc side) + object inventory (cycle 38)
ci/run.sh ctlvec-pdlang # GATED (also the last leg of full): pdlang print traces of 11 hvcc control tests + probes, line-exact (cycle 39; cycle 40 +7 tests, fan-out/binop probes, j1/j2, 2nd negative; cycle 41 +4 tests, c1-c4, j5/j6, 3rd negative; cycle 42 +27 tests (42), g1-g4, j7/j8, 4th negative)
ci/run.sh ctlexpr [control_vectors.py args]
                    # cycle 136: GATED (a leg of full, after cyclone): cargo build + control_vectors.py --suite control_expr,
                    #   hvcc's tests/test_control_expr.py (40 of 47 run vectors; the left-out list with causes:
                    #   harness/evidence/ctlexpr-cycle136/RESULTS.md) + p136a-d + negative n136, line-exact native + wasm, ARM links
ci/run.sh sigexpr [control_vectors.py args]
                    # cycle 137: GATED (a leg of full, after ctlexpr): cargo build + control_vectors.py --suite signal_expr,
                    #   hvcc's tests/test_signal_expr.py (43 of 50, 48 run; the left-out list with causes:
                    #   harness/evidence/sigexpr-cycle137/RESULTS.md) + 4 p137 probes + negative p137_neg_reversed,
                    #   line-exact native + wasm, ARM links
ci/run.sh ctlexpr-pd
                    # cycle 139: GATED (a leg of full, after sigexpr): control `expr` in libpd / pdlang mode vs vanilla
                    #   Pd (libpd): hvcc's tests/pd/control_expr patches + p139 probes through harness/plibpd.py
                    #   --trace-list harness/baselines/ctlexpr-pd-<mode>.txt (listed line-exact rows stay line-exact)
                    # cycle 145: and each row's audio vs libpd as harness/baselines/ctlexpr-pd-audio-<mode>.txt holds
                    #   it (`<row> silent|inf|<dB> [cause]`; control expr makes no sound: every row held silent)
ci/run.sh sigexpr-pd
                    # cycle 141: GATED (a leg of full, after ctlexpr-pd): `expr~` in libpd / pdlang mode vs libpd: hvcc's
                    #   tests/pd/signal_expr patches (test-var-types left out) + p141 probes, plibpd --trace-list
                    #   harness/baselines/sigexpr-pd-<mode>.txt
                    # cycle 145: each row gets a dac~ tap on its top-level expr~ outlets (harness/evidence/
                    #   exprleg-cycle145/tap.py) and its audio vs libpd must stay as harness/baselines/
                    #   sigexpr-pd-audio-<mode>.txt holds it: silent / inf stay so, a <dB> row may not fall below
                    #   90 dB if it was >= 90, else below <dB> - 0.1; 8 rows < 90 dB are listed `finding cycle145`
ci/run.sh fexpr-pd
                    # cycle 142: GATED (a leg of full, after sigexpr-pd): `fexpr~` in libpd / pdlang mode vs libpd: the
                    #   p142 probes (harness/evidence/pdfexpr-cycle142/probes; hvcc has no fexpr~), plibpd --trace-list
                    #   harness/baselines/fexpr-pd-<mode>.txt (print trace and audio dB per row)
                    # cycle 143 (D116): a trace-list row is `<row> exact` (stays line-exact), `<row> differs|refused
                    #   <cause>` (not gated beyond error / refusal) or `<row> value <cause>`: not line-exact, but the
                    #   by-value compare (harness/plibpd.py value_compare: Pd's console posts reported, not compared;
                    #   same lines, labels and non-numeric atoms; each number 20*log10(|ref|/|pdlang-ref|), NaN == NaN,
                    #   a zero / non-finite ref must be equal) must stay >= 90 dB; it fails below 90, refused or in error.
ci/run.sh tabsig-pd
                    # cycle 146: GATED (a leg of full, after fexpr-pd): `tabread~` / `tabread4~` over a read-only table,
                    #   the p146 probes (harness/evidence/tabsig-cycle146/probes) audible and inf dB vs libpd in both pd
                    #   modes; cycle 147: also the p147 `tabwrite~` probes (harness/evidence/tabwrite-cycle147/probes:
                    #   loadbang, metro, host receive -> sel, onset, past the end, stop, `#A` array, no reader); cycle 148:
                    #   also the p148 `tabosc4~` probes (harness/evidence/tabosc-cycle148/probes, at least 6: float and
                    #   swept frequency, a non-2^k+3 `table`, a tabwrite~-written table, two readers, small sizes); cycle
                    #   149: also the p149 `tabplay~` probes (harness/evidence/tabplay-cycle149/probes, at least 6: bang,
                    #   list and float onsets, stop and restart, past the end, a default `table`, a host-driven looper,
                    #   two players); cycle 150: also the p150 probes (harness/evidence/tabplaydone-cycle150/probes, at
                    #   least 6, each trace line-exact too: `tabplay~`'s done outlet into a print, a counter, a delay,
                    #   its own inlet; no bang after stop or past the end; a written table; the j148 delread~ orders);
                    #   cycle 151: also the p151 probes (harness/evidence/taboscphase-cycle151/probes, at least 6, each
                    #   trace line-exact too: `tabosc4~`'s phase inlet from loadbang, a metro hard sync, a host receive,
                    #   phases outside [0, 1), two in one tick, a tabplay~ done outlet, a written table, a list); cycle
                    #   152: also the p152 probes (harness/evidence/taboscwritten-cycle152/probes, at least 6, each trace
                    #   line-exact too: a float `tabosc4~` frequency over a readers-first `tabwrite~`-written table from
                    #   loadbang, a metro, a host receive, a `line`, with the phase inlet, beside a `tabread4~`); cycle
                    #   153: also the p153 probes (harness/evidence/taboscmark-cycle153/probes, at least 4, each trace
                    #   line-exact too: a user's own `sig~ 0` created last into a `tabosc4~` over a written and a
                    #   read-only table, beside an inserted one, in cycle 150's tabplay~ / threshold~ clock order)
                    #   The three *expr-pd legs print a line-exact and a '>= 90 dB by value' count per mode.
ci/run.sh tabsig-hv
                    # cycle 164: GATED (a leg of full, after tabsig-pd): hvcc-mode `tabread~` / `tabread4~` (hvcc's
                    #   libs/pd graphs over a table nothing writes) vs mainline hvcc's C: harness/sweep.py over
                    #   harness/rows-tabsig-hv.txt (the p164 probes, harness/evidence/hvtabread-cycle164/probes;
                    #   TABSIG_HV_ROWS overrides it), native + wasm; fails on a sweep failure, fewer than 33 rows or any
                    #   natM / natC / wasmM / wasmC score below 90 dB (all inf dB at cycle 164). Cycle 165: plus
                    #   hvcc-mode `tabwrite~` and the readers over its table (the p165 probes,
                    #   harness/evidence/hvtabwrite-cycle165/probes, p165k at 44.1 kHz too) and cycle 101's six
                    #   tabwrite~ shape probes (expected errors until then): 33 rows (the floor was 10)
ci/run.sh vanobj-pd
                    # cycle 154: GATED (a leg of full, after tabsig-pd): vanilla Pd's `value` / `v` in libpd / pdlang
                    #   mode, the p154 probes (harness/evidence/value-cycle154/probes, at least 8, main file
                    #   <row>/<row>.pd; VANOBJ_PD_PROBES overrides the dir) audible, inf dB vs libpd and line-exact in
                    #   their print trace in both pd modes: loadbang / metro / host-receive chains, one name across
                    #   sub-patches and abstractions, `$0-` names, `v`, a bang before any set, `[s]` and `;` sets in
                    #   Pd's bind order, lists; hvcc mode keeps its refusal (no row)
                    # cycle 155 (w1-switch): also the p155 `switch~` probes (harness/evidence/switch-cycle155/probes;
                    #   VANOBJ_PD_PROBES is now a space-separated list of dirs, at least 8 rows per prefix p154 / p155):
                    #   off at load, on from loadbang, on / off from a metro, a host `[r]` and a sub-patch `inlet`, a
                    #   bang while off, two abstraction instances, two outlet~s, the root canvas; a count line per prefix
                    # cycle 157 (w1-arrayread): also the p157 `array` probes (harness/evidence/array-cycle157/probes,
                    #   at least 8 rows per prefix p154 / p155 / p157): `array define` / `size` / `sum` / `get` / `max` /
                    #   `min` over an `#X array`, a `table` and an `array define`, from loadbang / metro / host `[r]`,
                    #   onset and count in and out of range, a control sub-patch
                    # cycle 158 (w1-mtab, B88): also the p158 run-time table probes (harness/evidence/mtab-cycle158/
                    #   probes, at least 8 rows per prefix p154 / p155 / p157 / p158): control `tabwrite` from a metro
                    #   and a host `[r]`, `array set` with an onset and a cut list, read by `tabread` / `array size`;
                    #   Pd's index clamps (negative, past the end, a fraction, +-1e10; NaN only in unit tests), `#A` contents, a `table`
                    #   without a size, a writer in a control sub-patch, a read-only `tabread` out of range
                    # cycle 159 (w1-mtabrange, B88): also the p159 probes (harness/evidence/mtabrange-cycle159/probes,
                    #   at least 8 rows per prefix p154 / p155 / p157 / p158 / p159): `array sum` / `get` / `max` /
                    #   `min` over a table a metro `tabwrite` / `array set` writes, with a run-time onset (negative,
                    #   past the end, a host `[r]`) and count, a range cut at the end, max / min ties, `#A` contents
                    #   then `array set`, libpd's sum order, a 1024-point table
                    # cycle 160 (w1-mtabsig, B88): also the p160 probes (harness/evidence/mtabsig-cycle160/probes,
                    #   at least 8 rows per prefix p154 / p155 / p157 / p158 / p159 / p160): `tabread~` / `tabread4~`
                    #   (no onset, a signal onset) over a table a metro / delayed / host `tabwrite` or `array set`
                    #   writes, `#A` contents, a `table`, an `array define`, indices below 0 and past the end, a
                    #   1024-point table, a control `tabread` beside the signal reader
                    # cycle 161 (w1-mtabosc, B88): also the p161 probes (harness/evidence/mtabosc-cycle161/probes,
                    #   at least 8 rows per prefix p154 .. p161): `tabosc4~` (a float / signal frequency, phase
                    #   messages) and `tabplay~` (bang, a float start, a (start, length) list, its done outlet) over a
                    #   table a metro / host `tabwrite` or `array set` writes, `#A` contents, a write in a start's tick
                    # cycle 162 (w1-ctltr4, B88): also the p162 probes (harness/evidence/ctltr4-cycle162/probes,
                    #   at least 8 rows per prefix p154 .. p162): the control `tabread4` over a read-only table and a
                    #   table a metro / loadbang `tabwrite` or `array set` writes; indices below 1, at 1, inside, at
                    #   and past n - 2, negative, +-1e10, +-inf; tables under 4 points; a host `[r]`; two readers
                    # cycle 163 (w1-arrq, D5): also the p163 probes (harness/evidence/arrq-cycle163/probes, at least
                    #   8 rows per prefix p154 .. p163): `array quantile` (f below 0, 0, inside, 1, above; negative /
                    #   zero points; onset / count arguments and inlets; a `tabwrite`-written table) and `array random`
                    #   (`seed`, two boxes beside a `random`, a float and a count inlet over an `array set`-written
                    #   table, a host bang)
                    # cycle 166 (w1-arrsize, D5): also the p166 probes (harness/evidence/arrsize-cycle166/probes,
                    #   at least 8 rows per prefix p154 .. p166): a constant float into `array size` resizing its table
                    #   (grow, shrink then grow, a size below 1, fractions; the control readers and writers past the
                    #   old end; `#X array` / `table` / `array define`; loadbang, metro and host `[r pin]` resizes)
                    # cycle 167 (w1-tabset, D5): also the p167 probes (harness/evidence/tabset-cycle167/probes,
                    #   at least 8 rows per prefix p154 .. p167): a constant `set NAME` re-targeting a control
                    #   `tabread` / `tabread4` / `tabwrite` between tables of different lengths and back (loadbang,
                    #   metro and host `[r pin]` sets; the writes read back by `tabread` and `array sum` / `get`)
                    # cycle 169 (w1-sigset, D5): also the p169 probes (harness/evidence/sigset-cycle169/probes,
                    #   at least 8 rows per prefix p154 .. p169): a constant `set NAME` re-targeting a signal
                    #   `tabread~` / `tabread4~` between tables of different lengths and back (loadbang, metro and
                    #   host `[r pin]` sets; a `table` a control `tabwrite` fills; two readers; a box of two `set`s)
```

Compat modes (cycle 112, D1; rule D112): pdlang's default is `-fcompat=pdlang`. Every leg that compares pdlang
with hvcc (the emit/link candidates, parity, sweep, sweep-err, ctlvec-pdlang, cyclone, ctlexpr, sigexpr, midivec, paramvec, fm,
plib, forms) passes `-fcompat=hvcc` explicitly and never relies on the default; pdcheck, the pdref gate, the plibpd gate and the fmpd gate pass
`-fcompat=<mode>` for each mode of `PDREF_GATE_MODES`. The `example` leg compiles with the default, as a user
would, and compares pdlang with pdlang. The list of pinned call sites: harness/evidence/defaultflip-cycle112/.

Reproducibility from a fresh shell (nothing exported; R8):

```bash
env -i HOME="$HOME" PATH=/usr/bin:/bin KIROCREW_SCRATCH="$KIROCREW_SCRATCH/ci" \
  bash ci/run.sh full
```

## The container

| File | Role |
|---|---|
| `ci/Dockerfile` | Ubuntu 24.04 base **pinned by digest**; LLVM 23.1.4, Rust 1.99.1 (rustfmt + clippy), wasi-sdk 34.0, wasmtime 50.0.0, ARM GNU (xPack) 15.2.1-1.1, emscripten/emcc 6.0.13 (emsdk commit + release binaries + node, cycle 30), libpd 0.16.1 = vanilla Pd 0.56-5 at `/opt/libpd` (static float32, cycle 102, image `c31`) — each a release tarball verified with `sha256sum -c`; gcc/g++ 13.3, Python 3.12 + an hvcc venv with exact-version apt pins and `pip --require-hashes`. No `curl \| sh`. |
| `ci/container.sh` | `build` (tag `pdlang-ci:c31`, prints the image ID), `run <cmd>…`, `shell`, `image-id`. |

`ci/container.sh run` bind-mounts, each at the **same absolute path** as on the
host (so every path the harness already uses resolves unchanged): the repo /
worktree root (rw), the hvcc oracle checkout `$PDLANG_HVCC_SRC` (ro; default
`../owl-hvcc-migration/upstream/hvcc`), and `$KIROCREW_SCRATCH` (rw; cargo home,
target dir, builds). It runs as the **host uid:gid** with `HOME` inside scratch,
so nothing in the tree becomes root-owned. Env passed through: `KIROCREW_SCRATCH`,
`CARGO_TARGET_DIR`, `BENCH_WARMUP`, `BENCH_REPS`, `PDLANG_CTX_PARTITION`.
Cycle 133: `run` defaults `CARGO_TARGET_DIR` to `$KIROCREW_SCRATCH/pdlang_cargo_target` (the gates' target dir,
`ci/run.sh`) when it is unset, so `ci/container.sh run cargo build [--release]` builds the binary the gates and
`$CARGO_TARGET_DIR/{debug,release}/pdlang` name; a caller's own value wins. `shell` does not set it (cargo's
`./target`, as `CONTRIBUTING.md` and the user guide build). Evidence: `harness/evidence/tooling-cycle133/`.

hvcc is **not** baked into the image: the venv carries only hvcc's pinned Python
deps and a `.pth` pointing at the bind-mounted checkout, so the oracle source is
the host's, unchanged. `harness/harness.py` picks the interpreter from
`PDLANG_HVCC_PY` (the image sets `/opt/hvcc-venv/bin/python`); its public
functions are unchanged.

Note: the central `.git` is not mounted, so `git` does not work inside the
container from a linked worktree — take commit SHAs on the host.

Image ID, pins and checksums: `docs/TOOLCHAIN.md`.

## Tiers

| Tier | What it runs | Gate? |
|---|---|---|
| **quick** | prints every tool version, then `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (both workspace crates since cycle 182: the root `pdlang` and `crates/pdlang-front`) (fmt/clippy are real gates now — the container has them; the host-era `[skip]` lines are gone), then (cycle 35) `python3 harness/test_sweep.py` — the sweep.py self-test (B21 ARM fma check on synthetic `.ll`/objdump: folded fma passes, missing `vfma` on a non-constant fma fails; `expect=error` parser; cycle 36: the mono layout — a 1-channel hvcc buffer vs a matching pdlang buffer passes, vs a non-zero or a `-0.0` right channel fails; cycle 37: the non-gating `# inexact rows` report — 0 counts not listed, a passing dN=5 row listed, a failing row not double-reported); cycle 39+: `python3 harness/test_control_vectors.py`; cycle 44: `python3 harness/test_control_model.py` — 16 unit tests of the timed control model's queue / timestamp arithmetic (FIFO / sorted insert, cancel, ms↔samples truncation, metro's integer period, hashes, `%g`/`%.3f`, slot limit, receiver priority, horizon), ~0.1 s) | yes |
| **full** | quick, then: `cargo build`; emit `test-osc.pd` through `render-emit-mul{,-wasm,-arm}` (cycle 43; the patch-less `render-emit{,-wasm,-arm}` are gone) and the CLI-hygiene check (no args / `--help` / `-h` / an unknown or deleted command: usage on stderr, exit 2, no file written; `--version` exit 0); link the native candidate (gcc 13.3), the wasm candidate (wasi-sdk 34, `wasm32-wasip1`), and the ARM object with a hard-float link (`-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs`, 0 `.f64` asserted; no run, D16); `cmp` vs the committed refs `harness/evidence/pdlang_render*`; SNR-cluster parity on `test-osc.pd`, ≥ 90 dB: **native** = `harness.py --n 1 --candidate` (vs hvcc built with gcc 13.3 / glibc 2.39); **wasm** = `harness/emcc_oracle.py --n 1 --candidate harness/wasm_candidate.sh` (vs hvcc's C built with the image's emcc 6.0.13 and run under wasmtime 50 — Plan D54; this number governs the exit code, the native-hvcc number is printed beside it, not gated); then (cycle 33, R14) the **quick corpus sweep** `harness/sweep.py --corpus --quick --jobs J` (N=1 native / 1 emcc hvcc since 2026-10-29, was 2/1; cycle 36, B20: J = 8 when `nproc` ≥ 16, else 4), failing on any failing row — 156 s of the 184 s `full` at 89 rows (cycle 33); **200 s of the 228 s `full` at 111 rows** (cycle 34, vd~ + j20–j24 added, one other worker running; B20's subset NOT applied — at, not over, the ~200 s trigger); **cycle 36: 140 rows (+17 control rows) → 243 s at `--jobs 4` (over the ~240 s trigger), 136 s at `--jobs 8`, so `full` uses 8 on a ≥ 16-core host — no coverage cut**; then (cycle 35) the **sweep-err leg** on the same binary (`harness/corpus-errors.txt`, 31 rows since cycle 36, 46 since cycle 37, ~0.4 s); cycle 37: 165 rows → gated leg 148 s at `--jobs 8` (w2), under the ~240 s B20 trigger, plus the non-gating `# inexact rows` block | yes — the judge must not accept a red `full` |
| **sweep** (cycle 32, B12 / R14) | `versions`, `cargo build` (debug, as `full`), then `harness/sweep.py --corpus harness/corpus.txt` (default `--jobs 4`; extra args after `sweep` are ADDED to the defaults and go to `sweep.py` — `--jobs 4` is kept unless you pass `--jobs N`/`--jobs=N`; e.g. `ci/run.sh sweep --quick`, `ci/run.sh sweep --jobs 8 --geom 44100:37:300`; a later `--corpus FILE` replaces the default corpus). Per corpus row: native hvcc reference (N=1 by default since 2026-10-29; `--n 4` for a stability check) + emcc hvcc reference (N=1; `--emcc-n 2`), seed-pinned for `noise~`; native/wasm/ARM × mul/ctx candidates; SNR + differing samples vs both oracles, fma == hvcc `__hv_fma_f` per target, 0 helper calls, 0 fast-math, ARM hard-float link / 0 `.f64` / `vfma` == IR fma minus all-constant (backend-folded) fmas (cycle 35, B21 — see below). Prints a fixed-width table and the wall time; writes `table.txt`, `rows.json`, `judge_rows.txt` under `$KIROCREW_SCRATCH/pdlang_sweep/` | yes (exit ≠ 0 iff any row fails, failing rows listed); `full` runs its `--quick` form |
| **bench** | `harness/bench.sh`: pdlang vs hvcc native cycles/sample on `test-osc.pd`, steady loop only, median/min/spread, equal geometry asserted (see `docs/BENCH.md`) | no — exit ≠ 0 only on a harness error |
| **sweep-neg** (cycle 34) | `versions`, `cargo build`, then `harness/sweep.py --corpus harness/corpus-negative.txt --quick` (`--jobs 4` default; extra args ADDED, a later `--corpus FILE` replaces the file). The negative corpus merges the three hand-run `disc.txt` files (judge cycle 32, w1-vd cycle 33, judge cycle 33): 7 `<orig> => <variant> … expect=fail` rows (delay/vd~ ±1 sample, feedback gain) and 4 controls that MUST pass (3 `<orig> => <orig>` identity controls + the j19 write-size EQUIVALENCE control); cycle 36 adds 3 CONTROL-layer `expect=fail` rows (p1 `del 7.3 → 7.35`, q2 `del 20.37 → 20.4`, verbatim test-line ramp `1 2000 → 1 2001`; variants in `harness/evidence/ctlcorpus-cycle36/neg/`) and 2 identity controls (mono test-line, stereo q1) → 10 + 6; cycle 37 adds a swapped `dac~` map (d2), a perturbed osc~ message (s2) and the d2 identity control → 12 + 7. sweep.py runs in **expectation mode** (see below) | yes — exit 0 iff exactly the `expect=fail` rows fail the SNR bar and every control passes |
| **sweep-err** (cycle 35) | `versions`, `cargo build`, then `harness/sweep.py --corpus harness/corpus-errors.txt` (`--jobs 4` default; extra args ADDED, a later `--corpus FILE` replaces the file). Every row is `<patch> as <name> expect=error:/REGEX/` (the judges' hand-run hard-error probes: `judge-probes-cycle32/herr/e_*` minus `e_vd`, `judge-probes-cycle33/herr/h1–h5`, `judge-probes-cycle34/k4`; cycle 36: w1-line's 18 control refusals `line-cycle35/herr/h01–h18` + the cycle-35 judge's `qe1_float_obj` → 31 rows; cycle 37: + `dacargs-cycle36/herr/e01–e12` + `judge-probes-cycle36/herr/re1–re3` → 46 rows). No oracle, no render: each of the 6 emit subcommands must exit **rc 15** with a stderr diagnostic matching REGEX. Also run as the last leg of `full` | yes — exit 0 iff every row is refused as expected; a refused shape that starts compiling FAILS |
| **model** (cycle 34) | `versions`, then `harness/delay_model.py --emcc` (verbatim `test-delwrite.pd`, its 3 default geometries) and `harness/control_model.py --emcc --schedule --mutants` on the 3 verbatim control patches `test-line.pd`, `test-phasor-signal.pd`, `test-phasor-control.pd` (its 4 default geometries). No pdlang build. FAILS on a non-zero exit, a missing `MODEL EXACT` line, any non-zero `diff_native` / `diff_emcc` / `schedule_vs_model` (or `exact:false`), or a mutant that differs on NO patch/geometry. `diff_emcc_vs_native` and per-row `mutant_*` counts are reported, not gated. ~67 s, so it is **not** a leg of `full` (budget ~30 s). **Cycle 44 (task 44.2):** then `harness/control_timed_model.py --hvcc --emcc --mutants` — the pure-Python model of hvcc's TIMED control output (pd2hv graph build + hvcc's message queue, `docs/DESIGN-control-timed.md`) on the 6 timed `tests/pd/control` vectors (test_delay, test_pipe, test_metro ×100, test_timer ×20, test_line, test_loadbang) + probes t1–t4 + the negative n1 (`harness/evidence/timedmodel-cycle44/probes/`); FAILS unless all 11 rows are `EXACT` (model = golden = hvcc HV_SIMD_NONE gcc = hvcc emcc/wasmtime) / `EXPECTED-FAIL ok`, `TIMED MODEL EXACT` is printed, and each mutant (lifo, del_plus1, metro_float, block_ts, flush_keep_ts, recv_shallow_first) changes ≥ 1 trace. The tier now takes ~101 s | yes |
| **ctlvec** (cycle 38, task 38.2) | `versions`, `harness/test_control_vectors.py` (runner self-test), then `harness/control_vectors.py` (`--jobs 4` default; extra args ADDED, e.g. `--cc clang`, `--only test_metro`, `--strict`, `--json FILE`, `--inventory-only`): every `_test_control_patch*` call in hvcc's `tests/test_control.py` run as hvcc's framework runs it (compile_dataflow + `_run_hvcc` notification rules, template main `tests/src/test_control.c`, template Makefile flags, x86 flavours HV_SIMD_NONE/SSE/SSE_FMA/AVX, gcc 13.3 by default), stdout vs `<stem>.golden.txt`; prints a per-test table (MATCH / DIFF / hvcc-error / expect-error ok / expect-warning ok / no-golden / run-error / skipped, per-flavour result, wall time), counts per S/T/V/X class, and the per-test / per-object inventory. hvcc side ONLY (no pdlang). Exit 0 iff the self-test passes and every call produced a row; hvcc's own DIFFs / crashes are printed findings. Cycle 38: 98 MATCH, 5 expect-error ok, 1 expect-warning ok, 1 skipped, 1 DIFF (test_inlet SIMD), 2 run-error (array_long, threshold: AVX SIGSEGV) — `harness/evidence/ctlvec-cycle38.txt`, `docs/DESIGN-control-runtime.md`. ~226 s at `--jobs 6`, so it is **not** a leg of `full` | no |
| **ctlvec-pdlang** (cycle 39, task 39.1) | `versions`, `cargo build`, `harness/test_control_vectors.py`, then `harness/control_vectors.py --pdlang $BIN` (also run as the LAST leg of `full`, ~7 s, `--jobs 4`; extra args ADDED). Rows: the tests pdlang supports (`control_vectors.PDLANG_SUPPORTED` = test_width, test_print, test_trigger, test_naked_dollar, their own `num_iterations`) + the print probes `harness/evidence/print-cycle39/probes/p1_g_floats`, `p2_symbols_dollar`, `p3_order_width_dac` (expected trace = `<stem>.golden.txt` beside each, hand-written, and confirmed by hvcc) + ONE negative row `n1_order_reversed` (`--probe-fail`: the p3 patch with its golden reversed). Per row: hvcc compile_dataflow + the template main, HV_SIMD_NONE, built with gcc (`hvN`) and with emcc `-sSTANDALONE_WASM` run under wasmtime (`hvE`); pdlang `render-emit-ctx[-wasm|-arm]` linked with `harness/pdlang_print_shim.c` (hvcc's `[@ %.3f] %s: %s` text, `%g`/`%s`/`bang` atoms; native gcc, wasm32-wasip1 wasi-sdk + wasmtime, thumbv7em hard-float link only). Columns (LINE-EXACT, `assertEqual`): `hvN=G`, `hvE=G` (the oracle agrees with the golden), `natG`/`natH` (pdlang native vs golden / hvN), `wasmG`/`wasmE`/`wasmH` (pdlang wasm vs golden / hvE / hvN), `arm` (link OK). A row PASSES iff every column is MATCH and arm OK; the negative row must DIFF from its golden on native AND wasm (`EXPECTED-FAIL ok`). Exit 1 on any other outcome (`harness/evidence/print-cycle39/logs/negative-red.log`: the negative row run as a normal `--probe` -> rc 1). The non-gating `ctlvec` tier is unchanged. **Cycle 40 (w1-ctlbinop):** `PDLANG_SUPPORTED` += test_add, test_subtract, test_multiply, test_divide, test_div, test_empty_patch, test_hanging_binop (11); probes += `harness/evidence/ctlbinop-cycle40/probes/f1_fanout_msgs`, `f2_fanout_hot_cold`, `f3_binop_semantics`, `f4_fanout_div_abs` and the cycle-39 judge's `harness/evidence/judge-probes-cycle39/probes/j1_g_lists_nested`, `j2_multi_label_tfab`; a second negative `n2_fanout_reversed` (f1 with its fan-out order reversed in the golden). 22 rows, ~19 s **Cycle 41 (w2-ctlmsg):** `PDLANG_SUPPORTED` += test_msg, test_msg_remote_args, test_remote_msg, test_send_receive (15); probes += `harness/evidence/ctlmsg-cycle41/probes/c1_bus_recv_order`, `c2_remote_after_fanout_dollar_cold`, `c3_subpatch_depth_xsort`, `c4_comma_dollar_parts_bus_sym`, `c5_leading_semi_empty_remote` and the cycle-40 judge's `harness/evidence/judge-probes-cycle40/probes/j5_fanout_nested_tfeedback`, `j6_list_cold_k_div_trunc`; a third negative `n3_recv_order_reversed` (c1 with its bus receiver order reversed in the golden). 34 rows **Cycle 42 (w1-ctlmath):** `PDLANG_SUPPORTED` += test_eq, test_neq, test_greaterthan, test_greaterthaneq, test_lessthan, test_lessthaneq, test_max, test_min, test_pow, test_mod, test_atan2, test_and, test_bin_and, test_bin_or, test_bin_shiftleft, test_bin_shiftright, test_abs, test_sin, test_cos, test_tan, test_atan, test_exp, test_log, test_log2, test_log10, test_sqrt, test_wrap (42); probes += `harness/evidence/ctlmath-cycle42/probes/g1_intcast_mod_shift_bits`, `g2_pow_defaults_logic`, `g3_unop_edges_lists`, `g4_cmp_cold_hot_bang_number` and the cycle-41 judge's `harness/evidence/judge-probes-cycle41/probes/j7_leading_semi_local_bus`, `j8_remote_parts_after_siblings`; a fourth negative `n4_mod_as_c_remainder` (g1 with `mod`'s result written as C's `%` remainder in the golden). 68 rows | yes (in `full`) |
| **pdref** (cycle 103, Phase 4b step 2) | `versions`, `cargo build`, `harness/test_pdref.py`, then `harness/pdref.py` (extra args ADDED; with no `--pdlang-arg=-fcompat=` pdlang renders in the default mode, pdlang since cycle 112; `--rows FILE` replaces the default `harness/corpus.txt`, e.g. `ci/run.sh pdref --rows harness/pdref-rows.txt`; also `--n-pd N` (default 2), `--jobs J` (default 4), `--json OUT`). Needs the `c31` image (libpd at `/opt/libpd`). Per row: vanilla Pd (`harness/pd_render_driver.c` + libpd) rendered N times as separate processes, hvcc (`harness.render_n`, ONE build), pdlang (`render-emit-mul` + `harness/pdlang_render_shim.c`), native only; prints `snr(pd,pdlang)`, `snr(pd,hvcc)`, `snr(hvcc,pdlang)` per channel (pd render 1) and the intra-pd SNR (min `snr(pd_1,pd_k)`; `pd-unstable` below 90 dB). Ends with a summary: rows banded by worst-channel `snr(pd,pdlang)` (inf / >= 90 / 60-90 / < 60), error / `pd-create-err` / `noise~` / `pd-unstable` rows counted apart, and which of hvcc / pdlang is closer to pd where they differ. Cycle 104: renders the sweep's geometry set (the default 48000:480:100 plus each line's `@geom`: 250 renders on the corpus, as `harness/sweep.py`); `--bin` is optional (default `$CARGO_TARGET_DIR/debug/pdlang`, the binary the tier builds; a clear error when absent); `--pdlang-arg ARG` (repeatable) appends ARG to pdlang's `render-emit-mul` argv after the row's `--noise-seed=`, e.g. `ci/run.sh pdref --pdlang-arg=-fcompat=libpd`; each row keeps `pd.f32`, `pd_<k>.f32`, `hvcc.f32` (also on a reference-store hit) and `pdlang.f32` (float32, channel-major per block) under `$KIROCREW_SCRATCH/pdlang_pdref/<row>/`; rows below 90 dB get a lag / first-difference report on the worst channel (best integer lag of pdlang vs pd within +/-128 samples, > 0 = pdlang late, and its SNR; first index with |pd - pdlang| > 1e-3), in the row line, the summary (15 worst deterministic rows) and `--json`. Evidence: `harness/evidence/pdref-cycle103/`, `harness/evidence/pdref-cycle104/` | no — this tier stays report-only; exit ≠ 0 only on a runner error. `full` gates pdref per mode (next row) |
| **pdref gate** (cycle 111, D1; `pdref_gate_run` in `full`, alone as `ci/run.sh pdref-gate`) | For each mode in `PDREF_GATE_MODES` (one list near `pdcheck_run` in `ci/run.sh`; `libpd pdlang` (modes) since cycle 112, D1, when pdlang became the default), `full` runs, after the sweep-err leg: the pdcheck leg (`harness/pdcheck.py --compat <mode>`, fails on a crash or a missing patch), then `harness/pdref.py --pdlang-arg=-fcompat=<mode> --json` (the corpus's 250 renders vs libpd) and `harness/pdref_baseline.py --baseline harness/baselines/pdref-pd.json --mode <mode>` (plus `--deviations harness/baselines/deviations-<mode>.txt` when that file exists). The comparator keys rows by name and bands them with pdref.py's own `category()`. Prints `FELL` / `MISSING` / `LISTED` / `IMPROVED` / `NEW` rows, then `pdref-baseline mode=<mode>: held=… improved=… fell=… listed=… still-low=… new=… missing=…`; `ci/gate.sh` shows these lines. The baseline is pre-D1 pd mode (= today's `libpd` mode), 194 of 250 renders ≥ 90 dB, run-to-run spread 0 dB, so no tolerance (`harness/baselines/README.md`). ~16 s per mode measured (cycle 111, warm refcache); `ci/run.sh pdref-gate` ~3 min with a cold cargo build, 10-12 s per mode warm (cycle 132). `pdref-gate --baseline FILE` replaces the baseline, for testing the gate only. Cycle 133: `pdref_baseline.py --list-still-low` adds, after the RESULT line, one `STILL-LOW` / `LISTED-CH <row>: <category> snr(pd,pdlang) ch0=… ch1=…` line per still-low / listed row with every channel's current SNR (the summary bands by the worst channel only); the default output and the exit code are unchanged, and `full` does not pass it | yes — FAILS on a baseline row ≥ 90 dB vs libpd now below it and not listed, a baseline row missing from the report, or a runner error |
| **plibpd gate** (cycle 122, D2; `plibpd_gate_run` in `full` right after each mode's pdref gate, alone as `ci/run.sh plibpd-gate`; report-only as `ci/run.sh plibpd [plibpd.py args]`) | For each mode in `PDREF_GATE_MODES`: `harness/plibpd.py --mode <mode> --baseline harness/baselines/plibpd-<mode>.json` renders the 45 patches of `harness/plib/gate-patches.txt` (main file from `harness/plib/main-files.txt`, the OWL library at `PDLANG_PLIB_SRC`) in vanilla Pd (`harness/pd_io_driver.c` + libpd: audio input, every plib event kind, the patch's `s NAME @owl` names bound) and in pdlang (`render-emit-ctx -fcompat=<mode>` + `harness/pdlang_param_shim.c`), both driven with plib's own stimulus (`plib_report.gen_events` on hvcc's receivers, `param_vectors` `adc_input.f32`; 94 x 512 frames at 48 kHz). Per row: `audible` (worst-channel `snr(pd,pdlang)`), `silent` (both renders all zero; counted apart, trace still compared), `refused` or `error`; and the print + host-send trace, `exact` or `differs`. Prints one line per row, `plibpd (<mode>): N rows: …` tallies, `MOVED` (> 0.1 dB) / `NEW` / `IMPROVED` rows, then any `FELL` / `TRACE` / `NEWERR` / `MISSING` row and `plibpd gate (<mode>): F failure(s), I improvement(s)`; `ci/gate.sh` shows the tallies and failures. Baselines taken on master 808122a6 (cycle 122; 32 audible, 21 of them ≥ 90 dB, 8 silent, 5 refused; 32 traces line-exact, 8 differ; run-to-run 0 dB). Wall time measured: 7 s per mode (warm hvcc reference store), 9 s with `PDLANG_REFCACHE=off`; 14 s added to `full` for both modes (cycle 122 `full` run). Evidence: `harness/evidence/pdrefplib-cycle122/`. Since cycle 129 `harness/baselines/plibpd-deviations-<mode>.txt`, read by default when it exists (pdlang mode: no row since cycle 135; `FmPerc` was listed under `osc-1word` in cycles 129-134), lists rows allowed to fall (`LISTED`, not a failure; `--deviations FILE\|none` overrides) | yes — FAILS when a row that passed in the baseline (silent, or ≥ 90 dB) no longer does and is not listed, a line-exact trace stops being line-exact, a row that was not an error becomes one, a baseline row is missing, or the runner errors (rc 2; e.g. no OWL library). Improved rows are reported, never failures |
| **fmpd gate** (cycle 130, D2; `fmpd_gate_run` in `full` right after each mode's plibpd gate, alone as `ci/run.sh fmpd-gate`) | For each mode in `PDREF_GATE_MODES`: `harness/fmpd.py --mode <mode> --baseline harness/baselines/fmpd-<mode>.json` (with `harness/baselines/fmpd-deviations-<mode>.txt` when it exists, read by default) renders FascinationMachine I-V for 1 s (750 ticks) and II for 4 s (3000 ticks), rows `<stem>@1s` / `<stem>@4s`, from `PDLANG_FM_SRC`, in vanilla Pd (`harness/pd_render_driver.c` + libpd) and pdlang (`render-emit-ctx -fcompat=<mode>` + `harness/pdlang_param_shim.c`): 48 kHz, block 64, no events, no input (promoted from `harness/evidence/fmpd-cycle116/probe.py`). Per row the worst channel's `snr(pd,pdlang)`; print lines are reported, not gated (FM V's two are Pd's own console errors). Prints one line per row, `fmpd moved` lines, `LISTED` / `IMPROVED` / `UNNEEDED` rows, any failing row and `fmpd gate (<mode>): F failure(s), …`. Baselines taken on master 3ca24bf2: libpd mode inf on every row but IV 146.53 dB; pdlang mode I 98.22, II 95.12, III 89.10, IV 92.78, V 123.26, II at 4 s 82.58 dB; pdlang lists III 1 s and II 4 s under `osc-1word` (inf without it; cycle 135, K6: both inf in pdlang mode, no row listed). Wall time measured: 8 s per mode (debug build), 16 s for both. Self-test `harness/test_fmpd.py` in `quick`. Evidence: `harness/evidence/fmpdgate-cycle130/` | yes — FAILS when an unlisted row is below its baseline by more than 0.1 dB (`FELL`; +inf only equals itself; also a silent ↔ audible change) or below 90 dB (`BELOW90`), a listed row is below 80 dB (`BELOW80`, K5), a row is an error (`ERROR`), a baseline row is missing (`MISSING`), a row is not in the baseline (`NEW`: the row set is fixed), or the runner errors (rc 2; e.g. no FascinationMachine corpus) |
| **vanilla-inv** (cycle 144, D5 step 1; `vanilla_inv_run` in `full` right after the forms gate, alone as `ci/run.sh vanilla-inv`) | `harness/forms/vanilla.py --check`: builds `harness/forms/pd_classes.c` against the image's `/opt/libpd/lib/libpd.a` (Pd 0.56-5), lists `pd_objectmaker`'s creators again, creates every box of `harness/forms/vanilla-0.56-5.tsv` in libpd with no arguments (one process each; the subcommand forms of `list` / `text` / `array` / `scalar` / `file` / `snake~` as their own rows), writes one probe per row (every inlet fed, every outlet observed) and compiles it with `pdlang -fcompat=<hvcc\|libpd\|pdlang> -c`. Prints `vanilla-inv <mode>: lowered … refused … unknown … error …` per mode, one `vanilla-inv DIFF` line per difference and the row count. 330 rows (317 boxes Pd creates, 13 source-scan names it does not); wall time measured 6-7 s (debug build, cycle 144). The scope check (cycle 154; `--scope` alone, from the tsv) reads `docs/VANILLA-SCOPE.md`'s excluded list and prints `vanilla-inv in-scope <mode>: rows 241, lowered N, …` and `vanilla-inv excluded <mode>: rows 76, …`; since cycle 156 every created name is a known class, so on project master each mode's excluded line reads `rows 76, lowered 0, refused 76, unknown 0, error 0` and in-scope lowered is 177 (libpd, pdlang) / 167 (hvcc) (`harness/evidence/vanknown-cycle156/`). Re-measure after a change that moves a row: `ci/container.sh run sh harness/evidence/vanilla-cycle144/build.sh <pure-data f009fd8d source>` (re-renders `docs/FORMS.md`'s section too). Evidence: `harness/evidence/vanilla-cycle144/` | yes — FAILS when the row set, a Pd cell (created, class, inlets / outlets and their kinds) or a per-mode result differs from the tsv, or `docs/FORMS.md`'s "Vanilla Pd 0.56-5 objects" section is not what `vanilla.py --render` writes; and on the scope check: excluded rows are refused in every mode, never lowered or `unknown` (box or args probe), and `docs/VANILLA-SCOPE.md`'s list and counts match the tsv |
| **hvcc-scope** (cycle 162, D7 step 1; `hvcc_scope_run` in `full` right after vanilla-inv since cycle 163, D7 step 2, alone as `ci/run.sh hvcc-scope`) | `harness/hvcc_scope.py --check --jobs 4`: one probe per object / abstraction of mainline hvcc's `docs/reference/objects/supported.md` (214 rows), hvcc's `compile_dataflow` and `pdlang -fcompat=hvcc -c` on each, vs `harness/hvcc-scope.tsv`. ~20 s warm. Re-measure with `--build` after a change that moves a row. Evidence: `harness/evidence/hvscope-cycle162/`, `docs/HVCC-SCOPE.md` | yes — FAILS when a row, hvcc's verdict or pdlang's hvcc-mode result differs from the tsv |

### Expected failures (sweep.py expectation mode, cycle 34)

A corpus line ending in `expect=fail` (last token, after any `@geom …`), or a final row
name passed to `--expect-fail NAME[,NAME…]` (repeatable; geometry-suffixed names for
non-default geometries), marks a row that MUST fail. As soon as one row is so marked,
sweep.py's exit is: 0 iff every expected-fail row fails **with an SNR bar failure**
(`… dB vs … < 90`; a row failing only on MISSING / EMIT_ERR / ORACLE_ERR / GEOMETRY /
link / run does not count as discriminated) AND every other row passes; else 1, with
`EXPECTED-FAIL ok` / `CONTROL pass ok` / `UNEXPECTED …` per row. An `--expect-fail` name
matching no row is a usage error (exit 2). Without any marked row the exit rule is the
ordinary one. `harness/corpus-negative.txt` rows must never be added to
`harness/corpus.txt` as positive rows.

### Expected hard errors (`expect=error`, cycle 35)

A corpus line ending in `expect=error` or `expect=error:/REGEX/` (REGEX runs to the last
`/` of the line, may contain spaces, must not contain `#`) is an EXPECTED-ERROR row: no
hvcc/emcc oracle, no render, no `@geom` (a `@geom` or `=>` on such a line is a failing row).
The row PASSES iff every `render-emit-{mul,ctx}{,-wasm,-arm}` exits rc 15 with a non-empty
stderr diagnostic that matches REGEX (`re.search`). rc 0 (the refused shape compiles),
another rc, an empty or non-matching diagnostic FAIL the row, under the ordinary exit rule —
so a VALID patch marked `expect=error` makes the tier exit 1 (control-of-the-control, cycle 35
evidence `harness/evidence/sweepfix-cycle35.txt`). Such rows may also sit in an
expectation-mode corpus (they count as rows that must pass). `--compare-bin` on an
expect=error row requires both binaries to refuse with rc 15 and an identical diagnostic.
When a pdlang change deliberately lifts a refusal, move its row out of
`harness/corpus-errors.txt` (into `harness/corpus.txt` if it is now supported).

### Mono hvcc renders (cycle 36, task 36.2)

pdlang's shims always write two channels per block (`[bs L][bs R]`); hvcc writes one
buffer per `dac~` channel, so a verbatim `dac~ 1` patch renders ONE channel in hvcc.
sweep.py reads the channel count off the native hvcc build0 render (`len / (bs·blocks)`).
For a 1-channel row every candidate (native + wasm, mul + ctx, vs both oracles) is
re-laid out (`sweep.fit_to_oracle`, the idea of `line-cycle35/verbatim_check.py`'s
`relayout`): pdlang's LEFT channel is scored against hvcc's channel, and its RIGHT
channel must be all **+0.0 bits** — any other value (`-0.0` included) is counted
(`<mode>_xnz` in rows.json), added to the wasm dE/dN differing counts, and fails the row.
Such rows are also listed after the table in a `# mono rows` block (`xnz=natM/natC/wasmM/wasmC`).
2-channel rows are scored exactly as before (the 123-row cycle-35 quick table is
byte-identical with the old and the new sweep.py: `harness/evidence/ctlcorpus-cycle36.txt`).
Corpus rows added in cycle 36: verbatim `test-line` (+ 44100/37/300), `test-phasor-signal`,
`test-phasor-control`, `control-model-cycle33/p1–p7` (p2 + 96000/64/500), judge
`judge-probes-cycle35/q1–q4` (q4 + 48000/1/3000) → 140 rows.

### Inexact rows — a NON-gating exactness report (cycle 37, task 37.2)

The gate is the SNR bar (> 90 dB, C1), so a row can drift from 0 differing samples to
91 dB without failing — `dacargs-cycle36/f1_osc_fracarg_finding.pd` (`osc~ 440.1`) passes
at 90.85 dB with 47 723 differing (B27). After the table (and the `# mono rows` block)
sweep.py prints ONE `# inexact rows` block: every **passing** row with any non-zero
pdlang-vs-hvcc differing count — `natM.dN` / `natC.dN` (vs native hvcc build0; rows.json
`natM_diff_nat` / `natC_diff_nat`, new in cycle 37), `wasmM`/`wasmC` `dE` / `dN` (vs emcc /
native build0) and the mono `xnz` counts — with those counts and the row's SNRs. The
`# rows=` summary line carries `inexact=N`. Failing rows are not listed (they are in the
FAIL list), nor expected-error rows, nor the hvcc-vs-hvcc `em≠hv` count. It is a report
for the judge: it never changes a row's status, the bar, or any exit code (sweep, `full`,
`sweep-neg` expectation mode, `sweep-err`). Self-test: `harness/test_sweep.py`
(`InexactReport`: a row with 0 counts is not listed, a passing row with dN=5 is, a failing
row is not double-reported). Corpus rows added in cycle 37: w1-dacargs' cycle-36 probes
`dacargs-cycle36/d1–d5, s1–s7, mono_m1, mono_m2, f1` (d2 + 44100/37/300, s2 + 48000/1/3000,
mono_m2 + 96000/64/500) and judge `judge-probes-cycle36/r1–r6` (r6 + 44100/37/300) → 165
rows; `sweep-err` + the 15 cycle-36 refusals (`dacargs-cycle36/herr/e01–e12`,
`judge-probes-cycle36/herr/re1–re3`) → 46 rows; `sweep-neg` + a swapped `dac~` map (d2
`dac~ 2 1 → 1 2`), a perturbed osc~ message (s2 `1234.5 → 1234.6`; variants in
`harness/evidence/gate36-cycle37/neg/`) and the d2 identity control → 12 + 7. Evidence:
`harness/evidence/gate36-cycle37.txt`.

### ARM `vfma` check vs constant folding (cycle 35, BACKLOG B21)

The `.ll` pdlang writes is the pre-codegen IR; the ARM backend folds an `llvm.fma.f32`
whose three operands are all literal float constants (o5_negzero_fanin: `fma(0.0, -1.0,
-0.0)`, 0 `vfma.f32`). The check is `vfma.f32 == IR fma − all-literal-constant IR fma`
(`sweep.arm_fma_check`); every fma with an SSA operand must still yield a `vfma.f32`,
and an extra `vfma` fails too.

### wasm oracle (cycle 30)

`harness/emcc_oracle.py` runs emcc **directly** inside the image
(`PDLANG_CONTAINER=1` + `$EMCC` → mode `direct`; the image's emcc cache is
writable by any uid) and through `docker run owlprogram:develop` on the host
(mode `docker`, the cycle-29 path). Force one with `EMCC_MODE=direct|docker`.
Both modes produce byte-identical hvcc renders (11 patches, cycle 30 evidence
`harness/evidence/wasm-reproof-cycle30.txt` §2).

### Committed-ref cmps (re-baselined cycle 29 on LLVM 23.1.4; wasm refs re-baselined cycle 30, B5)

Gated (hard `cmp`, deterministic): `pdlang_render.ll`, `pdlang_render_wasm.ll`,
`pdlang_render_wasm.o`, `pdlang_render_arm.ll`, `pdlang_render_arm.o`.

Reported, not gated:
- `pdlang_render.o` — emitted for the **host CPU** (`get_host_cpu_name/features`),
  so its bytes depend on the machine (BACKLOG B4).
- `pdlang_render.wasm` — the **linked** module embeds the output file name in its
  name section and carries the wasi-sdk sysroot's libc debug sections.

### Sweep (cycle 32, BACKLOG B12 / Plan R14)

`harness/sweep.py` is the committed form of the judges' per-cycle sweep scripts
(`harness/evidence/judge-probes-cycle30/sweep30.py`, `…cycle31/sweep31.py`,
`anchors31.py`); it imports `harness.py` / `emcc_oracle.py` and does not change the
oracle logic. The corpus `harness/corpus.txt` lists one patch per line (`#`
comments, `<path> as <name>`, `<orig> => <variant>` negative controls) and the
`@anchors` directive (the `const TEST_*_PD` strings read from the working-tree
`src/lower.rs` and `crates/pdlang-front/src/pdparse.rs`). A missing / unsupported entry is a
FAILING row, never skipped. Other modes (run inside the image, e.g. via
`ci/container.sh run`): `--patches <files|dirs>`, `--select <regex>`, `--no-emcc`,
`--quick` (N=1/1, the same as the default since 2026-10-29), `--geom SR:BS:BLOCKS` (cycle 33; repeatable, default
`48000:480:100`: every row at every geometry, a non-default row is named
`<name>@sr/bs/blocks`; a corpus line may add its own with a trailing
`@geom SR:BS:BLOCKS …`; the wasm shims take it as `-DSR=<sr>.0 -DBS= -DNBLK=`,
their `#ifndef` defaults are the CI geometry so `wasm_candidate.sh` is unchanged),
`--ctx-partition LIST` (`PDLANG_CTX_PARTITION` for the NATIVE ctx candidate only —
the wasm ctx shim has no partition mode), and `--compare-bin <old_pdlang>` (byte-identity of `.ll`+`.o`
for all 6 `render-emit-*` subcommands, old vs `--bin`; exit ≠ 0 on any differing
file or emit error). Cycle-32 evidence: `harness/evidence/sweep-cycle32.txt`; cycle 33 (geometry,
delay corpus, `full` gate): `harness/evidence/sweep-cycle33.txt`; cycle 34 (vd~ probes v1–v9 + verbatim
`test-vd.pd` + judge j20–j24 in the corpus, `sweep-neg`, `model`): `harness/evidence/corpus-cycle34.txt`;
cycle 35 (B21 fma folding, `expect=error` + `sweep-err`, o1–o6 + k1/k2/k3/k5 in the corpus): `harness/evidence/sweepfix-cycle35.txt`;
cycle 36 (mono layout, control rows in all three corpora, B20 `--jobs 8`): `harness/evidence/ctlcorpus-cycle36.txt`.

## Loop convention

- Engineer: `ci/run.sh quick` while working; commit as `martin@rebeltech.org`.
- Judge: `ci/run.sh full` (fresh `env -i` shell, own scratch) before ACCEPT.
