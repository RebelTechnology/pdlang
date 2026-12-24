#!/bin/sh
# Build the C externals a patch with externals links: one static library per target.
#
#   sh externals/build.sh native|wasm32|arm <outdir>
#   sh externals/build.sh native|wasm32|arm <outdir> [--extrt-only] [--extrt-flags FLAGS]
#   sh externals/build.sh native|wasm32|arm <outdir> --classes FILE --src DIR [--inc DIR]... [--shared SOURCE]... [--cross-flags FLAGS] --lib NAME
#   sh externals/build.sh classes | sources | shared | getbytes-header
#
# Writes <outdir>/libpdlang_ext.a (the C of the Pd extra/ classes the compiler embeds a descriptor of:
# crates/pdlang-control/src/control/ext.rs `DESCRIPTORS`, and the helpers they share, `CORE_SHARED`: Pd's FFT; no
# runtime), the objects in <outdir>/obj/ and the per-class result in <outdir>/classes.txt (`ok <class>` or
# `fail <class>: <first error>`, and `ok shared <source>` for each shared source). A class that does not compile for the
# target is left out of the library; the exit status is 0 when every class built, 1 otherwise. `classes` prints the
# class names and exits; `sources` prints the `<class>:<source>` items (each source relative to externals/src), `shared`
# the `CORE_SHARED` sources and `getbytes-header` the `CORE_HDR` classes, one a line, for the harness and the suite's
# native rows, which build those classes as this script does (tests/tools/plibpd.py `ext_link_objects`,
# tests/tools/render.sh).
#
# `--extrt-only` writes <outdir>/libpdlang_extrt.a, the externals runtime (externals/extrt/extrt.c) alone, its object
# <outdir>/obj/extrt.o and an `ok extrt` (or `fail extrt: ...`) line in classes.txt. `--classes FILE` builds an externals library kept
# outside this tree (e.g. the pdlang-cyclone repository's Makefile): the classes FILE lists, whitespace-separated `<class>:<source>` items
# with each source relative to `--src DIR`, with the include directories `--inc` and, for wasm32 and arm only, the C
# flags `--cross-flags`, into <outdir>/lib<NAME>.a. Both class libraries use the
# flags below for the target, so a class compiles as it does in libpdlang_ext.a. `--shared SOURCE` (repeatable, relative
# to --src) is a source of the library's helpers that several classes call (a manifest's `shared` line: ELSE's
# Source/Shared/random.c), compiled once, with the classes' flags, into the same library (`ok shared <source>` in
# classes.txt). Its functions are each in a section of their own: a patch that links it with -Wl,--gc-sections keeps
# only those its classes reach, so a helper that calls what the runtime does not define (a Pd array's) costs nothing to a
# class that does not reach it (the descriptor generator refuses one that does). When `--src DIR` holds the library's
# `manifest.txt`, a class it names on a `getbytes-header` line (tests/tools/ext_descgen.py `read_manifest`; FILE's item
# names it by the class or by its setup) is compiled with the runtime's getbytes family that writes malloc's header
# (extrt.c `pdlang_ext_hdr_getbytes`), so its C may realloc or free a getbytes block as Pd's libc build lets it.
#
# `--extrt-flags FLAGS` (with --extrt-only, the one mode that builds the runtime) compiles the runtime with FLAGS after the target's own: a
# `-DNAME=VALUE` of a value the target sets (the arm case's `EXTRT_KEEP_BYTES`, ...) replaces that value, e.g.
# `--extrt-flags "-DEXTRT_KEEP_BYTES=4096"` for a device whose classes cache a table in their setup, or adds a flag
# (`-fstack-usage`).
#
# The runtime holds no per-patch state and no pool sized for a patch: a compiled patch lays the runtime's state out in a
# block of its own, sized by the compiler from the patch's boxes (a ctx's `externals` block, or the render ABI module's
# array; docs/STATE-ABI.md "C externals as units"), so one runtime serves every patch of its target. Its own
# storage is the setup pool `K` and a few hundred bytes of symbols and hooks.
#
# Link <outdir>/libpdlang_ext.a, and each library of `--classes` the patch's classes come from, after the object
# `pdlang -c` writes (docs/USER-GUIDE.md "C externals"): the object carries the runtime and imports each class's
# `<class>_setup` from its library. An object that imports the runtime's `pdlang_ext_*` instead (built with
# -fextrt=external, or by a pdlang built without the runtime) also links libpdlang_extrt.a, after the class libraries,
# whose classes call it.
#
# Environment:
#   CC           the native C compiler (native; default cc)
#   AR           the native archiver (native; default ar)
#   WASI_SDK     the wasi-sdk directory (wasm32; default /opt/wasi-sdk)
#   ARM_GNU_BIN  the directory of arm-none-eabi-gcc (arm; default: on PATH)
#
# The flags are the harness's (tests/tools/plibpd.py `EXT_LINKED_FLAGS`): -O2, IEEE arithmetic, for every class, plus
# -ffunction-sections -fdata-sections so that a link with -Wl,--gc-sections drops the runtime functions and classes
# a patch does not use. Every class is built this way, so `bob~` here is not libpd's `-O3 -ffast-math` build of it:
# the harness measures the two at 160-186 dB SNR of each other (a filter near instability amplifies the last bits of
# its double-precision arithmetic).
#
# The arm library is built for a device without a hosted libc: its runtime compiles with -Werror, formats its own posts
# (-DEXTRT_NO_STDIO) and holds a smaller setup pool than the native and wasm32 ones (the `extrtflags` below).
set -eu

