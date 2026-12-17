//! hvcc's control `expr` semantics, folded at compile time.
//!
//! hvcc does not interpret a control `expr`: `ControlExpr.py` rewrites the box text into ONE C++
//! expression (`\,` -> `,`, `$fN` -> `((float)(args[N-1]))`, `$iN` -> `((int)(args[N-1]))`, the
//! names to `hv_*_f` (`hv_utils`), `fact` / `imodf` to `expr_fact` / `expr_imodf`) returned as a
//! `float` from a member function of the generated `Heavy_<name>.cpp`. So C++'s typing applies, and
//! this module reproduces it exactly:
//!
//! * an integer literal is `int`, one with a dot / exponent is `double`; `$f` is `float`, `$i` `int`;
//! * arithmetic follows the usual arithmetic conversions (`double` > `float` > `int`); `/` and `%`
//!   of two ints are integer ops; comparisons, `!`, `&&`, `||` give `int` (C++ `bool`, promoted);
//!   `~ << >> & | ^ %` need ints (a float operand does not compile);
//! * `if(a, b, c)` is the macro `((a) ? (b) : (c))` (HvUtils.h:278): the common type of b and c,
//!   only the chosen branch evaluated; `&&` / `||` short-circuit;
//! * every `hv_*_f` is a libm `float` function (`sinf` ...; HvUtils.h:234-294), its arguments
//!   converted to `float`; `isinf` / `isnan` / `finite` (`isfinite`) give `int`; `int(x)` and
//!   `float(x)` are C++ functional casts; `trunc` / `nearbyint` are not renamed, so `<cmath>`'s
//!   overloads apply (float -> float, double -> double, int -> double); `drem` is `::drem(double,
//!   double)` (= `remainder`); `ldexp` is `ldexpf(float, int)`;
//! * `expr_fact` / `expr_imodf` as HvControlExpr.h:40-60.
//!
//! Refused (an `Err` naming the construct): what C leaves undefined -- an `int` overflow, an int
//! `/` or `%` by zero (or `INT_MIN / -1`), a float -> int conversion out of range or of a NaN, a
//! shift count outside 0..31 -- and a `%`, `~`, shift or bitwise op on a non-int (hvcc's C build
//! fails). `<<` of a negative / overflowing int and `>>` of a negative one are computed as gcc /
//! clang do (two's complement, arithmetic shift), as the control binops do (`ops.rs`). The libm
//! calls are the host's (glibc in the container), like the control unops' fold; `fmaxf` / `fminf`
//! of a +0 / -0 pair is refused (glibc and musl differ), and so is `copysign` whose sign source is
//! a NaN (its sign is target-defined). A NaN RESULT is returned: the caller decides whether its
//! sign / payload is observable.

use super::{BinOp, Ex, ExprError, Lit, UnOp, VarKind};
use crate::diag::Code;

/// A C value of one of the three arithmetic types a control expr computes in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CVal {
    I(i32),
    F(f32),
    D(f64),
}

/// A C arithmetic type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CTy {
    I,
    F,
    D,
}

impl CVal {
    pub fn ty(self) -> CTy {
        match self {
            CVal::I(_) => CTy::I,
            CVal::F(_) => CTy::F,
            CVal::D(_) => CTy::D,
        }
    }
    /// C's conversion to float (round to nearest).
    pub(crate) fn to_f32(self) -> f32 {
        match self {
            CVal::I(i) => i as f32,
            CVal::F(f) => f,
            CVal::D(d) => d as f32,
        }
    }
    fn to_f64(self) -> f64 {
        match self {
            CVal::I(i) => i as f64,
            CVal::F(f) => f as f64,
            CVal::D(d) => d,
        }
    }
    /// Converted to `t` (a usual arithmetic conversion: never to a narrower type here).
    fn to(self, t: CTy) -> CVal {
        match t {
            CTy::I => self,
            CTy::F => CVal::F(self.to_f32()),
            CTy::D => CVal::D(self.to_f64()),
        }
    }
    /// `x != 0` (a NaN is true).
    fn truth(self) -> bool {
        match self {
            CVal::I(i) => i != 0,
            CVal::F(f) => f != 0.0,
            CVal::D(d) => d != 0.0,
        }
    }
}

