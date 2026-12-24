#!/bin/sh
# tests/tools/test_irdiff_mode.sh: tests/tools/irdiff_mode.sh's stderr and IR compare, on fake pdlang binaries (no build, any
# host; ci/run.sh quick runs it). In a scratch tree holding only three probes, tests/corpus/pats/probes/<row>.pd:
#   pkeep   both sides print the same lowering refusal                          -> identical
#   plist   the refusal differs only in its `expected <list> (<list> scope)`    -> identical, counted same-errlist
#   pother  another stderr text differs                                         -> DIFF on every kind
# Each row has no noise~ and no .hvseed.txt, so it runs 4 kinds (drv mul ctx arm). Then the selector (`--tag`):
# a name after a library prefix (`else/popmenu`) is selected, a longer name is not, and `floatatom` / `symbolatom` /
# `listbox` select Pd's atom-box records. Then a mode spec's driver flags
# (`--spec-flags`), the same as tests/tools/inexact/leg.py's for every spec. Then `--base-tree`: a base tree of two rows
# and a branch tree of those plus pnew, on fakes that accept everything but the patches they are told to refuse (the
# new binary refuses pnew; a second one pold1 too): tag=new, the new-rows line and the exit code with and without an
# old row differing, the same trees without the option, and its two usage errors. Then `--allow-lift`: a row the base
# refuses and the branch compiles is tag=lifted (exit 0 with the flag, exit 1 without), a row the base compiled and the
# branch refuses stays outside the lifted count, and its three usage errors (--modes, no --base-tree, hvcc mode); a row
# refused on both sides with the same code whose refusal text moved on is tag=moved (exit 0 with the flag, a DIFF and
# exit 1 without), one whose code differs (15 vs 1) stays outside. Then
# the IR compare under local value renaming: a pair differing only in each function's local value numbering is
# identical and counted same-names=1; a pair swapping two instructions, one changing a constant and one renaming a
# global are each a DIFF. Then the `<stem>.default-receive` marker, on fakes that record their argv: the marked row's
# render kinds run without --host-receive-all on both sides, an unmarked row's keep it. Then `--keep-names` on those
# rows: the same counts, one `-O0` driver emit per row and side written to <out>/names/. Then `--drop-warning`: a
# named warning's blocks (driver kinds) are dropped from the compare, a kept block after one stays, the render kinds'
# unnamed line still differs, the option repeats, a malformed name is a usage error. Then `--drop-mode-help`: a
# comparison differing only by the driver's other-mode `help:` line is a DIFF without it and identical with it
# (counted), one differing by another text too stays a DIFF, another spelling is a usage error, the two-mode form takes
# it. Then `--drop-warning` and the closing count lines: a warning-only change with its `generated.` and `note:` count
# lines is identical once dropped (the singular kept, both lines gone, the error count kept), and stays a DIFF when a
# kept warning is added too. Then the suite rows, in a
# fabricated tests/ tree: a RECEIVE_ALL row and an EXT_PATH row are built with those flags (drv and arm only),
# a plain row with neither, an abstraction no row names is not listed, an hvcc-only row is listed in hvcc mode only
# (with --host-receive-all, its hvcc golden), --base-tree labels a suite row by its committed path and lists a new one
# holding no selected class (a selection no row holds lists no suite row without --base-tree). Then patches outside the
# repository (SOURCE arguments): each file is one row on drv and arm, its receive flag per mode the union of its
# patches', never new under --base-tree; an unset variable gives one note and no row. Then `stderr-only=`: a differing comparison with the
# same IR and exit code counts (pother, a moved refusal), one with another exit code or IR does not. Then
# `--base-arg` / `--branch-arg`: an argument reaches that side's drv and arm emits only (the render kinds skipped), an
# IR change and a stderr-only change on one side differ, the same arguments on both sides are identical, a missing
# ARG is a usage error. Then the flat sets: the `*.pd` of a folder tests/tools/irdiff-sets.txt lists are rows on every
# kind, an abstraction one of them uses, an unlisted folder's and a sub-folder's are not, a listed folder that does
# not exist is exit 2. Exit 0 when
# every check holds.
#   sh tests/tools/test_irdiff_mode.sh [path/to/irdiff_mode.sh]   (default: the one beside this file)
set -u
here=$(cd "$(dirname "$0")" && pwd)
script=${1:-$here/irdiff_mode.sh}
script=$(cd "$(dirname "$script")" && pwd)/$(basename "$script")
t=$(mktemp -d "${SCRATCH_DIR:-${TMPDIR:-/tmp}}/test_irdiff_mode.XXXXXX") || exit 1
trap 'rm -rf "$t"' EXIT
mkdir -p "$t/tests/corpus/pats/probes"
for r in pkeep plist pother; do
  printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' \
    > "$t/tests/corpus/pats/probes/$r.pd"
