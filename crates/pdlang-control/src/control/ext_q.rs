//! C externals on the run-time control queue, libpd / pdlang mode (docs/DESIGN-externals.md 1.2 and 2.6).
//!
//! A message into a control inlet of a box of a class in [`PD_LOWERED_CONTROL_EXTERNALS`] is a [`QStmt::ExtCall`]: the
//! compiled patch calls the class's method through the shim, and what the external sends out of an outlet while it runs
//! (`outlet_float`) runs the outlet's downstream at once, depth first, as Pd's `outlet_float` does
//! (`src/m_obj.c:601-610`). The downstream of each connected outlet is generated here as an arm of the statement, so
//! every analysis of a dispatch body sees it.
//!
//! The method is picked at build time with Pd's own rules for a message the class has no exact method for
//! (`src/m_class.c:298-415`, `pd_defaultbang` / `pd_defaultfloat` / `pd_defaultlist`): a bang becomes an empty list for
//! a class with a list method, a float a one-atom list, and a list of one float goes to the float method when the
//! class has no list method. The run-time call then carries a method index, not a selector.
//!
//! Where the queue differs from Pd:
//!
//! * a message that is not a bang, a float, a list of floats or a message of a class method with float arguments (a
//!   symbol, `anything`, a run-time symbol) is refused naming the class ([`PD_EXT_MSG_REFUSAL`]);
//! * a feedback path from an outlet back into the same instance is refused ([`PD_EXT_REENTER_REFUSAL`]): Pd recurses
//!   until its stack limit, a dispatch program cannot follow it;
//! * a method sends at most once out of each outlet per call as far as the analyses of the arms count (a class that
//!   sends more is not lowered);
//! * a message with no method for it (a bang into a class with no bang, list or anything method) changes nothing: Pd
//!   posts `no method for ...`, which pdlang does not.

use super::ext::{ext_class, ExtClass, Let};
use super::{
    cerr, Arg, Node, NodeKind, QAtom, QExtArm, QSim, QStmt, PD_LOWERED_CONTROL_EXTERNALS,
    PD_LOWERED_MIXED_EXTERNALS, QV,
};
use std::cell::RefCell;

#[cfg(test)]
#[path = "ext_q_tests.rs"]
mod ext_q_tests;

/// A message into a C external that the queue does not call a method with.
pub(crate) const PD_EXT_MSG_REFUSAL: &str = "a message into a C external other than a bang, a float, a list of floats \
     or a message of one of its methods with float arguments (a symbol, `anything` or a run-time symbol: not lowered \
     yet) is not lowered in libpd / pdlang mode";
/// A feedback path from an external's outlet to the same instance.
pub(crate) const PD_EXT_REENTER_REFUSAL: &str = "a message reaching a C external again from its own outlet (a feedback \
     path through the external; Pd recurses until its stack limit) is not lowered in libpd / pdlang mode";
/// An inlet the queue does not drive.
pub(crate) const PD_EXT_INLET_REFUSAL: &str =
    "a message into an inlet other than the first of a C external is not \
     lowered in libpd / pdlang mode";
/// An outlet whose message shape the queue does not build.
pub(crate) const PD_EXT_OUTLET_REFUSAL: &str =
    "a connection from an outlet of a C external that does not send a float \
     is not lowered in libpd / pdlang mode";
/// A creation argument the shim cannot take as a float.
pub(crate) const PD_EXT_ARGS_REFUSAL: &str =
    "a C external with a symbol creation argument is not lowered in libpd / \
     pdlang mode";

thread_local! {
    /// The external boxes whose outlet arms the queue generation is inside, innermost last.
    static BUSY: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Is `n` a box of a C external the queue can call: a control class ([`PD_LOWERED_CONTROL_EXTERNALS`]) or a mixed one
/// ([`PD_LOWERED_MIXED_EXTERNALS`], a unit too)?
pub(crate) fn is_pd_ext_box(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && (PD_LOWERED_CONTROL_EXTERNALS.contains(&n.name.as_str())
            || PD_LOWERED_MIXED_EXTERNALS.contains(&n.name.as_str()))
}

/// Is `n` a box the queue must exist for in `p`: a control class, or a mixed one a message edge reaches (a source that is
/// no signal object, which `avg~`'s `bang` comes from)? A mixed box nothing calls is a unit alone.
pub(crate) fn is_pd_ext_target(p: &super::Patch, n: &Node) -> bool {
    is_pd_ext_box(n)
        && (PD_LOWERED_CONTROL_EXTERNALS.contains(&n.name.as_str())
            || p.edges.iter().any(|e| {
                e.dst_node == n.index
                    && p.node(e.src_node)
                        .is_some_and(|s| !crate::pdparse::sig_src_node(s))
            }))
}

/// Each C external box of `p` -> its instance number: its position in [`ext_boxes`] (none in hvcc mode).
pub(super) fn ext_numbers(p: &super::Patch) -> std::collections::HashMap<usize, u32> {
    if !p.compat.follows_pd() {
        return std::collections::HashMap::new();
    }
    let mut boxes: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| is_pd_lowered_box(n))
        .map(|n| n.index)
        .collect();
    boxes.sort_unstable();
    boxes
        .into_iter()
        .enumerate()
        .map(|(k, n)| (n, k as u32))
        .collect()
}

