//! `expr~` in hvcc mode, lowered with hvcc's semantics through pdlang's own
//! expr parser (`pdlang_front::expr`, [`Profile::HvccSignal`]) and IR emitter (never hvcc's expr compiler).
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
//! The libm functions are `nobuiltin` calls to the target's libm (`libm_call_f32`), the exact ones LLVM
//! intrinsics (`fabs`, `sqrt`, `floor`, `ceil`, `rint`, `round`, `trunc`, `copysign`, `minnum` / `maxnum` = `fminf` /
//! `fmaxf`, the last two libm's compares and selects on the Cortex-M4F: `build_hv_fminmax`); no fast-math flag. C's float -> int conversion `(int) x` of an operand outside the int range (UB in
//! C) is given the x86 `cvttss2si` value INT_MIN (what hvcc's native build computes), never LLVM poison.
//!
//! libpd / pdlang mode: vanilla Pd's x_vexp semantics ([`eval_pd_sig_expr`],
//! the section at the end of this file). A message-fed inlet is its Pd scalar, a `sig~` in front of it, a `$f` read
//! only as a vector operator's operand a `$v` ([`pd_sig_expr_inlets`], `sigexpr/inlets.rs`, before the checks), and
//! every other `$f` / `$i` the `sig~`'s value read as a scalar; `$f1` / `$i1`, a signal into a `$f` / `$i` inlet and
//! a message other than a float are refused by name.

use super::memo::*;
use super::pdparse;
use super::{
    build_fp_binop_intrinsic, build_hv_fminmax, libm_call_f32, resolve_signal, unary_f32, Builder,
    ExprSem, FilterKind, FloatValue, IntPredicate, IntValue, Linkage, Module, Patch, PointerValue,
    SendRecvPlan, Signal,
};
use inkwell::FloatPredicate as P;
use pdlang_front::compat::ExprDialect;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
pub(crate) use pdlang_front::expr::boxes::*;
use pdlang_front::expr::cfold::{self, CTy};
#[cfg(test)]
use pdlang_front::expr::Profile;
use pdlang_front::expr::{self, BinOp, Ex, Lit, UnOp as XUn, VarKind};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "sigexpr_tests.rs"]
mod sigexpr_tests;

#[cfg(test)]
#[path = "sigexpr_pd_tests.rs"]
mod sigexpr_pd_tests;

#[cfg(test)]
#[path = "fexpr_pd_tests.rs"]
mod fexpr_pd_tests;

#[cfg(test)]
#[path = "fexpr_pd_yo_tests.rs"]
mod fexpr_pd_yo_tests;

#[cfg(test)]
#[path = "fxidx_tests.rs"]
mod fxidx_tests;

#[cfg(test)]
mod ctl_expr_emit_tests;

#[cfg(test)]
mod fxmeth_tests;

mod inlets;
pub(super) use inlets::pd_sig_expr_inlets;
/// The refusal of a message connection into an `expr~` inlet (hvcc mode).
pub(crate) const EXPR_SIG_MESSAGE_REFUSAL: &str = "hvcc's expr~ has no message inlet (every `$v` / `$f` inlet is a signal \
     buffer; hvcc's C generator fails: SignalExpr has no get_C_onMessage); feed the value through `sig~`";

