# tests/tools/: the parity harness and the suite's tools

The compliance suite's own tools (`render.sh`, `cases.py`, `validate.py`, ...) are described in `../README.md`. This
page is about the parity harness, the SNR-cluster oracle, and the tools beside it. The harness measures pdlang's
parity with **mainline hvcc**: a pdlang render (the "candidate") is scored against N seeded hvcc builds of the same
patch.

## Files
- `harness.py` — stdlib-only oracle: runs hvcc → C, compiles with gcc/g++,
  renders N seeded builds, computes SNR clusters. No numpy/scipy/tinywav.
- `render_driver.c` — self-contained renderer driver (writes raw float32; no WAV lib).
- The other runners, libraries, shims and self-tests: each is run by a `ci/run.sh` tier, a test or a command of
  `AGENTS.md` section 5 (`docs/DESIGN-suite-legs.md` section 7 lists them by role). Sub-directories: `forms/` (the
  vanilla form table), `inexact/` (the inexact leg), `owl/` (the OwlProgram link recipe and the OWL host shim, its
  `README.md`), `plib/` (the OWL patch library legs, its `README.md`).
- Their inputs are beside this folder: `../corpus/` (the corpus and its probes), `../fixtures/` (what a runner or a
  self-test reads) and `../baselines/` (the pd-mode legs' baselines, its `README.md`).
- Not here: the measuring tools no gate or test runs (the soft-double and loop censuses, the refusal lister, the stack
  report, the OWL device test kit, hvcc's OWL reference script) are kept in a separate tools collection outside this
  repository.

## Why not reuse hvcc's own test harness directly?
Its template `Makefile` hardcodes `clang` (absent as the default CC path we rely
on) and its WAV driver needs `tinywav`, an **uninitialised git submodule** here,
plus numpy/scipy (absent in the venv, which has **no pip**). So the harness drives
the compiler itself (gcc/g++) and emits **raw float32**, compared with a stdlib
SNR — no external deps.

## Run
```bash
cd pdlang/tests/tools
python3 harness.py <patch.pd> --n 4 --sr 48000 --bs 480 --blocks 100
```
Exit 0 iff hvcc is self-consistent (intra-cluster min SNR ≥ 90 dB).

## Candidate-vs-reference API (pdlang drop-in point)
```python
# reference_renders: list[list[float]]  -- hvcc's N seeded builds
# candidate_render:  list[float]        -- a pdlang render, or another hvcc build
snr_cluster(reference_renders, candidate_render) -> float   # best dB vs any ref
```
A pdlang render of the same length/geometry (`--candidate`), read with `read_f32`, passes when
`snr_cluster(hvcc_builds, pdlang_render) >= 90.0`. The render-geometry contract is
channel-major: `nOut` channels × `blockSize` × `numBlocks` float32, matching
`render_driver.c`.

## Seed pin for `noise~` (opt-in)
hvcc's `random` object (`hv2ir/HLangRandom.py`) draws its C seed from Python's
global `random` module on EVERY build (`int(random.uniform(-2147483647,
2147483648))`), so any patch with `noise~` renders differently per build. Unpinned,
hvcc's own verbatim `test-noise.pd` scores **-3.04 dB** hvcc-vs-hvcc (N=4).

```bash
# pin: every build runs random.seed(S) right before hvcc.compile_dataflow
python3 harness.py <patch.pd> --n 4 --hvcc-seed S [--candidate <exe>]
# print the integer seed(s) hvcc baked into its C (cRandom_init order) and exit
python3 harness.py <patch.pd> --hvcc-seed S --print-hvcc-seeds   # -> HVCC_SEEDS=s1,s2
```
Pinned, the seeds are identical across builds and test-noise.pd is **inf dB**
self-consistent. pdlang takes the SAME integers: `pdlang render-emit-mul[-wasm]
<pd> <o> [ll] --noise-seed s1[,s2..]` (one per `noise~` in FILE order — the order
hvcc reduces objects and emits `cRandom_init`). pdlang never re-implements
Python's Mersenne Twister; without `--noise-seed` each `noise~` gets its default seed (`../../docs/CLI.md`,
`--noise-seed`). With `--hvcc-seed` absent nothing is inserted: the generation script and argv are hvcc's own,
the path `ci/run.sh full` uses.

## `bp~` and the wasm libm
pdlang computes `bp~`'s coefficients at init from the runtime sample rate in
hvcc's f32 order; the one transcendental, `cos(omega)`, is `llvm.cos.f32` = a libm
`cosf` call. The hvcc oracle is ALWAYS the native gcc build (glibc `cosf`), while
the wasm candidate links wasi-libc's `cosf`. On this host the two differ by exactly 1 ULP
on 20112 of 1,078,984,704 inputs in [0, 3.25); the 14-row coefficient table is
bit-identical under both libms. So a wasm `bp~` render can, for a rare
fc/sr, carry a 1-ULP a1 difference vs hvcc — expected to stay far above 90 dB,
but it is a libm property, not a pdlang bug, and is not hidden.

## Signal `s~`/`r~` and hvcc's schedule order
hvcc lowers every signal `s~ N` to a `__varwrite~f` of a zero-initialised var and
every `r~ N` to a `__varread~f` (no graph edge between them). Whether a read sees
the current or the PREVIOUS sample is decided by hvcc's leaf-first DFS schedule:
all var writes are scheduled first, in NAME order (the file order of the first
`s~`/`r~` object of each name), each preceded by its input chain. So `r~` is a
pure alias in the usual shapes (verbatim test-send_receive.pd, reversed file
order, fan-out), but a read inside an EARLIER-scheduled write's chain (a feedback
loop, or a chain `s~ b <- .. <- r~ a` with `b` named first in the file) is one
sample late. pdlang reproduces exactly that (`SendRecvPlan` in `crates/pdlang-codegen/src/lower/plans.rs`).
Consequence for test authors: **moving an s~/r~ object earlier in a .pd file can
change hvcc's output** (a one-sample shift measures ~25 dB on a 440 Hz sine), so
keep the file order when you edit a send/receive patch. A dac~ inlet with nothing
connected renders silence on both sides.

