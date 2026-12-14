//! libpd / pdlang mode: ELSE's `receiver` with a box wired into its inlet, as the loader keeps it
//! (`pdlang_front::pdtree::elsenames::receiver_box`): its creation arguments are its creation names (realised,
//! `-local`-prefixed), the `$0` and the arguments of the canvas environment a symbol into it is realised against, and,
//! with `-local`, the prefix of its own canvas. A receiver with nothing wired into it is the loader's vanilla
//! replacement and never comes here.
//!
//! What the class does (ELSE `Source/Control/receiver.c`, pd-else ea4610c): it keeps two name slots, filled by its
//! creation names, binds them (`pd_bind`) and sends every message sent to a bound name out of its left outlet, a list
//! of one atom as that atom and a list of none as a bang (`receiver_list`); its right outlet fires only in learn mode.
//! Its inlet is a proxy: a `symbol s` with `s` not the empty symbol unbinds both slots, empties the second, realises
//! `s` against the environment (`canvas_realizedollar`), prefixes it with `-local`'s prefix and binds it into the first
//! (`receiver_proxy_symbol`), the newest binding of that name; a list of one or two non-empty symbols does the same
//! for each into its slot (`receiver_proxy_list`, which prefixes the symbol as it came, unrealised); an empty list
//! does nothing; `clear` unbinds and empties both slots; `bang` sends the slots out, `symbol <first>` when only the
//! first is filled, `list <first> <second>` when both are, nothing when neither is (`receiver_proxy_bang`); `learn`,
//! `forget` and `deactivate` drive learn mode; a list of more than two atoms, a float or an empty symbol in a list,
//! a float and any other selector post an error.
//!
//! Lowered on the run-time queue (a patch holding one goes there): one cell per receiver holds the id of the symbol
//! its first slot got last (as it came, not realised), the empty symbol (id 0) until then and [`ER_CLEARED`] once a
//! `clear` emptied it; a run-time id of the empty symbol is not stored. A box that a list of two may fill has a cell
//! of its second slot, the empty symbol while it is empty. The queue's load pass decides the binds. When its probe
//! generations show the inlet reached once, during the load, by one symbol whose id the interval analysis bounds to
//! one name (the rule of a nameless `[s]`'s name, `symvals::pd_load_name_folds`), the box is tagged with that name
//! (`symvals::pd_mark_name_folds`) and binds it, realised and prefixed, from the load on; a second slot's store or a
//! `clear` (a [`symvals::ER_NAME_SET2`](super::symvals::ER_NAME_SET2) recording) rules that out. Every other box
//! whose inlet a symbol or list reaches is tagged with each slot's candidates ([`er_mark_cands`]): the names of the
//! ids the probes' domain of that slot's store holds ([`er_probe_cands`]), the build starting again until the domains
//! with those receives in the graph hold no other name.
//!
//! [`bq_pd_receiver_nodes`] gives the queue's graph a receive per name into the box: each creation name's at the
//! box's own place in Pd's creation order (`plan.rs` `pd_bind_serial`) into [`ER_CREATION_INLET`], which passes a
//! message on only while the first cell holds the empty symbol (no symbol, list or `clear` came yet); the load-time
//! name's after every creation-time receive (`plan.rs` `pd_load_bind_serial`, as `pd_bind` puts the load-time binding
//! at the head of the name's bus) into [`ER_BOUND_INLET`], which passes a message on only once the cell holds that
//! name; each candidate's after every creation-time and load-time receive (`plan.rs` `pd_run_bind_serial`: a re-bind
//! puts the box at the head of the name's bus whenever it happens) into its own inlet from [`ER_CAND_INLET0`] on, the
//! first slot's then the second's, which passes a message on only while that slot's cell holds an id that realises to
//! that name. Both slots holding one name (`list a a`) deliver its messages twice, as Pd's bind list holds the box
//! twice. A name no box of the patch sends to gets no receive: nothing reaches it.
//!
//! Refused by name: a symbol or list whose ids the analysis does not bound, or bounds to a name no candidate holds
//! ([`ELSE_RECEIVER_OPEN_REFUSAL`]), a candidate that another binding made after creation also holds (another
//! re-bound receiver, a receiver or nameless `value` named at load: [`ELSE_RECEIVER_SHARED_REFUSAL`], their order in
//! the bus not modelled), each list ELSE posts an error for ([`ELSE_RECEIVER_LIST_LONG_REFUSAL`],
//! [`ELSE_RECEIVER_LIST_FLOAT_REFUSAL`], [`ELSE_RECEIVER_LIST_EMPTY_REFUSAL`]), a list into a `-local` box one of whose
//! candidates realises to another name ([`ELSE_RECEIVER_LOCAL_LIST_REFUSAL`]), learn mode, a float and any other
//! selector ([`ELSE_RECEIVER_INPUT_REFUSAL`]), and a bound name that is not one plain symbol once realised
//! ([`else_receiver_name_refusal`]). A run-time id of the empty symbol in a list changes what ELSE's does (nothing,
//! or the first slot alone) but not its error post, which the build does not print.

