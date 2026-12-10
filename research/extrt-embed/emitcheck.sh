#!/bin/sh
# emitcheck.sh <pdlang>: does lib.sh `emit` (llc with the settings of pdlang's TargetMachine) reproduce pdlang's own
# object? For tests/patches/externals/p250_e_lrshiftbob.pd and pextlib_f_choice_heapfull.pd, per target (native with
# the host CPU, native -march=x86-64, wasm32, thumbv7em): `pdlang -c` against `pdlang -c -emit-llvm` emitted by
# `emit`, compared by disassembly (with relocations, but for wasm32) and byte for byte. The other scripts emit the
# linked module through llc, so this says how far llc stands in for the driver's own emission.
#
#   ci/container.sh run sh research/extrt-embed/emitcheck.sh $SCRATCH_DIR/t_pdlang/release/pdlang
set -u
P=${1:?usage: emitcheck.sh <pdlang>}
. research/extrt-embed/lib.sh
W=$EE/emitcheck
rm -rf "$W"
mkdir -p "$W"
for pd in tests/patches/externals/p250_e_lrshiftbob.pd tests/patches/externals/pextlib_f_choice_heapfull.pd; do
  b=$(basename "$pd" .pd)
  for k in native native-x86-64 wasm32 arm; do
    case $k in
    native) f= et=native NATIVE_CPU=native ;;
    native-x86-64) f=-march=x86-64 et=native NATIVE_CPU=x86-64 ;;
    wasm32) f=--target=wasm32 et=wasm32 ;;
    arm) f=--target=thumbv7em-none-eabihf et=arm ;;
    esac
    # shellcheck disable=SC2086
    "$P" "$pd" --ext-path=externals/descriptors $f -c -o "$W/$b.$k.ref.o" || echo "$b $k: pdlang -c failed"
    # shellcheck disable=SC2086
    "$P" "$pd" --ext-path=externals/descriptors $f -c -emit-llvm -o "$W/$b.$k.bc" || echo "$b $k: pdlang -emit-llvm failed"
    emit "$et" "$W/$b.$k.bc" "$W/$b.$k.llc.o" || echo "$b $k: llc failed"
    r=-r
    [ "$k" = wasm32 ] && r=
    "$LLVM/llvm-objdump" -d $r "$W/$b.$k.ref.o" | tail -n +3 > "$W/$b.$k.ref.dis"
    "$LLVM/llvm-objdump" -d $r "$W/$b.$k.llc.o" | tail -n +3 > "$W/$b.$k.llc.dis"
    if cmp -s "$W/$b.$k.ref.dis" "$W/$b.$k.llc.dis"; then dis=same; else dis="differs ($(diff "$W/$b.$k.ref.dis" "$W/$b.$k.llc.dis" | grep -c '^[<>]') lines)"; fi
    if cmp -s "$W/$b.$k.ref.o" "$W/$b.$k.llc.o"; then by=same; else by=differ; fi
    echo "$b $k: disassembly $dis, bytes $by"
  done
done
