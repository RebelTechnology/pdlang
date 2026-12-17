//! Vanilla Pd 0.56-5's control `expr` (`x_vexp.c`, `x_vexp_fun.c`,
//! `x_vexp_if.c` at pure-data f009fd8d), evaluated at compile time for the libpd / pdlang modes. The oracle is the
//! `-ffast-math` x86-64 `libpd.a`; every rule below is checked against its disassembly and a probe.
//!
//! * A value is `ET_INT` (a C `long`: 64 bits on x86-64) or `ET_FLT` (`t_float`, f32): [`PVal`]. An integer literal
//!   is an int unless it does not survive a trip through `float` (`atoif`: `lval != (int) fval` -> the float); one
//!   with a dot or an exponent is a float. A box's number ATOMS reach expr as Pd's binbuf text (`%g`, six digits).
//! * `$fN` reads the inlet's float, `$iN` its `long` (`ex_int = f`: x86's truncating `cvttss2si`, a NaN or an out of
//!   range value gives `LONG_MIN`); an inlet has one type (`$f1` and `$i1` in one box: Pd's syntax error).
//! * `+ - * / == != < > <= >=` (`EVAL`): two ints -> the `long` result (`+ - *` wrap); otherwise the float result (an
//!   int operand converted to float). `/` by a zero divisor (int 0 or float 0.0) gives 0 and Pd posts "divide by
//!   zero detected" (once per box). A comparison gives 0 / 1 (an int for two ints, else a float).
//! * `% << >> & ^ | && ||` convert both operands to C `int` (32 bits: a `long` keeps its low 32 bits, a float is
//!   truncated by `cvttss2si`, `INT_MIN` out of range); the result is an int for two int operands, else its float.
//!   `%` by a zero divisor gives 0; the shift count is masked to 0..31 (x86's `shl` / `sar`); `&&` / `||` evaluate
//!   both operands.
//! * Unary `-` keeps the type, `!` gives an int / a float 0 / 1, `~` of a float is `~(long) f` as a float. Pd has no
//!   unary `+`.
//! * Floats compare as the fast-math build does (no parity check after `ucomiss`): a NaN is EQUAL to anything (`==`
//!   1, `!=` 0, a NaN is false as a condition), and `< > <= >=` with a NaN are 0.
//! * The functions compute in double (`func((double) x)`) and return a float, except `min` / `max` / `int` / `abs`
//!   (an int for int arguments) and `isinf` / `isnan` / `finite`, which the fast-math build folds to the constants
//!   0 / 0 / 1 (an int for an int argument, else a float). `if` evaluates one branch and keeps its type.
//! * Output: an int is converted to `t_float`. `expr_bang` evaluates the LAST expression, outputs it, then the one
//!   before it (outlet k = expression k).
//!
//! * A bare name is Pd's `value` variable (`max_ex_var`): the float its `value` boxes share; with no such box an
//!   int 0 and two "no such var" error posts per read ([`PdName`], [`novar_post`]); `sys_idx` an int 0. A store
//!   `NAME = e` (a whole expression, [`super::ExprBox::stores`]) sets the value and gives `e`'s value and type.
//!
//! Refused (an `Err` naming the construct): what this fold does not build -- `$s` / tables / strings / other `=` stores,
//! Pd's functions hvcc's grammar does not parse (`random`, `hypot`, the string and table functions), `drem` (not in
//! Pd 0.56's table) -- and an x86 `idiv` trap (`LONG_MIN / -1`, `INT_MIN % -1`).

use super::{BinOp, Ex, ExprError, Lit, Loc, UnOp, VarKind};

#[cfg(test)]
#[path = "pdfold_tests.rs"]
mod pdfold_tests;

/// A Pd expr value: `ET_INT` (a `long`) or `ET_FLT` (a `t_float`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PVal {
    I(i64),
    F(f32),
}

impl PVal {
    /// The `t_float` `expr_bang` outputs (`(t_float) ex_int`, round to nearest).
    pub fn to_f32(self) -> f32 {
        match self {
            PVal::I(i) => i as f32,
            PVal::F(f) => f,
        }
    }
    fn to_f64(self) -> f64 {
        match self {
            PVal::I(i) => i as f64,
            PVal::F(f) => f as f64,
        }
    }
    /// A condition (`if`, `!`): `x != 0`; a NaN compares equal to 0 in the fast-math build, so it is false.
    pub(crate) fn truth(self) -> bool {
        match self {
            PVal::I(i) => i != 0,
            PVal::F(f) => !(f == 0.0 || f.is_nan()),
        }
    }
}

