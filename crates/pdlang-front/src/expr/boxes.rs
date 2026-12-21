//! The box checks of `expr~` and `fexpr~` (parse the box, gate what the lowering builds), kept
//! out of `lower` so the control layer can call them without naming `lower`. They use only `crate::expr` and `pdparse`; the emitters stay in `lower`.

use crate::diag::{Code, Diag};
use crate::expr::{self, Ex, ExprBox, Profile, UnOp as XUn, VarKind};
use crate::ids::InletIdx;
use crate::pdparse;

/// The box's argument atoms (the raw file text when the front end kept it).
fn atoms(n: &pdparse::Node) -> Vec<String> {
    if !n.body.is_empty() {
        return n.body.clone();
    }
    n.args
        .iter()
        .map(|a| match a {
            pdparse::Arg::Num(x) => format!("{}", x),
            pdparse::Arg::Sym(s) => s.clone(),
        })
        .collect()
}

/// Parse an `expr~` box with hvcc's expr~ grammar and check what hvcc's expr~ build accepts. `Err` = the message
/// (an `[expr-at A:O]` marker where the parser has a position), the parser's code kept.
pub fn sig_expr_box(n: &pdparse::Node) -> Result<ExprBox, Diag> {
    let at = |e: &expr::ExprError| {
        let mut d =
            crate::diag!("`expr~` (node {}): {}", n.index, e.render()).at_node(n.index, "expr~");
        d.expr_at = e.loc;
        match e.code {
            Some(c) => d.code(c),
            None => d,
        }
    };
    let b = expr::parse_box(&atoms(n), Profile::HvccSignal).map_err(|e| at(&e))?;
    fn gate(e: &Ex) -> Result<(), expr::ExprError> {
        match e {
            Ex::Var {
                kind: VarKind::I,
                loc,
                ..
            } => Err(expr::ExprError::at(
                *loc,
                "`$i` variables are not supported in an `expr~` (hvcc's expr~ binds only `$v` / `$f`; its \
                 build fails)",
            )),
            Ex::Var { .. } | Ex::Num { .. } => Ok(()),
            Ex::Un { e, .. } => gate(e),
            Ex::Bin { l, r, .. } => {
                gate(l)?;
                gate(r)
            }
            Ex::Call { f, args, loc } => {
                if *f == "drem" {
                    return Err(expr::ExprError::at(
                        *loc,
                        "`drem` is not supported in an `expr~` (hvcc's expr~ has no drem; its build fails)",
                    ));
                }
                args.iter().try_for_each(gate)
            }
        }
    }
    for e in &b.exprs {
        gate(e).map_err(|e| at(&e))?;
    }
    if b.exprs.len() >= 128 {
        return Err(crate::diag!(
            "`expr~` (node {}) has {} expressions: pdlang lowers at most 127",
            n.index,
            b.exprs.len()
        )
        .at_node(n.index, "expr~"));
    }
    Ok(b)
}

/// The refusal of a `$f` / `$i` (control) inlet of an `expr~` in libpd / pdlang mode that this lowering does not
/// build: one a signal or a message other than a float reaches (vanilla Pd's inlet takes a float only).
pub const EXPR_SIG_PD_CONTROL_INLET: &str = "a signal or a message other than a float into a `$f` / `$i` (control) \
     inlet of an `expr~` is not built in libpd / pdlang mode (vanilla Pd's inlet takes only a float, which the \
     expression reads at each block)";

/// The refusal of `$f1` / `$i1` in an `expr~` (the main inlet is a signal inlet).
pub const EXPR_SIG_PD_MAIN_CONTROL: &str = "`$f1` / `$i1` in an `expr~` is refused: vanilla Pd posts \"first inlet \
     of expr~/fexpr~ can only be a vector\" and does not create the box; read the main inlet as `$v1`";

/// The refusal of an `if` whose condition reads a `$f` / `$i` and whose branches Pd may type differently where the
/// type changes the value.
pub const EXPR_SIG_PD_IF_MIXED: &str = "an `if` whose condition reads a `$f` / `$i` inlet and whose branches have \
     different types (an int and a float, or a scalar and a vector) is built only where its value is converted to \
     `t_float` (the top of the expression, an operand beside a vector); elsewhere vanilla Pd's type is the chosen \
     branch's, known only at run time";

/// The inlets an `expr~` box reads as `$f` / `$i` (`$f1` is inlet 0).
pub fn pd_ctl_inlets(b: &ExprBox) -> Vec<InletIdx> {
    fn walk(e: &Ex, out: &mut Vec<InletIdx>) {
        match e {
            Ex::Var { kind, n, idx, .. } => {
                if matches!(kind, VarKind::F | VarKind::I) {
                    let inlet = InletIdx::new(*n as usize - 1);
                    if !out.contains(&inlet) {
                        out.push(inlet);
                    }
                }
                if let Some(i) = idx {
                    walk(i, out);
                }
            }
            Ex::Num { .. } => {}
            Ex::Un { e, .. } => walk(e, out),
            Ex::Bin { l, r, .. } => {
                walk(l, out);
                walk(r, out);
            }
            Ex::Call { args, .. } => args.iter().for_each(|a| walk(a, out)),
        }
    }
    let mut out = Vec::new();
    b.exprs.iter().for_each(|e| walk(e, &mut out));
    out
}

