#!/usr/bin/env bash
# pdlang CI — ONE self-contained entry point for the verification gate
# (Plan D10 / Task B2; containerised cycle 29, BACKLOG B6 / D55).
#
#   ci/run.sh quick   # tool versions + cargo fmt --check + clippy -D warnings + cargo test
#   ci/run.sh full    # quick, THEN emit test-osc.pd (render-emit-mul{,-wasm,-arm}) + CLI hygiene
#                     # (usage/exit 2/no file; --version) + committed-ref cmps (native/wasm/arm) + ARM
#                     # hard-float link + per-target SNR-cluster parity: native vs
#                     # native-hvcc (gcc), wasm vs the emcc oracle (hvcc C built
#                     # with emcc 6.0.13, Plan D54; native-hvcc number beside it),
#                     # THEN the quick corpus sweep (harness/sweep.py --corpus
#                     # --quick --jobs 8 on >= 16 cores else 4 (B20, cycle 36); cycle 33, R14) -- fails on any failing row,
#                     # THEN the sweep-err leg (cycle 35; harness/corpus-errors.txt, ~0.1 s),
#                     # THEN per mode of PDREF_GATE_MODES (cycle 111, D1; libpd): pdcheck + the GATED pdref leg
#                     # (harness/pdref.py vs harness/baselines/pdref-pd.json through harness/pdref_baseline.py)
                     # + the GATED driven OWL library leg (cycle 122, D2: harness/plibpd.py vs
                     # harness/baselines/plibpd-<mode>.json)
                     # + the GATED FascinationMachine vs libpd leg (cycle 130, D2: harness/fmpd.py vs
                     # harness/baselines/fmpd-<mode>.json, harness/baselines/fmpd-deviations-<mode>.txt)
#   ci/run.sh sweep-err [sweep.py args]
#                     # cycle 35: cargo build, then sweep.py on harness/corpus-errors.txt: every
#                     # row is `expect=error:/RX/` -- all 6 emits must exit rc 15 with a diagnostic
#                     # matching RX (no oracle). PASS iff every refused shape is still refused.
#   (quick also runs harness/test_sweep.py, the sweep.py self-test, since cycle 35)
#   ci/run.sh bench   # native cycles/sample measurement (pdlang vs hvcc) — a
#                     # NUMBER, not a pass/fail; exits non-zero only on a harness error
#   ci/run.sh fm [fm_report.py args]
#                     # cycle 65 (B-OP5 step 1), REPORT-ONLY, NOT in `full`: harness/fm_report.py, one line per
#                     # FascinationMachine top-level patch (hvcc result + pdlang first refusal or parity result)
#   ci/run.sh plib [plib_report.py args]
#                     # cycle 92 (B-OP7 step 1), REPORT-ONLY, NOT in `full`: harness/plib/plib_report.py, one line per
#                     # patch of the OWL patch library (70 with a source file; mounted read-only, PDLANG_PLIB_SRC):
#                     # hvcc's verdict, pdlang's (MATCH / refused + first diagnostic / MISMATCH / harness limit), silent?
#   ci/run.sh pdcheck [pdcheck.py args]
#                     # cycle 106 (w4-pdcheck, G5), GATED, also a leg of `full` (after sweep-err): harness/pdcheck.py
#                     # compiles every corpus patch with -fcompat=libpd (-c, render-emit-mul, render-emit-ctx) and FAILS
#                     # on a crash (panic, signal, timeout); a clean refusal passes. `--bin X` checks another binary.
#   ci/run.sh pdref [pdref.py args]
#                     # cycle 103 (Phase 4b step 2), REPORT-ONLY, NOT in `full`: harness/pdref.py, vanilla Pd (libpd) vs
#                     # hvcc vs pdlang SNR per row of harness/corpus.txt (default), pd rendered --n-pd times, band summary
#                     # cycle 104: the sweep's geometry set (250 renders), --pdlang-arg ARG, kept renders, lag report
#                     # cycle 111: this tier stays report-only; `full` runs the gated leg (pdref_gate_run) per mode
#   ci/run.sh pdref-gate [--baseline FILE]
#                     # cycle 111 (D1): cargo build + `full`'s gated pdref leg per mode of PDREF_GATE_MODES; FAILS on a
#                     # baseline row >= 90 dB vs libpd now below it (unlisted) or missing. --baseline: testing the gate only
#   ci/run.sh plibpd [plibpd.py args]
#                     # cycle 122 (D2), REPORT-ONLY: harness/plibpd.py, the 45 gated OWL library patches in vanilla Pd vs
#                     # pdlang, both driven with plib's events + audio input (default --mode libpd)
#   ci/run.sh variants [variants.py args] SPEC.py...
#                     # cycle 131 (G5), REPORT-ONLY: cargo build + harness/variants.py, Pd-equivalent edited copies of a
#                     # row (spec files: harness/variant-specs/) vs the row, per pd mode; FAILS when a variant changed
#                     # Pd's render or trace (or a spec's replacement count is wrong). Results: <work>/results.txt
#   ci/run.sh plibpd-gate [--baseline FILE]
#                     # cycle 122 (D2): cargo build + `full`'s driven OWL library leg per mode of PDREF_GATE_MODES; FAILS on
#                     # a fallen row, a broken trace, a new error or a missing row vs harness/baselines/plibpd-<mode>.json
#   ci/run.sh fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']
#                     # cycle 130 (D2): cargo build + `full`'s FascinationMachine vs libpd leg per mode of PDREF_GATE_MODES
#                     # (I-V at 1 s, II at 4 s); FAILS on an unlisted row below its baseline or 90 dB, a listed row below
#                     # 80 dB, an error, a missing or new row. --baseline / --deviations / --modes: testing the gate only
#   ci/run.sh plib-gate [plib_report.py args]
#                     # cycle 93 (B-OP7 (b)): cargo build + the `full` leg (after fm-gate) that FAILS unless every patch of
#                     # harness/plib/gate-patches.txt (the 11 OWL library patches that match hvcc) keeps its pinned MATCH /
#                     # MATCH-SILENT verdict; a patch that newly matches is reported (`--gate-all`), never a failure
#   ci/run.sh fm-gate # cycle 71: cargo build + the `full` leg that FAILS unless every gated FascinationMachine
#                     # patch (FM_GATE_PATCHES: I, II (cycle 79), III, IV, V) is `PARITY MATCH` vs hvcc (native + wasm)
#   ci/run.sh forms-gate
#                     # cycle 71 judge: cargo build + the `full` leg harness/forms/gate.py (every passing B-OP6 form row)
#   ci/run.sh vanilla-inv
#                     # cycle 144 (D5 step 1): cargo build + the `full` leg harness/forms/vanilla.py --check: every box
#                     # vanilla Pd 0.56-5 (libpd) creates, re-created in libpd and compiled by pdlang in each mode, keeps
#                     # its row of harness/forms/vanilla-0.56-5.tsv (and docs/FORMS.md's section is not stale)
#   ci/run.sh hvcc-scope
#                     # cycle 162 (D7 step 1); a leg of `full` since cycle 163 (D7 step 2), alone here:
#                     # cargo build + harness/hvcc_scope.py --check: every object /
#                     # abstraction of mainline hvcc's supported.md, probed, keeps hvcc's verdict and pdlang's hvcc-mode
#                     # result of its row of harness/hvcc-scope.tsv (docs/HVCC-SCOPE.md)
#   ci/run.sh sweep [sweep.py args]
#                     # cargo build, then harness/sweep.py --corpus: every corpus patch
#                     # (anchors + verbatim hvcc tests + probes) x native/wasm/ARM x
#                     # mul/ctx vs both oracles (cycle 32, BACKLOG B12 / R14). Full
#                     # N (4 native / 2 emcc); `full` runs the --quick form. Extra
#                     # args are ADDED to the defaults (--jobs 4 unless you pass
#                     # --jobs); prints the wall time.
#   ci/run.sh sweep-neg [sweep.py args]
#                     # cycle 34: cargo build, then sweep.py --quick on the NEGATIVE corpus
#                     # harness/corpus-negative.txt in expectation mode: PASS iff exactly
#                     # the `expect=fail` rows fail the SNR bar and every identity control passes
#   ci/run.sh model   # cycle 34: harness/delay_model.py --emcc + harness/control_model.py
#                     # --emcc --schedule --mutants (3 verbatim control patches): FAIL on any
#                     # non-zero differing count or a missing MODEL EXACT. ~67 s, so NOT in `full`.
#                     # Cycle 44: + harness/control_timed_model.py --hvcc --emcc --mutants (the 6
#                     # timed tests/pd/control vectors + 4 probes line-exact vs golden + hvcc
#                     # native + emcc, a negative row rejected, 6 mutants discriminated).
#   ci/run.sh ctlvec-pdlang [control_vectors.py args]
#                     # cycle 39 (task 39.1), GATED, also the LAST leg of `full`: the pdlang print traces
#                     # of hvcc's test_width/test_print/test_trigger/test_naked_dollar + 3 print probes
#                     # LINE-EXACT vs golden AND hvcc HV_SIMD_NONE (native gcc; wasm wasi-sdk/wasmtime vs
#                     # emcc hvcc); ARM link; a reversed-golden negative row must be rejected.
#                     # Cycle 43: 60 hvcc control tests (control_vectors.PDLANG_SUPPORTED) + 28 probes + 5 negatives.
#                     # Cycle 44: 69 hvcc control tests + 34 probes + 6 negatives (109 rows).
#                     # Cycle 46: 74 hvcc control tests + 64 probes (2 at sr 44100) + 9 negatives + 7 long-render rows (154 rows).
#   ci/run.sh midivec [midi_vectors.py args]
#                     # cycle 54 judge, GATED, the LAST leg of `full`: harness/midi_vectors.py, hvcc's
#                     # tests/test_midi.py events into hvcc (native + emcc) and pdlang (pdlang_send_message,
#                     # native + wasm) line-exact vs golden + hvcc; ARM link; a negative row rejected.
#   ci/run.sh paramvec [param_vectors.py args]
#                     # cycle 58 judge, GATED, the LAST leg of `full`: harness/param_vectors.py, host
#                     # parameters (@hv_param / @hv_event / @raw / @owl) vs mainline hvcc + its descriptor.
#   ci/run.sh ctlvec [control_vectors.py args]
#                     # cycle 38 (task 38.2), NON-GATING, NOT in `full`: harness/test_control_vectors.py
#                     # (runner self-test), then harness/control_vectors.py over every test call in
#                     # hvcc's tests/test_control.py (hvcc side only: hvcc C + the template main,
#                     # x86 SIMD flavours none/sse/sse_fma/avx, gcc; stdout vs <patch>.golden.txt) +
#                     # the S/T/V/X object inventory. Exit 0 iff the self-test passes and the runner
#                     # produced a row for every call; hvcc DIFFs/errors are printed findings. Extra
#                     # args are ADDED (--jobs 4 unless given; e.g. --cc clang, --only test_metro, --strict).
#
# CONTAINER (cycle 29): the gate runs INSIDE the pinned build image (ci/Dockerfile:
# LLVM 23.1.4, Rust 1.99.1, wasi-sdk 34, wasmtime 50, ARM GNU 15.2.1, gcc 13.3,
# Python 3.12 hvcc venv, emcc 6.0.13 since cycle 30). Invoked on the host, this script re-execs itself through
# ci/container.sh (which builds the image on first use); inside the image
# (PDLANG_CONTAINER=1) it runs the gate. So `ci/run.sh full` stays THE entry
# point and `env -i HOME=... KIROCREW_SCRATCH=... PATH=/usr/bin:/bin bash ci/run.sh
# full` still reproduces it from a fresh shell (the host needs only docker + bash).
#
# Exit 0 iff the selected tier passes. Any failure exits non-zero.
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"

if [ "${PDLANG_CONTAINER:-0}" != "1" ]; then
  : "${KIROCREW_SCRATCH:=/tmp/pdlang_ci_scratch}"
  export KIROCREW_SCRATCH
  cd "$ROOT" || exit 1
  exec bash "$HERE/container.sh" run bash "$HERE/run.sh" "$@"
fi

# ---- inside the container: self-contained environment ----------------------
# (LLVM_SYS_231_PREFIX, WASI_SDK, WASMTIME, ARM_GNU_BIN, PDLANG_HVCC_PY come from
# the image's ENV; scratch/cargo home/HOME are passed by ci/container.sh.)
: "${KIROCREW_SCRATCH:?KIROCREW_SCRATCH must be set (ci/container.sh passes it)}"
mkdir -p "$KIROCREW_SCRATCH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$KIROCREW_SCRATCH/pdlang_cargo_target}"
export WASMTIME="${WASMTIME:-/opt/wasmtime/wasmtime}"
WASI_CLANG="$WASI_SDK/bin/clang"
WASI_SYSROOT="$WASI_SDK/share/wasi-sysroot"
WASI_TARGET=wasm32-wasip1
ARM_GCC="$ARM_GNU_BIN/arm-none-eabi-gcc"
ARM_FLAGS=(-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs)

SRC="$ROOT"
HARNESS="$ROOT/harness"
REFS="$HARNESS/evidence"
PATCH="${PDLANG_HVCC_SRC:-/work/crew/workspace/owl-hvcc-migration/upstream/hvcc}/tests/pd/signal/test-osc.pd"
BUILD="$KIROCREW_SCRATCH/pdlang_ci_build"
mkdir -p "$BUILD"

# hvcc reference store (cycle 89, BACKLOG B-OP1; harness/refcache.py, docs/TOOLCHAIN.md): every harness
# process appends its cache events to this file; ONE summary line is printed when the run ends.
export PDLANG_REFCACHE_STATS="$KIROCREW_SCRATCH/refcache-stats.$$"
: > "$PDLANG_REFCACHE_STATS"
trap 'python3 "$HARNESS/refcache.py" summary "$PDLANG_REFCACHE_STATS"; rm -f "$PDLANG_REFCACHE_STATS"' EXIT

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
  say "cargo test"
  cargo test || fail "cargo test failed"
  say "pdtree corpus driver (cycle 46, B-OP3 S2 / B47): to_patch(Compat::Pdparse) == parse_patch on every reachable .pd"
  cargo test -p pdlang-front --lib -- --ignored pdtree_corpus || fail "pdtree corpus driver: to_patch(Compat::Pdparse) != parse_patch"
  say "layering guard (harness/check_layers.py: docs/ARCHITECTURE.md 1.1, front end / control/ use no lower / inkwell, cycle 157)"
  python3 "$HARNESS/check_layers.py" || fail "harness/check_layers.py: a layering violation"
  python3 "$HARNESS/test_check_layers.py" || fail "harness/test_check_layers.py failed"
  say "harness self-test (harness/test_sweep.py: sweep.py ARM fma check + expect=error parser + mono layout + inexact report)"
  python3 "$HARNESS/test_sweep.py" || fail "harness/test_sweep.py failed"
  say "harness self-test (harness/test_control_vectors.py: control-vector runner + the cycle-39 --pdlang row verdict)"
  python3 "$HARNESS/test_control_vectors.py" || fail "harness/test_control_vectors.py failed"
  say "harness self-test (harness/test_control_model.py: the timed control model's queue / timestamp arithmetic, cycle 44)"
  python3 "$HARNESS/test_control_model.py" || fail "harness/test_control_model.py failed"
  say "harness self-test (harness/test_refcache.py: hvcc reference store key / atomic write / verify / corrupt entry, cycle 89)"
  python3 "$HARNESS/test_refcache.py" || fail "harness/test_refcache.py failed"
  say "harness self-test (harness/test_sweep_fma.py: sweep.py's ARM vfma count against the fmas that survive opt, cycle 91 B89)"
  python3 "$HARNESS/test_sweep_fma.py" || fail "harness/test_sweep_fma.py failed"
  say "harness self-test (harness/test_pdref.py: pdref.py's band / summary / closer-to-pd functions, cycle 103)"
  python3 "$HARNESS/test_pdref.py" || fail "harness/test_pdref.py failed"
  python3 "$HARNESS/test_bench_pd.py" || fail "harness/test_bench_pd.py failed"  # cycle 108 (B8 (r)): bench_pd.py's pure helpers
  say "harness self-test (harness/test_pdcheck.py: pdcheck.py's verdicts on a fake pdlang that panics / refuses / hangs, cycle 106)"
  python3 "$HARNESS/test_pdcheck.py" || fail "harness/test_pdcheck.py failed"
  say "harness self-test (harness/test_pdref_baseline.py: the D1 regression comparator; ci/logsum.py --self-test, cycle 111)"
  python3 "$HARNESS/test_pdref_baseline.py" || fail "harness/test_pdref_baseline.py failed"
  say "harness self-test (harness/test_plibpd.py: the driven OWL library leg's row verdicts + comparator, cycle 122)"
  python3 "$HARNESS/test_plibpd.py" || fail "harness/test_plibpd.py failed"
  say "harness self-test (harness/test_fmpd.py: the FascinationMachine vs libpd leg's row verdicts + comparator, cycle 130)"
  python3 "$HARNESS/test_fmpd.py" || fail "harness/test_fmpd.py failed"
  say "harness self-test (harness/test_variants.py: variants.py's replacement count + Pd-identical checks, library never written, cycle 131)"
  python3 "$HARNESS/test_variants.py" || fail "harness/test_variants.py failed"
  python3 "$HERE/logsum.py" --self-test || fail "ci/logsum.py --self-test failed"
  echo "quick tier: PASS"
}

# Build pdlang once; emit + link the per-target candidate renderers. Every
# emit compiles the upstream test-osc.pd FILE ($PATCH) through the graph walk
# (render-emit-mul{,-wasm,-arm}); the refs it is compared against are
# harness/evidence/pdlang_render* (re-baselined cycle 43 from the deleted
# patch-less render-emit commands: module name only, see
# harness/evidence/mainclean-cycle43/).
build_candidates () {
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"

  # Cycle 112 (D1, rule D112): these candidates are compared with hvcc (parity, parity_wasm), so each emit
  # names hvcc mode explicitly; the driver default is pdlang since D1.
  say "emit + link NATIVE candidate (render-emit-mul test-osc.pd -fcompat=hvcc)"
  "$BIN" render-emit-mul "$PATCH" "$BUILD/pdlang_render.o" "$BUILD/pdlang_render.ll" -fcompat=hvcc >/dev/null \
    || fail "native emit failed"
  gcc -O2 -o "$BUILD/pdlang_native" "$HARNESS/pdlang_render_shim.c" "$BUILD/pdlang_render.o" -lm \
    || fail "native link failed"
  NATIVE_CAND="$BUILD/pdlang_native"

  say "emit + link WASM candidate (render-emit-mul-wasm test-osc.pd -fcompat=hvcc)"
  "$BIN" render-emit-mul-wasm "$PATCH" "$BUILD/pdlang_render_wasm.o" "$BUILD/pdlang_render_wasm.ll" -fcompat=hvcc >/dev/null \
    || fail "wasm emit failed"
  "$WASI_CLANG" --target="$WASI_TARGET" --sysroot="$WASI_SYSROOT" -O2 \
    -o "$BUILD/pdlang_render.wasm" "$HARNESS/pdlang_render_shim_wasm.c" "$BUILD/pdlang_render_wasm.o" \
    || fail "wasm link failed"
  export PDLANG_WASM="$BUILD/pdlang_render.wasm"   # R8: CI sets it, not the caller

  say "emit + hard-float link ARM (render-emit-mul-arm test-osc.pd -fcompat=hvcc; thumbv7em, no run: D16)"
  "$BIN" render-emit-mul-arm "$PATCH" "$BUILD/pdlang_render_arm.o" "$BUILD/pdlang_render_arm.ll" -fcompat=hvcc >/dev/null \
    || fail "arm emit failed"
  "$ARM_GCC" "${ARM_FLAGS[@]}" -o "$BUILD/pdlang_render_arm.elf" \
    "$HARNESS/pdlang_render_shim.c" "$BUILD/pdlang_render_arm.o" -lm \
    || fail "arm hard-float link failed"
  local f64
  f64=$(llvm-objdump -d "$BUILD/pdlang_render_arm.o" | grep -c '\.f64' || true)
  [ "$f64" = "0" ] || fail "arm object has $f64 .f64 instructions (FPv4-SP-D16 has none)"
  echo "arm: link OK, .f64 count = $f64"

  # Cycle 113 (B114): the candidates above run the IR mid-end (-O2, the default). The committed refs pin the
  # lowering's IR, so ref_cmps compares -O0 emits of the same patch, written to $BUILD/O0/.
  say "emit -O0 copies of the three candidates for the committed-ref cmps"
  mkdir -p "$BUILD/O0"
  local c
  for c in "" -wasm -arm; do
    "$BIN" "render-emit-mul$c" "$PATCH" "$BUILD/O0/pdlang_render${c/-/_}.o" "$BUILD/O0/pdlang_render${c/-/_}.ll" \
      -fcompat=hvcc -O0 >/dev/null || fail "-O0 emit (render-emit-mul$c) failed"
  done
}