/// The text of every pd-mode refusal of a construct this fold does not build.
pub(crate) const PD_EXPR_NOT_BUILT: &str = "not built for vanilla Pd's control expr in this mode";

/// A parser diagnostic as the pd modes give it. The parser's refusals of what hvcc lacks (`$s`, tables,
/// strings, stores, fexpr~'s variables, a bare symbol) name hvcc as their cause; in the pd modes they are constructs
/// this fold does not build. Pd's own limits are its own (`EX_MAX_INLETS` is 100, as hvcc's; Pd: "Empty expression"
/// is refused too).
pub fn pd_parse_err(e: ExprError) -> ExprError {
    if !e.msg.contains("hvcc") {
        return e;
    }
    let m = e.msg.as_str();
    let msg = if let Some(i) = m.find(" more than hvcc's") {
        format!(
            "{} more than vanilla Pd's 100 expr inlets (EX_MAX_INLETS)",
            &m[..i]
        )
    } else if m.starts_with("an empty expression") {
        return ExprError {
            loc: e.loc,
            msg: "an empty expression".to_string(),
            code: Some(crate::diag::Code::BadArgument),
        };
    } else if let (Some(name), true) = (m.split('`').nth(1), m.contains("(a bare symbol")) {
        // A bare name outside a control `expr` (whose pd-mode parse takes it, `parse_box_pd`).
        format!(
            "the `value` variable `{}` (a bare name): {}",
            name, PD_EXPR_NOT_BUILT
        )
    } else {
        let core = [
            " is not supported",
            " are not supported",
            " (hvcc",
            " (a bare symbol",
        ]
        .iter()
        .filter_map(|p| m.find(p))
        .min()
        .map(|i| &m[..i])
        .unwrap_or(m);
        format!("{}: {}", core.trim_end(), PD_EXPR_NOT_BUILT)
    };
    ExprError {
        loc: e.loc,
        msg,
        code: None,
    }
}

/// `$sN` / a table / a string / a store: Pd's symbol side of expr.
pub(crate) const PD_EXPR_SYMBOL_REFUSAL: &str =
    "a symbol inlet `$s`, a table `name[...]`, a string or a `=` store is not built for vanilla Pd's control expr";

/// `drem` is in hvcc's function set, not in Pd 0.56's (`ex_funcs` has no "drem": the box fails to create).
pub const PD_EXPR_NO_DREM: &str =
    "vanilla Pd 0.56's expr has no function `drem` (the box fails to create in Pd); use `remainder`";

/// Pd's lexer turns only `-` into a unary operator: a leading `+` is a syntax error in Pd.
pub const PD_EXPR_NO_UNARY_PLUS: &str = "vanilla Pd's expr has no unary `+` (a syntax error in Pd)";

/// `$fN` and `$iN` of one inlet (Pd: "inlets can only have one type").
pub(crate) const PD_EXPR_ONE_TYPE: &str =
    "vanilla Pd's expr gives an inlet one type: `$f{n}` and `$i{n}` in one box is \
                                    Pd's syntax error \"inlets can only have one type\"";

fn err(e: &Ex, msg: impl Into<String>) -> ExprError {
    ExprError::at(e.loc(), msg)
}

/// x86-64 `cvttss2si` to a 64-bit register: C's `(long) f` (`LONG_MIN` for a NaN or out of range).
pub(crate) fn f2l(f: f32) -> i64 {
    if f.is_nan() || f >= 9.223_372e18 || f < -9.223_372e18 {
        i64::MIN
    } else {
        f as i64
    }
}

/// x86 `cvttss2si` to a 32-bit register: C's `(int) f` (`INT_MIN` for a NaN or out of range).
pub(crate) fn f2i(f: f32) -> i32 {
    if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 {
        i32::MIN
    } else {
        f as i32
    }
}

/// x86 `cvttsd2si` to a 32-bit register: C's `(int) d`.
pub(crate) fn d2i(d: f64) -> i32 {
    if d.is_nan() || d >= 2_147_483_648.0 || d <= -2_147_483_649.0 {
        i32::MIN
    } else {
        d as i32
    }
}