// The host libm (glibc in the pinned container; hvcc's native build calls the same functions).
extern "C" {
    fn acosf(x: f32) -> f32;
    fn acoshf(x: f32) -> f32;
    fn asinf(x: f32) -> f32;
    fn asinhf(x: f32) -> f32;
    fn atanf(x: f32) -> f32;
    fn atanhf(x: f32) -> f32;
    fn atan2f(y: f32, x: f32) -> f32;
    fn cbrtf(x: f32) -> f32;
    fn ceilf(x: f32) -> f32;
    fn copysignf(x: f32, y: f32) -> f32;
    fn cosf(x: f32) -> f32;
    fn coshf(x: f32) -> f32;
    fn erff(x: f32) -> f32;
    fn erfcf(x: f32) -> f32;
    fn expf(x: f32) -> f32;
    fn expm1f(x: f32) -> f32;
    fn fabsf(x: f32) -> f32;
    fn floorf(x: f32) -> f32;
    fn fmodf(x: f32, y: f32) -> f32;
    fn ldexpf(x: f32, e: i32) -> f32;
    fn logf(x: f32) -> f32;
    fn log10f(x: f32) -> f32;
    fn log1pf(x: f32) -> f32;
    fn modff(x: f32, ip: *mut f32) -> f32;
    fn nearbyintf(x: f32) -> f32;
    fn nearbyint(x: f64) -> f64;
    fn powf(x: f32, y: f32) -> f32;
    fn remainderf(x: f32, y: f32) -> f32;
    fn remainder(x: f64, y: f64) -> f64;
    fn rintf(x: f32) -> f32;
    fn roundf(x: f32) -> f32;
    fn sinf(x: f32) -> f32;
    fn sinhf(x: f32) -> f32;
    fn sqrtf(x: f32) -> f32;
    fn tanf(x: f32) -> f32;
    fn tanhf(x: f32) -> f32;
    fn truncf(x: f32) -> f32;
    fn trunc(x: f64) -> f64;
}

fn err(e: &Ex, msg: impl Into<String>) -> ExprError {
    ExprError::at(e.loc(), msg)
}

/// The C type of `e` (static: it does not depend on any value). `Err` where hvcc's C build fails
/// (an int-only operator on a float operand).
pub fn ty(e: &Ex) -> Result<CTy, ExprError> {
    Ok(match e {
        Ex::Num {
            lit: Lit::Int(_), ..
        } => CTy::I,
        Ex::Num {
            lit: Lit::Dbl(_), ..
        } => CTy::D,
        Ex::Var { kind, .. } => match kind {
            VarKind::F => CTy::F,
            VarKind::I => CTy::I,
            k => {
                return Err(err(
                    e,
                    format!("`${}` is not bound by hvcc's control expr", k.letter()),
                ))
            }
        },
        Ex::Un { op, e: x, .. } => {
            let t = ty(x)?;
            match op {
                UnOp::Neg | UnOp::Plus => t,
                UnOp::LNot => CTy::I,
                UnOp::BNot => {
                    if t != CTy::I {
                        return Err(int_only(e, "~", t));
                    }
                    CTy::I
                }
            }
        }
        Ex::Bin { op, l, r, .. } => {
            let (a, b) = (ty(l)?, ty(r)?);
            use BinOp::*;
            match op {
                Add | Sub | Mul | Div => a.max(b),
                Mod | Shl | Shr | BAnd | BOr | BXor => {
                    if a != CTy::I || b != CTy::I {
                        return Err(int_only(e, op.text(), if a != CTy::I { a } else { b }));
                    }
                    CTy::I
                }
                Eq | Ne | Lt | Gt | Le | Ge | LAnd | LOr => CTy::I,
            }
        }
        Ex::Call { f, args, .. } => {
            let ts: Vec<CTy> = args.iter().map(ty).collect::<Result<_, _>>()?;
            match *f {
                "isinf" | "isnan" | "finite" | "int" => CTy::I,
                "float" => CTy::F,
                "trunc" | "nearbyint" => match ts[0] {
                    CTy::F => CTy::F,
                    _ => CTy::D,
                },
                "drem" => CTy::D,
                "if" => ts[1].max(ts[2]),
                _ => CTy::F,
            }
        }
    })
}