/// Is `n` a box of a C external with an instance in the shim: a unit, a control class or both?
fn is_pd_lowered_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && super::is_lowered_external(&n.name)
}

/// The C external instances of `p` in box order (libpd / pdlang mode; none in hvcc mode): every box of a lowered class,
/// unit or control or both, so the number of a box is the same in its unit's `perform` call, in [`QStmt::ExtCall::inst`]
/// and in the init sequence. A box whose creation arguments Pd would not accept, or that the shim cannot take as floats,
/// is refused here, reached or not.
pub fn ext_boxes(p: &super::Patch) -> Result<Vec<super::QExt>, String> {
    if !p.compat.follows_pd() {
        return Ok(Vec::new());
    }
    let mut v = Vec::new();
    let mut boxes: Vec<&Node> = p.nodes.iter().filter(|n| is_pd_lowered_box(n)).collect();
    boxes.sort_by_key(|n| n.index);
    for n in boxes {
        let cls =
            ext_class(&n.name).ok_or_else(|| cerr(n, "a class without a descriptor (internal)"))?;
        cls.check_creation(&n.args).map_err(|e| cerr(n, &e))?;
        let heap_ctor = cls.heap_ctor_bytes(&n.args).map_err(|e| cerr(n, &e))?;
        let mut creation = Vec::new();
        for a in &n.args {
            match a {
                Arg::Num(x) => creation.push(*x),
                Arg::Sym(_) if is_pd_ext_box(n) => return Err(cerr(n, PD_EXT_ARGS_REFUSAL)),
                Arg::Sym(s) => {
                    return Err(cerr(
                        n,
                        &format!(
                            "the symbol argument `{}` is not lowered for a C external yet",
                            s
                        ),
                    ))
                }
            }
        }
        v.push(super::QExt {
            node: n.index,
            class: cls.name.clone(),
            setup: cls.setup.clone(),
            creation,
            in_lets: ExtClass::let_kinds(&cls.inlets),
            out_lets: ExtClass::let_kinds(&cls.outlets),
            heap: heap_ctor.saturating_add(cls.heap_msg),
        });
    }
    Ok(v)
}

/// The slots `class_addbang` .. `class_addanything` fill, in the shim's method-index order.
const SLOTS: [&str; 5] = ["bang", "float", "symbol", "list", "anything"];

/// The shim's index of a class method by selector: 0..=4 the slots, `5 + i` the `i`-th entry of the table.
fn method_index(cls: &ExtClass, sel: &str) -> Option<u32> {
    if !cls.methods.iter().any(|m| m == sel) {
        return None;
    }
    if let Some(s) = SLOTS.iter().position(|s| *s == sel) {
        return Some(s as u32);
    }
    let i = cls
        .methods
        .iter()
        .filter(|m| !SLOTS.contains(&m.as_str()))
        .position(|m| m == sel)?;
    Some(5 + i as u32)
}

