#!/usr/bin/env bash
# pdlang CI: the one entry point for the verification gate. ci/README.md describes each tier.
#
#   ci/run.sh quick   # tool versions + cargo fmt --check + clippy -D warnings + cargo test + the layering
#                     # guard + the harness self-tests (incl. ci/logsum.py --self-test)
#   ci/run.sh full    # quick, THEN: the debug cargo build; the user-guide example;
#                     # the quick corpus sweep (harness/sweep.py --corpus --quick, --jobs 8 on >= 16 cores
#                     # else 4), failing on any failing row;
#                     # per mode of PDREF_GATE_MODES: pdcheck, the gated pdref leg (harness/pdref.py vs
#                     # harness/baselines/pdref-pd.json and pdref-held-<mode>.json), the driven OWL library
#                     # leg (harness/plibpd.py vs harness/baselines/plibpd-<mode>.json) and the
#                     # FascinationMachine vs libpd leg (harness/fmpd.py vs harness/baselines/fmpd-<mode>.json);
#                     # then the legs
#                     # tests,
#                     # fm-gate, midi-gate and plib-gate, in that order (hvcc mode's expected
#                     # refusals are the tests leg's `refused` rows, tests/cases/hvrefused.mk; mainline hvcc's
#                     # supported.md rows its tests/cases/hvscope.mk rows)
#   ci/run.sh bench   # a pdlang-tools/bench checkout (mounted from PDLANG_BENCH_SRC): its self-test, then
#                     # bench_pd.py + bench_fm.py on a release pdlang (each mode vs hvcc -O2 and libpd) -- NUMBERS,
#                     # not a pass/fail; exits non-zero only on a missing mount or a harness error
#   ci/run.sh fm [fm_report.py args]
#                     # REPORT-ONLY, NOT in `full`: harness/fm_report.py, one line per FascinationMachine
#                     # top-level patch (hvcc result + pdlang first refusal or parity result)
#   ci/run.sh plib [plib_report.py args]
#                     # REPORT-ONLY, NOT in `full`: harness/plib/plib_report.py, one line per patch of the OWL
#                     # patch library (70 with a source file; mounted read-only, PDLANG_PLIB_SRC): hvcc's
#                     # verdict, pdlang's (MATCH / refused + first diagnostic / MISMATCH / harness limit), silent?
#   ci/run.sh pdcheck [pdcheck.py args]
#                     # GATED, also a leg of `full`: harness/pdcheck.py compiles every corpus patch with
#                     # -fcompat=libpd (-c, render-emit-mul, render-emit-ctx) and FAILS on a crash (panic,
#                     # signal, timeout); a clean refusal passes. `--bin X` checks another binary.
#   ci/run.sh pdref [pdref.py args]
#                     # REPORT-ONLY: harness/pdref.py, vanilla Pd (libpd) vs hvcc vs pdlang SNR per row of
#                     # harness/corpus.txt (default) at the sweep's geometries, pd rendered --n-pd times, band
#                     # summary and lag report; --pdlang-arg ARG passes ARG to pdlang. `full` runs the gated form.
#   ci/run.sh pdref-gate [--baseline FILE]
#                     # cargo build + `full`'s gated pdref leg per mode of PDREF_GATE_MODES; FAILS on a
#                     # baseline row >= 90 dB vs libpd now below it (unlisted) or missing. --baseline: testing the gate only
#   ci/run.sh plibpd [plibpd.py args]
#                     # REPORT-ONLY: harness/plibpd.py, the gated OWL library patches in vanilla Pd vs pdlang,
#                     # both driven with plib's events + audio input (default --mode libpd)
#   ci/run.sh plibpd-gate [--baseline FILE]
#                     # cargo build + `full`'s driven OWL library leg per mode of PDREF_GATE_MODES; FAILS on
#                     # a fallen row, a broken trace, a new error or a missing row vs harness/baselines/plibpd-<mode>.json
#   ci/run.sh fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']
#                     # cargo build + `full`'s FascinationMachine vs libpd leg per mode of PDREF_GATE_MODES
#                     # (I-V at 1 s, II at 4 s); FAILS on an unlisted row below its baseline or 90 dB, a listed row below
#                     # 80 dB, an error, a missing or new row. --baseline / --deviations / --modes: testing the gate only
#   ci/run.sh plib-gate [plib_report.py args]
#                     # cargo build + the `full` leg that FAILS unless every patch of harness/plib/gate-patches.txt
#                     # (the OWL library patches that match hvcc) keeps its pinned MATCH / MATCH-SILENT verdict;
#                     # a patch that newly matches is reported (`--gate-all`), never a failure
#   ci/run.sh fm-gate # cargo build + the `full` leg that FAILS unless every gated FascinationMachine patch
#                     # (FM_GATE_PATCHES: I-V) is `PARITY MATCH` vs hvcc (native + wasm)
#   ci/run.sh midi-gate
#                     # cargo build + the `full` leg that FAILS unless every row of hvcc's test_midi.py and
#                     # test_midi_out.py vectors (harness/midi_vectors.py --midi-out --gate, hvcc's side from the
#                     # reference store's midi route) is PASS: native + wasm32 vs the golden and hvcc, thumbv7em linked
#   ci/run.sh example # cargo build + the `full` leg examples/check_example.py (docs/USER-GUIDE.md, run)
#   ci/run.sh sweep [sweep.py args]
#                     # cargo build, then harness/sweep.py --corpus: every corpus patch (anchors + verbatim hvcc
#                     # tests + probes) x native/wasm/ARM x mul/ctx vs both oracles. `full` runs the --quick
#                     # form. Extra args are ADDED to the defaults (--jobs 4 unless you pass --jobs); prints
#                     # the wall time.
#   ci/run.sh tests   # GATED, also a leg of `full`: the compliance test suite, make -C tests validate check
#                     # (tests/README.md; expr~, fexpr~, control expr, Pd's table signal objects and the built-in
#                     # C externals in libpd / pdlang mode are its tests/cases/sigexpr.mk, fexpr.mk, ctlexpr.mk,
#                     # tabsig.mk and externals.mk; the table signal objects in hvcc mode vs hvcc's own C,
#                     # tabsighv.mk, and control expr and expr~ in hvcc mode, hvcc's test_control_expr and
#                     # test_signal_expr vectors and probes, the -hvcc rows of ctlexpr.mk and sigexpr.mk, and
#                     # hvcc's test_control.py vectors, ctlvec.mk, pdlang's own hvcc-mode control probes,
#                     # ctlprobe.mk and ctlabs.mk, and hvcc's test_signal_cyclone vectors and the cyclone signal
#                     # objects' probes, hvcyclone.mk, and hvcc's test_midi.py / test_midi_out.py vectors and the
#                     # MIDI probes, hvmidi.mk); before them `make -C tests extlib`, the C externals library's own
#                     # checks (tests/tools/extlib.sh: the library of externals/build.sh for native, wasm32 and arm,
#                     # the arm library's references and state size, its pools, the externals runtime's formatter; the library's
#                     # patches are the -extlib rows of externals.mk); FAIL on a validate error, a FAIL or a missing result
#   ci/run.sh cyclone-ext | else-ext
#                     # GATED, NOT legs of quick or full: an externals library repo (cyclone-ext: pdlang-cyclone,
#                     # mounted from PDLANG_CYCLONE_SRC, pinned by ci/cyclone.pin; else-ext: pdlang-else, from
#                     # PDLANG_ELSE_SRC, pinned by ci/else.pin) at the tree its pin names: its `make check` (with
#                     # check-parse: each committed descriptor read by pdlang in a one-box patch of its class), the arm
#                     # runtime's pools, and its `make suite`: its tests/suite family (tests/pd, tests/signal, tests/lib)
#                     # through make -C tests validate check, vs libpd running the real external, every compile with
#                     # --ext-path=<repo>/descriptors, the tests/lib patches' EXT_LIB rows linked with their classes
#                     # alone, no runtime library (native == wasm32 bit for bit, thumbv7em linked)
#   ci/run.sh inexact [--spec SPEC] [--rows FILE] [leg.py args]
#                     # REPORT-ONLY: harness/inexact/leg.py, the tolerance leg of the inexact build flags
#                     # (docs/DESIGN-inexact.md section 4): per row the inexact spec (default
#                     # pdlang+fmath=host, linked with the OWL map) vs the default spec of its mode, judged by
#                     # tolerance.py against the kernel or patch-level limits; one verdict per row + a summary
#   ci/run.sh inexact-gate
#                     # GATED, a leg of `full`: the same leg with --gate on pdlang, libpd and hvcc +fmath=host
#                     # and pdlang, libpd +fprecision=single (with and without +fmath=host)
#                     # (without PDLANG_OWLPROG_SRC the -fmath=host specs are skipped, said so, and the
#                     # fprecision=single specs still run)
#   ci/run.sh irlint [--rows FILE] [--jobs N]
#                     # GATED, NOT a leg of `full`: cargo build --release, then tests/tools/irlint.sh: every
#                     # compliance suite module (each row patch per mode, and the hvcc-golden patches for wasm32
#                     # and thumbv7em) through `opt -passes=verify,lint`; FAILS on a verifier error or a lint
#                     # report harness/testdata/irlint/known.txt does not list
#   ci/run.sh stacks [--only SEO]... [--modes M,...] [--jobs N]
#                     # REPORT-ONLY, NOT a leg of `full`: cargo build --release, then harness/stack_report.py: the
#                     # thumbv7em stack frames and static call chains of every harness/plib/gate-patches.txt patch
#                     # in hvcc, libpd and pdlang mode (llc -stack-size-section); needs PDLANG_PLIB_SRC
#   ci/run.sh sanitize [--rows FILE] [--jobs N] [--no-c] [--no-rows]
#                     # REPORT-ONLY, NOT a leg of `full`: cargo build --release, then tests/tools/sanitize.sh: the
#                     # externals runtime's C tests under ASan + UBSan, and the rows of tests/tools/sanitize-rows.txt
#                     # rendered with ASan over the module, host, runtime and classes, each vs its plain render;
#                     # FAILS on a sanitizer report or an instrumented render that differs
#   ci/run.sh unitcov [--suite-lcov FILE] [--keep]
#                     # REPORT-ONLY, NOT a leg of `full`: cargo test --workspace built with -C instrument-coverage
#                     # in its own target dir, the profiles merged: the unit tests' line / function / region
#                     # coverage of pdlang's non-test sources per crate and in total (tests/tools/coverage.py unit);
#                     # with the suite's per-line export (make -C tests coverage-code's pdlang.lcov) the lines only
#                     # the unit tests run, only the suite runs and neither runs (coverage.py covsets); FAILS only on
#                     # a failing test or a tool error, never on a percentage
#
# CONTAINER: the gate runs INSIDE the pinned build image (ci/Dockerfile: LLVM 23.1.4, Rust 1.99.1,
# wasi-sdk 34, wasmtime 50, ARM GNU 15.2.1, gcc 13.3, Python 3.12 hvcc venv, emcc 6.0.13, libpd 0.16.1).
# Invoked on the host, this script re-execs itself through ci/container.sh (which builds the image on
# first use); inside the image (PDLANG_CONTAINER=1) it runs the gate. So `ci/run.sh full` stays THE
# entry point and `env -i HOME=... SCRATCH_DIR=... PDLANG_HVCC_SRC=... PDLANG_REFCACHE_DIR=... PDLANG_FM_SRC=...
# PDLANG_PLIB_SRC=... PATH=/usr/bin:/bin bash ci/run.sh full` reproduces it from a fresh shell (the host needs
# only docker + bash; the host paths of the inputs have no default, ci/container.sh top).
#
# Exit 0 iff the selected tier passes. Any failure exits non-zero.
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"

if [ "${PDLANG_CONTAINER:-0}" != "1" ]; then
  : "${SCRATCH_DIR:=/tmp/pdlang_ci_scratch}"
  export SCRATCH_DIR
  cd "$ROOT" || exit 1
  exec bash "$HERE/container.sh" run bash "$HERE/run.sh" "$@"