fn int_only(e: &Ex, op: &str, t: CTy) -> ExprError {
    err(
        e,
        format!(
            "`{}` needs int operands in C, this one is {} (hvcc's C build of the expr fails)",
            op,
            match t {
                CTy::F => "a float",
                CTy::D => "a double",
                CTy::I => "an int",
            }
        ),
    )
}

/// C's `(int) x` where it is defined; `Err` (naming `what`) where it is not. At run time (`rt`) the
/// undefined cases give INT_MIN (x86's `cvttss2si` / `cvttsd2si`, what hvcc's native build computes).
fn c_int(e: &Ex, v: CVal, what: &str, rt: bool) -> Result<i32, ExprError> {
    let d = match v {
        CVal::I(i) => return Ok(i),
        CVal::F(f) => f as f64,
        CVal::D(d) => d,
    };
    if d.is_nan() || d <= -2147483649.0 || d >= 2147483648.0 {
        if rt {
            return Ok(i32::MIN);
        }
        return Err(
            err(e, format!("`(int) {}` ({}) is undefined in C", d, what)).code(Code::HvccUndefined),
        );
    }
    Ok(d as i32)
}

fn overflow(e: &Ex, op: &str, a: i32, b: i32) -> ExprError {
    err(
        e,
        format!("the int `{} {} {}` overflows: undefined in C", a, op, b),
    )
}

/// Evaluate `e` with the inlet values `args` (`args[N-1]` is `$fN` / `$iN`, as hvcc's
/// `ControlExpr::args`).
pub fn eval(e: &Ex, args: &[f32]) -> Result<CVal, ExprError> {
    ev(e, args, false)
}

/// `e` evaluated at RUN TIME (the run-time control queue's reference machine), every
/// case C leaves undefined given the defined result the queue's IR computes (docs/DESIGN-parser.md, "control expr at
/// run time"): an int `+ - *` (and unary `-`) wraps (two's complement); an int `/` or `%` by zero gives 0; `INT_MIN /
/// -1` gives INT_MIN and `INT_MIN % -1` gives 0; a float -> int conversion out of range or of a NaN gives INT_MIN; a
/// shift count is taken mod 32. `fmaxf` / `fminf` and `copysignf` are computed as LLVM's `maxnum` / `minnum` /
/// `copysign` (a +0 / -0 pair, a NaN sign source: the target's). The type errors stay errors (`ty` refuses them
/// at plan time).
pub fn eval_rt(e: &Ex, args: &[f32]) -> f32 {
    match ev(e, args, true) {
        Ok(v) => v.to_f32(),
        Err(_) => f32::NAN,
    }
}

fn ev(e: &Ex, args: &[f32], rt: bool) -> Result<CVal, ExprError> {
    Ok(match e {
        Ex::Num {
            lit: Lit::Int(i), ..
        } => CVal::I(*i),
        Ex::Num {
            lit: Lit::Dbl(d), ..
        } => CVal::D(*d),
        Ex::Var { kind, n, .. } => {
            let v = args.get(*n as usize - 1).copied().unwrap_or(0.0);
            match kind {
                VarKind::F => CVal::F(v),
                VarKind::I => CVal::I(c_int(e, CVal::F(v), &format!("`$i{}`", n), rt)?),
                _ => return Err(err(e, "an unbound variable")),
            }
        }
        Ex::Un { op, e: x, .. } => {
            let v = ev(x, args, rt)?;
            match (op, v) {
                (UnOp::Plus, v) => v,
                (UnOp::Neg, CVal::I(i)) if rt => CVal::I(i.wrapping_neg()),
                (UnOp::Neg, CVal::I(i)) => CVal::I(i.checked_neg().ok_or_else(|| {
                    err(e, format!("the int `-({})` overflows: undefined in C", i))
                })?),
                (UnOp::Neg, CVal::F(f)) => CVal::F(-f),
                (UnOp::Neg, CVal::D(d)) => CVal::D(-d),
                (UnOp::LNot, v) => CVal::I(!v.truth() as i32),
                (UnOp::BNot, CVal::I(i)) => CVal::I(!i),
                (UnOp::BNot, v) => return Err(int_only(e, "~", v.ty())),
            }
        }
        Ex::Bin { op, l, r, .. } => bin(e, *op, l, r, args, rt)?,
        Ex::Call { f, args: xs, .. } => call(e, f, xs, args, rt)?,
    })
}

