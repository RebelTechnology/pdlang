#!/bin/sh
# render.sh <mode> <patch.pd> <name-mode.out> [<patch.events>]: compile the patch with pdlang in <mode>,
# link it with the suite's host and render it. Writes <name-mode>.out (audio), .trace (prints) and .log (the
# compiler's stderr and exit code, read by the `refused` check). A refused compile is a result, not an
# error: it leaves empty audio and trace and exits 0, so the checks still run. A patch with host events
# (tests/events.h) is built with --host-receive-all, so its plain receives take them, and the host sends
# them; a receive the build does not expose fails the render. RECEIVE_ALL non-empty (the patch's
# RECEIVE_ALL argument, rules.mk) builds a patch without events with --host-receive-all too.
# EXT_PATH non-empty (the patch's EXT_PATH argument, rules.mk: a descriptor folder relative to ROOT_DIR, default the
# repository root) builds it with --ext-path=<that folder>. HOST_SENDS non-empty (the -sends
# qualifier of the patch's hvcc golden) runs the host with --sends: each host send is a trace line too; so does
# HOST_MIDI non-empty (the patch's HOST_MIDI argument: its MIDI output objects' sends).
# A patch whose sound file the host loads (pdlang_host_load) is linked with the reference host's loader (below).
# FMATH_HOST non-empty is a map of the pdlang_* maths imports: the patch is built with -fmath=host and linked with it,
# the object of the libm map (rules.mk: examples/host-c/hostmath_libm.c) for a derived `<row>-fmathhost` row
# (tools/cases.py fmath_host_rows), the OWL map's archive (rules.mk OWL_HOSTMATH) for a `<row>-fmathowl` or
# `<row>-fsingleowl` row (inexact_rows).
# FPRECISION non-empty (a derived `<row>-fsingle` or `<row>-fsingleowl` row, tools/cases.py inexact_rows) builds it
# with -fprecision=<that value>.
# A compiled object's undefined symbols, one per line, go to <name-mode>.undef (the `nolibm` check reads them).
# IR_FACTS non-empty (rules.mk: a patch whose rows have the `fma` check) also writes the build's IR, below.
# HOST_GUI non-empty (the patch's HOST_GUI argument) builds it with -fhost-gui and links the host's -fhost-gui build,
# below.
# WERROR (the patch's or its family's WERROR argument, rules.mk: docs/CLI.md "Warnings" names, space-separated) builds
# it with -Werror=<name> for each. COMPILE_ONLY non-empty (its COMPILE_ONLY argument) stops after the compile and its
# .log, a compiled patch as a refused one: empty audio and trace, nothing linked or run (the `compiles` check).
# HOST_MULT non-empty (the patch's or its family's HOST_MULT argument, rules.mk) builds it with
# --host-block-multiple=<that value>. HOST_HEAP non-empty (the patch's HOST_HEAP argument) runs the host with
# --heap <that value>: the C externals heap the host gives, below.
#
# TARGET (rules.mk) is the build's target, with the same flags otherwise:
# - native (the default): linked with host.o by $CC and run.
# - wasm32: built with --target=wasm32, linked with host-wasm32.o by $WASM_CC (wasi-sdk's clang for wasm32-wasip1)
#   and run under $WASMTIME (the host's root preopened, the files named by absolute paths).
# - thumbv7em: built with --target=thumbv7em-none-eabihf and linked with host-thumbv7em.o by $ARM_CC
#   (arm-none-eabi-gcc for the Cortex-M4 with its FPU, newlib's nosys stubs), never run (a pedal run is done
#   by hand). The link's output and a `link-rc N` line follow the compiler's in .log (the `link` check reads
#   them); .out and .trace are left empty. A failed link is a result, as a refused compile. ARM_CPU=cortex-m7 (a
#   derived `<row>-thumbv7em-m7` row, rules.mk) builds it with -mcpu=cortex-m7 and links it with host-thumbv7em-m7.o
#   by $ARM_M7_CC (the Cortex-M7 with its double-precision FPU); the `decode` check reads the object, <name-mode>.o.
# The reference host's sound-file loader (below) is built by the target's compiler; a C external, native only, unless
# EXT_LIB names the target's C externals library.
# EXT_LIB non-empty (a derived `<row>-extlib*` row, tools/cases.py ext_lib_rows) is the target's libpdlang_ext.a
# (externals/build.sh, rules.mk), or for a patch with an ORACLE_C argument the library of those classes: classes only, no
# runtime library (the object carries the runtime). The object is linked with it in place of the classes built here, the native
# build for -march=x86-64 (a CPU with fused multiply-add would round the patch's own code otherwise than wasm32), the
# wasm32 link with -lsetjmp (the runtime's longjmp), the thumbv7em build with the OWL device flags (-fmath=host
# -fprecision=single) and -emit-header (<name-mode>.h), linked with -Wl,--gc-sections; a thumbv7em build also writes
# the header of the patch's native build, <name-mode>.native.h (the `header` check reads both).
# WASM_STACK non-empty (rules.mk: an `-extlib-wasm32` row's EXT_LIB_WASM32_STACK argument) links the wasm32 module
# with a stack of that many bytes (-Wl,-z,stack-size=), for a class whose frame wasm-ld's default 64 KiB stack does
# not hold.
# RENDER_TIMEOUT (rules.mk, default 300) is the wall-clock limit in seconds of each run of the compiled patch (the
# native exe and the wasm32 module, the --info run too): a run past it is killed (`timeout -k`: TERM, then KILL
# after a grace; the process itself, not only this shell), `render-timeout <limit>` follows the compiler's lines in
# .log, the audio and trace are left empty and the render exits 0, a result as a refused compile: every check of
# the row then fails naming the limit (checks/_dsp.py), and the other rows go on.
#
# tests/rules.mk sets the rest of its environment and runs it in the build folder: PDLANG_BIN (the compiler), the
# target's C compiler (CC, WASM_CC, ARM_CC or ARM_M7_CC) and nm (WASM_NM, ARM_NM), SR and FRAMES (a run's sample
# rate and length; not read for thumbv7em) and the target's host object (host.o, host-wasm32.o, host-thumbv7em.o,
# host-thumbv7em-m7.o or host-gui.o) in the current directory. A run by hand that lacks one of them stops before
# the compile, exit 2, naming each one missing.
mode=$1 pd=$2 out=$3 events=$4
if [ -z "$mode" ] || [ -z "$pd" ] || [ -z "$out" ]; then
  echo "usage: render.sh <mode> <patch.pd> <name-mode.out> [<patch.events>] (tests/rules.mk sets its environment)" >&2
  exit 2
