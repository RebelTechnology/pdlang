# DESIGN — the mode checks, classified by question (`ModeRules`)

Status: a classification, built through step 14 of section 4, every family (the table, atom reading, expr
dialect, control arithmetic, refusal text, order of evaluation, the clock, the DSP graph shape, the host
interface, the DSP kernel, the arrays and tables, the control route, a message into a signal object's inlet,
the message rules, and the object model of a class). Every mode check in the compiler's non-test code is sorted below by the question
its branch asks of the compatibility mode (`-fcompat=libpd|pdlang|hvcc`), so that `ModeRules` (named per-mode
questions in one table, in place of bare `follows_pd()` tests; `docs/ARCHITECTURE.md` 3.2 row O15) can be built one
question family at a time. Measured on the tree of 2026-12-13.

## 1. What was counted

A site is one source line holding one of four patterns, in `crates/` and `src/` with the test files left out:

```
git grep -c '<pattern>' -- crates src ':!*_tests.rs' ':!*/tests.rs' ':!*/tests/*'    # summed over the files
```

| Pattern | Lines (sites) | Files | Occurrences |
|---|---|---|---|
| `\.follows_pd()` | 518 | 49 | 518 |
| `\.follows_hvcc()` | 19 | 12 | 19 |
| `\.deviates(` | 27 | 8 | 27 |
| `CompatMode::` | 163 | 16 | 219 |
| all four | 727 | | |

The four patterns fall on 709 distinct lines; 18 lines hold two of them (`patch.compat.deviates(...)` beside
`follows_pd()`, say) and count once under each, so each pattern's family counts below sum to its total. A line with
`CompatMode::` twice (`CompatMode::Libpd | CompatMode::Pdlang`) is one site.

The four patterns do not see a mode answer once it is a value: 22 functions take the answer as a `pd: bool` parameter
(`binop_of_mode(name, pd)`, `adc_channels_mode(node, pd)`, `pd_empty_symbol(pd, msg)`, ...) and 13 take a `CompatMode`
(single-line signatures); their call sites are counted, the branches inside them are not. 35 sites bind the answer
once (`let pd = patch.compat.follows_pd();`) and use it for the rest of the function; each counts once, under the
function's question.

Each site was sorted by what its branch decides: from its line, then from its line and the next four (the rest of
the condition and the head of the branch), then from its function's name; every site the line alone did not place was
read with its branch and its function, and 253 of them were placed by hand. A site that asks two questions is counted
once, under the first one it asks (noted per family below).

## 2. The families

540 sites ask a question of the mode, in 14 families; 187 sites are not a mode question (section 3). For every
family but two, the answer is Pd's rule in libpd and pdlang mode and hvcc's in hvcc mode, so the family is one
two-valued question today. The two exceptions are the clock (three answers) and the kernel (pdlang mode's listed
faster kernels, `PDLANG_DEVIATIONS`).

| Family | `ModeRules` method | Sites | `follows_pd` / `follows_hvcc` / `deviates` / `CompatMode` | Files |
|---|---|---|---|---|
| object model of a class | `class_model()` | 125 | 118 / 7 / 0 / 0 | 24 |
| message rules | `message_rules()` | 83 | 81 / 2 / 0 / 0 | 9 |
| a message into a signal object's inlet | `signal_inlet_rule()` | 43 | 43 / 0 / 0 / 0 | 9 |
| control route | `route_rules()` | 42 | 42 / 0 / 0 / 0 | 4 |
| arrays and tables | `table_model()` | 40 | 40 / 0 / 0 / 0 | 10 |
| DSP kernel | `kernel(name)` | 35 | 29 / 0 / 6 / 0 | 8 |
| host interface | `host_rules()` | 34 | 28 / 6 / 0 / 0 | 16 |
| clock | `clock()` | 32 | 25 / 0 / 4 / 3 | 9 |
| DSP graph shape | `graph_rules()` | 33 | 32 / 1 / 0 / 0 | 16 |
| order of evaluation | `order_rules()` | 25 | 25 / 0 / 0 / 0 | 12 |
| refusal text | `refusal_text()` | 17 | 17 / 0 / 0 / 0 | 10 |
| control arithmetic | `arith_rules()` | 14 | 14 / 0 / 0 / 0 | 5 |
| expr dialect | `expr_dialect()` | 13 | 13 / 0 / 0 / 0 | 6 |
| atom reading | `atom_reading()` | 4 | 2 / 1 / 0 / 1 | 3 |
| **mode questions** | | **540** | 509 / 17 / 10 / 4 | |

Paths below are under `crates/`: `control/` is `pdlang-control/src/control/`, `lower/` is `pdlang-codegen/src/lower/`.

### 2.1 Object model of a class — `class_model()` (125)