fi

# ---- inside the container: self-contained environment ----------------------
# (LLVM_SYS_231_PREFIX, WASI_SDK, WASMTIME, ARM_GNU_BIN, EMCC, PDLANG_HVCC_PY come from
# the image's ENV; scratch/cargo home/HOME are passed by ci/container.sh.)
: "${SCRATCH_DIR:?SCRATCH_DIR must be set (ci/container.sh passes it)}"
mkdir -p "$SCRATCH_DIR"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$SCRATCH_DIR/pdlang_cargo_target}"
export WASMTIME="${WASMTIME:-/opt/wasmtime/wasmtime}"
WASI_CLANG="$WASI_SDK/bin/clang"
WASI_SYSROOT="$WASI_SDK/share/wasi-sysroot"
WASI_TARGET=wasm32-wasip1
ARM_GCC="$ARM_GNU_BIN/arm-none-eabi-gcc"
ARM_FLAGS=(-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs)

SRC="$ROOT"
HARNESS="$ROOT/harness"
HVCC_ROOT="${PDLANG_HVCC_SRC:?PDLANG_HVCC_SRC must be set (ci/container.sh passes it)}"

# hvcc reference store (harness/refcache.py, docs/TOOLCHAIN.md): every harness process appends
# its cache events to this file; ONE summary line is printed when the run ends. A caller-given
# PDLANG_REFCACHE_STATS (a path inside the mounts) is appended to and left in place, so the caller
# keeps the per-kind stats (`harness/refcache.py summary <file>`); else a temporary file, removed.
if [ -n "${PDLANG_REFCACHE_STATS:-}" ]; then
  export PDLANG_REFCACHE_STATS
  touch "$PDLANG_REFCACHE_STATS" || { echo "CI FAIL: cannot write PDLANG_REFCACHE_STATS=$PDLANG_REFCACHE_STATS" >&2; exit 1; }
  trap 'python3 "$HARNESS/refcache.py" summary "$PDLANG_REFCACHE_STATS"' EXIT
else
  export PDLANG_REFCACHE_STATS="$SCRATCH_DIR/refcache-stats.$$"
  : > "$PDLANG_REFCACHE_STATS"
  trap 'python3 "$HARNESS/refcache.py" summary "$PDLANG_REFCACHE_STATS"; rm -f "$PDLANG_REFCACHE_STATS"' EXIT
fi

say()  { printf '\n=== %s ===\n' "$*"; }
fail() { printf '\nCI FAIL: %s\n' "$*" >&2; exit 1; }

versions () {
  say "toolchain (container image ${PDLANG_IMAGE:-?})"
  echo "llvm-config     : $(llvm-config --version)  (LLVM_SYS_231_PREFIX=$LLVM_SYS_231_PREFIX)"
  echo "rustc           : $(rustc --version)"
  echo "cargo           : $(cargo --version)"
  echo "rustfmt         : $(rustfmt --version)"
  echo "clippy          : $(cargo clippy --version)"
  echo "wasi-sdk        : $(head -1 "$WASI_SDK/VERSION") ($("$WASI_CLANG" --version | head -1))"
  echo "wasm-ld         : $("$WASI_SDK/bin/wasm-ld" --version)"
  echo "wasmtime        : $("$WASMTIME" --version)"
  echo "emcc (wasm orcl): $("$EMCC" --version | head -1)"
  echo "arm-none-eabi   : $("$ARM_GCC" --version | head -1)"
  echo "gcc / g++       : $(gcc --version | head -1) / $(g++ --version | head -1)"
  echo "python (harness): $(python3 --version)"
  echo "hvcc python     : $("$PDLANG_HVCC_PY" -c 'import sys,hvcc; print(sys.version.split()[0], hvcc.__file__)')"
}

# ---------------------------------------------------------------------------
quick () {
  versions
  say "quick tier: fmt / clippy / cargo test"
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo fmt --all --check (both crates)"
  cargo fmt --all --check || fail "rustfmt found formatting problems"
  say "cargo clippy -D warnings"
  cargo clippy --all-targets -- -D warnings || fail "clippy reported warnings"
  say "cargo test --no-fail-fast"
  # Without --no-fail-fast cargo stops at the first failing test binary and the later binaries never run.
  cargo test --no-fail-fast || fail "cargo test failed (each failing test binary's 'failures:' list above; cargo's last error line names the binaries)"
  # `cargo test` does not relink the debug `pdlang` binary; test_pdref.py renders through it when it exists, so a
  # binary left by an earlier tree in a shared target dir would pair an old ABI with the current shims.
  cargo build || fail "cargo build failed"
  say "pdtree corpus driver: to_patch(Compat::Pdparse) == parse_patch on every reachable .pd"
  cargo test -p pdlang-front --lib -- --ignored pdtree_corpus || fail "pdtree corpus driver: to_patch(Compat::Pdparse) != parse_patch"
  say "layering guard (harness/check_layers.py: docs/ARCHITECTURE.md 1.1, front end / control/ use no lower / inkwell)"
  python3 "$HARNESS/check_layers.py" || fail "harness/check_layers.py: a layering violation"
  python3 "$HARNESS/test_check_layers.py" || fail "harness/test_check_layers.py failed"
  say "comment lint (ci/commentlint.py: no development-process references in comments, AGENTS.md section 3)"
  python3 "$ROOT/ci/commentlint.py" || fail "ci/commentlint.py: a comment carries a development-process reference"
  python3 "$ROOT/ci/test_commentlint.py" || fail "ci/test_commentlint.py failed"
  say "publishing lint (ci/publint.py: no cited commit of this repository, no gone harness/ path, no development-process vocabulary outside ci/ and AGENTS.md)"
  python3 "$ROOT/ci/publint.py" || fail "ci/publint.py: a doc, comment or string cites this repository's history, a gone path or the development process"
  python3 "$ROOT/ci/test_publint.py" || fail "ci/test_publint.py failed"
  say "host path lint (ci/hostpathlint.py: no file names a machine's home directory; the inputs are mounted under /inputs)"
  python3 "$ROOT/ci/hostpathlint.py" || fail "ci/hostpathlint.py: a file names a host home path"
  python3 "$ROOT/ci/test_hostpathlint.py" || fail "ci/test_hostpathlint.py failed"
  say "ci self-test (ci/test_container_paths.sh: container.sh's mounts and CARGO_TARGET_DIR under either spelling of a symlinked path, on a fake docker)"
  bash "$ROOT/ci/test_container_paths.sh" || fail "ci/test_container_paths.sh failed"
  say "harness self-test (harness/test_sweep.py: sweep.py ARM fma check + expect=error parser + mono layout + inexact report)"
  python3 "$HARNESS/test_sweep.py" || fail "harness/test_sweep.py failed"
  say "harness self-test (harness/test_control_vectors.py: control-vector runner + the --pdlang row verdict)"
  python3 "$HARNESS/test_control_vectors.py" || fail "harness/test_control_vectors.py failed"
  say "harness self-test (harness/test_refcache.py: hvcc reference store key / atomic write / verify / corrupt entry)"
  python3 "$HARNESS/test_refcache.py" || fail "harness/test_refcache.py failed"
  say "harness self-test (harness/test_sweep_fma.py: sweep.py's ARM vfma count against the fmas that survive opt)"
  python3 "$HARNESS/test_sweep_fma.py" || fail "harness/test_sweep_fma.py failed"
  say "harness self-test (harness/test_pdref.py: pdref.py's band / summary / closer-to-pd functions)"
  python3 "$HARNESS/test_pdref.py" || fail "harness/test_pdref.py failed"
  say "harness self-test (harness/test_pdcheck.py: pdcheck.py's verdicts on a fake pdlang that panics / refuses / hangs)"
  python3 "$HARNESS/test_pdcheck.py" || fail "harness/test_pdcheck.py failed"
  python3 "$HARNESS/test_ext_descgen.py" || fail "harness/test_ext_descgen.py failed"
  say "harness self-test (harness/test_pdref_baseline.py: the D1 regression comparator; ci/logsum.py --self-test)"
  python3 "$HARNESS/test_pdref_baseline.py" || fail "harness/test_pdref_baseline.py failed"
  say "harness self-test (harness/test_plibpd.py: the driven OWL library leg's row verdicts + comparator, --first-diff on synthetic renders)"
  python3 "$HARNESS/test_plibpd.py" || fail "harness/test_plibpd.py failed"
  say "harness self-test (harness/test_fmpd.py: the FascinationMachine vs libpd leg's row verdicts + comparator)"
  python3 "$HARNESS/test_fmpd.py" || fail "harness/test_fmpd.py failed"
  say "harness self-test (harness/test_irdiff_mode.sh: irdiff_mode.sh's stderr compare on fake pdlang binaries + its library-prefix selector)"
  sh "$HARNESS/test_irdiff_mode.sh" || fail "harness/test_irdiff_mode.sh failed"
  say "harness self-test (tests/tools/test_irpipe.sh: irpipe.sh's IR normaliser, a loop header's predecessor order and an operand change, on committed modules)"
  sh "$ROOT/tests/tools/test_irpipe.sh" || fail "tests/tools/test_irpipe.sh failed"
  say "harness self-test (tests/tools/test_irlint.sh: irlint.sh's clean / lint / verify / refused verdicts, build flags and --known, on committed modules through a fake pdlang)"
  sh "$ROOT/tests/tools/test_irlint.sh" || fail "tests/tools/test_irlint.sh failed"
  say "harness self-test (tests/tools/test_sanitize.sh: sanitize.sh's findings on a planted heap overflow and signed overflow in C programs and a store past the ctx in hand-written modules, a clean program and module)"
  sh "$ROOT/tests/tools/test_sanitize.sh" || fail "tests/tools/test_sanitize.sh failed"
  say "harness self-test (tests/tools/coverage.py --self-test: covdiff, the unitcov tier's per-crate table, test counts and covsets on made-up lcov / summary / cargo logs, the behaviour measure on made-up trees)"
  python3 "$ROOT/tests/tools/coverage.py" --self-test || fail "tests/tools/coverage.py --self-test failed"
  say "harness self-test (harness/test_stack_report.py: stack_report.py's objdump call graph, chain rule, cycles and indirect calls, its frames on harness/testdata/stacks/chains.ll and the patch loop on a fake pdlang)"
  python3 "$HARNESS/test_stack_report.py" || fail "harness/test_stack_report.py failed"
  say "harness self-test (tests/tools/test_goldcache.sh: goldcache.sh's pinned key, key / get / put / report and a hit's render time, on a temporary cache)"
  sh "$ROOT/tests/tools/test_goldcache.sh" || fail "tests/tools/test_goldcache.sh failed"
  say "harness self-test (tests/tools/test_cases.py: cases.py --rows-with-check on a fabricated row file)"
  python3 "$ROOT/tests/tools/test_cases.py" || fail "tests/tools/test_cases.py failed"
  say "harness self-test (harness/test_mkprobe.py: mkprobe.py rebuilds six committed probes from specs, one with an #A record, one with an array, two with sub-patches, + the \$<n>, comma and semicolon escapes, raw records' box indices, sub-patch ports and its errors; a comma box and a raw-record probe read back through the debug pdlang)"
  python3 "$HARNESS/test_mkprobe.py" || fail "harness/test_mkprobe.py failed"
  say "harness self-test (harness/test_blockers.py: blockers.py's error parser, node -> canvas / box map, neutralisation and loop stop rules on a fake pdlang)"
  python3 -I "$HARNESS/test_blockers.py" || fail "harness/test_blockers.py failed"
  say "harness self-test (harness/test_inexact.py: tolerance.py's SER / max error / cents / verdict and limits parsing on synthetic renders)"
  python3 "$HARNESS/test_inexact.py" || fail "harness/test_inexact.py failed"
  say "harness self-test (harness/inexact/test_leg.py: the inexact leg's spec rule, nm -u selection on a fixture, rows, --only, patch-level limits and verdicts)"
  python3 "$HARNESS/inexact/test_leg.py" || fail "harness/inexact/test_leg.py failed"
  say "harness check (harness/check_march_cpus.sh --self-test: X86_64_CPUS vs the image clang's -march note, then a planted missing + extra name)"
  sh "$HARNESS/check_march_cpus.sh" --self-test || fail "harness/check_march_cpus.sh --self-test failed"
  say "generated docs (harness/forms/vanilla.py --render-check: docs/FORMS.md's \"Vanilla Pd 0.56-5 objects\" section is the one --render writes from harness/forms/vanilla-0.56-5.tsv)"
  python3 "$HARNESS/forms/vanilla.py" --render-check || fail "docs/FORMS.md's vanilla section is stale: run python3 harness/forms/vanilla.py --render"
  say "harness self-test (harness/forms/test_vanilla.py: vanilla.py's suite writer keeps a still-held refused pin and a still-refused row's deviations line, on a fabricated measurement)"
  python3 "$HARNESS/forms/test_vanilla.py" || fail "harness/forms/test_vanilla.py failed"
  python3 "$HERE/logsum.py" --self-test || fail "ci/logsum.py --self-test failed"
  echo "quick tier: PASS"
}

