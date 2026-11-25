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
`SIGEXPR_PD_AUDIO`, `CTLEXPR_PD_AUDIO`. `ci/run.sh` appends every harness process's hvcc reference-store events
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
| `quick` | Tool versions; `cargo fmt --all --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test` (all workspace crates); the pdtree corpus driver (`cargo test -p pdlang-front --lib -- --ignored pdtree_corpus`); the layering guard `harness/check_layers.py` (`docs/ARCHITECTURE.md`); the harness self-tests (`harness/test_*.py`, `harness/test_mkprobe.py` and `harness/test_inexact.py` among them, `harness/test_irdiff_mode.sh`: its stderr compare, library-prefix selector and mode-spec flags, and `harness/check_march_cpus.sh --self-test`: the `-march` CPU list vs the image clang's note) and `ci/logsum.py --self-test`. | yes | ~1 min |
| `full` | `quick`, then the legs listed in [The `full` tier](#the-full-tier). | yes | ~11 min |
| `sweep [sweep.py args]` | `harness/sweep.py --corpus harness/corpus.txt` at full strength (see [Sweep](#sweep)); `full` runs the `--quick` form. Extra args are added (`--jobs 4` unless you pass `--jobs`). Writes `table.txt`, `rows.json`, `judge_rows.txt` under `$SCRATCH_DIR/pdlang_sweep/`. | yes | minutes |
| `sweep-neg [sweep.py args]` | `sweep.py --quick` on the negative corpus `harness/corpus-negative.txt` in [expectation mode](#expected-failures-expectfail): exactly the `expect=fail` rows must fail the SNR bar and every identity control must pass. Never add these rows to `corpus.txt`. | yes | minutes |
| `sweep-err [sweep.py args]` | The [expected-error](#expected-hard-errors-expecterror) corpus `harness/corpus-errors.txt`: every refused shape must still be refused. Leg of `full`. | yes | seconds |
| `pdcheck [pdcheck.py args]` | `harness/pdcheck.py`: every patch of the three corpora compiled with `-fcompat=libpd` (or `--compat MODE`; `both` adds hvcc mode) through the driver (`-c`), `render-emit-mul` and `render-emit-ctx`; fails on a crash (panic, signal, timeout, non-zero exit with no diagnostic) or a missing patch; a clean refusal passes. `--bin X` checks another binary. Leg of `full` per mode. | yes | ~5 s per mode |
| `pdref-gate [--baseline FILE]` | The gated pdref leg, per mode of `PDREF_GATE_MODES` (see [Compatibility modes](#compatibility-modes)). `--baseline` is for testing the gate only. | yes | 10-16 s per mode; ~3 min with a cold cargo build |
| `plibpd-gate [--baseline FILE]` | The driven OWL library leg, per mode. | yes | ~7 s per mode |
| `fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']` | The FascinationMachine vs libpd leg, per mode. The options are for testing the gate only. | yes | ~8 s per mode |
| `ctlvec-pdlang`, `cyclone`, `ctlexpr`, `sigexpr` `[control_vectors.py args]` | The control-vector legs (below). | yes | ~26 s (`cyclone`) |
| `ctlexpr-pd`, `sigexpr-pd`, `fexpr-pd` | The expr legs vs libpd. | yes | |
| `tabsig-pd`, `tabsig-hv`, `vanobj-pd` | The table / vanilla-object legs. | yes | |
| `blockunit-pd` | The block-unit leg (`fft~`, `ifft~`, `rfft~`, `rifft~`, `framp~`) vs libpd, >= 120 dB and the held dB. | yes | ~5 s warm (debug build) |
| `extsig` | The signal-external leg (the `PD_LOWERED_EXTERNALS` classes through the shim) vs the shim-hosted run of the same C, >= 120 dB (expected inf). | yes | ~7 s warm (debug build) |
| `externals-pd` | `lrshift~` (`p251`), `bob~` (`p252`), `atodb~` / `dbtoa~` / `delta~` / `phasewrap~` / `trunc~` (`p254`), `maximum~` / `minimum~` / `rdiv~` / `rminus~` / `modulo~` / `Pow~` / `downsamp~` / `Clip~` / `thresh~` / `degrade~` (`p256`), `zerox~` (`p258`), `onepole~` / `lores~` / `reson~` / `phaseshift~` / `deltaclip~` / `round~` / `cross~` / `triangle~` (`p263`), `choice` (`p259`), `avg~` (`p260`), `peakamp~` (`p261`), `acos` / `asin` / `acosh` / `asinh` / `atanh` / `cosh` / `sinh` / `rdiv` / `rminus` (`p264`), `mean` / `accum` / `peak` / `trough` (`p265`), `poltocar` / `cartopol` / `split` and the right inlet of `rdiv` / `rminus` (`p266`), `maximum` / `minimum` (`p267`), `linedrive` (`p268`), `svf~` / `scale~` / `trapezoid~` (`p269`), `change~` / `overdrive~` / `mstosamps~` / `sampstoms~` (`p271`), `scale` (`p273`) vs libpd running the real external, >= 90 dB and the held dB (expected inf); then its `extpath` sub-leg, Pd's `loop~` (`p301`) compiled from a descriptor loaded with `--ext-path`, the same bars. | yes | ~100 s warm (debug build; 625 + 12 rows) |
| `extlib` | The C externals library (`externals/build.sh native\|wasm32\|arm <outdir>`: the shim and the 56 lowered classes): `harness/testdata/extlib-cycle258`'s `avg~` / `lrshift~` / `choice` patches render bit for bit equal natively and on wasm32 under wasmtime, an `avg~` patch links for thumbv7em, its `-emit-header` names the library; the arm library has no stdio / heap / syscall reference (`nm -u`), its shim state is below 100,000 B, the lowered classes fit the arm pools (`harness/ext_pool_check.sh`), and the shim's formatter equals `vsnprintf` (`harness/test_pdshim_fmt.c`). | yes | ~1 min warm (debug build) |
| `cyclone-ext` | The cyclone externals library, the repo `pdlang-cyclone` mounted from `PDLANG_CYCLONE_SRC` (not part of `quick` or `full`, which never read it): fails when the mount is missing (naming `PDLANG_CYCLONE_SRC`) or its files make another git tree than `ci/cyclone.pin` (naming both); then the repo's `make check`, its `tests/signal` probes through extsig's check and its `tests/pd` rows through externals-pd's (the same bars, its `tests/baselines`) in both pd modes with `--ext-path=<repo>/descriptors` and the repo's C, and extlib's `avg~` patch linked with the repo's library and the shim alone bit for bit as with `libpdlang_ext.a` (below). Run it as `PDLANG_CYCLONE_SRC="$(realpath ../pdlang-cyclone)" bash ci/gate.sh cyclone-ext`. | yes | not timed here |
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
10. `ctlvec-pdlang`, `cyclone`, `ctlexpr`, `sigexpr`, `ctlexpr-pd`, `sigexpr-pd`, `fexpr-pd`,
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
- **ctlexpr-pd**, **sigexpr-pd**, **fexpr-pd**: control `expr`, `expr~` and `fexpr~` through
  `harness/plibpd.py --trace-list harness/baselines/<leg>-<mode>.txt` (hvcc's `control_expr` /
  `signal_expr` patches and probes; `fexpr~` has probes only). A trace-list row is `<row> exact`
  (must stay line-exact), `<row> value <cause>` (must stay ≥ 90 dB by plibpd's by-value compare:
  same lines, labels and non-numeric atoms, each number scored as 20·log10(|ref| / |pdlang − ref|),
  NaN == NaN, Pd's console posts not compared) or `<row> differs|refused <cause>` (not gated beyond
  error / refusal); an unlisted or missing row fails. Audio: `ctlexpr-pd` and `sigexpr-pd` hold each
  row to `harness/baselines/<leg>-audio-<mode>.txt` (`<row> silent|inf|<dB> [cause]`: `silent` and
  `inf` stay so; a `<dB>` row may not fall below 90 dB if it was ≥ 90, else below `<dB>` − 0.1;
  `SIGEXPR_PD_AUDIO` / `CTLEXPR_PD_AUDIO` replace the list for testing). `sigexpr-pd` taps every
  top-level `expr~` outlet into a `dac~` first (`harness/testdata/exprleg-cycle145/tap.py`), since
  its patches only print. Every `fexpr-pd` row must be `inf` dB.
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
- **extsig**: the C externals the lowering builds as signal units (the classes of `PD_LOWERED_EXTERNALS`,
  `crates/pdlang-control/src/control/classes.rs`; `crates/pdlang-codegen/src/lower/unit/ext.rs`) on `harness/testdata/externals-signal` (`EXTSIG_PROBES`, the `p249_*.pd` files for `lrshift~`, the `p250_*.pd` files
  for `bob~`, the `p253_*.pd` files for `atodb~` `dbtoa~` `delta~` `phasewrap~` `trunc~` and the `p255_*.pd` files for `maximum~` `minimum~` `rdiv~` `rminus~` `modulo~` `Pow~` `downsamp~` `Clip~` `thresh~` `degrade~` (creation arguments that are an inlet's scalar), the `p257_*.pd` files for `zerox~` (its two signal outlets, each alone and both) and for a patch holding 18 of the lowered classes, and the `p262_*.pd` files for `onepole~` `lores~` `reson~` `phaseshift~` `deltaclip~` `round~` `cross~` `triangle~` (creation arguments, none, a signal or a float into the other inlets, a source that stops, `cross~` at each outlet, two or three in series, two refused methods), the `p270_*.pd` files for `svf~` (each of its four outlets) `scale~` `trapezoid~` (the same shapes, three in series), the `p272_*.pd` files for `change~` `overdrive~` `mstosamps~` `sampstoms~` (creation arguments, none, `overdrive~`'s drive as a signal and as a float, `noise~` `osc~` and `phasor~` sources, a source that stops, two in series) and for the `_zz` patches that between them hold every lowered class: `p262_zz_all29_classes.pd` (the file keeps its name) the 31 units and `choice`, `p272_zz_four_float_method_classes.pd` the other four (35 classes do not fit the shim's 32), and `p262_zzz_control_classes.pd` the 21 control classes (one box each, compiled and linked with no signal reference, so only its dry channel is audible); each `_zz` patch must stay within the shim's 32 instances, 32 classes and 64 inlets / outlets (the check refuses one that does not), and `harness/ext_signal_check.py --self-test` (run first) checks that leaving a `_zz` patch out makes the check name the classes it alone holds, at least 8 per prefix), in libpd and pdlang mode.
  `harness/ext_signal_check.py` compiles each probe, links the object with `harness/pdlang_param_shim.c`,
  `externals/shim/pdshim.c` and the external's own C, and compares its render with the shim-hosted run of the same C
  (`harness/ext_descgen_driver.c`) on the input pdlang renders for the probe with the external replaced by `*~ 1`. Every row
  audible and at least 120 dB (`EXTSIG_BAR`); every row is expected at inf. The reference is the shim-hosted C, not
  libpd (`lrshift~` with a shift of 64 or more in magnitude is silent by its own definition: such a row is audible
  through its dry channel). It needs no baseline file: a row below inf dB is a defect.
- **The descriptors of extsig, externals-pd and extlib.** The compiler embeds only Pd's `extra/` descriptors (`bob~`,
  `choice`, `lrshift~`); every compile of the three legs reads the cyclone ones with `--ext-path=externals/descriptors`
  (`EXT_CORE_DESCRIPTORS` in `ci/run.sh` replaces the directory), the copies of the three built-in ones there leaving those
  classes built in (`docs/DESIGN-externals.md` 2.10). The `extpath` sub-leg reads its own directory instead.
- **externals-pd**: the same C externals as `extsig` against libpd running the real external, in libpd and pdlang mode, on
  `harness/testdata/externals-pd/probes` (`EXTERNALS_PD_PROBES`; one folder per row, `<row>/<row>.pd` and an optional
  `<row>.events.txt`; `gen_probes.py` beside it writes them), at least 8 rows per prefix: `p251` is `lrshift~` (shifts 0,
  1, 16, 63, 64, 100, -5, -64, no argument, a chain of two, a host message and a `[pd sub]` sub-patch); `p252` is `bob~`
  (13 rows: cutoff / resonance floats from `[loadbang]`, a resonance of 3.9, cutoff 0 and 100000 at resonance 0, a swept
  cutoff and a swept resonance, two in series, after `lrshift~ 5`, no inlet connected, signals into all three inlets, a
  host message, a `[pd sub]` sub-patch and an extra creation argument); `p254` is the cyclone classes `atodb~`, `dbtoa~`,
  `delta~`, `phasewrap~` and `trunc~` (16 rows: `atodb~` of a positive `phasor~` and of an `osc~`, whose negative half is
  a NaN; `dbtoa~` of a `phasor~` over -60..60 dB and of a `[sig~]` constant, since the class takes no float in its inlet;
  `delta~` of a `phasor~`, `noise~` and an `osc~`; `phasewrap~` over +-7 with and without a creation argument and over
  +-1e6; `trunc~` of an `osc~` with and without an argument; the three in series, `trunc~` after `lrshift~ 5`, a host
  message and a `[pd sub]` sub-patch); `p256` is the cyclone classes `maximum~`, `minimum~`, `rdiv~`, `rminus~`, `modulo~`,
  `Pow~`, `downsamp~`, `Clip~`, `thresh~` and `degrade~` (47 rows: a creation argument is the first scalar of a signal
  inlet, so each class has its argument alone with the other inlets unconnected, no argument, a signal into the other
  inlets, a float from a `[loadbang]` message box into an inlet after an argument and the same from a host message
  mid-run, `noise~` sources, a divisor or modulus of 0, `Pow~` with a negative base, `downsamp~ 0` and `1000`, `degrade~`
  with 1 and 32 bits and a rate past 1, `Clip~` with reversed bounds, two classes in series, a unit after `lrshift~ 5`, a
  host message driving the source and a `[pd sub]` sub-patch; no row sends a float into a main inlet, where a class with no
  float method posts Pd's `no method for 'float'`, a difference in `docs/DESIGN-compat.md`); `p258` is the cyclone class
  `zerox~` (21 rows, one signal inlet and two signal outlets: outlet 0 is the number of sign changes in the block, on every
  sample of it, and outlet 1 is the creation argument's volume, 1 when it is absent or 0, on the sample of each sign
  change. An `osc~` and a `noise~` source with no argument, `0.5`, `-2` and `0`, outlet 1 alone on `dac~`'s right with the
  dry source on its left; outlet 0 alone; both outlets, outlet 0 on the left and outlet 1 on the right with no dry
  channel; a `phasor~` minus 0.5, whose first sample is below 0 and so a sign change; a `phasor~` that stays positive
  and a `[sig~ 0]`, which have none; after `delta~`, before `trunc~`, behind `lrshift~ 5`, a host message driving the
  source's frequency and a `[pd sub]` sub-patch with two `outlet~`; no row sends a float into the inlet, where Pd drops
  `no method for 'float'` and pdlang takes a constant signal, and none sends `set`, which the lowering refuses); `p259` is
  `choice` (15 rows, a control-only class the image's libpd carries, so no setup is linked in: the queue calls its methods and
  its outlet runs the downstream at once. Each row's wet channel is `osc~ 330` times a `sig~` of the last index plus 1.5 times
  0.25: three `add`s (one short list) then lists, no template, `clear`, `print` (its posts are lines in the trace, line-exact),
  `choice 1` and the same list repeated, two boxes, a bang and floats, a `[metro]` counter through `[pack]` and through a
  message box, the outlet into two `[print]`s in both orders and with a `[del]` chain between them in both orders, and host
  floats into the inlet; the heap cap has no row, libpd has none: `harness/testdata/externals-pd/heapcap`); `p260` is the
  cyclone class `avg~` (16 rows, a unit with no signal outlet and the target of a `bang`: the mean of `|x|` over the blocks
  since the last bang goes out of its float outlet into a `[print]` and a `[sig~]` on `dac~`'s right, beside the dry source.
  A `[loadbang]` -> `[del]` bang after some ticks on an `osc~` and a `phasor~`, a `[metro]` counter, a bang on a fresh
  instance and two bangs in one tick, a sawtooth that changes sign, a source stopped by a message, two boxes, the outlet
  into two `[print]`s in both orders and through `[t b]` -> `[del]` chains in both orders, beside `lrshift~`, beside
  `choice` and `lrshift~` in one patch, a host float turned into a bang by `[t b]`, and no signal into the inlet; no row
  sends a float into the signal inlet); `p261` is `peakamp~` (18 rows, the same and a clock: its `perform` sets the clock,
  whose callback sends the peak of `|x|` out of its float outlet at the next tick start, before that tick's signal. Waits 0
  (a `[metro]` bang), 10, 100, 1 (a clock every tick) and 7.3, a negative source, `ft1` from message boxes and from the host,
  a bang between two clock outputs, a source stopped by a message, two boxes, the outlet into two `[print]`s in both orders
  and through `[t b]` -> `[del]` chains in both orders, beside `avg~` and `choice`, and a host bang and a host `ft1` at a
  tick start where the clock is due: the host message runs first); `p263` is the cyclone audio classes `onepole~`, `lores~`,
  `reson~`, `phaseshift~`, `deltaclip~`, `round~`, `cross~` and `triangle~` (54 rows; every inlet after the main one is a
  signal inlet whose scalar a creation argument sets: the arguments alone, no argument, a signal into the other inlets over
  the argument (a swept cutoff, frequency, bound, step or peak), a float from a `[loadbang]` message box and from a host
  message mid-run (`onepole~`'s cutoff over 0, a negative value, 20 and 100000), `noise~`, `osc~` and `phasor~` sources, a
  source that stops (a `line~` gate ramping to 0), `cross~` at its low outlet, its high outlet and both, two or three
  classes in series, a unit after `lrshift~ 5`, a host message driving the source and a `[pd sub]` sub-patch; no row sends
  a float into a main inlet, a message that is not a float, or a symbol creation argument); `p264` is the cyclone control
  classes `acos`, `asin`, `acosh`, `asinh`, `atanh`, `cosh`, `sinh`, `rdiv` and `rminus` (101 rows; each takes `bang` and
  `float` and sends one float: the creation argument and a bang, no argument and a bang, a stream in the domain, the edges
  (past +-1 for `acos`, `asin` and `atanh`, below 1 for `acosh`, `cosh` and `sinh` of 100, a divisor of 0, -0 and 1e-40), a
  bang after floats, a `[metro]` counter, two boxes with different arguments, a class feeding another, a host float mid-run
  (through a `[t f]` for `rdiv` and `rminus`, whose right inlet a list would set), a `[pd sub]` with `inlet` / `outlet`, a list
  of floats and, for `rdiv` and `rminus`, an argument of 0 and the left operand held across bangs. Every box has a `[print]`,
  and the wet channel is `osc~ 330` times a `sig~` of the last value, clipped by `[max -1]` / `[min 1]`: a row that can send a
  NaN reads a constant instead, because pdlang's control `[max]` / `[min]` pass a NaN where Pd's send the bound. NaN and
  infinity print the same in both); `p265` is the cyclone control classes `mean`, `accum`, `peak` and `trough` (62 rows: 14,
  16, 16 and 16; several outlets or inlets, so every outlet has a `[print]` and the order the external sends in is in the
  trace: `peak` and `trough` send out of outlet 2, then 1, then 0 when a float beats the value, `mean` the count out of
  outlet 1 and then the mean out of outlet 0): the creation argument, none and a negative one, a stream that always, never
  and sometimes beats the value (equal values do not), `ft1` into inlet 1 and as a message then a bang, a bang first, a second
  creation atom, `accum`'s `set` / `ft1` / `ft2` from message boxes into inlets 1 and 2, `mean`'s `clear`, lists, an empty
  list, a list then floats and an extra argument, a `[metro]` counter into a main and into a right inlet (through `[t b f]`), a
  host float (through a `[t f]` for `accum`, `peak` and `trough`, whose second inlet a list would set), a `[pd sub]` with an
  `outlet` for each outlet, one class feeding another and two boxes of one class; the ears are the `p264` ones, fed by outlet 0;
  `p266` is `poltocar`, `cartopol` and `split` and the right inlet of `rdiv` and `rminus` (64 rows: 14, 14, 16, 10 and 10; a
  message into a `floatinlet_new` inlet writes the object's slot, runs no method and sends nothing, in libpd and pdlang mode):
  the right inlet written (a float, `float x`, `list x`) and then the left inlet fed with a float or a bang, `split`'s
  arguments (none, one, two, swapped) and its bounds written by inlets 1 and 2 (a minimum above the maximum too), a float on,
  below and above each bound, negative and fractional floats, a `[metro]` counter, a host float straight from `[r]` into a
  right inlet (no `[t f]`) and into the main inlet (through `[t f]`), a `[pd sub]` with an `inlet` for each inlet, one class
  feeding another and two boxes of one class; `poltocar` and `cartopol` send out of outlet 1 and then outlet 0, and `split`
  feeds the ears from both outlets. No row makes Pd post an error (a bang, a symbol or a list of two floats into a float
  inlet, a bang into `split`): the drop is a unit test of the control crate (`ext_q_tests.rs`);
  `p267` is `maximum` and `minimum` (38 rows, 19 each; the index goes out of outlet 1 and then the value out of outlet 0, which
  a `[print]` on each outlet puts in the trace): the creation argument (none, positive, negative), a float stream above, on and
  below the test value, a bang before, in and after a stream, lists of 2, 3 and 8 floats, of one and none, a tie, floats after a
  list (the test value is its second largest), the right inlet written (a float, `float x`, `list x`) and then floats or a
  bang, lists of 64, 65, 128 and 256 floats with the extreme at the first, a middle and the last index (the shim's call buffer
  holds 256 floats; a longer list does nothing in Pd and is refused at build time, a unit test of the control crate), two
  boxes with different arguments, a host float into the main inlet (through `[t f]` and straight from `[r]`) and into the
  right inlet, a `[pd sub]`, a `[metro]` counter and one class feeding the other;
  `p268` is `linedrive` (24 rows; a float into the main inlet sends the list `[value delay]` out of outlet 0, which a `[print]`
  puts in the trace whole, or an `[unpack f f]` with a `[print]` on each outlet): the creation argument (none, `10 20`
  exponential, `10 20 1` linear, `10 20 1.5 5`, a negative maximum input, a negative maximum output, a maximum input of 0,
  curves of 0.5, 1.0000001 and 1.001), floats above, on and below the maximum input and at minus it, 1e-20 either side of 0, large
  floats, the right inlet written (a float, `float x`, `list x`) before the floats, a list of one float, two boxes, a host float
  into the main inlet (through `[t f]`) and into the right inlet, a `[pd sub]`, a `[metro]` counter, the list into `[pack f f]`,
  `[+ 1]`, `[route 5]`, `[line]` and `[t f f]`, and one `linedrive` feeding another through `[unpack f f]`. No row sends a
  bang (Pd posts an error) or a list of two floats (refused at build time, a unit test of the control crate).
  `p269` is `svf~`, `scale~` and `trapezoid~` (55 rows; every inlet after the main one is a signal inlet whose scalar a
  creation argument sets, and `svf~` has four signal outlets): the arguments alone with the other inlets unconnected, no
  argument, a signal into the other inlets over the argument, a float from a `[loadbang]` message box and from a host message
  mid-run, `noise~`, `osc~` and `phasor~` sources, a source that stops, each `svf~` outlet alone and all four, a Q of 0.05, 0.8
  and 0.95 and a frequency of 0, below 0 and past the Nyquist frequency, `scale~` at exponent 1, 2, 3, 0.5, 1.5, 0 and below 0
  with the input ranges reversed and the input past both ends of its range, `trapezoid~` with equal fractions, `0 1`, `1 0`,
  reversed, past the unit interval and the defaults, each after `lrshift~ 5`, in series and inside a `[pd sub]`. No row sends
  a float into the main inlet of `svf~` or `scale~` (`float-main-inlet`), a method or a symbol creation argument (refused).
  `p271` is `change~`, `overdrive~`, `mstosamps~` and `sampstoms~` (37 rows; the main inlet has a float method, so only the
  signal path runs and no row sends anything into it; `mstosamps~` and `sampstoms~` have a control outlet nothing reads):
  `change~` on a rising, falling, wrapping, noise and constant source, `overdrive~` with a drive of 0 (the default), 0.5, 3,
  a negative one and 1.5, an input in range and past +-1, its drive as a signal, as a `[loadbang]` float and as a host message
  mid-run, `mstosamps~` and `sampstoms~` on `osc~`, `noise~` and `phasor~` with a `*~` scaling the 48-fold output into range,
  each after `lrshift~ 5` and inside a `[pd sub]`, a source that stops, a host message setting the source's frequency
  (`change~`), and two classes in series.
  `p273` is `scale` (32 rows; a float or a list of one float into the main inlet is scaled and sent out of outlet 0 as a
  list of one, which a `[print]` puts in the trace like a float and the ears read as one; a bang before any input sends a
  float, after one a list): the creation argument (none, `0 10 0 100`, exponents 2, 0.5, 0, below 0, 1.0000001 and 2.5, a
  reversed output range with and without an exponent, a reversed input range, `3 13 100 200`, `5 5 0 1` with exponent 1 and 2:
  NaN at the input minimum and infinities beside it), floats beyond the range either side, at its minimum and 1e-20 either
  side of 0, large floats, a bang before and after an input, `list x`, `float x` and an empty list, the five right inlets
  written (a float, `float x`, `list x`; the exponent at run time) before floats and a bang, two boxes, a host float into
  the main inlet (through `[t f]`) and into the maximum output, a `[pd sub]`, a `[metro]` counter, the list into `[unpack f]`,
  `[pack f f]`, `[+ 1]`, `[route 5]`, `[line]` and `[t f f]`, and one `scale` feeding another. No row sends a list of two or
  more floats, the `classic` message, a symbol or a symbol creation argument (`@classic`): each is refused at build time, a
  unit test of the control crate.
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
  C of each `<class>_setup` the object imports. `lrshift~`, `bob~` and `choice` exist in the image's libpd; the five `p254`
  classes do not (`nm -g --defined-only /opt/libpd/lib/libpd.a` defines only `bob_tilde_setup` and `lrshift_tilde_setup` of
  the seven, and none of the ten `p256` classes' setups nor `zerox_tilde_setup`). The environment variable `PDLANG_EXT_SETUPS` (`<setup>=<source.c>`
  items, a relative source relative to the repo root) links a class libpd lacks into `pd_io_driver` and calls its setup after
  `libpd_init()`, with the driver's console hook dropping what those calls post (cyclone's setup-time deprecation errors: `Clip~`
  and `Pow~` post two each, `maximum~` and `minimum~` one, 6 lines; pdlang runs no setup, and a post made by object creation,
  a method or the DSP is kept); `PDLANG_KEEP_SETUP_POSTS=1` in the driver's environment keeps them, to see what the window
  drops (every row's trace then differs by those lines). The leg sets it itself
  (`externals_pd_setups` in `ci/run.sh`): for each class a probe creates whose descriptor names a cyclone library, the
  descriptor's `setup` symbol and `externals/src/cyclone/<file>` of its `library` line (`externals/src/cyclone/control/<file>`
  for a control class: `rdiv.c` is both the audio `rdiv~`'s and the control `rdiv`'s file name). A value the caller exported
  replaces the computed one, e.g. `ci/container.sh run env PDLANG_EXT_SETUPS=avg_tilde_setup=externals/src/cyclone/avg.c ...`. `EXTERNALS_PD_BASELINES`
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
- **extlib**: `externals/build.sh` for `native`, `wasm32` and `arm` (the shim and every class of `PD_LOWERED_EXTERNALS` and
  `PD_LOWERED_CONTROL_EXTERNALS`, checked against `classes.rs`; the build exits 1 and names a class that does not compile for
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
  by the leg) lowers each value to one below the use and doctors a class size to 900, and must fail naming the pool. The arm
  shim is
  compiled with `-Werror` (`build.sh arm`), which makes GCC's `va_arg` type-promotion warning a build failure. Then each patch of `harness/testdata/extlib-cycle258` (`EXTLIB_PROBES`; at least 4: `avg~` and `lrshift~`
  driven from `phasor~` / `noise~` / `sig~`, and a `choice` patch whose heap fills) is compiled with `-fcompat=pdlang`, linked
  with the library and rendered natively (`harness/pdlang_ctx_shim.c`) and on wasm32 under wasmtime
  (`harness/pdlang_ctx_shim_wasm.c`, built with `-DBS=512 -DNBLK=94 -DPDLANG_PRINT_HOOK`: a ctx with externals runs blocks of a
  multiple of 64 frames, which the shim's default 480 is not). The two renders must be equal bit for bit with both channels
  audible and the same print lines; the `choice` patch must post on wasm32, which proves the shim's `longjmp` exit runs
  there (`docs/TOOLCHAIN.md`: the wasm32 flags). The native patch is built with `-march=x86-64`, because a fused multiply-add
  on the host CPU would round the patch's own code differently from wasm32. The `avg~` patch is compiled for thumbv7em with
  `-fmath=host -fprecision=single` and linked with `arm-none-eabi-gcc` (not run: D16; its sizes are in
  `docs/OWL-PROFILING.md` section 11), and the header written for it must name `libpdlang_ext.a` and compile as C. The same
  patch compiled without `--ext-path` must be refused as `unknown object class 'avg~'`: the compiler embeds no cyclone class.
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
  `PDLANG_EXT_INC`: `harness/plibpd.py`); every compile of both checks reads `--ext-path=<repo>/descriptors`. Last,
  `pextlib_a_avg_phasor.pd` compiled with `--ext-path=<repo>/descriptors` (its `-emit-header` must name `avg~` as loaded
  from `--ext-path`, which only the repo's descriptor can be: the compiler embeds no cyclone class) and linked with the
  repo's `libpdlang_cyclone.a` and `externals/build.sh native <dir> --shim-only`'s `libpdlang_shim.a` must render the same
  bits as its build against `libpdlang_ext.a` (compiled with `--ext-path=externals/descriptors`).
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
  with each newly lowered class) counts as identical, and the summary's `same-errlist=N` says how many;
  `harness/test_irdiff_mode.sh` (fake pdlang binaries, `quick`) checks it and the prefix match. Exit 0 identical, 1 some row differs,
  2 outside the image or a binary that does not run. `--base-tree DIR` (one-mode form; DIR a worktree of the
  base commit) labels the rows DIR lacks `tag=new` and prints `base-tree DIR: new-rows=<n> differing-new=<k>
  differing-outside-new=<m>` after the summary; it exits 0 iff m=0, so a task that adds probes states its
  result as `differing-outside-new=0`. `bash harness/irdiff_mode.sh --tag [--sel REGEX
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
