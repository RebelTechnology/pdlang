# Judging a pdlang change

How the Curator verifies a change to pdlang before it is accepted: which checks to run on
the merged tree, when, and what each must show. Every number in a ruling comes
from a check you ran yourself on that tree (C6); a Worker's report or a "should
work" is not evidence.

All commands run from the root of the tree under review, with `SCRATCH_DIR`
set to your own scratch directory. Give each gate run a timeout of 1800 s. The
gates print one summary per leg and the path of the full log: read a log only
where the summary points, never whole.

## 1. The full gate

    bash ci/gate.sh full

It must exit 0. It covers fmt, clippy and the unit tests, the corpus sweep
(native, wasm and ARM against hvcc), the forms, control, MIDI and parameter
vectors, the OWL patch library gate, the user guide and examples, the
`-fmath=host` builds against the default build (the libm map byte for byte; the
OWL map within the tolerance limits of `docs/DESIGN-inexact.md` section 4, in
pdlang, libpd and hvcc mode, skipped without `PDLANG_OWLPROG_SRC`), and the check
that `docs/OBJECTS.md` matches `docs/STATUS.md`.

## 2. The hvcc reference store, checked cold (D105)

The check is due when a change touched any of:

- the hvcc pin;
- the build container or the toolchain (`ci/Dockerfile`, `docs/TOOLCHAIN.md`);
- `harness/refcache.py`, or harness or shim code that generates, builds or runs hvcc;
- a new hvcc route not keyed by `refcache.code_key`.

There is no periodic check: a key that is wrong in one build is wrong in the next
unless something it depends on changed, and those changes are the triggers above
(operator, 2026-11-25).

When it is due, it is a planned task, not part of a review (`PLAN.md` D105): a
Worker rebuilds every hvcc reference and compares it byte for byte with the store:

    PDLANG_REFCACHE=verify bash ci/gate.sh full

The variable carries through any wrapper that runs the full gate. A mismatch fails
the run and is the task's finding. The review itself uses plain full gate runs.

## 3. The hvcc stability sweep

This is part of the same planned verify task as section 2, not of a review
(operator, 2026-11-25): hvcc's build-to-build spread changes only with the
section 2 triggers. The Worker also runs:

    PDLANG_REFCACHE=off bash ci/gate.sh sweep --n 4 --emcc-n 2

Every row's hvcc intra-cluster score must be `inf` or at least 90 dB. A lower
score means the reference itself is unstable: record it as a blocker, and do not
accept on single-build numbers.

## 4. The OWL patch library report

    bash ci/gate.sh plib --evidence "$SCRATCH_DIR/plib-evidence"

Report-only (the gated part already ran in the full gate). Its counts feed the
library row of the Rollup in `docs/STATUS.md`. Keep the evidence directory with
the evidence your ruling cites.

## 5. Your own probes

Write probes for the shapes the change's own rows miss (other arguments, other
geometries, the edge cases a reader would try). Put them in the tree under review,
in `harness/testdata/judge-probes-cycle<N>/`, because the build container mounts
only the tree it runs from, and run them there:

    ci/probe.sh harness/testdata/judge-probes-cycle<N>/rows.txt
    ci/probe.sh harness/testdata/judge-probes-cycle<N>/my_probe.pd

Do not commit them to the branch under review: a commit after the gate ran means
the tree you would accept is not the tree the gate passed. Copy the probes and
their results into the evidence your ruling cites.

## 6. The object scoreboard

Reproduce every row of `docs/STATUS.md` that the change moved (its own evidence
and your probes), following the maintenance protocol at the end of that file. A
row whose status you could not reproduce is a finding, not an accepted status.

## 7. Score the change

- Each goal G1..G6 and each constraint C1..C6: the movement, or the violation,
  with the number that shows it.
- Parity claims are SNR-cluster results against the oracles of the same target,
  never bitwise comparisons (C1).
- The ruling cites the gate logs, probe results and evidence by path.
- A change's gate inputs (the probes, rows and expected outputs a gate or test reads) are under
  `harness/testdata/<topic>/`, or in `tests/` (`cases/<family>.mk`, `patches/`) for the compliance test suite's
  rows; its evidence (results, logs, measurements) is in the loop's evidence
  dir, never the project tree.

## 8. LLVM tool checks (optional, by change)

