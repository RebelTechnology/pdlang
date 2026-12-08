#!/bin/sh
# tests/tools/irlint.sh <pdlang> <out> [--rows FILE] [--jobs N] [--known FILE] [--hvref FILE]:
# LLVM's IR verifier and lint pass over the compliance suite's modules (ci/run.sh irlint; run in the CI image).
#
# For each patch of the rows (default: `python3 tests/tools/irrows.py tests`; FILE: the same five tab-separated
# columns) and each mode its rows run, the patch is compiled for the host with -fcompat=<mode>, the suite's receive
# rule (--host-receive-all in the modes the rows list) and its --ext-path, to textual IR at the default -O2
# (`-S -emit-llvm`, the IR that ships); a patch whose hvcc-mode row is judged against an hvcc golden (the suite's
# `<row>-hvcc-wasm32` / `<row>-hvcc-thumbv7em` rows; default from tests/cases/*.mk, FILE: one patch name a line) is
# also compiled in hvcc mode for --target=wasm32 and --target=thumbv7em-none-eabihf. A `sigexpr` / `soundfiler`
# patch is built from the suite's tap / sf copy (tests/rules.mk), made under <out>/suite.
#
# Each module goes through `opt -passes=verify,lint -disable-output` ($OPT, default /opt/llvm/bin/opt). The verifier
# fails with a non-zero exit; lint reports IR that is valid but likely undefined (a store to null, a division by
# zero, ...) as text with exit 0. So a module is:
#   verify   opt exited non-zero (a parse or verifier error)
#   lint     opt exited 0 and printed a report a --known line does not cover
#   known    every report line (the lines not indented: lint prints the instruction indented below its message) is a
#            --known line's for that patch, mode and target: one `<patch>|<mode>|<target>|<lint text>` line each
#            (`#` comments; <patch> as the rows list it, <target> host, wasm32 or thumbv7em), for a report shown not
#            to be a pdlang defect
#   refused  pdlang refused the patch (any non-zero exit, or killed after 120 s): counted, never a failure (the
#            suite's own rows judge a refusal)
#   clean    otherwise
# A failing module is listed (`LINT:` / `VERIFY:` with its patch, mode, target and module path, then its first report
# lines), a known one as `KNOWN:`; then one summary line
#   irlint: modules=<m> clean=<c> lint=<l> verify=<v> refused=<r> known=<k> wall=<s>s
# and the exit is 1 iff l + v > 0 (2: a usage or set-up error). The modules of a clean, known or refused compile are
# deleted; a failing one's IR and opt output stay under <out>/mod/. --jobs N (default 4) compiles N at a time.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
usage="usage: sh tests/tools/irlint.sh <pdlang> <out> [--rows FILE] [--jobs N] [--known FILE] [--hvref FILE]"
[ $# -ge 2 ] || { echo "$usage" >&2; exit 2; }
pdlang=$1 out=$2
shift 2
rowsf= jobs=4 known= hvref=
while [ $# -gt 0 ]; do
  case $1 in
    --rows) rowsf=${2:-}; shift ;;
    --jobs) jobs=${2:-}; shift ;;
    --known) known=${2:-}; shift ;;
    --hvref) hvref=${2:-}; shift ;;
    *) echo "irlint: unknown argument '$1' ($usage)" >&2; exit 2 ;;
  esac
  shift
done
OPT=${OPT:-/opt/llvm/bin/opt}
[ -x "$pdlang" ] || { echo "irlint: no pdlang at '$pdlang'" >&2; exit 2; }
[ -x "$OPT" ] || { echo "irlint: no opt at '$OPT' (set OPT)" >&2; exit 2; }
case $jobs in ''|*[!0-9]*|0) echo "irlint: --jobs needs a positive number, not '$jobs'" >&2; exit 2 ;; esac
for f in "$rowsf" "$known" "$hvref"; do
  [ -z "$f" ] || [ -f "$f" ] || { echo "irlint: no file '$f'" >&2; exit 2; }
