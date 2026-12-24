# Run-time symbol values in libpd / pdlang mode

The design for symbols whose value is made while the patch runs: the blocker of `makefilename`, the `text`
subcommands and a connected `symbolatom` (docs/VANILLA-SCOPE.md, "Priority (recorded use)" items 4 and 5). hvcc mode
keeps its refusals (section 3). The build steps are section 5; step S1 is built (`crates/pdlang-control/src/control/symvals.rs`),
steps S2 and S3 (`control/text.rs`), step S5 part 1 (`control/makefilename.rs`) and part 2a (the send-name switches in
`control/symvals.rs`, `makefilename`'s `set`) and part 2b for the control table readers.

Measured basis: a census of every `makefilename`, `text` and `symbolatom` box in ELSE's 275 abstractions, cyclone's
abstractions, the OWL PatchLibrary, FascinationMachine, hvcc's `tests/pd` and pdlang's own test patches.

## What the census found

- **Use is ELSE only.** ELSE: 43 `makefilename` boxes in 14 abstractions, 132 `text` boxes in 18 (`get` 31, `define`
  22, `size` 21, `set` 13, `search` 12, `delete` 10, `fromlist` 8, `tolist` 7, `insert` 5, `sequence` 3). The OWL
  library, FascinationMachine and cyclone's abstraction: none of the three objects. hvcc's tests: 2 `symbolatom`, both
  unconnected (inert: lowered today as a comment). pdlang's harness: 9 `symbolatom` probes.
- **`makefilename`'s symbols go** out of the abstraction (11 boxes), into ELSE compiled objects (15), into `sel` (4),
  into `makefilename` again (4), into a name (`s` right inlet, `v` name inlet, `set $1` into a table reader: 4), into
  GUI properties (`color $1`, 6: no effect under libpd), into dynamic patching (`obj ... $1`, 2). None goes to `print`.
- **Their set is mostly finite.** By hand at the use site: 30 of the 43 boxes format a bounded integer (clock digits
  `%.2d` 00..59, `%.3d` 000..999, colours `%02x`) or a name known at load (`%s-$1` of `$0`, `%s-sr` of an array name);
  9 turn any number into text (`%g`, `0x%X`, `1/%d`; open); 4 need the file system or dynamic patching (excluded).
- **`text` is a data structure, not a symbol source.** 117 of the 132 boxes are stacks, deques, stores, sequencers,
  presets and Markov tables written at run time from the patch; 13 read `-k` saved name tables (note and interval
  names: symbols and numbers, read only except one); 2 read a text filled from a file. Every text name is a `$0-`
  name but one (a creation argument), and only one name inlet is fed (by an `r`).
- **These objects unblock no ELSE abstraction alone**: of the 14 + 18 abstractions only `any2symbol` uses vanilla
  objects alone (the 2026-11-12 inventory's `abstractions.tsv`); the rest also need ELSE compiled objects.

## Pd's rules (Pd 0.56-5, pure-data f009fd8d)

- **Interning.** `gensym` (src/m_class.c, via `dogensym`) returns the one `t_symbol` for a string, found in a hash
  table (djb2 hash) or created; a symbol is never freed. Equal strings are one pointer, so every comparison is a
  pointer compare: `sel1_symbol` / `sel2_symbol` (src/x_connective.c) bang on `s == x_atom.a_w.w_symbol`;
  `route_anything` matches the message's SELECTOR (`e->e_w.w_symbol == sel`), so `[route foo]` does not match
  `symbol foo` (its selector is `symbol`) but matches a message whose selector is a run-time `foo`.
- **Names.** A name is a symbol whose `s_thing` lists its bindings. `send_symbol` / `send_list` / ... (src/x_connective.c)
  do nothing when `x_sym->s_thing` is empty; `send_new` gives a NAMELESS `[s]` a symbol inlet on `x_sym`.
  `binbuf_eval` (src/m_binbuf.c) posts "%s: no such object" for a `;` target nobody binds.
  `binbuf_realizedollsym` builds a symbol such as `$1-x` at run time from a message's arguments.
- **makefilename.** `makefilename_scanformat` (src/x_connective.c, with `_formatscan`) accepts at most one conversion
  (`%s`; `%f %F %g %G %e %E %a %A`; `%d %i %c`; `%o %u %x %X`; `%p`; flags `+- #.0-9hlL`, `l` = long); a second one is
  "invalid format string" and the box then refuses every message. `makefilename_float` clamps to the int / long /
  unsigned range and `sprintf`s into a `MAXPDSTRING` (1000) buffer; for `%s` it formats the float with `%g` first.
  `makefilename_symbol` puts the symbol's name in a `%s` / `%p` format and 0 in a numeric one; `makefilename_bang`
  uses 0. An empty result outputs nothing; otherwise `outlet_symbol(gensym(buf))`. `makefilename_set` replaces the
  format. The default format is `file.%d` (`makefilename_new`).
- **text.** `text_define_new` (src/x_text.c) binds the name (`-k` keeps the contents in the patch, saved as `#A set
  ...`); the contents are a binbuf of atoms (floats, symbols, `;`, `,`; `$` atoms stay `A_DOLLAR` / `A_DOLLSYM`).
  Every client finds the buffer by name at each message (`text_client_getbuf`; "text: couldn't find text buffer"
  otherwise) and has a symbol inlet on the name (`text_get_new`'s `symbolinlet_new`). `text_get_float` outputs line
  `n` (lines end at `;` or `,`, `text_nthline`) as a list of RUN-TIME LENGTH, and its terminator on the right outlet.
  `text_sequence_doit` without `-g` sends each line to the receiver its first symbol names (`typedmess` on
  `s_thing`). `text_new` dispatches the subcommand names; `text_define` also takes `clear`, `set`, `addline`, `sort`,
  `send`, the editor's `click` / `close` and the file's `read` / `write`.
- **symbolatom.** `canvas_symbolatom` (src/g_text.c) makes a `gatom` of flavour `A_SYMBOL`. `gatom_set` stores
  `atom_getsymbol(argv)` (src/m_atom.c: a float becomes the symbol `float`) and `gatom_bang` outputs it on the outlet
  and to the send name; `gatom_symbol` / `gatom_float` / `gatom_list` set and bang; its initial value is the empty
  symbol (`gatom_getatom`).
- **print.** `atom_string` (src/m_atom.c) writes a symbol with a backslash before `;` `,` `\` space and `$` + digit,
  so a made symbol such as `a b` prints `a\ b`.

## pdlang today (the tree this design was written against)

- A run-time message's atoms have a compile-time TYPE (`QAtom`, `crates/pdlang-control/src/control/queue.rs`): a
  `QAtom::Sym` is a compile-time string; only floats (`QV`) are computed at run time. A scheduled message's shape
  (`QShape`) names its constant symbols. A symbol stored by a value object is refused (`QUEUE_VALUE_REFUSAL`,
  control/host.rs).
- Run-time choice among constant symbols exists in one form: a box re-targeted by constant `symbol NAME` message boxes
  holds the INDEX of its current table in a cell and dispatches under `QCond::BitsEq` (`pd_array_names`, prims.rs;
  `QSim::pd_array_name_q`, qsim.rs; docs/DESIGN-control-runtime.md section 60; constant `set` re-targets, sections
  57-59).
- `print` passes each atom to the host as `pdlang_atom { type, f, s }` (docs/STATE-ABI.md "Control output"); a symbol
  is a pointer to a NUL-terminated rodata string (`crates/pdlang-codegen/src/lower/queue_gen.rs`). The host formats.
- `makefilename` is refused by `refused_reason` (control/msg.rs, "value computation is not modelled by the static
  loadbang schedule"), `text` likewise, a connected `symbolatom` by `SYMBOLATOM_REFUSAL`.

## 1. Representation

**A symbol value is a 32-bit id**, held wherever a float would be (a 4r state cell, a queue node's payload word, a
dispatch local), as the f32 VALUE `k` (exact below 2^24, far above any cap; a state cell's initial value is then an
ordinary float, and a compare is `QCond::BitsEq` on the value's bits). Id `k` names the string `k` of the plan's symbol
table (`QueuePlan::syms`). A message atom holding one is `QAtom::Id`, a scheduled message's `QShape::I` (one payload
word).

- **The static table** (every plan with a run-time symbol): every symbol the compiler can see the patch make, in a
  fixed order: the constant symbols of the patch's messages and arguments that reach a symbol consumer (S1: in the
  order the queue generation first needs them, id 0 first; the shared-body pass starts from the flat pass's table so
  both give a string one id), then the outputs of every `makefilename` whose input set is finite (section 2). It is
  rodata (`pdlang_qsyms`, the NUL-terminated strings in id order, and `pdlang_qsymoff`, a `u32` offset per id), never
  ctx. Equal strings get one id, so Pd's pointer identity is id equality, and every comparison is one compare. A plan
  without a run-time symbol has no table (its IR is unchanged).
- **The pool** (only for a plan with an OPEN producer, step S6): `P` entries of `L` bytes in ctx, ids from the table's
  size upward, filled by a run-time interner that first looks the string up in the static table (a compile-time
  perfect hash or sorted search), then in the pool, then appends. A symbol made at run time that equals a constant
  is therefore that constant's id, as `gensym` would make it. Pd never frees a symbol; neither does the pool. A pool
  that is full cannot intern a new string: open question Q2.
- **Formatting.** A finite `makefilename` is formatted by the compiler (Rust's exact formatting of the f32 widened to
  f64, as glibc's `sprintf` is exact), never at run time. The open formatter (S6) does the integer conversions (`%d %i
  %u %o %x %X %c` with flags, width, precision) and `%s` at run time; the float conversions (`%g %f %e %a`) at run time
  need an exact binary-to-decimal conversion (no libc `snprintf` on Cortex-M) and are a separate step (S7) or stay
  refused for an open input.
- **print.** The host ABI is unchanged: a run-time symbol atom is `type 2` with `s` pointing into the table or the
  pool. The STRING stored is the name; the escaping `atom_string` does for `print` is done when the string is made (a
  second, escaped copy only for a string that needs one), so `tests/tools/pdlang_print_shim.c` and the hosts stay as they
  are.
- **The empty symbol.** Id 0 is the empty string (a `symbolatom`'s initial value, `symbol` with no argument).
- **Names.** A send / receive name and a `sel` case are Pd's symbol, as a run-time id's string is: a literal `$`
  (file text `\\\$0-rm-1`, the symbol `$0-rm-1`) as written, a dollar the load keeps as written (`\$2` past an
  abstraction's arguments) read as `$` (`bus_key`, control/msg.rs), so `[r \\\$0-rm-1]` takes `makefilename
  \\\$0-rm-%d`'s `$0-rm-1`. A `sel` case with a kept dollar, a name with any other backslash or a quote, stays
  refused. A message-box atom with a literal `$` (`[symbol \\\$0-q(`) is that plain symbol on the run-time queue
  (`pd_literal_dollar_symbol`, control/msg.rs), so it names the same bus and `sel` case; an atom that also holds a
  message-time dollar (`\\\$0-\$1`) is a dollar symbol.

## 2. Consumers: what each needs and what stays refused

Each class names its census count (ELSE boxes with such an edge).

| Consumer | Lowering | Stays refused |
|---|---|---|
| `sel` / `select` with symbol arguments (makefilename 4, text 12 with `route` / `==` / `!=` / `text search`) | `QCond` on the id against each argument's id; the reject outlet passes the id on | `==` / `!=` on a symbol (Pd: no method; a post) until a probe pins Pd's post |
| `route` | a run-time SELECTOR (a message box `$1 ...` with a symbol `$1`, `text get` of a line starting with a symbol) compares ids; a `symbol x` message keeps today's lowering (selector `symbol`) | |
| `print` (0 in ELSE, 7 harness probes) | the id's string as a `type 2` atom | |
| `symbol`, `t s` / `t a`, `pack s`, `list` with symbol slots, `$1` in a message box | a cell or payload word holding the id; `QShape` gains a run-time symbol atom | a list of run-time LENGTH (below, `text`) |
| a send name: nameless `[s]` right inlet, a `;` target `$1`, `v` name inlet (3) | a switch on the id over the names the patch binds (each case is today's constant-name send); any other id does what Pd does: nothing for `[s]`, the "no such object" post for `;` | a `[r]` / `value` / `throw~` re-bound at run time (changes the receivers of a name: the bus order, `pd_bind_serial`, is compile-time) |
| a table / array / text name (`set $1` into a reader, an `array` / `text` name inlet; 2) | section 60's candidate tables generalised from constant `symbol` boxes to any id: a switch over the patch's tables of that kind; an unknown id is Pd's "couldn't find" post and no action | a name that is no table of the patch at all (dynamic creation) |
| `makefilename` again (`%s`; 4) | finite: the compiler formats the product set; open: S6 | |
| a message box's dollar symbol (`[$0-$1(`, `[$1-x(`) | its realisation from the message (`binbuf_realizedollsym`): constant arguments a constant symbol; one run-time argument bounded by `makefilename`'s domain analysis, a float of one value its `%g` text, an id from a finite set a lookup of the realised strings' ids (docs/DESIGN-control-runtime.md section 94 item 5) | a float of more than one value (its `%g` text over an open set, Q6), an id from an open set, two run-time arguments in one symbol |
| GUI properties (`color`, `label` ...; 6) | dropped: no effect under libpd (to be confirmed by a probe that libpd posts nothing) | |
| file names and paths (`openpanel`, `soundfiler`, `text define read` / `write`) | none | excluded (docs/VANILLA-SCOPE.md "Files") |
| dynamic patching (`obj`, `connect` messages to a canvas; 2) | none | excluded: needs the Pd editor |
| a list leaving an abstraction (11 + 9) | whatever its consumer at the use site needs (pdlang inlines abstractions, so the use site decides) | |
| a symbol out of a C external's outlet | an id of the static table, docs/DESIGN-externals.md 2.13 | a symbol the external makes at run time, until S6 |

**makefilename.** Finite when its input set is: constants and creation arguments; a float whose run-time range the
queue's interval analysis bounds to `n` integers (Rule I's `Iv` / `range_walk`, control/range.rs, extended to
integer sets) for an integer conversion; a symbol id from a finite set for `%s`. Then the box is a lookup: `id =
base + clamp(trunc(f)) - lo` under the analysis's range (a value outside it cannot reach the box: the analysis
proves it). `set` with a constant format re-targets among finite formats as section 57 does among tables. A
format with two conversions is refused (Pd refuses every message then). A finite set larger than a cap (Q3) is
treated as open.

**text.** The contents of one text (one name per instance after `$0`) are run-time state: a binbuf of atoms (a type
word and a value word: f32 bits or a symbol id) with `;` / `,` atoms, a fill count, at most `C` atoms (Q1). Pd's
`text get` outputs a list whose length is known only at run time, which pdlang's messages cannot carry. The design
makes it compile-time again: **the shapes of a text's lines are a finite set the compiler computes** (the type vector
of each line: the `-k` contents' lines, plus the fixed shape of every message any `text set` / `insert` / `fromlist`
of that name receives, to a fixpoint through `text get` -> writer chains). A reader then dispatches on the line's
stored shape index to the fixed-shape message of that shape. A text whose shape set is larger than a cap (Q3), or
whose contents come from a file, is refused. Read-only texts (`-k` contents, no writer) need no ctx: their lines are
rodata, and `text get` / `size` / `search` / `tolist` over them are lookups. `text sequence` without `-g` sends each
line to the name its first symbol names: the send-name switch above. `text define`'s `click` / `close` (the editor
window) do nothing under libpd; `read` / `write` stay refused; `clear` / `set` / `addline` / `sort` are writers.
`text fromlist` and `text tolist` carry a whole text as one list. `text tolist` is lowered only over a text whose
total length is compile-time (read-only), otherwise refused until a run-time-length list exists (Q4). `text
fromlist` is `text define`'s `set` of the list's atoms (`text_fromlist_list`: `binbuf_clear`, then
`binbuf_restore`), so it is built where that `set` is and under its rules (S3); a list that holds a run-time symbol
(it may be `;` or `,`, which makes the line count a run-time value) or leaves an unterminated last line stays
refused.

**symbolatom (pd modes).** A cell holding an id, initial 0 (the empty symbol): `symbol` / `float` (stores the id of
`float`) / `list` set it and output it, `set` stores only, `bang` outputs it, to its outlet and its send name. Its
receive name is a host input carrying a symbol (`pdlang_send` takes floats today: a host symbol needs its symbol atoms,
docs/DESIGN-host-abi.md H3, Q5); without that, a `symbolatom` fed only from the patch is built and one with a receive name is refused.

## 3. ctx / state cost and hvcc mode

In docs/STATE-ABI.md's terms, only a pd-mode queue plan with a run-time symbol changes; every other module is
byte-identical (checked by the release irdiff of each step).

| Item | Where | Words |
|---|---|---|
| static symbol table | rodata | 0 ctx (strings + one `u32` offset each) |
| a symbol cell (`[symbol]`, a `pack s` slot, a re-targeted box's name, a `symbolatom`) | 4r, the id as an f32 value | 1 each |
| a run-time symbol atom of a queued message | the queue node's payload | 1 per atom (`max_pay` may grow) |
| a makefilename over a finite set | rodata lookup | 0 (1 more if a `set` re-targets its format) |
| a written text (S3) | 4r | `2 + L (W + 1)` per text: the line count, the overflow-post flag, a shape index per line and `W` atom cells per line, `L` = `TEXT_LINE_CAP` (64 lines by default, `--text-line-cap=<n>`), `W` its widest line shape (a stack of one-float lines: 130 words; of 4-atom lines: 322) |
| a read-only text | rodata | 0 |
| the pool (S6, open producers only) | ctx after the 4r cells | `P * L / 4 + P` (e.g. P 256, L 64: 4352 words = 17 KiB, sized by option) |

hvcc mode: no change. hvcc has no `makefilename` or `text` (docs/FORMS.md, both refused in every mode today), so they
stay refused there (the pd modes lower them). hvcc mode builds a connected `symbolatom` as hvcc does
(libs/pd/symbolatom.pd, a `__var` holding a symbol's hash; refused with `SYMBOLATOM_REFUSAL` where the hash reaches
more than a print), with hvcc's hash representation, not this design. The pd modes lower it as Pd's symbol atom box
(docs/DESIGN-control-runtime.md section 19): on the run-time queue its cell holds a symbol id of this table
(`PD_SYMATOM`, `QSim::pd_symatom_q`), taking the ids the S1 consumers take.

## 4. How each step is checked

- **Probes vs libpd**: rows of `tests/cases/vanobj.mk` (`tests/patches/vanobj/p<topic>_....pd`, never an object's name), in
  the `tests` leg of `full`: inf dB vs libpd with a line-exact `print` trace in both pd modes. Every step's probes print
  the symbols they make, so the trace checks the strings, the ids' identity (a made symbol equal to a constant takes
  the constant's branch of a `sel`) and the order. A probe must not make Pd post (the trace would hold the post),
  except a probe that pins one of Pd's posts on purpose ("no such object", "couldn't find").
- **The formatter**: a unit test over a committed table of (format, input, glibc output) rows under
  `crates/pdlang-control/testdata/<topic>/`, the outputs made once by a C program in the image (glibc's `sprintf`),
  covering every conversion, flag, width, precision, the clamps, `%%`, an empty result and the 1000-byte limit; plus probes vs libpd.
- **Shape closure (text)**: unit tests of the shape fixpoint (finite, capped, refused) in `crates/pdlang-control`;
  probes that write lines of several shapes and read them back in every order.
- **Layout**: a release irdiff per step: hvcc mode identical; in the pd modes only the step's new probes differ.
- **Scope**: the `vanilla-inv` leg's tsv rows (`crates/pdlang-front/data/vanilla-0.56-5.tsv`) move to `lowered` in the pd
  modes; `docs/STATUS.md` rows and `docs/OBJECTS.md` in the same commit.
- **Use**: after S2 and S5, re-run the census's use sites: ELSE abstractions cannot compile while their ELSE objects
  are unknown, so each step also adds a probe that copies an ELSE usage pattern into vanilla objects (chrono's clock
  digits, pvoc~'s `%s-$1` re-target, a stack / deque on `text`).

## 5. Build steps (each built and checked on its own, in order of recorded use behind their prerequisite)

- **S1 symbol values.** The id representation and the static table; `QShape` / `QAtom` with a run-time symbol atom;
  symbol cells for `[symbol]`, `t s` / `t a`, `pack s`, `$1` relays; `sel` and run-time-selector `route` on ids;
  `print` of an id; the source in S1 is a run-time choice among constant symbols (message boxes chosen by `sel` /
  `spigot` / a metro, stored in `[symbol]`, banged later). Checks: probes, irdiff. Prerequisite of every other step.
  Split in two parts:
  - **Part 1 (done).** The id representation and the static table (`SymTab`, `QueuePlan::syms`, the rodata strings
    and offsets); `QAtom::Id` / `QShape::I`; the pd-mode queue's `[symbol]` cell (`pdsymbol_*`: a bang outputs, a
    `symbol` message or any other selector stores and outputs, Pd's float / list defaults, its right symbol inlet
    stores; a nonzero number argument, a non-symbol into the right inlet and `symbol` with a float are refused, as
    Pd does not create the box or posts); `sel` / `select` comparing ids (`sel2_symbol` / `sel1_symbol`; a float
    argument of a symbol `sel` is the empty symbol, a `sel` whose first argument is a float rejects every symbol;
    the reject outlet passes the id on); `print` of an id (`type 2`, the string from the table); an id passed on
    through `trigger`'s bang and float outlets (a symbol is 0), `spigot`, `send` and a message box without `$`. Every
    other object refuses a run-time symbol with `QUEUE_SYMID_REFUSAL`, `route` with its own text. Probes:
    the p193 rows of `tests/cases/vanobj.mk` (the compliance test suite); unit tests:
    `control/symvals_tests.rs`. A printed empty symbol ends Pd's line with the separator before it (`symbol `);
    `tests/tools/plibpd.py` strips the trailing space on both sides of the trace.
  - **Part 2 (done).** `t s` (`trigger_list`: `atom_getsymbol` of the first atom, `float` for a float, `symbol` for
    no atom) and `t a` (the message as it is); `pack` with a symbol slot (`pack_new`: a cell per slot, a symbol slot
    initially the symbol `symbol`, its float / symbol inlets, `pack_float` / `pack_symbol` / `obj_list` /
    `pack_anything`, the output list with `list` before a leading symbol); a message box's `$k` names argument k
    of a symbol message or of one holding an id (`message_symbol` / `message_list`, src/g_text.c), so `$1` of a
    run-time or constant `symbol x` is `x` and `[$1 ...(` makes it the next message's selector; a run-time
    selector into `route` (`route_anything`: compared with each symbol argument, a case sending the rest), into
    `[symbol]` (stores it, `pdsymbol_anything`), `t a` / `t b` and `print`; `route` on a constant or run-time symbol
    message (`route_list` with one symbol atom via `pd_defaultsymbol`: a `symbol` argument matches, otherwise the
    reject outlet); a pd-mode one-argument `sel` with its right inlet connected, or one a list of two or more atoms
    may reach (`@hv __pd_sel1`: a cell holding the compared float or id that inlet sets, `select_new`'s
    `floatinlet_new` / `symbolinlet_new`; `obj_list` gives it a list's atom 1 before atom 0; the walk up the wires
    that finds such a list does not count a float list a host sends, compared by its first float). No lowered object
    schedules a message holding an id: `del` / `metro` send bangs, a symbol `pipe` stays refused, so
    `QShape::I` is still built only. Probes: the p194 rows of `tests/cases/vanobj.mk`. Left: a run-time id into `unpack`, `f` / `float`, a float `pack` slot, `list` objects, `value`, a send name
    or a table name (S5) stays refused (`QUEUE_SYMID_REFUSAL`); a run-time selector into `sel` or a `trigger` float
    or symbol outlet (Pd posts) is refused; a run-time symbol spelling `bang`, `float`, `symbol` or `list` used as a
    selector is an ordinary selector here, where Pd's `pd_typedmess` calls that method; a constant message with
    another selector (`foo 1`, `list a b`) keeps hvcc's `$k` indexing of its atoms (Pd drops the selector); the
    reject outlet of `route` sends a one-symbol list as `symbol x`, which every lowered consumer reads alike.
- **S2 read-only `text`.** `text define -k` / never-written texts as rodata; `text get` (line and field forms),
  `size`, `search`, `tolist`, `sequence -g` over them, with line-shape dispatch; `click` / `close` dropped. (13 ELSE
  boxes; the note-name tables.) Split in two parts:
  - **Part 1 (done).** `crates/pdlang-control/src/control/text.rs` (its module doc; docs/DESIGN-control-runtime.md
    section 65). The front end gives a `text define` the `#A set ...` record after it (Pd binds `#A` to the text or
    array created last); its lines are `text_nthline`'s. `text define` / `text d` / `text` with no subcommand: `-k`
    and a name, `click` / `close` do nothing, a bang's pointer only into `print` (`(pointer)`). `text get` (a float
    reads line `(int) f`; the whole line with its terminator first, 2 and an empty list past the end; the field
    number / count from the arguments or the float inlets) and `text size` (bang: the lines; float: a line's atoms,
    -1 past the end). A run-time line is a lookup in rodata tables (`QueuePlan::tables`: the atoms' values, a symbol
    as its id, each line's offset, length, terminator and shape index) and a dispatch on the shape index to one
    fixed-shape message per shape (symbols as `QAtom::Id`); a constant line is a constant message. `TEXT_SHAPE_CAP`
    (64, Q3) caps a text's line shapes and a reader's dispatch. Refused by name: every writer (`text define`'s
    `clear` / `set` / `addline` / `sort` / `read` / `write`, `text set` / `insert` / `delete` / `fromlist`, a send
    to the text's name), the pointer outside `print` and `-s` clients, the name inlets, a client of no text or of a
    name two texts define, `$` contents, every message Pd posts for (a constant field request past a line's end;
    a bang into `text get` is now Pd's post, S3 below). Probes: the p195 rows of `tests/cases/vanobj.mk`; unit
    tests: `control/text_tests.rs`. Left: a whole-line read at a run-time line also builds the past-the-end path
    (2 and an empty list), so a consumer that refuses a bang (`[$2 $1(`) refuses the reader; a field request past
    a line's end from a run-time field inlet outputs nothing as Pd does but without Pd's error post.
  - **Part 2 (done).** docs/DESIGN-control-runtime.md section 66; `control/text.rs`'s module doc. `text tolist` (a
    bang: the binbuf as one constant list, `;` / `,` as symbols, printed `\;` / `\,` as Pd's `atom_string`);
    `text search` (`text_search_new`'s keys: field numbers, `>` `>=` `<` `<=` `near`, several keys, the next
    fields past the last key; `text_search_list`'s walk, its best-match rule and -1; the `range` method; constant
    atoms searched at compile time, run-time floats and ids by unrolled lines and a best-line cell); `text
    sequence` over a read-only text, with and without `-g`, `-w sym` / `-w n` (the waits need no clock: a wait
    stops a `bang`), `line`, `step`, `bang` / a list, `stop`, `args` (the box's reachable states are compile-time,
    their steps constant messages; `-g` sends to each `receive` of the line's name in bus order). Refused by
    name: `auto`, `tempo` and `-t` (the clock `auto` plays on), a sequence whose line output reaches it again in
    one message, a `-g` name without a `receive` or bound by another object, a constant `line` past the end,
    fewer search atoms than keys, a relation on a symbol field, a float into `text tolist`. Probes:
    the p196 rows of `tests/cases/vanobj.mk`; unit tests: `control/text2_tests.rs`.
    Left: `auto` / `tempo` (a clock on the queue, as `del`'s, with `x_nextdelay`); a run-time `line` past the end
    moves to the end without Pd's post; every writer (S3 / S4).
- **S3 written `text`, one shape set (done).** The answers to Q1, Q3-Q5 and Q7 (section 6): every mode
  static; a per-text capacity in LINES, a write past it dropped and posted once; one cap each now; run-time-length
  lists and host symbols stay refused; recorded-use order. docs/DESIGN-control-runtime.md section 69;
  `control/text.rs`'s module doc ("Written texts"). A text a `text set` / `insert` / `delete` names, or whose `text
  define` can receive `clear` / `set` / `addline`, is held in 4r cells as lines (section 3): its count, a shape
  index per line, `W` atom cells per line, `TEXT_LINE_CAP` (64 by default, `--text-line-cap=<n>`) lines, initialised to the `-k` contents. A line's
  shape is its atom types and its terminator; the shapes are a fixpoint of probe generations from the `-k` lines'
  (each writer adds what it makes: an insert or whole-line set its message's types, a field write the old shape
  with fields replaced; closed through `text get` -> writer chains, of one text or of two), at most
  `TEXT_SHAPE_CAP` (64). Built: `text set` (whole line keeping its terminator, past the end an appended line, a
  field write from a constant field number, a run-time line number), `text insert` (before a line or after the last;
  an unrolled move of the lines after it), `text delete` (a line; below 0 every line), `text define`'s `clear`, and
  `set` / `addline` of constant atoms ending in `;` / `,`; `text get` (whole lines, constant fields) and `text size`
  over the cells (a shape dispatch). A write that would make a 65th line is dropped and the first one posts
  (docs/DESIGN-compat.md "Static capacities"). `text fromlist` is `text define`'s `set` of its list's atoms (a
  bang an empty list), under the same rules; a bang into `text get` / `text delete` (a float method only) is Pd's
  post `text get: no method for 'bang'` as the queue's `error` print, and nothing is sent. Probes: the ptf rows of
  `tests/cases/textfl.mk` and the `pnm_text*` rows of `tests/cases/nomethod.mk`. Refused by name: `text fromlist`
  without a name, with `-s` or of a list `set` refuses, `text tolist` / `search` /
  `sequence` over a written text and a `text get` field from its inlets (`PD_TEXT_WRITTEN_READER_REFUSAL`), `text
  set`'s field inlet, a constant line number below 0, `-k` contents with an unterminated last line or more than 64
  lines, a `set` / `addline` leaving an unterminated line or holding a run-time symbol, `sort`, `read`, `write`.
  Without Pd's post, otherwise as Pd: a run-time line number below 0 into `text set` / `insert`, a field write past
  a line's end, a `text delete` or field write past the end. Probes: the p199 rows of
  `tests/cases/vanobj.mk` (`p199a_stack` copies ELSE stack.pd's push / pop pattern); unit tests:
  `control/text3_tests.rs`. Left (S4): `text tolist` over a written text, a run-time field
  number into `text get` / `text set`, `sort`. The line capacity is `--text-line-cap=<n>` (1..1024, default 64,
  docs/CLI.md; the `text-line-cap` row of docs/DESIGN-compat.md). A message box
  ends `set` / `addline` lines with the symbol atom `;` / `,` (`\\\;` / `\\\,` in the file): the pd modes read it as
  Pd does since S4 (below), so a written text is filled from a patch file.
- **S4 written `text`, the rest (part done).** docs/DESIGN-control-runtime.md section 70. Built: a message box's
  symbol atom `;` / `,` (`\\\;` / `\\\,` in the file: `binbuf_text`'s one symbol `\;`, which `binbuf_restore`
  makes the symbol `;`) is one atom of its message in libpd / pdlang mode (`pdlex::restored`, `msg::split_msg_in`),
  printed `\;` as Pd's `print`, ending lines in `text define`'s `set` / `addline`; hvcc mode keeps hvcc's split.
  `text search` over a written text (every match form: `=`, `>`, `>=`, `<`, `<=`, `near`, symbol keys constant or
  run-time, several keys, `range`), the line slots unrolled with a shape dispatch each; `text get` of a written
  text with its field number and count from its inlets (a count chain, a window table per count). Probes:
  the p200 rows of `tests/cases/vanobj.mk` (ELSE-style queue and store patterns); unit
  tests: `control/text4_tests.rs`. `text sequence` over a written text (with and without `-g`, `-w`, `line` /
  `step` / `bang`): the onset is an atom index in a cell, found in the line layout at run time; probes
  the p216 rows of `tests/cases/vanobj.mk`, tests `control/text5_tests.rs`. Left: `text tolist` over a written
  text and a `text fromlist` list with a run-time symbol (run-time length), `text sequence -g` over a written text whose line has two
  symbols in a row or ends in `,` (`PD_TEXT_SEQ_WRITTEN_G_REFUSAL`), a run-time field number into `text set`,
  `sort`, and a `;` remote part whose receiver is the symbol `;` / `,`; each keeps its named refusal
  (`PD_TEXT_WRITTEN_READER_REFUSAL` now names `tolist` only).
- **S5 `makefilename` over finite sets.** Compile-time formatting matched to glibc, the domain from constants,
  creation arguments, finite ids and the interval analysis; `set` among constant formats; the send-name and
  table-name switches for its consumers (`s` right inlet, `;` `$1`, `v` name, `set $1` into readers, `array` name
  inlets from any id). (30 of the 43 ELSE boxes.) Split in two parts:
  - **Part 1 (done).** docs/DESIGN-control-runtime.md section 67; `control/makefilename.rs`'s module doc. Pd's
    `_formatscan` (one conversion, `%%`, the accept type per letter, `l`) and glibc's strings for `d i c o u x X f F
    e E g G s` with flags, width, precision and `h` / `hh` / `l` / `ll`, pinned against the image's glibc
    (`crates/pdlang-control/testdata/mkfn/glibc_rows.tsv`, from `glibc_rows.c`); Pd's float / symbol / bang methods (a
    float clamped and truncated, `%s` of a float its `%g`, a symbol into a number conversion 0, NONE and a bang into
    `%s` the format itself, an empty string nothing, a list its first atom). A constant input is a constant
    message; a run-time float into an integer conversion, and a run-time id into `%s`, a lookup over the domain the
    interval analysis bounds it to (probe generations until stable; Rule I bounds `%` and `mod` by their divisor),
    one rodata table of ids per box, at most `MKFN_SET_CAP` (4096, Q3) strings. The output reaches every consumer of
    a run-time id (S1). Refused by name: an open input, a set above the cap, two conversions, `set`, a float
    conversion or `%s` of a run-time float (S7 / S6), `%p`, `%a`, a format glibc reads apart from Pd's scan, an
    input past the int range, a string past 1000 bytes or with a byte past ASCII, a run-time string `print` would
    escape (a space, `;`, `,`, `\`, `$` and a digit), another selector. Probes:
    the p197 rows of `tests/cases/vanobj.mk`; unit tests: `control/makefilename_tests.rs`.
    Left (part 2 and later): a run-time string `print` escapes (a second, escaped copy in the table, section 1); a
    domain through `div` or a value object; open inputs (S6) and run-time float formats (S7).
  - **Part 2a (done).** docs/DESIGN-control-runtime.md section 68; `control/symvals.rs`'s module doc. The send-name
    switch over a run-time id whose id range the queue's analysis bounds: a nameless `s`'s right inlet (`send_new`'s
    symbol inlet: a cell holding the name's id, the empty symbol first), a message box's `;` target `$k`
    (`binbuf_eval`: local part, then each part's `,` messages; an id naming no receive is Pd's "no such object" post
    as a print line) and a nameless `v`'s name inlet (`value_symbol2`: a named `value`'s cell, or the box's own
    `vcommon`, 0 on every re-bind); each case today's constant-name send, any other id nothing for `s`.
    `makefilename`'s `set` among the constant `set <format>` boxes connected to it: a format cell, each format's
    strings interned at compile time. Refused by name: an id from an open set (unbounded, or a range past 4096
    ids), a range holding a name a table / `text` / delay line / `catch~` / `send~` / unsent `value` binds, a
    non-symbol into the right inlet or name inlet, a `;` target `$k` that is no symbol, a `value` re-bind another
    object sees (a send to a name the box can take that no named `value` binds, two such boxes), a format `set`
    from a non-constant source, `set` without one symbol. A run-time re-bind of `throw~` stays refused (the queue
    drives no `throw~`). Probes: the p198 rows of `tests/cases/vanobj.mk` (one copying
    ELSE pvoc~'s `%s-$1` send name in an abstraction); unit tests: `control/sendname_tests.rs`. The range is an
    interval from the empty name the cell starts with, so a switch would have a case for every bound name interned
    between; a nameless `s` or `v` whose name inlet the queue's probes show stored once, only during the load, with
    an id bounded to one name (a `symbol` box, `makefilename`, ELSE's `format` or `dollsym`, a send and receive at
    load) is no switch: it is folded, a `v` holding that name's cell from the load on and an `s` the constant-name
    send once its cell holds the name, nothing before (docs/DESIGN-else-canvas.md step E5b, `symvals.rs`
    `pd_load_name_folds`; unit tests: `control/valfold_tests.rs`, rows `pefo_*` of `tests/cases/valfold.mk`). A
    name set twice at load or by a run-time message keeps the switch and its refusals. The same rule binds ELSE's
    `receiver` with a box wired into it: a receiver so stored binds the name at that load point, first in its bus,
    and drops its creation names (docs/DESIGN-else-canvas.md step E5c, `control/elsereceiver.rs`; unit tests:
    `control/elsereceiver_tests.rs`); one set twice, while the patch runs, or never during the load is refused.
  - **Part 2b, control readers (built); the rest left.** A run-time `set $k` into the control `tabread`, `tabread4`
    and `tabwrite` (`symvals.rs` `pd_tab_names_q`, `pd_tab_set_rt`; `prims.rs` `pd_tab_set_names_rt`):
    the box's candidate tables are its own, its constant `set` names and the declared tables the analysed id range
    names; the `set` is a `QCond::BitsEq` chain on the id storing the table's index, an id of the range no
    declared table binds is Pd's `error: NAME: no such array` print on each float, an id range that is open is
    refused (`PD_TAB_NAME_OPEN_REFUSAL`). Probes: the eight p204 rows of `tests/cases/vanobj.mk`; unit tests: `control/tabname_tests.rs`. docs/DESIGN-control-runtime.md section 71.
    **Built too: the `array` subcommands' name inlet** (`symvals.rs` `pd_array_rt_init`, `pd_array_name_rt_q`;
    `prims.rs` `pd_array_names_rt`, `pd_array_specs_rt`): a name reaching an `array size` / `sum` / `get` / `max` /
    `min` / `set` / `quantile` / `random` box's name inlet at run time (a `symbol <id>` from `makefilename`, a
    `[symbol]` box or a relay, or a `[symbol $1(`) selects among the box's own table, its constant `symbol NAME`
    tables and the declared tables the analysed id range names, each checked as a candidate (`pd_array_specs`); an id
    of the range no declared table binds is Pd's `error: array: couldn't find named array 'NAME'` print on the
    operation (`QSim::pd_array_missing_q`), and an open or over-cap range is refused (`PD_ARRAY_NAME_OPEN_REFUSAL`).
    Probes: the ten p205 rows of `tests/cases/vanobj.mk`; unit tests: `control/arrname_tests.rs`.
    docs/DESIGN-control-runtime.md section 71.
    **Built too: the signal readers `tabread~`, `tabread4~`** (`symvals.rs` `pd_sig_tab_set_rt`;
    `eval/tabsig.rs` `pd_table_w`, the run-time candidate alts and the no-such-array sentinel). A run-time `set $k`
    into their inlet 0 re-targets them among the declared tables the analysed id range names, the switch storing the
    candidate's index in the reader's selector cell (0 its own table, `k + 1` candidate `k`, `names.len()` an id no
    declared table binds). The candidate list is narrowed to that id range once in the control layer
    (`QSim::pd_sig_tab_names`) and carried to codegen on `QueuePlan::tabsel_names`, so a
    declared table outside the range does not refuse the reader when another object writes it; codegen's alts read
    that one list. Unlike the control readers, the signal readers post `error: NAME: no such array` once at
    the `set` (Pd's `arrayvec_set` -> `arrayvec_testvec`, d_array.c) and then read 0, not on each sample. Probes:
    the eight p208 rows and the p210 rows (the narrowing) of `tests/cases/vanobj.mk`; unit tests: `control/tabsigname_tests.rs`. docs/DESIGN-control-runtime.md section 71.
    The constant `set`s that leave a signal reader with no array are built as Pd's `arrayvec_set` runs them: a `set`
    naming no table of the patch (`error: NAME: no such array` at the `set`), a `set` with no argument (no post) and a
    `set` with a float argument (`error: expected symbolic array name, got number instead`). Each puts the empty name
    (Pd's `&s_`) among the reader's candidates once, where the first such `set` is (prims.rs `pd_tab_names_impl`);
    the queue's `set` arms store its index and post (qsim.rs `send_sig_tabsel`), and codegen gives that candidate no
    points, so the reader reads 0 until a later `set` names a table (`[set zzz, set tsb(` posts, then reads `tsb`). A
    float `set` into a reader a `set $k` also re-targets stays refused (the float may be a run-time `$k`), as do a
    `set` of two or more names, the same `set`s into the control readers and `tabwrite~`, and hvcc mode. Probes: the
    nine rows of `tests/cases/tabset.mk` (on load and from the queue); unit tests: `control/tabsetsig_tests.rs`.
    **Built too: the signal writer `tabwrite~`** (`eval/tabsig.rs` `tabw_alts` / `tabw_sample_sel`). A run-time
    `set $k` re-targets it the same way: one `PdTab` slot per declared table of the narrowed candidate list
    (`QueuePlan::tabsel_names`, the queue's selector indices), and the sentinel `names.len()` records nothing after
    Pd's one `no such array` post at the `set`. A table outside the id range is not a candidate, so a
    control `tabwrite` on such a table does not refuse the writer; an in-range candidate another `tabwrite~` writes
    or `array size` resizes stays refused. Every `set` also stops the writer (Pd's `arrayvec_set` sets the phase to
    MAX_PHASE) until its next `bang` / `start`. Probes: the eight p209 rows and the p210 rows of
    `tests/cases/vanobj.mk`. `vanilla-inv` is unchanged:
    the table objects are already lowered (209 of 241).
  - **S5 part 2b, `text` client name inlet.** A `text get` / `size` / `tolist` / `search` / `set` / `insert` /
    `delete` whose name inlet (its rightmost) is fed holds its current text in a cell: a `symbol <id>` (bounded by the
    symbol-value analysis) or a constant `symbol NAME` stores it, a message into inlet 0 dispatches to the client's
    code over each candidate text (the box's own, each `text define` the id range names, each constant name), and an
    id naming no `text define` posts `error: text: couldn't find text buffer 'NAME'` and does nothing more
    (`QSim::pd_text_rt_q`). Any fed writer makes every text of the patch written (a name the analysis cannot narrow
    would otherwise decide a text's cells at run time). An open or over-cap range is refused
    (`PD_TEXT_NAME_OPEN_REFUSAL`). Probes: the ten p206 rows of `tests/cases/vanobj.mk`; unit tests:
    `control/textname_tests.rs`. docs/DESIGN-control-runtime.md section 72. **Left:** `text sequence`'s name inlet
    (its onset state belongs to one text), a non-`symbol` message into a name inlet, the `-s` struct-pointer client and
    the pointer outlet (`PD_TEXT_NAME_INLET_REFUSAL`, `PD_TEXT_POINTER_REFUSAL`). A `text insert` (or any `text`
    write) beside a counter-driven `makefilename` in one patch now compiles: the write's line shift (a
    dynamic-index `StoreAt`, then a plain `Store` / `Load` copy of the slots, the line count growing each tick) once
    drove Rule I's interval analysis into a widening oscillation that never settled, so it gave up and opened every
    `makefilename` input, refusing a bounded counter with "the interval analysis does not bound". A `StoreAt` span is
    wild in Rule I now (`range_wild_cells`, `crates/pdlang-control/src/control/range.rs`), so the analysis settles and
    the counter keeps its bound. Probes: the p207 rows of `tests/cases/vanobj.mk`; unit tests:
    `control/nametrap_tests.rs`. (p206f uses `text set`, `size` and `delete`; `insert` beside a `makefilename` is a
    p207 probe and a unit test.)
- **S6 open symbols.** The pool and the run-time interner, the run-time integer and `%s` formatter (makefilename
  over an unbounded integer, `%s` concatenation, `binbuf_realizedollsym`'s `$1-x` in message boxes); the pool option
  and its overflow rule (Q2). (9 ELSE boxes; cost: the pool's ctx.)
- **S7 run-time float formats.** `%g %f %e %a` over an open input, exact (a binary-to-decimal conversion in the
  module, no libc), checked against the glibc table. Only if it is wanted (Q6).
- **S8 `symbolatom` in the pd modes.** The gatom cell and its methods (section 2); its receive name with the host
  symbol input if Q5 says so.

The order follows recorded use (text 132 > makefilename 43 > symbolatom 0 in ELSE) after S1. S5 before S3 is the
alternative if one makefilename box weighs more than one text box (Q7).

## 6. Open questions

Answered 2026-11-17: Q1 (a) with the capacity in lines (step S3; docs/DESIGN-compat.md "Static capacities"), Q3 one
cap each, Q4 (a), Q5 (b), Q7 (a); every mode stays static (one fixed, host-allocated ctx). Q2 and Q6 stay open.

- **Q1 text capacity.** Pd's binbuf grows without bound; a module has a fixed ctx. Options: (a) a per-text capacity
  from a compile-time option (default e.g. 4096 atoms), a write past it is dropped and posted once; (b) a bound the
  compiler proves (writes per period, as the pending-message proofs do), refused when unproven; (c) one shared arena.
  Recommendation: (a), with the drop and its post documented in docs/DESIGN-compat.md as a known deviation and a probe
  that pins it, because (b) fails on every stack / store whose size depends on the user.
- **Q2 pool overflow.** Options: (a) a full pool makes further new strings the overflow id, printed as a fixed text,
  with one post; (b) refuse every patch with an open producer unless `--symbol-pool=N` is given; (c) evict (not Pd).
  Recommendation: (a) with an option for `P` and `L`, the default sized for the census's open uses (number-to-text
  conversions), documented as a deviation.
- **Q3 caps.** A finite symbol set or a text's shape set above a cap is treated as open / refused. Options: one cap
  (e.g. 4096 symbols, 64 shapes) or per-target caps (smaller on Cortex-M). Recommendation: one cap now, measured on the
  steps' probes; revisit with an OWL measurement.
- **Q4 run-time-length lists.** `text tolist` over written texts, `text fromlist` of run-time symbols, `list` objects with run-time lengths,
  `text get` of a whole line without a shape set all need messages whose length is known only at run time. Options:
  (a) keep them refused (shape sets cover the census's stacks and stores); (b) a later design for vector messages in
  the queue. Recommendation: (a) now, (b) as a backlog item when a measured patch needs it.
- **Q5 host symbols.** `pdlang_send` carries floats so far (its symbol atoms are host ABI 2's H3, docs/DESIGN-host-abi.md
  section 9). A `symbolatom`'s receive name (and any `[r]` a host
  should send a symbol to) needs a host symbol input. Options: (a) add `pdlang_send_symbol(ctx, hash, delay, const char
  *)` interning into the pool; (b) keep host input float-only and refuse a symbolatom with a receive name. Recommendation:
  (b) until a host needs it (no census use).
- **Q6 run-time float formats.** Options: (a) build S7 (exact binary-to-decimal in the module: code size on Cortex-M);
  (b) keep `%g`-family over open inputs refused. Recommendation: (b): 4 of the census's 9 open boxes use `%g`
  (any2symbol, unite; number-to-text conversions), the other 5 are integer conversions S6 covers; revisit when a
  vanilla patch needs a run-time `%g`.
- **Q7 priority.** These objects unblock no ELSE abstraction alone (all but `any2symbol` need ELSE compiled objects).
  Options: (a) keep the recorded-use order (text, then makefilename); (b) build S1 + S5 first (smaller, makes the
  symbol machinery testable on one object); (c) defer the whole design behind items that unblock whole patches.
  Recommendation: (a) with S1 first, as written, since docs/VANILLA-SCOPE.md's rule counts an in-scope object done only
  where patches using it compile, and the text forms are the larger share.
