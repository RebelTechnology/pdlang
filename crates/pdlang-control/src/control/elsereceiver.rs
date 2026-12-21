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
//! `forget` and `deactivate` drive learn mode (below); a list of more than two atoms, a float or an empty symbol in
//! a list, a float and any other selector post an error.
//!
//! Learn mode: `learn` sets it and binds the box to its root's link name, which every ELSE `sender` pings before each
//! message with its first name (sender.c `sender_ping`; the loader's replacement sends it to
//! [`elsenames::LINK_NAME`], `pdtree/elsenames.rs`); `deactivate` leaves it, unbinding the link name; `forget` does
//! the same, then `clear`s and sends `symbol none` out of the right (learn) outlet. A ping in learn mode re-binds the
//! box to its symbol as a `symbol` into the inlet does (an empty one binds nothing), sends the symbol out of the
//! learn outlet, then leaves learn mode (`receiver_anything`). Lowered with one learn cell per box, 1 in learn mode,
//! and a receive of the link name into [`ER_LEARN_INLET`] that passes the ping on only while it is 1.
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
//! A candidate name that another box also binds after creation (re-bound too, or named at load) is a shared name:
//! the order of its bindings is the order the boxes bound it in, known only while the patch runs ([`er_sets`]). Each
//! slot of such a box has a rank cell, its place in the order of the slots linked to it through shared names, 0 the
//! newest binding; every bind of the slot (a re-bind to the name it holds too, as `pd_bind` puts the box at the head
//! again) moves it to 0 and the slots ranked before it one place on. The first of the name's bindings to get the
//! message delivers it to them all, a selection newest first over their ranks, each while its slot holds the name;
//! the others' receives do nothing. A load-time named box's bind is ranked the same way, at the load.
//!
//! Refused by name: a symbol or list whose ids the analysis does not bound, or bounds to a name no candidate holds
//! ([`ELSE_RECEIVER_OPEN_REFUSAL`]), a candidate a nameless `value` named at load also takes
//! ([`ELSE_RECEIVER_VALUE_SHARED_REFUSAL`]), more than [`ER_SET_CAP`] slots linked through shared names
//! ([`ELSE_RECEIVER_SET_CAP_REFUSAL`]), each list ELSE posts an error for ([`ELSE_RECEIVER_LIST_LONG_REFUSAL`],
//! [`ELSE_RECEIVER_LIST_FLOAT_REFUSAL`], [`ELSE_RECEIVER_LIST_EMPTY_REFUSAL`]), a list into a `-local` box one of whose
//! candidates realises to another name ([`ELSE_RECEIVER_LOCAL_LIST_REFUSAL`]), a float and any other selector
//! ([`ELSE_RECEIVER_INPUT_REFUSAL`]), and a bound name that is not one plain symbol once realised
//! ([`else_receiver_name_refusal`]). In learn mode: a second box fed `learn` ([`ELSE_RECEIVER_LEARNERS_REFUSAL`]), a
//! learner in a patch holding a `knob` ([`ELSE_RECEIVER_KNOB_REFUSAL`]), a `learn` into a box that may be in learn
//! mode already ([`ELSE_RECEIVER_RELEARN_REFUSAL`]), `learn`, `forget`, `deactivate` or a ping while a ping is
//! delivered ([`ELSE_RECEIVER_PING_REFUSAL`]), and a ping whose atom is a float ([`ELSE_RECEIVER_PING_FLOAT_REFUSAL`]). A run-time id of the empty symbol in a list changes what ELSE's does (nothing,
//! or the first slot alone) but not its error post, which the build does not print. A box re-bound or cleared while
//! a message to a name it held is being delivered is not modelled: Pd's `pd_unbind` frees the bind list element
//! the delivery stands on (`src/m_pd.c` at f009fd8d).

use super::symvals::makefilename::{int_span, needs_escape, MkDoms, MkKind, MKFN_SET_CAP};
use super::symvals::{ER_LEARN_SET, ER_NAME_SET2, PD_NAME_SET};
use super::{cerr, Arg, Edge, Node, NodeKind, Patch, QAtom, QCond, QSim, QStmt, SymTab, QE, QV};
use crate::control::CellId;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdtree::elseargs::Frame;
use pdlang_front::pdtree::elsenames;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The hidden inlet a receive of one of the box's creation names delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_CREATION_INLET: usize = 1;

/// The hidden inlet the receive of the name the box binds at load delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_BOUND_INLET: usize = 2;

/// The hidden inlet the receive of the link name delivers a sender's ping into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_LEARN_INLET: usize = 3;

/// The first hidden inlet of a candidate's receive: the `j`-th name of [`er_cand_names`] of the first slot delivers
/// into this plus `j`, the second slot's after all of the first's.
pub(crate) const ER_CAND_INLET0: usize = 4;