use super::symvals::makefilename::{int_span, needs_escape, MkDoms, MkKind, MKFN_SET_CAP};
use super::symvals::{ER_NAME_SET2, PD_NAME_SET};
use super::{cerr, Arg, Edge, Node, NodeKind, Patch, QAtom, QCond, QSim, QStmt, SymTab, QE, QV};
use pdlang_front::pdtree::elseargs::Frame;
use pdlang_front::pdtree::elsenames;
use std::collections::HashSet;

/// The hidden inlet a receive of one of the box's creation names delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_CREATION_INLET: usize = 1;

/// The hidden inlet the receive of the name the box binds at load delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_BOUND_INLET: usize = 2;

/// The first hidden inlet of a candidate's receive: the `j`-th name of [`er_cand_names`] of the first slot delivers
/// into this plus `j`, the second slot's after all of the first's.
pub(crate) const ER_CAND_INLET0: usize = 3;

/// The first slot's cell once a `clear` emptied it: no symbol's id, nor the empty symbol's (the creation names).
pub(crate) const ER_CLEARED: f32 = -1.0;

/// A receiver's cell of its second slot (`QSim::er_cells`).
const ER_SLOT2: u8 = 0;
/// A receiver's cell of the realised name of its first slot that a bang sends out.
const ER_OUT1: u8 = 1;
/// A receiver's cell of the realised name of its second slot that a bang sends out.
const ER_OUT2: u8 = 2;

/// Each slot's candidate symbols, as stored (not realised), sorted.
pub(crate) type ErSlots = [Vec<String>; 2];

/// The refusal of a symbol into a receiver whose ids the queue's analysis does not bound (code
/// `else-receiver-open`).
pub(crate) const ELSE_RECEIVER_OPEN_REFUSAL: &str =
    "gets a `symbol` into its inlet whose ids the run-time queue's interval analysis does not bound to a finite set \
     of at most 4096 (an id from an open set): pdlang lowers ELSE's `receiver` re-bound by a `symbol` (ELSE's \
     receiver.c `receiver_proxy_symbol`) only over the names of such a set";

/// The refusal of a receiver that a symbol may re-bind to a name another later binding holds (code
/// `else-receiver-shared`).
pub(crate) const ELSE_RECEIVER_SHARED_REFUSAL: &str =
    "may be re-bound by a `symbol` into its inlet to a name that another binding made after the patch's creation \
     also holds (another `receiver` re-bound or named at load, or a nameless `value` named at load): the order of \
     those bindings in the name's bind list (ELSE's receiver.c `receiver_proxy_symbol`, Pd's `pd_bind`) is not \
     modelled";

/// The refusal of learn mode, a float and every other selector into a receiver's inlet (code `else-receiver-input`).
pub(crate) const ELSE_RECEIVER_INPUT_REFUSAL: &str =
    "gets a message into its inlet that is not a `symbol`, a list of one or two symbols, `clear` or `bang`: pdlang \
     lowers ELSE's `receiver` without its learn mode (`learn`, `forget`, `deactivate`), and a float or any other \
     selector makes it post an error (ELSE's receiver.c `receiver_proxy_*`), which is not modelled";

/// The refusal of a list of more than two atoms into a receiver's inlet.
pub(crate) const ELSE_RECEIVER_LIST_LONG_REFUSAL: &str =
    "gets a list of more than two atoms into its inlet, for which ELSE's `receiver` posts `[receiver]: too many name \
     arguments` and binds nothing (receiver.c `receiver_proxy_list`): pdlang does not build a patch that makes it \
     post an error";

/// The refusal of a list with a float into a receiver's inlet.
pub(crate) const ELSE_RECEIVER_LIST_FLOAT_REFUSAL: &str =
    "gets a list holding a float into its inlet, for which ELSE's `receiver` posts `[receiver]: can't take float as a \
     name argument` (receiver.c `receiver_proxy_list`; a float second binds the first name before): pdlang does not \
     build a patch that makes it post an error";