here=$(cd "$(dirname "$0")" && pwd)

# class:source (relative to externals/src); `bonk~`'s source is pdlang's wrapper of the vendored bonk~.c, which builds it
# without the file system
CLASSES="lrshift~:pd/lrshift~.c bob~:pd/bob~.c choice:pd/choice.c loop~:pd/loop~.c sigmund~:pd/sigmund~.c fiddle~:pd/fiddle~.c"
CLASSES="$CLASSES bonk~:pd/bonk~_nofile.c pique:pd/pique.c"
# the core's classes built with the getbytes that writes malloc's header (as a library manifest's `getbytes-header`
# line names one; tests/tools/ext_descgen.py MANIFEST `getbytes_header`)
CORE_HDR="sigmund~ bonk~"
# sources of helpers the classes call, relative to externals/src, compiled into libpdlang_ext.a beside them
CORE_SHARED="pd/fft.c"

target=${1:-}
if [ "$target" = classes ]; then
  for e in $CLASSES; do echo "${e%%:*}"; done
  exit 0
fi
if [ "$target" = sources ]; then
  for e in $CLASSES; do echo "$e"; done
  exit 0
fi
if [ "$target" = shared ]; then
  for e in $CORE_SHARED; do echo "$e"; done
  exit 0
fi
if [ "$target" = getbytes-header ]; then
  for e in $CORE_HDR; do echo "$e"; done
  exit 0
fi
out=${2:-}
case "$target" in
native | wasm32 | arm) ;;
*)
  echo "usage: sh build.sh native|wasm32|arm <outdir> | sh build.sh classes|sources|shared|getbytes-header" >&2
  exit 2
  ;;
esac
if [ -z "$out" ]; then
  echo "usage: sh build.sh native|wasm32|arm <outdir> [--extrt-only] [--extrt-flags FLAGS] | --classes FILE --src DIR [--inc DIR]... [--shared SOURCE]... [--cross-flags FLAGS] --lib NAME" >&2
  exit 2
fi
shift 2
# the mode: `all` (CLASSES, libpdlang_ext.a), `extrt` (--extrt-only) or `lib` (--classes)
mode=all
lib=pdlang_ext
classes_file=""
src_dir=$here/src
user_inc=""
cross_flags=""
extrt_extra=""
shared=""
while [ $# -gt 0 ]; do
  case "$1" in
  --extrt-only) mode=extrt lib=pdlang_extrt ;;
  --shared) shared="$shared ${2:?--shared needs a source}" && shift ;;
  --classes) mode=lib classes_file=${2:?--classes needs a file} && shift ;;
  --src) src_dir=${2:?--src needs a directory} && shift ;;
  --inc) user_inc="$user_inc -I ${2:?--inc needs a directory}" && shift ;;
  --cross-flags) cross_flags=${2?--cross-flags needs flags} && shift ;;
  --extrt-flags) extrt_extra=${2?--extrt-flags needs flags} && shift ;;
  --pools-from)
    echo "build.sh: --pools-from is gone: the library has no per-patch pools; a compiled patch sizes the runtime's state itself, in its \`externals\` block (docs/STATE-ABI.md \"C externals as units\")" >&2
    exit 2
    ;;
  --lib) lib=${2:?--lib needs a name} && shift ;;
  *)
    echo "build.sh: unknown option $1" >&2
    exit 2
    ;;
  esac
  shift
done
if [ "$mode" = lib ]; then
  [ -f "$classes_file" ] || { echo "build.sh: --classes $classes_file: no such file" >&2; exit 2; }
  [ "$lib" != pdlang_ext ] && [ "$lib" != pdlang_extrt ] || { echo "build.sh: --classes needs --lib NAME (not $lib)" >&2; exit 2; }
  CLASSES=$(cat "$classes_file")
  # the classes the library's manifest (`--src`'s manifest.txt, when it has one) names on a `getbytes-header` line, each
  # by its name and its setup's (an item of FILE names either: the suite's EXT_LIB rows list `<setup>:<source>`)
  hdr_classes=""
  if [ -f "$src_dir/manifest.txt" ]; then
    hdr_classes=$(awk -F '|' 'NR == FNR { if ($1 ~ /^getbytes-header /) { split($1, w, " "); named[w[2]] = 1 }; next }
      !/^ *#/ && /\|/ { c = $1; s = $2; gsub(/ /, "", c); gsub(/ /, "", s); if (c in named) print c "\n" s }' \
      "$src_dir/manifest.txt" "$src_dir/manifest.txt")
  fi
