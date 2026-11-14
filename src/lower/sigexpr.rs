//! Cycle 137 (w2-sigexpr, D4 step 2): `expr~` in hvcc mode, lowered with hvcc's semantics through pdlang's own
//! expr parser (`crate::expr`, [`Profile::HvccSignal`]) and IR emitter (D26: never hvcc's expr compiler).
//!
//! hvcc (the oracle in hvcc mode):
//! * pd2hv `PdParser` splits the box at `\;` into one `__expr~` object per expression, NOT reversed (only control
//!   `expr` reverses), so outlet j carries expression j; every split object has the box's inlet count (the largest
//!   `$fN` / `$iN` / `$sN` / `$vN`, at least 1), and a connection into the box goes to every split object.
//! * `SignalExpr.py` / `ExprCWriter.to_c_simd`: every variable `$vN` / `$fN` is input buffer `bIns[N-1]` (a signal
//!   buffer: `HIrExpr.inlet_requires_signal` is true for every inlet); `$iN` fails hvcc's build (`_bind_var_node`'s
//!   `\$(v|f)(\d+)` assertion) and `drem` has no `ExprOpMap` entry (a KeyError): both refused here.
//! * Each operator / function is one `__hv_<op>_f` call of `HvMath.h`, compiled `HV_SIMD_NONE` by the harness: per
//!   sample, in binary32, the libm float function where HvUtils.h names one (`hv_sin_f` = `sinf`, ...). A literal is
//!   `__hv_var_k_f` / `__hv_var_k_i` = the C literal converted to float; unary minus is `0.0f - x`.
//!
//! The libm functions are `nobuiltin` calls to the target's libm (D-OP1, `libm_call_f32`), the exact ones LLVM
//! intrinsics (`fabs`, `sqrt`, `floor`, `ceil`, `rint`, `round`, `trunc`, `copysign`, `minnum` / `maxnum` = `fminf` /
//! `fmaxf`); no fast-math flag (C4). C's float -> int conversion `(int) x` of an operand outside the int range (UB in
//! C) is given the x86 `cvttss2si` value INT_MIN (what hvcc's native build computes), never LLVM poison.
//!
//! libpd / pdlang mode (cycle 141, w1-pdsigexpr, D4 step 4b): vanilla Pd's x_vexp semantics ([`eval_pd_sig_expr`],
//! the section at the end of this file); `$f` / `$i` control inlets and message connections are refused by name.

use super::pdparse;
use super::{
    build_fp_binop_intrinsic, libm_call_f32, resolve_signal, unary_f32, zero_inlet_key, Builder,
    ExprSem, FilterKind, FloatValue, IntPredicate, IntValue, Linkage, Module, Patch, PointerValue,
    SendRecvPlan, Signal,
};
use crate::expr::cfold::{self, CTy};
use crate::expr::{self, BinOp, Ex, ExprBox, Lit, Profile, UnOp as XUn, VarKind};
use inkwell::FloatPredicate as P;

#[cfg(test)]
#[path = "sigexpr_cycle137_tests.rs"]
mod sigexpr_cycle137_tests;

#[cfg(test)]
#[path = "sigexpr_pd_cycle141_tests.rs"]
mod sigexpr_pd_cycle141_tests;

#[cfg(test)]
#[path = "fexpr_pd_cycle142_tests.rs"]
mod fexpr_pd_cycle142_tests;

#[cfg(test)]
#[path = "fexpr_pd_cycle144_tests.rs"]
mod fexpr_pd_cycle144_tests;

#[cfg(test)]
mod sigexpr_cycle157_tests;
/// The refusal of a message connection into an `expr~` inlet (hvcc mode).
pub(crate) const EXPR_SIG_MESSAGE_REFUSAL: &str = "hvcc's expr~ has no message inlet (every `$v` / `$f` inlet is a signal \
     buffer; hvcc's C generator fails: SignalExpr has no get_C_onMessage); feed the value through `sig~`";

/// The memo key of `expr~` node `node`'s outlet `outlet` >= 1 (outlet 0 keeps the node's own index). A region
/// (`usize::MAX / 16384` downward) below every other synthetic key range, distinct per (node, outlet < 128).
pub(super) fn sigexpr_out_key(node: usize, outlet: usize) -> usize {
    usize::MAX / 16384 - 128 * node - outlet
}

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

/// Whether node `src`'s outlets carry messages (a message box or atom, a control object, or a `~` object whose
/// outlet is a control outlet), not a signal.
fn is_message_source(patch: &Patch, src: usize) -> bool {
    match patch.node(src) {
        Some(s) => {
            s.kind != pdparse::NodeKind::Object
                || !(s.name.ends_with('~') || pdparse::is_sig_let(&s.name))
                || matches!(s.name.as_str(), "snapshot~" | "threshold~" | "env~")
        }
        None => false,
    }
}

/// The checks of every `expr~` box, before any lowering (so they name their cause whatever path takes the patch):
/// the box parses and the mode's lowering accepts it (hvcc's expr~ build in hvcc mode, [`pd_sig_expr_box`] in the
/// pd modes), every connection uses one of its inlets / outlets, and no message reaches an inlet.
pub(crate) fn check_sig_expr_boxes(patch: &Patch) -> Result<(), String> {
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name == "expr~")
    {
        let pd = patch.compat.follows_pd();
        let b = if pd {
            pd_sig_expr_box(n)?
        } else {
            sig_expr_box(n)?
        };
        for e in &patch.edges {
            if e.dst_node == n.index && e.dst_inlet >= b.inlets {
                return Err(format!(
                    "`expr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s) (its largest \
                     variable index)",
                    n.index, e.dst_inlet, e.src_node, b.inlets
                ));
            }
            if e.src_node == n.index && e.src_outlet >= b.exprs.len() {
                return Err(format!(
                    "`expr~` (node {}) outlet {} is connected (to node {}): the box has {} expression(s), one outlet \
                     each",
                    n.index,
                    e.src_outlet,
                    e.dst_node,
                    b.exprs.len()
                ));
            }
            if e.dst_node == n.index && is_message_source(patch, e.src_node) {
                return Err(format!(
                    "`expr~` (node {}): a message connection into inlet {} (from node {}): {}",
                    n.index,
                    e.dst_inlet,
                    e.src_node,
                    if pd {
                        EXPR_SIG_PD_MESSAGE_REFUSAL
                    } else {
                        EXPR_SIG_MESSAGE_REFUSAL
                    }
                ));
            }
        }
    }
    // Cycle 142 (w1-pdfexpr): the pd modes' fexpr~ boxes (hvcc mode keeps today's refusal of the class).
    if patch.compat.follows_pd() {
        check_pd_fexpr_boxes(patch)?;
    }
    Ok(())
}

/// Resolve the value on `expr~` node `src`'s outlet `outlet`: expression `outlet` of the box, over the box's inlets
/// (each a signal fan-in, the zero buffer when nothing is connected).
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_sig_expr(
    patch: &Patch,
    src: &pdparse::Node,
    outlet: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, String> {
    let pd = patch.compat.follows_pd();
    let b = if pd {
        pd_sig_expr_box(src)?
    } else {
        sig_expr_box(src)?
    };
    if outlet >= b.exprs.len() {
        return Err(format!(
            "`expr~` (node {}) outlet {} is connected: the box has {} expression(s), one outlet each",
            src.index,
            outlet,
            b.exprs.len()
        ));
    }
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && e.dst_inlet >= b.inlets)
    {
        return Err(format!(
            "`expr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s)",
            src.index, e.dst_inlet, e.src_node, b.inlets
        ));
    }
    let mut ins = Vec::with_capacity(b.inlets);
    for i in 0..b.inlets {
        let connected = patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == i);
        ins.push(if connected {
            resolve_signal(
                patch,
                src.index,
                i,
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        } else {
            // hvcc wires the zero buffer into an unconnected signal inlet (Pd: a zero vector, or the main inlet's
            // scalar 0 when no float was sent).
            Signal::Sig(zero_inlet_key(src.index), 0.0)
        });
    }
    let key = if outlet == 0 {
        src.index
    } else {
        sigexpr_out_key(src.index, outlet)
    };
    if pd {
        let e = pd_simplify(&b.exprs[outlet])
            .map_err(|e| format!("`expr~` (node {}): {}", src.index, e.render()))?;
        return Ok(Signal::Expr(key, Box::new(e), ins, ExprSem::Pd));
    }
    Ok(Signal::Expr(
        key,
        Box::new(b.exprs[outlet].clone()),
        ins,
        ExprSem::Hvcc,
    ))
}

/// C's `(int) x` as hvcc's native x86 build computes it: truncation toward zero, INT_MIN outside the int range and
/// for NaN (`cvttss2si`); defined for every input (never LLVM poison).
fn c_int<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    // -2^31 <= x < 2^31 (ordered: false for NaN).
    let lo = builder
        .build_float_compare(P::OGE, x, f32t.const_float(-2147483648.0), "xi_lo")
        .unwrap();
    let hi = builder
        .build_float_compare(P::OLT, x, f32t.const_float(2147483648.0), "xi_hi")
        .unwrap();
    let ok = builder.build_and(lo, hi, "xi_ok").unwrap();
    let safe = builder
        .build_select(ok, x, f32t.const_float(0.0), "xi_safe")
        .unwrap()
        .into_float_value();
    let v = builder.build_float_to_signed_int(safe, i32t, "xi").unwrap();
    builder
        .build_select(ok, v, i32t.const_int(0x8000_0000, false), "xi_c")
        .unwrap()
        .into_int_value()
}

fn sel01<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    c: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    builder
        .build_select(c, f32t.const_float(1.0), f32t.const_float(0.0), "x01")
        .unwrap()
        .into_float_value()
}

fn cmp<'ctx>(
    builder: &Builder<'ctx>,
    p: P,
    a: FloatValue<'ctx>,
    b: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    builder.build_float_compare(p, a, b, "xcmp").unwrap()
}

/// `x != 0.0f` as C tests a float for truth (NaN is true).
fn truth<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    x: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    cmp(builder, P::UNE, x, f32t.const_float(0.0))
}

/// hvcc's `__hv_fact_f` (HvMath.h, HV_SIMD_NONE) for n = 2..34: `f = 1.0f; for (i = n; i > 1; --i) f *= i;`, each
/// product rounded to binary32 in that order. Index n of the table (0 and 1 unused).
fn fact_table() -> [f32; 35] {
    let mut t = [1.0f32; 35];
    for (n, slot) in t.iter_mut().enumerate().skip(2) {
        let mut f = 1.0f32;
        let mut i = n as i32;
        while i > 1 {
            f *= i as f32;
            i -= 1;
        }
        *slot = f;
    }
    t
}