/// The refusal of a list with the empty symbol into a receiver's inlet.
pub(crate) const ELSE_RECEIVER_LIST_EMPTY_REFUSAL: &str =
    "gets a list holding the empty symbol into its inlet, for which ELSE's `receiver` posts `[receiver]: invalid \
     symbol name` (first) or `[receiver]: invalid name symbol` (second, after binding the first; receiver.c \
     `receiver_proxy_list`): pdlang does not build a patch that makes it post an error";

/// The refusal of a list into a `-local` receiver one of whose candidates realises to another name.
pub(crate) const ELSE_RECEIVER_LOCAL_LIST_REFUSAL: &str =
    "is a `-local` receiver that gets a list into its inlet and may be bound to a symbol holding a `$` that realises \
     to another name: ELSE's `receiver` prefixes a list's symbol as it came (receiver.c `receiver_proxy_list`) and a \
     `symbol`'s once realised (`receiver_proxy_symbol`), which pdlang's one cell per slot does not tell apart";

/// The body tag of a receiver whose inlet a symbol or list may re-bind ([`er_mark_cands`]): the tag, then the
/// symbols its first slot may hold, then, when its second may hold any, [`ER_CANDS2_TAG`] and those. The body is
/// otherwise empty or a load-time fold's tag.
const ER_CANDS_TAG: &str = "@pd receiver names";
const ER_CANDS2_TAG: &str = "@pd receiver names 2";

/// The symbols the first slot of a receiver tagged by [`er_mark_cands`] may be re-bound by.
pub(crate) fn er_cands(n: &Node) -> Option<&[String]> {
    match n.body.split_first() {
        Some((t, rest)) if t == ER_CANDS_TAG => Some(
            rest.split(|s| s == ER_CANDS2_TAG)
                .next()
                .unwrap_or_default(),
        ),
        _ => None,
    }
}

/// The symbols the second slot of a receiver tagged by [`er_mark_cands`] may be bound to.
pub(crate) fn er_cands2(n: &Node) -> &[String] {
    match n.body.split_first() {
        Some((t, rest)) if t == ER_CANDS_TAG => {
            match rest.iter().position(|s| s == ER_CANDS2_TAG) {
                Some(i) => &rest[i + 1..],
                None => &[],
            }
        }
        _ => &[],
    }
}

/// `p` with each receiver of `cands` (node, slots) that carries no load-time fold tagged with its slots' symbols.
pub(crate) fn er_mark_cands(p: &Patch, cands: &[(usize, ErSlots)]) -> Patch {
    let mut q = p.clone();
    for n in q.nodes.iter_mut() {
        if super::symvals::pd_marked_fold(n).is_some() || !is_else_receiver(n) {
            continue;
        }
        if let Some((_, [s1, s2])) = cands.iter().find(|(i, _)| *i == n.index) {
            let second = (!s2.is_empty()).then_some(ER_CANDS2_TAG.to_string());
            n.body = std::iter::once(ER_CANDS_TAG.to_string())
                .chain(s1.iter().cloned())
                .chain(second)
                .chain(s2.iter().cloned())
                .collect();
        }
    }
    q
}

/// The non-empty symbols of the ids the domain `doms` gives the store `kind` of receiver `node`'s inlet: `Ok(None)`
/// when it has none (no probe reached it), `Err(())` when the domain is open (unbounded, or wider than
/// `MKFN_SET_CAP`).
fn er_dom_names(
    doms: &MkDoms,
    syms: &SymTab,
    node: usize,
    kind: MkKind,
) -> Result<Option<Vec<String>>, ()> {
    let Some(iv) = doms.get(&(node, kind)) else {
        return Ok(None);
    };
    let names = syms.names();
    let (a, b) = int_span(iv, 4_294_967_296.0)
        .filter(|(a, b)| {
            *a >= 0 && (*b as usize) < names.len() && ((*b - *a) as usize) < MKFN_SET_CAP
        })
        .ok_or(())?;
    let v = names[a as usize..=b as usize]
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect();
    Ok(Some(v))
}

/// The candidates of the receivers of `p` that carry no load-time fold, from a probe's domains `doms` and its symbol
/// table: per box and slot the symbols [`er_dom_names`] gives, when it bounds them and they are not all the box's tag
/// holds already, joined with that tag; `None` when every box's tag holds its symbols.
pub(crate) fn er_probe_cands(
    p: &Patch,
    doms: &MkDoms,
    syms: &SymTab,
) -> Option<Vec<(usize, ErSlots)>> {
    let mut grew = false;
    let mut v = Vec::new();
    for n in p.nodes.iter().filter(|n| is_else_receiver(n)) {
        if super::symvals::pd_marked_fold(n).is_some() {
            continue;
        }
        let mut slots: ErSlots = [
            er_cands(n).unwrap_or_default().to_vec(),
            er_cands2(n).to_vec(),
        ];
        for (all, kind) in slots.iter_mut().zip([PD_NAME_SET, ER_NAME_SET2]) {
            let old = all.len();
            if let Ok(Some(found)) = er_dom_names(doms, syms, n.index, kind) {
                all.extend(found);
            }
            all.sort();
            all.dedup();
            grew |= all.len() > old;
        }
        if slots.iter().any(|s| !s.is_empty()) {
            v.push((n.index, slots));
        }
    }
    grew.then_some(v)
}