# Build the debug pdlang every later leg of `full` uses. test-osc.pd's builds are judged elsewhere: its
# render-ABI emits (render-emit-mul{-wasm,-arm}, -fcompat=hvcc --host-receive-all) are the corpus row
# verbatim_test-osc of sweep_quick (the wasm32 object linked and run, the ARM object linked for the
# Cortex-M4F with no .f64 or undecodable instruction); their -O0 IR and objects are pinned against the
# committed refs crates/pdlang-codegen/testdata/render-refs/pdlang_render* by the codegen unit tests render_refs_tests (the quick
# tier's cargo test); its renders vs hvcc and its Cortex-M7 build are the compliance suite's rows
# hvsignal-test-osc-hvcc{,-wasm32,-thumbv7em,-thumbv7em-m7} (the tests leg).
build_candidates () {
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
}

# quick corpus sweep leg of `full`: every corpus row at N=1 native / 1 emcc hvcc, on the
# binary build_candidates built. Jobs: 8 on a host with >= 16 cores (nproc), else 4
# (--jobs 8 roughly halves the leg's wall time on a 16-core host).
sweep_quick_jobs () {
  local n
  n=$(nproc 2>/dev/null || echo 1)
  if [ "$n" -ge 16 ]; then echo 8; else echo 4; fi
}

sweep_quick () {
  local t0 rc jobs
  t0=$(date +%s)
  jobs=$(sweep_quick_jobs)
  say "sweep (quick): harness/sweep.py --corpus harness/corpus.txt --quick --jobs $jobs (nproc $(nproc 2>/dev/null || echo ?))"
  cd "$ROOT" || fail "no repo root"
  python3 "$HARNESS/sweep.py" --bin "$BIN" --corpus "$HARNESS/corpus.txt" \
    --out "$SCRATCH_DIR/pdlang_sweep_quick" --quick --jobs "$jobs"
  rc=$?
  echo "sweep (quick) wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "quick sweep: at least one corpus row fails the bar (sweep.py rc=$rc; failing rows listed above)"
  echo "sweep (quick): PASS"
}

full () {
  quick
  build_candidates
  example_run "$BIN"
  inexact_gate_run  # -fmath=host / -fprecision=single vs the default build, within the tolerance limits (release pdlang)
  sweep_quick
  local mode
  for mode in $PDREF_GATE_MODES; do  # per compat mode: pdcheck + the gated pdref leg
    pdcheck_run "$BIN" --compat "$mode"
    pdref_gate_run "$BIN" "$mode"
    plibpd_gate_run "$BIN" "$mode"  # the driven OWL library patches vs libpd
    fmpd_gate_run "$BIN" "$mode"    # FascinationMachine I-V vs libpd
  done
  tests_run "$BIN"  # the compliance test suite (tests/): make -C tests extlib, then validate check
  fm_gate_run "$BIN"
  midi_gate_run "$BIN"
  plib_gate_run "$BIN"
  say "full tier: PASS (quick corpus sweep passes, its wasm32 runs and ARM links among its rows; in each of $PDREF_GATE_MODES: no corpus patch crashes pdlang and every pdref row >= 90 dB vs libpd in the pre-D1 baseline stays >= 90 dB, and the driven OWL library patches (plibpd) keep every passing row, line-exact trace and compiling row of harness/baselines/plibpd-<mode>.json, and FascinationMachine I-V vs libpd (fmpd) keep harness/baselines/fmpd-<mode>.json (rows >= 90 dB stay >= 90 dB, listed rows >= 80 dB); pdlang print traces line-exact; every check of the compliance test suite (tests/: expr~, fexpr~, control expr (expr~ and control expr in hvcc mode vs hvcc's own C too, native and wasm32, a thumbv7em link) and the table signal objects tabread~ / tabread4~ / tabwrite~ / tabosc4~ / tabplay~, value / v, switch~, the array subcommands, run-time tables, constant set / symbol re-targets, route with symbol arguments, tabsend~ / tabreceive~, vsnapshot~, print~, delread~'s delay time and live control in reblocked canvases, the built-in C externals lrshift~ / bob~ / choice / loop~ and byogain~ compiled from a descriptor loaded with --ext-path vs libpd, and hvcc-mode tabread~ / tabread4~, tabwrite~, tabosc4~, the cyclone signal objects, host MIDI input and output, and host parameters, their descriptors and the run-time control they drive vs hvcc's own C, and the maths objects' -fmath=host builds with the libm map, byte for byte the default build's render, and every box vanilla Pd 0.56-5 creates compiled or refused per mode as harness/forms/vanilla-0.56-5.tsv says (tests/cases/vanilla.mk), among its rows, and the C externals library of externals/build.sh for native, wasm32 and thumbv7em linked with its lrshift~ / choice patches, natively, on wasm32 under wasmtime bit for bit the native render, and for thumbv7em with the OWL flags, its -emit-header naming the library and the setup symbols) passes, and so do the library's own checks (make -C tests extlib: no stdio, heap or syscall reference in the arm library, its runtime state and pools, the runtime's formatter); FascinationMachine I + II + III + IV + V match hvcc; hvcc's test_midi.py and test_midi_out.py vectors (host MIDI in and out) match hvcc's build and golden, native, wasm32 and a thumbv7em link; the gated OWL library patches keep matching hvcc)"
}

# bench tier: MEASUREMENT, not a pass/fail gate. The bench lives in pdlang-tools/bench, outside this repository,
# mounted read-only by ci/container.sh from PDLANG_BENCH_SRC (ci/README.md "Inputs"), and measures this
# tree (its harness modules and testdata, found through PDLANG_TREE): bench_pd.py (hvcc speed patches + kernel
# rows) and bench_fm.py (FascinationMachine I-V), each pdlang mode vs hvcc -O2 and libpd, thumbv7em .text,
# on a release pdlang; logs / json in $SCRATCH_DIR/bench/. Fails on a missing mount, its self-test or a
# harness error, never on a number. BENCH_ARGS: extra options for both.
bench () {
  local b="${PDLANG_BENCH_SRC:-}"
  versions
  say "bench tier: the bench scripts' mount"
  [ -n "$b" ] && [ -d "$b" ] \
    || fail "bench: the bench scripts are not mounted: set PDLANG_BENCH_SRC to the host path of the loop repo's pdlang-tools/bench (ci/container.sh mounts it read-only)"
  [ -f "$b/bench_pd.py" ] && [ -f "$b/bench_fm.py" ] && [ -f "$b/test_bench_pd.py" ] \
    || fail "bench: $b (PDLANG_BENCH_SRC) has no bench_pd.py, bench_fm.py and test_bench_pd.py"
  echo "bench: PDLANG_BENCH_SRC is mounted at $b"
  cd "$ROOT" || fail "no repo root"
  export PDLANG_TREE="$ROOT"
  say "bench self-test ($b/test_bench_pd.py: bench_pd.py's pure helpers and file layout)"
  python3 "$b/test_bench_pd.py" || fail "bench: test_bench_pd.py failed"
  say "bench tier: bench_pd.py + bench_fm.py (pdlang hvcc/libpd/pdlang mode vs hvcc -O2 and the libpd library) — MEASUREMENT, not a claim"
  cargo build --release -q || fail "cargo build --release failed"
  local rbin="$CARGO_TARGET_DIR/release/pdlang"
  # shellcheck disable=SC2086
  python3 "$b/bench_pd.py" --bin "$rbin" ${BENCH_ARGS:-} || fail "bench_pd.py harness error"
  # shellcheck disable=SC2086
  python3 "$b/bench_fm.py" --bin "$rbin" ${BENCH_ARGS:-} || fail "bench_fm.py harness error"
  # "tier: PASS" = both harnesses ran (ci/logsum.py shows it); the numbers are never a verdict
  say "bench tier: PASS (both benches ran; numbers above and in $SCRATCH_DIR/bench/ are report-only — no perf claim, C6)"
}

# sweep tier: the full corpus sweep. Builds pdlang exactly as `full` does (cargo build, debug),
# then runs harness/sweep.py over harness/corpus.txt. Exit = sweep.py's (non-zero iff any row
# fails the bar). `full` runs the --quick form (sweep_quick). User args are ADDED to the
# defaults: --jobs 4 is kept unless the user passes --jobs.
sweep () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  local args=("$@") a has_jobs=0
  for a in "$@"; do
    case "$a" in --jobs|--jobs=*) has_jobs=1 ;; esac
  done
  [ $has_jobs -eq 1 ] || args=(--jobs 4 "${args[@]}")
  say "sweep: harness/sweep.py --corpus harness/corpus.txt ${args[*]}"
  python3 "$HARNESS/sweep.py" --bin "$BIN" --corpus "$HARNESS/corpus.txt" \
    --out "$SCRATCH_DIR/pdlang_sweep" "${args[@]}"
  rc=$?
  echo "sweep tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sweep: at least one corpus row fails the bar (sweep.py rc=$rc; failing rows listed above)"
  say "sweep tier: PASS (every corpus row passes the bar)"
}

# pdcheck: harness/pdcheck.py compiles every patch of corpus.txt, and the
# patches of the compliance suite's hvcc-mode `refused` rows (tests/cases/hvrefused.mk), with -fcompat=libpd (or --compat's mode) through the driver (-c),
# render-emit-mul and render-emit-ctx, and FAILS on a crash (exit 101 panic, a signal, a timeout,
# a non-zero exit with no diagnostic) or a missing patch; a clean refusal passes. `full` runs it
# per mode of PDREF_GATE_MODES on the binary build_candidates built (~5 s). Extra args are ADDED
# (e.g. --compat both: also hvcc mode, and the patches refused in one mode only).
pdcheck_run () {  # $1 = pdlang binary, rest = extra pdcheck.py args
  local bin="$1" t0 rc; shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "pdcheck: harness/pdcheck.py (every corpus patch, -fcompat=libpd unless --compat is given, -c / render-emit-mul / render-emit-ctx) $*"
  python3 "$HARNESS/pdcheck.py" --bin "$bin" --out "$SCRATCH_DIR/pdlang_pdcheck" "$@"
  rc=$?
  echo "pdcheck leg wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "pdcheck: a corpus patch crashed pdlang, or a patch is missing (pdcheck.py $* rc=$rc; listed above)"
}

# The compat modes `full` checks against libpd, ONE list: for each mode, `full` runs pdcheck, the
# gated pdref leg, the plibpd leg and the fmpd leg. Adding a mode is one word here.
PDREF_GATE_MODES="libpd pdlang"
PDREF_BASELINE="$HARNESS/baselines/pdref-pd.json"  # libpd mode's baseline; harness/baselines/README.md
# The held baseline of each mode (harness/baselines/pdref-held-<mode>.json), checked after
# $PDREF_BASELINE by the same rule; in the modes of PDREF_HOLD_INF_MODES an inf row there must stay inf.
PDREF_HELD_BASELINE="$HARNESS/baselines/pdref-held"  # + -<mode>.json
PDREF_HOLD_INF_MODES="libpd"

