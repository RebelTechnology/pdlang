# The wasm-compiler spike's build image: the pinned CI image plus what a wasm32-unknown-emscripten build of
# the compiler needs and the image lacks (research/wasm-compiler/build.sh `image` builds it as pdlang-wasmc:spike,
# from a context holding the two sha256-checked downloads below; it never rebuilds or retags pdlang-ci:c32).
FROM pdlang-ci:c32
# Rust's std for wasm32-unknown-emscripten, the same release as the image's toolchain (1.99.1), beside the host std.
COPY rust-std-1.99.1-wasm32-unknown-emscripten.tar.xz /tmp/
RUN tar -C /tmp -xJf /tmp/rust-std-1.99.1-wasm32-unknown-emscripten.tar.xz \
 && /tmp/rust-std-1.99.1-wasm32-unknown-emscripten/install.sh --prefix=/opt/rust --disable-ldconfig \
 && rm -rf /tmp/rust-std-1.99.1-wasm32-unknown-emscripten*
# CMake, to configure LLVM's cross build (the image has none; make is already there).
COPY cmake-4.5.1-linux-x86_64.tar.gz /tmp/
RUN tar -C /opt -xzf /tmp/cmake-4.5.1-linux-x86_64.tar.gz \
 && ln -s /opt/cmake-4.5.1-linux-x86_64/bin/cmake /usr/local/bin/cmake \
 && rm /tmp/cmake-4.5.1-linux-x86_64.tar.gz
