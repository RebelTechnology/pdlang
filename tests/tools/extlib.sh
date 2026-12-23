#!/bin/sh
# extlib.sh <libdir> <rtdir>: the checks of the C externals library and runtime (externals/build.sh) that judge no row,
# run by `make -C tests extlib` on the three class libraries rules.mk builds for the `-extlib*` rows,
# <libdir>/{native,wasm32,arm}/libpdlang_ext.a, each with its classes.txt, and the three runtimes alone
# (build.sh --extrt-only), <rtdir>/{native,wasm32,arm}/libpdlang_extrt.a, each with its classes.txt and obj/extrt.o.
#
# 1. The classes `externals/build.sh classes` prints are the descriptors of externals/descriptors/.
# 2. Each library built every one of those classes (an `ok` line each in its classes.txt, no `fail`) and the FFT, Pd's
#    FFT entry points over Ooura's (`ok shared pd/fft.c`), and holds no
#    runtime: no extrt.o member (`ar t`), no definition of gensym or pdlang_extrt_abi_*. Each runtime alone built
#    (`ok extrt`).
# 3. The runtime's own formatter (extrt.c under -DEXTRT_NO_STDIO, the arm build's) equals the host's vsnprintf, and
#    a heap given to the start below the counts' heap_bytes posts once and is counted (externals/test_extrt_fmt.c,
#    compiled with $CC). Three starts in one process give one output, a class setup's table kept in the setup pool and a
#    constructor's heap of 160,000 B (externals/test_extrt_keep.c). The instances share the ctx's one heap, a smaller
#    size is served in place, a method call dropped on a full heap is undone, pdlang_extrt_heap_stats' five fields count
#    a refused allocation, and a block of the getbytes that writes malloc's header takes libc's realloc and free
#    (externals/test_extrt_heap.c). A method call or a perform the heap dropped and could not undo (a struct past the
#    record's 256 bytes, perform's none) leaves its instance inert with one post (externals/test_extrt_inert.c). A box's float and symbol creation atoms reach its constructor in order, each symbol
#    interned in the block's table (externals/test_extrt_atoms.c, pdlang_ext_new_atoms). A method call's float and
#    symbol atoms (pdlang_ext_call_fs) reach Pd's own pique (externals/src/pd/pique.c) on two registered tables, which
#    prints Pd's two lines for `64 pkre pkim 10`, posts Pd's error for a missing table, and gets the empty symbol for
#    a name past a full table, with the table's post (externals/test_extrt_callsym.c). A table the patch writes at run
#    time (pdlang_ext_table_live) gives a lookup its cells of that moment (externals/test_extrt_tablelive.c). A method call whose hook gets
#    each message's selector (pdlang_ext_call_a) hands it float2bits' messages, `mantissa` 23 floats and the rest, and a
#    float call nested in that hook keeps its own (externals/test_extrt_callsel.c). The native runtime's qrsqrt
#    and qsqrt, which keep no table, give the bits of Pd's src/d_math.c (externals/test_extrt_qrsqrt.c). Pd's FFT entry points
#    (externals/src/pd/fft.c) over a ctx's FFT tables (pdlang_ext_fft_points) give the hashes Pd's own
#    src/d_fft_fftsg.c gives, each entry at each power of two from 64 to 16384 points, smallest first and largest first,
#    and in two ctxs of different tables in turn; a transform past a ctx's tables leaves its input and posts once
#    (externals/test_extrt_fft.c). Then pdlang_init's external calls for a bob~ box (externals/test_extrt_init.c)
#    on the native runtime (<rtdir>/native/obj/extrt.o), started on a block of the host's (pdlang_ext_start_block) for bob~'s counts: no post,
#    nothing failed; for its counts with the object pool at 128 bytes (bob~ is 176): one post reaches the hook set for
#    the ctx before init, the block's failures (pdlang_extrt_failed, which the object's pdlang_ext_failed(ctx) returns)
#    are 1, the box inert. A block of exactly extrt_block_bytes(counts) runs bob~ and nothing past it is written; a block
#    16 bytes smaller is refused with one post naming the block's size and the size needed, its failures 1, and nothing
#    written to it past its first word (zeroed, so no later call takes it for a started block).
#    The same calls, which begin with pdlang_extrt_abi_4 as pdlang_init's do, fail to link with a runtime of another ABI
#    version (built -DEXTRT_ABI=3), the linker naming pdlang_extrt_abi_4. `externals/build.sh --pools-from`, an option
#    the library no longer has, is a usage error (exit 2) naming the patch's externals block.
# 4. The arm library and the arm runtime reference none of the stdio, heap and syscall symbols below (`arm-none-eabi-nm
#    -u`: the link's --specs=nosys.specs hides an undefined syscall, so a link alone proves nothing), and the runtime
#    object holds no per-patch state: the `.bss` sections of <rtdir>/arm/obj/extrt.o (`arm-none-eabi-size -A`, summed) are below 2048 bytes (the
#    setup pool, the builtin symbols, the hooks, the state before a start), and it defines no `extrt_state`.
# 5. The built-in classes fit the arm caps no descriptor bounds (externals/ext_pool_check.sh: the symbols, their
#    characters, the chain words of one instance), and the check's --self-test (a cap one below its use) fails naming it.
# 6. A compiled patch's `externals` block (its -emit-header's PDLANG_EXT_BLOCK) is the runtime's extrt_block_bytes of the
#    header's PDLANG_EXT_COUNTS on native, wasm32 and thumbv7em, for p250_e_lrshiftbob and p259g_two_boxes, and the
#    heap the host gives (PDLANG_HEAP_SIZE: p259g_two_boxes's two `choice`, 0 for p250_e_lrshiftbob; no block of the
#    block table) is the counts' heap_bytes, the sum of each box's heap_ctor (a `const`) plus heap_msg rounded to 16.
# 7. p250_e_lrshiftbob and p259g_two_boxes render bit for bit the same on one allocation (pdlang_init) and on placed
#    blocks with the heap placed apart (pdlang_init_blocks), whose pdlang_heap_stats size is the heap given; a heap 16
#    bytes below pdlang_heap_size() posts the heap's size and the boxes' need once and pdlang_ext_failed(ctx) is 1.
#    And a constructor the heap cannot hold once the start's check passed (p368a_tone compiled with a fiddle~ descriptor
#    of too small a heap, `--ext-path`) posts `pdlang: fiddle~ heap full (<n> bytes requested), call abandoned` once,
#    alone, and counts in pdlang_ext_failed(ctx) and pdlang_heap_stats, natively and on wasm32 under wasmtime.
# 8. Ctxs of several patches with externals in one process (externals/test_extrt_two.c): p250_e_lrshiftbob under
#    --symbol-prefix=a_, p259g_two_boxes under b_ and p250_e_lrshiftbob unprefixed twice, rendered block by block in
#    turn, each equal bit for bit to its patch rendered alone; between their pdlang_init a runtime state of the host's
#    whose object pool is below bob~'s counts its failure and posts it to its own hook, and every ctx's
#    pdlang_ext_failed(ctx) is 0 with no post to its hook. The objects carry the runtime pdlang links into each (a
#    COMDAT group per definition) and the program links libpdlang_ext.a, classes only, and no runtime library: it
#    defines gensym once, from the objects. The same program renders two ctxs of p250_e_lrshiftbob and one of
#    p259g_two_boxes (b_), each started on the main thread, on three threads at once, each equal bit for bit to its
#    patch alone; and fills the print-hook table: the 17th ctx's pdlang_ext_set_print returns 0, and a ctx without an
#    entry posts to the process hook.
# 9. With the b_ object carrying a runtime of the next ABI version (made by research/extrt-embed/extrt_group.c,
#    llvm-link and llc) the link of 8 fails on a duplicate gensym.
#
# The rows' own audio (native, wasm32 under wasmtime, the thumbv7em link and its header) is judged by the
# `-extlib`, `-extlib-wasm32` and `-extlib-thumbv7em` rows of cases/externals.mk.
# Work files go to <libdir>/check/ (made afresh). Environment: CC (default cc), ARM_GNU_BIN (the directory of
# arm-none-eabi-nm and arm-none-eabi-size, default /opt/arm-gnu/bin, as rules.mk), WASI_SDK and WASMTIME (as rules.mk), PDLANG (the compiler of 6
# and 7, default the gates' debug build: $CARGO_TARGET_DIR, else $SCRATCH_DIR/pdlang_cargo_target, then debug/pdlang). Exit 0 when every check holds, 1 naming the first that
# does not, 2 on a usage error.
set -u