/// Pd's type of a literal: `atoif` keeps an integer literal an int only when `(int) strtof(s) == strtod(s)`.
pub fn lit(l: Lit) -> PVal {
    match l {
        Lit::Int(i) => {
            let f = i as f32;
            if f2i(f) as i64 != i as i64 {
                PVal::F(f)
            } else {
                PVal::I(i as i64)
            }
        }
        Lit::Dbl(d) => PVal::F(d as f32),
    }
}

/// Whether a file token is a Pd float atom, and its value: the lexer's float rule.
pub use crate::pdlex::pd_float_text as pd_float_atom;

/// C's `%g` (precision 6) of a float, as Pd's `atom_string` writes a number atom into expr's text.
pub fn fmt_g(x: f32) -> String {
    let x = x as f64;
    if x == 0.0 {
        return if x.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    if x.is_nan() {
        return if x.is_sign_negative() {
            "-nan".into()
        } else {
            "nan".into()
        };
    }
    if x.is_infinite() {
        return if x < 0.0 { "-inf".into() } else { "inf".into() };
    }
    let e = format!("{:.5e}", x);
    let (m, ex) = e.split_once('e').unwrap();
    let ex: i32 = ex.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if !(-4..6).contains(&ex) {
        format!(
            "{}e{}{:02}",
            strip(m),
            if ex < 0 { '-' } else { '+' },
            ex.abs()
        )
    } else {
        strip(&format!("{:.*}", (5 - ex).max(0) as usize, x))
    }
}

/// What a bare name ([`VarKind::N`]) of a control `expr` reads in vanilla Pd (`max_ex_var`, x_vexp_if.c).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PdName {
    /// The float its `value` boxes share (`value_getfloat`).
    Val(f32),
    /// No `value` box has the name: an int 0, and Pd posts "no such var" ([`PdCtx::novar`]).
    Missing,
    /// `sys_idx`: the sample index, an int 0 in a control `expr` (`expr_bang` evaluates at index 0).
    Idx,
}

/// The name Pd reads as the sample index before any `value` (`max_ex_var`).
pub const SYS_IDX: &str = "sys_idx";

/// A store into a name no `value` box has: Pd posts "no such var" and abandons the rest of the expression
/// (`eval_store` returns no node).
pub const PD_EXPR_STORE_NOVAR: &str =
    "a `=` store into a name no `value` box of the patch has (Pd posts \"no such \
     var\" and abandons the expression): not built for vanilla Pd's control expr in this mode";

/// Pd's `exp_string` of a box (`binbuf_gettext` of its atoms, [`fmt_g`] numbers already): the atoms joined by
/// spaces, a `,` / `;` atom closing up to the atom before it, a space after a `,` and a newline after a `;`, the
/// trailing space dropped. `atoms` are the file's (a `\,` / `\;` is a separator atom).
pub fn exp_string(atoms: &[String]) -> String {
    let mut s = String::new();
    for a in atoms {
        let (sep, text) = match a.as_str() {
            "\\," | "," => (Some(' '), ","),
            "\\;" | ";" => (Some('\n'), ";"),
            t => (None, t),
        };
        if sep.is_some() && s.ends_with(' ') {
            s.pop();
        }
        s.push_str(text);
        s.push(sep.unwrap_or(' '));
    }
    if s.ends_with(' ') {
        s.pop();
    }
    s
}

/// The two lines Pd's `ex_error` posts for a read of a name with no `value` box (`max_ex_var`): `expr: '<box
/// text>'` and `no such var '<name>'`, each as the words of an `error` print. `None` when the box text holds a
/// newline (a `;` atom) or a backslash, which a print line does not carry.
pub fn novar_post(text: &str, name: &str) -> Option<[Vec<String>; 2]> {
    if text.contains(['\n', '\\']) || text.contains("  ") {
        return None;
    }
    let first = format!("expr: '{}'", text);
    let second = format!("no such var '{}'", name);
    Some([first, second].map(|l| l.split(' ').map(str::to_string).collect()))
}