/// Whether node `src`'s outlets carry messages (a message box or atom, a control object, or a `~` object whose
/// outlet is a control outlet), not a signal.
fn is_message_source(patch: &Patch, src: usize) -> bool {
    match patch.node(NodeId::from_untyped(src)) {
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
pub(crate) fn check_sig_expr_boxes(patch: &Patch) -> Result<(), Diag> {
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name == "expr~")
    {
        let pd = patch.compat.rules().expr_dialect() == ExprDialect::PdVexp;
        let b = if pd {
            pd_sig_expr_box(n)?
        } else {
            sig_expr_box(n)?
        };
        // The pd modes' `$f` / `$i` inlets (0-based): each takes only the `sig~` `pd_sig_expr_inlets` put in front
        // of it for its float messages.
        let ctl = if pd { pd_ctl_inlets(&b) } else { Vec::new() };
        for e in &patch.edges {
            if e.dst_node == n.index
                && ctl.contains(&e.dst_inlet)
                && !patch.tabosc_scalar_sigs.contains(&e.src_node)
            {
                return Err(diag!(
                    "`expr~` (node {}): inlet {} (from node {}): {}",
                    n.index,
                    e.dst_inlet,
                    e.src_node,
                    EXPR_SIG_PD_CONTROL_INLET
                )
                .at_node(n.index, "expr~")
                .code(Code::NoMethod));
            }
            if e.dst_node == n.index && e.dst_inlet >= InletIdx::new(b.inlets) {
                return Err(diag!(
                    "`expr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s) (its largest \
                     variable index)",
                    n.index, e.dst_inlet, e.src_node, b.inlets
                ).at_node(n.index, "expr~"));
            }
            if e.src_node == n.index && e.src_outlet >= OutletIdx::new(b.exprs.len()) {
                return Err(diag!(
                    "`expr~` (node {}) outlet {} is connected (to node {}): the box has {} expression(s), one outlet \
                     each",
                    n.index,
                    e.src_outlet,
                    e.dst_node,
                    b.exprs.len()
                ).at_node(n.index, "expr~"));
            }
            if e.dst_node == n.index && is_message_source(patch, e.src_node.untyped()) {
                return Err(diag!(
                    "`expr~` (node {}): a message connection into inlet {} (from node {}): {}",
                    n.index,
                    e.dst_inlet,
                    e.src_node,
                    if pd {
                        EXPR_SIG_PD_MESSAGE_REFUSAL
                    } else {
                        EXPR_SIG_MESSAGE_REFUSAL
                    }
                )
                .at_node(n.index, "expr~"));
            }
        }
    }
    // The pd modes' fexpr~ boxes (hvcc mode keeps today's refusal of the class).
    if patch.compat.rules().expr_dialect() == ExprDialect::PdVexp {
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
    outlet: OutletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let pd = patch.compat.rules().expr_dialect() == ExprDialect::PdVexp;
    let b = if pd {
        pd_sig_expr_box(src)?
    } else {
        sig_expr_box(src)?
    };
    if outlet >= OutletIdx::new(b.exprs.len()) {
        return Err(diag!(
            "`expr~` (node {}) outlet {} is connected: the box has {} expression(s), one outlet each",
            src.index,
            outlet,
            b.exprs.len()
        ).at_node(src.index, "expr~"));
    }
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.dst_node == src.index && e.dst_inlet >= InletIdx::new(b.inlets))
    {
        return Err(diag!(
            "`expr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s)",
            src.index,
            e.dst_inlet,
            e.src_node,
            b.inlets
        )
        .at_node(src.index, "expr~"));
    }
    let mut ins = Vec::with_capacity(b.inlets);
    for i in 0..b.inlets {
        let connected = patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(i));
        ins.push(if connected {
            resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(i),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        } else {
            // hvcc wires the zero buffer into an unconnected signal inlet (Pd: a zero vector, or the main inlet's
            // scalar 0 when no float was sent).
            Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
        });
    }
    let key = if outlet == OutletIdx::new(0) {
        node_key(src.index.untyped())
    } else {
        sigexpr_out_key(src.index.untyped(), outlet)
    };
    if pd {
        let e = pd_simplify(&b.exprs[outlet.index()]).map_err(|e| {
            let mut d =
                diag!("`expr~` (node {}): {}", src.index, e.render()).at_node(src.index, "expr~");
            d.expr_at = e.loc();
            d
        })?;
        return Ok(Signal::Expr(key, Box::new(e), ins, ExprSem::Pd));
    }
    Ok(Signal::Expr(
        key,
        Box::new(b.exprs[outlet.index()].clone()),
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

/// The factorial `x` (`(int) x`; <= 1 -> 1, > 34 -> inf) read from the private table `name`.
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
                "min" => build_hv_fminmax(module, builder, f32t, false, x, v[1], "xexpr2"),
                "max" => build_hv_fminmax(module, builder, f32t, true, x, v[1], "xexpr2"),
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

// ---- a control `expr` on the run-time control queue -------------------------------
//
// hvcc's control `expr` is ONE C++ expression with C's typing (`pdlang_front::expr::cfold`, its module doc): ints, floats and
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

/// One hvcc control expression on the run-time control queue, `args[k]` the f32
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

// ---- a pd-mode control `expr` on the run-time control queue -----------------
//
// Vanilla Pd's x_vexp semantics (`pdlang_front::expr::pdfold`, its module doc): a value is a `long` (i64) or a `t_float`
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
    /// fexpr~: a one-argument transcendental function of a FLOAT argument calls the float libm function
    /// ([`pd_vec_float_fn`]), as x_vexp_fun.o's `FUNC_EVAL_UNARY` ET_FLT path does; `false` keeps control expr's
    /// double path.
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
        if super::queue_gen::single_precision() {
            if let Some(v) = self.call_vals_single(f, vs) {
                return v;
            }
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

    /// `-fprecision=single`: [`Self::call_vals`]'s `(double)` functions in binary32, `func((float) x ...)` with the
    /// float libm function (`powf`, `floorf`, ...; `nobuiltin`), a `long` argument converted to float; `min` / `max`
    /// of a float compare in float. `None` where the double path computes no double value maths (`int`, `float`,
    /// `fact`, `isinf` .., `abs`) or the result is an integer (`abs`, `min`, `max` of two longs: integer arithmetic,
    /// unchanged).
    fn call_vals_single(&self, f: &str, vs: &[PdV<'ctx>]) -> Option<PdV<'ctx>> {
        let (b, m, i32t, f32t) = (self.c.b, self.c.m, self.c.i32t(), self.c.f32t());
        let x = || self.to_f32(vs[0]);
        let y = || self.to_f32(vs[1]);
        let libf = |name: &str, args: &[FloatValue<'ctx>]| {
            PdV::F(libm_call_f32(m, b, f32t, &format!("{name}f"), args))
        };
        Some(match f {
            "isinf" | "isnan" | "finite" | "int" | "float" | "fact" | "abs" => return None,
            "min" | "max" => {
                if matches!((vs[0], vs[1]), (PdV::I(_), PdV::I(_))) {
                    return None;
                }
                let (x, y) = (x(), y());
                let gt = cmp(b, P::OGT, x, y);
                let (t, u) = if f == "min" { (y, x) } else { (x, y) };
                PdV::F(
                    b.build_select(gt, t, u, "pe_mm")
                        .unwrap()
                        .into_float_value(),
                )
            }
            "imodf" => PdV::F(self.c.intr("llvm.trunc.f32", f32t, &[x()])),
            "modf" => {
                let x = x();
                let t = self.c.intr("llvm.trunc.f32", f32t, &[x]);
                let fr = b.build_float_sub(x, t, "pe_fr").unwrap();
                let ax = self.c.intr("llvm.fabs.f32", f32t, &[x]);
                let inf = cmp(b, P::OEQ, ax, f32t.const_float(f64::INFINITY));
                let fr = b
                    .build_select(inf, f32t.const_float(0.0), fr, "pe_fri")
                    .unwrap()
                    .into_float_value();
                PdV::F(self.c.intr("llvm.copysign.f32", f32t, &[fr, x]))
            }
            "ldexp" => {
                let func = m.get_function("ldexpf").unwrap_or_else(|| {
                    let t = f32t.fn_type(&[f32t.into(), i32t.into()], false);
                    m.add_function("ldexpf", t, Some(Linkage::External))
                });
                let ei = self.ci(vs[1]);
                let call = b
                    .build_call(func, &[x().into(), ei.into()], "ldexpf")
                    .unwrap();
                let nb = m.get_context().create_enum_attribute(
                    inkwell::attributes::Attribute::get_named_enum_kind_id("nobuiltin"),
                    0,
                );
                call.add_attribute(inkwell::attributes::AttributeLoc::Function, nb);
                PdV::F(
                    call.try_as_basic_value()
                        .basic()
                        .unwrap()
                        .into_float_value(),
                )
            }
            "atan2" | "copysign" | "fmod" | "pow" | "remainder" => libf(f, &[x(), y()]),
            "ln" => libf("log", &[x()]),
            other => libf(other, &[x()]),
        })
    }
}

/// One pd-mode control expression on the run-time control queue, `args[k]` the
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

// ---- `expr~` in libpd / pdlang mode, vanilla Pd's x_vexp ------------------
//
// Pd 0.56-5's expr~ (pure-data f009fd8d, x_vexp.c / x_vexp_fun.c / x_vexp_if.c). `ex_eval` evaluates the tree once
// per block into temporaries whose type starts as 0 (x_vexp.c:1118), so a subtree with no `$v` is a SCALAR: it is
// evaluated exactly as a control `expr` (`pdfold`: a `long` or a `t_float`): a constant this module folds at plan time,
// or, when it reads a `$f` / `$i` (the float last sent to that inlet, x_vexp.c:1160-1188), the pd-mode control
// expression emitter's value over the inlets' `sig~` samples ([`PEm`]). A subtree with a `$v` (ET_VI) is a VECTOR of
// `t_float`: every operator / function with a vector operand works element by element in float, its scalar operand
// first converted to `t_float` (`scalar = right.ex_int`, x_vexp.c:944; FUNC_EVAL's `scalar = right->ex_int`), an
// int-converting operator `(int)` of each float (x_vexp.c:1360), a comparison / `!` 0 or 1 stored as a float. An
// `if` with a scalar condition takes one branch, with its type (x_vexp_fun.c:1295-1310): a constant one folded here
// before lowering ([`pd_simplify`]), a `$f` / `$i` one selected by control expr's truth of it (a branch whose type
// would matter is refused, `boxes::pd_check_folds`); a vector condition evaluates both branches and selects per element (x_vexp_fun.c:1113-1290).
// At the top (optr = the output vector), a scalar value is broadcast as a `t_float`; a function that keeps an int
// for int arguments (`abs`, `min`, `max`) stores `(t_float) func(...)` there, not `(int) func(...)` (FUNC_EVAL's
// ET_VEC optr case). Outputs: each expression into its own buffer, copied out after all are computed when the box
// has several (expr_perform, x_vexp_if.c:459-479): no input is overwritten before it is read.

/// The refusal of a message connection into an `expr~` inlet in libpd / pdlang mode.
pub(crate) const EXPR_SIG_PD_MESSAGE_REFUSAL: &str =
    "a message into an `expr~` inlet is not built in libpd / pdlang mode \
     (vanilla Pd turns a float into a `$v` inlet's scalar signal); feed the value through `sig~`";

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

/// The float libm function libpd.a's `-ffast-math` build calls for Pd function `f` of a float element (the one-argument
/// `FUNC_EVAL_UNARY(..., (double), optr, 1)` functions gcc narrows: x_vexp_fun.o calls `<f>f` and libmvec
/// `_ZGVbN4v_<f>f`, never the double function, for a float operand).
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

/// One value of a pd-mode expr~ subtree: a constant scalar (folded), a scalar that reads a `$f` / `$i` inlet (control
/// `expr`'s value, one per block), or this sample's element of a vector.
#[derive(Clone, Copy)]
enum VV<'ctx> {
    S(expr::pdfold::PVal),
    R(PdV<'ctx>),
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
            VV::R(r) => self.p.to_f32(r),
            VV::V(x) => x,
        })
    }

    fn ev(&self, e: &Ex) -> VV<'ctx> {
        if !has_vec(e) {
            if has_ctl(e) {
                // Control `expr`'s value of the `$f` / `$i` floats (`args` = this sample of each inlet's `sig~`, the
                // float last sent: one value per block, as Pd's ex_eval computes it once per block).
                return VV::R(self.p.ev(e));
            }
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
                // A vector condition: both branches, selected per element; `if (*cp)` in the vector loop is
                // `cmpneqps` (a NaN element is true; p141a_nan). A `$f` / `$i` condition (a constant one was folded
                // by pd_simplify) is ex_if's scalar test, one branch for the block: both computed, the one it picks
                // selected (`boxes::pd_check_folds` keeps a scalar branch beside a vector one where its value is
                // converted to `t_float`, as the select does).
                let c = match self.ev(&args[0]) {
                    VV::R(r) => p.truth(r),
                    cv => {
                        let PdV::F(cv) = self.vf(cv) else {
                            unreachable!("vf gives a float")
                        };
                        cmp(p.c.b, P::UNE, cv, p.c.f32t().const_float(0.0))
                    }
                };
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
                    // not modelled).
                    let x = p.to_f32(vs[0]);
                    return VV::V(libm_call_f32(p.c.m, p.c.b, p.c.f32t(), ff, &[x]));
                }
                if let (true, PdV::F(x), Some(PdV::F(y))) =
                    (matches!(*f, "min" | "max"), vs[0], vs.get(1).copied())
                {
                    // The vector loops' `x > y ? y : x` / `x > y ? x : y` (fast-math `minps` / `maxps`): Pd's value,
                    // and for a NaN element: two vectors -> min y, max x; a vector and a scalar -> the scalar
                    // (p141a_nan o8 o9 o15 o16 o25-o28).
                    let left_s = !matches!(vv[0], VV::V(_));
                    let right_s = !matches!(vv[1], VV::V(_));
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

/// One pd-mode `expr~` expression (simplified by [`pd_simplify`]) for this
/// sample, `ins[k]` the element of inlet k+1's vector (`$v(k+1)`); the `t_float` Pd's expr_perform stores.
pub(super) fn eval_pd_sig_expr<'ctx>(
    e: &Ex,
    ins: &[FloatValue<'ctx>],
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) -> FloatValue<'ctx> {
    let f32t = module.get_context().f32_type();
    if !has_vec(e) && !has_ctl(e) {
        return f32t.const_float(pd_top_scalar(e) as f64);
    }
    let em = VEm {
        p: PEm {
            c: CEm {
                m: module,
                b: builder,
                args: ins,
            },
            ff: false,
        },
        ins,
    };
    if !has_vec(e) {
        return pd_top_ctl_scalar(&em.p, e);
    }
    match em.ev(e) {
        VV::V(x) => x,
        VV::S(s) => f32t.const_float(s.to_f32() as f64),
        VV::R(r) => em.p.to_f32(r),
    }
}

/// [`pd_top_scalar`] of an expression that reads a `$f` / `$i`: control `expr`'s value as a `t_float`, but `abs` /
/// `min` / `max` of ints at the top store `(t_float) func((double) ...)` (FUNC_EVAL's ET_VEC optr case).
fn pd_top_ctl_scalar<'ctx>(p: &PEm<'_, 'ctx>, e: &Ex) -> FloatValue<'ctx> {
    if let Ex::Call { f, args, .. } = e {
        if matches!(*f, "abs" | "min" | "max") {
            let vs: Vec<PdV<'ctx>> = args.iter().map(|a| p.ev(a)).collect();
            if vs.iter().all(|v| matches!(v, PdV::I(_))) {
                let (b, f32t) = (p.c.b, p.c.f32t());
                let d: Vec<FloatValue<'ctx>> = vs.iter().map(|v| p.to_f64(*v)).collect();
                let r = match *f {
                    "abs" => {
                        let neg = b.build_float_neg(d[0], "pt_neg").unwrap();
                        let lt = cmp(b, P::OLT, d[0], p.c.f64t().const_float(0.0));
                        b.build_select(lt, neg, d[0], "pt_abs").unwrap()
                    }
                    // Pd's `min(x, y)` is `x > y ? y : x`, `max` `x > y ? x : y` (x_vexp_fun.c:556).
                    "min" => {
                        let gt = cmp(b, P::OGT, d[0], d[1]);
                        b.build_select(gt, d[1], d[0], "pt_min").unwrap()
                    }
                    _ => {
                        let gt = cmp(b, P::OGT, d[0], d[1]);
                        b.build_select(gt, d[0], d[1], "pt_max").unwrap()
                    }
                };
                return b
                    .build_float_trunc(r.into_float_value(), f32t, "pt_f")
                    .unwrap();
            }
        }
    }
    p.to_f32(p.ev(e))
}

// ---- `fexpr~` in libpd / pdlang mode, vanilla Pd's x_vexp --------------------
//
// Pd 0.56-5's fexpr~ (pure-data f009fd8d). `expr_perform` (x_vexp_if.c:496-548) evaluates, per sample i and then per expression j in box order,
// ONE scalar `ex_eval` (`res.ex_type = 0`: control expr's typing, an ET_INT or ET_FLT result stored as `t_float`) into
// `exp_tmpres[j][i]`; after the block it copies the inputs, then the results, into the previous-block buffers. `$xN`
// alone is `$xN[0]`, the current input sample (ET_XI0, x_vexp.c:1230-1240); `$yN` alone is `$yN[-1]`, expression N's
// previous output (ET_YOM1, x_vexp.c:1241-1265); `$xN[k]` / `$yN[k]` go through `eval_sigidx` / `cal_sigidx`
// (x_vexp.c:1668-1822): with an integer k in -64..0 (`$x`) or -64..-1 (`$y`) and Pd's 64-sample vector the value is
// the input / output k samples back, the current block's or the previous one's (zero at start), so a continuous ring
// of the last `depth` values is the same thing at every sample of every block. Here every history leaf `(kind, N, m)`
// (m samples back) becomes a `$f` argument of control expr's emitter ([`PEm`]): the ring words are loaded at the
// sample's start, the expressions computed, then the inputs and results pushed into the rings. A one-argument
// transcendental function of a float argument calls the FLOAT libm function (x_vexp_fun.o's ET_FLT path; `cbrtf`). A float into an inlet that takes no
// signal is that inlet's value (a `sig~` in front of it, `sigexpr/inlets.rs`), and a `$f` / `$i` reads it
// (`expr::boxes::pd_fexpr_box`). A message box of one constant `stop`, `start`, `clear [x# | y#]` or `set ...`
// message into the left inlet ([`fexpr_meth_box`]) is Pd's method: the control crate turns it into carriers past the
// box's inlets (its `desugar::pd_sigmeth_inlets`), which [`eval_pd_fexpr`] reads ([`FxMeth`]). Refused by name: a
// `$f` / `$i` inlet that takes a signal, or whose number the box also reads as `$x` / `$y`, a method Pd only posts
// about (`expr::boxes::FEXPR_PD_METHOD_REFUSAL`), every other message connection, an out-of-range index, `$yN` above
// the expression count.
/// The checks of every pd-mode `fexpr~` box before any lowering ([`check_sig_expr_boxes`]'s for `expr~`).
fn check_pd_fexpr_boxes(patch: &Patch) -> Result<(), Diag> {
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name == "fexpr~")
    {
        let b = pd_fexpr_box(n)?;
        let ctl = pd_fexpr_control_inlets(n);
        // A lowered method into the left inlet, or the carrier it becomes, is no message connection; a method Pd only
        // posts about is refused by its own text.
        let lowered = |e: &pdparse::Edge| {
            super::resolve::sigmeth_edge(patch, e)
                || (e.dst_inlet == InletIdx::new(0)
                    && patch.node(e.src_node).is_some_and(|m| fexpr_meth_box(m, n)))
        };
        for e in patch.edges.iter().filter(|e| !lowered(e)) {
            if e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) {
                if let Some(Err(why)) = patch.node(e.src_node).and_then(|m| pd_fexpr_meth(m, n)) {
                    return Err(diag!(
                        "`fexpr~` (node {}): a message connection into inlet 0 (from node {}): {}",
                        n.index,
                        e.src_node,
                        why
                    )
                    .at_node(n.index, "fexpr~"));
                }
            }
            // A `$f` / `$i` inlet takes floats only: what reaches it is the `sig~` the inlet rewrite inserted
            // (`sigexpr/inlets.rs`); any other signal is refused (Pd does not connect a signal to its float inlet).
            if e.dst_node == n.index
                && ctl.contains(&(e.dst_inlet.index() as u32 + 1))
                && !is_message_source(patch, e.src_node.untyped())
                && !patch.tabosc_scalar_sigs.contains(&e.src_node)
            {
                return Err(diag!(
                    "`fexpr~` (node {}): a signal connection into inlet {} (from node {}): {}",
                    n.index,
                    e.dst_inlet,
                    e.src_node,
                    FEXPR_PD_CONTROL_INLET
                )
                .at_node(n.index, "fexpr~")
                .code(Code::NoMethod));
            }
            if e.dst_node == n.index && e.dst_inlet >= InletIdx::new(b.inlets) {
                return Err(diag!(
                    "`fexpr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s) (its largest \
                     `$x` index)",
                    n.index, e.dst_inlet, e.src_node, b.inlets
                ).at_node(n.index, "fexpr~"));
            }
            if e.src_node == n.index && e.src_outlet >= OutletIdx::new(b.exprs.len()) {
                return Err(diag!(
                    "`fexpr~` (node {}) outlet {} is connected (to node {}): the box has {} expression(s), one \
                     outlet each",
                    n.index,
                    e.src_outlet,
                    e.dst_node,
                    b.exprs.len()
                ).at_node(n.index, "fexpr~"));
            }
            if e.dst_node == n.index && is_message_source(patch, e.src_node.untyped()) {
                return Err(diag!(
                    "`fexpr~` (node {}): a message connection into inlet {} (from node {}): {}",
                    n.index,
                    e.dst_inlet,
                    e.src_node,
                    FEXPR_PD_MESSAGE_REFUSAL
                )
                .at_node(n.index, "fexpr~"));
            }
        }
        if b.has_run() {
            pdlang_control::control::warn::emit(fexpr_run_time_index_warning(n.index.untyped()));
        }
    }
    Ok(())
}

/// The warning of a pd-mode `fexpr~` (node `ni`) with a history index computed at every sample.
pub(super) fn fexpr_run_time_index_warning(ni: usize) -> pdlang_control::control::warn::Warning {
    pdlang_control::control::warn::Warning::new(
        pdlang_control::control::warn::FEXPR_RUN_TIME_INDEX,
        Some(NodeId::from_untyped(ni)),
        format!(
            "`fexpr~` (node {}): a history index computed at every sample reads the samples vanilla Pd reads, but \
             when it leaves the history Pd keeps (an `$x` index above 0, a `$y` index of 0 or above, or one before \
             the previous 64-sample block) Pd posts to its console once and pdlang posts nothing",
            ni
        ),
    )
    .about("fexpr~")
}

/// Resolve the value on pd-mode `fexpr~` node `src`'s outlet `outlet` (every outlet's [`Signal::Fexpr`]
/// carries the whole box: one evaluation per sample computes all of them).
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_pd_fexpr(
    patch: &Patch,
    src: &pdparse::Node,
    outlet: OutletIdx,
    oscs_order: &mut Vec<(usize, f64)>,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    noises_order: &mut Vec<usize>,
    srp: &SendRecvPlan,
) -> Result<Signal, Diag> {
    let b = pd_fexpr_box(src)?;
    if outlet >= OutletIdx::new(b.exprs.len()) {
        return Err(diag!(
            "`fexpr~` (node {}) outlet {} is connected: the box has {} expression(s), one outlet each",
            src.index,
            outlet,
            b.exprs.len()
        ).at_node(src.index, "fexpr~"));
    }
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == src.index
            && e.dst_inlet >= InletIdx::new(b.inlets)
            && !super::resolve::sigmeth_edge(patch, e)
    }) {
        return Err(diag!(
            "`fexpr~` (node {}) inlet {} is connected (from node {}): the box has {} inlet(s)",
            src.index,
            e.dst_inlet,
            e.src_node,
            b.inlets
        )
        .at_node(src.index, "fexpr~"));
    }
    let mut ins = Vec::with_capacity(b.inlets);
    for i in 0..b.inlets {
        let connected = patch
            .edges
            .iter()
            .any(|e| e.dst_node == src.index && e.dst_inlet == InletIdx::new(i));
        ins.push(if connected {
            resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(i),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?
        } else {
            // An unconnected signal inlet reads Pd's zero vector.
            Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0)
        });
    }
    // The lowered methods' carriers ([`FxMeth`]): the two shared ones after the inlets when any carrier is there (a
    // missing one reads 0: never stopped, no `clear`), then each `FxAct` carrier with its method's constants
    // ([`pd_fexpr_act_ins`]).
    let cs = super::resolve::sigmeth_carriers(patch, src.index.untyped(), b.inlets, 2);
    let acts = pd_fexpr_act_carriers(patch, src.index.untyped(), b.inlets);
    if cs.iter().any(Option::is_some) || !acts.is_empty() {
        for (r, c) in cs.iter().enumerate() {
            ins.push(match c {
                Some(_) => resolve_signal(
                    patch,
                    src.index.untyped(),
                    InletIdx::new(b.inlets + r),
                    oscs_order,
                    lops_order,
                    noises_order,
                    srp,
                )?,
                None => Signal::Sig(zero_inlet_key(src.index.untyped()), 0.0),
            });
        }
        for (k, (_, m)) in acts.iter().enumerate() {
            ins.push(resolve_signal(
                patch,
                src.index.untyped(),
                InletIdx::new(b.inlets + 2 + k),
                oscs_order,
                lops_order,
                noises_order,
                srp,
            )?);
            ins.extend(pd_fexpr_act_ins(src.index.untyped(), m));
        }
    }
    let slot = match lops_order
        .iter()
        .position(|(ni, _, _)| *ni == src.index.untyped())
    {
        Some(i) => i,
        None => {
            lops_order.push((src.index.untyped(), 0.0, FilterKind::PdFexpr));
            lops_order.len() - 1
        }
    };
    let key = if outlet == OutletIdx::new(0) {
        node_key(src.index.untyped())
    } else {
        sigexpr_out_key(src.index.untyped(), outlet)
    };
    Ok(Signal::Fexpr(
        key,
        src.index.untyped(),
        slot,
        outlet,
        Box::new(b),
        ins,
    ))
}