/// The distinct names a receiver binds for its candidate symbols `syms` ([`er_bound_name`]), in order of first
/// appearance, each with the symbols that realise to it.
pub(crate) fn er_cand_names(
    n: &Node,
    b: &ErBox,
    syms: &[String],
) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut v: Vec<(String, Vec<String>)> = Vec::new();
    for s in syms {
        let r = er_bound_name(n, b, s)?;
        match v.iter_mut().find(|(x, _)| *x == r) {
            Some((_, ss)) => ss.push(s.clone()),
            None => v.push((r, vec![s.clone()])),
        }
    }
    Ok(v)
}

/// The refusal of a name bound at load that is not one plain symbol once realised.
fn else_receiver_name_refusal(s: &str, r: &str) -> String {
    format!(
        "binds `{}` at load (realised `{}`), which is not one plain symbol (it holds a space, `;`, `,`, `\\` or a `$` \
         and a digit: a `$k` past the canvas's creation arguments stays `$k`): pdlang lowers ELSE's `receiver` only \
         with names that realise to one",
        s, r
    )
}

/// Is `n` an ELSE `receiver` the loader kept for the control layer (the module doc)?
pub(crate) fn is_else_receiver(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == elsenames::RECEIVER_CLASS
}

/// What a kept receiver box carries (the module doc).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ErBox {
    /// The creation names, realised and prefixed, first name first.
    pub(crate) names: Vec<String>,
    /// The canvas environment a symbol into the inlet is realised against.
    pub(crate) env: Frame,
    /// `-local`'s prefix of the box's own canvas.
    pub(crate) prefix: Option<String>,
}

/// The [`ErBox`] of a kept receiver box `n`.
pub(crate) fn er_box(n: &Node) -> Result<ErBox, String> {
    let text = |a: &Arg| match a {
        Arg::Num(v) => super::symvals::makefilename::g_text(*v as f32),
        Arg::Sym(s) => s.clone(),
    };
    let bad = || cerr(n, "is not a box the loader wrote (internal)");
    let k = n.args.first().and_then(Arg::as_num).ok_or_else(bad)? as usize;
    let names: Vec<String> = n
        .args
        .get(1..1 + k)
        .ok_or_else(bad)?
        .iter()
        .map(text)
        .collect();
    let zero = n.args.get(1 + k).and_then(Arg::as_num).ok_or_else(bad)?;
    let m = n.args.get(2 + k).and_then(Arg::as_num).ok_or_else(bad)? as usize;
    let args: Vec<String> = n
        .args
        .get(3 + k..3 + k + m)
        .ok_or_else(bad)?
        .iter()
        .map(text)
        .collect();
    let prefix = n.args.get(3 + k + m).map(text);
    Ok(ErBox {
        names,
        env: Frame {
            zero: zero as u32,
            args,
        },
        prefix,
    })
}

/// The name a receiver binds for the symbol `s` into its inlet (`receiver_proxy_symbol`): `s` realised against the
/// environment, then prefixed; refused when that is not one plain symbol.
pub(crate) fn er_bound_name(n: &Node, b: &ErBox, s: &str) -> Result<String, String> {
    let r = elsenames::realize(s, &b.env);
    let r = match &b.prefix {
        Some(p) => format!("{}{}", p, r),
        None => r,
    };
    if needs_escape(&r) || !elsenames::plain_name(&r) {
        return Err(cerr(n, &else_receiver_name_refusal(s, &r)));
    }
    Ok(r)
}

