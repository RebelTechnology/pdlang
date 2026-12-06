# The full gate's legs outside the compliance suite, and how each moves

`ci/run.sh full` (`ci/run.sh:283-300`) still runs its own checkers beside the compliance test suite (`tests/`,
`tests/README.md`). The suite's goal is to hold every task probe and per-leg checker, so that `ci/run.sh` and
`harness/` keep only the end-to-end runs (the corpus, the OWL Patch Library and FascinationMachine), with behaviour
and code coverage each at 80% or more (`make -C tests coverage`) and each migration step's lcov diff
(`docs/JUDGING.md` section 9) empty or explained line by line. This page reads each remaining leg's code, says
what of it is a task-probe checker (it moves) and what is an end-to-end run (it may stay), names the suite
mechanism a move needs that `tests/` lacks, and writes each step as a task a Worker can take as it stands.

The migration rule: a migrated patch brings only its `.pd` and `.events` files into `tests/patches/<family>/`; its
settings are row arguments or golden-path qualifiers (`tests/README.md` "Arguments", "Golden qualifiers"), never a
marker file; a generator stays with the leg outside `tests/`.

## 1. The legs of `full`

Wall time: the leg's own `wall time` line in a recent warm full gate on one host (blank: the leg prints none).
"Moves": a task-probe checker; "stays": an end-to-end run DEL9 lets stay. Line numbers are those of the tree with
section 5's steps 1-7 built; a row of a leg that is gone keeps the numbers of the tree before its step. The tiers
outside `full`, and the `harness/` files, are section 7's.

| Leg (`ci/run.sh`) | What it checks | Inputs | Wall (s) | Moves / stays | What the suite lacks for a move |
|---|---|---|---|---|---|
| `quick` (`:183-243`) | fmt, clippy, `cargo test`, the pdtree corpus driver, the layering guard, the harness runners' self-tests (`:197-241`) | the tree | | stays (unit tests, not probes); each runner's self-test leaves with its runner | none |
| `build_candidates`: cargo build (`:252-258`) | the debug `pdlang` every later leg uses | the tree | | stays | none |
| `build_candidates`: wasm32 render emit + link (`:274-279`) | `render-emit-mul-wasm` of hvcc's `test-osc.pd` (`-fcompat=hvcc --host-receive-all`) links with `harness/pdlang_render_shim_wasm.c` | `$PATCH` (`:159`) | | gone (section 5 step 3): `sweep_quick` emits, links and runs the same object (below) | none |
| `build_candidates`: ARM render emit + link (`:281-285`) | `render-emit-mul-arm` of `test-osc.pd` links with `harness/pdlang_render_shim.c` for the Cortex-M4F | `$PATCH` | | gone (step 3): `sweep_quick`'s ARM link of the same row | none |
| `build_candidates`: ARM `.f64` count (`:286-294`) | no `.f64` or `<unknown>` instruction in that object, decoded for the Cortex-M7 | the ARM object | | gone (step 3): `harness/sweep.py:373` `arm_f64_count` on the same object; the suite's `fma` check on `-hvcc-thumbv7em` rows | none |
| `build_candidates`: Cortex-M7 ctx link (`:296-309`) | the public driver's `-c --target=thumbv7em-none-eabihf -mcpu=cortex-m7` object links with `harness/pdlang_ctx_shim.c` (FPv5-D16, `:154`) and decodes with no `<unknown>` | `$PATCH` | | moved (section 5 step 3 built: `build_candidates` is the cargo build alone) | a CPU argument and a derived `-thumbv7em-m7` row; a decode check |
| `example_run` (`:1336-1347`) | the user guide's commands, the C host example vs the harness render, `docs/OBJECTS.md` vs its generator | `docs/USER-GUIDE.md`, `examples/` | 4 | stays (decision D109: the `example` leg keeps them) | none |
| `inexact_gate_run` (`:1254-1293`) | 7 specs (`:1253`) of the inexact flags: each library and FM row's render vs the row's default build, within its patch-level limit | the OWL library, FascinationMachine, the OWL map from `$PDLANG_OWLPROG_SRC` (`inexact_map`, `:1237-1244`) | 333 | moved (section 5 steps 6-7 built: the 7 probes are suite rows under every spec); the library and FM rows stay | none |
| `sweep_quick` (`:269-281`) | every corpus row vs hvcc's native and emcc builds: native / wasm32 renders on the render and ctx ABIs, ARM links, fma counts, `.f64` | `harness/corpus.txt` (275 entries) | 48 | stays (the corpus) | none |
| `pdcheck_run` x 2 modes (`:381-390`) | no corpus patch, nor any `hvrefused` patch, crashes pdlang on `-c`, `render-emit-mul`, `render-emit-ctx` | the corpora (`corpus.txt`, `corpus-negative.txt`: `harness/pdcheck.py:38`), `tests/patches/hvrefused/` | 6 each | stays | none |
| `pdref_gate_run` x 2 (`:408-436`) | the corpus vs vanilla Pd: every row >= 90 dB in the baseline stays so | the corpus, `harness/baselines/pdref-*.json` | 18 each | stays | none |
| `plibpd_gate_run` x 2 (`:468-481`) | the driven OWL library patches vs vanilla Pd | `harness/plib/gate-patches.txt`, `$PDLANG_PLIB_SRC` | 24-25 each | stays (the Patch Library) | none |
| `fmpd_gate_run` x 2 (`:513-526`) | FascinationMachine I-V vs vanilla Pd | `$PDLANG_FM_SRC`, `harness/baselines/fmpd-*.json` | 5 each | stays (FascinationMachine) | none |
| `tests_run` (`:730-762`) | the suite (`make -C tests extlib`, then `make -C tests validate check`) and its tools' self-tests | `tests/`, the OWL map (`OWL_HOSTMATH`) | 440-584 | (the suite) | none |
| `extlib_run` (`:953-1050`) | the externals library for native / wasm32 / arm, the shim's formatter, the arm library's references and state size, the pools, 4 patches native vs wasm32 bit for bit, an lrshift~ thumbv7em link, `-emit-header` as C and C++ | `externals/`, `harness/testdata/extlib-cycle258/` (`:936`; since step 4 `tests/patches/externals/pextlib_*.pd`) | 8 | moved (section 5 steps 4-5 built: the `-extlib` rows and `make -C tests extlib`; the leg is gone) | derived pd-mode targets with the library, checks on the library and the header |
| `vanilla_inv_run` (`:1401-1411`) | every box vanilla Pd 0.56-5 creates: Pd's result and pdlang's per mode vs the inventory; `docs/FORMS.md`'s section; `docs/VANILLA-SCOPE.md`'s scope | `harness/forms/vanilla-0.56-5.tsv`, libpd | 11-14 | moved (section 2; section 5 steps 1-2 built: the leg is gone) | a `compiles` check, family-wide arguments, a compile-only render |
| `fm_gate_run` (`:1119-1134`) | FascinationMachine I-V vs hvcc native + emcc (`PARITY MATCH`) | `$PDLANG_FM_SRC`, the event dirs `:1116-1118` | 163 | stays | none |
| `plib_gate_run` (`:1192-1204`) | the OWL library patches keep their verdict vs hvcc | `harness/plib/gate-patches.txt` | 115 | stays | none |

So what moves is vanilla-inv, extlib, the inexact leg's probe rows and `build_candidates`' Cortex-M7 link; the rest
of `build_candidates` is a duplicate of `sweep_quick` and goes without rows. Of these, vanilla-inv, extlib and the
Cortex-M7 link have moved (section 5 steps 1-5), and the inexact probes (steps 6 and 7). What is left, outside
`full` and in `harness/`, is section 7's.

## 2. vanilla-inv

### What the leg compares

`harness/forms/vanilla.py --check` (`ci/run.sh:1408`; the check `harness/forms/vanilla.py:1162-1189`, its compare
`:1072` `differences`):

1. **The row set.** `pd_classes.c`, linked with the image's libpd, lists every creator of `pd_objectmaker`
   (`vanilla.py:229` `pd_list`) and the subcommand forms (`SUBCOMMANDS`, `:86`); the names and their order must
   equal the tsv's (`:1072`).
2. **The Pd columns** (`PD_COLS`, `:116`: `pd`, `pd class`, `inlets`, `outlets`, `inlet kinds`, `outlet kinds`):
   each box created in libpd, one process each (`:248` `pd_create`). These depend on libpd alone.
3. **The per-mode results** (`MODE_COLS`, `ARGS_COLS`, `args box`; `:1072`): two probes per created box, compiled in
   hvcc, libpd and pdlang mode with `-Werror=dropped-box -Werror=dropped-unknown-class --host-receive-all -c`
   (`:439`, `:465`):
   - the box probe (`:348` `probe_text`): the box with no argument, an idle `[r pin]` into every control inlet, a
     `[sig~ 1]` into every signal inlet, every outlet observed, a `*~ 0` carrier;
   - the args probe (`:376` `args_probe_text`): typical creation arguments (`ARGS`), its partner box, a wrapping
     sub-patch where Pd needs one; where some mode does not lower it, a third compile with an idle
     `[r pin] -> [print]` added (`:540-551`), and a mode only that lowers is `lowered: on the run-time queue route
     only`.
   Each result is `lowered`, `unknown` (pdlang's unknown-class error), `refused: <first error line>` or
   `error: ...` (`:418` `classify`: the text cut at 200 characters, a tab read as a space, `|` written `/`).
   `class gap` is derived (`:559`).
4. **docs/FORMS.md**: its section between the `vanilla-0.56-5` markers equals `--render`'s text from the tsv (`:1174`).
5. **The scope** (`:807` `scope_check`, `:1182`): every name of `docs/VANILLA-SCOPE.md`'s Excluded and Deferred
   tables is a created row, listed once; an excluded row is refused (never lowered, never `unknown`) by both probes
   in every mode; a deferred row is lowered in no mode and never `unknown`; the page's stated counts equal the
   tsv's.

Measured today (the tsv): 330 rows, 317 created, 13 not created (named by the source scan only). Box probe:
hvcc 140 lowered / 177 refused / 13 unknown; libpd and pdlang 180 / 137 / 13. Args probe: hvcc 172 / 145; libpd
and pdlang 238 / 79, of them 3 cells on the queue route only (`until` in the pd modes, `log` in hvcc mode). The
args probe of 145 boxes is refused in some mode, 303 cells in all.

### What becomes suite rows, and what stays a generator

The per-mode results (3 above) are pdlang's behaviour: they become rows. Everything else is a property of libpd or
of a document:

- **Rows** (`cases/vanilla.mk`, `patches/vanilla/`): one patch per probe, named from its box, never by index
  (`pvan_<slug>`, the args probe `pvan_<slug>_a`, the queue probe `pvan_<slug>_q`; the slug the box's name with
  `~` as `_t`, a space as `_` and any other character outside `[A-Za-z0-9]` as `x<hex>`), so a new Pd class adds
  rows and renames none. One row per probe and mode, `<patch>-<mode>`, with one check:
  - `lowered` -> `compiles` (new check: the compile exited 0; with `-Werror` a dropped box cannot pass);
  - `refused: <text>` -> `refused '<text>'` with the first error's message whole (the generator takes it from the
    same compile with `-fdiagnostics-format=json`, as the text form cuts a long message into `note:` lines, not from
    the tsv cell, whose `|` is written `/` and is cut at the first line and at 200 characters; it escapes `$` and
    `'` as `cases/hvrefused.mk` does);
  - `unknown` -> `refused 'unknown object class'`;
  - a queue-route cell: the args row `refused '<its text>'` and the `_q` row `compiles`; every other refused args
    cell also gets its `_q` row (`refused '<text>'`), so the rows record what `--check` derived from the third
    compile.
  Rows (built, `vanilla.py --rows`): 330 x 3 box rows + 317 x 3 args rows + 306 queue rows (303 refused args
  cells and the 3 queue-route ones) = 2247, 1148 `compiles` and 1099 `refused`; patches 330 + 317 + 147 (the boxes
  whose args probe some mode does not lower) = 794. No row has a golden (nothing is rendered), so none derives
  wasm32 / thumbv7em rows.
- **deviations.tsv**: a `refused` row needs a line (`tests/tools/validate.py:143`), so the family's 1099 refused
  rows (490 box, 306 args, 303 queue) need one each, against 575 lines before them. The generator
  writes them with its rows, the reason from the inventory: an Excluded or Deferred name its category and
  `docs/VANILLA-SCOPE.md`, an in-scope name "not lowered yet" and the same page, an `unknown` one the tsv's note;
  `validate.py`'s stale-line check then holds them to the rows. (An alternative, `refused` needing no line in this
  family alone, would make the refusals the one unexplained check of the suite.)
- **Arguments** the family needs (`tests/tools/cases.py` `ARGS`, `:94`), each family-wide, as
  `HOST_BLOCKS.<family>` is (`cases.py:97` `FAMILY_ARGS`, `tests/tools/validate.py:337`):
  - `RECEIVE_ALL.vanilla := 1`;
  - `WERROR.vanilla := dropped-box dropped-unknown-class`: `tools/render.sh` adds `-Werror=<name>` for each;
    `validate.py` accepts only names of `docs/CLI.md` "Warnings";
  - `COMPILE_ONLY.vanilla := 1`: `tools/render.sh` stops after the compile and its `.log`, as it does for a refused
    compile, so a `compiles` row neither links nor runs (the leg compiled only; a 48128-frame run of about 1150 lowered
    probes would add minutes and judge nothing).
- **The generator** stays in `harness/forms/`: `vanilla.py --build` measures and writes the tsv, the FORMS.md
  section and, new, the 793 probes and `cases/vanilla.mk`; a new `--rows` writes the probes and the rows from a
  re-measurement with no Pd source (what `--check` measures today) and exits 1 when that measurement differs from
  the tsv. `--check` goes.
- **The tsv stays**: `crates/pdlang-front/src/pdtree.rs:2135` compiles it in (`include_str!`),
  `crates/pdlang-front/src/vanilla_classes.rs:293` tests against it, and `tests/tools/coverage.py` reads its Pd
  columns for the behaviour measure. `validate.py` checks that each row of `cases/vanilla.mk` is the tsv cell's
  result (a `compiles` row for `lowered`, a `refused` row whose text `classify()`'s cut and replacements turn into
  the cell), so the tsv, the page and the rows cannot part.
- **The Pd columns and the row set** (1, 2 above) depend on libpd only, which changes only with a new CI image (the
  golden cache keys a golden on the image tag for the same reason, `tests/README.md` "Golden cache"). They leave
  the gate: `vanilla.py --rows` re-measures them, and the image-bump steps of `ci/README.md` run it.
- **docs/FORMS.md's section** (4): a generator's check, as `harness/gen_objects.py --check` is for
  `docs/OBJECTS.md`: `vanilla.py --render-check` (exit 1 on a stale section) in `quick`.
- **The scope** (5): its static part (the page's lists and counts vs the tsv) moves into `validate.py`; its
  behaviour part is the rows themselves, plus a `validate.py` rule that each excluded name's rows are `refused`
  rows in every mode (both probes) and no deferred name has a `compiles` row.

`tests/README.md` gains a paragraph, "Vanilla Pd's boxes (`cases/vanilla.mk`)": the probes are generated by
`harness/forms/vanilla.py --build` / `--rows` from the inventory, one row per probe and mode, each `compiles` or
`refused`, built with the family's `RECEIVE_ALL`, `WERROR` and `COMPILE_ONLY` arguments; a moved result is
re-measured with `--rows`, never edited by hand; `validate.py` holds the rows to the tsv and the scope page.
`tests/tools/coverage.py` counts a `compiles` row as it counts a `refused` one, as no behaviour (`BUILD_ONLY`, `:51`): a compile
that succeeds says nothing of what the box does, and the behaviour measure must not rise by 2249 rows that judge no
output.

Expected suite time: each row is one `-c` compile of a three-to-eight-box patch and one Python check. The leg does
2379 compiles and 647 libpd processes in 11-14 s on 8 threads, so a compile is about 30-40 ms; with a check's
interpreter start (about 50 ms) and make's per-row work, 2249 rows at the tests leg's 4 or 8 jobs (`ci/run.sh:316`
`sweep_quick_jobs`) add about 30-60 s to
the tests leg, against the 11-14 s the leg costs today. Measured (step 1): `make -C tests validate check
ROWS='pvan_*' -j4` with a debug pdlang took 125 s wall on a fresh build dir, with two coverage runs of the whole
suite sharing the host. Every irdiff (`tools/irrows.py`
lists each suite patch) also compiles 794 more patches, 12% more than the suite's 6737; irdiff compares them at
its default flags (as for `HOST_ATOMS`), where a dropped box warns instead of failing, and with
`--host-receive-all` (irrows.py reads the family's `RECEIVE_ALL` line as well as a patch's own).

The leg's deletion removes from `ci/run.sh` the `vanilla_inv_run` / `vanilla_inv` pair (`:1392-1422`), its call
in `full` (`:351`), its tier entry in the usage header and the `vanilla-inv` part of the `full` PASS line (`:354`);
from `harness/`, `vanilla.py`'s `--check` and its scope runner (`scope_main`; `scope_check` moves to `validate.py`;
the `--build` callers, `harness/testdata/vanilla-cycle144/build.sh` and the table probes' `vanilla-build.sh`, stayed,
until step 11 deleted them: `ci/README.md` gives the `vanilla.py --build` command);
`ci/README.md`'s tier line.

## 3. extlib, the inexact probes and the Cortex-M7 link

### extlib (`ci/run.sh:953-1050`)

| Part | Lines | In the suite |
|---|---|---|
| `externals/build.sh classes` equals the descriptor folder | `:959-963` | a static check: `validate.py` (it reads `externals/` as `EXT_PATH` values already) |
| the library builds for native, wasm32, arm (shim + 3 classes) | `:964-970` | order-only prerequisites `$BUILD/extlib/<target>/libpdlang_ext.a`, made once a run, as `libpd_render` is |
| the shim's formatter vs `vsnprintf`, `set_heap` past the pool (`harness/test_pdshim_fmt.c`) | `:972-977` | a C self-test, not a probe: moves to `externals/`, run by the tests leg beside the other self-tests (`:785-788`) |
| the arm library: no stdio / heap / syscall reference, shim state below 100000 bytes | `:979-992` | a check on the built library (`extlib` target of `tests/Makefile`, below) |
| the pools (`harness/ext_pool_check.sh` and its self-test) | `:994-1000` | the script moves to `externals/` with `ext_pool_main.inc` (the `cyclone_ext` tier, `:1142`, calls it too) and runs from the same target |
| 4 patches, native vs wasm32 bit for bit, audible, equal prints; the `choice` one posts on wasm32 | `:1002-1030` | derived rows (below) |
| an lrshift~ patch for thumbv7em with the OWL flags links with the arm library; its `-emit-header` names the library and the setup symbol, and is C and C++ | `:1032-1048` | a derived thumbv7em row and a `header` check |

