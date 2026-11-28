#!/usr/bin/env bash
# Compile tone.pd with the pdlang driver and link it into the C host main.c.
#
#   bash examples/host-c/build.sh native|wasm32|arm [out-dir]
#
# Writes <out-dir>/<target>/tone.o, tone.h and the host program (host, host.wasm or host.elf), and the same
# program compiled as C++ (host-cxx, host-cxx.wasm or host-cxx.elf). out-dir defaults to ./build; nothing is
# written next to the sources.
#
# Every C and C++ compile passes -Wall -Werror and -I <repo>/include, where the shared header pdlang.h is (tone.h
# includes it). abi_check.c, which defines every host hook of pdlang.h, and hostmath_libm.c, which defines every
# -fmath=host import, are compiled (not linked) in both languages too: a definition that does not match pdlang.h
# stops the build. So is pdlang_soundfile.c, the reference pdlang_host_load a host links when its object reads a
# sound file at load (a [soundfiler read] it does not embed; tone.pd reads none, so the host here does not link it).
# Its chunk-walk test sf_chunk_test.c is built and run natively and on wasm32 (under $WASMTIME, when it is set; a
# 32-bit size_t), where a failing case stops the build; its output is in <out-dir>/<target>/sf_chunk_test.log,
# printed only when it fails.
#
# Environment:
#   PDLANG     the driver (default: pdlang on PATH)
#   CC, CXX    the native C and C++ compilers (default: cc, c++)
#   WASI_SDK   the wasi-sdk directory (wasm32; default /opt/wasi-sdk)
#   ARM_GNU_BIN  the directory of arm-none-eabi-gcc and arm-none-eabi-g++ (arm; default: on PATH)
#
# docs/USER-GUIDE.md ("A host in C") shows these commands; ci/run.sh example runs this script.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
target=${1:-}
out=${2:-build}
pdlang=${PDLANG:-pdlang}
# The shared header pdlang.h; the C and C++ flags of every compile.
inc=$(cd "$here/../../include" && pwd)
warn="-Wall -Werror"

case "$target" in
native | wasm32 | arm) ;;
*)
  echo "usage: bash build.sh native|wasm32|arm [out-dir]" >&2
  exit 2
  ;;
esac

dir="$out/$target"
mkdir -p "$dir"

# check <compiler> <flags...>: compile abi_check.c and hostmath_libm.c with the compiler and flags, objects discarded.
check() {
  cc_=$1
  shift
  for src in abi_check hostmath_libm pdlang_soundfile; do
    # shellcheck disable=SC2086  # $warn is two flags
    "$cc_" "$@" $warn -I"$dir" -I"$inc" -c -o "$dir/$src.check.o" "$here/$src.c"
    rm -f "$dir/$src.check.o"
  done
}

# quiet <log> <command...>: run a test with its output in <log>, printed only when it fails, so the script's own
# output stays the one docs/USER-GUIDE.md shows.
quiet() {
  log_=$1
  shift
  if ! "$@" > "$log_" 2>&1; then
    cat "$log_" >&2
    exit 1
  fi
}

case "$target" in
native)
  # Compile the patch to an object and write the C header that lists its entry points (it includes pdlang.h).
  "$pdlang" -c -emit-header "$here/tone.pd" -o "$dir/tone.o"
  # Link the host and the object, as C and as C++.
  # shellcheck disable=SC2086
  "${CC:-cc}" -O2 $warn -I"$dir" -I"$inc" -o "$dir/host" "$here/main.c" "$dir/tone.o" -lm
  # shellcheck disable=SC2086
  "${CXX:-c++}" -O2 $warn -I"$dir" -I"$inc" -o "$dir/host-cxx" -x c++ "$here/main.c" -x none "$dir/tone.o" -lm
  check "${CC:-cc}"
  check "${CXX:-c++}" -x c++
  # shellcheck disable=SC2086
  "${CC:-cc}" -O2 $warn -I"$inc" -o "$dir/sf_chunk_test" "$here/sf_chunk_test.c" "$here/pdlang_soundfile.c"
  quiet "$dir/sf_chunk_test.log" "$dir/sf_chunk_test"
  ;;
wasm32)
  wasi_sdk=${WASI_SDK:-/opt/wasi-sdk}
  wasi="--target=wasm32-wasip1 --sysroot=$wasi_sdk/share/wasi-sysroot"
  "$pdlang" -c -emit-header --target=wasm32 "$here/tone.pd" -o "$dir/tone.o"
  # shellcheck disable=SC2086  # $wasi is two flags
  "$wasi_sdk/bin/clang" $wasi -O2 $warn -I"$dir" -I"$inc" -o "$dir/host.wasm" "$here/main.c" "$dir/tone.o"
  # shellcheck disable=SC2086
  "$wasi_sdk/bin/clang++" $wasi -fno-exceptions -O2 $warn -I"$dir" -I"$inc" -o "$dir/host-cxx.wasm" \
    -x c++ "$here/main.c" -x none "$dir/tone.o"
  # shellcheck disable=SC2086
  check "$wasi_sdk/bin/clang" $wasi
  # shellcheck disable=SC2086
  check "$wasi_sdk/bin/clang++" $wasi -x c++
  # shellcheck disable=SC2086
  "$wasi_sdk/bin/clang" $wasi -O2 $warn -I"$inc" -o "$dir/sf_chunk_test.wasm" "$here/sf_chunk_test.c" \
    "$here/pdlang_soundfile.c"
  if [ -n "${WASMTIME:-}" ]; then quiet "$dir/sf_chunk_test.log" "$WASMTIME" "$dir/sf_chunk_test.wasm"; fi
  ;;
arm)
  gcc=arm-none-eabi-gcc
  gxx=arm-none-eabi-g++
  [ -n "${ARM_GNU_BIN:-}" ] && gcc="$ARM_GNU_BIN/arm-none-eabi-gcc" && gxx="$ARM_GNU_BIN/arm-none-eabi-g++"
  m4="-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16"
  "$pdlang" -c -emit-header --target=thumbv7em-none-eabihf "$here/tone.pd" -o "$dir/tone.o"
  # nosys.specs lets the stdio-using main.c link without a board support package (its stubs warn
  # that _open, _write, ... do nothing); the host.elf is linked, not run: a real firmware has its own.
  # shellcheck disable=SC2086  # $m4 is four flags
  "$gcc" $m4 --specs=nosys.specs -O2 $warn -Wl,--no-warnings -Wl,--no-warn-execstack -I"$dir" -I"$inc" \
    -o "$dir/host.elf" "$here/main.c" "$dir/tone.o" -lm
  # shellcheck disable=SC2086
  "$gxx" $m4 --specs=nosys.specs -fno-exceptions -O2 $warn -Wl,--no-warnings -Wl,--no-warn-execstack \
    -I"$dir" -I"$inc" -o "$dir/host-cxx.elf" -x c++ "$here/main.c" -x none "$dir/tone.o" -lm
  # shellcheck disable=SC2086
  check "$gcc" $m4
  # shellcheck disable=SC2086
  check "$gxx" $m4 -x c++
  ;;
esac
echo "built $dir"
