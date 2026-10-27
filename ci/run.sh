#!/usr/bin/env bash
# pdlang CI — ONE self-contained entry point for the two-tier verification gate
# (Plan D10 / Task B2). It sets its OWN environment (toolchain + artifact paths),
# so a FRESH shell with nothing exported reproduces the gate with one command.
# This closes Plan R8: no caller must `export PDLANG_WASM` by hand.
#
#   ci/run.sh quick   # fmt (if available) + clippy (if available) + cargo test
#   ci/run.sh full    # quick, THEN per-target SNR-cluster parity (native + wasm)
#   ci/run.sh bench   # native cycles/sample measurement (pdlang vs hvcc) — a
#                     # NUMBER, not a pass/fail; exits non-zero only on a harness error
#
# Exit 0 iff the selected tier passes. Any failure exits non-zero.
set -uo pipefail

# ---- self-contained environment (the whole point of B2 / R8) ---------------
export PATH="$HOME/.cargo/bin:$PATH"
export LLVM_SYS_110_PREFIX=/usr
: "${KIROCREW_SCRATCH:=/tmp/pdlang_ci_scratch}"
mkdir -p "$KIROCREW_SCRATCH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$KIROCREW_SCRATCH/pdlang_cargo_target}"

# wasm toolchain (cycle 3 pins, D11) — set here so `full` needs no manual export
WASM_TC="$HOME/.local/wasm-toolchain"
export WASMTIME="${WASMTIME:-$WASM_TC/wasmtime-v13.0.0-x86_64-linux/wasmtime}"
WASI_CLANG="$WASM_TC/wasi-sdk-12.0/bin/clang"
WASI_SYSROOT="$WASM_TC/wasi-sdk-12.0/share/wasi-sysroot"

# repo layout
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
SRC="$ROOT/src"
HARNESS="$ROOT/harness"
PATCH="/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/signal/test-osc.pd"
BUILD="$KIROCREW_SCRATCH/pdlang_ci_build"
mkdir -p "$BUILD"

say()  { printf '\n=== %s ===\n' "$*"; }
fail() { printf '\nCI FAIL: %s\n' "$*" >&2; exit 1; }

# ---------------------------------------------------------------------------
quick () {
  say "quick tier: fmt / clippy / cargo test"
  cd "$SRC" || fail "no src dir"

  # fmt — optional: absent on this host (rustup removed; no rustfmt component).
  if cargo fmt --version >/dev/null 2>&1; then
    say "cargo fmt --check"
    cargo fmt --check || fail "rustfmt found formatting problems"
  else
    echo "[skip] rustfmt NOT installed (rustup component unavailable) — recorded, not silently dropped"
  fi

  # clippy — optional: absent on this host for the same reason.
  if cargo clippy --version >/dev/null 2>&1; then
    say "cargo clippy -D warnings"
    cargo clippy --all-targets -- -D warnings || fail "clippy reported warnings"
  else
    echo "[skip] clippy NOT installed (rustup component unavailable) — recorded, not silently dropped"
  fi

  # cargo test — the HARD gate (always runs; must be green).
  say "cargo test"
  cargo test || fail "cargo test failed"
  echo "quick tier: PASS"
}

# Build pdlang once; emit + link the per-target candidate renderers.
build_candidates () {
  cd "$SRC" || fail "no src dir"
  say "cargo build"
  cargo build || fail "cargo build failed"
  local BIN="$CARGO_TARGET_DIR/debug/pdlang"
  [ -x "$BIN" ] || fail "pdlang binary not found at $BIN"

  # --- native candidate: pdlang .o + native shim -> executable --------------
  say "emit + link NATIVE candidate"
  "$BIN" render-emit "$BUILD/pdlang_render.o" "$BUILD/pdlang_render.ll" >/dev/null \
    || fail "native emit failed"
  gcc -O2 -o "$BUILD/pdlang_native" "$HARNESS/pdlang_render_shim.c" "$BUILD/pdlang_render.o" -lm \
    || fail "native link failed"
  NATIVE_CAND="$BUILD/pdlang_native"

  # --- wasm candidate: pdlang wasm .o + wasm shim -> render.wasm -------------
  if [ -x "$WASI_CLANG" ] && [ -x "$WASMTIME" ]; then
    say "emit + link WASM candidate"
    "$BIN" render-emit-wasm "$BUILD/pdlang_render_wasm.o" "$BUILD/pdlang_render_wasm.ll" >/dev/null \
      || fail "wasm emit failed"
    "$WASI_CLANG" --target=wasm32-wasi --sysroot="$WASI_SYSROOT" -O2 \
      -o "$BUILD/render.wasm" "$HARNESS/pdlang_render_shim_wasm.c" "$BUILD/pdlang_render_wasm.o" \
      || fail "wasm link failed"
    export PDLANG_WASM="$BUILD/render.wasm"   # <-- R8 fix: CI sets it, not the caller
    WASM_OK=1
  else
    echo "[skip] wasm toolchain not present ($WASI_CLANG / $WASMTIME) — wasm parity skipped"
    WASM_OK=0
  fi
}

# Run the SNR-cluster oracle for one candidate; fail if sub-threshold.
parity () {
  local label="$1" cand="$2"
  say "parity ($label): snr_cluster(hvcc, pdlang_$label)"
  python3 "$HARNESS/harness.py" "$PATCH" --n 4 --candidate "$cand"
  local rc=$?
  [ $rc -eq 0 ] || fail "$label parity sub-threshold / geometry mismatch (harness rc=$rc)"
  echo "parity ($label): PASS"
}

full () {
  quick
  build_candidates
  parity "native" "$NATIVE_CAND"
  if [ "${WASM_OK:-0}" = "1" ]; then
    parity "wasm" "$HARNESS/wasm_candidate.sh"
  fi
  say "full tier: PASS (all online targets clustered with hvcc)"
}

# bench tier: MEASUREMENT (cycle 5). Not a pass/fail gate — runs the native
# cycles/sample benchmark (pdlang vs hvcc, test-osc.pd) and prints the numbers.
# Self-contained via harness/bench.sh (sets its own env like `full`). Exits
# non-zero ONLY on a harness error, never on a perf verdict (there is none — C6).
bench () {
  say "bench tier: native cycles/sample (pdlang vs hvcc) — MEASUREMENT, not a claim"
  "$HARNESS/bench.sh" "${BENCH_WARMUP:-50}" "${BENCH_REPS:-200}" \
    || fail "benchmark harness error"
  say "bench tier: done (raw baseline numbers above — no perf claim, C6)"
}

case "${1:-}" in
  quick) quick ;;
  full)  full ;;
  bench) bench ;;
  *) echo "usage: ci/run.sh {quick|full|bench}" >&2; exit 2 ;;
esac
