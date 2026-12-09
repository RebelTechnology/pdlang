#!/bin/sh
# extlib.sh <libdir>: the checks of the C externals library (externals/build.sh) that judge no row, run by
# `make -C tests extlib` on the three libraries rules.mk builds for the `-extlib*` rows:
# <libdir>/{native,wasm32,arm}/libpdlang_ext.a, each with its classes.txt and obj/pdshim.o.
#
# 1. The classes `externals/build.sh classes` prints are the descriptors of externals/descriptors/.
# 2. Each library built the shim and every one of those classes (an `ok` line each in its classes.txt, no `fail`).
# 3. The shim's own formatter (pdshim.c under -DPDSHIM_NO_STDIO, the arm build's) equals the host's vsnprintf, and
#    pdlang_ext_set_heap past the pool posts once and is counted (externals/test_pdshim_fmt.c, compiled with $CC).
#    Three starts in one process give one output, a class setup's table kept in the setup pool and a constructor's heap
#    of 160,000 B (externals/test_pdshim_keep.c). Then pdlang_init's external calls for a bob~ box (externals/test_pdshim_init.c) on a native shim with the arm pools
#    (the -D flags of the arm case of externals/build.sh): no post, nothing failed; with the object pool at 128 bytes
#    (bob~ is 176): one post reaches the hook pdlang_ext_set_print set before init, pdlang_ext_failed() is 1, the box inert.
#    And on a native shim built with a header's pools (externals/build.sh --pools-from, the lines -emit-header writes for a
#    patch of one bob~): no post, nothing failed, a state S smaller than the arm pools'; a header without them is refused.
# 4. The arm library references none of the stdio, heap and syscall symbols below (`arm-none-eabi-nm -u`: the link's
#    --specs=nosys.specs hides an undefined syscall, so a link alone proves nothing), and the shim's state, the symbol
#    `S` of its obj/pdshim.o, is below 100000 bytes (an OWL2 pedal has 144 KiB of patch RAM for the whole patch).
# 5. The built-in classes fit the pools of the arm shim (externals/ext_pool_check.sh), and the check's --self-test
#    (a pool one below its use, a class of size 900) fails naming the pool.
#
# The rows' own audio (native, wasm32 under wasmtime, the thumbv7em link and its header) is judged by the
# `-extlib`, `-extlib-wasm32` and `-extlib-thumbv7em` rows of cases/externals.mk.
# Work files go to <libdir>/check/ (made afresh). Environment: CC (default cc), ARM_GNU_BIN (the directory of
# arm-none-eabi-nm, default /opt/arm-gnu/bin, as rules.mk). Exit 0 when every check holds, 1 naming the first that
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
  [ "$n" = "$want" ] || fail "$t: externals/build.sh built $n of $want (the shim and every class; $f)"
  ok "$t: the library holds the shim and the $((want - 1)) classes"
done

"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_pdshim_fmt" "$ext/test_pdshim_fmt.c" -lm > "$w/test_pdshim_fmt.cc.log" 2>&1 \
  || { cat "$w/test_pdshim_fmt.cc.log"; fail "externals/test_pdshim_fmt.c does not compile"; }
"$w/test_pdshim_fmt" > "$w/test_pdshim_fmt.log" 2>&1 \
  || { tail -n 45 "$w/test_pdshim_fmt.log"; fail "the shim's formatter differs from vsnprintf, or set_heap past the pool is not posted and counted ($w/test_pdshim_fmt.log)"; }
tail -n 2 "$w/test_pdshim_fmt.log"
ok "the shim's formatter (-DPDSHIM_NO_STDIO) equals vsnprintf, set_heap past the pool is posted and counted"
"${CC:-cc}" -O1 -I "$ext/include" -DPDSHIM_KEEP_BYTES=33792 -DMAX_KEEP=4 -o "$w/test_pdshim_keep" "$ext/test_pdshim_keep.c" -lm \
  > "$w/test_pdshim_keep.cc.log" 2>&1 || { cat "$w/test_pdshim_keep.cc.log"; fail "externals/test_pdshim_keep.c does not compile"; }
