# pdlang architecture: measured state, target and ranked refactor steps

This page evaluates the code against the research in `docs/RESEARCH-architecture.md` (cited as "R" and a section
number, e.g. R1.1) and ranks the refactor steps, which follow section 4 under the rules of R "Part 3" (repeated in
3.1). Today's module-by-module guide stays `docs/DESIGN-modules.md`; this page is the evaluation.

**Where the numbers come from.** The numbers and `file:line` pointers below are from earlier trees and may have
moved since; a pointer is not a current offset. Every number was measured on one earlier tree, **the first
measurement** ("part 2" below names it), unless it says otherwise: 1.3 and the later cells of 3.2 were taken again on
a later tree, **the re-measure**. Numbers part 1 (the research) measured and part 2 did not re-run are from the
research's own, older tree, which the text names as such. The work on the `value` object moved
`crates/pdlang-control/src/control/` by 525 lines between the research's tree and the first measurement's; where that
changed a ranking, the text says so.

## 1. The current architecture, measured

### 1.1 Module map and layering

On the first measurement's tree pdlang was one crate, library + binary: the library (`src/lib.rs`, every top-level module declared
`pub mod` at `src/lib.rs:21-30`) held the compiler; the binary (`src/main.rs`) added the internal `render-emit-*` /
`dev` commands and owned the public CLI module `crates/pdlang-driver/src/driver/` (cargo-modules reported
`crates/pdlang-driver/src/driver/mod.rs` as a library orphan for this reason). The table measures that tree; the
workspace crates are in the first bullet below.

| Layer | Modules | Files / lines (all .rs, tests incl.) | Uses (item edges, non-test) |
|---|---|---|---|
| front end | `pdlex`, `pdtree`, `pdparse`, `expr` | 1 / 1,266; 2 / 5,269; 1 / 1,732; 5 / 2,893 | `pdtree -> pdlex` 22, `pdtree -> pdparse` 16 |
| control | `control` (`crates/pdlang-control/src/control.rs` + 84 files) | 85 / 42,077 | `-> pdparse` 400, `-> expr` 6; `-> lower` 10 by full path (below) |
| lowering / codegen | `lower` (`crates/pdlang-codegen/src/lower.rs` + 80 files) | 81 / 54,075 | `-> pdparse` 138, `-> control` 84, `-> expr` 33 |
| mid-end, targets | `midend`, `lib` | 1 / 206; 1 / 396 | (LLVM only) |
| drivers | `src/main.rs`, `crates/pdlang-driver/src/driver/` | 1 / 674; 5 / 2,890 | the whole library |
| tables | `vanilla_classes` | 1 / 323 | - |

Measured on the first measurement's tree; edges are cargo-modules' item `uses` edges between top-level modules.

- **The top-level graph is acyclic**: 0 cycles between top-level modules (cargo-modules, the first measurement). The front end
  uses only itself. **`crates/pdlang-control/src/control.rs` + `crates/pdlang-control/src/control/` name no `lower` in
  non-test code**: the cyclone box-name predicates are in `crates/pdlang-control/src/cyclone_classes.rs` (plain name
  tables, no `lower` enum) and the `expr~` / `fexpr~` box checks in `crates/pdlang-front/src/expr/boxes.rs`;
  `tests/tools/check_layers.py` exits 0 with its `KNOWN` list empty, and the remaining `crate::lower` hits are all in
  `*_tests.rs`. The code is four workspace crates (O23): the front end `crates/pdlang-front` (no dependency, no LLVM);
  the control layer `crates/pdlang-control` (depends on `pdlang-front`, no `lower` / LLVM); the lowering / codegen
  layer `crates/pdlang-codegen` (`lower`, `midend`, `compile` and the target emitters; depends on `pdlang-front` and
  `pdlang-control`); and **the command-line driver `crates/pdlang-driver`** (lib `pdlang_driver`: the public
  clang-style CLI `crates/pdlang-driver/src/driver/` and the internal `render-emit-*` / `dev` commands in `src/lib.rs`,
  entry point `main_entry`; depends on the front, control and codegen crates and on inkwell). The root crate keeps
  only the lib re-exports, which keep the old paths (`expr`, `pdlex`, `pdparse`, `pdtree`, `control`,
  `cyclone_classes`, ...), and the thin `pdlang` binary (`src/main.rs`, forwarding to `pdlang_driver::main_entry`).
  `tests/tools/check_layers.py` scans the front end's files under `crates/pdlang-front/src/` and, for the control rule,
  `crates/pdlang-control/src/control.rs` + `control/`.
- **`inkwell` stays below the line**: on the first measurement's tree, in non-test code only `src/lib.rs`, `src/main.rs`,
  `crates/pdlang-codegen/src/midend.rs`, `crates/pdlang-driver/src/driver/mod.rs`,
  `crates/pdlang-driver/src/driver/header.rs` and `crates/pdlang-codegen/src/lower/` named it (and, from step 2,
  `crates/pdlang-codegen/src/compile.rs`); `crates/pdlang-control/src/control/` had it in 4 test files only. This is the
  R1.4 / R2.1 invariant "the front end and the control layer know nothing of LLVM", checked by
  `tests/tools/check_layers.py` (front end: no `lower`, `inkwell` or `crate::control`; non-test `control/`: no `lower`,
  no `inkwell`; its `KNOWN` list is empty), a leg of the quick gate (`ci/run.sh` `quick`).
- **Inside `control/` and `lower/` there was no layering to see** on the first measurement's tree. cargo-modules found one strongly
  connected component per family (26 and 17 modules; 23 and 15 without the re-exporting roots) and 358 two-way module
  pairs. The cause was the glob facade, not real cycles: 24 non-test files in `crates/pdlang-control/src/control/` and
  16 in `crates/pdlang-codegen/src/lower/` started with `use super::*;`, and the roots re-exported 22
  (`crates/pdlang-control/src/control.rs`) and 4 (`crates/pdlang-codegen/src/lower.rs`) children whole with
  `pub use x::*;`, so every file saw every sibling's items. O8 made every one of these imports explicit (3.2).
- **Visibility** on the first measurement's tree: 668 `pub` items, 8 `pub(crate)`, 547 `pub(super)`, 41 `pub(in ..)` in non-test code;
  `control` alone had 417 `pub`. Because `src/lib.rs` exported every module, all 668 were public API, and rustc's
  dead-code lint could not see an unused one (the dead `build_module_from_text`, 1.4, removed by O2). O13 narrowed it
  (3.2).

### 1.2 File sizes

On the first measurement's tree: 184 `.rs` files, 111,801 lines, 4.67 MB, 42,357 lines (38 %) in test files; 93,671
code lines by tokei. 26 files are over 45 KiB; the largest are `crates/pdlang-codegen/src/lower/tests.rs`
287.9 KiB / 7,532 lines (one test module), `crates/pdlang-front/src/pdtree.rs` 220.8 KiB / 4,990, `crates/pdlang-codegen/src/lower/queue_init.rs` 119.6 KiB /
3,091, `crates/pdlang-codegen/src/lower/build.rs` 118.7 KiB / 2,658, `crates/pdlang-codegen/src/lower/queue_gen.rs` 114.9 KiB / 2,398, `crates/pdlang-control/src/control/qsim.rs`
102.6 KiB / 2,302.

### 1.3 Complexity hot spots

**Taken at the re-measure.** The files are the 110 non-test `.rs` files under `crates/*/src/` and `src/` (not `tests.rs` / `*_tests.rs`, nor the
two `#[cfg(test)]` modules `lower/abi/test_proc.rs` and `lower/test_send.rs`; inline `#[cfg(test)]` modules inside a
file are counted, as part 2 did). rust-code-analysis-cli 0.0.25 (not in the image: built with the image's cargo into
the scratch dir, `ci/container.sh run env CARGO_TARGET_DIR=$SCRATCH_DIR/t_rca cargo install --locked
rust-code-analysis-cli --version 0.0.25 --root $SCRATCH_DIR/tools`, and run as `ci/container.sh run
$SCRATCH_DIR/tools/bin/rust-code-analysis-cli -m -O json -p <dir> -o <out>`), metrics
`cognitive.sum`, `cyclomatic.sum`, `loc.sloc`, "over" meaning strictly greater: **3,452 named functions; 227 over
cognitive complexity 25, 301 over cyclomatic 25, 247 over 100 source lines** (part 2: 3,885; 111 / 127 /
118). rca 0.0.25 also reports each closure as a function named `<anonymous>` (6,555; 5 / 3 / 3 over the bounds):
they are left out of every count here. clippy's own scoring (the image's clippy, `cargo clippy --workspace --lib
--bins -- -W clippy::cognitive_complexity -W clippy::too_many_lines`, default thresholds 25 and 100, fresh target dir):
**31 functions over `cognitive_complexity`, 195 over `too_many_lines`** (part 2: 21 / 96). The tree has grown since
part 2 (the non-test files hold 152,029 lines), so the counts rose although every split below lowered its function.

