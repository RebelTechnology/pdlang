#!/bin/sh
# render.sh <mode> <patch.pd> <name-mode.out> [<patch.events>]: compile the patch with pdlang in <mode>,
# link it with host.o and render it. Writes <name-mode>.out (audio), .trace (prints) and .log (the
# compiler's stderr and exit code, read by the `refused` check). A refused compile is a result, not an
# error: it leaves empty audio and trace and exits 0, so the checks still run. A patch with host events
# (tests/events.h) is built with --host-receive-all, so its plain receives take them, and host.o sends
# them; a receive the build does not expose fails the render. RECEIVE_ALL non-empty (the patch's
# patches/<family>/<patch>.receive-all marker, rules.mk) builds a patch without events with --host-receive-all too.
# EXT_PATH non-empty (the contents of the patch's patches/<family>/<patch>.ext-path marker, rules.mk: a descriptor
# folder relative to the repository root) builds it with --ext-path=<that folder>.
# A patch whose sound file the host loads (pdlang_host_load) is linked with the reference host's loader (below).
mode=$1 pd=$2 out=$3 events=$4
base=${out%.out}
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$(dirname "$out")"
recv=
if [ -n "$events" ] || [ -n "$RECEIVE_ALL" ]; then
  recv=--host-receive-all
fi
extpath=
if [ -n "$EXT_PATH" ]; then
  extpath="--ext-path=$root/$EXT_PATH"
fi
"$PDLANG_BIN" "$pd" -fcompat="$mode" ${recv:+"$recv"} ${extpath:+"$extpath"} -c -o "$base.o" 2> "$base.log"
rc=$?
echo "pdlang-rc $rc" >> "$base.log"
if [ "$rc" -ne 0 ]; then
  : > "$base.trace"
  : > "$out"
  exit 0
fi
# A patch that hosts a C external (an import `pdlang_ext_*`: Pd's `lrshift~`, ...) links the pd shim and, for each
# undefined `<class>_setup`, the external's own C from externals/src/<library>/, as harness/plibpd.py's
# `ext_link_objects` does: a class libpd.a defines is built with libpd.a's flags (-O3 -ffast-math), so both sides run
# one build of the same C; any other with -O2.
undef=$(nm -u "$base.o" | awk '{print $NF}')
ext=
if printf '%s\n' "$undef" | grep -q '^pdlang_ext_'; then
  "$CC" -std=c99 -O2 -I "$root/externals/include" -c "$root/externals/shim/pdshim.c" -o "$base.pdshim.o" || exit 1
  ext="$base.pdshim.o"
  for s in $(printf '%s\n' "$undef" | grep '_setup$' | grep -v '^pdlang_ext_'); do
    src=$(grep -lE "^[[:space:]]*([A-Za-z_]+[[:space:]]+)*void[[:space:]]+$s[[:space:]]*\([[:space:]]*void[[:space:]]*\)" \
      "$root"/externals/src/*/*.c | head -n 1)
    [ -n "$src" ] || { echo "render.sh: no C source under externals/src defines $s" >&2; exit 1; }
    if nm -g --defined-only "${LIBPD:-/opt/libpd}/lib/libpd.a" 2> /dev/null | grep -q " $s\$"; then
      flags="-O3 -ffast-math"
    else
      flags="-O2"
    fi
    "$CC" -w -DPD $flags -I "$root/externals/include" -c "$src" -o "$base.ext_$s.o" || exit 1
    ext="$ext $base.ext_$s.o"
  done
fi
# A patch with a load-time `soundfiler read` the object does not embed imports `pdlang_host_load`: link the reference
# host's (examples/host-c/pdlang_soundfile.c), as harness/plibpd.py's `host_load_objects` does. It reads
# `$PDLANG_FILE_DIR/<dir><name>`, so PDLANG_FILE_DIR is the patch's own folder: a relative name is found from there,
# as Pd finds it from the soundfiler's canvas.
if printf '%s\n' "$undef" | grep -qx 'pdlang_host_load'; then
  "$CC" -O2 -std=c99 -D_POSIX_C_SOURCE=200809L -I "$root/include" -c "$root/examples/host-c/pdlang_soundfile.c" \
    -o "$base.soundfile.o" || exit 1
  ext="$ext $base.soundfile.o"
fi
"$CC" "$base.o" $ext host.o -lm -o "$base.exe" || exit 1
PDLANG_FILE_DIR=$(cd "$(dirname "$pd")" && pwd) "./$base.exe" "$out" "$base.trace" "$SR" "$FRAMES" $events
