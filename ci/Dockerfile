# pdlang pinned build container (cycle 29, BACKLOG B6 part 1, Plan D55/D56).
#
# WHY: the AL2 dev host has glibc 2.26, which is what pinned pdlang to LLVM 11.1 /
# inkwell 0.4 / wasi-sdk-12 / ARM GNU 10.3 / wasmtime 13. This image carries the
# whole toolchain at recent, EXACT versions; every download is sha256-verified
# (each digest below was checked against the digest GitHub / static.rust-lang.org
# publish for the asset), apt packages are exact-version pinned (apt verifies
# them against the signed archive index), and the base image is pinned BY DIGEST.
#
# Build + enter: see ci/container.sh and ci/README.md. Do not build by hand with a
# different tag; container.sh records the resulting image ID in its output.
#
# hvcc itself is NOT baked in: the oracle checkout
# (../owl-hvcc-migration/upstream/hvcc, v0.17.3) is bind-mounted at the SAME
# absolute path at run time and put on the venv's sys.path by a .pth file --
# exactly how the host venv does it (hvcc.pth), so the oracle source is the
# host's, unchanged. Only hvcc's Python dependencies are installed here, pinned
# with --require-hashes to the versions in the host venv.

FROM ubuntu:24.04@sha256:24737cef17f4e22b1977df7d9a05e77c4e28b7da5b8911f8d8ccda136bf3573c

ARG DEBIAN_FRONTEND=noninteractive
ARG HVCC_SRC=/work/crew/workspace/owl-hvcc-migration/upstream/hvcc

# ---- tool versions + sha256 (single source of truth; mirrored in docs/TOOLCHAIN.md)
ARG LLVM_VER=23.1.4
ARG LLVM_SHA256=25d814fda50d5fb0084b42be09605d8b1595d49d5e2e03a3345d7e112ff6f9f3
ARG RUST_VER=1.99.1
ARG RUST_SHA256=231fcae47ee950621374725b5fc3b5441d2fbda2955ac45dd7dc816d8876cfe7
ARG WASI_SDK_VER=34.0
ARG WASI_SDK_SHA256=b761e3a0721dbae9c09a0059e5fdb2bf917d1b4a8a7b430fb3b5aafb0984b2c4
ARG WASMTIME_VER=50.0.0
ARG WASMTIME_SHA256=77c19ee0437991f9ac7837b9c269d9c7076744f85dad263fea5214cc2723c7ff
ARG ARM_GNU_VER=15.2.1-1.1
ARG ARM_GNU_SHA256=da6a49ad4003944b823c6c93702a8787c922ab34bd7e918ec0eaf6933a9b1ff6

# ---- OS packages: exact versions (Ubuntu 24.04 "noble" archive, 2026-10-28) ----
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      ca-certificates=20260816ubuntu0.24.04.1 \
      curl=8.5.0-2ubuntu10.16 \
      xz-utils=5.6.1+really5.4.5-1ubuntu0.4 \
      zstd=1.5.5+dfsg2-2build1.1 \
      gcc-13=13.3.0-6ubuntu2~24.04.1 \
      g++-13=13.3.0-6ubuntu2~24.04.1 \
      libc6-dev=2.39-0ubuntu8.9 \
      binutils=2.42-4ubuntu2.10 \
      make=4.3-4.1build2 \
      python3.12=3.12.3-1ubuntu0.17 \
      python3.12-venv=3.12.3-1ubuntu0.17 \
      libffi-dev=3.4.6-1build1 \
      libzstd-dev=1.5.5+dfsg2-2build1.1 \
      zlib1g-dev=1:1.3.dfsg-3.1ubuntu2.3 \
      libxml2-dev=2.9.14+dfsg-1.3ubuntu3.10 \
      libncurses-dev=6.4+20240113-1ubuntu2.2 \
      git=1:2.43.0-1ubuntu7.4 \
      file=1:5.45-3build1 \
 && ln -s /usr/bin/gcc-13 /usr/local/bin/gcc \
 && ln -s /usr/bin/g++-13 /usr/local/bin/g++ \
 && ln -s /usr/bin/gcc-13 /usr/local/bin/cc \
 && ln -s /usr/bin/g++-13 /usr/local/bin/c++ \
 && ln -s /usr/bin/python3.12 /usr/local/bin/python3 \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/dl

# ---- LLVM (official release tarball: llvm-config + static libs + clang/lld) ----
RUN curl -sSfL -o llvm.tar.xz \
      https://github.com/llvm/llvm-project/releases/download/llvmorg-${LLVM_VER}/LLVM-${LLVM_VER}-Linux-X64.tar.xz \
 && echo "${LLVM_SHA256}  llvm.tar.xz" | sha256sum -c - \
 && mkdir /opt/llvm && tar xJf llvm.tar.xz -C /opt/llvm --strip-components=1 \
 && rm llvm.tar.xz

# ---- Rust (standalone installer, pinned; includes rustfmt + clippy) -----------
RUN curl -sSfL -o rust.tar.xz \
      https://static.rust-lang.org/dist/rust-${RUST_VER}-x86_64-unknown-linux-gnu.tar.xz \
 && echo "${RUST_SHA256}  rust.tar.xz" | sha256sum -c - \
 && tar xJf rust.tar.xz \
 && ./rust-${RUST_VER}-x86_64-unknown-linux-gnu/install.sh --prefix=/opt/rust \
      --components=rustc,cargo,rust-std-x86_64-unknown-linux-gnu,rustfmt-preview,clippy-preview \
 && rm -rf rust.tar.xz rust-${RUST_VER}-x86_64-unknown-linux-gnu

