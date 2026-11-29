#!/bin/sh
# Build the pdlang compiler itself as a wasm32 module for a browser-class engine (a research spike,
# docs/RESEARCH-wasm-compiler.md). Host target: wasm32-unknown-emscripten (emsdk in the image): LLVM 23.1.4's
# Support library builds for Emscripten (`__EMSCRIPTEN__`, CMake's Emscripten platform) but has no WASI port.
# Nothing here touches the native build, ci/ or the pinned image: every download and build tree is under
# $SCRATCH_DIR/wasmc, and the source changes live in pdlang-wasm.patch, applied to a scratch copy of the tree.
#
#   sh research/wasm-compiler/build.sh all       # every stage below, in order (host)
#   sh research/wasm-compiler/build.sh fetch     # host: download LLVM 23.1.4 source, CMake, Rust's emscripten std (sha256-checked)
#   sh research/wasm-compiler/build.sh image     # host: docker build of the Dockerfile stage beside this script -> pdlang-wasmc:spike
#   sh research/wasm-compiler/build.sh tree      # host: `git archive HEAD` of the worktree into scratch, pdlang-wasm.patch applied
#   sh research/wasm-compiler/build.sh llvm      # container: configure and build LLVM's libraries for wasm32 (WebAssembly backend only)
#   sh research/wasm-compiler/build.sh pdlang    # container: cargo build --target wasm32-unknown-emscripten -> $W/out/pdlang.{js,wasm}
#
# The container stages run in pdlang-wasmc:spike (`PDLANG_IMAGE=pdlang-wasmc:spike ci/container.sh run ...`, which
# `all` does). Knobs: SCRATCH_DIR (required), WASMC_JOBS (parallel make jobs, default 8),
# WASMC_STACK_MB (the module's stack, which the control simulation runs on: default 128),
# WASMC_OVERFLOW_CHECKS=1 (`pdlang` stage: a build with Rust's overflow checks on, into $W/out-ovf).
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
: "${SCRATCH_DIR:?set SCRATCH_DIR}"
W=$SCRATCH_DIR/wasmc
DL=$W/dl
JOBS=${WASMC_JOBS:-8}
STACK_MB=${WASMC_STACK_MB:-128}
IMAGE=pdlang-wasmc:spike
TRIPLE=wasm32-unknown-emscripten

LLVM_VER=23.1.4
LLVM_TAR=llvm-project-$LLVM_VER.src.tar.xz
LLVM_URL=https://github.com/llvm/llvm-project/releases/download/llvmorg-$LLVM_VER/$LLVM_TAR
LLVM_SHA=819ecf7351f1a66f76b2d701d8942faaf5faeb324cb90c9d5b090de142434bb2
CMAKE_TAR=cmake-4.5.1-linux-x86_64.tar.gz
CMAKE_URL=https://github.com/Kitware/CMake/releases/download/v4.5.1/$CMAKE_TAR
CMAKE_SHA=83b71181fb62b4fe8f26067a9321448572e7a43bd04ff6c7f54a24c33698f16d
RSTD_TAR=rust-std-1.99.1-$TRIPLE.tar.xz
RSTD_URL=https://static.rust-lang.org/dist/$RSTD_TAR
RSTD_SHA=1797fc9e45d1a8fe819573e9d002fd9f3d4e680d3cfc4bb49af43cebd3096e90

LLVM_SRC=$W/src/llvm-project-$LLVM_VER.src
LLVM_BUILD=$W/llvm-build
FAKE=$W/fake-llvm
TREE=$W/pdlang-src
EMSCRIPTEN=/opt/emsdk/upstream/emscripten
# The LLVM components the compiler links (llvm-config component names; their closure comes from the image's
# native llvm-config, which has the same component graph). executionengine: inkwell's Module drop names
# LLVMDisposeExecutionEngine (the compiler never makes an engine, but the symbol must resolve).
COMPONENTS="core analysis bitreader bitwriter irreader linker passes target mc object asmparser webassembly executionengine"

fetch_one() { # url file sha
  if [ -f "$DL/$2" ] && echo "$3  $DL/$2" | sha256sum -c - >/dev/null 2>&1; then
    echo "fetch: $2 ok (cached)"; return 0
  fi
  curl -fsSL -o "$DL/$2.part" "$1"
  echo "$3  $DL/$2.part" | sha256sum -c -
  mv "$DL/$2.part" "$DL/$2"
}

