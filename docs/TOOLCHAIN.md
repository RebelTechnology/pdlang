# pdlang — Toolchain Ground Truth

**Current toolchain (cycle 29, BACKLOG B6 part 1, Plan D55/D56): a pinned build container.**
Every build, test, parity render and benchmark runs INSIDE the image built from
[`ci/Dockerfile`](../ci/Dockerfile) by [`ci/container.sh`](../ci/container.sh).
The AL2 host's glibc 2.26 is what forced the old LLVM-11-era pins (below); the
container removes that constraint. Every version here was printed by the tool
itself inside the image (`ci/run.sh` prints them at the start of every tier;
evidence `harness/evidence/toolchain-cycle29.txt`).

## Pins (exact version + checksum/digest)

| Tool | Version | Source + checksum (sha256, verified in the Dockerfile; equal to the digest GitHub / static.rust-lang.org publish) |
|---|---|---|
| base image | Ubuntu 24.04.5 LTS (noble) | `ubuntu:24.04@sha256:24737cef17f4e22b1977df7d9a05e77c4e28b7da5b8911f8d8ccda136bf3573c` |
| **LLVM** (llvm-config, static libs, clang, lld, llvm-objdump/readelf) | **23.1.4** | `LLVM-23.1.4-Linux-X64.tar.xz` (github.com/llvm/llvm-project release) `25d814fda50d5fb0084b42be09605d8b1595d49d5e2e03a3345d7e112ff6f9f3`; prefix `/opt/llvm`, `LLVM_SYS_231_PREFIX=/opt/llvm` |
| **inkwell** | **=0.11.0**, feature **`llvm23-1`** | crates.io (Cargo.lock checksum); pulls `llvm-sys 231.0.1`, `inkwell_internals 0.16.0`. 0.11.0 is the newest published inkwell; `llvm23-1` is its newest LLVM feature. |
| **Rust** (rustc, cargo, rustfmt, clippy) | **1.99.1** (rustfmt 1.10.0, clippy 0.1.99) | `rust-1.99.1-x86_64-unknown-linux-gnu.tar.xz` standalone installer `231fcae47ee950621374725b5fc3b5441d2fbda2955ac45dd7dc816d8876cfe7`; `/opt/rust`. `src/rust-toolchain.toml` pins the same channel for rustup users. |
| **wasi-sdk** (clang driver, wasm-ld, wasi-libc sysroot) | **34.0** (clang/LLD 23.1.0, wasi-libc `2e6fb9d8ee0c`) | `wasi-sdk-34.0-x86_64-linux.tar.gz` `b761e3a0721dbae9c09a0059e5fdb2bf917d1b4a8a7b430fb3b5aafb0984b2c4`; `/opt/wasi-sdk`; link target `--target=wasm32-wasip1` (the old `wasm32-wasi` name is superseded) |
| **wasmtime** CLI | **50.0.0** (ebe5e8df1 2026-10-20) | `wasmtime-v50.0.0-x86_64-linux.tar.xz` `77c19ee0437991f9ac7837b9c269d9c7076744f85dad263fea5214cc2723c7ff`; `/opt/wasmtime/wasmtime` |
| **ARM GNU** (arm-none-eabi-gcc/ld/objdump/readelf, newlib multilibs) | **xPack 15.2.1-1.1** (gcc 15.2.1 20251203, GNU ld 2.45.1) | `xpack-arm-none-eabi-gcc-15.2.1-1.1-linux-x64.tar.gz` `da6a49ad4003944b823c6c93702a8787c922ab34bd7e918ec0eaf6933a9b1ff6`; `/opt/arm-gnu/bin` (`ARM_GNU_BIN`) |
| gcc / g++ (hvcc oracle renders, native shims, bench) | **13.3.0** (`gcc-13`/`g++-13` = `13.3.0-6ubuntu2~24.04.1`) | Ubuntu apt, exact version pinned (apt verifies against the signed archive index) |
| Python (harness + hvcc venv) | **3.12.3** (`python3.12` `3.12.3-1ubuntu0.17`) | Ubuntu apt, exact version |
| hvcc Python deps (venv `/opt/hvcc-venv`) | Arpeggio 2.0.3, annotated-types 0.8.0, Jinja2 3.1.6, MarkupSafe 3.0.4, pydantic 2.14.1, pydantic_core 2.50.1, pydantic-extra-types 2.11.1, typing_extensions 4.16.0, typing-inspection 0.4.4 | PyPI wheels, `pip --require-hashes` (sha256 per wheel in the Dockerfile) — the SAME versions as the host venv |
| **hvcc** (the oracle) | **v0.17.3** (`../owl-hvcc-migration/upstream/hvcc`) | NOT copied into the image: bind-mounted read-only at its host path and put on the venv path by `hvcc.pth`, exactly as the host venv does. `PDLANG_HVCC_PY=/opt/hvcc-venv/bin/python` tells `harness.py` which interpreter to use. |
| other apt (exact versions) | ca-certificates 20260816ubuntu0.24.04.1, curl 8.5.0-2ubuntu10.16, xz-utils 5.6.1+really5.4.5-1ubuntu0.4, zstd / libzstd-dev 1.5.5+dfsg2-2build1.1, libc6-dev 2.39-0ubuntu8.9, binutils 2.42-4ubuntu2.10, make 4.3-4.1build2, libffi-dev 3.4.6-1build1, zlib1g-dev 1:1.3.dfsg-3.1ubuntu2.3, libxml2-dev 2.9.14+dfsg-1.3ubuntu3.10, libncurses-dev 6.4+20240113-1ubuntu2.2, git 1:2.43.0-1ubuntu7.4, file 1:5.45-3build1 | `llvm-config --system-libs --link-static` = `-lrt -ldl -lm -lz libzstd.a -lxml2` |

