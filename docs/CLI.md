# pdlang command line

`pdlang` is a compiler driver in the style of `clang`: one input patch, one output file, options in any order.
This page describes the public driver. The internal commands the test harness drives are listed at the end.
For a walk-through from install to a host program, read [USER-GUIDE.md](USER-GUIDE.md); this page is the reference.

```
pdlang [options] <file.pd>
```

A successful compile prints nothing but its warnings, on standard error ("Warnings" below). In `libpd` and `pdlang` mode, for
example, a `#X connect` that names a box, an outlet or an inlet that does not exist is dropped, as vanilla Pd drops it ("connection
failed"; the patch still compiles), with a warning at the record naming what is missing:

```
p.pd:5:1: warning: `#X connect 0 3 1 1`: [osc~] (object 0) has no outlet 3 (it has 1); the connection is dropped, as vanilla Pd drops it ("connection failed") [-Wdropped-connection]
#X connect 0 3 1 1;
^
```

(inside a sub-patch or an abstraction too: the position is in that file; hvcc mode refuses such a patch, as hvcc does, with
`error: ... hvcc refuses the patch` at the record, unless another diagnostic refuses it first). In the same modes a `#X connect`
that repeats an earlier one of its canvas (same source, outlet, destination and inlet) is dropped, as vanilla Pd drops it ("io pair
already connected"; Pd keeps one connection), with a `repeated-connection` warning (hvcc mode keeps both connections and says
nothing, as hvcc does). A failed compile writes no output file, and an output that already exists is left as it was.

## What the driver produces

| Command | Output | Default name |
|---|---|---|
| `pdlang a.pd` or `pdlang -c a.pd` | object file | `a.o` |
| `pdlang -S a.pd` | assembly | `a.s` |
| `pdlang -c -emit-llvm a.pd` | LLVM bitcode | `a.bc` |
| `pdlang -S -emit-llvm a.pd` | textual LLVM IR | `a.ll` |

The default name is the input's name without its directory and `.pd`, with the new extension, in the current directory (as clang does).
There is no link step: the object is meant to be linked into a host program (`docs/STATE-ABI.md`).

### Which ABI the object exports

The object always exports pdlang's persistent-state ABI (`docs/STATE-ABI.md`), every entry point of `include/pdlang.h`
whatever the patch: `pdlang_ctx_size`, `pdlang_ctx_max_sr`, `pdlang_init`, `pdlang_init_blocks`, `pdlang_process`,
`pdlang_num_inputs`, `pdlang_process_in`, `pdlang_send`, `pdlang_param_info`, `pdlang_block_info`, `pdlang_heap_size`
and `pdlang_heap_stats`. One the patch does not use is a stub (no host messages: `pdlang_send` refuses every call; no
parameters: `pdlang_param_info` has 0 entries; no C externals: `pdlang_heap_size` is 0 and `pdlang_heap_stats` fills zeros;
no audio input: `pdlang_num_inputs` is 0 and `pdlang_process_in` ignores `in`; STATE-ABI.md "Entry points").
The process entry points take the host's channel buffers as pointer arrays: `pdlang_process(ctx, float *const *out, n)` with
`out[0]` = left and `out[1]` = right, and `pdlang_process_in(ctx, const float *const *in, float *const *out, n)`
(`docs/STATE-ABI.md` "The channel buffers").
The host messages are the receives exposed to the host: those with an extern attribute (`@hv_param`, `@hv_event`, `@raw`, `@owl`),
the MIDI input names, a value GUI's receive nothing in the patch sends to, and the plain receives `--host-receive` names (every
connected one with `--host-receive-all`, hvcc's and libpd's rule). Any other receive is internal to the patch.
No flag selects another ABI. The older render ABI exists only behind the internal `render-emit*` commands (see the end of this page).
`-emit-header` writes a C header for the object that includes the shared header `include/pdlang.h` (the whole ABI,
`PDLANG_CTX_ABI`; compile with `-I <pdlang>/include`) and lists the entry points the object exports: every entry point of
`pdlang.h`, for every patch (one the patch does not use is a stub, [STATE-ABI.md](STATE-ABI.md) "Entry points").

## Options

`pdlang --help` (`-h`) prints the everyday options, marked **(everyday)** below, in groups (input and output,
optimisation, modes, warnings, host exposure) with a few example command lines, in one screen: at most 24 lines of at
most 80 columns, the size of a default terminal (the bar `driver::opts::HELP_SCREEN`, which a unit test holds the text
to). `pdlang --help-all` prints the full reference: every option of this table, the unmarked ones only there.

