# pdlang — AGENTS.md

The project's standing context for anyone working in this repository: read all
of it before a change. How to build, test and get a change accepted in more
detail: `CONTRIBUTING.md`.

## 1. What this project is

pdlang is a native, LLVM-backed compiler for Pure Data (`.pd`) patches, written in
Rust (inkwell), emitting native, wasm32 and Cortex-M (OWL) code from one IR in
place of hvcc's Python-to-C pipeline. "Correct" depends on the compatibility mode
(`-fcompat=`): `hvcc` matches hvcc's output, `libpd` matches vanilla Pd 0.56-5
(the libpd library) exactly, `pdlang` (the default mode) is `libpd` mode with faster
kernels that are virtually indistinguishable from vanilla Pd, each listed in `docs/DESIGN-compat.md`.
Everything is measured by the SNR-cluster oracle, never assumed.

## 2. Goals and constraints

- Parity: hvcc mode matches hvcc (>= 90 dB SNR cluster; libm bar for libm maths).
- Three targets from one IR: native, wasm32, Cortex-M (ARM: a change emits and links the Cortex-M build; no one runs hardware in a change, device runs are separate).
- A real compiler: LLVM IR hot path, Rust parser; no Python or generated C in the shipping path.
- hvcc mode no slower and no larger (`.text`) than hvcc; libpd / pdlang speed is tracked, not a bar.
- Maintainable and verifiable: gated, reproducible (pinned container), documented.
- Vanilla Pd compliance: every patch vanilla accepts, matching the libpd library in `libpd` / `pdlang` mode.
- Oracle per target and per mode, never bitwise (hvcc mode vs hvcc; `libpd` / `pdlang` mode vs the libpd library).
- Every change passes the gates. hvcc-mode output moves only for a measured hvcc-parity fix.
- No fast-math unless a kernel or the user's `-ffast-math` opts in. Never refuse a form forever because hvcc lacks it.
- Honesty: only measured results count; unknowns are reported as unknown.

## 3. Project rules

- The gates are the bar: a build or test you did not run is not done.
- Parity is measured per target as an SNR cluster (>= 90 dB, seeds pinned). In pdlang mode a deviation from libpd
  also needs spectrum and phase very close (`tests/tools/pdref.py --spectrum`) and its row in `docs/DESIGN-compat.md`.
- A unit test's fixtures (the probes, dumps and expected outputs only `cargo test` reads) live in its crate's
  `crates/<crate>/testdata/<topic>/`; `harness/testdata/<topic>/` holds only what a corpus, gate leg, self-test or
  the `pdref` tier reads (`docs/DESIGN-suite-legs.md` 7.3, 7.4). Evidence (results, logs, measurements) goes outside the project tree (never committed), cited by path.
- A change that moves an object's status edits its row in `docs/STATUS.md` (protocol at its end) and regenerates
  `docs/OBJECTS.md` (`python3 tests/tools/gen_objects.py > docs/OBJECTS.md`) in the same commit; `full` fails if they disagree.
