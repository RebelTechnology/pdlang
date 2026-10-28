# pdlang — Toolchain Ground Truth (Task 1.1)

**Host:** Amazon Linux 2 (Karoo), x86_64.
**Captured:** cycle 1 (engineer), 2026-10-26. Every version below is from a real
command invocation on this host (evidence pasted in `progress/PROGRESS.md`).

> This is a point-in-time snapshot. Rust and LLVM were **not** present at the
> start of cycle 1; they were installed during it (rustup reachable; `yum` has
> LLVM/clang 11). The harness/crate pin to what is installed here.

## Core compiler toolchain

| Tool | Status | Version / notes |
|---|---|---|
| `rustc` | **present** | `1.99.1 (58cf8f9c3 2026-10-13)` — installed via rustup during cycle 1 (minimal profile, stable). `~/.cargo`, `~/.rustup`. |
| `cargo` | **present** | `1.99.1 (5f94df478 2026-08-27)` |
| system **LLVM** | **present** | `llvm-config --version` → **11.1.0**, prefix `/usr`. Installed `llvm-devel` + `llvm-static` (amzn2-core). `libLLVM` static libs present (inkwell links them). |
| inkwell feature flag | **`llvm11-0`** | Matches installed LLVM 11.1.0. Set `LLVM_SYS_110_PREFIX=/usr` for the build. `cargo build` links clean (after `libffi-devel`). |
| `clang` | **present** | `clang version 11.1.0 (Amazon Linux 2 11.1.0-1.amzn2.0.2)` |
| `llvm-objdump` | **present** | from llvm 11.1.0 (used to prove emitted `.o`). |
| `gcc` / `g++` | **present** | `GCC 7.3.1 20180712` — used by the parity harness to compile hvcc-generated C/C++. |
| `make` | present | GNU Make 3.82 |
| `python3` (system) | present | 3.7.16 — too old for hvcc (needs ≥3.10); NOT used for the oracle. |
| hvcc venv python | **present** | `owl-hvcc-migration/.venv/bin/python` → **3.12.14**; `import hvcc` OK; `hvcc.compile_dataflow` works. This is the parity oracle's interpreter. |
| `libffi-devel` | **present** | installed cycle 1; LLVM 11 link dependency (`-lffi`). |

## Extra system libs installed this cycle (for the above to work)

`llvm-devel`, `llvm-static`, `clang`, `clang-libs`, `libffi-devel` (all amzn2-core,
11.1.0 for the LLVM set). `sudo` is passwordless on this host.

## Per-target buildability **today**

The one-IR-many-targets mechanism (G2) is split into two questions: can LLVM
**construct a TargetMachine + emit an object** for the triple, and can we
**link that object into a runnable artifact**?

| Target | TargetMachine + object emit | Link → runnable | Verdict |
|---|---|---|---|
| **native** x86_64 | **YES** — proven: `pdlang` emits an ELF64 `.o`, `scale` disassembles to `vmulss/retq`. | **YES** — gcc/g++ present; harness links+runs hvcc renderers. | **BUILDABLE today.** |
| **wasm32** | **YES** — `pdlang render-emit-wasm` emits a `wasm32-unknown-unknown` object via pdlang's OWN inkwell TargetMachine (`file`=wasm, `pdlang_render` symbol present, 32-bit datalayout). | **YES (cycle 3)** — wasi-sdk-12 `wasm-ld` (LLD 11) links; `wasmtime-cli 13` runs. | **BUILDABLE + RUNNABLE today** (cycle 3). |
| **bare-metal ARM (OWL/Cortex-M)** | **YES** — `TargetMachine` for `thumbv7em-none-eabihf` (cortex-m4) constructs (LLVM `thumb` backend present). | **NO** — `arm-none-eabi-gcc` ABSENT; no OWL SDK confirmed; no `lld`. | **codegen-ready, link+platform BLOCKED** on an ARM bare-metal toolchain + OwlProgram wrapper. |

**Bottom line:** all three LLVM **backends** are compiled into this LLVM 11, so
the single-IR → three-triple mechanism is proven at the codegen layer (G2
foundation). Only **native** is link-to-runnable today. wasm and OWL are blocked
solely on their **linkers/SDKs**, not on LLVM codegen.

## Gaps / next-step install notes (for the judge's plan)

- **wasm link:** install `lld` (ships `wasm-ld`) or a wasi-sdk; emscripten optional.
  `yum` here has no `lld` package for llvm-11 → likely a manual/alt-source install.
- **OWL/ARM:** need `arm-none-eabi-gcc` (or LLVM `lld` + newlib) and the OwlProgram
  platform wrapper (`c2owl` knowledge in `../OwlProgram/Tools/hvcc`).
- **lld absent** for llvm-11 via yum → affects both cross targets; sequencing
  wasm before OWL (Plan R1/R4) is reasonable since wasm needs only a linker.
