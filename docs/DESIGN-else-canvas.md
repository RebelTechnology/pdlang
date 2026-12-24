# ELSE's canvas-reading classes in libpd / pdlang mode

The design for ELSE's classes that read their canvas (`struct _glist`: the owner chain, the canvas environment's
`$0` and arguments, the canvas's address as a name), led by the four the ELSE abstraction census ranks highest:
`dollsym`, `receiver`, `sender` and `var`, with `format`, `canvas.edit`, `route2` and `hot` beside them in the same
modules. pdlang's loader lowers `var` and `canvas.edit` (step E1) and `receiver` and `sender` with creation names
(E2) and `dollsym` (E3) itself, with no descriptor, and its control layer formats `format` (E4); pdlang-else's
generator refuses `route2` (a list outlet whose length is not one constant) and `hot` (`calls class_addpointer`). hvcc mode is not
touched: ELSE is a pd-mode library. Section 1 is the census, section 2 the options, section 3 the recommendation and
the build steps, section 4 the open questions.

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
"blockers by class" counts (26 / 23 / 22 / 22 patches for the four) are the patches where the refusal lister (a tool
kept outside this repository: it removes each refused box and compiles again) reached a box of the class within its 20 steps, these the boxes themselves.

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
  Measured (section 3, M9 and M10): the queue bounds a switch's cell by an interval of ids, from the empty name the
  cell starts with up to the names it takes, so a name computed at load is one candidate only once the fold below
  makes the switch a constant name; before that the interval holds every name interned between, and a message the
  switch could deliver there is analysed (and refused) as if it could reach that name's receives.
- **The fold.** A cell set once at load by one constant and never after is that name's plain receive (`[r name]`, a
  named `[value name]`, a named `[s name]`), placed in the bus order where Pd binds it: at its load-time bind, after
  every creation-time receive (`pd_bind` puts it at the head). The constant is the one the queue's load pass
  computes (a message box, a `symbol` box, `makefilename`, `format`, `dollsym`, a `value` count): the census's R1,
  R2, D1 and F2 names are all computed, none a message box, and the loader, which runs before the control layer,
  cannot fold them, so the fold is the control layer's (section 3, E5b and E5c). So R1, R2, D1's `[value]` and F2's
  `[s]` cost what (a) costs.
