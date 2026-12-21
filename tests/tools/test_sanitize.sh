#!/bin/sh
# tests/tools/test_sanitize.sh: tests/tools/sanitize.sh's verdicts on planted errors (needs the CI image's clang
# with its sanitizer runtimes, $CLANG or /opt/llvm/bin/clang; ci/run.sh quick runs it). Its fixtures are written
# here, in a temporary folder:
#   C programs (--c): over.c writes one int past a malloc'd block (-> heap-buffer-overflow in main), ub.c adds 1 to
#     INT_MAX (-> undefined-behavior at its line), clean.c does neither (-> clean).
#   modules (--rows, through a one-family suite, CASES_DIR / PATCHES_DIR): a fake pdlang writes a hand-written module
#     for each patch, the host ABI tests/host.c calls with a 16-byte ctx: psan_clean's pdlang_process stores into the
#     ctx's last word (-> clean, its audio the plain build's), psan_over's one word past the ctx (-> heap-buffer-overflow
#     in pdlang_process), psan_nogroup's the same from functions without an attribute group (the wrapper gives them
#     one: -> heap-buffer-overflow too).
# Then the summary lines and exits, a non-native row and the usage errors.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
SAN="$HERE/sanitize.sh"
CLANG=${CLANG:-/opt/llvm/bin/clang}
export CLANG
W=$(mktemp -d) || exit 1
trap 'rm -rf "$W"' EXIT
fails=0
bad () { echo "test_sanitize: FAIL: $*"; fails=$((fails + 1)); }

mkdir -p "$W/src"
printf '%s\n' '#include <stdlib.h>' \
  'int main(int argc, char **argv) { int *p = malloc(8 * sizeof *p); (void)argv; p[8] = argc; int r = p[8]; free(p); return r - 1; }' \
  > "$W/src/over.c"
printf '%s\n' '#include <limits.h>' '#include <stdio.h>' \
  'int main(int argc, char **argv) { int x = INT_MAX; (void)argv; x += argc; printf("%d\n", x); return 0; }' > "$W/src/ub.c"
printf '%s\n' '#include <stdlib.h>' \
  'int main(void) { int *p = calloc(8, sizeof *p); p[7] = 1; int r = p[7]; free(p); return r - 1; }' > "$W/src/clean.c"

sh "$SAN" /bin/true "$W/o1" --no-rows --c "$W/src/over.c" --c "$W/src/ub.c" --c "$W/src/clean.c" > "$W/run1.log" 2>&1
rc=$?
[ "$rc" = 1 ] || bad "C run exited $rc, not 1 (two findings)"
grep -q '^sanitize: rows=3 clean=1 findings=2 differ=0$' "$W/run1.log" || bad "C run summary: $(grep '^sanitize: rows' "$W/run1.log")"
grep -q '^FINDING: c:over heap-buffer-overflow main .*over\.c:2' "$W/run1.log" || bad "over.c's heap overflow is not reported in main"
grep -q '^FINDING: c:ub undefined-behavior .*ub\.c:3' "$W/run1.log" || bad "ub.c's signed overflow is not reported at its line"
grep -q 'FINDING: c:clean' "$W/run1.log" && bad "clean.c is reported"

# The modules: a 16-byte ctx; pdlang_process writes 0.25 to its first output channel's first frame and stores the
# block's frame count at ctx + OFFSET (12: the ctx's last word; 16: past it).
module () {
  attr=$2
  cat <<EOF
define i32 @pdlang_ctx_size() $attr{
  ret i32 16
}
define void @pdlang_init(ptr %ctx, double %sr) $attr{
  call void @llvm.memset.p0.i64(ptr %ctx, i8 0, i64 16, i1 false)
  ret void
}
define void @pdlang_init_blocks(ptr %b, double %sr, ptr %h, i32 %n) $attr{
  ret void
}
define i32 @pdlang_block_info(i32 %i, ptr %info) $attr{
  ret i32 0
}
define void @pdlang_process(ptr %ctx, ptr %out, i32 %n) $attr{
  %l = load ptr, ptr %out
  store float 2.500000e-01, ptr %l
  %p = getelementptr inbounds i8, ptr %ctx, i64 $1
  store i32 %n, ptr %p
  ret void
}
define void @pdlang_process_in(ptr %ctx, ptr %in, ptr %out, i32 %n) $attr{
  call void @pdlang_process(ptr %ctx, ptr %out, i32 %n)
  ret void
}
define i32 @pdlang_num_inputs() $attr{
  ret i32 0
}
define i32 @pdlang_send(ptr %ctx, i32 %r, double %d, ptr %a, i32 %n) $attr{
  ret i32 -1
}
define i32 @pdlang_param_info(i32 %i, ptr %info) $attr{
  ret i32 0
}
declare void @llvm.memset.p0.i64(ptr, i8, i64, i1)
EOF
  [ -z "$attr" ] || echo 'attributes #0 = { nounwind }'
}
mkdir -p "$W/mod" "$W/patches/psan" "$W/cases"
module 12 '#0 ' > "$W/mod/psan_clean.ll"
module 16 '#0 ' > "$W/mod/psan_over.ll"
module 16 '' > "$W/mod/psan_nogroup.ll"
for p in psan_clean psan_over psan_nogroup; do
  echo '#N canvas 0 0 200 100 12;' > "$W/patches/psan/$p.pd"
  printf '%s-libpd: golden/libpd/%s.out\n\texact $@ $^\n\n' "$p" "$p" >> "$W/cases/psan.mk"
  echo "$p-libpd" >> "$W/rows.txt"