Question: which model does a box of class X get: Pd's (the pd modes), hvcc's (pd2hv's library), or none (refused)?
libpd: Pd's model of every class it lowers, vanilla and the listed externals; pdlang: as libpd; hvcc: hvcc's, and
the classes only hvcc has (`GUI_HVCC_ONLY`, the bit-safe classes, hvcc's symbol atom). The sites are guards
`follows_pd() && is_pd_X_box(n)` or `n.name == "X" && follows_pd()` in front of a class's own handler.
Built as `class_model()` (`ClassModel::Pd` in the pd modes, `ClassModel::Hvcc` in hvcc mode; section 4 steps 14a and 14b),
with no class argument: every site already names its class in its own guard (`n.name == "vsnapshot~" && ...`),
so what it asks of the table is the mode's model, the same for every class. Examples: `control/classes.rs:1346` (`vu` in the class check), `lower/resolve.rs:724` (`slop~` resolves to Pd's
model), `control/desugar.rs:5347` (a hvcc-only GUI class outside hvcc mode). Most: `control/classes.rs` 28,
`control/qsim.rs` 23 (the queue's per-class dispatch in `send_inner`), `control/plan.rs` 13, `lower/resolve.rs` 10,
`control/queue_libs.rs` 10. Counted here though they ask a second question as well: `control/queue_libs.rs:525-581`
(Pd's `metro`, `line`, `timer`, `pipe`: also the clock).

### 2.2 Message rules — `message_rules()` (83)

Question: whose message rules hold: the atom forms, conversions and methods of Pd's message system, or hvcc's?
libpd and pdlang: Pd's (an empty symbol is held, a bang into a list's inlet, `trigger`'s casts, `$` and `\;` in a
message box, `pack` / `unpack` / `route` / `select` with symbols, the "no method" posts); hvcc: hvcc's. Built as
`message_rules()` (`MessageRules::Pd` in the pd modes, `MessageRules::Hvcc` in hvcc mode; section 4 step 13). Examples:
`control/sim.rs:591` (Pd's empty symbol), `control/qsim.rs:6353` (`trigger`'s `s` cast), `control/msg.rs:342` (an
escaped dollar symbol in a message box). Most: `control/qsim.rs` 34, `control/sim.rs` 29, `control/msg.rs` 8.

### 2.3 A message into a signal object's inlet — `signal_inlet_rule()` (43)

Question: what does a float (or another message) into a signal object's inlet do? libpd and pdlang: Pd's rule, the
inlet's scalar while no signal is connected (`src/d_ugen.c`), or the object's own method (`ft1` of `vcf~`, `bp~`,
`phasor~`'s phase, `line~`, `threshold~`'s `set`); hvcc: hvcc's (the message dropped, kept as a control value, or
refused). Built as `signal_inlet_rule()` (`SignalInletRule::Pd` in the pd modes, `SignalInletRule::Hvcc` in hvcc
mode; section 4 step 12). Examples: `control/desugar.rs:2721` (Pd sets the inlet's scalar), `control/qsim.rs:5815` (`vcf~`'s q inlet),
`control/desugar.rs:2483` (a float into `osc~` / `phasor~`'s frequency). Most: `control/desugar.rs` 20,
`lower/resolve.rs` 8, `control/qsim.rs` 5.

### 2.4 Control route — `route_rules()` (42)

Question: which control route carries the patch (static schedule, timed path, run-time queue), and are control
values lifted to run time? libpd and pdlang: a patch holding a class whose state Pd keeps per box (`array`, `text`,
`vu`, `bag`, `poly`, `vsnapshot~`, ...) goes to the queue, and values reaching a signal object are lifted; hvcc:
hvcc's entries to the queue (`hv_*_entry`) and no lift. Built as `route_rules()` (`RouteRules::Pd` in the pd
modes, `RouteRules::Hvcc` in hvcc mode; section 4 step 11). Examples: `control/plan.rs:503` (a patch with an `array` box
goes to the queue), `control/params.rs:1384` (the queue entry for a control-driven signal object),
`control/plan.rs:1234` (a `line` into a signal object stays on the static schedule). Most: `control/plan.rs` 27
(18 in `build_on_stack_lift`, each a guard on a class whose answer is the route: counted here, not under 2.1), `control/params.rs` 8.

### 2.5 Arrays and tables — `table_model()` (40)

Question: Pd's arrays (`garray`, `tabsend~` / `tabreceive~` by name, `array` / `text` boxes, a table's size rules) or
hvcc's tables (`@hv_table`, its splicing and reader order)? libpd and pdlang: Pd's; hvcc: hvcc's. Built as
`table_model()` (`TableModel::Pd` in the pd modes, `TableModel::Hvcc` in hvcc mode; section 4 step 10). Examples:
`control/prims.rs:390` (a `table` size that is not a whole number), `lower/eval/tabsig.rs:4357` (`tabplay~`'s table),
`lower/build.rs:971` (`tabsend~` stores). Most: `control/build_queue.rs` 8, `lower/eval/tabsig.rs` 7,
`control/prims.rs` 6, `lower/build.rs` 5.

### 2.6 DSP kernel — `kernels()` and `faster_kernel(k)` (35)

Question: which kernel computes this signal object? libpd: Pd's (`src/d_*.c`); pdlang: Pd's, except the faster
kernels `PDLANG_DEVIATIONS` lists (`osc-1word`, `vd-float`, `fft-float`, `minmax-nm`; docs/DESIGN-compat.md); hvcc:
hvcc's. The 6 `deviates(...)` sites but `sample-clock` are here. Built as two methods: `kernels()` (`Kernels::Pd` in
the pd modes, `Kernels::Hvcc` in hvcc mode) and `faster_kernel(k)` over `FasterKernel` (one variant per kernel
deviation, each giving its table name), true in pdlang mode only: the answer for pdlang mode is libpd's kernel unless
the site asks for a faster one. Examples: `lower/build.rs:2434`
(Pd's `noise~`), `lower/build.rs:3283` (`biquad~`'s coefficients), `lower/resolve.rs:1414` (`max~` with `minmax-nm`).
Most: `lower/resolve.rs` 18, `lower/build.rs` 8. `Precision::single_in` (`pdlang-front/src/compat.rs`, binary32
where Pd computes in double, the pd modes only) is counted here.

### 2.7 Host interface — `host_rules()` (34)

