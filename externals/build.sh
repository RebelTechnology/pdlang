#!/bin/sh
# Build the C externals a patch with externals links: one static library per target.
#
#   sh externals/build.sh native|wasm32|arm <outdir>
#   sh externals/build.sh native|wasm32|arm <outdir> [--extrt-only] [--pools-from HEADER] [--extrt-flags FLAGS]
#   sh externals/build.sh native|wasm32|arm <outdir> --classes FILE --src DIR [--inc DIR]... [--shared SOURCE]... [--cross-flags FLAGS] --lib NAME
#   sh externals/build.sh classes
#
# Writes <outdir>/libpdlang_ext.a (the externals runtime, externals/extrt/extrt.c, and the C of the Pd extra/ classes the compiler
# embeds a descriptor of: crates/pdlang-control/src/control/ext.rs `DESCRIPTORS`), the objects in <outdir>/obj/ and the
# per-class result in <outdir>/classes.txt (`ok <class>` or `fail <class>: <first error>`). A class that does not compile for the target is left out of the library; the exit status is 0 when the runtime
# and every class built, 1 otherwise. `classes` prints the class names and exits.
#
# `--extrt-only` writes <outdir>/libpdlang_extrt.a, the runtime alone. `--classes FILE` builds an externals library kept
# outside this tree (e.g. the pdlang-cyclone repository's Makefile): the classes FILE lists, whitespace-separated `<class>:<source>` items
# with each source relative to `--src DIR`, with the include directories `--inc` and, for wasm32 and arm only, the C
# flags `--cross-flags`, into <outdir>/lib<NAME>.a with no runtime; it is linked beside libpdlang_extrt.a. Both use the
# flags below for the target, so a class compiles as it does in libpdlang_ext.a. `--shared SOURCE` (repeatable, relative
# to --src) is a source of the library's helpers that several classes call (a manifest's `shared` line: ELSE's
# Source/Shared/random.c), compiled once, with the classes' flags, into the same library (`ok shared <source>` in
# classes.txt). Its functions are each in a section of their own: a patch that links it with -Wl,--gc-sections keeps
# only those its classes reach, so a helper that calls what the runtime does not define (a Pd array's) costs nothing to a
# class that does not reach it (the descriptor generator refuses one that does).
#
# `--extrt-flags FLAGS` (with the runtime: not with --classes) compiles the runtime with FLAGS after the target's own: a
# `-DNAME=VALUE` of a pool the target sets (the arm case's `EXTRT_HEAP_BYTES`, ...) replaces that value, so a device
# with less RAM can take smaller pools, e.g. `--extrt-flags "-DEXTRT_HEAP_BYTES=4096 -DEXTRT_OBJ_BYTES=2048"`
# (docs/OWL-PROFILING.md has the pools one patch needs).
#
# `--pools-from HEADER` (with the runtime: not with --classes) sizes the runtime's pools for one patch: HEADER is the header
# `pdlang -emit-header` wrote for it, whose `#define PDLANG_EXT_POOL_<NAME> <value>` lines (the heap, the object pool and
# the tables its external boxes need, from their descriptors) become `-D<NAME>=<value>`, each in place of the target's
# value as a --extrt-flags one is; a pool the header does not name keeps the target's value, and a --extrt-flags value
# replaces a header's. A header with no such line (a patch without externals) is an error. They size the runtime's static
# storage (`extrt_state`), where `pdlang_ext_start` (a patch built for the render ABI) lays out its state; a patch built for
# the ctx ABI does not use it: its state is its ctx's `externals` block (docs/STATE-ABI.md "C externals as units").
#
# Link <outdir>/libpdlang_ext.a after the object `pdlang -c` writes (docs/USER-GUIDE.md "C externals"): the object
# imports `pdlang_ext_*` from the runtime and each class's `<class>_setup` from the library. A library of `--classes` goes
# before libpdlang_extrt.a, whose functions its classes call.
#
# Environment:
#   CC           the native C compiler (native; default cc)
#   AR           the native archiver (native; default ar)
#   WASI_SDK     the wasi-sdk directory (wasm32; default /opt/wasi-sdk)
#   ARM_GNU_BIN  the directory of arm-none-eabi-gcc (arm; default: on PATH)
#
# The flags are the harness's (harness/plibpd.py `EXT_LINKED_FLAGS`): -O2, IEEE arithmetic, for every class, plus
# -ffunction-sections -fdata-sections so that a link with -Wl,--gc-sections drops the runtime functions and classes
# a patch does not use. Every class is built this way, so `bob~` here is not libpd's `-O3 -ffast-math` build of it:
# the harness measures the two at 160-186 dB SNR of each other (a filter near instability amplifies the last bits of
# its double-precision arithmetic).
#
# The arm library is built for a device without a hosted libc: its runtime compiles with -Werror, formats its own posts
# (-DEXTRT_NO_STDIO) and holds smaller pools than the native and wasm32 ones (the `extrtflags` below).
set -eu