/// `e` with every bare name bound for the run-time control queue: a name `slot` maps to `Some(k)` reads the
/// inlet-like float slot `$fk` (the queue loads the name's `value` cell there); `sys_idx` and a name with no
/// `value` box read an int 0 (`slot` gives `None`; Pd's "no such var" post is the caller's).
pub fn bind_names(e: &Ex, names: &[String], slot: &dyn Fn(u32) -> Option<u32>) -> Ex {
    let b = |x: &Ex| bind_names(x, names, slot);
    match e {
        Ex::Var {
            kind: VarKind::N,
            n,
            loc,
            ..
        } => match slot(*n).filter(|_| names[*n as usize - 1] != SYS_IDX) {
            Some(k) => Ex::Var {
                kind: VarKind::F,
                n: k,
                idx: None,
                loc: *loc,
            },
            None => Ex::Num {
                lit: Lit::Int(0),
                loc: *loc,
            },
        },
        Ex::Num { .. } | Ex::Var { .. } => e.clone(),
        Ex::Un { op, e: x, loc } => Ex::Un {
            op: *op,
            e: Box::new(b(x)),
            loc: *loc,
        },
        Ex::Bin { op, l, r, loc } => Ex::Bin {
            op: *op,
            l: Box::new(b(l)),
            r: Box::new(b(r)),
            loc: *loc,
        },
        Ex::Call { f, args, loc } => Ex::Call {
            f,
            args: args.iter().map(b).collect(),
            loc: *loc,
        },
    }
}

/// The reads of the bare names `pick` selects that `e` makes whatever its inputs, in Pd's evaluation order (left
/// operand first, a call's arguments in order): `Err` with the location of a selected read inside an `if` branch
/// (`ex_if` evaluates one branch, known only at run time).
pub fn name_reads(e: &Ex, pick: &dyn Fn(u32) -> bool) -> Result<Vec<u32>, Loc> {
    fn go(e: &Ex, pick: &dyn Fn(u32) -> bool, out: &mut Vec<u32>, cond: bool) -> Result<(), Loc> {
        match e {
            Ex::Var {
                kind: VarKind::N,
                n,
                loc,
                ..
            } if pick(*n) => {
                if cond {
                    return Err(*loc);
                }
                out.push(*n);
                Ok(())
            }
            Ex::Num { .. } | Ex::Var { .. } => Ok(()),
            Ex::Un { e: x, .. } => go(x, pick, out, cond),
            Ex::Bin { l, r, .. } => {
                go(l, pick, out, cond)?;
                go(r, pick, out, cond)
            }
            Ex::Call { f, args, .. } => args
                .iter()
                .enumerate()
                .try_for_each(|(i, a)| go(a, pick, out, cond || (*f == "if" && i > 0))),
        }
    }
    let mut out = Vec::new();
    go(e, pick, &mut out, false)?;
    Ok(out)
}

/// One evaluation's side effects: whether a zero divisor was met (Pd's `ex_dzdetect`).
#[derive(Default, Debug)]
pub struct PdCtx {
    pub(crate) dz: bool,
    /// What each bare name of the box ([`super::ExprBox::names`], by index) reads.
    pub names: Vec<PdName>,
    /// The names (1-based indices) read with no `value` box, in evaluation order: one "no such var" post each.
    pub novar: Vec<u32>,
    /// At run time (the queue's reference machine): the `idiv` traps get defined results instead of an `Err`.
    pub(crate) rt: bool,
}

// The host libm in double (glibc in the pinned container, the libm the plibpd driver links libpd.a with).
extern "C" {
    fn acos(x: f64) -> f64;
    fn acosh(x: f64) -> f64;
    fn asin(x: f64) -> f64;
    fn asinh(x: f64) -> f64;
    fn atan(x: f64) -> f64;
    fn atanh(x: f64) -> f64;
    fn atan2(y: f64, x: f64) -> f64;
    fn cbrt(x: f64) -> f64;
    fn ceil(x: f64) -> f64;
    fn copysign(x: f64, y: f64) -> f64;
    fn cos(x: f64) -> f64;
    fn cosh(x: f64) -> f64;
    fn erf(x: f64) -> f64;
    fn erfc(x: f64) -> f64;
    fn exp(x: f64) -> f64;
    fn expm1(x: f64) -> f64;
    fn floor(x: f64) -> f64;
    fn fmod(x: f64, y: f64) -> f64;
    fn ldexp(x: f64, e: i32) -> f64;
    fn log(x: f64) -> f64;
    fn log10(x: f64) -> f64;
    fn log1p(x: f64) -> f64;
    fn modf(x: f64, ip: *mut f64) -> f64;
    fn nearbyint(x: f64) -> f64;
    fn pow(x: f64, y: f64) -> f64;
    fn remainder(x: f64, y: f64) -> f64;
    fn rint(x: f64) -> f64;
    fn round(x: f64) -> f64;
    fn sin(x: f64) -> f64;
    fn sinh(x: f64) -> f64;
    fn sqrt(x: f64) -> f64;
    fn tan(x: f64) -> f64;
    fn tanh(x: f64) -> f64;
    fn trunc(x: f64) -> f64;
}

