# pdlang architecture: measured state, target and ranked refactor steps (milestone M8, part 2)

Status: written in cycle 155 (B-OP8) from part 1's research, `docs/RESEARCH-architecture.md` (cited as "R" and a
section number, e.g. R1.1). Part 3, the implementation, follows the steps in section 4 under the rules of R "Part 3"
(repeated in 3.1). Today's module-by-module guide stays `docs/DESIGN-modules.md`; this page is the evaluation.

**Where the numbers come from.** Every number below was measured on project master **044c6bf6** (cycle 154's merge,
`src/` tree 8d1939cf) unless it names another commit. Evidence paths are relative to
`35ea9b65:harness/evidence/architecture/part2/` (written `P2/`); its `README.md` has each command. Numbers part 1 measured
and part 2 did not re-run name their commit and their file in `35ea9b65:harness/evidence/architecture/`. Every `file:line`
was checked with grep on 044c6bf6 (`P2/dup_sites.txt` holds the grep output; the hot-spot lines come from
`P2/s3_rca.txt` and `P2/s3_clippy.txt`). Cycle 154 (`value`) moved `crates/pdlang-control/src/control/` by 525 lines between part 1's
e9e1e6d4 and 044c6bf6; where that changed a ranking, the text says so.

## 1. The current architecture, measured

### 1.1 Module map and layering

One crate, library + binary. The library (`src/lib.rs`, every top-level module declared `pub mod`)
holds the compiler; the binary (`src/main.rs`) adds the internal `render-emit-*` / `dev` commands and owns the public
CLI module `crates/pdlang-driver/src/driver/` (cargo-modules reports `crates/pdlang-driver/src/driver/mod.rs` as a library orphan for this reason,
`P2/s3_modules.txt`). The `pub mod` lines are `src/lib.rs:21-30`.

| Layer | Modules | Files / lines (all .rs, tests incl.) | Uses (item edges, non-test) |
|---|---|---|---|
| front end | `pdlex`, `pdtree`, `pdparse`, `expr` | 1 / 1,266; 2 / 5,269; 1 / 1,732; 5 / 2,893 | `pdtree -> pdlex` 22, `pdtree -> pdparse` 16 |
| control | `control` (`crates/pdlang-control/src/control.rs` + 84 files) | 85 / 42,077 | `-> pdparse` 400, `-> expr` 6; `-> lower` 10 by full path (cycle 157, below) |
| lowering / codegen | `lower` (`crates/pdlang-codegen/src/lower.rs` + 80 files) | 81 / 54,075 | `-> pdparse` 138, `-> control` 84, `-> expr` 33 |
| mid-end, targets | `midend`, `lib` | 1 / 206; 1 / 396 | (LLVM only) |
| drivers | `src/main.rs`, `crates/pdlang-driver/src/driver/` | 1 / 674; 5 / 2,890 | the whole library |
| tables | `vanilla_classes` | 1 / 323 | - |

Files / lines: `P2/measure.txt` section 1. Edges: `P2/s3_modules.txt` "item 'uses' edges between top-level modules".

- **The top-level graph is acyclic**: 0 cycles between top-level modules
  (`P2/s3_modules.txt`). The front end uses only itself. `control` named `lower` through cycle 176: cycle
  157's `harness/check_layers.py` found 10 non-test uses by full path,
  `crate::lower::sigexpr::{pd_sig_expr_box, sig_expr_box, pd_fexpr_box}` and
  `crate::lower::is_cyclone_signal_class` in `crates/pdlang-control/src/control/classes.rs`, `crate::lower::is_cyclone_bitwise` /
  `is_cyclone_comparison` in `crates/pdlang-control/src/control/desugar.rs` and `crates/pdlang-control/src/control/params.rs`. Cycle 177 (O23 step 1)
  moved those predicates below `control`: the cyclone box-name predicates to `crates/pdlang-control/src/cyclone_classes.rs` (plain
  name tables, no `lower` enum) and the `expr~` / `fexpr~` box checks to `crates/pdlang-front/src/expr/boxes.rs`, retargeted the
  10 uses and emptied the guard's `KNOWN` list. **`crates/pdlang-control/src/control.rs` + `crates/pdlang-control/src/control/` now name no `lower` in
  non-test code** (`harness/check_layers.py` exits 0 with `KNOWN` empty; the remaining `crate::lower` hits are
  all in `*_tests.rs`). The crate split (O23 proper) can now put `control` below codegen. **Cycle 182 (O23 proper, step 1, w1-frontcrate):** the front end is the workspace crate `crates/pdlang-front` (no dependency, no LLVM);
  the root crate re-exports `expr`, `pdlex`, `pdparse` and `pdtree` under their old paths, and
  `harness/check_layers.py` scans the front end's files under `crates/pdlang-front/src/`.
  **Cycle 185 (O23 proper, step 2, w1-ctlcrate):** the control layer is the workspace crate
  `crates/pdlang-control` (depends on `pdlang-front`, no `lower` / LLVM); the root crate re-exports
  `control` and `cyclone_classes` under their old paths, and the guard's control rule scans
  `crates/pdlang-control/src/control.rs` + `control/`. Output is byte-identical in all three modes.
  The lowering / codegen layer is the workspace crate `crates/pdlang-codegen` (`lower`, `midend`, `compile`
  and the target emitters; depends on `pdlang-front` and `pdlang-control`), re-exported by the root crate.
  **The command-line driver is the workspace crate `crates/pdlang-driver`** (lib `pdlang_driver`: the public
  clang-style CLI `crates/pdlang-driver/src/driver/` and the internal `render-emit-*` / `dev` commands in `src/lib.rs`, entry point
  `main_entry`; depends on the front, control and codegen crates and on inkwell). The root crate keeps only the
  lib re-exports and the thin `pdlang` binary (`src/main.rs`, forwarding to `pdlang_driver::main_entry`), so the
  binary's name and path are unchanged; CLI output and IR are byte-identical in all three modes.
- **`inkwell` stays below the line**: in non-test code only `src/lib.rs`, `src/main.rs`, `crates/pdlang-codegen/src/midend.rs`,
  `crates/pdlang-driver/src/driver/mod.rs`, `crates/pdlang-driver/src/driver/header.rs` and `crates/pdlang-codegen/src/lower/` name it (since cycle 156 also `crates/pdlang-codegen/src/compile.rs`,
  step 2); `crates/pdlang-control/src/control/` has it in 4 test files only
  (`P2/measure.txt` section 2). This is the R1.4 / R2.1 invariant "the front end and the control planner know
  nothing of LLVM", checked since cycle 157 by `harness/check_layers.py` (front end: no `lower`, `inkwell` or
  `crate::control`; non-test `control/`: no `lower`, no `inkwell`; cycle 177 (O23 step 1) emptied the guard's
  `KNOWN` list), a quick-gate leg once
  `35ea9b65:harness/evidence/layers-cycle157/ci-run-quick.patch` is applied.
- **Inside `control/` and `lower/` there is no layering to see.** cargo-modules finds one strongly connected
  component per family (26 and 17 modules; 23 and 15 without the re-exporting roots) and 358 two-way module pairs
  (`P2/s3_modules.txt`). The cause is the glob facade, not real cycles: 24 non-test files in `crates/pdlang-control/src/control/` and 16 in
  `crates/pdlang-codegen/src/lower/` start with `use super::*;`, and the roots re-export 22 (`crates/pdlang-control/src/control.rs`) and 4 (`crates/pdlang-codegen/src/lower.rs`)
  children whole with `pub use x::*;` (`P2/dup_sites.txt`, last two sections). Every file sees every sibling's items.
- **Visibility**: 668 `pub` items, 8 `pub(crate)`, 547 `pub(super)`, 41 `pub(in ..)` in non-test code;
  `control` alone has 417 `pub` (`P2/measure.txt` section 3). Because `src/lib.rs` exports every module, all 668 are
  public API, and rustc's dead-code lint cannot see an unused one (the dead `build_module_from_text`, 1.4, removed
  in cycle 157).

### 1.2 File sizes

184 `.rs` files, 111,801 lines, 4.67 MB, 42,357 lines (38 %) in test files (`P2/measure.txt` section 1); 93,671
code lines by tokei (`P2/s3_tokei.txt`). 26 files are over 45 KiB; the largest are `crates/pdlang-codegen/src/lower/tests.rs`
287.9 KiB / 7,532 lines (one test module), `crates/pdlang-front/src/pdtree.rs` 220.8 KiB / 4,990, `crates/pdlang-codegen/src/lower/queue_init.rs` 119.6 KiB /
3,091, `crates/pdlang-codegen/src/lower/build.rs` 118.7 KiB / 2,658, `crates/pdlang-codegen/src/lower/queue_gen.rs` 114.9 KiB / 2,398, `crates/pdlang-control/src/control/qsim.rs`
102.6 KiB / 2,302 (`P2/measure.txt` section 1). `crates/pdlang-control/src/control/desugar.rs` grew from 90.3 to 96.8 KiB in cycle 154.

### 1.3 Complexity hot spots

**Re-measured on 2efa0db5d** (cycle 385; scripts and outputs in the loop repo's `evidence/cycle385/`, written
`E385/` here: `rca_tree.sh` + `rca_sum.py` -> `rca_tree.txt`, `clippy_cx.sh` + `clippy_sum.py` -> `clippy_cx.txt`).
The files are the 110 non-test `.rs` files under `crates/*/src/` and `src/` (not `tests.rs` / `*_tests.rs`, nor the
two `#[cfg(test)]` modules `lower/abi/test_proc.rs` and `lower/test_send.rs`; inline `#[cfg(test)]` modules inside a
file are counted, as part 2 did). rust-code-analysis-cli 0.0.25 (`cargo install --locked`, in the image), metrics
`cognitive.sum`, `cyclomatic.sum`, `loc.sloc`, "over" meaning strictly greater: **3,452 named functions; 227 over
cognitive complexity 25, 301 over cyclomatic 25, 247 over 100 source lines** (part 2 on 044c6bf6: 3,885; 111 / 127 /
118). rca 0.0.25 also reports each closure as a function named `<anonymous>` (6,555; 5 / 3 / 3 over the bounds):
they are left out of every count here. clippy's own scoring (the image's clippy, `cargo clippy --workspace --lib
--bins -- -W clippy::cognitive_complexity -W clippy::too_many_lines`, default thresholds 25 and 100, fresh target dir):
**31 functions over `cognitive_complexity`, 195 over `too_many_lines`** (part 2: 21 / 96). The tree has grown since
part 2 (the non-test files hold 152,029 lines), so the counts rose although every split below lowered its function.

