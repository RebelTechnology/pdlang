# pdlang user guide

pdlang compiles a Pure Data patch (`.pd`) to an object file that you link into your own program, in the way `clang` compiles
a C file. This guide takes you from a checkout of the repository to a C program that plays a patch, on three targets: your
machine, WebAssembly (wasm32) and a Cortex-M4F microcontroller (thumbv7em).

Every command in the guide that is marked as checked is run by the project's test gate (`ci/run.sh example`, part of
`ci/run.sh full`) against the code in the same commit, and its output is compared with the text shown here. Section
[What is and is not checked](#what-is-and-is-not-checked) lists the rest.

* [What pdlang is, and is not](#what-pdlang-is-and-is-not)
* [Install](#install)
* [Compile a patch](#compile-a-patch)
* [A host in C](#a-host-in-c)
* [C externals](#c-externals)
* [The ABI from the host's side](#the-abi-from-the-hosts-side)
* [An editor host (`-fhost-gui`)](#an-editor-host--fhost-gui)
* [Diagnostics and exit codes](#diagnostics-and-exit-codes)
* [Which objects work](#which-objects-work)
* [Known limits](#known-limits)
* [What is and is not checked](#what-is-and-is-not-checked)

## What pdlang is, and is not

**pdlang is** a compiler. It reads one patch (plus the abstractions the patch loads), builds LLVM IR for it and writes an
object file, assembly or LLVM IR. The audio path is compiled code with no interpreter. The object refers only to functions that you
define (the hooks below) and, depending on the patch, to the C library (`libm` maths, `memcpy`, `memset`) and, on ARM, to libgcc's
soft-double helpers (the example's native object needs only its `print` hook; its wasm32 object also needs `fmaf`). The object
exports a small C interface, the *persistent-state ABI*: you allocate a block of memory (the *ctx*), initialise it with the
sample rate, and call `pdlang_process` once per audio block. You send messages and parameters to the patch with function
calls and receive its `print` text and sends through functions that your program defines.

**pdlang is measured against hvcc**, the Heavy compiler (Pure Data to C, used for OWL and Daisy patches). For the objects
listed in [OBJECTS.md](OBJECTS.md), the audio that pdlang compiles is compared with the audio of hvcc's build of the same patch:
`identical` means sample for sample, otherwise the match is 90 dB or better signal to noise. The control output (`print` text,
messages sent to the host) is compared line for line. [STATUS.md](STATUS.md) has the counts for hvcc's own test patches.

**Which output you get.** Where vanilla Pd and hvcc behave differently (an `osc~` table, a `phasor~` step, when a message
is delivered), pdlang follows the reference that `-fcompat=` names ([CLI.md](CLI.md)). The default is `-fcompat=pdlang`:
vanilla Pd 0.56-5's kernels and rules, measured against libpd, except for faster kernels that stay virtually
indistinguishable from it and a clock that places host messages at their exact sample; each such deviation is listed
with its measured difference in [DESIGN-compat.md](DESIGN-compat.md) "pdlang-mode deviations". For vanilla Pd's kernels
and timing with no deviation, add `-fcompat=libpd`.
**To get hvcc's output** (for example to match an existing OWL or Daisy build), add `-fcompat=hvcc` to the command line;
the hvcc comparisons above are made in that mode. There is no separate OWL mode: the OWL pedal's build is a mode with
the device flags ("Compiling for the OWL" below). The commands in this guide use the default.

**pdlang is not**
* a Pure Data runtime or editor: it does not open a patch at run time and it has no GUI;
* a replacement for vanilla Pure Data yet: the reference is hvcc, so an object or a form that hvcc does not have is not
  supported, even when vanilla Pd has it (the project's plan is to widen to vanilla Pd later);
* a compiler for every form of the expression objects yet: in libpd / pdlang mode (the default) `expr`, `expr~` and
  `fexpr~` follow vanilla Pd's semantics, in hvcc mode `expr` and `expr~` follow hvcc's and `fexpr~` is refused (hvcc has
  none); symbols, tables, strings, `fexpr~`'s `$f` / `$i` inlets and its messages but a message box of one constant
  `stop` / `start` / `clear` / `set` message into its left inlet, and a constant `fexpr~` history
  index outside the history Pd keeps are refused in every mode;
* able to compile every patch: [OBJECTS.md](OBJECTS.md) lists what works. **A patch pdlang cannot compile is refused with an
  error that names the object and the line, and nothing is written. The project's rule is that it never produces a wrong
  output silently**: the places where pdlang's output differs from hvcc's are measured and listed under
  [Known limits](#known-limits). No wrong output is known today; that is a statement about what has been measured, not a
  proof.

## Install

Everything below runs on Linux (x86-64). You need a checkout of the repository, `docker` and `bash`.

### With the build container (the way the project builds and tests)

The repository carries a container image definition (`ci/Dockerfile`) with every tool at a pinned version
([TOOLCHAIN.md](TOOLCHAIN.md) lists the versions and their checksums). `ci/container.sh` builds the image the first time it
is needed (a few minutes the first time) and runs a command in it with your working directory and your user id; the repository is
mounted at the same path. It needs the hvcc checkout (`PDLANG_HVCC_SRC`) and a directory for the hvcc reference store
(`PDLANG_REFCACHE_DIR`, or `PDLANG_REFCACHE=off`), which have no default; builds go to `SCRATCH_DIR`
(required; [ci/README.md](../ci/README.md) "Inputs").
From the root of the checkout:

```sh
ci/container.sh shell
```

Inside that shell, build the compiler (the first build downloads the Rust crates, `inkwell` among them, and takes a few
minutes) and put it on the `PATH`:

```sh
cargo build --release
export PATH="$PWD/target/release:$PATH"
pdlang --version
```

The binary is built for the image (Ubuntu 24.04). Use it inside the container. The rest of this guide runs in that shell, at
the root of the checkout. For the commands that write files, make a directory for them:

```sh
export OUT=build
mkdir -p "$OUT"
```

### Without the container (a plain `cargo build`)

`pdlang` is a Rust program (the crate at the repository root) that links LLVM through the `inkwell` crate. A plain build needs exactly what the image
contains for that job ([TOOLCHAIN.md](TOOLCHAIN.md) has the versions and the checksums of the downloads):

| What | Version | Notes |
|---|---|---|
| Rust (`rustc`, `cargo`) | 1.99.1 | `rust-toolchain.toml` selects it for `rustup` users |
| LLVM, with `llvm-config` and the static libraries | 23.1.4 | the `LLVM-23.1.4-Linux-X64` release archive of the LLVM project; set `LLVM_SYS_231_PREFIX` to its directory |
| the system libraries of a static LLVM link | | `llvm-config --system-libs --link-static` prints `-lrt -ldl -lm -lz libzstd.a -lxml2`: the zlib, zstd (the static `libzstd.a`) and libxml2 development packages. The image also installs the libffi and ncurses ones |
| a C toolchain | gcc 13 | `cc` links the compiler, and your host program |
| network access | | crates.io, once, for `inkwell =0.11.0` with the `llvm23-1` feature (pinned in `Cargo.lock`) |

Then `cargo build --release` gives `target/release/pdlang`. The build is **only tested inside the image**
above; the project has not built pdlang on any other system, so a different LLVM major version (`inkwell` ties its feature to
one) or an LLVM without static libraries will fail to build.

### What you need to link and run your program

| Target | To link | To run |
|---|---|---|
| native (your machine) | a C compiler (`cc`) and `libm` | the program |
| wasm32 | wasi-sdk 34 (`clang`, `wasm-ld`, the wasi-libc sysroot) | wasmtime 50 (the project's tests run the program in it); a browser has not been tried |
| thumbv7em | `arm-none-eabi-gcc` 15.2.1 (xPack build) with newlib | a Cortex-M4F board. **The project links ARM programs but does not run them** (no emulator, no hardware in the loop) |

The image has all three. `build.sh` of the example below reads `WASI_SDK` (default `/opt/wasi-sdk`) and `ARM_GNU_BIN` (the
directory of `arm-none-eabi-gcc`) if your tools are elsewhere.

**Compiling for the OWL.** The OWL pedal's build is `-fcompat=pdlang` (or `-fcompat=hvcc` to match an hvcc build) with
the device flags: `--target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math`. `-fmath=host` makes the
object call the host's `pdlang_*` maths imports, which OwlProgram's wrapper maps to its own kernels ("Maths from the
host" below); `-fprecision=single` computes in binary32 where vanilla Pd computes in double, so the Cortex-M4F's
single-precision FPU does the work; `-ffast-math` lets it compute `max~` / `min~` / `clip~` inline in hvcc mode (the pd
modes ignore it with a warning). `-fcompat=owl` is refused with a note that names these flags.

## Compile a patch

The driver is modelled on `clang`: one input, one output, options in any order. [CLI.md](CLI.md) lists every option.

The example patch of this guide is `examples/host-c/tone.pd`: an oscillator whose frequency the host sets through a host
parameter, written as a normal Pd receive with the `@hv_param` attribute that hvcc also understands.

```text
[r Freq @hv_param 100 2000 440]      the host parameter: name, minimum, maximum, default
|                      \
[osc~]                  [print Freq]   the host also gets the value as text
|
[*~ 0.25]
|   \
[dac~]
```

Compile it for your machine. The output is `tone.o` in the directory you name; a successful compile prints nothing.

```sh gate
pdlang -c examples/host-c/tone.pd -o "$OUT/tone.o"
```

For WebAssembly and for a Cortex-M4F, name the target. One front end and one LLVM IR serve all three targets:

```sh gate
pdlang -c --target=wasm32 examples/host-c/tone.pd -o "$OUT/tone-wasm32.o"
pdlang -c --target=thumbv7em-none-eabihf examples/host-c/tone.pd -o "$OUT/tone-thumbv7em.o"
```

* `pdlang a.pd` is `pdlang -c a.pd`: the object is `a.o` in the current directory.
* `-S` writes assembly, `-S -emit-llvm` writes LLVM IR as text and `-c -emit-llvm` writes bitcode.
* `-o <file>` names the output. `-O0` to `-O3` and `-g` are accepted and **change nothing yet**.
* `--max-sample-rate=<hz>` is the highest sample rate the object is built for (96 kHz by default, 48 kHz for thumbv7em): it
  sets the size of the delay lines and of the C externals' heaps, and so of the ctx, and in `pdlang` mode which `osc~` boxes
  run the faster 1-word kernel, Pd's exactly at every rate up to it (see [Known limits](#known-limits)). It is not the sample rate:
  there is no sample-rate or block-size option, because the host passes the sample rate to `pdlang_init` and a block size to each
  `pdlang_process` call.
* There is no link step and no way to read the patch from standard input. Abstractions are found next to the patch, through
  `#X declare -path` and in the folders you name with `-I <dir>` (repeatable, also `-I<dir>`; a missing folder is ignored),
  which are searched last: in order in `libpd` and `pdlang` mode (as Pd's `-path`), last first in `hvcc` mode (as hvcc's
  `-p`); docs/CLI.md has the details. In `libpd` and `pdlang` mode a box whose name vanilla Pd creates (`mtof`, `osc~`,
  `print`, ...) is always that built-in object, as in Pd, even with a `mtof.pd` beside the patch; only other names load a
  file. In `hvcc` mode a file of that name replaces the built-in object, as in hvcc.
* `noise~` and `random` need no seed. Without `--noise-seed` / `--random-seed` the k-th `noise~` and the k-th `random`
  (file order, abstractions where they appear) start where Pd starts them in a fresh process, in every mode; in `hvcc`
  mode that value goes through hvcc's `cRandom_init` like a seed you give (hvcc itself draws a fresh seed per build).
  Give the seeds hvcc's generated C passes to `cRandom_init` to reproduce one hvcc build; a shorter list sets the first
  objects and leaves the rest at the default, a longer list is an error naming both counts.

The C interface of every object is one fixed header, `include/pdlang.h` in the pdlang repository: the types, every entry
point an object may define and every function a host may have to define, each with its C declaration. Compile your
program with `-I <pdlang>/include`. `-emit-header` writes the header of one object, which includes `pdlang.h` and adds
what differs per patch: it lists the functions the object defines, which are every entry point of `pdlang.h` for every
patch (one the patch does not use is a stub: a patch without host messages has a `pdlang_send` that refuses every
message, one without an `adc~` a `pdlang_num_inputs` of 0), and the ones your program must define (a patch that prints
needs `pdlang_host_print`):

```sh gate
pdlang -c -emit-header examples/host-c/tone.pd -o "$OUT/tone-h.o"
grep -E '^ \*   pdlang_' "$OUT/tone-h.h"
grep -E '^(int32_t|void) pdlang_(process|host_print)\(' include/pdlang.h
```

```text gate-expect
 *   pdlang_ctx_size
 *   pdlang_ctx_max_sr
 *   pdlang_init
 *   pdlang_init_blocks
 *   pdlang_heap_size
 *   pdlang_heap_stats
 *   pdlang_process
 *   pdlang_num_inputs
 *   pdlang_process_in
 *   pdlang_send
 *   pdlang_param_info
 *   pdlang_block_info
 *   pdlang_host_print
void pdlang_process(void *ctx, float *const *out, int32_t n);
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);
```

Your program includes the object's header, never declares a `pdlang_*` function itself, so a change to a signature or a
struct is a compile error in your program rather than a silent mismatch at the link. `pdlang.h` defines `PDLANG_CTX_ABI`,
the version of the ABI it declares (3), raised on every incompatible change to anything it declares (a signature, a
struct's layout, a constant's value or meaning; an addition is compatible). A host written for one version can stop a
build against another, as the example host does:

```c from=examples/host-c/main.c
#if PDLANG_CTX_ABI != 3
#error "examples/host-c was written for pdlang ctx ABI 3"
#endif
```

`pdlang.h` has an `extern "C"` block, so the headers compile as C and as C++; a C++ host defines the functions of its own
in an `extern "C"` block too (else a definition that does not match the declaration is an overload and only the link
fails). An object's header named `pdlang.h` (`-o pdlang.o`) would include itself instead of the shared header, so the
driver refuses it; name it with `-emit-header=<file>`.

The header also names the object's target, `PDLANG_TARGET_TRIPLE`, and stops a C compile for another architecture with an
`#error` naming both: an object built without `--target` is a host object, and including its header in a Cortex-M build
fails there rather than at the link. Define `PDLANG_NO_TARGET_CHECK` to skip the check (CLI.md, `-emit-header`).

`-MD` writes a make dependency file (the patch and every abstraction it loads), so `make` rebuilds when a patch changes:

```sh gate
pdlang -c -MD -MF "$OUT/tone.d" examples/host-c/tone.pd -o "$OUT/tone-dep.o"
cat "$OUT/tone.d"
```

```text gate-expect
$OUT/tone-dep.o: examples/host-c/tone.pd
```

## A host in C

`examples/host-c/` holds a small program (`main.c`) that plays `tone.pd`. `build.sh` compiles the patch with the commands of the
previous section and links the program for a target, as C and as C++, each with `-Wall -Werror` and
`-I <repo>/include`; it also compiles `abi_check.c`, which defines every host function `pdlang.h` declares, in both
languages. It writes everything under the directory you give it.

```sh gate
bash examples/host-c/build.sh native "$OUT"
```

```text gate-expect
built $OUT/native
```

Run it: 100 blocks of 64 frames at 48 kHz. The host sets `Freq` to 440 before the first block and to 880 before block 50, and
writes the audio to `tone.f32` as raw 32-bit floats, block after block, the left channel and then the right channel of each
block.

```sh gate
"$OUT/native/host" "$OUT/native/tone.f32" 48000 64 100 440 880
```

```text gate-expect
parameter 0: Freq type=0 min=100 max=2000 default=440
[@ 0.000] Freq: 440
[@ 66.667] Freq: 880
rendered 100 blocks of 64 frames at 48000 Hz: ctx 9376 bytes, peak L 0.250000 R 0.250000
```

The first line is the patch's own description of its host parameter, read through the ABI. The `[@ ms] Freq: value` lines are the
`[print Freq]` of the patch, delivered to the host. The last line is the host's. These numbers are the default mode's,
`-fcompat=pdlang`: its `osc~` is vanilla Pd's table, whose peak is exactly 0.25 and whose state makes the ctx larger. Built
with `-fcompat=hvcc`, the same host prints `ctx 8288 bytes, peak L 0.249936 R 0.249936` (hvcc's `osc~`).

The same program on WebAssembly, under wasmtime (the output directory is given to the program as `/out`), and for the Cortex-M4F
(linked, not run):

```sh gate
bash examples/host-c/build.sh wasm32 "$OUT"
wasmtime run --dir "$OUT/wasm32::/out" "$OUT/wasm32/host.wasm" /out/tone.f32 48000 64 100 440 880
```

```text gate-expect
built $OUT/wasm32
parameter 0: Freq type=0 min=100 max=2000 default=440
[@ 0.000] Freq: 440
[@ 66.667] Freq: 880
rendered 100 blocks of 64 frames at 48000 Hz: ctx 9376 bytes, peak L 0.250000 R 0.250000
```

```sh gate
bash examples/host-c/build.sh arm "$OUT"
```

```text gate-expect
built $OUT/arm
```

The gate also renders the same patch the way the project's test harness does (`pdlang render-emit-ctx` and a test shim,
`tests/tools/pdlang_param_shim.c`) with the same parameter values at the same times, and requires the file this program wrote to be
identical to it, byte for byte, on native and on wasm32.

## C externals

A patch may use C externals in `-fcompat=libpd` and the default `-fcompat=pdlang`; `-fcompat=hvcc` refuses them as unknown
classes. Six are built in, Pd's own `lrshift~`, `bob~`, `loop~`, `choice`, `sigmund~` and `fiddle~`; any other class lowers from its descriptor loaded with
`--ext-path=<dir>` ([Your own external](#your-own-external)), and without one its box is an unknown class. Cyclone's 53
classes (`avg~`, `peakamp~`, `zerox~`, `Pow~`, `onepole~`, `lores~`, `reson~`, `phaseshift~`, `deltaclip~`, `round~`, `cross~`,
`triangle~`, `svf~`, `scale~`, `trapezoid~`, `change~`, `overdrive~`, `mstosamps~`, `sampstoms~` and the control classes
`acos`, `asin`, `acosh`, `asinh`, `atanh`, `cosh`, `sinh`, `rdiv`, `rminus`, `mean`, `accum`, `peak`, `trough`, `poltocar`,
`cartopol`, `split`, `maximum`, `minimum`, `linedrive`, `scale` ...; the pdlang-cyclone repository's `manifest.txt` lists
them) take `--ext-path=<pdlang-cyclone>/descriptors` and link that repository's library. One patch holds at most 128 boxes of them, 32 distinct classes and 256 inlets (all but each
box's first) and 256 outlets: the compiler refuses a patch past one of these, naming the count. A float (or a list of one
float) into a right inlet of `rdiv`, `rminus`, `poltocar`, `cartopol`, `maximum`, `minimum` or `split` writes the object's
value, as in Pd, and any other message into that inlet is dropped; a list of two or more floats into one of the main inlets
of the classes with no `list` method is refused by name (Pd would write the rest into the other inlets), so a host receiver
feeding such a main inlet goes through a `[t f]` (`maximum` and `minimum` take the whole list). A float into `linedrive`
sends the list `[value delay]` of two floats out of its outlet, which reaches any object that takes a list. A float, a bang or a
list of one float into `scale` is scaled and sent out as a list of one float, which reaches any object as that float; a list of two
or more floats, a symbol and the `@classic` argument are refused at build time naming the class (the `classic` message is a
call like any method). `change~`,
`overdrive~`, `mstosamps~` and `sampstoms~` have a float method on the main inlet and run their signal path only: a message
into that inlet (a float included) and a connection out of the control outlet of `mstosamps~` or `sampstoms~` are refused at
build time naming the class, while `overdrive~`'s drive inlet takes a float as any other signal inlet does. A message into any of them
carries at most 256 floats, the bound of the externals runtime's call buffer and of cyclone's lists: a message box of more is refused at
build time, naming the class. The object carries the small runtime that hosts the classes (`externals/extrt/extrt.c`,
entry points `pdlang_ext_*`, each definition in a COMDAT group of its own, so a program of several such objects keeps one
copy), but not the external's C: it imports each class's `<class>_setup`, and you link the classes from a library built for
your target from the vendored sources, as you link any other patch plus its class libraries:

```sh
sh externals/build.sh native|wasm32|arm <outdir>     # writes <outdir>/libpdlang_ext.a, the built-in classes
pdlang -c --ext-path=externals/descriptors -emit-header patch.pd -o patch.o   # the header names the classes, their setup symbols and the library
```

`build.sh` reads `CC` (native), `WASI_SDK` and `ARM_GNU_BIN` like `examples/host-c/build.sh`, builds every class
(`<outdir>/classes.txt` has one line per class; the script exits 1 and names the first error of a class that does not compile
for the target, and leaves it out), and runs in the build container: `ci/container.sh run sh externals/build.sh native out`.
The header of a patch with externals has a comment block that names each class and its setup symbol and says which library
to link, and declares the `pdlang_ext_*` entry points the object calls and the setup functions it imports (they stay out of
`pdlang.h`: only a patch with externals links a class library); a patch without externals gets no such block.

A class library holds classes only: `libpdlang_ext.a` the built-in ones, a library repository's (below) its own, and none
holds the runtime. The runtime alone is `sh externals/build.sh <target> <dir> --extrt-only`'s `<dir>/libpdlang_extrt.a`,
which only an object that imports the runtime links: one compiled with `-fextrt=external` (docs/CLI.md), or by a pdlang built
without the runtime (no clang at its build). Such an object imports `pdlang_extrt_abi_4`, which only a runtime of the
compiler's own entry-point version defines: build that library from the pdlang checkout of the compiler, since one of
another version fails the link with `undefined reference to pdlang_extrt_abi_4`; it goes after the class libraries, whose
classes call it (`cc ... patch.o <outdir>/libpdlang_ext.a <dir>/libpdlang_extrt.a -lm`). An object that carries the
runtime defines `pdlang_extrt_abi_4` itself, and objects carrying runtimes of two versions fail the link on duplicate
definitions (`multiple definition of 'gensym'`, `make -C tests extlib`).

Link the class library after the object, with your host as in the previous section. The patch is compiled for the same target:

```sh
# native: compile for the baseline x86-64 if the render must match wasm32 bit for bit (a CPU with fused multiply-add
# rounds the patch's own code differently); a library with shared sources (build.sh --shared) links with
# -Wl,--gc-sections, so its helpers that call what the externals runtime does not define (a Pd array's) drop out
pdlang -c -march=x86-64 patch.pd -o patch.o
cc -O2 -I include -o host main.c patch.o <outdir>/libpdlang_ext.a -lm

# wasm32: -lsetjmp, because the externals runtime leaves a refused allocation by longjmp; the engine must run the exception-handling
# proposal (wasmtime 50 does, with no option; the library is built for its new form, docs/TOOLCHAIN.md); wasm-ld gives the
# program a stack of 64 KiB, which -Wl,-z,stack-size=<bytes> raises for a class whose frames need more (fiddle~: below)
pdlang -c --target=wasm32 patch.pd -o patch.o
$WASI_SDK/bin/clang --target=wasm32-wasip1 --sysroot=$WASI_SDK/share/wasi-sysroot -O2 -I include -o host.wasm main.c patch.o \
    <outdir>/libpdlang_ext.a -lsetjmp [-Wl,-z,stack-size=<bytes>]

# thumbv7em: the OWL's device flags; the library needs newlib's libm, and -Wl,--gc-sections drops what the patch does not use
pdlang -c --target=thumbv7em-none-eabihf -fmath=host -fprecision=single patch.pd -o patch.o
arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs -O2 -Wl,--gc-sections \
    -I include -o host.elf main.c patch.o <outdir>/libpdlang_ext.a -lm
```

Each host compile passes `-I include` (the repository's `include/`, where `pdlang.h` is) and finds `patch.h` beside
`main.c`; the header's comment block names the classes and the library.

On wasm32 a C external's frames are on the program's one stack, with the host's own, and wasm-ld makes that stack 64 KiB
unless the link sets it with `-Wl,-z,stack-size=<bytes>`; a call past it traps (under wasmtime: `memory fault at wasm
address ...`). Of the built-in classes and the pdlang-cyclone and pdlang-else libraries' classes, one has a frame past
it: `fiddle~`, whose `sigfiddle_doit` keeps its spectra on the stack, 166,384 bytes on wasm32 whatever its creation
size (clang's `-fstack-usage` on the wasm32 libraries; every other function's static frame is under 16 KiB). A patch with
`fiddle~` traps at 131,072 bytes and renders bit for bit as its native build from 196,608, the least size measured that
renders; the project's tests link it with `-Wl,-z,stack-size=262144`. `sigmund~` takes `4 * (8 + 6 * npts)` bytes of
stack per analysis besides (an `alloca`, on the stack below 400,000 bytes): 24,608 at its default 1024 points, past
64 KiB from `-npts 4096` (98,336 bytes; 393,248 at `-npts 16384`), so a patch with a `sigmund~ -npts` of 4096 or more
links a stack of that plus a few KB: measured under wasmtime, the least that renders bit for bit as the native build is
103,104 bytes at `-npts 4096` and 398,016 at `-npts 16384` (the `alloca` plus 4,768 bytes; 16 bytes less traps), and the
project's tests link 114,688 and 409,600. The pdlang-else classes'
`alloca`s stay under 1,024 bytes (on the stack only below 128 elements). A thumbv7em stack cannot be raised so: there
`fiddle~` is refused, and so is a `sigmund~` whose `-npts` gives an analysis of 4096 points or more (after Pd's
rounding down to a power of two: `-npts 3000` is a 2048-point analysis and builds), its error naming the box, its
analysis size and the stack buffer; `-npts 2048` (49,184 bytes) and the default box build there.

The compliance suite's `EXT_LIB` rows build and run exactly these (with the suite's test host in place of `main.c`) on
`lrshift~` and `choice` patches (`tests/patches/externals/pextlib_*.pd`, `tests/README.md`), and `ci/run.sh cyclone-ext` (one leg with `ci/run.sh else-ext`, for any externals library repository) on the pdlang-cyclone repository's `avg~`
patches with its library alone (no runtime library): native and wasm32 renders are equal bit for bit, and the thumbv7em link is
made but not run. Measured sizes and the soft-double calls the library makes on a Cortex-M4 are in
[OWL-PROFILING.md](OWL-PROFILING.md) section 11.

What a host must know:

- **The runtime's state is a block of the ctx.** A patch with externals has a block named `externals` in its block table,
  sized for its external boxes (a few KB: 4,224 B for `lrshift~` and `bob~` on thumbv7em, 14,928 B natively), which the
  host allocates like any other block (or which `pdlang_ctx_size()` includes in the flat form), and `pdlang_init` starts
  the runtime on it. The header gives its index, `PDLANG_EXT_BLOCK` ([STATE-ABI.md](STATE-ABI.md) "C externals as units").
- **The heap is yours to give.** Every external box of the ctx allocates from one heap, which the host gives
  `pdlang_init_blocks`. `pdlang_heap_size()` (the header's `PDLANG_HEAP_SIZE`) is the least it takes, the boxes' heaps
  (each its descriptor's `heap_ctor` plus `heap_msg`, grown by the constant messages the patch sends it, added): a
  `comb.rev~`'s delay memory makes it 768,080 B, two `choice` boxes' templates 32,800 B; a patch whose boxes allocate
  nothing gives 0. The host puts it where it likes, e.g. the delay memory in SDRAM and the blocks in fast RAM, and may
  give more, so messages of run-time sizes can allocate:

  ```c
  for (int i = 0; i < PDLANG_NUM_BLOCKS; i++) {
      pdlang_block_info_t bi;
      pdlang_block_info(i, &bi);
      blocks[i] = sram_alloc(bi.size, bi.align);
  }
  void *heap = PDLANG_HEAP_SIZE ? sdram_alloc(PDLANG_HEAP_SIZE, 16) : NULL;
  pdlang_init_blocks(blocks, sr, heap, PDLANG_HEAP_SIZE);
  ```

  `pdlang_init(ctx, sr)` places a heap of `pdlang_heap_size()` bytes after the last block (`pdlang_ctx_size()` counts it).
  A heap below the minimum is still used: the start posts `pdlang: the externals heap is <n> bytes, the patch's boxes
  need at least <m>` and `pdlang_ext_failed(ctx)` counts 1, and a box whose constructor it cannot hold is inert. The boxes
  share the heap: a method call that needs more than it has free is dropped and undone with one post, and
  `pdlang_heap_stats(ctx, &stats)` gives its size, the bytes in use, the peak, and the allocations refused and calls
  dropped (`pdlang_heap_stats_t`, `pdlang.h`). The compile names each box that can allocate when a message arrives, with
  the bytes the minimum counts for it, in the warning `ext-message-heap` ([CLI.md](CLI.md) "Warnings"), which
  `-Werror=ext-message-heap` makes an error for a host that must never drop a message.
- **Many ctxs with externals in one process.** Each ctx keeps the runtime's state in its own `externals` block, which the
  object passes on every runtime call, so two patches (each compiled with its own `--symbol-prefix`), or one patch twice,
  run in one program side by side, each ctx rendering what it renders alone. One ctx takes one call at a time; on native
  two ctxs may run on two threads at once (the runtime's pointer to the running state is thread-local), but not their
  `pdlang_init` calls (the classes' setups share the process), nor `pdlang_ext_set_print` (the hook table is the
  process's): set the hooks and run every `pdlang_init` before the threads start. Of the classes pdlang-cyclone and
  pdlang-else describe, only cyclone's `scale` keeps a run-time value process-wide, so two `scale` boxes must not run on
  two threads at once ([DESIGN-extrt-host.md](DESIGN-extrt-host.md) "Threads and many ctxs, measured"). The runtime keeps the addresses of the vectors it was
  given, so a ctx must not move or be copied after `pdlang_init` ([STATE-ABI.md](STATE-ABI.md) lifetime rule 5 and "C
  externals as units").
- **`pdlang_process` takes whole ticks.** A patch with a signal external is processed in multiples of 64 frames; any other
  `n` writes nothing (the example host's 64-frame blocks are fine; a host with 480-frame blocks must stage them).
- **A class that posts inside a message reaches the host's print hook.** A post made while a message runs (`choice` posts
  when its heap is full) goes to `pdlang_host_print` with the label `pdlang_post`; the object then imports it (the
  generated header declares it), so a host must define it whenever a class can post.
- **What fails in `pdlang_init` reaches the ctx's print hook, which the host sets first.** A box whose class the library
  lacks, whose lets differ from its descriptor, or whose constructor outgrows the runtime's object pool or heap is left inert
  (it does nothing, its outputs stay zero) while the rest of the patch runs; `pdlang_init` returns nothing about it. Those
  posts are made outside any message, so they reach only the hook the host gives `pdlang_ext_set_print(ctx, ...)` before
  `pdlang_init` (kept for that ctx's address; without it they are dropped), as does a constructor's own post. A post a
  class's setup makes (cyclone's `maximum~` posts that it is deprecated) reaches no ctx's hook: as in Pd, where a library's setup
  runs before any patch opens, it belongs to the process, not to a patch, and goes only to the runtime's process-wide
  hook (`pdlang_ext_hooks`, below), else it is dropped. The runtime keeps the hooks of 16 ctxs of a
  process at most (`EXTRT_PRINT_HOOKS`): for a 17th, `pdlang_ext_set_print` returns 0 and sets nothing, and that ctx's
  posts go to the runtime's process-wide hook (`pdlang_ext_hooks`, which no generated header declares) or, without one,
  are dropped; a ctx that sets its hook to NULL frees its entry for another. After `pdlang_init`, `pdlang_ext_failed(ctx)` is
  the number of that ctx's failures (0: every external box runs; another ctx's failures are not counted) and
  `pdlang_ext_inert(ctx, k)` is 1 for an inert box `k` (the external boxes numbered from 0 in node order). The object
  defines the three (`<id>pdlang_ext_failed` and so on under `--symbol-prefix=<id>`) and the header `-emit-header` writes for
  a patch with externals declares them:

  ```c
  static void extrt_post(void *ud, int level, const char *line) { (void)ud; (void)level; fprintf(stderr, "%s\n", line); }
  ...
  pdlang_ext_set_print(ctx, extrt_post, NULL);   /* before pdlang_init */
  pdlang_init(ctx, sr);
  if (pdlang_ext_failed(ctx)) fprintf(stderr, "%d C external box(es) failed: see the posts above\n", pdlang_ext_failed(ctx));
  ```
- **The arm runtime and library need no stdio.** The runtime formats its posts itself, so the link needs no `printf` family, `malloc` or syscall
  stub from newlib (only libm, `mem*` / `str*`, `setjmp` / `longjmp` and libgcc's soft-double helpers).
- **The runtime holds no per-patch pools.** Its state (heap, object structs, class, box, let, method, signal and clock
  tables, symbol table and perform chain) is a block the patch gives it: the `externals` block of a ctx-ABI patch's ctx, or
  a zeroed 16-byte-aligned array of the render ABI's module, both laid out from the counts the compiler writes into the
  patch (the header gives them as `PDLANG_EXT_COUNTS` and the block's size as `PDLANG_EXT_BLOCK`; [STATE-ABI.md](STATE-ABI.md)
  "C externals as units"). The runtime's own static storage is the setup pool class setups allocate from and a few words:
  the arm runtime's `.bss` (`build.sh arm <dir> --extrt-only`'s `obj/extrt.o`) is 1,600 B, which `make -C tests extlib`
  checks is under 2,048 B. Neither the runtime nor a library depends on the patch: `build.sh` has no option that sizes the
  runtime for one (an old `--pools-from` is a usage error).
- **The classes are built with `-O2` and IEEE arithmetic**, not with the `-O3 -ffast-math` of the libpd the project compares
  against: `bob~`, a double-precision filter, then agrees with libpd's build of the same source to 160-186 dB SNR rather than
  bit for bit.
- **Libm is the target's**, not `-fmath=host`'s: an external's `log`, `sqrt`, `pow` or `fmod` come from glibc, wasi-libc or
  newlib, so a render may differ between targets by what those libraries' results differ by. The patches of the gate avoid
  such classes and `osc~`'s cosine table.

### Your own external

A class with no built-in descriptor can be compiled from its own: describe its C once, compile the patch with
`--ext-path=<dir>` naming the folder of descriptors, and link the external's C beside the object. `byogain~`
(`crates/pdlang-control/testdata/extpath/src/byogain~.c`, a signal times a gain, its creation argument or its `gain` method's float)
is the example:

```sh
python3 tests/tools/ext_descgen.py --class 'byogain~' --setup byogain_tilde_setup --src 'crates/pdlang-control/testdata/extpath/src/byogain~.c' > mydesc/byogain~.desc
```

The generator runs the C under the externals runtime (in the build container, with `SCRATCH_DIR` set) and refuses a class that calls
what the runtime does not provide (files, the GUI, threads), naming the symbol. The descriptor is a text file of the lets, the
methods, the object size and the heap; the file is named `<class>.desc`. Then compile with the folder and read the header:

```sh gate
pdlang -c --ext-path=crates/pdlang-control/testdata/extpath/descriptors -emit-header tests/patches/extpath/p365a_arg_gain.pd -o "$OUT/gain.o"
grep -E 'byogain' "$OUT/gain.h"
```

```text gate-expect
 *   byogain~  (setup symbol byogain_tilde_setup; loaded from --ext-path, library byo byogain~.c  sha256 6092acd51685a55b3f9abe103dae45cbed8b8ca6424fa4e864ce9990e62531b9  licence unknown)
void byogain_tilde_setup(void);
```

and link the external's C, compiled with `-DPD` (as Pd compiles its externals) against the runtime's `m_pd.h`, beside the
object, which carries the runtime the external calls (`libpdlang_ext.a` for the patch's built-in classes, if any):

```sh
cc -O2 -DPD -I externals/include -c 'crates/pdlang-control/testdata/extpath/src/byogain~.c' -o gain.o
cc -O2 -I include -o host main.c patch.o gain.o <outdir>/libpdlang_ext.a -lm
```

The folders are searched in order, before the built-in descriptors; a descriptor for a built-in class replaces it with an
`ext-descriptor-override` warning naming both, unless it is the built-in descriptor itself (as in `externals/descriptors/`),
which leaves the class built in. A box `cyclone/<class>` finds the descriptor `<class>.desc`. A folder that does not exist, a descriptor that fails validation (the error names the file,
the class and the key) and a class the descriptor describes as one pdlang cannot build are errors; a class with no
descriptor anywhere keeps its `unsupported object class` error, with a note naming the folders searched. `-fcompat=hvcc`
reads no descriptor. The compliance suite's `p365` rows (`tests/cases/extpath.mk`, patches in `tests/patches/extpath/`)
render such `byogain~` patches as libpd does with the same C linked in, its `gain` method a call on the run-time queue.

A whole library of externals is kept the same way in a repository of its own: `pdlang-cyclone` holds cyclone's classes, a
manifest of them, their descriptors and a Makefile (its README has the commands). Its `make lib TARGET=native|wasm32|arm
PDLANG=<pdlang> O=<dir>` builds the classes alone; a patch compiled with `--ext-path=<pdlang-cyclone>/descriptors` (pdlang
embeds no cyclone descriptor) links that library after the object and no runtime library:

```sh
cc -O2 -I include -o host main.c patch.o <dir>/lib/native/libpdlang_cyclone.a -lm
```

An object compiled with `-fextrt=external` also links the runtime alone after the library (`sh externals/build.sh <target>
<extrtdir> --extrt-only`, above): `... <dir>/lib/native/libpdlang_cyclone.a <extrtdir>/libpdlang_extrt.a -lm`.

## Maths from the host (`-fmath=host`)

By default an object computes its transcendental maths with libm (or LLVM's inline expansion of it). With `-fmath=host` it
calls functions of the host instead, so a device can use its own kernels: OWL's firmware, for example, has table-driven
`exp` / `log` / `pow` whose tables it loads at run time, which an object could not embed. The contract:

* **Names and signatures.** For each libm function exp, exp2, expm1, log, log2, log10, log1p, pow, sin, cos, tan, asin,
  acos, atan, atan2, sinh, cosh, tanh, asinh, acosh, atanh, cbrt, erf and erfc, the float version `<name>f` becomes
  `float pdlang_<name>f(float)` and the double one `double pdlang_<name>(double)` (`pow` and `atan2` take two arguments);
  each has the libm function's signature and meaning. hvcc mode computes in float (`pdlang_expf`, ...); `libpd` / `pdlang`
  mode also call double ones where vanilla Pd computes in double (`mtof~`, `ftom~`, `dbtorms~`, the control maths:
  `pdlang_exp`, `pdlang_log`, `pdlang_pow`, ...). `pdlang.h` declares them all; the object's header (`-emit-header`)
  lists every one the object calls, after the hooks.
* **What stays inline.** sqrt, fabs, floor, ceil, trunc, round, rint, nearbyint, copysign, fma, fmod and min / max: they
  are exact, so there is nothing for a host to do better.
* **What the object assumes.** Each import is declared `nounwind willreturn nofree nosync memory(inaccessiblemem: read)`:
  it returns, does not unwind (no C++ exception), frees and synchronises nothing, and reads only memory the object cannot
  see (the host's tables) and writes none (not `errno` either). The object may therefore keep its state in registers across
  a call and drop a call whose result it does not use. LLVM does not know the names, so it never folds a call, even on a
  constant argument. A value the compiler computes itself (the control values of the start-up schedule, e.g. a
  `[loadbang]` into `[mtof]`) is computed when compiling, never by the host.
* **The libm map.** `examples/host-c/hostmath_libm.c` defines every import as its libm function. Linked with it, an
  object built with `-fmath=host` renders exactly what the default build renders (the compliance test suite checks it in
  every mode: the `-fmathhost` rows of `tests/cases/hostmath.mk`, `tests/README.md`).
* Every mode and target accepts the flag. The OWL build uses it with the OWL wrapper's map ("Compiling for the OWL"
  above; [DESIGN-owl-mode.md](DESIGN-owl-mode.md) "Maths on the device").

For example, the signal maths objects of a test probe in hvcc mode need two imports; the header lists them, `pdlang.h`
declares them (with every other import, float and double), and the libm map compiles as plain C, each definition
checked against `pdlang.h`'s prototype:

```sh gate
pdlang -c -fcompat=hvcc -fmath=host -emit-header tests/patches/hostmath/phm_acoustic.pd -o "$OUT/acoustic.o"
grep -A3 'the host must define these maths functions' "$OUT/acoustic.h"
grep -E '^float pdlang_(exp|log)f\(' include/pdlang.h
cc -O2 -Wall -Werror -c -o "$OUT/hostmath_libm.o" examples/host-c/hostmath_libm.c
```

```text gate-expect
/* -fmath=host: the host must define these maths functions of pdlang.h: the object calls them.
 *   pdlang_expf
 *   pdlang_logf
 */
float pdlang_expf(float);
float pdlang_logf(float);
```

Link the host program with both objects and `-lm`: `cc -I include -o host main.c acoustic.o hostmath_libm.o -lm`.

## The ABI from the host's side

The contract is [STATE-ABI.md](STATE-ABI.md); this section is the host's view, with the lines of `main.c` that do it. `main.c` is
the working code; the snippets below are checked to be lines of it.

**The ctx.** You own the patch's state, which pdlang keeps in one or more **blocks**. `pdlang_block_info(0, NULL)` returns how
many blocks the object has and `pdlang_block_info(i, &info)` describes block `i`: its `size` and `align` (16) in bytes, its
`access` class (`PDLANG_ACCESS_SAMPLE` or `PDLANG_ACCESS_CONTROL`) and a ranking `per_sample`. Allocate each block with its
own allocation (a heap with a small fast region then puts the most-touched blocks there: allocate block 0, the hot block,
first, then the control blocks, then the sample blocks smallest first), and free them yourself. pdlang allocates nothing and
keeps no state outside the blocks, so you can run any number of instances of the same patch, each with its own blocks. The
header also has `PDLANG_NUM_BLOCKS` and `PDLANG_BLOCK_<i>_SIZE` for a host that places the blocks statically, and
`PDLANG_BLOCKS_ABI` (2) to tell a header with the block API from one without. A patch with C externals also needs their
heap, `pdlang_heap_size()` bytes at least, 16-byte aligned, which you allocate as you allocate a block (`PDLANG_HEAP_SIZE`
in the header; 0 for a patch without C externals, which takes NULL); "C externals" below says what more of it gives.

```c from=examples/host-c/main.c
void **blocks = (void **)calloc((size_t)nblocks, sizeof(void *));
const uint32_t heap_bytes = pdlang_heap_size();
void *heap = heap_bytes ? aligned_alloc(16, heap_bytes) : NULL;
int placed = blocks != NULL && place_blocks(blocks, nblocks) && (heap || !heap_bytes);
void *ctx = placed ? blocks[0] : NULL; /* the instance handle every other call takes: the hot block */
```

`place_blocks` in `main.c` is the whole helper: it walks `pdlang_block_info` and allocates each block. A host that wants one
flat allocation keeps the older form, `pdlang_ctx_size()` (always a multiple of 16: the blocks and the heap) bytes, 16-byte
aligned, and `pdlang_init(ctx, sr)`: the audio is the same bit for bit (`main.c` builds both ways; `examples/check_example.py`
compares them).

**Init.** `pdlang_init_blocks(blocks, sr, heap, heap_bytes)` (or `pdlang_init(ctx, sr)` for the flat form) sets every part of
the state and everything that depends on the sample rate `sr`. Call it once before the first block. Calling it again resets
the patch (phases, filters, delay lines) as if it had just started. Every other call (`pdlang_process`, `pdlang_send`) takes
the hot block, `blocks[0]`, which is `ctx` in the flat form.

```c from=examples/host-c/main.c
pdlang_init_blocks((void *const *)blocks, sr, heap, heap_bytes);
```

**Process.** `pdlang_process(ctx, out, n)` renders one block of `n >= 1` frames into the host's channel buffers: `out[0]`
points at the left channel's `n` floats and `out[1]` at the right channel's, so the host passes its own buffers and
nothing is copied. `n` may differ from call to call; the audio is the same whatever the partition into blocks. A patch
has at most two output channels (`dac~` 1 and 2). A patch with an `adc~` reads its input through
`pdlang_process_in(ctx, in, out, n)`, where `in[c]` points at input channel `c + 1`'s `n` floats for
`c < pdlang_num_inputs()`; call it when `pdlang_num_inputs()` is above 0. Every object has both calls: `pdlang_process`
of a patch with an `adc~` runs it on silence, `pdlang_process_in` of a patch without one ignores `in`. An input buffer may
be an output buffer too (in place, as an OWL pedal runs); otherwise the buffers must not overlap. The rules are
`docs/STATE-ABI.md`'s "The channel buffers". `main.c` points the two channels at the halves of one block, which it then
writes out left then right:

```c from=examples/host-c/main.c
float *const chans[2] = {block, block + bs}; /* chans[0] = left, chans[1] = right */
```

```c from=examples/host-c/main.c
pdlang_process(ctx, chans, bs); /* writes bs frames into each channel's buffer */
```

**Parameters.** A `[r Name @hv_param min max default]` is a parameter the host sets, and an `@hv_event` receive takes a bang.
The patch describes them: `pdlang_param_info(i, &info)` returns, for entry `i`, the name, the kind (0 parameter
in, 1 parameter out, 2 event in, 3 event out, 4 a plain `[r Name]` the host may send to, 5 a send to the host, listed after the others) and the minimum, maximum and default; `pdlang_param_info(0, NULL)` returns how
many entries there are (0 for a patch without parameters, receives or sends for the host). The loop of `main.c`:

```c from=examples/host-c/main.c
const int32_t nparams = pdlang_param_info(0, NULL); /* NULL: only the count */
for (int32_t i = 0; i < nparams; ++i) {
  pdlang_param_info_t info;
  pdlang_param_info(i, &info);
```

**Messages and parameters in.** `pdlang_send(ctx, index, delay_ms, atoms, n)` queues a message of `n` atoms (`pdlang_atom`:
each a float, `type` 1, or a symbol, `type` 2; `n == 0` is a bang) for the receive whose descriptor entry is at `index` (an
entry of type 0, 2 or 4). What a receive takes: 1 to 4 floats (up to `--max-host-atoms`), a bang, and in the libpd and
pdlang modes `symbol S`, a selector the receive's `[route]` knows with its floats, and a symbol after the first atom
(`--host-atoms=float` builds floats and the `@hv_event` bang only, smaller code for a host that sends nothing else;
[CLI.md](CLI.md)). It returns 1 when the message is queued and 0 when the patch cannot take it (an index of no such
entry, a symbol the patch does not know, a count or kind the receive does not take, `--max-host-pending` messages
already waiting; a patch without host receives refuses everything). `delay_ms` delays it from the current position: `0` means the first sample of the next block. Call it between
`pdlang_process` calls. In the default pdlang mode a host message is sample-accurate (it lands exactly `delay_ms` into
the next block, so `k * 1000 / sr` puts it at sample k), while the messages the patch schedules itself (`del`, `metro`,
`pipe`, ...) run at the start of Pd's 64-sample tick, as in vanilla Pd; `-fcompat=libpd` applies host messages at tick
starts too (docs/STATE-ABI.md, "Host message input"). Any plain `[r name]` of the patch that is connected is addressable the same way, and so are the
MIDI input objects (`notein`, `ctlin`, ...: each listens on a type-4 entry named after its receiver, `__hv_notein`, ...).
A host that sends only floats can call `pdlang.h`'s `pdlang_send_message(ctx, index, delay_ms, floats, n)`, a `static
inline` wrapper that builds the float atoms (at most `PDLANG_SEND_MESSAGE_MAX`, 16) and calls `pdlang_send`: it takes the
same descriptor index, and it is no symbol of the object (the hash-addressed call of that name is gone).

```c from=examples/host-c/main.c
return pdlang_send(ctx, index, 0.0, &a, 1) == 1;
```

```c from=examples/host-c/main.c
if (b == nblk / 2 && b != 0 && pdlang_send_message(ctx, freq_index, 0.0, &freq_b, 1) != 1) return 5;
```

**The range is a contract.** The `min` and `max` of `@hv_param` are promises you make: send values inside them. pdlang
does not clamp. A value outside the range is undefined behaviour in hvcc and in pdlang (some of what pdlang proves at
compile time depends on the range), so a host that takes user input must clamp it itself.

**Messages out.** Two functions are *yours to define*; the generated header lists the ones a patch needs, and a patch that
needs one you did not define fails to link (it never silently drops the message). `pdlang_host_print(ctx, label, ts_samples,
atoms, n)` receives what a `[print label]` prints: `atoms` are bangs, floats or symbols, and the text is yours to format
(the object never formats text, which is why it needs no `printf`; the one exception is `print~`, below).
`pdlang_host_send(ctx, send, ts_samples, atoms, n)` receives the messages of the MIDI output objects, of an
`[s Name @hv_param]` and of a plain `[s Name]` you name with `--host-send=Name`: `send` is the index of the send's
descriptor entry (type 1 or 3 for an extern send, 5 for a MIDI output or `--host-send` send, `__hv_noteout`, ...), so
`pdlang_param_info(send, &info)` names it, and each atom is a float
(`pdlang_atom` type 1; a bang is `n == 0`). The example uses `pdlang_host_print` only; `pdlang_host_send` is described in
STATE-ABI.md, "Host output", and is not exercised by this guide's example.

**`[print~]`.** In `-fcompat=libpd` and `-fcompat=pdlang` (hvcc has no such object) a patch with a `[print~ label]`
needs a third function of yours, `void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s)`, which a
patch without one never needs. A `bang` or a float `n` into the `[print~]` posts the signal's last 64-sample block,
once for a bang and `n` times, one per tick, for a float. The object formats the text itself (a `%.4g` of its own, so
there is still no `printf` or libc in the object) and calls the hook at the end of each armed tick with `s` holding
what Pd's console shows for it, nine lines each ended by a newline: `label:` and eight rows of eight values, each
value followed by two spaces. `s` is valid only during the call, and `ts_samples` is the tick's end, in the unit of
`pdlang_host_print`'s. A host that prints each line the way it prints a control `print`'s:

```c
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s) {
  (void)ctx;
  const float ms = (float)(1000.0 * (double)ts_samples / 48000.0);
  for (const char *e; *s && (e = strchr(s, '\n')); s = e + 1) printf("[@ %.3f] %.*s\n", ms, (int)(e - s), s);
}
```

A label of more than 64 bytes, and a `print~` in a patch with a block unit (`fft~`, ...), a `block~` or `switch~` canvas
or a `; pd dsp` message, are refused by name. The block of a thumbv7em object costs about 2.7 KB of code
(STATE-ABI.md, "`print~`: the `pdlang_host_print_str` import").

```c from=examples/host-c/main.c
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms,
                       int32_t n) {
```

Rules to keep: one ctx must not be used by two threads at once; the sample rate is fixed per `pdlang_init`; do not read or write
the ctx yourself (its layout changes between versions).

## An editor host (`-fhost-gui`)

An editor that previews a patch (a wasm32 build in a browser, say) wants every GUI box to behave as in Pd: the user
moves a slider, clicks a toggle or a message box, types into a number box, and sees each box's value change, with no
hidden `[r ...]` or `@hv_param` boxes written into the patch. Build the patch with `-fhost-gui` (libpd or pdlang mode;
hvcc mode refuses it):

```sh
pdlang -fhost-gui --target=wasm32 patch.pd -c -o patch.o -emit-header
```

The object then lists the patch's GUI and message boxes in a table (`bng`, `tgl`, `hsl`, `vsl`, `nbx`, `hradio`,
`vradio`, the old dials `hdl` / `vdl`, ELSE's `knob`, `floatatom`, `symbolatom`, `listbox`, `msg`, `vu`), takes a
user action on any of them and reports each box's displayed value. The whole contract is docs/STATE-ABI.md "Host GUI
table" and "Host GUI input and display"; this is the walk-through.

**Read the table once, after `pdlang_init`.** Each entry has the box's id, its index path from the root canvas
(`"12"` for root box 12, `"7/3"` for box 3 of the sub-patch or abstraction instance at root box 7, the indices the
file's `#X connect` lines use), its class and whether it takes input (`PDLANG_BOX_IN`) and reports a value
(`PDLANG_BOX_OUT`). An editor that has the file computes the same ids from the records and maps each to its index:

```c
int32_t box_index(const char *id) {
  for (int32_t i = 0; i < pdlang_box_count(); i++) {
    pdlang_box_info_t info;
    if (pdlang_box_info(i, &info) && strcmp(info.id, id) == 0) return i;
  }
  return -1;
}
```

**Send the user's action.** `pdlang_gui_input(ctx, index, delay_ms, atoms, n)` is what the mouse or keyboard does in
Pd: the box takes the value and outputs it, through its outlet and its send name. No atoms is a click (a `tgl` flips, a
`bng` bangs); one float sets a toggle, slider, number box, radio, dial, knob or `floatatom`; one symbol (`type` 2) a
`symbolatom`; up to 4 floats and symbols a `listbox`. A slider's or knob's float is clipped to its range and a radio's
truncated to a cell, as the pointer could reach them; a number box takes the typed value as it is. A message box takes
`pdlang_box_click(ctx, index, delay_ms)`, which runs it as Pd's click does (`$1` is 0). Both answer 1 when the action
is queued and 0 when the box cannot take it (an index out of range, a `vu`, a float into a `bng`, a symbol the patch
does not know, ...); the timing is `pdlang_send`'s ("The ABI from the host's side"): call them between `pdlang_process`
calls, `delay_ms` 0 being the first sample of the next block.

```c
pdlang_atom v = {.type = 1, .f = 64.0f};
pdlang_gui_input(ctx, box_index("3"), 0.0, &v, 1); /* set the slider at root box 3 to 64 and output it */
pdlang_box_click(ctx, box_index("5"), 0.0);        /* click the message box at root box 5 */
```

**Show the values.** Define `pdlang_host_gui`: the object calls it at the end of `pdlang_process`, after all the
call's `pdlang_host_print` lines, once for each box whose value changed during the call, in table order, with the
value the box would output (a `vu`'s two values, rms and peak; no atoms for a `bng` that banged). The first
`pdlang_process` call reports every box's value once, so the editor learns what the patch's `loadbang` left. Changes
within one call are merged: three slider moves in one block give one call with the last value. The atoms are valid
during the call only.

```c
void pdlang_host_gui(void *ctx, int32_t index, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n) {
  pdlang_box_info_t info;
  pdlang_box_info(index, &info);
  printf("%s %s:", info.cls, info.id);
  for (int32_t i = 0; i < n; i++) {
    if (atoms[i].type == 1) printf(" %g", (double)atoms[i].f);
    else printf(" %s", atoms[i].s);
  }
  printf("\n");
}
```

A box the build does not lower in its form (a `symbolatom` or `listbox` with a send or receive name) is built as
without the flag and warned about (`host-gui-box`, docs/CLI.md "Warnings"): it takes no input and reports nothing. Add
`-Werror=host-gui-box` if your editor must not offer a box that does nothing. The compliance suite's host
`tests/host.c` (built with `-DHOST_GUI`) is a complete editor host of this kind, checked against Pd box by box.

## Diagnostics and exit codes

A successful compile prints nothing and exits 0. Any failure exits 1, writes no output file and leaves an existing output as it
was. Errors in the patch are printed the way `clang` prints them: `file:line:col: error: message [code]`, the source line, a
caret, and `note:` lines. Positions and columns start at 1. A message is printed whole on its line, however long, and each note
is a separate fact on a line of its own; only on a terminal is a line longer than the terminal's width wrapped, with its rest
indented. The code at the end of an error is the rule the patch breaks, a stable name: [DIAGNOSTICS.md](DIAGNOSTICS.md) says
what each one means and what to change.

An object that does not exist:

```sh gate-fail
pdlang -c examples/host-c/typo.pd -o "$OUT/typo.o"
```

```text gate-expect
examples/host-c/typo.pd:2:14: error: unknown object class 'oscc~' [unknown-class]
#X obj 30 30 oscc~ 440;
             ^
examples/host-c/typo.pd:2:14: note: did you mean 'osc~'?
examples/host-c/typo.pd:2:14: note: object 0 at canvas position (30, 30)
1 error generated.
```

The last line is clang's count of the compile's diagnostics. A compile reports every box it refuses, not only the first
(up to `-ferror-limit=`, 20 by default), and a refused patch that another `-fcompat=` mode builds says so in a `help:`
line under its first error (CLI.md, "Diagnostics").

An object that exists in Pure Data and that pdlang does not compile (here `pd~`):

```sh gate-fail
pdlang -c examples/host-c/expr.pd -o "$OUT/expr.o"
```

```text gate-expect
examples/host-c/expr.pd:3:14: error: unsupported object class 'pd~': pdlang does not lower it yet [unsupported-class]
#X obj 30 70 pd~;
             ^
examples/host-c/expr.pd:3:14: note: object 1 at canvas position (30, 70)
examples/host-c/expr.pd:3:14: note: see docs/OBJECTS.md for the objects pdlang compiles
1 error generated.
```

For a program that reads the diagnostics, `-fdiagnostics-format=json` prints one line of JSON on standard error (a list of
objects with `file`, `line`, `column`, `severity`, `code`, `message` and `notes`, and, for a diagnostic at a box, a `box`
object with the box's `object` number, `class`, `text`, canvas position `x` and `y`, sub-patch path `canvas` and the
abstraction `instances` it is inside; docs/CLI.md "Diagnostics" has the whole form):

```sh gate-fail
pdlang -fdiagnostics-format=json -c examples/host-c/typo.pd -o "$OUT/typo.o"
```

```text gate-expect
[{"file":"examples/host-c/typo.pd","line":2,"column":14,"severity":"error","code":"unknown-class","message":"unknown object class 'oscc~'","notes":["did you mean 'osc~'?","object 0 at canvas position (30, 30)"],"box":{"object":0,"class":"oscc~","text":"oscc~ 440","x":30,"y":30,"canvas":[],"instances":[]}}]
```

A mistake on the command line starts with `pdlang: error:`:

```sh gate-fail
pdlang --sample-rate 48000 examples/host-c/tone.pd
```

```text gate-expect
pdlang: error: unknown argument: '--sample-rate'
pdlang: note: did you mean '--max-sample-rate'?
pdlang: note: the sample rate and the block size are set by the host at run time (pdlang_init, pdlang_process), not when compiling
```

```sh gate-fail
pdlang examples/host-c/tone.pd examples/host-c/typo.pd
```

```text gate-expect
pdlang: error: more than one input file: 'examples/host-c/tone.pd', 'examples/host-c/typo.pd'
pdlang: note: pdlang compiles one patch at a time
```

Where the error is in a sub-patch or an abstraction, or comes from the later stages of compilation, the position is not known yet:
the line is `file: error: message` and the box is named by its number in the file and its position on the canvas
(`object N at canvas position (x, y)`).

Some constructs compile with a warning, printed as an error is and ending with the warning's name. Vanilla Pd reads only the
name of a `[s freq x2]`; pdlang (in `libpd` and `pdlang` mode) drops the extra word too and says so:

```sh gate
cd "$OUT"
printf '#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 330;\n#X obj 10 70 s freq x2;\n#X obj 100 10 r freq;\n#X obj 100 70 osc~;\n#X obj 100 120 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n' > sextra.pd
pdlang -c sextra.pd -o sextra.o
```

```text gate-expect
sextra.pd:4:14: warning: `s` (object 2): the word `x2` after the name `freq` is ignored (Pd's `s` reads only its name) [-Wextra-arguments]
#X obj 10 70 s freq x2;
             ^
1 warning generated.
note: 1 -Wextra-arguments
```

`-Wno-extra-arguments` silences it; `-Werror` (every warning) or `-Werror=extra-arguments` (this one) makes it an error, and the
compile fails and writes nothing:

```sh gate-fail
cd "$OUT" && pdlang -Werror -c sextra.pd -o sextra_strict.o
```

```text gate-expect
sextra.pd:4:14: error: `s` (object 2): the word `x2` after the name `freq` is ignored (Pd's `s` reads only its name) [-Werror,-Wextra-arguments]
#X obj 10 70 s freq x2;
             ^
1 error generated.
```

Three more warnings name a box that has no effect in the compiled patch. `dropped-box`: a box with no connection, no name and
no effect without input, of a class pdlang does not lower (an `openpanel`, a `key`, a `#X listbox` record), is left out.
`dropped-unknown-class`: the same for a box of a class neither hvcc nor vanilla Pd knows (a typo, a missing abstraction); it keeps
the `did you mean` note. `host-symbol-receive`: a `symbolatom` or `listbox` with no incoming connection whose receive name
nothing in the patch sends to never outputs, because the host sends floats and bangs only. A number box, toggle, bang or
slider whose receive name has no sender in the patch is not warned about: it is a host receiver, set by `pdlang_send`
at its `pdlang_param_info` entry's index. A plain `[r NAME]` is a host receiver only when you name it, `--host-receive=NAME` (or
every one with `--host-receive-all`, as hvcc and libpd do); a connected one that nothing in the patch sends to and that you do
not name never fires and is warned, `unexposed-receive`, with the flag that exposes it in the text; a `--host-receive` name no
receive uses is `unused-host-receive`. Each obeys `-Wno-<name>` and `-Werror=<name>`; under `-Werror=dropped-box` or
`-Werror=dropped-unknown-class` the box is the error it was.

Two more drop a whole chain of boxes, in libpd and pdlang mode, when it holds a box pdlang does not lower; one warning names
the chain's first box and how many boxes it drops. `never-fires`: a chain that never sends on a device with no GUI, keyboard or
file dialog, started by a slider, toggle, bang or number box with no receive name, no init value and nothing wired into it, a
message box nothing is wired into, an `openpanel` or a `key` (the `pd color` sub-patch of Pd's own `output~` is one). A box
that also gets a message from elsewhere stays. `display-chain`: a box such as `env~` whose output only reaches number, list or
message boxes and the arithmetic between them, nothing audible, sent, written or printed, or a symbol or list box with no
send name that only displays what a live box sends it. A chain that compiles as it is
stays, with no warning; both warnings obey `-Wno-<name>` and `-Werror=<name>`.

[CLI.md](CLI.md) has the full list of options and warnings, the exit codes (0 for success, 1 for any error) and what is
positioned.

## Which objects work

[OBJECTS.md](OBJECTS.md) is the list, generated from the project's status file: for every object, whether every form of it
compiles (`full`) or only the forms pdlang has tested (`subset`; any other form is refused), and how its output compares with
hvcc's on native and on wasm32.

## Known limits

What you cannot do yet, or that differs from what you may expect:

* **Objects.** `fexpr~` is lowered in libpd / pdlang mode only (hvcc has none), with integer, fractional and run-time
  history indices (`$x1[-1.5]`, `$x1[-$x2]`) read as Pd reads them; a run-time index builds with the
  `fexpr-run-time-index` warning, as pdlang does not make Pd's console post when it leaves the history.
  `tabread~` and `tabread4~` are lowered in libpd / pdlang mode only, over a table nothing in the patch writes or sends to
  but one `tabwrite~`. `tabwrite~` is lowered in libpd / pdlang mode only, as the one writer of its table, driven by `bang`,
  `start` and `stop`, when Pd runs every reader of the table before it (a writer Pd runs first is refused).
  `tabosc4~` is lowered in libpd / pdlang mode only, over such a table of 2^k + 3 points (any other size outputs zeros,
  as in Pd), its frequency a signal or a float; a float into its phase inlet sets the phase at the next 64-sample tick
  start, as in Pd (in pdlang mode a host message that arrives mid-tick waits for that tick start too); `set` is not
  supported yet.
  `tabplay~` is lowered in libpd / pdlang mode only, over such a table, driven by `bang`, a float, a list `onset length`
  and `stop`; its right (done) outlet bangs at the next tick start after a play ends, as in Pd; `set` is not
  supported yet.
  cyclone's `bitsafe~` is lowered in hvcc mode only. Not supported: `tabhead`, `bang~`, `lorenz~`. For many other objects only the
  tested forms compile ([OBJECTS.md](OBJECTS.md)). Patches built on features outside what hvcc supports are out of scope.
* **Libraries.** Of the 69 patches of the OWL patch library that hvcc compiles, 45 match hvcc's output under pdlang's tests
  today ([STATUS.md](STATUS.md)); the others stop at an error that names the cause.
* **Channels.** Output is stereo: `dac~` channels 1 and 2. More outputs are not supported.
* **Host messages** carry up to `--max-host-atoms` atoms (4 by default, at most 12): floats, a bang, and in the libpd and
  pdlang modes symbols and selectors (a symbol after the first atom in at most 4 atoms); in `hvcc` mode typed element
  lists reach only a receive feeding `[print]`s. `pdlang_send` returns 0 for a message the patch cannot take, and a host
  must look at it. Messages out (`pdlang_host_send`) carry floats or a bang.
* **Delay lines**, the C externals' heaps and `pdlang` mode's choice of the 1-word `osc~` are fixed at compile time for the highest
  sample rate you will use: 96 kHz by default, 48 kHz for thumbv7em; change it with `--max-sample-rate=<hz>`. Initialising
  at a higher rate gives shorter delays than hvcc's (never an access outside the ctx; see STATE-ABI.md, "Delay lines"), an
  external whose buffers grow with the rate may find its heap full (DESIGN-externals.md, `heap_sr`), and a constant `osc~`
  of at least 1/512 of the built rate, which runs the 1-word kernel, can drift slightly from Pd's: `[osc~ 220]` run at
  192 kHz differs from libpd by at most 3.5e-05 when built for 96 kHz, and not at all when built with
  `--max-sample-rate=192000` (DESIGN-compat.md, `osc-1word`).
* **Sample rates below 8 kHz.** The compile-time proofs that bound some timed control (delays, `metro`) hold for 8 kHz and
  above; below it, two events that are close in time may be ordered differently from hvcc's (STATE-ABI.md, "Timed plans below the
  sample-rate floor").
* **Numbers.** pdlang computes maths functions with the target's standard library (`libm`), so link with `-lm` (with
  `-fmath=host` the host's functions instead, "Maths from the host"). Results can differ
  from hvcc's in the last bits where hvcc uses its own approximations; they are measured with the 90 dB bar, not required to be
  identical. Native, wasm32 and ARM use different libms, so the same patch can differ slightly between them (the example's two
  files above are bit-identical; that is not promised for every patch).
* **Native objects** are compiled for the CPU of the machine that runs `pdlang` (its model and features), so link and run them on
  a machine of the same kind; there is no option to choose another CPU. The wasm32 and thumbv7em objects do not depend on the
  machine.
* **ARM** is compiled and linked for the Cortex-M4F with the hard-float ABI (`FPv4-SP-D16`: no double precision instructions), and
  it is **not run** by the project. Nobody has measured its audio against hvcc's yet.
* **Compiler options.** `-O0` to `-O3` and `-g` change nothing. There is no linking, one input file, no standard input.
* **Warnings** about a box in a sub-patch or an abstraction have no file position (as errors there).
* **Thread safety.** A ctx is not thread safe; distinct ctxs are independent.
* **Operating systems.** The project builds and tests on Linux only.
* **Not tested here.** A wasm32 program in a browser or an AudioWorklet, and anything on a microcontroller.

## What is and is not checked

The commands marked `gate` and `gate-fail` in this file are the ones `ci/run.sh example` runs, in the order they appear here,
from the repository root, with `pdlang` the driver of the commit under test. A `gate-fail` block must exit with status 1 and write
no output file, and a `text gate-expect` block must equal the output of the command above it. The `c from=` snippets must be lines
of `examples/host-c/main.c`. The page [OBJECTS.md](OBJECTS.md) must equal what `python3 tests/tools/gen_objects.py` makes from
`docs/STATUS.md`.

The commands of [C externals](#c-externals) are not marked `gate`: the compliance suite runs their equivalents (the library
for the three targets and its checks, `make -C tests extlib`; the native and wasm32 renders and the thumbv7em link, the
`-extlib` rows).

The command and snippets of [An editor host](#an-editor-host--fhost-gui) are not marked `gate` either: the suite's
`tests/cases/hostgui.mk` rows build each `tests/patches/hostgui/` patch with `-fhost-gui` and run it with
`tests/host.c -DHOST_GUI`, natively, against Pd; a wasm32 build of three of them under wasmtime was run by hand when
the section was written.

Not run by the gate, and run once by hand when this guide was written: `ci/container.sh shell`, the `cargo build --release` and
`pdlang --version` lines of [Install](#install) (the gate builds with `cargo build`, the debug profile), and the `export` and
`mkdir` lines. The table of requirements for a plain `cargo build` is read from `docs/TOOLCHAIN.md` and the Cargo files and has
not been tried on a machine without the image.
