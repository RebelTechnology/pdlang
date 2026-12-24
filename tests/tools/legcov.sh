#!/bin/sh
# legcov.sh ROWS OUT BIN [ARG...]: a probe leg's code coverage, for `coverage.py covdiff` against the suite's lcov when
# the leg's rows move into the suite. Runs tests/tools/plibpd.py (the pd legs' runner) on the rows file ROWS (one
# <row>/<row>.pd per line, as the leg lists them) in libpd and pdlang mode with BIN, a pdlang built with
# `-C instrument-coverage` (`make -C tests coverage-code` builds one: $BUILD/cov/target/release/pdlang), every
# pdlang process writing a profile; merges the profiles and exports them per line as OUT/leg.lcov, with the
# -ignore-filename-regex of tests/Makefile's coverage-code, so both exports count the same files. Each ARG is passed
# to every compile, as plibpd.py's `--pdlang-arg=ARG` (a leg whose compiles take one, e.g. `--ext-path=<dir>`). Logs
# and work dirs go to OUT (emptied first). Run in the CI image from the repo root, every path under the worktree or
# the scratch dir:
#   ci/container.sh run sh tests/tools/legcov.sh ROWS OUT BIN [ARG...]
set -u
[ $# -ge 3 ] || { echo "usage: legcov.sh ROWS OUT BIN [ARG...]" >&2; exit 2; }
rows=$1 out=$2 bin=$3
shift 3
pargs=
for a in "$@"; do
  case $a in *[[:space:]]*) echo "legcov: an ARG holds a space: $a" >&2; exit 2 ;; esac
  pargs="$pargs --pdlang-arg=$a"
done
[ -f "$rows" ] || { echo "legcov: no rows file $rows" >&2; exit 2; }
[ -x "$bin" ] || { echo "legcov: no pdlang at $bin" >&2; exit 2; }
LLVM_BIN=${LLVM_BIN:-/opt/llvm/bin}
rm -rf "$out"
mkdir -p "$out/prof"
echo "legcov: rows: $(wc -l < "$rows")"
rc=0
for mode in libpd pdlang; do
  LLVM_PROFILE_FILE="$out/prof/pdlang-%p.profraw" python3 tests/tools/plibpd.py --mode "$mode" --bin "$bin" \
    --rows "$rows" --work "$out/work-$mode" --jobs 8 $pargs >"$out/plibpd-$mode.log" 2>&1
  r=$?
  echo "legcov: $mode plibpd rc=$r"
  [ $r -eq 0 ] || rc=1
  grep -E '^plibpd \(' "$out/plibpd-$mode.log"
done
echo "legcov: profiles: $(ls "$out/prof" | wc -l)"
"$LLVM_BIN/llvm-profdata" merge -sparse -o "$out/leg.profdata" "$out"/prof/*.profraw || exit 1
"$LLVM_BIN/llvm-cov" export -format=lcov -instr-profile="$out/leg.profdata" \
  -ignore-filename-regex='(^|/)(tests?|.*_tests?)(/|\.rs$)|/rustc/|\.cargo/|/registry/' "$bin" > "$out/leg.lcov" || exit 1
echo "legcov: per-line export $out/leg.lcov"
exit $rc
