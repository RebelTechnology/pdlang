## Observed today (facts only, no scores)

Each line is a fact read from a transcript in `devx/reports/baseline-transcripts/<scenario>/<tool>/transcript.txt`. None of it is a
judgement; the judged half is pending (E1). Commands are the ones the simulated user typed (see each scenario's `docs_allowed`).

**A01 first contact**
- pdlang reaches a linkable native object in 2 commands: `pdlang --help`, then `pdlang render-emit-ctx a01_hello.pd a01_hello.o`.
  The object links into the suite's C host and renders (peak 0.999743). hvcc needs 3 commands (`hvcc --help`,
  `hvcc a01_hello.pd -o out -n a01`, then `cc -c` and `c++ -c` on `out/c`): 28 generated files under `out/`, 11 objects, no Makefile.
  clang needs 2 commands.
- `pdlang --help` prints the usage on stderr and exits 2. `hvcc --help` and `clang --help` print on stdout and exit 0.
- The pdlang build command prints the parse dump and the whole LLVM IR on stdout: 3168 bytes for this two-object patch.
  The hvcc and clang builds print nothing on stdout.
- Time to the first artifact, one measurement: pdlang 0.02 s, clang 0.03 s, hvcc 1.3 s.

**A02 three targets**
- pdlang picks the target by command name (`render-emit-ctx`, `render-emit-ctx-wasm`, `render-emit-ctx-arm`); the three objects are
  an x86-64 ELF, a wasm module and an ARM ELF. pdlang writes no header; hvcc writes `out/c/Heavy_a02.h`.
- hvcc needs 4 commands: one `hvcc` run, then a compiler line per target (cc / c++, emcc / em++, arm-none-eabi-gcc / g++).
  The ARM compile exits 0 and prints 5489 characters of warnings on stderr.

**A07 options**
- `pdlang --help` lists `--max-sample-rate` and `--noise-seed`. It lists no optimisation, debug-info or block-size option.
  `hvcc --help` lists none of them either.
- pdlang exits 0 for `-O2`, `-g`, `--sample-rate 48000`, `--block-size 64`: the word after the output name is taken as the path of the
  optional `.ll` file, so a file named `-O2`, `-g`, `--sample-rate`, `--block-size` is written. `-MD` (A08) does the same.
- `pdlang -c a07_saw.pd -o a07_c.o` exits 2: `pdlang: error: unknown command '-c'`.
- hvcc exits 2 for `--sample-rate 48000` and for `--block-size 64`: `hvcc: error: unrecognized arguments: ...`.

**A08 Makefile**
- With a one-rule Makefile, pdlang and hvcc both: build, report `is up to date` on the second `make`, and rebuild after `touch` of the
  patch. clang does too.
- Twelve builds of the same patch: pdlang gives 1 distinct object and 1 distinct LLVM IR text; clang gives 1 distinct object; hvcc gives
  12 distinct generated `Heavy_a08.cpp` (the identifiers are random, for example `sPhasor_OfrOv1NY` in one build and
  `sPhasor_qsMjWCM0` in another, and a statement is sometimes reordered) and 2 distinct objects (the same 2 / 12 in 3 repeats).
  A single rebuild-and-`cmp` of `Heavy_a08.o` matched in 6 of 8 reruns for hvcc and in every run for pdlang and clang (recorded as
  `info` in the report).
- Each pdlang `make` prints 3276 bytes of LLVM IR on stdout.
- Exit status for an error in the patch: pdlang 15 (its other codes are 13 for an unreadable file and 14 for a parse error),
  hvcc 1, clang 1. `make` stops with status 2 on all three.
- `--help` of pdlang and hvcc mentions no dependency-file option. clang `-MD -MF a08_dep.d` writes `a08_dep.d`; pdlang takes `-MD` as
  the `.ll` path and writes no dependency file.
- hvcc `--results_path res.json` on the broken patch ends in a Python `TypeError: Object of type NotificationEnum is not JSON
  serializable` and leaves a 114-byte `res.json` that is not valid JSON. pdlang has no machine-readable diagnostics.
  `clang -fdiagnostics-format=sarif` prints JSON.

**C01 truncated record** (`c01_trunc.pd` ends in `#X connect 0 0 1`)
- pdlang, exit 14: ``PARSE FAILED: pd parse error (record 5): `#X connect` needs 4 integer fields``. No file name. Record 5 counts
  the `#N canvas` line; the cut-off line is line 4 of the file.
