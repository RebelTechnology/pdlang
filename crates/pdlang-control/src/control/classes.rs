//! Class checks: hvcc's own rejections, signal sub-patches and the no-silent-drop rule.

use super::{
    bng_names_empty, cerr, expr_box_in, float_obj_value, is_expr_obj, is_null_object,
    is_pd_array_box, is_pd_value_box, is_recv_obj, is_table_obj, table_defs, table_resolves,
    tgl_names_empty, warn, Arg, Edge, Node, NodeKind, Patch, Warning, PD_VCOMMON,
};
use pdlang_front::compat::{ClassModel, ExprDialect, GraphRules, OrderRules, RefusalText};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "inert_tests.rs"]
mod inert_tests;

#[cfg(test)]
#[path = "sigsub_pd_msg_tests.rs"]
mod sigsub_pd_msg_tests;

#[cfg(test)]
#[path = "pcrarg_tests.rs"]
mod pcrarg_tests;

#[cfg(test)]
#[path = "hvsymarg_tests.rs"]
mod hvsymarg_tests;

#[cfg(test)]
#[path = "gentext_tests.rs"]
mod gentext_tests;

/// The marker of a diagnostic for a shape hvcc rejects at generation too
/// (pd2hv / the hvcc stage), so pdlang's refusal is hvcc's own verdict.
pub const HVCC_REJECTS: &str = "hvcc rejects it too";

/// A signal sub-patch with no signal object (; hvcc's `HeavyGraph.does_process_signal`).
pub(crate) const SIGSUB_ZERO_REFUSAL: &str =
    "this sub-patch holds no signal object (e.g. an `inlet~` wired \
     straight to an `outlet~`): hvcc leaves such a sub-graph out of the signal order \
     and its outlet~ delivers hvcc's zero buffer; pdlang does not \
     lower that silence";
/// An `outlet~` with nothing connected inside, read by the parent.
pub(crate) const SIGSUB_EMPTY_OUTLET_REFUSAL: &str =
    "this sub-patch `outlet~` has no signal connection \
     inside its sub-patch: hvcc's parent reads its zero buffer there; pdlang does not lower that \
     silence";
/// A message through a kept signal let.
pub(crate) const SIGSUB_MESSAGE_REFUSAL: &str =
    "a message through a signal sub-patch's `inlet~` / \
     `outlet~` is not lowered (only its signal connections are)";
/// libpd / pdlang mode: a message source that may send a float or another message into a signal sub-patch
/// inlet whose `inlet~` right outlet is connected (`pdparse::pd_sig_let_messages` rewrites the other shapes).
pub(crate) const SIGSUB_PD_MIXED_MESSAGE_REFUSAL: &str =
    "under -fcompat=libpd or pdlang, a source that may send a float (the inlet's constant) or another message \
     (out of the `inlet~`'s right outlet) into this signal inlet, whose right outlet is connected, is not lowered: \
     which of the two each message is is not known at compile time";
/// A connection into an `inlet~` object from inside its own sub-patch.
pub(crate) const SIGSUB_INNER_INLET_REFUSAL: &str =
    "a connection into an `inlet~` object from inside its \
     own sub-patch is not lowered";

/// The signal classes whose result depends on the ORDER signal objects run in (a
/// shared delay line, signal send / receive / throw / catch, a table read or written by signal):
/// hvcc runs a sub-graph at its own place in its parent's signal order, which S5 does
/// not model, so one inside a signal sub-patch is refused.
const SIGSUB_ORDER_CLASSES: &[&str] = &[
    "delwrite~",
    "delread~",
    "delread4~",
    "vd~",
    "s~",
    "send~",
    "r~",
    "receive~",
    "throw~",
    "catch~",
    "tabwrite~",
    "tabread~",
    "tabread4~",
    "tabosc4~",
    "tabplay~",
    "tabreceive~",
    "tabsend~",
];

/// The delay-line classes of [`SIGSUB_ORDER_CLASSES`] that ARE lowered inside a
/// signal sub-patch: `lower` emits their reads and writes in hvcc's per-graph signal order
/// (`lower::DelayPlan`) or refuses the shape with its cause.
pub const SIGSUB_DELAY_CLASSES: &[&str] = &["delwrite~", "delread~", "delread4~", "vd~"];

/// The signal send / receive classes of [`SIGSUB_ORDER_CLASSES`] that ARE
/// lowered inside a signal sub-patch: `lower::SendRecvPlan` resolves each `r~` with hvcc's per-graph order of
/// `__varread~f` against `__varwrite~f` or refuses the shape with its cause.
pub const SIGSUB_SENDRECV_CLASSES: &[&str] = &["s~", "send~", "r~", "receive~"];

/// libpd / pdlang mode: the table classes the lowering orders itself, so they need no signal order of hvcc's inside a
/// signal sub-patch. Pd runs a plain sub-patch as one box of its parent's sort, at the place of its `#N canvas` line,
/// and the nested DSP order (`lower::delay::pd_dsp_order_tab`) models that; measured on libpd, with the writer or the
/// reader in the sub-patch, in both creation orders (`docs/DESIGN-block-unit.md`, "BT5b3 Design").
/// - `tabwrite~`, `tabread~`, `tabread4~`: the lowering (`lower::eval::tabsig`, `tabw_writer`) checks the order of a
///   table's one writer against its readers in that sorted chain and names every shape it cannot produce.
/// - `tabreceive~`: the lowering places it against the `tabsend~` of its table by Pd's DSP sort (`tabsend_runs_first`)
///   and names every shape it cannot order (`pd_tabrecv`).
/// - `tabsend~` in the canvas of a reblocking `block~` (a block size above 64: a region of `lower/unit/region.rs`) or in
///   a plain sub-patch below one ([`in_reblocked_canvas`]): the lowering orders it by the region's DSP sort
///   (`pd_tabsend`). In a plain sub-patch of the root, with no `block~` / `switch~` up to the root
///   ([`in_root_dsp_chain`]), `pd_tabsend` orders it against its table's `tabreceive~` by the nested DSP order, as a
///   root `tabsend~`: measured on libpd, one and two plain sub-patches down, the receiver created before the sub-patch
///   and after it. In a canvas below one tick (`block~ N`, `N` a power of two below 64, [`in_sub_tick_canvas`]) the
///   lowering stores the canvas's last run of each tick through a window unit (`lower/unit/subtab.rs`), ordered as a
///   sender of its owner's canvas, and names the shapes it does not build (`region::check_sub_tick`). Elsewhere in a
///   signal sub-patch (a `switch~` canvas, a `block~ 64`) it keeps the refusal.
/// - `throw~` / `catch~`: a `catch~` reads its throws' current or previous block by Pd's DSP sort
///   (`lower::SendRecvPlan::pd_reads`), or that read names why the sort cannot decide it.
/// - `tabosc4~` / `tabplay~` read a table that, with no `tabwrite~` / `tabsend~` in the patch, only changes on the
///   control side between DSP ticks, so where they run in the sort cannot change what they read. With a signal table
///   writer in the patch they keep the refusal.
fn pd_ordered_tab_class(patch: &Patch, n: &Node) -> bool {
    let reblocked = in_reblocked_canvas(patch, n.index.untyped() / crate::pdparse::SUB_BASE);
    let sig_table_writer = patch
        .nodes
        .iter()
        .any(|m| m.kind == NodeKind::Object && matches!(m.name.as_str(), "tabwrite~" | "tabsend~"));
    patch.compat.rules().order_rules() == OrderRules::Pd
        && (matches!(
            n.name.as_str(),
            "tabwrite~" | "tabread~" | "tabread4~" | "tabreceive~" | "throw~" | "catch~"
        ) || (n.name == "tabsend~"
            && (reblocked
                || in_root_dsp_chain(patch, n.index.untyped() / crate::pdparse::SUB_BASE)
                || in_sub_tick_canvas(patch, n.index.untyped() / crate::pdparse::SUB_BASE)))
            || (matches!(n.name.as_str(), "tabosc4~" | "tabplay~") && !sig_table_writer))
}

/// Is canvas `c` run below one tick: the nearest canvas from `c` up its owner chain that holds a `block~` or `switch~`
/// holds one `block~ N` alone, `N` a power of two below 64 with no overlap, resampling or offset? The owner chain must be
/// recorded up to that canvas.
fn in_sub_tick_canvas(patch: &Patch, mut c: usize) -> bool {
    let canvas = |i: usize| i / crate::pdparse::SUB_BASE;
    for _ in 0..64 {
        if c == 0 {
            return false;
        }
        let blocks: Vec<&Node> = patch
            .nodes
            .iter()
            .filter(|b| {
                b.kind == NodeKind::Object
                    && matches!(b.name.as_str(), "block~" | "switch~")
                    && canvas(b.index.untyped()) == c
            })
            .collect();
        if let [b] = blocks.as_slice() {
            let num = |i: usize| match b.args.get(i) {
                None => Some(0.0),
                Some(crate::pdparse::Arg::Num(v)) => Some(*v),
                Some(_) => None,
            };
            let (Some(size), Some(o), Some(u), Some(off)) = (num(0), num(1), num(2), num(3)) else {
                return false;
            };
            return b.name == "block~"
                && b.args.len() <= 4
                && size.fract() == 0.0
                && (1.0..64.0).contains(&size)
                && (size as u64).is_power_of_two()
                && (o == 0.0 || o == 1.0)
                && (u == 0.0 || u == 1.0)
                && off == 0.0;
        }
        if !blocks.is_empty() {
            return false;
        }
        match patch.canvases.get(&c) {
            Some((parent, _)) if *parent != c => c = *parent,
            _ => return false,
        }
    }
    false
}

