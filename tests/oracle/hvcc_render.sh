#!/bin/sh
# hvcc_render.sh <patch.pd> <out.f32> <out.trace> <sample rate> <frames> <work dir> [<patch.events>]: render a
# patch with mainline hvcc's own C for the hvcc golden set (rules.mk's golden/hvcc/ rules). Runs hvcc on the patch
# (tests/oracle/hvcc_gen.py, with the hvcc venv's Python, $PDLANG_HVCC_PY), compiles its C / C++ and
# tests/oracle/hvcc_render.c as harness/harness.py's compile_renderer does (-O2, -DHV_SIMD_NONE, C11 / C++11, linked
# with the C++ compiler), all in <work dir> (emptied first), and runs it. Exits non-zero, leaving no output, when a
# step fails.
pd=$1 out=$2 trace=$3 sr=$4 frames=$5 work=$6 events=$7
here=$(cd "$(dirname "$0")" && pwd)
: "${PDLANG_HVCC_PY:?hvcc_render.sh: set PDLANG_HVCC_PY (the hvcc venv's python; the CI image sets it)}"
CXX=${CXX:-g++}
fail () { rm -f "$out" "$trace"; echo "hvcc_render.sh: $pd: $1" >&2; exit 1; }
rm -rf "$work"
mkdir -p "$work/obj" || fail "cannot make $work"
"$PDLANG_HVCC_PY" "$here/hvcc_gen.py" "$pd" "$work" > "$work/hvcc.log" 2>&1 || { cat "$work/hvcc.log" >&2; fail "hvcc failed"; }
objs=
for s in "$work"/c/*.c "$work"/c/*.cpp "$here/hvcc_render.c"; do
  [ -f "$s" ] || continue
  o="$work/obj/$(basename "$s").o"
  case "$s" in
    *.cpp) "$CXX" -c -O2 -std=c++11 -DHV_SIMD_NONE -Wno-unused-function -I "$work/c" -o "$o" "$s" || fail "cannot compile $s" ;;
    *) "$CC" -c -O2 -std=c11 -DHV_SIMD_NONE -Wno-unused-function -I "$work/c" -I "$here/.." -o "$o" "$s" || fail "cannot compile $s" ;;
  esac
  objs="$objs $o"
done
# shellcheck disable=SC2086
"$CXX" -O2 -o "$work/render" $objs -lm || fail "cannot link"
"$work/render" "$out" "$trace" "$sr" "$frames" ${events:+"$events"} || fail "the render failed (rc=$?)"
