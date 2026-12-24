# The full gate beside the compliance suite

`ci/run.sh full` (`ci/run.sh:265-282`) runs the compliance test suite (`tests/`, `tests/README.md`) as its `tests`
leg, and beside it the end-to-end runs the suite does not hold: the corpus sweep against hvcc, the corpus, the OWL
Patch Library and FascinationMachine against vanilla Pd, and the user guide's example. Probes and per-leg
checkers live in the suite as row families; `ci/run.sh` keeps the end-to-end runs, and `tests/tools/`,
`tests/corpus/`, `tests/fixtures/` and `tests/baselines/` their runners, inputs and baselines, the generators of suite
rows and documents, and tools. This page says what `full` runs beside the suite (section 1), which checks are suite
rows and as which families (section 2), the generators (section 3), how a leg moves into the suite (section 4), the
suite's code and behaviour coverage (sections 5 and 6) and what is no suite row, and why (section 7). Each leg in
detail: `ci/README.md` "The `full` tier".

The migration rule: a migrated patch brings only its `.pd` and `.events` files into `tests/patches/<family>/`; its
settings are row arguments or golden-path qualifiers (`tests/README.md` "Arguments", "Golden qualifiers"), never a
marker file; a generator goes in `tests/tools/`, not beside the patches.

## 1. The legs of `full`

In the order `full` runs them; each failing leg fails the tier.

| Leg (`ci/run.sh`) | What it checks | Inputs | Why it is outside the suite |
|---|---|---|---|
| `quick` (`:165-225`) | fmt, clippy, `cargo test`, the pdtree corpus driver, the layering guard, the comment lint, the harness runners' self-tests, `vanilla.py --render-check` (`docs/FORMS.md`'s generated section) | the tree | unit tests and the self-tests of the runners that stay |
| `build_candidates` (`:234-240`) | the debug `pdlang` every later leg uses (the cargo build alone) | the tree | a build, no check |
| `example_run` (`:984-995`) | the user guide's commands, the C host example vs the harness render, `docs/OBJECTS.md` vs its generator | `docs/USER-GUIDE.md`, `examples/` | the user guide and its example, end to end |
| `inexact_gate_run` (`:901-946`) | 7 specs of the inexact flags: each OWL library and FascinationMachine row's build vs the row's default build, within its patch-level limit (`tests/tools/inexact/leg.py --gate`) | the OWL library, FascinationMachine, the OWL map from `$PDLANG_OWLPROG_SRC` (`inexact_map`, `:880-887`) | the Patch Library and FascinationMachine; the probes are suite rows (2.3) |
| `sweep_quick` (`:251-263`) | every corpus row vs hvcc's native and emcc builds: native / wasm32 renders on the render and ctx ABIs, ARM links, fma counts, `.f64` | `tests/corpus/corpus.txt` | the corpus, and the one gate on the render ABI (`render-emit-mul*`), which no public build and no suite row uses |
| `pdcheck_run`, per pd mode (`:348-357`) | no corpus patch, nor any `hvrefused` patch, crashes pdlang on `-c`, `render-emit-mul`, `render-emit-ctx` | `tests/corpus/corpus.txt`, `tests/patches/hvrefused/` | a crash check over the corpus (its `hvrefused` part reads suite patches) |
| `pdref_gate_run`, per pd mode (`:375-403`) | the corpus vs vanilla Pd: every row >= 90 dB in the baseline stays so | the corpus, `tests/baselines/pdref-*.json` | the corpus |
| `plibpd_gate_run`, per pd mode (`:435-448`) | the driven OWL library patches vs vanilla Pd | `tests/tools/plib/gate-patches.txt`, `$PDLANG_PLIB_SRC` | the Patch Library |
| `fmpd_gate_run`, per pd mode (`:480-493`) | FascinationMachine I-V vs vanilla Pd | `$PDLANG_FM_SRC`, `tests/baselines/fmpd-*.json` | FascinationMachine |
| `tests_run` (`:575-607`) | the suite's tools' self-tests, `make -C tests extlib`, then `make -C tests validate check` | `tests/`, the OWL map (`OWL_HOSTMATH`) | the suite itself |
| `fm_gate_run` (`:763-778`) | FascinationMachine I-V vs hvcc native + emcc (`PARITY MATCH`) | `$PDLANG_FM_SRC`, its parameter events (`tests/fixtures/fm/`) | FascinationMachine |
| `midi_gate_run` (`:888-898`) | hvcc's `test_midi.py` / `test_midi_out.py` vectors with host MIDI input vs the golden and hvcc native + emcc, thumbv7em linked (`tests/tools/midi_vectors.py --midi-out --gate`) | hvcc's `tests/pd/midi*`, `crates/pdlang-codegen/testdata/midiin/midi_test_events.txt`, the reference store's midi route | the one reader of the store's midi route, so a verify run checks its entries (the suite's `hvmidi.mk` rows use the suite's own hvcc oracle) |
| `plib_gate_run` (`:836-848`) | the OWL library patches keep their verdict vs hvcc | `tests/tools/plib/gate-patches.txt` | the Patch Library |

