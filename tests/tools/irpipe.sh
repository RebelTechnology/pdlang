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
#   pdlang.ll  `pdlang -S -emit-llvm`: the pipeline's output, before code generation
# and prints one line per check, the script's exit 0 iff neither is DIFF:
#   ir: same|DIFF   pdlang.ll vs opt.ll below their ModuleID lines (ir.diff), each read as pdlang.n.ll / opt.n.ll:
#       each function's local value names renumbered in order of first appearance (harness/irdiff_mode.sh's
#       ll_names: LLVM names a pass's new values from a counter of the names the module had, so a run on the
#       parsed pre.ll numbers them differently), a block label's `; preds` comment one space after the label (its
#       padding follows the label's length), and the `"target-cpu"` / `"target-features"` attributes dropped from
#       the `attributes #N` lines (opt's `-mcpu` adds them to every function; pdlang's TargetMachine sets them
#       without writing them into the module)
#   asm: same|DIFF   pdlang.s vs opt.s, byte for byte, on the host; on wasm32 and thumbv7em `asm: differs off the
#       host` is no DIFF: llc's assembly of pdlang's own optimised module differs from pdlang's there too (llc's
#       defaults), so the in-process driver test (driver/irpipe_tests.rs) is those targets' check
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
# norm FILE: FILE below its ModuleID line, read as the header says (the ll_names awk of harness/irdiff_mode.sh).
norm () {
  tail -n +2 "$1" | awk '
    function ren(tok) {
      if (tok in types || tok in keep) return tok
      if (!(tok in map)) map[tok] = "%v" (++nv)
      return map[tok]
    }
    function rename(s,   out) {
      out = ""
      while (match(s, /%("[^"]*"|[-a-zA-Z$._0-9]+)/)) {
        out = out substr(s, 1, RSTART - 1) ren(substr(s, RSTART, RLENGTH))
        s = substr(s, RSTART + RLENGTH)
      }
      return out s
    }
    !body && /^%("[^"]*"|[-a-zA-Z$._0-9]+) = type / { types[$1] = 1; print; next }
    !body && /^define / {
      body = 1; nv = 0; split("", map); split("", keep); s = $0
      while (match(s, /%("[^"]*"|[-a-zA-Z$._0-9]+)/)) { keep[substr(s, RSTART, RLENGTH)] = 1; s = substr(s, RSTART + RLENGTH) }
      print; next
    }
    body && /^}/ { body = 0; print; next }
    body && match($0, /^("[^"]*"|[-a-zA-Z$._0-9]+):/) {
      rest = substr($0, RLENGTH + 1); sub(/^ +/, " ", rest)
      print substr(ren("%" substr($0, 1, RLENGTH - 1)), 2) ":" rename(rest); next
    }
    body { print rename($0); next }
    /^attributes #/ { gsub(/ "target-(cpu|features)"="[^"]*"/, ""); print; next }
    { print }
  '
}
rc=0
norm "$D/pdlang.ll" > "$D/pdlang.n.ll"
norm "$D/opt.ll" > "$D/opt.n.ll"
if diff "$D/pdlang.n.ll" "$D/opt.n.ll" > "$D/ir.diff"; then
  echo "ir: same"
else
  echo "ir: DIFF ($(wc -l < "$D/ir.diff" | tr -d ' ') diff lines, $D/ir.diff)"
  rc=1
fi
if cmp -s "$D/pdlang.s" "$D/opt.s"; then
  echo "asm: same"
  exit $rc
fi
diff "$D/pdlang.s" "$D/opt.s" > "$D/asm.diff"
k=$(wc -l < "$D/asm.diff" | tr -d ' ')
if [ "$target" != native ]; then
  # llc's defaults are not the TargetMachine pdlang creates: its assembly of pdlang's own optimised module differs
  # in the same places. The in-process check of this target is the driver test.
  echo "asm: differs off the host ($k diff lines, $D/asm.diff): llc's defaults, see docs/CLI.md"
  exit $rc
fi
echo "asm: DIFF ($k diff lines, $D/asm.diff)"
exit 1
