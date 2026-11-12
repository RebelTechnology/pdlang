# Architecture refactor: research (milestone M8, part 1)

Status: brief only. The research itself is not done yet; part 1 replaces the "To research" lists below with findings.

The refactor is for separation of concerns, modularity and maintainability, on sound architecture, with output
unchanged. It has three parts:
1. this research;
2. evaluation and ranking, in `docs/ARCHITECTURE.md`;
3. implementation.

It comes in with or after B111's block processing.

## Brief (operator, 2026-11-11)

### 1. Precedents in other compilers

For each compiler, say how it is structured, and which ideas fit pdlang's size and which do not.

- **clang / LLVM:**
  - start from Chris Lattner's chapter on LLVM in *The Architecture of Open Source Applications*, vol. 1
    ([aosabook.org/en/v1/llvm.html](https://aosabook.org/en/v1/llvm.html)): the three-phase design (front end,
    optimiser, back end) joined by one IR, the IR as a complete textual and in-memory form that tests can be written
    in, LLVM as a set of libraries rather than one tool, passes as independent units, and the retargetable code
    generator built from target descriptions. Say which of these pdlang already follows (it emits LLVM IR) and where
    its own stages (parse, graph, control plan, lowering) lack such a single, testable interface between them;
  - layered libraries (Basic, Lex, Parse, AST, Sema, CodeGen, Frontend, Driver), each depending only on the layers
    below;
  - one diagnostics engine, with IDs and source locations;
  - the driver / `-cc1` split;
  - the pass manager.
- **Faust:**
  - the phases box -> signal (normalisation, type inference) -> FIR -> backends;
  - code containers;
  - options orthogonal to the backend (`-vec`, `-double`, `-mcd`), the model for keeping `-fcompat`, block size and
    vectorisation orthogonal.
- **Cmajor:**
  - the AST, validation and transform passes, a lowered program, LLVM and other backends;
  - the performer / engine API, which compares with pdlang's ctx ABI (`docs/STATE-ABI.md`).
- **Rust compilers (rustc, rust-analyzer, Cranelift):**
  - crate splits and their dependency rules;
  - ID / arena-based IRs;
  - pass structure;
  - when a query system (salsa) is or is not worth it.

### 2. Rust practice for a compiler of this kind

- A cargo workspace of crates (parser, graph / IR, control planning, LLVM lowering, mid-end, driver) against modules in
  one crate: build time, boundaries, the `inkwell` / LLVM dependency kept to the crates that need it.
- Visibility: `pub(crate)` and explicit module APIs.
- Typed errors and diagnostics, against today's `Result<_, String>` (about 250 signatures).
- Newtype IDs for nodes, outlets and cells.
- Mode handling: a strategy (trait or table) against `CompatMode` matches spread over many files.
- Tests: unit tests next to the code, `tests/` integration tests, names by feature rather than by cycle (88
  cycle-named test files today).
- The clippy lint set and rustfmt settings to enforce.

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