The tiers outside `full` (`ci/run.sh:1009-1027`, `ci/README.md` "Tiers"): the wrappers of one leg each
(`pdref-gate`, `plibpd-gate`, `fmpd-gate`, `plib-gate`, `fm-gate`, `midi-gate`, `tests`, `example`, `inexact-gate`, `pdcheck`);
the report-only end-to-end runs `sweep` (the corpus at full strength), `pdref`, `plibpd`, `fm`, `plib` and
`inexact`; `bench`, a measurement, which runs the benchmark scripts mounted from `PDLANG_BENCH_SRC`; and
`cyclone-ext` and `else-ext`, one leg for an externals library repository, which checks the repository
(pdlang-cyclone, pdlang-else) at the tree its pin file (`ci/cyclone.pin`, `ci/else.pin`) names and runs its `make
check`, its classes against the symbol table and perform chain of a thumbv7em patch's block
(`externals/ext_pool_check.sh`) and its `make suite` (2.6).

## 2. The checks that are suite rows

Each check below is a row family of `tests/` (or a mechanism of its rows) and has no leg of its own.

| Check | Rows (`tests/cases/`) | Mechanism |
|---|---|---|
| every box vanilla Pd 0.56-5 creates, compiled or refused per mode as the inventory says | `vanilla.mk` (`patches/vanilla/pvan_*.pd`) | the check `compiles`; the family-wide arguments `RECEIVE_ALL`, `WERROR`, `COMPILE_ONLY`; `validate.py` holds the rows to the inventory and `docs/VANILLA-SCOPE.md` (2.1) |
| the C externals library for native, wasm32 and thumbv7em | `externals.mk` (`EXT_LIB`), and `make -C tests extlib` (`tools/extlib.sh`) | derived `-extlib`, `-extlib-wasm32`, `-extlib-thumbv7em` rows; the check `header` (2.2) |
| the inexact flags on the maths probes | `inexact.mk` (`patches/inexact/pinx_*.pd`, `INEXACT`) | derived `-fsingle`, `-fmathowl`, `-fsingleowl` rows; the check `tol`; `OWL_HOSTMATH` (2.3) |
| the Cortex-M7 link and decode | `hvsignal.mk` (`ARM_CPU.hvsignal-test-osc := cortex-m7`) | the derived `-hvcc-thumbv7em-m7` row; the check `decode` (2.4) |
| hvcc's `test_control.py` vectors | `ctlvec.mk` | `-hvcc` rows vs hvcc's own C (2.5) |
| the hvcc-mode control probes | `ctlprobe.mk`, `ctlabs.mk` | `-hvcc` rows vs hvcc's own C (2.5) |
| hvcc mode's expected refusals; mainline hvcc's `supported.md` | `hvrefused.mk`; `hvscope.mk` | `refused` rows; one probe per `supported.md` row (`tests/tools/hvcc_scope.py`) |
| the corpus patches that are suite patches | `vanobj.mk` | `-hvcc` rows vs hvcc's own C, with their `-wasm32` / `-thumbv7em` rows (2.7) |
| another repository's probes (pdlang-cyclone, pdlang-else) | that repository's `tests/suite/` | the location variables and `ORACLE_C` (2.6) |
| older probes no gate read, each reaching compiler lines no other row reaches | `jbat.mk`, `jtop.mk` | verbatim copies (7.5) |

### 2.1 The vanilla inventory (`cases/vanilla.mk`)

