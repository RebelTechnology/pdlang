# The pdlang compiler in a browser: a wasm32 build (spike)

Question (operator): can the pdlang compiler itself run in a browser, emitting wasm32 objects with only LLVM's
WebAssembly backend? The bar: the module (plus its JS glue) at most 15 MB compressed, and a 100-object patch compiled
in under 500 ms in a browser-class wasm engine (the median of several runs after a warm-up, download and instantiation
excluded and reported apart).

Answer: **yes on both numbers, but not yet a usable compiler.** The module is 7.2 MB with brotli (10.0 MB with
`gzip -9`), and it compiles the measured 101-box patch in a median 138 ms (pdlang mode) / 95 ms (hvcc mode) in Node's
V8, with an object byte-identical to the native compiler's. On the other patches measured, though, it emits wrong objects
or stops with an internal error, because the compiler assumes a 64-bit `usize` (section 5). That fix is a refactor of
the lowering's memo keys, and until it lands the wasm-hosted compiler cannot be trusted on patches that hold
abstractions or sub-patches.

Everything below was measured on pdlang `ed054a21` plus the spike's commits (no file under `crates/`, `src/`, `ci/`,
`harness/` or `tests/` changes). The logs are in the loop's evidence dir `.10km/evidence/cycle325-worker3-il4daomq/`
(`measure.log`, `objdiff.log`, `llvm-build.log`, `clean-build.log`).

## 1. Recipe

`research/wasm-compiler/` holds the build:

| File | What it is |
|---|---|
| `build.sh` | The stages: `fetch` (LLVM 23.1.4 source, CMake 4.5.1, Rust 1.99.1's `wasm32-unknown-emscripten` std, each sha256-checked), `image` (the `Dockerfile` stage, tagged `pdlang-wasmc:spike`), `tree` (`git archive HEAD` into scratch with `pdlang-wasm.patch` applied after a `git apply --check`), `llvm` and `pdlang` (both in the container); `all` runs them in order. Every download and build tree is in `$SCRATCH_DIR/wasmc`. |
| `Dockerfile` | `FROM pdlang-ci:c32` plus Rust's emscripten std (installed beside the host std in `/opt/rust`) and CMake. `pdlang-ci:c32` is not rebuilt or retagged. |
| `pdlang-wasm.patch` | Every source change the wasm build needs (section 3), applied only to the scratch copy. |
| `run.cjs` | The Node runner: it loads the module from bytes already in memory, writes the patch folder's `.pd` files into the in-memory file system, calls the exported `pdlang_run` per compile, and prints the times. |
| `measure.sh` | Runs the native and wasm-hosted compilers on each patch and mode, `cmp`s the objects, and prints the sizes. |
| `patch100.pd` (+ `rev1-final.pd`, `test-11-obj-bp.pd`) | The measured patch (section 4). |

```sh
export SCRATCH_DIR=<session>/scratch
sh research/wasm-compiler/build.sh all                       # 8 min 49 s from an empty scratch (clean-build.log)
ci/container.sh run sh research/wasm-compiler/measure.sh <native pdlang> $SCRATCH_DIR/measure 10
```

### Choices

- **Host: `wasm32-unknown-emscripten`, not `wasm32-wasip1`.** WASI was the first choice (wasi-sdk 34 is in the image),
  but LLVM 23.1.4 has no WASI port. Its Support library has no `__wasi__` case anywhere (`lib/Support/Unix/*.inc` call
  `getpid`, `sigaction`, `mmap`, `execve`, ...), and CMake stops at `HandleLLVMOptions.cmake:259`, "Unable to determine
  platform" (CMake's WASI platform sets neither `UNIX` nor `WIN32`). Emscripten is a POSIX target that LLVM already
  handles (`__EMSCRIPTEN__` in `Path.inc`, CMake's `Emscripten` platform sets `UNIX`). It also gives the page an
  in-memory file system and a JS factory without extra work. emcc 6.0.13 (the image's emsdk) builds both LLVM's C++
  and the Rust link. Rust's emscripten std links with `-fwasm-exceptions`.
- **LLVM:** the 23.1.4 source release, configured with Emscripten's CMake toolchain file: `CMAKE_BUILD_TYPE=MinSizeRel`,
  `LLVM_TARGETS_TO_BUILD=WebAssembly`, `LLVM_ENABLE_THREADS=OFF`, no tools / utils / tests / examples / benchmarks /
  docs, and no zlib, zstd, libxml2, terminfo, libedit, libpfm, curl, plugins or backtraces. Tablegen is the image's
  native `/opt/llvm/bin/llvm-tblgen` 23.1.4 (`LLVM_TABLEGEN`, `LLVM_HEADERS_TABLEGEN`, `LLVM_NATIVE_TOOL_DIR`). Only the
  libraries the compiler links are built: the image's native `llvm-config --libnames` closure of `core analysis
  bitreader bitwriter irreader linker passes target mc object asmparser webassembly executionengine` (64 archives,
  1.0 GB of `.a`). `executionengine` is there only because inkwell's `Module` drop names
  `LLVMDisposeExecutionEngine`; the compiler never makes an engine. With 8 jobs, configuring takes 72 s and the whole `build.sh all` from an
  empty scratch takes 8 min 49 s (the downloads, the LLVM libraries, then 1 min 30 s of cargo). That build's
  `pdlang.wasm` is 195 bytes larger than the measured one (25,970,034 bytes), because the scratch path is embedded in
  the panic locations of the dependency crates (`.../cargo_home/registry/src/.../inkwell-0.11.0/src/context.rs`).
- **llvm-sys:** it finds LLVM by running `$LLVM_SYS_231_PREFIX/bin/llvm-config`. A native `llvm-config` for the wasm
  build does not exist (with `LLVM_INCLUDE_TOOLS=OFF` LLVM does not build one, and one built for wasm would not run on
  the host), so `build.sh llvm` writes a small shell `llvm-config` that answers exactly what llvm-sys's build script
  asks: `--version`, `--cflags`, `--libdir`, `--libnames --link-static` (the archives above, in llvm-config's order),
  `--system-libs --link-static` (empty) and `--build-mode`. `CXXSTDLIB=c++` makes llvm-sys link emscripten's libc++.
  The link uses `em++`, because LLVM's objects need libc++abi.
- **Link (emcc):** `-Oz`, `-sMODULARIZE=1 -sEXPORT_NAME=createPdlang -sENVIRONMENT=node,web`, `-sINVOKE_RUN=0
  -sEXIT_RUNTIME=0`, `-sFORCE_FILESYSTEM=1`, exports `_main,_pdlang_run,_malloc,_free` and
  `callMain,FS,stringToNewUTF8,setValue`, `-sSTACK_SIZE=128MB -sINITIAL_MEMORY=192MB -sALLOW_MEMORY_GROWTH=1
  -sMAXIMUM_MEMORY=4GB`.
- **Engine:** Node 24.19.0 (V8 13.6), the emsdk's node in the image. No Chromium is on the host or in the image, so no
  browser was run. The compile runs in the same V8 a Chromium page uses, but not in a page.

## 2. Sizes

`pdlang.wasm` and `pdlang.js` as emcc writes them (`-Oz`: emcc runs binaryen's `wasm-opt` and strips the name
section). `gzip -9` is the image's gzip. Brotli is Node's zlib at quality 11 with a 2^24 window (`measure.sh`).

| File | Raw bytes | `gzip -9` | brotli q11 |
|---|---:|---:|---:|
| `pdlang.wasm` | 25,969,839 | 9,973,654 | 7,171,272 |
| `pdlang.js` (glue) | 68,928 | 18,934 | 16,986 |
| **total** | **26,038,767** | **9,992,588** | **7,188,258** |

Against the bar (15 MB compressed): **yes**, with 7.8 MB of headroom with brotli and 5.0 MB with gzip. For scale, the
native release binary is 145.8 MB, but it carries every LLVM backend. The planner's guess of 20-40 MB raw for a
WebAssembly-only MinSizeRel build holds (26.0 MB). How much of the module is the `-O2` mid-end and how much is the
backend was not measured (the module has no names section).

No linker was built. The wasm-hosted compiler returns the object (`pdlang -c`), and the page links it, or ships it as
it is. A `wasm-ld` (lld's wasm port, another large C++ program on the same LLVM libraries) would add an unmeasured
amount.

## 3. What the wasm build changes, cuts or stubs

`pdlang-wasm.patch` (applied to the scratch copy only):

| Where | Change | Why |
|---|---|---|
| `Cargo.toml` | inkwell feature `no-libffi-linking` | inkwell's build script links `-lffi` on every non-Windows target, but emscripten has no libffi. Only LLVM's interpreter needs it, and the compiler never runs that. |
| `crates/pdlang-codegen/src/lib.rs` `init_all_targets` | `Target::initialize_webassembly` on `target_family = "wasm"` | The wasm build has only the WebAssembly backend. |
| `crates/pdlang-control/src/control/plan.rs` `ControlPlan::build` | On wasm, the control-plan build runs as a direct call on the main stack, not on a `CTL_STACK_BYTES` (1 GiB) thread | Emscripten without `-pthread` cannot spawn a thread. The main stack is 128 MiB (`WASMC_STACK_MB`), so a patch whose synchronous message recursion needs more than that overflows it. This was not exercised by the measured patches. |
| `crates/pdlang-control/src/control/desugar.rs` | `1usize << 40` becomes `AFTER_FILE_SERIAL` (2^40 on 64-bit, 2^28 on 32-bit) | `1usize << 40` does not compile for a 32-bit `usize`. |
| `crates/pdlang-codegen/src/lower/eval.rs` | the `1 << 32` / `2 << 32` / `3 << 32` slot spans below `PD_TICK_RUN_KEY` become `TICK_SLOT_SPAN` (2^32 on 64-bit, 2^10 on 32-bit) | They do not compile (const-eval overflow) for a 32-bit `usize`. This is a stopgap: see section 5. |
| `crates/pdlang-driver/src/lib.rs`, `src/main.rs` | `run_args` and an exported `extern "C" pdlang_run(argc, argv)` | A page compiles many patches on one instance. `main` cannot be called again, because Rust's runtime reads `argv` once and a second `callMain` sees the first call's freed argument strings. |

What else was not exercised: `-fmath=host`, `--ext-path` (C external descriptors), `soundfiler` reads of host sound
files, and the `render-emit-*` / `dev` commands. All file access goes through std, and so through emscripten's MEMFS,
so any file a patch reads must be written into the module's file system first (`run.cjs` copies the patch's folder).
Nothing in the shipping `-c` path spawns a process or loads a JIT.

The native build is unaffected: every change is gated on `target_family = "wasm"` or `target_pointer_width`, applies
only to the scratch tree, and this commit has no file under `crates/` or `src/`.

## 4. Times

**The measured patch** is `research/wasm-compiler/patch100.pd`: a top-level wrapper of 4 boxes (`osc~ 220` into the
two inputs of `rev1-final $0 $0-del10 9 1509.27`, its outputs to `dac~`, plus a `test-11-obj-bp` instance). Its two
abstractions are verbatim copies of `harness/testdata/hvscope-cycle162/pd-extra/rev1-final.pd` (45 boxes: Pd extra's
`rev1~` final stage, with its arguments as `rev1~.pd` line 26 passes them) and
`harness/testdata/fire2-cycle64/test-11-obj-bp.pd` (52 boxes: 50 `bp~`), so 101 boxes in all. The planner's
candidates did not fit: only four in-tree patches have 80 or more boxes. The 97-box `rev2~.pd` is refused under a
wrapper (`dbtorms`: "value computation is not modelled by the static loadbang schedule"), and the fire patches have
154 and 174 boxes.

Method (`measure.sh`, in the container). Native: the release `pdlang` built from the same tree without the patch, the
wall time of the whole process (`pdlang -c --target=wasm32 -fcompat=<mode> P -o x.o`), median of 10 runs after a
warm-up. Wasm: `run.cjs` in Node. It times `WebAssembly.compile` of the bytes alone, the factory's
compile + instantiate + runtime start (download excluded: the bytes are already in memory), then one instance compiles
the patch 12 times: the first (cold) run, a second warm-up, then 10 timed runs. Each run is a `pdlang_run` call that
reads the patch from MEMFS and writes the object there. The native time includes process start and LLVM's
initialisation, which the wasm time does not, so the ratio below slightly understates the per-compile cost.

Module start, the same on every row (± 5 ms): `WebAssembly.compile` 51 ms, factory (compile + instantiate + start)
101-114 ms.

| Patch (boxes) | Mode | Native median (min-max) ms | Wasm cold 1st ms | Wasm median (min-max) ms, 10 runs | Ratio | Object vs native |
|---|---|---:|---:|---:|---:|---|
| `tests/patches/sigexpr/p141a_nan.pd` (64) | pdlang | 35.8 (34.2-37.0) | 395 | 65.9 (53.7-67.8) | 1.8x | identical |
| | hvcc | 43.2 (42.4-44.2) | 387 | 75.5 (57.5-80.9) | 1.7x | **differs** (7,052 vs 7,300 bytes; cause 5b) |
| **`patch100.pd` (101)** | **pdlang** | **77.9 (76.2-78.6)** | **542** | **137.6 (133.1-191.2)** | **1.8x** | **identical** (20,480 bytes) |
| | **hvcc** | **62.0 (61.2-63.1)** | **457** | **94.7 (90.3-125.7)** | **1.5x** | **identical** (9,424 bytes) |
| `harness/testdata/fire2-cycle64/test-00-fire.pd` (154) | pdlang | 111.7 (111.0-114.1) | 637 | 187.7 (180.2-263.4) | 1.7x | **differs** (11,721 vs 14,940 bytes; cause 5a) |
| | hvcc | 77.4 (76.6-78.1) | — | — | — | **fails**: `error: internal: fma plan fuses *~ (node 1048585) into add 1070596093 but the tree does not have it as an operand` (5a) |
| `harness/testdata/fire1-cycle63/test-01-fire.pd` (174) | pdlang | 93.3 (92.0-94.4) | 591 | 155.7 (149.0-211.3) | 1.7x | **differs** (10,372 vs 13,834 bytes; 5a) |
| | hvcc | 84.2 (83.7-87.2) | — | — | — | **fails**, as fire2 (5a) |

The fire rows' wasm times are for wrong (smaller) objects, so they only show the trend.

Against the bar (under 500 ms for a 100-object patch, median after a warm-up): **yes**. It is 138 ms in pdlang mode and
95 ms in hvcc mode, 3.6x and 5.3x inside the bar, and 1.5-1.8x the native time (the planner guessed 1.5-3x and
150-300 ms). The cold first compile on a fresh instance is slower: 457-542 ms for the measured patch. V8 starts on its
baseline (Liftoff) code and tiers up to TurboFan in the background, so the first compile in a page lands near the bar.
A page that compiles one throwaway patch at load, or uses V8's code cache for the module, avoids that.

## 5. Blockers: why other patches go wrong

### 5a. The lowering assumes a 64-bit `usize` (blocks a usable wasm32 compiler)

The lowering memoises IR values in `HashMap<usize, FloatValue>` caches. The keys are node indices or synthetic keys in
disjoint regions carved from `usize::MAX`: about 25 key functions such as `fanin_add_key` (`usize::MAX / 4 -
((dst * 8 + inlet) << 16) - j`, `crates/pdlang-codegen/src/lower/plans.rs:153`), `hip_inner_key` (`MAX / 2`),
`pd_slop_key` (`MAX / 65536 - 6 * node - inlet`) and `PD_TICK_RUN_KEY` (`MAX / 524288`). Node indices of the k-th
flattened sub-patch are `SUB_BASE * k + ordinal` with `SUB_BASE = 2^20` (`crates/pdlang-front/src/pdparse.rs:516`).
This works in a 64-bit space but cannot fit in 32 bits. For example, `(dst * 8 + inlet) << 16` loses its high bits for
any node of a sub-patch, so keys of different nodes collide and a cache lookup returns another node's value. The fire
patches' failure decodes to exactly that. Key 1070596093 = `MAX/4 - (48 << 16) - 2`, and `48 = (8 * 1048582) mod
2^16`, so node 1048582's key landed where the fma plan looked for node 1048585's operand. Release builds wrap silently.
A build with overflow checks (`WASMC_OVERFLOW_CHECKS=1`) panics nowhere, because a lossy `<<` and a key that lands
inside another region are not overflow panics. The objects are 22-34 % smaller (`objdiff.log`: 2,812-3,301 differing
disassembly lines), which fits values reused across nodes.

The patch's `TICK_SLOT_SPAN` and `AFTER_FILE_SERIAL` stopgaps only make the code compile. A correct fix gives the
lowering 64-bit memo keys on every host: a `MemoKey = u64` type for the caches and every key function, with node
indices widened where they become keys. It is mechanical but wide: 80 cache `get` / `insert` / `contains_key` / `remove`
/ `entry` sites, about 25 key functions in `crates/pdlang-codegen/src/lower/`, and the 11 cache signatures. It needs
the native IR unchanged (an irdiff on every mode). Estimate: one Worker task. A wasm64 host (memory64) would avoid it,
but Rust has no `wasm64-unknown-emscripten` target. `wasm64-unknown-unknown` is tier 3, has no libc for LLVM's C++,
and needs nightly `build-std`.

### 5b. LLVM folds invalid FP operations on a wasm host (objects differ; the outputs are likely equivalent)

`p141a_nan.pd` in hvcc mode differs for another reason. LLVM's constant folder (`lib/Analysis/ConstantFolding.cpp`
`ConstantFoldFP`, ~line 2264) evaluates a libm call with the host's libm, then refuses the fold when the host raised a
floating-point exception or set `errno` (`llvm_fenv_testexcept`). WebAssembly has no FP exception flags, and
emscripten's musl libm does not set `errno`. So the wasm-hosted LLVM folds `sqrt(-1)` to a NaN constant and then folds
the `fminf` / `fmaxf` calls on it, while the x86 host keeps them for run time. The native object has one `f32.sqrt`,
`fminf` / `fmaxf` imports and no NaN constants. The wasm one has no `f32.sqrt`, no `fminf` / `fmaxf`, and 6 NaN constants
(`objdiff.log`). Both compute NaN, so the audio is likely the same, but the objects are not byte-identical. The audio
was not compared. The same mechanism can make any fold of a transcendental differ by an ulp (musl vs glibc). A fix
patches LLVM's folder to decide from the operands (refuse a fold whose result is NaN from non-NaN operands, or is
±inf or subnormal), or lets the compiler make the folding host-independent. Estimate: small, but it is an LLVM source
patch the build would carry.

## 6. Verdict

| Bar | Result | Verdict |
|---|---|---|
| Module + glue at most 15 MB compressed | 7.19 MB brotli q11, 9.99 MB `gzip -9` (26.0 MB raw) | **yes** |
| 100-object patch under 500 ms (median after a warm-up, Node V8) | 137.6 ms pdlang mode, 94.7 ms hvcc mode; instantiation 101-114 ms apart; the cold first compile 457-542 ms | **yes** |
| WebAssembly backend only | the module holds only LLVM's WebAssembly target | **yes** |
| Correct objects | identical on the measured patch (both modes) and on `p141a_nan` in pdlang mode; wrong or refused on the fire patches (5a); a different fold of NaN maths on `p141a_nan` hvcc (5b) | **no, until 5a is fixed** |

The size and speed bars are met with room to spare. What stops a shippable in-browser compiler is the 32-bit `usize`
in the lowering's key scheme (5a), not LLVM, wasm or the browser. Untested: a real browser page (no Chromium here),
deep-recursion patches against the 128 MiB stack, and the reads that `-fmath=host`, `--ext-path` and `soundfiler` do.
