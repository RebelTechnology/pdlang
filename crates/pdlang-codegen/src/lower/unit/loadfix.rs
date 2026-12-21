//! What a reblocked canvas takes from load time, in libpd / pdlang mode (docs/DESIGN-block-unit.md, BT5b5).
//!
//! Pd stores a `set N O U F` into a `block~` with DSP suspended (`block_set`, `src/d_ugen.c:169-216` at f009fd8d, the
//! method's four `A_DEFFLOAT` atoms, `:351`) and builds the chain with that size when DSP starts, so a `set` that only
//! load time sends is the same as those creation arguments. A float that only load time sends into a signal object's
//! scalar inlet is likewise that inlet's constant for the whole run, and a `resize N` that only load time sends to an
//! array is its size before the first tick. [`fold`] writes these into the patch before any check reads it:
//!
//! - an `#X array` whose only messages are load-time `resize N` takes the last N as its size ([`fold_resizes`]); they
//!   may come through `s NAME` boxes and through `;` parts of message boxes, a part's destination a literal name or a
//!   dollar symbol (`\; \$1-tbl resize \$2`, `$1` from `[$0] -> [pack f f]`) realised from each message the box gets
//!   at load as Pd's `binbuf_realizedollsym` does (`src/m_binbuf.c`). The `s` boxes go, and the parts are cut from
//!   their boxes (a box left sending nothing goes), so the table's readers and load-time writers see no run-time
//!   writer;
//! - a `block~` of a sub-canvas whose every message source is load-only ([`load_only`]) and whose messages at load (the
//!   static loadbang schedule's, [`load_messages`]) are all `set` with up to four float atoms takes the last one's atoms
//!   as its arguments, and its message connections are dropped;
//! - in a canvas that is then a region ([`is_region_block`]), the inlet 1 of a vanilla signal binop ([`FOLD_BINOPS`])
//!   whose every connection comes from a load-only box, no signal among them, and whose messages at load are all single
//!   floats takes the last one: as the box's argument when it has one (its right inlet is then Pd's scalar), else as a
//!   `sig~ C` wired into that signal inlet (Pd's scalar of an unconnected signal inlet);
//! - a load-only box of such a canvas left with no connection out (and no send whose receivers stay) is dropped with
//!   its connections, so the region check sees no control of it there; so is a load-only box on any canvas all of
//!   whose connections went into a folded sink or a dropped box (a `select` chain left feeding nothing would be
//!   refused by the static schedule).
//!
//! A box is load-only when nothing but load time fires it: a `loadbang`; an IEM GUI that sends its saved value at load
//! and has no receive name ([`is_init_gui`]), with every source, if any, load-only or one that never sends; or a
//! message box, a number box with no receive or send name ([`is_plain_atom`]), a `[float]` written as its value
//! (`[$0]`, [`is_number_box`]) or a box of [`LOAD_CLASSES`] with at least one load-only source and every other source one that never sends ([`dead_nodes`]); for an `r NAME`, the
//! sources are the `s NAME` boxes and `;` messages to NAME (of which the patch must have one), no live GUI or other
//! box may send to NAME, and no GUI may receive on it when the build exposes NAME to the host ([`gui_receives`],
//! `name_exposed`: under the default receive rule a GUI's receive that the patch also sends to is no host entry, so
//! it is a readout). A host, any other GUI, a clock or a signal fires nothing in that set. Every other connection is kept,
//! so the checks refuse it as before; a patch without a `block~` in a sub-canvas or an array comes out unchanged.
//!
//! A folded `resize` is the table's size from the start, so the fold takes it only when, in Pd's load order, it runs
//! before every other load-time message that reaches a use of the table ([`accessors`], [`access_sinks`]): the static
//! loadbang schedule run once with the table's senders and those uses as sinks gives one trace ([`load_trace`]), and
//! a use in it before the last message to the table keeps the table unfolded (a `tabwrite` or an `array size` before
//! the resize sees the old size in Pd). A use that only run time reaches (a host receive, a clock, DSP) comes after
//! load and so after the resize.

use super::dead::dead_nodes;
use super::garrfold;
use super::region::{canvas_of, is_region_block, strictly_within};
use pdlang_control::control::{
    dollsym_atom, name_exposed, pd_dollsym_matches, pd_realize_dollsym, warn, ControlPlan, CtlOp,
    MAtom,
};
use pdlang_front::compat::{MessageRules, TableModel};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdlex::{restore_raw, Restored};
use pdlang_front::pdparse::{Arg, Edge, Node, NodeKind, Patch, SUB_BASE};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The control classes a load-only chain may pass through (besides `loadbang`, its root, and `msg`): each sends only
/// when a message reaches it, and what it sends is a function of the messages it got.
/// `select` sends a bang from the outlet of the argument a float matches, else the float on from its last outlet
/// (`sel1_float` / `sel2_float`, `src/x_connective.c:388`, `:419` at f009fd8d). `pack` sends its list when its left
/// inlet gets a message, the other inlets only store (`pack_float` / `pack_list`, `src/x_connective.c`).
const LOAD_CLASSES: &[&str] = &[
    "t", "trigger", "f", "float", "i", "int", "expr", "+", "-", "*", "/", "s", "send", "r",
    "receive", "sel", "select", "pack",
];

/// A box whose class is a number and which has no argument: Pd's `[float]` with that initial value, as the loader
/// writes `[$0]` (the canvas's `$0`, e.g. `[1001]`); a bang sends the value, a float sets and sends it.
fn is_number_box(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.args.is_empty()
        && !pdlang_front::pdparse::is_nonfinite_text(&n.name)
        && n.name.parse::<f64>().is_ok_and(f64::is_finite)
}

/// An IEM GUI that sends its saved value at load (its init flag set: bit 0 of the integer at `init`, Pd's
/// `iem_inttosymargs`, `src/g_all_guis.c:901-905`; `radio_loadbang`, `src/g_radio.c:524`) and has no receive name
/// (its atom at `receive` is `empty`, `iemgui_new_dogetname`, `src/g_all_guis.c:211-226`): a compiled patch has no GUI to click, so nothing fires it after load. The static schedule
/// sends that value (the control layer's `lower_iemgui_init`). `(class, init, receive)`: the atoms' positions.
const INIT_GUIS: &[(&str, usize, usize)] = &[
    ("hsl", 5, 7),
    ("vsl", 5, 7),
    ("nbx", 5, 7),
    ("tgl", 1, 3),
    ("hradio", 2, 5),
    ("vradio", 2, 5),
];

