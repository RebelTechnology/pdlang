# Vanilla scope: the essential, compiled-in vanilla objects

Which vanilla Pd 0.56-5 objects pdlang aims to compile. The object list
is `crates/pdlang-front/data/vanilla-0.56-5.tsv`: every name vanilla Pd's object maker creates, 317 rows (aliases and subcommand
forms such as `array get` are rows of their own). This page splits those rows into **in scope**, **deferred** and
**excluded**.

## The rule

An object is **in scope** when it is built into vanilla Pd's core (`src/`, not `extra/`) and fits pdlang's ABI as it
is today: audio in and out through the render / process call, host parameters and receives, MIDI in and out,
`print`, and state the patch holds itself (tables, arrays, text buffers, values).

An object is **excluded** when it needs something that ABI does not have: the Pd editor or GUI process, the file
system, drawing (data structures), the network or other processes, the host's clocks, multichannel signals, or a
libpd-internal hook.

An object is **deferred** when it is an `extra/` external bundled with Pd rather than a core object: a future
extension, to be supported once the in-scope core objects are, and not counted in the in-scope rows.

Two overrides:

- **Built stays in.** An object pdlang already lowers in any mode (any probe of the tsv says `lowered`) is in scope,
  whatever its category. Nothing that has been built is excluded.
- **Aliases follow their target.** `f` is in scope because `float` is; `hslider` because `hsl` is.

Excluded objects are refused with a diagnostic, never miscompiled; none is refused for good: a
wider ABI widens the scope.

## Excluded (62 rows)

| Category | Why | Rows |
|---|---|---|
| Editor and GUI process | need the Pd editor, the keyboard or a dialog | `savepanel` `pdcontrol` `namecanvas` |
| Files | need the file system | `file`, its 20 subcommand rows `file define` `file handle` `file which` `file patchpath` `file glob` `file stat` `file size` `file isfile` `file isdirectory` `file mkdir` `file delete` `file copy` `file move` `file cwd` `file split` `file join` `file splitext` `file splitname` `file isabsolute` `file normalize`, and `textfile` `qlist` `soundfiler` `readsf~` `writesf~` |
| Drawing (data structures) | need the canvas and its scalars | `struct` `template` `drawpolygon` `drawcurve` `filledpolygon` `filledcurve` `plot` `drawtext` `drawsymbol` `drawnumber` `pointer` `vpointer` `get` `set` `element` `getsize` `setsize` `append` `scalar` `scalar define` `scalar d` |
| Network, processes, host clocks | need sockets, a child process or wall-clock time | `netsend` `netreceive` `cputime` `realtime` `pd~` |
| Process streams | write the host process's standard output, which a compiled patch does not own | `stdout` |
| libpd internal | libpd's own receive hook, not a Pd object | `libpd_receive` |
| Multichannel signals | the ABI has fixed mono signal connections | `snake~` `snake~ in` `snake~ out` `snake_in~` `snake_out~` |

