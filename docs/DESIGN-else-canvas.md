# ELSE's canvas-reading classes in libpd / pdlang mode

The design for ELSE's classes that read their canvas (`struct _glist`: the owner chain, the canvas environment's
`$0` and arguments, the canvas's address as a name), led by the four the ELSE abstraction census ranks highest:
`dollsym`, `receiver`, `sender` and `var`, with `format`, `canvas.edit`, `route2` and `hot` beside them in the same
modules. pdlang's loader lowers `var` and `canvas.edit` (step E1) and `receiver` and `sender` with creation names
(E2) and `dollsym` (E3) itself, with no descriptor, and its control layer formats `format` (E4); pdlang-else's
generator refuses `route2` (a list outlet whose length is not one constant) and `hot` (`calls class_addpointer`). hvcc mode is not
touched: ELSE is a pd-mode library. Section 1 is the census, section 2 the options, section 3 the recommendation and
the build steps, section 4 the operator's questions.

Measured basis: the box census below, three scripts (`boxes.py`: one row per box of a class with what feeds it and
where its output goes; `shapes.py`: the rows grouped into shapes and counted; `classes.py`: every ELSE class the
Merda modules use and its state in pdlang-else), run together by `run.sh`, kept with this design's measurements
outside the tree (AGENTS.md section 3). They read ELSE's abstractions and C read-only from ELSE's upstream
checkout (porres/pd-else) at ea4610c on the host (not in the container; the forms below are generalised,
no box is quoted)
and pdlang-else's descriptors at 2155e7d. The targets are the census's 126 patches (ELSE `Abstractions/Audio` and
`Abstractions/Merda/Modules`, help files left out) and the 8 ELSE abstractions they instantiate that are no target
(`midi.learn`, `presets`, `count`, `dir`, `keypress`, `midi2note`, `ms2samps`, `samps2ms`). Pd's source is cited at
f009fd8d, ELSE's at ea4610c.

## 1. The census of the uses

### 1.1 What the classes do (ELSE ea4610c, Pd f009fd8d)

- **The canvas walk.** `canvas_getrootfor` (src/g_canvas.c:1382-1387) returns the canvas itself when it has no
  owner or is an abstraction, else its owner's root: the abstraction (or top-level patch) holding a box, through any
  sub-patch. A depth argument `d` walks `d` more roots up (`x_cv = canvas_getrootfor(x_cv->gl_owner)` while an owner
  exists): `[dollsym 1]` in a module's sub-patch names the root of the canvas that holds the module's box. For a
  module at the top level of a user patch that is the user patch's root, whose `$0` is 1001 in pdlang's numbering
  (pdtree.rs:1222: the root 1001, +1 per user-abstraction instance in parse order in the pd modes; Pd counts from
  the canvases made before the patch, so a `$0` number that reaches an output differs by one constant, which
  pdtree.rs's `dollar_zero_value` warns about); for a module inside a user abstraction it is that abstraction's
  instance, whose `$0` is its own.
- **Realisation.** `canvas_realizedollar(cv, s)` (src/g_canvas.c:290-302) is `s` itself unless it holds a `$`, else
  `binbuf_realizedollsym` against `cv`'s environment: `$0` the root's number, `$k` its k-th creation argument. A
  box spells such a symbol with an escaped dollar (`\\\$0` in the file), which Pd's load does not expand
  (pdlex.rs `restored`: `\\\$1` is the plain symbol `$1`), so the class realises it against the walked root.
- **`dollsym`** (Source/Control/dollsym.c:29-55): a first float is the depth (negative 0), a first symbol after it is
  realised at creation and stored; `bang` outputs the stored symbol, `symbol s` and an `anything` with no arguments
  realise `s`, store it and output it (:14-27). One symbol outlet.
- **`receiver`** (receiver.c:218-267): `[receiver [-local] [depth] [name1] [name2]]` binds up to two realised names
  at creation (`pd_bind`), with `-local` each name prefixed `.x<address of the box's own canvas>-`. Its only inlet
  is a proxy (`CLASS_NOINLET`, :262-263): `symbol s` unbinds both and binds the realised `s` (:81-102), a list of one
  or two symbols the same for two names (:104-164; a float or more than two names posts and changes nothing),
  `bang` outputs the bound names (:67-79), `clear` unbinds (:34-44). Outlet 0 passes on whatever reaches a bound name
  (:166-195); outlet 1 is the learn outlet. `learn` (:46-49) binds the link name `.x<address of the topmost
  root>-link` (`get_cname(x, 100)`, :209-216); the next `<link> <name>` message there (a ping, below) binds `name`,
  outputs it on outlet 1 and unbinds the link (:197-204); `forget` unbinds all and outputs `none` (:58-65),
  `deactivate` leaves learn mode (:51-56).
- **`sender`** (sender.c:145-179): `[sender [-local] [depth] [name1] [name2]]` realises its names at creation; its
  inlets 1 and 2 are symbol inlets on them (`symbolinlet_new`, :176-177). Every message into inlet 0 first pings (a
  `<link> <name1>` message to the link name when something binds it and `name1` is not `empty`, :68-74), then sends
  the message to each name, realised again and `-local`-prefixed at each send (`get_send_name`, :53-66), when
  something binds it (:76-134). ELSE's `knob` pings the same link name with its send name on every output
  (knob.c:1043-1049): together they are ELSE's "learn" (click a module's knob to learn, move another knob).