# CLI hygiene (cycle 43, B35; rewritten cycle 97 for the clang-style driver, docs/CLI.md): run the real
# binary from an empty directory.
#  * --help / -h: the usage on STDOUT, exit 0, nothing on stderr, no file; --version: exit 0, no file.
#  * a command-line error (no args, an unknown option, a missing option value, a missing input file, two
#    inputs, an unknown target, a stale internal name): `pdlang: error: ...` on stderr, exit 1, nothing on
#    stdout, NO file written (and none named after the option).
#  * the internal commands (render-emit-mul*, render-emit-ctx*, dev) keep their usage + exit 2 + no file.
#  * a refused patch: `<file>:<line>:<col>: error: unknown object class ...` on stderr, exit 1, no output file.
#  * a good patch: exit 0, nothing printed, exactly one new file (<stem>.o).
cli_hygiene () {
  say "CLI hygiene: --help exit 0 on stdout; errors exit 1 (pdlang: error:); internal usage exit 2; no file written"
  local d errf out rc err a
  d=$(mktemp -d "$KIROCREW_SCRATCH/pdlang_cli.XXXXXX") || fail "mktemp failed"
  errf="$d.err"
  for a in "--help" "-h"; do
    out=$(cd "$d" && "$BIN" $a 2>"$errf"); rc=$?
    [ $rc -eq 0 ] || fail "CLI: 'pdlang $a' exit $rc (want 0)"
    printf '%s' "$out" | grep -q '^USAGE: pdlang' || fail "CLI: 'pdlang $a' printed no usage on stdout"
    [ ! -s "$errf" ] || fail "CLI: 'pdlang $a' printed on stderr: $(cat "$errf")"
    [ -z "$(ls -A "$d")" ] || fail "CLI: 'pdlang $a' wrote a file: $(ls -A "$d")"
    echo "pdlang $a: exit 0, usage on stdout, stderr empty, no file"
  done
  for a in "" "-o" "-o out.o" "out.o" "--no-such-option x.pd" "--target=mips x.pd" "-c a.pd b.pd" \
           "frobnicate x.pd y.o" "render-emit a.o a.ll" "render-emit-patch x.pd a.o"; do
    # shellcheck disable=SC2086
    out=$(cd "$d" && "$BIN" $a 2>"$errf"); rc=$?
    [ $rc -eq 1 ] || fail "CLI: 'pdlang $a' exit $rc (want 1)"
    [ -z "$out" ] || fail "CLI: 'pdlang $a' printed on stdout: $out"
    grep -q '^pdlang: error: ' "$errf" || fail "CLI: 'pdlang $a' printed no 'pdlang: error:' on stderr: $(cat "$errf")"
    [ -z "$(ls -A "$d")" ] || fail "CLI: 'pdlang $a' wrote a file: $(ls -A "$d")"
    echo "pdlang ${a:-<no args>}: exit 1, 'pdlang: error:' on stderr, no file"
  done
  for a in "render-emit-mul" "render-emit-mul-wasm" "render-emit-ctx-arm x.pd" "dev"; do
    # shellcheck disable=SC2086
    err=$(cd "$d" && "$BIN" $a 2>&1 >/dev/null); rc=$?
    [ $rc -eq 2 ] || fail "CLI: internal 'pdlang $a' exit $rc (want 2)"
    printf '%s' "$err" | grep -q '^usage: pdlang' || fail "CLI: internal 'pdlang $a' printed no usage on stderr"
    [ -z "$(ls -A "$d")" ] || fail "CLI: internal 'pdlang $a' wrote a file: $(ls -A "$d")"
    echo "pdlang $a (internal): exit 2, usage on stderr, no file"
  done
  out=$(cd "$d" && "$BIN" --version 2>"$errf"); rc=$?
  [ $rc -eq 0 ] || fail "CLI: --version exit $rc"
  [ -z "$(ls -A "$d")" ] || fail "CLI: --version wrote a file"
  echo "pdlang --version: exit 0 ($out)"
  printf '#N canvas 0 0 450 300 12;\n#X obj 30 30 oscc~ 440;\n' > "$d/bad.pd"
  out=$(cd "$d" && "$BIN" bad.pd 2>"$errf"); rc=$?
  [ $rc -eq 1 ] || fail "CLI: a patch with an unknown class exit $rc (want 1)"
  [ -z "$out" ] || fail "CLI: a refused patch printed on stdout: $out"
  head -1 "$errf" | grep -q "^bad.pd:2:14: error: unknown object class 'oscc~'" \
    || fail "CLI: first diagnostic line is not 'bad.pd:2:14: error: unknown object class': $(head -1 "$errf")"
  [ "$(ls -A "$d" | tr '\n' ' ')" = "bad.pd " ] || fail "CLI: a refused patch left a file: $(ls -A "$d")"
  echo "pdlang bad.pd: exit 1, $(head -1 "$errf"), no output file"
  out=$(cd "$d" && "$BIN" "$PATCH" 2>"$errf"); rc=$?
  [ $rc -eq 0 ] || fail "CLI: compiling test-osc.pd exit $rc (want 0): $(cat "$errf")"
  [ -z "$out" ] && [ ! -s "$errf" ] || fail "CLI: a successful compile printed something"
  [ "$(ls -A "$d" | tr '\n' ' ')" = "bad.pd test-osc.o " ] || fail "CLI: a successful compile left: $(ls -A "$d")"
  echo "pdlang test-osc.pd: exit 0, nothing printed, wrote test-osc.o only"
  rm -f "$d/bad.pd" "$d/test-osc.o" "$errf"
  rmdir "$d"
  echo "CLI hygiene: PASS"
}

# Committed refs (re-baselined cycle 29 on LLVM 23.1.4; cycle 43 onto the file
# path, module name only). The .ll refs + the wasm
# and arm .o refs are deterministic -> hard cmp. The native .o is emitted for the
# HOST cpu (get_host_cpu_name/features), so its bytes depend on the machine: it
# is compared and REPORTED, not gated (BACKLOG B4).
ref_cmps () {
  say "committed-ref cmps (harness/evidence/pdlang_render*)"
  local f
  for f in pdlang_render.ll pdlang_render_wasm.ll pdlang_render_wasm.o \
           pdlang_render_arm.ll pdlang_render_arm.o; do
    cmp "$BUILD/O0/$f" "$REFS/$f" || fail "emitted $f (-O0) differs from committed ref $REFS/$f"
    echo "cmp $f (-O0): IDENTICAL"
  done
  if cmp -s "$BUILD/O0/pdlang_render.o" "$REFS/pdlang_render.o"; then
    echo "cmp pdlang_render.o (native, host-cpu, not gated): IDENTICAL"
  else
    echo "cmp pdlang_render.o (native, host-cpu, not gated): DIFFERS (machine-specific; B4)"
  fi
  # The LINKED wasm module embeds the output file name (name section) and the
  # wasi-sdk sysroot's libc debug sections, so it is reported, not gated.
  if cmp -s "$BUILD/pdlang_render.wasm" "$REFS/pdlang_render.wasm"; then
    echo "cmp pdlang_render.wasm (linked module, not gated): IDENTICAL"
  else
    echo "cmp pdlang_render.wasm (linked module, not gated): DIFFERS"
  fi
}

# Run the SNR-cluster oracle for one candidate; fail if sub-threshold.
parity () {
  local label="$1" cand="$2"
  say "parity ($label): snr_cluster(hvcc, pdlang_$label)"
  python3 "$HARNESS/harness.py" "$PATCH" --n 1 --candidate "$cand"
  local rc=$?
  [ $rc -eq 0 ] || fail "$label parity sub-threshold / geometry mismatch (harness rc=$rc)"
  echo "parity ($label): PASS"
}

# wasm leg (cycle 30, Plan D54/D55): the oracle is hvcc's C built with emcc and
# run under the image's wasmtime (harness/emcc_oracle.py, in-container mode). Its
# snr_cluster(emcc_hvcc, candidate) GOVERNS the exit code; the native-hvcc
# (gcc/glibc) number is printed beside it as a secondary, non-gating line.
parity_wasm () {
  say "parity (wasm): snr_cluster(emcc_hvcc, pdlang_wasm)  [native-hvcc beside, not gated]"
  python3 "$HARNESS/emcc_oracle.py" "$PATCH" --n 1 --candidate "$HARNESS/wasm_candidate.sh"
  local rc=$?
  [ $rc -eq 0 ] || fail "wasm parity vs the emcc oracle sub-threshold / geometry mismatch (emcc_oracle rc=$rc)"
  echo "parity (wasm, emcc oracle): PASS"
}

# quick corpus sweep leg of `full` (cycle 33, Plan R14): every corpus row at
# N=1 native / 1 emcc hvcc (operator 2026-10-29), on the binary build_candidates built.
# Jobs (cycle 36, BACKLOG B20): 8 on a host with >= 16 cores (nproc), else 4. At 140
# rows the leg took 243 s at --jobs 4 and 136 s at --jobs 8 on the 16-core host.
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
    --out "$KIROCREW_SCRATCH/pdlang_sweep_quick" --quick --jobs "$jobs"
  rc=$?
  echo "sweep (quick) wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "quick sweep: at least one corpus row fails the bar (sweep.py rc=$rc; failing rows listed above)"
  echo "sweep (quick): PASS"
}

full () {
  quick
  build_candidates
  cli_hygiene
  example_run "$BIN"
  ref_cmps
  parity "native" "$NATIVE_CAND"
  parity_wasm
  sweep_quick
  sweep_err_run "$BIN"
  local mode
  for mode in $PDREF_GATE_MODES; do  # D1 (cycle 111): pdcheck + the gated pdref leg, per mode
    pdcheck_run "$BIN" --compat "$mode"
    pdref_gate_run "$BIN" "$mode"
    plibpd_gate_run "$BIN" "$mode"  # cycle 122 (D2): the driven OWL library patches vs libpd
    fmpd_gate_run "$BIN" "$mode"    # cycle 130 (D2): FascinationMachine I-V vs libpd
  done
  ctlvec_pdlang_run "$BIN"
  cyclone_run "$BIN"
  ctlexpr_run "$BIN"
  sigexpr_run "$BIN"
  ctlexpr_pd_run "$BIN"
  sigexpr_pd_run "$BIN"
  fexpr_pd_run "$BIN"
  tabsig_pd_run "$BIN"  # cycle 146 (w2-tabsig, D5 step 2b): tabread~ / tabread4~ vs libpd, inf dB
  tabsig_hv_run "$BIN"  # cycle 164 (w1-hvtabread, D7 step 3): hvcc-mode tabread~ / tabread4~ vs hvcc, >= 90 dB
  vanobj_pd_run "$BIN"  # cycle 154 (w1-value, D5 / B-OP10 step 1): value / v vs libpd, inf dB, traces line-exact; cycle 155: + switch~ (p155); cycle 157: + the reading array subcommands (p157); cycle 158: + run-time tables (p158); cycle 159: + array sum / get / max / min over run-time tables (p159); cycle 160: + tabread~ / tabread4~ over run-time tables (p160); cycle 161: + tabosc4~ / tabplay~ over run-time tables (p161); cycle 162: + the control tabread4 (p162); cycle 163: + array quantile / array random (p163); cycle 166: + array size resizes (p166); cycle 167: + a constant set re-targets tabread / tabread4 / tabwrite (p167); cycle 169: + a constant set re-targets tabread~ / tabread4~ (p169); cycle 170: + a constant set re-targets a signal tabwrite~ (p170)
  midivec_run "$BIN"
  paramvec_run "$BIN"
  fm_gate_run "$BIN"
  plib_gate_run "$BIN"
  forms_gate_run "$BIN"
  vanilla_inv_run "$BIN"
  hvcc_scope_run "$BIN"  # cycle 163 (w1-arrq, D7 step 2): mainline hvcc's supported.md rows keep harness/hvcc-scope.tsv
  say "full tier: PASS (native clustered with native hvcc, wasm with emcc hvcc; refs identical; arm links; quick corpus sweep passes; expected hard errors refused; in each of $PDREF_GATE_MODES: no corpus patch crashes pdlang and every pdref row >= 90 dB vs libpd in the pre-D1 baseline stays >= 90 dB, and the driven OWL library patches (plibpd) keep every passing row, line-exact trace and compiling row of harness/baselines/plibpd-<mode>.json, and FascinationMachine I-V vs libpd (fmpd) keep harness/baselines/fmpd-<mode>.json (rows >= 90 dB stay >= 90 dB, listed rows >= 80 dB); pdlang print traces line-exact; cyclone signal traces line-exact; control expr traces line-exact; expr~ traces vs libpd keep harness/baselines/sigexpr-pd-<mode>.txt; control expr (ctlexpr-pd) and tapped expr~ (sigexpr-pd) audio vs libpd keep harness/baselines/<leg>-audio-<mode>.txt; fexpr~ traces vs libpd keep harness/baselines/fexpr-pd-<mode>.txt and fexpr~ audio is inf dB vs libpd; tabread~ / tabread4~, tabwrite~, tabosc4~ (its phase inlet and a float over a written table too, a user's own sig~ 0 into it too) and tabplay~ probes (tabsig-pd) audible and inf dB vs libpd in both pd modes; hvcc-mode tabread~ / tabread4~ and tabwrite~ probes (tabsig-hv) >= 90 dB vs hvcc native and wasm; value / v probes and switch~ probes and the reading array subcommand probes and the run-time table (tabwrite / array set / tabread / array size) probes and the run-time table range (array sum / get / max / min) probes and the signal readers (tabread~ / tabread4~) over run-time tables probes and tabosc4~ / tabplay~ over run-time tables probes and the control tabread4 probes and the array quantile / array random probes and the array size resize probes and the constant set re-target probes (vanobj-pd) audible and inf dB vs libpd with a line-exact trace in both pd modes; MIDI host-input traces line-exact; host-parameter traces + descriptors match hvcc; FascinationMachine I + II + III + IV + V match hvcc; the gated OWL library patches keep matching hvcc; passing form rows match; every box vanilla Pd 0.56-5 creates keeps its per-mode pdlang result in harness/forms/vanilla-0.56-5.tsv; every row of mainline hvcc's supported.md keeps hvcc's verdict and pdlang's hvcc-mode result in harness/hvcc-scope.tsv)"
}

# bench tier: MEASUREMENT (cycle 5). Not a pass/fail gate.
# Cycle 115 (D3): harness/bench_pd.py (hvcc speed patches + kernel rows) and harness/bench_fm.py (FascinationMachine
# I-V), each pdlang mode vs hvcc -O2 and libpd, thumbv7em .text, on a release pdlang; logs / json in
# $KIROCREW_SCRATCH/bench/. Fails only on a harness error, never on a number. BENCH_ARGS: extra options for both.
bench () {
  versions
  say "bench tier: bench_pd.py + bench_fm.py (pdlang hvcc/libpd/pdlang mode vs hvcc -O2 and the libpd library) — MEASUREMENT, not a claim"
  cargo build --release -q || fail "cargo build --release failed"
  local rbin="$CARGO_TARGET_DIR/release/pdlang"
  # shellcheck disable=SC2086
  python3 "$HARNESS/bench_pd.py" --bin "$rbin" ${BENCH_ARGS:-} || fail "bench_pd.py harness error"
  # shellcheck disable=SC2086
  python3 "$HARNESS/bench_fm.py" --bin "$rbin" ${BENCH_ARGS:-} || fail "bench_fm.py harness error"
  # "tier: PASS" = both harnesses ran (ci/logsum.py shows it); the numbers are never a verdict
  say "bench tier: PASS (both benches ran; numbers above and in $KIROCREW_SCRATCH/bench/ are report-only — no perf claim, C6)"
}

# sweep tier (cycle 32, BACKLOG B12 / Plan R14): the committed re-proof sweep.
# Builds pdlang exactly as `full` does (cargo build, debug), then runs
# harness/sweep.py over harness/corpus.txt. Exit = sweep.py's (non-zero iff any
# row fails the bar). `full` runs the --quick form (sweep_quick). User args are
# ADDED to the defaults: --jobs 4 is kept unless the user passes --jobs (cycle 33).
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
    --out "$KIROCREW_SCRATCH/pdlang_sweep" "${args[@]}"
  rc=$?
  echo "sweep tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sweep: at least one corpus row fails the bar (sweep.py rc=$rc; failing rows listed above)"
  say "sweep tier: PASS (every corpus row passes the bar)"
}

# sweep-neg tier (cycle 34, task 34.2): the NEGATIVE corpus harness/corpus-negative.txt
# (the three hand-run disc.txt files merged) at --quick. sweep.py runs in
# EXPECTATION MODE (rows marked `expect=fail`): exit 0 iff exactly the expected
# rows fail the SNR bar and every identity control passes. Extra args are ADDED
# (--jobs 4 kept unless given; a later --corpus FILE replaces the default).
sweep_neg () {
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
  say "sweep-neg: harness/sweep.py --corpus harness/corpus-negative.txt --quick ${args[*]}"
  python3 "$HARNESS/sweep.py" --bin "$BIN" --corpus "$HARNESS/corpus-negative.txt" --quick \
    --out "$KIROCREW_SCRATCH/pdlang_sweep_neg" "${args[@]}"
  rc=$?
  echo "sweep-neg tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sweep-neg: the negative corpus did not fail exactly as expected (sweep.py rc=$rc; UNEXPECTED rows listed above)"
  say "sweep-neg tier: PASS (exactly the expected rows fail; every identity control passes)"
}

# sweep-err tier (cycle 35, task 35.2): the EXPECTED-ERROR corpus harness/corpus-errors.txt.
# Every row is marked expect=error[:/REGEX/]: all 6 emit subcommands must exit rc 15 with a
# matching diagnostic (no oracle, no render). Exit 0 iff every row is refused as expected.
# Extra args are ADDED (--jobs 4 kept unless given; a later --corpus FILE replaces the default).
# `full` runs it as a gated leg (sweep_err_leg) on the binary build_candidates built.
sweep_err_run () {  # $1 = pdlang binary, rest = extra sweep.py args
  local bin="$1" t0 rc; shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  local args=("$@") a has_jobs=0
  for a in "$@"; do
    case "$a" in --jobs|--jobs=*) has_jobs=1 ;; esac
  done
  [ $has_jobs -eq 1 ] || args=(--jobs 4 "${args[@]}")
  say "sweep-err: harness/sweep.py --corpus harness/corpus-errors.txt ${args[*]}"
  python3 "$HARNESS/sweep.py" --bin "$bin" --corpus "$HARNESS/corpus-errors.txt" \
    --out "$KIROCREW_SCRATCH/pdlang_sweep_err" "${args[@]}"
  rc=$?
  echo "sweep-err wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sweep-err: at least one expected hard error was not refused as expected (sweep.py rc=$rc; failing rows listed above)"
  echo "sweep-err: PASS (every row refused: rc 15 + matching diagnostic on all 6 emits)"
}

