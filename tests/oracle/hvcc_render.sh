#!/bin/sh
# hvcc_render.sh <patch.pd> <out.f32> <out.trace> <sample rate> <frames> <work dir> [<patch.events>]: render a
# patch with mainline hvcc's own C for the hvcc golden set (rules.mk's golden/hvcc/ rules). Runs hvcc on the patch
# (tests/oracle/hvcc_gen.py, with the hvcc venv's Python, $PDLANG_HVCC_PY), compiles its C / C++ and
# tests/oracle/hvcc_render.c as harness/harness.py's compile_renderer does (-O2, -DHV_SIMD_NONE, C11 / C++11, linked
# with the C++ compiler), all in <work dir> (emptied first), and runs it. Exits non-zero, leaving no output, when a
# step fails.
#
# HVCC_TARGET=wasm32 builds the same sources with emscripten instead (the wasm oracle of decision D54, as
# harness/emcc_oracle.py builds it: emcc / em++ -O2, linked with em++ -O2 -sSTANDALONE_WASM; $EMCC / $EMXX, default
# the image's /opt/emsdk) and runs the module under wasmtime ($WASMTIME, default /opt/wasmtime/wasmtime).
# STANDALONE_WASM's libc opens no file, so hvcc_render.c alone is compiled with -include hvcc_wasm_stdio.h, which
# makes its audio stdout, its trace stderr and its events stdin; this script redirects them to the same files.
pd=$1 out=$2 trace=$3 sr=$4 frames=$5 work=$6 events=$7
here=$(cd "$(dirname "$0")" && pwd)
# HOST_SENDS non-empty (the patch's patches/<family>/<patch>.host-sends marker, rules.mk): the renderer also traces
# hvcc's send hook (hvcc_render.c --sends).
sends=
if [ -n "$HOST_SENDS" ]; then
  sends=--sends
fi
# PARAM_INFO non-empty (the patch's patches/<family>/<patch>.param-info marker, rules.mk): the path of a third
# output, the patch's host-parameter descriptor. hvcc_meta.py then writes param_meta.h from hvcc's IR json,
# hvcc_render.c is built with -DHVCC_RENDER_INFO, and a first run, `--info`, writes the descriptor before the render.
info=
if [ -n "$PARAM_INFO" ]; then
  info=-DHVCC_RENDER_INFO
fi
: "${PDLANG_HVCC_PY:?hvcc_render.sh: set PDLANG_HVCC_PY (the hvcc venv's python; the CI image sets it)}"
fail () { rm -f "$out" "$trace" ${PARAM_INFO:+"$PARAM_INFO"}; echo "hvcc_render.sh: $pd: $1" >&2; exit 1; }
case ${HVCC_TARGET:-native} in
  native)
    CXX=${CXX:-g++}
    cc=$CC cxx=$CXX link="$CXX -O2" ;;
  wasm32)
    cc=${EMCC:-/opt/emsdk/upstream/emscripten/emcc} cxx=${EMXX:-/opt/emsdk/upstream/emscripten/em++}
    link="$cxx -O2 -sSTANDALONE_WASM" ;;
  *) fail "HVCC_TARGET must be native or wasm32, not '$HVCC_TARGET'" ;;
esac
rm -rf "$work"
mkdir -p "$work/obj" || fail "cannot make $work"
"$PDLANG_HVCC_PY" "$here/hvcc_gen.py" "$pd" "$work" > "$work/hvcc.log" 2>&1 || { cat "$work/hvcc.log" >&2; fail "hvcc failed"; }
if [ -n "$info" ]; then
  "$PDLANG_HVCC_PY" "$here/hvcc_meta.py" "$work" || fail "hvcc_meta.py failed"
fi
objs=
for s in "$work"/c/*.c "$work"/c/*.cpp "$here/hvcc_render.c"; do
  [ -f "$s" ] || continue
  o="$work/obj/$(basename "$s").o"
  glue=
  if [ "$s" = "$here/hvcc_render.c" ] && [ "${HVCC_TARGET:-native}" = wasm32 ]; then
    glue="-include $here/hvcc_wasm_stdio.h"
  fi
  if [ "$s" = "$here/hvcc_render.c" ]; then
    glue="$glue $info"
  fi
  case "$s" in
    *.cpp) $cxx -c -O2 -std=c++11 -DHV_SIMD_NONE -Wno-unused-function -I "$work/c" -o "$o" "$s" || fail "cannot compile $s" ;;
    # shellcheck disable=SC2086
    *) $cc -c -O2 -std=c11 -DHV_SIMD_NONE -Wno-unused-function $glue -I "$work/c" -I "$here/.." -o "$o" "$s" || fail "cannot compile $s" ;;
  esac
  objs="$objs $o"
done
if [ "${HVCC_TARGET:-native}" = native ]; then
  # shellcheck disable=SC2086
  $link -o "$work/render" $objs -lm || fail "cannot link"
  if [ -n "$info" ]; then
    "$work/render" --info "$PARAM_INFO" "$sr" || fail "the descriptor run failed (rc=$?)"
  fi
  "$work/render" ${sends:+"$sends"} "$out" "$trace" "$sr" "$frames" ${events:+"$events"} || fail "the render failed (rc=$?)"
else
  # shellcheck disable=SC2086
  $link -o "$work/render.wasm" $objs || fail "cannot link"
  if [ -n "$info" ]; then
    # The descriptor is the first file the run writes, which the glue makes stdout.
    "${WASMTIME:-/opt/wasmtime/wasmtime}" run "$work/render.wasm" --info "$PARAM_INFO" "$sr" > "$PARAM_INFO" ||
      fail "the descriptor run failed (rc=$?)"
  fi
  "${WASMTIME:-/opt/wasmtime/wasmtime}" run "$work/render.wasm" ${sends:+"$sends"} "$out" "$trace" "$sr" "$frames" \
    ${events:+"$events"} \
    < "${events:-/dev/null}" > "$out" 2> "$trace" || { rc=$?; tail -n 5 "$trace" >&2; fail "the render failed (rc=$rc)"; }
fi