# Gated pdref leg: harness/pdref.py (vanilla Pd via libpd vs pdlang, the corpus's 250 renders) in
# <mode>, then harness/pdref_baseline.py against $PDREF_BASELINE, with
# harness/baselines/deviations-<mode>.txt when that file exists. FAILS on a row >= 90 dB in the
# baseline that is below it now (and not listed), a baseline row missing from the report, or a
# runner error. Then the same check against $PDREF_HELD_BASELINE-<mode>.json (with --hold-inf in
# PDREF_HOLD_INF_MODES); the deviations file applies to both. $3 replaces $PDREF_BASELINE only:
# TESTING ONLY (`ci/run.sh pdref-gate --baseline FILE`); `full` never passes it.
pdref_gate_run () {  # $1 = pdlang binary, $2 = compat mode, [$3 = baseline, testing only]
  local bin="$1" mode="$2" t0 rc cur base dev held m inf
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  base="${3:-$PDREF_BASELINE}"
  held="$PDREF_HELD_BASELINE-$mode.json"
  [ -f "$base" ] || fail "pdref gate ($mode): no baseline at $base"
  [ -f "$held" ] || fail "pdref gate ($mode): no held baseline at $held"
  inf=""
  for m in $PDREF_HOLD_INF_MODES; do [ "$m" = "$mode" ] && inf="--hold-inf"; done
  cur="$SCRATCH_DIR/pdlang_pdref_gate/pdref-$mode.json"
  mkdir -p "$SCRATCH_DIR/pdlang_pdref_gate"
  rm -f "$cur"
  say "pdref gate ($mode): harness/pdref.py --pdlang-arg=-fcompat=$mode vs $base and $held${inf:+ ($inf)}"
  python3 "$HARNESS/pdref.py" --bin "$bin" --pdlang-arg="-fcompat=$mode" \
    --out "$SCRATCH_DIR/pdlang_pdref_gate/$mode" --json "$cur"
  rc=$?
  [ $rc -eq 0 ] && [ -s "$cur" ] || fail "pdref gate ($mode): runner error (pdref.py rc=$rc, report $cur)"
  dev="$HARNESS/baselines/deviations-$mode.txt"
  [ -f "$dev" ] || dev=""
  python3 "$HARNESS/pdref_baseline.py" --baseline "$base" --current "$cur" --mode "$mode" ${dev:+--deviations "$dev"}
  rc=$?
  [ $rc -eq 0 ] || fail "pdref gate ($mode): a row >= 90 dB vs libpd in the baseline fell below it or is missing, or the comparator failed (pdref_baseline.py rc=$rc; FELL / MISSING rows listed above)"
  python3 "$HARNESS/pdref_baseline.py" --baseline "$held" --current "$cur" --mode "$mode" ${dev:+--deviations "$dev"} $inf
  rc=$?
  echo "pdref gate wall time ($mode): $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "pdref gate ($mode): a row of the held baseline $held fell (below 90 dB${inf:+, or off inf}) or is missing, or the comparator failed (pdref_baseline.py rc=$rc; FELL / MISSING rows listed above)"
  echo "pdref gate ($mode): PASS"
}

# pdref-gate tier: cargo build + the gated pdref leg of `full`, for each mode of PDREF_GATE_MODES.
# `--baseline FILE` compares against FILE instead of harness/baselines/pdref-pd.json (testing the gate only).
pdref_gate () {
  local base="" mode
  while [ $# -gt 0 ]; do
    case "$1" in
      --baseline) [ $# -ge 2 ] || fail "pdref-gate: --baseline needs a FILE"; base="$2"; shift 2 ;;
      *) fail "pdref-gate: unknown argument '$1' (only --baseline FILE)" ;;
    esac
  done
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  for mode in $PDREF_GATE_MODES; do
    pdref_gate_run "$BIN" "$mode" ${base:+"$base"}
  done
  say "pdref-gate tier: PASS"
}

# Driven OWL library leg: harness/plibpd.py renders the patches of harness/plib/gate-patches.txt
# in vanilla Pd (libpd, harness/pd_io_driver.c) and pdlang (-fcompat=<mode>), both with plib's
# events and audio input, and compares against harness/baselines/plibpd-<mode>.json. FAILS when a
# row that passed there (silent on both sides, or >= 90 dB) no longer does, a line-exact print /
# host-send trace stops being line-exact, a row that compiled becomes an error, a row is missing,
# a passing row rises to inf dB over a finite baseline dB (`ROSE`: retake the baseline with the
# change) or leaves inf for a finite dB still >= 90 (`LEFT_INF`), or the runner errors (rc 2, e.g.
# no OWL library: PDLANG_PLIB_SRC). Improved rows are reported (`IMPROVED`), never failures; a
# listed deviation excuses a fall and a LEFT_INF, never a ROSE. $3 replaces the baseline: TESTING
# ONLY (`ci/run.sh plibpd-gate --baseline FILE`).
plibpd_gate_run () {  # $1 = pdlang binary, $2 = compat mode, [$3 = baseline, testing only]
  local bin="$1" mode="$2" base="${3:-$HARNESS/baselines/plibpd-$2.json}" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  [ -f "$base" ] || fail "plibpd gate ($mode): no baseline at $base"
  say "plibpd gate ($mode): harness/plibpd.py --mode $mode vs $base (driven OWL library patches vs libpd)"
  python3 "$HARNESS/plibpd.py" --bin "$bin" --mode "$mode" --work "$SCRATCH_DIR/pdlang_plibpd_gate" \
    --json "$SCRATCH_DIR/pdlang_plibpd_gate/plibpd-$mode.full.json" --baseline "$base"
  rc=$?
  echo "plibpd gate wall time ($mode): $(( $(date +%s) - t0 )) s"
  [ $rc -eq 2 ] && fail "plibpd gate ($mode): runner error (plibpd.py rc=2)"
  [ $rc -eq 0 ] || fail "plibpd gate ($mode): a row fell below 90 dB / lost its silence, a trace stopped being line-exact, a row became an error or is missing, or a passing row moved to or from inf dB (plibpd.py rc=$rc; FELL / TRACE / NEWERR / MISSING / ROSE / LEFT_INF rows above)"
  echo "plibpd gate ($mode): PASS"
}

# plibpd-gate tier: cargo build + `full`'s driven OWL library leg, per mode of PDREF_GATE_MODES.
plibpd_gate () {
  local base="" mode
  while [ $# -gt 0 ]; do
    case "$1" in
      --baseline) [ $# -ge 2 ] || fail "plibpd-gate: --baseline needs a FILE"; base="$2"; shift 2 ;;
      *) fail "plibpd-gate: unknown argument '$1' (only --baseline FILE)" ;;
    esac
  done
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  for mode in $PDREF_GATE_MODES; do
    plibpd_gate_run "$BIN" "$mode" ${base:+"$base"}
  done
  say "plibpd-gate tier: PASS"
}

# FascinationMachine vs libpd leg: harness/fmpd.py renders FascinationMachineI..V for 1 s and
# FascinationMachineII for 4 s in vanilla Pd (libpd, harness/pd_render_driver.c) and pdlang
# (-fcompat=<mode>), and compares against harness/baselines/fmpd-<mode>.json, with
# harness/baselines/fmpd-deviations-<mode>.txt when it exists. FAILS when an unlisted row is below
# its baseline by more than 0.1 dB (a row >= 90 dB in its baseline that stays >= 90 dB is held,
# reported MOVED) or below 90 dB, a listed row is below 80 dB, a row is an error, a baseline
# row is missing or a row is not in the baseline, or the runner errors (rc 2, e.g. no
# FascinationMachine corpus: PDLANG_FM_SRC). $3 replaces the baseline and $4 the deviations file:
# TESTING ONLY (`ci/run.sh fmpd-gate --baseline FILE --deviations FILE`).
fmpd_gate_run () {  # $1 = pdlang binary, $2 = compat mode, [$3 = baseline, $4 = deviations file; testing only]
  local bin="$1" mode="$2" base="${3:-$HARNESS/baselines/fmpd-$2.json}" dev="${4:-}" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  [ -f "$base" ] || fail "fmpd gate ($mode): no baseline at $base"
  say "fmpd gate ($mode): harness/fmpd.py --mode $mode vs $base (FascinationMachine I-V vs libpd)"
  python3 "$HARNESS/fmpd.py" --bin "$bin" --mode "$mode" --work "$SCRATCH_DIR/pdlang_fmpd_gate" \
    --json "$SCRATCH_DIR/pdlang_fmpd_gate/fmpd-$mode.full.json" --baseline "$base" ${dev:+--deviations "$dev"}
  rc=$?
  echo "fmpd gate wall time ($mode): $(( $(date +%s) - t0 )) s"
  [ $rc -eq 2 ] && fail "fmpd gate ($mode): runner error (fmpd.py rc=2)"
  [ $rc -eq 0 ] || fail "fmpd gate ($mode): a row fell below its baseline (both >= 90 dB is held) or 90 dB unlisted, a listed row is below 80 dB, a row is an error, missing or not in the baseline (fmpd.py rc=$rc; FELL / BELOW90 / BELOW80 / ERROR / MISSING / NEW rows above)"
  echo "fmpd gate ($mode): PASS"
}

# fmpd-gate tier: cargo build + `full`'s FascinationMachine vs libpd leg, per mode of PDREF_GATE_MODES.
# --baseline FILE / --deviations FILE replace the mode's files (testing the gate only; FILE is used for every mode).
fmpd_gate () {
  local base="" dev="" mode
  while [ $# -gt 0 ]; do
    case "$1" in
      --baseline) [ $# -ge 2 ] || fail "fmpd-gate: --baseline needs a FILE"; base="$2"; shift 2 ;;
      --deviations) [ $# -ge 2 ] || fail "fmpd-gate: --deviations needs a FILE"; dev="$2"; shift 2 ;;
      --modes) [ $# -ge 2 ] || fail "fmpd-gate: --modes needs a list"; PDREF_GATE_MODES="$2"; shift 2 ;;
      *) fail "fmpd-gate: unknown argument '$1' (only --baseline FILE, --deviations FILE, --modes 'M...')" ;;
    esac
  done
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  for mode in $PDREF_GATE_MODES; do
    fmpd_gate_run "$BIN" "$mode" "${base:-$HARNESS/baselines/fmpd-$mode.json}" "$dev"
  done
  say "fmpd-gate tier: PASS"
}

# plibpd tier: REPORT-ONLY, cargo build + harness/plibpd.py [args] (default --mode libpd, the gated
# library patches; `--rows FILE`, `--json FILE`, `--baseline FILE` as in its docstring). Exits non-zero
# only on a runner error, or with --baseline on a gate failure.
plibpd () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "plibpd self-test (harness/test_plibpd.py)"
  python3 "$HARNESS/test_plibpd.py" || fail "harness/test_plibpd.py failed"
  say "plibpd: harness/plibpd.py (driven OWL library patches, vanilla Pd vs pdlang)"
  python3 "$HARNESS/plibpd.py" --bin "$BIN" --work "$SCRATCH_DIR/pdlang_plibpd" "$@"
  rc=$?
  echo "plibpd tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "plibpd: rc=$rc (2 = runner error, 1 = a --baseline gate failure)"
  say "plibpd tier: done"
}

pdcheck () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"  # a later `--bin X` in the args checks X instead (argparse: last wins)
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "pdcheck self-test (harness/test_pdcheck.py)"
  python3 "$HARNESS/test_pdcheck.py" || fail "harness/test_pdcheck.py failed"
  pdcheck_run "$BIN" "$@"
  say "pdcheck tier: PASS"
}