fi
base=${out%.out}
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$(dirname "$out")"
target=${TARGET:-native}
case $target in
  native) tflag= tcc=$CC nm=nm host=host.o ;;
  wasm32) tflag=--target=wasm32 tcc=$WASM_CC nm=$WASM_NM host=host-wasm32.o ;;
  thumbv7em) tflag=--target=thumbv7em-none-eabihf tcc=$ARM_CC nm=$ARM_NM host=host-thumbv7em.o ;;
  *) echo "render.sh: TARGET must be native, wasm32 or thumbv7em, not '$target'" >&2; exit 2 ;;
esac
cpuflag=
case $ARM_CPU in
  '') ;;
  cortex-m7)
    if [ "$target" != thumbv7em ]; then
      echo "render.sh: ARM_CPU is a thumbv7em build's, not $target's" >&2
      exit 2
    fi
    cpuflag=-mcpu=$ARM_CPU tcc=$ARM_M7_CC host=host-thumbv7em-m7.o ;;
  *) echo "render.sh: ARM_CPU must be cortex-m7 or empty, not '$ARM_CPU'" >&2; exit 2 ;;
esac
recv=
if [ -n "$events" ] || [ -n "$RECEIVE_ALL" ]; then
  recv=--host-receive-all
fi
# HOST_SENDS non-empty (the -sends qualifier of the patch's hvcc golden, rules.mk): the host also traces each
# host send (host.c --sends).
sends=
if [ -n "$HOST_SENDS" ]; then
  sends=--sends