The suite's render links a C external for the native target only, from `externals/src/` with libpd.a's flags for a
class libpd has (`tests/tools/render.sh`: "a C external (pdlang_ext_*) is linked for the native target only"), and
only hvcc-golden rows derive `-wasm32` / `-thumbv7em` rows (`tests/rules.mk:38-42`, `tools/cases.py:197`
`derived_rows`). Linking `externals/build.sh`'s library into the existing native rows would move them: the library
builds every class at `-O2` with IEEE arithmetic, where libpd builds `bob~` with `-O3 -ffast-math` (160-186 dB
apart, `externals/build.sh`'s header). So the library rows are their own derived rows, from an argument
`EXT_LIB.<patch> := 1` on a pdlang row:

- `<row>-extlib`: the row's build (`-fcompat=pdlang -march=x86-64`, as `:1009`) linked with the native library;
  checks `level` (audible) and none against Pd;
- `<row>-extlib-wasm32`: `--target=wasm32` linked with the wasm32 library, run under wasmtime; `exact` and `trace`
  against `<row>-extlib.out` (the row's own output, not a golden: the pattern of `-fmathhost` rows,
  `tools/cases.py:281`), so "bit for bit" is `exact` with C1's NaN rule, which the extlib leg's `cmp` is stricter
  than only on NaN signs;
- `<row>-extlib-thumbv7em`: `--target=thumbv7em-none-eabihf -fmath=host -fprecision=single`, linked with the arm
  library and `-Wl,--gc-sections`, never run; `link`, plus `header` (new: the build's `-emit-header` output names
  `libpdlang_ext.a` and each `<class>_setup`, and compiles with `gcc` and `g++ -fsyntax-only -Wall -Werror`).
  `render.sh` writes the header when the row has the `header` check.

The 4 patches of `harness/testdata/extlib-cycle258/` go to `tests/patches/externals/` with `-libpd` / `-pdlang`
rows vs libpd as the family's others (their checks measured in the step; the heap-full `choice` patch as
`p259z_heap_cap`, `trace-extra` with the `ext-heap-cap` post) and the `EXT_LIB` argument. A `noise~` patch needs no
seed argument: its library rows compare pdlang with pdlang. The library checks that judge no row (classes vs
descriptors, the arm references and state size, the pools, the formatter) become `make -C tests extlib`
(`tests/tools/extlib.sh`), which `tests_run` runs before `validate check`, so `extlib_run` and its tier leave
`ci/run.sh` and `test_pdshim_fmt.c` / `ext_pool_check.sh` leave `harness/`.

### The inexact probes (`ci/run.sh:1254-1293`, `harness/inexact/leg.py`)

The 7 inexact probes (`pinx_mtof`, `pinx_ftom`, `pinx_dbtorms`, `pinx_rmstodb`, `pinx_exp`, `pinx_pow`, `pinx_sin`)
were the leg's task probes; its library rows (17 to 30 a spec, chosen by `selected_by()`, `leg.py` docstring) and
FascinationMachine rows (5) are end-to-end runs of the Patch Library and FascinationMachine and stay with `leg.py`,
judged by their patch-level limits. The leg judged each probe row, the spec's build (the candidate, linked with the
OWL map for `fmath=host`) against the mode's default build (the reference), per channel with
`harness/inexact/tolerance.py:267` `compare` / `:342` `verdict` against its kernels' limits
(`harness/inexact/limits.tsv`). The suite runs them now under every gated spec (steps 6 and 7): the 7 patches are
`tests/patches/inexact/`, libpd / pdlang rows vs libpd and hvcc rows vs hvcc (`tests/cases/inexact.mk`), and the
argument `INEXACT.<patch> := <spec> <limit>...` derives, per spec in its modes (`tests/tools/cases.py`
`INEXACT_SPECS`, `INEXACT_MODES`), `<row>-fsingle` (`fprecision=single`, libpd and pdlang), `<row>-fmathowl`
(`fmath=host`, libpd, pdlang and hvcc) and `<row>-fsingleowl` (`fprecision=single+fmath=host`, libpd and pdlang),
each judged against the row's own output by the check `tol` (`tests/checks/tol`, tolerance.py's measures copied
into `tests/checks/_tol.py`), with the spec's kernel limits written in the row file as `ch<N>:<measure>=<value>`
(`tests/README.md` "Inexact builds"), and a `-fmathowl` row also by `nolibm`. The OWL map is a suite input,
`OWL_HOSTMATH=<libowl_hostmath.a>` on the make line, built by `ci/run.sh`'s `inexact_map` (`:1237-1244`) in the tests
leg (`tests_run`, `:730-762`); unset, each `-fmathowl` / `-fsingleowl` row fails with a message naming it (as an
hvcc golden fails without `$PDLANG_HVCC_SRC`). The map's builder (`harness/inexact/build_owl_hostmath.sh`) is an
input build, not a checker, and stays. The probes have no host events, and the suite's 48128 frames at 64-frame
calls render the first 48128 of the leg's 94 x 512: the suite's measures are the leg's to the digit (both 1.003 s).

`leg.py` has no probe rows and no probes file; `limits.tsv` keeps its kernel lines, the source of the suite's
arguments (`harness/test_inexact.py` holds them equal), read by `tolerance.py --kernel` (and, until step 11
deleted both, by `leg.py --rows`'s kernel-probe rows for the `harness/testdata/precision*/` probes); no
library row uses them (they take patch-level limits).

### `build_candidates`' links (`ci/run.sh:264-311`)

The wasm32 and ARM render-ABI emits of `test-osc.pd` (`:274-294`) are the corpus row `verbatim_test-osc`
(`harness/corpus.txt:27`) in `sweep_quick`, with the same flags (`harness/sweep.py:216` `HVCC_MODE`:
`-fcompat=hvcc --host-receive-all`): sweep emits `render-emit-mul-wasm`, links it with
`pdlang_render_shim_wasm.c` and also runs it (`sweep.py:1033`), and links `render-emit-mul-arm` with
`pdlang_render_shim.c` for the Cortex-M4F and counts `.f64` / `<unknown>` (`sweep.py:1094-1110`, `:373`). They go
with no rows. The Cortex-M7 link (`:296-309`) is the one check nothing else makes: the public driver with
`-mcpu=cortex-m7`, linked with FPv5-D16 flags (`:154`), every instruction decoded for that CPU. It moves as an
argument `ARM_CPU.<patch> := cortex-m7` on an hvcc-golden row, deriving `<row>-thumbv7em-m7` (built with
`-mcpu=cortex-m7`, linked with `host.c` and the M7 flags) with the checks `link` and `decode` (new: no `<unknown>`
in `llvm-objdump -d --triple=thumbv7em-none-eabihf --mcpu=cortex-m7`; the M7 has double precision, so `.f64` is
allowed there), on `hvsignal-test-osc`.

Should `render.sh` build the externals library for wasm32 / thumbv7em on the ordinary pd-mode rows? Not for the
existing rows: they are judged against libpd's golden, and a library build with other flags than libpd's moves
`bob~`'s samples. A pd-mode row's other targets have no oracle of their own (Pd has no wasm32 build), so the only
check they can carry is "the other target equals the native build", which is exactly the `-extlib-wasm32` row above;
a general pd-mode `-wasm32` derivation would be the same mechanism with the default native link as its reference,
and is worth it only when a pd-mode wasm32 fault is found that no hvcc-golden row shows.

## 4. The legs that stay

**sweep_quick** (`ci/run.sh:269-281`). End-to-end against hvcc over the corpus, on both render ABIs and three
targets, and the one gate on the render ABI (`render-emit-mul*`), which no public build uses (`tests/README.md` "The
forms sig leg in the suite"). The corpus itself is mostly task probes: of its 275 entries, 92 are suite patches
(`tests/patches/vanobj/`), judged by the suite vs libpd already, and 172 are `harness/testdata/<topic>/` probes kept
as corpus rows (section 7.3), the rest hvcc's verbatim tests and `@anchors`. DEL9 lets the corpus stay; a later step can drop the corpus lines that are suite patches
whose `-hvcc` rows hold the same bars (as the forms sig leg moved), shrinking the leg, but nothing of sweep.py
moves.

**pdcheck** (`:381-390`). A crash check: every patch of both corpora (`corpus.txt` and the negative corpus,
`harness/pdcheck.py:38`; section 7.4 Q3) and every `hvrefused` patch compiled in each pd mode on
three emits, a crash failing. End-to-end on the corpus; nothing to move. Its `hvrefused` part reads suite patches,
which is the right direction (a harness reading the suite).

**pdref, plibpd, fmpd** (`:408-436`, `:468-481`, `:513-526`). End-to-end vs vanilla Pd on the corpus, the OWL
library and FascinationMachine, against committed baselines. They stay. pdref's corpus rows that are suite patches
(above) are judged twice; dropping them from the corpus is the same optional step as for the sweep. `full`'s
plibpd probe legs already moved (`pd_leg_run`, `:832`, now runs only the `cyclone-ext` tier's rows, which no `full`
leg calls; `tests/tools/legcov.sh` is the coverage tool of such a move).

**fm-gate** (`:1119-1134`). FascinationMachine I-V vs hvcc. Its inputs `harness/testdata/fm6-cycle70`,
`fm8-cycle72`, `fm9-cycle73`, `fm10-cycle74` and `fm12-cycle76` (`:1116-1118`) are the patches' parameter events,
not probes: they stay with it. The other `fm*-cycle*` entries are not its (section 7.3: `fm1-cycle65` is the `fm`
tier's default events, `fm7`, `fm11`, `fm13`, `fm14` unit-test fixtures, `fm2`-`fm5` read by no gate).

**plib-gate** (`:1192-1204`). The OWL library vs hvcc, `harness/plib/gate-patches.txt` (54 gated patches) and its
self-test `harness/test_plib.py`. Stays whole.

## 5. The steps

In order; each is sized for about 100-150 Worker tool calls. Every step's report quotes `make -C tests
coverage-behaviour coverage-code` before and after (`docs/JUDGING.md` section 9).

### Step 1: vanilla-rows (the vanilla inventory as suite rows; the leg still runs) -- built

Built: `vanilla.py --rows` writes 2247 rows (1148 `compiles`, 1099 `refused`) of 794 patches and 1099
`deviations.tsv` lines; `tests/README.md` "Vanilla Pd's boxes". The line numbers below are those of the built tree.

Facts:
- `harness/forms/vanilla.py:439` `DROP_AS_ERROR`, `:465-485` `run_pdlang`: each probe compiled with
  `-fcompat=<mode> -Werror=dropped-box -Werror=dropped-unknown-class --host-receive-all -c`, from the probe's
  folder (and, for a refused one, again with `-fdiagnostics-format=json`, `:442` `first_error`); `:418-433`
  `classify`; `:498-556`
  `measure` (box probe, args probe, queue probe `:540-551`); `:1162-1189` the check.
- `harness/forms/vanilla-0.56-5.tsv`: 330 rows, 317 created; box probe libpd 180 lowered / 137 refused / 13
  unknown, args probe libpd 238 / 79; 147 boxes need a queue probe (303 refused cells, 3 queue-route ones).
- `tests/tools/cases.py:94` `ARGS`; `tests/tools/validate.py:317-405` the argument rules (`HOST_BLOCKS` and, new,
  `RECEIVE_ALL`, `WERROR`, `COMPILE_ONLY` take a family name, `:337`); `tests/tools/render.sh` builds `-c` with
  `-fcompat=<mode>` and the arguments' flags and writes `<row>.log` with a `pdlang-rc N` line.
- `tests/checks/refused` (substring of the diagnostic, wraps read as a space or nothing); `cases/hvrefused.mk`
  shows the quoting of `$` and `'`.
- `tests/tools/coverage.py:51` (`BUILD_ONLY`) already counts a row whose checks are all `refused` or `compiles` as
  no behaviour (section 6).

Work: the check `tests/checks/compiles`; the family-wide arguments `RECEIVE_ALL.<family>`, `WERROR.<family>` and
`COMPILE_ONLY.<family>` (cases.py, validate.py, render.sh / rules.mk); `vanilla.py --rows` (and `--build`) writing
`tests/patches/vanilla/pvan_*.pd` and `tests/cases/vanilla.mk` (section 2's names and checks); validate's rule
that each vanilla row is its tsv cell; `tests/README.md`'s
paragraph. The leg keeps running.

Owned files: `harness/forms/vanilla.py`, `tests/checks/compiles` (new), `tests/tools/cases.py`,
`tests/tools/validate.py`, `tests/tools/render.sh`, `tests/rules.mk`, `tests/tools/coverage.py`,
`tests/cases/vanilla.mk` (new, generated), `tests/patches/vanilla/` (new, generated), `tests/deviations.tsv`,
`tests/README.md`.

Definition of Done:
1. `ci/container.sh run python3 harness/forms/vanilla.py --rows --pdlang <debug pdlang> --scratch <dir>` exits 0
   and rewrites no committed file (the rows equal the tsv).
2. `make -C tests validate check ROWS='pvan_*'` passes: 2249 rows (say how many `compiles` / `refused`), and the
   time of that run quoted.
3. `make validate` fails on a planted row whose check disagrees with its tsv cell, and on a `WERROR` value that is
   no `docs/CLI.md` warning (each shown, then reverted).
4. Behaviour coverage unchanged by the new rows (`compiles` counts as `refused`), code coverage quoted before and
   after.
5. `gate worker` passes.

### Step 2: vanilla-leg (delete the leg) -- built

Built: `vanilla_inv_run` / `vanilla_inv`, their call in `full`, the tier, its usage lines and the `full` PASS
sentence's part are gone from `ci/run.sh` (the PASS sentence names the suite's vanilla rows instead), and
`ci/README.md`'s tier line and leg paragraph with them (a paragraph "The vanilla inventory" says what holds it now,
and "The image" that a new image runs `vanilla.py --rows`). `vanilla.py` lost `--check`, `--scope`, `scope_main`
and `scope_check`: the scope's static part (the page's Excluded / Deferred names created rows of the tsv, each once;
its three heading counts the tsv's) and its behaviour part (an excluded box's rows all `refused`, box, args and queue
probe, every mode; a deferred box no `compiles` row; neither refused as `unknown object class`) are
`tests/tools/validate.py`'s, on the rows, with the page reader `vanilla.scope_excluded` kept; validate's summary
line counts the in-scope boxes with a `compiles` row per mode (hvcc 178, libpd 239, pdlang 239 of 248, the old
leg's `in-scope` lines). The FORMS.md compare is `vanilla.py --render-check` in `quick` (a mode of its own, so that
no `--check` flag is left in `vanilla.py`). Measured: `make validate` fails on a planted `compiles` row of the
excluded `savepanel` (its cell check and the scope rule) and on an "In scope (249 rows)" heading; `quick` fails on
a planted count in FORMS.md's generated section; `make validate check ROWS='pvan_*'` with a debug pdlang passes
2247 rows in 125 s at `-j4`. Coverage: behaviour 341 of 791 cells (43.1%) and code 74644 of 88408 lines (84.4%),
unchanged (no row and no compiler line moved). The leg's lcov (the base's `vanilla.py --check` with the
instrumented pdlang, 8 s) against the whole suite's lists 1 line, `crates/pdlang-control/src/control/qsim.rs` the
stateful arm of a bang into a pd-mode binop's left inlet: the leg reached it only through `pvan_log_q` compiled in
libpd and pdlang mode, where `log`'s args probe lowers already; `measure` compiles a box's queue probe in every
mode once one mode needs it, and the leg read the result only in that mode, so the line was covered by a compile
the leg never judged (no suite row is made for it; against the `pvan_*` rows alone the diff is 25 lines, the
other 24 covered by the rest of the suite). No suite row judges a bang into an argument-less binop on the run-time
queue yet.

Facts:
- `ci/run.sh:1392-1422` (`vanilla_inv_run`, `vanilla_inv`), `:351` (its call in `full`), `:354` (the PASS line);
  `ci/README.md`'s `vanilla-inv` tier line.
- `harness/forms/vanilla.py:807-863` `scope_check`, `:866` `scope_main`, `:1174` the FORMS.md compare,
  `:1162-1189` `--check`.
- `docs/VANILLA-SCOPE.md`: Excluded (61 rows), Deferred (8), In scope (248), "How the scope is checked".
- The leg's lcov: `vanilla.py --check` runs every compile as a child process, so
  `LLVM_PROFILE_FILE=<out>/prof/pdlang-%8m.profraw python3 harness/forms/vanilla.py --check --pdlang <instrumented
  pdlang> --scratch <out>/work` in a detached worktree of the base, then `llvm-profdata merge` and `llvm-cov
  export` as `tests/tools/legcov.sh` does (its last lines), gives `<leg>.lcov`.