fn bin(e: &Ex, op: BinOp, l: &Ex, r: &Ex, args: &[f32], rt: bool) -> Result<CVal, ExprError> {
    use BinOp::*;
    // Short-circuit: the right operand is not evaluated (so cannot be undefined) when C skips it.
    if op == LAnd || op == LOr {
        let a = ev(l, args, rt)?.truth();
        if (op == LAnd && !a) || (op == LOr && a) {
            return Ok(CVal::I(a as i32));
        }
        return Ok(CVal::I(ev(r, args, rt)?.truth() as i32));
    }
    let (a, b) = (ev(l, args, rt)?, ev(r, args, rt)?);
    let t = ty(e)?;
    let cmp = |c: bool| Ok(CVal::I(c as i32));
    if matches!(op, Eq | Ne | Lt | Gt | Le | Ge) {
        let ct = a.ty().max(b.ty());
        let (x, y) = (a.to(ct), b.to(ct));
        let o = match (x, y) {
            (CVal::I(x), CVal::I(y)) => x.partial_cmp(&y),
            (CVal::F(x), CVal::F(y)) => x.partial_cmp(&y),
            (CVal::D(x), CVal::D(y)) => x.partial_cmp(&y),
            _ => unreachable!("converted to one type"),
        };
        use std::cmp::Ordering::*;
        return cmp(match op {
            Eq => o == Some(Equal),
            Ne => o != Some(Equal),
            Lt => o == Some(Less),
            Gt => o == Some(Greater),
            Le => matches!(o, Some(Less | Equal)),
            Ge => matches!(o, Some(Greater | Equal)),
            _ => unreachable!(),
        });
    }
    match (a.to(t), b.to(t)) {
        (CVal::I(x), CVal::I(y)) => {
            let ov = || overflow(e, op.text(), x, y);
            if rt {
                return Ok(CVal::I(match op {
                    Add => x.wrapping_add(y),
                    Sub => x.wrapping_sub(y),
                    Mul => x.wrapping_mul(y),
                    Div if y == 0 => 0,
                    Mod if y == 0 => 0,
                    Div => x.wrapping_div(y),
                    Mod => x.wrapping_rem(y),
                    Shl => x.wrapping_shl(y as u32 & 31),
                    Shr => x >> (y as u32 & 31),
                    BAnd => x & y,
                    BOr => x | y,
                    BXor => x ^ y,
                    _ => unreachable!("handled above"),
                }));
            }
            Ok(CVal::I(match op {
                Add => x.checked_add(y).ok_or_else(ov)?,
                Sub => x.checked_sub(y).ok_or_else(ov)?,
                Mul => x.checked_mul(y).ok_or_else(ov)?,
                Div | Mod => {
                    if y == 0 {
                        return Err(err(
                            e,
                            format!(
                                "the int `{} {} 0` divides by zero: undefined in C",
                                x,
                                op.text()
                            ),
                        ));
                    }
                    if op == Div {
                        x.checked_div(y).ok_or_else(ov)?
                    } else {
                        x.checked_rem(y).ok_or_else(ov)?
                    }
                }
                Shl | Shr => {
                    if !(0..=31).contains(&y) {
                        return Err(err(
                            e,
                            format!(
                                "the shift count {} is outside 0..31: undefined in C (x86 / wasm \
                                 mask it, ARM does not)",
                                y
                            ),
                        )
                        .code(Code::HvccUndefined));
                    }
                    if op == Shl {
                        x.wrapping_shl(y as u32)
                    } else {
                        x >> y
                    }
                }
                BAnd => x & y,
                BOr => x | y,
                BXor => x ^ y,
                _ => unreachable!("handled above"),
            }))
        }
        (CVal::F(x), CVal::F(y)) => Ok(CVal::F(match op {
            Add => x + y,
            Sub => x - y,
            Mul => x * y,
            Div => x / y,
            _ => return Err(int_only(e, op.text(), CTy::F)),
        })),
        (CVal::D(x), CVal::D(y)) => Ok(CVal::D(match op {
            Add => x + y,
            Sub => x - y,
            Mul => x * y,
            Div => x / y,
            _ => return Err(int_only(e, op.text(), CTy::D)),
        })),
        _ => unreachable!("converted to one type"),
    }
}