fi
# HOST_MIDI non-empty (the patch's HOST_MIDI argument, rules.mk): the host traces each host send too, a MIDI output
# object's message among them, as the MIDI oracle's golden traces Pd's (oracle/libpd_midi.c).
if [ -n "$HOST_MIDI" ]; then
  sends=--sends
fi
# HOST_BLOCK non-empty (a derived `<row>-hb<N>` row, tools/cases.py): the host calls the module in blocks of that many
# frames (host.c --block N) in place of 64.
if [ -n "$HOST_BLOCK" ]; then
  sends="$sends --block $HOST_BLOCK"
fi
# HOST_HEAP non-empty (the patch's HOST_HEAP argument, rules.mk): the host places the ctx's blocks and gives
# pdlang_init_blocks a C externals heap of that many bytes (host.c --heap B) in place of pdlang_init's.
if [ -n "$HOST_HEAP" ]; then
  sends="$sends --heap $HOST_HEAP"
fi
extpath=
if [ -n "$EXT_PATH" ]; then
  extpath="--ext-path=${ROOT_DIR:-$root}/$EXT_PATH"
fi
# PARAM_INFO non-empty (the -info qualifier of the patch's hvcc golden, rules.mk): two descriptor files for
# the `param-info` check, <name-mode>.devinfo (`pdlang dev param-info`, the front end's) and, from a compiled and run
# build (native or wasm32), <name-mode>.info (the module's pdlang_param_info, host.c --info).
info=
if [ -n "$PARAM_INFO" ] && [ "$target" != thumbv7em ]; then
  info=1
fi
fmath=
if [ -n "$FMATH_HOST" ]; then
  fmath=-fmath=host
fi
# FPRECISION non-empty (a derived `<row>-fsingle` or `<row>-fsingleowl` row, tools/cases.py inexact_rows: `single`)
# builds the patch with -fprecision=<that value>.
prec=
if [ -n "$FPRECISION" ]; then
  prec="-fprecision=$FPRECISION"
fi
# HOST_ATOMS non-empty (the patch's HOST_ATOMS argument, rules.mk: `float`) builds it with --host-atoms=<that value>.
atoms=
if [ -n "$HOST_ATOMS" ]; then
  atoms="--host-atoms=$HOST_ATOMS"
fi
# The host ABI's size arguments of the patch (rules.mk), each a flag in $hostabi (no value holds a space): HOST_PENDING
# non-empty builds it with --max-host-pending=<that value>; HOST_MAX_ATOMS non-empty with --max-host-atoms=<that
# value>; HOST_SEND non-empty (comma-separated names) with --host-send=<names>, and the host traces each host send
# (host.c --sends), as the libpd golden's render does.
hostabi=
if [ -n "$HOST_PENDING" ]; then
  hostabi="--max-host-pending=$HOST_PENDING"
fi
if [ -n "$HOST_MAX_ATOMS" ]; then
  hostabi="$hostabi --max-host-atoms=$HOST_MAX_ATOMS"
fi
if [ -n "$HOST_SEND" ]; then
  hostabi="$hostabi --host-send=$HOST_SEND"
  case " $sends " in
    *" --sends "*) ;;
    *) sends="--sends $sends" ;;
  esac
fi
# HOST_GUI non-empty (the patch's HOST_GUI argument, rules.mk) builds it with -fhost-gui and links host-gui.o (host.c
# with its -fhost-gui part, native only); GUI non-empty (the patch's .gui file) runs the host with --gui <that file>.
if [ -n "$HOST_GUI" ]; then
  if [ "$target" != native ]; then
    echo "render.sh: $pd: HOST_GUI is built for the native target only, not $target" >&2
    exit 1
  fi
  hostabi="$hostabi -fhost-gui"
  host=host-gui.o
  if [ -n "$GUI" ]; then
    sends="--gui $GUI $sends"
  fi
fi
for w in $WERROR; do
  hostabi="$hostabi -Werror=$w"
done
if [ -n "$HOST_MULT" ]; then
  hostabi="$hostabi --host-block-multiple=$HOST_MULT"