- **`var`** (var.c, 57 lines, no `g_canvas.h`): `[var n1 n2 ...]` holds `value_get` references to the named Pd
  values (:40-50); `bang` outputs the list of their floats (:15-24), a list sets the first `min(ac, n)` of them
  (`value_setfloat`, :26-32), an empty list is a bang. Its names are creation arguments: their `$0` is resolved by
  Pd's load, not by the class.
- **`canvas.edit`** (canvas.edit.c:69-80): binds a proxy to `.x<address of the canvas d owners up>`, outputs the
  canvas's `gl_edit` on `LB_LOAD` and on `bang` (:22-29), and again when the editor sends `editmode` or a box-making
  command to that name (:31-48). Under libpd no editor runs: it outputs 0.
- **Binding order.** `pd_bind` (src/m_pd.c:129-158) puts a new binding at the head of a name's list, so a send
  reaches the newest binding first. pdlang's queue keeps that order for creation-time receives (plan.rs
  `pd_bind_serial`); a receiver bound by a message is bound at that message's time, so it is newer than every
  receive created before it.

### 1.2 The uses, by shape

Command: `sh run.sh` (its `shapes.txt`; boxes and files are counted over the targets and the 8 abstractions; a
module's shape counts once per module, the `Learn` unit once per knob: 105 knobs in 22 modules).

| Class | Shape | Boxes | Files | Fed by | Depth | Output to |
|---|---|---|---|---|---|---|
| `dollsym` | D1 preset counter name | 23 | 23 | a constant symbol box holding the module's prefix and an escaped `$0`, at load | 1 | a nameless `value`'s name inlet |
| | D2 preset name | 23 | 23 | a `makefilename` of an escaped `$0`, the module's name and the counter, at load | 1 | an outlet: R1's name, and a `name` message into S1 |
| | D3 argument name | 7 | 4 | an instance's creation argument (`args` through `route`) or a constant symbol with an escaped `$0`, at load | 1 | a message box, a named send, a `trigger` |
| | D4 run-time symbol | 3 | 2 | a symbol from an inlet (presets' target names, midi.learn's `set` method) | 1 | a message box into ELSE's `retrieve`; a named send |
| `receiver` | R1 preset receiver | 23 | 23 | D2's symbol, once, at load | 0 | a `route list` into ELSE's `dispatch`, and V1 |
| | R2 learn command | 210 | 22 | F1's symbol, once, at load | 0 | a `trigger` (the learn / forget sequence) |
| | R3 local bus | 420 | 22 | nothing: `-local` and a constant name | 0 | a `symbol` box's right inlet, F2, savestate sub-patches |
| | R4 learner | 105 | 22 | `learn` / `forget` / `deactivate` (through ELSE's `changed` and a named receive) and a saved name (savestate) | 1 | ELSE's `rescale`, then the knob's `set`; its learn outlet into T1 |
| | R5 presets bus | 1 | 1 | nothing: a constant name with an escaped `$0` | 1 | a `route` |
| `sender` | S1 presets sender | 23 | 23 | a `name` message of D2's symbol, at load | 1 | a constant name with an escaped `$0`: R5 of the parent's `presets.m` |
| | S2 local bus | 105 | 22 | the knob's constant symbol at `loadbanger -init` | 0 | `-local` and R3's name: the unit's four R3 |
| `var` | V1 preset values | 23 | 23 | R1 (a bang reads, a list writes) | — | nothing (no outlet connection) |
| | V2 savestate values | 22 | 22 | `savestate`'s save outlet (a bang) | — | `savestate` |
| | V3 other | 16 | 5 | a `trigger`, a named receive, `route bang` / `loadbang`, a message box | — | ELSE's `dispatch`, `list prepend`, a `trigger` |
| `format` | F1 learn names | 210 | 22 | the knob's constant symbol at load (a `$0` prefix, `%s` and a suffix) | — | R2's name |
| | F2 set name | 105 | 22 | R3's symbol at load | — | a nameless `s`'s name inlet |
| | F3 saved names | 210 | 22 | a savestate sub-patch's inlet (the learned or saved name) | — | a `route`, `list prepend` |
| | F4 number display | 81 | 17 | a run-time float (`%f` / `%g` conversions, a `%s%d` pair) | — | a GUI's `set` message, an outlet |
| | F5 other | 5 | 4 | a file path, a button's send name | — | |
| `canvas.edit` | C1 edit mode | 25 | 25 | nothing | 1 | a comparison with 0 (a GUI's collapse logic) |
| `route2` | T1 learned name | 105 | 22 | R4's learn outlet (a symbol, or `none`) | — | the knob's saved-name path |
| | T2 other | 13 | 5 | | — | |
| `hot` | H1 | 80 | 27 | (no canvas read) | — | |

Totals (`shapes.txt`'s second table): `dollsym` 56 boxes in 29 files, `receiver` 759 in 24, `sender` 128 in 23,
`var` 61 in 25, `format` 611 in 25, `canvas.edit` 25 in 25, `route2` 118 in 25, `hot` 80 in 27. The census's
"blockers by class" counts (26 / 23 / 22 / 22 patches for the four) are the patches where `harness/blockers.py`
reached a box of the class within its 20 steps, these the boxes themselves.

What feeds the names, over the four classes and `format`'s name shapes (every sum here and in sections 2 and 3
is a line of `run.sh`'s `sums.txt`; the four classes and `canvas.edit` hold 1,029 boxes):

- **A creation-argument name** (realised at creation against a known root, or resolved by Pd's load): R3, R5, S1's
  name, S2, every `var` (V1-V3), C1: 635 boxes. The loader knows each of them.
- **A load-time constant or computation reaching a name or symbol inlet**: D1, D2, D3, R1, R2, F1, F2: 601
  boxes (286 of them of the four classes). Their value is fixed once the load-time walk has run: a constant
  symbol box, a `makefilename` of the per-parent instance counter (a `[value]` the instances count up at load), a
  `format` of a constant, an instance's arguments.
- **A run-time name**: R4 (105, the learner), D4 (3), F3 (210, the learned or saved names on their way to
  `savestate`): 318 boxes. The learner's names come from pings: the link name, then a `sender`'s first name or a `knob`'s
  send name, finite sets the compiler sees.
- **Not names**: F4 (81, numbers formatted for a GUI label), F5 (5), T1 / T2, H1.

So the first hypothesis holds with a correction: the modules' names are load-time but for the learner; the
`name` message goes into the presets `sender` (S1) as data for `presets.m`, not into a `receiver`. The one
receiver re-bound at run time is R4. The second holds: `[dollsym 1]` in a module at a user patch's top level names
the user patch's root (`$0` 1001 in pdlang's numbering), through `canvas_getrootfor`'s walk above.

### 1.3 What the modules need besides

Command: `sh run.sh` (`classes.txt`, `neighbours.txt`, `canvas_other.txt`). Over the 25 Merda modules (`*.m~`,
`presets.m`) and the abstractions they instantiate, the ELSE classes pdlang neither describes nor lowers, by
modules: `button`, `canvas.edit`, `canvas.setname`, `dollsym`, `receiver`, `selector` 24; `note`, `route2`,
`sender`, `var` 23; `bend.in`, `changed`, `ctl.in`, `format`, `note.in`, `pgm.in`, `ptouch.in`, `touch.in` 22 (the
MIDI inputs through `midi.learn`); `hot` 18; `slice` 12; ... And vanilla `savestate`, excluded by
docs/VANILLA-SCOPE.md ("needs the Pd editor"): 245 boxes in 30 files (every module's `init-savestate` and two per
Learn knob). `canvas.setname` (35 boxes in 33 files, a `$0` name at depth 2 in every module) names the module's owner canvas so
`goprect`, `dirty`, `vis` and `donecanvasdialog` messages reach it: GUI state only under libpd. So building the four
classes makes no module compile: each step's check is the census's rows of its class, and the modules' remaining
blockers are counted by the same re-run (section 3).

Built, pd modes only (Q2's answer (b)): `canvas.setname` (`else/canvas.setname`, the bare name with an ELSE
descriptor loaded) is a known class; the control layer reads the name of its first argument, as loaded, as a
canvas name and removes the box (`control/desugar/canvasmeth.rs`), so each of the four GUI methods sent there
(a `;` part, or a message box into an `s` / `send`) is dropped with the `canvas-gui-method` warning, as a
`pd-<name>` send's is, and every other message (`obj`, `connect`, `clear`, a selector the canvas has no method
for, ...) is refused by name, one error per box; a `canvas.setname` with a box wired into it (`name`, `depth`,
`mode`: a re-bind while the patch runs) is refused by name. A `$0` in its name (`$0-cnv`) gets no
`dollar-zero-value` warning, as a send name's does not; one in its depth or mode argument does. Pd + ELSE posts nothing for the four methods on a root
canvas bound at depth 1 or 2 (pdlang-else `pel_t_d1`, `pel_t_d2`, exact + trace in both pd modes; five
`pel_t_refused_*` rows). In the census the box was never a blocker (an unconnected unknown class, dropped with a
warning); the re-run's only new rows are two `obj` messages to a `canvas.setname` name (`batch.rec~`,
`batch.write~`), now refused as dynamic patching.

## 2. Options

### (a) The loader or desugar replaces each use by vanilla boxes

As ELSE's `args`, `default`, `message` and `initmess` are (crates/pdlang-front/src/pdtree/elseargs.rs,
elsedefault.rs; crates/pdlang-control/src/control/desugar/extload/elseinit.rs), a box whose names are known
becomes `[r <name>]`, `[s <name>]`, `[value <name>]`, a symbol box or a message box, at its own index.

- **What the loader needs.** The environment of each canvas a box can walk to: `elseargs::instance_frames`
  (elseargs.rs:52) holds every open instance's arguments, outermost first, and the expander numbers `$0` per instance
  (pdtree.rs:3592, `dollar_zeros`); a frame gains its `$0` so a depth-`d` box realises against frame `len - 1 - d`
  (`args` walks the same frames, elseargs.rs `replacement`). `canvas_realizedollar` is then
  `control/dollsym.rs` `pd_realize_dollsym` with that frame's atoms (built for E2 as `pdtree/elsenames.rs`
  `realize`, `binbuf_realizedollsym` with `tonew` set). A `-local` name becomes `.x<z>.<c>-<name>`, `z` the `$0` of
  the file instance holding the box and `c` its canvas's index there (Pd's text is a run-to-run address, so no row can
  pin it).