# pdcheck tier (cycle 106, w4-pdcheck, G5): harness/pdcheck.py compiles every patch of corpus.txt, corpus-errors.txt and
# corpus-negative.txt with -fcompat=libpd through the driver (-c), render-emit-mul and render-emit-ctx, and FAILS on a crash
# (exit 101 panic, a signal, a timeout, a non-zero exit with no diagnostic) or a missing patch; a clean refusal passes.
# Every other `full` leg runs hvcc mode (the default, D110), so this is the gate's only pd-mode check (judge 105 found a
# pd-mode panic the gates missed). `full` runs it as a leg (pdcheck_run) on the binary build_candidates built (~5 s).
# Extra args are ADDED (e.g. --compat both: also hvcc mode, and the patches refused in one mode only).
pdcheck_run () {  # $1 = pdlang binary, rest = extra pdcheck.py args
  local bin="$1" t0 rc; shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "pdcheck: harness/pdcheck.py (every corpus patch, -fcompat=libpd unless --compat is given, -c / render-emit-mul / render-emit-ctx) $*"
  python3 "$HARNESS/pdcheck.py" --bin "$bin" --out "$KIROCREW_SCRATCH/pdlang_pdcheck" "$@"
  rc=$?
  echo "pdcheck leg wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "pdcheck: a corpus patch crashed pdlang, or a patch is missing (pdcheck.py $* rc=$rc; listed above)"
}

# D1's vanilla-Pd regression legs (cycle 111, w2-pdrefgate): the compat modes `full` checks against libpd, ONE
# list. For each mode, `full` runs pdcheck (pdcheck_run --compat <mode>) and the gated pdref leg (pdref_gate_run).
# Adding a mode is one word here. Cycle 112 (D1) appended pdlang, the default since then.
PDREF_GATE_MODES="libpd pdlang"
PDREF_BASELINE="$HARNESS/baselines/pdref-pd.json"  # master's pre-D1 pd mode (= today's libpd); harness/baselines/README.md
# Cycle 136 (w3-held): the held baseline of each mode, master e3cf53b7 after D2 (harness/baselines/pdref-held-<mode>.json),
# checked after $PDREF_BASELINE by the same rule; in the modes of PDREF_HOLD_INF_MODES an inf row there must stay inf.
PDREF_HELD_BASELINE="$HARNESS/baselines/pdref-held"  # + -<mode>.json
PDREF_HOLD_INF_MODES="libpd"

# Gated pdref leg (cycle 111): harness/pdref.py (vanilla Pd via libpd vs pdlang, the corpus's 250 renders) in
# <mode>, then harness/pdref_baseline.py against $PDREF_BASELINE, with harness/baselines/deviations-<mode>.txt when
# that file exists. FAILS on a row >= 90 dB in the baseline that is below it now (and not listed), a baseline row
# missing from the report, or a runner error. $3 replaces the baseline: TESTING ONLY (`ci/run.sh pdref-gate
# --baseline FILE`, the negative check in harness/evidence/pdrefgate-cycle111/RESULTS.md); `full` never passes it.
# Cycle 136: then the same check against $PDREF_HELD_BASELINE-<mode>.json (with --hold-inf in PDREF_HOLD_INF_MODES);
# the deviations file applies to both. $3 replaces the pre-D1 baseline only.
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
  cur="$KIROCREW_SCRATCH/pdlang_pdref_gate/pdref-$mode.json"
  mkdir -p "$KIROCREW_SCRATCH/pdlang_pdref_gate"
  rm -f "$cur"
  say "pdref gate ($mode): harness/pdref.py --pdlang-arg=-fcompat=$mode vs $base and $held${inf:+ ($inf)}"
  python3 "$HARNESS/pdref.py" --bin "$bin" --pdlang-arg="-fcompat=$mode" \
    --out "$KIROCREW_SCRATCH/pdlang_pdref_gate/$mode" --json "$cur"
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

# pdref-gate tier (cycle 111): cargo build + the gated pdref leg of `full`, for each mode of PDREF_GATE_MODES.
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

# Driven OWL library leg (cycle 122, w4-pdrefplib, D2): harness/plibpd.py renders the 45 patches of
# harness/plib/gate-patches.txt in vanilla Pd (libpd, harness/pd_io_driver.c) and pdlang (-fcompat=<mode>), both with
# plib's events and audio input, and compares against harness/baselines/plibpd-<mode>.json (taken on master 808122a6).
# FAILS when a row that passed there (silent on both sides, or >= 90 dB) no longer does, a line-exact print / host-send
# trace stops being line-exact, a row that compiled becomes an error, a row is missing, or the runner errors (rc 2,
# e.g. no OWL library: PDLANG_PLIB_SRC). Improved rows are reported (`IMPROVED`), never failures. $3 replaces the
# baseline: TESTING ONLY (`ci/run.sh plibpd-gate --baseline FILE`).
plibpd_gate_run () {  # $1 = pdlang binary, $2 = compat mode, [$3 = baseline, testing only]
  local bin="$1" mode="$2" base="${3:-$HARNESS/baselines/plibpd-$2.json}" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  [ -f "$base" ] || fail "plibpd gate ($mode): no baseline at $base"
  say "plibpd gate ($mode): harness/plibpd.py --mode $mode vs $base (driven OWL library patches vs libpd)"
  python3 "$HARNESS/plibpd.py" --bin "$bin" --mode "$mode" --work "$KIROCREW_SCRATCH/pdlang_plibpd_gate" \
    --json "$KIROCREW_SCRATCH/pdlang_plibpd_gate/plibpd-$mode.full.json" --baseline "$base"
  rc=$?
  echo "plibpd gate wall time ($mode): $(( $(date +%s) - t0 )) s"
  [ $rc -eq 2 ] && fail "plibpd gate ($mode): runner error (plibpd.py rc=2)"
  [ $rc -eq 0 ] || fail "plibpd gate ($mode): a row fell below 90 dB / lost its silence, a trace stopped being line-exact, a row became an error or is missing (plibpd.py rc=$rc; FELL / TRACE / NEWERR / MISSING rows above)"
  echo "plibpd gate ($mode): PASS"
}

# plibpd-gate tier (cycle 122): cargo build + `full`'s driven OWL library leg, per mode of PDREF_GATE_MODES.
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

# FascinationMachine vs libpd leg (cycle 130, w2-fmpdgate, D2): harness/fmpd.py renders FascinationMachineI..V for 1 s
# and FascinationMachineII for 4 s in vanilla Pd (libpd, harness/pd_render_driver.c) and pdlang (-fcompat=<mode>), and
# compares against harness/baselines/fmpd-<mode>.json (taken on master 3ca24bf2), with
# harness/baselines/fmpd-deviations-<mode>.txt when it exists. FAILS when an unlisted row is below its baseline (by more
# than 0.1 dB; cycle 140: a row >= 90 dB in its baseline that stays >= 90 dB is held, reported MOVED) or below 90 dB,
# a listed row is below 80 dB (K5), a row is an error, a baseline row is missing or a row is
# not in the baseline, or the runner errors (rc 2, e.g. no FascinationMachine corpus: PDLANG_FM_SRC). $3 replaces the
# baseline and $4 the deviations file: TESTING ONLY (`ci/run.sh fmpd-gate --baseline FILE --deviations FILE`).
fmpd_gate_run () {  # $1 = pdlang binary, $2 = compat mode, [$3 = baseline, $4 = deviations file; testing only]
  local bin="$1" mode="$2" base="${3:-$HARNESS/baselines/fmpd-$2.json}" dev="${4:-}" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  [ -f "$base" ] || fail "fmpd gate ($mode): no baseline at $base"
  say "fmpd gate ($mode): harness/fmpd.py --mode $mode vs $base (FascinationMachine I-V vs libpd)"
  python3 "$HARNESS/fmpd.py" --bin "$bin" --mode "$mode" --work "$KIROCREW_SCRATCH/pdlang_fmpd_gate" \
    --json "$KIROCREW_SCRATCH/pdlang_fmpd_gate/fmpd-$mode.full.json" --baseline "$base" ${dev:+--deviations "$dev"}
  rc=$?
  echo "fmpd gate wall time ($mode): $(( $(date +%s) - t0 )) s"
  [ $rc -eq 2 ] && fail "fmpd gate ($mode): runner error (fmpd.py rc=2)"
  [ $rc -eq 0 ] || fail "fmpd gate ($mode): a row fell below its baseline (both >= 90 dB is held) or 90 dB unlisted, a listed row is below 80 dB, a row is an error, missing or not in the baseline (fmpd.py rc=$rc; FELL / BELOW90 / BELOW80 / ERROR / MISSING / NEW rows above)"
  echo "fmpd gate ($mode): PASS"
}

# fmpd-gate tier (cycle 130): cargo build + `full`'s FascinationMachine vs libpd leg, per mode of PDREF_GATE_MODES.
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

# plibpd tier (cycle 122): REPORT-ONLY, cargo build + harness/plibpd.py [args] (default --mode libpd, the 45 gated
# library patches; `--rows FILE`, `--json FILE`, `--baseline FILE` as in its docstring). Exits non-zero only on a runner
# error, or with --baseline on a gate failure.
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
  python3 "$HARNESS/plibpd.py" --bin "$BIN" --work "$KIROCREW_SCRATCH/pdlang_plibpd" "$@"
  rc=$?
  echo "plibpd tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "plibpd: rc=$rc (2 = runner error, 1 = a --baseline gate failure)"
  say "plibpd tier: done"
}

# Pd-equivalent variants (cycle 131, w4-varianttool, G5): harness/variants.py renders a row and each spec's edited copy
# (harness/variant-specs/*.py) in Pd and pdlang per pd mode; a variant's SNR counts only when Pd is unchanged.
variants () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "variants self-test (harness/test_variants.py)"
  python3 "$HARNESS/test_variants.py" || fail "harness/test_variants.py failed"
  say "variants: harness/variants.py (Pd-equivalent edited copies vs the row, vanilla Pd vs pdlang)"
  python3 "$HARNESS/variants.py" --bin "$BIN" --work "$KIROCREW_SCRATCH/pdlang_variants" "$@"
  rc=$?
  echo "variants tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "variants: rc=$rc (1 = a variant changed Pd or has no SNR, 2 = a spec or runner error)"
  say "variants tier: PASS (results: $KIROCREW_SCRATCH/pdlang_variants/results.txt unless --work)"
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

sweep_err () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  sweep_err_run "$BIN" "$@"
  say "sweep-err tier: PASS"
}

# model tier (cycle 34, task 34.2): the pure-Python sample-exact specs of hvcc's
# delays (harness/delay_model.py, verbatim test-delwrite.pd) and control/line~/
# phasor~ lowering (harness/control_model.py on the 3 verbatim control patches),
# each at its own default geometries, vs the native AND emcc hvcc oracles. FAILS
# on a non-zero exit, a missing `MODEL EXACT` line, or any non-zero diff_native /
# diff_emcc / schedule_vs_model count (diff_emcc_vs_native and mutant_* counts are
# reported, not gated: mutants are SUPPOSED to differ). No pdlang build needed.
HVCC_SIGNAL="/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/signal"
model_check () {  # $1 = label, $2 = log file, $3 = rc
  local label="$1" log="$2" rc="$3" bad
  [ "$rc" -eq 0 ] || fail "model ($label): exit $rc"
  grep -qx 'MODEL EXACT' "$log" || fail "model ($label): no 'MODEL EXACT' line"
  bad=$(python3 - "$log" <<'PY'
import json, sys
n = 0
for line in open(sys.argv[1]):
    if not line.startswith("{"):
        continue
    row = json.loads(line)
    for k, v in row.items():
        if (k in ("diff_native", "diff_emcc", "schedule_vs_model")) and v != 0:
            print(f"{row.get('patch', 'test-delwrite.pd')} {row['sr']}/{row['bs']}/{row['blocks']} {k}={v}")
            n += 1
    if row.get("exact") is False:
        print(f"{row.get('patch')} {row['sr']}/{row['bs']}/{row['blocks']} exact=false"); n += 1
sys.exit(0 if n == 0 else 1)
PY
) || fail "model ($label): non-zero differing count(s): $bad"
  local rows
  rows=$(grep -c '^{' "$log")
  [ "$rows" -gt 0 ] || fail "model ($label): no result rows"
  echo "model ($label): MODEL EXACT, $rows row(s), every diff_native/diff_emcc/schedule_vs_model = 0"
}

model_legs () {
  local t0 rc log
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  log="$KIROCREW_SCRATCH/pdlang_model"; mkdir -p "$log"
  say "model: harness/delay_model.py --emcc (verbatim test-delwrite.pd, default geometries)"
  python3 "$HARNESS/delay_model.py" --emcc --scratch "$log/delay" 2>&1 | tee "$log/delay.log"
  rc=${PIPESTATUS[0]}
  model_check "delay" "$log/delay.log" "$rc"
  say "model: harness/control_model.py --emcc --schedule --mutants (test-line, test-phasor-signal, test-phasor-control)"
  python3 "$HARNESS/control_model.py" --emcc --schedule --mutants --scratch "$log/control" \
    --pd "$HVCC_SIGNAL/test-line.pd" --pd "$HVCC_SIGNAL/test-phasor-signal.pd" \
    --pd "$HVCC_SIGNAL/test-phasor-control.pd" 2>&1 \
    | sed -E 's/, "schedule": \[.*\]//' | tee "$log/control.log"
  rc=${PIPESTATUS[0]}
  model_check "control" "$log/control.log" "$rc"
  # discrimination: every mutant must differ on >= 1 geometry of >= 1 patch (a mutant
  # can be inert on a patch that lacks its object, e.g. line_le on test-phasor-control)
  local mu hits
  for mu in del_plus1 line_le trigger_ltr retarget_x; do
    hits=$(grep -E "^DISCRIM .* $mu: differs on [1-9]" "$log/control.log" | wc -l)
    [ "$hits" -gt 0 ] || fail "model (control): mutant $mu differs on NO patch/geometry (the model does not discriminate it)"
    echo "model (control): mutant $mu discriminated on $hits patch(es)"
  done
  timed_model_leg "$log"
  echo "model wall time: $(( $(date +%s) - t0 )) s"
}

# timed control model (cycle 44, task 44.2): harness/control_timed_model.py reproduces, from the
# .pd text alone, the PRINT trace hvcc prints for the 6 timed upstream control vectors
# (test_delay / test_pipe / test_metro / test_timer / test_line / test_loadbang) + 4 probes
# (goldens hand-written first), LINE-EXACT vs the golden AND hvcc HV_SIMD_NONE native (gcc) AND
# hvcc emcc/wasmtime; a negative probe (golden deliberately wrong) must be rejected; every mutant
# (lifo, del_plus1, metro_float, block_ts, flush_keep_ts, recv_shallow_first) must change >= 1 trace.
TIMED_PROBES="$HARNESS/evidence/timedmodel-cycle44/probes"
timed_model_leg () {  # $1 = log dir
  local log="$1" rc rows bad mu
  say "model: harness/control_timed_model.py --hvcc --emcc --mutants (6 timed control vectors + 4 probes + judge j12 j13 j14 j15 + 1 negative)"
  python3 "$HARNESS/control_timed_model.py" --hvcc --emcc --mutants --scratch "$log/timed" \
    --probe "$TIMED_PROBES/t1_del_same_sample_fifo.pd" --probe "$TIMED_PROBES/t2_metro_stopped_by_del_timer.pd" \
    --probe "$TIMED_PROBES/t3_pipe_pending_flush_slots.pd" --probe "$TIMED_PROBES/t4_loadbang_subpatch_depth.pd" \
    --probe "$HARNESS/evidence/judge-probes-cycle44/probes/j12_metro_stop_pipe_del_trunc.pd" \
    --probe "$HARNESS/evidence/judge-probes-cycle45/probes/j13_del_float_left_pipe_list_timer.pd" \
    --probe "$HARNESS/evidence/judge-probes-cycle45/probes/j14_pipe_flush_slot_order_timer.pd" \
    --probe "$HARNESS/evidence/judge-probes-cycle46/probes/j15_metro_float_start_stop0_period_tie.pd" \
    --probe-fail "$TIMED_PROBES/n1_del_fifo_reversed.pd" 2>&1 | tee "$log/timed.log"
  rc=${PIPESTATUS[0]}
  [ "$rc" -eq 0 ] || fail "model (timed): exit $rc"
  grep -qx 'TIMED MODEL EXACT' "$log/timed.log" || fail "model (timed): no 'TIMED MODEL EXACT' line"
  rows=$(grep -c '^{' "$log/timed.log")
  [ "$rows" -eq 15 ] || fail "model (timed): $rows result rows (want 15)"
  bad=$(grep '^{' "$log/timed.log" | grep -v -e '"status": "EXACT"' -e '"status": "EXPECTED-FAIL ok"' | wc -l)
  [ "$bad" -eq 0 ] || fail "model (timed): $bad row(s) not EXACT / EXPECTED-FAIL ok"
  for mu in lifo del_plus1 metro_float block_ts flush_keep_ts recv_shallow_first; do
    grep -qE "^DISCRIM $mu: changes [1-9]" "$log/timed.log" \
      || fail "model (timed): mutant $mu changes NO trace (the model does not discriminate it)"
  done
  echo "model (timed): TIMED MODEL EXACT, $rows row(s) (12 line-exact vs golden + hvcc native + emcc, 1 negative rejected), 6 mutants discriminated"
}

model () {
  versions
  model_legs
  say "model tier: PASS (delay + control models sample-exact vs native and emcc hvcc; timed control model line-exact)"
}