| Function | file:line (re-measure) | cog / cyc / lines (rca) | clippy cog / lines | Who changes it |
|---|---|---|---|---|
| `emit_block_loop` | `crates/pdlang-codegen/src/lower/abi.rs:382` | **715 / 398 / 2,373**; 394 / 191 / 1,384 at part 2 | 209 / 2,053 (part 2: 126 / 1,212) | block processing |
| `Sim::send_inner` | `crates/pdlang-control/src/control/sim.rs:2217` | **286 / 193 / 559** (not in part 2's table); 16 / 33 / 67 after its split (O27), 288 / 197 / 564 before it | 46 / 499; under both after its split | new objects |
| `lower_pd_iemgui_methods` | `crates/pdlang-control/src/control/desugar/iemmeth.rs:874` | **203 / 156 / 429** (new since part 2); 7 / 8 / 23 after its split (O27) | 47 / 400; under both after its split | new objects (GUI methods) |
| `eval_node` | `crates/pdlang-codegen/src/lower/eval.rs:26` | **200 / 233 / 1,795**; 2 / 26 / 73 after its split (O27), 200 / 234 / 1,798 before it; 97 / 145 / 1,204, 11 parameters at part 2 | 82 / 1,490 (part 2: 40 / 982); under both after its split | new objects (8 of 10) |
| `bq_host_targets` | `crates/pdlang-control/src/control/build_queue.rs:2229` | **195 / 85 / 301**; 22 / 10 / 53 at its split; 2 / 5 / 47 after its own split (O27) | 44 / 239 | new objects |
| `QMachine::walk` | `crates/pdlang-control/src/control/queue.rs:2281` | **194 / 162 / 580** (not in part 2's table); 5 / 20 / 44 after its split (O27) | 60 / 532; under both after its split | new objects |
| `QGen::stmts` | `crates/pdlang-codegen/src/lower/queue_gen.rs:915` | **166 / 168 / 1,809**; 3 / 24 / 45 after its split (O27), the same before it; 101 / 104 / 1,248 at part 2 | 55 / 1,677 (part 2: 35 / 1,166); under both after its split | new objects |
| `QSim::send_inner` | `crates/pdlang-control/src/control/qsim.rs:2615` | **93 / 112 / 222**; 36 / 54 / 98 after its split; 400 / 436 / 1,057 before it | under 25 / 195 | new objects (5 of 10) |
| `build_graph_module_inner` | `crates/pdlang-codegen/src/lower/build.rs:537` | **5 / 29 / 175**; 0 / 13 / 125 after its split; 375 / 417 / 2,383 before it | under 25 / 146 | new objects (6 of 10) |
| `resolve_edge` | `crates/pdlang-codegen/src/lower/resolve.rs:418` | **14 / 17 / 77**; 9 / 39 / 204 after its split; 389 / 492 / 1,722 before it | under both | new objects (4 of 10) |
| `build_queue_with` | `crates/pdlang-control/src/control/build_queue.rs:880` | **4 / 15 / 57**; 0 / 9 / 37 after its split; 448 / 317 / 1,153 before it | under both | new objects (4 of 10) |
| `DelayPlan::build_in` | `crates/pdlang-codegen/src/lower/delay.rs:1905` | **4 / 17 / 31**; 2 / 16 / 25 after its split; 195 / 165 / 518 before it | under both | new objects (5 of 10) |
| `ControlPlan::build_mode_core` | `crates/pdlang-control/src/control/plan.rs:916` | **1 / 10 / 53**; 1 / 10 / 49 after its split; 270 / 296 / 855 before it | under both | new objects (8 of 10) |

Bold: the re-measure (rca; in the clippy cells "under" = not flagged). The seven O7 functions stay split: none is back over clippy's
`cognitive_complexity`, but `QSim::send_inner` and `build_graph_module_inner` have grown past 100 lines again as new objects
added dispatcher arms. The new top of the list is the code no split has touched: `emit_block_loop` (about doubled
since part 2), `Sim::send_inner` (the static simulator's twin of the split `QSim::send_inner`, 1.5 D6-D9; split
since, its paragraph below),
`eval_node` (split since, its paragraph below), `QGen::stmts` and `QMachine::walk` (both split since, their paragraphs below), and two functions the split left as family functions and new objects then grew,
`bq_host_targets` (cog 22 -> 195) and `lower_pd_iemgui_methods` (both split since, their paragraphs below). Next on rca's list: `Sim::prim` 159,
`timing_bound_count_why` (`t4.rs`) 139, `pd_sigmeth_inlets` (`desugar.rs`) 136, `pdtree` `expand` 132.

"Who changes it": "new objects", a file the work adding vanilla objects edits; "x of 10", the number of the ten
merges up to the first measurement that changed the file. Per crate at the re-measure:
`pdlang-control` 1,674 functions, 125 over cognitive 25; `pdlang-codegen` 1,134 / 67; `pdlang-front` 375 / 27;
`pdlang-driver` 268 / 8 (part 2 per module: `control` 1,609 / 58, `lower` 1,421 / 31, `pdtree` 323 / 8). Files with
most functions over 25: `crates/pdlang-control/src/control/qsim.rs` 18, `crates/pdlang-control/src/control/desugar.rs`
17, `crates/pdlang-front/src/pdtree.rs` 12, then 8 each in `control/sim.rs`, `control/prims.rs`, `control/bounds.rs`,
`control/text.rs` and `crates/pdlang-codegen/src/lower/build.rs`. 125 `#[allow(clippy::too_many_arguments)]` lines in
the non-test files (part 2: 43).

The figures in the per-split paragraphs below are at each split's commit, and their `file:line` are pointers to the
function, not current offsets.

The hot spots are where each new object is added: an object's arm goes into `resolve_edge`, `eval_node`,
`QSim::send_inner` or `build_mode_core`, so they grow with every object (`QSim::send_inner` +45 lines for `value`).

`resolve_edge` (O7) is a dispatcher: the `*~` hv2ir deletes, then one `match` on the class in the old
arm order with every guard (`expr~` / `fexpr~` still call `sigexpr` there, the unknown-class error stays there), each
arm calling the family function that holds its old bodies. rca cog / cyc / lines of each (`resolve.rs`, same file):
`resolve_source` (`osc~` `phasor~` `line~` `adc~` `sig~` `noise~`) 86 / 116 / 396, `resolve_binop` (`*~` `+~` `-~`
`/~` `max~` `min~` `pow~`) 1 / 23 / 158, `resolve_table` (pd-mode `tabread~` `tabread4~` `tabosc4~` `tabplay~`) 29 /
39 / 150, `resolve_range` (`clip~` `wrap~`) 10 / 19 / 127, `resolve_simple_filter` (`lop~` `hip~` `bp~`) 35 / 54 /
217, `resolve_math` (`abs~` `exp~` `q8_sqrt~` `mtof~` `dbtopow~` `dbtorms~` `ftom~` `powtodb~` `rmstodb~`
`samphold~` `cos~` `sqrt~`) 39 / 53 / 242, `resolve_raw_filter` (`rpole~` `rzero~` `rzero_rev~` `biquad~` `cpole~`
`czero~` `czero_rev~` `vcf~`) 98 / 104 / 444 (1 / 6 / 23 after its own split, below), `resolve_receive_delay` (`r~` `receive~` `catch~` `delread~` `vd~`
`delread4~`) 33 / 32 / 135, `resolve_cyclone` (the cyclone binops, `bitnot~`, unary maths and trig) 53 / 47 / 206,
`resolve_sig_let` (a sub-patch `inlet~` / `outlet~`) 3 / 4 / 34. A new object's arm goes in its family's `match` and
gets one dispatcher line.

`QSim::send_inner` (O7) is a dispatcher too: its depth / empty-message checks, then one test per
object family in the old arm order (the `expr`, pd-mode `array` and `tabwrite` / `tabread` calls and the
`is_hv_prim` refusal stay in it), each calling the family function that holds the old arms unchanged; a family
re-tests its own arms in file order and ends in `unreachable!`. rca cog / cyc / lines of each (`qsim.rs`, same file):
`send_msg_box` (a message box) 24 / 18 / 52, `send_pd_value` (pd-mode `value` / `v`, `vcommon`) 20 / 22 / 57,
`send_hv_prim` (`__var` and the number classes, `__switchcase`, `__slice`, `__cast_b` / bang, `__unused_inlet`,
`__if`, `__delay`, `system`, `__floor` / `__ceil`, `__pack`, `__random`) 82 / 85 / 211, `send_pd_prim` (Pd's
`timer`, control `line`, `random`) 21 / 32 / 97, `send_hv_tabread` (`__tablen` / `__tabread`) 27 / 24 / 69,
`send_sig_simple_filter` (`bp~`, `lop~` / `hip~`) 18 / 26 / 80, `send_sig_table` (pd-mode `tabplay~`, `tabosc4~`'s
phase, `tabwrite~`) 21 / 50 / 95, `send_sig_raw_filter` (`biquad~`, `vcf~`'s q) 41 / 75 / 180, `send_sig_source`
(`line~`, an `osc~`'s phase, `sig~`, a k-rate `osc~`; called from three places, as its arms were) 28 / 21 / 79,
`send_sig_probe` (`threshold~`, `snapshot~`) 4 / 4 / 22, `send_arith` (control binops and unops) 34 / 21 / 62,
`send_flow` (`trigger`, `print`, `send`, and the last refusal) 70 / 56 / 150. A new object's arm goes in its family
and gets one dispatcher test.

`Sim::send_inner` (O27), the static simulator's twin, is split the same way: the dispatcher keeps the depth and
message-count refusals, the primitives (`Sim::prim`), the embedded `soundfiler read` and value-object tests, the
message box test and the timed path's `timed_send`, then one `match` on the class in the old arm order with every
guard (control `line` on the lifted build, the pd modes' static `trigger` and the last refusal stay in it), each arm
calling the function that holds its old body. Every statement keeps its order, so refusals are tried and ops
emitted in the old order. rca cog / cyc / lines of each (`sim.rs`, same file; the dispatcher 16 / 33 / 67, 288 /
197 / 564 before the split): `sim_depth_err` (the loop or depth refusal) 2 / 5 / 24, `send_pd_entry` (the pd modes'
checks before the primitives: a further inlet's method by name, a bang into a class with no bang method, a lifted
class's refusals, a symbol into a box not ready for one) 18 / 23 / 52, `send_embedded_read` (an embedded
`soundfiler read`) 2 / 5 / 23, `send_value_obj` (control `expr`, binops, unops, `float`, `bang`; it re-tests its
arms and ends in `unreachable!`) 7 / 8 / 35, `send_msg_box` (a message box) 24 / 27 / 71, `send_trigger` (`trigger`
off the pd modes' static schedule) 19 / 18 / 40, `send_bus` (`send`) 25 / 22 / 76 and its `send_garray_method` (a
table's `const`, `normalize` and other methods; its two outer tests are early returns) 23 / 20 / 52, `send_del` 15
/ 17 / 74, `send_line_tilde` 3 / 7 / 27, `send_phasor` 5 / 9 / 39, `send_sig` 13 / 18 / 48, `send_osc` 5 / 7 / 34,
`send_print` 6 / 7 / 33. None is over clippy's `cognitive_complexity` or `too_many_lines`, and none needs an
`allow`: each takes at most six arguments besides `self`, and one that would need more reads its node again. A new
object's arm goes in the dispatcher's `match` as one line calling its own function, or, for a value object, in
`send_value_obj` and the dispatcher's test.

`lower_pd_iemgui_methods` (O27, `desugar/iemmeth.rs`), the pd modes' lowering of the IEM GUIs' methods, is split
the same way: the dispatcher keeps the mode test, the node allocator and the loop over the GUIs, `gui_of` reads a
GUI's plan and body, and `lower_gui` either places the refusal node or rewrites each message box (`rewrite_msg`,
its parts by `kept_parts`, a box of posts only by `send_posts`) and sends the boxes still holding a method part
through `wire_route`, whose loop over the route's selectors calls `wire_sel`, one arm per method in the old order.
Every statement keeps its order, so new nodes take the same indices and edges are pushed in the same order. rca cog
/ cyc / lines of each (the dispatcher 7 / 8 / 23, 203 / 156 / 429 before the split): `gui_of` 4 / 11 / 32,
`lower_gui` 8 / 17 / 47, `rewrite_msg` 11 / 22 / 49, `kept_parts` 9 / 19 / 28, `send_posts` 5 / 8 / 24,
`wire_route` 16 / 25 / 82, `wire_sel` 5 / 14 / 40, `wire_post` 0 / 4 / 26, `wire_motion` 0 / 1 / 18, `wire_range`
1 / 2 / 28, `wire_nbx_log` 0 / 1 / 9, `wire_names` (`send` / `receive`) 15 / 13 / 44 and its `name_gates` 13 / 12
/ 40, `insert_gate` 2 / 5 / 11, `push_edge` 0 / 1 / 8. None is over clippy's `cognitive_complexity` or
`too_many_lines` and none needs an `allow`. A new method's wiring goes in `wire_sel`'s `match` (one line calling
its own function when it is more than a few edges), its rewrite of the message box in `kept_parts`.

`eval_node` (O27, `lower/eval.rs`), the per-sample lowering of a `Signal` tree, is split the same way: the
dispatcher keeps its signature (its callers in `abi.rs` and `unit/region.rs` are unchanged), the memo lookup, one
`match` on the variant that calls the variant's family function, and the memo store. The arguments it passes down
unchanged travel as `EvalCx`, which each family function unpacks into the old names, so every arm's body, its
guards (`/~`'s scalar class, a pd `vd~`, libpd's `cos~` table) and its recursive `eval_node` calls are as they were.
Each family function holds its arms in the old order and ends in `unreachable!`; an arm's early `return` (pd `lop~`,
`hip~`, `noise~`, `osc~` / `phasor~` of a signal, `rpole~`) has already stored its value, and the dispatcher's store
of the same value changes nothing. rca cog / cyc / lines of each (the dispatcher 2 / 26 / 73, 200 / 234 / 1,798
before the split): `eval_sources` (`osc~`, `phasor~`, `sig~`) 3 / 6 / 54, `eval_arith` (`*~`, `+~`, `-~`) 7 / 11 /
81, `eval_div` 9 / 10 / 88, `eval_minmax_cmp` (hvcc's `max~` / `min~`, compares, bitwise) 15 / 23 / 115,
`eval_pow_log` (pd `max~` / `min~`, `pow~`, `log~`, the inner floor) 14 / 19 / 116, `eval_rpole` (`lop~`) 14 / 10
/ 89 and its `rpole_prefix` (the value-name prefix and the kinds lowered elsewhere) 1 / 12 / 45, `eval_hip` 12 /
12 / 88, `eval_noise` 5 / 5 / 75, `eval_biquad` (`bp~`, `biquad~`) 14 / 11 / 96, `eval_seeded` (the pre-seeded
nodes, vcf~'s cells) 4 / 7 / 40, `eval_osc_sig` 6 / 6 / 111, `eval_phasor_sig` 3 / 4 / 74, `eval_samphold` 3 / 5 /
79, `eval_vd` 1 / 6 / 124, `eval_var_fma` (a unit's state read and output, `fma`) 5 / 11 / 75, `eval_clip` 15 / 14 /
87, `eval_expr` (unary objects, `expr~`, `fexpr~`) 11 / 16 / 100, `eval_tab` (`tabread~` and kin, `tabosc4~`,
`tabplay~`) 12 / 19 / 107, `eval_tab_recv` 6 / 7 / 70, `eval_gate` 7 / 9 / 77, `eval_sqrt` (`atan2~`, the square
roots) 1 / 6 / 90, `eval_rpole_sig` 11 / 9 / 87, `eval_rzero_sig` 8 / 9 / 55, `eval_cfilt` (the complex filters)
11 / 17 / 93 and its per-kind `cfilt_pd_slop` 1 / 4 / 49, `cfilt_pd_cfilt` (Pd's `cpole~` / `czero~`) 6 / 7 / 59,
`cfilt_cpole` 2 / 8 / 43, `cfilt_czero` 2 / 5 / 64, which take the sample's operands as `CFiltIn`. None is over
clippy's `cognitive_complexity` or `too_many_lines`, and none adds an `allow` (the dispatcher keeps its
`too_many_arguments`). A new signal object's arm goes in its family function and the dispatcher's `match` names its
variant.

`QMachine::walk` (O27, `control/queue.rs`), the run-time queue's reference machine that the unit tests run against
the JIT, is split the same way: the dispatcher keeps its signature (the tests call it directly), the loop over the
body with its pending-`Recur` return, and one `match` on the statement in the old arm order, each arm calling its
family's function; the guard that sends `line~`'s two statements to the pd modes' arms before hvcc's stays in the
dispatcher, and a `Let` stores the value its family function returns. Each family function holds its arms in the
old order and ends in `unreachable!` (one that runs a single statement binds it with `let ... else`); a capped
delay pool's drop, a `continue` of the old loop, is a `return` from `walk_sched`, as nothing followed the `match`.
rca cog / cyc / lines of each (the dispatcher 5 / 20 / 44, 194 / 162 / 580 before the split): `let_value` (loads,
arithmetic, random draws, the control `line`'s readers, `expr`) 4 / 22 / 54, `let_cells` (Pd's table index, the cell and table readers, `array
quantile` / `random`) 1 / 12 / 56, `let_clock` (`timer`, `vsnapshot~`) 5 / 8 / 30, `walk_cells` (the cell stores,
the `osc~` increment, a run-time table's point, fill and normalize) 1 / 10 / 37, `walk_pd_line` (the pd modes'
control `line`) 15 / 15 / 57, `walk_pd_clock` (`vline~`, a `timer`'s start) 16 / 15 / 43, `walk_pd_line_tilde` 10
/ 11 / 31, `walk_hv_line` (hvcc's `line~`) 10 / 8 / 37, `walk_branch` (`If`, `Call`) 9 / 10 / 25, `walk_trace`
(`print`, the host send) 12 / 14 / 40, `walk_sched` 16 / 19 / 67, `walk_delay` (clear, flush, the time in ms or
samples) 13 / 11 / 42, `walk_loop` (`Loop`, `Recur`) 8 / 10 / 33, `walk_reentrant` (`Reentrant`, `CallSelf`) 5 / 7
/ 36, `walk_ext` (a C external's method) 12 / 11 / 43. None is over clippy's `cognitive_complexity` or
`too_many_lines`, and none adds an `allow`. A new statement's arm goes in its family function and the dispatcher's
`match` names its variant.

`QGen::stmts` (O27, `lower/queue_gen.rs`), the run-time queue's statement lowering to LLVM IR (`lower/queue_gen.rs`
97.5 % line coverage at the re-measure, section 4), is split the same way: the dispatcher keeps its signature (the queue's
target, procedure and re-entrant bodies call it, and the families that hold a body call it back), the loop over the
body with its no-statement-after-a-`Recur` assert, and one `match` on the statement in the old arm order, each arm
calling its family's function; the guard that sends `line~`'s two statements to the pd modes' arms before hvcc's
stays in the dispatcher, and a `Let` inserts the value `let_value` returns, which delegates the other readers to their
family's `let_*` function. Each family function holds its arms in the old order and ends in `unreachable!` (it builds
the types it uses from the module's context; the body's locals `loc` are passed in); a pd-mode delay's clear or flush,
a `continue` of the old loop, is a `return` from `stmt_clear_flush`, as nothing followed the `match`. Three arms over
clippy's 100 lines alone keep their head and hand their tail to a function of their own, the arm's code unchanged:
`Sched` its message node (`sched_node`), `vline~`'s float its overflow post (`pd_vline_post`), the pd modes' `line~`
float pdlang mode's mid-tick ramp (`pd_line_mid`). rca cog / cyc / lines of each (the dispatcher 3 / 24 / 45, 166 /
168 / 1,809 before the split): `let_value` (loads, arithmetic, hvcc's `random`) 4 / 17 / 105, `let_line_expr` (the
pd modes' control `line` readers, `expr`) 1 / 9 / 70, `let_clock` (`timer`, `vsnapshot~`) 4 / 7 / 75, `let_pd_rand`
(Pd's `random`) 1 / 3 / 71, `let_tab` (a table's point, Pd's table index, a cell's point or range) 1 / 6 / 66,
`let_cells_l` (a `-resize` table's readers, `array quantile` / `random`'s walk) 1 / 7 / 64, `let_tab4` (`array
random`'s draw, `tabread4`) 4 / 8 / 69, `stmt_store` (the cell stores, a run-time table's point, fill and normalize)
5 / 12 / 69, `stmt_if` 7 / 8 / 69, `stmt_print` 14 / 15 / 84, `stmt_host_send` 4 / 8 / 78, `stmt_sched` 13 / 8 / 97
and its `sched_node` 6 / 7 / 76, `stmt_clear_flush` 11 / 11 / 70, `stmt_set_ms` 3 / 8 / 80, `stmt_set_samples` 3 /
7 / 79, `stmt_set_inc` (hvcc's `phasor~` increment, a cell's bits) 10 / 10 / 79, `stmt_phase` (Pd's `random` seed,
hvcc's `phasor~` phase) 1 / 4 / 95, `stmt_pd_line` (the pd modes' control `line`) 3 / 9 / 91, `stmt_pd_vline` 6 / 7
/ 66 and its `pd_vline_post` 0 / 2 / 43, `stmt_pd_timer_set` 1 / 3 / 22, `stmt_pd_line_set` 11 / 12 / 82 and its
`pd_line_mid` 0 / 2 / 79, `stmt_pd_line_stop` 5 / 7 / 55, `stmt_hv_line` (hvcc's `line~`) 3 / 6 / 78,
`stmt_call_loop` (`Call`, `Loop`) 7 / 9 / 62, `stmt_reentrant` (a C external's method, `Reentrant`, `CallSelf`) 5 /
8 / 70, `stmt_recur` 3 / 5 / 30 (rca's lines count comments; clippy's count, without them, is under 100 for each).
None is over clippy's `cognitive_complexity` or `too_many_lines`, and none adds an `allow`. A new statement's arm
goes in its family function and the dispatcher's `match` names its variant.

`build_queue_with` (O7) is the sequence of its phases, each a function in the same file in the order
it runs (it is one long sequence, not one match, so the split is by phase; every statement keeps its order within
its phase, so refusals are tried and cells, targets and tables allocated in the old order). Shared state goes through
`BqGraph` (the expanded patch, its meta / origin, the edge index), `BqBuses` and `BqCtx` (everything the two passes
start from). rca cog / cyc / lines of each (`build_queue.rs`, same file): the phases before the generation
`bq_prechecks` (metro periods, number / symbol atoms) 18 / 11 / 21, `bq_graph` (the expansion, edge index) 1 / 4 / 22,
`bq_buses` (sends, buses in delivery order, senders) 18 / 19 / 58, `bq_host_recvs` (MIDI, extern, plain and sent
host receivers) 18 / 18 / 70, `bq_recv_refusals` 18 / 13 / 29, `bq_stateful` (stateful binops, `pd_f1`) 8 / 20 / 42,
`bq_delays` (`__delay`s, pd `pipe`s) 13 / 13 / 48, `bq_inits` (init order) 15 / 23 / 48, `bq_tables` (random seeds,
tables, `array` specs, `mtab_init`) 5 / 10 / 38; the generation `bq_passes` (the two passes and `share_plan`) 4 / 5 /
24, `bq_sim` 2 / 2 / 90, `bq_pass` (one pass, calling the rest in order) 0 / 10 / 14, its cells by family
`bq_table_cells` (`tabwrite~` `tabplay~` `tabosc4~`) 9 / 7 / 30, `bq_sig_cells` (`line~`, an `osc~`'s phase, `sig~`,
k-rate `osc~` / `phasor~`) 19 / 12 / 58, `bq_filter_cells` (`bp~`, `lop~` / `hip~`) 22 / 17 / 56, `bq_coef_cells`
(`vcf~`, `biquad~`) 15 / 11 / 45, `bq_probe_cells` (`snapshot~`, `threshold~`, `tabplay~` done) 5 / 12 / 44, and its
targets `bq_init_target` 1 / 3 / 12, `bq_host_targets` (below), `bq_env_targets` 11 / 10 / 48,
`bq_snap_targets` 3 / 4 / 33, `bq_thr_targets` 3 / 5 / 36, `bq_tabpd_targets` 3 / 4 / 28, `bq_delay_bodies` 6 / 8 /
34; the plan `bq_finish` (flush refusal) 7 / 9 / 53, `bq_ext_cells` 24 / 21 / 65, `bq_delay_bounds` (the bound fixed
point, slots) 65 / 44 / 147, `bq_timing_bound` (the timing-rule ladder) 16 / 16 / 49, `bq_plan` 2 / 18 / 95.
`bq_host_targets` (22 / 10 / 53 at this split, 195 / 85 / 301 once the host message kinds had grown its arms) is
split in its turn (O27) as the loop over the host receivers, 2 / 5 / 47, each receiver's target built in the old
order by `bq_host_target` 5 / 7 / 50 (shared state in `HostCfg`, `HostRecv`, `HostArms`): its arms per count
`bq_host_count_arms` (floats, the `@hv_event` bang) 11 / 9 / 32, the optional arms in build order `bq_host_opts` (the
bang, hvcc mode's typed element lists) 14 / 14 / 38 and `bq_host_pd_opts` (`symbol S`, selectors, a symbol after the
first atom) 22 / 13 / 39, each tried on a copy of the sim by `bq_host_opt_arm` 6 / 16 / 25 through
`bq_host_list_arm` 2 / 6 / 12, `bq_host_bang_arm` 3 / 5 / 13 and `bq_host_sel_arm` 6 / 7 / 28, then past 4 atoms the
selector groups `bq_host_wide_arms` 7 / 6 / 27, and the dispatch on the header `bq_host_chain` 2 / 6 / 21 with its
`flat` groups `bq_host_flat_tail` 6 / 4 / 19. A new queue object's cells go in its family's cells function, its
targets beside the other target functions, a new timing rule in `bq_timing_bound`, a new host message kind in
`bq_host_opts` / `bq_host_pd_opts` with its arm builder beside `bq_host_sel_arm`.

`build_graph_module_inner` (O7) is the sequence of its phases too, each a function in the same file
in the order it runs (split in place as `build_queue_with`: every statement keeps its order within its phase, so
refusals are tried and slots, globals and instructions emitted in the old order). Shared state goes through
`BgmIr` (the module, builder, state allocator, `sr`, the scalar types), the resolved-signal structs `BgmFb`, `BgmSc`,
`BgmTabs`, `BgmSigs` and `BgmDel`, `BgmOscSteps` and `BgmFilt` (what the filter families read). rca cog / cyc /
lines of each (`build.rs`, same file): before the module `bgm_plan_prints` 1 / 13 / 20 (1 / 15 / 22 by rca 0.0.25
at the re-measure), `bgm_dac` (non-finite args, the dac~ lookup) 0 / 3 / 5, `bgm_plans` (tabosc4~
pre-queue refusals, control plan and warnings, s~ / r~ plan) 21 / 17 / 80 (23 / 18 / 89 at the re-measure), `bgm_roots` (the output channels, several dac~s, root `switch~`) 27 / 30 / 114, `bgm_feedback`
(s~ vars, block rings, delay writers until none grows) 12 / 16 / 104, `bgm_sc_input` (the old `sc_input` closure)
12 / 18 / 104, `bgm_sigctl` (`snapshot~`, `threshold~`, queue `env~` / `snapshot~`) 6 / 27 / 116,
`bgm_pd_sigctl_order` 7 / 22 / 63, `bgm_tabs` (pd `threshold~`, `tabwrite~`, `tabplay~` done) 17 / 26 / 115, `bgm_fma`
(the fma rewrite, delay capacities) 6 / 39 / 137, `bgm_noise_inits` 11 / 20 / 76; then `bgm_entry` (the init
function) 1 / 3 / 51, `bgm_osc_steps` 19 / 29 / 112, `bgm_osc_slots` 21 / 25 / 111, `bgm_filters` (the shared prefix,
one dispatcher line per family) 10 / 13 / 103 and its families `bgm_filt_hv` (`lop~` `hip~` `bp~`) 1 / 7 / 185,
`bgm_filt_user` (`rpole~` `rzero~` `rzero_rev~` signal forms, `biquad~`, Pd's `rpole~` / `cpole~`, `cpole~` /
`czero~` / `czero_rev~`, `vcf~`) 10 / 20 / 222, `bgm_filt_pd` (Pd's `lop~` / `hip~`, `vcf~`, `samphold~`) 15 / 9 /
155, `bgm_filt_tab` (`fexpr~`, `tabosc4~`, `tabplay~`, the `tabwrite~` tables) 8 / 16 / 211, `bgm_state_slots`
(noise~, s~ vars) 2 / 7 / 53, `bgm_blk_rings` 6 / 5 / 59, `bgm_delay_lines` 21 / 14 / 197, `bgm_vd_tables` 24 / 17 /
98, `bgm_ctl_rt` 3 / 4 / 42, `bgm_queue_cells` (the queue's initial filter cells and words) 33 / 21 / 95,
`bgm_ctl_tables` 12 / 14 / 56, `bgm_finish` (ctx process or the render block loop) 1 / 3 / 161. A new filter's init
goes in its family's `match` and gets one dispatcher pattern.

`DelayPlan::build_in` (O7) is the sequence of its phases, each an associated function of `DelayPlan`
in `delay.rs`, split in place the same way (every refusal is tried in the old order; `build`'s `force_hv` retry is
unchanged). rca cog / cyc / lines: `build_in` 2 / 16 / 25 (195 / 165 / 518 before the split), `build_hv_mode` 17 / 23 / 61 with
`build_hv_root_vars` (the `s~` input-chain refusal) 14 / 12 / 30, `build_writers` (delwrite~ tables) 14 / 17
/ 82 with `build_writer_edges` 6 / 5 / 19, `build_delreads` (pd-mode tables, delread~ readers) 20 / 23 / 70 with
`build_delread_edges` 9 / 7 / 21, `build_bare` 8 / 6 / 29, `build_vds` (vd~ / delread4~) 21 / 18 / 57 with
`build_vd_bare` (a bare `table del-<name>`) 9 / 17 / 60, `build_unread` 4 / 6 / 14, `build_ancestors` (the old
closure) 6 / 5 / 14, `build_hv_order` (hvcc's per-graph order) 7 / 22 / 52, `build_reader_order` 10 / 5 / 26,
`build_vd_order` 12 / 12 / 46.

`resolve_raw_filter` (O7) is a dispatcher: one `match` on the class, each arm calling the function
that holds its old body unchanged (same file, after the dispatcher). rca cog / cyc / lines: `resolve_raw_filter` 1 / 6
/ 23 (98 / 104 / 444 before the split), `resolve_real_filter` (`rpole~` `rzero~` `rzero_rev~`) 16 / 29 / 115, `resolve_biquad` 7
/ 11 / 65, `resolve_complex_filter` (`cpole~` `czero~` `czero_rev~`) 22 / 30 / 126, `resolve_vcf` 19 / 32 / 156.

`resolve_source` (O7) is a dispatcher the same way, one function per source class. rca cog / cyc /
lines: `resolve_source` 1 / 9 / 19 (86 / 116 / 396 before the split), `resolve_osc` 19 / 37 / 122, `resolve_phasor` 25 / 39 /
133, `resolve_line` 2 / 3 / 20, `resolve_adc` 2 / 8 / 33, `resolve_sig` 7 / 20 / 61, `resolve_noise` 2 / 6 / 38.

`ControlPlan::build_mode_core` (O7) is the sequence of its phases, each a function in the same file
in the order it runs (like `build_queue_with` / `build_graph_module_inner`): `bmc_prescan` (the engagement gate, the
class refusals and the value-object expansion, on the original patch; it returns the expanded patch in `BmcPre`),
then `bmc_edges`, `bmc_loadbangs`, `bmc_node_checks`, `bmc_buses`, `bmc_seq_checks`, `bmc_binop_sigctl`,
`bmc_assemble`. Loop bodies that used `continue` are helpers whose `continue` is a `return Ok(())`:
`bmc_class_refusal` (with `bmc_recv_refusal`), `bmc_classify_edge`, `bmc_sigctl_plan`, `bmc_dispatches`,
`bmc_osc_sigs`. Every refusal literal, check order and HostLess update is unchanged. rca cog / cyc / lines:
`build_mode_core` 1 / 10 / 49 (270 / 296 / 855 before the split), largest new function `bmc_classify_edge` 46 / 42 / 152
(the irreducible section-5 edge chain), `bmc_class_refusal` 25 / 33 / 91, the rest under 25.

### 1.4 Mode branching

127 mode checks in 24 non-test files on the first measurement's tree: `.follows_pd()` 98, `CompatMode::` 13, `.deviates(` 6,
`compat ==` / `!=` 7 (6 on `crates/pdlang-front/src/pdtree.rs`'s own parser axis), `match` on a compat value 6; another 616 in tests
(95 `follows_pd()` on the research's tree). Per module: `control` 73, `lower`
36, `pdtree` 10, `pdparse` 7, `driver` 2, `main` 2. Most per file: `crates/pdlang-control/src/control/build_queue.rs` 17,
`crates/pdlang-codegen/src/lower/resolve.rs` 16, `crates/pdlang-control/src/control/plan.rs` 13, `crates/pdlang-front/src/pdtree.rs` 10, `crates/pdlang-control/src/control/params.rs` 8,
`crates/pdlang-control/src/control/qsim.rs` 8.

The pdlang-mode deviations are already one table (`PDLANG_DEVIATIONS`, `crates/pdlang-front/src/pdparse.rs:242`, queried by
`CompatMode::deviates` at `crates/pdlang-front/src/pdparse.rs:276`); `CompatMode` itself is at `crates/pdlang-front/src/pdparse.rs:199`, inside the parser
(the line numbers of that measurement; all three are now in `crates/pdlang-front/src/compat.rs`, O17).
Read from the grep lines, the `follows_pd()` sites fall into a few families: an object the pd modes lower and hvcc mode
refuses or rewrites (`crates/pdlang-codegen/src/lower/resolve.rs` match guards such as the `tabread~` / `tabread4~` arm at
`crates/pdlang-codegen/src/lower/resolve.rs:700`, `crates/pdlang-control/src/control/classes.rs:664-695`), Pd's kernel vs hvcc's
(`crates/pdlang-codegen/src/lower/build.rs:1564` biquad coefficients, `:1033` noise), and Pd's message / clock rules
(`crates/pdlang-control/src/control/sim.rs:287` and `crates/pdlang-control/src/control/qsim.rs:1551` both call `pd_unop(op, ...follows_pd())`; `crates/pdlang-control/src/control/plan.rs:1268`
Pd ticks; `crates/pdlang-control/src/control/timed.rs`). This grouping was a reading, not a count.

At the re-measure (non-test files, `git grep -c` lines summed): `.follows_pd()` 517 in 49 files, `.follows_hvcc()` 19 in
12, `.deviates(` 27 in 8, `CompatMode::` 163 in 16 (219 occurrences), 726 sites on 708 lines. Each is classified by the
question it asks in `docs/DESIGN-mode-rules.md`: 539 ask the mode a question, in 14 families (the object model of a class
125, message rules 83, a message into a signal object's inlet 43, the control route 42, arrays and tables 40, the DSP
kernel 35, the host interface 34, the clock 32, the DSP graph's shape 32, the order of evaluation 25, refusal text 17,
control arithmetic 14, the expr dialect 13, atom reading 4); 187 are no mode question (160 of them test code in
`#[cfg(test)]` modules of non-test files, which is most of `CompatMode::`'s count).

### 1.5 Duplicated logic

Each instance with its sites on the first measurement's tree.

- **D1, the front-end rewrite chain, written three times** on the first measurement's tree. Ten rewrites in the same order:
  `else_knob_as_knob`, `lower_hv_init`, `drop_cyclone_bitwise_messages`, `drop_plain_inlet_messages`,
  `insert_cyclone_cmp_vars`, `expand_clip_controls`, `expand_lop_controls`, `insert_binop_vars`,
  `tabosc_scalar_inlets`, `desugar_gui`. In `build_graph_module` (`crates/pdlang-codegen/src/lower/build.rs:248`; the chain at
  `crates/pdlang-codegen/src/lower/build.rs:264-296`, with three checks after `lower_hv_init` and two warning loops that `eprintln!` at
  `:278` and `:284`), in `queue_diag` (`crates/pdlang-codegen/src/lower/signal.rs:570`; chain `:571-580`) and `queue_census`
  (`crates/pdlang-codegen/src/lower/signal.rs:599`; chain `:600-612`). Part 1 counted 7
  rewrites with 3 call sites each (R1.1); `else_knob_as_knob`, `lower_hv_init` and `drop_plain_inlet_messages` make
  10. Marker node indices ride on the chain's output (R "Candidates"), so the three copies had to stay
  identical by hand; `queue_diag` / `queue_census` feed `pdlang dev queue-diag` (`src/main.rs:203-209`), which
  `tests/tools/plib/plib_report.py` reads and irdiff does not cover. `ControlPlan::build` then runs `lower_hv_init` a
  second time on the rewritten patch (`crates/pdlang-control/src/control/plan.rs:94`) (D1c).
  **One copy (O5)**: `front_end_passes` (`crates/pdlang-codegen/src/lower/build.rs`) holds the chain, eleven
  rewrites with `switch::lower_switches` after `else_knob_as_knob`, and all three callers run it. The graph walk's
  three checks are its `checks` argument (`graph_checks`, run between `lower_hv_init` and the first message-edge
  drop; the queue reports pass `no_checks`), and the two warning outputs a `warn` callback (the graph walk prints,
  the queue reports drop). D1c measured (`lower_hv_init_is_idempotent_on_corpus`,
  `crates/pdlang-codegen/src/lower/passes_tests.rs`; every corpus.txt row and probe, three modes): `lower_hv_init` of
  its own output is always a no-op, but of the pass list's output it is not on one probe,
  `crates/pdlang-codegen/testdata/init/ctl/p85_hv15.pd` in libpd and pdlang mode: `desugar_gui` turns the message
  box's `; __hv_init bang` into an `s` the first run never saw, and the re-run in `ControlPlan::build` is what refuses
  the patch (`control: \`s\` (node 5): a send to \`__hv_init\` ...`, rc 15; hvcc mode accepts it). So the re-run is
  load-bearing and stays, as its comment in `crates/pdlang-control/src/control/plan.rs` says.
- **D1b, the control plan built inside lowering**: `ControlPlan::build` at `crates/pdlang-codegen/src/lower/build.rs:362` (only to
  pick the error of a `dac~`-less patch) and `:389`.
- **D2, the driver sequence, written twice**: load `pdtree::load_patch_file_mode` (`src/main.rs:187`, `:309`;
  `crates/pdlang-driver/src/driver/mod.rs:259`) -> build `build_ctx_module_from_graph_opts` / `build_module_from_graph_opts`
  (`src/main.rs:330-332`; `crates/pdlang-driver/src/driver/mod.rs:447`) -> verify -> emit `emit_native_object_opt` /
  `emit_object_for_triple_opt` / `emit_arm_object_opt` (`src/main.rs:349-353`; `crates/pdlang-driver/src/driver/mod.rs:579-588`). Each half
  maps failures its own way (exit codes 10-15 and `== ... ==` lines in `src/main.rs`; `Diagnostic`s in the driver), and
  only the driver runs `midend::run` itself (`crates/pdlang-driver/src/driver/mod.rs:220`).
  **Closed by step 2 (O4)**: load -> build -> verify is one function, `pdlang::compile::build`
  (`crates/pdlang-codegen/src/compile.rs:76`), and the object emit one, `compile::emit_object` (`crates/pdlang-codegen/src/compile.rs:104`); `render_emit_mul`
  (`src/main.rs:314`, `:338`) and the driver's `compile` (`crates/pdlang-driver/src/driver/mod.rs:454`, `:588`) call both. `build` prints
  nothing: it returns a `compile::Failure` naming the stage (load, the caller's check, lowering, verify), and each
  caller maps it to its own messages and exit codes. The caller's check runs between the load and the
  build (`render-emit-*` prints the parse dump there, the driver refuses unknown classes and signal-into-control
  connections there). The emit stays a second call because both callers do their own work after the verify (the
  `== graph-walk module verified OK ==` line; the driver's destination checks and header). The driver's assembly,
  bitcode and textual-IR outputs keep its own target set-up and `midend::run` call (`stamp`, `crates/pdlang-driver/src/driver/mod.rs:189`,
  `:219`): it stamps the module's triple and data layout at every level, where the native object path does so only
  above -O0, so merging the two would change the `-O0` `.ll` of `render-emit-mul`. `pdlang dev param-info`
  calls `pdtree::load_patch_file_mode` itself (`src/main.rs:175`): it only loads.
- **D3, Pd's `x_acoustics` written three times**: compile time `control::pd_acoustic` (`crates/pdlang-control/src/control/ops.rs:695`),
  signal IR `pd_acoustic_f32` (`crates/pdlang-codegen/src/lower/kernels.rs:1812`), queue IR `QGen::pd_acoustic`
  (`crates/pdlang-codegen/src/lower/queue_gen.rs:2329`). The two IR forms build the same instructions but name the values differently
  (`"pdsa_s"`, `"pdsa_c"`, ... vs `"pdacs"`, `"pdaclt"`, ...) and take the libm name differently (`op.intrinsic()` at
  `crates/pdlang-codegen/src/lower/kernels.rs:1836`, string literals at `crates/pdlang-codegen/src/lower/queue_gen.rs:2349`), so merging them changes the IR
  text of every patch with a pd-mode acoustic op (value names only; objects unchanged), which part 3's "irdiff
  identical" rule forbids as written.
- **D4, record splitting written twice**: `strip_width` / `split_records` in `crates/pdlang-front/src/pdparse.rs:411`, `:426` (used by
  `parse_patch`, `crates/pdlang-front/src/pdparse.rs:826`, `:835`, `:840`, `:1041-1042`) and byte-identical copies in `crates/pdlang-front/src/pdtree.rs:1718`, `:1729` (`mod legacy`,
  "moved from `pdparse.rs` unchanged"). `crates/pdlang-front/src/pdlex.rs:383`, `:402` have the same names on tokens (a different job).
  One copy since O3: `mod legacy` imports `crate::pdparse::{split_records, strip_width}`.
- **D5, one name for two functions**: `pub fn queue_census` at `crates/pdlang-codegen/src/lower/signal.rs:599` (the chain + the census)
  and at `crates/pdlang-control/src/control/params.rs:1179` (the census); both are reachable as `pdlang::lower::` / `pdlang::control::`.
  **Two names since O22**: lower's is `queue_refusal_census` (`pdlang dev queue-diag --all`, unchanged).
- **D6-D9, model twins, by design**: the compile-time reference and the IR emitter of the same run-time behaviour,
  e.g. `x86_cvtt` (`crates/pdlang-control/src/control/ops.rs:106`, `crates/pdlang-codegen/src/lower/queue_gen.rs:2192`), the line cells `pl_value` / `pl_since`
  (`crates/pdlang-control/src/control/queue.rs:966`, `:982`; `crates/pdlang-codegen/src/lower/queue_gen.rs:543`, `:581`). The reference machine (`QMachine`) is
  how the queue IR is tested (JIT = reference), so these pairs stay; they are listed because each new run-time object
  needs both halves. Two control simulators also share message semantics: the static `Sim` and the queue builder
  `QSim` each have `send_inner` (`crates/pdlang-control/src/control/sim.rs:1228`, `crates/pdlang-control/src/control/qsim.rs:681`), `pd_unop` calls and a `snapshot~`
  handler `pd_snap_msg` (`crates/pdlang-control/src/control/timed.rs:751`, `crates/pdlang-control/src/control/qsim.rs:424`).

### 1.6 Errors and diagnostics

At the first measurement (the paragraph below; re-measured on the tree of 2026-12-14 in `docs/DESIGN-diagnostics.md`
section 1, with its commands: 855 non-test `-> Result<_, String>` return types, control 603, codegen 211, driver 33,
front 8; the driver reads the lowering's text at `diag.rs`' `lowering_at` / `from_lowering_queue`, `codes.rs`' 39
rules of 249 fragments and `mod.rs`, the layers their own refusals' text at 26 sites; the library prints no warning
itself, every one goes through `warn::emit`): 196 non-test fn signatures return `Result<_, String>` (`control` 123, `lower` 54, `driver` 6, `lib` 6, `main` 4,
others 1 each) and 39 more in tests, 235 in all. Typed errors exist at the edges only
(`ParseError`, `LoadError`, `ExprError`, `UsageError`, `Vec<Diagnostic>`), and four signatures use `()` as the error. 19
non-test sites test an error's text; the driver turns a lowering `String` back into a
code and a position by parsing it (`crates/pdlang-driver/src/driver/diag.rs:257` `from_lowering`: strips `control: ` at `:261`, finds
`is driven by` at `:267`, `node ` at `:226`, `:241`). The library prints 5 warnings
itself (`eprintln!` at `crates/pdlang-codegen/src/lower/build.rs:137`, `:278`, `:284`, `:394`, `:423`) instead of returning them.

Today (O14 step 25p) the driver reads no code from a refusal's text: the code is the one set where the refusal is
raised, `refused` when none is (`codes.rs` `assign`). It places a lowering refusal from its fields alone: the box
(`node`, `class`), a flat patch's bad connection (`edge`), the `is driven by` class (`class` with no `node`), a
queue join's cause (`cause`), the static refusal's box the cause is reached through (`node`, else the source of its
`edge`), the cause's own box (its `node` and `class`, the user's box a library expansion replaced, `inside`, or its
connection, `edge`) and the `expr` token (`expr_at`); a refusal with none of them is printed at no box (`diag.rs`
`lowering_at`, `queue_at`, `CauseFields::place`). Whether to ask the run-time queue for its cause is a field too
(`asks_queue`, `wants_queue_cause`), and `control/plan.rs` tells a static refusal that already joins a cause by its
`cause`. A refusal's leading box of a library expansion is made the user's box from its fields too (`inside`, or
`class` against the box's own; `user_segment`, each joined cause's text by its own fields), and so are
`control/plan.rs`' lift build's box and `control/qsim.rs`' frame wrap (`Diag::inside_any`), and the message box a
send made from a `;` part is made of (`Diag::send_parts`, from the desugaring's `Patch::pd_send_parts`; O14 step
25h), and a warning's box (`Warning`'s `node`, `class` and `inside`, set where it is raised; step 25i) and the
boxes of the run-time queue refusal a `host-unreachable-receive` warning quotes (`Warning::cause`; step 25j) and the other boxes a `block~` /
`switch~` refusal names (`Diag::names`, read by `mod.rs`' `neutralise_target`; step 25k), and the message box of a
send made from a `;` part in the refusal a warning quotes (its `send_parts`; step 25l). A warning with a node and
no class set is placed at no box (`from_warning`; no class is read from its words). The every-error listing reads
no node number from a later refusal's text (`mod.rs` `artefact`; step 25m), and takes the table of a `delwrite~`
refusal with no reader from its field (`Diag::table`, `mod.rs` `readers_gone`; step 25n). The `dropped-box` warnings
of an unknown class the check dropped are left out by the warning's `class` field, the class carried beside the
check's diagnostic (`mod.rs` `compile`), and an `unexposed-receive` warning's receive name is its `Warning::receive`
field, set where it is raised (`written_receive`; step 25o). The note naming the argument of a refusal of an
argument that is not a number is decided by the refusal's `id` (`ARG_NOT_A_NUMBER`, set by `Diag::arg_not_a_number`
at its raises in `lower/resolve.rs`, `lower/filters.rs`, `control/msg.rs` and `control/timed.rs`; `diag.rs`
`lowering_at`; step 25p part 1). A load warning's file, line and column are its `Warning::at` field, set by
`Warning::in_file` at the loader's six raises in `pdtree.rs`, and the driver places it by that field (`from_warning`;
step 25p part 2), its text keeping the `<file>:<line>:<col>: ` head the `render-emit-*` / `dev` commands print. No
reading of a text is left that decides (the census of docs/DESIGN-diagnostics.md step 25n); next is O16. The
`node N` to `object M` wording and the driver's other text uses stay, as they are printing.

### 1.7 Tests

125 test files (`tests.rs` / `*_tests.rs`), 99 of them then named by a development iteration's number, not by
feature (`lower` 57, `control` 42; O19 renamed them: today's 442 test files are all named by the feature they test);
1,219 `#[test]` functions (1,079 in test files, 140 in inline modules of 12 files); no `tests/` directory
on the first measurement's tree. Tests enter through `.pd` text: 72 files call `parse_patch(`, 37 `parse_patch_file(`, 23
`load_patch_file(`; no stage has a printable, re-readable form (`PdFile`, `Patch`, `ControlPlan`,
`QueuePlan`, `TimedPlan` derive `Debug` only).

Coverage of `cargo test --lib` (1,150 passed, 5 ignored, 46 s, llvm-cov):
lines 90.0 % of non-test library code (41,146 / 45,733). Lowest: `crates/pdlang-front/src/pdlex.rs` 57.8 % (379 lines uncovered),
`crates/pdlang-control/src/control/t4.rs` 69.3 %, `crates/pdlang-codegen/src/lower/sigexpr.rs` 73.1 % (486 uncovered, the most of any file),
`crates/pdlang-codegen/src/lower/signal.rs` 73.9 %, `crates/pdlang-front/src/pdtree.rs` 76.6 % (802 uncovered), `crates/pdlang-front/src/expr/pdfold.rs` 79.6 %,
`crates/pdlang-control/src/control/bounds.rs` 80.2 %. The binary (`src/main.rs`, `crates/pdlang-driver/src/driver/`) is not in this run. Test strength, part 1
on the research's tree (cargo-mutants): `crates/pdlang-control/src/control/range.rs` 47 mutants caught, 42 missed, 5
unviable, against 91 % line coverage (still 91.0 % on the first measurement's tree).

### 1.8 Legacy names

`slice0` was the name of the first lowering slice, later the whole IR lowering and codegen layer (54,075 lines on
the first measurement's tree, named in 44 files of `src/`, 10 of the parity harness (not counting its measurement
records), 2 of `ci/` and 16 of `docs/`). O18 renamed it `lower` (`crates/pdlang-codegen/src/lower.rs` and `crates/pdlang-codegen/src/lower/`), and every lower
test is named `lower::...`. `tests/tools/sweep.py` reads `crates/pdlang-codegen/src/lower.rs` (its sweep anchors,
`docs/DESIGN-modules.md`) but keeps the literal row-name prefix `slice0_` (`slice0_TEST_X_PD`), because the five
gated baselines in `tests/baselines/` are keyed by it. Other historical names: `t4.rs`, `rule_t.rs` (rules by
letter), `pdtree::legacy` (the old parser view), the `c63_` / `c64_` / `c97_` prefixes of queue entries in
`crates/pdlang-control/src/control/params.rs` (numbers in function names).

### 1.9 The parity harness and `ci/`

On the first measurement's tree, the parity harness (now in `tests/tools/`; its baselines, form tables and measurement
records not counted) holds 40 Python files (18,194 lines), 16 C shims (2,264), 4 shell scripts; 13 `test_*.py` files. The largest are `tests/tools/sweep.py` 1,437 lines,
`tests/tools/test_refcache.py` 1,433, `tests/tools/pdref.py` 1,267, `tests/tools/control_vectors.py` 1,238. `ci/` has 6 shell
scripts (2,257 lines) of which `ci/run.sh` is 2,025: one file with 33 subcommands (tiers and legs) in one final
`case`. The harness is a set of single-purpose runners
joined by `ci/run.sh`; its structure is not part of the refactor's code goals, and `ci/run.sh` is a shared file every gate
change edits, so it is listed (3.2 O24), not ranked high.

## 2. The target architecture

Layers, each using only those below it (arrows point to what a layer may use). Each is tied to its precedent.

```
 drivers      crates/pdlang-driver: driver/ (public CLI), lib.rs (render-emit-*, dev)     render Diag, map exit codes
   |           both call one  compile(input, &Settings) -> Result<Output, Diags>     [R1.1 driver / -cc1]
 pipeline     load -> passes -> plan -> lower -> mid-end -> emit, in one library function     [R1.3 Engine]
   |
 codegen      today's lower/: graph walk, kernels, ctx-ABI "container" (block processing's loop form)   [R1.2 code container]
   |           input: the passed Patch + ControlPlan + Settings; the only layer naming inkwell (with midend, lib targets)
 control      passes (one ordered list, run once) | validation | ControlPlan | queue program + reference machine
   |           [R1.3 transformations/ + validation/, R1.1 pass list]
 front end    pdlex -> pdtree -> pdparse (Patch), expr      text in, Patch out                  [R1.1 Lex / Parse]
   |
 base         CompatMode + ModeRules, Diag (id, severity, node/edge, args), NodeId / InletIdx  [R1.1 Basic, R1.4 entity]
```

Boundaries and invariants:
- **No upward use** (R1.4 rust-analyzer invariants): the front end and `control` name neither `lower` nor
  `inkwell`. True today (1.1); the target makes it a gate check (O1), and a crate split only after the module
  boundaries hold (R2.1).
- **One pass list** (R1.1 seam 1, R1.3): the rewrites run once, in one function, and lowering takes their output; no
  stage re-runs an earlier stage's rewrite (D1, D1c).
- **The plan is an input of lowering** (R1.1 seam 2): `ControlPlan` is built by the pipeline and passed in (D1b).
- **One settings value** (R1.3): mode, maximum sample rate, seeds, ABI, opt level travel as one struct, not as 6-16
  arguments (1.3: 43 `too_many_arguments`).
- **One diagnostics list** (R1.1 clang, R1.3 Cmajor, R2.3): stages return `Diag`s; the driver renders them to
  today's exact text (diagnostics are an interface, `AGENTS.md`); the library prints nothing.
- **Mode is a value of questions, loop form is a container choice** (R1.2 orthogonal options, R2.5): mode picks
  kernels and message rules through named `ModeRules` questions; block size / vectorisation (block processing) picks the
  container; neither tests the other.
- **A block unit is a container choice, owned by codegen** (`docs/DESIGN-block-unit.md`): a node whose body is a block-rate
  function (an FFT, a reblocked canvas) cuts the per-sample graph into segments that `emit_block_loop` emits one after the other
  over a tick, with taps carrying shared values across the cut; a patch without a unit has one segment and today's IR.
  The cut pass and the unit emitters are `pub(super)` items of `crates/pdlang-codegen/src/lower/`; the front end and `control`
  gain no use of `lower` or `inkwell` (O1), and no unit names an object in the segment driver.
- **Explicit imports inside a family** (R3.1): each file of `control/` / `lower/` names what it uses, so the
  layering inside a family becomes visible and checkable.
- **Printed stage forms** (R1.1 textual IR, R1.2 `-lang fir`, R1.4 `.clif` file tests): `Patch` after the passes and
  `ControlPlan` print to text, so a stage test reads a plan instead of running every earlier stage.

Not in the target (R "Candidates", "Not candidates"): a query system / salsa (R1.4), a second IR with several
backends (R1.2, R1.3), clang-sized library splits (R1.1).

## 3. Opportunities, ranked

### 3.1 How each step is checked (R "Part 3")

Every step that changes `src/` keeps behaviour: release `tests/tools/irdiff_mode.sh` identical on every default row in
all three modes (~12 min per mode, `AGENTS.md` section 5); full gate PASS with no baseline retaken; bench ns/sample
within spread; thumbv7em `.text` identical or each change explained; `cargo test` count unchanged; CLI and ABI
unchanged (`docs/CLI.md`, `docs/STATE-ABI.md`). Moves keep history (`git mv`, move and edit in separate commits).
One step per change, on disjoint files; steps on `crates/pdlang-codegen/src/lower/abi.rs` `emit_block_loop` / `crates/pdlang-codegen/src/lower/queue_init.rs`
go with the block-processing work, never beside it. `AGENTS.md` and this page describe the code as it is after each step. Below, "the
part-3 check" means this list; extra checks are named.

Value: maintainability, and whether it unblocks block processing or the next vanilla objects.
Risk: behaviour change, and the files shared with the new-object and block-processing work. "churn x/10" is how many
of the ten merges up to the first measurement changed the file; the new-object work edits `crates/pdlang-control/src/control/`
and `crates/pdlang-codegen/src/lower/` continually. Cost: in changes, each about one reviewable step.

### 3.2 The table

Numbered in the order the rows were written (O1-O26 by part 2's rank; O27 and O28 from the re-measure); section 4 gives the order of what is left.

| # | Opportunity (R source) | Value | Risk | Cost | Check | Files | Verdict |
|---|---|---|---|---|---|---|---|
| O1 | Layering guard: a script checking 1.1's invariant (no `lower` / `inkwell` / `crate::control` use from the front end; no `lower` / `inkwell` from non-test `control/`), as a quick-gate leg; plus `rustfmt.toml` with `style_edition` (R1.4, R2.1, R2.7, R3.1) | medium: every later move keeps the layering by gate, not by review | none: no `src/` change; `rustfmt.toml` must leave `cargo fmt --check` clean | 0.3 | its own unit test (a planted bad import fails it); quick gate; `cargo fmt --check` | new `tests/tools/check_layers.py` + test, `ci/run.sh` (quick leg), new `rustfmt.toml` | **done** (step 1: the guard is a quick-gate leg and its `KNOWN` list is empty, 1.1) |
| O2 | Remove dead `build_module_from_text` (`crates/pdlang-codegen/src/lower/kernels.rs:106`, re-export `src/lib.rs:33`) (R "Candidates") | low: one fewer public entry | none (no caller in `src/`, the parity harness, `ci/`, `examples/`, `devx/`, [dead]) | 0.1 | part-3 check | `crates/pdlang-codegen/src/lower/kernels.rs` (churn 0/10), `src/lib.rs` (1/10) | **done** (step 1; also `crates/pdlang-codegen/src/lower.rs`'s `pub use kernels::*` -> `use kernels::*`) |
| O3 | One copy of `strip_width` / `split_records` (D4) | low | none: byte-identical copies | 0.1 | part-3 check | `crates/pdlang-front/src/pdparse.rs` (1/10), `crates/pdlang-front/src/pdtree.rs` (1/10) | **done** (step 1: `legacy` uses `pdparse`'s `pub(crate)` pair) |
| O4 | One "compile this patch with these settings" library function, called by `src/main.rs` and `crates/pdlang-driver/src/driver/mod.rs` (D2; R1.1 `-cc1`) | medium: one sequence to change for block processing's settings and for O8 / O11; ends the two halves drifting (only the driver runs `midend::run` itself) | low: the output of `render-emit-*` (its `== ... ==` lines, exit codes) and the driver's diagnostics must stay byte-identical; irdiff covers both kinds | 1 | part-3 check; `bash ci/test.sh driver`; `bash ci/gate.sh example` | `src/main.rs` (1/10), `crates/pdlang-driver/src/driver/mod.rs` (1/10), `src/lib.rs` or a new `crates/pdlang-codegen/src/compile.rs` | **done** (step 2: `crates/pdlang-codegen/src/compile.rs`; load -> build -> verify and the object emit shared, 1.5 D2) |
| O5 | Run the front-end pass list once: one function returning the rewritten `Patch` and its warnings, called by `build_graph_module`, `queue_diag`, `queue_census`; the `lower_hv_init` re-run in `ControlPlan::build` reviewed (D1, D1c; R1.1 seam 1) | high: each new rewrite is added once instead of three times; the "identical chains" hold by construction | low if the order is kept; the three checks and two warning loops of `build_graph_module` stay where they are | 1 | part-3 check; plus `pdlang dev queue-diag` and `--all` on every corpus row identical before / after (not covered by irdiff) | `crates/pdlang-codegen/src/lower/build.rs` (churn 6/10), `crates/pdlang-codegen/src/lower/signal.rs` (4/10) | **done** (step 3): `front_end_passes` with a `checks` step and a `warn` callback; the `lower_hv_init` re-run measured load-bearing (1.5 D1c) and kept |
| O6 | Tests for the low-coverage files before part 3 moves them: `crates/pdlang-control/src/control/range.rs` (42 missed mutants), `crates/pdlang-front/src/pdlex.rs` 57.8 %, `crates/pdlang-codegen/src/lower/sigexpr.rs` 73.1 %, `crates/pdlang-codegen/src/lower/signal.rs` 73.9 %, `crates/pdlang-control/src/control/t4.rs` 69.3 % (R3.5, R3.6) | medium: makes `cargo test` meaningful for the moves of O5, O7, O9 | none (tests only); a new test module is declared from the file it tests (`AGENTS.md` section 6), never from the shared roots | 1 per two files | the new tests fail on a planted bug (cargo-mutants on range.rs: missed count down); `cargo test` count rises by the new tests only | `crates/pdlang-control/src/control/range.rs` (0/10), `crates/pdlang-front/src/pdlex.rs` (0/10) first; `sigexpr.rs` (0/10), `signal.rs` (4/10), `t4.rs` (0/10) later | **re-ranked later, narrowed to `t4.rs` and `range.rs`'s mutants**. The compliance suite's line coverage at the re-measure (`make -C tests coverage-code`: 84,758 of 97,799 lines, 86.7 %, target 80 %; 41,053 checks passed, the 56 failed all `-fmathowl` / `-fsingleowl` rows with no OWL map mounted; per file from its `pdlang.lcov`): `crates/pdlang-codegen/src/lower/sigexpr.rs` 89.1 % (216 lines uncovered; `sigexpr/inlets.rs` 95.5 %), `crates/pdlang-codegen/src/lower/signal.rs` 90.7 %, `crates/pdlang-front/src/pdlex.rs` 80.8 %, `crates/pdlang-control/src/control/range.rs` 90.6 %, `crates/pdlang-control/src/control/t4.rs` **65.1 %** (224 uncovered). `sigexpr.rs`, `signal.rs` and `pdlex.rs` are over the target (the part-2 figures were `cargo test --lib` alone; this is the suite's, without the unit tests), `range.rs`'s line coverage was never its gap, and O5 and O7 were built without these tests. Left: `t4.rs`, below the target, and `range.rs`'s mutation gap (42 missed at part 1, not re-measured; line coverage cannot see it). Build them before a step that moves `t4.rs` or `range.rs` code (none of O27's functions is in them) |
| O7 | Split the hot functions, one per step, into per-family functions in the same file (1.3; R3.2, R3.3): `QSim::send_inner` first, then `resolve_edge`, `build_queue_with`, `build_graph_module_inner`, `ControlPlan::build_mode_core`, `DelayPlan::build_in` | high: new objects add their arms here; a family function is where the next object goes, and rca's before / after shows the split | low-medium: a match split must keep arm order and fall-through; each is in a file new objects edit | 1 per function | part-3 check; rca cog / lines before and after; line coverage of the file first (O6) | `crates/pdlang-control/src/control/qsim.rs` (churn 5/10), `crates/pdlang-codegen/src/lower/resolve.rs` (4/10), `crates/pdlang-control/src/control/build_queue.rs` (4/10), `crates/pdlang-codegen/src/lower/build.rs` (6/10), `crates/pdlang-control/src/control/plan.rs` (8/10), `crates/pdlang-codegen/src/lower/delay.rs` (5/10) | **done**: `resolve_edge` (ten family functions, 1.3; cog 389 -> 9), `QSim::send_inner` (twelve family functions; cog 400 -> 36), `build_queue_with` (its phases as 30 functions; cog 448 -> 0, largest `bq_delay_bounds` 65), `build_graph_module_inner` (its phases as 27 functions; cog 375 -> 0, largest `bgm_queue_cells` 33), `DelayPlan::build_in` (its phases as 14 functions; cog 195 -> 2, largest `build_vds` 21), `resolve_source` (six per-class functions; cog 86 -> 1, largest `resolve_phasor` 25), `ControlPlan::build_mode_core` (its phases as 14 functions; cog 270 -> 1, largest `bmc_classify_edge` 46). At the re-measure none of the seven is over clippy's `cognitive_complexity` (1.3); the next hot functions are O27 |
| O8 | Explicit imports in `control/` and `lower/` in place of `use super::*;` (24 + 16 files) and the `pub use x::*;` facade (22 + 4) (R3.1) | high: the only way cargo-modules and a reader see the real dependencies inside a family; first step of O13 | none in output (compile-only), but it touches every file new objects edit | 1 per family | `cargo build`, quick gate, `cargo test` count; cargo-modules' SCC sizes drop; irdiff not needed if no non-`use` line changes (the diff says so) | every non-test file of `crates/pdlang-control/src/control/` or `crates/pdlang-codegen/src/lower/`, and the roots | **complete.** The non-test files of `crates/pdlang-codegen/src/lower/` (17) and `crates/pdlang-control/src/control/` (24) name their imports (`use super::{...}`): the lower SCC split from one of 18 into size 8 + 3 + 2, the control SCC from one of 23 into size 18 + 2 (`msg`, `prims`), with `ops` and `hvinit` leaving the control cycles. Both roots' facades, the 22 + 3 `pub use x::*;` globs in `control.rs` / `lower.rs`, are explicit `pub use x::{...}` (with a `pub(in crate::<root>) use` line for each module's `pub(super)` items, which a `pub use` rejects, E0364); compile-only. Non-test files starting with `use super::*;`: `crates/pdlang-control/src/control/` 0, `crates/pdlang-codegen/src/lower/` 0 |
| O9 | Build `ControlPlan` before lowering and pass it in (D1b; R1.1 seam 2) | medium: a control-plan test need not go through `crates/pdlang-codegen/src/lower/build.rs`; prepares O11 | medium: the `dac~`-less error choice at `crates/pdlang-codegen/src/lower/build.rs:362` must stay; every builder signature changes (tests call them) | 1-2 | part-3 check | `crates/pdlang-codegen/src/lower/build.rs`, the builders' callers in `crates/pdlang-driver/src/lib.rs` (the `render-emit-*` commands), `crates/pdlang-driver/src/driver/mod.rs`, `crates/pdlang-codegen/src/compile.rs`, tests | **done** (section 4's last paragraph): `compile::plan_graph` (`crates/pdlang-codegen/src/compile.rs:503`) runs the plan stage, `plan_front` + `ControlPlan::build` + `plan_finish` (`lower/build.rs:541`, `:583`), and `build_planned_module` (`lower/build.rs:595`) lowers its `GraphPlan`; `lower/build.rs` builds no plan; the public builders keep their signatures (plan, then build), so no test or driver caller changed; the other `ControlPlan::build` callers (`lower/signal.rs`'s `dev route`, `lower/unit/loadfix.rs`'s trial build) are unchanged |
| O10 | `Display` of the passed `Patch` and of `ControlPlan`; stage tests that read them (R1.1, R1.2, R1.4) | medium-high for tests: 72 test files start from `.pd` text | none to output (new code); the text format is a new interface | 2 | the printers' own tests; `cargo test` count rises by the new tests only | `crates/pdlang-front/src/pdparse.rs`, `crates/pdlang-control/src/control.rs`, new test files | later (O9 is done: a printed plan is read from `compile::plan_graph`'s `GraphPlan`, built with no LLVM context): no `Display` of `Patch` or `ControlPlan` in the tree at the re-measure |
| O11 | One `Settings` value (mode, max sample rate, seeds, ABI, opt level) instead of argument lists (R1.3; 43 `too_many_arguments`) | medium; block processing's block size becomes one more field | low for the builders; `emit_block_loop`'s 16 parameters are block processing's code | 1 (builders), more with block processing | part-3 check | `crates/pdlang-codegen/src/lower/build.rs`, `crates/pdlang-codegen/src/compile.rs`, `crates/pdlang-driver/src/lib.rs`, `crates/pdlang-driver/src/driver/mod.rs`; `crates/pdlang-codegen/src/lower/abi.rs` only with block processing | done for the graph builders (section 4's last paragraph): `compile::BuildSettings` (ABI, `noise~` seeds, maximum sample rate) is made once per compile from `compile::Request` and by each public builder from its arguments, whose signatures are unchanged; `plan_graph`, `build_planned_module`, `build_graph_module_inner` and the phases `bgm_fma`, `bgm_noise_inits`, `bgm_osc_steps`, `bgm_finish` read it. The mode stays the patch's `compat`, the opt level the midend's (no builder reads it). Left for block processing: the block size field, `emit_block_loop`, `lower/abi.rs` and the phases that take the plan's `StateAbi`. 147 `#[allow(clippy::too_many_arguments)]` lines in non-test code before and after (part 2: 43) |
| O12 | A ctx-ABI "code container" (per-method parts filled once, emitted once) where the block loop picks scalar or block form (R1.2) | high for block processing | high: it is block processing's block-loop code | (block processing) | block processing's own checks | `crates/pdlang-codegen/src/lower/abi.rs`, `crates/pdlang-codegen/src/lower/rt.rs`, `crates/pdlang-codegen/src/lower/queue_init.rs` (churn 4/10) | later: part of block processing, not a separate step |
| O13 | `pub(crate)` outside the chosen library API, then `unreachable_pub` (R2.2: 668 `pub`) | medium | none in output; needs the API the binary and the parity harness use first | 1 | `cargo build`, quick gate | `src/lib.rs`, every file with a `pub` item | **done (`pub(crate)` outside the library API, `unreachable_pub = "warn"` in `Cargo.toml` `[lints.rust]`, since the crate split in each crate's `Cargo.toml` too)**; narrowing the new crates' `pub` surface is O28 |
| O14 | Typed diagnostics: a `Diag` (id, severity, node / edge, args) returned by `control` and `lower`, rendered to today's exact text; warnings returned, not printed (1.6; R1.1, R2.3) | high: removes `from_lowering`'s text parsing and the 19 text tests | medium: every message is an interface; touches most of `control/` and `lower/` | about 24 (`docs/DESIGN-diagnostics.md` section 3: the type switch 5, one error family per step 15, the other fields 4) | part-3 check, its irdiff with `same-errlist=0` (it compares every corpus, probe and suite row's stderr: the "every error text identical" check, as no corpus-errors or sweep-err rows are left); the full gate's suite leg, whose debug build checks every set `Diag` field against today's text reading (`docs/DESIGN-diagnostics.md` 2.4, 3) | `crates/pdlang-front/src/diag.rs` (new), `crates/pdlang-driver/src/driver/diag.rs`, `codes.rs`, `mod.rs`, then `crates/pdlang-codegen/src/lower/`, `crates/pdlang-control/src/control/` | **designed**, see `docs/DESIGN-diagnostics.md` (the refusal texts counted by raising file and by code, 39 codes over 994 sites; the driver's and the layers' text-reading points; the tests that pin text; `Diag` keeps today's text whole beside typed fields, its section 2). Step 1 built: `Diag` and `Code` in `crates/pdlang-front/src/diag.rs` with its `String` conversions, `compile::Failure::Lower(Diag, LoadInfo)`, the driver's `lowering_diagnostic`, `queue_refusal` and `from_lowering_queue` taking it, and the debug build's field check (`field_mismatch`, `crates/pdlang-driver/src/driver/diag.rs`), no field set yet. Step 2 built: every `Result<_, String>` of the lowering (`crates/pdlang-codegen/src/lower.rs`, `lower/`) is `Result<_, Diag>`, its `Err(format!(` sites `diag!`, its error helpers generic, so the codegen layer hands the driver a `Diag` and `compile.rs` converts only the control layer's `String`; the object writers stay `String`. Step 3 built: every `Result<_, String>` of the run-time queue and the texts (`crates/pdlang-control/src/control/` `qsim.rs`, `text.rs`, `build_queue.rs`, `symvals.rs`, `poly.rs`, `ext_q.rs`, `bag.rs`, `queue_libs.rs`) is `Result<_, Diag>`, the control error helpers (`cerr` and five others) generic, so `build_queue` hands the lowering a `Diag`. Step 4 built: every error `Result<_, String>` of the static schedule and the other control files (`sim.rs`, `plan.rs`, `ext.rs`, `prims.rs` and 25 more) is `Result<_, Diag>`, the queue's seams to them gone, so the whole control layer hands the lowering a `Diag` and `compile.rs` converts no control error. Step 5 built: the loader's refusals (`LoadError::Refused`, `LoadInfo.hvcc_refusals`) are `Diag`s placed in their file, the lexer's `pdlex::Diag` is the same type (its position an `At` field), the driver places a loader refusal from that position, and `LoadInfo.warnings` holds `Warning`s named where the loader finds them (`Warning` and its names moved to `crates/pdlang-front/src/diag.rs`, re-exported by `control::warn`; `from_load_line` deleted). Steps 1-5, the type switch, are built. Step 6 built, the first code family: `reblock`, `undriven-signal-edge`, `mixed-inlet`, `signal-bus` and `runtime-value` are set where their refusals are made (`lower/unit/region.rs`, `filters.rs`, `resolve.rs`, `sendrecv.rs`, `control/params.rs`, `timed.rs`, `plan.rs`; a joined refusal takes its cause's code), and the driver takes a set code (`codes::assign_set`), a debug build checking it against the message's reading. Step 7 built: `hvcc-graph` is set where its refusals are made (`lower/build.rs`, `filters.rs`, `hv_order.rs`, `plans.rs`, `resolve.rs`, `control/classes.rs`, `control/plan.rs`; the `dac~` order join sets it over its cause), its one text that reads as the code only in the user's words (`through the identity object`) left unset. Step 8 built: the reading and checking family (`unsupported-class`, a new `Code` the field check reads from the `is driven by` text as the driver does, `hvcc-ir-object`, `hvcc-unknown-class`, `ext-descriptor`, `toplevel-lets`, `old-dial`, `no-output`, `io-channel`, `signal-into-control`, `bad-connection`) is set where its refusals are made, a site whose pd-mode words read as another code set in hvcc mode only, and `outside-scope` left to the pd-mode rewording that makes its text. Step 9 built: `delay-line` and `message-into-signal` are set where their refusals are made (`lower/delay.rs`, `sendrecv.rs`, `resolve.rs`, `unit/ext.rs`, `control/msg.rs`, `plan.rs`, `qsim.rs`, `classes.rs`; a constant coded at each raising use). Step 10 built: `garray-method`, `soundfiler` and `table-access` are set where their refusals are made (`lower/eval/tabsig.rs`' four refusal helpers, `control/prims.rs`, `qsim.rs`, `sim.rs`, `soundfiler.rs`, `build_queue.rs`, `plan.rs`; an `array define` pointer refusal keeps its code through its joins), `lower/build.rs`' one site left to a later change of that file. Step 11 built: `external-method`, `list-function`, `time-unit`, `no-table-name`, `runtime-symbol` and `host-parameter` are set where their refusals are made (`lower/delay.rs`, `control/ext_q.rs`, `expand.rs`, `msg.rs`, `plan.rs`, `prims.rs`, `qsim.rs`, `sim.rs`, `text.rs`, `symvals.rs`, `hvinit.rs`, `params.rs`; a `text` box's and a `symbolatom` message's refusals made as `Diag`s so their joins keep the code), the pd-mode wording of a case-variant `list` type left unset, and `lower/unit/ext.rs`' and `control/classes.rs`' one site each left to a later change of those files. Step 12 built: `control-source`, `control-target`, `message-loop` and `queue-class` are set where their refusals are made (`control/plan.rs`, `sim.rs`, `qsim.rs`; the loop texts' builders coded once, `control/host.rs`' and `symvals.rs`' constants at each raising use), the queue texts that hold an earlier rule's fragment (a remote send, a `value`'s symbol) left to those codes' steps. Step 13 built: `class-not-lowered` is set where its refusals are made (`control/classes.rs`' class check, `hostgui.rs`, `plan.rs`, `qsim.rs`, `pdtree.rs`), a class's text in the pd modes coded only where their rewording does not make it `outside-scope`, and the texts that hold an earlier rule's fragment (a GUI box's send / receive name, a `listbox` message's "no method for") left unset. Step 14 built: `hvcc-undefined` is set where its refusals are made (`control/ops.rs`, `prims.rs`, `sim.rs`, `qsim.rs`, `timed.rs`, `build_queue.rs`, `makefilename.rs`; a reason a caller wraps, the control binops' and the `list` methods', keeps its code there), the control `expr` fold's texts (`expr/cfold.rs`) with step 15. Step 15 built: `send-receive` and `symbol-value` are set where their refusals are made (`control/classes.rs`, `hvinit.rs`, `msg.rs`, `plan.rs`, `qsim.rs`, `sim.rs`, `expand.rs`, `prims.rs`, `text.rs`; `hvinit::order_init`'s returned text coded where it is raised), and the control `expr` fold's four `hvcc-undefined` texts through an `ExprError` that carries its code (`expr.rs`, `control/ctlexpr.rs`); the lifted input refusal's texts that read as `static-schedule` and the run-time queue's raise of `order_init`'s text (`build_queue.rs`) left unset. Step 16 built: `hvcc-port` is set where its refusals are made (`lower/delay.rs`, `filters.rs`, `resolve.rs`, `sendrecv.rs` and 15 control files, `plan.rs`, `qsim.rs`, `sim.rs` and `symvals.rs` the most; `resolve_adc`'s in hvcc mode only, as the pd modes reword it into `message-into-signal`), the `expr~` / `fexpr~` / `expr`, `slop~` and cyclone signal-inlet texts, whose count is a number and so no fragment of the code, left unset. Step 17 built: `static-schedule` is set where its refusals are made (`control/sim.rs`, `plan.rs`, `msg.rs`, `timed.rs`, `ctlexpr.rs`, `build_queue.rs`, `fudi.rs`, `oscpkt.rs`; a class-level reason coded by `msg.rs`' `class_reason_refusal`, the run-time queue's timed text by `timed.rs`' `timed_queue_refusal` in hvcc mode only, as the pd modes reword it; a Pd post's refusal coded by its caller through `Sim::pd_error_post`), the posts whose words hold an earlier rule's fragment (`no method for`, `"inlet: expected`) and the `until` counts that read as `bad-argument` or `refused` left unset. Step 18 built: `no-method` is set where its refusals are made (`control/text.rs`, `sim.rs`, `qsim.rs`, `symvals.rs` and seven more control files, `lower/sigexpr.rs`, `expr/boxes.rs`, whose `pd_fexpr_box` returns a `Diag` that keeps an `ExprError`'s code, `pdtree.rs`; a `&'static str` reason coded where it becomes a `Diag`), the GUI method refusals put into a refusal node (`desugar/iemmeth.rs`) and the load warning of an `#X` record Pd has no method for left unset. Step 20 built, ahead of step 19: `bad-argument` is set where the control layer's refusals are made (21 control files, `prims.rs`, `msg.rs`, `text.rs` and `expand.rs` the most; a `&'static str` or `String` reason coded where it is raised, a rewrapped refusal keeping its cause's code), the control `expr` parse error's rewording (`ctlexpr.rs`, its code the front end's), `ext.rs`' size range text, which reads as `refused`, and its descriptor parse errors, joined into a `String`, left unset. Step 19 built: `bad-argument` is set where the codegen and front-end refusals are made (`lower/resolve.rs`, `filters.rs`, `delay.rs`, `unit/region.rs`, `build.rs`, `expr.rs`, `expr/pdfold.rs`, `expr/boxes.rs`, whose `pd_sig_expr_box` returns a `Diag` that keeps an `ExprError`'s code; the pd-mode empty expression coded where `pd_parse_err` rewords it, so the control `expr`'s, `expr~`'s and `fexpr~`'s rewordings keep it; `pdparse.rs`' `inf` / `nan` text, a `String`, coded at its raise). Step 21 built: `node` and `class` are set by the refusal helpers that write the box their text starts with (`control/msg.rs` `cerr` and the five others, `lower/eval/tabsig.rs`' four, `lower/switch.rs`' and `lower/unit/region.rs`' `err`; `lower/filters.rs`' binop join sets the box it writes first), and the driver places a refusal from them (`lowering_at`, `queue_cause_first` in `crates/pdlang-driver/src/driver/diag.rs`, a set `edge` the connection of a flat patch's refusal), its field check reading the box the text starts with; the lists of boxes a text names (a queue cause's, `mod.rs`' neutralised boxes) are still read from the text. Step 22a built: every join of a static refusal and the run-time queue's (or the class check's) own refusal sets `cause` through one helper (`control/host.rs` `queue_refuses`, `Diag::joined`), the static refusal's box kept, and the driver's `queue_at`, `wants_queue_cause` and `message_code` take it where it is set. Step 22b built: the control layer's own tests of its refusals ask `Diag::id` (`Diag::is` / `is_any`, the id the text constant's name), each tested constant given its `id` where it is raised (`control/plan.rs`' route choice, `msg.rs` `static_ls_artifact`, `qsim.rs`, `sim.rs`, `symvals.rs` `send_loop_note`, `timed.rs` `explore_timed`), a synthetic box's own refusal on the queue read from its `node`; `plan.rs`' `vline~` arm, `sim.rs`' own-box arm and `pdtree.rs`' `HV_OBJ_RESTORE_MISSING_ARG` left as text readings, each with its reason (`docs/DESIGN-diagnostics.md` 3, step 22b). Step 22c built: the three refusal-list predicates (`params.rs` `is_new_queue_refusal`, `timed.rs` `is_new_timed_refusal`; `QUEUE_NEW`, `TIMED_NEW`, `SIGCTL_NEW` lists of ids) take the `Diag` and read the ids of it and every cause it joins (`Diag::holds_any`; a join keeps its static part's `id`), each listed constant given its `id` at every raise (the never-raised `QUEUE_UNOP_REFUSAL` deleted); the route choice's table, timed-class and `vcf~` q tests (`plan.rs`), the cascaded-delay retry (`lower/delay.rs`), the `snapshot~` order's internal cause (`lower/hv_order.rs`) and the driver's no-input, unread-table and `[r NAME WORD...]` help readings (`mod.rs`, `help.rs`) ask the field; `plan.rs`' two lists of pd-mode table refusals (the `tabread` list ones, the `garray` methods) left as text readings, with their reason (`docs/DESIGN-diagnostics.md` 3, step 22c). Step 23 built: the class check (`control/classes.rs`, its not-lowered texts through `pdtree::pd_class_text`, the `#X` record, unconnected-only, `$` and top-level let texts), `expand.rs`' `abs_args` and two `list` texts, `timed.rs`' `TIMED_QUEUE_REFUSAL` (`TIMED_QUEUE_REFUSAL_PD`), `prims.rs`' numeric `table` name, `params.rs`' two extern sends, `lower/resolve.rs`' `adc~` inlet and `lower/sendrecv.rs`' numeric signal bus name pick the pd modes' words at the site (`refusal_text()`), the class check's rewording call gone (`docs/DESIGN-diagnostics.md` 3, step 23). Step 23b built: the texts made where the mode is not in scope (`msg.rs` `bus_name`, `params.rs` `qbus_name`, `extern_decl` / `parse_pd_raw_args`, each with a `*_in` form taking the mode for the callers that return the refusal), the three queue texts raised in `build_queue.rs` / `qsim.rs` (`*_PD` constants) and `SYMBOL_HASH_ARG_REFUSAL` (`expand.rs`, `prims.rs` `hash_refusal`) pick the pd modes' words at the site; the rewording of a finished text (the front end's and the control plan's) and its fragment table are gone, so no stage rewords a finished text (`docs/DESIGN-diagnostics.md` 3, step 23b). Step 24a built: every refusal the driver still named by its text carries its code from where it is raised or kept (the loader's refusals and the run-time queue's verdict read by the driver with their set code, a join of a static refusal and the queue's cause coded as its text reads, the value expansion's rewrap in `sim.rs`, hvcc mode's `expr~` check, the pd modes' class texts of an excluded or a deferred class, `phasor~`'s phase-reset inlet and the fan-in reroute in `lower/`, the descriptor loader's in `control/ext.rs`), and the debug check that no refusal reaches the driver without one (in `codes::assign`), which passes every unit test and all 27,423 compiles of the suite's patches in the three modes (`docs/DESIGN-diagnostics.md` 3, step 24a). Step 24 built: the driver's text reading of the code is deleted (`codes.rs`' `RULES` and `classify`, the debug checks against them, `field_mismatch`'s code reading), so a refusal's code is the one set where it is raised, `refused` when none is (`codes::assign`); the placement readers (the box, the edge and a queue join read from the text, the `[expr-at ...]` split, `driven_by`) are left for step 25 (`docs/DESIGN-diagnostics.md` 3, steps 24 and 25). Step 25a built: every codegen raise whose text starts with its box (`lower.rs`, `lower/`) sets `node` and `class` (`Diag::at_node`), so the driver reads that box from no codegen text; the codegen texts that do not start with a box (the `is driven by` texts, a `node N inlet N` text, a `message edge from` text) are left with their placement readers (`docs/DESIGN-diagnostics.md` 3, step 25a). Step 25b built: the control and front-end raises whose text starts with its box set `node` and `class` (a mechanical rewrite of 20 regular `diag!` raises; by hand the wraps that add after a box's text, `sim.rs`' and `qsim.rs`' `(inside ...)` notes and the queue's loop heads, the `table` texts of `prims.rs`, the init order texts of `plan.rs` and `build_queue.rs`, and the sub-patch port texts of `classes.rs`, which the driver's field check reads), so the suite's patches reach the driver with no control text whose box is read from it; the `message edge` / `signal edge` texts of `control/plan.rs` are left for step 25c / 25d and `pdparse.rs`' `inf` / `nan` text, returned as a `String` through `lower/build.rs`, for a change of that file (`docs/DESIGN-diagnostics.md` 3, step 25b). Step 25c built: `edge` at the control `message edge` / `signal edge` raises, the `is driven by` class a field (`Diag::about_class`), `check_nonfinite_args` a `Diag` with its box. Step 25d built: the driver places a lowering refusal from its fields alone (`lowering_at`'s head, `is driven by` and `connects to inlet` readings, the queue trigger's text reading, `message_code`'s join reading and `plan.rs`' cause read from a text with no `cause` deleted; the control `expr` refusals set `expr_at`, the caret taken from it); left: `wants_queue_cause`, the queue cause's box search, the `[expr-at ...]` split where `expr_at` is unset (the hvcc `expr~` raise of `expr/boxes.rs`) and `plan.rs`' separator test (`docs/DESIGN-diagnostics.md` 3, step 25d). Step 25e built: whether the driver asks the run-time queue for a static refusal's cause is a field set where the refusal is raised (`Diag::asks_queue`: `control/msg.rs` `class_reason_refusal`'s reasons that say a box is outside the static loadbang schedule, `plan.rs`' signal-edge text), the `expr~` / `fexpr~` raises of `expr/boxes.rs` set `expr_at` and the driver's marker reading where it is unset is deleted, and `plan.rs`' separator test asks `cause`; left: the queue cause's box search (`docs/DESIGN-diagnostics.md` 3, step 25e). Step 25f built: the driver places the run-time queue's cause from its fields (`CauseFields::place`: its `node` and `class`, the user's box a library expansion replaced, `Diag::inside`, set with the `(inside ...)` note at `control/qsim.rs`' and `sim.rs`' three sites, or the connection `control/params.rs`' coupling refusals now set), its text search deleted (`Diag`'s `edge` and `inside` boxed together in `Links`); left: `user_segment`'s readings of which user's box a text's leading box is (`docs/DESIGN-diagnostics.md` 3, step 25f). Step 25g built: a refusal's leading box of a library expansion is made the user's box from its fields (`inside`, `class` against the placed box's; each joined cause's text by its own), as are `control/plan.rs`' lift build's box and `control/qsim.rs`' frame wrap (`Diag::inside_any`), the driver's `(inside ...)` note and class readings kept for warnings only; left: the message box of a send made from a `;` part (`remote_part_box`, no field names it: the lowering's new box is not recorded where its refusals are raised) and a warning's boxes (`docs/DESIGN-diagnostics.md` 3, step 25g). Step 25h built: the message box of a send made from a `;` part is read from fields (`Patch::pd_send_parts`, filled by `control/desugar.rs` `lower_pd_sends`; a refusal's `Diag::send_parts`), the leading box's text reading deleted (`docs/DESIGN-diagnostics.md` 3, step 25h). Step 25i built: a warning's boxes are `Warning` fields set where it is raised (`class`, `inside`; `Warning::of` from a `cerr` `Diag`, `Warning::about` at the `format!` sites), the driver's `warning_lead` and the `;` part text fallback (`remote_part_box`, `remote_parts`) deleted; left: the queue refusal a `host-unreachable-receive` warning quotes, held as text by `no_host_input` (`docs/DESIGN-diagnostics.md` 3, step 25i). Step 25j built: the `no_host_input` entries hold their cause as a `Diag` (`control/plan.rs`, `build_queue.rs`), the warning quotes it with its fields (`Warning::cause`, `Warning::quoting` in `lower/build.rs`) and the driver makes its segments the user's from them (`quoted_lead`), `cause_text_lead` deleted; left: the other boxes a `block~` refusal names and a classless warning's class read from its words (`docs/DESIGN-diagnostics.md` 3, step 25j). Step 25k built: the other boxes a `block~` / `switch~` refusal names are a `Diag` field set where it is raised (`Rare::names`, `Diag::naming` in `lower/unit/region.rs` and `nest.rs`), and the every-error listing neutralises the refusal's own box, then those (`neutralise_target`), with no `node_numbers` call; left: `artefact`'s reading of a neutralised box from a later refusal's text and a classless warning's class (`docs/DESIGN-diagnostics.md` 3, step 25k). Step 25l built: the refusal a warning quotes gives its later segments the message boxes of its sends made from a `;` part (`quoted_lead` through `segment_lead`, its `send_parts`), and `from_warning` places a warning by its own class alone, the class read from its words (`class_named`, `captures`) deleted, as every warning with a node sets its class where it is raised; left: `artefact`'s reading of a neutralised box from a later refusal's text (`docs/DESIGN-diagnostics.md` 3, step 25l). Step 25m built: `artefact`'s reading of a neutralised box from a later refusal's text and `node_numbers` deleted, a census at the base showing the term marked no later refusal of the suite's or the outside patches (a neutralised box is dropped before the lowering, so no raise names it); left: `readers_gone`'s table name read from the `delwrite~` refusal's text (`docs/DESIGN-diagnostics.md` 3, step 25m). Step 25n built: `readers_gone` takes the table from a field set at `build_unread`'s raise (`Rare::table`, `Diag::table`), its text split deleted, and a census classes each of the driver's remaining text uses as rendering or deciding; left, deciding: the `dropped-box` warnings left out by the unknown class read from the driver's own text (`mod.rs` `compile`), the `arg is not a number` note (`diag.rs` `lowering_at`), an `unexposed-receive` warning's receive name (`written_receive`) and a load warning's position (`from_warning`), each until a field carries what it reads (`docs/DESIGN-diagnostics.md` 3, step 25n). Step 25o built: the `dropped-box` filter compares the warning's `class` field with the unknown classes the check dropped, each carried beside its diagnostic (`mod.rs` `compile`), and `written_receive` takes the receive's name from `Warning::receive`, set at `control/host.rs`' `unexposed-receive` raise, `captures` deleted; left, deciding: two readings, the `arg is not a number` note and a load warning's position (`docs/DESIGN-diagnostics.md` 3, step 25o). Step 25p part 1 built: the `arg is not a number` note is decided by the refusal's `id` (`ARG_NOT_A_NUMBER`, `Diag::arg_not_a_number` at the twelve raises of that text in `lower/resolve.rs`, `filters.rs`, `control/msg.rs`, `timed.rs`; a joined cause's `id` where the refusal joins one), not by the text's ending (`diag.rs` `lowering_at`, two sites); left, deciding: one reading, a load warning's position, for part 2 (`docs/DESIGN-diagnostics.md` 3, step 25p). Step 25p part 2 built: a load warning's file, line and column are a `Warning` field (`Warning::at`, a boxed `FilePos`, set by `Warning::in_file` at the six raises of `pdtree.rs`, its text unchanged), the driver places it by that field (`from_warning`), and `split_file_pos`, the head's text reading, is deleted; no deciding reading of a text is left (`docs/DESIGN-diagnostics.md` 3, step 25p). Steps 1-24 and 25a-25p built; next O16 |
| O15 | `ModeRules`: named per-mode questions in one table in place of 517 `follows_pd()` tests (1.4; R2.5) | medium: makes "what differs by mode" greppable | low per question, but the sites are in files new objects edit | 1 per question family (14 families, the largest two or three steps) | per family: release irdiff `differing=0` in all three modes and the part-3 check | O17's base module (the table), then the 56 files whose sites ask a question (1.4) | **done**, see `docs/DESIGN-mode-rules.md` (539 sites in 14 families, its section 4 the build order, smallest family first); steps 1-14 built: `ModeRules` in `crates/pdlang-front/src/compat.rs` with all fourteen question families, `atom_reading()` (the front end's atom-reading sites), `expr_dialect()` (the `expr` / `expr~` / `fexpr~` sites), `arith_rules()` (the control binop / unop sites), `refusal_text()` (the sites that pick a refusal's or warning's words), `order_rules()` (the order-of-evaluation sites: loadbangs, a name's receivers, the DSP sort, a loop) and `clock()` (the first three-valued question: Pd's ticks, the sample clock or hvcc's sample counts, in place of `deviates("sample-clock")` and `lower/abi.rs`'s `match` on the mode) and `graph_rules()` (the DSP graph shape sites: reblocked canvases and `switch~`, boxes that never fire, a signal object's control outlet, a self-connection, an unconnected `delwrite~` or `vcf~` inlet) and `host_rules()` (the host interface sites: the receives and parameters exposed, the GUI host, `print`'s text, `adc~` / `dac~` channels, embedded sound files, the flags a mode accepts) and `kernels()` / `faster_kernel(k)` (the DSP kernel sites: Pd's or hvcc's kernel, and pdlang mode's faster kernels in place of `deviates(...)`, which only `compat.rs`'s tests still call) and `table_model()` (the arrays and tables sites: Pd's arrays, `garray`, `tabsend~` / `tabreceive~` by name, `array` / `text` boxes and a table's size rules, or hvcc's `@hv_table` tables, their splicing and reader order) and `route_rules()` (the control route sites: the static schedule, the timed path or the run-time queue, and whether control values are lifted to run time) and `signal_inlet_rule()` (the sites where a message reaches a signal object's inlet: Pd's rule, the inlet's scalar while no signal is connected or the object's own method, or hvcc's, the message dropped, kept as a control value or refused) and `message_rules()` (the message-rules sites: Pd's message system, an empty symbol held, a bang into a list's inlet, `trigger`'s casts, `$` and `\;` in a message box, `pack` / `unpack` / `route` / `select` with symbols, the "no method" posts, or hvcc's) and `class_model()` (step 14, the object model of a class: Pd's model of each class it lowers, or hvcc's, pd2hv's library and the classes only hvcc has; no class argument, each site's guard names its class). The non-test code calls `follows_pd()` / `follows_hvcc()` only in the table and in `pdtree.rs`'s local parse axis; next is O14's first error family |
| O16 | Newtype `NodeId` / `InletIdx` / `OutletIdx` / `CellId` (R1.4, R2.4: in non-test code 1,326 declarations carry a node, inlet, outlet or queue-cell index as a bare `usize` / `u32`, 716 of them function parameters (473 node, 166 inlet, 21 outlet, 56 cell), and 4,675 reads of the `Node` / `Edge` index fields and `Patch::node` reach them; no newtype but codegen's memo key) | medium | none in output, but wide: every crate, and a type change breaks a concurrent change it did not edit | 15 (`docs/DESIGN-newtypes.md` section 3: the types 1, the outlet, inlet and cell kinds 3, the node flip 1, the node propagation one family per step 9, the end 1) | part-3 check; release irdiffs `differing=0` in the three modes; every error text identical over the suite and outside it | `crates/pdlang-front/src/ids.rs` (new), `pdparse.rs`, `diag.rs`, then every crate: the node flip owns all of `crates/` | **designed, see `docs/DESIGN-newtypes.md`** (the census, the types: `u32` inside, `Debug` / `Display` the bare number, the memo's `NodeId` reused, `CellId` in `control/queue.rs`; the steps driven by the compiler's errors through a bridge pair deleted at the end). Step 1 built: `NodeId`, `InletIdx` and `OutletIdx` in `crates/pdlang-front/src/ids.rs` (re-exported by `pdparse`), with the canvas methods, `succ`, `Patch::next_id` and the bridge pairs, no caller converted; the memo keys take the front end's `NodeId`, their own deleted. Step 2 built: `Edge::src_outlet`, `diag::Edge::outlet`, `Patch::outlet_ranks`' values and every outlet declaration are `OutletIdx`, no outlet bridge left. Step 3 built: `Edge::dst_inlet`, `diag::Edge::inlet` and the inlet declarations (the dispatch's and the lowering's parameters, the fan-out map's destinations, `WiresIn`, `InletOrder`'s key, the memo keys) are `InletIdx`, no inlet bridge left; its leftovers read by hand, the inlet constants typed through a `const fn` `from_u32` and the positions that are inlets typed, those computed as numbers or called with literal inlets kept `usize`, each with its reason (`docs/DESIGN-newtypes.md` step 3). Step 4 built: `CellId` in `crates/pdlang-control/src/control/queue/cell.rs` (re-exported by `control`, `Default` cell 0, `new` a `const fn`), every cell position of `QE` / `QStmt`, `QueuePlan`'s cell lists (the node half `usize` until step 5), the simulator's per-node cell maps and cell structs, the bound and range rules' cell sets and codegen's readers are `CellId`, a cell computed from another through `offset`; the bridges left are the seams with declarations still untyped (the interval and timing maps keyed by cells and locals alike, the gate pairs, `QueuePlan::mtabs`), each with its reason (`docs/DESIGN-newtypes.md` step 4). Step 5 built, the `NodeId` flip: `Node::index`, `Edge::src_node` / `dst_node`, `Patch::node`'s argument, the node-keyed `Patch` fields (`nonfinite_args`, `nesting`, `outlet_ranks`, `hv_outlets`, `tabosc_scalar_sigs`, `switched`' values, `pd_send_parts`) and the diagnostics' node fields and builders are `NodeId`, the flattening makes a box's index by `NodeId::in_canvas`, every other node declaration bridged (3,013 bridge lines, 2,732 non-test), the four sentinel numbers that fit no `NodeId` kept out of it (`docs/DESIGN-newtypes.md` step 5). Step 8 built, `control/desugar.rs`: its node declarations (the exported predicates' parameters, the node predicates, the work lists, `WrongOut`'s nodes) are `NodeId`, its fresh indices through `next_id` / `succ`, its canvas arithmetic through `canvas()` / `in_canvas`, its bridges 424 to 16, each a seam with an untyped declaration of steps 7 and 11 (`docs/DESIGN-newtypes.md` "Step 8 built"). Step 12 built: `lower/resolve.rs`' node declarations are `NodeId` (its signal resolvers' destination node, `sigmeth_carriers`, `switched_catch_sum`, the fresh `sig~` carriers through `next_id` / `succ`, its canvas reads through `canvas`), the order lists threaded from `build.rs` left `usize` for family 6, its 233 bridges each at another family's declaration (`docs/DESIGN-newtypes.md` "Step 12 built"). Step 9 built, `control/desugar/`'s ten files: their node declarations (the GUI method lowering's, the never-firing chains', the canvas methods', the savestate replay's, the ELSE loadbang and `else/init` builders') are `NodeId`, their fresh indices through `next_id` / `succ` / `past_last`, their `SUB_BASE` arithmetic through `canvas()` / `in_canvas`, their bridges 238 to 4, each a seam with an untyped declaration of steps 7 and 11 (`docs/DESIGN-newtypes.md` "Step 9 built"). Step 13 built: the node declarations of `lower/eval*`, `lower/sigexpr*`, `filters.rs` and `switch.rs` are `NodeId`, their `SUB_BASE` arithmetic through `NodeId::canvas` / `in_canvas` / `succ` / `Patch::next_id`, the exit keys and order lists left `usize`, their bridges 257 to 92, each a seam with families 6, 7, 11 or 14 (`docs/DESIGN-newtypes.md` "Step 13 built"). Step 11 built, control's libraries less `ext.rs` / `ext_q.rs` (step 11b): the node declarations of `hostgui.rs`, `host.rs`, `soundfiler.rs`, `elsereceiver.rs`, `makefilename.rs` and the other box libraries are `NodeId`, `GuiBox::node` kept `usize` for codegen's box table behind a typed `node_id`, their `SUB_BASE` arithmetic through `canvas()`, their fresh boxes through `next_id` / `succ`, the census's node rows 104 to 9 and their bridges 164 to 134, each a seam with families 7 or 10, codegen or a sentinel (`docs/DESIGN-newtypes.md` "Step 11 built"). Step 14 built: the node declarations of `lower/unit*` and `lower/delay*` are `NodeId`, their `SUB_BASE` arithmetic through `NodeId::canvas` / `ordinal` / `in_canvas` / `succ` / `Patch::next_id`, delay.rs' DSP sort left an integer graph (its group key a `usize` pair whose order the IR depends on), their bridges 358 to 73, each a seam with families 6, 7 or 11 or that sort (`docs/DESIGN-newtypes.md` "Step 14 built"). Step 7 built: the node declarations control's schedule keeps to itself are `NodeId`, its `SUB_BASE` arithmetic (11 lines) through `NodeId::canvas` / `in_canvas`, its bridges 349 to 303; the maps it shares whole with the simulators (edge, send, origin maps) stay for step 10, and the fields codegen reads stay `usize` seams (`docs/DESIGN-newtypes.md` "Step 7 built"). Step 6b built: the node declarations of the codegen pipeline (`compile.rs`, `midend.rs`, `lower/`'s build, plans, send / receive, hvcc order, memo, ABI, queue and kernel files) and the driver are `NodeId`, their `SUB_BASE` arithmetic through `NodeId::canvas` / `ordinal`, the front end left, codegen's bridges 640 to 184, each a seam with control's plans, the delay DSP walk, the unit and ext plans or the front end's places map (`docs/DESIGN-newtypes.md` "Step 6b built"). Step 10 built, control's simulators (`sim.rs`, `qsim.rs`, `prims.rs`, `symvals.rs`, `text.rs`) with the schedule's maps they take whole (the edge, bus, send, origin and phasor maps, `QSim`'s node-keyed cell maps): their node declarations are `NodeId`, the fresh remote-send boxes through `next_id` / `succ`, the bridges of the five files and the map files 552 to 186; the dispatch index, the bind serials and the overflow cell's key stay `usize`, and what codegen reads (`CtlOp`, `ControlPlan`'s lists, `SigCtl`, the queue program) is bridged inside the control crate (`docs/DESIGN-newtypes.md` "Step 10 built"). Step 11b built, `ext.rs` / `ext_q.rs`: their node declarations, `QExt::node` and `QSim::ext_inst`'s key are `NodeId`, their `SUB_BASE` arithmetic through `canvas()` / `succ`, their bridges 41 to 0 and codegen's `QExt::node` readers' 6 to 0 (`docs/DESIGN-newtypes.md` "Step 11b built"). Step 6a built, the front end: its node declarations (the sub-patch splices, the flattenings' let and drop lists, `BoxAt::node`, `LoadInfo::places` with the driver's copies) are `NodeId`, the flattenings' `SUB_BASE` arithmetic through `in_canvas` / `ordinal` and the parsers' numbering through `succ`, the front end's bridges 129 to 6 (the types' own), the driver's 34 to 46, its diagnostic placement (`Diagnostic::node`, the lead and field records, the node numbers read from a message's text) still `usize` and reading the typed places at the bridge (`docs/DESIGN-newtypes.md` "Step 6a built"). Seam step 15a built, the first control-to-codegen seam: `ControlPlan`'s `line~`, `phasor~`, `osc~` and `sig~` lists and `SigCtl::snaps` are `NodeId` with their writers and codegen's readers, the bridges of the edited files 112 to 98; the `QueuePlan` lists, `CtlOp`'s nodes, `ThrPlan::node` and `no_host_input` stay `usize` seams (`docs/DESIGN-newtypes.md` "Seam step 15a built"). Seam step 15b built: `QueuePlan::osc_cells`, `phasor_nodes` and `phase_cells` are `NodeId` with the queue builder's writers and codegen's readers, the bridges of the edited files 134 to 120; `QueuePlan::sig_cells` and the other `QueuePlan` lists stay `usize` seams (`docs/DESIGN-newtypes.md` "Seam step 15b built"). Seam step 15c built: `QueuePlan::vline_cells` and the `tab*` and `delr` cells are `NodeId` with the queue builder's writers and codegen's readers, the bridges of the edited files 117 to 106; the `QueuePlan` lists `lower/build.rs` reads and the queue's node records stay `usize` seams (`docs/DESIGN-newtypes.md` "Seam step 15c built"). Seam step 15d built: the driver's diagnostic placement (`Diagnostic::node` / `trigger`, the `Lead`, `Fields` and `CauseFields` records, the node numbers read from a message's text, the neutralising walk) is `NodeId`, the driver's bridges 46 to 0 (`docs/DESIGN-newtypes.md` "Seam step 15d built"). Seam step 15e built: the control crate's internal node families (`QDelay::origin`, the queue expansion's meta keys and made nodes, the bus and init ranks, the load-time fold lists, the loop-cell owner, `wires_in`'s edges, the simulator's depth-refusal and `until` walks) are `NodeId`, the bridges of the edited files 131 to 69 (`docs/DESIGN-newtypes.md` "Seam step 15e built"). Seam step 15f built: the delay DSP walk's nodes (its objects, connection ends, node-keyed maps, `PdDspWalk::order`, `pd_moved_vars`' key) are `NodeId`, its outlet-group key and canvas ids left `usize`, the bridges of the edited files 51 to 0 (`docs/DESIGN-newtypes.md` "Seam step 15f built"). Seam step 15g built: the nodes of the control plan's operations (`CtlOp`'s fields, `TAct::Sig`), the static simulator's lifted set and its `snapshot~` and `line~` inlet maps, and `lower/rt.rs`' lookups of them are `NodeId`, `ThrPlan::node`, `QueuePlan::sig_cells` and `line_block`'s node left `usize`, the bridges of the edited files 98 to 52 (`docs/DESIGN-newtypes.md` "Seam step 15g built"). Seam step 15h built: the timing bounds' cell maps, sets and walks (the exclusive gate pairs, the T4 walk's state and witnesses, Rule T's path, timestamp and sr cells) are `CellId`, `range_walk`'s interval maps left `u32`, the bridges of the edited files 97 to 29 (`docs/DESIGN-newtypes.md` "Seam step 15h built"). Seam step 15i built: the node lists of `QueuePlan` that `lower/build.rs` reads (`sig_cells`, `line_cells`, the filters' cells, `plain_host`, `tabsel_names`) and the queue's node records are `NodeId`, `QueuePlan::gui_first` and the keys of `range_walk`'s interval maps `CellId`, with their writers and codegen's readers, `no_host_input` and `ThrPlan::node` left `usize`, the bridges of the edited files 168 to 113 (`docs/DESIGN-newtypes.md` "Seam step 15i built"). Seam step 15j built: `no_host_input` of `ControlPlan` and `QueuePlan` with the host receiver lists that fill it, `recv_label`'s and `line_block`'s node and `ThrPlan::node` are `NodeId` at both ends, the `[else/receiver]` cells' key and learner `NodeId` and the cells it hands on `CellId`, `HostLess::recv` left `usize`, the bridges of the edited files 68 to 40 (`docs/DESIGN-newtypes.md` "Seam step 15j built"). Seam step 15k built: the static plan's inert receives (`HostLess::recv`), the key of `QSim::cell_of` (the overflow cell a field of its own), the listed GUI boxes' node (`GuiBox::node`, `node_id` deleted) and `pd_bind_serial`'s node are `NodeId` at both ends, the serials left numbers, the bridges of the edited files 68 to 25 (`docs/DESIGN-newtypes.md` "Seam step 15k built"). Seam step 15l built: the box both simulators post for (a bang into a class without a bang method, a `makenote`'s methods), the load-time name records and the nameless `value` folds' switches are `NodeId`, those folds' cells and the interval fold's (`RQ::Cell`, the write and fixed-cell memos, `QSim::fixed_cell`) `CellId`, the interval fold's `MemoKey` left `u32`, the bridges of the edited files 37 to 9 (`docs/DESIGN-newtypes.md` "Seam step 15l built"). Seam step 15m built: the node of `Signal::CFilt` and `Signal::Fexpr`, the delay readers' node and the delay lines' gates, the `tabosc4~` / `tabplay~` slot lookups, `region_switch_flag`, the `tabsend~` key helpers, the `random` box lists, the static simulator's `expr` and `line` maps, the timed plan's capped delays, `expand_values`' skip set and the static plan's sequence origins are `NodeId`, `QueuePlan::mtabs`' cells left `u32`, the bridges of the edited files 75 to 13 (`docs/DESIGN-newtypes.md` "Seam step 15m built"). Built: steps 1-14, 15a, 15b, 15c, 15d, 15e, 15f, 15g, 15h, 15i, 15j, 15k, 15l and 15m; left 15 (the bridges' removal; 143 bridge lines in 45 files, none in the driver) |
| O17 | Move `CompatMode` and shared types to a small base module (R1.1 Basic), `pdparse` re-exporting them so paths stay | low alone; the home of O14's `Diag` and O15's table | none | 0.3 | part-3 check | `crates/pdlang-front/src/pdparse.rs`, new `crates/pdlang-front/src/compat.rs` (or a base crate below the front end), `crates/pdlang-front/src/lib.rs` | built: `crates/pdlang-front/src/compat.rs` holds `CompatMode`, `Precision`, `Deviation`, `PDLANG_DEVIATIONS` and O15's `ModeRules`; `pdparse` re-exports `CompatMode` and `Precision`, so `pdparse::CompatMode` paths stay |
| O18 | Rename `slice0` to `lower`, with `git mv` (1.8) | medium: the name says nothing about the layer | low in output; every lower file moves, `tests/tools/sweep.py` and test names change | 1 | part-3 check; `cargo test` count; sweep rows unchanged | all of `crates/pdlang-codegen/src/lower/`, `crates/pdlang-codegen/src/lower.rs`, `src/lib.rs`, `src/main.rs`, `crates/pdlang-driver/src/driver/mod.rs`, 10 harness and 2 ci files, docs | **done**: `src/slice0.rs` / `src/slice0/` are `crates/pdlang-codegen/src/lower.rs` / `crates/pdlang-codegen/src/lower/`, the 144 `crate::slice0::` paths and the layering guard's KNOWN entries retargeted; output unchanged, the five gated baselines untouched because `tests/tools/sweep.py` keeps the row-name prefix `slice0_` |
| O19 | Test files named by feature, not by a development iteration's number (R2.6: 99 so numbered at the first measurement) | low-medium | renames test paths that other documents cite | 1-2 | `cargo test` count unchanged | the numbered test files and the files declaring them | **done.** Every test file is named by the feature it tests: 442 test files (`tests.rs` / `*_tests.rs`), none numbered (137 of 362 still were at the re-measure; part 2: 99 of 125) |
| O20 | One IR form of `x_acoustics` (D3) | low: about 65 lines in each of two files | the merged form renames IR values in one of the two paths; part 3 needs irdiff identical | 0.2 | llvm-diff showing value renames only, if that is accepted | `crates/pdlang-codegen/src/lower/kernels.rs`, `crates/pdlang-codegen/src/lower/queue_gen.rs` (churn 0/10 both) | later: needs a value-name-only irdiff DIFF to be accepted; the three copies are still there (`crates/pdlang-control/src/control/ops.rs:737`, `crates/pdlang-codegen/src/lower/kernels.rs:1915`, `crates/pdlang-codegen/src/lower/queue_gen.rs:4056` at the re-measure) |
| O21 | A `[lints]` table in `Cargo.toml` (R2.7) and clippy `cognitive_complexity` / `too_many_lines` as a gate | low until counts fall | none | 0.2 | quick gate | `Cargo.toml`, the crates' `Cargo.toml` | the `[lints]` part **done** with O13: every workspace `Cargo.toml` has `[lints.rust]` `unreachable_pub = "warn"`. The clippy gate stays later: O7 is done, yet the counts rose to 31 / 195 (1.3), so a gate needs O27's splits first or an allow-list of today's functions |
| O22 | One name per function: `lower::queue_census` (the chain + census) vs `control::queue_census` (1.5 D5) | low | none | (in O5) | as O5 | `crates/pdlang-codegen/src/lower/signal.rs`, `src/main.rs` | **done** (with O5): lower's is `queue_refusal_census` |
| O23 | A crate split (front end / control / codegen / driver) (R1.4, R2.1); this is where the `codegen` / `lower` module separation lands | low now: build time is seconds (R2.1) | medium: manifests, paths | 2+ | part-3 check | `Cargo.toml`, all | **done**: control names no `lower` in non-test code (the cyclone predicates in `crates/pdlang-control/src/cyclone_classes.rs`, the `expr~` / `fexpr~` box checks in `crates/pdlang-front/src/expr/boxes.rs`, `KNOWN` empty); the front end, control, codegen and command-line driver are the workspace crates `crates/pdlang-front`, `crates/pdlang-control`, `crates/pdlang-codegen` and `crates/pdlang-driver`, re-exported by the root crate, whose `src/main.rs` is a thin `pdlang` binary forwarding to the driver (1.1) |
| O24 | `ci/run.sh` split by tier (1.9) | low for the refactor's goals | low; a shared file every gate change edits | 1 | each tier's output identical | `ci/run.sh` | later, last: `ci/run.sh` is 1,026 lines (part 2: 2,025; its probe legs moved into the compliance suite, `tests/README.md`), still one file at the re-measure, and every gate change edits it |
| O25 | One simulator for the static and queue paths' message semantics (`Sim` / `QSim`, 1.5 D6-D9) | medium for new objects | high: the two paths are proven against hvcc and libpd separately; a redesign, not a refactor | many | - | `crates/pdlang-control/src/control/sim.rs`, `qsim.rs`, `timed.rs` | **no** for this refactor |
| O26 | cargo-machete / cargo-udeps as a gate (R3.7) | none (1 dependency) | - | - | - | - | **no** |
| O27 | Split the next hot functions as O7 did, one per step (1.3 at the re-measure): `Sim::send_inner` (rca cog 286, the static twin of the split `QSim::send_inner`), `eval_node` (200), `bq_host_targets` (195), `QMachine::walk` (194), `QGen::stmts` (166), `lower_pd_iemgui_methods` (203); not `emit_block_loop` (715: block processing's, O12) | high: the same as O7's, new objects add their arms here and these grew most since part 2 | low-medium, as O7: arm order and fall-through kept; each in a file new objects edit | 1 per function | part-3 check; rca and clippy before / after | `crates/pdlang-control/src/control/sim.rs`, `crates/pdlang-codegen/src/lower/eval.rs`, `crates/pdlang-control/src/control/build_queue.rs`, `crates/pdlang-control/src/control/queue.rs`, `crates/pdlang-codegen/src/lower/queue_gen.rs`, `crates/pdlang-control/src/control/desugar/iemmeth.rs` | **done**: `bq_host_targets` done (the receiver loop and eleven functions, O7's paragraph; cog 195 -> 2, largest `bq_host_pd_opts` 22, none over clippy's `cognitive_complexity` or `too_many_lines`); `Sim::send_inner` done (a dispatcher and fourteen functions, its paragraph in 1.3; cog 288 -> 16, largest `send_bus` 25, none over clippy's bounds); `lower_pd_iemgui_methods` done (a dispatcher and fifteen functions, its paragraph in 1.3; cog 203 -> 7, largest `wire_route` 16, none over clippy's bounds); `eval_node` done (a dispatcher and twenty-nine functions, its paragraph in 1.3; cog 200 -> 2, largest `eval_minmax_cmp` and `eval_clip` 15, none over clippy's bounds); `QMachine::walk` done (a dispatcher and fifteen functions, its paragraph in 1.3; cog 194 -> 5, largest `walk_pd_clock` and `walk_sched` 16, none over clippy's bounds); `QGen::stmts` done (a dispatcher, twenty-six family functions and three for the tails of arms over 100 lines, its paragraph in 1.3; cog 166 -> 3, largest `stmt_print` 14, none over clippy's bounds) |
| O28 | Narrow the control and codegen crates' `pub` surface to what the other crates use: lower every `pub` to `pub(crate)` and raise back what the workspace build names, as section 4's control pass did | medium: the crate boundary says what each crate offers; `unreachable_pub` cannot see a `pub` item another crate could use but does not | none in output (visibility only); wide but mechanical, driven by the compiler | 1 per crate | all-targets workspace build and clippy clean; release irdiff identical not needed if only visibility changes (the diff says so) | every non-test file of `crates/pdlang-control/src/` (713 `pub` lines at the re-measure), then `crates/pdlang-codegen/src/` (89) | **done** (section 4's last paragraph): control first; codegen 107 -> 85 `pub` lines in its non-test files (10 of them `pub mod` / `pub use`, kept), the visibility-only diff checked by deleting the visibility tokens from both sides; the front crate (`crates/pdlang-front/src`, 390 `pub` lines) is not narrowed, no row is ranked for it |

## 4. Order of the steps left, and the steps built

**What is left, in order** (at the re-measure; every step under 3.1's check):

1. **O28, the control and codegen crates' `pub` surface**, done (control first, then codegen; one change each). Ranked
   first: visibility only, so output cannot move, and it edits declarations, never an arm's body, so it can run beside
   new-object work; each later step then sees each crate's real boundary. Its shape is the control pass described at the end
   of this section, carried to every item.
2. **O27, the next hot functions**, done: `bq_host_targets` (O7's paragraph), `Sim::send_inner`,
   `lower_pd_iemgui_methods`, `eval_node`, `QMachine::walk` and `QGen::stmts` (their paragraphs in 1.3) are split.
   `emit_block_loop` stays with block processing (O12).
3. **O9, then O11**: O9, the plan built before lowering and passed in, and O11, one settings value for the graph
   builders, are done (the last two paragraphs of this section); O11's block size and `lower/abi.rs` part come with
   block processing.
4. **O17** and **O15** are done: O15's table holds all fourteen question families (atom reading, expr dialect,
   control arithmetic, refusal text, order of evaluation, the clock, the DSP graph shape, the host interface, the DSP
   kernel, the arrays and tables, the control route, a message into a signal object's inlet, the message rules and
   the object model of a class, `docs/DESIGN-mode-rules.md` section 4 steps 1-14); next **O14**, built in the order
   of `docs/DESIGN-diagnostics.md` section 3 (the type switch crate by crate, then one error family per step, smallest
   first, then the other fields), its first step `Diag` and the driver's boundary (that section's step 1); then
   **O16**, designed, see `docs/DESIGN-newtypes.md`: built in the order of its section 3 (the types, then the outlet,
   inlet and cell kinds, smallest first, then the node flip, which runs with no other change to `crates/`, then the
   node propagation one family per step, from the front end to the lowering, then the bridge's removal).
5. The rest when their condition holds: O10 after O9; O21's clippy gate after O27; O20 once
   a value-name-only IR diff is accepted; O24 last; O12 with block processing.

O6 is not a step of its own (its row): `t4.rs`'s tests and `range.rs`'s mutants go first, before any
step that moves their code. Each O27 split reads its file's suite line coverage first, as O7 did (at the re-measure: `lower/eval.rs` 98.6 %, `lower/queue_gen.rs` 97.5 %, `control/build_queue.rs` 91.8 %, `control/sim.rs`
87.0 %, `control/desugar/iemmeth.rs` 85.0 %; `control/queue.rs` 15.8 %, as it holds the reference machine `QMachine`
that the unit tests run against the JIT (1.5 D6-D9) and the suite's compiles barely reach, so `QMachine::walk`'s
split is checked by `cargo test`, not by the suite).

**The steps built.** O1 + O2 + O3 (step 1, guard rails: `tests/tools/check_layers.py` with its test and a quick-gate
leg, `rustfmt.toml` with `style_edition = "2021"`, `build_module_from_text` removed, one copy of `strip_width` /
`split_records`), O4 (step 2, `crates/pdlang-codegen/src/compile.rs`), O5 + O22 (step 3, `front_end_passes`; its
tests in `crates/pdlang-codegen/src/lower/passes_tests.rs` compare the old chains with the pass list on every corpus
row in three modes), O7 (one function per step, 1.3), O8 (explicit imports in both families and both roots'
facades), O18 (`slice0` -> `lower`), O13 (`pub(crate)` + the library API) and O23 (the crate split, 1.1). Their
state is in their rows (3.2) and in 1.1, 1.3 and 1.5.

The control crate's `pub` surface is narrowed to what the other crates use: every `pub` in `crates/pdlang-control/src`
was lowered to `pub(crate)` and the all-targets workspace build and clippy raised back only what another crate names
(its test code included), the type of a kept `pub` field or signature (`private_interfaces`), the declaration behind a
kept `pub use` (E0364) and three `pub use` members that would be unused imports (`timer_value`, `ts_eval`,
`cell_range_value`, later dead-code candidates). The items narrowed are `random_step`, `pd_random_step`,
`pd_line_value` / `pd_line_done` / `pd_line_go` (definitions and re-exports), the `build_queue` module and
`TimedPlan::act` / `leaf_at`; the rest of the surface the crate split raised is named by codegen, the driver or the
root crate's tests.

The codegen crate's is narrowed the same way: of its 107 `pub` lines in `crates/pdlang-codegen/src` (non-test files),
85 stay `pub` and 22 are `pub(crate)`: `mark_minmax_nnan`, `imports_extrt`, `with_extrt`, `hostmath`'s `HOST_INTRINSICS` /
`HOST_PREFIX` / `host_name` / `import_host_maths`, `ARM_CPUS_WITH_MIN_MAX` / `ARM_CPUS_WITH_DOUBLE`,
`emit_object_for_triple_mode`, `emit_native_object_cpu` / `emit_native_object_mode`, `midend::run`, `mark_optsize`,
`mark_nounwind`, `no_runtime_unroll`, `cap_runtime_unroll`, `TICK_RUN_SPLIT_MAX_INSTS`, `split_tick_runs` and the
three fields of the crate-private `HostBox`. The driver names the rest (every `compile::Request` field, as it builds the
struct), except: nine items only the root crate's `src/lib.rs` re-exports name (`build_module_from_graph_seeded`,
`hv_noise_init_state`, `emit_arm_object` / `_opt` / `_cpu`, `emit_native_object` / `_opt`, `emit_object_for_triple` /
`_opt`; the library API), `compile::entry_sym`, named only by a driver doc link, and `compile::write_object`, which
only `compile/extrt_tests.rs` calls (narrowed, it is dead code in the library build; a later dead-code candidate). The
front crate (`crates/pdlang-front/src`, 390 `pub` lines) is not narrowed: no row is ranked for it.

The control plan is built before the lowering (O9). A graph build is two stages: the plan stage,
`compile::plan_graph(patch, &settings)`, and the lowering of its result, `lower::build_planned_module(ctx, name, &plan,
&settings)`; `compile::build` calls both, and the public builders (`build_module_from_graph` and the rest)
are the same two calls, so their signatures and their ~300 test call sites are unchanged. The plan stage is the prefix
of the old build up to the control and s~ / r~ plans, in the old order: `plan_front` (`-fhost-gui`'s host options, then
`front_end_passes` with its warnings, the `/~` scalar list, the lagged `inlet~`s, the non-finite argument refusal, the
signal loop refusal and the tabosc4~ pre-queue refusals), `ControlPlan::build` of `PlanFront::ctl_patch` (in compile.rs,
so `lower/build.rs` builds no plan), and `plan_finish` (the plan's warnings and `SendRecvPlan::build`, holding it, and
the ctx ABI's `adc~` count). As the split falls where the old build had already run every check before the plan and
emitted nothing after it before the lowering, each warning is emitted when it is found, as before, with no warning held
and replayed. Each stage runs under the build's `-fhost-gui` host options (`PlanFront::run`: the control layer reads
them while it plans, the ctx tail while it lists the boxes) and turns its refusal into the mode's words, as the one
wrapper around the old build did. `GraphPlan` holds the front end's patch (the signal walk's, the lagged one when
there is one), the control plan inside the `SendRecvPlan` and the ABI; it needs no LLVM context, so a control-plan
test can stop at `plan_graph`. `build_module_from_graph_opts` and its ctx twin, which only tests call now, are
`#[cfg(test)]`.

The build values both stages read besides the patch are one value (O11), `compile::BuildSettings`: the ABI, the
`noise~` seeds and the maximum sample rate. `compile::build` makes it once per compile (`Request::settings`); each
public builder makes it from its own arguments, so the builders' signatures and their test call sites are unchanged.
The plan stage reads the ABI (`plan_front` turns it into the plan's `StateAbi`, which the phases that pick where state
lives take from the plan); the lowering (`build_planned_module`, `build_graph_module_inner`) passes the settings to
the phases that read the seeds or the rate: `bgm_fma` (each delay table's capacity), `bgm_noise_inits`,
`bgm_osc_steps` (pdlang mode's one-word `osc~` choice) and `bgm_finish`, which hands the rate on to
`emit_ctx_process` (signature unchanged). The mode stays the patch's `compat` (`compile::build` sets it on the loaded
patch and every crate reads it from there), and the opt level stays the midend's, run after the build. The type is crate-private:
no caller outside the codegen crate builds a graph with it. Block processing adds the block size to it and moves
`lower/abi.rs`'s entry emitters and `emit_block_loop`'s parameters onto it; the `too_many_arguments` count did not change with this
step (147 lines in non-test code), as each phase traded one argument for the settings value.

## 5. What part 2 did not measure

- The real build-time cost of an edit (part 1 measured `touch` only, R2.1).
- `src/main.rs` / `crates/pdlang-driver/src/driver/` coverage (the binary's tests are not in `cargo test --lib`).
- The question each `follows_pd()` site asks (part 2 read the grep lines; the classification since is
  `docs/DESIGN-mode-rules.md`).
- Whether `ControlPlan::build`'s `lower_hv_init` re-run (D1c) is a no-op on an already-lowered patch was not measured
  here; 1.5 D1c has the measurement: it is not a no-op, it refuses `p85_hv15.pd` in the pd modes after `desugar_gui`.
  Running `lower_hv_init`'s `__hv_init`-send check once after `desugar_gui` in `front_end_passes` would drop the
  re-run; it needs a change in `crates/pdlang-control/src/control/plan.rs`.
