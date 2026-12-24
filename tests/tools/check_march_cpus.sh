#!/bin/sh
# tests/tools/check_march_cpus.sh: pdlang_codegen::X86_64_CPUS (the CPU names `-march=` accepts on an x86_64 host,
# crates/pdlang-codegen/src/lib.rs) against clang's own list, the "valid target CPU values" note that
# `clang -march=foo` prints. Image-only: the clang is the image's, from the LLVM release pdlang links (ci/Dockerfile's
# LLVM_VER tarball, /opt/llvm), and the script stops (exit 2) unless its version is `llvm-config --version`'s.
#   ci/container.sh run sh tests/tools/check_march_cpus.sh [SOURCE]    (default: the lib.rs beside this harness)
# Prints `march-cpus: OK (N names, clang X)`, or each name only in clang's note (`missing:`) or only in the source
# (`extra:`), or `order differs` when the names agree but their order does not, and exits 1. Exit 2: a setup error
# (not in the image, a version disagreement, no list found).
#   ci/container.sh run sh tests/tools/check_march_cpus.sh --self-test
# runs the check on the source, then on a copy with one name removed and one made-up name added, which must fail
# naming both; exit 0 when both hold.
set -u
here=$(cd "$(dirname "$0")" && pwd)
CLANG=${PDLANG_CLANG:-/opt/llvm/bin/clang}
LLVM_CONFIG=${PDLANG_LLVM_CONFIG:-/opt/llvm/bin/llvm-config}
DEFAULT_SRC=$here/../../crates/pdlang-codegen/src/lib.rs

if [ "${PDLANG_CONTAINER:-0}" != "1" ]; then
  echo "check_march_cpus.sh: image-only: run it as ci/container.sh run sh tests/tools/check_march_cpus.sh" >&2
  exit 2
fi

# check SOURCE: the comparison; prints the result, returns 0 / 1 / 2.
check () {
  src=$1
  [ -r "$src" ] || { echo "march-cpus: cannot read $src" >&2; return 2; }
  cv=$("$CLANG" --version 2>/dev/null | sed -n '1s/.*clang version \([0-9][0-9.]*\).*/\1/p')
  lv=$("$LLVM_CONFIG" --version 2>/dev/null)
  if [ -z "$cv" ] || [ "$cv" != "$lv" ]; then
    echo "march-cpus: clang ($CLANG) is version '${cv}', llvm-config ($LLVM_CONFIG) '${lv}': not the LLVM pdlang links" >&2
    return 2
  fi
  w=$(mktemp -d "${SCRATCH_DIR:-${TMPDIR:-/tmp}}/check_march_cpus.XXXXXX") || return 2
  # The source's list: the quoted names from `pub const X86_64_CPUS` to the closing `];`, one per line, in order.
  sed -n '/^pub const X86_64_CPUS: /,/^];/p' "$src" | sed -n 's/^ *"\([^"]*\)",* *$/\1/p' > "$w/src.txt"
  # clang's: its note after an unknown CPU, split on ", ".
  "$CLANG" -march=foo -x c -c /dev/null -o /dev/null 2> "$w/clang.err"
  sed -n 's/^note: valid target CPU values are: //p' "$w/clang.err" | sed 's/, /\n/g' > "$w/clang.txt"
  if [ ! -s "$w/src.txt" ] || [ ! -s "$w/clang.txt" ]; then
    echo "march-cpus: no list found (source $(wc -l < "$w/src.txt") names, clang note $(wc -l < "$w/clang.txt") names)" >&2
    rm -rf "$w"
    return 2
  fi
  sort "$w/src.txt" > "$w/src.sorted"
  sort "$w/clang.txt" > "$w/clang.sorted"
  comm -13 "$w/src.sorted" "$w/clang.sorted" | sed 's/^/march-cpus: missing: /' > "$w/diff.txt"
  comm -23 "$w/src.sorted" "$w/clang.sorted" | sed 's/^/march-cpus: extra: /' >> "$w/diff.txt"
  if [ ! -s "$w/diff.txt" ] && ! cmp -s "$w/src.txt" "$w/clang.txt"; then
    echo "march-cpus: order differs from clang's note" > "$w/diff.txt"
  fi
  n=$(wc -l < "$w/src.txt")
  if [ -s "$w/diff.txt" ]; then
    cat "$w/diff.txt"
    echo "march-cpus: FAIL: $src's X86_64_CPUS ($n names) is not clang $cv's list ($(wc -l < "$w/clang.txt") names)"
    rm -rf "$w"
    return 1
  fi
  echo "march-cpus: OK ($n names, clang $cv)"
  rm -rf "$w"
  return 0
}

if [ "${1:-}" = "--self-test" ]; then
  check "$DEFAULT_SRC" || { echo "march-cpus self-test: FAIL: the check fails on the source itself"; exit 1; }
  t=$(mktemp -d "${SCRATCH_DIR:-${TMPDIR:-/tmp}}/check_march_cpus_self.XXXXXX") || exit 2
  trap 'rm -rf "$t"' EXIT
  # The copy: `skx` removed, `pdlang-not-a-cpu` added after `x86-64-v4`.
  sed -e '/^    "skx",$/d' -e 's/^    "x86-64-v4",$/    "x86-64-v4",\n    "pdlang-not-a-cpu",/' "$DEFAULT_SRC" > "$t/lib.rs"
  check "$t/lib.rs" > "$t/out.txt"
  rc=$?
  # Shown as `(planted) ...` without the FAIL word, so a gate summary's failure grep does not pick up the expected one.
  sed -e 's/^march-cpus: FAIL: /march-cpus: /' -e 's/^march-cpus: /march-cpus: (planted) /' "$t/out.txt"
  if [ "$rc" = 1 ] && grep -qx 'march-cpus: missing: skx' "$t/out.txt" \
     && grep -qx 'march-cpus: extra: pdlang-not-a-cpu' "$t/out.txt"; then
    echo "march-cpus self-test: PASS (the planted missing and extra names fail the check)"
    exit 0
  fi
  echo "march-cpus self-test: FAIL: the planted copy gave rc $rc, not 1 naming skx and pdlang-not-a-cpu"
  exit 1
fi

check "${1:-$DEFAULT_SRC}"