| Function | file:line (2efa0db5d) | cog / cyc / lines (rca) | clippy cog / lines | Who changes it |
|---|---|---|---|---|
| `emit_block_loop` | `crates/pdlang-codegen/src/lower/abi.rs:382` | **715 / 398 / 2,373**; 394 / 191 / 1,384 at part 2 | 209 / 2,053 (part 2: 126 / 1,212) | B111 |
| `Sim::send_inner` | `crates/pdlang-control/src/control/sim.rs:2217` | **286 / 193 / 559** (not in part 2's table) | 46 / 499 | D5 |
| `lower_pd_iemgui_methods` | `crates/pdlang-control/src/control/desugar/iemmeth.rs:874` | **203 / 156 / 429** (new since part 2) | 47 / 400 | D5 (GUI methods) |
| `eval_node` | `crates/pdlang-codegen/src/lower/eval.rs:26` | **200 / 233 / 1,795**; 97 / 145 / 1,204, 11 parameters at part 2 | 82 / 1,490 (part 2: 40 / 982) | D5 (8 of 10) |
| `bq_host_targets` | `crates/pdlang-control/src/control/build_queue.rs:2229` | **195 / 85 / 301**; 22 / 10 / 53 at its cycle-161 split | 44 / 239 | D5 |
| `QMachine::walk` | `crates/pdlang-control/src/control/queue.rs:2281` | **194 / 162 / 580** (not in part 2's table) | 60 / 532 | D5 |
| `QGen::stmts` | `crates/pdlang-codegen/src/lower/queue_gen.rs:915` | **166 / 168 / 1,809**; 101 / 104 / 1,248 at part 2 | 55 / 1,677 (part 2: 35 / 1,166) | D5 |
| `QSim::send_inner` | `crates/pdlang-control/src/control/qsim.rs:2615` | **93 / 112 / 222**; 36 / 54 / 98 after the cycle-160 split; 400 / 436 / 1,057 before | under 25 / 195 | D5 (5 of 10) |
| `build_graph_module_inner` | `crates/pdlang-codegen/src/lower/build.rs:537` | **5 / 29 / 175**; 0 / 13 / 125 after the cycle-162 split; 375 / 417 / 2,383 before | under 25 / 146 | D5 (6 of 10) |
| `resolve_edge` | `crates/pdlang-codegen/src/lower/resolve.rs:418` | **14 / 17 / 77**; 9 / 39 / 204 after the cycle-159 split; 389 / 492 / 1,722 before | under both | D5 (4 of 10) |
| `build_queue_with` | `crates/pdlang-control/src/control/build_queue.rs:880` | **4 / 15 / 57**; 0 / 9 / 37 after the cycle-161 split; 448 / 317 / 1,153 before | under both | D5 (4 of 10) |
| `DelayPlan::build_in` | `crates/pdlang-codegen/src/lower/delay.rs:1905` | **4 / 17 / 31**; 2 / 16 / 25 after the cycle-163 split; 195 / 165 / 518 before | under both | D5 (5 of 10) |
| `ControlPlan::build_mode_core` | `crates/pdlang-control/src/control/plan.rs:916` | **1 / 10 / 53**; 1 / 10 / 49 after the cycle-171 split; 270 / 296 / 855 before | under both | D5 (8 of 10) |

Bold: 2efa0db5d (`E385/rca_tree.txt` "hot-spot table" and "every function over cognitive 25"; clippy cells from
`E385/clippy_cx.txt`, "under" = not flagged). The seven O7 functions stay split: none is back over clippy's
`cognitive_complexity`, but `QSim::send_inner` and `build_graph_module_inner` have grown past 100 lines again as D5
added dispatcher arms. The new top of the list is the code no split has touched: `emit_block_loop` (about doubled
since part 2), `Sim::send_inner` (the static simulator's twin of the split `QSim::send_inner`, 1.5 D6-D9),
`eval_node`, `QGen::stmts`, `QMachine::walk`, and two functions the split left as family functions and D5 then grew,
`bq_host_targets` (cog 22 -> 195) and `lower_pd_iemgui_methods`. Next on rca's list: `Sim::prim` 159,
`timing_bound_count_why` (`t4.rs`) 139, `pd_sigmeth_inlets` (`desugar.rs`) 136, `pdtree` `expand` 132.

"Who changes it": "x of 10" is the number of accepted cycles 145-154 whose merge changed the file
(`P2/src_churn.txt`); "D5" alone, a file D5 work edits, not counted. Per crate on 2efa0db5d (`E385/rca_tree.txt`):
`pdlang-control` 1,674 functions, 125 over cognitive 25; `pdlang-codegen` 1,134 / 67; `pdlang-front` 375 / 27;
`pdlang-driver` 268 / 8 (part 2 per module: `control` 1,609 / 58, `lower` 1,421 / 31, `pdtree` 323 / 8). Files with
most functions over 25: `crates/pdlang-control/src/control/qsim.rs` 18, `crates/pdlang-control/src/control/desugar.rs`
17, `crates/pdlang-front/src/pdtree.rs` 12, then 8 each in `control/sim.rs`, `control/prims.rs`, `control/bounds.rs`,
`control/text.rs` and `crates/pdlang-codegen/src/lower/build.rs`. 125 `#[allow(clippy::too_many_arguments)]` lines in
the non-test files (`E385/census.txt` O11; part 2: 43).

The figures in the per-split paragraphs below are at each split's commit, and their `file:line` are pointers to the
function, not current offsets.

The hot spots are where D5 adds each object: an object's arm goes into `resolve_edge`, `eval_node`,
`QSim::send_inner` or `build_mode_core`, so they grow every cycle (`QSim::send_inner` +45 lines for `value`).

`resolve_edge` (O7, cycle 159) is now a dispatcher: the `*~` hv2ir deletes, then one `match` on the class in the old
arm order with every guard (`expr~` / `fexpr~` still call `sigexpr` there, the unknown-class error stays there), each
arm calling the family function that holds its old bodies. rca cog / cyc / lines of each (`resolve.rs`, same file):
`resolve_source` (`osc~` `phasor~` `line~` `adc~` `sig~` `noise~`) 86 / 116 / 396, `resolve_binop` (`*~` `+~` `-~`
`/~` `max~` `min~` `pow~`) 1 / 23 / 158, `resolve_table` (pd-mode `tabread~` `tabread4~` `tabosc4~` `tabplay~`) 29 /
39 / 150, `resolve_range` (`clip~` `wrap~`) 10 / 19 / 127, `resolve_simple_filter` (`lop~` `hip~` `bp~`) 35 / 54 /
217, `resolve_math` (`abs~` `exp~` `q8_sqrt~` `mtof~` `dbtopow~` `dbtorms~` `ftom~` `powtodb~` `rmstodb~`
`samphold~` `cos~` `sqrt~`) 39 / 53 / 242, `resolve_raw_filter` (`rpole~` `rzero~` `rzero_rev~` `biquad~` `cpole~`
`czero~` `czero_rev~` `vcf~`) 98 / 104 / 444 (1 / 6 / 23 after the cycle-166 split, below), `resolve_receive_delay` (`r~` `receive~` `catch~` `delread~` `vd~`
`delread4~`) 33 / 32 / 135, `resolve_cyclone` (the cyclone binops, `bitnot~`, unary maths and trig) 53 / 47 / 206,
`resolve_sig_let` (a sub-patch `inlet~` / `outlet~`) 3 / 4 / 34. A new object's arm goes in its family's `match` and
gets one dispatcher line. Release irdiff identical in all three modes (`35ea9b65:harness/evidence/resolve-cycle159/RESULTS.md`).

`QSim::send_inner` (O7, cycle 160) is now a dispatcher too: its depth / empty-message checks, then one test per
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
and gets one dispatcher test. Release irdiff identical in all three modes
(`35ea9b65:harness/evidence/sendinner-cycle160/RESULTS.md`).

`build_queue_with` (O7, cycle 161) is now the sequence of its phases, each a function in the same file in the order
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
targets `bq_init_target` 1 / 3 / 12, `bq_host_targets` 22 / 10 / 53, `bq_env_targets` 11 / 10 / 48,
`bq_snap_targets` 3 / 4 / 33, `bq_thr_targets` 3 / 5 / 36, `bq_tabpd_targets` 3 / 4 / 28, `bq_delay_bodies` 6 / 8 /
34; the plan `bq_finish` (flush refusal) 7 / 9 / 53, `bq_ext_cells` 24 / 21 / 65, `bq_delay_bounds` (the bound fixed
point, slots) 65 / 44 / 147, `bq_timing_bound` (the timing-rule ladder) 16 / 16 / 49, `bq_plan` 2 / 18 / 95. A new
queue object's cells go in its family's cells function, its targets beside the other target functions, a new timing
rule in `bq_timing_bound`. Crate functions over cog 25: 129 before and after. Release irdiff identical in all three
modes (`35ea9b65:harness/evidence/bqwith-cycle161/RESULTS.md`).

`build_graph_module_inner` (O7, cycle 162) is now the sequence of its phases too, each a function in the same file
in the order it runs (split in place as `build_queue_with`: every statement keeps its order within its phase, so
refusals are tried and slots, globals and instructions emitted in the old order). Shared state goes through
`BgmIr` (the module, builder, state allocator, `sr`, the scalar types), the resolved-signal structs `BgmFb`, `BgmSc`,
`BgmTabs`, `BgmSigs` and `BgmDel`, `BgmOscSteps` and `BgmFilt` (what the filter families read). rca cog / cyc /
lines of each (`build.rs`, same file): before the module `bgm_plan_prints` 1 / 13 / 20 (1 / 15 / 22 by rca 0.0.25
on 2efa0db5d, `E385/rca_tree.txt`), `bgm_dac` (non-finite args, the dac~ lookup) 0 / 3 / 5, `bgm_plans` (tabosc4~
pre-queue refusals, control plan and warnings, s~ / r~ plan) 21 / 17 / 80 (23 / 18 / 89 on 2efa0db5d), `bgm_roots` (the output channels, several dac~s, root `switch~`) 27 / 30 / 114, `bgm_feedback`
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
goes in its family's `match` and gets one dispatcher pattern. Crate functions over cog 25: 129 before and after
(`build_graph_module_inner` and its old filter closure leave the list, `bgm_roots` and `bgm_queue_cells` join it);
over cyc 25: 146 -> 149; over 100 sloc: 133 -> 146 (the filter families, `bgm_delay_lines` and `bgm_finish` are
long straight-line IR emission). Release irdiff identical in all three modes
(`35ea9b65:harness/evidence/bgmi-cycle162/RESULTS.md`).

`DelayPlan::build_in` (O7, cycle 163) is now the sequence of its phases, each an associated function of `DelayPlan`
in `delay.rs`, split in place the same way (every refusal is tried in the old order; `build`'s `force_hv` retry is
unchanged). rca cog / cyc / lines: `build_in` 2 / 16 / 25 (was 195 / 165 / 518), `build_hv_mode` 17 / 23 / 61 with
`build_hv_root_vars` (the cycle-96 `s~` input-chain refusal) 14 / 12 / 30, `build_writers` (delwrite~ tables) 14 / 17
/ 82 with `build_writer_edges` 6 / 5 / 19, `build_delreads` (pd-mode tables, delread~ readers) 20 / 23 / 70 with
`build_delread_edges` 9 / 7 / 21, `build_bare` 8 / 6 / 29, `build_vds` (vd~ / delread4~) 21 / 18 / 57 with
`build_vd_bare` (a bare `table del-<name>`) 9 / 17 / 60, `build_unread` 4 / 6 / 14, `build_ancestors` (the old
closure) 6 / 5 / 14, `build_hv_order` (hvcc's per-graph order) 7 / 22 / 52, `build_reader_order` 10 / 5 / 26,
`build_vd_order` 12 / 12 / 46. Crate functions over cog 25: 130 -> 129, over cyc 25: 149 -> 148, over 100 sloc: 147
-> 146. Release irdiff identical in all three modes (`35ea9b65:harness/evidence/delayin-cycle163/RESULTS.md`).

`resolve_raw_filter` (O7, cycle 166) is now a dispatcher: one `match` on the class, each arm calling the function
that holds its old body unchanged (same file, after the dispatcher). rca cog / cyc / lines: `resolve_raw_filter` 1 / 6
/ 23 (was 98 / 104 / 444), `resolve_real_filter` (`rpole~` `rzero~` `rzero_rev~`) 16 / 29 / 115, `resolve_biquad` 7
/ 11 / 65, `resolve_complex_filter` (`cpole~` `czero~` `czero_rev~`) 22 / 30 / 126, `resolve_vcf` 19 / 32 / 156. Crate
functions over cog 25: 131 -> 130, over cyc 25: 153 -> 155, over 100 sloc: 152 -> 154 (the families stay long,
straight-line code). Release irdiff identical in all three modes (`35ea9b65:harness/evidence/rawfilter-cycle166/RESULTS.md`).

`resolve_source` (O7, cycle 167) is now a dispatcher the same way, one function per source class. rca cog / cyc /
lines: `resolve_source` 1 / 9 / 19 (was 86 / 116 / 396), `resolve_osc` 19 / 37 / 122, `resolve_phasor` 25 / 39 /
133, `resolve_line` 2 / 3 / 20, `resolve_adc` 2 / 8 / 33, `resolve_sig` 7 / 20 / 61, `resolve_noise` 2 / 6 / 38.
Crate functions over cog 25: 132 -> 131, over cyc 25: 156 -> 157, over 100 sloc: 154 -> 155. Release irdiff
identical in all three modes (`35ea9b65:harness/evidence/source-cycle167/RESULTS.md`).

`ControlPlan::build_mode_core` (O7, cycle 171) is now the sequence of its phases, each a function in the same file
in the order it runs (like `build_queue_with` / `build_graph_module_inner`): `bmc_prescan` (the engagement gate, the
class refusals and the value-object expansion, on the original patch; it returns the expanded patch in `BmcPre`),
then `bmc_edges`, `bmc_loadbangs`, `bmc_node_checks`, `bmc_buses`, `bmc_seq_checks`, `bmc_binop_sigctl`,
`bmc_assemble`. Loop bodies that used `continue` are helpers whose `continue` is a `return Ok(())`:
`bmc_class_refusal` (with `bmc_recv_refusal`), `bmc_classify_edge`, `bmc_sigctl_plan`, `bmc_dispatches`,
`bmc_osc_sigs`. Every refusal literal, check order and HostLess update is unchanged. rca cog / cyc / lines:
`build_mode_core` 1 / 10 / 49 (was 270 / 296 / 855), largest new function `bmc_classify_edge` 46 / 42 / 152
(the irreducible section-5 edge chain), `bmc_class_refusal` 25 / 33 / 91, the rest under 25. Crate functions over
cog 25: 133 -> 133 (build_mode_core leaves the list, bmc_classify_edge joins — one new function over 25, as cycle
161). Release irdiff identical in all three modes (`35ea9b65:harness/evidence/modecore-cycle171/RESULTS.md`).

### 1.4 Mode branching

127 mode checks in 24 non-test files on 044c6bf6: `.follows_pd()` 98, `CompatMode::` 13, `.deviates(` 6,
`compat ==` / `!=` 7 (6 on `crates/pdlang-front/src/pdtree.rs`'s own parser axis), `match` on a compat value 6; another 616 in tests
(`P2/measure.txt` section 5; 95 `follows_pd()` on e9e1e6d4, cycle 154 added 3). Per module: `control` 73, `lower`
36, `pdtree` 10, `pdparse` 7, `driver` 2, `main` 2. Most per file: `crates/pdlang-control/src/control/build_queue.rs` 17,
`crates/pdlang-codegen/src/lower/resolve.rs` 16, `crates/pdlang-control/src/control/plan.rs` 13, `crates/pdlang-front/src/pdtree.rs` 10, `crates/pdlang-control/src/control/params.rs` 8,
`crates/pdlang-control/src/control/qsim.rs` 8.

The pdlang-mode deviations are already one table (`PDLANG_DEVIATIONS`, `crates/pdlang-front/src/pdparse.rs:242`, queried by
`CompatMode::deviates` at `crates/pdlang-front/src/pdparse.rs:276`); `CompatMode` itself is at `crates/pdlang-front/src/pdparse.rs:199`, inside the parser.
Read from the grep lines, the `follows_pd()` sites fall into a few families: an object the pd modes lower and hvcc mode
refuses or rewrites (`crates/pdlang-codegen/src/lower/resolve.rs` match guards such as the `tabread~` / `tabread4~` arm at
`crates/pdlang-codegen/src/lower/resolve.rs:700`, `crates/pdlang-control/src/control/classes.rs:664-695`), Pd's kernel vs hvcc's
(`crates/pdlang-codegen/src/lower/build.rs:1564` biquad coefficients, `:1033` noise), and Pd's message / clock rules
(`crates/pdlang-control/src/control/sim.rs:287` and `crates/pdlang-control/src/control/qsim.rs:1551` both call `pd_unop(op, ...follows_pd())`; `crates/pdlang-control/src/control/plan.rs:1268`
Pd ticks; `crates/pdlang-control/src/control/timed.rs`). This grouping is a reading, not a count: each site's question has not been
classified (that is the first step of the `ModeRules` item, 3.2 O15).

### 1.5 Duplicated logic

Each instance with its sites on 044c6bf6 (`P2/dup_sites.txt`, section named in brackets).

- **D1, the front-end rewrite chain, written three times** [D1]. Ten rewrites in the same order:
  `else_knob_as_knob`, `lower_hv_init`, `drop_cyclone_bitwise_messages`, `drop_plain_inlet_messages`,
  `insert_cyclone_cmp_vars`, `expand_clip_controls`, `expand_lop_controls`, `insert_binop_vars`,
  `tabosc_scalar_inlets`, `desugar_gui`. In `build_graph_module` (`crates/pdlang-codegen/src/lower/build.rs:248`; the chain at
  `crates/pdlang-codegen/src/lower/build.rs:264-296`, with three checks after `lower_hv_init` and two warning loops that `eprintln!` at
  `:278` and `:284`), in `queue_diag` (`crates/pdlang-codegen/src/lower/signal.rs:570`; chain `:571-580`) and `queue_census`
  (`crates/pdlang-codegen/src/lower/signal.rs:599`; chain `:600-612`). Part 1 counted 7
  rewrites with 3 call sites each (R1.1); `else_knob_as_knob`, `lower_hv_init` and `drop_plain_inlet_messages` make
  10. B88's marker node indices ride on the chain's output (R "Candidates", PLAN R34), so the three copies must stay
  identical by hand; `queue_diag` / `queue_census` feed `pdlang dev queue-diag` (`src/main.rs:203-209`), which
  `harness/plib/plib_report.py` reads and irdiff does not cover. `ControlPlan::build` then runs `lower_hv_init` a
  second time on the rewritten patch (`crates/pdlang-control/src/control/plan.rs:94`) [D1c].
  **One copy since cycle 158 (O5)**: `front_end_passes` (`crates/pdlang-codegen/src/lower/build.rs`) holds the chain, now eleven
  rewrites with cycle 155's `switch::lower_switches` after `else_knob_as_knob`, and all three callers run it (the
  queue reports had drifted: they lacked `lower_switches`). The graph walk's three checks are its `checks` argument
  (`graph_checks`, run between `lower_hv_init` and the first message-edge drop; the queue reports pass `no_checks`),
  and the two warning outputs a `warn` callback called where the `eprintln!` loops were (the graph walk prints, the
  queue reports drop). D1c measured (`lower_hv_init_is_idempotent_on_corpus`, `crates/pdlang-codegen/src/lower/passes_cycle158_tests.rs`;
  every corpus.txt row and probe, three modes): `lower_hv_init` of its own output is always a no-op, but of the pass
  list's output it is not on one probe, `crates/pdlang-codegen/testdata/init-cycle85/ctl/p85_hv15.pd` in libpd and pdlang mode:
  `desugar_gui` turns the message box's `; __hv_init bang` into an `s` the first run never saw, and the re-run in
  `ControlPlan::build` is what refuses the patch (`control: \`s\` (node 5): a send to \`__hv_init\` ...`, rc 15;
  hvcc mode accepts it). So the re-run is load-bearing and stays; the plan.rs comment "a no-op there" is wrong
  (follow-up, section 5).
- **D1b, the control plan built inside lowering** [D1b]: `ControlPlan::build` at `crates/pdlang-codegen/src/lower/build.rs:362` (only to
  pick the error of a `dac~`-less patch) and `:389`.
- **D2, the driver sequence, written twice** [D2]: load `pdtree::load_patch_file_mode` (`src/main.rs:187`, `:309`;
  `crates/pdlang-driver/src/driver/mod.rs:259`) -> build `build_ctx_module_from_graph_opts` / `build_module_from_graph_opts`
  (`src/main.rs:330-332`; `crates/pdlang-driver/src/driver/mod.rs:447`) -> verify -> emit `emit_native_object_opt` /
  `emit_object_for_triple_opt` / `emit_arm_object_opt` (`src/main.rs:349-353`; `crates/pdlang-driver/src/driver/mod.rs:579-588`). Each half
  maps failures its own way (exit codes 10-15 and `== ... ==` lines in `src/main.rs`; `Diagnostic`s in the driver), and
  only the driver runs `midend::run` itself (`crates/pdlang-driver/src/driver/mod.rs:220`).
  **Closed by step 2 (O4, cycle 156)**: load -> build -> verify is one function, `pdlang::compile::build`
  (`crates/pdlang-codegen/src/compile.rs:76`), and the object emit one, `compile::emit_object` (`crates/pdlang-codegen/src/compile.rs:104`); `render_emit_mul`
  (`src/main.rs:314`, `:338`) and the driver's `compile` (`crates/pdlang-driver/src/driver/mod.rs:454`, `:588`) call both. `build` prints
  nothing: it returns a `compile::Failure` naming the stage (load, the caller's check, lowering, verify), and each
  caller maps it to its own messages and exit codes as before. The caller's check runs between the load and the
  build (`render-emit-*` prints the parse dump there, the driver refuses unknown classes and signal-into-control
  connections there). The emit stays a second call because both callers do their own work after the verify (the
  `== graph-walk module verified OK ==` line; the driver's destination checks and header). The driver's assembly,
  bitcode and textual-IR outputs keep its own target set-up and `midend::run` call (`stamp`, `crates/pdlang-driver/src/driver/mod.rs:189`,
  `:219`): it stamps the module's triple and data layout at every level, where the native object path does so only
  above -O0, so merging the two would change the `-O0` `.ll` of `render-emit-mul`. `pdlang dev param-info` still
  calls `pdtree::load_patch_file_mode` itself (`src/main.rs:175`): it only loads.
- **D3, Pd's `x_acoustics` written three times** [D3]: compile time `control::pd_acoustic` (`crates/pdlang-control/src/control/ops.rs:695`),
  signal IR `pd_acoustic_f32` (`crates/pdlang-codegen/src/lower/kernels.rs:1812`), queue IR `QGen::pd_acoustic`
  (`crates/pdlang-codegen/src/lower/queue_gen.rs:2329`). The two IR forms build the same instructions but name the values differently
  (`"pdsa_s"`, `"pdsa_c"`, ... vs `"pdacs"`, `"pdaclt"`, ...) and take the libm name differently (`op.intrinsic()` at
  `crates/pdlang-codegen/src/lower/kernels.rs:1836`, string literals at `crates/pdlang-codegen/src/lower/queue_gen.rs:2349`), so merging them changes the IR
  text of every patch with a pd-mode acoustic op (value names only; objects unchanged), which part 3's "irdiff
  identical" rule forbids as written.
- **D4, record splitting written twice** [D4]: `strip_width` / `split_records` in `crates/pdlang-front/src/pdparse.rs:411`, `:426` (used by
  `parse_patch`, `crates/pdlang-front/src/pdparse.rs:826`, `:835`, `:840`, `:1041-1042`) and byte-identical copies in `crates/pdlang-front/src/pdtree.rs:1718`, `:1729` (`mod legacy`,
  "moved from `pdparse.rs` unchanged"). `crates/pdlang-front/src/pdlex.rs:383`, `:402` have the same names on tokens (a different job).
  One copy since cycle 157 (O3): `mod legacy` imports `crate::pdparse::{split_records, strip_width}`.
- **D5, one name for two functions** [D5]: `pub fn queue_census` at `crates/pdlang-codegen/src/lower/signal.rs:599` (the chain + the census)
  and at `crates/pdlang-control/src/control/params.rs:1179` (the census); both are reachable as `pdlang::lower::` / `pdlang::control::`.
  **Two names since cycle 158 (O22)**: lower's is `queue_refusal_census` (`pdlang dev queue-diag --all`, unchanged).
- **Model twins, by design** [D6-D9]: the compile-time reference and the IR emitter of the same run-time behaviour,
  e.g. `x86_cvtt` (`crates/pdlang-control/src/control/ops.rs:106`, `crates/pdlang-codegen/src/lower/queue_gen.rs:2192`), the line cells `pl_value` / `pl_since`
  (`crates/pdlang-control/src/control/queue.rs:966`, `:982`; `crates/pdlang-codegen/src/lower/queue_gen.rs:543`, `:581`). The reference machine (`QMachine`) is
  how the queue IR is tested (JIT = reference), so these pairs stay; they are listed because each new run-time object
  needs both halves. Two control simulators also share message semantics: the static `Sim` and the queue builder
  `QSim` each have `send_inner` (`crates/pdlang-control/src/control/sim.rs:1228`, `crates/pdlang-control/src/control/qsim.rs:681`), `pd_unop` calls and a `snapshot~`
  handler `pd_snap_msg` (`crates/pdlang-control/src/control/timed.rs:751`, `crates/pdlang-control/src/control/qsim.rs:424`).

### 1.6 Errors and diagnostics

196 non-test fn signatures return `Result<_, String>` (`control` 123, `lower` 54, `driver` 6, `lib` 6, `main` 4,
others 1 each) and 39 more in tests, 235 in all (`P2/measure.txt` section 4). Typed errors exist at the edges only
(`ParseError`, `LoadError`, `ExprError`, `UsageError`, `Vec<Diagnostic>`), and four signatures use `()` as the error. 19
non-test sites test an error's text (`P2/measure.txt` section 8); the driver turns a lowering `String` back into a
code and a position by parsing it (`crates/pdlang-driver/src/driver/diag.rs:257` `from_lowering`: strips `control: ` at `:261`, finds
`is driven by` at `:267`, `node ` at `:226`, `:241`) [dup_sites "driver parses"]. The library prints 5 warnings
itself (`eprintln!` at `crates/pdlang-codegen/src/lower/build.rs:137`, `:278`, `:284`, `:394`, `:423`) instead of returning them.

### 1.7 Tests

125 test files (`tests.rs` / `*_tests.rs`), 99 of them cycle-named (`*_cycle<n>_tests.rs`: `lower` 57, `control` 42);
1,219 `#[test]` functions (1,079 in test files, 140 in inline modules of 12 files); no `tests/` directory
(`P2/measure.txt` section 6). Tests enter through `.pd` text: 72 files call `parse_patch(`, 37 `parse_patch_file(`, 23
`load_patch_file(` (section 8); no stage has a printable, re-readable form (`PdFile`, `Patch`, `ControlPlan`,
`QueuePlan`, `TimedPlan` derive `Debug` only).

Coverage of `cargo test --lib` (1,150 passed, 5 ignored, 46 s; `P2/s3_llvmcov.txt`, per file `P2/llvmcov_files.txt`):
lines 90.0 % of non-test library code (41,146 / 45,733). Lowest: `crates/pdlang-front/src/pdlex.rs` 57.8 % (379 lines uncovered),
`crates/pdlang-control/src/control/t4.rs` 69.3 %, `crates/pdlang-codegen/src/lower/sigexpr.rs` 73.1 % (486 uncovered, the most of any file),
`crates/pdlang-codegen/src/lower/signal.rs` 73.9 %, `crates/pdlang-front/src/pdtree.rs` 76.6 % (802 uncovered), `crates/pdlang-front/src/expr/pdfold.rs` 79.6 %,
`crates/pdlang-control/src/control/bounds.rs` 80.2 %. The binary (`src/main.rs`, `crates/pdlang-driver/src/driver/`) is not in this run. Test strength, part 1
on e9e1e6d4 (`35ea9b65:harness/evidence/architecture/s3_mutants.txt`): `crates/pdlang-control/src/control/range.rs` 47 mutants caught, 42 missed, 5
unviable, against 91 % line coverage (still 91.0 % on 044c6bf6).

### 1.8 Legacy names

`slice0` was the name of the first lowering slice, later the whole IR lowering and codegen layer (54,075 lines). It was
named in 44 files of `src/`, 10 of `harness/` (outside `evidence/`), 2 of `ci/` and 16 of `docs/` (`P2/dup_sites.txt`,
"legacy name"). **Renamed `lower` in cycle 175 (O18, w1-rename)**: `src/slice0.rs` and `src/slice0/` became
`src/lower.rs` and `src/lower/` with `git mv` (since the crate split `crates/pdlang-codegen/src/lower.rs` and
`crates/pdlang-codegen/src/lower/`), and every lower test is now named `lower::...`. `harness/sweep.py`
reads `crates/pdlang-codegen/src/lower.rs` (its sweep anchors, `docs/DESIGN-modules.md`) but keeps the literal row-name prefix `slice0_`
(`slice0_TEST_X_PD`), because the five gated baselines in `harness/baselines/` are keyed by it. Other historical names: `t4.rs`, `rule_t.rs` (rules by letter),
`pdtree::legacy` (the old parser view), the `c63_` / `c64_` / `c97_` prefixes of queue entries in
`crates/pdlang-control/src/control/params.rs` (cycle numbers in function names).

### 1.9 `harness/` and `ci/`

`P2/harness_ci.txt`: `harness/` (outside `evidence/`, `baselines/`, `forms/`) holds 40 Python files (18,194 lines),
16 C shims (2,264), 4 shell scripts; 13 `test_*.py` files. The largest are `harness/sweep.py` 1,437 lines,
`harness/test_refcache.py` 1,433, `harness/pdref.py` 1,267, `harness/control_vectors.py` 1,238. `ci/` has 6 shell
scripts (2,257 lines) of which `ci/run.sh` is 2,025: one file with 33 subcommands (tiers and legs) in one final
`case`. `35ea9b65:harness/evidence/` has 348 topic directories, 12,905 files. The harness is a set of single-purpose runners
joined by `ci/run.sh`; its structure is not part of M8's code goals, and `ci/run.sh` is a shared file every gate
change edits, so it is listed (3.2 O24), not ranked high.

## 2. The target architecture

Layers, each using only those below it (arrows point to what a layer may use). Each is tied to its precedent.

```
 drivers      crates/pdlang-driver: driver/ (public CLI), lib.rs (render-emit-*, dev)     render Diag, map exit codes
   |           both call one  compile(input, &Settings) -> Result<Output, Diags>     [R1.1 driver / -cc1]
 pipeline     load -> passes -> plan -> lower -> mid-end -> emit, in one library function     [R1.3 Engine]
   |
 codegen      today's lower/: graph walk, kernels, ctx-ABI "container" (B111's loop form)   [R1.2 code container]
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
  kernels and message rules through named `ModeRules` questions; block size / vectorisation (B111) picks the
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

Every step that changes `src/` keeps behaviour: release `harness/irdiff_mode.sh` identical on every default row in
all three modes (~12 min per mode, `AGENTS.md` section 5); full gate PASS with no baseline retaken; bench ns/sample
within spread; thumbv7em `.text` identical or each change explained; `cargo test` count unchanged; CLI and ABI
unchanged (`docs/CLI.md`, `docs/STATE-ABI.md`). Moves keep history (`git mv`, move and edit in separate commits).
One step per worker on disjoint files; steps on `crates/pdlang-codegen/src/lower/abi.rs` `emit_block_loop` / `crates/pdlang-codegen/src/lower/queue_init.rs`
go with B111, never beside it. `AGENTS.md` and this page describe the code as it is after each step. Below, "the
part-3 check" means this list; extra checks are named.

Value: maintainability, and whether it unblocks B111 (block processing), B112 or D5 (the next vanilla objects).
Risk: behaviour change, and the files shared with D5 / B111 work. "D5 x/10" is how many of the accepted cycles 145-154
changed the file (`P2/src_churn.txt`); D5 runs every cycle in `crates/pdlang-control/src/control/` and `crates/pdlang-codegen/src/lower/`. Cost: engineer
sessions of about 100-150 tool calls (one session is about one cycle's worker).

### 3.2 The table

Numbered in the order the rows were written (O1-O26 by part 2's rank; O27 and O28 from the re-measure on
2efa0db5d); section 4 gives the order of what is left.

| # | Opportunity (R source) | Value | Risk | Cost | Check | Files | Verdict |
|---|---|---|---|---|---|---|---|
| O1 | Layering guard: a script checking 1.1's invariant (no `lower` / `inkwell` / `crate::control` use from the front end; no `lower` / `inkwell` from non-test `control/`), as a quick-gate leg; plus `rustfmt.toml` with `style_edition` (R1.4, R2.1, R2.7, R3.1) | medium: every later move keeps the layering by gate, not by review | none: no `src/` change; `rustfmt.toml` must leave `cargo fmt --check` clean | 0.3 | its own unit test (a planted bad import fails it); quick gate; `cargo fmt --check` | new `harness/check_layers.py` + test, `ci/run.sh` (quick leg), new `rustfmt.toml` | **done** (step 1, cycle 157: the guard allows the 10 `control -> lower` uses master had, 1.1; the quick leg ships as `35ea9b65:harness/evidence/layers-cycle157/ci-run-quick.patch`) |
| O2 | Remove dead `build_module_from_text` (`crates/pdlang-codegen/src/lower/kernels.rs:106`, re-export `src/lib.rs:33`) (R "Candidates") | low: one fewer public entry | none (no caller in `src/`, `harness/`, `ci/`, `examples/`, `devx/`, [dead]) | 0.1 | part-3 check | `crates/pdlang-codegen/src/lower/kernels.rs` (D5 0/10), `src/lib.rs` (1/10) | **done** (step 1, cycle 157; also `crates/pdlang-codegen/src/lower.rs`'s `pub use kernels::*` -> `use kernels::*`) |
| O3 | One copy of `strip_width` / `split_records` (D4) | low | none: byte-identical copies | 0.1 | part-3 check | `crates/pdlang-front/src/pdparse.rs` (1/10), `crates/pdlang-front/src/pdtree.rs` (1/10) | **done** (step 1, cycle 157: `legacy` uses `pdparse`'s `pub(crate)` pair) |
| O4 | One "compile this patch with these settings" library function, called by `src/main.rs` and `crates/pdlang-driver/src/driver/mod.rs` (D2; R1.1 `-cc1`) | medium: one sequence to change for B111's settings and for O8 / O11; ends the two halves drifting (only the driver runs `midend::run` itself) | low: the output of `render-emit-*` (its `== ... ==` lines, exit codes) and the driver's diagnostics must stay byte-identical; irdiff covers both kinds | 1 | part-3 check; `bash ci/test.sh driver`; `bash ci/gate.sh example` | `src/main.rs` (1/10), `crates/pdlang-driver/src/driver/mod.rs` (1/10), `src/lib.rs` or a new `crates/pdlang-codegen/src/compile.rs` | **done** (step 2, cycle 156: `crates/pdlang-codegen/src/compile.rs`; load -> build -> verify and the object emit shared, 1.5 D2) |
| O5 | Run the front-end pass list once: one function returning the rewritten `Patch` and its warnings, called by `build_graph_module`, `queue_diag`, `queue_census`; the `lower_hv_init` re-run in `ControlPlan::build` reviewed (D1, D1c; R1.1 seam 1) | high: each new D5 rewrite is added once instead of three times; B88 / R34's "identical chains" hold by construction | low if the order is kept; the three checks and two warning loops of `build_graph_module` stay where they are | 1 | part-3 check; plus `pdlang dev queue-diag` and `--all` on every corpus row identical before / after (not covered by irdiff) | `crates/pdlang-codegen/src/lower/build.rs` (D5 6/10), `crates/pdlang-codegen/src/lower/signal.rs` (4/10) | **done** (step 3, cycle 158): `front_end_passes` with a `checks` step and a `warn` callback; the `lower_hv_init` re-run measured load-bearing (1.5 D1c) and kept |
| O6 | Tests for the low-coverage files before part 3 moves them: `crates/pdlang-control/src/control/range.rs` (42 missed mutants), `crates/pdlang-front/src/pdlex.rs` 57.8 %, `crates/pdlang-codegen/src/lower/sigexpr.rs` 73.1 %, `crates/pdlang-codegen/src/lower/signal.rs` 73.9 %, `crates/pdlang-control/src/control/t4.rs` 69.3 % (R3.5, R3.6) | medium: makes `cargo test` meaningful for the moves of O5, O7, O9 | none (tests only); a new test module is declared from the file it tests (`AGENTS.md` section 6), never from the shared roots | 1 per two files | the new tests fail on a planted bug (cargo-mutants on range.rs: missed count down); `cargo test` count rises by the new tests only | `crates/pdlang-control/src/control/range.rs` (0/10), `crates/pdlang-front/src/pdlex.rs` (0/10) first; `sigexpr.rs` (0/10), `signal.rs` (4/10), `t4.rs` (0/10) later | **re-ranked later, narrowed to `t4.rs` and `range.rs`'s mutants**. The compliance suite's line coverage on 2efa0db5d (`make -C tests coverage-code`: 84,758 of 97,799 lines, 86.7 %, target 80 %; 41,053 checks passed, the 56 failed all `-fmathowl` / `-fsingleowl` rows with no OWL map mounted; per file from its `pdlang.lcov`, `E385/lcov_files.txt`): `crates/pdlang-codegen/src/lower/sigexpr.rs` 89.1 % (216 lines uncovered; `sigexpr/inlets.rs` 95.5 %), `crates/pdlang-codegen/src/lower/signal.rs` 90.7 %, `crates/pdlang-front/src/pdlex.rs` 80.8 %, `crates/pdlang-control/src/control/range.rs` 90.6 %, `crates/pdlang-control/src/control/t4.rs` **65.1 %** (224 uncovered). `sigexpr.rs`, `signal.rs` and `pdlex.rs` are now over the target (the part-2 figures were `cargo test --lib` alone; this is the suite's, without the unit tests), `range.rs`'s line coverage was never its gap, and O5 and O7 were built without these tests. Left: `t4.rs`, below the target, and `range.rs`'s mutation gap (42 missed at part 1, not re-measured; line coverage cannot see it). Build them before a step that moves `t4.rs` or `range.rs` code (none of O27's functions is in them) |
| O7 | Split the hot functions, one per step, into per-family functions in the same file (1.3; R3.2, R3.3): `QSim::send_inner` first (grew in cycle 154), then `resolve_edge`, `build_queue_with`, `build_graph_module_inner`, `ControlPlan::build_mode_core`, `DelayPlan::build_in` | high: D5 adds its arms here; a family function is where the next object goes, and rca's before / after shows the split | low-medium: a match split must keep arm order and fall-through; each is in a D5 file | 1 per function | part-3 check; rca cog / lines before and after (`../s3_rca.sh`); line coverage of the file first (O6) | `crates/pdlang-control/src/control/qsim.rs` (D5 5/10), `crates/pdlang-codegen/src/lower/resolve.rs` (4/10), `crates/pdlang-control/src/control/build_queue.rs` (4/10), `crates/pdlang-codegen/src/lower/build.rs` (6/10), `crates/pdlang-control/src/control/plan.rs` (8/10), `crates/pdlang-codegen/src/lower/delay.rs` (5/10) | **done** (cycles 159, 160, 161, 162, 163, 166, 167, 171; on 2efa0db5d none of the seven is over clippy's `cognitive_complexity`, 1.3; the next hot functions are O27). `resolve_edge` **done in cycle 159** (ten family functions, 1.3; cog 389 -> 9); `QSim::send_inner` **done in cycle 160** (twelve family functions, 1.3; cog 400 -> 36); `build_queue_with` **done in cycle 161** (its phases as 30 functions, 1.3; cog 448 -> 0, largest `bq_delay_bounds` 65); `build_graph_module_inner` **done in cycle 162** (its phases as 27 functions, 1.3; cog 375 -> 0, largest `bgm_queue_cells` 33); `DelayPlan::build_in` **done in cycle 163** (its phases as 14 functions, 1.3; cog 195 -> 2, largest `build_vds` 21); `resolve_source` **done in cycle 167** (six per-class functions, 1.3; cog 86 -> 1, largest `resolve_phasor` 25); `ControlPlan::build_mode_core` **done in cycle 171** (its phases as 14 functions, 1.3; cog 270 -> 1, largest `bmc_classify_edge` 46). O7 is complete |
| O8 | Explicit imports in `control/` and `lower/` in place of `use super::*;` (24 + 16 files) and the `pub use x::*;` facade (22 + 4) (R3.1) | high: the only way cargo-modules and a reader see the real dependencies inside a family; first step of O13 | none in output (compile-only), but it touches every file D5 owns | 1 per family | `cargo build`, quick gate, `cargo test` count; cargo-modules' SCC sizes drop (`../s3_modules.sh`); irdiff not needed if no non-`use` line changes (the diff says so) | every non-test file of `crates/pdlang-control/src/control/` or `crates/pdlang-codegen/src/lower/`, and the roots | **complete.** `crates/pdlang-codegen/src/lower/` **done (cycle 172)**: the 17 non-test files' glob replaced with explicit `use super::{...}`; the lower SCC split from one of 18 into size 8 + 3 + 2 (`35ea9b65:harness/evidence/impslice-cycle172/`). `crates/pdlang-control/src/control/` **done (cycle 173)**: the 24 non-test files' glob replaced with explicit `use super::{...}`; the control SCC split from one of 23 into size 18 + 2 (`msg`, `prims`), with `ops` and `hvinit` leaving the control cycles (`35ea9b65:harness/evidence/impctl-cycle173/`). Both roots' facades **done (cycle 174, w1-facades, B-OP8)**: the 22 + 3 `pub use x::*;` globs in `control.rs` / `lower.rs` replaced with explicit `pub use x::{...}` (with a `pub(in crate::<root>) use` line for each module's `pub(super)` items, which a `pub use` rejects, E0364), driven to zero new warnings vs master; compile-only, `verify_use_only.py master HEAD` PASS (`35ea9b65:harness/evidence/facades-cycle174/`). Remaining non-test files starting with `use super::*;`: `crates/pdlang-control/src/control/` 0, `crates/pdlang-codegen/src/lower/` 0 |
| O9 | Build `ControlPlan` before lowering and pass it in (D1b; R1.1 seam 2) | medium: a control-plan test no longer goes through `crates/pdlang-codegen/src/lower/build.rs`; prepares O11 | medium: the `dac~`-less error choice at `crates/pdlang-codegen/src/lower/build.rs:362` must stay; every builder signature changes (tests call them) | 1-2 | part-3 check | `crates/pdlang-codegen/src/lower/build.rs`, the builders' callers in `crates/pdlang-driver/src/lib.rs` (the `render-emit-*` commands), `crates/pdlang-driver/src/driver/mod.rs`, `crates/pdlang-codegen/src/compile.rs`, tests | later, ranked first of the `later` rows (section 4): O4 and O5 are done, and lowering still builds the plan itself (`ControlPlan::build` at `crates/pdlang-codegen/src/lower/build.rs:909` in `bgm_plans`, and `lower/unit/loadfix.rs:439`; `E385/census.txt` O9) |
| O10 | `Display` of the passed `Patch` and of `ControlPlan`; stage tests that read them (R1.1, R1.2, R1.4) | medium-high for tests: 72 test files start from `.pd` text | none to output (new code); the text format is a new interface | 2 | the printers' own tests; `cargo test` count rises by the new tests only | `crates/pdlang-front/src/pdparse.rs`, `crates/pdlang-control/src/control.rs`, new test files | later (after O9, whose passed-in plan is what a printed plan would be read from): no `Display` of `Patch` or `ControlPlan` in the tree (`E385/census.txt` O10) |
| O11 | One `Settings` value (mode, max sample rate, seeds, ABI, opt level) instead of argument lists (R1.3; 43 `too_many_arguments`) | medium; B111's block size becomes one more field | low for the builders; `emit_block_loop`'s 16 parameters are B111's code | 1 (builders), more with B111 | part-3 check | `crates/pdlang-codegen/src/lower/build.rs`, `crates/pdlang-codegen/src/compile.rs`, `crates/pdlang-driver/src/lib.rs`, `crates/pdlang-driver/src/driver/mod.rs`; `crates/pdlang-codegen/src/lower/abi.rs` only with B111 | later, after O9 (both change the builders' signatures: one step after the other, not beside): no settings struct yet, and 125 `#[allow(clippy::too_many_arguments)]` in non-test code (part 2: 43; `E385/census.txt` O11); the `abi.rs` part with B111 |
| O12 | A ctx-ABI "code container" (per-method parts filled once, emitted once) where the block loop picks scalar or block form (R1.2) | high for B111 | high: it is B111's block-loop code | (B111) | B111's own checks | `crates/pdlang-codegen/src/lower/abi.rs`, `crates/pdlang-codegen/src/lower/rt.rs`, `crates/pdlang-codegen/src/lower/queue_init.rs` (D5 4/10) | later: part of B111, not a separate step |
| O13 | `pub(crate)` outside the chosen library API, then `unreachable_pub` (R2.2: 668 `pub`) | medium | none in output; needs the API the binary and `harness/` use first | 1 | `cargo build`, quick gate | `src/lib.rs`, every file with a `pub` item | **done (cycle 176, w1-pubcrate; `pub(crate)` outside the library API, `unreachable_pub = "warn"` in `Cargo.toml` `[lints.rust]`, since the crate split in each crate's `Cargo.toml` too)**; narrowing the new crates' `pub` surface is O28 |
| O14 | Typed diagnostics: a `Diag` (id, severity, node / edge, args) returned by `control` and `lower`, rendered to today's exact text; warnings returned, not printed (1.6; R1.1, R2.3) | high: removes `from_lowering`'s text parsing and the 19 text tests | medium: every message is an interface; touches most of `control/` and `lower/` | 4+ (incremental: one error family per step) | part-3 check; every corpus-errors / sweep-err row's text identical | `crates/pdlang-driver/src/driver/diag.rs`, then `crates/pdlang-control/src/control/`, `crates/pdlang-codegen/src/lower/` | later (O5 and O8 done; needs O17's home for `Diag`): the driver still parses lowering text (`from_lowering` / `from_lowering_queue`, `crates/pdlang-driver/src/driver/diag.rs:829`, `:1074`); the only `Diag` is the lexer's (`crates/pdlang-front/src/pdlex.rs:114`); 687 non-test one-line signatures return `Result<_, String>` (`E385/census.txt` O14) |
| O15 | `ModeRules`: named per-mode questions in one table in place of 98 `follows_pd()` tests (1.4; R2.5) | medium: makes "what differs by mode" greppable | low per question, but the sites are in D5's files | 0.5 (classify, docs) + 1 per question family | classification: every site listed with its question; then part-3 check per family | `crates/pdlang-front/src/pdparse.rs` (the table), then the 24 files of 1.4 | later: classify first (docs only; O8 is done, so the classification can run any cycle), implement per question family after it. No `ModeRules` in the tree; 391 `.follows_pd()` calls in non-test code (part 2: 98; `E385/census.txt` O15), so the classification is now 1-2 sessions, not 0.5 |
| O16 | Newtype `NodeId` / `InletIdx` / `OutletIdx` / `CellId` (R1.4, R2.4: 145 index-named `usize` parameters, no newtype) | medium | none in output, but wide | 2-3 | `cargo build`, part-3 check | `crates/pdlang-front/src/pdparse.rs`, most of `control/` and `lower/` | later (O8 and O13 done; after O17, its home): the only index newtype is codegen's private `NodeId` memo key (`crates/pdlang-codegen/src/lower/memo.rs:16`, `E385/census.txt` O16) |
| O17 | Move `CompatMode` and shared types to a small base module (R1.1 Basic), `pdparse` re-exporting them so paths stay | low alone; the home of O14's `Diag` and O15's table | none | 0.3 | part-3 check | `crates/pdlang-front/src/pdparse.rs`, new `crates/pdlang-front/src/compat.rs` (or a base crate below the front end), `crates/pdlang-front/src/lib.rs` | later (with O14 or O15): `CompatMode` is still in the parser (`crates/pdlang-front/src/pdparse.rs:232`), no `compat` / `base` module (`E385/census.txt` O17) |
| O18 | Rename `slice0` to `lower`, with `git mv` (1.8) | medium: the name says nothing about the layer | low in output; every lower file moves, `harness/sweep.py` and test names change | 1 | part-3 check; `cargo test` count; sweep rows unchanged | all of `crates/pdlang-codegen/src/lower/`, `crates/pdlang-codegen/src/lower.rs`, `src/lib.rs`, `src/main.rs`, `crates/pdlang-driver/src/driver/mod.rs`, 10 harness and 2 ci files, docs | **done (cycle 175, w1-rename, B-OP8)**: `src/slice0.rs` / `src/slice0/` are `crates/pdlang-codegen/src/lower.rs` / `crates/pdlang-codegen/src/lower/`, the 144 `crate::slice0::` paths and the layering guard's KNOWN entries retargeted; output unchanged, the five gated baselines untouched because `harness/sweep.py` keeps the row-name prefix `slice0_` (`35ea9b65:harness/evidence/rename-cycle175/`) |
| O19 | Test files named by feature, not cycle (R2.6: 99 cycle-named) | low-medium | renames test paths that judges and evidence cite | 1-2 | `cargo test` count unchanged | the cycle-named test files and the files declaring them | later (O18 is done; one crate per step, in a cycle with few D5 workers in that crate, as the renames move paths their tasks cite): 137 of the 362 test files are still cycle-named (part 2: 99 of 125; `E385/census.txt` O19); new files may take feature names now |
| O20 | One IR form of `x_acoustics` (D3) | low: about 65 lines in each of two files | the merged form renames IR values in one of the two paths; part 3 needs irdiff identical | 0.2 | llvm-diff showing value renames only, if the operator accepts that | `crates/pdlang-codegen/src/lower/kernels.rs`, `crates/pdlang-codegen/src/lower/queue_gen.rs` (D5 0/10 both) | later: needs the operator to accept a value-name-only irdiff DIFF; the three copies are still there (`crates/pdlang-control/src/control/ops.rs:737`, `crates/pdlang-codegen/src/lower/kernels.rs:1915`, `crates/pdlang-codegen/src/lower/queue_gen.rs:4056`; `E385/census.txt` O20) |
| O21 | A `[lints]` table in `Cargo.toml` (R2.7) and clippy `cognitive_complexity` / `too_many_lines` as a gate | low until counts fall | none | 0.2 | quick gate | `Cargo.toml`, the crates' `Cargo.toml` | the `[lints]` part **done** with O13: every workspace `Cargo.toml` has `[lints.rust]` `unreachable_pub = "warn"` (`E385/census.txt` O21). The clippy gate stays later: O7 is done, yet the counts rose to 31 / 195 (1.3), so a gate needs O27's splits first or an allow-list of today's functions |
| O22 | One name per function: `lower::queue_census` (the chain + census) vs `control::queue_census` (D5) | low | none | (in O5) | as O5 | `crates/pdlang-codegen/src/lower/signal.rs`, `src/main.rs` | **done** (with O5, cycle 158): lower's is `queue_refusal_census` |
| O23 | A crate split (front end / control / codegen / driver) (R1.4, R2.1); this is where the `codegen` / `lower` module separation lands (operator, 2026-11-14) | low now: build time is seconds (R2.1) | medium: manifests, paths | 2+ | part-3 check | `Cargo.toml`, all | **done** (operator, 2026-11-14): step 1 done (cycle 177, w1-unlayer): control now names no `lower` in non-test code (cyclone predicates moved to `crates/pdlang-control/src/cyclone_classes.rs`, `expr~` / `fexpr~` box checks to `crates/pdlang-front/src/expr/boxes.rs`, `KNOWN` empty). Step 1 of the split proper **done in cycle 182** (w1-frontcrate): the front end is the workspace crate `crates/pdlang-front`, re-exported by the root crate; then `crates/pdlang-control` and `crates/pdlang-codegen`. **Done**: the command-line driver is the workspace crate `crates/pdlang-driver`, the root `src/main.rs` a thin `pdlang` binary forwarding to it; output byte-identical in all three modes (1.1) |
| O24 | `ci/run.sh` split by tier (1.9) | low for M8's goals | low; a shared file every gate change edits | 1 | each tier's output identical | `ci/run.sh` | later, last: `ci/run.sh` is 1,026 lines (part 2: 2,025; its probe legs moved into the compliance suite, `tests/README.md`), still one file (`E385/census.txt` O24), and every gate change edits it |
| O25 | One simulator for the static and queue paths' message semantics (`Sim` / `QSim`, D5-D9) | medium for D5 | high: the two paths are proven against hvcc and libpd separately; a redesign, not a refactor | many | - | `crates/pdlang-control/src/control/sim.rs`, `qsim.rs`, `timed.rs` | **no** for M8 |
| O26 | cargo-machete / cargo-udeps as a gate (R3.7) | none (1 dependency) | - | - | - | - | **no** |
| O27 | Split the next hot functions as O7 did, one per step (1.3 on 2efa0db5d): `Sim::send_inner` (rca cog 286, the static twin of the split `QSim::send_inner`), `eval_node` (200), `bq_host_targets` (195), `QMachine::walk` (194), `QGen::stmts` (166), `lower_pd_iemgui_methods` (203); not `emit_block_loop` (715: B111's, O12) | high: the same as O7's, D5 adds its arms here and these grew most since part 2 | low-medium, as O7: arm order and fall-through kept; each in a D5 file | 1 per function | part-3 check; rca and clippy before / after (`E385/rca_tree.sh`, `E385/clippy_cx.sh`) | `crates/pdlang-control/src/control/sim.rs`, `crates/pdlang-codegen/src/lower/eval.rs`, `crates/pdlang-control/src/control/build_queue.rs`, `crates/pdlang-control/src/control/queue.rs`, `crates/pdlang-codegen/src/lower/queue_gen.rs`, `crates/pdlang-control/src/control/desugar/iemmeth.rs` | **do** (each when no D5 worker owns the file that cycle; section 4) |
| O28 | Narrow the control and codegen crates' `pub` surface to what the other crates use (B-OP8): lower every `pub` to `pub(crate)` and raise back what the workspace build names, as section 4's control pass did | medium: the crate boundary says what each crate offers; `unreachable_pub` cannot see a `pub` item another crate could use but does not | none in output (visibility only); wide but mechanical, driven by the compiler | 1 per crate | all-targets workspace build and clippy clean; release irdiff identical not needed if only visibility changes (the diff says so) | every non-test file of `crates/pdlang-control/src/` (713 `pub` lines by `E385/census.txt`'s count), then `crates/pdlang-codegen/src/` (89) | **do** (section 4: first, as it shares no file with a D5 arm's body) |

## 4. Order of the steps left, and the steps built

**What is left, in order** (on 2efa0db5d; every step under 3.1's check):

1. **O28, the control and codegen crates' `pub` surface** (control first, then codegen; one session each). Ranked
   first: visibility only, so output cannot move, and it edits declarations, never an arm's body, so it can run beside
   D5 work; each later step then sees each crate's real boundary. Its shape is the control pass described at the end
   of this section, carried to every item.
2. **O27, the next hot functions**, one per step, each in a cycle when no D5 worker owns its file: `Sim::send_inner`
   first (the largest outside B111), then `eval_node`, `bq_host_targets`, `QMachine::walk`, `QGen::stmts`,
   `lower_pd_iemgui_methods`. `emit_block_loop` stays with B111 (O12).
3. **O9, then O11**: the plan built before lowering and passed in, then one settings value; both change the
   builders' signatures, so one after the other.
4. **O15's classification** (docs only, any cycle), then **O17** with the first of **O14** (one error family per
   step) or O15's first question family, then **O16**.
5. The rest when their condition holds: O10 after O9; O19 one crate per step; O21's clippy gate after O27; O20 when
   the operator accepts a value-name-only IR diff; O24 last; O12 with B111.

O6 is no longer a step of its own (its row): `t4.rs`'s tests and `range.rs`'s mutants go first in the cycle of any
step that moves their code. Each O27 split reads its file's suite line coverage first, as O7 did (`E385/lcov_files.txt`
on 2efa0db5d: `lower/eval.rs` 98.6 %, `lower/queue_gen.rs` 97.5 %, `control/build_queue.rs` 91.8 %, `control/sim.rs`
87.0 %, `control/desugar/iemmeth.rs` 85.0 %; `control/queue.rs` 15.8 %, as it holds the reference machine `QMachine`
that the unit tests run against the JIT (1.5 D6-D9) and the suite's compiles barely reach, so `QMachine::walk`'s
split is checked by `cargo test`, not by the suite).

**The steps built.** The "do" items in order: O1 + O2 + O3 (one step), O4, O5, then O7 (one function per step) and O8 (one family per
step); O6 runs beside any of them, its files being ones D5 has not touched in ten cycles. After O8: O18 (rename
`slice0` -> `lower`, done in cycle 175, a cycle with no D5 worker in `lower/`), then O13 (`pub(crate)` + the library
API, done in cycle 176), then O23
(the crate split that carries the `codegen` / `lower` separation, operator 2026-11-14). The first three steps run
beside D5 work with disjoint files except step 3, which needs `crates/pdlang-codegen/src/lower/build.rs` and `crates/pdlang-codegen/src/lower/signal.rs` for
one cycle. None touches B111's `crates/pdlang-codegen/src/lower/abi.rs` / `crates/pdlang-codegen/src/lower/queue_init.rs`.

1. **Step 1, guard rails** (O1, O2, O3; one session): `harness/check_layers.py` with its test and a quick-gate leg;
   `rustfmt.toml` (`style_edition = "2021"`, `cargo fmt --check` unchanged); remove `build_module_from_text`; one copy
   of `strip_width` / `split_records`. Files: `harness/check_layers.py`, `harness/test_check_layers.py`, `ci/run.sh`,
   `rustfmt.toml`, `src/lib.rs`, `crates/pdlang-codegen/src/lower/kernels.rs`, `crates/pdlang-front/src/pdparse.rs`, `crates/pdlang-front/src/pdtree.rs`. Check: part-3 check
   (release irdiff in three modes because `src/` changes), the guard's planted-import test. **Done in cycle 157**:
   `harness/check_layers.py` checks the 1.1 rules on non-test code (test files, `#[cfg(test)]` items, comments and
   literals exempt) and allows, one by one, the 10 `control -> lower` uses master already had (1.1); its test
   plants each forbidden use in a scratch tree. `rustfmt.toml` holds `style_edition = "2021"` (`cargo fmt --check`
   clean, no source change). `build_module_from_text` is gone (with it `crates/pdlang-codegen/src/lower.rs`'s `pub use kernels::*` became
   `use kernels::*`: `kernels.rs` has no `pub` item left); `crates/pdlang-front/src/pdtree.rs`'s `legacy` calls `pdparse`'s
   `strip_width` / `split_records` (`pub(crate)`). The quick-gate leg ships as
   `35ea9b65:harness/evidence/layers-cycle157/ci-run-quick.patch` (`ci/run.sh` was another worker's that cycle). Evidence:
   `35ea9b65:harness/evidence/layers-cycle157/RESULTS.md`.
2. **Step 2, one compile function** (O4; one session): `src/main.rs`'s `render_emit_mul` and the driver call one
   library function for load -> build -> verify -> emit; each keeps its own messages and exit codes. Files:
   `src/main.rs`, `crates/pdlang-driver/src/driver/mod.rs`, `src/lib.rs` (or a new `crates/pdlang-codegen/src/compile.rs` declared there). Check: part-3 check,
   `bash ci/test.sh driver`, `bash ci/gate.sh example`. **Done in cycle 156**: `crates/pdlang-codegen/src/compile.rs` (`compile::build`
   for load -> build -> verify with a caller check between load and build, `compile::emit_object` for the object);
   the driver's assembly / bitcode / `.ll` outputs keep their own `stamp` (1.5 D2 says why). Evidence:
   `35ea9b65:harness/evidence/compile-cycle156/RESULTS.md`.
3. **Step 3, the pass list once** (O5; one session): one function in `crates/pdlang-codegen/src/lower/build.rs` returning the rewritten
   `Patch` and its warnings; `build_graph_module` prints the warnings as today, `queue_diag` / `queue_census` call
   it. Files: `crates/pdlang-codegen/src/lower/build.rs`, `crates/pdlang-codegen/src/lower/signal.rs`. Check: part-3 check plus `pdlang dev queue-diag` and
   `--all` identical on every corpus row (both pd modes and hvcc). Schedule it in a cycle whose D5 worker owns
   neither file, or make it the D5 worker's first commit. **Done in cycle 158** (O5 + O22): `front_end_passes(patch,
   checks, warn) -> Result<Patch, String>` in `crates/pdlang-codegen/src/lower/build.rs` is the one chain (`lower_switches` included);
   `build_graph_module` passes `graph_checks` (its three let / box checks, at the same point) and a `warn` that
   `eprintln!`s (same texts, same order); `queue_diag` / `queue_refusal_census` (renamed from lower's
   `queue_census`, O22) pass `no_checks` and drop the warnings. A callback rather than returned warnings keeps one
   return type for all three callers (the passes after the warnings cannot fail, so either design prints at the same
   point); moving the print out of the library stays O14. Release irdiff
   identical in hvcc, libpd and pdlang mode; `pdlang dev queue-diag` / `--all` moved only on the cycle-155
   `switch~` probes in the pd modes (the queue reports now lower `switch~` as the graph walk does). Tests:
   `crates/pdlang-codegen/src/lower/passes_cycle158_tests.rs` (the old chains vs the pass list on every corpus row, three modes; the
   D1c measurement). Evidence: `35ea9b65:harness/evidence/passes-cycle158/RESULTS.md`.

Then O7, one function per step: `resolve_edge` **done in cycle 159** (1.3: a dispatcher and ten family functions),
`QSim::send_inner` **done in cycle 160** (1.3: a dispatcher and twelve family functions), `build_queue_with` **done
in cycle 161** (1.3: its phases as 30 functions), `build_graph_module_inner` **done in cycle 162** (1.3: its phases
as 27 functions), `DelayPlan::build_in` **done in cycle 163** (1.3: its phases as 14 functions; taken ahead of
`ControlPlan::build_mode_core` because a D5 worker owned `crates/pdlang-control/src/control/plan.rs` that cycle), `resolve_raw_filter`
**done in cycle 166** (1.3: a dispatcher and four family functions, rca 98 / 104 / 444 -> 1 / 6 / 23; taken ahead of
`ControlPlan::build_mode_core` for the same reason), `resolve_source` **done in cycle 167** (1.3: a dispatcher and
six per-class functions, rca 86 / 116 / 396 -> 1 / 9 / 19; taken ahead of `ControlPlan::build_mode_core` for the
same reason), `ControlPlan::build_mode_core` **done in cycle 171** (1.3: its phases as 14 functions, rca
270 / 296 / 855 -> 1 / 10 / 49, largest `bmc_classify_edge` 46). O7 is complete.

O8 (explicit imports) **complete**: `crates/pdlang-codegen/src/lower/` **done in cycle 172** (the 17 non-test files, facades left; the
lower SCC split from one of 18 into size 8 + 3 + 2, `35ea9b65:harness/evidence/impslice-cycle172/`). `crates/pdlang-control/src/control/`
**done in cycle 173** (the 24 non-test files, facades left; the control SCC split from one of 23 into size 18 + 2,
with `ops` and `hvinit` leaving the control cycles, `35ea9b65:harness/evidence/impctl-cycle173/`). Both roots' facades
**done in cycle 174** (w1-facades, B-OP8): the 22 + 3 `pub use x::*;` re-export globs in `control.rs` and
`lower.rs` are now explicit `pub use x::{...}` naming only the symbols used outside each module, driven by the
compiler to zero warnings = master; a module's `pub(super)` / `pub(in crate::<root>)` items that the glob capped
keep a `pub(in crate::<root>) use x::{...}` line (a `pub use` of them is rejected, E0364). Compile-only: output
never changes (`35ea9b65:harness/evidence/facades-cycle174/verify_use_only.py master HEAD` PASS, 2 files identical outside
import statements). Both families' file-level globs and both roots' facades are now explicit. Remaining non-test
files starting with `use super::*;`: `crates/pdlang-control/src/control/` 0, `crates/pdlang-codegen/src/lower/` 0. O18 (rename `slice0` to `lower`) **done in cycle 175** (w1-rename). O13 (`pub(crate)` outside the library API, `unreachable_pub` on) **done in cycle 176** (w1-pubcrate). O23 (the crate split) **done**: the front end, control, codegen and driver are the workspace crates
`crates/pdlang-front`, `crates/pdlang-control`, `crates/pdlang-codegen` and `crates/pdlang-driver` (1.1); the root crate
keeps the lib re-exports and the thin `pdlang` binary. The control crate's `pub` surface is narrowed to what the
other crates use: every `pub` in `crates/pdlang-control/src` was lowered to `pub(crate)` and the all-targets workspace
build and clippy raised back only what another crate names (its test code included), the type of a kept `pub` field
or signature (`private_interfaces`), the declaration behind a kept `pub use` (E0364) and three `pub use` members that
would be unused imports (`timer_value`, `ts_eval`, `cell_range_value`, later dead-code candidates). `pub` lines
(items, fields, methods, `pub use`) 353 -> 342, `pub(crate)` lines 346 -> 357: the eleven narrowed are `random_step`,
`pd_random_step`, `pd_line_value` / `pd_line_done` / `pd_line_go` (definitions and re-exports), the `build_queue`
module and `TimedPlan::act` / `leaf_at`; the rest of the surface the crate split raised is named by codegen, the
driver or the root crate's tests. Visibility only: release IR identical in all three modes.

## 5. What part 2 did not measure

- The real build-time cost of an edit (part 1 measured `touch` only, R2.1).
- `src/main.rs` / `crates/pdlang-driver/src/driver/` coverage (the binary's tests are not in `cargo test --lib`).
- The question each `follows_pd()` site asks (1.4 is a reading of the grep lines, not a classification).
- Whether `ControlPlan::build`'s `lower_hv_init` re-run (D1c) is a no-op on an already-lowered patch: it is cited as
  a site to review, not as a measured redundancy. **Measured in cycle 158** (1.5 D1c): not a no-op; it refuses
  `p85_hv15.pd` in the pd modes after `desugar_gui`. Follow-up (a `crates/pdlang-control/src/control/` change, not made in cycle 158):
  correct the "a no-op there" comment at `crates/pdlang-control/src/control/plan.rs:92-93`, or run `lower_hv_init`'s `__hv_init`-send
  check once after `desugar_gui` in `front_end_passes` and drop the re-run; either needs the owner of
  `crates/pdlang-control/src/control/plan.rs`.