- Diagnostics are an interface: do not change an existing error text unless the task says so. The driver follows clang conventions.
- Maths uses libm / LLVM intrinsics; never copy hvcc's approximations into a new kernel. No global fast-math.
- Every target is emitted through pdlang's own inkwell `TargetMachine`; clang only for non-DSP shims.
- Use your own `SCRATCH_DIR` (10km's `gate` sets it; parallel runs in one scratch collide). Builds and logs go there,
  never in the tree.
- Comments and doc comments describe the current code: no references to the process that produced the code (development iterations, agents' roles and task names, planning ids, planning documents and evidence) and no change history; review rejects a diff that adds them. The quick tier's `ci/commentlint.py` fails on the process references it can tell from the text (its docstring lists them and the files it skips).
- The same holds for every file outside `ci/` and this file, not only comments: docs, test data notes, help and report strings name no part of the development process (its gates, sessions, roles, planning ids, cycle or issue numbers, evidence paths). Nothing cites a commit hash of this repository (name a build or a measurement in plain words: "an earlier tree", the date) or a path that is gone from the tree; outside commits (Pd, hvcc, a pinned library) are cited by their own hash. The quick tier's `ci/publint.py` fails on what it can tell of this (a commit-like hash that is no listed outside commit or pin, a gone `harness/` path, the process's vocabulary; its docstring has the rules and the reasons of what it skips).
- No file names a machine's own paths: inputs are named by their variable (`$PDLANG_HVCC_SRC/...`) and mounted under `/inputs` in the container; the quick tier's `ci/hostpathlint.py` fails on a home directory path (`/home/<name>` followed by a slash, a quote, a backquote, whitespace or the line end; its docstring has the rule).
- `cargo fmt`, clippy with no warnings. Read logs through the gate summaries and `grep`, never `cat` a whole log.

## 4. Layout

- `ci/` — the gates and tools, all run in the pinned container (`ci/Dockerfile`, `ci/container.sh`): `gate.sh` (summary
  wrapper), `run.sh` (every tier), `test.sh`, `probe.sh`, `where.sh`. Tiers: `ci/README.md`.
- `crates/` — the compiler, a Cargo workspace (`Cargo.toml`, `rust-toolchain.toml` at the root). Start with `docs/DESIGN-modules.md`.
  - `crates/pdlang-front/src/` — the front end: `compat.rs` (the mode and `ModeRules`), `pdlex.rs`, `pdtree.rs`, `pdparse.rs`, `expr/`.
  - `crates/pdlang-control/src/` — the control layer, no LLVM: `control.rs` + `control/` (control schedule and run-time queue).
  - `crates/pdlang-codegen/src/` — `lower.rs` + `lower/` (IR lowering, kernels), `midend.rs` (the LLVM pass pipeline),
    `compile.rs` (load -> build -> verify and the object emit, shared by the driver's `render-emit-*` commands and the public driver).
  - `crates/pdlang-driver/src/` — the command-line driver (lib `pdlang_driver`: `lib.rs`, `driver/`; the clang-style CLI,
    the `render-emit-*` / `dev` commands and `main_entry`).
- `src/` — the root crate `pdlang`: `lib.rs` re-exports the member crates' modules under their old paths (`pdlang::lower`,
  `pdlang::control`, ...), `main.rs` is only the thin `pdlang` binary that forwards to the driver, plus one test module.
- `harness/` — parity harness against hvcc and libpd (`harness.py`, `sweep.py`, `pdref.py`, `pdcheck.py`), corpora
  (`corpus*.txt`), models, C shims; `harness/testdata/` holds only the inputs a corpus, gate leg, self-test or the `pdref`
  tier reads (probes, rows, expected outputs, committed references); a unit test's fixtures are in its crate's
  `testdata/` (section 3). The measuring tools no gate, test or command here runs (the soft-double and loop censuses,
  the OWL device test kit, hvcc's OWL reference script) are kept outside this repository (in the loop repo's
  `pdlang-tools/harness/`); a doc or comment names such a tool in plain words (what it is, what it measured, that it is
  kept outside this repository), never by a path, and keeps the measurement it gave.
- `docs/` — `STATUS.md` (scoreboard), `CLI.md`, `USER-GUIDE.md`, `STATE-ABI.md`, `ARCHITECTURE.md` (the measured architecture,
  the target layering and the ranked refactor steps), `DESIGN-*.md`, `RESEARCH-*.md`, `BENCH.md`,
  `OWL-PROFILING.md` (every OWL pedal measurement and Cortex-M4 estimate), `TOOLCHAIN.md`.
- `examples/` — a C host for a compiled patch; the user guide's commands are checked against it.
- `devx/` — the developer-experience suite (report-only).
- `research/` — spike build recipes outside every gate: `wasm-compiler/` builds the compiler as a wasm32 module (`docs/RESEARCH-wasm-compiler.md`), `extrt-embed/` links the C externals runtime's bitcode into a patch's module (`docs/DESIGN-extrt-host.md` "E7, measured").

## 5. Build and test

Run every command from the root of your worktree, with `SCRATCH_DIR` set to your own scratch directory: export it in every
tool call (a `cd` resets the shell; `ci/container.sh` stops with the `SCRATCH_DIR` message without it). `SCRATCH_DIR` is an
absolute path without `..`: a `<worktree>/../scratch` fails a driver unit test and a base build. Keep the spelling 10km's `gate`
sets (do not `realpath` it); a path spelt through a symlink the other way (`/a/home/u/...` for `/home/u/...`) works too:
`ci/container.sh` mounts the worktree and the scratch at both spellings and re-spells such a `CARGO_TARGET_DIR` under
`SCRATCH_DIR`'s, with a note (`ci/README.md` "Inputs"). Needs docker and bash. The inputs have no host defaults (`ci/container.sh` top, `ci/README.md` "Inputs"): `PDLANG_HVCC_SRC` (the hvcc
checkout) is required, and `PDLANG_REFCACHE_DIR` (the hvcc reference store) unless `PDLANG_REFCACHE=off`;
`PDLANG_FM_SRC` / `PDLANG_PLIB_SRC` (FascinationMachine, the OWL patch library) unset: not mounted (their legs say so). `tests/tools/pd_src.sh` keeps Pd's source in `pure-data-f009fd8d` beside `$PDLANG_REFCACHE_DIR` unless
`PDLANG_PD_SRC` is set. In the container every input has a fixed mount point under `/inputs` (`ci/container.sh`'s `C_*`) and its
variable names it; the corpus files and baselines name an input's files as `$NAME/...`.

| Need | Command | Cost |
|---|---|---|
| The quick gate (run before you report done); it does NOT build the debug `pdlang` a probe runner or pdref needs (`ci/container.sh run cargo build` or `pdref-gate` first) | `bash ci/gate.sh quick` | ~1 min |
| The debug / release `pdlang` (into `$SCRATCH_DIR/pdlang_cargo_target/{debug,release}/pdlang`, the gates' target dir, unless you set `CARGO_TARGET_DIR`) | `ci/container.sh run cargo build [--release]` | seconds warm; ~15 s for a release build into an empty target dir |
| The full gate (the reviewer runs it; you only if your DoD asks) | `bash ci/gate.sh full` | ~11 min warm |
| The compliance test suite (`tests/README.md`): every row's checks (`check`, exit 1 on a FAIL; also the gate tier `bash ci/gate.sh tests`, a leg of `full`; every row renders natively, and each hvcc-golden row also runs as `<row>-wasm32`, pdlang's wasm32 build linked with `tests/host.c` by wasi-sdk's clang and run under wasmtime against the same golden, and `<row>-thumbv7em`, its thumbv7em build linked by `arm-none-eabi-gcc`, never run, the check `link`; `golden-wasm-check`: each hvcc golden against hvcc's emcc build under wasmtime), one check on one row printed (`try`), behaviour and code coverage (`coverage`, or `coverage-behaviour` / `coverage-code`; `coverage-code` also writes `$BUILD/cov/pdlang.lcov` for `tests/tools/coverage.py covdiff`) | `ci/container.sh run make -C tests validate check GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE" ROWS='<pattern> ...' PDLANG=<pdlang> BUILD=$SCRATCH_DIR/tb GOLDEN=$SCRATCH_DIR/tg -j4` (the gate's golden cache, `tests/README.md` "Golden cache": without it every golden renders again, 85-90 min for the whole suite under load; `ROWS='p301* %-hvcc'`: only the rows matching one of the shell patterns, and their goldens: name the rows your change touches, the full gate runs the rest; a whole-suite run, or one of a `-fmathowl` / `-fsingleowl` row, also passes `OWL_HOSTMATH=$SCRATCH_DIR/owlmap/libowl_hostmath.a`, the OWL map built first by `PDLANG_OWLPROG_SRC=<OwlProgram checkout> ci/container.sh run sh tests/tools/inexact/build_owl_hostmath.sh $SCRATCH_DIR/owlmap`, as `ci/run.sh tests` does: without it those rows fail, each naming OWL_HOSTMATH); `... make -C tests try ROW=<row> CHECK="<check> [args]" [REF=<file.out>] GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE" PDLANG=... BUILD=... GOLDEN=...` (the golden cache here too, or the row's golden renders again) (REF: default the row's libpd golden; GOLDEN is the goldens' dir); `... make -C tests coverage BUILD=... GOLDEN=...` (Pd's source: `tests/README.md`) | check: seconds; coverage-code: ~30 s instrumented build, then the rows |
| One row's check by hand on outputs you have (a row's dB vs its golden; the arguments as its line in `tests/cases/`): prints `<row> <check>: PASS\|FAIL <measured> ...` and writes no file; `RESULTS=<dir>` writes `<dir>/<row>.<check>` instead | `python3 tests/checks/snr <row> $SCRATCH_DIR/tb/<row>.out $SCRATCH_DIR/tg/libpd/<patch>.out <dB>` (any `tests/checks/` script; a threshold of 0 prints the measured dB) | instant, any host |
| Unit tests, failures only; several filters run the tests matching any of them in one cargo run (passed after `--`, so cargo options such as `--lib` / `-p PKG` still go first); a filter that matches no test prints `error: no test matched '<filter>'` and exits 4 | `bash ci/test.sh [cargo options] [filter...] [-- test-binary args]` | under a minute warm |
| pdlang vs hvcc on a few patches, native + wasm | `bash ci/probe.sh <rows-file \| patch.pd>...` | seconds to minutes |
| pdlang vs vanilla Pd (libpd), gated per mode (`full`'s pdref leg vs `tests/baselines/pdref-pd.json`); alone, per-mode JSON under `$SCRATCH_DIR/pdlang_pdref_gate/` | `bash ci/gate.sh pdref-gate` | ~3 min with a cargo build, 10-12 s per mode warm |
| One row's every channel, for still-low rows (the summary bands by the worst channel) | `python3 tests/tools/pdref_baseline.py --baseline <B.json> --current <C.json> --mode <mode> --list-still-low` | seconds |
| pdlang vs vanilla Pd, a report (no verdict) on any rows or mode | `bash ci/gate.sh pdref [--pdlang-arg=-fcompat=<mode>] [--rows FILE]` | long on the whole corpus; `--rows` for a subset |
| libpd-mode crash check | `bash ci/gate.sh pdcheck` | minutes |
| Benchmark (a number, not a gate; the benchmark scripts, mounted from `PDLANG_BENCH_SRC`: the project does not ship them, `ci/README.md` "Inputs") | `PDLANG_BENCH_SRC=<bench scripts dir> bash ci/gate.sh bench` | minutes |
| A mode's IR unchanged vs the base (both pdlang built first) or, on ONE pdlang, mode spec A's IR vs B's (`mode[+flag...]`, `hvcc+fast-math` = `-fcompat=hvcc -ffast-math`; a flag skips the render kinds, counted `skipped=`). IR equal once each function's local value names are renumbered (LLVM names new values differently run to run) is identical, counted `same-names=`; the summary's last count, `stderr-only=<k>`, is the differing comparisons whose IR and exit code are equal (only stderr differs); a row with a `<stem>.default-receive` marker renders without `--host-receive-all`, as plibpd builds it. The rows include the compliance suite's (`tests/tools/irrows.py`: each patch a `tests/cases/*.mk` row names, once, as `tests/patches/<family>/<patch>.pd`, when its rows run in the mode compared; no abstraction), compared on the driver kinds only (`drv`, `arm`) with `tests/tools/render.sh`'s flags (its receive rule, `--ext-path`; a `sigexpr` / `soundfiler` row from the suite's tap / sf copy); a `suite: rows=<k> comparisons=<c> differing=<d>` line follows the summary. `--base-tree DIR` (one-mode form; a worktree of the base commit) marks the rows DIR lacks as new (`tag=new`), each listed and compared whatever `--sel` or the default selection (a new suite or probe row holding no selected class included); a `base-tree DIR: new-rows=<n> differing-new=<k> differing-outside-new=<m>` line follows the summary, exit 0 iff m=0: a task that adds probes states its DoD as `differing-outside-new=0`. `--allow-lift` (with `--base-tree`, never hvcc mode) also marks a comparison the base refused and the branch compiles as `tag=lifted` and counts it apart, and a comparison both sides refuse with the same non-zero exit code and IR but another stderr (the refusal moved to the next refused box) as `tag=moved`, its DIFF line followed by each side's first `error:` line (`... differing-new=<k> lifted=<l> moved=<j> differing-outside-new=<m>`; a row the branch newly refuses, or refuses with another exit code, stays in m): only a task that lowers a refused form expects any, and its lifted and moved rows are read, not skipped. Either form: `--keep-names` also writes each side's `-O0` driver IR with the lowering's value names to `<out>/names/<key>.{base,new}.ll` for a census by IR shape (compared with nothing; the counts do not change; a `keep-names` line follows); `--drop-warning NAME` (repeatable, a docs/CLI.md "Warnings" name) drops that warning's diagnostic blocks (its `warning:` line, source and caret lines, `note:` lines, holding `[-W<NAME>]`) and its share of the closing count lines (`<w> warning(s)[ and <e> error(s)] generated.` less the dropped counts, the `note: <k> -W<name>, ...` line without their entries) from both sides' stderr before the compare, the render kinds' unnamed `pdlang: warning:` lines never (`drop-warning <names>: identical-once-dropped=<k>` follows); `--drop-mode-help` (either form, any mode) drops the driver's `<file>: help: this patch builds with -fcompat=...` lines from both sides' stderr (`drop-mode-help: identical-once-dropped=<k>` follows): a pd-mode lift's hvcc-mode irdiff states its DoD as `differing=0` with it; `--base-arg ARG` / `--branch-arg ARG` (either form, repeatable) pass ARG to only that side's driver kinds (drv, arm), the render kinds skipped (`skipped=<n>` in the summary; a `side-args:` line follows the suite line) | `ci/container.sh run bash tests/tools/irdiff_mode.sh <mode> <base> <branch> [out] [--sel 'cpole~\|rpole~' \| --all] [--base-tree DIR [--allow-lift]] [--keep-names] [--drop-warning NAME]... [--drop-mode-help] [--base-arg ARG]... [--branch-arg ARG]...`; `... irdiff_mode.sh --modes <A>,<B> <pdlang> [out] [--sel ... \| --all] [--keep-names] [--drop-warning NAME]... [--drop-mode-help] [--base-arg ARG]... [--branch-arg ARG]...` | release builds, hvcc mode: ~12 min default rows, ~27 min `--all` |
| Which differing rows hold a selected object: the tags (`tag=own\|abs\|none`) alone. A name matches after an optional library prefix (`--sel popmenu` selects `else/popmenu`) | `bash tests/tools/irdiff_mode.sh --tag [--sel REGEX \| --all] PATCH...` | seconds, any host |
| Write a probe `.pd` from a spec (`LABEL: obj TEXT [@X,Y]` per box, `#A RECORD` below a box for its data record, e.g. a `text define -k`'s contents; `LABEL: array NAME SIZE` for a table, its `#A 0 v...` filling it at load; `LABEL: sub NAME [ARGS] {` ... `}` for a `[pd NAME]` sub-patch with its own boxes and wires inside, nested blocks allowed, its `inlet` / `inlet~` / `outlet` / `outlet~` boxes its ports in Pd's order (by x, equal x in reverse file order), a port also named by that box's label (`s:in2`); `LABEL:OUT -> LABEL:IN` per wire, written in the block of the canvas holding both ends; `RAW: RECORD` for a record the other forms do not write, as given, e.g. `#X declare -path abs`, `#N struct`, `#X scalar`, `#X f 12`, taking a box index exactly where Pd's rule does (docs/DESIGN-parser.md 2.22: `#X scalar` and a raw `#X obj` do, `#X declare` / `#X f` / `#N struct` do not), `LABEL: raw RECORD` to wire one that does), never `#X connect` by hand; a `$1` in a box is written `\$1`, a `,` / `;` in a box ` \, ` / ` \; ` (`m: msg 1 2, 3 4` is two messages), as Pd saves them; errors name an unknown label, a wire across canvases, an unclosed block or a port past a class's or a sub-patch's outlets / inlets. Section 6's probe rules hold | `python3 tests/tools/mkprobe.py SPEC -o p<topic>_x.pd` (format: `--help`) | instant, any host |
| Where a plibpd row's Pd and pdlang renders first differ: per channel the frame, both values, its tick and host block and its index in each file (`pd.f32` per 64-sample tick, `<mode>.ctx.f32` per 512-frame host block, each channel-major, never interleaved: `tests/tools/plibpd.py`'s header) | `python3 tests/tools/plibpd.py --first-diff ROW [--mode MODE] [--work DIR] [--first-diff-tol T]` (ROW: the row's work dir or name; renders nothing) | instant, any host |
| A scratch `.pd`'s print trace and audio vs vanilla Pd with no suite row or golden (each probe in a folder of its own under `$SCRATCH_DIR`, its path `<dir>/<row>/<row>.pd` a line of the rows file); Pd's trace is `<work>/<mode>/<row>/pd.trace.txt`, pdlang's `<mode>.trace.txt` beside it, Pd's written even when pdlang refuses the row; plibpd's limits hold (section 6: 512-frame host blocks, the `.events.txt` form, no Pd error post in a line-exact probe; `tests/README.md`) | `ci/container.sh run python3 tests/tools/plibpd.py --rows FILE --mode libpd\|pdlang --work $SCRATCH_DIR/<work> --bin <pdlang>`, then `--first-diff <row>` (above) | a debug cargo build, then seconds a row |
| Probe rows of an externals repo's classes kept in scratch (a cases file `<s>/cases/<family>.mk`, its patches `<s>/patches/<family>/`, an empty `<s>/dev.tsv` made with `touch`) vs libpd running the repo's C in both pd modes, as its `-ext` leg runs its rows, with no tree copy (`ROOT_DIR` the repo's read-only mount, `ci/container.sh`'s `C_ELSE` / `C_CYCLONE`: the rows' `EXT_PATH` / `ORACLE_C` paths are the repo's own; pdlang-else's suite cases, the rows to copy from, are in its `tests/suite/cases/else.mk`; `EXT_LIB.<row> := 1` adds its `-extlib` rows; a row whose native render aborts leaves `check` without its summary: run it apart; `ci/README.md` "cyclone-ext and else-ext") | `PDLANG_ELSE_SRC="$(realpath ../pdlang-else)" ci/container.sh run make -C tests validate check CASES_DIR=<s>/cases PATCHES_DIR=<s>/patches DEVIATIONS=<s>/dev.tsv ROOT_DIR=/inputs/pdlang-else PDLANG=<debug pdlang> BUILD=<s>/b GOLDEN=<s>/g ROWS='<pattern> ...' -k` (cyclone: `PDLANG_CYCLONE_SRC`, `ROOT_DIR=/inputs/pdlang-cyclone`) | a debug cargo build, then seconds a row |
| One or a few plibpd rows by name (a row of the default list or of a rows file, no one-line rows file), gated against the baseline's and trace list's rows of those names only | `ci/container.sh run python3 tests/tools/plibpd.py [--rows FILE] --only ROW [--only ROW]... [--mode MODE] [--baseline B.json] [--trace-list F]` (ROW: the `.pd`'s folder name; one the list lacks exits 2, a `plibpd: --only <name>: no row of that name in <list>` line each) | a debug cargo build, then seconds a row |
| One or a few rows of the inexact leg (a probe, library or FM row by name, no hand-written rows file) | `bash ci/gate.sh inexact [--spec SPEC] [--rows FILE] --only ROW [--only ROW]...` (the leg's `--only`; an unknown name exits 2) | a debug cargo build, then ~5 s a row |
| Every refusal a patch hits, one after another (the compiler stops at the first): compile a scratch copy, turn the refused box into a comment (the other boxes keep their ordinals), recompile; one row per step (canvas, its `block~` size, class, node, the error), `art?` labels on rows that may be artefacts of the earlier edits, and a by-class table over several patches. A `block~` refusal whose text names another box is a row of that box (it is the one neutralised, the `block~` and its region stay), the `block~` itself only when it is the refusal. A `file:line:col` is read in the copy the compile read (a dropped wire takes no line there; the row's position is the original's); an error with no node and no position names its box as the driver writes it (`` `select~` (object 9 in the sub-patch [pd a] / [pd b]) ``, map `object`; `ambiguous:K` when K sub-patches share that path, the row the first not yet neutralised), a `message edge from A into B` being a row of B with `also:A@NODE`; a descriptor's refusal of a whole class (`<d>.desc: the C external `CLASS` ...`) neutralises every box of that class at once, one row flagged `class-wide`; an error of the same compile on a box already refused in another instance of its abstraction is a row flagged `dup#i`, not neutralised again; a compile past `--timeout` stops the patch (`the compile timed out after S s`). It compiles the public build, which reports the static route's refusals: a patch with a timing class (`metro`, `pipe`, ...) builds only on the run-time queue, whose findings `--queue` adds after the static rows (`dev queue-diag --all` in the same mode on the unedited copy; rows tagged `queue`, `coupling` before `refusal`, then `queue: OK` or the census's stop; under each patch's `queue` key with `--json`). The copy holds the patch's and the `-I` folders, plus each sibling folder a box names by a relative path (`read ... ../sound/a.wav` into a `soundfiler`) and each `--copy-dir DIR` (placed relative to the patch's folder; a `copied:` / `not copied:` line says which). Run it in the container with the patches, `-I` dirs and `--bin` under `$SCRATCH_DIR` | `ci/container.sh run python3 blockers.py PATCH... [-I DIR]... [--mode libpd\|pdlang\|hvcc] [--bin PDLANG] [--max N] [--json OUT] [--queue] [--host-receive-all] [--copy-dir DIR]... [--err-width N]` (`--max N`: at most N rows per patch, default 30, `--max 0` no row limit (the loop runs until another stop rule fires), a negative N a usage error; `--host-receive-all`: passed to every compile and to `dev queue-diag`, so a patch's plain receives are host entries, as a host that sends to them builds it; the text report cuts each error and queue text to N characters, default 96, 0 never; `--json` keeps them whole; `python3 test_blockers.py` self-tests it) | ~0.1 s per compile on a release build; 6 corpus patches 3 s |
| The differing descriptor and trace lines of each `descN` / `natH` DIFF row of the plib report | `bash ci/gate.sh plib --show-diff [--only <seo>]` | as the report (70 rows ~90 s, store warm) |
| The `-march` CPU list (`pdlang_codegen::X86_64_CPUS`) vs the image clang's note for an unknown x86_64 CPU; run on an LLVM bump (exit 1 names each missing / extra CPU) | `ci/container.sh run sh tests/tools/check_march_cpus.sh [--self-test]` | ~1 s in the image |
| A queue refusal's own reason (`render-emit-ctx` on a queue-only probe reports only the static schedule's) | `ci/container.sh run <pdlang> dev queue-diag <file.pd> [--random-seed s1,..] [-fcompat=<mode>] [--all]` (prints `queue: OK ...` or the refusal; takes the render commands' host and embedding options) | ~1 s |
| Which route the control plan takes (in place of grepping a build's IR for `pdlang_q_unlink`) | `ci/container.sh run <pdlang> dev route <file.pd> [-fcompat=<mode>] [queue-diag's other options]` (prints `route: static`, `timed`, `queue` or `none`, exit 0, or `route: refused: <text>`, exit 15; after `route: queue` a second line, the static schedule's own verdict the queue took over: `static: refused: <text>`, or `static: static` / `static: none` for a patch the queue takes first, e.g. an exposed receive; a queue probe's idle receive needs `--host-receive=<name>`, else it is removed and the route may be `none`; last, when the first build refused and the build modelling the lifted value classes ran, its own verdict where it says more: `lift: <route>` when it built the patch, `lift: refused: <text>` when its refusal is not the one printed, so a lift's next refusal needs no debug write) | ~1 s |
| hvcc-mode print / host-send traces on an event list: hvcc's build and pdlang's, each line-exact vs a hand-written golden (`ci/probe.sh` compares audio only) | `ci/container.sh run python3 tests/tools/param_vectors.py --pdlang <pdlang> --probe <p.pd>... [--write-golden]` (`<p>.events.txt`, `<p>.golden.txt` beside it; `--write-golden` writes a missing or blank golden from hvcc's own trace when its native and emcc traces agree, never over a non-empty one: read it before you commit it) | not timed here |
| Where an object is handled | `bash ci/where.sh <object>` | seconds |
| A shell in the container | `ci/container.sh shell` | — |

- `irdiff_mode.sh --sel` matches the whole class name (`--sel scale`, never `^scale$`; `scale~` is not selected; line 95) of
  an `#X obj` line, and `--sel floatatom` / `symbolatom` / `listbox` also selects Pd's own records of those boxes (`#X
  floatatom ...`; any other record keyword, e.g. `msg`, selects nothing): check
  a selector on one row with `--tag` before a 25-minute run. A `\|` in the table is markdown's escape for a pipe in a cell: the
  shell form is `--sel 'cpole~|rpole~'` (`grep -E` reads `\|` as a literal pipe and selects 0 rows); the table's other `\|` are
  usage alternatives or printed values. A release `pdlang` built in the container needs its libc (on the
  host: `GLIBC_2.27 not found`): run it only through `ci/container.sh run`. The container does not mount the evidence dir: copy a
  helper script into scratch, run it there, copy its output back.
- Three irdiffs run detached in parallel (each awaited with `sh ci/waitrc.sh`) take about 45 min wall with `--all`, not 3 x 27 min;
  on the default rows or a `--sel` 8-17 min, by the host's load (8-11 min beside the externals legs).
  They may start at once: runs sharing a `SCRATCH_DIR` take the suite's tap / sf copy step one after another under a lock
  (`$SCRATCH_DIR/.irdiff_suite.lock`), each with its own `out` dir (the default `irdiff_<mode>` is one per mode). If
  that step still exits 2 ("making the suite's tap / sf copies failed"), the error prints make's exit code and the
  log's last lines.
- The externals legs `cyclone-ext` / `else-ext` (`ci/README.md`) test their repo only at its pin's tree; a change to the repo
  is tried before the pin moves with `PDLANG_EXT_NO_PIN=1` (every step but the pin compare, ending `<l>-ext: DRY (pin not
  checked)`, exit 4, never a PASS), then the pin moved and the leg run without it.
- plibpd's work dir for a row is `<work>/<mode>/<row>/` (`tests/tools/plibpd.py` `one` and `main`; default `--work` `$SCRATCH_DIR/plibpd`;
  `<row>` is the `.pd`'s folder name, section 6).

## 6. Working rules

Builds and container runs:
- Unit tests for several filters take one `bash ci/test.sh f1 f2 ...` run, not one run per filter (a regex `a|b` matches nothing: libtest filters are substrings).
- Run each long measurement (an irdiff, mutants, coverage, a gate) in the foreground, one command under 30 min per call,
  and commit its log before the next step (a background run ends with the wake; its scratch is reclaimed).
  A run that must go detached is awaited with `sh ci/waitrc.sh <log>.rc [seconds]` (prints the `.rc` code and exits with it; 3 on timeout: rerun).
- Every cargo build and gate run of a worktree sets its own `CARGO_TARGET_DIR` (e.g. `$SCRATCH_DIR/t_<worktree-name>`),
  never a shared one (test binaries keep the `CARGO_MANIFEST_DIR` of the worktree that built them).
- A base build (the base is the commit your task branch was rebased on, `git merge-base HEAD <your task's base branch>`,
  checked out in a separate worktree) sets its target dir from a separate variable (zsh expands `A=x B=$A cmd` with the new `A`):
  `T=$SCRATCH_DIR/base_target` on its own line, then `CARGO_TARGET_DIR=$T ci/container.sh run cargo build --release`
  from the base worktree. `ci/container.sh` mounts the worktree of the current directory, not the script's.
- A container mounts its worktree and its `SCRATCH_DIR` (plus the read-only hvcc / library checkouts and the reference store):
  every input, json, work and `CARGO_TARGET_DIR` path lies in the first two, in either spelling of a symlinked path
  (`run` exits 2 before docker on a `CARGO_TARGET_DIR` under neither, naming both). Several builds' binaries: one `SCRATCH_DIR`, a sub-dir each.
- Image-only scripts (e.g. `tests/tools/irdiff_mode.sh`) run as `ci/container.sh run ...` (inside the image `PDLANG_CONTAINER=1`).
- `irdiff_mode.sh` compares release builds (debug ~2 h); its evidence keeps the whole log. A change with no `src/**` or
  `crates/**` change skips the hvcc irdiff and names the gate leg that runs its changed harness code.
- An irdiff reads COPIES of the base and branch release binaries (`cp .../release/pdlang $SCRATCH_DIR/pdlang_<name>` first):
  a later rebuild changes the default binary mid-run. Run a copy of the script too (`cp tests/tools/irdiff_mode.sh
  $SCRATCH_DIR/irdiff_mode.sh`, then `ci/container.sh run bash $SCRATCH_DIR/irdiff_mode.sh ...` from the worktree root:
  it reads the corpora, probes and suite by paths relative to the current directory): bash reads a script as it runs,
  so an edit to it breaks the running irdiff, and the patches (`tests/patches`, the probes) are read row by row, so
  leave them unedited until the run ends.
- `ci/container.sh` caps cargo's parallel jobs: a missing `$SCRATCH_DIR/cargo_home/config.toml` is written with
  `jobs = ${PDLANG_CARGO_JOBS:-4}`; set `PDLANG_CARGO_JOBS` on a fresh scratch (or edit the file) to change it.
- `ci/container.sh run cargo fmt` is always allowed.
- A patch to a file you do not own is made in a detached worktree in your scratch (`git worktree add --detach <dir> HEAD`,
  `git worktree remove` after), never in your worktree during a gate run.

References and parity:
- Pd 0.56-5's source is at the path `sh tests/tools/pd_src.sh` prints (downloaded and sha256-checked once); cite its files as `src/<file>.c` at f009fd8d.
- `tests/tools/forms/vanilla.py --build` needs a Pd source in the container's mounts: `PDLANG_PD_SRC=$SCRATCH_DIR/pdsrc sh tests/tools/pd_src.sh`,
  passed as `--pdsrc`.
- A Pd kernel's reference is the `-ffast-math` `/opt/libpd/lib/libpd.a` in the image:
  `ci/container.sh run sh -c 'ar x /opt/libpd/lib/libpd.a <obj>.o && objdump -d <obj>.o'`.
- ACID_Groovebox compiles in hvcc mode with the default seeds; the bench scripts pass
  `--random-seed=1,2,3 --noise-seed=1,2`. A bench checksum does not prove a whole patch's output.
- A pd-mode kernel change checks `bash ci/gate.sh plibpd-gate` (`tests/tools/plibpd.py --baseline`, both pd modes), and stops
  blocked with a fallen row pinned (a gated row, or a row that was >= 90 dB, now below it). Never retake a baseline to hide a fall.
- A change that adds pd-mode queue cells runs `bash ci/gate.sh fmpd-gate` right after its first queue change.
- hvcc's test patches are in the hvcc checkout's `tests/pd`; never search the whole filesystem (`find /`).
- The upstream cyclone / ELSE sources (porres/pd-cyclone, porres/pd-else) are outside the container: a task that needs
  them (a box-level census) names where they are, reads them read-only from the host shell and discloses that path in
  its report (no committed census holds box text).

Tests, probes and evidence:
- "A test fails on the old code" is checked in a detached worktree of the parent commit (`git worktree add --detach <dir> <parent>`,
  `git worktree remove` afterwards), never by editing and reverting in place. A test that touches a struct field the change adds:
  apply only the test-side diff there, the new field removed by hand.
- Unit-test modules are declared in `crates/pdlang-codegen/src/lower.rs` / `crates/pdlang-control/src/control.rs` (shared files):
  a change that does not own them declares its test module from a file it owns (e.g. `crates/pdlang-codegen/src/lower/delay.rs`
  declares the tests in `crates/pdlang-codegen/src/lower/delay/`).
- A unit test's fixtures go in its crate's `testdata/<topic>/` (a path joined to `env!("CARGO_MANIFEST_DIR")`; a test
  in another crate reads them through `/../<crate>/testdata/...`), a harness runner's or leg's inputs under
  `harness/testdata/<topic>/`, run results in the loop's evidence dir (section 3).
- A new probe that runs from its own `loadbang`, `metro`, `adc~`, ... or from host bangs and floats into its plain
  receives goes in the compliance test suite, not `harness/testdata/`: its patch in `tests/patches/<family>/` (its host
  events in `tests/patches/<family>/<patch>.events`), its rows in `tests/cases/<family>.mk`, a check below exact with its
  `tests/deviations.tsv` line (`tests/README.md`).
- An `-hvcc` suite row's host event goes to an `[r NAME @hv_param]` (or `@hv_event`) receive: the hvcc oracle takes an event
  only for a receive hvcc lists, and an event to any other name fails the golden (exit 3; `tests/oracle/hvcc_render.c`
  `receiver_hash`, `tests/README.md` "hvcc takes a host event by name only ...").
- A runner under `harness/testdata/` that writes beside itself is not re-run by a later change: call the underlying runner
  with output in scratch.
- Name a probe file with a prefix (`p<topic>_....pd`), never after an object: a probe dir is an abstraction search path
  (`pow.pd` shadows `pow` for every other probe).
- A hand-written `.pd` writes a box's dollar argument as Pd saves it, `\$1` (`#X msg 20 20 foo \$1 7;`): Pd reads the
  file with no arguments, so an unescaped whole `$1` posts "$1: argument number out of range" and is 0, in an
  abstraction too (an object box's `a$1` posts the same and is expanded when the box is created), while pdlang reads a
  message box's as a message-time `$1`. `tests/tools/mkprobe.py` escapes it.
- A suite row's loadbang + `delay` patch is folded by the static schedule in the pd modes: a row that needs the run-time
  queue connects an `[r pin]` into the timer and has a `.events` file that sends `pin` (`tests/patches/pdmidi/`).
- The static schedule refuses a symbol message (`[ft1 20(`): such a patch builds on the timed path or the queue.
- The hidden `[route ft1]` `pd_sigmeth_inlets` (`crates/pdlang-control/src/control/desugar.rs`) adds from a box sending
  `ft1` into a `vcf~`, `osc~`, `phasor~` or `threshold~` has a symbol case. The pd modes lift a `sel` / `select` /
  `route` with symbol cases that reaches a signal object (`is_signal_lifted_value`, desugar.rs: an abstraction's
  `[route $1]` given a symbol, `tests/cases/absarg.mk`; hvcc mode only float cases), but a loadbang `[ft1 ...(` into
  such an object is still refused (`` `route` (a box the compiler adds): value computation is not modelled by the
  static loadbang schedule ``, measured in both pd modes; the queue fallback does not take it, as the lifted build refuses
  the symbol message by its own cause, `dev route`'s `lift:` line). Such a patch builds only where `c63_queue_entry` (`control/params.rs`)
  hands the static path's refusal to the run-time queue, e.g. for a control-driven `phasor~` (`q_phasor_target`): a
  loadbang `[ft1 0.25(` into a `phasor~` builds, on the queue (`tests/patches/covsigin/pcsi_f_ft1.pd`, whose `osc~`
  rides along), the same box into a lone `osc~ 440` is refused (measured in both pd modes). A hidden carrier with a
  method inlet (`bp~` / `hip~`, `pd_sigmeth_inlets`) carries its method on the static schedule.
- A golden from the golden cache is read-only and `cp` keeps that mode, so a second `cp` over the copy fails: `rm -f` the target first.
- A static-path probe needs an idle `[r pin]` and a `[*~ 0]` carrier (template: `tests/patches/vanilla/pvan_abs_t.pd`).
  The lowering folds `*~ 0` and drops what feeds only it: a probe of code upstream of the carrier also wires it to `dac~`.
  In hvcc mode a loadbang-only `line -> sig~` probe is refused by the static route although the queue builds it (`dev
  queue-diag`: `queue: OK`); the pd modes build a loadbang-only `line` into a signal object on the static schedule
  (`tests/cases/linestatic.mk`). In the pd modes a patch the static route refuses for a box's class alone (an `r`'s, an
  `env~`'s, a `metro`'s ... text, exactly one of `msg.rs`'s `STATIC_CLASS_REFUSALS`) is built on the queue when the
  queue takes it, with a `queue-fallback` warning (docs/DESIGN-control-runtime.md section 107): a probe meant for the
  static schedule checks `dev route` says `route: static`, and `-Werror=queue-fallback` refuses instead of falling back.
  hvcc mode reports the static route's refusal: there a queue probe (a `metro`, `pipe`, ... probe) connects its `[r pin]`
  (e.g. into the `metro`).
- The `render-emit-*` commands take their paths positionally, `render-emit-ctx <in.pd> <out.o> [<out.ll>] [flags]`
  (`crates/pdlang-driver/src/lib.rs` head), never `-o`: a `-o FILE` is read as the object path, so the object lands in a
  file named `-o` in the current directory (the worktree root, from a probe script) and FILE gets the IR.
- `tests/tools/plibpd.py` builds each row with `--host-receive-all` by default, so a plain receive is a host entry; a
  `<stem>.default-receive` marker (an empty file) beside the probe builds it under the public driver's receive rule.
- A probe that must be line-exact vs libpd (`tests/tools/plibpd.py`'s trace) must not make Pd post an error: console posts enter
  the trace like a [print] line; only the by-value compare drops them.
- `tests/tools/plibpd.py` renders 94 host blocks of 512 frames at 48 kHz (`HOST`, `NBLK`: 48128 frames): a hand-written
  `.events.txt` must cover it or the run fails with "length mismatch". A Pd driver run past `--pd-timeout SECONDS` (default
  300; a bang into an `until` nothing stops never returns) is killed and its row is `pd-timeout`; a run of pdlang's compiled
  patch past 300 s is `pdlang-timeout`. Both fail the row as `error` does (`--baseline`: NEWERR; the trace list: ERROR).
- plibpd host events (`pd_events`, `tests/tools/plibpd.py` lines 83-112): `send NAME 0 v` is a bang (no value) or a float (one value);
  a line with more atoms is skipped. A probe that needs a list or a symbol feeds it through `[r goN] -> [msg(`.
- A rows file for plibpd lists `<row>/<row>.pd` only: a glob `*/*.pd` also lists an abstraction in a row's folder as a row.
- plibpd names a row by its `.pd`'s folder (`tests/tools/plibpd.py` `row_name`: the row's work dir and baseline key), so each row
  needs a folder of its own: a row list where two rows share a folder name (two `.pd` files in one folder, two folders of one
  name in different probe dirs, or one path twice) exits 2 before anything renders, a `plibpd: rows collide: <name>: <path>,
  <path>` line per name. Its report prints the name whole (a gate leg finds a row by the line's first field).
- A unit test that calls `ControlPlan` / `build_queue` internals directly on a patch with a looping `until` overflows the 2 MB
  test thread: run its body on a thread of `CTL_STACK_BYTES` (`crates/pdlang-control/src/control/sim.rs`; pattern:
  `crates/pdlang-control/src/control/qloop_real_tests.rs`).
- Debug output from inside the control-plan thread (`build_queue`, `ControlPlan::build`) goes to a file, never `eprintln!`: one there hung a compile for 30 min.
- A gated probe row must be audible: a spec copied from a non-gated probe dir has no sound, so add one (and the idle `[r pin]`
  where the static schedule needs it, template above); on the static loadbang schedule it is a constant tone: that
  schedule runs the control once, at load. It models the list objects there (`Sim::list_msg` in
  `crates/pdlang-control/src/control/sim.rs`: `list append` / `prepend` / `split` / `length` / `trim` / `store`, and
  `list fromsymbol` / `tosymbol`), and one whose output reaches a signal object sets a constant into it, except a
  `list store` (`is_signal_lifted_value`, `control/desugar.rs`).
- A `docs/STATUS.md` row fits 160 characters.
- A unit test's expected value for a libm call the JIT makes is the image's glibc value, pinned as bits: Rust's `f32` / `f64`
  maths (e.g. `cbrt`) can differ by an ulp (`crates/pdlang-codegen/src/lower/fexpr_pd_tests.rs`,
  `each_sample_is_typed_as_pds_control_expr`).