Work: the scope's static and per-mode rules into `validate.py` (section 2); `vanilla.py --render-check` in
`quick` (`ci/run.sh:198-256`); delete `--check`, `scope_main`, the leg, its tier and its mentions
(`docs/VANILLA-SCOPE.md` "How the scope is checked", `docs/FORMS.md`'s head, `ci/README.md`).

Owned files: `ci/run.sh`, `ci/README.md`, `harness/forms/vanilla.py`, `tests/tools/validate.py`,
`docs/VANILLA-SCOPE.md`, `docs/FORMS.md` (its prose outside the generated section), `tests/README.md`.

Definition of Done:
1. `grep -n 'vanilla_inv\|vanilla-inv' ci/run.sh ci/README.md` finds nothing; `vanilla.py` has no `--check`.
2. `make validate` fails on a planted excluded name that has a `compiles` row, and on a stated count the page does
   not hold (each shown, then reverted); `quick` fails on a stale FORMS.md section (shown, then reverted).
3. `make -C tests check ROWS='pvan_*'` passes.
4. `python3 tests/tools/coverage.py covdiff <leg>.lcov <suite>.lcov --only '^crates/pdlang-(front|control|codegen)/'`
   lists 0 lines, or each listed line is explained (both lcov files in the evidence).
5. `gate worker` passes.

### Step 3: build-candidates (the Cortex-M7 row; the duplicated emits go) -- built

Built: the argument `ARM_CPU.<patch> := cortex-m7` (`tests/tools/cases.py` `ARGS`, `ARM_CPUS`; `derived_rows`)
derives `<patch>-hvcc-thumbv7em-m7` from the patch's hvcc-golden row: `tools/render.sh` (`ARM_CPU=cortex-m7`)
builds it with `--target=thumbv7em-none-eabihf -mcpu=cortex-m7` and links it with `host-thumbv7em-m7.o` by
`rules.mk`'s `ARM_M7_CC` (`-mcpu=cortex-m7 -mthumb -mfloat-abi=hard -mfpu=fpv5-d16 --specs=nosys.specs`), never
run, with the checks `link` and `decode cortex-m7` (`tests/checks/decode`: the object disassembled with
`llvm-objdump -d --triple=thumbv7em-none-eabihf --mcpu=cortex-m7`, failing on a refused compile, an object with no
instruction or any `<unknown>`; `.f64` allowed). `validate.py` holds the value to `cortex-m7` and the patch to one
with a `-hvcc` row against its hvcc golden. `cases/hvsignal.mk` has `ARM_CPU.hvsignal-test-osc := cortex-m7`:
`hvsignal-test-osc-hvcc-thumbv7em-m7` passes `link` and `decode` (201 instructions), and `decode` fails on a copy of
its object with one NEON `vadd.i32` linked in (`1 of 203 instructions do not decode for cortex-m7`). `build_candidates`
is the cargo build alone; `ARM_M7_FLAGS`, `PATCH` and `BUILD` left `ci/run.sh` with it. The render-ABI emits it
dropped are sweep_quick's `verbatim_test-osc` row, measured with the same flags (`HVCC_MODE`): `wasmM` rendered under
wasmtime (inf dB vs the emcc oracle), `armM` linked for the Cortex-M4F (`OK`), `.f64` count 0. Coverage: the
deleted checks' three compiles with the instrumented pdlang against the whole suite's lcov list 429 lines (158 in
front / control / codegen); the Cortex-M7 compile alone lists 2, `crates/pdlang-driver/src/driver/mod.rs`'s branch
for an `-o` path with a directory part (the leg's object path; `render.sh` writes `-o <row>.o`; the driver's unit
tests pin it), and the two render-ABI emits alone list 0 against sweep.py's `verbatim_test-osc` row with the same
pdlang, so every other line is the render ABI's, which sweep_quick reaches. Code coverage after the step 75517 of
89176 lines (84.7%); behaviour 437 of 791 cells (55.2%), unchanged. The line numbers below are those of the tree
before the step.

Facts:
- `ci/run.sh:274-294`: `render-emit-mul-wasm` / `-arm` of `test-osc.pd` with `-fcompat=hvcc --host-receive-all`,
  linked with the render shims, `.f64` / `<unknown>` counted; `:296-309`: `-c --target=thumbv7em-none-eabihf
  -mcpu=cortex-m7` linked with `ARM_M7_FLAGS` (`:154`), `<unknown>` counted with `--mcpu=cortex-m7`.
- `harness/corpus.txt:27` `verbatim_test-osc`; `harness/sweep.py:216` `HVCC_MODE`, `:1033` the wasm render emit,
  link and run, `:1094-1110` the ARM links, `:373` `arm_f64_count`.
- `tests/cases/hvsignal.mk:76` `hvsignal-test-osc-hvcc` (an hvcc-golden row: it derives `-wasm32` and
  `-thumbv7em` rows, `tools/cases.py:197`).

Work: the argument `ARM_CPU.<patch> := cortex-m7` deriving `<row>-thumbv7em-m7` (built `-mcpu=cortex-m7`, linked
with the M7 flags); the check `tests/checks/decode`; `ARM_CPU.hvsignal-test-osc := cortex-m7` in
`cases/hvsignal.mk`; `build_candidates` keeps only its cargo build.

Owned files: `ci/run.sh`, `ci/README.md`, `tests/tools/cases.py`, `tests/tools/validate.py`, `tests/tools/render.sh`,
`tests/rules.mk`, `tests/checks/decode` (new), `tests/cases/hvsignal.mk`, `tests/README.md`.

Definition of Done:
1. `make -C tests check ROWS='hvsignal-test-osc-%'` passes with the new row `hvsignal-test-osc-hvcc-thumbv7em-m7`
   (`link`, `decode`); `decode` fails on a planted object with an `<unknown>` (a test of the check, shown).
2. The report shows sweep_quick's `verbatim_test-osc` row emitting, linking (wasm32 run, ARM link) and counting
   `.f64` with the flags `build_candidates` used (its line in a `ci/gate.sh sweep` run or the full gate's sweep
   log).
3. `ci/run.sh`'s `build_candidates` is the cargo build alone; nothing else names `pdlang_render_wasm` /
   `pdlang_ctx_arm_m7` (`grep`).
4. covdiff of the deleted checks (their three compiles run with the instrumented pdlang) vs the suite's lcov:
   0 lines or each explained (a line only the render ABI reaches is sweep_quick's, named).
5. `gate worker` passes.

### Step 4: extlib-rows (the externals library's targets as derived rows) -- built

Built: the argument `EXT_LIB.<patch> := 1` (`tests/tools/cases.py` `ARGS`, `ext_lib_rows`) derives three rows from
the patch's `-pdlang` row, each linked with `externals/build.sh`'s library for its target, which `tests/rules.mk`
builds once a run into `$BUILD/extlib/{native,wasm32,arm}/libpdlang_ext.a` (explicit targets, built again when a
file of `externals/` they come from changes; an order-only prerequisite of the rows' outputs); `tools/render.sh`
(`EXT_LIB=<library>`) links it in place of the shim and classes it builds for a native row. `<row>-extlib`: the
row's build for `-march=x86-64` with the native library, `exact` and `trace` against `<row>.out`, not `level` as
section 3 planned: the library's `-O2` IEEE builds of `lrshift~` and `choice` render the same bits as libpd.a's
`-O3 -ffast-math` ones the row links (measured on the 4 patches; the report noted them bit-identical under
`level`), and `validate.py` refuses `EXT_LIB` on a patch with a `bob~`, whose filter does differ. Since the trace is
judged too, the `choice` patch's heap-full post, which its `-pdlang` row's `trace-extra` finds, is proved in the
library build. `<row>-extlib-wasm32`: the wasm32 build with the wasm32 library and `-lsetjmp`, under wasmtime,
`exact` and `trace` against `<row>-extlib.out`. `<row>-extlib-thumbv7em`: `--target=thumbv7em-none-eabihf
-fmath=host -fprecision=single -emit-header`, linked with the arm library and `-Wl,--gc-sections`, never run, `link`
and the new check `tests/checks/header` (the header names `libpdlang_ext.a` and each `<class>_setup` of
`<row>.undef`; `<row>.native.h`, the `-march=x86-64` build's header `render.sh` writes beside it, compiles with
`gcc` and `g++ -fsyntax-only -Wall -Werror -I include`). The 4 patches moved to
`tests/patches/externals/pextlib_*.pd` with `-libpd` / `-pdlang` rows vs libpd, all `exact`, `trace` but
`pextlib_f_choice_heapfull`'s `trace-extra` with its post (two `deviations.tsv` lines), `EXT_PATH :=
externals/descriptors` as the leg compiled them, and `EXT_LIB`; `make validate` counts `12 C externals library rows
from 4 arguments`. `ROWS='pextlib_* p249* p250* p251* p252* p259*'` passes 284 checks of 144 rows; a planted one-ulp
sample in `pextlib_c_lrshift_phasor-pdlang-extlib-wasm32.out` fails `exact`, a header without `lrshift_tilde_setup`
fails `header`. The leg reads `EXTLIB_PROBES=tests/patches/externals`, its patches `pextlib_*.pd`, and passes. The
noise~ patch takes no `--noise-seed` in the suite, so covdiff of the leg's 10 compiles (the base's leg with the
instrumented pdlang) against the rows lists 2 compiler lines, `crates/pdlang-codegen/src/lower/build.rs` the
supplied-seed branch, and 10 driver lines, `parse_seeds` / `--noise-seed=` and `mod.rs`'s branch for an `-o` with a
directory part: cyclone-ext still compiles a noise~ patch with `-c --noise-seed=1` (`pextlib_b_avg_noise` of the
pdlang-cyclone repo), and the driver's unit tests pin the `-o` branch. Behaviour coverage 482 of 791 cells (60.9%),
unchanged. The line numbers below are those of the tree before the step.

Facts:
- `ci/run.sh:1002-1030`: each patch of `harness/testdata/extlib-cycle258/` built `-fcompat=pdlang -march=x86-64
  --ext-path=externals/descriptors` (`--noise-seed=1` with a `noise~`), linked with `pdlang_ctx_shim.c` and the
  native library, run 94 x 512 frames; built `--target=wasm32`, linked with `pdlang_ctx_shim_wasm.c`
  (`-DPDLANG_PRINT_HOOK`) and the wasm32 library, run under wasmtime; `cmp` of both renders and both stderrs; both
  channels above 1e-3 (`extlib_audible`, `:939-950`); the `choice` patch posts on wasm32 (`:1024-1026`).
- `:1032-1048`: `pextlib_c_lrshift_phasor.pd` with `-c -emit-header -fcompat=pdlang --target=thumbv7em-none-eabihf
  -fmath=host -fprecision=single`, linked with `ARM_FLAGS -O2 -Wl,--gc-sections` and the arm library; the header
  names `libpdlang_ext.a` and `lrshift_tilde_setup` and compiles as C and C++.
- `tests/tools/render.sh`: a C external linked for native only, from `externals/src/` with libpd.a's flags;
  `tests/tools/cases.py:281` `fmath_host_rows` (a derived row against the row's own output).
- `externals/build.sh native|wasm32|arm <outdir>` writes `<outdir>/libpdlang_ext.a`.

Work: the argument `EXT_LIB.<patch> := 1` deriving `<row>-extlib`, `-extlib-wasm32`, `-extlib-thumbv7em`
(section 3); the three libraries as order-only prerequisites; the check `tests/checks/header`; the 4 patches into
`tests/patches/externals/` with their `-libpd` / `-pdlang` rows (checks measured) and `EXT_LIB` arguments.

Owned files: `tests/tools/cases.py`, `tests/tools/validate.py`, `tests/tools/render.sh`, `tests/rules.mk`,
`tests/checks/header` (new), `tests/cases/externals.mk`, `tests/patches/externals/` (the 4 patches, `git mv`),
`tests/deviations.tsv`, `tests/README.md`, `ci/run.sh` (`EXTLIB_PROBES`, `:936`, to the new folder).

Definition of Done:
1. `make -C tests check ROWS='pextlib_*'` passes: 8 rows vs libpd (or each below `exact` with its `deviations.tsv`
   line), and the derived `-extlib`, `-extlib-wasm32` (`exact`, `trace` vs the native library render) and
   `-extlib-thumbv7em` (`link`, `header`) rows.
2. A planted one-sample change in the wasm32 render fails `-extlib-wasm32`'s `exact` (shown, reverted).
3. The extlib leg still passes on the moved patches (it reads the new folder).
4. covdiff of the leg's patch compiles vs the suite's lcov: 0 lines or each explained.
5. `gate worker` passes.

### Step 5: extlib-leg (the library checks into the tests leg; delete the leg) -- built

Built: `make -C tests extlib` (`tests/Makefile`; no `PDLANG` needed) makes the three libraries through `rules.mk`'s
`EXT_LIBS` targets, the ones the `-extlib` rows link, and runs `tests/tools/extlib.sh` on them: 9 checks (the classes
of `externals/build.sh classes` are the descriptors of `externals/descriptors/`; each of the native, wasm32 and arm
libraries holds the shim and the 3 classes; the shim's formatter equals `vsnprintf`, 1567528 compares, and
`set_heap` past the pool posts and is counted; the arm library's `nm -u` names none of the 13 stdio / heap /
syscall symbols; its `pdshim.o`'s `S` is 77456 bytes, below 100000; the classes fit the arm pools; the pool check's
self-test, 14 cases), ending `extlib: 9 passed, 0 failed`. A `printf` call planted in the shim's
`-DPDSHIM_NO_STDIO` formatter path fails it with `FAIL extlib: the arm library references printf (its objects:
pdshim.o )`. `tests_run` runs it before `validate check` in the same build dir, so the rows reuse its libraries.
`test_pdshim_fmt.c`, `ext_pool_check.sh` and `ext_pool_main.inc` moved to `externals/` (`git mv`; the include
became `"shim/pdshim.c"`), and `cyclone_ext` calls `externals/ext_pool_check.sh`; `extlib_run`, the `extlib` tier,
its call in `full`, `EXT_CORE_DESCRIPTORS` and `EXTLIB_PROBES` left `ci/run.sh` (`extlib_audible` stays:
`cyclone_ext` uses it). The pdlang-cyclone repo's `tests/arm-pools-known.txt` names the new path, and
`ci/cyclone.pin` moved to its tree; `cyclone-ext` passes. covdiff of the base's leg compiles (the 4 patches native
and wasm32, the thumbv7em and native `-emit-header` compiles, with the instrumented pdlang) against the `pextlib_*`
rows lists the 12 lines step 4 named and no other: the leg ran no compile the suite does not. The line numbers
below are those of the tree before the step.

Facts (the tree after step 4):
- `ci/run.sh:905-1001` `extlib_run`, its call in `full` `:302`, the `extlib` tier `:1005-1014`; `:912-952`:
  classes vs descriptors, the three builds (4 `ok` lines each), `harness/test_pdshim_fmt.c`, the arm library's
  `nm -u` (no `vsnprintf` ... `fopen`) and `pdshim.o`'s `S` below 100000 bytes, `harness/ext_pool_check.sh` and
  `--self-test`; `:954-999` the patches, which step 4's `EXT_LIB` rows judge.
- `tests/rules.mk` builds the three libraries already (`EXT_LIBS`, `$BUILD/extlib/<target>/libpdlang_ext.a`, with
  `classes.txt` and `obj/pdshim.o` beside each): `make -C tests extlib` can check those.
- `ci/run.sh:1094`: the `cyclone_ext` tier calls `ext_pool_check.sh --classes`; `harness/ext_pool_main.inc` is its
  generated host's include.
- `ci/run.sh:736-739`: the tests leg's self-tests.

Work: `tests/tools/extlib.sh` and `make -C tests extlib` (the checks above), run by `tests_run`;
`test_pdshim_fmt.c`, `ext_pool_check.sh` and `ext_pool_main.inc` move to `externals/` (`git mv`; `cyclone_ext`
follows); `extlib_run`, the `extlib` tier and the leg's call go.

Owned files: `ci/run.sh`, `ci/README.md`, `tests/tools/extlib.sh` (new), `tests/Makefile`,
`externals/test_pdshim_fmt.c`, `externals/ext_pool_check.sh`, `externals/ext_pool_main.inc` (moved),
`docs/DESIGN-externals.md`, `tests/README.md`.

Definition of Done:
1. `make -C tests extlib` passes in the image and fails on a planted `printf` call in the arm shim (shown,
   reverted).
2. `grep -n 'extlib_run' ci/run.sh` finds nothing; `ci/run.sh cyclone-ext` still runs the pool check from its new
   path (its log line).
3. `make -C tests check ROWS='pextlib_*'` passes.
4. covdiff: the leg ran no compile the suite does not (step 4's rows): no line but the 12 step 4 named (the
   `--noise-seed=` and `-o <dir>/` driver paths).
5. `gate worker` passes.

### Steps 6 and 7: inexact-single and inexact-host (the inexact probes) -- built

Step 6 built: the 7 probes are `tests/patches/inexact/pinx_*.pd` (copies, `cmp`-equal, of the leg's, which keeps
them for the `fmath=host` specs; their `.spec` stays with the leg), 14 libpd / pdlang rows vs libpd in
`tests/cases/inexact.mk`, `exact` and `trace` but `pinx_exp` and `pinx_sin`, whose libpd renders come from glibc's
libmvec (`_ZGVbN2v_exp`, `_ZGVbN4v_sinf`, libpd.a's `-ffast-math` vector loops) and are held at their measured SNR
less 0.1 dB (142.88, 149.02; four `deviations.tsv` lines). The argument `INEXACT.<patch> := fprecision=single
<limit>...` (`tests/tools/cases.py` `INEXACT_SPECS`, `inexact_specs`, `inexact_rows`) derives `<row>-fsingle` from each
libpd / pdlang row: the build with `-fprecision=single` (`tools/render.sh`'s `FPRECISION`, `rules.mk`'s
`%-libpd-fsingle.out` / `%-pdlang-fsingle.out`), judged against `<row>.out` by the new check `tol`, each limit
`ch<N>:<measure>=<value>`; the values are `limits.tsv`'s `single:` lines on probes.tsv's per-channel measures
(`pinx_ftom`'s tone the looser of `ftom~` and `mtof~`, 0.003 cents). `tests/checks/_tol.py` holds tolerance.py's
measures, and `harness/test_inexact.py` holds each to tolerance.compare's value on synthetic renders. `make validate`
counts `14 inexact-build rows from 7 arguments`; `ROWS='pinx_*'` passes 42 checks of 28 rows, each `tol` with the
leg's values to the digit (e.g. `pinx_mtof` 0.000119 cents, relative 4.34e-7; `pinx_exp` and `pinx_sin` render the
same under the flag). The error of each `-fsingle` render times 10 (as `--err-scale 10` scales the leg's) fails `tol`
on every row (5 probes), and 10 binary32 ulps planted on every sample fail the two whose renders do not move; the
pitch limits are 12.6x and 18x their probes' worst, so `max_cents` alone holds at 10x (the channel beside it fails). `leg.py` runs no probe row under
`pdlang+fprecision=single` and `libpd+fprecision=single` (`probes_in_suite`, `probe_rows`; `test_leg.py` holds both
and the copies), and `--gate` passes both on their library (28 and 31 rows) and FascinationMachine (5) rows. covdiff
of the base's leg on its probes under both specs (the branch's instrumented pdlang) against the suite's `pinx_*` rows
lists one compiler line, `crates/pdlang-control/src/control/host.rs`'s `without_unexposed_recvs` return for every
receive exposed, which the leg's `--host-receive-all` compiles take and these rows (no host events) do not (every
suite row with an `.events` file builds so), and the driver's two lines for an `-o` with a directory part, as step 4
found. `limits.tsv` keeps its `single:` probe kernels: the `fprecision=single+fmath=host` specs judge the probes by
the `host:` and `single:` families both until step 7, and the `harness/testdata/precision*/` probes took them until step 11 deleted them.

Step 6 brings the 7 probes into `tests/patches/inexact/` with the `tol` check (tolerance.py's measures copied
into `tests/checks/`, `harness/inexact/tolerance.py:267`, `:342`) and the `-fsingle` derived rows
(`INEXACT.<patch> := fprecision=single`, libpd and pdlang mode), limits from `harness/inexact/limits.tsv`'s
`single:` lines written in `cases/inexact.mk`; `leg.py` stops running the probes under the single-only specs.
Owned: `tests/checks/tol` (new), `tests/checks/_tol.py` (new), `tests/tools/cases.py`, `tests/tools/validate.py`,
`tests/tools/render.sh`, `tests/rules.mk`, `tests/cases/inexact.mk` (new), `tests/patches/inexact/` (new),
`harness/inexact/leg.py`, `harness/testdata/inexact/probes.tsv`, `tests/README.md`. DoD: `ROWS='pinx_*'` passes;
`tol` fails on the leg's negative control (`--err-scale` turned into a planted render, shown); `leg.py --gate`
under `pdlang+fprecision=single` runs library and FM rows only and passes; covdiff 0 or explained; `gate worker`.

Step 7 adds `OWL_HOSTMATH` (the map from `inexact_map`, `ci/run.sh:1237-1244`) and the `-fmathowl` /
`-fsingleowl` rows (`host:` limits), and removes the probe rows and `probes.tsv` from `leg.py`. Owned: as step 6
plus `ci/run.sh`. DoD: `ROWS='pinx_*-fmathowl pinx_*-fsingleowl'` passes with the map, and a `-fmathowl` row fails
with a message naming `OWL_HOSTMATH` without it; `leg.py` has no probe rows; covdiff 0 or explained; `gate worker`.

Step 7 built: `INEXACT_SPECS` holds `fmath=host` (`-fmathowl`, in libpd, pdlang and hvcc mode, also judged by
`nolibm`) and `fprecision=single+fmath=host` (`-fsingleowl`, libpd and pdlang), `INEXACT_MODES` each spec's modes;
`rules.mk`'s `owl_render` links `OWL_HOSTMATH` through `render.sh`'s `FMATH_HOST` (with `FPRECISION=single` for
`-fsingleowl`), and unset writes an empty render whose `.log` names the variable, which `tol` quotes (`no render:
OWL_HOSTMATH is unset ...`). The probes gained 7 `-hvcc` rows (the leg judged them under `hvcc+fmath=host` against
hvcc mode's default build), each exact vs hvcc's C; hvcc's expr parser refuses `\$v1`, so `pinx_pow` and `pinx_sin`
have it unescaped (Pd reads both), and `pinx_sin`'s wasm32 row is judged against hvcc's emcc build (`WASM_GOLDEN`:
wasi-libc's `sinf`, an ulp from glibc's). The limits are `limits.tsv`'s `host:` lines on each channel's measures,
which are also the looser under both flags. `ROWS='pinx_*'` passes 133 checks of 84 rows (49 inexact builds), each
`tol` with the leg's values to the digit (e.g. `pinx_mtof-pdlang-fmathowl` 0.00962 cents, `pinx_ftom-hvcc-fmathowl`
0.0325); each new row's error times 10 fails `tol` (35 of 35; the cents alone hold at 10x, the channel beside them
fails). `tests_run` builds the map with `inexact_map` and passes it, or says it cannot. `leg.py --gate` runs library
and FM rows only (`pdlang+fmath=host` 17 + 5, `hvcc+fmath=host` 18 + 5, `libpd+fprecision=single+fmath=host` 30 +
5 PASS); `probes.tsv` and the probe patches left `harness/testdata/inexact/`, and `test_leg.py` holds the probes as
suite rows under every gated spec. covdiff of the base's leg on its probes under the five `fmath=host` specs against
the suite's `pinx_*` rows lists 6 lines, the lexer's and `pdtree.rs`'s escaped-dollar path (`esc_flag`,
`escaped_dollars`) that `pinx_pow`'s and `pinx_sin`'s `\$v1` took; with the `p285b_expr2in` rows (an escaped `\$v1`
in an `expr~`) beside them it is 0.

## 6. Behaviour coverage (acceptance point 2)

`make -C tests coverage-behaviour` (`tests/Makefile:88-92`, `tests/tools/coverage.py:222-233` `behaviour`) is a
static reading, no build: the cells are, for each in-scope vanilla object (the tsv's created rows less the
Excluded and Deferred tables, an alias counted as its target), one cell per method of its first inlet as Pd's
source adds them (`class_addmethod` / `class_addfloat` / ... and `CLASS_MAINSIGNALIN`, `A_CANT` left out,
`coverage.py:83-105`) plus one per further inlet (`cells_of`). The object `pd` has none (`NO_CELLS`): the class of
that name is `m_glob.c`'s receiver of Pd's own messages (`dsp`, `quit`, `menunew`, ...), which no box is, and a
`[pd ...]` box's inlets are its sub-patch's `inlet` boxes. A box is the two-word object `<atom0> <atom1>` when the
in-scope objects hold that name (`list append 1`, `text get t`: Pd's class is named by both words), else
`<atom0>` (`box_object`), as a connection's destination and as its source. A row covers a cell when its patch's
top-level canvas has a connection into that inlet delivering that method (a message box's first atom; `signal`
from a `~` name; `float` from any other object), counting only libpd and pdlang rows with a check other than
`refused` and `compiles` (`BUILD_ONLY`): those two judge that the patch builds, not what it does, so the vanilla
inventory's rows (section 2) add nothing. `coverage.py --self-test` holds a made-up tree for each of the three rules.
The reading takes under a second; on this tree it reads 338 of 791 cells of 210 objects, 42.7% (before the three
rules: 268 of 833 cells of 211 objects, 32.2%; the two-word rule alone 339 of 833, 40.7%; dropping `pd` alone 267
of 791, 33.8%; the `compiles` rule alone moves nothing, as no row has that check yet).

80% of 791 is 633 cells, 295 more. Where the 453 missing cells are: 115 are GUI first-inlet methods (7 of the IEM
GUIs; 49 of them editor methods: `click`, `dialog`, `motion`, `pos`, `delta`, `label_font`, ...), 280 other
first-inlet methods of 141 objects (most common `float` 55, `bang` 42, `list` 30, `set` 25, `clear` 14), 58 further
inlets of 48 objects. 61 objects have no covered cell (the control binops `&`, `<`, `>>`, ..., the filters `rpole~`,
`rzero~`, `cpole~`, `czero~`, the MIDI objects, `max`, `min`, `sqrt~`, `abs~`, `inlet`, `outlet`, `receive`, ...).

What raises the reading most, each measured alone on the fixed reading by a what-if over `coverage.py`'s own
functions (a family's rows counted as pd-mode rows: every patch of the family with a row whose checks judge
behaviour, in any mode, that no libpd or pdlang row reads today; each such patch costs a libpd golden render, paid
once through the golden cache):

| Rank | Family or row kind | Cells gained alone | Golden renders (patches) | Cells per render |
|---|---|---|---|---|
| 1 | Message-box rows per object (hypothetical: one patch per object, a message box per missing first-inlet method, judged by the object's output vs libpd): the non-GUI objects | up to 228 (of 280: 14 are editor methods, 38 are `array`, `inlet`, `outlet`, `receive`'s, below) | about 1 per object, 141 | ~1.6 |
| 1b | Wires into the 58 missing further inlets (48 objects; in the same patches as row 1 where the object has one) | 58 | at most 48 | ~1.2 |
| 2 | A GUI message family: message boxes into each GUI's first inlet (`set`, `send`, `receive`, `range`, `log`, `nonzero`, `number`, `steady`, `flashtime`, ...), judged by what the GUI outputs vs libpd | up to 66 (of 115; the rest are editor methods) | about 7, one per GUI | ~9 |
| 3 | `-libpd` / `-pdlang` rows on `hvfctl` (the control binops, comparisons, `list` objects, `makenote`, `metro`, `timer`, ...) | 95 | 1749 | 0.05 |
| 4 | the same on `hvscope` (binops, the filters, the MIDI outputs, `sqrt~`, `rsqrt~`, `abs~`) | 39 | 212 | 0.18 |
| 5 | the same on `ctlvec` | 38 | 102 | 0.37 |
| 6 | the same on `ctlprobe` | 35 | 154 | 0.23 |
| 7 | the same on `hvfsig` (`rpole~`, `rzero~`, `cpole~`, `czero~`, `hip~`, `vcf~`, `samphold~`, ...) | 32 | 1181 | 0.03 |
| 8 | the same on `hvfmidi` / `hvmidi` (the seven MIDI outputs) | 17 / 15 | 405 / 41 | 0.04 / 0.37 |
| 9 | the same on `hvctl`, `hvparam`, `hostabi`, `hvhilbert`, `hvcyclone`, `hvfpar` | 7, 6, 3, 1, 1, 1 | 149, 45, 3, 1, 26, 70 | |

The families overlap: all of them together (4204 patches) reach 485 of 791, 61.3%, and taken by cells per render
`hostabi`, `hvhilbert`, `ctlvec`, `hvmidi` and `hvscope` reach 416 (52.6%) with 359 patches, while `hvfctl` and
`hvfsig` add 55 more for 2930. So the pd-mode rows on today's patches stop near 61%, and the rest of the way is
message-box rows: after the families at 0.1 cells per render or more (`ctlprobe`, `ctlvec`, `hostabi`, `hvhilbert`,
`hvmidi`, `hvparam`, `hvscope`: 558 patches, 425 cells, 53.7%), per-object message patches of 81 objects
(editor methods and the objects below left out) reach 633, 80.0%; per-object message patches alone, without any
family, reach it with 93 objects (690 cells are within such patches' reach). The cheapest order is therefore the
GUI family and per-object message families first (a few new patches each, ranked by the object's missing cells: the
GUIs, `text define`, `fexpr~`,
the filters' `set` / `clear`, `bp~`, `hip~`, `vcf~`, `metro`, `timer`, ...), then the cheap pd-mode families. Two
kinds of cell no box inlet delivers, so no row of this reading can cover them: `array`'s 27 (`g_array.c`'s garray
class, reached by a send to the array's name: `; name sinesum ...`) and `inlet` / `outlet` / `receive`'s 19
(reached through the parent's `[pd ...]` box or a send); counting them needs the reading to follow a send or a
sub-patch boundary, or the scope to drop them.

### Message-box rows built: the `covmsg` family

Rank 1's first family is `tests/cases/covmsg.mk` (patches `tests/patches/covmsg/pcmsg_*.pd`, 16 patches, 32 rows,
each `-libpd` / `-pdlang` with `exact` and `trace` against libpd). With it the reading is 437 of 791 cells, 55.2%
(96 cells over 16 golden renders, 6.0 cells per render):

| Objects | Cells covered | Patch |
|---|---|---|
| `&` `&&` `\|` `\|\|` `<<` `>>` | `0:bang` `0:float` `1:*` each (18) | `pcmsg_a_bitlog` |
| `<` `<=` `>`; `>=` `==` `!=` | `0:bang` `0:float` `1:*`; `0:bang` `1:*` (15) | `pcmsg_b_cmp` |
| `%` `*` `atan2` `div` `mod` `pow`; `+` `-` `/` | `0:bang` `1:*`; `0:bang` (15) | `pcmsg_c_arith` |
| `max` `min` | `0:bang` `0:float` `1:*` (6) | `pcmsg_d_minmax` |
| `random` | `0:bang` `1:*` (2) | `pcmsg_e_random` |
| `-~` `/~` `max~` `min~` `pow~` | `0:float` (5) | `pcmsg_f_sigbin` |
| `abs~`, `sqrt~` | `0:signal` (2) | `pcmsg_h_abs`, `pcmsg_j_sqrt` |
| `rpole~` `rzero~` `rzero_rev~` | `0:clear` `0:float` `0:signal` `1:*` (12) | `pcmsg_m` / `n` / `o` |
| `cpole~` `czero~` `czero_rev~` | `0:clear` `0:float` `0:signal` `1:*` `2:*` `3:*` (18) | `pcmsg_p` / `q` / `r` |
| `bp~`; `vcf~` | `0:clear`; `0:clear` `2:*` (3) | `pcmsg_t_bp`, `pcmsg_u_vcf` |

The candidate cells left out, with their cause: a float into the main inlet of `log~` `cos~` `dbtopow~` `dbtorms~`
`exp~` `ftom~` `mtof~` `powtodb~` `rmstodb~` `wrap~` `tabread~` `tabread4~` `sqrt~` `rsqrt~` `abs~`, `lop~`'s `clear`,
`hip~`'s `clear` / `float` / `ft1` / right inlet, `biquad~`'s `clear` / `list` / `set` and `bp~`'s q inlet are refused
in both pd modes (a message edge into a signal-only object); `slop~`'s `set` is refused by name; the filters' `set`,
`samphold~`'s `set` / `reset` and the `ftN` methods of `bp~` / `vcf~` compile but are ignored (their output differs
from libpd, so no row holds them); `rsqrt~`'s `signal` differs from libpd by about 1 ulp; `max`'s `anything` makes Pd
post `no method`, which would enter the trace.

### Message-box rows built: the `covctl` family

Rank 1's second family is `tests/cases/covctl.mk` (patches `tests/patches/covctl/pcctl_*.pd`, 17 patches, 34 rows,
each `-libpd` / `-pdlang` with `exact` and `trace` against libpd; `pcctl_f_log` is driven by host events,
`pcctl_f_log.events`, as a `loadbang` + `delay` patch is folded by the static schedule and never reaches the run-time
queue). With it the reading is 482 of 791 cells, 60.9% (45 cells over 17 golden renders):

| Objects | Cells covered |
|---|---|
| `list store` | `delete` `get` `insert` `list` `prepend` `send` `set` |
| `bang`; `print`; `symbol` | `anything` `bang` `list` `symbol`; `bang`; `bang` |
| `int`; `change`; `makefilename`; `spigot`; `until` | `bang`; `set`; `bang`; `anything` `list`; `bang2` (right inlet) |
| `delay` `metro` `timer`; `pipe`; `line` | `bang` each; `list`; `1:*` |
| `line~`; `snapshot~`; `vsnapshot~`; `print~`; `threshold~` | `stop`; `bang` `set`; `bang`; `bang`; `1:*` |
| `makenote`; `stripnote` | `1:*` `2:*`; `1:*` |
| `text define`; `text sequence`; `text insert`; `text fromlist`; `text search` | `bang`; `list`; `2:*`; `1:*`; `list` |
| `array define`; `array set` | `bang`; `list` |
| `list`; `list append`; `list prepend`; `expr` | `1:*`; `list`; `list`; `list` |
| `log` (no argument) | a bang into its left inlet on the run-time queue (`qsim.rs`'s stateful binop arm) |

The candidate cells left out, with their cause. Refused in both pd modes: `value`'s `send` / `symbol2`, `float`'s
`send` / `symbol`, `int`'s `send`, `text define`'s `sort` / `send`, `text sequence`'s `auto` and name inlet, `text
set`'s field inlet, `array define`'s `send`, `array get`'s onset inlet, `poly`'s `resize`, `fexpr~`'s `set` /
`clear` / `start` / `stop`, the `set` of `tabplay~` / `tabosc4~` / `tabsend~`, `tabosc4~`'s `ft1`, `noise~`'s `seed`.
The refusal text for `float` / `int` says vanilla Pd has no such method, which Pd 0.56 has (`x_connective.c`
`pdint_send`, `pdfloat_send`, `pdfloat_symbol`). Differing from libpd (one backlog item each): `threshold~`'s `set` /
`ft1` and `osc~` / `phasor~`'s `ft1` (ignored, as the filters' `set`).

### Control methods built: the `ctlmeth` family

`tests/cases/ctlmeth.mk` (patches `tests/patches/ctlmeth/pcmeth_*.pd`, 7 patches, 14 rows, each `-libpd` /
`-pdlang` with `exact` and `trace` against libpd) holds the control methods the pd modes now dispatch by Pd's class
tables: `line~`'s ramp-time inlet (`d_ctl.c:164-178`: used by the next float into the left inlet only) at load and
from a `delay` on the static schedule (`pcmeth_a_lineload`, `pcmeth_b_linedel`) and from a `metro` on the run-time
queue (`pcmeth_c_linequeue`), each with a second float and no new time (a jump); a further inlet's method sent by
name into the left inlet, `ft1` into `delay` / `metro` / `line` and `bang2` into `timer`, on the queue
(`pcmeth_d_timers`) and the timed path (`pcmeth_g_timed`); `makenote`'s `stop` (both note-offs now, newest first)
and `clear` with two notes pending on the timed path (`pcmeth_e_makenote`) and `clear` on the queue
(`pcmeth_h_mkqueue`). With it the reading is 489 of 791 cells, 61.8% (482 before):

| Objects | Cells covered |
|---|---|
| `line~` | `1:float` (the ramp-time inlet) |
| `delay`; `metro`; `line` | `ft1` each (into the left inlet) |
| `timer` | `bang2` (into the left inlet) |
| `makenote` | `stop` `clear` |

Left out: `makenote`'s `stop` on the run-time queue with more than one note pending (its pipe's `flush` walks the
queue pool's slots, not Pd's newest-first hang list) or fed by a `metro` (the queue cannot bound a flushed `pipe`
fed by a `metro`, as for a user `pipe`); the static schedule refuses a symbol message (`[ft1 20(`) by its own rule,
so a `delay` fed one builds on the timed path or the queue.

### Message-box rows built: the `covgui` family

Rank 2 is `tests/cases/covgui.mk` (patches `tests/patches/covgui/pcgui_*.pd`, 7 patches, 14 rows, each `-libpd` /
`-pdlang` with `exact` and `trace` against libpd), the IEM GUIs' own non-editor methods, lowered in the pd modes by
`crates/pdlang-control/src/control/desugar/iemmeth.rs`: a message box per method wired into the GUI, at load and
from a `delay`, each followed by floats or bangs into a `[print]`, and a `[print]` behind a `receive` of each send
name a `send` method sets. Every patch but `pcgui_b_vsl` holds a symbol message in a patch with a `delay`, which the
static schedule refuses, so its `delay` is also fed by `[r pin]` and its `.events` file bangs `pin` at frame 1280:
the patch then builds on the run-time queue (the delay chain runs a second time from that event). With the
`ctlmeth` family the reading is 520 of 791 cells, 65.7% (31 cells over 7 golden renders):

| Class (its boxes) | Cells covered |
|---|---|
| `hsl` (`hsl`, `vsl`) | `bang` `float` `init` `lin` `loadbang` `log` `range` `receive` `send` `set` `steady` |
| `tgl` | `bang` `float` `init` `loadbang` `nonzero` `receive` `send` `set` |
| `hradio` (`hradio`, `vradio`, `hdl`, `vdl`) | `bang` `double_change` `float` `init` `loadbang` `number` `receive` `send` `set` `single_change` |
| `nbx` | `bang` `float` `init` `lin` `list` `loadbang` `log_height` `receive` `send` `set` |
| `bng` | `bang` `flashtime` `float` `init` `list` `loadbang` `receive` `send` |

Elsewhere: `nbx`'s `range` and `log`, and the `click` / `motion` pdlang lowers, are `covclick.mk`'s rows (`bng`,
`tgl`, `nbx`; a `vu`'s `ft1`). Refused by name and so not in a row, though their cells are covered by another box of the class: `hdl`'s /
`vdl`'s `number` (the cells a dial's floats are clipped to), `hradio`'s / `vradio`'s `single_change` /
`double_change` (vanilla Pd posts "radio: no method for ..."; the cells are covered by the `hdl` row, where Pd
takes them), `init` at load when it changes the init flag, `loadbang` after an `init` that changes it or on a `tgl`
saved with its init flag, a `tgl`'s `set` / `nonzero` with its init flag set, and a `send` / `receive` name equal to
the box's other name or received by another box. The editor methods (`click`, `motion`, `dialog`, `color`,
`label*`, `pos`, `delta`, `size`, `zoom`, `orientation`) have no cell here.

### MIDI output rows built: the `pdmidi` family

`tests/cases/pdmidi.mk` (patches `tests/patches/pdmidi/pmido_*.pd`, 9 patches, 18 rows, each `-libpd` / `-pdlang`)
judges the seven MIDI output classes against a MIDI oracle, `tests/oracle/libpd_midi.c` (`golden/libpd-midi/`, the
`HOST_MIDI` argument, `tests/README.md`): libpd's MIDI output hooks (`src/s_libpdmidi.c` at f009fd8d) print each
message Pd sends as the trace line `tests/host.c --sends` prints for pdlang's host send of it, the send of hvcc's
abstraction the pd modes lower the class through. Each patch sends from its loadbang and from a `delay` an
`[r pin]` starts (its `.events` file bangs `pin`), so the later sends run on the run-time queue. With integer values
in MIDI's ranges the sends equal Pd's (`exact` and `trace`: `pmido_note`, `pmido_ctl`, `pmido_poly`, `pmido_two`);
`midiout`'s rows compare each byte with its port (`trace`: the pd modes send `<byte> <port>` per byte, as the oracle
prints libpd's midibyte hook; `pmido_port` covers the port's argument and inlet shapes and a skipped symbol atom). The
pd modes expand each class to their own copy of hvcc's abstraction with Pd's rule (`tests/cases/pdmidi.mk`'s header),
so the rows of lists and of values out of range are `exact` and `trace` rows too: a list into `midiout` is three byte
lines, as Pd sends it (`pmido_rawlist`); a fractional or out-of-range value is truncated and clamped as Pd does
(`pmido_clip`: noteout 60.7 / velocity 200 sends `60 127 0`; ctlout -5, bendout 9000, pgmout 200, touchout 3.5,
polytouchout -1, midiout 300 likewise); `pmido_trunc` adds negative fractions, each range's ends and a value past
them, and channels past 65536. The reading when the family was built was 538 of 791 cells, 68.0% (18 cells over 7
golden renders): `noteout`, `ctlout`, `polytouchout` `0:float` `1:*` `2:*`; `bendout`, `pgmout`, `touchout`
`0:float` `1:*`; `midiout` `0:float` `0:list` `1:*`. Left out: none of the classes' cells.

## 7. What is left for acceptance point 4

Acceptance point 4 is done when the task probes and per-leg checkers are gone from `ci/run.sh` and `harness/`; the
corpus, Patch Library and FascinationMachine end-to-end runs may stay. A migrated patch brings only its `.pd` and
`.events` files into `tests/patches/<family>/`, its settings row arguments (`RECEIVE_ALL`, `EXT_PATH`, `WASM_GOLDEN`,
`FMATH_HOST`, `HOST_BLOCKS`) or golden-path qualifiers, never a marker file; a `mkprobe` `.spec` or a generator stays
with the leg outside `tests/`. This section is the census of what is left with sections 5's steps 1-7 built, the
steps that move or delete it (step 8 onward), and the end state.

How the census was made: a script reads every tracked line of the tree and, for each `harness/` file (a few groups:
`forms/forms*.py`, the per-object form tables, `forms/probes/`, `variant-specs/logs/`, deleted since with Q2:
`git show 8549208c:harness/variant-specs/`) and each entry of
`harness/testdata/`, lists the lines that name it (`testdata/<entry>`, a glob such as `testdata/*/probes/*.pd`
matched against the entries' files, a path joined in Python, a script's path or basename, a Python `import`). Each
line is classed by where it is: inside a function `full` calls (the leg), `quick` (a self-test line there is
`self-test`), a tier outside `full`, `crates/` or `src/` code (`cargo test`, a `quick` leg), `tests/` / `examples/`
(the tests and example legs), a tool (`ci/where.py`, `research/`), or a document (a `.md` file, a comment, a
docstring, a baseline's row key). A reader that is itself a `harness/` file passes on its own class (a script only
its self-test runs passes on `tool`); a file inside a `harness/testdata/` entry reads only when a line names that
file, so a runner or log left in an entry whose events or probes a leg reads reads nothing. Each item's group is its
best class: `full` > `quick` > `self-test` > tier > tool > doc > none. The script and its output are the evidence of
this section (the Worker's evidence dir: `census.py`, `census.out`). The totals below and the tables of 7.1-7.3 are
the reading at the tree of step 7, before steps 8-23 moved or deleted most of what they count; the reading at
acceptance is 7.7's. Its totals at that tree:

- `harness/` outside `testdata/`: 232 items: 59 read by a leg of `full`, 2 by `quick` itself (`check_layers.py`,
  `forms/probes/` through the unit tests), 32 by a self-test only (the 20 self-tests `quick` runs and the 12 tools and tier runners they test), 4 by a
  tier outside `full` only, 128 by documents only, 7 by nothing.
- `harness/testdata/`: 206 entries (201 directories, 5 files): 42 read by a leg of `full`, 55 by unit tests
  (`cargo test`), 4 by a self-test, 4 by a tier outside `full` (`model`), 101 by nothing but `irdiff_mode.sh`'s probe
  glob (`harness/irdiff_mode.sh:339`, the `--sel` / `--all` row list) and documents. 188 entries are named literally
  by a file outside `harness/testdata/` (`git grep -q testdata/<entry> -- ':!harness/testdata'`), 18 by none, all 18
  in the last group.
- `harness/corpus.txt`: 368 lines, 275 entries: 92 suite patches (`tests/patches/vanobj/`), 172
  `harness/testdata/<entry>/` probes, 10 hvcc verbatim tests, `@anchors`. `harness/corpus-negative.txt`: 65 lines, 28
  entries.

### 7.1 `ci/run.sh`: the tiers and legs section 1 does not mark moved

| Tier or leg (`ci/run.sh`) | What it reads | Class | What the suite lacks to take it over |
|---|---|---|---|
| `quick` (`:183-243`): fmt, clippy, `cargo test`, the pdtree corpus driver, the layering guard, the self-tests (`:197-241`), `vanilla.py --render-check` (`:239-240`) | the tree; `harness/test_*.py`, `harness/inexact/test_leg.py`, `check_march_cpus.sh --self-test` | stays: unit tests and the self-tests of runners that stay; `test_control_model.py` (`:205-206`) leaves with the `model` tier (step 12), and `test_control_vectors.py` (`:203-204`) keeps only the parts of `control_vectors.py` that `fm_report.py:40` and `bench_pd.py:382` (now the loop repo's `pdlang-tools/bench/bench_pd.py`) import | none |
| the legs of `full` (`:283-300`) | section 1's table | stay: end-to-end (section 1, section 4) | none |
| `bench` (`:306-317`) | `bench_pd.py`, `bench_fm.py` on a release build (moved since to the loop repo's `pdlang-tools/bench/`, Q1) | a measurement (G4), no probe and no verdict | a question (7.4, Q1), decided: the scripts moved, the tier runs them |
| `sweep` (`:323-345`) | `harness/corpus.txt`, all geometries | the corpus, end-to-end: may stay | none |
| `sweep-neg` (`:351-373`) | `harness/corpus-negative.txt` (65 lines; also `harness/pdcheck.py:38`'s default corpora, so `full`'s pdcheck compiles its patches) | a per-leg checker: task-probe variants (`<orig> => <variant>`, `expect=fail`) that the sweep's SNR bar must reject, run by no gate | nothing for pdlang's output; the bar it tests is the sweep's own (a question, Q3) |
| `model` (`:619-709`) | `delay_model.py`, `control_model.py`, `control_timed_model.py` vs hvcc native + emcc; hvcc's `test-delwrite`, `test-line`, `test-phasor-*`; the probes `crates/pdlang-control/testdata/timedmodel-cycle44/probes/` (`:679`) and `judge-probes-cycle44/45/46` (`:686-689`) | a per-leg checker (a Python spec of hvcc, judged against hvcc) with task probes; no pdlang build | nothing: 7 of its 8 positive probes are `ctlprobe-*-hvcc` rows judged against hvcc's own C (`tests/cases/ctlprobe.mk:161-304`), `t4_loadbang_subpatch_depth` is not; the negative probe `n1` tests the model |
| `ctlvec` (`:1065-1083`) | `control_vectors.py` over hvcc's `tests/test_control.py`, hvcc's side only (hvcc's C vs the checkout's `<patch>.golden.txt`) | a per-leg checker of hvcc itself, report-only | nothing: `tests/cases/ctlvec.mk` holds the vectors as 106 `-hvcc` rows vs hvcc's C, a golden kept only when two renders agree |
| `variants` (`:577-595`) | `variants.py` on `harness/variant-specs/*.py` (6 specs, 2 logs; deleted since with the tier, `git show 8549208c:harness/variants.py`) | a tool: Pd-equivalent edits that pin a pd-mode cause, FAILS only when an edit is not Pd-equivalent | a question (Q2), decided: deleted |
| `fm`, `plib`, `pdref`, `plibpd` (`:1089-1105`, `:1167-1185`, `:1141-1160`, `:555-573`) | FascinationMachine, the OWL library, the corpus, the gated library patches | report-only end-to-end runs: may stay | none |
| `pdref-gate`, `plibpd-gate`, `fmpd-gate`, `plib-gate`, `fm-gate`, `tests`, `example`, `inexact-gate`, `pdcheck` | a cargo build and one leg of `full` (`pdcheck` and `plib-gate` also their runner's self-test) | wrappers of `full`'s legs: stay | none |
| `inexact` (`:1306-1325`) | `harness/inexact/leg.py`; with `--rows FILE` (`leg.py:678`) the kernel-limit mode, used only for the probes of `harness/testdata/precision`, `precision-ctl`, `precision-dsp` (judged by hand, `leg.py` docstring :35) | the report form of the gated leg: the library and FM rows may stay; the `--rows` probe mode and those probes are task probes | nothing the suite needs for the gated specs (steps 6-7); the 3 probe dirs are no gate's (step 11) |
| `cyclone-ext` (`:937-1061`, with `pd_leg_check` `:781-817`, `pd_leg_run` `:832-868`, `extlib_audible` `:875-887`) | the pdlang-cyclone repo (`PDLANG_CYCLONE_SRC`): its `make check`, its `tests/signal` rows through `harness/ext_signal_check.py` (`:996-998`), its `tests/pd` rows through `pd_leg_run` vs libpd with the external's C linked into the oracle (`PDLANG_EXT_SETUPS`), its `tests/lib` patches native vs wasm32 | per-leg checkers (`pd_leg_run`, `pd_leg_check`, `ext_signal_check.py`) over another repo's probes | the shim-hosted reference of `ext_signal_check.py` (Q4); rows whose patches and goldens live in another repo and a libpd golden with an external's C linked into the oracle are built (step 14: the location variables, `ORACLE_C`) |

### 7.2 `harness/` outside `testdata/`

| Group | Items | What reads them (first reader) | Class | What the suite lacks |
|---|---|---|---|---|
| runners of `full`'s end-to-end legs | `sweep.py` (`ci/run.sh:273`), `pdcheck.py` (`:386`), `pdref.py` (`:421`), `pdref_baseline.py` (`:428`), `plibpd.py` (`:473`), `fmpd.py` (`:518`), `fm_report.py` (`:1126`), `plib/plib_report.py` (`:1198`), `plib/inventory.py` (`plib_report.py:97`), `inexact/leg.py` (`:1279`), `inexact/tolerance.py` (`leg.py:82`), `inexact/build_owl_hostmath.sh` (`:1241`) | the legs | end-to-end runs: stay | none |
| their libraries, shims and drivers | `harness.py`, `emcc_oracle.py`, `refcache.py`, `control_vectors.py`, `param_vectors.py`, `midi_vectors.py` (imported by `fm_report.py:40-42`, `sweep.py:202`), the C shims and drivers (`pdlang_*_shim*.c`, `render_driver.c`, `pd_io_driver.c` `plibpd.py:94`, `pd_render_driver.c`, `param_hv_main.c`, `midi_*hv_main.c`), `inexact/*.c`, `inexact/owl_hostmath.h` | the runners | parts of the end-to-end runs: stay | none |
| inputs of `full`'s legs | `corpus.txt`, `corpus-negative.txt` (`pdcheck.py:38`), `plib/gate-patches.txt`, `plib/main-files.txt`, `midi_test_events.txt`, `inexact/limits.tsv`, the baselines the legs read (`pdref-pd.json` `:395`, `pdref-held-<mode>.json` `:398`, `deviations-pdlang.txt` `:426`, `plibpd-<mode>.json` `:469`, `fmpd-<mode>.json` `:514`, `plibpd-` / `fmpd-deviations-pdlang.txt` by name, `plibpd.py:693`, `fmpd.py:194`) | the runners | the corpus and its baselines: stay | none |
| read by the tests and example legs | `forms/vanilla.py`, `forms/pd_classes.c`, `forms/vanilla-0.56-5.tsv` (`tests/tools/validate.py:622`, `pdtree.rs:2135`), `hvcc_scope.py` (`validate.py:571`), `pd_src.sh` (`tests/Makefile:71`), `gen_objects.py` (`examples/check_example.py:287`) | the suite and the example | generators of suite rows and docs: stay outside `tests/` (the migration rule) | none |
| `quick` | `check_layers.py` (`:198`), `check_march_cpus.sh` (`:237`), the 20 self-tests `test_*.py` / `test_irdiff_mode.sh` / `inexact/test_leg.py` (`:200-236`; `test_plib.py` is `plib_gate_run`'s, `:1196`) | `quick` | the layering guard, the LLVM-bump check and the runners' self-tests: stay with their runners | none |
| tier runners outside `full` | `delay_model.py`, `control_model.py`, `control_timed_model.py` (`model`), `ext_signal_check.py`, `ext_descgen_driver.c` (`cyclone-ext`), `bench_pd.py`, `bench_fm.py`, `bench_pd_driver.c` (`bench`; now the loop repo's `pdlang-tools/bench/`), `variants.py`, `variant-specs/` (`variants`; deleted, `git show 8549208c:harness/variants.py`) | 7.1's tiers | as their tier: the models go (step 12), the rest by Q1, Q2, Q4 | as 7.1 |
| tools (a document and at most their self-test) | `mkprobe.py`, `blockers.py`, `irdiff_mode.sh`, `aeabi_census.py`, `loop_census.py`, `ext_descgen.py` (the cyclone repo's `make check`), `wasm_candidate.sh`, `pdref-rows.txt` (the `pdref` tier's `--rows` example, `:1138`), `owl/` (9 files: the OWL pedal's dev-test tools, D6) | `AGENTS.md`, the docs | tools: may stay (no probe, no leg) | none |
| documents only, nothing else | `bench.sh`, `bench_driver.c`, `bench_shim.c` (`docs/BENCH.md`; the `bench` tier runs `bench_pd.py` / `bench_fm.py`, now the loop repo's `pdlang-tools/bench/`, though `bench.sh:10` says the tier invokes it); `baselines/pdcheck-pd.json`, `baselines/pdref-hvcc.json` (`baselines/README.md` only); `forms/emcc_macros11.sh`, `forms/ctlvec-rows-b99.txt`, `forms/sweep-rows-b99.txt`, `forms/sweep-rows-tabw101.txt` (`sweep.py:63`, a docstring); `plib/INVENTORY.md` (`inventory.py`'s output) | nothing runs them | dead | none (step 8) |
| the forms batches' apparatus | `forms/forms*.py`, `run_forms*.py`, `quotes*.py`, `midisim*.py` and their outputs `hvcc_quotes*.txt`, `mismatch*.txt`, `refused*.txt`, `accepts*.txt` (120 files; `docs/FORMS.md:3-11` names them) | each other and documents | dead generators of the forms tables and probes | none (step 9) |
| the forms tables | `forms/<object>.{md,tsv}` (317) | `ci/where.py:113`, `docs/FORMS.md` | documentation data of a tool: may stay (no probe, no checker) | none |
| `forms/probes/` | 3559 `.pd`: 48 named by unit tests (`crates/pdlang-codegen/src/lower/binop_cycle92_tests.rs:88`, ...), every one by `irdiff_mode.sh:339`'s glob | the unit tests, irdiff | task probes (the 3511 no unit test reads); unit-test fixtures (48) | none (step 9 deleted the 3511; step 21 moved the 48 to `crates/*/testdata/forms-probes/probes/`, and the directory went) |

### 7.3 `harness/testdata/`

| Read by | Entries | Files (`.pd`) | Class | What the suite lacks |
|---|---|---|---|---|
| a leg of `full` | 42: 34 corpus entries through `corpus.txt` / `corpus-negative.txt` (`cfilt-cycle31`, `control-model-cycle33`, `ctlbinop-cycle40`, `ctlcorpus-cycle36`, `ctlmsg-cycle41`, `dacargs-cycle36`, `delay-cycle32`, `delsr-cycle96`, `gate36-cycle37`, `hvorder-cycle300`, the 14 `judge-probes-cycle29`-`42` and `-72` read by the corpora, `log2-cycle41`, `oscsig-cycle42`, `outfix-cycle34`, `polycount-cycle223`, `print-cycle39`, `shimlog2-cycle40`, `sigbr-cycle38`, `sigsub-cycle62`, `simvalue-cycle285`, `vd-cycle33`); FascinationMachine's events (`fm6`, `fm8`, `fm9`, `fm10`, `fm12`: `ci/run.sh:1116-1118`; `fm1-cycle65`: `fm_report.py:45`, the `fm` tier's default); `extpath-cycle287` (`tests/cases/extpath.mk:16`, `EXT_PATH` descriptors); `inexact` (`leg.py:687`, its patch limits and fixtures) | 669 (364) | corpus rows and leg inputs: may stay; `ctlcorpus-cycle36` and `gate36-cycle37` are read only through `corpus-negative.txt` (Q3) | none |
| unit tests (`cargo test`) | 55 (e.g. `badconn-cycle166` `pdtree.rs:2121`, `binop-cycle92`, `fm7-cycle71`, `hvir`, `midiin-cycle54`, the 5 `pdlang_render*` refs `render_refs_tests.rs:104-135`, `soundfiler-embed`, `vreadseed`; the full list: `census.out`), and 5 found since: `timedmodel-cycle44`, `judge-probes-cycle44` (step 12), `ctltimed-cycle45` (`timed_tests.rs:175-387`, a path joined in code), `judge-probes-cycle106` (`pdpipe_cycle108_tests.rs:89`) (step 10), `pdpipe-cycle108` (`pdpipe_cycle108_tests.rs:114-248`, step 11) | 868 (459), and 71 (41) | unit-test fixtures of `quick`: not a harness checker's probes; under Q5 they move to `crates/*/testdata/` (step 17 moved 17 of them, step 18 the 5 refs and 7 more, step 19 15 more, step 20 5 more, step 22 9 more, step 23 the last 3: none is left in `harness/testdata/`; step 21 moved the 48 `harness/forms/probes/` fixtures, outside this table, the same way) | none (Q5 decided) |
| a self-test | 4: `aeabi-census`, `loop-census` (`test_aeabi_census.py:25`, `:277`), `plibtrace-cycle155` (`test_plibpd.py:299`), `vfma-cycle91` (`test_sweep_fma.py:27`), and `externals-desc` (`test_ext_descgen.py:21`, found by step 10) | 23, and 4 | fixtures of runners that stay: stay | none |
| a tier outside `full` | step 12 removed `model` and its 4 entries (2 deleted, 2 unit-test fixtures above); found by step 10: `judge-probes-cycle98`, `-102` (`harness/pdref-rows.txt:10-23`, the `pdref` tier's `--rows` example) | 14 (12) | probes of a report-only tier: stay with `pdref-rows.txt` | none |
| a generator of a pasted table | `abstractions-cycle48`: `gen_libcost.py` and its output `libcost.rs.txt` (the table at `pdtree.rs:774-781`; the rest of the entry went with step 10) | 2 | a tool: moved beside its table, to `crates/pdlang-front/testdata/` (step 18) | none |
| `irdiff_mode.sh`'s probe glob and documents only | none: step 9 deleted the 19 `forms<N>-cycle<M>`; step 10 deleted 40 of its 45 and moved 11 probes into the `jbat` family; step 11 deleted 35 of its 37, moved 27 probes into the `jtop` family, the `owl-devtest` probes to `harness/owl/devtest/probes/` and the two fire patches to `research/wasm-compiler/fire/`, and kept `pdpipe-cycle108` (a unit-test fixture, above) | 0 | | |

### 7.4 Questions for the operator (the Curator raises them)

- **Q1 `bench`.** A measurement tier (G4 tracks speed and `.text`), no probe and no verdict. Recommendation: it
  stays as a tool tier outside `full`; only `bench.sh` / `bench_driver.c` / `bench_shim.c`, which it no longer runs,
  go (step 8). Decided (the operator: bench and variants "move to the loop repo if still useful, else removed"):
  the bench is still useful (G4 and D19 track hvcc-mode speed and thumbv7em `.text` with it), so `bench_pd.py`,
  `bench_fm.py`, `bench_pd_driver.c` and `test_bench_pd.py` moved to the loop repo's `pdlang-tools/bench/`; the
  `bench` tier stays, a thin runner of that directory, mounted read-only from `PDLANG_BENCH_SRC` (as `cyclone-ext`
  runs the pdlang-cyclone repo).
- **Q2 `variants`.** A tool that pins a pd-mode cause with Pd-equivalent edits; its 6 specs and 2 logs in
  `harness/variant-specs/` are one past task's inputs. Recommendation: the tier and `variants.py` stay as a tool; the
  specs and logs go, one spec kept as the format's example (step 8). Decided (the same answer): removed, as nothing
  ran it after its own tasks and the suite's rows and `harness/blockers.py` now pin pd-mode causes. The tier,
  `variants.py`, `test_variants.py` and `variant-specs/` are deleted (`git show 8549208c:harness/variants.py`).
- **Q3 `sweep-neg`.** The negative corpus is a check of the sweep leg's own SNR bar on task-probe variants, run by no
  gate; `full`'s pdcheck also compiles its patches. Recommendation: delete the tier, `corpus-negative.txt` and
  `sweep.py`'s expectation mode, with one planted negative row in `test_sweep.py`'s self-test standing for the bar
  (step 13); pdcheck keeps `corpus.txt` and the `hvrefused` patches.
- **Q4 `cyclone-ext`.** Its probes live in the pdlang-cyclone repo, but `pd_leg_run`, `pd_leg_check` and
  `ext_signal_check.py` are per-leg checkers in `ci/run.sh` and `harness/`. Recommendation: move them (steps 14-15):
  the repo's rows become a suite family run from its own cases dir, so `ci/run.sh` keeps only the tier's pin check and
  `make` calls.
- **Q5 the unit-test fixtures.** 55 `harness/testdata/` entries and 48 `forms/probes/` files are inputs of unit tests
  (`quick`'s `cargo test`), not of a harness checker. Recommendation: they stay where they are (moving them changes
  only paths in about 60 test files). Decided otherwise (the operator: "fixtures move beside their unit tests,
  AGENTS.md's gate-inputs rule goes, harness/ is to go"): each fixture moves to `crates/<crate>/testdata/<entry>/`
  of the crate whose tests read it (an entry two crates read: the lower of front < control < codegen < driver, the
  other reading it through `/../<crate>/testdata/`), and `AGENTS.md` / `CONTRIBUTING.md` say so. Step 17 is the first
  move, step 18 the second (the render-ABI refs and seven more entries), step 19 the third (fifteen more entries),
  step 20 the fourth (the five entries step 19 left), step 21 the fifth (the 48 `forms/probes/` files), step 22
  the sixth (nine entries only comments in the suite's `.mk` files named besides their unit tests), step 23 the
  seventh and last (the three entries whose runners only cite them in comments). Done: `harness/testdata/` holds
  only corpus, leg, self-test and `pdref` entries.

### 7.5 The steps

In order: dead inputs first (8-11), then the tiers outside `full` that duplicate suite rows (12-15), then the corpus
rows that are suite patches (16, section 4's optional step), then under Q5 the unit-test fixtures (17 on). Each is sized for about 100-150 Worker tool calls; every
step that deletes a probe a pdlang compile reads quotes the covdiff of `docs/JUDGING.md` section 9: the deleted
inputs' compiles run with the instrumented pdlang (`tests/tools/legcov.sh`'s pattern, as step 2 did for
`vanilla.py --check`) against the whole suite's lcov (`make -C tests coverage-code`), `python3
tests/tools/coverage.py covdiff <leg>.lcov <suite>.lcov --only '^crates/pdlang-(front|control|codegen)/'`: 0 lines,
or each line explained, or the probe that reaches it moved into the suite as a row.

#### Step 8: dead-files (the harness files nothing runs) -- built

Built: `harness/bench.sh`, `bench_driver.c`, `bench_shim.c`, `harness/baselines/pdcheck-pd.json` and
`pdref-hvcc.json` are deleted; `docs/BENCH.md` and `harness/baselines/README.md` cite them as
`git show 3539ec72:<path>`. The `harness/forms/` files (`emcc_macros11.sh`, `ctlvec-rows-b99.txt`,
`sweep-rows-b99.txt`, `sweep-rows-tabw101.txt`) went with step 9. Under Q1 and Q2 as decided: the bench scripts
moved to the loop repo's `pdlang-tools/bench/` (`ci/run.sh bench` runs them from the `PDLANG_BENCH_SRC` mount, its
self-test first; `quick` no longer runs `test_bench_pd.py`), and the `variants` tier, `variants.py`,
`test_variants.py` and `harness/variant-specs/` are deleted (`git show 8549208c:<path>`). No pdlang compile was
removed (the two self-tests `quick` lost never run pdlang, and `full` runs neither tier), so no covdiff.
The text below is the step as planned, before Q1 and Q2 were decided.

Facts: `bench.sh`, `bench_driver.c`, `bench_shim.c` are read by `docs/BENCH.md` only (`bench.sh:10` says
`ci/run.sh bench` invokes it; `bench` runs `bench_pd.py` and `bench_fm.py`, `ci/run.sh:312-315`);
`baselines/pdcheck-pd.json` and `baselines/pdref-hvcc.json` by `baselines/README.md:15-16` only;
`forms/emcc_macros11.sh`, `forms/ctlvec-rows-b99.txt`, `forms/sweep-rows-b99.txt` by nothing,
`forms/sweep-rows-tabw101.txt` by `sweep.py:63`'s docstring; `variant-specs/logs/` by `variant-specs/run.sh:3`.
Work: `git rm` them (under Q2, also all specs but one), and fix each document that names them (`docs/BENCH.md`,
`baselines/README.md`, `AGENTS.md`'s `variants` line, `sweep.py`'s docstring). Owned: the deleted files,
`docs/BENCH.md`, `harness/baselines/README.md`, `harness/sweep.py` (docstring), `harness/variant-specs/`, `AGENTS.md`
(its `variants` line). DoD: `git grep -n` of each deleted name finds only history-free mentions (none in a script);
the `bench` tier and `ci/run.sh variants` still run (their log lines); no compile is removed, so covdiff is not
needed (say so); `gate worker`. Built in part: the four `forms/` files went with step 9 (and `sweep.py`'s docstring
names none of them).

#### Step 9: forms-batches (the forms apparatus and its probes) -- built

Facts: `harness/forms/` holds 124 scripts and outputs of the 19 forms batches (`forms*.py`, `run_forms*.py`,
`quotes*.py`, `midisim*.py`, `hvcc_quotes*.txt`, `mismatch*.txt`, `refused*.txt`, `accepts*.txt`), 3559 probes in
`forms/probes/` and the 317 tables `ci/where.py:113` reads; the batches' results are the 19
`harness/testdata/forms<N>-cycle<M>/` entries (read by `forms*.py` only). 48 probes are named by unit tests
(`git grep -ho 'harness/forms/probes/[A-Za-z0-9_]*\.pd' -- crates src tests`). Work: covdiff of compiling the 3511
other probes in hvcc, libpd and pdlang mode (`-c`, `--host-receive-all`, as irdiff's driver kind) against the suite;
move each probe that reaches a line no row reaches into a suite family (a `-libpd` / `-pdlang` row vs libpd and its
`-hvcc` row vs hvcc where hvcc builds it), else explain the line; `git rm` the apparatus, the 3511 probes and the 19
entries; `docs/FORMS.md`'s prose says the tables are the batches' recorded results. Owned: `harness/forms/` (but
`vanilla.py`, `pd_classes.c`, `vanilla-0.56-5.tsv` and the tables), the 19 entries, `docs/FORMS.md` (outside the
generated section), the moved probes' `tests/patches/<family>/`, `tests/cases/<family>.mk`, `tests/deviations.tsv`.
DoD: `irdiff_mode.sh --tag --all` lists no deleted probe; `ROWS=` the moved rows pass; covdiff 0 or each line
explained (both lcov files in the evidence); the 48 unit-test probes untouched (`cargo test`); `gate worker`.

Built: the 3323 `.pd` probes (the 3511 files less their 188 `.events.txt` / `.golden.txt`, param_vectors.py inputs
no compile reads) compiled in the three modes reached 471 lines the suite's rows did not; 117 probes, a greedy cover
of them, are the `fbat` family (`tests/cases/fbat.mk`, `tests/patches/fbat/`, moved verbatim, its rows built with
`--host-receive-all` as the probes were), which leaves 2 lines (`desugar.rs`'s short `threshold~` `set`, reached
by a probe whose render differs from Pd's: a backlog item). The 124 apparatus files, the other 3394 probe files and
the 19 entries went (history: 3539ec72); `irdiff_mode.sh`'s `--all` row list went from 4563 to 1240 rows, the 48
unit-test probes kept; `docs/FORMS.md` says its tables are the batches' recorded results.

#### Step 10: dead-probes-judge (the judge probes and topic entries no gate reads, part 1) -- built

Built: the 307 `.pd` files of the 40 entries deleted, compiled in hvcc, libpd and pdlang mode (`-c`,
`--host-receive-all`; `incpath-cycle218`'s roots with the `-I` dirs its runner passed), reached 66 lines the suite's
rows did not; 11 probes, a greedy cover of them, are the `jbat` family (`tests/cases/jbat.mk`, `tests/patches/jbat/`,
moved verbatim, `RECEIVE_ALL`), which leaves 9 lines, each reached only by a probe that cannot be a row as it
stands: `msg.rs`'s numeric send-name refusal (`abstractions-cycle48/probes/outer48.pd`, an abstraction compiled as a
root patch, its `s \$3` read as `s 0`; the file is `tests/patches/ctlabs/outer48.pd`, which the `ctlabs` rows load),
the revisit in `msg.rs`'s `raw_reaches_signal` in hvcc mode (`clone-cycle275`'s `p278q_manual.pd`, whose abstraction
`p278_c.pd` is `tests/patches/vanobj/`'s, so a copy needs it in `patches/shared/`), `pdline.rs`'s `line~` reblock
rule (`fmpd-cycle116/probes/a1_adr_line.pd`, which loads FascinationMachine's `adr~` by an absolute `declare -path`)
and `build.rs`'s pd-mode wording of the `host-unreachable-receive` warning (`gui-cycle51`'s `g51c`, whose abstraction
is `tests/patches/ctlprobe/`'s, and `g51e`, whose `knob` the image's libpd cannot create, so no libpd golden). The
other 674 files went (history: 5d0d5ee1); `irdiff_mode.sh`'s `--all` row list went from 1236 to 1023 rows. What
stayed, for readers the census did not see (a path joined in code, a rows file): `ctltimed-cycle45`
(`control/timed_tests.rs`), `judge-probes-cycle106` (`control/pdpipe_cycle108_tests.rs`), `externals-desc`
(`harness/test_ext_descgen.py`, a `quick` self-test), `judge-probes-cycle98` and `-102` (`harness/pdref-rows.txt`),
and `abstractions-cycle48`'s `gen_libcost.py` with its output `libcost.rs.txt` (the table pasted in
`crates/pdlang-front/src/pdtree.rs`). Comments and documents that cited a deleted file cite
`5d0d5ee1:harness/testdata/<entry>/<file>`.

Facts: 7.3's last group less step 9's 19 entries leaves 82; this step takes the 13 `judge-probes-*`, `fm2`-`fm5`,
`fmpd-cycle116`, `fmpdband-cycle140` and the `abstractions*`, `adc`, `argexact`, `bitsafe`, `bp`, `clone`, `ctl*`,
`cyc*`, `d3`, `exprleg`, `externals-desc`, `gui`, `held`, `hpsig`, `incpath`, `line`, `lists` entries (45; list them
from `census.out`'s `tool` rows). Each holds probes, runners and their results; no line outside it names a file in it
but documents. Work: covdiff of their probes' compiles (the mode their runner compiled, else all three) against the
suite; move the probes that reach unique lines (with their `.events`, the settings as row arguments); `git rm` the
rest; fix documents that cite a deleted path as live (a cited result stays citable through git history:
`git show <commit>:<path>`, as `AGENTS.md` does for `harness/evidence/`). Owned: those entries, the moved rows'
suite files, `docs/*.md` lines that cite them. DoD: as step 9 (no deleted probe in `irdiff_mode.sh --tag --all`, moved
rows pass, covdiff 0 or explained, `gate worker`).

#### Step 11: dead-probes-topics (part 2, and the inexact leg's probe mode) -- built

Built: the 295 `.pd` files of the 35 entries deleted or moved, compiled in hvcc, libpd and pdlang mode (`-c`,
`--host-receive-all`; the `precision*` probes also with `-fprecision=single` and with `-fmath=host`, as `leg.py
--rows` judged them), reached 552 lines the suite's rows did not; 27 probes, a greedy cover of the 318 the
default-flag compiles reach, are the `jtop` family (`tests/cases/jtop.mk`, `tests/patches/jtop/`, moved verbatim,
two regionctl roots with their region abstraction; 22 of them refusals of the table objects' and the run-time
queue's rules), which leaves 238 lines: 234 reached only by the `precision*` probes' `-fprecision=single` builds
(the suite's only single-precision builds are the seven `pinx_*` `-fsingle` rows), `pdline.rs`'s `line~` rule
reached by the two fire patches in the pd modes (their suite copies, `hvctl-test-0{0,1}-fire`, have `-hvcc` rows
only), and one `desugar.rs` line of hvcc mode's region compile, whose hvcc render fails (no golden): a backlog item.
The other 661 files went (history: 844c83ab); `irdiff_mode.sh`'s `--all` row list went from 1023 to 805 rows.
`leg.py` lost its kernel-probe rows (the `probe` kind, the `chN=OBJ` kernel checks, `--limits`, NO-IMPORT): a
`--rows` file now holds library and FM rows (row, kind, patch), each judged by its patch-level limit; `limits.tsv`
stays for `tolerance.py --kernel` and as the suite's inexact limits' source. What stayed or moved, for readers:
`pdpipe-cycle108` (`control/pdpipe_cycle108_tests.rs`, a Q5 unit-test fixture); `owl-devtest`'s probes, now
`harness/owl/devtest/probes/` (the OWL device test kit's `build.sh` and `aeabi_census.py`'s `devtest` set); and
the two fire patches `research/wasm-compiler/measure.sh` measures, now `research/wasm-compiler/fire/`. Comments and
documents that cited a deleted file cite `844c83ab:harness/testdata/<entry>/<file>`.

Facts: the other 37 entries of the group: `fire1` / `fire2` (`research/wasm-compiler/measure.sh:27` measures the
wasm compiler on them: copy the two patches it needs into `research/wasm-compiler/` or point it at corpus rows),
`llvm-tools`, `midirecv`, `midisig`, `owl-devtest` (`aeabi_census.py:61`'s default probes: give the tool a corpus or
suite default), `owl-math`, `paramsig`, `parsefront`, the 11 `pd*`, `plibpd-cycle121`, `popmenu`, `precision`,
`precision-ctl`, `precision-dsp` (`leg.py`'s `--rows` kernel mode, judged by hand: the mode goes with them, the
library and FM rows and `tolerance.py --kernel` stay), `qin`, `regionctl`, `symbolatom`, `symprefix`, the 11 `tab*`,
`textcap`, `vanilla-cycle144` / `145`. Work and DoD as step 10, plus `leg.py` without `--rows` probe rows
(`harness/inexact/test_leg.py` follows) and `measure.sh` / `aeabi_census.py` running on their new inputs. Owned: those
entries, `research/wasm-compiler/measure.sh`, `harness/aeabi_census.py`, `harness/test_aeabi_census.py`,
`harness/inexact/leg.py`, `harness/inexact/test_leg.py`, the moved rows' suite files, `docs/DESIGN-inexact.md`.

#### Step 12: model-ctlvec (the two tiers whose checks the suite's rows hold) -- built

Built: `t4_loadbang_subpatch_depth` is `tests/patches/ctlprobe/ctlprobe-t4_loadbang_subpatch_depth.pd` (moved), its
row `ctlprobe-t4_loadbang_subpatch_depth-hvcc` vs hvcc's C, `exact` and `trace`; hvcc's golden trace equals the
model's hand-written one line for line. The `model` and `ctlvec` tiers (functions, usage, dispatch, `ci/README.md`),
`quick`'s `test_control_model.py` line, `delay_model.py`, `control_model.py`, `control_timed_model.py`,
`test_control_model.py` and the entries `judge-probes-cycle45` and `-46` are deleted. Neither tier compiled with
pdlang (the models call no pdlang; `ctlvec` passed `control_vectors.py` no `--pdlang`), so no compile was removed
and covdiff has nothing to compare. What stays:
- `timedmodel-cycle44` (less t4) and `judge-probes-cycle44`: unit tests read their probes and hand traces
  (`crates/pdlang-control/src/control/queue_tests.rs`, `timed_tests.rs`), so they are Q5's unit-test fixtures.
- `harness/control_vectors.py` and `test_control_vectors.py`, unchanged: `fm_report.py`, `bench_pd.py` (now the loop
  repo's `pdlang-tools/bench/bench_pd.py`), `midi_vectors.py`, `param_vectors.py`, `plib/plib_report.py` and `test_refcache.py` import it, and an edit there changes the hvcc
  reference store's keys (`run_hvcc`). Its `main` (hvcc's side of `tests/test_control.py`, the inventory) is a tool
  run by hand (7.6).

Facts: `model` (`ci/run.sh:619-709`) runs no pdlang: it judges Python models of hvcc against hvcc; its probes
`t1`-`t3`, `j12`-`j15` are `ctlprobe-*-hvcc` rows (`tests/cases/ctlprobe.mk:161-304`), `t4_loadbang_subpatch_depth`
is not; `ctlvec` (`:1065-1083`) runs hvcc's side of `tests/test_control.py` only, whose vectors are
`tests/cases/ctlvec.mk`'s 106 `-hvcc` rows. `control_model.py` is imported by `control_timed_model.py:63` only;
`control_vectors.py`'s `run_hvcc`, `judge_notifs`, `TestCall` are `fm_report.py`'s (`:59-60`, `:94`). Work: `t4` into
`tests/patches/ctlprobe/` with its `-hvcc` row vs hvcc (its golden rendered, `trace` line-exact as the model's
golden); delete the `model` and `ctlvec` tiers (usage lines, dispatch, `ci/README.md`), `delay_model.py`,
`control_model.py`, `control_timed_model.py`, `test_control_model.py` and its `quick` line, the entries
`timedmodel-cycle44`, `judge-probes-cycle44/45/46`, and `control_vectors.py`'s `main` / report / inventory with the
self-test cases that test them. Owned: `ci/run.sh`, `ci/README.md`, the deleted files, `harness/control_vectors.py`,
`harness/test_control_vectors.py`, `tests/patches/ctlprobe/`, `tests/cases/ctlprobe.mk`. DoD: `ROWS='ctlprobe-t4*'`
passes; `grep -n 'model\b\|ctlvec' ci/run.sh` finds only the suite's names; `fm-gate` passes (`control_vectors`'
library); covdiff: neither tier compiled with pdlang (the model none, `ctlvec` its `--pdlang` mode only when asked):
say so and quote `t4`'s row; `gate worker`.

#### Step 13: sweep-neg (under Q3) -- built

Built: `harness/test_sweep.py`'s `SnrBar` runs one planted row through `sweep_row` with fake hvcc and pdlang renders
(the wasm and ARM emits refused, so the native columns are the ones scored): a candidate 0.1 % louder than its oracle
(60 dB) fails both native columns on the bar, its identity control passes at inf; with the bar loosened to 50 dB the
planted test fails. The `sweep-neg` tier (function, usage, dispatch, `ci/README.md` row and section),
`harness/corpus-negative.txt`, `sweep.py`'s expectation mode (`--expect-fail`, `expect=fail`, now an unknown marker,
a failing row) and the `<orig> => <variant>` row form, which no other corpus used, are deleted, with the 18
variant patches and the 3 hand-run `disc/disc.txt` corpora no other file named: `ctlcorpus-cycle36` and
`gate36-cycle37` whole, and the `disc/` or `neg/` folders of `ctlbinop-cycle40/sig`, `judge-probes-cycle32` / `33`,
`log2-cycle41`, `oscsig-cycle42`, `sigbr-cycle38`, `vd-cycle33` (their originals stay: `corpus.txt` rows).
`pdcheck.py`'s default corpus is `corpus.txt` (with the `hvrefused` patches: 520 patches per mode, 0 crashed in
libpd and in hvcc mode), and `pdtree.rs`'s corpus test reads `corpus.txt` and the refused rows. covdiff of pdcheck's
three emits of the 18 variants in libpd, pdlang and hvcc mode against the suite: 166 lines, all on paths the suite
does not take: 164 reached by `render-emit-*` only (the render ABI's `pdlang_render` loop and buffers, the render
commands' parse dump) and 2 by `-c` only with `--noise-seed` (its length check), which the suite never passes. Against
the suite merged with `full`'s pdcheck of `corpus.txt` (the same instrumented binary): 0 lines, so the deletion
removes no line `full` reaches.

Facts: `sweep_neg` (`ci/run.sh:351-373`), `harness/corpus-negative.txt` (65 lines, 28 entries, `expect=fail` and
`=>` rows), `sweep.py`'s expectation mode, `harness/pdcheck.py:38` `DEFAULT_CORPORA`; `ctlcorpus-cycle36` and
`gate36-cycle37` are read only through it. Work: a planted negative row in `harness/test_sweep.py` (a variant whose
render the bar must fail); delete the tier, the file, the expectation mode, `pdcheck.py`'s second default corpus and
the two entries. Owned: `ci/run.sh`, `ci/README.md`, `harness/sweep.py`, `harness/test_sweep.py`,
`harness/pdcheck.py`, `harness/test_pdcheck.py`, `harness/corpus-negative.txt`, the two entries. DoD: `test_sweep.py`
fails when the bar is loosened (shown, reverted); pdcheck passes in both modes; covdiff of pdcheck's compiles of the
negative corpus's patches that `corpus.txt` lacks against the suite: 0 or explained; `gate worker`.

#### Step 14: ext-family (under Q4: the suite runs another repo's rows) -- built

Built, under the operator's answer to Q4 ((a), with the suite's locations set with `?=` so a run targets an
external without naming it external; no `EXT_CASES`): the suite's inputs are five make variables a run may set,
`CASES_DIR`, `PATCHES_DIR`, `DEVIATIONS`, `CHECKS_DIR` and `ROOT_DIR` (the base of `EXT_PATH` and the new
arguments' paths), defaulting to this tree's (`tests/Makefile`, `tests/rules.mk`; `tools/cases.py` `patches_dir` /
`root_dir`, `tools/validate.py` and `tools/render.sh` read the exported ones; `tests/README.md` "Running another
repository's rows"). A row argument `ORACLE_C.<patch> := <setup>=<source.c> ...` (with `ORACLE_INC.<patch or
family> := <folder>...`) renders the patch's libpd golden, `golden/libpd-c/<patch>.out`, with a per-patch build of
the new `tests/oracle/libpd_c.c` (`libpd_render.c` included unchanged, the sources linked, each setup called after
`libpd_init()`), the sources and the include folders' headers in its key; `render.sh` links the same source for a
setup the pdlang build imports. `tools/goldcache.sh` names a key's files relative to the first of `tests/` and the
location folders that holds them (`patches/<family>/<patch>.pd` as in this tree), so the suite's own keys are
unchanged (a default-location run of `p243k* p301a* p301b* p164a_ramp-hvcc`: 0 rendered, 9 from cache). The cyclone
repository's `scripts/gen_suite.py` writes its 586 `tests/pd` rows into `tests/suite/` (`cases/cyclone.mk`: each row
`-libpd` and `-pdlang`, `exact` and `trace` against `golden/libpd-c/`, its `EXT_PATH` the repository's
`descriptors`, its `ORACLE_C` the setup and source of each manifest class it creates; `patches/cyclone/`: a link to
each row's `.pd`, which stays where `pd_leg_run` reads it, and its events converted to `tests/events.h`'s form; an
empty `deviations.tsv`), held to the script by its `make check-suite` and run by its `make suite`: all 1172 rows
pass (583 goldens rendered). A copy of the repository with `atodb~`'s C changed (`20*log10` to `21*log10`) re-keys
its rows' goldens (2 rendered, none from the cache); with those goldens, the rows built from the unchanged C fail
`exact` (pdlang links the same source for a class its shim hosts, so the planted C must reach the oracle alone to
show the comparison). `ci/run.sh` is unchanged (step 15).

Facts: `cyclone_ext` (`ci/run.sh:937-1061`): `pd_leg_run` (`:832-868`) renders the repo's `tests/pd` rows in libpd
with the external's C linked into the oracle driver (`PDLANG_EXT_SETUPS`, `PDLANG_EXT_SRC`, `PDLANG_EXT_INC`:
`harness/plibpd.py` `build_driver`) and in pdlang with `--ext-path=<repo>/descriptors`, held to
`<repo>/tests/baselines/ext-pd-<mode>.txt`; `ext_signal_check.py` judges `tests/signal` against the shim-hosted
external. The suite has `EXT_PATH` (descriptors) but renders libpd goldens with libpd's own classes only. Work: a
make variable `EXT_CASES=<dir>` (a cases dir and patches dir outside `tests/`, its goldens keyed as the suite's) and
a row argument `EXT_ORACLE.<patch> := <setup>=<source>...` that links the external's C into `tests/oracle/`'s libpd
driver for that patch's golden; the cyclone repo's `tests/pd` rows written as such a family (in that repo, its own
CR). Owned: `tests/tools/cases.py`, `tests/tools/validate.py`, `tests/rules.mk`, `tests/Makefile`, `tests/oracle/`,
`tests/README.md`. DoD: the repo's rows pass through `make -C tests check EXT_CASES=<repo>/tests/suite`, each at the
dB its baseline holds or exact; a planted change to the external's C fails its row; `gate worker`.

#### Step 15: ext-leg (under Q4: delete the per-leg checkers) -- built

Built: the cyclone repository's `scripts/gen_suite.py` writes its `tests/signal` probes and `tests/lib` patches into
its family beside the `tests/pd` rows (729 patches, 1464 rows): each a `-libpd` and a `-pdlang` row, `exact` and
`trace` against `golden/libpd-c/` (vanilla Pd running the repo's C), as H1 expected for 135 of the 143 probes; the 5
`_refused_` probes `refused` rows (`methods of C externals are not lowered yet`, a deviations line each). The other
three hold a float message into the main signal inlet of a class with no float method (`atodb~`, `dbtoa~`,
`delta~`): vanilla Pd posts `<class>: no method for 'float'` and leaves the inlet at 0, pdlang takes a constant
signal, which the shim-hosted reference shared (the known deviation `float-main-inlet`, `docs/DESIGN-compat.md`):
`p253_c_atodb_const`, the same audio, is judged `trace-except` that post; `p253_f_dbtoa_const` and
`p253_i_delta_const` are left out, named in the row file (the script's `HELD_OUT`). The two `tests/lib` patches carry `EXT_LIB`: for a patch with an `ORACLE_C` argument `tests/rules.mk` links
the `-extlib*` rows with a library of its `ORACLE_C` classes (`externals/build.sh --classes`, its `ORACLE_INC`
folders) and the shim alone (`--shim-only`) per target, in place of `libpdlang_ext.a` (H2: a row argument's value
need not change; a source needing a library's `cross-cflags` does not build there, which `avg~` does not need).
`ext_signal_check.py`'s coverage rule is the script's: every manifest class of kind `signal`, `mixed` or `control`
is created by a row that is not a `_refused_` one, and `--self-test` (in the repo's `make check-suite`) shows that
without the rows creating a class the rule names it (53 classes). `cyclone_ext` keeps the pin check, the repo's `make
check` and the arm pool checks, then runs the repo's `make suite` (with the golden cache and the tests leg's jobs)
and checks that a cyclone class without `--ext-path` is unknown; `pd_leg_run`, `pd_leg_check`, `EXT_PD_BAR`,
`EXTSIG_BAR`, `extlib_audible`, `cyclone_ext_setups`, `harness/ext_signal_check.py` and the repo's `tests/baselines/`
went, and with them (H3: nothing else set them) `plibpd.py`'s `PDLANG_EXT_*` driver build, `pd_io_driver.c`'s setup
hook and `ci/container.sh`'s forwarding. `cyclone-ext` passes in 277 s (415 s before). A copy of the repository with
`atodb~`'s C changed passes on its own goldens; the unchanged repository's rows against those goldens fail `exact` for
the six patches whose audio `atodb~` reaches (`p253_a`, `p253_b`, `p254a`, `p254b`, `p257_o`, `p262_zz_all29`) in both
modes, and `p253_c_atodb_const` still passes (`21*log10(0)` is `20*log10(0)`, -inf). covdiff of the base's
`ext_signal_check.py` compiles (with the instrumented pdlang) against the 282 `tests/signal` rows lists 275 lines of
the compiler's crates: 43 that the probes' own `render-emit-ctx --host-receive-all` compiles reach (the render ABI's
`compile.rs` branch, `pdparse::dump`, `host.rs`'s receive-all paths) and 232 only the checker's variant patches reach
(each external replaced by `*~ 1` to recover an inlet's input: `abi.rs` `emit_block_loop`, `rt.rs`
`emit_pd_line_run_start`, `desugar.rs`'s binop and message passes); the two left-out probes' `-c` compiles reach none
of them. The line numbers below are those of the tree before the step.

Facts: after step 14: the cyclone repository's `make suite PDLANG=<pdlang> BIN=<compiler> O=<dir>` runs its
`tests/suite/` family through `make -C tests validate check` with `CASES_DIR`, `PATCHES_DIR`, `DEVIATIONS` and
`ROOT_DIR` pointing into it (1172 rows, `golden/libpd-c/` goldens from the `ORACLE_C` arguments, `EXT_PATH
descriptors`); its `tests/pd/` stays where `pd_leg_run` reads it until this step (the family's `.pd` files link to it).
Work: `cyclone_ext` runs that target (or the `make -C tests` line it runs) in place of `pd_leg_run`, and the
`tests/signal` and `tests/lib` checks as rows of that family (`-extlib-wasm32`'s pattern for native vs wasm32);
`pd_leg_run`, `pd_leg_check`, `EXT_PD_BAR`, `EXTSIG_BAR`, `harness/ext_signal_check.py` go. Owned: `ci/run.sh`,
`ci/README.md`, `harness/ext_signal_check.py`, `harness/plibpd.py` (its `PDLANG_EXT_*` driver build, if nothing else
uses it), `tests/README.md`. DoD: `ci/run.sh cyclone-ext` passes; `grep -n 'pd_leg_\|ext_signal_check' ci/run.sh
harness/*.py` finds nothing; covdiff of the deleted checks' compiles against the family's rows 0 or explained;
`gate worker`.

#### Step 16: corpus-suite (section 4's optional step: the corpus rows that are suite patches) -- built

Built: each of the 92 `tests/patches/vanobj/` patches `harness/corpus.txt` swept has an `-hvcc` row in
`tests/cases/vanobj.mk` vs hvcc's own C (`exact`, `trace`, `fma`, the `hvfsig` rows' checks, one block after each
of the p292, p296, p303, p314 and p316 row lists), with its derived `-hvcc-wasm32` and `-hvcc-thumbv7em` rows: 276
rows, 736 checks, every one exact at the suite's 64-frame host calls, so none takes `snr` or a `deviations.tsv`
line; `golden-wasm-check` holds that hvcc's emcc build reproduces each of the 92 native goldens. The 92 lines and
their 16 comment lines are gone from the corpus (sweep_quick passes on its 266 rows left). pdref's baselines held none of
them (their libpd bar is the `-libpd` / `-pdlang` rows'), so they are unchanged and pdref-gate reports `missing=0`.
covdiff of the 92 rows' sweep compiles (`-c` and the six emits) against the 276 rows' lcov: 174 lines, every one
on a path no suite row builds: the render ABI (`Abi::Render`'s `build_module_from_graph_opts`, the render block
loop in `bgm_finish` and `emit_block_loop`, `entry_alloca`'s state slots, the render-ABI queue branches of
`bgm_plans`, `queue_init.rs` and `rt.rs`), `emit_object`'s ARM emit for a CPU (`emit_arm_object_cpu`, the
`render-emit-*-arm` commands) and `pdparse::dump`. The corpus rows left still reach every one:
`r50_07_tabread_in_queue` 171 of them, `pc223e_n8_sig` the other three (`build.rs` `bgm_plans`, `entry_alloca`,
`pdparse::dump`).

Facts: 92 lines of `harness/corpus.txt` (from `:250`) are `tests/patches/vanobj/` patches; each has `-libpd` /
`-pdlang` rows vs libpd, and the `-hvcc` rows of those with an hvcc golden derive `-wasm32` and `-thumbv7em`; the
sweep also runs their render-ABI emits (`render-emit-mul*`, `tests/README.md` "The forms sig leg in the suite"),
which no suite row builds; pdref's baselines key them (`harness/baselines/pdref-*.json`). Work: drop each line whose
patch's suite rows hold the sweep's and pdref's bars (an `-hvcc` row for the sweep's native / wasm32 / ARM checks, a
libpd row for pdref's); for the rest, add the missing row or keep the line; the baselines drop the rows with them
(`pdref_baseline.py`'s MISSING rule). Owned: `harness/corpus.txt`, `harness/baselines/pdref-*.json`,
`tests/cases/vanobj.mk`. DoD: sweep_quick and pdref-gate pass; covdiff of the dropped lines' sweep compiles (its six
emits) against the suite: lines only the render ABI reaches are sweep's other rows' (named), the rest 0 or
explained; `gate worker`.

#### Step 17: unit-fixtures (under Q5, part 1: the entries only unit tests read) -- built

Built: the 17 `harness/testdata/` entries no harness script, `ci/` or `tests/` file names (151 files) moved with
`git mv`, name and inner layout kept, to the crate whose tests read them: `crates/pdlang-codegen/testdata/`
`bang-cycle220`, `blocksafe-cycle242`, `devlink-cycle202`, `hostr-cycle93`, `judge-probes-cycle82`,
`pdline-cycle107`, `pdsigdup-cycle132`, `pdsnapfanin-cycle133`, `sigexpr-cycle137`;
`crates/pdlang-control/testdata/` `hvtabqabs-cycle230`, `iemguiinit-cycle120`, `pdrecvorder-cycle132`,
`pdtglinit-cycle131`, `pdticks-cycle104`, `pdticks-cycle105`; `crates/pdlang-front/testdata/hvir`;
`crates/pdlang-driver/testdata/soundfiler-embed`. Each is read from one crate (`bang-cycle220` and `hostr-cycle93`
are named by a control test's comment only). Every reader joins its path to the repository root, so one text
rewrite, `harness/testdata/<entry>` -> `crates/<crate>/testdata/<entry>`, fixed code, comments and docs alike
(41 sites; history citations `<commit>:harness/...` left); the `include_str!` / `include_bytes!` paths and the
driver's then take the short way from their own crate (`../../testdata/...`, `CARGO_MANIFEST_DIR/testdata/...`). `irdiff_mode.sh`'s probe glob also takes
`crates/*/testdata/*/probes/*.pd` and `.../probes/*/*.pd`: its `--all` probe rows are the same 549 paths, the 79
moved ones at their new place (a row's key is its path, so those 79 keys changed; an irdiff with `--base-tree` of a
commit before this step counts them `tag=new`). `AGENTS.md` and `CONTRIBUTING.md` state the rule (section 3 and
the layout of each).

#### Step 18: unit-fixtures (under Q5, part 2: the render-ABI refs and seven more entries) -- built

Built: the 5 render-ABI refs (`pdlang_render.ll`, `pdlang_render_wasm.ll`, `pdlang_render_wasm.o`,
`pdlang_render_arm.ll`, `pdlang_render_arm.o`, read by `render_refs_tests.rs` and `lower/tests.rs`) moved with
`git mv`, names kept, to `crates/pdlang-codegen/testdata/render-refs/`, and 7 entries (66 files, 11 of them probes)
only unit tests read: `crates/pdlang-front/testdata/` `abstractions-cycle48` (the `pdtree.rs` table's generator),
`ctlexpr-cycle136`; `crates/pdlang-control/testdata/` `mkfn-cycle197`, `plibpin-cycle130`;
`crates/pdlang-codegen/testdata/` `midend-cycle113`, `pdenvthr-cycle115`, `vreadseed`. One transform script rewrote
every mention (code, comments, docs, the entries' own scripts, `outfix-cycle34/rebaseline_refs.sh`, which writes the
refs): an `include_str!` / `include_bytes!` path relative to its source file, a path after `CARGO_MANIFEST_DIR`
relative to the crate (`/testdata/<entry>`), every other one repo-relative (`crates/<crate>/testdata/<entry>`);
history citations `<commit>:harness/...` left. The 11 moved probes stay `irdiff_mode.sh` rows under new keys
(`tag=new` against a `--base-tree` before this step).

#### Step 19: unit-fixtures (under Q5, part 3: fifteen more entries) -- built

Built: 15 entries (309 files) only unit tests read moved with `git mv`, name and inner layout kept:
`crates/pdlang-front/testdata/` `badconn-cycle166` (the `pdtree.rs` hvcc inlet / outlet table's generator and
runs), `parser-cycle45` (`pdlex.rs`'s ignored corpus driver); `crates/pdlang-control/testdata/` `ctlstrict-cycle48`,
`ctltimed-cycle45`, `fm13-cycle77`, `fm14-cycle78`, `judge-probes-cycle44`, `judge-probes-cycle77`,
`judge-probes-cycle106`, `pdpipe-cycle108`, `timedmodel-cycle44`; `crates/pdlang-codegen/testdata/`
`ctlqueue-cycle46`, `fm7-cycle71`, `hostrecv-cycle52`, `sigctl-cycle53`. `fm7-cycle71` is read from two crates: by
codegen's `lower/fm7_cycle71_tests.rs`, where it lives, and by control's `timed_tests.rs` through
`CARGO_MANIFEST_DIR/../pdlang-codegen/testdata/` (`pdpipe-cycle108`'s other mention, in front's
`boxindex_tests.rs`, is a path-part filter, not a read). One transform script rewrote every mention: a runtime path
joined to the repository root (`"{}/harness/testdata/..."` with `CARGO_MANIFEST_DIR/../..`) now joins the reading
crate's `CARGO_MANIFEST_DIR` (`/testdata/<entry>`), the `include!` path is relative to its source file, every other
mention (comments, docs, the other entries' probe lists, scripts and logs) repo-relative; the moved Python scripts
that found the repository root or `harness/` by depth (`parents[k]`) take one level more. The helpers that join a
bare entry name in code (`timed_tests.rs`, `queue_tests.rs`, `pdpipe_cycle108_tests.rs`) read the crate's
`testdata/` (`queue_tests.rs` keeps `ev` for `fm10-cycle74`, still in `harness/testdata/`, beside a `td`). The moved
probes stay `irdiff_mode.sh` rows under new keys (`tag=new` against a `--base-tree` before this step).

Left for later steps: five unit-test-only entries a file of another task named when step 19 was planned (step
20 moved them), the entries a harness runner, corpus, baseline, `ci/` or `tests/` file or another entry reads, and
the 48 `harness/forms/probes/` files unit tests read (step 21 moved them).

#### Step 20: unit-fixtures (under Q5, part 4: the five entries step 19 left) -- built

Built: 5 entries (136 files) only unit tests read moved with `git mv`, name and inner layout kept:
`crates/pdlang-codegen/testdata/` `init-cycle85` (61 files; `lower/passes_cycle158_tests.rs`'s carrier dir and
its expected rows), `hostall-cycle94` (16; `lower/host_input_tests.rs`), `queueops-cycle60` (21;
`lower/param_signal_tests.rs`, `lower/queue_delivery_tests.rs`), `pdsends-cycle114` (12; no code reads it, only
`lower/timed_delivery_tests.rs` and `control/sim.rs` name its results and patch);
`crates/pdlang-control/testdata/` `fm11-cycle75` (26; `control/strict_tests.rs`). One transform script rewrote
every mention: a runtime path joined to the repository root now joins the reading crate's `CARGO_MANIFEST_DIR`
(`/testdata/<entry>`), every other mention (comments, docs, the other entries' corpus logs and scripts) is
repo-relative; the moved Python scripts that found the repository root or `harness/` by depth (`parents[k]`,
`HERE.parent.parent`) take one level more. History citations `<commit>:harness/...` and bare entry names stay. The
20 moved `probes/*.pd` (`hostall-cycle94` 5, `queueops-cycle60` 6, `pdsends-cycle114` 4, `fm11-cycle75` 5; the
`init-cycle85/ctl/` patches were never under the glob) stay `irdiff_mode.sh` rows under new keys (`tag=new`
against a `--base-tree` before this step).

Left for later steps: the entries a harness runner, corpus, baseline, `ci/` or `tests/` file or another entry
reads (the census's `RUNNER` class, e.g. `binop-cycle92`, `midiin-cycle54`: they stay or move with their runner);
and the 48 `harness/forms/probes/` files unit tests read (step 21 moved them). An entry's readers: `git grep -n
'testdata/<entry>'`, and its bare name for a path joined in code.

#### Step 21: unit-fixtures (under Q5, part 5: the 48 `harness/forms/probes/` files) -- built

Built: the 48 `.pd` files left in `harness/forms/probes/`, every one named by crates code, moved with `git mv`,
names kept, to an entry `forms-probes/probes/` in the crate whose tests read or name each:
`crates/pdlang-codegen/testdata/forms-probes/probes/` 46 (45 read by `lower/binop_cycle92_tests.rs`,
`lower/cycbit_cycle91_tests.rs`, `lower/inletzero_cycle86_tests.rs`; `f83_ev07.pd` named only by
`lower/env_cycle64_tests.rs`'s doc comment), `crates/pdlang-control/testdata/forms-probes/probes/f72_pi22.pd`
(`control/timed_tests.rs`), `crates/pdlang-front/testdata/forms-probes/probes/f85_la18.pd` (named only in
comments, `pdtree.rs`, `pdtree/badconn_tests.rs`, and `docs/DESIGN-parser.md`). `harness/forms/probes/` is gone;
the forms tables and `vanilla.py` stay in `harness/forms/`. One transform script rewrote every mention: a string
the codegen tests' `load` helper joined to the repository root is now
`concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/forms-probes/probes/<file>")` (the helper joins with
`Path::join`, which keeps an absolute path, so its other probes stay repo-relative), `timed_tests.rs`'s path
after `CARGO_MANIFEST_DIR` is crate-relative, every other mention repo-relative; history citations
`<commit>:harness/forms/probes/` and the directories of dead scripts (`F=harness/forms/probes`) stay.
`irdiff_mode.sh`'s probe glob dropped its `harness/forms/probes/*.pd` term: the 48 stay rows through
`crates/*/testdata/*/probes/*.pd`, under new keys (`tag=new` against a `--base-tree` before this step).

Left for later steps: the entries a harness runner, corpus, baseline, `ci/` or `tests/` file or another entry
reads (the census's `RUNNER` class, e.g. `binop-cycle92`, `midiin-cycle54`: they stay or move with their runner).

#### Step 22: unit-fixtures (under Q5, part 6: the `RUNNER` entries only comments named) -- built

Built: 9 entries (213 files) of the census's `RUNNER` class that no runner reads, moved with `git mv`, name and
inner layout kept: their only mentions outside the unit tests that read them were comments (`tests/cases/hvfsig.mk`,
`hvfctl.mk`), the `init-cycle85` scripts' method citations and docs. `crates/pdlang-codegen/testdata/`
`binop-cycle92` (39 files; `lower/binop_cycle92_tests.rs`, `lower/passes_cycle158_tests.rs`'s carrier dirs),
`cycbit-cycle91` (17; `lower/cycbit_cycle91_tests.rs`, the carrier dirs), `delay-cycle86` (19;
`lower/inletzero_cycle86_tests.rs`), `delfan-cycle95` (15; `lower/delay/fanin_cycle95_tests.rs`), `fma-cycle98`
(39; `lower/fma_cycle98_tests.rs`), `pow-cycle99` (28; `lower/pow_cycle99_tests.rs`), `dac-cycle84` (35;
`lower/multi_dac_cycle84_tests.rs`, quoted by `lower/threshold_env_cycle84_tests.rs`); `crates/pdlang-control/testdata/`
`binsc-cycle99` (12; `control/binsc_cycle99_tests.rs`); `crates/pdlang-front/testdata/` `sublets-cycle101` (9;
`pdtree.rs`'s `sublets101_tests`). One transform script rewrote every mention: a string the `Path::join` load
helpers join to the repository root is `concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/<entry>/...")`, a
`"{}/harness/testdata/..."` with `CARGO_MANIFEST_DIR/../..` joins the crate's `CARGO_MANIFEST_DIR`, an
`include_str!` is relative to its source file; the helpers that join with `format!("{}/{}", root, rel)` (an
absolute path would not survive it: `fma_cycle98_tests.rs`'s `probe`, `pow_cycle99_tests.rs` and
`multi_dac_cycle84_tests.rs`'s `load_in`) and the carrier dirs (beside the repo-relative `init-cycle85/ctl`) take
the repo-relative `crates/pdlang-codegen/testdata/<entry>`, as every other mention does (comments, docs, the moved
scripts' usage lines); the moved Python scripts that found the repository root or `harness/` by depth take one
level more. History citations `<commit>:harness/...` and bare entry names (`quotes dac-cycle84 M19`) stay. The 174
moved `probes/*.pd` stay `irdiff_mode.sh` rows through `crates/*/testdata/*/probes/*.pd`, under new keys (`tag=new`
against a `--base-tree` before this step).

Left for later steps: the 50 entries in `harness/testdata/` are the ones a runner, corpus, baseline or self-test
really reads: 7.3's corpus and leg entries (`harness/corpus.txt`, `ci/run.sh`'s `fm*` events, `extpath-cycle287`,
`inexact`), its self-test fixtures and `pdref` probes, and the `RUNNER` entries a harness runner reads beside its
unit tests (`hvparam-cycle58`: `harness/param_vectors.py`; `midiin-cycle54`: `harness/midi_vectors.py`,
`midi_hv_main.c`; `midiout-cycle55`: `harness/midi_out_hv_main.c`): they stay or move with their runner (step 23
found that these runners only cite the three in comments, and moved them).

#### Step 23: unit-fixtures (under Q5, part 7: the last three `RUNNER` entries) -- built

Built: the three entries step 22 left as read by a runner (61 files) moved with `git mv`, name and inner layout kept,
to `crates/pdlang-codegen/testdata/`: `hvparam-cycle58` (28 files; `lower/host_param_tests.rs`, and
`control/host_param_decl_tests.rs` through `/../pdlang-codegen/testdata/`), `midiin-cycle54` (18;
`lower/host_input_tests.rs`, `control/midiin_tests.rs`), `midiout-cycle55` (15; `lower/host_output_tests.rs`). No
runner, corpus, baseline, gate leg or self-test reads a file of them: `harness/param_vectors.py`, `midi_vectors.py`,
`midi_hv_main.c` and `midi_out_hv_main.c` only cite their quote files in comments, and `ci/`, `tests/tools/`,
`tests/cases/` and `tests/Makefile` name none (the `tests/patches/hvparam/` rows hold their own copies). One
transform script rewrote every mention by step 22's rules: a `"{}/harness/testdata/<entry>/..."` joined to the
repository root joins the reading crate's `CARGO_MANIFEST_DIR` (`/testdata/<entry>` in pdlang-codegen,
`/../pdlang-codegen/testdata/<entry>` in pdlang-control; a `root` the test also uses for other repository paths
stays, only this argument changes), every other mention is repo-relative (comments, docs, the corpus-error
snapshots of 14 entries, the moved scripts' usage lines); history citations `<commit>:harness/...` and bare entry
names stay. The moved `gen_c.py` scripts find the repository root one level deeper (`midiout-cycle55`'s
`parents[3]` named the folder above the repository before the move; `parents[4]` is the root now), and
`queueops-cycle60/gen_c.py`'s path built from components (`ROOT / "harness" / "testdata" / ...`, which no text
rule sees) names its sibling `HERE.parent / "hvparam-cycle58"` by hand. The 12 moved `probes/*.pd` stay
`irdiff_mode.sh` rows through `crates/*/testdata/*/probes/*.pd`, under new keys (`tag=new` against a `--base-tree`
before this step). Q5 is done: the 47 entries left in `harness/testdata/` are the ones a corpus, gate leg,
self-test or the `pdref` tier reads (7.6).

### 7.6 The end state

When steps 8-16 are done (13-15 as Q3 and Q4 decide):

- `ci/run.sh` tiers: `quick`; `full` with its legs (the cargo build, `example`, the inexact gate on the library and
  FM rows, `sweep_quick`, per pd mode `pdcheck`, `pdref`, `plibpd`, `fmpd`, then `tests`, `fm-gate`, `plib-gate`);
  their wrappers (`pdref-gate`, `plibpd-gate`, `fmpd-gate`, `plib-gate`, `fm-gate`, `tests`, `example`,
  `inexact-gate`, `pdcheck`); the report-only end-to-end runs `sweep`, `pdref`, `plibpd`, `fm`, `plib`, `inexact`
  (the corpus, the Patch Library, FascinationMachine: the operator's rule lets them stay); `bench` as a
  tool, the runner of the loop repo's `pdlang-tools/bench/` (Q1); `cyclone-ext` as the pin check, the arm pool checks
  and `make` calls (Q4). Gone: `model`, `ctlvec`, `sweep-neg`, `variants` (Q2), and `pd_leg_run` / `pd_leg_check` with `harness/ext_signal_check.py` (step 15).
- `harness/`: the runners, libraries, shims and drivers of those runs (7.2's first two groups), their inputs (the
  corpus, `plib/`, `inexact/`, the baselines), the generators of suite rows and docs (`forms/vanilla.py`,
  `hvcc_scope.py`, `gen_objects.py`, `pd_src.sh`: the migration rule keeps a generator outside `tests/`), the
  layering guard and LLVM-bump check, the self-tests of what stays, the tools (`mkprobe.py`, `blockers.py`,
  `irdiff_mode.sh`, `aeabi_census.py`, `loop_census.py`, `ext_descgen.py`, `wasm_candidate.sh`, `owl/`;
  `control_vectors.py`, a library of the end-to-end runners whose `main`, hvcc's side of `tests/test_control.py`,
  is run by hand since the `ctlvec` tier went) and the forms
  tables (`ci/where.py`'s data); the 48 unit-test probes of `forms/probes/` moved to `crates/*/testdata/forms-probes/`
  (step 21).
- `harness/testdata/`: 47 entries, only those a corpus, gate leg, self-test or the `pdref` tier reads: the 40 corpus
  and leg entries (the 42 of 7.3 less step 13's two), the 5 self-test fixtures (`externals-desc` found by step 10)
  and the `pdref` tier's two probe entries (`judge-probes-cycle98`, `-102`). Q5 is done: every unit-test fixture
  (the 55 of 7.3 and the five found by steps 12, 10 and 11) is in `crates/*/testdata/` (steps 17-20 moved 44 entries
  and the render-ABI refs, step 22 the nine `RUNNER` entries only comments named, step 23 the last three). No
  entry is read by a document alone.

Each may stay because it is an end-to-end run (or its runner, library or input) over the corpus, the Patch Library
or FascinationMachine, a generator of the suite or of a document, a unit test's or a self-test's input, or a tool
no gate runs as a checker; none is a task probe judged by a leg of its own.

### 7.7 Acceptance (points 2 and 4)

The reading DEL9 is judged by, with steps 8-23 built.

Point 2, coverage (`make -C tests coverage-behaviour PD_SRC=...` and `make -C tests coverage-code`, the whole suite,
in the CI container):

    coverage behaviour: 634 of 791 cells of 210 in-scope objects, 80.2% (target 80%)
    coverage code: 83791 of 96876 lines of pdlang's sources, 86.5% (target 80%)

Both are over the target; behaviour by 2 cells (632 is 79.9%). The code reading's rows ran with `OWL_HOSTMATH`
unset (the tests leg builds the OWL map first, `ci/run.sh` `inexact_map`; `coverage-code` does not), so the 35
`-fmathowl` / `-fsingleowl` rows' 56 checks failed before a compile (`OWL_HOSTMATH is unset`, the row's log): the
reading lacks the lines only those builds reach, and every other row's checks passed.

Point 4, the census (section 7's script, with three fixes: a file under `crates/*/testdata/` is classed by what reads
it, as a `harness/testdata/` file is, not as `crates/` code, which had classed seven `harness/testdata/` entries
`quick` through two moved fixtures' `irdiff_hvcc.sh` scripts; a path a reader builds is resolved as it builds it:
`fmpd.py:194` and `plibpd.py:643`'s `f"...-deviations-{mode}.txt"`, `test_inexact.py:118`'s `HERE / "inexact" /
"limits.tsv"`, `owl/devtest/build.sh:31`'s `$HERE/probes`; a path joined with `os.path.join(HERE, "testdata",
"<entry>")`, `test_ext_descgen.py:21`):

    TOTAL harness: 116 nodes: full 59, quick 1, selftest 25, tier 0, tool 1, doc 29, none 1
    TOTAL testdata: 47 nodes: full 40, quick 0, selftest 5, tier 0, tool 2, doc 0, none 0

`harness/` outside `testdata/` is 432 files in 116 nodes (the 317 per-object form tables one node). `ci/run.sh`'s
tiers are those 7.6 lists, and no other: `quick`, `full`, `bench`, `sweep`, `pdcheck`, `pdref`, `pdref-gate`,
`plibpd`, `plibpd-gate`, `fmpd-gate`, `tests`, `cyclone-ext` (the pin check, `make check`, the arm pool checks and
`make suite` in the cyclone repository), `fm`, `fm-gate`, `plib`, `plib-gate`, `inexact`, `inexact-gate`,
`example`. What stays, and why (each group a class 7.6 allows):

- read by a leg of `full` (59 `harness/` nodes): the runners, libraries, shims and drivers of the end-to-end runs,
  their inputs (the corpus, `plib/`, `inexact/`, the baselines), the generators of suite rows and docs
  (`forms/vanilla.py`, `forms/pd_classes.c`, `forms/vanilla-0.56-5.tsv`, `hvcc_scope.py`, `gen_objects.py`,
  `pd_src.sh`) and `harness/README.md`, `baselines/README.md`.
- `quick` (1): `check_layers.py`, the layering guard.
- a self-test of `quick` (25): the 17 self-tests (`test_*.py`, `test_irdiff_mode.sh`, `inexact/test_leg.py`) and
  what only they run: the tools `mkprobe.py`, `blockers.py`, `irdiff_mode.sh`, `aeabi_census.py`,
  `loop_census.py`, `ext_descgen.py` (the cyclone repository's `make check`), `check_march_cpus.sh` (its
  `--self-test` in `quick`; the LLVM-bump check), and `inexact/limits.tsv` (`test_inexact.py:118` holds the suite's
  `INEXACT` rows to it).
- a tool (1): `ext_descgen_driver.c`, `ext_descgen.py`'s host driver.
- documents only (29): `owl/` (25: the OWL pedal's dev-test kit, D6, and its 16 `devtest/probes/pdev_*.pd`, which
  `owl/devtest/build.sh` builds for the pedal; no gate runs it, the operator does), the per-object form tables
  (`ci/where.py`'s data), `pdref-rows.txt` (the `pdref` tier's `--rows` example, named in the tier's comment,
  `ci/run.sh:777`), `wasm_candidate.sh` (`docs/TOOLCHAIN.md`'s tool), `plib/INVENTORY.md` (`plib/inventory.py`'s
  output, generated).
- none (1): `plib/README.md`, the `plib/` runner's documentation (a README is not matched by its basename).
- `harness/testdata/` (47 entries): 40 corpus and leg entries; 5 self-test fixtures (`aeabi-census`,
  `loop-census`, `externals-desc`, `plibtrace-cycle155`, `vfma-cycle91`); 2 probe entries of the `pdref` tier
  (`judge-probes-cycle98`, `-102`, `pdref-rows.txt:10-23`), which the census classes `tool` through
  `irdiff_mode.sh:339`'s probe glob, `pdref-rows.txt` having no reader but the tier's comment.

Left: no task probe and no per-leg checker; nothing was deleted. Two readings rest on a document rather than a line
that runs: the `pdref` tier's two probe entries, through `pdref-rows.txt` (7.3 keeps them as the report-only tier's
example rows), and the OWL dev-test probes, through the operator's `owl/devtest/build.sh`. The script and its output
are the Worker's evidence (`census.py`, `census.out`), with the coverage logs (`cov-behaviour.log`, `cov-code.log`).