One-off checks the LLVM tool review adopted (`docs/RESEARCH-llvm-tools.md`); none is a gate leg yet. Run them when
the change is of the kind named, on pdlang's output for the change's own patches and probes. Each names the script
that ran it on real builds, kept in git history: `git show 844c83ab:harness/testdata/llvm-tools/<file>` (`README.md`:
order and inputs; the runs' outputs: `35ea9b65:harness/evidence/llvm-tools/`); run in the image
(`ci/container.sh run ...`). `$PIPE` is `PIPELINE_O2` from `crates/pdlang-codegen/src/midend.rs`.

- **IR verifier and lint** (any lowering or kernel change; `s3_verify.sh`):
  `opt -passes=verify,lint -disable-output p.ll` on each emitted `-O0` / `-O2` module. Must exit 0 with no lint
  line (54/54 modules were clean in cycle 153; the check reports a null store and a division by zero).
- **llvm-diff** (when `harness/irdiff_mode.sh` reports a DIFF; `s3_diff.sh`): `llvm-diff master.ll branch.ll`
  says whether the difference is only renaming (rc=0) and where the first structural change is. Triage only: the
  byte compare stays the C3 check.
- **ASan and MSan on a native patch build** (a change to the state layout, `pdlang_init`, the run-time queue's cells
  or any indexed memory access; `s4_san.sh`): add the attribute to every defined function and build with the
  sanitizer, then run `prof_host.c` with it:
  `sed '/^define/ s/ {$/ sanitize_address {/' p.O2.ll > a.ll`,
  `clang -O1 -fsanitize=address -Wno-override-module -c a.ll -o a.o`,
  `clang -O1 -g -fsanitize=address prof_host.c a.o -lm -o h` (`prof_host.c` from that history), `./h 2000` (and the same
  with `sanitize_memory` / `-fsanitize=memory`). Must exit 0 with no report; `./h 10 64 48000 64` (state 64 bytes
  short) must report a heap-buffer-overflow, which shows the build is instrumented. x86-64 host only.
- **Compiler coverage** (a change that adds compiler code its probes should reach; `s4_cov.sh`):
  `LLVM_PROFILE_FILE=$SCRATCH_DIR/cov-build-%p.profraw RUSTFLAGS="-C instrument-coverage"
  CARGO_TARGET_DIR=$SCRATCH_DIR/t_cov cargo build --release` in the image (without `LLVM_PROFILE_FILE` the
  instrumented build scripts leave `default_*.profraw` files in the tree root), run that pdlang on the change's probes with `LLVM_PROFILE_FILE=$SCRATCH_DIR/cov/%p.profraw`, then
  `llvm-profdata merge -sparse -o c.profdata $SCRATCH_DIR/cov/*.profraw` and
  `llvm-cov show <that pdlang> -instr-profile=c.profdata crates/<crate>/src/<changed file>.rs`: lines with count 0 are code no
  probe ran. A finding to report, not a failure by itself.
- **The mid-end's pipeline text** (a change to `crates/pdlang-codegen/src/midend.rs` or an LLVM pin): regenerate and compare with
  `crates/pdlang-codegen/testdata/midend-cycle113/gen_pipelines.sh` (`opt -print-pipeline-passes`; `s2_pipeline.sh` compares
  `default<O2>` with pdlang's O2).

## 9. A migration step into `tests/`

A change that moves a gate leg's probes into the compliance test suite (`tests/`, `tests/README.md`) and deletes the
leg must not lose what the leg checked. Besides `bash ci/gate.sh tests` (every row passes), check:

- **The rows.** Every probe of the leg is a row in both modes the leg ran, with the leg's bar or a stricter one (the
  leg's `inf` dB audio is `exact`, its line-exact trace is `trace`); a row below that has its `tests/deviations.tsv`
  line, whose reason is the leg's own (its baseline's cause). A leg against hvcc (`harness/sweep.py`) moves as `-hvcc`
  rows against hvcc goldens (`golden/hvcc<qualifiers>/<patch>.out`, mainline hvcc's own C); each such row also runs as a
  wasm32 render and a thumbv7em link (`tests/README.md` "Targets"), so the report names any of the leg's wasm32 and
  thumbv7em checks those derived rows do not carry over.
- **Code coverage.** Build one instrumented pdlang from the change (`make -C tests coverage-code` builds it,
  `$BUILD/cov/target/release/pdlang`, and writes the suite's per-line export `$BUILD/cov/pdlang.lcov`). Run the
  base's leg with that binary in a detached worktree of the base (the leg's own runner and rows, each pdlang process
  with `LLVM_PROFILE_FILE=<dir>/%p.profraw`), merge the profiles and export them with
  `llvm-cov export -format=lcov` and the Makefile's `-ignore-filename-regex` (for a plibpd leg,
  `tests/tools/legcov.sh ROWS OUT BIN [ARG...]` does all three, each ARG an argument of every compile, e.g. the
  leg's `--ext-path=<dir>`: `tests/README.md`). Then
  `python3 tests/tools/coverage.py covdiff <leg>.lcov <suite>.lcov --only '^crates/pdlang-(front|control|codegen)/'`
  lists the lines the leg covers and the suite does not. The step is safe when there are none, or each listed line
  is either covered by a row the change adds or one only a driver path the suite does not take reaches (the suite
  compiles with `-c`, the plibpd legs with `render-emit-ctx --host-receive-all`, a sweep leg also its wasm32 and
  thumbv7em emits), named in the change's report.
  One binary for both runs keeps the line numbers comparable; with no `crates/**` change the base's sources are the
  change's.
- **Behaviour and code coverage before and after** (`make -C tests coverage-behaviour` and `make -C tests
  coverage-code` as two runs, in the base and in the change, in the image: `coverage-behaviour` exits 1 while below
  its target, which stops a single `make` before `coverage-code`): quote both; a step should not lower either.
