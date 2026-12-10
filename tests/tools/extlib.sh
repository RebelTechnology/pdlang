#!/bin/sh
# extlib.sh <libdir>: the checks of the C externals library (externals/build.sh) that judge no row, run by
# `make -C tests extlib` on the three libraries rules.mk builds for the `-extlib*` rows:
# <libdir>/{native,wasm32,arm}/libpdlang_ext.a, each with its classes.txt and obj/extrt.o.
#
# 1. The classes `externals/build.sh classes` prints are the descriptors of externals/descriptors/.
# 2. Each library built the externals runtime and every one of those classes (an `ok` line each in its classes.txt, no `fail`).
# 3. The runtime's own formatter (extrt.c under -DEXTRT_NO_STDIO, the arm build's) equals the host's vsnprintf, and
#    pdlang_ext_set_heap past the pool posts once and is counted (externals/test_extrt_fmt.c, compiled with $CC).
#    Three starts in one process give one output, a class setup's table kept in the setup pool and a constructor's heap
#    of 160,000 B (externals/test_extrt_keep.c). Then pdlang_init's external calls for a bob~ box (externals/test_extrt_init.c) on a native runtime with the arm pools
#    (the -D flags of the arm case of externals/build.sh): no post, nothing failed; with the object pool at 128 bytes
#    (bob~ is 176): one post reaches the hook pdlang_ext_set_print set before init, pdlang_ext_failed() is 1, the box inert.
#    The same calls started on a block the host gives (pdlang_ext_start_block, bob~'s counts): a block of
#    extrt_block_bytes(counts) runs bob~ with no post and nothing failed; a block 16 bytes smaller is refused with one
#    post naming the block's size and the size needed, pdlang_ext_failed() is 1, and nothing is written to it.
#    The same calls, which begin with pdlang_extrt_abi_1 as pdlang_init's do, fail to link with a runtime of another ABI
#    version (built -DEXTRT_ABI=0), the linker naming pdlang_extrt_abi_1.
#    And on a native runtime built with a header's pools (externals/build.sh --pools-from, the lines -emit-header writes for a
#    patch of one bob~): no post, nothing failed, a state smaller than the arm pools'; a header without them is refused.
# 4. The arm library references none of the stdio, heap and syscall symbols below (`arm-none-eabi-nm -u`: the link's
#    --specs=nosys.specs hides an undefined syscall, so a link alone proves nothing), and the runtime's state, the symbol
#    `extrt_state` of its obj/extrt.o, is below 100000 bytes (an OWL2 pedal has 144 KiB of patch RAM for the whole patch).
# 5. The built-in classes fit the pools of the arm runtime (externals/ext_pool_check.sh), and the check's --self-test
#    (a pool one below its use, a class of size 900) fails naming the pool.
# 6. A compiled patch's `externals` block (its -emit-header's PDLANG_EXT_BLOCK) is the runtime's extrt_block_bytes of the
#    header's PDLANG_EXT_COUNTS on native, wasm32 and thumbv7em, for p250_e_lrshiftbob and p259g_two_boxes.
# 7. p250_e_lrshiftbob renders bit for bit the same on one allocation (pdlang_init) and on placed blocks (pdlang_init_blocks).
#
# The rows' own audio (native, wasm32 under wasmtime, the thumbv7em link and its header) is judged by the
# `-extlib`, `-extlib-wasm32` and `-extlib-thumbv7em` rows of cases/externals.mk.
# Work files go to <libdir>/check/ (made afresh). Environment: CC (default cc), ARM_GNU_BIN (the directory of
# arm-none-eabi-nm, default /opt/arm-gnu/bin, as rules.mk), WASI_SDK and WASMTIME (as rules.mk), PDLANG (the compiler of 6
# and 7, default the gates' debug build: $CARGO_TARGET_DIR, else $SCRATCH_DIR/pdlang_cargo_target, then debug/pdlang). Exit 0 when every check holds, 1 naming the first that
# does not, 2 on a usage error.
set -u

