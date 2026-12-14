//! libpd / pdlang mode: ELSE's `receiver` with a box wired into its inlet, as the loader keeps it
//! (`pdlang_front::pdtree::elsenames::receiver_box`): its creation arguments are its creation names (realised,
//! `-local`-prefixed), the `$0` and the arguments of the canvas environment a symbol into it is realised against, and,
//! with `-local`, the prefix of its own canvas. A receiver with nothing wired into it is the loader's vanilla
//! replacement and never comes here.
//!
//! What the class does (ELSE `Source/Control/receiver.c`, pd-else ea4610c): it binds its creation names at creation
//! (`pd_bind`) and sends every message sent to a bound name out of its left outlet, a list of one atom as that atom
//! and a list of none as a bang (`receiver_list`); its right outlet fires only in learn mode. Its inlet is a proxy:
//! a `symbol s` with `s` not the empty symbol unbinds every bound name, realises `s` against the environment
//! (`canvas_realizedollar`), prefixes it with `-local`'s prefix and binds it (`receiver_proxy_symbol`), the newest
//! binding of that name; a list re-binds one or two names, `clear` unbinds them, `bang` sends them out, `learn`,
//! `forget` and `deactivate` drive learn mode, and a float or any other selector posts an error.
//!
//! Lowered on the run-time queue (a patch holding one goes there): one cell per receiver holds the id of the symbol
//! its inlet got last, the empty symbol (id 0) until then; a run-time id of the empty symbol is not stored. The
//! queue's load pass decides the binds. When its probe generations show the inlet reached once, during the load, by
//! one symbol whose id the interval analysis bounds to one name (the rule of a nameless `[s]`'s name,
//! `symvals::pd_load_name_folds`), the box is tagged with that name (`symvals::pd_mark_name_folds`) and binds it,
//! realised and prefixed, from the load on. Every other box whose inlet a symbol reaches (more than once, or while
//! the patch runs) is tagged with its candidates ([`er_mark_cands`]): the names of the ids the probes' domain of its
//! inlet holds ([`er_probe_cands`]), the build starting again until the domains with those receives in the graph
//! hold no other name.
//!
//! [`bq_pd_receiver_nodes`] gives the queue's graph a receive per name into the box: each creation name's at the
//! box's own place in Pd's creation order (`plan.rs` `pd_bind_serial`) into [`ER_CREATION_INLET`], which passes a
//! message on only while the cell holds the empty symbol; the load-time name's after every creation-time receive
//! (`plan.rs` `pd_load_bind_serial`, as `pd_bind` puts the load-time binding at the head of the name's bus) into
//! [`ER_BOUND_INLET`], which passes a message on only once the cell holds that name; each candidate's after every
//! creation-time and load-time receive (`plan.rs` `pd_run_bind_serial`: a re-bind puts the box at the head of the
//! name's bus whenever it happens) into its own inlet from [`ER_CAND_INLET0`] on, which passes a message on only while
//! the cell holds an id that realises to that name. A name no box of the patch sends to gets no receive: nothing
//! reaches it.
//!
//! Refused by name: a symbol whose ids the analysis does not bound, or bounds to a name no candidate holds
//! ([`ELSE_RECEIVER_OPEN_REFUSAL`]), a candidate that another binding made after creation also holds (another
//! re-bound receiver, a receiver or nameless `value` named at load: [`ELSE_RECEIVER_SHARED_REFUSAL`], their order in
//! the bus not modelled), every other message into its inlet ([`ELSE_RECEIVER_INPUT_REFUSAL`]), and a bound name that
//! is not one plain symbol once realised ([`else_receiver_name_refusal`]).

use super::symvals::makefilename::{int_span, needs_escape, MkDoms, MKFN_SET_CAP};
use super::symvals::PD_NAME_SET;
use super::{cerr, Arg, Edge, Node, NodeKind, Patch, QAtom, QCond, QSim, QStmt, SymTab, QE, QV};
use pdlang_front::pdtree::elseargs::Frame;
use pdlang_front::pdtree::elsenames;
use std::collections::HashSet;

/// The hidden inlet a receive of one of the box's creation names delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_CREATION_INLET: usize = 1;

/// The hidden inlet the receive of the name the box binds at load delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_BOUND_INLET: usize = 2;

/// The first hidden inlet of a candidate's receive: the `j`-th name of [`er_cand_names`] delivers into this plus `j`.
pub(crate) const ER_CAND_INLET0: usize = 3;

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

/// The refusal of any other message into a receiver's inlet (code `else-receiver-input`).
pub(crate) const ELSE_RECEIVER_INPUT_REFUSAL: &str =
    "gets a message into its inlet that is not one `symbol`: pdlang lowers ELSE's `receiver` only with its names \
     as creation arguments or set by `symbol` messages; any other message into it binds other names, clears them, \
     sends them out or starts learn mode (ELSE's receiver.c `receiver_proxy_*`), which is not modelled";

/// The body tag of a receiver whose inlet a symbol may re-bind ([`er_mark_cands`]): the tag, then the symbols its
/// cell may hold, as stored (not realised), sorted. The body is otherwise empty or a load-time fold's tag.
const ER_CANDS_TAG: &str = "@pd receiver names";

/// The symbols a receiver tagged by [`er_mark_cands`] may be re-bound by.
pub(crate) fn er_cands(n: &Node) -> Option<&[String]> {
    match n.body.split_first() {
        Some((t, rest)) if t == ER_CANDS_TAG => Some(rest),
        _ => None,
    }
}