/// The queue's graph (libpd / pdlang mode): per kept receiver a generated `[r <name>]` into it for each creation name
/// (into [`ER_CREATION_INLET`], bound at the box's own place in Pd's creation order), for a box the load pass
/// tagged, for the name it binds at load (into [`ER_BOUND_INLET`], the `j`-th such box at the load-time bind serial
/// `pd_load_bind_serial(k0 + j)`), and for a box tagged with candidates, for each name each slot's realise to (into
/// [`ER_CAND_INLET0`] plus its place in the slots' [`er_cand_names`], at a run-time bind serial), each only for a
/// name in `sent` (`None`: every name). A candidate name that another box's load-time or candidate receive, or a
/// nameless `value`'s load-time receive (build_queue.rs `bq_pd_vfold_nodes`, already in `p`), also takes is refused
/// ([`ELSE_RECEIVER_SHARED_REFUSAL`]). Returns the load-time binds it made.
pub(crate) fn bq_pd_receiver_nodes(
    p: &mut Patch,
    sent: Option<&HashSet<String>>,
    k0: usize,
) -> Result<usize, String> {
    let boxes: Vec<Node> = p
        .nodes
        .iter()
        .filter(|n| is_else_receiver(n))
        .cloned()
        .collect();
    let is_sent = |s: &str| sent.is_none_or(|t| t.contains(s));
    // Each slot's candidate names of a box, the first slot's then the second's.
    let cand_names = |n: &Node, b: &ErBox| -> Result<Vec<(String, Vec<String>)>, String> {
        let mut v = er_cand_names(n, b, er_cands(n).unwrap_or_default())?;
        v.extend(er_cand_names(n, b, er_cands2(n))?);
        Ok(v)
    };
    // Each box's names bound after creation that get a receive: (box, name, re-bound while running?).
    let mut later: Vec<(usize, String, bool)> = p
        .nodes
        .iter()
        .filter(|n| {
            n.name == "r"
                && n.body.len() == 3
                && n.body[0] == super::msg::GUI_GEN_TAG
                && n.body[1] == "vfold"
        })
        .filter_map(|n| match n.args.first() {
            Some(Arg::Sym(s)) => Some((usize::MAX, s.clone(), false)),
            _ => None,
        })
        .collect();
    for n in &boxes {
        let b = er_box(n)?;
        if let Some(s) = super::symvals::pd_marked_fold(n).filter(|s| !s.is_empty()) {
            later.push((n.index, er_bound_name(n, &b, s)?, false));
        }
        for (r, _) in cand_names(n, &b)? {
            later.push((n.index, r, true));
        }
    }
    later.retain(|(_, s, _)| is_sent(s));
    for (i, s, run) in &later {
        if *run && later.iter().any(|(j, t, _)| j != i && t == s) {
            let n = boxes
                .iter()
                .find(|n| n.index == *i)
                .expect("a receiver box");
            return Err(cerr(n, ELSE_RECEIVER_SHARED_REFUSAL));
        }
    }
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let mut k = k0;
    let mut run = 0;
    for n in &boxes {
        let b = er_box(n)?;
        let mut recv = |p: &mut Patch, name: &str, serial: usize, inlet: usize| {
            if sent.is_some_and(|s| !s.contains(name)) {
                return;
            }
            p.nodes.push(Node {
                index: next,
                kind: NodeKind::Object,
                name: "r".to_string(),
                args: vec![Arg::Sym(name.to_string())],
                body: vec![
                    super::msg::GUI_GEN_TAG.to_string(),
                    "receiver".to_string(),
                    serial.to_string(),
                ],
            });
            p.edges.push(Edge {
                src_node: next,
                src_outlet: 0,
                dst_node: n.index,
                dst_inlet: inlet,
            });
            next += 1;
        };
        for name in &b.names {
            recv(p, name, n.index, ER_CREATION_INLET);
        }
        // a tag of the empty name: set once at load by an id the probes have not yet bounded, bound to no name
        if let Some(s) = super::symvals::pd_marked_fold(n).filter(|s| !s.is_empty()) {
            let name = er_bound_name(n, &b, s)?;
            recv(
                p,
                &name,
                super::plan::pd_load_bind_serial(k),
                ER_BOUND_INLET,
            );
            k += 1;
        }
        for (j, (name, _)) in cand_names(n, &b)?.into_iter().enumerate() {
            if is_sent(&name) {
                recv(
                    p,
                    &name,
                    super::plan::pd_run_bind_serial(run),
                    ER_CAND_INLET0 + j,
                );
                run += 1;
            }
        }
    }
    Ok(k - k0)
}