- **Covers.** The 635 creation-argument boxes: R3, R5, S1, S2 (sender names fixed: no box feeds a sender's name
  inlets), V1-V3 (`var` becomes a sub-patch of `[value]`s behind a `[route bang]`: a bang, or an empty list, into
  `[t b ... b]` reading each name into a `[pack f ... f]`, last name first so `pack`'s left inlet fires last; any
  other list into `[unpack f ... f]`, each outlet setting one name, the atoms past the names dropped as `var_list`
  drops them: `value_setfloat` has no output, so the order is invisible), C1 (`canvas.edit` becomes a
  `[loadbang]` at its index and its bang inlet, both into a `[0(`: `edit_loadbang` outputs on `LB_LOAD`).
- **Stays refused.** Everything named or fed by a message: the 286 boxes named at load by a message (D1-D3, R1, R2;
  the loader runs before the load-time walk and cannot know them, nor `format`'s F1 / F2 that feed them), the
  learner (105) and D4 (3). Also a `sender` whose name inlets are fed, a `receiver` fed anything, a `var` with no
  name or sent a symbol or an `anything` (Pd's `unpack` would post a type mismatch where `var` sets 0, and `var`
  has no `anything` method), `canvas.edit` sent anything but a bang (the editor's messages cannot reach it: its
  name is an address).
- **DESIGN-symbols.md steps.** None.
- **ctx under the memory rule.** None: the boxes are vanilla boxes of known names. The sender's ping is dropped
  where no receiver can learn (a patch with no R4); with one, the ping is kept (option (c)).
- **hvcc mode.** No effect: the loader's replacement runs in the pd modes only, as `args`'s does.
- **Checks.** pdlang-else rows exact + trace vs libpd with the class's C linked into the oracle (its
  `scripts/gen_suite.py` `LOWERED_BY_PDLANG`, as `args` / `default` / `message`), in both pd modes, each row an
  abstraction instance so the depth walk is exercised; pdlang unit tests of the replacement; release irdiffs.

