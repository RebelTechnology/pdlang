#!/bin/sh
# render.sh <mode> <patch.pd> <name-mode.out> [<patch.events>]: compile the patch with pdlang in <mode>,
# link it with host.o and render it. Writes <name-mode>.out (audio), .trace (prints) and .log (the
# compiler's stderr and exit code, read by the `refused` check). A refused compile is a result, not an
# error: it leaves empty audio and trace and exits 0, so the checks still run. A patch with host events
# (tests/events.h) is built with --host-receive-all, so its plain receives take them, and host.o sends
# them; a receive the build does not expose fails the render. RECEIVE_ALL non-empty (the patch's
# patches/<patch>.receive-all marker, rules.mk) builds a patch without events with --host-receive-all too.
mode=$1 pd=$2 out=$3 events=$4
base=${out%.out}
mkdir -p "$(dirname "$out")"
if [ -n "$events" ] || [ -n "$RECEIVE_ALL" ]; then
  "$PDLANG_BIN" "$pd" -fcompat="$mode" --host-receive-all -c -o "$base.o" 2> "$base.log"
else
  "$PDLANG_BIN" "$pd" -fcompat="$mode" -c -o "$base.o" 2> "$base.log"
fi
rc=$?
echo "pdlang-rc $rc" >> "$base.log"
if [ "$rc" -ne 0 ]; then
  : > "$base.trace"
  : > "$out"
  exit 0
fi
"$CC" "$base.o" host.o -lm -o "$base.exe" || exit 1
"./$base.exe" "$out" "$base.trace" "$SR" "$FRAMES" $events