/// The method a message calls and its float arguments, by Pd's default rules; `Ok(None)` when no method answers
/// (Pd posts an error and changes nothing).
pub(crate) fn resolve_ext_msg(
    cls: &ExtClass,
    msg: &[QAtom],
) -> Result<Option<(u32, Vec<QV>)>, &'static str> {
    let has = |s: &str| cls.methods.iter().any(|m| m == s);
    let bang = || -> Result<Option<(u32, Vec<QV>)>, &'static str> {
        if has("bang") {
            Ok(Some((0, Vec::new())))
        } else if has("list") {
            Ok(Some((3, Vec::new())))
        } else if has("anything") {
            Err(PD_EXT_MSG_REFUSAL)
        } else {
            Ok(None)
        }
    };
    let float = |x: QV| -> Result<Option<(u32, Vec<QV>)>, &'static str> {
        if has("float") {
            Ok(Some((1, vec![x])))
        } else if has("list") {
            Ok(Some((3, vec![x])))
        } else if has("anything") {
            Err(PD_EXT_MSG_REFUSAL)
        } else {
            Ok(None)
        }
    };
    let list = |fs: Vec<QV>| -> Result<Option<(u32, Vec<QV>)>, &'static str> {
        if has("list") {
            return Ok(Some((3, fs)));
        }
        if fs.is_empty() && has("bang") {
            return Ok(Some((0, Vec::new())));
        }
        if fs.len() == 1 && has("float") {
            return Ok(Some((1, fs)));
        }
        if has("anything") || cls.inlets.len() > 1 {
            return Err(PD_EXT_MSG_REFUSAL);
        }
        // `obj_list`: the first atom goes to the float method, the rest to inlets a one-inlet class does not have.
        match fs.into_iter().next() {
            Some(x) => float(x),
            None => bang(),
        }
    };
    let floats = |a: &[QAtom]| -> Result<Vec<QV>, &'static str> {
        a.iter()
            .map(|x| match x {
                QAtom::F(v) => Ok(v.clone()),
                _ => Err(PD_EXT_MSG_REFUSAL),
            })
            .collect()
    };
    match msg {
        [QAtom::Bang] => bang(),
        [QAtom::Sym(sel), rest @ ..] => {
            let fs = floats(rest)?;
            match sel.as_str() {
                "list" => list(fs),
                "bang" if fs.is_empty() => bang(),
                "float" if fs.len() == 1 => float(fs[0].clone()),
                s => match method_index(cls, s) {
                    Some(m) if !SLOTS.contains(&s) => Ok(Some((m, fs))),
                    _ => Err(PD_EXT_MSG_REFUSAL),
                },
            }
        }
        [QAtom::F(x)] => float(x.clone()),
        _ => list(floats(msg)?),
    }
}

impl<'a> QSim<'a> {
    /// A message into inlet `inlet` of the C external box `node`: a [`QStmt::ExtCall`] whose arms are the downstream of
    /// each connected outlet.
    pub(super) fn pd_ext_q(
        &mut self,
        node: usize,
        n: &Node,
        inlet: usize,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), String> {
        let cls =
            ext_class(&n.name).ok_or_else(|| cerr(n, "a class without a descriptor (internal)"))?;
        cls.check_creation(&n.args).map_err(|e| cerr(n, &e))?;
        cls.heap_ctor_bytes(&n.args).map_err(|e| cerr(n, &e))?;
        if n.args.iter().any(|a| matches!(a, Arg::Sym(_))) {
            return Err(cerr(n, PD_EXT_ARGS_REFUSAL));
        }
        if inlet >= cls.inlets.len() {
            return Err(cerr(n, &format!("`{}` has no inlet {}", n.name, inlet)));
        }
        // A mixed class's methods hang on its main signal inlet (`avg~`: `bang` into the signal inlet); a float there is
        // the unit's constant signal, which the lowering routes around the box, so only the messages the class has a
        // method for reach it.
        let mixed = PD_LOWERED_MIXED_EXTERNALS.contains(&n.name.as_str());
        if inlet != 0
            || !(cls.inlets[inlet] == Let::Control(None) || (mixed && cls.inlets[0] == Let::Signal))
        {
            return Err(cerr(n, PD_EXT_INLET_REFUSAL));
        }
        if BUSY.with(|b| b.borrow().contains(&node)) {
            return Err(cerr(n, PD_EXT_REENTER_REFUSAL));
        }
        let (method, args) = match resolve_ext_msg(cls, msg).map_err(|why| cerr(n, why))? {
            Some(m) => m,
            None => return Ok(()),
        };
        let inst = *self
            .ext_inst
            .get(&node)
            .ok_or_else(|| cerr(n, "an external box the plan does not hold (internal)"))?;
        let mut arms = Vec::new();
        for (outlet, kind) in cls.outlets.iter().enumerate() {
            let wired = self.out.get(&(node, outlet)).is_some_and(|d| !d.is_empty());
            if !wired {
                continue;
            }
            if *kind != Let::Control(Some("float".to_string())) {
                return Err(cerr(n, PD_EXT_OUTLET_REFUSAL));
            }
            let param = self.nloc;
            self.nloc += 1;
            let mut body = Vec::new();
            BUSY.with(|b| b.borrow_mut().push(node));
            // A loop header outside the arm cannot be jumped to from the external's callback: the arm starts with no
            // active key, so a recursion through the external unrolls into the size refusal instead.
            let active = std::mem::take(&mut self.active);
            let r = self.emit(
                node,
                outlet,
                &[QAtom::F(QV::L(param))],
                &mut body,
                depth + 1,
            );
            self.active = active;
            BUSY.with(|b| b.borrow_mut().pop());
            r?;
            arms.push(QExtArm {
                outlet: outlet as u32,
                nfloats: 1,
                param,
                body,
            });
        }
        self.push(
            out,
            QStmt::ExtCall {
                inst,
                method,
                args,
                arms,
            },
        )
    }
}
