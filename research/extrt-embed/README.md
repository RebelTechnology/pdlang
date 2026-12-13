# The externals runtime linked into a patch's module: a measured spike

Option R3 of `docs/DESIGN-extrt-host.md` (section 3.4): the C externals runtime, `externals/extrt/extrt.c`, compiled to
LLVM bitcode, linked into a patch's own module before code generation, and emitted as one object, with the runtime in a
COMDAT group named by its ABI version. These scripts build that by hand, outside the compiler, and measure it on each
target. Nothing here is part of a gate or of the shipping path; the results are in the design's section 4, "E7,
measured".

The scripts are POSIX sh and run in the pinned image from the worktree root, with `SCRATCH_DIR` set; their work files
go to `$SCRATCH_DIR/extrt-embed` (`EE`). Each takes the compiler to measure, a release build:

```sh
ci/container.sh run cargo build --release            # $SCRATCH_DIR/pdlang_cargo_target/release/pdlang, or CARGO_TARGET_DIR's
P=$SCRATCH_DIR/pdlang_cargo_target/release/pdlang
ci/container.sh run sh research/extrt-embed/emitcheck.sh $P
ci/container.sh run sh research/extrt-embed/rows.sh native $P          # needs PDLANG_GOLDEN_CACHE, as the tests gate
ci/container.sh run sh research/extrt-embed/rows.sh wasm32 $P
ci/container.sh run sh research/extrt-embed/rows.sh wasm32-nosjlj $P   # expected to fail: the link without sjlj
ci/container.sh run sh research/extrt-embed/arm.sh $P
ci/container.sh run sh research/extrt-embed/comdat.sh $P
```

## The pieces

- `lib.sh` (sourced): `rt_bc <target>` compiles the runtime with the image's clang (`/opt/llvm/bin/clang`, the LLVM of
  pdlang's inkwell) to bitcode, with `externals/build.sh`'s flags for the target (wasm32: wasi-sdk's sysroot and
  `-mexception-handling`; arm: newlib's headers and the arm case's `-Werror`, `-DEXTRT_NO_STDIO` and pools). `emit`
  runs `llc` with the code generator settings of pdlang's TargetMachine (`crates/pdlang-driver/src/driver/mod.rs`
  `target_machine`: native `-O3`, PIC, the host CPU or `-march`'s; wasm32 and thumbv7em `-O2`, static). `embed` is
  `llvm-link` of the patch's module (`pdlang -c -emit-llvm`, which is the module after the mid-end) and the runtime's,
  then `emit`.
- `extrt_group.c`: a tool on LLVM's C API (the calls inkwell wraps) that rewrites the runtime's bitcode as the driver
  would: `--sections` puts each function in `.text.<name>` and each named global in a section of its own, as module
  attributes (a TargetMachine made through the C API has no function-sections option); `--comdat NAME` puts every
  definition in the one group NAME; `--comdat-each PREFIX` puts each definition in a group of its own,
  `PREFIX.<name>`. `lib.sh` builds it on first use (`group_tool`).
- `emitcheck.sh`: does `emit` reproduce pdlang's own object? The native objects (host CPU and `-march=x86-64`) are
  byte for byte the same; the thumbv7em code is the same (the objects differ only in the build attribute
  `Tag_ABI_FP_exceptions`); one of two wasm32 objects has a loop laid out differently (same bytes for the other). So a
  native comparison through `llc` measures the runtime, not a code generator difference.
- `rows.sh` and `render-embed.patch`: the suite's rows that link the runtime, rendered by `tests/tools/render.sh` as
  it is (A) and by a copy of the tree with the patch applied (B), which rebuilds each native or wasm32 patch that
  imports `pdlang_ext_*` as bitcode, links the runtime's bitcode into it and links the classes beside the one object
  (an `-extlib` row's library too: nothing pulls its runtime member, as each link's `--trace-symbol=gensym` shows in
  `<row>.embed.log`). Each row's `.out` and `.trace` are compared with `cmp`.
- `arm.sh` and `hoststub.c`: thumbv7em links with `--gc-sections` of `p250_e_lrshiftbob` and `p259g_two_boxes`
  (design 1.2), today's archive against clang's runtime as an object and linked into the module, and what of the
  runtime each keeps; then the formatter check.
