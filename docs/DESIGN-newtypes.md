# DESIGN — index newtypes (`NodeId`, `InletIdx`, `OutletIdx`, `CellId`)

Status: a census, the types and a build order; steps 1 (the types), 2 (`OutletIdx`), 3 (`InletIdx`), 4 (`CellId`) and 5 (the `NodeId` flip) are built, and of the node propagation steps 6a (the front end, with the readers of its places map), 6b (the codegen pipeline and the driver), 7 (control's schedule, less the declarations its maps share with the simulators and codegen), 8 (`control/desugar.rs`), 9 (`control/desugar/`), 10 (control's simulators, with the schedule's maps they take whole), 11 (control's libraries, `ext.rs` / `ext_q.rs` among them), 12 (`lower/resolve.rs`), 13 (`lower/eval*`, `lower/sigexpr*`, `lower/filters.rs`, `lower/switch.rs`) and 14 (`lower/unit*`, `lower/delay*`) (section 3), and of step 15's seams 15a (`ControlPlan`'s `line~`, `phasor~`, `osc~` and `sig~` lists and `SigCtl::snaps`), 15b (`QueuePlan`'s `osc_cells`, `phasor_nodes` and `phase_cells`), 15c (`QueuePlan`'s `vline_cells` and the `tab*` and `delr` cells), 15d (the driver's diagnostic placement), 15e (the control crate's internal node families), 15f (the delay DSP walk), 15g (`CtlOp`'s nodes), 15h (the timing bounds' cell maps), 15i (`QueuePlan`'s other node lists, the queue's node records, `gui_first` and `range_walk`'s interval maps), 15j (`no_host_input` with the host receiver lists, `recv_label`'s and `line_block`'s node, `ThrPlan::node`, the `[else/receiver]` cells), 15k (`HostLess::recv`, `QSim::cell_of`'s key, `GuiBox::node`, `pd_bind_serial`'s node), 15l (the no-bang and `makenote` posts' box, the load-time name and `value` folds, the interval fold's cells) and 15m (the node in codegen's signal and delay plans, `region_switch_flag`, the `tabsend~` and `random` helpers, the static simulator's `expr` and `line` maps, the plans' last node lists). Every place the compiler's Rust carries the index of
a node, an inlet, an outlet or a run-time queue cell as a bare `usize` / `u32` is counted below, by crate, by kind and
by the shape that carries it, so that the four index newtypes of `docs/ARCHITECTURE.md` 3.2 row O16 (R1.4 entity ids,
R2.4) can be built one behaviour-preserving step at a time. Measured on the tree of 2026-12-20.

## 1. What was counted

A census script kept outside this repository reads every tracked `crates/**/*.rs` and `src/**/*.rs` (604 files, 467 of
them test files: `*_tests.rs`, `tests.rs`, `tests/`; a `#[cfg(test)] mod { }` body inside another file counts as test
code), with comments, strings and char literals blanked first, and counts:

- **Declarations** whose type carries a `usize` or `u32` (alone, or inside an `Option`, `Vec`, slice, tuple or map):
  function and closure parameters, struct fields, enum variant fields, typed `let`s and return types.
- **Uses** of the patch's index fields (`Node::index`, `Edge::src_node` / `src_outlet` / `dst_node` / `dst_inlet`),
  of `Patch::node(..)`, of `SUB_BASE`, and the `Node { .. }` / `Edge { .. }` literals that write them.
- **Arithmetic and serialisation** on those indices, line by line in non-test code.

