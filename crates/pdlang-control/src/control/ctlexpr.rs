//! Control `expr` on the STATIC schedule (the loadbang instant),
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
//! libpd / pdlang mode: vanilla Pd's x_vexp semantics
//! ([`crate::expr::pdfold`], docs/DESIGN-parser.md section 3.7) and Pd's `expr_bang` (expression n-1 evaluated and
//! output first, outlet k = expression k); the same inlet rules. A bare name is Pd's `value` variable: each name
//! with a `value` box reads (and `NAME = e` stores) the name's one float, on the static fold the simulation's
//! (`Sim`'s `pd_values`, the build modelling the lifted classes only) and on the run-time control queue the name's
//! value cell, loaded into an extra `$f` slot of the expression ([`bind_q`]); a name with no box reads an int 0
//! after Pd's two `error` posts (`ex_error`); `sys_idx` reads an int 0.
//!
//! A NaN result is output like any other value (the oracle's NaN rule: a NaN equals
//! any NaN). `copysign` whose sign
//! source is a NaN stays refused by the fold. The control binops' NaN refusal is unchanged.
//!
//! An `expr` reached from a `del` dispatch, on the timed schedule
//! or in a patch the run-time control queue lowers is lowered THERE ([`QSim::expr_q`], `QE::Expr`,
//! the IR in `src/lower/sigexpr.rs` `emit_ctl_expr`), with the same inlet rules and outlet orders;
//! what C leaves undefined at run time gets the defined results of [`cfold::eval_rt`]
//! (docs/DESIGN-parser.md section 3.6), and a NaN computed at run time is the target's.

use super::{
    cerr, Arg, CtlOp, MAtom, Node, NodeKind, Patch, QAtom, QSim, QStmt, Sim, QE, QV,
    TIMED_QUEUE_REFUSAL,
};
use crate::control::CellId;
use crate::expr::{self, cfold, pdfold, ExprBox, Profile};
use pdlang_front::compat::ExprDialect;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "ctlexpr_tests.rs"]
mod ctlexpr_tests;

#[cfg(test)]
#[path = "ctlexpr_q_tests.rs"]
mod ctlexpr_q_tests;

#[cfg(test)]
#[path = "ctlexpr_pd_tests.rs"]
mod ctlexpr_pd_tests;

/// The refusal of an `expr` the static loadbang fold does not reach. It is raised
/// with [`TIMED_QUEUE_REFUSAL`]'s text after it, so the timed path's caller takes the patch to the run-time control
/// queue, which lowers `expr`.
pub(crate) const EXPR_STATIC_ONLY: &str =
    "a control `expr` is folded at compile time only at the loadbang instant of the static schedule; one reached from \
     a del dispatch or on the timed schedule is lowered on the run-time control queue";

/// The prefix of the run-time control queue's refusal of an `expr` it cannot lower (a C
/// undefined case on a constant operand, [`cfold::check_rt`]).
pub(crate) const EXPR_QUEUE_REFUSAL: &str = "the run-time control queue refuses this `expr`";

pub(super) fn is_expr_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "expr"
}

/// A control `expr` with an incoming connection (one a message can reach).
pub(super) fn expr_connected_in(patch: &Patch) -> impl Fn(&Node) -> bool + '_ {
    move |n: &Node| is_expr_obj(n) && patch.edges.iter().any(|e| e.dst_node == n.index)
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

fn xerr(n: &Node, e: &expr::ExprError) -> Diag {
    with_code(cerr(n, &format!("expr: {}", e.render())), e)
}

/// `d`, a refusal made from `e`'s text, with `e`'s code (none when `e` has none) and the token its marker points at.
fn with_code(mut d: Diag, e: &expr::ExprError) -> Diag {
    d.expr_at = e.loc();
    match e.code {
        Some(c) => d.code(c),
        None => d,
    }
}

