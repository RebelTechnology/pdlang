#!/usr/bin/env bash
# pdlang wasm candidate launcher — adapts the wasm render to the harness
# `--candidate <exe> <out.f32> <sr> <bs> <blocks>` contract (harness.py).
#
# The harness calls:  <this> <out.f32> <sr> <bs> <blocks>
# We run the pre-built render.wasm under wasmtime, capturing its stdout (raw
# float32, channel-major, 2*bs*nblk samples) into <out.f32>. The wasm shim has
# the Slice-0 geometry (sr=48000 bs=480 nblk=100) compiled in, so we ASSERT the
# requested geometry matches — a mismatch is a geometry error, not a silent
# wrong-length render (Plan R5). The harness then re-checks length before SNR.
#
# Env (override to relocate): PDLANG_WASM (the .wasm), WASMTIME (the runtime).
set -euo pipefail

OUT="${1:?usage: wasm_candidate.sh <out.f32> <sr> <bs> <blocks>}"
SR="${2:?}"; BS="${3:?}"; NBLK="${4:?}"

# Default: the build container's wasmtime (ci/Dockerfile, v50.0.0), else the
# legacy host install (v13). ci/run.sh always exports WASMTIME explicitly.
if [ -z "${WASMTIME:-}" ]; then
  if [ -x /opt/wasmtime/wasmtime ]; then WASMTIME=/opt/wasmtime/wasmtime
  else WASMTIME="$HOME/.local/wasm-toolchain/wasmtime-v13.0.0-x86_64-linux/wasmtime"; fi
fi
PDLANG_WASM="${PDLANG_WASM:?set PDLANG_WASM to the render.wasm path}"

# Geometry the shim was compiled with (keep in sync with pdlang_render_shim_wasm.c).
EXPECT_SR=48000; EXPECT_BS=480; EXPECT_NBLK=100
if [ "$SR" != "$EXPECT_SR" ] || [ "$BS" != "$EXPECT_BS" ] || [ "$NBLK" != "$EXPECT_NBLK" ]; then
  echo "wasm_candidate: requested geometry ${SR}/${BS}/${NBLK} != shim compiled-in ${EXPECT_SR}/${EXPECT_BS}/${EXPECT_NBLK}" >&2
  echo "(rebuild the shim with matching geometry; refusing to emit a mislabelled buffer)" >&2
  exit 7
fi

"$WASMTIME" run "$PDLANG_WASM" > "$OUT"
echo "wasm_candidate: wrote $(wc -c < "$OUT") bytes to $OUT (via wasmtime)"