[ $# -eq 2 ] || { echo "usage: sh tests/tools/extlib.sh <libdir> <rtdir>" >&2; exit 2; }
lib=$(cd "$1" && pwd) || exit 2
rtd=$(cd "$2" && pwd) || exit 2
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
ext=$root/externals
nm=${ARM_GNU_BIN:-/opt/arm-gnu/bin}/arm-none-eabi-nm
size=${ARM_GNU_BIN:-/opt/arm-gnu/bin}/arm-none-eabi-size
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

want=$(echo "$classes" | wc -w)
for t in native wasm32 arm; do
  a=$lib/$t/libpdlang_ext.a
  f=$lib/$t/classes.txt
  [ -f "$a" ] && [ -f "$f" ] || fail "$t: no $a and classes.txt"
  ! grep '^fail' "$f" || fail "$t: externals/build.sh left a class out ($f)"
  n=$(grep -v '^ok shared ' "$f" | grep -c '^ok ')
  [ "$n" = "$want" ] || fail "$t: externals/build.sh built $n of $want classes ($f)"
  grep -qx 'ok shared pd/fft.c' "$f" || fail "$t: externals/build.sh did not build the FFT, pd/fft.c, into the library ($f)"
  case $t in arm) tnm=$nm ;; wasm32) tnm=${WASI_SDK:-/opt/wasi-sdk}/bin/llvm-nm ;; *) tnm=nm ;; esac
  ar t "$a" > "$w/members_$t.txt" || fail "ar t $a failed"
  ! grep -qx 'extrt\.o' "$w/members_$t.txt" || fail "$t: $a has the runtime's extrt.o as a member"
  "$tnm" -g --defined-only "$a" > "$w/defined_$t.txt" 2> /dev/null || fail "$tnm --defined-only $a failed"
  ! awk '{print $NF}' "$w/defined_$t.txt" | grep -qx 'gensym\|pdlang_extrt_abi_[0-9]*' \
    || fail "$t: $a defines the runtime's gensym or pdlang_extrt_abi_*"
  r=$rtd/$t
  [ -f "$r/libpdlang_extrt.a" ] && [ -f "$r/obj/extrt.o" ] && grep -qx 'ok extrt' "$r/classes.txt" \
    || fail "$t: no runtime alone built ($r/libpdlang_extrt.a, $r/obj/extrt.o, $r/classes.txt)"
  ok "$t: the library holds the $want classes and the FFT ($(tr '\n' ' ' < "$w/members_$t.txt")) and no runtime; the runtime alone built"
done

"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_fmt" "$ext/test_extrt_fmt.c" -lm > "$w/test_extrt_fmt.cc.log" 2>&1 \
  || { cat "$w/test_extrt_fmt.cc.log"; fail "externals/test_extrt_fmt.c does not compile"; }
"$w/test_extrt_fmt" > "$w/test_extrt_fmt.log" 2>&1 \
  || { tail -n 45 "$w/test_extrt_fmt.log"; fail "the runtime's formatter differs from vsnprintf, or a heap below the boxes' need is not posted and counted ($w/test_extrt_fmt.log)"; }
tail -n 2 "$w/test_extrt_fmt.log"
ok "the runtime's formatter (-DEXTRT_NO_STDIO) equals vsnprintf, a heap given to the start below the boxes' need is posted and counted"
"${CC:-cc}" -O1 -I "$ext/include" -DEXTRT_KEEP_BYTES=33792 -DMAX_KEEP=4 -o "$w/test_extrt_keep" "$ext/test_extrt_keep.c" -lm \
  > "$w/test_extrt_keep.cc.log" 2>&1 || { cat "$w/test_extrt_keep.cc.log"; fail "externals/test_extrt_keep.c does not compile"; }
"$w/test_extrt_keep" > "$w/test_extrt_keep.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_keep.log"; fail "a setup's table is not kept across starts, or a 160,000-byte heap fails ($w/test_extrt_keep.log)"; }
tail -n 1 "$w/test_extrt_keep.log"
ok "three starts in one process give one output: a setup's cached table is kept, a setup's repeated allocation gets its block again, a 160,000-byte heap holds"
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_heap" "$ext/test_extrt_heap.c" -lm \
  > "$w/test_extrt_heap.cc.log" 2>&1 || { cat "$w/test_extrt_heap.cc.log"; fail "externals/test_extrt_heap.c does not compile"; }
"$w/test_extrt_heap" > "$w/test_extrt_heap.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_heap.log"; fail "the instances do not share the one heap, a shrink is not in place, a dropped call is not undone, the heap stats are wrong or a header getbytes block is refused ($w/test_extrt_heap.log)"; }
tail -n 1 "$w/test_extrt_heap.log"
ok "the instances share the ctx's one heap; a shrink is served in place; a dropped method call keeps the struct and the blocks it had; pdlang_extrt_heap_stats counts a refused allocation; a header getbytes block takes realloc and free"
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_inert" "$ext/test_extrt_inert.c" -lm \
  > "$w/test_extrt_inert.cc.log" 2>&1 || { cat "$w/test_extrt_inert.cc.log"; fail "externals/test_extrt_inert.c does not compile"; }