### (b) A canvas model in the externals runtime

A `g_canvas.h` subset in pdlang-else's runtime (`t_glist` with `gl_owner`, `canvas_isabstraction`, the environment's
`$0` and arguments per instance, `canvas_getcurrent`, `canvas_getrootfor`, `canvas_realizedollar`), each instance's
canvas chain written by the descriptor's constructor from the loader's frames, so ELSE's C is described and linked
unchanged.

- **What it needs.** A bind table in the runtime that pdlang's own sends reach and that reaches pdlang's own
  receives: every `[s name]` / `;` send to a name a C object may bind at run time goes through the runtime, every
  `s_thing` a C sender reads must see pdlang's `[r name]`s, and both keep one bus order across the seam.
  `pd_bind` allocates a bind element per binding (`getbytes`, src/m_pd.c:139-148), `receiver_proxy_symbol` and
  `get_send_name` intern new strings (`gensym` of `snprintf` text, receiver.c:93-98, sender.c:58-64) while the patch
  runs: allocation at run time, which the memory rule forbids unless each pool is capped at compile time and a full
  pool refuses (a cap Pd does not have). `typedmess` from C into pdlang's receivers needs a control seam that today
  carries floats, bangs and the descriptor's fixed shapes (docs/DESIGN-externals.md 1.2).