/// Does canvas `c` run in the root's DSP chain: no canvas from `c` up its owner chain to the root holds a `block~` or a
/// `switch~`? Pd then runs each plain sub-patch on the way as one box of its parent's sort, at the root's 64 samples.
/// The owner chain must be recorded all the way to the root.
fn in_root_dsp_chain(patch: &Patch, mut c: usize) -> bool {
    let canvas = |i: usize| i / crate::pdparse::SUB_BASE;
    for _ in 0..64 {
        if c == 0 {
            return true;
        }
        if patch.nodes.iter().any(|b| {
            b.kind == NodeKind::Object
                && matches!(b.name.as_str(), "block~" | "switch~")
                && canvas(b.index.untyped()) == c
        }) {
            return false;
        }
        match patch.canvases.get(&c) {
            Some((parent, _)) if *parent != c => c = *parent,
            _ => return false,
        }
    }
    false
}

/// hvcc mode: the table classes the lowering orders itself inside a signal sub-patch. hvcc runs a sub-graph
/// contiguously at its own place in its parent's signal order, and `lower::hv_order::HvGraphs::before` answers that
/// order across nested graphs, as for the delay family: the one `tabwrite~` of a table is placed against each of its
/// readers by it (`lower::eval::tabsig::hv_tabw_table`), which names every shape it cannot order; a reader of a table
/// no signal object writes reads the same points wherever it runs. `throw~` / `catch~` are hvcc's signal send and
/// receive under another name prefix (`PdSendObject`, `PdReceiveObject`), ordered as `s~` / `r~` are
/// (`lower::SendRecvPlan`'s per-graph rules), which name every shape they cannot order.
fn hv_ordered_tab_class(patch: &Patch, n: &Node) -> bool {
    patch.compat.rules().order_rules() == OrderRules::Hvcc
        && matches!(
            n.name.as_str(),
            "tabwrite~" | "tabread~" | "tabread4~" | "throw~" | "catch~"
        )
}

/// Does canvas `c` run at a reblocked size: the nearest canvas from `c` up its owner chain that holds a `block~` or a
/// `switch~` holds a `block~` whose first argument is above 64 (a region of `lower/unit/region.rs`)? A plain sub-patch
/// between that canvas and `c` runs as one box of its parent's DSP chain, so it shares the region's block. The owner
/// chain must be recorded all the way to that canvas; the root canvas holds no region.
fn in_reblocked_canvas(patch: &Patch, mut c: usize) -> bool {
    let canvas = |i: usize| i / crate::pdparse::SUB_BASE;
    for _ in 0..64 {
        if c == 0 {
            return false;
        }
        let mut blocks = patch.nodes.iter().filter(|b| {
            b.kind == NodeKind::Object
                && matches!(b.name.as_str(), "block~" | "switch~")
                && canvas(b.index.untyped()) == c
        });
        if let Some(b) = blocks.next() {
            return b.name == "block~" && matches!(b.args.first(), Some(Arg::Num(v)) if *v > 64.0);
        }
        match patch.canvases.get(&c) {
            Some((parent, _)) if *parent != c => c = *parent,
            _ => return false,
        }
    }
    false
}

/// The Pd spelling of an S5 kept let (for diagnostics).
fn sig_let_pd_name(name: &str) -> &'static str {
    if name == crate::pdparse::SIG_LET_IN {
        "inlet~"
    } else {
        "outlet~"
    }
}

/// Refuse, with its cause, every signal sub-patch shape the S5
/// flattening keeps but pdlang does not lower. A patch with no S5 let (every patch the historical
/// front end parses) returns `Ok` at once, so no earlier diagnostic moves.
pub fn check_sig_subpatch(patch: &Patch) -> Result<(), Diag> {
    use crate::pdparse::{is_sig_let, SIG_LET_IN, SIG_LET_INNER_INLET, SIG_LET_OUT, SIG_LET_ZERO};
    if !patch.nodes.iter().any(|n| is_sig_let(&n.name)) {
        return Ok(());
    }
    let lerr = |n: &Node, what: &str| -> Diag {
        diag!(
            "control: `{}` (node {}, in a sub-patch): {}",
            sig_let_pd_name(&n.name),
            n.index,
            what
        )
        .at_node(n.index, sig_let_pd_name(&n.name))
    };
    let node = |i: usize| patch.node(NodeId::from_untyped(i));
    // A source / destination that carries a SIGNAL on this outlet / inlet of a let edge: a `~`
    // object other than the signal -> control classes (their outlets are messages), or a kept let.
    let sig_src = |i: usize, o: OutletIdx| -> bool {
        match node(i) {
            Some(s) if s.name == SIG_LET_IN || s.name == SIG_LET_OUT => o == OutletIdx::new(0),
            Some(s) => {
                s.kind == NodeKind::Object
                    && s.name.ends_with('~')
                    && !crate::pdparse::is_sigctl_class(&s.name)
                    && s.name != "env~"
            }
            None => false,
        }
    };
    let sig_dst = |i: usize| -> bool {
        node(i)
            .map(|d| d.kind == NodeKind::Object && (d.name.ends_with('~') || is_sig_let(&d.name)))
            .unwrap_or(false)
    };
    for n in patch.nodes.iter().filter(|n| is_sig_let(&n.name)) {
        let outs: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| e.src_node == n.index)
            .collect();
        let ins: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index)
            .collect();
        if n.name == SIG_LET_ZERO && !outs.is_empty() {
            return Err(lerr(n, SIGSUB_ZERO_REFUSAL).code(Code::HvccGraph));
        }
        // libpd / pdlang mode: the front end rewrote every message into an `inlet~` Pd's way
        // (`pdparse::pd_sig_let_messages`); one left is a source that may send a float or another message.
        if patch.compat.rules().graph_rules() == GraphRules::Pd
            && n.name == SIG_LET_IN
            && ins
                .iter()
                .any(|e| !sig_src(e.src_node.untyped(), e.src_outlet))
        {
            return Err(lerr(n, SIGSUB_PD_MIXED_MESSAGE_REFUSAL));
        }
        if ins.iter().any(|e| e.dst_inlet == SIG_LET_INNER_INLET) {
            return Err(lerr(n, SIGSUB_INNER_INLET_REFUSAL));
        }
        if ins
            .iter()
            .any(|e| !sig_src(e.src_node.untyped(), e.src_outlet))
            || outs
                .iter()
                .any(|e| e.src_outlet != OutletIdx::new(0) || !sig_dst(e.dst_node.untyped()))
        {
            return Err(lerr(n, SIGSUB_MESSAGE_REFUSAL).code(Code::MessageIntoSignal));
        }
        // An `outlet~` with nothing connected inside: Pd's parent reads zeros there (the lowering's constant 0).
        if n.name == SIG_LET_OUT
            && ins.is_empty()
            && !outs.is_empty()
            && patch.compat.rules().graph_rules() == GraphRules::Hvcc
        {
            return Err(lerr(n, SIGSUB_EMPTY_OUTLET_REFUSAL).code(Code::HvccGraph));
        }
    }
    let inside = |n: &Node| {
        patch
            .nesting
            .get(&n.index)
            .map(|d| d.0 > 1)
            .unwrap_or(false)
    };
    if let Some(n) = patch.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && inside(n)
            && SIGSUB_ORDER_CLASSES.contains(&n.name.as_str())
            && !SIGSUB_DELAY_CLASSES.contains(&n.name.as_str())
            && !SIGSUB_SENDRECV_CLASSES.contains(&n.name.as_str())
            && !pd_ordered_tab_class(patch, n)
            && !hv_ordered_tab_class(patch, n)
    }) {
        if patch.compat.rules().graph_rules() == GraphRules::Pd {
            return Err(cerr(
                n,
                "inside a signal sub-patch, under -fcompat=libpd or pdlang: its place in Pd's DSP sort against the \
                 patch's signal table writers (`tabwrite~` / `tabsend~`) is not modelled for this class",
            ));
        }
        // hvcc's `HeavyGraph.order_signal_objects`.
        return Err(cerr::<Diag>(
            n,
            "inside a signal sub-patch: hvcc runs a sub-graph at its own place in its parent's signal \
             order, which pdlang does not model for this order-dependent class",
        )
        .code(Code::HvccGraph));
    }
    // Several `dac~` (also inside sub-patches) are summed in hvcc's order by
    // `lower::hv_dac_order` (refused there when the order is not proven).
    Ok(())
}

