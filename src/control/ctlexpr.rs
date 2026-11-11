//! Cycle 136 (w1-ctlexpr, D4 step 1): control `expr` on the STATIC schedule (the loadbang instant),
//! folded at compile time with hvcc's C semantics ([`crate::expr::cfold`]).
//!
//! hvcc (the oracle in hvcc mode):
//! * pd2hv `PdParser` splits a box at `\;` into one `__expr` object per expression, in REVERSED
//!   order (`expressions.reverse()`, "only expr seems to require this"); split object j is outlet j
//!   (`from_graph_indices[from_outlet]`), so outlet j carries expression `n-1-j`, and a connection
//!   into the box fans out to every split object in that order: the outputs fire j = 0, 1, ...
//!   Every split object has the box's inlet count (the largest `$fN` / `$iN` / `$sN` / `$vN`, at
//!   least 1: `max_inlet`).
//! * `cExpr_onMessage` (HvControlExpr.c): inlet 0 stores every float element i of the message in
//!   `args[i]` (a bang stores nothing), then outputs `evaluate(args)`; inlets 1.. store a float in
//!   `args[inlet]` and output nothing; `args` start at 0.0f (`cExpr_init`).
//!
//! libpd / pdlang mode (operator decision K2: where Pd's rule is not built yet, the pd modes keep
//! hvcc's): the same fold, inlets and C typing; only the multi-expression OUTLET order is Pd's
//! (`expr_bang`: every expression evaluated first, then `outlet_float` from the last outlet to the
//! first, outlet k = expression k). Pd's own expression semantics are D4 step 4.
//!
//! Not lowered yet (each refused with its cause): an `expr` reached from a `del` dispatch, on the
//! timed schedule or on the run-time control queue (D4 step 3), and a NaN result whose sign could
//! be observed (as the control binops, BF-19).

use super::*;
use crate::expr::{self, cfold, ExprBox, Profile};

#[cfg(test)]
#[path = "ctlexpr_cycle136_tests.rs"]
mod ctlexpr_cycle136_tests;

/// The refusal of an `expr` the static loadbang fold does not reach.
pub const EXPR_STATIC_ONLY: &str = "a control `expr` is folded only at the loadbang instant of the \
     static schedule (not from a del dispatch nor on the timed schedule); the run-time control \
     queue does not lower `expr` yet";

/// The refusal of the run-time control queue (`build_queue`) for a patch holding an `expr`.
pub const EXPR_QUEUE_REFUSAL: &str = "the run-time control queue does not lower `expr` yet";

pub(super) fn is_expr_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "expr"
}