/// The method message box `m` sends into the left inlet of pd-mode `fexpr~` node `fx` when the control crate lowers it
/// there (`expr::boxes::pd_fexpr_meth`'s `Ok`, as its `desugar::fexpr_meth_box`).
fn fexpr_meth_box(m: &pdparse::Node, fx: &pdparse::Node) -> bool {
    matches!(pd_fexpr_meth(m, fx), Some(Ok(_)))
}

/// This sample's values of a pd-mode `fexpr~`'s lowered methods (their carriers, the inputs after its inlets in
/// [`Signal::Fexpr`]): `stop`, the stop flag (`stop` 1, `start` 0: Pd's `EF_STOP`), `clear`, the count of its
/// `clear` messages, and `acts`, each `clear x#` / `clear y#` / `set ...` method's count with the method. The box's
/// slot then has one more word after [`FexprBox::words`] per count, the count last applied (`clear`'s first).
pub(super) struct FxMeth<'ctx> {
    pub(super) stop: FloatValue<'ctx>,
    pub(super) clear: FloatValue<'ctx>,
    pub(super) acts: Vec<(FloatValue<'ctx>, FexprMeth)>,
}

/// The methods of the `FxAct` carriers of pd-mode `fexpr~` node `ni` (`nin` inlets), in carrier order (inlet `nin + 2`
/// on, as long as a carrier feeds the next one): each carrier's node and its method, read from a message box wired
/// into it (every box wired into one carrier sends the same method, `desugar::pd_sigmeth_inlets`).
fn pd_fexpr_act_carriers(patch: &Patch, ni: usize, nin: usize) -> Vec<(usize, FexprMeth)> {
    let Some(fx) = patch.node(NodeId::from_untyped(ni)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Some(Some(c)) =
        super::resolve::sigmeth_carriers(patch, ni, nin + 2 + out.len(), 1).first()
    {
        let m = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(*c))
            .find_map(|e| pd_fexpr_meth(patch.node(e.src_node)?, fx)?.ok());
        match m {
            Some(m) => out.push((*c, m)),
            None => break,
        }
    }
    out
}