/// Shapes hvcc rejects at generation that no earlier pdlang check names
/// (hvcc's expect-error vectors test_top_level_lets, test_extern_names_capitals):
/// - a top-level `inlet~` / `outlet~` (PdGraph.validate_configuration, `is_root`:
///   ERROR_NO_TOPLEVEL_SIGNAL_LETS, "Top-level graphs may not contain inlet~ or
///   outlet~ objects. Use adc~ and dac~.");
/// - two extern receivers of one kind (`r <name> @hv_param` = input parameter,
///   `@hv_event` = input event) whose names differ only in case
///   (compiler.py `check_extern_name_conflicts`: `v[0].upper() == u[0].upper()`).
pub(crate) fn check_hvcc_rejects(patch: &Patch) -> Result<(), Diag> {
    /// The pd modes' words for a top-level `inlet~` / `outlet~`.
    const TOPLEVEL_LETS_REFUSAL_PD: &str =
        "an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds or \
         reads it (the patch's audio goes through `adc~` and `dac~`)";
    for n in &patch.nodes {
        // A ROOT-canvas let also when the file is flattened (its nodes carry
        // nesting depth 1); a sub-patch let is kept under its internal `@let` class.
        if n.kind == NodeKind::Object
            && (n.name == "inlet~" || n.name == "outlet~")
            && patch
                .nesting
                .get(&n.index)
                .map(|d| d.0 <= 1)
                .unwrap_or(true)
        {
            let why = match patch.compat.rules().refusal_text() {
                RefusalText::Hvcc => format!(
                    "top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and \
                     dac~): {} (ERROR_NO_TOPLEVEL_SIGNAL_LETS)",
                    HVCC_REJECTS
                ),
                RefusalText::PdMode => TOPLEVEL_LETS_REFUSAL_PD.to_string(),
            };
            return Err(cerr::<Diag>(n, &why).code(Code::ToplevelLets));
        }
    }
    for (tag, kind) in [
        ("@hv_param", "input parameter"),
        ("@hv_event", "input event"),
    ] {
        // hvcc sorts the list by name (`list.sort(key=lambda x: x[0])`) and reports
        // the first pair (i < j) whose upper-cased names are equal.
        let mut names: Vec<String> = patch
            .nodes
            .iter()
            .filter(|n| is_recv_obj(n))
            .filter(|n| matches!(n.args.get(1), Some(Arg::Sym(s)) if s == tag))
            .filter_map(|n| match n.args.first() {
                Some(Arg::Sym(s)) => Some(s.clone()),
                _ => None,
            })
            .collect();
        names.sort();
        names.dedup();
        for i in 0..names.len() {
            for j in i + 1..names.len() {
                if names[i].to_uppercase() == names[j].to_uppercase() {
                    return Err(diag!(
                        "control: conflicting {} names `{}` and `{}` (extern names become \
                         capitalised enums; capital letters may not be the only difference): {}",
                        kind,
                        names[i],
                        names[j],
                        HVCC_REJECTS
                    )
                    .code(Code::HostParameter));
                }
            }
        }
    }
    Ok(())
}

// ---- no box is dropped silently ----------------
//
// hvcc resolves EVERY `#X obj` box (PdParser.graph_from_file): a user abstraction, then
// `libs/pd_converted`, `libs/heavy_converted`, `libs/pd`, `libs/heavy`, `libs/else`,
// `libs/cyclone`, `libs/<sub>/`, then `__PD_CLASSES` (+ the PdBinopObject spellings),
// then a float literal; anything else is `ERROR_UNKNOWN_OBJECT` ("Don't know how to
// parse object ..."), connected or not. pdlang lowers only what its signal walk
// (from `dac~`) and its control plan reach, so an unconnected box of a class it does
// not lower would vanish (hvcc's test-loadbang would print a WRONG trace that way).

/// The refusal of a pd-mode `vsnapshot~` the run-time queue does not lower: it reads the signal of its one inlet, so it
/// needs a signal edge into inlet 0 (without one, a message into it would set the inlet's scalar, the signal it
/// reads, which is not modelled) and no edge into another inlet.
pub(crate) const VSNAP_SHAPE_REFUSAL: &str = "`vsnapshot~` is lowered only with a signal connected to its one inlet (with none, \
     a float or a bang into it reads the inlet's scalar, which pdlang does not model), and no edge into another inlet";

/// The refusal of a pd-mode `print~` the run-time queue does not lower: it posts when a message reaches its one inlet
/// (a signal reaches the same inlet and is what it posts), so it needs an edge into it and none into another inlet.
pub(crate) const PRINT_SHAPE_REFUSAL: &str =
    "`print~` is lowered only with a connection into its one inlet (a message to arm it, a \
     signal to print); one with none posts nothing, and an edge into another inlet is not Pd's";

/// The refusal of a `print~` whose creation argument Pd refuses.
pub(crate) const PRINT_ARG_REFUSAL: &str =
    "`print~` takes a label symbol (or 0, for none): Pd refuses to create it with any other \
     float, so the box is no object";

/// The refusal of a `print~` whose label holds a `$`: Pd resolves `$0` / `$N` in a creation argument (a `$0` is a
/// nonzero float, which makes Pd refuse the box), and the label here is the text as written.
pub(crate) const PRINT_DOLLAR_REFUSAL: &str =
    "a `print~` label with a `$` is not supported (Pd resolves `$0` / `$N` in the creation \
     argument; the label here is the text as written)";

/// The refusal of a `print~` whose label does not fit the text buffer it is lowered with.
pub(crate) const PRINT_LABEL_REFUSAL: &str =
    "a `print~` label of more than 64 bytes is not supported (the module posts its block \
     from a text buffer sized from the label)";

/// The class marker of the not-lowered diagnostic.
pub const B50_NOT_LOWERED: &str = "is not lowered by pdlang";

/// pdlang's signal classes (the `lower::resolve_edge` arms + its sinks).
pub(super) const LOWERED_SIGNAL: &[&str] = &[
    "osc~",
    "phasor~",
    "line~",
    "sig~",
    // The signal -> control objects (timed path).
    "snapshot~",
    "threshold~",
    "*~",
    "+~",
    "-~",
    "/~",
    "max~",
    "min~",
    // The vanilla signal binop `pow~` (lower's `Signal::Pow`, libm `powf`).
    "pow~",
    // hvcc-mode `expr~` (lower::sigexpr); refused in the pd modes.
    "expr~",
    "clip~",
    "wrap~",
    "lop~",
    "hip~",
    "noise~",
    "bp~",
    "abs~",
    "exp~",
    "q8_sqrt~",
    "mtof~",
    "dbtopow~",
    "dbtorms~",
    "ftom~",
    "powtodb~",
    "rmstodb~",
    "samphold~",
    "cos~",
    "sqrt~",
    // The reciprocal-sqrt kernels (lower's `RSqrtRaw` / `RSqrtPos` / `RSqrtPd`).
    "rsqrt~",
    "q8_rsqrt~",
    "rpole~",
    "rzero~",
    "rzero_rev~",
    "biquad~",
    "cpole~",
    "czero~",
    "czero_rev~",
    // libs/pd/vcf~.pd (lower's `vcf~` composite).
    "vcf~",
    "r~",
    "receive~",
    "catch~",
    "delread~",
    "vd~",
    "delread4~",
    "dac~",
    "delwrite~",
    "throw~",
    "s~",
    "send~",
];

/// Is `class` a C external the lowering builds, a unit or a control class or both: one that has an instance in the externals runtime?
/// That is a class with a descriptor, built in or loaded from `--ext-path`, whose kind the lowering builds
/// ([`super::ext::ExtKind`], derived from the lets).
pub fn is_lowered_external(class: &str) -> bool {
    super::ext::is_ext_unit(class) || super::ext::is_ext_control(class)
}

/// A class pdlang lowers whose every outlet carries a SIGNAL (a [`LOWERED_SIGNAL`] class
/// other than the sinks and the signal -> control objects `snapshot~` / `threshold~` / `env~`).
pub fn is_signal_only_outlet_class(c: &str) -> bool {
    LOWERED_SIGNAL.contains(&c)
        && !matches!(
            c,
            "snapshot~" | "threshold~" | "env~" | "dac~" | "delwrite~" | "throw~" | "s~" | "send~"
        )
}

