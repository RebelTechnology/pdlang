# LLVM tools: research

Status: the review is done. Adopted tools have their commands in
`docs/OWL-PROFILING.md` section 7 (profiling, and the checks on a change at its end).

## Verdicts

Every command was run on real pdlang builds: hvcc's `speed/test-14-obj-osc` (osc14), FascinationMachineI (fm1) and
the OWL library's `4_saw` `owl_hypersaw` (hypersaw, in `tests/tools/plib/gate-patches.txt`), each in hvcc and pdlang mode
for x86-64, thumbv7em and wasm32 (72 emits, all rc=0), plus the OWL library's
ACID_Groovebox for the pedal comparison. Everything ran in the pinned image (`pdlang-ci:c31`, LLVM 23.1.4) except
`perf`, which ran on the dev host (x86-64, glibc 2.26). Section 1 and 4 runs link the patch object into a native host
program (`prof_host.c`: `pdlang_init` + `pdlang_process`, the way OwlProgram links pdlang's object into its
wrapper). "In image" means in
`/opt/llvm/bin` (`tools.txt`).

Sections 1 and 4:

| Tool | In image | Verdict | Where |
|---|---|---|---|
| llvm-mca `-mcpu=cortex-m4` | yes | adopt (in use) | ranks changes; ACID_Groovebox 1.5x / 1.9x under the pedal; `docs/OWL-PROFILING.md` §7 |
| llvm-exegesis | yes, but cannot measure | no | the tarball is built without libpfm; it cannot run on a Cortex-M4 anyway |
| `perf` (stat, record, annotate) | no (host has it) | adopt | one-off recipe on the host, static host builds (`s1_perf.sh`); image package later (B8) |
| llvm-symbolizer | yes | no (for now) | names only the function (no debug info); perf already does that |
| llvm-xray | yes | no | host only (clang refuses it for thumbv7em); one function per patch, so no detail |
| `-time-passes`, `-time-trace`, pass instrumentation | yes (opt / llc) | adopt | one-off recipe (`s1_timepasses.sh`); a pdlang `-ftime-report` flag later |
| IR profile (`pgo-instr-gen`) + llvm-profdata | yes | adopt (counts) | block counts of a patch, one-off (`s1_pgo.sh`) |
| PGO of emitted patch code | yes | later | -10/-11% ns/frame on the host, but OWL has no way to collect a profile |
| Cortex-M4 DWT cycle counter | on OWL | later, needs a run on the pedal | recipe only (`docs/OWL-PROFILING.md` §7) |
| ASan on patch IR + host | yes | adopt | a check (`docs/OWL-PROFILING.md` §7): 6/6 clean, the short-state control caught; the report-only `sanitize` tier: 379 suite rows clean |
| MSan on patch IR + host | yes | adopt | with ASan: 6/6 clean on an uninitialised state |
| TSan | yes | no | the state ABI is one state per thread; nothing to race |
| UBSan (C host, shims) | yes | no gate | C only; the host-c example is clean; 10 of 16 shims build with it; the externals runtime's C tests are clean in the `sanitize` tier |
| Rust sanitizers on the compiler | nightly only | no | `-Z` options are refused by the pinned stable 1.99.1 |
| llvm-cov on the compiler (`-C instrument-coverage`) | yes (stable rustc) | adopt | one-off check (`docs/OWL-PROFILING.md` §7): 32.6% of lines run by 18 compiles; the unit tests' in the report-only `unitcov` tier: 93.3% of lines |
| llvm-cov on emitted patches | yes | no | pdlang emits no coverage mapping; the IR block counts above stand in |
| cargo-fuzz / libFuzzer on the parser | no (cargo-fuzz), runtime yes | no (for now) | needs nightly; a black-box CLI fuzz ran instead (`s4_fuzz.sh`) |
| differential fuzzing against libpd | - | later | design below, not built |

Sections 2 and 3:

| Tool | In image | Verdict | Where |
|---|---|---|---|
| `opt -print-pipeline-passes` | yes | adopt (in use) | the mid-end regeneration recipe (`crates/pdlang-codegen/testdata/midend/gen_pipelines.sh`) |
| optimisation remarks (`opt -pass-remarks*`, `-pass-remarks-output`) | yes | adopt | one-off recipe (`s2_remarks.sh`); a pdlang remarks flag later |
| llvm-remarkutil | yes | adopt | with the remarks recipe; `size-diff` for stack / instruction growth |
| opt-viewer | scripts yes, Python deps no | later | needs PyYAML + Pygments in the image (B8) |
| `-opt-bisect-limit`, `-print-changed`, `-print-after-all` | yes | adopt | one-off recipe (`s2_bisect.sh`) |
| llvm-reduce | yes | adopt | one-off recipe (`s2_reduce.sh`, 10 s on fm1) |
| bugpoint | no | no | not in the tarball; llvm-reduce replaces it |
| llvm-extract, llvm-link | yes | adopt | one-off recipe: one function to llc / llvm-mca (`s2_extract.sh`) |
| LTO (clang `-flto` + lld) | yes | no (for now) | no gain measured; OwlProgram's gcc link cannot read bitcode |
| llvm-bolt | yes | no | host only, no gain measured; OWL is the target |
| Alive2 | no | no | not tried: not in the image; pdlang has no hand-written IR transform to check |
| `opt -passes=verify,lint` | yes | adopt (built) | the `irlint` tier (`tests/tools/irlint.sh`, `ci/README.md`): every suite module, ~6 min; its first run lint-flagged 1168 of 22,108 |
| llvm-diff | yes | adopt | triage beside `tests/tools/irdiff_mode.sh`, not in its place |
| FileCheck / lit | no | no | not tried: not in the tarball; Rust unit tests already check IR text |
| llvm-size | yes | adopt (in use) | hvcc-mode `.text`; `docs/OWL-PROFILING.md` |
| llvm-nm `--size-sort` | yes | adopt | one-off recipe (`s3_size.sh`) |
| llvm-objdump | yes | adopt (in use) | `docs/OWL-PROFILING.md`, `AGENTS.md` (libpd kernels) |
| llvm-readobj / llvm-readelf | yes | adopt | one-off recipe: sections, `--stack-sizes` |
| llvm-dwarfdump | yes | no (for now) | pdlang emits no debug information (`-g` has no effect) |
| stack sizes (`llc -stack-size-section`, prologepilog remarks) | yes | adopt (built) | the report-only `stacks` tier (`stack_report.py`, `ci/README.md`): every gated OWL library patch, three modes |
| clang-tidy | yes | no gate | one-off run: no real defect in the C shims |
| scan-build (clang static analyzer) | yes | no gate | one-off run: 24 reports, none a real defect |

