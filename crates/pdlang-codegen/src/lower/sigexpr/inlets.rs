//! libpd / pdlang mode: the message-fed inlets of an `expr~` or `fexpr~` as vanilla Pd reads them.
//!
//! Pd's `expr~` makes each `$vN` inlet with `inlet_new(..., &s_signal, &s_signal)` (`src/x_vexp_if.c` 391-399) and
//! its first with `CLASS_MAINSIGNALIN` (883): a float sent to one is that inlet's scalar (`inlet_float` stores
//! `iu_floatsignalvalue`, `src/m_obj.c` 80, 131), which the DSP chain copies into the inlet's vector at every block
//! when no signal is connected (`dsp_add_scalarcopy`, `src/d_ugen.c` 900-912). That is what a `sig~` in front of the
//! inlet computes: [`pd_sig_expr_inlets`] inserts one (as `tabread4_onset_inlets` does for a `tabread4~`'s onset) and
//! re-points the inlet's message edges into it, so the static plan and the run-time queue drive its value cell; in a
//! reblocked canvas the region's run reads it at its tick (`unit/region.rs`, `check`).
//!
//! A `$fN` / `$iN` inlet (N > 1) is a float inlet whose last value the expression reads as an `ET_FLT` scalar (`$i`
//! its `long`, an `ET_INT`) at each block (`exprproxy_float`, `src/x_vexp_if.c` 125-145): each such inlet whose edges
//! are all float messages gets the same `sig~`, the float's value cell, and the lowering reads its sample as the
//! scalar (`sigexpr.rs`, `VEm`; an unfed inlet reads the zero input, Pd's initial 0). Where every `$fN` of the box is a
//! direct operand of a binary operator whose other operand reads a `$v` (a vector) and the box reads no `$i`, Pd's
//! `EVAL` computes `scalar OP element` per element (`src/x_vexp.c` 859-1020: the `ET_FLT` / `ET_VEC` arms convert the
//! scalar to `t_float` and apply the operator per element, as the `ET_VEC` / `ET_VEC` arm does with two elements), the
//! same value as the inlet's float broadcast to a vector: there the `$fN` is spelled `$vN`. A signal into a `$f` /
//! `$i` inlet, an inlet that takes both signals and messages or a message other than a float
//! (`unit::region::sends_non_float`), and hvcc mode keep the box as it is (and its refusal).
//!
//! `fexpr~` is made the same way (`src/x_vexp_if.c` 392-399, `CLASS_MAINSIGNALIN` at 895): a float into one of its
//! `$x` inlets (the main one included) is that inlet's scalar, copied into its vector at every block. A `$fN` / `$iN`
//! inlet is a float-only proxy (372-378) whose float `ex_eval` reads at every sample (`src/x_vexp.c` 1160-1188); an
//! `fexpr~` evaluates one scalar `ex_eval` per sample, so the value is the float's at every sample of each block
//! after it arrives, the `sig~`'s output: each inlet whose edges are all float-only messages gets one, and
//! `expr::boxes::pd_fexpr_box` reads a `$f` / `$i` as that inlet's current sample (an `$i` truncated to Pd's `long`
//! toward zero; an unfed inlet reads 0, Pd's initial value, `src/x_vexp_if.c` 330). The box text is unchanged. A
//! `$f` / `$i` inlet that takes a signal or a message other than a float, or whose number the box also reads as `$x`
//! / `$y`, and an `fexpr~` inlet that takes signals and messages, keep the box as it is (and its refusal).

use super::super::unit::region::sends_non_float;
use super::super::Patch;
use super::{has_vec, is_message_source};
use pdlang_front::compat::ExprDialect;
use pdlang_front::expr::{self, Ex, Profile, VarKind};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::{self, Arg, Edge, Node, NodeKind};

#[cfg(test)]
#[path = "inlets_tests.rs"]
mod inlets_tests;

/// The box's atoms as its text (the raw tokens when the front end kept them), for the variable census.
fn atoms(n: &pdparse::Node) -> Vec<String> {
    if !n.body.is_empty() {
        return n.body.clone();
    }
    n.args
        .iter()
        .map(|a| match a {
            Arg::Num(x) => format!("{}", x),
            Arg::Sym(s) => s.clone(),
        })
        .collect()
}

/// Every `$fN` of `e` is a direct operand of a binary operator whose other operand reads a `$v` (module docs);
/// `parent_vec` says whether `e` is such an operand.
fn f_vec_operands_only(e: &Ex, parent_vec: bool) -> bool {
    match e {
        Ex::Var {
            kind: VarKind::F, ..
        } => parent_vec,
        Ex::Var { .. } | Ex::Num { .. } => true,
        Ex::Un { e, .. } => f_vec_operands_only(e, false),
        Ex::Bin { l, r, .. } => {
            f_vec_operands_only(l, has_vec(r)) && f_vec_operands_only(r, has_vec(l))
        }
        Ex::Call { args, .. } => args.iter().all(|a| f_vec_operands_only(a, false)),
    }
}

