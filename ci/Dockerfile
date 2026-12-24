# pdlang pinned build container.
#
# WHY: the gate must not depend on the host's toolchain (the dev host's glibc 2.26 cannot run
# recent LLVM / wasi-sdk / ARM GNU / wasmtime releases). This image carries the whole toolchain at
# recent, EXACT versions; every download is sha256-verified (each digest below was checked against
# the digest GitHub / static.rust-lang.org publish for the asset), apt packages are exact-version
# pinned (apt verifies them against the signed archive index), and the base image is pinned BY DIGEST.
#
# Build + enter: see ci/container.sh and ci/README.md. Do not build by hand with a
# different tag; container.sh records the resulting image ID in its output.
#
# hvcc itself is NOT baked in: the oracle checkout (upstream hvcc, v0.17.3) is
# bind-mounted read-only at run time, and the venv's hvcc.pth puts the directory
# $PDLANG_HVCC_SRC names (ci/container.sh sets it to the mount) on sys.path at
# start-up, so the oracle source is the checkout's, unchanged, and no host path is
# baked into the image. Only hvcc's Python dependencies are installed here, pinned
# with --require-hashes to the versions in the host venv.

FROM ubuntu:24.04@sha256:24737cef17f4e22b1977df7d9a05e77c4e28b7da5b8911f8d8ccda136bf3573c

ARG DEBIAN_FRONTEND=noninteractive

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

# ---- OS packages: exact versions (Ubuntu 24.04 "noble" live archive, 2026-12-12) ----
# Each pin is the version the live noble / noble-updates / noble-security archive
# (the base image's own sources) served on that date (`apt-cache policy`). An -updates
# or -security index lists only a package's newest version, so when Ubuntu supersedes
# a pin, apt stops finding it and this layer fails, naming the package and version
# ("Version '...' for '...' was not found"); the pin is then bumped to the new
# candidate, never left floating. Packages these pull in as dependencies are not
# pinned (the versions installed are those of the archive on the build day).
# pytest: Ubuntu's python3-pytest, for the image's python3.12 (`python3 -m pytest`).
# perf: linux-tools-common's /usr/bin/perf is a wrapper that looks for a perf built for
# the running kernel and refuses any other (the gate host runs a non-Ubuntu kernel), so
# the versioned package's binary is put on PATH; it runs on any kernel.
ARG LINUX_TOOLS_ABI=6.8.0-155
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      ca-certificates=20261130ubuntu0.24.04.1 \
      curl=8.5.0-2ubuntu10.16 \
      xz-utils=5.6.1+really5.4.5-1ubuntu0.4 \
      zstd=1.5.5+dfsg2-2ubuntu0.1 \
      gcc-13=13.3.0-6ubuntu2~24.04.2 \
      g++-13=13.3.0-6ubuntu2~24.04.2 \
      libc6-dev=2.39-0ubuntu8.13 \
      binutils=2.42-4ubuntu2.11 \
      make=4.3-4.1build2 \
      python3.12=3.12.3-1ubuntu0.18 \
      python3.12-venv=3.12.3-1ubuntu0.18 \
      libffi-dev=3.4.6-1build1 \
      libzstd-dev=1.5.5+dfsg2-2ubuntu0.1 \
      zlib1g-dev=1:1.3.dfsg-3.1ubuntu2.3 \
      libxml2-dev=2.9.14+dfsg-1.3ubuntu3.10 \
      libncurses-dev=6.4+20240113-1ubuntu2.2 \
      git=1:2.43.0-1ubuntu7.5 \
      file=1:5.45-3build1 \
      python3-pytest=7.4.4-1 \
      python3-pluggy=1.4.0-1 \
      python3-iniconfig=1.1.1-2 \
      python3-packaging=24.0-1 \
      python3-exceptiongroup=1.2.0-1 \
      linux-tools-common=6.8.0-155.155 \
      linux-tools-${LINUX_TOOLS_ABI}=6.8.0-155.155 \
 && ln -s /usr/bin/gcc-13 /usr/local/bin/gcc \
 && ln -s /usr/bin/g++-13 /usr/local/bin/g++ \
 && ln -s /usr/bin/gcc-13 /usr/local/bin/cc \
 && ln -s /usr/bin/g++-13 /usr/local/bin/c++ \
 && ln -s /usr/bin/python3.12 /usr/local/bin/python3 \
 && ln -s /usr/lib/linux-tools-${LINUX_TOOLS_ABI}/perf /usr/local/bin/perf \
 && perf --version \
 && python3 -m pytest --version \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/dl