- **Covers.** All 1,029 boxes of the four classes and `canvas.edit`, R4's learn included, with ELSE's own code.
- **Stays refused.** Nothing of these classes; a run-time name past the pool cap (posted once, a deviation).
- **DESIGN-symbols.md steps.** The symbol pool and its interner (S6) for the strings the C makes, and run-time ids on
  the control seam (S1's ids crossing into the runtime).
- **ctx.** The bind table (one entry per binding the patch can make: the boxes' names times their run-time
  candidates), the symbol pool (`P * L / 4 + P` words, DESIGN-symbols.md section 3), each object's struct.
- **hvcc mode.** None.
- **Checks.** As (a), plus the seam's unit tests in pdlang-else.

### (c) A mix: replacement where names are known, run-time names as switches

(a) for every creation-argument name; for names set by a message, the queue's run-time name machinery
(DESIGN-symbols.md section 2, "a send name", built for a nameless `[s]` and `[v]` as step S5 part 2a,
`control/symvals.rs` `is_pd_send_switch`, `is_pd_value_switch`) extended to receives: **a re-bindable receive**,
a name cell holding the id of each bound name, and for each candidate name a delivery case in that name's bus.

- **The candidate set.** The ids the queue's analysis bounds the cell to (as S5 part 2a bounds a send's): the load
  computations of D1, D2, R1, R2, F1, F2 are single constants, D4's and F3's the finite sets their sources make, R4's
  the link name and the names that can ping it (each `sender`'s realised first name, each `knob`'s send name, each
  saved name), each realised against R4's root. An open or over-cap set (4096 ids, S5 part 2a's cap) is refused.
- **The fold.** A cell set once at load by one constant and never after is that name's plain receive (`[r name]`, a
  named `[value name]`, a named `[s name]`), placed in the bus order where Pd binds it: at its load-time bind, after
  every creation-time receive (`pd_bind` puts it at the head). So R1, R2, D1's `[value]` and F2's `[s]` cost what
  (a) costs.