/// The first slot's cell once a `clear` emptied it: no symbol's id, nor the empty symbol's (the creation names).
pub(crate) const ER_CLEARED: f32 = -1.0;

/// A receiver's cell of its second slot (`QSim::er_cells`).
const ER_SLOT2: u8 = 0;
/// A receiver's cell of the realised name of its first slot that a bang sends out.
const ER_OUT1: u8 = 1;
/// A receiver's cell of the realised name of its second slot that a bang sends out.
const ER_OUT2: u8 = 2;
/// A receiver's rank cell of its first slot ([`er_sets`]); the second slot's is the next use.
const ER_RANK0: u8 = 3;
/// A receiver's learn-mode cell: 1 in learn mode, 0 at creation and out of it.
const ER_LEARN: u8 = 5;

/// The most receiver slots linked through shared names ([`er_sets`]): a send to a shared name of `k` bindings
/// computes each one's place with `k - 1` compares and delivers to each at each of the `k` places, so the code grows
/// with `k^2`, and a bind updates every rank of its set.
pub(crate) const ER_SET_CAP: usize = 8;

/// Each slot's candidate symbols, as stored (not realised), sorted.
pub(crate) type ErSlots = [Vec<String>; 2];

/// The refusal of a symbol into a receiver whose ids the queue's analysis does not bound (code
/// `else-receiver-open`).
pub(crate) const ELSE_RECEIVER_OPEN_REFUSAL: &str =
    "gets a `symbol` into its inlet whose ids the run-time queue's interval analysis does not bound to a finite set \
     of at most 4096 (an id from an open set): pdlang lowers ELSE's `receiver` re-bound by a `symbol` (ELSE's \
     receiver.c `receiver_proxy_symbol`) only over the names of such a set";

/// The refusal of a receiver that a symbol may re-bind to a name a nameless `value` takes at load (code
/// `else-receiver-value`).
pub(crate) const ELSE_RECEIVER_VALUE_SHARED_REFUSAL: &str =
    "may be re-bound by a `symbol` into its inlet to a name that a nameless `value` takes at load: the value's \
     binding takes a message to the name silently, seen only by a read of the value, and its place among the \
     receiver's bindings in the name's bind list (Pd's `pd_bind`) is not modelled";

/// The refusal of more than [`ER_SET_CAP`] receiver slots linked through shared names (code `else-receiver-set`).
pub(crate) const ELSE_RECEIVER_SET_CAP_REFUSAL: &str =
    "is one of more than 8 `receiver` name slots linked through names that more than one of them may be bound to \
     after the patch's creation: pdlang orders a name's bindings by when they were made, at run time, with code that \
     grows with the square of their count, and lowers at most 8 such slots";

/// The refusal of a float and every other selector into a receiver's inlet (code `else-receiver-input`).
pub(crate) const ELSE_RECEIVER_INPUT_REFUSAL: &str =
    "gets a message into its inlet that is not a `symbol`, a list of one or two symbols, `clear`, `bang`, `learn`, \
     `forget` or `deactivate`: a float or any other selector makes ELSE's `receiver` post an error (ELSE's \
     receiver.c `receiver_proxy_*`), which is not modelled";

/// The refusal of a second receiver fed `learn` (code `else-receiver-learners`).
pub(crate) const ELSE_RECEIVER_LEARNERS_REFUSAL: &str =
    "gets `learn` into its inlet, as another `receiver` of the patch does: two receivers in learn mode bind the link \
     name together, and a ping that makes the first leave learn mode unbinds it while Pd's bind list delivers to it \
     (src/m_pd.c `bindlist_anything`, `pd_unbind`), which is undefined; pdlang lowers learn mode for one receiver \
     per patch";

/// The refusal of a learner in a patch holding a `knob` (code `else-receiver-knob`).
pub(crate) const ELSE_RECEIVER_KNOB_REFUSAL: &str =
    "gets `learn` into its inlet in a patch holding a `knob`: ELSE's `knob` pings the link name with its send name \
     when banged (knob.c `knob_ping`), which pdlang's lowering of `else/knob`, a float box between its receive and \
     send names, does not do";

/// The refusal of a `learn` into a receiver that may be in learn mode already (code `else-receiver-relearn`).
pub(crate) const ELSE_RECEIVER_RELEARN_REFUSAL: &str =
    "gets `learn` into its inlet where the run-time queue's interval analysis does not show it out of learn mode: a \
     second `learn` binds the link name twice (receiver.c `receiver_proxy_learn`), and the next ping unbinds one of \
     them while Pd's bind list delivers to it (src/m_pd.c `bindlist_anything`, `pd_unbind`), which is undefined";

