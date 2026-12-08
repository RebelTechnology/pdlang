#!/bin/sh
# irpipe.sh: check that LLVM's own `opt` reproduces pdlang's mid-end on one patch (docs/CLI.md, "Reproducing
# the mid-end with opt"). Run it in the image (`ci/container.sh run sh tests/tools/irpipe.sh ...`), where
# /opt/llvm/bin holds the `opt` and `llc` of pdlang's LLVM.
#
#   sh tests/tools/irpipe.sh PDLANG OUTDIR PATCH.pd [pdlang flags...]
#
# The level is the flags' last `-O1` / `-O2` / `-O3` / `-Os` (default `-O2`; `-O0` runs no pipeline, nothing to
# check). Steps, every file in OUTDIR:
#   pipe.txt   `pdlang -O<n> -print-pipeline-passes`
#   pre.ll     `pdlang -S -emit-llvm -Xclang -disable-llvm-passes`: the module as the pipeline receives it
#   opt.ll     `opt <target options> -passes="$(cat pipe.txt)" pre.ll`
#   pdlang.s   `pdlang -S` (the pipeline, then the code generator)
#   opt.s      `llc <target options> opt.ll`
#   pdlang.ll  `pdlang -S -emit-llvm`
# and prints one line per check:
#   asm: same|DIFF   pdlang.s vs opt.s, byte for byte: the pass condition on the host (exit 0 iff same); on
#       wasm32 and thumbv7em `asm: differs off the host`, exit 0: llc's assembly of pdlang's own optimised module
#       differs from pdlang's there too (llc's defaults), so the in-process driver test (driver/irpipe_tests.rs)
#       is those targets' check
#   ir: same|differs (<k> diff lines)   pdlang.ll vs opt.ll below their ModuleID lines, for information: pdlang's
#       `-S -emit-llvm` prints the module after its code generator ran, whose own IR passes (loop strength
#       reduction, CodeGenPrepare) change it, so it differs wherever those passes did something.
# The target options are what pdlang's TargetMachine uses: native `-mcpu=<-march value, else native>` (llc also
# `-O3 -relocation-model=pic`), wasm32 `-mcpu=generic`, thumbv7em `-mcpu=<-mcpu value, else cortex-m4>` with
# that CPU's `-mattr` (llc `-O2 -relocation-model=static` for both); llc adds `-asm-verbose=false`, as pdlang
# writes assembly without comments. Exit 2 on a usage error or a failed step.
set -u
if [ $# -lt 3 ]; then
  echo "usage: sh tests/tools/irpipe.sh PDLANG OUTDIR PATCH.pd [pdlang flags...]" >&2
  exit 2
fi
P=$1; D=$2; A=$3; shift 3
LLVM_BIN=${LLVM_BIN:-/opt/llvm/bin}
level=-O2; target=native; march=native; mcpu=cortex-m4
for f in "$@"; do
  case $f in
    -O0|-O1|-O2|-O3|-Os) level=$f ;;
    --target=wasm32*) target=wasm ;;
    --target=thumbv7em*) target=arm ;;
    --target=*) target=native ;;
    -march=*) march=${f#-march=} ;;
    -mcpu=*) mcpu=${f#-mcpu=} ;;
  esac
done
if [ "$level" = -O0 ]; then
  echo "irpipe: -O0 runs no pipeline: nothing to reproduce" >&2
  exit 2
fi
case $target in
  native) topt="-mcpu=$march -relocation-model=pic"; tllc="-O3 -mcpu=$march -relocation-model=pic" ;;
  wasm) topt="-mcpu=generic"; tllc="-O2 -mcpu=generic -relocation-model=static" ;;
  arm)
    case $mcpu in
      cortex-m4) attr=+vfp4d16sp ;;
      cortex-m7) attr=+fp-armv8d16 ;;
      *) echo "irpipe: unknown thumbv7em CPU '$mcpu'" >&2; exit 2 ;;
    esac
    topt="-mcpu=$mcpu -mattr=$attr"; tllc="-O2 -mcpu=$mcpu -mattr=$attr -relocation-model=static" ;;
esac
mkdir -p "$D" || exit 2
step () {
  name=$1; shift
  "$@" 2>"$D/$name.err" || { echo "irpipe: step $name failed (exit $?): $D/$name.err" >&2; exit 2; }
}
step pipe sh -c '"$1" "$2" -print-pipeline-passes > "$3"' sh "$P" "$level" "$D/pipe.txt"
# The flags come after the level, so a later `-O` among them wins, as in every step below.
step pre "$P" "$level" -S -emit-llvm -Xclang -disable-llvm-passes "$@" "$A" -o "$D/pre.ll"
step s "$P" "$level" -S "$@" "$A" -o "$D/pdlang.s"
step ll "$P" "$level" -S -emit-llvm "$@" "$A" -o "$D/pdlang.ll"
# shellcheck disable=SC2086 # the target options are words
step opt "$LLVM_BIN/opt" $topt -passes="$(cat "$D/pipe.txt")" -S "$D/pre.ll" -o "$D/opt.ll"
# shellcheck disable=SC2086
step llc "$LLVM_BIN/llc" $tllc -asm-verbose=false "$D/opt.ll" -o "$D/opt.s"
tail -n +2 "$D/pdlang.ll" > "$D/pdlang.body.ll"
tail -n +2 "$D/opt.ll" > "$D/opt.body.ll"
diff "$D/pdlang.body.ll" "$D/opt.body.ll" > "$D/ir.diff"
k=$(wc -l < "$D/ir.diff" | tr -d ' ')
if [ "$k" -eq 0 ]; then echo "ir: same"; else echo "ir: differs ($k diff lines)"; fi
if cmp -s "$D/pdlang.s" "$D/opt.s"; then
  echo "asm: same"
  exit 0
fi
diff "$D/pdlang.s" "$D/opt.s" > "$D/asm.diff"
k=$(wc -l < "$D/asm.diff" | tr -d ' ')
if [ "$target" != native ]; then
  # llc's defaults are not the TargetMachine pdlang creates: its assembly of pdlang's own optimised module differs
  # in the same places. The in-process check of this target is the driver test.
  echo "asm: differs off the host ($k diff lines, $D/asm.diff): llc's defaults, see docs/CLI.md"
  exit 0
fi
echo "asm: DIFF ($k diff lines, $D/asm.diff)"
exit 1