# ctlvec-pdlang (cycle 39, task 39.1): the pdlang leg of the control-vector oracle, GATED.
# Only the tests pdlang supports (control_vectors.PDLANG_SUPPORTED: test_width, test_print,
# test_trigger, test_naked_dollar) + the print probes + one NEGATIVE probe whose golden is
# deliberately reversed. Per row: pdlang's print trace (ctx ABI + harness/pdlang_print_shim.c)
# LINE-EXACT vs the golden AND vs hvcc HV_SIMD_NONE stdout, native (gcc) and wasm (wasi-sdk +
# wasmtime, hvcc side built with emcc); thumbv7em hard-float link. FAILS on any mismatch, and
# if the negative row is not rejected. A leg of `full` (~10 s).
CTLVEC_PROBES="$HARNESS/evidence/print-cycle39/probes"
CTLVEC_PROBES40="$HARNESS/evidence/ctlbinop-cycle40/probes"   # cycle 40: fan-out + binop probes
CTLVEC_JUDGE39="$HARNESS/evidence/judge-probes-cycle39/probes"  # the cycle-39 judge's j1 / j2
CTLVEC_PROBES41="$HARNESS/evidence/ctlmsg-cycle41/probes"      # cycle 41: ',' / ';' / s-r bus / sub-patch probes
CTLVEC_JUDGE40="$HARNESS/evidence/judge-probes-cycle40/probes"  # the cycle-40 judge's j5 / j6
CTLVEC_PROBES42="$HARNESS/evidence/ctlmath-cycle42/probes"     # cycle 42: binop / unop / bang / number probes
CTLVEC_JUDGE41="$HARNESS/evidence/judge-probes-cycle41/probes"  # the cycle-41 judge's j7 / j8
CTLVEC_PROBES43="$HARNESS/evidence/ctlvalue-cycle43/probes"    # cycle 43: value / routing / conversion probes
CTLVEC_JUDGE42="$HARNESS/evidence/judge-probes-cycle42/probes"  # the cycle-42 judge's j9
CTLVEC_JUDGE43="$HARNESS/evidence/judge-probes-cycle43/probes"  # the cycle-43 judge's j10
CTLVEC_PROBES44="$HARNESS/evidence/ctllist-cycle44/probes"     # cycle 44: list family / pack s / until probes
CTLVEC_JUDGE44="$HARNESS/evidence/judge-probes-cycle44/probes"  # the cycle-44 judge's j11
CTLVEC_PROBES45="$HARNESS/evidence/ctltimed-cycle45/probes"    # cycle 45: static timed class (del / pipe / timer)
CTLVEC_RETIRED45="$HARNESS/evidence/ctltimed-cycle45/retired"  # cycle 45: corpus-errors rows retired (now lowered)
CTLVEC_JUDGE45="$HARNESS/evidence/judge-probes-cycle45/probes"  # the cycle-45 judge's j13 / j14
CTLVEC_PROBES46="$HARNESS/evidence/ctlqueue-cycle46/probes"    # cycle 46: run-time control queue (metro / control line)
CTLVEC_RETIRED46="$HARNESS/evidence/ctlqueue-cycle46/retired"  # cycle 46: corpus-errors rows retired (now lowered)
CTLVEC_JUDGE46="$HARNESS/evidence/judge-probes-cycle46/probes"  # the cycle-46 judge's j15 / j16
CTLVEC_PROBES47="$HARNESS/evidence/ctlmisc-cycle47/probes"     # cycle 47: stripnote / random / makenote / tgl probes
CTLVEC_JUDGE47="$HARNESS/evidence/judge-probes-cycle47/probes"  # the cycle-47 judge's j17b / j18
CTLVEC_PROBES48="$HARNESS/evidence/ctlstrict-cycle48/probes"   # cycle 48: metro-fed pipe / timer, escaped-space labels
CTLVEC_RETIRED48="$HARNESS/evidence/ctlstrict-cycle48/retired" # cycle 48: corpus-errors rows retired (now lowered)
CTLVEC_LABELS48="$HARNESS/evidence/ctlstrict-cycle48/labels"   # cycle 48: print labels vs hvcc (no golden)
CTLVEC_JUDGE48="$HARNESS/evidence/judge-probes-cycle48/probes"  # the cycle-48 judge's j19
CTLVEC_ABS48="$HARNESS/evidence/abstractions-cycle48/probes"    # cycle 48/49: user abstractions, $0 / $N
CTLVEC_ABS49="$HARNESS/evidence/abstractions2-cycle49/probes"   # cycle 49: loadbang order, symbol, $ labels
CTLVEC_JUDGE49="$HARNESS/evidence/judge-probes-cycle49/probes"  # the cycle-49 judge's j21 / j22
CTLVEC_TAB50="$HARNESS/evidence/tables-cycle50/probes"          # cycle 50: control tables
CTLVEC_JUDGE50="$HARNESS/evidence/judge-probes-cycle50/probes"  # the cycle-50 judge's j24 + j23 (B59, fixed cycle 51)
CTLVEC_GUI51="$HARNESS/evidence/gui-cycle51/probes"             # cycle 51: GUI value objects, B59
CTLVEC_JUDGE51="$HARNESS/evidence/judge-probes-cycle51/probes"  # the cycle-51 judge's j25 / j26
CTLVEC_HR52="$HARNESS/evidence/hostrecv-cycle52/probes"         # cycle 52: host-less receives (D102), list store send
CTLVEC_RETIRED52="$HARNESS/evidence/hostrecv-cycle52/retired"   # cycle 52: corpus-errors rows retired (now lowered)
CTLVEC_JUDGE52="$HARNESS/evidence/judge-probes-cycle52/probes"  # the cycle-52 judge's j27b / j28
CTLVEC_SC53="$HARNESS/evidence/sigctl-cycle53/probes"           # cycle 53: signal -> control (snapshot~, inlet~, threshold~)
CTLVEC_JUDGE53="$HARNESS/evidence/judge-probes-cycle53/probes"  # the cycle-53 judge's j29 / j30b / j31
CTLVEC_FM71="$HARNESS/evidence/fm7-cycle71/probes"              # cycle 71: B79 (`symbol stop` into delay) + switchcase audit
CTLVEC_JUDGE71="$HARNESS/evidence/judge-probes-cycle71/probes"  # the cycle-71 judge's j71a / j71b / jn71 (B79 order + metro-fed del)
CTLVEC_FM72="$HARNESS/evidence/fm8-cycle72/probes"              # cycle 72: BF-10 `t s` into print, BF-11 a symbol into pack's left inlet
CTLVEC_JUDGE72="$HARNESS/evidence/judge-probes-cycle72/probes"  # the cycle-72 judge's j72a / j72b / jn72 (timed `t s f b`, pack symbol then right inlet)
CTLVEC_JUDGE73="$HARNESS/evidence/judge-probes-cycle73/probes"  # the cycle-73 judge's j73a / j73b / jn73 (queue tabread of a fractional / negative index, del into two root array graphs)
CTLVEC_FM73="$HARNESS/evidence/fm9-cycle73/probes"              # cycle 73: root `#X array` graphs with a user abstraction, read-only tabread on the queue
CTLVEC_FM74="$HARNESS/evidence/fm10-cycle74/probes"             # cycle 74: shared run-time queue dispatch bodies (one receiver from two places, a re-entered body, timed paths into one)
CTLVEC_JUDGE74="$HARNESS/evidence/judge-probes-cycle74/probes"  # the cycle-74 judge's j74a / j74b / nj74 (a shared queue body called with different run-time floats; a branch on that parameter)
CTLVEC_FM75="$HARNESS/evidence/fm11-cycle75/probes"             # cycle 75: the pending proof's Rules P / R (exclusive spigot pair, a run-time metro period, a pipe delay and a metro period from one value; s48_r11's shape)
CTLVEC_JUDGE75="$HARNESS/evidence/judge-probes-cycle75/probes"  # the cycle-75 judge's j75b (Rule R with a `* 0.75` scale, two messages per tick, the period changed at run time)
HVCC_CONTROL="/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control"
ctlvec_pdlang_run () {  # $1 = pdlang binary, rest = extra control_vectors.py args
  local bin="$1" t0 rc; shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "ctlvec-pdlang: harness/control_vectors.py --pdlang (99 hvcc control tests + 6 expect-error/-warning + 129 probes + 21 negatives + 20 long-render rows; cycle 73: + 5 probes + 2 negatives; cycle 74: + 6 probes + 2 negatives; cycle 75: + 5 probes)"
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 \
    --scratch "$KIROCREW_SCRATCH/pdlang_ctlvec_pdlang" \
    --probe "$CTLVEC_PROBES/p1_g_floats.pd" --probe "$CTLVEC_PROBES/p2_symbols_dollar.pd" \
    --probe "$CTLVEC_PROBES/p3_order_width_dac.pd" --probe-fail "$CTLVEC_PROBES/n1_order_reversed.pd" \
    --probe "$CTLVEC_PROBES40/f1_fanout_msgs.pd" --probe "$CTLVEC_PROBES40/f2_fanout_hot_cold.pd" \
    --probe "$CTLVEC_PROBES40/f3_binop_semantics.pd" --probe "$CTLVEC_PROBES40/f4_fanout_div_abs.pd" \
    --probe "$CTLVEC_JUDGE39/j1_g_lists_nested.pd" --probe "$CTLVEC_JUDGE39/j2_multi_label_tfab.pd" \
    --probe-fail "$CTLVEC_PROBES40/n2_fanout_reversed.pd" \
    --probe "$CTLVEC_PROBES41/c1_bus_recv_order.pd" --probe "$CTLVEC_PROBES41/c2_remote_after_fanout_dollar_cold.pd" \
    --probe "$CTLVEC_PROBES41/c3_subpatch_depth_xsort.pd" --probe "$CTLVEC_PROBES41/c4_comma_dollar_parts_bus_sym.pd" \
    --probe "$CTLVEC_PROBES41/c5_leading_semi_empty_remote.pd" \
    --probe "$CTLVEC_JUDGE40/j5_fanout_nested_tfeedback.pd" --probe "$CTLVEC_JUDGE40/j6_list_cold_k_div_trunc.pd" \
    --probe-fail "$CTLVEC_PROBES41/n3_recv_order_reversed.pd" \
    --probe "$CTLVEC_PROBES42/g1_intcast_mod_shift_bits.pd" --probe "$CTLVEC_PROBES42/g2_pow_defaults_logic.pd" \
    --probe "$CTLVEC_PROBES42/g3_unop_edges_lists.pd" --probe "$CTLVEC_PROBES42/g4_cmp_cold_hot_bang_number.pd" \
    --probe "$CTLVEC_JUDGE41/j7_leading_semi_local_bus.pd" --probe "$CTLVEC_JUDGE41/j8_remote_parts_after_siblings.pd" \
    --probe-fail "$CTLVEC_PROBES42/n4_mod_as_c_remainder.pd" \
    --probe "$CTLVEC_PROBES43/v1_f_i_cold_hot_lists.pd" --probe "$CTLVEC_PROBES43/v2_change_moses_spigot_edges.pd" \
    --probe "$CTLVEC_PROBES43/v3_sel_route_pack_unpack_mixed.pd" --probe "$CTLVEC_PROBES43/v4_swap_clip_conversions.pd" \
    --probe "$CTLVEC_JUDGE42/j9_binop_unop_mix.pd" --probe "$CTLVEC_JUDGE43/j10_value_route_mix.pd" \
    --probe-fail "$CTLVEC_PROBES43/n5_change_repeat_wrong.pd" \
    --probe "$CTLVEC_PROBES44/l1_append_prepend_mixed_empty.pd" --probe "$CTLVEC_PROBES44/l2_split_at_below_above.pd" \
    --probe "$CTLVEC_PROBES44/l3_trim_float_vs_symbol_length.pd" --probe "$CTLVEC_PROBES44/l5_store_ranges_literal_symbols.pd" \
    --probe "$CTLVEC_PROBES44/l6_until_count_error_pack_symbols.pd" \
    --probe "$CTLVEC_JUDGE44/j11_list_prepend_length_trim_store.pd" \
    --probe-fail "$CTLVEC_PROBES44/n6_split_outlet_order_wrong.pd" \
    --probe "$TIMED_PROBES/t1_del_same_sample_fifo.pd" --probe "$TIMED_PROBES/t3_pipe_pending_flush_slots.pd" \
    --probe "$CTLVEC_PROBES45/c1_del_retrigger_rightinlet.pd" --probe "$CTLVEC_PROBES45/c2_pipe_clear_between.pd" \
    --probe "$CTLVEC_PROBES45/c3_timer_two_dels_restart.pd" --probe "$CTLVEC_PROBES45/c4_value_objects_in_del_dispatch.pd" \
    --probe "$CTLVEC_PROBES45/c5_horizon_edge.pd" --probe "$CTLVEC_PROBES45/c6_sr_dependent_order.pd" \
    --probe-sr "44100:$CTLVEC_PROBES45/c6_sr_dependent_order.pd" \
    --probe "$CTLVEC_PROBES45/c7_comma_msg_in_del_dispatch.pd" \
    --probe-fail "$CTLVEC_PROBES45/n7_retrigger_order_wrong.pd" --probe-fail "$TIMED_PROBES/n1_del_fifo_reversed.pd" \
    --probe "$CTLVEC_RETIRED45/ctl41_e03_send_from_del.pd" --probe "$CTLVEC_RETIRED45/ctl42_e01_unop_from_del.pd" \
    --probe "$CTLVEC_RETIRED45/ctl42_e09_number_obj_from_del.pd" --probe "$CTLVEC_RETIRED45/herr39_e01_print_after_del.pd" \
    --probe "$CTLVEC_RETIRED45/herr39_e05_print_retrigger_del.pd" --probe "$CTLVEC_RETIRED45/herr43_e01_value_from_del.pd" \
    --probe "$CTLVEC_RETIRED45/herr44_e01_list_from_del.pd" \
    --probe "$CTLVEC_JUDGE45/j13_del_float_left_pipe_list_timer.pd" \
    --probe "$CTLVEC_JUDGE45/j14_pipe_flush_slot_order_timer.pd" \
    --probe "$TIMED_PROBES/t2_metro_stopped_by_del_timer.pd" --probe "$CTLVEC_JUDGE44/j12_metro_stop_pipe_del_trunc.pd" \
    --probe "$CTLVEC_PROBES46/q1_metro_period_inlet_change.pd" \
    --probe-sr "44100:$CTLVEC_PROBES46/q1_metro_period_inlet_change.pd" \
    --probe "$CTLVEC_PROBES46/q2_metro_stop_restart_by_dels.pd" --probe "$CTLVEC_PROBES46/q4_line_ramp_stopped_on_tick.pd" \
    --probe-fail "$CTLVEC_PROBES46/n46_metro_stop_restart_wrong.pd" \
    --probe "$CTLVEC_RETIRED46/ctl45_r01_metro_print.pd" --probe "$CTLVEC_RETIRED46/ctl45_r02_control_line.pd" \
    --probe "$CTLVEC_RETIRED46/ctl45_r03_self_rearming_del.pd" --probe "$CTLVEC_RETIRED46/ctl45_r05_flush_reenters_pipe.pd" \
    --probe-hvcc "1000:$HVCC_CONTROL/test-metro.pd" --probe-hvcc "200:$HVCC_CONTROL/test-line.pd" \
    --probe-hvcc "1000:$TIMED_PROBES/t2_metro_stopped_by_del_timer.pd" \
    --probe-hvcc "1000:$CTLVEC_PROBES46/q5_free_metros_counter_line.pd" \
    --probe-hvcc "1000:$CTLVEC_JUDGE44/j12_metro_stop_pipe_del_trunc.pd" \
    --probe "$CTLVEC_JUDGE46/j15_metro_float_start_stop0_period_tie.pd" \
    --probe-hvcc "1000:$CTLVEC_JUDGE46/j15_metro_float_start_stop0_period_tie.pd" \
    --probe-hvcc "1000:$CTLVEC_JUDGE46/j16_line_retarget_set_ramp_nogolden.pd" \
    --probe "$CTLVEC_PROBES47/p47a_stripnote_offs_lists.pd" --probe "$CTLVEC_PROBES47/p47b_random_seeds.pd" \
    --probe "$CTLVEC_PROBES47/p47c_makenote_overlap_durations.pd" --probe "$CTLVEC_PROBES47/p47d_tgl_bang_float_list.pd" \
    --probe-fail "$CTLVEC_PROBES47/n47_makenote_offs_reversed.pd" \
    --probe-hvcc "1000:$CTLVEC_PROBES47/p47c_makenote_overlap_durations.pd" \
    --probe-hvcc "100:$HVCC_CONTROL/test-makenote.pd" \
    --probe "$CTLVEC_JUDGE47/j17b_declare_f_ordinals.pd" \
    --probe "$CTLVEC_JUDGE47/j18_makenote_vel0_dur_change_stripnote.pd" \
    --probe-hvcc "1000:$CTLVEC_JUDGE47/j18_makenote_vel0_dur_change_stripnote.pd" \
    --probe "$CTLVEC_PROBES48/p48a_metro_fed_pipe_shorter.pd" --probe "$CTLVEC_PROBES48/p48b_metro_fed_timer_pipe.pd" \
    --probe "$CTLVEC_PROBES48/p48c_print_label_escaped_space.pd" --probe "$CTLVEC_PROBES48/p48d_metro_fed_pipe_ties.pd" \
    --probe-fail "$CTLVEC_PROBES48/n48_metro_fed_pipe_wrong.pd" \
    --probe "$CTLVEC_PROBES46/q3_metro_pipe_timer.pd" --probe "$CTLVEC_RETIRED48/q46_r02_metro_fed_pipe.pd" \
    --probe-hvcc "1000:$CTLVEC_PROBES46/q3_metro_pipe_timer.pd" --probe-hvcc "1000:$CTLVEC_RETIRED48/q46_r02_metro_fed_pipe.pd" \
    --probe-hvcc "1000:$CTLVEC_PROBES48/p48d_metro_fed_pipe_ties.pd" --probe-hvcc "1000:$CTLVEC_PROBES48/p48b_metro_fed_timer_pipe.pd" \
    --probe-hvcc "1:$CTLVEC_LABELS48/l1_space.pd" --probe-hvcc "1:$CTLVEC_LABELS48/l2_two_spaces.pd" \
    --probe-hvcc "1:$CTLVEC_LABELS48/l4_backslash.pd" --probe-hvcc "1:$CTLVEC_LABELS48/l8_lead_space.pd" \
    --probe "$CTLVEC_JUDGE47/j17_declare_f_ordinals_escaped_space.pd" \
    --probe "$CTLVEC_JUDGE48/j19_metro_two_pipes_escaped_label.pd" \
    --probe-hvcc "1000:$CTLVEC_JUDGE48/j19_metro_two_pipes_escaped_label.pd" \
    --probe "$CTLVEC_ABS48/p48a_two_instances_dollar0_local.pd" --probe "$CTLVEC_ABS48/p48b_nested_dollar2_symbol_missing.pd" \
    --probe "$CTLVEC_ABS48/p48c_shadow_builtin_mtof.pd" --probe "$CTLVEC_ABS48/p48d_declare_order_dollar0_value.pd" \
    --probe-fail "$CTLVEC_ABS48/n48_two_instances_reversed.pd" \
    --probe "$CTLVEC_ABS49/q49a_loadbang_three_depths.pd" --probe "$CTLVEC_ABS49/q49b_symbol_dollar1_two_instances.pd" \
    --probe "$CTLVEC_ABS49/q49c_dollar0_print_labels.pd" --probe "$CTLVEC_ABS49/e04c49_print_label_dollar0.pd" \
    --probe-fail "$CTLVEC_ABS49/n49_loadbang_root_first.pd" \
    --probe "$CTLVEC_JUDGE49/j21_two_instances_one_depth_loadbang.pd" \
    --probe "$CTLVEC_JUDGE49/j22_dollar1_symbol_label_two_instances.pd" \
    --probe "$CTLVEC_TAB50/p50a_read_edges.pd" --probe "$CTLVEC_TAB50/p50b_write_edges_set.pd" \
    --probe "$CTLVEC_TAB50/p50c_dollar0_two_instances.pd" --probe "$CTLVEC_TAB50/p50d_tabread_set_clamp.pd" \
    --probe "$CTLVEC_TAB50/p50e_timed_write_read.pd" --probe-fail "$CTLVEC_TAB50/n50_tabread_set_reclamp.pd" \
    --probe-hvcc "1:$HVCC_CONTROL/variable_args.pd" \
    --probe "$CTLVEC_JUDGE50/j24_public_table_two_writers.pd" \
    --probe "$CTLVEC_JUDGE50/j23_array_finalize_sizes.pd" \
    --probe "$CTLVEC_GUI51/g51a_floatatom_send_recv.pd" --probe "$CTLVEC_GUI51/g51b_iem_out_of_range_tgl.pd" \
    --probe "$CTLVEC_GUI51/g51c_gui_dollar0_abstraction.pd" --probe "$CTLVEC_GUI51/g51d_b59_root_arrays.pd" \
    --probe "$CTLVEC_GUI51/g51e_gui_send_receive_no_host_r.pd" --probe-fail "$CTLVEC_GUI51/n51_gui_send_before_outlet.pd" \
    --probe "$CTLVEC_JUDGE51/j25_gui_subcanvas_floatatom_init.pd" --probe "$CTLVEC_JUDGE51/j26_nbx_bang_tgl_zero.pd" \
    --probe "$CTLVEC_HR52/p52a_hostless_r_beside_bus.pd" --probe "$CTLVEC_HR52/p52b_gui_recv_no_sender.pd" \
    --probe-it "3:$CTLVEC_HR52/p52c_list_store_send_next_block.pd" \
    --probe-it "2:$CTLVEC_HR52/p52d_list_store_send_symbol_hash_two_r.pd" \
    --probe-it "11:$CTLVEC_HR52/p52e_list_store2_numeric.pd" \
    --probe-it-fail "3:$CTLVEC_HR52/n52_list_store_send_same_block.pd" \
    --probe "$CTLVEC_RETIRED52/r51_04_gui_recv_host_input.pd" --probe "$CTLVEC_RETIRED52/e02_print_host_r.pd" \
    --probe-it "2:$CTLVEC_RETIRED52/e05_list_store_send.pd" \
    --probe-it "2:$CTLVEC_JUDGE52/j27b_list_store_send_plus_inpatch_s_outlet.pd" \
    --probe "$CTLVEC_JUDGE52/j28_hostless_dollar0_in_two_instances.pd" \
    --probe-it "2:$CTLVEC_SC53/p53a_snapshot_phasor_times.pd" --probe "$CTLVEC_SC53/p53b_threshold_phasor_debounce.pd" \
    --probe "$CTLVEC_SC53/p53c_threshold_state_set_noop.pd" --probe "$CTLVEC_SC53/p53d_subpatch_inlet_phasor.pd" \
    --probe-it-fail "2:$CTLVEC_SC53/n53_snapshot_stamped_same_sample.pd" \
    --probe-it "2:$CTLVEC_JUDGE53/j29_snapshot_phasor440_blocks.pd" \
    --probe "$CTLVEC_JUDGE53/j30b_threshold_snapshot_four_dels.pd" \
    --probe "$CTLVEC_JUDGE53/j31_snapshot_sig_same_instant_float_msg.pd" \
    --probe-it "2:$CTLVEC_FM71/p71a_del_symstop_same_instant.pd" --probe-it "4:$CTLVEC_FM71/p71b_del_symdog_sym7_retrigger.pd" \
    --probe-it "2:$CTLVEC_FM71/p71c_metro_symstop.pd" --probe-it "1:$CTLVEC_FM71/p71e_sel_symbol_prefix.pd" \
    --probe-it-fail "2:$CTLVEC_FM71/n71_del_symstop_as_default.pd" \
    --probe-it "3:$CTLVEC_JUDGE71/j71a_del_comma_symstop_order.pd" --probe-it "6:$CTLVEC_JUDGE71/j71b_metro_fed_del_symstop.pd" \
    --probe-it-fail "6:$CTLVEC_JUDGE71/jn71_metro_fed_del_symstop_as_default.pd" \
    --probe "$CTLVEC_FM72/p72d_trigger_s_casts.pd" --probe "$CTLVEC_FM72/p72e_trigger_mixed_s_symbol.pd" \
    --probe "$CTLVEC_FM72/p72f_pack_symbol_left.pd" --probe "$CTLVEC_FM72/p72g_timed_trigger_s_pack.pd" \
    --probe-fail "$CTLVEC_FM72/n72a_trigger_s_as_anything.pd" \
    --probe "$CTLVEC_JUDGE72/j72a_del_trigger_s_f_b.pd" --probe "$CTLVEC_JUDGE72/j72b_pack_symbol_then_right_then_bang.pd" \
    --probe-fail "$CTLVEC_JUDGE72/jn72_pack_symbol_kept_as_text.pd" \
    --probe "$CTLVEC_FM73/p73a_root_graph_static_read.pd" --probe-it "2:$CTLVEC_FM73/p73b_root_graph_queue_counter.pd" \
    --probe "$CTLVEC_FM73/p73c_two_arrays_one_graph_flag0.pd" --probe-fail "$CTLVEC_FM73/n73a_tabread_without_clamp.pd" \
    --probe-it "2:$CTLVEC_JUDGE73/j73a_queue_fractional_index.pd" --probe "$CTLVEC_JUDGE73/j73b_del_two_graphs_short_A.pd" \
    --probe-fail "$CTLVEC_JUDGE73/jn73_declared_size_kept.pd" \
    --probe "$CTLVEC_FM74/p74a_two_dels_one_receiver_same_instant.pd" --probe "$CTLVEC_FM74/p74b_tbb_same_send_twice.pd" \
    --probe "$CTLVEC_FM74/p74c_del_metro_shared_body_rearm.pd" --probe "$CTLVEC_FM74/p74d_two_metros_one_receiver_same_instant.pd" \
    --probe-fail "$CTLVEC_FM74/n74_tbb_shared_body_state_not_kept.pd" \
    --probe "$CTLVEC_JUDGE74/j74a_shared_body_runtime_float_param.pd" --probe "$CTLVEC_JUDGE74/j74b_shared_body_branch_on_param.pd" \
    --probe-fail "$CTLVEC_JUDGE74/nj74_shared_body_param_frozen.pd" \
    --probe-it "3:$CTLVEC_FM75/p75a_metro_pipe_burst3_period_changed.pd" --probe "$CTLVEC_FM75/p75b_pair_gated_pipe.pd" \
    --probe-it "3:$CTLVEC_FM75/p75c_runtime_tempo_pipe_metro.pd" --probe "$CTLVEC_FM75/p75d_s48_r11_metro_period_changed.pd" \
    --probe-it "3:$CTLVEC_JUDGE75/j75b_pipe_three_quarter_period_two_per_tick.pd" \
    --probe-hvcc "1:$HARNESS/evidence/fm9-cycle73/herr/e73a_array_graph_in_pd_sub.pd" "$@"  # cycle 101 (w1-sublets): retired sweep-err row, now a MATCH
  rc=$?
  echo "ctlvec-pdlang wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "ctlvec-pdlang: a pdlang print trace differs from the golden / hvcc NONE, or the negative row was not rejected (rc=$rc)"
  echo "ctlvec-pdlang: PASS (every row line-exact native + wasm; ARM links; the negative row rejected)"
}