# ---- LLVM (official release tarball: llvm-config + static libs + clang/lld) ----
# llvm-config-23: llvm-sys tries it first, and under x86-64 emulation on an arm64 Mac a
# missing program spawns "successfully" with no output, which llvm-sys can't parse.
RUN curl -sSfL -o llvm.tar.xz \
      https://github.com/llvm/llvm-project/releases/download/llvmorg-${LLVM_VER}/LLVM-${LLVM_VER}-Linux-X64.tar.xz \
 && echo "${LLVM_SHA256}  llvm.tar.xz" | sha256sum -c - \
 && mkdir /opt/llvm && tar xJf llvm.tar.xz -C /opt/llvm --strip-components=1 \
 && rm llvm.tar.xz \
 && ln -s llvm-config /opt/llvm/bin/llvm-config-23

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

# ---- emscripten / emcc 6.0.13 (the compiler of the wasm oracle) ---------------
# Pinned exactly like owlprogram:develop's /opt/emsdk (emsdk commit 3565996, which
# maps 6.0.13 -> emscripten-releases eb13275), but WITHOUT `emsdk install` doing
# unchecked downloads: the emsdk checkout (GitHub archive of that commit), the
# release binaries (wasm-binaries.tar.xz: clang/lld/binaryen + emscripten + its
# PREBUILT sysroot cache) and node 24.19.0 are each fetched here and sha256-checked.
# The node digest equals nodejs.org's SHASUMS256.txt; the emsdk + release digests
# are the ones measured on first download (2026-10-28) -- the release tarball's
# clang-24, emcc.py and cache libc.a are byte-identical to owlprogram:develop's.
# Layout + .emscripten config are emsdk's own (`emsdk activate` writes the same),
# incl. emsdk's rewrite of emscripten-version.txt to "6.0.13" (the tarball ships
# "6.0.13-git"; emsdk.py install overwrites it for release builds).
# The cache is made writable by any uid (emcc takes a lock file in it even when it
# builds nothing), so the gate's host-uid container user can run emcc directly.
ARG EMSDK_COMMIT=35659964bc2762fffec0d257997fb61475f765b7
ARG EMSDK_SHA256=e3ef5e4a46753aecc700ec72f81abda6d0601a262c5afe2669323ce2721a22b8
ARG EMSCRIPTEN_VER=6.0.13
ARG EMSCRIPTEN_RELEASE=eb132757325583b787fe9414b09afea9442b72ad
ARG EMSCRIPTEN_SHA256=cda6801012ff3319a539111826ed02a9abd7eff135c2ef261c8941caf5a3763e
ARG EMSDK_NODE_VER=24.19.0
ARG EMSDK_NODE_SHA256=14b342e71204f811bde6153be8e04b62aef63c236fef92b55f9c83154b409647
RUN curl -sSfL -o emsdk.tar.gz \
      https://github.com/emscripten-core/emsdk/archive/${EMSDK_COMMIT}.tar.gz \
 && echo "${EMSDK_SHA256}  emsdk.tar.gz" | sha256sum -c - \
 && mkdir /opt/emsdk && tar xzf emsdk.tar.gz -C /opt/emsdk --strip-components=1 \
 && grep -q "\"${EMSCRIPTEN_VER}\": \"${EMSCRIPTEN_RELEASE}\"" /opt/emsdk/emscripten-releases-tags.json \
 && curl -sSfL -o em.tar.xz \
      https://storage.googleapis.com/webassembly/emscripten-releases-builds/linux/${EMSCRIPTEN_RELEASE}/wasm-binaries.tar.xz \
 && echo "${EMSCRIPTEN_SHA256}  em.tar.xz" | sha256sum -c - \
 && mkdir /opt/emsdk/upstream && tar xJf em.tar.xz -C /opt/emsdk/upstream --strip-components=1 \
 && curl -sSfL -o node.tar.xz \
      https://storage.googleapis.com/webassembly/emscripten-releases-builds/deps/node-v${EMSDK_NODE_VER}-linux-x64.tar.xz \
 && echo "${EMSDK_NODE_SHA256}  node.tar.xz" | sha256sum -c - \
 && mkdir -p /opt/emsdk/node/${EMSDK_NODE_VER}_64bit \
 && tar xJf node.tar.xz -C /opt/emsdk/node/${EMSDK_NODE_VER}_64bit --strip-components=1 \
 && printf '%s\n' \
      "NODE_JS = '\$CFGDIR/node/${EMSDK_NODE_VER}_64bit/bin/node'" \
      "LLVM_ROOT = '\$CFGDIR/upstream/bin'" \
      "BINARYEN_ROOT = '\$CFGDIR/upstream'" \
      "EMSCRIPTEN_ROOT = '\$CFGDIR/upstream/emscripten'" > /opt/emsdk/.emscripten \
 && echo "releases-${EMSCRIPTEN_RELEASE}-64bit" > /opt/emsdk/upstream/.emsdk_version \
 && printf '"%s"\n' "${EMSCRIPTEN_VER}" > /opt/emsdk/upstream/emscripten/emscripten-version.txt \
 && chmod -R a+rwX /opt/emsdk/upstream/emscripten/cache \
 && rm emsdk.tar.gz em.tar.xz node.tar.xz \
 && EM_CONFIG=/opt/emsdk/.emscripten /opt/emsdk/upstream/emscripten/emcc --version | head -1