/// The words of pd-mode `fexpr~` node `ni`'s state slot: [`FexprBox::words`], and, when a lowered method's carrier
/// feeds it, one more per count ([`FxMeth`]): `clear`'s, then each `FxAct`'s.
pub(super) fn pd_fexpr_slot_words(patch: &Patch, ni: usize, b: &FexprBox) -> usize {
    let cs = super::resolve::sigmeth_carriers(patch, ni, b.inlets, 2);
    let acts = pd_fexpr_act_carriers(patch, ni, b.inlets).len();
    b.words() + (cs.iter().any(Option::is_some) || acts > 0) as usize + acts
}

/// The constant inputs that follow an `FxAct` carrier in a [`Signal::Fexpr`]'s inputs and give its method
/// ([`pd_fexpr_acts`] reads them back): the kind (1 `clear x#`, 2 `clear y#`, 3 `set v...`, 4 `set x#`, 5 `set y#`),
/// the number, the value count, then the values. [`Signal::Fexpr`] holds the box as the front end parses it, so the
/// methods, which the patch's carriers give, travel with its inputs; a constant `Signal::Sig` is never evaluated into
/// an instruction.
fn pd_fexpr_act_ins(ni: usize, m: &FexprMeth) -> Vec<Signal> {
    let (kind, num, vals): (f32, u32, &[f32]) = match m {
        FexprMeth::ClearX(n) => (1.0, *n, &[]),
        FexprMeth::ClearY(n) => (2.0, *n, &[]),
        FexprMeth::SetFirst(v) => (3.0, 0, v),
        FexprMeth::SetX(n, v) => (4.0, *n, v),
        FexprMeth::SetY(n, v) => (5.0, *n, v),
        FexprMeth::Stop | FexprMeth::Start | FexprMeth::Clear | FexprMeth::Nop => {
            unreachable!("only a `clear x#` / `clear y#` / `set` method has an FxAct carrier")
        }
    };
    let k = |v: f32| Signal::Sig(zero_inlet_key(ni), v);
    [kind, num as f32, vals.len() as f32]
        .into_iter()
        .chain(vals.iter().copied())
        .map(k)
        .collect()
}