ctlvec_pdlang () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  say "ctlvec-pdlang: harness/test_control_vectors.py (runner self-test)"
  python3 "$HARNESS/test_control_vectors.py" || fail "harness/test_control_vectors.py failed"
  ctlvec_pdlang_run "$BIN" "$@"
  say "ctlvec-pdlang tier: PASS"
}

# midivec (cycle 54 judge, B60 step 1): the MIDI host-input oracle, GATED, the LAST leg of `full`.
# harness/midi_vectors.py feeds hvcc's tests/test_midi.py event list (harness/midi_test_events.txt) to hvcc
# (native gcc + emcc, hvN / hvE vs golden) and to pdlang through pdlang_send_message (natG natH wasmG wasmE
# wasmH) + a thumbv7em link: the 13 test_midi vectors with a valid oracle (test_midiin is oracle-blocked, D103,
# and excluded without --all), the worker's p54a-d + negative n54, the cycle-54 judge's j32-j34.
# Cycle 55 (judge, B60 step 2): + the host-OUTPUT side (pdlang_host_send vs hvcc's test_midi_out.cpp sendHook):
# `--midi-out` = the 13 non-skipped test_midi_out vectors, the worker's p55a-e + negative n55, the judge's
# j35b-j37. 43 rows, ~55 s.
MIDIVEC_LISTS=("$HARNESS/evidence/midiin-cycle54/midivec-probes.txt" "$HARNESS/evidence/judge-probes-cycle54/midivec-probes.txt"
               "$HARNESS/evidence/midiout-cycle55/midivec-probes.txt" "$HARNESS/evidence/judge-probes-cycle55/midivec-probes.txt")
midivec_run () {
  local bin="$1" t0 rc f probes=()
  shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"   # the probe lists hold repo-relative paths
  for f in "${MIDIVEC_LISTS[@]}"; do
    [ -f "$f" ] || fail "midivec: probe list $f missing"
    # shellcheck disable=SC2207
    probes+=($(cat "$f"))
  done
  say "midivec: harness/midi_vectors.py --pdlang (13 hvcc test_midi + 13 test_midi_out vectors + 15 probes + 2 negatives)"
  python3 "$HARNESS/midi_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$KIROCREW_SCRATCH/pdlang_midivec" "${probes[@]}" "$@"
  rc=$?
  echo "midivec wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "midivec: a pdlang MIDI trace differs from the golden / hvcc, or the negative row was not rejected (rc=$rc)"
  echo "midivec: PASS (every row line-exact native + wasm; ARM links; the negative row rejected)"
}

midivec () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  midivec_run "$BIN" "$@"
  say "midivec tier: PASS"
}

# cyclone (cycle 56 judge): hvcc's tests/test_signal_cyclone.py vectors, GATED, a leg of `full` (after
# ctlvec-pdlang). harness/control_vectors.py --suite signal_cyclone runs the 7 supported vectors (CYCLONE_SUPPORTED:
# lt-gt lte-gte eq-neq bit-not bit-and bit-or exc-or) with the same 7-column + ARM contract as ctlvec-pdlang, plus the
# worker's p56a-d + negative n56, the cycle-53 judge's j30 (the B62 shape) and the cycle-56 judge's j39. 14 rows, ~16 s.
# Cycle 57 judge: + the 5 transcendental vectors (CYCLONE_SUPPORTED, 12 hvcc vectors in all), w1-cyclone2's p57a-d +
# negative n57 + the cycle-56 judge's j38 (B65 a), and the cycle-57 judge's j40 / j41. 27 rows, ~26 s.
CYCLONE_LISTS=("$HARNESS/evidence/cyclone-cycle56/ctlvec-probes.txt" "$HARNESS/evidence/judge-probes-cycle56/ctlvec-probes.txt"
               "$HARNESS/evidence/cyclone2-cycle57/ctlvec-probes.txt" "$HARNESS/evidence/judge-probes-cycle57/ctlvec-probes.txt")
cyclone_run () {
  local bin="$1" t0 rc f probes=()
  shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"   # the probe lists hold repo-relative paths
  for f in "${CYCLONE_LISTS[@]}"; do
    [ -f "$f" ] || fail "cyclone: probe list $f missing"
    # shellcheck disable=SC2207
    probes+=($(cat "$f"))
  done
  say "cyclone: harness/control_vectors.py --suite signal_cyclone --pdlang (12 hvcc test_signal_cyclone vectors + 13 probes + 2 negatives)"
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$KIROCREW_SCRATCH/pdlang_ctlvec_cyclone" "${probes[@]}" "$@"
  rc=$?
  echo "cyclone wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "cyclone: a pdlang trace differs from the golden / hvcc NONE, or the negative row was not rejected (rc=$rc)"
  echo "cyclone: PASS (every row line-exact native + wasm; ARM links; the negative row rejected)"
}

cyclone () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  cyclone_run "$BIN" "$@"
  say "cyclone tier: PASS"
}

# ctlexpr (cycle 136, w1-ctlexpr, D4 step 1): hvcc's tests/test_control_expr.py vectors, GATED, a leg of `full` (after
# cyclone). harness/control_vectors.py --suite control_expr runs the 40 supported vectors (CONTROL_EXPR_SUPPORTED; the
# 8 left out, CONTROL_EXPR_LEFT_OUT, are named in harness/evidence/ctlexpr-cycle136/RESULTS.md) through pdlang's own expr
# parser and its fold of hvcc's C semantics, with the same 7-column + ARM contract as ctlvec-pdlang, plus w1-ctlexpr's
# p136a-d probes and the negative n136 (Pd's outlet order, which hvcc mode must not give). 45 rows.
# Cycle 138 (w1-qexpr, D4 step 3): + the 8 p138 probes of an `expr` on the run-time control queue (driven by `metro`,
# `del`, a bus; every inlet kind, a multi-expression box, `if` / `&&` / `||`, C typing, an outlet fed back into a cold
# inlet between the split objects). 53 rows. Cycle 143 (w1-exprnan, C1's NaN rule): the 7 NaN vectors join the supported
# vectors (47 supported, 1 left out): 60 rows.
CTLEXPR_LISTS=("$HARNESS/evidence/ctlexpr-cycle136/ctlvec-probes.txt" "$HARNESS/evidence/qexpr-cycle138/ctlvec-probes.txt")
ctlexpr_run () {
  local bin="$1" t0 rc f probes=()
  shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"   # the probe lists hold repo-relative paths
  for f in "${CTLEXPR_LISTS[@]}"; do
    [ -f "$f" ] || fail "ctlexpr: probe list $f missing"
    # shellcheck disable=SC2207
    probes+=($(cat "$f"))
  done
  say "ctlexpr: harness/control_vectors.py --suite control_expr --pdlang (47 hvcc test_control_expr vectors + 12 probes + 1 negative)"
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$KIROCREW_SCRATCH/pdlang_ctlvec_ctlexpr" "${probes[@]}" "$@"
  rc=$?
  echo "ctlexpr wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "ctlexpr: a pdlang trace differs from the golden / hvcc NONE, or the negative row was not rejected (rc=$rc)"
  echo "ctlexpr: PASS (every row line-exact native + wasm; ARM links; the negative row rejected)"
}

ctlexpr () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  ctlexpr_run "$BIN" "$@"
  say "ctlexpr tier: PASS"
}

# sigexpr (cycle 137, w2-sigexpr, D4 step 2): hvcc's tests/test_signal_expr.py vectors, GATED, a leg of `full` (after
# ctlexpr). harness/control_vectors.py --suite signal_expr runs the 43 supported vectors (SIGNAL_EXPR_SUPPORTED; the 7
# left out, SIGNAL_EXPR_LEFT_OUT, are named in harness/evidence/sigexpr-cycle137/RESULTS.md) through pdlang's own expr
# parser and its per-sample lowering of hvcc's expr~ (src/lower/sigexpr.rs), with the same 7-column + ARM contract as
# ctlexpr, plus w2-sigexpr's p137 probes and the negative p137_neg_reversed (control expr's reversed outlet order,
# which expr~ must not give). 48 rows. Cycle 138 (w1-qexpr, D4 step 3): test_isnan joins the supported vectors (its
# `expr log(-1)` fired from a `del` is lowered on the run-time control queue): 44 supported, 6 left out, 49 rows.
# Cycle 143 (w1-exprnan, C1's NaN rule): the 4 oracle-blocked NaN vectors join them: 48 supported, 2 left out, 53 rows.
SIGEXPR_LISTS=("$HARNESS/evidence/sigexpr-cycle137/sigvec-probes.txt")
sigexpr_run () {
  local bin="$1" t0 rc f probes=()
  shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"   # the probe lists hold repo-relative paths
  for f in "${SIGEXPR_LISTS[@]}"; do
    [ -f "$f" ] || fail "sigexpr: probe list $f missing"
    # shellcheck disable=SC2207
    probes+=($(cat "$f"))
  done
  say "sigexpr: harness/control_vectors.py --suite signal_expr --pdlang (48 hvcc test_signal_expr vectors + 4 probes + 1 negative)"
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$KIROCREW_SCRATCH/pdlang_ctlvec_sigexpr" "${probes[@]}" "$@"
  rc=$?
  echo "sigexpr wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sigexpr: a pdlang trace differs from the golden / hvcc NONE, or the negative row was not rejected (rc=$rc)"
  echo "sigexpr: PASS (every row line-exact native + wasm; ARM links; the negative row rejected)"
}

sigexpr () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  sigexpr_run "$BIN" "$@"
  say "sigexpr tier: PASS"
}

# expr_audio_check (cycle 145, w2-exprlegaudio, G5 judge 144): a row's audio vs libpd, as plibpd.py prints it (its dB
# column: the worst channel's snr, `-` when silent on both sides), against the leg's audio list
# harness/baselines/<leg>-audio-<mode>.txt, one `<row> silent|inf|<dB> [cause]` line per row (`#` comments). `silent`
# and `inf` rows must stay so; a `<dB>` row fails below 90 dB if it was >= 90, else below <dB> - 0.1 (plibpd's TOL_DB).
# A row plibpd ran without a trace (error / refused: its trace column `-`) keeps the trace list's handling and is
# skipped here; an unlisted or missing row fails. Prints the counts, then exit 1 on a failure.
# $1 = leg, $2 = mode, $3 = plibpd log, $4 = rows file (a row is named by its .pd's folder), $5 = audio list.
expr_audio_check () {
  local r
  : > "$3.names"
  while read -r r; do basename "$(dirname "$r")" >> "$3.names"; done < "$4"
  awk -v leg="$1" -v mode="$2" -v list="$5" -v names="$3.names" '
    BEGIN {
      while ((getline l < list) > 0) { sub(/#.*/, "", l); if (split(l, f, " ") >= 2) held[f[1]] = f[2] }
      while ((getline l < names) > 0) { order[++m] = l; want[l] = 1 }
    }
    ($1 in want) && NF >= 4 && !($1 in seen) { seen[$1] = 1; db[$1] = $2; st[$1] = $3; tr[$1] = $4 }
    END {
      bad = 0; ninf = 0; nsil = 0; nlow = 0; nerr = 0
      for (i = 1; i <= m; i++) {
        r = order[i]
        if (!(r in seen)) { print leg " audio (" mode "): MISSING " r; bad++; continue }
        if (!(r in held)) { print leg " audio (" mode "): UNLISTED " r " " db[r] " " st[r]; bad++; continue }
        if (tr[r] == "-") { nerr++; continue }
        h = held[r]; c = (db[r] == "-" && st[r] == "silent") ? "silent" : db[r]
        if (c == "inf") ninf++; else if (c == "silent") nsil++; else nlow++
        if (h == "silent" || h == "inf") { ok = (c == h) }
        else if (c == "silent" || c !~ /^-?[0-9.]+$|^inf$/) { ok = 0 }
        else if (c == "inf") { ok = 1 }
        else { ok = (h + 0 >= 90) ? (c + 0 >= 90) : (c + 0 >= h - 0.1) }
        if (!ok) { print leg " audio (" mode "): FELL " r ": held " h ", now " c; bad++ }
        else if (h != "silent" && h != "inf" && (c == "inf" || c + 0 > h + 0.1)) print leg " audio (" mode "): improved " r ": held " h ", now " c
      }
      print leg " (" mode "): rows inf dB (audio) vs libpd: " ninf " of " m
      print leg " (" mode "): rows silent on both sides (audio): " nsil " of " m
      print leg " (" mode "): rows audible below inf dB (audio), each held at its listed dB: " nlow " of " m
      print leg " (" mode "): rows in error / refused (the trace list handles them): " nerr " of " m
      exit (bad > 0)
    }' "$3"
}

# ctlexpr-pd (cycle 139, w1-pdctlexpr, D4 step 4a): control `expr` in libpd / pdlang mode vs vanilla Pd, GATED, a leg
# of `full` (after sigexpr). hvcc's 47 tests/pd/control_expr patches (48 test methods, 47 run) and the p139 probes
# (harness/evidence/pdctlexpr-cycle139/probes) through harness/plibpd.py's print-trace compare (libpd 0.56-5 vs
# render-emit-ctx -fcompat=<mode>), each patch in a folder of its own; FAILS when a row listed line-exact in
# harness/baselines/ctlexpr-pd-<mode>.txt differs, a row errors, or a row is unlisted / missing (plibpd --trace-list).
# Cycle 143 (w2-exprpddb, D116): a row listed `value` must be >= 90 dB by plibpd's by-value trace compare (Pd's console
# posts reported, not compared); this leg, sigexpr-pd and fexpr-pd print a line-exact and a '>= 90 dB by value' count.
# Cycle 145 (w2-exprlegaudio): FAILS when a row's audio vs libpd is not what harness/baselines/ctlexpr-pd-audio-<mode>.txt
# holds (expr_audio_check); control expr has no signal output, so every row is held silent on both sides.
CTLEXPR_PD_PROBES="$HARNESS/evidence/pdctlexpr-cycle139/probes"
ctlexpr_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows f s n nx nv
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  local src="${HVCC_CONTROL%/control}/control_expr"
  for mode in libpd pdlang; do
    w="$KIROCREW_SCRATCH/pdlang_ctlexpr_pd/$mode"
    mkdir -p "$w/rows"
    rows="$w/rows.txt"
    : > "$rows"
    n=0
    for f in "$src"/*.pd; do
      s=$(basename "$f" .pd)
      mkdir -p "$w/rows/$s"
      cp "$f" "$w/rows/$s/$s.pd"
      echo "$w/rows/$s/$s.pd" >> "$rows"
      n=$((n + 1))
    done
    [ "$n" -eq 47 ] || fail "ctlexpr-pd: $n patches in $src, want hvcc's 47"
    for f in "$CTLEXPR_PD_PROBES"/*/*.pd; do echo "$f" >> "$rows"; done
    say "ctlexpr-pd ($mode): harness/plibpd.py --trace-list harness/baselines/ctlexpr-pd-$mode.txt (47 hvcc control_expr patches + p139 probes)"
    python3 "$HARNESS/plibpd.py" --mode "$mode" --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 \
      --trace-list "$HARNESS/baselines/ctlexpr-pd-$mode.txt" > "$w/plibpd.log" 2>&1
    rc=$?
    grep -E "^plibpd (\(|trace list)" "$w/plibpd.log"
    nx=$(grep -cE "^test-[^ ]+ +.* same " "$w/plibpd.log")
    nv=$(grep -cE "^test-[^ ]+ +.*( same |value=[^ ]*>=90)" "$w/plibpd.log")
    echo "ctlexpr-pd ($mode): hvcc control_expr vectors line-exact vs libpd: $nx of 48 (47 run)"
    echo "ctlexpr-pd ($mode): hvcc control_expr vectors >= 90 dB by value vs libpd: $nv of 48 (47 run)"
    [ $rc -eq 0 ] || { grep -E "^plibpd trace list .*(UNLISTED|ERROR|REFUSED|TRACE|VALUE|MISSING)" "$w/plibpd.log"; \
      fail "ctlexpr-pd ($mode): a listed line-exact trace differs, a listed value row is below 90 dB by value, a row errors or is unlisted (rc=$rc, $w/plibpd.log)"; }
    # Cycle 145 (w2-exprlegaudio): each row's audio vs libpd as held in harness/baselines/ctlexpr-pd-audio-<mode>.txt.
    expr_audio_check ctlexpr-pd "$mode" "$w/plibpd.log" "$rows" "${CTLEXPR_PD_AUDIO:-$HARNESS/baselines/ctlexpr-pd-audio-$mode.txt}" \
      || fail "ctlexpr-pd ($mode): a row's audio vs libpd is not what harness/baselines/ctlexpr-pd-audio-$mode.txt holds, or a row is unlisted / missing there ($w/plibpd.log)"
  done
  echo "ctlexpr-pd wall time: $(( $(date +%s) - t0 )) s"
  echo "ctlexpr-pd: PASS (every listed line-exact row line-exact and every listed value row >= 90 dB by value vs libpd in libpd and pdlang mode, no row in error, every row's audio vs libpd as harness/baselines/ctlexpr-pd-audio-<mode>.txt holds it)"
}

ctlexpr_pd () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  ctlexpr_pd_run "$BIN"
  say "ctlexpr-pd tier: PASS"
}