fn fact<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    fact_tab(
        module,
        builder,
        f32t,
        i32t,
        x,
        "pdlang_expr_fact_table",
        fact_table(),
    )
}

/// Cycle 139: the factorial `x` (`(int) x`; <= 1 -> 1, > 34 -> inf) read from the private table `name`.
fn fact_tab<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    name: &str,
    table: [f32; 35],
) -> FloatValue<'ctx> {
    let arr_t = f32t.array_type(35);
    let g = module.get_global(name).unwrap_or_else(|| {
        let g = module.add_global(arr_t, None, name);
        let vals: Vec<FloatValue> = table.iter().map(|v| f32t.const_float(*v as f64)).collect();
        g.set_initializer(&f32t.const_array(&vals));
        g.set_constant(true);
        g.set_linkage(Linkage::Private);
        g
    });
    let n = c_int(builder, f32t, i32t, x);
    let le1 = builder
        .build_int_compare(IntPredicate::SLE, n, i32t.const_int(1, false), "fact_le1")
        .unwrap();
    let gt34 = builder
        .build_int_compare(IntPredicate::SGT, n, i32t.const_int(34, false), "fact_gt34")
        .unwrap();
    let out = builder.build_or(le1, gt34, "fact_out").unwrap();
    let idx = builder
        .build_select(out, i32t.const_int(0, false), n, "fact_idx")
        .unwrap()
        .into_int_value();
    let p = unsafe {
        builder
            .build_in_bounds_gep(
                arr_t,
                g.as_pointer_value(),
                &[i32t.const_int(0, false), idx],
                "fact_p",
            )
            .unwrap()
    };
    let v = builder
        .build_load(f32t, p, "fact_v")
        .unwrap()
        .into_float_value();
    let edge = builder
        .build_select(
            gt34,
            f32t.const_float(f64::INFINITY),
            f32t.const_float(1.0),
            "fact_edge",
        )
        .unwrap()
        .into_float_value();
    builder
        .build_select(out, edge, v, "fact")
        .unwrap()
        .into_float_value()
}

/// `ldexpf(x, (int) e)` (C's implicit float -> int conversion of the exponent).
fn ldexp<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    e: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let func = module.get_function("ldexpf").unwrap_or_else(|| {
        let ty = f32t.fn_type(&[f32t.into(), i32t.into()], false);
        module.add_function("ldexpf", ty, Some(Linkage::External))
    });
    let ei = c_int(builder, f32t, i32t, e);
    let call = builder
        .build_call(func, &[x.into(), ei.into()], "ldexpf")
        .unwrap();
    let nb = module.get_context().create_enum_attribute(
        inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
        0,
    );
    call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
    call.try_as_basic_value()
        .basic()
        .unwrap()
        .into_float_value()
}

fn int_op<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    v: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    builder.build_signed_int_to_float(v, f32t, "xi_f").unwrap()
}

/// Lower one expression for this sample; `ins[k]` = the value of inlet k (`$v(k+1)` / `$f(k+1)`).
pub(super) fn eval_sig_expr<'ctx>(
    e: &Ex,
    ins: &[FloatValue<'ctx>],
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
) -> FloatValue<'ctx> {
    let ev = |x: &Ex| eval_sig_expr(x, ins, module, builder, f32t, i32t);
    let libm = |name: &str, a: &[FloatValue<'ctx>]| libm_call_f32(module, builder, f32t, name, a);
    let intr1 = |name: &str, a: FloatValue<'ctx>| unary_f32(module, builder, f32t, name, a);
    let intr2 = |name: &str, a: FloatValue<'ctx>, b: FloatValue<'ctx>| {
        build_fp_binop_intrinsic(module, builder, f32t, name, a, b, "xexpr2")
    };
    let ci = |x: FloatValue<'ctx>| c_int(builder, f32t, i32t, x);
    match e {
        // `__hv_var_k_f` / `__hv_var_k_i`: the C literal (an int or a double) converted to float.
        Ex::Num { lit, .. } => match lit {
            Lit::Int(i) => f32t.const_float(*i as f32 as f64),
            Lit::Dbl(d) => f32t.const_float(*d as f32 as f64),
        },
        Ex::Var { n, .. } => ins[*n as usize - 1],
        Ex::Un { op, e, .. } => {
            let x = ev(e);
            match op {
                // `0.0f - x` (ExprCWriter inserts a zero constant): -(+0) is +0 here.
                XUn::Neg => builder
                    .build_float_sub(f32t.const_float(0.0), x, "xneg")
                    .unwrap(),
                // `(float) ~((int) x)`.
                XUn::BNot => {
                    let v = builder.build_not(ci(x), "xbnot").unwrap();
                    int_op(builder, f32t, v)
                }
                // `!x` (C: x == 0).
                XUn::LNot => sel01(
                    builder,
                    f32t,
                    cmp(builder, P::OEQ, x, f32t.const_float(0.0)),
                ),
                // Not in hvcc's expr~ grammar (the parser refuses it in this profile).
                XUn::Plus => x,
            }
        }
        Ex::Bin { op, l, r, .. } => {
            let a = ev(l);
            let b = ev(r);
            use BinOp::*;
            match op {
                Add => builder.build_float_add(a, b, "xadd").unwrap(),
                Sub => builder.build_float_sub(a, b, "xsub").unwrap(),
                Mul => builder.build_float_mul(a, b, "xmul").unwrap(),
                // `(b != 0.0f) ? (a / b) : 0.0f`.
                Div => {
                    let q = builder.build_float_div(a, b, "xdiv").unwrap();
                    builder
                        .build_select(truth(builder, f32t, b), q, f32t.const_float(0.0), "xdivg")
                        .unwrap()
                        .into_float_value()
                }
                // `m = fmodf(a, b); m < 0 ? rintf(m) : m >= 0 ? floorf(m) : <unset>` -- a NaN `m` leaves hvcc's buffer
                // as it was (not modelled: pdlang gives the NaN).
                Mod => {
                    let m = libm("fmodf", &[a, b]);
                    let neg = cmp(builder, P::OLT, m, f32t.const_float(0.0));
                    let ge = cmp(builder, P::OGE, m, f32t.const_float(0.0));
                    let rn = intr1("llvm.rint.f32", m);
                    let fl = intr1("llvm.floor.f32", m);
                    let pos = builder
                        .build_select(ge, fl, m, "xmod_pos")
                        .unwrap()
                        .into_float_value();
                    builder
                        .build_select(neg, rn, pos, "xmod")
                        .unwrap()
                        .into_float_value()
                }
                Lt => sel01(builder, f32t, cmp(builder, P::OLT, a, b)),
                Le => sel01(builder, f32t, cmp(builder, P::OLE, a, b)),
                Gt => sel01(builder, f32t, cmp(builder, P::OGT, a, b)),
                Ge => sel01(builder, f32t, cmp(builder, P::OGE, a, b)),
                Eq => sel01(builder, f32t, cmp(builder, P::OEQ, a, b)),
                Ne => sel01(builder, f32t, cmp(builder, P::UNE, a, b)),
                // `(float) ((int) a OP (int) b)`; a shift count is taken mod 32 (x86's `shl` / `sar`; C UB outside
                // 0..31), `>>` of a negative int is arithmetic (gcc).
                Shl | Shr | BAnd | BOr | BXor => {
                    let (x, y) = (ci(a), ci(b));
                    let v = match op {
                        Shl | Shr => {
                            let c = builder
                                .build_and(y, i32t.const_int(31, false), "xsh_c")
                                .unwrap();
                            if *op == Shl {
                                builder.build_left_shift(x, c, "xshl").unwrap()
                            } else {
                                builder.build_right_shift(x, c, true, "xshr").unwrap()
                            }
                        }
                        BAnd => builder.build_and(x, y, "xband").unwrap(),
                        BOr => builder.build_or(x, y, "xbor").unwrap(),
                        _ => builder.build_xor(x, y, "xbxor").unwrap(),
                    };
                    int_op(builder, f32t, v)
                }
                // `a && b` / `a || b` on floats: 1 or 0 (both operands are always evaluated, no side effects).
                LAnd => {
                    let c = builder
                        .build_and(truth(builder, f32t, a), truth(builder, f32t, b), "xland")
                        .unwrap();
                    sel01(builder, f32t, c)
                }
                LOr => {
                    let c = builder
                        .build_or(truth(builder, f32t, a), truth(builder, f32t, b), "xlor")
                        .unwrap();
                    sel01(builder, f32t, c)
                }
            }
        }
        Ex::Call { f, args, .. } => {
            let v: Vec<FloatValue<'ctx>> = args.iter().map(ev).collect();
            let x = v[0];
            match *f {
                "abs" => intr1("llvm.fabs.f32", x),
                "sqrt" => intr1("llvm.sqrt.f32", x),
                "floor" => intr1("llvm.floor.f32", x),
                "ceil" => intr1("llvm.ceil.f32", x),
                "rint" | "nearbyint" => intr1("llvm.rint.f32", x),
                "round" => intr1("llvm.round.f32", x),
                "copysign" => intr2("llvm.copysign.f32", x, v[1]),
                "min" => intr2("llvm.minnum.f32", x, v[1]),
                "max" => intr2("llvm.maxnum.f32", x, v[1]),
                // `if(c, a, b)` = `c ? a : b` (HvUtils.h `hv_if_f`).
                "if" => builder
                    .build_select(truth(builder, f32t, x), v[1], v[2], "xif")
                    .unwrap()
                    .into_float_value(),
                // `float` = `(float) x`.
                "float" => x,
                // `int` / `trunc` = `__hv_cast_fi_expr`: x < 0 ? rintf(x) : x > 0 ? floorf(x) : 0.0f.
                "int" | "trunc" => {
                    let neg = cmp(builder, P::OLT, x, f32t.const_float(0.0));
                    let pos = cmp(builder, P::OGT, x, f32t.const_float(0.0));
                    let rn = intr1("llvm.rint.f32", x);
                    let fl = intr1("llvm.floor.f32", x);
                    let p = builder
                        .build_select(pos, fl, f32t.const_float(0.0), "xint_p")
                        .unwrap()
                        .into_float_value();
                    builder
                        .build_select(neg, rn, p, "xint")
                        .unwrap()
                        .into_float_value()
                }
                // `modf` = `fmodf(x, 1.0f)`; `imodf` = modff's integer part = truncf.
                "modf" => libm("fmodf", &[x, f32t.const_float(1.0)]),
                "imodf" => intr1("llvm.trunc.f32", x),
                "fmod" => libm("fmodf", &[x, v[1]]),
                "remainder" => libm("remainderf", &[x, v[1]]),
                "isnan" => sel01(builder, f32t, cmp(builder, P::UNO, x, x)),
                "isinf" => {
                    let a = intr1("llvm.fabs.f32", x);
                    sel01(
                        builder,
                        f32t,
                        cmp(builder, P::OEQ, a, f32t.const_float(f64::INFINITY)),
                    )
                }
                "finite" => {
                    let a = intr1("llvm.fabs.f32", x);
                    sel01(
                        builder,
                        f32t,
                        cmp(builder, P::OLT, a, f32t.const_float(f64::INFINITY)),
                    )
                }
                "fact" => fact(module, builder, f32t, i32t, x),
                "ldexp" => ldexp(module, builder, f32t, i32t, x, v[1]),
                "ln" | "log" => libm("logf", &[x]),
                "pow" => libm("powf", &[x, v[1]]),
                "atan2" => libm("atan2f", &[x, v[1]]),
                other => {
                    // The one-argument libm float functions: hv_<f>_f = <f>f.
                    let name = format!("{}f", other);
                    libm(&name, &[x])
                }
            }
        }
    }
}

