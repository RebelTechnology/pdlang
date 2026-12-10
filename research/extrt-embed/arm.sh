#!/bin/sh
# arm.sh <pdlang>: what of the externals runtime a thumbv7em link with --gc-sections keeps, today and with the runtime
# linked into the patch's module, for tests/patches/externals/p250_e_lrshiftbob.pd and p259g_two_boxes.pd, each
# linked with hoststub.c (a host calling pdlang_init, pdlang_process, pdlang_ext_failed) and the classes' C (gcc's,
# from externals/build.sh arm):
#   archive          today: the patch object, then externals/build.sh arm's libpdlang_ext.a (gcc, -ffunction-sections)
#   <c>-obj          the runtime compiled by clang to bitcode (lib.sh `rt_bc arm` with the flag set <c>), a section
#                    per function, emitted alone and linked as an object beside the patch object: the compiler's
#                    share of a difference, without the runtime in the module
#   <c>-embed-each   the runtime's bitcode linked into the patch's module, one object; each definition in a section
#                    and a COMDAT group of its own (extrt_group --sections --comdat-each pdlang_extrt_1)
#   o2-embed-group   one group `pdlang_extrt_1` for the whole runtime, a section per function (--sections --comdat)
#   o2-embed-nosect  one group, no section per function (--comdat): all of the runtime in the module's .text
# The clang flag sets <c>, after the arm flags of externals/build.sh (-Werror, -DEXTRT_NO_STDIO, the pools):
#   o2   -O2, build.sh's level (clang's default enums: Tag_ABI_enum_size int)
#   o2s  -O2 -fshort-enums -Wno-varargs: gcc's arm-none-eabi enums (Tag_ABI_enum_size small), as the classes and the
#        archive's runtime are built; -Wno-varargs because clang then refuses class_new's and class_addmethod's
#        va_start after a t_atomtype parameter under -Werror (shown first)
#   oss  -Os -fshort-enums -Wno-varargs
# For each link: `size`, and the runtime's code symbols kept (the t / T symbols of the linked image that the
# runtime's own object defines): count and bytes.
#
#   ci/container.sh run sh research/extrt-embed/arm.sh $SCRATCH_DIR/t_pdlang/release/pdlang
#
# Then the formatter: the trap instructions of each build (GCC writes one where it proves undefined behaviour, as for
# a va_arg of a promoted type), and externals/test_extrt_fmt.c built and run as tests/tools/extlib.sh runs it, with
# CC=clang (natively: the image has no Cortex-M emulator). Work files in $EE/arm.
set -u
P=${1:?usage: arm.sh <pdlang>}
. research/extrt-embed/lib.sh
A=$ARM_GNU/bin/arm-none-eabi
AF="-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16"
W=$EE/arm
rm -rf "$W"
mkdir -p "$W"
run() {
  echo "+ $*"
  "$@"
  echo "rc=$?"
}
# cflags <c>: the clang flags of the set <c>
cflags() {
  case $1 in
  o2) echo "" ;;
  o2s) echo "-fshort-enums -Wno-varargs" ;;
  oss) echo "-Os -fshort-enums -Wno-varargs" ;;
  esac
}
# code <object>: its code symbols and bytes
code() {
  "$A-nm" -S -t d --defined-only "$1" | awk 'NF == 4 && ($3 == "t" || $3 == "T") { n++; b += $2 } END { printf "%d functions, %d B\n", n, b }'
}
# kept <elf> <syms>: the runtime's code symbols in the image, count and bytes
kept() {
  "$A-nm" -S -t d "$1" | awk 'NF == 4 && ($3 == "t" || $3 == "T")' > "$1.syms"
  awk 'NR == FNR { s[$1] = 1; next } ($4 in s) { n++; b += $2 } END { printf "%d functions, %d B\n", n, b }' "$2" "$1.syms"
}