stage_fetch() {
  mkdir -p "$DL"
  fetch_one "$LLVM_URL" "$LLVM_TAR" "$LLVM_SHA"
  fetch_one "$CMAKE_URL" "$CMAKE_TAR" "$CMAKE_SHA"
  fetch_one "$RSTD_URL" "$RSTD_TAR" "$RSTD_SHA"
}

stage_image() {
  ctx=$W/image-ctx
  rm -rf "$ctx"; mkdir -p "$ctx"
  cp "$HERE/Dockerfile" "$DL/$CMAKE_TAR" "$DL/$RSTD_TAR" "$ctx/"
  docker build -t "$IMAGE" "$ctx"
}

stage_tree() {
  rm -rf "$TREE"; mkdir -p "$TREE"
  git -C "$ROOT" archive HEAD | tar -x -C "$TREE"
  (cd "$TREE" && git apply --check "$HERE/pdlang-wasm.patch" && git apply "$HERE/pdlang-wasm.patch")
  echo "tree: $TREE (HEAD $(git -C "$ROOT" rev-parse --short HEAD) + pdlang-wasm.patch)"
}

# emcc's library cache, copied out of the image once so that a library emcc builds on first use persists.
em_cache() {
  if [ ! -d "$W/emcache" ]; then cp -r "$EMSCRIPTEN/cache" "$W/emcache"; fi
  export EM_CACHE="$W/emcache"
}

stage_llvm() {
  em_cache
  if [ ! -d "$LLVM_SRC" ]; then
    mkdir -p "$W/src"
    tar -C "$W/src" -xJf "$DL/$LLVM_TAR"
  fi
  cmake -S "$LLVM_SRC/llvm" -B "$LLVM_BUILD" -G "Unix Makefiles" \
    -DCMAKE_TOOLCHAIN_FILE=$EMSCRIPTEN/cmake/Modules/Platform/Emscripten.cmake \
    -DCMAKE_BUILD_TYPE=MinSizeRel \
    -DLLVM_HOST_TRIPLE=$TRIPLE -DLLVM_DEFAULT_TARGET_TRIPLE=wasm32-unknown-unknown \
    -DLLVM_TARGETS_TO_BUILD=WebAssembly -DLLVM_ENABLE_PROJECTS= \
    -DLLVM_TABLEGEN=/opt/llvm/bin/llvm-tblgen -DLLVM_HEADERS_TABLEGEN=/opt/llvm/bin/llvm-tblgen \
    -DLLVM_NATIVE_TOOL_DIR=/opt/llvm/bin \
    -DLLVM_ENABLE_THREADS=OFF -DLLVM_ENABLE_ASSERTIONS=OFF -DLLVM_ENABLE_PIC=OFF -DLLVM_ENABLE_PLUGINS=OFF \
    -DLLVM_ENABLE_BACKTRACES=OFF -DLLVM_ENABLE_CRASH_OVERRIDES=OFF -DLLVM_ENABLE_UNWIND_TABLES=OFF \
    -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_TERMINFO=OFF \
    -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF -DLLVM_ENABLE_CURL=OFF -DLLVM_ENABLE_HTTPLIB=OFF \
    -DLLVM_INCLUDE_TOOLS=OFF -DLLVM_BUILD_TOOLS=OFF -DLLVM_INCLUDE_UTILS=OFF -DLLVM_BUILD_UTILS=OFF \
    -DLLVM_INCLUDE_TESTS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_DOCS=OFF \
    -DLLVM_INCLUDE_RUNTIMES=OFF -DLLVM_BUILD_LLVM_DYLIB=OFF -DLLVM_LINK_LLVM_DYLIB=OFF
  # shellcheck disable=SC2086
  libs=$(/opt/llvm/bin/llvm-config --libnames $COMPONENTS)
  targets=$(echo "$libs" | tr ' ' '\n' | sed -n 's/^lib\(LLVM.*\)\.a$/\1/p' | tr '\n' ' ')
  echo "llvm: make targets: $targets"
  # shellcheck disable=SC2086
  make -C "$LLVM_BUILD" -j"$JOBS" $targets
  # The llvm-config llvm-sys's build script queries (--version, --cflags, --libdir, --libnames, --system-libs):
  # it reports the wasm32 build's headers and the libraries just built, in llvm-config's dependency order.
  mkdir -p "$FAKE/bin"
  {
    echo '#!/bin/sh'
    echo '# Generated by research/wasm-compiler/build.sh: llvm-config for the wasm32 LLVM build.'
    echo 'case "$*" in'
    echo "  --version) echo $LLVM_VER ;;"
    echo "  --cflags) echo '-I$LLVM_SRC/llvm/include -I$LLVM_BUILD/include -D__STDC_CONSTANT_MACROS -D__STDC_FORMAT_MACROS -D__STDC_LIMIT_MACROS' ;;"
    echo "  --libdir) echo $LLVM_BUILD/lib ;;"
    echo "  --build-mode) echo MinSizeRel ;;"
    echo "  '--libnames --link-static') echo '$libs' ;;"
    echo "  '--system-libs --link-static') echo '' ;;"
    echo '  *) echo "fake llvm-config: unsupported query: $*" >&2; exit 1 ;;'
    echo 'esac'
  } > "$FAKE/bin/llvm-config"
  chmod +x "$FAKE/bin/llvm-config"
  du -sh "$LLVM_BUILD/lib"
}

