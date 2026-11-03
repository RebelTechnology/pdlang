# pdlang — source module map (`Project/src/`)

Cycle 80 (BACKLOG B-AUD1) split the two largest files, `control.rs` (990 KB) and `slice0.rs` (1016 KB), into
modules. It was a pure move: same items, same names, same paths, same output (compare-bin 0 against master on the
three corpora, the unit-test list identical). Use this page to find the ONE module a change belongs in, then read
that module, not the whole tree. The map and the move's proofs are in `harness/evidence/aud1-cycle80/`.

## How the modules fit together

- `control.rs` and `slice0.rs` are still the module roots (Rust 2018 `foo.rs` + `foo/`). Each root holds its module
  doc, its imports, a few core types, and the `mod` declarations.
- Each child file starts with `use super::*;`, so it sees everything its root sees. The root re-imports each child
  with `pub use child::*;` (or `use child::*;` when the child has no `pub` item). Every old path still works:
  `crate::control::ControlPlan`, `pdlang::slice0::build_module_from_graph`, and so on.
- A child item that the root, a sibling or a test uses is `pub(super)`: visible inside its root's subtree only.
  Items that were `pub` before are still `pub`. A new item goes in the module of its concern. Make it `pub(super)`
  only if another module of the same root uses it.
- Each unit-test module has its own file next to the code (for example `control/queue_tests.rs`) but is still
  declared in the ROOT (`#[cfg(test)] mod queue_tests;`). Its tests therefore keep their full names
  (`control::queue_tests::...`). Add a test to the test module of its topic. Add a new test module in the root, in
  the same way.
- **Sweep anchors stay in `slice0.rs`.** `harness/sweep.py` reads every `const TEST_*_PD: &str = "...";` from
  `Project/src/slice0.rs` (and `pdparse.rs`) BY FILE NAME. Each anchor is a `#[cfg(test)] const` in the slice0
  root, and `slice0::tests` reaches it through `use super::*;`. A new anchor goes there, never in `slice0/tests.rs`.
  An anchor in `slice0/tests.rs` would silently drop its sweep row.

## `control` — the control (message) layer