/// The plan-time check of a box in the pd modes: every construct is one this fold builds, and an inlet has one type.
pub fn check(exprs: &[Ex]) -> Result<(), ExprError> {
    let mut seen: Vec<(u32, VarKind)> = Vec::new();
    for e in exprs {
        let mut vs = Vec::new();
        e.vars(&mut vs);
        for (k, n, loc) in vs {
            match k {
                VarKind::F | VarKind::I => {}
                // A `value` variable is no inlet: it has no inlet type.
                VarKind::N => continue,
                _ => return Err(ExprError::at(loc, PD_EXPR_SYMBOL_REFUSAL)),
            }
            match seen.iter().find(|(m, _)| *m == n) {
                Some((_, k0)) if *k0 != k => {
                    return Err(ExprError::at(
                        loc,
                        PD_EXPR_ONE_TYPE.replace("{n}", &n.to_string()),
                    ))
                }
                Some(_) => {}
                None => seen.push((n, k)),
            }
        }
        check_nodes(e)?;
    }
    Ok(())
}

fn check_nodes(e: &Ex) -> Result<(), ExprError> {
    match e {
        Ex::Num { .. } | Ex::Var { .. } => Ok(()),
        Ex::Un { op, e: x, .. } => {
            if *op == UnOp::Plus {
                return Err(err(e, PD_EXPR_NO_UNARY_PLUS));
            }
            check_nodes(x)
        }
        Ex::Bin { l, r, .. } => {
            check_nodes(l)?;
            check_nodes(r)
        }
        Ex::Call { f, args, .. } => {
            if *f == "drem" {
                return Err(err(e, PD_EXPR_NO_DREM));
            }
            args.iter().try_for_each(check_nodes)
        }
    }
}

/// Evaluate `e` as Pd does, `args[N-1]` the float last stored into inlet N (`$iN` is its `long`).
pub fn eval(e: &Ex, args: &[f32], cx: &mut PdCtx) -> Result<PVal, ExprError> {
    Ok(match e {
        Ex::Num { lit: l, .. } => lit(*l),
        Ex::Var {
            kind: VarKind::N,
            n,
            ..
        } => match cx.names.get(*n as usize - 1) {
            // `max_ex_var`: a value's float; `sys_idx` the sample index (0 in a control expr); a name with no
            // `value` box an int 0 and Pd's "no such var" post.
            Some(PdName::Val(v)) => PVal::F(*v),
            Some(PdName::Idx) => PVal::I(0),
            Some(PdName::Missing) | None => {
                cx.novar.push(*n);
                PVal::I(0)
            }
        },
        Ex::Var { kind, n, .. } => {
            let v = args.get(*n as usize - 1).copied().unwrap_or(0.0);
            match kind {
                VarKind::F => PVal::F(v),
                VarKind::I => PVal::I(f2l(v)),
                _ => return Err(err(e, PD_EXPR_SYMBOL_REFUSAL)),
            }
        }
        Ex::Un { op, e: x, .. } => {
            let v = eval(x, args, cx)?;
            match (op, v) {
                (UnOp::Plus, _) => return Err(err(e, PD_EXPR_NO_UNARY_PLUS)),
                (UnOp::Neg, PVal::I(i)) => PVal::I(i.wrapping_neg()),
                (UnOp::Neg, PVal::F(f)) => PVal::F(-f),
                (UnOp::LNot, PVal::I(i)) => PVal::I((i == 0) as i64),
                (UnOp::LNot, v) => PVal::F(!v.truth() as i32 as f32),
                (UnOp::BNot, PVal::I(i)) => PVal::I(!i),
                (UnOp::BNot, PVal::F(f)) => PVal::F(!f2l(f) as f32),
            }
        }
        Ex::Bin { op, l, r, .. } => {
            // EVAL: the left operand, then the right one, always (no short-circuit).
            let a = eval(l, args, cx)?;
            let b = eval(r, args, cx)?;
            bin(e, *op, a, b, cx)?
        }
        Ex::Call { f, args: xs, .. } => call(e, f, xs, args, cx)?,
    })
}