/// Whether `e` reads a `$f` / `$i` inlet (a control inlet, read once per block as a scalar).
pub fn has_ctl(e: &Ex) -> bool {
    match e {
        Ex::Var { kind, .. } => matches!(kind, VarKind::F | VarKind::I),
        Ex::Num { .. } => false,
        Ex::Un { e, .. } => has_ctl(e),
        Ex::Bin { l, r, .. } => has_ctl(l) || has_ctl(r),
        Ex::Call { args, .. } => args.iter().any(has_ctl),
    }
}

/// The box's atoms as vanilla Pd's expr~ reads them (`binbuf_gettext`: a number atom is `%g` of its t_float), as
/// control `expr` does in the pd modes (`control::ctlexpr::expr_atoms_pd`).
fn pd_atoms(n: &pdparse::Node) -> Vec<String> {
    use crate::expr::pdfold::{fmt_g, pd_float_atom};
    if !n.body.is_empty() {
        return n
            .body
            .iter()
            .map(|t| match pd_float_atom(t) {
                Some(x) => fmt_g(x as f32),
                None => t.clone(),
            })
            .collect();
    }
    n.args
        .iter()
        .map(|a| match a {
            pdparse::Arg::Num(x) => fmt_g(*x as f32),
            pdparse::Arg::Sym(s) => s.clone(),
        })
        .collect()
}

/// Whether `e` reads a `$v` inlet (a vector subtree).
pub fn has_vec(e: &Ex) -> bool {
    match e {
        Ex::Var { kind, .. } => *kind == VarKind::V,
        Ex::Num { .. } => false,
        Ex::Un { e, .. } => has_vec(e),
        Ex::Bin { l, r, .. } => has_vec(l) || has_vec(r),
        Ex::Call { args, .. } => args.iter().any(has_vec),
    }
}

/// A constant (no `$v`, `$f` or `$i`) subtree's value, as Pd's control evaluation computes it (`pdfold::eval`).
pub fn pd_scalar(e: &Ex) -> Result<expr::pdfold::PVal, expr::ExprError> {
    expr::pdfold::eval(e, &[], &mut expr::pdfold::PdCtx::default())
}

/// `e` with every `if` whose condition is a constant replaced by the branch Pd evaluates (`ex_if`: one branch, its
/// type kept); `Err` when a constant subtree does not fold (an x86 `idiv` trap in Pd).
pub fn pd_simplify(e: &Ex) -> Result<Ex, expr::ExprError> {
    Ok(match e {
        Ex::Num { .. } | Ex::Var { .. } => e.clone(),
        Ex::Un { op, e: x, loc } => Ex::Un {
            op: *op,
            e: Box::new(pd_simplify(x)?),
            loc: *loc,
        },
        Ex::Bin { op, l, r, loc } => Ex::Bin {
            op: *op,
            l: Box::new(pd_simplify(l)?),
            r: Box::new(pd_simplify(r)?),
            loc: *loc,
        },
        Ex::Call { f, args, loc } => {
            if *f == "if" && !has_vec(&args[0]) && !has_ctl(&args[0]) {
                let c = pd_scalar(&pd_simplify(&args[0])?)?;
                return pd_simplify(if c.truth() { &args[1] } else { &args[2] });
            }
            Ex::Call {
                f,
                args: args.iter().map(pd_simplify).collect::<Result<_, _>>()?,
                loc: *loc,
            }
        }
    })
}