done
case $pdlang in /*) ;; *) pdlang=$PWD/$pdlang ;; esac
mkdir -p "$out" || exit 2
out=$(cd "$out" && pwd)
t0=$(date +%s)
cd "$ROOT" || exit 2
rm -rf "$out/mod" "$out/res" "$out/suite" "$out"/jobs.*
mkdir -p "$out/mod" "$out/res" "$out/suite"
if [ -n "$rowsf" ]; then
  cp "$rowsf" "$out/rows.tsv" || exit 2
elif ! python3 tests/tools/irrows.py tests > "$out/rows.tsv"; then
  echo "irlint: tests/tools/irrows.py failed" >&2; exit 2
fi
# The patches whose hvcc rows are judged against an hvcc golden (tests/rules.mk HVCC_REF), as irrows.py reads the rows.
if [ -n "$hvref" ]; then
  cp "$hvref" "$out/hvref.txt" || exit 2
else
  python3 - tests > "$out/hvref.txt" <<'EOF' || { echo "irlint: listing the hvcc-golden patches failed" >&2; exit 2; }
import glob, os, sys
sys.path.insert(0, os.path.join(sys.argv[1], "tools"))
import cases
found, _ = cases.read(sorted(glob.glob(os.path.join(sys.argv[1], "cases", "*.mk"))))
names = set()
for target, pre, _ in found:
    patch, _, mode = target.rpartition("-")
    if mode == "hvcc" and any(cases.hvcc_golden(p, patch) is not None for p in pre[1:]):
        names.add(patch)
print("\n".join(sorted(names)))
EOF
fi
# The job list, one `<key>\t<patch>\t<mode>\t<target>\t<source>\t<flags>` line per module.
tab=$(printf '\t')
copies=
: > "$out/jobs.all"
while IFS="$tab" read -r p ms rv ext cpy; do
  [ -n "$p" ] || continue
  nm=$(basename "$p" .pd) src=$p
  case $cpy in
    tap) src=$out/suite/tap/$nm.pd copies="$copies tap/$nm.pd" ;;
    sf) src=$out/suite/sf/$nm.pd copies="$copies sf/$nm.pd" ;;
  esac
  xf=
  [ "$ext" = - ] || xf="--ext-path=$ROOT/$ext"
  for m in $(echo "$ms" | tr ',' ' '); do
    rf=
    case ",$rv," in *",$m,"*) rf=--host-receive-all ;; esac
    fl="$rf${xf:+ $xf}"
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$nm.$m.host" "$p" "$m" host "$src" "$fl" >> "$out/jobs.all"
    if [ "$m" = hvcc ] && grep -qxF "$nm" "$out/hvref.txt"; then
      printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$nm.$m.wasm32" "$p" "$m" wasm32 "$src" "$fl${fl:+ }--target=wasm32" >> "$out/jobs.all"
      printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$nm.$m.thumbv7em" "$p" "$m" thumbv7em "$src" \
        "$fl${fl:+ }--target=thumbv7em-none-eabihf" >> "$out/jobs.all"
    fi
  done
done < "$out/rows.tsv"
case $copies in *" sf/"*) copies="$copies snd/.made" ;; esac
# The tap and sound-file copies, made by the suite's own rules.
if [ -n "$copies" ]; then
  # shellcheck disable=SC2086  # $copies is a list of make targets without spaces
  if ! make -s -C "$out/suite" -f "$ROOT/tests/rules.mk" TESTS="$ROOT/tests" ROWS= $copies > "$out/suite.make.log" 2>&1; then
    echo "irlint: making the suite's tap / sf copies failed ($out/suite.make.log, last lines:)" >&2
    tail -n 20 "$out/suite.make.log" >&2; exit 2
  fi
fi
# one KEY PATCH MODE TARGET SRC FLAGS: compile and check one module; its verdict goes to <out>/res/<key>.
one () {
  ll=$out/mod/$1.ll
  # shellcheck disable=SC2086  # $6 is a list of flags without spaces
  timeout -k 5 120 "$pdlang" "$5" -fcompat="$3" $6 -S -emit-llvm -o "$ll" > "$out/mod/$1.log" 2>&1
  if [ $? -ne 0 ]; then
    rm -f "$ll" "$out/mod/$1.log"; echo refused > "$out/res/$1"; return
  fi
  "$OPT" -passes=verify,lint -disable-output "$ll" > "$out/mod/$1.opt" 2>&1
  orc=$?
  if [ $orc -ne 0 ]; then
    echo verify > "$out/res/$1"; return
  fi
  if [ ! -s "$out/mod/$1.opt" ]; then
    rm -f "$ll" "$out/mod/$1.log" "$out/mod/$1.opt"; echo clean > "$out/res/$1"; return
  fi
  if [ -n "$known" ] && ! grep -v '^[[:space:]]' "$out/mod/$1.opt" | grep . | while IFS= read -r l; do
      awk -F '|' -v p="$2" -v m="$3" -v t="$4" -v l="$l" \
        '!/^ *#/ && $1 == p && $2 == m && $3 == t && substr($0, length($1 $2 $3) + 4) == l { f = 1 } END { exit !f }' \
        "$known" || { echo x; break; }
    done | grep -q x; then
    rm -f "$ll" "$out/mod/$1.log"; echo known > "$out/res/$1"; return
  fi
  echo lint > "$out/res/$1"
}
i=0
while [ $i -lt "$jobs" ]; do
  awk -v n="$jobs" -v i="$i" 'NR % n == i' "$out/jobs.all" > "$out/jobs.$i"
  (while IFS="$tab" read -r k p m t s f; do one "$k" "$p" "$m" "$t" "$s" "$f"; done < "$out/jobs.$i") &
  i=$((i + 1))
done
wait
nm=0 nc=0 nl=0 nv=0 nr=0 nk=0
while IFS="$tab" read -r k p m t s f; do
  nm=$((nm + 1))
  v=$(cat "$out/res/$k" 2>/dev/null)
  case $v in
    clean) nc=$((nc + 1)) ;;
    refused) nr=$((nr + 1)) ;;
    known) nk=$((nk + 1)); echo "KNOWN: $p $m $t: $(grep -v '^[[:space:]]' "$out/mod/$k.opt" | head -n 1)"; rm -f "$out/mod/$k.opt" ;;
    lint|verify)
      if [ "$v" = lint ]; then nl=$((nl + 1)); tag=LINT; else nv=$((nv + 1)); tag=VERIFY; fi
      echo "$tag: $p $m $t ($out/mod/$k.ll):"
      head -n 6 "$out/mod/$k.opt" | sed 's/^/    /' ;;
    *) nv=$((nv + 1)); echo "VERIFY: $p $m $t: no verdict (the check did not finish)" ;;
  esac
done < "$out/jobs.all"
echo "irlint: modules=$nm clean=$nc lint=$nl verify=$nv refused=$nr known=$nk wall=$(( $(date +%s) - t0 ))s"
[ $((nl + nv)) -eq 0 ]