- **The run-time bind order.** A receive bound while the patch runs is the newest binding of its name: its case runs
  before the name's other receives. Two or more re-bindable receives whose candidate sets share a name (every
  learner shares the link name) are walked newest first: each bind stores a stamp (a counter cell incremented per
  bind) and the name's case visits them in descending stamp order (a selection over the `k` receives, `k^2`
  compares, run only while one of them is bound: for the link name a cell counting the learners in learn mode guards
  it, as `sender_ping`'s `s_thing` test does).
- **Covers.** Every census shape of the four classes and `canvas.edit`: 1,029 boxes; with `format` over finite
  symbols (`%s` of an id, compile-time formatting as `makefilename`'s, DESIGN-symbols.md S5 part 1) F1-F3, 525 more.
- **Stays refused.** `format` of run-time numbers (F4, 81: a GUI label's text, DESIGN-symbols.md Q6), `route2` and
  `hot` (their own descriptor limits, below), an open name set, a `knob` ping until the knob's lowering sends it.
- **DESIGN-symbols.md steps.** S1 (ids: built), S5 part 1 (finite formatting: built) and part 2a (the send-name
  switch and its id analysis: built, extended here to receives and shared values). Not S6: no census name is open.
- **ctx under the memory rule.** No allocation: per re-bindable receive one cell per name slot (two for
  `receiver`), one learn flag for a learner, one stamp where two share a name, and one bind counter and one
  learn-mode count per patch; per candidate name one compare in that name's bus. 105 learners: 422 cells, under
  2 KiB; the folded shapes and D4's lookup (rodata) cost none.
- **hvcc mode.** None: the queue machinery is pd-mode only.
- **Checks.** As (a), plus pdlang probes in `tests/cases/vanobj.mk` for the re-bindable receive's vanilla form (a
  nameless `[v]` / `[s]` named at load, which the fold makes plain), and the census re-run per step.

**`route2` and `hot` are separate.** They read no canvas: `route2` (route2.c, 120 lines) needs a list outlet whose
length differs per message and `hot` a pointer method (pdlang-else INVENTORY's refusal texts). In the modules
their uses have fixed shapes (T1: a one-symbol message), so they are the descriptor generator's work (a per-use
outlet shape), not this design's; the census rows show them beside the four and they stay in the backlog item.

## 3. Recommendation and steps

**Recommendation: (c).** (a) alone covers 635 of the 1,029 boxes and none of the modules' preset or learn paths,
which are named at load by messages; (b) covers everything with ELSE's own C but needs a bind table across the
control seam, the symbol pool and run-time allocation the memory rule forbids, for 105 learners whose candidates
are finite anyway. (c) keeps ELSE's C out of the shipping path for these classes, as `args` and `message` do, reuses
the queue's built name machinery, and costs no ctx for 924 of the 1,029 boxes (all but the learners).

The steps, in order; each is one Worker task of about 100-150 tool calls in pdlang (and pdlang-else for its rows
and `LOWERED_BY_PDLANG`). Every step's census check is the ELSE census re-run on the step's release build and on
its base's, over a flat copy of ELSE's abstractions (`OUT/flat`, `OUT/lib/else`) and both externals repos'
descriptors: `ci/container.sh run python3 harness/blockers.py <the 126 targets in OUT/flat> -I OUT/lib --mode
pdlang --bin "<pdlang> --ext-path=OUT/desc_else --ext-path=OUT/desc_cyc" --max 20 --timeout 60 --err-width 0
--json OUT/blk.json`, the two "blockers by class" tables compared class by class; the hvcc-mode irdiff is
`differing=0` in every step.

| Step | Outcome | Files | Acceptance check |
|---|---|---|---|
| E1 `var`, `canvas.edit` (built) | V1-V3 (61) and C1 (25) lowered by the loader: `var` to its `[value]` sub-patch, `canvas.edit` to an init `nbx` of value 0 at its own index (a `[loadbang]` in a sub-patch would fire before its canvas's own loadbang boxes); refused by name: a `var` with no name, a source that may send a symbol or another selector into `var`, any input into `canvas.edit` but a bang | `crates/pdlang-front/src/pdtree/elsevar.rs`, pdlang-else `scripts/gen_suite.py`, `tests/pd/pel_l_*` | pdlang-else rows exact + trace in both pd modes; census: `else/var`, `else/canvas.edit` rows 0 |
| E2 the canvas environment; creation names (built) | instance frames carry `$0` (`elseargs::Frame`, the root patch's frame included); `receiver` / `sender` with creation names only (depth, `-local`, two names) become a `[pd receiver]` of an `[r]` per name into a `[route bang float symbol]` (a list of one atom out as that atom, as `receiver_list`) and a right outlet that never fires, and an `[s]`, a `[pd sender]` of `[t a a]` into two `[s]` (first name first) or a lone `[inlet]` (R3, R5, S1, S2: 549 boxes), each name realised as `canvas_realizedollar` against the walked root's frame, a `-local` name prefixed `.x<$0 of the file instance>.<canvas index>-`; the sender's ping dropped: only a receiver fed `learn` can take it, and every fed receiver is refused; refused by name (one error per box): a box wired into a `receiver`, into a sender's inlet 1 or 2, a name that is not one plain symbol once realised (a `$k` past the root's arguments) | `pdtree/elseargs.rs`, `pdtree/elsenames.rs`; pdlang-else rows | pdlang-else `pel_n_*` rows (depth 0, 1, past the root, `-local` in two instances and a sub-patch, two names, none, three refused) exact + trace in both pd modes; census: `else/sender` rows 0, `else/receiver` rows only fed receivers (R1, R2, R4) |
| E3 `dollsym` (built) | the loader rewrites each `dollsym` (`else/dollsym`, the bare name with an ELSE descriptor loaded) into an `else/dollsym` box whose atoms are the walked root's frame (`$0`, the argument count, the arguments) and its stored symbol realised against it (`pdtree/elsedollsym.rs`); the control layer realises each symbol it gets against that frame (`elsenames::realize`): `symbol s` and a no-argument `anything` realise, store and send, `bang` sends the stored symbol (the empty symbol without one), a float or an `anything` with arguments sends nothing; a constant is realised at compile time on the static schedule and on the queue, a run-time id from a finite set through a rodata table of realised ids keyed by the box, the stored id a queue cell (a constant when only bangs reach the box); refused by name, one error per box: a stored or realised symbol that is not one plain symbol (a `$k` past the root's arguments), a run-time id from an open set. D1, D3, D4 lowered; D2's module shape stops at its `makefilename` of an escaped `$0` (a run-time string holding `$` and a digit, refused by `control/makefilename.rs`), and D1's nameless `value` keeps its re-bind refusal (`symvals.rs` `PD_VALUE_REBIND_REFUSAL`): E5 | `pdtree/elsedollsym.rs`, `control/dollsym.rs`, `control/symvals.rs`; pdlang-else `pel_o_*` rows | pdlang-else `pel_o_*` rows (depth 0, 1, past the root, at the root and in two instances, a load-time constant, a `sel`-chosen symbol, two refused) exact + trace in both pd modes; census: `else/dollsym` rows 0 |
| E4 `format` over symbols (built) | the loader names each bare `format` with an ELSE descriptor loaded `else/format` (`pdtree/elseformat.rs`); in the pd modes the control layer builds every patch holding one on the run-time queue (as `makefilename`'s) and formats each slot as ELSE's C does: the format read as `atom_string` writes it and scanned as `format_parsepattern` does (`%%` halved, a pattern `\` dropped), slot 0's input outputs, the other slots' inputs are queue cells (a list fills slots right to left, an `anything` its selector into slot 0), the output's backslash runs halved; a constant input formatted at compile time with `makefilename`'s glibc formatter, a run-time float into an integer slot or a symbol into `%s` from a finite set (the queue's interval analysis and ids) through a rodata table of the formatted names keyed by every slot's value (at most 4096); refused by name, one error per box: an open input set, a run-time float into a float or `%s` slot, a symbol into a number slot, a slot type or pattern ELSE posts about, skips or misreads (`%c`, `%a`, `L`, a flag after the width, a trailing `\`), a float past its slot's C range or one ELSE marks invalid. F1-F3 lowered; F4 (a run-time float format) and F5 stay refused by those texts | `pdtree/elseformat.rs`, `control/elseformat.rs` (`control/makefilename.rs`'s formatter and tables); pdlang-else `pel_q_*` rows | pdlang-else `pel_q_*` rows (constants of each slot type and backslash halving, `sel`-chosen symbols, a bounded counter, two slots, two abstraction instances, the bare name, four refused) exact + trace in both pd modes; census: `else/format` rows only F4 / F5 refusals |
| E5 names set by a message (the load-time fold built; the run-time re-bind open) | built, pd modes only: the load-time fold. Nameless `[v]`s whose name inlets each get one constant `symbol` firing once at load (a fed-less `loadbang` through `trigger`s) hold that name's cell, bound after every creation-time receive (`symvals.rs` `pd_value_folds`, `build_queue.rs` `bq_pd_vfold_nodes`, `plan.rs` `pd_load_bind_serial`); an ELSE `receiver` fed one constant `symbol` once at load is the plain `[r name]` (`-local` names prefixed per canvas), bound at the end of the root's records (`pdtree.rs` `LOAD_BINDS`, `elsenames.rs` `load_symbol_into`, `load_bind_records`). Refused by name, one error per box: a name set twice or while the patch runs (`PD_VALUE_REBIND_REFUSAL`, `else-receiver-rebind`), a `receiver` fed a list, `clear`, `bang`, `learn` or `forget` (`else-receiver-input`). Open, the second half: the run-time re-bind (a name cell per receive, a case per candidate in each name's bus, the stamp order) and R4's learners | `control/symvals.rs`, `control/plan.rs`, `control/qsim.rs`, `control/build_queue.rs`, `pdtree.rs`, `pdtree/elsenames.rs` | pdlang `tests/cases/valfold.mk` (`pefo_*`: two folded `[v]`s, a metro read, a named `value` beside them, a name set twice refused) and pdlang-else `pel_r_*` (`symbol`, two names, `-local`, six refused) and `pel_n_rin` exact + trace in both pd modes vs libpd; census: `else/receiver` unchanged (24 patches, 311 rows, as written and prefix removed): every census `receiver` gets its name through a load computation (from `else/format` 192 rows, `[pd savestate]` 94, `[pd id-name-init]` 25: `dollsym`, `makefilename`, a `value` counter), never a literal `symbol` message, so R1 and R2 fold only once the loader's fold reads the control layer's load-time constants; `v` unchanged (1 row, a run-time name) |
| E6 the learner | `learn` / `forget` / `deactivate`, the link name, the sender's ping, the knob lowering's ping, the bind stamps (R4: 105) | `control/symvals.rs`, `control/desugar.rs` (`else_knob_as_knob`); pdlang-else rows | rows of learn from a sender and a knob, forget, two learners on one name; census: `else/receiver` rows 0 |

E1 and E2 need nothing of the others; E3 needs E2's frames; E4 needs E3 for F2's source; E5 needs E3 and E4 (its
names come from them); E6 needs E5. The Learn unit's `savestate` boxes and `canvas.setname` are outside these steps
(section 4): until they are decided the modules stop at them, which the census re-run shows as their rows.

## 4. Open questions for the operator

- **Q1 `savestate`.** Every module holds `savestate` (245 boxes in 30 files), excluded by docs/VANILLA-SCOPE.md.
  Its bang outlet fires only when the parent patch is saved (`savestate_doit`, src/g_readwrite.c:41-46), which no
  editor does under libpd; its list outlet sends each `#A saved` record that follows the instance's box in the parent
  file, as the file is read, before any `loadbang` (`canvas_saved`, :78-86): constants of the compiled patch. A list
  sent to it when no save runs is Pd's post `savestate: ignoring message sent when not saving parent` (:52-61).
  Options: (a) keep it excluded (no module builds); (b) lower it as that read-time replay of the instance's saved
  records, a bang outlet that never fires and the post for a list. Recommendation: (b), as a step after E6, because
  no module compiles without it.
- **Q2 canvas names.** `canvas.setname` (35 boxes) and the vanilla `pd-<name>` sends carry canvas methods
  (`goprect`, `vis`, `dirty`, `donecanvasdialog`) that change only GUI state under libpd. Options: (a) refuse them;
  (b) drop those methods with a warning (as `click` is dropped), refusing every editing method (`obj`, `connect`,
  `clear`: dynamic patching). Recommendation: (b). Answered (b), and built for both (section 1.3).

No change to the memory rule and no new host ABI entry is needed: option (c)'s caps are compile-time and its
candidates finite.
