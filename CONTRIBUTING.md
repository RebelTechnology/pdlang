# Contributing to pdlang

pdlang is a native, LLVM-backed compiler for Pure Data patches. This page is how
to build it, test it and get a change accepted. The user's view is in
[docs/USER-GUIDE.md](docs/USER-GUIDE.md).

## Layout

| Path | What it holds |
|---|---|
| `crates/`, `src/`, `Cargo.toml`, `rust-toolchain.toml` | The compiler, a Cargo workspace: the front end `crates/pdlang-front`, the control layer `crates/pdlang-control`, the lowering and object emit `crates/pdlang-codegen`, the command-line driver `crates/pdlang-driver`; the root crate (`src/`) is the `pdlang` binary and a library that re-exports them. Module map: [docs/DESIGN-modules.md](docs/DESIGN-modules.md). |
| `ci/` | The gates and tools, all run in the pinned build container. Details: [ci/README.md](ci/README.md). |
| `tests/` | The compliance test suite (its rows, patches, checks and oracles) and what the gate runs beside it: `tests/tools/` (the suite's tools, the parity harness against hvcc and vanilla Pd, its shims), `tests/corpus/` (the corpus and its probes), `tests/fixtures/` (what a runner or a self-test reads) and `tests/baselines/`. Details: [tests/README.md](tests/README.md). Measuring tools no gate or test runs are not here (`tests/tools/README.md`). |
| `examples/` | A C host program for a compiled patch; the user guide's commands are checked against it. |
| `devx/` | The developer-experience suite. |
| `docs/` | Design notes, the user guide, the object scoreboard (`STATUS.md`), the user's object list (`OBJECTS.md`). The backlog is not in this repository. |

## What you need

- **docker and bash.** Every build and test runs inside the image defined in
  `ci/Dockerfile` (LLVM, Rust, wasi-sdk, wasmtime, the ARM toolchain and emcc, at
  the versions in [docs/TOOLCHAIN.md](docs/TOOLCHAIN.md)). `ci/container.sh`
  builds it the first time it is needed.
- **A scratch directory**, named by `SCRATCH_DIR`. The scripts keep logs,
  the cargo target directory and build output there, never in the tree:

      export SCRATCH_DIR="$HOME/scratch/pdlang"

- **An hvcc checkout**, the reference compiler, named by `PDLANG_HVCC_SRC`
  (required).
- **A directory for the hvcc reference store**, named by `PDLANG_REFCACHE_DIR`
  (required unless `PDLANG_REFCACHE=off`); created when missing.
- **Optional corpora**: the OWL patch library (`PDLANG_PLIB_SRC`) and
  FascinationMachine (`PDLANG_FM_SRC`). Unset means not mounted; the tiers that
  need one say so and fail.

None of these has a default on the host; set them to your own copies.
`ci/container.sh` lists every setting at its top.

## Build

    ci/container.sh shell
    cargo build --release
    ./target/release/pdlang --version

The binary is built for the image: use it inside the container. A build outside
the container is possible but untested; the user guide lists what it needs.

The `pdlang` binary is the root crate's (`Cargo.toml` `[[bin]]`, `src/main.rs`),
which forwards to the driver library: `cargo build -p pdlang-driver` rebuilds the
library and leaves the binary as it was. Rebuild the binary with `cargo build`
(or `-p pdlang`) after a driver change.

`perf` is not in the image; the host's `perf` sees the container's processes, which
run under your own uid. Wrapping the container (`perf stat -- ci/container.sh run
...`) counts only the host's docker client. Attach to the process inside instead,
by its host pid, while it runs: `perf stat -p <pid>` (or `perf record -p <pid>`) on
the container's `sh -c '...'` counts the compiles it starts from then on, and on a
running `pdlang` (`pgrep -n -u "$(id -u)" -x pdlang`) that one compile.

### A crash's or a hang's stack

The image has no `gdb`, `perf`, `eu-stack` or `qemu-arm` (nor numpy), its `lldb`
does not start (`libpython3.14.so.1.0` is missing), and `ci/container.sh` adds no
`SYS_PTRACE`: no debugger runs inside the container. Two ways work:

- A running (hung or slow) `pdlang`: the host's `eu-stack -n 100000 -p <pid>`, the
  host pid as above. It attaches across the container (same uid) and prints each
  thread's frames; the `pdlang` frames are named (Rust's mangled names: the driver's
  `main_entry` thread joins the compile thread, whose frames show where the
  compiler is), the image's libc frames are bare addresses (the host does not see
  the container's libraries), and it exits 1 for those.