None of these is lowered today, and every one is refused in every mode (none is an unknown class).
`text` and `array` stay in scope: their in-memory forms are patch state; only their
file messages (`read` / `write`) are refused.
`key` `keyup` `keyname` `openpanel` have moved into scope ("built stays in"): on a device with no GUI, keyboard or file
dialog Pd never sends from them, and libpd and pdlang mode compile a patch holding one as Pd runs it there, the box and
the chain only it feeds dropped with a `never-fires` warning (`docs/CLI.md`); hvcc mode refuses them.
`savestate` has moved into scope too: a compiled patch is never saved, so it does what it does in a patch Pd only
reads (In scope, below).
`pd~` (it runs a second Pd as a child process) and `stdout` (it writes the process's standard output) are two of
Pd's `extra/` externals, excluded by `docs/DESIGN-extra-bonk-pique.md`.

## Deferred (0 rows)

| Category | Why | Rows |
|---|---|---|

No row is deferred now. A deferred row is refused with a diagnostic in every mode until it is built, and then moves
into scope ("built stays in"). Pd's `extra/` externals were the deferred rows, and every one Pd's object maker creates
has moved (`pd~` and `stdout` excluded, above): `lrshift~`, `bob~`, `loop~`, `choice`, `sigmund~`, `fiddle~` (with its
creator `fiddle`), `bonk~` and `pique`. libpd and pdlang mode lower each by running the external's own C through the
externals runtime (`lrshift~`, `bob~`, `loop~`, `sigmund~`, `fiddle~` and `bonk~` as signal units, their methods and
`choice`'s and `pique`'s as calls on the run-time queue; `docs/DESIGN-externals.md`, `docs/DESIGN-extra-fft.md` for the
FFT of `sigmund~` and `fiddle~` and the shapes they refuse, `docs/DESIGN-extra-bonk-pique.md` for `bonk~`'s creation
flags and the values and messages it refuses, and for `pique` on the tables its `list` message names as constants, saved
or filled by one `tabwrite~`), hvcc mode refuses it.

## In scope (255 rows)

Every other row: 201 objects, their 26 aliases (two of them, `array d` and `text d`, are subcommand forms) and 27
other subcommand rows (`list`, `array` and `text` forms). How many of them each mode lowers today is in the summary line
of `make -C tests validate`: ``255 in scope (with a `compiles` row: hvcc N, libpd N, pdlang N)`` (below). Some
in-scope rows have a rule of their own:

- GUI aliases: libpd and pdlang mode read `page` `my_canvas` `my_numbox` `rdb` `radiobut` `radiobutton` `hdl` `vdl`
  `hslider` `vslider` `toggle` each as its target (a `page` sub-canvas as a `pd` one) and a bare `tgl` `hsl` `vsl`
  `nbx` `hradio` `vradio` `hdl` `vdl` box as Pd's defaults.
  `hdl` / `vdl`, Pd's old dial (its outputs are (index, 1) lists after an (old index, 0) list, not `hradio` /
  `vradio`'s floats), are lowered as a graph of vanilla boxes (`control/desugar/dial.rs`, `tests/cases/guidial.mk`);
  a dial with the same send and receive name, a number of cells Pd posts about or a record that is not the saved
  15-atom one stays refused.
- Control: `fswap` is read as `swap` in libpd and pdlang mode.
- Control: `savestate` is lowered in libpd and pdlang mode as its read-time replay (`control/desugar/savestate.rs`,
  `tests/cases/savestate.mk`): each `#A saved` record after an abstraction instance's box in its parent file goes out
  of the list outlet of every `savestate` of the instance's canvas and of its sub-patches that are not abstractions,
  in file order and the canvas's order, before any `loadbang` (the instance's own included); an instance with no
  record sends nothing. The bang outlet never fires (its connections are dropped with a `never-fires` warning). A
  list, a bang, a float or a symbol sent into the box prints Pd's post `savestate: ignoring message sent when not
  saving parent`, another selector `savestate: no method for '<sel>'`. An `#A saved` record Pd sends elsewhere (no
  abstraction instance before it in its file, or an array, a `text define`, a `scalar define` or a `clone` made
  after the instance) or holding a `$` is refused by name. hvcc mode refuses the class, as hvcc does.
