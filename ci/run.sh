#!/usr/bin/env bash
# pdlang CI: the one entry point for the verification gate. ci/README.md describes each tier.
#
#   ci/run.sh quick   # tool versions + cargo fmt --check + clippy -D warnings + cargo test + the layering
#                     # guard + the harness self-tests (incl. ci/logsum.py --self-test)
#   ci/run.sh full    # quick, THEN: emit test-osc.pd (render-emit-mul{,-wasm,-arm}) and link it per target;
#                     # CLI hygiene; the user-guide example; committed-ref cmps (native/wasm/arm, -O0);
#                     # per-target SNR-cluster parity: native vs native hvcc (gcc), wasm vs the emcc oracle
#                     # (hvcc's C built with emcc 6.0.13; the native-hvcc number beside it, not gated);
#                     # the quick corpus sweep (harness/sweep.py --corpus --quick, --jobs 8 on >= 16 cores
#                     # else 4), failing on any failing row; the sweep-err leg (harness/corpus-errors.txt);
#                     # per mode of PDREF_GATE_MODES: pdcheck, the gated pdref leg (harness/pdref.py vs
#                     # harness/baselines/pdref-pd.json and pdref-held-<mode>.json), the driven OWL library
#                     # leg (harness/plibpd.py vs harness/baselines/plibpd-<mode>.json) and the
#                     # FascinationMachine vs libpd leg (harness/fmpd.py vs harness/baselines/fmpd-<mode>.json);
#                     # then the legs ctlvec-pdlang, cyclone, ctlexpr, sigexpr, ctlexpr-pd, sigexpr-pd,
#                     # fexpr-pd, tabsig-pd, tabsig-hv, vanobj-pd, blockunit-pd, extsig, externals-pd, extlib, midivec, paramvec, fm-gate,
#                     # plib-gate, forms-gate, vanilla-inv and hvcc-scope, in that order
#   ci/run.sh sweep-err [sweep.py args]
#                     # cargo build, then sweep.py on harness/corpus-errors.txt: every row is
#                     # `expect=error:/RX/` -- all 6 emits must exit rc 15 with a diagnostic matching RX
#                     # (no oracle). PASS iff every refused shape is still refused.
#   ci/run.sh bench   # harness/bench_pd.py + harness/bench_fm.py on a release pdlang (each mode vs hvcc -O2
#                     # and libpd) -- NUMBERS, not a pass/fail; exits non-zero only on a harness error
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
#   ci/run.sh variants [variants.py args] SPEC.py...
#                     # NOT in `full`: cargo build + harness/variants.py, Pd-equivalent edited copies of a row
#                     # (spec files: harness/variant-specs/) vs the row, per pd mode; FAILS when a variant changed
#                     # Pd's render or trace (or a spec's replacement count is wrong). Results: <work>/results.txt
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
#   ci/run.sh forms-gate
#                     # cargo build + the `full` leg harness/forms/gate.py (every passing form-inventory row)
#   ci/run.sh vanilla-inv
#                     # cargo build + the `full` leg harness/forms/vanilla.py --check: every box vanilla Pd 0.56-5
#                     # (libpd) creates, re-created in libpd and compiled by pdlang in each mode, keeps its row of
#                     # harness/forms/vanilla-0.56-5.tsv (and docs/FORMS.md's section is not stale)
#   ci/run.sh hvcc-scope
#                     # cargo build + the `full` leg harness/hvcc_scope.py --check: every object / abstraction of
#                     # mainline hvcc's supported.md, probed, keeps hvcc's verdict and pdlang's hvcc-mode result
#                     # of its row of harness/hvcc-scope.tsv (docs/HVCC-SCOPE.md)
#   ci/run.sh example # cargo build + the `full` leg examples/check_example.py (docs/USER-GUIDE.md, run)
#   ci/run.sh sweep [sweep.py args]
#                     # cargo build, then harness/sweep.py --corpus: every corpus patch (anchors + verbatim hvcc
#                     # tests + probes) x native/wasm/ARM x mul/ctx vs both oracles. `full` runs the --quick
#                     # form. Extra args are ADDED to the defaults (--jobs 4 unless you pass --jobs); prints
#                     # the wall time.
#   ci/run.sh sweep-neg [sweep.py args]
#                     # cargo build, then sweep.py --quick on the NEGATIVE corpus harness/corpus-negative.txt in
#                     # expectation mode: PASS iff exactly the `expect=fail` rows fail the SNR bar and every
#                     # identity control passes
#   ci/run.sh model   # harness/delay_model.py --emcc + harness/control_model.py --emcc --schedule --mutants
#                     # (3 verbatim control patches) + harness/control_timed_model.py --hvcc --emcc --mutants
#                     # (6 timed tests/pd/control vectors + 8 probes line-exact vs golden + hvcc native + emcc,
#                     # a negative row rejected, 6 mutants discriminated): FAIL on any non-zero differing count
#                     # or a missing MODEL EXACT. ~100 s, so NOT in `full`.
#   ci/run.sh ctlvec-pdlang [control_vectors.py args]
#                     # GATED, also a leg of `full`: the pdlang print traces of the hvcc control tests pdlang
#                     # supports + print probes LINE-EXACT vs golden AND hvcc HV_SIMD_NONE (native gcc; wasm
#                     # wasi-sdk/wasmtime vs emcc hvcc); ARM link; reversed-golden negative rows must be rejected.
#   ci/run.sh cyclone | ctlexpr | sigexpr [control_vectors.py args]
#                     # GATED, legs of `full`: hvcc's test_signal_cyclone / test_control_expr / test_signal_expr
#                     # vectors + probes, with ctlvec-pdlang's contract
#   ci/run.sh ctlexpr-pd | sigexpr-pd | fexpr-pd
#                     # GATED, legs of `full`: expr / expr~ / fexpr~ in libpd and pdlang mode vs libpd; print
#                     # traces held by harness/baselines/<leg>-<mode>.txt, audio by the leg's audio rule
#   ci/run.sh tabsig-pd | tabsig-hv | vanobj-pd
#                     # GATED, legs of `full`: Pd's table signal objects in the pd modes vs libpd (inf dB) and in
#                     # hvcc mode vs hvcc (>= 90 dB); vanilla Pd objects (value, switch~, array, run-time tables)
#                     # vs libpd (inf dB, traces line-exact)
#   ci/run.sh blockunit-pd
#                     # GATED, a leg of `full` after vanobj-pd: the block units (fft~, ifft~, rfft~, rifft~, framp~) in the pd modes vs
#                     # libpd: every row >= 120 dB with a line-exact trace and not below the dB held in
#                     # harness/baselines/blockunit-pd-<mode>.txt
#   ci/run.sh extsig  # GATED, a leg of `full` after blockunit-pd: the C externals lowered as signal units
#                     # (the classes of `PD_LOWERED_EXTERNALS`; the control classes are compiled and linked with them) in the pd modes, compiled and linked with the shim and the external's own C,
#                     # vs the same C run by the shim-hosted driver on the same input (harness/ext_signal_check.py)
#   ci/run.sh externals-pd
#                     # GATED, a leg of `full` after extsig: the same externals (`lrshift~` p251 rows, `bob~` p252 rows,
#                     # `atodb~` `dbtoa~` `delta~` `phasewrap~` `trunc~` p254 rows, `maximum~` `minimum~` `rdiv~` `rminus~`
#                     # `modulo~` `Pow~` `downsamp~` `Clip~` `thresh~` `degrade~` p256 rows, `zerox~` p258 rows, `onepole~`
#                     # `lores~` `reson~` `phaseshift~` `deltaclip~` `round~` `cross~` `triangle~` p263 rows, `choice` p259
#                     # rows, `avg~` p260 rows, `peakamp~` p261 rows, `acos` `asin` `acosh` `asinh` `atanh` `cosh` `sinh` `rdiv`
#                     # `rminus` p264 rows, `mean` `accum` `peak` `trough` p265 rows, `poltocar` `cartopol` `split` and
#                     # the right inlet of `rdiv` `rminus` p266 rows, `maximum` `minimum` p267 rows, `linedrive` p268 rows, `svf~` `scale~` `trapezoid~` p269 rows, `change~` `overdrive~` `mstosamps~` `sampstoms~` p271 rows, `scale` p273 rows) in
#                     # the pd modes vs libpd
#                     # running the real external (harness/plibpd.py): every row >= 90 dB with a line-exact trace and not
#                     # below the dB held in harness/baselines/externals-pd-<mode>.txt. A class the image's libpd lacks
#                     # (the cyclone ones) is linked into the oracle driver: the leg sets PDLANG_EXT_SETUPS from the
#                     # classes' descriptors (externals_pd_setups); the driver drops the console posts those setup calls
#                     # make (cyclone's deprecation errors of Clip~, Pow~, maximum~, minimum~), so the trace compared is
#                     # the patch's own. Then its sub-leg extpath (extpath_run): Pd's `loop~` p301 rows compiled from the
#                     # descriptor harness/testdata/extpath-cycle287/descriptors/loop~.desc loaded with --ext-path, the
#                     # same bars against harness/testdata/extpath-cycle287/extpath-<mode>.txt
#   ci/run.sh extlib  # GATED, a leg of `full` after externals-pd: the library a user links with a patch that has C externals
#                     # (`externals/build.sh native|wasm32|arm <outdir>`: the shim and the 56 lowered classes). Each patch of
#                     # harness/testdata/extlib-cycle258 (`avg~`, `lrshift~`, `choice`) is compiled, linked with it and rendered
#                     # natively and on wasm32 under wasmtime: the renders equal bit for bit, both channels audible; an `avg~`
#                     # patch compiled for thumbv7em with the OWL device flags links with the arm library (not run: D16); its
#                     # `-emit-header` names the library and compiles as C. The arm library is also checked: it references no
#                     # stdio, heap or syscall symbol, its shim state is below 100000 bytes, and the shim's own formatter
#                     # (harness/test_pdshim_fmt.c) equals vsnprintf
#   ci/run.sh cyclone-ext
#                     # GATED, NOT a leg of quick or full: the cyclone externals library (the pdlang-cyclone repo,
#                     # mounted from PDLANG_CYCLONE_SRC) at the tree ci/cyclone.pin names: its `make check`, its
#                     # tests/signal rows through extsig's check and its tests/pd rows through externals-pd's (the same
#                     # bars, its baselines), every compile with --ext-path=<repo>/descriptors, and an avg~ patch linked
#                     # with its library and the shim-only one rendering as extlib's build of it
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
#   ci/run.sh midivec [midi_vectors.py args]
#                     # GATED, a leg of `full`: harness/midi_vectors.py, hvcc's tests/test_midi.py events into
#                     # hvcc (native + emcc) and pdlang (pdlang_send_message, native + wasm) line-exact vs
#                     # golden + hvcc, and the MIDI output side; ARM link; negative rows rejected.
#   ci/run.sh paramvec [param_vectors.py args]
#                     # GATED, a leg of `full`: harness/param_vectors.py, host parameters (@hv_param / @hv_event /
#                     # @raw / @owl) vs mainline hvcc + its descriptor, and audio rows vs hvcc.
#   ci/run.sh ctlvec [control_vectors.py args]
#                     # NON-GATING, NOT in `full`: harness/test_control_vectors.py (runner self-test), then
#                     # harness/control_vectors.py over every test call in hvcc's tests/test_control.py (hvcc
#                     # side only: hvcc C + the template main, x86 SIMD flavours none/sse/sse_fma/avx, gcc;
#                     # stdout vs <patch>.golden.txt) + the S/T/V/X object inventory. Exit 0 iff the self-test
#                     # passes and the runner produced a row for every call; hvcc DIFFs/errors are printed
#                     # findings. Extra args are ADDED (--jobs 4 unless given; e.g. --cc clang, --only test_metro, --strict).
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
REFS="$HARNESS/testdata"
HVCC_ROOT="${PDLANG_HVCC_SRC:?PDLANG_HVCC_SRC must be set (ci/container.sh passes it)}"
PATCH="$HVCC_ROOT/tests/pd/signal/test-osc.pd"
BUILD="$SCRATCH_DIR/pdlang_ci_build"
mkdir -p "$BUILD"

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
  python3 "$HARNESS/test_bench_pd.py" || fail "harness/test_bench_pd.py failed"  # bench_pd.py's pure helpers
  say "harness self-test (harness/test_pdcheck.py: pdcheck.py's verdicts on a fake pdlang that panics / refuses / hangs, cycle 106)"
  python3 "$HARNESS/test_pdcheck.py" || fail "harness/test_pdcheck.py failed"
  python3 "$HARNESS/test_ext_descgen.py" || fail "harness/test_ext_descgen.py failed"
  python3 "$HARNESS/test_ext_census.py" || fail "harness/test_ext_census.py failed"
  say "harness self-test (harness/test_pdref_baseline.py: the D1 regression comparator; ci/logsum.py --self-test, cycle 111)"
  python3 "$HARNESS/test_pdref_baseline.py" || fail "harness/test_pdref_baseline.py failed"
  say "harness self-test (harness/test_plibpd.py: the driven OWL library leg's row verdicts + comparator, cycle 122)"
  python3 "$HARNESS/test_plibpd.py" || fail "harness/test_plibpd.py failed"
  say "harness self-test (harness/test_fmpd.py: the FascinationMachine vs libpd leg's row verdicts + comparator, cycle 130)"
  python3 "$HARNESS/test_fmpd.py" || fail "harness/test_fmpd.py failed"
  say "harness self-test (harness/test_variants.py: variants.py's replacement count + Pd-identical checks, library never written, cycle 131)"
  python3 "$HARNESS/test_variants.py" || fail "harness/test_variants.py failed"
  say "harness self-test (harness/test_irdiff_mode.sh: irdiff_mode.sh's stderr compare on fake pdlang binaries + its library-prefix selector)"
  sh "$HARNESS/test_irdiff_mode.sh" || fail "harness/test_irdiff_mode.sh failed"
  say "harness self-test (harness/test_mkprobe.py: mkprobe.py rebuilds four committed probes from specs, one with an #A record, one with an array, + its errors)"
  python3 "$HARNESS/test_mkprobe.py" || fail "harness/test_mkprobe.py failed"
  say "harness self-test (harness/test_blockers.py: blockers.py's error parser, node -> canvas / box map, neutralisation and loop stop rules on a fake pdlang)"
  python3 -I "$HARNESS/test_blockers.py" || fail "harness/test_blockers.py failed"
  say "harness self-test (harness/test_aeabi_census.py: aeabi_census.py's helper map, loops / rates, attribution on committed objdump + IR)"
  python3 "$HARNESS/test_aeabi_census.py" || fail "harness/test_aeabi_census.py failed"
  say "harness self-test (harness/test_inexact.py: tolerance.py's SER / max error / cents / verdict and limits parsing on synthetic renders)"
  python3 "$HARNESS/test_inexact.py" || fail "harness/test_inexact.py failed"
  say "harness self-test (harness/inexact/test_leg.py: the inexact leg's spec rule, nm -u selection on a fixture, rows, patch-level limits and verdicts)"
  python3 "$HARNESS/inexact/test_leg.py" || fail "harness/inexact/test_leg.py failed"
  say "harness check (harness/check_march_cpus.sh --self-test: X86_64_CPUS vs the image clang's -march note, then a planted missing + extra name)"
  sh "$HARNESS/check_march_cpus.sh" --self-test || fail "harness/check_march_cpus.sh --self-test failed"
  python3 "$HERE/logsum.py" --self-test || fail "ci/logsum.py --self-test failed"
  echo "quick tier: PASS"
}

# Build pdlang once; emit + link the per-target candidate renderers. Every
# emit compiles the upstream test-osc.pd FILE ($PATCH) through the graph walk
# (render-emit-mul{,-wasm,-arm}); ref_cmps compares -O0 copies of them with the
# committed refs harness/testdata/pdlang_render*.
build_candidates () {
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"

  # These candidates are compared with hvcc (parity, parity_wasm), so each emit names hvcc mode
  # explicitly; the driver's default mode is pdlang.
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
  export PDLANG_WASM="$BUILD/pdlang_render.wasm"   # set here, never taken from the caller's environment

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

  # The candidates above run the IR mid-end (-O2, the default). The committed refs pin the
  # lowering's IR, so ref_cmps compares -O0 emits of the same patch, written to $BUILD/O0/.
  say "emit -O0 copies of the three candidates for the committed-ref cmps"
  mkdir -p "$BUILD/O0"
  local c
  for c in "" -wasm -arm; do
    "$BIN" "render-emit-mul$c" "$PATCH" "$BUILD/O0/pdlang_render${c/-/_}.o" "$BUILD/O0/pdlang_render${c/-/_}.ll" \
      -fcompat=hvcc -O0 >/dev/null || fail "-O0 emit (render-emit-mul$c) failed"
  done
}

# CLI hygiene (docs/CLI.md): run the real binary from an empty directory.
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
  d=$(mktemp -d "$SCRATCH_DIR/pdlang_cli.XXXXXX") || fail "mktemp failed"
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
  # (connected: an unconnected box of an unknown class is dropped with a warning)
  printf '#N canvas 0 0 450 300 12;\n#X obj 30 30 oscc~ 440;\n#X obj 30 60 dac~;\n#X connect 0 0 1 0;\n' > "$d/bad.pd"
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

