#!/usr/bin/env bash
# cycle 115 (w1-envthr): hvcc mode (C3) must emit master 9fe0eb4e's IR. Copied from
# crates/pdlang-codegen/testdata/pdsends-cycle114/irdiff_hvcc.sh; the rows are every row of harness/corpus*.txt, every
# harness/forms/probes/*.pd and every committed probe under harness/testdata/*/probes/ that holds an `env~` or a
# `threshold~` (this cycle's probes included), plus every row of harness/corpus.txt.
# Both binaries get -fcompat=hvcc on every emit (driver -S -emit-llvm, render-emit-mul, render-emit-mul with noise
# seeds, render-emit-ctx, driver thumbv7em). Equal = same IR text, same exit code, same stderr.
# Inside the image, from the worktree root: irdiff_hvcc.sh <master pdlang> <branch pdlang> [out]
set -u
base="$1"; new="$2"; out="${3:-$SCRATCH_DIR/irdiff_hvcc}"
mkdir -p "$out"
sel='env~|threshold~'
rows=$( (cat harness/corpus*.txt | grep -v '^\s*#' | awk 'NF {print $1}' | while read -r p; do
           [ -f "$p" ] && grep -qE "$sel" "$p" && echo "$p"; done;
         cat harness/corpus.txt | grep -v '^\s*#' | awk 'NF {print $1}';
         grep -lE "$sel" harness/forms/probes/*.pd harness/testdata/*/probes/*.pd) | sort -u)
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
echo "rows=$n (with env~ or threshold~: $nsel) comparisons=$((same + diffs)) identical=$same differing=$diffs"
for kind in drv mul muls ctx arm; do
  echo "$kind: exit 0 on $(cat "$out"/*.$kind.new.rc 2>/dev/null | grep -c '^0$') rows"
done
