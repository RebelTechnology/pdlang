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
//! libpd / pdlang mode: refused with [`EXPR_SIG_PD_REFUSAL`] (Pd's `x_vexp` semantics are D4 step 4).

use super::*;
use crate::expr::cfold::{self, CTy};
use crate::expr::{self, BinOp, Ex, ExprBox, Lit, Profile, UnOp as XUn, VarKind};
use inkwell::FloatPredicate as P;

#[cfg(test)]
#[path = "sigexpr_cycle137_tests.rs"]
mod sigexpr_cycle137_tests;

/// The refusal of an `expr~` in libpd / pdlang mode.
pub const EXPR_SIG_PD_REFUSAL: &str =
    "`expr~` is lowered only in hvcc mode (-fcompat=hvcc) so far: vanilla Pd's \
     expr~ semantics (x_vexp) in libpd / pdlang mode are not built yet";

/// The refusal of a message connection into an `expr~` inlet (hvcc mode).
pub const EXPR_SIG_MESSAGE_REFUSAL: &str = "hvcc's expr~ has no message inlet (every `$v` / `$f` inlet is a signal \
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
pub fn sig_expr_box(n: &pdparse::Node) -> Result<ExprBox, String> {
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
/// refused in libpd / pdlang mode; in hvcc mode the box parses and hvcc's expr~ build accepts it, every connection
/// uses one of its inlets / outlets, and no message reaches an inlet.
pub fn check_sig_expr_boxes(patch: &Patch) -> Result<(), String> {
    for n in patch
        .nodes
        .iter()
        .filter(|n| n.kind == pdparse::NodeKind::Object && n.name == "expr~")
    {
        if patch.compat.follows_pd() {
            return Err(format!(
                "`expr~` (node {}): {}",
                n.index, EXPR_SIG_PD_REFUSAL
            ));
        }
        let b = sig_expr_box(n)?;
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
                    n.index, e.dst_inlet, e.src_node, EXPR_SIG_MESSAGE_REFUSAL
                ));
            }
        }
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
    if patch.compat.follows_pd() {
        return Err(format!(
            "`expr~` (node {}): {}",
            src.index, EXPR_SIG_PD_REFUSAL
        ));
    }
    let b = sig_expr_box(src)?;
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
            // hvcc wires the zero buffer into an unconnected signal inlet.
            Signal::Sig(zero_inlet_key(src.index), 0.0)
        });
    }
    let key = if outlet == 0 {
        src.index
    } else {
        sigexpr_out_key(src.index, outlet)
    };
    Ok(Signal::Expr(key, Box::new(b.exprs[outlet].clone()), ins))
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
        let lo = cmp(b, P::OGE, f, t.const_float(-9.223_372_036_854_775_808e18));
        let hi = cmp(b, P::OLT, f, t.const_float(9.223_372_036_854_775_808e18));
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
        let (b, i32t, f32t, i64t) = (self.c.b, self.c.i32t(), self.c.f32t(), self.i64t());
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
            Ex::Bin { op, l, r, .. } => {
                use BinOp::*;
                let (a, c) = (self.ev(l), self.ev(r));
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
            Ex::Call { f, args: xs, .. } => self.call(f, xs),
        }
    }

    fn call(&self, f: &str, xs: &[Ex]) -> PdV<'ctx> {
        let (b, i32t, f32t, f64t, i64t) = (
            self.c.b,
            self.c.i32t(),
            self.c.f32t(),
            self.c.f64t(),
            self.i64t(),
        );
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
        let a = vs[0];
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
    };
    let v = em.ev(e);
    em.to_f32(v)
}