[ $# -eq 1 ] || { echo "usage: sh tests/tools/extlib.sh <libdir>" >&2; exit 2; }
lib=$(cd "$1" && pwd) || exit 2
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
ext=$root/externals
nm=${ARM_GNU_BIN:-/opt/arm-gnu/bin}/arm-none-eabi-nm
w=$lib/check
rm -rf "$w"
mkdir -p "$w"
nchecks=0

fail () {
  echo "FAIL extlib: $*"
  exit 1
}
ok () {
  nchecks=$((nchecks + 1))
  echo "extlib: ok $*"
}

classes=$(sh "$ext/build.sh" classes | sort | tr '\n' ' ')
descs=$(cd "$ext/descriptors" && ls -- *.desc | sed 's/\.desc$//' | sort | tr '\n' ' ')
[ "$classes" = "$descs" ] \
  || fail "the classes of externals/build.sh ($classes) are not the descriptors of externals/descriptors/ ($descs)"
ok "the classes of externals/build.sh are the descriptors of externals/descriptors/: $classes"

want=$(($(echo "$classes" | wc -w) + 1))
for t in native wasm32 arm; do
  f=$lib/$t/classes.txt
  [ -f "$lib/$t/libpdlang_ext.a" ] && [ -f "$f" ] || fail "$t: no $lib/$t/libpdlang_ext.a and classes.txt"
  ! grep '^fail' "$f" || fail "$t: externals/build.sh left a class out ($f)"
  n=$(grep -c '^ok ' "$f")
  [ "$n" = "$want" ] || fail "$t: externals/build.sh built $n of $want (the runtime and every class; $f)"
  ok "$t: the library holds the runtime and the $((want - 1)) classes"
done

"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_fmt" "$ext/test_extrt_fmt.c" -lm > "$w/test_extrt_fmt.cc.log" 2>&1 \
  || { cat "$w/test_extrt_fmt.cc.log"; fail "externals/test_extrt_fmt.c does not compile"; }
"$w/test_extrt_fmt" > "$w/test_extrt_fmt.log" 2>&1 \
  || { tail -n 45 "$w/test_extrt_fmt.log"; fail "the runtime's formatter differs from vsnprintf, or set_heap past the pool is not posted and counted ($w/test_extrt_fmt.log)"; }
tail -n 2 "$w/test_extrt_fmt.log"
ok "the runtime's formatter (-DEXTRT_NO_STDIO) equals vsnprintf, set_heap past the pool is posted and counted"
"${CC:-cc}" -O1 -I "$ext/include" -DEXTRT_KEEP_BYTES=33792 -DMAX_KEEP=4 -o "$w/test_extrt_keep" "$ext/test_extrt_keep.c" -lm \
  > "$w/test_extrt_keep.cc.log" 2>&1 || { cat "$w/test_extrt_keep.cc.log"; fail "externals/test_extrt_keep.c does not compile"; }
"$w/test_extrt_keep" > "$w/test_extrt_keep.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_keep.log"; fail "a setup's table is not kept across starts, or a 160,000-byte heap fails ($w/test_extrt_keep.log)"; }
tail -n 1 "$w/test_extrt_keep.log"
ok "three starts in one process give one output: a setup's cached table is kept, a setup's repeated allocation gets its block again, a 160,000-byte heap holds"

# the arm library's pool flags (the `extrtflags=` lines of the arm case of externals/build.sh), built natively
armflags=$(sed -n '/^arm)/,/;;/p' "$ext/build.sh" | grep '^ *extrtflags=' | grep -o -- '-D[A-Za-z_]*\(=[0-9]*\)\{0,1\}' | tr '\n' ' ')
case "$armflags" in *-DEXTRT_OBJ_BYTES=*) ;; *) fail "no -DEXTRT_OBJ_BYTES in the arm case of externals/build.sh ($armflags)" ;; esac
smallflags=$(echo "$armflags" | sed 's/-DEXTRT_OBJ_BYTES=[0-9]*/-DEXTRT_OBJ_BYTES=128/')
"${CC:-cc}" -O1 -I "$ext/include" -w -c "$ext/src/pd/bob~.c" -o "$w/init_bob.o" > "$w/test_extrt_init.cc.log" 2>&1 \
  || { cat "$w/test_extrt_init.cc.log"; fail "externals/src/pd/bob~.c does not compile"; }