/// The `FxAct` methods of a [`Signal::Fexpr`]'s inputs past its inlets and two shared carriers (`data`: each carrier
/// followed by [`pd_fexpr_act_ins`]'s constants): each carrier's index in `data` and its method.
pub(super) fn pd_fexpr_acts(data: &[Signal]) -> Vec<(usize, FexprMeth)> {
    let k = |i: usize| match data.get(i) {
        Some(Signal::Sig(_, v)) => *v,
        _ => unreachable!("an FxAct carrier is followed by its method's constants"),
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let (kind, num, nv) = (k(i + 1), k(i + 2) as u32, k(i + 3) as usize);
        let vals: Vec<f32> = (0..nv).map(|j| k(i + 4 + j)).collect();
        let m = match kind as u32 {
            1 => FexprMeth::ClearX(num),
            2 => FexprMeth::ClearY(num),
            3 => FexprMeth::SetFirst(vals),
            4 => FexprMeth::SetX(num, vals),
            _ => FexprMeth::SetY(num, vals),
        };
        out.push((i, m));
        i += 4 + nv;
    }
    out
}

/// Pd's `fexpr_tilde_clear x#` / `y#` and `fexpr_tilde_set` (`src/x_vexp_if.c` 686-853), before the sample reads its
/// history: when count `k`'s value differs from the one last applied (the slot's word `words() + 1 + k`, 0 at init),
/// method `m` writes the rings and the word takes the count. Pd's previous-block buffer of a vector (`exp_p_var` of an
/// inlet, `exp_p_res` of an expression) is the ring's last 64 samples at a tick's first sample, where a message's
/// effect starts: `clear` zeroes the vector's ring, and `set`'s value `i` (0-based), Pd's `p[vsize - 1 - i]`, is the
/// ring word `i + 1` samples back. A vector the box never reads back has no ring, and a value further back than the
/// ring is never read: neither is written.
fn pd_fexpr_act<'ctx>(
    b: &FexprBox,
    base: PointerValue<'ctx>,
    k: usize,
    count: FloatValue<'ctx>,
    m: &FexprMeth,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) {
    let c = module.get_context();
    let (f32t, i32t) = (c.f32_type(), c.i32_type());
    let at = |w: IntValue<'ctx>, n: &str| unsafe {
        builder.build_in_bounds_gep(i32t, base, &[w], n).unwrap()
    };
    let cw = |w: usize| i32t.const_int(w as u64, false);
    let seen = at(cw(b.words() + 1 + k), "fx_aseenp");
    let d = b.depth;
    let ring = |x: bool, n: u32| {
        if x {
            b.xr.iter().position(|&j| j == n)
        } else {
            b.yr.iter().position(|&j| j == n).map(|p| b.xr.len() + p)
        }
    };
    // (ring, `Some(samples back - 1, value)` for a write, `None` to zero the ring).
    let mut ops: Vec<(usize, Option<(usize, f32)>)> = Vec::new();
    let mut set = |r: Option<usize>, vals: &[f32]| {
        if let Some(r) = r {
            ops.extend(
                vals.iter()
                    .take(d)
                    .enumerate()
                    .map(|(i, v)| (r, Some((i, *v)))),
            );
        }
    };
    match m {
        FexprMeth::ClearX(n) => ops.extend(ring(true, *n).map(|r| (r, None))),
        FexprMeth::ClearY(n) => ops.extend(ring(false, *n).map(|r| (r, None))),
        FexprMeth::SetFirst(v) => {
            for (j, v) in v.iter().enumerate() {
                set(ring(false, j as u32 + 1), std::slice::from_ref(v));
            }
        }
        FexprMeth::SetX(n, v) => set(ring(true, *n), v),
        FexprMeth::SetY(n, v) => set(ring(false, *n), v),
        FexprMeth::Stop | FexprMeth::Start | FexprMeth::Clear | FexprMeth::Nop => {}
    }
    if !ops.is_empty() {
        let s = builder
            .build_load(f32t, seen, "fx_aseen")
            .unwrap()
            .into_float_value();
        let new = builder
            .build_float_compare(P::UNE, count, s, "fx_anew")
            .unwrap();
        let func = builder
            .get_insert_block()
            .and_then(|bb| bb.get_parent())
            .expect("an fexpr~ is lowered inside a function");
        let b_act = c.append_basic_block(func, "fx.act");
        let b_end = c.append_basic_block(func, "fx.acted");
        builder.build_conditional_branch(new, b_act, b_end).unwrap();
        builder.position_at_end(b_act);
        let pos = builder
            .build_load(i32t, base, "fx_apos")
            .unwrap()
            .into_int_value();
        for (r, op) in ops {
            let ring0 = 1 + r * d;
            match op {
                None => {
                    builder
                        .build_memset(
                            at(cw(ring0), "fx_aring"),
                            4,
                            c.i8_type().const_zero(),
                            cw(d * 4),
                        )
                        .unwrap();
                }
                Some((i, v)) => {
                    // (pos - 1 - i) mod d, with pos in 0..d and i < d.
                    let raw = builder
                        .build_int_add(pos, cw(d - 1 - i), "fx_araw")
                        .unwrap();
                    let wrap = builder
                        .build_int_compare(IntPredicate::UGE, raw, cw(d), "fx_awrap")
                        .unwrap();
                    let sub = builder.build_int_sub(raw, cw(d), "fx_asub").unwrap();
                    let p = builder
                        .build_select(wrap, sub, raw, "fx_ap")
                        .unwrap()
                        .into_int_value();
                    let w = builder.build_int_add(p, cw(ring0), "fx_aw").unwrap();
                    builder
                        .build_store(at(w, "fx_awp"), f32t.const_float(v as f64))
                        .unwrap();
                }
            }
        }
        builder.build_unconditional_branch(b_end).unwrap();
        builder.position_at_end(b_end);
    }
    builder.build_store(seen, count).unwrap();
}