/// A float comparison as the fast-math build computes it: a NaN operand is "equal" (`ucomiss` sets ZF, no parity
/// check) and unordered for `< > <= >=` (CF / ZF set: every ordered test fails).
fn fcmp(op: BinOp, x: f32, y: f32) -> bool {
    use BinOp::*;
    let nan = x.is_nan() || y.is_nan();
    match op {
        Eq => nan || x == y,
        Ne => !nan && x != y,
        Lt => !nan && x < y,
        Gt => !nan && x > y,
        Le => !nan && x <= y,
        Ge => !nan && x >= y,
        _ => unreachable!("a comparison"),
    }
}

/// C's `(int)` of an operand of the int-converting operators: a `long` keeps its low 32 bits, a float is truncated.
fn ci(v: PVal) -> i32 {
    match v {
        PVal::I(i) => i as i32,
        PVal::F(f) => f2i(f),
    }
}

fn bin(e: &Ex, op: BinOp, a: PVal, b: PVal, cx: &mut PdCtx) -> Result<PVal, ExprError> {
    use BinOp::*;
    let both_int = matches!((a, b), (PVal::I(_), PVal::I(_)));
    // The int-converting operators: `((int) ARG1) OPR ((int) ARG2)`. EVAL's INT / FLT case converts the int to
    // t_float first (`(t_float) left.ex_int`), so a long beyond 2^24 rounds before the (int).
    if matches!(op, Mod | Shl | Shr | BAnd | BOr | BXor | LAnd | LOr) {
        let (x, y) = match (a, b) {
            (PVal::I(_), PVal::F(_)) => (f2i(a.to_f32()), ci(b)),
            _ => (ci(a), ci(b)),
        };
        let r: i32 = match op {
            Mod => {
                if y == 0 {
                    cx.dz = true;
                    0
                } else if y == -1 {
                    if x == i32::MIN && !cx.rt {
                        return Err(err(
                            e,
                            "`INT_MIN % -1` traps (x86 `idiv`) in vanilla Pd's expr",
                        ));
                    }
                    0
                } else {
                    x % y
                }
            }
            Shl => x.wrapping_shl(y as u32 & 31),
            Shr => x >> (y as u32 & 31),
            BAnd => x & y,
            BOr => x | y,
            BXor => x ^ y,
            LAnd => (x != 0 && y != 0) as i32,
            LOr => (x != 0 || y != 0) as i32,
            _ => unreachable!(),
        };
        return Ok(if both_int {
            PVal::I(r as i64)
        } else {
            PVal::F(r as f32)
        });
    }
    if let (PVal::I(x), PVal::I(y)) = (a, b) {
        return Ok(PVal::I(match op {
            Add => x.wrapping_add(y),
            Sub => x.wrapping_sub(y),
            Mul => x.wrapping_mul(y),
            Div => {
                if y == 0 {
                    cx.dz = true;
                    0
                } else if y == -1 {
                    if x == i64::MIN && !cx.rt {
                        return Err(err(
                            e,
                            "`LONG_MIN / -1` traps (x86 `idiv`) in vanilla Pd's expr",
                        ));
                    }
                    x.wrapping_neg()
                } else {
                    x / y
                }
            }
            Eq => (x == y) as i64,
            Ne => (x != y) as i64,
            Lt => (x < y) as i64,
            Gt => (x > y) as i64,
            Le => (x <= y) as i64,
            Ge => (x >= y) as i64,
            _ => unreachable!(),
        }));
    }
    let (x, y) = (a.to_f32(), b.to_f32());
    Ok(PVal::F(match op {
        Add => x + y,
        Sub => x - y,
        Mul => x * y,
        Div => {
            // `ARG2 ? ARG1 / ARG2 : 0`: the divisor's truth (a NaN divisor is "zero" in the fast-math build).
            if !b.truth() {
                cx.dz = true;
                0.0
            } else {
                x / y
            }
        }
        Eq | Ne | Lt | Gt | Le | Ge => fcmp(op, x, y) as i32 as f32,
        _ => unreachable!(),
    }))
}