- Control: `fudiformat` and `fudiparse` are lowered in libpd and pdlang mode on the static loadbang schedule and the
  timed path, where their input is known at compile time (their bytes and messages, Pd's posts included, as libpd
  makes them: `tests/cases/fudi.mk`); the run-time queue refuses both by name (a list whose length is a run-time
  message's text length), and hvcc mode refuses them as hvcc does (docs/DESIGN-control-runtime.md, "fudiformat /
  fudiparse").
- Control: `oscformat` and `oscparse` are lowered in libpd and pdlang mode on the static loadbang schedule and the
  timed path, where their input is known at compile time (the packet's bytes, the address parts and values, Pd's
  posts included, as libpd makes them: `tests/cases/oscpkt.mk`); the run-time queue refuses both by name (a list
  whose length is a run-time packet's), and hvcc mode refuses them as hvcc does (docs/DESIGN-control-runtime.md,
  "oscformat / oscparse").
- Signal: `fft~` `ifft~` `rfft~` `rifft~` and `framp~` are lowered in libpd and pdlang mode as block units over the
  root's 64-point tick, refused in hvcc mode: `docs/DESIGN-block-unit.md`, `docs/DESIGN-compat.md` `fft-float`.

## Classes outside vanilla Pd that the pd modes lower

The tsv holds only what vanilla Pd 0.56-5 creates, and this page's counts (the in-scope vanilla rows among them) are
over it. libpd and pdlang mode also lower some boxes of two external libraries, each with that library's behaviour:

- **cyclone**: the class's own C, run through the externals runtime against a committed descriptor
  (`docs/DESIGN-externals.md`).
- **ELSE's `knob`** (also spelled `else/knob`). Pd 0.56-5 has no `knob` class: its `src/` names it only in a comment,
  `src/g_all_guis.c:1163` at f009fd8d ("for compatibility with pre-0.47 unofficial IEM GUIS like "knob""), so the
  image's libpd cannot create the box (`knob ... couldn't create`). pdlang lowers it on purpose as ELSE's class
  (`pd-else` `ea4610c`, `Source/Control/knob.c`, the class made at 2755): a GUI value box whose float is clipped to
  its range, with its send and receive names (`control/desugar.rs` `GUI_FLOAT_LIBS`, `else_knob_as_knob`), and with
  `-fhost-gui` a listed host box (`control/hostgui.rs`, [DESIGN-host-gui.md](DESIGN-host-gui.md)); its listed
  deviation, the loadbang flag it does not read, is `gui-knob-loadbang` ([DESIGN-compat.md](DESIGN-compat.md)).
  Unlike a cyclone class, it is pdlang's own model of ELSE's C, not that C run through the runtime.

`knob` has no libpd oracle: its pd-mode rows would need ELSE loaded into the suite's libpd. So it is not one of the
317 tsv rows and is not counted in the in-scope rows. Its suite rows are hvcc-mode rows (`tests/cases/hvfctl.mk`,
`tests/cases/hvscope.mk`, `ctlprobe`'s `g51e`) and one pd-mode refusal (`fbat-f85_kn13`: a bare `knob 50 0 127`
with no host input is outside the static loadbang schedule). ELSE's other GUI value box, `popmenu` (`else/popmenu`),
is lowered in hvcc mode only, as hvcc's `libs/else/popmenu.pd` builds it; the pd modes refuse it
(`control/desugar.rs` `GUI_HVCC_ONLY`).

## Priority (recorded use)

Use of in-scope rows in the ELSE library's 275 abstractions, by boxes:

1. `value` / `v`: 642 boxes in at least 84 abstractions.
2. `switch~`: 72 boxes, 19 abstractions.
3. The `array` subcommands (`size` `define` `set` `get` `max` `sum`): ~140 boxes.
4. The `text` subcommands (`get` `define` `size` `set` `search` `delete` `fromlist` `tolist` `insert` `sequence`):
   ~130 boxes. Lowered in libpd / pdlang mode over a read-only text, and over a text written at run time by `set`,
   `insert`, `delete` and `text define`'s `clear` (at most 64 lines by default, `--text-line-cap=<n>` up to 1024,
   docs/DESIGN-compat.md), read by `get`, `size`, `search` and `sequence`; `fromlist` and `tolist` over a written
   text stay refused, as does a `text sequence -g` over a written text whose line holds two symbols in a row or
   ends in `,` (`PD_TEXT_SEQ_WRITTEN_G_REFUSAL`). The inventory's
   `text delete` row stays not lowered: its probes send a message Pd has no method for.
5. `makefilename`: 43 boxes, 14 abstractions. Lowered in libpd / pdlang mode over finite input sets (constants, a
   float the queue's interval analysis bounds, a finite symbol set), with `set` among constant formats and its
   symbols as send names (a nameless `s`'s right inlet, a `;` target `$k`, a nameless `v`'s name inlet); an open
   input and a run-time `set` format stay refused.

Items 4 and 5 need symbol values made at run time; their census, design and build steps are `docs/DESIGN-symbols.md`.
A connected `symbolatom` is built on that design: Pd's symbol atom box, its symbol a constant on the static loadbang
schedule and an id of the symbol table on the run-time queue (docs/DESIGN-control-runtime.md section 19).

Then `clone` (18: a clone of a control or signal abstraction is lowered in libpd / pdlang mode, expanded by the loader into its
instances and a router, with the round-robin phase (`next`, `this`, `set`) when a message box wired to the clone
sends it or any other box (an `[r]`, a `[t a]`) is wired to it, a signal inlet into every instance and a signal outlet their sum in Pd's order, `docs/DESIGN-clone.md`; `resize` and the multichannel flags stay refused), `tabsend~` / `tabreceive~` (18: done over a table that nothing else writes and only `tabreceive~`
reads, the sender before or after the receiver in Pd's DSP order; a table another object also writes or reads stays
refused). `vline~` is lowered in libpd / pdlang mode on the run-time queue (`docs/DESIGN-vline.md`): Pd's float,
list, `stop` and right-inlet rules on a segment list of at least 32 segments per box, its perform per sample; it is
refused in a `switch~` or reblocked canvas, with a signal into it, and in hvcc mode. (`bang~` is lowered in libpd / pdlang mode as Pd's per-tick clock on the run-time queue; beside
a block unit, in a `block~` / `switch~` canvas or beside a `; pd dsp` message it is refused by name. `vsnapshot~` is
lowered in libpd / pdlang mode on the run-time queue too: the block each tick publishes, a bang reading it at the
message's own offset in its tick; it is refused by the same four shapes, in hvcc mode, and for a message that is
not a bang or a float. `print~` is lowered in libpd / pdlang mode on the run-time queue as well: the nine lines Pd
posts for a block (`label:` and eight rows of `%.4g`), built in the module and handed to the host's
`pdlang_host_print_str`; it is refused by the same shapes, in hvcc mode, for a message that is not a bang or a
float, for a creation argument Pd refuses and for a label of more than 64 bytes.)

`bag` is lowered in libpd / pdlang mode on the run-time queue (its list in queue cells, at most 32 elements where Pd's is
unbounded: docs/DESIGN-compat.md; a creation flag other than `-u`, a symbol or a selector into its velocity inlet, and a
message that reaches the bag again from its own `bang` / `flush` output stay refused by name:
docs/DESIGN-control-runtime.md section 81); hvcc has no `bag`, so hvcc mode keeps refusing it.

`poly` is lowered in libpd / pdlang mode on the run-time queue (its voices in queue cells, at most 16 where Pd's count is
unbounded: docs/DESIGN-compat.md `poly-cap`; a `resize` message, a creation argument that is not a float, a message
Pd has no method for (a bang among them), a symbol or a selector into its velocity inlet and a message that reaches
the `poly` again from its own output stay refused by name: docs/DESIGN-control-runtime.md section 83). hvcc mode builds
the box from hvcc's own `libs/pd/poly.pd` and is unchanged; the inventory's box probe bangs the box, which Pd answers
with an error post, so the row counts as lowered by its args probe (a float, `FEED` in `tests/tools/forms/vanilla.py`).

Beside objects, the same probe hit four limits of pdlang's control layer, each the first error of many abstractions
(an abstraction used as a box, fed by `[loadbang]` or `[sig~ 1]`):

- "value computation is not modelled by the static loadbang schedule" (49 abstractions): control computation that
  only the run-time queue could do;
- "a message through a signal sub-patch's `inlet~` / `outlet~`" (47);
- control `expr` forms not built for vanilla Pd's semantics (56): symbol and table forms;
- "not a supported control target / source" (35).

These are scope work too: an in-scope object counts as done only where the patches that use it compile.

## How the scope is checked

Every probe of every tsv row is a row of the compliance test suite (`tests/cases/vanilla.mk`, `tests/README.md`
"Vanilla Pd's boxes"), each `compiles` or `refused` per mode as the tsv says; its in-scope count is the 255 rows above
(the excluded and deferred lists are on this page and must stay in step with the tsv).

`make -C tests validate` (`tests/tools/validate.py`, run by the tests leg of `full`) reads the excluded and deferred
sets from this page: every backticked name in the Rows column of the "Excluded" and "Deferred" tables above
(`tests/tools/forms/vanilla.py` `scope_excluded`). Its summary line holds ``255 in scope (with a `compiles` row: hvcc N,
libpd N, pdlang N), 62 excluded and 0 deferred held to docs/VANILLA-SCOPE.md`` (an in-scope box counts as lowered in a
mode when its box, args or queue probe row compiles there). It fails when an excluded or deferred name is not a created
tsv row or is listed twice, when the counts in this page's "Excluded (62 rows)", "Deferred (0 rows)" and "In scope
(255 rows)" headings differ from the tsv's, when an excluded box has a row that is not `refused` or a deferred box a
`compiles` row (the "built stays in" rule: a box that compiles moves into scope), or when either is refused as
`unknown object class` rather than with a diagnostic of its own, in any mode or probe (every name vanilla Pd creates
is a known class). The rows themselves are held to the tsv's cells by the same run, so the page, the tsv and pdlang's
results cannot part.
