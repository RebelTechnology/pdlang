#!/bin/sh
# native_rows.sh <pdlang>: the suite's native rows that link the externals runtime (tests/cases/externals.mk,
# extpath.mk, swext.mk; every row of theirs but the -wasm32 and -thumbv7em ones), rendered twice and compared file by
# file:
#   A  this tree's tests/tools/render.sh: the patch object, then the runtime as an object (extrt.o) or, for an
#      `-extlib` row, the archive libpdlang_ext.a;
#   B  a copy of the tree with render-embed.patch applied: the runtime's bitcode (lib.sh `rt_bc native`, rewritten by
#      extrt_group --sections --comdat pdlang_extrt_1) linked into the patch's module, one object, no runtime object.
# Prints one line per row, `same`, `DIFF <file>: <cmp's first difference>` or `none` (no output on either side), with
# `embedded` when B linked the runtime into the module, then a summary; exit 0 when every row is the same.
#
#   ci/container.sh run sh research/extrt-embed/native_rows.sh $SCRATCH_DIR/t_pdlang/release/pdlang
#
# Needs SCRATCH_DIR and PDLANG_GOLDEN_CACHE (the suite's golden cache, as the tests gate). Work files in $EE/rows.
set -u
P=${1:?usage: native_rows.sh <pdlang>}
. research/extrt-embed/lib.sh
W=$EE/rows
rm -rf "$W"
mkdir -p "$W"

rows=$(python3 tests/tools/cases.py --rows tests/cases/externals.mk tests/cases/extpath.mk tests/cases/swext.mk \
  | tr ' ' '\n' | grep -v -e '-wasm32$' -e '-thumbv7em$' | grep . | tr '\n' ' ')
echo "rows: $(echo "$rows" | wc -w)"

# the copy of the tree, render.sh patched
mkdir -p "$W/tree"
tar --exclude=./.git -cf - . | tar -xf - -C "$W/tree"
# the copy is no repository: git apply patches it as a plain directory (the image has no `patch`)
(cd "$W/tree" && rm -f .git && git apply research/extrt-embed/render-embed.patch) > "$W/patch.log" 2>&1 \
  || { cat "$W/patch.log"; exit 2; }

group_tool || exit 2
rt_bc native "$W/extrt.bc" || exit 2
"$EE/extrt_group" "$W/extrt.bc" "$W/extrt.g.bc" --sections --comdat pdlang_extrt_1 || exit 2

mk() {
  make -C "$1" check ROWS="$rows" PDLANG="$P" BUILD="$2" GOLDEN="$W/golden" GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE" -j4 \
    > "$2.log" 2>&1
  echo "make $1: exit $? ($2.log)"
}
mk tests "$W/a"
EXTRT_BC=$W/extrt.g.bc mk "$W/tree/tests" "$W/b"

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
echo "summary: rows=$n same=$same embedded=$emb other=$bad"
[ "$bad" = 0 ]