/// Every constant subtree of a simplified expression folds (a trap is refused), and every `if` with a `$f` / `$i`
/// condition has its value's type known where the type matters ([`EXPR_SIG_PD_IF_MIXED`]). `float_ctx`: `e`'s value
/// is converted to `t_float` (the top of the expression, an operand of an operator or function beside a vector
/// operand, a branch of an `if` with a vector condition), where an int and a float of one value give one result.
fn pd_check_folds(e: &Ex, float_ctx: bool) -> Result<(), expr::ExprError> {
    if !has_vec(e) {
        if has_ctl(e) {
            // A run-time scalar, computed as control `expr` computes it: an `if` with branches of two types only at
            // the subtree's top (a vector operand's neighbour or the expression's top, so converted to `t_float`).
            return expr::pdfold::check_rt(e).map_err(|x| {
                if x.msg == expr::pdfold::PD_EXPR_IF_MIXED {
                    expr::ExprError {
                        loc: x.loc,
                        msg: EXPR_SIG_PD_IF_MIXED.to_string(),
                        code: None,
                    }
                } else {
                    x
                }
            });
        }
        return pd_scalar(e).map(|_| ());
    }
    match e {
        Ex::Num { .. } | Ex::Var { .. } => Ok(()),
        Ex::Un { e, .. } => pd_check_folds(e, false),
        Ex::Bin { l, r, .. } => {
            pd_check_folds(l, has_vec(r))?;
            pd_check_folds(r, has_vec(l))
        }
        Ex::Call { f, args, loc } if *f == "if" && !has_vec(&args[0]) => {
            // A `$f` / `$i` condition (a constant one was folded): one branch for the whole block, a scalar or a
            // vector, so a scalar branch beside a vector one has the vector's float type only where the value is
            // converted to `t_float` anyway.
            if has_vec(&args[1]) != has_vec(&args[2]) && !float_ctx {
                return Err(expr::ExprError::at(*loc, EXPR_SIG_PD_IF_MIXED));
            }
            pd_check_folds(&args[0], false)?;
            pd_check_folds(&args[1], float_ctx)?;
            pd_check_folds(&args[2], float_ctx)
        }
        Ex::Call { f, args, .. } => {
            let vec_if = *f == "if";
            args.iter().enumerate().try_for_each(|(i, a)| {
                let beside = args.iter().enumerate().any(|(j, b)| j != i && has_vec(b));
                pd_check_folds(a, (vec_if && i > 0) || (!vec_if && beside))
            })
        }
    }
}

/// Parse an `expr~` box with vanilla Pd's grammar and check what this lowering builds (`$v` inlets, `$f` / `$i`
/// inlets past the main one, constants).
/// `Err` = the message (an `[expr-at A:O]` marker where the parser has a position).
pub fn pd_sig_expr_box(n: &pdparse::Node) -> Result<ExprBox, Diag> {
    use crate::expr::pdfold;
    // The error's code is kept: the rewording names the box, never another code's words.
    let at = |e: &expr::ExprError| {
        let mut d = crate::diag!(
            "`expr~` (node {}): {}",
            n.index,
            e.render()
                .replace("vanilla Pd's control expr", "vanilla Pd's expr~")
        )
        .at_node(n.index, "expr~");
        d.expr_at = e.loc;
        match e.code {
            Some(c) => d.code(c),
            None => d,
        }
    };
    let b = expr::parse_box(&pd_atoms(n), Profile::PdSignal)
        .map_err(|e| at(&pdfold::pd_parse_err(e)))?;
    fn gate(e: &Ex) -> Result<(), expr::ExprError> {
        match e {
            Ex::Var { kind, n, loc, .. } => match kind {
                VarKind::V => Ok(()),
                // A control inlet past the main one: the float last sent to it (a `sig~` in front of it,
                // `lower/sigexpr/inlets.rs`), an unfed one Pd's initial 0.
                VarKind::F | VarKind::I if *n > 1 => Ok(()),
                VarKind::F | VarKind::I => Err(expr::ExprError::at(*loc, EXPR_SIG_PD_MAIN_CONTROL)),
                _ => Err(expr::ExprError::at(*loc, pdfold::PD_EXPR_SYMBOL_REFUSAL)),
            },
            Ex::Num { .. } => Ok(()),
            Ex::Un { op, e: x, loc } => {
                if *op == XUn::Plus {
                    return Err(expr::ExprError::at(*loc, pdfold::PD_EXPR_NO_UNARY_PLUS));
                }
                gate(x)
            }
            Ex::Bin { l, r, .. } => {
                gate(l)?;
                gate(r)
            }
            Ex::Call { f, args, loc } => {
                if *f == "drem" {
                    return Err(expr::ExprError::at(*loc, pdfold::PD_EXPR_NO_DREM));
                }
                args.iter().try_for_each(gate)
            }
        }
    }
    for e in &b.exprs {
        gate(e).map_err(|e| at(&e))?;
        pd_check_folds(&pd_simplify(e).map_err(|e| at(&e))?, true).map_err(|e| at(&e))?;
    }
    if b.exprs.len() >= 128 {
        return Err(crate::diag!(
            "`expr~` (node {}) has {} expressions: pdlang lowers at most 127",
            n.index,
            b.exprs.len()
        )
        .at_node(n.index, "expr~"));
    }
    Ok(b)
}

/// The refusal of a `$f` / `$i` (control) inlet of an `fexpr~` in libpd / pdlang mode that this lowering does not
/// build: one the box also reads as `$x` or `$y` of the same number, or one a signal or a message other than a float
/// reaches.
pub const FEXPR_PD_CONTROL_INLET: &str = "a `$f` / `$i` (control) inlet of an `fexpr~` that the box also reads as \
     `$x` or `$y` of the same number, or that takes a signal or a message other than a float, is not built in libpd \
     / pdlang mode";