## Persistent-state ABI shims
`pdlang render-emit-ctx[-wasm|-arm] <file.pd> <out.o> [out.ll] [--noise-seed ..]`
emits `pdlang_ctx_size` / `pdlang_init(ctx, sr)` / `pdlang_process(ctx, out, n)`
for the same graphs as `render-emit-mul` (spec: `../../docs/STATE-ABI.md`). Two shims
drive it (`pdlang_ctx_shim.c`, `pdlang_ctx_shim_wasm.c`), beside the render shims:
```
gcc -O2 -o ctx_exe pdlang_ctx_shim.c ctx.o -lm        # native, same argv as pdlang_render_shim
python3 harness.py <patch.pd> --n 4 [--hvcc-seed S] --candidate ./ctx_exe
$WASI_CLANG --target=wasm32-wasi --sysroot=$WASI_SYSROOT -O2 -o ctx.wasm pdlang_ctx_shim_wasm.c ctxw.o
PDLANG_WASM=ctx.wasm python3 harness.py <patch.pd> --n 4 --candidate ./wasm_candidate.sh
```
The native shim's default path is init once + one `pdlang_process` per block, its
channel pointers `{out+2*bs*b, out+2*bs*b+bs}` (`out[0]` = L, `out[1]` = R), so it writes
the SAME file as `pdlang_render_shim`. Test-only env
modes (never the default): `PDLANG_CTX_PARTITION=1,7,64,480,13` (irregular block
sizes, each call writing straight into the L and R streams), `PDLANG_CTX_MODE=two` (two interleaved instances, B written to
`<out>.b`), `PDLANG_CTX_MODE=reinit` (render, re-init the used ctx, render again),
`PDLANG_CTX_MODE=broken` (deliberately WRONG: re-init before every block — the
discrimination candidate; it must fail the oracle).

## ARM objects: hard-float link
`render-emit-mul-arm <file.pd>` and `render-emit-ctx-arm <file.pd>`
emit Cortex-M4F objects (AAPCS-VFP hard-float calling convention, FPv4-SP-D16 only;
`../../docs/STATE-ABI.md` §ARM). Link them with the OWL flags, against the UNMODIFIED
shims:
```
BIN=$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin
GCCF="-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs -O2"
$BIN/arm-none-eabi-gcc $GCCF pdlang_render_shim.c render_arm.o -o render.elf -lm
$BIN/arm-none-eabi-gcc $GCCF pdlang_ctx_shim.c    ctx_arm.o    -o ctx.elf    -lm
```
(`-lm`: init calls `cosf`/`fminf`/... for bp~/hip~/lop~; the f64 init math links
libgcc's `__aeabi_d*`.) `-mfloat-abi=softfp` does not link (the objects use VFP
register arguments). Emit + link only, no run (the harness has no Cortex-M device). Reference object
`crates/pdlang-codegen/testdata/render-refs/pdlang_render_arm.{ll,o}`, checked byte for byte by the codegen unit tests
`render_refs_tests` (`crates/pdlang-codegen/src/render_refs_tests.rs`).