for v in fits small; do
  if [ "$v" = fits ]; then f=$armflags; else f=$smallflags; fi
  # shellcheck disable=SC2086
  { "${CC:-cc}" -std=c99 -O1 -I "$ext/include" $f -c "$ext/extrt/extrt.c" -o "$w/init_extrt_$v.o" \
    && "${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_init_$v" "$ext/test_extrt_init.c" "$w/init_extrt_$v.o" "$w/init_bob.o" -lm; } \
    >> "$w/test_extrt_init.cc.log" 2>&1 || { cat "$w/test_extrt_init.cc.log"; fail "externals/test_extrt_init.c ($v: $f) does not build"; }
  "$w/test_extrt_init_$v" "$v" > "$w/test_extrt_init_$v.log" 2>&1 \
    || { cat "$w/test_extrt_init_$v.log"; fail "a runtime failure during pdlang_init is not posted to the host's hook and counted ($v: $f; $w/test_extrt_init_$v.log)"; }
  grep -E '^(small pools: the post|test_extrt_init)' "$w/test_extrt_init_$v.log"
done
ok "pdlang_init with the arm pools posts nothing and fails nothing; with a 128-byte object pool bob~'s failure reaches the host's print hook and pdlang_ext_failed()"

# The same calls on a block of the host's (pdlang_ext_start_block, bob~'s counts): one of extrt_block_bytes(counts) runs
# bob~ with nothing posted; one 16 bytes smaller is refused with one post naming both sizes, counted, nothing written.
for v in block short; do
  "$w/test_extrt_init_fits" "$v" > "$w/test_extrt_init_$v.log" 2>&1 \
    || { cat "$w/test_extrt_init_$v.log"; fail "the runtime on a host's block ($v) does not run bob~, or a block too small is not refused by name and counted ($w/test_extrt_init_$v.log)"; }
  grep -E "^(bob~'s counts|block:|short: the post|test_extrt_init)" "$w/test_extrt_init_$v.log"
done
ok "pdlang_init's calls on a host's block of extrt_block_bytes(counts) post nothing and fail nothing; on one 16 bytes smaller the block is refused with one post, counted, nothing written"

# A runtime of another ABI version: test_extrt_init.c calls pdlang_extrt_abi_1 first, as pdlang_init of a patch with
# externals does, so its link with a runtime built -DEXTRT_ABI=0 (which defines pdlang_extrt_abi_0 only) fails naming it.
# shellcheck disable=SC2086
"${CC:-cc}" -std=c99 -O1 -I "$ext/include" $armflags -DEXTRT_ABI=0 -c "$ext/extrt/extrt.c" -o "$w/init_extrt_abi0.o" \
  > "$w/test_extrt_abi0.cc.log" 2>&1 || { cat "$w/test_extrt_abi0.cc.log"; fail "externals/extrt/extrt.c -DEXTRT_ABI=0 does not compile"; }
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_init_abi0" "$ext/test_extrt_init.c" "$w/init_extrt_abi0.o" "$w/init_bob.o" -lm \
  > "$w/test_extrt_abi0.ld.log" 2>&1
rc=$?
[ "$rc" != 0 ] && grep -q 'pdlang_extrt_abi_1' "$w/test_extrt_abi0.ld.log" \
  || { cat "$w/test_extrt_abi0.ld.log"; fail "linking a patch's calls with a runtime built -DEXTRT_ABI=0 gave exit $rc, not a failure naming pdlang_extrt_abi_1"; }
grep -m 1 'pdlang_extrt_abi_1' "$w/test_extrt_abi0.ld.log"
ok "a runtime of another ABI version (-DEXTRT_ABI=0) does not link with a patch's calls: the linker names pdlang_extrt_abi_1"