"$w/test_extrt_inert" > "$w/test_extrt_inert.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_inert.log"; fail "a call the heap dropped and could not undo does not leave its instance inert with one post ($w/test_extrt_inert.log)"; }
tail -n 1 "$w/test_extrt_inert.log"
ok "a method call or a perform the heap dropped and could not undo leaves the instance inert: one post saying so, later calls and performs run nothing, its outputs zero, a failure of the block each"
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_atoms" "$ext/test_extrt_atoms.c" -lm \
  > "$w/test_extrt_atoms.cc.log" 2>&1 || { cat "$w/test_extrt_atoms.cc.log"; fail "externals/test_extrt_atoms.c does not compile"; }
"$w/test_extrt_atoms" > "$w/test_extrt_atoms.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_atoms.log"; fail "a box's float and symbol creation atoms do not reach its constructor as given, or a symbol is not interned in the block's table ($w/test_extrt_atoms.log)"; }
tail -n 1 "$w/test_extrt_atoms.log"
"${CC:-cc}" -O1 -I "$ext/include" -w -c "$ext/src/pd/pique.c" -o "$w/callsym_pique.o" > "$w/test_extrt_callsym.cc.log" 2>&1 \
  && "${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_callsym" "$ext/test_extrt_callsym.c" "$w/callsym_pique.o" -lm \
    >> "$w/test_extrt_callsym.cc.log" 2>&1 \
  || { cat "$w/test_extrt_callsym.cc.log"; fail "externals/test_extrt_callsym.c or externals/src/pd/pique.c does not compile"; }
"$w/test_extrt_callsym" > "$w/test_extrt_callsym.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_callsym.log"; fail "a method call's symbol atoms do not reach pique as Pd's, or a name past a full table is not the empty symbol with one post ($w/test_extrt_callsym.log)"; }
tail -n 1 "$w/test_extrt_callsym.log"
ok "pdlang_ext_call_fs hands pique 64 pkre pkim 10 with its names interned: Pd's two PK lines, Pd's post for a missing table, the float-only call unchanged, a name past a full table &s_ with one post (externals/test_extrt_callsym.c)"
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_tablelive" "$ext/test_extrt_tablelive.c" -lm \
  > "$w/test_extrt_tablelive.cc.log" 2>&1 || { cat "$w/test_extrt_tablelive.cc.log"; fail "externals/test_extrt_tablelive.c does not compile"; }
"$w/test_extrt_tablelive" > "$w/test_extrt_tablelive.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_tablelive.log"; fail "a class's lookup of a table the patch writes does not read its cells of that moment ($w/test_extrt_tablelive.log)"; }
tail -n 1 "$w/test_extrt_tablelive.log"
ok "a table registered by pdlang_ext_table_live reads the cells as they stand at each lookup, per block, in the pool bytes of a saved one (externals/test_extrt_tablelive.c)"
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_callsel" "$ext/test_extrt_callsel.c" -lm \
  > "$w/test_extrt_callsel.cc.log" 2>&1 || { cat "$w/test_extrt_callsel.cc.log"; fail "externals/test_extrt_callsel.c does not compile"; }
"$w/test_extrt_callsel" > "$w/test_extrt_callsel.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_callsel.log"; fail "pdlang_ext_call_a's hook does not get float2bits' selectors and floats, or a float call nested in it loses its own hook ($w/test_extrt_callsel.log)"; }
tail -n 1 "$w/test_extrt_callsel.log"
ok "pdlang_ext_call_a hands its atom hook float2bits' four messages, each selector and its floats; a float call nested in the hook keeps its own hook; a symbol atom's name, a pointer dropped with one post (externals/test_extrt_callsel.c)"
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_shape" "$ext/test_extrt_shape.c" -lm \
  > "$w/test_extrt_shape.cc.log" 2>&1 || { cat "$w/test_extrt_shape.cc.log"; fail "externals/test_extrt_shape.c does not compile"; }
"$w/test_extrt_shape" > "$w/test_extrt_shape.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_shape.log"; fail "a message the outlet hook drops is not posted once per instance by pdlang_ext_shape_drop ($w/test_extrt_shape.log)"; }
tail -n 1 "$w/test_extrt_shape.log"
ok "pdlang_ext_shape_drop posts a message the outlet hook drops once per instance, the flag shared with the runtime's drop of a non-float message (externals/test_extrt_shape.c)"
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_qrsqrt" "$ext/test_extrt_qrsqrt.c" "$rtd/native/obj/extrt.o" -lm \
  > "$w/test_extrt_qrsqrt.cc.log" 2>&1 \
  || { cat "$w/test_extrt_qrsqrt.cc.log"; fail "externals/test_extrt_qrsqrt.c does not build with $rtd/native/obj/extrt.o"; }
"$w/test_extrt_qrsqrt" > "$w/test_extrt_qrsqrt.log" 2>&1 \
  || { grep -v '^ok' "$w/test_extrt_qrsqrt.log"; fail "the runtime's qrsqrt or qsqrt does not give the bits of Pd's src/d_math.c ($w/test_extrt_qrsqrt.log)"; }
tail -n 1 "$w/test_extrt_qrsqrt.log"
ok "the runtime's qrsqrt and qsqrt, with no table, give the bits of Pd's src/d_math.c on 82,950 inputs (externals/test_extrt_qrsqrt.c)"

"${CC:-cc}" -std=c99 -O1 -Wall -Werror -I "$ext/include" -c "$ext/src/pd/fft.c" -o "$w/fft.o" > "$w/test_extrt_fft.cc.log" 2>&1 \
  && "${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_fft" "$ext/test_extrt_fft.c" "$w/fft.o" -lm >> "$w/test_extrt_fft.cc.log" 2>&1 \
  || { cat "$w/test_extrt_fft.cc.log"; fail "externals/test_extrt_fft.c or externals/src/pd/fft.c does not compile"; }
"$w/test_extrt_fft" > "$w/test_extrt_fft.log" 2>&1 \
  || { grep -v '^post' "$w/test_extrt_fft.log"; fail "Pd's FFT entry points over a ctx's FFT tables do not give Pd's bits, or a transform past the tables is not skipped with one post ($w/test_extrt_fft.log)"; }
tail -n 1 "$w/test_extrt_fft.log"
ok "Pd's FFT entry points over each ctx's FFT tables give Pd's bits, 64 to 16384 points, in any order and beside another ctx (externals/test_extrt_fft.c)"
ok "pdlang_ext_new_atoms hands a constructor its float and symbol atoms in order, interned in the block's table; a full table gives &s_ with one post"

