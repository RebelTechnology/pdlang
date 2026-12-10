# lib.sh: the spike's steps, sourced by the other scripts (POSIX sh, run in the pinned image from the worktree root).
#
#   rt_bc <target> <out.bc> [cflags...]   the runtime, externals/extrt/extrt.c, compiled by the image's clang to bitcode
#                                         with externals/build.sh's flags for <target> (native, wasm32, arm)
#   emit <target> <in.bc> <out.o> [llc flags...]
#                                         a module emitted with the code generator settings of pdlang's TargetMachine
#                                         for <target> (crates/pdlang-driver/src/driver/mod.rs `target_machine`)
#   embed <target> <patch.bc> <rt.bc> <out.o> [llc flags...]
#                                         llvm-link of the patch's module and the runtime's into one module, emitted
#   group_tool                            builds extrt_group (beside this file) into $EE, once
#
# EE (default $SCRATCH_DIR/extrt-embed) is the work directory. NATIVE_CPU (default native) is the native CPU, as
# pdlang's -march= (no -march: the host's CPU and features; llc's -mcpu=native is the same pair).
# shellcheck shell=sh
: "${SCRATCH_DIR:?set SCRATCH_DIR}"
EE=${EE:-$SCRATCH_DIR/extrt-embed}
LLVM=${LLVM:-/opt/llvm/bin}
WASI_SDK=${WASI_SDK:-/opt/wasi-sdk}
ARM_GNU=${ARM_GNU:-/opt/arm-gnu}
ROOT=${ROOT:-$(pwd)}
NATIVE_CPU=${NATIVE_CPU:-native}
mkdir -p "$EE"

# the arm runtime's own flags: the -W / -D words of the `extrtflags=` lines of externals/build.sh's arm case
arm_rt_flags() {
  sed -n '/^arm)/,/;;/p' "$ROOT/externals/build.sh" | grep '^ *extrtflags=' \
    | grep -o -- '-[DW][A-Za-z_]*\(=[0-9]*\)\{0,1\}' | tr '\n' ' '
}

rt_bc() {
  # sh has no local variables: each function's names carry its own prefix
  rb_t=$1 rb_o=$2
  shift 2
  case $rb_t in
  native) rb_f="--target=$("$LLVM/clang" -print-target-triple)" ;;
  wasm32) rb_f="--target=wasm32-wasip1 --sysroot=$WASI_SDK/share/wasi-sysroot -mexception-handling" ;;
  arm)
    rb_f="--target=thumbv7em-none-eabihf -mcpu=cortex-m4 -mfpu=fpv4-sp-d16 -mfloat-abi=hard"
    rb_f="$rb_f -isystem $ARM_GNU/arm-none-eabi/include $(arm_rt_flags)"
    ;;
  *) echo "rt_bc: target $rb_t" >&2; return 2 ;;
  esac
  # shellcheck disable=SC2086
  "$LLVM/clang" $rb_f -std=c99 -O2 -I "$ROOT/externals/include" "$@" -emit-llvm -c "$ROOT/externals/extrt/extrt.c" \
    -o "$rb_o"
}

emit() {
  em_t=$1 em_i=$2 em_o=$3
  shift 3
  case $em_t in
  native) em_f="-O3 -relocation-model=pic -mcpu=$NATIVE_CPU" ;;
  wasm32) em_f="-O2 -relocation-model=static -mcpu=generic" ;;
  arm) em_f="-O2 -relocation-model=static -mcpu=cortex-m4 -mattr=+vfp4d16sp" ;;
  *) echo "emit: target $em_t" >&2; return 2 ;;
  esac
  # shellcheck disable=SC2086
  "$LLVM/llc" $em_f "$@" -filetype=obj "$em_i" -o "$em_o"
}

embed() {
  eb_t=$1 eb_p=$2 eb_r=$3 eb_o=$4
  shift 4
  "$LLVM/llvm-link" "$eb_p" "$eb_r" -o "$eb_o.linked.bc" && emit "$eb_t" "$eb_o.linked.bc" "$eb_o" "$@"
}

group_tool() {
  [ -x "$EE/extrt_group" ] && return 0
  "$LLVM/clang" -O1 $("$LLVM/llvm-config" --cflags) -c "$ROOT/research/extrt-embed/extrt_group.c" -o "$EE/extrt_group.o" \
    && "$LLVM/clang++" "$EE/extrt_group.o" -o "$EE/extrt_group" \
      $("$LLVM/llvm-config" --ldflags --link-static --libs core bitreader bitwriter analysis) \
      $("$LLVM/llvm-config" --link-static --system-libs)
}