# A runtime with one patch's own pools: the PDLANG_EXT_POOL_ lines `pdlang -emit-header` writes for a patch of one bob~ (the
# driver test the_header_of_a_patch_with_externals_gives_the_runtimes_pools pins them), through externals/build.sh
# --pools-from: pdlang_init posts nothing and fails nothing, and the runtime's state is smaller than with the arm pools.
{
  echo "/* the pools of a patch of one bob~ */"
  for p in EXTRT_HEAP_BYTES=16 EXTRT_OBJ_BYTES=176 MAX_CLASSES=1 MAX_METHODS=6 MAX_INST=1 MAX_LETS=2 MAX_SIG=4 MAX_CLOCKS=1; do
    echo "#define PDLANG_EXT_POOL_${p%%=*} ${p#*=}"
  done
} > "$w/bob_pools.h"
sh "$ext/build.sh" native "$w/poolrt" --extrt-only --pools-from "$w/bob_pools.h" > "$w/poolrt.log" 2>&1 \
  || { cat "$w/poolrt.log"; fail "externals/build.sh native --extrt-only --pools-from $w/bob_pools.h failed"; }
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_init_pools" "$ext/test_extrt_init.c" "$w/poolrt/obj/extrt.o" "$w/init_bob.o" -lm \
  >> "$w/test_extrt_init.cc.log" 2>&1 || { cat "$w/test_extrt_init.cc.log"; fail "externals/test_extrt_init.c with the header's pools does not build"; }
"$w/test_extrt_init_pools" fits > "$w/test_extrt_init_pools.log" 2>&1 \
  || { cat "$w/test_extrt_init_pools.log"; fail "pdlang_init with a header's pools (--pools-from $w/bob_pools.h) posted or failed ($w/test_extrt_init_pools.log)"; }
grep -E '^test_extrt_init' "$w/test_extrt_init_pools.log"
s_pools=$(nm -S "$w/poolrt/obj/extrt.o" | awk '$4 == "extrt_state" {print $2}')
s_arm=$(nm -S "$w/init_extrt_fits.o" | awk '$4 == "extrt_state" {print $2}')
[ -n "$s_pools" ] && [ -n "$s_arm" ] && [ "$(printf '%d' "0x$s_pools")" -lt "$(printf '%d' "0x$s_arm")" ] \
  || fail "the runtime built --pools-from $w/bob_pools.h has a state extrt_state of 0x$s_pools bytes, not below the arm pools' 0x$s_arm"
printf '%s\n' '#define PDLANG_EXT_POOLS_NONE 1' > "$w/no_pools.h"
sh "$ext/build.sh" native "$w/poolrt_none" --extrt-only --pools-from "$w/no_pools.h" > "$w/poolrt_none.log" 2>&1
rc=$?
[ "$rc" = 2 ] && grep -q 'no PDLANG_EXT_POOL_ line' "$w/poolrt_none.log" \
  || { cat "$w/poolrt_none.log"; fail "externals/build.sh --pools-from a header without pools gave exit $rc, not 2 naming the missing lines"; }
ok "a runtime with a header's pools (--pools-from, one bob~): pdlang_init posts nothing and fails nothing, state $(printf '%d' "0x$s_pools") B (arm pools $(printf '%d' "0x$s_arm") B natively); a header without pools is refused"

a=$lib/arm/libpdlang_ext.a
"$nm" -u "$a" > "$w/arm_nm_u.txt" || fail "$nm -u $a failed"
awk '$1 == "U" {print $2}' "$w/arm_nm_u.txt" | sort -u > "$w/arm_undef.txt"
"$nm" -g --defined-only "$a" | awk 'NF == 3 {print $3}' | sort -u > "$w/arm_defined.txt"
banned="vsnprintf snprintf printf puts putchar malloc free _write _read _close _lseek _sbrk fopen"
for s in $banned; do
  ! grep -qx "$s" "$w/arm_undef.txt" \
    || fail "the arm library references $s (its objects: $("$nm" -A -u "$a" | grep -w "$s" | cut -d: -f2 | sort -u | tr '\n' ' '))"