# sigexpr-pd (cycle 141, w1-pdsigexpr, D4 step 4b): `expr~` in libpd / pdlang mode vs vanilla Pd, GATED, a leg of
# `full` (after ctlexpr-pd). hvcc's tests/pd/signal_expr patches (52 .pd files: 50 test patches + the abstractions
# t_delays.pd / t_delays_long.pd, copied beside each patch; test-var-types.pd is left out: hvcc's test skips it and its
# hvcc receiver probe crashes, so plibpd cannot drive it) and the p141 probes (harness/evidence/pdsigexpr-cycle141/
# probes) through harness/plibpd.py's print-trace compare, each patch in a folder of its own; FAILS when a row listed
# line-exact in harness/baselines/sigexpr-pd-<mode>.txt differs, a row errors, or a row is unlisted / missing.
# test_signal_expr.py has 50 test methods (test_complex_expr2 commented out, test_var_types skipped: 48 run); the
# count below is of those 48 patches (test-add.pd, which no method reads, is a row but not counted).
# Cycle 145 (w2-exprlegaudio, G5 judge 144): no row has a dac~ (each prints snapshot~ samples), so every row was silent
# on both sides and the audio compare proved nothing; each row's copy now gets an audio tap (harness/evidence/
# exprleg-cycle145/tap.py: a dac~ on every top-level expr~ outlet, which changes no trace) and the leg FAILS when a
# row's audio vs libpd is not what harness/baselines/sigexpr-pd-audio-<mode>.txt holds (expr_audio_check).
SIGEXPR_PD_PROBES="$HARNESS/evidence/pdsigexpr-cycle141/probes"
EXPRLEG_TAP="$HARNESS/evidence/exprleg-cycle145/tap.py"
sigexpr_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows f s n nx nv
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  local src="${HVCC_CONTROL%/control}/signal_expr"
  n=$(ls "$src"/*.pd | wc -l)
  [ "$n" -eq 52 ] || fail "sigexpr-pd: $n .pd files in $src, want hvcc's 52"
  for mode in libpd pdlang; do
    w="$KIROCREW_SCRATCH/pdlang_sigexpr_pd/$mode"
    mkdir -p "$w/rows"
    rows="$w/rows.txt"
    : > "$rows"
    n=0
    for f in "$src"/test-*.pd; do
      s=$(basename "$f" .pd)
      [ "$s" = "test-var-types" ] && continue
      mkdir -p "$w/rows/$s"
      cp "$f" "$w/rows/$s/$s.pd"
      cp "$src/t_delays.pd" "$src/t_delays_long.pd" "$w/rows/$s/"
      python3 "$EXPRLEG_TAP" "$w/rows/$s/$s.pd" "$w/rows/$s/$s.pd" > /dev/null || fail "sigexpr-pd: no expr~ to tap in $s"
      echo "$w/rows/$s/$s.pd" >> "$rows"
      n=$((n + 1))
    done
    [ "$n" -eq 49 ] || fail "sigexpr-pd: $n test patches in $src (test-var-types left out), want 49"
    for f in "$SIGEXPR_PD_PROBES"/*/*.pd; do
      s=$(basename "$f" .pd)
      mkdir -p "$w/rows/$s"
      python3 "$EXPRLEG_TAP" "$f" "$w/rows/$s/$s.pd" > /dev/null || fail "sigexpr-pd: no expr~ to tap in $s"
      echo "$w/rows/$s/$s.pd" >> "$rows"
    done
    say "sigexpr-pd ($mode): harness/plibpd.py --trace-list harness/baselines/sigexpr-pd-$mode.txt (49 hvcc signal_expr patches + p141 probes)"
    python3 "$HARNESS/plibpd.py" --mode "$mode" --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 \
      --trace-list "$HARNESS/baselines/sigexpr-pd-$mode.txt" > "$w/plibpd.log" 2>&1
    rc=$?
    grep -E "^plibpd (\(|trace list)" "$w/plibpd.log"
    nx=$(grep -E "^test-[^ ]+ +.* same " "$w/plibpd.log" | grep -cvE "^test-add +")
    nv=$(grep -E "^test-[^ ]+ +.*( same |value=[^ ]*>=90)" "$w/plibpd.log" | grep -cvE "^test-add +")
    echo "sigexpr-pd ($mode): hvcc signal_expr vectors line-exact vs libpd: $nx of 50 (48 run)"
    echo "sigexpr-pd ($mode): hvcc signal_expr vectors >= 90 dB by value vs libpd: $nv of 50 (48 run)"
    [ $rc -eq 0 ] || { grep -E "^plibpd trace list .*(UNLISTED|ERROR|REFUSED|TRACE|VALUE|MISSING)" "$w/plibpd.log"; \
      fail "sigexpr-pd ($mode): a listed line-exact trace differs, a listed value row is below 90 dB by value, a row errors or is unlisted (rc=$rc, $w/plibpd.log)"; }
    # Cycle 145 (w2-exprlegaudio): each row's tapped audio vs libpd as held in harness/baselines/sigexpr-pd-audio-<mode>.txt.
    expr_audio_check sigexpr-pd "$mode" "$w/plibpd.log" "$rows" "${SIGEXPR_PD_AUDIO:-$HARNESS/baselines/sigexpr-pd-audio-$mode.txt}" \
      || fail "sigexpr-pd ($mode): a row's audio vs libpd is not what harness/baselines/sigexpr-pd-audio-$mode.txt holds, or a row is unlisted / missing there ($w/plibpd.log)"
  done
  echo "sigexpr-pd wall time: $(( $(date +%s) - t0 )) s"
  echo "sigexpr-pd: PASS (every listed line-exact row line-exact and every listed value row >= 90 dB by value vs libpd in libpd and pdlang mode, no row in error, every row's tapped audio vs libpd as harness/baselines/sigexpr-pd-audio-<mode>.txt holds it)"
}

sigexpr_pd () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  sigexpr_pd_run "$BIN"
  say "sigexpr-pd tier: PASS"
}

# fexpr-pd (cycle 142, w1-pdfexpr, D4 step 5): `fexpr~` in libpd / pdlang mode vs vanilla Pd, GATED, a leg of `full`
# (after sigexpr-pd). hvcc has no fexpr~, so the rows are the p142 probes (harness/evidence/pdfexpr-cycle142/
# probes, each in a folder of its own; no receiver, so plibpd runs no hvcc probe) and, since cycle 144, the accepted
# p143 / p144 probes ($FEXPR_PD_MORE) through harness/plibpd.py's
# print-trace and audio compare; FAILS when a row listed line-exact in harness/baselines/fexpr-pd-<mode>.txt differs,
# a row errors, or a row is unlisted / missing, or (cycle 144) a row's audio is not inf dB vs libpd.
FEXPR_PD_PROBES="$HARNESS/evidence/pdfexpr-cycle142/probes"
# Cycle 144 (w2-fexprhist): the cycle-143 probes Pd accepts (harness/evidence/fexprtype-cycle143/RESULTS.md) and the
# cycle-144 inlet-1-typed-by-`$y` probes (harness/evidence/fexprhist-cycle144/RESULTS.md) join the leg.
FEXPR_PD_MORE="fexprtype-cycle143/probes/p143b_xbare_y1 fexprtype-cycle143/probes/p143c_yalone
  fexprtype-cycle143/probes/p143d_x1_ybare fexprtype-cycle143/probes/p143f_two_ok fexprtype-cycle143/probes/p143g_y_xbare_x1
  fexprtype-cycle143/probes/p143h_y_x2 fexprtype-cycle143/probes/p143j_x1hist_ybare fexprtype-cycle143/probes/p143k_y1_x1
  fexprhist-cycle144/probes/p144a_xbare_ybare fexprhist-cycle144/probes/p144b_x1deep_ybare
  fexprhist-cycle144/probes/p144c_two_x1hist"
fexpr_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows f n nx nv na
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  for mode in libpd pdlang; do
    w="$KIROCREW_SCRATCH/pdlang_fexpr_pd/$mode"
    mkdir -p "$w"
    rows="$w/rows.txt"
    : > "$rows"
    n=0
    for f in "$FEXPR_PD_PROBES"/*/*.pd; do echo "$f" >> "$rows"; n=$((n + 1)); done
    [ "$n" -ge 7 ] || fail "fexpr-pd: $n p142 probes in $FEXPR_PD_PROBES, want at least 7"
    for f in $FEXPR_PD_MORE; do
      [ -f "$HARNESS/evidence/$f/${f##*/}.pd" ] || fail "fexpr-pd: no probe $HARNESS/evidence/$f/${f##*/}.pd"
      echo "$HARNESS/evidence/$f/${f##*/}.pd" >> "$rows"; n=$((n + 1))
    done
    say "fexpr-pd ($mode): harness/plibpd.py --trace-list harness/baselines/fexpr-pd-$mode.txt ($n p142-p144 probes)"
    python3 "$HARNESS/plibpd.py" --mode "$mode" --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 \
      --trace-list "$HARNESS/baselines/fexpr-pd-$mode.txt" > "$w/plibpd.log" 2>&1
    rc=$?
    grep -E "^p14[234]|^plibpd (\(|trace list)" "$w/plibpd.log"
    nx=$(grep -cE "^p14[234][^ ]* +.* same " "$w/plibpd.log")
    nv=$(grep -cE "^p14[234][^ ]* +.*( same |value=[^ ]*>=90)" "$w/plibpd.log")
    echo "fexpr-pd ($mode): p142-p144 probes line-exact vs libpd: $nx of $n"
    echo "fexpr-pd ($mode): p142-p144 probes >= 90 dB by value vs libpd: $nv of $n"
    # Cycle 144: every row's audio inf dB vs libpd (a trace of 34 snapshots can miss a block-start difference).
    na=$(grep -cE "^p14[234][^ ]* +inf audible " "$w/plibpd.log")
    echo "fexpr-pd ($mode): p142-p144 probes inf dB (audio) vs libpd: $na of $n"
    [ "$na" -eq "$n" ] || { grep -E "^p14[234]" "$w/plibpd.log" | grep -vE "^p14[234][^ ]* +inf audible "; \
      fail "fexpr-pd ($mode): $((n - na)) row(s) not inf dB (audio) vs libpd ($w/plibpd.log)"; }
    [ $rc -eq 0 ] || { grep -E "^plibpd trace list .*(UNLISTED|ERROR|REFUSED|TRACE|VALUE|MISSING)" "$w/plibpd.log"; \
      fail "fexpr-pd ($mode): a listed line-exact trace differs, a listed value row is below 90 dB by value, a row errors or is unlisted (rc=$rc, $w/plibpd.log)"; }
  done
  echo "fexpr-pd wall time: $(( $(date +%s) - t0 )) s"
  echo "fexpr-pd: PASS (every listed line-exact row line-exact and every listed value row >= 90 dB by value vs libpd in libpd and pdlang mode, no row in error)"
}

fexpr_pd () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  fexpr_pd_run "$BIN"
  say "fexpr-pd tier: PASS"
}