stage_pdlang() {
  em_cache
  export LLVM_SYS_231_PREFIX="$FAKE"
  export CXXSTDLIB=c++
  export CC_wasm32_unknown_emscripten=$EMSCRIPTEN/emcc
  export CXX_wasm32_unknown_emscripten=$EMSCRIPTEN/em++
  export AR_wasm32_unknown_emscripten=$EMSCRIPTEN/emar
  # em++, not emcc: the link needs libc++abi (LLVM's C++ runtime: __cxa_guard_*, __cxa_pure_virtual).
  export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER=$EMSCRIPTEN/em++
  export CARGO_TARGET_DIR=$W/target
  # emcc links: a factory function (createPdlang) for node and the web, main not run at load
  # (the runner calls the exported pdlang_run per compile: pdlang-wasm.patch, src/main.rs), an in-memory
  # file system (FS) the page fills, and a
  # stack big enough for the control simulation, which runs on it (pdlang-wasm.patch).
  init_mb=$((STACK_MB + 64))
  export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS="-C link-arg=-sSTACK_SIZE=${STACK_MB}MB \
-C link-arg=-sINITIAL_MEMORY=${init_mb}MB -C link-arg=-sALLOW_MEMORY_GROWTH=1 -C link-arg=-sMAXIMUM_MEMORY=4GB \
-C link-arg=-sMODULARIZE=1 -C link-arg=-sEXPORT_NAME=createPdlang -C link-arg=-sENVIRONMENT=node,web \
-C link-arg=-sINVOKE_RUN=0 -C link-arg=-sEXIT_RUNTIME=0 -C link-arg=-sFORCE_FILESYSTEM=1 \
-C link-arg=-sEXPORTED_FUNCTIONS=_main,_pdlang_run,_malloc,_free \
-C link-arg=-sEXPORTED_RUNTIME_METHODS=callMain,FS,stringToNewUTF8,setValue -C link-arg=-Oz"
  out=$W/out
  if [ "${WASMC_OVERFLOW_CHECKS:-0}" = 1 ]; then
    # A diagnostic build: integer overflow panics (with its source line) instead of wrapping.
    export CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true
    export CARGO_TARGET_DIR=$W/target-ovf
    out=$W/out-ovf
  fi
  (cd "$TREE" && cargo build --release --locked --target $TRIPLE --bin pdlang)
  mkdir -p "$out"
  cp "$CARGO_TARGET_DIR/$TRIPLE/release/pdlang.js" "$CARGO_TARGET_DIR/$TRIPLE/release/pdlang.wasm" "$out/"
  ls -l "$out"
}

in_image() { # stage
  (cd "$ROOT" && PDLANG_IMAGE=$IMAGE PDLANG_REFCACHE=off ci/container.sh run sh "$HERE/build.sh" "$1")
}

case "${1:-}" in
  fetch) stage_fetch ;;
  image) stage_image ;;
  tree) stage_tree ;;
  llvm) stage_llvm ;;
  pdlang) stage_pdlang ;;
  all)
    stage_fetch
    stage_image
    stage_tree
    in_image llvm
    in_image pdlang ;;
  *) echo "usage: $0 all|fetch|image|tree|llvm|pdlang" >&2; exit 2 ;;
esac
