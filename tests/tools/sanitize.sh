#!/bin/sh
# tests/tools/sanitize.sh <pdlang> <out> [--rows FILE] [--jobs N] [--c FILE]... [--no-c] [--no-rows]:
# AddressSanitizer and UndefinedBehaviorSanitizer over the C externals runtime and the compiled patches
# (ci/run.sh sanitize; run in the CI image, whose clang has the sanitizer runtimes). Report-only: it judges memory
# errors, not the audio's parity.
#
# (a) The externals runtime's C tests: `make -C tests extlib` (tests/Makefile: tests/tools/extlib.sh and
#     externals/test_extrt_objects.c, which build externals/test_extrt_*.c against externals/extrt/extrt.c), its
#     C compiler $CC a clang with -fsanitize=address,undefined, in <out>/c. Every program of the run is built so,
#     the runtime's libraries included (the wasm32 and arm ones keep their own compilers). Each program is a row
#     `c:<program>`: one per externals/test_extrt_*.c, and one for any other program of the run that reports. A run
#     of `make extlib` that fails is a finding of row `c:extlib`, kind `fail`, with its FAIL line. --c FILE
#     (repeatable) runs FILE instead, a C program built alone (-I externals/include) and run with no argument.
# (b) The suite rows of the rows list (default tests/tools/sanitize-rows.txt; FILE: one row name a line, `#`
#     comments; native rows only, never a -wasm32 or -thumbv7em one): each row's `<row>.out` made twice by the
#     suite's own rules (tests/rules.mk, tests/tools/render.sh), the same flags, host and events, the compiler a
#     wrapper that emits the module as IR (`-S -emit-llvm`, the IR `-c` would emit, without the runtime an object
#     embeds) and compiles it with clang -O1, the externals runtime (extrt.c) built by $CC and joined to the object
#     of a module that calls it, and $CC a clang: tests/host.c, the runtime and the classes' C (an -extlib row's
#     library too). Plainly in <out>/plain; instrumented in <out>/asan,
#     every function of the IR marked `sanitize_address` (clang's AddressSanitizer pass instruments only the
#     functions that carry it) and both clangs given -fsanitize=address. Both $CC end with -fno-fast-math: a class
#     the suite builds -ffast-math (as libpd.a's) is reassociated otherwise once instrumented, and the two renders
#     would differ in the last bits. The host allocates the ctx and its blocks apart (aligned_alloc / calloc), so
#     an access past the ctx, or past a block, is reported; one inside
#     the ctx (from one object's state into another's) is not, nor one inside the rounding of the ctx to 16 bytes.
#     The runtime serves a class's getbytes and malloc from the ctx's one heap (extrt.c heap_alloc), so an
#     overflow from one of its blocks into the next is not reported either: only one past the heap.
#
# Both parts run in recover mode (-fsanitize-recover, halt_on_error=0), each report written to a file
# (log_path, log_exe_name: <out>/<part>/rep/r.<program>.<pid>) and the program run on. Leak detection is off
# (tests/host.c and the tests free what they allocate at exit only). UndefinedBehaviorSanitizer's `function` check
# is off: Pd's class API calls each method through a cast of its own pointer type (t_newmethod, t_method), which
# that check reports at every call.
#
# A finding is listed as `FINDING: <row> <kind> <first frame of the report>`, once per distinct kind and frame
# (kind: AddressSanitizer's error, `heap-buffer-overflow`, ..., or `undefined-behavior`; the frame: the report's
# first `#0` frame, its address dropped, or the `file:line:col` of an UndefinedBehaviorSanitizer report). A row of
# (b) with no report whose instrumented audio is not byte for byte the plain build's (cmp), or whose instrumented
# render did not finish, is listed as `DIFFER: <row> <why>`; a row the compiler refuses (both renders empty, as the
# suite's refused rows) is `refused` and clean. Then one line
#   sanitize: rows=<n> clean=<c> findings=<f> differ=<d>
# (n = c + f + d, a row with a report among the findings, the `c:` rows counted with the suite's), and the exit is 0
# iff f = 0 and d = 0, 1 otherwise, 2 for a usage or set-up error (a plain render that fails, a row that is not
# native). --jobs N (default 4) makes N renders at a time. CLANG (default /opt/llvm/bin/clang) is the compiler of
# both parts; TESTS_ARGS adds `make` variables to (b)'s two runs (the self-test's CASES_DIR / PATCHES_DIR).
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
usage="usage: sh tests/tools/sanitize.sh <pdlang> <out> [--rows FILE] [--jobs N] [--c FILE]... [--no-c] [--no-rows]"
[ $# -ge 2 ] || { echo "$usage" >&2; exit 2; }
pdlang=$1 out=$2
shift 2
rowsf=$HERE/sanitize-rows.txt jobs=4 cfiles= doc=1 dorows=1
while [ $# -gt 0 ]; do
  case $1 in
    --rows) rowsf=${2:-}; shift ;;
    --jobs) jobs=${2:-}; shift ;;
    --c) [ -f "${2:-}" ] || { echo "sanitize: no C file '${2:-}'" >&2; exit 2; }
      cfiles="$cfiles $(cd "$(dirname "$2")" && pwd)/$(basename "$2")"; shift ;;
    --no-c) doc= ;;
    --no-rows) dorows= ;;
    *) echo "sanitize: unknown argument '$1' ($usage)" >&2; exit 2 ;;
  esac
  shift
