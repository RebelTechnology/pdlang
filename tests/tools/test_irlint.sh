#!/bin/sh
# tests/tools/test_irlint.sh: tests/tools/irlint.sh's verdicts, on the committed modules of tests/fixtures/irlint/
# and a fake pdlang that writes them (needs opt, $OPT or /opt/llvm/bin/opt: the CI image; ci/run.sh quick runs it):
#   clean.ll       no report                                          -> clean
#   null_store.ll  a store to null, valid IR                          -> lint, its report naming the null dereference
#   div_zero.ll    a division by the constant 0, valid IR             -> lint, its report naming the division by zero
#   bad_verify.ll  a use its definition does not dominate             -> verify
# Each fixture but clean.ll has an expected report, <name>.expect: each of its lines must be in the listing of that
# module, and a fixture without one is a failure. The fake pdlang refuses a patch no fixture names (refused, not a
# failure) and records its arguments: a row's receive-all modes get --host-receive-all, its EXT_PATH --ext-path, and an
# hvcc-golden patch (--hvref) is also built for wasm32 and thumbv7em. Then --known: a line naming the module's patch,
# mode, target and report turns it into `known`, a line for another mode does not, and with every report known and no
# verifier failure the exit is 0. Then two files of one name in different folders: a module each. Then the default rows, in
# a fabricated tree with the real irrows.py and cases.py: a patch outside the repository (a SOURCE argument) with an
# hvcc golden is built for the host, wasm32 and thumbv7em, and with its variable unset gives a note and no module.
# Then the usage errors.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
IRL="$HERE/irlint.sh"
T="$ROOT/tests/fixtures/irlint"
W=$(mktemp -d) || exit 1
trap 'rm -rf "$W"' EXIT
fails=0
bad () { echo "test_irlint: FAIL: $*"; fails=$((fails + 1)); }
# The fake pdlang: `<patch> <flags...> -o <out>`; writes $T/<patch name, less a `_hv` suffix>.ll to <out>.
mkdir -p "$W/p"
{
  echo '#!/bin/sh'
  echo "echo \"\$*\" >> $W/argv.log"
  echo 'src=$1; out=; while [ $# -gt 0 ]; do [ "$1" = -o ] && out=$2; shift; done'
  echo 'n=$(basename "$src" .pd); n=${n%_hv}'
  echo "[ -f $T/\$n.ll ] || { echo \"error: refused\" >&2; exit 1; }"
  echo "cp $T/\$n.ll \"\$out\""
} > "$W/pdlang"
chmod +x "$W/pdlang"
tab=$(printf '\t')
{
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/p/clean.pd" libpd,pdlang libpd tests/fixtures/irlint -
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/p/null_store.pd" libpd - - -
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/p/div_zero.pd" libpd - - -
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/p/bad_verify.pd" libpd - - -
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/p/nofixture.pd" libpd - - -
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/p/clean_hv.pd" hvcc hvcc - -
} > "$W/rows.tsv"
echo "$W/p/clean_hv.pd" > "$W/hvref.txt"
# block LOG PATCH: the listing of PATCH's module in LOG (its header line and the indented lines below it).
block () { awk -v h="$2 " 'index($0, h) && /^(LINT|VERIFY|KNOWN): / { on = 1; print; next } on && /^    / { print; next } { on = 0 }' "$1"; }
sh "$IRL" "$W/pdlang" "$W/o1" --rows "$W/rows.tsv" --hvref "$W/hvref.txt" --jobs 2 > "$W/run1.log" 2>&1
rc=$?
[ "$rc" = 1 ] || bad "run 1 exited $rc, not 1 (lint and verify modules)"
grep -q '^irlint: modules=9 clean=5 lint=2 verify=1 refused=1 known=0 wall=[0-9]*s$' "$W/run1.log" ||
  bad "run 1 summary: $(grep '^irlint:' "$W/run1.log")"