done
# fake SIDE LIST OTHER: a pdlang that runs `--version` and refuses every patch (exit 1) with a side-specific stderr.
fake () {
  f="$t/pdlang_$1"
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo 'p=""; for a in "$@"; do case "$a" in *.pd) p=$a ;; esac; done'
    echo 'case "$p" in'
    echo "  *pkeep.pd) echo 'error: node 2 inlet 0 is driven by \`rfft~\`, expected osc~/sig~ (osc~/sig~/s~ scope)' >&2 ;;"
    echo "  *plist.pd) echo 'error: node 2 inlet 0 is driven by \`rfft~\`, expected $2 ($2/s~/r~ scope)' >&2 ;;"
    echo "  *pother.pd) echo 'error: $3' >&2 ;;"
    echo 'esac'
    echo 'exit 1'
  } > "$f"
  chmod +x "$f"
}
fake base 'osc~/sig~' 'unknown argument a'
fake new 'osc~/sig~/rsqrt~' 'unknown argument b'
log="$t/irdiff.log"
(cd "$t" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_base" "$t/pdlang_new" "$t/out" --all) \
  > "$log" 2>&1
rc=$?
bad=0
check () {  # check NAME CONDITION...: run CONDITION, report it
  name=$1; shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; bad=$((bad + 1)); fi
}
has () { grep -qF -- "$1" "$log"; }
hasnt () { ! grep -qF -- "$1" "$log"; }
check "the run exits 1 (some comparison differs), rc=$rc" [ "$rc" = 1 ]
check "the summary counts 12 comparisons: 8 identical, 4 of them same-errlist, 4 differing" \
  has "rows=3 (with a selected object: 3) comparisons=12 identical=8 same-errlist=4 same-names=0 differing=4"
for k in drv mul ctx arm; do
  check "pother: another stderr change is a DIFF ($k)" has "DIFF $k tests/corpus/pats/probes/pother.pd (rc 1 vs 1)"
done
check "plist: a change only in the class lists is no DIFF" hasnt "tests/corpus/pats/probes/plist.pd"
check "pkeep: an unchanged stderr is no DIFF" hasnt "tests/corpus/pats/probes/pkeep.pd"
# The selector after a library prefix (--tag, no pdlang): `--sel popmenu` selects `else/popmenu` with or without
# arguments and a bare `popmenu`, never a longer name with or without a prefix.
mkdir -p "$t/sel"
pat () { printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 %s;\n#X obj 10 40 dac~;\n' "$2" > "$t/sel/$1.pd"; }
pat ppre 'else/popmenu'
pat pprearg 'else/popmenu 1 2'
pat pbare 'popmenu'
pat plonger 'popmenu2'
pat pprelonger 'else/xpopmenu'
pat pdefault 'else/metro 100'
tlog="$t/tag.log"
(cd "$t" && bash "$script" --tag --sel popmenu sel/ppre.pd sel/pprearg.pd sel/pbare.pd sel/plonger.pd \
  sel/pprelonger.pd) > "$tlog" 2>&1
(cd "$t" && bash "$script" --tag sel/pdefault.pd sel/plonger.pd) >> "$tlog" 2>&1
tags=$(tr '\n' ' ' < "$tlog")
check "--sel popmenu after a library prefix: own, own, own, none, none; the default selector too ($tags)" \
  [ "$tags" = "own sel/ppre.pd own sel/pprearg.pd own sel/pbare.pd none sel/plonger.pd none sel/pprelonger.pd own sel/pdefault.pd none sel/plonger.pd " ]
# Pd's atom boxes are records of their own (`#X floatatom`, `#X symbolatom`, `#X listbox`): `--sel floatatom` /
# `symbolatom` / `listbox` (or an alternation naming them) selects them; another record kind (`#X msg`) never is
# selected by its keyword, and a name the selector does not match whole selects no atom box.
atom () { printf '#N canvas 0 0 450 300 12;\n#X %s 10 10 5 0 0 0 - - - 0;\n#X obj 10 40 dac~;\n' "$2" > "$t/sel/$1.pd"; }
atom pfa floatatom
atom psa symbolatom
atom plb listbox
printf '#N canvas 0 0 450 300 12;\n#X msg 10 10 1;\n#X obj 10 40 dac~;\n' > "$t/sel/pmsg.pd"
alog="$t/tag_atoms.log"
(cd "$t" && bash "$script" --tag --sel floatatom sel/pfa.pd sel/psa.pd sel/plb.pd) > "$alog" 2>&1
(cd "$t" && bash "$script" --tag --sel 'symbolatom|listbox' sel/pfa.pd sel/psa.pd sel/plb.pd) >> "$alog" 2>&1
(cd "$t" && bash "$script" --tag --sel msg sel/pmsg.pd) >> "$alog" 2>&1
(cd "$t" && bash "$script" --tag --sel atom sel/pfa.pd) >> "$alog" 2>&1
tags=$(tr '\n' ' ' < "$alog")
check "--sel selects the atom boxes' own records by their names only ($tags)" \
  [ "$tags" = "own sel/pfa.pd none sel/psa.pd none sel/plb.pd none sel/pfa.pd own sel/psa.pd own sel/plb.pd none sel/pmsg.pd none sel/pfa.pd " ]
# A mode spec's driver flags (--spec-flags, no pdlang): the inexact flags keep their own name, their leading `f`
# optional, any other flag is -f<flag>; tests/tools/inexact/leg.py's driver_args() reads every spec the same way.
specs="pdlang+fmath=host pdlang+math=host libpd+fprecision=single pdlang+precision=single hvcc+fast-math
libpd+fprecision=single+fmath=host pdlang+fast-math+math=host libpd"
flog="$t/flags.log"
# shellcheck disable=SC2086  # the specs are words without spaces or globs
(cd "$t" && bash "$script" --spec-flags $specs) > "$flog" 2>&1
check "--spec-flags: -fmath=host / -fprecision=single, f optional; -ffast-math" [ "$(tr '\n' '|' < "$flog")" = \
"-fcompat=pdlang -fmath=host|-fcompat=pdlang -fmath=host|-fcompat=libpd -fprecision=single|\
-fcompat=pdlang -fprecision=single|-fcompat=hvcc -ffast-math|-fcompat=libpd -fprecision=single -fmath=host|\
-fcompat=pdlang -ffast-math -fmath=host|-fcompat=libpd|" ]
# shellcheck disable=SC2086
legf=$(python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import leg
for s in sys.argv[2:]: print(" ".join(leg.driver_args(s)))' "$here/inexact" $specs 2>&1 | tr '\n' '|')
check "leg.py's driver_args() gives the same flags for every spec" [ "$legf" = "$(tr '\n' '|' < "$flog")" ]
(cd "$t" && bash "$script" --spec-flags 'pdlang+' > /dev/null 2>&1); src=$?
check "--spec-flags: a malformed spec is a usage error (rc=$src)" [ "$src" = 2 ]
# --base-tree: a base tree holding two rows (pold1, pold2), a branch tree holding those and pnew. Both fake binaries
# accept every patch (exit 0, no output) except the ones the second fake refuses with the same text on every kind.
#   fake2 NAME REFUSED...: a pdlang that refuses (exit 1) the REFUSED patches and accepts any other.
mkdir -p "$t/base/tests/corpus/pats/probes" "$t/br/tests/corpus/pats/probes"
for r in pold1 pold2 pnew; do
  printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' \
    > "$t/br/tests/corpus/pats/probes/$r.pd"
done
for r in pold1 pold2; do
  cp "$t/br/tests/corpus/pats/probes/$r.pd" "$t/base/tests/corpus/pats/probes/$r.pd"
done
fake2 () {
  f="$t/pdlang_$1"; shift
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo 'p=""; for a in "$@"; do case "$a" in *.pd) p=$a ;; esac; done'
    echo 'case "$p" in'
    for r in "$@"; do echo "  *$r.pd) echo 'error: refused $r' >&2; exit 1 ;;"; done
    echo 'esac'
    echo 'exit 0'
  } > "$f"
  chmod +x "$f"
}
fake2 b2
fake2 n2 pnew
fake2 n2old pnew pold1
b2log="$t/basetree.log"; b3log="$t/basetree_old.log"; b4log="$t/basetree_none.log"
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2" "$t/pdlang_n2" "$t/out2" --all \
  --base-tree "$t/base") > "$b2log" 2>&1; rc2=$?
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2" "$t/pdlang_n2old" "$t/out3" \
  --base-tree "$t/base" --all) > "$b3log" 2>&1; rc3=$?
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2" "$t/pdlang_n2" "$t/out4" --all) \
  > "$b4log" 2>&1; rc4=$?
hasf () { grep -qF -- "$2" "$1"; }
hasntf () { ! grep -qF -- "$2" "$1"; }
check "--base-tree: only the new row differs: exit 0 (rc=$rc2)" [ "$rc2" = 0 ]
check "--base-tree: the new row's DIFF line ends tag=new" hasf "$b2log" "DIFF drv tests/corpus/pats/probes/pnew.pd (rc 0 vs 1) tag=new"
check "--base-tree: the summary counts 12 comparisons, 4 differing" \
  hasf "$b2log" "rows=3 (with a selected object: 3) comparisons=12 identical=8 same-errlist=0 same-names=0 differing=4"
check "--base-tree: new-rows=1 differing-new=4 differing-outside-new=0" \
  hasf "$b2log" "base-tree $t/base: new-rows=1 differing-new=4 differing-outside-new=0"
check "--base-tree: the by-tag list counts the new row" hasf "$b2log" "tag new: 1 rows"
check "--base-tree: no old row differs" hasntf "$b2log" "tests/corpus/pats/probes/pold"
check "--base-tree: an old row that differs fails, exit 1 (rc=$rc3)" [ "$rc3" = 1 ]
check "--base-tree: old row differing-outside-new=4, differing-new=4" \
  hasf "$b3log" "base-tree $t/base: new-rows=1 differing-new=4 differing-outside-new=4"
check "--base-tree: an old row's DIFF line keeps its own tag" \
  hasf "$b3log" "DIFF drv tests/corpus/pats/probes/pold1.pd (rc 0 vs 1) tag=own"
check "--base-tree: the new row is still tag=new beside it" \
  hasf "$b3log" "DIFF drv tests/corpus/pats/probes/pnew.pd (rc 0 vs 1) tag=new"
check "without --base-tree the same trees give exit 1 (rc=$rc4)" [ "$rc4" = 1 ]
check "without --base-tree the new row is tag=own" hasf "$b4log" "DIFF drv tests/corpus/pats/probes/pnew.pd (rc 0 vs 1) tag=own"
check "without --base-tree there is no base-tree line" hasntf "$b4log" "base-tree"
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" --modes libpd,hvcc "$t/pdlang_b2" --base-tree "$t/base" --all) > /dev/null 2>&1; mrc=$?
check "--modes with --base-tree is a usage error (rc=$mrc)" [ "$mrc" = 2 ]
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2" "$t/pdlang_n2" --base-tree "$t/nodir") > /dev/null 2>&1; nrc=$?
check "--base-tree DIR that is no directory is a usage error (rc=$nrc)" [ "$nrc" = 2 ]
# --allow-lift: the base refuses pold1, the branch compiles it (a lift) and refuses pnew (a new row); a second
# branch refuses pold1 and pold2 where the base compiled pold2 (a regression the flag must not hide).
fake2 b2lift pold1
fake2 n2lift pnew
fake2 n2reg pnew pold2
l1log="$t/lift.log"; l2log="$t/lift_off.log"; l3log="$t/lift_reg.log"
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2lift" "$t/pdlang_n2lift" "$t/out5" --all \
  --base-tree "$t/base" --allow-lift) > "$l1log" 2>&1; lrc1=$?
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2lift" "$t/pdlang_n2lift" "$t/out6" --all \
  --base-tree "$t/base") > "$l2log" 2>&1; lrc2=$?
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2lift" "$t/pdlang_n2reg" "$t/out7" --all \
  --base-tree "$t/base" --allow-lift) > "$l3log" 2>&1; lrc3=$?
check "--allow-lift: a row the base refuses and the branch compiles is lifted, exit 0 (rc=$lrc1)" [ "$lrc1" = 0 ]
check "--allow-lift: its DIFF line ends tag=lifted" hasf "$l1log" "DIFF drv tests/corpus/pats/probes/pold1.pd (rc 1 vs 0) tag=lifted"
check "--allow-lift: the new row keeps tag=new" hasf "$l1log" "DIFF drv tests/corpus/pats/probes/pnew.pd (rc 0 vs 1) tag=new"
check "--allow-lift: new-rows=1 differing-new=4 lifted=4 moved=0 differing-outside-new=0" \
  hasf "$l1log" "base-tree $t/base: new-rows=1 differing-new=4 lifted=4 moved=0 differing-outside-new=0"
check "--allow-lift: the by-tag list counts the lifted and the new row" \
  sh -c "grep -qF 'tag lifted: 1 rows' '$l1log' && grep -qF 'tag new: 1 rows' '$l1log' && grep -qF 'lifted tests/corpus/pats/probes/pold1.pd drv,mul,ctx,arm' '$l1log'"
check "--allow-lift: the lifted row is in no other tag" hasntf "$l1log" "own tests/corpus/pats/probes/pold1.pd"
check "without --allow-lift the same lift is differing-outside-new=4, exit 1 (rc=$lrc2)" \
  sh -c "[ '$lrc2' = 1 ] && grep -qF 'differing-new=4 differing-outside-new=4' '$l2log'"
check "without --allow-lift its DIFF line is tag=own and there is no lifted count" \
  sh -c "grep -qF 'DIFF drv tests/corpus/pats/probes/pold1.pd (rc 1 vs 0) tag=own' '$l2log' && ! grep -qF lifted '$l2log'"
check "--allow-lift: a row the base compiled and the branch refuses stays outside-new, exit 1 (rc=$lrc3)" \
  sh -c "[ '$lrc3' = 1 ] && grep -qF 'lifted=4 moved=0 differing-outside-new=4' '$l3log' && grep -qF 'DIFF drv tests/corpus/pats/probes/pold2.pd (rc 0 vs 1) tag=own' '$l3log'"
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" --modes libpd,pdlang "$t/pdlang_b2" --base-tree "$t/base" --allow-lift --all) \
  > /dev/null 2>&1; arc1=$?
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" --modes libpd,pdlang "$t/pdlang_b2" --allow-lift --all) > /dev/null 2>&1; arc2=$?
check "--allow-lift with --modes is a usage error (rc=$arc1, without --base-tree too: rc=$arc2)" [ "$arc1$arc2" = 22 ]
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2" "$t/pdlang_n2" --all --allow-lift) > /dev/null 2>&1; arc3=$?
check "--allow-lift without --base-tree is a usage error (rc=$arc3)" [ "$arc3" = 2 ]
alog="$t/lift_hvcc.log"
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" hvcc "$t/pdlang_b2" "$t/pdlang_n2" --all --base-tree "$t/base" --allow-lift) \
  > "$alog" 2>&1; arc4=$?
check "--allow-lift in hvcc mode is refused, exit 2 (rc=$arc4)" sh -c "[ '$arc4' = 2 ] && grep -qF 'refused in hvcc mode' '$alog'"
# --allow-lift and a moved refusal: the fakes refuse pold1 on render-emit-ctx only (one comparison) and accept every
# other emit. The base refuses with rc 15 at `line~`; the branch (n4) with rc 15 at the next refused box `snapshot~`
# (moved), a second branch (n4rc) with rc 1 at it (the code differs: not moved).
#   fake4 NAME RC TEXT: pold1's render-emit-ctx prints a warning line, then `error: TEXT`, and exits RC.
fake4 () {
  f="$t/pdlang_$1"
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo 'p=""; for a in "$@"; do case "$a" in *.pd) p=$a ;; esac; done'
    echo "case \"\$1 \$p\" in *render-emit-ctx*pold1.pd) echo 'warning: a note' >&2; echo 'error: $3' >&2; exit $2 ;; esac"
    echo 'exit 0'
  } > "$f"
  chmod +x "$f"
}
fake4 b4 15 'node 3 (line~) is refused'
fake4 n4 15 'node 5 (snapshot~) is refused'
fake4 n4rc 1 'node 5 (snapshot~) is refused'
m1log="$t/moved.log"; m2log="$t/moved_off.log"; m3log="$t/moved_rc.log"
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b4" "$t/pdlang_n4" "$t/out9" --all \
  --base-tree "$t/base" --allow-lift) > "$m1log" 2>&1; mrc1=$?
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b4" "$t/pdlang_n4" "$t/out10" --all \
  --base-tree "$t/base") > "$m2log" 2>&1; mrc2=$?
(cd "$t/br" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b4" "$t/pdlang_n4rc" "$t/out11" --all \
  --base-tree "$t/base" --allow-lift) > "$m3log" 2>&1; mrc3=$?
check "moved: a refusal that moved to the next box is not a failure, exit 0 (rc=$mrc1)" [ "$mrc1" = 0 ]
check "moved: new-rows=1 differing-new=0 lifted=0 moved=1 differing-outside-new=0" \
  hasf "$m1log" "base-tree $t/base: new-rows=1 differing-new=0 lifted=0 moved=1 differing-outside-new=0"
check "moved: its DIFF line ends tag=moved, then each side's first error: line" \
  sh -c "grep -A2 -F 'DIFF ctx tests/corpus/pats/probes/pold1.pd (rc 15 vs 15) tag=moved' '$m1log' | tr '\n' '|' \
    | grep -qxF 'DIFF ctx tests/corpus/pats/probes/pold1.pd (rc 15 vs 15) tag=moved|  base: error: node 3 (line~) is refused|  new:  error: node 5 (snapshot~) is refused|'"
check "moved: the by-tag list counts the moved row under moved only" \
  sh -c "grep -qF 'tag moved: 1 rows' '$m1log' && grep -qxF 'moved tests/corpus/pats/probes/pold1.pd ctx' '$m1log' && ! grep -qF 'own tests/corpus/pats/probes/pold1.pd' '$m1log'"
check "moved: without --allow-lift the moved refusal is a DIFF, exit 1 (rc=$mrc2)" \
  sh -c "[ '$mrc2' = 1 ] && grep -qF 'differing-new=0 differing-outside-new=1' '$m2log' && grep -qxF 'DIFF ctx tests/corpus/pats/probes/pold1.pd (rc 15 vs 15) tag=own' '$m2log' && ! grep -qF moved '$m2log'"
check "moved: refused on both sides with another code (15 vs 1) stays in m, exit 1 (rc=$mrc3)" \
  sh -c "[ '$mrc3' = 1 ] && grep -qF 'lifted=0 moved=0 differing-outside-new=1' '$m3log' && grep -qxF 'DIFF ctx tests/corpus/pats/probes/pold1.pd (rc 15 vs 1) tag=own' '$m3log'"
# Local value names and the default-receive marker: six rows, every kind exits 0 with no stderr. The fakes write the
# IR text of $t/ll/<row>.<side>.ll on render-emit-ctx (plain.ll when there is none, and on every other kind) and
# append their argv to $t/argv.log. Against the base side's IR (lldef with the base names):
#   pnames   only the local value names differ (renumbered, a label and an unnumbered name renamed, a second
#            function's numbering restarted)                                   -> identical, same-names=1
#   pswap    @f's two loads swapped, each keeping its name                     -> DIFF ctx
#   pconst   a constant changed                                                -> DIFF ctx
#   pglob    a global renamed                                                  -> DIFF ctx
#   pmark    holds pmark.default-receive: its render kinds have no --host-receive-all, on both sides
#   pnomark  no marker: its render kinds keep --host-receive-all
mkdir -p "$t/nm/tests/corpus/pats/probes" "$t/ll"
for r in pnames pswap pconst pglob pmark pnomark; do
  printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' \
    > "$t/nm/tests/corpus/pats/probes/$r.pd"
done
: > "$t/nm/tests/corpus/pats/probes/pmark.default-receive"
# lldef FILE A B BC BB S N2 CONST G SWAP: a module of a named type, a global G and two functions; A, B, BC, S
# locals of @f (two loads, swapped when SWAP=1), BB its second block's label, N2 the number of @h's one local.
lldef () {
  {
    echo '%struct.C = type { float, i32 }'
    echo "@$9 = global float 0.000000e+00"
    echo 'define void @f(ptr %ctx, i32 %n) {'
    echo 'entry:'
    la="  %$2 = load float, ptr %ctx, align 4"; lb="  %$3 = load i32, ptr @$9, align 4"
    if [ "${10}" = 1 ]; then echo "$lb"; echo "$la"; else echo "$la"; echo "$lb"; fi
    echo "  %$4 = fadd float %$2, $8"
    echo "  store float %$4, ptr @$9, align 4"
    echo "  br label %$5"
    echo "$5:                                ; preds = %entry"
    echo "  %$6 = getelementptr %struct.C, ptr %ctx, i32 %n"
    echo '  ret void'
    echo '}'
    echo 'define void @h(ptr %0) {'
    echo "  %$7 = load float, ptr %0, align 4"
    echo '  ret void'
    echo '}'
  } > "$1"
}
lldef "$t/ll/plain.ll" a7 b8 bc9 bb3 s 2 1.000000e+00 g 0
for r in pnames pswap pconst pglob; do cp "$t/ll/plain.ll" "$t/ll/$r.base.ll"; done
lldef "$t/ll/pnames.new.ll" a12 b4 bc11 bb5 t 3 1.000000e+00 g 0
lldef "$t/ll/pswap.new.ll" a7 b8 bc9 bb3 s 2 1.000000e+00 g 1
lldef "$t/ll/pconst.new.ll" a7 b8 bc9 bb3 s 2 2.000000e+00 g 0
lldef "$t/ll/pglob.new.ll" a7 b8 bc9 bb3 s 2 1.000000e+00 g2 0
# fake3 SIDE: a pdlang that accepts every patch and writes the IR text above to its .ll argument.
fake3 () {
  f="$t/pdlang_nm$1"
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo "echo \"$1 \$*\" >> '$t/argv.log'"
    echo 'p=""; ll=""; for a in "$@"; do case "$a" in *.pd) p=$a ;; *.ll) ll=$a ;; esac; done'
    echo "src='$t/ll/plain.ll'; r=\$(basename \"\$p\" .pd)"
    echo "[ \"\$1\" = render-emit-ctx ] && [ -f '$t/ll/'\"\$r.$1.ll\" ] && src='$t/ll/'\"\$r.$1.ll\""
    echo 'cp "$src" "$ll"'
    echo 'exit 0'
  } > "$f"
  chmod +x "$f"
}
fake3 base
fake3 new
nlog="$t/names.log"
(cd "$t/nm" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_nmbase" "$t/pdlang_nmnew" "$t/out8" --all) \
  > "$nlog" 2>&1; nrc=$?
check "names: pswap, pconst, pglob differ: exit 1 (rc=$nrc)" [ "$nrc" = 1 ]
check "names: 24 comparisons, 21 identical, 1 of them same-names, 3 differing" \
  hasf "$nlog" "rows=6 (with a selected object: 6) comparisons=24 identical=21 same-errlist=0 same-names=1 differing=3"
check "names: pnames, differing only in local value names, is no DIFF" hasntf "$nlog" "tests/corpus/pats/probes/pnames.pd"
check "names: two instructions swapped is a DIFF" hasf "$nlog" "DIFF ctx tests/corpus/pats/probes/pswap.pd (rc 0 vs 0)"
check "names: a changed constant is a DIFF" hasf "$nlog" "DIFF ctx tests/corpus/pats/probes/pconst.pd (rc 0 vs 0)"
check "names: a renamed global is a DIFF" hasf "$nlog" "DIFF ctx tests/corpus/pats/probes/pglob.pd (rc 0 vs 0)"
check "names: without --keep-names there is no names dir and no keep-names line" \
  sh -c "[ ! -d '$t/out8/names' ] && ! grep -qF keep-names '$nlog'"
# --keep-names on the same rows and fakes: the comparisons and their counts are unchanged, and each row gets one more
# emit per side, `-S -emit-llvm -O0`, written to <out>/names/<key>.<side>.ll.
: > "$t/argv.log"; klog="$t/keepnames.log"
(cd "$t/nm" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_nmbase" "$t/pdlang_nmnew" "$t/out16" --all \
  --keep-names) > "$klog" 2>&1; krc=$?
check "keep-names: the same exit code and summary as without it (rc=$krc)" \
  sh -c "[ '$krc' = 1 ] && grep -qF 'rows=6 (with a selected object: 6) comparisons=24 identical=21 same-errlist=0 same-names=1 differing=3' '$klog'"
check "keep-names: the keep-names line counts 6 rows, every emit exit 0" \
  hasf "$klog" "keep-names $t/out16/names: rows=6 base-exit0=6 new-exit0=6"
check "keep-names: 12 -O0 driver emits (6 rows, 2 sides), each -S -emit-llvm" \
  [ "$(grep -c -- '-S -emit-llvm -O0 -fcompat=libpd ' "$t/argv.log"):$(grep -c -- '-O0' "$t/argv.log")" = 12:12 ]
check "keep-names: each side's IR is in names/<key>.<side>.ll" \
  sh -c "cmp -s '$t/out16/names/tests_corpus_pats_probes_pnames.pd.base.ll' '$t/ll/plain.ll' && [ -f '$t/out16/names/tests_corpus_pats_probes_pglob.pd.new.ll' ] && [ \"\$(cat '$t/out16/names/tests_corpus_pats_probes_pglob.pd.new.rc')\" = 0 ]"
# --drop-warning: two rows; every emit exits 0, the base side prints one kept warning block (`dropped-box`) on the
# driver kinds, the new side the same block after a block of its own:
#   pdw   a `dollar-zero-value` block (warning line ending in the name, source line, caret, a note) on drv and arm, and
#         on render-emit-ctx an unnamed `pdlang: warning:` line of that warning's text
#   pdwo  an `unsent-receive` block on drv and arm
# Without the option 5 comparisons differ; dropping dollar-zero-value leaves pdw's ctx (unnamed) and pdwo's two; both
# names leave pdw's ctx alone. The kept block after a dropped one stays (else the new side would lose it: a DIFF).
mkdir -p "$t/dw/tests/corpus/pats/probes"
for r in pdw pdwo; do
  printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' \
    > "$t/dw/tests/corpus/pats/probes/$r.pd"
done
#   fake6 SIDE: the fake above; SIDE new prints the extra blocks.
fake6 () {
  f="$t/pdlang_dw$1"
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo 'p=""; for a in "$@"; do case "$a" in *.pd) p=$a ;; esac; done'
    echo 'r=$(basename "$p" .pd)'
    echo 'if [ "$1" = -S ]; then'
    if [ "$1" = new ]; then
      echo '  if [ "$r" = pdw ]; then'
      echo "    echo \"\$p:2:16: warning: \\\`f \\\$0\\\` (object 0) uses a \\\`\\\$0\\\` number as a value [-Wdollar-zero-value]\" >&2"
      echo "    echo '#X obj 10 10 f \$0;' >&2"
      echo "    echo '               ^' >&2"
      echo "    echo \"\$p:2:16: note: as hvcc does\" >&2"
      echo '  fi'
      echo '  if [ "$r" = pdwo ]; then'
      echo "    echo \"\$p:2:16: warning: \\\`r\\\` (object 0): receive \\\`pin\\\` has no in-patch sender [-Wunsent-receive]\" >&2"
      echo "    echo '#X obj 10 10 r pin;' >&2"
      echo "    echo '               ^~~' >&2"
      echo "    echo \"\$p:2:16: note: so it never fires\" >&2"
      echo '  fi'
    fi
    echo "  echo \"\$p:3:1: warning: the box is dropped [-Wdropped-box]\" >&2"
    echo "  echo '#X obj 10 40 key;' >&2"
    echo "  echo '^' >&2"
    echo 'fi'
    if [ "$1" = new ]; then
      echo "[ \"\$1 \$r\" = 'render-emit-ctx pdw' ] && echo 'pdlang: warning: pdw.pd:2:1: \`f \$0\` uses a \`\$0\` number as a value' >&2"
    fi
    echo 'exit 0'
  } > "$f"
  chmod +x "$f"
}
fake6 base
fake6 new
dwrun () {  # dwrun LOG OUT [ARGS...]
  l=$1; o=$2; shift 2
  (cd "$t/dw" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_dwbase" "$t/pdlang_dwnew" "$t/$o" --all "$@") \
    > "$l" 2>&1
}
dw0="$t/dw_off.log"; dw1="$t/dw_one.log"; dw2="$t/dw_two.log"; dw3="$t/dw_bad.log"
dwrun "$dw0" out17; dwrc0=$?
dwrun "$dw1" out18 --drop-warning dollar-zero-value; dwrc1=$?
dwrun "$dw2" out19 --drop-warning dollar-zero-value --drop-warning unsent-receive; dwrc2=$?
dwrun "$dw3" out20 --drop-warning 'Not A Name'; dwrc3=$?
check "drop-warning: without it the new blocks are 5 DIFFs, no drop-warning line (rc=$dwrc0)" \
  sh -c "[ '$dwrc0' = 1 ] && grep -qF 'comparisons=8 identical=3 same-errlist=0 same-names=0 differing=5' '$dw0' && ! grep -qF drop-warning '$dw0'"
check "drop-warning dollar-zero-value: pdw's driver kinds are identical, its unnamed ctx line and pdwo still differ" \
  sh -c "grep -qF 'comparisons=8 identical=5 same-errlist=0 same-names=0 differing=3' '$dw1' && grep -qxF 'DIFF ctx tests/corpus/pats/probes/pdw.pd (rc 0 vs 0) tag=own' '$dw1' && ! grep -q 'DIFF drv tests/corpus/pats/probes/pdw.pd\|DIFF arm tests/corpus/pats/probes/pdw.pd' '$dw1' && grep -qF 'DIFF drv tests/corpus/pats/probes/pdwo.pd' '$dw1' && grep -qF 'DIFF arm tests/corpus/pats/probes/pdwo.pd' '$dw1'"
check "drop-warning dollar-zero-value: identical-once-dropped=2" \
  hasf "$dw1" "drop-warning dollar-zero-value: identical-once-dropped=2"
check "drop-warning, two names: only pdw's ctx differs, identical-once-dropped=4 (rc=$dwrc2)" \
  sh -c "[ '$dwrc2' = 1 ] && grep -qF 'comparisons=8 identical=7 same-errlist=0 same-names=0 differing=1' '$dw2' && grep -qxF 'drop-warning dollar-zero-value,unsent-receive: identical-once-dropped=4' '$dw2'"
check "drop-warning: a NAME that is no warning name is a usage error (rc=$dwrc3)" \
  sh -c "[ '$dwrc3' = 2 ] && grep -qF 'is no warning name' '$dw3'"
check "drop-warning: the kept stderr file is unchanged (the drop is only in the compare)" \
  hasf "$t/out18/tests_corpus_pats_probes_pdw.pd.drv.new.err" "[-Wdollar-zero-value]"
# fakef NAME DIR SIDE: a pdlang whose driver emits (-S: drv, arm) print DIR/<row>.SIDE.err to stderr, when there is
# one, and exit with DIR/<row>.rc (0 when there is none); every render emit exits 0 with no output.
fakef () {
  f="$t/pdlang_$1"
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo 'p=""; for a in "$@"; do case "$a" in *.pd) p=$a ;; esac; done'
    echo 'r=$(basename "$p" .pd); [ "$1" = -S ] || exit 0'
    echo "[ -f '$2/'\"\$r.$3.err\" ] && cat '$2/'\"\$r.$3.err\" >&2"
    echo "[ -f '$2/'\"\$r.rc\" ] && exit \"\$(cat '$2/'\"\$r.rc\")\""
    echo 'exit 0'
  } > "$f"
  chmod +x "$f"
}
# rowsdir DIR ROW...: a tree DIR whose tests/corpus/pats/probes/ holds the ROWs (osc~ -> dac~ patches).
rowsdir () {
  d=$1; shift; mkdir -p "$d/tests/corpus/pats/probes"
  for r in "$@"; do
    printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' \
      > "$d/tests/corpus/pats/probes/$r.pd"
  done
}
# --drop-mode-help: three rows refused (exit 1) by both sides' driver kinds with one error; the new side adds the
# driver's other-mode help line:
#   pmh    `<file>: help: this patch builds with -fcompat=libpd or -fcompat=pdlang` (no position)
#   pmh2   `<file>:3:14: help: this patch builds with -fcompat=hvcc` (a position)
#   pmhx   that line, and its error text differs too
# Without the option 6 comparisons differ (drv, arm of each); with it only pmhx's 2.
mh="$t/mh"; rowsdir "$mh" pmh pmh2 pmhx
for r in pmh pmh2 pmhx; do
  echo 1 > "$mh/$r.rc"
  printf '%s.pd: error: message edge from `msg` (object 9) into the signal-only object `dac~` (object 2) inlet 0 [message-into-signal]\n1 error generated.\n' "$r" > "$mh/$r.base.err"
done
printf 'pmh.pd: error: message edge from `msg` (object 9) into the signal-only object `dac~` (object 2) inlet 0 [message-into-signal]\npmh.pd: help: this patch builds with -fcompat=libpd or -fcompat=pdlang\n1 error generated.\n' > "$mh/pmh.new.err"
printf 'pmh2.pd: error: message edge from `msg` (object 9) into the signal-only object `dac~` (object 2) inlet 0 [message-into-signal]\npmh2.pd:3:14: help: this patch builds with -fcompat=hvcc\n1 error generated.\n' > "$mh/pmh2.new.err"
printf 'pmhx.pd: error: message edge from `msg` (object 7) into the signal-only object `dac~` (object 2) inlet 0 [message-into-signal]\npmhx.pd: help: this patch builds with -fcompat=libpd or -fcompat=pdlang\n1 error generated.\n' > "$mh/pmhx.new.err"
fakef mhbase "$mh" base
fakef mhnew "$mh" new
mhrun () {  # mhrun LOG OUT [ARGS...]
  l=$1; o=$2; shift 2
  (cd "$mh" && PDLANG_CONTAINER=1 bash "$script" hvcc "$t/pdlang_mhbase" "$t/pdlang_mhnew" "$t/$o" --all "$@") \
    > "$l" 2>&1
}
mh0="$t/mh_off.log"; mh1="$t/mh_on.log"; mh2="$t/mh_bad.log"; mh3="$t/mh_modes.log"
mhrun "$mh0" out23; mhrc0=$?
mhrun "$mh1" out24 --drop-mode-help; mhrc1=$?
mhrun "$mh2" out25 --drop-mode-help=1; mhrc2=$?
(cd "$mh" && PDLANG_CONTAINER=1 bash "$script" --modes libpd,hvcc "$t/pdlang_mhnew" "$t/out26" --all \
  --drop-mode-help) > "$mh3" 2>&1; mhrc3=$?
check "drop-mode-help: without it a help line alone is a DIFF, 6 differing, no drop-mode-help line (rc=$mhrc0)" \
  sh -c "[ '$mhrc0' = 1 ] && grep -qF 'comparisons=12 identical=6 same-errlist=0 same-names=0 differing=6' '$mh0' && grep -qxF 'DIFF drv tests/corpus/pats/probes/pmh.pd (rc 1 vs 1) tag=own' '$mh0' && grep -qxF 'DIFF arm tests/corpus/pats/probes/pmh2.pd (rc 1 vs 1) tag=own' '$mh0' && ! grep -qF drop-mode-help '$mh0'"
check "drop-mode-help: a help line alone (with or without a position) is identical, another text still a DIFF (rc=$mhrc1)" \
  sh -c "[ '$mhrc1' = 1 ] && grep -qF 'comparisons=12 identical=10 same-errlist=0 same-names=0 differing=2' '$mh1' && grep -qxF 'DIFF drv tests/corpus/pats/probes/pmhx.pd (rc 1 vs 1) tag=own' '$mh1' && grep -qxF 'DIFF arm tests/corpus/pats/probes/pmhx.pd (rc 1 vs 1) tag=own' '$mh1' && ! grep -q 'DIFF .* tests/corpus/pats/probes/pmh2\{0,1\}\.pd' '$mh1'"
check "drop-mode-help: identical-once-dropped=4" hasf "$mh1" "drop-mode-help: identical-once-dropped=4"
check "drop-mode-help: the kept stderr file is unchanged" hasf "$t/out24/tests_corpus_pats_probes_pmh.pd.drv.new.err" ": help: this patch builds"
check "drop-mode-help: another spelling of the option is a usage error (rc=$mhrc2)" [ "$mhrc2" = 2 ]
check "drop-mode-help: the two-mode form takes it (rc=$mhrc3)" \
  sh -c "[ '$mhrc3' = 0 ] && grep -qxF 'drop-mode-help: identical-once-dropped=0' '$mh3'"
# --drop-warning and the closing count lines: four rows whose driver kinds exit 0; the new side adds
# `dollar-zero-value` warnings (block and counts):
#   pcw    base: one kept `dropped-box` warning, `1 warning generated.`, `note: 1 -Wdropped-box`; new: a second
#          warning, `2 warnings generated.`, `note: 1 -Wdropped-box, 1 -Wdollar-zero-value` (the singular once dropped)
#   pcw2   base: nothing; new: two, `2 warnings generated.`, `note: 2 -Wdollar-zero-value` (both lines go)
#   pcwe   base: an error, `1 error generated.`; new: one more warning, `1 warning and 1 error generated.`,
#          `note: 1 -Wdollar-zero-value` (rc 1 on both sides)
#   pcwo   as pcw2 plus a kept `unsent-receive` warning: `3 warnings generated.`,
#          `note: 2 -Wdollar-zero-value, 1 -Wunsent-receive` (a DIFF once dropped)
# Without the option 8 comparisons differ (drv, arm of each); dropping dollar-zero-value leaves pcwo's 2.
cw="$t/cw"; rowsdir "$cw" pcw pcw2 pcwe pcwo
wz () { printf '%s.pd:2:16: warning: `f $0` (object 0) uses a `$0` number as a value [-Wdollar-zero-value]\n#X obj 10 10 f $0;\n               ^\n%s.pd:2:16: note: as hvcc does\n' "$1" "$1"; }
wd () { printf '%s.pd:3:1: warning: the box is dropped [-Wdropped-box]\n#X obj 10 40 key;\n^\n' "$1"; }
wu () { printf '%s.pd:4:1: warning: `r` (object 2): receive `pin` has no in-patch sender [-Wunsent-receive]\n' "$1"; }
er () { printf '%s.pd: error: message edge from `msg` (object 9) into the signal-only object `dac~` (object 2) inlet 0 [message-into-signal]\n' "$1"; }
{ wd pcw; printf '1 warning generated.\nnote: 1 -Wdropped-box\n'; } > "$cw/pcw.base.err"
{ wd pcw; wz pcw; printf '2 warnings generated.\nnote: 1 -Wdropped-box, 1 -Wdollar-zero-value\n'; } > "$cw/pcw.new.err"
{ wz pcw2; wz pcw2; printf '2 warnings generated.\nnote: 2 -Wdollar-zero-value\n'; } > "$cw/pcw2.new.err"
echo 1 > "$cw/pcwe.rc"
{ er pcwe; printf '1 error generated.\n'; } > "$cw/pcwe.base.err"
{ wz pcwe; er pcwe; printf '1 warning and 1 error generated.\nnote: 1 -Wdollar-zero-value\n'; } > "$cw/pcwe.new.err"
{ wz pcwo; wu pcwo; wz pcwo; printf '3 warnings generated.\nnote: 2 -Wdollar-zero-value, 1 -Wunsent-receive\n'; } > "$cw/pcwo.new.err"
fakef cwbase "$cw" base
fakef cwnew "$cw" new
cw0="$t/cw_off.log"; cw1="$t/cw_on.log"
(cd "$cw" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_cwbase" "$t/pdlang_cwnew" "$t/out27" --all) \
  > "$cw0" 2>&1; cwrc0=$?
(cd "$cw" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_cwbase" "$t/pdlang_cwnew" "$t/out28" --all \
  --drop-warning dollar-zero-value) > "$cw1" 2>&1; cwrc1=$?
check "drop-warning counts: without it the added warnings and their counts are 8 DIFFs (rc=$cwrc0)" \
  sh -c "[ '$cwrc0' = 1 ] && grep -qF 'comparisons=16 identical=8 same-errlist=0 same-names=0 differing=8' '$cw0'"
check "drop-warning counts: the count lines lose the dropped warnings (singular, both lines gone, with errors)" \
  sh -c "grep -qF 'comparisons=16 identical=14 same-errlist=0 same-names=0 differing=2' '$cw1' && ! grep -q 'DIFF .* tests/corpus/pats/probes/pcw[2e]\{0,1\}\.pd' '$cw1'"
check "drop-warning counts: a kept warning's count still differs, identical-once-dropped=6 (rc=$cwrc1)" \
  sh -c "[ '$cwrc1' = 1 ] && grep -qxF 'DIFF drv tests/corpus/pats/probes/pcwo.pd (rc 0 vs 0) tag=own' '$cw1' && grep -qxF 'DIFF arm tests/corpus/pats/probes/pcwo.pd (rc 0 vs 0) tag=own' '$cw1' && grep -qxF 'drop-warning dollar-zero-value: identical-once-dropped=6' '$cw1'"
# The receive rule per row, from the fakes' argv: 4 render lines per row (mul and ctx, both sides).
argv_n () { grep "render-emit-.* tests/corpus/pats/probes/$1.pd " "$t/argv.log" | grep -c -- "$2"; }
mk_all=$(argv_n pmark .); mk_hr=$(argv_n pmark --host-receive-all)
nm_all=$(argv_n pnomark .); nm_hr=$(argv_n pnomark --host-receive-all)
check "default-receive: pmark's 4 render emits have no --host-receive-all ($mk_hr of $mk_all)" [ "$mk_all:$mk_hr" = 4:0 ]
check "default-receive: pnomark's 4 render emits keep --host-receive-all ($nm_hr of $nm_all)" [ "$nm_all:$nm_hr" = 4:4 ]
# Suite rows: a tree with no corpus and a fabricated test suite (tests/cases/fam.mk, tests/patches/fam/, the real
# tests/tools/irrows.py and cases.py). Its rows: srall (libpd, pdlang; a RECEIVE_ALL argument), srext (libpd, pdlang;
# an EXT_PATH argument naming desc), srplain (libpd, pdlang; no argument) and srhv (hvcc only, against an hvcc golden);
# srabs.pd is an abstraction srplain loads, named by no row. Fakes record their argv ($t/sargv.log) and accept all.
mkdir -p "$t/su/tests/cases" "$t/su/tests/patches/fam" "$t/su/tests/tools" "$t/su/desc"
cp "$here/irrows.py" "$here/cases.py" "$t/su/tests/tools/"
for r in srall srext srplain srhv srabs; do
  printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' \
    > "$t/su/tests/patches/fam/$r.pd"
done
printf '#X obj 10 70 srabs;\n' >> "$t/su/tests/patches/fam/srplain.pd"
{
  printf 'RECEIVE_ALL.srall := 1\nEXT_PATH.srext := desc\n\n'
  printf 'srall-libpd srall-pdlang: golden/libpd/srall.out\n\texact $@ $^\n\n'
  printf 'srext-libpd srext-pdlang: golden/libpd/srext.out\n\texact $@ $^\n\n'
  printf 'srplain-libpd srplain-pdlang: golden/libpd/srplain.out\n\texact $@ $^\n\n'
  printf 'srhv-hvcc: golden/hvcc/srhv.out\n\texact $@ $^\n'
} > "$t/su/tests/cases/fam.mk"
fake5 () {
  f="$t/pdlang_su$1"
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo "echo \"$1 \$*\" >> '$t/sargv.log'"
    echo 'exit 0'
  } > "$f"
  chmod +x "$f"
}
fake5 base
fake5 new
slog="$t/suite.log"; shlog="$t/suite_hvcc.log"; sblog="$t/suite_bt.log"
: > "$t/sargv.log"
(cd "$t/su" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_subase" "$t/pdlang_sunew" "$t/out12" --all) \
  > "$slog" 2>&1; src1=$?
cp "$t/sargv.log" "$t/sargv_libpd.log"; : > "$t/sargv.log"
(cd "$t/su" && PDLANG_CONTAINER=1 bash "$script" hvcc "$t/pdlang_subase" "$t/pdlang_sunew" "$t/out13" --all) \
  > "$shlog" 2>&1; src2=$?
cp "$t/sargv.log" "$t/sargv_hvcc.log"
# argv_s LOG ROW PATTERN: the number of LOG's emits of tests/patches/fam/ROW.pd whose argv matches PATTERN.
argv_s () { grep -F " tests/patches/fam/$2.pd " "$1" | grep -c -- "$3"; }
sl="$t/sargv_libpd.log"; sh="$t/sargv_hvcc.log"
check "suite: libpd mode lists srall, srext, srplain, 6 comparisons, none differing (rc=$src1)" \
  sh -c "[ '$src1' = 0 ] && grep -qF 'rows=3 (with a selected object: 3) comparisons=6 identical=6' '$slog' && grep -qxF 'suite: rows=3 comparisons=6 differing=0' '$slog'"
check "suite: each row runs drv and arm only, on both sides (12 emits, no render-emit)" \
  sh -c "[ \$(grep -c . '$sl') = 12 ] && ! grep -q render-emit '$sl' && [ \$(grep -c thumbv7em '$sl') = 6 ]"
check "suite: the RECEIVE_ALL row is built with --host-receive-all on all 4 emits" \
  [ "$(argv_s "$sl" srall .):$(argv_s "$sl" srall --host-receive-all)" = 4:4 ]
check "suite: the EXT_PATH row is built with --ext-path=<root>/desc on all 4 emits, without --host-receive-all" \
  [ "$(argv_s "$sl" srext "--ext-path=$t/su/desc"):$(argv_s "$sl" srext --host-receive-all)" = 4:0 ]
check "suite: the plain row has neither flag" \
  [ "$(argv_s "$sl" srplain .):$(argv_s "$sl" srplain '--host-receive-all\|--ext-path')" = 4:0 ]
check "suite: the abstraction and the hvcc-only row are not listed in libpd mode" \
  sh -c "! grep -qF -e srabs.pd -e srhv.pd '$sl'"
check "suite: hvcc mode lists only the hvcc row, built with --host-receive-all (its hvcc golden) (rc=$src2)" \
  sh -c "[ '$src2' = 0 ] && grep -qxF 'suite: rows=1 comparisons=2 differing=0' '$shlog' && [ \$(grep -c . '$sh') = 4 ] && [ \$(grep -F ' tests/patches/fam/srhv.pd ' '$sh' | grep -c -- --host-receive-all) = 4 ]"
# --base-tree on suite rows: a base tree without srplain marks it new by its committed path.
mkdir -p "$t/subase/tests/patches/fam"
cp "$t/su/tests/patches/fam/srall.pd" "$t/su/tests/patches/fam/srext.pd" "$t/subase/tests/patches/fam/"
(cd "$t/su" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_subase" "$t/pdlang_sunew" "$t/out14" --all \
  --base-tree "$t/subase") > "$sblog" 2>&1
check "suite: --base-tree labels a suite row the base lacks as new" hasf "$sblog" "base-tree $t/subase: new-rows=1 "
# A selection no row holds (`--sel metro`; every row is osc~ / dac~): with --base-tree the new suite row srplain (drv,
# arm) and a new probe pnewp (drv, mul, ctx, arm) are still listed and compared (new-rows=2), the old rows are not;
# without it no row is listed.
mkdir -p "$t/su/crates/c/testdata/fam/probes"
cp "$t/su/tests/patches/fam/srall.pd" "$t/su/crates/c/testdata/fam/probes/pnewp.pd"
sslog="$t/suite_bt_sel.log"; snlog="$t/suite_sel.log"
(cd "$t/su" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_subase" "$t/pdlang_sunew" "$t/out21" \
  --sel metro --base-tree "$t/subase") > "$sslog" 2>&1
(cd "$t/su" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_subase" "$t/pdlang_sunew" "$t/out22" \
  --sel metro) > "$snlog" 2>&1
check "--base-tree: a new suite row and probe holding no selected class are compared and counted new" \
  sh -c "grep -qxF 'suite: rows=1 comparisons=2 differing=0' '$sslog' && grep -qF 'base-tree $t/subase: new-rows=2 ' '$sslog' && grep -qF 'rows=2 (with a selected object: 0) comparisons=6 ' '$sslog'"
check "without --base-tree that selection lists no row" \
  sh -c "grep -qxF 'suite: rows=0 comparisons=0 differing=0' '$snlog' && grep -qF 'rows=0 (with a selected object: 0) comparisons=0 ' '$snlog'"
# Patches outside the repository, in $t/outside ($PDLANG_FM_SRC), named by SOURCE arguments:
#   two.pd    the patches o2ev (libpd, pdlang; a .events file), o2pl (libpd, no events) and o2hv (hvcc, no hvcc golden):
#             --host-receive-all in libpd and pdlang mode, not in hvcc mode
#   one.pd    o1pd (libpd, pdlang) and o1hv (hvcc, an hvcc golden): --host-receive-all in hvcc mode only
#   famall.pd ofam (libpd), in a family with a RECEIVE_ALL argument: --host-receive-all
mkdir -p "$t/so/tests/cases" "$t/so/tests/patches/out" "$t/so/tests/tools" "$t/outside" "$t/sobase"
cp "$t/su/tests/tools/irrows.py" "$t/su/tests/tools/cases.py" "$t/so/tests/tools/"
for r in two one famall; do cp "$t/su/tests/patches/fam/srall.pd" "$t/outside/$r.pd"; done
: > "$t/so/tests/patches/out/o2ev.events"
{
  for p in o2ev o2pl o2hv; do echo "SOURCE.$p := PDLANG_FM_SRC/two.pd"; done
  for p in o1pd o1hv; do echo "SOURCE.$p := PDLANG_FM_SRC/one.pd"; done
  printf 'o2ev-libpd o2ev-pdlang: golden/libpd/o2ev.out\n\texact $@ $^\n\n'
  printf 'o2pl-libpd: golden/libpd/o2pl.out\n\texact $@ $^\n\n'
  printf "o2hv-hvcc:\n\trefused \$@ 'a text'\n\n"
  printf 'o1pd-libpd o1pd-pdlang: golden/libpd/o1pd.out\n\texact $@ $^\n\n'
  printf 'o1hv-hvcc: golden/hvcc/o1hv.out\n\texact $@ $^\n'
} > "$t/so/tests/cases/out.mk"
{
  printf 'RECEIVE_ALL.outall := 1\nSOURCE.ofam := PDLANG_FM_SRC/famall.pd\n'
  printf 'ofam-libpd: golden/libpd/ofam.out\n\texact $@ $^\n'
} > "$t/so/tests/cases/outall.mk"
so1="$t/outside_libpd.log"; so2="$t/outside_hvcc.log"; so3="$t/outside_unset.log"
: > "$t/sargv.log"
(cd "$t/so" && PDLANG_CONTAINER=1 PDLANG_FM_SRC="$t/outside" bash "$script" libpd "$t/pdlang_subase" "$t/pdlang_sunew" \
  "$t/out15" --all --base-tree "$t/sobase") > "$so1" 2>&1; sorc1=$?
cp "$t/sargv.log" "$t/soargv_libpd.log"; : > "$t/sargv.log"
(cd "$t/so" && PDLANG_CONTAINER=1 PDLANG_FM_SRC="$t/outside" bash "$script" hvcc "$t/pdlang_subase" "$t/pdlang_sunew" \
  "$t/out29" --all) > "$so2" 2>&1; sorc2=$?
cp "$t/sargv.log" "$t/soargv_hvcc.log"; : > "$t/sargv.log"
(cd "$t/so" && unset PDLANG_FM_SRC && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_subase" "$t/pdlang_sunew" \
  "$t/out30" --all) > "$so3" 2>&1; sorc3=$?
# argv_o LOG FILE PATTERN: the number of LOG's emits of $t/outside/FILE.pd whose argv matches PATTERN.
argv_o () { grep -F " $t/outside/$2.pd " "$1" | grep -c -- "$3"; }
ol="$t/soargv_libpd.log"; oh="$t/soargv_hvcc.log"
check "outside: libpd mode lists each file once, on drv and arm, none new under --base-tree (rc=$sorc1)" \
  sh -c "[ '$sorc1' = 0 ] && grep -qxF 'suite: rows=3 comparisons=6 differing=0' '$so1' && grep -qF ': new-rows=0 ' '$so1' && [ \$(grep -c . '$ol') = 12 ] && [ \$(grep -c thumbv7em '$ol') = 6 ] && ! grep -q render-emit '$ol'"
check "outside: libpd mode: --host-receive-all where one of the file's patches has events or its family RECEIVE_ALL" \
  [ "$(argv_o "$ol" two --host-receive-all):$(argv_o "$ol" one .):$(argv_o "$ol" one --host-receive-all):$(argv_o "$ol" famall --host-receive-all)" = 4:4:0:4 ]
check "outside: hvcc mode: two files, --host-receive-all only on the one with an hvcc golden (rc=$sorc2)" \
  [ "$sorc2:$(argv_o "$oh" two .):$(argv_o "$oh" two --host-receive-all):$(argv_o "$oh" one --host-receive-all):$(argv_o "$oh" famall .)" = 0:4:0:4:0 ]
check "outside: an unset variable gives one note naming it and no row (rc=$sorc3)" \
  sh -c "[ '$sorc3' = 0 ] && [ \$(grep -c 'note:' '$so3') = 1 ] && grep -qF 'irrows.py: note: PDLANG_FM_SRC unset' '$so3' && grep -qxF 'suite: rows=0 comparisons=0 differing=0' '$so3'"
# stderr-only=: the differing comparisons whose IR and exit code are equal. The first run's pother (stderr only, 4
# kinds) and the moved refusal count; a differing exit code (15 vs 1) or IR (pswap, pconst, pglob) does not.
check "stderr-only: pother's 4 stderr-only DIFFs are counted" has "differing=4 stderr-only=4"
check "stderr-only: a moved refusal counts, one with another exit code does not, nor a changed IR" \
  sh -c "grep -qF 'differing=1 stderr-only=1' '$m1log' && grep -qF 'differing=1 stderr-only=0' '$m3log' && grep -qF 'differing=3 stderr-only=0' '$nlog'"
# --base-arg / --branch-arg: two rows on fakes (fsa) that accept every patch, record their argv ($t/saargv.log), write
# an IR that holds `x` when given --xtra, and print a warning on stderr when given --warn.
mkdir -p "$t/sa/tests/corpus/pats/probes"
for r in psa1 psa2; do
  printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' \
    > "$t/sa/tests/corpus/pats/probes/$r.pd"
done
fsa () {
  f="$t/pdlang_sa$1"
  {
    echo '#!/bin/sh'
    echo '[ "${1:-}" = --version ] && { echo "pdlang fake"; exit 0; }'
    echo "echo \"$1 \$*\" >> '$t/saargv.log'"
    echo 'll=""; x=""; for a in "$@"; do case "$a" in *.ll) ll=$a ;; --xtra) x=x ;; --warn) echo "warning: w" >&2 ;; esac; done'
    echo 'echo "ir $x" > "$ll"'
    echo 'exit 0'
  } > "$f"
  chmod +x "$f"
}
fsa base
fsa new
sarun () {  # sarun LOG OUT [ARGS...]: the one-mode run on the two rows, its exit code in $sarc
  l=$1; o=$2; shift 2
  (cd "$t/sa" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_sabase" "$t/pdlang_sanew" "$t/$o" \
    --all "$@") > "$l" 2>&1; sarc=$?
}
sa1="$t/sa_xtra.log"; sa2="$t/sa_warn.log"; sa3="$t/sa_both.log"; sa4="$t/sa_bad.log"
: > "$t/saargv.log"; sarun "$sa1" out31 --branch-arg --xtra; rc1=$sarc
cp "$t/saargv.log" "$t/saargv1.log"
sarun "$sa2" out32 --branch-arg --warn; rc2=$sarc
sarun "$sa3" out33 --base-arg --warn --branch-arg --warn --base-arg --xtra --branch-arg --xtra; rc3=$sarc
sarun "$sa4" out34 --branch-arg; rc4=$sarc
check "side args: --branch-arg reaches the branch's drv and arm only, never the base, no render kind (rc=$rc1)" \
  sh -c "[ '$rc1' = 1 ] && [ \$(grep -c '^new .*--xtra' '$t/saargv1.log') = 4 ] && ! grep -q '^base .*--xtra' '$t/saargv1.log' && ! grep -q render-emit '$t/saargv1.log'"
check "side args: the IR change is 4 DIFFs, the render kinds skipped=4, stderr-only=0, a side-args line" \
  sh -c "grep -qF 'comparisons=4 identical=0 same-errlist=0 same-names=0 differing=4 skipped=4 stderr-only=0' '$sa1' && grep -qxF 'side-args: base (none); branch --xtra' '$sa1'"
check "side args: a warning on one side only is 4 stderr-only DIFFs (rc=$rc2)" \
  sh -c "[ '$rc2' = 1 ] && grep -qF 'differing=4 skipped=4 stderr-only=4' '$sa2'"
check "side args: the same args on both sides, repeated, are identical (rc=$rc3)" \
  sh -c "[ '$rc3' = 0 ] && grep -qF 'identical=4 same-errlist=0 same-names=0 differing=0 skipped=4 stderr-only=0' '$sa3' && grep -qxF 'side-args: base --warn --xtra; branch --warn --xtra' '$sa3'"
check "side args: --branch-arg with no ARG is a usage error (rc=$rc4)" [ "$rc4" = 2 ]
# The flat sets of tests/tools/irdiff-sets.txt: a tree with one probe, a listed flat folder of two patches (pfs1,
# pfs2: rows on every kind, as a probe) and an abstraction pfs2 uses (pfsa: no row), an unlisted one (pfsu: no row)
# and a sub-folder of the listed one (pfss: no row, only the folder's own `*.pd`). The branch fake refuses pfs1, so its 4 kinds differ; a listed folder that does
# not exist is exit 2, naming it.
mkdir -p "$t/fs/tests/corpus/pats/probes" "$t/fs/tests/tools" "$t/fs/crates/c/testdata/flat/sub" "$t/fs/crates/c/testdata/unlisted"
for r in tests/corpus/pats/probes/pfsc crates/c/testdata/flat/pfs1 crates/c/testdata/flat/pfs2 crates/c/testdata/flat/sub/pfss \
  crates/c/testdata/unlisted/pfsu; do
  printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n' > "$t/fs/$r.pd"
done
printf '#N canvas 0 0 450 300 12;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X connect 0 0 1 0;\n' \
  > "$t/fs/crates/c/testdata/flat/pfsa.pd"
printf '#X obj 10 70 pfsa;\n' >> "$t/fs/crates/c/testdata/flat/pfs2.pd"
printf '# flat sets\n\ncrates/c/testdata/flat\n' > "$t/fs/tests/tools/irdiff-sets.txt"
fake2 nfs pfs1
fs1="$t/fs_sets.log"; fs2="$t/fs_missing.log"
(cd "$t/fs" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2" "$t/pdlang_nfs" "$t/out41" --all) \
  > "$fs1" 2>&1; fsrc1=$?
printf 'crates/c/testdata/flat\ncrates/c/testdata/gone\n' > "$t/fs/tests/tools/irdiff-sets.txt"
(cd "$t/fs" && PDLANG_CONTAINER=1 bash "$script" libpd "$t/pdlang_b2" "$t/pdlang_nfs" "$t/out42" --all) \
  > "$fs2" 2>&1; fsrc2=$?
check "flat sets: a listed folder's patches are rows on every kind, the probe beside them (rc=$fsrc1)" \
  sh -c "[ '$fsrc1' = 1 ] && grep -qF 'rows=3 (with a selected object: 3) comparisons=12 identical=8 ' '$fs1'"
check "flat sets: the listed row the branch refuses differs on its 4 kinds" \
  sh -c "[ \$(grep -c '^DIFF [a-z]* crates/c/testdata/flat/pfs1.pd (rc 0 vs 1) tag=own' '$fs1') = 4 ]"
check "flat sets: an unlisted folder, a listed folder's sub-folder and an abstraction a sibling uses give no row" \
  sh -c "! grep -q 'pfsu\|pfss\|pfsa\.pd' '$fs1'"
check "flat sets: a listed folder that does not exist is exit 2, naming it (rc=$fsrc2)" \
  sh -c "[ '$fsrc2' = 2 ] && grep -qF \"tests/tools/irdiff-sets.txt: no such folder 'crates/c/testdata/gone'\" '$fs2'"
if [ $bad != 0 ]; then echo "--- irdiff_mode.sh output ---"; cat "$log" "$tlog" "$flog" "$b2log" "$b3log" "$b4log" "$l1log" "$l2log" "$l3log" "$alog" "$m1log" "$m2log" "$m3log" "$nlog" "$klog" "$dw0" "$dw1" "$dw2" "$dw3" "$mh0" "$mh1" "$mh2" "$mh3" "$cw0" "$cw1" "$slog" "$shlog" "$sblog" "$sslog" "$snlog" "$so1" "$so2" "$so3" "$sa1" "$sa2" "$sa3" "$sa4" "$fs1" "$fs2"; echo "leg.py: $legf"; fi
echo "irdiff_mode self-test: $bad failure(s)"
[ $bad = 0 ]