One finding cuts across both sections: **the IR every measurement in this document read had been through the
code generator's IR passes once**, not the mid-end's output alone: the `-S -emit-llvm` / `-c -emit-llvm` output it was
taken from ran the code generator before printing, so the printed module carried the changes CodeGenPrepare and loop
strength reduction make in place (`sunkaddr`, `splitgep`, `scevgep`, `lsr.iv` values: 1312 `splitgep` in fm1 pdlang
thumbv7em even at `-O0`; `s2_pipeline.txt`). Consequences, all measured on that IR: `opt -passes=<pdlang's O2>` on
pdlang's `-O0` IR did not give pdlang's `-O2` IR (5 of 5 modules differ, 931 to 14612 diff lines); `llc` on pdlang's
`-O2` bitcode gave a `.text` up to 96 bytes off pdlang's own object (fm1 pdlang thumbv7em 44007 vs 43911); so every
opt / llc number below is close to, not equal to, pdlang's. `-emit-llvm` writes the module before code generation, as
clang does (docs/CLI.md, `-O`): on `-Xclang -disable-llvm-passes` input `opt` gives pdlang's `-S -emit-llvm` text
(docs/CLI.md, "Reproducing the mid-end with `opt`"), and a rerun of a recipe below reads that IR.

pdlang emits LLVM IR through inkwell and links against LLVM 23.1.4 (`docs/TOOLCHAIN.md`). LLVM ships many tools for
profiling, optimisation, and static and runtime analysis, and pdlang uses only a few of them today (llvm-mca,
`-opt-bisect-limit`, llvm-objdump / llvm-size). This review finds out which of the rest are worth using, and how.

## Brief (2026-11-12)

For every tool, record:
- what it does, in one or two lines;
- which of pdlang's targets it works on: the x86-64 host, thumbv7em (OWL, Cortex-M4) and wasm32;
- whether it is in the LLVM 23.1.4 release tarball already in the image, or needs installing (pinned, with B8's
  image change);
- a command tried on a real pdlang build, with its output kept as evidence: patch builds compiled into a host program
  as OwlProgram builds them (the profiling rule in `docs/OWL-PROFILING.md`), and the compiler itself where the tool
  applies to it;
- a verdict: adopt (and where: a gate, a bench script, a one-off), later, or no, with the reason.

### 1. Profiling (reviewed)

Each entry as in section 2. The native hosts are `prof_host.c` linked with pdlang's own `-O2` x86-64 objects from
`emit.sh` (`s1_hostbuild.sh`; dynamic and `-static`). Host figures (fm1, best of 3, 20000 blocks of 64 frames):
hvcc mode 23.2 ns/frame, pdlang mode 53.7; osc14 66.5 / 280.2; hypersaw 3.3 / 3.4 (`s1_hostbuild.txt`; hypersaw
gets no parameters here, and its last block's checksum is the same constant in both modes).

**llvm-mca, as used now** (`s1_mca.sh`, `s1_mca_m4.s`, `s1_mca.txt`).
- Does: a static pipeline simulation of a straight block of instructions with the target's scheduling model.
- Targets: x86-64 and thumbv7em (cortex-m4); wasm32 has no scheduling model.
- Image: yes.
- Tried: llc `-O2` on pdlang's shipped `-O2` IR, a script dumping the per-sample loop as one block,
  `llvm-mca -iterations=100`:
  - ACID_Groovebox, thumbv7em: hvcc mode 928 cycles per sample plus 6 calls, pdlang mode 751, no
    calls. Against the pedal's run 2 (`docs/OWL-PROFILING.md` §3, 1% = 35
    cycles): hvcc mode 39% = 1,365 cycles, **1.47x** the estimate; pdlang mode 41% = 1,435, **1.91x**. Run 2 was on
    an older build, so pdlang mode's later changes are in the estimate and not in the pedal figure.
  - fm1 on the x86-64 host (`-mcpu=znver4`) against `perf stat` on the same object (below): hvcc mode 131 cycles per
    sample estimated vs **85.6 measured** (the estimate is 1.53x over: it counts all 10 blocks of the loop on every
    sample); pdlang mode 173 vs **198 measured** (0.87x: the per-sample loop sits inside the block loop, whose header
    and queue work it leaves out). So the method is neither a lower nor an upper bound on its own; it is a rank.
  - The cortex-m4 model (`-instruction-info` on `s1_mca_m4.s`): one resource (`M4Unit`), every instruction issues in
    one cycle; latencies `vadd.f32` / `vmul.f32` 1, `vfma.f32` 3, `vdiv.f32` / `vsqrt.f32` 14, `ldr` / `vldr` 2,
    `str` / `vstr` 1, and `bl` and `bne` **1**. So the model charges a call one cycle and its body nothing (the
    soft-float calls cost 94-160 cycles each on the pedal, `docs/OWL-PROFILING.md` §4), a taken branch one cycle (the
    M4 refills its pipeline, 1 to 3 cycles more), and memory no wait states (flash, SDRAM delay lines).
- Verdict: adopt, as now, for ranking changes and counting what the loop holds; never as a cycle count. The pedal
  gap (1.5-2.9x so far) is calls, branches and memory; which of them dominates is still unmeasured, and the DWT
  recipe below is how to measure it. Recorded command: `docs/OWL-PROFILING.md` §7.

**llvm-exegesis** (`s1_exegesis.sh`, `s1_exe_x86.s`, `s1_exegesis.txt`).
- Does: measures instruction latency / throughput on the machine it runs on, with hardware counters, to check a
  scheduling model.
- Targets: only the CPU it runs on: the x86-64 host here; never the Cortex-M4 (it runs no Linux).
- Image: yes, but every measuring mode fails: "benchmarking unavailable, LLVM was built without libpfm". The binary
  does not run on the dev host either (it needs glibc 2.32+ and GLIBCXX 3.4.26+; the host has glibc 2.26).
- Tried: `llvm-exegesis -mode=latency -opcode-name=VMULSSrr` (and VADDSS, VDIVSS, VSQRTSS): rc=1, the libpfm error;
  `--use-dummy-perf-counters` runs the snippet machinery with no counts. llvm-mca's znver4 model for the same four:
  latency 3, 3, 11, 15.
- Verdict: no. It cannot measure in the image, and the model that matters (cortex-m4) can only be checked on the
  pedal (the DWT counter below). A libpfm build of LLVM would only check the x86-64 model, which no decision rests on.

**`perf` on native patch builds, with llvm-symbolizer** (`s1_perf.sh`, `s1_symbolize.sh`, `s1_perf.txt`, `s1_symbolize.txt`).
- Does: `perf stat` counts hardware events; `perf record` / `report` / `annotate` sample where the time goes, per
  function and per instruction; llvm-symbolizer turns an address into function, file and line.
- Targets: the x86-64 host (and an arm64 host); not thumbv7em (no Linux on OWL), not wasm32.
- Image: llvm-symbolizer yes; `perf` no (B8). It is on the dev host (`/usr/bin/perf` 5.10, `perf_event_paranoid` 2:
  user-space events of your own processes, the `:u` events).