- `comdat.sh` and `twostub.c`: two patch objects (`--symbol-prefix=a_` / `b_`) each carrying the runtime, linked into
  one program with the classes, on native, arm and wasm32: one group of one name, a group of each version, and no
  group.

## Results (pdlang and its externals runtime as the tree stood when the spike was measured)

| Check | Result |
|---|---|
| native rows (`rows.sh native`) | 164 rows (externals.mk, extpath.mk, swext.mk but -wasm32 / -thumbv7em), 160 with the runtime linked into the module (the 4 `swx_*` rows import no `pdlang_ext_*`): all 164 `.out` and `.trace` equal to today's link; `check`: 328 passed, 0 failed on both |
| wasm32 rows (`rows.sh wasm32`) | the 4 `-extlib-wasm32` rows, `pextlib_f_choice_heapfull` (its post `choice heap full (16412 bytes requested), message dropped`) and the 3 lrshift unit rows: equal under wasmtime; emitted with `llc -wasm-enable-sjlj -wasm-use-legacy-eh=false` (no `-mattr`: the runtime's functions carry clang's `+exception-handling`) |
| wasm32 without those options (`rows.sh wasm32-nosjlj`) | every link fails: `wasm-ld: error: ...: undefined symbol: setjmp` / `longjmp`; the options leave a patch object without `setjmp` byte for byte the same (`comdat.sh`) |
| thumbv7em, one group, a section per function (`arm.sh`) | `--gc-sections` keeps every runtime function: 133 functions, 29,490 B, for both patches (GNU ld keeps or drops a group whole) |
| thumbv7em, a group per definition | p250: 34 functions, 16,726 B; p259g: 45, 19,896 B, at clang `-O2`: the same as clang's runtime as a separate object, against today's 39 / 9,684 B and 49 / 13,156 B (gcc `-O2`). clang `-Os -fshort-enums`: 42 / 8,890 B and 53 / 12,128 B |
| clang's thumbv7em runtime | `-O2`: 133 functions, 29,490 B of code (gcc: 138, 19,018 B; the largest, `vsay_as`, 4,074 B against 1,668 B); `-Os -fshort-enums -Wno-varargs`: 141, 17,234 B. clang's default enums are 4 bytes (`Tag_ABI_enum_size: int`), gcc's arm-none-eabi ones small, so every link warns `uses 32-bit enums yet the output is to use variable-size enums`; with `-fshort-enums` clang refuses `class_new` and `class_addmethod` under `-Werror` (`-Wvarargs`: `va_start` after a `t_atomtype` parameter) and builds with `-Wno-varargs` |
| formatter | `test_extrt_fmt.c` built by clang, as `tests/tools/extlib.sh` runs it (natively): 1,567,529 checks, 0 failures. No Cortex-M code runs in the image (no qemu, gdb has no simulator), so the thumbv7em build itself is not run; it has no trap instruction, gcc's has one (`do_clock`, on its NULL-clock path) |
| COMDAT (`comdat.sh`) | native, arm and wasm32 alike: two objects of group `pdlang_extrt_1` link with the classes and define `gensym` once; with `pdlang_extrt_2` for one of them the link fails on 118 duplicate definitions, `gensym` among them (`multiple definition of 'gensym'`, `wasm-ld: error: duplicate symbol: gensym`); with no group, the same failure even at one version. The per-definition groups behave the same |
| object size | one patch object with the runtime: native 129,408 B (29,201 B code), against 7,040 B alone; arm 104,064 B (31,150 B code) against 3,708 B; wasm32 10,639,885 B, against 2,376 B: the wasm32 object carries the runtime's zero-initialised state `S` (9.5 MB) and `K` (1 MB) as data, as today's `extrt.o` does (10,631,781 B); the linked module drops it |

Not tested: a Mach-O link (the image has no Mach-O linker or SDK). The grouped runtime emitted for
`x86_64-apple-macosx` stops `llc` with `LLVM ERROR: MachO doesn't support COMDATs, 'pdlang_extrt_1' cannot be lowered.`
(`comdat.sh`'s last step): a Mach-O object needs the runtime without a group.

The compiler now does this itself: `crates/pdlang-extrt/` carries the bitcode and `compile::write_object`
(`crates/pdlang-codegen/src/compile.rs`) links it in, a group per definition (`docs/DESIGN-extrt-host.md` "E8,
measured"). `tests/tools/extlib.sh` builds `extrt_group.c` for its check that two ABI versions do not link.