fi
extlib= extlink=
if [ -n "$EXT_LIB" ]; then
  case $target in
    native) extlib=-march=x86-64 ;;
    wasm32) extlink=-lsetjmp ;;
    thumbv7em) extlib="-fmath=host -fprecision=single -emit-header" extlink=-Wl,--gc-sections ;;
  esac
  # a library with shared sources (ORACLE_SHARED) holds helpers that call what the runtime does not define (a Pd array's):
  # the link drops those its classes do not reach
  if [ -n "$ORACLE_SHARED" ] && [ "$target" != thumbv7em ]; then
    extlink="$extlink -Wl,--gc-sections"
  fi
fi
if [ -n "$WASM_STACK" ] && [ "$target" = wasm32 ]; then
  extlink="$extlink -Wl,-z,stack-size=$WASM_STACK"
fi
# The settings tests/rules.mk passes (header): each one missing is named, and nothing is compiled.
missing=
if [ -z "$PDLANG_BIN" ] || [ ! -x "$PDLANG_BIN" ]; then
  missing="$missing
  PDLANG_BIN (the compiler, an executable path; make sets it from PDLANG)${PDLANG_BIN:+: '$PDLANG_BIN' is not executable}"
fi
case $target in
  native) ccvar=CC nmvar= ;;
  wasm32) ccvar=WASM_CC nmvar=WASM_NM ;;
  *) ccvar=ARM_CC nmvar=ARM_NM; [ -n "$cpuflag" ] && ccvar=ARM_M7_CC ;;