- **The run-time bind order.** A receive bound while the patch runs is the newest binding of its name: its case runs
  before the name's other receives. Two or more re-bindable receives whose candidate sets share a name (every
  learner shares the link name) are walked newest first: each name slot of such a receive keeps its rank among the
  slots linked to it through shared names (0 the newest binding), and a bind moves the slot to 0 and the slots ranked
  before it one place on, a move to the front that stays exact for any number of binds (a counter would stop at
  2^24 in an f32 cell); the name's case gives each of its `k` bindings its place, the count of the others ranked
  before it (`k - 1` compares), and delivers newest first, a selection over the `k` receives, each delivery
  generated once per place (`k^2`), so a set links at most 8 slots. A load-time named receive sharing the name is
  ranked the same way at its bind, the load; a nameless `[v]` named at load sharing it is refused (for the link
  name a cell counting the learners in learn mode guards the case, as `sender_ping`'s `s_thing` test does).
- **Covers.** Every census shape of the four classes and `canvas.edit`: 1,029 boxes; with `format` over finite
  symbols (`%s` of an id, compile-time formatting as `makefilename`'s, DESIGN-symbols.md S5 part 1) F1-F3, 525 more.
- **Stays refused.** `format` of run-time numbers (F4, 81: a GUI label's text, DESIGN-symbols.md Q6), `route2` and
  `hot` (their own descriptor limits, below), an open name set, a `knob` ping until the knob's lowering sends it.
- **DESIGN-symbols.md steps.** S1 (ids: built), S5 part 1 (finite formatting: built) and part 2a (the send-name
  switch and its id analysis: built, extended here to receives and shared values). Not S6: no census name is open.
- **ctx under the memory rule.** No allocation: per re-bindable receive one cell per name slot (two for
  `receiver`), one learn flag for a learner, one rank per name slot where two boxes share a name and per learner's
  link binding, and one learn-mode count per patch; per candidate name one compare in that name's bus. 105 learners
  (their slots not shared): 421 cells, under 2 KiB; the folded shapes and D4's lookup (rodata) cost none.
- **hvcc mode.** None: the queue machinery is pd-mode only.
- **Checks.** As (a), plus pdlang rows in `tests/cases/valfold.mk` for the re-bindable receive's vanilla form (a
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

The steps, in order; each is built and checked on its own, in pdlang (and pdlang-else for its rows
and `LOWERED_BY_PDLANG`). Every step's census check is the ELSE census re-run on the step's release build and on
its base's, over a flat copy of ELSE's abstractions (`OUT/flat`, `OUT/lib/else`) and both externals repos'
descriptors: the refusal lister on the 126 targets in `OUT/flat` in pdlang mode, with `-I OUT/lib`, `--ext-path` for
both descriptor folders, at most 1000 steps and 60 s a compile, the two "blockers by class" tables compared class by
class; the hvcc-mode irdiff is
`differing=0` in every step. A compile stops at its 20th error, so a class's boxes behind 20 others are named by
no row (47 of the 338 wired `receiver`s): a step whose boxes sit there counts them in the files the rows name.

| Step | Outcome | Files | Acceptance check |
|---|---|---|---|
| E1 `var`, `canvas.edit` (built) | V1-V3 (61) and C1 (25) lowered by the loader: `var` to its `[value]` sub-patch, `canvas.edit` to an init `nbx` of value 0 at its own index (a `[loadbang]` in a sub-patch would fire before its canvas's own loadbang boxes); refused by name: a `var` with no name, a source that may send a symbol or another selector into `var`, any input into `canvas.edit` but a bang | `crates/pdlang-front/src/pdtree/elsevar.rs`, pdlang-else `scripts/gen_suite.py`, `tests/pd/pel_l_*` | pdlang-else rows exact + trace in both pd modes; census: `else/var`, `else/canvas.edit` rows 0 |
| E2 the canvas environment; creation names (built) | instance frames carry `$0` (`elseargs::Frame`, the root patch's frame included); `receiver` / `sender` with creation names only (depth, `-local`, two names) become a `[pd receiver]` of an `[r]` per name into a `[route bang float symbol]` (a list of one atom out as that atom, as `receiver_list`) and a right outlet that never fires, and an `[s]`, a `[pd sender]` of `[t a a]` into two `[s]` (first name first) or a lone `[inlet]` (R3, R5, S1, S2: 549 boxes), each name realised as `canvas_realizedollar` against the walked root's frame, a `-local` name prefixed `.x<$0 of the file instance>.<canvas index>-`; the sender's ping is E6's; refused by name (one error per box): a box wired into a `receiver`, into a sender's inlet 1 or 2, a name that is not one plain symbol once realised (a `$k` past the root's arguments) | `pdtree/elseargs.rs`, `pdtree/elsenames.rs`; pdlang-else rows | pdlang-else `pel_n_*` rows (depth 0, 1, past the root, `-local` in two instances and a sub-patch, two names, none, three refused) exact + trace in both pd modes; census: `else/sender` rows 0, `else/receiver` rows only fed receivers (R1, R2, R4) |
| E3 `dollsym` (built) | the loader rewrites each `dollsym` (`else/dollsym`, the bare name with an ELSE descriptor loaded) into an `else/dollsym` box whose atoms are the walked root's frame (`$0`, the argument count, the arguments) and its stored symbol realised against it (`pdtree/elsedollsym.rs`); the control layer realises each symbol it gets against that frame (`elsenames::realize`): `symbol s` and a no-argument `anything` realise, store and send, `bang` sends the stored symbol (the empty symbol without one), a float or an `anything` with arguments sends nothing; a constant is realised at compile time on the static schedule and on the queue, a run-time id from a finite set through a rodata table of realised ids keyed by the box, the stored id a queue cell (a constant when only bangs reach the box); refused by name, one error per box: a stored or realised symbol that is not one plain symbol (a `$k` past the root's arguments), a run-time id from an open set. D1, D3, D4 lowered; D2's chain builds on the queue (shape M7 below: a `makefilename` of an escaped `$0` into `dollsym 1`), its module shape stopping only at the `receiver` it names (R1, M3), and D1's nameless `value` builds, alone (M6) and, folded at load by E5b, beside a nameless `[s]` (M4, M5) | `pdtree/elsedollsym.rs`, `control/dollsym.rs`, `control/symvals.rs`; pdlang-else `pel_o_*` rows | pdlang-else `pel_o_*` rows (depth 0, 1, past the root, at the root and in two instances, a load-time constant, a `sel`-chosen symbol, two refused) exact + trace in both pd modes; census: `else/dollsym` rows 0 |
| E4 `format` over symbols (built) | the loader names each bare `format` with an ELSE descriptor loaded `else/format` (`pdtree/elseformat.rs`); in the pd modes the control layer builds every patch holding one on the run-time queue (as `makefilename`'s) and formats each slot as ELSE's C does: the format read as `atom_string` writes it and scanned as `format_parsepattern` does (`%%` halved, a pattern `\` dropped), slot 0's input outputs, the other slots' inputs are queue cells (a list fills slots right to left, an `anything` its selector into slot 0), the output's backslash runs halved; a constant input formatted at compile time with `makefilename`'s glibc formatter, a run-time float into an integer slot or a symbol into `%s` from a finite set (the queue's interval analysis and ids) through a rodata table of the formatted names keyed by every slot's value (at most 4096); refused by name, one error per box: an open input set, a run-time float into a float or `%s` slot, a symbol into a number slot, a slot type or pattern ELSE posts about, skips or misreads (`%c`, `%a`, `L`, a flag after the width, a trailing `\`), a float past its slot's C range or one ELSE marks invalid. F1-F3 lowered; F4 (a run-time float format) and F5 stay refused by those texts | `pdtree/elseformat.rs`, `control/elseformat.rs` (`control/makefilename.rs`'s formatter and tables); pdlang-else `pel_q_*` rows | pdlang-else `pel_q_*` rows (constants of each slot type and backslash halving, `sel`-chosen symbols, a bounded counter, two slots, two abstraction instances, the bare name, four refused) exact + trace in both pd modes; census: `else/format` rows only F4 / F5 refusals |
| E5a names set by a constant message at load (built) | pd modes only, the load-time fold: nameless `[v]`s whose name inlets each get one constant `symbol` firing once at load (a fed-less `loadbang` through `trigger`s) hold that name's cell, bound after every creation-time receive (`symvals.rs` `pd_value_folds`, `build_queue.rs` `bq_pd_vfold_nodes`, `plan.rs` `pd_load_bind_serial`); an ELSE `receiver` fed one constant `symbol` once at load binds that name the same way (E5c, the control layer's). Refused by name, one error per box: a name set twice or while the patch runs (`PD_VALUE_REBIND_REFUSAL`) | `control/symvals.rs`, `control/plan.rs`, `control/qsim.rs`, `control/build_queue.rs` | pdlang `tests/cases/valfold.mk` (`pefo_*`: two folded `[v]`s, a metro read, a named `value` beside them, a name set twice refused) and pdlang-else `pel_r_*` (`symbol`, two names, `-local`, six refused) and `pel_n_rin` exact + trace in both pd modes vs libpd; census: `else/receiver` 24 patches, 311 rows (as written and prefix removed); every wired `receiver` is R1 (23 boxes), R2 (210) or R4 (105), 291 of the 338 named by a row, the first wire each refuses `pd id-name-init`, `else/format` or `pd savestate`: none gets a `symbol` message, so none folds; `v` 1 row (a nameless `[v]` named by `args` through `route` / `unpack`, an open set) |
| E5b computed names fold: nameless `[v]` and `[s]` (built) | pd modes, on the run-time queue: a nameless `[v]` or `[s]` whose name inlet the queue's probe generations show reached once (the most stores one path of the load runs), only in the load target and outside every loop (so no timer, no receive a run-time message can reach and no host input leads to it), with an id the interval analysis bounds to one name (a `[symbol <name>(` message, a `symbol` box, `makefilename`, `format`, `dollsym`, a send and receive at load: `symvals.rs` `pd_load_name_folds` over each store's `PD_NAME_SET` recording) holds that name from then. The queue is built again with the box tagged (`pd_mark_name_folds`; `build_queue.rs` `build_queue_with`, `bq_fold_next`): a box shown stored once at load by an id not yet bounded sends to no name until the probes bound it, and one the next probes no longer show so is untagged for good, so the builds end. A tagged `[v]` joins `pd_value_folds` (`pd_value_fold_name`); a tagged `[s]` is the constant-name send once its cell holds the name and sends nothing before, the empty name it starts with (`pd_send_fold_name`, `pd_send_switch`). Neither is then a send-name switch: `value_rebind_check` counts only the switches left and a folded `[s]`'s name as a send's, and a folded `[s]` has no id interval. Refused by name as before: a name inlet a run-time message reaches (the switch, built), two stores at load (`PD_VALUE_REBIND_REFUSAL`) | `control/symvals.rs` (`pd_load_name_folds`, `pd_mark_name_folds`, `pd_send_fold_name`, `pd_value_fold_name`, `value_rebind_check`, `pd_send_switch`, `pd_value_switch`), `control/build_queue.rs` (`build_queue_with`, `bq_mkfn_domains`, `bq_fold_next`, `bq_pd_vfold_nodes`); `control/makefilename.rs` and `control/elseformat.rs` unchanged: their refusals (`PD_MKFN_STR_RT_REFUSAL`, `PD_FORMAT_FLOAT_RT_REFUSAL`) are right for a float that can arrive | shapes M4, M5, M9, M10 build (M2, M6, M7 and an `[s]` named by a `format` at init with no timer keep building): pdlang `tests/cases/valfold.mk` `pefo_e_count` (M5), `pefo_f_mkname` (M10), `pefo_g_late` (an `[s]` named by `makefilename` at load after a `metro` has sent through it) and `pefo_h_twice` (a computed name stored twice, refused), and pdlang-else `pel_e_dsymc` (M4) and `pel_e_fmt` (M9), exact + trace in both pd modes vs libpd (pdlang-else's with ELSE's C); census not re-run: these boxes (F2's 105 `[s]`, D1's 23 `[value]`) sit behind the receivers, so no row reaches them yet |
| E5c the `receiver` as a control-layer box; its computed-name fold (built) | the loader keeps a `receiver` with a box wired into it as an `else/receiver` box whose atoms are its creation-name count, its realised creation names, its depth's frame (`$0`, the argument count, the arguments) and, with `-local`, its canvas's prefix (`elsenames.rs` `receiver_box`, as `else/dollsym` is kept); a receiver with nothing wired keeps E2's replacement. The control layer lowers it on the run-time queue: one cell holds the id of the symbol its inlet got (0, the empty symbol, until then); the queue's probe generations record each `symbol` into it (`PD_NAME_SET`) and E5b's rule (`pd_load_name_folds`, `pd_mark_name_folds`, `build_queue_with`) tags a box reached once at load by one name, a constant or one computed at load (`format`, `makefilename`, `dollsym`, a `symbol` box or message). The queue's graph gets a `[r <name>]` per creation name at the box's own place in the bus (`pd_bind_serial`), passed on while the cell holds the empty symbol, and one for the tagged name, realised and `-local`-prefixed as `receiver_proxy_symbol` does, at the next load-time bind serial (`pd_load_bind_serial`, first in the name's bus as `pd_bind` puts it), passed on once the cell holds it (`bq_pd_receiver_nodes`); a list of one atom comes out as that atom, of none as a bang (`receiver_list`). A `symbol` into a box the fold does not tag (set twice at load, or while the patch runs) is E5d's re-bind; a box whose feed never fires, or gives only the empty symbol, keeps its creation names; lists, `clear` and `bang` are E5d's too, learn mode E6's. Refused by name: a float or another selector (`else-receiver-input`); a bound name not one plain symbol once realised; at the loader, a fed receiver whose frame argument is not one float or plain symbol (`else-receiver-env`) | `pdtree.rs` (`else_names`), `pdtree/elsenames.rs` (`receiver_box`, `fed`, `RECEIVER_CLASS`), `control/elsereceiver.rs`, `control/classes.rs` (the known class in the pd graph rules), `control/qsim.rs` (`pd_else_receiver_q`), `control/symvals.rs` (`takes_sym_id`, `pd_name_ids`), `control/build_queue.rs` (`bq_graph`, `bq_pd_sent_names`, `build_queue_with`), `control/plan.rs` (the queue route); pdlang-else `scripts/gen_suite.py` | shapes M1, M3 (one instance and two) and M8 build (M11 and M12 keep their refusals, M13 is E5d's): pdlang `control/elsereceiver_tests.rs` and pdlang-else `pel_f_fmt` (M1), `pel_f_dsym` (M3 in two module instances, the first counting 0, the second 1), `pel_f_symobj` (M8) and `pel_f_before` (a creation name a send reaches before the load bind and not after), with the `pel_r_*` rows and `pel_n_rin` unchanged, exact + trace in both pd modes vs libpd running ELSE's C. Two instances build because the load target's interval walk (`range.rs` `range_walk`) walks only the arm of an `If` that its exact load-time intervals decide (a folded `[value]`'s name test: the second instance's count reads 1, not 0 or 1), and the readers of target 0's facts, the makefilename domains (`mkfn_domains`) and `pd_load_name_folds`, skip the untaken arm too (`range.rs` `load_arms`), so each instance's name is one candidate. Census: `else/receiver` rows 311 (24 patches) to 0: no row of the 126 targets stops at a receiver; the modules' first stops are now `else/route2`, `else/hot`, `else/pipe2` and R4's `savestate` (Q1), behind which R4's 105 receivers sit |
| E5d the run-time re-bind (`symbol`, lists, `clear`, `bang` and a shared name's bind order built) | Built: a `symbol s`, `s` not empty, at load or while the patch runs, any number of times, re-binds the box to `s`, realised and `-local`-prefixed (`receiver_proxy_symbol`), and empties its second name slot; the empty symbol, a constant or a run-time id, is ignored. A list of one or two non-empty symbols re-binds the first slot and empties or fills the second the same way (`receiver_proxy_list`); an empty list does nothing; `clear` unbinds both slots until the next `symbol` or list (`receiver_proxy_clear`); `bang` sends the slots out, `symbol <first>`, `list <first> <second>` or nothing (`receiver_proxy_bang`), the creation names until a re-bind or `clear`, realised names after it. The box's first cell holds the id of the first slot's last symbol, as it came (E5c's), and -1 once cleared; a box a list of two may fill has a second cell (`QSim::er_cells`), its probe recording `ER_NAME_SET2` (also a `clear`'s empty symbol), which rules out E5c's fold. One name in both slots (`list a a`) delivers its messages twice, as Pd's bind list holds the box twice. A box E5c's fold does not tag is tagged with each slot's candidates (`elsereceiver.rs` `er_mark_cands`): the non-empty symbols of the ids the queue's probe generations' domain of that slot's store holds (`PD_NAME_SET`, `ER_NAME_SET2`, at most 4096 each, `er_probe_cands` from `bq_mkfn_domains`), and `build_queue_with` starts again until the domains, with the candidates' receives in the graph, hold no other symbol (at most `MKFN_ROUNDS` restarts, then refused as open). The graph gets one `[r <name>]` per name each slot's candidates realise to (`er_cand_names`), each into its own hidden inlet at a run-time bind serial (`plan.rs` `pd_run_bind_serial`, after every creation-time and load-time one: a re-bind puts the box at the head of the name's bind list whenever it happens), passed on while that slot's cell holds a symbol realising to that name; the creation names' receives pass while the first cell holds the empty symbol, as in E5c. A candidate name, one a box sends to, that another box also binds after creation (re-bound too, or named at load by E5c's fold) is shared (`elsereceiver.rs` `er_sets`): each slot of such a box has a rank cell (`QSim::er_cells`), its place among the slots linked to it through shared names, 0 the newest binding; each bind of the slot (a `symbol`, a list's first then second name, a load-time fold's bind at the load, a re-bind to the name it holds too) moves it to 0 and the slots ranked before it one place on, as `pd_bind` puts the box at the head; the receive of the name's first binding (by box, then slot) delivers to all of them, each binding's place the count of the others ranked before it, newest first, each while its slot holds the name, and the others' receives do nothing (section 2, "The run-time bind order"). Refused by name: a symbol or list whose ids the final domain does not bound, or bounds to a symbol the tag lacks (`else-receiver-open`); a candidate name a nameless `[v]` named at load also takes (`else-receiver-value`: the value's binding takes a message silently, seen only by a read of the value, its place in the bind list not modelled); more than 8 slots linked through shared names (`else-receiver-set`: the delivery is generated once per binding and place, `k^2`, and a bind updates every rank of its set); a box re-bound or cleared while a message to a name it holds is being delivered is not modelled (Pd's `pd_unbind` frees the bind list element the delivery stands on, src/m_pd.c at f009fd8d); a list ELSE posts an error for, each by its post: more than two atoms (`too many name arguments`), a float (`can't take float as a name argument`), the empty symbol (`invalid symbol name` / `invalid name symbol`); a list into a `-local` box one of whose candidates realises to another name (ELSE prefixes a list's symbol unrealised, a `symbol`'s realised); a float and other selectors keep `else-receiver-input`. A run-time id of the empty symbol in a list does what ELSE's does to the slots, without its error post. `learn` / `forget` / `deactivate` are E6's. Pd's `receive` has no name inlet (src/x_connective.c `receive_new`): the vanilla forms that re-bind while running are the nameless `[v]` / `[s]` switches, built (M14) | `control/elsereceiver.rs` (the slots, the candidates, their receives, `bang`, the shared names' ranks and delivery, the refusals), `control/qsim.rs` (`er_cells`, `er_sets`), `control/symvals.rs` (`id_chain`, the id domains, `ER_NAME_SET2` in `pd_load_name_folds`), `control/build_queue.rs` (`build_queue_with`'s restarts, `bq_mkfn_domains`), `control/plan.rs` (`pd_run_bind_serial`) | built: shape M13 builds (queue): pdlang `control/elsereceiver_tests.rs` (a re-bind while running, first in the new name's bus beside a plain `[r]` created after the box; the last of two symbols at load; the empty symbol; a one- and a two-symbol list while running, a two-symbol list at load, one name in both slots, `clear` then `symbol`, `bang` before and after re-binds, a `-local` box's realised names out of `bang`; two receivers re-bound onto one name in either order, a re-bind to the held name moving the box first, three on one name of which one leaves and comes back, a load-time named box and a re-bound one, both slots of a box on a shared name, 8 boxes on one name; an open set, a nameless `[v]`'s name, 9 boxes on one name, each list ELSE posts for, a `-local` list of a `$` candidate, a float and another selector refused) and pdlang-else `pel_g_m13` (M13), `pel_g_head` (the head order between two plain `[r]`s, one created before the box and one after), `pel_g_empty`, `pel_r_rt` (a host bang's symbol), `pel_r_twice` and `pel_f_twice` (two symbols at load), `pel_r_list` (a two-symbol list at load), `pel_r_clear` (`clear` at load, then `symbol`), `pel_r_bang`, `pel_rl_list1`, `pel_rl_list2` (a one- and a two-symbol list while running, sent to before and after), `pel_rl_twice` (`list b b`), `pel_rl_clear`, `pel_rl_bang` (names out before and after a `symbol`, a list and `clear`), `pel_g_shared` (one `[symbol a(` into two receivers: the second-connected box binds last, so gets `a` first), `pel_rs_two` (two receivers re-bound onto `c` and the first again), `pel_rs_load` (a load-time named box and one re-bound while running), `pel_rs_loadfirst` (a box re-bound at load before a load-time named one, and again while running), `pel_g_refused_open`, `pel_rs_refused_value`, `pel_rs_refused_cap`, `pel_rl_refused_long`, `_float`, `_empty`, exact + trace in both pd modes vs libpd running ELSE's C; census unchanged (no census receiver is re-bound while running but R4, E6) |
| E6 the learner (one learner per patch built; several learners, R4 and the knob's ping left) | Built, in both pd modes on the run-time queue: the loader's sender replacement pings the link name first, before its sends: a `[pd sender]` of `[inlet] -> [t a.. b]` whose rightmost outlet bangs `[symbol <first name>(` into `[s .x-link]` (`elsenames.rs` `LINK_NAME`, one name per compiled patch as ELSE's topmost root's; `ping_symbol`: the first name realised, without the `-local` prefix, the empty symbol for a nameless sender, no ping for a first name `empty`), so a patch with no learner sends the ping to no receive. A receiver of a patch that spells `learn` gets a receive of the link name into its own hidden inlet (`ER_LEARN_INLET`, at a run-time bind serial), passed on only while its learn cell (`QSim::er_cells`) is 1: `learn` sets it, `deactivate` clears it, `forget` clears it, then `clear`s and sends `symbol none` out of the learn outlet; a ping in learn mode re-binds the box to its symbol as E5d's `symbol` does (none for the empty symbol), sends the symbol out of the learn outlet, then clears the cell (`receiver_anything`), so the sender's own send, right after its ping, reaches the newly bound box. Refused by name: a second receiver fed `learn` (`else-receiver-learners`: two learners bind the link name together and a ping that unbinds the first while Pd's bind list delivers to it is undefined, src/m_pd.c); a learner in a patch holding a `knob` (`else-receiver-knob`: ELSE's `knob` pings when banged, `knob_ping`, which the knob's lowering does not); a `learn` where the queue's interval analysis does not show the box out of learn mode (`else-receiver-relearn`, the probe recording `ER_LEARN_SET` of the learn cell: a second `learn` binds the link name twice, undefined at the next ping; so a `learn` reaches a learner at load, once, or after leaving learn mode on a path the load decides); `learn`, `forget`, `deactivate` or a ping while a ping is delivered (`else-receiver-ping`: ELSE leaves learn mode after its learn outlet fires); a ping of a `-local` sender whose realised first name Pd reads as a float; a `learn` the patch does not spell (`else-receiver-learn-made`). Left: several learners on the link name (its bind order, beyond E5d's ranks of at most 8 linked slots), R4's 105 learners (which also need `savestate`), a `learn` while the patch runs, and the knob lowering's ping | `pdtree/elsenames.rs` (`LINK_NAME`, `ping_symbol`, `sender_records`), `control/elsereceiver.rs` (`er_may_learn`, `er_learn`, `er_ping`, the refusals), `control/qsim.rs` (`er_learner`, `er_in_ping`), `control/symvals.rs` (`ER_LEARN_SET`); pdlang-else rows | pdlang `control/elsereceiver_tests.rs` (learn then a sender, `deactivate` before a ping, `forget` after learning, a sender of `empty` then one of `foo`, a learner with no sender, a nameless sender's empty ping; two learners, a `knob`, a `learn` from the learn outlet and a `learn` at each `metro` tick refused) and `pdtree/elsenames_tests.rs` (the ping's wires, its symbol), pdlang-else `pel_lr_learn`, `pel_lr_deact`, `pel_lr_forget`, `pel_lr_empty`, `pel_lr_nosender`, `pel_lr_nameless`, `pel_lr_local` (a `-local` sender pings its name unprefixed: the box learns it and gets only a plain send to it) and `pel_lr_refused_two`, `_knob`, `_ping`, `_relearn`, exact + trace in both pd modes vs libpd running ELSE's C; census unchanged (`else/receiver` and `else/sender` rows 0 before and after: R4's receivers sit behind `savestate`) |

The E5 shapes, measured on a build of an earlier tree with pdlang-else's descriptors (`dev route` and `dev
queue-diag`, the same text in libpd and pdlang mode; the refusal lister for the refusals after the
first; the vanilla ones also by `tests/tools/plibpd.py` in both pd modes, where Pd posts nothing):

| Shape | Boxes | Today | First refusal (deciding function) |
|---|---|---|---|
| M1 | R2: an init `loadbanger` into `[symbol knob]` into `format $0-%s-learn` into a `receiver`; a `metro` sends to the name | builds (queue; E5c binds the formatted name); exact + trace vs libpd running ELSE's C (`pel_f_fmt`) | — |
| M2 | M1's chain into a nameless `[s]`'s name inlet | builds (queue) | — |
| M3 | R1: a nameless `[value]` named at load by `dollsym 1` of an escaped-`$0` symbol, banged and counted up (`+ 1`), its count through `makefilename \$0-mod-%d` (escaped) and `dollsym 1` into a `receiver` | builds (queue; E5b folds the `[value]`, E5c binds the receiver), in one instance and in two (the second counting 1: target 0's walk takes the decided arm, E5c's row); exact + trace vs libpd running ELSE's C (`pel_f_dsym`, two instances) | — |
| M4 | M3's chain into a nameless `[s]` | builds (queue; E5b folds the `[value]` and the `[s]`); exact + trace vs libpd running ELSE's C (`pel_e_dsymc`) | — (with a name not set once at load, so no fold: `PD_VALUE_REBIND_REFUSAL`, `symvals.rs` `value_rebind_check`, a send-name switch in the patch) |
| M5 | vanilla: a nameless `[value]` named at load by `makefilename pid-%d` of 0 and counted up, beside a nameless `[s]` named at load by `[symbol pa(` that takes a `metro`'s count | builds (queue; E5b folds both); exact + trace vs libpd (`pefo_e_count`) | — (with a name not set once at load, so no fold: `PD_VALUE_REBIND_REFUSAL`) |
| M6 | D1 alone: `dollsym 1` names a nameless `[value]` at load, no send switch | builds (queue) | — |
| M7 | a `makefilename` of an escaped `$0` of a constant into `dollsym 1` into a nameless `[s]`, no timer | builds (queue; the static schedule refuses a name switch's patch) | — |
| M8 | a `[symbol a]` object box (not a message) at load into a `receiver` | builds (queue; E5c); exact + trace vs libpd running ELSE's C (`pel_f_symobj`) | — |
| M9 | F2: an init constant symbol through a `-local` ELSE `sender` / `receiver` pair, or a vanilla `[s]` / `[r]`, into `format $0-set-%s` into a nameless `[s]`'s name inlet, a `metro`'s floats into the `[s]` | builds (queue; E5b folds the `[s]`, which then sends to its one name); exact + trace vs libpd running ELSE's C (`pel_e_fmt`) | — (with a name not set once at load, so no fold: `PD_FORMAT_FLOAT_RT_REFUSAL`, `control/elseformat.rs` `fmt_slot_id`, raised in the switch's case, `symvals.rs` `pd_send_switch`: the switch's id interval runs from the empty name to its own and holds the receive's name, so the floats are analysed into the format) |
| M10 | M9 in vanilla boxes (`makefilename %s-set` for `format`) | builds (queue; E5b); exact + trace vs libpd (`pefo_f_mkname`) | — (with a name not set once at load, so no fold: `PD_MKFN_STR_RT_REFUSAL`, `control/makefilename.rs`, the same way) |
| M11 | R4's saved name: an abstraction's `savestate` (its instance's `#A saved` record) through `list trim`, `route`, `symbol` into a `[receiver 1]`, a named receive into it too | refused | `savestate` (outside scope, Q1); behind it the `symbol` into the `receiver` is E5d's (built: `else-receiver-open` where its names are not bounded, `else-receiver-value` or `else-receiver-set` where a nameless `[v]` named at load shares one or more than 8 name slots are linked through shared ones), and a message the named receive sends it that is not a `symbol`, a list of one or two symbols, `clear` or `bang` is `else-receiver-input` (`control/elsereceiver.rs`) |
| M12 | R4's learn: `learn` at load into a `receiver`, an ELSE `sender` sending to a name | builds (queue; E6: the first ping re-binds the box to the sender's first name, which it then receives); exact + trace vs libpd running ELSE's C (`pel_lr_learn`) | R4 itself: 105 learners on one link name and a `learn` while the patch runs (`else-receiver-learners`, `else-receiver-relearn`), behind `savestate` (Q1) |
| M13 | a `receiver` re-named while running (a `metro`'s `select` between `[symbol a(` and `[symbol b(`) | builds (queue; E5d re-binds it at each symbol); exact + trace vs libpd running ELSE's C (`pel_g_m13`) | — |
| M14 | vanilla: a nameless `[v]` re-named while running between two named `value`s; a nameless `[s]` re-named by a `select` of `symbol` boxes; a nameless `[s]` named through a named receive at load | build (queue); exact + trace line-exact vs libpd in both pd modes | — |

So the census's load-time names (R1, R2) are computed by the control layer already, on the queue's load pass,
not on the static loadbang schedule (which refuses a `value` computation, M6's static verdict); what stops them is
the loader, which runs first. R4 is the run-time half (E6) and needs Q1.

E1 and E2 need nothing of the others; E3 needs E2's frames; E4 needs E3 for F2's source; E5a needs E3 and E4 (its
names come from them); E5b needs E5a; E5c needs E5b's load rule; E5d needs E5c; E6 needs E5d. The Learn unit's
`savestate` boxes and `canvas.setname` are outside these steps (section 4): until they are decided the modules stop
at them, which the census re-run shows as their rows.

## 4. Open questions

- **Q1 `savestate`.** Every module holds `savestate` (245 boxes in 30 files), excluded by docs/VANILLA-SCOPE.md.
  Its bang outlet fires only when the parent patch is saved (`savestate_doit`, src/g_readwrite.c:41-46), which no
  editor does under libpd; its list outlet sends each `#A saved` record that follows the instance's box in the parent
  file, as the file is read, before any `loadbang` (`canvas_saved`, :78-86): constants of the compiled patch. A list
  sent to it when no save runs is Pd's post `savestate: ignoring message sent when not saving parent` (:52-61).
  Options: (a) keep it excluded (no module builds); (b) lower it as that read-time replay of the instance's saved
  records, a bang outlet that never fires and the post for a list. Recommendation: (b), as a step after E6, because
  no module compiles without it. Measured (section 3, M11): an instance's saved record naming its learner through
  the Learn unit's `savestate` path is refused first at the `receiver` and then at `savestate` itself, so R4's
  saved names (105) build only with E6 and (b) together.
- **Q2 canvas names.** `canvas.setname` (35 boxes) and the vanilla `pd-<name>` sends carry canvas methods
  (`goprect`, `vis`, `dirty`, `donecanvasdialog`) that change only GUI state under libpd. Options: (a) refuse them;
  (b) drop those methods with a warning (as `click` is dropped), refusing every editing method (`obj`, `connect`,
  `clear`: dynamic patching). Recommendation: (b). Answered (b), and built for both (section 1.3).

No change to the memory rule and no new host ABI entry is needed: option (c)'s caps are compile-time and its
candidates finite.