done
CLANG=${CLANG:-/opt/llvm/bin/clang}
[ -x "$pdlang" ] || { echo "sanitize: no pdlang at '$pdlang'" >&2; exit 2; }
[ -x "$CLANG" ] || { echo "sanitize: no clang at '$CLANG' (set CLANG)" >&2; exit 2; }
case $jobs in ''|*[!0-9]*|0) echo "sanitize: --jobs needs a positive number, not '$jobs'" >&2; exit 2 ;; esac
[ -z "$dorows" ] || [ -f "$rowsf" ] || { echo "sanitize: no rows file '$rowsf'" >&2; exit 2; }
case $pdlang in /*) ;; *) pdlang=$PWD/$pdlang ;; esac
mkdir -p "$out" || exit 2
out=$(cd "$out" && pwd)
t0=$(date +%s)
cd "$ROOT" || exit 2
rm -rf "$out/bin" "$out/c" "$out/plain" "$out/asan" "$out"/rows.* "$out"/res.*
mkdir -p "$out/bin" "$out/c/rep" "$out/plain" "$out/asan/rep"
: > "$out/res.find"
: > "$out/res.differ"
: > "$out/res.clean"

# The compilers: a one-word $CC each (externals/build.sh runs "$CC"), and the instrumenting pdlang.
{
  echo '#!/bin/sh'
  echo "exec $CLANG -fsanitize=address,undefined -fno-sanitize=function -fsanitize-recover=address,undefined -fno-omit-frame-pointer -g \"\$@\""
} > "$out/bin/cc-c"
{
  echo '#!/bin/sh'
  echo "exec $CLANG -fsanitize=address -fsanitize-recover=address -fno-omit-frame-pointer -g \"\$@\" -fno-fast-math"
} > "$out/bin/cc-asan"
{
  echo '#!/bin/sh'
  echo "exec $CLANG -fno-omit-frame-pointer -g \"\$@\" -fno-fast-math"
} > "$out/bin/cc-plain"
# wrapper FILE MARK CLANGFLAGS CC: a pdlang that builds `-c -o X` as the module's IR, each function marked MARK (none
# when empty), compiled by clang CLANGFLAGS -O1; a module that calls the externals runtime gets it in its object, as
# `-c` embeds it: extrt.c built by CC (as tests/tools/render.sh builds it), joined by `ld -r`. Any other command is
# pdlang's.
wrapper () {
  {
    echo '#!/bin/sh'
    echo 'o= c= skip='
    echo 'for a do'
    echo '  shift'
    echo '  if [ -n "$skip" ]; then o=$a skip=; continue; fi'
    echo '  case $a in -c) c=1; continue ;; -o) skip=1; continue ;; esac'
    echo '  set -- "$@" "$a"'
    echo 'done'
    echo "[ -n \"\$c\" ] && [ -n \"\$o\" ] || exec \"$pdlang\" \"\$@\" \${o:+-o \"\$o\"}"
    echo "\"$pdlang\" \"\$@\" -S -emit-llvm -o \"\$o.ll\" || exit \$?"
    if [ -n "$2" ]; then
      # A function with no attribute group gets one of its own; each group gets the attribute.
      echo "awk '/^define / && !/ #[0-9]+ / { sub(/\\{[ \\t]*\$/, \"#77777 {\"); own = 1 }"
      echo "  /^attributes #[0-9]+ = \\{ / { sub(/= \\{ /, \"= { $2 \") }"
      echo "  { print } END { if (own) print \"attributes #77777 = { $2 }\" }' \"\$o.ll\" > \"\$o.san.ll\" || exit 125"
    else
      echo "cp \"\$o.ll\" \"\$o.san.ll\" || exit 125"
    fi
    echo "$CLANG $3 -O1 -c \"\$o.san.ll\" -o \"\$o.mod.o\" ||"
    echo '  { echo "sanitize: clang could not build the module $o.san.ll" >&2; exit 125; }'
    echo "if grep -q '^declare .*@pdlang_ext_' \"\$o.ll\"; then"
    echo "  \"$4\" -std=c99 -O2 -I \"$ROOT/externals/include\" -c \"$ROOT/externals/extrt/extrt.c\" -o \"\$o.extrt.o\" &&"
    echo "    ld -r \"\$o.mod.o\" \"\$o.extrt.o\" -o \"\$o\" ||"
    echo '    { echo "sanitize: could not join the externals runtime to $o" >&2; exit 125; }'
    echo "else mv \"\$o.mod.o\" \"\$o\"; fi"
  } > "$1"
  chmod +x "$1"
}
wrapper "$out/bin/pdlang-asan" sanitize_address "-fsanitize=address -fsanitize-recover=address" "$out/bin/cc-asan"
wrapper "$out/bin/pdlang-plain" "" "" "$out/bin/cc-plain"
chmod +x "$out/bin/cc-c" "$out/bin/cc-asan" "$out/bin/cc-plain"

# collect ROWPREFIX REPDIR: one `<row>\t<kind>\t<frame>` line per distinct report of each file of REPDIR (named
# r.<program>.<pid>) to res.find; the row is ROWPREFIX<program>, less a trailing `.exe`.
collect () {
  for f in "$2"/r.*; do
    [ -f "$f" ] || continue
    p=${f##*/r.}
    p=${p%.*}
    p=${p%.exe}
    awk -v row="$1$p" '
      function emit() { if (kind != "") { print row "\t" kind "\t" (frame == "" ? "?" : frame) }; kind = ""; frame = "" }
      /ERROR: AddressSanitizer: / { emit(); kind = $0; sub(/.*ERROR: AddressSanitizer: /, "", kind); sub(/ .*/, "", kind); next }
      / runtime error: / { emit(); kind = "undefined-behavior"; frame = $0; sub(/: runtime error: .*/, "", frame); next }
      kind != "" && frame == "" && /^ *#0 / { frame = $0; sub(/^ *#0 0x[0-9a-f]+ /, "", frame); sub(/^in /, "", frame) }
      END { emit() }' "$f"
  done | sort -u >> "$out/res.find"
}

