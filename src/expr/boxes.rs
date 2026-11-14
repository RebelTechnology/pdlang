//! Cycle 177 (M8 O23 step 1): the box checks of `expr~` and `fexpr~` (parse the box, gate what the
//! lowering builds), moved byte-for-byte from `lower/sigexpr.rs` so the control layer can call them
//! without naming `lower`. They use only `crate::expr` and `pdparse`; the emitters stay in `lower`.

use crate::expr::{self, Ex, ExprBox, Profile, UnOp as XUn, VarKind};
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
/// (an `[expr-at A:O]` marker where the parser has a position).
pub(crate) fn sig_expr_box(n: &pdparse::Node) -> Result<ExprBox, String> {
    let at = |e: &expr::ExprError| format!("`expr~` (node {}): {}", n.index, e.render());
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
        return Err(format!(
            "`expr~` (node {}) has {} expressions: pdlang lowers at most 127",
            n.index,
            b.exprs.len()
        ));
    }
    Ok(b)
}

/// Cycle 141: the refusal of a `$f` / `$i` (control) inlet of an `expr~` in libpd / pdlang mode.
pub(crate) const EXPR_SIG_PD_CONTROL_INLET: &str = "a `$f` / `$i` (control) inlet of an `expr~` is not built in libpd / \
     pdlang mode yet (vanilla Pd reads the float last sent to it at each block); feed the value through `sig~` and \
     read it as `$v`";

/// The box's atoms as vanilla Pd's expr~ reads them (`binbuf_gettext`: a number atom is `%g` of its t_float), as
/// control `expr` does in the pd modes (cycle 139, `control::ctlexpr::expr_atoms_pd`).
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
pub(crate) fn has_vec(e: &Ex) -> bool {
    match e {
        Ex::Var { kind, .. } => *kind == VarKind::V,
        Ex::Num { .. } => false,
        Ex::Un { e, .. } => has_vec(e),
        Ex::Bin { l, r, .. } => has_vec(l) || has_vec(r),
        Ex::Call { args, .. } => args.iter().any(has_vec),
    }
}

/// A scalar (no `$v`) subtree's value, as Pd's control evaluation computes it (`pdfold::eval`).
pub(crate) fn pd_scalar(e: &Ex) -> Result<expr::pdfold::PVal, expr::ExprError> {
    expr::pdfold::eval(e, &[], &mut expr::pdfold::PdCtx::default())
}