## Writing a probe: `mkprobe.py`
A hand-written `.pd` indexes every `#X connect` by box position, and one misindexed line costs a run.
`mkprobe.py` writes the file from a spec that names boxes by label:
```
# pdemo_count: a counter, printed
lb: obj loadbang
met: obj metro 5 @20,50
cnt: obj f
inc: obj + 1
pr: obj print c
lb -> met
met -> cnt
cnt -> inc
inc -> cnt:1
cnt -> pr
```
A comment is a whole line starting with `#` (other than `#A`); `@X,Y` places a box (without it boxes stack in
columns, 30 px apart); a port is `LABEL:N`, and a missing one is 0; an optional first `canvas X Y W H FONT` line sets
`#N canvas` (default `0 0 900 700 10`).
A box's data record is an `#A` line right below it, as Pd writes it (a `text define -k`'s contents; the final `;` may
be left out):
```
def: obj text define -k \$0-t @400,20
#A set 60 c 1 \; 62 d 0.5 \;;
```
It is written right after its box line and is not a box (box numbers count `#X` box lines only); a box may have
several.
A table filled at load is an `array` box, `LABEL: array NAME SIZE [FLAGS] [@X,Y]`, with its contents in an `#A`
record (the first index, then the values):
```
tab: array p157ta 4 @600,20
#A 0 0.1 0.3 0.7 -1.3
```
It is written as Pd saves a "Put > Array" graph (`#N canvas ... (subpatch) 0;`, `#X array NAME SIZE float FLAGS;`,
the `#A` lines, `#X coords ...;`, `#X restore X Y graph;`; FLAGS default 1, save the contents) and is one box with
no ports.
`python3 tests/tools/mkprobe.py SPEC -o p<topic>_x.pd` writes the boxes in spec order, then one `#X connect` per
connection in spec order; kinds `obj`, `msg`, `floatatom`, `symbolatom`, `listbox`, `text`, `array`, the text as it
appears in a `.pd` (escapes included). It stops with `mkprobe: SPEC:LINE: ...` (exit 1, no file) on an unknown or
duplicate label, an unknown kind, a port past a box's outlets / inlets where the class is known (`ports()`: messages,
atoms, arrays and the common vanilla classes with Pd 0.56's argument rules, e.g. `sel 0 1` has 1 inlet and 3 outlets;
an abstraction is not checked), an `array` box that is not `NAME SIZE [FLAGS]`, or an `#A` line that is empty, comes
before any box, follows a connection or `canvas` line instead of its box, or follows a box that is not an `obj` or an
`array`. No other subpatches, no graph of several arrays, no `#X declare` lines. The probe rules of
`../../AGENTS.md` section 6 (a `p<topic>_` name, a static-path probe's idle `[r pin]` and `[*~ 0]` carrier) are the
author's: the helper writes only what the spec says. `test_mkprobe.py` (in `quick`) rebuilds six committed probes
byte for byte (`p195a_get` with its `#A` record, `p157a_load` with its array: suite patches in `../patches/vanobj`) and
checks every error.

## The `-march` CPU list: `check_march_cpus.sh`
`pdlang_codegen::X86_64_CPUS` (`crates/pdlang-codegen/src/lib.rs`) copies the note clang prints for an unknown
x86_64 CPU, because LLVM has no check a caller can run. `ci/container.sh run sh tests/tools/check_march_cpus.sh` (image-only)
compares the list with the note of the image's clang (`/opt/llvm/bin/clang`, the LLVM release pdlang links; the script
stops with exit 2 unless its version is `llvm-config --version`'s) and prints each `missing:` / `extra:` name, or
`order differs`, and exits 1 on any; on an LLVM bump, run it and copy the new note's names. `--self-test` (in `quick`)
runs the check, then plants a missing and an extra name in a copy of the source and expects them reported.

## Inexact builds: `inexact/` (tolerance, the OWL maths map, kernel accuracy)
The two inexact build flags (`-fmath=host`, `-fprecision=single`) are judged by tolerance against the default
build, never bit for bit (`../../docs/DESIGN-inexact.md`).
- `python3 tests/tools/inexact/tolerance.py REF.f32 CAND.f32 [--geom SR:BS:NBLK] [--limits FILE --kernel NAME...]`
  (any host): per channel the oracle's sample-wise SNR (SER), the max absolute and relative error, the pitch error in cents over the tonal
  windows (a bin's phase advance per sample; within 3e-6 cents on float32 tones from 110 Hz to 15 kHz), the
  fundamental's phase, pdref's lag report and spectrum; with `--limits` (`inexact/limits.tsv`, per kernel) a
  verdict, exit 1 on FAIL. Renders are pdref's (`--out DIR` keeps `pd.f32` / `pdlang.f32` per row).
  `test_inexact.py` (in `quick`) runs it on synthetic renders and the limits fixtures in `../fixtures/inexact/`.
- `PDLANG_OWLPROG_SRC=<OwlProgram> ci/container.sh run sh tests/tools/inexact/build_owl_hostmath.sh OUT` builds
  `OUT/libowl_hostmath.a`: the 32 `pdlang_*` imports a `-fmath=host` object calls, mapped as an OWL host maps them
  (`owl_hostmath.c`: OwlProgram's `fast_*` / CMSIS kernels for exp, pow, log, log2, log10, sin, cos; libm for the
  rest), with the firmware-size tables made by OwlProgram's own generators and its fallback tables;
  `OUT/hostmath_check` calls each import once.
- `OUT/kernel_err` (built by the same script) prints, per object measured on the OWL pedal, the error of
  the OWL kernels (both table sets) and of Pd's formula in binary32 against Pd's double, in cents or dB (TSV).

## `irdiff_mode.sh`'s row selector
A selected object is an `#X obj` line whose name matches the selector whole (the default queue objects, `--sel REGEX`,
or any line with `--all`), after an optional one-level library prefix: `--sel popmenu` selects `popmenu` and
`else/popmenu`, never `popmenu2` or `else/xpopmenu`. `test_irdiff_mode.sh` (in `quick`) checks it through `--tag`.
Besides the corpora, the probes (`probes/*.pd`, `probes/<row>/*.pd`) and the suite rows, the rows include every `*.pd`
directly in a folder `irdiff-sets.txt` lists: the flat patch sets of the crates' `testdata/` outside a `probes/`
folder, compared on every kind as a probe row, but for an abstraction another `.pd` of the folder uses (an `#X obj`
naming its stem); a listed folder that does not exist is exit 2. A folder holding an include file, or an abstraction
only a patch elsewhere uses, is not listed: a glob over every testdata `.pd` would make each a row.

## `irdiff_mode.sh`'s census and warning options
- `--keep-names` writes, per row, each side's driver IR at `-O0` (the lowering's own value names, no passes) to
  `<out>/names/<key>.base.ll` / `.new.ll` (with `.err`, `.rc`), for a census by IR shape; nothing compares them, the
  summary counts are as without it, and a `keep-names <dir>: rows=<n> base-exit0=<a> new-exit0=<b>` line follows.
- `--drop-warning NAME` (repeatable) drops each diagnostic block of that named warning (the `warning:` line, its source
  and caret lines and its `note:` lines, holding `[-W<NAME>]`) from both sides' stderr before the compare; the render
  kinds print warnings without a name (`pdlang: warning: ...`) and keep them. `drop-warning <names>:
  identical-once-dropped=<k>` counts the identical comparisons whose stderr differed before the drop.
- The suite's tap / sf copy step runs under `$SCRATCH_DIR/.irdiff_suite.lock`, so parallel runs may start together.
`test_irdiff_mode.sh` checks both options on fake binaries.

## Known limitations (honest)
- Only input-less patches (osc~→dac~ class) are supported by `render_driver.c`;
  patches with signal inputs need an input-feeding driver.
- SNR is O(n²) pairwise across builds — fine for N≤8, short renders.
- `snr_cluster` is best-match (not centroid) because hvcc itself is
  non-deterministic across builds; for osc~ the cluster is a point.
