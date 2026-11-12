# LLVM tools: research (backlog B-OP9)

Status: brief only. The review is not done yet; it replaces the "To review" lists below with findings.

pdlang emits LLVM IR through inkwell and links against LLVM 23.1.4 (`docs/TOOLCHAIN.md`). LLVM ships many tools for
profiling, optimisation, and static and runtime analysis, and pdlang uses only a few of them today (llvm-mca,
`-opt-bisect-limit`, llvm-objdump / llvm-size). This review finds out which of the rest are worth using, and how.

## Brief (operator, 2026-11-12)

For every tool, record:
- what it does, in one or two lines;
- which of pdlang's targets it works on: the x86-64 host, thumbv7em (OWL, Cortex-M4) and wasm32;
- whether it is in the LLVM 23.1.4 release tarball already in the image, or needs installing (pinned, with B8's
  image change);
- a command tried on a real pdlang build, with its output kept as evidence: patch builds compiled into a host program
  as OwlProgram builds them (the profiling rule in `docs/OWL-PROFILING.md`), and the compiler itself where the tool
  applies to it;
- a verdict: adopt (and where: a gate, a bench script, a one-off), later, or no, with the reason.

### 1. Profiling

- llvm-mca, as used now: its accuracy against the pedal (`docs/OWL-PROFILING.md` shows 2-3x undercounts), and
  `-mcpu=cortex-m4` scheduling model limits;
- llvm-exegesis: measured instruction latencies on the host, to check llvm-mca's model;
- `perf` with LLVM symbolisation (llvm-symbolizer), on native patch builds;
- llvm-xray: function-entry / exit tracing;
- `-ftime-trace`, `-time-passes` and pass instrumentation: where compile time goes in pdlang's mid-end;
- profile data: `-fprofile-instr-generate`, llvm-profdata, and whether profile-guided optimisation of the emitted
  patch code is possible or useful;
- on OWL: the Cortex-M4 DWT cycle counter (100% = 3500 cycles per sample), and how to bracket one object's code.

### 2. Optimisation

- opt pass pipelines and `-print-pipeline-passes`, against what pdlang's mid-end runs now;
- optimisation remarks: `-pass-remarks*`, `-fsave-optimization-record`, opt-viewer, llvm-remarkutil (why a loop was
  not vectorised, why a call was not inlined);
- `-opt-bisect-limit` and `-print-after-all` / `-print-changed`, as used in cycle 113, written up as a recipe;
- llvm-reduce and bugpoint: shrinking IR that shows a miscompile or slowdown;
- llvm-extract and llvm-link: isolating one function from an emitted module;
- LTO across the patch and the OwlProgram wrapper, and llvm-bolt (host only);
- Alive2 (outside LLVM) for checking that a hand-written IR transform is sound.

### 3. Static analysis

- the IR verifier and the lint pass (`opt -passes=verify,lint`) on every emitted module;
- llvm-diff, and FileCheck / lit-style tests on emitted IR, against pdlang's own `irdiff`;
- size and layout: llvm-size, llvm-nm `--size-sort`, llvm-objdump, llvm-readobj, llvm-dwarfdump, and stack-size
  sections (`-stack-size-section`) for the Cortex-M4 stack budget;
- clang-tidy and the clang static analyzer (scan-build) on the C parts: the host harness, the generated headers and
  the OwlProgram wrapper.

### 4. Runtime analysis

- sanitizers (ASan, UBSan, MSan, TSan) on native patch builds and the C harness, and on the Rust compiler where
  stable Rust allows;
- source-based coverage (llvm-cov, llvm-profdata) on the compiler and on emitted patches;
- fuzzing: libFuzzer / cargo-fuzz on the parser, and differential fuzzing of patches against libpd.

## Output

- Findings in this file, one section per tool group, with a short table of verdicts at the top.
- Evidence (commands and outputs) under `harness/evidence/llvm-tools/`.
- Adopted tools get a recorded command in `docs/OWL-PROFILING.md` (profiling) or `docs/JUDGING.md` (checks), and
  a backlog item for each change they need (image, gate, bench script).
- No compiler or gate behaviour changes as part of the review.
