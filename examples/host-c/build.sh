#!/usr/bin/env bash
# Compile tone.pd with the pdlang driver and link it into the C host main.c.
#
#   bash examples/host-c/build.sh native|wasm32|arm [out-dir]
#
# Writes <out-dir>/<target>/tone.o, tone.h and the host program (host, host.wasm or host.elf).
# out-dir defaults to ./build; nothing is written next to the sources.
#
# Environment:
#   PDLANG     the driver (default: pdlang on PATH)
#   CC         the native C compiler (default: cc)
#   WASI_SDK   the wasi-sdk directory (wasm32; default /opt/wasi-sdk)
#   ARM_GNU_BIN  the directory of arm-none-eabi-gcc (arm; default: on PATH)
#
# docs/USER-GUIDE.md ("A host in C") shows these commands; ci/run.sh example runs this script.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
target=${1:-}
out=${2:-build}
pdlang=${PDLANG:-pdlang}

case "$target" in
native | wasm32 | arm) ;;
*)
  echo "usage: bash build.sh native|wasm32|arm [out-dir]" >&2
  exit 2
  ;;
esac

dir="$out/$target"
mkdir -p "$dir"

case "$target" in
native)
  # Compile the patch to an object and write the C header that declares its entry points.
  "$pdlang" -c -emit-header "$here/tone.pd" -o "$dir/tone.o"
  # Link the host and the object.
  "${CC:-cc}" -O2 -I"$dir" -o "$dir/host" "$here/main.c" "$dir/tone.o" -lm
  ;;
wasm32)
  wasi_sdk=${WASI_SDK:-/opt/wasi-sdk}
  "$pdlang" -c -emit-header --target=wasm32 "$here/tone.pd" -o "$dir/tone.o"
  "$wasi_sdk/bin/clang" --target=wasm32-wasip1 --sysroot="$wasi_sdk/share/wasi-sysroot" -O2 \
    -I"$dir" -o "$dir/host.wasm" "$here/main.c" "$dir/tone.o"
  ;;
arm)
  gcc=arm-none-eabi-gcc
  [ -n "${ARM_GNU_BIN:-}" ] && gcc="$ARM_GNU_BIN/arm-none-eabi-gcc"
  "$pdlang" -c -emit-header --target=thumbv7em-none-eabihf "$here/tone.pd" -o "$dir/tone.o"
  # nosys.specs lets the stdio-using main.c link without a board support package (its stubs warn
  # that _open, _write, ... do nothing); the host.elf is linked, not run: a real firmware has its own.
  "$gcc" -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs -O2 \
    -Wl,--no-warnings -Wl,--no-warn-execstack -I"$dir" -o "$dir/host.elf" "$here/main.c" "$dir/tone.o" -lm
  ;;
esac
echo "built $dir"
