#!/bin/sh
# render.sh <mode> <patch.pd> <name-mode.out>: compile the patch with pdlang in <mode>, link it with
# host.o and render it. Writes <name-mode>.out (audio), .trace (prints) and .log (the compiler's
# stderr and exit code, read by the `refused` check). A refused compile is a result, not an error:
# it leaves empty audio and trace and exits 0, so the checks still run.
mode=$1 pd=$2 out=$3
base=${out%.out}
mkdir -p "$(dirname "$out")"
"$PDLANG_BIN" "$pd" -fcompat="$mode" -c -o "$base.o" 2> "$base.log"
rc=$?
echo "pdlang-rc $rc" >> "$base.log"
if [ "$rc" -ne 0 ]; then
  : > "$base.trace"
  : > "$out"
  exit 0
fi
"$CC" "$base.o" host.o -lm -o "$base.exe" || exit 1
"./$base.exe" "$out" "$base.trace" "$SR" "$FRAMES"
