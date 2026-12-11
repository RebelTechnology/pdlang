#!/bin/sh
# comdat.sh <pdlang>: the runtime's bitcode in a COMDAT group named by its ABI version, linked into the module of each
# of two patches (tests/patches/externals/p250_e_lrshiftbob.pd as a_, p259g_two_boxes.pd as b_, --symbol-prefix), on
# native (ELF x86-64), arm (ELF thumbv7em) and wasm32:
#   1. the object's groups (`readelf -g`; wasm32: the group names in the object's linking section, `strings`);
#   2. the two objects of version 1 and the classes' library (externals/build.sh's objects, the runtime's left out)
#      linked into one program with twostub.c: the link succeeds and the program defines `gensym` once (`nm`);
#   3. the a_ object of version 1 with the b_ object of version 2 (group `pdlang_extrt_2`): the link fails on a
#      duplicate `gensym`;
#   4. control: the two objects with the runtime in no group: the link fails on a duplicate `gensym` as in 3.
# Each with the one group for the whole runtime (`group`: extrt_group --comdat pdlang_extrt_<N>, native and arm also
# --sections) and with a group per definition (`each`: --comdat-each pdlang_extrt_<N>), the form that keeps
# --gc-sections working (arm.sh). Mach-O links are not tested (the image has no Mach-O linker or SDK); the last step
# emits the grouped runtime for x86_64-apple-macosx, which LLVM refuses.
#
#   ci/container.sh run sh research/extrt-embed/comdat.sh $SCRATCH_DIR/t_pdlang/release/pdlang
#
# Work files in $EE/comdat.
set -u
P=${1:?usage: comdat.sh <pdlang>}
. research/extrt-embed/lib.sh
W=$EE/comdat
rm -rf "$W"
mkdir -p "$W"
A=$ARM_GNU/bin/arm-none-eabi
AF="-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16"
run() {
  echo "+ $*"
  "$@"
  echo "rc=$?"
}
group_tool || exit 2