fn is_init_gui(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && INIT_GUIS.iter().any(|(c, init, recv)| {
            *c == n.name
                && matches!(n.args.get(*init), Some(Arg::Num(v)) if (*v as i64) & 1 == 1)
                && matches!(n.args.get(*recv), Some(Arg::Sym(s)) if s == "empty")
        })
}

/// The signal binops whose inlet 1 takes a load-time float as its constant: Pd's scalar inlet when the box has an
/// argument, else a signal inlet whose unconnected scalar the float sets (`src/d_arithmetic.c`).
pub(in crate::lower) const FOLD_BINOPS: &[&str] = &["*~", "+~", "-~", "/~", "max~", "min~"];

fn is_msg(n: &Node) -> bool {
    n.kind == NodeKind::Placeholder && n.name == "msg"
}

fn is_send(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "s" | "send")
}

fn is_recv(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "r" | "receive")
}

/// A number box with no receive name and no send name (`floatatom width min max flag label receive send`, the atoms
/// after `x y`): only its inlet fires it, and a float in is stored and sent on unchanged (Pd's `gatom_float`,
/// `src/g_text.c:767`, clips only a value dragged or typed in).
fn is_plain_atom(n: &Node) -> bool {
    let unnamed = |i: usize| n.body.get(i).is_none_or(|t| t == "-" || t == "empty");
    n.kind == NodeKind::Placeholder && n.name == "floatatom" && unnamed(5) && unnamed(6)
}

/// The one plain name of an `s` / `r` box (`None`: no name, a number or more than one argument).
fn bus(n: &Node) -> Option<&str> {
    match n.args.as_slice() {
        [Arg::Sym(s)] => Some(s.as_str()),
        _ => None,
    }
}

/// The receiver names of a message box's `;` parts (Pd's `\;`: the first atom after each is the name).
fn remote_names(n: &Node) -> Vec<String> {
    let s = n.body.join(" ");
    s.split("\\;")
        .skip(1)
        .filter_map(|part| part.split_whitespace().next().map(str::to_string))
        .collect()
}

/// The boxes that send to a receive of name `nm`.
fn senders<'a>(p: &'a Patch, nm: &str) -> Vec<&'a Node> {
    p.nodes
        .iter()
        .filter(|n| {
            (is_send(n) && bus(n) == Some(nm))
                || (is_msg(n) && remote_names(n).iter().any(|r| r == nm))
        })
        .collect()
}

/// The boxes that receive what `n` sends by name (its `s` name, its `;` parts).
fn receivers<'a>(p: &'a Patch, n: &Node) -> Vec<&'a Node> {
    let names: Vec<String> = if is_send(n) {
        bus(n).map(|s| vec![s.to_string()]).unwrap_or_default()
    } else if is_msg(n) {
        remote_names(n)
    } else {
        Vec::new()
    };
    p.nodes
        .iter()
        .filter(|r| is_recv(r) && bus(r).is_some_and(|b| names.iter().any(|x| x == b)))
        .collect()
}

/// Can box `n`, which is no `s` / `r` / message box, send to the name `nm`? A floatatom, symbolatom or listbox by its
/// send name; any other box (an IEM GUI, a sequencer) whenever one of its atoms is the name.
fn other_sender(n: &Node, nm: &str) -> bool {
    match n.kind {
        NodeKind::Placeholder
            if matches!(n.name.as_str(), "floatatom" | "symbolatom" | "listbox") =>
        {
            n.body.get(6).is_some_and(|t| t == nm)
        }
        NodeKind::Placeholder => false,
        NodeKind::Object => {
            !is_recv(n) && !is_send(n) && n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == nm))
        }
    }
}

/// The IEM GUI classes: a receive name among their arguments makes the name a host entry.
const GUI_CLASSES: &[&str] = &[
    "bng", "tgl", "toggle", "nbx", "hsl", "vsl", "hslider", "vslider", "hradio", "vradio", "hdl",
    "vdl", "knob", "vu", "cnv",
];

/// Does a GUI receive on the name `nm` (a number, symbol or list box by its receive name, an IEM GUI whenever one of
/// its atoms is the name)? When the build exposes the name, it is a host entry (the host sets the GUI by it,
/// docs/DESIGN-control-runtime.md section 20), so every receive of it can fire after load.
fn gui_receives(n: &Node, nm: &str) -> bool {
    match n.kind {
        NodeKind::Placeholder => {
            matches!(n.name.as_str(), "floatatom" | "symbolatom" | "listbox")
                && n.body.get(5).is_some_and(|t| t == nm)
        }
        NodeKind::Object => {
            GUI_CLASSES.contains(&n.name.as_str())
                && n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == nm))
        }
    }
}

/// The boxes nothing but load time fires (the least fixpoint of the rule in the module text, so a loop is never one).
/// A source that can never send ([`dead_nodes`]: no GUI fires a compiled patch's box) does not count against a box,
/// but each box needs one load-only source.
pub(in crate::lower) fn load_only(p: &Patch) -> HashSet<usize> {
    let dead = dead_nodes(p);
    let mut srcs: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in &p.edges {
        srcs.entry(e.dst_node.untyped())
            .or_default()
            .push(e.src_node.untyped());
    }
    let mut set: HashSet<usize> = HashSet::new();
    let fed = |v: &[usize], set: &HashSet<usize>| {
        v.iter().any(|s| set.contains(s)) && v.iter().all(|s| set.contains(s) || dead.contains(s))
    };
    loop {
        let mut grew = false;
        for n in &p.nodes {
            if set.contains(&n.index.untyped()) {
                continue;
            }
            let ok = if n.kind == NodeKind::Object && n.name == "loadbang" {
                !srcs.contains_key(&n.index.untyped())
            } else if is_init_gui(n) {
                // Its own init is a load-time root; a message into it sets and sends the value again.
                srcs.get(&n.index.untyped())
                    .is_none_or(|v| v.iter().all(|s| set.contains(s) || dead.contains(s)))
            } else if is_recv(n) {
                bus(n).is_some_and(|nm| {
                    // An `s` that nothing live feeds never sends.
                    let s: Vec<usize> = senders(p, nm)
                        .iter()
                        .filter(|x| {
                            !is_send(x)
                                || srcs
                                    .get(&x.index.untyped())
                                    .is_some_and(|v| v.iter().any(|s| !dead.contains(s)))
                        })
                        .map(|x| x.index.untyped())
                        .collect();
                    // A GUI's receive is a host entry only when the build exposes its name: with a sender in
                    // the patch, only under `--host-receive-all` or when it is named.
                    let host = || name_exposed(nm, !s.is_empty(), true);
                    fed(&s, &set)
                        && !p.nodes.iter().any(|o| {
                            (other_sender(o, nm) && !dead.contains(&o.index.untyped()))
                                || (gui_receives(o, nm) && host())
                        })
                })
            } else if is_msg(n)
                || is_plain_atom(n)
                || is_number_box(n)
                || (n.kind == NodeKind::Object && LOAD_CLASSES.contains(&n.name.as_str()))
            {
                // A send's name inlet would change where it sends: such a box is no part of a fixed chain.
                let named = !is_send(n) || bus(n).is_some();
                let into_name = is_send(n)
                    && p.edges
                        .iter()
                        .any(|e| e.dst_node == n.index && e.dst_inlet > InletIdx::new(0));
                named && !into_name && srcs.get(&n.index.untyped()).is_some_and(|v| fed(v, &set))
            } else {
                false
            };
            if ok {
                set.insert(n.index.untyped());
                grew = true;
            }
        }
        if !grew {
            return set;
        }
    }
}