here=$(cd "$(dirname "$0")" && pwd)

# class:source (relative to externals/src), in the order of ext.rs `DESCRIPTORS`
CLASSES="lrshift~:pd/lrshift~.c bob~:pd/bob~.c choice:pd/choice.c"

target=${1:-}
if [ "$target" = classes ]; then
  for e in $CLASSES; do echo "${e%%:*}"; done
  exit 0
fi
out=${2:-}
case "$target" in
native | wasm32 | arm) ;;
*)
  echo "usage: sh build.sh native|wasm32|arm <outdir> | sh build.sh classes" >&2
  exit 2
  ;;
esac
if [ -z "$out" ]; then
  echo "usage: sh build.sh native|wasm32|arm <outdir> [--extrt-only] [--pools-from HEADER] [--extrt-flags FLAGS] | --classes FILE --src DIR [--inc DIR]... [--shared SOURCE]... [--cross-flags FLAGS] --lib NAME" >&2
  exit 2
fi
shift 2
# the mode: `all` (the runtime and CLASSES, libpdlang_ext.a), `extrt` (--extrt-only) or `lib` (--classes)
mode=all
lib=pdlang_ext
classes_file=""
src_dir=$here/src
user_inc=""
cross_flags=""
extrt_extra=""
pools_from=""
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
  --pools-from) pools_from=${2:?--pools-from needs a header} && shift ;;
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
  # the pool sizes: the 144 KiB of an OWL2 pedal's patch RAM hold the runtime's state (`extrt_state` of extrt.o is 80,768 B
  # with these values, 9,593,952 B with the defaults of the native library). Each is a measured use of the 56 classes with room.
  # MAX_SYMS, SYM_CHARS and CHAIN_WORDS, which no descriptor bounds, are also the counts the compiler lays a thumbv7em patch's
  # `externals` block out for (`ExtClass::extrt_counts`, crates/pdlang-control/src/control/ext.rs; the defaults of extrt.c
  # for native and wasm32): a change here changes those too.
  extrtflags="-Werror -DEXTRT_NO_STDIO -DEXTRT_HEAP_BYTES=36864 -DEXTRT_OBJ_BYTES=6144 -DMAX_METHODS=16 -DMAX_SYMS=128"
  extrtflags="$extrtflags -DSYM_CHARS=1024 -DMAX_SIG=8 -DCHAIN_WORDS=24"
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
if [ -n "$pools_from" ]; then
  [ "$mode" != lib ] || { echo "build.sh: --pools-from builds the runtime, which --classes does not" >&2; exit 2; }
  [ -f "$pools_from" ] || { echo "build.sh: --pools-from $pools_from: no such file" >&2; exit 2; }
  pools=$(sed -n 's/^#define PDLANG_EXT_POOL_\([A-Z_][A-Z0-9_]*\) \([0-9][0-9]*\)$/-D\1=\2/p' "$pools_from" | tr '\n' ' ')
  [ -n "$pools" ] || { echo "build.sh: --pools-from $pools_from: no PDLANG_EXT_POOL_ line (the header of a patch with externals has them)" >&2; exit 2; }
  override "$pools"
fi
if [ -n "$extrt_extra" ]; then
  [ "$mode" != lib ] || { echo "build.sh: --extrt-flags builds the runtime, which --classes does not" >&2; exit 2; }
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
# (harness/ext_descgen.py ALLOC_FLAGS)
allocflags="-Dmalloc=pdlang_ext_malloc -Dcalloc=pdlang_ext_calloc -Drealloc=pdlang_ext_realloc -Dfree=pdlang_ext_free"
allocflags="$allocflags -Dtime=pdlang_ext_time"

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

if [ "$mode" = lib ]; then
  :
elif compile "$here/extrt/extrt.c" "$out/obj/extrt.o" "-std=c99 $extrtflags $inc"; then
  objs="$out/obj/extrt.o"
  echo "ok extrt" >>"$out/classes.txt"
else
  echo "fail extrt: $err" >>"$out/classes.txt"
  failed=1
fi
[ "$mode" = extrt ] && CLASSES=""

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
  # -w: the vendored sources are not ours to warn about
  if compile "$src" "$o" "-w $allocflags $inc"; then
    objs="$objs $o"
    built=$((built + 1))
    echo "ok $class" >>"$out/classes.txt"
  else
    echo "fail $class: $err" >>"$out/classes.txt"
    failed=1
  fi
done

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