# pdlang_init's calls for a bob~ box on the native runtime (its obj/extrt.o), each start on a block of the host's
"${CC:-cc}" -O1 -I "$ext/include" -w -c "$ext/src/pd/bob~.c" -o "$w/init_bob.o" > "$w/test_extrt_init.cc.log" 2>&1 \
  || { cat "$w/test_extrt_init.cc.log"; fail "externals/src/pd/bob~.c does not compile"; }
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_init" "$ext/test_extrt_init.c" "$rtd/native/obj/extrt.o" "$w/init_bob.o" -lm \
  >> "$w/test_extrt_init.cc.log" 2>&1 || { cat "$w/test_extrt_init.cc.log"; fail "externals/test_extrt_init.c does not build with $rtd/native/obj/extrt.o"; }
for v in fits small; do
  "$w/test_extrt_init" "$v" > "$w/test_extrt_init_$v.log" 2>&1 \
    || { cat "$w/test_extrt_init_$v.log"; fail "a runtime failure during pdlang_init is not posted to the host's hook and counted ($v; $w/test_extrt_init_$v.log)"; }
  grep -E '^(small pools: the post|test_extrt_init)' "$w/test_extrt_init_$v.log"
done
ok "pdlang_init on a block for bob~'s counts posts nothing and fails nothing; with a 128-byte object pool bob~'s failure reaches the ctx's print hook and the block's failures"

# The block itself (bob~'s counts): one of extrt_block_bytes(counts) runs bob~ with nothing posted and nothing written past
# it; one 16 bytes smaller is refused with one post naming both sizes, counted, nothing written.
for v in block short; do
  "$w/test_extrt_init" "$v" > "$w/test_extrt_init_$v.log" 2>&1 \
    || { cat "$w/test_extrt_init_$v.log"; fail "the runtime on a host's block ($v) does not run bob~, or a block too small is not refused by name and counted ($w/test_extrt_init_$v.log)"; }
  grep -E "^(bob~'s counts|block:|short: the post|test_extrt_init)" "$w/test_extrt_init_$v.log"
done
ok "pdlang_init's calls on a host's block of extrt_block_bytes(counts) post nothing and fail nothing; on one 16 bytes smaller the block is refused with one post, counted, nothing written past its first word"

# A runtime of another ABI version: test_extrt_init.c calls pdlang_extrt_abi_4 first, as pdlang_init of a patch with
# externals does, so its link with a runtime built -DEXTRT_ABI=3 (which defines pdlang_extrt_abi_3 only) fails naming it.
"${CC:-cc}" -std=c99 -O1 -I "$ext/include" -DEXTRT_ABI=3 -c "$ext/extrt/extrt.c" -o "$w/init_extrt_abi3.o" \
  > "$w/test_extrt_abi3.cc.log" 2>&1 || { cat "$w/test_extrt_abi3.cc.log"; fail "externals/extrt/extrt.c -DEXTRT_ABI=3 does not compile"; }
"${CC:-cc}" -O1 -I "$ext/include" -o "$w/test_extrt_init_abi3" "$ext/test_extrt_init.c" "$w/init_extrt_abi3.o" "$w/init_bob.o" -lm \
  > "$w/test_extrt_abi3.ld.log" 2>&1
rc=$?
[ "$rc" != 0 ] && grep -q 'pdlang_extrt_abi_4' "$w/test_extrt_abi3.ld.log" \
  || { cat "$w/test_extrt_abi3.ld.log"; fail "linking a patch's calls with a runtime built -DEXTRT_ABI=3 gave exit $rc, not a failure naming pdlang_extrt_abi_4"; }
grep -m 1 'pdlang_extrt_abi_4' "$w/test_extrt_abi3.ld.log"
ok "a runtime of another ABI version (-DEXTRT_ABI=3) does not link with a patch's calls: the linker names pdlang_extrt_abi_4"

# The library has no per-patch pools: an old `--pools-from` is a usage error naming what replaced it.
printf '%s\n' '/* a header */' > "$w/old_pools.h"
sh "$ext/build.sh" native "$w/poolrt" --extrt-only --pools-from "$w/old_pools.h" > "$w/poolrt.log" 2>&1
rc=$?
[ "$rc" = 2 ] && grep -q '`externals` block' "$w/poolrt.log" \
  || { cat "$w/poolrt.log"; fail "externals/build.sh --pools-from gave exit $rc, not 2 naming the patch's externals block"; }
cat "$w/poolrt.log"
ok "externals/build.sh --pools-from is a usage error naming the patch's externals block"

# the arm class library and runtime as one link takes them
a="$lib/arm/libpdlang_ext.a $rtd/arm/libpdlang_extrt.a"
# shellcheck disable=SC2086
"$nm" -u $a > "$w/arm_nm_u.txt" || fail "$nm -u $a failed"
awk '$1 == "U" {print $2}' "$w/arm_nm_u.txt" | sort -u > "$w/arm_undef.txt"
# shellcheck disable=SC2086
"$nm" -g --defined-only $a | awk 'NF == 3 {print $3}' | sort -u > "$w/arm_defined.txt"
banned="vsnprintf snprintf printf puts putchar malloc free _write _read _close _lseek _sbrk fopen"
for s in $banned; do
  # shellcheck disable=SC2086
  ! grep -qx "$s" "$w/arm_undef.txt" \
    || fail "the arm library or runtime references $s (its objects: $("$nm" -A -u $a | grep -w "$s" | cut -d: -f2 | sort -u | tr '\n' ' '))"
done
ok "arm-none-eabi-nm -u of the arm library and runtime: $(wc -l < "$w/arm_undef.txt") undefined names, none of $banned"
echo "extlib: undefined in the arm library and runtime and defined by none of their objects: $(comm -23 "$w/arm_undef.txt" "$w/arm_defined.txt" | tr '\n' ' ')"
o=$rtd/arm/obj/extrt.o
! "$nm" "$o" | awk '{print $NF}' | grep -qx extrt_state || fail "the arm runtime object $o defines extrt_state, a static state"
"$size" -A "$o" > "$w/arm_size.txt" || fail "$size -A $o failed"
bss=$(awk '$1 ~ /^\.bss/ { n += $2 } END { print n + 0 }' "$w/arm_size.txt")
[ "$bss" -lt 2048 ] || { grep '^\.bss' "$w/arm_size.txt"; fail "the arm runtime object's .bss is $bss bytes, not below 2048"; }
echo "extlib: arm extrt.o: .bss $bss B ($(awk '$1 ~ /^\.bss/ { printf "%s%s %s", s, $1, $2; s = ", " }' "$w/arm_size.txt"))"
ok "arm extrt.o: .bss = $bss bytes (limit 2047: the setup pool, the builtin symbols, the hooks, the state before a start), no extrt_state"