/// A sink of the load-time messages: a (box, inlet) whose messages [`load_messages`] collects.
type Sink = (usize, InletIdx);

/// The messages each sink gets at load, in order, from the static loadbang schedule run on the load-only boxes that
/// reach a sink (their connections, each sink's connections into a `print` of its own). `None` when that schedule
/// does not build or schedules anything after load.
fn load_messages(p: &Patch, live: &HashSet<usize>, sinks: &[Sink]) -> Option<Vec<Vec<Vec<MAtom>>>> {
    let mut out = vec![Vec::new(); sinks.len()];
    for (k, m) in load_trace(p, live, sinks)? {
        out[k].push(m);
    }
    Some(out)
}

/// [`load_messages`] as one trace across the sinks: each message a sink gets at load, with the sink's position in
/// `sinks`, in the order the static loadbang schedule sends them (Pd's depth-first order).
fn load_trace(
    p: &Patch,
    live: &HashSet<usize>,
    sinks: &[Sink],
) -> Option<Vec<(usize, Vec<MAtom>)>> {
    // The load-only boxes upstream of a sink: through connections and from a receive to its senders.
    let sink_set: HashSet<Sink> = sinks.iter().copied().collect();
    let mut keep: HashSet<usize> = HashSet::new();
    let mut stack: Vec<usize> = p
        .edges
        .iter()
        .filter(|e| {
            sink_set.contains(&(e.dst_node.untyped(), e.dst_inlet))
                && live.contains(&e.src_node.untyped())
        })
        .map(|e| e.src_node.untyped())
        .collect();
    while let Some(x) = stack.pop() {
        // A source that never sends is left out: what it would send never comes.
        if !live.contains(&x) || !keep.insert(x) {
            continue;
        }
        for e in p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(x))
        {
            stack.push(e.src_node.untyped());
        }
        if let Some(nm) = p
            .node(NodeId::from_untyped(x))
            .filter(|n| is_recv(n))
            .and_then(bus)
        {
            stack.extend(senders(p, nm).iter().map(|s| s.index.untyped()));
        }
    }
    // A plain number box on the way is `t a` in the schedule; what reaches it is collected too, and must be single
    // floats (what a number box stores and sends on as it came: a bang, a `set` or a list into it is not `t a`).
    let mut all: Vec<Sink> = sinks.to_vec();
    let mut atoms: Vec<usize> = keep
        .iter()
        .copied()
        .filter(|i| p.node(NodeId::from_untyped(*i)).is_some_and(is_plain_atom))
        .collect();
    atoms.sort_unstable();
    all.extend(atoms.iter().map(|a| (*a, InletIdx::new(0))));
    let base = p
        .nodes
        .iter()
        .filter(|n| n.index < NodeId::from_untyped(SUB_BASE))
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    if base + all.len() >= SUB_BASE {
        return None;
    }
    let label = |k: usize| format!("__pdlang_load_sink{}", k);
    let mut q = p.clone();
    q.nodes.retain(|n| keep.contains(&n.index.untyped()));
    // The kept connections and each sink's `print`, in the patch's connection order: an outlet sends along its
    // connections in the order they were made (`obj_connect` appends, `src/m_obj.c`), so a sink's message is logged
    // in its place among its source's other connections, before the sink's own box (when kept) gets it.
    let at: HashMap<Sink, usize> = all.iter().enumerate().map(|(k, s)| (*s, k)).collect();
    q.edges.clear();
    for e in p
        .edges
        .iter()
        .filter(|e| keep.contains(&e.src_node.untyped()))
    {
        if let Some(k) = at.get(&(e.dst_node.untyped(), e.dst_inlet)) {
            q.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(base + k),
                dst_inlet: InletIdx::new(0),
            });
        }
        if keep.contains(&e.dst_node.untyped()) {
            q.edges.push(e.clone());
        }
    }
    // The static schedule takes no receive (the plan sends a patch with one to the run-time queue): each kept bus is
    // wired straight from its senders to its kept receives, all made `t a` (Pd delivers a send at once). Pd sends to
    // several receives of one name one after another, the last bound first (`pd_bind` and `bindlist_float`,
    // `src/m_pd.c`); that order is not modelled, so several are taken only where it cannot matter: what each one
    // reaches ([`downstream`]) shares no box with what another reaches. A `;` message whose own outlet or second part
    // also matters is not modelled.
    let mut recv_of: HashMap<String, Vec<usize>> = HashMap::new();
    for n in q.nodes.iter().filter(|n| is_recv(n)) {
        recv_of
            .entry(bus(n)?.to_string())
            .or_default()
            .push(n.index.untyped());
    }
    for rs in recv_of.values().filter(|rs| rs.len() > 1) {
        let reach: Vec<HashSet<usize>> = rs.iter().map(|r| downstream(p, *r, &sink_set)).collect();
        for (i, a) in reach.iter().enumerate() {
            if reach[i + 1..].iter().any(|b| !a.is_disjoint(b)) {
                return None;
            }
        }
    }
    let mut wires: Vec<Edge> = Vec::new();
    for n in q.nodes.iter_mut() {
        let at = n.index;
        let to = |r: usize| Edge {
            src_node: at,
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(r),
            dst_inlet: InletIdx::new(0),
        };
        if is_recv(n) || is_plain_atom(n) {
            n.kind = NodeKind::Object;
            n.name = "t".to_string();
            n.args = vec![Arg::Sym("a".to_string())];
            n.body.clear();
        } else if is_send(n) {
            for r in bus(n).and_then(|nm| recv_of.get(nm)).into_iter().flatten() {
                wires.push(to(*r));
            }
            n.name = "t".to_string();
            n.args = vec![Arg::Sym("a".to_string())];
        } else if is_msg(n) && !remote_names(n).is_empty() {
            let s = n.body.join(" ");
            let parts: Vec<Vec<String>> = s
                .split("\\;")
                .skip(1)
                .map(|part| {
                    part.split_whitespace()
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .filter(|t| t.first().is_some_and(|nm| recv_of.contains_key(nm)))
                .collect();
            if parts.len() != 1
                || p.edges
                    .iter()
                    .any(|e| e.src_node == n.index && keep.contains(&e.dst_node.untyped()))
            {
                return None;
            }
            for r in &recv_of[&parts[0][0]] {
                wires.push(to(*r));
            }
            n.body = parts[0][1..].to_vec();
        }
    }
    q.edges.extend(wires);
    for k in 0..all.len() {
        q.nodes.push(Node {
            index: NodeId::from_untyped(base + k),
            kind: NodeKind::Object,
            name: "print".to_string(),
            // The control plan reads a `print`'s label from its raw tokens.
            args: vec![Arg::Sym(label(k))],
            body: vec![label(k)],
        });
    }
    // An init GUI's load-time send is the control layer's GUI rewrite (`desugar_gui`, as the build applies it after
    // this fold); a copy without one is built as it is.
    if q.nodes.iter().any(is_init_gui) {
        q = pdlang_control::control::desugar_gui(&q);
    }
    let (plan, _) = warn::collect(|| ControlPlan::build(&q));
    let plan = plan.ok()??;
    if !plan.dispatches.is_empty() || plan.timed.is_some() || plan.queue.is_some() {
        return None;
    }
    let mut out: Vec<(usize, Vec<MAtom>)> = Vec::new();
    for op in &plan.root_ops {
        if let CtlOp::Print { label: l, atoms } = op {
            let k = (0..all.len()).find(|k| *l == label(*k))?;
            if k >= sinks.len() {
                if !matches!(atoms.as_slice(), [MAtom::F(_)]) {
                    return None;
                }
            } else {
                out.push((k, atoms.clone()));
            }
        }
    }
    Some(out)
}

/// The boxes a message from box `from` can reach: through connections and from a send (an `s`, a `;` message) to its
/// receives, stopping at a sink's box and at a signal object (what a message does past either is no message order).
fn downstream(p: &Patch, from: usize, sinks: &HashSet<Sink>) -> HashSet<usize> {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut stack = vec![from];
    while let Some(x) = stack.pop() {
        if !seen.insert(x) {
            continue;
        }
        let Some(n) = p.node(NodeId::from_untyped(x)) else {
            continue;
        };
        if x != from && (is_signal(n) || sinks.iter().any(|s| s.0 == x)) {
            continue;
        }
        stack.extend(
            p.edges
                .iter()
                .filter(|e| e.src_node == NodeId::from_untyped(x))
                .map(|e| e.dst_node.untyped()),
        );
        stack.extend(receivers(p, n).iter().map(|r| r.index.untyped()));
    }
    seen
}

/// The boxes that may read or write table `nm` when a message reaches them: a control object (no `s` / `r`, no signal
/// object, whose table access waits for DSP) with an argument that is the name or, as `expr` writes a table, holds
/// `nm[`; and a message box whose outlet part holds the name (it makes the box it feeds use the table: `[read f.wav
/// nm(` into `soundfiler`, `[set nm(` into `tabread`).
fn accessors(p: &Patch, nm: &str) -> HashSet<usize> {
    let indexed = format!("{}[", nm);
    p.nodes
        .iter()
        .filter(|n| match n.kind {
            NodeKind::Object => {
                !is_send(n)
                    && !is_recv(n)
                    && !is_signal(n)
                    && n.args
                        .iter()
                        .any(|a| matches!(a, Arg::Sym(s) if s == nm || s.contains(&indexed)))
            }
            NodeKind::Placeholder => {
                is_msg(n) && msg_parts(n).is_some_and(|parts| parts[0].iter().any(|t| t == nm))
            }
        })
        .map(|n| n.index.untyped())
        .collect()
}

/// The classes whose every inlet but the first only stores what it gets (or, `until`'s, stops the loop) and sends
/// nothing: Pd makes them with `floatinlet_new` / `symbolinlet_new` (`int` / `float`, `select` of one argument,
/// `pack`, `spigot`, `moses`, `src/x_connective.c` :34, :84, :472, :731, :1134, :1195; the binops,
/// `src/x_arithmetic.c`; `tabwrite`, `src/d_array.c:956`; `array get|set|size|sum ...`, `src/x_array.c` :412-547) or,
/// for `until`, a `bang2` inlet that clears its loop (`src/x_connective.c:1229`).
const STORE_INLETS: &[&str] = &[
    "i", "int", "f", "float", "sel", "select", "pack", "spigot", "moses", "+", "-", "*", "/",
    "pow", "max", "min", "==", "!=", ">", "<", ">=", "<=", "&", "&&", "|", "||", "<<", ">>", "%",
    "mod", "div", "tabwrite", "array", "until",
];

/// A message into inlet `inlet` of `n` only stores (or stops), so it is no use of a table ([`STORE_INLETS`]; a
/// `select` of more than one argument has no store inlet).
fn stores_only(n: &Node, inlet: InletIdx) -> bool {
    inlet > InletIdx::new(0)
        && n.kind == NodeKind::Object
        && STORE_INLETS.contains(&n.name.as_str())
        && (!matches!(n.name.as_str(), "sel" | "select") || n.args.len() <= 1)
}

/// Where load time can first reach a use of table `nm` (`access`, [`accessors`]): an inlet of a load-only box that
/// uses it; an inlet a load-only box feeds of a box that is not load-only (an `until`, a `tabwrite`) and that uses
/// the table or reaches a use (through connections and sends, short of a signal object); a load-only `s` or `;`
/// message box one of whose receives is such a box. An inlet that only stores ([`stores_only`]) is none. Each message
/// into one of these comes after every message that reached the table before it, as Pd sends depth first. The
/// table's own senders (`senders`) are left out.
fn access_sinks(
    p: &Patch,
    live: &HashSet<usize>,
    access: &HashSet<usize>,
    senders: &[usize],
) -> Vec<Sink> {
    let none: HashSet<Sink> = HashSet::new();
    let reaches = |x: usize| {
        p.node(NodeId::from_untyped(x))
            .is_some_and(|n| !is_signal(n) || access.contains(&x))
            && downstream(p, x, &none).iter().any(|y| access.contains(y))
    };
    let mut out: Vec<Sink> = Vec::new();
    let add = |s: Sink, out: &mut Vec<Sink>| {
        if !senders.contains(&s.0) && !out.contains(&s) {
            out.push(s);
        }
    };
    for e in p
        .edges
        .iter()
        .filter(|e| live.contains(&e.src_node.untyped()))
    {
        let d = e.dst_node;
        if p.node(d).is_some_and(|n| stores_only(n, e.dst_inlet)) {
            continue;
        }
        if (live.contains(&d.untyped()) && access.contains(&d.untyped()))
            || (!live.contains(&d.untyped()) && reaches(d.untyped()))
        {
            add((d.untyped(), e.dst_inlet), &mut out);
        }
    }
    for n in p.nodes.iter().filter(|n| live.contains(&n.index.untyped())) {
        if receivers(p, n)
            .iter()
            .any(|r| !live.contains(&r.index.untyped()) && reaches(r.index.untyped()))
        {
            add((n.index.untyped(), InletIdx::new(0)), &mut out);
        }
    }
    out
}

/// The creation arguments a load-time `set` gives a `block~`: the last message's floats (up to Pd's four).
fn set_args(msgs: &[Vec<MAtom>]) -> Option<Vec<Arg>> {
    let mut args = None;
    for m in msgs {
        let (MAtom::Sym(head), rest) = m.split_first()? else {
            return None;
        };
        if head != "set" || rest.len() > 4 {
            return None;
        }
        let mut v = Vec::new();
        for a in rest {
            match a {
                MAtom::F(x) if x.is_finite() => v.push(Arg::Num(*x as f64)),
                _ => return None,
            }
        }
        args = Some(v);
    }
    args
}

/// The constant a binop's inlet takes at load: the last single float.
fn last_float(msgs: &[Vec<MAtom>]) -> Option<f32> {
    let mut v = None;
    for m in msgs {
        match m.as_slice() {
            [MAtom::F(x)] => v = Some(*x),
            _ => return None,
        }
    }
    v
}

fn is_signal(n: &Node) -> bool {
    n.name.ends_with('~') || pdlang_front::pdparse::is_sig_let(&n.name)
}

/// libpd / pdlang mode: `p` with what its tables ([`fold_resizes`]) and its reblocked canvases take from load time
/// written in (the module text), and the identity carrier in front of each `tabsend~` of a canvas below one tick
/// (`unit/subtab.rs` `carry`), before any check or plan reads the patch. First each `max~` / `min~` whose right inlet
/// Pd reads as a scalar is tagged (`resolve::tag_pd_scalar_rights`): the region fold below may wire a `sig~` there.
pub(in crate::lower) fn fold(p: &Patch) -> Patch {
    let p = crate::lower::resolve::tag_pd_scalar_rights(p);
    super::subtab::carry(&fold_blocks(&fold_resizes(&p)))
}

/// Every connection into `(d, inlet)` comes from a load-only box or one that never sends, one at least from the first.
fn all_live(
    p: &Patch,
    live: &HashSet<usize>,
    dead: &HashSet<usize>,
    d: usize,
    inlet: InletIdx,
) -> bool {
    let es: Vec<&Edge> = p
        .edges
        .iter()
        .filter(|e| e.dst_node == NodeId::from_untyped(d) && e.dst_inlet == inlet)
        .collect();
    es.iter().any(|e| live.contains(&e.src_node.untyped()))
        && es
            .iter()
            .all(|e| live.contains(&e.src_node.untyped()) || dead.contains(&e.src_node.untyped()))
}

/// The size Pd's `resize N` gives an array (`garray_resize_long`, `src/g_array.c`: the float truncated, at least 1).
/// For several `resize` messages in their load order: the last size, and the smallest one, which bounds the points
/// that survive (each resize keeps only the points below its size; growing again adds zeros).
fn resize_points(msgs: &[Vec<MAtom>]) -> Option<(i64, i64)> {
    let mut n: Option<(i64, i64)> = None;
    for m in msgs {
        match m.as_slice() {
            [MAtom::Sym(h), MAtom::F(x)] if h == "resize" && x.is_finite() => {
                let k = (*x as i64).max(1);
                n = Some((k, n.map_or(k, |(_, least)| least.min(k))));
            }
            _ => return None,
        }
    }
    n
}

/// The points a table of declared size `size` and `#A` values `values` has after the garray messages `seq` in order
/// ([`garrfold::apply`]): Pd's array starts at its size, the `#A` values its first points and the rest 0. `None` when a
/// message is not folded or the size or a value is no number.
fn folded_points(size: &str, values: &[String], seq: &[Vec<MAtom>]) -> Option<Vec<f32>> {
    let n = garrfold::atom_f32(size)? as i64;
    if n < 1 || n as u64 > pdlang_control::control::MAX_TABLE_LEN {
        return None;
    }
    let mut pts: Vec<f32> = values
        .iter()
        .take(n as usize)
        .map(|v| garrfold::atom_f32(v))
        .collect::<Option<_>>()?;
    pts.resize(n as usize, 0.0);
    for m in seq {
        garrfold::apply(&mut pts, m)?;
    }
    Some(pts)
}

/// The classes that never send at once on a message: each sets a clock (`delay`, `pipe`, `src/x_time.c`), so what
/// they send comes after load.
const CLOCK_CLASSES: &[&str] = &["delay", "del", "pipe"];

/// The boxes load time can make send: the load-only boxes ([`load_only`]) and what they reach through connections
/// and sends, short of a clock ([`CLOCK_CLASSES`]), which the walk reaches but does not pass.
fn load_reach(p: &Patch, live: &HashSet<usize>) -> HashSet<usize> {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut stack: Vec<usize> = live.iter().copied().collect();
    while let Some(x) = stack.pop() {
        if !seen.insert(x) {
            continue;
        }
        let Some(n) = p.node(NodeId::from_untyped(x)) else {
            continue;
        };
        if n.kind == NodeKind::Object && CLOCK_CLASSES.contains(&n.name.as_str()) {
            continue;
        }
        stack.extend(
            p.edges
                .iter()
                .filter(|e| e.src_node == NodeId::from_untyped(x))
                .map(|e| e.dst_node.untyped()),
        );
        stack.extend(receivers(p, n).iter().map(|r| r.index.untyped()));
    }
    seen
}

/// A message box's body cut at its `;` separators (the body's `\;` tokens): the outlet part, then each `;` part (its
/// first token the destination). `None` when a token holds a separator inside other text, or a part holds a `,`
/// (several messages to one destination are not modelled here).
fn msg_parts(n: &Node) -> Option<Vec<Vec<String>>> {
    let mut parts: Vec<Vec<String>> = vec![Vec::new()];
    for t in &n.body {
        if t == "\\;" {
            parts.push(Vec::new());
        } else if t.contains("\\;") || t.contains("\\,") {
            return None;
        } else {
            parts.last_mut()?.push(t.clone());
        }
    }
    Some(parts)
}

/// Can the raw destination token `raw` of a `;` part name `nm`? A plain symbol when it is `nm`, a dollar symbol
/// (`\$1-tbl`) when one of its realisations can be ([`pd_dollsym_matches`]: each `$N` any text), a whole `$N` always.
fn may_name(raw: &str, nm: &str) -> bool {
    match restore_raw(raw) {
        Some(Restored::Symbol(s)) => s == nm,
        Some(Restored::DollSym(pat)) => pd_dollsym_matches(&pat, nm),
        Some(Restored::Dollar(_)) => true,
        _ => false,
    }
}

/// The atom raw message-box token `raw` is when the box evaluates with arguments `args` (Pd's `binbuf_eval`,
/// `src/m_binbuf.c`): a float, a symbol, `$N` argument N, a dollar symbol realised (`binbuf_realizedollsym`). `None`
/// for a reference the arguments do not supply (Pd posts an error), `$0`, or a separator.
fn realize(raw: &str, args: &[MAtom]) -> Option<MAtom> {
    match restore_raw(raw)? {
        Restored::Float(v) => Some(MAtom::F(v as f32)),
        Restored::Symbol(s) => Some(dollsym_atom(s)),
        Restored::Dollar(k) => args.get((k as usize).checked_sub(1)?).cloned(),
        Restored::DollSym(s) => pd_realize_dollsym(&s, args).ok().map(dollsym_atom),
        _ => None,
    }
}

/// What load time makes message box `n` send to table `nm`, from the messages it gets at load (`msgs`): per message
/// in order, the messages of its `;` parts whose realised destination is `nm`, and the parts that do. `None` when a
/// message is no bang or list of floats (its arguments are then not modelled), a part's destination does not realise
/// to a symbol, a part to `nm` does not realise, or a part goes to `nm` for one message and elsewhere for another.
fn msg_to_table(n: &Node, msgs: &[Vec<MAtom>], nm: &str) -> Option<(Vec<Vec<MAtom>>, Vec<usize>)> {
    let parts = msg_parts(n)?;
    let mut out: Vec<Vec<MAtom>> = Vec::new();
    let mut to: Option<Vec<usize>> = None;
    for m in msgs {
        let args: &[MAtom] = match m.as_slice() {
            [] | [MAtom::Bang] => &[],
            v if v.iter().all(|a| matches!(a, MAtom::F(_))) => v,
            _ => return None,
        };
        let mut here: Vec<usize> = Vec::new();
        for (k, part) in parts.iter().enumerate().skip(1) {
            let Some(MAtom::Sym(dest)) = realize(part.first()?, args) else {
                return None;
            };
            if dest == nm {
                here.push(k);
                out.push(
                    part[1..]
                        .iter()
                        .map(|t| realize(t, args))
                        .collect::<Option<Vec<_>>>()?,
                );
            }
        }
        if to.as_ref().is_some_and(|t| *t != here) {
            return None;
        }
        to = Some(here);
    }
    Some((out, to.unwrap_or_default()))
}

/// libpd / pdlang mode: an `#X array` whose only messages are `resize N` that load time sends, through `s NAME` boxes
/// and `;` parts of message boxes (each such box fed by load-only boxes alone; a part's destination may be a dollar
/// symbol, `\; \$1-tbl resize \$2`, realised from each message the box gets at load), takes the last N as its size and
/// keeps only the points below the smallest N (Pd's `garray_resize_long` keeps the first points and zeroes the new
/// ones at each resize, `src/g_array.c`). Those `s` boxes are dropped with their connections, and those `;` parts cut
/// from their message boxes (a box left with no part and an empty outlet part is dropped): Pd resizes the array
/// before the first DSP tick, so it is that size throughout and nothing writes it at run time by a message. A message
/// box any of whose `;` parts may name the table (a dollar symbol that can realise to it) and whose load-time
/// messages are not known keeps the table unfolded, and so does a load-time use of the table (its readers and writers,
/// [`access_sinks`]) that Pd runs before a message to it, or a sender that itself reaches a use. Every other array, and
/// every other message to one, is left as it is.
fn fold_resizes(p: &Patch) -> Patch {
    if p.compat.rules().table_model() == TableModel::Hvcc || p.arrays.is_empty() {
        return p.clone();
    }
    // Per table: its `s` boxes and the message boxes with a `;` part that may name it.
    let mut targets: Vec<(String, Vec<usize>, Vec<usize>)> = Vec::new();
    for a in &p.arrays {
        let nm = a.name.as_str();
        if p.arrays.iter().filter(|b| b.name == nm).count() != 1
            || targets.iter().any(|(t, _, _)| t == nm)
        {
            continue;
        }
        let sends: Vec<usize> = p
            .nodes
            .iter()
            .filter(|n| is_send(n) && bus(n) == Some(nm))
            .map(|n| n.index.untyped())
            .collect();
        let msgs: Vec<usize> = p
            .nodes
            .iter()
            .filter(|n| is_msg(n))
            .filter(|n| {
                let s = n.body.join(" ");
                s.split("\\;").skip(1).any(|part| {
                    part.split_whitespace()
                        .next()
                        .is_some_and(|d| may_name(d, nm))
                })
            })
            .map(|n| n.index.untyped())
            .collect();
        if !sends.is_empty() || !msgs.is_empty() {
            targets.push((nm.to_string(), sends, msgs));
        }
    }
    if targets.is_empty() {
        return p.clone();
    }
    let live = load_only(p);
    let dead = dead_nodes(p);
    let reach = load_reach(p, &live);
    let mut q = p.clone();
    // The `;` parts cut, per message box.
    let mut cut: BTreeMap<usize, HashSet<usize>> = BTreeMap::new();
    for (nm, sends, boxes) in targets {
        // The senders load time fires. Another sender may stay when load time cannot make it send (no load-only box
        // reaches it but through a clock): what it sends comes after load, so after these, to the table they leave.
        let at_load = |s: &usize| {
            all_live(p, &live, &dead, *s, InletIdx::new(0))
                && !p.edges.iter().any(|e| {
                    e.dst_node == NodeId::from_untyped(*s) && e.dst_inlet > InletIdx::new(0)
                })
        };
        if sends
            .iter()
            .chain(&boxes)
            .any(|s| !at_load(s) && reach.contains(s))
        {
            continue;
        }
        let sends: Vec<usize> = sends.into_iter().filter(at_load).collect();
        let boxes: Vec<usize> = boxes.into_iter().filter(at_load).collect();
        if sends.is_empty() && boxes.is_empty() {
            continue;
        }
        let senders: Vec<usize> = sends.iter().chain(&boxes).copied().collect();
        let access = accessors(p, &nm);
        // A sender that also reaches a use of the table (a `;` part to a receive that writes it) orders its own parts,
        // which the trace below does not see.
        let none: HashSet<Sink> = HashSet::new();
        if senders.iter().any(|s| {
            downstream(p, *s, &none)
                .iter()
                .any(|y| y != s && access.contains(y))
        }) {
            continue;
        }
        let mut sinks: Vec<Sink> = senders.iter().map(|s| (*s, InletIdx::new(0))).collect();
        sinks.extend(access_sinks(p, &live, &access, &senders));
        let Some(trace) = load_trace(p, &live, &sinks) else {
            continue;
        };
        // The resize is the table's size from the start only when every message to it at load comes before every
        // message that reaches a use of it (Pd's `garray_resize_long` runs when its message arrives).
        let last_sent = trace.iter().rposition(|(k, _)| *k < senders.len());
        let first_use = trace.iter().position(|(k, _)| *k >= senders.len());
        if let (Some(l), Some(u)) = (last_sent, first_use) {
            if u < l {
                continue;
            }
        }
        let mut msgs = vec![Vec::new(); senders.len()];
        for (k, m) in &trace {
            if *k < senders.len() {
                msgs[*k].push(m.clone());
            }
        }
        // What each sender sends the table at load: an `s` all it gets; a message box its parts to the table. A
        // message box that gets nothing at load is not known not to send to it.
        let mut sent: Vec<Vec<Vec<MAtom>>> = msgs[..sends.len()].to_vec();
        let mut parts: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut known = true;
        for (b, m) in boxes.iter().zip(&msgs[sends.len()..]) {
            match p
                .node(NodeId::from_untyped(*b))
                .and_then(|n| msg_to_table(n, m, &nm))
            {
                Some((to_tbl, ks)) if !m.is_empty() => {
                    if !ks.is_empty() {
                        sent.push(to_tbl);
                        parts.push((*b, ks));
                    }
                }
                _ => known = false,
            }
        }
        if !known {
            continue;
        }
        // Only `resize`: the senders run one after another in the load schedule; with more than one, which comes last
        // is not known here, so they must agree.
        let sizes: Vec<Option<(i64, i64)>> = sent.iter().map(|m| resize_points(m)).collect();
        let resized = match sizes.first().copied() {
            Some(Some(s)) if sizes.iter().all(|x| *x == Some(s)) => Some(s),
            _ => None,
        };
        if let Some((n, least)) = resized {
            if let Some(a) = q.arrays.iter_mut().find(|a| a.name == nm) {
                a.size = n.to_string();
                a.values.truncate(least as usize);
            }
        } else {
            // Another method among them: every message to the table, in the trace's (Pd's load) order, run on its
            // declared points ([`garrfold::apply`]).
            let mut seq: Vec<Vec<MAtom>> = Vec::new();
            for (k, m) in &trace {
                if *k < sends.len() {
                    seq.push(m.clone());
                } else if *k < senders.len() {
                    let to_tbl = p
                        .node(NodeId::from_untyped(boxes[*k - sends.len()]))
                        .and_then(|n| msg_to_table(n, std::slice::from_ref(m), &nm));
                    seq.extend(to_tbl.map(|(t, _)| t).unwrap_or_default());
                }
            }
            let only_resize = seq
                .iter()
                .all(|m| resize_points(std::slice::from_ref(m)).is_some());
            let Some(a) = q.arrays.iter_mut().find(|a| a.name == nm) else {
                continue;
            };
            let Some(pts) = (!only_resize)
                .then(|| folded_points(&a.size, &a.values, &seq))
                .flatten()
            else {
                continue;
            };
            a.size = pts.len().to_string();
            a.values = pts.into_iter().map(garrfold::point_text).collect();
        }
        q.edges.retain(|e| {
            !sends.contains(&e.src_node.untyped()) && !sends.contains(&e.dst_node.untyped())
        });
        q.nodes.retain(|x| !sends.contains(&x.index.untyped()));
        for (b, ks) in parts {
            cut.entry(b).or_default().extend(ks);
        }
    }
    // Each message box without its cut parts; one left sending nothing goes with its connections.
    for (b, ks) in &cut {
        let Some(parts) = p.node(NodeId::from_untyped(*b)).and_then(msg_parts) else {
            continue;
        };
        let mut body: Vec<String> = parts[0].clone();
        for (k, part) in parts.iter().enumerate().skip(1) {
            if !ks.contains(&k) {
                body.push("\\;".to_string());
                body.extend(part.iter().cloned());
            }
        }
        if body.is_empty() {
            q.edges.retain(|e| {
                e.src_node != NodeId::from_untyped(*b) && e.dst_node != NodeId::from_untyped(*b)
            });
            q.nodes.retain(|x| x.index != NodeId::from_untyped(*b));
        } else if let Some(x) = q
            .nodes
            .iter_mut()
            .find(|x| x.index == NodeId::from_untyped(*b))
        {
            x.body = body;
        }
    }
    // The load-only boxes that fed only what was dropped (a connection out before, none now, no `;` part) go too.
    loop {
        let gone: Vec<usize> = q
            .nodes
            .iter()
            .filter(|n| {
                live.contains(&n.index.untyped())
                    && remote_names(n).is_empty()
                    && p.edges.iter().any(|e| e.src_node == n.index)
                    && !q.edges.iter().any(|e| e.src_node == n.index)
            })
            .map(|n| n.index.untyped())
            .collect();
        if gone.is_empty() {
            return q;
        }
        q.edges.retain(|e| {
            !gone.contains(&e.src_node.untyped()) && !gone.contains(&e.dst_node.untyped())
        });
        q.nodes.retain(|x| !gone.contains(&x.index.untyped()));
    }
}

/// libpd / pdlang mode: `p` with what its reblocked canvases take from load time written in (the module text).
fn fold_blocks(p: &Patch) -> Patch {
    let blocks: Vec<&Node> = p
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object && n.name == "block~" && canvas_of(n.index.untyped()) != 0
        })
        .collect();
    if p.compat.rules().message_rules() == MessageRules::Hvcc || blocks.is_empty() {
        return p.clone();
    }
    let live = load_only(p);
    let dead = dead_nodes(p);
    let all_live = |d: usize, inlet: InletIdx| all_live(p, &live, &dead, d, inlet);
    // The block~ sinks: every message into the box is load-only (Pd's block~ has one inlet).
    let block_sinks: Vec<Sink> = blocks
        .iter()
        .filter(|b| {
            all_live(b.index.untyped(), InletIdx::new(0))
                && !p
                    .edges
                    .iter()
                    .any(|e| e.dst_node == b.index && e.dst_inlet > InletIdx::new(0))
        })
        .map(|b| (b.index.untyped(), InletIdx::new(0)))
        .collect();
    // The binop sinks of every canvas with a block~ (whether it is a region is known after the block~ fold).
    let binop_sinks: Vec<Sink> = p
        .nodes
        .iter()
        .filter(|d| {
            d.kind == NodeKind::Object
                && FOLD_BINOPS.contains(&d.name.as_str())
                && d.args.len() <= 1
                && blocks.iter().any(|b| {
                    strictly_within(
                        p,
                        canvas_of(d.index.untyped()),
                        canvas_of(b.index.untyped()),
                    )
                })
                && all_live(d.index.untyped(), InletIdx::new(1))
                && !p.edges.iter().any(|e| {
                    e.dst_node == d.index
                        && e.dst_inlet == InletIdx::new(1)
                        && p.node(e.src_node).is_some_and(is_signal)
                })
        })
        .map(|d| (d.index.untyped(), InletIdx::new(1)))
        .collect();
    if block_sinks.is_empty() && binop_sinks.is_empty() {
        return p.clone();
    }
    let sinks: Vec<Sink> = block_sinks.iter().chain(&binop_sinks).copied().collect();
    let Some(msgs) = load_messages(p, &live, &sinks) else {
        return p.clone();
    };
    let mut q = p.clone();
    let mut cut: HashSet<Sink> = HashSet::new();
    for (k, s) in block_sinks.iter().enumerate() {
        if let Some(args) = set_args(&msgs[k]) {
            if let Some(b) = q
                .nodes
                .iter_mut()
                .find(|n| n.index == NodeId::from_untyped(s.0))
            {
                b.args = args;
                cut.insert(*s);
            }
        }
    }
    // The canvases that are regions once the block~ boxes have their load-time arguments.
    let regions: Vec<usize> = q
        .nodes
        .iter()
        .filter(|b| is_region_block(b) && canvas_of(b.index.untyped()) != 0)
        .map(|b| canvas_of(b.index.untyped()))
        .collect();
    let in_region = |i: usize| regions.iter().any(|c| strictly_within(p, canvas_of(i), *c));
    // A new `sig~` takes the next free ordinal of its canvas.
    let mut next: BTreeMap<usize, usize> = BTreeMap::new();
    for n in &p.nodes {
        let e = next.entry(canvas_of(n.index.untyped())).or_insert(0);
        *e = (*e).max(n.index.untyped() % SUB_BASE + 1);
    }
    let mut added: Vec<(Node, Edge)> = Vec::new();
    for (k, s) in binop_sinks.iter().enumerate() {
        if !in_region(s.0) {
            continue;
        }
        let Some(v) = last_float(&msgs[block_sinks.len() + k]) else {
            continue;
        };
        let Some(d) = q
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(s.0))
        else {
            continue;
        };
        if d.args.is_empty() {
            let c = canvas_of(s.0);
            let ord = next.entry(c).or_insert(0);
            if *ord + 1 >= SUB_BASE {
                continue;
            }
            let at = c * SUB_BASE + *ord;
            *ord += 1;
            added.push((
                Node {
                    index: NodeId::from_untyped(at),
                    kind: NodeKind::Object,
                    name: "sig~".to_string(),
                    args: vec![Arg::Num(v as f64)],
                    body: Vec::new(),
                },
                Edge {
                    src_node: NodeId::from_untyped(at),
                    src_outlet: OutletIdx::new(0),
                    dst_node: NodeId::from_untyped(s.0),
                    dst_inlet: InletIdx::new(1),
                },
            ));
        } else {
            d.args = vec![Arg::Num(v as f64)];
        }
        cut.insert(*s);
    }
    if cut.is_empty() {
        return p.clone();
    }
    q.edges
        .retain(|e| !cut.contains(&(e.dst_node.untyped(), e.dst_inlet)));
    // The load-only boxes of a region canvas that had a sink folded, left with no effect: no connection out, no
    // receiver that stays.
    let folded: Vec<usize> = regions
        .iter()
        .copied()
        .filter(|c| cut.iter().any(|s| strictly_within(p, canvas_of(s.0), *c)))
        .collect();
    let mut dropped: HashSet<usize> = HashSet::new();
    loop {
        let gone: Vec<usize> = q
            .nodes
            .iter()
            .filter(|n| {
                // Anywhere else, a box goes when all it fed was a folded sink or a box that went (a `select`
                // chain left feeding nothing is no static schedule: it would be refused for that).
                let outs: Vec<&Edge> = p.edges.iter().filter(|e| e.src_node == n.index).collect();
                let fed_cut = !outs.is_empty()
                    && outs.iter().all(|e| {
                        cut.contains(&(e.dst_node.untyped(), e.dst_inlet))
                            || dropped.contains(&e.dst_node.untyped())
                    });
                live.contains(&n.index.untyped())
                    && (fed_cut
                        || folded
                            .iter()
                            .any(|c| strictly_within(p, canvas_of(n.index.untyped()), *c)))
                    && !q.edges.iter().any(|e| e.src_node == n.index)
                    && receivers(&q, n)
                        .iter()
                        .all(|r| dropped.contains(&r.index.untyped()))
            })
            .map(|n| n.index.untyped())
            .collect();
        if gone.is_empty() {
            break;
        }
        for i in gone {
            dropped.insert(i);
            q.edges.retain(|e| {
                e.src_node != NodeId::from_untyped(i) && e.dst_node != NodeId::from_untyped(i)
            });
            q.nodes.retain(|n| n.index != NodeId::from_untyped(i));
        }
    }
    for (n, e) in added {
        q.nodes.push(n);
        q.edges.push(e);
    }
    q
}