| Option | Meaning |
|---|---|
| `-c` **(everyday)** | Compile to an object file (the default). |
| `-S` **(everyday)** | Compile to assembly. With `-emit-llvm`, textual LLVM IR. |
| `-emit-llvm` **(everyday)** | Emit LLVM IR: bitcode with `-c`, text with `-S`. |
| `-o <file>` **(everyday)** | Write the output to `<file>`; may appear anywhere on the line. With `-S`, `-o -` writes to standard output. An output (also the header and the dependency file) in a directory that does not exist, or two outputs given the same name, is an error and nothing is written. |
| `-I <dir>` **(everyday)** | Add `<dir>` to the folders searched for abstractions. Repeatable; `-I<dir>` also works. A relative `<dir>` is relative to the current directory. The folders are searched after the patch's own folder and its `declare -path` folders: in command-line order in `libpd` / `pdlang` mode (vanilla Pd's `-path` list), last first in `hvcc` mode (hvcc's `-p`). In `libpd` / `pdlang` mode a root `declare -path D` with no folder `D` beside the patch also finds `D` in the first `-I` folder that has it, as Pd does; hvcc mode ignores it, as hvcc does. A `<dir>` that does not exist is ignored, as clang does. The orders: [DESIGN-parser.md §2.20](DESIGN-parser.md). `-MD` lists the abstractions found through `-I`. |
| `--ext-path=<dir>` | Add `<dir>` to the folders searched for C external descriptors (docs/DESIGN-externals.md, "The descriptor path"). Repeatable; `--ext-path <dir>` also works. For each class the loaded patch names, the first `<dir>/<class>.desc` in command-line order is loaded (a file of exactly that name, whatever the filesystem's case rule: on macOS `clip~` does not load `Clip~.desc`; no other descriptor in the folders is read, so one that fails validation fails only a patch that uses its class), before the built-in descriptors, and a box of that class is lowered from it as a unit (a signal let), a control class (none) or both (no signal outlet, and a message outlet or a clock), as a built-in one is (libpd and pdlang mode; `-fcompat=hvcc` reads none and refuses the class). A loaded descriptor for a built-in class replaces it with the warning `<patch>: warning: the descriptor '<file>' replaces the built-in descriptor of the class '<class>' (externals/descriptors/<class>.desc) [-Wext-descriptor-override]`. Errors: a `<dir>` that does not exist (`the --ext-path directory '<dir>' does not exist or is not a directory`, in every mode: unlike `-I`, a mistyped folder is not ignored), a descriptor that fails validation (``<file>: descriptor of `<class>`: key `<key>`: ...``; one whose optional `format <n>` line, 1 when absent, is newer than this pdlang reads is refused by its format before any other key, ``key `format`: format <n> is newer than this pdlang reads (<newest>): a newer pdlang reads it``), one named for another class, and one of a class the lowering cannot build (a clock beside a signal outlet and a message outlet, a send from `perform`); a class with no descriptor keeps its `unsupported object class` error with the note `no '<class>.desc' in the --ext-path directories (...)`. `-emit-header` names a loaded class's setup symbol and its descriptor's `library` line: its C is linked by the user, not `externals/build.sh`. The render commands take it too (`harness/plibpd.py --pdlang-arg=--ext-path=<dir>`). |
| `--embed-file=<file>` | Embed the sound file `<file>` (relative to the current directory) in the object for every `soundfiler read` the load cascade sends whose file name finds it (libpd and pdlang mode; [DESIGN-soundfiler.md](DESIGN-soundfiler.md) sections 4-6). Repeatable. The read's name is looked up in the root patch's folder, then in each `-I` folder in order (`declare -path` and an abstraction's folder are not searched yet); the found file must be `<file>`. The read is done at compile time as Pd does it at load (flags `-skip`, `-resize`, `-maxsize`, one table per channel): each table it writes becomes a constant table of the file's points, its outlets send their values at load, and Pd's posts (`error: [soundfiler] read: ...`, `warning: soundfile ... truncated ...`) are printed at load as `print` lines. A `<file>` that does not exist is `pdlang: error: no such file: '<file>'`; one no read uses is warned (`unused-embed-file`). The decoder reads WAVE (PCM 16 / 24 bit, float 32, `WAVE_FORMAT_EXTENSIBLE`) and AIFF / AIFF-C (16 / 24 bit, `NONE`, `sowt`, `fl32`) with Pd's arithmetic, bit-exact; CAF, NeXT, 8-bit and 64-bit files are refused by name. Refused too, naming the soundfiler: `soundfiler write`, `-ascii` and `-raw` reads (and a `.txt` file), a read Pd answers with its usage error, a read into a name that is no table of the patch (Pd reads nothing: a mistake), a table not declared by one `#X array`, more than one load-time read into one soundfiler, a soundfiler that may get a message after load (a run-time read: a receive the host can send to, a timing object, ...), and one inside an abstraction. `-MD` does not list an embedded file yet. hvcc mode ignores it (`soundfiler` keeps hvcc's refusal). The render commands, `dev queue-diag` and `dev route` take it too (`harness/plibpd.py --pdlang-arg=--embed-file=<file>`; a missing `<file>` is a usage error there, exit 2). |
| `-fembed-files`, `-fno-embed-files` | Embed every sound file a load-time `soundfiler read` names, as `--embed-file` does for one: a read whose file is not found (or not a sound file Pd reads) fails at load as Pd's does (outlets `0 0 0 0 l` and 0, tables untouched, Pd's `error:` line printed) and is warned (`soundfile-not-found`); a read whose name the compile cannot work out is not embedded (`soundfile-not-embedded`) and keeps the refusal. Without either option every `soundfiler` keeps its refusal and the object is byte-identical to a build without them. The last of the two flags wins; the render commands, `dev queue-diag` and `dev route` take both. |
| `--target=<triple>` **(everyday)** | `wasm32` (`wasm32-unknown-unknown`), `thumbv7em-none-eabihf` (Cortex-M4F, or the Cortex-M7 with `-mcpu=cortex-m7`; hard-float calling convention), or the host triple (the default, as clang: no `--target` is a host object, which does not link into a device image). Any other triple is an error. `-target <triple>` and `--target <triple>` also work. `-emit-header` writes the triple into the header and stops a C compile for another architecture (below), so a host object meant for a device is caught at the C compile, not at the link. For `wasm32` and `thumbv7em-none-eabihf` every function the object defines or calls is `nounwind` (`-S -emit-llvm` prints the attribute): pdlang's code never unwinds, so a thumbv7em object's unwind table has only `EXIDX_CANTUNWIND` entries and it references no ARM EHABI personality routine (`__aeabi_unwind_cpp_pr0` / `pr1`), which would pull libgcc's unwinder and `abort` into a bare-metal link. A host object keeps its `.eh_frame` entries, so a C++ host's exception thrown from a hook the object calls can pass through it. |
| `-march=<cpu>` | The CPU the host target's code is generated for, as clang's `-march`: `native` or no flag is this host's CPU with its features (what every release before the flag did); any other value is an LLVM CPU name, used with that CPU's own default features. On an x86_64 host the names are clang's x86_64 list (`x86-64`, `x86-64-v2` .. `-v4`, `haswell`, `znver4`, ...); `-march=x86-64` is the x86_64 baseline (SSE2, no FMA), the CPU gcc builds for with no `-march`. Another name is refused, in clang's words: `pdlang: error: unknown target CPU '<cpu>'` and the note `valid target CPU values are: ...` (LLVM itself only warns and then aborts on an unknown CPU, so pdlang checks first); on a host that is not x86_64 only `native` is accepted. With `--target=wasm32` (whose CPU is fixed: `generic`) or `--target=thumbv7em-none-eabihf` (whose CPU is chosen with `-mcpu=`, below; clang's `-march=` there names an architecture such as `armv7e-m`, not a CPU) any `-march=` is `pdlang: error: unsupported option '-march=' for target '<triple>'`. The last `-march=` wins; only the joined form exists, as in clang. The CPU decides which instructions LLVM may use, so it can change how a fused multiply-add is computed (hvcc mode's `llvm.fma.f32`: one `vfmadd` on an FMA CPU, a call to libm's `fmaf` on `x86-64`); the optimisation pipeline's cost model (e.g. the loop vectoriser's width) follows it too (the CPU is the TargetMachine's: `-S -emit-llvm` prints no `target-cpu` / `target-features` attributes, so `opt` needs it as `-mcpu=`, "Reproducing the mid-end with `opt`" below). The internal `render-emit-mul` / `render-emit-ctx` commands take it too (their `-wasm` / `-arm` forms refuse it). |
| `-mcpu=<cpu>` | The CPU the `thumbv7em-none-eabihf` target's code is generated for, as clang's `-mcpu`: `cortex-m4` (the default, and no flag: FPv4-SP-D16, `+vfp4d16sp`, the OWL2's STM32F4) or `cortex-m7` (FPv5-D16, `+fp-armv8d16`, as gcc's `-mfpu=fpv5-d16`: the OWL3's STM32H7, with double precision). The list is `pdlang_codegen::ARM_CPUS`. The CPU is used by the whole pipeline: the optimisation passes' TargetMachine, the object, `-S` and `-emit-llvm` (the TargetMachine's CPU: the IR carries no `target-cpu` / `target-features` attributes). The calling convention (hard float), the triple, the header and the symbols do not change, and without `-mcpu` (or with `-mcpu=cortex-m4`) the object is byte for byte the one earlier releases wrote. On the M7 `llvm.maxnum` / `llvm.minnum` / `llvm.floor` (`max~`, `min~`, `clip~`, `wrap~`, ...) are one `vmaxnm` / `vminnm` / `vrintm` each, where the M4F calls newlib's `floorf` (in hvcc mode `max~`, `min~`, `clip~`, `vcf~`, `vd~` and `expr~`'s `max` / `min` are built for the M4F as libm's `fmaxf` / `fminf` in compares and selects, no newlib call; in libpd / pdlang mode `max~`, `min~` and `clip~` are libpd's own compares and selects instead, a `vcmp` and a select (`vsel` or an IT-block `vmov`) each, never a libm call; in pdlang mode (`minmax-nm`, docs/DESIGN-compat.md) the M7 turns them into `vmaxnm` / `vminnm`, and a `clip~` with constant bounds in order is built as one max and one min for the M7 but as libpd mode's compare-and-select for the M4F, whose compares of one input LLVM shares between the `clip~` that read it: Wavefolder's process function has libpd mode's 17 `vcmp` / `vmrs` pairs on the M4F, and 3 `vcmp`, none in the sample loop, with 10 `vmaxnm` and 10 `vminnm` on the M7), and double-precision maths (initialisation) is `.f64` instructions instead of `__aeabi_d*` calls. Another name is `pdlang: error: unknown target CPU '<cpu>'` with the note `valid target CPU values are: cortex-m4, cortex-m7` (clang's words for an unknown `-march` CPU; clang's own thumbv7em text, `unsupported argument '<cpu>' to option '-mcpu='`, names no valid value). With the host target `-mcpu=` is `pdlang: error: unsupported option '-mcpu=' for target '<host triple>'`, as clang says on x86_64 (the host CPU is `-march=`); with `--target=wasm32` too, whose CPU is fixed (`generic`; clang would take a wasm CPU name there). The last `-mcpu=` wins; only the joined form exists. The internal `render-emit-mul-arm` / `render-emit-ctx-arm` commands take it too (their native and `-wasm` forms refuse it). |
| `-O0` `-O1` `-O2` `-O3` `-Os` **(everyday)** | The LLVM IR optimisation level, run in-process before every output (object, assembly, bitcode, textual IR) on every target; the last `-O` wins. `-Os` optimises for size, as clang's `-Os` does on LLVM 23 (which has no `default<Os>`): the `-O2` pipeline below with every defined function marked `optsize` (the passes and the code generator read it; Arm's cost model then runtime-unrolls no loop), and pdlang's size choices: no full-tick copy of a tick run's loop (the mid-end's `split_tick_runs`, which doubles a pd-mode run's body) and `-fsample-unroll=1` unless a `-fsample-unroll=` is given anywhere in the command line. It is accepted on every target and in every mode; hvcc's test-osc in hvcc mode is 384 / 360 bytes of thumbv7em `.text` at `-Os` (cortex-m4 / cortex-m7) against hvcc's 1056 (BENCH.md "Cortex-M runtime unrolling"); hvcc mode's `.text` bar (no larger than hvcc) is read on an `-Os` build (the bench's `pdlang-hvcc-Os` column), its speed bar on the default build. `-Oz` is not accepted. `-O0` runs no pipeline; `-O1`, `-O2`, `-O3` run LLVM's `default<O1>`, `default<O2>`, `default<O3>`, with loop vectorisation at `-O2` and `-O3` only, as clang does, except that no level runs the SLP vectoriser (it slows per-sample bodies with feedback) and every `simplifycfg` keeps loops and does not speculate blocks (`crates/pdlang-codegen/src/midend.rs`). pdlang adds no fast-math flag at any level (only `-ffast-math`, below, adds one); at `-O1` .. `-O3` LLVM may mark an operation `nnan` / `ninf` / `nsz` where it has proved the fact (e.g. a product of an integer converted to float), which never changes a result, so the audio output does not depend on the level (checked by `harness/sweep.py`). **Unlike clang, the default (no `-O`) is `-O2`**: a patch compiler is used for its output, and the internal `render-emit-*` commands use `-O2` too. `-S -emit-llvm` (and `-c -emit-llvm`'s bitcode) writes the module as the pipeline leaves it, before code generation, as clang does: no code generator runs for it, so it holds nothing the code generator's own IR passes would change (on x86-64 loop strength reduction and CodeGenPrepare rewrite the loops' address arithmetic). The internal `render-emit-*` commands' `.ll` is not this text: they write it after emitting their object, so it holds those passes' changes. `-print-pipeline-passes` and `-Xclang -disable-llvm-passes` (below) give the pipeline and its input. The code generator's own level is the same at every `-O` (native: aggressive; wasm32, thumbv7em: default). |
| `-print-pipeline-passes` | Print the new-pass-manager pipeline the `-O` level runs (`midend::pipeline`), one line in the text `opt -passes=` takes, on standard output, and exit 0 without compiling: an input file may be given and is not read, and no output is written (clang's `-mllvm -print-pipeline-passes` prints the same way, then writes an empty output file; `opt -print-pipeline-passes` prints and exits). `-mllvm -print-pipeline-passes`, clang's spelling, is the same flag; `-mllvm` takes no other value yet (`pdlang: error: unknown argument: '-mllvm <value>'`, with a note naming the one it takes). The text is the same for every target (LLVM 23's `default<On>`, with pdlang's changes listed at `-O` above), and `-Os` prints `-O2`'s, as clang does (the size comes from the `optsize` attributes `-Xclang -disable-llvm-passes` shows). At `-O0` pdlang runs no pipeline and prints an empty line; clang prints its `-O0` pipeline there (`always-inline`, the coroutine passes, ...), which pdlang does not run. The target and CPU flags are still checked (`-mcpu=` without `--target=thumbv7em-none-eabihf` is an error). |
| `-Xclang -disable-llvm-passes` | With `-emit-llvm` (`-S`: text, `-c`: bitcode): write the module as the `-O` level's pipeline receives it, as clang's `-Xclang -disable-llvm-passes` does: the lowering's module stamped for the target, then pdlang's own steps before the pipeline, in their order (`midend::prepare`): every function `nounwind` on wasm32 and thumbv7em (at every level); at `-O1` .. `-O3` the full-tick copy of each pd-mode tick run's loop (`split_tick_runs`, which finds the lowering's block names and so must run before any pass), or at `-Os` every defined function marked `optsize`; on thumbv7em the sample loops' unroll metadata of `-fsample-unroll=` (at 2 and 8 the mid-end runs the pipeline on a copy of the module to find the loops the cost model unrolls). No pass and no code generator runs on it. `-Xclang -disable-llvm-optzns` is the same. Without `-emit-llvm` it is `pdlang: error: '-Xclang -disable-llvm-passes' needs '-emit-llvm'`; `-Xclang` takes no other value (`pdlang: error: unknown argument: '-Xclang <value>'`). |
| `-g` | Accepted. No debug information is emitted yet. |
| `-MD` | Write a make dependency file `<output>.d` listing the patch and every abstraction it loads. |
| `-MF <file>` | With `-MD`, write the dependency file to `<file>`. |
| `-emit-header[=<file>]` **(everyday)** | Also write a C header for the object (default: the output's name with `.h`). The header `#include "pdlang.h"`s, the shared header in the repository's `include/` folder (a host compiles with `-I <pdlang>/include`), which declares the types, every entry point (unprefixed), every host hook and every `-fmath=host` import in one `extern "C"` block, and `#define PDLANG_CTX_ABI 3`, raised on every incompatible change to anything it declares (a host can stop with `#if PDLANG_CTX_ABI != 3` / `#error`; [STATE-ABI.md](STATE-ABI.md) "The C headers"). The object's header adds only what is per patch: a comment listing the entry points the object defines (all of them, the same for every patch), the hooks the host must define and the maths imports it calls; the target check below; for a ctx module `PDLANG_BLOCKS_ABI 2`, `PDLANG_NUM_BLOCKS`, `PDLANG_BLOCK_<i>_SIZE` and `PDLANG_HEAP_SIZE` (the least C externals heap `pdlang_init_blocks` takes, 0 for a patch whose boxes allocate nothing); the C externals block; and with `--symbol-prefix=<id>` the declarations of the `<id>pdlang_*` entry points. A header file named `pdlang.h` (from `-o pdlang.o` or `-emit-header=pdlang.h`) would include itself instead of the shared header and is an error, `cannot write the header '<path>': it has the name of the shared header it includes; name it with '-emit-header=<file>'`, with nothing written. The header defines `PDLANG_TARGET_TRIPLE` as the object's normalized triple (`"thumbv7em-unknown-none-eabihf"`, `"wasm32-unknown-unknown"`, or the host's, e.g. `"x86_64-unknown-linux-gnu"`) and checks the C compile that includes it: a compile whose architecture is not the object's stops with `#error "pdlang: the object of this header was compiled for <triple>, but this C compile is for <architecture>"`, naming both. The object's architecture is the compiler macro of its target: `__x86_64__`, `__aarch64__`, `__wasm32__`, or for thumbv7em `__ARM_ARCH_7EM__` with `__ARM_PCS_VFP` (a soft-float Cortex-M compile, `-mfloat-abi=soft` / `softfp`, has no `__ARM_PCS_VFP` and is refused: the object passes floats in VFP registers). A host triple of another architecture gets the macro and no check. Defining `PDLANG_NO_TARGET_CHECK` before the `#include` (`-DPDLANG_NO_TARGET_CHECK`) skips the check, e.g. for a tool that reads the declarations without linking the object. The header of a patch with C externals (libpd and pdlang mode) also has a comment block that names each class with its setup symbol and the class library to link (`libpdlang_ext.a`, which `sh externals/build.sh native\|wasm32\|arm <outdir>` builds; the target named is the object's; the object carries the externals runtime, and one built with `-fextrt=external` also links `libpdlang_extrt.a`, `build.sh <target> <outdir> --extrt-only`), and declares the `pdlang_ext_*` entry points the object calls and the `<class>_setup` functions it imports from that library ([USER-GUIDE.md](USER-GUIDE.md) "C externals"); a patch without externals gets none of it. |
| `-fdiagnostics-format=clang\|json` | Diagnostics as text (the default) or as one line of JSON on standard error. |
| `-ferror-limit=<n>` | clang's flag: stop after `<n>` errors (default 20; `0`: no limit). A compile reports every box the lowering refuses, not only the first ("Every refusal" below); at the limit, when one more refusal was found, it prints clang's `fatal error: too many errors emitted, stopping now [-ferror-limit=]` and stops. A value that is not a non-negative integer is clang's `pdlang: error: invalid integral value '<v>' in '-ferror-limit=<v>'`. The last one wins. |
| `-W<name>`, `-Wno-<name>` **(everyday)** | Turn the warning `<name>` ("Warnings" below) on (every warning is on by default) or off. `-Wall`, `-Wextra` and `-Weverything` turn every warning on. |
| `-Werror` **(everyday)**, `-Werror=<name>` | Make every warning, or `<name>` (which it also turns on), an error: it prints as `error: <text> [-Werror,-W<name>]`, the compile fails with exit code 1 and writes no output file (nor header or dependency file). `-Wno-error=<name>` keeps `<name>` a warning under `-Werror`; `-Wno-error` undoes `-Werror`. For one name the last of its own flags wins, and its own error setting beats `-Werror` / `-Wno-error`, in any order, as in clang. A `-W` option that names no warning is clang's `pdlang: warning: unknown warning option '-W<x>' [-Wunknown-warning-option]`; the compile goes on. |
| `-fcompat=hvcc\|libpd\|pdlang` **(everyday)** | Which reference pdlang follows where vanilla Pd and hvcc behave differently: `pdlang` (the default: `libpd` mode with faster kernels that stay virtually indistinguishable from vanilla Pd, each listed in DESIGN-compat.md "pdlang-mode deviations"), `libpd` (vanilla Pd 0.56-5's kernels and rules, matching the libpd library) or `hvcc` (hvcc's output; pass it to match an hvcc build); [DESIGN-compat.md](DESIGN-compat.md) lists what it covers. Any other value is an error naming it, with the note `the values are: hvcc, libpd and pdlang (the default)`; the old spelling `-fcompat=pd` is refused with `invalid value 'pd' in '-fcompat=pd'; it was renamed 'libpd'`. There is no OWL mode: the OWL build is a mode with the device flags, `-fcompat=pdlang` (or `hvcc`) `--target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math` (USER-GUIDE.md "Compiling for the OWL"), and `-fcompat=owl` is refused with `pdlang: error: invalid value 'owl' in '-fcompat=owl'` and the note `pdlang: note: the OWL build is -fcompat=pdlang or -fcompat=hvcc with --target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math`. |
| `-ffast-math`, `-ffinite-math-only` | Off by default. With `-fcompat=hvcc`, every `llvm.maxnum.f32` / `llvm.minnum.f32` call (the maths of `max~`, `min~`, `clip~` and every other kernel that calls them) carries LLVM's `nnan` flag, and nothing else in the IR changes. On a target with no max / min instruction (Cortex-M4F's FPv4-SP) the per-sample ones are built as compares and selects with or without the flag, and the code generator emits a compare and a select in place of a call to newlib's `fmaxf` / `fminf` for the rest; on the Cortex-M7 (`-mcpu=cortex-m7`), whose `vmaxnm` / `vminnm` compute IEEE maxNum / minNum, the calls are those instructions with or without the flag, and the object does not change (measured on 3 OWL library patches). The output is the same unless a NaN reaches one of those calls. In `libpd` / `pdlang` mode the flag has no effect (their kernels rely on IEEE arithmetic) and the driver prints clang's `pdlang: warning: argument unused during compilation: '-ffast-math' [-Wunused-command-line-argument]` (naming the flag given) and the note `pdlang: note: '-ffast-math' has an effect only with '-fcompat=hvcc'`. `-fno-fast-math` and `-fno-finite-math-only` turn it off; the last of the four flags wins, as in clang. |
| `-fmath=libm\|host` | Where the transcendental maths comes from. `libm` (the default): libm functions and LLVM's maths intrinsics, as every release before the flag. `host`: every call the object would make to one of exp, exp2, expm1, log, log2, log10, log1p, pow, sin, cos, tan, asin, acos, atan, atan2, sinh, cosh, tanh, asinh, acosh, atanh, cbrt, erf, erfc (float or double, a libm call or its `llvm.*` intrinsic) is a call to the host's `pdlang_<libm name>` instead: `pdlang_expf` for `expf` / `llvm.exp.f32`, `pdlang_pow` for `pow` / `llvm.pow.f64`, with the libm function's signature. The object leaves each one undefined and the host defines it (its own kernels, or libm: `examples/host-c/hostmath_libm.c`); `include/pdlang.h` declares them all and `-emit-header` lists every one the object calls. The exact operations (sqrt, fabs, floor, ceil, trunc, round, rint, nearbyint, copysign, fma, fmod, min / max) stay inline. LLVM does not know the names, so it never folds or rewrites such a call; with the libm map the output is the default build's, sample for sample (the `-fmathhost` rows of `tests/cases/hostmath.mk`). Every mode and target accepts it. Another value is `pdlang: error: invalid value '<v>' in '-fmath=<v>'` with the note `the values are: libm (the default) and host`. The last `-fmath=` wins. The host contract: USER-GUIDE.md "Maths from the host". |
| `-fprecision=double\|single` | The floating-point width of the maths that vanilla Pd computes in double, in `libpd` and `pdlang` mode (docs/DESIGN-inexact.md section 5). `double` (the default): Pd's double, the exact build. `single`: binary32, Pd's formula with float constants, the float libm function (`expf`, `logf`; with `-fmath=host` the imports `pdlang_expf`, `pdlang_logf` in place of `pdlang_exp`, `pdlang_log`) and float arithmetic in Pd's order; faster where the FPU is single precision (Cortex-M4F: no soft-double `__aeabi_d*` calls), and not Pd's output bit for bit: a `single` build is judged by tolerance against the default build (`harness/inexact/tolerance.py`, the `single:` limits of `harness/inexact/limits.tsv`), never by the exact gates. It moves to binary32: the signal and control `mtof`, `ftom`, `dbtorms`, `rmstodb`, `dbtopow` and `powtodb` objects; `vd~` / `delread4~` (the binary32 interpolation in `libpd` mode too) and the `ms` factor of `vd~` / `delread~`; `tabread4~` with an onset; `tabosc4~`'s phase; `vcf~`'s q coefficients; `hip~`'s coefficient; control `line`'s value, `tabread4`, `array sum` / `quantile` / `random`'s draw; `env~`'s window and dB output; and the double functions of `expr`, `expr~` and `fexpr~`. Time stays double (the queue's Pd time, `line`'s, `timer`'s, delay and pipe times, threshold~'s period), as do integer results (`random`'s range) and every compile-time value (DESIGN-inexact.md section 5.4). hvcc mode computes in binary32 throughout: `single` changes nothing there and `double` is refused, `pdlang: error: '-fprecision=double' is not supported with '-fcompat=hvcc': hvcc mode is single precision`. Another value is `pdlang: error: invalid value '<v>' in '-fprecision=<v>'` with the note `the values are: double (the default) and single`. The last `-fprecision=` wins. It composes with `-fmath=host` and `-ffast-math`. |
| `-fsample-unroll=1\|2\|4\|8` | On `thumbv7em-none-eabihf`: the most the mid-end unrolls a per-sample loop of a run-time trip count (the host's frame count) by. `1` (the default at `-Os`): every sample loop stays rolled, the smallest code. `2`: a sample loop LLVM's Cortex-M cost model would runtime-unroll is unrolled by 2, the remainder sample straight-line. `4` (the default at `-O1` .. `-O3`): the cost model's own choice, by 4 with the remainder unrolled. `8`: a sample loop the cost model would runtime-unroll is unrolled by 8, the remainder of up to 7 samples unrolled too; each doubling of the value roughly doubles such a loop's code (2N - 1 copies of its body), so 8 costs about twice the loop code of 4 (hvcc's test-osc, hvcc mode: `.text` 1324 -> 2432 bytes on the Cortex-M4; a loop the cost model unrolls by only 2 grows more, `speed/test-03-fire` 1504 -> 4552; BENCH.md "`-fsample-unroll=`"). On the device 8 is mixed against 4 (measured on the device: up to 17% fewer cycles on some Cortex-M4 probes, up to 4% more on some Cortex-M7 ones). Unrolling is faster on the device and larger; a loop the cost model leaves alone (a body with a libm call, or over its size limit) stays rolled at every value, and a loop of a constant trip count (a full 64-sample tick run) is unrolled as the cost model says. The output does not move. Native and wasm32 objects are the same for every value. The default is 4 for speed: on the device measurements 4 is the best overall on the Cortex-M7 and close to the best on the Cortex-M4 (8 is better there only on `bp~`), while 8 adds 416-2,360 bytes over 4 on each probe and 16 is not worth its size (BENCH.md "Cortex-M runtime unrolling"). Code size is `-Os`'s job: hvcc mode's `.text` bar is read on an `-Os` build, where the unroll is 1, so a default build may exceed hvcc's patch code (hvcc's test-osc, hvcc mode: 1324 bytes at the default against hvcc's 1056, 384 at `-Os`). Another value (16 too) is `pdlang: error: invalid value '<v>' in '-fsample-unroll=<v>'` with the note `the values are: 1, 2, 4 and 8 (the default: 4)`. The last `-fsample-unroll=` wins. |
| `--host-block-multiple=<K>` | The host's promise that every `pdlang_process` / `pdlang_process_in` call's frame count `n` is a multiple of `<K>`: `1` (the default: no promise), `2`, `4`, `8`, `16`, `32` or `64`. Each call then runs `n & -K` frames, so a loop over the call's frames has a trip count LLVM knows to be a multiple of `K`, and a sample loop unrolled by a count that divides `K` carries no remainder code. A host that keeps the promise gets the same output. A call that breaks it is memory-safe: it is a call of `n & -K` frames, the frames after them left unwritten and the patch's clock advanced by `n & -K` only; a call of fewer than `K` frames returns at once and changes nothing ([STATE-ABI.md](STATE-ABI.md) "Host block multiple"). It pays on thumbv7em, where the sample loops are runtime-unrolled (`-fsample-unroll=`): hvcc's test-osc, hvcc mode, Cortex-M4 `.text` 1324 -> 832 bytes at `K` = 4 or 8 (the default unroll 4), 2432 -> 1392 at `K` = 8 with `-fsample-unroll=8` (2000 at `K` = 4: a loop unrolled by 8 still needs a remainder), 700 -> 524 at `K` >= 2 with `-fsample-unroll=2`; a rolled loop (`-fsample-unroll=1`, `-Os`) only pays the mask and its guard, 4-6 bytes (BENCH.md "Host block multiple"). The native object shrinks too (test-osc, x86-64: 1738 -> 1434 bytes at `K` = 4), and a wasm32 object, whose loops LLVM does not unroll, grows by the mask (514 -> 519 bytes of code). Every mode and target accepts it; the render ABI ignores it. With `K` = 1 the object is byte-identical to a build without the flag. Another value is `pdlang: error: invalid value '<v>' in '--host-block-multiple=<v>'` with the note `the values are: 1 (the default), 2, 4, 8, 16, 32 and 64`; the last one wins. The render commands take it too (`--host-block-multiple=<K>`; the compliance suite's `HOST_MULT.<patch> := <K>` row argument passes it, tests/README.md). |
| `-fextrt=embed\|external` | How the `-c` object of a patch with C externals (a box of `externals/build.sh`'s classes, or of an `--ext-path` library) carries their runtime, `externals/extrt/extrt.c` (the `pdlang_ext_*` functions the object calls and `pdlang_extrt_abi_<n>`). `embed`: the runtime is linked into the object, each of its definitions in a COMDAT group `pdlang_extrt_<n>.<name>` (on ELF in a section of its own too), so the host links only the class libraries (`externals/build.sh`'s `libpdlang_ext.a` or a `--classes` library) and objects of several patches keep one copy of it. `external`: the object imports the runtime, byte for byte the object of a pdlang built without it, and the host links `externals/build.sh <target> <dir> --extrt-only`'s `libpdlang_extrt.a` after the class libraries. Without the flag: `embed` on an ELF or wasm32 target when pdlang carries a runtime for it, else `external`, silently: on a Mach-O target always (Mach-O has no COMDAT groups), and on every target from a pdlang built without clang (docs/TOOLCHAIN.md "The externals runtime in pdlang"). `-fextrt=embed` where the runtime cannot be linked in is an error naming why, e.g. `pdlang: error: -fextrt=embed: this pdlang was built without the C externals runtime for 'x86_64-unknown-linux-gnu' (no clang at $PDLANG_EXTRT_CLANG or $LLVM_SYS_231_PREFIX/bin/clang when pdlang was built); use -fextrt=external`, and writes no object. A patch without C externals gives the same object under both values, and the IR (`-emit-llvm`), assembly (`-S`) and `-emit-header` do not move. Every mode and target accepts it. Another value is `pdlang: error: invalid value '<v>' in '-fextrt=<v>'` with the note `the values are: embed and external (the default: embed where the target and this pdlang can carry the runtime, else external)`. The last `-fextrt=` wins. The `render-emit-*` commands always embed where they can. |
| `--max-sample-rate=<hz>` | The highest rate the build is sized for (default 96000; 48000 for `thumbv7em-none-eabihf`): every `delwrite~` table and C external's heap (STATE-ABI.md, DESIGN-externals.md), and pdlang mode's `osc-1word` bound, Pd's exactly up to it, maybe drifting above (DESIGN-compat.md). |
| `--symbol-prefix=<id>` | Prepend `<id>` to the names of the entry points the object **defines** — the render ABI's `pdlang_render`, and the ctx ABI's `pdlang_ctx_size`, `pdlang_ctx_max_sr`, `pdlang_init`, `pdlang_init_blocks`, `pdlang_num_inputs`, `pdlang_process`, `pdlang_process_in`, `pdlang_send`, `pdlang_param_info`, `pdlang_block_info`, `pdlang_heap_size`, `pdlang_heap_stats` — so two patches compiled with different prefixes (`--symbol-prefix=a_`, `--symbol-prefix=b_`) link into one binary without colliding (`a_pdlang_init`, `b_pdlang_init`, ...). `<id>` is a C identifier prefix: ASCII letters, digits and underscore, not starting with a digit; another value is `pdlang: error: invalid value '<id>' in '--symbol-prefix=<id>'`. The default is empty: the names are exactly today's, so the default object and header are bit-identical to a build without the flag. The host-**defined** hooks `pdlang_host_print`, `pdlang_host_print_str` and `pdlang_host_send`, and `-fmath=host`'s maths imports (`pdlang_expf`, ...), are **never** prefixed: the host provides them and coexisting patches share them (per-patch hooks are a possible later addition). `-emit-header` declares the prefixed entry points and lists the unprefixed hooks (`pdlang.h` declares them), matching the object. The last `--symbol-prefix=` wins. The contract: [STATE-ABI.md](STATE-ABI.md) "Symbol prefix". |
| `--text-line-cap=<n>` | The most lines a `text` written at run time holds (`text set` / `insert` / `delete`, `text define`'s `clear` / `set` / `addline`; libpd and pdlang mode), an integer in 1..1024; default 64. Every mode stays static: a text's lines are a compile-time cap, so the text's state cells (`2 + n * (W + 1)` words, `W` its widest line shape) and the code that unrolls over its lines (`text search`, `text sequence`, the insert and delete shifts) grow linearly with `n`. A write that would make line `n` + 1 is dropped, and the first one of the text posts `text NAME: line capacity <n> full: write dropped` (the `text-line-cap` row of [DESIGN-compat.md](DESIGN-compat.md)); a `-k` text with more than `n` lines is refused. Another value is `pdlang: error: invalid value '<v>' in '--text-line-cap': ...`; the last one wins. With no flag the object is byte-identical to a build without it. hvcc mode accepts the flag and ignores it (it has no written text). The render commands, `dev queue-diag` and `dev route` take it too (`--text-line-cap=<n>`; `harness/plibpd.py` and `harness/pdref.py` pass it with `--pdlang-arg=--text-line-cap=<n>`). Measured at the largest value: a one-writer, one-reader `text get` or `text search` patch lowers and compiles at 1024; a `text sequence` patch passes the run-time queue's size bound up to 908 and is refused (`the run-time control queue's dispatch program would need more than 50000 statements`) above it. |
| `--max-pending-messages=<n>` | The pool cap of a run-time queue delay (`pipe`, `delay`, `metro`, ...; libpd and pdlang mode), an integer in 1..4096 (4096 is the largest value accepted); default 256 in libpd and pdlang mode. A delay whose pending count a rule proves at most `n` keeps a pool of `max(8, bound)` slots and never drops; a delay no rule bounds by `n` keeps a pool of exactly `n` slots: a message scheduled into a full pool is dropped, and the box's first drop posts `<class>: pending capacity <n> full: message dropped` (the `delay-pool-cap` warning below; the `delay-pool-cap` row of [DESIGN-compat.md](DESIGN-compat.md)). A count proven at most 8 is never capped, at any `n`. The pool is data walked by run-time loops, so code size and compile time are about flat in `n` (TralfamadorianDelay, pdlang mode, native `-c`: 50464 B / 0.26 s at 64, 51040 B / 0.28 s at 256, 50912 B / 0.49 s at 4096; [DESIGN-delay.md](DESIGN-delay.md) "The pool as data"); state grows by one word per slot plus `ceil(n / 32)` bitmap words per capped delay ([STATE-ABI.md](STATE-ABI.md) 4r). Another value is `pdlang: error: invalid value '<v>' in '--max-pending-messages': ...` (above 4096 or 0: `must be 1..4096`); the last one wins. With no flag (or `=256`) the object is byte-identical to a build without it. hvcc mode accepts the flag and ignores it: hvcc's `__delay` keeps 8 slots, and a delay no rule bounds by 8 keeps exactly hvcc's pool of 8, a message scheduled into a full pool dropped silently (no post, as hvcc's `__delay` does built without asserts; hvcc's own build with asserts aborts there), with the `delay-pool-cap` warning naming 8; a flushed delay no rule bounds is refused. The render commands, `dev queue-diag` and `dev route` take it too (`--max-pending-messages=<n>`). |
| `--max-message-depth=<n>` | The most nested outlet calls one event makes in a synchronous message loop or procedure that nests them (libpd and pdlang mode), an integer in 1..1000; default Pd's 1000 (`STACKITER`), 128 with `--target=thumbv7em-none-eabihf`. The outlet call that would be the event's `n`-th nested one fails as Pd's 1000th does: it and every later outlet call of the event post `error: stack overflow` and deliver nothing until the event returns. Each nested level of such a loop is a native call on the target, and on thumbv7em one is up to 456 bytes of stack, so Pd's 1000 (up to 500 levels) would overflow an OWL patch's stack; 128 allows at most 64 (the `message-depth` row of [DESIGN-compat.md](DESIGN-compat.md)). A loop-free chain is not counted (as at 1000). Another value is `pdlang: error: invalid value '<v>' in '--max-message-depth': ...` (above 1000 or 0: `must be 1..1000`: a deeper limit is not Pd's); the last one wins. With no flag a native or wasm32 build is byte-identical to a build without it. hvcc mode accepts the flag and ignores it (hvcc's C recursion has no limit). The render commands, `dev queue-diag` and `dev route` do not take it (they build at 1000). |
| `--host-atoms=<kinds>` | The host messages a host receiver takes through `pdlang_send`, one setting for the whole build. `all` (the default), in libpd and pdlang mode: what a Pd receive accepts, each as `[r NAME]` passes it on: 1 to 4 floats, a bang, `symbol S` of a symbol the patch knows (its symbol table), and each selector of a `route` the receive feeds, alone or with 1 to 3 floats; an arm the receiver's boxes cannot take is left out ([DESIGN-host-abi.md](DESIGN-host-abi.md) section 2). `float`: 1 to 4 floats, and a bang only to an `@hv_event` receiver (and the MIDI input names), as builds before the bang, symbol and selector arms; a bang, symbol or selector call answers 0 by the entry's kind mask, and `pdlang_send` has no symbol lookup, the smallest object for a host that sends floats only. An OWL build passes `--host-atoms=float` (`.text`: [OWL-PROFILING.md](OWL-PROFILING.md) section 26; adding it to OwlProgram's build is a change to OwlProgram). Another value is `pdlang: error: invalid value '<v>' in '--host-atoms': must be float or all`; the last one wins. In libpd and pdlang mode `all` also takes a symbol after the first atom (`1 x 2`, `foo 1 bar`). In hvcc mode `all` takes a bang into any receiver (`hv_sendBangToReceiver`) and, into a receiver whose first boxes are all `[print]`s, hvcc's typed element lists of 1 to 4 elements; `float` builds the object hvcc mode built before these arms ([DESIGN-host-abi.md](DESIGN-host-abi.md) sections 2 and 9). The render commands, `dev queue-diag` and `dev route` take it too (`--host-atoms=<kinds>`; the compliance suite's `HOST_ATOMS.<patch> := float` row argument passes it, tests/README.md). |
| `--max-host-pending=<K>` | The most host messages pending at once, in every mode: an integer in 1..65535, default 256. The run-time queue reserves `K` nodes for host messages, and `pdlang_send` answers 0 for a message sent while `K` are pending (the (K+1)-th before a `pdlang_process` call delivers them), as for the 257th at the default. A reserved node costs `2 + P` words of ctx in hvcc mode and `3 + P` in libpd and pdlang mode (`P` the plan's payload width, at least 5 in a plan with a host receiver; [DESIGN-host-abi.md](DESIGN-host-abi.md) section 3), so a host that sends a few messages per block saves most of a small patch's ctx: OwlProgram's wrapper sends at most one message per parameter and button per block, which 16 covers. Only a patch with a host receiver reserves nodes. Another value (an empty one too) is `pdlang: error: invalid value '<v>' in '--max-host-pending': ...` (0 or above 65535: `must be 1..65535`); the last one wins. With no flag (or `=256`) the object is the one a build without it writes. The render commands, `dev queue-diag` and `dev route` take it too (the compliance suite's `HOST_PENDING.<patch> := <K>` row argument passes it, tests/README.md). |
| `--max-host-atoms=<N>` | The most atoms of one host message, in every mode: an integer in 1..12, default 4. `pdlang_send` answers 0 for a message of more than `N` atoms; a host receiver takes lists of 1..`N` floats (a list arm per count) and, in libpd and pdlang mode at `--host-atoms=all`, each selector its first boxes take with 0..`N`-1 floats. A message with a symbol after its first atom, and hvcc mode's typed element lists, stay at most min(`N`, 4) atoms. Each queue node's payload is the plan's widest target, `N` + 1 words in a plan with a host receiver (the atoms, then the header), so each step of `N` past 4 costs one ctx word per node. Past 4 a symbol atom 0's id is carried in payload word 0 instead of the header's bits 16-31 ([DESIGN-host-abi.md](DESIGN-host-abi.md) section 3). Another value (an empty one too) is `pdlang: error: invalid value '<v>' in '--max-host-atoms': ...` (0 or above 12: `must be 1..12`); the last one wins. With no flag (or `=4`) the object is the one a build without it writes. The render commands, `dev queue-diag` and `dev route` take it too (the compliance suite's `HOST_MAX_ATOMS.<patch> := <N>` row argument passes it, tests/README.md). |
| `--host-receive=<name>[,<name>...]` **(everyday)** | Expose these plain receives (`r` / `receive` with no attribute) to the host, in addition to the receives exposed whatever the flags (an extern attribute `@hv_param` / `@hv_event` / `@raw` / `@owl`, a MIDI input name, a value GUI's receive nothing sends to). Repeatable; the names add up. A name holding `$0` is the root file's receive written so: `--host-receive='$0-freq'` (quoted for the shell, which would expand `$0` itself) exposes `[r $0-freq]` of the root canvas or one of its sub-patches, reading `$0` as the root's number (1001 in every mode); the host still addresses it by the expanded name (`1001-freq`, in the descriptor and for `pdlang_send`). A receive inside an abstraction instance has that instance's own `$0` and is named by its number (`--host-receive=1002-freq`). Each takes `pdlang_send` (a bang and 1 to `--max-host-atoms` floats, and at `--host-atoms=all` the symbols and selectors that option lists) and has a type-4 `pdlang_param_info` entry ([STATE-ABI.md](STATE-ABI.md)); a named receive that also has in-patch senders is exposed as well, every one named (only the run-time queue's own bounds can leave one out, with their cause; under `--host-receive-all`, where nobody chose the names, at most 8 global and 2 `$0` names per patch with in-patch senders are exposed). Every other connected receive is internal: with an in-patch sender its values are the patch's own (no `pdlang_send` target, no descriptor entry); with none it never fires (warning `unexposed-receive`, at the receive). In a patch with an `s` / `send` whose right inlet is connected (a nameless `[s]`, its name set at run time), libpd and pdlang mode expose a named receive with an in-patch sender as above, and a receive with none is no host receiver (that `s` may send to it), with no warning; hvcc mode, which rejects that wire, gives such a patch no plain host receivers. A name no receive of the patch uses warns (`unused-host-receive`). An empty name (`--host-receive=`, `a,,b`) is `pdlang: error: argument to '--host-receive' is missing` / `invalid value '<v>' in '--host-receive': a receive name is empty`. A deviation from hvcc and libpd in every mode ([DESIGN-compat.md](DESIGN-compat.md) `host-receive`). The render commands, `dev queue-diag` and `dev route` take it with the same meaning and the same default. |
| `--host-send=<name>[,<name>...]` **(everyday)** | Pass the messages sent to these names by plain sends (`s` / `send` with no attribute) and by message boxes' `;` parts to the host too, in every mode: each such message calls `pdlang_host_send` with the index of the name's type-5 `pdlang_param_info` entry, at the dispatch's timestamp, before the in-patch receives of the name, as an extern send (`@hv_param`, ...) does ([DESIGN-host-abi.md](DESIGN-host-abi.md) section 6; [STATE-ABI.md](STATE-ABI.md) "Host output"). The message is a bang or 1 to 4 floats; any other one (a symbol, more floats) is refused at compile time, naming the flag and the name. Repeatable; the names add up. A name an extern send also uses is that send's host output already (its own entry), and its plain sends make no call. A patch with such a send is built on the run-time queue, as one with an extern send. A plain send nothing connects into never sends, so it is no use of its name: no entry, no hook, no run-time queue; nor is one only an unfed message box connects into. A message box's `;` part is a use only when the box can send: a connection enters it or, in libpd / pdlang mode under `-fhost-gui`, the host can click it (an unconnected `[; x 1(` without `-fhost-gui` is no use of `x`); a click runs the box's local part, then each `;` part in order, as Pd's does (`[0 \; x 1(` sends `1` to `x`). In hvcc mode `[; x 1(` has no `;` part (hvcc reads `x 1` as its local message); `[0 \; x 1(` has one. A name no send of the patch uses warns (`unused-host-send`): `no message reaches the patch's sends to this name` when the patch has sends of the name that cannot send, `no send of the patch has this name` when it has none. An empty name (`--host-send=`, `a,,b`) is `pdlang: error: argument to '--host-send' is missing` / `invalid value '<v>' in '--host-send': a send name is empty`. A pdlang extension in every mode ([DESIGN-compat.md](DESIGN-compat.md) `host-send`). The render commands, `dev queue-diag` and `dev route` take it with the same meaning (the compliance suite's `HOST_SEND.<patch> := <names>` row argument passes it, tests/README.md). |
| `--host-receive-all` **(everyday)** | Expose every connected plain receive to the host, as hvcc and libpd do (the object is the one earlier releases wrote). With it `--host-receive` names have no effect. In a patch with an `s` / `send` whose right inlet is connected, libpd and pdlang mode expose only the receives with an in-patch sender, hvcc mode none (as `--host-receive` says). The render commands, `dev queue-diag` and `dev route` take it too; the harness passes it where a row's host messages address plain receives, a probe holds an idle receive to stay on the run-time queue, or the row is compared with hvcc. |
| `-fhost-gui` | An editor build, in `libpd` and `pdlang` mode ([DESIGN-host-gui.md](DESIGN-host-gui.md); a host's walk-through: [USER-GUIDE.md](USER-GUIDE.md) "An editor host"): the object lists the patch's GUI and message boxes (`bng`, `tgl`, `hsl`, `vsl`, `nbx`, `hradio`, `vradio`, the old dials `hdl` / `vdl`, ELSE's `knob`, `floatatom`, `symbolatom`, `listbox`, `msg`, `vu`) in a table addressed by box index, read through `pdlang_box_count` and `pdlang_box_info`; it takes a user action on a box from the host (`pdlang_gui_input`, `pdlang_box_click`: Pd's click or typed value, set and output) and reports each box's displayed value through the host's `pdlang_host_gui`, once per `pdlang_process` call for each box whose value changed ([STATE-ABI.md](STATE-ABI.md) "Host GUI table" and "Host GUI input and display"). A listed box the build does not lower in that form (a `symbolatom` or `listbox` with a send or receive name) is built as without the flag, with a `host-gui-box` warning (Warnings below; `-Werror=host-gui-box` for a host that must not address a dead box); a form the build refuses without the flag (a `listbox` fed in the patch, a `bng` with a send / receive name) is refused with it too. An object built without the flag defines none of these entry points and is byte-identical to one of a build before the flag existed. With `-fcompat=hvcc` (in either order) it is refused before the patch is read: `pdlang: error: '-fhost-gui' is not supported with '-fcompat=hvcc': hvcc mode builds its GUIs from libs/pd abstractions and has no click model`. The render commands, `dev queue-diag` and `dev route` take it with the same meaning and the same refusal (exit 2 there). |
| `--noise-seed=<s1,s2,..>` | The seeds hvcc passed to `cRandom_init` for each `noise~`, in file order, to reproduce an hvcc build. In `libpd` / `pdlang` mode a seed is the object's raw state, as Pd's `seed` message sets it. Without the option the k-th `noise~` (0-based, file order) is seeded with the state Pd's k-th `noise~` starts at in a fresh process, `307 * 1319^(k+1)` in 32-bit wrapping `int` arithmetic (`d_osc.c`), in every mode: in `hvcc` mode that value goes through `cRandom_init` exactly as a listed seed would (hvcc itself draws a fresh seed per build, so no value is hvcc's). A shorter list seeds the first objects and defaults the rest; a longer list is an error, `patch has N noise~ object(s) but M noise seed(s) were supplied`. Nothing is reported when the default is used. |
| `--random-seed=<s1,..>` | The same for each `random` object. Its default for the k-th `random` is the state Pd's k-th `random` starts at, the (k+1)-th value of Pd's `makeseed()` (`x_misc.c`: `1489853723` stepped by `* 435898247 + 938284287`, unsigned, masked to 31 bits). In `hvcc` mode it is passed to `cRandom_init` as a C `int`: an unsigned value that does not fit an `int` would be taken as its two's-complement `int`, but the default is below 2^31, so it is its own value. The shorter-list and longer-list rules are `--noise-seed`'s (`patch has N random object(s) but M random seed(s) were supplied`). |
| `-v` **(everyday)** | Print the version and the target on standard error, then compile. |
| `--version` **(everyday)** | Print `pdlang version <n> (<commit>)` on standard output and exit 0: `<commit>` is the first 12 hex digits of the git commit the compiler was built from, followed by `, dirty` when a tracked file differed from it (`pdlang version 0.0.1 (85567b147beb, dirty)`), or `unknown commit` for a build that knew none (`pdlang version 0.0.1 (unknown commit)`: no git, or a source tree outside one). The build script (`crates/pdlang-driver/build.rs`) takes the commit from `PDLANG_COMMIT` and `PDLANG_COMMIT_DIRTY=1` when set (`ci/container.sh` sets both from the host's git, which works where git in the container does not), else from `git` in the source tree. `-v` prints the same line. |
| `-h`, `--help` **(everyday)** | Print the short help (the everyday options, grouped, with examples; it names `--help-all`) on standard output and exit 0. |
| `--help-all` **(everyday)** | Print the full reference, every option above, on standard output and exit 0. |

`--help` and `--help-all` list the public options only. The internal commands are not listed.

### Reproducing the mid-end with `opt`

`-print-pipeline-passes` and `-Xclang -disable-llvm-passes` together let LLVM's own `opt` run pdlang's optimisation
(the image's `/opt/llvm/bin`, pdlang's LLVM 23.1.4):

```sh
pdlang -O2 -print-pipeline-passes > pipe.txt
pdlang -O2 -S -emit-llvm -Xclang -disable-llvm-passes a.pd -o pre.ll
opt -mcpu=native -relocation-model=pic -passes="$(cat pipe.txt)" -S pre.ll -o a.opt.ll
```

`opt` needs the TargetMachine pdlang uses, as the module names only its triple and data layout: without `-mcpu` its
cost model is another (the loop vectoriser leaves pdlang's vectorised sample loops scalar), and without
`-relocation-model=pic` on the host `rel-lookup-table-converter` leaves a switch table absolute. The options per
target:

| Target | `opt` options | `llc` options |
|---|---|---|
| host | `-mcpu=<the -march= value, else native> -relocation-model=pic` | `-O3 -mcpu=<same> -relocation-model=pic` |
| `wasm32` | `-mcpu=generic` | `-O2 -mcpu=generic -relocation-model=static` |
| `thumbv7em-none-eabihf` | `-mcpu=cortex-m4 -mattr=+vfp4d16sp` (`-mcpu=cortex-m7`: `-mattr=+fp-armv8d16`) | `-O2`, the same `-mcpu` / `-mattr`, `-relocation-model=static` |

`opt`'s output is `pdlang -S -emit-llvm`'s text (`-O` above) on every target, level, CPU and `-fsample-unroll=` value,
up to three things: the local value names (LLVM names a pass's new values from a counter of the names the module has
had, so a run on the parsed `pre.ll` numbers them otherwise: `%out.l7` for `%out.l23`), the padding of a block's
`; preds` comment (it follows the name's length), and the `target-cpu` / `target-features` attributes `opt -mcpu` adds
to every function. On some patches (seen in a run-time queue patch's `pdlang_process` loop) a fourth: the order of a
block's predecessors in its `phi` operands and `; preds` comment, which a pass takes from the module's use-list order,
which the text does not keep (below); `irpipe.sh` puts each block's predecessors in the order of the blocks in the
function before it compares, so that order is not an `ir:` DIFF. Run on the host, `llc <options> -asm-verbose=false` on it writes the assembly `pdlang -S` writes,
byte for byte (hvcc, libpd and pdlang mode rows, a queue row and a `block~` region row, every level,
`-march=haswell`). On `wasm32` and `thumbv7em` `llc`'s assembly differs from pdlang's in a few instructions' order and
registers and (thumbv7em) the `Tag_ABI_FP_exceptions` attribute, also when `llc` is given `pdlang -S -emit-llvm`'s
text: `llc`'s defaults are not those of the TargetMachine pdlang creates in process, and a module read back from its
text is not the in-memory one in every respect the code generator reads (LLVM writes no use-list order, in text or,
by default, in bitcode, as with clang): pdlang's own TargetMachine given the parsed `-S -emit-llvm` text of a
`wasm32` build writes another object than `-c` (local variables numbered otherwise), and `llc` of `-c -emit-llvm`'s
bitcode differs the same way. There the check is in process (driver tests, `driver/irpipe_tests.rs`): the
written module parsed back, the printed text run on it by LLVM's pass builder with pdlang's TargetMachine, gives
`-S -emit-llvm`'s text (up to the value names and `; preds` padding) and, assembled by that TargetMachine, `-S`'s
assembly byte for byte on every target, `-fsample-unroll=` value, level and CPU. `sh tests/tools/irpipe.sh PDLANG
OUTDIR PATCH.pd [flags...]`, in the image, runs the `opt` / `llc` steps and checks both: the IR on every target, the
assembly on the host.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success (and `--help`, `--version`). |
| 1 | Any error: a command-line error, an unreadable or invalid patch, a refused construct, a write failure. |

## Diagnostics

Command-line errors have the form

```
pdlang: error: unknown argument: '--sample-rate'
pdlang: note: did you mean '--max-sample-rate'?
pdlang: note: the sample rate and the block size are set by the host at run time (pdlang_init, pdlang_process), not when compiling
```

An unknown argument gets the `did you mean` note when a known option is near it, compared without the leading dashes and
the `=value`: one whose name ends with the typed one (`--sample-rate`), one that differs only in case, or else the nearest
by edit distance (insertions, deletions, substitutions and swaps of two adjacent characters) when it is at most 2 edits and
at most a third of the typed name (`--host-recieve=x` -> `--host-receive`, `-ffast-mat` -> `-ffast-math`); a name far from
every option (`--block-size`) gets no guess.

Like a patch diagnostic, a command-line error is one line, however long (several long input file names after "more than one
input file", a very long path in "no such file or directory"), and each note is a line of its own.

An error in a patch is printed like clang's, on standard error:

```
c02_typo.pd:2:14: error: unknown object class 'oscc~' [unknown-class]
#X obj 30 30 oscc~ 440;
             ^
c02_typo.pd:2:14: note: did you mean 'osc~'?
c02_typo.pd:2:14: note: object 1 at canvas position (30, 30)
1 error generated.
```

* The first line is `<file>:<line>:<col>: error: <message> [<code>]`, or `<file>: error: <message> [<code>]` when the position
  is not known. Lines and columns are 1-based. The file is the path as given on the command line.
* `<code>` is the error's rule, a stable kebab-case name (`unknown-class`, `table-access`, `message-loop`, ...), the same as
  the JSON `code`: [DIAGNOSTICS.md](DIAGNOSTICS.md) lists every code, what the patch does and what to change. A warning ends
  with its option instead (`[-W<name>]`, `[-Werror,-W<name>]`, "Warnings" below), and a command-line error
  (`pdlang: error: ...`) has no code.
* The message is printed in one piece on its line, however long, and every `note:` line is a fact of its own: no note
  continues the message or another note, so a script reading standard error gets each message whole. The
  `-fdiagnostics-format=json` form holds the same message and notes. Only when standard error is a terminal is a line
  longer than the terminal's width (`COLUMNS`, else 80) wrapped, at a space where there is one, the rest on lines indented
  to where the message (or note) began, or by four spaces when the prefix takes more than half the width.
* A class that pdlang knows and does not compile (`unsupported object class`) gets the note `see docs/OBJECTS.md for the objects
  pdlang compiles`.
* Messages name no internal stage (there is no "GRAPH LOWERING FAILED"), and no internal tracking id or hvcc source file:
  they give the reason in words.
* In libpd and pdlang mode a refusal says what vanilla Pd does with the box (citing Pd's source as `src/<file>.c`) or which
  pdlang rule refuses it, not what hvcc does: a class pdlang does not lower names its docs/VANILLA-SCOPE.md category
  (excluded, deferred, or a vanilla class not lowered yet) or, for a class vanilla Pd does not have, Pd's "couldn't
  create". hvcc mode keeps hvcc's reasons (the site that refuses picks its words by the mode).
* `-fdiagnostics-format=json` prints one line on standard error: a JSON array with one object per diagnostic
  (`file`, `line`, `column`, `severity`, `code`, `message`, `notes`; `line` and `column` are `null` without a position). An
  error's `code` is the one its text line ends with (the `message` does not hold it). A
  warning's `severity` is `"warning"` (`"error"` when `-Werror` made it one) and its `code` is its name; the warnings come first.
  A diagnostic with `help:` lines ("An edit to the patch", "Another mode" below) has a `help` array of their texts after
  `notes` (and `box`), in the order printed; the others have no
  `help` key. The fatal error of `-ferror-limit=` is an object of no file (`file`, `line` and `column` `null`), `severity`
  `"fatal"`, `code` `"error-limit"`. Command-line warnings (`pdlang: warning: ...`) stay text lines.
* A diagnostic placed at a box (its position is the box's class atom, or an argument of it; "Positions" below) has the box
  as data in a `box` object after `notes`, the same facts its notes give in words: `object` (the box's ordinal in its
  canvas, Pd's "object N"), `class` (`$` arguments resolved; a message or atom box's record selector, `msg`, `floatatom`,
  `symbolatom` or `listbox`), `text` (the box as written in its file; an atom box's record atoms after its position:
  width, limits, label, receive and send names), `x` and `y` (its canvas position), `canvas` (the sub-patch boxes from its
  file's root canvas down to its canvas, `[]` in the root canvas) and `instances` (the abstraction instance boxes it is
  inside, from the root file down, `[]` in the root file; each an object of `file`, `line`, `column` of the instance box's
  class atom, its `text` and its `canvas` in that file). A diagnostic placed at another record (a `#X connect`, a parse
  error) or at no position has no `box` key:

  ```text
  [{"file":"pall_abs.pd","line":3,"column":14,"severity":"error","code":"bad-argument","message":"lop~ (object 1) cutoff arg is not a number","notes":["'baz' is not a number; this argument must be a number","object 1 is [lop~ baz] at canvas position (20, 60)","in the abstraction instance [pall_abs] at pall_three.pd:12:15"],"box":{"object":1,"class":"lop~","text":"lop~ baz","x":20,"y":60,"canvas":[],"instances":[{"file":"pall_three.pd","line":12,"column":15,"text":"pall_abs","canvas":[]}]},"help":["this patch builds with -fcompat=hvcc"]}, ...]
  ```

### Every refusal

A compile reports every box of the patch the lowering refuses, not only the first, up to `-ferror-limit=` (20 by default):

```
pall_three.pd:7:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]
#X obj 20 60 lop~ bar;
             ^
pall_three.pd:7:14: note: 'bar' is not a number; this argument must be a number
pall_three.pd:7:14: note: object 1 is [lop~ bar] at canvas position (20, 60) in the sub-patch [pd inner]
pall_three.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]
...
pall_abs.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]
...
pall_abs.pd:3:14: note: in the abstraction instance [pall_abs] at pall_three.pd:12:15
3 errors generated.
```

* How: after a lowering refusal placed at a box ("Positions" below; for the run-time queue's cause, the box the cause names),
  the driver marks that box neutralised and builds the patch again, until the build gets past the lowering, a refusal is
  placed at no box or at a box already neutralised, the build stops at another stage (the load, the check of classes and
  connections, the verifier), or the limit. A neutralised box is dropped with its connections from the loaded patch, after
  the load and before the check and the lowering, by its node (canvas id x `SUB_BASE` + ordinal), so a box in a sub-patch
  or an abstraction instance is reached as a root box is (`pdlang_codegen::compile::with_neutralised`; the run-time queue's
  verdict for the cause of a static refusal is taken on the same patch). A refused message or atom box (a `[; pd-sub obj
  ...(` sending an editing method to a canvas, a `listbox` the lowering does not take) is neutralised as an object box is,
  so the listing goes on past it. The refusals of the check (unknown classes, a
  signal into a control inlet) come several at once already. The compile still fails on any refusal and writes nothing.
* A later refusal is a refusal of the patch with the earlier boxes removed, so the driver reports it only when it is not
  plausibly an artefact of the removal (`harness/blockers.py`'s `art?` labels): its box has no input connection from a
  neutralised box, its text names no neutralised node, it does not say the box has no input (`no connected inlet`, `no
  signal on inlet`), its box is not in or below a canvas whose `block~` / `switch~` was neutralised, and it is not of the
  box an earlier queue cause named as the static refusal it reached the queue through (its note says so already). An
  artefact is neutralised too and not printed. The rule may hide a real refusal, never invent one: what is printed was
  refused, in the patch with only reported (or hidden) refused boxes removed.
* A `block~` / `switch~` refusal whose text names another box is a refusal caused by that box: the other box is
  neutralised, the `block~` stays (its region keeps its block size).
* At the limit, when one more refusal was found, clang's `fatal error: too many errors emitted, stopping now
  [-ferror-limit=]` follows the last error (not counted), and the builds stop. `-ferror-limit=0`: no limit.

### An edit to the patch

Where a refusal has an obvious edit that builds, its diagnostic names it in a `help:` line after the notes, in the patch's
own terms (the box as written, the box to put in), before the "Another mode" line:

`[loadbang] -> [440( -> [s jf]` beside `[r jf 5] -> [print a]` in hvcc mode:

```
sa.pd:5:15: error: `r` (object 3): a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a receiver priority) is not supported [send-receive]
#X obj 20 110 r jf 5;
              ^
sa.pd:5:15: note: object 3 is [r jf 5] at canvas position (20, 110)
sa.pd:5:15: help: write [r jf] here: Pd's `r` reads only its name and ignores `5`
sa.pd:5:15: help: this patch builds with -fcompat=libpd or -fcompat=pdlang
```

| Refusal | Modes | Help |
|---|---|---|
| A receive with words after its name that hvcc mode does not drop (`extra-arguments`): a receiver priority (`[r jf 5]`, `[receive jf 5 x]`), no word an `@` flag, the name not a number (the pd modes drop such words, as Pd does) | hvcc | write [r jf] here: Pd's `r` reads only its name and ignores `5` |
| `unknown object class 'output~'` (Pd's own abstraction, in its `extra` folder) | libpd, pdlang | replace it with `[dac~]`, or pass `-I` with the folder holding Pd's `extra/output~.pd` |
| the same | hvcc (which does not build Pd's `output~.pd`) | replace it with `[dac~]` |
| `[select]` / `[sel]` with no argument (`bad-argument`; Pd reads it as `[select 0]`, the pd modes build it) | hvcc | write [select 0] here: Pd's `select` with no argument matches 0 |
| Any refusal of a patch that has an `unexposed-receive` warning (a receive with no sender, e.g. an OWL patch's `[r Channel-A]`) and that builds, in the same mode, with `--host-receive-all`; on the first error, after the "Another mode" line | each mode | this patch builds with --host-receive-all, which makes every plain receive a host input (the receives the -Wunexposed-receive warnings name never fire without it) |

A help is keyed on the refusal's cause (the text constant it is built from, its code and the boxes it names), never on its
wording, and is given only for the shapes a driver test compiles edited as the help says
(`crates/pdlang-driver/src/driver/help_tests.rs`; the table is `crates/pdlang-driver/src/driver/help.rs`). The
`--host-receive-all` line is keyed on the `unexposed-receive` warning and checked by building the patch with the flag
(only after a refusal that has the warning; with `-Wno-unexposed-receive` it is not given).

### Another mode

A refused patch that another `-fcompat=` mode builds says so on its first error, after the notes:

```
pall_tbl.pd:3:14: error: `tabread` (object 1): tables are outside the static loadbang schedule [static-schedule]
#X obj 20 60 tabread t7;
             ^
pall_tbl.pd:3:14: note: object 1 is [tabread t7] at canvas position (20, 60)
pall_tbl.pd:3:14: help: this patch builds with -fcompat=libpd or -fcompat=pdlang
1 error generated.
```

After the reports the driver builds the patch as it is (nothing neutralised; lowering and verifier, no output) in each other
mode, with the same options; each mode that builds it is named, both pd modes on one line. A mode one of the options is
refused in (`-fhost-gui` or `-fprecision=double` in hvcc mode) is not tried. A refusal of the load, the check or the
lowering gets the line; a `-Werror` warning, a verifier failure or a write failure does not. In JSON the line is the
diagnostic's `help` array.

### The count

After every diagnostic, text output ends with clang's count of the warnings and errors the compile printed, the
command-line ones (`pdlang: warning: ...`) included, and, when there are warnings, a note with the count per warning name,
the most frequent first:

```
3 warnings generated.
note: 2 -Wextra-arguments, 1 -Wdropped-unknown-class
```

clang's words: `1 warning generated.`, `2 errors generated.`, `1 warning and 1 error generated.`; a warning `-Werror` made an
error counts as an error, the fatal error of the limit not at all. A compile with no diagnostic prints nothing; a
command-line error (`pdlang: error: ...`) stops before the compile and prints no count; JSON output has none.

### Warnings

A warning in a patch is printed as an error is, `<file>:<line>:<col>: warning: <text> [-W<name>]` with the source line and a caret
(the same placement: a load warning at its record, in its own file; a lowering warning at its box where the top-level canvas places
it unambiguously, with `object N` for the box; else `<file>: warning: ...` naming the box as "Positions" below does). The warnings of a
compile come before any error, in the order they were raised, each once; `-W<name>` / `-Wno-<name>` / `-Werror[=<name>]` /
`-Wno-error[=<name>]` (Options above) control each by its name:

| Name | What it means | The box it names |
|---|---|---|
| `dropped-connection` | libpd / pdlang mode: a `#X connect` to a box, outlet or inlet that does not exist is dropped, as Pd drops it; this includes a wire into an atom box (`floatatom`, `symbolatom`, `listbox`) with a receive name, which has no inlet, and one out of an atom box with a send name, which has no outlet (`[floatatom] (object 2) has no inlet 0 (it has 0)`); and a signal connection Pd's DSP sort ignores ("audio signal outlet connected to nonsignal inlet (ignored)"): a signal into the inlet of an `r~` / `receive~` / `catch~` (a message inlet: the box reads only its bus), or into the right inlet of a signal binop with a creation argument (a float inlet) | the `#X connect` record; the receiving box for an ignored signal connection |
| `repeated-connection` | libpd / pdlang mode: a `#X connect` that repeats an earlier one of its canvas is dropped, as Pd drops it | the repeating record |
| `unknown-record` | libpd / pdlang mode: an `#X` record whose selector Pd's canvas has no method for (`#X bogus 1 2;`) is ignored, as Pd ignores it: Pd posts `error: canvas: no method for 'bogus'` at load, makes no box and loads the rest of the file, so the record takes no box index and the `#X connect`s around it are Pd's (in a sub-patch or an abstraction too). A selector the canvas does have a method for that is no record of a saved file (an editor command such as `#X bng` or `#X graph`, which would make a box, or `#X pop`, `#X vis`, ...) is refused, as is a typed message (`#X 5;`, `#X bang;`): `docs/DESIGN-parser.md` "Box indices" lists them. hvcc mode refuses every such record, as hvcc does | the record |
| `hv-obj-subpatch` | libpd / pdlang mode: a `pd @hv_obj <type> args...` box (any type but `log2` / `log10`) whose canvas holds a box (an object, message, atom box, array, scalar or a nested canvas, with or without an `inlet` / `outlet`; a comment is no box) is compiled as Pd compiles it, a sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) running the boxes its canvas holds, not as the object of hvcc's internal IR of type `<type>` (pdlang models no hvcc IR object): heavylib's abstractions are written so that both readings compute the same. One warning per file, at its first such box, with how many more the file holds, however many instances of an abstraction the patch has; `-Werror=hv-obj-subpatch` makes it an error. A box whose canvas holds no box (nothing, or comments only) is refused in every mode ("Positions" below); hvcc mode refuses every such box, as hvcc ignores the canvas's contents | the file's first such box (its `#X restore`'s `pd` atom) |
| `dollar-zero-value` | libpd / pdlang mode: a box uses a `$0` number as a value (`[f $0]`, `[$0]`, `[+ $0]`, `[symbol $0-x]`, `[print $0-x]`; also a `$N` of an abstraction whose argument the parent wrote with `$0`; a `$0` written bare, with no backslash, warns as the escaped `\$0` does, since Pd's load expands it so), not only inside a name: pdlang counts `$0` as Pd does but from 1001 (the root canvas and its sub-patches 1001, the k-th abstraction instance 1001 + k), Pd from the canvases made since it started (`canvas_getdollarzero`, `src/g_canvas.c:273` at f009fd8d; the libpd suite host prints 1003 for a root `[f $0]`), so the number that reaches the output differs by one constant (docs/DESIGN-compat.md "`$0`"); the text gives the box as written and as pdlang resolves it. A `$0` only in a name gets no warning: a send / receive / value name, a signal bus, a delay line, a table (`s` `r` `v` `s~` `r~` `throw~` `catch~` `delwrite~` `delread~` `delread4~` `vd~` `tabread` `tabread4` `tabwrite` `tabosc4~` `table` `namecanvas`: the first argument; every argument of `tabread~` `tabread4~` `tabwrite~` `tabplay~` `tabsend~` `tabreceive~`; the name of an `array` / `text` box; an IEM GUI's send / receive / label; `DOLLAR_ZERO_NAMES` in `crates/pdlang-front/src/pdtree.rs`, each with its Pd constructor). Once per box, also for a box of an abstraction loaded more than once (the first instance's number) | the box |
| `extra-arguments` | libpd / pdlang mode: the words after the name of an `s` / `send` / `r` / `receive` / `r~` / `receive~` / `throw~` are ignored, as Pd ignores them (a number after the name of an `s` / `send` / `r` / `receive` too, `[r jf 5]`, which hvcc reads as a receiver priority; a numeric word after an `r~` / `receive~` / `throw~` name stays an error, and a box with a host annotation `@hv_param` / `@hv_event` / `@raw` / `@owl` keeps its meaning); and the creation arguments an `array` (`define` `size` `sum` `get` `set` `quantile` `random` `max` `min`) or `text` (`define` `get` `set` `insert` `delete` `size` `tolist` `sequence`) box's constructor never reads, where Pd posts `warning: ... ignoring extra argument` and builds the box without them (a box whose other arguments Pd posts about, an unknown flag or a field that is not a number, stays an error); and the creation arguments past the ones a typed creator reads, which Pd drops without a post: any of the control unops `abs` `sin` `cos` `tan` `atan` `exp` `sqrt` `wrap`, of `stripnote` and of `mtof~` `ftom~` `dbtorms~` `rmstodb~` `dbtopow~` `powtodb~` (they read none), past the first of `f` / `float` `i` / `int` `spigot` `moses` `swap` `change` and the first two of `makenote` (floats), and past the fifth of `biquad~` (a read argument that is not a number, which Pd's creator refuses, stays an error; hvcc mode refuses them all). hvcc mode: the words after the name of an `s` / `send` / `r` / `receive` that hvcc ignores, as hvcc does (its send reads only an `@hv_param` / `@hv_event` second word, its receive also a non-zero integer one, a priority: a box with a word starting with `@`, or a receive whose second word is a non-zero integer, keeps its meaning or its error) | the send / receive, the `array` / `text` box, the typed box |
| `dropped-box` | a box with no connection in or out, no name another object binds to (a send / receive / value / table / array / delay line / bus / canvas name, an IEM GUI's or atom box's send or receive name), not a container (sub-patch, abstraction, `clone`) and no effect without input, of a class pdlang does not lower (`openpanel`, `key`, `env~`, a `#X listbox` record), is dropped, in every mode; `block~` / `switch~` reblock their canvas in the pd modes and are never dropped there | the box |
| `dropped-unknown-class` | the same for a box of a class neither hvcc nor vanilla Pd knows (a typo, a missing abstraction; Pd posts `... couldn't create` and goes on): dropped, with the `did you mean` note; a connected one is the error `unknown object class 'X'`, and `-Werror=dropped-unknown-class` makes an unconnected one that error again | the box |
| `host-symbol-receive` | a `symbolatom` / `listbox` with no incoming connection whose receive name nothing in the patch sends to: the host sends floats and bangs only, so the receive never fires and the box never outputs (the pd modes drop it; hvcc mode builds it as hvcc does, its names ignored). A value GUI's receive name (`floatatom`, `tgl`, `bng`, an IEM GUI) with no in-patch sender is a host receiver instead; `-Werror=host-symbol-receive` makes this warning an error | the box |
| `never-fires` | libpd / pdlang mode: a chain of boxes that never sends on a headless device is dropped, as one, when it holds a box pdlang does not lower, a `delay` / `metro` / `timer` with a sample unit (`[metro 100 1 samp]`) among them, whatever source starts the chain (the clock never runs; the warning names the source, not the clock): its sources are an IEM GUI (`bng` `tgl` `hsl` `vsl` `nbx` `hradio` `vradio`) with no receive name, no init value and nothing wired into it (one with no creation arguments takes Pd's defaults: no receive name, no init), an atom box with no receive name and nothing wired into it, a message box nothing is wired into, and `openpanel` / `key` / `keyup` / `keyname` whatever reaches them; a box that sends only when a message reaches it and is fed by such boxes alone joins the chain (`pdcontrol` among them), a box with a live input as well stays and only its dead connections are dropped. The warning names the chain's box count; a chain that compiles is left as it is, a lone unconnected box is `dropped-box`'s; `-Werror=never-fires` makes it an error | the chain's first source |
| `host-gui-box` | `-fhost-gui` only (libpd / pdlang mode): a listed box (the box table, [STATE-ABI.md](STATE-ABI.md) "Host GUI table") whose user action or displayed value the build does not lower, because that form of the box is built as without the flag (a `symbolatom` / `listbox` with a send or receive name; a named `floatatom` is lowered and gets none): the text names its table index, its id and what the host cannot do with it, `pdlang_gui_input` / `pdlang_box_click` on it answering 0, `pdlang_host_gui` never called for it, or both. A build that refuses the patch shows its refusal only; without the flag the warning is never raised. `-Werror=host-gui-box` makes it an error, for a host that must not address a dead box | the box |
| `canvas-gui-method` | libpd / pdlang mode: a canvas GUI method (`vis`, `dirty`, `goprect`, `donecanvasdialog`) sent to a canvas by its name (a `[pd sub]` binds `pd-sub`, the root patch and each abstraction instance `pd-<file>.pd`; a `;` part of a message box, or a message box into an `s` / `send` of that name) is dropped: it changes only the canvas's window or saved state, and a headless device has none (one warning per message; a `receive` of the name still takes it, as in Pd). Any other message to a canvas name is refused by name: an editing method (dynamic patching: `obj`, `connect`, `clear`, ...), `loadbang`, `menuclose`, a selector the canvas has no method for, one whose selector is a `$` argument, and anything into such a send from a box that is not a message box. pdlang reads every `pd-` name but `pd-dsp-started` / `pd-dsp-stopped` as a canvas's, and so the name of each ELSE `canvas.setname` box (removed; one with a box wired into it is refused); `-Werror=canvas-gui-method` makes it an error | the message box |
| `display-chain` | libpd / pdlang mode: a box pdlang does not lower (`env~` in a patch on the static schedule, a `delay` / `metro` / `timer` with a sample unit, `[metro 100 1 samp]`, refused on every path, ...) whose output, through control arithmetic, routing and atom or message boxes, reaches nothing audible, sent, written or printed, is dropped with those boxes; the warning, at the chain's first refused box, names the chain's box count. The refused box may be a `symbolatom` / `listbox` a live box feeds that has no send name and wires only into the chain; an atom box with a send name or a wire to an observable box keeps its refusal, and an `env~` the run-time queue lowers stays; `-Werror=display-chain` makes it an error | the refused box |
| `unsent-receive` | a receive nothing in the patch sends to never fires (it is exposed to the host, but this patch's route gives it no host input); libpd / pdlang mode: a connected signal receive no connected writer feeds, an `r~` / `receive~` with no `s~` of its name (Pd posts `receive~ NAME: no matching send`) or none with a connected input, a `catch~` with no `throw~` of its name or none with a connected input, reads zero, as in Pd (hvcc mode refuses it: hvcc drops the box); `-Werror=unsent-receive` makes it an error | the receive |
| `unexposed-receive` | a connected receive nothing in the patch sends to and that is not exposed to the host (no `--host-receive` names it): it never fires (in libpd / pdlang mode a `;` part whose target is a `$k` and a `text sequence -g` line count as senders of each name they may make: a `$1` fed only by `makefilename` a name its formats can make, a constant text's line a name it starts with, any other one every name), and is compiled as a comment, as is each control box only such receives feed (a signal box below one keeps its creation argument); the text names the flag that exposes it (a receive of the root file written with `$0` as written, `--host-receive='$0-freq'`; one inside an abstraction instance by its number, with a note giving the instance's `$0`) | the receive |
| `host-unreachable-receive` | a receive with a sender in the patch, which hvcc (in hvcc mode) or libpd (in libpd and pdlang mode) also delivers host messages to, cannot be sent to by the host in this module | the first receive named |
| `binop-argument` | an operator's argument is not a number (`[-~ foo]`, `[+ foo]`): it defaults to zero, as in hvcc (and in Pd for a signal operator). In libpd / pdlang mode a control operator given a symbol (`[+ foo]`, `[+ inf]`) is refused instead, as vanilla Pd does not create it | the operator |
| `ignored-signal-message` | a control message into a signal inlet is ignored: in the pd modes a float into a signal inlet with a signal connection, or a message the object's lowering does not take (named in the text, e.g. a `set` into `bp~`), or a message box's float into `r~` / `receive~` / `catch~` or `set` into `s~` / `send~` / `catch~`, which those classes have no method for (the build posts Pd's `<class>: no method for '<selector>'` line, as Pd does); in hvcc mode any message, the inlet being hvcc's plain `[inlet~]` | the signal object |
| `delay-pool-cap` | no rule bounds a delay's pending messages, so it keeps a fixed number: libpd / pdlang mode 256 (`--max-pending-messages=<n>` sets it, and the warning names the cap in force; the first drop posts), hvcc mode hvcc's 8 (a drop is silent) | the `pipe` / `delay` |
| `queue-fallback` | libpd / pdlang mode: the static loadbang schedule refuses a box for its class (the text after `built on the run-time control queue: ` is that refusal: a GUI or receive's run-time input, a value computation, a timing class, a table, a signal read, a control output, a box outside the schedule), so the control is built on the run-time control queue instead, which computes what Pd computes (docs/DESIGN-control-runtime.md section 107; a larger, slower build than a folded one). Once per compile, at the first refused box. Where the patch sends a `sig~` a message it has no method for (a bang, an empty list, a symbol, another selector), Pd posts `sig~: no method for '...'` and the queue drops the message without the post: the text goes on `; Pd posts `sig~: no method for 'bang'` here; the queue drops the message`, naming each such post. A patch whose message the queue handles otherwise than Pd (a list into `select` or `moses`, a list into `spigot`'s right inlet, ...) stays refused, as does hvcc mode. `-Werror=queue-fallback` refuses the patch instead, for a build that must fold its control | the refused box |
| `fexpr-run-time-index` | libpd / pdlang mode: an `fexpr~` reads a history index computed at every sample (`$x1[-$x2]`, `$y1[-1-$x2]`): the build reads the samples vanilla Pd reads, but when the index leaves the history Pd keeps (an `$x` index above 0, a `$y` index of 0 or above, one before the previous 64-sample block) Pd posts to its console once (until the next DSP start) and pdlang posts nothing. Raised once per such box, whatever values the index takes | the `fexpr~` |
| `unproven-signal-order` | hvcc mode: hvcc compiles signal objects inside a sub-patch in an order pdlang cannot prove (two `snapshot~`s banged together, connected `s~` of more than one name in one sub-patch, a signal send / receive / throw / catch on the signal path of a delay line inside a sub-patch), so pdlang compiles the order it assumes and names it; a wrong guess shifts a value by one block against hvcc. `-Werror=unproven-signal-order` refuses the patch instead | the first box named |
| `ext-descriptor-override` | an `--ext-path` descriptor replaces a built-in one | none (the patch file) |
| `ext-message-heap` | libpd / pdlang mode: a C external box of a class that can allocate when a message arrives (its descriptor has a `msgheap` rule or a `heap_msg` above 0: `choice`, cyclone's `scale`, ELSE's `mov.avg~`, ...): `` `mov.avg~` (node 3) allocates when a message arrives: pdlang_heap_size() counts 3264 bytes for it (its constructor, the constant messages the patch sends it and its descriptor's cap); a message past what the host's heap holds is dropped and undone ``. The number is the box's share of the minimum heap `pdlang_heap_size()` reports; a host that gives `pdlang_init_blocks` more lets messages of run-time sizes allocate. Once per box. `-Werror=ext-message-heap` refuses the patch instead, for a host that must never drop a message | the box |
| `missing-delwrite` | libpd / pdlang mode: a `vd~`, `delread4~` or `delread~` reads a named delay line no `delwrite~` writes: vanilla Pd creates the box and adds a zero vector for it when it builds the DSP chain, posting `delread4~: <name>: no such delwrite~` (`delread~: ...` for a `delread~`; src/d_delay.c at f009fd8d), and pdlang compiles it as zeros without the post: `` `vd~` (object 1): no `delwrite~` writes `name`, so it outputs zeros, as in Pd (Pd posts `delread4~: name: no such delwrite~`) ``. A `table del-<name>` beside it changes nothing. A reader named 0 (Pd's empty symbol) reads no line either, and Pd posts nothing for it: no warning. A named `delread~` with no delay time stays refused. Once per box. hvcc mode refuses such a reader (with no `table del-<name>` beside a `vd~`) | the reader |
| `clone-run-time-source` | libpd / pdlang mode: a `clone` has a box other than a message box wired to an inlet (an `[r]`, a `[t a]`, an atom box, an abstraction's `[inlet]`), whose messages the compile cannot read, so it cannot refuse the methods the expansion does not build as it refuses them from a message box (docs/DESIGN-clone.md 2): from such a box the expansion drops `fwd` and `resize`, and the `bang` or bare `list` after `all`, `next` or `this` (a `next` still steps the phase), where vanilla Pd forwards the message, resizes the clone or sends the bang to its instances, and it reads a bare `set` or `set symbol ...` as phase 0 where Pd posts `bad arguments for message 'set' to object 'clone-inlet'` and keeps the phase: `` `clone abs 2` takes messages known only at run time from `r cx` (line 5): pdlang drops `fwd` and `resize`, ... ``, each such box named by its text and line. A `set` followed by another symbol keeps the phase, as in Pd. Once per box, whatever the number of instances of the abstraction holding it. A clone fed only by message boxes gets none; hvcc mode refuses `clone` | the clone |
| `soundfile-embedded` | libpd / pdlang mode: `--embed-file` / `-fembed-files` embedded a file for a `soundfiler read`: `embedding '<path>' (<frames> frames, <channels> channels, <bytes> bytes in the object) for table '<name>'`, one per table | the soundfiler |
| `soundfile-not-found` | libpd / pdlang mode: `-fembed-files` found no file for a load-time read (or one that is no sound file Pd reads): the read fails at load as Pd's does, printing Pd's `error: [soundfiler] read: ...` line | the soundfiler |
| `soundfile-not-embedded` | libpd / pdlang mode: `-fembed-files` and a read whose file name the compile cannot work out (a `$1` a run-time message sets, a class the load-cascade model does not follow): the read is not embedded and the soundfiler keeps its refusal | the soundfiler |
| `unused-embed-file` | an `--embed-file` names a file no load-time read uses | none (the patch file) |
| `soundfile-reread` | libpd / pdlang mode: host-loaded `soundfiler read -resize`s write one table more than once at load: the host allocates for each read, and the earlier buffer stays allocated until the host releases the ctx (docs/STATE-ABI.md "Sound files") | the soundfiler |
| `unused-host-receive` | a `--host-receive` names no receive of the patch (once per name) | none (the patch file) |
| `unused-host-send` | a `--host-send` names no send of the patch (a plain send a message reaches, an extern send, a `;` part of a box that can send; once per name): `--host-send 'x' is not used: no message reaches the patch's sends to this name` when the patch has a plain send or a `;` part to `x` that cannot send (nothing feeds it), `... no send of the patch has this name` otherwise | none (the patch file) |
| `unused-command-line-argument` | a command-line argument has no effect (`-ffast-math` in the pd modes), clang's name | none (`pdlang:`) |
| `unknown-warning-option` | a `-W` option names no warning, clang's name | none (`pdlang:`) |

No warning names an unconnected box of a class pdlang lowers (a lone `[print x]` or `[metro 100]`): pdlang builds it as Pd
runs it, doing nothing observable, so the build takes no liberty with it, and every warning is on by default, so such a
warning would print for many patches that build exactly as Pd runs them. A lone box pdlang does not lower is
`dropped-box`'s, a display chain `display-chain`'s.

A warning `-Werror` turns into an error prints as `<file>:<line>:<col>: error: <text> [-Werror,-W<name>]`: the compile fails with
exit code 1 and writes no output file. The `render-emit-*` and `dev` commands (below) print the same warnings as the
`pdlang: warning: <text>` lines they always printed, unaffected by these flags.

### Positions

Positioned (`file:line:col`) today:

* a record that is cut off or cannot be parsed (the record's start);
* a `pd @hv_obj <type>` box of any type but `log2` / `log10`, an object of hvcc's internal IR (a non-goal), in hvcc mode,
  and in libpd and pdlang mode such a box whose canvas holds no box, nothing or comments only (one that holds a box is
  compiled as Pd's sub-patch, the `hv-obj-subpatch` warning above), at
  the `pd` atom of the box's `#X restore` record, in the file that holds the box (an abstraction's own file too); the
  first such box of a file is the error: `` `pd @hv_obj <type> args...`: an hvcc IR object, not a Pd object: pdlang compiles
  Pd patches, not hvcc's internal IR (a `pd @hv_obj` box is supported only as hvcc's `log2` / `log10`) `` in hvcc mode,
  `` `pd @hv_obj <type> args...`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by
  pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c
  `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as
  one `` in libpd and pdlang mode;
* an object class that is neither in hvcc's surface nor in vanilla Pd: `unknown object class 'X'`, checked before lowering, with a
  "did you mean" note for a near miss (a box of one with no connection is the `dropped-unknown-class` warning instead);
* a signal outlet connected to an inlet that takes messages only;
* a class that is known but that pdlang does not lower yet (for example `pd~`): `unsupported object class 'pd~': pdlang does not
  lower it yet`;
* a bad connection of a box of the top-level canvas of a patch with no sub-patch and no abstraction;
* a lowering error or warning whose message starts with a box (`lop~ (node N) cutoff arg is not a number`), wherever the box is:
  the top-level canvas, a sub-patch at any depth, or an abstraction (nested ones too). It is placed at the box's class atom in the
  file that holds the box (an abstraction's own `.pd` file), with that line echoed and a caret, and `node N` reads `object M`, `M`
  the box's ordinal in its own canvas, for every box the message names. A box of another canvas than the diagnostic's says
  where it is: `object M in the sub-patch [pd a] / [pd b]`, `object M in the root canvas`, `object M of FILE` (another
  abstraction file) or `object M of the instance [abs] at FILE:LINE:COL` (another instance of the same file). Message and atom
  boxes (`#X msg`, `#X floatatom`, `#X symbolatom`, `#X listbox`) are boxes too: a send made by a message box's `;` part is
  that message box. In hvcc mode a record hvcc does not read (`#X listbox`, `#X scalar`, `#X xlabel`, ...) is a box too,
  with the number the lowering gives it (`object M` counts it among its canvas's boxes, as Pd numbers an `#X listbox` or
  `#X scalar`, so a box after one keeps its `#X connect` number); a `dropped-box` or `display-chain` warning at an atom box
  is placed at its record in every mode.
  A refusal of a box an hvcc library abstraction expands into (`` `@hv __var` ``, ...) is the refusal of the user's box
  the expansion replaced, and a node with no box in the files (one the lowering inserts, such as the `sig~` in front
  of a binop's control inlet) reads `a box the compiler adds`: no diagnostic names an internal node number. The notes give the
  box text as written (`$1` unresolved; a "not a number" note names the
  value the lowering refused), its canvas position and, for a box of a sub-patch, the sub-patch boxes from the file's top-level
  canvas down; for a box inside an abstraction, the instances from the patch file down:

  ```text
  fx.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]
  #X obj 20 60 lop~ \$1;
               ^
  fx.pd:3:14: note: 'foo' is not a number; this argument must be a number
  fx.pd:3:14: note: object 1 is [lop~ $1] at canvas position (20, 60) in the sub-patch [pd fft-analysis] / [pd read-windows]
  fx.pd:3:14: note: in the abstraction instances [chain] at main.pd:3:14 / [fx foo] at chain.pd:3:14
  ```

  A warning on a box of the top-level canvas of the patch file has no notes. With `-fdiagnostics-format=json` the `file`, `line`
  and `column` are the box's, the `notes` are these notes and the `box` object holds the same facts as fields ("Diagnostics"
  above).
* a patch that both routes refuse: the static loadbang schedule refuses a box it cannot run (a receive, a GUI, a timed or
  table object: a text ending `outside the static loadbang schedule`), and the run-time control queue, the route such a
  box puts the patch on, refuses it too. The error is the queue's cause, at the first box it names other than the static
  refusal's (wherever that box is, with the notes above), and a last note names the box the static route refused, its place
  and its text. A refusal the queue gives no such cause for (it builds the patch, or its cause names no other box) keeps the
  static diagnostic. `[loadbang] -> [440( -> [s jf 3 @hv_event]` beside `[r jf c] -> [osc~] -> [dac~]` in libpd mode
  (the `extra-arguments` warning on `[r jf c]` left out):

  ```text
  sa.pd:4:14: error: `s` (object 2): a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a receiver priority) is not supported [send-receive]
  #X obj 20 80 s jf 3 @hv_event;
               ^
  sa.pd:4:14: note: object 2 is [s jf 3 @hv_event] at canvas position (20, 80)
  sa.pd:4:14: note: reached through `r` (object 3) at sa.pd:5:15: runtime / host input is outside the static loadbang schedule
  ```

  Only the driver's diagnostic is arranged so: the exit code is a refusal's, and the internal commands (`dev queue-diag`,
  `render-emit-*`) print the lowering's own texts.

Not positioned: a message about a node that has no box in the files (one the lowering inserts, such as the `sig~` in front of a
binop's control inlet), a box whose class is not the one the message names, a bad connection inside a sub-patch or an
abstraction, and the other lowering errors. They are printed as `<file>: error: <message>`, the boxes named as above.

## Not supported yet

* Reading the patch from standard input (`pdlang -`).
* More than one input file.
* Linking, executables, and running a patch.
* `-g` has no effect.
* A target other than the host, `wasm32` and `thumbv7em-none-eabihf`.
* In libpd / pdlang mode, vanilla Pd's `trace` with its count inlet connected in a patch that holds a
  `set-tracing` message (`pd set-tracing 1` turns Pd's tracing on; a traced message prints a backtrace): refused
  with the error "is vanilla Pd's \`trace\` with its count inlet connected, in a patch with a \`set-tracing\`
  message: ...". A `trace` with no connection into its count inlet is lowered in every patch.
* Fast-math beyond `nnan` on max / min in hvcc mode: `-ffast-math` does nothing else, and clang's finer flags
  (`-fno-honor-nans`, `-fno-honor-infinities`, `-fassociative-math`, ...) are unknown arguments.

## Internal commands

The test harness drives these and depends on their output, exit code 13 / 14 / 15 and error text: `render-emit-mul`,
`render-emit-mul-wasm`, `render-emit-mul-arm` (the `pdlang_render` ABI), `render-emit-ctx`, `render-emit-ctx-wasm`,
`render-emit-ctx-arm` (the persistent-state ABI), and the `dev ...` commands. They are not part of the public interface, are not
listed by `--help`, and keep their output unchanged (a compare against the previous binary on `harness/corpus*.txt` finds 0 differing
files). They are chosen by the first argument: `pdlang render-emit-ctx a.pd out.o` runs the internal command, not the driver. An input
file cannot be named like one of these commands unless it is written `./render-emit-ctx`.

The internal commands accept `-fcompat=hvcc|libpd|pdlang` anywhere in their argv, with the same meaning and default as the driver's (given
at most once; a bad value is a usage error, exit 2, with the driver's text: `-fcompat=owl` names the OWL build's flags). They take no
fast-math flag: the `render-emit-*` commands build with it off, the driver's default. They take no `-fmath=`: their maths is
always libm's. They take no `-fprecision=`: the pd modes compute in Pd's double there. They take no `-fsample-unroll=`:
`render-emit-*-arm` builds with the driver's default.

The `render-emit-*` commands and `dev queue-diag` / `dev route` / `dev param-info` accept `-I <dir>` / `-I<dir>` anywhere in their argv, repeatable,
with the driver's meaning; `dev param-info` loads in hvcc mode, as it always has. A `-I` with no value is a usage
error, exit 2.

`dev queue-diag` and `dev route` accept `--ext-path=<dir>` / `--ext-path <dir>` anywhere in their argv, repeatable, as the
render commands do: in libpd and pdlang mode the descriptors of the patch's classes are loaded before the verdict, as the
compile loads them, so a box of a loaded C external is that external (a connected `c:anything` outlet gives the
compile's own refusal, `a connection from an outlet of a C external that sends neither a float, a bang nor a list of
floats is not lowered in libpd / pdlang mode`, not the unknown class's `is not lowered by pdlang`). In hvcc mode no descriptor is read and standard
error gets the note `pdlang: note: --ext-path is read in libpd and pdlang mode only: hvcc mode lowers no C external`. A
directory that does not exist (`pdlang: error: the --ext-path directory '<dir>' does not exist or is not a directory`), or
the flag with no value, is a usage error, exit 2; a descriptor that fails to load is a refusal, exit 15, its text on
standard error.

`dev route <file.pd>` prints the route the control plan of the patch takes (`ControlPlan::build` after the lowering's
front-end rewrites, as `dev queue-diag` runs them), one line on standard output: `route: static` (the static loadbang
schedule), `route: timed` (the timed path), `route: queue` (the run-time queue) or `route: none` (no control plan), exit 0;
or `route: refused: <text>`, the plan's refusal, exit 15. It takes `dev queue-diag`'s options (`-fcompat=`, `--random-seed`,
the host options, the embedding options, `--ext-path`) but not `--all`. Both commands load the patch as a build does
before its lowering: the `--ext-path` descriptors are loaded, each `soundfiler read` the embedding options select is embedded and the other load-time reads are host-loaded. The lowering's checks around the plan are not run, so a patch the
emit refuses elsewhere may still print a route. After `route: queue` a second line gives the static loadbang
schedule's own verdict on the patch (`ControlPlan::static_refusal`: the step the build runs before it hands a refused
patch to the queue), which the public build does not report once the queue takes it: `static: refused: <text>`, the
text the build reports when the queue does not take the patch (a loadbang `metro` counter into an `osc~`: the `metro`'s
refusal, `a periodic / runtime-timed control object is outside the static loadbang schedule`), or, for a patch the queue takes before the static schedule is tried (an exposed host receive, a
`tabwrite~`, ...), `static: static` (the static schedule builds a plan too) or `static: none` (it builds the patch
with no plan: an `[r pin]` into a `metro` with `pin` exposed, which the static schedule keeps inert). In libpd / pdlang
mode a patch the static schedule refuses for a box's class, which the build then hands to the queue (the
`queue-fallback` warning, "Warnings" above), prints `route: queue` and that refusal (``static: refused: control: `f`
(node 2): value computation is not modelled by the static loadbang schedule``). After every
other route `dev route` prints the one line, but for the line below.

The plan builds a patch no route takes once more, the static schedule then modelling the value classes it lifts (a
`list` / `unpack` / `sel` / `route` whose output reaches a signal object), and reports the first build's refusal when
that build refuses too. When it ran, a last line gives its own verdict from the same `ControlPlan::build` call, where
that says more than the lines above: `lift: <route>` when it built the patch (the route above is its plan's: a loadbang
`[list append 3 5]` -> `[list length]` into a `*~` in the pd modes prints `route: static` then `lift: static`), or
`lift: refused: <text>` when its refusal is not the one printed above (a loadbang `[ft1 0.25(` into a lone `osc~ 440`
in the pd modes: `route: refused:` the hidden `route`, then `lift: refused:` the `ft1` message). The lines above it and
the exit status do not change.

They also accept `-O0` .. `-O3` anywhere in their argv (the last one wins), with the driver's meaning and default (`-O2`).
The `.ll` they write is printed after emission, so at `-O1` .. `-O3` it is the optimised IR. The library's plain `emit_native_object`,
`emit_object_for_triple` and `emit_arm_object` run no pipeline (`-O0`): the unit tests' IR locks use them; the `_opt` variants take a
level.