elif [ -n "$shared" ]; then
  echo "build.sh: --shared is a source of a --classes library" >&2
  exit 2
fi

case "$target" in
native)
  cc=${CC:-cc}
  ar=${AR:-ar}
  ccflags=""
  ;;
wasm32)
  wasi_sdk=${WASI_SDK:-/opt/wasi-sdk}
  cc="$wasi_sdk/bin/clang"
  ar="$wasi_sdk/bin/llvm-ar"
  # setjmp / longjmp: the runtime leaves a call whose allocation was refused by a longjmp (extrt.c `alloc_fail`).
  ccflags="--target=wasm32-wasip1 --sysroot=$wasi_sdk/share/wasi-sysroot -mllvm -wasm-enable-sjlj -mexception-handling -mllvm -wasm-use-legacy-eh=false"
  ;;
arm)
  gnu=${ARM_GNU_BIN:+$ARM_GNU_BIN/}
  cc="${gnu}arm-none-eabi-gcc"
  ar="${gnu}arm-none-eabi-ar"
  ccflags="-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16"
  # The runtime for the device (docs/DESIGN-externals.md 1.1a):
  # -Werror: GCC warns, and the object it writes traps, when va_arg names a type the default argument promotions change
  #   (`va_arg(ap, t_atomtype)`: the warning belongs to no -W option);
  # -DEXTRT_NO_STDIO: the runtime formats its posts itself, so the library references no libc stdio;
  # MAX_SYMS, SYM_CHARS and CHAIN_WORDS: the three caps no descriptor bounds (the symbol table, its characters, the perform
  # chain words of one instance), which the compiler passes as the last counts of a thumbv7em patch's `externals` block
  # (`ExtClass::extrt_counts`, crates/pdlang-control/src/control/ext.rs; 256, 4096 and 160 for native and wasm32), and
  # which externals/ext_pool_check.sh holds the classes' measured use to. The runtime sizes its tables by the counts it is
  # given, so these flags size nothing in the library: they are the thumbv7em values, and a change here changes the
  # compiler's too.
  extrtflags="-Werror -DEXTRT_NO_STDIO -DMAX_SYMS=128 -DSYM_CHARS=1024 -DCHAIN_WORDS=24"
  # the setup pool (`K`, outside the state): no class built for the device allocates in its setup; a few blocks of room
  extrtflags="$extrtflags -DEXTRT_KEEP_BYTES=1024 -DMAX_KEEP=4"
  ;;
esac
extrtflags=${extrtflags:-}
# override FLAGS: FLAGS after the runtime's flags, each -DNAME=VALUE in place of a -DNAME= they already hold (a second -D of
# one name is a redefinition, an error under -Werror)
override() {
  for f in $1; do
    case "$f" in
    -D*=*) name=${f%%=*} && extrtflags=$(printf '%s\n' "$extrtflags" | sed "s/$name=[^ ]*//") ;;
    esac
  done
  extrtflags="$extrtflags $1"
}
if [ -n "$extrt_extra" ]; then
  [ "$mode" = extrt ] || { echo "build.sh: --extrt-flags builds the runtime, which only --extrt-only does" >&2; exit 2; }
  override "$extrt_extra"
fi

mkdir -p "$out/obj"
: >"$out/classes.txt"
rm -f "$out/lib$lib.a"
if [ "$mode" = lib ]; then
  # an outside library names its own include directories and cross-target flags
  inc="-I $here/include$user_inc"
  case "$target" in
  native) ;;
  *) inc="$inc $cross_flags" ;;
  esac
else
  inc="-I $here/include"