`crates/pdlang-front/data/vanilla-0.56-5.tsv` lists every creator of Pd's `pd_objectmaker` (`tests/tools/forms/pd_classes.c`, linked
with the image's libpd) and the subcommand forms, each box's Pd columns (created or not, its class, inlets, outlets
and their kinds, one libpd process per box) and its per-mode results. Two probes per created box are compiled in
hvcc, libpd and pdlang mode with `-Werror=dropped-box -Werror=dropped-unknown-class --host-receive-all -c`: the box
probe (the box with no argument, an idle `[r pin]` into every control inlet, a `[sig~ 1]` into every signal inlet,
every outlet observed, a `*~ 0` carrier) and the args probe (typical creation arguments, a partner box, a wrapping
sub-patch where Pd needs one); where some mode does not lower the args probe, a queue probe with an idle `[r pin] ->
[print]` added. Each result is `lowered`, `unknown` (pdlang's unknown-class error), `refused: <first error line>` or
`error: ...`.

The rows: one patch per probe, named from its box, never by index (`pvan_<slug>`, `pvan_<slug>_a`, `pvan_<slug>_q`;
the slug is the box's name with `~` as `_t`, a space as `_` and any other character outside `[A-Za-z0-9]` as
`x<hex>`), so a new Pd class adds rows and renames none. One row per probe and mode, `<patch>-<mode>`, with one
check: `lowered` is `compiles` (the compile exited 0; with `-Werror` a dropped box cannot pass); `refused: <text>`
is `refused '<text>'` with the first error's message whole (from the same compile with
`-fdiagnostics-format=json`, `$` and `'` escaped as `cases/hvrefused.mk` does); `unknown` is `refused 'unknown
object class'`; a queue-route cell is the args row's `refused` and the `_q` row's `compiles`. Every `refused` row
has its `tests/deviations.tsv` line, the reason from the inventory (an Excluded or Deferred name its category and
`docs/VANILLA-SCOPE.md`, an in-scope name "not lowered yet", an `unknown` one the tsv's note). No row has a golden
(nothing is rendered), so none derives wasm32 / thumbv7em rows.

The family's arguments: `RECEIVE_ALL.vanilla := 1`; `WERROR.vanilla := dropped-box dropped-unknown-class`
(`tools/render.sh` adds `-Werror=<name>` for each; `validate.py` accepts only names of `docs/CLI.md` "Warnings");
`COMPILE_ONLY.vanilla := 1` (`tools/render.sh` stops after the compile and its `.log`, so a `compiles` row neither
links nor runs). `validate.py` checks that each row is its tsv cell's result, and the scope: `docs/VANILLA-SCOPE.md`'s
Excluded and Deferred names are created rows of the tsv, each listed once, its heading counts are the tsv's, an
excluded box's rows are all `refused` in every mode, a deferred box has no `compiles` row, and neither is refused as
`unknown object class`. The tsv stays outside `tests/`: `crates/pdlang-front/src/pdtree.rs` compiles it in
(`include_str!`), `crates/pdlang-front/src/vanilla_classes.rs` tests against it and `tests/tools/coverage.py`
reads its Pd columns. The Pd columns and the row set depend on libpd alone and change only with a new CI image,
whose steps (`ci/README.md` "The image") re-measure them with `vanilla.py --rows`. The paragraph "Vanilla Pd's
boxes" of `tests/README.md` is the family's how-to.

### 2.2 The C externals library (`cases/externals.mk`, `make -C tests extlib`)

The suite's ordinary render links a C external for the native target only, from `externals/src/` with libpd.a's
flags; the library of `externals/build.sh` builds every class at `-O2` with IEEE arithmetic, so it has rows of its
own, from the argument `EXT_LIB.<patch> := 1` on a patch's `-pdlang` row (`tools/cases.py` `ext_lib_rows`).
`tests/rules.mk` builds the library once a run into `$BUILD/extlib/{native,wasm32,arm}/libpdlang_ext.a` (rebuilt
when a file of `externals/` it comes from changes), an order-only prerequisite of the rows, and `tools/render.sh`
(`EXT_LIB=<library>`) links it in place of the classes it builds for a native row, and no runtime library (the
object carries the runtime; so does a patch with an `ORACLE_C` argument, which links its classes' library alone):

- `<row>-extlib`: the row's build for `-march=x86-64` with the native library, `exact` and `trace` against
  `<row>.out` (`validate.py` refuses `EXT_LIB` on a patch with a `bob~`, whose library build differs from libpd.a's
  `-O3 -ffast-math` one);
- `<row>-extlib-wasm32`: the wasm32 build with the wasm32 library and `-lsetjmp`, under wasmtime, `exact` and
  `trace` against `<row>-extlib.out`;
- `<row>-extlib-thumbv7em`: `--target=thumbv7em-none-eabihf -fmath=host -fprecision=single -emit-header`, linked
  with the arm library and `-Wl,--gc-sections`, never run: `link` and `header` (the header names `libpdlang_ext.a`
  and each `<class>_setup` of `<row>.undef`; the native build's header compiles with `gcc` and `g++ -fsyntax-only
  -Wall -Werror`).

The patches are `tests/patches/externals/pextlib_*.pd`, with `-libpd` / `-pdlang` rows vs libpd. The library's
checks that judge no row are `make -C tests extlib` (`tests/tools/extlib.sh`, run by `tests_run` before `validate
check` in the same build dir): the classes of `externals/build.sh classes` are the descriptors of
`externals/descriptors/`; each library holds its classes and no runtime (the runtime alone, `build.sh --extrt-only`,
is built beside it for these checks); the runtime's formatter equals `vsnprintf`
(`externals/test_extrt_fmt.c`) and a heap carve past the heap table posts; each instance allocates in its own heap
(`externals/test_extrt_heap.c`); the arm library references no stdio, heap or
syscall symbol, and its `extrt.o` has no static state and under 2,048 B of `.bss`; the classes fit the symbol table
and perform chain a thumbv7em patch's block is laid out for (`externals/ext_pool_check.sh` and its self-test).

A pd-mode row's other targets have no oracle of their own (Pd has no wasm32 build), so the only check they can carry
is "the other target equals the native build", which is the `-extlib-wasm32` row; the ordinary pd-mode rows derive
no wasm32 rows.

### 2.3 The inexact probes (`cases/inexact.mk`)

The 7 probes `pinx_mtof`, `pinx_ftom`, `pinx_dbtorms`, `pinx_rmstodb`, `pinx_exp`, `pinx_pow`, `pinx_sin`
(`tests/patches/inexact/`) have libpd / pdlang rows vs libpd and hvcc rows vs hvcc. The argument `INEXACT.<patch>
:= <spec> <limit>...` derives, per spec in its modes (`tests/tools/cases.py` `INEXACT_SPECS`, `INEXACT_MODES`),
`<row>-fsingle` (`fprecision=single`, libpd and pdlang), `<row>-fmathowl` (`fmath=host`, libpd, pdlang and hvcc,
also judged by `nolibm`) and `<row>-fsingleowl` (`fprecision=single+fmath=host`, libpd and pdlang), each judged
against the row's own output by the check `tol` (`tests/checks/tol`, `tests/checks/_tol.py`: the measures of
`tests/tools/inexact/tolerance.py`), with the spec's kernel limits written as `ch<N>:<measure>=<value>` (`tests/README.md`
"Inexact builds"). The limits come from `tests/tools/inexact/limits.tsv`, which `tests/tools/test_inexact.py` holds equal
to the rows. The OWL map is a suite input, `OWL_HOSTMATH=<libowl_hostmath.a>` on the make line, built by
`ci/run.sh`'s `inexact_map` in the tests leg; unset, each `-fmathowl` / `-fsingleowl` row fails with a message naming
it. `tests/tools/inexact/leg.py` runs only library and FascinationMachine rows, judged by their patch-level limits.

### 2.4 The Cortex-M7 link (`cases/hvsignal.mk`)

The argument `ARM_CPU.<patch> := cortex-m7` (`tests/tools/cases.py` `ARGS`, `ARM_CPUS`) derives
`<patch>-hvcc-thumbv7em-m7` from the patch's hvcc-golden row: `tools/render.sh` builds it with
`--target=thumbv7em-none-eabihf -mcpu=cortex-m7` and `rules.mk`'s `ARM_M7_CC` links it with `host-thumbv7em-m7.o`
(`-mcpu=cortex-m7 -mthumb -mfloat-abi=hard -mfpu=fpv5-d16 --specs=nosys.specs`), never run, with the checks `link`
and `decode cortex-m7` (`tests/checks/decode`: `llvm-objdump -d --triple=thumbv7em-none-eabihf --mcpu=cortex-m7`
fails on a refused compile, an object with no instruction or any `<unknown>`; `.f64` is allowed, the M7 has double
precision). `validate.py` holds the value to `cortex-m7` and the patch to one with a `-hvcc` row against its hvcc
golden. The render-ABI emits of `test-osc.pd` are the corpus row `verbatim_test-osc` of `sweep_quick`.

### 2.5 hvcc's control vectors and the hvcc-mode probes

`tests/cases/ctlvec.mk` holds hvcc's `tests/test_control.py` vectors as `-hvcc` rows vs hvcc's own C, a golden kept
only when two renders agree; `tests/cases/ctlprobe.mk` and `ctlabs.mk` hold pdlang's hvcc-mode control probes
(among them `ctlprobe-t4_loadbang_subpatch_depth`) the same way. `tests/tools/control_vectors.py` stays as a library of
the end-to-end runners (`tests/tools/fm_report.py`); its `main`, hvcc's side of `tests/test_control.py`, runs by hand.
The sweep's SNR bar is held by `tests/tools/test_sweep.py`'s `SnrBar` self-test (a planted row 0.1 % louder than its
oracle fails it, its identity control passes), not by a negative corpus.

### 2.6 Another repository's rows (pdlang-cyclone, pdlang-else)

The suite's locations are make variables a run may set, `CASES_DIR`, `PATCHES_DIR`, `DEVIATIONS`, `CHECKS_DIR`
and `ROOT_DIR` (the base of `EXT_PATH` and the arguments' paths), defaulting to this tree's (`tests/README.md`
"Running another repository's rows"). A row argument `ORACLE_C.<patch> := <setup>=<source.c> ...` (with
`ORACLE_INC.<patch or family> := <folder>...`) renders the patch's libpd golden, `golden/libpd-c/<patch>.out`,
with a per-patch build of `tests/oracle/libpd_c.c`, the external's C linked into the oracle and each setup called
after `libpd_init()`; `render.sh` links the same source for a setup the pdlang build imports. For a patch with an
`ORACLE_C` argument, `tests/rules.mk` links its `-extlib*` rows with a library of its `ORACLE_C` classes alone (the
object carries the runtime). A library's shared sources, helpers its classes call that define no setup (ELSE's `random.c` and
`buffer.c`), are a per-patch list, `ORACLE_SHARED.<patch> := <source.c>...`: each is compiled once into that
patch's oracle, into `render.sh`'s link of its classes and (`build.sh --shared`) into its `-extlib*` library, and
only that patch's golden key holds them. A per-patch list, not a family one, so that a library's other goldens keep
their keys; pdlang's links of them use `-Wl,--gc-sections` with each function in a section of its own, so a helper
that calls what the externals runtime does not define (`buffer.c`'s Pd array functions) costs nothing to a class that does not
reach it. A source the oracle alone links, `ORACLE_ONLY.<patch> := <source.c>...`, stands in there for what the
externals runtime gives a class (ELSE's `clock0.c`, a `time` reading 0, as the runtime's `pdlang_ext_time`, which
`render.sh` and `build.sh` compile a class's `time` to); in pdlang's builds it would be a second definition. An
externals library repository's `scripts/gen_suite.py` writes its `tests/pd`, `tests/signal` and
`tests/lib` rows into its `tests/suite/` family (each `-libpd` and `-pdlang`, `exact` and `trace` against
`golden/libpd-c/`), held to the script by its `make check-suite` and run by its `make suite`, which its tier calls:
`cyclone-ext` for pdlang-cyclone, `else-ext` for pdlang-else (`ci/run.sh`'s `ext_lib`, one leg taking the repository's
label, the variable it is mounted from and its pin file; nothing in it names a library but those three).

### 2.7 The corpus patches that are suite patches (`cases/vanobj.mk`)

The `tests/patches/vanobj/` patches have `-hvcc` rows vs hvcc's own C (`exact`, `trace`, `fma`) with their derived
`-hvcc-wasm32` and `-hvcc-thumbv7em` rows, and `golden-wasm-check` holds that hvcc's emcc build reproduces each
native golden; `tests/corpus/corpus.txt` does not list them. What only the corpus sweep reaches for them is the render
ABI.

## 3. The generators

A generator is in `tests/tools/`, never beside the patches or rows it writes (the migration rule):

- `tests/tools/forms/vanilla.py`: `--build` measures the inventory (with Pd's source) and writes the tsv, `docs/FORMS.md`'s
  generated section, the probes `tests/patches/vanilla/pvan_*.pd` and `tests/cases/vanilla.mk`; `--rows` writes the
  probes and rows from a re-measurement with no Pd source and exits 1 when it differs from the tsv; `--render`
  writes the FORMS.md section and `--render-check` (in `quick`) fails on a stale one. `tests/tools/forms/pd_classes.c`
  is its libpd lister; `tests/tools/forms/test_vanilla.py` its self-test.
- `tests/tools/hvcc_scope.py`: the `hvscope` family's probes and rows, one per row of mainline hvcc's `supported.md`.
- `tests/tools/gen_objects.py`: `docs/OBJECTS.md` from `docs/STATUS.md` (checked by the example leg).
- `tests/tools/pd_src.sh`: Pd's source, for `vanilla.py --build` and `make coverage-behaviour`.
- `tests/tools/inexact/limits.tsv` and `build_owl_hostmath.sh`: the source of the `INEXACT` limits and the builder of the
  OWL map, an input build.
- `tests/tools/mkrows.py` is the suite's own: it writes a family's rows from a leg's rows file (`tests/README.md`).
- The pdlang-cyclone and pdlang-else repositories' `scripts/gen_suite.py`, each in its repository.

## 4. Moving a leg into the suite

A probe leg of `ci/run.sh` moves into the suite as rows (`cases/<family>.mk`, `patches/<family>/`) and is deleted in
the same change, under the migration rule above. The change must not lose what the leg checked:

- Every probe of the leg is a row in each mode the leg ran, with the leg's bar or a stricter one (the leg's `inf` dB
  audio is `exact`, its line-exact trace is `trace`); a row below that has its `tests/deviations.tsv` line, whose
  reason is the leg's own. A leg against hvcc moves as `-hvcc` rows against hvcc goldens, each of which also runs as
  a wasm32 render and a thumbv7em link (`tests/README.md` "Targets"); a check of the leg that those derived rows do
  not carry is named.
- The leg's code coverage is in the suite's: covdiff, section 5.
- Behaviour and code coverage are quoted before and after the change (section 5); a move should lower neither.

## 5. Coverage: how to run it, the 80% bar and covdiff

`make -C tests coverage` runs both measures, each failing below `COVERAGE_TARGET` (default 80, `tests/Makefile`);
`coverage-behaviour` and `coverage-code` run one each (two `make` runs when both are wanted: `coverage-behaviour`
exits 1 while below its target, which stops a single `make` before `coverage-code`). Run them in the CI container.

- `make -C tests coverage-behaviour PD_SRC=<Pd 0.56-5 source>` is the static reading of section 6 (no build, under
  a second). Pd's source: `PD_SRC`, or `tests/tools/pd_src.sh`'s cache (`tests/README.md` "Coverage, and moving a gate
  leg into the suite").
- `make -C tests coverage-code BUILD=... GOLDEN=...` builds pdlang with `-C instrument-coverage` into
  `$BUILD/cov/target/release/pdlang`, runs the suite's rows with it and reads the line coverage of pdlang's own
  sources (`crates/` and `src/`, test files left out); it also writes the per-line export `$BUILD/cov/pdlang.lcov`.
  A row that needs an input the run lacks (an `-fmathowl` row without `OWL_HOSTMATH`) fails before its compile, so
  the reading lacks the lines only that row reaches.
- covdiff: `python3 tests/tools/coverage.py covdiff <leg>.lcov <suite>.lcov --only
  '^crates/pdlang-(front|control|codegen)/'` lists the lines a leg's run covers and the suite's does not (exit 1
  when there is one). `<leg>.lcov` is the base's leg run with the same instrumented pdlang; for a plibpd leg
  `tests/tools/legcov.sh` makes it. The method, and what a listed line needs: `tests/README.md` "Coverage, and
  moving a gate leg into the suite".

## 6. Behaviour coverage

`make -C tests coverage-behaviour` (`tests/tools/coverage.py` `behaviour`) is a static reading. Its cells are, for
each in-scope vanilla object (the tsv's created rows less `docs/VANILLA-SCOPE.md`'s Excluded and Deferred tables,
an alias counted as its target), one cell per method of its first inlet as Pd's source adds them
(`class_addmethod` / `class_addfloat` / ... and `CLASS_MAINSIGNALIN`, `A_CANT` left out; `pd_methods`) plus one
per further inlet (`cells_of`): 791 cells of 210 objects, so the 80% bar is 633 cells. The object `pd` has none
(`NO_CELLS`): the class of that name is `m_glob.c`'s receiver of Pd's own messages, which no box is, and a `[pd
...]` box's inlets are its sub-patch's `inlet` boxes. A box is the two-word object `<atom0> <atom1>` when the
in-scope objects hold that name (`list append 1`, `text get t`), else `<atom0>` (`box_object`), as a connection's
destination and as its source. A row covers a cell when its patch's top-level canvas has a connection into that
inlet delivering that method (a message box's first atom; `signal` from a `~` name; `float` from any other
object), counting only libpd and pdlang rows with a check other than `refused` and `compiles` (`BUILD_ONLY`): those
two judge that the patch builds, not what it does, so the vanilla inventory's rows add nothing. `coverage.py
--self-test` holds a made-up tree for each of these rules.

Two kinds of cell no box inlet delivers, so no row of this reading covers them: `array`'s (`g_array.c`'s garray
class, reached by a send to the array's name, `; name sinesum ...`) and `inlet` / `outlet` / `receive`'s (reached
through the parent's `[pd ...]` box or a send). Editor methods (`click`, `dialog`, `motion`, `pos`, ...) count as
cells of the GUIs' first inlets.

The families below exist for this reading: each patch drives one class or a few with message boxes and wires into
the methods and inlets no other row reaches, at load and from a `delay` (or, where the static schedule refuses a
symbol message with a `delay`, from an `[r pin]` its `.events` file bangs, so the patch builds on the run-time
queue), every output observed through a `[print]`. Each row is `-libpd` / `-pdlang`, `exact` and `trace` against
libpd unless its row file says otherwise; what each leaves out, with its cause, is in its row file's header.

| Family (`tests/cases/`) | Patches | Cells it covers |
|---|---|---|
| `covmsg.mk` | `patches/covmsg/pcmsg_*.pd` | the control binops' and comparisons' `bang` / `float` / right inlet (`&` ... `>>`, `<` ... `!=`, `%` ... `pow`, `+` `-` `/`, `max` `min`), `random`; a float into `-~` `/~` `max~` `min~` `pow~`; `abs~`, `sqrt~`'s signal; `rpole~` `rzero~` `rzero_rev~` `cpole~` `czero~` `czero_rev~`'s `clear`, float, signal and further inlets; `bp~` and `vcf~`'s `clear` |
| `covctl.mk` | `patches/covctl/pcctl_*.pd` | `list store`'s methods; `bang`, `print`, `symbol`, `int`, `change`'s `set`, `makefilename`, `spigot`, `until`'s right inlet; `delay` `metro` `timer`'s bang, `pipe`'s list, `line`'s right inlet; `line~`'s `stop`, `snapshot~`, `vsnapshot~`, `print~`, `threshold~`'s right inlet; `makenote`, `stripnote`; the `text` and `array` objects' methods; `list`, `list append`, `list prepend`, `expr`'s list; a bang into `log`'s left inlet on the run-time queue |
| `ctlmeth.mk` | `patches/ctlmeth/pcmeth_*.pd` | the control methods the pd modes dispatch by Pd's class tables: `line~`'s ramp-time inlet (used by the next float into the left inlet only) at load, from a `delay` and on the run-time queue; `ft1` into `delay` / `metro` / `line` and `bang2` into `timer`, sent by name into the left inlet; `makenote`'s `stop` (both note-offs, newest first) and `clear` |
| `covgui.mk` | `patches/covgui/pcgui_*.pd` | the IEM GUIs' own non-editor methods (`crates/pdlang-control/src/control/desugar/iemmeth.rs`): `hsl` / `vsl`, `tgl`, `hradio` / `vradio` / `hdl` / `vdl`, `nbx`, `bng`'s `bang`, `float`, `set`, `init`, `loadbang`, `send`, `receive`, `range`, `log`, `steady`, `nonzero`, `number`, `single_change` / `double_change`, `lin`, `log_height`, `list`, `flashtime`, with a `[print]` behind a `receive` of each send name a `send` method sets |
| `covclick.mk` | `patches/covclick/` | the IEM GUIs' mouse methods sent from a message box: a `bng`'s `click`, `symbol` and any other selector, a `tgl`'s `click`, an `nbx`'s `motion`, `range` and `log`, a `vu`'s `ft1` |
| `coveditor.mk` | `patches/coveditor/` | the IEM GUIs' editor methods, which change only how the box is drawn (`color`, `label`, `label_font`, `label_pos`, `pos`, `delta`, `size`, `orientation`, a `vu`'s `scale`), each followed by floats or bangs that show the GUI's output is unchanged |
| `covsigin.mk` | `patches/covsigin/` | a float into the main inlet of a unary signal class with no signal connected there (Pd's `CLASS_MAINSIGNALIN` scalar, a constant signal); `hip~`, `lop~`, `osc~`, `phasor~`'s `ft1` / `clear` |
| `covsigm.mk` | `patches/covsigm/` | the left-inlet methods that change a signal class's state: `threshold~`'s `set` / `ft1`, `biquad~`'s `set` / `clear` / a list, `slop~`'s `set`, `noise~`'s `seed` |
| `pdmidi.mk` | `patches/pdmidi/pmido_*.pd` | the seven MIDI output classes' every cell (`noteout`, `ctlout`, `polytouchout`, `bendout`, `pgmout`, `touchout`, `midiout`), against the MIDI oracle (below) |

The `pdmidi` rows judge against a MIDI oracle, `tests/oracle/libpd_midi.c` (`golden/libpd-midi/`, the `HOST_MIDI`
argument, `tests/README.md`): libpd's MIDI output hooks (`src/s_libpdmidi.c` at f009fd8d) print each message Pd
sends as the trace line `tests/host.c --sends` prints for pdlang's host send of it. Each patch sends from its
loadbang and from a `delay` an `[r pin]` starts, so the later sends run on the run-time queue. `midiout`'s rows
compare each byte with its port (the pd modes send `<byte> <port>` per byte, as the oracle prints libpd's midibyte
hook); a list into `midiout` is three byte lines, as Pd sends it; a fractional or out-of-range value is truncated
and clamped as Pd does (`pmido_clip`, `pmido_trunc`).

## 7. What is no suite row, and why

What may stay beside the rows is an end-to-end run (or its runner, library or input) over the corpus, the Patch Library or
FascinationMachine; a generator of the suite or of a document; a unit test's or a self-test's input; or a tool no
gate runs as a checker. No probe is judged by a leg of its own.

### 7.1 `ci/run.sh`

`quick`; `full` with the legs of section 1; the wrappers of those legs; the report-only end-to-end runs `sweep`,
`pdref`, `plibpd`, `fm`, `plib`, `inexact`; `bench`, the runner of the benchmark scripts under `PDLANG_BENCH_SRC`
(a measurement: hvcc-mode speed and thumbv7em `.text`, no verdict); `cyclone-ext` and `else-ext`, the pin check, `make
check`, the arm pool check and `make suite` of the pdlang-cyclone and the pdlang-else repository (2.6). No tier runs a probe checker of its own.

### 7.2 `tests/tools/`

Beside the suite's own tools (`render.sh`, `cases.py`, `report.py`, `validate.py`, `coverage.py`, `mkrows.py`,
`goldcache.sh`, ...; `tests/README.md`), the folder holds:

- The runners of `full`'s end-to-end legs: `sweep.py`, `pdcheck.py`, `pdref.py`, `pdref_baseline.py`, `plibpd.py`,
  `fmpd.py`, `fm_report.py`, `plib/plib_report.py`, `plib/inventory.py`, `inexact/leg.py`, `inexact/tolerance.py`.
- Their libraries, shims and drivers: `harness.py`, `emcc_oracle.py`, `refcache.py`, `control_vectors.py`,
  `param_vectors.py`, `midi_vectors.py`, the C shims (`pdlang_*_shim*.c`) and drivers (`render_driver.c`,
  `pd_io_driver.c`, `pd_render_driver.c`, `param_hv_main.c`, `midi_*hv_main.c`), `inexact/*.c`,
  `inexact/owl_hostmath.h`.
- Their row lists and limits: `plib/gate-patches.txt`, `plib/main-files.txt`, `inexact/limits.tsv`. The corpus, the
  baselines and the other inputs are in the folders of 7.3.
- The generators of section 3.
- The IR and C checks of the report-only tiers: `irlint.sh`, `irpipe.sh`, `sanitize.sh`, with their self-tests.
- The layering guard `check_layers.py`, the LLVM-bump check `check_march_cpus.sh`, and the self-tests
  (`test_*.py`, `test_irdiff_mode.sh`, `inexact/test_leg.py`, `forms/test_vanilla.py`) of these files.
- Tools, run by hand and named in `AGENTS.md` or `tests/tools/README.md`: `mkprobe.py`, `irdiff_mode.sh`,
  `ext_descgen.py` (with `ext_descgen_driver.c`; the pdlang-cyclone repository's `make check` runs it),
  `wasm_candidate.sh`, and `owl/`'s OWL host shim `pdlang_owl_shim.c` (`tests/tools/test_plib.py` and
  `param_vectors.py` build it).

The measuring tools that no gate, test or contributor command runs are kept outside this repository:
the soft-double and loop censuses, the refusal lister, the stack report, the OWL device test kit (its probes, build
script and runbook; `docs/OWL-PROFILING.md` 8.5) and hvcc's OWL reference script. The design and profiling documents
name them in plain words, with the measurements they gave.

### 7.3 `tests/corpus/`, `tests/fixtures/` and `tests/baselines/`

- `tests/corpus/`: `corpus.txt`, the row list of the corpus legs (`sweep_quick`, `pdcheck_run`, `pdref_gate_run`), and
  the probes its `tests/corpus/<entry>/` rows name. Its other rows name hvcc's own test patches and three
  probes a unit test reads too (`crates/pdlang-control/testdata/polycount/probes/`).
- `tests/fixtures/<topic>/`: what a leg's runner or a tool's self-test reads, no patch of the corpus or the suite:
  `fm/` (FascinationMachine's parameter events), `inexact/` (`leg.py`'s patch limits and `test_inexact.py`'s inputs),
  `externals-desc/` (`test_ext_descgen.py`), `plibtrace/` (`test_plibpd.py`), `vfma/` (`test_sweep_fma.py`),
  `irlint/` and `irpipe/` (the self-tests of the tools they are named after).
- `tests/baselines/`: the pd-mode baselines and deviation lists of the `pdref`, `plibpd` and `fmpd` legs (its
  `README.md`).

No entry is read by a document alone.

### 7.4 Unit-test fixtures

A unit test's fixtures (the probes, dumps and expected outputs only `cargo test` reads) are in its crate's
`crates/<crate>/testdata/<topic>/` (an entry two crates read: in the lower of front < control < codegen < driver,
the other reading it through `/../<crate>/testdata/`), never under `tests/`; among them the render-ABI refs
(`crates/pdlang-codegen/testdata/render-refs/`), the unit tests' forms probes (`crates/*/testdata/forms-probes/`) and
`extpath`'s descriptors (`crates/pdlang-control/testdata/extpath/`), which `tests/cases/extpath.mk`'s `EXT_PATH` reads
too. A probe that is an `irdiff_mode.sh` row is found there through `tests/tools/irdiff-sets.txt` or a `probes/` folder;
its other rows are the suite's (`tests/tools/irrows.py`, `SOURCE` patches included), compared on the public driver's
kinds only: the render commands are compared on the probes alone.

### 7.5 The `jbat` and `jtop` probes

Two families hold older probes that no gate read, each a verbatim copy, kept because it reaches compiler lines no
other row reaches (a greedy cover of the lines the older probes' compiles reached and the suite did not). Each probe
has its `-libpd` and `-pdlang` rows against libpd's golden (and `-hvcc` rows where its row file has them), a refused
one a `refused` row with its `tests/deviations.tsv` line, the diagnostic its text.

- **`jbat`** (`tests/cases/jbat.mk`, `tests/patches/jbat/`): probes named `jbat-<probe>`, compiled with
  `--host-receive-all` (the family's `RECEIVE_ALL` argument), as irdiff's driver kind compiles a probe.
- **`jtop`** (`tests/cases/jtop.mk`, `tests/patches/jtop/`): probes named `jtop-<probe>`, with an `.events` file where
  one has host events; the two region-control roots load their region abstraction (`prcab_line`, `prcab_mul`, beside
  them under their own names). Most of its rows are refusals of the table objects' and the run-time queue's rules.