/// `fmaxf` / `fminf` (hv_max_f / hv_min_f); a +0 / -0 pair is libm-defined (glibc and musl differ). At run time
/// (`rt`) Rust's `max` / `min` = LLVM's `maxnum` / `minnum`, what the queue IR emits.
fn max_min(e: &Ex, x: f32, y: f32, max: bool, rt: bool) -> Result<f32, ExprError> {
    if !rt && x == 0.0 && y == 0.0 && x.is_sign_negative() != y.is_sign_negative() {
        return Err(err(
            e,
            format!(
                "`{}({}, {})` of a +0 / -0 pair is libm-defined (glibc and musl differ)",
                if max { "fmaxf" } else { "fminf" },
                x,
                y
            ),
        )
        .code(Code::HvccUndefined));
    }
    Ok(if max { x.max(y) } else { x.min(y) })
}

/// `expr_fact` (HvControlExpr.h:47-60).
fn fact(e: &Ex, x: f32, rt: bool) -> Result<f32, ExprError> {
    let n = c_int(e, CVal::F(x), "the `fact` argument", rt)?;
    if n <= 1 {
        return Ok(1.0);
    }
    if n > 34 {
        return Ok(f32::INFINITY);
    }
    let mut f = 1.0f32;
    let mut i = n;
    while i > 1 {
        f *= i as f32;
        i -= 1;
    }
    Ok(f)
}