A declaration's **kind** is read from its name first: a node (`node`, `src`, `dst`, `ni`, `nid`, `*_node`, `*_nodes`,
`*_box`, ...), an inlet (`inlet`, `inl`, `*_inlet`), an outlet (`outlet`, `outl`, `*_outlet`), a queue cell (`cell`,
`*_cell`, `*_cells`), a slot (`slot`, `*_slot`: a ctx state slot of the lowering, not a queue cell) or a canvas
(`canvas`, `cv`, `sub`, `parent`). A generic name (`n`, `i`, `k`, `idx`, `from`, `cur`, ...) and every other name is
then read from its uses in the function that declares it (in the file, for a field): `patch.node(n)`,
`x.index == n`, `e.dst_inlet == n`, `cells[n]`, `QE::Load(n)`, `seen.insert(e.src_node)`, `node: n` in a literal.
A name neither reading places stays `unclassified` (949 in non-test code: mostly loop counters, positions in a list
and the queue program's other numbers) or `other` (a length, a depth, a time, a hash: 2,638); `mixed` (9) is a name
used as two kinds in one function. These are counts from the text: the compiler, not the census, finds every site a
type change reaches (section 3).

### 1.1 Declarations by site and kind (non-test code)

| Site | node | inlet | outlet | cell | slot | canvas | mixed | other | unclassified | all |
|---|---|---|---|---|---|---|---|---|---|---|
| function parameter | 473 | 166 | 21 | 56 | 18 | 6 | 0 | 935 | 494 | 2,169 |
| closure parameter | 129 | 36 | 10 | 5 | 3 | 1 | 9 | 53 | 293 | 539 |
| struct field | 111 | 10 | 8 | 63 | 9 | 4 | 0 | 549 | 65 | 819 |
| enum variant field | 10 | 5 | 3 | 20 | 12 | 0 | 0 | 163 | 40 | 253 |
| typed `let` | 114 | 2 | 4 | 16 | 15 | 4 | 0 | 470 | 54 | 679 |
| return type | 29 | 11 | 3 | 21 | 5 | 15 | 0 | 468 | 3 | 555 |
| **all** | **866** | **230** | **49** | **181** | **62** | **30** | **9** | **2,638** | **949** | **5,014** |

The four kinds of O16 are 1,326 declarations in non-test code (716 of them function parameters: 473 node, 166
inlet, 21 outlet, 56 cell), in 71 (node), 46 (inlet), 27 (outlet) and 22 (cell) files. Of the node declarations 497
are read from the name and 369 from the uses; inlet 203 / 27, outlet 35 / 14, cell 137 / 44. Test code adds 181 more
(109 node, 37 inlet, 24 outlet, 11 cell), out of its 1,724 index-typed declarations.

### 1.2 By crate (non-test code)

| Crate | node | inlet | outlet | cell | slot | canvas | other + unclassified | all |
|---|---|---|---|---|---|---|---|---|
| front (`crates/pdlang-front`) | 46 | 17 | 12 | 0 | 1 | 5 | 270 | 351 |
| control (`crates/pdlang-control`) | 536 | 166 | 29 | 171 | 4 | 10 | 1,866 | 2,782 |
| codegen (`crates/pdlang-codegen`) | 273 | 47 | 8 | 10 | 57 | 12 | 1,341 | 1,748 |
| driver (`crates/pdlang-driver`) | 11 | 0 | 0 | 0 | 0 | 3 | 118 | 132 |
| extrt, the root crate | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 1 |

The control crate holds two thirds of the node and inlet declarations and nearly every cell; codegen holds the slots.

### 1.3 Shapes: scalars, collections, tuples, map keys

Most index declarations are scalars (`node: usize`, `inlet: usize`, `cell: u32`). The rest carry the index inside a
collection, which a type change must reach as well:

- **Map and set keys** (non-test): a node key in 98 control, 36 codegen and 2 front declarations (`HashSet<usize>` of
  visited / kept / dead nodes, `HashMap<usize, u32>` node to cell, `BTreeMap<usize, ..>` of the `Patch` fields of 1.5);
  a cell key in 35 control declarations (`HashMap<u32, ..>` of cell values, `HashSet<u32>` of written cells); 4 inlet
  and 4 outlet keys.
- **Tuples** (non-test): a node in 17 control, 22 codegen, 3 front and 4 driver tuples (`(usize, usize)` node and port
  pairs, `(usize, String)` node and name, the lowering's order lists where they are filled); a cell in 37
  control tuples (`Vec<(usize, u32)>`: node and its first cell, the `QueuePlan` lists `sig_cells`, `osc_cells`,
  `line_cells`, ...).
- The most frequent index-carrying types in non-test code: `HashSet<usize>` 84, `Vec<(usize, usize)>` 54,
  `&mut Vec<(usize, f64)>` 45, `&mut Vec<(usize, f32, FilterKind)>` 45, `HashMap<usize, u32>` 42,
  `HashMap<usize, usize>` 32, `HashSet<u32>` 32, `Vec<(usize, u32)>` 24, `Vec<(usize, String)>` 24,
  `Option<(usize, usize)>` 21 (each counted once per declaration, whatever its name's kind). The two `&mut Vec` types
  are the lowering's per-class node order lists (`oscs_order`, `lops_order`, `noises_order`: `lops_order.push((n.index,
  disc, kind))`), handed through about 45 functions that only pass them on, so the census reads most of them as
  `other`: a node the census does not see is still reached by the compiler once the type changes.

### 1.4 Uses of the patch's index fields

| Use | front | control | codegen | driver | root | non-test | test |
|---|---|---|---|---|---|---|---|
| `Node::index` (`.index`) | 96 | 1,059 | 1,255 | 1 | 1 | 2,126 | 286 |
| `Edge::src_node` | 54 | 554 | 292 | 1 | 1 | 666 | 236 |
| `Edge::dst_node` | 50 | 518 | 280 | 1 | 1 | 623 | 227 |
| `Edge::dst_inlet` | 34 | 329 | 224 | 0 | 1 | 490 | 98 |
| `Edge::src_outlet` | 30 | 122 | 95 | 0 | 0 | 211 | 36 |
| `Patch::node(..)` | 18 | 557 | 237 | 0 | 1 | 559 | 254 |
| `SUB_BASE` | 32 | 78 | 131 | 6 | 0 | 119 | 128 |
| `Node { .. }` literal | 8 | 92 | 12 | 0 | 0 | 81 | 31 |
| `Edge { .. }` literal | 29 | 72 | 18 | 3 | 0 | 102 | 20 |
| a `Diag` / `Warning` node (`.node`) | 19 | 73 | 103 | 48 | 0 | 178 | 65 |

(The crate columns hold test and non-test code together; `.index` counts the two other fields of that name, in
codegen's test-process helpers, too.) Of the 3,414 non-test reads of `Node::index`, `Edge::src_node` and
`Edge::dst_node`, by what is around each read on its line:

| Context of the read | non-test | test |
|---|---|---|
| compared with another of the three (`e.dst_node == n.index`) | 777 | 171 |
| the argument of `Patch::node` | 189 | 32 |
| copied into a `Node` / `Edge` literal | 38 | 1 |
| a key or element of a collection (`seen.insert(e.src_node)`) | 424 | 10 |
| projected by a closure (`.map(\|n\| n.index)`, `.any(..)`) | 346 | 285 |
| `SUB_BASE` arithmetic | 37 | 21 |
| other: a call argument, arithmetic, a binding, a return | 1,603 | 212 |

The first three rows (1,004 reads) need no edit when the three fields and `Patch::node` change type together; the rest
reach a `usize` declaration of 1.1 and need one until that declaration is typed too (section 3, step 5).

### 1.5 Where an index crosses a crate

- **The `Patch` API** (front -> control, codegen, driver). The fields `Node::index`, the four `Edge` fields,
  `Patch::node(index: usize)` and the node-keyed fields of `Patch`: `nonfinite_args: Vec<(usize, usize, String)>`
  (node, argument position, token), `nesting: BTreeMap<usize, (u32, usize)>`, `outlet_ranks: BTreeMap<usize, usize>`
  (node to outlet number), `hv_outlets: BTreeMap<usize, Vec<usize>>`, `tabosc_scalar_sigs: Vec<usize>`,
  `switched: BTreeMap<usize, usize>` (canvas to node), `pd_send_parts: BTreeMap<usize, usize>` (node to node);
  `canvases`, `hv_tree` and `pd_canvases` are keyed by canvas id and hold canvas ids and ordinals. Of the front
  crate's 26 public items whose signature or fields carry a node, inlet, outlet or slot index, 22 are named in another
  crate: `Patch`, `Edge`, `Patch::node`, `Diag`, `Warning` (and `Warning::new`), `Diag::at_node` (295 calls),
  `inside_of`, `send_part_of`, `send_part_box`, `SignalIntoControl`, `ExprBox`, `FexprBox`, `bang_only_source`,
  `bind_names` and `pdtree`'s `root_connect`.
- **The diagnostics** (control, codegen -> driver). `Diag::node: Option<usize>`, `diag::Edge { src, outlet, dst,
  inlet }`, `Links::inside: Option<(usize, Box<str>)>`, `Rare::send_parts: Vec<(usize, usize)>`, `Rare::names:
  Vec<usize>` and `Warning::node`. The driver places a refusal by its node (`driver/diag.rs`: `places:
  BTreeMap<usize, Place>`, `r.node < sub` against `SUB_BASE`, `tree.root_item(node)`) and prints an unplaced box as
  `object <n>`: the node index is part of the error text.
- **`control` -> `lower`.** Of the control crate's 34 public items carrying such an index, 23 are named in codegen:
  `QueuePlan` (its `(usize, u32)` node and cell lists, `phasor_nodes`, `plain_host`, `no_host_input`), `QDelay`,
  `QEnv`, `QExt`, `QExtArm`, `QExtClock`, `QGui`, `QThr`, `ThrPlan`, and the functions `add_gui_box`,
  `ctor_scalar`, `inlet_scalar`, `line_block`, `pd_mtab_send_key`, `phasor_mode`, `proxy`, `recv_label`,
  `run_cell`, `run_host_cell`, `set_gui_record`, `timer_unit`. The queue program itself (`QE`, `QStmt`) names cells
  by `u32`: `QE::Load(u32)`, `QStmt::Store(u32, QV)` and the `cell: u32` of `SetInc`, `LineSet`, `SetBits`, ...
  (449 `QE::Load(` / `QStmt::Store(` uses in non-test code, 143 in tests, in 36 files).
- **codegen -> driver**: `compile::with_neutralised(nodes: &[usize], ..)`, which the driver's tests call.

### 1.6 Arithmetic and serialisation

Non-test lines, by crate:

| What the line does | front | control | codegen | driver | all |
|---|---|---|---|---|---|
| canvas arithmetic: `canvas * SUB_BASE + ordinal`, `index / SUB_BASE` | 17 | 37 | 39 | 2 | 95 |
| a fresh node index: `nodes.iter().map(\|n\| n.index).max() .. + 1` | 0 | 33 | 4 | 0 | 37 |
| a fresh node index: `next += 1` | 2 | 25 | 3 | 2 | 32 |
| other arithmetic on `.index` (`n.index + 1`, a difference) | 3 | 49 | 20 | 0 | 72 |
| a `Vec` / slice indexed by a node index | 0 | 3 | 19 | 0 | 22 |
| a `Vec` / slice indexed by an inlet or outlet | 0 | 7 | 2 | 0 | 9 |
| `format!` / `write!` of an index | 1 | 95 | 6 | 4 | 106 |

- **Arithmetic.** A node index is `SUB_BASE * k + ordinal` for the k-th flattened canvas (`SUB_BASE = 1 << 20`,
  `pdparse.rs`; `MAX_CANVASES` keeps every index below 2^32, which the memo's `NodeId` already relies on). The passes
  that add nodes take a fresh index past the largest one and count up from it (the 69 lines of the table: in control
  `desugar.rs` most of them, `desugar/canvasmeth.rs`, `dial.rs`, `extload.rs`, `iemmeth.rs`, `trace.rs`,
  `elsereceiver.rs`, `hostgui.rs`, `queue_libs.rs`, `build_queue.rs`; in codegen `lower/resolve.rs`, `lower/delay.rs`,
  `lower/eval/tabsig.rs`, `lower/sigexpr/inlets.rs` and `lower/switch.rs`). A queue cell is an offset into the queue's cell array:
  a `line~` holds the four cells `cell..cell+3`, a pd-mode `line~` seven, and codegen loads `cells[c]`.
- **Serialisation.** A node index is printed in refusal texts (`` `{}` (node {}) ``, `edge src node {} not found`), in
  the driver's `object <n>`, in hashed labels whose hash reaches the IR (`hv_hash_str(&format!(" gui {} ", index))`
  in `control/hostgui.rs`), in the memo key's `Display`, and in keys built as text (`format!("\0format\0{}\0{:?}",
  node, r)`). 193 non-test lines format a value with `{:?}`, some of them lists of nodes in a refusal text. Test
  fixtures write indices as integer literals: the 31 `Node { .. }` and 20 `Edge { .. }` literals of 1.4, the
  `Some(3)` a test compares a `Diag::node` with, and `pdparse::dump`'s text, which tests compare whole.

### 1.7 Numbers that only look like one of the four

- **Slots** (62 declarations, 57 in codegen, 13 files): the lowering's ctx state slots (`lower/rt.rs` `Slot`,
  `lower/eval/tabsig.rs`, the memo's `slot: u32` keys). They never leave codegen, and the memo key already names each
  slot's family by its variant.
- **Canvas ids** (30 declarations): `index / SUB_BASE`, the keys of `Patch::canvases`, `hv_tree`, `pd_canvases`.
- **The queue program's other numbers**: its locals (`QV::L(u32)`, `QStmt::Let(u32, ..)`), its delay and target
  numbers (`QStmt::Sched { delay, target, .. }`), table ids and hashes, all `u32` beside the cells.
- **Counts, depths, lengths, times**: the largest `other` names besides the order lists of 1.3 are `depth` (179: a
  recursion bound), `out`, `loc`, `len`, `ts`, `cap`, `now`.

## 2. The types

### 2.1 The four types

| Type | Inner | Home | Made by | Read as |
|---|---|---|---|---|
| `NodeId` | `u32` | `crates/pdlang-front/src/ids.rs` | the parser (a box's ordinal in its canvas), the flattening (`NodeId::in_canvas`), a pass adding a node (`Patch::next_id`) | `Node::index`, `Edge::src_node` / `dst_node`, `Patch::node`'s argument, a `Diag`'s node, every node parameter, field and key |
| `InletIdx` | `u32` | `ids.rs` | a `#X connect` record's fourth field, a pass wiring a new edge | `Edge::dst_inlet`, `diag::Edge::inlet`, every inlet parameter |
| `OutletIdx` | `u32` | `ids.rs` | a `#X connect` record's second field, `Patch::outlet_ranks`' values | `Edge::src_outlet`, `diag::Edge::outlet`, every outlet parameter |
| `CellId` | `u32` | `crates/pdlang-control/src/control/queue/cell.rs`, re-exported by `queue.rs` beside `QV` and `QE` | the queue builder's cell allocation (`cells.len()`) | `QE::Load`, `QStmt::Store` and every `cell` field of the queue program, `QueuePlan`'s cell lists, codegen's cell loads |

`u32` throughout: the memo's `NodeId` is `u32` and `MAX_CANVASES` bounds every node index below 2^32; the queue
program's cells are `u32` already; no class has 2^32 inlets. A `u32` halves the size of an `Edge` (16 bytes in place of
32) and of every node-keyed map entry.

### 2.2 Derives and printing

Each type is `#[repr(transparent)]` with `#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]`:

- **`Ord`** orders as the number does, so every `BTreeMap` keyed by a node (1.5), every sort by node and every
  `max()` of indices gives the same order as today. **`Hash`** of a `u32` feeds `write_u32`; the one hasher of the
  tree that is not std's random one, `control/qrange.rs`' `FxHasher`, sends `write_u32` and `write_usize` to the same
  `write_u64`, so its hashes, and the order its maps iterate in, do not move.
- **`Debug` and `Display` are written by hand and print the bare number**, as `usize` does (`3`, never `NodeId(3)`):
  every refusal text, `{:?}` of a list of nodes, hashed label (1.6), memo key and `pdparse::dump` stays byte-identical,
  and a test that compares a text needs no change. A derived `Debug` would change the 193 `{:?}` lines' output
  wherever they print an index.
- **`Default`** on `CellId` only: cell 0, as `u32`'s default, so the queue's structs that derive `Default` (six in
  `control/queue.rs`) keep deriving it once a field is a `CellId`. No node, inlet or outlet has a meaningful default.

### 2.3 Conversions

- **Made and read**: `NodeId::new(usize) -> NodeId` (panics past `u32::MAX`, as the memo's does) and
  `NodeId::index(self) -> usize` (the memo's names, kept); the same for `InletIdx` and `OutletIdx`; `CellId::new(u32)`
  (a `const fn`: it cannot panic),
  `CellId::get(self) -> u32` (the value an IR constant takes) and `CellId::index(self) -> usize` (`cells[c.index()]`).
- **A constant**: `from_u32(u32) -> Self` on `NodeId`, `InletIdx` and `OutletIdx`, a `const fn` that cannot panic
  (a `u32` always fits), for an index named as a constant (`IDENT_REST_INLET`, `SIG_LET_INNER_INLET`, the hvcc
  `tabwrite~`'s synthetic inlets). `new` stays a plain `fn`: its formatted panic message is not allowed in a `const
  fn` (rustc E0015).
- **Canvas arithmetic**, in `ids.rs`, which takes `SUB_BASE` from `pdparse.rs` (re-exported there, so
  `pdparse::SUB_BASE` paths stay): `NodeId::in_canvas(canvas: usize, ordinal: usize)`, `NodeId::canvas(self) ->
  usize` and `NodeId::ordinal(self) -> usize` replace the 95 lines of `SUB_BASE` arithmetic.
- **A fresh node**: `Patch::next_id(&self) -> NodeId`, exactly the passes' `max().unwrap_or(0) + 1` (one past the
  largest index, `1` for an empty patch), and `NodeId::succ(self) -> NodeId` for the `next += 1` loops; a site that
  computes its start another way keeps its own form, with `succ`.
- **A cell offset**: `CellId::offset(self, k: u32) -> CellId` for `cell..cell+3` and the pd-mode `line~`'s seven.
- **Nothing implicit**: no `From<usize>`, no `Deref`, no arithmetic operators and no `PartialEq<usize>` (which would
  let an untyped comparison pass unseen). Each conversion is a named call, so `git grep` counts what is left.
- **The bridge**, while the steps of section 3 run: `NodeId::from_untyped(usize) -> NodeId` and
  `NodeId::untyped(self) -> usize` (the same pair on the other three types), written only by the bridge script at the
  seam between typed and untyped code, and nowhere else. The last step deletes them; the
  build then proves no untyped seam is left. (One name for both is not possible: an associated function and a method
  of one name collide in an `impl`.) The bridge is spelt apart from `new` / `index` so that the permanent
  conversions (a parser making an index, a `Vec` indexed by one) are not counted as seams.

### 2.4 Index arithmetic and `Vec` indexing

Code that computes with an index does it through the methods of 2.3: canvas and ordinal, `next_id` / `succ`, a cell
`offset`. What is left is a real conversion and reads `index()`: a `Vec` indexed by an index (22 lines by a node, 9 by
an inlet or outlet, the queue's `cells[c]`), and the few differences of two indices (`n.index + 1` of 1.6 that is not
a fresh index), each read once by the step of its file and either given a method or left as `index()` arithmetic.

### 2.5 The memo's `NodeId`

Reused: `lower/memo.rs`' private `NodeId(u32)` is the same thing (a parsed node's index, `u32`, `new` that panics past
32 bits, `index()`, a `Display` of the number), so its definition is deleted and the memo imports
`pdlang_front::ids::NodeId`; its 20 `NodeId::new` and 3 `.index()` calls stay as they are, and once the node
parameters are typed the memo keys take a `NodeId` with no conversion. Two types of one meaning would need a
conversion at every memo key, and their `Display`s could drift apart.

### 2.6 Home

`crates/pdlang-front/src/ids.rs`, a module of the base layer (`docs/ARCHITECTURE.md` 2) beside `compat.rs` (the mode)
and `diag.rs` (the diagnostics, whose fields take the types): the front end makes the node, inlet and outlet indices,
and every crate reads them. `pdparse` re-exports `NodeId`, `InletIdx` and `OutletIdx`, as it re-exports
`CompatMode`. Not `compat.rs`, which holds the mode and its questions. `CellId` lives with the queue program, in
`control/queue/cell.rs`, re-exported by `control/queue.rs` and `control`: the front end knows nothing of the queue,
and codegen already names the queue program's types from there; a file of its own keeps the type's definition and
tests apart from `queue.rs`' uses, which the bridge script edits. The layering guard's list of front-end files gains `ids.rs`.

### 2.7 clippy and `cargo fmt`

- The bridge script's edits lengthen lines (`.untyped()` is 10 characters): each round ends with `cargo fmt`, and a
  step's last commit is formatted.
- No lint needs an allow: `new` takes an argument (`new_without_default` does not apply); `succ`, not `next`
  (`should_implement_trait`); `index(self)` and `untyped(self)` take a `Copy` self by value, as
  `wrong_self_convention` allows. `cargo clippy --all-targets` clean after each step, as today.
- `unreachable_pub`: the types are `pub` items of a `pub` module that other crates name.

### 2.8 Alternatives weighed

- **Rename `Node::index` to `id`**: rejected. It would touch all 2,412 `.index` reads, including the 1,004 that need
  no edit for the type change (1.4), and every pending change in `control/` and `lower/`.
- **A `usize` inner type**: rejected; the memo's 32-bit key and `MAX_CANVASES` already fix 32 bits, and `u32` keeps
  `Edge` and the node maps small.
- **Leaves first** (typed accessors `Node::id()` / `Edge::src()` beside the `usize` fields, each family switched to
  them, the fields flipped last): rejected. Every read is rewritten twice (to the accessor, then back to the field, or
  the accessors are kept and the fields made private, which needs a constructor for each of the 112 `Node` and 122
  `Edge` literals and setters for the 36 field assignments).
- **One change for everything**: rejected; about 6,000 sites in one review, and no family's propagation can be judged
  on its own. The flip of section 3 step 5 is one change because it is mechanical and checked mechanically; the
  propagation is not.
- **`SlotId` and `CanvasId`**: not part of O16. Slots never leave codegen (1.7) and canvas ids are 30 declarations; both
  can follow the same method later.

## 3. Build order

**The check of every step.** The part-3 check (`docs/ARCHITECTURE.md` 3.1) holds. Of its parts:

- A release `tests/tools/irdiff_mode.sh` in each of the three modes (hvcc, libpd, pdlang) against the step's base, with
  `differing=0` (it compares IR, exit code and the whole stderr of every corpus, probe and suite row): a type change
  moves no IR, and a changed `Display` or `Debug` would show in a refusal's text.
- Every error text identical over the suite and outside it: the error-text comparison kept outside this repository,
  which compiles every listed patch (the suite's and the outside lists) in the three modes with the base and the
  branch `pdlang` and compares each exit code and stderr, with `0` differing. Each step changes the type of a value
  that refusal texts print.
- `cargo test` with its count unchanged (step 1 adds the types' own tests), `cargo clippy --all-targets` and
  `cargo fmt --check` clean, the full gate.

**The method.** Steps 2-14 are mechanical and driven by the compiler, with a bridge script kept outside this
repository: hand edits of thousands of sites, one at a time, would not fit one change. One round: `cargo check
--all-targets --message-format=json` in the container (`check` reports the same type errors as `build`, faster), each
error kept once (a file built as a library and as its test target reports it twice), then, for each error with a
primary span in a file of the step's list (every `crates/` and `src/` file: the step 2 trial below edited 11 files a
`git grep` of the field's name does not list),

| Error | Edit at the span |
|---|---|
| E0308 expected `usize`, found `NodeId` | `E` -> `E.untyped()` (`(E).untyped()` when `E` is not a postfix expression) |
| E0308 expected `NodeId`, found `usize` or an integer | `E` -> `NodeId::from_untyped(E)` (an integer literal in test code: `NodeId::new(3)`; a struct literal's shorthand field `node` -> `node: NodeId::from_untyped(node)`) |
| E0308 / E0271 a tuple literal of `(.., NodeId, ..)` where `(.., usize, ..)` is expected, or the reverse | each differing component, as above (a nested tuple too) |
| E0277 / E0308 a `collect()` of `(.., NodeId, ..)` items into a collection of `(.., usize, ..)` | the tuple of the chain's last `.map(\|e\| ..)` closure, as above |
| E0369 / E0277 a binary operator or an index on a `NodeId` | the `NodeId` operand -> `E.untyped()` |
| E0599 a `usize` method on a `NodeId` (`saturating_sub`, ...) | `.untyped()` before the method's `.` |
| E0599 `untyped` on a `usize` (a bridge a typed declaration made identity) | the `.untyped()` dropped |
| E0605 a cast of a `NodeId` (`as u32`) | `E.untyped() as u32`; `E as usize` -> `E.untyped()` |
| E0433 / E0412 `NodeId` not in scope (a `from_untyped` the script wrote) | `use pdlang_front::ids::NodeId;` (`crate::ids` in the front end) at the top of the innermost inline `mod` holding the use, or of the file |
| an expression `NodeId::from_untyped(E.untyped())` | `E` |
| an expression `NodeId::from_untyped(E).untyped()` | `E` |

(the same for the other three types), edits applied from the end of each file back (an edit overlapping one already
taken waits for the next round), the last two rows over each file a round edited (`--reverse` runs them over every
listed file first), then `cargo fmt`. The script runs rounds until the build is clean, a round applies nothing or the
tree comes back to an earlier state, and prints the count of edits per round, per file and per crate. It does not take
an integer in a pattern (`(_, 0) =>`: no call can stand there; rustc marks such an error with a "this expression has
type" note) nor a value whose type comes from an inferred binding (`let at = (n, e.src_outlet)` used later as a
`(usize, usize)`, an `if` whose first branch fixes a tuple's type, a `let v: Vec<_> = ...collect()` returned as a
`Vec<(usize, ..)>`): those are edited by hand at the binding and listed in the step's report, and the rounds rerun. A
crate's errors show only once the crates below it build, so the rounds go up the crates in order (front, control,
codegen, driver, root) by themselves.

**The diff check of a mechanical step.** Erase the bridge (every `.untyped()`, every `NodeId::from_untyped(E)` -> `E`,
a shorthand field's `node: NodeId::from_untyped(node)` -> `node`) from the branch, outside the types' own files
(`ids.rs`, its tests, `control/queue.rs`), and `cargo fmt` both trees: the diff against the base must be the step's
declared type changes only (the declarations it lists, the methods of 2.3 at their sites, the `use` lines the bridges
needed). This is how such a step is reviewed: the script's output is not read site by site. An `E as usize` the
script turned into `E.untyped()` comes back as `E` and shows in the diff (the cast is gone).

**What a step cannot run beside.** A type change breaks code it did not edit: a concurrent change that adds
`foo(n.index)` for a `foo(node: usize)` builds on its base and fails after the merge. So each step owns its files and
runs in a period with no other change to the files it lists; step 5 owns every file of `crates/` and runs alone. A
bridge-script step is regenerated on a newer base rather than rebased: rerun the script there.

### Steps

- **Step 1, the types.** `crates/pdlang-front/src/ids.rs` (new: `NodeId`, `InletIdx`, `OutletIdx`, the methods of 2.3, the
   `untyped` bridge pairs; a `#[cfg(test)]` module in `ids/` testing `Display` and `Debug` equal to `usize`'s, `Ord`
   equal to the number's, `in_canvas` / `canvas` / `ordinal` round trips, `new` panicking past `u32::MAX`),
   `crates/pdlang-front/src/lib.rs`, `crates/pdlang-front/src/pdparse.rs` (the re-exports), `crates/pdlang-codegen/src/
   lower/memo.rs` (the shared `NodeId`, its own definition deleted), `tests/tools/check_layers.py` (the front list).
   `CellId` comes with step 4. Size: small (about 200 lines, most of them tests). The irdiffs must show
   `differing=0` with no IR moved: the memo's key keeps its layout. Beside: anything not editing `memo.rs` or the top
   of `pdparse.rs`.
   **Built**: `ids.rs` defines the three types by one macro (`u32` inside, `#[repr(transparent)]`, the derives of
   2.2, `Debug` and `Display` passing the formatter to the `u32`'s, so widths and `{:#x?}` print as a `usize` does),
   `new` / `index`, `from_untyped` / `untyped`, `NodeId::in_canvas` / `canvas` / `ordinal` / `succ`, and
   `Patch::next_id` as an inherent `impl Patch` in `ids.rs`; `pdparse` re-exports the three types, no caller is
   converted (`next_id` has none yet). Its 9 tests (`ids/ids_tests.rs`): printing equal to `usize`'s (bare, with
   width, fill and `#x?`, in a `Vec`, an `Option` and a tuple), `Ord` and a `BTreeMap`'s order equal to the number's,
   the round trips (and a 4-byte `NodeId`), the canvas round trip over every ordinal below `SUB_BASE` and canvases up
   to `MAX_CANVASES`, `next_id` on an empty patch and past a sub-patch's index, and `new` / `in_canvas` panicking
   past `u32::MAX`. The memo's own `NodeId` is deleted; its keys' `Debug` (which a non-node key's `Display` prints)
   now prints a node as its bare number. Measured: the release irdiffs against the base in hvcc, libpd and pdlang
   mode `differing=0` (4,813, 6,321 and 6,281 comparisons; the suite's 3,316, 4,824 and 4,784 among them), the
   error-text comparison 0 differing, 0 timeout and 0 panicking over the suite's patches (27,846 compiles under the
   default receive rule, 27,846 with `--host-receive-all`) and the outside list (1,434), `cargo test` the base count plus the 9 tests (4,554 passed), clippy and
   `cargo fmt --check` clean.
- **Step 2, `OutletIdx`**, the smallest kind, which proves the bridge script: `Edge::src_outlet`, `diag::Edge::outlet` and
   `Patch::outlet_ranks`' values flip, and the 49 outlet declarations of 1.1 (21 parameters, 10 closures, 8 fields, 3
   variant fields, 4 lets, 3 returns) are typed in the same step, so it leaves no outlet bridge. Sites: 211 non-test and
   36 test reads of `src_outlet` in 33 and 21 files, plus the declarations' 27 files (the script's file list is every
   `crates/` and `src/` file: of the 70 files `git grep -lE '\.src_outlet\b|outlet\w*: usize'` lists, 20 needed no
   edit for the flip, and it missed 11 that did, the passes' `Edge { .., src_outlet: 0, .. }` literals and the readers
   of `diag::Edge::outlet`). Bulk edit: a transform of the declarations (`outlet: usize` -> `outlet: OutletIdx` and
   the like, by the census's site list) with the three fields, then the bridge script's rounds, then further typing
   passes over the declarations the bridges left reach, each followed by the script's reverse rounds, and last the
   bridges left at permanent sites renamed to `new` / `index`. Beside: no change to `Edge`'s users in the period.
   **Built**: `Edge::src_outlet`, `diag::Edge::outlet` and `Patch::outlet_ranks`' values are `OutletIdx`, and so is
   every outlet declaration: the census's (the parameters of the simulators' `emit` paths, the connect records of
   the canvas tree, `bang_only_source`, `var_input_refusal`, `SeqCfg::outlets`, `TObj::Outlet`, `MethodSends::outlets`,
   `QExtArm::outlet`, the memo's `SigexprOut` / `AdcOut` keys, the tests' patch builders) and those the census reads
   as `other` or `unclassified` because the outlet is a tuple's part or a short name: the control fan-out map
   `HashMap<(usize, OutletIdx), Vec<(usize, usize)>>` (25 declarations in control's schedule, simulators and
   libraries), `WiresIn`, `ResolvedEdges`' key, the predicates on what an outlet sends (`pd_ctl_outlet`,
   `tabplay_done_outlet`, `sends_non_float`, `float_only`, `bang_safe`, `ctl_outlet`, ...), `receive_sources` and
   the outlet of `Signal::CFilt` and `Signal::Fexpr`. No `OutletIdx::from_untyped` and no `.untyped()` is left
   outside `ids.rs` and its tests. The conversions left are permanent: `OutletIdx::new` where an outlet is made (the
   parser's and the tree's connect records, a pass wiring an edge, a position among a box's outlets, a template's
   number, the external host's outlet), 701 of them around an integer literal (`src_outlet: OutletIdx::new(0)`; 527
   in non-test code); `.index()` where one is read as a number (a slice index, an IR constant, the queue's arm
   compare, a test's summary of edges as numbers, `Signal::UnitOut`'s port, a block unit's output buffer). Kept as
   `usize`, each not an outlet index: an expansion template's `conns` (connect records written as integer tuples,
   made into an edge's `OutletIdx::new` at instantiation), `lower/delay.rs`' group key `(outlet or usize::MAX,
   usize::MAX or node)` (a sort key mixing both, which reads the outlet's `.index()`: neither an `OutletIdx`
   sentinel nor an `Option` keeps its order, and the IR depends on it), `missing_ext_outlet`'s value (a box's outlet
   count), `Patch::hv_outlets` and `splice_child`'s `outlets` (nodes), and the tests' `outlets` counts. The census
   run again lists 14 outlet declarations: 5 carry `OutletIdx` beside a node or template key, the 9 others are those
   counts and nodes; none is a `usize` outlet index. Measured: 91 files (front 8, control 59, codegen 21, driver and
   the root crate 3; 34 of them test files), 1,708 lines added and 1,052 removed. The transform typed 68 census
   sites in 37 files, then 37 in 13 and 6 in 4 (the second and third passes from the bridges left); the script ran
   8 times, 28 rounds, 1,083 edits (front 60, control 840, codegen 170, driver 11, the root crate 2; 49 of them
   reverse pairs), 496 s (a warm container `cargo check` a round), stopped by errors it does not take 5 times; the
   last pass renamed 165 bridges (front 19, control 120, codegen 25, the root crate 1). About 45 edits by hand at
   20 places: the ones the trial below found again (`lower/delay.rs`' group key, `lower/resolve.rs`' memo key and
   its `(_, 0)` pattern, read through `.index()`; two test helpers returning a collected `Vec`), an or-pattern
   binding an inlet and an outlet (`expand.rs`), `then_some(0)` in `SeqCfg::outlets`, the casts of `QExtArm`'s
   outlet and of the external host's (`ext_q.rs`, `queue.rs`, `queue_gen/ext.rs`), the descriptor parse of
   `MethodSends`, the memo's `small(outlet)`, and 39 test assertions comparing with integer literals inside a macro
   (`assert_eq!(ext_calls_of(&q), vec![(1, vec![0, 1])])`: rustc's span is the macro's, which the script does not
   edit; the helpers return the outlets' numbers instead). The script's reverse pair round also edited the types'
   own test file (`ids/ids_tests.rs`), restored by hand. The diff check: 8,987 diff lines in 91 files, 2,760 of
   them changed, nearly all the literals' `OutletIdx::new` and the reformatting it brings; read as tokens
   (formatting, commas and `use` items dropped, `OutletIdx::new(E)` read as `E`, `.index()` dropped, `OutletIdx`
   read as `usize`) 43 spans in 17 files differ: 26 a block `{ }` rustfmt adds or drops around a body the longer
   calls spread over lines or join, the others the hand edits above, a `u32` outlet typed (`QExtArm`, the memo keys,
   the queue arms' test helpers) and a struct literal's shorthand field (`src_outlet: OutletIdx::new(src_outlet)` at
   the parse). The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,813, 6,331
   and 6,291 comparisons; the suite's 3,316, 4,834 and 4,794 among them), the error-text comparison 0 differing,
   0 timeout and 0 panicking over the suite's patches (27,885 compiles under the default receive rule, 27,885 with
   `--host-receive-all`) and the outside list (1,434), `cargo test` the base's count (4,560 passed, 9 ignored),
   `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added. The step took about 37 minutes of
   wall time to its last code edit (the base's tests and build among them), then 16 for the irdiffs and the
   error-text comparison, run in parallel.
   Hypotheses checked. Typing the declarations first does not take fewer script edits than the flip alone (the
   trial's 298): each typed parameter moves the seam to its callers, most of them integer literals, each an edit
   (`--literals new`); what it saves is the bridges between typed code, as the reverse rounds dropped 49 pairs only.
   The trial, on a copy of the tree after step 1 (the two `Edge` fields flipped alone): 298 script edits in 59 files
   and 6 by hand, 165 s, leaving 137 `from_untyped` and 76 `.untyped()` in non-test code.
- **Step 3, `InletIdx`**: `Edge::dst_inlet`, `diag::Edge::inlet`, and the 230 inlet declarations (166 parameters, 132 of them
   in control: the `inlet: usize` of the message dispatch, `send_inner`, `inlet_scalar`, `ctor_scalar`, `proxy`).
   Sites: 490 non-test and 98 test reads in 43 and 33 files, the declarations' 46 files; but step 2 reached 91 files
   for its 33 read and 27 declaration files, so expect most of `crates/`: an integer literal is an edit wherever it
   meets a typed declaration (step 2 wrote 701), and the census misses the inlets that are part of a tuple, the
   fan-out map's values `Vec<(usize, usize)>` (destination, inlet) in the 25 declarations step 2 typed on their key,
   `WiresIn`'s `(sender, outlet, inlet)` and the `(node, inlet)` keys of `lower/plans.rs`' `InletOrder`.
   Method as step 2 (the declarations first, then passes from the bridges left, then the permanent renames), with
   the script's two gaps of step 2 handled first: a literal inside a macro's arguments (an `assert_eq!` against a
   `vec![..]`) is an error rustc spans at the macro, which the script does not take (39 by hand in step 2), and its
   reverse pair round must not edit `ids.rs` or its tests. If the control dispatch's parameters do not fit one
   change, the step is two: the flip with bridges, then the parameters.
   Beside: nothing in control's dispatch (`control/sim.rs`, `qsim.rs`, `prims.rs`, `msg.rs`), `control/ext.rs` or
   `lower/sigexpr*`.
   **Built**, as two changes, the flip and then the declarations. The flip: `Edge::dst_inlet` and `diag::Edge::inlet`
   are `InletIdx`, the script's 11 rounds took 678 edits (front 52, control 406, codegen 213, driver 5, the root
   crate 2; 47, 5, 359, 47, 189, 22, 2, 3, 3 and 1 a round, 305 s) after 4 edits by hand (test helpers collecting
   the inlet into a `Vec<usize>` or a tuple of numbers, read at `.index()`), 83 files, leaving 148
   `InletIdx::from_untyped` and 92 `.untyped()`. The declarations: a transform typed the census's 201 `inlet`,
   `dst_inlet` and `list_inlet` sites of type `usize` or `Option<usize>` (52 files), then the script's runs with
   `--reverse`, one per crate as each built, and two typing passes by hand over the declarations the bridges left
   reach: the control fan-out map's destinations (`HashMap<(usize, OutletIdx), Vec<(usize, InletIdx)>>`, 25
   declarations in 8 files) and the destination lists its readers take (`emit_to`, the lifted-list refusals),
   `WiresIn`, `InletOrder`'s key, the static schedule's `list_fed` set, the queue memo's key, the name inlets
   (`pd_array_name_inlet`, `pd_array_rt_name_inlet`, `text_rt_name_inlet`), the parser's `expand_dst` and its
   lists, `filter_inlet_type`, `pd_sig_inlet_wrong_post`, `ignored_sends`, `pd_pack_cold`, the reblocked
   canvas's load sinks, and the memo keys' `u32` inlets (`FaninAdd`, `PdCoef`, `PdSlop`). The script ran 9 times
   on them, 1,062 edits (front 39, control 731, codegen 276, driver 12, the root crate 4; 106 of them reverse
   pairs), 307 s, stopped 5 times by errors it does not take, each edited by hand: a key or list type an inferred
   binding fixes (the parser's repeat-connect map, the queue memo's `MemoKey`), a call whose integer arguments
   rustc reports as one error (`resolve_fanin`, `fold_fanin`), a range's `contains`, a test template's
   number, the memo test's function pointer, and one edit the script wrote wrong (`.untyped()` on a whole fan-out
   map whose `if` arms differed by the value type) restored. Last `permanent` renamed the 338 bridges left (207
   `from_untyped`, 131 `.untyped()`) to `new` / `index`: each is an inlet made from a number (a position among a
   box's inlets, an offset past a count, an inlet constant, as `InletIdx::new` is no `const fn`; the leftovers
   below type the constants through `from_u32`) or read as one (an integer pattern of the dispatch, a slice index, a
   queue cell offset, a test's summary). No `InletIdx::from_untyped` and no inlet `.untyped()` is left outside
   `ids.rs`. Kept as `usize`: the counts (`plain_signal_inlets`, `main_list_inlets`, an `expr` box's `inlets`, the
   tests' counts), an expansion template's port numbers (`TObj::Inlet`, `inlet_obj`, the tests' templates), the
   1-based `$f` numbers of `pd_fexpr_control_inlets`; the inlets an `expr~` reads (`pd_ctl_inlets`) were the one
   seam the census still listed (typed with the leftovers below). The census run again listed 20 inlet declarations
   (16 non-test), none of them a `usize` inlet index but `pd_ctl_inlets`; the base's 37 short-named parameters (`k`, `di`, `i`, `nin`) the census
   read as inlets by their use with `e.dst_inlet` are positions computed as numbers, left `usize` and made an
   `InletIdx` at the edge they meet (after the flip the census no longer reads them as inlets). Measured: 113 files
   (front 6, control 72, codegen 32, driver 2, the root crate 1; 52 of them test files), 2,458 lines added and
   1,739 removed. The diff check: 14,180 diff lines in 113 files; read as tokens 111 spans in 24 files differ, 103
   of them a block `{ }` or parentheses rustfmt adds or drops around a body the longer calls spread over lines or
   join, the others the memo's `u32` inlets typed, the memo test's closure and struct literals' shorthand fields
   (`inlet: InletIdx::new(inlet)`). The release irdiffs against the base in hvcc, libpd and pdlang mode
   `differing=0` (4,813, 6,333 and 6,293 comparisons; the suite's 3,316, 4,836 and 4,796 among them), the
   error-text comparison 0 differing, 0 timeout and 0 panicking over the suite's patches (27,912 compiles under the
   default receive rule, 27,912 with `--host-receive-all`) and the outside list (1,434), `cargo test` the base's count (4,566
   passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added. The step took
   about 33 minutes of wall time to its last code edit (the base's tests and build among them), then 21 for
   the irdiffs and the error-text comparison, run in parallel. Of the two orders the flip came first, as the
   commits split it; the other order was not measured here (step 2 measured that typing first saves no edits).
   **The leftovers, built**: each inlet position the step left `usize` was read by hand and typed where typing
   removes conversions or moves one to where the number is made, else kept with its reason. Typed: the inlet
   constants `IDENT_REST_INLET`, `SIG_LET_INNER_INLET` and the hvcc `tabwrite~`'s `HV_TABW_IN_STOP` / `_SIZE` /
   `_SR` (through `from_u32`, 2.3; they are the inlets of synthetic edges, the template's own numbers are the
   `HV_TABW_TMPL_*`), `pd_ctl_inlets`' list, the `dac~` channel map and its adds (`dac_channel_map`, `dac_adds`,
   `pd_dac_order`, `hv_dac_order`), `WrongOut::To`, the pd-mode scalar filters' `todo` and `dropped` lists,
   `savestate`'s replay targets, the timed walk's `(inlet, edge, source)` sort key (`Ord` is the number's), a
   descriptor's proxy `sends` by inlet, `list_arm_shapes`' `connected` test, the parser's `has_sig`, `ctl_edges`
   and `fed` and the `text` clients' `fed` tests. Kept as `usize`, each because typing adds a conversion at
   every call or the number is computed with: the closures and edge builders called with literal inlet numbers
   (`into` of `tabsig.rs`, `unit/region.rs` and `sigexpr/inlets.rs`, `plain_float_inlet`, `bp~`'s `ctl_in`,
   the `edge` / `push_edge` / `wire` builders of `desugar.rs`, `elseinit.rs`, `iemmeth.rs`, `savestate.rs` and
   `hostgui.rs`, and the tests' helpers); `sigexpr/inlets.rs`' `k`, a `$N` variable's number compared with the
   expression's numbers and written back as `$v{k + 1}`; `sigmeth_carriers`' `nin`, a count the carriers'
   inlets are an offset past; `DAC_SUM_INLET`, a memo-key base summed with the channel; `SLOP_INLETS`, a count
   (`0..SLOP_INLETS`, a capacity); the ELSE receiver's `ER_*_INLET` family, whose candidate inlets are
   `ER_CAND_INLET0 + j`, read back as `j - ER_CAND_INLET0` in one integer match; the `pack` slot `k` of
   `symvals.rs` and `soundfiler.rs`, a `Vec` index of the slots; a descriptor's parsed inlet number in
   `ext.rs`, first a `Vec` index of the class's lets. Measured: 21 files, 134 lines added and 124 removed,
   `InletIdx::new(` calls 1,176 to 1,155, one test added (`from_u32` is `new`); the census lists 19 inlet
   declarations (15 non-test), none a `usize` inlet index. The release irdiffs against the base in the three
   modes `differing=0` (4,813, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout
   and 0 panicking (27,912, 27,912 and 1,434 compiles).
- **Step 4, `CellId`**: the type in `control/queue.rs`; `QE::Load`, `QStmt::Store`, every `cell` field of `QStmt` (`SetInc`,
   `LineSet`, `SetBits`, ...) and the unnamed cell positions of `QE` (`CellAt`, `CellRange`, `Cell4`, ..., each
   variant read to tell its cell from its table and length numbers); `QueuePlan`'s cell lists (`Vec<(usize, u32)>`
   -> `Vec<(usize, CellId)>`; the node half stays until step 5), the node-to-cell maps (`HashMap<usize, u32>`), the
   181 cell declarations (171 in control) and codegen's readers (`lower/queue_gen.rs`, `lower/queue_init.rs`,
   `lower/rt.rs`). Sites: 449 non-test and 143 test `QE::Load` / `QStmt::Store` uses in 36 files, the cell
   declarations' 22 files. Hand reading for the `QE` / `QStmt` variants, then the bridge script; the cell offsets take
   `CellId::offset`. The declarations' transform reads the census's site list taken before the change: once a
   value is compared through a conversion, the census no longer reads a short-named parameter (`k`, `c`) as an
   index by its use (step 3's 37 such inlet sites), and a cell constant needs a `const fn` constructor:
   `CellId::new(u32)` has no panic, so it can be one (2.3's `from_u32` for the other three).
   Beside: no queue work (`control/queue.rs`, `build_queue.rs`, `qsim.rs`, `lower/queue_gen.rs`,
   `lower/queue_init.rs`), no block-processing change of `queue_init.rs`.
   **Built**, as two changes, the flip and then the declarations. The flip: `CellId` in `control/queue/cell.rs`
   (2.1-2.3: `new` a `const fn`, `get`, `index`, `offset`, the bridge pair, `Debug` / `Display` the bare number,
   `Default` cell 0, three tests: printing with the number's flags, `Ord`, `Hash` and a set's order, the size and
   `offset`), re-exported by `queue.rs` and `control`, and the 31 cell positions of `QE` / `QStmt` typed, each variant
   read for its cell against its table, length, local, delay and proc numbers. The script's 6 rounds took 896 edits
   (control 823, codegen 73), 39 files, after 4 edits by hand (two `filter_map(.. Some(*c))` collected into a set of
   numbers, an integer pattern `QStmt::Store(1, v)` made a guard, a compare of a `&u32` with a `&CellId`), leaving
   705 lines with a bridge. The declarations: a transform typed the census's 132 non-test cell declarations whose type
   holds one `u32` (18 files), and the cell allocations, `let c = cells.len() as u32` made `CellId::new(..)` where a
   cell is made (59 sites); then five more typing passes over the declarations the script's errors named (81 sites:
   the cell sets and maps of the bound and range rules, `wild`, `ext`, `w`, `bad`, `sr_*`, `RelCtx`'s, the sig~,
   osc~ and tabplay-done lists, `vline_cells`, `line_blocks`, the simulator's per-node cell maps and its `(first cell,
   length)` pairs, the short-named cell parameters, `MsgCells::vals`) and by hand `PolyCells`, `BagCells`, `TxCells`
   (but its width `w`), `SeqCtx::sc`, `GFacts`' `assoc` and its `keep`, made generic over the key, and the `expr`
   box's value cells, each followed by the script's reverse rounds (15 runs, 38 rounds, 1,615 edits: control 1,528,
   codegen 82, the root crate 5; 490 of them reverse pairs; 462 s). rustc's multi-argument "arguments to this method
   are incorrect" errors, which the script does not take, came from those untyped sources, and went once each was
   typed. A cell computed from another takes `CellId::offset` (141 sites written from `from_untyped(c.untyped() + k)`,
   174 `offset` calls in all), a cell read as a `Vec` index `index()` (120 `as usize` casts), and last `permanent`
   renamed 197 bridges at permanent conversions (a cell made from a computed number, a cell read as a number for an
   IR address or a table's range). The 114 bridge lines left are the real seams, cells meeting a declaration still
   untyped, each kept with its reason: the interval and timing rules' maps keyed by cells and locals alike (`loc`,
   `st`, `global`, `stores`, `HashMap<u32, Iv>`; `range.rs`, `rule_t.rs`, `t4.rs`, `bounds.rs`, `pipebound.rs`,
   `qrange.rs`'s `Fx::Writes`), the exclusive gate pairs (`pairs`, `gates`), `QueuePlan::mtabs` (read by codegen's
   table lowering as numbers), a message box's shape cell, `LSlot::Cell`, the pd timer units, the host GUI's cells,
   the symbol-value folds' and `vu`'s cell pairs and the ELSE receiver's cells. Kept as `u32` or `usize`, each not a
   cell index: the table lengths of `QE::CellAt` / `CellRange` / `Cell4` / `CellQuant`, the cell counts (`cells`,
   `rand_cells` of `QSim`'s snapshot, `queue_init.rs`' layout), `TxCells::w` (a width), `vline_cells`' capacity.
   The census run again lists 110 cell declarations (96 non-test) against the flip's 185 (171): the typed ones no
   longer read as bare cells, and the non-test rows left are those seams and counts. Measured: the flip 39 files,
   1,534 lines added and 881 removed; the declarations 59 files, 1,304 added and 1,650 removed; together 63 files
   (control 47, codegen and the root crate 16). The diff check: 7,102 diff lines in 62 files; read as tokens
   (`CellId::new(E)` as `E`, `.index()` / `.get()` dropped, `E.offset(K)` as `E + K`, `CellId` as `u32`) 188 spans
   in 28 files differ, 111 of them a dereference the typed code drops (`*c as usize` now `c.index()`), the others
   the hand edits above, a `&` the erased bridges of a reference binding leave at the seams, struct literals'
   shorthand fields, the test literals' suffixes and the new file and its re-exports. The release irdiffs against
   the base in hvcc, libpd and pdlang mode `differing=0` (4,813, 6,333 and 6,293 comparisons; the suite's 3,316,
   4,836 and 4,796 among them), the error-text comparison 0 differing, 0 timeout and 0 panicking over the suite's
   patches (27,912 compiles under the default receive rule, 27,912 with `--host-receive-all`) and the outside list
   (1,434), `cargo test` the base's count plus the type's 3 tests (4,575 passed, 9 ignored), `cargo clippy
   --all-targets` and `cargo fmt --check` clean, no allow added. The step took about 46 minutes of wall time to its
   last code edit (the base's tests and build among them), then 22 for the irdiffs and the error-text comparison, run
   in parallel. Hypotheses checked: the rounds on this tree met the dry run's 4 hand edits and no other (the inlet
   step changed no cell site); typing the declaration a value is inserted into, or the place a cell is made, took
   the generic-value mismatches the script leaves (a map's `insert`, a set built from numbers) without a bridge at
   each call.
- **Step 5, the `NodeId` flip.** `Node::index`, `Edge::src_node` / `dst_node`, `Patch::node(NodeId)`, the node-keyed
   fields of `Patch` (1.5: `nonfinite_args`' first field, `nesting`, `outlet_ranks`, `hv_outlets`,
   `tabosc_scalar_sigs`, `switched`' values, `pd_send_parts`), the diagnostics' node fields (`Diag::node`,
   `Warning::node`, `diag::Edge::src` / `dst`, `Links::inside`, `Rare::send_parts`, `Rare::names`) and their builders
   (`at_node`, `inside_of`, `naming`, `send_part_of`, `send_part_box`), and the parser and flattening that make the
   indices (`pdparse.rs`, `pdtree.rs`: `NodeId::new` at a box's ordinal, `NodeId::in_canvas` in place of their
   `SUB_BASE` arithmetic). Every other node declaration stays `usize` and is bridged: of 1.4's 3,414 non-test reads,
   the 1,004 of its first three rows need no edit, so about 2,000-2,400 non-test bridges (the reads that reach a
   `usize` declaration, less those that reach one through an inferred binding) and about 500 in tests, plus the
   integer literals of the 112 `Node` and 122 `Edge` literals and of the tests' `Some(3)` node comparisons. Bulk edit:
   the bridge script, many rounds, each crate in turn; by hand only what it cannot take (the fresh-index sites of 1.6
   build with bridges and are left for their family's step). Size: large but one change, reviewed by the diff check.
   Beside: nothing; it owns every file of `crates/` and `src/` for its period.
   **Built**, as one change. Typed by hand: `Node::index`, `Edge::src_node` / `dst_node`, `Patch::node`'s argument,
   `nonfinite_args`' first field, `nesting`'s, `outlet_ranks`' and `pd_send_parts`' keys (and `pd_send_parts`'
   values), `hv_outlets`' keys and values, `tabosc_scalar_sigs`, `switched`' values (its keys are canvas ids, step 6),
   and in `diag.rs` `Diag::node`, `Warning::node`, `Warning::inside` (beside `Links::inside`, the same pair),
   `diag::Edge::src` / `dst`, `Rare::send_parts`, `Rare::names` with their builders and getters; `delay.rs`' `chain` /
   `rank_box_groups` take `outlet_ranks` itself, so their `ranks` parameter is typed too. The flattening of
   `pdparse.rs` and `pdtree.rs` makes a box's index with `NodeId::in_canvas(canvas, ordinal)`, its sub-canvas filter
   reads `canvas()` and its frame lookup `ordinal()`; the canvas-id arithmetic (`cbase / SUB_BASE`, `*r_node - base`)
   stays `usize` for step 6. Then the script, crate by crate: 9 runs, 26 rounds, 3,724 edits (front 249, control
   2,092, codegen 1,288, driver 89, the root crate 6), the last two runs reverse rounds with no pair left; 141 of
   rustc's errors it does not take were edited by hand (front 10, control 57, codegen 60, driver 14): a binding the
   script's bridge left inferred as `NodeId` annotated `usize` (`HashMap<usize, u32>`, `Vec<(usize, CellId)>`, the
   boxes lists), `.untyped()` inside a `collect` / `extend` closure, the multi-argument "arguments to this method are
   incorrect" calls, a parsed node number `at.parse().ok().map(NodeId::from_untyped)` (no `FromStr`), and the tests'
   `BTreeMap<NodeId, NodeId>` and `Option` comparisons. Last `permanent` renamed 13 bridges at the parser's node and
   `#X connect` records to `NodeId::new` (`pdparse.rs` 6, `pdtree.rs` 7). Four sites built a `NodeId` from a number
   that is no node and fits no `u32`, a lookup of it a miss in the untyped code and a panic through `from_untyped`:
   `bgm_roots`' absent `dac~` (`usize::MAX`, now an `Option`), the simulator's overflow cell key `STK_OVF_NODE`
   (now `u32::MAX`, still past every node), `pd_bind_serial`'s load / run serials (looked up only when they fit) and
   the lookup test's largest index (`u32::MAX`). The bridge lines left (`git grep -c 'NodeId::from_untyped(\|\.untyped()'`):
   front 127, control 1,673, codegen 1,182, driver 29, the root crate 2, against 4, 81, 1, 0 and 0 at the base (those
   the cell seams of step 4); 2,732 of them in non-test files, 281 in tests. The census run again lists the non-test
   node declarations as front 32, control 557, codegen 272, driver 11 (base 47, 537, 272, 11): the typed fields
   left the front end's rows, and the hand annotations above are new `usize` lets in control's. Seams for steps 6-14,
   by family: the front end's canvas ids and `places.rs` / `pdtree.rs` lookups and the driver's diagnostics
   (`driver/diag.rs`' `untyped` reads of `node`, `inside` and `send_parts`) for 6; `plan.rs`, `build_queue.rs`,
   `params.rs` and `host.rs` (cell-to-node maps, `nesting` ranges, the parsed node numbers) for 7; `desugar.rs`' fresh
   indices (`next`, the `wire` calls, `pd_value_cell_node`) for 8; `desugar/` (`canvasmeth.rs`, `iemmeth.rs`) for 9;
   `sim.rs` / `qsim.rs` (`cell_of` keyed by `usize`, `STK_OVF_NODE`) and `prims.rs` for 10; the libraries' (`hostgui.rs`,
   `soundfiler.rs`, `elsereceiver.rs`, `elseinit.rs`) for 11; `resolve.rs`' walks for 12; `eval/tabsig.rs`' `mine` /
   `skip` lists, `switch.rs` for 13; `unit/region.rs`' `fed_pairs`, `delay.rs`, `loadfix.rs`, `inlets.rs` for 14.
   The diff check: 7,445 diff lines in 166 files once the bridges are erased, of them 159 lines an import of the type,
   539 an index literal made `NodeId::new(..)` (mostly tests), about 100 a typed annotation, 9 a parsed number's
   `from_untyped`, and the rest rustfmt's reflow of the lines those lengthened, the hand edits above and the
   `in_canvas` / `canvas()` / `ordinal()` and `next_id` edits of the flattening. `Patch::node`'s binary search is
   unchanged and no index moved, so the release irdiffs against the base in hvcc, libpd and pdlang mode are
   `differing=0` (4,813, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0
   panicking over the suite's patches (27,912 compiles under the default receive rule, 27,912 with
   `--host-receive-all`) and the outside list (1,434), `cargo test` the base's count (4,581 passed, 9 ignored),
   `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added.
- **Steps 6-14, propagation, one family per step**: in the family's files every node declaration of 1.1 becomes
   `NodeId` (parameters, fields, lets, returns, collection elements and keys), its `SUB_BASE` arithmetic and fresh
   indices take the methods of 2.3, and every bridge in its files goes; a signature the family changes reaches its
   callers in other families, where the script's reverse round drops a bridge or adds one. The step's files are the
   family's plus the outside files the script edits; the last column below bounds them by name (a name such as
   `node`, `send` or `walk` that other files also use counts them, so it is an upper bound). Method: a transform of
   the family's declarations from the census's site list (its node, inlet, outlet and cell rows, the `unclassified`
   rows read by hand), then the bridge script's rounds. Its own check besides the part-3 check: the census run again
   finds no `usize` node declaration in the family, and `git grep -c untyped` over its files is 0.

   | Step | Family (non-test files) | non-test uses of 1.4 | index declarations | test uses / declarations | outside files naming its functions (bound) |
   |---|---|---|---|---|---|
   | 6 | the front end (`crates/pdlang-front/`, 21) and the driver and pipeline (`crates/pdlang-driver/`, `compile.rs`, `lower/build.rs`, `plans.rs`, `sendrecv.rs`, `hv_order.rs`, `memo.rs`, `abi.rs`, `queue_init.rs`, `queue_gen*`, `kernels.rs`, `signal.rs`, `rt.rs`, `midend.rs`; 30) | 201 + 285 | 75 + 137 | 150 + 6 / 12 + 7 | 85, 81 |
   | 7 | control's schedule (`control.rs`, `plan.rs`, `build_queue.rs`, `params.rs`, `timed.rs`, `queue_libs.rs`, `msg.rs`, `classes.rs`, `hvinit.rs`, `bounds.rs`, `queue.rs`, ... ; 25) | 718 | 221 | 19 / 4 | 75 |
   | 8 | `control/desugar.rs` (1) | 725 | 80 | 494 / 38 | 8 |
   | 9 | `control/desugar/` (10) | 362 | 57 | 27 / 2 | 82 |
   | 10 | control's simulators (`sim.rs`, `qsim.rs`, `prims.rs`, `symvals.rs`, `text.rs`; 5) | 358 | 426 | 0 / 0 | 116 |
   | 11 | control's libraries (`ext*.rs`, `hostgui.rs`, `host.rs`, `soundfiler.rs`, `elsereceiver.rs`, `elseformat.rs`, `vline.rs`, `ctlexpr.rs`, ...; 19) | 306 | 118 | 372 / 69 | 93 |
   | 12 | `lower/resolve.rs` (1) | 647 | 43 | 4 / 0 | 10 |
   | 13 | `lower/eval*`, `lower/sigexpr*`, `lower/filters.rs`, `lower/switch*` (7) | 658 | 63 | 42 / 6 | 14 |
   | 14 | `lower/unit*` (11) and `lower/delay*` with the rest of `lower/` (3) | 475 + 242 | 71 + 35 | 197 / 32 | 54, 70 |

   The order is the indices' flow: the front end makes them, control's schedule and passes add nodes and build the
   plan, the simulators and libraries read it, codegen lowers it. Step 6 joins the front end with the driver and the
   pipeline, both small, so the `Diag` builders' callers and the error placement are typed together; step 10's
   declarations (426, 225 in `qsim.rs`) are the most of any family, but its 5 files are the queue and static
   simulators' own. A step past one change splits by file. Beside: no change to its family's files, and none to the
   functions its family exports.

   **Step 8 built**, `control/desugar.rs`, as one change. A transform from a hand-read site list typed 101
   declarations `NodeId` (the census's 69 node rows and its unclassified rows read by hand, with `grep usize` over
   the file): the node parameters of the exported predicates (`sigmeth_role`, `src_sends`, `names_meth`,
   `receive_only_meth`, `msg_sends_multi_list`, `numeric_list_msg`, `pd_value_cell_node`'s argument and result,
   `is_gui_cell`, `gui_cell_class`) and of the private ones, the `ctl_src` / `sig_src` node predicates (closures and
   `&dyn Fn(NodeId) -> bool`), `WrongOut`'s nodes, the GUI candidates' `idx`, the work lists, dead and lost lists,
   the value names' first boxes, the remote sends' heads and parts and `observable_values`' sets. By hand: the fresh
   indices, through `Patch::next_id` (3 sites), `succ` (19) and two private helpers, `fresh_ids` (the five
   `(first..).zip(..)` loops, as `successors` over `succ`) and `past_last` (one past the largest index, node 0 for a
   patch with no node: 14 sites of that form, whose empty start is not `next_id`'s); the `SUB_BASE` arithmetic as
   `canvas()` and `in_canvas` (10 sites, none left); the expansion's template-to-node map, `self_inlet_targets`'
   map and result, and their twins in `queue_libs.rs`, its other caller. Then the script, `--reverse`: two runs
   (the second clean at once), 3 rounds, 831 edits (`desugar.rs` 764, `desugar/sigscalar_tests.rs` 27,
   `queue_libs.rs` 9, `plan.rs` 6, `atomtyp_tests.rs` 5, `qsim.rs` 5, `params.rs` 4, `ctlexpr.rs` 3,
   `desugar/sigset.rs` 2, `desugar/sigedge_tests.rs` 2, `symvals.rs` 2, `desugar/filtstatic_tests.rs` 1, `sim.rs`
   1; 402 of them reverse pairs), all in the control crate; 5 errors it does not take were edited by hand (three
   `extend` closures, a `filter_map` tuple, a two-argument call), and `permanent` renamed 4 bridges (the nesting
   serials `after + i.index()`, the parsed cell tag's `NodeId::new`). The bridge lines in `desugar.rs` went from
   424 to 16, each a seam with another family's untyped declaration: `pd_bind_serial`, `expand_values`' skip set
   and `SynOrigin` (`plan.rs`, `msg.rs`: step 7), the host GUI lists and `clickable_msg_box` (`hostgui.rs`,
   `host.rs`: step 11); `observable_values` keeps its `usize` sets for `plan.rs`, converted at its return. The
   callers moved their bridges (`git grep -c` base / after): `plan.rs` 76 / 73, `params.rs` 15 / 13,
   `queue_libs.rs` 16 / 13, `qsim.rs` 66 / 70, `sim.rs` 192 / 193, `symvals.rs` 35 / 37, `ctlexpr.rs` 10 / 10,
   `desugar/sigset.rs` 10 / 12 (step 9's seams), the tests 46 / 33. The census run again lists 7 node rows in
   `desugar.rs` (base 69): those seams' sets (`listed` twice, `listed_tgls`, `skip`, `origin`) and two work lists
   whose node half is typed and whose `usize` is an inlet number. The test side was small (35 edits, no
   assertion's expected value changed): the modules desugar.rs declares call few of its node-taking functions.
   Measured: 13 files, 668 lines added and 860 removed. The diff check, with the bridges erased on both sides (the
   base holds step 5's): 1,375 diff lines in 4 files, the declared types, the 2.3 method sites and their two
   helpers, the nesting serials' `index()`, the returned sets' conversion and rustfmt's reflow. The release irdiffs
   against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,333 and 6,293 comparisons; the suite's
   3,320, 4,836 and 4,796 among them), the error-text comparison 0 differing, 0 timeout and 0 panicking over the
   suite's patches (27,924 compiles under the default receive rule, 27,924 with `--host-receive-all`) and the
   outside list (1,434), `cargo test` the base's count (4,581 passed, 9 ignored), `cargo clippy --all-targets` and
   `cargo fmt --check` clean, no allow added. About 21 minutes of wall time to the last code edit, then about 33 for the
   irdiffs and the error-text comparison, run in parallel.

   **Step 12 built** (`lower/resolve.rs`): its node declarations are `NodeId`: the destination node of
   `resolve_signal`, `resolve_signal_raw`, `resolve_fanin`, `fold_fanin`, `resolve_edge` and `resolve_edge_class`,
   the nodes of `hv_zero_inlet`, `hv_dead_send`, `lop_has_signal_cutoff` and `sigmeth_carriers` (its carriers too,
   `Vec<Option<NodeId>>`), `switched_catch_sum`'s `catch~`, the closures that take an edge's source node and
   `pd_lop_inlets`' list (20 declarations; 18 rewritten from a site list, the two `sig~` counters of
   `pd_log_tilde_inlets` and `pd_slop_inlets` by hand as `Patch::next_id` and `succ`, the same numbers: they are read
   only inside a loop over a `log~` / `slop~` box). Its 4 `SUB_BASE` lines read `NodeId::canvas`. Three rounds of
   the script (160 edits, then a reverse round with no pair left) and three hand edits it does not take (a
   `collect` into `Vec<Option<NodeId>>`, the two-argument `tab_ring`, a carrier pushed into `sigexpr.rs`'
   `Vec<(usize, FexprMeth)>`) moved the callers' bridges: `build.rs` (77 bridge lines to 85), `switch.rs` (94 to
   91), `sigexpr.rs` (25 to 22), `filters.rs` (4 to 2) and three tests (`resolve/sharing_tests.rs`,
   `signal/hv_bitsafe_tests.rs`, `signal/signal_tests.rs`, which now pass `NodeId::new`); every edit stayed in
   `lower/`. Left `usize`, with its reason: the three order lists `oscs_order`, `lops_order` and `noises_order`
   (declared by `build.rs`' `let`s and threaded by `&mut` through `build.rs`, `filters.rs`, `sigexpr.rs`,
   `switch.rs` and `eval/tabsig.rs`, read by `rt.rs`: a `&mut Vec<(usize, ..)>` takes no bridge, so they are typed
   at once with family 6), the senders of `SendRecvPlan::reads` and the control crate's `tabsel_names`. resolve.rs
   keeps 233 bridge lines (287 at the base), each at a declaration of another family: the memo keys 131, the order
   lists 38, `SendRecvPlan` / `InletPlan` 21, `Signal::CFilt` / `UnitOut` 7, `kernels.rs` 2 (family 6); the control
   crate's plan fields 14 (family 7); `switch.rs` 6 (family 13); `srp.delay` and a unit region's ports 4 (family 14);
   senders and readers from those plans 10 (families 6, 13, 14). `permanent` renamed one bridge, a test's node
   number (`NodeId::new(dac)`); the census lists no `usize` node declaration in resolve.rs but the 13 order-list
   parameters and a `SendRecvPlan` sender closure. The pre-round sentinel grep found none in resolve.rs; in the
   callers it lists only positions (`build.rs`' `unwrap_or(usize::MAX)`) and `switch.rs`' exit keys, which no edit
   made a node. Output unchanged: release irdiffs `differing=0` in the three modes, every error text identical over
   the suite (both receive rules) and the outside list, and the erased diff against the erased base holds only the
   declared changes (320 lines, 5 files).

   **Step 9 built** (`control/desugar/`'s ten files: `canvasmeth.rs`, `dial.rs`, `extload.rs`, `extload/elseinit.rs`,
   `iemmeth.rs`, `neverfire.rs`, `savestate.rs`, `sigset.rs`, `trace.rs`, `xargs.rs`): their node declarations are
   `NodeId`: the boxes, sets, maps and work lists of the GUI method lowering (`iemmeth.rs`, 44 from a site list, its
   `Builder` and `Wire` among them), the never-firing chains (`neverfire.rs`, 27), the canvas methods' boxes, senders
   and receives (`canvasmeth.rs`, 22), and by hand the savestate replay, the ELSE loadbang and `else/init` builders,
   the `sig~` setters and the trace and `dial` builders (their node closures, `saved_walk`, `lower_pd_savestate`'s
   list, `lower_else_lb`'s inits, `lower_else_sr`'s result). `xargs.rs` declares no node. By hand too: the fresh
   indices, through `next_id`, `succ` and `control/desugar.rs`' `past_last` (`dial.rs`, `trace.rs`, `extload.rs`,
   the `iemmeth.rs` `Builder`), and every `SUB_BASE` line as `canvas()` / `in_canvas` (`savestate.rs`,
   `extload.rs`, `extload/elseinit.rs`, `canvasmeth.rs`; none left in the family's code). Then the script,
   `--reverse`: two runs (the second clean at once), 3 rounds, 441 edits (`iemmeth.rs` 118, `canvasmeth.rs` 72,
   `neverfire.rs` 70, `extload.rs` 52, `dial.rs` 28, `extload/elseinit.rs` 28, `savestate.rs` 28, `sigset.rs` 22,
   `trace.rs` 22, `savestate_tests.rs` 1; 215 of them reverse pairs), all in the family's files, so no caller outside
   it moved; 16 errors it does not take were edited by hand (an `extend` of `usize`s into a `Vec<NodeId>` twice, the
   multi-argument `feeds_only` and `insert_gate`, a `collect` in `lower_gui`, `SUB_BASE` in three tests), and
   `permanent` renamed 45 bridges (42 in the tests, whose node numbers are `NodeId::new`). The family's bridge lines
   went from 238 to 4, each a seam with another family's untyped declaration: `hvinit::pd_init_order`'s list in and
   out (`canvasmeth.rs`, step 7), `host::displayed_gui_nodes` (`iemmeth.rs`) and `host::gui_keep_set`
   (`neverfire.rs`, both `hostgui.rs`, step 11); its tests' 40 went to none. The census run again lists no `usize`
   node row in the family (base 50); its 23 rows left are canvas ids (`savestate.rs`, `canvasmeth.rs`), argument
   positions, inlet and outlet numbers made `InletIdx::new` / `OutletIdx::new` at the edge, and an outlet count.
   Measured: 16 files, 446 lines added and 562 removed. The diff check, the bridges erased on both sides: 1,500 diff
   lines in 16 files, the declared types, the 2.3 method sites, the seams' conversions, the tests' renames and
   rustfmt's reflow. The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,333
   and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking over the suite's patches
   (27,924 compiles under each receive rule) and the outside list (1,434), `cargo test` the base's count (4,582
   passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Step 13 built** (`lower/eval.rs`, `eval/tabsig.rs`, `eval/vline.rs`, `sigexpr.rs`, `sigexpr/inlets.rs`,
   `filters.rs`, `switch.rs`): their node declarations are `NodeId`. A transform from a hand-read site list typed 107
   declarations (the census's 55 node rows and its unclassified rows read by hand): in `switch.rs` the node of every
   box lookup (`switched_unit`, `switched_sink` and its siblings, `outer_sub`, `inner_sub`, `nested_below`,
   `delwrite_flag`, `delwrite_gate`, `switched_of`, `in_switched_sub`, `own_throw`), every flag (the second half of
   each `(canvas, flag)` pair, `flag_signal` and `gate_spec`'s, `nest_gates`' pairs, `delay_gates`' list), the walks'
   start, seen and work lists (`upstream`, `upstream_cut`, `delwrite_shares`, `unit_shares`) and `read_writers`'
   writer lists; in `eval/tabsig.rs` `TabW`'s writer, `WriterSlot`'s writer and `RecvTable`'s sender, the reader,
   writer and skip lists (`writer_of` and its four siblings, `non_receive_reader`, `set_box_may_retarget`'s
   receivers and work list), `tabosc_scalar_sigs`' result, the insertion passes' work lists and the node and
   DSP-order closures; in `eval.rs` the filter and oscillator node of the `pd_*` / `sigmeth_*` helpers, `CFiltIn`'s
   node (now held by value) and the value carriers (`sigmeth_md`'s list and `sigmeth_carrier_nodes`' result, each
   parsed from the module's metadata with `NodeId::new`); `sigexpr.rs`' fexpr~ helpers and carriers,
   `sigexpr/inlets.rs`' work list and `filters.rs`' `cos_expansion`; by hand `sigmeth_apply`'s two carrier
   parameters, which the census did not list. The `SUB_BASE` arithmetic left the family (17 lines at the base): the
   splits read `NodeId::canvas` (`x >= SUB_BASE` as `x.canvas() != 0`), the fresh `sig~`s of `tabread4_onset_inlets`
   and `pd_sig_expr_inlets` and the `switch~` flag are the canvas's largest node's `succ`, or `NodeId::in_canvas(c,
   0)` in an empty canvas, `expand_hv_tabosc`'s `phasor~` takes `in_canvas(canvas, ord)` for its sub-canvases'
   ordinals and `succ`, and `tabosc_scalar_inlets`' run of `sig~`s starts at `Patch::next_id` (its work list holds
   nodes of the patch, so the base's `max + 1` is `next_id`'s value) and goes on by `succ`. Then the script: a first
   run of 4 rounds (559 edits: `tabsig.rs` 202, `switch.rs` 163, `sigexpr/inlets.rs` 30, `eval.rs` 26, `build.rs`
   24, `resolve.rs` 24, `sigexpr.rs` 23, `delay.rs` 22, `unit/region.rs` 20, `abi.rs` 12, `taboscmark_tests.rs` 6,
   `filters.rs` 3, `unit.rs` 2, `taboscwritten_tests.rs` 1, `sigexpr/fxmeth_tests.rs` 1; 226 of them reverse pairs),
   stopped with 36 errors it does not take; 21 hand edits (`CFiltIn`'s field, its construction and two reads;
   `sigmeth_apply`'s parameters; in `tabsig.rs` three `extend`s, a `then_some`, a `push`, a chain's `map` and the
   identity `map` it left, and `tabosc_scalar_inlets`' `next_id` start; `switch_chain`'s `push`; `sigexpr/inlets.rs`'
   two `filter_map` arms; a carrier `push` in `sigexpr.rs`; the conversions into `DelayRt::gates` and
   `CtlRt::line_gates` (`build.rs`); `seed_ctl`'s carriers (`unit/region.rs`); one `own_throw` call (`resolve.rs`);
   one assertion's `fed_sender` compare (`unit/region_tests.rs`)), then a `--reverse` run clean in two rounds (8 edits, 4 pairs).
   Every edit stayed in `lower/`. `permanent` renamed 15 bridges, the test numbers of `eval/hvtabosc_tests.rs` and
   `sigexpr/inlets_tests.rs`; the family's other files and the callers are excluded whole, each bridge left a seam.
   The family's bridge lines went from 257 to 92: `tabsig.rs` 126 / 19, `switch.rs` 91 / 32, `sigexpr.rs` 22 / 11,
   `sigexpr/inlets.rs` 16 / 0, `filters.rs` 2 / 4, `eval.rs` 0 / 26, `eval/vline.rs` 0 / 0. Each left is a seam with
   another family's `usize`: the memo keys (`node_key`, `zero_inlet_key`, `catch_elem_key`, `fanin_add_key`,
   `sigexpr_out_key`, `cos_inner_key`, `tabrecv_ring_key`, `bp_coef_key`, `pd_bq_coef_key`, `MemoKey::node` /
   `expect_node`; 38), the signal tree's nodes (`Signal::CFilt` and the other filter signals' nodes in `eval.rs`,
   `Signal::Fexpr`, `OscInstance::node_index`; 18), `SendRecvPlan` (`reads`, `tab_ring`, `block_slot`,
   `bgm_sc_input`; 11), `lops_order`'s position and push (4), `hv_order`'s `HvGraphs::before` (2) and `kernels.rs`'
   `pd_osc_period` (1) for family 6; delay.rs' DSP order (4) and
   `DelayPlan` (4), `unit/region.rs`' `canvas_of`, `fed_sender` and `subtab::windowed` (7) for family 14; the
   control crate's `pd_mtab_send_key` and `tabsel_names` (3) for families 7 and 11. The callers moved their bridges
   (`git grep -c` base / after): `build.rs` 85 / 90, `resolve.rs` 233 / 234, `delay.rs` 94 / 87, `unit/region.rs` 80
   / 77, `unit.rs` 19 / 21, `abi.rs` 0 / 11 (the `TabW` writer against the queue's `tabw_words` and the memo, the
   carriers against `CtlRt::sigs`). Left `usize`, with its reason: the order lists (`lops_order` in `tabplay_signal`
   and `resolve_pd_fexpr`, with `tabplay_signal`'s `slot_of` over it: the census's 3 node rows left in the family,
   base 55), `switch.rs`' exit keys (`CATCH_BUS_EXIT`, `CATCH_BUS_ACC`, `CATCH_RUN_ACC`, `UNIT_IN_EXIT`,
   `FLAG_AND_EXIT`: the second half of a memo key, never a node; the sentinel grep over the family and the edited
   callers finds no edit that made one a `NodeId`, and delay.rs' `usize::MAX` outlet group marks stay in their pair's
   outlet half), the canvases, `ord`, `tabsel_names`, the slots, carrier positions, inlet numbers and word offsets.
   The test side: 4 test files took type-only edits (`NodeId::new` literals, one `fed_sender` compare), no expected
   value changed. Measured: 18 files, 637 lines added and 594 removed. The diff check, with the bridges erased on both
   sides: 1,340 diff lines in 14 files, the declared types, the 2.3 method sites, `CFiltIn`'s by-value field, the
   conversions at the seams the erase leaves as identity maps, the test literals and rustfmt's reflow. The release
   irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,333 and 6,293 comparisons; the suite's
   3,320, 4,836 and 4,796 among them), the error-text comparison 0
   differing, 0 timeout and 0 panicking over the suite's patches (27,924 compiles under the default receive
   rule, 27,924 with `--host-receive-all`) and the outside list (1,434), `cargo test` the base's count
   (4,582 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Step 11 built** (control's libraries: `hostgui.rs`, `host.rs`, `soundfiler.rs`, `elsereceiver.rs`,
   `elseformat.rs`, `vline.rs`, `ctlexpr.rs`, `dollsym.rs`, `makefilename.rs`, `poly.rs`, `bag.rs`, `pdctlline.rs`,
   `pdline.rs`, `samplerate.rs`, `vu.rs`; less `ext.rs` / `ext_q.rs`, step 11b): their node declarations
   are `NodeId`. A transform from a hand-read site list edited 195 sites, 129 of them declarations, the others their
   2.3 method sites and typed reads (the census's 104 node rows of the family and its unclassified rows read by
   hand; 5 sites matched across a split line): in `hostgui.rs` the listed
   atom, toggle, bang and listbox boxes, `out_of`'s edge ends, `dial_parts`, `gui_value_node`, `gui_value_cell`,
   `gui_list_node` / `gui_list_base`, `pd_listbox_base`, `displayed_gui_nodes` and `gui_keep_set` with its work list,
   the new boxes' and wires' nodes; in `host.rs` the host list stores, `node_fed`, `clickable_msg_box`,
   `recv_exposed`'s node and `fed_only_by`'s start, fed, live and reached sets; in `soundfiler.rs` `Cascade`'s five
   node maps, the cascade's walkers, `load_reads`, the soundfiler, sender and feeder lists; in `elsereceiver.rs` the
   receiver boxes of every helper, `ErBind` / `ErSlot`'s box; in `makefilename.rs` `MkDoms`' key, `MkSim::probe_tabs`
   and the probes' table boxes; the box parameters of `bag.rs`, `poly.rs`, `pdctlline.rs`, `dollsym.rs`,
   `elseformat.rs`, `vu.rs`, `pdline.rs` and `samplerate.rs`. `GuiBox::node` stays `Option<usize>`: codegen's box
   table reads it (`lower/abi/hostgui.rs`, `lower/unit.rs`), so the control crate reads it through a typed
   `GuiBox::node_id`. The `SUB_BASE` arithmetic left the family: `pdline.rs`' and `samplerate.rs`' lines were canvas
   splits and read `NodeId::canvas`, `soundfiler.rs`' root canvas test is `canvas() == 0`, and the fresh boxes of
   `hostgui.rs`' three passes, `elsereceiver.rs` and `vu.rs` start at `Patch::next_id` (each base's `max + 1` over
   the patch's nodes) and go on by `succ`. Then the script: 6 runs (414 edits, 344 in the first: `hostgui.rs` 136,
   `elsereceiver.rs` 40, `soundfiler.rs` 34, `vu.rs` 15, `makefilename.rs` 12, `qsim.rs` 12, the other files 1 to 11
   each), with hand edits between them: `GuiBox::node_id`; `vu.rs`' fresh-box loop; the callers' sets
   (`desugar.rs`' displayed set, `neverfire.rs`' kept set, `build_queue.rs`' candidates and `BqRestart::Cands`,
   `symvals.rs`' table map, one `hostgui_tests.rs` assertion); back to `usize` where a seam is: `pdline.rs`'
   `line_block` (called from codegen's tests), `elsereceiver.rs`' bind serials (`pd_load_bind_serial` /
   `pd_run_bind_serial` are `(usize::MAX >> 2) + k`, no `NodeId` holds them) and `build_queue.rs`' probe list into
   `bounds::ext_arm_tab_read`; and one blank line rustfmt left. `permanent` renamed 5 bridges in `hostgui_tests.rs`;
   the family's other files and the callers are excluded whole, each bridge left a seam. The census's node rows of
   the family went from 104 to 9, each a seam or no node: `host.rs`' `add_gui_box` node and `recv_label` index
   (codegen's calls), `GuiBox::node`, `line_block`'s parameter, the host receive lists (`plain_host_recvs` and its
   siblings, `connected_plain_recvs`, `unexposed_recvs`, `split_sent_host` / `SentSplit`: into `plan.rs` and
   `build_queue.rs`, family 7) and the bind serials. The family's bridge lines (`git grep -c`, `CellId`'s
   included) went from 164 to 134: `hostgui.rs` 71 / 34, `host.rs` 22 / 5, `soundfiler.rs` 29 / 0,
   `elsereceiver.rs` 17 / 21, `elseformat.rs` 0 / 5, `vline.rs` 0 / 0, `ctlexpr.rs` 10 / 10, `dollsym.rs` 3 / 10,
   `makefilename.rs` 0 / 8, `poly.rs` 0 / 7, `bag.rs` 0 / 8, `pdctlline.rs` 0 / 10, `pdline.rs` 1 / 8,
   `samplerate.rs` 2 / 1, `vu.rs` 9 / 7. Those left meet family 10's untyped declarations (the simulators'
   `emit`, `cell`, `cell_of`, `lprep`, `gui_list_cell`, `pd_vu_cell`, `er_cells`, `er_learner`, `expr_cells`,
   `expr_args`, `pack_vals`, `pd_lines`, `pd_line_in`, `origin`, `del_node` and the `CtlOp` node fields), family 7's
   receive lists and `recv_label`, and `bag.rs` / `poly.rs`' thread-local `BUSY` guard (a `RefCell<Vec<usize>>` the
   census does not read). The callers moved their bridges (base / after): `build_queue.rs` 99 / 99, `desugar.rs` 16
   / 9, `iemmeth.rs` 1 / 0, `hostgui_tests.rs` 6 / 0, `plan.rs` 73 / 75, `qsim.rs` 70 / 79, `sim.rs` 193 / 195,
   `symvals.rs` 38 / 47, `text.rs` 7 / 8. Left `usize`, with its reason: the dispatch positions (`cur`, `pending`),
   the argument positions and slots, the `u32` cells, `GuiBox::index` (a table index), `soundfiler.rs`' table
   positions and frame counts and `elseformat.rs`' `usize::MAX` (a size; the sentinel grep over the family finds no
   node among them). The test side: one assertion and 5 renames, no expected value changed. Measured: 24 files, 588
   lines added and 541 removed. The diff check, with the bridges erased on both sides: 1,540 diff lines in 19 files,
   the declared types, the 2.3 method sites, `GuiBox::node_id`, the conversions at the seams, the test renames and
   rustfmt's reflow. The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,333
   and 6,293 comparisons; the suite's 3,320, 4,836 and 4,796 among them), the error-text comparison 0 differing, 0
   timeout and 0 panicking over the suite's patches (27,924 compiles under the default receive rule, 27,924 with
   `--host-receive-all`) and the outside list (1,434), `cargo test` the base's count (4,586 passed, 9 ignored), `cargo clippy
   --all-targets` and `cargo fmt --check` clean, no allow added.

   **Step 14 built** (`lower/unit.rs`, `unit/` and `lower/delay.rs`, `delay/unit_pairs.rs`): their node declarations
   are `NodeId`. A transform from hand-read site lists typed 165 declarations (the census's 93 node rows and its 72
   unclassified rows read one by one, plus what it missed: `unit/nest.rs`' two refusal results, `Shape`'s and
   `Body`'s node fields, `err_naming`'s boxes, `receive_sources`, `rate_factor`, `plan_lines`' late list, delay.rs'
   plan structs, ancestor sets and bare tables): in `unit/loadfix.rs` the load-only sets and every walk, sink and
   sender list of the load-time fold; in `unit/dead.rs` the dead, drop and never-fire sets; in `unit/region.rs`
   `TabRing` / `TabStore`'s nodes, `fed_sender` and `fed_pairs`, `Shape::ins` / `outs` / `fed` / `bangs` / `flag`,
   `Body`'s control leaves, filter nodes and flag, `canvas_of`'s argument, `region_of_canvas`' `block~`; in `unit.rs`
   `UnitInst::node`, `SegPlan`'s `vd~` and `tabwrite~` nodes, `LastWrite`'s nodes and the cut's writer, member and
   level maps; in delay.rs `DelayTable::writer`, the readers' nodes, `zero_reads`, `pd_writer_first`'s parameters,
   `pd_dsp_order`'s result and the hv / pd ordering's ancestor and link sets; `subtab.rs`' sender helpers and
   `ext.rs`' box parameters. The `SUB_BASE` arithmetic went through 2.3 (19 lines at the base, 10 after):
   loadfix.rs' fresh `print` boxes are `NodeId::in_canvas(0, base.ordinal() + k)` from the root's largest node's
   `succ`, its fresh `sig~` `in_canvas(c, ord)` at the canvas's next free ordinal (`ordinal() + 1`), subtab.rs'
   carrier `in_canvas(c, ..)`, `canvas_of` is `NodeId::canvas`, delay.rs' four splits outside the sort read
   `canvas()`, and ext.rs' run of fresh `sig~`s starts at `Patch::next_id` and goes on by `succ`. loadfix.rs' 6
   lines were fresh boxes, their canvases and two capacity bounds (the import and the bounds left); of delay.rs' 11,
   4 were splits on typed nodes and the other 7 are the DSP sort's own canvas map and box numbers (`p * SUB_BASE +
   ord`), left with the sort. Then the script: a first run of 4 rounds (815 edits: `unit/region.rs` 189,
   `unit/loadfix.rs` 176, delay.rs 88, `unit/dead.rs` 68, `unit.rs` 58, build.rs 35, `unit/subtab.rs` 34,
   `unit/ext.rs` 27, `eval/tabsig.rs` 20, `unit/nest.rs` 17, resolve.rs 15, `envthr_tests.rs` 14,
   `eval/taboscwritten_tests.rs` 11, hv_order.rs 9, switch.rs 8, `unit/dead_tests.rs` 8, `unit/subtab_tests.rs` 6,
   `unit/regionctl_tests.rs` 5, 11 more files 1-4 each; 332 of them reverse pairs), stopped with 50 errors it does not
   take; 52 list-driven edits and 3 by hand for them (the multi-argument calls' sources: build.rs' `unit_nodes` and
   early writers, sendrecv.rs' `this_block_links`, `tabw_early_readers`' order, `hv_delay_seq`'s parameters, the
   conversions at `SendRecvPlan::units` / `reads`, sendrecv's `pd_writer_first` calls, `DelOp::Read`,
   `region_switch_flag`, `QueueRt::zero_lines` and `MemoKey::as_node`; the `extend` / `collect` closures the rounds
   left identity; the test helpers `node_named` / `node` / `wf`, three `pd_writer_first` literals, the walk's order and
   `TabPlanView`'s builder), then a `--reverse` run clean in two rounds (28 edits, 4 pairs), and 20 list-driven edits
   for declarations the census missed (`late`, `lags`, delay.rs' bare tables, `build_in`'s ancestors) and two seams
   read once (`ctl_leaves`, `filt_slots_of`), after which the rounds stay clean. Every edit stayed in `lower/`.
   `permanent` renamed 60 bridges, the test numbers of 13 test files and of `unit/ext.rs`' test module; the family's
   and the callers' other bridges are excluded, each a seam, as are `delay/sendfb_tests.rs` (`ReadKind`) and
   `fm2_tests.rs` (`DelOp`). The family's bridge lines went from 358 to 73: `unit/loadfix.rs` 89 / 0, delay.rs 87 /
   50, `unit/region.rs` 77 / 11, `unit/dead.rs` 33 / 0, `unit.rs` 21 / 7, `unit/ext.rs` 21 / 5, `unit/subtab.rs` 19 /
   0, `unit/nest.rs` 9 / 0, `delay/unit_pairs.rs` 2 / 0. Each left is a seam: delay.rs' DSP sort (45, below), the memo
   keys (`node_key`, `unit_out_key`, `tabrecv_ring_key`, `MemoKey::expect_node` / `as_node`; 9) and the signal tree's
   `Signal::UnitOut` (1) for family 6, `DelOp::Read` (4, hv_order.rs, family 6), the queue and control runtime's
   nodes (`QueueRt::sig_words` / `region_lines` / `zero_lines`, `CtlRt::sigs`, the region flag's cell; 6, family 6),
   and the control crate's `ExtCall` / warning nodes (`unit/ext.rs` 5, `unit.rs` 1: the external boxes' instance
   list) and `pd_sendtab_sender` (1) for families 7 / 11. Left `usize` with its reason: delay.rs' DSP sort graph
   (`edges`, `objs`, `groups`, `box_of`, `by_canvas`, their closures, `pd_canvas_sort`, `pd_dsp_tree`,
   `pd_moved_vars`, `rank_box_groups`, `PdDspWalk::order`), whose group key `(outlet or usize::MAX, usize::MAX or
   node)` is a sort key whose order the IR depends on, kept a `usize` pair as step 2 kept it; its vertices are
   compared with the key's halves and include the sub-patch boxes the sort makes, so the graph stays one integer
   domain and meets the typed plan at `pd_writer_first`'s parameters and `pd_dsp_order`'s result (converted once);
   the readers' `used` indices, table indices, block lengths (`UnitBody::Tail`), the up-sampling factor
   (`Shape::up`), canvases, segment, tap and unit numbers. The callers moved their bridges (`git grep -c` base /
   after): build.rs 90 / 95 (`SendRecvPlan::units`, `canvas_of` and `rate_factor` called with family 6's order lists
   and snapshot nodes), sendrecv.rs 39 / 45 (`reads` and its send lists against `pd_writer_first` and the links),
   hv_order.rs 29 / 36 (`DelOp::Read`, `HvGraphs::before`, the ancestor sets), abi.rs 11 / 13 (the queue's bang
   functions against `RegionRt::bangs`), resolve.rs 234 / 231, switch.rs 32 / 28, `eval/tabsig.rs` 19 / 8 (its DSP
   order now typed). The census after: 28 node rows in the family (base 93): 20 of the DSP sort, 3 of `unit/ext.rs`'
   test module, 5 it misreads (`UnitBody::Tail`, the two `up` fields, loadfix.rs' sink positions, ext.rs' typed todo
   list). The sentinel grep over the family and the edited callers: 25 lines at the base and after, none through
   `NodeId`. The test side: 22 test files took type-only edits (`NodeId::new` literals, the test helpers' node
   types), no expected value changed. Measured: 38 files, 881 lines added and 932 removed. The diff check, with the
   bridges erased on both sides: 2,241 diff lines in 33 files, the declared types, the 2.3 method sites, the
   conversions at the seams, the test literals and rustfmt's reflow. The release irdiffs against the base in hvcc,
   libpd and pdlang mode `differing=0` (4,817, 6,333 and 6,293 comparisons; the suite's 3,320, 4,836 and 4,796 among
   them), the error-text comparison 0 differing, 0 timeout and 0 panicking over the suite's patches (27,924 compiles
   under the default receive rule, 27,924 with `--host-receive-all`) and the outside list (1,434), `cargo test` the
   base's count (4,586 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Step 7 built** (control's schedule: `control.rs`, `plan.rs`, `build_queue.rs`, `params.rs`, `timed.rs`,
   `msg.rs`, `classes.rs`, `hvinit.rs`, `bounds.rs` and the family's other files, which hold no node declaration):
   the declarations the family keeps to itself are `NodeId`. A transform from a hand-read site list typed 53 sites
   (the census's 87 node rows and its 159 unclassified rows read one by one): `Dispatch::del_node`; in `plan.rs` the
   receive warning's box, the box closures of the edge and nesting walks, the pd-mode loadbang list and its place
   maps, `SigPost::src`, `lift_refused_node`'s box (its parsed `(node N)` through `NodeId::new`), `pd_sent`'s seen
   sets; in `hvinit.rs` `InitRx::idx` and `pd_init_order`'s loadbangs, origin and result; in `msg.rs`
   `raw_reaches_signal`'s start and `pd_makenote_method`'s boxes; `classes.rs`' and `params.rs`' box closures; the
   timed simulation's delay, timer, flushing and `snapshot~` maps; `BqMeta::inits`. A first list that also typed the
   edge map, the send and bus maps, `SynOrigin` and the origin, phasor-mode, position, delay, array and host-send
   maps was dropped: each flows whole into the simulators' untyped declarations (family 10's `Sim` / `QSim`, their
   `print_only_nodes`), where a map of `NodeId` keys meets one of integers with no bridge for an expression. Then the
   script: 5 runs (165 edits, 78 of them identity pairs dropped), with hand edits between them: `order_init`'s
   result and `bq_inits` / `bq_init_target`'s lists, `bounds::ext_arm_tab_read`'s probe and result (the `makefilename`
   probe's box), `canvasmeth.rs`' loadbang list, the simulators' two `pd_makenote_method` calls (a bridge each in
   `sim.rs` and `qsim.rs`, family 10's boxes) and the pd-mode loadbang order's tests (`lborder_tests.rs`'s inputs and
   expected orders through `NodeId::in_canvas`, `ext_tests.rs`' list). The `SUB_BASE` arithmetic left the family (11
   lines to 0), every line a canvas split: `classes.rs`' six and `hvinit.rs`' two read `NodeId::canvas`, `timed.rs`'
   `NESTED_INDEX_BASE` (`SUB_BASE` by another name) is gone and its one test, `plan.rs`' nested `snapshot~`, reads
   `canvas() != 0`, and `pd_table_bind_serial`'s graph boxes are `NodeId::in_canvas(parent, ordinal)` with the
   nesting range `in_canvas(c, 0)..in_canvas(c + 1, 0)`. `permanent` renamed 10 bridges in the test files the rounds
   edited; the family's other files and the callers are excluded whole, each bridge left a seam. The census's node
   rows of the family went from 87 to 60, of them 10 typed or no node (the place maps keyed by `NodeId`, canvases,
   counts, a table id, a template index) and 50 seams: the cross-crate ones, read by codegen and kept `usize`
   (`CtlOp`'s node fields, the queue program's `QV` / `QExtArm` / `QTarget` / `QEnv` / `QSnap` / `QThr` /
   `QTabDone` nodes and `QueuePlan::phasor_nodes`, `TAct::Sig` / `ThrPlan`, `ControlPlan::phasor_mode` / `oscs` /
   `sigs`, `region_switch_flag`'s list, `snapshot_signal_order`'s), the maps into family 10 above, the `BqMeta` /
   nesting rank keys (a node and a serial in one tuple slot) and `pd_bind_serial`'s argument, which also carries the
   load and run serials (`(usize::MAX >> 2) + k`). The family's bridge lines (`git grep -c`, `CellId`'s included)
   went from 349 to 303: `plan.rs` 75 / 54, `build_queue.rs` 99 / 103, `timed.rs` 36 / 27, `classes.rs` 14 / 0,
   `params.rs` 13 / 7, the others unchanged (`t4.rs` 29, `bounds.rs` 21, `msg.rs` 17, `rule_t.rs` 16, `queue_libs.rs`
   13, `qrange.rs` 6, `range.rs` 6, `queue.rs` 2, `queue/cell.rs` 2: the queue program's and the range analyses'
   `CellId` and cross-crate node fields). The callers moved theirs (base / after): `sim.rs` 195 / 198, `qsim.rs` 79 /
   81, `pdctlline.rs` 10 / 8, `canvasmeth.rs` 1 / 0, `lborder_tests.rs` 4 / 0. Those left meet family 10's untyped
   declarations (the simulators' edge, send, origin and cell maps and `emit`'s node), codegen's reads of the queue
   program, the plan and the timed plan, or the bind serials. The test side: type-only edits in 7 test files (the
   `NodeId::new` literals of `hvinit_tests.rs`' and `tests.rs`' expected orders and dispatch nodes, `lborder_tests.rs`'
   inputs), no expected value changed. Measured: 20 files, 354 lines added and 280 removed. The diff check, with the
   bridges erased on both sides: 946 diff lines in 17 files, the declared types, the 2.3 method sites, the
   conversions at the seams, the test literals and rustfmt's reflow. The release irdiffs against the base in hvcc,
   libpd and pdlang mode `differing=0` (4,817, 6,333 and 6,293 comparisons; the suite's 3,320, 4,836 and 4,796 among
   them), the error-text comparison 0 differing, 0 timeout and 0 panicking over the suite's patches (27,924 compiles
   under the default receive rule, 27,924 with `--host-receive-all`) and the outside list (1,434), `cargo test` the base's count
   (4,588 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Step 6b built** (step 6 less the front end: the codegen pipeline, `compile.rs`, `midend.rs` and `lower/`'s
   `build`, `plans`, `sendrecv`, `hv_order`, `memo`, `abi`, `abi/hostgui`, `queue_init`, `queue_gen` with its
   `ext` / `pool`, `kernels`, `signal` and `rt`, and the driver's non-test files; `crates/pdlang-front/` is left,
   its exports reach every crate): their node declarations are `NodeId`, except the seams below. Typed: the memo
   key constructors and `as_node` / `expect_node`; `plans.rs`' `ReadKind`, `SendRecvPlan`, `InletOrder`, `FmaPlan` /
   `FmaTarget` and `HvConn`; `sendrecv.rs`' node collections and slot, ring and seed functions; `hv_order.rs`'
   `DelOp`, `HvItem`, `VarReach` and its order functions; `build.rs`' dac, BGM, `tabsend~`, sub-tick, signal-method,
   region and line-gate declarations and the oscillator, `lop~` and noise order lists (a transform of the order-list
   tuples); `abi.rs`' send, gate and step fields and flag functions; the kernels; `signal.rs`'
   `OscInstance::node_index` and `Signal::UnitOut`; `queue_init.rs`' `QueueRt` node lists; `rt.rs`' `CtlRt`,
   `GroupTargets` and `SigCtlRt`; `compile.rs`' neutralised set; the driver's removed-box lists and canvas chain.
   The `SUB_BASE` arithmetic reads `NodeId::canvas` (`sendrecv.rs` 3 lines, `build.rs` 2, `plans.rs`'
   `canvas_of_node`, the driver's canvas chain) and `NodeId::ordinal` (`hv_order.rs`); `driver/diag.rs`' three
   lines stay, canvas splits of box numbers parsed from a message's text. The script: 8 runs to clean over 8 site
   lists, with two hand edits (`fm7_tests.rs`' `ReadKind::Delayed` / `Alias` tuple literals; `build.rs`' line-gate
   chain, whose identity map went so the nested gate pairs chain as `NodeId`); `permanent` renamed 99 bridges
   (`compile.rs`, `hv_order.rs` and the tests). One sentinel showed after typing: `sendrecv.rs`' `first_of` sort key
   stays `usize` (`unwrap_or(usize::MAX)`, which no `NodeId` holds). The census's non-test node rows: codegen 144 to
   42, the driver 11 to 11; those left are misreads (canvas numbers, union-find keys, positions, a channel count),
   the delay DSP walk's own box table and the seams. The bridge lines by edited file (base / after): `resolve.rs`
   231 / 22, `build.rs` 95 / 29, `delay.rs` 50 / 48, `sendrecv.rs` 45 / 1, `hv_order.rs` 36 / 0, `plans.rs` 31 / 0,
   `switch.rs` 28 / 0, `eval.rs` 26 / 10, `abi.rs` 13 / 7, `sigexpr.rs` 11 / 1, `unit/region.rs` 11 / 1, `unit.rs`
   7 / 1, `compile.rs` 4 / 0, `filters.rs` 4 / 0, `kernels.rs` 2 / 0, `eval/tabsig.rs` 8 / 8, `queue_init.rs` 0 /
   12, `rt.rs` 0 / 26, `driver/mod.rs` 6 / 11, the tests 20 / 0; the family 247 / 101, codegen's crate 640 / 184.
   Those left meet control's plans (`rt.rs`' `CtlOp` / `CtlPlan` nodes, `queue_init.rs`' `QueuePlan` reads,
   `build.rs`' queue and host-load reads, `resolve.rs`' `ControlPlan` oscillator, signal, phasor-mode, `vline~`,
   snapshot, envelope and threshold lists, `eval.rs`, `eval/tabsig.rs`' table-send key, `abi.rs`, `abi/hostgui.rs`,
   `queue_gen.rs`), the delay DSP walk (`delay.rs`, `sendrecv.rs`' position), the unit and ext plans (`unit/ext.rs`,
   `unit.rs`, `unit/region.rs`, `sigexpr.rs`) or the front end's `LoadInfo::places` (`driver/diag.rs` 13,
   `driver/mod.rs` 11): where control or the front end hands over a number, the bridge is at the read. Measured: 39
   files, 1,752 lines added and 1,823 removed. The diff check, with the bridges erased on both sides: 4,613 diff
   lines in 35 files, the declared types, the 2.3 method sites and clippy's deref and `copied` cleanups. The release
   irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,333 and 6,293 comparisons), the
   error-text comparison 0 differing, 0 timeout and 0 panicking (27,924, 27,924 and 1,434 compiles), `cargo test`
   the base's count (4,588 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow
   added. Left typable for a later step, each beside a control-fed read: `rt.rs`' `DelayRt` readers and gates,
   the `slot_of` closures of `resolve.rs` and `eval/tabsig.rs`, `eval.rs`' `from_untyped(id.index())` pairs.

   **Step 10 built** (control's simulators: `sim.rs`, `qsim.rs`, `prims.rs`, `symvals.rs`, `text.rs`, with the maps
   of step 7's files they take whole): their node declarations are `NodeId`, except the seams below. Typed: `Sim`'s
   and `QSim`'s node fields (the edge map `out`, `pos`, `WiresIn`, the bus, the send, host-send and param-send
   maps, `SynOrigin` and the origin and seq-origin maps, the phasor modes, `print_only`, `list_fed`, the stateful
   and `x_f1` sets, the random seeds, delays and array specs, the `QSim` cell maps' node keys), every node
   parameter, return and let of their methods and helpers (the memo key, the loop and depth refusals, the
   senders, `owner`, `user_box`), and the same maps where step 7's files build and pass them (`plan.rs`' `bmc_*`
   phases and `BmcPre`, `build_queue.rs`' `BqBuses` and host arms, `msg.rs`' `ctl_succ` and `augment_remote`,
   `params.rs`' seeds and send hashes, `timed.rs`' `snapshot_signal_order` and self-rearm walk), with
   `desugar.rs`' `SynOrigin` and observable set; `augment_remote`'s fresh boxes come from `Patch::next_id` and
   `NodeId::succ`. Not nodes, kept `usize`: the dispatch index the static schedule passes as `cur` (with
   `next_dfs`' key and a `del`'s owner: `Dispatch::parent`, an index into codegen's dispatch times, which the
   census reads as a node), the bind serials (`pd_bind_serial`), `QSim::cell_of`'s key (a node or `STK_OVF_NODE`,
   the overflow cell's, which no node has: `cell(node)` and the overflow read it through `cell_at`), `text.rs`'
   line numbers. Seams, bridged inside the control crate: what codegen reads (`CtlOp`'s nodes, `ControlPlan`'s
   oscillator, signal, phasor and lifted lists and `phasor_mode`'s argument, `SigCtl::snaps`, the `QueuePlan`
   lists `build_queue.rs` copies from `QSim`'s typed maps, `pd_mtab_send_key`), the queue builder's own fold lists
   and `build_queue::walk`'s records (which label with `u32::MAX`), `host.rs`' listed GUI boxes and `ext.rs` /
   `ext_q.rs`. What step 11b meets: `ext_q.rs`' `impl QSim` reads the typed fields; its bridges are at
   `pd_ext_q(node: usize, ..)`, `ext_numbers` / `QSim::ext_inst` and the listed GUI boxes, and two of its
   declarations are typed already (`perform_send_refusal`'s edge map and walk, which the typed edge map forces).
   The script: 7 runs over 7 site lists (the census's node rows, the step 7 maps relocated by text, the shared
   maps wherever declared, the untyped sources each run's whole-collection mismatches named), the last clean with
   no edit; the hand edits: `snapshot_signal_order` typed whole, `augment_remote`'s fresh indices, the `cur`
   declarations typed back, `cell_at`, `list_fed_inlets`' stack, `SEND_PATH`'s node, three `qsim.rs` closures
   whose arguments the rounds had bridged, the fold read in `build_queue.rs` and clippy's reborrow cleanups;
   `permanent` renamed 1 bridge (a test). The census's non-test node rows of the five files 247 to 16, of the map
   files 42 to 22, those left mostly typed maps counted for their `usize` values (positions, counts, hashes) and
   the seams above. The bridge lines (base / after): `sim.rs` 198 / 15, `qsim.rs` 81 / 36, `symvals.rs` 47 / 18,
   `prims.rs` 10 / 3, `text.rs` 8 / 1, `build_queue.rs` 103 / 76, `plan.rs` 54 / 21, `timed.rs` 27 / 7, `msg.rs`
   17 / 2, `params.rs` 7 / 7 (552 / 186, `CellId`'s own among them), the other 18 files the rounds edited 172 / 77
   (`ext_q.rs` 30 / 29). Measured: 28 files, the diff check with the bridges erased on both sides 3,360 diff lines
   in 15 files, the declared types and the 2.3 method sites. The release irdiffs against the base in hvcc, libpd and
   pdlang mode `differing=0` (4,817, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout
   and 0 panicking (27,924, 27,924 and 1,434 compiles), `cargo test` the base's count (4,588 passed, 9 ignored),
   `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Step 11b built** (`ext.rs` / `ext_q.rs`, the C external boxes, with `QExt::node` and its codegen readers):
   their node declarations are `NodeId`. A hand-read site list typed 21 declarations: `QExt::node` (whose
   `Default` derive went, as `NodeId` has none and nothing made a default `QExt`), `QSim::ext_inst`'s key and
   `ext_numbers`' box map and list, `ReaderPlaces::node`, `CreationOrder::node`'s parameter, `table_writer`'s box,
   the arms' `BUSY` stack, `parsed_index`, `signal_into`, `pd_ext_q` and `ext_arms`' box, `canvas_chain` /
   `instance_of`'s node, and `else_lb_init_escape` with its walk (the reached closure, the seen set, the next list),
   `bang_only_inputs` and `resampled_canvas`. The `SUB_BASE` arithmetic left the files: the load-time call's
   source is `n.index.succ()`, the canvas splits read `NodeId::canvas`. Then the script: 3 runs (91 edits: `ext_q.rs`
   48, `ext.rs` 27, codegen's `lower/unit/ext.rs` 10 and `lower/unit.rs` 2, `build_queue.rs` 2, `qsim.rs` 2), the
   last, `--reverse`, clean with no edit; the hand edits: the derive, `CreationOrder::node`'s flat-patch serial
   (`node.index()`: a record serial, which the first run had bridged into a `NodeId`) and three projections that
   only took the index out (`ext_numbers`' list, `parsed_index`' fallback, the `-init` walk's edge ends).
   `permanent` (on the files the step's diff edits) renamed none: those files' bridges left are other declarations'
   seams. Not nodes, kept `usize` / `u32`: `CreationOrder::node`'s return (a place in Pd's creation order),
   `ListKind::One`'s outlets, the counts, lengths, argument positions and size bounds of the descriptor rules, the
   instance number, the runtime's method index and the canvas ids. The census's node rows of the two files went
   from 11 to 1 (that return) and its unclassified ones from 24 to 19, each read by hand. The bridge lines
   (base / after): `ext.rs` 12 / 0, `ext_q.rs` 29 / 0, codegen's `lower/unit/ext.rs` 5 / 0 and `lower/unit.rs` 1 /
   0, `build_queue.rs` 76 / 75, `qsim.rs` 36 / 35; the tests' own (`ext_tests.rs` 4, `ext_q_tests.rs` 2) are the
   tests' integers. Measured: the diff check with the bridges erased on both sides 217 diff lines in 4 files, the
   declared types and the 2.3 method sites. The release irdiffs against the base in hvcc, libpd and pdlang mode
   `differing=0` (4,817, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0
   panicking (27,924, 27,924 and 1,434 compiles), `cargo test` the base's count (4,594 passed, 9 ignored), `cargo
   clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Step 6a built** (the front end, `crates/pdlang-front/src/`, with the readers of its exports): its node
   declarations are `NodeId`. Two hand-read site lists typed 42 declarations: `splice_child`'s and `splice_child_s5`'s
   sub-patch box, inlet and outlet box lists, their signal predicates, their `out_of` / `expand_dst` /
   `ctl_edges` closures and their kept, dead and dropped lists; `pd_sig_let_messages`' lets and forward list; both
   flattenings' (`pdparse.rs`' and the tree loader's) restore lists, x-ordered let lists, let predicates and drop
   lists; `LoadInfo::places` and `places::build`'s map, keyed by a box's node, with the driver's copies (its load
   record's, `Where::places`, `object_places`, `objects_for_places`' map); the flat file's node-to-record map.
   The hand edits: both flattenings take their canvas id in place of its first node index, so their `SUB_BASE`
   arithmetic (17 lines) reads `NodeId::in_canvas` and `NodeId::ordinal` and the child's id is the counter's;
   both flat parsers number their nodes with `NodeId::succ`; `BoxAt::node` returns `Option<NodeId>`
   (`in_canvas(0, k)` for a flat patch, `ordinal()` for a nested one), the place builder's ordinal check reads
   `ordinal()`, the flat map is filled through `in_canvas(0, k)` (the front end's non-test `SUB_BASE` arithmetic
   is left only in `ids.rs`' methods); codegen's `gui_host_opts` passes `BoxAt::node`
   to control's `GuiBox::node` (`usize`) through a bridge. Then the script: 5 runs (190 edits: `pdparse.rs` 108,
   `pdtree.rs` 29, `pdtree/places.rs` 4, `boxindex_tests.rs` 4, codegen's `abi/hostgui.rs` 2, the driver's
   `diag.rs` 21, `mod.rs` 6, `help.rs` 3 and its tests 13), the last, `--reverse`, clean with no edit; `permanent`
   renamed 60 bridges, every one a test's integer (`pdtree.rs`' tests 24, `pdlex.rs`' 4, the driver's tests 11,
   the front end's other test files 21). Not nodes, kept `usize`: `Connect::src` / `dst`, `root_connect`'s and
   `SignalIntoControl`'s ends (ordinals of their canvas, as the `#X connect` record writes them), `Frame::meta`
   (x and file-order serial), `nesting`'s value (depth and serial), the clone origins (text offsets),
   `Saved::by_box` (a record index), the canvas ids and the inlet counts. No sentinel in the edited files (the two
   lines the grep finds are `MAX_CANVASES` and an atom position). The census's non-test node rows of the front end
   went from 32 to 12, each left a misread above. The bridge lines (base / after): `pdparse.rs` 55 / 0, `pdtree.rs`
   38 / 0, `pdtree/places.rs` 6 / 0, `pdlex.rs` 4 / 0, the front end's tests 25 / 5 (`ids_tests.rs`' own), the front
   end 129 / 6; the driver 34 / 46 (`driver/diag.rs` 13 / 33, `driver/mod.rs` 11 / 11, `driver/help.rs` 0 / 2, its
   tests 10 / 0), codegen's `abi/hostgui.rs` 1 / 1. The driver's left are one family, its diagnostic placement:
   `Diagnostic::node` / `trigger`, the `Lead`, `Fields` and `CauseFields` records' node halves, the node numbers
   `node_refs` and `objects_for_places` read from a message's text and the neutralising walk's (`neutralise_target`,
   `below`, `more_refusals`), all `usize`, reading the typed places map and `Diag` / `Warning` fields at the bridge.
   Measured: the diff check with the bridges erased on both sides 1,003 diff lines in 11 files, the declared types
   and the 2.3 method sites. The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0`
   (4,817, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking (27,924,
   27,924 and 1,434 compiles), `cargo test` the base's count (4,598 passed, 9 ignored), `cargo clippy --all-targets`
   and `cargo fmt --check` clean, no allow added.

   **Seam step 15a built** (the first control-to-codegen seam: what codegen reads of `ControlPlan`'s lists and
   `SigCtl`): `ControlPlan::lines`, `phasors`, `oscs` and `sigs` and `SigCtl::snaps` hold `NodeId`. A hand-read site
   list typed 12 declarations: the five fields, their writers (`bmc_assemble`'s `line~` and `phasor~` lists,
   `bmc_osc_sigs`' return and lists, the queue route's `queue_signal_phasors`) and `ControlPlan::phasor_mode`'s node.
   Then the script: 4 runs (66 edits: `plan.rs` 10, `params.rs` 4, codegen's `lower/rt.rs` 22, `lower/build.rs` 12,
   `lower/resolve.rs` 8, control's tests 10), the last, `--reverse`, clean with no edit; the hand edits: the
   `SigCtl` literal takes the ordered list whole, two identity maps the bridges' removal left (the `phasor~` map's
   `collect`, `GroupTargets::lines`' copy) and a test's tuple literal. Codegen's readers (`resolve_osc`,
   `resolve_phasor`, `resolve_sig`, `bgm_sigctl`, `bgm_osc_slots`, `carrier_driven`, `build_ctl_rt`'s cell lists)
   lost their bridges; `lower/unit/region.rs` and `lower/abi.rs` read codegen's own cell layouts, already `NodeId`,
   and did not change. Left `usize`, each a seam named at its bridge: the `QueuePlan` lists (`sig_cells`,
   `osc_cells`, `phase_cells`; the queue plans' fill in `params.rs` and `plan.rs`, `build_ctl_rt`'s phase kinds),
   `CtlOp`'s `line~` nodes (`build_ctl_rt`'s three line lookups; `CtlOp`'s lifted lists with them),
   `ThrPlan::node` (read by `lower/queue_init.rs` too), `Sim::snap_k`'s key (the simulator's) and
   `ControlPlan::no_host_input` (the queue builder's, unchanged). `permanent` (on the files the step's diff edits)
   renamed none: those files' bridges left are other declarations' seams and the tests' integers. No sentinel
   reaches the five lists (the grep's `usize::MAX` lines are positions and `pd_bind_serial`'s serials). The bridge
   lines (base / after): `plan.rs` 21 / 18, `params.rs` 7 / 8, `timed.rs` 7 / 7, `lower/build.rs` 29 / 24,
   `lower/resolve.rs` 22 / 18, `lower/rt.rs` 26 / 23, the tests 35 / 35. Measured: the diff check with the bridges
   erased on both sides 203 diff lines in 9 files, the declared types, the two identity maps and the tests' node
   literals. The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,333 and
   6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking (27,924, 27,924 and 1,434
   compiles), `cargo test` the base's count (4,598 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt
   --check` clean, no allow added.

   **Seam step 15b built** (the second control-to-codegen seam, narrowed to the `QueuePlan` lists that do not reach
   `lower/build.rs`): `QueuePlan::osc_cells`, `phasor_nodes` and `phase_cells` hold `NodeId`. A hand-read site list
   typed 10 declarations: the three fields, the queue builder's lists that fill them (`bq_sig_cells`' `osc~` list and
   its return, the `phase_cells` and `phasor_nodes` lists before the `QueuePlan` literal), the pass tuples that carry
   the `osc~` list (`BqPass`, `PassSide`) and `bq_ext_cells`' parameter. Then the script: one run of 4 rounds (46
   edits: `build_queue.rs` 12, `params.rs` 4, codegen's `lower/rt.rs` 26, `lower/queue_init.rs` 2, control's tests
   2), clean; the hand edits: the parentheses the bridges' removal left around a node in a tuple (`phase_cells`'
   fill and three of `build_ctl_rt`'s word pushes). The producers were typed already (`QSim::phase_cell`,
   `n.index`), so the fill and `queue_plan_with_signal_cells`' `osc~` list lost their bridges, and codegen's readers
   (`build_ctl_rt`'s increment and phase-kind loops, `q_phase_driven`) theirs; `lower/queue_gen.rs`' read of
   `osc_cells` with `phasor_nodes` compiles unchanged. `phase_cells`' sort orders `(NodeId, CellId)` as it ordered
   `(usize, CellId)` (`NodeId`'s `Ord`, 2.2). Left `usize`, each a seam named at its bridge: `QueuePlan::sig_cells`
   (read by `lower/build.rs`, so `BqPass`' and `PassSide`'s first list and `bq_ext_cells`' `sig~` parameter with
   it) and the other `QueuePlan` lists (`line_cells`, `vline_cells`, `bp_cells`, `lop_cells`, `vcf_cells`,
   `biquad_cells`, the `tab*` and `delr` cells, `tabsel_names`, the `snaps`, `thrs`, `bangs` and `envs` nodes),
   `CtlOp`'s nodes and `QDelay::origin`. `permanent` (on the files the step's diff edits) renamed none: those files'
   bridges left are those seams and the tests' integers. No sentinel reaches the three lists (the grep's `u32::MAX`
   / `usize::MAX` lines are masks, positions and `pd_bind_serial`'s serials). The bridge lines (base / after):
   `build_queue.rs` 75 / 71, `params.rs` 8 / 7, `queue.rs` 2 / 2, `lower/rt.rs` 23 / 15, `lower/queue_init.rs`
   12 / 11, the tests 14 / 14. Measured: the diff check with the bridges erased on both sides 116 diff lines in 4
   files, the declared types and the tests' two node literals. The release irdiffs against the base in hvcc, libpd
   and pdlang mode `differing=0` (4,817, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0
   timeout and 0 panicking (27,924, 27,924 and 1,434 compiles), `cargo test` the base's count (4,604 passed, 9
   ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Seam step 15c built** (the third control-to-codegen seam, narrowed to five more `QueuePlan` lists that do not
   reach `lower/build.rs`): `QueuePlan::vline_cells`, `tabw_cells`, `tabp_cells`, `tabo_cells` and
   `delr_cells` hold `NodeId`. The five fields and the five lists before the `QueuePlan` literal that fill them typed
   by hand, 10 declarations; no run of the script was needed, as the producers were typed already (`QSim`'s
   `vline_cell`, `tabw_cell`, `tabp_cell`, `tabo_cell`, `tabsel_cell` and `delr_cell` maps are keyed by `NodeId`), so
   each fill lost its bridge, `tabo_cells`' chain of the `tabosc4~` and `tabsel` maps with no other change. Codegen's
   readers lost theirs: `build_queue_init`'s four word fills (`lower/queue_init.rs`), `build_ctl_rt`'s `vline~` list
   (`lower/rt.rs`) and the `vline~` edge class (`lower/resolve.rs`); `lower/queue_gen.rs`' read of `tabw_cells`'
   cells compiles unchanged. Each list's sort orders `(NodeId, CellId[, u32])` as it ordered `(usize, ..)`
   (`NodeId`'s `Ord`, 2.2). The tests' changes: ten reads of a list's node (seven assertions, three selector-cell
   lookups) take a `NodeId` literal or the reader's `NodeId` itself. Left `usize`, each a seam named at its bridge:
   the `QueuePlan` lists `lower/build.rs` reads (`sig_cells`, `line_cells`, `bp_cells`, `lop_cells`, `vcf_cells`,
   `biquad_cells`, `tabsel_names`) and the `snaps`, `thrs`, `bangs`, `envs` and `tabp_dones` nodes, `CtlOp`'s nodes
   and `QDelay::origin`. `permanent` (on the files the step's diff edits) renamed none: those files' bridges left
   are those seams, `lower/resolve.rs`' table readers' slot closure and the tests' integers. No sentinel reaches the
   five lists (the step adds no conversion). The bridge lines (base / after): `build_queue.rs` 71 / 66, `queue.rs`
   2 / 2, `lower/queue_init.rs` 11 / 7, `lower/rt.rs` 15 / 14, `lower/resolve.rs` 18 / 17, the tests 4 / 2.
   Measured: the diff check with the bridges erased on both sides 176 diff lines in 8 files, the declared types and
   the tests' node literals. The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0`
   (4,817, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking (27,942,
   27,942 and 1,434 compiles), `cargo test` the base's count (4,610 passed, 9 ignored), `cargo clippy --all-targets`
   and `cargo fmt --check` clean, no allow added.

   **Seam step 15d built** (the driver's diagnostic placement, the family step 6b left): `Diagnostic::node` and
   `trigger`, the `Lead`, `Fields` and `CauseFields` records' nodes, the node numbers the driver reads from a
   message's text and the neutralising walk hold `NodeId`. A hand-read site list typed the two fields, the walk's
   `triggers` list, `elsewhere`', `user_objects`' and `user_boxes`' box and 27 more declarations: `NodeRef::node`,
   `class_ref`'s node, `inside_notes`' node, `Lead::head`, `inside` and `parts`, `part_box`, `send_parts_all`, the
   made head `user_segment`, `user_nodes_head`, `warning_nodes`, `user_nodes_by` and `Fields::user` carry,
   `Fields::head`, `edge` (its source and destination; the inlet stays a number) and `edge_src`, `CauseFields::head`,
   `inside`, `edge` and `place`, `objects_for_places`' and `elsewhere`'s box, `is_object_box`,
   `neutralise_target`'s return and `below`'s and `artefact`'s box. Then the script: 3 runs (149 edits: `diag.rs`
   81, `mod.rs` 22, the tests 46), the last, `--reverse`, clean with no edit. The three parses of a node number in
   a text (`node_refs`' and `inside_notes`' by the site list, `objects_for_places`' by hand) read a `u32` and make
   the `NodeId` there, so a number past every node index is no reference (the base's bridge panicked on one in
   `user_objects` and missed it everywhere else, so the output is the base's wherever the base did not panic); the
   canvas tests
   read `NodeId::canvas` (`n / SUB_BASE == at / SUB_BASE`, `r.node < SUB_BASE`); the maps of an `Option` the rounds
   list and do not take (`d.node.map(|n| n.untyped())` zipped with the class, `from_warning`'s node and box) and the
   identity maps they leave (`c.inside().map(|(m, x)| (m, x))`, `send_parts_all`'s copy); and the tests' tuple
   literals of the records the rounds list (17 errors in `queue_cause_tests.rs`). `permanent` (on the files the
   step's diff edits, no seam excluded) renamed 6 bridges, each a root canvas node read as its box's ordinal by
   `PdFile::root_item` / `root_connect` (`.index()`, the base's number). The front end's `Diag` and control's
   `Warning` hold `NodeId` already, so `Fields::of`, `CauseFields::of`, `Lead::of` / `of_warning` and `from_warning`
   read them whole. Left
   `usize`, none a node: `BoxPlace::object` and `Place::ordinal` (ordinals in a canvas), the text offsets, the
   canvas ids and the inlet number. No sentinel in the edited files (the grep finds none). The bridge lines (base /
   after): `driver/diag.rs` 33 / 0, `driver/mod.rs` 11 / 0, `driver/help.rs` 2 / 0, the driver 46 / 0. Measured:
   the diff check with the bridges erased on both sides 738 diff lines in 5 files, the declared types, the parses,
   the canvas tests and the tests' node literals. The release irdiffs against the base in hvcc, libpd and pdlang
   mode `differing=0` (4,817, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0
   panicking (27,975, 27,975 and 1,434 compiles), `cargo test` the base's count (4,612 passed, 9 ignored), `cargo
   clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Seam step 15e built** (the control crate's internal node families, those whose values never leave the crate):
   `QDelay::origin`, the queue expansion's meta (`QMeta` / `BqMeta`, keyed by node) and the nodes it and the
   builder make, the bus and init ranks, the load-time fold lists, the loop-cell owner lookup, `wires_in`'s edges
   and the simulator's depth-refusal and `until` walks hold `NodeId`. `QDelay::origin` first (every reader is in the
   crate, each a box of the patch), with a hand `impl Default for QDelay` in place of the derive (origin node 0, as
   the derive's; `NodeId` has no `Default`, 2.2; codegen's pool test calls `QDelay::default()` unchanged); then two
   hand-read site lists, 22 declarations: `QMeta`'s and `BqMeta`'s key, `bq_rank`'s node and the two `rank`
   closures, `bq_inits`' `ierr`, the fold lists (`build_queue_with`'s folds and rejected set, `BqRestart::Folds`,
   `build_queue_marked`'s and `bq_mkfn_domains`' folds tuple, `bq_mkfn_domains`' found list, `bq_fold_next`'s two
   lists and return, `pd_mark_name_folds`' folds), `bq_loop_cell_refusal`'s owner closure (a `CellId` in, the box's
   `NodeId` out), `wires_in`'s edge tuple, `fixed_cell`'s sender callback, `depth_refusal`'s count key and best
   entry and `pd_until_unstopped`'s seen set. The three made-node counters (`expand_queue`'s, `bq_pd_vfold_nodes`'
   and `bq_hv_tabw_nodes`' `next`) by hand: `n.index.succ()`'s largest, `next.succ()` after each, node 0 on an
   empty patch as before. Then the script: 5 runs (99 edits: `build_queue.rs` 61, `qsim.rs` 22, `queue_libs.rs`
   14, `symvals.rs` 2), the last, `--reverse`, clean with no edit; the hand edits beside the counters: the owner
   closure's cell compare and calls, the fold filter's compares and the identity map the bridges' removal left, and
   a borrow clippy names. `permanent` (on the files the step's diff edits, the seams excluded) renamed 5 bridges,
   each a node read as hvcc's parse key (`bq_rank`'s, `bq_inits`', `bq_hv_tabw_nodes`' and `expand_queue`'s
   fallback key, `expand_queue`'s nesting fallback; `.index()`, the base's number). Left `usize`: `QSim::cell_of`'s
   key (it holds `STK_OVF_NODE`, a key no node has), `pd_bind_serial`'s node (`plan.rs`, shared with the static
   schedule), `plain_host` and `sent` (into `QueuePlan` and `host::split_sent_host`), `region_switch_flag` (read by
   codegen), the `QueuePlan` lists `lower/build.rs` reads and the queue's node records, the GUI and table keys
   codegen reads, and `pd_load_name_folds`' records (`symvals.rs`); the bridges of `bounds.rs`, `t4.rs` and
   `rule_t.rs` are `CellId`'s. The sentinel grep on the family's files finds `STK_OVF_NODE` (kept out) and
   `pd_load_bind_serial`'s serials (a body text, no node); no sentinel reaches a typed declaration. The bridge
   lines (base / after): `build_queue.rs` 66 / 24, `qsim.rs` 35 / 23, `queue.rs` 2 / 0, `queue_libs.rs` 10 / 0,
   `symvals.rs` 18 / 17, the tests 0 / 5 (four tests compare a delay's origin with a numbered node). Measured: the
   diff check with the bridges erased on both sides 446 diff lines in 10 files, the declared types, the counters,
   the `Default` impl and the tests' node literals. The release irdiffs against the base in hvcc, libpd and pdlang
   mode `differing=0` (4,817, 6,333 and 6,293 comparisons), the error-text comparison 0 differing, 0 timeout and 0
   panicking (27,975, 27,975 and 1,434 compiles), `cargo test` the base's count (4,617 passed, 9 ignored), `cargo clippy --all-targets`
   and `cargo fmt --check` clean, no allow added.

   **Seam step 15f built** (the delay DSP walk, private to `lower/delay.rs`, with `sendrecv.rs`' chain positions):
   the walk's objects, the ends of its connection tuples `(from, outlet group, to)`, its outlet-group, in-degree,
   connection and box maps and sets, its chain order (`PdDspWalk::order`, so `pd_dsp_order` and `sendrecv.rs`' `pd_pos`
   take it whole) and the loop check's left, seen and picked nodes hold `NodeId`; so do the `canvas`, `path`, `rep`,
   `is_dsp` and `is_let` closures' node, `rep`'s result (a child box is `NodeId::in_canvas(parent, ordinal)`, the
   base's `parent * SUB_BASE + ordinal`) and `pd_moved_vars`' key (a `sig~` node; its value, a canvas id, stays
   `usize`, as `canvas`'s result and `path`'s list do). Left `usize`: the outlet group (an outlet number, or the
   `outlet~` node of a child box beside `usize::MAX`: a sort key, whose sentinel never enters `NodeId`; its node is
   `NodeId::new` where `Patch::outlet_ranks` is read), the walked connections' indices into `Patch::edges`, the
   box-order permutations, and the tests' literal node numbers (made `NodeId` at the call). First the six `name_of`
   closures, typed with one script round over the family's files (28 calls, all in `delay.rs`), then the declarations
   by hand (`delay.rs` 103 lines added and 148 removed after `cargo fmt`, one line of `sendrecv.rs`, two tests');
   `cargo check` was clean at the first build. `permanent` (on the files the diff edits, no seam excluded: none is left
   in them) renamed 4 bridges, each the group key's node (`.index()`, `NodeId::new`). Every map the walk keys by node
   is read by lookups, or the list built from it is sorted before use, so its iteration order, which the key type
   changes, reaches no output. No sentinel reaches a typed declaration: the group keys' `usize::MAX` stay in the
   group; `sendrecv.rs`' `first_of` (the smallest node number of a name, `usize::MAX` for none) is a sort key left
   `usize`; `hv_order.rs`' `before`, which `sendrecv.rs` calls, takes `NodeId` already and keeps its `usize::MAX` in
   a list position (that file needed no edit). The bridge lines (base / after): `lower/delay.rs` 48 / 0, `sendrecv.rs` 1 / 0, `delay/fanin_walk_tests.rs`
   2 / 0. Measured: the diff check with the bridges erased on both sides 441 diff lines in 3 files, the declared types,
   the box nodes' `in_canvas`, `canvas()` for the division and the tests' conversions. The release irdiffs against the
   base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,345 and 6,305 comparisons), the error-text comparison 0
   differing, 0 timeout and 0 panicking (27,993, 27,993 and 1,434 compiles), `cargo test` the base's count (4,619 passed, 9 ignored), `cargo
   clippy --all-targets` and `cargo fmt --check` clean, no allow added.

   **Seam step 15g built** (the nodes of the control plan's operations, from the static and timed simulators to
   codegen's `lower/rt.rs`): `CtlOp`'s six node fields (`LineRamp`, `LineJump`, `LineStop`, `PhasorFreq`,
   `PhasorPhase`, `SigSet`), `TAct::Sig`'s node, `Sim::lifted` with the sets that carry it (`observable_values`'
   second result, the schedule's prescan and the simulator build's parameter), the keys of `Sim::snap_k` and
   `Sim::pd_line_in`, and the `line_of` lookup of `group_shape` hold `NodeId`; codegen compares an operation's node
   with its target lists as it is. First the declarations by hand and two script runs (`--reverse`; 139 edits, each run
   clean in 3 rounds, no error untaken), then a borrow clippy names, by hand in two places. `permanent` (on the files
   the diff edits, the seams excluded) renamed 2 bridges, a node's number used as its file-order serial where
   `Patch::nesting` has none (`plan.rs`, `.index()`). `lifted` is only asked `contains`, `snap_k` and `pd_line_in` are
   only read by `get`, so the key type's hash reaches no output. No sentinel and no canvas id reaches a typed
   declaration: the bind serials (`pd_load_bind_serial`, `pd_run_bind_serial`) are sort numbers. Left `usize`, their
   other end outside these files: `line_block`'s node (the queue builder and a unit test call it), `ThrPlan::node`
   (`lower/resolve.rs`), the timed plan's `capped` list, `QueuePlan::sig_cells` (`rt.rs`' one bridge),
   `pd_bind_serial`'s node, `expand_values`' skip set, the host and GUI lists, `Sim::expr_args` and `Sim::pd_lines`
   (`ctlexpr.rs`, `pdctlline.rs`), the nodes `hash_atom` and `pd_makenote_method` give; and, no operation's node, the
   `,` / `;` message starts' pairs in `plan.rs` and `pd_no_bang_entry`'s result. The simulator's `cur`, `pending` and
   `next_dfs` are dispatch indices. The bridge lines (base / after): `lower/rt.rs` 14 / 1, `sim.rs` 15 / 4, `timed.rs`
   7 / 2, `pdline.rs` 8 / 1, `plan.rs` 18 / 15, `desugar.rs` 5 / 5, `desugar/sigscalar_tests.rs` 27 / 23,
   `desugar/filtstatic_tests.rs` 3 / 0, `sigctl_tests.rs` 1 / 1. Measured: the diff check with the bridges erased on
   both sides 645 diff lines in 15 files, the declared types, the shorthand fields and the tests' node literals.
   The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,353 and 6,313
   comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking (28,005, 28,005 and 1,434 compiles),
   `cargo test` the base's count (4,625 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check`
   clean, no allow added.

   **Seam step 15h built** (the control crate's cell maps, sets and walks of the timing bounds): the exclusive gate
   pairs (`exclusive_pairs`' gates, candidates and result, every `pairs` parameter from `build_queue.rs` to the rules,
   `BqUnknown::pairs`), the T4 walk's state (`T4Lit`'s, `T4V`'s and `T4Dec`'s cells, `T4St::env` and `pt`,
   `T4Walk::tracked`, the re-arm and gate witnesses) and Rule T's sets (`PathSets`, `TWalk::any` / `all`, the
   timestamp and sr cells, the cells `fresh` and `elapsed` hold) are `CellId`; so are the tests' maps and witnesses. A
   `line`'s cells are walked by `offset`, a cell's init is read by `index()`, and `qe_reads`' spans take a `CellId`
   base and compare numbers (`get()`), since a span's saturated end is no cell. First the declarations by a script and
   three rounds of the bridge script (220 edits), then by hand what the rounds left: the borrows clippy names, those
   loops and spans, the tests' helpers. `permanent` (on the files the diff edits, the seams excluded) had none left to
   rename. No sentinel reaches a typed declaration: `build_queue.rs`' `u32::MAX` are renamed locals and delay bounds.
   The maps are read by lookups, or sorted before use, so the key type reaches no output. Left `u32`: the interval maps
   of `range_walk` (`t0`, `global`, `stores`) with their builder in `rule_t.rs`, keyed by cell, whose other end is
   `range/tests.rs`; delay numbers, locals, the schedule count and the receivers' hashes, none a cell; the tests'
   literal cell lists. The bridge lines (base / after): `t4.rs` 29 / 0, `bounds.rs` 21 / 0, `rule_t.rs` 16 / 1,
   `range.rs` 6 / 4, `build_queue.rs` 24 / 23 (22 of them nodes, the other `QueuePlan::gui_first`, a cell codegen
   reads as `u32`), `strict_tests.rs` 1 / 1, `t4/t4_tests.rs` 0 / 0. Measured: the diff check with the bridges erased
   on both sides 1,194 diff lines in 6 files, the declared types, the cell loops and spans and the tests' cell literals.
   The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,371 and 6,331
   comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking (28,032, 28,032 and 1,434 compiles),
   `cargo test` the base's count (4,635 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check`
   clean, no allow added.

   **Seam step 15i built** (the rest of `QueuePlan`'s node lists, from the queue builder to codegen's `lower/build.rs`,
   `resolve.rs`, `rt.rs` and `eval/tabsig.rs`): the node of `sig_cells`, `line_cells`, `bp_cells`, `lop_cells`,
   `vcf_cells`, `biquad_cells`, `plain_host` and `tabsel_names`, and the `node` of the queue's records (`QHostLoad`,
   `QEnv`, `QSnap`, `QThr`, `QTabDone`, `QBang`), are `NodeId`; `gui_first` and the keys of `range_walk`'s interval maps
   (`t0`, `global`, `stores`, with their builder in `rule_t.rs`) are `CellId`. `QTabDone` and `QBang` no longer derive
   `Default`, which nothing called: `NodeId` has none. First the declarations by hand and six script runs
   (`--reverse`), then by hand what they left, the interval maps wholly so. `permanent` (on the files the diff edits,
   the seams excluded) renamed 16 bridges, all in tests: a helper's node number, `NodeId::new`. No sentinel reaches a
   typed declaration: the overflow cell's key is a `cell_of` key, the bind serials are sort numbers. The lists are
   sorted by node and cell, whose order is the number's, and the maps read by lookup, so the types reach no output. Left
   `usize`: `no_host_input` of `ControlPlan` and `QueuePlan`, which one function of `lower/build.rs` reads, with the host
   receiver lists that fill it; `recv_label`'s and `line_block`'s node; `ThrPlan::node`; the local slot helpers of
   `resolve.rs` and `tabsig.rs` and the node in `Signal::CFilt`; the simulator's `cell_of` keys. The bridge lines
   (base / after): `lower/build.rs` 24 / 5, `build_queue.rs` 23 / 9, `lower/resolve.rs` 17 / 13, `queue_init.rs` 7 / 0,
   `lower/eval/tabsig.rs` 8 / 7, `lower/rt.rs` 1 / 0, `range.rs` 4 / 0, `rule_t.rs` 1 / 0, `qsim.rs` 23 / 22, `plan.rs`
   15 / 14, `params.rs` 7 / 6, `desugar/sigscalar_tests.rs` 23 / 22, no test file above its base. Measured: the diff
   check with the bridges erased on both sides 1,033 diff lines in 27 files, the declared types, the shorthand fields
   and the tests' node and cell literals. The release irdiffs against the base in hvcc, libpd and pdlang mode
   `differing=0` (4,817, 6,501 and 6,461 comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking
   (28,227, 28,227 and 1,434 compiles), `cargo test` the base's count (4,650 passed, 9 ignored), `cargo clippy
   --all-targets` and `cargo fmt --check` clean, no allow added.

   **Seam step 15j built** (the last node numbers codegen reads from control's plans, and the `[else/receiver]` cells):
   `no_host_input` of `ControlPlan` and `QueuePlan` with the host receiver lists that fill it (`plain_host_recvs`,
   `plain_host_recvs_all`, `connected_plain_recvs`, `unexposed_recvs`, `SentSplit` and `split_sent_host`, the queue
   builder's `sent`, the static plan's `hostless`), `recv_label`'s and `line_block`'s node, `ThrPlan::node` and
   `lower/build.rs`' `warn_sent_without_host_input` hold `NodeId`; so do the key of `QSim::er_cells` and
   `QSim::er_learner`, and `er_cell_init` gives, `er_ping` and `er_learned` take a `CellId`. First the plans'
   declarations by hand and three script runs (`--reverse`), then by hand what they left; the receiver's cells wholly by
   hand. `permanent` (on the files the diff edits, the seams excluded) renamed 2 bridges: a creation name's bind serial
   (`elsereceiver.rs`, `.index()`) and a test's node number. A node number read back from a text (`recv_label`'s, a
   refusal's) is made a node with `NodeId::new`, 5 lines by hand. `recv_label`'s callers keep that reading: it names a
   GUI's generated receive by the GUI's box, not by the node it is given. No sentinel reaches a typed declaration: the
   load and run bind serials stay numbers. `er_cells` is read only by `get`, so the key type's hash reaches no output.
   Left `usize`: `HostLess::recv`, the static family's inert receives, declared in `msg.rs`, outside these files. The
   bridge lines (base / after): `lower/build.rs` 5 / 2, `build_queue.rs` 9 / 5, `elsereceiver.rs` 10 / 0, `host.rs`
   5 / 0, `pdline.rs` 1 / 0, `plan.rs` 14 / 9, `qsim.rs` 22 / 22, `timed.rs` 2 / 2, no test file above its base.
   Measured: the diff check with the bridges erased on both sides 430 diff lines in 13 files, the declared types, the
   conversions named above and the tests' node literals. The release irdiffs against the base in hvcc, libpd and pdlang
   mode `differing=0` (4,817, 6,577 and 6,537 comparisons), the error-text comparison 0 differing, 0 timeout and 0
   panicking (28,341, 28,341 and 1,434 compiles), `cargo test` the base's count (4,665 passed, 9 ignored), `cargo clippy
   --all-targets` and `cargo fmt --check` clean, no allow added.

   **Seam step 15k built** (the static plan's inert receives, the queue simulator's cell keys, the listed GUI boxes and
   the bind serial's node): `HostLess::recv`, the key of `QSim::cell_of` and the `BUSY` stacks of `bag.rs` and `poly.rs`
   hold `NodeId`; so do `GuiBox::node`, `HostOpts::add_gui_box`'s argument, the sets of listed boxes in `desugar.rs` and
   the node `dead_box_warnings` looks up (`lower/abi/hostgui.rs`), and `pd_bind_serial` takes one. The overflow cell,
   whose key in `cell_of` was a number no node has, is a field of its own, `QSim::ovf`, made at its first use as before,
   so no cell number moves; `GuiBox::node_id`, which only converted the field, is deleted. First the declarations by
   hand and five script runs (one of them `pd_bind_serial`'s, which left nothing), then by hand what the others left.
   `permanent` (on the files the diff edits, the seams excluded) renamed 1 bridge, in a test. No sentinel reaches a typed
   declaration: `pd_bind_serial`'s callers pass nodes they hold, and the serial it gives, or reads from a generated
   receive's body, stays a number, looked up as a node only when it fits one. `cell_of` is iterated in three places,
   none of which lets the order through (a set, a minimum, and a search whose map is seeded at random in every run), so
   the key's hash reaches no output. Left `usize` in these files: `expand_values`' skip set, the static plan's sequence
   origins (`plan.rs`), `region_switch_flag`'s result, `pd_makenote_method`'s and `pd_no_bang_entry`'s node,
   `hash_atom`'s, `pd_array_random_boxes`' list; left `u32`, the cells of `QueuePlan::mtabs`, `LSlot::Cell`, the
   `timer` units and a GUI's display entry. The bridge lines (base / after), function references counted: `qsim.rs` 22 /
   9, `hostgui.rs` 9 / 5, `plan.rs` 9 / 4, `build_queue.rs` 5 / 1, `desugar.rs` 5 / 1, `sim.rs` 4 / 3, `bag.rs` 3 / 0,
   `poly.rs` 3 / 0, `msg.rs` 2 / 2, `lower/abi/hostgui.rs` 2 / 0, `elseformat.rs` 1 / 0, no test file above its base.
   Measured: the diff check with the bridges erased on both sides 431 diff lines in 13 files, the declared types, the
   overflow cell's field, `node_id`'s callers, `pd_bind_serial`'s body and the tests' node literals. The
   release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,695 and 6,655 comparisons),
   the error-text comparison 0 differing, 0 timeout and 0 panicking (28,527, 28,527 and 1,434 compiles), `cargo test`
   the base's count (4,677 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt --check` clean, no allow
   added.

   **Seam step 15l built** (the nodes and cells of the queue simulator's folds, with the posts both simulators share):
   the box a bang has no method for (`pd_no_bang_box_q`, `Sim::pd_no_bang_entry`), `pd_makenote_method`'s box and the
   simulators' lists of the boxes already posted for hold `NodeId`; so do the load-time name records
   (`pd_load_name_folds`' walk, records and per-box counts) and the switches of `pd_value_folds`. `QSim::fold_cells`,
   the interval fold (`RQ::Cell`, `Fx::Writes`, the write memo's key, the fixed-cell memo and the cell parameters of
   `Res`) and `QSim::fixed_cell` hold `CellId`, a cell after another through `offset`. All by hand. `fixed_cell`, which
   compared a box's cell with `c - 1` guarded by `c > 0`, computes the cell before `c` once, `None` for cell 0. No
   sentinel reaches a typed declaration: the cell of an array box without cells (`u32::MAX`) is a `CellId` that no
   statement names, so the interval fold never sees it. The records' nodes are sorted before use, and the maps keyed by
   the new types are only looked up, or merged by a sum or a maximum per key, so a key's hash reaches no output.
   `MemoKey` keeps its `u32`: it holds a local or a cell, told apart by its first field. The bridge
   lines (base / after): `symvals.rs` 17 / 0, `qsim.rs` 9 / 8, `qrange.rs` 6 / 0, `sim.rs` 3 / 1, `msg.rs` 2 / 0.
   Measured: the diff check with the bridges erased on both sides 341 diff lines in 5 files, the
   declared types, `fixed_cell`'s compare, `offset` for `+ 1` and the conversions the types make needless.
   The release irdiffs against the base in hvcc, libpd and pdlang mode `differing=0` (4,817, 6,787
   and 6,747 comparisons), the error-text comparison 0 differing, 0 timeout and 0 panicking (28,671, 28,671 and 1,434
   compiles), `cargo test` the base's count (4,688 passed, 9 ignored), `cargo clippy --all-targets` and `cargo fmt
   --check` clean, no allow added.

   **Seam step 15m built** (the node in codegen's signal and delay plans, and control's side tables of nodes): the node
   of `Signal::CFilt` and `Signal::Fexpr`, the slot lookups of `tabosc4~` and `tabplay~`, the reader `hv_tabw_table`
   remembers, `DelayRt::readers`' node and `DelayRt::gates` hold `NodeId`; so do `region_switch_flag`'s result,
   `pd_sendtab_sender`'s and `pd_mtab_send_key`'s argument, the box lists of `random_boxes` and
   `pd_array_random_boxes`, the keys of `Sim::expr_args` and `Sim::pd_lines`, `TimedPlan::capped` with the two maps that
   fill it, `expand_values`' skip set, the visited set of a text sequence's re-entry walk (`text.rs`) and the static
   plan's sequence origins (`plan.rs`). No sentinel reaches a typed declaration, and the flag `region_switch_flag` parses
   is a number the compiler wrote in the box's body itself. The capped delays, the box lists and the sequence origins
   are ordered by `NodeId`, which orders as its number; the maps and sets hashed by the new type are only looked up, so a
   key's hash reaches no output. The key `pd_mtab_send_key` makes prints the number, so its text is the same. Left
   `usize` in these files: the file position the box lists sort by (a rank, a node's number only when the box is in no
   sub-patch), the node number `params.rs` reads from a refusal's text and `hash_atom`'s; left `u32`, the cells of
   `QueuePlan::mtabs`, `LSlot::Cell` and the `timer` units. Two reads in `lower/eval.rs` still take a memo key's node
   through `index()` and back. The bridge lines (base / after): `lower/resolve.rs` 13 / 0, `lower/eval.rs` 10 / 2,
   `qsim.rs` 8 / 7, `lower/abi.rs` 7 / 0, `tabsig.rs` 7 / 0, `params.rs` 6 / 3, `plan.rs` 4 / 0, `ctlexpr.rs`,
   `pdctlline.rs` and `prims.rs` 3 / 0 each, `lower/build.rs`, `unit/region.rs` and `timed.rs` 2 / 0 each, `sigexpr.rs`,
   `build_queue.rs`, `desugar.rs` and `text.rs` 1 / 0 each, `sim.rs` 1 / 1.
   Measured: the diff check with the bridges erased on both sides 370 diff lines in 18 files, the declared types, the
   conversions named above and the tests' node literals. The release irdiffs against the base in hvcc, libpd and pdlang
   mode `differing=0` (4,817, 6,825 and 6,785 comparisons), the error-text comparison 0 differing, 0 timeout and 0
   panicking (28,761, 28,761 and 1,434 compiles), `cargo test` the base's count (4,695 passed, 9 ignored), `cargo clippy
   --all-targets` and `cargo fmt --check` clean, no allow added.

   The seams left for step 15, crate-wide (`git grep -c 'from_untyped\b\|\.untyped()'` over `crates/` and `src/`, every
   newtype's bridges, those passed as a function too): 143 lines in 45 files, 25 of them in 9 non-test files; 205 in 59
   before step 15m, 232 in 62 before step 15l, 276 in 69 before step 15k. By the narrower pattern
   `from_untyped(\|\.untyped()`, which misses a bridge passed as a function, the earlier counts: 299 before step 15j, 353
   before step 15i, 420 before step 15h, 466 before step 15g, 517 before step 15f, 579 before step 15e, 625 before step
   15d, 638 before step 15c, 652 before step 15b, 666 before step 15a, 777 in 94 before step 6a. By crate the control
   crate 123, codegen 11, the front end 8 (`ids.rs` and its tests, the bridge pair's own), the root crate 1, the driver
   none. The largest: `desugar/sigscalar_tests.rs` 22, `binop_var_tests.rs` 9, `clip_main_tests.rs` 8,
   `desugar/lopset_tests.rs` 7, `qsim.rs` 7. The non-test families they meet: `QueuePlan::mtabs`' cells, the queue's
   `LSlot::Cell` and `timer` units, the display cells of `hostgui.rs` and `vu.rs` with the queue's `gui_of_cell`
   (`queue_gen.rs`), the node numbers read from a refusal's text (`params.rs`) or carried by `hash_atom` (`sim.rs`), two
   memo keys' nodes in `lower/eval.rs`, and the types' own definitions (`ids.rs`, `queue/cell.rs`); the other 118 lines
   are the tests' own integers. None is in `lower/build.rs`, which passes `QueuePlan::mtabs`' cells on as `u32`.

- **Step 15, the end**: the `untyped` bridge pairs are deleted from `ids.rs` and `queue.rs`; the build proves that no
   seam is left. The census run again: every declaration it reads as a node, inlet, outlet or cell carries the newtype,
   and each `index()` left is a `Vec` index or a documented difference (2.4). `docs/ARCHITECTURE.md`'s O16 row is
   marked done. Size: small. Beside: anything.

Steps 1-4 can each go in a period beside other work on disjoint files; step 5 needs a period of its own; steps 6-14
can run two at a time when their families and the functions they export are disjoint (a control family beside a
codegen one).
