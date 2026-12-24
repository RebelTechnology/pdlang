# pdlang CI

Every gate and tool runs inside one pinned build container (`ci/Dockerfile`, driven by
`ci/container.sh`). The host needs only **docker + bash**. Run every command from the root of the
worktree you are gating.

| Script | What it does |
|---|---|
| `ci/run.sh <tier> [args]` | The entry point: runs one tier (below). On the host it re-execs itself through `ci/container.sh run`, which builds the image on first use; inside the image (`PDLANG_CONTAINER=1`) it runs the tier. Exit 0 iff the tier passes. |
| `ci/gate.sh <tier> [args]` | Runs `ci/run.sh <tier> [args]` with its full log in `$SCRATCH_DIR/logs/` and prints only `ci/logsum.py`'s summary (verdict lines, failing rows and tests, error blocks, every line starting `RESULT `). Exit code = `run.sh`'s. Prefer it to `run.sh`. |
| `ci/test.sh [cargo test args]` | `cargo test` in the container, printing only compile errors, failing tests (panic message + location) and the `test result:` lines. A filter that matches no test prints `error: no test matched` and exits 4. |
| `ci/probe.sh <rows-file \| patch.pd>... [-- sweep.py args]` | Builds the debug `pdlang` and runs `tests/tools/sweep.py` on just those rows (pdlang vs hvcc, native + wasm, N=1 / emcc N=1). Exit 3 on a build failure. |
| `ci/where.sh <object>...` | Where a Pd object lives in pdlang: its status row, source lines, tests, corpus rows, docs (`ci/where.py`). Reads only. |
| `ci/container.sh build \| run <cmd>... \| shell \| image-id` | Builds the image (tag `$PDLANG_IMAGE`) / runs a command in it / opens a shell / prints the image ID. |
| `ci/logsum.py <log> [--max N]` | The log summariser `gate.sh`, `test.sh` and `probe.sh` use; `--self-test` runs in `quick`. Past N lines (default 60) it cuts the middle of the summary, but keeps every gated leg's per-mode total line (`pdref-baseline mode=...`, `plibpd (<mode>): N rows`, `plibpd` / `fmpd` `moved (<mode>): N row(s) changed` and `gate (<mode>): N failure(s)`, the midi gate's `# midi rows=`) and every line holding `wall time` (each leg's time, e.g. `tests wall time: 578 s`) in log order, so a `full` run's summary holds the same totals as the single-leg tiers' and every leg's wall time. |

`quick` does not build the debug `pdlang` that a probe or a `tests/tools/pdref.py` run needs: run
`ci/container.sh run cargo build` first (or any tier that builds it).

The files a gate or test reads (probes, rows files, expected outputs, committed references) live under
`harness/testdata/<topic>/`. A run's evidence (results, logs, measurements) goes in the loop's evidence
dir, never the project tree.

## Inputs

| Variable | Used by | Meaning |
|---|---|---|
| `SCRATCH_DIR` | all | Your own scratch directory: cargo home, target dir, builds, logs (10km's `gate` sets it to the session's scratch). `gate.sh`, `test.sh`, `probe.sh` and `container.sh` stop when it is not set; `ci/run.sh` called directly on the host defaults it to `/tmp/pdlang_ci_scratch`. Parallel runs in one scratch collide. Keep the spelling `gate` sets; either spelling of a path through a symlink (`/home/...`, `/a/home/...`) works with `container.sh` (below). |
| `PDLANG_HVCC_SRC` | all | The hvcc oracle checkout (v0.17.3), mounted read-only. Required: there is no default. Inside, `run` and `shell` set it to the mount point `C_HVCC` (`/inputs/hvcc`), and the image's hvcc venv puts the directory it names on `sys.path` at start-up (`hvcc.pth`), so the image holds no host path. |
| `PDLANG_FM_SRC` | `fm`, `fm-gate`, `fmpd-gate`, `full` | The FascinationMachine corpus, mounted read-only at `C_FM` (`/inputs/FascinationMachine`). Unset (or absent) means not mounted, with a note, and those legs then fail saying so. |
| `PDLANG_PLIB_SRC` | `plib`, `plib-gate`, `plibpd`, `plibpd-gate`, `full` | The OWL patch library, mounted read-only at `C_PLIB` (`/inputs/PatchLibrary`); same rule. |
| `PDLANG_OWLPROG_SRC` | `tests/tools/inexact/build_owl_hostmath.sh` (the `-fmath=host` OWL map, any OwlProgram checkout with `LibSource/fastpow.c`; without it `full`'s `inexact-gate` leg skips the `-fmath=host` specs but still runs the `fprecision=single` ones, and the `tests` leg's `-fmathowl` / `-fsingleowl` rows fail) | An OwlProgram checkout, mounted read-only at `C_OWLPROG` (`/inputs/OwlProgram`); same rule (unset or absent: not mounted, a note). |
| `PDLANG_CYCLONE_SRC` | `cyclone-ext` only (never `quick` or `full`) | A checkout of the cyclone externals repo `pdlang-cyclone` (`realpath ../pdlang-cyclone` beside a loop worktree), mounted read-only at `C_CYCLONE` (`/inputs/pdlang-cyclone`); same rule (unset or absent: not mounted, a note), and `cyclone-ext` then fails naming the variable. The leg tests it only at the tree `ci/cyclone.pin` names. |
| `PDLANG_ELSE_SRC` | `else-ext` only (never `quick` or `full`) | A checkout of the ELSE externals repo `pdlang-else` (`realpath ../pdlang-else` beside a loop worktree), mounted read-only at `C_ELSE` (`/inputs/pdlang-else`); same rule (unset or absent: not mounted, a note), and `else-ext` then fails naming the variable. The leg tests it only at the tree `ci/else.pin` names. |
| `PDLANG_EXT_NO_PIN` | `cyclone-ext`, `else-ext` | `1`: a dry run of the leg on a repo whose tree the pin does not name yet (a change to the repo before its pin moves). The leg skips only the compare with the pin, printing the tree it found and that the pin was not checked (`<l>-ext: DRY RUN (PDLANG_EXT_NO_PIN=1): ...`), runs every other step, and ends with `<l>-ext: DRY (pin not checked)` and exit 4, never the leg's PASS: move the pin and run the leg without it. Unset or any other value: the pin is checked. Forwarded into the container by `ci/container.sh`. |
| `PDLANG_BENCH_SRC` | `bench` only (never `quick` or `full`) | A directory of the benchmark scripts (`bench_pd.py`, `bench_fm.py`, their self-test `test_bench_pd.py` and `bench_pd.py`'s C driver `bench_pd_driver.c`, with a `README.md`; the project does not ship them), mounted read-only at `C_BENCH` (`/inputs/pdlang-bench`); same rule (unset or absent: not mounted, a note), and `bench` then fails naming the variable. The scripts measure the mounted worktree (`PDLANG_TREE`, which `bench` sets to it). |
| `PDLANG_REFCACHE_DIR` | all | The hvcc reference store (`tests/tools/refcache.py`, `docs/TOOLCHAIN.md`), mounted read-write at `C_REFCACHE` (`/inputs/hvcc-refs`) and created when missing; an unusable store makes the harness behave as `off` with one warning. One summary line per run. Required unless `PDLANG_REFCACHE=off`. `tests/tools/pd_src.sh` keeps Pd's source beside it (`PDLANG_PD_SRC`, default `pure-data-f009fd8d` in the store's parent directory); in the container, with `PDLANG_PD_SRC` unset, it prints the image's own tree, `$PDLANG_LIBPD_SRC/pure-data` (`/opt/libpd-src/pure-data`), instead. |
| `PDLANG_REFCACHE` | all | `on` (default), `verify` or `off` (nothing mounted). |
| `PDLANG_IMAGE` | all | Image tag, default `pdlang-ci:c33`. |
| `PDLANG_CARGO_CACHE` | all | A persistent cargo build cache, an absolute host path. Unset: no cache, the cargo home and target dir are in scratch. Set: mounted read-write at its host path, at every spelling as the scratch (below); the cargo home is `$PDLANG_CARGO_CACHE/cargo_home`, and `run`'s default target dir (also when `CARGO_TARGET_DIR` names the scratch default, as `test.sh` and `probe.sh` do) is `$PDLANG_CARGO_CACHE/target`, with `$SCRATCH_DIR/pdlang_cargo_target` made a symlink to it so the binary paths stay the same (a real directory already there is kept, without the cache, with a note). Cargo rebuilds what depends on the worktree path, so one cache serves any worktree; keep the cache itself at one path (a moved or copied cache rebuilds every crate: the dep-info names the registry sources by absolute path). When such a run fails with an error that only damaged cache files cause (invalid crate metadata, a truncated archive, a bad registry download: `CACHE_DAMAGE` in `container.sh`), the cache is cleared and the run repeated once from cold, with a note. Never share it between Workers' worktrees: two builds from different worktrees at once rebuild each other's crates. |
| `PDLANG_GOLDEN_CACHE` | tests | The shared golden cache (`tests/README.md` "Golden cache"), an absolute host path, mounted read-write at that path (at every spelling as the scratch, below) and created when missing; `ci/run.sh tests` passes it to the suite as `GOLDEN_CACHE`, so a golden is rendered only when no entry was rendered from the same inputs, and the leg's log has a `golden: <n> rendered, <m> from cache` line. Every session may write it. Unset: no cache (a `note:` line says so), the goldens render in `$SCRATCH_DIR/pdlang_tests_golden/` as without it. |
| `PDLANG_CARGO_JOBS` | all | `[build] jobs = N` for the cargo home's `config.toml`, written only when that file is missing (default 4, so several gate runs on one host do not exhaust it). |
| `CARGO_TARGET_DIR` | all | Default `$SCRATCH_DIR/pdlang_cargo_target`, the binary the gates use (`.../debug/pdlang`, `.../release/pdlang`); with `PDLANG_CARGO_CACHE`, see above. `ci/container.sh shell` leaves cargo's `./target`. A value under the worktree, the scratch or the cargo cache by its physical path only (spelt through a symlink the other way) is re-spelt under that mount's spelling, with a `note:` line, so a hand run and the gates build into one target; a value under none of them exits 2 before docker, naming the mounts. |
| `DOCKER` | `container.sh` | The docker command, default `docker`. |

The eight inputs above (the seven `PDLANG_*_SRC` and `PDLANG_REFCACHE_DIR`) have no host defaults. Inside the container they are always mounted at
fixed paths under `/inputs` that name no host (the `C_*` values at the top of `ci/container.sh`), and each input's
variable is set to its mount point, so the harness finds an input through its variable (the corpus files and
baselines name an input's files as `$NAME/...`); the repo root, the scratch and the golden and cargo caches are mounted at their host paths, each at every spelling of it
through a symlink (as given, physical, and under the symlinked prefix of `$HOME` or `$PWD`, e.g. `/home/u` for
`/a/home/u`), so a script or argument naming either spelling finds its file inside (`ci/test_container_paths.sh`,
in `quick`, tests the rule on a fake docker). The container runs as the host
uid:gid with `HOME` in scratch, so nothing becomes root-owned. Passed into the container when set:
`CARGO_TARGET_DIR`, `PDLANG_CTX_PARTITION`, `PDLANG_REFCACHE_STATS`, `PDLANG_EXT_NO_PIN`.
`ci/run.sh` appends every harness process's hvcc reference-store events
to `PDLANG_REFCACHE_STATS` and prints one per-kind summary line at exit: a path you set (inside the mounts) is
used and left in place for `tests/tools/refcache.py summary <file>`; unset, a temporary file in scratch is used and
removed. Other knobs `ci/run.sh` reads (`BENCH_ARGS`, ...) take effect only when set
inside the container (`ci/container.sh run bash -c '... bash ci/run.sh <tier>'`).

The central `.git` is not mounted, so `git` does not work inside the container from a linked
worktree: take commit SHAs on the host. `ci/container.sh` does so for the worktree it mounts: inside the
container `PDLANG_COMMIT` holds the host's `git rev-parse HEAD` of that worktree (unset when the host's git cannot
name it), and `PDLANG_COMMIT_DIRTY=1` when a tracked file differs from it; `pdlang-tools/tests/tools/owl/devtest/build.sh` writes the
commit to its manifest when given no commit argument, and `pdlang --version` names both (`crates/pdlang-driver/build.rs`).

Reproducing a run from a fresh shell (nothing exported):

```bash
env -i HOME="$HOME" PATH=/usr/bin:/bin SCRATCH_DIR="$SCRATCH_DIR/ci" \
  PDLANG_HVCC_SRC="$PDLANG_HVCC_SRC" PDLANG_FM_SRC="$PDLANG_FM_SRC" PDLANG_PLIB_SRC="$PDLANG_PLIB_SRC" \
  PDLANG_REFCACHE_DIR="$PDLANG_REFCACHE_DIR" bash ci/run.sh full
```

A detached run (`nohup sh -c '<cmd>; echo $? > <log>.rc' > <log> 2>&1 &`) has only the variables its launching shell
exports, not those a wrapper such as 10km's `gate` sets for its own runs. `ci/container.sh` reads every input above
from that environment: `SCRATCH_DIR`, `PDLANG_HVCC_SRC` and `PDLANG_REFCACHE_DIR` (the run stops without them; the
store not with `PDLANG_REFCACHE=off`), and
the ones a leg needs, which are otherwise not mounted, each with a `note:` line on stderr naming it:
`PDLANG_FM_SRC` / `PDLANG_PLIB_SRC` (the FascinationMachine and library legs), `PDLANG_OWLPROG_SRC` (the `-fmath=host`
OWL map), `PDLANG_CYCLONE_SRC` / `PDLANG_ELSE_SRC` (`cyclone-ext` / `else-ext`), `PDLANG_BENCH_SRC` (`bench`) and
`PDLANG_GOLDEN_CACHE` (a suite run: without it every golden renders again; its note says so). Pass the missing ones
in the `sh -c`, e.g. `nohup sh -c 'PDLANG_CYCLONE_SRC=<checkout> bash ci/gate.sh cyclone-ext; echo $? > <log>.rc'`,
read the `note:` lines at the head of the log, and give each detached run its own output and work dirs (an irdiff's
`out`, a plibpd `--work`, a suite run's `BUILD` / `GOLDEN`), read only after its `.rc` exists (`sh ci/waitrc.sh
<log>.rc`): a second run in the same dirs overwrites the first's results. A variable for the command inside the
container that `ci/container.sh` does not forward (the list above) goes in as `ci/container.sh run env NAME=value
<cmd>`.

A host path outside the mounts (the worktree, the scratch, the cargo and golden caches, each input at its `C_*`
point) does not exist inside the container: an evidence dir, a host `/tmp` file, or an input named by its host path
rather than its `C_*` point reads as missing, and a file written there is lost with the container. `run` prints a
`ci/container.sh: note: <arg>: not under a mounted path; the container does not see it` line for each argument of
its command that names one (a bare absolute path, `--opt=/path` or `NAME=/path`; the image's own `/usr`, `/opt`, `/bin`,
`/lib`, `/etc`, ... are not noted) and runs the command anyway; a path inside a `sh -c` string is not checked. Write
to scratch and `cp` the result out.

The container sets no memory limit (only `--ulimit core=0`), and no tier or harness runner takes one: cap a run's
virtual memory with the shell's `ulimit -v` (KiB) inside the container, which holds for every process the command
starts, e.g. `ci/container.sh run sh -c 'ulimit -v 8000000; <pdlang> -c p.pd -o p.o'` (8 GB) or `ci/container.sh run
sh -c 'ulimit -v 8000000; bash ci/run.sh pdref --rows FILE'`. A process past the cap fails its allocation (pdlang
then dies with SIGSEGV, exit 139, measured under a 100 MB cap); a compile that passes under 8 GB is unaffected.

A build of an old commit (a base build, a bisect) runs the current `ci/container.sh`: an old copy may name an image
tag this host no longer has (a commit before `pdlang-ci:c33` names `c32`, which its `ensure` builds from the old
`ci/Dockerfile` first) or lack a later rule (the
symlinked-spelling mounts: an old copy refuses a `CARGO_TARGET_DIR` spelt the other way from `SCRATCH_DIR`). The
script mounts the worktree it lies in (and takes `PDLANG_COMMIT` from it), not the current directory's, so `cp` the
current `ci/container.sh` into the old worktree, e.g. `git worktree add --detach $SCRATCH_DIR/wt-old <commit>`, `cp
ci/container.sh $SCRATCH_DIR/wt-old/ci/`, run it from there, then `git -C $SCRATCH_DIR/wt-old checkout --
ci/container.sh`. `PDLANG_COMMIT` then names the old commit, with `PDLANG_COMMIT_DIRTY=1` for the copied script. The
current script run from the old worktree also builds it (the old worktree is under the scratch mount), but its
`PDLANG_COMMIT` names the current worktree's commit.

## The image

`ci/Dockerfile`: Ubuntu 24.04 pinned by digest, apt packages pinned to exact versions from the
archive snapshot of their date; LLVM 23.1.4, Rust 1.99.1 (rustfmt + clippy), wasi-sdk 34.0,
wasmtime 50.0.0, ARM GNU (xPack) 15.2.1-1.1, emscripten / emcc 6.0.13, libpd 0.16.1 = vanilla Pd 0.56-5
(static, float32, at `/opt/libpd`), gcc / g++ 13.3, Python 3.12 and an hvcc venv (`pip
--require-hashes`). Every download is checked with `sha256sum -c`; no `curl | sh`. hvcc itself is
not in the image: the venv's `.pth` points at the mounted checkout. Pins, checksums and the image ID:
`docs/TOOLCHAIN.md`. A new image runs `tests/tools/forms/vanilla.py --rows` in it (below, "The vanilla inventory"):
no gate re-creates vanilla Pd's boxes in libpd, so that run is what finds a box the new libpd creates, drops or
gives other ports.

## Tiers

`full` is the acceptance gate; `quick` is the one to run while working. Every tier except `quick`
starts with `cargo build` (debug; `bench` builds release). A tier marked
"leg of `full`" runs the same check `full` runs, on its own. Times are measured values on the
16-core host with a warm cargo build and reference store; they grow with the corpora.

| Tier | What it checks | Gate | Time |
|---|---|---|---|
| `quick` | Tool versions; `cargo fmt --all --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test --no-fail-fast` (all workspace crates, every test binary run even after one fails, each failing binary's `failures:` list in the log; among them the byte-for-byte check of the [committed refs](#committed-refs)); the pdtree corpus driver (`cargo test -p pdlang-front --lib -- --ignored pdtree_corpus`); the layering guard `tests/tools/check_layers.py` (`docs/ARCHITECTURE.md`); the comment lint `ci/commentlint.py` and its self-test `ci/test_commentlint.py` (`AGENTS.md` section 3); the publishing lint `ci/publint.py` (outside `ci/` and `AGENTS.md`, no doc, comment or string names the development process; no doc or comment cites a commit hash other than an outside commit or pin, or a `harness/` path gone from the tree; its docstring has the rules, `ci/publint-known.txt` the findings another change is removing) and its self-test `ci/test_publint.py`; the host path lint `ci/hostpathlint.py` (no file names a machine's home directory, `/home/<x>` under `/local`, `/home/<name>` or `/Users/<name>` followed by a slash, a quote, a backquote, whitespace or the line end; its docstring has the rule) and its self-test `ci/test_hostpathlint.py`; the harness self-tests (`harness/test_*.py`, `tests/tools/test_mkprobe.py` and `tests/tools/test_inexact.py` among them, `tests/tools/test_irlint.sh`: the `irlint` tier's verdicts on committed modules, `tests/tools/test_sanitize.sh`: the `sanitize` tier's findings on a planted heap overflow and signed overflow in C programs and a store past the ctx in hand-written modules, `test_stack_report.py`: the `stacks` tier's call graph, chain rule and frames on a committed module and its patch loop on a fake `pdlang`, `tests/tools/test_irdiff_mode.sh`: its stderr compare, local-value-name compare, default-receive marker, `--keep-names`, `--drop-warning` and `--drop-mode-help`, library-prefix selector and mode-spec flags, and `tests/tools/check_march_cpus.sh --self-test`: the `-march` CPU list vs the image clang's note), `tests/tools/forms/vanilla.py --render-check` (`docs/FORMS.md`'s "Vanilla Pd 0.56-5 objects" section is the one `--render` writes from the inventory) and `ci/logsum.py --self-test`. | yes | ~1 min |
| `full` | `quick`, then the legs listed in [The `full` tier](#the-full-tier). | yes | ~11 min |
| `sweep [sweep.py args]` | `tests/tools/sweep.py --corpus tests/corpus/corpus.txt` at full strength (see [Sweep](#sweep)); `full` runs the `--quick` form. Extra args are added (`--jobs 4` unless you pass `--jobs`). Writes `table.txt`, `rows.json`, `judge_rows.txt` under `$SCRATCH_DIR/pdlang_sweep/`. | yes | minutes |
| `pdcheck [pdcheck.py args]` | `tests/tools/pdcheck.py`: every patch of the corpus (`corpus.txt`) and of hvcc mode's expected refusals (the `refused` rows of `tests/cases/hvrefused.mk`) compiled with `-fcompat=libpd` (or `--compat MODE`; `both` adds hvcc mode) through the driver (`-c`), `render-emit-mul` and `render-emit-ctx`; fails on a crash (panic, signal, timeout, non-zero exit with no diagnostic) or a missing patch; a clean refusal passes. `--bin X` checks another binary. Leg of `full` per mode. | yes | ~5 s per mode |
| `pdref-gate [--baseline FILE]` | The gated pdref leg, per mode of `PDREF_GATE_MODES` (see [Compatibility modes](#compatibility-modes)). `--baseline` is for testing the gate only. | yes | 10-16 s per mode; ~3 min with a cold cargo build |
| `plibpd-gate [--baseline FILE]` | The driven OWL library leg, per mode. | yes | ~7 s per mode |
| `fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']` | The FascinationMachine vs libpd leg, per mode. The options are for testing the gate only. | yes | ~8 s per mode |
| `tests` | The compliance test suite (`tests/README.md`): `make -C tests extlib` (the C externals library's own checks, below; its log `pdlang_tests.extlib.log`), then `make -C tests validate check` with the debug `pdlang`, the build in `$SCRATCH_DIR/pdlang_tests/` (fresh each run, its log `pdlang_tests.log`) and the goldens in `$SCRATCH_DIR/pdlang_tests_golden/` (kept), and `OWL_HOSTMATH` the OWL map built from `PDLANG_OWLPROG_SRC` (as `inexact-gate` builds it) for the inexact probes' `-fmathowl` / `-fsingleowl` rows: without OwlProgram it says so and passes none, and those rows fail, naming `OWL_HOSTMATH`. Fails on a validate error, a FAIL or a missing result. Leg of `full`. | yes | ~2 s warm (debug build) |
| `cyclone-ext` | The cyclone externals library, the repo `pdlang-cyclone` mounted from `PDLANG_CYCLONE_SRC` (not part of `quick` or `full`, which never read it): fails when the mount is missing (naming `PDLANG_CYCLONE_SRC`) or its files make another git tree than `ci/cyclone.pin` (naming both); then the repo's `make check` (with `BIN` the leg's debug pdlang: its `check-parse` compiles a one-box patch of each committed descriptor's class), its classes against the arm runtime's pools (`externals/ext_pool_check.sh --classes` with the repo's manifest and descriptors and `--known <repo>/tests/arm-pools-known.txt`: another pool outgrown, or a known one grown past its recorded use, fails naming the pool; tampered copies of `externals/build.sh` must fail naming the pool: its arm chain words one below the use, and its symbols one below with the repo's `symbols` known line dropped), and the repo's `make suite`: its `tests/suite` family (its `tests/pd`, `tests/signal` and `tests/lib` patches) through `make -C tests validate check` in both pd modes, vs libpd running the real external, with `--ext-path=<repo>/descriptors` and the repo's C (below). Run it as `PDLANG_CYCLONE_SRC="$(realpath ../pdlang-cyclone)" bash ci/gate.sh cyclone-ext`; a changed repo before its pin moves: add `PDLANG_EXT_NO_PIN=1`, a dry run that ends `cyclone-ext: DRY (pin not checked)`, exit 4 (Inputs). | yes | about 4 min |
| `else-ext` | The ELSE externals library, the repo `pdlang-else` mounted from `PDLANG_ELSE_SRC`, pinned by `ci/else.pin`: the same leg as `cyclone-ext` (below), its texts naming `else` and `PDLANG_ELSE_SRC`. Run it as `PDLANG_ELSE_SRC="$(realpath ../pdlang-else)" bash ci/gate.sh else-ext`. | yes | not timed here |
| `inexact [--spec SPEC] [--rows FILE] [leg.py args]` | Report-only: the tolerance leg of the inexact build flags (`tests/tools/inexact/leg.py`, `docs/DESIGN-inexact.md` section 4) on any spec, e.g. `libpd+fprecision=single`: the OWL map from `PDLANG_OWLPROG_SRC`, then each OWL library row with a maths call (a `pdlang_*` import under `fmath=host`; under `fprecision=single` also a row whose object the flag changes) and FascinationMachine row rendered under SPEC (default `pdlang+fmath=host`) and its mode's default build, judged by `tolerance.py` against the patch-level limits (a `--rows` probe: its kernels' limits; the inexact probes are `tests` rows, `tests/cases/inexact.mk`); fails on a row FAIL / ERROR / NO-IMPORT / LIBM-LEFT. `--owl-tables fallback` / `--err-scale K` run the negative control (not the device's map: every row whose import reaches its output must FAIL), `--libm powf,...` sends imports to libm. | no | ~30 s per spec warm |
| `inexact-gate` | The inexact leg of `full`: `leg.py --gate` on `pdlang+fmath=host`, `libpd+fmath=host`, `hvcc+fmath=host`, `pdlang+fprecision=single`, `libpd+fprecision=single`, `pdlang+fprecision=single+fmath=host` and `libpd+fprecision=single+fmath=host`; also fails on a library / FM row without a patch-level limit that is not one of leg.py's `REPORT_ONLY`. Without `PDLANG_OWLPROG_SRC` there is no OWL map, so it skips the `fmath=host` specs (naming them) but still runs the two `fprecision=single` specs that need no map. It builds and uses the release `pdlang` (`cargo build --release`; its objects are the debug build's byte for byte, its compiles about 6 times faster), whatever binary `full` built. Each row line ends with the row's `(compile .. s, render .. s, compare .. s)`, and an `inexact (<spec>): leg N s ...` line per spec gives the spec's wall time and each phase summed over its rows. | yes | ~190 s warm (+ ~40 s for a release build into a target dir that has only the debug one) |
| `irlint [--rows FILE] [--jobs N]` | LLVM's IR verifier and lint pass over the compliance suite's modules, `tests/tools/irlint.sh` with the release `pdlang` (`cargo build --release`; its compiles several times faster than the debug build's): each patch `tests/tools/irrows.py` lists (the patches the rows of `tests/cases/*.mk` name; `--rows FILE`: a file of its format), in each mode its rows run, with the suite's receive rule and `--ext-path` (a `sigexpr` / `soundfiler` patch from the suite's tap / sf copy, made by `tests/rules.mk` under `$SCRATCH_DIR/pdlang_irlint/suite/`), compiled to `-S -emit-llvm` IR at the default `-O2` for the host, and a patch with an hvcc golden also in hvcc mode for `--target=wasm32` and `--target=thumbv7em-none-eabihf` (the suite's `-hvcc-wasm32` / `-hvcc-thumbv7em` rows); each module through `/opt/llvm/bin/opt -passes=verify,lint -disable-output`. Fails on a verifier error (opt's exit) or any lint report (lint exits 0 and prints it) that `tests/fixtures/irlint/known.txt` (when present; `<patch>\|<mode>\|<target>\|<lint text>` lines, for reports shown not to be a pdlang defect) does not list, each failing module a `LINT:` / `VERIFY:` line with its patch, mode, target and kept IR, then its first report lines; a refused patch is counted, never a failure. The total is its `irlint: modules=<m> clean=<c> lint=<l> verify=<v> refused=<r> known=<k> wall=<s>s` line. Inputs: the image's `opt` only (no hvcc checkout, store or golden read). Not a leg of `full`: its 22,108 modules take about 6 min, which would add half to `full`'s ~11 min. Its self-test `tests/tools/test_irlint.sh` (committed modules of `tests/fixtures/irlint/`, a fake `pdlang`) runs in `quick`. | yes | ~6 min (352 s at `--jobs 4`, 360 s at the tier's `--jobs 8` on the 16-core host; ~100 s of it making the tap / sf copies) |
| `sanitize [--rows FILE] [--jobs N] [--no-c] [--no-rows]` | Report-only, no baseline: AddressSanitizer and UndefinedBehaviorSanitizer, `tests/tools/sanitize.sh` with the release `pdlang` (`cargo build --release`; its header has the rules). (a) The externals runtime's C tests: `make -C tests extlib` with `CC` a clang `-fsanitize=address,undefined -fno-sanitize=function` (Pd's class API calls each method through a cast of its pointer type, which the `function` check reports at every call), each `externals/test_extrt_*.c` a row `c:<program>`. (b) The rows of `tests/tools/sanitize-rows.txt` (379: each row file's first native libpd, else pdlang, else hvcc row, and every libpd and `-pdlang-extlib` row of the C externals families; `--rows FILE`: one row name a line, native rows only), each `<row>.out` made twice by `tests/rules.mk` in `$SCRATCH_DIR/pdlang_sanitize/{plain,asan}`: the module emitted as `-S -emit-llvm` IR and compiled by clang `-O1` (the externals runtime joined to a module that calls it, as `-c` embeds it), the host, runtime and classes' C by clang, once plainly and once with every function marked `sanitize_address` and `-fsanitize=address` throughout (both `-fno-fast-math`, so the instrumented code keeps the plain one's bits). An access past the ctx, past one of the host's blocks or past the runtime's heap is reported; one inside the ctx, or from one heap block into the next (the runtime's `getbytes` / `malloc` carve the ctx's one heap), is not. Recover mode, every report to a file, leak detection off. Lists `FINDING: <row> <kind> <first frame>` per distinct report and `DIFFER: <row> <why>` for an instrumented render that differs from the plain one (`cmp`) or did not finish; the total is its `sanitize: rows=<n> clean=<c> findings=<f> differ=<d>` line; exits non-zero on a finding or a differing render (2: a usage error, a plain render that fails). Inputs: the image's clang and its sanitizer runtimes (no hvcc checkout, store or golden read). Not a leg of `full`. Its self-test `tests/tools/test_sanitize.sh` (C programs and hand-written modules it writes, a fake `pdlang`) runs in `quick`. | no (report) | ~4 min (218 s for the leg at `--jobs 8` on the 16-core host, an empty output dir: 12 C programs and 379 rows, 20 of them refused); a release build into an empty target dir adds about a minute |
| `unitcov [--suite-lcov FILE] [--keep]` | Report-only, no baseline: the unit tests' source-based coverage of pdlang's own sources. `cargo test --workspace --no-fail-fast` built with `RUSTFLAGS="-C instrument-coverage"` into `$SCRATCH_DIR/pdlang_unitcov/target` (its own target dir: the flag rebuilds every crate, and the gates' build is left alone), every test process writing into a pool of 8 profiles per binary (`LLVM_PROFILE_FILE=.../unit-%8m.profraw`), the `pdlang` that `cli_hygiene` runs (`CARGO_BIN_EXE_pdlang`) the instrumented one of that dir; `llvm-profdata merge -sparse`, then `llvm-cov export` (summary and lcov) with every executable `cargo test --no-run --message-format=json` lists as an object and the suite's `coverage-code` ignore regex (test files left out), so its lines are the ones `make -C tests coverage-code` counts. Prints a `unitcov crate <name>:` row per crate (front, control, codegen, driver, root, extrt) with lines, functions and regions covered, a `unitcov: FAILED <test>` line per failing test and the total `unitcov: tests=<passed> failed=<f> lines=<c>/<n> (<p>%) functions=... regions=...` (`tests/tools/coverage.py unit`); writes `unit.lcov`, `summary.json` and `test.log` to `$SCRATCH_DIR/pdlang_unitcov/`. `--suite-lcov FILE` (a `coverage-code` `$BUILD/cov/pdlang.lcov` of the same sources) adds `unitcov: unit-only=<n> suite-only=<m> neither=<k> both=<j>` over the lines of the files both name (a line one side does not list counts as unrun there; the debug unit-test build lists lines the release suite build has none for, e.g. a file's inline test module and generics only the tests instantiate), a `files only` line for the files one side names, the ten files with most `neither` lines, and every file's `neither` lines (count, file, line ranges) in `neither.txt` beside the lcov (`coverage.py covsets`). `--keep` keeps the raw profiles (`prof/`), removed after the merge by default. Exits non-zero on a failing or unbuilt test or a tool error, never on a percentage. Inputs: the image's Rust and LLVM tools (no hvcc checkout, store or golden read). Not a leg of `full`. Its counting code's self-test, `tests/tools/coverage.py --self-test`, runs in `quick`. | no (report) | ~4.5 min into an empty target dir (277 s), ~3.5 min warm (212 s: the instrumented tests run about 3.5 min; merge and export take seconds) |
| `stacks [--only SEO]... [--modes M,...] [--jobs N]` | Report, no verdict and no baseline: the thumbv7em stack frames and static call chains of the OWL library patches, `stack_report.py` with the release `pdlang` (`cargo build --release`). Each patch of `tests/tools/plib/gate-patches.txt` (its main file from `tests/tools/plib/main-files.txt`, `-I` its own folder under `$PDLANG_PLIB_SRC`) in hvcc, libpd and pdlang mode is built with OwlProgram `pdlang.mk`'s flags (`-c -O2 -fmath=host -fprecision=single --host-receive=Channel-A,...,Channel-Push -Wno-unused-host-receive --target=thumbv7em-none-eabihf`), as bitcode and as pdlang's own object; the bitcode goes through `/opt/llvm/bin/llc -mcpu=cortex-m4 -mattr=+vfp4d16sp -relocation-model=static -O2 -filetype=obj -stack-size-section` (and `-mcpu=cortex-m7 -mattr=+fp-armv8d16` for the M7 columns), `llvm-readelf --stack-sizes` gives each function's frame and `llvm-objdump -d -r` the call graph (rule: the tool's docstring). Prints a markdown table, one row per patch and mode: the `pdlang_process` frame, the deepest chain from `pdlang_process` (its functions), `pdlang_init` and `pdlang_send`, the object's function count, `.text` of pdlang's object and of llc's, the M7 frame and chain; a chain that reaches a cycle or an indirect call says `unbounded` and the list under the table names it; a refused patch is a `refused: <first error line>` row. Totals: `stacks: patches=<p> modes=<m> rows=<r> built=<b> refused=<k> wall=<s>s`, then per mode `stacks (<mode>): built=... refused=... max-process-frame=<bytes> (<patch>) deepest-process-chain=<bytes> (<patch>: <functions>) unbounded=<n> max-text-diff=<bytes>`. The table is also written to `$SCRATCH_DIR/pdlang_stacks/stacks.md`, every row's frames and chains to `stacks.json` beside it. Exits non-zero only when the tool fails (llc, llvm-readelf or llvm-objdump fails or prints what it cannot parse) or the library is not mounted. Command: `bash ci/gate.sh stacks` (in the container: `ci/run.sh stacks`). Inputs: `PDLANG_PLIB_SRC` and the image's LLVM tools. Not a leg of `full`. Its self-test `test_stack_report.py` (`chains.ll` and its expected `chains.expect`, a fake `pdlang`) runs in `quick`. | no (report) | ~25 s warm (61 patches, 183 rows, 18 s of it the tool at `--jobs 8` on the 16-core host); a release build into an empty target dir adds about a minute |
| `fm-gate`, `plib-gate [plib_report.py args]` | The FascinationMachine / OWL library parity legs vs hvcc. | yes | not timed here |
| `midi-gate` | The MIDI vector leg of `full` (below): `tests/tools/midi_vectors.py --midi-out --gate` with the debug `pdlang`, work in `$SCRATCH_DIR/pdlang_midi_gate/`; its `# midi rows=26 pass=26 ... bad=0 wall=...` line is the total. | yes | ~7 s warm (store and debug build warm), ~45 s with `PDLANG_REFCACHE=verify` |
| `example` | The user-guide leg. | yes | |
| `pdref [pdref.py args]` | Report: vanilla Pd (libpd, rendered `--n-pd` times, default 2) vs hvcc vs pdlang, native, per row of `tests/corpus/corpus.txt` (`--rows FILE` to replace it) at the sweep's geometries: per-channel SNRs, the intra-Pd SNR (`pd-unstable` below 90 dB), a band summary, and a lag / first-difference report for rows below 90 dB. `--pdlang-arg ARG` (repeatable) adds ARG to pdlang's argv, e.g. `--pdlang-arg=-fcompat=libpd`; without it pdlang renders in its default mode. Renders kept under `$SCRATCH_DIR/pdlang_pdref/<row>/`. Exit ≠ 0 only on a runner error. | no | long on the whole corpus |
| `plibpd [plibpd.py args]` | Report: the driven OWL library leg's renders for any rows / mode (default `--mode libpd`); with `--baseline` it lists each moved row and fails like the gate. | no | |
| `fm [fm_report.py args]` | Report: one line per FascinationMachine top-level patch (hvcc's result, then pdlang's first refusal or its parity result). | no | |
| `plib [plib_report.py args]` | Report: one line per OWL library patch with a source file (70): hvcc's verdict, pdlang's (MATCH / MATCH-SILENT / REFUSED + first diagnostic / MISMATCH / LIMIT), whether hvcc's render is silent; tallies and the refusal breakdown. | no | |
| `bench` | The benchmark scripts, mounted from `PDLANG_BENCH_SRC` (fails naming it when missing): its self-test `test_bench_pd.py`, then `bench_pd.py` (hvcc speed patches + kernel rows) and `bench_fm.py` (FascinationMachine I-V) on a release `pdlang`: each mode vs hvcc -O2 and libpd, plus thumbv7em `.text`. Numbers only (`docs/BENCH.md`), logs in `$SCRATCH_DIR/bench/`; fails only on the missing mount, the self-test or a harness error. `BENCH_ARGS` adds options to both (`--only test-osc --only FMV --rounds 1`). Run it as `PDLANG_BENCH_SRC=<scripts dir> bash ci/gate.sh bench`. | no | minutes |

## The `full` tier

In order, each leg failing the tier:

1. `quick`.
2. `cargo build` (the debug `pdlang` every later leg uses). It builds nothing else: hvcc's
   `test-osc.pd` is judged by the legs below, its render-ABI emits
   (`render-emit-mul{-wasm,-arm} -fcompat=hvcc --host-receive-all`) by the sweep's corpus row
   `verbatim_test-osc` (the wasm32 object linked with wasi-sdk and run, the ARM object linked for the
   Cortex-M4F with no `.f64` or undecodable instruction), its public builds by the `tests` rows
   `hvsignal-test-osc-hvcc{,-wasm32,-thumbv7em,-thumbv7em-m7}` (the last: `-mcpu=cortex-m7`, linked with
   the Cortex-M7's FPv5-D16 flags, every instruction decoded for that CPU), and its `-O0` render IR by
   the committed refs (below).
3. (No leg of its own: CLI hygiene runs in `quick`'s `cargo test`.) From an empty directory
   (`docs/CLI.md`): `--help` / `-h` print the short usage (the everyday options) and `--help-all` the
   full reference on stdout and exit 0; command-line errors print
   `pdlang: error: ...` on stderr and exit 1; the internal commands print their usage and exit 2; a
   refused patch prints `<file>:<line>:<col>: error: ...` and exits 1; a good patch prints nothing
   and writes exactly one `<stem>.o`. No error writes a file. The real binary is checked by the root
   package's integration test `cli_hygiene` (`src/cli_hygiene_tests.rs`, `cargo test --test
   cli_hygiene`), the public driver's streams in process by
   `crates/pdlang-driver/src/driver/cli_hygiene_tests.rs`.
4. `example`: `examples/check_example.py` runs every `sh gate` / `sh gate-fail` block of
   `docs/USER-GUIDE.md` and compares the `text gate-expect` blocks; compares the audio of the
   `examples/host-c` programs (native, wasm32) byte for byte with the harness render of the same
   patch, events and block count (and requires another parameter set to differ); and checks that
   `docs/OBJECTS.md` is what `tests/tools/gen_objects.py` generates from `docs/STATUS.md`
   (`python3 tests/tools/gen_objects.py > docs/OBJECTS.md` after editing STATUS). Then `inexact-gate`
   (`-fmath=host` with the OWL map within the tolerance limits, pdlang, libpd and hvcc mode, and
   `-fprecision=single` in pdlang and libpd mode, with and without `-fmath=host`; skipped without
   `PDLANG_OWLPROG_SRC`; `docs/DESIGN-inexact.md` section 4).
5. The quick corpus sweep: `tests/tools/sweep.py --corpus tests/corpus/corpus.txt --quick --jobs J`
   (J = 8 when `nproc` ≥ 16, else 4); fails on any failing row.
6. For each mode of `PDREF_GATE_MODES` (`libpd pdlang`): `pdcheck --compat <mode>`, the pdref gate,
   the plibpd gate and the fmpd gate (see [Compatibility modes](#compatibility-modes)).
7. `tests` (among its rows the `-fmath=host` builds with the libm map, byte for byte the default build's render
   and with no transcendental libm call left: the `-fmathhost` rows of `tests/cases/hostmath.mk`, hvcc
   mode's expected refusals: the `refused` rows of `tests/cases/hvrefused.mk`, one probe per row of mainline
   hvcc's `supported.md`: the rows of `tests/cases/hvscope.mk`, and hvcc's own signal test patches, among them
   `test-osc.pd` vs hvcc's C on native, wasm32 and thumbv7em: the rows of `tests/cases/hvsignal.mk`, and
   every box vanilla Pd 0.56-5 creates compiled per mode as `crates/pdlang-front/data/vanilla-0.56-5.tsv` says: the rows of
   `tests/cases/vanilla.mk`, below),
   `fm-gate`, `midi-gate`, `plib-gate` (below).

### Legs vs hvcc

- **hvcc's test vectors and pdlang's hvcc-mode probes** (rows of `tests`, below, vs its hvcc goldens): hvcc's `test_control.py`
  vectors are the `-hvcc` rows of `tests`' `tests/cases/ctlvec.mk`, vs mainline hvcc's own C (the hvcc
  goldens), each also as a wasm32 render and a thumbv7em link, the expect-error vectors as `refused` rows
  (`test_tabread_no_args`, whose box pdlang drops, `warned`); pdlang's own hvcc-mode control probes are the
  `-hvcc` rows of `tests/cases/ctlprobe.mk` and `tests/cases/ctlabs.mk` (user abstractions), the same way, and
  hvcc's `test_signal_cyclone.py` vectors (all but `test_bit_shift`, which hvcc's own test skips) and pdlang's
  probes of the cyclone signal objects hvcc ships are those of `tests/cases/hvcyclone.mk`, and hvcc's `test_midi.py`
  and `test_midi_out.py` vectors (all but `test_midiin` and `test_midiout`, which hvcc's own tests skip) and
  pdlang's MIDI probes, host MIDI input through the `__hv_<x>in` receivers (an event by hvcc's hash, sent by
  `tests/host.c` with `pdlang_send` to the index of the descriptor entry with that hash) and host MIDI output in the
  trace (`pdlang_host_send` by the send's entry index vs hvcc's send hook), those of `tests/cases/hvmidi.mk`; the per-object form MIDI probes
  (each MIDI input and output object with and without arguments, `[r __hv_<x>in]` alone, a user
  `[s __hv_<x>out @hv_param]` list, in sub-patches and abstractions, and MIDI beside a signal path) are the `-hvcc`
  rows of `tests/cases/hvfmidi.mk`, and its print probes (`delay`, `metro`, `pipe`, `timer`,
  control `line`, `pack` / `unpack`, `route` / `select`, `trigger`, `spigot`, `random`, `send` / `receive`, `print`,
  the control binops `+ - * / div mod % pow`, the comparisons, `min` / `max`, the bitwise / logical binops, `atan2`,
  the unops `abs sqrt exp log sin cos tan atan wrap`, the unit conversions, `makenote` / `stripnote`, `snapshot~`,
  `env~`, `threshold~`, the control tables, the GUI value objects, `loadbang`, `until`, `list`, `[r __hv_init]`, the
  MIDI receivers sent to from inside the patch, ...) the `-hvcc` rows of `tests/cases/hvfctl.mk`. `expr~` and control
  `expr` vs libpd in libpd and pdlang mode are rows of `tests` (`tests/cases/sigexpr.mk`, `expr~`;
  `tests/cases/ctlexpr.mk`, control `expr`). hvcc's `test_control_expr.py` and `test_signal_expr.py` vectors and the
  hvcc-mode `expr` / `expr~` probes are rows of `tests` too: the `-hvcc` rows of `tests/cases/ctlexpr.mk` and
  `tests/cases/sigexpr.mk`, vs mainline hvcc's own C (the hvcc goldens, HV_SIMD_NONE built with gcc), each also as a
  wasm32 render and a thumbv7em link; `n136_pd_outlet_order-hvcc` (`trace-differs` vs libpd's golden) holds that hvcc
  mode does not give Pd's control outlet order, and `p137_outlets-hvcc` that `expr~` does not give control `expr`'s
  reversed one. Host parameters (`@hv_param` / `@hv_event` receives driven by host events, the sends a host hook
  takes) are rows of `tests` too, vs mainline hvcc's own C driven by the same events (trace, audio and the
  parameter descriptor, `param-info`), each also as a wasm32 render and a thumbv7em link: the first host-parameter,
  audio-input (`adc~`) and signal sub-patch probes and the OWL patches HeavyTest.pd, witch-template.pd and
  template.pd are the `-hvcc` rows of `tests/cases/hvparam.mk`; hvcc's speed patches (`test-00/01/03-fire`,
  `test-10..15-obj-*`), the run-time control probes of the queue into prints and signals, `env~` / `moses`, GOP and
  `$N` abstractions, delay lines in signal sub-patches, the host-fed run-time control of the signal graph (`tgl` /
  `phasor~` / `snapshot~` on the queue, `lop~` / `hip~` cutoffs and `osc~` phase, `vcf~` / `vd~`, `snapshot~`
  outlet order in sub-patches, `s~` / `r~` in a signal sub-patch, `line` into `delread~`, a root-graph queue `sig~`
  in an abstraction), host parameters with a declared range into `pipe` / `metro` / `delay` times, `sr~` and
  `bang~` prints, symbol atoms, poly.pd's counting loops, hvcc's control tables (also in `$0` abstractions and
  across canvases) and hvcc's `poly` box are the `-hvcc` rows of `tests/cases/hvctl.mk`; the per-object form
  host-parameter and host-receiver probes (`random` at load, `adc~` channels, host parameters into signal objects,
  plain and GUI receives the host addresses, `$0` names, every output channel written, `adc~` / value GUIs /
  `delay` arguments on the queue) are the `-hvcc` rows of `tests/cases/hvfpar.mk`.
  `tests/tools/param_vectors.py` remains the tool for a new hvcc-mode trace probe (`AGENTS.md` section 5).
- **fm-gate**: FascinationMachine I-V, each with its committed parameter events, must stay
  `PARITY MATCH` (native + wasm vs hvcc native + emcc, trace + descriptor, ARM link).
- **midi-gate**: hvcc's `tests/test_midi.py` and `tests/test_midi_out.py` vectors (the 26 methods hvcc's own tests
  run; its `@SkipTest` `test_midiin` / `test_midiout` are not passes there either) driven by host MIDI input, the
  committed event list `crates/pdlang-codegen/testdata/midiin/midi_test_events.txt`: `tests/tools/midi_vectors.py --midi-out --gate`, pdlang native and
  wasm32 vs the golden and vs hvcc's build (native + emcc, from the reference store's midi route `midi-ref`), and the
  thumbv7em link. Every row must be `PASS`; `--gate` also fails an `ORACLE-BLOCKED` row (hvcc's build, or its stored
  reference, disagreeing with the golden), which the runner alone reports without failing. This is the leg that
  reads the midi route, so `PDLANG_REFCACHE=verify` on `full` (or on `midi-gate` alone) verifies every midi entry
  (docs/TOOLCHAIN.md "The hvcc reference store"). The same vectors' `tests/cases/hvmidi.mk` rows run in the tests leg
  through the suite's own hvcc oracle, not the store.
- **plib-gate**: every patch of `tests/tools/plib/gate-patches.txt` keeps its `MATCH` / `MATCH-SILENT`
  verdict; a newly matching patch is reported (`--gate-all`), never a failure.
- The per-object form probes' rows vs hvcc are rows of the tests leg: every passing signal row is
  `tests/cases/hvfsig.mk`'s, with the `fma` check (`tests/README.md` "The forms sig leg in the suite"), the
  host-parameter rows `tests/cases/hvfpar.mk`'s, the MIDI rows `tests/cases/hvfmidi.mk`'s and every ctl row (the
  print probes of every batch) `tests/cases/hvfctl.mk`'s (above).

### Legs vs libpd (both pd modes)

- **pdref gate**: `tests/tools/pdref.py --pdlang-arg=-fcompat=<mode>` (the corpus's 250 renders vs libpd),
  then `tests/tools/pdref_baseline.py` against `tests/baselines/pdref-pd.json` and the held baseline
  `tests/baselines/pdref-held-<mode>.json` (in libpd mode an `inf` row there must stay `inf`),
  with `tests/baselines/deviations-<mode>.txt` when it exists. Fails on a baseline row ≥ 90 dB
  now below it and not listed, a missing row, or a runner error. No tolerance: run-to-run spread is
  0 dB (`tests/baselines/README.md`). `--list-still-low` prints every channel of the still-low rows.
- **plibpd gate**: `tests/tools/plibpd.py` renders the patches of `tests/tools/plib/gate-patches.txt` in
  libpd (`tests/tools/pd_io_driver.c`) and pdlang (`render-emit-ctx` + `tests/tools/pdlang_param_shim.c`),
  both driven with plib's events and audio input, vs `tests/baselines/plibpd-<mode>.json`
  (and `plibpd-deviations-<mode>.txt`). Fails when a passing row (silent on both sides, or ≥ 90 dB)
  no longer passes and is not listed, a line-exact trace stops being line-exact, a row becomes an
  error, a row is missing, or the runner errors (rc 2, e.g. no OWL library). Improvements are reported.
- **fmpd gate**: `tests/tools/fmpd.py` renders FascinationMachine I-V for 1 s and II for 4 s in libpd
  and pdlang vs `tests/baselines/fmpd-<mode>.json` (and `fmpd-deviations-<mode>.txt`). Fails on an
  unlisted row more than 0.1 dB below its baseline (a row that stays ≥ 90 dB is held) or below
  90 dB, a listed row below 80 dB, an error, a missing row or a row not in the baseline.
- **tests**: the compliance test suite, `make -C tests validate check` (`tests/README.md`). Its rows
  (`tests/cases/*.mk`) hold `expr~`, `fexpr~`, control `expr` and the table signal objects (`tabread~`,
  `tabread4~`, `tabwrite~`, `tabosc4~`, `tabplay~`) in libpd and pdlang mode (`cases/sigexpr.mk`,
  `cases/fexpr.mk`, `cases/ctlexpr.mk`, `cases/tabsig.mk`: audio bit-identical to libpd, print traces identical
  with a NaN equal to any NaN, each row below that, e.g. a Pd console post or a libmvec ulp, listed in
  `tests/deviations.tsv`), with `adc~` fed the same deterministic input on both sides (`tests/input.h`) and a
  patch's host events from its `tests/patches/<family>/<patch>.events`. The `tabsig-pd` leg moved there
  (`tests/cases/tabsig.mk`, also the 12 `tabplay~` rows hvcc mode runs against libpd), and so did the hvcc-mode
  table leg (`tests/cases/tabsighv.mk`: `tabread~` / `tabread4~` / `tabwrite~` / `tabosc4~` in hvcc mode
  vs mainline hvcc's own C, the hvcc goldens; each row also as pdlang's wasm32 build under wasmtime against the same
  golden and its thumbv7em build linked, `tests/README.md` "Targets"), and so did the hvcc-mode control `expr` leg
(the `-hvcc` rows of `tests/cases/ctlexpr.mk`, above), and so did every row of the
  vanilla-object leg: its `value`, `switch~`, `array` subcommand, run-time table, constant `set` / `symbol` re-target and
  symbol-argument `route` rows, prefixes `p154`-`p191` and `p341`, and its run-time symbol value, `text`,
  `makefilename` / run-time send name, GUI alias and run-time table / text name rows, prefixes `p193`-`p216`,
  and its signal-object (`log~`, `slop~`, `pow~`, `lop~`, `samplerate~`, `tabreceive~` / `tabsend~`, `bang~`,
  `vsnapshot~`, `print~`, `clip~`'s inlets, table classes in sub-patches and reblocked canvases, a sub-tick delay
  loop), `vu`, `bag`, `poly`, tempo-unit clock, `list prepend`, queue `list`, `until` and let-order rows, prefixes
  `p235`-`p290`, `p293`, `p294`, `p315`, `p333`, `p334`, `p336` and `p343`, and its static-schedule value, switch,
  acoustics, `pack` and `list` class, extra send-word, dropped-box, host-fed GUI, never-fires, bare `osc~`, `bp~`,
  no-argument control box, symbol value, signal-inlet scalar, message-box `set`, NaN / signed-zero, many-pending
  `pipe`, queue phase and unconnected-inlet rows, prefixes `p291`, `p292`, `p295`, `p296`, `p302`, `p303`, `p306`,
  `p308`, `p310`, `p312`, `p314`, `p316`, `p322`, `p324`, `p330`, `p332`, `p339`, `p340`, `p342`, `p346`-`p348`,
  `p350` and `p351`, and its `delread~` delay-time, capped `pipe`, `$0` delay-line name, sub-patch DSP-order,
  `inlet~` message, `floatatom` `set`, region-control (scalar inlets, `bang~`, `tabsend~` in a sub-canvas, the early
  table writer, `line~` / `tabread4~`, a `block~` set at load, `lrshift~`) and `send~` / `receive~` delay-loop rows,
  prefixes `p297`-`p301`, `p304`, `p305`, `p311`, `p313`, `p318`, `p319`, `p321`, `p323`, `p329`, `p331`, `p335` and
  `p349` (`tests/cases/vanobj.mk`). So did the block-unit leg: the units `fft~`, `ifft~`, `rfft~`, `rifft~` and
  `framp~` and the reblocked canvases (`block~ N [overlap]`) with the transforms and other classes inside them, prefixes
  `p243`, `p244`, `p280`, `p283`-`p285`, `p307`, `p309`, `p321`, `p323`, `p331` and `p337`
  (`tests/cases/blockunit.mk`: `exact` or an `snr` bar of at least 120 dB, every row's trace line-exact). So did the
  descriptor-path leg: `byogain~` (`crates/pdlang-control/testdata/extpath/src/byogain~.c`), a class with no built-in descriptor,
  compiled from `crates/pdlang-control/testdata/extpath/descriptors` (each patch's `EXT_PATH` argument, `tests/README.md`) vs libpd
  running the same C (its `ORACLE_C` argument), prefix `p365` (`tests/cases/extpath.mk`: `exact` and `trace`).
- **The built-in descriptors.** The compiler embeds only Pd's `extra/` descriptors (`bob~`,
  `choice`, `loop~`, `lrshift~`), which `externals/descriptors/` holds; the copies of the built-in ones there leave those classes
  built in when a compile passes `--ext-path=externals/descriptors` (`docs/DESIGN-externals.md` 2.10). The compliance
  suite's `tests/cases/externals.mk` rows compile with no `--ext-path` (the classes are built in) but for its two `_zz`
  patches and its `pextlib_*` patches, built with `--ext-path=externals/descriptors` (their `EXT_PATH` arguments); its `tests/cases/extpath.mk`
  rows of `loop~` (`p301`) with none, those of `byogain~` (`p365`) with `--ext-path=crates/pdlang-control/testdata/extpath/descriptors`.
- **C externals in a plibpd row**: `tests/tools/plibpd.py` links the pdlang side with `externals/extrt/extrt.c` and the
  C under `externals/src/` of each `<class>_setup` the object imports; the C of a class `libpd.a` also defines is built
  with the flags `libpd.a` was built with (`-O3 -ffast-math`: `bob~` is a double-precision solver whose IEEE build
  differs from the fast-math one in the last bits), any other with `EXT_LINKED_FLAGS` (IEEE `-O2`). The built-in
  classes and `byogain~` from a descriptor folder vs libpd are the compliance suite's rows (`tests/cases/externals.mk`,
  `tests/cases/extpath.mk`, the `tests` leg), and so are those of an externals library kept outside this tree
  (cyclone-ext, else-ext).
- **The C externals library (`make -C tests extlib`, run by the `tests` leg before `validate check`)**: the suite builds
  `externals/build.sh`'s library for `native`, `wasm32` and `arm` once a run, in `<build>/extlib/<target>/` (the externals runtime and
  every built-in class; the build exits 1 and names a class that does not compile for the target), and links it into the
  `-extlib`, `-extlib-wasm32` and `-extlib-thumbv7em` rows of `tests/cases/externals.mk` (`tests/README.md`): its
  `pextlib_*` patches natively, on wasm32 under wasmtime bit for bit the native render (`exact`, `trace`; the `choice`
  patch's heap-full post proves the runtime's `longjmp` exit runs there), and for thumbv7em with the OWL flags, linked, its
  `-emit-header` naming the library and compiling as C and C++ (`header`). `tests/tools/extlib.sh` then checks what judges
  no row: `build.sh classes` equals the descriptors of `externals/descriptors/`, each library holds every class and no
  runtime (the patch object carries it; the runtime alone, `build.sh --extrt-only`, is built beside for these checks),
  and four things of the library and runtime themselves: `externals/test_extrt_fmt.c` (compiled with the host `cc`;
  it includes `extrt.c` under `-DEXTRT_NO_STDIO`, so the formatter the arm library posts with is compared with `vsnprintf`
  on the formats of the runtime and the classes, integers, strings and doubles, and a heap given to the start below the
  counts' `heap_bytes` (none, or one not 16-aligned that loses its head) must post once and be counted by `pdlang_ext_failed`);
  `externals/test_extrt_heap.c` starts three instances on the ctx's one heap and checks they share it, a method call
  dropped on the full heap is undone, and `pdlang_extrt_heap_stats`' five fields (size, in use, peak, failed, dropped)
  after a refused allocation; `externals/test_extrt_qrsqrt.c`, linked with the native runtime's `extrt.o`, checks its
  `qrsqrt` and `qsqrt` (no table) against the bits of Pd's `src/d_math.c` on 82,950 inputs, as two hashes and 11 pinned
  values; `arm-none-eabi-nm -u` over the arm `libpdlang_ext.a` and `libpdlang_extrt.a` must name none of `vsnprintf`,
  `snprintf`, `printf`, `puts`, `putchar`, `malloc`, `free`, `_write`, `_read`, `_close`, `_lseek`, `_sbrk`, `fopen` (the
  link's `--specs=nosys.specs` stubs a missing syscall, so a link proves nothing here; the script also prints the library's
  other undefined names); the arm `extrt.o` defines no static state (no `extrt_state` in `arm-none-eabi-nm`) and the sum of
  its `.bss*` sections (`arm-none-eabi-size -A`: the setup pool, the builtin symbols, the hooks, the state before a start)
  is under 2,048 bytes, printed as `extlib: arm extrt.o: .bss <n> B (...)`; `externals/build.sh --pools-from` exits 2
  naming the patch's `externals` block (the library has no per-patch pools); the
  calls `pdlang_init` makes, started on a block of the host's (`externals/test_extrt_init.c` `block` / `short`), run `bob~`
  on a block of `extrt_block_bytes(counts)` with nothing posted, and a block 16 bytes smaller is refused with one post
  naming both sizes, counted in the block's failures (`pdlang_extrt_failed`, which a ctx's `pdlang_ext_failed(ctx)`
  returns), nothing written to it past its first word (zeroed); a
  runtime built `-DEXTRT_ABI=3` fails to link with `externals/test_extrt_init.c`, the calls `pdlang_init` makes, the linker
  naming `pdlang_extrt_abi_4`; and
  `externals/ext_pool_check.sh` measures the use of the lowered classes in one native runtime and checks it against the
  values a thumbv7em patch's block is laid out for, the `-D` values of the arm case of `externals/build.sh` (symbols, their
  characters, chain words of one instance), printing the table `pool | measured | arm value | headroom` and failing with a
  line that names a pool past its value; the object pool (the largest class struct x the 128 instances of a patch), the named
  methods of one class, the signals and the heap are information lines, each sized per patch by the compiler (in the
  patch's `externals` block, the heap as `pdlang_heap_size()`, the least the host gives `pdlang_init_blocks`); `--self-test` (also run by the script) lowers each checked value to one below the use and must
  fail naming the pool, and a `--known` line naming an unchecked pool must pass with a `known (not checked)` line. The same
  script measures an externals library kept outside the tree with `--classes FILE --src DIR [--inc DIR]... --desc-dir DIR`
  (the options `externals/build.sh --classes` takes), and `--known FILE` lets a library record a pool its classes are known
  to outgrow (`<pool label>|<measured>|<why>`: at or below that use a `KNOWN:` line, above it a failure; a line naming a pool
  no longer checked prints `known (not checked): ...` and fails nothing); cyclone-ext and else-ext run it on their repo. The arm runtime is
  compiled with `-Werror` (`build.sh arm`), which makes GCC's `va_arg` type-promotion warning a build failure. Last, the
  `externals` block of a compiled patch: `tests/patches/externals/p250_e_lrshiftbob.pd` and `p259g_two_boxes.pd`, each
  compiled with `-emit-header` for native, wasm32 and thumbv7em, give a block (`PDLANG_EXT_BLOCK`'s `PDLANG_BLOCK_<i>_SIZE`)
  equal to the runtime's `extrt_block_bytes` of the header's `PDLANG_EXT_COUNTS` on that target (a program linked with the
  library's `obj/extrt.o`, natively and under wasmtime; on thumbv7em the constant `arm-none-eabi-gcc` folds it to, read from
  the assembly), one `extlib: <patch> <target>: externals block ...` line each, and a header `PDLANG_HEAP_SIZE` equal to
  the IR's `heap_bytes` (32,800 B for `p259g_two_boxes`'s two `choice`, 0 for `bob~`) with no heap block; and a native host
  renders `p250_e_lrshiftbob` and `p259g_two_boxes` with `pdlang_init` on one allocation and with `pdlang_init_blocks` on
  one `aligned_alloc` per block and the heap apart (`pdlang_heap_size()` bytes, `pdlang_heap_stats` reporting that size),
  bit for bit equal (`extlib: <patch>: flat and placed renders equal`), and `p259g_two_boxes` given a heap 16 bytes below
  `pdlang_heap_size()` posts the heap's size once and counts 1 in `pdlang_ext_failed`; `p368a_tone` compiled with a
  `fiddle~` descriptor whose heap rules give 16 bytes (`--ext-path`), its start's check passed, posts `pdlang: fiddle~ heap
  full (<n> bytes requested), call abandoned` once and nothing else and counts 1 in `pdlang_ext_failed` and the refused
  allocation in `pdlang_heap_stats`, natively and under wasmtime (`extlib: p368a_tone <target> short constructor heap:
  ...`). Then `externals/test_extrt_two.c` links
  `p250_e_lrshiftbob` under `--symbol-prefix=a_`, `p259g_two_boxes` under `b_` and `p250_e_lrshiftbob` unprefixed with the
  native library and renders two ctxs of the last, one of each other, block by block in turn, among their starts a runtime
  state of the host's refused for a too-small object pool: each render equals its patch rendered alone (a process each)
  bit for bit, every ctx's `pdlang_ext_failed(ctx)` is 0 and its print hook got nothing, the refused state's failure and
  post are its own (`extlib: ctx <x> among four equals <y> alone`). Those patches are compiled by `PDLANG` (unset: the gates'
  debug build, `$CARGO_TARGET_DIR` or `$SCRATCH_DIR/pdlang_cargo_target`, `debug/pdlang`). The script's work files are in
  `<build>/extlib/check/`.
- **cyclone-ext and else-ext** (not legs of `full`): an externals library kept in its own repo (`docs/DESIGN-externals.md`
  2.10), one leg (`ci/run.sh`'s `ext_lib`) run with the repo's label, the variable it is mounted from and its pin file:
  `cyclone-ext` the repo `pdlang-cyclone`, `PDLANG_CYCLONE_SRC` (mounted read-only at `C_CYCLONE`, `/inputs/pdlang-cyclone`), `ci/cyclone.pin`;
  `else-ext` the repo `pdlang-else`, `PDLANG_ELSE_SRC` (at `C_ELSE`, `/inputs/pdlang-else`), `ci/else.pin`. Its scratch dir is
  `$SCRATCH_DIR/pdlang_<label>_ext`. Without the mount the leg fails with `<label>-ext: the <label> externals repo is not
  mounted: set <variable> ...`. The git tree of the mount's
  files, computed in a scratch git dir (an uncommitted change counts; a linked worktree's `.git` lies outside the mount), must
  be the one its pin file names, else it fails naming both trees; a change to the repo moves the pin. With
  `PDLANG_EXT_NO_PIN=1` (Inputs) that compare is skipped, the tree found printed with `the pin was not checked`, and the
  leg, after every other step below, ends with `<label>-ext: DRY (pin not checked)` and exit 4, so a change to the repo is
  tried before its pin moves; the leg's PASS needs the pin. Then: `make -C <repo>
  check PDLANG=<this tree> BIN=<the leg's debug pdlang> O=<scratch>` (the repo's provenance, its descriptors regenerated by
  `tests/tools/ext_descgen.py --manifest` and equal byte for byte to its `descriptors/`, its classes created in libpd with their
  descriptors' lets, `make check-parse`: each descriptor read by `BIN`, a one-box patch of its class compiled in libpd mode
  with `--ext-path=<repo>/descriptors`, failing with `check-parse: FAIL <class>: ...` for each class whose compile prints
  an `[ext-descriptor]` error (a descriptor the generator writes but pdlang refuses as malformed), its
  library for native, wasm32 and arm through `externals/build.sh --classes`, and `make check-suite`: its `tests/suite/`
  is what its `scripts/gen_suite.py` writes, and every class pdlang lowers is created by a row); then `make -C <repo> suite
  PDLANG=<this tree> BIN=<pdlang> O=<scratch>` with the golden cache and the tests leg's jobs: its `tests/suite` family
  (`tests/README.md` "Running another repository's rows") through `make -C tests validate check`, each of its
  `tests/pd`, `tests/signal` and `tests/lib` patches a `-libpd` and a `-pdlang` row, `exact` and `trace` against
  `golden/libpd-c/`, vanilla Pd running the repo's C (`ORACLE_C`), every compile with `--ext-path=<repo>/descriptors`; a
  `_refused_` probe a `refused` row and every other check below exact a line of its `tests/suite/deviations.tsv`; the
  `tests/lib` patches' `EXT_LIB` rows linked with a library of their classes alone (no runtime library: the object
  carries the runtime), native and wasm32 bit for bit, and for thumbv7em with the OWL flags, its `-emit-header`
  naming the setup symbols. It fails unless the log has a clean `check:` line. Last, the repo's first `tests/lib` patch
  by name, compiled without `--ext-path`, must be refused as `unknown object class '<class>'`, the first of its `#X obj`
  boxes whose class the repo's manifest lists (cyclone: `avg~` of `pextlib_a_avg_phasor.pd`; the compiler embeds none of
  the repo's classes); a repo with no `tests/lib` patch fails naming that. The cyclone repo's `make check` also runs its
  census (`census/ext_census.py`, `docs/EXTERNALS.md` there) and its classes through the runtime (`census/test_classes.py`).
  Probe rows of such a repo's classes, kept in scratch (a cases file `<s>/cases/<family>.mk`, its patches
  `<s>/patches/<family>/*.pd`, `<s>/dev.tsv` empty (`touch`) or their deviations), run as the leg runs the repo's rows,
  vs libpd running the repo's C in both pd modes, with no copy of either tree, from this tree's root:
  `PDLANG_ELSE_SRC="$(realpath ../pdlang-else)" ci/container.sh run make -C tests validate check CASES_DIR=<s>/cases
  PATCHES_DIR=<s>/patches DEVIATIONS=<s>/dev.tsv ROOT_DIR=/inputs/pdlang-else PDLANG=<debug pdlang> BUILD=<s>/b
  GOLDEN=<s>/g ROWS='<patterns>' -k` (cyclone: `PDLANG_CYCLONE_SRC` and `ROOT_DIR=/inputs/pdlang-cyclone`). `ROOT_DIR`
  is the repo's read-only mount, so the rows' `EXT_PATH`, `ORACLE_C` and `ORACLE_INC` name the repo's `descriptors`,
  `src/...` and includes as its own rows do; an `EXT_LIB.<row> := 1` row also gets its `-extlib` rows. A row whose
  native render aborts leaves `check` without its summary line: run it apart.
- **The vanilla inventory** (`crates/pdlang-front/data/vanilla-0.56-5.tsv`, no leg of its own): pdlang's result per mode
  for each probe of each box vanilla Pd 0.56-5 creates is a row of the tests leg (`tests/cases/vanilla.mk`,
  `tests/README.md` "Vanilla Pd's boxes"), and `make -C tests validate` holds the rows to the tsv and to
  `docs/VANILLA-SCOPE.md` (an excluded box refused in every mode, a deferred one never compiling, the page's names
  and counts the tsv's); `quick` fails when `docs/FORMS.md`'s "Vanilla Pd 0.56-5 objects" section is not the
  one `tests/tools/forms/vanilla.py --render` writes (`--render-check`). A change that moves a row measures it again:
  `ci/container.sh run python3 tests/tools/forms/vanilla.py --rows --pdlang <pdlang> --scratch <dir>` writes the rows
  (exit 1 when a result differs from the tsv); `ci/container.sh run python3 tests/tools/forms/vanilla.py --build --pdsrc
  <pure-data f009fd8d source> --pdlang <pdlang> --scratch <dir>` measures the tsv and the rows, then `vanilla.py
  --render` the FORMS.md section (a Pd source in the container's mounts: `AGENTS.md` section 6). The tsv's Pd columns (what
  libpd creates, its classes and ports) depend on the image's libpd alone: an image bump runs `--rows`, which fails
  when they moved.

## Compatibility modes

pdlang's default is `-fcompat=pdlang`. Every leg that compares pdlang with hvcc (the
render-ABI emits, sweep, tests (its hvcc goldens and `refused` rows, among them the `hvscope` rows),
fm, plib) passes `-fcompat=hvcc` explicitly. The legs against libpd pass
`-fcompat=<mode>` for each mode they cover: pdcheck and the pdref / plibpd / fmpd gates for each mode
of `PDREF_GATE_MODES` (one list in `ci/run.sh`; adding a mode is one word there), the other libpd
legs for `libpd` and `pdlang`. The `example` leg compiles with the default, as a user would.

## Sweep

`tests/tools/sweep.py` reads a corpus (`tests/corpus/corpus.txt`): one patch per line (`#` comments,
`<path> as <name>`, a trailing `@geom SR:BS:BLOCKS ...`) and
the `@anchors` directive (the `const TEST_*_PD` strings of `crates/pdlang-codegen/src/lower.rs` and
`crates/pdlang-front/src/pdparse.rs`). A missing or unsupported entry is a failing row, never
skipped. Per row: the native hvcc reference (`--n`, default 1) and the emcc hvcc reference
(`--emcc-n`, default 1), seed-pinned for `noise~`; native / wasm / ARM × mul / ctx candidates; SNR and
differing samples vs both oracles, fma count == hvcc's `__hv_fma_f` per target, no helper calls, no
fast-math, ARM hard-float link with no `.f64`. Other options: `--patches <files|dirs>`, `--select
<regex>`, `--no-emcc`, `--quick`, `--geom SR:BS:BLOCKS` (repeatable, default `48000:480:100`; a
non-default row is named `<name>@sr/bs/blocks`), `--ctx-partition LIST` (native ctx candidate only),
`--compare-bin <old pdlang>` (`.ll` + `.o` byte-identity of all 6 `render-emit-*` commands, old vs
`--bin`). That the SNR bar rejects a wrong candidate is `tests/tools/test_sweep.py`'s `SnrBar` (`quick`): a
planted row whose candidate is 0.1 % louder than its oracle must fail, its identity control must pass.

### Expected hard errors (`expect=error`)

A line ending in `expect=error` or `expect=error:/REGEX/` (REGEX runs to the last `/`, may contain
spaces, not `#`) has no oracle, no render and no `@geom` (a `@geom` on it is a failing row; so is any other `expect=` marker).
It passes iff every `render-emit-{mul,ctx}{,-wasm,-arm}` exits rc 15 with a non-empty stderr
diagnostic matching REGEX (`re.search`); rc 0, another rc or a non-matching diagnostic fails it.
With `--compare-bin` both binaries must refuse with rc 15 and the same diagnostic. hvcc mode's
expected refusals are not sweep rows but the compliance suite's `refused` rows
(`tests/cases/hvrefused.mk`, `tests/README.md`): when a change lifts one on purpose, its row and
`tests/deviations.tsv` line go (into a row that checks the output if it is now supported).

### Mono hvcc renders

pdlang's shims always write two channels per block; hvcc writes one buffer per `dac~` channel, so a
`dac~ 1` patch renders one channel in hvcc (read off the native hvcc render's length). For such a
row pdlang's left channel is scored against hvcc's channel and its right channel must be all +0.0
bits; any other value (`-0.0` included) is counted (`<mode>_xnz` in `rows.json`), added to the wasm
differing counts, and fails the row. These rows are listed in a `# mono rows` block.

### Inexact rows (report only)

The bar is the SNR (≥ 90 dB), so a row can pass with differing samples. After the table
sweep.py prints a `# inexact rows` block: every passing row with a non-zero pdlang-vs-hvcc
differing count (`natM.dN` / `natC.dN`, `wasmM` / `wasmC` `dE` / `dN`, the mono `xnz` counts), with
its SNRs; the `# rows=` line carries `inexact=N`. It never changes a row's status or an exit code.

### ARM `vfma` check

The `.ll` pdlang writes is pre-codegen IR, and the ARM backend folds an `llvm.fma.f32` whose three
operands are all literal constants. So the check is `vfma.f32` count == IR fma count − all-constant
IR fmas (`sweep.arm_fma_check`): every fma with an SSA operand must still give a `vfma.f32`, and an
extra `vfma` fails too.

## wasm oracle

`tests/tools/emcc_oracle.py` runs emcc directly inside the image (`PDLANG_CONTAINER=1` and `$EMCC`:
mode `direct`; the image's emcc cache is writable by any uid) and through `docker run
owlprogram:develop` on the host (mode `docker`). `EMCC_MODE=direct|docker` forces one. Both give
byte-identical hvcc renders.

## Committed refs

`pdlang_render.ll`, `pdlang_render_wasm.ll`, `pdlang_render_wasm.o`, `pdlang_render_arm.ll` and
`pdlang_render_arm.o` in `crates/pdlang-codegen/testdata/render-refs/` are the `-O0` render-ABI emits of hvcc's `test-osc.pd`
(`render-emit-mul{,-wasm,-arm} -fcompat=hvcc --host-receive-all -O0`; the refs pin the lowering's IR,
not the mid-end's). The codegen unit tests `render_refs_tests`
(`crates/pdlang-codegen/src/render_refs_tests.rs`, run by `quick`'s `cargo test`; alone:
`bash ci/test.sh render_refs`) build the patch with the command's calls and compare each byte for
byte. The native object is not committed: it is emitted for the host CPU, so its bytes depend on the
machine.

## Related tools

- `ci/container.sh run bash tests/tools/irdiff_mode.sh <mode> <base pdlang> <branch pdlang> [out] [--sel REGEX | --all]`:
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
  `<stem>.default-receive` (the marker `tests/tools/plibpd.py` honours): it is rendered under the default
  receive rule on both sides. `tests/tools/test_irdiff_mode.sh` (fake pdlang binaries, `quick`) checks these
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
  Two stderr filters (either form, any mode) apply to both sides before every stderr compare; IR and exit
  codes are compared as without them. `--drop-warning NAME` (repeatable, a `docs/CLI.md` "Warnings" name)
  drops that warning's diagnostic blocks (its `warning:` line holding `[-W<NAME>]`, source, caret and
  `note:` lines) and its share of the closing count lines: `<w> warning(s)[ and <e> error(s)] generated.`
  counts w less the dropped names' counts and the `note: <k> -W<name>, ...` line loses their entries (each
  line goes when nothing is left in it); the render kinds' unnamed `pdlang: warning:` lines are never
  dropped. `--drop-mode-help` drops the driver's `<file>: help: this patch builds with -fcompat=...` lines,
  the help under a refusal that another mode builds (a pd-mode lift adds one to a patch hvcc mode still
  refuses: its hvcc-mode irdiff reads `differing=0` with the flag). Each prints a closing line,
  `drop-warning <names>: identical-once-dropped=<k>` / `drop-mode-help: identical-once-dropped=<k>`: k of
  the identical comparisons whose stderr differed without that drop.
  `bash tests/tools/irdiff_mode.sh --tag [--sel REGEX
  | --all] PATCH...` prints only the tags (any host, no pdlang). `--modes A,B` compares two mode specs
  (`mode[+flag...]`) on one pdlang: a flag is `-f<flag>` (`hvcc+fast-math`), the inexact flags keep their
  name with the `f` optional (`pdlang+fmath=host` and `pdlang+math=host` are `-fmath=host`), as
  `tests/tools/inexact/leg.py` reads a spec; `--spec-flags SPEC...` prints a spec's flags (any host). See the
  script's header.
- `python3 tests/tools/mkprobe.py SPEC [-o OUT.pd]`: a probe `.pd` from a spec of labelled boxes and
  `LABEL:OUT -> LABEL:IN` connections, so no `#X connect` index is written by hand (an `#A` line below a box
  writes its data record, e.g. a `text define -k`'s contents or an `array` box's table, filled at load); it refuses an unknown label or a port past a
  known class's outlets / inlets. Format: `--help` and `tests/tools/README.md`; `tests/tools/test_mkprobe.py`
  (`quick`) checks it.
- `plib_report.py --show-diff` appends the differing descriptor and trace lines of each `descN` / `natH` DIFF row.
- `ci/container.sh run sh tests/tools/check_march_cpus.sh`: is `pdlang_codegen::X86_64_CPUS` (the `-march`
  list) the note the image's clang prints for an unknown x86_64 CPU? Prints each missing / extra name and
  exits 1 on any (2 outside the image, or when clang's version is not `llvm-config`'s); run it on an LLVM
  bump. `--self-test` (`quick`) also plants a missing and an extra name in a copy and expects both reported.
- `python3 tests/tools/inexact/tolerance.py REF.f32 CAND.f32 [--geom SR:BS:NBLK] [--limits FILE --kernel NAME...]`:
  two renders of one patch (pdref's `pd.f32` / `pdlang.f32` format) compared by tolerance, for the inexact build
  flags (`docs/DESIGN-inexact.md`): per channel SER, max absolute / relative error, pitch error in cents, phase,
  lag, spectrum and the magnitude-spectrum SER per window (phase-free: it holds over an oscillator's phase
  drift); with `--limits` (`tests/tools/inexact/limits.tsv`) a verdict, exit 1 on FAIL, 2 on bad input.
  Any host; `tests/tools/test_inexact.py` (`quick`) checks it.
- `PDLANG_OWLPROG_SRC=<OwlProgram> ci/container.sh run sh tests/tools/inexact/build_owl_hostmath.sh OUT`: the
  `-fmath=host` imports mapped to OwlProgram's kernels (`OUT/libowl_hostmath.a`, native), a call of each
  (`OUT/hostmath_check`) and the kernel accuracy table (`OUT/kernel_err`, TSV on stdout). Exit 1 when the
  checkout is not mounted.