# Committed refs. The .ll refs and the wasm and arm .o refs are deterministic -> hard cmp.
# The native .o is emitted for the HOST cpu (get_host_cpu_name/features), so its bytes
# depend on the machine: it is compared and REPORTED, not gated.
ref_cmps () {
  say "committed-ref cmps (harness/testdata/pdlang_render*)"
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

# wasm leg: the oracle is hvcc's C built with emcc and run under the image's wasmtime
# (harness/emcc_oracle.py, in-container mode). Its snr_cluster(emcc_hvcc, candidate)
# GOVERNS the exit code; the native-hvcc (gcc/glibc) number is printed beside it as a
# secondary, non-gating line.
parity_wasm () {
  say "parity (wasm): snr_cluster(emcc_hvcc, pdlang_wasm)  [native-hvcc beside, not gated]"
  python3 "$HARNESS/emcc_oracle.py" "$PATCH" --n 1 --candidate "$HARNESS/wasm_candidate.sh"
  local rc=$?
  [ $rc -eq 0 ] || fail "wasm parity vs the emcc oracle sub-threshold / geometry mismatch (emcc_oracle rc=$rc)"
  echo "parity (wasm, emcc oracle): PASS"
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
  cli_hygiene
  example_run "$BIN"
  hostmath_run "$BIN"
  inexact_gate_run "$BIN"  # -fmath=host / -fprecision=single vs the default build, within the tolerance limits
  ref_cmps
  parity "native" "$NATIVE_CAND"
  parity_wasm
  sweep_quick
  sweep_err_run "$BIN"
  local mode
  for mode in $PDREF_GATE_MODES; do  # per compat mode: pdcheck + the gated pdref leg
    pdcheck_run "$BIN" --compat "$mode"
    pdref_gate_run "$BIN" "$mode"
    plibpd_gate_run "$BIN" "$mode"  # the driven OWL library patches vs libpd
    fmpd_gate_run "$BIN" "$mode"    # FascinationMachine I-V vs libpd
  done
  ctlvec_pdlang_run "$BIN"
  cyclone_run "$BIN"
  ctlexpr_run "$BIN"
  sigexpr_run "$BIN"
  ctlexpr_pd_run "$BIN"
  sigexpr_pd_run "$BIN"
  fexpr_pd_run "$BIN"
  tabsig_pd_run "$BIN"  # table signal objects (tabread~, tabwrite~, tabosc4~, tabplay~) vs libpd, inf dB; hvcc-mode tabplay~ >= 90 dB
  tabsig_hv_run "$BIN"  # hvcc-mode tabread~ / tabread4~ / tabwrite~ vs hvcc, >= 90 dB
  vanobj_pd_run "$BIN"  # value / v, switch~, array, run-time tables and symbols vs libpd, inf dB, traces line-exact
  blockunit_pd_run "$BIN"  # block units (fft~, ifft~, rfft~, rifft~, framp~) vs libpd, >= 120 dB and the held dB, traces line-exact
  extsig_run "$BIN"  # signal externals (the PD_LOWERED_EXTERNALS classes) through the shim vs the shim-hosted C on the same input, >= 120 dB (inf)
  externals_pd_run "$BIN"  # the classes of the leg's rows (lrshift~, bob~ and the cyclone ones) vs libpd running the real external, >= 90 dB and the held dB, traces line-exact
  extlib_run "$BIN"  # externals/build.sh for native, wasm32 and arm; avg~ / lrshift~ / choice patches equal bit for bit native vs wasm32 under wasmtime; an avg~ patch links for thumbv7em
  # Cheap legs before the forms gate (~31 min, the longest leg), so a failure in one
  # of them shows within minutes rather than after it (operator 2026-11-25).
  vanilla_inv_run "$BIN"
  hvcc_scope_run "$BIN"  # mainline hvcc's supported.md rows keep harness/hvcc-scope.tsv
  midivec_run "$BIN"
  paramvec_run "$BIN"
  fm_gate_run "$BIN"
  plib_gate_run "$BIN"
  forms_gate_run "$BIN"
  say "full tier: PASS (native clustered with native hvcc, wasm with emcc hvcc; refs identical; arm links; quick corpus sweep passes; expected hard errors refused; in each of $PDREF_GATE_MODES: no corpus patch crashes pdlang and every pdref row >= 90 dB vs libpd in the pre-D1 baseline stays >= 90 dB, and the driven OWL library patches (plibpd) keep every passing row, line-exact trace and compiling row of harness/baselines/plibpd-<mode>.json, and FascinationMachine I-V vs libpd (fmpd) keep harness/baselines/fmpd-<mode>.json (rows >= 90 dB stay >= 90 dB, listed rows >= 80 dB); pdlang print traces line-exact; cyclone signal traces line-exact; control expr traces line-exact; expr~ traces vs libpd keep harness/baselines/sigexpr-pd-<mode>.txt; control expr (ctlexpr-pd) and tapped expr~ (sigexpr-pd) audio vs libpd keep harness/baselines/<leg>-audio-<mode>.txt; fexpr~ traces vs libpd keep harness/baselines/fexpr-pd-<mode>.txt and fexpr~ audio is inf dB vs libpd; tabread~ / tabread4~, tabwrite~, tabosc4~ (its phase inlet and a float over a written table too, a user's own sig~ 0 into it too) and tabplay~ probes (tabsig-pd) audible and inf dB vs libpd in both pd modes, the 12 hvcc-mode tabplay~ probes (tabsig-pd) >= 90 dB vs libpd; hvcc-mode tabread~ / tabread4~, tabwrite~ and tabosc4~ probes (tabsig-hv) >= 90 dB vs hvcc native and wasm; value / v probes and switch~ probes and the reading array subcommand probes and the run-time table (tabwrite / array set / tabread / array size) probes and the run-time table range (array sum / get / max / min) probes and the signal readers (tabread~ / tabread4~) over run-time tables probes and tabosc4~ / tabplay~ over run-time tables probes and the control tabread4 probes and the array quantile / array random probes and the array size resize probes and the constant set re-target probes and the array name-inlet symbol re-target probes and the signal readers over an array size resize probes and the run-time symbol value probes and the tabsend~ / tabreceive~ pair probes (a table only tabreceive~ reads, the sender before and after the receiver in Pd's DSP order) and the vsnapshot~ probes (the previous tick's block at a message's own offset: metro, del, host bangs) and the print~ probes (the nine console lines of each armed tick, in Pd's order, after the tick's control lines: bang, float counts, labels, the shapes %.4g is hard on) (vanobj-pd) audible and inf dB vs libpd with a line-exact trace in both pd modes; fft~ / ifft~ probes (blockunit-pd) audible, >= 120 dB vs libpd, not below the dB harness/baselines/blockunit-pd-<mode>.txt holds, with a line-exact trace in both pd modes; probes of the classes the lowering builds as units, PD_LOWERED_EXTERNALS, (extsig) audible and >= 120 dB vs the shim-hosted external in both pd modes; probes of the classes of the leg's rows, lrshift~, bob~ and the cyclone ones, (externals-pd) audible, >= 90 dB vs libpd running the real external, not below the dB harness/baselines/externals-pd-<mode>.txt holds, with a line-exact trace in both pd modes; the C externals library of externals/build.sh builds for native, wasm32 and thumbv7em, its avg~ / lrshift~ / choice patches render bit for bit equal natively and on wasm32 under wasmtime (the choice patch reaches the shim's heap-full exit there too), an avg~ patch links for thumbv7em with the OWL flags and its -emit-header names the library and the setup symbols (extlib); MIDI host-input traces line-exact; host-parameter traces + descriptors match hvcc; FascinationMachine I + II + III + IV + V match hvcc; the gated OWL library patches keep matching hvcc; passing form rows match; every box vanilla Pd 0.56-5 creates keeps its per-mode pdlang result in harness/forms/vanilla-0.56-5.tsv; every row of mainline hvcc's supported.md keeps hvcc's verdict and pdlang's hvcc-mode result in harness/hvcc-scope.tsv)"
}

# bench tier: MEASUREMENT, not a pass/fail gate. harness/bench_pd.py (hvcc speed patches + kernel
# rows) and harness/bench_fm.py (FascinationMachine I-V), each pdlang mode vs hvcc -O2 and libpd,
# thumbv7em .text, on a release pdlang; logs / json in $SCRATCH_DIR/bench/. Fails only on a
# harness error, never on a number. BENCH_ARGS: extra options for both.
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

# sweep-neg tier: the NEGATIVE corpus harness/corpus-negative.txt at --quick. sweep.py runs in
# EXPECTATION MODE (rows marked `expect=fail`): exit 0 iff exactly the expected rows fail the SNR
# bar and every identity control passes. Extra args are ADDED (--jobs 4 kept unless given; a
# later --corpus FILE replaces the default).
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
    --out "$SCRATCH_DIR/pdlang_sweep_neg" "${args[@]}"
  rc=$?
  echo "sweep-neg tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sweep-neg: the negative corpus did not fail exactly as expected (sweep.py rc=$rc; UNEXPECTED rows listed above)"
  say "sweep-neg tier: PASS (exactly the expected rows fail; every identity control passes)"
}

# sweep-err: the EXPECTED-ERROR corpus harness/corpus-errors.txt. Every row is marked
# expect=error[:/REGEX/]: all 6 emit subcommands must exit rc 15 with a matching diagnostic
# (no oracle, no render). Exit 0 iff every row is refused as expected. Extra args are ADDED
# (--jobs 4 kept unless given; a later --corpus FILE replaces the default). `full` runs it as a
# gated leg on the binary build_candidates built.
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
    --out "$SCRATCH_DIR/pdlang_sweep_err" "${args[@]}"
  rc=$?
  echo "sweep-err wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "sweep-err: at least one expected hard error was not refused as expected (sweep.py rc=$rc; failing rows listed above)"
  echo "sweep-err: PASS (every row refused: rc 15 + matching diagnostic on all 6 emits)"
}

# pdcheck: harness/pdcheck.py compiles every patch of corpus.txt, corpus-errors.txt and
# corpus-negative.txt with -fcompat=libpd (or --compat's mode) through the driver (-c),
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
# or the runner errors (rc 2, e.g. no OWL library: PDLANG_PLIB_SRC). Improved rows are reported
# (`IMPROVED`), never failures. $3 replaces the baseline: TESTING ONLY (`ci/run.sh plibpd-gate
# --baseline FILE`).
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
  [ $rc -eq 0 ] || fail "plibpd gate ($mode): a row fell below 90 dB / lost its silence, a trace stopped being line-exact, a row became an error or is missing (plibpd.py rc=$rc; FELL / TRACE / NEWERR / MISSING rows above)"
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
# reported MOVED) or below 90 dB, a listed row is below 80 dB (K5), a row is an error, a baseline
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

# Pd-equivalent variants: harness/variants.py renders a row and each spec's edited copy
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
  python3 "$HARNESS/variants.py" --bin "$BIN" --work "$SCRATCH_DIR/pdlang_variants" "$@"
  rc=$?
  echo "variants tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "variants: rc=$rc (1 = a variant changed Pd or has no SNR, 2 = a spec or runner error)"
  say "variants tier: PASS (results: $SCRATCH_DIR/pdlang_variants/results.txt unless --work)"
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

# model tier: the pure-Python sample-exact specs of hvcc's
# delays (harness/delay_model.py, verbatim test-delwrite.pd) and control/line~/
# phasor~ lowering (harness/control_model.py on the 3 verbatim control patches),
# each at its own default geometries, vs the native AND emcc hvcc oracles. FAILS
# on a non-zero exit, a missing `MODEL EXACT` line, or any non-zero diff_native /
# diff_emcc / schedule_vs_model count (diff_emcc_vs_native and mutant_* counts are
# reported, not gated: mutants are SUPPOSED to differ). No pdlang build needed.
HVCC_SIGNAL="$HVCC_ROOT/tests/pd/signal"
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
  log="$SCRATCH_DIR/pdlang_model"; mkdir -p "$log"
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