/// `p` with each receiver of `cands` (node, symbols) that carries no load-time fold tagged with its symbols.
pub(crate) fn er_mark_cands(p: &Patch, cands: &[(usize, Vec<String>)]) -> Patch {
    let mut q = p.clone();
    for n in q.nodes.iter_mut() {
        if super::symvals::pd_marked_fold(n).is_some() || !is_else_receiver(n) {
            continue;
        }
        if let Some((_, s)) = cands.iter().find(|(i, _)| *i == n.index) {
            n.body = std::iter::once(ER_CANDS_TAG.to_string())
                .chain(s.iter().cloned())
                .collect();
        }
    }
    q
}

/// The non-empty symbols of the ids the domain `doms` gives receiver `node`'s inlet: `Ok(None)` when it has none
/// (no probe reached the inlet), `Err(())` when the domain is open (unbounded, or wider than `MKFN_SET_CAP`).
fn er_dom_names(doms: &MkDoms, syms: &SymTab, node: usize) -> Result<Option<Vec<String>>, ()> {
    let Some(iv) = doms.get(&(node, PD_NAME_SET)) else {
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
/// table: per box the symbols [`er_dom_names`] gives, when it bounds them and they are not all the box's tag holds
/// already, joined with that tag; `None` when every box's tag holds its symbols.
pub(crate) fn er_probe_cands(
    p: &Patch,
    doms: &MkDoms,
    syms: &SymTab,
) -> Option<Vec<(usize, Vec<String>)>> {
    let mut grew = false;
    let mut v = Vec::new();
    for n in p.nodes.iter().filter(|n| is_else_receiver(n)) {
        if super::symvals::pd_marked_fold(n).is_some() {
            continue;
        }
        let old: Vec<String> = er_cands(n).unwrap_or_default().to_vec();
        let mut all = old.clone();
        if let Ok(Some(found)) = er_dom_names(doms, syms, n.index) {
            all.extend(found);
        }
        all.sort();
        all.dedup();
        grew |= all.len() > old.len();
        if !all.is_empty() {
            v.push((n.index, all));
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
/// `pd_load_bind_serial(k0 + j)`), and for a box tagged with candidates, for each name they realise to (into
/// [`ER_CAND_INLET0`] plus its place in [`er_cand_names`], at a run-time bind serial), each only for a name in `sent`
/// (`None`: every name). A candidate name that another box's load-time or candidate receive, or a nameless `value`'s
/// load-time receive (build_queue.rs `bq_pd_vfold_nodes`, already in `p`), also takes is refused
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
        for (r, _) in er_cand_names(n, &b, er_cands(n).unwrap_or_default())? {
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
        for (j, (name, _)) in er_cand_names(n, &b, er_cands(n).unwrap_or_default())?
            .into_iter()
            .enumerate()
        {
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

/// A message into a receiver's inlet: the symbol it binds, nothing (the empty symbol, which `receiver_proxy_symbol`
/// ignores), or another message.
enum ErIn {
    Sym(QAtom),
    Empty,
    Other,
}

/// What the message `msg` into a receiver's inlet is (Pd's `pd_typedmess` on the proxy class: a `symbol` reaches
/// its symbol method, a list its list method, every other selector its named method or an error).
fn er_in(msg: &[QAtom]) -> ErIn {
    match msg {
        [QAtom::Sym(s)] if s == "symbol" => ErIn::Empty,
        [QAtom::Sym(s), QAtom::Sym(x)] if s == "symbol" && x.is_empty() => ErIn::Empty,
        [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_)), ..] if s == "symbol" => {
            ErIn::Sym(a.clone())
        }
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
                ErIn::Sym(a) => {
                    let v = self.sym_qv(&a);
                    if self.mkfn.probe {
                        self.mkfn_probe(node, PD_NAME_SET, &v, None, out)?;
                    } else if fold.is_none() {
                        self.er_cands_check(node, n)?;
                    }
                    match v {
                        _ if fold.is_some() => self.push(out, QStmt::Store(c, v)),
                        QV::K(x) if x.to_bits() == 0 => Ok(()),
                        QV::K(_) => self.push(out, QStmt::Store(c, v)),
                        QV::L(_) => {
                            // a run-time id of the empty symbol, which `receiver_proxy_symbol` ignores
                            let st = vec![QStmt::Store(c, v.clone())];
                            self.push(out, QStmt::If(QCond::BitsEq(v, 0), Vec::new(), st))
                        }
                    }
                }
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
                let names = er_cand_names(n, &b, er_cands(n).unwrap_or_default())?;
                let (_, syms) = names
                    .get(j - ER_CAND_INLET0)
                    .ok_or_else(|| cerr(n, &format!("`receiver` has no inlet {}", inlet)))?;
                let v = self.let_(out, QE::Load(c))?;
                let mut cases = Vec::with_capacity(syms.len());
                for s in syms {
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

    /// Refuse a symbol into receiver `node` (no load-time fold) whose ids the final domain does not bound, or bounds
    /// to a symbol its candidates lack ([`ELSE_RECEIVER_OPEN_REFUSAL`]; [`er_probe_cands`] makes the candidates of the
    /// same domain, so the second is a guard).
    fn er_cands_check(&self, node: usize, n: &Node) -> Result<(), String> {
        let open = || cerr(n, ELSE_RECEIVER_OPEN_REFUSAL);
        let found = er_dom_names(&self.mkfn.doms, &self.syms, node)
            .map_err(|_| open())?
            .ok_or_else(open)?;
        let cands = er_cands(n).unwrap_or_default();
        if found.iter().any(|s| !cands.contains(s)) {
            return Err(open());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "elsereceiver_tests.rs"]
mod elsereceiver_tests;