// ---- cycle 138 (w1-qexpr, D4 step 3): a control `expr` on the run-time control queue -------------------------------
//
// hvcc's control `expr` is ONE C++ expression with C's typing (`crate::expr::cfold`, its module doc): ints, floats and
// doubles, the usual arithmetic conversions, `if` / `&&` / `||` on truth values, libm float functions. This emitter
// computes exactly what `cfold::eval_rt` computes (the queue's reference machine): every case C leaves undefined gets
// the defined result named there (an int `/` or `%` by zero gives 0, `INT_MIN / -1` INT_MIN, a float -> int conversion
// out of range or of a NaN INT_MIN, a shift count mod 32, int `+ - *` wrap), never LLVM poison or a trap. Both arms of
// an `if` / `&&` / `||` are computed and one is selected: no arm has a side effect or an undefined value.

/// One C value of a control expression.
#[derive(Clone, Copy)]
enum CV<'ctx> {
    I(IntValue<'ctx>),
    F(FloatValue<'ctx>),
    D(FloatValue<'ctx>),
}

struct CEm<'a, 'ctx> {
    m: &'a Module<'ctx>,
    b: &'a Builder<'ctx>,
    args: &'a [FloatValue<'ctx>],
}

impl<'a, 'ctx> CEm<'a, 'ctx> {
    fn i32t(&self) -> inkwell::types::IntType<'ctx> {
        self.m.get_context().i32_type()
    }
    fn f32t(&self) -> inkwell::types::FloatType<'ctx> {
        self.m.get_context().f32_type()
    }
    fn f64t(&self) -> inkwell::types::FloatType<'ctx> {
        self.m.get_context().f64_type()
    }

    fn to_f32(&self, v: CV<'ctx>) -> FloatValue<'ctx> {
        match v {
            CV::I(i) => self
                .b
                .build_signed_int_to_float(i, self.f32t(), "ce_if")
                .unwrap(),
            CV::F(f) => f,
            CV::D(d) => self.b.build_float_trunc(d, self.f32t(), "ce_df").unwrap(),
        }
    }

    fn to_f64(&self, v: CV<'ctx>) -> FloatValue<'ctx> {
        match v {
            CV::I(i) => self
                .b
                .build_signed_int_to_float(i, self.f64t(), "ce_id")
                .unwrap(),
            CV::F(f) => self.b.build_float_ext(f, self.f64t(), "ce_fd").unwrap(),
            CV::D(d) => d,
        }
    }

    /// Converted to `t` (a usual arithmetic conversion: never to a narrower type).
    fn to(&self, v: CV<'ctx>, t: CTy) -> CV<'ctx> {
        match t {
            CTy::I => v,
            CTy::F => CV::F(self.to_f32(v)),
            CTy::D => CV::D(self.to_f64(v)),
        }
    }

    /// `x != 0` (a NaN is true), as an i1.
    fn truth(&self, v: CV<'ctx>) -> IntValue<'ctx> {
        match v {
            CV::I(i) => self
                .b
                .build_int_compare(IntPredicate::NE, i, self.i32t().const_zero(), "ce_t")
                .unwrap(),
            CV::F(f) => cmp(self.b, P::UNE, f, self.f32t().const_float(0.0)),
            CV::D(d) => cmp(self.b, P::UNE, d, self.f64t().const_float(0.0)),
        }
    }

    fn bool_i(&self, c: IntValue<'ctx>) -> CV<'ctx> {
        CV::I(self.b.build_int_z_extend(c, self.i32t(), "ce_b").unwrap())
    }

    /// `(int) x`: truncation, INT_MIN outside the int range and for a NaN (x86's `cvtts?2si`; `cfold::eval_rt`).
    fn c_int(&self, v: CV<'ctx>) -> IntValue<'ctx> {
        match v {
            CV::I(i) => i,
            CV::F(f) => c_int(self.b, self.f32t(), self.i32t(), f),
            CV::D(d) => {
                let t = self.f64t();
                let lo = cmp(self.b, P::OGT, d, t.const_float(-2147483649.0));
                let hi = cmp(self.b, P::OLT, d, t.const_float(2147483648.0));
                let ok = self.b.build_and(lo, hi, "ce_ok").unwrap();
                let safe = self
                    .b
                    .build_select(ok, d, t.const_float(0.0), "ce_safe")
                    .unwrap()
                    .into_float_value();
                let i = self
                    .b
                    .build_float_to_signed_int(safe, self.i32t(), "ce_di")
                    .unwrap();
                self.b
                    .build_select(ok, i, self.i32t().const_int(0x8000_0000, false), "ce_dic")
                    .unwrap()
                    .into_int_value()
            }
        }
    }

    fn intr(
        &self,
        name: &str,
        t: inkwell::types::FloatType<'ctx>,
        a: &[FloatValue<'ctx>],
    ) -> FloatValue<'ctx> {
        let params: Vec<inkwell::types::BasicMetadataTypeEnum> =
            a.iter().map(|_| t.into()).collect();
        let f = self
            .m
            .get_function(name)
            .unwrap_or_else(|| self.m.add_function(name, t.fn_type(&params, false), None));
        let argv: Vec<inkwell::values::BasicMetadataValueEnum> =
            a.iter().map(|x| (*x).into()).collect();
        self.b
            .build_call(f, &argv, "ce_intr")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .unwrap()
            .into_float_value()
    }

    /// A `nobuiltin` call to the target libm's double function `name`.
    fn libm_f64(&self, name: &str, a: &[FloatValue<'ctx>]) -> FloatValue<'ctx> {
        let t = self.f64t();
        let params: Vec<inkwell::types::BasicMetadataTypeEnum> =
            a.iter().map(|_| t.into()).collect();
        let f = self.m.get_function(name).unwrap_or_else(|| {
            self.m
                .add_function(name, t.fn_type(&params, false), Some(Linkage::External))
        });
        let argv: Vec<inkwell::values::BasicMetadataValueEnum> =
            a.iter().map(|x| (*x).into()).collect();
        let call = self.b.build_call(f, &argv, name).unwrap();
        let nb = self.m.get_context().create_enum_attribute(
            inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
            0,
        );
        call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
        call.try_as_basic_value()
            .basic()
            .unwrap()
            .into_float_value()
    }

    fn ev(&self, e: &Ex) -> CV<'ctx> {
        let ty = |x: &Ex| cfold::ty(x).expect("type-checked at plan time (cfold::check_rt)");
        let (b, i32t, f32t, f64t) = (self.b, self.i32t(), self.f32t(), self.f64t());
        match e {
            Ex::Num {
                lit: Lit::Int(i), ..
            } => CV::I(i32t.const_int(*i as i64 as u64, true)),
            Ex::Num {
                lit: Lit::Dbl(d), ..
            } => CV::D(f64t.const_float(*d)),
            Ex::Var { kind, n, .. } => {
                let x = CV::F(self.args[*n as usize - 1]);
                match kind {
                    VarKind::I => CV::I(self.c_int(x)),
                    _ => x,
                }
            }
            Ex::Un { op, e: x, .. } => {
                let v = self.ev(x);
                match (op, v) {
                    (XUn::Plus, v) => v,
                    (XUn::Neg, CV::I(i)) => {
                        CV::I(b.build_int_sub(i32t.const_zero(), i, "ce_neg").unwrap())
                    }
                    (XUn::Neg, CV::F(f)) => CV::F(b.build_float_neg(f, "ce_neg").unwrap()),
                    (XUn::Neg, CV::D(d)) => CV::D(b.build_float_neg(d, "ce_neg").unwrap()),
                    (XUn::LNot, v) => {
                        let t = self.truth(v);
                        let nt = b.build_not(t, "ce_lnot").unwrap();
                        self.bool_i(nt)
                    }
                    (XUn::BNot, v) => {
                        let i = self.c_int(v);
                        CV::I(b.build_not(i, "ce_bnot").unwrap())
                    }
                }
            }
            Ex::Bin { op, l, r, .. } => {
                use BinOp::*;
                let (a, c) = (self.ev(l), self.ev(r));
                if matches!(op, LAnd | LOr) {
                    let (ta, tc) = (self.truth(a), self.truth(c));
                    let v = if *op == LAnd {
                        b.build_and(ta, tc, "ce_land").unwrap()
                    } else {
                        b.build_or(ta, tc, "ce_lor").unwrap()
                    };
                    return self.bool_i(v);
                }
                if matches!(op, Eq | Ne | Lt | Gt | Le | Ge) {
                    let ct = ty(l).max(ty(r));
                    let v = match (self.to(a, ct), self.to(c, ct)) {
                        (CV::I(x), CV::I(y)) => {
                            let p = match op {
                                Eq => IntPredicate::EQ,
                                Ne => IntPredicate::NE,
                                Lt => IntPredicate::SLT,
                                Gt => IntPredicate::SGT,
                                Le => IntPredicate::SLE,
                                _ => IntPredicate::SGE,
                            };
                            b.build_int_compare(p, x, y, "ce_icmp").unwrap()
                        }
                        (CV::F(x), CV::F(y)) | (CV::D(x), CV::D(y)) => {
                            let p = match op {
                                Eq => P::OEQ,
                                Ne => P::UNE,
                                Lt => P::OLT,
                                Gt => P::OGT,
                                Le => P::OLE,
                                _ => P::OGE,
                            };
                            cmp(b, p, x, y)
                        }
                        _ => unreachable!("converted to one type"),
                    };
                    return self.bool_i(v);
                }
                let t = ty(e);
                match (self.to(a, t), self.to(c, t)) {
                    (CV::I(x), CV::I(y)) => CV::I(match op {
                        Add => b.build_int_add(x, y, "ce_add").unwrap(),
                        Sub => b.build_int_sub(x, y, "ce_sub").unwrap(),
                        Mul => b.build_int_mul(x, y, "ce_mul").unwrap(),
                        Div | Mod => {
                            let y0 = b
                                .build_int_compare(IntPredicate::EQ, y, i32t.const_zero(), "ce_y0")
                                .unwrap();
                            let ym1 = b
                                .build_int_compare(
                                    IntPredicate::EQ,
                                    y,
                                    i32t.const_all_ones(),
                                    "ce_ym1",
                                )
                                .unwrap();
                            let odd = b.build_or(y0, ym1, "ce_odd").unwrap();
                            let sy = b
                                .build_select(odd, i32t.const_int(1, false), y, "ce_sy")
                                .unwrap()
                                .into_int_value();
                            if *op == Div {
                                let q = b.build_int_signed_div(x, sy, "ce_div").unwrap();
                                let nx = b.build_int_sub(i32t.const_zero(), x, "ce_nx").unwrap();
                                let q1 = b
                                    .build_select(ym1, nx, q, "ce_q1")
                                    .unwrap()
                                    .into_int_value();
                                b.build_select(y0, i32t.const_zero(), q1, "ce_q")
                                    .unwrap()
                                    .into_int_value()
                            } else {
                                let m = b.build_int_signed_rem(x, sy, "ce_rem").unwrap();
                                b.build_select(odd, i32t.const_zero(), m, "ce_m")
                                    .unwrap()
                                    .into_int_value()
                            }
                        }
                        Shl | Shr => {
                            let s = b.build_and(y, i32t.const_int(31, false), "ce_sc").unwrap();
                            if *op == Shl {
                                b.build_left_shift(x, s, "ce_shl").unwrap()
                            } else {
                                b.build_right_shift(x, s, true, "ce_shr").unwrap()
                            }
                        }
                        BAnd => b.build_and(x, y, "ce_band").unwrap(),
                        BOr => b.build_or(x, y, "ce_bor").unwrap(),
                        BXor => b.build_xor(x, y, "ce_bxor").unwrap(),
                        _ => unreachable!("handled above"),
                    }),
                    (CV::F(x), CV::F(y)) => CV::F(self.farith(*op, x, y)),
                    (CV::D(x), CV::D(y)) => CV::D(self.farith(*op, x, y)),
                    _ => unreachable!("converted to one type"),
                }
            }
            Ex::Call { f, args: xs, .. } => {
                if *f == "if" {
                    let t = ty(e);
                    let c = self.truth(self.ev(&xs[0]));
                    let (x, y) = (self.to(self.ev(&xs[1]), t), self.to(self.ev(&xs[2]), t));
                    return match (x, y) {
                        (CV::I(x), CV::I(y)) => {
                            CV::I(b.build_select(c, x, y, "ce_if").unwrap().into_int_value())
                        }
                        (CV::F(x), CV::F(y)) => {
                            CV::F(b.build_select(c, x, y, "ce_if").unwrap().into_float_value())
                        }
                        (CV::D(x), CV::D(y)) => {
                            CV::D(b.build_select(c, x, y, "ce_if").unwrap().into_float_value())
                        }
                        _ => unreachable!("converted to one type"),
                    };
                }
                let vs: Vec<CV<'ctx>> = xs.iter().map(|x| self.ev(x)).collect();
                let a = vs[0];
                let fa = || self.to_f32(a);
                let fb = || self.to_f32(vs[1]);
                let libm = |name: &str, args: &[FloatValue<'ctx>]| {
                    libm_call_f32(self.m, b, f32t, name, args)
                };
                match *f {
                    "isnan" | "isinf" | "finite" => {
                        let d = self.to_f64(a);
                        let c = if *f == "isnan" {
                            cmp(b, P::UNO, d, d)
                        } else {
                            let ad = self.intr("llvm.fabs.f64", f64t, &[d]);
                            let p = if *f == "isinf" { P::OEQ } else { P::OLT };
                            cmp(b, p, ad, f64t.const_float(f64::INFINITY))
                        };
                        self.bool_i(c)
                    }
                    "int" => CV::I(self.c_int(a)),
                    "float" => CV::F(fa()),
                    "trunc" | "nearbyint" => {
                        let (n32, n64) = if *f == "trunc" {
                            ("llvm.trunc.f32", "llvm.trunc.f64")
                        } else {
                            ("llvm.nearbyint.f32", "llvm.nearbyint.f64")
                        };
                        match a {
                            CV::F(x) => CV::F(self.intr(n32, f32t, &[x])),
                            v => CV::D(self.intr(n64, f64t, &[self.to_f64(v)])),
                        }
                    }
                    "drem" => {
                        CV::D(self.libm_f64("remainder", &[self.to_f64(a), self.to_f64(vs[1])]))
                    }
                    "abs" => CV::F(self.intr("llvm.fabs.f32", f32t, &[fa()])),
                    "sqrt" => CV::F(self.intr("llvm.sqrt.f32", f32t, &[fa()])),
                    "floor" => CV::F(self.intr("llvm.floor.f32", f32t, &[fa()])),
                    "ceil" => CV::F(self.intr("llvm.ceil.f32", f32t, &[fa()])),
                    "rint" => CV::F(self.intr("llvm.rint.f32", f32t, &[fa()])),
                    "round" => CV::F(self.intr("llvm.round.f32", f32t, &[fa()])),
                    "imodf" => CV::F(self.intr("llvm.trunc.f32", f32t, &[fa()])),
                    "copysign" => CV::F(self.intr("llvm.copysign.f32", f32t, &[fa(), fb()])),
                    "max" => CV::F(self.intr("llvm.maxnum.f32", f32t, &[fa(), fb()])),
                    "min" => CV::F(self.intr("llvm.minnum.f32", f32t, &[fa(), fb()])),
                    "fact" => CV::F(fact(self.m, b, f32t, i32t, fa())),
                    "ldexp" => {
                        let func = self.m.get_function("ldexpf").unwrap_or_else(|| {
                            let t = f32t.fn_type(&[f32t.into(), i32t.into()], false);
                            self.m.add_function("ldexpf", t, Some(Linkage::External))
                        });
                        let ei = self.c_int(vs[1]);
                        let call = b
                            .build_call(func, &[fa().into(), ei.into()], "ldexpf")
                            .unwrap();
                        let nb = self.m.get_context().create_enum_attribute(
                            inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
                            0,
                        );
                        call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
                        CV::F(
                            call.try_as_basic_value()
                                .basic()
                                .unwrap()
                                .into_float_value(),
                        )
                    }
                    "modf" => CV::F(libm("fmodf", &[fa(), f32t.const_float(1.0)])),
                    "fmod" => CV::F(libm("fmodf", &[fa(), fb()])),
                    "remainder" => CV::F(libm("remainderf", &[fa(), fb()])),
                    "pow" => CV::F(libm("powf", &[fa(), fb()])),
                    "atan2" => CV::F(libm("atan2f", &[fa(), fb()])),
                    "ln" | "log" => CV::F(libm("logf", &[fa()])),
                    other => CV::F(libm(&format!("{}f", other), &[fa()])),
                }
            }
        }
    }

    fn farith(&self, op: BinOp, x: FloatValue<'ctx>, y: FloatValue<'ctx>) -> FloatValue<'ctx> {
        let b = self.b;
        match op {
            BinOp::Add => b.build_float_add(x, y, "ce_fadd").unwrap(),
            BinOp::Sub => b.build_float_sub(x, y, "ce_fsub").unwrap(),
            BinOp::Mul => b.build_float_mul(x, y, "ce_fmul").unwrap(),
            BinOp::Div => b.build_float_div(x, y, "ce_fdiv").unwrap(),
            _ => unreachable!("an int-only operator on a float (cfold::ty refuses it)"),
        }
    }
}

/// Cycle 138 (w1-qexpr, D4 step 3): one hvcc control expression on the run-time control queue, `args[k]` the f32
/// value of `args[k]` (`$f(k+1)` / `$i(k+1)`); the `float` hvcc's `evaluate` returns (`cfold::eval_rt` in IR).
pub(super) fn emit_ctl_expr<'ctx>(
    e: &Ex,
    args: &[FloatValue<'ctx>],
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) -> FloatValue<'ctx> {
    let em = CEm {
        m: module,
        b: builder,
        args,
    };
    let v = em.ev(e);
    em.to_f32(v)
}

// ---- cycle 139 (w1-pdctlexpr, D4 step 4a): a pd-mode control `expr` on the run-time control queue -----------------
//
// Vanilla Pd's x_vexp semantics (`crate::expr::pdfold`, its module doc): a value is a `long` (i64) or a `t_float`
// (f32); the int-converting operators work on C `int`; the functions compute in double; floats compare as the
// fast-math libpd does (a NaN is equal to anything, unordered for `< > <= >=`). This emitter computes exactly what
// `pdfold::eval_rt` computes (the queue's reference machine); a zero divisor gives 0, `LONG_MIN / -1` LONG_MIN and
// `x % -1` 0, never LLVM poison or a trap. Both arms of an `if` are computed and one selected; an `if` whose arms have
// different types is only lowered at the top of an expression (`pdfold::check_rt`), where its value is the output.

#[derive(Clone, Copy)]
enum PdV<'ctx> {
    I(IntValue<'ctx>),
    F(FloatValue<'ctx>),
}

struct PEm<'a, 'ctx> {
    c: CEm<'a, 'ctx>,
    /// Cycle 142 (fexpr~): a one-argument transcendental function of a FLOAT argument calls the float libm function
    /// ([`pd_vec_float_fn`]), as x_vexp_fun.o's `FUNC_EVAL_UNARY` ET_FLT path does; `false` keeps control expr's
    /// double path (B-OP3: control expr's and expr~'s paths do not change).
    ff: bool,
}

impl<'a, 'ctx> PEm<'a, 'ctx> {
    fn i64t(&self) -> inkwell::types::IntType<'ctx> {
        self.c.m.get_context().i64_type()
    }

    fn to_f32(&self, v: PdV<'ctx>) -> FloatValue<'ctx> {
        match v {
            PdV::I(i) => self
                .c
                .b
                .build_signed_int_to_float(i, self.c.f32t(), "pe_lf")
                .unwrap(),
            PdV::F(f) => f,
        }
    }

    fn to_f64(&self, v: PdV<'ctx>) -> FloatValue<'ctx> {
        match v {
            PdV::I(i) => self
                .c
                .b
                .build_signed_int_to_float(i, self.c.f64t(), "pe_ld")
                .unwrap(),
            PdV::F(f) => self.c.b.build_float_ext(f, self.c.f64t(), "pe_fd").unwrap(),
        }
    }

    /// `x != 0` as the fast-math build tests it (a NaN is "zero": false), as an i1.
    fn truth(&self, v: PdV<'ctx>) -> IntValue<'ctx> {
        match v {
            PdV::I(i) => self
                .c
                .b
                .build_int_compare(IntPredicate::NE, i, self.i64t().const_zero(), "pe_t")
                .unwrap(),
            PdV::F(f) => cmp(self.c.b, P::ONE, f, self.c.f32t().const_float(0.0)),
        }
    }

    /// `(long) f`: x86-64 `cvttss2si`, LONG_MIN for a NaN or out of range (`pdfold::f2l`).
    fn f2l(&self, f: FloatValue<'ctx>) -> IntValue<'ctx> {
        let (b, t, it) = (self.c.b, self.c.f32t(), self.i64t());
        let two63 = 2f64.powi(63);
        let lo = cmp(b, P::OGE, f, t.const_float(-two63));
        let hi = cmp(b, P::OLT, f, t.const_float(two63));
        let ok = b.build_and(lo, hi, "pe_lok").unwrap();
        let safe = b
            .build_select(ok, f, t.const_float(0.0), "pe_lsafe")
            .unwrap()
            .into_float_value();
        let v = b.build_float_to_signed_int(safe, it, "pe_fl").unwrap();
        b.build_select(ok, v, it.const_int(i64::MIN as u64, true), "pe_flc")
            .unwrap()
            .into_int_value()
    }

    /// C's `(int)` of an int-converting operator's operand: a long's low 32 bits, a float's `cvttss2si`.
    fn ci(&self, v: PdV<'ctx>) -> IntValue<'ctx> {
        match v {
            PdV::I(i) => self
                .c
                .b
                .build_int_truncate(i, self.c.i32t(), "pe_li")
                .unwrap(),
            PdV::F(f) => c_int(self.c.b, self.c.f32t(), self.c.i32t(), f),
        }
    }

    fn sext(&self, i: IntValue<'ctx>) -> IntValue<'ctx> {
        self.c
            .b
            .build_int_s_extend(i, self.i64t(), "pe_sx")
            .unwrap()
    }

    fn b01_l(&self, c: IntValue<'ctx>) -> PdV<'ctx> {
        PdV::I(self.c.b.build_int_z_extend(c, self.i64t(), "pe_b").unwrap())
    }

    fn b01_f(&self, c: IntValue<'ctx>) -> PdV<'ctx> {
        PdV::F(sel01(self.c.b, self.c.f32t(), c))
    }

    fn fcmp_pd(&self, op: BinOp, x: FloatValue<'ctx>, y: FloatValue<'ctx>) -> IntValue<'ctx> {
        use BinOp::*;
        let p = match op {
            Eq => P::UEQ,
            Ne => P::ONE,
            Lt => P::OLT,
            Gt => P::OGT,
            Le => P::OLE,
            _ => P::OGE,
        };
        cmp(self.c.b, p, x, y)
    }

    fn ev(&self, e: &Ex) -> PdV<'ctx> {
        let (f32t, i64t) = (self.c.f32t(), self.i64t());
        match e {
            Ex::Num { lit, .. } => match expr::pdfold::lit(*lit) {
                expr::pdfold::PVal::I(i) => PdV::I(i64t.const_int(i as u64, true)),
                expr::pdfold::PVal::F(f) => PdV::F(f32t.const_float(f as f64)),
            },
            Ex::Var { kind, n, .. } => {
                let x = self.c.args[*n as usize - 1];
                match kind {
                    VarKind::I => PdV::I(self.f2l(x)),
                    _ => PdV::F(x),
                }
            }
            Ex::Un { op, e: x, .. } => {
                let v = self.ev(x);
                self.un(*op, v)
            }
            Ex::Bin { op, l, r, .. } => {
                let (a, c) = (self.ev(l), self.ev(r));
                self.bin(*op, a, c)
            }
            Ex::Call { f, args: xs, .. } => self.call(f, xs),
        }
    }

    /// A unary operator on an evaluated operand (`EVAL_UNARY`).
    fn un(&self, op: XUn, v: PdV<'ctx>) -> PdV<'ctx> {
        let (b, f32t, i64t) = (self.c.b, self.c.f32t(), self.i64t());
        {
            {
                match (op, v) {
                    (XUn::Neg, PdV::I(i)) => {
                        PdV::I(b.build_int_sub(i64t.const_zero(), i, "pe_neg").unwrap())
                    }
                    (XUn::Neg, PdV::F(f)) => PdV::F(b.build_float_neg(f, "pe_neg").unwrap()),
                    (XUn::LNot, PdV::I(i)) => {
                        let z = b
                            .build_int_compare(IntPredicate::EQ, i, i64t.const_zero(), "pe_z")
                            .unwrap();
                        self.b01_l(z)
                    }
                    (XUn::LNot, v) => {
                        let nt = b.build_not(self.truth(v), "pe_lnot").unwrap();
                        self.b01_f(nt)
                    }
                    (XUn::BNot, PdV::I(i)) => PdV::I(b.build_not(i, "pe_bnot").unwrap()),
                    (XUn::BNot, PdV::F(f)) => {
                        let n = b.build_not(self.f2l(f), "pe_bnot").unwrap();
                        PdV::F(b.build_signed_int_to_float(n, f32t, "pe_bnf").unwrap())
                    }
                    (XUn::Plus, v) => v, // refused at plan time (pdfold::check)
                }
            }
        }
    }

    /// A binary operator on its evaluated operands (`EVAL`).
    fn bin(&self, op: BinOp, a: PdV<'ctx>, c: PdV<'ctx>) -> PdV<'ctx> {
        let (b, i32t, f32t, i64t) = (self.c.b, self.c.i32t(), self.c.f32t(), self.i64t());
        {
            {
                use BinOp::*;
                let op = &op;
                let both_int = matches!((a, c), (PdV::I(_), PdV::I(_)));
                if matches!(op, Mod | Shl | Shr | BAnd | BOr | BXor | LAnd | LOr) {
                    let x = match (a, c) {
                        (PdV::I(_), PdV::F(_)) => c_int(b, f32t, i32t, self.to_f32(a)),
                        _ => self.ci(a),
                    };
                    let y = self.ci(c);
                    let r = match op {
                        Mod => {
                            let y0 = b
                                .build_int_compare(IntPredicate::EQ, y, i32t.const_zero(), "pe_y0")
                                .unwrap();
                            let ym1 = b
                                .build_int_compare(
                                    IntPredicate::EQ,
                                    y,
                                    i32t.const_all_ones(),
                                    "pe_ym1",
                                )
                                .unwrap();
                            let odd = b.build_or(y0, ym1, "pe_odd").unwrap();
                            let sy = b
                                .build_select(odd, i32t.const_int(1, false), y, "pe_sy")
                                .unwrap()
                                .into_int_value();
                            let m = b.build_int_signed_rem(x, sy, "pe_rem").unwrap();
                            b.build_select(odd, i32t.const_zero(), m, "pe_m")
                                .unwrap()
                                .into_int_value()
                        }
                        Shl | Shr => {
                            let s = b.build_and(y, i32t.const_int(31, false), "pe_sc").unwrap();
                            if *op == Shl {
                                b.build_left_shift(x, s, "pe_shl").unwrap()
                            } else {
                                b.build_right_shift(x, s, true, "pe_shr").unwrap()
                            }
                        }
                        BAnd => b.build_and(x, y, "pe_band").unwrap(),
                        BOr => b.build_or(x, y, "pe_bor").unwrap(),
                        BXor => b.build_xor(x, y, "pe_bxor").unwrap(),
                        _ => {
                            let nz = |v: IntValue<'ctx>| {
                                b.build_int_compare(IntPredicate::NE, v, i32t.const_zero(), "pe_nz")
                                    .unwrap()
                            };
                            let (tx, ty) = (nz(x), nz(y));
                            let t = if *op == LAnd {
                                b.build_and(tx, ty, "pe_land").unwrap()
                            } else {
                                b.build_or(tx, ty, "pe_lor").unwrap()
                            };
                            b.build_int_z_extend(t, i32t, "pe_lz").unwrap()
                        }
                    };
                    return if both_int {
                        PdV::I(self.sext(r))
                    } else {
                        PdV::F(b.build_signed_int_to_float(r, f32t, "pe_if").unwrap())
                    };
                }
                if let (PdV::I(x), PdV::I(y)) = (a, c) {
                    return match op {
                        Add => PdV::I(b.build_int_add(x, y, "pe_add").unwrap()),
                        Sub => PdV::I(b.build_int_sub(x, y, "pe_sub").unwrap()),
                        Mul => PdV::I(b.build_int_mul(x, y, "pe_mul").unwrap()),
                        Div => {
                            let y0 = b
                                .build_int_compare(IntPredicate::EQ, y, i64t.const_zero(), "pe_y0")
                                .unwrap();
                            let ym1 = b
                                .build_int_compare(
                                    IntPredicate::EQ,
                                    y,
                                    i64t.const_all_ones(),
                                    "pe_ym1",
                                )
                                .unwrap();
                            let odd = b.build_or(y0, ym1, "pe_odd").unwrap();
                            let sy = b
                                .build_select(odd, i64t.const_int(1, false), y, "pe_sy")
                                .unwrap()
                                .into_int_value();
                            let q = b.build_int_signed_div(x, sy, "pe_div").unwrap();
                            let nx = b.build_int_sub(i64t.const_zero(), x, "pe_nx").unwrap();
                            let q1 = b
                                .build_select(ym1, nx, q, "pe_q1")
                                .unwrap()
                                .into_int_value();
                            PdV::I(
                                b.build_select(y0, i64t.const_zero(), q1, "pe_q")
                                    .unwrap()
                                    .into_int_value(),
                            )
                        }
                        _ => {
                            let p = match op {
                                Eq => IntPredicate::EQ,
                                Ne => IntPredicate::NE,
                                Lt => IntPredicate::SLT,
                                Gt => IntPredicate::SGT,
                                Le => IntPredicate::SLE,
                                _ => IntPredicate::SGE,
                            };
                            self.b01_l(b.build_int_compare(p, x, y, "pe_icmp").unwrap())
                        }
                    };
                }
                let (x, y) = (self.to_f32(a), self.to_f32(c));
                match op {
                    Add => PdV::F(b.build_float_add(x, y, "pe_fadd").unwrap()),
                    Sub => PdV::F(b.build_float_sub(x, y, "pe_fsub").unwrap()),
                    Mul => PdV::F(b.build_float_mul(x, y, "pe_fmul").unwrap()),
                    Div => {
                        let nz = self.truth(c);
                        let q = b.build_float_div(x, y, "pe_fdiv").unwrap();
                        PdV::F(
                            b.build_select(nz, q, f32t.const_float(0.0), "pe_fq")
                                .unwrap()
                                .into_float_value(),
                        )
                    }
                    _ => self.b01_f(self.fcmp_pd(*op, x, y)),
                }
            }
        }
    }

    fn call(&self, f: &str, xs: &[Ex]) -> PdV<'ctx> {
        let b = self.c.b;
        if f == "if" {
            let c = self.truth(self.ev(&xs[0]));
            let (x, y) = (self.ev(&xs[1]), self.ev(&xs[2]));
            return match (x, y) {
                (PdV::I(x), PdV::I(y)) => {
                    PdV::I(b.build_select(c, x, y, "pe_ifs").unwrap().into_int_value())
                }
                // One type (pdfold::check_rt) or the top of the expression, where only the float output counts.
                (x, y) => PdV::F(
                    b.build_select(c, self.to_f32(x), self.to_f32(y), "pe_ifs")
                        .unwrap()
                        .into_float_value(),
                ),
            };
        }
        let vs: Vec<PdV<'ctx>> = xs.iter().map(|x| self.ev(x)).collect();
        self.call_vals(f, &vs)
    }

    /// A function (not `if`) of its evaluated arguments (`FUNC_EVAL` / `FUNC_EVAL_UNARY`).
    fn call_vals(&self, f: &str, vs: &[PdV<'ctx>]) -> PdV<'ctx> {
        let (b, i32t, f32t, f64t, i64t) = (
            self.c.b,
            self.c.i32t(),
            self.c.f32t(),
            self.c.f64t(),
            self.i64t(),
        );
        let a = vs[0];
        if let (true, PdV::F(x), Some(fname)) = (self.ff, a, pd_vec_float_fn(f)) {
            return PdV::F(libm_call_f32(self.c.m, b, f32t, fname, &[x]));
        }
        let is_int = matches!(a, PdV::I(_));
        let d = || self.to_f64(a);
        let db = || self.to_f64(vs[1]);
        let fl = |x: FloatValue<'ctx>| PdV::F(b.build_float_trunc(x, f32t, "pe_df").unwrap());
        match f {
            "isinf" | "isnan" | "finite" => {
                let k = (f == "finite") as u64;
                if is_int {
                    PdV::I(i64t.const_int(k, false))
                } else {
                    PdV::F(f32t.const_float(k as f64))
                }
            }
            "int" => match a {
                PdV::I(_) => PdV::I(self.sext(self.ci(a))),
                PdV::F(x) => PdV::F(
                    b.build_signed_int_to_float(c_int(b, f32t, i32t, x), f32t, "pe_int")
                        .unwrap(),
                ),
            },
            "abs" => match a {
                PdV::I(_) => {
                    let ad = self.c.intr("llvm.fabs.f64", f64t, &[d()]);
                    PdV::I(self.sext(self.c.c_int(CV::D(ad))))
                }
                PdV::F(x) => PdV::F(self.c.intr("llvm.fabs.f32", f32t, &[x])),
            },
            "min" | "max" => {
                let (x, y) = (d(), db());
                let gt = cmp(b, P::OGT, x, y);
                let (t, u) = if f == "min" { (y, x) } else { (x, y) };
                let r = b
                    .build_select(gt, t, u, "pe_mm")
                    .unwrap()
                    .into_float_value();
                match (a, vs[1]) {
                    (PdV::I(_), PdV::I(_)) => PdV::I(self.sext(self.c.c_int(CV::D(r)))),
                    _ => fl(r),
                }
            }
            "float" => PdV::F(self.to_f32(a)),
            "fact" => {
                // ex_dofact((int) x): the float product n * (n-1) * ... (hvcc's table holds the same products).
                let n = self.ci(a);
                // n > 34 overflows to inf; clamp so a large n does not round to INT_MIN in the table's (int).
                let big = b
                    .build_int_compare(IntPredicate::SGT, n, i32t.const_int(34, false), "pe_fbig")
                    .unwrap();
                let n = b
                    .build_select(big, i32t.const_int(35, false), n, "pe_fcl")
                    .unwrap()
                    .into_int_value();
                let nf = b.build_signed_int_to_float(n, f32t, "pe_fn").unwrap();
                let mut tab = [1.0f32; 35];
                for (k, t) in tab.iter_mut().enumerate() {
                    *t = expr::pdfold::dofact(k as i32);
                }
                PdV::F(fact_tab(
                    self.c.m,
                    b,
                    f32t,
                    i32t,
                    nf,
                    "pdlang_pd_expr_fact_table",
                    tab,
                ))
            }
            "imodf" => fl(self.c.intr("llvm.trunc.f64", f64t, &[d()])),
            "modf" => {
                // modf's fractional part: x - trunc(x) with x's sign, 0 with x's sign for an infinity.
                let x = d();
                let t = self.c.intr("llvm.trunc.f64", f64t, &[x]);
                let fr = b.build_float_sub(x, t, "pe_fr").unwrap();
                let ax = self.c.intr("llvm.fabs.f64", f64t, &[x]);
                let inf = cmp(b, P::OEQ, ax, f64t.const_float(f64::INFINITY));
                let fr = b
                    .build_select(inf, f64t.const_float(0.0), fr, "pe_fri")
                    .unwrap()
                    .into_float_value();
                fl(self.c.intr("llvm.copysign.f64", f64t, &[fr, x]))
            }
            "ldexp" => {
                let func = self.c.m.get_function("ldexp").unwrap_or_else(|| {
                    let t = f64t.fn_type(&[f64t.into(), i32t.into()], false);
                    self.c.m.add_function("ldexp", t, Some(Linkage::External))
                });
                let ei = self.ci(vs[1]);
                let call = b
                    .build_call(func, &[d().into(), ei.into()], "ldexp")
                    .unwrap();
                let nb = self.c.m.get_context().create_enum_attribute(
                    inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
                    0,
                );
                call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
                fl(call
                    .try_as_basic_value()
                    .basic()
                    .unwrap()
                    .into_float_value())
            }
            "atan2" | "copysign" | "fmod" | "pow" | "remainder" => {
                fl(self.c.libm_f64(f, &[d(), db()]))
            }
            "ln" => fl(self.c.libm_f64("log", &[d()])),
            other => fl(self.c.libm_f64(other, &[d()])),
        }
    }
}

/// Cycle 139 (w1-pdctlexpr, D4 step 4a): one pd-mode control expression on the run-time control queue, `args[k]` the
/// f32 last stored into inlet k+1; the `t_float` Pd's `expr_bang` outputs (`pdfold::eval_rt` in IR).
pub(super) fn emit_pd_ctl_expr<'ctx>(
    e: &Ex,
    args: &[FloatValue<'ctx>],
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) -> FloatValue<'ctx> {
    let em = PEm {
        c: CEm {
            m: module,
            b: builder,
            args,
        },
        ff: false,
    };
    let v = em.ev(e);
    em.to_f32(v)
}

// ---- cycle 141 (w1-pdsigexpr, D4 step 4b): `expr~` in libpd / pdlang mode, vanilla Pd's x_vexp ------------------
//
// Pd 0.56-5's expr~ (pure-data f009fd8d, x_vexp.c / x_vexp_fun.c / x_vexp_if.c; harness/evidence/
// pdsigexpr-cycle141/RESULTS.md lists every rule with its source line and check). `ex_eval` evaluates the tree once
// per block into temporaries whose type starts as 0 (x_vexp.c:1118), so a subtree with no `$v` is a SCALAR: it is
// evaluated exactly as a control `expr` (`pdfold`: a `long` or a `t_float`), and, since a pd-mode expr~ here has no
// control inlet, it is a constant this module folds at plan time. A subtree with a `$v` (ET_VI) is a VECTOR of
// `t_float`: every operator / function with a vector operand works element by element in float, its scalar operand
// first converted to `t_float` (`scalar = right.ex_int`, x_vexp.c:944; FUNC_EVAL's `scalar = right->ex_int`), an
// int-converting operator `(int)` of each float (x_vexp.c:1360), a comparison / `!` 0 or 1 stored as a float. An
// `if` with a scalar condition takes one branch, with its type (x_vexp_fun.c:1295-1310): folded here before lowering
// ([`pd_simplify`]); a vector condition evaluates both branches and selects per element (x_vexp_fun.c:1113-1290).
// At the top (optr = the output vector), a scalar value is broadcast as a `t_float`; a function that keeps an int
// for int arguments (`abs`, `min`, `max`) stores `(t_float) func(...)` there, not `(int) func(...)` (FUNC_EVAL's
// ET_VEC optr case). Outputs: each expression into its own buffer, copied out after all are computed when the box
// has several (expr_perform, x_vexp_if.c:459-479): no input is overwritten before it is read.

/// Cycle 141: the refusal of a `$f` / `$i` (control) inlet of an `expr~` in libpd / pdlang mode.
pub(crate) const EXPR_SIG_PD_CONTROL_INLET: &str = "a `$f` / `$i` (control) inlet of an `expr~` is not built in libpd / \
     pdlang mode yet (vanilla Pd reads the float last sent to it at each block); feed the value through `sig~` and \
     read it as `$v`";

/// Cycle 141: the refusal of a message connection into an `expr~` inlet in libpd / pdlang mode.
pub(crate) const EXPR_SIG_PD_MESSAGE_REFUSAL: &str =
    "a message into an `expr~` inlet is not built in libpd / pdlang mode \
     (vanilla Pd turns a float into a `$v` inlet's scalar signal); feed the value through `sig~`";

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
pub(super) fn has_vec(e: &Ex) -> bool {
    match e {
        Ex::Var { kind, .. } => *kind == VarKind::V,
        Ex::Num { .. } => false,
        Ex::Un { e, .. } => has_vec(e),
        Ex::Bin { l, r, .. } => has_vec(l) || has_vec(r),
        Ex::Call { args, .. } => args.iter().any(has_vec),
    }
}

/// A scalar (no `$v`) subtree's value, as Pd's control evaluation computes it (`pdfold::eval`).
fn pd_scalar(e: &Ex) -> Result<expr::pdfold::PVal, expr::ExprError> {
    expr::pdfold::eval(e, &[], &mut expr::pdfold::PdCtx::default())
}

/// `e` with every `if` whose condition is a scalar replaced by the branch Pd evaluates (`ex_if`: one branch, its
/// type kept); `Err` when a scalar subtree does not fold (an x86 `idiv` trap in Pd).
pub(super) fn pd_simplify(e: &Ex) -> Result<Ex, expr::ExprError> {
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

/// The value of a scalar expression at the top of an `expr~` (broadcast to the output vector as a `t_float`).
pub(super) fn pd_top_scalar(e: &Ex) -> f32 {
    use expr::pdfold::PVal;
    if let Ex::Call { f, args, .. } = e {
        if matches!(*f, "abs" | "min" | "max") {
            let vs: Vec<PVal> = args
                .iter()
                .map(|a| pd_scalar(a).unwrap_or(PVal::F(0.0)))
                .collect();
            if vs.iter().all(|v| matches!(v, PVal::I(_))) {
                let d: Vec<f64> = vs
                    .iter()
                    .map(|v| match v {
                        PVal::I(i) => *i as f64,
                        PVal::F(x) => *x as f64,
                    })
                    .collect();
                // FUNC_EVAL(_UNARY)'s ET_VEC optr case: `(t_float) func((double) a, (double) b)`; Pd's `min(x, y)` is
                // `x > y ? y : x` (x_vexp_fun.c:556).
                let r = match *f {
                    "abs" => d[0].abs(),
                    "min" => {
                        if d[0] > d[1] {
                            d[1]
                        } else {
                            d[0]
                        }
                    }
                    _ => {
                        if d[0] > d[1] {
                            d[0]
                        } else {
                            d[1]
                        }
                    }
                };
                return r as f32;
            }
        }
    }
    pd_scalar(e).map(|v| v.to_f32()).unwrap_or(0.0)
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

/// The float libm function libpd.a's `-ffast-math` build calls for Pd function `f` of a float element (the one-argument
/// `FUNC_EVAL_UNARY(..., (double), optr, 1)` functions gcc narrows: x_vexp_fun.o calls `<f>f` and libmvec
/// `_ZGVbN4v_<f>f`, never the double function, for a float operand; harness/evidence/pdsigexpr-cycle141/logs).
fn pd_vec_float_fn(f: &str) -> Option<&'static str> {
    Some(match f {
        "exp" => "expf",
        "log10" => "log10f",
        "ln" | "log" => "logf",
        "sin" => "sinf",
        "cos" => "cosf",
        "tan" => "tanf",
        "asin" => "asinf",
        "acos" => "acosf",
        "atan" => "atanf",
        "sinh" => "sinhf",
        "cosh" => "coshf",
        "tanh" => "tanhf",
        "asinh" => "asinhf",
        "acosh" => "acoshf",
        "atanh" => "atanhf",
        "cbrt" => "cbrtf",
        "erf" => "erff",
        "erfc" => "erfcf",
        "expm1" => "expm1f",
        "log1p" => "log1pf",
        _ => return None,
    })
}

/// The IEEE predicate of a comparison in libpd.a's expr~ vector loop (`cmpps`), `None` for another operator.
fn vec_cmp(op: BinOp) -> Option<P> {
    Some(match op {
        BinOp::Eq => P::OEQ,
        BinOp::Ne => P::UNE,
        BinOp::Lt => P::OLT,
        BinOp::Gt => P::OGT,
        BinOp::Le => P::OLE,
        BinOp::Ge => P::OGE,
        _ => return None,
    })
}

/// One value of a pd-mode expr~ subtree: a scalar (folded) or this sample's element of a vector.
#[derive(Clone, Copy)]
enum VV<'ctx> {
    S(expr::pdfold::PVal),
    V(FloatValue<'ctx>),
}

struct VEm<'a, 'ctx> {
    p: PEm<'a, 'ctx>,
    ins: &'a [FloatValue<'ctx>],
}

impl<'a, 'ctx> VEm<'a, 'ctx> {
    /// An operand of a vector operation: a scalar converted to `t_float` (`scalar = left.ex_int`), or the element.
    fn vf(&self, v: VV<'ctx>) -> PdV<'ctx> {
        let f32t = self.p.c.f32t();
        PdV::F(match v {
            VV::S(s) => f32t.const_float(s.to_f32() as f64),
            VV::V(x) => x,
        })
    }

    fn ev(&self, e: &Ex) -> VV<'ctx> {
        if !has_vec(e) {
            return VV::S(pd_scalar(e).unwrap_or(expr::pdfold::PVal::F(0.0)));
        }
        let p = &self.p;
        let out = |v: PdV<'ctx>| VV::V(p.to_f32(v));
        match e {
            Ex::Var { n, .. } => VV::V(self.ins[*n as usize - 1]),
            Ex::Num { .. } => unreachable!("a number has no vector"),
            Ex::Un { op, e: x, .. } => {
                let v = self.vf(self.ev(x));
                if *op == XUn::LNot {
                    // The vector loop's `!x` is `cmpeqps x, 0` (ordered: a NaN element gives 0; p141a_nan).
                    let PdV::F(x) = v else {
                        unreachable!("vf gives a float")
                    };
                    let z = cmp(p.c.b, P::OEQ, x, p.c.f32t().const_float(0.0));
                    return VV::V(sel01(p.c.b, p.c.f32t(), z));
                }
                out(p.un(*op, v))
            }
            Ex::Bin { op, l, r, .. } => {
                let (a, c) = (self.vf(self.ev(l)), self.vf(self.ev(r)));
                if let (Some(pr), PdV::F(x), PdV::F(y)) = (vec_cmp(*op), a, c) {
                    // The vector loop compares with `cmpps` (IEEE: ordered, `!=` unordered), not the scalar path's
                    // `ucomiss` without a parity check (p141a_nan).
                    return VV::V(sel01(p.c.b, p.c.f32t(), cmp(p.c.b, pr, x, y)));
                }
                out(p.bin(*op, a, c))
            }
            Ex::Call { f, args, .. } if *f == "if" => {
                // A vector condition (a scalar one was folded by pd_simplify): both branches, selected per element;
                // `if (*cp)` in the vector loop is `cmpneqps` (a NaN element is true; p141a_nan).
                let PdV::F(cv) = self.vf(self.ev(&args[0])) else {
                    unreachable!("vf gives a float")
                };
                let c = cmp(p.c.b, P::UNE, cv, p.c.f32t().const_float(0.0));
                let (x, y) = (self.vf(self.ev(&args[1])), self.vf(self.ev(&args[2])));
                VV::V(
                    p.c.b
                        .build_select(c, p.to_f32(x), p.to_f32(y), "pv_if")
                        .unwrap()
                        .into_float_value(),
                )
            }
            Ex::Call { f, args, .. } => {
                let vv: Vec<VV<'ctx>> = args.iter().map(|a| self.ev(a)).collect();
                let vs: Vec<PdV<'ctx>> = vv.iter().map(|v| self.vf(*v)).collect();
                if let Some(ff) = pd_vec_float_fn(f) {
                    // libpd.a's fast-math build narrows `(t_float) func((double) x)` to the float function for a
                    // float operand (`cbrtf`, x_vexp_fun.o; the vector loop's libmvec `_ZGVbN4v_cbrtf` body is
                    // not modelled: RESULTS.md).
                    let x = p.to_f32(vs[0]);
                    return VV::V(libm_call_f32(p.c.m, p.c.b, p.c.f32t(), ff, &[x]));
                }
                if let (true, PdV::F(x), Some(PdV::F(y))) =
                    (matches!(*f, "min" | "max"), vs[0], vs.get(1).copied())
                {
                    // The vector loops' `x > y ? y : x` / `x > y ? x : y` (fast-math `minps` / `maxps`): Pd's value,
                    // and for a NaN element: two vectors -> min y, max x; a vector and a scalar -> the scalar
                    // (p141a_nan o8 o9 o15 o16 o25-o28).
                    let left_s = matches!(vv[0], VV::S(_));
                    let right_s = matches!(vv[1], VV::S(_));
                    let (c, t, u) = match (*f, left_s, right_s) {
                        ("min", true, _) => (cmp(p.c.b, P::OLT, y, x), y, x),
                        ("min", _, _) => (cmp(p.c.b, P::OLT, x, y), x, y),
                        (_, true, _) => (cmp(p.c.b, P::OGT, y, x), y, x),
                        (_, _, true) => (cmp(p.c.b, P::OGT, x, y), x, y),
                        _ => (cmp(p.c.b, P::OLT, x, y), y, x),
                    };
                    return VV::V(
                        p.c.b
                            .build_select(c, t, u, "pv_mm")
                            .unwrap()
                            .into_float_value(),
                    );
                }
                out(p.call_vals(f, &vs))
            }
        }
    }
}

/// Cycle 141 (w1-pdsigexpr, D4 step 4b): one pd-mode `expr~` expression (simplified by [`pd_simplify`]) for this
/// sample, `ins[k]` the element of inlet k+1's vector (`$v(k+1)`); the `t_float` Pd's expr_perform stores.
pub(super) fn eval_pd_sig_expr<'ctx>(
    e: &Ex,
    ins: &[FloatValue<'ctx>],
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) -> FloatValue<'ctx> {
    let f32t = module.get_context().f32_type();
    if !has_vec(e) {
        return f32t.const_float(pd_top_scalar(e) as f64);
    }
    let em = VEm {
        p: PEm {
            c: CEm {
                m: module,
                b: builder,
                args: &[],
            },
            ff: false,
        },
        ins,
    };
    match em.ev(e) {
        VV::V(x) => x,
        VV::S(s) => f32t.const_float(s.to_f32() as f64),
    }
}

// ---- cycle 142 (w1-pdfexpr, D4 step 5): `fexpr~` in libpd / pdlang mode, vanilla Pd's x_vexp --------------------
//
// Pd 0.56-5's fexpr~ (pure-data f009fd8d; harness/evidence/pdfexpr-cycle142/RESULTS.md lists every rule with its source
// line and probe). `expr_perform` (x_vexp_if.c:496-548) evaluates, per sample i and then per expression j in box order,
// ONE scalar `ex_eval` (`res.ex_type = 0`: control expr's typing, an ET_INT or ET_FLT result stored as `t_float`) into
// `exp_tmpres[j][i]`; after the block it copies the inputs, then the results, into the previous-block buffers. `$xN`
// alone is `$xN[0]`, the current input sample (ET_XI0, x_vexp.c:1230-1240); `$yN` alone is `$yN[-1]`, expression N's
// previous output (ET_YOM1, x_vexp.c:1241-1265); `$xN[k]` / `$yN[k]` go through `eval_sigidx` / `cal_sigidx`
// (x_vexp.c:1668-1822): with an integer k in -64..0 (`$x`) or -64..-1 (`$y`) and Pd's 64-sample vector the value is
// the input / output k samples back, the current block's or the previous one's (zero at start), so a continuous ring
// of the last `depth` values is the same thing at every sample of every block. Here every history leaf `(kind, N, m)`
// (m samples back) becomes a `$f` argument of control expr's emitter ([`PEm`]): the ring words are loaded at the
// sample's start, the expressions computed, then the inputs and results pushed into the rings. A one-argument
// transcendental function of a float argument calls the FLOAT libm function (x_vexp_fun.o's ET_FLT path, `cbrtf`;
// harness/evidence/pdsigexpr-cycle141/logs/x_vexp_fun-calls.txt). Refused by name: control inlets, message
// connections, a non-constant / fractional / out-of-range index, `$yN` above the expression count.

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
pub(super) const FEXPR_VSIZE: i64 = 64;

/// Cycle 142: a pd-mode `fexpr~` box as this lowering builds it.
#[derive(Clone, Debug)]
pub(crate) struct FexprBox {
    /// The expressions in box order, every history leaf replaced by `$f(L+1)`, `L` its index in `leaves`.
    pub(super) exprs: Vec<Ex>,
    /// The distinct history leaves: (`X` | `Y`, N >= 1, m = samples back: `$x` 0..=64, `$y` 1..=64).
    pub(super) leaves: Vec<(VarKind, u32, u32)>,
    /// The box's inlets: its largest `$xN`, at least one.
    pub(super) inlets: usize,
    /// Words per ring: the largest m the box reads (0: no ring).
    pub(super) depth: usize,
    /// The inlets (1-based) read with m >= 1, in ring order.
    pub(super) xr: Vec<u32>,
    /// The expressions (1-based) read as `$y`, in ring order after `xr`.
    pub(super) yr: Vec<u32>,
    /// Cycle 144: inlet 1 ends typed by a bare `$y` (Pd's ET_YO, [`expr::ExprBox::inlet1_y`]) and the box reads
    /// `$x1` back: Pd never saves inlet 1's block, so a `$x1[-m]` before the block start reads 0. The slot then
    /// has one more word after the rings, the sample's position in Pd's 64-sample block (i32, 0..63).
    pub(super) x1_zero: bool,
}

impl FexprBox {
    /// The words of the box's state slot: 0 = the ring position (i32, 0..depth-1), then each ring's `depth` f32s,
    /// then (cycle 144, [`FexprBox::x1_zero`]) the block position.
    pub(super) fn words(&self) -> usize {
        1 + self.depth * (self.xr.len() + self.yr.len()) + self.x1_zero as usize
    }

    fn ring(&self, kind: VarKind, n: u32) -> usize {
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

/// Cycle 142: the checks of every pd-mode `fexpr~` box before any lowering ([`check_sig_expr_boxes`]'s for `expr~`).
fn check_pd_fexpr_boxes(patch: &Patch) -> Result<(), String> {
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name == "fexpr~")
    {
        let b = pd_fexpr_box(n)?;
        for e in &patch.edges {
            if e.dst_node == n.index && e.dst_inlet >= b.inlets {
                return Err(format!(
                    "`fexpr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s) (its largest \
                     `$x` index)",
                    n.index, e.dst_inlet, e.src_node, b.inlets
                ));
            }
            if e.src_node == n.index && e.src_outlet >= b.exprs.len() {
                return Err(format!(
                    "`fexpr~` (node {}) outlet {} is connected (to node {}): the box has {} expression(s), one \
                     outlet each",
                    n.index,
                    e.src_outlet,
                    e.dst_node,
                    b.exprs.len()
                ));
            }
            if e.dst_node == n.index && is_message_source(patch, e.src_node) {
                return Err(format!(
                    "`fexpr~` (node {}): a message connection into inlet {} (from node {}): {}",
                    n.index, e.dst_inlet, e.src_node, FEXPR_PD_MESSAGE_REFUSAL
                ));
            }
        }
    }
    Ok(())
}

/// Cycle 142: resolve the value on pd-mode `fexpr~` node `src`'s outlet `outlet` (every outlet's [`Signal::Fexpr`]
/// carries the whole box: one evaluation per sample computes all of them).
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_pd_fexpr(
    patch: &Patch,
    src: &pdparse::Node,
    outlet: usize,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, String> {
    let b = pd_fexpr_box(src)?;
    if outlet >= b.exprs.len() {
        return Err(format!(
            "`fexpr~` (node {}) outlet {} is connected: the box has {} expression(s), one outlet each",
            src.index,
            outlet,
            b.exprs.len()
        ));
    }
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && e.dst_inlet >= b.inlets)
    {
        return Err(format!(
            "`fexpr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s)",
            src.index, e.dst_inlet, e.src_node, b.inlets
        ));
    }
    let mut ins = Vec::with_capacity(b.inlets);
    for i in 0..b.inlets {
        let connected = patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == i);
        ins.push(if connected {
            resolve_signal(
                patch,
                src.index,
                i,
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        } else {
            // An unconnected signal inlet reads Pd's zero vector.
            Signal::Sig(zero_inlet_key(src.index), 0.0)
        });
    }
    let slot = match lops_order.iter().position(|(ni, _, _)| *ni == src.index) {
        Some(i) => i,
        None => {
            lops_order.push((src.index, 0.0, FilterKind::PdFexpr));
            lops_order.len() - 1
        }
    };
    let key = if outlet == 0 {
        src.index
    } else {
        sigexpr_out_key(src.index, outlet)
    };
    Ok(Signal::Fexpr(
        key,
        src.index,
        slot,
        outlet,
        Box::new(b),
        ins,
    ))
}

/// Cycle 142: one sample of a pd-mode `fexpr~` whose state slot is `base` ([`FexprBox::words`]), `ins[k]` inlet k+1's
/// sample: every expression's `t_float` in box order; the rings take this sample's inputs and outputs.
pub(super) fn eval_pd_fexpr<'ctx>(
    b: &FexprBox,
    base: PointerValue<'ctx>,
    ins: &[FloatValue<'ctx>],
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) -> Vec<FloatValue<'ctx>> {
    let c = module.get_context();
    let (f32t, i32t) = (c.f32_type(), c.i32_type());
    let d = b.depth as u64;
    let pos = (d > 0).then(|| {
        builder
            .build_load(i32t, base, "fx_pos")
            .unwrap()
            .into_int_value()
    });
    let word = |r: usize, at: IntValue<'ctx>| -> PointerValue<'ctx> {
        let off = builder
            .build_int_add(at, i32t.const_int(1 + r as u64 * d, false), "fx_off")
            .unwrap();
        unsafe {
            builder
                .build_in_bounds_gep(i32t, base, &[off], "fx_w")
                .unwrap()
        }
    };
    let mut args = Vec::with_capacity(b.leaves.len());
    // Cycle 144 ([`FexprBox::x1_zero`]): the sample's position in Pd's 64-sample block, after the rings.
    let bw = b.x1_zero.then(|| {
        let at = 1 + b.depth * (b.xr.len() + b.yr.len());
        let p = unsafe {
            builder
                .build_in_bounds_gep(i32t, base, &[i32t.const_int(at as u64, false)], "fx_bw")
                .unwrap()
        };
        let v = builder
            .build_load(i32t, p, "fx_blk")
            .unwrap()
            .into_int_value();
        (p, v)
    });
    for &(k, n, m) in &b.leaves {
        if k == VarKind::X && m == 0 {
            args.push(ins[n as usize - 1]);
            continue;
        }
        let p = pos.expect("a ring leaf has a ring");
        // (pos - m) mod depth: the value m samples back (pos is where this sample's value goes).
        let raw = builder
            .build_int_sub(p, i32t.const_int(m as u64, false), "fx_raw")
            .unwrap();
        let neg = builder
            .build_int_compare(IntPredicate::SLT, raw, i32t.const_zero(), "fx_neg")
            .unwrap();
        let wr = builder
            .build_int_add(raw, i32t.const_int(d, false), "fx_wr")
            .unwrap();
        let at = builder
            .build_select(neg, wr, raw, "fx_at")
            .unwrap()
            .into_int_value();
        let h = builder
            .build_load(f32t, word(b.ring(k, n), at), "fx_h")
            .unwrap()
            .into_float_value();
        args.push(match bw {
            // Pd's inlet 1 typed ET_YO: m samples back before the block start reads the never-written,
            // calloc'ed buffer (+0.0); inside the block the true input (cal_sigidx, x_vexp.c:1787-1819).
            Some((_, blk)) if k == VarKind::X && n == 1 => {
                let inb = builder
                    .build_int_compare(
                        IntPredicate::UGE,
                        blk,
                        i32t.const_int(m as u64, false),
                        "fx_inb",
                    )
                    .unwrap();
                builder
                    .build_select(inb, h, f32t.const_zero(), "fx_h0")
                    .unwrap()
                    .into_float_value()
            }
            _ => h,
        });
    }
    let em = PEm {
        c: CEm {
            m: module,
            b: builder,
            args: &args,
        },
        ff: true,
    };
    let outs: Vec<FloatValue<'ctx>> = b
        .exprs
        .iter()
        .map(|e| {
            let v = em.ev(e);
            em.to_f32(v)
        })
        .collect();
    if let Some(p) = pos {
        // expr_perform: the inputs, then the results, into the previous-block buffers.
        for (r, &n) in b.xr.iter().enumerate() {
            builder
                .build_store(word(r, p), ins[n as usize - 1])
                .unwrap();
        }
        for (r, &j) in b.yr.iter().enumerate() {
            builder
                .build_store(word(b.xr.len() + r, p), outs[j as usize - 1])
                .unwrap();
        }
        let nx = builder
            .build_int_add(p, i32t.const_int(1, false), "fx_nx")
            .unwrap();
        let wrap = builder
            .build_int_compare(IntPredicate::EQ, nx, i32t.const_int(d, false), "fx_wrap")
            .unwrap();
        let np = builder
            .build_select(wrap, i32t.const_zero(), nx, "fx_np")
            .unwrap();
        builder.build_store(base, np).unwrap();
    }
    if let Some((p, blk)) = bw {
        let nx = builder
            .build_int_add(blk, i32t.const_int(1, false), "fx_bnx")
            .unwrap();
        let wrap = builder
            .build_int_compare(
                IntPredicate::EQ,
                nx,
                i32t.const_int(FEXPR_VSIZE as u64, false),
                "fx_bwrap",
            )
            .unwrap();
        let np = builder
            .build_select(wrap, i32t.const_zero(), nx, "fx_bnp")
            .unwrap();
        builder.build_store(p, np).unwrap();
    }
    outs
}