# tabsig-pd (cycle 146, w2-tabsig, D5 step 2b): GATED, a leg of `full` after fexpr-pd. `tabread~` / `tabread4~` over a
# read-only table in libpd / pdlang mode vs libpd: every p146 probe (harness/evidence/tabsig-cycle146/probes, one folder
# per row; TABSIG_PD_PROBES overrides the dir) through harness/plibpd.py must be audible and inf dB vs libpd in both pd
# modes (both kernels are Pd's exactly; hvcc mode keeps its refusal and has no row here).
# Cycle 147 (w2-tabwrite): so must every p147 probe (harness/evidence/tabwrite-cycle147/probes; TABWRITE_PD_PROBES
# overrides the dir): a message-driven `tabwrite~` (loadbang, metro, host receive -> sel, onset, past the end, stop,
# an `#A` array, no reader) and its `tabread~` / `tabread4~` readers.
# Cycle 148 (w1-tabosc): so must every p148 probe (harness/evidence/tabosc-cycle148/probes, at least 6; TABOSC_PD_PROBES
# overrides the dir): `tabosc4~` at a float or swept frequency over read-only and tabwrite~-written tables.
# Cycle 149 (w1-tabplay): so must every p149 probe (harness/evidence/tabplay-cycle149/probes, at least 6;
# TABPLAY_PD_PROBES overrides the dir): `tabplay~` driven by bang / float / list / stop (loadbang, metro, host receive
# -> sel) over read-only and tabwrite~-written tables.
# Cycle 150 (w1-tabplaydone): so must every p150 probe (harness/evidence/tabplaydone-cycle150/probes, at least 6;
# TABPLAYDONE_PD_PROBES overrides the dir): `tabplay~`'s right (done) outlet into a print, a counter, a delay and its
# own inlet (a loop), `stop` and an onset past the end (no bang), and judge 148's delread~-order probes with table
# readers as delwrite~ sources; each p150 row's print trace must also be line-exact vs libpd.
# Cycle 151 (w1-taboscphase): so must every p151 probe (harness/evidence/taboscphase-cycle151/probes, at least 6;
# TABOSCPHASE_PD_PROBES overrides the dir): `tabosc4~`'s phase inlet (Pd's tabosc4_tilde_ft1) from loadbang, a metro
# hard sync, a host receive, out-of-range phases, two in one tick, a tabplay~ done outlet, a written table and a list;
# each p151 row's print trace must also be line-exact vs libpd.
# Cycle 152 (w1-taboscwritten): so must every p152 probe (harness/evidence/taboscwritten-cycle152/probes, at least 6;
# TABOSCWRITTEN_PD_PROBES overrides the dir): a float `tabosc4~` frequency (loadbang, metro, host receive, `line`, with
# the phase inlet, beside a `tabread4~`) over a readers-first `tabwrite~`-written table; each trace line-exact too.
# Cycle 153 (w1-taboscmark, B88): so must every p153 probe (harness/evidence/taboscmark-cycle153/probes, at least 4;
# TABOSCMARK_PD_PROBES overrides the dir): a user's own `sig~ 0` created last into a `tabosc4~` (over a written and a
# read-only table, beside an inserted one, in cycle 150's tabplay~ / threshold~ clock order); each trace line-exact too.
TABSIG_PD_PROBES="${TABSIG_PD_PROBES:-$HARNESS/evidence/tabsig-cycle146/probes}"
TABWRITE_PD_PROBES="${TABWRITE_PD_PROBES:-$HARNESS/evidence/tabwrite-cycle147/probes}"
TABOSC_PD_PROBES="${TABOSC_PD_PROBES:-$HARNESS/evidence/tabosc-cycle148/probes}"
TABPLAY_PD_PROBES="${TABPLAY_PD_PROBES:-$HARNESS/evidence/tabplay-cycle149/probes}"
TABPLAYDONE_PD_PROBES="${TABPLAYDONE_PD_PROBES:-$HARNESS/evidence/tabplaydone-cycle150/probes}"
TABOSCPHASE_PD_PROBES="${TABOSCPHASE_PD_PROBES:-$HARNESS/evidence/taboscphase-cycle151/probes}"
TABOSCWRITTEN_PD_PROBES="${TABOSCWRITTEN_PD_PROBES:-$HARNESS/evidence/taboscwritten-cycle152/probes}"
TABOSCMARK_PD_PROBES="${TABOSCMARK_PD_PROBES:-$HARNESS/evidence/taboscmark-cycle153/probes}"
tabsig_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows f n n6 n7 n8 n9 n10 n11 n12 n13 na nt nt11 nt12 nt13
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  for mode in libpd pdlang; do
    w="$KIROCREW_SCRATCH/pdlang_tabsig_pd/$mode"
    mkdir -p "$w"
    rows="$w/rows.txt"
    : > "$rows"
    n6=0
    for f in "$TABSIG_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n6=$((n6 + 1)); }; done
    [ "$n6" -ge 8 ] || fail "tabsig-pd: $n6 probes in $TABSIG_PD_PROBES, want at least 8"
    n7=0
    for f in "$TABWRITE_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n7=$((n7 + 1)); }; done
    [ "$n7" -ge 8 ] || fail "tabsig-pd: $n7 probes in $TABWRITE_PD_PROBES, want at least 8"
    n8=0
    for f in "$TABOSC_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n8=$((n8 + 1)); }; done
    [ "$n8" -ge 6 ] || fail "tabsig-pd: $n8 probes in $TABOSC_PD_PROBES, want at least 6"
    n9=0
    for f in "$TABPLAY_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n9=$((n9 + 1)); }; done
    [ "$n9" -ge 6 ] || fail "tabsig-pd: $n9 probes in $TABPLAY_PD_PROBES, want at least 6"
    n10=0
    for f in "$TABPLAYDONE_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n10=$((n10 + 1)); }; done
    [ "$n10" -ge 6 ] || fail "tabsig-pd: $n10 probes in $TABPLAYDONE_PD_PROBES, want at least 6"
    n11=0
    for f in "$TABOSCPHASE_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n11=$((n11 + 1)); }; done
    [ "$n11" -ge 6 ] || fail "tabsig-pd: $n11 probes in $TABOSCPHASE_PD_PROBES, want at least 6"
    n12=0
    for f in "$TABOSCWRITTEN_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n12=$((n12 + 1)); }; done
    [ "$n12" -ge 6 ] || fail "tabsig-pd: $n12 probes in $TABOSCWRITTEN_PD_PROBES, want at least 6"
    n13=0
    for f in "$TABOSCMARK_PD_PROBES"/*/*.pd; do [ -f "$f" ] && { echo "$f" >> "$rows"; n13=$((n13 + 1)); }; done
    [ "$n13" -ge 4 ] || fail "tabsig-pd: $n13 probes in $TABOSCMARK_PD_PROBES, want at least 4"
    n=$((n6 + n7 + n8 + n9 + n10 + n11 + n12 + n13))
    say "tabsig-pd ($mode): harness/plibpd.py ($n6 p146 + $n7 p147 + $n8 p148 + $n9 p149 + $n10 p150 + $n11 p151 + $n12 p152 + $n13 p153 probes, each inf dB vs libpd)"
    python3 "$HARNESS/plibpd.py" --mode "$mode" --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 \
      > "$w/plibpd.log" 2>&1
    rc=$?
    grep -E "^p14[6789]|^p15[0123]|^plibpd \(" "$w/plibpd.log"
    na=$(grep -cE "^(p14[6789]|p15[0123])[^ ]* +inf audible " "$w/plibpd.log")
    nt=$(grep -cE "^p150[^ ]* +inf audible +([0-9]+)/[0-9]+ same " "$w/plibpd.log")
    nt11=$(grep -cE "^p151[^ ]* +inf audible +([0-9]+)/[0-9]+ same " "$w/plibpd.log")
    nt12=$(grep -cE "^p152[^ ]* +inf audible +([0-9]+)/[0-9]+ same " "$w/plibpd.log")
    nt13=$(grep -cE "^p153[^ ]* +inf audible +([0-9]+)/[0-9]+ same " "$w/plibpd.log")
    echo "tabsig-pd ($mode): p146 / p147 / p148 / p149 / p150 / p151 / p152 / p153 probes audible and inf dB vs libpd: $na of $n"
    echo "tabsig-pd ($mode): p150 probes with a line-exact trace vs libpd: $nt of $n10"
    echo "tabsig-pd ($mode): p151 probes with a line-exact trace vs libpd: $nt11 of $n11"
    echo "tabsig-pd ($mode): p152 probes with a line-exact trace vs libpd: $nt12 of $n12"
    echo "tabsig-pd ($mode): p153 probes with a line-exact trace vs libpd: $nt13 of $n13"
    [ $rc -eq 0 ] || fail "tabsig-pd ($mode): plibpd.py failed (rc=$rc, $w/plibpd.log)"
    [ "$na" -eq "$n" ] || { grep -E "^(p14[6789]|p15[0123])" "$w/plibpd.log" | grep -vE "^(p14[6789]|p15[0123])[^ ]* +inf audible "; \
      fail "tabsig-pd ($mode): $((n - na)) probe(s) not audible at inf dB vs libpd ($w/plibpd.log)"; }
    [ "$nt" -eq "$n10" ] || fail "tabsig-pd ($mode): $((n10 - nt)) p150 probe(s) without a line-exact trace ($w/plibpd.log)"
    [ "$nt11" -eq "$n11" ] || fail "tabsig-pd ($mode): $((n11 - nt11)) p151 probe(s) without a line-exact trace ($w/plibpd.log)"
    [ "$nt12" -eq "$n12" ] || fail "tabsig-pd ($mode): $((n12 - nt12)) p152 probe(s) without a line-exact trace ($w/plibpd.log)"
    [ "$nt13" -eq "$n13" ] || fail "tabsig-pd ($mode): $((n13 - nt13)) p153 probe(s) without a line-exact trace ($w/plibpd.log)"
  done
  echo "tabsig-pd wall time: $(( $(date +%s) - t0 )) s"
  echo "tabsig-pd: PASS (every p146 tabread~ / tabread4~, p147 tabwrite~, p148 tabosc4~, p149 tabplay~, p150 tabplay~ done-outlet / delread~-order, p151 tabosc4~ phase-inlet, p152 tabosc4~ float-over-written-table and p153 tabosc4~ user-sig~-0 probe audible and inf dB vs libpd in libpd and pdlang mode, p150, p151, p152 and p153 traces line-exact)"
}

tabsig_pd () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  tabsig_pd_run "$BIN"
  say "tabsig-pd tier: PASS"
}

# tabsig-hv (cycle 164, w1-hvtabread, D7 step 3): GATED, a leg of `full` after tabsig-pd. hvcc-mode `tabread~` /
# `tabread4~` (hvcc's libs/pd graphs over a table nothing writes) vs mainline hvcc's C: harness/sweep.py (which passes
# -fcompat=hvcc itself) over harness/rows-tabsig-hv.txt (the p164 probes, harness/evidence/hvtabread-cycle164/probes;
# TABSIG_HV_ROWS overrides the file), native and wasm, N=1 / emcc N=1. Fails when sweep fails, when fewer than 33 rows
# ran, or when any row's natM / natC / wasmM / wasmC score is below 90 dB (every row is inf dB, cycle 164).
# Cycle 165 (w1-hvtabwrite, D7 step 3): plus hvcc-mode `tabwrite~` and the readers over the table it writes (the p165
# probes, harness/evidence/hvtabwrite-cycle165/probes, p165k at 44.1 kHz too) and cycle 101's six tabwrite~ shape
# probes (expected errors until now, harness/forms/sweep-rows-tabw101.txt): 33 rows, the floor (was 10).
TABSIG_HV_ROWS="${TABSIG_HV_ROWS:-$HARNESS/rows-tabsig-hv.txt}"
tabsig_hv_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc w
  t0=$(date +%s)
  w="$KIROCREW_SCRATCH/pdlang_tabsig_hv"
  say "tabsig-hv: harness/sweep.py --corpus $TABSIG_HV_ROWS (hvcc mode vs hvcc, native + wasm)"
  python3 "$HARNESS/sweep.py" --bin "$bin" --corpus "$TABSIG_HV_ROWS" --n 1 --emcc-n 1 --jobs 4 --out "$w"
  rc=$?
  [ $rc -eq 0 ] || fail "tabsig-hv: sweep.py rc=$rc (failing rows listed above)"
  python3 -c '
import json, sys
rows = json.load(open(sys.argv[1]))
bad = []
for r in rows:
    for k in ("natM", "natC", "wasmM", "wasmC"):
        v = r.get(k)
        try:
            ok = float(v) >= 90.0
        except (TypeError, ValueError):
            ok = False
        if not ok:
            bad.append("%s %s=%s" % (r.get("anchor"), k, v))
print("tabsig-hv: %d rows, %d scores below 90 dB" % (len(rows), len(bad)))
for b in bad:
    print("  below 90 dB: " + b)
sys.exit(0 if len(rows) >= 33 and not bad else 1)
' "$w/rows.json" || fail "tabsig-hv: fewer than 33 rows or a score below 90 dB ($w/rows.json)"
  echo "tabsig-hv wall time: $(( $(date +%s) - t0 )) s"
}

tabsig_hv () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  tabsig_hv_run "$BIN"
  say "tabsig-hv tier: PASS"
}

# vanobj-pd (cycle 154, w1-value, D5 / B-OP10 step 1): GATED, a leg of `full` after tabsig-pd. Vanilla Pd objects in
# libpd / pdlang mode vs libpd: every probe of each probe dir (one folder per row, its main file <row>/<row>.pd; a
# folder may hold the row's abstractions; VANOBJ_PD_PROBES, a space-separated list of dirs, overrides them) through
# harness/plibpd.py must be audible, inf dB vs libpd and line-exact in its print trace in both pd modes, with at least
# 8 rows per prefix. p154 (harness/evidence/value-cycle154/probes) = `value` / `v`: loadbang, metro and host-receive
# chains into `value`, two boxes of one name across sub-patches and abstractions, `$0-` names per instance, `v`, a bang
# before any set (0), a float from `[s]` and a `;` part in Pd's bind order, lists. p155 (cycle 155, w1-switch, B-OP10
# step 2; harness/evidence/switch-cycle155/probes) = `switch~` without reblocking: off at load, on from a loadbang,
# on / off from a metro, a host `[r]` and a sub-patch control `inlet`, a bang while off, two instances of one
# abstraction switched differently, two outlet~s of one canvas and the root canvas. p157 (cycle 157, w1-arrayread,
# B-OP10 step 3; harness/evidence/array-cycle157/probes) = the reading `array` subcommands (`define`, `size`, `sum`,
# `get`, `max`, `min`) over an `#X array` with saved contents, a `table` and an `array define`: loadbang, metro and
# host `[r]` chains, onset / count in and out of range, a 64-point table's vectorised double sum, a control sub-patch.
# p158 (cycle 158, w1-mtab, B88; harness/evidence/mtab-cycle158/probes) = tables written at run time: control
# `tabwrite` from a metro counter and a host `[r Channel-A]`, `array set` with an onset and a list cut at the end, read
# by a control `tabread` and `array size`; Pd's index clamps (negative, past the end, a fraction, +-1e10; NaN only in the unit tests); an `#X
# array` with `#A` contents, a `table` without a size, a writer in a control sub-patch; a read-only `tabread` out of
# range from a loadbang and from a host `[r]`. p159 (cycle 159, w1-mtabrange, B88; harness/evidence/mtabrange-cycle159/
# probes) = `array sum` / `get` / `max` / `min` over a table written at run time: after metro `tabwrite`s and `array
# set`, a run-time onset (negative, past the end, a host `[r]`) and count, a range cut at the end, max / min ties (the
# first index), an `#X array` with `#A` contents, libpd's vector sum order, a 1024-point table. p160 (cycle 160,
# w1-mtabsig, B88; harness/evidence/mtabsig-cycle160/probes) = `tabread~` / `tabread4~` (no onset and a signal
# onset) over a table a control `tabwrite` / `array set` writes at run time: metro and delayed `tabwrite`s with a
# `phasor~` index, `array set` of a list with an onset, an `#X array` with `#A` contents, a `table`, an `array define`,
# indices below 0 and past the end, a 1024-point table, a control `tabread` beside the signal reader, a host `[r]`.
# p161 (cycle 161, w1-mtabosc, B88; harness/evidence/mtabosc-cycle161/probes) = `tabosc4~` (a float and a signal
# frequency, phase-inlet messages) and `tabplay~` (bang, a float start, a (start, length) list, its done outlet
# re-starting it) over a table a control `tabwrite` / `array set` writes at run time: 2^k + 3-point `table`s, an `#X
# array` with `#A` contents, `array set` of a list with an onset, a write in the same tick as a start, a host `[r]`.
# p162 (cycle 162, w1-ctltr4, B88; harness/evidence/ctltr4-cycle162/probes) = the control `tabread4` over a read-only
# table (`#X array` contents) and over one a control `tabwrite` / `array set` writes at run time (an `#X array`, a
# `table`): constant and metro-driven indices below 1, at 1, fractional inside, at and past n - 2, negative, +-1e10,
# +-inf, tables under 4 points, a host `[r]`, two readers of one table, a list and a `set` of its own table.
# p163 (cycle 163, w1-arrq, D5; harness/evidence/arrq-cycle163/probes) = `array quantile` (f below 0, at 0, inside, at
# 1 and above, negative and all-zero points, onset / count arguments and inlets, a table a control `tabwrite` writes)
# and `array random` (a `seed` message, two boxes beside a `random`, a float into the left inlet and a count inlet over
# a table `array set` writes, a host bang), over read-only and run-time-written tables.
# p166 (cycle 166, w1-arrsize, D5; harness/evidence/arrsize-cycle166/probes) = a constant float into `array size`
# resizing its table: a grow (the old points kept, the new ones 0), a shrink then a grow (the dropped points back as
# 0), a size below 1, fractions, the same size twice, `array size` bangs, `tabread` / `tabread4` / `array sum` /
# `get` / `max` / `min` past the old end and `tabwrite` / `array set` cut at the length, an `#X array`, a `table` and an
# `array define`, resizes from a loadbang, a metro (`sel` into message boxes) and host `[r pin]` / `[r pinb]`.
# p167 (cycle 167, w1-tabset, D5; harness/evidence/tabset-cycle167/probes) = a constant `set NAME` from a message box
# re-targeting a control `tabread` / `tabread4` / `tabwrite` between tables of different lengths and back (the index
# clamp of each), a re-targeted `tabwrite`'s writes read back by `tabread`, `array sum` / `get` / `max`, three
# candidate tables (`#X array`, `table`, `array define`) and a `set NAME, F` box, the `set` from a loadbang, a metro
# and host `[r pin]` / `[r pinb]`.
# p169 (cycle 169, w1-sigset, D5; harness/evidence/sigset-cycle169/probes) = a constant `set NAME` from a message box
# re-targeting a signal `tabread~` / `tabread4~` between tables of different lengths and back (the index clamp of
# each; a table of fewer than 4 points for `tabread4~`), from a loadbang, a metro and host `[r pin]` / `[r pinb]`,
# over `#X array`s and a `table` a control `tabwrite` fills, two readers, a box of two `set`s, a `set` of its own table.
# hvcc mode keeps its refusals and has no row here.
# p170 (cycle 170, w1-tabwset, D5; harness/evidence/tabwset-cycle170/probes) = a constant `set NAME` from a message box
# re-targeting a signal `tabwrite~` between tables of different lengths and back (the write length follows the
# re-targeted table), from a loadbang, a metro and host `[r pin]` / `[r pinb]`, with a `tabread~` of each table
# (ordered before the writer) reading what the re-targeted writer recorded. hvcc mode keeps its refusals and has no row.
VANOBJ_PD_PROBES="${VANOBJ_PD_PROBES:-$HARNESS/evidence/value-cycle154/probes $HARNESS/evidence/switch-cycle155/probes $HARNESS/evidence/array-cycle157/probes $HARNESS/evidence/mtab-cycle158/probes $HARNESS/evidence/mtabrange-cycle159/probes $HARNESS/evidence/mtabsig-cycle160/probes $HARNESS/evidence/mtabosc-cycle161/probes $HARNESS/evidence/ctltr4-cycle162/probes $HARNESS/evidence/arrq-cycle163/probes $HARNESS/evidence/arrsize-cycle166/probes $HARNESS/evidence/tabset-cycle167/probes $HARNESS/evidence/sigset-cycle169/probes $HARNESS/evidence/tabwset-cycle170/probes}"
vanobj_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows d f r n na nt p pn pa pt
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  for mode in libpd pdlang; do
    w="$KIROCREW_SCRATCH/pdlang_vanobj_pd/$mode"
    mkdir -p "$w"
    rows="$w/rows.txt"
    : > "$rows"
    n=0
    for d in $VANOBJ_PD_PROBES; do
      for f in "$d"/*/; do
        r=$(basename "$f")
        [ -f "$f$r.pd" ] && { echo "$f$r.pd" >> "$rows"; n=$((n + 1)); }
      done
    done
    for p in p154 p155 p157 p158 p159 p160 p161 p162 p163 p166 p167 p169 p170; do
      pn=$(grep -c "/$p[^/]*\.pd\$" "$rows")
      [ "$pn" -ge 8 ] || fail "vanobj-pd: $pn $p probes in $VANOBJ_PD_PROBES, want at least 8"
    done
    say "vanobj-pd ($mode): harness/plibpd.py ($n p154 / p155 / p157 / p158 / p159 / p160 / p161 / p162 / p163 / p166 / p167 / p169 / p170 probes, each inf dB vs libpd with a line-exact trace)"
    python3 "$HARNESS/plibpd.py" --mode "$mode" --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 \
      > "$w/plibpd.log" 2>&1
    rc=$?
    grep -E "^(p15[45789]|p16[0123679]|p170)|^plibpd \(" "$w/plibpd.log"
    na=$(grep -cE "^(p15[45789]|p16[0123679]|p170)[^ ]* +inf audible " "$w/plibpd.log")
    nt=$(grep -cE "^(p15[45789]|p16[0123679]|p170)[^ ]* +inf audible +([0-9]+)/\2 same " "$w/plibpd.log")
    for p in p154 p155 p157 p158 p159 p160 p161 p162 p163 p166 p167 p169 p170; do
      pn=$(grep -c "/$p[^/]*\.pd\$" "$rows")
      pa=$(grep -cE "^$p[^ ]* +inf audible " "$w/plibpd.log")
      pt=$(grep -cE "^$p[^ ]* +inf audible +([0-9]+)/\1 same " "$w/plibpd.log")
      echo "vanobj-pd ($mode): $p probes audible and inf dB vs libpd: $pa of $pn; with a line-exact trace: $pt of $pn"
    done
    echo "vanobj-pd ($mode): probes audible and inf dB vs libpd: $na of $n"
    echo "vanobj-pd ($mode): probes with a line-exact trace vs libpd: $nt of $n"
    [ $rc -eq 0 ] || fail "vanobj-pd ($mode): plibpd.py failed (rc=$rc, $w/plibpd.log)"
    [ "$na" -eq "$n" ] || { grep -E "^(p15[45789]|p16[0123679]|p170)" "$w/plibpd.log" | grep -vE "^(p15[45789]|p16[0123679]|p170)[^ ]* +inf audible "; \
      fail "vanobj-pd ($mode): $((n - na)) probe(s) not audible at inf dB vs libpd ($w/plibpd.log)"; }
    [ "$nt" -eq "$n" ] || fail "vanobj-pd ($mode): $((n - nt)) probe(s) without a line-exact trace ($w/plibpd.log)"
  done
  echo "vanobj-pd wall time: $(( $(date +%s) - t0 )) s"
  echo "vanobj-pd: PASS (every p154 value / v, p155 switch~, p157 array, p158 run-time table, p159 run-time table range, p160 signal reader over a run-time table, p161 tabosc4~ / tabplay~ over a run-time table, p162 control tabread4, p163 array quantile / array random, p166 array size resize p167 constant set re-target p169 signal-reader set re-target and p170 signal-writer (tabwrite~) set re-target probe audible, inf dB vs libpd and line-exact in its print trace in libpd and pdlang mode, at least 8 of each)"
}

vanobj_pd () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  vanobj_pd_run "$BIN"
  say "vanobj-pd tier: PASS"
}