/// The refusal of a message connection into an `fexpr~` inlet in libpd / pdlang mode that this lowering does not
/// build (a float into an inlet that takes no signal is that inlet's value, `lower/sigexpr/inlets.rs`; a message box
/// of one constant `stop`, `start`, `clear` or `set` message into the left inlet is Pd's method, [`pd_fexpr_meth`]
/// and `lower/sigexpr.rs` `FxMeth`).
pub const FEXPR_PD_MESSAGE_REFUSAL: &str = "a message into an `fexpr~` inlet (a method sent by anything but a \
     message box of one constant `stop` / `start` / `clear` / `set` message into the left inlet, any other message \
     but a float, or a float into an inlet that also takes a signal) is not built in libpd / pdlang mode; feed values \
     through `sig~`";

/// The refusal of a constant `$y` history index strictly between -1 and 0.
pub const FEXPR_PD_Y_INDEX_CURRENT: &str = "a constant `$y` history index between -1 and 0 (vanilla Pd blends the \
     result being computed, which for this expression still holds the sample of 64 samples back, with the previous \
     one) is not built in libpd / pdlang mode; use an index of -1 or below";

/// The refusal of a constant history index outside the range this lowering builds.
pub const FEXPR_PD_INDEX_RANGE: &str = "an `fexpr~` history index outside -64..0 for `$x` or -64..-1 for `$y` \
     (vanilla Pd posts to its console and reads index 0 for a later `$x`, -1 for a later `$y`, the oldest sample \
     for an earlier one) is not built in libpd / pdlang mode";

/// The refusal of `$yN` with N above the box's expression count.
pub const FEXPR_PD_Y_RANGE: &str =
    "`$yN` above the `fexpr~`'s expression count (vanilla Pd reads 0 and posts \
     \"not that many expr's\") is not built in libpd / pdlang mode";

/// The vector size whose history Pd's fexpr~ keeps (`exp_vsize`, Pd's 64-sample block).
pub const FEXPR_VSIZE: i64 = 64;

/// The ring depth of a box with a run-time history index ([`FxLeaf::Run`]): Pd's current and previous 64-sample
/// blocks, the furthest a `cal_sigidx` read reaches (x_vexp.c:1772-1822: the previous block's first sample at the
/// current block's last position is 127 samples back).
pub const FEXPR_RUN_DEPTH: usize = 2 * FEXPR_VSIZE as usize;

/// One history read of a pd-mode `fexpr~` (`$xN[k]` / `$yN[k]`, a bare `$xN` / `$yN` as `[0]` / `[-1]`).
#[derive(Clone, Debug, PartialEq)]
pub enum FxLeaf {
    /// A constant integer index: (`X` | `Y`, N >= 1, m = samples back: `$x` 0..=64, `$y` 1..=64).
    At(VarKind, u32, u32),
    /// A constant fractional index k in (-64, 0) for `$x`, (-64, -1) for `$y`: m = -(int) k samples back and
    /// `rem` = k - (int) k (binary32, negative). Pd's `cal_sigidx` reads `a + rem * (a - b)`, `a` the value m
    /// samples back and `b` the one m + 1 back, in each case of its current / previous block split.
    Frac(VarKind, u32, u32, f32),
    /// An index evaluated at every sample: its expression (history leaves replaced as in [`FexprBox::exprs`]) and
    /// the (0-based) expression of the box it is read in. Pd's whole rule, `eval_sigidx` then `cal_sigidx`.
    Run(VarKind, u32, Ex, usize),
}

/// A pd-mode `fexpr~` box as this lowering builds it.
#[derive(Clone, Debug)]
pub struct FexprBox {
    /// The expressions in box order, every history leaf replaced by `$f(L+1)`, `L` its index in `leaves`.
    pub exprs: Vec<Ex>,
    /// The history leaves: the constant ones distinct, each run-time one on its own. A [`FxLeaf::Run`] leaf
    /// comes after the leaves its index reads.
    pub leaves: Vec<FxLeaf>,
    /// The box's inlets: its largest `$xN`, at least one.
    pub inlets: usize,
    /// Words per ring: the furthest the box reads back (0: no ring); [`FEXPR_RUN_DEPTH`] with a run-time index.
    pub depth: usize,
    /// The inlets (1-based) read with m >= 1, in ring order.
    pub xr: Vec<u32>,
    /// The expressions (1-based) read as `$y`, in ring order after `xr`.
    pub yr: Vec<u32>,
    /// Inlet 1 ends typed by a bare `$y` (Pd's ET_YO, [`expr::ExprBox::inlet1_y`]) and the box reads
    /// `$x1` back: Pd never saves inlet 1's block, so a `$x1[-m]` before the block start reads 0. The slot then
    /// has one more word after the rings, the sample's position in Pd's 64-sample block (i32, 0..63).
    pub x1_zero: bool,
}

