# Architecture refactor: research (milestone M8, part 1)

Status: part 1 done (cycle 154). Sections 1 (precedents) and 2 (Rust practice) were done in cycle 153, section 3
(tools) in cycle 154. Each section below keeps its brief as one line and then gives the findings. Every number in
section 2 comes from `35ea9b65:harness/evidence/architecture/` (`README.md` there lists the commands), measured on project
master 6f845b86 (`measure_6f845b86.txt`; sections 1 and 2 cite it as "measure.txt", its name then); section 3 and
part 2's brief use today's re-run on e9e1e6d4
(`measure.txt`, which moved by a few files and lines: 183 files, 111,276 lines).

The refactor is for separation of concerns, modularity and maintainability, on sound architecture, with output
unchanged. It has three parts:
1. this research;
2. evaluation and ranking, in `docs/ARCHITECTURE.md`;
3. implementation.

It comes in with or after B111's block processing.

## Brief (operator, 2026-11-11)

### 1. Precedents in other compilers (done, cycle 153)

Brief: for clang / LLVM (from the AOSA chapter), Faust, Cmajor and the Rust compilers, how each is structured, which
ideas fit pdlang's size and which do not, and the pdlang stage each fitting idea maps to.

pdlang's stages today (`docs/DESIGN-modules.md`, `AGENTS.md` section 4): `crates/pdlang-front/src/pdlex.rs` (tokens) -> `crates/pdlang-front/src/pdtree.rs`
(canvas tree `PdFile`, abstraction loading, `to_patch`) -> `crates/pdlang-front/src/pdparse.rs` (`Patch`, `CompatMode`) -> `src/control/`
(`ControlPlan::build` in `src/control/plan.rs`: static / timed / queue schedules) -> `src/lower/` (graph walk and IR
emission; `src/lower/build.rs` is the entry) -> `src/midend.rs` (LLVM pass pipeline) -> `src/lib.rs` (target
machines, object emission); `src/driver/` is the public CLI, `src/main.rs` adds the internal `render-emit-*` and `dev`
commands.

#### 1.1 clang / LLVM