- hvcc exits 0 without a message and writes the C sources (8 `.c` files).

**C02 unknown object** (`oscc~ 440`, the first object, at x=30 y=30)
- pdlang, exit 15, one line of 412 characters:
  ``GRAPH LOWERING FAILED: node 1 inlet 0 is driven by `oscc~`, expected osc~/phasor~/sig~/...`` followed by the list of supported
  objects, which is printed twice. `node 1` is the `dac~`; `oscc~` is node 0. The words unknown, typo and did-you-mean do not appear.
- hvcc, exit 1: three errors for the one typo. The first is ``Error pd2hv:  in "" @ (x:0, y:0): Don't know how to parse object "oscc~"``;
  it gives (x:0, y:0) and no file name.
- clang on the C analogue: ``c02_ref.c:2:10: error: use of undeclared identifier 'ccount'; did you mean 'count'?``, the source line, a
  caret, a fix-it line and a note at the declaration.

**C03 unsupported object** (`expr~ \$v1*2`, valid in vanilla Pd)
- pdlang, exit 15: the same ``node 2 inlet 0 is driven by `expr~`, expected osc~/...`` form as the typo in C02. The word unsupported
  does not appear. `fft~` gives the same form.
- hvcc, exit 1: a Python traceback from its expression parser on the escaped form `\$v1*2`. `fft~`: ``Don't know how to parse object "fft~"``.

**C04 bad argument** (`lop~ abc`, the second object)
- pdlang, exit 15: ``GRAPH LOWERING FAILED: lop~ (node 1) cutoff arg is not a number``. No file name, no argument text.
- hvcc exits 0 without a message and writes the C sources.

**C05 bad connection** (`#X connect 0 0 1 5`, `dac~` has two inlets)
- pdlang, exit 15: ``GRAPH LOWERING FAILED: dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5``.
- `#X connect 0 3 1 0` (`osc~` has one outlet): pdlang exits 0 and writes an object. hvcc exits 1 for both patches
  (``connects to out-of-range let: list index out of range`` for the inlet).

**C06 signal and control**
- A signal outlet connected to the control inlet of `[print c06]`: pdlang and hvcc both exit 0, write their artifacts, and print no
  diagnostic.
- A message box connected to the right inlet of `[*~]`: pdlang and hvcc both exit 0.

**D01 non-finite output** (`osc~ 440` times 100 into `exp~`)
- pdlang and hvcc both give 625 non-finite output frames out of 4096, the first at frame 0 (`host: ... nonfinite=625
  first_nonfinite=0`). No tool output, build or run, names `exp~` or the patch. Neither `--help` contains nan, finite, probe,
  sanitizer or assert. pdlang accepts `-g` (exit 0) and writes the IR to a file named `-g`; hvcc accepts `-v`.
- The proposal's original patch (`osc~ 440` divided by `phasor~ 100` with `/~`, the divisor exactly 0 at each cycle start) stays
  finite in both tools (peak 479.066).
- clang with `-fsanitize=integer-divide-by-zero` on the C analogue prints ``d01_ref.c:2:12: runtime error: division by zero``.

**D05 host misuse** (the suite's host; the buffers are placed against a guard page)
- pdlang: `pdlang_process` before `pdlang_init` exits 0 with the same peak as correct use (0.999743). A state buffer 16 bytes
  smaller than `pdlang_ctx_size()` ends with SIGSEGV (exit 139) and no message; so does an output buffer of n instead of 2n floats.
  A block of 0 frames exits 0 and renders nothing.
- hvcc: an output buffer smaller than the channel count times n ends with SIGSEGV (139) and no message; a block of 0 frames exits 0.
  `no-init` and `small-ctx` do not exist (the library allocates the context).
- clang with AddressSanitizer on the C analogue: ``ERROR: AddressSanitizer: heap-buffer-overflow`` with the source line, exit 1.

**About this run**
- The suite ran twice on the same tip: every pass / fail / n/a result was identical in the two runs (568 check results). The only
  difference was one `info` line, the single rebuild-and-`cmp` for hvcc in A08 (fail in one run, pass in the other).
- Pd vanilla is not run (N/A: not installed in the image; Phase 4b libpd). Where this list says nothing about a vanilla behaviour,
  it is unknown.