done
ok "arm-none-eabi-nm -u: $(wc -l < "$w/arm_undef.txt") undefined names, none of $banned"
echo "extlib: undefined in the arm library and defined by none of its objects: $(comm -23 "$w/arm_undef.txt" "$w/arm_defined.txt" | tr '\n' ' ')"
s_hex=$("$nm" -S "$lib/arm/obj/extrt.o" | awk '$4 == "extrt_state" {print $2}')
[ -n "$s_hex" ] || fail "no symbol extrt_state in the arm runtime object $lib/arm/obj/extrt.o"
s_size=$(printf '%d' "0x$s_hex")
[ "$s_size" -lt 100000 ] || fail "the arm runtime's state extrt_state is $s_size bytes, not below 100000"
ok "arm extrt.o: extrt_state (the runtime's state) = $s_size bytes (limit 99999; the OWL2 pedal's PATCHRAM is 147456 bytes for everything)"

# the pool check writes its host program under SCRATCH_DIR: this run's own work dir
SCRATCH_DIR=$w/pool sh "$ext/ext_pool_check.sh" > "$w/ext_pool_check.log" 2>&1
rc=$?
cat "$w/ext_pool_check.log"
[ "$rc" = 0 ] || fail "a lowered class outgrows a pool of the arm library (externals/ext_pool_check.sh exit $rc; the FAIL line above names the pool)"
ok "the built-in classes fit the pools of the arm runtime (externals/ext_pool_check.sh)"
SCRATCH_DIR=$w/pool sh "$ext/ext_pool_check.sh" --self-test > "$w/ext_pool_selftest.log" 2>&1
rc=$?
tail -n 1 "$w/ext_pool_selftest.log"
[ "$rc" = 0 ] || { cat "$w/ext_pool_selftest.log"; fail "the self-test of externals/ext_pool_check.sh failed"; }
ok "externals/ext_pool_check.sh --self-test"

# 6. The externals block of a compiled patch. For each patch below and each target, the size of the block the compiler
# gives the runtime's state (its -emit-header: block PDLANG_EXT_BLOCK's PDLANG_BLOCK_<i>_SIZE, for the counts
# PDLANG_EXT_COUNTS) equals the runtime's own extrt_block_bytes of those counts on that target: natively and on wasm32
# (under wasmtime) a program linked with the library's obj/extrt.o prints it; on thumbv7em, which the image does not
# run, arm-none-eabi-gcc folds it in a unit that includes extrt.c (a function returning it for the constant counts,
# __attribute__((flatten)), -O2), read from its assembly.
[ -n "${PDLANG:-}" ] || PDLANG=${CARGO_TARGET_DIR:-${SCRATCH_DIR:-}/pdlang_cargo_target}/debug/pdlang
case $PDLANG in */*) ;; *) PDLANG=$(command -v "$PDLANG") ;; esac
[ -x "$PDLANG" ] || fail "no pdlang to compile the externals block's patches with: set PDLANG (default the gates' debug build, \$CARGO_TARGET_DIR or \$SCRATCH_DIR/pdlang_cargo_target, debug/pdlang)"
wasi_sdk=${WASI_SDK:-/opt/wasi-sdk}
wasm_cc="$wasi_sdk/bin/clang --target=wasm32-wasip1 --sysroot=$wasi_sdk/share/wasi-sysroot"
wasmtime=${WASMTIME:-/opt/wasmtime/wasmtime}
arm_cc="${ARM_GNU_BIN:-/opt/arm-gnu/bin}/arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16"
b=$w/block
mkdir -p "$b"
cat > "$b/bytes.c" <<'EOF'
/* extrt_block_bytes of the eleven counts on the command line (struct pdlang_ext_counts, its field order) */
#include <stdio.h>
#include <stdlib.h>
#include <stddef.h>
struct pdlang_ext_counts { unsigned v[11]; };
size_t extrt_block_bytes(const struct pdlang_ext_counts *n);
int main(int argc, char **argv)
{
    struct pdlang_ext_counts n;
    int i;
    if (argc != 12) return 2;
    for (i = 0; i < 11; i++) n.v[i] = (unsigned)strtoul(argv[i + 1], 0, 10);
    printf("%lu\n", (unsigned long)extrt_block_bytes(&n));
    return 0;
}
EOF
"${CC:-cc}" -O1 -o "$b/bytes_native" "$b/bytes.c" "$lib/native/obj/extrt.o" -lm > "$b/bytes.cc.log" 2>&1 \
  || { cat "$b/bytes.cc.log"; fail "the native extrt_block_bytes program does not link with $lib/native/obj/extrt.o"; }