/// Pd's `fexpr_tilde_clear` with no argument, before the sample reads its history: when the `clear` count differs from
/// the one last applied (the slot's word after [`FexprBox::words`], 0 at init), every ring word becomes 0 (Pd zeroes
/// each previous-block buffer, `exp_p_res` and the signal inlets' `exp_p_var`) and the word takes the count. A message
/// arrives between Pd's DSP ticks, so this runs at a tick's first sample.
fn pd_fexpr_clear<'ctx>(
    b: &FexprBox,
    base: PointerValue<'ctx>,
    count: FloatValue<'ctx>,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) {
    let c = module.get_context();
    let (f32t, i32t) = (c.f32_type(), c.i32_type());
    let at = |w: usize, n: &str| unsafe {
        builder
            .build_in_bounds_gep(i32t, base, &[i32t.const_int(w as u64, false)], n)
            .unwrap()
    };
    let seen = at(b.words(), "fx_seenp");
    let rings = b.depth * (b.xr.len() + b.yr.len());
    if rings > 0 {
        let s = builder
            .build_load(f32t, seen, "fx_seen")
            .unwrap()
            .into_float_value();
        let new = builder
            .build_float_compare(P::UNE, count, s, "fx_new")
            .unwrap();
        let func = builder
            .get_insert_block()
            .and_then(|bb| bb.get_parent())
            .expect("an fexpr~ is lowered inside a function");
        let b_clr = c.append_basic_block(func, "fx.clear");
        let b_end = c.append_basic_block(func, "fx.cleared");
        builder.build_conditional_branch(new, b_clr, b_end).unwrap();
        builder.position_at_end(b_clr);
        builder
            .build_memset(
                at(1, "fx_rings"),
                4,
                c.i8_type().const_zero(),
                i32t.const_int(rings as u64 * 4, false),
            )
            .unwrap();
        builder.build_unconditional_branch(b_end).unwrap();
        builder.position_at_end(b_end);
    }
    builder.build_store(seen, count).unwrap();
}