# (a) the externals runtime's C tests
if [ -n "$doc" ]; then
  echo "sanitize: (a) the externals runtime's C tests (-fsanitize=address,undefined)"
  san_env="detect_leaks=0:halt_on_error=0:log_path=$out/c/rep/r:log_exe_name=1"
  ub_env="print_stacktrace=1:halt_on_error=0:log_path=$out/c/rep/r:log_exe_name=1"
  : > "$out/rows.c"
  if [ -n "$cfiles" ]; then
    for f in $cfiles; do
      n=$(basename "$f" .c)
      echo "c:$n" >> "$out/rows.c"
      if ! "$out/bin/cc-c" -O1 -I "$ROOT/externals/include" "$f" -o "$out/c/$n" -lm > "$out/c/$n.cc.log" 2>&1; then
        echo "sanitize: $f does not compile ($out/c/$n.cc.log)" >&2; tail -n 5 "$out/c/$n.cc.log" >&2; exit 2
      fi
      (cd "$out/c" && ASAN_OPTIONS=$san_env UBSAN_OPTIONS=$ub_env timeout -k 5 300 "./$n" > "$n.log" 2>&1)
    done
  else
    for f in "$ROOT"/externals/test_extrt_*.c; do echo "c:$(basename "$f" .c)" >> "$out/rows.c"; done
    ASAN_OPTIONS=$san_env UBSAN_OPTIONS=$ub_env make -C "$ROOT/tests" extlib BUILD="$out/c/build" CC="$out/bin/cc-c" \
      PDLANG="$pdlang" > "$out/c/extlib.log" 2>&1
    if [ $? -ne 0 ]; then
      echo "c:extlib" >> "$out/rows.c"
      printf 'c:extlib\tfail\t%s\n' "$(grep -m 1 'FAIL' "$out/c/extlib.log" || tail -n 1 "$out/c/extlib.log")" >> "$out/res.find"
    fi
  fi
  collect c: "$out/c/rep"
  cut -f 1 "$out/res.find" | grep '^c:' | sort -u > "$out/rows.cfind"
  sort -u "$out/rows.c" "$out/rows.cfind" > "$out/rows.call"
  grep -vxF -f "$out/rows.cfind" "$out/rows.call" >> "$out/res.clean" </dev/null