/// The box's atoms as vanilla Pd's expr reads them: `binbuf_gettext`, a
/// number atom written by `atom_string` (`%g` of the t_float: `16777217` is `1.67772e+07`, `2.0` is `2`).
pub(super) fn expr_atoms_pd(n: &Node) -> Vec<String> {
    if !n.body.is_empty() {
        return n
            .body
            .iter()
            .map(|t| match pdfold::pd_float_atom(t) {
                Some(x) => pdfold::fmt_g(x as f32),
                None => t.clone(),
            })
            .collect();
    }
    n.args
        .iter()
        .map(|a| match a {
            Arg::Num(x) => pdfold::fmt_g(*x as f32),
            Arg::Sym(s) => s.clone(),
        })
        .collect()
}

/// Parse and check a control `expr` box in its mode: hvcc's C typing ([`cfold::ty`]), or, in the pd
/// modes (`pd`), vanilla Pd's ([`pdfold::check`]: the constructs it builds, one type per inlet). `Err` = the
/// diagnostic. The class check (`classes.rs`) and [`check_expr_boxes`] both call it in the patch's mode.
pub(crate) fn expr_box_in(n: &Node, pd: bool) -> Result<ExprBox, Diag> {
    if pd {
        let b =
            expr::parse_box_pd(&expr_atoms_pd(n)).map_err(|e| xerr(n, &pdfold::pd_parse_err(e)))?;
        pdfold::check(&b.exprs).map_err(|e| xerr(n, &e))?;
        return Ok(b);
    }
    let b = expr::parse_box(&expr_atoms(n), Profile::Control).map_err(|e| xerr(n, &e))?;
    for e in &b.exprs {
        cfold::ty(e).map_err(|e| xerr(n, &e))?;
    }
    Ok(b)
}

/// A read of a name no `value` box has, in a box whose Pd post of its text a print line does not carry (a `;`).
pub(crate) const PD_EXPR_NOVAR_POST: &str = "a read of a name no `value` box of the patch has, in a box whose text \
     holds a `\\;` (Pd posts the box text over several lines with its \"no such var\" error): not built for vanilla \
     Pd's control expr in this mode";

/// A read of a name no `value` box has inside an `if` branch, on the run-time control queue.
pub(crate) const PD_EXPR_NOVAR_IF: &str = "a read of a name no `value` box of the patch has, inside an `if` branch \
     (Pd's \"no such var\" post depends on the branch taken): not built on the run-time control queue for vanilla \
     Pd's control expr";

/// A bare name in a patch where a nameless `value` is renamed at run time.
pub(crate) const PD_EXPR_NAME_SWITCH: &str = "a bare name in a control `expr` of a patch with a nameless `value` \
     whose name inlet is connected (the name's box may be made at run time): not built for vanilla Pd's control \
     expr in this mode";

/// The `error` print words of Pd's "no such var" posts for the names `reads` (1-based [`ExprBox::names`]
/// indices) in their order, two lines each; `Err` when the box text does not fit a print line.
fn novar_prints(n: &Node, b: &ExprBox, reads: &[u32]) -> Result<Vec<Vec<String>>, Diag> {
    let text = pdfold::exp_string(&expr_atoms_pd(n));
    let mut out = Vec::new();
    for k in reads {
        let name = &b.names[*k as usize - 1];
        let [a, c] = pdfold::novar_post(&text, name)
            .ok_or_else(|| cerr::<Diag>(n, &format!("expr: {}", PD_EXPR_NOVAR_POST)))?;
        out.push(a);
        out.push(c);
    }
    Ok(out)
}

/// Whether a `value` box of the patch has the name `name` (the queue keeps its float in one cell per name).
fn value_box_named(patch: &Patch, name: &str) -> bool {
    patch
        .nodes
        .iter()
        .any(|m| super::desugar::pd_value_name(m).as_deref() == Some(name))
}

/// A pd-mode control `expr` box's bare names (`sys_idx` left out) and, of them, the names its `=` stores write;
/// `None` for another box or one that does not parse.
pub(crate) fn pd_expr_value_names(n: &Node) -> Option<(Vec<String>, Vec<String>)> {
    if !is_expr_obj(n) {
        return None;
    }
    let b = expr_box_in(n, true).ok()?;
    let names = b
        .names
        .iter()
        .filter(|nm| *nm != pdfold::SYS_IDX)
        .cloned()
        .collect();
    let stored = b
        .stores
        .iter()
        .flatten()
        .filter_map(|s| b.names.get(*s as usize - 1).cloned())
        .collect();
    Some((names, stored))
}