impl FexprBox {
    /// The words of the box's state slot: 0 = the ring position (i32, 0..depth-1), then each ring's `depth` f32s,
    /// then (with [`FexprBox::x1_zero`] or a run-time index) the block position.
    pub fn words(&self) -> usize {
        1 + self.depth * (self.xr.len() + self.yr.len()) + self.has_blk() as usize
    }

    /// Does the box read a history index evaluated at every sample ([`FxLeaf::Run`])?
    pub fn has_run(&self) -> bool {
        self.leaves.iter().any(|l| matches!(l, FxLeaf::Run(..)))
    }

    /// Does the slot keep the sample's position in Pd's 64-sample block (its last word)?
    pub fn has_blk(&self) -> bool {
        self.x1_zero || self.has_run()
    }

    /// How many leading leaves expression `j` reads: its largest `$f` argument number (0: none).
    pub fn args_of(&self, j: usize) -> usize {
        let mut vs = Vec::new();
        self.exprs[j].vars(&mut vs);
        vs.iter().map(|v| v.1 as usize).max().unwrap_or(0)
    }

    pub fn ring(&self, kind: VarKind, n: u32) -> usize {
        if kind == VarKind::X {
            self.xr.iter().position(|&k| k == n).expect("x ring")
        } else {
            self.xr.len() + self.yr.iter().position(|&k| k == n).expect("y ring")
        }
    }
}

/// A history index as Pd's `eval_sigidx` splits it (x_vexp.c:1668-1700): a constant's `i = (int) k` and
/// `rem_i = k - i`, or one evaluated at every sample.
enum FxIdx {
    Int(i64),
    Frac(i64, f32),
    Run,
}

/// A history index's constant value (Pd's fold of the index expression), [`FxIdx::Run`] when it reads a
/// variable, or the refusal.
fn fexpr_index(i: &Ex) -> Result<FxIdx, expr::ExprError> {
    use expr::pdfold::PVal;
    let mut vs = Vec::new();
    i.vars(&mut vs);
    if !vs.is_empty() {
        return Ok(FxIdx::Run);
    }
    match pd_scalar(i)? {
        PVal::I(k) => Ok(FxIdx::Int(k)),
        PVal::F(f) if !f.is_finite() => Err(expr::ExprError::at(i.loc(), FEXPR_PD_INDEX_RANGE)),
        // eval_sigidx: `i = (int) f; rem_i = f - i`: an integral float is the integer index.
        PVal::F(f) if f.fract() == 0.0 => Ok(FxIdx::Int(f as i64)),
        PVal::F(f) => Ok(FxIdx::Frac(f.trunc() as i64, f - f.trunc())),
    }
}