fi

# (b) the suite rows
if [ -n "$dorows" ]; then
  grep -v '^[[:space:]]*#' "$rowsf" | awk 'NF { print $1 }' > "$out/rows.b"
  bad=$(grep -E 'wasm32|thumbv7em' "$out/rows.b" </dev/null)
  [ -z "$bad" ] || { echo "sanitize: not native rows in $rowsf: $bad" >&2; exit 2; }
  nb=$(wc -l < "$out/rows.b")
  echo "sanitize: (b) $nb suite rows, plain and with -fsanitize=address (--jobs $jobs)"
  targets=$(sed 's/$/.out/' "$out/rows.b")
  # shellcheck disable=SC2086
  make -k -j "$jobs" -C "$out/plain" -f "$ROOT/tests/rules.mk" TESTS="$ROOT/tests" PDLANG="$out/bin/pdlang-plain" \
    CC="$out/bin/cc-plain" ${TESTS_ARGS:-} \
    $targets > "$out/plain.log" 2>&1
  missing=
  while read -r r; do [ -f "$out/plain/$r.out" ] || missing="$missing $r"; done < "$out/rows.b"
  if [ -n "$missing" ]; then
    echo "sanitize: the plain render of these rows failed ($out/plain.log):$missing" >&2
    grep -m 5 -i 'error' "$out/plain.log" >&2
    exit 2
  fi
  # shellcheck disable=SC2086
  ASAN_OPTIONS="detect_leaks=0:halt_on_error=0:log_path=$out/asan/rep/r:log_exe_name=1" \
    make -k -j "$jobs" -C "$out/asan" -f "$ROOT/tests/rules.mk" TESTS="$ROOT/tests" PDLANG="$out/bin/pdlang-asan" \
    CC="$out/bin/cc-asan" ${TESTS_ARGS:-} $targets > "$out/asan.log" 2>&1
  collect "" "$out/asan/rep"
  cut -f 1 "$out/res.find" | sort -u > "$out/rows.find"
  nref=0
  while read -r r; do
    grep -qxF "$r" "$out/rows.find" && continue
    if [ ! -f "$out/asan/$r.out" ]; then
      echo "$r	the instrumented render did not finish ($out/asan.log)" >> "$out/res.differ"
    elif grep -q 'render-timeout' "$out/asan/$r.log" 2>/dev/null; then
      echo "$r	the instrumented render timed out ($out/asan/$r.log)" >> "$out/res.differ"
    elif [ "$(grep pdlang-rc "$out/plain/$r.log")" != "$(grep pdlang-rc "$out/asan/$r.log")" ]; then
      echo "$r	the instrumented build exited otherwise: $(grep pdlang-rc "$out/asan/$r.log") ($out/asan/$r.log)" >> "$out/res.differ"
    elif ! cmp -s "$out/plain/$r.out" "$out/asan/$r.out"; then
      echo "$r	the audio differs: $(cmp "$out/plain/$r.out" "$out/asan/$r.out" 2>&1 | head -n 1)" >> "$out/res.differ"
    else
      echo "$r" >> "$out/res.clean"
      [ -s "$out/plain/$r.out" ] || nref=$((nref + 1))
    fi
  done < "$out/rows.b"
  echo "sanitize: $nref of the clean rows are refused by the compiler (both renders empty)"
fi

tab=$(printf '\t')
while IFS="$tab" read -r r k fr; do echo "FINDING: $r $k $fr"; done < "$out/res.find"
while IFS="$tab" read -r r why; do echo "DIFFER: $r $why"; done < "$out/res.differ"
nf=$(cut -f 1 "$out/res.find" | sort -u | wc -l)
nd=$(wc -l < "$out/res.differ")
nc=$(wc -l < "$out/res.clean")
nf=$((nf)) nd=$((nd)) nc=$((nc))
echo "sanitize: wall time $(( $(date +%s) - t0 )) s"
echo "sanitize: rows=$((nc + nf + nd)) clean=$nc findings=$nf differ=$nd"
[ $((nf + nd)) -eq 0 ]