done
: > "$W/dev.tsv"
# The fake pdlang: `<patch> <flags...> -o <out>` writes the patch's module to <out>.
{
  echo '#!/bin/sh'
  echo 'src=$1 out=; while [ $# -gt 0 ]; do [ "$1" = -o ] && out=$2; shift; done'
  echo "cp \"$W/mod/\$(basename \"\$src\" .pd).ll\" \"\$out\""
} > "$W/pdlang"
chmod +x "$W/pdlang"
TESTS_ARGS="CASES_DIR=$W/cases PATCHES_DIR=$W/patches DEVIATIONS=$W/dev.tsv" \
  sh "$SAN" "$W/pdlang" "$W/o2" --no-c --rows "$W/rows.txt" --jobs 2 > "$W/run2.log" 2>&1
rc=$?
[ "$rc" = 1 ] || bad "module run exited $rc, not 1 (two findings)"
grep -q '^sanitize: rows=3 clean=1 findings=2 differ=0$' "$W/run2.log" ||
  bad "module run summary: $(grep '^sanitize: rows' "$W/run2.log")"
grep -q '^FINDING: psan_over-libpd heap-buffer-overflow pdlang_process' "$W/run2.log" ||
  bad "the store past the ctx is not reported in pdlang_process"
grep -q '^FINDING: psan_nogroup-libpd heap-buffer-overflow pdlang_process' "$W/run2.log" ||
  bad "the store past the ctx from functions without an attribute group is not reported"
grep -q 'psan_clean' "$W/run2.log" && bad "the clean module is listed"
[ -s "$W/o2/asan/psan_clean-libpd.out" ] || bad "the clean module's instrumented render is empty"
cmp -s "$W/o2/plain/psan_clean-libpd.out" "$W/o2/asan/psan_clean-libpd.out" || bad "the clean module's two renders differ"
nm "$W/o2/plain/psan_clean-libpd.o" 2> /dev/null | grep -q __asan_ && bad "the plain build is instrumented"
nm "$W/o2/asan/psan_clean-libpd.o" 2> /dev/null | grep -q __asan_report || bad "the instrumented build has no __asan_report call"

echo psan_clean-libpd > "$W/rows3.txt"
TESTS_ARGS="CASES_DIR=$W/cases PATCHES_DIR=$W/patches DEVIATIONS=$W/dev.tsv" \
  sh "$SAN" "$W/pdlang" "$W/o3" --no-c --rows "$W/rows3.txt" > "$W/run3.log" 2>&1
rc=$?
[ "$rc" = 0 ] || bad "a clean row exited $rc, not 0"
grep -q '^sanitize: rows=1 clean=1 findings=0 differ=0$' "$W/run3.log" || bad "clean run summary: $(grep '^sanitize: rows' "$W/run3.log")"

echo psan_clean-hvcc-wasm32 > "$W/rows4.txt"
sh "$SAN" "$W/pdlang" "$W/o4" --no-c --rows "$W/rows4.txt" > /dev/null 2>&1
rc=$?
[ "$rc" = 2 ] || bad "a wasm32 row exited $rc, not 2"
sh "$SAN" > /dev/null 2>&1
rc=$?
[ "$rc" = 2 ] || bad "no arguments exited $rc, not 2"
sh "$SAN" "$W/pdlang" "$W/o5" --jobs 0 > /dev/null 2>&1
rc=$?
[ "$rc" = 2 ] || bad "--jobs 0 exited $rc, not 2"
if [ "$fails" -ne 0 ]; then
  echo "test_sanitize: $fails failure(s)"
  for l in run1 run2 run3; do [ -f "$W/$l.log" ] && { echo "--- $l"; grep -v '^ci/container' "$W/$l.log" | tail -n 15; }; done
  exit 1
fi
echo "test_sanitize: PASS (a heap overflow and a signed overflow in C programs, a store past the ctx in two modules, a clean program and module, usage)"