/// pdlang's control classes (static schedule, timed table, run-time queue, value
/// expansion, binops / unops). `bng` / `tgl` only without a send / receive name.
pub(super) const LOWERED_CONTROL: &[&str] = &[
    "loadbang",
    "t",
    "trigger",
    "del",
    "delay",
    "bng",
    "print",
    "s",
    "send",
    "r",
    "receive",
    "+",
    "-",
    "*",
    "/",
    "div",
    "mod",
    "%",
    "<<",
    ">>",
    "&",
    "|",
    "==",
    "!=",
    "&&",
    "||",
    "<",
    "<=",
    ">",
    ">=",
    "max",
    "min",
    "pow",
    "atan2",
    // Control `expr` (ctlexpr.rs).
    "expr",
    "abs",
    "sin",
    "cos",
    "tan",
    "atan",
    "exp",
    "log",
    "sqrt",
    "wrap",
    "@hv_obj log2",
    "@hv_obj log10",
    "bang",
    "b",
    "f",
    "float",
    "symbol",
    "i",
    "int",
    "change",
    "moses",
    "sel",
    "select",
    "route",
    "spigot",
    "swap",
    "pack",
    "unpack",
    "clip",
    "mtof",
    "ftom",
    "dbtopow",
    "dbtorms",
    "powtodb",
    "rmstodb",
    "list",
    "until",
    "stripnote",
    "random",
    "makenote",
    "pipe",
    "timer",
    "metro",
    "line",
    "tgl",
    // The MIDI input objects (libs/pd/<x>in.pd on the run-time queue path).
    "notein",
    "ctlin",
    "bendin",
    "pgmin",
    "touchin",
    "polytouchin",
    "midiin",
    "midirealtimein",
    // The MIDI output objects (libs/pd/<x>out.pd on the run-time queue path).
    "noteout",
    "ctlout",
    "bendout",
    "pgmout",
    "touchout",
    "polytouchout",
    // libs/pd/midiout.pd on the run-time queue path.
    "midiout",
];

/// Classes whose box is output-neutral in hvcc when it has NO connection (quoted):
/// `declare` (libs/pd/declare.pd: one comment; `#X declare` records, not boxes, add
/// search paths), `cnv` (libs/pd/cnv.pd: one comment), `block~` (PdParser: replaced by
/// a comment, WARNING_USELESS_OBJECT).
const NEUTRAL_UNCONNECTED: &[&str] = &["declare", "cnv", "block~"];

/// Classes [`dropped_box`] never drops, whatever their arguments: a box that defines a name with or without one (Pd
/// makes up a `table`'s, an `array define`'s and a `text define`'s), a canvas or template name, a container of other
/// boxes (`clone`), a sub-patch let (part of its box's interface), the audio I/O, a box that acts without input
/// (`netreceive` opens its port, `tabsend~` writes its silent input into its table every block).
const NEVER_DROPPED: &[&str] = &[
    "tabsend~",
    "table",
    "array",
    "text",
    "scalar",
    "clone",
    "pd",
    "namecanvas",
    "declare",
    "struct",
    "inlet",
    "inlet~",
    "outlet",
    "outlet~",
    "adc~",
    "dac~",
    "netreceive",
];

/// Classes whose creation arguments name a send, a receive, a value, a delay line or a bus: [`dropped_box`] drops one
/// only when it has no argument. (A box that only reads or writes a table by name, `tabread tt`, binds no name: it is
/// dropped like any other.)
const NAMED_BY_ARGUMENTS: &[&str] = &[
    "s",
    "send",
    "r",
    "receive",
    "s~",
    "send~",
    "r~",
    "receive~",
    "throw~",
    "catch~",
    "v",
    "value",
    "delwrite~",
    "delread~",
    "delread4~",
    "vd~",
    // `file define NAME` names a buffer the other `file` boxes reach.
    "file",
];

/// Does a GUI box name no send or receive? Each name is a creation argument at a place of its own per class: an IEM
/// GUI's (src/g_all_guis.c `iemgui_new_getnames`; `empty` is no name there), ELSE's `knob` / `popmenu` (hvcc's
/// libs/else, `desugar::GUI_NAME_ARGS`; with or without the `else/` prefix). A box of another class: `true`.
fn gui_names_empty(n: &Node) -> bool {
    let class = n.name.strip_prefix("else/").unwrap_or(&n.name);
    let at: &[usize] = match class {
        "bng" | "hradio" | "vradio" | "hdl" | "vdl" => &[4, 5],
        "tgl" | "toggle" => &[2, 3],
        "nbx" | "my_numbox" | "hsl" | "vsl" | "hslider" | "vslider" => &[6, 7],
        "vu" => &[2],
        "cnv" | "my_canvas" => &[3, 4],
        "knob" => &[5, 6],
        "popmenu" => &[6, 7],
        _ => return true,
    };
    at.iter().all(|&i| match n.args.get(i) {
        None => true,
        Some(Arg::Sym(s)) => s == "empty",
        Some(Arg::Num(_)) => false,
    })
}

/// Does an atom box's record (`#X floatatom` / `symbolatom` / `listbox`: its atoms after the position, `n.body`)
/// name no receive or send? They are its 6th and 7th atoms, `-` for none (src/g_text.c `gatom_new`,
/// `gatom_unescapit`); a missing one is none too. An empty body (a record whose atoms the front end did not keep):
/// unknown, so `false`.
fn atom_names_empty(body: &[String]) -> bool {
    !body.is_empty() && [5, 6].iter().all(|&i| body.get(i).is_none_or(|s| s == "-"))
}

/// The vanilla classes pdlang lowers or drops whose Pd creator declares typed creation arguments, with those types in
/// order: `f` an `A_FLOAT` / `A_DEFFLOAT`, `s` or `n` an `A_SYMBOL` / `A_DEFSYM` (`class_new` / `class_addcreator`,
/// src/*.c at f009fd8d). Pd's object maker marshals a box's arguments by them (`pd_typedmess`, src/m_class.c:1113-1146):
/// a symbol in a float slot is `badarg`, and so is a nonzero number in a symbol slot (a 0 there is the empty symbol);
/// Pd then posts `bad arguments for message '<class>' to object 'objectmaker'` and does not create the box. Arguments
/// past the declared ones are not read. An `n` slot is a table or delay-line name, checked here for a number; an `s`
/// slot is not: a time unit (`delay`, `metro`, `timer`) is read by `plan.rs` `pd_creation_unit`, and a signal send /
/// receive name is refused, with Pd's reason, where the bus is built. A class created with `A_GIMME` reads its atoms
/// itself and is not listed; `float` is created through `pd_typedmess`'s own `float` case, which also fails a symbol.
const PD_TYPED_CREATORS: &[(&str, &str)] = &[
    // src/x_arithmetic.c:746-903.
    ("clip", "ff"),
    ("+", "f"),
    ("-", "f"),
    ("*", "f"),
    ("/", "f"),
    ("pow", "f"),
    ("max", "f"),
    ("min", "f"),
    ("log", "f"),
    ("==", "f"),
    ("!=", "f"),
    (">", "f"),
    ("<", "f"),
    (">=", "f"),
    ("<=", "f"),
    ("&", "f"),
    ("&&", "f"),
    ("|", "f"),
    ("||", "f"),
    ("<<", "f"),
    (">>", "f"),
    ("%", "f"),
    ("mod", "f"),
    ("div", "f"),
    // src/x_connective.c:57-126, 1172, 1210, 1519-1521, 1564.
    ("int", "f"),
    ("i", "f"),
    ("float", "f"),
    ("f", "f"),
    ("spigot", "f"),
    ("moses", "f"),
    ("swap", "f"),
    ("fswap", "f"),
    ("change", "f"),
    // src/x_time.c:127-130, 211, 339, 398.
    ("delay", "ffs"),
    ("del", "ffs"),
    ("metro", "ffs"),
    ("line", "ff"),
    ("timer", "fs"),
    // src/x_misc.c:93, src/x_gui.c:306, src/x_array.c:900.
    ("random", "f"),
    ("openpanel", "f"),
    ("table", "nf"),
    // src/x_midi.c:163-1140 (`ctlin` and `midiin` read their atoms themselves).
    ("notein", "f"),
    ("pgmin", "f"),
    ("bendin", "f"),
    ("touchin", "f"),
    ("polytouchin", "f"),
    ("midiout", "f"),
    ("noteout", "f"),
    ("ctlout", "ff"),
    ("pgmout", "f"),
    ("bendout", "f"),
    ("touchout", "f"),
    ("polytouchout", "f"),
    ("makenote", "ff"),
    ("poly", "ff"),
    // src/d_ctl.c:727, 856.
    ("env~", "ff"),
    ("threshold~", "ffff"),
    // src/d_delay.c:194, 308, 431-433.
    ("delwrite~", "nff"),
    ("delread~", "nf"),
    ("delread4~", "n"),
    ("vd~", "n"),
    // src/d_filter.c:129-1058.
    ("hip~", "f"),
    ("lop~", "f"),
    ("bp~", "ff"),
    ("rpole~", "f"),
    ("rzero~", "f"),
    ("rzero_rev~", "f"),
    ("cpole~", "ff"),
    ("czero~", "ff"),
    ("czero_rev~", "ff"),
    // src/d_global.c:95-98, 315.
    ("send~", "sf"),
    ("s~", "sf"),
    ("catch~", "sf"),
    // src/d_math.c:85.
    ("clip~", "ff"),
    // src/d_osc.c:127, 221, 280, 354.
    ("phasor~", "f"),
    ("cos~", "f"),
    ("osc~", "f"),
    ("vcf~", "f"),
    // src/d_ugen.c:347-350.
    ("block~", "ffff"),
    ("switch~", "ffff"),
];