/// The box's argument atoms as the file holds them: pdtree keeps them in `body`; a node built by
/// pdparse (no `body`) gets them back from its args (a number's text is then Rust's shortest form).
pub(super) fn expr_atoms(n: &Node) -> Vec<String> {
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

fn xerr(n: &Node, e: &expr::ExprError) -> String {
    cerr(n, &format!("expr: {}", e.render()))
}

/// Parse and type-check a control `expr` box (control / C profile). `Err` = the diagnostic.
pub fn expr_box(n: &Node) -> Result<ExprBox, String> {
    let b = expr::parse_box(&expr_atoms(n), Profile::Control).map_err(|e| xerr(n, &e))?;
    for e in &b.exprs {
        cfold::ty(e).map_err(|e| xerr(n, &e))?;
    }
    Ok(b)
}

/// The plan-time checks of every `expr` box: it parses, and every connection uses one of its
/// inlets (`ExprBox::inlets`) and outlets (one per expression).
pub(super) fn check_expr_boxes(patch: &Patch) -> Result<(), String> {
    for n in patch.nodes.iter().filter(|n| is_expr_obj(n)) {
        let b = expr_box(n)?;
        for e in &patch.edges {
            if e.dst_node == n.index && e.dst_inlet >= b.inlets {
                return Err(cerr(
                    n,
                    &format!(
                        "expr: a connection into inlet {}, but this box has {} inlet(s) (its \
                         largest variable)",
                        e.dst_inlet, b.inlets
                    ),
                ));
            }
            if e.src_node == n.index && e.src_outlet >= b.exprs.len() {
                return Err(cerr(
                    n,
                    &format!(
                        "expr: a connection from outlet {}, but this box has {} outlet(s) (one \
                         per expression)",
                        e.src_outlet,
                        b.exprs.len()
                    ),
                ));
            }
        }
    }
    Ok(())
}

impl<'a> Sim<'a> {
    /// `cExpr_onMessage` on the static loadbang instant (module doc).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn expr_obj(
        &mut self,
        n: &'a Node,
        inlet: usize,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        if cur.is_some() || self.tq.is_some() {
            return Err(cerr(n, EXPR_STATIC_ONLY));
        }
        let b = expr_box(n)?;
        if inlet >= b.inlets {
            return Err(cerr(
                n,
                &format!("expr: this box has no inlet {}", inlet),
            ));
        }
        let node = n.index;
        let args = self
            .expr_args
            .entry(node)
            .or_insert_with(|| vec![0.0; expr::MAX_EXPR_ARGS]);
        if inlet > 0 {
            if let Some(MAtom::F(v)) = msg.first() {
                args[inlet] = *v;
            }
            return Ok(());
        }
        if !matches!(msg.first(), Some(MAtom::Bang)) {
            for (i, a) in msg.iter().enumerate().take(expr::MAX_EXPR_ARGS) {
                if let MAtom::F(v) = a {
                    args[i] = *v;
                }
            }
        }
        let k = b.exprs.len();
        if self.patch.compat.follows_pd() {
            // Pd's `expr_bang`: evaluate every expression, then output from the last outlet.
            let snap = args.clone();
            let mut vals = Vec::with_capacity(k);
            for e in &b.exprs {
                vals.push(cfold::eval_f32(e, &snap).map_err(|e| xerr(n, &e))?);
            }
            for o in (0..k).rev() {
                self.expr_emit(n, o, vals[o], ops, depth)?;
            }
        } else {
            // hvcc: split object j (expression k-1-j) is outlet j, each evaluated when the message
            // reaches it, in split order.
            for j in 0..k {
                let snap = self.expr_args[&node].clone();
                let v = cfold::eval_f32(&b.exprs[k - 1 - j], &snap).map_err(|e| xerr(n, &e))?;
                self.expr_emit(n, j, v, ops, depth)?;
            }
        }
        Ok(())
    }

    fn expr_emit(
        &mut self,
        n: &'a Node,
        outlet: usize,
        v: f32,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), String> {
        if v.is_nan() && !self.nan_unobserved(n.index, outlet, 0) {
            return Err(cerr(
                n,
                &format!(
                    "expr: the result on outlet {} is NaN: its sign / payload is target-defined \
                     (x86 SSE makes a negative default NaN, wasm and ARM a positive one), and a \
                     receiver could observe it",
                    outlet
                ),
            ));
        }
        self.emit(n.index, outlet, &[MAtom::F(v)], None, ops, depth)
    }

    /// Can no receiver of (`node`, `outlet`) observe a NaN's sign / payload? Every receiver must be
    /// another `expr` (whose fold refuses `copysign` from a NaN and whose own NaN output is checked
    /// again), a NaN-insensitive control binop (BF-19: the comparisons, `&&`, `||`), or a `__var`
    /// (`f` / a floatatom) whose own outlet passes this check.
    fn nan_unobserved(&self, node: usize, outlet: usize, depth: usize) -> bool {
        if depth > 16 {
            return false;
        }
        match self.out.get(&(node, outlet)) {
            Some(dsts) if !dsts.is_empty() => dsts.iter().all(|(d, _)| {
                match self.patch.node(*d).filter(|m| m.kind == NodeKind::Object) {
                    Some(m) if is_expr_obj(m) => true,
                    Some(m) if m.name == HV_VAR => self.nan_unobserved(*d, 0, depth + 1),
                    Some(m) => binop_of(&m.name)
                        .map(binop_nan_insensitive)
                        .unwrap_or(false),
                    None => false,
                }
            }),
            _ => false,
        }
    }
}
