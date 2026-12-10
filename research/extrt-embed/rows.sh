#!/bin/sh
# rows.sh native|wasm32|wasm32-nosjlj <pdlang>: suite rows that link the externals runtime, rendered twice and
# compared file by file (.out and .trace):
#   A  this tree's tests/tools/render.sh: the patch object, then the runtime as an object (extrt.o) or, for an
#      `-extlib` row, the archive libpdlang_ext.a;
#   B  a copy of the tree with render-embed.patch applied: the runtime's bitcode (lib.sh `rt_bc`, rewritten by
#      extrt_group, a group `pdlang_extrt_1`; native also a section per function) linked into the patch's module, one
#      object, no runtime object.
# The rows:
#   native         every row of tests/cases/externals.mk, extpath.mk and swext.mk but the -wasm32 and -thumbv7em ones
#   wasm32         the -extlib-wasm32 rows (run under wasmtime); B's module emitted with llc's
#                  -wasm-enable-sjlj -wasm-use-legacy-eh=false (the runtime leaves a refused allocation by longjmp)
#   wasm32-nosjlj  the same rows, B emitted without those options
# Prints one line per row, `same`, `DIFF <file>: <cmp's first difference>` or `none` (no output on either side), with
# `embedded` when B linked the runtime into the module, then a summary; exit 0 when every row is the same.
#
#   ci/container.sh run sh research/extrt-embed/rows.sh native $SCRATCH_DIR/t_pdlang/release/pdlang
#
# Needs SCRATCH_DIR and PDLANG_GOLDEN_CACHE (the suite's golden cache, as the tests gate). Work files in $EE/rows-<kind>.
set -u
K=${1:?usage: rows.sh native|wasm32|wasm32-nosjlj <pdlang>}
P=${2:?usage: rows.sh native|wasm32|wasm32-nosjlj <pdlang>}
. research/extrt-embed/lib.sh
W=$EE/rows-$K
rm -rf "$W"
mkdir -p "$W"

all=$(python3 tests/tools/cases.py --rows tests/cases/externals.mk tests/cases/extpath.mk tests/cases/swext.mk | tr ' ' '\n')
case $K in
native) rows=$(echo "$all" | grep -v -e '-wasm32$' -e '-thumbv7em$' | grep . | tr '\n' ' ') ;;
wasm32 | wasm32-nosjlj) rows=$(echo "$all" | grep -e '-extlib-wasm32$' | tr '\n' ' ') ;;
*) echo "rows.sh: kind $K" >&2; exit 2 ;;
esac
echo "rows: $(echo "$rows" | wc -w)"

# the copy of the tree, render.sh patched; the copy is no repository: git apply patches it as a plain directory (the
# image has no `patch`)
mkdir -p "$W/tree"
tar --exclude=./.git -cf - . | tar -xf - -C "$W/tree"
(cd "$W/tree" && rm -f .git && git apply research/extrt-embed/render-embed.patch) > "$W/patch.log" 2>&1 \
  || { cat "$W/patch.log"; exit 2; }

group_tool || exit 2
case $K in
native)
  rt_bc native "$W/extrt.bc" || exit 2
  "$EE/extrt_group" "$W/extrt.bc" "$W/extrt.g.bc" --sections --comdat pdlang_extrt_1 || exit 2
  export EXTRT_BC="$W/extrt.g.bc"
  ;;
*)
  rt_bc wasm32 "$W/extrt.bc" || exit 2
  "$EE/extrt_group" "$W/extrt.bc" "$W/extrt.g.bc" --comdat pdlang_extrt_1 || exit 2
  export EXTRT_BC_WASM32="$W/extrt.g.bc"
  if [ "$K" = wasm32 ]; then
    export EXTRT_LLC_WASM32="-wasm-enable-sjlj -wasm-use-legacy-eh=false"
  else
    export EXTRT_LLC_WASM32=
  fi
  ;;
esac

mk() {
  make -C "$1" check ROWS="$rows" PDLANG="$P" BUILD="$2" GOLDEN="$W/golden" GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE" -j4 \
    > "$2.log" 2>&1
  echo "make $1: exit $? ($2.log)"
  grep '^check:' "$2.log"
}
(unset EXTRT_BC EXTRT_BC_WASM32 && mk tests "$W/a")
mk "$W/tree/tests" "$W/b"

n=0 same=0 emb=0 bad=0
for r in $rows; do
  n=$((n + 1))
  e=
  if grep -q '^embedded' "$W/b/$r.embed.log" 2>/dev/null; then e=" embedded" emb=$((emb + 1)); fi
  if [ ! -s "$W/a/$r.out" ] && [ ! -s "$W/b/$r.out" ] && [ ! -s "$W/a/$r.trace" ] && [ ! -s "$W/b/$r.trace" ]; then
    echo "$r none$e"
    bad=$((bad + 1))
    continue
  fi
  d=
  for f in out trace; do
    c=$(cmp "$W/a/$r.$f" "$W/b/$r.$f" 2>&1) || d="$d DIFF $f: $c"
  done
  if [ -z "$d" ]; then
    echo "$r same$e"
    same=$((same + 1))
  else
    echo "$r$d$e"
    bad=$((bad + 1))
  fi
done
echo "summary: kind=$K rows=$n same=$same embedded=$emb other=$bad"
[ "$bad" = 0 ]