# paramvec (cycle 58 judge, B60 step 3): host parameters, GATED, the LAST leg of `full` (after midivec).
# harness/param_vectors.py: `@hv_param` / `@hv_event` / `@raw` / `@owl` receives driven through
# pdlang_send_message and sends through pdlang_host_send, vs mainline hvcc (native gcc + emcc) driven by the same
# host sends (7 columns + ARM link) and the parameter descriptor (pdlang_param_info) vs hvcc's metadata
# (descN / descW / descD). Rows: w1-hvparam's p58a-f + negative n58 + the two OWL descriptor rows (HeavyTest,
# witch-template), and the cycle-58 judge's j42 / j43. 11 rows, ~13 s.
# Cycle 59 judge (B67): + w1-paramsig's audio rows (`--probe-audio`: aN / aW = snr_cluster vs hvcc native gcc /
# emcc, aG = spot golden) HeavyTest.pd (verbatim OWL patch, full run row), p59a-e, r58_01, its trace rows r57_03 /
# q46_r06, negative n59, and the cycle-59 judge's j44b / j45. 23 rows, ~25 s.
# Cycle 60 judge (B69): + w1-queueops's rows (run-time control into the signal graph WITHOUT a host parameter: j44,
# p60a, p60e audio; run-time binops / unops p60b-d, q46_r05; negative n60) and the cycle-60 judge's j46b / j47.
# 33 rows, ~36 s.
# Cycle 61 judge (B66): + w1-adc's `adc~` audio rows fed one shared f32 input (OwlProgram witch-template.pd and
# template.pd full run rows, p61a / p61c / p61d / p61e; audio negative n61) and the cycle-61 judge's j48b / j49.
# 42 rows, ~45 s.
# Cycle 62 judge (B72): + w1-sigsub's signal sub-patch rows and the cycle-62 judge's j50-j52 / jn50. 53 rows, ~52 s.
# Cycle 63 judge (B54/B70): + w1-fire1's rows (hvcc's speed patches test-01-fire / test-03-fire verbatim, p63a-d, n63,
# the 9 retired line~ / comma rows) and the cycle-63 judge's j54 / jn54. 71 rows, ~75 s.
# Cycle 64 judge (B70 env~ part): + w1-fire2's rows (hvcc's speed patches test-00-fire and test-10..15-obj-* verbatim,
# env~ / moses probes p64a-e, negative n64) and the cycle-64 judge's env~ probes j56-j58 / jn57 / jn58. 89 rows.
# Cycle 65 judge (B-OP5 step 1): + w1-fm1's rows (GOP / `$N`-class / sub-canvas-in-abstraction probes p65a-d, negative
# n65, retired ctl42_e12) and the cycle-65 judge's j59 / j60 / jn60. 98 rows.
# Cycle 66 judge (B-OP5 step 2, B74 (b)): + w1-fm2's delay-line-in-a-signal-sub-patch rows (p66a-f, retired r62_04,
# negative n66) and the cycle-66 judge's j61-j63 / jn62. 110 rows.
# Cycle 69 judge (B-OP5 step 5): + w1-fm5's vcf~ / vd~ rows (p69a-d, negative n69) and the cycle-69 judge's j69a /
# jn69. 143 rows.
# Cycle 70 judge (B-OP5 step 6): + w1-fm6's nested snapshot~ order / signal-fed phasor~ / vcf~ q rows (p70a-f, negative
# n70) and the cycle-70 judge's j70a / j70b / jn70. 153 rows.
# Cycle 71 judge (B-OP5 step 7): + w1-fm7's s~ / r~ in a signal sub-patch rows (p71f-h, negative n71b) and the
# cycle-71 judge's j71c. 158 rows.
# Cycle 72 judge (B-OP5 step 8): + w1-fm8's signal-into-delread~ rows (p72a-c, negative n72b). 162 rows.
# Cycle 79 (w1-fm15, E1 = A): + the 9 declared-range pending-proof probes that compile BY DEFAULT now (p76a-c, j76b,
# p77a, p77b, p78a, p78b, j78a; moved out of harness/corpus-errors.txt with their existing goldens). 172 rows.
PARAMVEC_LISTS=("$HARNESS/evidence/hvparam-cycle58/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle58/paramvec-rows.txt"
                "$HARNESS/evidence/paramsig-cycle59/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle59/paramvec-rows.txt"
                "$HARNESS/evidence/queueops-cycle60/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle60/paramvec-rows.txt"
                "$HARNESS/evidence/adc-cycle61/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle61/paramvec-rows.txt"
                "$HARNESS/evidence/sigsub-cycle62/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle62/paramvec-rows.txt"
                "$HARNESS/evidence/fire1-cycle63/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle63/paramvec-rows.txt"
                "$HARNESS/evidence/fire2-cycle64/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle64/paramvec-rows.txt"
                "$HARNESS/evidence/fm1-cycle65/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle65/paramvec-rows.txt"
                "$HARNESS/evidence/fm2-cycle66/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle66/paramvec-rows.txt"
                "$HARNESS/evidence/fm3-cycle67/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle67/paramvec-rows.txt"
                "$HARNESS/evidence/fm4-cycle68/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle68/paramvec-rows.txt"
                "$HARNESS/evidence/fm5-cycle69/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle69/paramvec-rows.txt"
                "$HARNESS/evidence/fm6-cycle70/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle70/paramvec-rows.txt"
                "$HARNESS/evidence/fm7-cycle71/paramvec-rows.txt" "$HARNESS/evidence/judge-probes-cycle71/paramvec-rows.txt"
                "$HARNESS/evidence/fm8-cycle72/paramvec-rows.txt" "$HARNESS/evidence/fm9-cycle73/paramvec-rows.txt"
                "$HARNESS/evidence/fm15-cycle79/paramvec-rows.txt")
paramvec_run () {
  local bin="$1" t0 rc f rows=()
  shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"   # the row lists hold repo-relative paths
  for f in "${PARAMVEC_LISTS[@]}"; do
    [ -f "$f" ] || fail "paramvec: row list $f missing"
    # shellcheck disable=SC2207
    rows+=($(cat "$f"))
  done
  say "paramvec: harness/param_vectors.py --pdlang (host parameters + run-time control + audio input + signal sub-patches + hvcc speed patches: 119 probes (91 with audio, incl. OwlProgram HeavyTest.pd, witch-template.pd, template.pd, hvcc test-00-fire / test-01-fire / test-03-fire / test-10..15-obj-*, 9 signal sub-patch rows, env~ probes, GOP / \$N-class abstraction probes, 10 delay-line-in-a-sub-patch rows, 12 tgl / phasor~ / snapshot~ queue rows, 9 lop~ / hip~ cutoff / osc~ phase / unfed tgl queue rows, 5 vcf~ / vd~ extra-arg rows, 4 s~ / r~ in a signal sub-patch rows, 9 declared-range pending-proof rows) + 23 negatives + 2 OWL descriptor rows)"
  python3 "$HARNESS/param_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$KIROCREW_SCRATCH/pdlang_paramvec" "${rows[@]}" "$@"
  rc=$?
  echo "paramvec wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "paramvec: a host-parameter trace or descriptor differs from the golden / hvcc, or the negative row was not rejected (rc=$rc)"
  echo "paramvec: PASS (every row line-exact native + wasm; audio rows inf / >= 90 dB vs hvcc native + emcc; descriptors = hvcc; ARM links; the negative rows rejected)"
}

paramvec () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  paramvec_run "$BIN" "$@"
  say "paramvec tier: PASS"
}

# ctlvec tier (cycle 38, task 38.2): the tests/pd/control vector oracle, hvcc side only.
# NON-GATING and NOT part of `full`: hvcc's own failures are findings, not CI failures.
ctlvec () {
  local t0 rc
  t0=$(date +%s)
  versions
  cd "$ROOT" || fail "no repo root"
  say "ctlvec: harness/test_control_vectors.py (runner self-test)"
  python3 "$HARNESS/test_control_vectors.py" || fail "harness/test_control_vectors.py failed"
  local args=("$@") a has_jobs=0
  for a in "$@"; do
    case "$a" in --jobs|--jobs=*) has_jobs=1 ;; esac
  done
  [ $has_jobs -eq 1 ] || args=(--jobs 4 "${args[@]}")
  say "ctlvec: harness/control_vectors.py ${args[*]}"
  python3 "$HARNESS/control_vectors.py" --scratch "$KIROCREW_SCRATCH/pdlang_ctlvec" "${args[@]}"
  rc=$?
  echo "ctlvec tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "ctlvec: control_vectors.py exit $rc (runner error, or a non-OK row under --strict)"
  say "ctlvec tier: PASS (runner complete; hvcc-side findings are listed in the table above, NOT gated)"
}

# fm tier (cycle 65, w1-fm1, BACKLOG B-OP5 step 1): REPORT-ONLY, NOT in `full`. harness/fm_report.py on the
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
  python3 "$HARNESS/fm_report.py" --pdlang "$BIN" --scratch "$KIROCREW_SCRATCH/pdlang_fm" "$@"
  rc=$?
  echo "fm wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "fm: runner error (rc=$rc)"
  say "fm tier: done (report-only)"
}

# fm gate leg (cycle 71, w1-fm7, BACKLOG B-OP5: a FascinationMachine patch that matches hvcc is gated and may not
# regress): in `full`, harness/fm_report.py on FascinationMachine III ONLY (it matches since cycle 70), with the
# same parameter events as its cycle-70 parity row (harness/evidence/fm6-cycle70/FascinationMachineIII.events.txt):
# hvcc native + emcc vs pdlang native + wasm (aN / aW inf or >= 90 dB, trace + descriptor MATCH, ARM links). FAILS
# unless III's line is `PARITY MATCH`. I, II, IV stay report-only (`ci/run.sh fm`). ~40 s (measured cycle 71).
# Cycle 72 judge: + FascinationMachine V (PARITY MATCH since cycle 72) with ITS events
# (harness/evidence/fm8-cycle72/FascinationMachineV.events.txt). fm_report.py takes one --events-dir, so each gated
# patch is a `<patch>:<events dir>` pair and runs in its own fm_report.py call (rc = the first failure).
# Cycle 73 judge: + FascinationMachine IV (PARITY MATCH since cycle 73) with ITS events
# (harness/evidence/fm9-cycle73/FascinationMachineIV.events.txt).
# Cycle 74 judge: + FascinationMachine I (PARITY MATCH since cycle 74, shared queue dispatch bodies) with ITS events
# (harness/evidence/fm10-cycle74/FascinationMachineI.events.txt).
# Cycle 79 (w1-fm15, E1 = A: declared host ranges are the default): + FascinationMachine II (compiles by default; its
# two `fmperc~` noise seeds mapped structurally by param_vectors.hvcc_seeds) with its IN-RANGE events
# (harness/evidence/fm12-cycle76/FascinationMachineII.events.txt). 5 of 5 gated.
FM_GATE_PATCHES=(FascinationMachineI.pd FascinationMachineII.pd FascinationMachineIII.pd FascinationMachineIV.pd
                 FascinationMachineV.pd)
FM_GATE_ROWS=("FascinationMachineI.pd:$HARNESS/evidence/fm10-cycle74" "FascinationMachineII.pd:$HARNESS/evidence/fm12-cycle76"
              "FascinationMachineIII.pd:$HARNESS/evidence/fm6-cycle70" "FascinationMachineIV.pd:$HARNESS/evidence/fm9-cycle73"
              "FascinationMachineV.pd:$HARNESS/evidence/fm8-cycle72")
fm_gate_run () {
  local bin="$1" t0 rc=0 r g ev
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "fm gate: harness/fm_report.py --gate ${FM_GATE_PATCHES[*]} (FascinationMachine patches that match hvcc; the rest report-only)"
  for r in "${FM_GATE_ROWS[@]}"; do
    g="${r%%:*}"; ev="${r#*:}"
    python3 "$HARNESS/fm_report.py" --pdlang "$bin" --scratch "$KIROCREW_SCRATCH/pdlang_fm_gate" \
      --events-dir "$ev" --top "$g" --gate "$g"
    r=$?
    [ $rc -eq 0 ] && rc=$r
  done
  echo "fm gate wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "fm gate: a gated FascinationMachine patch no longer matches hvcc (or a runner error) (rc=$rc)"
  echo "fm gate: PASS (${FM_GATE_PATCHES[*]}: PARITY MATCH native + wasm vs hvcc native + emcc)"
}

# pdref tier (cycle 103, w1-pdref, Phase 4b step 2): REPORT-ONLY (`full` gates it per mode since cycle 111:
# pdref_gate_run). harness/pdref.py: vanilla Pd
# (libpd, the c31 image's /opt/libpd) vs hvcc vs pdlang, native, per row of harness/corpus.txt (default; pass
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
  # no --bin (cycle 104): pdref.py defaults to $CARGO_TARGET_DIR/debug/pdlang, the binary built above
  python3 "$HARNESS/pdref.py" --out "$KIROCREW_SCRATCH/pdlang_pdref" "$@"
  rc=$?
  echo "pdref tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "pdref: runner error (rc=$rc)"
  say "pdref tier: done (report-only)"
}

# plib tier (cycle 92, w2-plib, BACKLOG B-OP7 step 1): REPORT-ONLY, NOT in `full`. harness/plib/plib_report.py on the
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
  python3 "$HARNESS/plib/plib_report.py" --pdlang "$BIN" --scratch "$KIROCREW_SCRATCH/pdlang_plib" "$@"
  rc=$?
  echo "plib wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "plib: runner error (rc=$rc)"
  say "plib tier: done (report-only)"
}

# plib gate leg (cycle 93, w2-plibgate, BACKLOG B-OP7 (b)): harness/plib/plib_report.py --gate runs the OWL library
# patches listed in harness/plib/gate-patches.txt (the 11 that match hvcc) and FAILS when one no longer keeps its pinned
# MATCH / MATCH-SILENT verdict. A host without the library fails (like fm-gate without the FascinationMachine corpus):
# plib_report.py exits 2 naming PDLANG_PLIB_SRC. Extra args go to plib_report.py (`--gate FILE`, `--gate-all`, `--jobs N`).
plib_gate_run () {
  local bin="$1" t0 rc; shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "plib gate self-test (harness/test_plib.py: gate-list parsing + verdict check, event generator, seeds, causes)"
  python3 "$HARNESS/test_plib.py" || fail "harness/test_plib.py failed"
  say "plib gate: harness/plib/plib_report.py --gate (OWL library patches that match hvcc; the rest report-only via ci/run.sh plib)"
  python3 "$HARNESS/plib/plib_report.py" --pdlang "$bin" --scratch "$KIROCREW_SCRATCH/pdlang_plib_gate" --gate "$@"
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

# forms gate leg (cycle 71 judge, BACKLOG B-OP6): harness/forms/gate.py (w2-forms2) runs every PASSING form row of the
# per-object form inventory (batch 1: 70 sig + 37 ctl rows; batch 2: 124 ctl rows) through sweep.py / control_vectors.py
# and exits non-zero on any failure. ~2 min (measured cycle 71: 117 s, jobs 8).
forms_gate_run () {
  local bin="$1" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "forms gate: harness/forms/gate.py (B-OP6 form inventory, every passing row of batch 1-19 + the cycle-81 binop, cycle-82 B90, cycle-83 B91, cycle-84 B92, cycle-85 B95, cycle-86 B78d, cycle-87 B98, cycle-88 B99, cycle-89 B99a, cycle-90 cyccmp, cycle-91 cycbit and B89, cycle-92 binop rows; legs sig ctl par midi)"
  python3 "$HARNESS/forms/gate.py" --pdlang "$bin" --scratch "$KIROCREW_SCRATCH/pdlang_forms_gate"
  rc=$?
  echo "forms gate wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "forms gate: a form row that matched hvcc no longer does (or a runner error) (rc=$rc)"
  echo "forms gate: PASS"
}

forms_gate () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  forms_gate_run "$BIN"
  say "forms-gate tier: PASS"
}

# vanilla-inv (cycle 144, w1-vaninv, GOALS D5 step 1), GATED, a leg of `full` (after the forms gate):
# harness/forms/vanilla.py --check lists pd_objectmaker's creators in the image's libpd (Pd 0.56-5) again, creates every
# box of harness/forms/vanilla-0.56-5.tsv in libpd (one process each), compiles its probe with pdlang in hvcc, libpd and
# pdlang mode, and FAILS when the row set, a Pd cell (created, class, inlets / outlets) or a per-mode result differs
# from the tsv, or docs/FORMS.md's "Vanilla Pd 0.56-5 objects" section is stale. Its scope check (docs/VANILLA-SCOPE.md's
# excluded list, cycles 154 and 156) FAILS when an excluded row is lowered or `unknown` in any mode instead of refused
# with a diagnostic, or the page's list / counts disagree with the tsv. Re-measure with
# harness/evidence/vanilla-cycle144/build.sh after a change that moves a row.
vanilla_inv_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "vanilla-inv: harness/forms/vanilla.py --check (vanilla Pd 0.56-5's boxes, pdlang per mode, vs harness/forms/vanilla-0.56-5.tsv)"
  python3 "$HARNESS/forms/vanilla.py" --check --pdlang "$bin" --scratch "$KIROCREW_SCRATCH/pdlang_vanilla_inv"
  rc=$?
  echo "vanilla-inv wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "vanilla-inv: a box's Pd result or pdlang result per mode differs from harness/forms/vanilla-0.56-5.tsv, docs/FORMS.md is stale, or the scope check failed (an excluded row lowered or unknown instead of refused, or docs/VANILLA-SCOPE.md's list / counts off) (rc=$rc)"
  echo "vanilla-inv: PASS"
}

vanilla_inv () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  vanilla_inv_run "$BIN"
  say "vanilla-inv tier: PASS"
}

# hvcc-scope (cycle 162, w3-hvscope, GOALS D7 step 1; a gated leg of `full` since cycle 163, D7 step 2, right after
# vanilla-inv): harness/hvcc_scope.py
# --check probes every object / abstraction of mainline hvcc's docs/reference/objects/supported.md (vanilla.py's args
# probe for a vanilla box), runs hvcc's compile_dataflow and `pdlang -fcompat=hvcc -c` on it, and FAILS when a row,
# hvcc's verdict or pdlang's result differs from harness/hvcc-scope.tsv. Re-measure with `--build` after a change that
# moves a row (docs/HVCC-SCOPE.md). ~20 s warm. `ci/run.sh hvcc-scope` runs the leg alone.
hvcc_scope_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "hvcc-scope: harness/hvcc_scope.py --check (hvcc's supported.md, hvcc vs pdlang hvcc mode, vs harness/hvcc-scope.tsv)"
  python3 "$HARNESS/hvcc_scope.py" --check --pdlang "$bin" --scratch "$KIROCREW_SCRATCH/pdlang_hvcc_scope" --jobs 4
  rc=$?
  echo "hvcc-scope wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "hvcc-scope: a supported.md row, hvcc's verdict or pdlang's hvcc-mode result differs from harness/hvcc-scope.tsv (rc=$rc)"
  echo "hvcc-scope: PASS"
}

hvcc_scope () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  hvcc_scope_run "$BIN"
  say "hvcc-scope tier: PASS"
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

# example tier (cycle 98, task 98.1; docs/USER-GUIDE.md): the user guide is RUN, not just written. examples/check_example.py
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
  python3 "$ROOT/examples/check_example.py" --repo "$ROOT" --pdlang "$bin" --out "$KIROCREW_SCRATCH/pdlang_example" \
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

case "${1:-}" in
  quick) quick ;;
  fm-gate) fm_gate ;;
  forms-gate) forms_gate ;;
  vanilla-inv) vanilla_inv ;;
  hvcc-scope) hvcc_scope ;;
  example) example ;;
  full)  full ;;
  bench) bench ;;
  fm) shift; fm "$@" ;;
  plib) shift; plib "$@" ;;
  pdref) shift; pdref "$@" ;;
  pdref-gate) shift; pdref_gate "$@" ;;
  plibpd) shift; plibpd "$@" ;;
  variants) shift; variants "$@" ;;
  plibpd-gate) shift; plibpd_gate "$@" ;;
  fmpd-gate) shift; fmpd_gate "$@" ;;
  pdcheck) shift; pdcheck "$@" ;;
  plib-gate) shift; plib_gate "$@" ;;
  sweep) shift; sweep "$@" ;;
  sweep-neg) shift; sweep_neg "$@" ;;
  sweep-err) shift; sweep_err "$@" ;;
  model) model ;;
  ctlvec) shift; ctlvec "$@" ;;
  ctlvec-pdlang) shift; ctlvec_pdlang "$@" ;;
  midivec) shift; midivec "$@" ;;
  cyclone) shift; cyclone "$@" ;;
  ctlexpr) shift; ctlexpr "$@" ;;
  sigexpr) shift; sigexpr "$@" ;;
  ctlexpr-pd) shift; ctlexpr_pd "$@" ;;
  sigexpr-pd) shift; sigexpr_pd "$@" ;;
  fexpr-pd) shift; fexpr_pd "$@" ;;
  tabsig-pd) shift; tabsig_pd "$@" ;;
  tabsig-hv) shift; tabsig_hv "$@" ;;
  vanobj-pd) shift; vanobj_pd "$@" ;;
  paramvec) shift; paramvec "$@" ;;
  *) echo "usage: ci/run.sh {quick|full|bench|fm [fm_report.py args]|plib [plib_report.py args]|pdref [pdref.py args]|pdref-gate [--baseline FILE]|plibpd [plibpd.py args]|variants [variants.py args] SPEC.py...|plibpd-gate [--baseline FILE]|fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']|pdcheck [pdcheck.py args]|plib-gate [plib_report.py args]|fm-gate|forms-gate|vanilla-inv|hvcc-scope|example|sweep [sweep.py args]|sweep-neg [sweep.py args]|sweep-err [sweep.py args]|model|ctlvec [control_vectors.py args]|ctlvec-pdlang [control_vectors.py args]|cyclone [control_vectors.py args]|ctlexpr [control_vectors.py args]|sigexpr [control_vectors.py args]|ctlexpr-pd|sigexpr-pd|fexpr-pd|tabsig-pd|tabsig-hv|vanobj-pd|midivec [midi_vectors.py args]|paramvec [param_vectors.py args]}" >&2; exit 2 ;;
esac
