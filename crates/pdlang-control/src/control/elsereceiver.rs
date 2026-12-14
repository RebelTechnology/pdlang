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
//! its inlet got, the empty symbol (id 0) until then. The queue's load pass decides the bind: when its probe
//! generations show the inlet reached once, during the load, by one symbol whose id the interval analysis bounds to
//! one name (the rule of a nameless `[s]`'s name, `symvals::pd_load_name_folds`), the box is tagged with that name
//! (`symvals::pd_mark_name_folds`) and binds it, realised and prefixed, from then. [`bq_pd_receiver_nodes`] gives
//! the queue's graph a receive per name into the box: each creation name's at the box's own place in Pd's creation
//! order (`plan.rs` `pd_bind_serial`) into [`ER_CREATION_INLET`], which passes a message on only while the cell
//! holds the empty symbol, and the tagged name's after every creation-time receive (`plan.rs`
//! `pd_load_bind_serial`, as `pd_bind` puts the load-time binding at the head of the name's bus) into
//! [`ER_BOUND_INLET`], which passes a message on only once the cell holds that name. A name no box of the patch sends
//! to gets no receive: nothing reaches it.
//!
//! Refused by name: a symbol into an untagged receiver ([`ELSE_RECEIVER_REBIND_REFUSAL`]: the name set twice, while
//! the patch runs, or by a symbol of more than one candidate), a box the final build leaves untagged though nothing
//! refused what reached it ([`ELSE_RECEIVER_UNSET_REFUSAL`], [`er_unset_check`]: its feed never fires during the
//! load, or gives only the empty symbol), every other message into its inlet ([`ELSE_RECEIVER_INPUT_REFUSAL`]), and
//! a bound name that is not one plain symbol once realised
//! ([`ELSE_RECEIVER_NAME_REFUSAL`]).

use super::symvals::makefilename::needs_escape;
use super::{cerr, Arg, Edge, Node, NodeKind, Patch, QAtom, QCond, QSim, QStmt, QE};
use pdlang_front::pdtree::elseargs::Frame;
use pdlang_front::pdtree::elsenames;
use std::collections::HashSet;

/// The hidden inlet a receive of one of the box's creation names delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_CREATION_INLET: usize = 1;

/// The hidden inlet the receive of the name the box binds at load delivers into ([`bq_pd_receiver_nodes`]).
pub(crate) const ER_BOUND_INLET: usize = 2;

/// The refusal of a symbol into a receiver the load pass did not find named once at load (code
/// `else-receiver-rebind`).
pub(crate) const ELSE_RECEIVER_REBIND_REFUSAL: &str =
    "gets a `symbol` into its inlet, which is not its one input firing once at load: pdlang lowers ELSE's \
     `receiver` fed a `symbol` only when one symbol, one name the run-time queue's load pass computes, reaches it \
     once during the load and never after, so it binds that name at load; a name set more than once, or while the \
     patch runs, re-binds it (ELSE's receiver.c `receiver_proxy_symbol`), which is not modelled";

/// The refusal of any other message into a receiver's inlet (code `else-receiver-input`).
pub(crate) const ELSE_RECEIVER_INPUT_REFUSAL: &str =
    "gets a message into its inlet that is not one `symbol`: pdlang lowers ELSE's `receiver` only with its names \
     as creation arguments, or with one name a `symbol` sets once at load; any other message into it binds other \
     names, clears them, sends them out or starts learn mode (ELSE's receiver.c `receiver_proxy_*`), which is not \
     modelled";

/// The refusal of a receiver with a box wired into its inlet that the load pass did not find named once at load,
/// though no symbol reaches it in the generated program (code `else-receiver-rebind`): its inlet's input comes, if
/// ever, while the patch runs.
pub(crate) const ELSE_RECEIVER_UNSET_REFUSAL: &str =
    "has a box wired into its inlet that gives it no `symbol` during the load, which is not its one input firing \
     once at load: pdlang lowers ELSE's `receiver` with a box wired into it only when one symbol, one name the \
     run-time queue's load pass computes, reaches it once during the load and never after; a name set while the \
     patch runs re-binds it (ELSE's receiver.c `receiver_proxy_symbol`), which is not modelled";

/// Refuse a kept receiver of `p` that the final build's `folds` do not name ([`ELSE_RECEIVER_UNSET_REFUSAL`]): the
/// loader keeps only a box with one wired into its inlet, so its input comes, if ever, while the patch runs (the
/// generation never reached it, or passed only the empty symbol; a refusal of what does reach it is the generation's
/// own). A box whose feed never fires counts too: the edge into it may be gone as dead code by now.
pub(crate) fn er_unset_check(p: &Patch, folds: &[(usize, String)]) -> Result<(), String> {
    for n in p.nodes.iter().filter(|n| is_else_receiver(n)) {
        if !folds.iter().any(|(i, s)| *i == n.index && !s.is_empty()) {
            return Err(cerr(n, ELSE_RECEIVER_UNSET_REFUSAL));
        }
    }
    Ok(())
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
/// (into [`ER_CREATION_INLET`], bound at the box's own place in Pd's creation order) and, for a box the load pass
/// tagged, for the name it binds at load (into [`ER_BOUND_INLET`], the `j`-th such box at the load-time bind serial
/// `pd_load_bind_serial(k0 + j)`), each only for a name in `sent` (`None`: every name). Returns the load-time binds
/// it made.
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
    let mut next = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    let mut k = k0;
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
                        self.mkfn_probe(node, super::symvals::PD_NAME_SET, &v, None, out)?;
                    } else if fold.is_none() {
                        return Err(cerr(n, ELSE_RECEIVER_REBIND_REFUSAL));
                    }
                    self.push(out, QStmt::Store(c, v))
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
            _ => Err(cerr(n, &format!("`receiver` has no inlet {}", inlet))),
        }
    }
}

#[cfg(test)]
#[path = "elsereceiver_tests.rs"]
mod elsereceiver_tests;
