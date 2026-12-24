# The compliance test suite (prototype)

For contributors: users of the compiler do not need it. Runs in the CI image (`ci/container.sh run`), which has
libpd at `/opt/libpd`, a C compiler and Python 3.

    make -C tests check PDLANG=<path to pdlang> [-j N]

builds the goldens and the patches it needs, runs every check and reports each FAIL with its margin.
`ROWS="<pattern> ..."` limits `check` and `golden` to the rows whose name (`<patch>-<mode>`) matches one of the
space-separated shell patterns (`*`, `?`, `[...]`; make's `%` reads as `*`), and their goldens: `make -C tests check
ROWS='p301*'`, `ROWS='%-hvcc'`; the report then counts those rows only, and a pattern that matches no row is an
error. `golden-check ROWS=...` renders the goldens of the matching rows only, `golden-wasm-check ROWS=...` verifies
the hvcc goldens of the matching rows only (an error when they have none). `validate` always checks every file,
whatever `ROWS` is. Other targets:
`golden` (each golden, libpd's or hvcc's, is rendered twice when it is made, by `golden` or `check`, and kept only if
the two renders are identical), `golden-check` (manual: render every existing golden again and compare, e.g. after a
CI image change), `golden-wasm-check` (manual: each hvcc golden against hvcc's emcc build under wasmtime, below),
`validate` (cases/*.mk against deviations.tsv and
`checks/`), `try ROW=<row> CHECK="<check> [args]" [REF=<file>]` (one check on one row against REF, default its libpd
golden, `REF=golden/hvcc<qualifiers>/<patch>.out` for an hvcc one, printed, nothing recorded), `coverage` (behaviour and code coverage, each with an 80% target), `clean` and `realclean`. Builds and results go to `tests/build/`, goldens to `tests/golden/`;
neither is tracked; `make clean` keeps the goldens, `make realclean` removes them too.

Each run of a row's compiled patch (`tools/render.sh`: the native exe or the wasm32 module under wasmtime, its
`--info` run too) has a wall-clock limit, `RENDER_TIMEOUT=<seconds>` (default 300; `make check RENDER_TIMEOUT=60`).
A run past it is killed (`timeout -k`: the process itself, KILL after a 5 s grace), the row's `.log` gets a
`render-timeout <limit>` line after the compiler's `pdlang-rc N`, its audio and trace are left empty, and every
check of the row fails with `FAIL render-timeout: <row> ran past the <limit> s limit (RENDER_TIMEOUT) and was
killed` (`checks/_dsp.py` `timed_out`); `make check` goes on with the other rows. The limit is a recipe variable,
in no golden's prerequisites: setting it re-keys no golden.

`tools/render.sh` runs in the build folder with the environment `rules.mk` sets (its header): `PDLANG_BIN`, the
target's C compiler and `nm`, `SR`, `FRAMES` and the target's host object (`host.o`, ...) in the current directory.
Run by hand without one of them it stops before the compile, exit 2, with a `render.sh: <patch>: missing what
tests/rules.mk sets ...` line and one line per missing setting; run one row through `make check ROWS=<row>` (or
`make try`) instead.

A scratch patch's print trace and audio against vanilla Pd, before it is a row (no row file, no golden): put each
`.pd` in a folder of its own under `$SCRATCH_DIR` (plibpd names a row by its folder), list the paths
(`<dir>/<row>/<row>.pd`, one per line) in a rows file and run `ci/container.sh run python3 tests/tools/plibpd.py --rows
<file> --mode libpd --work $SCRATCH_DIR/<work> --bin <pdlang>` (or `--mode pdlang`). Pd's trace is
`<work>/<mode>/<row>/pd.trace.txt` and pdlang's `<mode>.trace.txt` beside it, the report line says whether they are
line-exact, and `python3 tests/tools/plibpd.py --first-diff <row> --mode <mode> --work <work>` prints where the audio
first differs; Pd's trace is written even when pdlang refuses the row. Its limits are plibpd's (AGENTS.md section
6): 94 host blocks of 512 frames at 48 kHz; host events from a `<stem>.events.txt` beside the patch (one `process
512` line per block, 94; `send NAME 0 v`: a bang or one float, sent at its block's start whatever its delay), else
generated from the receives hvcc lists, as the library leg's; a probe that makes Pd post an error is not line-exact.

- `cases/*.mk`: the rows, one file per object family. One rule per patch; its targets are `<patch>-<mode>` for each
  mode (`libpd`, `pdlang`, `hvcc`) the checks apply to, its prerequisite is the golden, and each recipe line is one
  check with its threshold. A mode that needs other checks (a deviation) gets its own rule for that patch. The
  thresholds live here and nowhere else. The rows of one check (every `snr` row with its threshold, every `trace`
  row): `python3 tools/cases.py --rows-with-check <check> [--match '<pattern> ...'] cases/*.mk` from `tests/`, one
  `<row><TAB><its arguments><TAB><file:line>` line per check line, the derived rows (`-wasm32`, `-hb<N>`, ...)
  included, `--match` as `ROWS=` (exit 1 with a note when no row has it; self-test `tools/test_cases.py`, in `quick`).
- `deviations.tsv`: every check below exact (`exact`, `trace`, `param-info`), with its reason; a derived row is covered
  by its row's line, unless its check is weaker than its row's (`EXT_LIB_TRACE_EXTRA`, `EXT_LIB_WASM32_TOL`, below), which has a line naming
  the derived row. `make validate` fails on a missing or a stale line.
- `checks/`: the checks, one script each, standard library only. A check measures, compares with the threshold it is
  given and, in the suite, writes `build/results/<row>.<check>` (`rules.mk` exports `RESULTS=results`); it exits 0 on
  a FAIL so the other checks still run. Run by hand (`python3 tests/checks/snr <row> <row>.out <golden>.out <dB>`, the
  same arguments as its line in `cases/`) it prints `<row> <check>: PASS|FAIL ...` and writes no file; `RESULTS=<dir>`
  writes `<dir>/<row>.<check>` in its place. `trace-except
  <regex>` is `trace` with the golden's lines matching the regex left out (console posts Pd makes and pdlang does
  not); it fails when no line matches. `trace-extra <regex>` is its mirror: `trace` with pdlang's lines matching the
  regex left out (a post of pdlang's own, a documented limit such as `ext-heap-cap`); it fails when no line of
  pdlang's matches. `trace-differs` is a negative row's check, `trace` negated: it passes iff the row's trace differs
  from the golden's (a line's text or time, or the count), and is written `trace-differs $@ $^ golden/<oracle>/<patch>.out`
  with the other oracle's golden of the row's own patch after `$^`, the golden it compares with (`tools/cases.py`:
  such an argument is made before the row's checks run, as an order-only prerequisite, and `make validate` fails on
  one of another patch); `n136_pd_outlet_order-hvcc` holds that hvcc mode does not give Pd's outlet order (vs
  libpd's golden) beside its `trace` against hvcc's. It needs no `deviations.tsv` line. `link` (the thumbv7em rows, below) passes when the compile and the link both exited 0, from the
  row's `.log`. `decode <cpu>` (an `ARM_CPU` row, below) passes when every instruction of the row's object decodes for
  that CPU (no `<unknown>` in `llvm-objdump -d`). `header` (an `EXT_LIB` patch's `-extlib-thumbv7em` row, below)
  passes when the build's `-emit-header` output, `<row>.h`, names `libpdlang_ext.a` and each `<class>_setup` or
  `setup_<class>` (Pd's hex-escaped name of a class whose name is not an identifier) the object imports
  (`<row>.undef`), and the header of the patch's native build (`-march=x86-64`, `<row>.native.h`,
  which `tools/render.sh` writes beside it) compiles with `gcc` and `g++ -fsyntax-only -Wall -Werror -I include`;
  a refused compile or a missing header fails it. `nolibm` (the `-fmathhost` and `-fmathowl` rows, below) passes when the row's object calls no transcendental libm
  function and imports `pdlang_<name>` for each one the default build calls, from both builds' undefined symbols
  (`<row>.undef`, which `tools/render.sh` writes for every compiled object); a refused compile fails it. `tol
  ch<N>:<measure>=<value>...` (the `-fsingle`, `-fmathowl` and `-fsingleowl` rows, below) holds an inexact build's render within its tolerance of the
  row's own render, per channel and measure (`checks/_tol.py`: `ser_min_db`, `max_abs`, `max_rel`, `max_cents`,
  `spec_max_db`, `mag_min_db`, `tests/tools/inexact/tolerance.py`'s measures, copied); a measure it cannot take (no tonal
  window for `max_cents`) fails as `not measured`. `fma` holds
  hvcc mode's fused multiply-add and fast-math bars on a `-hvcc` row's build and on its derived wasm32 and thumbv7em
  builds (below, "The forms sig leg in the suite"). `param-info` compares the row's host-parameter descriptors with hvcc's (the `-info` golden qualifier,
  below). `refused <text>` passes when pdlang refused the patch with a diagnostic holding `<text>`; `warned
  <text>` is its mirror for a box pdlang drops instead (the `dropped-box` warning): it passes when the patch compiled
  with a warning holding `<text>` (`ctlvec-test-tabread_no_args-hvcc`). Both read the row's `.log` and take a
  `deviations.tsv` line. The driver prints each message whole on its line and each note as a fact of its own (it
  wraps only on a terminal, docs/CLI.md "Diagnostics"); in both checks a line break still reads as a space or as nothing. `compiles`
  passes when the compile exited 0 (the row's `.log`): it judges that the patch builds, not what it does, takes no
  `deviations.tsv` line, and `tools/coverage.py` counts it, as `refused`, as no behaviour (`cases/vanilla.mk`,
  below). `trace-trim` is `trace` with the spaces at the end of each line not compared
  (Pd's `binbuf_eval` post `NAME: no such object ` ends in one, pdlang's does not); it fails when no golden line
  ends in a space. The trace checks compare each line atom for atom as text, except that a NaN
  atom (`nan`, `-nan`, any case or payload) equals any NaN atom (the NaN rule). `trace-value <tol>` is `trace` with two number
  atoms equal when they differ by at most `<tol>` of the larger (relative), for a print one binary32 ulp from Pd's
  (Pd prints 6 significant digits, so an ulp can move the last digit: `1e-5`). The audio checks `exact` and `snr`
  hold the same NaN rule: a NaN sample equals any NaN sample, an infinity only itself (`snr` is taken over the
  samples finite on both sides). `snr` compares the unrounded worst-channel dB with the bar but prints it rounded to
  2 places, so a hand-written bar is the printed value rounded down to 0.01 dB (`tools/mkrows.py` floors the same way):
  a bar equal to a value printed rounded up fails. `python3 tests/checks/_dsp.py --self-test` tests these compares and runs `refused`
  / `warned` on the driver's logs and on one a terminal broke inside a word (the `tests` leg runs it).
- `patches/`: the test patches, one folder per row family: `patches/<family>/` holds the patches of
  `cases/<family>.mk`, their `.events` files and the abstractions they load (Pd and pdlang
  look for an abstraction in the patch's own folder). A row's output and its goldens depend on the abstractions its
  patch loads, directly or through another abstraction (`tools/absdeps.py`: each box's class looked up as
  `<class>.pd` in the folder of the file holding it, the root patch's `declare -path` folders and the root patch's
  folder; `rules.mk` includes the list as `$BUILD/absdeps.mk`, written again when a `.pd` of `patches/` changes), so
  a changed abstraction renders those rows and goldens again; `make validate` fails on a class that resolves to no
  file and is no class pdlang knows (vanilla Pd's, an external descriptor's, hvcc's library abstractions), naming
  the patch and the missing file, except in a patch whose row expects a refusal (`refused`, `warned`). `python3
  tests/tools/absdeps.py --self-test` tests the lookup (the `tests` leg runs it). An abstraction several families
  load is in `patches/shared/`,
  with a link `../shared/<name>` to it in each of their folders. A name is unique across the folders (a row
  `<patch>-<mode>` finds its patch through `rules.mk`'s VPATH over them): name a patch with a prefix, never after an
  object; `t_delays.pd` / `t_delays_long.pd`, hvcc's abstractions, keep their names because the `sigexpr-` and
  `hvcyclone-` patches name them (in `patches/shared/`), as do `variable_args.pd` and the sub-folder `patches/ctlvec/abs/` the `ctlvec-` patches load (hvcc's
  own layout: `declare -path abs`, a box `abs/load_another`). A new patch goes in its family's folder; `python3 tests/tools/relocate.py` moves a file that is not
  there (a flat file, or an abstraction a second family also loads) with `git mv` and rewrites the `tests/patches/`
  paths that name it in the tracked files; `--check` lists both and exits 1, and exits 2 on a file of no kind it knows
  (`relocate.py`'s docstring: a row's patch, an `.events` file beside its patch, a sub-folder of abstractions, an
  abstraction; any other file beside a patch, as a patch's attributes are arguments in its row file, below). `make
  validate` fails on a file directly in `patches/`, a folder of no family, a name in two folders or a row's patch
  outside its family's folder, and runs `relocate.py`'s placement check: a stray file, an `.events` file with no patch,
  a file outside its folder or a missing link fails it (the stale references need git, so only `--check` lists them). A
  patch with no `dac~` of its own whose audio a row checks (`patches/sigexpr/`: `expr~` printed
  through `snapshot~`) is rendered on both sides from a tapped copy, `$BUILD/tap/<patch>.pd` (`tools/tap.py`, run by
  `rules.mk`: a `dac~` on every outlet of every top-level `expr~` / `fexpr~`, which changes no print), with that
  folder's abstractions beside it; the file in `patches/` stays verbatim. The soundfiler patches (`patches/soundfiler/`,
  `cases/soundfiler.mk`; their generator is kept outside this repository) read `../snd/<file>`: no sound file is
  committed, `tools/gen_sounds.py` writes them from formulas into `$BUILD/snd/`, and both sides render a copy,
  `$BUILD/sf/<patch>.pd`, so `snd/` is the folder beside the copy's; their goldens depend on `gen_sounds.py` too. The
  six `t101_` patches of the hvcc-mode table rows (`cases/tabsighv.mk`, `patches/tabsighv/`) are copies of
  earlier hvcc-mode `tabwrite~` probes.
  A compiled patch that imports `pdlang_host_load` (a load-time read the object does not embed) is linked by
  `tools/render.sh` with the reference host's loader, `examples/host-c/pdlang_soundfile.c`, which reads
  `$PDLANG_FILE_DIR/<name>`, PDLANG_FILE_DIR the copy's folder. `host.c` runs a compiled patch; `oracle/libpd_render.c` renders the libpd goldens (a `HOST_SEND` patch's: `oracle/libpd_hostsend.c`, below; the hvcc goldens: below).
  A patch pdlang builds with a hosted C external (`lrshift~` in the `p331` rows; Pd's built-in externals `lrshift~`,
  `bob~` and `choice` are the family `cases/externals.mk`, `loop~` the `p301` rows of `cases/extpath.mk`) is linked by `tools/render.sh` with the
  externals runtime and the external's own C from `externals/src/`, built with libpd.a's flags when libpd.a has the class. A C
  external's post reaches `host.c` as a print labelled `pdlang_post`, written as the console line Pd's trace holds.
  A post made outside a message (in `pdlang_init` / `pdlang_init_blocks`: a box left inert, a `HOST_HEAP` below the
  boxes' minimum, a constructor's own) reaches only a print hook given to `pdlang_ext_set_print` before the init:
  `host.c` gives one (a weak reference, null for an object without C externals, so the host links natively, with
  wasi-sdk's clang and with arm-none-eabi-gcc) and writes such a post as a post inside a message, at the frame of the
  block being processed (0 during the init), so a constructor's post is in the trace as in Pd's (pdlang-else's
  `trig.delay2` row) and so is a heap below the minimum (`p364_heap_below_min`, a `trace-extra` row: Pd has no such
  heap). A post a class's setup makes goes to the runtime's process-wide hook only, never to a ctx's: the linked-C
  oracle calls each setup right after `libpd_init()`, while libpd's start-up print hook drops every post (`ORACLE_C`,
  below), so no Pd trace holds one (pdlang-cyclone's `maximum~`, `minimum~`, `pow~` and `clip~` post in theirs). Both
  render `FRAMES` (48128, about 1 s at 48 kHz) stereo frames and feed an `adc~` the same two input channels,
  `input.h` (4096 deterministic frames, then silence), so a patch reading `adc~` compares exactly.
- Host events: a patch's optional `patches/<family>/<patch>.events` holds one event per line, `<frame>[+<delay ms>] float
  <receive> <value>`, `<frame>[+<delay ms>] bang <receive>` or `<frame>[+<delay ms>] list <receive> <value> [<value>
  ...]` (1 to 16 values) or `<frame>[+<delay ms>] msg <receive> <atom> [<atom> ...]` (1 to 16 typed atoms, each
  `f:<value>`, `s:<symbol>` or `b`: the atoms of one host-ABI-2 send, `docs/DESIGN-host-abi.md` section 2),
  the frame a multiple of 64, the lines in order of frame (`events.h`; `make validate` checks the form). Every
  renderer sends each event before the 64-frame block (Pd's tick) that starts at its frame (a host-block row's, below:
  before the first host block that starts at or after it), events of one frame in
  file order: the libpd oracle with `libpd_float` / `libpd_bang` / `libpd_finish_list`, the hvcc oracle with
  `hv_sendFloatToReceiver` / `hv_sendBangToReceiver` / `hv_sendMessageToReceiver`, `host.c` with
  `pdlang_send(ctx, index, delay, atoms, n)`, the index the name's input entry in `pdlang_param_info` (a bang n = 0
  atoms, a float or a list float atoms). Such a patch
  is compiled with `--host-receive-all`, so its plain receives take the events; a name the build does not expose (or
  no object of the patch binds, on Pd's side) fails the render with a message naming it. A `$0` receive is named as
  pdlang expands it, the name a host finds in `pdlang_param_info` (the root canvas `1001-y`, the k-th abstraction
  instance `<1001 + k>-x`): the libpd oracle maps a receive name led by a number 1001..1999 and `-` to Pd's numbering by
  adding `libpd_getdollarzero(patch) - 1001` (`map_dollar_zero`), as Pd counts the same canvases from its own root
  number (`cases/hostabi.mk`'s `phab_dollar0`, `phab_dz_root`). A list's receive may
  instead be an hvcc receiver hash, `0x` and up to eight hex digits (hvcc's hash of the name: `0x67e37ca3` is
  `__hv_notein`, as hvcc's own `tests/src/test_midi.cpp` addresses the MIDI receivers): hvcc's side sends to that
  hash unchecked and drops a send no receiver takes; `host.c` sends with `pdlang_send` to the index of the input
  entry whose name has that hash (it computes hvcc's hash of each entry's name), and skips an event whose hash no
  entry has (the patch binds no such receiver), printing the count of skipped events to stderr. A receive written `!<target>` marks an event the host expects
  refused: `host.c` sends it with `pdlang_send` to `<target>`, `#<index>` (any integer index) or the index of the
  descriptor entry of that name whatever its type, and fails the render (exit 3) unless the answer is 0; both oracles
  send nothing for it, so the golden is the trace without it (`cases/hostabi.mk`'s `phab_range`, an index out of
  range, and `phab_outidx`, an output entry's index). An event's `+<delay ms>` is
  the delay argument of `hv_sendMessageToReceiver` and `pdlang_send` (hvcc's side sends a delayed bang or
  float as the one-element message `hv_sendBangToReceiver` / `hv_sendFloatToReceiver` builds): the message runs at
  the block's start plus that delay, truncated to a sample, a time inside a tick. Pd has neither (`libpd_render.c`
  fails on a hash or a delay), so only an hvcc-golden row's patch uses them (`cases/hvmidi.mk`, `cases/hvfmidi.mk`, `cases/hvparam.mk`). The file is a prerequisite of the
  patch's golden and of its rows' outputs. The `tabsig.mk` rows use it for the OWL channel names (`Channel-Push`,
  `Channel-A`, `Channel-B`); `pevents_rprint` tests it.
  A `msg` event's atoms mean what they mean in the mode. On Pd's side a leading symbol is the selector:
  `libpd_render.c` sends `s:symbol s:foo` with `libpd_symbol`, `s:set f:3` with `libpd_finish_message(name,
  "set")` (the rest as its atoms), and one bang, one float or a list of atoms led by a float with `libpd_bang` /
  `libpd_float` / `libpd_finish_list`; a bang among other atoms has no Pd form and fails the render, as a hash or a
  delay does. hvcc has no selector: `hvcc_render.c` sends one atom with `hv_sendSymbolToReceiver` /
  `hv_sendBangToReceiver` / `hv_sendFloatToReceiver` and any other msg (or one with a delay) as an `HvMessage` whose
  element i is atom i, typed, with the event's delay. `host.c` sends a msg to a name with `pdlang_send` as its typed
  atoms (one of one bang as a bang, n = 0); the module takes floats and a bang only, so a symbol or a bang among
  other atoms is refused and fails the render (exit 3). A msg to a hash is sent the same way, to its entry's index.
  A name or hash is the receive as for a list. The rows that use symbols and selectors are `cases/hostabi.mk`'s,
  written but not enabled (each line behind `#off`) until the module takes them.
- GUI events (`-fhost-gui`, `docs/DESIGN-host-gui.md` section 5): a `HOST_GUI` patch's optional
  `patches/<family>/<patch>.gui` (`gui_events.h`) holds its user actions on its boxes, one per line,
  `<frame>[+<delay ms>] gui <id> [<atom>...]` (`pdlang_gui_input` on the box of that id path, `12` or `7/3`, with 0 to
  16 atoms `f:<value>` / `s:<symbol>`: none for a bng's or tgl's click) or `<frame>[+<delay ms>] click <id>`
  (`pdlang_box_click` on a message box), `!<id>` or `!#<index>` for one the host expects refused, the frame a
  multiple of 64, in order (`make validate` checks the form); each is performed before the block that starts at its
  frame, after that block's `.events` events. The rows of such a patch render with `host-gui.o` (`host.c` built with
  `-DHOST_GUI`: the ids mapped through `pdlang_box_info`, each event performed, each `pdlang_host_gui` call a trace line
  `<ms>\tgui <id>: <atoms>`) and are judged against `golden/libpd-gui/<patch>.out`, the GUI oracle's render
  (`oracle/libpd_gui.c`, the binary `libpd_render_gui`: `libpd_render.c` included unchanged, plus the same actions on
  the Pd objects by their place in the canvas's `gl_list` and, after each tick's console lines, a display line for
  each box whose value changed, every value box after the first tick). Only that golden rule lists the oracle's
  files, so the other goldens' cache keys do not move with them. The rows are `cases/hostgui.mk`'s, `#off` until the
  module defines the run-time half: `make golden/libpd-gui/<patch>.out` (with the usual `GOLDEN_CACHE`, `BUILD`,
  `GOLDEN`) renders one golden directly, as `make golden` skips a `#off` row's. Every row of a `HOST_GUI` patch
  renders and is judged against that golden, so such a patch has no `refused` row: within it only a user action can
  be refused (`!<id>` in its `.gui`), and a build warning is a `warned` check beside `exact` (`cases/hostgui.mk`'s
  `phg_dead`). A patch `-fhost-gui` refuses at compile time has no row form (a `refused` check takes no golden, and
  `COMPILE_ONLY` none but `compiles` / `refused`): its refusal is pinned by a unit test
  (`crates/pdlang-control/src/control/hostgui/hostgui_tests.rs`, `crates/pdlang-codegen/src/lower/abi/hostgui_tests.rs`).
- MIDI output (`noteout`, `ctlout`, `bendout`, `pgmout`, `touchout`, `polytouchout`, `midiout`): the pd modes lower
  each class through hvcc's abstraction of it, which ends in a host send (`__hv_noteout`, ...). A `HOST_MIDI` patch's
  rows run the host with `--sends` (each host send a trace line, `<ms>\tsend 0x<hash>: <floats>`) and are judged
  against `golden/libpd-midi/<patch>.out`, the MIDI oracle's render (`oracle/libpd_midi.c`, the binary
  `libpd_render_midi`: `libpd_render.c` included unchanged, plus libpd's MIDI output hooks, each call printed at once
  as that line: the hash of the abstraction's send, the values in its `[pack]` order, the channel 0-based, a
  `midiout` byte one line each and no port). Only that golden rule lists the oracle's file, so the other goldens'
  cache keys do not move with it. The rows are `cases/pdmidi.mk`'s.
- Arguments: a patch that deviates from the default in how its rows render or which rows derive from it has one
  line per attribute near the top of its row file `cases/<family>.mk`, `<NAME>.<key> := <value>` (`tools/cases.py`
  `ARGS`; make reads them as variables, `rules.mk` includes the row files), written only for such a patch. A patch
  with an argument or a qualified golden (below) has its row file as a prerequisite of its rows' outputs, as each
  `-hvcc` row against an hvcc golden has. `make validate` fails on another `NAME.<key> :=` line, on a key that names
  no patch of the file's rows, and on a value not in its form (each below).
  - `RECEIVE_ALL.<patch> := 1`: a patch without host events whose build without `--host-receive-all` differs from
    the one its checks need (a plain receive that, only when exposed, sends a box the static schedule refuses to the
    run-time queue: `p155e_inlet`, `p155g_abs`, and the `vanobj.mk` rows its comments name); `tools/render.sh` then
    builds it with `--host-receive-all` and no events. Only pdlang's side reads it, not the golden. `make validate`
    fails on one whose patch has a `.events` file. As `WERROR` and `COMPILE_ONLY` (and `HOST_BLOCKS`), its key may be
    the row file's own family, `RECEIVE_ALL.vanilla := 1`, for every patch of the file's rows (`tools/cases.py`
    `FAMILY_ARGS`; a patch's own line comes first). `tools/irrows.py` reads both, so an irdiff compiles a
    family-wide one's patches with `--host-receive-all` too.
  - `WERROR.<name> := <warning>...`: a patch (or family) whose rows build with `-Werror=<warning>` for each
    (`cases/vanilla.mk`: `dropped-box dropped-unknown-class`, so a box the build would drop is an error, as the
    vanilla inventory compiled its probes). `make validate` fails on a name that is not in docs/CLI.md's "Warnings"
    table, or on a name given twice. An irdiff compiles at the default, where such a box warns.
  - `HOST_MULT.<name> := <K>`: a patch (or family) whose rows build with `--host-block-multiple=<K>` (docs/CLI.md),
    in every mode and on every target, so its sample loops have no remainder code (`cases/hostmult.mk`: hvcc's
    test-osc at 8, a pd-mode probe at 4). The suite's host calls with 64 frames, which keeps the promise for every
    `K`; a host-block row (`HOST_BLOCKS`) of such a patch would break it unless its `N` is a multiple of `K`. Its rows
    are judged against the goldens of a build without the flag: the flag never moves the output of a host that keeps
    the promise. As `HOST_ATOMS`, an irdiff compares such a patch at the default.
  - `HOST_HEAP.<patch> := <B>`: a patch with C externals whose rows' host gives a C externals heap of B bytes (a
    multiple of 16, at most 1 GiB) in place of the compiler's minimum: `tests/host.c --heap B` places the ctx's blocks
    itself (`pdlang_block_info`, one 16-aligned allocation each) and calls `pdlang_init_blocks` with a heap of B
    bytes apart, where the host without it calls `pdlang_init`, which places `pdlang_heap_size()` bytes after the
    blocks (docs/STATE-ABI.md "Blocks"). It is a host argument, on every target a row runs on (native and wasm32;
    a thumbv7em row only links): the object, its IR and the golden are those of the patch without it, so a heap a
    message of a run-time size needs (pdlang-else's `mov.avg~` rows: a `size` from a host event, dropped at the
    minimum, exact with a larger heap) is the host's, as on a device. The host refuses (exit 2) a value that is not
    such a multiple.
  - `COMPILE_ONLY.<name> := 1`: a patch (or family) whose rows judge only the compile: `tools/render.sh` stops after
    the compile and its `.log`, linking and running nothing (empty audio and trace, as for a refused compile).
    `make validate` fails on another value, and on such a patch's row that names a golden or has a check other than
    `compiles` and `refused`.
  - `EXT_PATH.<patch> := <folder>`: a patch with a class pdlang has no built-in descriptor for (`byogain~`, the
    `cases/extpath.mk` `p365` rows), the descriptor folder relative to `ROOT_DIR`, the repository root by default
    (`crates/pdlang-control/testdata/extpath/descriptors`); `tools/render.sh` then builds it with `--ext-path=<that
    folder>` and links the class's C as for a built-in external (above). Only pdlang's side reads it: libpd carries
    the class itself, or an `ORACLE_C` argument links it into the oracle. Per patch, not per family, so a row of any
    family can load a descriptor. Each descriptor of the folder (`*.desc`) is a prerequisite of the patch's rows'
    outputs, so a row renders again when one changes (a regenerated descriptor), the rows of every patch naming
    that folder and no other; no golden takes them. `make validate` fails on a value that is not one folder under
    `ROOT_DIR`.
  - `HOST_ATOMS.<patch> := float`: a libpd / pdlang patch whose receivers must take floats only, and a bang only as
    an `@hv_event` receiver (`phab_h3float`: its bang and `symbol` events are `!` events); `tools/render.sh` then
    builds it with `--host-atoms=float` (docs/CLI.md). `make validate` fails on another value and on a patch with no
    libpd or pdlang row. `tests/tools/irdiff_mode.sh` does not read it (`tools/irrows.py` lists the patch with
    `render.sh`'s receive rule and ext path only), so an irdiff compares such a patch at the default, `all`.
  - `HOST_PENDING.<patch> := <K>`: a patch whose rows bound the host messages pending at once (`phab_pend`: its
    events past the bound are `!` events); `tools/render.sh` then builds it with `--max-host-pending=<K>` (docs/CLI.md)
    in every mode. `make validate` fails on a value that is not an integer 1..65535 other than the default 256, and on
    a patch with no `.events` file. As `HOST_ATOMS`, an irdiff compares such a patch at the default.
  - `HOST_MAX_ATOMS.<patch> := <N>`: a patch whose host messages hold up to N atoms (`phab_list6` at 8: its 6-float
    lists; `phab_list6d` keeps the default 4, so the same lists are `!` events); `tools/render.sh` then builds it with
    `--max-host-atoms=<N>` (docs/CLI.md) in every mode. `make validate` fails on a value that is not an integer 1..12
    other than the default 4, and on a patch with no `.events` file. As `HOST_ATOMS`, an irdiff compares such a patch
    at the default.
  - `HOST_SEND.<patch> := <name>[,<name>...]`: a libpd / pdlang patch whose plain sends (and `;` parts) to those names
    also go to the host (`phab_hsend`); `tools/render.sh` builds it with `--host-send=<names>` (docs/CLI.md) and runs
    `host.c --sends`, and its libpd golden is rendered by the host-send oracle (`oracle/libpd_hostsend.c`, the binary
    `libpd_render_hostsend`: `libpd_render.c` included unchanged) with `--sends <names>`: it binds each name
    (`libpd_bind`) before the patch opens, so a message the patch sends to it at load (`phab_hsfed`'s loadbang into
    `[s x]`) is traced, and again once it is open, after the patch's receives, so first in Pd's bind list for the
    run-time messages; each message to a name is a trace line in `host.c --sends`'s form, `<ms>\tsend 0x<hash>:
    <floats>` (hvcc's hash of the name). A load-time message to a name a receive of the patch also binds reaches that
    receive before the host, the reverse of pdlang's order. Only these goldens' rule lists the oracle's file, so the
    other libpd goldens' cache keys do not move with it (a `HOST_GUI` patch's golden is the GUI oracle's, which binds
    the names after the open). The names decide the golden's trace, so the patch's row file is a prerequisite of its
    libpd golden. `make validate` fails on an
    empty name, more than 16 names, and a patch with no libpd or pdlang row or with a -hvcc row (hvcc's oracle has no
    such hook).
  - `HOST_GUI.<patch> := 1`: a libpd / pdlang patch built with `-fhost-gui`, its rows rendered with `host-gui.o` and
    judged against `golden/libpd-gui/<patch>.out` ("GUI events" above). `make validate` fails on another value, on a
    patch with no libpd or pdlang row, with a `-hvcc` row or a host-block row (its `#off` rows count), on such a
    patch's row judged against another golden (a `refused` row, which has none, included: a refusal under the flag
    is a unit test's, "GUI events" above), and on a `golden/libpd-gui/` golden of any other row.
  - `HOST_MIDI.<patch> := 1`: a libpd / pdlang patch with MIDI output objects, its rows' host run with `--sends` and
    judged against `golden/libpd-midi/<patch>.out` ("MIDI output" above). `make validate` fails on another value, on
    a patch with no libpd or pdlang row, with a `-hvcc` row, a host-block row or a `HOST_GUI` argument, on such a
    patch's row judged against another golden, and on a `golden/libpd-midi/` golden of any other row.
  - `ORACLE_C.<patch> := <setup>=<source.c> ...`: a libpd / pdlang patch whose classes come from C that libpd does
    not carry (an externals library's, another repository's: "Running another repository's rows" below), each
    source relative to `ROOT_DIR`. Its rows are judged against `golden/libpd-c/<patch>.out`, the linked-C oracle's
    render (`oracle/libpd_c.c`, a binary per patch, `$BUILD/oracle-c/<patch>/libpd_render_c`: `libpd_render.c`
    included unchanged, with the sources compiled by `$(CC) -O2 -w -DPD` against libpd's headers and linked in, and
    each setup called right after `libpd_init()`, before the patch opens, while libpd's start-up print hook still
    drops every post, so a setup's console lines are no part of the trace). `tools/render.sh` links the same source
    for each of those setups the patch's build imports (a class pdlang hosts through its externals runtime, built at
    `-O2` as there), before it looks in `externals/src/`. The golden's key holds the oracle's files, the sources and
    the include folders' headers (up to two folders deep); only that golden rule lists them, so the other goldens'
    keys do not move with them. The same files (with the patch's `ORACLE_SHARED` sources) are prerequisites of the
    patch's rows' outputs, so its rows render again when one changes; the golden is rendered again only when one's
    content changes (its key). The argument values are an input too: the patch's `ORACLE_C`, `ORACLE_SHARED`,
    `ORACLE_INC` and `ORACLE_ONLY` values are kept in a stamp, `golden/libpd-c/<patch>.args`, rewritten only when
    they differ from it, which the oracle binary, the `EXT_LIB` library, the rows' outputs and the golden depend on:
    a value that adds a file older than them, or drops one, rebuilds them all in the same `BUILD` and `GOLDEN`,
    and a run with the values unchanged rebuilds nothing. The stamp is no part of the golden's key. `make try` takes that golden as its default `REF`. `make validate` fails on an item
    not `<setup>=<source.c>`, a setup named twice, a source that is no file under `ROOT_DIR`, a patch with no libpd
    or pdlang row, with a `HOST_GUI` or `HOST_MIDI` argument or a host-block row, on such a patch's row judged
    against another golden, and on a `golden/libpd-c/` golden of any other row.
  - `ORACLE_INC.<name> := <folder>...`: the include folders, relative to `ROOT_DIR`, of both sides' builds of a
    patch's `ORACLE_C` sources (first on the include path); its key may be the row file's own family, as
    `RECEIVE_ALL`'s. `make validate` fails on a folder that is not one under `ROOT_DIR`.
  - `ORACLE_SHARED.<patch> := <source.c>...`: the library's shared sources, relative to `ROOT_DIR`, that the
    patch's `ORACLE_C` classes call (helpers defining no setup: ELSE's `random.c`, `buffer.c`, a manifest's `shared`
    lines). Each is compiled once and linked beside the classes into the oracle, into `tools/render.sh`'s native
    link (built with `-ffunction-sections -fdata-sections` and linked with `-Wl,--gc-sections`, so a helper that
    calls what the runtime does not define, a Pd array's, drops out when no class reaches it) and, as `--shared`, into
    the patch's `EXT_LIB` library (its native and wasm32 links then with `-Wl,--gc-sections` too). A patch's own
    argument only, so only its golden's key holds the sources. `make validate` fails on a source that is no file
    under `ROOT_DIR`, a source named twice, and on the argument for a patch with no `ORACLE_C` argument.
    `tools/render.sh` builds a patch's classes and shared sources with `-Dtime=pdlang_ext_time`, as
    `externals/build.sh` builds a library: a class's `time` is the externals runtime's clock, which reads 0 (`extrt.c`
    `pdlang_ext_time`), so a class that seeds a generator from the clock draws the same numbers natively as for a
    target. The allocator's flags of that build are left out: a class's blocks come from libc there.
  - `ORACLE_ONLY.<patch> := <source.c>...`: sources, relative to `ROOT_DIR`, that only the oracle links, beside the
    patch's `ORACLE_C` classes: the oracle's stand-in for what pdlang's externals runtime gives the classes. ELSE's
    `tests/suite/clock0.c`, a `time` that reads 0, is one: it gives the oracle the runtime's clock in place of the C
    library's wall clock (`moog~`, seeded from `time(NULL)` with no `seed` method). In pdlang's builds, whose classes
    call `pdlang_ext_time`, it would define that symbol a second time beside the runtime's (a duplicate symbol at the
    link). The golden's key holds them; `make validate` fails as on `ORACLE_SHARED`, and on a source that is one of
    the patch's `ORACLE_SHARED` sources too.
  - `ARM_CPU.<patch> := cortex-m7`: the patch's hvcc-golden row also derives `<patch>-hvcc-thumbv7em-m7`, its
    thumbv7em build with `-mcpu=cortex-m7`, linked with `host.c` by `arm-none-eabi-gcc` for the Cortex-M7
    (`-mcpu=cortex-m7 -mthumb -mfloat-abi=hard -mfpu=fpv5-d16 --specs=nosys.specs`, OwlProgram's OWL3 flags), never
    run, with the checks `link` and `decode cortex-m7` (every instruction of `<row>.o` decodes for that CPU in
    `llvm-objdump -d --triple=thumbv7em-none-eabihf --mcpu=cortex-m7`, no `<unknown>`; the M7 has double precision,
    so `.f64` is allowed). `hvsignal-test-osc` has it: the full gate's Cortex-M7 link of `test-osc.pd` moved here.
    `make validate` fails on another CPU and on a patch with no `-hvcc` row against its hvcc golden.
  - `EXT_LIB.<patch> := 1`: a patch with C externals (`cases/externals.mk`'s `pextlib_*`) whose `-pdlang` row also
    derives three rows no row file writes, each linked with the C externals library a user links,
    `externals/build.sh native|wasm32|arm <outdir>` (`libpdlang_ext.a`: every built-in class and no runtime, which the
    object carries; for a patch with an `ORACLE_C` argument, a library of those classes alone: "Running another
    repository's rows"),
    in place of the classes `tools/render.sh` builds for a native row (`tools/cases.py` `ext_lib_rows`, their rules in
    `$BUILD/derived.mk`). The three libraries are built once a run into `$BUILD/extlib/<target>/` (`rules.mk`), an
    order-only prerequisite of the rows' outputs, and again when a file of `externals/` they are built from changes.
    `<row>-extlib` is the row's build for `-march=x86-64` (a CPU with fused multiply-add would round the patch's own
    code otherwise than wasm32) linked with the native library, judged `exact` and `trace` against the row's own
    render, `<row>.out` (the library builds each class at `-O2` with IEEE arithmetic, the row's render a class
    libpd.a has with its `-O3 -ffast-math`: the same bits for `lrshift~` and `choice`); `<row>-extlib-wasm32` its
    wasm32 build linked with the wasm32 library (and `-lsetjmp`, the runtime's longjmp) and run under wasmtime, `exact`
    and `trace` against `<row>-extlib.out`, so the two targets render bit for bit alike and post the same lines (the
    heap-full post of `pextlib_f_choice_heapfull`, which its `-pdlang` row's `trace-extra` finds, is in both);
    `<row>-extlib-thumbv7em` its thumbv7em build with the OWL device flags (`-fmath=host -fprecision=single
    -emit-header`) linked with the arm library and `-Wl,--gc-sections` by `arm-none-eabi-gcc`, never run, the checks
    `link` and `header` (below). `make validate` fails on another value, on a patch with no `-pdlang` row, and on a
    patch with a `bob~` box (libpd.a builds its filter with `-O3 -ffast-math`, which moves its last bits: its
    `-extlib` row could not be exact); its summary counts the rows, and `ROWS='%-extlib*'` selects them.
    `make extlib` (no `PDLANG` needed; `ci/run.sh`'s tests leg runs it before `validate check`) builds the same three
    libraries in `$BUILD/extlib/` and the runtime alone (`externals/build.sh --extrt-only`) in `$BUILD/extrt/`, and
    checks what judges no row (`tools/extlib.sh`): `externals/build.sh classes` equals the descriptors of
    `externals/descriptors/`; each library holds every class and no runtime (no `extrt.o` member, no `gensym`); the
    runtime's own formatter equals `vsnprintf` (`externals/test_extrt_fmt.c`); the arm library and runtime reference no
    stdio, heap or syscall symbol (`arm-none-eabi-nm -u`); the arm `extrt.o` defines no `extrt_state` and its `.bss` sections sum
    to under 2,048 bytes (`arm-none-eabi-size -A`, printed as `extlib: arm extrt.o: .bss <n> B (...)`: the runtime's
    state is the patch's `externals` block); `externals/build.sh --pools-from` is a usage error naming that block; the
    classes fit the symbol table and perform chain a thumbv7em patch's block is laid out for
    (`externals/ext_pool_check.sh` and its `--self-test`; the object pool, methods and signals are information lines,
    sized per patch); and four ctxs of three objects with externals in one process (`externals/test_extrt_two.c`:
    `p250_e_lrshiftbob` under `--symbol-prefix=a_`, `p259g_two_boxes` under `b_`, `p250_e_lrshiftbob` unprefixed twice)
    render, block by block in turn, each bit for bit as its patch alone, a failure of one runtime state counted in that
    state only, linked with `libpdlang_ext.a` and no runtime library (each object carries the runtime: the program
    defines `gensym` once, from the objects; one object carrying a runtime of the next ABI version fails the link on a
    duplicate `gensym`). It ends `extlib: <n> passed, 0 failed`.
  - `EXT_LIB_TRACE_EXTRA.<patch> := <regex>`: an `EXT_LIB` patch whose `<row>-extlib` row is judged `trace-extra`
    with that regex in place of `trace` (`tools/cases.py` `ext_lib_rows`; its `-extlib-wasm32` row keeps `trace`
    against it, both posting): for a class built from another repository's C, whose `malloc` and `realloc` are
    libc's in the `-libpd` and `-pdlang` rows and the externals runtime's heap only in the library build, a message
    that heap cannot hold is dropped with one post there alone (pdlang-else's `pel_hq_avg_size`, docs/DESIGN-compat.md
    `ext-heap-cap`). The written rows stay `trace`, so the derived row's check is weaker than its row's: a
    `deviations.tsv` line names it, `<patch>-pdlang-extlib trace-extra` with its reason, and `make validate` fails
    without it (`tools/cases.py` `weakened_rows`; a line naming any other derived row is stale, as before).
  - `EXT_LIB_WASM32_TOL.<patch> := ch<N>:<measure>=<value>...`: an `EXT_LIB` patch whose `<row>-extlib-wasm32` row's
    audio is judged by `tol` within those limits (`checks/tol`'s measures) in place of `exact` against the `-extlib`
    row's render, its `trace` kept: for a class whose maths calls a libm or compiler-runtime function that wasi-libc
    and compiler-rt round otherwise than glibc and libgcc, so the wasm32 build is not bit for bit the native one.
    pdlang-else's `pel_l_blsaw` is one: `bl.saw~`'s constructor builds blep.h's pole table with `cexpf` and `float
    complex` division (`__divsc3`), and 15 of 1,024 `cexpf` values and 17 of 32 quotients differ in their last bits
    between the two, so its wasm32 render is at most 7.15e-07 from the native one (147 dB), judged
    `ch0:max_abs=1e-6 ch1:max_abs=1e-6`. A check weaker than its row's: a `deviations.tsv` line names it,
    `<patch>-pdlang-extlib-wasm32 tol` with its reason (`weakened_rows`, as for `EXT_LIB_TRACE_EXTRA`), and
    `make validate` fails without it or on a limit `tol` does not take.
  - `EXT_LIB_REFUSED.<patch> := <target> <text>`: an `EXT_LIB` patch whose class pdlang builds into
    `libpdlang_ext.a` but refuses to lower on one target (`wasm32` or `thumbv7em`, `tools/cases.py`
    `EXT_LIB_REFUSE_TARGETS`), so that target's derived row, `<row>-extlib-<target>`, is a `refused` row holding the
    text (the compile exits non-zero, `tools/render.sh` links and runs nothing) in place of its other checks; the
    other derived rows keep theirs. `fiddle~` is one: its analysis's stack frame of about 166 KB is refused on
    thumbv7em (docs/DESIGN-extra-fft.md), so `p368a_tone`'s `-extlib` and `-extlib-wasm32` rows render and its
    `-extlib-thumbv7em` row pins the refusal. A refused row is weaker than its row's checks: a `deviations.tsv` line
    names it, `<patch>-pdlang-extlib-<target> refused` with its reason (`weakened_rows`). `make validate` fails
    without it, on another target (`native` too: the native build is the `-pdlang` row's own, which renders), on no
    text after the target or a `$` in it (make reads the row file), on a patch with no `EXT_LIB` argument, and on a
    `wasm32` refusal of an `EXT_LIB_WASM32_TOL` patch.
  - `EXT_LIB_WASM32_STACK.<patch> := <bytes>`: an `EXT_LIB` patch whose `<row>-extlib-wasm32` module
    `tools/render.sh` links with a stack of that many bytes (`-Wl,-z,stack-size=<bytes>`) in place of wasm-ld's
    default 64 KiB, its checks unchanged: for a class whose stack frame that stack does not hold, which traps
    (an out-of-bounds memory access) as the stack pointer passes the start of linear memory. `p368a_tone` has
    `262144`: `fiddle~`'s `sigfiddle_doit` frame of about 166 KB traps at 64 and 128 KiB and renders bit for bit as
    the native `-extlib` row from 192 KiB, so a wasm32 host of a `fiddle~` patch links a stack that large too.
    `make validate` fails on a value that is no multiple of 16 past 65536, on a patch with no `EXT_LIB` argument,
    and on one whose wasm32 build is refused (`EXT_LIB_REFUSED`).
  - `WASM_GOLDEN.<patch> := 1`, `FMATH_HOST.<patch> := <check>...` and `HOST_BLOCKS.<name> := <N>...`: the emcc
    golden of a patch's wasm32 row, its `-fmathhost` rows and the host-block rows (below, "Targets", "Maths from the
    host", "Host blocks").
  - `INEXACT.<patch> := <spec> ch<N>:<measure>=<value>... [<spec> ...]`: the patch's `-fsingle`, `-fmathowl` and
    `-fsingleowl` rows and their `tol` limits (below, "Inexact builds").
  - `SOURCE.<patch> := <variable>/<file.pd>`: the patch is a file outside the repository, `<file.pd>` in the folder
    the environment variable names (`tools/cases.py` `SOURCE_VARS`: `PDLANG_FM_SRC`, the FascinationMachine checkout,
    and `PDLANG_PLIB_SRC`, the patch library; `ci/container.sh` mounts both), read where it is and never copied here.
    `cases/fm.mk`'s patches are such: `SOURCE.fm_I := PDLANG_FM_SRC/FascinationMachineI.pd`. The rows are named after
    `<patch>`, not the file, so one file may be several patches, each with its own golden qualifiers and `.events`
    file (`fm_I_1s` against Pd without events, `fm_I` against hvcc with them). An `.events` or `.gui` file is the
    suite's own and is in `patches/<family>/` as any patch's, with no `.pd` beside it. When make starts, `cases.py
    --link-sources` fills `$BUILD/src/<patch>/` with a link `<patch>.pd` to the file and one to each other entry of
    its folder, so the abstractions beside it are found; the rows and goldens depend on those files as on
    `patches/`'s, on the list of links (`$BUILD/src/<patch>.links`) and on the argument's value. With the variable
    unset, or no such file in its folder, `check` renders none of the patch's rows, derived ones included: each of
    their checks is a `FAIL` whose text names the variable, the other rows run, and the total line ends the run
    (`golden`, `golden-key` and `try` of such a row stop with the same text). `make validate` passes whether or not the
    variable is set. It fails on another variable, a file that is absolute, leaves the folder (`..`) or is no `.pd`,
    and on a file in `patches/` with the patch's name or the source file's (a copy). `tools/irrows.py` lists each
    such file once, whatever the number of patches it is, so an irdiff and `irlint` compile it too; with the variable
    unset it is left out and a `note:` line names the variable.
- Golden qualifiers: an attribute that decides how a golden renders is part of the golden's path,
  `golden/<base>[-sr<N>][-f<N>][-sends][-info]/<patch>.out` (`tools/cases.py` `golden_dir`; base `hvcc`,
  `hvcc-wasm32` for an emcc golden, which takes its native golden's qualifiers, or `libpd`, which takes `-sr<N>` and
  `-f<N>` only: `golden/libpd[-sr<N>][-f<N>]/<patch>.out`), the qualifiers in that order. The
  row line naming the golden is the one place it is written: every render of the patch takes the same values, the
  golden's from its folder name (`rules.mk`'s golden templates, one per folder) and the rows' from the per-patch
  variables `derived.mk` holds (`SR.<patch>`, `FRAMES.<patch>`, `HOST_SENDS.<patch>`, `PARAM_INFO.<patch>`,
  `HVCC_GOLDEN.<patch>`, `LIBPD_GOLDEN.<patch>`; never written by hand). `make validate` fails on a qualifier out of
  order or on a golden of another oracle, on goldens of one patch, libpd's and hvcc's, with different qualifiers, and
  on `-sr` / `-f` values that are not positive or are the default. It also fails on a qualified libpd golden of a
  patch whose rows another libpd oracle renders, which takes no qualifier (a `HOST_SEND` patch, a patch with a
  host-block row against Pd's buffered render), and on a `-sr<N>` one of an `INEXACT` patch (`tol` measures at SR).
  - `-sr<N>`: a patch whose checks need a sample rate other than SR, 48000 (its timing is bound to the rate:
    `p165k_sr`, a 441-point table written every 7 ms at 44.1 kHz; or its audio at another rate is what the row
    judges: `fm_III_sr44100`): every render runs at N Hz, FRAMES frames as any patch.
  - `-f<N>`: a patch whose checks need a render longer than FRAMES (a print that comes later: `ctlvec-test-metro`,
    `-pipe` and `-threshold`, which hvcc's own test runs for 100, 100 and 120 blocks of 1024 frames; a patch that
    plays slowly: `fm_III_3s`): every render is N frames long.
  - `-sends`: a patch whose host sends its checks judge (MIDI output objects, `noteout` ... `polytouchout`, `midiout`
    and a user `s __hv_<x>out @hv_param`, whose messages leave the patch through the host hook, not a print:
    `cases/hvmidi.mk`, `cases/hvfmidi.mk`). Its hvcc golden's renders set hvcc's send hook and its rows' renders run
    `host.c --sends`, and each host send is a trace line on both sides, `<ms>\tsend 0x<hash>: <values>` (the send
    name's hvcc hash, `%08x`; each value `%g`), in its place among the print lines. A golden without it traces no
    send. A bang to an `s NAME @hv_event` (no value) is the line `send 0x<hash>: bang` on both sides. `make validate`
    fails on such a patch with a row not judged against its hvcc golden (Pd's side has no host send to trace).
  - `-info`: a patch whose host-parameter descriptor its checks judge (the `cases/hvparam.mk` rows). Its hvcc
    golden's renders also write hvcc's descriptor, `<golden>.info` (`oracle/hvcc_meta.py` writes `param_meta.h` from
    hvcc's IR json beside its C and `oracle/hvcc_render.c`, built with `-DHVCC_RENDER_INFO`, prints it with `--info`,
    as `tests/tools/param_hv_main.c`'s `info` does: `hv_getParameterInfo` for the extern receivers with the IR's raw /
    type strings, then the IR's out parameters and out events, floats as IEEE-754 bits, a `# inputs <n>` line first
    for a patch with input channels), kept only when both renders write the same one, and its rows' renders write
    pdlang's, `<row>.info` (the module's `pdlang_param_info`, `host.c --info`, native and wasm32) and `<row>.devinfo`
    (`pdlang dev param-info`, the front end's). The check `param-info` compares both with hvcc's line for line:
    `<row>.info` after pdlang's own type-4 entries are dropped (the plain receives a `--host-receive-all` build
    exposes, listed after hvcc's entries), `<row>.devinfo` as it is; a refused compile fails it.
    `make validate` fails on such a patch with a row that is not a `-hvcc` row against its hvcc golden with a
    `param-info` check, or a `param-info` check on a row whose golden has no `-info`.
- Golden cache: with `GOLDEN_CACHE=<folder>` (the gate's `PDLANG_GOLDEN_CACHE`, `ci/README.md` "Inputs"), a golden
  is rendered only when no run rendered one from the same inputs, whatever the files' times, and every session shares
  the folder. Each golden rule's recipe computes the golden's key (`tools/goldcache.sh`; the first 16 hex characters
  of a sha256) from its folder name (the qualifiers, the host block), the sha256 of each of its prerequisites (make's
  `$^`, named relative to `tests/`, or a file of a location variable's folder outside it as `patches/<path>`,
  `cases/<path>` or `root/<path>` ("Running another repository's rows"), and a `SOURCE` patch's files as
  `src/<patch>/<file>`, the same in every checkout and wherever the variable's folder is: the patch, the abstractions
  it loads, its `.events` file, the oracle's sources, `tools/tap.py` or
  `tools/gen_sounds.py`, an emcc golden's native golden), the CI image tag `$PDLANG_IMAGE` in place of `libpd.a`
  (libpd changes only with a new image), one hash of all hvcc's files for an hvcc golden, and SR and
  FRAMES. An entry is `<folder>/<key>/`: the golden's files (`.out`, `.trace`, `.info`), read-only, and a `MANIFEST`
  of those inputs. On a hit the run's golden folder gets symbolic links to the entry's files (the cache is mounted at
  its own path in the container, so the links resolve on both sides; a hard link cannot cross the container's bind
  mounts) and nothing renders; on a miss the golden renders as without the cache (twice, kept only when identical)
  and is stored through a temporary folder in the cache renamed to `<key>` in one step (when another run stored the
  key first, its entry is kept and linked). The order-only prerequisites (`libpd_render`, the tapped and sound-file
  copies) are made from files in `$^`, so they are not in the key. An entry's render time is its `MANIFEST`'s
  modification time (a hit refreshes only the entry folder's time), not an input of the key. `check` and `golden`
  begin `goldcache.log` (in `BUILD`) with the run's start time, log each render as `rendered <golden>` and each hit as
  `cache <golden> (rendered <UTC time>)`, and print `golden: <n> rendered, <m> from cache (<b> rendered before this run
  began, the newest <UTC time>)`: a hit rendered before the run began was rendered for an earlier run, from the same
  inputs, and one rendered after it was stored by another run meanwhile; the clause is left out when <m> is 0.
  `make golden-key GOLDEN_CACHE=<folder> ROW=<row>` (ROW a row name or a pattern, as in ROWS) prints the key and
  `MANIFEST` of each golden of the matching rows and whether the cache holds it, rendering nothing (it builds only the
  oracle binary the golden's rule orders, e.g. `libpd_render`, when `BUILD` lacks it):
  `golden/libpd/swl_d_stop.out key 28a14a2654bae62f (in the cache, rendered 2026-12-09T19:50:19Z)` or `... (not in
  the cache)`, then the manifest's lines indented. An emcc golden's key holds the hash of its native golden, so it
  needs that golden in `GOLDEN` (`make golden ROWS=<the -hvcc row>` first, from the cache); without it `golden-key`
  fails, naming the missing input. `tools/test_goldcache.sh` (the quick tier) tests the key, the log lines and
  the report on a temporary cache. hvcc's fma facts of a patch (`golden/hvcc/<patch>.fma`, "The forms sig leg in the
  suite" below) are kept the same way, an entry of that one file whose `MANIFEST` adds a `kind fma` line, and are
  counted in the `golden:` line as goldens are. `make golden-prune GOLDEN_CACHE=<folder> [DAYS=N]` removes the entries no golden (or fma facts file) of the tree links
  to whose last use (a hit or a store) is older than N days (default 14), and temporary folders older than a day;
  `make realclean` leaves the cache. Unset, there is no lookup and no store: every golden renders again (a whole-suite
  run then takes 85-90 min under the load of several parallel runs). So a run by hand passes the gate's cache, as
  `ci/run.sh` does, with a fresh `GOLDEN=` folder, and names only the rows it changes:
  `ci/container.sh run make -C tests check GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE" ROWS='<pattern> ...' PDLANG=... BUILD=...
  GOLDEN=...`.
- hvcc goldens: a `-hvcc` row is judged against libpd's golden (`golden/libpd/<patch>.out`) when hvcc mode lowers
  the object as Pd's class (the `tabplay~` rows of `cases/tabsig.mk`), and against mainline hvcc's own C when hvcc
  mode matches hvcc (`cases/tabsighv.mk`; the `-hvcc` rows of `cases/ctlexpr.mk`, control `expr`: hvcc's
  `tests/test_control_expr.py` vectors and pdlang's own hvcc-mode probes; the `-hvcc` rows of `cases/sigexpr.mk`,
  `expr~`: hvcc's `tests/test_signal_expr.py` vectors and the `p137` probes, whose hvcc goldens render the tapped copy
  as their libpd goldens do; the `-hvcc` rows of `cases/ctlvec.mk`: hvcc's `tests/test_control.py` vectors, every
  call of it but `test_select`, which hvcc's own test skips, and `test_list_store2`, for which hvcc's own emcc build
  prints garbage (`docs/HVCC-SCOPE.md`); each golden's trace equals hvcc's own `.golden.txt` of the patch line for
  line, and its expect-error vectors are `refused` rows, `test_tabread_no_args` a `warned` one; the `-hvcc` rows of
  `cases/ctlprobe.mk` and `cases/ctlabs.mk`: pdlang's own hvcc-mode control probes, whose goldens' traces equal the
  probes' hand-written traces over the frames those covered, but for two `list store` sends hvcc stamps with the
  start of the host call, 64 frames here and 1024 there; the `-hvcc` rows of `cases/hvcyclone.mk`: hvcc's
  `tests/test_signal_cyclone.py` vectors, every call but `test_bit_shift`, which hvcc's own test skips, and pdlang's
  own probes of the cyclone signal objects hvcc ships, each golden's trace equal to hvcc's `.golden.txt` or the
  probe's hand-written trace line for line; the `-hvcc` rows of `cases/hvmidi.mk`: hvcc's `tests/test_midi.py` and
  `tests/test_midi_out.py` vectors, every call but `test_midiin` and `test_midiout`, which hvcc's own tests skip,
  driven by the host calls of hvcc's `tests/src/test_midi.cpp` as list events to the MIDI receivers' hashes, and
  pdlang's own MIDI probes, each golden's trace over the 1024 frames hvcc's test renders equal to hvcc's
  `.golden.txt` or the probe's hand-written trace line for line, the host sends as the test's send hook prints them;
  the `-hvcc` rows of `cases/hvparam.mk`: pdlang's own host-parameter, run-time control, `adc~` and signal sub-patch
  probes and OwlProgram's HeavyTest.pd, witch-template.pd and template.pd, each golden's trace over the frames the
  probe's event list ran equal to its hand-written trace line for line, and its descriptor checked by `param-info`;
  the `-hvcc` rows of `cases/hvctl.mk`: hvcc's own speed patches (`tests/pd/speed`, test-00/01/03-fire and
  test-10..15-obj-*, rendered as long as hvcc's speed runs, their `-f<N>` goldens) and pdlang's own run-time control
  probes without a host parameter (the queue into prints and signals, `env~`, GOP and `$N` abstractions, delay lines
  in signal sub-patches), each golden's trace over the frames the probe's event list ran equal to its hand-written
  trace line for line, but where a `random` draw depends on the seed or an `env~` print is stamped by the host call's
  size; the `-hvcc` rows of `cases/hvfpar.mk`: the per-object form host-parameter and host-receiver probes (plain
  receives and GUI receive names addressed by hvcc's hash of the name, `$0` names, `adc~`), each golden's trace over
  the frames the probe's event list ran equal to its hand-written trace line for line, but where a `random` draw
  depends on the seed, and its descriptor checked by `param-info`; the `-hvcc` rows of `cases/hvfmidi.mk`: the MIDI
  form probes (each MIDI input object with and without arguments, `[r __hv_<x>in]` alone, in
  sub-patches and abstractions, driven by lists to the MIDI receivers' hashes; each MIDI output object and a user
  `[s __hv_<x>out @hv_param]` list, the host sends in the trace; MIDI input and output beside a signal path), each
  golden's trace over the frames the probe's event list ran equal to its hand-written trace line for line (a host
  send as hvcc's test_midi_out.cpp hook prints it, which leaves out `__hv_midioutport`); the `-hvcc` rows of
  `cases/hvfctl.mk`: the per-object form print probes of every batch (`delay`, `metro`, `pipe`, `timer`,
  control `line`, `pack` / `unpack`, `route` / `select`, `trigger`, `spigot`, `random`, `send` / `receive`, the
  control binops, the comparisons, the bitwise / logical binops, the unops, the unit conversions, `makenote` /
  `stripnote`, `snapshot~` / `env~` / `threshold~`, the control tables, the GUI value objects, `loadbang`, `until`,
  `list`, `[r __hv_init]`, the MIDI receivers sent to from inside the patch, ...), each run from its loadbang, each
  golden's trace over the frames the probe's hand-written trace covered (1 to 100 blocks of 1024; the two longer
  than FRAMES render that long, their `-f<N>` goldens) equal to it line for line, but for 27 `env~` / `threshold~` /
  `list store` probes whose prints hvcc times by its process() call (the hand traces ran 1024-frame calls), and 10
  probes judged by hvcc alone; the `-hvcc` rows of `cases/hvfsig.mk`: the per-object form signal probes of batches
  1, 3, 4 and 10-19 and of their follow-up lists (`osc~`, `phasor~`, `*~`, `+~`, `lop~`, `line~`, `sig~`, `hip~`,
  `noise~`, `-~`, `/~`, `max~`, `min~`, `clip~`, `wrap~`, `abs~`, `sqrt~`, `exp~`, `cos~`, `mtof~`, `ftom~`,
  `dbtopow~`, `dbtorms~`, `powtodb~`, `rmstodb~`, `bp~`, `biquad~`, `rpole~`, `rzero~`, `rzero_rev~`, `cpole~`,
  `czero~`, `czero_rev~`, `delwrite~`, `delread~`, `vd~`, `delread4~`, `s~` / `r~`, `throw~` / `catch~`,
  `samphold~`, `vcf~`, `dac~`, `pow~`, `snapshot~`, cyclone's `lessthan~`, `greaterthan~`, `lessthaneq~`,
  `greaterthaneq~`, `equals~`, `notequals~`, `bitand~`, `bitor~`, `bitxor~`, `bitnot~`), each `exact` (three `pow~`
  rows `snr`, below), `trace` and `fma` (below); the `-hvcc` rows of `cases/hvsignal.mk`: hvcc's own
  `tests/pd/signal` patches (the 13 that compile; test-biquad, test-clip and test-tabwrite are `refused` rows in
  every mode), each `exact` and `trace`, beside `-libpd` / `-pdlang` rows of the same patches vs libpd, every one
  `exact`; the `-hvcc` rows of `cases/hostmath.mk`: pdlang's
  own probes of the maths objects and kernels `-fmath=host` changes, below):
  its prerequisite is then `golden/hvcc<qualifiers>/<patch>.out` (+ `.trace`; below), and
  `rules.mk` builds its patch with `--host-receive-all`, as every hvcc parity run builds; a `-hvcc`
  row against libpd keeps the build it had. The hvcc oracle is `oracle/hvcc_gen.py` (runs hvcc on the patch with the
  hvcc venv's Python, `$PDLANG_HVCC_PY`, which the CI image sets; standard library otherwise; hvcc draws a fresh seed
  per build for each `random` and `noise~`, so it writes into hvcc's C the seeds pdlang's hvcc mode gives the k-th of
  each without seed options, each matched to its box by the range its output is multiplied by),
  `oracle/hvcc_render.c`
  (the host linked with hvcc's generated C: hv_processInline in 64-frame calls, the input, output, trace and
  `.events` formats of `libpd_render.c`; a print line is `<ms>\t<name>: <text>`, hvcc's `hv_msg_toString`, `<ms>` the
  message's timestamp in samples as milliseconds in double, as `host.c` prints it: hvcc's `hv_samplesToMilliseconds`
  rounds to float, which moves the third decimal of a late print; the context made with the sizes `test_midi.cpp`
  gives it, `hv_heavy_new_with_options(sr, 10, 11, 0)`: an input queue of 11 KB, which holds that test's 164 sends
  before the first call, where `hv_heavy_new`'s 2 KB holds a few dozen, and no output queue, so a send hook runs at the
  dispatch) and
  `oracle/hvcc_render.sh` (builds them as `tests/tools/harness.py` does: gcc -O2, `-DHV_SIMD_NONE`, C11 / C++11, linked
  with g++, in `$BUILD/hvcc/<patch>/`). hvcc gives every object a fresh random id per build, so each of a golden's two
  renders is its own hvcc build, and the golden is kept only when both are byte for byte identical (`golden-check`
  renders each a third time). An hvcc golden depends on the patch, the abstractions it loads, the oracle's files and hvcc's own files (the
  checkout at `$PDLANG_HVCC_SRC`). The oracle does not use the hvcc reference store (`tests/tools/refcache.py`). hvcc
  takes a host event by name only for a receive it lists (`[r NAME @hv_param]` or `@hv_event`): an event to any
  other name fails the golden (a list to a hash goes unchecked, above). `make validate` fails on an hvcc golden named by a row that is not a `-hvcc` row or by a row of
  another patch, and its summary line counts the hvcc goldens.
- Targets: every row renders pdlang's native build, and each hvcc-golden row (a `-hvcc` row whose prerequisite is
  `golden/hvcc<qualifiers>/<patch>.out`) also runs on the two other targets, as rows no row file writes
  (`tools/cases.py`
  `derived_rows`; `rules.mk` includes their rules from `$BUILD/derived.mk`, written from `cases/*.mk`), so a new
  hvcc-golden row gets both with no extra line. `<patch>-hvcc-wasm32` builds the patch with the row's flags and
  `--target=wasm32`, links it with `host.c` by wasi-sdk's clang (`wasm32-wasip1`), runs it under wasmtime and is
  judged by the row's own checks against the same golden. `<patch>-hvcc-thumbv7em` builds it with
  `--target=thumbv7em-none-eabihf` and links it with `host.c` by `arm-none-eabi-gcc` for the Cortex-M4 with its FPU
  (`-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 --specs=nosys.specs -lm`); it is never run (the suite
  has no Cortex-M device), and its check `link` fails on a refused compile or a failed link (its `.log`); a
  row with the `fma` check gives it to its thumbv7em row too, which there also reads the object.
  `make validate` and the report count them (`ROWS='%-hvcc-*'` selects them). A C external is linked for the native
  target only (`tools/render.sh` fails the wasm32 or thumbv7em render of a patch hosting one: hvcc hosts none),
  except in an `EXT_LIB` patch's rows, which link `externals/build.sh`'s library for each target (above). The
  native hvcc golden stands for the wasm oracle (hvcc's C built with emscripten and run under
  wasmtime): `make golden-wasm-check` builds hvcc's C with `em++ -O2 -sSTANDALONE_WASM` (`oracle/hvcc_render.sh` with
  `HVCC_TARGET=wasm32`; `oracle/hvcc_wasm_stdio.h` gives its renderer the standard streams for files, which
  STANDALONE_WASM's libc cannot open), runs it under wasmtime and fails on any golden it does not reproduce, the audio
  as `exact` compares it and the trace as `trace` does (a NaN sample equals any NaN sample, a NaN atom any NaN atom,
  the NaN rule), and on any descriptor (`.info`) it does not write byte for byte. The counts below are the reading of a whole
  run over 4313 hvcc goldens; the rows hold 4499 (`make validate`'s `hvcc goldens`
  count, 9 with an emcc golden): 169 of 18 families the list does not name (92 of `cases/vanobj.mk`, 10 of
  `cases/hvphase.mk`, 8 of `cases/msgloop.mk`, 7 of `cases/inexact.mk`, ...) and 17 more of three it names
  (`tabsighv.mk` 59, `ctlprobe.mk` 155, `hvsignal.mk` 15), not read by a whole run since. All 4313 hvcc goldens (45 of
  `cases/tabsighv.mk`, 60 of `cases/ctlexpr.mk`, 53 of `cases/sigexpr.mk`, 101 of `cases/ctlvec.mk`, 154 of
  `cases/ctlprobe.mk`, 4 of `cases/ctlabs.mk`, 26 of `cases/hvcyclone.mk`, 41 of `cases/hvmidi.mk`, 45 of
  `cases/hvparam.mk`, 149 of `cases/hvctl.mk`, 70 of `cases/hvfpar.mk`, 405 of `cases/hvfmidi.mk`, 1749 of
  `cases/hvfctl.mk`, 2 of `cases/hvhilbert.mk`, 4 of `cases/hostmath.mk`, 8 of
  `cases/hostabi.mk`, 202 of `cases/hvscope.mk`, 1 of `cases/selbang.mk`, 1181 of `cases/hvfsig.mk`, 13 of
  `cases/hvsignal.mk`) are reproduced, 4291 byte for byte, 8 by their own emcc
  goldens (below) and 14 (`ctlexpr-` and `sigexpr-test-cos-acos-cosh-acosh`, `-log10`,
  `-sin-asin-sinh-asinh`, `-tan-atan-tanh-atanh`, `phvs_cpole_s`, `hvfctl-f83_ev07`, `-f83_ev08` and
  `-f83_th19`, and `hvfsig-f81_cp19` and `-f83_da18`) with NaNs of the other sign from hvcc's emcc build, printed
  (control `expr`, `env~`) or as samples (`expr~`, `cpole~`, `threshold~`'s patch, `dac~`). pdlang's wasm32 objects of the `tabsighv.mk` and `ctlexpr.mk` rows
  import no libm function but `fmaf`, `fminf` and `fmaxf`, which are exact, so wasi-libc and glibc cannot part
  them; each wasm32 render equals its native one byte for byte. Those of the `sigexpr.mk` `-hvcc` rows call wasi-libc's
  float libm (`sinf`, `powf`, `erff`, ...), as hvcc's emcc build calls emscripten's: on these rows' inputs every result
  equals glibc's, so 49 of the 53 wasm32 renders equal their native ones byte for byte and the other 4 (the same 4
  patches) differ only in NaN samples' signs. Each wasm32 render of a `ctlvec.mk`, `ctlprobe.mk`, `ctlabs.mk`, `hvcyclone.mk`, `hvmidi.mk` or `hvfmidi.mk` row equals its
  native one byte for byte, and so do 1748 of the 1749 of `hvfctl.mk`, 43 of the 45 of `hvparam.mk`, all 149 of `hvctl.mk`, 69 of the 70 of
  `hvfpar.mk`, both of `hvhilbert.mk`, 2 of the 4 of `hostmath.mk`, all 202 of `hvscope.mk`, the one of `selbang.mk`, all 1181 of `hvfsig.mk` and all 13 of `hvsignal.mk`. A patch whose emcc build differs from its native
  golden beyond the NaN rule has the argument `WASM_GOLDEN.<patch> := 1`: its wasm32 row is judged against
  `golden/hvcc-wasm32<qualifiers>/<patch>.out` (+ `.trace`, `.info`; its native golden's qualifiers), the render of
  hvcc's emcc build, made as a golden is (twice, kept only when the two are identical; it depends on the native golden,
  so it is made again with it), in place of the native golden (`tools/cases.py` `derived_rows`), and `golden-wasm-check`
  compares a third emcc render
  with it. Eight have one. `hvfpar-r60_02_metro_to_phasor` (`cases/hvfpar.mk`): a `phasor~` whose frequency a 1 ms
  `metro` counter raises by 100 Hz a step, where hvcc's gcc and emcc builds part from frame 11777 on, the frequency
  then 24500 Hz, past the Nyquist frequency (pdlang's wasm32 render differs from the native golden in 72702 samples,
  at most 8.5e-6). `hvparam-j44_metro_counter_into_signal` and `hvparam-j44b_metro_counter_with_param`: their
  `osc~` (hvcc's `cos~` of a phasor, libm `cosf`) runs at frequencies a counter raises, where glibc's and
  emscripten's `cosf` part by an ulp (43239 samples differ, at most 3.6e-7, from frame 1817 on). `phm_exprctl` and
  `phm_exprsig` (`cases/hostmath.mk`): control `expr` and `expr~` with every transcendental function, where
  emscripten's and wasi-libc's float maths part from glibc's by an ulp (576 and 1024 samples differ, at most 1.5e-8
  and 4.8e-7). `hvfctl-f77_ta12` (`cases/hvfctl.mk`): control `tan` of 0 to 10, where glibc's `tanf(5)` prints
  `-3.38052` and emscripten's and wasi-libc's `-3.38051` (the trace's sixth line; the audio is equal). In each,
  pdlang's wasm32 render equals hvcc's emcc render byte for byte, as its native render equals
  the native golden. `hvfsig-pw03_k_frac` and `-pw08_neg_base` (`cases/hvfsig.mk`): `pow~ 0.5`, where hvcc's gcc
  build calls glibc's `powf` and its emcc build wasm's, which equals the `sqrt` LLVM folds pdlang's constant exponent
  into (31 and 16 samples differ, at most 6.0e-8); there pdlang's wasm32 render equals hvcc's emcc render byte for
  byte, and its native render is `snr` against the native golden (`deviations.tsv`). `make validate`
  fails on one whose value is not 1, or whose patch has no `-hvcc` row against its hvcc golden.
- hvcc mode's expected refusals (`cases/hvrefused.mk`, `patches/hvrefused/`): 204 `-hvcc` rows, each a shape hvcc
  mode refuses (hvcc rejects it too, or its hvcc behaviour is not verified), whose one check is `refused` with the
  whole text pdlang prints today, and the same 204 patches in libpd and pdlang mode, each row `compiles` (116 patches:
  the compiler accepts the shape, no claim about its sound) or `refused` with that mode's text (88). The family is
  `COMPILE_ONLY`: no golden, nothing renders, so no derived wasm32 or thumbv7em row. A reworded diagnostic fails its
  row: update the text, never the patch; a change that lifts a refusal on purpose moves the patch to a row that checks
  its output. Each `refused` row's `deviations.tsv` line says why: an `-hvcc` row's what hvcc mode refuses, a pd-mode
  row's what Pd does with the patch and why pdlang refuses it. One patch refuses in hvcc mode only with its plain
  receives exposed, as every hvcc parity build exposes them (its `RECEIVE_ALL` argument). `tests/tools/pdcheck.py` also
  compiles these patches in the pd modes (a crash check).
- Vanilla Pd's boxes (`cases/vanilla.mk`, `patches/vanilla/`): pdlang's per-mode result for every box vanilla Pd
  0.56-5 creates, the inventory `crates/pdlang-front/data/vanilla-0.56-5.tsv` (docs/FORMS.md's section). The probes and the
  rows are generated by `tests/tools/forms/vanilla.py --rows` (a re-measurement that must equal the tsv, run in the
  image: `ci/container.sh run python3 tests/tools/forms/vanilla.py --rows --pdlang <pdlang> --scratch <dir>`) or
  `--build` (which measures the tsv again first): one patch per probe of a box, named from the box
  (`pvan_<slug>`, its args probe `pvan_<slug>_a`, its queue probe `pvan_<slug>_q`; the slug the name with `~` as
  `_t`, a space as `_`, any other character outside `[A-Za-z0-9]` as `x<hex>`), and one row per probe and mode with
  one check: `compiles` for a `lowered` cell, `refused` with the first error's whole message for a `refused` one,
  `refused 'unknown object class'` for `unknown`; an args cell lowered on the run-time queue route only is an args
  row `refused` and a `_q` row `compiles`, and every other refused args cell has its `_q` row `refused` too. The
  rows build with the family's `RECEIVE_ALL`, `WERROR` and `COMPILE_ONLY` arguments (`-Werror=dropped-box
  -Werror=dropped-unknown-class --host-receive-all -c`, as the inventory compiles), so nothing links or renders and
  no row has a golden or derived rows. Each `refused` row's `deviations.tsv` line is the generator's too, between its
  marker lines: the name's `docs/VANILLA-SCOPE.md` category for an Excluded or Deferred name, "not lowered yet" for an
  in-scope one, the inventory's note for a name Pd does not create. `make validate` holds every row to its tsv cell
  (the cell is the start of the row's message as `vanilla.py`'s `classify()` cuts it) and every cell to its rows; a
  moved result is measured again with `--rows` (the tsv with `--build`), never edited by hand. It also holds the
  rows to `docs/VANILLA-SCOPE.md`: the names of its Excluded and Deferred tables are created boxes of the tsv, each
  once, its headings' counts are the tsv's, an excluded box's rows are all `refused` (box, args and queue probe,
  every mode), a deferred box has no `compiles` row, and neither is refused as `unknown object class`; its summary
  line counts the in-scope boxes with a `compiles` row per mode. These rows are the inventory's only gate: no leg
  re-creates the boxes in libpd, so `--rows` is run again on a new image. `ROWS='pvan_*'` checks them in about 2 min
  with `-j4`.
- hvcc mode's scope (`cases/hvscope.mk`, `patches/hvscope/`, docs/HVCC-SCOPE.md): one row per object or abstraction
  of mainline hvcc's `docs/reference/objects/supported.md` (214), each a typical probe of it (`phvs_<name>.pd`,
  written with the family's `.mk` by `tests/tools/hvcc_scope.py --write`; Pd's extra abstractions the probes load are
  verbatim copies beside them, `tests/PROVENANCE`). A probe hvcc compiles is a `-hvcc` row against hvcc's own C
  (`exact`, or the `snr` bar of `cosh~`, and `trace`), but for the `pd`, `inlet~` and `outlet~` probe, which hvcc's C
  renders silent, judged against libpd's golden; a probe hvcc refuses is a `refused` row (`pdnam~`) or a `warned` row
  (the 7 `else/...` boxes neither hvcc nor Pd ships, which pdlang drops), each with its `deviations.tsv` line; `hilbert~`
  is the row `philbert_abs-hvcc` of `cases/hvhilbert.mk`. A line `# supported.md <row>, <section>: <name>` before
  each rule maps the supported.md row to its suite row, and `make validate` reads supported.md from the hvcc checkout
  (`$PDLANG_HVCC_SRC`, which the CI image sets; unset, it fails) and fails when the mapped rows are not supported.md's
  rows in its order, a mapped row is no `-hvcc` row, or a rule of the family is not mapped: a new supported.md row
  fails the suite until the generator writes its probe.
- Signal kernels in the three modes (`cases/corpus.mk`, `patches/corpus/`, `cps_` rows): small patches without host
  events that both hvcc and Pd run, one operator or filter at a time and then their mixes, feedback, buses, delay lines
  and load-time control, each `exact` against hvcc's own C and against libpd (`snr`, `trace-except` or `refused` where
  `deviations.tsv` says why). In the three modes, 24 of them also run at host blocks of 1, 37 or 480 frames
  (`HOST_BLOCKS`; the others run at 64 alone, the row file's header says why that is enough) and some, as a copy
  `<patch>_sr<N>`, at 44100 or 96000 Hz.
- The OWL patch library in the three modes (`cases/plib.mk`, `patches/plib/`, which holds `.events` files only,
  `plib_` rows): 61 whole instruments and effects read from `$PDLANG_PLIB_SRC` (`SOURCE`), each under two names,
  `plib_<name>` against libpd and `plib_<name>_hv` against hvcc's own C, as the two oracles take host events by other
  names. The knobs and buttons move through four phases. The rows against libpd get no MIDI input, which six of the
  patches play from (the file's header names them; two are silent without it).
- Host blocks (`cases/hostblock.mk`, which writes no row nor argument): a unit patch's `pdlang_process` takes any `n`
  (`docs/STATE-ABI.md` "Calls of any length"), and rows no row file writes render it with the host calling in blocks of
  `N` frames, `<row>-hb<N>` (`tools/cases.py` `host_block_rows`, their rules in `$BUILD/derived.mk` as above; the
  render `tests/host.c --block N`, from `tools/render.sh`'s `HOST_BLOCK`). They come from the arguments
  `HOST_BLOCKS.<name> := <N>...` (`37 32 480`): a family's, in its own row file (`HOST_BLOCKS.blockunit` in
  `cases/blockunit.mk`), derives them from every libpd / pdlang / hvcc row of `cases/<family>.mk` whose patch has no
  `.events` file, a patch's, in the patch's row file, from every libpd / pdlang / hvcc row of that patch. A derived row
  keeps its row's checks (and its `deviations.tsv` line) but `fma`, which reads the build, the row's own, and its
  golden, as neither Pd's samples nor hvcc's depend on the host block without input or events. An hvcc row derives
  `<patch>-hvcc-hb<N>` only from its own hvcc golden, native alone (no wasm32 or thumbv7em row), and none for a patch
  with host events or an `adc~`, for which hvcc has no render at that host block. In the pd modes a patch
  with host events or an `adc~` box is judged against Pd's buffered render at that host block,
  `golden/libpd-hb<N>/<patch>.out` (computed ahead: `oracle/libpd_render.c --host-block N`, each event before the first
  host block that starts at or after its frame, as `host.c --block N` sends it) or, for an `adc~`,
  `golden/libpd-hb<N>-in/<patch>.out` (`--host-block N --in`: each tick in the host block that holds its last input
  frame, the output 64 frames late, pdlang's rule). `make validate` fails on a value that is not distinct positive
  integers, or a name that is neither the file's family nor a patch of the file with a pd-mode row; its summary counts
  the host-block rows. `make check ROWS='*-hb37'` runs one host block.
- Maths from the host (`cases/hostmath.mk`, docs/USER-GUIDE.md "Maths from the host"): a patch with the argument
  `FMATH_HOST.<patch> := exact trace nolibm` derives from each of its libpd, pdlang and hvcc rows a row no row file
  writes, `<row>-fmathhost` (`tools/cases.py` `fmath_host_rows`, its rule in `$BUILD/derived.mk`): the row's build with
  `-fmath=host` (every transcendental maths call made through the host's `pdlang_*` import), linked with the libm map
  `examples/host-c/hostmath_libm.c` (each import its libm function), so it must render the row's own output,
  `<row>.out`, byte for byte. Its checks are the argument's, `exact` and `trace` against that output (not a golden) and
  `nolibm` (above): no transcendental libm call left, a `pdlang_*` import for each one the row's build makes, none
  needed when it makes none (Pd's `bp~` takes its cosine from a polynomial). The argument (its row file) is a
  prerequisite of the patch's rows' outputs (their `nolibm` reads both builds' `.undef`). `make validate` fails on a
  check name that is no script of `tests/checks/`; its summary counts the `-fmathhost` rows, and `ROWS='%-fmathhost'`
  selects them.
- Inexact builds (`cases/inexact.mk`, `patches/inexact/`, docs/DESIGN-inexact.md): the 7 inexact probes, each a
  maths object measured on the OWL pedal on two channels (written by `tests/tools/mkprobe.py`; `pinx_pow` and
  `pinx_sin` with their `expr~`'s `$v1` unescaped, which hvcc's parser needs and Pd reads either way), are libpd /
  pdlang rows vs libpd (`exact`, or the libmvec `snr` bar of `pinx_exp` and `pinx_sin`, and `trace`) and hvcc rows vs
  hvcc (`exact`, `trace`; `pinx_sin`'s wasm32 row against hvcc's emcc build, `WASM_GOLDEN`, wasi-libc's `sinf`
  parting from glibc's by an ulp). A patch with the argument `INEXACT.<patch> := <spec> <limit>... [<spec>
  <limit>...]` derives from each of its rows in the spec's modes (`tools/cases.py` `inexact_rows`, `INEXACT_MODES`,
  its rule in `$BUILD/derived.mk`) a row per spec: `fprecision=single`, `<row>-fsingle` (libpd and pdlang: the row's
  build with `-fprecision=single`, `tools/render.sh`'s `FPRECISION`); `fmath=host`, `<row>-fmathowl` (libpd, pdlang
  and hvcc: with `-fmath=host` linked with the OWL map, below); `fprecision=single+fmath=host`, `<row>-fsingleowl`
  (libpd and pdlang: both). Each cannot match Pd bit for bit and is judged by `tol` with the spec's limits against the
  row's own render, `<row>.out` (the default build), not a golden; a `-fmathowl` row also by `nolibm` (above). The
  limits, `ch<N>:<measure>=<value>`, are the kernel limits of `tests/tools/inexact/limits.tsv` (about twice each kernel's
  measured worst error; `single:<object>` for `-fsingle`, `host:<object>` for `-fmathowl`, the looser of both for
  `-fsingleowl`, `tests/tools/test_inexact.py` holds them equal) on the measures each channel is judged by (a pitch
  kernel's tone by cents only), and they are written in the row file only: a tolerance takes no `deviations.tsv`
  line. The OWL map is `OWL_HOSTMATH=<absolute path to libowl_hostmath.a>` on the make line, built by
  `PDLANG_OWLPROG_SRC=<OwlProgram> ci/container.sh run sh tests/tools/inexact/build_owl_hostmath.sh <dir>` (each
  `pdlang_*` import OwlProgram's kernel with the firmware-size tables, as on the pedal; `ci/run.sh tests` builds it
  and passes it). Unset, each `-fmathowl` / `-fsingleowl` row's render is empty and its `.log` names the variable, so
  its `tol` fails with `no render: OWL_HOSTMATH is unset ...` (as an hvcc golden fails without `$PDLANG_HVCC_SRC`);
  `make coverage-code` instead skips those rows, with one `coverage code: note:` line, and runs them when it is set.
  FascinationMachine I to V have the argument too (`cases/fm.mk`), their limits the patch-level ones of
  `tests/fixtures/inexact/patch-limits.tsv`: `fm_<R>_1s` for the pd modes and `fm_<R>_1s_hv`, a patch with hvcc rows
  only, for hvcc mode, whose limits are its own. The inexact leg (`tests/tools/inexact/leg.py`) runs no probe.
  `make validate` fails on a spec not in `INEXACT_SPECS`, a spec named twice or without a limit, a limit not in that
  form or of an unknown measure, or a spec for which the patch has no row in one of its modes (`fprecision=single` on a
  patch with hvcc rows only); its summary counts the inexact-build rows,
  and `ROWS='%-fsingle %-fmathowl %-fsingleowl'` selects them. The 7 probes render the leg's samples (48128 frames at
  64-frame calls are the first 48128 of its 94 x 512) and measure its values to the digit.

`ci/run.sh tests` (`bash ci/gate.sh tests`), a leg of the full gate, runs `validate check` with the gate's pdlang,
building in `$SCRATCH_DIR`.

## Beside the suite: `tools/`, `corpus/`, `fixtures/`, `baselines/`

The full gate also runs end-to-end legs that are no suite rows (the corpus, the OWL Patch Library and FascinationMachine
against hvcc and vanilla Pd). Their code and inputs are in this folder too; `docs/DESIGN-suite-legs.md` lists the legs
and what each folder holds.

- `tools/`: the suite's own tools (named above) and the parity harness: the legs' runners, their C shims and
  self-tests, the generators and the hand-run tools (`tools/README.md`).
- `corpus/`: `corpus.txt`, the row list of the corpus legs, and the probes it names, a folder per entry. No suite row
  reads it, and a new probe goes in `patches/` with a suite row instead, unless only the corpus sweep can judge it.
- `fixtures/`: what a leg's runner or a tool's self-test reads, a folder per topic.
- `baselines/`: the pd-mode legs' baselines and their deviation lists (`baselines/README.md`). A suite row has no
  baseline: its bar is in `cases/`.

A unit test's fixtures are not here but in its crate's `testdata/`.

## Timing the suite

The leg prints `tests step wall times: extlib <s> s, validate check <s> s` before its `tests wall time:` line. Host
load moves both (one tree's runs measured 920 to 1620 s on a 16-CPU host under other agents' load): compare two
commits only in runs made back to back on one host, and compare CPU time where the load differs. The `validate` and
`check` sub-makes each parse `rules.mk`, which runs `tools/cases.py` three times and adds about 6 s of make's own work
over the rows' rules; in a fresh build folder `validate`'s first reads only the rules of `derived.mk` and `absdeps.mk`,
writes them (about 2 s) and restarts. The extlib step's sub-make reads only the libraries' rules (`EXTLIB_ONLY=1`,
tests/Makefile). The leg's serial part is about 14 s of the extlib step (`tools/extlib.sh` about 11 s), about 35 s of
`validate` and the check parse before the first row, and 2 s of report after the last; the rows run `-j`. hvcc's fma
facts (`golden/hvcc/<patch>.fma`, about 1270 patches, one hvcc run each, about 450 CPU s) come from the golden cache
when it holds them.

Each recipe line's wall and CPU time comes from a make `SHELL` wrapper; make passes the target and its first
prerequisite through `.SHELLFLAGS`, and the sub-makes take both from the command line:

```sh
#!/bin/bash
# tshell.sh: run as `tshell.sh <target>@@<prerequisite> -c <line>`; one line per recipe line to $TSHELL_LOG
t=$1; shift; s=$EPOCHREALTIME
/bin/sh "$@"; rc=$?; e=$EPOCHREALTIME
read -ra st < /proc/$$/stat    # fields 16-17: the waited-for children's user and system ticks
printf '%s\t%s\t%s\t%s\t%s\n' "$t" "$s" "$e" "$rc" "$(( st[15] + st[16] ))" >> "$TSHELL_LOG"
exit $rc
```

`TSHELL_LOG=$SCRATCH_DIR/recipes.tsv make -C tests validate check ... SHELL=$SCRATCH_DIR/tshell.sh
'.SHELLFLAGS=$@@@$< -c'` (in the image: bash 5's `EPOCHREALTIME`) writes it; a line whose target is empty is a
`$(shell ...)` of a parse. A row's family is the folder of its patch (`patches/<family>/<patch>.pd`, from the target
`<patch>-<mode>[.out]` or `golden/<dir>/<patch>.out`). The wrapper adds a bash start to each of the leg's about
120,000 recipe lines.

## Running another repository's rows

The suite reads its inputs at five locations, make variables a run may set (`tests/Makefile`, `rules.mk`), each an
absolute path:

| Variable | What it holds | Default |
|---|---|---|
| `CASES_DIR` | the row files, `<family>.mk` | `tests/cases` |
| `PATCHES_DIR` | the patches, `<family>/<patch>.pd`, with their `.events` / `.gui` files | `tests/patches` |
| `DEVIATIONS` | the deviations file | `tests/deviations.tsv` |
| `CHECKS_DIR` | the check scripts | `tests/checks` |
| `ROOT_DIR` | the folder the arguments' relative paths are relative to (`EXT_PATH`, `ORACLE_C`, `ORACLE_INC`, `ORACLE_SHARED`, `ORACLE_ONLY`; a `PROVENANCE` file beside `DEVIATIONS`) | the repository root |

A run that sets them runs the rows they hold and only those, with this tree's tools, oracles and checks: another
repository keeps a family of rows (its row file, its patches folder, an empty deviations file) and runs them with
this suite, its classes' C linked into the libpd oracle by `ORACLE_C` and its descriptors named by `EXT_PATH`. The
goldens are keyed as the suite's own ("Golden cache": a file of `PATCHES_DIR` is named `patches/<family>/<file>`,
as in this tree, one of `ROOT_DIR` `root/<path>`), so every checkout of either repository shares the cache's
entries. `make validate` holds the other repository's files to the same rules, less what only this tree has
(`tools/relocate.py`'s placement check); a link in a family folder may also lead, relatively, to a file of the
same name outside the patches folder (a patch the repository keeps where its other tools read it). `PATCHES_DIR` and
`ROOT_DIR` are exported to the tools (`tools/cases.py` `patches_dir` and `root_dir`, `tools/render.sh`).

An externals library repository holds its test patches so: the cyclone repository (`PDLANG_CYCLONE_SRC`, pinned by
`ci/cyclone.pin`, run by `ci/run.sh cyclone-ext`) and the ELSE repository (`PDLANG_ELSE_SRC`, pinned by
`ci/else.pin`, run by `ci/run.sh else-ext`) each keep their `tests/pd` rows, `tests/signal` probes and `tests/lib`
patches, written by their `scripts/gen_suite.py` into `tests/suite/` (each patch a `-libpd` and a `-pdlang` row,
`exact` and `trace` against `golden/libpd-c/`; a probe that sends a C external a method call a `refused` row; a
`tests/lib` patch's `EXT_LIB` rows, below), and run them with their `make suite` (their README), which the tier runs. An `EXT_LIB` patch with an `ORACLE_C`
argument links, in place of `libpdlang_ext.a`, a library of its `ORACLE_C` classes (`externals/build.sh <target>
<dir> --classes`, with its `ORACLE_INC` folders and its `ORACLE_SHARED` sources as `--shared`:
`$BUILD/extlib-c/<patch>/<target>/libpdlang_c.a`) and no runtime library (the object carries the runtime), as a user
of another library links it; a source that needs C flags of its own for a cross target (a library's `cross-cflags`) does not build there. By
hand, from this tree, with the repository mounted (`ci/container.sh` mounts `PDLANG_CYCLONE_SRC` at its `C_CYCLONE`
path, `/inputs/pdlang-cyclone`, `PDLANG_ELSE_SRC` at its `C_ELSE` path, `/inputs/pdlang-else`, and sets each variable to its mount path inside
the container, so `$C` is expanded there, in single quotes):

    PDLANG_CYCLONE_SRC=$(realpath ../pdlang-cyclone) ci/container.sh run sh -c 'C=$PDLANG_CYCLONE_SRC; make -C tests validate check \
      CASES_DIR=$C/tests/suite/cases PATCHES_DIR=$C/tests/suite/patches DEVIATIONS=$C/tests/suite/deviations.tsv \
      ROOT_DIR=$C PDLANG=<pdlang> BUILD=$SCRATCH_DIR/tb GOLDEN=$SCRATCH_DIR/tg GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE" -j4'

For the ELSE repository, `C=$PDLANG_ELSE_SRC` and `PDLANG_ELSE_SRC=$(realpath ../pdlang-else)` in place of the
cyclone ones.

## The forms sig leg in the suite

The forms gate's last leg, `sig` (`tests/tools/sweep.py --quick` over the per-object form probes' passing signal rows), is
`cases/hvfsig.mk`'s `-hvcc` rows (batches 1, 3, 4 and 10-19 and their follow-up lists, 1181 rows); the leg and its
row lists are gone. Each bar sweep.py held on a row, and what holds it here:

- Native renders >= 90 dB vs native hvcc, on the ctx ABI: `exact` on the `-hvcc` row vs hvcc's golden, a stronger
  bar (every sample equal, but for the NaN rule). sweep.py renders 100 host blocks of 480 frames; the suite's host
  calls the module in blocks of 64 frames for FRAMES frames, and hvcc's in calls of 64 too: hvcc mode's signal path
  does not depend on the host block (every moved row is exact at 64, as the leg passed it at 480, but for three
  `pow~` rows, `snr` as the leg held them, below).
- The same on the render ABI (sweep.py's `mul` columns, `pdlang_render`, the dev `render-emit-mul*` commands): not
  held here. Every public build is the ctx ABI, and the render ABI is built by the dev commands only, so its
  lowering lines (the render block loop, `entry_alloca`'s state slots) are the covdiff's gap; the corpus sweep and
  pdref still build it.
- wasm32 renders >= 90 dB vs hvcc's emcc build: the derived `-hvcc-wasm32` row, `exact` vs the native golden, with
  `golden-wasm-check` holding that hvcc's emcc build reproduces that golden (in the whole run above, whose
  1181 `hvfsig` goldens are the tree's: 1177 of the 1181 byte for byte,
  `hvfsig-f81_cp19` and `-f83_da18` but for their NaN samples' signs, `hvfsig-pw03_k_frac` and `-pw08_neg_base` by
  their own emcc goldens, above, and each of pdlang's wasm32 renders equals its native one byte for byte).
- hvcc's own intra-cluster (several hvcc builds agree): the oracle's bar, not pdlang's; a golden is two hvcc builds'
  renders kept only when byte for byte equal (stronger), and `golden-check` renders a third.
- The fma count, on every target: `fma` on the `-hvcc` row, its `-hvcc-wasm32` row and its `-hvcc-thumbv7em` row
  (each target's own build): the `llvm.fma.f32` calls of the build's -O0 IR equal hvcc's `__hv_fma_f` calls in its
  C, or lie in [live, all] where hvcc keeps fmas on signal chains that reach no output (`checks/_fma.py`
  `hvcc_dead_fmas`, sweep.py's dead-fma rule).
- The ARM fusions: `fma` on the thumbv7em row, the object's `vfma.f32` count vs the fmas left in its -O2 IR after
  `opt -passes=function(early-cse,instsimplify,dce)` minus those with a +-1.0 multiplicand (sweep.py's rule too).
- No `.f64` instruction on ARM: `fma` on the thumbv7em row, the object disassembled for the Cortex-M7 (a superset of
  the M4F's encodings: with the object's own M4F attributes llvm-objdump prints a double-precision instruction as
  `<unknown>`, so any `<unknown>` fails too). The ARM link itself: `link`.
- No `pdlang.fmaf.cr` helper call on wasm32: `fma` on the wasm32 row.
- No fast-math: `fma` on every target, no fast-math flag or unsafe-fp attribute in the -O0 IR, none of
  reassoc / contract / afn / arcp / fast in the -O2 IR.
- sweep.py's non-gating reports: its `# inexact rows` (a passing row with differing samples) is a FAIL of `exact`
  here. Two of the moved rows were in it, `f81_cp19` and `f83_da18`: their every sample is a NaN whose sign differs
  between hvcc's native build and pdlang's renders (and hvcc's emcc build), so sweep.py counted them differing and its SNR was inf; both are
  `exact` (the NaN rule). Three were rows of `pow~` with a constant exponent, `pw03_k_frac`, `pw08_neg_base` and
  `pw20_ctl_symbol` (174.09 to 171.85 dB vs hvcc's gcc build): hvcc's C calls libm `powf` on every sample, while
  LLVM folds pdlang's `pow` by 0.5 into `sqrt` and by 2 into a multiply, which glibc's `powf` parts from by an ulp
  on 16 to 37 samples. They take `snr` at their measure (`deviations.tsv`, libm), pw03 and pw08 a `WASM_GOLDEN`
  argument (wasm's `powf` equals the folded `sqrt` there). Its `nonfinite` count: `exact`'s NaN rule is sweep.py's (a
  NaN sample equals any NaN sample, an infinity only itself); 125 of the rows' goldens hold non-finite samples.
- `noise~`: sweep.py seeds hvcc with seed 1 and gives pdlang hvcc's seeds (`--noise-seed`); the suite builds pdlang
  with its default seeds and writes those into hvcc's C.

What the `fma` check reads: `tools/render.sh` writes each build's IR at -O0 and -O2 (`<row>.O0.ll`, `<row>.ll`,
`-S -emit-llvm` with the row's flags) for a patch with an `fma` row (`FMA_PATCHES` in `derived.mk`, its `IR_FACTS`),
and the thumbv7em object is the row's own `<row>.o`. hvcc's facts are `golden/hvcc/<patch>.fma` (`fma_calls`, `dead`
and the rule's `status`), made by `rules.mk` from `oracle/hvcc_gen.py`'s C in `$BUILD/hvccfma/<patch>/` with
`checks/_fma.py --hvcc`: one hvcc run, not a render (it names no hvcc object id, so every run writes the same file);
every row of the patch waits for it. It depends on what the patch's hvcc golden's C does (the patch, the
abstractions it loads, `tools/tap.py` for a tapped copy, hvcc's files) and on `oracle/hvcc_gen.py` and
`checks/_fma.py`, and with `GOLDEN_CACHE` set it is kept in the golden cache keyed on those (and the image), so a
warm cache runs no hvcc for it ("Golden cache"). `make validate` fails on an
`fma` check on any other row than a `-hvcc` row against its patch's hvcc golden. The rules are copies of
`tests/tools/sweep.py`'s, so the suite imports none of the end-to-end runners; `python3 tests/checks/_fma.py --self-test` holds their
cases (sweep.py's self-tests' cases, the ARM ones through the real backend, `llc`; the `tests` leg runs it).

## Coverage, and moving a gate leg into the suite

`make coverage-behaviour` needs Pd's source: `PD_SRC=<dir>`, or `$SCRATCH_DIR/pdsrc` filled on the host with
`PDLANG_PD_SRC=$SCRATCH_DIR/pdsrc sh tests/tools/pd_src.sh` (the container sees the scratch dir), or `tests/tools/pd_src.sh`'s
cache. `make coverage-code` also writes the per-line export `$BUILD/cov/pdlang.lcov` of its instrumented pdlang
(`$BUILD/cov/target/release/pdlang`).

The behaviour reading is static (`tests/tools/coverage.py` `covered_cells`, `delivered`; its rules
`docs/DESIGN-suite-legs.md` section 6): a row covers a cell of a box on its patch's top-level canvas when a connection
into that inlet delivers the method, and a message box delivers only its first message's first atom (a number is
`float`, a word that method). So `[ft1 0.25, clear(` covers `ft1` alone, and a later message of a box (after `\,` or
`\;`) covers nothing whatever the trace shows: give each method a box of its own. Only a row in libpd or pdlang mode
with a check other than `refused` or `compiles` counts.

A probe leg of `ci/run.sh` moves here as rows (`cases/<family>.mk`, `patches/<family>/`), and the leg is deleted in the same
change. What `ci/run.sh full` runs beside the suite, the checks that are suite rows and as which families, and the
generators: `docs/DESIGN-suite-legs.md` sections 1-3. `tools/mkrows.py` writes the rows from the leg's rows file
(`exact` and `trace`, or with `--held` an `snr` bar per pd mode from a list of each row's dB, and with `--reasons` the `deviations.tsv` lines of those bars). The
block units and reblocked canvases (`fft~`, `ifft~`, `rfft~`, `rifft~`, `framp~`, `block~ N [overlap]` and what runs
inside it) are `cases/blockunit.mk`: a row matching Pd bit for bit is `exact`, one below it an `snr` bar of at least
120 dB (pdlang mode's binary32 transforms, `fft-float`; a binary64 transform's results that cancel to near zero), every
row's trace line-exact. The check that the rows lose nothing of the leg's code coverage:

    python3 tests/tools/coverage.py covdiff <leg>.lcov <suite>.lcov --only '^crates/pdlang-(front|control|codegen)/'

lists every line the leg's run covers and the suite's does not (exit 1 when there is one); `<leg>.lcov` comes from the
base's leg run with the instrumented pdlang above. For a plibpd leg (`tests/tools/plibpd.py`; each ARG is passed to every compile as plibpd's
`--pdlang-arg`, e.g. the `extpath` rows' `--ext-path=<dir>`)

    ci/container.sh run sh tests/tools/legcov.sh ROWS OUT BIN [ARG...]

makes it: plibpd in both pd modes on the rows file ROWS (the leg's `<row>/<row>.pd` paths, from a detached worktree of
the base under the scratch dir) with BIN, that instrumented pdlang, every process writing a profile, merged and
exported to `OUT/leg.lcov` with the Makefile's `-ignore-filename-regex`. For any other leg: run the base's leg, its
own runner and rows, from a detached worktree of the base with that instrumented pdlang (one binary for both runs
keeps the line numbers comparable; with no `crates/**` change the base's sources are the change's), each pdlang
process with `LLVM_PROFILE_FILE=<dir>/%p.profraw`, then `llvm-profdata merge` the profiles and `llvm-cov export
-format=lcov` them with the Makefile's `-ignore-filename-regex`. The move is safe when covdiff lists no line, or each
listed line is covered by a row the change adds or reached only by a driver path the suite does not take (the suite
compiles with `-c`, the plibpd legs with `render-emit-ctx --host-receive-all`, a sweep leg also its wasm32 and
thumbv7em emits), named in the change's description. Quote `make coverage-behaviour` and `make coverage-code`
(two runs: `coverage-behaviour` exits 1 while below its target, which stops one `make` before `coverage-code`) in
the base and in the change: a move should lower neither. `python3 tests/tools/coverage.py --self-test` tests covdiff and the behaviour reading's rules (two-word objects, no
cells for `pd`, `compiles` rows as no behaviour; the `tests` leg runs it).