| File | Concern |
|---|---|
| `control.rs` | Module doc. `MAtom`, `BoxAtom`, `CtlOp`, `Dispatch`, `PhasorMode`, `ControlPlan` (the plan types). The class predicates `is_engaging`, `is_signal_obj`, `is_ctl_supported`, `is_control_only`, `is_null_object`. |
| `ops.rs` | Control binops and unops: `BinOp`, `UnOp`, creation args, compile-time `binop_eval` / `unop_eval`. |
| `prims.rs` | hvcc's control primitives: value / routing objects, `@hv` primitive names, `__symhash`, control tables (`TableDef`, `table_defs`), `__list` ops, message hashes (`hv_hash_str`, `atom_hash`), switchcase / del keys. |
| `expand.rs` | Static-path templates (`TObj`, `Tmpl`) and `expansion` of libs/pd abstractions and heavy-language objects. |
| `desugar.rs` | Patch rewrites done before the schedule: GUI desugar, cyclone bitwise / comparison `__var`s, signal-binop `__var`s, value-object expansion (`expand_values`, `observable_values`). `else_knob_as_knob` (cycle 86: `else/knob` is a `knob`; run before every other rewrite, and before `hvinit::lower_hv_init`). `lower_midi_remote_sends` (cycle 87, B39's MIDI half: a `;` remote send to a MIDI input receiver name becomes pd2hv's `[msg]` -> `[s <name>]`; run by `build_queue` only). Cycle 90 (B78 BF-2 / BF-5 / BF-31, quotes `harness/evidence/cyccmp-cycle90/hvcc_quotes90.txt`): the six cyclone comparisons (`lessthan~` ... `notequals~`, their `<~` aliases and `cyclone/` spellings) go through the same `PdBinopObject` rules as `-~` `/~` `max~` `min~`: `is_bf5_binop` (BF5_SIG_BINOPS + `slice0::is_cyclone_comparison`) gates the unconnected-left `var 0`, the k = 0 default for a missing / non-number first argument (and its warning), and the symbol-led message drop; `insert_binop_vars` also accepts a comparison (`cmp`) and lowers an argument plus messages into the right inlet as hv2ir's `fc` (a `sig~ <arg>` into the right inlet, only `obj_args[0]` read); `insert_cyclone_cmp_vars` (cycle 57, a control-only inlet gets a `var 0`) now drops a symbol-led message box into that var (`remove_dead_msgs` removes a box that fed nothing else). Cycle 92 (B78 BF-2 / BF-5, B84 (f), quotes `harness/evidence/binop-cycle92/hvcc_quotes92.txt`): `BF5_SIG_BINOPS` now holds `+~` and `*~` too (the same `PdBinopObject`, BN01 BN02: an unconnected left inlet gets the `var 0`, a missing / non-number argument is k = 0 with its warning, a symbol-led message into the var is dropped, an argument plus control messages into the right inlet is `fc`); `pow~` is the one vanilla binop left out. `check_cyclone_bitwise_lets` (B84 (f), BN17-BN22): a connection into inlet >= 2 of `bitand~` `bitor~` `bitxor~` (>= 1 of `bitnot~`) or out of outlet >= 1 is refused, as hv2ir's `connects to out-of-range let` does; `build_graph_module` runs it before `drop_cyclone_bitwise_messages`. |
| `hvinit.rs` | Cycle 85 (B95): `lower_hv_init`, a user `[r __hv_init]` as an init receiver (run first by `ControlPlan::build`, after `else_knob_as_knob`). |
| `msg.rs` | Message boxes (`parse_msg_body`, `split_msg`), print labels, buses, host-less receives, remote sends (`augment_remote`), trigger casts, and the static path's refusal reasons. |
| `sim.rs` | The static schedule: the compile-time message simulation `Sim` (struct and main `impl`), list-fed inlets, print-only nodes. |
| `classes.rs` | Class checks: hvcc's own rejections (`check_hvcc_rejects`), signal sub-patches, and B50's lowered-class lists (`check_lowered_classes*`, `HVCC_CLASSES_*`). |
| `plan.rs` | `impl ControlPlan`: which path a patch takes (static / timed / sig->ctl / queue) and the plan builders. Also `random_step` and `ms2samples`. `midi_signal_plan` (cycle 88, B99 (b)): a MIDI patch (input object, user `[r __hv_<x>in]` or output object) whose control part meets the signal graph takes the host-parameter path's coupling rules (`params.rs` `param_coupling_*`, `queue_plan_with_signal_cells`); any other coupling is refused with the MIDI text + the failing edge. Cycle 93 (B-OP7 (c)): `build_on_stack` splits at the end of the host-parameter branch: a patch with a plain host receiver (`host::plain_host_recvs`) tries the run-time queue FIRST (`build_queue` when `midi_decoupled`, else `midi_signal_plan` with `adc_ok` true: the ctx ABI lowers `adc~`, slice0 re-checks per ABI); a queue refusal falls back to `build_static_family` (the rest of the old `build_on_stack`, moved unchanged), whose refusal gets `; the run-time control queue refuses it: <cause>` appended (D102's inert lowering keeps a reworded warning). |
| `timed.rs` | The TIMED static class: symbolic timestamps (`TsExpr`), `TimedPlan`, the timed `impl Sim`, decision-tree exploration over sample rates, `TIMED_*` refusals. |
| `libs.rs` | The verbatim hvcc libs/pd sources (`LIB_METRO` ... `LIB_POLYTOUCHOUT`) that the expansions read. |
| `host.rs` | Run-time queue diagnostics (`QUEUE_*_REFUSAL`), `HostEvent`, and the MIDI input / output classes. `is_midi_in_recv` (cycle 87, B98): a receive of one of the 8 MIDI input receiver names is a host receiver with or without a MIDI input object. Cycle 89 (B99 (a) + (c)): `midiout` is the seventh MIDI output class (`MIDI_OUT_CLASSES`, `LIB_MIDIOUT` in `libs.rs`, `midi_lib` in `params.rs`); `MIDI_OUT_SENDS` lists 8 host output sends, `__hv_midiout` and `__hv_midioutport` with `HOST_SEND_ANY` (the message passes as it arrives; `qsim.rs` `s` branch); `has_midi_out_send` / `host_send_of`: a USER `s __hv_<x>out @hv_param` is a host output call too (`plan.rs` routes such a patch to the queue like a MIDI object; the dac~-less diagnostic in `slice0/build.rs` names the control cause); texts `HOST_SEND_SHAPE_REFUSAL`, `HOST_SEND_ANY_SHAPE_REFUSAL`, `MIDI_SEND_SIGNAL_REFUSAL`. Cycle 93 (B-OP7 (c), quotes `harness/evidence/hostr-cycle93/hvcc_quotes93.txt`): `plain_host_recvs` (the connected `r NAME` nothing in the patch sends to, D102's proof rule: they are host receivers), `runtime_named_sender` (a `list store` or an `s` whose right inlet is connected: every receive unproven; judged on the patch BEFORE the queue expands its libs), `recv_label` (class and node of a receive in a diagnostic, a GUI's generated receive names the GUI), `HOST_RECV_SIGNAL_REFUSAL`, `QUEUE_REFUSES_IT`. |
| `params.rs` | Host parameters (`extern_decl`, `HostParam`, `host_params`), the queue path's signal coupling (`q_*_target`, `param_coupling_*`), `env~` args, `random` seeds. Cycle 90: `binop_inlet_is_mixed` (a vanilla signal binop or cyclone comparison inlet with both a signal and a control edge; `plan.rs` uses it to give the static path's message-edge refusal the `MIXED_INLET_REFUSAL` text, since hvcc rejects that shape). |
| `queue.rs` | The run-time queue program (`QV`, `QE`, `QStmt`, `QTarget`, `QueuePlan`), `rt_binop` / `rt_unop`, and the reference machine `QMachine` (`QueuePlan::run`). |
| `queue_libs.rs` | Queue-path libs/pd templates and `expand_queue`. |
| `qsim.rs` | The queue evaluator `QSim`, which builds the dispatch program. |
| `bounds.rs` | Pending bounds: the metro-fed delay timing bound (Rule P), exclusive gate pairs and the relational bound (Rule R). |
| `range.rs` | Rule I: the bound under the declared parameter ranges (`Iv`, `RangeFacts`, `PDLANG_ASSUME_PARAM_RANGE`). |
| `rule_t.rs` | Rule T: the pass-2 elapsed-time walk and the restartable-feeder bound. |
| `t4.rs` | T4: the per-burst counting bound. |
| `build_queue.rs` | Shared dispatch bodies (outlining) and `build_queue`, the queue path's entry point. Also the queue table helpers. Cycle 93: `build_queue` adds every `plain_host_recvs` name to `host_names` AND `host_events` (five targets: a bang and 1..4 floats), records them in `QueuePlan::plain_host` (read only by the render ABI's warning), and accepts an unsent receive with no outgoing connection as inert. |
| `*tests.rs` | 19 unit-test modules at cycle 80 (`tests`, `timed_tests`, `queue_tests`, `strict_tests`, `binop_var_tests`, ...), plus one per later cycle's topic (e.g. `hvinit_cycle85_tests`, `midirecv_cycle87_tests`, `midisig_cycle88_tests`, `midiout_cycle89_tests`: `midiout` and the user out-extern list sends, quotes `harness/evidence/midiout-cycle89/hvcc_quotes89.txt`; `cyccmp_cycle90_tests`: the six cyclone comparisons' BF-2 / BF-5 / BF-31 rewrites and the mixed-inlet text; `hostr_cycle93_tests`: which receives are plain host receivers, D102's proof rule, the queue-or-inert choice, the inert unconnected receive; `slice0::host_input_tests` gained the JIT = reference test over the plain-receiver probes). |