/// libpd / pdlang mode: why Pd does not create `n`, a box of a [`PD_TYPED_CREATORS`] class with a symbol creation
/// argument in a float slot or a nonzero number in a name (`n`) slot (the first such argument, counted from 1). A
/// `$`-led symbol (as saved, `\$1`) is a dollar argument the enclosing abstraction's arguments fill, left as it is; an
/// `@`-led one is a marker pdlang's own rewrites add to a box they keep (`desugar::PD_CLIP_CELL`, a `clip~` bound a
/// `sig~` carries) or a host annotation (`@hv_param`), no creation argument of Pd's. hvcc mode reads the arguments
/// its own way: `None`.
pub(crate) fn pd_creation_arg_why(patch: &Patch, n: &Node) -> Option<String> {
    if patch.compat.rules().class_model() == ClassModel::Hvcc || n.kind != NodeKind::Object {
        return None;
    }
    let (_, types) = PD_TYPED_CREATORS.iter().find(|(c, _)| *c == n.name)?;
    let read = |s: &str| !s.trim_start_matches('\\').starts_with('$') && !s.starts_with('@');
    let (k, a) = types
        .bytes()
        .zip(&n.args)
        .enumerate()
        .find_map(|(k, (t, a))| match a {
            Arg::Sym(s) if t == b'f' && read(s) => Some((k, a)),
            Arg::Num(x) if t == b'n' && *x != 0.0 => Some((k, a)),
            _ => None,
        })?;
    let what = match a {
        Arg::Num(_) => "is a nonzero number where Pd reads a symbol (a name)",
        Arg::Sym(_) => "is not a number",
    };
    Some(format!(
        "`{}` creation arg {} {}: vanilla Pd does not create the object (bad arguments)",
        n.name,
        k + 1,
        what
    ))
}

/// hvcc mode: the vanilla classes whose hvcc libs/pd abstraction passes a creation argument into a Heavy object's
/// `float` argument, which pd2hv forces to a float when it makes the object (`HeavyObject.__init__` /
/// `force_arg_type`, Python's `float()`): a value `float()` does not read fails the generation with `Heavy <obj>
/// cannot convert argument "<name>" with value "<v>" to type float`. Each entry: the class, then per creation
/// argument it reads this way (from 1) the Heavy object and argument named in that error. Measured, `[<class> foo]`
/// and an abstraction's `[<class> \$1]` given `foo`, on hvcc's generation; a class whose abstraction leaves the
/// argument as text (`lop~`, `f`, `metro`, ...) or that hvcc lowers through its own object (`+`, `rpole~`, `cos~`,
/// `table`) builds with a symbol there and is not listed.
const HV_FLOAT_ARG_CLASSES: &[(&str, &[(&str, &str)])] = &[
    ("phasor~", &[("phasor", "frequency")]),
    ("osc~", &[("phasor", "frequency")]),
    ("sig~", &[("var", "k")]),
    ("env~", &[("__env~f", "windowSize"), ("__env~f", "period")]),
    ("div", &[("__intdiv", "k")]),
    ("int", &[("if", "k")]),
    ("i", &[("if", "k")]),
    ("spigot", &[("if", "k")]),
    ("pipe", &[("__delay", "delay")]),
];

/// Does Python's `float()` read `s` (an atom's text, no surrounding space)? A decimal or exponent form, `inf` /
/// `infinity` / `nan` in any case with an optional sign, and `_` between two digits; Rust's `f64` parser reads the
/// same forms without the `_`.
fn py_float_reads(s: &str) -> bool {
    let b = s.as_bytes();
    let underscores_ok = b.iter().enumerate().all(|(i, &c)| {
        c != b'_'
            || (i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit())
    });
    underscores_ok && s.replace('_', "").parse::<f64>().is_ok()
}

/// hvcc mode: why hvcc's pd2hv fails `n`, a box of a [`HV_FLOAT_ARG_CLASSES`] class with a creation argument
/// `float()` does not read in a slot the class's abstraction converts (the first such argument). A `$`-led symbol is
/// a dollar argument the enclosing abstraction's arguments fill (an abstraction's box is checked with them filled);
/// an `@`-led one is a host annotation, no creation argument. The pd modes: `None` ([`pd_creation_arg_why`]).
pub(crate) fn hv_creation_arg_why(patch: &Patch, n: &Node) -> Option<String> {
    if patch.compat.rules().class_model() == ClassModel::Pd || n.kind != NodeKind::Object {
        return None;
    }
    let (_, slots) = HV_FLOAT_ARG_CLASSES.iter().find(|(c, _)| *c == n.name)?;
    slots.iter().zip(&n.args).enumerate().find_map(|(k, ((obj, name), a))| match a {
        Arg::Sym(s)
            if !s.trim_start_matches('\\').starts_with('$')
                && !s.starts_with('@')
                && !py_float_reads(s) =>
        {
            Some(format!(
                "`{}` creation arg {} is not a number: hvcc's pd2hv fails the box (Heavy {} cannot convert \
                 argument \"{}\" with value \"{}\" to type float); {}",
                n.name,
                k + 1,
                obj,
                name,
                s,
                HVCC_REJECTS
            ))
        }
        _ => None,
    })
}

/// [`pd_creation_arg_why`] or [`hv_creation_arg_why`] as the box's refusal.
pub(crate) fn pd_creation_arg_refusal(patch: &Patch, n: &Node) -> Option<Diag> {
    pd_creation_arg_why(patch, n)
        .or_else(|| hv_creation_arg_why(patch, n))
        .map(|why| cerr(n, &why))
}

/// The [`warn::DROPPED_BOX`] warning a box [`check_lowered_classes_env`] would refuse is dropped with instead, when it
/// has no connection in or out, no name another object can bind to (a send / receive / value / table / array /
/// delay line / bus / canvas / template name, an IEM GUI's or atom box's send or receive name), is a leaf (not a
/// sub-patch, an abstraction or `clone`) and its class has no effect without input (`block~` / `switch~` reblock
/// their canvas in the pd modes). `None`: the refusal stands, as it does for a box Pd or hvcc does not create
/// ([`pd_creation_arg_refusal`]: its refusal says why Pd posts an error for it, or why hvcc's generation fails).
pub(crate) fn dropped_box(patch: &Patch, n: &Node) -> Option<Warning> {
    if pd_creation_arg_refusal(patch, n).is_some() {
        return None;
    }
    if patch
        .edges
        .iter()
        .any(|e| e.src_node == n.index || e.dst_node == n.index)
    {
        return None;
    }
    let c = n.name.as_str();
    let what = match n.kind {
        NodeKind::Placeholder => {
            if !matches!(c, "floatatom" | "symbolatom" | "listbox") || !atom_names_empty(&n.body) {
                return None;
            }
            format!("`#X {}` record", c)
        }
        NodeKind::Object => {
            if c.is_empty()
                || NEVER_DROPPED.contains(&c)
                || c == super::desugar::iemmeth::IEMMETH_REFUSED
                || (matches!(c, "block~" | "switch~")
                    && patch.compat.rules().class_model() == ClassModel::Pd)
                || (NAMED_BY_ARGUMENTS.contains(&c) && !n.args.is_empty())
                || !gui_names_empty(n)
            {
                return None;
            }
            format!("`{}` box", c)
        }
    };
    Some(Warning::of(
        warn::DROPPED_BOX,
        cerr::<Diag>(
            n,
            &format!(
                "an unconnected, unnamed {} has no effect without input: dropped",
                what
            ),
        ),
    ))
}