/// `e` (expression `j` of the box) with every history leaf replaced by its `$f` argument (pushed into `leaves`),
/// and the pd-mode gate.
fn fexpr_rewrite(
    e: &Ex,
    nexpr: usize,
    j: usize,
    leaves: &mut Vec<FxLeaf>,
) -> Result<Ex, expr::ExprError> {
    use expr::pdfold;
    Ok(match e {
        Ex::Var { kind, n, idx, loc } => match kind {
            VarKind::X | VarKind::Y => {
                let x = *kind == VarKind::X;
                if !x && *n as usize > nexpr {
                    return Err(expr::ExprError::at(*loc, FEXPR_PD_Y_RANGE));
                }
                let l = idx.as_ref().map(|i| i.loc()).unwrap_or(*loc);
                let range = || expr::ExprError::at(l, FEXPR_PD_INDEX_RANGE);
                let hi = if x { 0 } else { -1 };
                let leaf = match idx {
                    None => FxLeaf::At(*kind, *n, !x as u32),
                    Some(i) => match fexpr_index(i)? {
                        FxIdx::Int(k) if k > hi || k < -FEXPR_VSIZE => return Err(range()),
                        FxIdx::Int(k) => FxLeaf::At(*kind, *n, (-k) as u32),
                        // A fractional k lies strictly between two integers: `(int) k` = t, k in (t - 1, t).
                        FxIdx::Frac(t, _) if t > 0 || t <= -FEXPR_VSIZE => return Err(range()),
                        FxIdx::Frac(_, rem) if rem > 0.0 => return Err(range()),
                        FxIdx::Frac(0, _) if !x => {
                            return Err(expr::ExprError::at(l, FEXPR_PD_Y_INDEX_CURRENT))
                        }
                        FxIdx::Frac(t, rem) => FxLeaf::Frac(*kind, *n, (-t) as u32, rem),
                        FxIdx::Run => {
                            let r = fexpr_rewrite(i, nexpr, j, leaves)?;
                            pdfold::check(std::slice::from_ref(&r))?;
                            pdfold::check_rt(&r)?;
                            FxLeaf::Run(*kind, *n, r, j)
                        }
                    },
                };
                let li = match leaves
                    .iter()
                    .position(|l| *l == leaf && !matches!(l, FxLeaf::Run(..)))
                {
                    Some(i) => i,
                    None => {
                        leaves.push(leaf);
                        leaves.len() - 1
                    }
                };
                Ex::Var {
                    kind: VarKind::F,
                    n: li as u32 + 1,
                    idx: None,
                    loc: *loc,
                }
            }
            // A `$fN` / `$iN` (N > 1) reads inlet N's current sample, typed ET_FLT / ET_INT as Pd's `ET_FI` /
            // `ET_II` arms read the float last sent to the inlet (`pd_fexpr_box`'s docs); the replacement keeps the
            // kind, so control expr's emitter reads an `$i` argument as the `long` Pd stores.
            VarKind::F | VarKind::I if *n > 1 && idx.is_none() => {
                let leaf = FxLeaf::At(VarKind::X, *n, 0);
                let li = match leaves.iter().position(|l| *l == leaf) {
                    Some(i) => i,
                    None => {
                        leaves.push(leaf);
                        leaves.len() - 1
                    }
                };
                Ex::Var {
                    kind: *kind,
                    n: li as u32 + 1,
                    idx: None,
                    loc: *loc,
                }
            }
            VarKind::F | VarKind::I => {
                return Err(expr::ExprError::at(*loc, FEXPR_PD_CONTROL_INLET).code(Code::NoMethod))
            }
            VarKind::V => return Err(expr::ExprError::at(*loc, expr::FEXPR_NO_V)),
            // An fexpr~ box parses with `parse_box`, which refuses a bare name: no `VarKind::N` reaches here.
            VarKind::S | VarKind::N => {
                return Err(expr::ExprError::at(*loc, pdfold::PD_EXPR_SYMBOL_REFUSAL))
            }
        },
        Ex::Num { .. } => e.clone(),
        Ex::Un { op, e: x, loc } => Ex::Un {
            op: *op,
            e: Box::new(fexpr_rewrite(x, nexpr, j, leaves)?),
            loc: *loc,
        },
        Ex::Bin { op, l, r, loc } => Ex::Bin {
            op: *op,
            l: Box::new(fexpr_rewrite(l, nexpr, j, leaves)?),
            r: Box::new(fexpr_rewrite(r, nexpr, j, leaves)?),
            loc: *loc,
        },
        Ex::Call { f, args, loc } => Ex::Call {
            f,
            args: args
                .iter()
                .map(|a| fexpr_rewrite(a, nexpr, j, leaves))
                .collect::<Result<_, _>>()?,
            loc: *loc,
        },
    })
}