group_tool || exit 2
run sh externals/build.sh arm "$W/lib" > "$W/build.log" 2>&1 || { cat "$W/build.log"; exit 2; }
# the classes alone (the archive's members but the runtime's)
"$A-ar" rcs "$W/libclasses.a" $(ls "$W"/lib/obj/*.o | grep -v '/extrt\.o$')
"$A-nm" --defined-only "$W/lib/obj/extrt.o" | awk '$2 == "t" || $2 == "T" {print $3}' | sort -u > "$W/syms.gcc"
echo "runtime gcc: $(code "$W/lib/obj/extrt.o"), $("$A-readelf" -A "$W/lib/obj/extrt.o" | grep enum_size)"

echo "== clang -fshort-enums under build.sh's -Werror"
run rt_bc arm "$W/short-werror.bc" -fshort-enums

sets="o2 o2s oss"
for c in $sets; do
  # shellcheck disable=SC2046
  run rt_bc arm "$W/rt.$c.bc" $(cflags "$c") || exit 2
  run "$EE/extrt_group" "$W/rt.$c.bc" "$W/rt.$c.sect.bc" --sections
  run "$EE/extrt_group" "$W/rt.$c.bc" "$W/rt.$c.each.bc" --sections --comdat-each pdlang_extrt_1
  run emit arm "$W/rt.$c.sect.bc" "$W/rt_$c.o"
  "$A-nm" --defined-only "$W/rt_$c.o" | awk '$2 == "t" || $2 == "T" {print $3}' | sort -u > "$W/syms.$c"
  echo "runtime clang $c: $(code "$W/rt_$c.o"), $("$A-readelf" -A "$W/rt_$c.o" | grep enum_size)"
done
for o in "$W/lib/obj/extrt.o" "$W/rt_o2.o" "$W/rt_oss.o"; do
  echo "the five largest functions of $o:"
  "$A-nm" -S -t d --size-sort --defined-only "$o" | awk '$3 == "t" || $3 == "T" {print $4, $2 + 0}' | tail -n 5 | tr '\n' ' '
  echo
done
run "$EE/extrt_group" "$W/rt.o2.bc" "$W/rt.o2.group.bc" --sections --comdat pdlang_extrt_1
run "$EE/extrt_group" "$W/rt.o2.bc" "$W/rt.o2.nosect.bc" --comdat pdlang_extrt_1

for pd in tests/patches/externals/p250_e_lrshiftbob.pd tests/patches/externals/p259g_two_boxes.pd; do
  k=$(basename "$pd" .pd)
  d=$W/$k
  mkdir -p "$d"
  echo "== $k"
  run "$P" -c --target=thumbv7em-none-eabihf "$pd" -o "$d/p.o" -emit-header="$d/p.h"
  run "$P" -c -emit-llvm --target=thumbv7em-none-eabihf "$pd" -o "$d/p.bc"
  # shellcheck disable=SC2086
  run "$A-gcc" $AF -O2 -I include -DPATCH_H="\"$d/p.h\"" -c research/extrt-embed/hoststub.c -o "$d/host.o"
  links="archive"
  for c in $sets; do
    run embed arm "$d/p.bc" "$W/rt.$c.each.bc" "$d/$c-embed-each.o"
    links="$links $c-obj $c-embed-each"
  done
  for v in group nosect; do
    run embed arm "$d/p.bc" "$W/rt.o2.$v.bc" "$d/o2-embed-$v.o"
    links="$links o2-embed-$v"
  done
  for v in $links; do
    c=${v%%-*}
    case $v in
    archive) objs="$d/p.o $W/lib/libpdlang_ext.a" syms=$W/syms.gcc ;;
    *-obj) objs="$d/p.o $W/rt_$c.o $W/libclasses.a" syms=$W/syms.$c ;;
    *) objs="$d/$v.o $W/libclasses.a" syms=$W/syms.$c ;;
    esac
    # shellcheck disable=SC2086
    run "$A-gcc" $AF --specs=nosys.specs -Wl,--gc-sections -o "$d/$v.elf" "$d/host.o" $objs -lm > "$d/$v.link.log" 2>&1
    grep -E 'rc=|enum|error' "$d/$v.link.log"
    run "$A-size" "$d/$v.elf"
    echo "kept $k $v: $(kept "$d/$v.elf" "$syms")"
  done
done

echo "== the formatter"
for o in "$W/lib/obj/extrt.o" "$W/rt_o2.o" "$W/rt_o2s.o" "$W/rt_oss.o"; do
  echo "trap instructions (udf) in $o: $("$A-objdump" -d "$o" | grep -c -w udf)"
done
"$A-objdump" -d "$W/lib/obj/extrt.o" | grep -B8 -w udf
run "$LLVM/clang" -O1 -I externals/include -o "$W/test_extrt_fmt" externals/test_extrt_fmt.c -lm
"$W/test_extrt_fmt" > "$W/test_extrt_fmt.log" 2>&1
echo "test_extrt_fmt (clang, native): exit $?"
tail -n 2 "$W/test_extrt_fmt.log"