# the pool check writes its host program under SCRATCH_DIR: this run's own work dir
SCRATCH_DIR=$w/pool sh "$ext/ext_pool_check.sh" > "$w/ext_pool_check.log" 2>&1
rc=$?
cat "$w/ext_pool_check.log"
[ "$rc" = 0 ] || fail "a lowered class outgrows an arm cap (externals/ext_pool_check.sh exit $rc; the FAIL line above names the pool)"
ok "the built-in classes fit the arm caps no descriptor bounds (externals/ext_pool_check.sh)"
SCRATCH_DIR=$w/pool sh "$ext/ext_pool_check.sh" --self-test > "$w/ext_pool_selftest.log" 2>&1
rc=$?
tail -n 1 "$w/ext_pool_selftest.log"
[ "$rc" = 0 ] || { cat "$w/ext_pool_selftest.log"; fail "the self-test of externals/ext_pool_check.sh failed"; }
ok "externals/ext_pool_check.sh --self-test"

# 6. The externals block of a compiled patch. For each patch below and each target, the size of the block the compiler
# gives the runtime's state (its -emit-header: block PDLANG_EXT_BLOCK's PDLANG_BLOCK_<i>_SIZE, for the counts
# PDLANG_EXT_COUNTS) equals the runtime's own extrt_block_bytes of those counts on that target: natively and on wasm32
# (under wasmtime) a program linked with the runtime's obj/extrt.o prints it; on thumbv7em, which the image does not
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
"${CC:-cc}" -O1 -o "$b/bytes_native" "$b/bytes.c" "$rtd/native/obj/extrt.o" -lm > "$b/bytes.cc.log" 2>&1 \
  || { cat "$b/bytes.cc.log"; fail "the native extrt_block_bytes program does not link with $rtd/native/obj/extrt.o"; }
# shellcheck disable=SC2086
$wasm_cc -O1 -o "$b/bytes_wasm32.wasm" "$b/bytes.c" "$rtd/wasm32/obj/extrt.o" -lsetjmp >> "$b/bytes.cc.log" 2>&1 \
  || { cat "$b/bytes.cc.log"; fail "the wasm32 extrt_block_bytes program does not link with $rtd/wasm32/obj/extrt.o"; }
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
    # the heap the host gives (the header's PDLANG_HEAP_SIZE, pdlang_heap_size()) is the counts' heap_bytes, the
    # boxes' minimum the start compares it with: for p259g_two_boxes two `choice` heaps, each its descriptor's
    # heap_ctor (a `const`) plus heap_msg rounded up to 16; p250_e_lrshiftbob's boxes have none, so it is 0. No block
    # of the block table holds the heap.
    hsize=$(sed -n 's/^#define PDLANG_HEAP_SIZE \([0-9][0-9]*\)$/\1/p' "$b/$p.$t.h")
    ! grep -q 'externals heap\|PDLANG_EXT_HEAP_BLOCKS' "$b/$p.$t.h" \
      || fail "$p ($t): the header names a heap block ($b/$p.$t.h)"
    hbytes=${counts%%,*}
    case $p in
      p259g_two_boxes)
        d=$ext/descriptors/choice.desc
        hctor=$(sed -n 's/^heap_ctor *const \([0-9][0-9]*\)$/\1/p' "$d")
        hmsg=$(sed -n 's/^heap_msg *\([0-9][0-9]*\)$/\1/p' "$d")
        [ -n "$hctor" ] && [ -n "$hmsg" ] || fail "$p ($t): no constant heap_ctor and heap_msg in $d"
        want=$(( (hctor + hmsg + 15) / 16 * 16 * 2 ))
        [ "$hsize" = "$want" ] && [ "$hbytes" = "$want" ] \
          || fail "$p ($t): PDLANG_HEAP_SIZE is ${hsize:-(none)} and heap_bytes $hbytes, two choice heaps of $hctor + $hmsg rounded to 16 are $want"
        echo "extlib: $p $t: PDLANG_HEAP_SIZE $hsize B = heap_bytes, two choice of heap_ctor $hctor + heap_msg $hmsg" ;;
      *)
        [ "$hsize" = 0 ] && [ "$hbytes" = 0 ] \
          || fail "$p ($t): PDLANG_HEAP_SIZE ${hsize:-(none)} or heap_bytes $hbytes for boxes with no heap ($b/$p.$t.h)" ;;
    esac
  done
done
ok "the compiler's externals block is the runtime's extrt_block_bytes of its counts, and PDLANG_HEAP_SIZE the counts' heap_bytes, the boxes' heaps, native, wasm32 and thumbv7em"

# 7. A native host renders p250_e_lrshiftbob (lrshift~, bob~) and p259g_two_boxes (two choice) with pdlang_init on one
# allocation of pdlang_ctx_size() bytes and with pdlang_init_blocks on one aligned_alloc per block and one more for the
# heap of pdlang_heap_size() bytes (NULL and 0 when it is 0), each filled with 0xA5 first: the same samples bit for bit,
# nothing failed, the output is not silent, and pdlang_heap_stats reports the heap given. Then p259g_two_boxes given a
# heap 16 bytes below pdlang_heap_size(): the start posts `pdlang: the externals heap is <n> bytes, the patch's boxes
# need at least <m>` to the ctx's print hook and pdlang_ext_failed(ctx) is 1.
cat > "$b/host.c" <<'EOF'
/* host.c flat|placed|small <out.f32>: 750 blocks of 64 frames of the patch at 48 kHz, left then right per block;
   small: placed with a heap 16 bytes below pdlang_heap_size(), the runtime's posts printed, nothing rendered */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "pdlang.h"