/// A message into a receiver's inlet (Pd's `pd_typedmess` on the proxy class: a `symbol` reaches its symbol method,
/// a list its list method, a bang its bang method, every other selector its named method or an error).
enum ErIn {
    /// The symbols a `symbol` (one) or a list (one or two, `true`) binds, first slot first.
    Bind(Vec<QAtom>, bool),
    /// Nothing: the empty symbol, which `receiver_proxy_symbol` ignores, or an empty list.
    Empty,
    Clear,
    Bang,
    /// A list ELSE posts an error for: its refusal.
    Refused(&'static str),
    Other,
}

/// What the message `msg` into a receiver's inlet is ([`ErIn`]; a method's extra arguments are dropped, as
/// `pd_typedmess` drops them).
fn er_in(msg: &[QAtom]) -> ErIn {
    let name = |a: &QAtom| matches!(a, QAtom::Sym(_) | QAtom::Id(_));
    let empty = |a: &QAtom| matches!(a, QAtom::Sym(x) if x.is_empty());
    match msg {
        [QAtom::Sym(s)] if s == "symbol" => ErIn::Empty,
        [QAtom::Sym(s), a, ..] if s == "symbol" && empty(a) => ErIn::Empty,
        [QAtom::Sym(s), a, ..] if s == "symbol" && name(a) => ErIn::Bind(vec![a.clone()], false),
        [QAtom::Sym(s)] if s == "list" => ErIn::Empty,
        [QAtom::Sym(s), rest @ ..] if s == "list" => match rest {
            // in ELSE's order: the length, then each atom, first to last
            [_, _, _, ..] => ErIn::Refused(ELSE_RECEIVER_LIST_LONG_REFUSAL),
            [QAtom::F(_), ..] => ErIn::Refused(ELSE_RECEIVER_LIST_FLOAT_REFUSAL),
            [a, ..] if empty(a) => ErIn::Refused(ELSE_RECEIVER_LIST_EMPTY_REFUSAL),
            [_, QAtom::F(_)] => ErIn::Refused(ELSE_RECEIVER_LIST_FLOAT_REFUSAL),
            [_, a] if empty(a) => ErIn::Refused(ELSE_RECEIVER_LIST_EMPTY_REFUSAL),
            [a] if name(a) => ErIn::Bind(vec![a.clone()], true),
            [a, b] if name(a) && name(b) => ErIn::Bind(vec![a.clone(), b.clone()], true),
            _ => ErIn::Other,
        },
        // a list headed by a float (its `list` selector implied)
        [QAtom::F(_), _, _, ..] => ErIn::Refused(ELSE_RECEIVER_LIST_LONG_REFUSAL),
        [QAtom::F(_), _] => ErIn::Refused(ELSE_RECEIVER_LIST_FLOAT_REFUSAL),
        [QAtom::Sym(s), ..] if s == "clear" => ErIn::Clear,
        [QAtom::Bang] => ErIn::Bang,
        [QAtom::Sym(s), ..] if s == "bang" => ErIn::Bang,
        _ => ErIn::Other,
    }
}

/// The message a receiver sends out of its left outlet for `msg` delivered on a bound name (`receiver_list`: a list
/// of one atom as that atom, of none as a bang; every other message as it is).
fn er_out(msg: &[QAtom]) -> Vec<QAtom> {
    match msg {
        [QAtom::Sym(s)] if s == "list" => vec![QAtom::Bang],
        [QAtom::Sym(s), a @ QAtom::F(_)] if s == "list" => vec![a.clone()],
        [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_))] if s == "list" => {
            vec![QAtom::Sym("symbol".into()), a.clone()]
        }
        _ => msg.to_vec(),
    }
}