"$w/test_pdshim_keep" > "$w/test_pdshim_keep.log" 2>&1 \
  || { grep -v '^ok' "$w/test_pdshim_keep.log"; fail "a setup's table is not kept across starts, or a 160,000-byte heap fails ($w/test_pdshim_keep.log)"; }
tail -n 1 "$w/test_pdshim_keep.log"
ok "three starts in one process give one output: a setup's cached table is kept, a setup's repeated allocation gets its block again, a 160,000-byte heap holds"

# the arm library's pool flags (the `shimflags=` lines of the arm case of externals/build.sh), built natively
armflags=$(sed -n '/^arm)/,/;;/p' "$ext/build.sh" | grep '^ *shimflags=' | grep -o -- '-D[A-Za-z_]*\(=[0-9]*\)\{0,1\}' | tr '\n' ' ')
case "$armflags" in *-DPDSHIM_OBJ_BYTES=*) ;; *) fail "no -DPDSHIM_OBJ_BYTES in the arm case of externals/build.sh ($armflags)" ;; esac
smallflags=$(echo "$armflags" | sed 's/-DPDSHIM_OBJ_BYTES=[0-9]*/-DPDSHIM_OBJ_BYTES=128/')
"${CC:-cc}" -O1 -I "$ext/include" -w -c "$ext/src/pd/bob~.c" -o "$w/init_bob.o" > "$w/test_pdshim_init.cc.log" 2>&1 \
  || { cat "$w/test_pdshim_init.cc.log"; fail "externals/src/pd/bob~.c does not compile"; }
for v in fits small; do
  if [ "$v" = fits ]; then f=$armflags; else f=$smallflags; fi
  # shellcheck disable=SC2086
  { "${CC:-cc}" -std=c99 -O1 -I "$ext/include" $f -c "$ext/shim/pdshim.c" -o "$w/init_shim_$v.o" \
    && "${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_pdshim_init_$v" "$ext/test_pdshim_init.c" "$w/init_shim_$v.o" "$w/init_bob.o" -lm; } \
    >> "$w/test_pdshim_init.cc.log" 2>&1 || { cat "$w/test_pdshim_init.cc.log"; fail "externals/test_pdshim_init.c ($v: $f) does not build"; }
  "$w/test_pdshim_init_$v" "$v" > "$w/test_pdshim_init_$v.log" 2>&1 \
    || { cat "$w/test_pdshim_init_$v.log"; fail "a shim failure during pdlang_init is not posted to the host's hook and counted ($v: $f; $w/test_pdshim_init_$v.log)"; }
  grep -E '^(small pools: the post|test_pdshim_init)' "$w/test_pdshim_init_$v.log"
done
ok "pdlang_init with the arm pools posts nothing and fails nothing; with a 128-byte object pool bob~'s failure reaches the host's print hook and pdlang_ext_failed()"

# A shim with one patch's own pools: the PDLANG_EXT_POOL_ lines `pdlang -emit-header` writes for a patch of one bob~ (the
# driver test the_header_of_a_patch_with_externals_gives_the_shims_pools pins them), through externals/build.sh
# --pools-from: pdlang_init posts nothing and fails nothing, and the shim's state is smaller than with the arm pools.
{
  echo "/* the pools of a patch of one bob~ */"
  for p in PDSHIM_HEAP_BYTES=16 PDSHIM_OBJ_BYTES=176 MAX_CLASSES=1 MAX_METHODS=6 MAX_INST=1 MAX_LETS=2 MAX_SIG=4 MAX_CLOCKS=1; do
    echo "#define PDLANG_EXT_POOL_${p%%=*} ${p#*=}"
  done
} > "$w/bob_pools.h"
sh "$ext/build.sh" native "$w/poolshim" --shim-only --pools-from "$w/bob_pools.h" > "$w/poolshim.log" 2>&1 \
  || { cat "$w/poolshim.log"; fail "externals/build.sh native --shim-only --pools-from $w/bob_pools.h failed"; }
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_pdshim_init_pools" "$ext/test_pdshim_init.c" "$w/poolshim/obj/pdshim.o" "$w/init_bob.o" -lm \
  >> "$w/test_pdshim_init.cc.log" 2>&1 || { cat "$w/test_pdshim_init.cc.log"; fail "externals/test_pdshim_init.c with the header's pools does not build"; }