/// `e` with every `if` whose condition is a scalar replaced by the branch Pd evaluates (`ex_if`: one branch, its
/// type kept); `Err` when a scalar subtree does not fold (an x86 `idiv` trap in Pd).
pub(crate) fn pd_simplify(e: &Ex) -> Result<Ex, expr::ExprError> {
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
            if *f == "if" && !has_vec(&args[0]) {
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

/// Every scalar subtree of a simplified expression folds (a trap is refused).
fn pd_check_folds(e: &Ex) -> Result<(), expr::ExprError> {
    if !has_vec(e) {
        return pd_scalar(e).map(|_| ());
    }
    match e {
        Ex::Num { .. } | Ex::Var { .. } => Ok(()),
        Ex::Un { e, .. } => pd_check_folds(e),
        Ex::Bin { l, r, .. } => {
            pd_check_folds(l)?;
            pd_check_folds(r)
        }
        Ex::Call { args, .. } => args.iter().try_for_each(pd_check_folds),
    }
}

/// Parse an `expr~` box with vanilla Pd's grammar and check what this lowering builds (`$v` inlets and constants).
/// `Err` = the message (an `[expr-at A:O]` marker where the parser has a position).
pub(crate) fn pd_sig_expr_box(n: &pdparse::Node) -> Result<ExprBox, String> {
    use crate::expr::pdfold;
    let at = |e: &expr::ExprError| {
        format!(
            "`expr~` (node {}): {}",
            n.index,
            e.render()
                .replace("vanilla Pd's control expr", "vanilla Pd's expr~")
        )
    };
    let b = expr::parse_box(&pd_atoms(n), Profile::PdSignal)
        .map_err(|e| at(&pdfold::pd_parse_err(e)))?;
    fn gate(e: &Ex) -> Result<(), expr::ExprError> {
        match e {
            Ex::Var { kind, loc, .. } => match kind {
                VarKind::V => Ok(()),
                VarKind::F | VarKind::I => {
                    Err(expr::ExprError::at(*loc, EXPR_SIG_PD_CONTROL_INLET))
                }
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
        pd_check_folds(&pd_simplify(e).map_err(|e| at(&e))?).map_err(|e| at(&e))?;
    }
    if b.exprs.len() >= 128 {
        return Err(format!(
            "`expr~` (node {}) has {} expressions: pdlang lowers at most 127",
            n.index,
            b.exprs.len()
        ));
    }
    Ok(b)
}


/// Cycle 142: the refusal of a `$f` / `$i` (control) inlet of an `fexpr~` in libpd / pdlang mode.
pub(crate) const FEXPR_PD_CONTROL_INLET: &str = "a `$f` / `$i` (control) inlet of an `fexpr~` is not built in libpd / \
     pdlang mode yet (vanilla Pd reads the float last sent to it at each sample); feed the value through `sig~` and \
     read it as `$x`";

/// Cycle 142: the refusal of a message connection into an `fexpr~` inlet in libpd / pdlang mode.
pub(crate) const FEXPR_PD_MESSAGE_REFUSAL: &str = "a message into an `fexpr~` inlet (its `set` / `clear` / `start` / \
     `stop` methods, or a float into an inlet) is not built in libpd / pdlang mode; feed values through `sig~`";

/// Cycle 142: the refusal of a history index that does not fold to a constant.
pub(crate) const FEXPR_PD_INDEX_NOT_CONST: &str =
    "an `fexpr~` history index that is not a constant (vanilla Pd evaluates \
     it at every sample) is not built in libpd / pdlang mode; use a constant integer index";

/// Cycle 142: the refusal of a fractional history index.
pub(crate) const FEXPR_PD_INDEX_FRACTION: &str =
    "a fractional `fexpr~` history index (vanilla Pd interpolates linearly \
     between two samples) is not built in libpd / pdlang mode; use an integer index";

/// Cycle 142: the refusal of a history index outside the range this lowering builds.
pub(crate) const FEXPR_PD_INDEX_RANGE: &str = "an `fexpr~` history index outside -64..0 for `$x` or -64..-1 for `$y` \
     (vanilla Pd posts to its console and reads index 0 for a later `$x`, -1 for a later `$y`, the oldest sample \
     for an earlier one) is not built in libpd / pdlang mode";

/// Cycle 142: the refusal of `$yN` with N above the box's expression count.
pub(crate) const FEXPR_PD_Y_RANGE: &str =
    "`$yN` above the `fexpr~`'s expression count (vanilla Pd reads 0 and posts \
     \"not that many expr's\") is not built in libpd / pdlang mode";

/// Cycle 142: the vector size whose history Pd's fexpr~ keeps (`exp_vsize`, Pd's 64-sample block).
pub(crate) const FEXPR_VSIZE: i64 = 64;

/// Cycle 142: a pd-mode `fexpr~` box as this lowering builds it.
#[derive(Clone, Debug)]
pub(crate) struct FexprBox {
    /// The expressions in box order, every history leaf replaced by `$f(L+1)`, `L` its index in `leaves`.
    pub(crate) exprs: Vec<Ex>,
    /// The distinct history leaves: (`X` | `Y`, N >= 1, m = samples back: `$x` 0..=64, `$y` 1..=64).
    pub(crate) leaves: Vec<(VarKind, u32, u32)>,
    /// The box's inlets: its largest `$xN`, at least one.
    pub(crate) inlets: usize,
    /// Words per ring: the largest m the box reads (0: no ring).
    pub(crate) depth: usize,
    /// The inlets (1-based) read with m >= 1, in ring order.
    pub(crate) xr: Vec<u32>,
    /// The expressions (1-based) read as `$y`, in ring order after `xr`.
    pub(crate) yr: Vec<u32>,
    /// Cycle 144: inlet 1 ends typed by a bare `$y` (Pd's ET_YO, [`expr::ExprBox::inlet1_y`]) and the box reads
    /// `$x1` back: Pd never saves inlet 1's block, so a `$x1[-m]` before the block start reads 0. The slot then
    /// has one more word after the rings, the sample's position in Pd's 64-sample block (i32, 0..63).
    pub(crate) x1_zero: bool,
}

impl FexprBox {
    /// The words of the box's state slot: 0 = the ring position (i32, 0..depth-1), then each ring's `depth` f32s,
    /// then (cycle 144, [`FexprBox::x1_zero`]) the block position.
    pub(crate) fn words(&self) -> usize {
        1 + self.depth * (self.xr.len() + self.yr.len()) + self.x1_zero as usize
    }

    pub(crate) fn ring(&self, kind: VarKind, n: u32) -> usize {
        if kind == VarKind::X {
            self.xr.iter().position(|&k| k == n).expect("x ring")
        } else {
            self.xr.len() + self.yr.iter().position(|&k| k == n).expect("y ring")
        }
    }
}

/// A history index's constant value (Pd's fold of the index expression), or the refusal.
fn fexpr_index(i: &Ex) -> Result<i64, expr::ExprError> {
    use expr::pdfold::PVal;
    let mut vs = Vec::new();
    i.vars(&mut vs);
    let nc = || expr::ExprError::at(i.loc(), FEXPR_PD_INDEX_NOT_CONST);
    if !vs.is_empty() {
        return Err(nc());
    }
    match pd_scalar(i).map_err(|_| nc())? {
        PVal::I(k) => Ok(k),
        PVal::F(f) if !f.is_finite() => Err(expr::ExprError::at(i.loc(), FEXPR_PD_INDEX_RANGE)),
        // eval_sigidx: `i = (int) f; rem_i = f - i`: an integral float is the integer index.
        PVal::F(f) if f.fract() != 0.0 => {
            Err(expr::ExprError::at(i.loc(), FEXPR_PD_INDEX_FRACTION))
        }
        PVal::F(f) => Ok(f as i64),
    }
}

/// `e` with every history leaf replaced by its `$f` argument (pushed into `leaves`), and the pd-mode gate.
fn fexpr_rewrite(
    e: &Ex,
    nexpr: usize,
    leaves: &mut Vec<(VarKind, u32, u32)>,
) -> Result<Ex, expr::ExprError> {
    use expr::pdfold;
    Ok(match e {
        Ex::Var { kind, n, idx, loc } => match kind {
            VarKind::X | VarKind::Y => {
                let x = *kind == VarKind::X;
                if !x && *n as usize > nexpr {
                    return Err(expr::ExprError::at(*loc, FEXPR_PD_Y_RANGE));
                }
                let k = match idx {
                    None => -(!x as i64),
                    Some(i) => fexpr_index(i)?,
                };
                let hi = if x { 0 } else { -1 };
                if k > hi || k < -FEXPR_VSIZE {
                    let l = idx.as_ref().map(|i| i.loc()).unwrap_or(*loc);
                    return Err(expr::ExprError::at(l, FEXPR_PD_INDEX_RANGE));
                }
                let leaf = (*kind, *n, (-k) as u32);
                let li = match leaves.iter().position(|l| *l == leaf) {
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
            VarKind::F | VarKind::I => {
                return Err(expr::ExprError::at(*loc, FEXPR_PD_CONTROL_INLET))
            }
            VarKind::V => return Err(expr::ExprError::at(*loc, expr::FEXPR_NO_V)),
            VarKind::S => return Err(expr::ExprError::at(*loc, pdfold::PD_EXPR_SYMBOL_REFUSAL)),
        },
        Ex::Num { .. } => e.clone(),
        Ex::Un { op, e: x, loc } => Ex::Un {
            op: *op,
            e: Box::new(fexpr_rewrite(x, nexpr, leaves)?),
            loc: *loc,
        },
        Ex::Bin { op, l, r, loc } => Ex::Bin {
            op: *op,
            l: Box::new(fexpr_rewrite(l, nexpr, leaves)?),
            r: Box::new(fexpr_rewrite(r, nexpr, leaves)?),
            loc: *loc,
        },
        Ex::Call { f, args, loc } => Ex::Call {
            f,
            args: args
                .iter()
                .map(|a| fexpr_rewrite(a, nexpr, leaves))
                .collect::<Result<_, _>>()?,
            loc: *loc,
        },
    })
}

/// Cycle 142: parse an `fexpr~` box with vanilla Pd's grammar and check what this lowering builds. `Err` = the
/// message (an `[expr-at A:O]` marker where the parser has a position).
pub(crate) fn pd_fexpr_box(n: &pdparse::Node) -> Result<FexprBox, String> {
    use crate::expr::pdfold;
    let at = |e: &expr::ExprError| {
        format!(
            "`fexpr~` (node {}): {}",
            n.index,
            e.render()
                .replace(
                    "on the run-time control queue for vanilla Pd's expr",
                    "for vanilla Pd's fexpr~"
                )
                .replace("vanilla Pd's control expr", "vanilla Pd's fexpr~")
        )
    };
    let b = expr::parse_box(&pd_atoms(n), Profile::PdFexpr)
        .map_err(|e| at(&pdfold::pd_parse_err(e)))?;
    let ne = b.exprs.len();
    if ne >= 128 {
        return Err(format!(
            "`fexpr~` (node {}) has {} expressions: pdlang lowers at most 127",
            n.index, ne
        ));
    }
    let mut leaves = Vec::new();
    let mut exprs = Vec::with_capacity(ne);
    for e in &b.exprs {
        let r = fexpr_rewrite(e, ne, &mut leaves).map_err(|e| at(&e))?;
        pdfold::check(std::slice::from_ref(&r)).map_err(|e| at(&e))?;
        pdfold::check_rt(&r).map_err(|e| at(&e))?;
        exprs.push(r);
    }
    let mut xr: Vec<u32> = Vec::new();
    let mut yr: Vec<u32> = Vec::new();
    let (mut inlets, mut depth) = (1usize, 0usize);
    for &(k, n, m) in &leaves {
        if k == VarKind::X {
            inlets = inlets.max(n as usize);
        }
        depth = depth.max(m as usize);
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
