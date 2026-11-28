# pdlang CI

Every gate and tool runs inside one pinned build container (`ci/Dockerfile`, driven by
`ci/container.sh`). The host needs only **docker + bash**. Run every command from the root of the
worktree you are gating.

| Script | What it does |
|---|---|
| `ci/run.sh <tier> [args]` | The entry point: runs one tier (below). On the host it re-execs itself through `ci/container.sh run`, which builds the image on first use; inside the image (`PDLANG_CONTAINER=1`) it runs the tier. Exit 0 iff the tier passes. |
| `ci/gate.sh <tier> [args]` | Runs `ci/run.sh <tier> [args]` with its full log in `$SCRATCH_DIR/logs/` and prints only `ci/logsum.py`'s summary (verdict lines, failing rows and tests, error blocks, every line starting `RESULT `). Exit code = `run.sh`'s. Prefer it to `run.sh`. |
| `ci/test.sh [cargo test args]` | `cargo test` in the container, printing only compile errors, failing tests (panic message + location) and the `test result:` lines. A filter that matches no test prints `error: no test matched` and exits 4. |
| `ci/probe.sh <rows-file \| patch.pd>... [-- sweep.py args]` | Builds the debug `pdlang` and runs `harness/sweep.py` on just those rows (pdlang vs hvcc, native + wasm, N=1 / emcc N=1). Exit 3 on a build failure. |
| `ci/where.sh <object>...` | Where a Pd object lives in pdlang: its status row, source lines, tests, form inventory, corpus rows, docs (`ci/where.py`). Reads only. |
| `ci/container.sh build \| run <cmd>... \| shell \| image-id` | Builds the image (tag `$PDLANG_IMAGE`) / runs a command in it / opens a shell / prints the image ID. |
| `ci/logsum.py <log> [--max N]` | The log summariser `gate.sh`, `test.sh` and `probe.sh` use; `--self-test` runs in `quick`. Past N lines (default 60) it cuts the middle of the summary, but keeps every gated leg's per-mode total line (`pdref-baseline mode=...`, `plibpd (<mode>): N rows`, `plibpd` / `fmpd` `moved (<mode>): N row(s) changed` and `gate (<mode>): N failure(s)`) in log order, so a `full` run's summary holds the same totals as the single-leg tiers'. |

`quick` does not build the debug `pdlang` that a probe or a `harness/pdref.py` run needs: run
`ci/container.sh run cargo build` first (or any tier that builds it).

The files a gate or test reads (probes, rows files, expected outputs, committed references) live under
`harness/testdata/<topic>/`. A run's evidence (results, logs, measurements) goes in the loop's evidence
dir, never the project tree.

## Inputs

| Variable | Used by | Meaning |
|---|---|---|
| `SCRATCH_DIR` | all | Your own scratch directory: cargo home, target dir, builds, logs (10km's `gate` sets it to the session's scratch). `gate.sh`, `test.sh`, `probe.sh` and `container.sh` stop when it is not set; `ci/run.sh` called directly on the host defaults it to `/tmp/pdlang_ci_scratch`. Parallel runs in one scratch collide. |
| `PDLANG_HVCC_SRC` | all | The hvcc oracle checkout (v0.17.3), mounted read-only. Required: there is no default. |
| `PDLANG_FM_SRC` | `fm`, `fm-gate`, `fmpd-gate`, `full` | The FascinationMachine corpus, mounted read-only. Unset (or absent) means not mounted, with a note, and those legs then fail saying so. |
| `PDLANG_PLIB_SRC` | `plib`, `plib-gate`, `plibpd`, `plibpd-gate`, `full` | The OWL patch library, mounted read-only; same rule. |
| `PDLANG_OWLPROG_SRC` | `harness/inexact/build_owl_hostmath.sh` (the `-fmath=host` OWL map, any OwlProgram checkout with `LibSource/fastpow.c`; without it `full`'s `inexact-gate` leg skips the `-fmath=host` specs but still runs the `fprecision=single` ones) | An OwlProgram checkout, mounted read-only at `C_OWLPROG`; same rule (unset or absent: not mounted, a note). |
| `PDLANG_CYCLONE_SRC` | `cyclone-ext` only (never `quick` or `full`) | A checkout of the cyclone externals repo `pdlang-cyclone` (`realpath ../pdlang-cyclone` beside a loop worktree), mounted read-only at `C_CYCLONE`; same rule (unset or absent: not mounted, a note), and `cyclone-ext` then fails naming the variable. The leg tests it only at the tree `ci/cyclone.pin` names. |
| `PDLANG_REFCACHE_DIR` | all | The hvcc reference store (`harness/refcache.py`, `docs/TOOLCHAIN.md`), mounted read-write and created when missing; an unusable store makes the harness behave as `off` with one warning. One summary line per run. Required unless `PDLANG_REFCACHE=off`. `harness/pd_src.sh` keeps Pd's source beside it (`PDLANG_PD_SRC`, default `pure-data-f009fd8d` in the store's parent directory). |
| `PDLANG_REFCACHE` | all | `on` (default), `verify` or `off` (nothing mounted). |
| `PDLANG_IMAGE` | all | Image tag, default `pdlang-ci:c32`. |
| `PDLANG_CARGO_CACHE` | all | A persistent cargo build cache, an absolute host path (10km's `gate` sets it for the Curator only, from the loop's `CURATOR_CARGO_CACHE`). Unset: no cache, the cargo home and target dir are in scratch. Set: mounted read-write at its host path; the cargo home is `$PDLANG_CARGO_CACHE/cargo_home`, and `run`'s default target dir (also when `CARGO_TARGET_DIR` names the scratch default, as `test.sh` and `probe.sh` do) is `$PDLANG_CARGO_CACHE/target`, with `$SCRATCH_DIR/pdlang_cargo_target` made a symlink to it so the binary paths stay the same (a real directory already there is kept, without the cache, with a note). Cargo rebuilds what depends on the worktree path, so one cache serves any worktree; keep the cache itself at one path (a moved or copied cache rebuilds every crate: the dep-info names the registry sources by absolute path). When such a run fails with an error that only damaged cache files cause (invalid crate metadata, a truncated archive, a bad registry download: `CACHE_DAMAGE` in `container.sh`), the cache is cleared and the run repeated once from cold, with a note. Never share it between Workers' worktrees: two builds from different worktrees at once rebuild each other's crates. |
| `PDLANG_CARGO_JOBS` | all | `[build] jobs = N` for the cargo home's `config.toml`, written only when that file is missing (default 4, so several gate runs on one host do not exhaust it). |
| `CARGO_TARGET_DIR` | all | Default `$SCRATCH_DIR/pdlang_cargo_target`, the binary the gates use (`.../debug/pdlang`, `.../release/pdlang`); with `PDLANG_CARGO_CACHE`, see above. `ci/container.sh shell` leaves cargo's `./target`. |
| `DOCKER` | `container.sh` | The docker command, default `docker`. |

The five inputs above have no host defaults. Inside the container they are always mounted at
fixed paths (the `C_*` values at the top of `ci/container.sh`), which the harness, the corpus files
and the baselines name; the repo root and the scratch are mounted at their host paths. The container runs as the host
uid:gid with `HOME` in scratch, so nothing becomes root-owned. Passed into the container when set:
`CARGO_TARGET_DIR`, `BENCH_WARMUP`, `BENCH_REPS`, `PDLANG_CTX_PARTITION`, `PDLANG_REFCACHE_STATS`,
`SIGEXPR_PD_AUDIO`. `ci/run.sh` appends every harness process's hvcc reference-store events
to `PDLANG_REFCACHE_STATS` and prints one per-kind summary line at exit: a path you set (inside the mounts) is
used and left in place for `harness/refcache.py summary <file>`; unset, a temporary file in scratch is used and
removed. Other knobs `ci/run.sh` reads (`BENCH_ARGS`, the probe-dir
overrides `TABSIG_PD_PROBES`, `VANOBJ_PD_PROBES`, `TABSIG_HV_ROWS`, ...) take effect only when set
inside the container (`ci/container.sh run bash -c '... bash ci/run.sh <tier>'`).