# tests: the compliance test suite (tests/, tests/README.md), GATED, a leg of `full` (after
# the fmpd legs): the self-tests of tests/tools/coverage.py (its covdiff), tests/checks/_dsp.py (the trace and audio
# checks' compares: NaN-aware text, trace-value's numbers, the audio NaN rule) and tests/tools/absdeps.py (the
# abstraction lookup behind each row's prerequisites and validate's missing-abstraction check), then `make -C tests extlib`
# (tests/tools/extlib.sh: the C externals library of externals/build.sh built for native, wasm32 and arm with every
# class, the arm library's stdio / heap / syscall references and the `.bss` of its runtime object, the arm caps no
# descriptor bounds (externals/ext_pool_check.sh and its self-test) and the runtime's formatter vs vsnprintf (externals/test_extrt_fmt.c);
# the libraries it builds in the build dir are the ones the -extlib rows link), then `make -C tests validate check`
# with the leg's pdlang. validate checks the row files
# (tests/cases/*.mk) against tests/deviations.tsv and tests/checks/; check renders each golden with
# libpd, or an hvcc golden with mainline hvcc's own C (twice, kept only when both renders agree), compiles and
# renders each row with pdlang and runs its checks; each hvcc-golden row also as pdlang's wasm32 build under wasmtime
# and its thumbv7em build linked (tests/README.md "Targets"). FAILS on a validate error, a FAIL or a missing result. The
# build and the goldens go to $SCRATCH_DIR (the build dir fresh each run, the goldens kept: make re-renders one
# whose patch, an abstraction it loads, oracle, libpd or hvcc changed); nothing is written in the tree. With
# PDLANG_GOLDEN_CACHE set (ci/container.sh mounts it), the goldens come from that shared cache when an entry was
# rendered from the same inputs (GOLDEN_CACHE, tests/README.md "Golden cache"), and the log has a `golden: <n>
# rendered, <m> from cache` line. The OWL map (inexact_map, from $PDLANG_OWLPROG_SRC) is the inexact probes'
# OWL_HOSTMATH; without OwlProgram the leg says so and passes none, so their -fmathowl / -fsingleowl rows fail.
# The `tests wall time:` line covers every step; the `tests step wall times:` line before it (kept in the gate
# summary, ci/logsum.py WALL) splits it into the extlib step and the validate check step (the validate and check
# sub-makes' parse of every row's rules in tests/rules.mk, its tools/cases.py calls and the writing of derived.mk and
# absdeps.mk included, counts in the second; the extlib step's sub-make reads only the libraries' rules), so a
# change in the leg's time can be put on a step from one log. Host load moves these times: compare two commits only
# in runs made back to back on one host. A per-recipe timing of the suite (each recipe line's wall and CPU time) is a make SHELL wrapper:
# tests/README.md "Timing the suite".
tests_run () {  # $1 = pdlang binary
  local bin="$1" t0 t1 t2 rc b="$SCRATCH_DIR/pdlang_tests" g="$SCRATCH_DIR/pdlang_tests_golden"
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  rm -rf "$b"
  python3 tests/tools/coverage.py --self-test || fail "tests: tests/tools/coverage.py --self-test failed"
  python3 tests/checks/_dsp.py --self-test || fail "tests: tests/checks/_dsp.py --self-test failed"
  python3 tests/checks/_fma.py --self-test || fail "tests: tests/checks/_fma.py --self-test failed"
  python3 tests/tools/absdeps.py --self-test || fail "tests: tests/tools/absdeps.py --self-test failed"
  say "tests: make -C tests extlib (the C externals library's own checks, tests/tools/extlib.sh)"
  t1=$(date +%s)
  make --no-print-directory -C tests extlib BUILD="$b" > "$b.extlib.log" 2>&1
  rc=$?
  t1=$(( $(date +%s) - t1 ))
  grep -E "^(extlib: |FAIL )" "$b.extlib.log"
  [ $rc -eq 0 ] || { tail -n 20 "$b.extlib.log"; fail "tests: make -C tests extlib failed (rc=$rc, $b.extlib.log)"; }
  # The inexact probes' -fmathowl / -fsingleowl rows link the OWL map (tests/rules.mk OWL_HOSTMATH): built from
  # $PDLANG_OWLPROG_SRC (inexact_map); without it those rows fail, each naming OWL_HOSTMATH.
  local owl=
  if inexact_map; then
    owl="$SCRATCH_DIR/pdlang_inexact/owlmap/libowl_hostmath.a"
    say "tests: OWL_HOSTMATH=$owl"
  else
    say "tests: PDLANG_OWLPROG_SRC is not mounted, so there is no OWL map: no OWL_HOSTMATH, and the -fmathowl / -fsingleowl rows fail"
  fi
  say "tests: make -C tests validate check (-j $(sweep_quick_jobs))"
  t2=$(date +%s)
  make --no-print-directory -C tests validate check PDLANG="$bin" BUILD="$b" GOLDEN="$g" ${owl:+OWL_HOSTMATH="$owl"} \
    ${PDLANG_GOLDEN_CACHE:+GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE"} -j"$(sweep_quick_jobs)" > "$b.log" 2>&1
  rc=$?
  t2=$(( $(date +%s) - t2 ))
  grep -E "^(validate|check|golden|FAIL|MISSING|ERROR|NOTE)[: ]" "$b.log"
  echo "tests step wall times: extlib $t1 s, validate check $t2 s"
  echo "tests wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || { tail -n 5 "$b.log"; fail "tests: make -C tests validate check failed (rc=$rc, $b.log)"; }
  grep -qE "^check: [0-9]+ passed, 0 failed, 0 missing" "$b.log" || fail "tests: no clean check total line ($b.log)"
  echo "tests: PASS (the C externals library's checks pass, tests/cases/*.mk valid against tests/deviations.tsv, every check of every row passes)"
}

tests () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  tests_run "$BIN"
  say "tests tier: PASS"
}

# cyclone-ext / else-ext: GATED, but NOT legs of `quick` or `full` (they never read these repos): one externals library
# repo each, run by ext_lib with the repo's label, the variable it is mounted from and its pin file. cyclone-ext: the
# pdlang-cyclone repo, PDLANG_CYCLONE_SRC, ci/cyclone.pin; else-ext: the pdlang-else repo, PDLANG_ELSE_SRC, ci/else.pin.
# ci/container.sh mounts each read-only (ci/README.md "Inputs"). The steps, the same for every library repo:
#   1. The mount must exist, and the git tree of its files must be the one the pin file names (the tree, not a commit:
#      it is the same after a merge commit). The tree is computed from the files themselves, in a scratch git dir, so
#      an uncommitted change counts and the checkout's own .git (outside the mount for a worktree) is not read.
#   2. `make -C <repo> check PDLANG=<this tree> BIN=<its debug pdlang> O=<scratch>`: the repo's provenance, its
#      descriptors regenerated through harness/ext_descgen.py --manifest and equal byte for byte to the committed ones,
#      its classes created in libpd with their descriptors' lets, each descriptor read by BIN (check-parse: a one-box
#      patch of its class compiled with --ext-path=<repo>/descriptors, failing on an `[ext-descriptor]` refusal), and
#      its library built for native, wasm32 and arm (externals/build.sh --classes).
#      Then externals/ext_pool_check.sh --classes over the repo's classes (its manifest, include dirs and descriptors) against
#      the arm caps no descriptor bounds (the symbols, their characters, the chain words of one instance), with the
#      outgrown pools the repo records (--known <repo>/tests/arm-pools-known.txt; a line of a pool the compiler sizes per
#      patch is reported as not checked): any other cap outgrown, or a known one grown past its recorded use, fails naming
#      the pool, which tampered copies of externals/build.sh (CHAIN_WORDS one below the use; MAX_SYMS one below, without
#      the known file's `symbols` line) must show.
#   3. `make -C <repo> suite`: its tests/suite family (the tests/pd, tests/signal and tests/lib patches, written by its
#      scripts/gen_suite.py) through this tree's compliance suite, `make -C tests validate check` with the suite's
#      locations in the repo (tests/README.md "Running another repository's rows"): every row in libpd and pdlang mode,
#      `exact` and `trace` against vanilla Pd running the real external (the `ORACLE_C` goldens) but the checks below
#      exact its deviations.tsv explains, every compile with --ext-path=<repo>/descriptors; the tests/lib patches'
#      `EXT_LIB` rows link a library of their classes alone (the object carries the runtime), native == wasm32 bit for bit, and for
#      thumbv7em with the OWL flags, its header naming the setup symbols. Then the repo's first tests/lib patch (by
#      name) without --ext-path must be refused as an unknown class, naming the first of its `#X obj` boxes whose class
#      the manifest lists (cyclone: avg~ of pextlib_a_avg_phasor.pd): the compiler embeds none of the repo's classes.

# ext_lib_tree DIR GITDIR: the git tree id of DIR's files (`git rev-parse HEAD^{tree}` of a clean checkout of it)
ext_lib_tree () {
  local g="$2"
  rm -rf "$g"
  git init -q --bare "$g" || return 1
  git --git-dir="$g" --work-tree="$1" -C "$1" add -A . || return 1
  git --git-dir="$g" write-tree
}