/// hvcc's class names at the pinned checkout (6fa166d): the files of `libs/pd` (117),
/// `libs/heavy` (3), `libs/heavy_converted` (1), `libs/else` (2) and `libs/cyclone`
/// (20; also spelled `else/…` / `cyclone/…` through `libs/<sub>/`), `__PD_CLASSES`
/// (PdParser.py:797-825) and `PdBinopObject.__PD_HEAVY_DICT` (PdBinopObject.py:28-77).
/// `hvcc_class_list_matches_checkout` re-derives it from the checkout.
pub(crate) const HVCC_CLASSES_LIBS: &[(&str, &[&str])] = &[
    (
        "pd",
        &[
            "abs",
            "abs~",
            "atan",
            "atan2",
            "b",
            "bang",
            "bang~",
            "bendin",
            "bendout",
            "biquad~",
            "bng",
            "bp~",
            "change",
            "clip",
            "clip~",
            "cnv",
            "cos",
            "cos~",
            "cpole~",
            "ctlin",
            "ctlout",
            "czero_rev~",
            "czero~",
            "dbtopow",
            "dbtopow~",
            "dbtorms",
            "dbtorms~",
            "declare",
            "del",
            "delay",
            "delread4~",
            "delread~",
            "delwrite~",
            "div",
            "env~",
            "exp",
            "exp~",
            "f",
            "float",
            "floatatom",
            "ftom",
            "ftom~",
            "hip~",
            "hradio",
            "hsl",
            "i",
            "int",
            "line",
            "line~",
            "list",
            "loadbang",
            "log",
            "lop~",
            "makenote",
            "metro",
            "midiin",
            "midiout",
            "midirealtimein",
            "moses",
            "mtof",
            "mtof~",
            "nbx",
            "noise~",
            "notein",
            "noteout",
            "osc~",
            "pgmin",
            "pgmout",
            "phasor~",
            "pipe",
            "poly",
            "polytouchin",
            "polytouchout",
            "powtodb",
            "powtodb~",
            "print",
            "q8_rsqrt~",
            "q8_sqrt~",
            "random",
            "rmstodb",
            "rmstodb~",
            "rpole~",
            "rsqrt~",
            "rzero_rev~",
            "rzero~",
            "samphold~",
            "samplerate~",
            "sig~",
            "sin",
            "snapshot~",
            "spigot",
            "sqrt",
            "sqrt~",
            "stripnote",
            "swap",
            "symbol",
            "symbolatom",
            "tabosc4~",
            "tabplay~",
            "tabread",
            "tabread4~",
            "tabread~",
            "tabwrite",
            "tabwrite~",
            "tan",
            "tgl",
            "threshold~",
            "timer",
            "touchin",
            "touchout",
            "until",
            "vcf~",
            "vd~",
            "vradio",
            "vsl",
            "wrap",
            "wrap~",
        ],
    ),
    ("heavy", &["conv~", "lorenz~", "pdnam~"]),
    ("heavy_converted", &["lorenz~"]),
    ("else", &["knob", "popmenu"]),
    (
        "cyclone",
        &[
            "acosh~",
            "acos~",
            "asinh~",
            "asin~",
            "atan2~",
            "atanh~",
            "atan~",
            "bitand~",
            "bitnot~",
            "bitor~",
            "bitsafe~",
            "bitxor~",
            "cartopol~",
            "cosh~",
            "cosx~",
            "poltocar~",
            "sinh~",
            "sinx~",
            "tanh~",
            "tanx~",
        ],
    ),
];

/// `__PD_CLASSES` keys + the PdBinopObject Pd spellings.
pub(crate) const HVCC_CLASSES_PY: &[&str] = &[
    "adc~", "dac~", "expr", "expr~", "inlet", "inlet~", "outlet", "outlet~", "pack", "pd", "route",
    "sel", "select", "t", "trigger", "table", "unpack", "s", "send", "s~", "send~", "throw~", "r",
    "receive", "r~", "receive~", "catch~", "+", "+~", "-", "-~", "*", "*~", "/", "/~", "mod", "%",
    "max", "max~", "min", "min~", "&", "&&", "|", "||", "==", "!=", "<", "<=", ">", ">=", "pow",
    "pow~", ">>", "<<",
];

/// `PdBinopObject.__PD_HEAVY_DICT_CYCLONE` (also spelled `cyclone/…`).
pub(crate) const HVCC_CLASSES_CYCLONE_BINOP: &[&str] = &[
    ">~",
    "greaterthan~",
    ">=~",
    "greaterthaneq~",
    "<~",
    "lessthan~",
    "<=~",
    "lessthaneq~",
    "==~",
    "equals~",
    "!=~",
    "notequals~",
];

/// Where hvcc finds `class` (a box class), if it knows it at all (ignoring user
/// abstractions, which the front end loads or refuses before lowering).
pub(crate) fn hvcc_class_source(class: &str) -> Option<String> {
    let (sub, base) = match class.split_once('/') {
        Some((s, b)) if s == "else" || s == "cyclone" => (Some(s), b),
        _ => (None, class),
    };
    for (dir, names) in HVCC_CLASSES_LIBS {
        if names.contains(&base) && sub.map(|s| s == *dir).unwrap_or(true) {
            let ext = if *dir == "heavy_converted" {
                "hv.json"
            } else {
                "pd"
            };
            return Some(format!("libs/{}/{}.{}", dir, base, ext));
        }
    }
    if (sub.is_none() && HVCC_CLASSES_PY.contains(&class))
        || (sub != Some("else") && HVCC_CLASSES_CYCLONE_BINOP.contains(&base))
    {
        return Some("PdParser.__PD_CLASSES / PdBinopObject".to_string());
    }
    None
}

/// cyclone's `bitsafe~` in either spelling (`libs/cyclone/bitsafe~.pd`), which hvcc mode lowers as its body's
/// `__bitsafe~f` op (`lower/resolve.rs` `cyclone_un`).
pub(crate) fn is_hv_bitsafe_class(class: &str) -> bool {
    matches!(class, "bitsafe~" | "cyclone/bitsafe~")
}

/// Refuse every node of `patch` whose class pdlang does not lower
/// and whose box is not provably output-neutral in hvcc, wherever it sits
/// (connected, unconnected, unreachable). Called by `lower` ONLY after every
/// other check accepted the patch, so no refused patch changes its diagnostic.
/// ONE diagnostic, for the first such node in file order.
pub fn check_lowered_classes(patch: &Patch) -> Result<(), Diag> {
    check_lowered_classes_opts(patch, false)
}

/// `check_lowered_classes` with `adc~`: `adc_ok` = the ctx ABI, which lowers
/// `adc~` (connected or not: an unconnected one still counts toward hvcc's input channels).
pub(crate) fn check_lowered_classes_opts(patch: &Patch, adc_ok: bool) -> Result<(), Diag> {
    check_lowered_classes_env(patch, adc_ok, false)
}

/// [`check_lowered_classes_opts`]; `env_ok` = the run-time queue lowered this patch's `env~`s.
///
/// A box this check would refuse never reaches it when it has no connection, no name and no effect without input:
/// the front end's last pass dropped it (`desugar::drop_inert_boxes`, [`dropped_box`]).
///
/// libpd / pdlang mode: the refusal says what Pd does with the class or which pdlang rule refuses it
/// ([`check_node_class`] picks the words by the mode).
pub fn check_lowered_classes_env(patch: &Patch, adc_ok: bool, env_ok: bool) -> Result<(), Diag> {
    for n in &patch.nodes {
        check_node_class(patch, n, adc_ok, env_ok)?;
    }
    Ok(())
}