Source: Chris Lattner, "LLVM", *The Architecture of Open Source Applications* vol. 1
([aosabook.org/en/v1/llvm.html](https://aosabook.org/en/v1/llvm.html), fetched 2026-11-12). Its points, and pdlang
against each:

| AOSA point | What the chapter says | pdlang today |
|---|---|---|
| Three-phase design joined by one IR | front ends and back ends meet at one shared representation, so N front ends and M targets need N + M parts, not N * M (section 11.1.1) | **Follows it at the back**: one LLVM module per patch feeds three targets through one `TargetMachine` path (`src/lib.rs` `emit_object_for_triple_opt`). In front of LLVM there is no such seam: lowering takes the `Patch` itself. |
| IR is a complete representation, and the only interface to the optimiser | everything a front end needs to know is the IR; the chapter's counter-example is GCC's back end reaching back into the source tree for debug info (11.4.1) | **Not followed in front of LLVM.** `src/lower/build.rs` re-runs the front-end rewrites itself (the seven measured: `drop_cyclone_bitwise_messages`, `insert_cyclone_cmp_vars`, `expand_clip_controls`, `expand_lop_controls`, `insert_binop_vars`, `tabosc_scalar_inlets`, `desugar_gui`), and the same chain runs at two more sites in `src/lower/signal.rs` (`queue_diag`, `queue_census`): measure.txt section 8, each has 3 call sites. `ControlPlan::build` is called from inside the lowering (`src/lower/build.rs` lines 362 and 389), not passed to it. That is the GCC pattern the chapter names: the later stage reaches back to the earlier form. |
| A first-class textual form; tests load IR, run one pass, check it (`opt` + FileCheck, 11.6.2) | a regression test exercises one pass, independent of every earlier stage | **Only for LLVM IR**: `-S -emit-llvm` (`docs/CLI.md`) and `harness/irdiff_mode.sh` compare IR text. The pdlang stages have `#[derive(Debug)]` only (`PdFile`, `Patch`, `ControlPlan`, `QueuePlan`, `TimedPlan`) and a one-way `pdparse::dump` with one caller; none can be read back. So unit tests start from `.pd` text and run every stage before the one they test: 71 test files call `parse_patch(`, 35 `parse_patch_file(`, 21 `load_patch_file(` (measure.txt section 8), the style the chapter contrasts with `opt` + FileCheck. |
| A set of libraries, not one tool (11.4.2) | clients link only what they use | One crate (`Cargo.toml`): the library is already separate from the binary (`src/lib.rs`, `src/main.rs`), but every module is in one compilation unit. See 2.1. |
| Passes as independent units, run by a pass manager | each pass declares what it needs; the PassManager orders and caches | pdlang's own rewrites are plain `Patch -> Patch` functions (`src/control/desugar.rs`) called in a hand-written order at each site; there is no list of them and no single place that runs them. The LLVM side uses the new pass manager through one pipeline string per level (`src/midend.rs` `pipeline`, `run`). |
| Retargetable code generator from target descriptions (`.td`) (11.5) | targets described declaratively | **Not pdlang's concern**: LLVM supplies it; pdlang's three targets differ only in triple / CPU / features (`src/lib.rs` `ARM_TRIPLE`, `ARM_CPU`, `ARM_FEATURES`). |

The AOSA question, answered: pdlang follows the three-phase design, the library form (lib + bin) and the
pass-pipeline idea at and after LLVM IR. It lacks a single, testable interface at three seams: (1) **graph ->
lowering**: there is no "lowered graph" value; the rewrite chain runs at three call sites on the `Patch`; (2) **graph ->
control plan**: the plan is built inside lowering, so a control-plan test still goes through `src/lower/build.rs` or
calls `ControlPlan::build` on a `Patch` made from `.pd` text; (3) **every stage -> diagnostics**: errors are `String`s
that the driver parses back (`src/driver/diag.rs` `from_lowering` strips `control: `, finds `node N` and `is driven by`
in the text to set a code and a position).

Other clang points (Clang Internals Manual, [clang.llvm.org/docs/InternalsManual.html](https://clang.llvm.org/docs/InternalsManual.html),
fetched; Driver design, [clang.llvm.org/docs/DriverInternals.html](https://clang.llvm.org/docs/DriverInternals.html), fetched):
- **Layered libraries.** The manual is organised by library, each described "in order of their dependencies": Support,
  Basic, Driver, Frontend, Lex, Parse, AST, Sema, CodeGen. *Fits*, as module layers inside one crate first (a crate
  split later, 2.1): Basic -> a small shared module (source positions, `CompatMode`, diagnostics types; today
  `CompatMode` sits in `crates/pdlang-front/src/pdparse.rs`), Lex -> `crates/pdlang-front/src/pdlex.rs`, Parse/AST -> `crates/pdlang-front/src/pdtree.rs` + `crates/pdlang-front/src/pdparse.rs`,
  Sema -> the checks and rewrites now in `src/control/classes.rs`, `src/control/desugar.rs` and `src/lower/build.rs`'s
  front half, CodeGen -> `src/lower/`, Driver -> `src/driver/`. *Does not fit*: clang's size of split (dozens of
  libraries); pdlang's 111k lines (38 % tests) want a handful.
- **One diagnostics engine.** In clang each diagnostic has a unique ID, a severity, a source location and arguments, and
  a `DiagnosticConsumer` renders it (manual, "The Diagnostics Subsystem"). *Fits, and is the largest gap*: pdlang has a
  `Diagnostic` with a `code` and a position only in the driver (`src/driver/diag.rs`), filled by parsing message text;
  the library returns `String` (196 non-test `Result<_, String>` signatures, 2.3) and prints 5 warnings straight to
  stderr from `src/lower/` (measure.txt section 8). Mapped stage: a `Diag { id, severity, node / edge, args }` made where
  the error arises (`src/control/`, `src/lower/`), rendered by `src/driver/diag.rs`. Constraint: `AGENTS.md` says error
  texts are an interface, so the rendered text must stay byte-identical. *Does not fit*: clang's `.td`-generated
  diagnostic tables; a Rust enum is enough.
- **The driver / `-cc1` split.** The clang driver parses options once and then calls the language compiler (`cc1`)
  with a fully explicit argument list (DriverInternals, "Internals Introduction", "Driver Stages"). *pdlang already has
  the shape*: `src/main.rs` dispatches `render-emit-*` and `dev` (internal, every option explicit, used by the harness)
  before `driver::run` (the clang-like public CLI, `src/driver/opts.rs`). *Fits as it is*; the gap is that each half has its own copy of the load -> lower -> mid-end -> emit sequence
  (`src/main.rs` `render_emit_mul` and `src/driver/mod.rs` both call `pdtree::load_patch_file_mode`,
  `build_*_module_from_graph_opts` and the `emit_*_object_opt` functions), so one "compile this patch with these
  explicit settings" library function that both call would be the `-cc1` analogue.
- **The pass manager.** LLVM's new pass manager registers analyses, caches their results and invalidates them
  ([llvm.org/docs/NewPassManager.html](https://llvm.org/docs/NewPassManager.html), fetched, "Using Analyses"). *pdlang
  already uses it* for LLVM IR (`src/midend.rs`). For pdlang's own graph rewrites a pass manager with analysis caching
  does *not* fit (seven rewrites, milliseconds per patch); what fits is the cheap half: one ordered list of rewrites in
  one function, run once, whose output is the value lowering takes.

#### 1.2 Faust

Sources: [faustdoc.grame.fr/tutorials/signal-api/](https://faustdoc.grame.fr/tutorials/signal-api/) (compiler
structure, fetched), [faustdoc.grame.fr/manual/options/](https://faustdoc.grame.fr/manual/options/) (options, fetched),
[faustdoc.grame.fr/manual/debugging/](https://faustdoc.grame.fr/manual/debugging/) (FIR backend, fetched), the compiler
source tree [github.com/grame-cncm/faust/tree/master-dev/compiler](https://github.com/grame-cncm/faust/tree/master-dev/compiler)
and [compiler/generator/code_container.hh](https://github.com/grame-cncm/faust/blob/master-dev/compiler/generator/code_container.hh)
(read through the GitHub API and raw file, 2026-11-12).

- **Structure.** A semantic phase (block-diagram algebra evaluated to a flat circuit in normal form, symbolic
  propagation to a list of output signals, then normalisation, delay-line sharing and typing) and a code-generation
  phase (signals -> FIR, Faust's imperative representation -> one backend per language: C/C++, LLVM IR, wasm, ...).
  The box API and the signal API are public entry points into the middle of that chain (signal-api tutorial). The FIR
  has a textual backend (`-lang fir`) that prints the code and operation / memory statistics (debugging page).
- **Code containers.** `CodeContainer` holds one FIR block per method of the generated DSP: declarations, `init`,
  `clear`, static init, `compute` (with blocks before and after the DSP loop), user interface (fields
  `fDeclarationInstructions`, `fInitInstructions`, `fComputeBlockInstructions`, ... in `code_container.hh`). Each
  backend subclasses it once per loop strategy (`llvm/llvm_code_container.hh`: `LLVMScalarCodeContainer`,
  `LLVMVectorCodeContainer`, `LLVMOpenMPCodeContainer`, `LLVMWorkStealingCodeContainer`).
- **Options orthogonal to the backend.** `-lang` picks the backend; `-double` / `-single` the precision; `-vec` /
  `-vs <n>` / `-lv` the loop form and vector size; `-mcd <n>` the delay-line form; each is listed apart from `-lang`
  (options page). Precision, loop form and delay form are separate axes of the same FIR.
- **Fits pdlang:**
  - *A "what to emit" value between analysis and IR emission* (the code container). pdlang's ctx ABI has exactly
    these methods (`pdlang_ctx_size`, `pdlang_init`, `pdlang_process`, `pdlang_send_message`; `docs/STATE-ABI.md`
    "Entry points"), but their bodies are built by separate modules that each walk the graph (`src/lower/rt.rs`
    `StateAbi`, `src/lower/abi.rs` `emit_block_loop` / `emit_ctx_process`, `src/lower/queue_init.rs`). A plain struct
    of per-method parts (state cells, init statements, per-tick control, per-sample body) filled once and emitted once
    maps to `src/lower/rt.rs` + `src/lower/abi.rs`, and is where B111's block loop would choose scalar vs block form,
    as Faust's scalar / vector containers do.
  - *Orthogonal options.* `-fcompat` (mode), block size / vectorisation and target are already meant to be
    orthogonal (operator rule, B111). Faust keeps them apart by making the loop form a container choice, not a branch
    in every node's code. Mapped: mode chooses kernels (`src/lower/eval.rs`, `src/lower/kernels.rs`), loop form
    chooses the container (`src/lower/abi.rs`); neither should test the other.
  - *A textual dump of the middle IR with statistics* (`-lang fir`): a `Display` for the lowered graph and plan
    (see "Candidates for part 2") would give pdlang the same debugging and test hook.
- **Does not fit:** Faust's semantic phase (lambda-calculus evaluation, symbolic propagation, signal normal forms):
  a Pd patch is already a graph with explicit order, and pdlang's correctness bar is matching hvcc / libpd's order, not
  normalising it. FIR as a second IR with many language backends: pdlang has one backend (LLVM) by design (G3); its
  LLVM IR is the FIR's role.

#### 1.3 Cmajor

Sources: [cmajor.dev/docs/Tools/C++API](https://cmajor.dev/docs/Tools/C++API) (fetched), the compiler tree
[github.com/cmajor-lang/cmajor/tree/main/modules/compiler/src](https://github.com/cmajor-lang/cmajor/tree/main/modules/compiler/src)
and [include/cmajor/API/cmaj_Performer.h](https://github.com/cmajor-lang/cmajor/blob/main/include/cmajor/API/cmaj_Performer.h)
(read through the GitHub API and raw file, 2026-11-12).

- **Structure.** `modules/compiler/src/` has one directory per stage: `AST` (25 files, lexer and parser included),
  `passes` (11: name, type, function, endpoint, processor resolvers, constant folder, strength reduction, ...),
  `validation` (2: `cmaj_Validator.h`), `transformations` (35, one file per transformation:
  `cmaj_FunctionInliner.h`, `cmaj_MoveVariablesToState.h`, `cmaj_CreateSystemInitFunction.h`,
  `cmaj_OversamplingTransformation.h`, ...), `codegen` (`cmaj_ProgramPrinter.h`, `cmaj_DumpAST.h`, ...),
  `diagnostics` (`cmaj_ErrorList.h`), `backends` (`LLVM`, `WebAssembly`, `CPlusPlus`).
- **Engine / performer.** An `Engine` takes a parsed `Program`, build settings (sample rate, block size,
  optimisation level) and externals, then `load()`, `link()` and `createPerformer()`; every step adds to one
  `DiagnosticMessageList` (C++ API page). A `Performer` has `reset`, `setBlockSize`, `setInputFrames`, `setInputValue`,
  `addInputEvent`, `advance`, `copyOutputFrames`, `iterateOutputEvents` (`cmaj_Performer.h`), all on endpoint handles.
- **Against pdlang's ctx ABI** (`docs/STATE-ABI.md`): `pdlang_init(ctx, sr)` ~ build-time sample rate + `reset`;
  `pdlang_process(ctx, out, n)` ~ `setInputFrames` + `advance` + `copyOutputFrames` in one call;
  `pdlang_send_message(ctx, hash, delay_ms, atoms, n)` ~ `addInputEvent` with a timestamp; `pdlang_host_send` (an
  import) ~ `iterateOutputEvents`; `pdlang_param_info` ~ `getInputEndpoints`. pdlang's ABI is a C ABI with no handles
  (receiver hashes instead) and no allocation, which suits OWL firmware; Cmajor's is a C++/COM object API. Nothing in
  the comparison says pdlang's ABI should change (and part 3 forbids it); it says the *compiler side* could have
  Cmajor's shape: one settings value and one diagnostics list through every step.
- **Fits pdlang:** one file per transformation in a `transformations/` directory, run by one driver function (maps to
  `src/control/desugar.rs`, `src/control/expand.rs` and the rewrites `src/lower/build.rs` calls); a separate validator
  module (maps to `src/control/classes.rs` and the `check_*` functions `src/lower/build.rs` calls before lowering); a
  program printer for tests (as 1.1); one diagnostics list (as 1.1); one build-settings value (mode, max sample rate,
  seeds, opt level), which pdlang passes today as separate arguments (`build_module_from_graph_opts` and the ctx
  variants in `src/lower/build.rs`; 43 `#[allow(clippy::too_many_arguments)]`, 2.7).
- **Does not fit:** Cmajor's language front end (types, generics, namespaces, name resolution passes): a Pd patch has
  none of these. Its multi-backend codegen (C++, wasm, LLVM): pdlang emits wasm through LLVM.

#### 1.4 The Rust compilers

Sources: rustc dev guide overview ([rustc-dev-guide.rust-lang.org/overview.html](https://rustc-dev-guide.rust-lang.org/overview.html),
fetched); rust-analyzer architecture ([rust-analyzer.github.io/book/contributing/architecture.html](https://rust-analyzer.github.io/book/contributing/architecture.html),
fetched); A. Kladov, "Large Rust Workspaces" ([matklad.github.io/2021/08/22/large-rust-workspaces.html](https://matklad.github.io/2021/08/22/large-rust-workspaces.html),
fetched); Cranelift IR reference ([cranelift/docs/ir.md](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/docs/ir.md))
and testing guide ([cranelift/docs/testing.md](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/docs/testing.md)),
both read as raw files; `cranelift-entity` docs ([docs.rs/cranelift-entity](https://docs.rs/cranelift-entity/latest/cranelift_entity/),
fetched); salsa overview ([salsa-rs.github.io/salsa/overview.html](https://salsa-rs.github.io/salsa/overview.html), fetched).

- **Crate splits and dependency rules.** rust-analyzer (about 200k lines) is a flat `crates/` workspace with named
  *architecture invariants*: the parser does not know the tree type; the `syntax` crate "knows nothing about salsa or
  LSP"; only the `rust-analyzer` crate knows LSP and JSON; `hir` and `ide` are the *API boundaries*, and the `hir-*`
  crates behind them are explicitly not. Kladov recommends the flat layout for projects between 10k and 1M lines.
  Cranelift is split into `codegen`, `frontend`, `entity`, `reader` (the `.clif` parser), `filetests`, `isle`,
  `module`, `object`, `jit`, ... (GitHub listing of `cranelift/`). *Fits pdlang:* the invariants, written down, more
  than the crates themselves; measured, pdlang's front end (`crates/pdlang-front/src/pdlex.rs`, `crates/pdlang-front/src/pdtree.rs`, `crates/pdlang-front/src/pdparse.rs`,
  `crates/pdlang-front/src/expr/`) and `src/control/` already have no `inkwell` in non-test code (2.1), so "the front end and the control
  planner know nothing about LLVM" is an invariant pdlang already keeps and could check. *Does not fit yet:* 30 crates;
  see 2.1 for the build-time numbers.
- **ID / arena IRs.** rustc interns values in arenas and passes references (overview, "interned"); rust-analyzer's
  `hir-*` crates work with raw IDs into a database; Cranelift's `cranelift-entity` indexes arrays by "entity
  references which are integers wrapped in new-types" for type safety and smaller indices (`PrimaryMap`,
  `SecondaryMap`, `EntitySet`). *Fits pdlang directly*: `Patch` nodes and edges are `Vec`s indexed by `usize`
  (`crates/pdlang-front/src/pdparse.rs`), with 145 index-named `usize` parameters in non-test signatures and no newtype index (2.4).
  `NodeId(u32)` / `InletId` / `OutletId` and a `SecondaryMap`-style per-node table map to `crates/pdlang-front/src/pdparse.rs` and every
  `src/control/` and `src/lower/` signature that takes `node: usize`. *Does not fit:* interning and a global context
  type (`TyCtxt`): pdlang has one patch per run and no type system.
- **Pass structure.** rustc is "not organized as a series of passes" but as queries, and the overview says the query
  system was retrofitted and that lexing, parsing, name resolution and macro expansion still run all at once.
  Cranelift compiles functions independently, and its IR has an in-memory and a text form (`.clif`); its file tests
  run a `.clif` file through one stage (`test compile`, ...) as part of `cargo test` (testing.md). *Fits:*
  Cranelift's text-form-plus-file-tests is the Rust-world version of LLVM's `opt` + FileCheck (1.1), and the model for
  testing a pdlang stage from a printed form instead of from `.pd` text.
- **When salsa pays off.** salsa's stated goal is incremental recomputation when inputs change between runs of the same
  program (overview, "Goal of Salsa"); rustc uses queries "to make incremental compilation possible" (overview,
  "Queries"); rust-analyzer needs it because the client sends a small change and wants a fresh model. *Does not fit
  pdlang:* a run compiles one patch from scratch (no persistent state, no IDE, the driver's `-MD` is for the outer build
  system), and the whole compile of a patch is not where time goes. Revisit only if pdlang grows an editor / live-reload
  service.

### 2. Rust practice for a compiler of this kind (done, cycle 153)

Brief: workspace vs one crate, visibility, typed errors, newtype IDs, mode handling, test layout, clippy and rustfmt;
each point measured on today's tree. All counts: `python3 35ea9b65:harness/evidence/architecture/measure.py`, output
`35ea9b65:harness/evidence/architecture/measure_6f845b86.txt` (cycle 153's run; `measure.txt` is cycle 154's re-run on
e9e1e6d4, same sections), build times:
`sh 35ea9b65:harness/evidence/architecture/build_times.sh`, output `build_times.txt`. Counts are regexes over the source with
comments stripped; an estimate is labelled as one.

#### 2.1 One crate or a workspace; where `inkwell` is used

- **Measured** (measure.txt sections 1 and 2): one crate, 182 `.rs` files, 111,199 lines, 4.64 MB; 41,957 lines (38 %)
  are in test files. By top-level module: `lower` 80 files / 54,003 lines, `control` 84 / 41,552, `pdtree` 5,269,
  `driver` 2,890, `expr` 2,893, `pdparse` 1,727, `pdlex` 1,266, `main` 674, `lib` 396, `vanilla_classes` 323, `midend`
  206. `inkwell` is named in 75 of 182 files (208 `use` statements); in non-test code only in `src/lib.rs`,
  `src/main.rs`, `src/midend.rs`, `src/driver/mod.rs`, `src/driver/header.rs` and 12 `src/lower/` files. `crates/pdlang-front/src/pdlex.rs`,
  `crates/pdlang-front/src/pdtree.rs`, `crates/pdlang-front/src/pdparse.rs`, `crates/pdlang-front/src/expr/` and all non-test `src/control/` code have none; `src/control/` has it in
  4 test files only (they JIT a lowered module).
- **Build time** (build_times.txt, two runs, pinned container, wall clock incl. ~2 s container start): cold
  `cargo build --lib` 13-20 s (19 crates incl. inkwell / llvm-sys); after touching `crates/pdlang-front/src/pdlex.rs` 7-8 s, after touching
  `src/lower/eval.rs` 3-4 s, no-op 2 s; cold `cargo test --no-run` 22-23 s, after touching `crates/pdlang-front/src/pdlex.rs` 7-9 s.
  Limit: `touch` changes no content, so rustc's incremental cache reuses most work; a real edit costs more and was not
  measured.
- **Practice:** a crate is Rust's unit of compilation and parallelism, and "the most important property of a crate is
  which crates it doesn't (transitively) depend on"; a chain of crates buys little, a wide graph (a common vocabulary
  crate, independent features, a leaf that ties them) buys parallelism and incrementality (Kladov, "Fast Rust Builds",
  [matklad.github.io/2021/09/04/fast-rust-builds.html](https://matklad.github.io/2021/09/04/fast-rust-builds.html),
  fetched). A flat `crates/` layout for 10k-1M lines ("Large Rust Workspaces", above).
- **For pdlang:** build time is not the reason to split (seconds today). The reason would be boundaries: a
  `pdlang-frontend` crate (`pdlex`, `pdtree`, `pdparse`, `expr`) that cannot import `inkwell` makes 2.1's measured
  invariant a compile error instead of a convention. pdlang's graph would be a chain (front end -> control -> lowering
  -> driver), the shape Kladov says gains least, so a split is a boundary tool, not a speed tool. The `control` /
  `lower` boundary is not clean today (`src/lower/build.rs` and `src/lower/signal.rs` call 7 `crate::control::`
  rewrites; `src/control/` test files call lower), so module boundaries come before crate boundaries.

#### 2.2 Visibility

- **Measured** (section 3, non-test code, item keywords after the visibility): `pub` 656, `pub(crate)` 8,
  `pub(super)` 547, `pub(in ..)` 41, `pub(self)` 0; struct fields `pub` 287, `pub(super)` 334. By module: `control`
  405 `pub` / 289 `pub(super)`, `lower` 39 `pub` / 256 `pub(super)` / 41 `pub(in ..)`, `pdtree` 45 `pub`, `expr` 61
  `pub`. `src/lib.rs` declares every top-level module `pub mod`, so every `pub` item is part of the library's public
  API (the binary and the tests are its only users).
- **Practice:** the Reference defines `pub(crate)`, `pub(super)` and `pub(in path)` as visibility limited to a scope
  ([doc.rust-lang.org/reference/visibility-and-privacy.html](https://doc.rust-lang.org/reference/visibility-and-privacy.html),
  fetched); rustc's allowed-by-default `unreachable_pub` lint flags a `pub` item that no other crate can reach and
  suggests `pub(crate)` ([doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html](https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html),
  fetched, "unreachable-pub"). rust-analyzer marks which crates are API boundaries (1.4).
- **For pdlang:** `lower` already uses `pub(super)` as `docs/DESIGN-modules.md` prescribes; `control` keeps 405 plain
  `pub` items. Choosing the real API (what `src/main.rs`, `src/driver/` and `harness/` need) and making the rest
  `pub(crate)` is a mechanical, output-neutral step; `unreachable_pub` would then guard it, but only once the library
  no longer exports every module (`pub mod` in `src/lib.rs`).

#### 2.3 Errors and diagnostics

- **Measured** (section 4): 196 non-test fn signatures return `Result<_, String>` (`control` 122, `lower` 54, `driver`
  6, `lib` 6, `main` 4, `midend`, `pdparse`, `pdtree` 1 each) and 37 more in tests: 233 in all, against the brief's
  "about 250". Typed errors already exist at the edges: `ParseError` (`crates/pdlang-front/src/pdparse.rs`, 11 + 3 signatures), `LoadError`
  (`crates/pdlang-front/src/pdtree.rs`), `ExprError` (`src/expr.rs`; 32 signatures), `UsageError` (`src/driver/opts.rs`), `Vec<Diagnostic>`
  (`src/driver/`); a few use `()` or `&'static str` as the error (section 4 list). 19 non-test sites test an error's
  text (`e.contains(` / `.starts_with(`, section 8), e.g. `src/lower/build.rs` `e.contains(crate::control::HVCC_REJECTS)`;
  the driver parses lowering errors back into a code and a position (`src/driver/diag.rs` `from_lowering`).
- **Practice:** "Error types are meaningful and well-behaved (C-GOOD-ERR)": implement `std::error::Error`, `Display`,
  `Send + Sync`, and never use `()` as an error type (Rust API Guidelines,
  [rust-lang.github.io/api-guidelines/interoperability.html](https://rust-lang.github.io/api-guidelines/interoperability.html),
  fetched). clang: one ID per diagnostic plus arguments and a location (1.1). rust-analyzer's parser returns
  `(T, Vec<Error>)` rather than failing (architecture page, `crates/parser`). Cmajor passes one
  `DiagnosticMessageList` through every step (1.3).
- **For pdlang:** a `Diag` enum (or struct with an ID enum) carrying the node / edge it names, returned by `control` and
  `lower`, with `Display` producing today's exact text, would remove the 19 text tests and `from_lowering`'s parsing
  while keeping every message byte-identical (`AGENTS.md`: diagnostics are an interface). Warnings (`eprintln!` in
  `src/lower/build.rs`, `ControlPlan::warnings`) would join the same list.

#### 2.4 Newtype IDs

- **Measured** (section 4, an estimate by parameter name): non-test fn signatures have 145 `usize` parameters whose
  name says index (`node` 38, `inlet` 27, `outlet` 7, `src`, `dst`, `dst_inlet`, `dst_node`, `i`, `j`, `k`, ...), 102
  other `usize` parameters (`depth` 30 is the largest group) and 23 `&[usize]` / `Vec<usize>` / `(usize, usize)`
  parameters; `control` 55 / 56 / 2, `lower` 80 / 33 / 17. There is no newtype index struct
  (`struct X(usize)` / `(u32)`) in `src/`.
- **Practice:** "Newtypes provide static distinctions (C-NEWTYPE)" and "Arguments convey meaning through types
  (C-CUSTOM-TYPE)" ([rust-lang.github.io/api-guidelines/type-safety.html](https://rust-lang.github.io/api-guidelines/type-safety.html),
  fetched); Cranelift's `cranelift-entity` exists for exactly this (1.4).
- **For pdlang:** `NodeId`, `InletIdx`, `OutletIdx` (and a queue `CellId` in `src/control/queue.rs` /
  `src/lower/queue_init.rs`) are the newtypes the counts point at. It is a wide, mechanical change; it should follow
  the module-boundary steps, so that each move touches fewer signatures.

#### 2.5 Mode handling

- **Measured** (section 5, non-test code): 127 mode checks in 24 files: `.follows_pd()` 95, `CompatMode::` variants 13,
  `.deviates(` 6, `compat ==` / `!=` 7 (6 of them in `crates/pdlang-front/src/pdtree.rs`, on the parser's own `pdtree::Compat` axis), a
  `match` on a `compat` value 6. By module: `control` 70, `lower` 36, `pdtree` 10, `pdparse` 7. Top files:
  `src/control/build_queue.rs` 17, `src/lower/resolve.rs` 16, `src/control/plan.rs` 12, `crates/pdlang-front/src/pdtree.rs` 10,
  `src/control/params.rs` 8, `src/control/qsim.rs` 7. Tests hold another 608.
- **Already in place:** the pdlang-mode deviations are one table (`PDLANG_DEVIATIONS` in `crates/pdlang-front/src/pdparse.rs`, queried by
  `CompatMode::deviates`): that half is already table-driven.
- **Practice / precedent:** Faust keeps precision, loop form and delay form as separate options of one IR (1.2);
  C-CUSTOM-TYPE (2.4) argues for a named property over a bare boolean test.
- **For pdlang:** most of the 95 `follows_pd()` sites ask one of a few questions (Pd's tick vs sample clock, Pd's
  kernel vs hvcc's, Pd's message rules vs hvcc's). Naming those questions as methods of one `ModeRules` value (a table
  per mode, like `PDLANG_DEVIATIONS`), rather than a trait with per-mode impls, keeps today's single-enum simplicity
  and makes "which behaviour differs by mode" greppable by question. Which questions exist is part 2's measurement
  (classify the 95 sites); this section only counts them.

#### 2.6 Tests

- **Measured** (section 6): 123 test files (`tests.rs` or `*_tests.rs`), 97 of them cycle-named
  (`*_cycle<n>_tests.rs`: `lower` 56, `control` 41), against the brief's 88; 1,207 `#[test]` functions (1,067 in test
  files, 140 in inline `#[cfg(test)] mod` blocks of 12 files); no `tests/` directory. 71 test files call `parse_patch(` (section 8): unit tests start from `.pd` text.
- **Practice:** for an internal library, keep tests as unit tests in `src/` (one test binary, access to private API);
  each file in `tests/` is a separate binary linked against the library, and one consolidated integration crate cut
  Cargo's own test build time 3x (Kladov, "Delete Cargo Integration Tests",
  [matklad.github.io/2021/02/27/delete-cargo-integration-tests.html](https://matklad.github.io/2021/02/27/delete-cargo-integration-tests.html),
  fetched). rust-analyzer: "tests are data driven and do not test the API": one `check(input, expect)` per boundary
  and many cases that only call it (architecture page, "Testing").
- **For pdlang:** keep tests in `src/` (no `tests/` crate). Two moves fit: (a) names by feature, not cycle, which renames
  test paths (`control::queue_tests::...`) and so must be one step with its own count check (part 3's `cargo test`
  count); (b) data-driven checks at the stage seams of 1.1 once a stage has a printed form, so a test of the control
  plan reads a plan, not a whole lowering. `docs/DESIGN-modules.md`'s rule that test modules are declared in the root
  file is a constraint to carry over.

#### 2.7 Clippy and rustfmt

- **Measured** (section 7): no `clippy.toml`, no `rustfmt.toml` / `.rustfmt.toml`, no `[lints]` table in `Cargo.toml`;
  edition 2021, toolchain 1.99.1 (`rust-toolchain.toml`). CI (`ci/run.sh` quick tier): `cargo fmt --check` and
  `cargo clippy --all-targets -- -D warnings`, so the default lint groups at deny. No crate- or module-level lint
  attribute; item-level allows: `clippy::too_many_arguments` 43, `clippy::approx_constant` 17,
  `clippy::let_and_return` 9, `dead_code` 7, `clippy::neg_multiply` 6, `clippy::type_complexity` 6,
  `clippy::excessive_precision` 4, `clippy::manual_clamp` 2, `clippy::needless_range_loop` 1, `clippy::single_match` 1.
- **Practice:** Clippy's default groups are correctness, suspicious, style, complexity and perf; `pedantic`,
  `restriction`, `nursery` and `cargo` are allow by default, and `restriction` must not be enabled as a whole
  ([doc.rust-lang.org/clippy/](https://doc.rust-lang.org/clippy/), fetched). `too_many_lines` (threshold 100) and
  `too_many_arguments` (7) are configurable in `clippy.toml`
  ([doc.rust-lang.org/clippy/lint_configuration.html](https://doc.rust-lang.org/clippy/lint_configuration.html),
  fetched). Cargo's `[lints]` table sets rustc and clippy levels in the manifest
  ([doc.rust-lang.org/cargo/reference/manifest.html](https://doc.rust-lang.org/cargo/reference/manifest.html), fetched,
  "The [lints] section"). rustfmt reads `rustfmt.toml`; `cargo fmt` takes the style edition from `Cargo.toml`, plain
  `rustfmt` defaults to 2015, so the README recommends setting `style_edition` in `rustfmt.toml`
  ([github.com/rust-lang/rustfmt](https://github.com/rust-lang/rustfmt), fetched, "Style Editions").
- **For pdlang** (lints the brief's goals suggest, none enabled by this task): `rust.unreachable_pub` (2.2, after the
  API is chosen); `clippy::too_many_lines` and `clippy::cognitive_complexity` as report-only measurements first
  (section 3 runs them); the 43 `too_many_arguments` allows mark the settings-value candidate (1.3); a `[lints]`
  table in `Cargo.toml` so the set lives in one place; a `rustfmt.toml` with `style_edition` so `cargo fmt` and
  `rustfmt` agree.

#### Candidates for part 2

One line each, not ranked; part 2 scores them.
- One front-end pass list run once, whose output value lowering takes (1.1 AOSA "complete IR"; measure.txt section 8:
  each rewrite has 3 call sites).
- Build the control plan before lowering and pass it in (1.1 seam 2; `ControlPlan::build` at `src/lower/build.rs`
  lines 362, 389).
- A printable form (`Display`) of `Patch` after the passes and of `ControlPlan`, for stage-level tests (1.1 textual IR,
  1.2 `-lang fir`, 1.4 `.clif` file tests).
- Typed diagnostics with IDs and node / edge positions, rendered to today's exact text (1.1 clang diagnostics, 2.3:
  196 `Result<_, String>`, 19 text tests).
- One build-settings value instead of long argument lists (1.3 `BuildSettings`; 2.7: 43 `too_many_arguments` allows).
- A per-method "code container" for the ctx ABI's bodies, where the block loop chooses its form (1.2; B111).
- `ModeRules`: named per-mode questions in one table, in place of 95 `follows_pd()` tests (2.5).
- Newtype `NodeId` / `InletIdx` / `OutletIdx` / `CellId` (1.4 cranelift-entity, 2.4: 145 index-named `usize`).
- `pub(crate)` for everything outside the chosen library API, then `unreachable_pub` (2.2: 656 `pub`, 8 `pub(crate)`).
- Move `CompatMode` and shared types into a small base module (1.1 clang Basic; `CompatMode` is in `crates/pdlang-front/src/pdparse.rs`).
- Write the dependency invariants down (front end and control know nothing of LLVM) and check them; a crate split
  only after the module boundaries hold (1.4 rust-analyzer invariants, 2.1 measured `inkwell` sites).
- Test files named by feature, not cycle (2.6: 97 cycle-named files).
- A `[lints]` table and a `rustfmt.toml` with `style_edition` (2.7).
- Added in cycle 154, from section 3's tools and judge 153's findings (each checked with grep on e9e1e6d4):
  - Write the front-end rewrite chain once: it is spelled out 3 times, in `src/lower/build.rs` (the lowering entry)
    and in `src/lower/signal.rs` `queue_diag` and `queue_census` (all seven rewrites, `drop_cyclone_bitwise_messages`
    to `desugar_gui`, at each site; measure.txt section 8). B88's marker node indices ride on the chain's output
    (PLAN R34), so all three must stay identical; this is the first candidate above made concrete.
  - One "compile this patch with these settings" library function for the driver sequence, which is written twice:
    `src/main.rs` (`pdtree::load_patch_file_mode` at lines 187 and 309, `build_ctx_module_from_graph_opts` /
    `build_module_from_graph_opts` at 330-332, `emit_*_object_opt` at 349-353) and `src/driver/mod.rs` (lines 259,
    447, 579-588); the `-cc1` analogue of 1.1.
  - Remove dead `lower::build_module_from_text` (`src/lower/kernels.rs` line 106, re-exported by `src/lib.rs` line
    33): no caller in `src/`, `harness/`, `ci/`, `examples/` or `devx/`, only a comment in `src/lower/tests.rs`;
    `rustc`'s dead-code lint cannot see it because the library exports it.
  - Explicit imports in `control/` and `lower/` in place of the glob facade (40 non-test files `use super::*;`,
    `src/control.rs` 22 and `src/lower.rs` 4 `pub use x::*;`; 3.1): it makes each file's real dependencies visible,
    to readers and to cargo-modules, and is the first step of the `pub(crate)` candidate above.
  - Split the largest functions, in this order of complexity (3.2, 3.3): `build_queue_with`, `emit_block_loop` (with
    B111), `resolve_edge`, `QSim::send_inner`, `build_graph_module_inner` (2,351 lines), `ControlPlan::build_mode_core`,
    `DelayPlan::build_in`.
  - Tests before moving the low-coverage files (3.5): `crates/pdlang-front/src/pdlex.rs` 57.8 % of lines, `src/control/t4.rs` 69.3 %,
    `src/lower/signal.rs` 73.9 %, `crates/pdlang-front/src/pdtree.rs` 76.6 %, `src/control/bounds.rs` 80.2 %; and unit tests for
    `src/control/range.rs`'s interval arithmetic, where 42 of 89 viable mutants survive the tests (3.6).
- Not candidates: a query system / salsa (1.4), a second IR with several backends (1.2, 1.3), clang-sized library
  splits (1.1).

### 3. Tools to evaluate and improve the structure (done, cycle 154)

Brief: try each structure tool on pdlang in the build image (cargo-modules, rust-code-analysis-cli, clippy's
`cognitive_complexity` / `too_many_lines`, tokei; cargo-llvm-cov, cargo-mutants, cargo-machete / cargo-udeps), describe
pdlang's own irdiff as the behaviour check, take the refactor-relevant LLVM tools from `docs/RESEARCH-llvm-tools.md`,
local tools only (no Spec Studio, operator 2026-11-12), and record what each reports and whether to keep it. New
image tools go in pinned with B8's image change (with `linux-perf`, then a D105 verify run).

All runs are on project master e9e1e6d4's tree (`src/` tree 274db598; each output's first line names it). None of
the tools is in `pdlang-ci:c31` (`command -v`, cycle 154; the image has rustc / cargo 1.99.1, clippy, rustfmt, no
rustup, and LLVM 23.1.4's `llvm-cov` / `llvm-profdata` / `llvm-diff`). Each was installed pinned into
`$KIROCREW_SCRATCH/tools` inside the image, which has network (`35ea9b65:harness/evidence/architecture/s3_install.sh`; the
versions are the latest on crates.io on 2026-11-12). Each run is a script under `35ea9b65:harness/evidence/architecture/` (named `s3_` and the tool, e.g. `s3_rca.sh`)
with its output beside it (`s3_rca.txt`); `README.md` there lists them. Re-running a script on the same tree gives the same output (checked with `diff`: identical for tokei,
rust-code-analysis, cargo-modules, clippy and the unused-dependency check; cargo-llvm-cov
the same numbers, only the timing lines differ; cargo-mutants the same counts and missed list).

#### 3.1 cargo-modules 0.28.0: module tree, dependency graph, cycles

`s3_modules.sh`, `s3_modules.txt`; summary by `s3_modules_graph.py`.
- **Tree:** the library has 56 modules without `--cfg-test`, 193 with it (the difference is the 137 test modules).
  `src/control.rs` declares all 26 children private (`mod x;`) and re-exports 22 of them whole (`pub use x::*;`);
  `src/lower.rs` re-exports 4 the same way.
- **Graph, top-level modules** (item "uses" edges, non-test code): `control -> pdparse` 394, `lower -> pdparse` 138,
  `lower -> control` 84, `lower -> expr` 33, `pdtree -> pdlex` 22, `pdtree -> pdparse` 16, `control -> expr` 6.
  **No cycle between top-level modules**; nothing points back at `lower`, and `control` uses nothing of `lower`
  outside tests. The front end (`pdlex`, `pdtree`, `pdparse`, `expr`) uses only itself. This is the layering 2.1
  measured by `inkwell` imports, now confirmed by the graph.
- **Cycles inside a family:** two strongly connected components, `control` (26 modules) and `lower` (17); with the
  re-exporting parents removed still 23 and 15, and 358 module pairs use each other directly. The cause is the glob
  imports: 40 non-test files start with `use super::*;`, and cargo-modules draws a glob import as a "uses" edge to every
  item it brings in, so every child "uses" every sibling. The tool cannot tell which of these edges are real, and
  neither can a reader: inside `control/` and `lower/` every file can see every other file's items.
- **`--acyclic`** stops at the first item-level cycle it meets, `CompatMode` <-> `CompatMode::follows_pd` (a type and
  its own method): of no use as a module check on this crate.
- **`orphans --cfg-test`:** 15 files reported, all false positives: 14 are test modules declared with
  `#[path = "..."]` (the AGENTS.md rule for declaring a test module from an owned file), and `src/driver/mod.rs`
  belongs to the binary, not the library.
- **Verdict: keep, for part 2 and part 3.** For part 2 it draws the top-level layering and proves it acyclic. For part 3
  it is the check of a dependency invariant (1.4, 2.1: "the front end and the control planner know nothing of
  `lower` / LLVM"): `s3_modules_graph.py`'s top-level table must keep no edge from a lower layer to a higher one. Inside
  `control/` and `lower/` it says nothing until the glob imports are explicit; that change is itself a part-2
  candidate (below). Skip `--acyclic` and `orphans`.

#### 3.2 rust-code-analysis-cli 0.0.25: complexity and size per function

`s3_rca.sh`, `s3_rca.txt` (the tool's per-file JSON cut to tables by `s3_rca_summary.py`; the JSON is not kept).
- 3,867 functions in non-test files (2,693 in test files). In non-test files 111 have cognitive complexity > 25,
  127 cyclomatic > 25, 118 more than 100 source lines. Inline `#[cfg(test)]` functions in non-test files are counted
  with their file (the tool does not mark them: `pdtree_corpus` and `corpus_driver` are two), and a function's numbers
  include its closures.
- **Top by cognitive complexity** (cog / cyc / lines): `src/control/build_queue.rs` `build_queue_with` 443 / 310 /
  1122; `src/lower/abi.rs` `emit_block_loop` 394 / 191 / 1384 (16 parameters); `src/lower/resolve.rs` `resolve_edge`
  384 / 489 / 1707; `src/control/qsim.rs` `QSim::send_inner` 375 / 409 / 1001; `src/lower/build.rs`
  `build_graph_module_inner` 373 / 412 / 2351; `src/control/plan.rs` `ControlPlan::build_mode_core` 256 / 285 / 827;
  `src/lower/delay.rs` `DelayPlan::build_in` 195 / 165 / 518. Then a step down to 138 (`src/control/t4.rs`
  `timing_bound_count_why`) and about 100 (`QMachine::walk`, `Sim::send_inner`, `Sim::prim`, `QGen::stmts`,
  `build_ctl_rt`).
- **Per module** (functions, cognitive > 25, lines > 100): `control` 1,591 / 58 / 41, `lower` 1,421 / 31 / 54,
  `pdtree` 323 / 8 / 7, others at most 4. Files with most functions over 25: `src/control/desugar.rs` 11 (worst 69),
  `src/control/bounds.rs` 8, `crates/pdlang-front/src/pdtree.rs` 8, `src/control/sim.rs` 6, `src/lower/rt.rs` 5.
- **Verdict: keep, for part 2 (the hot-spot table) and part 3** (a split function's before / after numbers). It reads
  source only, takes seconds, and its JSON has per-function spans, so a step can show that it split
  `build_graph_module_inner` and not just moved it. Not a gate: 111 functions are over clippy's threshold today.

#### 3.3 clippy 0.1.99: `cognitive_complexity`, `too_many_lines`

`s3_clippy.sh`, `s3_clippy.txt` (`s3_clippy_summary.py`). Both lints passed on the command line, every other clippy
lint allowed (`-A clippy::all -W clippy::cognitive_complexity -W clippy::too_many_lines`), no `Cargo.toml` or
`clippy.toml` change; a fresh target dir.
- Non-test code (`--lib --bins`): 21 functions over cognitive complexity 25, 96 over 100 lines. With tests
  (`--all-targets`): 25 and 104.
- The same functions top the list as in 3.2, with smaller cognitive values (clippy's own scoring, which does not add
  nesting the way rust-code-analysis does): `emit_block_loop` 126, `build_queue_with` 122, `build_graph_module_inner`
  111, `resolve_edge` 95, `QSim::send_inner` 71, `ControlPlan::build_mode_core` 69. Longest: `build_graph_module_inner`
  2,013 lines, `resolve_edge` 1,259, `emit_block_loop` 1,212, `QGen::stmts` 1,166, `build_queue_with` 990,
  `eval_node` 982.
- **Verdict: keep for part 3, report-only**: it is already in the image and runs in the same build as the quick gate's
  clippy. As a gate (a `[lints]` table, 2.7) only once part 3 has brought the counts down, with today's 21 / 96 as the
  starting point; `cognitive_complexity` is a nursery lint, so its scores may change with a toolchain update.

#### 3.4 tokei 15.0.0: size per module

`s3_tokei.sh`, `s3_tokei.txt`.
- `src/`: 183 Rust files, 101,915 lines of which 93,250 code, 4,844 comments, 3,821 blank, plus 8,918 lines of
  doc comments (tokei counts `///` and `//!` as embedded Markdown). Per module (code lines): `lower` 44,973, `control`
  34,116, `pdtree` (`crates/pdlang-front/src/pdtree.rs` + `crates/pdlang-front/src/pdtree/`) 4,697, `driver` 2,558, `expr` 1,630, `pdparse` 1,211, `pdlex` 1,098.
  Largest by code: `src/lower/tests.rs` 6,442, `crates/pdlang-front/src/pdtree.rs` 4,447, `src/lower/queue_init.rs` 2,756,
  `src/lower/build.rs` 2,222, `src/lower/queue_gen.rs` 2,216.
- **Verdict: one-off.** `measure.py` (section 2) already gives files, lines and bytes per module and lists files over
  45 KiB; tokei adds only the code / comment split. Not worth an image change.

#### 3.5 cargo-llvm-cov 0.9.1: coverage of the code a step moves

`s3_llvmcov.sh`, `s3_llvmcov.txt` (`s3_llvmcov_summary.py`). `cargo llvm-cov --lib` with the image's LLVM 23.1.4
`llvm-cov` / `llvm-profdata` (`LLVM_COV`, `LLVM_PROFDATA`; rustc 1.99.1 is built on LLVM 23.1, and the stable
toolchain's profiler runtime works); test files left out of the report.
- Cost: 40 s for the instrumented build and the 1,141 lib tests (5 ignored). Binary tests (`src/main.rs`,
  `src/driver/`) are not in this run.
- Non-test library code: lines 89.9 % (40,987 / 45,579), regions 89.7 %, functions 91.6 %. Per module: `control`
  91.0 %, `lower` 92.3 %, `pdparse` 95.3 %, `expr` 88.5 %, `pdtree` 76.6 %, `pdlex` 57.8 % (lines).
- The candidate module, `src/control/`: by uncovered lines `qsim.rs` 256 (84.3 %), `t4.rs` 199 (69.3 %), `bounds.rs`
  160 (80.2 %), `sim.rs` 130 (89.6 %); the rest is above 87 %. `src/lower/signal.rs`, which holds two of the three
  copies of the rewrite chain, is at 73.9 % (regions 65.3 %).
- **Verdict: keep, for part 3**: before a step moves a file, its line coverage says how much of it the unit tests run
  at all; under ~80 % (`t4.rs`, `bounds.rs`, `signal.rs`, `pdlex.rs`, `pdtree.rs`) the step leans on the full gate and
  irdiff more than on `cargo test`. Cheap (under a minute). It needs no image change beyond the binary, since the LLVM
  tools are already there.

#### 3.6 cargo-mutants 27.1.0: test strength before a move

`s3_mutants.sh`, `s3_mutants.txt`, on `src/control/range.rs` (371 lines: Rule I's interval analysis `Iv`, which bounds
the run-time queue under the declared parameter ranges). cargo-mutants builds each mutant in its own temporary copy
of the tree under `$KIROCREW_SCRATCH` (`--jobs 3`) and runs `cargo test` on it.
- 94 mutants in 13 min (769 s): **47 caught, 42 missed**, 5 unviable (do not compile), 0 timeouts; a second run gave
  the same counts and the same missed list. Mutation score 47 / 89 viable = 53 %, against 91.0 % line coverage of the
  same file (3.5): the tests run most lines without checking what they compute.
- The missed mutants sit in three places: `Iv::bin` (34: the comparison arm, the empty-interval guards, the NaN
  flags of `+` / `-` (infinity minus infinity) and of `/`, the `Sub` and `Max | Min` arms can each be deleted or
  inverted with every test still passing), `range_wild_cells` (2: returning an empty set passes), `range_walk` (3: the `Sched` arm and a `t0` guard),
  plus `Iv::k`'s NaN field, `Iv::empty` and an `||` in `Iv::join`. A wrong interval here can under-size a queue bound,
  and today only the full gate's corpora would show it.
- **Verdict: one-off, before a step on a small file whose tests are doubted.** It measures what coverage cannot (the
  range.rs gap above), but at about 25 s of build and test per mutant (3 at a time) it is too slow for a large file
  (`src/lower/build.rs` would be thousands of mutants) or for every step; `--shard k/n` cuts a run to a fixed
  fraction.

#### 3.7 cargo-machete 0.9.2 / cargo-udeps 0.1.61: unused dependencies

`s3_unused_deps.sh`, `s3_unused_deps.txt`. pdlang has one dependency (`inkwell`, pinned) and 19 packages in
`Cargo.lock`. machete (source scan): none unused. udeps needed two workarounds: its build needs OpenSSL and the image
has no `libssl-dev`, so it was built with `--features vendored-openssl`; it needs nightly-only cargo flags and the
image has no nightly, so it ran with `RUSTC_BOOTSTRAP=1`. It reports "All deps seem to have been used".
- **Verdict: no.** With one dependency there is nothing to find; revisit only if a crate split (2.1) adds manifests.

#### 3.8 pdlang's irdiff and LLVM's tools: the behaviour check

- **`harness/irdiff_mode.sh`** (described, not run): for one compatibility mode, it emits every selected row (the
  corpora, form probes, committed evidence probes, FascinationMachine I-V; `--all` for every row) with a master and a
  branch `pdlang`, in six kinds (driver `-S -emit-llvm`, `render-emit-mul` with and without noise seeds,
  `render-emit-ctx` with and without seeds, driver thumbv7em), and calls a comparison equal only when the IR text, the
  exit code and stderr are all the same. It prints one `DIFF` line per differing comparison, a summary line and, per
  differing row, a tag saying whether the row's own file or an abstraction holds a selected object. Part 3's rule
  ("release irdiff identical on every default row in all three modes") is this script run three times; with release
  builds a default run takes ~12 min per mode (`AGENTS.md` section 5).
- **llvm-diff** (`docs/RESEARCH-llvm-tools.md` 3, cycle 153: adopt for triage): when irdiff reports a DIFF, llvm-diff
  says whether it is only value renaming and where the first structural change is. irdiff's byte compare stays the
  gate, because C3 asks for unchanged output.
- **FileCheck / lit** (same file: no): not in the image, and pdlang's Rust unit tests already check IR text. For part
  3, stage-level tests come from a printed form of pdlang's own stages (1.1, 1.4), not from FileCheck.
- **Verdict: keep irdiff as the behaviour gate of every step, llvm-diff to read its DIFFs.**

#### 3.9 Verdicts

| Tool | Version | Reported on pdlang (e9e1e6d4) | Verdict |
|---|---|---|---|
| cargo-modules | 0.28.0 | 56 modules; top-level graph acyclic (`control -> pdparse` 394 ... `lower -> control` 84); `control` / `lower` one cycle each, made by 40 `use super::*` | keep: part 2 layering, part 3 invariant check |
| rust-code-analysis-cli | 0.0.25 | 111 non-test functions over cognitive 25; top `build_queue_with` 443, `emit_block_loop` 394, `resolve_edge` 384 | keep: part 2 hot spots, part 3 before / after |
| clippy lints | 0.1.99 (image) | 21 over cognitive 25, 96 over 100 lines (non-test) | keep, report-only; a gate after part 3 |
| tokei | 15.0.0 | 93,250 code lines; `lower` 44,973, `control` 34,116 | one-off (`measure.py` covers it) |
| cargo-llvm-cov | 0.9.1 | lib lines 89.9 %; `src/control/` 91.0 %; `pdlex` 57.8 %, `t4.rs` 69.3 % | keep: part 3, before a move |
| cargo-mutants | 27.1.0 | `src/control/range.rs`: 47 caught, 42 missed, 5 unviable (53 % of viable; 91 % line coverage) | one-off, small files only |
| cargo-machete / cargo-udeps | 0.9.2 / 0.1.61 | no unused dependency (1 dependency) | no |
| irdiff_mode.sh | (pdlang) | the behaviour check (described) | keep: the gate of every step |
| llvm-diff | LLVM 23.1.4 (image) | cycle 153 | keep: DIFF triage |
| FileCheck / lit | - | not in the image | no |

## Part 2: what `docs/ARCHITECTURE.md` must hold

Done in `docs/ARCHITECTURE.md` (cycle 155), re-measured on 044c6bf6 (`35ea9b65:harness/evidence/architecture/part2/`).

- **The current architecture, measured:**
  - module map and layering, and dependency cycles;
  - file sizes (measure.txt on e9e1e6d4: 26 files over 45 KiB, `src/lower/tests.rs` 288 KiB, `crates/pdlang-front/src/pdtree.rs`
    221 KiB, 111,276 lines in 183 files of one crate, 38 % of them in test files);
  - complexity hot spots and mode branching per file (section 3.2 / 3.3 tables; 127 mode checks in 24 files);
  - duplicated logic (for example `kernels.rs` `pd_acoustic_f32` / `queue_gen.rs` `pd_acoustic`, the rewrite chain
    written 3 times, the driver sequence twice);
  - errors and tests: 234 `Result<_, String>` signatures (196 outside tests), 124 test files of which 98 are
    cycle-named;
  - legacy names (`lower`).
  - `harness/` and `ci/` are evaluated after `src/`.
- **The target architecture.**
- **A ranked list of opportunities.** Score each by:
  - value: maintainability, and whether it unblocks B111 / B112 / D5;
  - risk: behaviour change, conflicts with parallel work;
  - cost, in cycles.

  Give each its check and a verdict: do, later or no.

## Part 3: rules for every implementation step

- **Behaviour-preserving:**
  - release `irdiff` identical on every default row in all three modes;
  - full gate PASS, with no baseline retaken;
  - bench ns/sample within spread;
  - thumbv7em `.text` identical, or each change explained;
  - `cargo test` count unchanged;
  - CLI and ABI unchanged (`docs/CLI.md`, `docs/STATE-ABI.md`).
- **Git history:** moves keep it (`git mv`, a move and an edit in separate commits).
- **Ownership:** one step per worker, disjoint files. No other worker gets the files a step moves in that cycle.
  Steps on the block-loop code (`src/lower/abi.rs` `emit_block_loop`, `queue_init.rs`) go with B111's remaining steps,
  never on the same files in parallel.
- **Docs:** `AGENTS.md` and `docs/ARCHITECTURE.md` keep describing the code as it is.