"$w/test_pdshim_init_pools" fits > "$w/test_pdshim_init_pools.log" 2>&1 \
  || { cat "$w/test_pdshim_init_pools.log"; fail "pdlang_init with a header's pools (--pools-from $w/bob_pools.h) posted or failed ($w/test_pdshim_init_pools.log)"; }
grep -E '^test_pdshim_init' "$w/test_pdshim_init_pools.log"
s_pools=$(nm -S "$w/poolshim/obj/pdshim.o" | awk '$4 == "S" {print $2}')
s_arm=$(nm -S "$w/init_shim_fits.o" | awk '$4 == "S" {print $2}')
[ -n "$s_pools" ] && [ -n "$s_arm" ] && [ "$(printf '%d' "0x$s_pools")" -lt "$(printf '%d' "0x$s_arm")" ] \
  || fail "the shim built --pools-from $w/bob_pools.h has a state S of 0x$s_pools bytes, not below the arm pools' 0x$s_arm"
printf '%s\n' '#define PDLANG_EXT_POOLS_NONE 1' > "$w/no_pools.h"
sh "$ext/build.sh" native "$w/poolshim_none" --shim-only --pools-from "$w/no_pools.h" > "$w/poolshim_none.log" 2>&1
rc=$?
[ "$rc" = 2 ] && grep -q 'no PDLANG_EXT_POOL_ line' "$w/poolshim_none.log" \
  || { cat "$w/poolshim_none.log"; fail "externals/build.sh --pools-from a header without pools gave exit $rc, not 2 naming the missing lines"; }
ok "a shim with a header's pools (--pools-from, one bob~): pdlang_init posts nothing and fails nothing, S $(printf '%d' "0x$s_pools") B (arm pools $(printf '%d' "0x$s_arm") B natively); a header without pools is refused"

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
s_hex=$("$nm" -S "$lib/arm/obj/pdshim.o" | awk '$4 == "S" {print $2}')
[ -n "$s_hex" ] || fail "no symbol S in the arm shim object $lib/arm/obj/pdshim.o"
s_size=$(printf '%d' "0x$s_hex")
[ "$s_size" -lt 100000 ] || fail "the arm shim's state S is $s_size bytes, not below 100000"
ok "arm pdshim.o: S (the shim's state) = $s_size bytes (limit 99999; the OWL2 pedal's PATCHRAM is 147456 bytes for everything)"

# the pool check writes its host program under SCRATCH_DIR: this run's own work dir
SCRATCH_DIR=$w/pool sh "$ext/ext_pool_check.sh" > "$w/ext_pool_check.log" 2>&1
rc=$?
cat "$w/ext_pool_check.log"
[ "$rc" = 0 ] || fail "a lowered class outgrows a pool of the arm library (externals/ext_pool_check.sh exit $rc; the FAIL line above names the pool)"
ok "the built-in classes fit the pools of the arm shim (externals/ext_pool_check.sh)"
SCRATCH_DIR=$w/pool sh "$ext/ext_pool_check.sh" --self-test > "$w/ext_pool_selftest.log" 2>&1
rc=$?
tail -n 1 "$w/ext_pool_selftest.log"
[ "$rc" = 0 ] || { cat "$w/ext_pool_selftest.log"; fail "the self-test of externals/ext_pool_check.sh failed"; }
ok "externals/ext_pool_check.sh --self-test"

echo "extlib: $nchecks passed, 0 failed"
