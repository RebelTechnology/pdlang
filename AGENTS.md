# pdlang — AGENTS.md

The project's standing context for anyone working in this repository. Every
Worker reads all of it. How to build, test and get a change accepted in more
detail: `CONTRIBUTING.md`; how a change is verified: `docs/JUDGING.md`.

## 1. What this project is

pdlang is a native, LLVM-backed compiler for Pure Data (`.pd`) patches, written in
Rust (inkwell), emitting native, wasm32 and Cortex-M (OWL) code from one IR in
place of hvcc's Python-to-C pipeline. "Correct" depends on the compatibility mode
(`-fcompat=`): `hvcc` matches hvcc's output, `libpd` matches vanilla Pd 0.56-5
(the libpd library) exactly, `pdlang` (the default from D1) is `libpd` mode with faster
kernels that are virtually indistinguishable from vanilla Pd, each listed in `docs/DESIGN-compat.md`.
Everything is measured by the SNR-cluster oracle, never assumed.

## 2. Goals and constraints (a summary; the loop repo's `GOALS.md` is authoritative)

- G1 parity: hvcc mode matches hvcc (>= 90 dB SNR cluster; libm bar for libm maths).
- G2 three targets from one IR: native, wasm32, Cortex-M (ARM: Workers emit and link; the operator runs the pedal, D6).
- G3 a real compiler: LLVM IR hot path, Rust parser; no Python or generated C in the shipping path.
- G4 hvcc mode no slower and no larger (`.text`) than hvcc; libpd / pdlang speed is tracked, not a bar.
- G5 maintainable and verifiable: gated, reproducible (pinned container), documented.
- G6 vanilla Pd compliance: every patch vanilla accepts, matching the libpd library in `libpd` / `pdlang` mode.
- C1 oracle per target and per mode, never bitwise (hvcc mode vs hvcc; `libpd` / `pdlang` mode vs the libpd library).
- C2 every change passes the gates. C3 hvcc-mode output moves only for a measured hvcc-parity fix.
- C4 no fast-math unless a kernel or the user's `-ffast-math` opts in. C5 never refuse a form forever because hvcc lacks it.
- C6 honesty: only measured results count; unknowns are reported as unknown.

## 3. Project rules

- The gates are the bar: a build or test you did not run is not done.
- Parity is measured per target as an SNR cluster (>= 90 dB, seeds pinned). In pdlang mode a deviation from libpd
  also needs spectrum and phase very close (`harness/pdref.py --spectrum`) and its row in `docs/DESIGN-compat.md`.
- Gate inputs (the probes, rows and expected outputs a gate or test reads) go under `harness/testdata/<topic>/`.
  Evidence (results, logs, measurements) goes in the loop's evidence dir, never the project tree, and is cited by path.
- A change that moves an object's status edits its row in `docs/STATUS.md` (protocol at its end) and regenerates
  `docs/OBJECTS.md` (`python3 harness/gen_objects.py > docs/OBJECTS.md`) in the same commit; `full` fails if they disagree.