**Image built (cycle 29):** tag `pdlang-ci:c29`, image ID
`sha256:6dd9a01fd50898ee5df62a2c0223625ba2a39a6d4e72c8a1cebf7339a378c0fc`
(15.4 GB, built 2026-10-28T09:16Z, 3 min 36 s from a cold cache). The image ID is
NOT bit-reproducible across rebuilds (layer timestamps); reproducibility is
carried by the pins above: every input is a digest/sha256 or an exact apt/PyPI
version, and a changed upstream artifact makes the build FAIL (sha256 mismatch /
version not found) rather than silently drift. Caveat: the apt pins resolve
against the live Ubuntu archive; when Ubuntu supersedes one of those versions the
build fails loudly and the pin must be bumped (snapshot.ubuntu.com was not usable
inside the build without a CA bundle first).

## How to build / enter / run

```
ci/container.sh build            # build + tag pdlang-ci:c29, prints the image ID
ci/container.sh shell            # interactive shell inside the image
ci/container.sh run <cmd> ...    # run one command inside it
ci/run.sh quick|full|bench       # THE gate entry point: re-execs itself inside the image
env -i HOME=$HOME PATH=/usr/bin:/bin KIROCREW_SCRATCH=<dir> bash ci/run.sh full   # fresh-shell reproduction
```

`ci/container.sh` bind-mounts, each at its SAME absolute host path: the repo /
worktree root (rw), the hvcc checkout (ro), and `$KIROCREW_SCRATCH` (rw; cargo
home, cargo target dir, HOME and every build/render). It runs as the HOST
uid:gid, so nothing in the tree or scratch becomes root-owned (checked: 0 files
not owned by the host user after a full run). Overrides: `PDLANG_IMAGE`,
`PDLANG_HVCC_SRC`, `KIROCREW_SCRATCH`.

## What the host still needs

Only `docker` (25.0.18 here; BuildKit/buildx 0.12.2) and `bash`, plus network
access to github.com, static.rust-lang.org, the Ubuntu archive, PyPI (image
build) and crates.io (first cargo build; cached under scratch afterwards). The
hvcc checkout must exist at `../owl-hvcc-migration/upstream/hvcc`. The host's
LLVM 11 / wasi-sdk-12 / ARM GNU 10.3 / wasmtime 13 installs are no longer used by
the gate (they remain on disk; `harness/wasm_candidate.sh` still falls back to
the host wasmtime v13 when run outside the container, for the cycle-29 w2 emcc
oracle).

## Target notes under LLVM 23

- **native x86-64:** `emit_native_object` still targets the HOST cpu name +
  features (`TargetMachine::get_host_cpu_name/_features`), so the native `.o` is
  machine-specific; CI compares it to the committed ref but does not gate on it
  (it is IDENTICAL on this host after the re-baseline — BACKLOG B4).
- **wasm32:** pdlang still emits `wasm32-unknown-unknown` objects itself; LLVM 23's
  generic wasm CPU enables bulk-memory(-opt), multivalue, mutable-globals,
  nontrapping-fptoint, reference-types, sign-ext, call-indirect-overlong by
  default (recorded as `!llvm.module.flags`). wasmtime 50 runs them. The
  correctly-rounded fma helper (`src/src/wasmfma.rs`, R20) is unchanged this
  cycle (its removal is B5, cycle 30).
- **thumbv7em:** `TargetMachine::normalize_triple("thumbv7em-none-eabihf")` now
  returns `thumbv7em-unknown-none-eabihf` (LLVM 11: `thumbv7em-none-unknown-eabihf`);
  the AAPCS-VFP hard-float attributes are unchanged (`Tag_ABI_VFP_args: VFP
  registers`, `Tag_FP_arch: VFPv4-D16`, `Tag_ABI_HardFP_use: SP only`). Link:
  `arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs <shim.c> <obj> -lm`.
  Still NO run path (no `qemu-system-arm`; D16) — the image does not add one.

---

## Superseded (LLVM 11 era, cycles 1–28) — kept for history

Old pins → new: system LLVM **11.1.0** (`/usr`, amzn2-core) → **23.1.4**;
`inkwell 0.4` `llvm11-0` / `llvm-sys 110.0.4` / `LLVM_SYS_110_PREFIX=/usr` →
`inkwell 0.11.0` `llvm23-1` / `llvm-sys 231.0.1` / `LLVM_SYS_231_PREFIX=/opt/llvm`;
wasi-sdk **12** (LLD 11) → **34.0** (LLD 23.1.0); wasmtime **13.0.0** → **50.0.0**;
ARM GNU xPack **10.3.1-2.3** → **15.2.1-1.1**; host gcc **7.3.1** → container gcc
**13.3.0**; hvcc venv Python 3.12.14 (host) → 3.12.3 (container, same hvcc deps);
Rust 1.99.1 (unchanged; now also rustfmt + clippy, which the gate runs as hard
steps). Why the old pins existed: the AL2 host's glibc 2.26 (wasi-sdk 16/20 and ARM
GNU 11.3's `ld` need GLIBC_2.27; yum only offered LLVM 11). The full LLVM-11-era
record (install commands, glibc analysis, the ARM run blocker) is in git:
`git show 8b9969b:docs/TOOLCHAIN.md`. The ARM RUN blocker (no `qemu-system-arm`,
D16) still stands.