fi
failed=0
objs=""
# a class's malloc / calloc / realloc / free are the runtime's, served from its heap (extrt.c `pdlang_ext_malloc`), and its
# `time` the runtime's, which reads 0 (`pdlang_ext_time`); the descriptor generator compiles with the same flags
# (tests/tools/ext_descgen.py ALLOC_FLAGS)
allocflags="-Dmalloc=pdlang_ext_malloc -Dcalloc=pdlang_ext_calloc -Drealloc=pdlang_ext_realloc -Dfree=pdlang_ext_free"
allocflags="$allocflags -Dtime=pdlang_ext_time"
# and its `fprintf` the runtime's, which drops the stream and posts the line (`pdlang_ext_eprintf`), with fortify off so
# glibc's inline `fprintf` (which calls `__fprintf_chk`) is not defined
allocflags="$allocflags -U_FORTIFY_SOURCE -Dfprintf(f,...)=pdlang_ext_eprintf(__VA_ARGS__)"
# a class the manifest names on a `getbytes-header` line also gets the getbytes that writes malloc's header
# (extrt.c `pdlang_ext_hdr_getbytes`), so libc's realloc and free take its getbytes blocks; the generator and the suite's
# native rows compile it so too (tests/tools/ext_descgen.py HDR_GETBYTES_FLAGS, tests/tools/render.sh)
hdrflags="-Dgetbytes=pdlang_ext_hdr_getbytes -Dgetzbytes=pdlang_ext_hdr_getzbytes -Dfreebytes=pdlang_ext_hdr_freebytes"
hdrflags="$hdrflags -Dresizebytes=pdlang_ext_hdr_resizebytes"
if [ "$mode" = all ]; then hdr_classes=$CORE_HDR; fi
hdr_classes=${hdr_classes:-}

# compile <source> <object> <extra flags>: 0 when the object was written; the first error line is left in $err
compile() {
  # shellcheck disable=SC2086
  if "$cc" $ccflags -O2 -ffunction-sections -fdata-sections $3 -c "$1" -o "$2" 2>"$2.err"; then
    rm -f "$2.err"
    return 0
  fi
  err=$(grep -m1 'error' "$2.err" || head -n 1 "$2.err")
  return 1
}

if [ "$mode" = extrt ]; then
  if compile "$here/extrt/extrt.c" "$out/obj/extrt.o" "-std=c99 $extrtflags $inc"; then
    objs="$out/obj/extrt.o"
    echo "ok extrt" >>"$out/classes.txt"
  else
    echo "fail extrt: $err" >>"$out/classes.txt"
    failed=1
  fi
  CLASSES=""
fi

n=0
built=0
for e in $CLASSES; do
  class=${e%%:*}
  src=$src_dir/${e#*:}
  # the object is named by the source's path, not its file name: a library's `rdiv.c` (`rdiv~`) and `control/rdiv.c`
  # (`rdiv`) are two classes
  rel=${e#*:}
  o="$out/obj/$(printf '%s' "${rel%.c}" | tr / _).o"
  n=$((n + 1))
  # a source that makes several classes (a library's second name of a class, made by a setup of its own in the same
  # file) is compiled once, and its object goes into the library once
  case " $objs " in
  *" $o "*)
    built=$((built + 1))
    echo "ok $class" >>"$out/classes.txt"
    continue
    ;;
  esac
  flags="-w -DPD $allocflags"
  case " $(printf '%s' "$hdr_classes" | tr '\n' ' ') " in
  *" $class "*) flags="$flags $hdrflags" ;;
  esac
  # -w: the vendored sources are not ours to warn about; -DPD as Pd's extra/makefile.subdir passes it (Pd's loop~.c
  # defines its class only under it)
  if compile "$src" "$o" "$flags $inc"; then
    objs="$objs $o"
    built=$((built + 1))
    echo "ok $class" >>"$out/classes.txt"
  else
    echo "fail $class: $err" >>"$out/classes.txt"
    failed=1
  fi
done

# the core's shared sources (libpdlang_ext.a only): Pd's FFT entry points over Ooura's FFT (pd/fft.c, which includes
# pd/fftsg.c), whose tables are the runtime's (extrt.c "the FFT tables"); pdlang's own C, so warnings are errors
if [ "$mode" = all ]; then
  for rel in $CORE_SHARED; do
    o="$out/obj/shared_$(printf '%s' "${rel%.c}" | tr / _).o"
    if compile "$src_dir/$rel" "$o" "-std=c99 -Wall -Werror $inc"; then
      objs="$objs $o"
      echo "ok shared $rel" >>"$out/classes.txt"
    else
      echo "fail shared $rel: $err" >>"$out/classes.txt"
      failed=1
    fi
  done
fi

for rel in $shared; do
  o="$out/obj/shared_$(printf '%s' "${rel%.c}" | tr / _).o"
  if compile "$src_dir/$rel" "$o" "-w $allocflags $inc"; then
    objs="$objs $o"
    echo "ok shared $rel" >>"$out/classes.txt"
  else
    echo "fail shared $rel: $err" >>"$out/classes.txt"
    failed=1
  fi
done

[ -n "$objs" ] || { echo "externals/build.sh $target: nothing built (per-class result: $out/classes.txt)" >&2; exit 1; }
# shellcheck disable=SC2086
"$ar" rcs "$out/lib$lib.a" $objs
case "$mode" in
extrt) echo "externals/build.sh $target: the runtime built into $out/lib$lib.a" ;;
*) echo "externals/build.sh $target: $built of $n classes built into $out/lib$lib.a (per-class result: $out/classes.txt)" ;;
esac
exit $failed