int pdlang_ext_failed(void *ctx);
int pdlang_ext_set_print(void *ctx, void (*print)(void *ud, int level, const char *line), void *ud);
/* a [print] of a control external's patch (the runtime's posts), dropped: the check compares audio */
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n)
{
    (void)ctx; (void)label; (void)ts_samples; (void)atoms; (void)n;
}
static void post(void *ud, int level, const char *line)
{
    (void)ud;
    printf("post %d: %s\n", level, line);
}
int main(int argc, char **argv)
{
    void *blocks[64], *ctx, *heap = 0;
    float l[64], r[64], *out[2] = {l, r};
    pdlang_block_info_t bi;
    pdlang_heap_stats_t hs;
    int nb = pdlang_block_info(0, 0), i, k, loud = 0, small;
    uint32_t hb = pdlang_heap_size();
    FILE *f;
    if (argc != 3 || nb > 64) return 2;
    small = !strcmp(argv[1], "small");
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
        if (small) {
            if (hb < 16) return 2;
            hb -= 16;
        }
        if (hb) {
            heap = aligned_alloc(16, hb);
            memset(heap, 0xA5, hb);
        }
        printf("heap %u B of pdlang_heap_size() %u B\n", hb, pdlang_heap_size());
        ctx = blocks[0];
        if (small) pdlang_ext_set_print(ctx, post, 0);
        pdlang_init_blocks(blocks, 48000.0, heap, hb);
        if (pdlang_heap_stats(ctx, &hs) != 1 && hb) { printf("pdlang_heap_stats returned no heap\n"); return 1; }
        printf("heap stats: size %u in_use %u peak %u failed %u dropped %u\n", hs.size, hs.in_use, hs.peak, hs.failed,
               hs.dropped);
        if (hs.size != hb) { printf("heap stats: size %u, the heap given %u\n", hs.size, hb); return 1; }
    }
    if (small) {
        printf("pdlang_ext_failed(ctx) %d\n", pdlang_ext_failed(ctx));
        return pdlang_ext_failed(ctx) == 1 ? 0 : 1;
    }
    if (pdlang_ext_failed(ctx)) { printf("pdlang_ext_failed(ctx) %d\n", pdlang_ext_failed(ctx)); return 1; }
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
for p in p250_e_lrshiftbob p259g_two_boxes; do
  "${CC:-cc}" -O1 -I "$root/include" -o "$b/host_$p" "$b/host.c" "$b/$p.native.o" "$lib/native/libpdlang_ext.a" -lm > "$b/host_$p.cc.log" 2>&1 \
    || { cat "$b/host_$p.cc.log"; fail "the flat / placed host of $p does not link"; }
  for v in flat placed; do
    "$b/host_$p" "$v" "$b/$p.$v.f32" > "$b/host_$p.$v.log" 2>&1 \
      || { cat "$b/host_$p.$v.log"; fail "$p rendered with pdlang_init$([ $v = placed ] && echo _blocks) failed or was silent ($b/host_$p.$v.log)"; }
  done
  grep '^block\|^heap' "$b/host_$p.placed.log" | sed 's/^/extlib: '"$p"' placed: /'
  cmp -s "$b/$p.flat.f32" "$b/$p.placed.f32" \
    || fail "$p renders differently with pdlang_init (flat) and pdlang_init_blocks (a block per allocation, the heap apart): $b/$p.flat.f32 $b/$p.placed.f32"
  echo "extlib: $p: flat and placed renders equal, $(wc -c < "$b/$p.flat.f32") B each"
  ok "$p renders bit for bit the same with pdlang_init (one allocation) and pdlang_init_blocks (an aligned_alloc per block and one for the heap)"
done
! grep -q 'externals heap' "$b/host_p259g_two_boxes.placed.log" \
  && grep -q '^heap 32800 B of pdlang_heap_size() 32800 B$' "$b/host_p259g_two_boxes.placed.log" \
  || fail "p259g_two_boxes placed: a heap block, or not one heap of its two choice's 32,800 B ($b/host_p259g_two_boxes.placed.log)"
p=p259g_two_boxes
"$b/host_$p" small "$b/$p.small.f32" > "$b/host_$p.small.log" 2>&1 \
  || { cat "$b/host_$p.small.log"; fail "$p given a heap 16 bytes below pdlang_heap_size() does not count 1 failure ($b/host_$p.small.log)"; }
[ "$(grep -c '^post 1: pdlang: the externals heap is 32784 bytes, the patch'"'"'s boxes need at least 32800$' "$b/host_$p.small.log")" = 1 ] \
  || { cat "$b/host_$p.small.log"; fail "$p given a heap 16 bytes below pdlang_heap_size(): not one post of the heap's size ($b/host_$p.small.log)"; }
grep '^heap\|^post\|^pdlang_ext_failed' "$b/host_$p.small.log" | sed 's/^/extlib: '"$p"' small: /'
ok "$p given a heap 16 bytes below pdlang_heap_size() posts the heap's size and the boxes' need once and pdlang_ext_failed(ctx) is 1"

# 7b. A constructor the patch's heap cannot hold, the start's check passed: p368a_tone (one fiddle~ 1024) compiled with
# a copy of fiddle~'s descriptor whose heap rules give 16 bytes (`--ext-path`, replacing the built-in one) has a heap
# of 16 bytes and its FFT tables, which pdlang_init takes in full; the constructor's first block does not fit, so the
# start posts `pdlang: fiddle~ heap full (<n> bytes requested), call abandoned` once and nothing else,
# pdlang_ext_failed(ctx) is 1 and pdlang_heap_stats counts the refused allocation, and the patch then renders. Natively
# and on wasm32 under wasmtime, each linked with its target's library.
c=$w/ctorheap
mkdir -p "$c/desc"
sed -e 's/^heap_ctor .*/heap_ctor          const 16/' -e '/^heap_args /d' -e '/^heap_shape /d' \
  "$ext/descriptors/fiddle~.desc" > "$c/desc/fiddle~.desc"
cat > "$c/ctor.c" <<'EOF'
/* ctor.c: the patch on placed blocks with a heap of pdlang_heap_size() bytes, the runtime's posts printed, then 16
   blocks of 64 frames rendered */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "pdlang.h"
int pdlang_ext_failed(void *ctx);
int pdlang_ext_set_print(void *ctx, void (*print)(void *ud, int level, const char *line), void *ud);
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n)
{
    (void)ctx; (void)label; (void)ts_samples; (void)atoms; (void)n;
}
static void post(void *ud, int level, const char *line)
{
    (void)ud;
    printf("post %d: %s\n", level, line);
}
int main(void)
{
    void *blocks[64], *ctx, *heap;
    float l[64], r[64], *out[2] = {l, r};
    pdlang_block_info_t bi;
    pdlang_heap_stats_t hs;
    int nb = pdlang_block_info(0, 0), i;
    uint32_t hb = pdlang_heap_size();
    if (nb > 64 || !hb) return 2;
    for (i = 0; i < nb; i++) {
        pdlang_block_info(i, &bi);
        blocks[i] = aligned_alloc(bi.align, bi.size);
        memset(blocks[i], 0, bi.size);
    }
    heap = aligned_alloc(16, hb);
    ctx = blocks[0];
    pdlang_ext_set_print(ctx, post, 0);
    pdlang_init_blocks(blocks, 48000.0, heap, hb);
    pdlang_heap_stats(ctx, &hs);
    printf("heap %u B, stats: size %u failed %u\n", hb, hs.size, hs.failed);
    printf("pdlang_ext_failed(ctx) %d\n", pdlang_ext_failed(ctx));
    for (i = 0; i < 16; i++) pdlang_process(ctx, out, 64);
    printf("rendered\n");
    return 0;
}
EOF
for t in native wasm32; do
  case $t in native) tf= ;; *) tf=--target=wasm32 ;; esac
  # shellcheck disable=SC2086
  "$PDLANG" "$root/tests/patches/extfft/p368a_tone.pd" $tf --ext-path="$c/desc" -emit-header="$c/ctor.$t.h" -c \
    -o "$c/ctor.$t.o" > "$c/ctor.$t.cc.log" 2>&1 \
    || { cat "$c/ctor.$t.cc.log"; fail "p368a_tone ($t) with a fiddle~ descriptor of 16 bytes of heap does not compile"; }
  if [ $t = native ]; then
    "${CC:-cc}" -O1 -I "$root/include" -I "$c" -o "$c/ctor_native" "$c/ctor.c" "$c/ctor.$t.o" "$lib/native/libpdlang_ext.a" -lm \
      > "$c/ctor.$t.ld.log" 2>&1 && "$c/ctor_native" > "$c/ctor.$t.log" 2>&1
  else
    # shellcheck disable=SC2086
    $wasm_cc -O1 -I "$root/include" -o "$c/ctor_wasm32.wasm" "$c/ctor.c" "$c/ctor.$t.o" "$lib/wasm32/libpdlang_ext.a" \
      -lsetjmp > "$c/ctor.$t.ld.log" 2>&1 && "$wasmtime" run "$c/ctor_wasm32.wasm" > "$c/ctor.$t.log" 2>&1
  fi || { cat "$c/ctor.$t.ld.log" "$c/ctor.$t.log" 2>/dev/null; fail "p368a_tone ($t) with a short constructor heap does not link or run ($c/ctor.$t.log)"; }
  [ "$(grep -c '^post ' "$c/ctor.$t.log")" = 1 ] \
    && grep -Eq '^post [0-9]: pdlang: fiddle~ heap full \([0-9]+ bytes requested\), call abandoned$' "$c/ctor.$t.log" \
    && grep -q '^pdlang_ext_failed(ctx) 1$' "$c/ctor.$t.log" && grep -Eq 'failed [1-9][0-9]*$' "$c/ctor.$t.log" \
    && grep -q '^rendered$' "$c/ctor.$t.log" \
    || { cat "$c/ctor.$t.log"; fail "p368a_tone ($t): a constructor the heap cannot hold does not post its heap-full line once, alone, counted in pdlang_ext_failed and pdlang_heap_stats ($c/ctor.$t.log)"; }
  grep '^post\|^heap\|^pdlang_ext_failed' "$c/ctor.$t.log" | sed 's/^/extlib: p368a_tone '"$t"' short constructor heap: /'