- A crash in an external through the externals runtime (`externals/extrt/extrt.c`, as the
  descriptor generator `tests/tools/ext_descgen.py` runs it): build the generator's
  driver `tests/tools/ext_descgen_driver.c`, the runtime and the external with
  AddressSanitizer, the flags `tests/tools/ext_descgen.py` `build_class` uses plus
  `-g -O1 -fsanitize=address -fno-omit-frame-pointer` on each compile and
  `-fsanitize=address` on the link, all inside the image (`ci/container.sh run sh
  <script>`, from the worktree root):

      SAN="-g -O1 -fsanitize=address -fno-omit-frame-pointer"
      cc -std=c99 $SAN -Wall -DEXTRT_DESCRIBE -I externals/include -c externals/extrt/extrt.c -o extrt.o
      cc $SAN -w -DPD -Dmalloc=pdlang_ext_malloc -Dcalloc=pdlang_ext_calloc -Drealloc=pdlang_ext_realloc \
        -Dfree=pdlang_ext_free -I externals/include -c <external.c> -o ext.o
      cc -std=c99 $SAN -Wall -I externals/include -DEXTRT_DESCRIBE "-DDRV_SETUPS=X(<name>_setup)" \
        -c tests/tools/ext_descgen_driver.c -o drv.o
      cc -fsanitize=address drv.o ext.o extrt.o -lm -o drv
      printf 'reset 48000 64 0\nsetup\nnew <class>\n' | ./drv

  (the driver's script commands: its header). A crash prints ASan's report with
  each frame's file and line, the external's, the runtime's and the driver's (an
  external that calls `gensym(NULL)` from its constructor: `#1 gensym
  externals/extrt/extrt.c:628`, `#2 <class>_new <external.c>:<line>`, `#3 call_new
  externals/extrt/extrt.c`, ..., `main tests/tools/ext_descgen_driver.c`).

## Test

Run these from the root of the checkout. Each prints a short summary and the path
of its full log under the scratch directory: read the log only where the summary
points.

| Command | What it runs | When |
|---|---|---|
| `ci/test.sh [filter...]` | `cargo test`, only failures and the result lines shown; several filters run the tests matching any of them in one cargo run; a filter that matches no test is an error (exit 4) | while you work |
| `ci/gate.sh quick` | fmt, clippy (`-D warnings`), the unit tests and the harness self-tests | before you hand a change in |
| `ci/gate.sh full` | quick, then builds for every target, the corpus sweep against hvcc, the control, MIDI and parameter vectors, the library gate and the user guide | the gate a change must pass |
| `ci/probe.sh <rows-file \| patch.pd>...` | pdlang against hvcc on just these patches, native and wasm | to check one case |
| `ci/gate.sh <tier>` | any other tier (`sweep`, `tests`, `plib`, `bench`, ...) | see [ci/README.md](ci/README.md) |

`ci/where.sh <object>` shows where a Pd object is handled: its scoreboard row,
source files, tests, corpus rows and docs.

## Rules for a change

- **The gates are the bar.** A change is done when `ci/gate.sh full` passes on it;
  a build you did not run or a test you did not execute is not done.
- **Parity is measured, never assumed.** pdlang's output is compared with hvcc's
  as an SNR cluster per target (at least 90 dB, seeds pinned), never bit for bit.
- **Gate inputs are committed; evidence is not.** A unit test's fixtures (probes,
  dumps, expected outputs only `cargo test` reads) live in its crate's
  `crates/<crate>/testdata/<topic>/`; a corpus probe goes under
  `tests/corpus/<entry>/`, what a gate leg's runner or a tool's self-test reads
  under `tests/fixtures/<topic>/`. Evidence (results, logs,
  measurements) goes outside the project tree, never committed, and is cited by
  path.
- **Keep the scoreboard true.** A change that moves an object's status edits its
  row in `docs/STATUS.md` (its maintenance protocol is at the end of the file), then
  regenerates the user's page:

      python3 tests/tools/gen_objects.py > docs/OBJECTS.md

  `ci/gate.sh full` fails when the two disagree.
- **Diagnostics are an interface.** Do not change the text of an existing error
  message unless the change says so; tests and users match on it.
- **No fast-math globally.** Fast-math is opt-in per kernel.
- **Formatting and lints:** `cargo fmt` and clippy with no warnings, both checked
  by the quick gate.