# shellcheck disable=SC2086
$wasm_cc -O1 -o "$b/bytes_wasm32.wasm" "$b/bytes.c" "$lib/wasm32/obj/extrt.o" -lsetjmp >> "$b/bytes.cc.log" 2>&1 \
  || { cat "$b/bytes.cc.log"; fail "the wasm32 extrt_block_bytes program does not link with $lib/wasm32/obj/extrt.o"; }
# the arm build's runtime flags (the `extrtflags=` lines of the arm case of externals/build.sh)
armrt=$(sed -n '/^arm)/,/;;/p' "$ext/build.sh" | grep '^ *extrtflags=' | grep -o -- '-[DW][A-Za-z_]*\(=[0-9]*\)\{0,1\}' | tr '\n' ' ')
for p in p250_e_lrshiftbob p259g_two_boxes; do
  for t in native wasm32 thumbv7em; do
    case $t in native) tf= ;; wasm32) tf=--target=wasm32 ;; *) tf=--target=thumbv7em-none-eabihf ;; esac
    # shellcheck disable=SC2086
    "$PDLANG" "$root/tests/patches/externals/$p.pd" $tf -emit-header="$b/$p.$t.h" -c -o "$b/$p.$t.o" > "$b/$p.$t.log" 2>&1 \
      || { cat "$b/$p.$t.log"; fail "$p ($t) does not compile"; }
    i=$(sed -n 's/^#define PDLANG_EXT_BLOCK \([0-9][0-9]*\)$/\1/p' "$b/$p.$t.h")
    counts=$(sed -n 's/^#define PDLANG_EXT_COUNTS {\([0-9, ]*\)}$/\1/p' "$b/$p.$t.h")
    [ -n "$i" ] && [ -n "$counts" ] || fail "$p ($t): its header has no PDLANG_EXT_BLOCK and PDLANG_EXT_COUNTS lines ($b/$p.$t.h)"
    size=$(sed -n "s/^#define PDLANG_BLOCK_${i}_SIZE \([0-9][0-9]*\)$/\1/p" "$b/$p.$t.h")
    [ -n "$size" ] || fail "$p ($t): its header has no PDLANG_BLOCK_${i}_SIZE line ($b/$p.$t.h)"
    args=$(echo "$counts" | tr -d ',')
    case $t in
      native)
        # shellcheck disable=SC2086
        rt=$("$b/bytes_native" $args) ;;
      wasm32)
        # shellcheck disable=SC2086
        rt=$("$wasmtime" run "$b/bytes_wasm32.wasm" $args) ;;
      *)
        printf '#include "extrt.c"\n__attribute__((flatten)) size_t ext_block_bytes(void)\n{\n    static const struct pdlang_ext_counts n = {%s};\n    return extrt_block_bytes(&n);\n}\n' \
          "$counts" > "$b/$p.arm.c"
        # shellcheck disable=SC2086
        $arm_cc $armrt -O2 -I "$ext/include" -I "$ext/extrt" -S -o "$b/$p.arm.s" "$b/$p.arm.c" > "$b/$p.arm.log" 2>&1 \
          || { cat "$b/$p.arm.log"; fail "$p: the arm unit returning extrt_block_bytes does not compile"; }
        # the function's body: `mov r0, #N` (or movw / movt), or `ldr r0, .L` of a `.word N`; a call is not a constant
        rt=$(awk '
          /^ext_block_bytes:/ { on = 1; next }
          on && /^\t\.size/ { on = 0 }
          !on { next }
          /\tbl\t/ { call = 1 }
          $1 == "mov" || $1 == "movw" { v = $3; sub(/^#/, "", v); lo = v + 0; have = 1 }
          $1 == "movt" { v = $3; sub(/^#/, "", v); hi = v + 0 }
          $1 == ".word" { lo = $2 + 0; have = 1 }
          END { if (have && !call) printf "%d\n", lo + hi * 65536 }' "$b/$p.arm.s") ;;
    esac
    [ -n "$rt" ] || fail "$p ($t): no extrt_block_bytes value from the runtime ($b)"
    [ "$rt" = "$size" ] \
      || fail "$p ($t): the compiler's externals block is $size bytes (block $i of $b/$p.$t.h, counts {$counts}), the runtime's extrt_block_bytes $rt"
    echo "extlib: $p $t: externals block $i = $size B, the runtime's extrt_block_bytes {$counts} = $rt B"
  done
done
ok "the compiler's externals block is the runtime's extrt_block_bytes of its counts, native, wasm32 and thumbv7em"

# 7. A native host renders p250_e_lrshiftbob (lrshift~, bob~) with pdlang_init on one allocation of pdlang_ctx_size()
# bytes and with pdlang_init_blocks on one aligned_alloc per block, each filled with 0xA5 first: the same samples bit for
# bit, nothing failed, and the output is not silent.
cat > "$b/host.c" <<'EOF'
/* host.c flat|placed <out.f32>: 750 blocks of 64 frames of the patch at 48 kHz, left then right per block */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "pdlang.h"
int pdlang_ext_failed(void);
int main(int argc, char **argv)
{
    void *blocks[64], *ctx;
    float l[64], r[64], *out[2] = {l, r};
    pdlang_block_info_t bi;
    int nb = pdlang_block_info(0, 0), i, k, loud = 0;
    FILE *f;
    if (argc != 3 || nb > 64) return 2;
    if (!strcmp(argv[1], "flat")) {
        size_t n = ((size_t)pdlang_ctx_size() + 15) / 16 * 16;
        ctx = aligned_alloc(16, n);
        memset(ctx, 0xA5, n);
        pdlang_init(ctx, 48000.0);
    } else {
        for (i = 0; i < nb; i++) {
            pdlang_block_info(i, &bi);
            blocks[i] = aligned_alloc(bi.align, bi.size);
            memset(blocks[i], 0xA5, bi.size);
            printf("block %d %s %u B\n", i, bi.name, bi.size);
        }
        pdlang_init_blocks(blocks, 48000.0);
        ctx = blocks[0];
    }
    if (pdlang_ext_failed()) { printf("pdlang_ext_failed() %d\n", pdlang_ext_failed()); return 1; }
    f = fopen(argv[2], "wb");
    if (!f) return 1;
    for (k = 0; k < 750; k++) {
        pdlang_process(ctx, out, 64);
        for (i = 0; i < 64; i++) loud |= l[i] != 0 || r[i] != 0;
        fwrite(l, sizeof l, 1, f);
        fwrite(r, sizeof r, 1, f);
    }
    fclose(f);
    return loud ? 0 : 3;
}
EOF
p=p250_e_lrshiftbob
"${CC:-cc}" -O1 -I "$root/include" -o "$b/host_$p" "$b/host.c" "$b/$p.native.o" "$lib/native/libpdlang_ext.a" -lm > "$b/host.cc.log" 2>&1 \
  || { cat "$b/host.cc.log"; fail "the flat / placed host of $p does not link"; }
for v in flat placed; do
  "$b/host_$p" "$v" "$b/$p.$v.f32" > "$b/host_$v.log" 2>&1 \
    || { cat "$b/host_$v.log"; fail "$p rendered with pdlang_init$([ $v = placed ] && echo _blocks) failed or was silent ($b/host_$v.log)"; }
done
grep '^block' "$b/host_placed.log" | sed 's/^/extlib: '"$p"' placed: /'
cmp -s "$b/$p.flat.f32" "$b/$p.placed.f32" \
  || fail "$p renders differently with pdlang_init (flat) and pdlang_init_blocks (a block per allocation): $b/$p.flat.f32 $b/$p.placed.f32"
echo "extlib: $p: flat and placed renders equal, $(wc -c < "$b/$p.flat.f32") B each"
ok "$p renders bit for bit the same with pdlang_init (one allocation) and pdlang_init_blocks (an aligned_alloc per block)"

echo "extlib: $nchecks passed, 0 failed"