/// The plan-time checks of every `expr` box: it parses, and every connection uses one of its
/// inlets (`ExprBox::inlets`) and outlets (one per expression).
pub(super) fn check_expr_boxes(patch: &Patch) -> Result<(), Diag> {
    for n in patch.nodes.iter().filter(|n| is_expr_obj(n)) {
        let b = expr_box_in(
            n,
            patch.compat.rules().expr_dialect() == ExprDialect::PdVexp,
        )?;
        for e in &patch.edges {
            if e.dst_node == n.index && e.dst_inlet >= InletIdx::new(b.inlets) {
                return Err(cerr(
                    n,
                    &format!(
                        "expr: a connection into inlet {}, but this box has {} inlet(s) (its \
                         largest variable)",
                        e.dst_inlet, b.inlets
                    ),
                ));
            }
            if e.src_node == n.index && e.src_outlet >= OutletIdx::new(b.exprs.len()) {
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

impl<'a> QSim<'a> {
    /// `cExpr_onMessage` on the run-time control queue (module doc): the box's args
    /// are f32 state cells (one per inlet); each expression is a [`QE::Expr`] of [`QE::Load`]s of them, evaluated
    /// where the message reaches it.
    pub(super) fn expr_q(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let pd = self.p.compat.rules().expr_dialect() == ExprDialect::PdVexp;
        let b = expr_box_in(n, pd)?;
        let names = self.expr_names(n, &b)?;
        let bound: Vec<expr::Ex> = b.exprs.iter().map(|e| bind_q(e, &b, &names)).collect();
        for e in &bound {
            if pd {
                pdfold::check_rt(e)
            } else {
                cfold::check_rt(e)
            }
            .map_err(|e| {
                with_code(
                    cerr::<Diag>(n, &format!("{}: {}", EXPR_QUEUE_REFUSAL, e.render()))
                        .id("EXPR_QUEUE_REFUSAL"),
                    &e,
                )
            })?;
        }
        if inlet >= InletIdx::new(b.inlets) {
            return Err(
                cerr::<Diag>(n, &format!("expr: this box has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        let node = n.index;
        let c0 = match self.expr_cells.get(&node.untyped()) {
            Some(c) => *c,
            None => {
                let c = CellId::new(self.cells.len() as u32);
                self.cells.extend(std::iter::repeat_n(0.0, b.inlets));
                self.expr_cells.insert(node.untyped(), c);
                c
            }
        };
        if inlet > InletIdx::new(0) {
            if let Some(QAtom::F(v)) = msg.first() {
                self.push(
                    out,
                    QStmt::Store(CellId::new(c0.get() + inlet.index() as u32), v.clone()),
                )?;
            }
            return Ok(());
        }
        if !matches!(msg.first(), Some(QAtom::Bang)) {
            // Only args[0..inlets] are read by an expression (`inlets` = its largest variable).
            for (i, a) in msg.iter().enumerate().take(b.inlets) {
                if let QAtom::F(v) = a {
                    self.push(out, QStmt::Store(c0.offset(i as u32), v.clone()))?;
                }
            }
        }
        let k = b.exprs.len();
        // The inlet cells, then each bound name's `value` cell (the slots `bind_q` reads as `$f`).
        let value_cells: Vec<CellId> = names.iter().filter_map(|x| *x).collect();
        let load = |s: &mut Self, out: &mut Vec<QStmt>| -> Result<Vec<QV>, Diag> {
            (0..b.inlets as u32)
                .map(|i| c0.offset(i))
                .chain(value_cells.iter().copied())
                .map(|c| s.let_(out, QE::Load(c)))
                .collect()
        };
        if pd {
            // Pd's `expr_bang`: expression k-1 evaluated (Pd's semantics, QE::PdExpr) and
            // output, then k-2 (its loads see what that output fed back), ...
            let missing = |m: u32| {
                names[m as usize - 1].is_none() && b.names[m as usize - 1] != pdfold::SYS_IDX
            };
            for o in (0..k).rev() {
                let reads = pdfold::name_reads(&b.exprs[o], &missing)
                    .map_err(|_| cerr::<Diag>(n, &format!("expr: {}", PD_EXPR_NOVAR_IF)))?;
                for words in novar_prints(n, &b, &reads)? {
                    let atoms = words.into_iter().map(QAtom::Sym).collect();
                    self.push(
                        out,
                        QStmt::Print {
                            label: "error".to_string(),
                            atoms,
                        },
                    )?;
                }
                let xs = load(self, out)?;
                let v = self.let_(out, QE::PdExpr(Box::new(bound[o].clone()), xs))?;
                if let Some(s) = b.stores.get(o).copied().flatten() {
                    // `max_ex_var_store`: the stored float is the value's, the expression's result `e`'s.
                    let cell = names[s as usize - 1].ok_or_else(|| {
                        cerr::<Diag>(n, &format!("expr: {}", pdfold::PD_EXPR_STORE_NOVAR))
                    })?;
                    self.push(out, QStmt::Store(cell, v.clone()))?;
                }
                self.emit(
                    node.untyped(),
                    OutletIdx::new(o),
                    &[QAtom::F(v)],
                    out,
                    depth,
                )?;
            }
        } else {
            // hvcc: split object j (expression k-1-j) is outlet j, each evaluated when the message reaches it.
            for j in 0..k {
                let xs = load(self, out)?;
                let v = self.let_(out, QE::Expr(Box::new(b.exprs[k - 1 - j].clone()), xs))?;
                self.emit(
                    node.untyped(),
                    OutletIdx::new(j),
                    &[QAtom::F(v)],
                    out,
                    depth,
                )?;
            }
        }
        Ok(())
    }

    /// Per bare name of the box ([`ExprBox::names`]), the queue cell of its `value` float (one cell per name,
    /// `send_pd_value`'s), or `None` for a name no `value` box has (and `sys_idx`).
    fn expr_names(&mut self, n: &Node, b: &ExprBox) -> Result<Vec<Option<CellId>>, Diag> {
        if b.names.is_empty() {
            return Ok(Vec::new());
        }
        if self
            .p
            .nodes
            .iter()
            .any(|m| super::symvals::is_pd_value_switch(self.p, m))
        {
            return Err(cerr(n, &format!("expr: {}", PD_EXPR_NAME_SWITCH)));
        }
        let mut out = Vec::new();
        for name in &b.names {
            out.push(
                if name != pdfold::SYS_IDX && value_box_named(self.p, name) {
                    Some(self.cell(
                        super::pd_value_cell_node(self.p, name, n.index).untyped(),
                        0.0,
                    ))
                } else {
                    None
                },
            );
        }
        Ok(out)
    }
}

/// `e` with its bare names bound for the queue: the j-th name with a `value` cell reads the slot `$f(inlets + j + 1)`
/// (`expr_q` loads that cell there), the others an int 0 ([`pdfold::bind_names`]).
fn bind_q(e: &expr::Ex, b: &ExprBox, names: &[Option<CellId>]) -> expr::Ex {
    if b.names.is_empty() {
        return e.clone();
    }
    let slot = |k: u32| {
        let i = k as usize - 1;
        names[i]?;
        Some((b.inlets + names[..i].iter().filter(|x| x.is_some()).count() + 1) as u32)
    };
    pdfold::bind_names(e, &b.names, &slot)
}

impl<'a> Sim<'a> {
    /// `cExpr_onMessage` on the static loadbang instant (module doc).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn expr_obj(
        &mut self,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[MAtom],
        cur: Option<usize>,
        ops: &mut Vec<CtlOp>,
        depth: usize,
    ) -> Result<(), Diag> {
        if cur.is_some() || self.tq.is_some() {
            // The timed path's caller takes a patch refused with TIMED_QUEUE_REFUSAL to the
            // run-time control queue, which lowers `expr` (QSim::expr_q).
            return Err(super::timed::timed_queue_refusal(
                self.patch,
                n,
                &format!("{}; {}", EXPR_STATIC_ONLY, TIMED_QUEUE_REFUSAL),
            ));
        }
        let b = expr_box_in(
            n,
            self.patch.compat.rules().expr_dialect() == ExprDialect::PdVexp,
        )?;
        if inlet >= InletIdx::new(b.inlets) {
            return Err(
                cerr::<Diag>(n, &format!("expr: this box has no inlet {}", inlet))
                    .code(Code::HvccPort),
            );
        }
        let node = n.index;
        let args = self
            .expr_args
            .entry(node.untyped())
            .or_insert_with(|| vec![0.0; expr::MAX_EXPR_ARGS]);
        if inlet > InletIdx::new(0) {
            if let Some(MAtom::F(v)) = msg.first() {
                args[inlet.index()] = *v;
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
        if self.patch.compat.rules().expr_dialect() == ExprDialect::PdVexp {
            // Pd's `expr_bang` (x_vexp_if.c): expression k-1 is evaluated with Pd's
            // semantics (pdfold) and output on outlet k-1, then expression k-2 (which sees what that output fed
            // back into a cold inlet), ... A NaN is the value libpd computes (x86, the container's glibc).
            // A bare name a `value` box has reads the name's float (`Sim`'s `pd_values`, each expression seeing
            // the stores made before it), only on the build that models the lifted classes, where every `value` box
            // of the patch is modelled (`observable_values`); elsewhere such a patch keeps the run-time control
            // queue. Every other bare name but `sys_idx` is one no `value` box has.
            let valued = |name: &str| name != pdfold::SYS_IDX && value_box_named(self.patch, name);
            if !self.line_static && b.names.iter().any(|nm| valued(nm)) {
                return Err(super::timed::timed_queue_refusal(
                    self.patch,
                    n,
                    &format!("{}; {}", EXPR_STATIC_ONLY, TIMED_QUEUE_REFUSAL),
                ));
            }
            for o in (0..k).rev() {
                let store = b.stores.get(o).copied().flatten();
                let stored = store.map(|s| b.names[s as usize - 1].clone());
                if stored.as_deref().is_some_and(|nm| !valued(nm)) {
                    return Err(cerr(n, &format!("expr: {}", pdfold::PD_EXPR_STORE_NOVAR)));
                }
                let names = b
                    .names
                    .iter()
                    .map(|name| {
                        if name == pdfold::SYS_IDX {
                            pdfold::PdName::Idx
                        } else if valued(name) {
                            pdfold::PdName::Val(self.pd_values.get(name).copied().unwrap_or(0.0))
                        } else {
                            pdfold::PdName::Missing
                        }
                    })
                    .collect();
                let snap = self.expr_args[&node.untyped()].clone();
                let mut cx = pdfold::PdCtx::default();
                cx.names = names;
                let v = pdfold::eval(&b.exprs[o], &snap, &mut cx)
                    .map_err(|e| xerr(n, &e))?
                    .to_f32();
                // `max_ex_var_store`: the stored float is the value's, the expression's result `e`'s.
                if let Some(nm) = stored {
                    self.pd_values.insert(nm, v);
                }
                // Pd's `ex_error` posts, two per read of a name with no `value` box, before the output.
                for words in novar_prints(n, &b, &cx.novar)? {
                    ops.push(CtlOp::Print {
                        label: "error".to_string(),
                        atoms: words.into_iter().map(MAtom::Sym).collect(),
                    });
                }
                self.emit(
                    n.index.untyped(),
                    OutletIdx::new(o),
                    &[MAtom::F(v)],
                    None,
                    ops,
                    depth,
                )?;
            }
        } else {
            // hvcc: split object j (expression k-1-j) is outlet j, each evaluated when the message
            // reaches it, in split order. A NaN result is output like any other value (the oracle's NaN rule: a NaN
            // equals any NaN, whatever its sign or payload); `copysign` whose sign source is a NaN
            // stays refused by the fold (cfold), since its result is not a NaN.
            for j in 0..k {
                let snap = self.expr_args[&node.untyped()].clone();
                let v = cfold::eval_f32(&b.exprs[k - 1 - j], &snap).map_err(|e| xerr(n, &e))?;
                self.emit(
                    n.index.untyped(),
                    OutletIdx::new(j),
                    &[MAtom::F(v)],
                    None,
                    ops,
                    depth,
                )?;
            }
        }
        Ok(())
    }
}