The central `.git` is not mounted, so `git` does not work inside the container from a linked
worktree: take commit SHAs on the host. `ci/container.sh` does so for the worktree it mounts: inside the
container `PDLANG_COMMIT` holds the host's `git rev-parse HEAD` of that worktree (unset when the host's git cannot
name it); `harness/owl/devtest/build.sh` writes it to its manifest when given no commit argument.

Reproducing a run from a fresh shell (nothing exported):

```bash
env -i HOME="$HOME" PATH=/usr/bin:/bin SCRATCH_DIR="$SCRATCH_DIR/ci" \
  PDLANG_HVCC_SRC="$PDLANG_HVCC_SRC" PDLANG_FM_SRC="$PDLANG_FM_SRC" PDLANG_PLIB_SRC="$PDLANG_PLIB_SRC" \
  PDLANG_REFCACHE_DIR="$PDLANG_REFCACHE_DIR" bash ci/run.sh full
```

## The image

`ci/Dockerfile`: Ubuntu 24.04 pinned by digest, apt packages pinned to exact versions from the
archive snapshot of their date; LLVM 23.1.4, Rust 1.99.1 (rustfmt + clippy), wasi-sdk 34.0,
wasmtime 50.0.0, ARM GNU (xPack) 15.2.1-1.1, emscripten / emcc 6.0.13, libpd 0.16.1 = vanilla Pd 0.56-5
(static, float32, at `/opt/libpd`), gcc / g++ 13.3, Python 3.12 and an hvcc venv (`pip
--require-hashes`). Every download is checked with `sha256sum -c`; no `curl | sh`. hvcc itself is
not in the image: the venv's `.pth` points at the mounted checkout. Pins, checksums and the image ID:
`docs/TOOLCHAIN.md`.

## Tiers

`full` is the acceptance gate; `quick` is the one to run while working. Every tier except `quick`,
`model` and `ctlvec` starts with `cargo build` (debug; `bench` builds release). A tier marked
"leg of `full`" runs the same check `full` runs, on its own. Times are measured values on the
16-core host with a warm cargo build and reference store; they grow with the corpora.