/// One node of [`check_lowered_classes_env`]: its refusal, if the check refuses it.
pub(crate) fn check_node_class(
    patch: &Patch,
    n: &Node,
    adc_ok: bool,
    env_ok: bool,
) -> Result<(), Diag> {
    let touched = |i: usize| {
        patch
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(i) || e.dst_node == NodeId::from_untyped(i))
    };
    {
        // A box whose typed creation arguments Pd's object maker (libpd / pdlang mode) or hvcc's pd2hv (hvcc mode)
        // rejects, connected or not.
        if let Some(e) = pd_creation_arg_refusal(patch, n) {
            return Err(e.code(Code::BadArgument));
        }
        if adc_ok && n.kind == NodeKind::Object && n.name == "adc~" {
            return Ok(());
        }
        // libpd / pdlang mode: an IEM GUI's method that `desugar::iemmeth` refuses, named on the GUI's box.
        if let Some((gui, why)) = super::desugar::iemmeth::refused(n) {
            return Err(cerr(&gui, &why));
        }
        if env_ok && n.kind == NodeKind::Object && n.name == "env~" {
            return Ok(());
        }
        // A control `expr` is lowered when its box parses and type-checks (hvcc's C build
        // fails otherwise), connected or not. Checked in the patch's mode (hvcc's or Pd's rules).
        if is_expr_obj(n) {
            expr_box_in(
                n,
                patch.compat.rules().expr_dialect() == ExprDialect::PdVexp,
            )?;
            return Ok(());
        }
        // An `expr~` is lowered in hvcc mode when its box parses and hvcc's
        // expr~ build accepts it, connected or not. libpd / pdlang mode lower
        // it with vanilla Pd's semantics when `sigexpr::pd_sig_expr_box` accepts it.
        if n.kind == NodeKind::Object && n.name == "expr~" {
            if patch.compat.rules().expr_dialect() == ExprDialect::PdVexp {
                crate::expr::boxes::pd_sig_expr_box(n)?;
            } else {
                crate::expr::boxes::sig_expr_box(n)?;
            }
            return Ok(());
        }
        // libpd / pdlang mode lower `fexpr~` with vanilla Pd's semantics when
        // `sigexpr::pd_fexpr_box` accepts it; hvcc mode keeps the class refused (hvcc has no fexpr~).
        if n.kind == NodeKind::Object
            && n.name == "fexpr~"
            && patch.compat.rules().expr_dialect() == ExprDialect::PdVexp
        {
            crate::expr::boxes::pd_fexpr_box(n)?;
            return Ok(());
        }
        // libpd / pdlang mode lower `tabread~` / `tabread4~` over a read-only
        // table; lower checks the table where the walk reaches the reader (eval/tabsig.rs `pd_table`). An unreached
        // reader computes nothing Pd outputs. hvcc mode keeps the class refused.
        // `tabwrite~` too; lower checks the writer and its table (eval/tabsig.rs).
        // `tabosc4~` too (eval/tabsig.rs `pd_tabosc`).
        // `tabplay~` too (eval/tabsig.rs `pd_tabplay`).
        // `tabreceive~` too, over a read-only table or one `tabsend~` writes (eval/tabsig.rs `pd_tabrecv`), and the
        // `tabsend~` itself (eval/tabsig.rs `pd_tabsend`).
        if n.kind == NodeKind::Object
            && matches!(
                n.name.as_str(),
                "tabread~"
                    | "tabread4~"
                    | "tabwrite~"
                    | "tabosc4~"
                    | "tabplay~"
                    | "tabreceive~"
                    | "tabsend~"
            )
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // hvcc mode lowers `tabplay~` as vanilla Pd's class (a vanilla row of docs/DESIGN-compat.md).
        if n.kind == NodeKind::Object && n.name == "tabplay~" {
            return Ok(());
        }
        // libpd / pdlang mode lower the vanilla signal `log~` (lower's `Signal::LogBin`); hvcc has no `log~`, so hvcc
        // mode keeps the class refused. Likewise the signal `slop~` (lower's `FilterKind::PdSlop`; its `set` message is
        // refused by lower's front end). And the FFT family `fft~` / `ifft~` / `rfft~` / `rifft~` / `framp~`, block
        // units (lower/unit.rs); hvcc has no FFT class, so hvcc mode keeps them refused. And the C externals the
        // lowering builds as units (a descriptor with a signal let, [`super::ext::ExtKind`]), which hvcc mode refuses too.
        if n.kind == NodeKind::Object
            && (matches!(
                n.name.as_str(),
                "log~" | "slop~" | "fft~" | "ifft~" | "rfft~" | "rifft~" | "framp~"
            ) || super::ext::is_ext_unit(&n.name))
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // libpd / pdlang mode lower the control externals (a descriptor with no signal let) on the run-time queue
        // (ext_q.rs refuses each shape it does not build by name); hvcc mode refuses them.
        if super::ext_q::is_pd_ext_box(n) && patch.compat.rules().class_model() == ClassModel::Pd {
            return Ok(());
        }
        // libpd / pdlang mode lower `vline~` on the run-time queue (vline.rs), which refuses a signal into it by name;
        // hvcc mode keeps the class refused.
        if n.kind == NodeKind::Object
            && n.name == "vline~"
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return match super::vline::vline_shape_refusal(patch, n) {
                Some(e) => Err(e.into()),
                None => Ok(()),
            };
        }
        // libpd / pdlang mode lower the vanilla `vu` meter on the run-time queue (vu.rs); hvcc has no `vu`, so hvcc mode
        // keeps the class refused.
        if super::vu::is_pd_vu_box(n) && patch.compat.rules().class_model() == ClassModel::Pd {
            return Ok(());
        }
        // libpd / pdlang mode lower the vanilla `bag` on the run-time queue (bag.rs), which refuses each shape it does
        // not build by name; hvcc has no `bag`, so hvcc mode keeps the class refused.
        if super::bag::is_pd_bag_box(n) && patch.compat.rules().class_model() == ClassModel::Pd {
            return Ok(());
        }
        // libpd / pdlang mode lower the vanilla `poly` on the run-time queue (poly.rs), which refuses each shape it does
        // not build by name; hvcc mode never gets here with a `poly` (the loader expands hvcc's poly.pd).
        if super::poly::is_pd_poly_box(n) && patch.compat.rules().class_model() == ClassModel::Pd {
            return Ok(());
        }
        // hvcc mode lowers `tabread~` / `tabread4~` too; lower checks the reader
        // and its table where the walk reaches it (eval/tabsig.rs `hv_table`). And `tabosc4~`: lower's front end checks
        // it and splits off its `phasor~` (eval/tabsig.rs `expand_hv_tabosc`), the rest is a reader.
        if n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "tabread~" | "tabread4~" | "tabosc4~")
        {
            return Ok(());
        }
        // And `tabwrite~` (the queue drives a message-driven one, lower checks
        // the writer and its table, eval/tabsig.rs `hv_tabw_table`).
        if n.kind == NodeKind::Object && n.name == "tabwrite~" {
            return Ok(());
        }
        // hvcc mode lowers `samplerate~` (libs/pd/samplerate~.pd) on the run-time queue, which expands it from
        // the verbatim abstraction (plan.rs `hv_samplerate_entry`). libpd / pdlang mode lower Pd's own
        // (samplerate.rs): the box arrives renamed by `lower_pd_samplerate`, refused here when it holds a rate
        // factor it does not build; a `samplerate~` that was not renamed keeps the refusal below.
        if n.kind == NodeKind::Object
            && n.name == "samplerate~"
            && patch.compat.rules().class_model() == ClassModel::Hvcc
        {
            return Ok(());
        }
        if super::samplerate::is_pd_samplerate_box(n)
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            if let Some(why) = super::samplerate::refusal(n) {
                return Err(super::samplerate::err(n, &why));
            }
            return Ok(());
        }
        // And `bang~`. hvcc mode: libs/pd/bang~.pd (`[loadbang]` and `[r __hv_bang~]` into its outlet), which the
        // queue expands the same way and bangs once per process() call (plan.rs `hv_bang_entry`). libpd / pdlang
        // mode: Pd's own per-tick clock kernel on the run-time queue (`QueuePlan::bangs`), which refuses each shape
        // it does not build by name (build_queue.rs `bq_bang_cells`).
        if n.kind == NodeKind::Object && n.name == "bang~" {
            return Ok(());
        }
        // libpd / pdlang mode: `vsnapshot~` on the run-time queue (`QSnap::vsnap`), when a signal and a message reach
        // its one inlet; hvcc rejects the class, so hvcc mode keeps it refused below.
        if super::q_vsnap_class(patch, n) {
            if super::q_snap_node(patch, n) {
                return Ok(());
            }
            return Err(cerr(n, VSNAP_SHAPE_REFUSAL));
        }
        // libpd / pdlang mode: `print~` on the run-time queue (`QSnap::print`), when a signal or a message reaches its
        // one inlet and its label is one Pd creates and the module holds; hvcc rejects the class, so hvcc mode keeps it
        // refused below.
        if super::q_print_class(patch, n) {
            if !super::q_snap_node(patch, n) {
                return Err(cerr(n, PRINT_SHAPE_REFUSAL));
            }
            super::q_print_label(n).map_err(|why| cerr::<Diag>(n, why.text()))?;
            return Ok(());
        }
        // libpd / pdlang mode lower `value` / `v` (and the generated `vcommon` receiver) on
        // the run-time queue, which refuses each shape it does not build by name; hvcc mode keeps the class refused.
        if (is_pd_value_box(n) || (n.kind == NodeKind::Object && n.name == PD_VCOMMON))
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // libpd / pdlang mode lower the reading `array` subcommands on the run-time
        // queue, which refuses each shape it does not build by name (`pd_array_spec`); hvcc mode keeps the class
        // refused.
        if is_pd_array_box(n) && patch.compat.rules().class_model() == ClassModel::Pd {
            return Ok(());
        }
        // libpd / pdlang mode lower read-only `text` on the run-time queue, which refuses each shape it does not
        // build by name (symvals/text.rs `pd_text_shape_refusal`); hvcc mode keeps the class refused.
        if super::symvals::text::is_pd_text_box(n)
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // And ELSE's `dollsym` as the loader rewrites it (dollsym.rs refuses each input it does not build by name).
        if super::dollsym::is_else_dollsym(n)
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // And ELSE's `receiver` as the loader keeps a fed one (elsereceiver.rs refuses each input it does not build
        // by name).
        if super::elsereceiver::is_else_receiver(n)
            && patch.compat.rules().graph_rules() == GraphRules::Pd
        {
            return Ok(());
        }
        // And ELSE's `format` (elseformat.rs refuses each format and input it does not build by name).
        if super::elseformat::is_else_format(n)
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // And `makefilename` over finite input sets (symvals/makefilename.rs refuses each input it does not build
        // by name); hvcc mode keeps the class refused.
        if super::symvals::makefilename::is_pd_mkfn_box(n)
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // A `soundfiler` whose load-time read was embedded (soundfiler.rs): a load-time message source.
        // And one whose reads the host makes during `pdlang_init`: a load-time source of the run-time queue.
        if n.kind == NodeKind::Object
            && (n.name == super::soundfiler::SF_EMBEDDED || n.name == super::soundfiler::SF_HOST)
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // And a control `tabwrite` / `tabread` (`QSim::pd_tab_q`, `pd_mtab_init`, which
        // refuse a box naming no table of the patch, an `array define` table included). `tabread4` too.
        if n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "tabwrite" | "tabread" | "tabread4")
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            return Ok(());
        }
        // libpd / pdlang mode: a connected or named `listbox` the desugaring left as it is
        // (`desugar::lower_pd_list_atoms` lowers every fed one whose output is used).
        if patch.compat.rules().class_model() == ClassModel::Pd
            && n.kind == NodeKind::Placeholder
            && n.name == "listbox"
            && (touched(n.index.untyped()) || !atom_names_empty(&n.body))
        {
            return Err(
                super::host::listbox_err::<Diag>(n, super::host::PD_LISTBOX_REFUSAL)
                    .code(Code::ClassNotLowered),
            );
        }
        // And a connected or named `symbolatom` (`desugar::lower_pd_symbol_atoms` lowers every fed one whose output
        // is used; hvcc mode rewrites every one, so none is left here).
        if patch.compat.rules().class_model() == ClassModel::Pd
            && n.kind == NodeKind::Placeholder
            && n.name == "symbolatom"
            && (touched(n.index.untyped()) || !atom_names_empty(&n.body))
        {
            return Err(cerr(n, super::symvals::PD_SYMBOLATOM_REFUSAL));
        }
        // libpd / pdlang mode: an ELSE `sr~` / `nyquist~`, `message` or `click` the desugaring left as it is
        // (`desugar::extload`) is refused with its own reason, as the externals' table refuses it
        // (`ext_q::ext_boxes`), so every route that runs this check (the run-time queue's diagnosis, a re-build
        // with earlier refusals neutralised) names the same cause.
        if let Some(why) = super::ext_q::else_box_refusal(patch, n) {
            return Err(cerr(n, &why));
        }
        // The pd modes word a class's not-lowered text by what Pd does with the class (`pdtree::pd_class_text`),
        // in words that read as `outside-scope` for an excluded or a deferred class; hvcc mode's words cite hvcc.
        let pd_words = patch.compat.rules().refusal_text() == RefusalText::PdMode;
        let not_lowered = |c: &str| {
            Some(
                if !pd_words || pdlang_front::pdtree::pd_class_not_lowered(c) {
                    Code::ClassNotLowered
                } else {
                    Code::OutsideScope
                },
            )
        };
        // A text holding an earlier rule's fragment (a GUI box's send / receive name, `trace`'s) has no code here.
        let (why, code): (String, Option<Code>) = match n.kind {
            // `text` = pd2hv's comment; `restore` = a sub-canvas box (`pd NAME` /
            // `graph`) whose contents are nodes of their own, checked one by one.
            NodeKind::Placeholder if matches!(n.name.as_str(), "msg" | "text" | "restore") => {
                return Ok(())
            }
            NodeKind::Placeholder => {
                let atom = matches!(n.name.as_str(), "floatatom" | "symbolatom");
                let hv = match (pd_words, atom) {
                    (true, true) => " yet".to_string(),
                    (true, false) => String::new(),
                    (false, true) => format!("; hvcc knows the class (libs/pd/{}.pd)", n.name),
                    (false, false) => {
                        format!("; {} (\"Don't know how to parse line\")", HVCC_REJECTS)
                    }
                };
                (
                    format!("the `#X {}` record {}{}", n.name, B50_NOT_LOWERED, hv),
                    Some(Code::ClassNotLowered),
                )
            }
            NodeKind::Object if is_null_object(patch, n) => return Ok(()),
            // A kept sub-patch signal let (check_sig_subpatch refused its other uses).
            NodeKind::Object if crate::pdparse::is_sig_let(&n.name) => return Ok(()),
            NodeKind::Object => {
                let c = n.name.as_str();
                let gui_named =
                    (c == "bng" && !bng_names_empty(n)) || (c == "tgl" && !tgl_names_empty(n));
                if !gui_named
                    && (LOWERED_SIGNAL.contains(&c)
                        || LOWERED_CONTROL.contains(&c)
                        // The cyclone comparison / bitwise signal classes.
                        || crate::cyclone_classes::is_cyclone_signal_class(c)
                        // hvcc mode: `bitsafe~` (the `__bitsafe~f` op of libs/cyclone/bitsafe~.pd).
                        || (patch.compat.rules().class_model() == ClassModel::Hvcc && is_hv_bitsafe_class(c))
                        // hvcc mode: a connected `symbolatom`, rewritten by `desugar_gui` (libs/pd/symbolatom.pd).
                        || (patch.compat.rules().class_model() == ClassModel::Hvcc && c == super::prims::HV_SYMATOM)
                        || float_obj_value(n).is_some())
                {
                    return Ok(());
                }
                // The pd modes: Pd's `fudiformat` / `fudiparse` (`Sim::pd_fudi`), a `fudiformat` in a mode it models.
                if patch.compat.rules().class_model() == ClassModel::Pd
                    && super::sim::fudi::is_pd_fudi(n)
                {
                    return match c {
                        "fudiformat" => super::sim::fudi::fudiformat_udp(n)
                            .map(|_| ())
                            .map_err(|why| cerr(n, why.text())),
                        _ => Ok(()),
                    };
                }
                // The pd modes: Pd's `oscformat` / `oscparse` (`Sim::pd_osc`), an `oscformat` whose creation
                // arguments it models.
                if patch.compat.rules().class_model() == ClassModel::Pd
                    && super::sim::oscpkt::is_pd_osc(n)
                {
                    return match c {
                        "oscformat" => super::sim::oscpkt::oscformat_new(n)
                            .map(|_| ())
                            .map_err(|why| cerr(n, why.text())),
                        _ => Ok(()),
                    };
                }
                // A `tabread` / `tabwrite` of a declared table is lowered; one that
                // names no table keeps this check's text (hvcc rejects it too: "Cannot find
                // table named").
                if is_table_obj(n) && table_resolves(n, &table_defs(patch).unwrap_or_default()) {
                    return Ok(());
                }
                if !touched(n.index.untyped())
                    && (NEUTRAL_UNCONNECTED.contains(&c) || (c == "table" && !n.args.is_empty()))
                {
                    return Ok(());
                }
                if matches!(c, "hdl" | "vdl")
                    && patch.compat.rules().class_model() == ClassModel::Pd
                {
                    return Err(
                        cerr::<Diag>(n, super::desugar::HDL_VDL_REFUSAL).code(Code::OldDial)
                    );
                } else if c == "trace"
                    && patch.compat.rules().class_model() == ClassModel::Pd
                    && super::desugar::trace::trace_args_ok(n)
                {
                    (
                        super::desugar::trace::TRACE_TRACING_REFUSAL.to_string(),
                        None,
                    )
                } else if gui_named {
                    let hv = if pd_words {
                        " yet".to_string()
                    } else {
                        format!("; hvcc knows the class (libs/pd/{}.pd)", c)
                    };
                    (
                        format!(
                            "a `{}` with a send / receive name {}{}",
                            c, B50_NOT_LOWERED, hv
                        ),
                        Some(Code::SendReceive),
                    )
                } else if NEUTRAL_UNCONNECTED.contains(&c) || c == "table" {
                    (
                        format!(
                            "class `{}` {} except as an unconnected box{}{}",
                            c,
                            B50_NOT_LOWERED,
                            if c == "table" { " with a name" } else { "" },
                            if pd_words {
                                ""
                            } else {
                                " (output-neutral in hvcc)"
                            }
                        ),
                        Some(Code::ClassNotLowered),
                    )
                } else if c.is_empty() {
                    (
                        format!("an empty box with a connection {}", B50_NOT_LOWERED),
                        Some(Code::ClassNotLowered),
                    )
                } else if c.contains('$') {
                    let why = if pd_words {
                        ": pdlang does not resolve a `$` in a class name (Pd expands it when it creates the box)"
                    } else {
                        "; a `$` in a class name is resolved by hvcc (not checked here)"
                    };
                    (
                        format!("class `{}` {}{}", c, B50_NOT_LOWERED, why),
                        Some(Code::ClassNotLowered),
                    )
                } else if pd_words {
                    // What Pd does with the class.
                    (pdlang_front::pdtree::pd_class_text(c), not_lowered(c))
                } else {
                    match hvcc_class_source(c) {
                        Some(src) => (
                            format!(
                                "class `{}` {}; hvcc knows the class ({}), pdlang does not lower it yet",
                                c, B50_NOT_LOWERED, src
                            ),
                            not_lowered(c),
                        ),
                        // hvcc mode's words name hvcc's error, another code.
                        None => (
                            format!(
                                "class `{}` {}; {} (ERROR_UNKNOWN_OBJECT: Don't know how to parse \
                                 object \"{}\")",
                                c, B50_NOT_LOWERED, HVCC_REJECTS, c
                            ),
                            Some(Code::HvccUnknownClass),
                        ),
                    }
                }
            }
        };
        let e = cerr::<Diag>(n, &why);
        Err(match code {
            Some(code) => e.code(code),
            None => e,
        })
    }
}