# ---- libpd 0.16.1 = vanilla Pure Data 0.56-5 (the libpd / pdlang-mode reference) --
# libpd vendors pure-data as a git submodule, which GitHub's archive of a commit does
# not include, so the two pinned commits are fetched as separate archives and
# sha256-checked: libpd tag 0.16.1 and the pure-data commit its `pure-data` submodule
# points at (= pure-data tag 0.56-5). Built with libpd's own Makefile at its defaults
# (float32, Pd's -O3 -ffast-math flags, the `extra` objects), STATIC=true for
# /opt/libpd/lib/libpd.a; headers in /opt/libpd/include/libpd. The reference of every
# libpd / pdlang-mode leg (tests/tools/pdref.py, plibpd.py, fmpd.py, forms/vanilla.py, through
# tests/tools/pd_render_driver.c / pd_io_driver.c).
# The unpacked sources stay, unbuilt, in /opt/libpd-src (PDLANG_LIBPD_SRC; Pd's own
# tree in its pure-data/), which tests/tools/pd_src.sh prints in the image; the build
# runs in a copy.
ARG LIBPD_VER=0.16.1
ARG LIBPD_COMMIT=ba0dc63262901d658af8bbda5e619a60fa975e78
ARG LIBPD_SHA256=7432b9108d6741f8ca5fd786ce83ed391d92b5197e93fd3762a5e81ae663095d
ARG PD_VER=0.56-5
ARG PD_COMMIT=f009fd8d7b537e209e09898d487fdf1bf547da2b
ARG PD_SHA256=29ad07f1f13dd199e2ebcd3c486dca4c496e4874dd856c925dc3891e11e58267
RUN curl -sSfL -o libpd.tar.gz https://github.com/libpd/libpd/archive/${LIBPD_COMMIT}.tar.gz \
 && echo "${LIBPD_SHA256}  libpd.tar.gz" | sha256sum -c - \
 && curl -sSfL -o pd.tar.gz https://github.com/pure-data/pure-data/archive/${PD_COMMIT}.tar.gz \
 && echo "${PD_SHA256}  pd.tar.gz" | sha256sum -c - \
 && mkdir /opt/libpd-src && tar xzf libpd.tar.gz -C /opt/libpd-src --strip-components=1 \
 && tar xzf pd.tar.gz -C /opt/libpd-src/pure-data --strip-components=1 \
 && grep -q '#define PD_BUGFIX_VERSION 5' /opt/libpd-src/pure-data/src/m_pd.h \
 && cp -a /opt/libpd-src libpd-build \
 && make -C libpd-build -j"$(nproc)" STATIC=true libpd \
 && make -C libpd-build STATIC=true prefix=/opt/libpd install \
 && test -f /opt/libpd/lib/libpd.a && test -f /opt/libpd/include/libpd/z_libpd.h \
 && rm -rf libpd-build libpd.tar.gz pd.tar.gz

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
 && printf '%s\n' "import os, sys; p = os.environ.get('PDLANG_HVCC_SRC'); p and sys.path.append(p)" \
      > /opt/hvcc-venv/lib/python3.12/site-packages/hvcc.pth

# ---- environment ----------------------------------------------------------------
ENV PATH=/opt/rust/bin:/opt/llvm/bin:/opt/arm-gnu/bin:/opt/wasmtime:/usr/local/bin:/usr/bin:/bin \
    LLVM_SYS_231_PREFIX=/opt/llvm \
    PDLANG_CONTAINER=1 \
    PDLANG_HVCC_PY=/opt/hvcc-venv/bin/python \
    WASI_SDK=/opt/wasi-sdk \
    WASMTIME=/opt/wasmtime/wasmtime \
    ARM_GNU_BIN=/opt/arm-gnu/bin \
    EM_CONFIG=/opt/emsdk/.emscripten \
    EMCC=/opt/emsdk/upstream/emscripten/emcc \
    EMXX=/opt/emsdk/upstream/emscripten/em++ \
    PDLANG_LIBPD=/opt/libpd \
    PDLANG_LIBPD_SRC=/opt/libpd-src \
    CC=gcc CXX=g++

LABEL org.opencontainers.image.title="pdlang-ci" \
      pdlang.llvm="${LLVM_VER}" pdlang.rust="${RUST_VER}" pdlang.wasi-sdk="${WASI_SDK_VER}" \
      pdlang.wasmtime="${WASMTIME_VER}" pdlang.arm-gnu="${ARM_GNU_VER}" pdlang.gcc="13.3.0" \
      pdlang.python="3.12.3" pdlang.pytest="7.4.4" pdlang.perf="${LINUX_TOOLS_ABI}" \
      pdlang.emcc="${EMSCRIPTEN_VER}" pdlang.libpd="${LIBPD_VER}" pdlang.pd="${PD_VER}"
WORKDIR /