/// The inlets (1-based, ascending) an `fexpr~` box reads as `$fN` / `$iN`; empty when the box does not parse.
pub fn pd_fexpr_control_inlets(n: &pdparse::Node) -> Vec<u32> {
    let Ok(b) = expr::parse_box(&pd_atoms(n), Profile::PdFexpr) else {
        return Vec::new();
    };
    let mut vs = Vec::new();
    b.exprs.iter().for_each(|e| e.vars(&mut vs));
    let mut out: Vec<u32> = vs
        .iter()
        .filter(|v| matches!(v.0, VarKind::F | VarKind::I))
        .map(|v| v.1)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Parse an `fexpr~` box with vanilla Pd's grammar and check what this lowering builds. `Err` = the
/// message (an `[expr-at A:O]` marker where the parser has a position).
///
/// A `$fN` / `$iN` (N > 1) is inlet N's float: Pd's fexpr~ makes it a float-only proxy inlet (`src/x_vexp_if.c`
/// 372-378) whose `exprproxy_float` stores the float as `ex_flt` or, for `$i`, as the `long` `ex_int` (134-146, a
/// C conversion toward zero), zero until one arrives (330), and `ex_eval` reads it at every sample as an `ET_FLT` /
/// `ET_INT` scalar (`src/x_vexp.c` 1160-1188). The value a float sets is read from the next DSP tick on, the same at
/// every sample of the block: inlet N's current sample when a `sig~` holding the float feeds it, which is how the
/// lowering builds it (`lower/sigexpr/inlets.rs` inserts the `sig~`; an unfed inlet reads the zero vector). So each
/// becomes the history leaf `$xN` (0 samples back) read with its own kind: an `$i` argument is the emitter's `long`
/// of the float. The `$f` / `$i` cases the lowering refuses are [`FEXPR_PD_CONTROL_INLET`]'s.
pub fn pd_fexpr_box(n: &pdparse::Node) -> Result<FexprBox, Diag> {
    use crate::expr::pdfold;
    // The error's code is kept: the rewording names the box, never another code's words.
    let at = |e: &expr::ExprError| {
        let mut d = crate::diag!(
            "`fexpr~` (node {}): {}",
            n.index,
            e.render()
                .replace(
                    "on the run-time control queue for vanilla Pd's expr",
                    "for vanilla Pd's fexpr~"
                )
                .replace("vanilla Pd's control expr", "vanilla Pd's fexpr~")
        )
        .at_node(n.index, "fexpr~");
        d.expr_at = e.loc;
        match e.code {
            Some(c) => d.code(c),
            None => d,
        }
    };
    let b = expr::parse_box(&pd_atoms(n), Profile::PdFexpr)
        .map_err(|e| at(&pdfold::pd_parse_err(e)))?;
    let ne = b.exprs.len();
    if ne >= 128 {
        return Err(crate::diag!(
            "`fexpr~` (node {}) has {} expressions: pdlang lowers at most 127",
            n.index,
            ne
        )
        .at_node(n.index, "fexpr~"));
    }
    // A `$f` / `$i` inlet the box also reads as `$x` (Pd: "inlets can only have one type") or whose number it also
    // reads as `$y` stays refused.
    let mut vs = Vec::new();
    b.exprs.iter().for_each(|e| e.vars(&mut vs));
    for &(kind, num, loc) in &vs {
        if matches!(kind, VarKind::F | VarKind::I)
            && vs
                .iter()
                .any(|&(k, m, _)| m == num && matches!(k, VarKind::X | VarKind::Y))
        {
            return Err(at(
                &expr::ExprError::at(loc, FEXPR_PD_CONTROL_INLET).code(Code::NoMethod)
            ));
        }
    }
    let mut leaves = Vec::new();
    let mut exprs = Vec::with_capacity(ne);
    for (j, e) in b.exprs.iter().enumerate() {
        let r = fexpr_rewrite(e, ne, j, &mut leaves).map_err(|e| at(&e))?;
        pdfold::check(std::slice::from_ref(&r)).map_err(|e| at(&e))?;
        pdfold::check_rt(&r).map_err(|e| at(&e))?;
        exprs.push(r);
    }
    let mut xr: Vec<u32> = Vec::new();
    let mut yr: Vec<u32> = Vec::new();
    let (mut inlets, mut depth) = (1usize, 0usize);
    for l in &leaves {
        // The furthest this leaf reads back (a fractional index also reads one sample further).
        let (k, n, m) = match *l {
            FxLeaf::At(k, n, m) => (k, n, m as usize),
            FxLeaf::Frac(k, n, m, _) => (k, n, m as usize + 1),
            FxLeaf::Run(k, n, _, _) => (k, n, FEXPR_RUN_DEPTH),
        };
        if k == VarKind::X {
            inlets = inlets.max(n as usize);
        }
        depth = depth.max(m);
        let r = if k == VarKind::X { &mut xr } else { &mut yr };
        if m >= 1 && !r.contains(&n) {
            r.push(n);
        }
    }
    xr.sort_unstable();
    yr.sort_unstable();
    let x1_zero = b.inlet1_y && xr.contains(&1);
    Ok(FexprBox {
        exprs,
        leaves,
        inlets,
        depth,
        xr,
        yr,
        x1_zero,
    })
}

/// A method message into a pd-mode `fexpr~`'s left inlet that the lowering builds ([`pd_fexpr_meth`]): Pd's
/// `expr_stop`, `expr_start`, `fexpr_tilde_clear` and `fexpr_tilde_set` (`src/x_vexp_if.c` 657-853 at f009fd8d).
/// Inlet and expression numbers are 1-based.
#[derive(Clone, Debug, PartialEq)]
pub enum FexprMeth {
    Stop,
    Start,
    /// `clear`: every previous-block buffer zeroed.
    Clear,
    /// `clear x#`: inlet #'s previous block zeroed.
    ClearX(u32),
    /// `clear y#`: expression #'s previous results zeroed.
    ClearY(u32),
    /// `set v1 v2 ...`: `$y(i+1)[-1]` = v(i+1) for each value, at most one per expression.
    SetFirst(Vec<f32>),
    /// `set x# v1 v2 ...`: `$x#[-(i+1)]` = v(i+1), at most 64 values.
    SetX(u32, Vec<f32>),
    /// `set y# v1 v2 ...`: `$y#[-(i+1)]` = v(i+1), at most 64 values.
    SetY(u32, Vec<f32>),
    /// `set` alone: Pd returns at once.
    Nop,
}

/// The start of the refusal of an `fexpr~` method message that vanilla Pd only posts about and ignores
/// ([`pd_fexpr_meth`]'s `Err`): the message, Pd's post, then " is not built in libpd / pdlang mode".
pub const FEXPR_PD_METHOD_REFUSAL: &str =
    "an `fexpr~` method message that vanilla Pd ignores with a post";

/// The method of message box `msg` into the left inlet of pd-mode `fexpr~` node `fx`: `None` when `msg` is no box of
/// one message of constant atoms whose selector is `stop`, `start`, `clear` or `set` (a `$`, `,` or `;` in it: no
/// constant message); `Some(Err)` for one Pd only posts about ([`FEXPR_PD_METHOD_REFUSAL`]): `clear` with more than
/// one argument or with a float or a name other than `x` / `y` [digits], a vector number of 0, `x#` on an inlet that
/// takes no signal (no `$x#` in the box, or inlet 1 typed by a bare `$y`), `y#` past the expressions, `set` with
/// no value after `x#` / `y#`, more values than the 64-sample vector or, for `set v...`, than the expressions.
/// `stop` / `start` / `clear` are lowered only as one bare word; a value that is no float atom is 0, as Pd's
/// `atom_getfloatarg` reads it.
pub fn pd_fexpr_meth(msg: &pdparse::Node, fx: &pdparse::Node) -> Option<Result<FexprMeth, String>> {
    if msg.kind != pdparse::NodeKind::Placeholder || msg.name != "msg" {
        return None;
    }
    let t = &msg.body;
    if t.iter().any(|s| s.contains(['$', ',', ';'])) {
        return None;
    }
    let sel = t.first()?.as_str();
    let rest = &t[1..];
    match (sel, rest) {
        ("stop", []) => return Some(Ok(FexprMeth::Stop)),
        ("start", []) => return Some(Ok(FexprMeth::Start)),
        ("clear", []) => return Some(Ok(FexprMeth::Clear)),
        ("set", []) => return Some(Ok(FexprMeth::Nop)),
        ("clear" | "set", _) => {}
        _ => return None,
    }
    let b = expr::parse_box(&pd_atoms(fx), Profile::PdFexpr).ok()?;
    let nexpr = b.exprs.len();
    let mut vs = Vec::new();
    b.exprs.iter().for_each(|e| e.vars(&mut vs));
    let refuse = |post: &str| {
        Some(Err(format!(
            "{} (`{}`: Pd posts \"{}\") is not built in libpd / pdlang mode",
            FEXPR_PD_METHOD_REFUSAL,
            t.join(" "),
            post
        )))
    };
    let val = |s: &String| expr::pdfold::pd_float_atom(s).map_or(0.0, |v| v as f32);
    let what = if sel == "clear" {
        "fexpr~.clear"
    } else {
        "fexpr~.set"
    };
    if sel == "clear" && rest.len() > 1 {
        return refuse("fexpr~ usage: 'clear' or 'clear {xy}[#]'");
    }
    let name = &rest[0];
    if expr::pdfold::pd_float_atom(name).is_some() {
        if sel == "clear" {
            return refuse("fexpr~ usage: 'clear' or 'clear {xy}[#]'");
        }
        if rest.len() > nexpr {
            return refuse(&format!("fexpr~.set: only {} outlets available", nexpr));
        }
        return Some(Ok(FexprMeth::SetFirst(rest.iter().map(val).collect())));
    }
    let x = match name.chars().next() {
        Some('x') => true,
        Some('y') => false,
        _ if sel == "clear" => return refuse("fexpr~ usage: 'clear' or 'clear {xy}[#]'"),
        _ => return refuse("fexpr~: set val ..."),
    };
    let digits = &name[1..];
    let num = if digits.is_empty() {
        1
    } else if digits.bytes().all(|c| c.is_ascii_digit()) {
        match digits.parse::<u32>() {
            Ok(0) => {
                return refuse(&format!(
                    "{}: bad {} {} vector number",
                    what,
                    sel,
                    if x { "x" } else { "y" }
                ))
            }
            Ok(k) => k,
            Err(_) => return refuse(&format!("{}: no more than 100 inlets", what)),
        }
    } else {
        // Pd reads the number with `atoi` (a trailing word ignored, a sign taken): not built.
        return refuse(&format!("{}: bad vector number `{}`", what, name));
    };
    if x {
        if num >= 100 {
            return refuse(&format!("{}: no more than 100 inlets", what));
        }
        let signal =
            vs.iter().any(|v| v.0 == VarKind::X && v.1 == num) && !(num == 1 && b.inlet1_y);
        if !signal {
            let w = if sel == "clear" {
                "fexpr~-clear"
            } else {
                "fexpr~-set"
            };
            return refuse(&format!("{}: no signal at inlet {}", w, num));
        }
    } else if num as usize > nexpr {
        return refuse(&format!("{}: only {} outlets", what, nexpr));
    }
    if sel == "clear" {
        return Some(Ok(if x {
            FexprMeth::ClearX(num)
        } else {
            FexprMeth::ClearY(num)
        }));
    }
    let vals: Vec<f32> = rest[1..].iter().map(val).collect();
    if vals.is_empty() {
        return refuse("fexpr~-set: no argument to set");
    }
    if vals.len() > FEXPR_VSIZE as usize {
        return refuse(&format!(
            "fexpr~.set: {} set values larger than vector size(64)",
            vals.len()
        ));
    }
    Some(Ok(if x {
        FexprMeth::SetX(num, vals)
    } else {
        FexprMeth::SetY(num, vals)
    }))
}