done
ok "a constructor the patch's heap cannot hold, the start's check passed, posts its heap-full line once and counts in pdlang_ext_failed and pdlang_heap_stats, native and wasm32"

# 8. Ctxs of several patches with externals in one process: p250_e_lrshiftbob as a_, p259g_two_boxes as b_ and
# p250_e_lrshiftbob unprefixed (two ctxs) linked into one program with the native library, each rendered alone (one
# process each), then all four in one process block by block in turn, with a refused runtime state of the host's among
# their starts (externals/test_extrt_two.c): each of the four renders equals its patch's alone render bit for bit.
# Each object carries the runtime (a COMDAT group per definition, pdlang_extrt_<N>.<name>, N extrt.c's EXTRT_ABI) and
# the library holds the classes alone (2), so the program links no runtime library and defines gensym once, from the
# objects (`--trace-symbol`).
t2=$w/two
mkdir -p "$t2/out"
abi=$(sed -n 's/^#define EXTRT_ABI \([0-9][0-9]*\)$/\1/p' "$ext/extrt/extrt.c")
[ -n "$abi" ] || fail "externals/extrt/extrt.c defines no EXTRT_ABI"
"$PDLANG" "$root/tests/patches/externals/p250_e_lrshiftbob.pd" --symbol-prefix=a_ -c -o "$t2/a.o" > "$t2/cc.log" 2>&1 \
  && "$PDLANG" "$root/tests/patches/externals/p259g_two_boxes.pd" --symbol-prefix=b_ -c -o "$t2/b.o" >> "$t2/cc.log" 2>&1 \
  || { cat "$t2/cc.log"; fail "p250_e_lrshiftbob (a_) or p259g_two_boxes (b_) does not compile under --symbol-prefix"; }
for o in "$t2/a.o" "$t2/b.o" "$b/p250_e_lrshiftbob.native.o"; do
  nm "$o" | grep -q ' T gensym$' \
    || fail "$o defines no gensym: $PDLANG links no externals runtime into a patch object (built without clang?)"
  readelf -g "$o" | grep -q "\[pdlang_extrt_$abi\.gensym\]" || fail "$o has no COMDAT group pdlang_extrt_$abi.gensym"
done
"${CC:-cc}" -O1 -pthread -I "$ext/include" -o "$t2/test_extrt_two" "$ext/test_extrt_two.c" "$t2/a.o" "$t2/b.o" "$b/p250_e_lrshiftbob.native.o" \
  "$lib/native/libpdlang_ext.a" -lm -Wl,--trace-symbol=gensym > "$t2/link.log" 2>&1 \
  || { cat "$t2/cc.log" "$t2/link.log"; fail "externals/test_extrt_two.c does not link the a_, b_ and unprefixed objects with $lib/native/libpdlang_ext.a"; }
n=$(nm "$t2/test_extrt_two" | grep -c ' T gensym$')
[ "$n" = 1 ] || fail "the program of three objects carrying the runtime defines gensym $n times, not once ($t2/test_extrt_two)"
grep -q '/a\.o: definition of gensym$' "$t2/link.log" && ! grep -q '\.a(.*): definition of gensym' "$t2/link.log" \
  || { cat "$t2/link.log"; fail "the program's gensym is not a_'s object's, or a library defines one ($t2/link.log)"; }
echo "extlib: $(readelf -g "$t2/a.o" | grep -c '^COMDAT group') COMDAT groups in a_'s object; the program's gensym defined once, $(grep -m1 'definition of gensym' "$t2/link.log" | sed 's|[^ ]*/||g')"
for x in a b p; do
  "$t2/test_extrt_two" alone "$x" "$t2/out" > "$t2/alone_$x.log" 2>&1 \
    || { cat "$t2/alone_$x.log"; fail "test_extrt_two alone $x: a ctx alone failed, posted, has an inert box or is silent ($t2/alone_$x.log)"; }
  mv "$t2/out/$x.f32" "$t2/out/$x.alone.f32"
