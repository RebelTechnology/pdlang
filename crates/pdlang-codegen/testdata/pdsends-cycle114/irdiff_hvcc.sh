#!/usr/bin/env bash
# cycle 114 (w2-sends): hvcc mode (C3) must emit master's IR. Copied from
# 35ea9b65:harness/evidence/pdsnapshot-cycle113/irdiff_hvcc.sh; the probe set is every committed probe under
# harness/testdata/*/probes/ that holds a `;` message part or a `list store` (instead of a snapshot~).
# Both binaries get -fcompat=hvcc on every emit (driver -S -emit-llvm, render-emit-mul, render-emit-mul with noise
# seeds, render-emit-ctx, driver thumbv7em). Rows: every row of harness/corpus.txt, corpus-errors.txt and
# corpus-negative.txt, plus those probes.
# Inside the image, from the worktree root: irdiff_hvcc.sh <master pdlang> <branch pdlang> [out]
set -u
base="$1"; new="$2"; out="${3:-$SCRATCH_DIR/irdiff_hvcc}"
mkdir -p "$out"
sel='\\;|list store'
rows=$( (cat harness/corpus.txt harness/corpus-errors.txt harness/corpus-negative.txt | grep -v '^\s*#' | awk 'NF {print $1}';
         grep -lE "$sel" harness/testdata/*/probes/*.pd) | sort -u)
n=0; same=0; diffs=0; nsel=0
for p in $rows; do
  [ -f "$p" ] || continue
  n=$((n + 1))
  grep -qE "$sel" "$p" && nsel=$((nsel + 1))
  k=$(echo "$p" | tr '/' '_')
  nn=$(grep -c ' noise~' "$p"); seeds=$(seq -s, 1 "$nn" 2>/dev/null)
  for kind in drv mul muls ctx arm; do
    [ $kind = muls ] && [ "$nn" = 0 ] && continue
    for who in base new; do
      bin=$base; [ $who = new ] && bin=$new
      f="$out/$k.$kind.$who"
      case $kind in
        drv)  "$bin" -S -emit-llvm -fcompat=hvcc "$p" -o "$f.ll" >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        mul)  "$bin" render-emit-mul "$p" "$f.o" "$f.ll" -fcompat=hvcc >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        muls) "$bin" render-emit-mul "$p" "$f.o" "$f.ll" "--noise-seed=$seeds" -fcompat=hvcc >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        ctx)  "$bin" render-emit-ctx "$p" "$f.o" "$f.ll" -fcompat=hvcc >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
        arm)  "$bin" -S -emit-llvm -fcompat=hvcc --target=thumbv7em-none-eabihf "$p" -o "$f.ll" >/dev/null 2>"$f.err"; echo $? >"$f.rc" ;;
      esac
      [ -f "$f.ll" ] || : >"$f.ll"
    done
    b="$out/$k.$kind.base"; c="$out/$k.$kind.new"
    if cmp -s "$b.ll" "$c.ll" && cmp -s "$b.rc" "$c.rc" \
       && [ "$(sed 's/\.\(base\|new\)\././g' "$b.err")" = "$(sed 's/\.\(base\|new\)\././g' "$c.err")" ]; then
      same=$((same + 1))
    else
      diffs=$((diffs + 1)); echo "DIFF $kind $p (rc $(cat "$b.rc") vs $(cat "$c.rc"))"
    fi
  done
done
echo "rows=$n (with ; or list store: $nsel) comparisons=$((same + diffs)) identical=$same differing=$diffs"
for kind in drv mul muls ctx arm; do
  echo "$kind: exit 0 on $(cat "$out"/*.$kind.new.rc 2>/dev/null | grep -c '^0$') rows"
done