/// `ex_dofact` (x_vexp_fun.c: `ret *= i` from `i` down to 1 in float) as the fast-math libpd.a computes it
/// (x_vexp_fun.o `ex_fact`, disassembly in the evidence): n <= 5 in sequence; n > 5 in four lanes {n, n-1, n-2, n-3}
/// (`mulps`, each lane a sequential product, lanes stepping by 4) for n / 4 rounds, the lanes reduced as
/// `(l0 * l2) * (l1 * l3)`, then the n % 4 values left multiplied in descending order.
pub fn dofact(i: i32) -> f32 {
    if i <= 0 {
        return 1.0;
    }
    if i > 34 {
        return f32::INFINITY;
    }
    if i <= 5 {
        let mut r = 1.0f32;
        for k in (1..=i).rev() {
            r *= k as f32;
        }
        return r;
    }
    let mut acc = [1.0f32; 4];
    let mut lane = [i, i - 1, i - 2, i - 3];
    for _ in 0..(i >> 2) {
        for l in 0..4 {
            acc[l] *= lane[l] as f32;
            lane[l] -= 4;
        }
    }
    let mut r = (acc[0] * acc[2]) * (acc[1] * acc[3]);
    for k in (1..=(i & 3)).rev() {
        r *= k as f32;
    }
    r
}

fn call(e: &Ex, f: &str, xs: &[Ex], args: &[f32], cx: &mut PdCtx) -> Result<PVal, ExprError> {
    if f == "if" {
        // ex_if: the condition, then ONE branch, whose value and type are the result.
        let c = eval(&xs[0], args, cx)?.truth();
        return eval(&xs[if c { 1 } else { 2 }], args, cx);
    }
    let vs: Vec<PVal> = xs
        .iter()
        .map(|x| eval(x, args, cx))
        .collect::<Result<_, _>>()?;
    let a = vs[0];
    let d = a.to_f64();
    let db = || vs[1].to_f64();
    let is_int = matches!(a, PVal::I(_));
    // fltret = 0 functions: an int for int arguments.
    match f {
        "isinf" | "isnan" | "finite" => {
            // The fast-math build folds isinf / isnan to 0 and isfinite to 1 (ex_isinf / ex_isnan / ex_finite).
            let c = (f == "finite") as i32;
            return Ok(if is_int {
                PVal::I(c as i64)
            } else {
                PVal::F(c as f32)
            });
        }
        "int" => {
            // toint: `(int) x` (a long keeps its low 32 bits).
            return Ok(match a {
                PVal::I(i) => PVal::I(i as i32 as i64),
                PVal::F(x) => PVal::F(f2i(x) as f32),
            });
        }
        "abs" => {
            return Ok(match a {
                PVal::I(i) => PVal::I(d2i((i as f64).abs()) as i64),
                PVal::F(x) => PVal::F(x.abs()),
            });
        }
        "min" | "max" => {
            // `#define min(x,y) (x > y ? y : x)` / `max(x,y) (x > y ? x : y)` on doubles.
            let (x, y) = (d, db());
            let gt = !(x.is_nan() || y.is_nan()) && x > y;
            let r = match (f, gt) {
                ("min", true) | ("max", false) => y,
                _ => x,
            };
            return Ok(match (a, vs[1]) {
                (PVal::I(_), PVal::I(_)) => PVal::I(d2i(r) as i64),
                _ => PVal::F(r as f32),
            });
        }
        "float" => return Ok(PVal::F(a.to_f32())),
        "fact" => {
            let n = match a {
                PVal::I(i) => i as i32,
                PVal::F(x) => f2i(x),
            };
            return Ok(PVal::F(dofact(n)));
        }
        _ => {}
    }
    // fltret = 1: `(t_float) func((double) x ...)`.
    // SAFETY: plain libm calls on doubles (modf writes a local).
    let r = unsafe {
        match f {
            "acos" => acos(d),
            "acosh" => acosh(d),
            "asin" => asin(d),
            "asinh" => asinh(d),
            "atan" => atan(d),
            "atan2" => atan2(d, db()),
            "atanh" => atanh(d),
            "cbrt" => cbrt(d),
            "ceil" => ceil(d),
            "copysign" => copysign(d, db()),
            "cos" => cos(d),
            "cosh" => cosh(d),
            "erf" => erf(d),
            "erfc" => erfc(d),
            "exp" => exp(d),
            "expm1" => expm1(d),
            "floor" => floor(d),
            "fmod" => fmod(d, db()),
            "imodf" => {
                let mut ip = 0.0f64;
                modf(d, &mut ip);
                ip
            }
            "modf" => {
                let mut ip = 0.0f64;
                modf(d, &mut ip)
            }
            "ldexp" => ldexp(d, ci(vs[1])),
            "ln" | "log" => log(d),
            "log10" => log10(d),
            "log1p" => log1p(d),
            "nearbyint" => nearbyint(d),
            "pow" => pow(d, db()),
            "remainder" => remainder(d, db()),
            "rint" => rint(d),
            "round" => round(d),
            "sin" => sin(d),
            "sinh" => sinh(d),
            "sqrt" => sqrt(d),
            "tan" => tan(d),
            "tanh" => tanh(d),
            "trunc" => trunc(d),
            "drem" => return Err(err(e, PD_EXPR_NO_DREM)),
            other => {
                return Err(err(
                    e,
                    format!("the function `{}`: {}", other, PD_EXPR_NOT_BUILT),
                ))
            }
        }
    };
    Ok(PVal::F(r as f32))
}