for t in native arm wasm32; do
  d=$W/$t
  mkdir -p "$d"
  echo "=== $t"
  case $t in
  native) tf= cc=cc nm=nm sect=--sections ;;
  arm) tf=--target=thumbv7em-none-eabihf cc="$A-gcc $AF --specs=nosys.specs" nm=$A-nm sect=--sections ;;
  wasm32)
    tf=--target=wasm32 sect=
    cc="$WASI_SDK/bin/clang --target=wasm32-wasip1 --sysroot=$WASI_SDK/share/wasi-sysroot"
    nm=$LLVM/llvm-nm
    ;;
  esac
  run sh externals/build.sh "$t" "$d/lib" > "$d/build.log" 2>&1 || { cat "$d/build.log"; exit 2; }
  # shellcheck disable=SC2046
  ar=$(case $t in arm) echo "$A-ar" ;; wasm32) echo "$WASI_SDK/bin/llvm-ar" ;; *) echo ar ;; esac)
  $ar rcs "$d/libclasses.a" $(ls "$d"/lib/obj/*.o | grep -v '/extrt\.o$')
  # shellcheck disable=SC2086
  run $cc -O2 -I include -c research/extrt-embed/twostub.c -o "$d/stub.o"
  rt_bc "$t" "$d/rt.bc" || exit 2
  llc=
  [ "$t" = wasm32 ] && llc="-wasm-enable-sjlj -wasm-use-legacy-eh=false"
  link=
  # wasm-ld stops after 20 errors unless told otherwise: every duplicate is listed, gensym's among them
  [ "$t" = wasm32 ] && link="-lsetjmp -Wl,--error-limit=0"
  for p in a:tests/patches/externals/p250_e_lrshiftbob.pd b:tests/patches/externals/p259g_two_boxes.pd; do
    # shellcheck disable=SC2086
    run "$P" -c -emit-llvm $tf --symbol-prefix="${p%%:*}_" "${p#*:}" -o "$d/${p%%:*}.bc"
  done
  # what the runtime adds to one patch object: a_ emitted alone, and with the runtime (the `each` form, below)
  # shellcheck disable=SC2086
  emit "$t" "$d/a.bc" "$d/a.alone.o" $llc
  if [ "$t" = wasm32 ]; then
    # the sjlj options are global to the LLVM of a process: they must not change a patch's own code
    emit "$t" "$d/a.bc" "$d/a.alone.nosjlj.o"
    cmp "$d/a.alone.o" "$d/a.alone.nosjlj.o" && echo "wasm32: the patch object alone is the same with and without $llc"
  fi
  for form in group each none; do
    echo "== $t $form"
    for n in 1 2; do
      # shellcheck disable=SC2086
      case $form in
      group) "$EE/extrt_group" "$d/rt.bc" "$d/rt.$form.$n.bc" $sect --comdat "pdlang_extrt_$n" ;;
      each) "$EE/extrt_group" "$d/rt.bc" "$d/rt.$form.$n.bc" $sect --comdat-each "pdlang_extrt_$n" ;;
      none) "$EE/extrt_group" "$d/rt.bc" "$d/rt.$form.$n.bc" $sect ;;
      esac
    done
    # shellcheck disable=SC2086
    { embed "$t" "$d/a.bc" "$d/rt.$form.1.bc" "$d/a.$form.1.o" $llc && embed "$t" "$d/b.bc" "$d/rt.$form.1.bc" "$d/b.$form.1.o" $llc \
      && embed "$t" "$d/b.bc" "$d/rt.$form.2.bc" "$d/b.$form.2.o" $llc; } > "$d/embed.$form.log" 2>&1 \
      || { cat "$d/embed.$form.log"; exit 2; }
    if [ "$form" = each ]; then
      for o in "$d/a.alone.o" "$d/a.each.1.o"; do
        echo "size of $(basename "$o"): $(wc -c < "$o") B file, code $("$LLVM/llvm-size" -A "$o" | awk '$1 ~ /^(\.text|CODE)/ { b += $2 } END { print b }') B"
      done
    fi
    case $t in
    wasm32) echo "group names in a.$form.1.o: $(strings "$d/a.$form.1.o" | grep -c '^pdlang_extrt_1'), e.g. $(strings "$d/a.$form.1.o" | grep -m1 '^pdlang_extrt_1')" ;;
    *)
      echo "groups in a.$form.1.o: $(readelf -g "$d/a.$form.1.o" | grep -c '^COMDAT group')"
      readelf -g "$d/a.$form.1.o" | grep '^COMDAT group' | head -n 2
      readelf -g "$d/a.$form.1.o" | grep -m1 -A4 'pdlang_extrt_1.gensym\]\|\[pdlang_extrt_1\]' | head -n 5
      ;;
    esac
    for pair in same:1 differ:2; do
      v=${pair#*:}
      # shellcheck disable=SC2086
      $cc "$d/stub.o" "$d/a.$form.1.o" "$d/b.$form.$v.o" "$d/libclasses.a" $link -lm -o "$d/prog.$form.$v" > "$d/link.$form.$v.log" 2>&1
      rc=$?
      echo "link $t $form a(1)+b($v): exit $rc; gensym defined $(if [ $rc = 0 ]; then $nm "$d/prog.$form.$v" | grep -c ' [TtDd] gensym$'; else echo '-'; fi) time(s)"
      if [ $rc != 0 ]; then
        echo "duplicate definitions: $(grep -c -i 'multiple definition of\|duplicate symbol:' "$d/link.$form.$v.log"), gensym's:"
        grep -m1 -i "multiple definition of .gensym'\|duplicate symbol: gensym$" "$d/link.$form.$v.log"
      fi
      if [ "$t" = native ] && [ $rc = 0 ]; then
        "$d/prog.$form.$v"
        echo "run: exit $? (a_pdlang_ext_failed(ctx) + b_pdlang_ext_failed(ctx))"
      fi
    done
  done
done

echo "=== Mach-O: the native runtime's bitcode in its group, emitted for x86_64-apple-macosx"
"$LLVM/llc" -mtriple=x86_64-apple-macosx -filetype=obj "$W/native/rt.group.1.bc" -o "$W/macho.o" 2>&1 | grep -m1 'LLVM ERROR'
echo "llc for Mach-O: $([ -s "$W/macho.o" ] && echo 'an object' || echo 'no object')"