/// The refusal of a learn-mode message or a ping while a ping is delivered (code `else-receiver-ping`).
pub(crate) const ELSE_RECEIVER_PING_REFUSAL: &str =
    "gets `learn`, `forget`, `deactivate` or a sender's ping while a ping to the link name is delivered (from its \
     learn outlet on): ELSE's `receiver` leaves learn mode and unbinds the link name after its learn outlet fires \
     (receiver.c `receiver_anything`), so the box would be left bound to it, or unbound twice, which is not modelled";

/// The refusal of a `learn` no message box or argument of the patch spells (code `else-receiver-learn-made`).
pub(crate) const ELSE_RECEIVER_LEARN_MADE_REFUSAL: &str =
    "gets a `learn` that no message box or creation argument of the patch spells (one made while the patch runs): \
     pdlang gives a receiver its binding of the link name only in a patch that spells `learn`";

/// The refusal of a ping whose atom is a float (code `else-receiver-ping`).
pub(crate) const ELSE_RECEIVER_PING_FLOAT_REFUSAL: &str =
    "gets a ping from a `-local` sender whose first name, realised, Pd reads as a float: pdlang sends the ping as a \
     `symbol` message, which cannot carry it";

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
pub(crate) fn er_mark_cands(p: &Patch, cands: &[(NodeId, ErSlots)]) -> Patch {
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
    node: NodeId,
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
) -> Option<Vec<(NodeId, ErSlots)>> {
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
) -> Result<Vec<(String, Vec<String>)>, Diag> {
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
pub(crate) fn er_box(n: &Node) -> Result<ErBox, Diag> {
    let text = |a: &Arg| match a {
        Arg::Num(v) => super::symvals::makefilename::g_text(*v as f32),
        Arg::Sym(s) => s.clone(),
    };
    let bad = || cerr::<Diag>(n, "is not a box the loader wrote (internal)");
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
pub(crate) fn er_bound_name(n: &Node, b: &ErBox, s: &str) -> Result<String, Diag> {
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

/// One binding of a shared name: the box, its slot (0 the first) and the hidden inlet its receive of the name
/// delivers into ([`ER_BOUND_INLET`] for a load-time named box, else [`ER_CAND_INLET0`] plus its place).
type ErBind = (NodeId, usize, usize);

/// A receiver's name slot: the box and its slot (0 the first).
type ErSlot = (NodeId, usize);

/// The shared names of a patch's receivers ([`er_sets`]).
#[derive(Debug, Default)]
pub(crate) struct ErSets {
    /// Per shared name its bindings, by box then slot; the first one's receive delivers to them all.
    groups: Vec<Vec<ErBind>>,
    /// Per (box, slot) of a shared name: the slots linked to it through shared names (its set, sorted) and its place
    /// in them, its rank before any bind.
    sets: HashMap<ErSlot, (Rc<Vec<ErSlot>>, usize)>,
}

impl ErSets {
    /// The bindings of the shared name whose receive delivers into `inlet` of box `node`.
    fn group_of(&self, node: NodeId, inlet: InletIdx) -> Option<&[ErBind]> {
        self.groups
            .iter()
            .find(|g| g.iter().any(|&(i, _, j)| i == node && j == inlet.index()))
            .map(Vec::as_slice)
    }
}

/// The shared names of the receivers of `p`: each name `sent` holds that a box re-bindable to it while the patch
/// runs (a candidate) and another box (a candidate too, or one named at load) may be bound to after creation, with
/// the sets of slots those names link. Refused: a candidate that a nameless `value` named at load (build_queue.rs
/// `bq_pd_vfold_nodes`, already in `p`) also takes ([`ELSE_RECEIVER_VALUE_SHARED_REFUSAL`]), a set of more than
/// [`ER_SET_CAP`] slots ([`ELSE_RECEIVER_SET_CAP_REFUSAL`]).
pub(crate) fn er_sets(p: &Patch, sent: &dyn Fn(&str) -> bool) -> Result<ErSets, Diag> {
    let vfold: HashSet<&str> = p
        .nodes
        .iter()
        .filter(|n| {
            n.name == "r"
                && n.body.len() == 3
                && n.body[0] == super::msg::GUI_GEN_TAG
                && n.body[1] == "vfold"
        })
        .filter_map(|n| match n.args.first() {
            Some(Arg::Sym(s)) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    // every binding made after creation of a sent name: (name, binding, made while running?)
    let mut binds: Vec<(String, ErBind, bool)> = Vec::new();
    for n in p.nodes.iter().filter(|n| is_else_receiver(n)) {
        let b = er_box(n)?;
        if let Some(s) = super::symvals::pd_marked_fold(n).filter(|s| !s.is_empty()) {
            binds.push((
                er_bound_name(n, &b, s)?,
                (n.index, 0, ER_BOUND_INLET),
                false,
            ));
        }
        let first = er_cand_names(n, &b, er_cands(n).unwrap_or_default())?;
        let second = er_cand_names(n, &b, er_cands2(n))?;
        let k = first.len();
        for (j, (r, _)) in first.into_iter().enumerate() {
            binds.push((r, (n.index, 0, ER_CAND_INLET0 + j), true));
        }
        for (j, (r, _)) in second.into_iter().enumerate() {
            binds.push((r, (n.index, 1, ER_CAND_INLET0 + k + j), true));
        }
    }
    binds.retain(|(s, _, _)| sent(s));
    let node = |i: NodeId| p.node(i).expect("a receiver box");
    let mut sets = ErSets::default();
    let mut names: Vec<&str> = Vec::new();
    for (s, _, _) in &binds {
        if !names.contains(&s.as_str()) {
            names.push(s);
        }
    }
    for s in names {
        let of: Vec<(ErBind, bool)> = binds
            .iter()
            .filter(|(t, _, _)| t == s)
            .map(|(_, b, run)| (*b, *run))
            .collect();
        let Some(&((i, _, _), _)) = of.iter().find(|(_, run)| *run) else {
            continue;
        };
        if vfold.contains(s) {
            return Err(cerr(node(i), ELSE_RECEIVER_VALUE_SHARED_REFUSAL));
        }
        if of.iter().all(|((j, _, _), _)| *j == i) {
            continue;
        }
        let mut g: Vec<ErBind> = of.into_iter().map(|(b, _)| b).collect();
        g.sort();
        sets.groups.push(g);
    }
    // the sets: the slots the groups link, joined until no two sets share a slot
    let mut parts: Vec<Vec<ErSlot>> = Vec::new();
    for g in &sets.groups {
        let mut part: Vec<ErSlot> = g.iter().map(|&(i, k, _)| (i, k)).collect();
        let (linked, rest): (Vec<_>, Vec<_>) = parts
            .into_iter()
            .partition(|q| q.iter().any(|u| part.contains(u)));
        part.extend(linked.into_iter().flatten());
        part.sort();
        part.dedup();
        parts = rest;
        parts.push(part);
    }
    for part in parts {
        if part.len() > ER_SET_CAP {
            return Err(cerr(node(part[0].0), ELSE_RECEIVER_SET_CAP_REFUSAL));
        }
        let part = Rc::new(part);
        for (k, u) in part.iter().enumerate() {
            sets.sets.insert(*u, (part.clone(), k));
        }
    }
    Ok(sets)
}

/// The queue's graph (libpd / pdlang mode): per kept receiver a generated `[r <name>]` into it for each creation name
/// (into [`ER_CREATION_INLET`], bound at the box's own place in Pd's creation order), for a box the load pass
/// tagged, for the name it binds at load (into [`ER_BOUND_INLET`], the `j`-th such box at the load-time bind serial
/// `pd_load_bind_serial(k0 + j)`), and for a box tagged with candidates, for each name each slot's realise to (into
/// [`ER_CAND_INLET0`] plus its place in the slots' [`er_cand_names`], at a run-time bind serial), each only for a
/// name in `sent` (`None`: every name). The receives of a shared name ([`er_sets`], whose refusals it raises) are
/// all at the head of its bus: the first one delivers to every binding of the name in their run-time order. Returns
/// the load-time binds it made.
pub(crate) fn bq_pd_receiver_nodes(
    p: &mut Patch,
    sent: Option<&HashSet<String>>,
    k0: usize,
) -> Result<usize, Diag> {
    let boxes: Vec<Node> = p
        .nodes
        .iter()
        .filter(|n| is_else_receiver(n))
        .cloned()
        .collect();
    let is_sent = |s: &str| sent.is_none_or(|t| t.contains(s));
    // Each slot's candidate names of a box, the first slot's then the second's.
    let cand_names = |n: &Node, b: &ErBox| -> Result<Vec<(String, Vec<String>)>, Diag> {
        let mut v = er_cand_names(n, b, er_cands(n).unwrap_or_default())?;
        v.extend(er_cand_names(n, b, er_cands2(n))?);
        Ok(v)
    };
    er_sets(p, &is_sent)?;
    let learn = er_may_learn(p);
    let mut next = p.next_id();
    let mut k = k0;
    let mut run = 0;
    for n in &boxes {
        let b = er_box(n)?;
        let mut recv = |p: &mut Patch, name: &str, serial: usize, inlet: InletIdx| {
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
                src_outlet: OutletIdx::new(0),
                dst_node: n.index,
                dst_inlet: inlet,
            });
            next = next.succ();
        };
        for name in &b.names {
            recv(p, name, n.index.untyped(), InletIdx::new(ER_CREATION_INLET));
        }
        // a tag of the empty name: set once at load by an id the probes have not yet bounded, bound to no name
        if let Some(s) = super::symvals::pd_marked_fold(n).filter(|s| !s.is_empty()) {
            let name = er_bound_name(n, &b, s)?;
            recv(
                p,
                &name,
                super::plan::pd_load_bind_serial(k),
                InletIdx::new(ER_BOUND_INLET),
            );
            k += 1;
        }
        for (j, (name, _)) in cand_names(n, &b)?.into_iter().enumerate() {
            if is_sent(&name) {
                recv(
                    p,
                    &name,
                    super::plan::pd_run_bind_serial(run),
                    InletIdx::new(ER_CAND_INLET0 + j),
                );
                run += 1;
            }
        }
        if learn && is_sent(elsenames::LINK_NAME) {
            recv(
                p,
                elsenames::LINK_NAME,
                super::plan::pd_run_bind_serial(run),
                InletIdx::new(ER_LEARN_INLET),
            );
            run += 1;
        }
    }
    Ok(k - k0)
}

/// May a receiver of `p` be fed `learn`: does a message box or an object's arguments hold the symbol `learn`? A
/// receiver gets a receive of the link name only then; a `learn` that reaches one where this is false (made while the
/// patch runs) is refused ([`ELSE_RECEIVER_LEARN_MADE_REFUSAL`]).
pub(crate) fn er_may_learn(p: &Patch) -> bool {
    p.nodes.iter().any(|n| {
        (n.name == "msg" && n.body.iter().any(|t| t == "learn"))
            || (n.kind == NodeKind::Object
                && n.args
                    .iter()
                    .any(|a| matches!(a, Arg::Sym(s) if s == "learn")))
    })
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
    Learn,
    Forget,
    Deactivate,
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
        [QAtom::Sym(s), ..] if s == "learn" => ErIn::Learn,
        [QAtom::Sym(s), ..] if s == "forget" => ErIn::Forget,
        [QAtom::Sym(s), ..] if s == "deactivate" => ErIn::Deactivate,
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
        node: NodeId,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let c = self.cell(node.untyped(), 0.0);
        let fold = super::symvals::pd_marked_fold(n).map(str::to_string);
        match inlet.index() {
            0 => match er_in(msg) {
                ErIn::Empty => Ok(()),
                ErIn::Other => Err(cerr(n, ELSE_RECEIVER_INPUT_REFUSAL)),
                ErIn::Refused(t) => Err(cerr(n, t)),
                ErIn::Bind(atoms, list) => self.er_bind(node, n, c, &atoms, list, fold, out),
                ErIn::Clear => self.er_clear(node, n, c, out),
                ErIn::Bang => self.er_bang(node, n, c, fold, out, depth),
                ErIn::Learn => self.er_learn(node, n, out),
                ErIn::Deactivate | ErIn::Forget => {
                    if self.er_in_ping {
                        return Err(cerr(n, ELSE_RECEIVER_PING_REFUSAL));
                    }
                    let l = self.er_cell(node, ER_LEARN);
                    self.push(out, QStmt::Store(l, QV::K(0.0)))?;
                    if matches!(er_in(msg), ErIn::Forget) {
                        self.er_clear(node, n, c, out)?;
                        let none = [QAtom::Sym("symbol".into()), QAtom::Sym("none".into())];
                        self.emit(node.untyped(), OutletIdx::new(1), &none, out, depth)?;
                    }
                    Ok(())
                }
            },
            ER_CREATION_INLET => self.er_deliver(node, n, inlet, msg, out, depth),
            ER_LEARN_INLET => self.er_ping(node, n, c.untyped(), msg, fold, out, depth),
            j if j == ER_BOUND_INLET || j >= ER_CAND_INLET0 => {
                let sets = self.er_sets_q()?;
                match sets.group_of(node, InletIdx::new(j)) {
                    Some(g) if g[0].0 == node && g[0].2 == j => {
                        self.er_deliver_shared(g, msg, out, depth)
                    }
                    Some(_) => Ok(()),
                    None => self.er_deliver(node, n, inlet, msg, out, depth),
                }
            }
            _ => Err(
                cerr::<Diag>(n, &format!("`receiver` has no inlet {}", inlet)).code(Code::HvccPort),
            ),
        }
    }

    /// The shared names of the patch's receivers ([`er_sets`]), each name a generated receive takes counted sent
    /// (as [`bq_pd_receiver_nodes`] made them), computed once.
    fn er_sets_q(&mut self) -> Result<Rc<ErSets>, Diag> {
        if let Some(s) = &self.er_sets {
            return Ok(s.clone());
        }
        let sent: HashSet<&str> = self
            .p
            .nodes
            .iter()
            .filter(|n| {
                n.name == "r"
                    && n.body.len() == 3
                    && n.body[0] == super::msg::GUI_GEN_TAG
                    && n.body[1] == "receiver"
            })
            .filter_map(|n| match n.args.first() {
                Some(Arg::Sym(s)) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        let s = Rc::new(er_sets(self.p, &|t| sent.contains(t))?);
        self.er_sets = Some(s.clone());
        Ok(s)
    }

    /// Slot `slot` of receiver `node`'s rank cell, its place in its set before any bind ([`er_sets`]).
    fn er_rank_cell(&mut self, sets: &ErSets, node: NodeId, slot: usize) -> CellId {
        let init = sets.sets.get(&(node, slot)).map_or(0, |(_, k)| *k);
        CellId::from_untyped(self.er_cell_init(node, ER_RANK0 + slot as u8, init as f32))
    }

    /// A bind of slot `slot` of receiver `node`, when the slot is in a set ([`er_sets`]): its rank becomes 0 and each
    /// slot of the set ranked before it moves one place on.
    fn er_rank_bind(
        &mut self,
        node: NodeId,
        slot: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let sets = self.er_sets_q()?;
        let Some((set, _)) = sets.sets.get(&(node, slot)) else {
            return Ok(());
        };
        let me = self.er_rank_cell(&sets, node, slot);
        let r = self.let_(out, QE::Load(me))?;
        for &(i, k) in set.iter().filter(|u| **u != (node, slot)) {
            let c = self.er_rank_cell(&sets, i, k);
            let v = self.let_(out, QE::Load(c))?;
            let lt = self.let_(out, QE::Bin(super::BinOp::Lt, v.clone(), r.clone()))?;
            let mut on = Vec::new();
            let w = self.let_(&mut on, QE::Bin(super::BinOp::Add, v, QV::K(1.0)))?;
            self.push(&mut on, QStmt::Store(c, w))?;
            self.push(out, QStmt::If(QCond::NonZero(lt), on, Vec::new()))?;
        }
        self.push(out, QStmt::Store(me, QV::K(0.0)))
    }

    /// `msg` on a shared name to its bindings `g` ([`er_sets`]), newest first: each one's place is the count of the
    /// others ranked before it, and at each place the binding there delivers it while its slot holds the name.
    fn er_deliver_shared(
        &mut self,
        g: &[ErBind],
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let sets = self.er_sets_q()?;
        let mut rank = Vec::with_capacity(g.len());
        for &(i, k, _) in g {
            let c = self.er_rank_cell(&sets, i, k);
            rank.push(self.let_(out, QE::Load(c))?);
        }
        let mut place = Vec::with_capacity(g.len());
        for (a, ra) in rank.iter().enumerate() {
            let mut acc: Option<QV> = None;
            for (_, rb) in rank.iter().enumerate().filter(|(b, _)| *b != a) {
                let lt = self.let_(out, QE::Bin(super::BinOp::Lt, rb.clone(), ra.clone()))?;
                acc = Some(match acc {
                    None => lt,
                    Some(s) => self.let_(out, QE::Bin(super::BinOp::Add, s, lt))?,
                });
            }
            place.push(acc.unwrap_or(QV::K(0.0)));
        }
        for q in 0..g.len() {
            for (&(i, _, j), at) in g.iter().zip(&place) {
                let p = self.p;
                let n = p.node(i).ok_or_else(|| format!("control: no node {}", i))?;
                let mut b = Vec::new();
                self.er_deliver(i, n, InletIdx::new(j), msg, &mut b, depth)?;
                self.push(
                    out,
                    QStmt::If(
                        QCond::BitsEq(at.clone(), (q as f32).to_bits()),
                        b,
                        Vec::new(),
                    ),
                )?;
            }
        }
        Ok(())
    }

    /// `msg` on a name into hidden inlet `inlet` of receiver `node` ([`bq_pd_receiver_nodes`]): out of its left
    /// outlet while the box holds the name that inlet is for.
    fn er_deliver(
        &mut self,
        node: NodeId,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let c = self.cell(node.untyped(), 0.0);
        let fold = super::symvals::pd_marked_fold(n).map(str::to_string);
        match inlet.index() {
            ER_CREATION_INLET | ER_BOUND_INLET => {
                let want = match (inlet.index(), &fold) {
                    (ER_BOUND_INLET, Some(s)) => self.syms.intern(s),
                    (ER_BOUND_INLET, None) => return Ok(()),
                    _ => 0,
                };
                let v = self.let_(out, QE::Load(c))?;
                let mut b = Vec::new();
                self.emit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &er_out(msg),
                    &mut b,
                    depth,
                )?;
                Ok(self.push(
                    out,
                    QStmt::If(QCond::BitsEq(v, (want as f32).to_bits()), b, Vec::new()),
                )?)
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
                            cerr::<Diag>(n, &format!("`receiver` has no inlet {}", inlet))
                                .code(Code::HvccPort)
                        })?;
                        (self.er_cell(node, ER_SLOT2), s.clone())
                    }
                };
                let v = self.let_(out, QE::Load(cell))?;
                let mut cases = Vec::with_capacity(syms.len());
                for s in &syms {
                    let id = self.syms.intern(s);
                    let mut b = Vec::new();
                    self.emit(
                        node.untyped(),
                        OutletIdx::new(0),
                        &er_out(msg),
                        &mut b,
                        depth,
                    )?;
                    cases.push((id, b));
                }
                self.id_chain(&v, cases, Vec::new(), out)
            }
            _ => Err(
                cerr::<Diag>(n, &format!("`receiver` has no inlet {}", inlet)).code(Code::HvccPort),
            ),
        }
    }

    /// Receiver `node`'s cell of `use_` ([`ER_SLOT2`], [`ER_OUT1`], [`ER_OUT2`], a rank; 0, the empty symbol, at
    /// creation).
    fn er_cell(&mut self, node: NodeId, use_: u8) -> CellId {
        CellId::from_untyped(self.er_cell_init(node, use_, 0.0))
    }

    /// A `clear` into receiver `node` (first slot's cell `c`): both slots emptied until the next `symbol` or list
    /// (`receiver_proxy_clear`).
    fn er_clear(
        &mut self,
        node: NodeId,
        n: &Node,
        c: CellId,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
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

    /// A `learn` into receiver `node`: learn mode (`receiver_proxy_learn`), refused for a second learner, beside a
    /// `knob`, while a ping is delivered and where the box may be in learn mode already (the learn cell's domain the
    /// probe generations record, [`ER_LEARN_SET`]).
    fn er_learn(&mut self, node: NodeId, n: &Node, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        if self.er_in_ping {
            return Err(cerr(n, ELSE_RECEIVER_PING_REFUSAL));
        }
        if !er_may_learn(self.p) {
            return Err(cerr(n, ELSE_RECEIVER_LEARN_MADE_REFUSAL));
        }
        // a `knob` box, or a box the GUI desugaring made of one
        let knob = |m: &Node| {
            (m.kind == NodeKind::Object && m.name == "knob")
                || (m.body.len() >= 2
                    && m.body[0] == super::msg::GUI_GEN_TAG
                    && m.body[1] == "knob")
        };
        if self.p.nodes.iter().any(knob) {
            return Err(cerr(n, ELSE_RECEIVER_KNOB_REFUSAL));
        }
        match self.er_learner {
            Some(o) if o != node.untyped() => return Err(cerr(n, ELSE_RECEIVER_LEARNERS_REFUSAL)),
            _ => self.er_learner = Some(node.untyped()),
        }
        let l = self.er_cell(node, ER_LEARN);
        let v = self.let_(out, QE::Load(l))?;
        if self.mkfn.probe {
            self.mkfn_probe(node, ER_LEARN_SET, &v, None, out)?;
        } else {
            let out_of_mode = self
                .mkfn
                .doms
                .get(&(node, ER_LEARN_SET))
                .is_some_and(|iv| int_span(iv, 2.0) == Some((0, 0)));
            if !out_of_mode {
                return Err(cerr(n, ELSE_RECEIVER_RELEARN_REFUSAL));
            }
        }
        self.push(out, QStmt::Store(l, QV::K(1.0)))
    }

    /// A sender's ping `msg` (`symbol <its first name>`) on the link name into receiver `node` (first slot's cell
    /// `c`): in learn mode a re-bind to the name as a `symbol` into the inlet makes, none for the empty symbol, the
    /// symbol out of the learn outlet, then out of learn mode (`receiver_anything`).
    #[allow(clippy::too_many_arguments)]
    fn er_ping(
        &mut self,
        node: NodeId,
        n: &Node,
        c: u32,
        msg: &[QAtom],
        fold: Option<String>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if self.er_in_ping {
            return Err(cerr(n, ELSE_RECEIVER_PING_REFUSAL));
        }
        let atom = match msg {
            [QAtom::Sym(s)] if s == "symbol" => QAtom::Sym(String::new()),
            [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_))] if s == "symbol" => a.clone(),
            [QAtom::Sym(s), QAtom::F(_), ..] if s == "symbol" => {
                return Err(cerr(n, ELSE_RECEIVER_PING_FLOAT_REFUSAL))
            }
            _ => {
                return Err(cerr(
                    n,
                    "gets a message on the link name that is not a sender's ping (internal)",
                ))
            }
        };
        let l = self.er_cell(node, ER_LEARN);
        let v = self.let_(out, QE::Load(l))?;
        let mut b = Vec::new();
        self.er_in_ping = true;
        let r = self.er_learned(node, n, c, &atom, l, fold, &mut b, depth);
        self.er_in_ping = false;
        r?;
        self.push(
            out,
            QStmt::If(QCond::BitsEq(v, 1f32.to_bits()), b, Vec::new()),
        )
    }

    /// [`Self::er_ping`]'s learn: the re-bind to `atom`, `atom` out of the learn outlet, the learn cell `l` 0.
    #[allow(clippy::too_many_arguments)]
    fn er_learned(
        &mut self,
        node: NodeId,
        n: &Node,
        c: u32,
        atom: &QAtom,
        l: CellId,
        fold: Option<String>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if !matches!(atom, QAtom::Sym(s) if s.is_empty()) {
            self.er_bind(
                node,
                n,
                CellId::new(c),
                std::slice::from_ref(atom),
                false,
                fold,
                out,
            )?;
        }
        let m = [QAtom::Sym("symbol".into()), atom.clone()];
        self.emit(node.untyped(), OutletIdx::new(1), &m, out, depth)?;
        self.push(out, QStmt::Store(l, QV::K(0.0)))
    }

    /// Receiver `node`'s cell of `use_`, `init` at creation.
    fn er_cell_init(&mut self, node: NodeId, use_: u8, init: f32) -> u32 {
        if let Some(c) = self.er_cells.get(&(node.untyped(), use_)) {
            return (*c).untyped();
        }
        let c = CellId::new(self.cells.len() as u32);
        self.cells.push(init);
        self.er_cells.insert((node.untyped(), use_), c);
        c.untyped()
    }

    /// A `symbol` (`list` false) or a list of one or two symbols `atoms` into receiver `node` (first slot's cell
    /// `c`): each into its slot, a second slot the box has emptied by one symbol; nothing for a first symbol that is
    /// the empty one (a run-time id of it).
    #[allow(clippy::too_many_arguments)]
    fn er_bind(
        &mut self,
        node: NodeId,
        n: &Node,
        c: CellId,
        atoms: &[QAtom],
        list: bool,
        fold: Option<String>,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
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
                let v = v.clone();
                for k in 0..vs.len() {
                    self.er_rank_bind(node, k, &mut st)?;
                }
                return self.push(out, QStmt::If(QCond::BitsEq(v, 0), Vec::new(), st));
            }
        }
        for s in st {
            self.push(out, s)?;
        }
        for k in 0..vs.len() {
            self.er_rank_bind(node, k, out)?;
        }
        Ok(())
    }

    /// A bang into receiver `node` (first slot's cell `c`): its slots out of its left outlet (`receiver_proxy_bang`):
    /// the creation names while the cell holds the empty symbol, nothing once cleared, else the first slot's realised
    /// name and, when the second holds one, that.
    fn er_bang(
        &mut self,
        node: NodeId,
        n: &Node,
        c: CellId,
        fold: Option<String>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let b = er_box(n)?;
        let sym = |s: &str| QAtom::Sym(s.to_string());
        let v1 = self.let_(out, QE::Load(c))?;
        let mut made = Vec::new();
        match b.names.as_slice() {
            [] => {}
            [x] => self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[sym("symbol"), sym(x)],
                &mut made,
                depth,
            )?,
            [x, y, ..] => self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[sym("list"), sym(x), sym(y)],
                &mut made,
                depth,
            )?,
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
            self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[sym("symbol"), a1],
                &mut main,
                depth,
            )?;
        } else {
            let c2 = self.er_cell(node, ER_SLOT2);
            let v2 = self.let_(&mut main, QE::Load(c2))?;
            let mut one = Vec::new();
            self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[sym("symbol"), a1.clone()],
                &mut one,
                depth,
            )?;
            let mut two = Vec::new();
            let a2 = self.er_realised(node, n, &b, ER_OUT2, &v2, &cands2, &mut two)?;
            self.emit(
                node.untyped(),
                OutletIdx::new(0),
                &[sym("list"), a1, a2],
                &mut two,
                depth,
            )?;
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
        node: NodeId,
        n: &Node,
        b: &ErBox,
        use_: u8,
        v: &QV,
        cands: &[String],
        out: &mut Vec<QStmt>,
    ) -> Result<QAtom, Diag> {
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
        node: NodeId,
        n: &Node,
        kind: MkKind,
        cands: &[String],
    ) -> Result<(), Diag> {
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