/// One sample of a pd-mode `fexpr~` whose state slot is `base` ([`FexprBox::words`]), `ins[k]` inlet k+1's
/// sample: every expression's `t_float` in box order; the rings take this sample's inputs and outputs. With `meth`
/// (its lowered methods, [`FxMeth`]) a `clear` zeroes the rings first ([`pd_fexpr_clear`]), then each other method
/// writes them ([`pd_fexpr_act`], in carrier order: methods that arrive in one tick apply in that order, not in Pd's
/// arrival order), and while the stop flag
/// is set every output is 0 and the rings, the ring position and the block position keep their words, as Pd's
/// `expr_perform` returns before it computes or saves anything (`src/x_vexp_if.c` 456-460). Pd checks the flag once
/// per 64-sample block and a message changes it between blocks, so a flag read at every sample is the same thing.
pub(super) fn eval_pd_fexpr<'ctx>(
    b: &FexprBox,
    base: PointerValue<'ctx>,
    ins: &[FloatValue<'ctx>],
    meth: Option<FxMeth<'ctx>>,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) -> Vec<FloatValue<'ctx>> {
    let c = module.get_context();
    let (f32t, i32t) = (c.f32_type(), c.i32_type());
    if let Some(m) = &meth {
        pd_fexpr_clear(b, base, m.clear, module, builder);
        for (k, (count, a)) in m.acts.iter().enumerate() {
            pd_fexpr_act(b, base, k, *count, a, module, builder);
        }
    }
    let stopped = meth.as_ref().map(|m| {
        builder
            .build_float_compare(P::UNE, m.stop, f32t.const_zero(), "fx_stopped")
            .unwrap()
    });
    // While stopped a word keeps what it holds: `keep(new, old)` is the word to store.
    let keep_f = |v: FloatValue<'ctx>, old: FloatValue<'ctx>, n: &str| -> FloatValue<'ctx> {
        match stopped {
            Some(s) => builder
                .build_select(s, old, v, n)
                .unwrap()
                .into_float_value(),
            None => v,
        }
    };
    let keep_i = |v: IntValue<'ctx>, old: IntValue<'ctx>, n: &str| -> IntValue<'ctx> {
        match stopped {
            Some(s) => builder.build_select(s, old, v, n).unwrap().into_int_value(),
            None => v,
        }
    };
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
    // The sample's position in Pd's 64-sample block, after the rings ([`FexprBox::has_blk`]).
    let bw = b.has_blk().then(|| {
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
    // The value `m` (a constant) samples back of inlet / expression `n`.
    let hist = |k: VarKind, n: u32, m: u32| -> FloatValue<'ctx> {
        if k == VarKind::X && m == 0 {
            return ins[n as usize - 1];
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
        match bw {
            // Pd's inlet 1 typed ET_YO: m samples back before the block start reads the never-written,
            // calloc'ed buffer (+0.0); inside the block the true input (cal_sigidx, x_vexp.c:1787-1819).
            Some((_, blk)) if b.x1_zero && k == VarKind::X && n == 1 => {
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
        }
    };
    // A constant leaf: one ring read, or (a fractional index) cal_sigidx's blend of two, `a + rem * (a - b)` in
    // binary32 as libpd computes it (subss, mulss, addss).
    let const_leaf = |l: &FxLeaf| -> FloatValue<'ctx> {
        match *l {
            FxLeaf::At(k, n, m) => hist(k, n, m),
            FxLeaf::Frac(k, n, m, rem) => {
                let (a, z) = (hist(k, n, m), hist(k, n, m + 1));
                pd_fexpr_blend(builder, a, z, f32t.const_float(rem as f64))
            }
            FxLeaf::Run(..) => unreachable!("a run-time leaf is computed per expression"),
        }
    };
    let ev = |e: &Ex, args: &[FloatValue<'ctx>]| -> FloatValue<'ctx> {
        let em = PEm {
            c: CEm {
                m: module,
                b: builder,
                args,
            },
            ff: true,
        };
        let v = em.ev(e);
        em.to_f32(v)
    };
    let outs: Vec<FloatValue<'ctx>> = if !b.has_run() {
        let args: Vec<FloatValue<'ctx>> = b.leaves.iter().map(const_leaf).collect();
        b.exprs.iter().map(|e| ev(e, &args)).collect()
    } else {
        // Expression by expression, each leaf computed just before the first expression that reads it: a run-time
        // `$y` index reaching the current sample reads the results of the box's earlier expressions.
        let p = pos.expect("a run-time index has a ring");
        let blk = bw.expect("a run-time index keeps the block position").1;
        let mut args: Vec<FloatValue<'ctx>> = Vec::with_capacity(b.leaves.len());
        let mut outs: Vec<FloatValue<'ctx>> = Vec::with_capacity(b.exprs.len());
        for (j, e) in b.exprs.iter().enumerate() {
            while args.len() < b.args_of(j) {
                let v = match &b.leaves[args.len()] {
                    FxLeaf::Run(k, n, ix, jl) => {
                        let fi = PEm {
                            c: CEm {
                                m: module,
                                b: builder,
                                args: &args,
                            },
                            ff: true,
                        }
                        .ev(ix);
                        let r = FxRun {
                            k: *k,
                            n: *n,
                            j: *jl,
                            pos: p,
                            blk,
                            ring: b.ring(*k, *n),
                            x1_zero: b.x1_zero && *k == VarKind::X && *n == 1,
                        };
                        pd_fexpr_run(&r, fi, ins, &outs, base, module, builder)
                    }
                    l => const_leaf(l),
                };
                args.push(v);
            }
            outs.push(ev(e, &args));
        }
        outs
    };
    if let Some(p) = pos {
        // expr_perform: the inputs, then the results, into the previous-block buffers.
        let save = |w: PointerValue<'ctx>, v: FloatValue<'ctx>| {
            let v = if stopped.is_some() {
                let old = builder
                    .build_load(f32t, w, "fx_kept")
                    .unwrap()
                    .into_float_value();
                keep_f(v, old, "fx_save")
            } else {
                v
            };
            builder.build_store(w, v).unwrap();
        };
        for (r, &n) in b.xr.iter().enumerate() {
            save(word(r, p), ins[n as usize - 1]);
        }
        for (r, &j) in b.yr.iter().enumerate() {
            save(word(b.xr.len() + r, p), outs[j as usize - 1]);
        }
        let nx = builder
            .build_int_add(p, i32t.const_int(1, false), "fx_nx")
            .unwrap();
        let wrap = builder
            .build_int_compare(IntPredicate::EQ, nx, i32t.const_int(d, false), "fx_wrap")
            .unwrap();
        let np = builder
            .build_select(wrap, i32t.const_zero(), nx, "fx_np")
            .unwrap()
            .into_int_value();
        builder.build_store(base, keep_i(np, p, "fx_kp")).unwrap();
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
            .unwrap()
            .into_int_value();
        builder.build_store(p, keep_i(np, blk, "fx_kb")).unwrap();
    }
    // `expr_perform` with EF_STOP: every output vector zeroed.
    outs.into_iter()
        .map(|v| keep_f(v, f32t.const_zero(), "fx_out"))
        .collect()
}

/// cal_sigidx's blend of the value `a` at a fractional index with its older neighbour `z` (x_vexp.c:1784-1814):
/// `a + rem * (a - z)` in binary32, the order of libpd's subss, mulss, addss.
fn pd_fexpr_blend<'ctx>(
    builder: &Builder<'ctx>,
    a: FloatValue<'ctx>,
    z: FloatValue<'ctx>,
    rem: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let s = builder.build_float_sub(a, z, "fx_bs").unwrap();
    let m = builder.build_float_mul(rem, s, "fx_bm").unwrap();
    builder.build_float_add(a, m, "fx_ba").unwrap()
}

