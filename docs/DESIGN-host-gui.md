# `-fhost-gui`: every GUI and message box exposed to the host by box index

The design of an editor build mode: under `-fhost-gui` a compiled patch lists its GUI boxes and message boxes in a
table addressed by box index, takes a user action on any of them from the host (`pdlang_gui_input`,
`pdlang_box_click`) and reports each box's displayed value to the host when it changes (the `pdlang_host_gui`
import). An editor's interactive preview (pd-editor's wasm preview) then needs no hidden `[r ...]` / `[s ... @hv_param]`
boxes written into the patch. It builds on host ABI 2 (docs/DESIGN-host-abi.md: the atom type, the host node, index
addressing, the kind mask, the pending cap, `pdlang_send`'s timing). Section 6 is the build plan; its steps G0 (the
flag and the box table), G1 (the oracle and the suite's GUI events), G2 (the displayed value), G3a (the user action
of the float boxes and the `msg` click), G3b (the `bng`, the old dials, a GUI with its init flag), G3c (the
`symbolatom`, the `listbox`, ELSE's `knob`) and G4 (the `host-gui-box` warning, the documents and the whole check) are
built. The host's contract is docs/STATE-ABI.md "Host GUI table" and "Host GUI input and display"; a walk-through,
docs/USER-GUIDE.md "An editor host"; what the build does less than Pd, docs/DESIGN-compat.md "Host GUI boxes".

Every Pd behaviour below is cited as `src/<file>.c:<line>` of Pd 0.56-5 at f009fd8d (`sh tests/tools/pd_src.sh`). The
oracle mechanism of section 5 was probed in libpd in the CI image (the driver `probe_gui.c`, compiled against a copy of
Pd's `g_all_guis.h`, and its patch `phg_probe.pd`). Size numbers are estimates from docs/OWL-PROFILING.md section 26
(ABI 2's static measurements), not measurements of this mode: the steps of section 6 measure their own.

## 1. The flag and its modes; what runs only under it

- **`-fhost-gui`**, a driver flag of the `-f` family (`-ffast-math`, `-fmath=host`), off by default, one value for the
  build, carried onto the control-plan thread with the other host settings (`control/host.rs` `HostOpts`,
  `with_host_opts`), taken by the public driver, the render commands and `dev queue-diag`.
- **libpd and pdlang mode**: supported, same semantics; the difference is only the existing one of timing
  (sample-accurate delivery in pdlang mode, Pd's tick in libpd mode, as `pdlang_send`).
- **hvcc mode**: refused before anything is read, in the form of the existing mode refusals (`driver/opts.rs`,
  `-fprecision=double`): `error: '-fhost-gui' is not supported with '-fcompat=hvcc': hvcc mode builds its GUIs from
  libs/pd abstractions and has no click model`. hvcc builds a GUI as its library body (`desugar_gui_hvcc`; pd2hv's
  `floatatom.pd` is `inlet -> f $1 -> outlet`) and has no user action or displayed value to report.

**Byte-identical without the flag, by construction.** Every new path is entered only when `HostOpts::host_gui` is set:
1. the listed-box set (section 2), computed from the patch's records with abstraction instances inlined
   (`pdtree::Place::pd_boxes`, the indices of `pdtree::boxindex`; `lower/abi/hostgui.rs`), not from the lowered nodes
   (`LoadInfo::places` holds `#X obj` nodes only), and not computed without the flag;
2. in `desugar_gui` (`control/desugar.rs`), the keep-set passed to `neverfire::never_fires` and `drop_inert_boxes`
   (section 4: a listed box is never dropped), empty without the flag, so both passes run as today;
3. in the queue build (`control/build_queue.rs`), the GUI input targets and the display cells (section 4), added only
   for listed boxes;
4. in the lowering (`lower/abi.rs`, `lower/queue_init.rs`), the box table, `pdlang_gui_input`, `pdlang_box_click`,
   `pdlang_box_count`, `pdlang_box_info`, the report at the end of `pdlang_process` and the `pdlang_host_gui`
   declaration, emitted only under the flag (G0: `pdlang_box_count` / `pdlang_box_info` in every `-fhost-gui`
   object, with 0 entries for a patch without listed boxes);
5. in `driver/header.rs`, the declarations in `include/pdlang.h` (a declaration changes no object).

The new entry points are defined only in a `-fhost-gui` object. docs/STATE-ABI.md "Entry points" otherwise defines
every entry point in every object (a stub where unused); stubs of the five new ones in every object would move every
object, so they are the exception (open question Q2). A step that adds one of the paths above shows the default
unchanged by `cmp` of objects (as docs/DESIGN-host-abi.md section 9 H4 part (d) did, 225 objects) and an irdiff of 0.

## 2. The box table

**Which records are listed.** A box is listed when its record takes an index by `pdtree::boxindex::x_record`
(docs/DESIGN-parser.md 2.22) and it is one of:

| `cls` | records (Pd's class names and creators) | flags |
|---|---|---|
| `bng` | `#X obj ... bng` (`src/g_bang.c:423`) | IN, OUT |
| `tgl` | `tgl`, `toggle` (`src/g_toggle.c:379-381`) | IN, OUT |
| `hsl`, `vsl` | `hsl`, `hslider`; `vsl`, `vslider` (`src/g_slider.c:767-771`) | IN, OUT |
| `nbx` | `nbx`, `my_numbox` (`src/g_numbox.c:759-761`) | IN, OUT |
| `hradio`, `vradio` | `hradio`, `vradio`, and `rdb` / `radiobut` / `radiobutton` (`src/g_radio.c:684-690`) | IN, OUT |
| `hdl`, `vdl` | `hdl`, `vdl`, the old dials (`src/g_radio.c:742-743`: `dial_new`, a radio with `x_compat` set) | IN, OUT |
| `knob` | ELSE's `knob`, `else/knob` (ELSE `Source/Control/knob.c:2755`; not a vanilla class: [VANILLA-SCOPE.md](VANILLA-SCOPE.md) "Classes outside vanilla Pd that the pd modes lower") | IN, OUT |
| `floatatom` | `#X floatatom` | IN, OUT |
| `symbolatom` | `#X symbolatom` | IN, OUT |
| `listbox` | `#X listbox` | IN, OUT |
| `msg` | `#X msg` | IN |
| `vu` | `vu` (`src/g_vumeter.c:576`) | OUT |

`cls` is the canonical name (the aliases are pdlang's `pd_class_aliases` renames, `control/desugar.rs`), so a host
needs one name per class. The old dials keep their own names, `hdl` / `vdl`, not `hradio` / `vradio`: Pd makes them
as radios (their Pd class is `hradio`) but with `x_compat` set they output `<index> <0|1>` pairs
(`src/g_radio.c:371-399`), not a radio's float, so a host treats them apart. Not listed (the answer to Q3):
`cnv` (no value), boxes inside a `clone` instance, graphs and arrays (a table read is a later request), comments,
every other object. IN is bit 0 (`PDLANG_BOX_IN 1`), OUT bit 1 (`PDLANG_BOX_OUT 2`).

**Ids.** A box's id is its index path from the root canvas (DESIGN-parser.md 2.22 "A box's id path"): `12` for root
box 12, `7/3` for box 3 of the canvas whose box is root box 7 (a `[pd ...]`, a graph, or an abstraction instance's
`#X obj`). Each abstraction instance numbers its own boxes, so two instances give one box the ids `7/3` and `9/3`.
A widget inside a graph-on-parent sub-patch is an ordinary box of that sub-patch: Pd keeps it in the sub-patch's
`gl_list` (the probe finds the tgl at `18/0` and clicks it: `print: S: 1`). The table is dense from 0, depth first in
file order: a canvas's listed boxes in index order, each sub-canvas's boxes at the place of its box. A host that has
the file computes the same ids from its `#X` records with 2.22's rule; a Pd-saved file's own `#X connect` lines are
the oracle for that count.

**API.**

```c
#define PDLANG_BOX_IN  1u
#define PDLANG_BOX_OUT 2u
typedef struct { const char *id; const char *cls; uint32_t flags; } pdlang_box_info_t;
int32_t pdlang_box_count(void);
int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info);   /* 1, or 0 for an index out of range */
```

No ctx argument (the table is the build's, as `pdlang_param_info`'s). The table is rodata: one entry per box (12 bytes
on wasm32 and thumbv7em, 24 on x86-64: two pointers and the flags, padded), the id strings (NUL-terminated, a few bytes
each: `"7/3"` is 4) and the class names (15 strings, shared). A patch of 100 listed boxes holds about 1.2 KB of entries
and 0.5 KB of strings on wasm32. The table sits beside `pdlang_param_info`'s, not in it: no hash, no new entry types,
and `pdlang_param_info` (with its `@hv_param` / `--host-receive` entries) is unchanged under the flag.

## 3. Per class: the user action and the displayed value

The **user action** is what Pd's mouse or keyboard path does: set the value and output it through the outlet and
the box's send name, whatever the box's `x_put_in2out` says. A float into the box's inlet differs: an IEM GUI's float
method outputs only when `x_put_in2out` is set (`src/g_toggle.c:253-262`, `src/g_slider.c:548-553`,
`src/g_numbox.c:514-519`, `src/g_radio.c:446-497`), and `iemgui_verify_snd_ne_rcv` (`src/g_all_guis.c:201-209`) clears
it exactly when the box's send and receive names are equal; for any other box (the default, unnamed included) the
float method also outputs. The **displayed value** is the value the box outputs on a bang (what the outlet carries),
whoever changed it: a user action, a message into the inlet, a `set`, a message to its receive name.

| class | user action (`pdlang_gui_input` atoms) | Pd's path | value reported | changed by |
|---|---|---|---|---|
| `bng` | none (a click) | `bng_click` -> `bng_set`, `bng_bout2` (`src/g_bang.c:264-268`, 183-195, 209-219): a bang out, and to the send name; no lock check | none: one call per process call in which it banged | `bng_bang2` from any message (`src/g_bang.c:230-237`, 277-290), skipped while `x_locked` (the 2 ms lock of a box with send == receive, 199-203) |
| `tgl` | none: a click, `toggle_click` -> `toggle_bang` flips between 0 and `x_nonzero` (`src/g_toggle.c:233-234`, 197-204); a float `v`: set to `v` and output it, `toggle_fout` (264-270) | as left | `x_on` | `toggle_set` (243-251: `set`, also `toggle_float`), `toggle_bang` |
| `hsl` `vsl` | a float, clipped to the slider's range (min..max, either order: the knob cannot leave it), then set and output | the mouse: `slider_click` / `slider_motion` (466-494, 421-464) compute `x_val` from the pixel and `x_fval` from it, quantized to the pixel (`slider_getfval`, 345-360), then `slider_bang` (362-372) | `x_fval` (not clipped by `slider_set`, 522: probe `float 200` into 0..127 outputs and holds 200) | `slider_set` (513-546: `set`, `slider_float`), the mouse |
| `nbx` | a float, not clipped: the typed value, `my_numbox_key` on Enter (649-660: `x_val = atof`, no clip at compat >= 53), then `my_numbox_bang` (385-390) | as left | `x_val` | `my_numbox_set` (489-501), `my_numbox_list` (663-673), drag (`my_numbox_motion`, 435-451, clipped) |
| `hradio` `vradio` | a float, truncated to an integer and clipped to 0..number-1 (a click selects a cell), then set and output: `radio_click` -> `radio_fout` (499-515, 401-444) | as left | `x_fval`, the value `radio_bang` outputs (371-399; `radio_float` 2.7 holds and outputs 2.7, draws cell 2) | `radio_set` (347-369), `radio_float` |
| `hdl` `vdl` | a float, truncated to an integer and clipped to 0..number-1 (a click selects a cell), then set and output as `radio_fout`'s old-dial branch (`src/g_radio.c:409-432`): `<old> 0` when the cell changes and the dial's change flag is set (the record's second field; 0 is `single_change`), then `<new> 1` | as left | `x_on`, the selected cell (the index of the `<new> 1` pair; the dial never outputs its `x_fval`) | `radio_set` (347-369), `radio_float` (446-497) |
| `knob` (ELSE) | a float, clipped to the knob's range (`knob_clipfloat`, either order; none in its infinite mode, `x_circular` 2), then set and output: `knob_float` is `knob_set` then `knob_bang` (ELSE `Source/Control/knob.c:437-443`, 1093-1098, 1028-1041, 1051-1091) | the drag (`knob_motion`, 1861) | `x_fval` | `knob_set` (`set`), `knob_float`: a float into the inlet always outputs (no `x_put_in2out`; `knob_bang` only refuses to send to its own receive name, 1080-1081) |
| `floatatom` | a float, not clipped: the typed value (`gatom_key` Enter, `src/g_text.c:845-866`), then `gatom_bang` | the drag (`gatom_motion`, 887-935) clips to the drag range (`gatom_clipfloat`, 775-787) | its atom | `gatom_set` (665-713: `set`, the float method `gatom_float` 767-773) |
| `symbolatom` | a symbol (`s:` atom), as typed: `gatom_symbol` (789-795) | `gatom_key` Enter | its atom | `gatom_set` |
| `listbox` | a list of floats and symbols (1..N atoms): `gatom_list` (799-805) | `gatom_key` Enter (`text_setto`) | its atoms | `gatom_set` (a list compare, 688-706) |
| `msg` | `pdlang_box_click`: `message_click` (`src/g_text.c:487-505`) ends with `message_float(x, 0)` (412-417) | the box's contents run with one float argument 0: `$1` is 0; `$2` and up post `error: $2: argument number out of range` and send 0 (probe: `M: foo 0 0` after the error) | none | - |
| `vu` | none (OUT only) | - | rms `x_fr`, peak `x_fp`, in dB rounded to hundredths (`vu_float` 452-474, `vu_ft1` 476-498; both start at -101, `src/g_vumeter.c:563-564`) | a float into inlet 0 (rms) or 1 (peak) |

Notes:
- **A click and a float into a tgl.** `pdlang_gui_input(tgl, n = 0)` is Pd's click (flip); a float is `toggle_fout`'s
  set-and-output, which the mouse cannot do but an editor that restores a state needs (Q4). A float is refused for
  `bng` (its click takes no value); a symbol or list only for the atom boxes that take one.
- **Clipping.** Pointer widgets (sliders, radios) clip a host value to what the pointer can reach; typed boxes (`nbx`,
  `floatatom`) do not, as their Enter paths do not. The clip is done in `pdlang_gui_input` from the box's rodata range
  (section 4), so the box's body is the plain set-and-output.
- **`x_put_in2out` cleared (send == receive).** The user action still outputs (`bng_bout2`, `toggle_bang`,
  `slider_bang`, `my_numbox_bang`, `radio_fout` ignore the flag), and the send reaches the box itself through its
  receive, where the float method only sets (no output, no loop). The probe's tgl `21` (`same` / `same`) prints `Q: 0`
  once.
- **Steady-on-click.** A slider's steady flag (`x_steady`, the record's last argument) keeps the knob where it is on a
  click (`src/g_slider.c:481`): it changes the drag, not the value a host sets, so `pdlang_gui_input` ignores it.
- **The lock.** A bng with send == receive locks itself for 2 ms after an output (`bng_bout1` / `bng_bout2`, a
  `clock_delay` of 2), and a message arriving in that time is ignored (`bng_bang2`); the click path ignores the lock.
  pdlang models the lock where it lowers a `bng` with equal names; the user action does not consult it.
- **`vu`'s rounding.** `vu_float` / `vu_ft1` round with `(int)(100 * x + 10000.5)`, a truncation toward zero, so a
  value below -100 dB rounds up by up to 0.01: `-150` is reported (and output) as `-149.99` (golden `phg_vu`).
- **The atom boxes' first value**, reported by the first call: a floatatom's `0`, a symbolatom's empty symbol (one
  symbol atom, the line `gui <id>: ` with the empty symbol after the space), a listbox's no atoms (`gui <id>:`).
- **The old dials' value** is the cell, not the pair: `gui 0: 3` after `D: 0 0` / `D: 3 1` (golden `phg_hdl`).

## 4. The run-time model

**A GUI input is a host node.** `pdlang_gui_input(ctx, index, delay_ms, atoms, n)` and `pdlang_box_click(ctx, index,
delay_ms)` queue a node exactly as `pdlang_send` does (DESIGN-host-abi.md sections 3-5): the same node header and
payload words (atoms in words 0..N-1, the header in word N), the same `pdlang_q_push`, the same pending cap
(`--max-host-pending`, shared with `pdlang_send`), the same timing (delivered `delay_ms` after the start of the next
`pdlang_process` call's first sample, sample-accurate in pdlang mode, at the tick in libpd mode). The node's target is
the box's **input target**, one per IN box, compiled like a host receiver's target: its arms are the kinds the class
takes (section 3: a bang arm for a click, a float arm, a `symbol` arm, list arms up to N), each the box's
set-and-output: the store into the box's value cell, then the box's outlet and send-name continuation, as the queue
already compiles a float into the lowered box (pd mode: `float 0` for sliders / `nbx` / radios, `f` for `floatatom`,
the `tgl` node, the `bng` expansion; `control/desugar.rs` `desugar_gui_rewrites`; a listed slider's `float` starts at
`x_min`, a radio's with its init flag clear at its saved value, argument 14 unclipped, Pd's `x_fval` whatever cell it
draws, a slider's, `nbx`'s or radio's with its init flag set at the value its load sends: `hostgui.rs`
`gui_start_value`, `start_listed_sliders`). A `msg` box's input target is a
float 0 into the box. A patch with a listed IN box therefore builds on the run-time queue, as a patch with a host
receiver does (`has_host_param`).

**Index addressing.** One rodata word per listed box, `target | mask << 16` as `pdlang_send`'s index table
(`lower/queue_init.rs` `host_index_table`; -1 for an OUT-only box), plus a range pair (two f32) for the clipped classes
and the radios' cell count. `pdlang_gui_input` answers 0 for an index out of range, a box without IN, a kind its mask
lacks, `n > N` (`--max-host-atoms`), a symbol the plan does not know (until the run-time symbol pool, DESIGN-symbols.md
section 5 step S6, as `pdlang_send`), and a full pending pool; otherwise it clips (section 3), queues and answers 1.
`pdlang_box_click` answers 0 for any box that is not a `msg`.

**The displayed-value store.** Each listed OUT box has a display entry in rodata (its value cell's ctx offset, its
`shown` slot, its `ts` slot, its kind) and, in the ctx:
- its **value cell**: the box's own state, already a cell where the box is connected (the lowered `float` / `f` /
  `tgl` / `vu` cells); under the flag it is kept for every listed box (never folded, never dropped). A `bng` gets a
  u32 bang counter; a `listbox` its atoms and a count word; a `symbolatom` a symbol id;
- **`shown`**: the value last reported, one word per value word (a `vu` two, a `listbox` N + 1);
- **`ts`**: a u32, the ts of the last store that changed the value cell's bits (a `bng`: of its last bang).
Each statement that stores into a listed box's value cell (`QStmt` stores the queue already emits for the box) is
followed, under the flag, by a compare of the old and new bits and a store of the dispatch's ts into `ts` when they
differ (a `bng`'s bang increments its counter and stores ts). The ts is the one `pdlang_host_send` and
`pdlang_host_print` get from the same dispatch (in libpd mode Pd's logical time, docs/STATE-ABI.md "Control output").

**One call per box per `pdlang_process`, with the latest value.** At the end of `pdlang_process` (after every block
of the call, its audio and all its dispatch), one report function walks the display entries in box-index order and,
for each box whose value cell differs bitwise from `shown` (a list atom by atom, with its count), copies it to
`shown` and calls `pdlang_host_gui(ctx, index, ts, atoms, n)` (`n` 1 for a float box, 2 for a `vu` (rms, peak), 0 for
a `bng` whose counter moved, the atoms for a list). So several inputs in one call give one call with the last value;
several bangs give one call; a value changed and changed back within the call gives none. A `pdlang_gui_input` that
changes the value is echoed; one that sets the value it already has is not. The atoms are valid during the call only
(as `pdlang_host_send`'s). The first `pdlang_process` reports every listed value box once with ts 0 for an unchanged
one (one ctx word marks the first call), so the host learns the values `pdlang_init`'s loadbang left (a `tgl` with its
init flag, a `loadbang -> 5 -> hsl`); a `bng` is reported then only if it banged.

**Order.** Every `pdlang_host_print`, `pdlang_host_print_str` and `pdlang_host_send` call of a process call is made
during its dispatch, in time order, and every `pdlang_host_gui` call after them, at the end of the call, in box-index
order. A host's trace (section 5) therefore prints a block's console lines, then its display lines. Calls made from
`pdlang_init` (the loadbang's prints) come before any `pdlang_host_gui` call.

**`-Wdropped-box` and `-Wnever-fires` under the flag.** A listed box is never dropped: `drop_inert_boxes` and
`neverfire::never_fires` (`control/desugar.rs`, `control/desugar/neverfire.rs`) take the listed set and leave its
boxes and every chain fed from them (a listed IN box is a live source: the host feeds it). So an unconnected `tgl`
keeps its index and its cell, and its input sets and echoes it; a display chain (`r x -> nbx`) is kept and reports.
In the pd modes listed value GUIs on one receive name are lowered as without the flag (section 7, "Several value GUIs
on one receive name"), each with its own value cell, input target and display entry: a message to the name reaches
them newest-created first and each is reported, a user action on one sets and outputs only that box, on its own send
name (`phg_shr*` rows). A listed box pdlang cannot lower in the mode (a docs/STATUS.md "subset" form, e.g. a `listbox` or `symbolatom` feature the
queue refuses) is lowered, refused or dropped as without the flag. When the build succeeds, each listed box left with
no input target although listed IN, or no display entry although listed OUT, gets the `host-gui-box` warning naming
its table index, its id and what the host cannot do (`lower/abi/hostgui.rs` `dead_box_warnings`, from the plan's
`QueuePlan::gui_in` and `QueuePlan::gui`; docs/CLI.md "Warnings"), so a host is told before it addresses a box that
does nothing; `-Werror=host-gui-box` makes it an error for a strict host (the answer to Q6: a warning, not
a compile error). A build that is refused shows its refusal only (`compile.rs` keeps the warning only for a lowering
that succeeds). Unlisted boxes are dropped as today. Without the flag nothing changes.

**Cost per listed box** (estimates; G2 and G3 measure them):
- **ctx**: 8 B for a float box (`shown` 4 + `ts` 4), plus 4 B for a value cell that is folded today (an unconnected or
  constant box); `vu` 12 B; `bng` 12 B (counter, shown, ts); `listbox` 8 (N + 1) + 4 B (72 B at N = 4). Plus one word
  per plan. The host nodes are the existing pool: no new node, the node width unchanged (it is already `1 + N` words
  in a host plan, DESIGN-host-abi.md section 3).
- **rodata**: the table entry and id (section 2, about 16-20 B on wasm32), the index word (4 B), a display entry
  (about 8 B), a range (8 B) for sliders and radios.
- **`.text`**, from OWL-PROFILING.md section 26: an IN box's input target is a host receiver's target with one arm per
  kind, whose bodies measured a median 1367 B of pdlang-mode M4 `.text` for a patch's 6 receivers at 5 per-count
  targets each, about a quarter less as one target per receiver: about 150-250 B per IN box, plus its continuation
  where no in-patch path shares it (the queue's outlined procedures, `QMemo`, share a continuation reached from two
  sites). The per-box report costs no code (a table walk): the report function is one loop, about 150-250 B. Each store
  into a listed cell gains a compare and a ts store, about 8-12 B of Thumb-2 or wasm each. The entry points:
  `pdlang_gui_input` about 130-200 B (`pdlang_send`'s kind-mask form is 116-126 B, plus the clip), and with symbols
  the lookup `pdlang_send` already has (shared, about 600 B, section 26 "H3a"); `pdlang_box_click` a few bytes over
  `pdlang_q_push`; `pdlang_box_count` / `pdlang_box_info` about 40 B.
  So a 100-box editor build adds about 2 KB of ctx and 20-30 KB of `.text`: the editor's wasm preview, not a device
  build, pays it.

## 5. The oracle: libpd by box index

The suite's libpd oracle (`tests/oracle/libpd_render.c`) sends host events by receiver name only. Under the flag it
needs to act on box index `i` and read every listed box's value after each host block. Both work in libpd with no GUI
process, by the object pointers (probe log `probe.log`; the struct layout of the copied `g_all_guis.h` is libpd.a's:
each value read back equals what the box printed, e.g. `T: 5` / `x_on 5`, `H: 63.5` / `x_fval 63.5`, `N: 7.25`, `R: 2.7` /
`x_fval 2.7, x_on 2`, and the slider's range and `x_k` read as the record set them).

**Finding a box.** `libpd_openfile` returns the root canvas; box `k` of a canvas is the `k`-th `t_gobj` of its
`gl_list` (`canvas_connect` numbers by the same walk, `src/g_editor.c:4558`), and a sub-patch's, graph's or
abstraction instance's box is its `t_canvas` (class `canvas`), so `7/3` walks into box 7's `gl_list`. The class is
`pd_class(&y->g_pd)->c_name` (`m_imp.h`); an atom box's class is `gatom` for all three kinds (its flavor from its
binbuf). The probe resolves `0` ... `21`, `18/0` (the GOP sub-patch's tgl) and `10` (`message`).

**The user action.**
- `bng`, `tgl` click, `hradio` / `vradio` click: the class's `click` method through `pd_typedmess(obj, gensym("click"),
  5, {x, y, 0, 0, 0})` (registered at `src/g_bang.c:432`, `src/g_toggle.c:384`, `src/g_radio.c:694`). A radio click
  needs the cell's canvas x: `text_xpix(obj, glist) + i * x_w + x_w / 2` (probe: cell 3 -> `R: 3`).
- **Not** the slider's or the number box's `click`: `slider_click` and `my_numbox_click` end with `glist_grab`, which
  writes the canvas's `gl_editor` (`src/g_graph.c:195-207`), NULL in a libpd patch with no window, so the call
  segfaults (probe, first run). With an editor made (`canvas_create_editor`) the slider click works but quantizes to the
  pixel: x + 64 and x + 64.4 both give 64 on a 128-pixel 0..127 slider (`x_val` 6400 and 6439), so it cannot set a
  host's exact value.
- **Set and output** (`tgl` float, sliders, `nbx`, radios): the class's `set` method (no output), then its output: the
  bang method for sliders, `nbx` and radios (`slider_bang`, `my_numbox_bang`, `radio_bang`: outlet, then the send
  name, whatever `x_put_in2out` says); for a `tgl`, whose bang flips it, `toggle_fout`'s tail written out
  (`outlet_float(ob_outlet, x_on)`, then `pd_float(x_snd->s_thing, x_on)` when `x_snd_able`). The oracle applies the
  clip of section 3 first, from the struct (`x_min` / `x_max`, `x_number`). Forcing `x_put_in2out` on around a float
  call instead recurses without end on a box whose send name is its receive name (the send reaches the box with the
  flag still forced; the probe's first version looped, its head in `probe_loop_head.log`).
- Atom boxes: `pd_float` / `pd_symbol` / `pd_list` on the object (`gatom_float`, `gatom_symbol`, `gatom_list`: set,
  then output; probe `F: 3.5`, `Y: symbol hello`, `L: 1 2 x`). A `gatom` registers no `click` method
  (`src/g_text.c:1875-1881`).
- `msg`: its `click` method (`src/g_text.c:1848`; `message_click` draws only when the canvas is visible), probe `M:
  foo 0 0` after `error: $2: argument number out of range`, `M1: bar 0`.

**The displayed value.** After each host block, per listed box: `tgl` `x_on`, sliders `x_fval`, `nbx` `x_val`, radios
`x_fval`, old dials `x_on`, `vu` `x_fr` and `x_fp` (probe: rms -12.345 -> -12.35, peak -3.333 -> -3.33), atom boxes their binbuf's atoms
(`binbuf_getvec(((t_text *)y)->te_binbuf)`; `t_gatom` is private to `g_text.c`). A `bng` has no value: the oracle
wraps its `x_gui.x_draw` once after the load and counts the calls `bng_set` makes with `x_flashed` set (probe: two
clicks in one tick count 2). The oracle compares each box's value after every tick with the tick before and keeps the
tick of the last change; after each host block it prints a line for each box whose value differs from the last line
it printed for it, in index order, after the block's console lines; the first block prints every value box. That is
section 4's rule at the oracle's resolution: a change's time is its tick's, so the rows send no delayed event (the
oracle already refuses one: Pd sends at the tick) and run no sub-tick timer into a listed box.

**Struct access.** The image's libpd headers (`/opt/libpd/include/libpd/`) have no `g_all_guis.h`: the oracle compiles
against a copy of Pd's (`src/g_all_guis.h` at f009fd8d, the source libpd.a was built from), placed beside it as
`tests/oracle/g_all_guis.h`, with `g_canvas.h` and `m_imp.h` from the image. A libpd bump re-checks it with the probe.

**The suite's GUI events: `<patch>.gui`** (built, G1). The user actions live in a file of their own beside a
hostgui patch, not in `tests/events.h`'s `.events` form: every libpd golden's cache key hashes `tests/events.h`,
`tests/input.h` and `tests/oracle/libpd_render.c` (`tests/rules.mk`), so a change there would render the whole suite
again. `tests/gui_events.h` reads the file, one event per line:
- `<frame>[+<delay ms>] gui <id> [<atom>...]`: `pdlang_gui_input` on the box of that id, 0..TEST_EVENT_MAX typed atoms
  (`f:`, `s:`), none for a click;
- `<frame>[+<delay ms>] click <id>`: `pdlang_box_click`;
- `!<id>` (or `!#<index>`, a table index) for an event the host expects refused: the host fails the render unless
  the module answers 0, and the oracle does nothing for it.
Each is performed before the 64-frame block that starts at its frame, after that block's `.events` events. A patch's
rows take the row argument `HOST_GUI.<patch> := 1` (`tests/tools/cases.py`; `make validate` refuses it on a patch
with a `-hvcc` row, and checks each `.gui` line's form): `tests/tools/render.sh` builds it with `-fhost-gui` and links
`host-gui.o`, `tests/host.c` compiled with `-DHOST_GUI` (a build without the argument links `host.o`, which names no
GUI entry point). That host maps each id to its index through `pdlang_box_info` once after `pdlang_init` (an id the
table lacks fails the render, exit 3), performs the events, and defines `pdlang_host_gui` to print `"<ms>\tgui <id>:
<atoms>"` (`bang` for a bng; floats `%g`, symbols as written, the form of its `send` lines). The rows are judged
against `golden/libpd-gui/<patch>.out`, rendered by the GUI oracle `tests/oracle/libpd_gui.c` (its own binary,
`libpd_render_gui`; it includes `libpd_render.c` unchanged), which performs the same events as above on the Pd
objects and prints the same lines; only that golden rule lists the oracle's files, so no other golden re-keys. The
oracle reads an atom box's kind from `t_gatom`'s `a_flavor` (the field after its `t_text`, `src/g_text.c:581-585`),
tells an old dial from a radio by `x_compat`, acts on a radio by its `click` method at the selected cell's pixel (the
host's float truncated and clipped first) and on an old dial by `set` then bang. A bng that banged during the load
(a loadbang into it) still shows its flash after `libpd_openfile` (`x_flashed`), counted as one bang of the first
tick. `knob` has no oracle in this step (its rows need ELSE loaded into libpd).

## 6. Build plan

Rows go in `tests/cases/hostgui.mk` with probes in
`tests/patches/hostgui/` (`phg_*`), each exact and trace against libpd in libpd and pdlang mode, rows `#off` until the
step that makes them pass. Order: G0 -> G1 -> G2 -> G3 -> G4.

**G0: the flag and the box table** (built: `-fhost-gui` in `driver/opts.rs` and the render / `dev queue-diag`
parsers, `HostOpts::host_gui`; the table and its entry points in `lower/abi/hostgui.rs`, the box walk in
`pdtree/places.rs` `Place::pd_boxes`, tests in `lower/abi/hostgui_tests.rs`; docs/STATE-ABI.md "Host GUI table").
The plan as written before the build:
- Facts: box indices are `pdtree::boxindex::x_record`'s (DESIGN-parser.md 2.22), the places of a node are
  `LoadInfo::places` (file, ordinal, canvas chain, instance chain; `crates/pdlang-front/src/pdtree/places.rs`); the
  driver's mode refusals are in `crates/pdlang-driver/src/driver/opts.rs` (`-fprecision=double`'s text, lines 711 /
  1504 / 1532 at this document's commit); the header is generated by `driver/header.rs` into `include/pdlang.h`;
  `pdlang_param_info`'s rodata table is emitted in `lower/abi.rs`. Section 2 lists the classes, ids, flags and API.
- Work: `-fhost-gui` parsed (driver, render commands, `dev queue-diag`; `HostOpts::host_gui`), refused in hvcc mode
  with section 1's text; the listed-box table built from the places (ids by the id path, `cls` canonical, flags);
  `pdlang_box_count` / `pdlang_box_info` emitted only under the flag, declared in `include/pdlang.h` with
  `pdlang_box_info_t` and the two flag defines. No run-time behaviour yet (no input, no report, no drop change).
- Files: `crates/pdlang-driver/src/driver/opts.rs`, `crates/pdlang-driver/src/driver/header.rs`,
  `include/pdlang.h`, `crates/pdlang-control/src/control/host.rs` (`HostOpts`), a new
  `crates/pdlang-control/src/control/hostgui.rs` (the listed set and table; its tests in `control/hostgui/`),
  `crates/pdlang-codegen/src/lower/abi.rs` (the two entry points and the table), `docs/CLI.md` (the flag's row),
  `docs/STATE-ABI.md` (a "Host GUI table" section), the driver's tests for the flag.
- Checks: (1) a unit test on a probe with a root GUI, a comment between two boxes, a `[pd sub]` holding a GUI, a
  graph-on-parent sub-patch holding one, and two instances of one abstraction holding a `tgl` and a `msg`: the table's
  ids, classes and flags equal the hand-counted list (and Pd's `#X connect` indices of the probe); (2) hvcc mode
  refuses the flag with the text (a driver test); (3) without the flag the 54 gated OWL patches' thumbv7em objects and
  the `tests/patches/hostabi/` patches' native objects are byte-identical in every mode (`cmp`, as H4 part (d)), and
  an irdiff of the default rows in libpd mode differs in 0 rows; (4) `ci/gate.sh quick` passes.

**G1: the oracle and the suite's host events** (built: section 5's `<patch>.gui` files and `tests/gui_events.h`,
the GUI oracle `tests/oracle/libpd_gui.c` with `tests/oracle/g_all_guis.h` (Pd's copy, a `tests/PROVENANCE` line),
`tests/host.c`'s `-DHOST_GUI` part, the `HOST_GUI` row argument and the `golden/libpd-gui/` rule in `tests/rules.mk`,
`tools/render.sh`, `tools/cases.py`, `tools/validate.py`, `tools/relocate.py`; `hdl` / `vdl` / `knob` listed,
`lower/abi/hostgui.rs`). The probes are `tests/patches/hostgui/phg_*` (19 patches and the abstraction `phg_inst`),
their rows `tests/cases/hostgui.mk`, each `-libpd` / `-pdlang` with `exact` and `trace`, all `#off`; the file's head
says what each golden's trace holds. The goldens were rendered twice (identical) and read against section 3, which
they confirmed except where the notes above say what Pd does (`vu` below -100 dB, the atom boxes' first value).
Without the flag no object moved (the 22 `tests/patches/hostabi/` patches in libpd and pdlang mode); with it only the
patches holding an `hdl` / `vdl` changed. Today pdlang refuses 9 of the 20 probe files even without the flag (an
unconnected `tgl`: "runtime / host input is outside the static loadbang schedule"; `vu`'s peak inlet: "a message `vu`
has no method for"; `phg_set`: "patch has no dac~ node"): G2 and G3 lift those for listed boxes. The plan as written
before the build:
- `tests/events.h` `gui` / `click` events (section 5), `tests/oracle/libpd_render.c --gui` (box by id, the user
  actions, value read-back, the bng draw count, the display lines), `tests/oracle/g_all_guis.h` (Pd's copy),
  `tests/host.c` (`pdlang_box_info` id lookup, the events through `pdlang_gui_input` / `pdlang_box_click`,
  `pdlang_host_gui`'s trace line), `tests/rules.mk` (`HOST_GUI` row argument: `-fhost-gui` to pdlang, `--gui` to the
  oracle), `tests/README.md`. Probes `phg_*`: each listed class's input and echo, coalescing (three inputs in one
  host block, two bangs in one), `msg` with `$1` / `$2`, an unconnected widget, a widget in a graph-on-parent
  sub-patch, two abstraction instances, a display chain (`r x -> hsl`), a `set` into a box (no output, a report), a
  `tgl` with send == receive, a `vu` fed by `[r]`. Goldens made and read (`try`); rows `#off`.
- Checks: the oracle's goldens of every probe, each read against section 3; `tests/tools/validate.py` accepts the new
  event kinds; `ci/gate.sh quick` passes.

**G2: the displayed value (OUT)** (built). The lowering hands the box table to the control layer with each box's
node in the loaded patch (`pdtree::places` `BoxAt::node`; `lower/abi/hostgui.rs` `gui_host_opts`, the build's
`HostOpts::gui_boxes`). Under the flag: a patch with a listed box builds on the run-time queue first (`plan.rs`); the
listed boxes whose value is reported, and every box a chain from one reaches, are kept by `drop_inert_boxes`,
`never_fires` and `desugar_gui`'s inert rewrite (`control/hostgui.rs` `gui_keep_set`); a listed `tgl` is lowered as
Pd's toggle (`lower_listed_tgls`: `x_on` a cell, its `set`), a `set` into a listed slider or `nbx` stores without
output (`qsim.rs`), and a host receiver's bang arm that does not build is left out (`pdlang_send` answers 0 for it,
`build_queue.rs`). Each reported box has a display entry (`QueuePlan::gui`: its value cells, `shown` and `ts` cells,
`QSim::gui_cells`; an unreached box a cell of its creation value); each `QStmt::Store` into a value cell stores the
dispatch's ts when the bits change (`queue_gen.rs`); `pdlang_process` ends with the report, one loop over a rodata
table (`build_gui_report`), and `pdlang_gui_input` / `pdlang_box_click` are stubs that refuse every call (G3 builds
them). Reported: `hsl` `vsl` `nbx` `hradio` `vradio` `floatatom` `tgl` `vu` (one with its init flag set from the
node the init lowering moves its value to, G3b below). Not yet: `bng` (its bang counter), `symbolatom`, `listbox`,
the old dials, `knob`: these are lowered, refused or dropped as without the flag and report nothing.
Rows on: `phg_chain`, `phg_set`, `phg_vu` (libpd and pdlang, exact and trace); every other probe needs the user action.
The unit tests: `control/hostgui/hostgui_tests.rs`, `lower/abi/hostgui_tests.rs`
(`the_report_is_one_call_per_changed_box_in_index_order`). Without the flag the objects are unchanged (the 22
`tests/patches/hostabi/` and 19 `phg_*` patches in libpd and pdlang mode: every object both sides build is the same,
`phg_vu` builds: a bang into `vu`'s right inlet is Pd's `inlet_wrong` post).

Measured cost (thumbv7em, `-fhost-gui` against the same patch without it; `.text` as `arm-none-eabi-size` counts it,
the rodata tables included):

| patch | mode | listed / reported | ctx bytes | `.text` bytes |
|---|---|---|---|---|
| `phg_chain` | libpd / pdlang | 3 / 2 | +32 / +32 | +390 / +302 |
| `phg_vu` | libpd / pdlang | 1 / 1 | +16 / +16 | +357 / +245 |
| `phg_set` | libpd / pdlang | 4 / 3 | refused without the flag | - |
| 24 `[r vK] -> hsl / nbx -> print` | libpd / pdlang | 24 / 24 | +192 / +192 | +3833 / +2893 |
| one `[r v0] -> hsl -> print` | libpd / pdlang | 1 / 1 | +16 / +16 | +246 / +166 |
| PatchLibrary `addi_seq/addi-seq.pd` | libpd / pdlang | 120 / 8 | +64 / +64 | +23 / -549 |

Per reported float box the ctx grows by 8 B (`shown` and `ts`; the first-call word and the 16-byte rounding come on
top), section 4's estimate. Per box of the 24-box patch past the first, `.text` grows by about 156 B (libpd) / 118 B
(pdlang): the table entry, its id string and the display row (about 35 B of rodata), and a compare and ts store at
each of the box's value stores, one per arm of the host receiver that feeds it (five here), about 16 B each, more
than section 4's 8-12 B. `addi-seq`'s pdlang-mode `.text` falls with the flag, not explained here.

**G3: the user action (IN).** The input targets (one per IN box, its arms by class, the set-and-output bodies),
`pdlang_gui_input` (the index table, kind mask, clip ranges, the symbol lookup shared with `pdlang_send`) and
`pdlang_box_click`. Rows on: the input, echo and click probes, GOP, two instances, send == receive. Checks: every
`phg_*` row exact and trace in both pd modes; refused calls (`!` events: index out of range, an OUT-only box, a float
into a `bng`, an unknown symbol) answered 0; byte-identical without the flag; `.text` per IN box measured. Built in
two parts.

**G3a** (built): the input of `tgl`, `hsl`, `vsl`, `nbx`, `hradio`, `vradio`, `floatatom` and the `msg` click. Before
the queue's expansion each such listed box gets an input source wired into its inlet (`control/hostgui.rs`
`with_gui_sources`, from `build_queue.rs` `bq_graph`), so the expansion connects it to whatever takes the inlet (the
`float` / `f` value object `desugar_gui` makes, a listed `tgl`'s generated `[route bang set]`). Each box's input target
(`QSim::gui_input_targets`) is a host target (`QTarget::gui_in`, a hash no receiver has, so `pdlang_send`'s table never
finds it) whose arms send out of the source: a float (one payload word), and for a `tgl` a bang (the click); a `msg`
takes only a bang, run as a float 0 into the box, and in this mode a `$k` past the message posts Pd's `error: $k:
argument number out of range` and reads 0 (`qsim.rs` `pd_dollar_posts`, under the flag only). An arm that does not
build leaves the box without a target. `QueuePlan::gui_in` holds each target's kind mask and clip; the lowering emits
one index word per listed box (`queue_init.rs` `gui_input_word`: `target | mask << 16`, bit 29 a `msg`, bit 30 a
radio's truncation, -1 without a target) and, when a box clips, a `{lo, hi}` pair per box; `pdlang_gui_input` and
`pdlang_box_click` (`lower/abi/hostgui.rs` `emit_gui_input`) check the word, `n` against `--max-host-atoms` and each
atom's type, clip (a radio's float through `fptosi.sat`, then the cell clip in integers) and queue through
`pdlang_q_push`, the pool `pdlang_send` uses. The clip comes from the box's record in the loaded patch
(`HostOpts::set_gui_record`), before `desugar_gui` drops the arguments; so does a listed slider's creation value,
Pd's `x_min` (`start_listed_sliders`: a 100..0 slider starts at 100). A listed `tgl` whose send name is its receive
name is lowered as Pd's toggle too, with its generated receive and send, its inlet float only setting (`x_put_in2out`
cleared) and the host's float entering at its own `[route bang]` (`lower_listed_tgls`). Rows on: `phg_hsl`, `phg_vsl`,
`phg_nbx`, `phg_hradio`, `phg_vradio`, `phg_coal`, `phg_msg`, `phg_unconn`, `phg_gop`, `phg_abs`, `phg_same`;
a box with its init flag set (`phg_tgl`'s second `tgl`, the `phg_ini*` rows) and every G3b class are G3b's. The unit
test: `lower/abi/hostgui_tests.rs`
(`the_user_action_is_queued_clipped_and_refused_by_the_index_table`). Without the flag the objects are unchanged (the
22 `tests/patches/hostabi/` and 19 `phg_*` patches in libpd and pdlang mode).

Measured cost (thumbv7em, `-fhost-gui` on G2's build and on G3a's of the same patch; `.text` as `arm-none-eabi-size`
counts it, rodata included):

| patch | mode | IN boxes with a target | ctx bytes | `.text` bytes |
|---|---|---|---|---|
| `phg_tgl` | libpd / pdlang | 1 | +9248 / +9248 | +1342 / +1174 |
| `phg_hsl` | libpd / pdlang | 2 | +9248 / +9248 | +1501 / +1301 |
| `phg_msg` | libpd / pdlang | 3 | +9248 / +9248 | +1948 / +1580 |
| 24 `[r vK] -> hsl / nbx -> print` | libpd / pdlang | 24 | +9232 / +9232 | +5362 / +3494 |
| the same, `--host-receive-all` | libpd / pdlang | 24 | 0 / 0 | +6692 / +636 |
| one `[r v0] -> hsl -> print`, `--host-receive-all` | libpd / pdlang | 1 | 0 / 0 | +580 / +356 |

The ctx step is the host message pool (`--max-host-pending` nodes of `1 + N` words), which a patch with no host
receiver gets with its first input target; a patch that has one already (`--host-receive-all` above) pays no ctx per
IN box, section 4's "no new node". Per IN box past the first, `.text` grows by about 266 B in libpd mode and 12 B in
pdlang mode on the 24-box patch with the pool present (its arms' continuations are the receivers', which the shared
bodies outline once in pdlang mode); the fixed part, `pdlang_gui_input`, `pdlang_box_click` and the tables, is about
300-350 B (the one-box rows), against section 4's 130-200 B for `pdlang_gui_input`.

**G3b** (built): the `bng` (its click and bang count), the old dials `hdl` / `vdl` (the cell input and the pairs), a
`tgl` with its init flag set and an `hsl` `vsl` `nbx` `hradio` `vradio` with its init flag set. A listed `bng` with no send / receive name left (the name pass's generated boxes
carry them) becomes `[t b b]`, which bangs for every message as its expansion without the flag does, its right
outlet first stepping a counter `[f 0] x [+ 1] -> [mod 8388608]` (`control/hostgui.rs` `lower_listed_bngs`, the last
of `desugar_gui`'s rewrites); the counter is the box's value cell, so each bang stores the dispatch's ts as any value
store does, and its display entry is marked a bang entry (`QueuePlan::gui`'s `QGui::bang`, bit 31 of the row's count
word in `build_gui_report`'s table): the report compares the counter with the count last shown, calls the host with
no atoms when it moved, and skips it on the first call unless it moved. Its input target takes only a bang (the click),
so `pdlang_gui_input` refuses a float into it by the kind mask and `pdlang_box_click` refuses it as any box but a
`msg`. An old dial's graph (`desugar/dial.rs`) is already Pd's `radio_float` with its `<old> 0` / `<new> 1` pairs:
its input source is wired into the graph's route (`hostgui.rs` `dial_parts`), its float truncated and clipped to the
cells in `pdlang_gui_input` as a radio's (the clip from the record's cells, `gui_input_clip`), and its value cell is
the graph's `ON` `[f]`, Pd's `x_on`. A listed `tgl` with its init flag is left by the init lowering
(`lower_iemgui_init`) to `lower_listed_tgls`, which makes the box's node the `loadbang` that keeps its place in Pd's
load order and sends a mirror of `x_on` into the toggle's `[t f f]` (`toggle_loadbang`: `toggle_fout` of the current
value); `x_on` moves to a new node. A listed slider, `nbx` or radio with its init flag and an outgoing connection
(a send name is one) is rewritten by the init lowering as without the flag: the box's node becomes a new `loadbang`
whose one connection bangs the box's body, a `float` of its init value moved to a new node with the box's edges, so
at load the box sends the value it holds then (Pd's `canvas_loadbang` order; a `[loadbang]` before it may have set
it). That `float` is the box's value cell and its input source's entry (`gui_value_node`), so the host's float sets
and outputs it and the first report shows the init value. One with no outgoing connection keeps `float 0` at its
node, and starts at its init value (`gui_start_value`: `iemgui_init_value`, before a slider's `x_min` or a radio's
saved value). Where a lowering moved a box's value off its node, `gui_value_node` finds it on the
desugared patch (the input source's entry, the display cell, the keep-set); a `bng` with its names and a dial with
no outgoing connection, which these lowerings do not take, are lowered, refused or dropped as without the flag; so is a
send == receive GUI with its init flag set, which stays refused (section 4; the unit test
`a_listed_send_equals_receive_init_gui_stays_refused`). Rows on: `phg_bng`, `phg_tgl`, `phg_hdl`, `phg_vdl`, and the
init value GUIs' `phg_inirad` (an `hradio` and a `vradio`), `phg_inisl` (an `hsl`, a `vsl`, an `nbx` and a log
`hsl`), `phg_iniunc` (three boxes with no connection), `phg_inilb` (a `[loadbang] -> [10(` into three boxes, each
then sending its 10 at load) and `phg_ininame` (a send name, and a receive name a `msg` click sends to) (libpd and
pdlang, exact and trace; every `phg_*` row passes). The init value GUIs' unit tests:
`control/hostgui/hostgui_tests.rs` (`a_listed_init_guis_value_node_is_the_float_the_init_lowering_keeps`,
`a_listed_init_gui_takes_the_host_input_at_its_value_node`, `a_listed_init_gui_starts_at_its_init_value`). The unit test: `lower/abi/hostgui_tests.rs`
(`the_bng_is_one_call_per_banging_process_call_and_a_dials_float_is_clipped`). Without the flag the objects are
unchanged (the 22 `tests/patches/hostabi/` and 19 `phg_*` patches in libpd and pdlang mode: every object both sides
build is the same); with it only `phg_bng`, `phg_hdl`, `phg_vdl` and `phg_tgl` changed.

Measured cost (thumbv7em, `-fhost-gui` on G3a's build and on G3b's of the same patch; `.text` as `arm-none-eabi-size`
counts it, rodata included):

| patch | mode | ctx bytes | `.text` bytes |
|---|---|---|---|
| `phg_bng` | libpd / pdlang | 16 -> 9344 / 16 -> 9360 | 322 -> 2104 / 322 -> 2296 |
| `phg_hdl` | libpd / pdlang | 16 -> 9424 / 16 -> 9440 | 322 -> 2688 / 322 -> 2772 |
| `phg_vdl` | libpd / pdlang | 16 -> 9424 / 16 -> 9440 | 322 -> 2672 / 322 -> 2764 |
| `phg_tgl` | libpd / pdlang | 9360 -> 9360 / 9376 -> 9376 | 2565 -> 2921 / 2561 -> 2813 |

On G3a's build a `bng` or old dial had no target and no display entry, so those objects held only the empty box
table; the ctx step is mostly the host message pool, which a patch gets with its first input target (G3a's table
above), plus the box's cells (the counter or `ON`, `shown`, `ts`, the first-call word) and the queue's own state.
The `.text` is the queue's code for the patch (a dial's
graph is about 25 boxes), the input target and the entry points. `phg_tgl`'s second `tgl` gains its target and
display entry: +356 / +252 B of `.text`, no ctx (the pool was there).

**G3c** (built): the `symbolatom`, the `listbox` and ELSE's `knob`. A listed `symbolatom` with no send / receive
name becomes Pd's `[symbol]` (`control/hostgui.rs` `lower_listed_atom_boxes`, the last of `desugar_gui`'s
rewrites): it stores the symbol it is sent and outputs it, as `gatom_symbol` does, starts at the empty symbol and
outputs it on a bang; its value cell is the `[symbol]`'s, a symbol's id (`QueuePlan::syms`) as its f32 value. A
listed `listbox` with no name and no incoming connection (only the host fills it) becomes a `[t a]` tagged for the
queue, which `with_gui_sources` names `@gui listbox` before the expansion (the class check and the drop passes see
a box that passes its input on); the queue lowers a message into it (`QSim::gui_listbox_q`: a list, float or
`symbol` message of 1..N atoms, N `--max-host-atoms` up to 4) as `gatom_list`: N + 1 value cells, the header of the
atoms' kinds (`QTarget::host_sym_header` with id 0) as its f32 value and the atoms (a float, a symbol's id), the
cells past the count zeroed so the report's bitwise compare sees the atoms only, then the atoms out as
`outlet_list` sends them (one float a float, one symbol a `symbol` message, a list led by a symbol with `list`).
A named atom box, a `listbox` fed in the patch and a bang into the `listbox` (its stored list, of a kind known only
at run time) are lowered, refused or dropped as without the flag. The input targets (`QSim::gui_input_targets`):
the `symbolatom` one arm, `symbol` with the payload word's id; the `listbox` one arm per count and kinds of atoms
(30 at N = 4). `QGuiIn::kinds` says which atoms a box takes (float, symbol); `pdlang_gui_input` (`lower/abi/
hostgui.rs` `emit_gui_input`) then reads a per-box kinds word (`hg.kinds`, emitted only for a plan with such a
box), looks a symbol up in the plan's table (`pdlang_q_symid`, shared with `pdlang_send`; an unknown symbol is
refused until the run-time pool S6), builds the header from the atoms' kinds and queues it with them
(`pdlang_q_push` then takes a header). The report (`build_gui_report`) marks a `symbolatom`'s row (bit 30 of its
count word) and a `listbox`'s (bit 29): the first is called with one symbol atom, the string of the plan's symbol
table (`pdlang_qsyms`), the second with the header's count of atoms, each a float or a symbol. A `knob` is lowered
as a slider is (`float 0`, `GUI_FLOAT_LIBS`): its float is clipped to its record's range in either order
(`gui_input_clip`, `knob_range`: arguments 2 and 3; not in the infinite mode, argument 12 `x_circular` 2, nor for a
range of equal ends or a record of flags), and it starts at its load value (argument 5) clipped to the range. Its
float method sets and outputs it. Under the flag, a `desugar_gui` run before the lowering set the box table (the
driver's receive checks, `host::without_unexposed_recvs` and `compile.rs` `warn_unused_host_receives`) keeps its
warnings (`host::gui_table_pending`): it does not know which boxes are listed, and the lowering's own run warns.
Rows on: `phg_atoms` (libpd and pdlang, exact and trace; every `phg_*` row passes, none is `#off`), whose patch names
the symbols its events send (a loadbang's `symbol ...` messages into a `[symbol]`'s right inlet). `knob` has no row
(no oracle). The unit test: `lower/abi/hostgui_tests.rs`
(`the_atom_boxes_take_symbols_and_lists_and_a_knobs_float_is_clipped`). Without the flag the objects are unchanged
(the 22 `tests/patches/hostabi/` and 20 `tests/patches/hostgui/` patches in libpd and pdlang mode: every object both
sides build is the same); with it only `phg_atoms` changed.

Measured cost (thumbv7em, `-fhost-gui --host-receive-all` on G3b's build and on G3c's of the same patch; `.text` as
`arm-none-eabi-size` counts it, rodata included):

| patch | mode | IN boxes with a target | ctx bytes | `.text` bytes |
|---|---|---|---|---|
| `phg_atoms` | libpd / pdlang | 2 -> 4 | 9344 -> 9408 / 9360 -> 9424 | 2299 -> 14851 / 2535 -> 12271 |
| `[symbolatom] -> [print]` | libpd / pdlang | 0 -> 1 | 16 -> 9344 / 16 -> 9360 | 281 -> 2079 / 281 -> 2251 |
| `[listbox] -> [print]` | libpd / pdlang | 0 -> 1 | 16 -> 9376 / 16 -> 9392 | 278 -> 11844 / 278 -> 9440 |
| `[knob 50 0 127 ...] -> [print]` | libpd / pdlang | 0 -> 1 | 16 -> 9344 / 16 -> 9360 | 275 -> 2085 / 275 -> 2277 |

On G3b's build these boxes had no target and no display entry (`phg_atoms`' floatatom and message box had theirs).
The ctx step is again the host message pool, which a patch gets with its first input target, plus a box's cells: a
`symbolatom` 12 B (value, `shown`, `ts`), a `listbox` 8 (N + 1) + 4 = 44 B at N = 4, section 4's estimate. The
`listbox`'s `.text` (about 9-11.5 KB) is its 30 arms, each storing N + 1 cells and sending a list of its own kinds to
the print: a list's kinds are known only at run time and each downstream message is compiled for its kinds. A
`symbolatom` or `knob` costs about what a slider does (the symbol lookup, about 600 B in section 4, is shared).

**G4: the warning, the documents and the whole check** (built). The `host-gui-box` warning of section 4 (Q6):
`lower/abi/hostgui.rs` `dead_box_warnings` names each listed box of a successful build with no input target although
IN, or no display entry although OUT (a `symbolatom` or `listbox` with a send or receive name, which `lower_listed_atom_boxes`
does not take; a named `floatatom` is lowered and gets none), `-Werror=host-gui-box` refuses the patch, and
`compile.rs` drops it from a refused lowering (a `bng` with a send / receive name keeps its refusal alone); rows
`phg_dead` (`exact` and `warned`, libpd and pdlang), unit test `a_listed_box_without_its_target_or_display_entry_is_warned`,
driver test `host_gui_warns_of_a_listed_box_it_does_not_lower`. The documents: docs/STATE-ABI.md "Host GUI input and
display", docs/CLI.md (the flag's row, the warning's row), docs/USER-GUIDE.md "An editor host", docs/DESIGN-compat.md
"Host GUI boxes" (the unlowered box, the listbox's cap, the symbol table, the knob's loadbang). The whole check:
without the flag an irdiff `--all` against the step's base differs in 0 comparisons in libpd mode (24041, the suite's
6048 among them) and in pdlang mode (24029; 6036); a wasm32 build (`--target=wasm32 -fhost-gui`, `tests/host.c
-DHOST_GUI` linked by wasi-sdk's clang, run under wasmtime with the `.gui` events) of `phg_hsl`, `phg_atoms` and
`phg_bng` in both pd modes writes the native row's output byte for byte and passes `exact` and `trace` against the
GUI golden. The suite runs the GUI rows natively only (`tools/render.sh`: a `HOST_GUI`
row is not derived for wasm32).

**Design questions and their answers** (Q1: the value the outlet carries; Q3:
`hdl` / `vdl` and ELSE's `knob` listed, `clone` instances' boxes and `cnv` not; Q4: as drafted; Q5: the first call
reports every value box; Q6: a named warning, not an error. Sections 2-4 follow the answers):
- Q1. The value reported for a slider and a radio: the value the box outputs on a bang (`x_fval`: not clipped by an
  inlet float or `set`, so `float 200` into a 0..127 slider reports 200; a radio given 2.7 reports 2.7 while drawing
  cell 2), or the drawn position (the slider's value clipped to its range, the radio's integer cell)? The design
  reports what the outlet carries, which the request asks for; the request's "after clipping" and "the integer index"
  hold for host and mouse input only.
- Q2. The five new entry points only in `-fhost-gui` objects (the design: the default build stays byte-identical),
  against the rule that every object defines every entry point (a stub where unused), which would move every object.
- Q3. Listed or not: the old dials `hdl` / `vdl`, ELSE's `knob` (which pdlang reads as a GUI value), boxes inside a
  `clone` instance (whose id path the rule of 2.22 does not define), `cnv`.
- Q4. A float into a `tgl` is set-and-output to that value (`toggle_fout`), beyond what the mouse can do; no atoms is
  the click (flip). A float into a `bng` is refused rather than taken as a click.
- Q5. The first `pdlang_process` reports every value box once (the state after the loadbang), so the host needs no
  read call; or a `pdlang_box_value(ctx, index, ...)` read call instead.
- Q6. A listed box pdlang cannot lower in the mode: a compile error under the flag (the host would address a dead
  box), or the warning-and-drop of a build without it? The answer: "NOT a compile error: a listed box pdlang
  cannot lower is a warning (named, -Werror=<name> for strict hosts) unless addressing the dead box would break the
  patch." Built as the `host-gui-box` warning (section 4, "`-Wdropped-box` and `-Wnever-fires` under the flag").

## 7. Without the flag: named GUIs with no output of their own

A build without `-fhost-gui` reads a GUI's send and receive names as boxes (`desugar_gui`,
`crates/pdlang-control/src/control/desugar.rs`): its body behind a generated `receive` and before a generated `send`, and
a value GUI's receive name nothing sends to is a host entry (the host-fed GUI rule: `host::recv_exposed`). In
libpd / pdlang mode three named shapes that hvcc mode refuses are lowered as Pd runs them, the first two beside the
name's plain `[r NAME]` boxes (Pd's bind order orders a GUI's receive among them where the GUI is created,
`plan::pd_bind_serial`). rjlib's `pd/soundoutput.pd` (`hsl ... $0-vol $0-vol ...` beside `[r $0-vol]`) holds the
first; the suite's `tests/cases/hslnm.mk` rows check the first two against libpd, `tests/cases/corpusreg.mk`'s
`pcrg_f_atomhash` and `pcrg_f_atomfed` the third.

- No send name and no connection out, any value GUI (`hsl` `vsl` `nbx` `hradio` `vradio` `tgl` `bng`, the atom boxes,
  ...): an IEM GUI and a gatom output to their outlet and their send name only, so whatever reaches the box (its
  receive name, an inlet) it has no effect. It becomes a comment holding `desugar::GUI_DISPLAY_TAG` and its receive
  name, so the name stays a GUI's receive for the host-fed GUI rule: `[r NAME]` beside it is a host entry, not an
  `unexposed-receive`.
- Send name equal to the receive name, `hsl` `vsl` `nbx` `hradio` `vradio` with the init flag clear and no connection
  into the box (`desugar::echo_start_value`). `iemgui_verify_snd_ne_rcv` (src/g_all_guis.c:201-209) clears
  `x_put_in2out`: a float or `set` to the name only stores the value (`slider_float` / `slider_set`, src/g_slider.c:
  515-553; `my_numbox_float` / `my_numbox_set`, src/g_numbox.c:489-519; `radio_float` / `radio_set`, src/g_radio.c,
  none clipping the stored float), and a bang sends it to the name, so the GUI's own receive stores it again and the
  name's other receives get it (`slider_bang` :362-370, `my_numbox_bang` :385-390, `radio_bang`). The GUI is its body
  `float <start>` behind a generated `receive NAME -> [route bang set]` (outlet 0 into the body's inlet 0, outlets 1
  and 2 into its inlet 1) and before a generated `send NAME`. The start is the value its first bang sends: a slider's
  `x_min`, an `nbx`'s 0 clipped to its range, a radio's saved value (argument 14, read whatever the init flag). The
  generated `send` sends only what a bang to the name makes the GUI send, so it is no in-patch sender for the
  host-fed GUI rule (`host::gui_echo_send`): `[r NAME]` beside it is a host entry.
- Several value GUIs on one receive name, each with a send name or a connection out that differs from it (gui/
  dollartest's `floatatom` saved with `#0-pv-in`, which Pd reads as `$0-pv-in`, beside an `nbx` of receive
  `$0-pv-in`): each becomes its body behind a generated `receive NAME` bound where its GUI is created, so a message to
  the name reaches the newest-created GUI first, as Pd's `pd_bind` (src/m_pd.c) heads the name's bind list with each
  new binding. Measured against libpd in both creation orders (`pcrg_f_atomfed`: a `floatatom` then an `nbx`, and an
  `nbx` then a `floatatom`, each pair printing in reverse file order). Under `-fhost-gui` so are listed boxes, each
  reported and taking its own user action (section 4; measured against the GUI oracle, the `phg_shr*` rows).

Still refused: a send == receive GUI with its init flag set (at load it sends its value to the name; listed under
`-fhost-gui` too, section 4's G3b) or with a
connection into it, a `tgl` or `bng` (a bang toggles or flashes and outputs), an old dial or ELSE's `knob` (whose
`knob_float` outputs whatever its names); a GUI whose send name differs from its receive name beside a plain
receive of that name (the receiver-order rule of `desugar_gui`, every mode); and several GUIs on one receive name in
hvcc mode, or where one of them is a send == receive GUI (under `-fhost-gui` a listed box may share the name, section
4). Pd turns a NaN or infinite float into a
slider into 0 (`slider_set`'s `PD_BADFLOAT`); the body stores it as it is.