/// The kinds of the variables `e` reads, by inlet (0-based).
fn var_kinds(e: &Ex, out: &mut Vec<(usize, VarKind)>) {
    match e {
        Ex::Var { kind, n, idx, .. } => {
            out.push((*n as usize - 1, *kind));
            if let Some(i) = idx {
                var_kinds(i, out);
            }
        }
        Ex::Num { .. } => {}
        Ex::Un { e, .. } => var_kinds(e, out),
        Ex::Bin { l, r, .. } => {
            var_kinds(l, out);
            var_kinds(r, out);
        }
        Ex::Call { args, .. } => args.iter().for_each(|a| var_kinds(a, out)),
    }
}

/// `tok` with every `$fN` (`N` = `num`, not followed by another digit) spelled `$vN`.
fn f_to_v(tok: &str, num: usize) -> String {
    let pat = format!("$f{}", num);
    let mut out = String::with_capacity(tok.len());
    let mut rest = tok;
    while let Some(at) = rest.find(&pat) {
        let after = &rest[at + pat.len()..];
        out.push_str(&rest[..at]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str(&pat);
        } else {
            out.push_str(&format!("$v{}", num));
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// What [`pd_sig_expr_inlets`] does to one `expr~`: the `$f` inlets read as `$v` and the inlets that get a `sig~`
/// (both 0-based); `None` leaves the box unchanged.
fn plan(patch: &Patch, n: &pdparse::Node) -> Option<(Vec<usize>, Vec<usize>)> {
    let b = expr::parse_box(&atoms(n), Profile::PdSignal).ok()?;
    let mut kinds = Vec::new();
    b.exprs.iter().for_each(|e| var_kinds(e, &mut kinds));
    let into = |k: usize| -> Vec<&Edge> {
        patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(k))
            .collect()
    };
    // Every edge into inlet `k` a message that can only be a float (a bang, a symbol, a list or a selector is Pd's
    // "no method" for the inlet, which the `sig~` does not model).
    let messages_only = |k: usize| {
        into(k).iter().all(|e| {
            is_message_source(patch, e.src_node)
                && patch
                    .node(e.src_node)
                    .is_some_and(|s| !sends_non_float(s, e.src_outlet))
        })
    };
    let kind_of = |k: usize| {
        let mut ks = kinds.iter().filter(|(i, _)| *i == k).map(|(_, kd)| *kd);
        let first = ks.next();
        match first {
            Some(f) if ks.all(|kd| kd == f) => Some(f),
            Some(_) => Some(VarKind::S),
            None => None,
        }
    };
    let mut f_inlets = Vec::new();
    let mut i_inlets = false;
    let mut sigs = Vec::new();
    for k in 0..b.inlets {
        let kind = if k == 0 {
            // The main inlet is a signal inlet whatever the box reads there.
            match kind_of(0) {
                None | Some(VarKind::V) => Some(VarKind::V),
                other => other,
            }
        } else {
            kind_of(k)
        };
        let fed = !into(k).is_empty();
        match kind {
            Some(VarKind::V) if fed && messages_only(k) => sigs.push(k),
            Some(kd @ (VarKind::F | VarKind::I)) if k > 0 => {
                if !messages_only(k) {
                    // A signal or a message other than a float: the box is unchanged (and refused by name).
                    return None;
                }
                if kd == VarKind::F {
                    f_inlets.push(k);
                } else {
                    i_inlets = true;
                }
                if fed {
                    sigs.push(k);
                }
            }
            _ => {}
        }
    }
    // The `$v` spelling only where every `$f` is a vector operator's operand and no `$i` is read: the same values
    // as the scalar read, and the IR the box had before scalar reads were built.
    if i_inlets
        || f_inlets.iter().all(|k| !sigs.contains(k))
        || !b.exprs.iter().all(|e| f_vec_operands_only(e, false))
    {
        f_inlets.clear();
    }
    (!f_inlets.is_empty() || !sigs.is_empty()).then_some((f_inlets, sigs))
}

/// What [`pd_sig_expr_inlets`] does to one `fexpr~`: the inlets (0-based) that get a `sig~`; `None` leaves the box
/// unchanged. Every inlet whose edges are all float-only messages gets one, whether the box reads it as `$x` or as
/// `$f` / `$i` (both are the float's value at every sample of the blocks after it, module docs); a box with a `$f`
/// / `$i` inlet another kind of edge reaches, or whose number the box also reads as `$x` / `$y`, is unchanged (and
/// refused by the `fexpr~` checks).
fn plan_fexpr(patch: &Patch, n: &pdparse::Node) -> Option<Vec<usize>> {
    let b = expr::parse_box(&atoms(n), Profile::PdFexpr).ok()?;
    let mut vs = Vec::new();
    b.exprs.iter().for_each(|e| var_kinds(e, &mut vs));
    let into = |k: usize| -> Vec<&Edge> {
        patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(k))
            .collect()
    };
    let messages_only = |k: usize| {
        into(k).iter().all(|e| {
            is_message_source(patch, e.src_node)
                && patch
                    .node(e.src_node)
                    .is_some_and(|s| !sends_non_float(s, e.src_outlet))
        })
    };
    // `var_kinds` gives inlet numbers 0-based; a `$yN` names expression N, here only to find a `$f` / `$i` of the
    // same number.
    let has = |k: usize, kinds: &[VarKind]| vs.iter().any(|(i, kd)| *i == k && kinds.contains(kd));
    let top = vs
        .iter()
        .filter(|(_, kd)| *kd != VarKind::Y)
        .map(|(i, _)| i + 1)
        .max()
        .unwrap_or(1);
    let mut sigs = Vec::new();
    for k in 0..top {
        let fed = !into(k).is_empty();
        if has(k, &[VarKind::F, VarKind::I]) {
            if k == 0 || has(k, &[VarKind::X, VarKind::Y]) || !messages_only(k) {
                return None;
            }
            if fed {
                sigs.push(k);
            }
        } else if (k == 0 || has(k, &[VarKind::X])) && fed && messages_only(k) {
            sigs.push(k);
        }
    }
    (!sigs.is_empty()).then_some(sigs)
}

/// libpd / pdlang mode: each `expr~` / `fexpr~` inlet that takes messages only, as its Pd scalar (module docs): an
/// `expr~`'s `$fN` read only as a vector operator's operand becomes `$vN` (an `fexpr~`'s text is unchanged, its
/// `$f` / `$i` read the inlet's sample), and each such inlet with message edges gets a `sig~ 0` in front of it
/// (its message edges re-pointed into the `sig~` in edge order; listed in `Patch::tabosc_scalar_sigs`, which Pd's
/// DSP-order model drops). The `sig~` takes its box's canvas's next free index, so an `expr~` of a region has it in
/// its region. Every other box, and hvcc mode, is unchanged.
pub(in crate::lower) fn pd_sig_expr_inlets(patch: &Patch) -> Patch {
    if patch.compat.rules().expr_dialect() != ExprDialect::PdVexp {
        return patch.clone();
    }
    // A list into an `expr~`'s main inlet is Pd's `obj_list` (src/m_obj.c:296-315): one float per inlet.
    let spread = pdlang_control::control::spread_lists(patch, &|n| {
        let pr = match n.name.as_str() {
            "expr~" => Profile::PdSignal,
            "fexpr~" => Profile::PdFexpr,
            _ => return None,
        };
        let b = expr::parse_box(&atoms(n), pr).ok()?;
        (b.inlets > 1).then_some(b.inlets)
    });
    let patch = &spread;
    let todo: Vec<(NodeId, Vec<usize>, Vec<usize>)> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object)
        .filter_map(|n| match n.name.as_str() {
            "expr~" => plan(patch, n).map(|(f, s)| (n.index, f, s)),
            "fexpr~" => plan_fexpr(patch, n).map(|s| (n.index, Vec::new(), s)),
            _ => None,
        })
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    for (x, f_inlets, sigs) in todo {
        if let Some(node) = p.nodes.iter_mut().find(|m| m.index == x) {
            for &k in &f_inlets {
                for t in node.body.iter_mut() {
                    *t = f_to_v(t, k + 1);
                }
                for a in node.args.iter_mut() {
                    if let Arg::Sym(s) = a {
                        *s = f_to_v(s, k + 1);
                    }
                }
            }
        }
        let c = x.canvas();
        for k in sigs {
            let next = p
                .nodes
                .iter()
                .filter(|m| m.index.canvas() == c)
                .map(|m| m.index.succ())
                .max()
                .unwrap_or(NodeId::in_canvas(c, 0));
            p.nodes.push(Node {
                index: next,
                kind: NodeKind::Object,
                name: "sig~".to_string(),
                args: vec![Arg::Num(0.0)],
                body: Vec::new(),
            });
            p.tabosc_scalar_sigs.push(next);
            let moved: Vec<Edge> = p
                .edges
                .iter()
                .filter(|e| e.dst_node == x && e.dst_inlet == InletIdx::new(k))
                .cloned()
                .collect();
            p.edges
                .retain(|e| !(e.dst_node == x && e.dst_inlet == InletIdx::new(k)));
            p.edges.push(Edge {
                src_node: next,
                src_outlet: OutletIdx::new(0),
                dst_node: x,
                dst_inlet: InletIdx::new(k),
            });
            for e in moved {
                p.edges.push(Edge {
                    src_node: e.src_node,
                    src_outlet: e.src_outlet,
                    dst_node: next,
                    dst_inlet: InletIdx::new(0),
                });
            }
            if let Some(m) = patch.nesting.get(&x).cloned() {
                p.nesting.insert(next, m);
            }
        }
    }
    p
}