## `slice0` — the signal graph walk and IR emission

| File | Concern |
|---|---|
| `slice0.rs` | Module doc, inkwell imports, hvcc constants, `hv_noise_init_state`, and ALL 39 sweep anchors (`TEST_*_PD`). |
| `signal.rs` | The walk's value types: `Signal` and the osc / filter / biquad instances. Also `adc~` keys, the pub helpers (`adc_channels`, `queue_diag`, `queue_census`, ...), signal unops and cyclone classes. |
| `plans.rs` | Per-patch lowering plans: `BinRight`, `ReadKind`, the `SendRecvPlan` struct, `InletOrder`, `FmaPlan`. |
| `delay.rs` | The delay family: `DEFAULT_MAX_SR*`, `DelayTable` / `DelayReader` / `DelayPlan` / `VdReader`, delay args. |
| `hv_order.rs` | hvcc's per-graph signal order for the delay family and `snapshot~` (`HvGraphs`). |
| `sendrecv.rs` | `impl SendRecvPlan` (`s~` / `r~` / `throw~` / `catch~`). |
| `resolve.rs` | Resolving an edge to the value it carries: `resolve_signal`, `resolve_fanin`, `resolve_edge`. Cycle 91 (B78 BF-7 / BF-24 / BF-25, quotes `harness/evidence/cycbit-cycle91/hvcc_quotes91.txt`): the four cyclone bitwise abstractions (`bitand~` `bitor~` `bitxor~` `bitnot~`, `Signal::Cmp` with a bitwise op / `Signal::BitNot`) read no creation argument, so none is checked (`libs/cyclone/bit*~.pd` has no `$n`); an inlet with no signal connection (never connected, or fed only by a message that `control::drop_cyclone_bitwise_messages` dropped, or pruned by an unconnected `[pd sub]` inlet~) is `Signal::Sig(zero_inlet_key(node), 0.0)`, hvcc's ZERO buffer (`x OP 0`, `0 OP y`, `0 OP 0`, `~0 = -1`). Cycle 92 (B78 BF-5, quotes `harness/evidence/binop-cycle92/hvcc_quotes92.txt` BN05 BN08): `resolve_edge` starts with the `*~` hv2ir DELETES (k = 0, nothing on its right inlet: `*~ 0`, `*~`, `*~ foo`; `InletOrder::dropped`): into a `dac~` or the right inlet of `+~` `-~` `/~` `max~` `min~` it is `Signal::Sig(zero_inlet_key(node), 0.0)` (a `+0`, whatever its input is: `x * 0` of an inf was NaN); into anything else (a left inlet removes the destination in turn, BN05) the edge is refused (master computed `0 * x + 3` there). |
| `filters.rs` | Filter / unop creation args, inner state keys, the `cos~` expansion, the binop right operand (cycle 92: its argument-plus-signal refusal says hvcc rejects it too). |
| `eval.rs` | `eval_node`: the per-sample IR lowering of one node. |
| `build.rs` | The pub builders (`build_module_from_graph*`, `build_ctx_module_from_graph*`) and the graph walk `build_graph_module_inner`. |
| `rt.rs` | `StateAbi`, ctx slots (`StateAlloc`), and the control run time: the static / timed / deferred / sig->ctl delivery IR. |
| `abi.rs` | The two ABIs' process loops: `emit_block_loop` (`pdlang_render`) and `emit_ctx_process` (ctx `pdlang_process`). |
| `kernels.rs` | Parameter info, `build_module_from_text`, the `osc~` / `phasor~` kernels, scalar maths helpers (`log2_f32`, `libm_call_f32`, ...). |
| `queue_init.rs` | The run-time queue: ctx layout (`QLayout`), init, the `env~` / `snapshot~` kernels, the host send. |
| `queue_gen.rs` | The run-time queue's dispatch functions: `build_queue_fns` and `QGen` (a `QueuePlan` lowered to IR). |
| `*tests.rs` | 13 unit-test modules at cycle 80, plus one per later cycle's topic (e.g. `binop_cycle92_tests`: `+~` `*~` unconnected-left / `foo` / non-float-message forms, the deleted `*~`, the cyclone bitwise out-of-range lets, 8 tests over batch 1 / batch 19 probes and `harness/evidence/binop-cycle92/probes/`; `cycbit_cycle91_tests`: the four cyclone bitwise objects' unused creation arguments and zero-buffer inlets, 7 tests over batch 19's probes and `harness/evidence/cycbit-cycle91/probes/`). `tests.rs` is about 289 KB, the one file over the ~250 KB guideline. It is a single test module, and splitting it would rename its tests. |

The other files (`lib.rs`, `main.rs`, `pdlex.rs`, `pdparse.rs`, `pdtree.rs`) did not change.