# timed control model: harness/control_timed_model.py reproduces, from the .pd text alone, the
# PRINT trace hvcc prints for the 6 timed upstream control vectors (test_delay / test_pipe /
# test_metro / test_timer / test_line / test_loadbang) + 8 probes (t1-t4, j12-j15; hand-written
# goldens), LINE-EXACT vs the golden AND hvcc HV_SIMD_NONE native (gcc) AND hvcc emcc/wasmtime;
# a negative probe (golden deliberately wrong) must be rejected; every mutant (lifo, del_plus1,
# metro_float, block_ts, flush_keep_ts, recv_shallow_first) must change >= 1 trace.
TIMED_PROBES="$HARNESS/testdata/timedmodel-cycle44/probes"
timed_model_leg () {  # $1 = log dir
  local log="$1" rc rows bad mu
  say "model: harness/control_timed_model.py --hvcc --emcc --mutants (6 timed control vectors + 4 probes + judge j12 j13 j14 j15 + 1 negative)"
  python3 "$HARNESS/control_timed_model.py" --hvcc --emcc --mutants --scratch "$log/timed" \
    --probe "$TIMED_PROBES/t1_del_same_sample_fifo.pd" --probe "$TIMED_PROBES/t2_metro_stopped_by_del_timer.pd" \
    --probe "$TIMED_PROBES/t3_pipe_pending_flush_slots.pd" --probe "$TIMED_PROBES/t4_loadbang_subpatch_depth.pd" \
    --probe "$HARNESS/testdata/judge-probes-cycle44/probes/j12_metro_stop_pipe_del_trunc.pd" \
    --probe "$HARNESS/testdata/judge-probes-cycle45/probes/j13_del_float_left_pipe_list_timer.pd" \
    --probe "$HARNESS/testdata/judge-probes-cycle45/probes/j14_pipe_flush_slot_order_timer.pd" \
    --probe "$HARNESS/testdata/judge-probes-cycle46/probes/j15_metro_float_start_stop0_period_tie.pd" \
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

# ctlvec-pdlang: the pdlang leg of the control-vector oracle, GATED, a leg of `full`. The hvcc
# control tests pdlang supports (control_vectors.PDLANG_SUPPORTED) + the probes below (each with a
# golden beside it) + NEGATIVE probes (--probe-fail) whose golden is deliberately wrong. Per row:
# pdlang's print trace (ctx ABI + harness/pdlang_print_shim.c) LINE-EXACT vs the golden AND vs hvcc
# HV_SIMD_NONE stdout, native (gcc) and wasm (wasi-sdk + wasmtime, hvcc side built with emcc);
# thumbv7em hard-float link. FAILS on any mismatch, and if a negative row is not rejected.
# --probe-sr SR:FILE, --probe-hvcc ITERS:FILE and --probe-it ITERS:FILE: see harness/control_vectors.py.
# The probe dirs below are gate inputs: *_JUDGE* hold the jN review probes, *_RETIRED* former
# corpus-errors rows that now compile.
CTLVEC_PROBES="$HARNESS/testdata/print-cycle39/probes"
CTLVEC_PROBES40="$HARNESS/testdata/ctlbinop-cycle40/probes"   # fan-out + binop probes
CTLVEC_JUDGE39="$HARNESS/testdata/judge-probes-cycle39/probes"  # j1 / j2
CTLVEC_PROBES41="$HARNESS/testdata/ctlmsg-cycle41/probes"      # ',' / ';' / s-r bus / sub-patch probes
CTLVEC_JUDGE40="$HARNESS/testdata/judge-probes-cycle40/probes"  # j5 / j6
CTLVEC_PROBES42="$HARNESS/testdata/ctlmath-cycle42/probes"     # binop / unop / bang / number probes
CTLVEC_JUDGE41="$HARNESS/testdata/judge-probes-cycle41/probes"  # j7 / j8
CTLVEC_PROBES43="$HARNESS/testdata/ctlvalue-cycle43/probes"    # value / routing / conversion probes
CTLVEC_JUDGE42="$HARNESS/testdata/judge-probes-cycle42/probes"  # j9
CTLVEC_JUDGE43="$HARNESS/testdata/judge-probes-cycle43/probes"  # j10
CTLVEC_PROBES44="$HARNESS/testdata/ctllist-cycle44/probes"     # list family / pack s / until probes
CTLVEC_JUDGE44="$HARNESS/testdata/judge-probes-cycle44/probes"  # j11
CTLVEC_PROBES45="$HARNESS/testdata/ctltimed-cycle45/probes"    # static timed class (del / pipe / timer)
CTLVEC_RETIRED45="$HARNESS/testdata/ctltimed-cycle45/retired"  # former corpus-errors rows (now lowered)
CTLVEC_JUDGE45="$HARNESS/testdata/judge-probes-cycle45/probes"  # j13 / j14
CTLVEC_PROBES46="$HARNESS/testdata/ctlqueue-cycle46/probes"    # run-time control queue (metro / control line)
CTLVEC_RETIRED46="$HARNESS/testdata/ctlqueue-cycle46/retired"  # former corpus-errors rows (now lowered)
CTLVEC_JUDGE46="$HARNESS/testdata/judge-probes-cycle46/probes"  # j15 / j16
CTLVEC_PROBES47="$HARNESS/testdata/ctlmisc-cycle47/probes"     # stripnote / random / makenote / tgl probes
CTLVEC_JUDGE47="$HARNESS/testdata/judge-probes-cycle47/probes"  # j17b / j18
CTLVEC_PROBES48="$HARNESS/testdata/ctlstrict-cycle48/probes"   # metro-fed pipe / timer, escaped-space labels
CTLVEC_RETIRED48="$HARNESS/testdata/ctlstrict-cycle48/retired" # former corpus-errors rows (now lowered)
CTLVEC_LABELS48="$HARNESS/testdata/ctlstrict-cycle48/labels"   # print labels vs hvcc (no golden)
CTLVEC_JUDGE48="$HARNESS/testdata/judge-probes-cycle48/probes"  # j19
CTLVEC_ABS48="$HARNESS/testdata/abstractions-cycle48/probes"    # user abstractions, $0 / $N
CTLVEC_ABS49="$HARNESS/testdata/abstractions2-cycle49/probes"   # loadbang order, symbol, $ labels
CTLVEC_JUDGE49="$HARNESS/testdata/judge-probes-cycle49/probes"  # j21 / j22
CTLVEC_TAB50="$HARNESS/testdata/tables-cycle50/probes"          # control tables
CTLVEC_JUDGE50="$HARNESS/testdata/judge-probes-cycle50/probes"  # j23 / j24
CTLVEC_GUI51="$HARNESS/testdata/gui-cycle51/probes"             # GUI value objects
CTLVEC_JUDGE51="$HARNESS/testdata/judge-probes-cycle51/probes"  # j25 / j26
CTLVEC_HR52="$HARNESS/testdata/hostrecv-cycle52/probes"         # host-less receives, list store send
CTLVEC_RETIRED52="$HARNESS/testdata/hostrecv-cycle52/retired"   # former corpus-errors rows (now lowered)
CTLVEC_JUDGE52="$HARNESS/testdata/judge-probes-cycle52/probes"  # j27b / j28
CTLVEC_SC53="$HARNESS/testdata/sigctl-cycle53/probes"           # signal -> control (snapshot~, inlet~, threshold~)
CTLVEC_JUDGE53="$HARNESS/testdata/judge-probes-cycle53/probes"  # j29 / j30b / j31
CTLVEC_FM71="$HARNESS/testdata/fm7-cycle71/probes"              # `symbol stop` into del / metro, sel of a symbol
CTLVEC_JUDGE71="$HARNESS/testdata/judge-probes-cycle71/probes"  # j71a / j71b / jn71 (`symbol stop` order, metro-fed del)
CTLVEC_FM72="$HARNESS/testdata/fm8-cycle72/probes"              # `t s` into print, a symbol into pack's left inlet
CTLVEC_JUDGE72="$HARNESS/testdata/judge-probes-cycle72/probes"  # j72a / j72b / jn72 (timed `t s f b`, pack symbol then right inlet)
CTLVEC_JUDGE73="$HARNESS/testdata/judge-probes-cycle73/probes"  # j73a / j73b / jn73 (queue tabread of a fractional / negative index, del into two root array graphs)
CTLVEC_FM73="$HARNESS/testdata/fm9-cycle73/probes"              # root `#X array` graphs with a user abstraction, read-only tabread on the queue
CTLVEC_FM74="$HARNESS/testdata/fm10-cycle74/probes"             # shared run-time queue dispatch bodies (one receiver from two places, a re-entered body, timed paths into one)
CTLVEC_JUDGE74="$HARNESS/testdata/judge-probes-cycle74/probes"  # j74a / j74b / nj74 (a shared queue body called with different run-time floats; a branch on that parameter)
CTLVEC_FM75="$HARNESS/testdata/fm11-cycle75/probes"             # the pending proof's Rules P / R (exclusive spigot pair, a run-time metro period, a pipe delay and a metro period from one value; s48_r11's shape)
CTLVEC_JUDGE75="$HARNESS/testdata/judge-probes-cycle75/probes"  # j75b (Rule R with a `* 0.75` scale, two messages per tick, the period changed at run time)
HVCC_CONTROL="$HVCC_ROOT/tests/pd/control"
ctlvec_pdlang_run () {  # $1 = pdlang binary, rest = extra control_vectors.py args
  local bin="$1" t0 rc; shift
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "ctlvec-pdlang: harness/control_vectors.py --pdlang (99 hvcc control tests + 6 expect-error/-warning + 129 probes + 21 negatives + 20 long-render rows; cycle 73: + 5 probes + 2 negatives; cycle 74: + 6 probes + 2 negatives; cycle 75: + 5 probes)"
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 \
    --scratch "$SCRATCH_DIR/pdlang_ctlvec_pdlang" \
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
    --probe-hvcc "1:$HARNESS/testdata/fm9-cycle73/herr/e73a_array_graph_in_pd_sub.pd" "$@"  # a former sweep-err row, now a MATCH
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

# midivec: the MIDI host-input and host-output oracle, GATED, a leg of `full`.
# harness/midi_vectors.py feeds hvcc's tests/test_midi.py event list (harness/midi_test_events.txt) to
# hvcc (native gcc + emcc, hvN / hvE vs golden) and to pdlang through pdlang_send_message (natG natH
# wasmG wasmE wasmH) + a thumbv7em link: the 13 test_midi vectors with a valid oracle (test_midiin is
# oracle-blocked and excluded without --all), plus the probes and negatives of MIDIVEC_LISTS.
# `--midi-out` rows check the host-OUTPUT side (pdlang_host_send vs hvcc's test_midi_out.cpp
# sendHook): the 13 non-skipped test_midi_out vectors and their probes. ~55 s.
MIDIVEC_LISTS=("$HARNESS/testdata/midiin-cycle54/midivec-probes.txt" "$HARNESS/testdata/judge-probes-cycle54/midivec-probes.txt"
               "$HARNESS/testdata/midiout-cycle55/midivec-probes.txt" "$HARNESS/testdata/judge-probes-cycle55/midivec-probes.txt")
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
  python3 "$HARNESS/midi_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$SCRATCH_DIR/pdlang_midivec" "${probes[@]}" "$@"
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

# cyclone: hvcc's tests/test_signal_cyclone.py vectors, GATED, a leg of `full` (after ctlvec-pdlang).
# harness/control_vectors.py --suite signal_cyclone runs the 13 supported vectors (CYCLONE_SUPPORTED:
# comparison, bitwise, transcendental objects and bitsafe~) with the same 7-column + ARM contract as
# ctlvec-pdlang, plus the probes and negatives of CYCLONE_LISTS. ~26 s.
CYCLONE_LISTS=("$HARNESS/testdata/cyclone-cycle56/ctlvec-probes.txt" "$HARNESS/testdata/judge-probes-cycle56/ctlvec-probes.txt"
               "$HARNESS/testdata/cyclone2-cycle57/ctlvec-probes.txt" "$HARNESS/testdata/judge-probes-cycle57/ctlvec-probes.txt")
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
  say "cyclone: harness/control_vectors.py --suite signal_cyclone --pdlang (13 hvcc test_signal_cyclone vectors + 13 probes + 2 negatives)"
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$SCRATCH_DIR/pdlang_ctlvec_cyclone" "${probes[@]}" "$@"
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

# ctlexpr: hvcc's tests/test_control_expr.py vectors, GATED, a leg of `full` (after cyclone).
# harness/control_vectors.py --suite control_expr runs the supported vectors (CONTROL_EXPR_SUPPORTED;
# those left out are CONTROL_EXPR_LEFT_OUT) through pdlang's own expr parser and its fold of hvcc's C
# semantics, with the same 7-column + ARM contract as ctlvec-pdlang, plus the probes of CTLEXPR_LISTS
# (among them an `expr` on the run-time control queue, driven by `metro`, `del` and a bus: every inlet
# kind, a multi-expression box, `if` / `&&` / `||`, C typing, an outlet fed back into a cold inlet)
# and a negative row (Pd's outlet order, which hvcc mode must not give).
CTLEXPR_LISTS=("$HARNESS/testdata/ctlexpr-cycle136/ctlvec-probes.txt" "$HARNESS/testdata/qexpr-cycle138/ctlvec-probes.txt")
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
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$SCRATCH_DIR/pdlang_ctlvec_ctlexpr" "${probes[@]}" "$@"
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

# sigexpr: hvcc's tests/test_signal_expr.py vectors, GATED, a leg of `full` (after ctlexpr).
# harness/control_vectors.py --suite signal_expr runs the supported vectors (SIGNAL_EXPR_SUPPORTED;
# those left out are SIGNAL_EXPR_LEFT_OUT) through pdlang's own expr parser and its per-sample
# lowering of hvcc's expr~ (crates/pdlang-codegen/src/lower/sigexpr.rs), with the same 7-column +
# ARM contract as ctlexpr, plus the probes of SIGEXPR_LISTS and a negative row (control expr's
# reversed outlet order, which expr~ must not give).
SIGEXPR_LISTS=("$HARNESS/testdata/sigexpr-cycle137/sigvec-probes.txt")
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
  python3 "$HARNESS/control_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$SCRATCH_DIR/pdlang_ctlvec_sigexpr" "${probes[@]}" "$@"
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

# expr_audio_check: a row's audio vs libpd, as plibpd.py prints it (its dB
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

# ctlexpr-pd: control `expr` in libpd / pdlang mode vs vanilla Pd, GATED, a leg of `full` (after
# sigexpr). hvcc's 47 tests/pd/control_expr patches (48 test methods, 47 run) and the p139 probes
# ($CTLEXPR_PD_PROBES) through harness/plibpd.py's print-trace compare (libpd 0.56-5 vs
# render-emit-ctx -fcompat=<mode>), each patch in a folder of its own; FAILS when a row listed
# line-exact in harness/baselines/ctlexpr-pd-<mode>.txt differs, a row listed `value` is below 90 dB
# by plibpd's by-value trace compare (Pd's console posts reported, not compared), a row errors, or a
# row is unlisted / missing (plibpd --trace-list). This leg, sigexpr-pd and fexpr-pd print a
# line-exact and a '>= 90 dB by value' count. It also FAILS when a row's audio vs libpd is not what
# harness/baselines/ctlexpr-pd-audio-<mode>.txt holds (expr_audio_check; CTLEXPR_PD_AUDIO replaces
# the list, for testing the check); control expr has no signal output, so every row is held silent
# on both sides.
CTLEXPR_PD_PROBES="$HARNESS/testdata/pdctlexpr-cycle139/probes"
ctlexpr_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows f s n nx nv
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  local src="${HVCC_CONTROL%/control}/control_expr"
  for mode in libpd pdlang; do
    w="$SCRATCH_DIR/pdlang_ctlexpr_pd/$mode"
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
    # each row's audio vs libpd as held in harness/baselines/ctlexpr-pd-audio-<mode>.txt.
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

# sigexpr-pd: `expr~` in libpd / pdlang mode vs vanilla Pd, GATED, a leg of `full` (after
# ctlexpr-pd). hvcc's tests/pd/signal_expr patches (52 .pd files: 50 test patches + the abstractions
# t_delays.pd / t_delays_long.pd, copied beside each patch; test-var-types.pd is left out: hvcc's test
# skips it and its hvcc receiver probe crashes, so plibpd cannot drive it) and the p141 probes
# ($SIGEXPR_PD_PROBES) through harness/plibpd.py's print-trace compare, each patch in a folder of its
# own; FAILS when a row listed line-exact in harness/baselines/sigexpr-pd-<mode>.txt differs, a row
# errors, or a row is unlisted / missing. test_signal_expr.py has 50 test methods
# (test_complex_expr2 commented out, test_var_types skipped: 48 run); the count below is of those 48
# patches (test-add.pd, which no method reads, is a row but not counted).
# No row has a dac~ (each prints snapshot~ samples), so each row's copy gets an audio tap
# ($EXPRLEG_TAP: a dac~ on every top-level expr~ outlet, which changes no trace), and the leg FAILS
# when a row's audio vs libpd is not what harness/baselines/sigexpr-pd-audio-<mode>.txt holds
# (expr_audio_check; SIGEXPR_PD_AUDIO replaces the list, for testing the check).
SIGEXPR_PD_PROBES="$HARNESS/testdata/pdsigexpr-cycle141/probes"
EXPRLEG_TAP="$HARNESS/testdata/exprleg-cycle145/tap.py"
sigexpr_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows f s n nx nv
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  local src="${HVCC_CONTROL%/control}/signal_expr"
  n=$(ls "$src"/*.pd | wc -l)
  [ "$n" -eq 52 ] || fail "sigexpr-pd: $n .pd files in $src, want hvcc's 52"
  for mode in libpd pdlang; do
    w="$SCRATCH_DIR/pdlang_sigexpr_pd/$mode"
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
    # each row's tapped audio vs libpd as held in harness/baselines/sigexpr-pd-audio-<mode>.txt.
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

# fexpr-pd: `fexpr~` in libpd / pdlang mode vs vanilla Pd, GATED, a leg of `full` (after
# sigexpr-pd). hvcc has no fexpr~, so the rows are probes: the p142 probes ($FEXPR_PD_PROBES, each in a
# folder of its own; no receiver, so plibpd runs no hvcc probe) and the p143 / p144 probes
# ($FEXPR_PD_MORE), through harness/plibpd.py's print-trace and audio compare; FAILS when a row listed
# line-exact in harness/baselines/fexpr-pd-<mode>.txt differs, a row errors, a row is unlisted /
# missing, or a row's audio is not inf dB vs libpd.
FEXPR_PD_PROBES="$HARNESS/testdata/pdfexpr-cycle142/probes"
# The p143 probes Pd accepts and the p144 probes (inlet 1 typed by `$y`), under harness/testdata/.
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
    w="$SCRATCH_DIR/pdlang_fexpr_pd/$mode"
    mkdir -p "$w"
    rows="$w/rows.txt"
    : > "$rows"
    n=0
    for f in "$FEXPR_PD_PROBES"/*/*.pd; do echo "$f" >> "$rows"; n=$((n + 1)); done
    [ "$n" -ge 7 ] || fail "fexpr-pd: $n p142 probes in $FEXPR_PD_PROBES, want at least 7"
    for f in $FEXPR_PD_MORE; do
      [ -f "$HARNESS/testdata/$f/${f##*/}.pd" ] || fail "fexpr-pd: no probe $HARNESS/testdata/$f/${f##*/}.pd"
      echo "$HARNESS/testdata/$f/${f##*/}.pd" >> "$rows"; n=$((n + 1))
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
    # Every row's audio inf dB vs libpd (a trace of 34 snapshots can miss a block-start difference).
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

# tabsig-pd: GATED, a leg of `full` after fexpr-pd. Pd's table signal objects in libpd / pdlang mode
# vs libpd: every probe (one folder per row) of the eight probe dirs below goes through
# harness/plibpd.py and must be audible and inf dB vs libpd in both pd modes; hvcc mode lowers only
# `tabplay~` as Pd's class, so only the p149 / p150 rows have an hvcc pass (the 12 not in TABPLAY_HV_SKIP:
# audible, >= 90 dB, p150 traces line-exact). Each dir has a floor on its row count and an env var that replaces it:
#   p146  TABSIG_PD_PROBES        (>= 8)  tabread~ / tabread4~ over a read-only table
#   p147  TABWRITE_PD_PROBES      (>= 8)  a message-driven tabwrite~ (loadbang, metro, host receive ->
#                                         sel, onset, past the end, stop, an `#A` array, no reader) and
#                                         its tabread~ / tabread4~ readers
#   p148  TABOSC_PD_PROBES        (>= 6)  tabosc4~ at a float or swept frequency over read-only and
#                                         tabwrite~-written tables
#   p149  TABPLAY_PD_PROBES       (>= 6)  tabplay~ driven by bang / float / list / stop (loadbang, metro,
#                                         host receive -> sel) over read-only and tabwrite~-written tables
#   p150  TABPLAYDONE_PD_PROBES   (>= 6)  tabplay~'s right (done) outlet into a print, a counter, a delay
#                                         and its own inlet; `stop` and an onset past the end (no bang);
#                                         delread~ order with table readers as delwrite~ sources
#   p151  TABOSCPHASE_PD_PROBES   (>= 6)  tabosc4~'s phase inlet (Pd's tabosc4_tilde_ft1) from loadbang,
#                                         a metro hard sync, a host receive, out-of-range phases, two in
#                                         one tick, a tabplay~ done outlet, a written table and a list
#   p152  TABOSCWRITTEN_PD_PROBES (>= 6)  a float tabosc4~ frequency (loadbang, metro, host receive,
#                                         `line`, with the phase inlet, beside a tabread4~) over a
#                                         readers-first tabwrite~-written table
#   p153  TABOSCMARK_PD_PROBES    (>= 4)  a user's own `sig~ 0` created last into a tabosc4~ (over a
#                                         written and a read-only table, beside an inserted one)
# The p150-p153 rows' print traces must also be line-exact vs libpd.
TABSIG_PD_PROBES="${TABSIG_PD_PROBES:-$HARNESS/testdata/tabsig-cycle146/probes}"
TABWRITE_PD_PROBES="${TABWRITE_PD_PROBES:-$HARNESS/testdata/tabwrite-cycle147/probes}"
TABOSC_PD_PROBES="${TABOSC_PD_PROBES:-$HARNESS/testdata/tabosc-cycle148/probes}"
TABPLAY_PD_PROBES="${TABPLAY_PD_PROBES:-$HARNESS/testdata/tabplay-cycle149/probes}"
TABPLAYDONE_PD_PROBES="${TABPLAYDONE_PD_PROBES:-$HARNESS/testdata/tabplaydone-cycle150/probes}"
TABOSCPHASE_PD_PROBES="${TABOSCPHASE_PD_PROBES:-$HARNESS/testdata/taboscphase-cycle151/probes}"
TABOSCWRITTEN_PD_PROBES="${TABOSCWRITTEN_PD_PROBES:-$HARNESS/testdata/taboscwritten-cycle152/probes}"
TABOSCMARK_PD_PROBES="${TABOSCMARK_PD_PROBES:-$HARNESS/testdata/taboscmark-cycle153/probes}"
TABPLAY_HV_SKIP="p149f_default p150f_written p150g_delorder p150h_delorder2 p150i_tpdel p150j_nosig"
tabsig_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows f n n6 n7 n8 n9 n10 n11 n12 n13 na nt nt11 nt12 nt13
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  for mode in libpd pdlang; do
    w="$SCRATCH_DIR/pdlang_tabsig_pd/$mode"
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
  # hvcc mode lowers `tabplay~` as Pd's class (a vanilla row of docs/DESIGN-compat.md), so the p149 / p150 rows are
  # judged against libpd in hvcc mode too, over the rows hvcc mode lowers: audible, >= 90 dB, each p150 trace
  # line-exact. TABPLAY_HV_SKIP names the rows left out, none for a `tabplay~` cause: hvcc's size-less `table` has 0
  # points where Pd's has 100 (p149f); the table is written from `osc~`, whose hvcc kernel is not Pd's (p150f);
  # `delread~ ... 0` ms is refused in hvcc mode (p150g, p150h, p150i); the hvcc queue route lowers no `threshold~`
  # (p150j).
  w="$SCRATCH_DIR/pdlang_tabsig_pd/hvcc"
  mkdir -p "$w"
  rows="$w/rows.txt"
  : > "$rows"
  n9=0
  n10=0
  for f in "$TABPLAY_PD_PROBES"/*/*.pd; do
    case " $TABPLAY_HV_SKIP " in *" $(basename "$(dirname "$f")") "*) continue ;; esac
    [ -f "$f" ] && { echo "$f" >> "$rows"; n9=$((n9 + 1)); }
  done
  for f in "$TABPLAYDONE_PD_PROBES"/*/*.pd; do
    case " $TABPLAY_HV_SKIP " in *" $(basename "$(dirname "$f")") "*) continue ;; esac
    [ -f "$f" ] && { echo "$f" >> "$rows"; n10=$((n10 + 1)); }
  done
  n=$((n9 + n10))
  [ "$n" -eq 12 ] || fail "tabsig-pd (hvcc): $n tabplay~ probes ($n9 p149 + $n10 p150), want 12"
  say "tabsig-pd (hvcc): harness/plibpd.py ($n9 p149 + $n10 p150 tabplay~ probes, each audible and >= 90 dB vs libpd)"
  python3 "$HARNESS/plibpd.py" --mode hvcc --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 \
    > "$w/plibpd.log" 2>&1
  rc=$?
  grep -E "^p14[9]|^p150|^plibpd \(" "$w/plibpd.log"
  na=$(awk '/^p(149|150)/ && $3 == "audible" && ($2 == "inf" || $2 + 0 >= 90) { c++ } END { print c + 0 }' "$w/plibpd.log")
  nt=$(grep -cE "^p150[^ ]* +[0-9.inf]+ audible +([0-9]+)/[0-9]+ same " "$w/plibpd.log")
  echo "tabsig-pd (hvcc): p149 / p150 probes audible and >= 90 dB vs libpd: $na of $n"
  echo "tabsig-pd (hvcc): p150 probes with a line-exact trace vs libpd: $nt of $n10"
  [ $rc -eq 0 ] || fail "tabsig-pd (hvcc): plibpd.py failed (rc=$rc, $w/plibpd.log)"
  [ "$na" -eq "$n" ] || { grep -E "^p(149|150)" "$w/plibpd.log"; \
    fail "tabsig-pd (hvcc): $((n - na)) probe(s) not audible and >= 90 dB vs libpd ($w/plibpd.log)"; }
  [ "$nt" -eq "$n10" ] || fail "tabsig-pd (hvcc): $((n10 - nt)) p150 probe(s) without a line-exact trace ($w/plibpd.log)"
  echo "tabsig-pd wall time: $(( $(date +%s) - t0 )) s"
  echo "tabsig-pd: PASS (every p146 tabread~ / tabread4~, p147 tabwrite~, p148 tabosc4~, p149 tabplay~, p150 tabplay~ done-outlet / delread~-order, p151 tabosc4~ phase-inlet, p152 tabosc4~ float-over-written-table and p153 tabosc4~ user-sig~-0 probe audible and inf dB vs libpd in libpd and pdlang mode, p150, p151, p152 and p153 traces line-exact; the 12 hvcc-mode p149 / p150 tabplay~ probes audible and >= 90 dB vs libpd, the 5 p150 traces line-exact)"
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

# tabsig-hv: GATED, a leg of `full` after tabsig-pd. hvcc-mode `tabread~` / `tabread4~` (hvcc's
# libs/pd graphs over a table nothing writes), `tabwrite~` and the readers over the table it writes,
# `tabosc4~` (libs/pd/tabosc4~.pd), vs mainline hvcc's C: harness/sweep.py (which passes -fcompat=hvcc
# itself) over harness/rows-tabsig-hv.txt (TABSIG_HV_ROWS overrides the file), native and wasm, N=1 /
# emcc N=1. Fails when sweep fails, when fewer than 44 rows ran, or when any row's natM / natC / wasmM / wasmC
# score is below 90 dB.
TABSIG_HV_ROWS="${TABSIG_HV_ROWS:-$HARNESS/rows-tabsig-hv.txt}"
tabsig_hv_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc w
  t0=$(date +%s)
  w="$SCRATCH_DIR/pdlang_tabsig_hv"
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
sys.exit(0 if len(rows) >= 44 and not bad else 1)
' "$w/rows.json" || fail "tabsig-hv: fewer than 44 rows or a score below 90 dB ($w/rows.json)"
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

# vanobj-pd: GATED, a leg of `full` after tabsig-hv. Vanilla Pd objects in libpd / pdlang mode vs
# libpd: every probe of each probe dir (one folder per row, its main file <row>/<row>.pd; a folder
# may hold the row's abstractions; VANOBJ_PD_PROBES, a space-separated list of dirs, overrides them)
# goes through harness/plibpd.py and must be audible, inf dB vs libpd and line-exact in its print
# trace in both pd modes, with at least 8 rows per prefix. hvcc mode keeps its refusals and has no
# row here. The prefixes (all driven from loadbang, metro and host `[r]` chains unless noted):
#   p154  `value` / `v`: one name across sub-patches and abstractions, `$0-` names per instance, a
#         bang before any set (0), a float from `[s]` and a `;` part in Pd's bind order, lists
#   p155  `switch~` without reblocking: off at load, on / off, a sub-patch control `inlet`, a bang
#         while off, two instances of one abstraction switched differently, two outlet~s, the root
#   p157  the reading `array` subcommands (`define`, `size`, `sum`, `get`, `max`, `min`) over an
#         `#X array` with saved contents, a `table` and an `array define`; onset / count in and out
#         of range; a 64-point table's vectorised double sum
#   p158  tables written at run time (control `tabwrite`, `array set` with an onset and a list cut
#         at the end) read by `tabread` and `array size`; Pd's index clamps (negative, past the end,
#         a fraction, +-1e10; NaN only in the unit tests); `#A` contents; a `table` without a size
#   p159  `array sum` / `get` / `max` / `min` over a run-time-written table: run-time onsets
#         (negative, past the end) and counts, a range cut at the end, max / min ties (the first
#         index), libpd's vector sum order, a 1024-point table
#   p160  `tabread~` / `tabread4~` (no onset and a signal onset) over a run-time-written table
#   p161  `tabosc4~` (float and signal frequency, phase messages) and `tabplay~` (bang, a float
#         start, a (start, length) list, its done outlet re-starting it) over a run-time-written
#         table; a write in the same tick as a start
#   p162  the control `tabread4` over read-only and run-time-written tables: indices below 1, at 1,
#         inside, at and past n - 2, negative, +-1e10, +-inf; tables under 4 points; two readers
#   p163  `array quantile` and `array random` (a `seed` message, beside a `random`) over read-only
#         and run-time-written tables
#   p166  a constant float into `array size` resizing its table (grow, shrink then grow, a size
#         below 1, fractions); the control readers and writers past the old end
#   p167  a constant `set NAME` re-targeting a control `tabread` / `tabread4` / `tabwrite` between
#         tables of different lengths and back
#   p169  a constant `set NAME` re-targeting a signal `tabread~` / `tabread4~` likewise
#   p170  a constant `set NAME` re-targeting a signal `tabwrite~` (the write length follows the
#         re-targeted table), read back by a `tabread~` of each table
#   p190  a constant `symbol NAME` into an `array` subcommand's table-name inlet re-targeting
#         `array size` / `sum` / `get` / `max` / `min` / `set` / `quantile` / `random`
#   p191  `tabread~` / `tabread4~` / `tabosc4~` over a table `array size` grows and shrinks at run
#         time (reads past the old end, lengths under 4, a `tabosc4~` running through the resize,
#         a written table read after a resize)
#   p193  run-time symbol values (docs/DESIGN-symbols.md S1 part 1): `symbol X` message boxes
#         chosen by a metro counter's `sel`, a `spigot` or a second metro, stored in `[symbol]`
#         cells (left and right inlet, Pd's float / anything / list methods, the empty symbol),
#         banged later, compared by `sel` (a made symbol equal to a constant takes its case, the
#         reject outlet passes it on, a float `sel`, `t b f`), passed between cells and through
#         `send`, printed
#   p194  run-time symbol values (docs/DESIGN-symbols.md S1 part 2): `t s` / `t a` of an id, a
#         bang, a float and a list; `pack` symbol slots (left, right, one slot, the initial
#         `symbol`); `$k` relays of a symbol message and of a list holding an id; a run-time
#         selector into `route`, `[symbol]`, `t b a` and print; `route` on a symbol message
#         (`route symbol`, a symbol `route` rejecting it, a float `route`); a one-argument
#         `sel`'s right inlet set by floats, constant symbols and ids
#   p195  read-only `text` (docs/DESIGN-symbols.md S2 part 1): `text define -k` contents of
#         several line shapes (`;` / `,` ends, an empty line, an unterminated last line) read
#         by `text get` at run-time and constant line numbers (whole lines, out of range lines,
#         field arguments and the field number / count inlets), `text size` (bang and float,
#         an empty text), `text d`, `click` / `close`, the pointer into `print`, a note-name
#         table (an ELSE pattern) and the lines' symbols relayed through `$k`, `t a` and `route`
#   p196  read-only `text`'s whole-text clients (docs/DESIGN-symbols.md S2 part 2): `text tolist`
#         (`;` / `,` as `\;` / `\,`, an empty and a one-symbol text); `text search` at constant and
#         run-time keys (`=`, `>`, `<`, `near`, two keys, a symbol key from `pack s f`, `range`
#         constant and run-time); `text sequence` without `-g` (`line`, `step`, `bang`, `stop`,
#         `args`, a `,` line, run-time `line $1`), with `-g` (receivers in bus order, waits) and
#         `-w sym` / `-w n`; a note-name lookup by `text search` + `text get` (an ELSE pattern)
#   p197  `makefilename` over finite input sets (docs/DESIGN-symbols.md S5 part 1): ELSE chrono's
#         clock digits (`%.2d` of `% 60` / `div 60`, `%.3d` of `mod 1000`), colour bytes (`%02x`,
#         `0x%X`, `%#o`), constant floats, symbols and bangs into every conversion kind and a plain
#         format, a made symbol taking a constant's `sel` case, a `%s` chain over ids, `%s-sr` of a
#         `[symbol]` cell into `t s` / `pack s` / `$1` / `route`, negative and fractional inputs
#         (`%+d`, `%03d|`, `%u`), empty strings (`%.0d`), a run-time id into number conversions
#   p198  the send-name switches and `makefilename`'s `set` (docs/DESIGN-symbols.md S5 part 2a): a
#         nameless `[s]`'s right inlet over a `makefilename` domain, constant symbols and a stored
#         `[symbol]` (a name no receive binds: silent), a `;` target `$1` / `$2` (several parts, `,`
#         messages, a run-time selector), a nameless `[v]`'s name inlet over named values and its own
#         cell, ELSE's `%s-$1` send name in an abstraction, `set` among constant `%d` and `%s` formats
#   p199  written `text` (docs/DESIGN-symbols.md S3): ELSE stack.pd's push / pop (`text insert` from a
#         `v` line number, `text get` gating `text delete` on `!= 2`), a deque of mixed shapes,
#         `text set` (whole line, field writes, past the end, a run-time line), `text delete` (a line,
#         -1), `text define`'s `clear`, a ring and a copy through `text get` -> writer chains, field
#         reads, run-time symbols written and read back into `sel`
#   p200  written `text` from message boxes and its readers (docs/DESIGN-symbols.md S4): `text define`'s
#         `set` / `addline` of lines ending in the symbol atom `;` / `,` (`\\\;` / `\\\,` in the file),
#         `$1` beside one, an ELSE-style queue and a `pack` store, a printed message holding one; `text
#         search` over a written text (`=`, `>`, `near`, a run-time symbol key, two keys, `range`), `text
#         get` with its field number and count from its inlets
#   p202  vanilla Pd's GUI and control aliases (`toggle` `hslider` `vslider` `my_numbox` `my_canvas` `rdb`
#         `radiobut` `radiobutton` `fswap`, a `page` sub-canvas), bare and with saved records (the init flag
#         included), and bare `tgl` `hsl` `vsl` `nbx` `hradio` `vradio` boxes (Pd's defaults), from message
#         boxes, host floats and bangs, values past a slider's range or a radio's last cell
#   p205  a run-time table name into an `array` subcommand's name inlet (docs/DESIGN-symbols.md S5
#         part 2b): `makefilename` ids over a counter (and a `[symbol]` box through `t a`) into
#         `array size` / `sum` / `get` / `max` / `min` / `set` / `quantile` / `random`, one id naming
#         no table (Pd's "array: couldn't find named array" line), a constant `symbol` beside the ids
#   p206  a run-time text name into a `text` client's name inlet (docs/DESIGN-symbols.md S5 part 2b):
#         `makefilename` ids over a counter (and a `[symbol]` box through `t a`) into `text size` /
#         `get` / `tolist` / `search` / `set` / `insert` / `delete`, one id naming no text (Pd's "text:
#         couldn't find text buffer" line), a constant `symbol` beside the ids, two clients of one name
#   p207  the fed-name ordering trap: a run-time name switch (a counter-driven
#         `makefilename` naming a `send`, a `;` target, a nameless `value`, or a `text` client's name
#         inlet) together with a `text` client or a `makefilename` in one patch -- a constant-named
#         `text insert` / `set` / `size` / `delete` beside the switch, and a run-time text name beside a
#         written text; all must lower (the insert's line shift once opened the makefilename domain)
#   p235  the signal `log~` (no argument, a base 2 / 10 / 0.5 / 1 / 0 / -3 / near 1 / huge / denormal, a base
#         sent to the right inlet by a message at load and by a metro counter, a `sig~` or a ramp into the
#         right inlet with bases above 1, equal to 1, below 1 and at most 0), over a ramp through zero and
#         negatives, `log~` into `log~`, huge and tiny inputs, two `log~` on one input
#   p236  the signal `slop~` (no argument and five zeros; a plain low-pass over a square wave, noise and a step;
#         each of the five inlets set by a creation argument, by a float message every 90 ms and by a signal
#         (`phasor~`, `line~`, `sig~`); the positive and the negative slew branches alone and together; a
#         frequency whose increment passes 1 and negative frequencies and limits; huge and tiny inputs
#         (the block-end flush); two `slop~` in series; a float into the left inlet; a float into an inlet that
#         has a signal), and the fan-in of three `slop~` and of three `log~` outputs into one inlet (Pd's DSP order)
#   p237  the `vu` meter (a bare `vu`, a bang before any input, floats of both signs and of rounding cases and of
#         the int range into each inlet, the two inlets interleaved, a denormal and an infinity ignored, a 12-atom
#         record, an `empty` receive name and a receive name fed by a `send`, a `vu` between `f` and `+`, three `vu`
#         in one patch, and a `vu` inside an abstraction with `$0` in its receive name)
#   p238  `samplerate~` (banged from loadbang, from a message box by a host event and from a step counter; its output
#         as a value: `/ 1000` into a print and a `sig~`, `* 0.001` into a `line~`, a `f` right inlet, an `expr` and a
#         `makefilename`; several in one patch; in an abstraction, a `pd` sub-patch and nested sub-patches; behind
#         `t b b`, `spigot` and `select`; with an argument list; under a `block~` / `switch~` whose up-sampling is 1,
#         2, 4 or whose down-sampling is 2, 4, in its own canvas and in owner canvases)
#   p239  `tabreceive~` over a read-only table (64, 16, 100 and 200 points, a `table` of zeros beside an `#X array`, two
#         `tabreceive~` of one table, a `tabread~` of the same table, no argument, a `$0-` table in an abstraction, a
#         `pd` sub-patch, `env~` and `snapshot~` readers, a host float into the gain, three tables summed)
#   p240  `tabsend~` over a table only `tabreceive~` reads, the sender before and after the receiver in Pd's DSP order (64,
#         16 and 200 points, samples Pd flushes to 0 above 2^65 and below 2^-63, two receivers of one table, a sender
#         nothing reads and a nameless one, a `$0-` table in an abstraction of each order, `env~` and `snapshot~` readers, a
#         host float into the sender's input, a sender with no input, a sender in a `pd` sub-patch)
#   p241  the signal `pow~` and Pd's guard (`0 ^ negative` and a negative base to a non-integer exponent are 0): a zero
#         base against negative exponents, a ramp over [-1, 1) to integer and to fractional exponents, a base ramp
#         against an exponent ramp over [-3, 3), a positive base, a bare `pow~` and an unconnected left inlet, a float
#         message into the exponent inlet at load and every 40 ms, `*~` / `+~` chains, exponents of magnitude 2^31 and
#         more with a negative base, tiny exponents, a base of +0 and -0, `pow~ 0.5`, a `sig~` exponent
#   p245  `bag` (control, every step from a metro): a float added with the right inlet's velocity and read by bang,
#         the first match removed at velocity 0 (a miss does nothing), duplicates removed and counted one by one,
#         `bag -u` (a duplicate bangs the right outlet), `count`, `flush` and `clear`, `unique 1` mid-stream with
#         duplicates already in, a bang feeding a `delay` and a `pipe`, lists (`x v` sets the velocity from atom 1),
#         two bags in a chain, a fraction / negative / zero velocity, `-0` equal to 0, one element through a fan-out
#         before the next
#   p246  `lop~` with a signal on its cutoff inlet (Pd's per-sample coefficient): a constant, swept, negative, zero,
#         above-Nyquist and noise cutoff, a creation argument and none, noise through a swept cutoff, two in series,
#         a float beside the signal edge (ignored), a cutoff that changes on a tick edge, mid-tick and by message,
#         the block-end flush, a float into the input inlet
#   p247  `bang~` (Pd's per-tick bang, a control message at each tick start after the first): one line per tick, a
#         loadbang line before the first, a bang into a `snapshot~` and a `tabwrite~` (the last sample of the tick
#         before, the tick after), two `bang~` (the last created first), with an `env~` and a `threshold~` created in
#         either order, into `del 0` and `del 1`, with a host bang at a block start, a `t b b` chain, a fan-out, a
#         message box
#   p258  `vsnapshot~` (the previous tick's block read at the message's own offset in its tick): a loadbang bang
#         (0), `metro 1` and `metro 0.75`, three `del`s at fractional samples, two bangs in one tick, a `snapshot~`
#         on the same bang, a host bang at a block start and into a `del`, a float beside the bang, two of them
#   p260  `print~` (nine console lines per armed tick: `label:` and eight rows of eight `%.4g  `, stamped with the
#         tick end, after every control line of the tick): a `del` bang, two bangs in one tick (one post), two ticks,
#         the float 3 (three ticks), 2.7, a negative and 0.5, a float set over a count, no label (`print~`), `print~ 0`,
#         `print~ A B` and a 64-byte label, no signal (zeros), three `print~` in Pd's order, a control print before and
#         after, a host bang at a block start, and a block of the shapes `%.4g` is hard on (negative, -0, subnormal,
#         inf, nan, ...)
#   p274  a sub-patch's or abstraction's `inlet` / `outlet` objects at one x (Pd numbers the one later in the file
#         first): two and three outlets at one x, two inlets, a tie among distinct x on both sides, `inlet~` /
#         `outlet~` beside `inlet` / `outlet`, a nested sub-patch, an abstraction file, an unconnected let in the
#         tie, a tie whose file order is not its y order
#   p275  `poly` (control, every step from a metro; voices in queue cells, at most 16): notes taking the vacant voice
#         freed longest ago (a never-used voice first), `poly 2 1` stealing the oldest voice (a flush, then the note),
#         `poly 2 0` dropping the extra note, the same pitch held twice and an off taking the older one, an off for a
#         pitch not held, `stop` in voice order, `clear` (silent, serials reset), `steal` mid-stream, a bare `poly`
#         (one voice), a list `x v`, the right inlet's velocity (a fraction, a negative one is an off), truncated
#         voice counts and a third creation argument, one outlet's fan-out before the next, `makenote` into a
#         stealing `poly`
#   p276  `delay` / `metro` / `timer` with a creation tempo and unit (`sec`, `min`, `msec`, `persec`, `permin`,
#         `permsec`; from a loadbang): the unit's product / quotient, tempo 0, an amount <= 0, the right inlet in the
#         unit, a value that is not exact in binary32, a metro stepped through a counter, a timer's two inlets, two
#         units in one tick, the static schedule
#   p277  the same clocks started by a HOST message (an `[r]` the host sends to, events at block starts): a float
#         and a bang into a delay's left inlet, the right inlet then a bang, a re-arm before the firing (a bang and
#         a float), `stop` before it fires, a float 1 / 0 / 3 into a metro, its right inlet changing the period, a
#         timer's left and right bangs, a row with no print and no `[r pin]`
#   p279  `list prepend <atoms>` (the creation atoms are the stored list): one, two and symbol atoms, none, a `stop`
#         atom, the seven message shapes from the host (`3 4`, `5`, `bang`, `symbol hi`, `foo 2`, `1 foo 2`, `foo`)
#         and from a loadbang (the static schedule and the queue's init target), a host float, the right inlet set
#         by a loadbang's message (a list, a symbol, a bang) with the left one fed from the host or the loadbang,
#         and the clone router written out by hand (`route` / `t a a a` and three `list prepend $1` abstractions)
#   p286  a table class inside a plain signal `pd` sub-patch (Pd runs a sub-patch as one box of its parent's sort, at its
#         `#N canvas` line; the reader runs before the writer in every row): a `tabwrite~` in a sub-patch read by `tabread~`
#         / `tabread4~` of the root over 64, 200 and 1000 points, a `tabread~` / `tabread4~` in a sub-patch with an
#         `outlet~` over a root writer's table, a writer fed through an `inlet~` and a reader indexed through one, both
#         in sub-patches, two readers of one table, a writer two sub-patches deep, a metro re-starting the writer, and a
#         `tabreceive~` of a read-only table in a sub-patch with signal lets
#   p287  two lifts: (A) a float into the main (signal) inlet 0 of `clip~` when no signal reaches it (a `sig~`): from a
#         loadbang in range, above and below the bounds and in J09's `clip~ 1 999999` shape, from the host (`[r pin]`
#         events), from both, with host floats into the bounds, from a `metro` counter; (B) a `tabreceive~` over a table
#         one message-driven top-level `tabwrite~` writes, the receiver sorted before the writer: 64, 200 and 1000
#         points, a `metro` re-starting the writer, two receivers, a `start 10` and a `stop`, a host bang re-starting it
#   p288  a `tabreceive~` over a table one `tabwrite~` writes, the receiver sorted before the writer, in a reblocked
#         `block~` canvas (512, 512 4, 256 2, a 1000-point table cut at 512, two receivers, two regions, a region beside a
#         root receiver) or a plain sub-patch, and the writer in the root or in a sub-patch (also two deep, and the Hann
#         window shape `loadbang -> bng -> samplerate~ -> / 512 -> osc~`); a `metro`, a `start` / `stop` and a host bang
#         re-starting the writer
#   p289  a table filled once at load by `[loadbang] -> [const V( -> [s NAME]` (Pd's array method `const`), read by a
#         root and a region `tabreceive~` (a table shorter than the block: zeros after it), `tabread~`, `tabread4~`; a bare
#         `const` (zeros), two sends, two chains of one value, the fill then written by a `tabwrite~`, and the corpus
#         patch I03's shape (a Hann table and a filled gain table read by one `block~ 512 4` canvas)
#   p290  three lifts: (A) a `tabread~` / `tabread4~` over a table one `tabwrite~` writes, the writer sorted BEFORE the
#         reader (root or sub-patch writer, `loadbang -> bng` chains, a dead second writer of the table, a `metro`, a
#         `start` / `stop`, a host bang, two readers, 1000 points); (B) a reblocked `block~ 512` canvas with no `outlet~`
#         whose `tabsend~` table nothing reads (the corpus patch J09's `pd fft`); (C) control boxes no source can fire
#         inside a live `block~ 256` canvas (atoms and a `tabread`, a `bng` -> `msg` -> `bng` chain)
#   p291  `f` / `float` / `i` / `int` fed from `loadbang` that reach a signal object on the static loadbang schedule:
#         `sig~`, `osc~` (frequency and phase), a `*~` right inlet, `line~`; a bang and a float, a creation argument
#         (`i 2.7` truncates), a negative fraction through `int`
#   p292  the same classes' semantics there: a right-inlet float stores without output, a left float replaces the
#         value, `[f]` / `[+ 1]` and `[i]` / `[+ 1]` counters, two messages into one box, `f` into `i`, one value to a
#         signal object and two prints, a control binop between them, a negative zero through `i`, one `f` into two
#         signal objects
#   p295  `sel` / `select`, `route`, `spigot` and `moses` fed from `loadbang` that reach a signal object on the static
#         loadbang schedule: `sig~`, an `osc~` inlet, a `*~` right inlet; matching and rejected floats, the thresholds
#   p296  the same classes' semantics there: a right inlet that sets the case, opens the gate or moves the threshold,
#         several cases, `sel 0` and -0, a fan-out of two classes, a list into a two-case `route`, a bang `route`
#         rejects, a chain through `f`, `moses`, `sel` and `spigot`
#   p297  a float into `delread~`'s delay-time inlet on every route: a loadbang message (a float, a list, `float 40`,
#         over a creation delay), a host receive (straight, through `* 2`, two floats in one block), a `metro` counter,
#         a `del`, a metro and a host receive into one reader
#   p298  Pd's delay rule (d_delay.c `sigdelread_float`): delay 0 with the writer and with the reader sorted first, a
#         negative delay, one past the line, the half-sample rounding, a reader in an abstraction, two readers of one
#         line, a reader-first reader stepped by a metro, a 1 ms metro (the last float of a tick wins), a 1000 ms line
#   p299  a `pipe` whose pending bound no rule proves, on the capped pool of 64 slots: `env~`- or host-fed, beside a
#         provable `pipe`, two capped boxes
#   p300  `$0` delay-line names in the root file: `delwrite~` / `delread~` / `vd~` at the root, in a sub-patch, beside an
#         abstraction's own `$0` line
#   p301  `tabreceive~` / `tabread~` / `tabread4~` / `tabosc4~` beside a delay line inside a sub-patch, no table writer
#   p302  `clip`, `mtof`, `ftom`, `dbtopow`, `dbtorms`, `powtodb`, `rmstodb`, `change` and `swap` fed from `loadbang` that
#         reach a signal object on the static loadbang schedule: `sig~`, an `osc~` frequency, a `*~` right inlet
#   p303  the same classes' semantics there: `clip` with lo above hi, its right inlets and a bang, the acoustics clamps
#         and floors, round trips, `change` dropping a repeat and a bang, `swap`'s right inlet and a bang, a chain of
#         the classes and a fan-out of two into one `sig~`
#   p304  Pd's DSP sort order where hvcc mode refuses a shape inside a sub-patch for hvcc's per-graph schedule: a
#         throw~ / catch~ beside a sub-patch delay line, inside it or at the root; signal sends of two names in one
#         sub-patch, an `s~` fed by a delay read, a root `s~` into a sub-patch `r~`; two queue snapshot~s in a
#         sub-patch; a sub-patch tabreceive~, catch~, and a throw~ and catch~ in two sub-patches
#   p305  a sub-patch box's connected signal outlets walked in outlet order (x, Pd's tie rule) beside a delay line:
#         the writer on outlet 0 or 1, ties in x, nested boxes, three outlets, five boxes of three, a control outlet
#         ranked among them, three throw~s of one catch~
#   p306  extra words after a send / receive name, which Pd never reads and the pd modes drop with an `extra-arguments`
#         warning: `s` / `send` / `r` / `receive` on the static schedule and on the run-time queue (a `del`, a `metro`
#         counter), beside an `@hv_param` receive, and the signal buses `throw~` / `r~` / `receive~`
#   p308  an unconnected, unnamed box with no effect without input beside a tone (`openpanel`, `key`, `pdcontrol`, `env~`,
#         `vu`, `hdl`, `nbx`, a Pd 0.56 `floatatom`, `print~`, `sigmund~`; beside the run-time queue too): the pd modes drop
#         one pdlang does not lower with a `dropped-box` warning
#   p310  a value GUI whose receive name has no in-patch sender fed by the host (`floatatom` with and without limits and
#         with a send name, `tgl` 0 / 1 / a nonzero value / a bang, `bng` a bang and a float) driving a signal object; a
#         `symbolatom` / `listbox` whose receive never fires
VANOBJ_PD_PROBES="${VANOBJ_PD_PROBES:-$HARNESS/testdata/value-cycle154/probes $HARNESS/testdata/switch-cycle155/probes $HARNESS/testdata/array-cycle157/probes $HARNESS/testdata/mtab-cycle158/probes $HARNESS/testdata/mtabrange-cycle159/probes $HARNESS/testdata/mtabsig-cycle160/probes $HARNESS/testdata/mtabosc-cycle161/probes $HARNESS/testdata/ctltr4-cycle162/probes $HARNESS/testdata/arrq-cycle163/probes $HARNESS/testdata/arrsize-cycle166/probes $HARNESS/testdata/tabset-cycle167/probes $HARNESS/testdata/sigset-cycle169/probes $HARNESS/testdata/tabwset-cycle170/probes $HARNESS/testdata/arrname-cycle190/probes $HARNESS/testdata/arrsizesig-cycle191/probes $HARNESS/testdata/symvalues-cycle193/probes $HARNESS/testdata/symvalues-cycle194/probes $HARNESS/testdata/text-cycle195/probes $HARNESS/testdata/text-cycle196/probes $HARNESS/testdata/mkfn-cycle197/probes $HARNESS/testdata/mkfn-cycle198/probes $HARNESS/testdata/text-cycle199/probes $HARNESS/testdata/text-cycle200/probes $HARNESS/testdata/guialias-cycle202/probes $HARNESS/testdata/tabname-cycle204/probes $HARNESS/testdata/arrname-cycle205/probes $HARNESS/testdata/textname-cycle206/probes $HARNESS/testdata/nametrap-cycle207/probes $HARNESS/testdata/tabsigname-cycle208/probes $HARNESS/testdata/tabwsetrt-cycle209/probes $HARNESS/testdata/tabwsetrt-narrow-cycle210/probes $HARNESS/testdata/text-cycle216/probes $HARNESS/testdata/logsig-cycle235/probes $HARNESS/testdata/slopsig-cycle236/probes $HARNESS/testdata/vu-cycle237/probes $HARNESS/testdata/samplerate-cycle238/probes $HARNESS/testdata/tabreceive-cycle239/probes $HARNESS/testdata/tabsend-cycle240/probes $HARNESS/testdata/powsig-cycle241/probes $HARNESS/testdata/bag-cycle245/probes $HARNESS/testdata/lopsig-cycle246/probes $HARNESS/testdata/bangtilde-cycle247/probes $HARNESS/testdata/vsnaptilde-cycle258/probes $HARNESS/testdata/printtilde-cycle260/probes $HARNESS/testdata/letorder-cycle269/probes $HARNESS/testdata/poly-cycle273/probes $HARNESS/testdata/units-cycle274/probes $HARNESS/testdata/units-cycle275/probes $HARNESS/testdata/listprep-cl0/probes $HARNESS/testdata/subtab-cycle281/probes $HARNESS/testdata/clipctl-cycle282/probes $HARNESS/testdata/hannreblock-cycle283/probes $HARNESS/testdata/bandlimited-cycle284/probes $HARNESS/testdata/simvalue-cycle285/probes $HARNESS/testdata/delreadtime-cycle286/probes}"
vanobj_pd_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc mode w rows d f r n na nt p pn pa pt prefixes pre
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  for mode in libpd pdlang; do
    w="$SCRATCH_DIR/pdlang_vanobj_pd/$mode"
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
    # the probe prefixes (`p154`, ...): every leading `p<digits>` of a probe file in $VANOBJ_PD_PROBES, so a new
    # probe dir is counted without a list to edit
    prefixes=$(sed 's|.*/||; s|^\(p[0-9]*\).*|\1|' "$rows" | sort -u | tr '\n' ' ')
    prefixes=${prefixes% }
    [ -n "$prefixes" ] || fail "vanobj-pd: no probe in $VANOBJ_PD_PROBES"
    pre="^(${prefixes// /|})"
    for p in $prefixes; do
      pn=$(grep -c "/$p[^/]*\.pd\$" "$rows")
      [ "$pn" -ge 8 ] || fail "vanobj-pd: $pn $p probes in $VANOBJ_PD_PROBES, want at least 8"
    done
    say "vanobj-pd ($mode): harness/plibpd.py ($n ${prefixes// / / } probes, each inf dB vs libpd with a line-exact trace)"
    python3 "$HARNESS/plibpd.py" --mode "$mode" --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 \
      > "$w/plibpd.log" 2>&1
    rc=$?
    grep -E "$pre|^plibpd \(" "$w/plibpd.log"
    na=$(grep -cE "$pre[^ ]* +inf audible " "$w/plibpd.log")
    nt=$(grep -cE "$pre[^ ]* +inf audible +([0-9]+)/\2 same " "$w/plibpd.log")
    for p in $prefixes; do
      pn=$(grep -c "/$p[^/]*\.pd\$" "$rows")
      pa=$(grep -cE "^$p[^ ]* +inf audible " "$w/plibpd.log")
      pt=$(grep -cE "^$p[^ ]* +inf audible +([0-9]+)/\1 same " "$w/plibpd.log")
      echo "vanobj-pd ($mode): $p probes audible and inf dB vs libpd: $pa of $pn; with a line-exact trace: $pt of $pn"
    done
    echo "vanobj-pd ($mode): probes audible and inf dB vs libpd: $na of $n"
    echo "vanobj-pd ($mode): probes with a line-exact trace vs libpd: $nt of $n"
    [ $rc -eq 0 ] || fail "vanobj-pd ($mode): plibpd.py failed (rc=$rc, $w/plibpd.log)"
    [ "$na" -eq "$n" ] || { grep -E "$pre" "$w/plibpd.log" | grep -vE "$pre[^ ]* +inf audible "; \
      fail "vanobj-pd ($mode): $((n - na)) probe(s) not audible at inf dB vs libpd ($w/plibpd.log)"; }
    [ "$nt" -eq "$n" ] || fail "vanobj-pd ($mode): $((n - nt)) probe(s) without a line-exact trace ($w/plibpd.log)"
  done
  echo "vanobj-pd wall time: $(( $(date +%s) - t0 )) s"
  echo "vanobj-pd: PASS (every probe audible, inf dB vs libpd and line-exact in its print trace in libpd and pdlang mode, at least 8 per prefix; the prefixes counted, from the probe files: $prefixes)"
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

# blockunit-pd: GATED, a leg of `full` after vanobj-pd. The block units (`fft~`, `ifft~`, `rfft~`, `rifft~`, `framp~`:
# lower/unit.rs) in libpd / pdlang mode vs libpd. Every probe of $BLOCKUNIT_PD_PROBES (one folder per row, its main file <row>/<row>.pd, a host
# event list beside it as <row>.events.txt) goes through harness/plibpd.py and must be audible with a line-exact print
# trace, at least 8 rows per prefix, and each row's dB vs libpd must be at least $BLOCKUNIT_PD_BAR (120) and not below
# the dB harness/baselines/blockunit-pd-<mode>.txt holds for it (`inf` held means inf). vanobj-pd's bar (inf dB) does
# not fit: pdlang mode's kernel computes in binary32 (the deviation `fft-float`, docs/DESIGN-compat.md), and a
# binary64 kernel that is not Ooura's own differs from libpd's in an ulp of results that cancel to near zero.
# BLOCKUNIT_PD_PROBES (a space-separated list of dirs) and BLOCKUNIT_PD_BASELINES (the directory of the lists) replace
# the defaults, for testing the check. hvcc mode keeps its refusal and has no row here. The prefix:
#   p243  fft~ / ifft~ over the 64-point tick: a sine between bins, fft -> ifft (gain 1/64), a signal in the imaginary
#         inlet, the inverse of a ramp and a sine spectrum, a Hann-windowed sine, both outlets on both channels, the
#         tap (an osc~ into the unit and the dac~), two units in series (levels 0 and 1), the unit inside a
#         delwrite~ / delread~ loop of 128 samples, a sig~ constant, a host message ([r fq]) and a metro driving the
#         osc~ frequency into the unit, and a float (a message box) on the left inlet
#   p244  rfft~ / rifft~ / framp~: the half spectrum of a sine, rfft~ -> rifft~ (gain 1/64), the inverse of a ramp and a
#         sine half spectrum, the packed layout at bin 0 and bin 32, framp~ of an rfft~ (both outlets), of a faint
#         spectrum (both sides of its `pow > 1e-19` test), of silence and of two oscillators, a spectral gain, a signal
#         in the imaginary inlet, the pair inside a delwrite~ / delread~ loop of 128 samples, a host message into the
#         osc~ frequency and a float on rifft~'s left inlet
#   p280  reblocked canvases (`block~ N [overlap]` in a sub-patch: lower/unit/region.rs): a non-aligned osc~ through
#         `block~ 256`, `1024` and `128` (the output N - 64 frames late), an osc~ and a phasor~ inside (state advancing N
#         a run), `block~ 512 2`, `512 4` and `256 4` (overlap-add), two regions in series, two inlet~ and two outlet~,
#         the region beside the direct osc~ on the other channel (the tap), a plain sub-patch inside the region and the
#         region as an abstraction
#   p283  the transforms over a reblocked canvas's block length (`fft~` / `ifft~` / `rfft~` / `rifft~` inside a `block~ N
#         [overlap]` sub-patch: the inner graph cut around them, lower/unit/region.rs): rfft~ -> rifft~ (gain 1 / N) of a
#         non-aligned osc~ at N = 512, 128 and 2048 (the output N - 64 frames late), `block~ 1024 4`, a spectral gain, the
#         packed half spectrum straight to two outlet~s, fft~ -> ifft~ with a sig~ 0 imaginary input, two pairs in series, a
#         noise~ read by the transform and directly (the tap), the region beside the direct osc~ and an outer 64-point
#         rfft~ -> rifft~, and `block~ 512 2` with fft~ -> ifft~
#   p284  `sqrt~`, `clip~`, `framp~` and `tabreceive~` over a reblocked canvas's block length: `sqrt~` of a squared signal
#         and of one with negative samples, `clip~ -0.5 0.5` of a loud oscillator and `clip~` with no argument, `rfft~ ->
#         framp~` at `block~ 512` and `1024 2` (frequency and amplitude out), `framp~` into `rifft~`, a 512-point Hann
#         table at `block~ 512` and `1024` (zeros after its points), a table of 100 points at `block~ 256`, a `tabreceive~`
#         with no argument, and a region beside a plain 64-sample canvas each holding a `tabreceive~` of one table
#   p285  `expr~` and `tabsend~` over a reblocked canvas's block length: `expr~ 50 + 20 * log($v1)/log(10)` of a squared
#         signal then `max~ 0` at `block~ 512`, two and three `$v` inlets, `block~ 1024 2` and `512 4`, a constant
#         expression, a `;`-separated box with two outlets, a comparison with `abs`; a region's `inlet~ -> tabsend~` and
#         `tabreceive~` of one table with the receiver sorted before and after the sender (the previous window's samples
#         and the window's own), a table of 100 points in a block of 256, `block~ 512 2`, a table longer than the block,
#         two receivers on both sides of the sender, and a sample `tabsend~` flushes to 0
#   p307  signal -> control objects and `vd~` in a cut tick (`env~`, `threshold~`, `snapshot~` beside and after a region)
#   p309  what a reblocked canvas takes from load time (lower/unit/loadfix.rs): an argument-less `block~` a loadbang sets
#         (overlap 1 and 4, through `s` / `r` and a `;` message), a load-time float into an argument-less `*~` and into
#         `*~ 0.9` / `+~`, `tabsend~` / `tabreceive~` in a set-at-load canvas, the phase vocoder's load chain around
#         `rfft~ -> rifft~`; and `rsqrt~` / `q8_rsqrt~` / `q8_sqrt~` in a region
BLOCKUNIT_PD_PROBES="${BLOCKUNIT_PD_PROBES:-$HARNESS/testdata/blockunit-cycle243/probes $HARNESS/testdata/blockunit-cycle277/probes $HARNESS/testdata/blockunit-cycle278/probes $HARNESS/testdata/blockunit-cycle279/probes $HARNESS/testdata/blockunit-cycle280/probes}"
BLOCKUNIT_PD_BASELINES="${BLOCKUNIT_PD_BASELINES:-$HARNESS/baselines}"
BLOCKUNIT_PD_BAR="${BLOCKUNIT_PD_BAR:-120}"

# pd_leg_check LEG MODE PLIBPD-LOG ROWS-FILE HELD-LIST BAR: each row of ROWS-FILE (named by its .pd's folder) against
# plibpd's line of it (`<row> <dB|inf> audible <n>/<n> same ...`) and HELD-LIST (`<row> <dB|inf>`, `#` comments). A
# row fails when it is missing, unlisted, not audible, has no line-exact trace, is below BAR dB, or is below its held dB
# (held `inf`: not inf); a row above its held dB is reported as improved. Prints the counts, each line led by the leg's
# name LEG (blockunit-pd, externals-pd); exit 1 on a failure.
pd_leg_check () {
  local r
  : > "$3.names"
  while read -r r; do basename "$(dirname "$r")" >> "$3.names"; done < "$4"
  awk -v leg="$1" -v mode="$2" -v list="$5" -v names="$3.names" -v bar="$6" '
    BEGIN {
      while ((getline l < list) > 0) { sub(/#.*/, "", l); if (split(l, f, " ") >= 2) held[f[1]] = f[2] }
      while ((getline l < names) > 0) { order[++m] = l; want[l] = 1 }
    }
    ($1 in want) && NF >= 5 && !($1 in seen) { seen[$1] = 1; db[$1] = $2; st[$1] = $3; tr[$1] = $4; sm[$1] = $5 }
    END {
      bad = 0; ninf = 0; nhold = 0
      for (i = 1; i <= m; i++) {
        r = order[i]
        if (!(r in seen)) { print leg " (" mode "): MISSING " r; bad++; continue }
        if (!(r in held)) { print leg " (" mode "): UNLISTED " r " " db[r]; bad++; continue }
        c = db[r]; h = held[r]
        if (st[r] != "audible" || (c != "inf" && c !~ /^[0-9][0-9.]*$/)) {
          print leg " (" mode "): NOT AUDIBLE OR IN ERROR " r " (" c " " st[r] ")"; bad++; continue
        }
        split(tr[r], t, "/")
        if (t[1] == "" || t[1] != t[2] || sm[r] != "same") {
          print leg " (" mode "): TRACE not line-exact " r " (" tr[r] " " sm[r] ")"; bad++
        }
        if (c != "inf" && c + 0 < bar + 0) {
          print leg " (" mode "): BELOW " bar " dB " r ": " c; bad++; continue
        }
        if (c == "inf") ninf++
        if (h == "inf" && c != "inf") { print leg " (" mode "): FELL " r ": held inf, now " c; bad++ }
        else if (h != "inf" && c != "inf" && c + 0 < h + 0) { print leg " (" mode "): FELL " r ": held " h ", now " c; bad++ }
        else if (h != "inf" && (c == "inf" || c + 0 > h + 0)) print leg " (" mode "): improved " r ": held " h ", now " c
        if (h == c) nhold++
      }
      print leg " (" mode "): rows at inf dB: " ninf " of " m "; at exactly the held dB: " nhold " of " m
      exit (bad > 0)
    }' "$3"
}

# pd_leg_run LEG PROBES BASELINES BAR BIN [PDLANG-ARG]: the rows of every folder of PROBES (a space-separated list of
# dirs) through harness/plibpd.py in libpd and pdlang mode, each judged by pd_leg_check against BASELINES/LEG-<mode>.txt
# and BAR. PDLANG-ARG, when given, is one more argument of every pdlang compile (plibpd.py's --pdlang-arg).
pd_leg_run () {
  local leg="$1" probes="$2" baselines="$3" bar="$4" bin="$5" t0 rc mode w rows d f r n p pn prefixes
  local -a extra=()
  [ -n "${6:-}" ] && extra=("--pdlang-arg=$6")
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  for mode in libpd pdlang; do
    w="$SCRATCH_DIR/pdlang_${leg//-/_}/$mode"
    mkdir -p "$w"
    rows="$w/rows.txt"
    : > "$rows"
    n=0
    for d in $probes; do
      for f in "$d"/*/; do
        r=$(basename "$f")
        [ -f "$f$r.pd" ] && { echo "$f$r.pd" >> "$rows"; n=$((n + 1)); }
      done
    done
    prefixes=$(sed 's|.*/||; s|^\(p[0-9]*\).*|\1|' "$rows" | sort -u | tr '\n' ' ')
    prefixes=${prefixes% }
    [ -n "$prefixes" ] || fail "$leg: no probe in $probes"
    for p in $prefixes; do
      pn=$(grep -c "/$p[^/]*\.pd\$" "$rows")
      [ "$pn" -ge 8 ] || fail "$leg: $pn $p probes in $probes, want at least 8"
    done
    say "$leg ($mode): harness/plibpd.py ($n ${prefixes// / / } probes, each >= $bar dB vs libpd with a line-exact trace)"
    python3 "$HARNESS/plibpd.py" --mode "$mode" --bin "$bin" --rows "$rows" --work "$w/work" --jobs 8 "${extra[@]}" \
      > "$w/plibpd.log" 2>&1
    rc=$?
    grep -E "^(${prefixes// /|})|^plibpd \(" "$w/plibpd.log"
    [ $rc -eq 0 ] || fail "$leg ($mode): plibpd.py failed (rc=$rc, $w/plibpd.log)"
    pd_leg_check "$leg" "$mode" "$w/plibpd.log" "$rows" "$baselines/$leg-$mode.txt" "$bar" \
      || fail "$leg ($mode): a row is below $bar dB, below the dB $baselines/$leg-$mode.txt holds, without a line-exact trace, or unlisted ($w/plibpd.log)"
  done
  echo "$leg wall time: $(( $(date +%s) - t0 )) s"
  echo "$leg: PASS (every probe audible, >= $bar dB vs libpd, not below its held dB and line-exact in its print trace in libpd and pdlang mode, at least 8 per prefix; the prefixes counted, from the probe files: $prefixes)"
}

blockunit_pd_run () {  # $1 = pdlang binary
  pd_leg_run blockunit-pd "$BLOCKUNIT_PD_PROBES" "$BLOCKUNIT_PD_BASELINES" "$BLOCKUNIT_PD_BAR" "$1"
}

blockunit_pd () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  blockunit_pd_run "$BIN"
  say "blockunit-pd tier: PASS"
}

# extsig: GATED, a leg of `full` after blockunit-pd. The C externals the lowering builds as signal units (the classes of
# `PD_LOWERED_EXTERNALS` and `PD_LOWERED_CONTROL_EXTERNALS`, crates/pdlang-control/src/control/classes.rs; lower/unit/ext.rs) in libpd and pdlang mode. harness/ext_signal_check.py compiles each probe of $EXTSIG_PROBES
# (`p249_*.pd` for lrshift~, `p250_*.pd` for bob~, `p253_*.pd` for atodb~ dbtoa~ delta~ phasewrap~ trunc~, `p255_*.pd` for maximum~ minimum~ rdiv~ rminus~ modulo~ Pow~ downsamp~ Clip~ thresh~ degrade~ with their creation arguments, `p257_*.pd` for zerox~ (both outlets) and one patch with 18 of the lowered classes, `p262_*.pd` for onepole~ lores~ reson~ phaseshift~ deltaclip~ round~ cross~ triangle~ (creation arguments, none, a signal or a float into the other inlets, a source that stops, cross~ at each outlet, two in series, two refused methods), `p270_*.pd` for svf~ (each of its four outlets) scale~ trapezoid~ (creation arguments, none, a signal or a float into the other inlets, a source that stops, three in series), `p272_*.pd` for change~ overdrive~ mstosamps~ sampstoms~ (creation arguments, none, `overdrive~`'s drive as a signal and as a float, noise~ osc~ and phasor~ sources, a source that stops, two in series), one patch with the 31 unit classes and `choice` (`p262_zz_all29_classes.pd`: the file keeps its name), one with the other four unit classes (`p272_zz_four_float_method_classes.pd`: 35 classes do not fit one patch's 32) and one with the 21 control classes (`p262_zzz_control_classes.pd`: linked, no signal reference, only the dry channel audible): every lowered class is in a probe named with `_zz`, and each stays within the shim's 32 instances, 32 classes and 64 inlets / outlets, which `--self-test` checks too; at least 8 per prefix), links the object with harness/pdlang_param_shim.c, externals/shim/pdshim.c and the
# external's own C, renders it, and compares with the shim-hosted run of the same C (harness/ext_descgen_driver.c) on the
# input pdlang itself renders for the probe with the external replaced by `*~ 1`. Every row must be audible and at least
# $EXTSIG_BAR (120) dB; the expected result is inf. The reference is the shim-hosted C, not libpd.
EXTSIG_PROBES="${EXTSIG_PROBES:-$HARNESS/testdata/externals-signal}"
EXTSIG_BAR="${EXTSIG_BAR:-120}"
# The descriptors of the classes externals/build.sh builds (externals/descriptors/). The compiler embeds only Pd's extra/
# ones (bob~, choice, lrshift~): every compile of extsig, externals-pd and extlib loads the cyclone ones from here with
# --ext-path, as a user of a library does (docs/DESIGN-externals.md 2.10). A copy of a built-in descriptor in the dir
# leaves that class built in.
EXT_CORE_DESCRIPTORS="${EXT_CORE_DESCRIPTORS:-$ROOT/externals/descriptors}"

extsig_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc w
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  w="$SCRATCH_DIR/pdlang_extsig"
  mkdir -p "$w"
  say "extsig: the self-test of the \`_zz\` coverage rule and the shim caps (harness/ext_signal_check.py --self-test)"
  python3 -I "$HARNESS/ext_signal_check.py" --self-test --probes "$EXTSIG_PROBES" || fail "extsig: the check's self-test failed"
  say "extsig: harness/ext_signal_check.py (each probe >= $EXTSIG_BAR dB vs the shim-hosted external, libpd and pdlang mode)"
  python3 "$HARNESS/ext_signal_check.py" --bin "$bin" --probes "$EXTSIG_PROBES" --work "$w" --bar "$EXTSIG_BAR" \
    "--pdlang-arg=--ext-path=$EXT_CORE_DESCRIPTORS" > "$w/extsig.log" 2>&1
  rc=$?
  cat "$w/extsig.log"
  [ $rc -eq 0 ] || fail "extsig: ext_signal_check.py failed (rc=$rc, $w/extsig.log)"
  echo "extsig wall time: $(( $(date +%s) - t0 )) s"
  echo "extsig: PASS (every probe audible and >= $EXTSIG_BAR dB vs the shim-hosted external in libpd and pdlang mode)"
}

extsig () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  extsig_run "$BIN"
  say "extsig tier: PASS"
}

# externals-pd: GATED, a leg of `full` after extsig. The C externals the lowering builds as signal units, in libpd and
# pdlang mode, vs libpd RUNNING THE REAL EXTERNAL: extsig's reference is the same C under the shim, so a wrong shim or a
# wrong descriptor passes it; this leg's reference is Pd itself. Every probe of $EXTERNALS_PD_PROBES (one folder per row,
# its main file <row>/<row>.pd, a host event list beside it as <row>.events.txt) goes through harness/plibpd.py and must be
# audible with a line-exact print trace, at least 8 rows per prefix, and each row's dB vs libpd must be at least
# $EXTERNALS_PD_BAR (90) and not below the dB harness/baselines/externals-pd-<mode>.txt holds for it (`inf` held means
# inf). The expected result is inf: the compiled unit calls the external's own C. lrshift~, bob~ and choice are Pd's own
# and exist in the image's libpd; a class it lacks (the cyclone ones, p254, p256 and p258 below) is linked into the
# oracle driver through the environment variable PDLANG_EXT_SETUPS (harness/plibpd.py `build_driver`), which the leg sets
# itself from the descriptors (`externals_pd_setups`; a value the caller exported replaces it). That C is built with
# the same flags on both sides, the driver's and the pdlang side's (plibpd.py `EXT_LINKED_FLAGS`, IEEE -O2, so a NaN
# stays a NaN). The driver (harness/pd_io_driver.c) drops the console posts the *_setup calls make: a class's own
# setup-time posts (Clip~ and Pow~ post two deprecation errors each, maximum~ and minimum~ one, 6 lines in all) belong to
# loading the class, not to a patch's behaviour, and pdlang runs no setup, so the trace compared is what the patch
# itself posts, line-exact. Posts made after the setup calls (object creation, a method, the DSP) are kept.
# EXTERNALS_PD_PROBES (a space-separated list of dirs)
# and EXTERNALS_PD_BASELINES (the directory of the lists) replace the defaults, for testing the check. hvcc mode keeps
# its refusal and has no row here. The prefix:
#   p251  lrshift~: shifts 0, 1, 16, 63 (the largest in a block), 64 and 100 (past it), -5 and -64, no argument, a chain
#         of two, a host message ([r fq]) driving the source's frequency and the unit inside a [pd sub] sub-patch; the
#         sources are phasor~, osc~ and noise~, the source on the dac~'s left inlet and the unit's output on the right
#   p252  bob~: noise~ / phasor~ through cutoff and resonance floats (0.3 / 0.5, a resonance of 3.9 near self-oscillation,
#         resonance 0 with the cutoff at 0 and at 100000), a swept cutoff (phasor~) and a swept resonance (line~), two in
#         series, after lrshift~ 5, no inlet connected, signals into all three inlets, a host message ([r fq]) driving the
#         source, the unit inside a [pd sub] sub-patch and an extra creation argument (dropped as Pd does). The class's C
#         is built with the flags libpd.a was built with (-O3 -ffast-math, harness/plibpd.py `ext_link_objects`): bob~
#         is a double-precision solver whose last bits differ between a fast-math and an IEEE build
#   p254  atodb~ / dbtoa~ / delta~ / phasewrap~ / trunc~ (16 rows): atodb~ of a positive phasor~ and of an osc~ (its
#         negative half is a NaN, matched against any NaN), dbtoa~ of a phasor~ over -60..60 dB and of a [sig~] constant,
#         delta~ of a phasor~ (the wrap), noise~ and an osc~ (the sample carried across a block boundary), phasewrap~
#         over +-7 with and without a creation argument and over +-1e6, trunc~ of an osc~ of +-5 with and without the
#         argument 3 (dropped as Pd does), trunc~ -> delta~ -> phasewrap~ in series, trunc~ after lrshift~ 5, a host
#         message ([r fq]) driving delta~'s source and phasewrap~ inside a [pd sub] sub-patch
#   p256  maximum~ / minimum~ / rdiv~ / rminus~ / modulo~ / Pow~ / downsamp~ / Clip~ / thresh~ / degrade~ (47 rows; a
#         creation argument is the first scalar of a signal inlet): the argument alone with the other inlets
#         unconnected, no argument, a signal into the other inlets over the argument, a float from a [loadbang] message
#         box into an inlet after an argument (before the first tick) and a float from a host message mid-run, noise~
#         sources, a divisor / modulus of 0, Pow~ with a negative base (0 for a fractional exponent), downsamp~ 0 and
#         1000, degrade~ with 1 and 32 bits and a rate past 1, Clip~ with its bounds reversed, two classes in series, a
#         unit after lrshift~ 5, a host message driving the source's frequency and a unit inside a [pd sub] sub-patch
#   p258  zerox~ (21 rows; one signal inlet, two signal outlets: outlet 0 the number of sign changes in the block, on
#         every sample of it, outlet 1 the creation argument's volume, 1 when absent or 0, on each sign change): an osc~
#         and a noise~ with no argument, 0.5, -2 and 0 on outlet 1 alone, outlet 0 alone, both outlets with no dry
#         channel, a phasor~ minus 0.5 (below 0 on its first sample, a sign change), a phasor~ that stays positive and a
#         sig~ 0 (no sign change), after delta~, before trunc~, after lrshift~ 5, a host message driving the source's
#         frequency and a [pd sub] sub-patch with two outlet~
#   p259  choice (15 rows; a control-only class the image's libpd carries, so no setup is linked in; each row's wet channel
#         is osc~ 330 times a sig~ of (the last index + 1.5) * 0.25): three adds (one short list) then lists, no template,
#         clear, print, choice 1 and the same list repeated, two boxes, a bang and floats, a [metro] counter through
#         [pack] and a message box, the outlet into two [print]s in both orders and with a [del] chain between them in
#         both orders, and host floats into the inlet. The heap cap (libpd has none) is not a row:
#         harness/testdata/externals-pd/heapcap
#   p260  avg~ (16 rows; a cyclone class that is a unit and a call target: a signal inlet nothing reads, a float outlet a
#         bang fires, each row's mean of |x| answered into a [print] and a [sig~] on [dac~]'s right beside the dry source):
#         a [loadbang] -> [del] bang after k ticks on an osc~ and a phasor~, a [metro] counter, a bang on a fresh instance
#         (0) and two bangs in one tick (the second 0), a sawtooth that changes sign, a source stopped by a message, two
#         boxes, the outlet into two [print]s in both orders and through [t b] -> [del] chains in both orders, beside
#         lrshift~, beside choice and lrshift~ in one patch, a host float turned into a bang by [t b], and no signal
#         into the inlet
#   p261  peakamp~ (18 rows; a cyclone class with a clock: its perform sets the clock, which sends the peak of |x| out of
#         its float outlet at the next tick start; the peak into a [print] and a [sig~] on [dac~]'s right beside the dry
#         source): waits 0 (a [metro] bang), 10, 100, 1 (a clock every tick) and 7.3, a negative source, ft1 from message
#         boxes and from the host, a bang between two clock outputs, a source stopped by a message, two boxes, the outlet
#         into two [print]s in both orders and through [t b] -> [del] chains in both orders, beside avg~ and choice, and a
#         host bang and a host ft1 at a tick start where the clock is due (the host message runs first)
#   p263  onepole~ / lores~ / reson~ / phaseshift~ / deltaclip~ / round~ / cross~ / triangle~ (54 rows; every inlet after
#         the main one is a signal inlet whose scalar a creation argument sets): the arguments alone with the other inlets
#         unconnected, no argument, a signal into the other inlets over the argument (a swept cutoff, frequency, bound,
#         step or peak), a float from a [loadbang] message box and a float from a host message mid-run (onepole~'s cutoff
#         over 0, a negative value, 20 and 100000), noise~, osc~ and phasor~ sources, a source that stops (a line~ gate
#         ramping to 0, so the unit's state carries over the ticks that follow), cross~ at its low outlet, its high outlet
#         and both, two or three classes in series, a unit after lrshift~ 5, a host message driving the source's
#         frequency and a unit inside a [pd sub] sub-patch. A class whose defaults are 0 (reson~'s gain, deltaclip~'s
#         bounds) has a silent wet channel with no argument: the dry one is audible
#   p264  acos / asin / acosh / asinh / atanh / cosh / sinh / rdiv / rminus (101 rows; control classes with one float outlet,
#         the queue calls their bang and float methods): the creation argument and a bang, no argument and a bang, a float
#         stream in the domain, the edges (past +-1 for acos / asin / atanh, below 1 for acosh, cosh and sinh of 100, a divisor
#         of 0, -0 and 1e-40), a bang after floats, a [metro] counter, two boxes with different arguments, one class feeding
#         another, a host float mid-run (through a [t f] for rdiv / rminus), a [pd sub] with inlet / outlet, a list of floats
#         (the first atom goes to the float method) and, for rdiv / rminus, an argument of 0 and the left operand held across
#         bangs. Every row has a [print] per box and ears of the last value clipped by [max -1] / [min 1] into a sig~; a row
#         that can send a NaN reads a constant instead (pdlang's control [max] / [min] pass a NaN, Pd's send the bound)
#   p265  mean / accum / peak / trough (62 rows: 14 mean, 16 accum, 16 peak, 16 trough; control classes with several outlets
#         or inlets, a [print] on every outlet so the order the external sends in is in the trace: peak and trough send out
#         of outlet 2, 1, 0 when a float beats the value, mean the count out of outlet 1 and then the mean out of outlet 0):
#         the creation argument, none and a negative one, a stream that always / never / sometimes beats the value (equal
#         values do not), ft1 into inlet 1 and as a message then a bang, a bang first, a second creation atom, accum's set /
#         ft1 / ft2 from message boxes into inlets 1 and 2, mean's clear, lists, an empty list, a list then floats and an extra
#         argument, a [metro] counter into a main and into a right inlet (through [t b f]), a host float (through a [t f] for
#         accum / peak / trough), a [pd sub] with an outlet for each outlet, one class feeding another and two boxes of one
#         class. The ears are the p264 ones, fed by outlet 0
#   p266  poltocar / cartopol / split and the right inlet of rdiv / rminus (64 rows: 14 poltocar, 14 cartopol, 16 split, 10
#         rdiv, 10 rminus; a message into a floatinlet_new inlet writes the object's slot, runs no method and sends nothing):
#         the right inlet written then the left inlet fed (a float, a bang), the creation arguments of split (none, one,
#         two, swapped) and its bounds written by inlets 1 and 2 (min above max too), a float on, below and above each bound,
#         negative and fractional floats, a `float x` message and a `list x` into a right inlet, a [metro] counter, a host
#         float straight into a right inlet (no [t f]) and into the main inlet (through [t f]), a [pd sub] with an inlet for
#         each inlet, one class feeding another and two boxes of one class. poltocar and cartopol send out of outlet 1 and
#         then outlet 0, which a [print] on each outlet puts in the trace; no row makes Pd post an error (a bang, a symbol or
#         a list of two floats into a float inlet, a bang into split), the drop is a unit test
#   p267  maximum / minimum (38 rows: 19 each; the index goes out of outlet 1 and then the value out of outlet 0, which a
#         [print] on each outlet puts in the trace): creation argument none / positive / negative, a float stream above, on and
#         below the test value, a bang before, in and after a stream, lists of 2, 3 and 8 floats, of one and none, with a tie,
#         floats after a list (the test value is its second largest), the right inlet written (a float, `float x`, `list x`)
#         then floats or a bang, lists of 64, 65, 128 and 256 floats with the extreme at the first, a middle and the last
#         index (the shim's call buffer holds 256 floats; a longer list does nothing in Pd and is refused at build time, a
#         unit test), two boxes with different arguments, a host float into the main inlet (through [t f] and straight from
#         [r]) and into the right inlet, a [pd sub], a [metro] counter and one class feeding the other
#   p268  linedrive (24 rows; a float out of the main inlet is the LIST [value delay] out of outlet 0, which a [print] puts in
#         the trace whole, or an [unpack f f] with a [print] on each outlet): creation argument none / `10 20` (exponential) /
#         `10 20 1` (linear) / `10 20 1.5 5` / a negative maximum input / a negative maximum output / a maximum input of 0 /
#         curves of 0.5, 1.0000001 and 1.001, floats above, on and below the maximum input and at minus it, 1e-20 either side of
#         0, large floats, the right inlet written (a float, `float x`, `list x`) before the floats, a list of one float, two
#         boxes with different arguments, a host float into the main inlet (through [t f]) and into the right inlet, a [pd sub],
#         a [metro] counter, the list into [pack f f], [+ 1], [route 5], [line] and [t f f], and one linedrive feeding another
#         through [unpack f f]; no row sends a bang (Pd posts an error) or a list of two floats (refused, a unit test)
#   p269  svf~ / scale~ / trapezoid~ (55 rows; every inlet after the main one is a signal inlet whose scalar a creation
#         argument sets; svf~ has four signal outlets, the widest unit): the arguments alone with the other inlets
#         unconnected, no argument, a signal into the other inlets over the argument (a swept frequency and Q, a swept input
#         and output range, swept fractions), a float from a [loadbang] message box and from a host message mid-run, noise~,
#         osc~ and phasor~ sources, a source that stops (a line~ gate ramping to 0), each svf~ outlet alone and all four,
#         svf~ at a Q of 0.05, 0.8 and 0.95 and a frequency of 0, below 0 and past the Nyquist frequency (the class clamps
#         it), scale~ at exponent 1, 2, 3, 0.5, 1.5, 0 and below 0 with the input ranges reversed and the input past both
#         ends of its range, trapezoid~ with equal fractions, 0 1, 1 0, reversed, past the unit interval and the defaults,
#         each after lrshift~ 5, in series, and inside a [pd sub]; no row sends a float into the main inlet of svf~ or
#         scale~ (`float-main-inlet`), a method, or a symbol creation argument (refused)
#   p271  change~ / overdrive~ / mstosamps~ / sampstoms~ (37 rows; the main inlet has a float method, so only the signal
#         path runs and no row sends anything into it; mstosamps~ and sampstoms~ have a control outlet nothing reads): change~
#         on a rising, falling, wrapping, noise and constant source, overdrive~ with a drive of 0 (the default), 0.5, 3, a
#         negative one and 1.5, an input in range and past +-1, its drive as a signal, as a [loadbang] float and as a host
#         message mid-run, mstosamps~ and sampstoms~ on osc~, noise~ and phasor~ with a *~ scaling the 48-fold output into
#         range, each after lrshift~ 5 and inside a [pd sub], a source that stops, a host message setting the source's
#         frequency (change~), and two classes in series
#   p273  scale (32 rows; a float or a list of one float into the main inlet is scaled and sent out of outlet 0 as a list of
#         one, which a [print] puts in the trace as a float and the ears read as one; a bang before any input sends a float,
#         after one a list): creation argument none / `0 10 0 100` / exponent 2, 0.5, 0, below 0, 1.0000001, 2.5 / a reversed
#         output range (with an exponent too) / a reversed input range / `3 13 100 200` with the input at, beside and past the
#         input minimum / `5 5 0 1` (NaN at the input minimum, infinities beside it, with exponent 1 and 2) / large floats, an
#         input beyond the range either side, 1e-20 either side of 0, a bang before and after an input, `list x`, `float x`,
#         an empty list, the five right inlets written (a float, `float x`, `list x`; the exponent among them, at run time)
#         before floats and a bang, two boxes with different arguments, a host float into the main inlet (through [t f]) and
#         into the maximum output, a [pd sub], a [metro] counter, the list into [unpack f], [pack f f], [+ 1], [route 5],
#         [line] and [t f f], and one scale feeding another; no row sends a list of two or more floats, the `classic` message,
#         a symbol or a symbol creation argument (`@classic`): each is refused at build time, a unit test
EXTERNALS_PD_PROBES="${EXTERNALS_PD_PROBES:-$HARNESS/testdata/externals-pd/probes}"
EXTERNALS_PD_BASELINES="${EXTERNALS_PD_BASELINES:-$HARNESS/baselines}"
EXTERNALS_PD_BAR="${EXTERNALS_PD_BAR:-90}"

# externals_pd_setups: the PDLANG_EXT_SETUPS value for the probes of $EXTERNALS_PD_PROBES: one `<setup>=<source.c>` item
# for each class a probe creates whose descriptor (externals/descriptors/<class>.desc) names a cyclone library, the
# `setup` line giving the symbol and the file of the `library` line the vendored source externals/src/cyclone/<file>.c.
# Those are the classes the image's libpd lacks; a class libpd defines (lrshift~, bob~) has a pd-extra library and is
# left out, since linking its C again would define its setup twice. Other keys of the descriptor are not read.
externals_pd_setups () {
  local d cls desc setup file dir out=""
  for d in $EXTERNALS_PD_PROBES; do
    for cls in $(find "$d" -name '*.pd' -exec grep -hoE '^#X obj [0-9]+ [0-9]+ [^ ;]+' {} + | awk '{print $5}' | sort -u); do
      desc="$ROOT/externals/descriptors/$cls.desc"
      [ -f "$desc" ] || continue
      awk '$1 == "library" { exit ($2 == "cyclone" ? 0 : 1) }' "$desc" || continue
      setup=$(awk '$1 == "setup" { print $2; exit }' "$desc")
      file=$(awk '$1 == "library" { n = split($4, p, "/"); print p[n]; exit }' "$desc")
      [ -n "$setup" ] && [ -n "$file" ] || fail "externals-pd: $desc has no setup or library line"
      # a control class's file is under cyclone/control (its name can be an audio class's: rdiv.c and rdiv~'s rdiv.c)
      dir=cyclone
      case "$(awk '$1 == "library" { print $4; exit }' "$desc")" in */control/*) dir=cyclone/control ;; esac
      [ -f "$ROOT/externals/src/$dir/$file" ] || fail "externals-pd: externals/src/$dir/$file (of $cls) not found"
      case " $out " in *" $setup=externals/src/$dir/$file "*) ;; *) out="$out $setup=externals/src/$dir/$file" ;; esac
    done
  done
  echo "${out# }"
}

externals_pd_run () {  # $1 = pdlang binary
  # a value the caller exported replaces the computed one (a self-test of the check that needs another set)
  # (set for this leg's call only, so a later leg of `full` does not link these classes into its driver)
  local setups="${PDLANG_EXT_SETUPS:-}"
  [ -n "$setups" ] || setups=$(externals_pd_setups)
  say "externals-pd: PDLANG_EXT_SETUPS=${setups:-(none)}"
  PDLANG_EXT_SETUPS="$setups" pd_leg_run externals-pd "$EXTERNALS_PD_PROBES" "$EXTERNALS_PD_BASELINES" "$EXTERNALS_PD_BAR" "$1" \
    "--ext-path=$EXT_CORE_DESCRIPTORS"
  extpath_run "$1"
}

# extpath: GATED, a sub-leg of externals-pd (so of `full`): a class with no built-in descriptor, compiled from a
# descriptor loaded with `--ext-path` (docs/DESIGN-externals.md, "The descriptor path"). The p301 rows of
# $EXTPATH_PROBES use Pd's `loop~` (externals/src/pd/loop~.c, which no built-in descriptor and no externals/build.sh
# class names); every compile gets `--ext-path=$EXTPATH_DESCRIPTORS`, which holds the descriptor harness/ext_descgen.py
# writes for it, and plibpd.py links the real loop~.c (ext_link_objects, -DPD as Pd builds it). The image's libpd
# defines `loop~` itself, so the oracle driver links nothing more (no PDLANG_EXT_SETUPS). Each row must be audible,
# >= $EXTERNALS_PD_BAR dB vs libpd, not below the dB its list in $EXTPATH_BASELINES (extpath-<mode>.txt) holds, with a
# line-exact trace, in libpd and pdlang mode. The rows: harness/testdata/extpath-cycle287/gen_probes.py.
EXTPATH_DIR="$HARNESS/testdata/extpath-cycle287"
EXTPATH_PROBES="${EXTPATH_PROBES:-$EXTPATH_DIR/probes}"
EXTPATH_BASELINES="${EXTPATH_BASELINES:-$EXTPATH_DIR}"
EXTPATH_DESCRIPTORS="${EXTPATH_DESCRIPTORS:-$EXTPATH_DIR/descriptors}"

extpath_run () {  # $1 = pdlang binary
  PDLANG_EXT_SETUPS="" pd_leg_run extpath "$EXTPATH_PROBES" "$EXTPATH_BASELINES" "$EXTERNALS_PD_BAR" "$1" \
    "--ext-path=$EXTPATH_DESCRIPTORS"
}

externals_pd () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  externals_pd_run "$BIN"
  say "externals-pd tier: PASS"
}

# extlib: GATED, a leg of `full` after externals-pd. The library a user links with a patch that has C externals
# (externals/build.sh) for the three targets: `native`, `wasm32` and `arm` each build the shim and every class of
# `PD_LOWERED_EXTERNALS` and `PD_LOWERED_CONTROL_EXTERNALS` (56; the list `build.sh classes` prints is checked against
# crates/pdlang-control/src/control/classes.rs). Every patch of $EXTLIB_PROBES (harness/testdata/extlib-cycle258: `avg~` and
# `lrshift~` driven from phasor~ / noise~ / sig~, and a `choice` patch whose heap fills) is compiled with `-fcompat=pdlang`,
# linked with the library and rendered natively (harness/pdlang_ctx_shim.c, 94 blocks of 512 frames) and for wasm32
# under $WASMTIME (harness/pdlang_ctx_shim_wasm.c, the same geometry): the two renders must be equal bit for bit, both
# channels audible, and the print lines of the two runs equal (the `choice` patch posts once when its heap is full, so
# the wasm32 run reaches the shim's longjmp). The native object is built for `-march=x86-64`: a CPU with fused multiply-add
# would round the patch's own code differently from wasm32. The `avg~` patch is then compiled for thumbv7em with the OWL
# device flags (`-fmath=host -fprecision=single`) and linked with arm-none-eabi-gcc and the library; it is linked, not run
# (D16). The header of that patch (`-emit-header`) must name the library and compile as C. The arm library is built
# without libc stdio (`-DPDSHIM_NO_STDIO`, `-Werror`: externals/build.sh): `nm -u` over it must name none of vsnprintf,
# snprintf, printf, puts, putchar, malloc, free, _write, _read, _close, _lseek, _sbrk, fopen (`--specs=nosys.specs` of the
# link hides an undefined syscall, so the link alone proves nothing), and `nm -S` of its shim object gives the state `S`
# below 100000 bytes (an OWL2 pedal has 144 KiB of patch RAM for the whole patch). harness/ext_pool_check.sh then measures
# the use of the 56 lowered classes in one shim (object pool, symbols and their characters, methods of a class, signals and
# chain words of an instance) and fails naming a pool whose use is above the -D value of the arm case of
# externals/build.sh; its table is in the leg's output, and its --self-test (a pool one below its use, a class of size 900)
# must fail naming the pool. harness/test_pdshim_fmt.c compiles
# the shim's own formatter on the host and compares it with vsnprintf. Not a vs-libpd leg: the classes' own audio
# against libpd is externals-pd's.
EXTLIB_PROBES="${EXTLIB_PROBES:-$HARNESS/testdata/extlib-cycle258}"

# extlib_audible FILE: both channels of a 94 x 512 render hold a sample above 1e-3
extlib_audible () {
  python3 -I -c '
import array, sys
a = array.array("f")
a.frombytes(open(sys.argv[1], "rb").read())
bs, nb = 512, 94
if len(a) != 2 * bs * nb:
    sys.exit(1)
left = max(abs(a[b * 2 * bs + i]) for b in range(nb) for i in range(bs))
right = max(abs(a[b * 2 * bs + bs + i]) for b in range(nb) for i in range(bs))
sys.exit(0 if left > 1e-3 and right > 1e-3 else 1)
' "$1"
}

extlib_run () {  # $1 = pdlang binary
  local bin="$1" t0 w t n p b seed rc nprobe=0
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  w="$SCRATCH_DIR/pdlang_extlib"
  rm -rf "$w"
  mkdir -p "$w"
  say "extlib: externals/build.sh builds the shim and every lowered class for native, wasm32 and arm"
  python3 -I -c '
import re, sys
text = open(sys.argv[1]).read()
q = chr(34)
names = []
for arr in ("PD_LOWERED_EXTERNALS", "PD_LOWERED_CONTROL_EXTERNALS"):
    m = re.search(arr + r": \[&str; \d+\] = \[([^\]]*)\]", text)
    names += re.findall(q + "([^" + q + "]+)" + q, m.group(1))
sys.exit(0 if sorted(names) == sorted(sys.argv[2].split()) else 1)
' "$ROOT/crates/pdlang-control/src/control/classes.rs" "$(sh "$ROOT/externals/build.sh" classes | tr '\n' ' ')" \
    || fail "extlib: the classes of externals/build.sh are not the lowered classes of classes.rs"
  for t in native wasm32 arm; do
    sh "$ROOT/externals/build.sh" "$t" "$w/lib/$t" > "$w/build_$t.log" 2>&1 \
      || { cat "$w/build_$t.log"; grep '^fail' "$w/lib/$t/classes.txt"; fail "extlib: externals/build.sh $t left a class out"; }
    n=$(grep -c '^ok ' "$w/lib/$t/classes.txt")
    [ "$n" = 57 ] || fail "extlib: externals/build.sh $t built $n of 57 (the shim and 56 classes)"
    tail -n 1 "$w/build_$t.log"
  done

  say "extlib: the shim's own formatter (-DPDSHIM_NO_STDIO) vs vsnprintf, and set_heap past the pool (harness/test_pdshim_fmt.c)"
  gcc -O1 -I "$ROOT/externals/include" -o "$w/test_pdshim_fmt" "$HARNESS/test_pdshim_fmt.c" -lm \
    || fail "extlib: harness/test_pdshim_fmt.c does not compile"
  "$w/test_pdshim_fmt" > "$w/test_pdshim_fmt.log" 2>&1 \
    || { tail -n 45 "$w/test_pdshim_fmt.log"; fail "extlib: the shim's formatter differs from vsnprintf, or set_heap past the pool is not posted and counted"; }
  tail -n 2 "$w/test_pdshim_fmt.log"

  say "extlib: the arm library needs no stdio, heap or syscall, and the shim's state fits the OWL2 pedal"
  local arm_nm="$ARM_GNU_BIN/arm-none-eabi-nm" s_hex s_size
  "$arm_nm" -u "$w/lib/arm/libpdlang_ext.a" | awk '$1 == "U" {print $2}' | sort -u > "$w/arm_undef.txt"
  "$arm_nm" -g --defined-only "$w/lib/arm/libpdlang_ext.a" | awk 'NF == 3 {print $3}' | sort -u > "$w/arm_defined.txt"
  for s in vsnprintf snprintf printf puts putchar malloc free _write _read _close _lseek _sbrk fopen; do
    ! grep -qx "$s" "$w/arm_undef.txt" || fail "extlib: the arm library references $s (its objects: $("$arm_nm" -A -u "$w/lib/arm/libpdlang_ext.a" | grep -w "$s" | cut -d: -f2 | sort -u | tr '\n' ' '))"
  done
  echo "extlib: arm-none-eabi-nm -u: $(wc -l < "$w/arm_undef.txt") undefined names, none of vsnprintf snprintf printf puts putchar malloc free _write _read _close _lseek _sbrk fopen"
  echo "extlib: undefined in the arm library and defined by none of its objects: $(comm -23 "$w/arm_undef.txt" "$w/arm_defined.txt" | tr '\n' ' ')"
  s_hex=$("$arm_nm" -S "$w/lib/arm/obj/pdshim.o" | awk '$4 == "S" {print $2}')
  [ -n "$s_hex" ] || fail "extlib: no symbol S in the arm shim object"
  s_size=$((16#$s_hex))
  echo "extlib: arm pdshim.o: S (the shim's state) = $s_size bytes (limit 99999; the OWL2 pedal's PATCHRAM is 147456 bytes for everything)"
  [ "$s_size" -lt 100000 ] || fail "extlib: the arm shim's state is $s_size bytes, not below 100000"

  say "extlib: the lowered classes fit the pools of the arm library (harness/ext_pool_check.sh, and its self-test)"
  sh "$HARNESS/ext_pool_check.sh" > "$w/ext_pool_check.log" 2>&1; rc=$?
  cat "$w/ext_pool_check.log"
  [ "$rc" = 0 ] || fail "extlib: a lowered class outgrows a pool of the arm library (harness/ext_pool_check.sh exit $rc; the FAIL line above names the pool)"
  sh "$HARNESS/ext_pool_check.sh" --self-test > "$w/ext_pool_selftest.log" 2>&1; rc=$?
  tail -n 1 "$w/ext_pool_selftest.log"
  [ "$rc" = 0 ] || { cat "$w/ext_pool_selftest.log"; fail "extlib: the self-test of harness/ext_pool_check.sh failed"; }

  say "extlib: each patch of $EXTLIB_PROBES, native vs wasm32 under wasmtime (bit for bit)"
  for p in "$EXTLIB_PROBES"/*.pd; do
    b=$(basename "$p" .pd)
    nprobe=$((nprobe + 1))
    seed=""
    grep -q 'noise~' "$p" && seed="--noise-seed=1"
    # shellcheck disable=SC2086
    "$bin" -c -fcompat=pdlang -march=x86-64 $seed "--ext-path=$EXT_CORE_DESCRIPTORS" "$p" -o "$w/$b.n.o" \
      || fail "extlib: $b: native compile failed"
    gcc -O2 -o "$w/$b.host" "$HARNESS/pdlang_ctx_shim.c" "$w/$b.n.o" "$w/lib/native/libpdlang_ext.a" -lm \
      || fail "extlib: $b: native link failed"
    "$w/$b.host" "$w/$b.n.f32" 48000 512 94 > /dev/null 2> "$w/$b.n.err" || fail "extlib: $b: native run failed"
    # shellcheck disable=SC2086
    "$bin" -c -fcompat=pdlang $seed --target=wasm32 "--ext-path=$EXT_CORE_DESCRIPTORS" "$p" -o "$w/$b.w.o" \
      || fail "extlib: $b: wasm32 compile failed"
    "$WASI_CLANG" --target="$WASI_TARGET" --sysroot="$WASI_SYSROOT" -O2 -DBS=512 -DNBLK=94 -DPDLANG_PRINT_HOOK \
      -o "$w/$b.wasm" "$HARNESS/pdlang_ctx_shim_wasm.c" "$w/$b.w.o" "$w/lib/wasm32/libpdlang_ext.a" -lsetjmp \
      || fail "extlib: $b: wasm32 link failed"
    "$WASMTIME" run "$w/$b.wasm" > "$w/$b.w.f32" 2> "$w/$b.w.err" || fail "extlib: $b: wasm32 run failed (see $w/$b.w.err)"
    cmp -s "$w/$b.n.f32" "$w/$b.w.f32" || fail "extlib: $b: the native and wasm32 renders differ ($w)"
    extlib_audible "$w/$b.n.f32" || fail "extlib: $b: a channel of the render is silent"
    cmp -s "$w/$b.n.err" "$w/$b.w.err" || fail "extlib: $b: the print lines of the native and wasm32 runs differ ($w)"
    case "$b" in
      *choice*) grep -q 'label=pdlang_post' "$w/$b.w.err" \
        || fail "extlib: $b: the wasm32 run never posted (the heap-full path was not reached)" ;;
    esac
    echo "extlib: $b: native == wasm32 (bit for bit), audible, $(grep -c 'pdlang_host_print' "$w/$b.w.err") print lines"
  done
  [ "$nprobe" -ge 4 ] || fail "extlib: only $nprobe patches in $EXTLIB_PROBES (at least 4)"

  say "extlib: an avg~ patch compiled for thumbv7em (OWL flags) links with the arm library (linked, not run: D16)"
  p="$EXTLIB_PROBES/pextlib_a_avg_phasor.pd"
  # the compiler embeds no cyclone class: without --ext-path the avg~ box is an unknown class
  ! "$bin" -c -fcompat=pdlang -march=x86-64 "$p" -o "$w/avg_none.o" 2> "$w/avg_none.err" \
    || fail "extlib: the avg~ patch compiled without --ext-path (the compiler embeds a cyclone descriptor)"
  grep -q "unknown object class 'avg~'" "$w/avg_none.err" \
    || { cat "$w/avg_none.err"; fail "extlib: the avg~ patch without --ext-path is not refused as an unknown class"; }
  "$bin" -c -emit-header -fcompat=pdlang --target=thumbv7em-none-eabihf -fmath=host -fprecision=single \
    "--ext-path=$EXT_CORE_DESCRIPTORS" "$p" -o "$w/avg_arm.o" \
    || fail "extlib: the thumbv7em compile of the avg~ patch failed"
  "$ARM_GCC" "${ARM_FLAGS[@]}" -O2 -Wl,--gc-sections -Wl,--no-warnings -Wl,--no-warn-execstack -o "$w/avg_arm.elf" \
    "$HARNESS/pdlang_ctx_shim.c" "$w/avg_arm.o" "$w/lib/arm/libpdlang_ext.a" -lm > "$w/avg_arm.link.log" 2>&1 \
    || { cat "$w/avg_arm.link.log"; fail "extlib: the thumbv7em link failed"; }
  "$ARM_GNU_BIN/arm-none-eabi-size" "$w/avg_arm.elf"
  grep -q 'libpdlang_ext.a' "$w/avg_arm.h" && grep -q 'avg_tilde_setup' "$w/avg_arm.h" \
    || fail "extlib: the header of the thumbv7em object does not name the library and the setup symbol"
  "$bin" -c -emit-header -fcompat=pdlang -march=x86-64 "--ext-path=$EXT_CORE_DESCRIPTORS" "$p" -o "$w/avg_nat.o" \
    || fail "extlib: the native -emit-header failed"
  printf '#include "%s"\nint main(void) { return 0; }\n' "$w/avg_nat.h" > "$w/hdr.c"
  gcc -fsyntax-only -Wall -Werror "$w/hdr.c" || fail "extlib: the header of the avg~ patch is not C"
  echo "extlib wall time: $(( $(date +%s) - t0 )) s"
  echo "extlib: PASS ($nprobe patches equal bit for bit native vs wasm32 under wasmtime; the library builds for native, wasm32 and arm; the arm library has no stdio, heap or syscall reference and its shim state is $s_size bytes; the lowered classes fit the arm pools (ext_pool_check.sh); the shim's formatter equals vsnprintf; the avg~ patch links for thumbv7em; -emit-header names the externals)"
}

extlib () {
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"
  extlib_run "$BIN"
  say "extlib tier: PASS"
}

# cyclone-ext: GATED, but NOT a leg of `quick` or `full` (they never read the cyclone repo): the cyclone externals
# library, the repo pdlang-cyclone, mounted read-only by ci/container.sh from PDLANG_CYCLONE_SRC (ci/README.md "Inputs").
#   1. The mount must exist, and the git tree of its files must be the one ci/cyclone.pin names (the tree, not a commit:
#      it is the same after a merge commit). The tree is computed from the files themselves, in a scratch git dir, so
#      an uncommitted change counts and the checkout's own .git (outside the mount for a worktree) is not read.
#   2. `make -C <repo> check PDLANG=<this tree> O=<scratch>`: the repo's provenance, its descriptors regenerated through
#      harness/ext_descgen.py --manifest and equal byte for byte to the committed ones, its classes created in libpd
#      with their descriptors' lets, and its library built for native, wasm32 and arm (externals/build.sh --classes).
#   3. Its tests/signal probes through harness/ext_signal_check.py --manifest (extsig's check: the self-test, each row
#      audible and >= $EXTSIG_BAR dB vs the shim-hosted external), its tests/pd rows through pd_leg_run (externals-pd's
#      check: >= $EXTERNALS_PD_BAR dB vs libpd running the real external, line-exact traces, not below the dB of
#      tests/baselines/ext-pd-<mode>.txt), in libpd and pdlang mode. Every pdlang compile reads the repo's descriptors
#      (--ext-path=<repo>/descriptors), and the externals' C, the oracle driver's and the linked side's, is the repo's
#      (PDLANG_EXT_SETUPS from its manifest, PDLANG_EXT_SRC / PDLANG_EXT_INC: harness/plibpd.py).
#   4. extlib's avg~ patch compiled with --ext-path, linked natively with the repo's library and the shim alone
#      (externals/build.sh --shim-only), renders the same bits as its build against externals/build.sh's library (that
#      build loads the core's copy of the descriptors, --ext-path=$EXT_CORE_DESCRIPTORS); its -emit-header names avg~ as
#      loaded from --ext-path, which only the repo's descriptor can be (the compiler embeds no cyclone class).
CYCLONE_PIN="$ROOT/ci/cyclone.pin"

# cyclone_ext_tree DIR: the git tree id of DIR's files (`git rev-parse HEAD^{tree}` of a clean checkout of it)
cyclone_ext_tree () {
  local g="$SCRATCH_DIR/pdlang_cyclone_ext/tree.git"
  rm -rf "$g"
  git init -q --bare "$g" || return 1
  git --git-dir="$g" --work-tree="$1" -C "$1" add -A . || return 1
  git --git-dir="$g" write-tree
}

# cyclone_ext_setups REPO: the PDLANG_EXT_SETUPS value for its tests/pd rows: `<setup>=<source>` for each manifest class
# a row creates
cyclone_ext_setups () {
  local used="$SCRATCH_DIR/pdlang_cyclone_ext/used.txt"
  find "$1/tests/pd" -name '*.pd' -exec grep -hoE '^#X obj -?[0-9]+ -?[0-9]+ [^ ;]+' {} + | awk '{print $5}' | sort -u > "$used"
  awk -F '|' -v root="$1" -v used="$used" '
    BEGIN { while ((getline l < used) > 0) want[l] = 1 }
    !/^ *#/ && /\|/ {
      gsub(/ /, "", $1); gsub(/ /, "", $2); gsub(/ /, "", $3)
      if ($1 in want) { printf "%s%s=%s/%s", sep, $2, root, $3; sep = " " }
    }
  ' "$1/manifest.txt"
}

cyclone_ext () {
  local c="${PDLANG_CYCLONE_SRC:-}" w want got t0 b inc rc
  t0=$(date +%s)
  versions
  say "cyclone-ext: the cyclone repo's mount and its pin"
  [ -n "$c" ] && [ -d "$c" ] \
    || fail "cyclone-ext: the cyclone externals repo is not mounted: set PDLANG_CYCLONE_SRC to the host path of a pdlang-cyclone checkout (ci/container.sh mounts it read-only)"
  [ -f "$c/manifest.txt" ] && [ -f "$c/Makefile" ] || fail "cyclone-ext: $c (PDLANG_CYCLONE_SRC) has no manifest.txt and Makefile"
  want=$(awk '!/^#/ && NF { print $1; exit }' "$CYCLONE_PIN")
  [ -n "$want" ] || fail "cyclone-ext: no tree id in $CYCLONE_PIN"
  w="$SCRATCH_DIR/pdlang_cyclone_ext"
  rm -rf "$w"
  mkdir -p "$w"
  got=$(cyclone_ext_tree "$c") || fail "cyclone-ext: cannot compute the git tree of $c"
  [ "$got" = "$want" ] \
    || fail "cyclone-ext: the cyclone repo (PDLANG_CYCLONE_SRC) has the tree $got, ci/cyclone.pin pins $want: test this pdlang with the pinned cyclone tree, or move the pin"
  echo "cyclone-ext: PDLANG_CYCLONE_SRC is mounted at $c, its tree $got is the pin's"

  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  cd "$ROOT" || fail "no repo root"

  say "cyclone-ext: make check in the cyclone repo (provenance, descriptors, lets, the library for native, wasm32 and arm)"
  make -C "$c" check PDLANG="$ROOT" O="$w/make" > "$w/make.log" 2>&1 \
    || { tail -n 40 "$w/make.log"; fail "cyclone-ext: make check failed in the cyclone repo ($w/make.log)"; }
  grep -E '^(check|check-[a-z]+|descriptors): |^externals/build.sh ' "$w/make.log"

  say "cyclone-ext: the cyclone repo's tests/signal rows (extsig's check, --ext-path=<repo>/descriptors)"
  python3 -I "$HARNESS/ext_signal_check.py" --self-test --manifest "$c/manifest.txt" --probes "$c/tests/signal" \
    || fail "cyclone-ext: the extsig self-test failed on the cyclone repo's probes"
  python3 "$HARNESS/ext_signal_check.py" --bin "$BIN" --manifest "$c/manifest.txt" --probes "$c/tests/signal" \
    --work "$w/extsig" --bar "$EXTSIG_BAR" "--pdlang-arg=--ext-path=$c/descriptors" > "$w/extsig.log" 2>&1
  rc=$?
  grep -E '^extsig( \([a-z]+\): rows|: )' "$w/extsig.log"
  grep -E ' (ERROR|SILENT) ' "$w/extsig.log"
  [ $rc -eq 0 ] || fail "cyclone-ext: the tests/signal rows failed extsig's check (rc=$rc, $w/extsig.log)"

  say "cyclone-ext: the cyclone repo's tests/pd rows (externals-pd's check, --ext-path=<repo>/descriptors)"
  inc=$(awk '$1 == "include" && !/\|/ { printf "%s%s/%s", sep, root, $2; sep = ":" }' root="$c" "$c/manifest.txt")
  PDLANG_EXT_SETUPS="$(cyclone_ext_setups "$c")" PDLANG_EXT_SRC="$c/src" PDLANG_EXT_INC="$inc" \
    pd_leg_run ext-pd "$c/tests/pd" "$c/tests/baselines" "$EXTERNALS_PD_BAR" "$BIN" "--ext-path=$c/descriptors"

  say "cyclone-ext: extlib's avg~ patch, --ext-path and the repo's library + the shim alone vs externals/build.sh's library"
  b=pextlib_a_avg_phasor
  sh "$ROOT/externals/build.sh" native "$w/core" > "$w/core.log" 2>&1 || { cat "$w/core.log"; fail "cyclone-ext: externals/build.sh native failed"; }
  sh "$ROOT/externals/build.sh" native "$w/shim" --shim-only > "$w/shim.log" 2>&1 || { cat "$w/shim.log"; fail "cyclone-ext: externals/build.sh --shim-only failed"; }
  "$BIN" -c -fcompat=pdlang -march=x86-64 "--ext-path=$EXT_CORE_DESCRIPTORS" "$EXTLIB_PROBES/$b.pd" -o "$w/$b.core.o" \
    || fail "cyclone-ext: $b: compile failed"
  "$BIN" -c -fcompat=pdlang -march=x86-64 "--ext-path=$c/descriptors" "$EXTLIB_PROBES/$b.pd" -o "$w/$b.ext.o" 2> "$w/$b.ext.err" \
    || { cat "$w/$b.ext.err"; fail "cyclone-ext: $b: compile with --ext-path failed"; }
  # the compiler embeds no avg~ descriptor, so the compile read the repo's: the header names the class as loaded
  "$BIN" -c -emit-header -fcompat=pdlang -march=x86-64 "--ext-path=$c/descriptors" "$EXTLIB_PROBES/$b.pd" -o "$w/$b.hdr.o" \
    || fail "cyclone-ext: $b: -emit-header with --ext-path failed"
  grep -q 'avg~  (setup symbol avg_tilde_setup; loaded from --ext-path' "$w/$b.hdr.h" \
    || { cat "$w/$b.hdr.h"; fail "cyclone-ext: $b: the compile did not read the repo's avg~ descriptor"; }
  gcc -O2 -o "$w/$b.core" "$HARNESS/pdlang_ctx_shim.c" "$w/$b.core.o" "$w/core/libpdlang_ext.a" -lm \
    || fail "cyclone-ext: $b: link with externals/build.sh's library failed"
  gcc -O2 -o "$w/$b.ext" "$HARNESS/pdlang_ctx_shim.c" "$w/$b.ext.o" "$w/make/lib/native/libpdlang_cyclone.a" \
    "$w/shim/libpdlang_shim.a" -lm || fail "cyclone-ext: $b: link with the repo's library and the shim alone failed"
  "$w/$b.core" "$w/$b.core.f32" 48000 512 94 > /dev/null 2>&1 || fail "cyclone-ext: $b: the run of the core build failed"
  "$w/$b.ext" "$w/$b.ext.f32" 48000 512 94 > /dev/null 2>&1 || fail "cyclone-ext: $b: the run of the repo's build failed"
  extlib_audible "$w/$b.ext.f32" || fail "cyclone-ext: $b: a channel of the render is silent"
  cmp -s "$w/$b.core.f32" "$w/$b.ext.f32" || fail "cyclone-ext: $b: the repo's build renders other bits than externals/build.sh's ($w)"
  echo "cyclone-ext: $b: --ext-path + libpdlang_cyclone.a + libpdlang_shim.a == externals/build.sh's libpdlang_ext.a (bit for bit, $(wc -c < "$w/$b.ext.f32") bytes), audible"
  echo "cyclone-ext wall time: $(( $(date +%s) - t0 )) s"
  echo "cyclone-ext: PASS (the cyclone repo at the pinned tree $got: make check; tests/signal and tests/pd in libpd and pdlang mode with --ext-path; the avg~ patch linked with its library bit for bit as extlib's)"
}

# paramvec: host parameters, GATED, a leg of `full` (after midivec). harness/param_vectors.py:
# `@hv_param` / `@hv_event` / `@raw` / `@owl` receives driven through pdlang_send_message and sends
# through pdlang_host_send, vs mainline hvcc (native gcc + emcc) driven by the same host sends
# (7 columns + ARM link), and the parameter descriptor (pdlang_param_info) vs hvcc's metadata
# (descN / descW / descD). `--probe-audio` rows also compare audio (aN / aW = snr_cluster vs hvcc
# native gcc / emcc, aG = spot golden). The rows of PARAMVEC_LISTS also cover run-time control into
# the signal graph without a host parameter, `adc~` audio fed one shared f32 input, signal
# sub-patches, hvcc's speed patches (test-00/01/03-fire, test-10..15-obj-*), env~, GOP / `$N`-class
# abstractions, delay lines in signal sub-patches, vcf~ / vd~, s~ / r~ in a signal sub-patch, the
# declared-range rows and the OWL patches HeavyTest.pd, witch-template.pd and template.pd; most
# groups have a negative row.
PARAMVEC_LISTS=("$HARNESS/testdata/hvparam-cycle58/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle58/paramvec-rows.txt"
                "$HARNESS/testdata/paramsig-cycle59/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle59/paramvec-rows.txt"
                "$HARNESS/testdata/queueops-cycle60/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle60/paramvec-rows.txt"
                "$HARNESS/testdata/adc-cycle61/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle61/paramvec-rows.txt"
                "$HARNESS/testdata/sigsub-cycle62/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle62/paramvec-rows.txt"
                "$HARNESS/testdata/fire1-cycle63/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle63/paramvec-rows.txt"
                "$HARNESS/testdata/fire2-cycle64/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle64/paramvec-rows.txt"
                "$HARNESS/testdata/fm1-cycle65/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle65/paramvec-rows.txt"
                "$HARNESS/testdata/fm2-cycle66/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle66/paramvec-rows.txt"
                "$HARNESS/testdata/fm3-cycle67/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle67/paramvec-rows.txt"
                "$HARNESS/testdata/fm4-cycle68/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle68/paramvec-rows.txt"
                "$HARNESS/testdata/fm5-cycle69/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle69/paramvec-rows.txt"
                "$HARNESS/testdata/fm6-cycle70/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle70/paramvec-rows.txt"
                "$HARNESS/testdata/fm7-cycle71/paramvec-rows.txt" "$HARNESS/testdata/judge-probes-cycle71/paramvec-rows.txt"
                "$HARNESS/testdata/fm8-cycle72/paramvec-rows.txt" "$HARNESS/testdata/fm9-cycle73/paramvec-rows.txt"
                "$HARNESS/testdata/fm15-cycle79/paramvec-rows.txt" "$HARNESS/testdata/srtilde-cycle219/paramvec-rows.txt"
                "$HARNESS/testdata/bang-cycle220/paramvec-rows.txt" "$HARNESS/testdata/symbolatom-cycle221/paramvec-rows.txt"
                "$HARNESS/testdata/polycount-cycle223/paramvec-rows.txt" "$HARNESS/testdata/hvtabq-cycle229/paramvec-rows.txt"
                "$HARNESS/testdata/hvtabqabs-cycle230/paramvec-rows.txt" "$HARNESS/testdata/poly-cycle270/paramvec-rows.txt")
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
  say "paramvec: harness/param_vectors.py --pdlang (host parameters + run-time control + audio input + signal sub-patches + hvcc speed patches: 155 probes (91 with audio, incl. OwlProgram HeavyTest.pd, witch-template.pd, template.pd, hvcc test-00-fire / test-01-fire / test-03-fire / test-10..15-obj-*, 9 signal sub-patch rows, env~ probes, GOP / \$N-class abstraction probes, 10 delay-line-in-a-sub-patch rows, 12 tgl / phasor~ / snapshot~ queue rows, 9 lop~ / hip~ cutoff / osc~ phase / unfed tgl queue rows, 5 vcf~ / vd~ extra-arg rows, 4 s~ / r~ in a signal sub-patch rows, 9 declared-range pending-proof rows, 5 poly.pd counting-loop rows (pc223a-d static, pc223h host-fed through the widened queue loop), 10 hvcc control tabwrite / tabread rows (hq229), 11 hvcc `\$0-` abstraction-table and cross-canvas table rows (hq230, hq230g), 16 hvcc `poly` box rows (ppoly270)) + 23 negatives + 2 OWL descriptor rows)"
  python3 "$HARNESS/param_vectors.py" --pdlang "$bin" --jobs 4 --scratch "$SCRATCH_DIR/pdlang_paramvec" "${rows[@]}" "$@"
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

# ctlvec tier: the tests/pd/control vector oracle, hvcc side only.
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
  python3 "$HARNESS/control_vectors.py" --scratch "$SCRATCH_DIR/pdlang_ctlvec" "${args[@]}"
  rc=$?
  echo "ctlvec tier wall time: $(( $(date +%s) - t0 )) s"
  [ $rc -eq 0 ] || fail "ctlvec: control_vectors.py exit $rc (runner error, or a non-OK row under --strict)"
  say "ctlvec tier: PASS (runner complete; hvcc-side findings are listed in the table above, NOT gated)"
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
FM_GATE_ROWS=("FascinationMachineI.pd:$HARNESS/testdata/fm10-cycle74" "FascinationMachineII.pd:$HARNESS/testdata/fm12-cycle76"
              "FascinationMachineIII.pd:$HARNESS/testdata/fm6-cycle70" "FascinationMachineIV.pd:$HARNESS/testdata/fm9-cycle73"
              "FascinationMachineV.pd:$HARNESS/testdata/fm8-cycle72")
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

# forms gate leg: harness/forms/gate.py runs every PASSING row of the per-object form inventory
# (harness/forms/) through sweep.py / control_vectors.py and exits non-zero on any failure. ~2 min.
forms_gate_run () {
  local bin="$1" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "forms gate: harness/forms/gate.py (B-OP6 form inventory, every passing row of batch 1-19 + the cycle-81 binop, cycle-82 B90, cycle-83 B91, cycle-84 B92, cycle-85 B95, cycle-86 B78d, cycle-87 B98, cycle-88 B99, cycle-89 B99a, cycle-90 cyccmp, cycle-91 cycbit and B89, cycle-92 binop rows; legs sig ctl par midi)"
  python3 "$HARNESS/forms/gate.py" --pdlang "$bin" --scratch "$SCRATCH_DIR/pdlang_forms_gate"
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

# vanilla-inv: GATED, a leg of `full` (after the forms gate): harness/forms/vanilla.py --check lists
# pd_objectmaker's creators in the image's libpd (Pd 0.56-5) again, creates every box of
# harness/forms/vanilla-0.56-5.tsv in libpd (one process each), compiles its probe with pdlang in hvcc,
# libpd and pdlang mode, and FAILS when the row set, a Pd cell (created, class, inlets / outlets) or a
# per-mode result differs from the tsv, or docs/FORMS.md's "Vanilla Pd 0.56-5 objects" section is
# stale. Its scope check (docs/VANILLA-SCOPE.md's excluded list) FAILS when an excluded row is lowered
# or `unknown` in any mode instead of refused with a diagnostic, or the page's list / counts disagree
# with the tsv. Re-measure with harness/testdata/vanilla-cycle144/build.sh after a change that moves
# a row.
vanilla_inv_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "vanilla-inv: harness/forms/vanilla.py --check (vanilla Pd 0.56-5's boxes, pdlang per mode, vs harness/forms/vanilla-0.56-5.tsv)"
  python3 "$HARNESS/forms/vanilla.py" --check --pdlang "$bin" --scratch "$SCRATCH_DIR/pdlang_vanilla_inv"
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

# hvcc-scope: GATED, a leg of `full` (right after vanilla-inv, before the forms gate): harness/hvcc_scope.py --check probes
# every object / abstraction of mainline hvcc's docs/reference/objects/supported.md (vanilla.py's args
# probe for a vanilla box), runs hvcc's compile_dataflow and `pdlang -fcompat=hvcc -c` on it, and FAILS
# when a row, hvcc's verdict or pdlang's result differs from harness/hvcc-scope.tsv. Re-measure with
# `--build` after a change that moves a row (docs/HVCC-SCOPE.md). ~20 s warm. `ci/run.sh hvcc-scope`
# runs the leg alone.
hvcc_scope_run () {  # $1 = pdlang binary
  local bin="$1" t0 rc
  t0=$(date +%s)
  cd "$ROOT" || fail "no repo root"
  say "hvcc-scope: harness/hvcc_scope.py --check (hvcc's supported.md, hvcc vs pdlang hvcc mode, vs harness/hvcc-scope.tsv)"
  python3 "$HARNESS/hvcc_scope.py" --check --pdlang "$bin" --scratch "$SCRATCH_DIR/pdlang_hvcc_scope" --jobs 4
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

# hostmath leg of `full`: -fmath=host with the libm map (examples/host-c/hostmath_libm.c) renders exactly what the
# default build renders, every probe of harness/testdata/hostmath/ in every mode (harness/hostmath_check.sh).
hostmath_run () {
  local bin="$1"
  say "hostmath: -fmath=host + the libm map == the default build, byte for byte (harness/hostmath_check.sh)"
  bash "$HARNESS/hostmath_check.sh" "$bin" "$SCRATCH_DIR/pdlang_hostmath" \
    || fail "hostmath: an -fmath=host render differs from the default build's, or a libm call is left"
}

# inexact: REPORT-ONLY (`full` runs inexact_gate_run below): the tolerance leg of the inexact build flags
# (docs/DESIGN-inexact.md section 4, harness/inexact/leg.py). cargo build, the OWL map
# (harness/inexact/build_owl_hostmath.sh from $PDLANG_OWLPROG_SRC, into $SCRATCH_DIR/pdlang_inexact/owlmap), then
# each row rendered with the inexact spec (default pdlang+fmath=host; the candidate linked with the map) and the
# default spec of its mode, judged by tolerance.py against the kernel limits (probes) or the row's patch-level limit
# (library and FM rows). Args go to leg.py (--spec SPEC, --rows FILE, --json OUT, the negative control's
# --owl-tables fallback / --err-scale K, ...). FAILS on a runner error, or a row FAIL / ERROR / NO-IMPORT /
# LIBM-LEFT.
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
# +fmath=host), each
# row against its kernel limits (probes) or its patch-level limit (library and FM rows; a row without one that is
# not REPORT_ONLY is NO-LIMIT). FAILS on a row FAIL / ERROR / NO-IMPORT / LIBM-LEFT / NO-LIMIT or a runner error.
# Without $PDLANG_OWLPROG_SRC there is no OWL map: says so and skips the -fmath=host specs, but still runs the
# fprecision=single specs that need no map (leg.py accepts a missing --hostmath for a spec without fmath=host);
# without $PDLANG_FM_SRC / $PDLANG_PLIB_SRC leg.py says so and runs the other rows.
INEXACT_GATE_SPECS="pdlang+fmath=host libpd+fmath=host hvcc+fmath=host pdlang+fprecision=single libpd+fprecision=single pdlang+fprecision=single+fmath=host libpd+fprecision=single+fmath=host"
inexact_gate_run () {
  local bin="$1" t0 rc=0 r spec have_map run_specs skip_specs
  t0=$(date +%s)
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
  [ $rc -eq 0 ] || fail "inexact gate: a row FAIL / ERROR / NO-IMPORT / LIBM-LEFT / NO-LIMIT, or a runner error (leg.py rc=$rc; rows above)"
  echo "inexact gate: PASS ($run_specs)"
}

inexact_gate () {  # the inexact-gate tier: cargo build + `full`'s inexact gate leg
  versions
  cd "$SRC" || fail "cannot cd to $SRC"
  say "cargo build"
  cargo build || fail "cargo build failed"
  BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"
  inexact_gate_run "$BIN"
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
  [ $rc -eq 0 ] || fail "inexact: rc=$rc (2 = a usage or runner error, 1 = a row FAIL / ERROR / NO-IMPORT / LIBM-LEFT)"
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
  blockunit-pd) shift; blockunit_pd "$@" ;;
  extsig) shift; extsig "$@" ;;
  externals-pd) shift; externals_pd "$@" ;;
  extlib) shift; extlib "$@" ;;
  cyclone-ext) shift; cyclone_ext "$@" ;;
  inexact) shift; inexact "$@" ;;
  inexact-gate) shift; inexact_gate "$@" ;;
  paramvec) shift; paramvec "$@" ;;
  *) echo "usage: ci/run.sh {quick|full|bench|fm [fm_report.py args]|plib [plib_report.py args]|pdref [pdref.py args]|pdref-gate [--baseline FILE]|plibpd [plibpd.py args]|variants [variants.py args] SPEC.py...|plibpd-gate [--baseline FILE]|fmpd-gate [--baseline FILE] [--deviations FILE] [--modes 'M...']|pdcheck [pdcheck.py args]|plib-gate [plib_report.py args]|fm-gate|forms-gate|vanilla-inv|hvcc-scope|example|sweep [sweep.py args]|sweep-neg [sweep.py args]|sweep-err [sweep.py args]|model|ctlvec [control_vectors.py args]|ctlvec-pdlang [control_vectors.py args]|cyclone [control_vectors.py args]|ctlexpr [control_vectors.py args]|sigexpr [control_vectors.py args]|ctlexpr-pd|sigexpr-pd|fexpr-pd|tabsig-pd|tabsig-hv|vanobj-pd|blockunit-pd|extsig|externals-pd|extlib|cyclone-ext|inexact [--spec SPEC] [--rows FILE] [leg.py args]|inexact-gate|midivec [midi_vectors.py args]|paramvec [param_vectors.py args]}" >&2; exit 2 ;;
esac