# ---- wasi-sdk (clang driver + wasm-ld + wasi-libc sysroot) ---------------------
RUN curl -sSfL -o wasi.tar.gz \
      https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-${WASI_SDK_VER%%.*}/wasi-sdk-${WASI_SDK_VER}-x86_64-linux.tar.gz \
 && echo "${WASI_SDK_SHA256}  wasi.tar.gz" | sha256sum -c - \
 && mkdir /opt/wasi-sdk && tar xzf wasi.tar.gz -C /opt/wasi-sdk --strip-components=1 \
 && rm wasi.tar.gz

# ---- wasmtime CLI --------------------------------------------------------------
RUN curl -sSfL -o wasmtime.tar.xz \
      https://github.com/bytecodealliance/wasmtime/releases/download/v${WASMTIME_VER}/wasmtime-v${WASMTIME_VER}-x86_64-linux.tar.xz \
 && echo "${WASMTIME_SHA256}  wasmtime.tar.xz" | sha256sum -c - \
 && mkdir /opt/wasmtime && tar xJf wasmtime.tar.xz -C /opt/wasmtime --strip-components=1 \
 && rm wasmtime.tar.xz

# ---- ARM GNU bare-metal toolchain (xPack arm-none-eabi-gcc) --------------------
RUN curl -sSfL -o arm.tar.gz \
      https://github.com/xpack-dev-tools/arm-none-eabi-gcc-xpack/releases/download/v${ARM_GNU_VER}/xpack-arm-none-eabi-gcc-${ARM_GNU_VER}-linux-x64.tar.gz \
 && echo "${ARM_GNU_SHA256}  arm.tar.gz" | sha256sum -c - \
 && mkdir /opt/arm-gnu && tar xzf arm.tar.gz -C /opt/arm-gnu --strip-components=1 \
 && rm arm.tar.gz

# ---- hvcc oracle venv (deps pinned by hash = the host venv's versions) ---------
RUN printf '%s\n' \
  'Arpeggio==2.0.3 --hash=sha256:9374d9c531b62018b787635f37fd81c9a6ee69ef2d28c5db3cd18791b1f7db2f' \
  'annotated-types==0.8.0 --hash=sha256:f072f4d804ea359e4eaf198b1af7a8b0943881a87f31bb764f8bf219bb9419e0' \
  'Jinja2==3.1.6 --hash=sha256:85ece4451f492d0c13c5dd7c13a64681a86afae63a5f347908daf103ce6d2f67' \
  'MarkupSafe==3.0.4 --hash=sha256:8e124f974786f831d6043728e38296969d3579db8896fe004682f5758e613581' \
  'pydantic==2.14.1 --hash=sha256:9195d967ec791692a04438115466764fb8b9a27b31f14a760437694f40d6b454' \
  'pydantic_core==2.50.1 --hash=sha256:93ba4e9d8210d941c200431a56b2c0400b131865947903937ed3ec5404307d2e' \
  'pydantic-extra-types==2.11.1 --hash=sha256:1722ea2bddae5628ace25f2aa685b69978ef533123e5638cfbddb999e0100ec1' \
  'typing_extensions==4.16.0 --hash=sha256:481caa481374e813c1b176ada14e97f1f67a4539ce9cfeb3f350d78d6370c2e8' \
  'typing-inspection==0.4.4 --hash=sha256:65b8397ba37ccbce054456aaccddfc91e6e3083c92824df348d96ca832f3f147' \
  > /opt/dl/hvcc-requirements.txt \
 && python3.12 -m venv /opt/hvcc-venv \
 && /opt/hvcc-venv/bin/pip install --no-cache-dir --no-deps --only-binary=:all: \
      --require-hashes -r /opt/dl/hvcc-requirements.txt \
 && echo "${HVCC_SRC}" > /opt/hvcc-venv/lib/python3.12/site-packages/hvcc.pth

# ---- environment ----------------------------------------------------------------
ENV PATH=/opt/rust/bin:/opt/llvm/bin:/opt/arm-gnu/bin:/opt/wasmtime:/usr/local/bin:/usr/bin:/bin \
    LLVM_SYS_231_PREFIX=/opt/llvm \
    PDLANG_CONTAINER=1 \
    PDLANG_HVCC_PY=/opt/hvcc-venv/bin/python \
    WASI_SDK=/opt/wasi-sdk \
    WASMTIME=/opt/wasmtime/wasmtime \
    ARM_GNU_BIN=/opt/arm-gnu/bin \
    CC=gcc CXX=g++

LABEL org.opencontainers.image.title="pdlang-ci" \
      pdlang.llvm="${LLVM_VER}" pdlang.rust="${RUST_VER}" pdlang.wasi-sdk="${WASI_SDK_VER}" \
      pdlang.wasmtime="${WASMTIME_VER}" pdlang.arm-gnu="${ARM_GNU_VER}" pdlang.gcc="13.3.0" \
      pdlang.python="3.12.3"
WORKDIR /