fn call(e: &Ex, f: &str, xs: &[Ex], args: &[f32], rt: bool) -> Result<CVal, ExprError> {
    // `if` evaluates its condition, then ONE branch, converted to the common type.
    if f == "if" {
        let t = ty(e)?;
        let c = ev(&xs[0], args, rt)?.truth();
        return Ok(ev(&xs[if c { 1 } else { 2 }], args, rt)?.to(t));
    }
    let vs: Vec<CVal> = xs
        .iter()
        .map(|x| ev(x, args, rt))
        .collect::<Result<_, _>>()?;
    let a = vs[0];
    let fa = a.to_f32();
    let fb = || vs[1].to_f32();
    // SAFETY: plain libm calls on floats (no pointers but modff's, to a local).
    let r = unsafe {
        match f {
            "isinf" => return Ok(CVal::I(a.to_f64().is_infinite() as i32)),
            "isnan" => return Ok(CVal::I(a.to_f64().is_nan() as i32)),
            "finite" => return Ok(CVal::I(a.to_f64().is_finite() as i32)),
            "int" => return Ok(CVal::I(c_int(e, a, "`int(...)`", rt)?)),
            "float" => fa,
            "trunc" | "nearbyint" => {
                return Ok(match a {
                    CVal::F(x) => CVal::F(if f == "trunc" {
                        truncf(x)
                    } else {
                        nearbyintf(x)
                    }),
                    v => {
                        let d = v.to_f64();
                        CVal::D(if f == "trunc" { trunc(d) } else { nearbyint(d) })
                    }
                })
            }
            "drem" => return Ok(CVal::D(remainder(a.to_f64(), vs[1].to_f64()))),
            "abs" => fabsf(fa),
            "acos" => acosf(fa),
            "acosh" => acoshf(fa),
            "asin" => asinf(fa),
            "asinh" => asinhf(fa),
            "atan" => atanf(fa),
            "atan2" => atan2f(fa, fb()),
            "atanh" => atanhf(fa),
            "cbrt" => cbrtf(fa),
            "ceil" => ceilf(fa),
            "copysign" => {
                let y = fb();
                if y.is_nan() && !rt {
                    return Err(err(
                        e,
                        "`copysign` takes its sign from a NaN, whose sign is target-defined",
                    ));
                }
                copysignf(fa, y)
            }
            "cos" => cosf(fa),
            "cosh" => coshf(fa),
            "erf" => erff(fa),
            "erfc" => erfcf(fa),
            "exp" => expf(fa),
            "expm1" => expm1f(fa),
            "fact" => fact(e, fa, rt)?,
            "floor" => floorf(fa),
            "fmod" => fmodf(fa, fb()),
            "imodf" => {
                let mut ip = 0.0f32;
                modff(fa, &mut ip);
                ip
            }
            "ldexp" => ldexpf(fa, c_int(e, vs[1], "the `ldexp` exponent", rt)?),
            "ln" | "log" => logf(fa),
            "log10" => log10f(fa),
            "log1p" => log1pf(fa),
            "max" => max_min(e, fa, fb(), true, rt)?,
            "min" => max_min(e, fa, fb(), false, rt)?,
            "modf" => fmodf(fa, 1.0),
            "pow" => powf(fa, fb()),
            "remainder" => remainderf(fa, fb()),
            "rint" => rintf(fa),
            "round" => roundf(fa),
            "sin" => sinf(fa),
            "sinh" => sinhf(fa),
            "sqrt" => sqrtf(fa),
            "tan" => tanf(fa),
            "tanh" => tanhf(fa),
            other => return Err(err(e, format!("unknown expr function `{}`", other))),
        }
    };
    Ok(CVal::F(r))
}

/// One control expression's result as hvcc's `evaluate` returns it (`float`).
pub fn eval_f32(e: &Ex, args: &[f32]) -> Result<f32, ExprError> {
    ty(e)?;
    Ok(eval(e, args)?.to_f32())
}

/// The plan-time check of an expression evaluated at run time. What C leaves undefined is
/// refused where its operand is a CONSTANT: a variable-free subexpression must fold ([`eval`], strict), and an int
/// `/` / `%` by a constant 0 or a shift by a constant count outside 0..31 is refused whatever the other operand.
pub fn check_rt(e: &Ex) -> Result<(), ExprError> {
    ty(e)?;
    let free = |x: &Ex| {
        let mut v = Vec::new();
        x.vars(&mut v);
        v.is_empty()
    };
    if free(e) {
        return eval(e, &[]).map(|_| ());
    }
    match e {
        Ex::Num { .. } | Ex::Var { .. } => Ok(()),
        Ex::Un { e: x, .. } => check_rt(x),
        Ex::Bin { op, l, r, .. } => {
            check_rt(l)?;
            check_rt(r)?;
            use BinOp::*;
            if ty(e)? == CTy::I && free(r) && matches!(op, Div | Mod | Shl | Shr) {
                if let CVal::I(y) = eval(r, &[])? {
                    if matches!(op, Div | Mod) && y == 0 {
                        return Err(err(
                            e,
                            format!(
                                "the int `{}` by a constant 0 divides by zero: undefined in C",
                                op.text()
                            ),
                        ));
                    }
                    if matches!(op, Shl | Shr) && !(0..=31).contains(&y) {
                        return Err(err(
                            e,
                            format!(
                                "the shift count {} is outside 0..31: undefined in C (x86 / wasm \
                                 mask it, ARM does not)",
                                y
                            ),
                        )
                        .code(Code::HvccUndefined));
                    }
                }
            }
            Ok(())
        }
        Ex::Call { args, .. } => args.iter().try_for_each(check_rt),
    }
}