for f in "$T"/*.ll; do
  n=$(basename "$f" .ll)
  [ "$n" = clean ] && continue
  if [ ! -f "$T/$n.expect" ]; then bad "$n.ll has no expected report $n.expect"; continue; fi
  block "$W/run1.log" "$W/p/$n.pd" > "$W/$n.block"
  [ -s "$W/$n.block" ] || { bad "$n: not listed"; continue; }
  while IFS= read -r l; do
    grep -qF -- "$l" "$W/$n.block" || bad "$n: the listing lacks '$l'"
  done < "$T/$n.expect"
done
grep -q "^LINT: $W/p/null_store.pd libpd host " "$W/run1.log" || bad "null_store is not a LINT of libpd host"
grep -q "^LINT: $W/p/div_zero.pd libpd host " "$W/run1.log" || bad "div_zero is not a LINT of libpd host"
grep -q "^VERIFY: $W/p/bad_verify.pd libpd host " "$W/run1.log" || bad "bad_verify is not a VERIFY of libpd host"
grep -q "nofixture" "$W/run1.log" && bad "the refused patch is listed"
[ -f "$W/o1/mod/2.null_store.libpd.host.ll" ] || bad "a failing module's IR is not kept"
[ -f "$W/o1/mod/1.clean.libpd.host.ll" ] && bad "a clean module's IR is kept"
grep -q "clean.pd -fcompat=libpd --host-receive-all --ext-path=$ROOT/tests/fixtures/irlint -S" "$W/argv.log" ||
  bad "the libpd build lacks --host-receive-all / --ext-path"
grep -q "clean.pd -fcompat=pdlang --ext-path=$ROOT/tests/fixtures/irlint -S" "$W/argv.log" ||
  bad "the pdlang build is not without --host-receive-all"
for t in wasm32 thumbv7em-none-eabihf; do
  grep -q "clean_hv.pd -fcompat=hvcc --host-receive-all --target=$t -S" "$W/argv.log" || bad "no hvcc $t build"
done
[ "$(grep -c -- '--target=' "$W/argv.log")" = 2 ] || bad "a patch outside --hvref is built for another target"
{
  echo '# a comment'
  echo "$W/p/null_store.pd|libpd|host|Undefined behavior: Null pointer dereference"
  echo "$W/p/div_zero.pd|pdlang|host|Undefined behavior: Division by zero"
} > "$W/known.txt"
sh "$IRL" "$W/pdlang" "$W/o2" --rows "$W/rows.tsv" --hvref "$W/hvref.txt" --known "$W/known.txt" > "$W/run2.log" 2>&1
rc=$?
[ "$rc" = 1 ] || bad "run 2 exited $rc, not 1"
grep -q '^irlint: modules=9 clean=5 lint=1 verify=1 refused=1 known=1 ' "$W/run2.log" ||
  bad "run 2 summary (a known line, one for another mode): $(grep '^irlint:' "$W/run2.log")"
grep -q "^KNOWN: $W/p/null_store.pd libpd host: Undefined behavior: Null pointer dereference" "$W/run2.log" ||
  bad "null_store is not KNOWN"
grep -v bad_verify "$W/rows.tsv" > "$W/rows3.tsv"
echo "$W/p/div_zero.pd|libpd|host|Undefined behavior: Division by zero" >> "$W/known.txt"
sh "$IRL" "$W/pdlang" "$W/o3" --rows "$W/rows3.tsv" --hvref "$W/hvref.txt" --known "$W/known.txt" > "$W/run3.log" 2>&1
rc=$?
[ "$rc" = 0 ] || bad "run 3 (every report known, no verifier failure) exited $rc, not 0"
grep -q '^irlint: modules=8 clean=5 lint=0 verify=0 refused=1 known=2 ' "$W/run3.log" ||
  bad "run 3 summary: $(grep '^irlint:' "$W/run3.log")"
# Two files of one name: each failing module's IR is kept.
{
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/p/null_store.pd" libpd - - -
  printf '%s\t%s\t%s\t%s\t%s\n' "$W/q/null_store.pd" libpd - - -
} > "$W/rows5.tsv"
sh "$IRL" "$W/pdlang" "$W/o5" --rows "$W/rows5.tsv" --hvref "$W/hvref.txt" > "$W/run5.log" 2>&1
[ "$(find "$W/o5/mod" -name '*null_store.libpd.host.ll' | wc -l)" = 2 ] || bad "two files of one name share a module name"
# The default rows: clean.pd in an outside folder, as the patches fam_a (both pd modes) and fam_h (hvcc mode, an hvcc golden).
mkdir -p "$W/tree/tests/tools" "$W/tree/tests/cases" "$W/tree/tests/patches/fam" "$W/fmsrc"
cp "$IRL" "$HERE/irrows.py" "$HERE/cases.py" "$W/tree/tests/tools/"
: > "$W/fmsrc/clean.pd"
{
  printf 'SOURCE.fam_a := PDLANG_FM_SRC/clean.pd\nSOURCE.fam_h := PDLANG_FM_SRC/clean.pd\n\n'
  printf 'fam_a-libpd fam_a-pdlang: golden/libpd/fam_a.out\n\texact $@ $^\n\n'
  printf 'fam_h-hvcc: golden/hvcc/fam_h.out\n\texact $@ $^\n'
} > "$W/tree/tests/cases/fam.mk"
: > "$W/argv.log"
PDLANG_FM_SRC="$W/fmsrc" sh "$W/tree/tests/tools/irlint.sh" "$W/pdlang" "$W/o6" > "$W/run6.log" 2>&1
rc=$?
[ "$rc" = 0 ] || bad "run 6 (an outside patch) exited $rc, not 0"
grep -q '^irlint: modules=5 clean=5 ' "$W/run6.log" || bad "run 6 summary: $(grep '^irlint:' "$W/run6.log")"
for t in wasm32 thumbv7em-none-eabihf; do
  grep -q "^$W/fmsrc/clean.pd -fcompat=hvcc --host-receive-all --target=$t -S" "$W/argv.log" || bad "no hvcc $t build of an outside patch"
done
env -u PDLANG_FM_SRC sh "$W/tree/tests/tools/irlint.sh" "$W/pdlang" "$W/o7" > "$W/run7.log" 2>&1
grep -q '^irlint: modules=0 ' "$W/run7.log" || bad "run 7 (its variable unset) summary: $(grep '^irlint:' "$W/run7.log")"
[ "$(grep -c 'note: PDLANG_FM_SRC unset' "$W/run7.log")" = 1 ] || bad "run 7: not one note naming the unset variable"
sh "$IRL" > /dev/null 2>&1
rc=$?
[ "$rc" = 2 ] || bad "no arguments exited $rc, not 2"
sh "$IRL" "$W/pdlang" "$W/o4" --jobs 0 > /dev/null 2>&1
rc=$?
[ "$rc" = 2 ] || bad "--jobs 0 exited $rc, not 2"
if [ "$fails" -ne 0 ]; then
  echo "test_irlint: $fails failure(s)"
  exit 1
fi
echo "test_irlint: PASS (clean, two lint reports and a verifier failure on committed modules, a refusal, the build flags, --known, one name in two folders, an outside patch, usage)"