| Tier | What it checks | Gate | Time |
|---|---|---|---|
| `quick` | Tool versions; `cargo fmt --all --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test` (all workspace crates); the pdtree corpus driver (`cargo test -p pdlang-front --lib -- --ignored pdtree_corpus`); the layering guard `harness/check_layers.py` (`docs/ARCHITECTURE.md`); the harness self-tests (`harness/test_*.py`, `harness/test_mkprobe.py` and `harness/test_inexact.py` among them, `harness/test_irdiff_mode.sh`: its stderr compare, local-value-name compare, default-receive marker, library-prefix selector and mode-spec flags, and `harness/check_march_cpus.sh --self-test`: the `-march` CPU list vs the image clang's note) and `ci/logsum.py --self-test`. | yes | ~1 min |
| `full` | `quick`, then the legs listed in [The `full` tier](#the-full-tier). | yes | ~11 min |
| `sweep [sweep.py args]` | `harness/sweep.py --corpus harness/corpus.txt` at full strength (see [Sweep](#sweep)); `full` runs the `--quick` form. Extra args are added (`--jobs 4` unless you pass `--jobs`). Writes `table.txt`, `rows.json`, `judge_rows.txt` under `$SCRATCH_DIR/pdlang_sweep/`. | yes | minutes |
| `sweep-neg [sweep.py args]` | `sweep.py --quick` on the negative corpus `harness/corpus-negative.txt` in [expectation mode](#expected-failures-expectfail): exactly the `expect=fail` rows must fail the SNR bar and every identity control must pass. Never add these rows to `corpus.txt`. | yes | minutes |
| `sweep-err [sweep.py args]` | The [expected-error](#expected-hard-errors-expecterror) corpus `harness/corpus-errors.txt`: every refused shape must still be refused. Leg of `full`. | yes | seconds |
| `pdcheck [pdcheck.py args]` | `harness/pdcheck.py`: every patch of the three corpora compiled with `-fcompat=libpd` (or `--compat MODE`; `both` adds hvcc mode) through the driver (`-c`), `render-emit-mul` and `render-emit-ctx`; fails on a crash (panic, signal, timeout, non-zero exit with no diagnostic) or a missing patch; a clean refusal passes. `--bin X` checks another binary. Leg of `full` per mode. | yes | ~5 s per mode |
| `pdref-gate [--baseline FILE]` | The gated pdref leg, per mode of `PDREF_GATE_MODES` (see [Compatibility modes](#compatibility-modes)). `--baseline` is for testing the gate only. | yes | 10-16 s per mode; ~3 min with a cold cargo build |
| `plibpd-gate [--baseline FILE]` | The driven OWL library leg, per mode. | yes | ~7 s per mode |
| `fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']` | The FascinationMachine vs libpd leg, per mode. The options are for testing the gate only. | yes | ~8 s per mode |
| `ctlvec-pdlang`, `cyclone`, `ctlexpr`, `sigexpr` `[control_vectors.py args]` | The control-vector legs (below). | yes | ~26 s (`cyclone`) |
| `sigexpr-pd` | The `expr~` leg vs libpd (control `expr` vs libpd is in `tests`: `tests/cases/ctlexpr.mk`). | yes | |
| `tests` | The compliance test suite (`tests/README.md`): `make -C tests validate check` with the debug `pdlang`, the build in `$SCRATCH_DIR/pdlang_tests/` (fresh each run, its log `pdlang_tests.log`) and the goldens in `$SCRATCH_DIR/pdlang_tests_golden/` (kept). Fails on a validate error, a FAIL or a missing result. Leg of `full`. | yes | ~2 s warm (debug build) |
| `tabsig-pd`, `tabsig-hv`, `vanobj-pd` | The table / vanilla-object legs. | yes | |
| `blockunit-pd` | The block-unit leg (`fft~`, `ifft~`, `rfft~`, `rifft~`, `framp~`) vs libpd, >= 120 dB and the held dB. | yes | ~5 s warm (debug build) |
| `extsig` | The signal-external leg (Pd's extra/ classes the compiler embeds, through the shim) vs the shim-hosted run of the same C, >= 120 dB (expected inf). | yes | ~7 s warm (debug build) |
| `externals-pd` | `lrshift~` (`p251`), `bob~` (`p252`), `choice` (`p259`) vs libpd running the real external, >= 90 dB and the held dB (expected inf); then its `extpath` sub-leg, Pd's `loop~` (`p301`) compiled from a descriptor loaded with `--ext-path`, the same bars. | yes | not timed here (40 + 12 rows) |
| `extlib` | The C externals library (`externals/build.sh native\|wasm32\|arm <outdir>`: the shim and the 3 built-in classes): `harness/testdata/extlib-cycle258`'s `lrshift~` / `choice` patches render bit for bit equal natively and on wasm32 under wasmtime, an `lrshift~` patch links for thumbv7em, its `-emit-header` names the library; the arm library has no stdio / heap / syscall reference (`nm -u`), its shim state is below 100,000 B, the lowered classes fit the arm pools (`harness/ext_pool_check.sh`), and the shim's formatter equals `vsnprintf` (`harness/test_pdshim_fmt.c`). | yes | ~1 min warm (debug build) |
| `cyclone-ext` | The cyclone externals library, the repo `pdlang-cyclone` mounted from `PDLANG_CYCLONE_SRC` (not part of `quick` or `full`, which never read it): fails when the mount is missing (naming `PDLANG_CYCLONE_SRC`) or its files make another git tree than `ci/cyclone.pin` (naming both); then the repo's `make check`, its classes against the arm shim's pools (`harness/ext_pool_check.sh --classes` with the repo's manifest and descriptors and `--known <repo>/tests/arm-pools-known.txt`: another pool outgrown, or a known one grown past its recorded use, fails naming the pool; a tampered copy of the descriptors and of `externals/build.sh` must fail naming the object and the signals pool), its `tests/signal` probes through extsig's check and its `tests/pd` rows through externals-pd's (the same bars, its `tests/baselines`) in both pd modes with `--ext-path=<repo>/descriptors` and the repo's C, and its `tests/lib` patches linked with the repo's library and the shim alone, native == wasm32 bit for bit, one linked for thumbv7em (below). Run it as `PDLANG_CYCLONE_SRC="$(realpath ../pdlang-cyclone)" bash ci/gate.sh cyclone-ext`. | yes | not timed here |
| `inexact [--spec SPEC] [--rows FILE] [leg.py args]` | Report-only: the tolerance leg of the inexact build flags (`harness/inexact/leg.py`, `docs/DESIGN-inexact.md` section 4) on any spec, e.g. `libpd+fprecision=single`: the OWL map from `PDLANG_OWLPROG_SRC`, then each probe, OWL library row with a maths call (a `pdlang_*` import under `fmath=host`; under `fprecision=single` also a row whose object the flag changes) and FascinationMachine row rendered under SPEC (default `pdlang+fmath=host`) and its mode's default build, judged by `tolerance.py` against the kernel or patch-level limits; fails on a row FAIL / ERROR / NO-IMPORT / LIBM-LEFT. `--owl-tables fallback` / `--err-scale K` run the negative control (not the device's map: every row whose import reaches its output must FAIL), `--libm powf,...` sends imports to libm. | no | ~30 s per spec warm |
| `inexact-gate` | The inexact leg of `full`: `leg.py --gate` on `pdlang+fmath=host`, `libpd+fmath=host`, `hvcc+fmath=host`, `pdlang+fprecision=single`, `libpd+fprecision=single`, `pdlang+fprecision=single+fmath=host` and `libpd+fprecision=single+fmath=host`; also fails on a library / FM row without a patch-level limit that is not one of leg.py's `REPORT_ONLY`. Without `PDLANG_OWLPROG_SRC` there is no OWL map, so it skips the `fmath=host` specs (naming them) but still runs the two `fprecision=single` specs that need no map. | yes | ~100 s warm |
| `midivec [midi_vectors.py args]` | MIDI host input and output vs hvcc. | yes | ~55 s |
| `paramvec [param_vectors.py args]` | Host parameters and descriptors vs hvcc. | yes | |
| `fm-gate`, `plib-gate [plib_report.py args]`, `forms-gate` | The FascinationMachine / OWL library / form-inventory parity legs vs hvcc. | yes | ~2 min (`forms-gate`) |
| `vanilla-inv` | The vanilla Pd 0.56-5 inventory leg. | yes | 6-7 s |
| `hvcc-scope` | The hvcc `supported.md` scope leg. | yes | ~20 s |
| `example` | The user-guide leg. | yes | |
| `model` | Pure-Python sample-exact specs of hvcc vs the native and emcc hvcc oracles: `harness/delay_model.py --emcc` (verbatim `test-delwrite.pd`), `harness/control_model.py --emcc --schedule --mutants` (`test-line`, `test-phasor-signal`, `test-phasor-control`) and `harness/control_timed_model.py --hvcc --emcc --mutants` (hvcc's timed control output, `docs/DESIGN-control-timed.md`: the 6 timed `tests/pd/control` vectors and 8 probes line-exact, a negative probe rejected). Fails on a non-zero exit, a missing `MODEL EXACT` / `TIMED MODEL EXACT`, a non-zero `diff_native` / `diff_emcc` / `schedule_vs_model`, or a mutant that changes nothing (`diff_emcc_vs_native` and `mutant_*` counts are reported, not gated). No pdlang build. Not in `full`. | yes | ~100 s |
| `ctlvec [control_vectors.py args]` | hvcc side only, no pdlang: every `_test_control_patch*` call in hvcc's `tests/test_control.py` run as hvcc's framework runs it (template main, x86 flavours HV_SIMD_NONE / SSE / SSE_FMA / AVX, gcc by default), stdout vs `<stem>.golden.txt`, plus the per-object inventory. Exit 0 iff the runner self-test passes and every call produced a row; hvcc's own DIFFs and crashes are findings. Extra args added (`--cc clang`, `--only test_metro`, `--strict`, `--json FILE`, `--inventory-only`). Not in `full`. | no | ~4 min |
| `pdref [pdref.py args]` | Report: vanilla Pd (libpd, rendered `--n-pd` times, default 2) vs hvcc vs pdlang, native, per row of `harness/corpus.txt` (`--rows FILE` to replace it) at the sweep's geometries: per-channel SNRs, the intra-Pd SNR (`pd-unstable` below 90 dB), a band summary, and a lag / first-difference report for rows below 90 dB. `--pdlang-arg ARG` (repeatable) adds ARG to pdlang's argv, e.g. `--pdlang-arg=-fcompat=libpd`; without it pdlang renders in its default mode. Renders kept under `$SCRATCH_DIR/pdlang_pdref/<row>/`. Exit ≠ 0 only on a runner error. | no | long on the whole corpus |
| `plibpd [plibpd.py args]` | Report: the driven OWL library leg's renders for any rows / mode (default `--mode libpd`); with `--baseline` it lists each moved row and fails like the gate. | no | |
| `variants [variants.py args] SPEC.py...` | Pin a pd-mode cause with a Pd-equivalent edited copy of a row (`harness/variant-specs/`; format: `python3 harness/variants.py --help`): the variant's SNR counts only when Pd's render and trace are unchanged; fails when a variant changes Pd, or on a spec error. Results in `$SCRATCH_DIR/pdlang_variants/results.txt`. | no | seconds |
| `fm [fm_report.py args]` | Report: one line per FascinationMachine top-level patch (hvcc's result, then pdlang's first refusal or its parity result). | no | |
| `plib [plib_report.py args]` | Report: one line per OWL library patch with a source file (70): hvcc's verdict, pdlang's (MATCH / MATCH-SILENT / REFUSED + first diagnostic / MISMATCH / LIMIT), whether hvcc's render is silent; tallies and the refusal breakdown. | no | |
| `bench` | `harness/bench_pd.py` (hvcc speed patches + kernel rows) and `harness/bench_fm.py` (FascinationMachine I-V) on a release `pdlang`: each mode vs hvcc -O2 and libpd, plus thumbv7em `.text`. Numbers only (`docs/BENCH.md`), logs in `$SCRATCH_DIR/bench/`; fails only on a harness error. | no | minutes |

## The `full` tier

In order, each leg failing the tier:

1. `quick`.
2. `cargo build`; emit `test-osc.pd` from `$PDLANG_HVCC_SRC/tests/pd/signal/` with
   `render-emit-mul{,-wasm,-arm} -fcompat=hvcc` and link it: native (gcc), wasm (wasi-sdk,
   `wasm32-wasip1`), ARM hard-float (`-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16
   --specs=nosys.specs`, no `.f64` instruction allowed; linked, not run).
3. CLI hygiene, from an empty directory (`docs/CLI.md`): `--help` / `-h` print the usage on stdout
   and exit 0; command-line errors print `pdlang: error: ...` on stderr and exit 1; the internal
   commands print their usage and exit 2; a refused patch prints `<file>:<line>:<col>: error: ...`
   and exits 1; a good patch prints nothing and writes exactly one `<stem>.o`. No error writes a file.
4. `example`: `examples/check_example.py` runs every `sh gate` / `sh gate-fail` block of
   `docs/USER-GUIDE.md` and compares the `text gate-expect` blocks; compares the audio of the
   `examples/host-c` programs (native, wasm32) byte for byte with the harness render of the same
   patch, events and block count (and requires another parameter set to differ); and checks that
   `docs/OBJECTS.md` is what `harness/gen_objects.py` generates from `docs/STATUS.md`
   (`python3 harness/gen_objects.py > docs/OBJECTS.md` after editing STATUS). Then `hostmath`
   (`-fmath=host` with the libm map renders the default build byte for byte) and `inexact-gate`
   (`-fmath=host` with the OWL map within the tolerance limits, pdlang, libpd and hvcc mode, and
   `-fprecision=single` in pdlang and libpd mode, with and without `-fmath=host`; skipped without
   `PDLANG_OWLPROG_SRC`; `docs/DESIGN-inexact.md` section 4).
5. [Committed refs](#committed-refs): `-O0` emits of the three candidates vs `harness/testdata/pdlang_render*`.
6. SNR-cluster parity on `test-osc.pd`, ≥ 90 dB: native = `harness/harness.py --n 1 --candidate`
   (vs hvcc built with gcc 13.3); wasm = `harness/emcc_oracle.py --n 1 --candidate
   harness/wasm_candidate.sh` (vs hvcc's C built with emcc and run under wasmtime; this number
   gates, the native-hvcc number is printed beside it).
7. The quick corpus sweep: `harness/sweep.py --corpus harness/corpus.txt --quick --jobs J`
   (J = 8 when `nproc` ≥ 16, else 4); fails on any failing row.
8. `sweep-err`.
9. For each mode of `PDREF_GATE_MODES` (`libpd pdlang`): `pdcheck --compat <mode>`, the pdref gate,
   the plibpd gate and the fmpd gate (see [Compatibility modes](#compatibility-modes)).
10. `ctlvec-pdlang`, `cyclone`, `ctlexpr`, `sigexpr`, `sigexpr-pd`, `tests`,
    `tabsig-pd`, `tabsig-hv`, `vanobj-pd`, `blockunit-pd`, `extsig`, `externals-pd`, `extlib`, `midivec`, `paramvec`, `fm-gate`,
    `plib-gate`, `forms-gate`, `vanilla-inv`, `hvcc-scope` (below).

### Legs vs hvcc

- **ctlvec-pdlang**: pdlang's print traces (`render-emit-ctx[-wasm|-arm]` + `harness/pdlang_print_shim.c`)
  of the hvcc control tests pdlang supports (`control_vectors.PDLANG_SUPPORTED`) and of the probes
  listed in `ci/run.sh` (each with a `<stem>.golden.txt`), line-exact vs the golden and vs hvcc
  HV_SIMD_NONE built with gcc (`hvN`) and with emcc under wasmtime (`hvE`): columns `hvN=G`,
  `hvE=G`, `natG`, `natH`, `wasmG`, `wasmE`, `wasmH`, plus a thumbv7em link. Negative rows
  (`--probe-fail`, a deliberately wrong golden) must differ on native and wasm (`EXPECTED-FAIL ok`).
- **cyclone**, **ctlexpr**, **sigexpr**: the same contract on hvcc's `test_signal_cyclone.py`,
  `test_control_expr.py` and `test_signal_expr.py` vectors (`control_vectors.py --suite ...`; the
  supported and left-out lists are in `harness/control_vectors.py`) plus probe lists.
- **midivec**: hvcc's `tests/test_midi.py` events (and the `test_midi_out` side through
  `pdlang_host_send`) into hvcc and pdlang, line-exact; `test_midiin` is oracle-blocked and runs
  only with `--all`.
- **paramvec**: `@hv_param` / `@hv_event` / `@raw` / `@owl` receives and sends vs hvcc driven by the
  same host sends, the parameter descriptor vs hvcc's metadata (`descN` / `descW` / `descD`), and
  `--probe-audio` rows (`aN` / `aW` = SNR cluster vs hvcc native / emcc).
- **tabsig-hv**: hvcc-mode `tabread~` / `tabread4~` / `tabwrite~` / `tabosc4~` vs hvcc through `sweep.py` on
  `harness/rows-tabsig-hv.txt`; fails on a sweep failure, fewer than 44 rows, or any
  `natM` / `natC` / `wasmM` / `wasmC` score below 90 dB.
- **fm-gate**: FascinationMachine I-V, each with its committed parameter events, must stay
  `PARITY MATCH` (native + wasm vs hvcc native + emcc, trace + descriptor, ARM link).
- **plib-gate**: every patch of `harness/plib/gate-patches.txt` keeps its `MATCH` / `MATCH-SILENT`
  verdict; a newly matching patch is reported (`--gate-all`), never a failure.
- **forms-gate**: `harness/forms/gate.py` runs every passing row of the per-object form inventory.
- **hvcc-scope**: `harness/hvcc_scope.py --check`: one probe per object / abstraction of mainline
  hvcc's `docs/reference/objects/supported.md`, hvcc's verdict and `pdlang -fcompat=hvcc -c` vs
  `harness/hvcc-scope.tsv` (`docs/HVCC-SCOPE.md`; re-measure with `--build`).

### Legs vs libpd (both pd modes)

- **pdref gate**: `harness/pdref.py --pdlang-arg=-fcompat=<mode>` (the corpus's 250 renders vs libpd),
  then `harness/pdref_baseline.py` against `harness/baselines/pdref-pd.json` and the held baseline
  `harness/baselines/pdref-held-<mode>.json` (in libpd mode an `inf` row there must stay `inf`),
  with `harness/baselines/deviations-<mode>.txt` when it exists. Fails on a baseline row ≥ 90 dB
  now below it and not listed, a missing row, or a runner error. No tolerance: run-to-run spread is
  0 dB (`harness/baselines/README.md`). `--list-still-low` prints every channel of the still-low rows.
- **plibpd gate**: `harness/plibpd.py` renders the patches of `harness/plib/gate-patches.txt` in
  libpd (`harness/pd_io_driver.c`) and pdlang (`render-emit-ctx` + `harness/pdlang_param_shim.c`),
  both driven with plib's events and audio input, vs `harness/baselines/plibpd-<mode>.json`
  (and `plibpd-deviations-<mode>.txt`). Fails when a passing row (silent on both sides, or ≥ 90 dB)
  no longer passes and is not listed, a line-exact trace stops being line-exact, a row becomes an
  error, a row is missing, or the runner errors (rc 2, e.g. no OWL library). Improvements are reported.
- **fmpd gate**: `harness/fmpd.py` renders FascinationMachine I-V for 1 s and II for 4 s in libpd
  and pdlang vs `harness/baselines/fmpd-<mode>.json` (and `fmpd-deviations-<mode>.txt`). Fails on an
  unlisted row more than 0.1 dB below its baseline (a row that stays ≥ 90 dB is held) or below
  90 dB, a listed row below 80 dB, an error, a missing row or a row not in the baseline.
- **sigexpr-pd**: `expr~` through
  `harness/plibpd.py --trace-list harness/baselines/sigexpr-pd-<mode>.txt` (hvcc's
  `signal_expr` patches and probes). A trace-list row is `<row> exact`
  (must stay line-exact), `<row> value <cause>` (must stay ≥ 90 dB by plibpd's by-value compare:
  same lines, labels and non-numeric atoms, each number scored as 20·log10(|ref| / |pdlang − ref|),
  NaN == NaN, Pd's console posts not compared) or `<row> differs|refused <cause>` (not gated beyond
  error / refusal); an unlisted or missing row fails. Audio: each
  row is held to `harness/baselines/sigexpr-pd-audio-<mode>.txt` (`<row> silent|inf|<dB> [cause]`: `silent` and
  `inf` stay so; a `<dB>` row may not fall below 90 dB if it was ≥ 90, else below `<dB>` − 0.1;
  `SIGEXPR_PD_AUDIO` replaces the list for testing). The leg taps every
  top-level `expr~` outlet into a `dac~` first (`harness/testdata/exprleg-cycle145/tap.py`), since
  its patches only print. Control `expr` vs libpd, once the `ctlexpr-pd` leg, moved to `tests`.
- **tests**: the compliance test suite, `make -C tests validate check` (`tests/README.md`). Its rows
  (`tests/cases/*.mk`) hold `fexpr~` and control `expr` in libpd and pdlang mode (`cases/fexpr.mk`,
  `cases/ctlexpr.mk`: audio bit-identical to libpd, print traces identical with a NaN equal to any NaN,
  three rows' Pd console posts listed in `tests/deviations.tsv`), with
  `adc~` fed the same deterministic input on both sides (`tests/input.h`).
- **tabsig-pd**: the table signal objects (`tabread~`, `tabread4~`, `tabwrite~`, `tabosc4~`,
  `tabplay~`) on the probe dirs listed in `ci/run.sh`, each with a minimum row count: every row
  audible and `inf` dB vs libpd; the p150-p153 rows' traces line-exact too. hvcc mode lowers `tabplay~` as Pd's
  class (a vanilla row of `docs/DESIGN-compat.md`), so the p149 / p150 rows also run in hvcc mode, 12 of the 18
  (the six in `TABPLAY_HV_SKIP` are left out: none is a `tabplay~` cause): audible and at least 90 dB vs libpd, the
  five p150 traces line-exact.
- **vanobj-pd**: vanilla objects (`value`, `switch~`, the `array` subcommands, tables written at run
  time, `set` re-targeting, `bang~`, `vsnapshot~`, `print~` in the `p260` rows: its nine console lines
  per armed tick, line-exact with libpd's, and a table class inside a plain signal sub-patch in the `p286` rows:
  `tabwrite~`, `tabread~`, `tabread4~`, `tabreceive~`, the reader run before the writer; and in the `p287` rows a float into
  the main inlet of `clip~` and a `tabreceive~` over a table a `tabwrite~` writes; in the `p288` rows the receiver in a
  reblocked `block~` canvas or a plain sub-patch and the writer in a sub-patch, in the `p289` rows a table filled at
  load by `[loadbang] -> [const V( -> [s NAME]`, and in the `p290` rows a `tabwrite~` Pd runs before the readers of its
  table, a `block~` canvas with no `outlet~` and control boxes no source can fire; in the `p291` / `p292` rows `f` / `float` /
  `i` / `int` fed from `loadbang` that reach `sig~`, `osc~`, a `*~` right inlet or `line~` on the static loadbang schedule:
  bang, float, right inlet, creation argument, truncation, counters; in the `p297` / `p298` rows a float into `delread~`'s
  delay-time inlet from a loadbang message, a host receive or a `metro` chain, and Pd's delay rule: delay 0 in both sort
  orders, a negative delay, one past the line, the half-sample rounding, a reader in an abstraction, two readers of a line) on the probe dirs listed in `ci/run.sh` (`VANOBJ_PD_PROBES`), at least 8
  rows per prefix (the prefixes are every leading `p<digits>` of the probe files, so a new probe dir
  needs no list edit): every row audible, `inf` dB vs libpd and line-exact.
- **blockunit-pd**: the block units `fft~`, `ifft~`, `rfft~`, `rifft~` and `framp~` (`crates/pdlang-codegen/src/lower/unit.rs`) and
  the reblocked canvases `block~ N [overlap]` (`lower/unit/region.rs`, prefix `p280`) and the transforms over their block
  length (prefix `p283`), `sqrt~`, `clip~`, `framp~` and `tabreceive~` inside them (prefix `p284`), and `expr~` and
  `tabsend~` with its `tabreceive~` readers of the same canvas (prefix `p285`) on
  `harness/testdata/blockunit-cycle243/probes`, `harness/testdata/blockunit-cycle277/probes`,
  `harness/testdata/blockunit-cycle278/probes`, `harness/testdata/blockunit-cycle279/probes` and
  `harness/testdata/blockunit-cycle280/probes` (`BLOCKUNIT_PD_PROBES`), at least 8 rows per prefix, in
  libpd and pdlang mode. Every row audible, line-exact in its print trace, at least 120 dB vs libpd
  (`BLOCKUNIT_PD_BAR`) and not below the dB `harness/baselines/blockunit-pd-<mode>.txt` holds for it
  (`inf` held: inf). `vanobj-pd`'s inf bar does not fit: pdlang mode's kernel is binary32 (the
  deviation `fft-float`, `docs/DESIGN-compat.md`) and libpd mode's binary64 kernel is not Ooura's own,
  so a few results that cancel to near zero round to a neighbouring binary32; and `framp~`'s amplitude outlet
  takes libpd.a's vectorised `rsqrtps` square root (one binary32 ulp off the IEEE one the unit emits). A row above its held dB is
  reported as `improved`; raise the list by hand, never to hide a fall. `BLOCKUNIT_PD_BASELINES`
  replaces the lists' directory, for testing the check (pass it inside the container:
  `ci/container.sh run env BLOCKUNIT_PD_BASELINES=<dir> bash ci/run.sh blockunit-pd`).
- **extsig**: the C externals the compiler embeds (Pd's extra/ classes, `harness/ext_descgen.py` `MANIFEST` by kind;
  `crates/pdlang-codegen/src/lower/unit/ext.rs`) on `harness/testdata/externals-signal` (`EXTSIG_PROBES`, the `p249_*.pd` files for `lrshift~`, the `p250_*.pd` files
  for `bob~`, and the `_zz` patches that between them hold every lowered class: `p249_zz_core_units.pd` the two units and `p250_zzz_core_control.pd` `choice` (compiled and linked with no signal reference, so only its dry channel is audible); an externals library's probes are `cyclone-ext`'s; each `_zz` patch must stay within the shim's 32 instances, 32 classes and 64 inlets / outlets (the check refuses one that does not), and `harness/ext_signal_check.py --self-test` (run first) checks that leaving a `_zz` patch out makes the check name the classes it alone holds, at least 8 per prefix), in libpd and pdlang mode.
  `harness/ext_signal_check.py` compiles each probe, links the object with `harness/pdlang_param_shim.c`,
  `externals/shim/pdshim.c` and the external's own C, and compares its render with the shim-hosted run of the same C
  (`harness/ext_descgen_driver.c`) on the input pdlang renders for the probe with the external replaced by `*~ 1`. Every row
  audible and at least 120 dB (`EXTSIG_BAR`); every row is expected at inf. The reference is the shim-hosted C, not
  libpd (`lrshift~` with a shift of 64 or more in magnitude is silent by its own definition: such a row is audible
  through its dry channel). It needs no baseline file: a row below inf dB is a defect.
- **The descriptors of extsig, externals-pd and extlib.** The compiler embeds only Pd's `extra/` descriptors (`bob~`,
  `choice`, `lrshift~`), which `externals/descriptors/` holds; every compile of the three legs passes
  `--ext-path=externals/descriptors` (`EXT_CORE_DESCRIPTORS` in `ci/run.sh` replaces the directory), the copies of the
  built-in ones there leaving those classes built in (`docs/DESIGN-externals.md` 2.10). The `extpath` sub-leg reads its own directory instead.
- **externals-pd**: the same C externals as `extsig` against libpd running the real external, in libpd and pdlang mode, on
  `harness/testdata/externals-pd/probes` (`EXTERNALS_PD_PROBES`; one folder per row, `<row>/<row>.pd` and an optional
  `<row>.events.txt`; `gen_probes.py` beside it writes them), at least 8 rows per prefix: `p251` is `lrshift~` (shifts 0,
  1, 16, 63, 64, 100, -5, -64, no argument, a chain of two, a host message and a `[pd sub]` sub-patch); `p252` is `bob~`
  (13 rows: cutoff / resonance floats from `[loadbang]`, a resonance of 3.9, cutoff 0 and 100000 at resonance 0, a swept
  cutoff and a swept resonance, two in series, after `lrshift~ 5`, no inlet connected, signals into all three inlets, a
  host message, a `[pd sub]` sub-patch and an extra creation argument); `p259` is
  `choice` (15 rows, a control-only class the image's libpd carries, so no setup is linked in: the queue calls its methods and
  its outlet runs the downstream at once. Each row's wet channel is `osc~ 330` times a `sig~` of the last index plus 1.5 times
  0.25: three `add`s (one short list) then lists, no template, `clear`, `print` (its posts are lines in the trace, line-exact),
  `choice 1` and the same list repeated, two boxes, a bang and floats, a `[metro]` counter through `[pack]` and through a
  message box, the outlet into two `[print]`s in both orders and with a `[del]` chain between them in both orders, and host
  floats into the inlet; the heap cap has no row, libpd has none: `harness/testdata/externals-pd/heapcap`). The rows of an
  externals library (cyclone's: the pdlang-cyclone repo's `tests/pd`) are `cyclone-ext`'s.
  The pdlang side's C of a class `libpd.a` also
  defines is built with the flags `libpd.a` was built with (`-O3 -ffast-math`): `bob~` is a double-precision solver, and
  an IEEE build of the same source differs from the fast-math one in the last bits, 160 to 186 dB on most rows and 11.8 dB
  with the cutoff at 100000 (a step past the stability of its Runge-Kutta). The C of a class `libpd.a` lacks is built with
  the same flags on both sides (`EXT_LINKED_FLAGS` in `harness/plibpd.py`, IEEE `-O2`: a fast-math build folds `atodb~`'s
  NaN into -999, and the leg is to exercise the NaN). The same checker as
  `blockunit-pd` (`pd_leg_check` in `ci/run.sh`): every row audible, line-exact in its print trace, at least 90 dB vs libpd
  (`EXTERNALS_PD_BAR`) and not below the dB `harness/baselines/externals-pd-<mode>.txt` holds for it (`inf` held: inf).
  The expected result is inf, since the compiled unit calls the external's own C; a row below inf dB is a defect or a
  deviation row in `docs/DESIGN-compat.md`. `harness/plibpd.py` links the pdlang side with `externals/shim/pdshim.c` and the
  C of each `<class>_setup` the object imports. `lrshift~`, `bob~` and `choice` exist in the image's libpd, so the leg links
  no setup into the driver. The environment variable `PDLANG_EXT_SETUPS` (`<setup>=<source.c>` items, a relative source
  relative to the repo root) links a class libpd lacks into `pd_io_driver` and calls its setup after `libpd_init()`, with
  the driver's console hook dropping what those calls post (pdlang runs no setup, and a post made by object creation, a
  method or the DSP is kept); `PDLANG_KEEP_SETUP_POSTS=1` in the driver's environment keeps them, to see what the window
  drops. `cyclone-ext` sets it from its repo's manifest; a value exported for `externals-pd` is used for that leg's call
  only. `EXTERNALS_PD_BASELINES`
  replaces the lists' directory and `EXTERNALS_PD_PROBES` the probe dirs, for testing the check (pass them inside the container:
  `ci/container.sh run env EXTERNALS_PD_BASELINES=<dir> bash ci/run.sh externals-pd`). A row below the dB its list holds,
  an unlisted row and a row that is silent each fail with `FELL`, `UNLISTED` and `NOT AUDIBLE OR IN ERROR`. Every row of the
  real lists is inf, so a held dB above the measurement needs a finite row: in the scratch copy of a probe put a Pd kernel
  that differs from libpd's in the last bits ahead of the external (`phasor~ 440` -> `*~ 3` -> `exp~` -> `delta~` measures
  130.18 dB in libpd mode) and hold more than that (140); a silent row is a probe whose every signal is multiplied by `*~ 0`.
  Its sub-leg **extpath** (run after the rows above, by `externals-pd` and so by `full`): a class with no built-in
  descriptor, compiled from a descriptor loaded with `--ext-path` (docs/DESIGN-externals.md 2.10). The 12 `p301` rows of
  `harness/testdata/extpath-cycle287/probes` (`EXTPATH_PROBES`; written by its `gen_probes.py`) use Pd's `loop~`; every
  compile gets `--ext-path=harness/testdata/extpath-cycle287/descriptors` (`EXTPATH_DESCRIPTORS`, through plibpd.py's
  `--pdlang-arg`), plibpd.py links the real `externals/src/pd/loop~.c` (built with `-DPD`), and the image's libpd defines
  `loop~` itself, so no setup is linked into the driver. The same check as above, against the lists
  `harness/testdata/extpath-cycle287/extpath-<mode>.txt` (`EXTPATH_BASELINES` replaces their directory); every row is inf.
  It prints `extpath: PASS (...)`.
- **extlib**: `externals/build.sh` for `native`, `wasm32` and `arm` (the shim and every built-in class, `build.sh classes`
  checked against the descriptors of `externals/descriptors/`; the build exits 1 and names a class that does not compile for
  the target). The leg then checks four things of the library itself: `harness/test_pdshim_fmt.c` (compiled with the host `gcc`;
  it includes `pdshim.c` under `-DPDSHIM_NO_STDIO`, so the formatter the arm library posts with is compared with `vsnprintf`
  on the formats of the shim and the classes, integers, strings and doubles, and `pdlang_ext_set_heap` past the pool must post
  once and be counted by `pdlang_ext_failed`); `arm-none-eabi-nm -u` over the arm `libpdlang_ext.a` must name none of `vsnprintf`,
  `snprintf`, `printf`, `puts`, `putchar`, `malloc`, `free`, `_write`, `_read`, `_close`, `_lseek`, `_sbrk`, `fopen` (the
  link's `--specs=nosys.specs` stubs a missing syscall, so a link proves nothing here; the leg also prints the library's
  other undefined names); `nm -S` gives the shim's state `S` in the arm `pdshim.o` below 100,000 bytes; and
  `harness/ext_pool_check.sh` measures the use of the lowered classes in one native shim and checks it against the `-D` values
  of the arm case of `externals/build.sh` (object pool = the largest class struct x the 32 instances of a patch, symbols and
  their characters, named methods of one class, signals and chain words of one instance), printing the table
  `pool | measured | arm value | headroom` and failing with a line that names a pool past its value; `--self-test` (also run
  by the leg) lowers each value to one below the use and doctors a class size to 900, and must fail naming the pool. The same
  script measures an externals library kept outside the tree with `--classes FILE --src DIR [--inc DIR]... --desc-dir DIR`
  (the options `externals/build.sh --classes` takes; its arm build links beside the arm shim, so the pools are the same `-D`
  values), and `--known FILE` lets a library record a pool its classes are known to outgrow (`<pool label>|<measured>|<why>`:
  at or below that use a `KNOWN:` line, above it a failure); cyclone-ext runs it on the cyclone repo. The arm shim is
  compiled with `-Werror` (`build.sh arm`), which makes GCC's `va_arg` type-promotion warning a build failure. Then each patch of `harness/testdata/extlib-cycle258` (`EXTLIB_PROBES`; at least 4: `lrshift~`
  driven from `phasor~` / `noise~` / `sig~`, and a `choice` patch whose heap fills) is compiled with `-fcompat=pdlang`, linked
  with the library and rendered natively (`harness/pdlang_ctx_shim.c`) and on wasm32 under wasmtime
  (`harness/pdlang_ctx_shim_wasm.c`, built with `-DBS=512 -DNBLK=94 -DPDLANG_PRINT_HOOK`: a ctx with externals runs blocks of a
  multiple of 64 frames, which the shim's default 480 is not). The two renders must be equal bit for bit with both channels
  audible and the same print lines; the `choice` patch must post on wasm32, which proves the shim's `longjmp` exit runs
  there (`docs/TOOLCHAIN.md`: the wasm32 flags). The native patch is built with `-march=x86-64`, because a fused multiply-add
  on the host CPU would round the patch's own code differently from wasm32. An `lrshift~` patch is compiled for thumbv7em with
  `-fmath=host -fprecision=single` and linked with `arm-none-eabi-gcc` (not run: D16), and the header written for it must
  name `libpdlang_ext.a` and compile as C.
- **cyclone-ext** (not a leg of `full`): the cyclone externals library kept in its own repo, `pdlang-cyclone`
  (`docs/DESIGN-externals.md` 2.10). `ci/container.sh` mounts `PDLANG_CYCLONE_SRC` read-only at `C_CYCLONE`; without it the leg
  fails with `cyclone-ext: the cyclone externals repo is not mounted: set PDLANG_CYCLONE_SRC ...`. The git tree of the mount's
  files, computed in a scratch git dir (an uncommitted change counts; a linked worktree's `.git` lies outside the mount), must
  be the one `ci/cyclone.pin` names, else it fails naming both trees; a change to the repo moves the pin. Then: `make -C <repo>
  check PDLANG=<this tree> O=<scratch>` (the repo's provenance, its descriptors regenerated by `harness/ext_descgen.py
  --manifest` and equal byte for byte to its `descriptors/`, its classes created in libpd with their descriptors' lets, its
  library for native, wasm32 and arm through `externals/build.sh --classes`); `harness/ext_signal_check.py --manifest` on its
  `tests/signal` probes (the self-test, then each probe audible and >= 120 dB vs the shim-hosted external); `pd_leg_run` on its
  `tests/pd` rows (leg name `ext-pd`: >= 90 dB vs libpd running the real external, a line-exact trace, not below the dB of its
  `tests/baselines/ext-pd-<mode>.txt`, at least 8 rows per prefix), the oracle driver linking the setups of the classes the
  rows create (`PDLANG_EXT_SETUPS`, from the repo's manifest) and both sides compiling the repo's C (`PDLANG_EXT_SRC`,
  `PDLANG_EXT_INC`: `harness/plibpd.py`); every compile of both checks reads `--ext-path=<repo>/descriptors`. Last, each
  patch of the repo's `tests/lib` (`avg~` from `phasor~` and `noise~`) compiled with `--ext-path=<repo>/descriptors`, linked
  with the repo's `libpdlang_cyclone.a` and `externals/build.sh <target> <dir> --shim-only`'s `libpdlang_shim.a`, must render
  natively and on wasm32 under wasmtime the same bits, both channels audible, with the same print lines (extlib's check);
  the `avg~` patch compiled without `--ext-path` must be refused as `unknown object class 'avg~'` (the compiler embeds no
  cyclone class), and with it, for thumbv7em with the OWL flags, must link with the repo's arm library and the arm shim,
  its `-emit-header` naming `avg~` as loaded from `--ext-path`. The repo's `make check` also runs its census
  (`census/ext_census.py`, `docs/EXTERNALS.md` there) and its classes through the shim (`census/test_classes.py`).
- **vanilla-inv**: `harness/forms/vanilla.py --check` creates every box of
  `harness/forms/vanilla-0.56-5.tsv` in libpd and compiles a probe of it with pdlang in hvcc, libpd and
  pdlang mode; fails when the row set, a Pd cell or a per-mode result differs from the tsv, when
  `docs/FORMS.md`'s "Vanilla Pd 0.56-5 objects" section is stale, or when an excluded or deferred row of
  `docs/VANILLA-SCOPE.md` is not refused in every mode. Re-measure after a change that moves a row:
  `ci/container.sh run sh harness/testdata/vanilla-cycle144/build.sh <pure-data f009fd8d source>`.

## Compatibility modes

pdlang's default is `-fcompat=pdlang`. Every leg that compares pdlang with hvcc (the emit / link
candidates, parity, sweep, sweep-err, ctlvec-pdlang, cyclone, ctlexpr, sigexpr, tabsig-hv, midivec,
paramvec, fm, plib, forms, hvcc-scope) passes `-fcompat=hvcc` explicitly. The legs against libpd pass
`-fcompat=<mode>` for each mode they cover: pdcheck and the pdref / plibpd / fmpd gates for each mode
of `PDREF_GATE_MODES` (one list in `ci/run.sh`; adding a mode is one word there), the other libpd
legs for `libpd` and `pdlang`. The `example` leg compiles with the default, as a user would.

## Sweep

`harness/sweep.py` reads a corpus (`harness/corpus.txt`): one patch per line (`#` comments,
`<path> as <name>`, `<orig> => <variant>` negative controls, a trailing `@geom SR:BS:BLOCKS ...`) and
the `@anchors` directive (the `const TEST_*_PD` strings of `crates/pdlang-codegen/src/lower.rs` and
`crates/pdlang-front/src/pdparse.rs`). A missing or unsupported entry is a failing row, never
skipped. Per row: the native hvcc reference (`--n`, default 1) and the emcc hvcc reference
(`--emcc-n`, default 1), seed-pinned for `noise~`; native / wasm / ARM × mul / ctx candidates; SNR and
differing samples vs both oracles, fma count == hvcc's `__hv_fma_f` per target, no helper calls, no
fast-math, ARM hard-float link with no `.f64`. Other options: `--patches <files|dirs>`, `--select
<regex>`, `--no-emcc`, `--quick`, `--geom SR:BS:BLOCKS` (repeatable, default `48000:480:100`; a
non-default row is named `<name>@sr/bs/blocks`), `--ctx-partition LIST` (native ctx candidate only),
`--compare-bin <old pdlang>` (`.ll` + `.o` byte-identity of all 6 `render-emit-*` commands, old vs
`--bin`).

### Expected failures (`expect=fail`)

A corpus line ending in `expect=fail` (last token, after any `@geom`), or a row named with
`--expect-fail NAME[,NAME...]`, must fail. Once any row is so marked, the exit is 0 iff every
expected-fail row fails **on the SNR bar** (a row failing only on MISSING / EMIT_ERR / ORACLE_ERR /
GEOMETRY / link / run does not count) and every other row passes; each row prints `EXPECTED-FAIL ok`,
`CONTROL pass ok` or `UNEXPECTED ...`. An `--expect-fail` name that matches no row exits 2.

### Expected hard errors (`expect=error`)

A line ending in `expect=error` or `expect=error:/REGEX/` (REGEX runs to the last `/`, may contain
spaces, not `#`) has no oracle, no render and no `@geom` (a `@geom` or `=>` on it is a failing row).
It passes iff every `render-emit-{mul,ctx}{,-wasm,-arm}` exits rc 15 with a non-empty stderr
diagnostic matching REGEX (`re.search`); rc 0, another rc or a non-matching diagnostic fails it.
With `--compare-bin` both binaries must refuse with rc 15 and the same diagnostic. When a change
lifts a refusal on purpose, move its row out of `harness/corpus-errors.txt` (into `corpus.txt` if
it is now supported).

### Mono hvcc renders

pdlang's shims always write two channels per block; hvcc writes one buffer per `dac~` channel, so a
`dac~ 1` patch renders one channel in hvcc (read off the native hvcc render's length). For such a
row pdlang's left channel is scored against hvcc's channel and its right channel must be all +0.0
bits; any other value (`-0.0` included) is counted (`<mode>_xnz` in `rows.json`), added to the wasm
differing counts, and fails the row. These rows are listed in a `# mono rows` block.

### Inexact rows (report only)

The bar is the SNR (≥ 90 dB, C1), so a row can pass with differing samples. After the table
sweep.py prints a `# inexact rows` block: every passing row with a non-zero pdlang-vs-hvcc
differing count (`natM.dN` / `natC.dN`, `wasmM` / `wasmC` `dE` / `dN`, the mono `xnz` counts), with
its SNRs; the `# rows=` line carries `inexact=N`. It never changes a row's status or an exit code.

### ARM `vfma` check

The `.ll` pdlang writes is pre-codegen IR, and the ARM backend folds an `llvm.fma.f32` whose three
operands are all literal constants. So the check is `vfma.f32` count == IR fma count − all-constant
IR fmas (`sweep.arm_fma_check`): every fma with an SSA operand must still give a `vfma.f32`, and an
extra `vfma` fails too.

## wasm oracle

`harness/emcc_oracle.py` runs emcc directly inside the image (`PDLANG_CONTAINER=1` and `$EMCC`:
mode `direct`; the image's emcc cache is writable by any uid) and through `docker run
owlprogram:develop` on the host (mode `docker`). `EMCC_MODE=direct|docker` forces one. Both give
byte-identical hvcc renders.

## Committed refs

Gated (hard `cmp`, deterministic): `pdlang_render.ll`, `pdlang_render_wasm.ll`,
`pdlang_render_wasm.o`, `pdlang_render_arm.ll`, `pdlang_render_arm.o` in `harness/testdata/`,
compared with `-O0` emits (the refs pin the lowering's IR, not the mid-end's). Reported, not gated:
`pdlang_render.o` (emitted for the host CPU, so machine-specific) and the linked
`pdlang_render.wasm` (its name section embeds the output file name, and it carries the wasi-sdk
sysroot's libc debug sections).

## Related tools

- `ci/container.sh run bash harness/irdiff_mode.sh <mode> <base pdlang> <branch pdlang> [out] [--sel REGEX | --all]`:
  is a branch's IR in one `-fcompat` mode identical to a base build's, on the rows holding a selected
  object (default the queue objects; a name matches after an optional library prefix, so `--sel popmenu`
  selects `else/popmenu`)? Each `DIFF` line ends `tag=own|abs|none` (the row's own file
  holds the object / only an abstraction it uses / neither). A comparison whose stderr differs only in
  the class lists of a `... is driven by `<class>`, expected <list> (<list> scope)` refusal (they grow
  with each newly lowered class) counts as identical, and the summary's `same-errlist=N` says how many.
  IR text that differs byte-wise but is equal once each function's local value names are renumbered in
  order of first appearance (arguments, globals and named types keep theirs) counts as identical too,
  `same-names=N`: one binary names LLVM's new values (`%bc107`) differently from run to run; any other IR
  change is a `DIFF`. The render kinds pass `--host-receive-all`, except on a row whose folder holds
  `<stem>.default-receive` (the marker `harness/plibpd.py` honours): it is rendered under the default
  receive rule on both sides. `harness/test_irdiff_mode.sh` (fake pdlang binaries, `quick`) checks these
  and the prefix match. Exit 0 identical, 1 some row differs,
  2 outside the image or a binary that does not run. `--base-tree DIR` (one-mode form; DIR a worktree of the
  base commit) labels the rows DIR lacks `tag=new` and prints `base-tree DIR: new-rows=<n> differing-new=<k>
  differing-outside-new=<m>` after the summary; it exits 0 iff m=0, so a task that adds probes states its
  result as `differing-outside-new=0`. `--allow-lift` (with `--base-tree`, never hvcc mode) counts two
  kinds of comparison on a row the base tree has apart from m: `tag=lifted`, the base refused it and the
  branch compiles it, and `tag=moved`, both refuse it with the same non-zero exit code and the same IR but
  another stderr (lowering the first refused box moves the refusal to the next one); a moved `DIFF` line is
  followed by each side's first `error:` line, and the base-tree line reads `... differing-new=<k>
  lifted=<l> moved=<j> differing-outside-new=<m>`. Both are changed output to be read, never skipped; a
  refusal whose exit code changed stays in m, and without the flag both are ordinary `DIFF`s.
  `bash harness/irdiff_mode.sh --tag [--sel REGEX
  | --all] PATCH...` prints only the tags (any host, no pdlang). `--modes A,B` compares two mode specs
  (`mode[+flag...]`) on one pdlang: a flag is `-f<flag>` (`hvcc+fast-math`), the inexact flags keep their
  name with the `f` optional (`pdlang+fmath=host` and `pdlang+math=host` are `-fmath=host`), as
  `harness/inexact/leg.py` reads a spec; `--spec-flags SPEC...` prints a spec's flags (any host). See the
  script's header.
- `python3 harness/mkprobe.py SPEC [-o OUT.pd]`: a probe `.pd` from a spec of labelled boxes and
  `LABEL:OUT -> LABEL:IN` connections, so no `#X connect` index is written by hand (an `#A` line below a box
  writes its data record, e.g. a `text define -k`'s contents or an `array` box's table, filled at load); it refuses an unknown label or a port past a
  known class's outlets / inlets. Format: `--help` and `harness/README.md`; `harness/test_mkprobe.py`
  (`quick`) checks it.
- `plib_report.py --show-diff` appends the differing descriptor and trace lines of each `descN` / `natH` DIFF row.
- `ci/container.sh run sh harness/check_march_cpus.sh`: is `pdlang_codegen::X86_64_CPUS` (the `-march`
  list) the note the image's clang prints for an unknown x86_64 CPU? Prints each missing / extra name and
  exits 1 on any (2 outside the image, or when clang's version is not `llvm-config`'s); run it on an LLVM
  bump. `--self-test` (`quick`) also plants a missing and an extra name in a copy and expects both reported.
- `python3 harness/inexact/tolerance.py REF.f32 CAND.f32 [--geom SR:BS:NBLK] [--limits FILE --kernel NAME...]`:
  two renders of one patch (pdref's `pd.f32` / `pdlang.f32` format) compared by tolerance, for the inexact build
  flags (`docs/DESIGN-inexact.md`): per channel SER, max absolute / relative error, pitch error in cents, phase,
  lag, spectrum and the magnitude-spectrum SER per window (phase-free: it holds over an oscillator's phase
  drift); with `--limits` (`harness/inexact/limits.tsv`) a verdict, exit 1 on FAIL, 2 on bad input.
  Any host; `harness/test_inexact.py` (`quick`) checks it.
- `PDLANG_OWLPROG_SRC=<OwlProgram> ci/container.sh run sh harness/inexact/build_owl_hostmath.sh OUT`: the
  `-fmath=host` imports mapped to OwlProgram's kernels (`OUT/libowl_hostmath.a`, native), a call of each
  (`OUT/hostmath_check`) and the kernel accuracy table (`OUT/kernel_err`, TSV on stdout). Exit 1 when the
  checkout is not mounted.
