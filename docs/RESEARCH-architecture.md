# Architecture refactor: research (milestone M8, part 1)

Status: sections 1 (precedents) and 2 (Rust practice) are done (cycle 153); section 3 (tools) is still to research.
Each finished section below keeps its brief as one line and then gives the findings. Every number in section 2 comes
from `harness/evidence/architecture/` (`README.md` there lists the commands), measured on project master 6f845b86.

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

pdlang's stages today (`docs/DESIGN-modules.md`, `AGENTS.md` section 4): `src/pdlex.rs` (tokens) -> `src/pdtree.rs`
(canvas tree `PdFile`, abstraction loading, `to_patch`) -> `src/pdparse.rs` (`Patch`, `CompatMode`) -> `src/control/`
(`ControlPlan::build` in `src/control/plan.rs`: static / timed / queue schedules) -> `src/slice0/` (graph walk and IR
emission; `src/slice0/build.rs` is the entry) -> `src/midend.rs` (LLVM pass pipeline) -> `src/lib.rs` (target
machines, object emission); `src/driver/` is the public CLI, `src/main.rs` adds the internal `render-emit-*` and `dev`
commands.

#### 1.1 clang / LLVM

Source: Chris Lattner, "LLVM", *The Architecture of Open Source Applications* vol. 1
([aosabook.org/en/v1/llvm.html](https://aosabook.org/en/v1/llvm.html), fetched 2026-11-12). Its points, and pdlang
against each:

| AOSA point | What the chapter says | pdlang today |
|---|---|---|
| Three-phase design joined by one IR | front ends and back ends meet at one shared representation, so N front ends and M targets need N + M parts, not N * M (section 11.1.1) | **Follows it at the back**: one LLVM module per patch feeds three targets through one `TargetMachine` path (`src/lib.rs` `emit_object_for_triple_opt`). In front of LLVM there is no such seam: lowering takes the `Patch` itself. |
| IR is a complete representation, and the only interface to the optimiser | everything a front end needs to know is the IR; the chapter's counter-example is GCC's back end reaching back into the source tree for debug info (11.4.1) | **Not followed in front of LLVM.** `src/slice0/build.rs` re-runs the front-end rewrites itself (the seven measured: `drop_cyclone_bitwise_messages`, `insert_cyclone_cmp_vars`, `expand_clip_controls`, `expand_lop_controls`, `insert_binop_vars`, `tabosc_scalar_inlets`, `desugar_gui`), and the same chain runs at two more sites in `src/slice0/signal.rs` (`queue_diag`, `queue_census`): measure.txt section 8, each has 3 call sites. `ControlPlan::build` is called from inside the lowering (`src/slice0/build.rs` lines 362 and 389), not passed to it. That is the GCC pattern the chapter names: the later stage reaches back to the earlier form. |
| A first-class textual form; tests load IR, run one pass, check it (`opt` + FileCheck, 11.6.2) | a regression test exercises one pass, independent of every earlier stage | **Only for LLVM IR**: `-S -emit-llvm` (`docs/CLI.md`) and `harness/irdiff_mode.sh` compare IR text. The pdlang stages have `#[derive(Debug)]` only (`PdFile`, `Patch`, `ControlPlan`, `QueuePlan`, `TimedPlan`) and a one-way `pdparse::dump` with one caller; none can be read back. So unit tests start from `.pd` text and run every stage before the one they test: 71 test files call `parse_patch(`, 35 `parse_patch_file(`, 21 `load_patch_file(` (measure.txt section 8), the style the chapter contrasts with `opt` + FileCheck. |
| A set of libraries, not one tool (11.4.2) | clients link only what they use | One crate (`Cargo.toml`): the library is already separate from the binary (`src/lib.rs`, `src/main.rs`), but every module is in one compilation unit. See 2.1. |
| Passes as independent units, run by a pass manager | each pass declares what it needs; the PassManager orders and caches | pdlang's own rewrites are plain `Patch -> Patch` functions (`src/control/desugar.rs`) called in a hand-written order at each site; there is no list of them and no single place that runs them. The LLVM side uses the new pass manager through one pipeline string per level (`src/midend.rs` `pipeline`, `run`). |
| Retargetable code generator from target descriptions (`.td`) (11.5) | targets described declaratively | **Not pdlang's concern**: LLVM supplies it; pdlang's three targets differ only in triple / CPU / features (`src/lib.rs` `ARM_TRIPLE`, `ARM_CPU`, `ARM_FEATURES`). |

The AOSA question, answered: pdlang follows the three-phase design, the library form (lib + bin) and the
pass-pipeline idea at and after LLVM IR. It lacks a single, testable interface at three seams: (1) **graph ->
lowering**: there is no "lowered graph" value; the rewrite chain runs at three call sites on the `Patch`; (2) **graph ->
control plan**: the plan is built inside lowering, so a control-plan test still goes through `src/slice0/build.rs` or
calls `ControlPlan::build` on a `Patch` made from `.pd` text; (3) **every stage -> diagnostics**: errors are `String`s
that the driver parses back (`src/driver/diag.rs` `from_lowering` strips `control: `, finds `node N` and `is driven by`
in the text to set a code and a position).

Other clang points (Clang Internals Manual, [clang.llvm.org/docs/InternalsManual.html](https://clang.llvm.org/docs/InternalsManual.html),
fetched; Driver design, [clang.llvm.org/docs/DriverInternals.html](https://clang.llvm.org/docs/DriverInternals.html), fetched):
- **Layered libraries.** The manual is organised by library, each described "in order of their dependencies": Support,
  Basic, Driver, Frontend, Lex, Parse, AST, Sema, CodeGen. *Fits*, as module layers inside one crate first (a crate
  split later, 2.1): Basic -> a small shared module (source positions, `CompatMode`, diagnostics types; today
  `CompatMode` sits in `src/pdparse.rs`), Lex -> `src/pdlex.rs`, Parse/AST -> `src/pdtree.rs` + `src/pdparse.rs`,
  Sema -> the checks and rewrites now in `src/control/classes.rs`, `src/control/desugar.rs` and `src/slice0/build.rs`'s
  front half, CodeGen -> `src/slice0/`, Driver -> `src/driver/`. *Does not fit*: clang's size of split (dozens of
  libraries); pdlang's 111k lines (38 % tests) want a handful.
- **One diagnostics engine.** In clang each diagnostic has a unique ID, a severity, a source location and arguments, and
  a `DiagnosticConsumer` renders it (manual, "The Diagnostics Subsystem"). *Fits, and is the largest gap*: pdlang has a
  `Diagnostic` with a `code` and a position only in the driver (`src/driver/diag.rs`), filled by parsing message text;
  the library returns `String` (196 non-test `Result<_, String>` signatures, 2.3) and prints 5 warnings straight to
  stderr from `src/slice0/` (measure.txt section 8). Mapped stage: a `Diag { id, severity, node / edge, args }` made where
  the error arises (`src/control/`, `src/slice0/`), rendered by `src/driver/diag.rs`. Constraint: `AGENTS.md` says error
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
    "Entry points"), but their bodies are built by separate modules that each walk the graph (`src/slice0/rt.rs`
    `StateAbi`, `src/slice0/abi.rs` `emit_block_loop` / `emit_ctx_process`, `src/slice0/queue_init.rs`). A plain struct
    of per-method parts (state cells, init statements, per-tick control, per-sample body) filled once and emitted once
    maps to `src/slice0/rt.rs` + `src/slice0/abi.rs`, and is where B111's block loop would choose scalar vs block form,
    as Faust's scalar / vector containers do.
  - *Orthogonal options.* `-fcompat` (mode), block size / vectorisation and target are already meant to be
    orthogonal (operator rule, B111). Faust keeps them apart by making the loop form a container choice, not a branch
    in every node's code. Mapped: mode chooses kernels (`src/slice0/eval.rs`, `src/slice0/kernels.rs`), loop form
    chooses the container (`src/slice0/abi.rs`); neither should test the other.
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
  `src/control/desugar.rs`, `src/control/expand.rs` and the rewrites `src/slice0/build.rs` calls); a separate validator
  module (maps to `src/control/classes.rs` and the `check_*` functions `src/slice0/build.rs` calls before lowering); a
  program printer for tests (as 1.1); one diagnostics list (as 1.1); one build-settings value (mode, max sample rate,
  seeds, opt level), which pdlang passes today as separate arguments (`build_module_from_graph_opts` and the ctx
  variants in `src/slice0/build.rs`; 43 `#[allow(clippy::too_many_arguments)]`, 2.7).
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
  than the crates themselves; measured, pdlang's front end (`src/pdlex.rs`, `src/pdtree.rs`, `src/pdparse.rs`,
  `src/expr/`) and `src/control/` already have no `inkwell` in non-test code (2.1), so "the front end and the control
  planner know nothing about LLVM" is an invariant pdlang already keeps and could check. *Does not fit yet:* 30 crates;
  see 2.1 for the build-time numbers.
- **ID / arena IRs.** rustc interns values in arenas and passes references (overview, "interned"); rust-analyzer's
  `hir-*` crates work with raw IDs into a database; Cranelift's `cranelift-entity` indexes arrays by "entity
  references which are integers wrapped in new-types" for type safety and smaller indices (`PrimaryMap`,
  `SecondaryMap`, `EntitySet`). *Fits pdlang directly*: `Patch` nodes and edges are `Vec`s indexed by `usize`
  (`src/pdparse.rs`), with 145 index-named `usize` parameters in non-test signatures and no newtype index (2.4).
  `NodeId(u32)` / `InletId` / `OutletId` and a `SecondaryMap`-style per-node table map to `src/pdparse.rs` and every
  `src/control/` and `src/slice0/` signature that takes `node: usize`. *Does not fit:* interning and a global context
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
each point measured on today's tree. All counts: `python3 harness/evidence/architecture/measure.py`, output
`harness/evidence/architecture/measure.txt` (section numbers below are that file's); build times:
`sh harness/evidence/architecture/build_times.sh`, output `build_times.txt`. Counts are regexes over the source with
comments stripped; an estimate is labelled as one.

#### 2.1 One crate or a workspace; where `inkwell` is used

- **Measured** (measure.txt sections 1 and 2): one crate, 182 `.rs` files, 111,199 lines, 4.64 MB; 41,957 lines (38 %)
  are in test files. By top-level module: `slice0` 80 files / 54,003 lines, `control` 84 / 41,552, `pdtree` 5,269,
  `driver` 2,890, `expr` 2,893, `pdparse` 1,727, `pdlex` 1,266, `main` 674, `lib` 396, `vanilla_classes` 323, `midend`
  206. `inkwell` is named in 75 of 182 files (208 `use` statements); in non-test code only in `src/lib.rs`,
  `src/main.rs`, `src/midend.rs`, `src/driver/mod.rs`, `src/driver/header.rs` and 12 `src/slice0/` files. `src/pdlex.rs`,
  `src/pdtree.rs`, `src/pdparse.rs`, `src/expr/` and all non-test `src/control/` code have none; `src/control/` has it in
  4 test files only (they JIT a lowered module).
- **Build time** (build_times.txt, two runs, pinned container, wall clock incl. ~2 s container start): cold
  `cargo build --lib` 13-20 s (19 crates incl. inkwell / llvm-sys); after touching `src/pdlex.rs` 7-8 s, after touching
  `src/slice0/eval.rs` 3-4 s, no-op 2 s; cold `cargo test --no-run` 22-23 s, after touching `src/pdlex.rs` 7-9 s.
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
  `slice0` boundary is not clean today (`src/slice0/build.rs` and `src/slice0/signal.rs` call 7 `crate::control::`
  rewrites; `src/control/` test files call slice0), so module boundaries come before crate boundaries.

#### 2.2 Visibility

- **Measured** (section 3, non-test code, item keywords after the visibility): `pub` 656, `pub(crate)` 8,
  `pub(super)` 547, `pub(in ..)` 41, `pub(self)` 0; struct fields `pub` 287, `pub(super)` 334. By module: `control`
  405 `pub` / 289 `pub(super)`, `slice0` 39 `pub` / 256 `pub(super)` / 41 `pub(in ..)`, `pdtree` 45 `pub`, `expr` 61
  `pub`. `src/lib.rs` declares every top-level module `pub mod`, so every `pub` item is part of the library's public
  API (the binary and the tests are its only users).
- **Practice:** the Reference defines `pub(crate)`, `pub(super)` and `pub(in path)` as visibility limited to a scope
  ([doc.rust-lang.org/reference/visibility-and-privacy.html](https://doc.rust-lang.org/reference/visibility-and-privacy.html),
  fetched); rustc's allowed-by-default `unreachable_pub` lint flags a `pub` item that no other crate can reach and
  suggests `pub(crate)` ([doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html](https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html),
  fetched, "unreachable-pub"). rust-analyzer marks which crates are API boundaries (1.4).
- **For pdlang:** `slice0` already uses `pub(super)` as `docs/DESIGN-modules.md` prescribes; `control` keeps 405 plain
  `pub` items. Choosing the real API (what `src/main.rs`, `src/driver/` and `harness/` need) and making the rest
  `pub(crate)` is a mechanical, output-neutral step; `unreachable_pub` would then guard it, but only once the library
  no longer exports every module (`pub mod` in `src/lib.rs`).

#### 2.3 Errors and diagnostics

- **Measured** (section 4): 196 non-test fn signatures return `Result<_, String>` (`control` 122, `slice0` 54, `driver`
  6, `lib` 6, `main` 4, `midend`, `pdparse`, `pdtree` 1 each) and 37 more in tests: 233 in all, against the brief's
  "about 250". Typed errors already exist at the edges: `ParseError` (`src/pdparse.rs`, 11 + 3 signatures), `LoadError`
  (`src/pdtree.rs`), `ExprError` (`src/expr.rs`; 32 signatures), `UsageError` (`src/driver/opts.rs`), `Vec<Diagnostic>`
  (`src/driver/`); a few use `()` or `&'static str` as the error (section 4 list). 19 non-test sites test an error's
  text (`e.contains(` / `.starts_with(`, section 8), e.g. `src/slice0/build.rs` `e.contains(crate::control::HVCC_REJECTS)`;
  the driver parses lowering errors back into a code and a position (`src/driver/diag.rs` `from_lowering`).
- **Practice:** "Error types are meaningful and well-behaved (C-GOOD-ERR)": implement `std::error::Error`, `Display`,
  `Send + Sync`, and never use `()` as an error type (Rust API Guidelines,
  [rust-lang.github.io/api-guidelines/interoperability.html](https://rust-lang.github.io/api-guidelines/interoperability.html),
  fetched). clang: one ID per diagnostic plus arguments and a location (1.1). rust-analyzer's parser returns
  `(T, Vec<Error>)` rather than failing (architecture page, `crates/parser`). Cmajor passes one
  `DiagnosticMessageList` through every step (1.3).
- **For pdlang:** a `Diag` enum (or struct with an ID enum) carrying the node / edge it names, returned by `control` and
  `slice0`, with `Display` producing today's exact text, would remove the 19 text tests and `from_lowering`'s parsing
  while keeping every message byte-identical (`AGENTS.md`: diagnostics are an interface). Warnings (`eprintln!` in
  `src/slice0/build.rs`, `ControlPlan::warnings`) would join the same list.

#### 2.4 Newtype IDs

- **Measured** (section 4, an estimate by parameter name): non-test fn signatures have 145 `usize` parameters whose
  name says index (`node` 38, `inlet` 27, `outlet` 7, `src`, `dst`, `dst_inlet`, `dst_node`, `i`, `j`, `k`, ...), 102
  other `usize` parameters (`depth` 30 is the largest group) and 23 `&[usize]` / `Vec<usize>` / `(usize, usize)`
  parameters; `control` 55 / 56 / 2, `slice0` 80 / 33 / 17. There is no newtype index struct
  (`struct X(usize)` / `(u32)`) in `src/`.
- **Practice:** "Newtypes provide static distinctions (C-NEWTYPE)" and "Arguments convey meaning through types
  (C-CUSTOM-TYPE)" ([rust-lang.github.io/api-guidelines/type-safety.html](https://rust-lang.github.io/api-guidelines/type-safety.html),
  fetched); Cranelift's `cranelift-entity` exists for exactly this (1.4).
- **For pdlang:** `NodeId`, `InletIdx`, `OutletIdx` (and a queue `CellId` in `src/control/queue.rs` /
  `src/slice0/queue_init.rs`) are the newtypes the counts point at. It is a wide, mechanical change; it should follow
  the module-boundary steps, so that each move touches fewer signatures.

#### 2.5 Mode handling

- **Measured** (section 5, non-test code): 127 mode checks in 24 files: `.follows_pd()` 95, `CompatMode::` variants 13,
  `.deviates(` 6, `compat ==` / `!=` 7 (6 of them in `src/pdtree.rs`, on the parser's own `pdtree::Compat` axis), a
  `match` on a `compat` value 6. By module: `control` 70, `slice0` 36, `pdtree` 10, `pdparse` 7. Top files:
  `src/control/build_queue.rs` 17, `src/slice0/resolve.rs` 16, `src/control/plan.rs` 12, `src/pdtree.rs` 10,
  `src/control/params.rs` 8, `src/control/qsim.rs` 7. Tests hold another 608.
- **Already in place:** the pdlang-mode deviations are one table (`PDLANG_DEVIATIONS` in `src/pdparse.rs`, queried by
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
  (`*_cycle<n>_tests.rs`: `slice0` 56, `control` 41), against the brief's 88; 1,207 `#[test]` functions (1,067 in test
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
- Build the control plan before lowering and pass it in (1.1 seam 2; `ControlPlan::build` at `src/slice0/build.rs`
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
- Move `CompatMode` and shared types into a small base module (1.1 clang Basic; `CompatMode` is in `src/pdparse.rs`).
- Write the dependency invariants down (front end and control know nothing of LLVM) and check them; a crate split
  only after the module boundaries hold (1.4 rust-analyzer invariants, 2.1 measured `inkwell` sites).
- Test files named by feature, not cycle (2.6: 97 cycle-named files).
- A `[lints]` table and a `rustfmt.toml` with `style_edition` (2.7).
- Not candidates: a query system / salsa (1.4), a second IR with several backends (1.2, 1.3), clang-sized library
  splits (1.1).

### 3. Tools to evaluate and improve the structure

Try each tool on pdlang inside the build image, and record what it reports and whether it is worth keeping.

- **Measurement tools:**
  - `cargo-modules`: the module tree, the dependency graph and cycles;
  - `rust-code-analysis-cli`: cyclomatic and cognitive complexity, size per function;
  - clippy, with `cognitive_complexity` and `too_many_lines`;
  - `tokei`: size per module.
- **Tools to check a move is safe:**
  - `cargo-llvm-cov`: coverage of the code a step moves;
  - `cargo-mutants`: test strength before a move;
  - `cargo-machete` / `cargo-udeps`: unused dependencies.
- **pdlang's own `irdiff`** is the behaviour check for every step.
- **Local tools only.** The operator ruled out Spec Studio on 2026-11-12 (it only analyses published
  an internal code host packages, and pdlang's repos are local).
- **LLVM's own tools** (profiling, optimisation, static and runtime analysis) are reviewed separately in
  `docs/RESEARCH-llvm-tools.md`; take from it the ones that help check a refactor step, such as FileCheck-style IR
  tests and `llvm-diff`.
- **Installing tools:** new tools in the image are pinned, and go in with B8's image change, together with
  `linux-perf` and followed by a D105 verify run.

## Part 2: what `docs/ARCHITECTURE.md` must hold

- **The current architecture, measured:**
  - module map and layering, and dependency cycles;
  - file sizes (25 files over 45 KB, `src/pdtree.rs` 224 KB, `src/slice0/tests.rs` 295 KB, about 104k lines in one
    crate);
  - complexity hot spots and mode branching per file;
  - duplicated logic (for example `kernels.rs` `pd_acoustic_f32` / `queue_gen.rs` `pd_acoustic`);
  - legacy names (`slice0`).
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
  Steps on the block-loop code (`src/slice0/abi.rs` `emit_block_loop`, `queue_init.rs`) go with B111's remaining steps,
  never on the same files in parallel.
- **Docs:** `AGENTS.md` and `docs/ARCHITECTURE.md` keep describing the code as it is.