/// Where a run-time history read ([`FxLeaf::Run`]) of a box looks: `$x` / `$y` `n` read in (0-based) expression
/// `j`, the ring position and block position of this sample, the ring's index in the slot, and whether it is
/// inlet 1 of a box whose inlet 1 Pd never saves ([`FexprBox::x1_zero`]).
struct FxRun<'ctx> {
    k: VarKind,
    n: u32,
    j: usize,
    pos: IntValue<'ctx>,
    blk: IntValue<'ctx>,
    ring: usize,
    x1_zero: bool,
}

/// One run-time history read, `fi` its index's value this sample: Pd's `eval_sigidx` then `cal_sigidx`
/// (x_vexp.c:1668-1822). `i = (int) fi` (cvttss2si; a long index: its low 32 bits) and `rem_i = fi - i`; an `$x`
/// index above 0 reads index 0, an `$y` index of 0 or above index -1 with `rem_i` kept. With idx the sample's
/// position in Pd's 64-sample block, `i + idx > -64` reads the value `-i` samples back, blended with the one a
/// sample older when `rem_i` is not 0 (a NaN reads as 0, libpd's `comiss` / `je`); `i + idx <= -64` reads the
/// previous block's first sample, `idx + 64` back, unblended. The current sample (`-i` = 0) of an `$x` is the
/// inlet's; of a `$y` it is Pd's `exp_tmpres` entry, this sample's result for an earlier expression of the box
/// and the one 64 samples back for this or a later one. Pd's console post when an index leaves its range is not
/// made. The rings hold 1..=128 samples back ([`FEXPR_RUN_DEPTH`]); every read reaches at most 127.
fn pd_fexpr_run<'ctx>(
    r: &FxRun<'ctx>,
    fi: PdV<'ctx>,
    ins: &[FloatValue<'ctx>],
    outs: &[FloatValue<'ctx>],
    base: PointerValue<'ctx>,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
) -> FloatValue<'ctx> {
    let c = module.get_context();
    let (f32t, i32t, i64t) = (c.f32_type(), c.i32_type(), c.i64_type());
    let (fv, i, rem) = match fi {
        PdV::I(l) => (
            builder
                .build_signed_int_to_float(l, f32t, "fx_ilf")
                .unwrap(),
            builder.build_int_truncate(l, i32t, "fx_ili").unwrap(),
            f32t.const_zero(),
        ),
        PdV::F(f) => {
            let i = c_int(builder, f32t, i32t, f);
            let fl = builder.build_signed_int_to_float(i, f32t, "fx_if").unwrap();
            (f, i, builder.build_float_sub(f, fl, "fx_rem").unwrap())
        }
    };
    let zero = f32t.const_zero();
    let (i, rem) = if r.k == VarKind::X {
        let up = cmp(builder, P::OGT, fv, zero);
        let i = builder
            .build_select(up, i32t.const_zero(), i, "fx_xi")
            .unwrap()
            .into_int_value();
        let rem = builder
            .build_select(up, zero, rem, "fx_xr")
            .unwrap()
            .into_float_value();
        (i, rem)
    } else {
        let up = cmp(builder, P::OGE, fv, zero);
        let i = builder
            .build_select(up, i32t.const_all_ones(), i, "fx_yi")
            .unwrap()
            .into_int_value();
        (i, rem)
    };
    let d = FEXPR_RUN_DEPTH as u64;
    // The ring word m (1..=128) samples back.
    let ring_at = |m: IntValue<'ctx>| -> FloatValue<'ctx> {
        let raw = builder.build_int_sub(r.pos, m, "fx_rraw").unwrap();
        let at = builder
            .build_and(raw, i32t.const_int(d - 1, false), "fx_rat")
            .unwrap();
        let off = builder
            .build_int_add(at, i32t.const_int(1 + r.ring as u64 * d, false), "fx_roff")
            .unwrap();
        let w = unsafe {
            builder
                .build_in_bounds_gep(i32t, base, &[off], "fx_rw")
                .unwrap()
        };
        builder
            .build_load(f32t, w, "fx_rh")
            .unwrap()
            .into_float_value()
    };
    let cur = if r.k == VarKind::X {
        ins[r.n as usize - 1]
    } else if (r.n as usize) <= r.j {
        outs[r.n as usize - 1]
    } else {
        ring_at(i32t.const_int(FEXPR_VSIZE as u64, false))
    };
    // The value m samples back (0..=127).
    let read = |m: IntValue<'ctx>| -> FloatValue<'ctx> {
        let h = ring_at(m);
        let now = builder
            .build_int_compare(IntPredicate::EQ, m, i32t.const_zero(), "fx_now")
            .unwrap();
        let v = builder
            .build_select(now, cur, h, "fx_rv")
            .unwrap()
            .into_float_value();
        if !r.x1_zero {
            return v;
        }
        // Inlet 1 typed ET_YO: Pd's previous block of it is never written (+0.0).
        let inb = builder
            .build_int_compare(IntPredicate::UGE, r.blk, m, "fx_rinb")
            .unwrap();
        builder
            .build_select(inb, v, zero, "fx_rv0")
            .unwrap()
            .into_float_value()
    };
    let at = builder
        .build_int_add(
            builder.build_int_s_extend(i, i64t, "fx_i64").unwrap(),
            builder.build_int_z_extend(r.blk, i64t, "fx_b64").unwrap(),
            "fx_n",
        )
        .unwrap();
    let oob = builder
        .build_int_compare(
            IntPredicate::SLE,
            at,
            i64t.const_int((-FEXPR_VSIZE) as u64, true),
            "fx_oob",
        )
        .unwrap();
    let ma = builder.build_int_neg(i, "fx_ma").unwrap();
    let mz = builder
        .build_int_add(ma, i32t.const_int(1, false), "fx_mz")
        .unwrap();
    let mo = builder
        .build_int_add(r.blk, i32t.const_int(FEXPR_VSIZE as u64, false), "fx_mo")
        .unwrap();
    let (a, z, o) = (read(ma), read(mz), read(mo));
    let bl = pd_fexpr_blend(builder, a, z, rem);
    let nz = cmp(builder, P::ONE, rem, zero);
    let inb = builder
        .build_select(nz, bl, a, "fx_inb")
        .unwrap()
        .into_float_value();
    builder
        .build_select(oob, o, inb, "fx_run")
        .unwrap()
        .into_float_value()
}