Question: what does the host see: the receives and parameters exposed, the GUI host (`-fhost-gui`), `print`'s text,
`adc~` / `dac~` channels, embedded sound files, the flags a mode accepts? libpd and pdlang: Pd's (every plain receive
a host entry when asked, `print` with `atom_string`'s quoting, Pd's channel rule); hvcc: hvcc's (`@hv_param` /
`@hv_event`, hvcc's print, no GUI host, no `-fprecision=double`). Examples: `control/hostgui.rs:192` (a listed atom
box lowered for the GUI host), `pdlang-codegen/src/compile.rs:687` (`-ffinite-math-only` in hvcc mode),
`control/qsim.rs:6392` (Pd's `print` text). Most: `control/hostgui.rs` 6; 16 files.

### 2.8 Clock — `clock()` (32)

Question: when does a message take effect, and how are times counted? Three answers: libpd, Pd's 64-sample tick in
Pd's double time (docs/DESIGN-pd-ticks.md); pdlang, the sample clock (the `sample-clock` deviation: a message at its
own sample, times in 2^-24 samples); hvcc, hvcc's truncated sample counts. The 4 `deviates("sample-clock")` sites
and `lower/abi.rs`'s `match` on the mode (3 `CompatMode::` lines, the block loop per mode) are here. Examples:
`control/plan.rs:2372` (Pd ticks on the static schedule), `control/plan.rs:2373` (the sample clock),
`lower/abi.rs:187` (the block loop per mode). Most: `control/build_queue.rs` 11, `control/timed.rs` 7.

### 2.9 DSP graph shape — `graph_rules()` (33)

Question: how is the graph read: reblocked canvases and `switch~`, boxes that never fire, a signal object's control
outlet, a self-connection, an unconnected `delwrite~` or `vcf~` inlet? libpd and pdlang: Pd's (a reblocked canvas
runs whether or not its outlets are read; `pd_ctl_outlet`); hvcc: hvcc's (and its unverified shapes refused).
Examples: `control/desugar.rs:2953` (reblocked canvases), `lower/unit/dead.rs:206` (pruning dead regions),
`control/plan.rs:1527` (a signal object's control outlet). 16 files: `lower/resolve.rs` 5 (3 of them in
`resolve_sig_let`: a reblocked canvas's `outlet~` / `inlet~` as its unit's port, an empty `outlet~`'s zeros, and the
`+0` a canvas reblocked below one tick adds at its `outlet~`), none other with more than 4.

### 2.10 Order of evaluation — `order_rules()` (25)