- hvcc render path required **neither** tinywav nor numpy/scipy after the harness
  was made self-contained (raw float32 + stdlib SNR) — see `harness/README.md`.

## wasm toolchain (added cycle 3, 2026-10-27)

The wasm **link + run** path (Plan R1 blocker) is now established, **user-space**,
in a durable location **outside the project tree** (so it survives scratch
reclamation but is not committed): `$HOME/.local/wasm-toolchain/`.

| Tool | Status | Version / notes |
|---|---|---|
| wasm **runtime** (CLI) | **present** | `wasmtime-cli 13.0.0`, standalone binary at `$HOME/.local/wasm-toolchain/wasmtime-v13.0.0-x86_64-linux/wasmtime`. glibc-independent; the primary runner. |
| wasm **runtime** (python) | present | `wasmtime==1.0.1` in user site (`~/.local/lib/python3.7/site-packages`). **Must pin 1.0.1** — wasmtime 13.x needs py≥3.9 (`TypeError: 'ABCMeta' object is not subscriptable` on this host's py 3.7). |
| wasm **linker** | **present** | `wasm-ld` = **LLD 11.0.0**, from **wasi-sdk-12** at `$HOME/.local/wasm-toolchain/wasi-sdk-12.0/bin/`. Bundles clang + WASI sysroot. |

### Exact install commands (reproducible)

```
# runtime (CLI — robust, glibc-independent)
curl -sSL -o wasmtime-cli.tar.xz \
  https://github.com/bytecodealliance/wasmtime/releases/download/v13.0.0/wasmtime-v13.0.0-x86_64-linux.tar.xz
tar xf wasmtime-cli.tar.xz
# runtime (python, optional) — MUST pin 1.0.1 on py3.7
python3 -m pip install --user 'wasmtime==1.0.1'
# linker + wasm libc (wasi-sdk 12 — the ONLY one that runs on glibc 2.26)
curl -sSL -o wasi-sdk-12.tar.gz \
  https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-12/wasi-sdk-12.0-linux.tar.gz
tar xf wasi-sdk-12.tar.gz
# install to durable $HOME (scratch is reclaimed at session end)
mkdir -p $HOME/.local/wasm-toolchain
cp -r wasi-sdk-12.0 wasmtime-v13.0.0-x86_64-linux $HOME/.local/wasm-toolchain/
```

### Why these specific versions (glibc constraint — IMPORTANT for the next worker)

Host glibc is **2.26** (`ldd --version`). wasi-sdk **16 and 20** ship a `wasm-ld`
linked against **GLIBC_2.27**, so they fail here with
`/lib64/libm.so.6: version 'GLIBC_2.27' not found`. **wasi-sdk-12** (LLD 11.0.0)
is the newest release that runs on glibc 2.26 — and its LLVM 11 matches pdlang's
pinned LLVM 11, which is a bonus. Do not "upgrade" the wasi-sdk without checking
glibc first.

### How pdlang uses it (Slice 0)

1. `pdlang render-emit-wasm <out.o>` — pdlang's OWN inkwell TargetMachine emits
   the `build_slice0_module` DSP to a `wasm32-unknown-unknown` object (G3/D8; not
   clang).
2. Link with the non-DSP shim `harness/pdlang_render_shim_wasm.c`:
   `wasi-sdk-12.0/bin/clang --target=wasm32-wasi --sysroot=.../wasi-sysroot -O2
   shim_wasm.o <pdlang_obj> -o render.wasm` (drives `wasm-ld` + WASI libc; the
   shim is C glue only, the DSP stays pdlang IR).
3. Run: `wasmtime run render.wasm > out.f32` (writes 2*bs*nblk f32).
4. Oracle: `harness/wasm_candidate.sh` wraps step 3 to the harness
   `--candidate` contract.

## ARM / thumb toolchain (added cycle 4, 2026-10-27)

The ARM bare-metal **compile + link** path (Plan R4) is now established,
**user-space**, in a durable location outside the project tree (mirrors the
wasm toolchain): `$HOME/.local/arm-toolchain/`. **The RUN path is BLOCKED** —
see the honest finding below.

| Tool | Status | Version / notes |
|---|---|---|
| `arm-none-eabi-gcc` | **present** | `10.3.1 20210824 (release)` (xPack). Driver/`as`/`objcopy`/`objdump`/`cc1` all need only GLIBC_2.14 → run on this host. At `$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin/`. |
| `arm-none-eabi-ld` | **present** | `GNU ld 2.36.1.20210621`. **Pinned to v10.3.1** on purpose (see glibc note). |
| newlib (thumbv7em hard-float) | **present** | multilib incl. `thumb/v7e-m+fp/hard/libc.a`; `--specs=rdimon.specs` (semihosting) and `nosys.specs` both link. |
| `qemu-system-arm` (Cortex-M run) | **ABSENT — not obtainable** | NOT in any Amazon Linux 2 repo (even `--enablerepo='*'`); only `qemu-system-aarch64` (64-bit) and `qemu-system-x86` exist. A `thumbv7em-none-eabihf` semihosting ELF needs `qemu-system-arm -M mps2-an385`/`lm3s6965evb` — unavailable. |
| `qemu-arm` (32-bit user-mode) | **ABSENT** | `qemu-user-static` (installed) ships only `qemu-aarch64-static`, `qemu-i386-static`, `qemu-x86_64-static` — **no 32-bit ARM**. Would not run a freestanding Cortex-M binary anyway. |

### pdlang's own ARM target settings (cycle 25, R17)

pdlang emits ARM objects itself (inkwell TargetMachine, `lib.rs`
`emit_arm_object`): triple `thumbv7em-none-eabihf` (normalized internally to
`thumbv7em-none-unknown-eabihf` — the un-normalized triple silently gave the
soft-float calling convention before cycle 25), cpu `cortex-m4`, features
`+vfp4d16sp` (FPv4-SP-D16; `+vfp4` enables VFPv4-D32 + double precision, which a
Cortex-M4F lacks). The objects carry `Tag_ABI_VFP_args: VFP registers`,
`Tag_FP_arch: VFPv4-D16`, `Tag_ABI_HardFP_use: SP only`, and link ONLY with the
hard-float OWL flags:

```
arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 \
    --specs=nosys.specs host.c pdlang_obj.o -o patch.elf -lm
```

f64 init math becomes libgcc `__aeabi_d*` calls. Check an object with
`llvm-readelf -A obj.o` and `llvm-objdump -d obj.o | grep -c '\.f64'` (must be 0).

### Exact install commands (reproducible)

```
# ARM GNU bare-metal toolchain (xPack). v10.3.1 is the pinned version:
# its arm-none-eabi-ld needs only GLIBC_2.14 (host is 2.26). v11.3.1's ld needs
# GLIBC_2.27 and FAILS here — the same trap that killed wasi-sdk 16/20 (D11).
curl -sL -o arm.tar.gz \
  https://github.com/xpack-dev-tools/arm-none-eabi-gcc-xpack/releases/download/v10.3.1-2.3/xpack-arm-none-eabi-gcc-10.3.1-2.3-linux-x64.tar.gz
tar xzf arm.tar.gz
mkdir -p $HOME/.local/arm-toolchain
cp -a xpack-arm-none-eabi-gcc-10.3.1-2.3 $HOME/.local/arm-toolchain/

# user-mode qemu (installed, but see below — it has NO 32-bit ARM target)
sudo yum install -y qemu-user-static
```

### Proof the compile+link path works (cycle 4)

```
BIN=$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin
$BIN/arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 \
    --specs=rdimon.specs -o tadd.elf tmain.c tadd.c   # rc=0
file tadd.elf   # ELF 32-bit LSB executable, ARM, statically linked
$BIN/arm-none-eabi-objdump -d tadd.elf   # <add>: push {r7}; sub sp,#12; ... (real Thumb)
```

### The RUN blocker (honest; Plan R4 — an acceptable OWL outcome per C6)

**A real `thumbv7em-none-eabihf` RUN cannot be done on this host today.** The
ARM compiler + linker + newlib are all installed and proven (a statically-linked
Thumb ELF is produced). What is missing is an **emulator that can execute a
freestanding Cortex-M image**:

- `qemu-system-arm` (the tool that provides Cortex-M machines `mps2-an385` /
  `lm3s6965evb` + semihosting) is **not packaged** for Amazon Linux 2 and is not
  in any enabled or disabled yum repo. Only `qemu-system-aarch64` (64-bit ARM,
  wrong ISA for Cortex-M) and `qemu-system-x86` are available.
- `qemu-user-static` ships **no 32-bit `qemu-arm`** (only aarch64/i386/x86_64),
  and user-mode qemu runs *Linux* ELFs, not a bare-metal Cortex-M image, in any
  case (`qemu-aarch64-static tadd.elf` → "Invalid ELF image for this
  architecture").

**Smallest next step to unblock:** obtain a `qemu-system-arm` ≥ 4.0 (for a
Cortex-M machine + `-semihosting`) — either a prebuilt static binary from a
source reachable here, or build qemu from source configured
`--target-list=arm-softmmu` (heavy: hours, autotools/glib deps). Alternatively,
reach a real OWL/Daisy board for an on-device render. Until then Task 4.3 (the
ARM parity number) is **blocked-on-run**, which is an explicitly acceptable,
honest OWL outcome (Plan R4 / charter C6). Faking a thumb SNR or passing a
native/wasm rebuild off as an ARM run is forbidden.