- Tried, on the host: the image-built dynamic host does not start there (`GLIBC_2.34` not found); the `-static` link
  runs. `perf stat -e cycles:u,instructions:u,...` on fm1, 3 x 20000 blocks of 64 frames: hvcc mode 328.8 M cycles,
  1189.6 M instructions (85.6 cycles and 310 instructions per frame), pdlang mode 760.7 M / 2953.7 M (198 and 769):
  pdlang mode runs 2.5x the instructions at about the same IPC (3.6 / 3.9). `perf record` + `report --sort sym`:
  `pdlang_process` 99.0% of the samples in both modes (the objects are inlined into it), the queue functions under
  0.4%. `perf annotate -s pdlang_process`: the hottest instructions of 3331 (`vmulss` 7.4%, `vsubss` 7.3%, an
  integer `lea -0x4b000000` 4.6%: the UNITBIT32 table index). llvm-symbolizer: the image's binary does not run on the
  host (glibc / libstdc++ too old); in the image it resolves perf's hottest address to `pdlang_process` and `??:0:0`
  (no debug information), while the C host built with `-g` resolves to `prof_host.c:<line>`.
- Verdict: adopt `perf` as a one-off recipe on the host (`docs/OWL-PROFILING.md` §7): cycles and instructions per
  frame are a steadier host number than wall time, and `annotate` points at the instructions. The image carries
  `perf` (`docs/TOOLCHAIN.md`), but docker's default seccomp profile refuses its events (`perf stat -e task-clock`:
  "No permission to enable task-clock event."): link `-static` in the image and run perf on the host. llvm-symbolizer: no, for
  now: perf already names the function, and a line needs pdlang to emit debug locations (section 2's `-g` item).

**llvm-xray** (`s1_xray.sh`, `s1_xray.txt`).
- Does: compiles NOP sleds at function entry and exit that a runtime patches into tracing calls; `llvm-xray account`
  / `graph` summarise the trace.
- Targets: x86-64 (and Linux Arm / AArch64 hosts); clang refuses `-fxray-instrument` for thumbv7em ("unsupported
  option ... for target 'thumbv7em-unknown-none-eabihf'"); not wasm32.
- Image: yes (`llvm-xray`, compiler-rt's XRay runtime).
- Tried: the `"function-instrument"="xray-always"` attribute added to all 26 functions of fm1 pdlang mode's `-O2` IR,
  `clang -fxray-instrument` (48 sleds), linked into prof_host: unpatched 52.7 ns/frame (the sleds cost nothing
  measurable); patched in `xray-basic` mode 224 ns/frame, a 396 KB trace for 2000 blocks; `llvm-xray account`:
  `pdlang_process` 6000 calls at a median of 11 µs, then `pdlang_init` and a few queue functions.
- Verdict: no. A patch is one function with every object inlined, so a function trace says only "pdlang_process
  took 11 µs", which `perf` and the bench say already; and it cannot run on OWL.

**`-time-passes`, `-time-trace`, pass instrumentation: where compile time goes** (`s1_timepasses.sh`, `s1_timepasses.txt`).
- Does: per-pass wall time (`-time-passes`), a Chrome trace of passes (`-time-trace`), the numbered pass list
  (`-print-pass-numbers`, the instrumentation `-opt-bisect-limit` uses).
- Targets: all three (compile-time tools).
- Image: yes, in opt and llc. pdlang has no `-ftime-report` / `-ftime-trace` flag and passes no LLVM options, so the
  mid-end is timed with opt running `PIPELINE_O2` on pdlang's `-O0` IR, and the code generator with llc on its `-O2`
  bitcode (both on IR that has been through the code generator's IR passes once, section 2).
- Tried, fm1 thumbv7em: pdlang's wall time (best of 3) for `-c -O2` is 561 ms in hvcc mode and 655 ms in pdlang mode.
  opt's mid-end: 0.21 s (DSE 21%, InstCombine 19%, GVN 11%, the inliner 8%, EarlyCSE 5%); llc: 0.34 s (machine
  scheduler 26%, post-RA scheduler 22%, instruction selection 21%, greedy register allocation 11%). That leaves about
  0.1 s for the front end, lowering and process start (by difference, not measured). `-O0` output is slower to make
  than `-O2` (725 vs 661 ms in pdlang mode): `-c -O0` runs the code generator on the larger unoptimised module. `opt -time-trace` writes a 41 KB trace with 20 pass names; `-print-pass-numbers`
  lists 7933 pass runs.
- Verdict: adopt as a one-off recipe (`docs/OWL-PROFILING.md` §7) for compile-time questions. Compile time is no goal
  today (under a second for the largest library patch here); a clang-style `-ftime-report` / `-ftime-trace` in pdlang
  (timing its own front end and lowering too) is a later item.

**Profile data: IR instrumentation, llvm-profdata, and PGO of the emitted patch code** (`s1_pgo.sh`, `s1_pgo.txt`).
- Does: `-fprofile-instr-generate` is clang's front-end flag; its IR-level counterpart is the `pgo-instr-gen` +
  `instrprof` passes, which add block counters. llvm-profdata merges and shows the counts; `pgo-instr-use` feeds them
  back to the optimiser (block layout, inlining, branch weights).
- Targets: collecting needs the profile runtime (file output): the x86-64 host, not OWL; the use step works for any
  target whose IR matches the profile.
- Image: yes (compiler-rt's profile runtime, llvm-profdata).
- Tried: fm1, both modes, x86-64: `opt -passes='pgo-instr-gen,instrprof,<PIPELINE_O2>'` on pdlang's `-O0` IR, llc,
  linked with prof_host and `clang -fprofile-instr-generate`; one run, `llvm-profdata merge` / `show`: 134 functions
  of the `-O0` IR (pdlang mode), `pdlang_process`'s entry counted 3,840,000 times (= the frames rendered). Then the same opt route with
  and without `pgo-instr-use`: pdlang mode 54.3 -> **48.1 ns/frame (-11%)**, `.text` 48782 -> 50998 B (+4.5%);
  hvcc mode 23.4 -> **21.1 (-10%)**, 33754 -> 34366 B (+1.8%); the last block's checksum is unchanged (a weak check,
  one block). The x86-64 profile on fm1's thumbv7em IR: 32 "function control flow change detected (hash mismatch)"
  warnings, so a profile is per target, and pdlang's thumbv7em IR has no host on which to collect one.
- Verdict: the counts, adopt as a one-off recipe ("which branches of this patch run, how often": 21 of the 120
  counters of fm1's `pdlang_process` are zero, section 4); PGO itself, later: a 10% gain measured on the host only,
  and OWL is the target that matters. Reopen if a thumbv7em profile can be collected (an emulator, or a counter dump
  from the pedal), measured on the pedal.

**On OWL: the Cortex-M4 DWT cycle counter** (no evidence: needs the pedal).
- Does: `DWT->CYCCNT` is a free-running 32-bit count of core cycles (168 MHz, so it wraps after 25 s).
- Targets: OWL only.
- Image: not a tool; the recipe is C in the OwlProgram wrapper.
- Recipe (not run): enable it once (`CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk; DWT->CYCCNT = 0; DWT->CTRL |=
  DWT_CTRL_CYCCNTENA_Msk;`), read `DWT->CYCCNT` before and after the wrapper's `pdlang_process(ctx, out, n)` call and
  keep the minimum and mean of `(after - before) / n` over a few seconds: cycles per sample, the same unit as the CPU
  % (1% = 35 cycles). One object's share: pdlang inlines every object into `pdlang_process`, so an object cannot be
  bracketed in the code; bracket it by difference instead: build the patch with the object, with it removed (or a
  `[*~ 0]` in its place), and with it duplicated N times, and read the counter for each (the per-object cost is the
  slope). The same counter bracketing a run of the llvm-mca loop's own instructions (one `pdlang_process` of a
  probe patch) sizes the llvm-mca gap above. Whether OwlProgram's CPU % already reads `DWT->CYCCNT` is not checked
  here (it is a cycle count, `docs/OWL-PROFILING.md` §1).
- Verdict: later, needs a pedal run. Recorded in `docs/OWL-PROFILING.md` §7.

### 2. Optimisation (reviewed)

Each entry: what it does; targets; in the image; what was tried, on what, with the result; verdict. pdlang has no flag that passes options to its
in-process pipeline, so every opt-based entry re-runs pdlang's own `-O2` pipeline text (`PIPELINE_O2` in
`crates/pdlang-codegen/src/midend.rs`) with `opt` on pdlang's `-O0` IR, with pdlang's target and CPU (`-mtriple`, `-mcpu`).

**opt pipelines, `-print-pipeline-passes`** (`s2_pipeline.sh`, `s2_pipeline.txt`, `default.O2.x86_64-unknown-linux-gnu.txt`).
- Does: prints the pass pipeline text a `-passes=default<On>` expands to; `opt -passes=<text>` runs any pipeline.
- Targets: all three; the `default<O2>` text is the same for x86-64, thumbv7em and wasm32 (`cmp`, measured).
- Image: yes.
- Tried: `default<O2>` vs pdlang's O2, split into passes and counted: the only differences are the ones
  `crates/pdlang-codegen/src/midend.rs` documents (no `slp-vectorizer`; every `simplifycfg` has `keep-loops` and `no-speculate-blocks`; 9
  `simplifycfg` instances). Then opt with pdlang's O2 text on pdlang's `-O0` IR, against pdlang's `-O2` IR: all 5
  modules differ (osc14 pdlang host / thumbv7em / wasm32, fm1 pdlang thumbv7em, hypersaw hvcc host: 931 to 14612 diff
  lines), because pdlang's printed IR has been through the code generator's IR passes (the finding above).
- Verdict: adopt, as now: the regeneration recipe for `crates/pdlang-codegen/src/midend.rs` (`crates/pdlang-codegen/testdata/midend/gen_pipelines.sh`).
  No new use.

**Optimisation remarks: `-pass-remarks`, `-pass-remarks-missed`, `-pass-remarks-analysis`, `-pass-remarks-output`**
(`s2_remarks.sh`, `s2_remarks.txt`). `-fsave-optimization-record` is clang's driver spelling of
`-pass-remarks-output`; pdlang has neither.
- Does: each pass reports what it did (Passed), did not do (Missed) and why (Analysis), to stderr or a YAML file.
- Targets: all three; on thumbv7em the loop vectoriser gives no remarks at all (fm1, hypersaw: Cortex-M4 has no
  vector registers, so it stops before it analyses a loop).
- Image: yes.
- Tried: opt with pdlang's O2 on 4 modules, `-pass-remarks-missed='loop-vectorize|inline'
  -pass-remarks-analysis=loop-vectorize -pass-remarks-output=<file>`. fm1 pdlang mode x86-64: 12122 records;
  `pdlang_process` has 47 loop-vectorize remarks, 38 of them `CantVectorizeLibcall` ("call instruction cannot be
  vectorized"), the rest single cases (no induction variable, unknown trip count, early exit, a value used outside
  the loop); `pdlang_init`'s clear loop is vectorised (width 16, interleave 4). Inlining: `pdlang_q_unlink` is not
  inlined into `pdlang_process`, `pdlang_q_run` and the `pdlang_q_p*` functions: "noinline function attribute".
  Every remark reads `<unknown>:0:0`: pdlang emits no debug locations, so a remark names the function and the
  reason but not the loop or the call (llvm-reduce below finds the call).
- Verdict: adopt as a one-off recipe (`s2_remarks.sh`) for "why was this not vectorised / inlined" questions, the
  use `docs/OWL-PROFILING.md`'s profiling rule names. pdlang's `-Rpass=`, `-Rpass-missed=` and `-Rpass-analysis=`
  (`docs/CLI.md`) print the remarks of the real pipeline. Later: clang's `-fsave-optimization-record`, and debug
  locations (`-g`) so a remark points at a patch object.

**llvm-remarkutil** (`s2_remarks.txt`, `s3_size.txt`).
- Does: counts, filters, converts and diffs remark files; `size-diff` compares per-function instruction counts and
  stack sizes between two builds' code-generation remarks.
- Targets: any (it reads remark files).
- Image: yes.
- Tried: `llvm-remarkutil count --group-by=function --pass-name=loop-vectorize` (fm1 pdlang x86-64:
  `pdlang_process` 47, `pdlang_q_unlink` 5, `pdlang_q_ins` 5, `pdlang_init` 1); `size-diff` fm1 hvcc -> pdlang mode
  on thumbv7em (section 3, stack sizes): +3275 instructions (+45%), +1240 stack bytes summed over functions.
- Verdict: adopt, with the remarks recipe; `size-diff` is the cheapest per-function hvcc-vs-pdlang-mode size view.

**opt-viewer** (`s2_remarks.txt`).
- Does: renders remark YAML as HTML pages over the source.
- Targets: any.
- Image: the scripts are there (`/opt/llvm/share/opt-viewer/`), but `opt-viewer.py` fails: `No module named
  'pygments'` (PyYAML is missing too).
- Tried: `python3 /opt/llvm/share/opt-viewer/opt-viewer.py --help`: rc=1.
- Verdict: later. It needs PyYAML and Pygments pinned in the image (B8), and it is of little use until pdlang emits
  debug locations (with none, every remark is at `<unknown>:0:0` and there is no source to show).

**`-opt-bisect-limit`, `-print-changed`, `-print-after-all`** (`s2_bisect.sh`, `s2_bisect.txt`).
- Does: `-opt-bisect-limit=N` runs only the first N bisectable passes (`-1` lists them); `-print-changed` prints the
  IR only after passes that changed it (`diff-quiet`: as a diff); `-print-after-all` prints after every pass;
  `-filter-print-funcs=F` limits the printing to function F.
- Targets: all three.
- Image: yes.
- Tried, on osc14 hvcc thumbv7em `-O0` IR with pdlang's O2: 273 bisectable pass runs (`-opt-bisect-limit=-1`);
  `pdlang_process` is 1073 lines at limit 0 and 966 from limit 50 on; `-print-changed=quiet
  -filter-print-funcs=pdlang_process` names the passes that changed it (SimplifyCFG 4 times, LoopSimplify 3,
  LICM / InstCombine / EarlyCSE 2 each, ...); `-print-changed=diff-quiet` for `sroa,instcombine` gives a 630-line diff
  (the render loop's alloca promoted). `-print-after-all` prints 134862 lines for a 1459-line module, still 120403
  with `-filter-print-funcs` (module passes print the whole module).
- Recipe (plus the step that names the pass):
  1. `opt -mtriple=<t> -mcpu=<cpu> -passes="$PIPE" -opt-bisect-limit=-1 -disable-output in.O0.ll 2> list.txt` (the
     pass numbers);
  2. bisect N with a timing loop (ns/sample per N), or with any
     check of the output;
  3. at the first bad N, `sed -n "${N}p" list.txt` names the pass, and `opt ... -opt-bisect-limit=<N-1>` / `<N>` with
     `-print-changed=diff-quiet -filter-print-funcs=<function>` shows what it changed.
  `-print-after-all` only with `-filter-print-funcs` and on a small module.
- Verdict: adopt as that one-off recipe (performance and miscompile hunts). The opt input is pdlang's `-O0` IR,
  which has been through the code generator's IR passes once (the finding above).

**llvm-reduce** (`s2_reduce.sh`, `interesting_libcall.sh`, `s2_reduce.txt`, `s2_reduce.reduced.ll`).
- Does: shrinks an IR module while a user script (the interestingness test, exit 0 = keep) stays true.
- Targets: all three (it runs whatever the test runs).
- Image: yes.
- Tried: fm1 pdlang mode x86-64 `-O0` IR (15437 lines, 131 functions), test "pdlang's O2 pipeline still gives a
  'call instruction cannot be vectorized' remark": `llvm-reduce --test=/bin/sh --test-arg=<test.sh>
  --output=reduced.ll in.ll`, rc=0 in 10 s, to 13 lines: a loop in `pdlang_q_run` that calls the noinline
  `pdlang_q_unlink`. So at least one of the 38 remarks is the run-time queue's scan loop, not a DSP loop; whether
  all 38 are queue loops is unknown (llvm-reduce keeps one witness).
- Verdict: adopt as a one-off recipe: the test script is a file run with `sh`, so it fits the loop's rules.

**bugpoint** (`tools.txt`).
- Does: the older LLVM test-case reducer (crashes, miscompiles via a reference run).
- Image: no (not in the 23.1.4 release tarball).
- Tried: not tried: not in the image.
- Verdict: no. llvm-reduce does the same job and is in the image.

**llvm-extract, llvm-link** (`s2_extract.sh`, `s2_extract.txt`).
- Does: llvm-extract copies chosen functions (with `--recursive`, their callees; with `--delete`, everything else)
  into a new module; llvm-link merges modules.
- Targets: all three.
- Image: yes.
- Tried, on fm1 pdlang thumbv7em `-O2` bitcode: `llvm-extract --func=pdlang_process` (21 declarations left), then
  `llc` for Cortex-M4: 17952 bytes of `.text` (17848 in pdlang's own object, `llvm-nm`); `pdlang_q_unlink` alone: 162
  bytes; `pdlang_q_run` cannot be extracted at `-O2` (inlined into `pdlang_process`); `--recursive`: 23 functions.
  `--delete --func=pdlang_process` plus `llvm-link` of the two parts verifies. `llvm-link` of two patches
  (osc14 + hypersaw) fails: "Linking globals named 'pdlang_init': symbol multiply defined!", as the fixed ABI
  names (`docs/STATE-ABI.md`) make any two patches collide in one link.
- Verdict: adopt as a one-off recipe: one function to `llc` / `llvm-mca` / `llvm-objdump` without the rest of the
  patch. The two-patch collision is a property of the ABI, not of the tool (one patch per link, as on OWL).

**LTO across the patch and its host** (`s2_lto_bolt.sh`, `s2_lto_bolt.txt`).
- Does: links LLVM bitcode, so the optimiser sees the host and the patch together (inlining across them).
- Targets: x86-64 tried; thumbv7em tried as `ld.lld -r` (a relocatable object); wasm32 not tried.
- Image: yes (clang `-flto`, ld.lld, llvm-lto / llvm-lto2).
- Tried, on `examples/host-c/main.c` + `tone.pd` (the user guide's host): x86-64, `clang -O2 -flto -c main.c` +
  `pdlang -c -emit-llvm tone.pd` linked with lld: output bit-identical to the plain link, `pdlang_process` inlined into
  `main`, `.text` 19241 -> 19005 bytes, 40000 blocks in 19 vs 18 ms (best of 3: noise). thumbv7em: `ld.lld -r` of the
  same pair: `.text` 16185 plain -> 16903 with LTO (+718 bytes, +4.4%).
- Verdict: no, for now. No speed gain measured on the host; larger on Arm; and OwlProgram links with
  `arm-none-eabi-gcc`, whose LTO reads GCC's own IR, not LLVM bitcode, so the OWL build cannot use it without moving
  its link to clang / lld. Not measured: a larger patch, and the pedal.

**llvm-bolt** (`s2_lto_bolt.sh`, `s2_lto_bolt.txt`).
- Does: rewrites a linked ELF binary's code layout from a profile (perf samples, or its own instrumentation).
- Targets: x86-64 (and AArch64) ELF only: not thumbv7em, not wasm32.
- Image: yes (`llvm-bolt`, `perf2bolt`); perf is not (B8), so only instrumentation mode.
- Tried: host-c linked with `-Wl,--emit-relocs`; `llvm-bolt -instrument`, one instrumented run (14 of 17 functions
  profiled), `llvm-bolt -data=prof.fdata -reorder-blocks=ext-tsp -reorder-functions=cdsort -split-functions`:
  output bit-identical, 19 vs 19 ms.
- Verdict: no. OWL is the target that matters and BOLT cannot run there; on the host it gained nothing measurable.

**Alive2** (`tools.txt`).
- Does: checks that one IR function refines another (an optimisation is sound), with an SMT solver.
- Targets: target-independent IR.
- Image: no (outside LLVM; `alive-tv` absent).
- Tried: not tried: not in the image.
- Verdict: no. pdlang runs only LLVM's own passes (`crates/pdlang-codegen/src/midend.rs`) and has no hand-written IR-to-IR transform for
  Alive2 to check; its kernels are lowerings checked against libpd and hvcc by the SNR oracle. Reopen if pdlang ever
  adds its own IR pass.

### 3. Static analysis (reviewed)

**IR verifier and lint, `opt -passes=verify,lint`** (`s3_verify.sh`, `s3_verify.txt`, `lint_mutant.ll`).
- Does: `verify` checks IR well-formedness; `lint` reports IR that is valid but likely undefined (null dereference,
  division by zero, misaligned or out-of-bounds access it can prove).
- Targets: all three.
- Image: yes.
- Tried: every module `emit.sh` wrote, 54 (3 patches x 2 modes x 3 targets x `-O0` / `-O2` `.ll` and `-O2` `.bc`):
  all rc=0, 0 lint lines. The check does report: on `lint_mutant.ll` (hand-written, 3 faults) lint names the null
  store and the division by zero; it does not flag the over-aligned load from an unknown pointer. The driver itself
  does not call the verifier (`verify()` appears only in unit tests).
- Verdict: adopt, as a gate leg: seconds for a corpus, no false positive on the reviewed output.
  It runs on the post-code-generator IR pdlang prints (the finding above), which is still IR the code generator accepts.
- Built: the gate tier `irlint` (`bash ci/gate.sh irlint`; `tests/tools/irlint.sh`, its self-test
  `tests/tools/test_irlint.sh` in `quick`; `ci/README.md`): every compliance suite patch in each mode its rows run, at
  `-O2` for the host, and the hvcc-golden patches in hvcc mode for wasm32 and thumbv7em too, 22,108 modules in about
  6 min at `--jobs 4`; it fails on a verifier error or an unlisted lint report. Its first run, on the suite as it was
  built, found no verifier error and 1168 modules with a lint report: 1162 hvcc-mode wasm32 / thumbv7em modules
  storing a pointer with `align 8` at an address 4-aligned on those targets (an atom `{ i32, float, ptr }` is 12
  bytes there, so the second atom's pointer is at offset 20; also 16- and 28-byte `memset`s and a store into the
  block pointer array, all `align 8`), and 6 `soundfiler` host modules with a static `alloca` outside the entry
  block. `align 8` is what LLVM's default data layout gives a pointer, and the target's layout is stamped on the
  module only after the lowering built it (`crates/pdlang-codegen/src/lib.rs`, the triple and data layout set just
  before `midend::run`): the likely cause, not yet confirmed by a fix.

**llvm-diff, against `tests/tools/irdiff_mode.sh`** (`s3_diff.sh`, `s3_diff.txt`).
- Does: compares two modules function by function, structurally; value names do not count.
- Targets: all three.
- Image: yes.
- Tried: (1) the same emit twice: byte-identical and llvm-diff rc=0 (pdlang's output is deterministic); (2) fm1
  pdlang thumbv7em with every value renamed (`opt -passes=instnamer`): 9693 text diff lines, which irdiff_mode.sh's
  byte compare counts as DIFF, llvm-diff rc=0; (3) hypersaw hvcc vs pdlang mode: llvm-diff names the 6 functions that
  differ and 14 functions on one side only; (4) one `fmul` turned into `fadd`: rc=1, the report starts at the
  block that holds it.
- Verdict: adopt for triage only: when irdiff_mode.sh reports a DIFF, llvm-diff says whether it is only renaming and
  where the first structural change is. Not in irdiff's place: C3 asks for unchanged hvcc-mode output, and the byte
  compare is the stricter check of that.

**FileCheck, lit** (`tools.txt`, `s3_diff.txt`).
- Does: FileCheck matches `CHECK:` patterns against a tool's output; lit runs such tests.
- Image: no (not in the release tarball; no Python `filecheck` either).
- Tried: not tried: not in the image.
- Verdict: no. pdlang's IR tests are Rust unit tests that build a module and check its text or structure (e.g.
  `crates/pdlang-codegen/src/midend.rs` tests); adding FileCheck would mean building it from LLVM source or pinning a Python port, for
  no check that the unit tests cannot make.

**llvm-size, llvm-nm `--size-sort`, llvm-objdump, llvm-readobj / llvm-readelf** (`s3_size.sh`, `s3_size.txt`).
- Does: section sizes; symbols sorted by size; disassembly; ELF headers, sections, stack-size sections.
- Targets: all three objects (wasm32 objects too, for llvm-size / llvm-objdump; not tried here); measured on thumbv7em.
- Image: yes.
- Tried, pdlang's thumbv7em `-O2` objects: llvm-size `.text` hvcc / pdlang mode: osc14 3906 / 21402, fm1 24647 /
  43911, hypersaw 5200 / 7560. `llvm-nm --size-sort --radix=d` fm1 pdlang: `pdlang_process` 17848, the 8196-byte
  `pd_costab` table, `pdlang_init` 5756, then the `pdlang_q_p*` functions (up to 1820). `llvm-readobj --sections`:
  `.text` 35430, `.rodata` 8196, `.ARM.exidx` 224. `llvm-objdump -d --disassemble-symbols=pdlang_process`: osc14
  hvcc, the function's first instructions.
- Verdict: adopt: llvm-size and llvm-objdump are in use (hvcc-mode `.text`, `docs/OWL-PROFILING.md`); llvm-nm `--size-sort`
  and llvm-readobj join them as one-off recipes ("which function grew").

**llvm-dwarfdump** (`s3_size.txt`).
- Does: prints DWARF debug information.
- Targets: all three.
- Image: yes.
- Tried: `llvm-dwarfdump --debug-info` on fm1 pdlang thumbv7em: 0 `DW_TAG` entries (`-g` has no effect, `docs/CLI.md`).
- Verdict: no, for now: nothing to read until pdlang emits debug information.

**Stack sizes: `llc -stack-size-section`, prologepilog remarks** (`s3_size.sh`, `s3_size.txt`).
- Does: `-stack-size-section` writes each function's frame size into a `.stack_sizes` section (read with
  `llvm-readelf --stack-sizes`); `-pass-remarks-analysis=prologepilog` gives the same numbers as remarks.
- Targets: ELF targets (thumbv7em, x86-64); tried on thumbv7em.
- Image: yes.
- Why llc: pdlang emits in-process through inkwell's `TargetMachine`, which has no stack-size-section option, so
  the recipe runs `llc -mtriple=thumbv7em-none-eabihf -mcpu=cortex-m4 -mattr=+vfp4d16sp -relocation-model=static
  -O2 -filetype=obj -stack-size-section` on pdlang's `-O2` bitcode. Its `.text` matches pdlang's own object exactly
  for 4 of 6 modules and is within 96 bytes for the other 2 (fm1 hvcc -8, fm1 pdlang +96, hypersaw pdlang +16): the
  bitcode has been through the code generator's IR passes once already.
- Tried: frame bytes of `pdlang_process` (hvcc / pdlang mode): osc14 84 / 56, fm1 544 / 1496, hypersaw 80 / 136;
  the largest other frames are `pdlang_init` (128 in fm1) and the queue functions (<= 88). `llvm-remarkutil
  size-diff` fm1 hvcc -> pdlang: `pdlang_process` +2295 instructions, +952 stack bytes. These are frame sizes, not
  the deepest call chain (pdlang_process calls only the queue functions; no call-graph sum was run). OWL's stack
  budget for a patch is unknown here.
- Verdict: adopted as a per-patch report, built: the report-only `stacks` tier (`stack_report.py`,
  `ci/README.md`) gives every gated OWL library patch's frames, `.text` and deepest static call chains in all three
  modes, on the M4 and the M7 (measured table: `docs/OWL-PROFILING.md` section 39); not a gate until the OWL stack
  budget is known.

**clang-tidy, scan-build (clang static analyzer)** (`s3_tidy.sh`, `s3_tidy.txt`).
- Does: clang-tidy runs lint checks (`bugprone-*`, the analyzer's `clang-analyzer-*`); scan-build runs the path-
  sensitive static analyzer over a build.
- Targets: the C sources, compiled for the host.
- Image: yes (`clang-tidy`, `scan-build`, `scan-view`).
- Tried: 10 of the 16 `harness/*.c` plus `examples/host-c/main.c`; the other 6 harness files include an
  hvcc-generated `Heavy_heavy.h` or the per-run `param_meta.h` and were not analysed. A first clang-tidy run (its counts are in `s3_tidy.sh`'s header; its output was not kept) was noise
  (94 unchecked-`printf`-return, 42 `atoi`/`atof`, 30 reserved-identifier warnings and "insecure fprintf" advice); with
  those checks off, clang-tidy gives 62 warnings: 23 `bugprone-*` (12 of them in libpd's `m_pd.h`; the rest style:
  `strcmp` without `== 0`, assignment in a condition, `int` size products far below overflow, one `p = realloc(p, ..)`)
  and 39 `clang-analyzer-*` (the same leaks as scan-build, plus "tainted" allocation sizes read from argv / stdin).
  scan-build gives 24 reports. Triage: 23 are leaks or unclosed files on the exit paths of short-lived harness
  processes (the OS frees them); 1, `pdlang_param_shim.c:195` "null pointer dereference" of `staged`, is a false
  positive (`staged` is NULL only when `nin == 0`, and then `ch >= nin` skips the access). No real defect found.
- Verdict: no gate. The C shims are test scaffolding that runs for seconds; a one-off run like this one (`s3_tidy.sh`)
  is enough when a shim changes a lot. The generated headers and the OwlProgram wrapper were not analysed (not in
  this tree).

### 4. Runtime analysis (reviewed)

**Sanitizers: ASan, MSan, TSan on native patch builds; UBSan on the C host and shims** (`s4_san.sh`, `s4_san.txt`).
- Does: ASan finds out-of-bounds and use-after-free accesses; MSan finds reads of uninitialised memory; TSan finds
  data races; UBSan finds C undefined behaviour (overflow, bad shifts, misaligned pointers).
- Targets: the x86-64 host (compiler-rt runtimes); not thumbv7em or wasm32.
- Image: yes, all four runtimes.
- How on pdlang's code: the sanitizer passes instrument only functions that carry `sanitize_address` /
  `sanitize_memory` / `sanitize_thread`, which clang's front end adds; pdlang does not, so the recipe adds the
  attribute to every defined function of pdlang's `-O2` IR (a `sed` into a new file) and compiles that with
  `clang -O1 -fsanitize=<s>`, then links prof_host built with the same sanitizer. UBSan's checks come from C
  semantics in clang's front end: they cannot be added to IR, so UBSan covers C code only.
- Tried:
  - ASan, 3 patches x 2 modes, 2000 blocks each: 6/6 clean (the patch objects call 6-10 `__asan_*` functions, so they
    are instrumented). Positive control: prof_host's state allocated 64 bytes short: `heap-buffer-overflow` reported
    in `pdlang_init`, rc=1. Cost 1.2-4x host time (fm1 pdlang mode 53.7 -> 88.7 ns/frame).
  - MSan, the same 6, with the state from `malloc` (uninitialised, as a host may give it): 6/6 clean, so no read of
    state that `pdlang_init` did not set reached a branch or the output. Cost up to 7.5x (osc14 pdlang mode).
  - TSan, fm1 pdlang mode: clean, as it must be: prof_host is single-threaded and the state ABI is one state per
    thread (`docs/STATE-ABI.md`).
  - UBSan + ASan on the user guide's host (`examples/host-c/main.c` + `tone.pd`, `-fno-sanitize-recover`): clean.
    The harness's C shims under `-fsanitize=address,undefined`: 10 of 16 compile; 5 need an hvcc-generated
    `Heavy_heavy.h` and the bench driver (then in the harness, now outside this repository,
    under `PDLANG_BENCH_SRC`) a `-DBENCH_ENGINE`. Running the shims sanitized needs the harness to pass
    the flags: not tried.
  - The Rust compiler: `rustc -Zsanitizer=address` on the pinned 1.99.1: "the option `Z` is only accepted on the
    nightly compiler".
- Verdict: ASan + MSan on patch IR, adopt as a check (`docs/OWL-PROFILING.md` §7) for changes that move the state layout,
  `pdlang_init` or the run-time queue's cells: seconds per patch, and the control shows it reports. A gate leg over
  the OWL library is proposed (backlog suggestion), not added. TSan: no (nothing to race). UBSan: no gate (the shims
  are test scaffolding, as section 3's clang-tidy verdict; a sanitized shim build is a harness change). Rust
  sanitizers: no, while the toolchain is stable (the compiler's `unsafe` blocks are few: JIT calls in tests and
  `crates/pdlang-codegen/src/lower/rt.rs`, not counted here), and the fuzz trial below found no panic or crash.
- The recipe as a report-only tier, `ci/run.sh sanitize` (`tests/tools/sanitize.sh`, its header the rules;
  `ci/README.md`): (a) the externals runtime's C tests, `make -C tests extlib` with `CC` a one-word wrapper of
  `clang -fsanitize=address,undefined -fno-sanitize=function -fsanitize-recover=address,undefined` (one word, since
  `externals/build.sh` runs `"$CC"`; `function` off, as Pd's class API calls each method through a cast of its
  pointer type, `t_newmethod`, which that check reports at every constructor call); (b) the rows of
  `tests/tools/sanitize-rows.txt`, each `<row>.out` made by `tests/rules.mk` twice, with `PDLANG` a wrapper that
  turns `-c -o X` into the `-O2` IR (`-S -emit-llvm`), adds `sanitize_address` to every attribute group (and a
  group of its own to a function with none) and compiles it with `clang -fsanitize=address -O1`, and `CC` a clang
  with `-fsanitize=address` for the host, the classes' C and the externals runtime (which the IR does not embed, so
  the wrapper builds `extrt.c` and joins it to the object with `ld -r`, as `-c` embeds it); the other build the
  same without the sanitizer, and the two renders compared with `cmp`. Both `CC` end with `-fno-fast-math`: a
  class built `-ffast-math` (as libpd.a's, `bob~`) is reassociated otherwise once instrumented, and the two renders
  of an externals row differed by up to 1.5e-8 on a peak of 1 before it. Every report goes to a file
  (`ASAN_OPTIONS=log_path=...:log_exe_name=1:halt_on_error=0:detect_leaks=0`), named by the program, so a report is
  a row's. What it cannot see: an overflow inside the ctx (one object's state into the next; the host allocates
  the ctx whole), and one from a block the runtime's `getbytes` / `malloc` gave into the next block of the ctx's
  heap (`extrt.c` `heap_alloc` carves one heap; only an access past the heap is reported). Measured: 12 C test
  programs and 379 rows (20 refused by the compiler, the 359 objects built each calling `__asan_report*`) clean,
  every instrumented render equal to the plain one, 218 s at `--jobs 8` on the 16-core host. A row costs about
  0.6 s for both builds, so the suite's native rows would take over an hour: the list is one row per row file and
  every native externals row.

**Source-based coverage: llvm-cov and llvm-profdata, on the compiler and on emitted patches** (`s4_cov.sh`, `s4_cov.txt`).
- Does: counters at every source region (Rust's `-C instrument-coverage`, clang's `-fcoverage-mapping`) plus a
  mapping from counter to source; llvm-cov reports per file / function / line.
- Targets: the compiler, on the host. Emitted patches: see below.
- Image: yes; `-C instrument-coverage` is a stable rustc option, and rustc's LLVM (23.1.1) writes profiles the
  image's llvm-profdata / llvm-cov 23.1.4 read.
- Tried: a release pdlang with `RUSTFLAGS="-C instrument-coverage"` in its own target dir (20 s cold), run on the 3
  patches x 2 modes x 3 targets (`-c -O2`, 18 compiles, 6 s), `llvm-profdata merge`, `llvm-cov report`: **32.6% of
  43574 lines, 36.3% of 3376 functions** (branch counts 0: none emitted). Per file, e.g.
  `lower/queue_init.rs` 57.8%, `lower/rt.rs` 23.4%, `lower/sigexpr.rs` 1.1%;
  `llvm-cov show` lists the never-run lines (`crates/pdlang-codegen/src/midend.rs`: the `-O0`, `-O1` and `-O3` arms). The unit tests were
  not run under coverage (not tried; the gate's `cargo test` would need the flag in its own target dir).
  Emitted patches: `llvm-cov report` on s1_pgo.sh's IR-instrumented fm1: "no coverage data found": pdlang emits no
  coverage mapping (it has no source locations, as section 2's remarks show). The IR block counts stand in:
  `llvm-profdata show --counts --function=pdlang_process`: 120 counters, 21 of them zero over 3 x 20000 blocks.
- Verdict: compiler coverage, adopt as a one-off check (`docs/OWL-PROFILING.md` §7): "does the change's own probe set run
  the code it adds" is answerable in a minute, per file and line. The unit tests' coverage is the report-only
  `unitcov` tier (`ci/README.md`): 93.3% of 135782 lines, 94.8% of functions over 4566 tests, about 4 min; given the
  suite's `coverage-code` lcov it lists the lines only the unit tests, only the suite or neither runs. llvm-cov on
  emitted patches: no (no mapping); the IR counts recipe (`s1_pgo.sh`) answers "which branches of a patch ran".

**Fuzzing: libFuzzer / cargo-fuzz on the parser; differential fuzzing against libpd** (`s4_fuzz.sh`, `s4_fuzz.py`, `s4_fuzz.txt`).
- Does: libFuzzer mutates inputs to grow code coverage and stops at a crash; cargo-fuzz wraps it for a Rust crate
  (a `fuzz/` target, libfuzzer-sys).
- Targets: the compiler on the host.
- Image: libFuzzer's runtime is in the tarball (`libclang_rt.fuzzer.a`, for C / C++); `cargo fuzz` is not installed,
  and cargo-fuzz builds its targets with nightly-only `-Z` sanitizer flags, which the pinned stable 1.99.1
  (`rust-toolchain.toml`) refuses (tried below); the image has no nightly.
- Tried: cargo-fuzz: "no such command: `fuzz`"; `-Z` refused on stable. Instead a time-boxed black-box mutation fuzz
  of the release CLI (`s4_fuzz.py`, fixed random seed 154): 21 hvcc test patches (control, signal, midi) as seeds,
  1-3 mutations each (delete / duplicate / swap lines, a cut file, edge numbers such as `nan`, `1e38`, `-2147483649`,
  `$0`, a dropped or random-byte token), `pdlang -c -O0` in pdlang mode, 300 s: **20816 cases, 5285 compiled, 15531
  refused with a diagnostic, 0 panics, 0 signals, 0 hangs** (10 s limit).
- Verdict: cargo-fuzz: no, for now: it needs a nightly toolchain, which the pinned build does not have (one
  pinned toolchain); the black-box fuzz found nothing in 20816 cases, so there is no
  evidence yet that coverage-guided fuzzing would pay. Reopen if a panic is found in the field, or if a nightly is
  pinned for another reason. The black-box script stays as a one-off (it is seconds to re-run with a new seed set).
- Differential fuzzing against libpd (design, not built): generate small random patches from a grammar of in-scope
  vanilla objects (`docs/VANILLA-SCOPE.md`) with random arguments and connections, keep those vanilla Pd 0.56-5
  loads, render each with libpd (`tests/tools/pdref.py`'s path) and with pdlang in libpd and pdlang mode, and score them
  with the existing SNR oracle (>= 90 dB, or pdlang mode's bars and its `docs/DESIGN-compat.md` rows). A
  finding is a patch libpd renders that pdlang refuses (a vanilla-compliance gap, reported, not failed) or renders below the bar
  (a parity bug, reduced with `llvm-reduce`-style deletion of boxes while the score stays low). It needs no new tool,
  only a generator; it is the natural next step once the vanilla in-scope set is mostly lowered. Later.

## Output

- Findings in this file, one section per tool group, with a short table of verdicts at the top.
- Adopted tools get a recorded command in `docs/OWL-PROFILING.md` section 7 (profiling and checks), and
  a backlog item for each change they need (image, gate, bench script).
- No compiler or gate behaviour changes as part of the review.