# ext_lib LABEL VAR PIN: the tier LABEL-ext on the repo pdlang-LABEL, mounted from the variable named VAR, at the tree
# the file PIN (relative to the root) names
ext_lib () {
  local l="$1" var="$2" pin="$3" c w want got t0 b inc rc n p cls
  c="${!var:-}"
  t0=$(date +%s)
  versions
  say "$l-ext: the $l repo's mount and its pin"
  [ -n "$c" ] && [ -d "$c" ] \
    || fail "$l-ext: the $l externals repo is not mounted: set $var to the host path of a pdlang-$l checkout (ci/container.sh mounts it read-only)"
  [ -f "$c/manifest.txt" ] && [ -f "$c/Makefile" ] || fail "$l-ext: $c ($var) has no manifest.txt and Makefile"
  want=$(awk '!/^#/ && NF { print $1; exit }' "$ROOT/$pin")
  [ -n "$want" ] || fail "$l-ext: no tree id in $ROOT/$pin"
  w="$SCRATCH_DIR/pdlang_${l}_ext"
  rm -rf "$w"
  mkdir -p "$w"
  got=$(ext_lib_tree "$c" "$w/tree.git") || fail "$l-ext: cannot compute the git tree of $c"
  # PDLANG_EXT_NO_PIN=1, a dry run of a changed repo before its pin moves: every step but this compare, and a
  # non-zero exit at the end, so a dry run is never read as the leg's PASS
  if [ "${PDLANG_EXT_NO_PIN:-}" = 1 ]; then
    echo "$l-ext: DRY RUN (PDLANG_EXT_NO_PIN=1): $var is mounted at $c, its tree $got; the pin was not checked ($pin pins $want)"
  else
    [ "$got" = "$want" ] \
      || fail "$l-ext: the $l repo ($var) has the tree $got, $pin pins $want: test this pdlang with the pinned $l tree, or move the pin"
    echo "$l-ext: $var is mounted at $c, its tree $got is the pin's"
  fi

  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"

  say "$l-ext: make check in the $l repo (provenance, descriptors, lets, each descriptor parsed by pdlang, the library for native, wasm32 and arm)"
  make -C "$c" check PDLANG="$ROOT" BIN="$BIN" O="$w/make" > "$w/make.log" 2>&1 \
    || { tail -n 40 "$w/make.log"; fail "$l-ext: make check failed in the $l repo ($w/make.log)"; }
  grep -E '^(check|check-[a-z]+|descriptors): |^externals/build.sh ' "$w/make.log"

  say "$l-ext: the $l classes fit the pools of the arm runtime (externals/ext_pool_check.sh --classes, the repo's known outgrown pools)"
  # the classes as the repo's `make lib` lists them (its Makefile), its include dirs, its descriptors
  awk -F '|' '!/^ *#/ && /\|/ { gsub(/ /, "", $1); gsub(/ /, "", $3); print $1 ":" $3 }' "$c/manifest.txt" > "$w/pool.classes.in"
  inc=$(awk '$1 == "include" && !/\|/ { for (i = 2; i <= NF; i++) printf " --inc %s/%s", root, $i }' root="$c" "$c/manifest.txt")
  # shellcheck disable=SC2086
  sh "$ROOT/externals/ext_pool_check.sh" --known "$c/tests/arm-pools-known.txt" --classes "$w/pool.classes.in" --src "$c" $inc \
    --desc-dir "$c/descriptors" > "$w/ext_pool_check.log" 2>&1; rc=$?
  cat "$w/ext_pool_check.log"
  [ "$rc" = 0 ] || fail "$l-ext: a $l class outgrows a pool of the arm runtime (externals/ext_pool_check.sh exit $rc; the FAIL line above names the pool)"
  # a copy of externals/build.sh with CHAIN_WORDS one below the measured use fails the chain-words pool; one with MAX_SYMS
  # one below, checked with a copy of the known file without its `symbols` line, fails the symbols pool
  n=$(awk '$1 == "chain" && $2 == "words" && $3 == "of" {print $6; exit}' "$w/ext_pool_check.log")
  [ -n "$n" ] || fail "$l-ext: no chain words line in $w/ext_pool_check.log"
  sed "s/-DCHAIN_WORDS=[0-9][0-9]*/-DCHAIN_WORDS=$((n - 1))/" "$ROOT/externals/build.sh" > "$w/pool_build.sh"
  # shellcheck disable=SC2086
  EXT_POOL_BUILD_SH="$w/pool_build.sh" sh "$ROOT/externals/ext_pool_check.sh" --known "$c/tests/arm-pools-known.txt" \
    --classes "$w/pool.classes.in" --src "$c" $inc --desc-dir "$c/descriptors" > "$w/ext_pool_chain.log" 2>&1; rc=$?
  grep -E '^FAIL: chain words of one instance: ' "$w/ext_pool_chain.log" && [ "$rc" = 1 ] \
    || { cat "$w/ext_pool_chain.log"; fail "$l-ext: CHAIN_WORDS=$((n - 1)) gave exit $rc and no FAIL line naming the chain-words pool"; }
  n=$(awk '$1 == "symbols" {print $2; exit}' "$w/ext_pool_check.log")
  [ -n "$n" ] || fail "$l-ext: no symbols line in $w/ext_pool_check.log"
  sed "s/-DMAX_SYMS=[0-9][0-9]*/-DMAX_SYMS=$((n - 1))/" "$ROOT/externals/build.sh" > "$w/pool_build.sh"
  grep -v '^symbols|' "$c/tests/arm-pools-known.txt" > "$w/pool_known.txt"
  # shellcheck disable=SC2086
  EXT_POOL_BUILD_SH="$w/pool_build.sh" sh "$ROOT/externals/ext_pool_check.sh" --known "$w/pool_known.txt" \
    --classes "$w/pool.classes.in" --src "$c" $inc --desc-dir "$c/descriptors" > "$w/ext_pool_syms.log" 2>&1; rc=$?
  grep -E '^FAIL: symbols: ' "$w/ext_pool_syms.log" && [ "$rc" = 1 ] \
    || { cat "$w/ext_pool_syms.log"; fail "$l-ext: MAX_SYMS=$((n - 1)) gave exit $rc and no FAIL line naming the symbols pool"; }

  say "$l-ext: make suite in the $l repo (its tests/suite rows through make -C tests validate check, -j $(sweep_quick_jobs))"
  make --no-print-directory -C "$c" suite PDLANG="$ROOT" BIN="$BIN" O="$w/suite" \
    ${PDLANG_GOLDEN_CACHE:+GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE"} -j"$(sweep_quick_jobs)" > "$w/suite.log" 2>&1
  rc=$?
  grep -E "^(validate|check|golden|FAIL|MISSING|ERROR|NOTE)[: ]" "$w/suite.log"
  [ $rc -eq 0 ] || { tail -n 5 "$w/suite.log"; fail "$l-ext: make suite failed in the $l repo (rc=$rc, $w/suite.log)"; }
  grep -qE "^check: [0-9]+ passed, 0 failed, 0 missing" "$w/suite.log" || fail "$l-ext: no clean check total line ($w/suite.log)"

  say "$l-ext: without --ext-path a $l class is an unknown class (the compiler embeds none)"
  # the repo's first tests/lib patch by name, and the first class of the manifest one of its `#X obj` boxes creates
  p=""
  for b in "$c"/tests/lib/*.pd; do [ -f "$b" ] && { p="$b"; break; }; done
  [ -n "$p" ] || fail "$l-ext: the $l repo has no tests/lib patch ($c/tests/lib/*.pd) to compile without --ext-path"
  cls=$(awk -F '|' 'FNR == NR { if (!/^ *#/ && /\|/) { gsub(/ /, "", $1); m[$1] = 1 } next }
          { split($0, f, " ") }
          f[1] == "#X" && f[2] == "obj" { k = f[5]; sub(/[;,]$/, "", k); if (k in m) { print k; exit } }' \
        "$c/manifest.txt" "$p")
  [ -n "$cls" ] || fail "$l-ext: no #X obj box of $p creates a class of $c/manifest.txt"
  ! "$BIN" -c -fcompat=pdlang -march=x86-64 "$p" -o "$w/unknown_none.o" 2> "$w/unknown_none.err" \
    || fail "$l-ext: the $cls patch $p compiled without --ext-path (the compiler embeds a $l descriptor)"
  grep -qF "unknown object class '$cls'" "$w/unknown_none.err" \
    || { cat "$w/unknown_none.err"; fail "$l-ext: the $cls patch $p without --ext-path is not refused as an unknown class '$cls'"; }
  echo "$l-ext wall time: $(( $(date +%s) - t0 )) s"
  if [ "${PDLANG_EXT_NO_PIN:-}" = 1 ]; then
    echo "$l-ext: every step after the pin check passed on the tree $got"
    echo "$l-ext: DRY (pin not checked)"
    exit 4
  fi
  echo "$l-ext: PASS (the $l repo at the pinned tree $got: make check; its classes fit the arm runtime's symbol, symbol-character and chain-word caps; every row of its tests/suite family (tests/pd, tests/signal, tests/lib) in libpd and pdlang mode with --ext-path, exact vs libpd running its C but where its deviations.tsv says, its tests/lib patches also linked with their classes and the runtime alone, native == wasm32 bit for bit and for thumbv7em; $cls without --ext-path an unknown class)"
}

# fm tier: REPORT-ONLY, NOT in `full`. harness/fm_report.py on the
# FascinationMachine corpus (mounted read-only by ci/container.sh, PDLANG_FM_SRC): one line per top-level patch --
# hvcc's result, then pdlang's first refusal or (once it compiles for native + wasm + ARM) its parity result.
# Exits 0 whatever the per-patch result; non-zero only on a runner error.
fm () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "fm: harness/fm_report.py (FascinationMachine I..V, report-only)"
  python3 "$HARNESS/fm_report.py" --pdlang "$BIN" --scratch "$SCRATCH_DIR/pdlang_fm" "$@"
  rc=$?
  echo "fm wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "fm: runner error (rc=$rc)"
  say "fm tier: done (report-only)"
}

# fm gate leg: in `full`, harness/fm_report.py on every FascinationMachine patch that matches hvcc
# (FM_GATE_PATCHES: I-V), each with its own parameter events (FM_GATE_ROWS: `<patch>:<events dir>`;
# fm_report.py takes one --events-dir, so each patch runs in its own call, rc = the first failure):
# hvcc native + emcc vs pdlang native + wasm (aN / aW inf or >= 90 dB, trace + descriptor MATCH, ARM
# links). FAILS unless every line is `PARITY MATCH`. II runs with in-range events (declared host
# ranges are the default) and its two `fmperc~` noise seeds mapped structurally by
# param_vectors.hvcc_seeds.
FM_GATE_PATCHES=(FascinationMachineI.pd FascinationMachineII.pd FascinationMachineIII.pd FascinationMachineIV.pd
                 FascinationMachineV.pd)
FM_GATE_ROWS=("FascinationMachineI.pd:$HARNESS/testdata/fm10" "FascinationMachineII.pd:$HARNESS/testdata/fm12"
              "FascinationMachineIII.pd:$HARNESS/testdata/fm6" "FascinationMachineIV.pd:$HARNESS/testdata/fm9"
              "FascinationMachineV.pd:$HARNESS/testdata/fm8")
fm_gate_run () {
  local bin="$1" t0 rc=0 r g ev
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "fm gate: harness/fm_report.py --gate ${FM_GATE_PATCHES[*]} (FascinationMachine patches that match hvcc; the rest report-only)"
  for r in "${FM_GATE_ROWS[@]}"; do
    g="${r%%:*}"; ev="${r#*:}"
    python3 "$HARNESS/fm_report.py" --pdlang "$bin" --scratch "$SCRATCH_DIR/pdlang_fm_gate" \
      --events-dir "$ev" --top "$g" --gate "$g"
    r=$?
    [ $rc -eq 0 ] && rc=$r
  done
  echo "fm gate wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "fm gate: a gated FascinationMachine patch no longer matches hvcc (or a runner error) (rc=$rc)"
  echo "fm gate: PASS (${FM_GATE_PATCHES[*]}: PARITY MATCH native + wasm vs hvcc native + emcc)"
}

# pdref tier: REPORT-ONLY (`full` gates it per mode: pdref_gate_run). harness/pdref.py: vanilla Pd
# (libpd, the image's /opt/libpd) vs hvcc vs pdlang, native, per row of harness/corpus.txt (default; pass
# `--rows FILE` to replace it, e.g. harness/pdref-rows.txt). pd is rendered --n-pd times (default 2, separate
# processes) for its intra-pd SNR; hvcc is one build. Prints per-row SNRs, then the band summary.
# Exits 0 whatever the per-row result; non-zero only on a runner error (crash, missing libpd).
pdref () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "pdref self-test (harness/test_pdref.py)"
  python3 "$HARNESS/test_pdref.py" || fail "harness/test_pdref.py failed"
  say "pdref: harness/pdref.py (vanilla Pd vs hvcc vs pdlang, report-only)"
  # no --bin: pdref.py defaults to $CARGO_TARGET_DIR/debug/pdlang, the binary built above
  python3 "$HARNESS/pdref.py" --out "$SCRATCH_DIR/pdlang_pdref" "$@"
  rc=$?
  echo "pdref tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "pdref: runner error (rc=$rc)"
  say "pdref tier: done (report-only)"
}

# plib tier: REPORT-ONLY, NOT in `full`. harness/plib/plib_report.py on the
# OWL patch library (mounted read-only by ci/container.sh, PDLANG_PLIB_SRC): one line per patch with a source file --
# hvcc's verdict, pdlang's (MATCH / MATCH-SILENT / REFUSED + first diagnostic / MISMATCH / LIMIT) and whether hvcc's
# render under the generated events is silent; then the tallies, the refusal breakdown and ACID_Groovebox's line.
# Exits 0 whatever the per-patch result; non-zero only on a runner error (missing corpus / binary / stale map).
plib () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "plib self-test (harness/test_plib.py: main-file rule, events, seed mapping, refusal causes)"
  python3 "$HARNESS/test_plib.py" || fail "harness/test_plib.py failed"
  say "plib: harness/plib/plib_report.py (OWL patch library, report-only)"
  python3 "$HARNESS/plib/plib_report.py" --pdlang "$BIN" --scratch "$SCRATCH_DIR/pdlang_plib" "$@"
  rc=$?
  echo "plib wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "plib: runner error (rc=$rc)"
  say "plib tier: done (report-only)"
}

# plib gate leg: harness/plib/plib_report.py --gate runs the OWL library patches listed in
# harness/plib/gate-patches.txt (those that match hvcc) and FAILS when one no longer keeps its pinned
# MATCH / MATCH-SILENT verdict. A host without the library fails (like fm-gate without the
# FascinationMachine corpus): plib_report.py exits 2 naming PDLANG_PLIB_SRC. Extra args go to
# plib_report.py (`--gate FILE`, `--gate-all`, `--jobs N`).
plib_gate_run () {
  local bin="$1" t0 rc; shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "plib gate self-test (harness/test_plib.py: gate-list parsing + verdict check, event generator, seeds, causes)"
  python3 "$HARNESS/test_plib.py" || fail "harness/test_plib.py failed"
  say "plib gate: harness/plib/plib_report.py --gate (OWL library patches that match hvcc; the rest report-only via ci/run.sh plib)"
  python3 "$HARNESS/plib/plib_report.py" --pdlang "$bin" --scratch "$SCRATCH_DIR/pdlang_plib_gate" --gate "$@"
  rc=$?
  echo "plib gate wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "plib gate: a gated OWL library patch no longer matches hvcc (rc=1) or a runner error (rc=2) (rc=$rc)"
  echo "plib gate: PASS (every patch of harness/plib/gate-patches.txt keeps its MATCH / MATCH-SILENT verdict vs hvcc)"
}

plib_gate () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  plib_gate_run "$BIN" "$@"
  say "plib-gate tier: PASS"
}

fm_gate () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  fm_gate_run "$BIN"
  say "fm-gate tier: PASS"
}

# midi gate leg of `full`: harness/midi_vectors.py --midi-out --gate, hvcc's tests/test_midi.py and
# tests/test_midi_out.py vectors (every method hvcc's own tests run: its @SkipTest test_midiin / test_midiout
# are not passes there either, docs/HVCC-SCOPE.md) driven by host MIDI input (the committed event list
# harness/midi_test_events.txt): pdlang native + wasm32 vs the golden and hvcc's build (native + emcc), and the
# thumbv7em link. hvcc's side comes from the reference store's midi route (`midi-ref`), so a verify run
# (PDLANG_REFCACHE=verify) rebuilds and checks every midi entry. FAILS unless every row is PASS (--gate: an
# ORACLE-BLOCKED row, hvcc's build or its stored reference disagreeing with the golden, fails too) or on a
# runner error. The suite's tests/cases/hvmidi.mk rows (the same vectors and the MIDI probes, through the
# suite's own hvcc oracle) are the tests leg's.
midi_gate_run () {
  local bin="$1" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "midi gate: harness/midi_vectors.py --midi-out --gate (hvcc's test_midi.py + test_midi_out.py vectors vs hvcc's build)"
  python3 "$HARNESS/midi_vectors.py" --pdlang "$bin" --midi-out --gate --scratch "$SCRATCH_DIR/pdlang_midi_gate"
  rc=$?
  echo "midi gate wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "midi gate: a MIDI vector row is not PASS, or a runner error (midi_vectors.py rc=$rc; rows above)"
  echo "midi gate: PASS (hvcc's test_midi.py + test_midi_out.py vectors: pdlang native + wasm32 vs the golden and hvcc native + emcc, thumbv7em linked)"
}

midi_gate () {
  versions
  build_candidates
  midi_gate_run "$BIN"
  say "midi-gate tier: PASS"
}

# inexact: REPORT-ONLY (`full` runs inexact_gate_run below): the tolerance leg of the inexact build flags
# (docs/DESIGN-inexact.md section 4, harness/inexact/leg.py). cargo build, the OWL map
# (harness/inexact/build_owl_hostmath.sh from $PDLANG_OWLPROG_SRC, into $SCRATCH_DIR/pdlang_inexact/owlmap), then
# each row rendered with the inexact spec (default pdlang+fmath=host; the candidate linked with the map) and the
# default spec of its mode, judged by tolerance.py against the row's patch-level limit (library and FM rows; the
# inexact probes are compliance-suite rows, tests/cases/inexact.mk). Args go to leg.py (--spec SPEC, --rows FILE
# of library / FM rows, --json OUT, the negative control's --owl-tables fallback / --err-scale K, ...). FAILS on a
# runner error, or a row FAIL / ERROR / LIBM-LEFT.
inexact_map () {  # build the OWL map into $SCRATCH_DIR/pdlang_inexact/owlmap; rc 1 when OwlProgram is not mounted
  local map="$SCRATCH_DIR/pdlang_inexact/owlmap"
  mkdir -p "$map"
  [ -n "${PDLANG_OWLPROG_SRC:-}" ] && [ -d "$PDLANG_OWLPROG_SRC" ] || return 1
  say "inexact: the OWL -fmath=host map (harness/inexact/build_owl_hostmath.sh, $PDLANG_OWLPROG_SRC)"
  sh "$HARNESS/inexact/build_owl_hostmath.sh" "$map" > "$map/build.log" 2>&1 \
    || { tail -n 20 "$map/build.log"; fail "inexact: build_owl_hostmath.sh failed ($map/build.log)"; }
}

# inexact gate, a leg of `full`: the tolerance leg (harness/inexact/leg.py --gate) on the specs of
# leg.py's GATED_SPECS (pdlang, libpd and hvcc +fmath=host; pdlang and libpd +fprecision=single, with and without
# +fmath=host), each library and FM row against its patch-level limit (a row without one that is not REPORT_ONLY is
# NO-LIMIT; the inexact probes are the tests leg's rows, tests/cases/inexact.mk). FAILS on a row FAIL / ERROR / LIBM-LEFT / NO-LIMIT or a runner error.
# Without $PDLANG_OWLPROG_SRC there is no OWL map: says so and skips the -fmath=host specs, but still runs the
# fprecision=single specs that need no map (leg.py accepts a missing --hostmath for a spec without fmath=host);
# without $PDLANG_FM_SRC / $PDLANG_PLIB_SRC leg.py says so and runs the other rows.
# The leg compiles every row two to three times per spec, about 80% of its time: it builds and uses the release pdlang
# of this tree (cargo build --release, its time in the wall time below), whose objects are byte for byte the debug
# build's and which compiles a library row about 6 times faster (the slowest, _Lich_Polysequencer: 37 s debug, 6 s
# release). It takes no binary: an argument is ignored.
INEXACT_GATE_SPECS="pdlang+fmath=host libpd+fmath=host hvcc+fmath=host pdlang+fprecision=single libpd+fprecision=single pdlang+fprecision=single+fmath=host libpd+fprecision=single+fmath=host"
inexact_gate_run () {
  local bin t0 rc=0 r spec have_map run_specs skip_specs
  t0=$(date +%s)
  say "inexact gate: cargo build --release (the leg's pdlang)"
  cd "$SRC" || fail "cannot cd to $SRC"
  cargo build --release -q || fail "inexact gate: cargo build --release failed"
  bin="$CARGO_TARGET_DIR/release/pdlang"
  [ -x "$bin" ] || fail "inexact gate: release pdlang not found at $bin"
  echo "inexact gate: release build ready after $(( $(date +%s) - t0 )) s"
  cd "$ROOT" || fail "no repo root"
  # The fmath=host specs need the OWL map; the fprecision=single specs (without fmath=host) do not. When the map
  # cannot be built, skip the fmath=host specs and still run the rest (leg.py accepts a missing --hostmath there).
  if inexact_map; then
    have_map=1
    run_specs=$INEXACT_GATE_SPECS
    skip_specs=""
  else
    have_map=0
    run_specs=""
    skip_specs=""
    for spec in $INEXACT_GATE_SPECS; do
      case "$spec" in
        *fmath=host*) skip_specs="$skip_specs $spec" ;;
        *) run_specs="$run_specs $spec" ;;
      esac
    done
    run_specs=${run_specs# }
    skip_specs=${skip_specs# }
    say "inexact gate: PDLANG_OWLPROG_SRC is not mounted, so there is no OWL map: skipping the -fmath=host specs ($skip_specs); running the rest ($run_specs)"
  fi
  for spec in $run_specs; do
    say "inexact gate ($spec): harness/inexact/leg.py --gate"
    if [ "$have_map" -eq 1 ]; then
      python3 "$HARNESS/inexact/leg.py" --bin "$bin" --hostmath "$SCRATCH_DIR/pdlang_inexact/owlmap/libowl_hostmath.a" \
        --work "$SCRATCH_DIR/pdlang_inexact_gate" --spec "$spec" --gate
    else
      python3 "$HARNESS/inexact/leg.py" --bin "$bin" \
        --work "$SCRATCH_DIR/pdlang_inexact_gate" --spec "$spec" --gate
    fi
    r=$?
    [ $rc -eq 0 ] && rc=$r
  done
  echo "inexact gate wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "inexact gate: a row FAIL / ERROR / LIBM-LEFT / NO-LIMIT, or a runner error (leg.py rc=$rc; rows above)"
  echo "inexact gate: PASS ($run_specs)"
}

inexact_gate () {  # the inexact-gate tier: `full`'s inexact gate leg (it builds its release pdlang)
  versions
  inexact_gate_run
  say "inexact-gate tier: done"
}

inexact () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  inexact_map || say "inexact: note: PDLANG_OWLPROG_SRC is not mounted, so there is no OWL map: an fmath=host spec stops"
  local map="$SCRATCH_DIR/pdlang_inexact/owlmap"
  say "inexact: harness/inexact/leg.py (report-only unless --gate)"
  python3 "$HARNESS/inexact/leg.py" --bin "$BIN" --hostmath "$map/libowl_hostmath.a" \
    --work "$SCRATCH_DIR/pdlang_inexact" "$@"
  rc=$?
  echo "inexact wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "inexact: rc=$rc (2 = a usage or runner error, 1 = a row FAIL / ERROR / LIBM-LEFT)"
  say "inexact tier: done"
}

# example tier, also a leg of `full` (docs/USER-GUIDE.md): the user guide is RUN, not just written. examples/check_example.py
#  * runs every `sh gate` / `sh gate-fail` block of docs/USER-GUIDE.md from the repo root with `pdlang` = $bin (the host program of
#    examples/host-c built for native, wasm32 (run under wasmtime) and thumbv7em (linked) by the guide's own commands), compares each
#    `text gate-expect` block with the command's output, and checks that a gate-fail command exits 1 and writes no output file;
#  * compares the audio the native and the wasm32 host programs wrote, byte for byte, with the harness path on the same patch,
#    parameter events and block count (pdlang render-emit-ctx[-wasm] + harness/pdlang_param_shim.c), plus the print trace, and
#    requires a render with other parameter values to differ (so the comparison cannot pass vacuously);
#  * runs `harness/gen_objects.py --check` (docs/OBJECTS.md equals the page generated from docs/STATUS.md) and checks that a stale copy fails.
# Regenerate the page after editing docs/STATUS.md: python3 harness/gen_objects.py > docs/OBJECTS.md
example_run () {
  local bin="$1" t0 rc
  t0=$(date +%s)
  say "example: docs/USER-GUIDE.md commands + examples/host-c vs the harness render + docs/OBJECTS.md (examples/check_example.py)"
  cd "$ROOT" || fail "no repo root"
  python3 "$ROOT/examples/check_example.py" --repo "$ROOT" --pdlang "$bin" --out "$SCRATCH_DIR/pdlang_example" \
    --wasmtime "$WASMTIME" --wasi-sdk "$WASI_SDK"
  rc=$?
  echo "example wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "example: a guide command, the host example's output, or docs/OBJECTS.md is wrong (check_example.py rc=$rc)"
  echo "example: PASS"
}

example () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  example_run "$BIN"
  say "example tier: PASS"
}

# irlint tier, GATED, NOT a leg of `full` (about 6 min for the suite's 22,108 modules, ci/README.md): LLVM's IR
# verifier and lint pass (`opt -passes=verify,lint`) over every module of the compliance suite, tests/tools/irlint.sh
# on a release pdlang: each row patch in each mode its rows run, with the suite's receive rule and --ext-path, at -O2
# for the host, and the hvcc-golden patches in hvcc mode for wasm32 and thumbv7em too. FAILS on a verifier error or a
# lint report harness/testdata/irlint/known.txt (when present) does not list; a refused patch is counted, never a
# failure. Extra args go to irlint.sh (--rows FILE, --jobs N).
irlint () {
  local t0 rc k="$HARNESS/testdata/irlint/known.txt"
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build --release"
  cargo build --release || fail "cargo build --release failed"
  BIN="$CARGO_TARGET_DIR/release/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  [ -f "$k" ] || k=
  say "irlint: tests/tools/irlint.sh (opt -passes=verify,lint on every suite module, --jobs $(sweep_quick_jobs))"
  sh "$ROOT/tests/tools/irlint.sh" "$BIN" "$SCRATCH_DIR/pdlang_irlint" --jobs "$(sweep_quick_jobs)" ${k:+--known "$k"} "$@"
  rc=$?
  echo "irlint wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "irlint: a module fails the verifier or has a lint report (irlint.sh rc=$rc; LINT / VERIFY lines above)"
  echo "irlint: PASS"
  say "irlint tier: PASS (every suite module passes the IR verifier with no unlisted lint report)"
}

# stacks tier, REPORT-ONLY, NOT a leg of `full`: harness/stack_report.py on a release pdlang: every patch of
# harness/plib/gate-patches.txt in hvcc, libpd and pdlang mode, built for thumbv7em as OwlProgram's pdlang.mk does,
# its bitcode through `llc -stack-size-section` (Cortex-M4, and Cortex-M7 columns): each `pdlang_process` frame, the
# deepest static call chain from pdlang_process / pdlang_init / pdlang_send, both objects' `.text`. No verdict and no
# baseline: exits non-zero only when the tool itself fails or the library is not mounted. Extra args go to
# stack_report.py (--only SEO, --modes M,..., --jobs N).
stacks () {
  local t0 rc
  t0=$(date +%s)
  versions
  [ -n "${PDLANG_PLIB_SRC:-}" ] && [ -d "$PDLANG_PLIB_SRC" ] || fail "stacks: the OWL patch library is not mounted (set PDLANG_PLIB_SRC)"
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build --release"
  cargo build --release || fail "cargo build --release failed"
  BIN="$CARGO_TARGET_DIR/release/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "stacks: harness/stack_report.py (thumbv7em frames and call chains of the gated OWL library patches, report-only)"
  python3 "$HARNESS/stack_report.py" --pdlang "$BIN" --work "$SCRATCH_DIR/pdlang_stacks" --jobs "$(sweep_quick_jobs)" \
    --m7 --markdown "$SCRATCH_DIR/pdlang_stacks/stacks.md" --json "$SCRATCH_DIR/pdlang_stacks/stacks.json" "$@"
  rc=$?
  echo "stacks wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "stacks: stack_report.py failed (rc=$rc; its FAIL line above)"
  say "stacks tier: done (report-only; table in $SCRATCH_DIR/pdlang_stacks/stacks.md)"
}

# sanitize tier, REPORT-ONLY, NOT a leg of `full`: tests/tools/sanitize.sh on a release pdlang: (a) the externals
# runtime's C tests (`make -C tests extlib`) built with -fsanitize=address,undefined, (b) the rows of
# tests/tools/sanitize-rows.txt (one native row per row file, every native row of the C externals families) rendered
# by the suite's rules plainly and with AddressSanitizer over the module, the host, the runtime and the classes' C,
# each instrumented render's audio compared with the plain one's. Exits non-zero on a finding or a differing render
# (the FINDING / DIFFER lines above), never a baseline. Extra args go to sanitize.sh (--rows FILE, --jobs N, --no-c,
# --no-rows).
sanitize () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build --release"
  cargo build --release || fail "cargo build --release failed"
  BIN="$CARGO_TARGET_DIR/release/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "sanitize: tests/tools/sanitize.sh (ASan + UBSan on the externals runtime's C tests, ASan on the suite rows, --jobs $(sweep_quick_jobs))"
  sh "$ROOT/tests/tools/sanitize.sh" "$BIN" "$SCRATCH_DIR/pdlang_sanitize" --jobs "$(sweep_quick_jobs)" "$@"
  rc=$?
  echo "sanitize wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sanitize: a sanitizer report or a differing render (sanitize.sh rc=$rc; FINDING / DIFFER lines above)"
  say "sanitize tier: done (no sanitizer report, every instrumented render the plain one's)"
}

# unitcov tier, REPORT-ONLY, NOT a leg of `full`: `cargo test --workspace --no-fail-fast` built with
# -C instrument-coverage into $SCRATCH_DIR/pdlang_unitcov/target (its own target dir: the flag rebuilds every crate,
# and the gates' debug build stays as it is). The test processes, and the instrumented `pdlang` that cli_hygiene
# runs (CARGO_BIN_EXE_pdlang, this target dir's), write into a pool of 8 profiles per binary (`%8m`), so the profile
# count does not grow with the processes. Every executable cargo's JSON lists for the build (the test binaries and
# `pdlang`) is an llvm-cov object; test files are left out by the suite's coverage-code ignore regex
# (tests/Makefile), so the two exports name the same files. Writes unit.lcov, summary.json and test.log under the
# tier's dir; with --suite-lcov FILE (a coverage-code pdlang.lcov of the same sources) also neither.txt, every line
# neither side runs, per file. The raw profiles are removed after the merge unless --keep. Exits non-zero on a
# failing test (each named) or a tool error, never on a percentage.
UNITCOV_IGNORE='(^|/)(tests?|.*_tests?)(/|\.rs$)|/rustc/|\.cargo/|/registry/'
unitcov () {
  local t0 t1 rc trc o="$SCRATCH_DIR/pdlang_unitcov" suite="" keep=0 llvm="$LLVM_SYS_231_PREFIX/bin" first
  local -a objs
  while [ $# -gt 0 ]; do
    case "$1" in
      --suite-lcov) [ $# -ge 2 ] || fail "unitcov: --suite-lcov needs a file"; suite="$2"; shift 2 ;;
      --keep) keep=1; shift ;;
      *) fail "unitcov: unknown argument '$1' (usage: ci/run.sh unitcov [--suite-lcov FILE] [--keep])" ;;
    esac
  done
  [ -z "$suite" ] || [ -s "$suite" ] || fail "unitcov: --suite-lcov $suite: no such file, or empty"
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  rm -rf "$o/prof"
  mkdir -p "$o/prof"
  say "unitcov: cargo test --workspace --no-fail-fast, -C instrument-coverage, target dir $o/target"
  t1=$(date +%s)
  LLVM_PROFILE_FILE="$o/prof/unit-%8m.profraw" RUSTFLAGS="-C instrument-coverage" \
    cargo test --workspace --no-fail-fast --target-dir "$o/target" > "$o/test.log" 2>&1
  trc=$?
  echo "unitcov: cargo test rc=$trc, $(( $(date +%s) - t1 )) s, $(find "$o/prof" -name '*.profraw' | wc -l) profiles ($o/test.log)"
  grep -E '^error(\[E[0-9]+\])?: ' "$o/test.log" | head -n 20
  LLVM_PROFILE_FILE="$o/prof/unit-%8m.profraw" RUSTFLAGS="-C instrument-coverage" \
    cargo test --workspace --no-run --message-format=json --target-dir "$o/target" \
    > "$o/artifacts.json" 2> "$o/artifacts.err"
  rc=$?
  python3 -c 'import json, sys
for ln in open(sys.argv[1]):
    if ln.startswith("{"):
        m = json.loads(ln)
        if m.get("reason") == "compiler-artifact" and m.get("executable"):
            print(m["executable"])' "$o/artifacts.json" | sort -u > "$o/objects.txt"
  [ -s "$o/objects.txt" ] || { tail -n 20 "$o/test.log" "$o/artifacts.err"; fail "unitcov: no test executable built (cargo rc=$trc / $rc)"; }
  first=""
  objs=()
  while IFS= read -r x; do
    if [ -z "$first" ]; then first="$x"; else objs+=(-object "$x"); fi
  done < "$o/objects.txt"
  ls "$o/prof"/*.profraw > /dev/null 2>&1 || fail "unitcov: no profile written under $o/prof"
  "$llvm/llvm-profdata" merge -sparse -o "$o/unit.profdata" "$o/prof"/*.profraw || fail "unitcov: llvm-profdata merge failed"
  [ "$keep" = 1 ] || rm -rf "$o/prof"
  "$llvm/llvm-cov" export -summary-only -instr-profile="$o/unit.profdata" -ignore-filename-regex="$UNITCOV_IGNORE" \
    "$first" "${objs[@]}" > "$o/summary.json" 2> "$o/cov.err" || { tail -n 5 "$o/cov.err"; fail "unitcov: llvm-cov export -summary-only failed"; }
  "$llvm/llvm-cov" export -format=lcov -instr-profile="$o/unit.profdata" -ignore-filename-regex="$UNITCOV_IGNORE" \
    "$first" "${objs[@]}" > "$o/unit.lcov" 2>> "$o/cov.err" || { tail -n 5 "$o/cov.err"; fail "unitcov: llvm-cov export -format=lcov failed"; }
  echo "unitcov: $(( ${#objs[@]} / 2 + 1 )) objects ($o/objects.txt), per-line export $o/unit.lcov"
  cd "$ROOT" || fail "no repo root"
  python3 tests/tools/coverage.py unit "$o/summary.json" --log "$o/test.log"
  rc=$?
  if [ -n "$suite" ]; then
    python3 tests/tools/coverage.py covsets "$o/unit.lcov" "$suite" --names unit,suite --label unitcov \
      --neither "$o/neither.txt" || fail "unitcov: coverage.py covsets failed"
  fi
  echo "unitcov wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] && [ $trc -eq 0 ] || fail "unitcov: a unit test failed or did not run (cargo test rc=$trc; unitcov: FAILED lines above, $o/test.log)"
  say "unitcov tier: done (report-only; $o/unit.lcov)"
}

case "${1:-}" in
  quick) quick ;;
  irlint) shift; irlint "$@" ;;
  stacks) shift; stacks "$@" ;;
  sanitize) shift; sanitize "$@" ;;
  unitcov) shift; unitcov "$@" ;;
  fm-gate) fm_gate ;;
  midi-gate) midi_gate ;;
  example) example ;;
  full)  full ;;
  bench) bench ;;
  fm) shift; fm "$@" ;;
  plib) shift; plib "$@" ;;
  pdref) shift; pdref "$@" ;;
  pdref-gate) shift; pdref_gate "$@" ;;
  plibpd) shift; plibpd "$@" ;;
  plibpd-gate) shift; plibpd_gate "$@" ;;
  fmpd-gate) shift; fmpd_gate "$@" ;;
  pdcheck) shift; pdcheck "$@" ;;
  plib-gate) shift; plib_gate "$@" ;;
  sweep) shift; sweep "$@" ;;
  tests) tests ;;
  cyclone-ext) ext_lib cyclone PDLANG_CYCLONE_SRC ci/cyclone.pin ;;
  else-ext) ext_lib else PDLANG_ELSE_SRC ci/else.pin ;;
  inexact) shift; inexact "$@" ;;
  inexact-gate) shift; inexact_gate "$@" ;;
  *) echo "usage: ci/run.sh {quick|full|bench|fm [fm_report.py args]|plib [plib_report.py args]|pdref [pdref.py args]|pdref-gate [--baseline FILE]|plibpd [plibpd.py args]|plibpd-gate [--baseline FILE]|fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']|pdcheck [pdcheck.py args]|plib-gate [plib_report.py args]|fm-gate|midi-gate|example|sweep [sweep.py args]|tests|cyclone-ext|else-ext|inexact [--spec SPEC] [--rows FILE] [leg.py args]|inexact-gate|irlint [--rows FILE] [--jobs N]|stacks [--only SEO]... [--modes M,...] [--jobs N]|sanitize [--rows FILE] [--jobs N] [--no-c] [--no-rows]|unitcov [--suite-lcov FILE] [--keep]}" >&2; exit 2 ;;
esac