- Diagnostics are an interface: do not change an existing error text unless the task says so. The driver follows clang conventions.
- Maths uses libm / LLVM intrinsics; never copy hvcc's approximations into a new kernel. No global fast-math.
- Every target is emitted through pdlang's own inkwell `TargetMachine`; clang only for non-DSP shims.
- Use your own `SCRATCH_DIR` (10km's `gate` sets it; parallel runs in one scratch collide). Builds and logs go there,
  never in the tree.
- `cargo fmt`, clippy with no warnings. Read logs through the gate summaries and `grep`, never `cat` a whole log.
- The backlog is the loop's open issues (`msm issue list`), summarised in the loop repo's `BACKLOG.md`; this repo has none.

## 4. Layout

- `ci/` — the gates and tools, all run in the pinned container (`ci/Dockerfile`, `ci/container.sh`): `gate.sh` (summary
  wrapper), `run.sh` (every tier), `test.sh`, `probe.sh`, `where.sh`. Tiers: `ci/README.md`.
- `crates/` — the compiler, a Cargo workspace (`Cargo.toml`, `rust-toolchain.toml` at the root). Start with `docs/DESIGN-modules.md`.
  - `crates/pdlang-front/src/` — the front end: `pdlex.rs`, `pdtree.rs`, `pdparse.rs`, `expr/`.
  - `crates/pdlang-control/src/` — the control layer, no LLVM: `control.rs` + `control/` (control schedule and run-time queue).
  - `crates/pdlang-codegen/src/` — `lower.rs` + `lower/` (IR lowering, kernels), `midend.rs` (the LLVM pass pipeline),
    `compile.rs` (load -> build -> verify and the object emit, shared by the driver's `render-emit-*` commands and the public driver).
  - `crates/pdlang-driver/src/` — the command-line driver (lib `pdlang_driver`: `lib.rs`, `driver/`; the clang-style CLI,
    the `render-emit-*` / `dev` commands and `main_entry`).
- `src/` — the root crate `pdlang`: `lib.rs` re-exports the member crates' modules under their old paths (`pdlang::lower`,
  `pdlang::control`, ...), `main.rs` is only the thin `pdlang` binary that forwards to the driver, plus one test module.
- `harness/` — parity harness against hvcc and libpd (`harness.py`, `sweep.py`, `pdref.py`, `pdcheck.py`, `bench_pd.py`), corpora
  (`corpus*.txt`), models, C shims; `harness/testdata/` holds the gate inputs (probes, rows, expected outputs, committed
  references). Earlier evidence is history: `git show 35ea9b65:harness/evidence/<path>`.
- `docs/` — `STATUS.md` (scoreboard), `CLI.md`, `USER-GUIDE.md`, `STATE-ABI.md`, `ARCHITECTURE.md` (the measured architecture,
  the target layering and the ranked refactor steps, M8), `DESIGN-*.md`, `RESEARCH-*.md`, `BENCH.md`,
  `OWL-PROFILING.md` (every OWL pedal measurement and Cortex-M4 estimate), `TOOLCHAIN.md`.
- `examples/` — a C host for a compiled patch; the user guide's commands are checked against it.
- `devx/` — the developer-experience suite (report-only).

## 5. Build and test

Run every command from the root of your worktree, with `SCRATCH_DIR` set to your own scratch directory. Needs docker and
bash. The inputs have no host defaults (`ci/container.sh` top, `ci/README.md` "Inputs"): `PDLANG_HVCC_SRC` (the hvcc
checkout) is required, and `PDLANG_REFCACHE_DIR` (the hvcc reference store) unless `PDLANG_REFCACHE=off`;
`PDLANG_FM_SRC` / `PDLANG_PLIB_SRC` (FascinationMachine, the OWL patch library) unset means not mounted, and the legs
that need them say so. `harness/pd_src.sh` keeps Pd's source in `pure-data-f009fd8d` beside `$PDLANG_REFCACHE_DIR`
unless `PDLANG_PD_SRC` is set. Inside the container every input is at a fixed mount point (`ci/container.sh`'s `C_*`
values), which the corpus files and baselines name.

| Need | Command | Cost |
|---|---|---|
| The quick gate (run before you report done); it does NOT build the debug `pdlang` a probe or pdref run needs | `bash ci/gate.sh quick` | ~1 min (48 s measured, cold scratch) |
| The debug / release `pdlang` (into `$SCRATCH_DIR/pdlang_cargo_target/{debug,release}/pdlang`, the gates' target dir, unless you set `CARGO_TARGET_DIR`; cycle 133) | `ci/container.sh run cargo build [--release]` | seconds warm; ~15 s for a release build into an empty target dir (cycle 133) |
| The full gate (the Curator runs it; you only if your DoD asks) | `bash ci/gate.sh full` | ~11 min warm, more cold |
| Unit tests, failures only; a filter that matches no test prints `error: no test matched` and exits 4 (cycle 157) | `bash ci/test.sh [filter]` | under a minute warm |
| pdlang vs hvcc on a few patches, native + wasm | `bash ci/probe.sh <rows-file \| patch.pd>...` | seconds to minutes |
| pdlang vs vanilla Pd (libpd), gated per mode since D1 (`full`'s pdref leg vs `harness/baselines/pdref-pd.json`); alone, with per-mode JSON under `$SCRATCH_DIR/pdlang_pdref_gate/` | `bash ci/gate.sh pdref-gate` | ~3 min with a cargo build, 10-12 s per mode warm (cycle 132 w2) |
| One row's every channel, for still-low and listed rows (the summary bands by the worst channel) | `python3 harness/pdref_baseline.py --baseline <B.json> --current <C.json> --mode <mode> --list-still-low` | seconds |
| pdlang vs vanilla Pd, a report (no verdict) on any rows or mode | `bash ci/gate.sh pdref [--pdlang-arg=-fcompat=<mode>] [--rows FILE]` | long on the whole corpus (not timed here); `--rows` for a subset |
| libpd-mode crash check | `bash ci/gate.sh pdcheck` | minutes (not timed here) |
| Benchmark (a number, not a gate) | `bash ci/gate.sh bench` | minutes (not timed here) |
| A mode's IR unchanged vs the base (base and branch pdlang built first; the base is the commit your task branch was rebased on) or, on ONE pdlang, mode spec A's IR vs B's (`mode[+flag...]`, `hvcc+fast-math` = `-fcompat=hvcc -ffast-math`; a flag skips the render kinds, counted `skipped=`). `--base-tree DIR` (one-mode form; DIR = a worktree of the base commit) marks the rows DIR lacks as new: their DIFF lines end `tag=new`, a `base-tree DIR: new-rows=<n> differing-new=<k> differing-outside-new=<m>` line follows the summary, and the exit is 0 iff m=0; a task that adds probes states its DoD as `differing-outside-new=0` | `ci/container.sh run bash harness/irdiff_mode.sh <mode> <base> <branch> [out] [--sel 'cpole~\|rpole~' \| --all] [--base-tree DIR]`; `... irdiff_mode.sh --modes <A>,<B> <pdlang> [out] [--sel ... \| --all]` | release builds, hvcc mode (cycle 124, 4 runs at once): ~12 min default rows, ~27 min `--all`; debug builds ~8x slower |
| Which differing rows hold a selected object: every DIFF line's `tag=own\|abs\|none`, grouped after the summary; the tags alone. A name matches after an optional library prefix (`--sel popmenu` selects `else/popmenu`) | `bash harness/irdiff_mode.sh --tag [--sel REGEX \| --all] PATCH...` | seconds, any host |
| Write a probe `.pd` from a spec (`LABEL: obj TEXT [@X,Y]` per box, `#A RECORD` below a box for its data record, e.g. a `text define -k`'s contents; `LABEL: array NAME SIZE` for a table, its `#A 0 v...` filling it at load; `LABEL:OUT -> LABEL:IN` per wire), never `#X connect` by hand; errors name an unknown label or a port past a known class's outlets / inlets. The section 6 probe rules still hold | `python3 harness/mkprobe.py SPEC -o p<topic>_x.pd` (format: `--help`) | instant, any host |
| The differing descriptor and trace lines of each `descN` / `natH` DIFF row of the plib report (the row lines unchanged) | `bash ci/gate.sh plib --show-diff [--only <seo>]` | as the report (all 70 rows ~90 s, store warm) |
| The `-march` CPU list (`pdlang_codegen::X86_64_CPUS`) vs the image clang's note for an unknown x86_64 CPU; run it on an LLVM bump (exit 1 names each missing / extra CPU) | `ci/container.sh run sh harness/check_march_cpus.sh [--self-test]` | ~1 s in the image |
| A run-time queue refusal's own reason: `render-emit-ctx` on a queue-only probe reports only the static schedule's refusal | `ci/container.sh run <pdlang> dev queue-diag <file.pd> [--random-seed s1,..] [-fcompat=<mode>] [--all]` (prints `queue: OK ...` or the refusal) | ~1 s (debug build, a 21-box probe) |
| hvcc-mode print / host-send traces on an event list: hvcc's own build and pdlang's, each line-exact vs a hand-written golden (`ci/probe.sh` compares audio only) | `ci/container.sh run python3 harness/param_vectors.py --pdlang <pdlang> --probe <p.pd>...` (`<p>.events.txt`, `<p>.golden.txt` beside it; `--help`) | not timed here |
| Pin a pd-mode cause with a Pd-equivalent variant: base vs edited copy (spec format: `python3 harness/variants.py --help`), SNR only when Pd's render + trace are unchanged | `bash ci/gate.sh variants harness/variant-specs/<spec>.py...` (`sh harness/variant-specs/run.sh TAG [SPEC...]` keeps the result lines in `harness/variant-specs/logs/`) | seconds warm (cycle 131: 2 library specs x 2 modes 8 s, cargo warm; 20 s with a first cargo build in a fresh target) |
| Where an object is handled | `bash ci/where.sh <object>` | seconds |
| A shell in the build container | `ci/container.sh shell` | — |

## 6. Working rules

Builds and container runs:
- Run each long measurement (an irdiff, mutants, coverage, a gate) in the foreground within one turn, one command under 30 min,
  and commit its log before the next step: a background run ends with the wake and its scratch is reclaimed.
  A run that must go detached (longer than one tool call) is awaited with `sh ci/waitrc.sh <log>.rc [seconds]`: it prints the `.rc` code and exits with it (3 on timeout: run it again).
- Every cargo build and gate run of a worktree sets its own `CARGO_TARGET_DIR` (e.g. `$SCRATCH_DIR/t_<worktree-name>`),
  never a shared one: test binaries keep the `CARGO_MANIFEST_DIR` of the worktree that built them.
- A probe runner on the debug `pdlang` needs `ci/container.sh run cargo build` (or `bash ci/gate.sh pdref-gate`) first: `quick` does not build it.
- A base build sets its target dir from a separate variable (zsh expands `A=x B=$A cmd` with the new `A`;
  the base is the commit your task branch was rebased on, `git merge-base HEAD <your task's base branch>`,
  or the parent of your first commit, checked out in a separate worktree):
  `T=$SCRATCH_DIR/base_target` on its own line, then `CARGO_TARGET_DIR=$T ci/container.sh run cargo build --release`
  from the base worktree. `ci/container.sh` mounts the worktree of the current directory, not the one the script
  lives in: run it from inside the worktree you mean to build.
- A container mounts its worktree and its `SCRATCH_DIR` (plus the read-only hvcc / library checkouts and the reference store):
  every input, json, work and `CARGO_TARGET_DIR` path of a run lies in the first two. A run that reads binaries from several
  builds uses one `SCRATCH_DIR` with a sub-dir per build.
- Image-only scripts (e.g. `harness/irdiff_mode.sh`) run as `ci/container.sh run ...`; inside the image `PDLANG_CONTAINER=1`.
- `irdiff_mode.sh` compares release builds (~12 min; debug ~2 h) and its evidence keeps the whole log. A change with no `src/**` or
  `crates/**` change skips the hvcc irdiff and names the gate leg that runs its changed harness code.
- An irdiff reads COPIES of the base and branch release binaries in your scratch (`cp .../release/pdlang
  $SCRATCH_DIR/pdlang_<name>` first): a later release rebuild changes the default-path binary mid-run (cycle 147 w2 lost ~15 min).
- `ci/container.sh` caps cargo's parallel jobs in your container runs: when `$SCRATCH_DIR/cargo_home/config.toml` is missing
  it writes one holding `[build]` / `jobs = ${PDLANG_CARGO_JOBS:-4}` (cycle 163); set `PDLANG_CARGO_JOBS` on a fresh scratch (or edit
  the file, which is never overwritten) to change it. It is scratch, never committed.
- `ci/container.sh run cargo fmt` is always allowed.
- A patch to a file another worker owns is made in a detached worktree under your own scratch (`git worktree add --detach <dir> HEAD`,
  `git worktree remove` afterwards), never by editing your worktree while a gate runs there.

References and parity:
- Pd 0.56-5's source is at the path `sh harness/pd_src.sh` prints (downloaded and sha256-checked once); cite its files as `src/<file>.c` at f009fd8d.
- `harness/forms/vanilla.py --build` needs a Pd source inside the container's mounts: get one with
  `PDLANG_PD_SRC=$SCRATCH_DIR/pdsrc sh harness/pd_src.sh` and pass it as `--pdsrc` (cycle 165 w1).
- A Pd kernel's reference is the `-ffast-math` `/opt/libpd/lib/libpd.a` in the image:
  `ci/container.sh run sh -c 'ar x /opt/libpd/lib/libpd.a <obj>.o && objdump -d <obj>.o'`.
- ACID_Groovebox compiles in hvcc mode with no seed option (the default seeds); the bench and llvm-tools scripts
  pass explicit seeds, `--random-seed=1,2,3 --noise-seed=1,2`. A bench checksum is not a whole-patch output proof.
- A pd-mode kernel change checks `bash ci/gate.sh plibpd-gate` (`harness/plibpd.py --baseline`, both pd modes), and stops
  blocked with a fallen row pinned (fallen: a gated row, or a row that was >= 90 dB, now below it). Never retake a baseline to hide a fall.
- A change that adds pd-mode queue cells runs `bash ci/gate.sh fmpd-gate` right after its first queue change.
- hvcc's test patches are in the hvcc checkout's `tests/pd` (`HVCC_TESTS` in `harness/bench_pd.py`); never search the whole filesystem (`find /`).

Tests, probes and evidence:
- "A test fails on the old code" is checked in a detached worktree of the parent commit (`git worktree add --detach <dir> <parent>`,
  `git worktree remove` afterwards), never by editing and reverting in place. When the test touches a struct field the change
  adds, apply only the test-side diff there, with the new field removed by hand (`35ea9b65:harness/evidence/vdfloat-cycle139/parent-tests.diff`).
- Unit-test modules are declared in `crates/pdlang-codegen/src/lower.rs` / `crates/pdlang-control/src/control.rs` (shared files):
  a change that does not own them declares its test module from a file it owns (e.g. `crates/pdlang-codegen/src/lower/delay.rs`
  declares the tests in `crates/pdlang-codegen/src/lower/delay/`).
- A probe, rows file or expected output a gate or test reads goes under `harness/testdata/<topic>/`; the results, logs and
  measurements of a run go in the loop's evidence dir, never the tree.
- A runner under `harness/testdata/` that writes beside itself is not re-run by a later change: call the underlying runner
  with output in your scratch.
- Name a probe file with a prefix (`p<topic>_....pd`), never after an object: a probe dir is an abstraction search path, so `pow.pd`
  shadows `pow` for every other probe.
- A static-path probe needs an idle `[r pin]` and a `[*~ 0]` carrier (template: `harness/testdata/pdmtof-cycle127/gen_probes.py`).
  The lowering folds `*~ 0` and drops what feeds only it: a probe that checks the code emitted upstream of the
  carrier also wires that code to `dac~` another way.
  A loadbang-only `line -> sig~` or an `env~ -> sig~` probe is refused by the static route although the queue builds it
  (`dev queue-diag`: `queue: OK`). An unconnected `[r pin]` does not send either to the queue; `[r pin] -> [print]` sends the
  `line` probe, and only an `[r pin]` that feeds a `sig~` (the probe's own or another) sends the `env~` probe, in both pd
  modes (measured: the loop repo's `evidence/cycle201/w3-owlharn/rpin/`).
- A probe that must be line-exact vs libpd (`harness/plibpd.py`'s trace) must not make Pd post an error: Pd's console
  posts enter the trace like a [print] line, and only the by-value compare drops them.
- `harness/plibpd.py` renders 94 host blocks of 512 frames at 48 kHz (`HOST`, `NBLK`: 48128 frames), so a hand-written
  `.events.txt` must cover that length or the run fails with "length mismatch".
- A `docs/STATUS.md` row fits 160 characters.
- A unit test's expected value for a libm call the JIT makes is the image's glibc value, pinned as bits: Rust's own
  `f32` / `f64` maths (e.g. `cbrt`) is not glibc's and can differ by an ulp (`crates/pdlang-codegen/src/lower/fexpr_pd_cycle142_tests.rs`,
  `each_sample_is_typed_as_pds_control_expr`).