Question: in what order do things run: the loadbangs, the receivers of one name, the DSP sort of delay lines and
`s~` / `r~`, a loop? libpd and pdlang: Pd's (the load-time walk, the newest-bound receiver first, Pd's DSP sort);
hvcc: hvcc's (its init priorities, its reordering in `lower/hv_order.rs`). Examples: `control/plan.rs:1790` (the
loadbangs in Pd's load-time walk), `lower/hv_order.rs:705` (Pd's snapshot order), `control/build_queue.rs:1158`
(Pd's bus order). 12 files, none with more than 5.

### 2.11 Refusal text — `refusal_text()` (17)

Question: which text does a refusal or warning carry? Both modes refuse; the text differs (`X_PD` vs `X`, or the
words the raising site picks; a function read by node alone, where the mode is not in scope, takes a `pd` flag from
the caller that returns its refusal, docs/DESIGN-diagnostics.md 1.4; no stage rewords a finished text). libpd and
pdlang: the pd-mode text; hvcc: hvcc's. A site that refuses in one mode and builds in the other is not here: it asks
its family's question. Examples: `control/plan.rs:400` (`SIGCTL_LET_ORDER_REFUSAL_PD`), `control/msg.rs`
`bus_name_in` (the `pd` flag), `control/timed.rs:516`.
This family is the one O14 (typed diagnostics) reaches too: with a `Diag` it becomes the mode's choice of message id.

### 2.12 Control arithmetic — `arith_rules()` (14)

Question: whose arithmetic does a control binop or unop use? libpd and pdlang: Pd's `x_arithmetic.c` rules
(`pd_binop`, `pd_unop`, Pd's argument rules); hvcc: hvcc's. Examples: `control/sim.rs:842` (`pd_unop`),
`control/qsim.rs:6581` (`pd_binop`), `control/plan.rs:1956` (Pd's binop arguments). Files: `control/plan.rs` 5,
`control/qsim.rs` 3, `control/sim.rs` 3, `control/build_queue.rs` 2, `control/params.rs` 1.

### 2.13 Expr dialect — `expr_dialect()` (13)

Question: whose `expr` / `expr~` / `fexpr~` language? libpd and pdlang: Pd's (`x_vexp*.c`, `fexpr~`); hvcc: hvcc's
`expr` (no `fexpr~`). Examples: `control/ctlexpr.rs:193` (`expr_box_in(n, pd)`), `lower/sigexpr.rs:94`,
`control/classes.rs:1286` (`fexpr~`). Files: `control/ctlexpr.rs` 4, `lower/sigexpr.rs` 3, `control/classes.rs` 3,
3 more.

### 2.14 Atom reading — `atom_reading()` (4)

Question: how does the front end read an atom's text (`inf`, `nan`, `+5`)? libpd and pdlang: Pd's `binbuf_text`
(a symbol); hvcc: Python's `float()` as pd2hv reads it. Examples: `pdlang-front/src/pdlex.rs:187` (`atom_float`),
`pdlang-front/src/pdparse.rs:433` (non-finite arguments), `pdlang-front/src/pdtree.rs:1299` (the reading rule of a
loaded patch file).

## 3. Sites that are not a mode question (187)

| Kind | Sites | Where |
|---|---|---|
| test code in a non-test file (`#[cfg(test)]` modules) | 160 | `lower/unit/ext.rs` 70, `pdlang-front/src/pdparse.rs` 53 (with the 17 `deviates` lines of its tests), 10 more files |
| a fixture the grep reaches (`pdlang-codegen/testdata/pdsends/*.patch`) | 3 | one file |
| a `CompatMode` value passed through (the option parser, the default, the list of modes the driver tries, a dev command that loads in hvcc mode) | 8 | `pdlang-driver/src/driver/mod.rs` 3, `driver/opts.rs` 2, `pdlang-driver/src/lib.rs` 2, `pdparse.rs` 1 |
| doc comments | 7 | `control/ops.rs` 3, `pdparse.rs` 3, `control/expand.rs` 1 |
| the definitions (`CompatMode::parse`, `follows_hvcc`, `follows_pd`, `deviates`) | 6 | `pdparse.rs` |
| the parser's own reading axis, turned into a mode value and tested (`Reading::Pd` -> `CompatMode::Libpd`) | 3 | `pdlang-front/src/pdtree.rs:4927-4931` |

The test code (160) is why `CompatMode::`'s count is high: 141 of its 163 lines are tests inside non-test files.

## 4. Build order

One family per step, smallest first, each behaviour-preserving: the family's sites ask its method in place of
`follows_pd()` / `follows_hvcc()` / `deviates(...)`, a `let pd = ...` binding takes the method's answer under the
same name, and a `pd: bool` parameter of a helper the family's sites call keeps its type in the first steps (it is the
method's answer now). The check of every step: a release `tests/tools/irdiff_mode.sh` with `differing=0` in all three
modes (hvcc, libpd, pdlang), with the rest of `docs/ARCHITECTURE.md` 3.1's check (full gate, `cargo test` count
unchanged); and the classifier's re-run finds no site of the family left.

1. **The table and atom reading** (4): `ModeRules`, one constant per mode, `CompatMode::rules()`, and
   `atom_reading()`: the front end's sites, the smallest family, prove the table's place and its import from the
   front end. Built: `atom_reading()` answers `AtomReading::PdBinbuf` (libpd, pdlang) or `AtomReading::PythonFloat`
   (hvcc), and `atom_float`, `check_nonfinite_args` and `load_patch_file_include` ask it. The flat parser's
   `parse_flat_opts` keeps its fixed `atom_float(CompatMode::Hvcc, ...)`: it reads every file as pd2hv does whatever
   the mode (the tree types the arguments per mode), so it names a reading, not the patch's mode, and a re-run of the
   classifier still counts that one line.
2. **Expr dialect** (13). Built: `expr_dialect()` answers `ExprDialect::PdVexp` (libpd, pdlang: Pd's
   `x_vexp*.c` language, `fexpr~` included) or `ExprDialect::HvccExpr` (hvcc: hvcc's `expr` / `expr~`, no
   `fexpr~`). Its askers: `lower/resolve.rs` `resolve_edge_class` (the `fexpr~` arm), `lower/sigexpr.rs`
   `check_sig_expr_boxes` (2) and `resolve_sig_expr`, `lower/sigexpr/inlets.rs` `pd_sig_expr_inlets`,
   `control/classes.rs` `check_node_class` (3), `control/ctlexpr.rs` `check_expr_boxes`, `expr_q` and `expr_obj`
   (2), and `control/sim.rs` `send_inner` (the binding that picks the value-object dispatch). `expr_box_in`'s
   `pd: bool` keeps its type.
3. **Control arithmetic** (14). Built: `arith_rules()` answers `ArithRules::PdArithmetic` (libpd, pdlang: Pd's
   `x_arithmetic.c` operators, `log` / `exp` and argument rules) or `ArithRules::Hvcc` (hvcc). Its askers:
   `control/build_queue.rs` `bq_stateful` (2), `control/params.rs` `random_seed_map`, `control/plan.rs`
   `bmc_node_checks` (4, through one binding) and `bmc_binop_sigctl`, `control/qsim.rs` `send_arith` (2, one
   binding) and `binop`, `control/sim.rs` `binop`, `unop` and `send_value_obj`. `binop_of_mode`, `unop_of_mode`
   and `pd_unop` keep their `pd: bool`.
4. **Refusal text** (17); with O14 if that has started (the choice becomes a message id). Built:
   `refusal_text()` answers `RefusalText::PdMode` (libpd, pdlang: the pd-mode text, a `*_PD` text or the words
   the raising site picks, libpd named as the host) or `RefusalText::Hvcc` (hvcc's text). Its askers: `lower/build.rs`
   `warn_sent_without_host_input`, `lower/delay.rs` `build` (the cascaded-delay retry's text), `lower/sendrecv.rs`
   `sub_graph_reads` (hvcc mode's warnings), `control/classes.rs` `check_lowered_classes_env`, `control/params.rs`
   `host_params` and `binop_mix_refusal`, `control/plan.rs` `build_on_stack_lift`, `bmc_sigctl_plan` and the bus
   names' `bus_name_in` callers, `control/build_queue.rs` (the `qbus_name_in` callers, the flush refusal),
   `control/qsim.rs` (the host-send shape refusals), `control/sim.rs` (the `symbol` hash refusal),
   `control/timed.rs` `pipe_arg_ms` (the `TIMED_PIPE_ARGS_PD` arm) and `ts_refusal`, and the driver's `help.rs`
   `check_help` and `mod.rs` `lowering_diagnostic` (the `--ext-path` note). The `pd: bool` of the functions read by
   node alone (`bus_name_in`, `qbus_name_in`, `extern_decl_in`, `hash_refusal`) keeps its type.
5. **Order of evaluation** (25). Built: `order_rules()` answers `OrderRules::Pd` (libpd, pdlang: Pd's load-time
   walk of the loadbangs, the newest-bound receiver first, Pd's DSP sort) or `OrderRules::Hvcc` (hvcc: its init
   priorities and `lower/hv_order.rs`'s reordering). Its askers: `lower/build.rs` `bgm_sc_input`, `lower/delay.rs`
   `build_ancestors` (the `let pd` binding) and `pd_link_reads`, `lower/hv_order.rs` `before`, `hv_snap_order` and
   `hv_delay_seq`, `lower/plans.rs` `build`, `lower/resolve.rs` `fold_fanin`, `resolve_edge` (the `pd_product`
   binding) and `resolve_receive_delay`, `lower/sendrecv.rs` `build`, `control/build_queue.rs` `bq_buses` and
   `bq_inits`, `control/classes.rs` `pd_ordered_tab_class` and `hv_ordered_tab_class`, `control/hvinit.rs`
   `lower_hv_init`, `control/plan.rs` `bmc_loadbangs`, `bmc_buses` and `bmc_seq_checks`, `control/qsim.rs`
   `emit_to`, `send_loop` (2, one the `let pd` binding), `pd_until_node` and `loop_rollback_keyed`, and
   `control/sim.rs` `send_bus`.
6. **Clock** (32): the first three-valued answer; it takes in `deviates("sample-clock")` and `lower/abi.rs`'s
   `match`. Built: `clock()` answers `Clock::PdTicks` (libpd: a message at the start of the 64-sample tick that
   holds its time, in Pd's double time), `Clock::SampleClock` (pdlang: the `sample-clock` deviation, a message at its
   own sample, times in 2^-24 samples) or `Clock::Hvcc` (hvcc: its truncated sample counts); `Clock::is_pd()` is
   the two pd modes' answers together, which 25 of the sites ask. Its askers: `lower/abi.rs` `block_loop_kind`
   (one `match` on the answer), `lower/rt.rs` `build_ctl_rt` (the timed table's sample-clock rule),
   `control/build_queue.rs` `bq_delays`, `bq_table_cells`, `bq_sig_cells`, `bq_env_targets`, `bq_finish`,
   `bq_ext_cells` (2), `bq_delay_bounds` (the `pd_mode` binding and the sample clock, through one `clock`
   binding) and `bq_plan` (the `pd` and `sclock` fields), `control/msg.rs` `del_args`, `control/pdline.rs`
   `line_block`, `control/plan.rs` `walk` (2, the `pd` fields), `bmc_assemble` (Pd's ticks and their `sclock`,
   through one binding) and `check_pd_clock_units`, `control/queue_libs.rs` `expand_queue` (2),
   `control/sim.rs` `list_store_send_timed`, and `control/timed.rs` `timed_ms_ok_m`, `pd_pipe`,
   `pd_flush_newest_first`, `tschedule`, `timed_send` (2, one the `let pdm` binding) and `explore_timed_at` (the
   `let pdm` binding). The `pd` / `sclock` fields and `line_words` / `pd_pipe_symbol_delay`'s `pd: bool` keep their
   type. `deviates("sample-clock")` is left only in `compat.rs`'s tests; the deviation's table entry stays, a
   name of the table step 9 keeps.
7. **DSP graph shape** (33): with `lower/resolve.rs` `resolve_sig_let`'s three sites (section 2.9). Built:
   `graph_rules()` answers `GraphRules::Pd` (libpd, pdlang: Pd's reading of the graph, a reblocked canvas its own
   unit, a signal object's control outlet carrying messages, the boxes that never fire dropped) or
   `GraphRules::Hvcc` (hvcc: hvcc's reading, its unverified shapes refused). Its askers: `lower/build.rs`
   `bgm_roots` (2) and `bgm_feedback_close`, `lower/delay.rs` `build_writers` (2), `lower/filters.rs`
   `log2_family_checks`, `lower/resolve.rs` `resolve_edge`, `resolve_vcf` and `resolve_sig_let` (3),
   `lower/sendrecv.rs` `build`, `pd_reads` and `sub_graph_reads` (the `let pd` binding), `lower/switch.rs`
   `lower_switches`, `lower/unit.rs` `unit_class_at`, `lower/unit/dead.rs` `prune`, `lower/unit/nest.rs`
   `rename_lagged`, `control/build_queue.rs` `bq_graph` and `pd_ctl_edge`, `control/classes.rs`
   `check_sig_subpatch` (3), `control/desugar.rs` `pd_mixed_clear_receives`, `insert_cyclone_cmp_vars`,
   `region_canvases` and `expand_values`, `control/desugar/canvasmeth.rs` `lower_pd_canvas_methods`,
   `control/desugar/neverfire.rs` `never_fires`, `control/plan.rs` `build_on_stack_lift` and `bmc_classify_edge`
   (2), and `control/queue_libs.rs` `expand_queue`. `self_connection_check`'s `pd: bool` keeps its type.
8. **Host interface** (34). Built: `host_rules()` answers `HostRules::Pd` (libpd, pdlang: Pd's host interface,
   every plain receive a host entry when asked, the GUI host, `print` with `atom_string`'s quoting, Pd's channel
   rule) or `HostRules::Hvcc` (hvcc: `@hv_param` / `@hv_event`, hvcc's print, no GUI host, no
   `-fprecision=double`). Its askers: `pdlang-codegen/src/compile.rs` `build` (2: the GUI host,
   `-ffinite-math-only`), `lower/build.rs` `dac_channel_map` and `plan_front` (the `let pd` bindings) and
   `dac_adds`, `lower/resolve.rs` `resolve_adc`, `lower/sendrecv.rs` `build`, `lower/signal.rs` `adc_num_inputs`,
   `control/build_queue.rs` `bq_host_targets` (the `pd` / `hv` fields) and `pd_osc_lo_mode`, `control/host.rs`
   `pd_send_msg_names`, `of` and `connected_plain_recvs`, `control/hostgui.rs` `atom_box_lowered` (2),
   `lower_listed_atom_boxes`, `lower_listed_tgls`, `start_listed_sliders` and `lower_listed_bngs`,
   `control/qsim.rs` `is_pd_listed_slider_var` and `send_flow` (Pd's `print` text), `control/queue_libs.rs`
   `midi_sym_args` and `expand_queue` (2), `control/sim.rs` `send_print`, `control/soundfiler.rs`
   `embed_reads_used` and `host_reads`, `control/timed.rs` `timed_send`, and the driver's `mod.rs`
   `modes_that_build` and `compile`, `opts.rs` `parse` (2, through one binding) and `lib.rs` `host_gui_mode_check`.
   `adc_channels_mode`'s, `midi_lib`'s and `pd_ctlin_zero`'s `pd: bool` and the `HostCfg` fields keep their type.
9. **DSP kernel** (36: the 35 and `resolve_math`'s `rsqrt~` site, written after the count): takes in the kernel
   deviations of `PDLANG_DEVIATIONS`. Built: `kernels()` answers `Kernels::Pd` (libpd, pdlang: Pd's `src/d_*.c`
   kernels) or `Kernels::Hvcc` (hvcc's), and `faster_kernel(k)`, over `FasterKernel::Osc1Word`, `VdFloat`, `FftFloat`
   and `MinmaxNm` (each variant's `name()` its deviation name), answers true in pdlang mode only. `PDLANG_DEVIATIONS`
   stays the table of names (docs/DESIGN-compat.md and the pdref gate's deviations file read them); a unit test pins
   `faster_kernel(k)` to `deviates(k.name())` in every mode and every table name to a variant's or `sample-clock`
   (answered by `clock()`), so the table, the enum and the clock cannot drift apart. `kernels()`'s askers:
   `lower/build.rs` `pd_div_scalar_nodes`, `bgm_noise_inits` (the `let pd_noise` binding), `bgm_osc_steps` (3),
   `bgm_filt_user` and `bgm_queue_cells`, `lower/delay.rs` `build_hv_mode` and `build_writers`, `lower/filters.rs`
   `resolve_hv_sym_filter`, `lower/resolve.rs` `resolve_fanin`, `resolve_binop` (3), `resolve_simple_filter` (3, two
   the `let pd` bindings), `resolve_math` (3, the third `rsqrt~`), `resolve_real_filter`, `resolve_biquad` (2),
   `resolve_complex_filter` (2, one the `let pd` binding) and `resolve_vcf`, `control/build_queue.rs`
   `bq_filter_cells` (the `let pd` binding) and `bq_coef_cells`, `control/sim.rs` `emit`, and `Precision::single_in`.
   `faster_kernel(k)`'s: `lower/build.rs` `bgm_osc_steps` (`Osc1Word`), `lower/delay.rs` `build_vds` (`VdFloat`),
   `lower/unit.rs` `build_plan` (`FftFloat`) and `lower/resolve.rs` `resolve_binop` (2) and `resolve_range`
   (`MinmaxNm`, the `let nm` bindings). `biquad_args_mode`'s and `bp_args_mode`'s `pd: bool` keep their type. After
   it, `deviates` has no caller left outside `compat.rs` but the tests.
10. **Arrays and tables** (40). Built: `table_model()` answers `TableModel::Pd` (libpd, pdlang: Pd's arrays,
    `garray`, `tabsend~` / `tabreceive~` by name, `array` / `text` boxes, a table's size rules) or
    `TableModel::Hvcc` (hvcc: `@hv_table`, its splicing and reader order). Its askers: `lower/build.rs`
    `bgm_tabsends`, `root_tabsend_stores`, `bgm_tabs` (2) and `bgm_fma` (the `tabrecv` field), `lower/delay.rs`
    `pd_numeric_name` and `build_delreads` (the `let pd_mode` binding), `lower/eval/tabsig.rs`
    `tabw_early_readers`, `tabosc_scalar_sigs`, `tabosc_scalar_inlets`, `tabread4_onset_inlets`,
    `expand_hv_tabosc`, `pre_queue_mtabs` and `pd_tabplay`, `lower/unit/loadfix.rs` `fold_resizes`,
    `lower/unit/subtab.rs` `carry` and `window_tabsends`, `control/build_queue.rs` `bq_tables` (2, one the
    `let mtab_init` binding), `queue_tabread`, `queue_tabwrite`, `q_tabw_target`, `q_hv_tabw_target`,
    `q_tabosc_target` and `q_tabsel_target`, `control/plan.rs` `check_pd_table_lists` and `pd_garray_method_err`,
    `control/prims.rs` `table_defs` (2), `pd_tab_names_impl` (the `let sig_reader` binding), `pd_sendtab_sender`,
    `pd_sendtab_init` and `pd_const_tables`, `control/qsim.rs` `send_inner` (2) and `send_to_name`, and
    `control/symvals.rs` `takes_sym_id` (4, arms of one expression).
11. **Control route** (42). Built: `route_rules()` answers `RouteRules::Pd` (libpd, pdlang: a class whose state
    Pd keeps per box sends the patch to the run-time queue, and a value reaching a signal object is lifted) or
    `RouteRules::Hvcc` (hvcc: its entries to the queue, `hv_*_entry`, and no lift). Its askers:
    `control/desugar.rs` `observable_values` (3: the `let pd_value_lift` binding, the `pd_tables` choice and the
    `pd: bool` argument of `is_signal_lifted_value`, which keeps its type), `control/params.rs` `q_biquad_target`,
    `q_phasor_phase_target`, `q_sig_target_c62` (the `let pd` binding), `c63_queue_entry`, `q_filt_coef_sig`,
    `param_coupling_c64` (the `let pd` binding), `q_thr_source` and `c64_queue_entry` (the `let pd` binding),
    `control/plan.rs` `build_on_stack_lift` (18, each a class's guard sending the patch to the queue),
    `build_static_family`, `bmc_prescan` (the `let line_static` binding), `bmc_seq_checks` (the `let allow` and
    `let dollsym` bindings), `queue_only_plan` (the `let sigs` choice), `hv_samplerate_entry`,
    `hv_delread_entry`, `hv_bang_entry` and `hv_mtab_entry` (each `== RouteRules::Hvcc`), and `control/sim.rs`
    `emit`, `lifted_input_refusal` (2, one the `let pd` binding) and `pd_static`.
12. **A message into a signal object's inlet** (43). Built: `signal_inlet_rule()` answers `SignalInletRule::Pd`
    (libpd, pdlang: the inlet's scalar while no signal is connected, `src/d_ugen.c`, or the object's own method)
    or `SignalInletRule::Hvcc` (hvcc: the message dropped, kept as a control value, or refused); a negated
    `follows_pd()` became `== SignalInletRule::Hvcc`. Its askers: `lower/build.rs` `sigmeth_slot` and
    `sigmeth_clear_slot`, `lower/resolve.rs` `resolve_fanin` (a phase-driven `phasor~`'s frequency inlet),
    `fold_fanin`, `pd_log_tilde_inlets`, `pd_slop_inlets`, `lop_has_signal_cutoff`, `resolve_range` (the
    `let pd` binding), `resolve_math` (the `let x` choice), `resolve_complex_filter` and
    `tag_pd_scalar_rights` (a `max~` / `min~` right inlet taking messages reads Pd's scalar,
    `src/d_arithmetic.c`; a site written after the count, asked here from step 14a on), `lower/unit/ext.rs`
    `ext_unit_inlets`, `control/build_queue.rs` `bq_sig_cells` and `q_delread_target`, `control/desugar.rs`
    `drop_plain_inlet_messages_named` (2), `pd_drop_sig_into_float_inlets`, `pd_drop_sig_into_bus_receives`,
    `pd_filter_inlet_wrong`, `pd_lop_cutoff_scalar`, `pd_osc_freq_float`, `hv_reader_index`,
    `drop_plain_inlet_messages_hvcc` (4, one the `let ignored` choice), `spread_main_lists`, `insert_binop_vars`
    (4: the `let unit`, `let sigscalar` and `let per_canvas` bindings and an edge guard), `expand_clip_controls`
    (2, one the `let hi_default` choice) and `expand_clip_main_controls`, `control/msg.rs`
    `hv_biquad_drops_ctl_msg`, `control/qsim.rs` `phase_msg`, `send_hv_prim`, `send_sig_simple_filter`,
    `send_sig_delread` and `send_sig_raw_filter`, `control/sim.rs` `send_line_tilde`, `send_phasor` and
    `send_osc`, and `control/timed.rs` `timed_send` (a match guard).
13. **Message rules** (83). Built: `message_rules()` answers `MessageRules::Pd` (libpd, pdlang: Pd's message
    system, an empty symbol held, a bang into a list's inlet, `trigger`'s casts, `$` and `\;` in a message box,
    `pack` / `unpack` / `route` / `select` with symbols, the "no method" posts) or `MessageRules::Hvcc` (hvcc:
    hvcc's), in one step; a negated `follows_pd()` and a `follows_hvcc()` became `== MessageRules::Hvcc`, and a
    `let` binding or a `bool` argument (`expansion_mode`, `trigger_casts_mode`, `pd_empty_symbol`,
    `pd_empty_symbol_q`, `pd_list_float`, `substitute`) keeps its type. Its askers: `lower/unit/loadfix.rs`
    `fold_blocks`, `control/build_queue.rs` `bq_buses`, `control/desugar.rs` `symbol_led_msg_in`,
    `drop_extra_bus_words`, `lower_pd_msg_dollar0`, `lower_pd_dollar0_msgs` and `expand_values`,
    `control/msg.rs` `pd_list_float_box`, `parse_msg_tokens_pd` (3), `is_seq_msg_in`, `split_msg_in`,
    `pd_list_store_send_names` and `pd_list_store_sends_known`, `control/plan.rs` `bmc_node_checks` (`trigger`'s
    casts), `control/qsim.rs` `bang_only`, `float_only_src`, `float_only_deep`, `emit`, `emit_to` (3),
    `send_inner` (6), `send_msg_box` (5), `pd_dollar_posts`, `box_atoms`, `send_hv_prim` (3), `send_flow` (4),
    `binop`, `switchcase` (4) and `switch_at` (2), `control/queue_libs.rs` `expand_queue` (2, one inside a
    negated match guard), `control/sim.rs` `emit` (2), `pd_float_nomethod_class`, `list_msg` (2), `list_store`,
    `pd_value_method_s`, `prim` (10), `send_inner`, `send_pd_entry` (2), `send_msg_box` (6),
    `pd_box_float_badarg`, `send_del` and `pd_dollsym_send`, and `control/timed.rs` `pipe_arg_ms` (a match guard)
    and `timed_send`.
14. **Object model of a class** (125), in two steps by file: every file but five first, then those five
    (`control/classes.rs`, `control/qsim.rs`, `control/plan.rs`, `control/sim.rs`, `control/build_queue.rs`).

    14a. Built: `class_model()` answers `ClassModel::Pd` (libpd, pdlang: the class as vanilla Pd and its
    libraries define it) or `ClassModel::Hvcc` (hvcc: pd2hv's library, the classes only hvcc has), with no class
    argument (section 2.1); a negated `follows_pd()` and a `follows_hvcc()` became `== ClassModel::Hvcc`, a negated
    `follows_hvcc()` `== ClassModel::Pd`, and a `let` binding or a `bool` argument (`expansion_mode`) keeps its
    type. Its askers (49): `compile.rs` `build`, `lower/build.rs` `bgm_units` (the `let pd_queue` binding),
    `lower/resolve.rs` `resolve_fanin`, `fold_fanin`, `resolve_edge_class` (4: the `tabplay~`, `log~`, `slop~`
    and unit-class guards), `resolve_sig`, `resolve_real_filter` (`rpole~`) and `cyclone_un` (the bit-safe
    classes), `lower/unit/ext.rs` `lowered_class`, `control/desugar.rs` `else_knob_as_knob`, `else_knob_rename`
    (the `let hv` binding), `ctl_outlet_class`, `pd_log_noarg`, `desugar_gui_rewrites`, `desugar_gui_hvcc` (3: the
    `let pd` binding, a hvcc-only GUI class outside hvcc mode, the `let dial_names` choice) and
    `observable_values`, `control/desugar/dial.rs` `lower_pd_dials`, `control/desugar/extload.rs`
    `lower_ext_loadbang`, `control/desugar/iemmeth.rs` `lower_pd_iemgui_methods`, `control/desugar/sigset.rs`
    `pd_sig_bus_messages`, `control/desugar/trace.rs` `lower_pd_traces`, `control/ext_q.rs` `ext_numbers`,
    `ext_boxes`, `ext_clock_targets` and `else_box_refusal`, `control/host.rs` `msg_box_sends_in`,
    `control/msg.rs` `pd_placeholder_reason`, `control/params.rs` `q_vsnap_class` and `q_print_class`,
    `control/queue_libs.rs` `midi_sym_args` and `expand_queue` (9: the `let pd_metro` and `let pd_line` bindings,
    six match guards, `expansion_mode`'s argument), `control/samplerate.rs` `has_raw_samplerate`,
    `control/vline.rs` `q_vline_target` and `vline_shape_refusal`, `pdlang-driver/src/driver/mod.rs` `attempt`
    (the `let pd` binding) and `pdlang-driver/src/lib.rs` `diag_patch`. Of the family's count, `resolve_math`'s
    `rsqrt~` arm asks `kernels()` (step 9), and `lower/resolve.rs` `tag_pd_scalar_rights`, written after the
    count, asks step 12's question.

    14b. Built: the five files' 75 sites ask `class_model()` the same way. Its askers: `control/classes.rs` (28)
    `check_node_class` (25), `dropped_box`, `pd_creation_arg_why` and `hv_creation_arg_why`; `control/qsim.rs`
    (23) `send_inner` (14), `send_hv_prim` (2), `send_pd_value` (2), `send_flow`, `send_sig_probe`,
    `pd_float_inlet_route`, `pd_float_switch` and `is_pd_gui_var`; `control/plan.rs` (13) `bmc_classify_edge`
    (10), `bmc_node_checks` (2) and `bmc_class_refusal`; `control/sim.rs` (7) `print_only_nodes` (4), `prim` (2)
    and `list_msg`; `control/build_queue.rs` (4) `bq_text_shapes`, `bq_mkfn_domains`, `bq_probe_cells` and
    `q_bang_node`.

After step 14 the non-test code holds no `follows_pd()` / `follows_hvcc()` call outside the table
(`crates/pdlang-front/src/compat.rs`) and the tests, but for `pdtree.rs`'s `mode.follows_hvcc()` on a local parse
axis (section 3); the doc comments of `control/expand.rs` and `control/ops.rs` still name `compat.follows_pd()` as
what a `pd` argument means. The tests keep `CompatMode` values (section 3), which is what they should name.

## 5. Where the table lives

In O17's base module, `crates/pdlang-front/src/compat.rs`, not in `pdparse.rs`: `ModeRules` (one constant per mode,
`ModeRules::HVCC` / `LIBPD` / `PDLANG`, picked by `CompatMode::rules()`) sits beside `CompatMode`, `Precision`
(whose `single_in` asks `kernels()`), `Kernels`, `FasterKernel` (the kernel questions' answers), `TableModel`
(`table_model()`'s answer), `RouteRules` (`route_rules()`'s answer), `SignalInletRule`
(`signal_inlet_rule()`'s answer), `MessageRules` (`message_rules()`'s answer), `ClassModel` (`class_model()`'s
answer: the mode's object model, with no class argument, since each site's own guard names its class), `Deviation` and
`PDLANG_DEVIATIONS`; `pdparse` re-exports
`CompatMode` and `Precision`, so their `pdparse::` paths stay. The table is a question every layer asks (the front
end 4 sites, `control` most of them, `lower` the kernels), while `pdparse.rs` is the parser.