impl QSim<'_> {
    /// A message into ELSE's `receiver` as the loader keeps it, on the run-time queue (the module doc above).
    pub(in crate::control) fn pd_else_receiver_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let c = self.cell(node, 0.0);
        let fold = super::symvals::pd_marked_fold(n).map(str::to_string);
        match inlet {
            0 => match er_in(msg) {
                ErIn::Empty => Ok(()),
                ErIn::Other => Err(cerr(n, ELSE_RECEIVER_INPUT_REFUSAL)),
                ErIn::Refused(t) => Err(cerr(n, t)),
                ErIn::Bind(atoms, list) => self.er_bind(node, n, c, &atoms, list, fold, out),
                ErIn::Clear => {
                    if self.mkfn.probe {
                        self.mkfn_probe(node, ER_NAME_SET2, &QV::K(0.0), None, out)?;
                    }
                    self.push(out, QStmt::Store(c, QV::K(ER_CLEARED)))?;
                    if !er_cands2(n).is_empty() {
                        let c2 = self.er_cell(node, ER_SLOT2);
                        self.push(out, QStmt::Store(c2, QV::K(0.0)))?;
                    }
                    Ok(())
                }
                ErIn::Bang => self.er_bang(node, n, c, fold, out, depth),
            },
            ER_CREATION_INLET | ER_BOUND_INLET => {
                let want = match (inlet, &fold) {
                    (ER_BOUND_INLET, Some(s)) => self.syms.intern(s),
                    (ER_BOUND_INLET, None) => return Ok(()),
                    _ => 0,
                };
                let v = self.let_(out, QE::Load(c))?;
                let mut b = Vec::new();
                self.emit(node, 0, &er_out(msg), &mut b, depth)?;
                self.push(
                    out,
                    QStmt::If(QCond::BitsEq(v, (want as f32).to_bits()), b, Vec::new()),
                )
            }
            j if j >= ER_CAND_INLET0 => {
                let b = er_box(n)?;
                let first = er_cand_names(n, &b, er_cands(n).unwrap_or_default())?;
                let k = j - ER_CAND_INLET0;
                let (cell, syms) = match first.get(k) {
                    Some((_, s)) => (c, s.clone()),
                    None => {
                        let second = er_cand_names(n, &b, er_cands2(n))?;
                        let (_, s) = second.get(k - first.len()).ok_or_else(|| {
                            cerr(n, &format!("`receiver` has no inlet {}", inlet))
                        })?;
                        (self.er_cell(node, ER_SLOT2), s.clone())
                    }
                };
                let v = self.let_(out, QE::Load(cell))?;
                let mut cases = Vec::with_capacity(syms.len());
                for s in &syms {
                    let id = self.syms.intern(s);
                    let mut b = Vec::new();
                    self.emit(node, 0, &er_out(msg), &mut b, depth)?;
                    cases.push((id, b));
                }
                self.id_chain(&v, cases, Vec::new(), out)
            }
            _ => Err(cerr(n, &format!("`receiver` has no inlet {}", inlet))),
        }
    }

    /// Receiver `node`'s cell of `use_` ([`ER_SLOT2`], [`ER_OUT1`], [`ER_OUT2`]; the empty symbol at creation).
    fn er_cell(&mut self, node: usize, use_: u8) -> u32 {
        if let Some(c) = self.er_cells.get(&(node, use_)) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.push(0.0);
        self.er_cells.insert((node, use_), c);
        c
    }

    /// A `symbol` (`list` false) or a list of one or two symbols `atoms` into receiver `node` (first slot's cell
    /// `c`): each into its slot, a second slot the box has emptied by one symbol; nothing for a first symbol that is
    /// the empty one (a run-time id of it).
    #[allow(clippy::too_many_arguments)]
    fn er_bind(
        &mut self,
        node: usize,
        n: &Node,
        c: u32,
        atoms: &[QAtom],
        list: bool,
        fold: Option<String>,
        out: &mut Vec<QStmt>,
    ) -> Result<(), String> {
        let vs: Vec<QV> = atoms.iter().map(|a| self.sym_qv(a)).collect();
        if list {
            let b = er_box(n)?;
            if b.prefix.is_some() {
                let mut ss: Vec<&str> = er_cands(n)
                    .unwrap_or_default()
                    .iter()
                    .map(String::as_str)
                    .collect();
                ss.extend(er_cands2(n).iter().map(String::as_str));
                ss.extend(atoms.iter().filter_map(|a| match a {
                    QAtom::Sym(s) => Some(s.as_str()),
                    _ => None,
                }));
                if ss.iter().any(|s| elsenames::realize(s, &b.env) != *s) {
                    return Err(cerr(n, ELSE_RECEIVER_LOCAL_LIST_REFUSAL));
                }
            }
        }
        let kinds = [PD_NAME_SET, ER_NAME_SET2];
        if self.mkfn.probe {
            for (v, kind) in vs.iter().zip(kinds) {
                self.mkfn_probe(node, kind, v, None, out)?;
            }
        } else if fold.is_none() {
            let slots = [
                er_cands(n).unwrap_or_default().to_vec(),
                er_cands2(n).to_vec(),
            ];
            for ((_, kind), cands) in vs.iter().zip(kinds).zip(&slots) {
                self.er_cands_check(node, n, kind, cands)?;
            }
        }
        let mut st = vec![QStmt::Store(c, vs[0].clone())];
        if !er_cands2(n).is_empty() {
            let c2 = self.er_cell(node, ER_SLOT2);
            st.push(QStmt::Store(c2, vs.get(1).cloned().unwrap_or(QV::K(0.0))));
        }
        match &vs[0] {
            _ if fold.is_some() => {}
            QV::K(x) if x.to_bits() == 0 => return Ok(()),
            QV::K(_) => {}
            v @ QV::L(_) => {
                // a run-time id of the empty symbol, which ELSE's `receiver` does not bind
                return self.push(out, QStmt::If(QCond::BitsEq(v.clone(), 0), Vec::new(), st));
            }
        }
        for s in st {
            self.push(out, s)?;
        }
        Ok(())
    }

    /// A bang into receiver `node` (first slot's cell `c`): its slots out of its left outlet (`receiver_proxy_bang`):
    /// the creation names while the cell holds the empty symbol, nothing once cleared, else the first slot's realised
    /// name and, when the second holds one, that.
    fn er_bang(
        &mut self,
        node: usize,
        n: &Node,
        c: u32,
        fold: Option<String>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let b = er_box(n)?;
        let sym = |s: &str| QAtom::Sym(s.to_string());
        let v1 = self.let_(out, QE::Load(c))?;
        let mut made = Vec::new();
        match b.names.as_slice() {
            [] => {}
            [x] => self.emit(node, 0, &[sym("symbol"), sym(x)], &mut made, depth)?,
            [x, y, ..] => self.emit(node, 0, &[sym("list"), sym(x), sym(y)], &mut made, depth)?,
        }
        let mut main = Vec::new();
        let a1 = match fold.as_deref() {
            Some(s) if !s.is_empty() => sym(&er_bound_name(n, &b, s)?),
            _ => {
                let cands = er_cands(n).unwrap_or_default().to_vec();
                self.er_realised(node, n, &b, ER_OUT1, &v1, &cands, &mut main)?
            }
        };
        let cands2 = er_cands2(n).to_vec();
        if cands2.is_empty() {
            self.emit(node, 0, &[sym("symbol"), a1], &mut main, depth)?;
        } else {
            let c2 = self.er_cell(node, ER_SLOT2);
            let v2 = self.let_(&mut main, QE::Load(c2))?;
            let mut one = Vec::new();
            self.emit(node, 0, &[sym("symbol"), a1.clone()], &mut one, depth)?;
            let mut two = Vec::new();
            let a2 = self.er_realised(node, n, &b, ER_OUT2, &v2, &cands2, &mut two)?;
            self.emit(node, 0, &[sym("list"), a1, a2], &mut two, depth)?;
            self.push(&mut main, QStmt::If(QCond::BitsEq(v2, 0), one, two))?;
        }
        self.nstmt += 1;
        let rest = vec![QStmt::If(
            QCond::BitsEq(v1.clone(), ER_CLEARED.to_bits()),
            Vec::new(),
            main,
        )];
        self.push(out, QStmt::If(QCond::BitsEq(v1, 0), made, rest))
    }

    /// The realised name a slot holding the id `v` (one of the symbols `cands`) binds, as an atom: the id itself when
    /// every candidate realises to itself, else the id of its realised name, which a chain over the candidates stores
    /// into receiver `node`'s cell `use_` first.
    #[allow(clippy::too_many_arguments)]
    fn er_realised(
        &mut self,
        node: usize,
        n: &Node,
        b: &ErBox,
        use_: u8,
        v: &QV,
        cands: &[String],
        out: &mut Vec<QStmt>,
    ) -> Result<QAtom, String> {
        let mut cases = Vec::with_capacity(cands.len());
        let mut same = true;
        for s in cands {
            let r = er_bound_name(n, b, s)?;
            same &= r == *s;
            let id = self.syms.intern(&r);
            cases.push((self.syms.intern(s), id));
        }
        if same {
            return Ok(QAtom::Id(v.clone()));
        }
        let t = self.er_cell(node, use_);
        let cases = cases
            .into_iter()
            .map(|(s, r)| (s, vec![QStmt::Store(t, QV::K(r as f32))]))
            .collect();
        self.id_chain(v, cases, Vec::new(), out)?;
        Ok(QAtom::Id(self.let_(out, QE::Load(t))?))
    }

    /// Refuse a symbol into slot `kind` of receiver `node` (no load-time fold) whose ids the final domain does not
    /// bound, or bounds to a symbol the slot's candidates `cands` lack ([`ELSE_RECEIVER_OPEN_REFUSAL`];
    /// [`er_probe_cands`] makes the candidates of the same domain, so the second is a guard).
    fn er_cands_check(
        &self,
        node: usize,
        n: &Node,
        kind: MkKind,
        cands: &[String],
    ) -> Result<(), String> {
        let open = || cerr(n, ELSE_RECEIVER_OPEN_REFUSAL);
        let found = er_dom_names(&self.mkfn.doms, &self.syms, node, kind)
            .map_err(|_| open())?
            .ok_or_else(open)?;
        if found.iter().any(|s| !cands.contains(s)) {
            return Err(open());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "elsereceiver_tests.rs"]
mod elsereceiver_tests;