/// `e` at RUN TIME on the control queue's reference machine (pd modes): [`eval`]'s value as the
/// `t_float` Pd outputs. The x86 `idiv` traps get the defined results the queue's IR computes (`LONG_MIN / -1` is
/// `LONG_MIN`, `x % -1` is 0).
pub fn eval_rt(e: &Ex, args: &[f32]) -> f32 {
    let mut cx = PdCtx {
        rt: true,
        ..PdCtx::default()
    };
    match eval(e, args, &mut cx) {
        Ok(v) => v.to_f32(),
        Err(_) => 0.0,
    }
}

/// A Pd expr value's type, where it is static.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PTy {
    I,
    F,
}

/// The static Pd type of `e`; `None` for an `if` whose branches differ (its type is the chosen branch's).
pub(crate) fn pty(e: &Ex) -> Option<PTy> {
    let both = |a: Option<PTy>, b: Option<PTy>| match (a?, b?) {
        (PTy::I, PTy::I) => Some(PTy::I),
        _ => Some(PTy::F),
    };
    match e {
        Ex::Num { lit: l, .. } => Some(match lit(*l) {
            PVal::I(_) => PTy::I,
            PVal::F(_) => PTy::F,
        }),
        // A `value` read (`VarKind::N`) is a float.
        Ex::Var { kind, .. } => Some(if *kind == VarKind::I { PTy::I } else { PTy::F }),
        Ex::Un { e: x, .. } => pty(x),
        Ex::Bin { l, r, .. } => both(pty(l), pty(r)),
        Ex::Call { f, args, .. } => match *f {
            "isinf" | "isnan" | "finite" | "int" | "abs" => pty(&args[0]),
            "min" | "max" => both(pty(&args[0]), pty(&args[1])),
            "if" => {
                let (a, b) = (pty(&args[1])?, pty(&args[2])?);
                if a == b {
                    Some(a)
                } else {
                    None
                }
            }
            _ => Some(PTy::F),
        },
    }
}

/// The text of the queue's refusal of an `if` whose branches have different Pd types below the top of an expression.
pub(crate) const PD_EXPR_IF_MIXED: &str = "an `if` whose branches have different types (an int and a float) inside an \
     expression is not built on the run-time control queue for vanilla Pd's expr (its type is the chosen branch's)";

/// The plan-time check of a pd-mode expression the run-time control queue lowers: every `if` below the
/// top (or below a top-level `if`'s branches) has one static type.
pub fn check_rt(e: &Ex) -> Result<(), ExprError> {
    fn inner(e: &Ex, top: bool) -> Result<(), ExprError> {
        match e {
            Ex::Num { .. } | Ex::Var { .. } => Ok(()),
            Ex::Un { e: x, .. } => inner(x, false),
            Ex::Bin { l, r, .. } => {
                inner(l, false)?;
                inner(r, false)
            }
            Ex::Call { f, args, .. } => {
                if *f == "if" {
                    if !top && pty(e).is_none() {
                        return Err(err(e, PD_EXPR_IF_MIXED));
                    }
                    inner(&args[0], false)?;
                    inner(&args[1], top)?;
                    return inner(&args[2], top);
                }
                args.iter().try_for_each(|x| inner(x, false))
            }
        }
    }
    inner(e, true)
}