done
"$t2/test_extrt_two" two "$t2/out" > "$t2/two.log" 2>&1 \
  || { cat "$t2/two.log"; fail "test_extrt_two two: a ctx among others failed, posted or went inert, or the refused state's failure was not its own ($t2/two.log)"; }
grep -E '^(the refused state|test_extrt_two)' "$t2/two.log" | sed 's/^/extlib: /'
for x in a b p p2; do
  y=$x
  [ "$x" = p2 ] && y=p
  cmp -s "$t2/out/$x.f32" "$t2/out/$y.alone.f32" \
    || fail "ctx $x rendered among the others differs from $y rendered alone: $t2/out/$x.f32 $t2/out/$y.alone.f32"
  echo "extlib: ctx $x among four equals $y alone, $(wc -c < "$t2/out/$x.f32" | tr -d ' ') B"
done
ok "four ctxs of three objects carrying the runtime (ABI $abi; a_, b_, unprefixed twice), linked with the classes alone and no runtime library, define gensym once and in one process render each as alone, bit for bit; a refused state's failure is its own"

# 8b. The same program's `threads`: two ctxs of p250_e_lrshiftbob (unprefixed) and one of p259g_two_boxes (b_), each
# started on the main thread, then rendered on three threads at once, 8 rounds each from a new pdlang_init: each round
# renders what the first did, and the first equals its patch's alone render bit for bit.
mkdir -p "$t2/thr"
"$t2/test_extrt_two" threads "$t2/thr" > "$t2/threads.log" 2>&1 \
  || { cat "$t2/threads.log"; fail "test_extrt_two threads: a ctx rendered on a thread of its own failed, posted, went inert or was silent ($t2/threads.log)"; }
grep '^test_extrt_two' "$t2/threads.log" | sed 's/^/extlib: /'
for x in p p2 b; do
  y=$x
  [ "$x" = p2 ] && y=p
  cmp -s "$t2/thr/$x.f32" "$t2/out/$y.alone.f32" \
    || fail "ctx $x rendered on a thread while two others ran differs from $y rendered alone: $t2/thr/$x.f32 $t2/out/$y.alone.f32"
  echo "extlib: ctx $x on its own thread equals $y alone, $(wc -c < "$t2/thr/$x.f32" | tr -d ' ') B"
done
ok "three ctxs (p250_e_lrshiftbob twice, p259g_two_boxes as b_) started on one thread and rendered on three threads at once each render as alone, bit for bit"

# 8c. The print-hook table (`hooks`): 16 ctxs take a hook, the 17th's pdlang_ext_set_print returns 0, a hook set to NULL
# frees its entry, and the posts of a ctx outside the table go to the process hook (pdlang_ext_hooks).
"$t2/test_extrt_two" hooks > "$t2/hooks.log" 2>&1 \
  || { cat "$t2/hooks.log"; fail "test_extrt_two hooks: the print-hook table does not hold 16 ctxs, refuse the 17th or send an unlisted ctx's posts to the process hook ($t2/hooks.log)"; }
grep -E '^(the 18th|test_extrt_two)' "$t2/hooks.log" | sed 's/^/extlib: /'
ok "the print-hook table holds 16 ctxs: the 17th pdlang_ext_set_print returns 0, and a ctx without an entry posts to the process hook"

# 9. The b_ object made with a runtime of ABI N+1 in its place (extrt.c built -DEXTRT_ABI=<N+1> by the image's clang,
# each definition grouped pdlang_extrt_<N+1>.<name> by research/extrt-embed/extrt_group.c, linked into
# p259g_two_boxes's -emit-llvm module and emitted by llc as pdlang's native TargetMachine does): 8's link fails on a
# duplicate gensym.
t3=$w/embed
mkdir -p "$t3"
llvm=${LLVM_SYS_231_PREFIX:-/opt/llvm}/bin
other=$((abi + 1))
cc -O1 $("$llvm/llvm-config" --cflags) -c "$root/research/extrt-embed/extrt_group.c" -o "$t3/extrt_group.o" > "$t3/tool.log" 2>&1 \
  && "$llvm/clang++" "$t3/extrt_group.o" -o "$t3/extrt_group" \
    $("$llvm/llvm-config" --ldflags --link-static --libs core bitreader bitwriter analysis) \
    $("$llvm/llvm-config" --link-static --system-libs) >> "$t3/tool.log" 2>&1 \
  || { cat "$t3/tool.log"; fail "research/extrt-embed/extrt_group.c does not build"; }
"$PDLANG" "$root/tests/patches/externals/p259g_two_boxes.pd" --symbol-prefix=b_ -c -emit-llvm -o "$t3/b.bc" > "$t3/other.log" 2>&1 \
  && "$llvm/clang" --target="$("$llvm/clang" -print-target-triple)" -O2 -fPIC -std=c99 -I "$ext/include" -DEXTRT_ABI="$other" \
    -emit-llvm -c "$ext/extrt/extrt.c" -o "$t3/rt.bc" >> "$t3/other.log" 2>&1 \
  && "$t3/extrt_group" "$t3/rt.bc" "$t3/rt.grouped.bc" --sections --comdat-each "pdlang_extrt_$other" >> "$t3/other.log" 2>&1 \
  && "$llvm/llvm-link" "$t3/b.bc" "$t3/rt.grouped.bc" -o "$t3/b_other.bc" >> "$t3/other.log" 2>&1 \
  && "$llvm/llc" -O3 -relocation-model=pic -filetype=obj "$t3/b_other.bc" -o "$t3/b_other.o" >> "$t3/other.log" 2>&1 \
  || { cat "$t3/other.log"; fail "the b_ object with a runtime of ABI $other could not be made ($t3/other.log)"; }
if "${CC:-cc}" -O1 -pthread -I "$ext/include" -o "$t3/test_extrt_mixed" "$ext/test_extrt_two.c" "$t2/a.o" "$t3/b_other.o" \
  "$b/p250_e_lrshiftbob.native.o" "$lib/native/libpdlang_ext.a" -lm > "$t3/mixed.log" 2>&1; then
  fail "objects carrying runtimes of ABI $abi and $other linked into one program ($t3/test_extrt_mixed)"
fi
grep -q "multiple definition of .gensym'" "$t3/mixed.log" \
  || { tail -n 5 "$t3/mixed.log"; fail "the link of runtimes of ABI $abi and $other failed, but not naming a duplicate gensym ($t3/mixed.log)"; }
echo "extlib: $(grep -m1 "multiple definition of .gensym'" "$t3/mixed.log" | sed 's|[^ ]*/||g')"
ok "objects carrying runtimes of ABI $abi and $other fail the link, a duplicate gensym among $(grep -c 'multiple definition of' "$t3/mixed.log") duplicate definitions"

echo "extlib: $nchecks passed, 0 failed"