esac
if [ -z "$tcc" ]; then
  missing="$missing
  $ccvar (the $target target's C compiler)"
fi
if [ -n "$nmvar" ] && [ -z "$nm" ]; then
  missing="$missing
  $nmvar (the $target target's nm)"
fi
if [ "$target" != thumbv7em ]; then
  [ -n "$SR" ] || missing="$missing
  SR (the sample rate; tests/rules.mk: 48000)"
  [ -n "$FRAMES" ] || missing="$missing
  FRAMES (the frames rendered; tests/rules.mk: 48128)"
fi
if [ ! -f "$host" ]; then
  missing="$missing
  $host in the current directory $(pwd) (the suite's host object, built by tests/rules.mk in the build folder)"
fi
if [ -n "$missing" ]; then
  echo "render.sh: $pd: missing what tests/rules.mk sets (nothing compiled; run the row through make -C tests):$missing" >&2
  exit 2
fi
rm -f "$base.info" "$base.devinfo" "$base.undef" "$base.O0.ll" "$base.ll" "$base.h" "$base.native.h"
"$PDLANG_BIN" "$pd" -fcompat="$mode" ${recv:+"$recv"} ${extpath:+"$extpath"} ${tflag:+"$tflag"} ${cpuflag:+"$cpuflag"} ${fmath:+"$fmath"} \
  ${prec:+"$prec"} ${atoms:+"$atoms"} $hostabi $extlib -c -o "$base.o" 2> "$base.log"
rc=$?
echo "pdlang-rc $rc" >> "$base.log"
if [ "$rc" -eq 0 ] && [ -n "$EXT_LIB" ] && [ "$target" = thumbv7em ]; then
  "$PDLANG_BIN" "$pd" -fcompat="$mode" ${recv:+"$recv"} ${extpath:+"$extpath"} ${atoms:+"$atoms"} $hostabi \
    -march=x86-64 -emit-header -c -o "$base.native.o" 2>> "$base.log" || echo "native-header-rc $?" >> "$base.log"
fi
if [ -n "$info" ]; then
  "$PDLANG_BIN" dev param-info "$pd" > "$base.devinfo" 2>> "$base.log" || echo "dev-param-info-rc $?" >> "$base.log"
fi
if [ "$rc" -ne 0 ] || [ -n "$COMPILE_ONLY" ]; then
  : > "$base.trace"
  : > "$out"
  exit 0
fi
# IR_FACTS non-empty (a patch whose rows have the `fma` check, rules.mk): the build's textual IR with the same flags,
# at -O0 (the lowering, <name-mode>.O0.ll) and at the object's -O2 (<name-mode>.ll), for that check.
if [ -n "$IR_FACTS" ]; then
  for lv in O0 O2; do
    if [ $lv = O0 ]; then ll=$base.O0.ll; else ll=$base.ll; fi
    "$PDLANG_BIN" "$pd" -fcompat="$mode" ${recv:+"$recv"} ${extpath:+"$extpath"} ${tflag:+"$tflag"} ${cpuflag:+"$cpuflag"} ${fmath:+"$fmath"} \
      ${prec:+"$prec"} ${atoms:+"$atoms"} $hostabi -$lv -S -emit-llvm -o "$ll" 2>> "$base.log" || echo "ir-$lv-rc $?" >> "$base.log"
  done
fi
# A patch that hosts a C external (Pd's `lrshift~`, ...) links, for each undefined `<class>_setup`, the external's own C,
# as tests/tools/plibpd.py's `ext_link_objects` does, and the externals runtime only when the object imports it: the source the
# patch's ORACLE_C argument names for that setup (ORACLE_C, `<setup>=<absolute source>` words, built with the
# ORACLE_INC folders first on the include path: the C the linked-C oracle runs, rules.mk), else the file of
# externals/src/<library>/ that defines it. A class libpd.a defines is built with libpd.a's flags (-O3 -ffast-math),
# so both sides run one build of the same C; any other with -O2.
undef=$($nm -u "$base.o" | awk '{print $NF}')
printf '%s\n' "$undef" | sort -u > "$base.undef"
# an object pdlang linked the externals runtime into defines it (its `pdlang_extrt_abi_<N>`) and imports no pdlang_ext_*
embedded=$($nm --defined-only "$base.o" | awk '$NF ~ /^pdlang_extrt_abi_/ { print $NF }')
ext=
if [ -n "$FMATH_HOST" ]; then
  ext=$FMATH_HOST
fi
if [ -n "$EXT_LIB" ]; then
  ext="$ext $EXT_LIB $extlink"
elif [ -n "$embedded" ] || printf '%s\n' "$undef" | grep -q '^pdlang_ext_'; then
  # The runtime's wasm32 and thumbv7em builds take their own flags (externals/build.sh: setjmp through wasm exception
  # handling; the device's stdio-free formatter and pools): such a row links externals/build.sh's library (EXT_LIB),
  # and an hvcc-golden row's, the other rows built for those targets, hosts none (hvcc refuses C externals).
  if [ "$target" != native ]; then
    echo "render.sh: $pd: a C external (pdlang_ext_*) is linked for the native target only, not $target, without EXT_LIB" >&2
    exit 1
  fi
  if [ -z "$embedded" ]; then
    # an object that imports pdlang_ext_* and defines no pdlang_extrt_abi_*: one of a pdlang built without the runtime
    # (no clang at its build); an embedded object never links a second runtime
    # shellcheck disable=SC2086
    $tcc -std=c99 -O2 -I "$root/externals/include" -c "$root/externals/extrt/extrt.c" -o "$base.extrt.o" || exit 1
    ext="$ext $base.extrt.o"
  fi
  inc=
  for d in $ORACLE_INC; do
    inc="$inc -I $d"
  done
  # A class's `time` is the runtime's, which reads 0 (extrt.c `pdlang_ext_time`), as externals/build.sh compiles it, so a
  # class seeded from the clock draws here what its build for a target draws. The allocator's flags stay out (but for a
  # `getbytes-header` class, below): here a class's blocks come from libc.
  clock="-Dtime=pdlang_ext_time"
  # A class the library's manifest (ROOT_DIR's manifest.txt) names on a `getbytes-header` line reallocs or frees a block
  # it took with getbytes: it is built here as externals/build.sh builds it, with the allocator's flags and the getbytes
  # that writes malloc's header (extrt.c `pdlang_ext_hdr_getbytes`), so its realloc is the runtime's, given a block it
  # made, not libc's given a block of the runtime's heap. hdr_setups: those classes' setups.
  hdr_setups=
  if [ -f "${ROOT_DIR:-$root}/manifest.txt" ]; then
    hdr_setups=$(awk -F '|' 'NR == FNR { if ($1 ~ /^getbytes-header /) { split($1, w, " "); named[w[2]] = 1 }; next }
      !/^ *#/ && /\|/ { c = $1; s = $2; gsub(/ /, "", c); gsub(/ /, "", s); if (c in named) print s }' \
      "${ROOT_DIR:-$root}/manifest.txt" "${ROOT_DIR:-$root}/manifest.txt")
  fi
  # The core's classes (externals/src/<library>/) are built as externals/build.sh builds them into libpdlang_ext.a: its
  # `getbytes-header` classes with the allocator's flags too (their setups, `sigmund~` -> `sigmund_tilde_setup`), and its
  # shared sources (`shared`: Pd's FFT) linked beside them. core_hdr: those setups.
  core_hdr=$(sh "$root/externals/build.sh" getbytes-header | sed 's/~$/_tilde/; s/$/_setup/')
  core_srcs=$(sh "$root/externals/build.sh" sources)
  core_used= core_flags=
  hdralloc="-Dmalloc=pdlang_ext_malloc -Dcalloc=pdlang_ext_calloc -Drealloc=pdlang_ext_realloc -Dfree=pdlang_ext_free"
  hdralloc="$hdralloc -Dgetbytes=pdlang_ext_hdr_getbytes -Dgetzbytes=pdlang_ext_hdr_getzbytes"
  hdralloc="$hdralloc -Dfreebytes=pdlang_ext_hdr_freebytes -Dresizebytes=pdlang_ext_hdr_resizebytes"
  # a setup is `<class>_setup`, or `setup_<class>` with Pd's hex escapes for a class name that is not an identifier
  # (`setup_freq0x2eshift_tilde` for ELSE's freq.shift~)
  for s in $(printf '%s\n' "$undef" | grep -E '_setup$|^setup_' | grep -v '^pdlang_ext_'); do
    src=
    for item in $ORACLE_C; do
      if [ "${item%%=*}" = "$s" ]; then src=${item#*=}; fi
    done
    core=
    # a core class's source is externals/build.sh's (`sources`): the file that defines the setup may be one the class is
    # built through (bonk~.c, included by its wrapper bonk~_nofile.c)
    if [ -z "$src" ]; then
      for item in $core_srcs; do
        c=${item%%:*}
        if [ "$(printf '%s' "$c" | sed 's/~$/_tilde/; s/$/_setup/')" = "$s" ]; then src=$root/externals/src/${item#*:}; fi
      done
      [ -z "$src" ] || core=1
    fi
    if [ -z "$src" ]; then
      src=$(grep -lE \
        "^[[:space:]]*([A-Za-z_]+[[:space:]]+)*void[[:space:]]+$s[[:space:]]*\([[:space:]]*void[[:space:]]*\)" \
        "$root"/externals/src/*/*.c | head -n 1)
      core=1
    fi
    [ -n "$src" ] || { echo "render.sh: no ORACLE_C source and no C source under externals/src defines $s" >&2; exit 1; }
    if nm -g --defined-only "${LIBPD:-/opt/libpd}/lib/libpd.a" 2> /dev/null | grep -q " $s\$"; then
      flags="-O3 -ffast-math"
    else
      flags="-O2"
    fi
    hdr=$hdr_setups
    if [ -n "$core" ]; then
      hdr=$core_hdr core_used=1
      # the shared sources take libpd.a's flags when a class built with them calls them (libpd.a holds Pd's FFT too)
      [ "$flags" = -O2 ] || core_flags=$flags
    fi
    case " $(printf '%s' "$hdr" | tr '\n' ' ') " in
    *" $s "*) flags="$flags $hdralloc" ;;
    esac
    # shellcheck disable=SC2086
    $tcc -w -DPD $flags $clock $inc -I "$root/externals/include" -c "$src" -o "$base.ext_$s.o" || exit 1
    ext="$ext $base.ext_$s.o"
  done
  # The patch's shared sources (ORACLE_SHARED, absolute: the helpers its classes call, as the oracle links them), each
  # function in a section of its own and the link with -Wl,--gc-sections, so a helper that calls what the runtime does not
  # define (buffer.c's Pd array functions) is dropped when no class reaches it.
  n=0
  for src in $ORACLE_SHARED; do
    n=$((n + 1))
    # shellcheck disable=SC2086
    $tcc -w -DPD -O2 -ffunction-sections -fdata-sections $clock $inc -I "$root/externals/include" -c "$src" \
      -o "$base.shared_$n.o" || exit 1
    ext="$ext $base.shared_$n.o"
  done
  if [ -n "$core_used" ]; then
    for rel in $(sh "$root/externals/build.sh" shared); do
      n=$((n + 1))
      # shellcheck disable=SC2086
      $tcc -w -std=c99 ${core_flags:--O2} -ffunction-sections -fdata-sections -I "$root/externals/include" \
        -c "$root/externals/src/$rel" -o "$base.shared_$n.o" || exit 1
      ext="$ext $base.shared_$n.o"
    done
  fi
  if [ -n "$ORACLE_SHARED" ] || [ -n "$core_used" ]; then
    ext="$ext -Wl,--gc-sections"
  fi
fi
# A patch with a load-time `soundfiler read` the object does not embed imports `pdlang_host_load`: link the reference
# host's (examples/host-c/pdlang_soundfile.c), as tests/tools/plibpd.py's `host_load_objects` does. It reads
# `$PDLANG_FILE_DIR/<dir><name>`, so PDLANG_FILE_DIR is the patch's own folder: a relative name is found from there,
# as Pd finds it from the soundfiler's canvas.
if printf '%s\n' "$undef" | grep -qx 'pdlang_host_load'; then
  # shellcheck disable=SC2086
  $tcc -O2 -std=c99 -D_POSIX_C_SOURCE=200809L -I "$root/include" -c "$root/examples/host-c/pdlang_soundfile.c" \
    -o "$base.soundfile.o" || exit 1
  ext="$ext $base.soundfile.o"
fi
filedir=$(cd "$(dirname "$pd")" && pwd)
limit=${RENDER_TIMEOUT:-300}
# limited <command> ...: run the compiled patch under the limit; past it (timeout's 124, or 137 after the KILL)
# record the timeout and stop with an empty render. Otherwise its exit code.
limited() {
  timeout -k 5 "$limit" "$@"
  lrc=$?
  if [ "$lrc" -eq 124 ] || [ "$lrc" -eq 137 ]; then
    echo "render-timeout $limit" >> "$base.log"
    : > "$base.trace"
    : > "$out"
    exit 0
  fi
  return "$lrc"
}
case $target in
  native)
    # shellcheck disable=SC2086
    $tcc "$base.o" $ext "$host" -lm -o "$base.exe" || exit 1
    if [ -n "$info" ]; then
      limited "./$base.exe" --info "$base.info" || exit 1
    fi
    limited env PDLANG_FILE_DIR="$filedir" "./$base.exe" $sends "$out" "$base.trace" "$SR" "$FRAMES" $events ;;
  wasm32)
    # shellcheck disable=SC2086
    $tcc "$base.o" $ext "$host" -lm -o "$base.wasm" || exit 1
    # The host's root is preopened as the module's, and every path is passed absolute: a sound file's name relative
    # to the patch's folder (`../snd/<file>`) may lead out of that folder, which a narrower preopen refuses.
    here=$(pwd)
    case $out in /*) aout=$out ;; *) aout=$here/$out ;; esac
    case $base in /*) abase=$base ;; *) abase=$here/$base ;; esac
    case $events in /*|'') aev=$events ;; *) aev=$here/$events ;; esac
    if [ -n "$info" ]; then
      limited "$WASMTIME" run --dir / "$base.wasm" --info "$abase.info" || exit 1
    fi
    limited "$WASMTIME" run --dir / --env "PDLANG_FILE_DIR=$filedir" "$base.wasm" $sends "$aout" "$abase.trace" "$SR" \
      "$FRAMES" $aev ;;
  thumbv7em)
    : > "$base.trace"
    : > "$out"
    # shellcheck disable=SC2086
    $tcc "$base.o" $ext "$host" -lm -o "$base.elf" >> "$base.log" 2>&1
    echo "link-rc $?" >> "$base.log" ;;
esac
