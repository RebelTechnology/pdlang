//! Control binops / unops: classification, creation args and compile-time evaluation (hvcc's HvControlBinop / HvControlUnop).

use super::{
    c_float_literal, cerr, Arg, Node, NodeKind, PD_DBTOPOW, PD_DBTORMS, PD_FTOM, PD_MTOF,
    PD_POWTODB, PD_RMSTODB,
};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};

#[cfg(test)]
#[path = "pdlog_tests.rs"]
mod pdlog_tests;

/// hvcc's control binops lowered on the static schedule
/// (`HLangBinop.py` -> `__add`/`__add_k` ..., `ControlBinop.py`, `HvControlBinop.c`),
/// and `div` (`libs/pd/div.pd` -> `@hv_obj __intdiv \$1`, the same `cBinop`
/// machinery with `HV_BINOP_INT_DIV`). The rest of hvcc's control
/// `BinopType` reachable from a Pd spelling (pd2hv `PdBinopObject` +
/// `HLangBinop.__HEAVY_DICT`, docs/DESIGN-control-runtime.md section 10), and
/// `atan2` (`libs/pd/atan2.pd` -> `@hv_obj __atan2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    IntDiv,
    /// `mod` -> `__unimod` -> `HV_BINOP_MOD_UNIPOLAR`.
    ModUni,
    /// `%` -> `__bimod` -> `HV_BINOP_MOD_BIPOLAR`.
    ModBi,
    /// `<<` -> `__shiftleft`.
    Shl,
    /// `>>` -> `__shiftright`.
    Shr,
    /// `&` -> `__and` (bitwise).
    BitAnd,
    /// `|` -> `__or` (bitwise).
    BitOr,
    Eq,
    Neq,
    /// `&&` -> `__logand`.
    LogAnd,
    /// `||` -> `__logor`.
    LogOr,
    Lt,
    Lte,
    Gt,
    Gte,
    Max,
    Min,
    Pow,
    /// `atan2` (`libs/pd/atan2.pd`: both abstraction inlets wired, so always the
    /// stateful `__atan2`, `cBinop_init(.., 1.0f)` from heavy.ir.json `y` = 1).
    Atan2,
    /// Pd 0.56-5's x_arithmetic.c binops (libpd / pdlang mode only, [`pd_binop`]), as
    /// libpd.a's `-ffast-math` x_arithmetic.o computes them.
    /// `binop3_div_bang`: `n2 = |(int) f2|` (0 -> 1), `n1 = (int) f1`, `n1 < 0 ? n1 - (n2 - 1) : n1`, then `n1 / n2`
    /// (the floor of the quotient).
    PdIntDiv,
    /// `binop3_mod_bang`: `n2 = |(int) f2|` (0 -> 1), `r = (int) f1 % n2`, `r < 0 ? r + n2 : r`.
    PdModUni,
    /// `binop1_pow_bang`: `powf(f1, f2)`, except 0 when `f1 == 0` (or NaN) and `!(f2 >= 0)`, or `f1 < 0` and
    /// `f2 - (float)(int) f2 != 0` (a non-integer exponent).
    PdPow,
    /// `atan2_bang`: `(f1 == 0 || NaN) && (f2 == 0 || NaN) ? f2 : atan2f(f1, f2)`; a bare `[atan2]`'s f2 is 0.
    PdAtan2,
    /// `binop1_max_float` (`maxss f2` on the incoming float): `f1 > f2 ? f1 : f2`, so a NaN on either side and equal
    /// zeros of either sign give the right operand. `binop1_max_bang` loads f2 first (`maxss f1`): the same form with
    /// the operands swapped ([`pd_bang_swaps`]).
    PdMax,
    /// `binop1_min_float` (`minss f2`): `f1 < f2 ? f1 : f2`; `binop1_min_bang` swaps the operands ([`pd_bang_swaps`]).
    PdMin,
    /// `binop2_la_bang`: `(int) f1 && (int) f2`.
    PdLogAnd,
    /// `binop2_lo_bang`: `(int) f1 || (int) f2`.
    PdLogOr,
    /// Pd's `[log]` (libpd / pdlang mode only, [`binop_of_mode`]: hvcc's `log` is a one-inlet unop), a binop1 class
    /// with the base in f2 (its right inlet, its creation argument, default 0). `binop1_log_bang` as libpd.a's
    /// x_arithmetic.o computes it: `0 >= f1` (`comiss`, false for a NaN) -> -1000; else `0 >= f2` -> `logf(f1)`;
    /// else `logf(f1) / logf(f2)` (`divss`: a base of 1 divides by 0).
    PdLog,
}

/// The op a binop evaluates with in libpd / pdlang mode (`pd` = `compat.follows_pd()`):
/// Pd's rule where x_arithmetic.c differs from hvcc's `cBinop_perform_op`, else `op` itself (`+ - * < <= > >= ==
/// != % & | << >>` agree: `%` guards `n2 == 0` and `n2 == -1` with 0, which hvcc's `ik == 0 ? 0 : f % ik` gives
/// too). `/` is kept as hvcc's: Pd's `binop1_div_bang` (`f2 == 0 or NaN ? f2 : f1 / f2`) differs only in giving
/// -0 for a -0 divisor (hvcc +0), left as is so the range / bounds rules on `/` still apply. hvcc mode is
/// unchanged.
pub(crate) fn pd_binop(op: BinOp, pd: bool) -> BinOp {
    if !pd {
        return op;
    }
    match op {
        BinOp::IntDiv => BinOp::PdIntDiv,
        BinOp::ModUni => BinOp::PdModUni,
        BinOp::Pow => BinOp::PdPow,
        BinOp::Atan2 => BinOp::PdAtan2,
        BinOp::Max => BinOp::PdMax,
        BinOp::Min => BinOp::PdMin,
        BinOp::LogAnd => BinOp::PdLogAnd,
        BinOp::LogOr => BinOp::PdLogOr,
        o => o,
    }
}

/// Whether a pd-mode binop's bang entry (`binop1_bang`: `f1 op f2` from the stored operands) evaluates `op` with its
/// operands swapped: x_arithmetic.c's `max` / `min` bang loads f2 into the register and takes f1 as the memory
/// operand of `maxss` / `minss`, the float entry the other way round, and the instruction returns its memory operand
/// for a NaN or two equal zeros. Every other pd op has one form for both entries.
pub(crate) fn pd_bang_swaps(op: BinOp) -> bool {
    matches!(op, BinOp::PdMax | BinOp::PdMin)
}

/// The unop a unop evaluates with in libpd / pdlang mode: Pd's `exp` (a constant above
/// 87.3365, no clamp operand); the others agree with hvcc's (`sqrt abs wrap sin cos atan` are the same expression
/// in x_arithmetic.o; `tan`'s `cosf(f) == 0` guard is never true for a float). Pd's `log` is a binop there
/// ([`BinOp::PdLog`], [`unop_of_mode`]).
pub(crate) fn pd_unop(op: UnOp, pd: bool) -> UnOp {
    match op {
        UnOp::Exp if pd => UnOp::PdExp,
        o => o,
    }
}

/// x86's `cvttss2si` (libpd.a's `(int) f`): truncation, `INT_MIN` for NaN or outside the
/// int range. The pd-mode run-time ops use it so they match the x86 libpd reference everywhere (C leaves it
/// undefined; the compile-time path refuses those operands instead, [`c_int`]).
pub(crate) fn x86_cvtt(x: f32) -> i32 {
    if (-2147483648.0..2147483648.0).contains(&x) {
        x as i32
    } else {
        i32::MIN
    }
}

/// `binop3_div_bang` on two ints (wrapping where x86 wraps; `n2` is never 0 or -1).
pub(crate) fn pd_intdiv_i(n1: i32, n2: i32) -> i32 {
    let n2 = if n2 < 0 {
        n2.wrapping_neg()
    } else if n2 == 0 {
        1
    } else {
        n2
    };
    let n1 = if n1 < 0 {
        n1.wrapping_sub(n2.wrapping_sub(1))
    } else {
        n1
    };
    n1.wrapping_div(n2)
}

/// `binop3_mod_bang` on two ints.
pub(crate) fn pd_mod_i(n1: i32, n2: i32) -> i32 {
    let n2 = if n2 < 0 {
        n2.wrapping_neg()
    } else if n2 == 0 {
        1
    } else {
        n2
    };
    let r = n1.wrapping_rem(n2);
    if r < 0 {
        r.wrapping_add(n2)
    } else {
        r
    }
}

/// `binop1_pow_bang`'s test (with `fi` = `(int) f2`): is `powf(f1, f2)` taken? The
/// comparisons are `comiss` (`je` is true for equal or unordered).
pub(crate) fn pd_pow_takes(f1: f32, f2: f32, fi: i32) -> bool {
    if f1 == 0.0 || f1.is_nan() {
        f2 >= 0.0
    } else if f1 > 0.0 {
        true
    } else {
        let d = f2 - fi as f32;
        d == 0.0 || d.is_nan()
    }
}

/// `exp_float`'s constant above `MAXLOG` (`.LC3` of x_arithmetic.o, `expf(87.3365)` as
/// Pd's float literal) and the `MAXLOG` it compares against in double (`.LC4`).
pub const PD_EXP_MAX_BITS: u32 = 0x7e7f_fd34;
pub const PD_MAXLOG_BITS: u64 = 0x4055_d589_374b_c6a8;

/// The binop of a class name, if lowered.
pub(crate) fn binop_of(name: &str) -> Option<BinOp> {
    Some(match name {
        "+" => BinOp::Add,
        "-" => BinOp::Sub,
        "*" => BinOp::Mul,
        "/" => BinOp::Div,
        "div" => BinOp::IntDiv,
        "mod" => BinOp::ModUni,
        "%" => BinOp::ModBi,
        "<<" => BinOp::Shl,
        ">>" => BinOp::Shr,
        "&" => BinOp::BitAnd,
        "|" => BinOp::BitOr,
        "==" => BinOp::Eq,
        "!=" => BinOp::Neq,
        "&&" => BinOp::LogAnd,
        "||" => BinOp::LogOr,
        "<" => BinOp::Lt,
        "<=" => BinOp::Lte,
        ">" => BinOp::Gt,
        ">=" => BinOp::Gte,
        "max" => BinOp::Max,
        "min" => BinOp::Min,
        "pow" => BinOp::Pow,
        "atan2" => BinOp::Atan2,
        _ => return None,
    })
}

/// [`binop_of`] in the mode `pd` (`compat.follows_pd()`): Pd's `log` is a binop (a base inlet, a creation-argument
/// base, a bang method: [`BinOp::PdLog`]), hvcc's the one-inlet unop of `libs/pd/log.pd` ([`unop_of_mode`]).
pub(crate) fn binop_of_mode(name: &str, pd: bool) -> Option<BinOp> {
    if pd && name == "log" {
        return Some(BinOp::PdLog);
    }
    binop_of(name)
}

/// [`unop_of`] in the mode `pd`: every unop but Pd's `log`, which is a binop there ([`binop_of_mode`]).
pub(crate) fn unop_of_mode(name: &str, pd: bool) -> Option<UnOp> {
    if pd && name == "log" {
        return None;
    }
    unop_of(name)
}

/// Pd's `binop1_log_bang` on its two operands ([`BinOp::PdLog`]).
pub(crate) fn pd_log2(f1: f32, f2: f32) -> f32 {
    if 0.0 >= f1 {
        -1000.0
    } else if 0.0 >= f2 {
        f1.ln()
    } else {
        f1.ln() / f2.ln()
    }
}

/// The no-creation-arg `k`. pd2hv `PdBinopObject.validate_configuration` sets
/// `self.__k = 0.0` when there is no arg and `to_hv` passes `{"k": self.__k}`
/// EXPLICITLY, so heavy.lang.json's defaults (`/` 1, `mod` / `%` 1) are never
/// used: hvcc generates `cBinop_k_onMessage(_c, NULL, HV_BINOP_DIVIDE, 0.0f, ..)`
/// for a bare `[/]`, not 1. The two abstractions take theirs from the abstraction:
/// `libs/pd/div.pd` `@hv_arg \$1 k float 1 false`, `libs/pd/atan2.pd` a bare
/// `@hv_obj __atan2` (heavy.ir.json `__atan2` `y` default 1).
fn binop_default(op: BinOp) -> f32 {
    match op {
        BinOp::IntDiv | BinOp::Atan2 => 1.0,
        _ => 0.0,
    }
}

/// Is this binop always hvcc's stateful form? `div` / `atan2` are abstractions
/// whose inner `__intdiv` / `__atan2` has both inlets wired.
pub(super) fn binop_always_stateful(op: BinOp) -> bool {
    matches!(op, BinOp::IntDiv | BinOp::Atan2)
}

/// The PdBinopObject binops whose creation args pdlang
/// reads exactly as pd2hv does: `k = float(obj_args[0])`, a
/// first arg that Python's `float()` rejects WARNS and gives `k = 0.0`, and every
/// arg after the first is dropped. `min` / `max` keep their refusal. `& | && || << >>` are PdBinopObjects too.
pub(super) fn binop_args_pd2hv(op: BinOp) -> bool {
    use BinOp::*;
    matches!(
        op,
        Add | Sub
            | Mul
            | Div
            | ModUni
            | ModBi
            | Pow
            | Eq
            | Neq
            | Lt
            | Lte
            | Gt
            | Gte
            | BitAnd
            | BitOr
            | LogAnd
            | LogOr
            | Shl
            | Shr
    )
}

/// Binops whose args after the first are dropped by hvcc: the
/// PdBinopObject ones above (`obj_args[1:]` are never read) and `div`
/// (`libs/pd/div.pd` reads only `$1`). A non-number `div` arg stays refused:
/// hvcc rejects it (`__intdiv` cannot convert `k`). Pd's `log` (pd modes only) reads its first arg as an
/// `A_DEFFLOAT` and drops the rest (`pd_typedmess` never checks for leftover args, src/m_class.c).
fn binop_drops_extra_args(op: BinOp) -> bool {
    binop_args_pd2hv(op) || op == BinOp::IntDiv || op == BinOp::PdLog
}

/// Would Python's `float(s)` accept `s`? pdlang's parser makes a `Sym` only of a
/// token Rust's `f64::from_str` rejects; Python additionally accepts `_` between
/// two digits (`1_0` = 10). `None` = not known (a non-ASCII token, where Python
/// also takes Unicode digits, or an unresolved `$` arg): never guessed.
pub(super) fn py_float_accepts(s: &str) -> Option<bool> {
    if !s.is_ascii() || s.contains('$') {
        return None;
    }
    let t = s.trim_matches(|c: char| c.is_ascii_whitespace());
    let b = t.as_bytes();
    let unders_ok = b.iter().enumerate().all(|(i, c)| {
        *c != b'_'
            || (i > 0 && i + 1 < b.len() && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit())
    });
    Some(unders_ok && t.replace('_', "").parse::<f64>().is_ok())
}

/// The non-number first creation arg hvcc's PdBinopObject
/// replaces with 0 (warning `"<arg>" cannot be resolved to a number. Defaulting to
/// zero.`, K03), if this node has one.
fn binop_bf5_arg(n: &Node, op: BinOp) -> Option<&str> {
    if !binop_args_pd2hv(op) {
        return None;
    }
    match n.args.first() {
        Some(Arg::Sym(s)) if py_float_accepts(s) == Some(false) => Some(s.as_str()),
        _ => None,
    }
}

/// hvcc's compile-time WARNING for a non-number binop arg
/// (K05: a warning, the build goes on), as a pdlang `binop-argument` warning.
pub(crate) fn binop_arg_warning(n: &Node) -> Option<super::Warning> {
    if n.kind != NodeKind::Object {
        return None;
    }
    let op = binop_of(&n.name)?;
    binop_bf5_arg(n, op).map(|s| {
        super::Warning::new(
            super::warn::BINOP_ARGUMENT,
            Some(n.index),
            cerr::<String>(
                n,
                &format!(
                    "\"{}\" cannot be resolved to a number. Defaulting to zero.",
                    s
                ),
            ),
        )
    })
}

/// The cold-inlet initial value: `cBinop_init(&o, {float(k)}f)` /
/// `cBinop_k_onMessage(..., {float(k)}f, ...)` (`ControlBinop.py`).
pub(crate) fn binop_arg(n: &Node, op: BinOp) -> Result<f32, Diag> {
    if op == BinOp::Atan2 {
        // libs/pd/atan2.pd has no `\$1`: every
        // creation arg is dropped, unread and unconverted (no warning); k = the
        // `__atan2` IR default 1.
        return Ok(binop_default(op));
    }
    // A symbol argument whose text Rust's parse reads as a number (`inf`, `nan`, `+5`) comes only from the pd modes'
    // reading of the file (hvcc's makes it a number), where Pd does not create the box.
    if matches!(n.args.first(), Some(Arg::Sym(s)) if s.parse::<f64>().is_ok()) {
        return Err(pd_binop_arg_refusal(n));
    }
    if binop_bf5_arg(n, op).is_some() {
        // BF-5: `float(obj_args[0])` raises -> k = 0.0 (the warning: binop_arg_warning).
        return Ok(0.0);
    }
    match n.args.as_slice() {
        [] => Ok(binop_default(op)),
        [Arg::Num(v)] => Ok(c_float_literal(*v)),
        // BF-7: only obj_args[0] / `$1` is read.
        [Arg::Num(v), _, ..] if binop_drops_extra_args(op) => Ok(c_float_literal(*v)),
        _ => Err(cerr::<Diag>(
            n,
            "a control binop needs no creation arg or one number (other args are not verified)",
        )
        .code(Code::BadArgument)),
    }
}

/// [`binop_arg`] in the mode `pd` (`compat.follows_pd()`): Pd's `atan2_new` takes no
/// creation arg and starts with f2 = 0 (`movq $0, 0x30(%rbx)` zeroes f1 and f2), not hvcc's 1. A symbol first
/// argument fails the box's creation ([`pd_binop_symbol_arg`]). Every other binop's creation arg is the same
/// (`div` / `mod`'s 0 means 1 in both).
pub(crate) fn binop_arg_mode(n: &Node, op: BinOp, pd: bool) -> Result<f32, Diag> {
    if pd && op == BinOp::Atan2 {
        return Ok(0.0);
    }
    if pd && pd_binop_symbol_arg(n, op) {
        return Err(pd_binop_arg_refusal(n));
    }
    binop_arg(n, op)
}

/// Whether a pd-mode control binop's first creation argument is a symbol Pd refuses: every binop but `atan2` is
/// created with one `A_DEFFLOAT` (src/x_arithmetic.c:759-903 at f009fd8d, `log` included), and `pd_typedmess` fails
/// a symbol there (src/m_class.c:1112-1124: "bad arguments for message '+' to object 'objectmaker'"), so Pd does not
/// create the box; the arguments after the first are not read. `atan2` declares none and ignores any
/// (x_arithmetic.c:930-931). A `$`-led argument is a dollar the abstraction's arguments fill, read as before.
pub(crate) fn pd_binop_symbol_arg(n: &Node, op: BinOp) -> bool {
    op != BinOp::Atan2 && matches!(n.args.first(), Some(Arg::Sym(s)) if !s.starts_with('$'))
}

/// The refusal of a control binop whose first creation argument is a symbol, in the pd modes ([`pd_binop_symbol_arg`]).
fn pd_binop_arg_refusal(n: &Node) -> Diag {
    cerr::<Diag>(
        n,
        &format!(
            "`{}` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)",
            n.name
        ),
    ).code(Code::BadArgument)
}

/// C's `(int) f` where it is defined (|f| < 2^31, not NaN); `None` = UB.
pub(super) fn c_int(f: f32) -> Option<i32> {
    if f.is_nan() || !(-2147483648.0..2147483648.0).contains(&(f as f64)) {
        None
    } else {
        Some(f as i32)
    }
}

fn int_of(v: f32, what: &str) -> Result<i32, Diag> {
    c_int(v).ok_or_else(|| {
        diag!("`(int) {}` (the {}) is undefined in C", v, what).code(Code::HvccUndefined)
    })
}

/// A shift count `(int) k`: C is undefined outside 0..=31 (and x86 / wasm mask
/// it to 5 bits while ARM uses the low byte, so the targets disagree).
fn shift_count(k: f32) -> Result<u32, Diag> {
    let c = int_of(k, "shift count")?;
    if !(0..=31).contains(&c) {
        return Err(diag!(
            "the shift count `(int) {}` = {} is outside 0..31: undefined in C (x86 / wasm mask it, \
             ARM does not)",
            k, c
        )
        .code(Code::HvccUndefined));
    }
    Ok(c as u32)
}

/// `hv_max_f` / `hv_min_f` = libm `fmaxf` / `fminf` (HvUtils.h:234-235). For a
/// +0 / -0 pair the result is libm-defined (glibc's generic `fmaxf(-0, +0)` is
/// -0, musl's +0), so that pair is refused.
fn max_min(f: f32, k: f32, max: bool) -> Result<f32, Diag> {
    if f == 0.0 && k == 0.0 && f.is_sign_negative() != k.is_sign_negative() {
        return Err(diag!(
            "`{}({}, {})` of a +0 / -0 pair is libm-defined (glibc and musl differ)",
            if max { "fmaxf" } else { "fminf" },
            f,
            k
        )
        .code(Code::HvccUndefined));
    }
    Ok(if max { f.max(k) } else { f.min(k) })
}

/// `cBinop_perform_op` (`HvControlBinop.c:24-61`), in f32, op for op:
/// `f + k`, `f - k`, `f * k`, `(k != 0.0f) ? (f/k) : 0.0f`,
/// `ik = (int) k; (ik != 0) ? (float) (((int) f) / ik) : 0.0f`,
/// `%`: `ik = (int) k; (ik != 0) ? (float) (((int) f) % ik) : 0.0f`,
/// `mod`: `f = (k == 0.0f) ? 0.0f : (float) ((int) f % (int) k); (f < 0.0f) ? f +
/// fabsf(k) : f`, `(float) (((int) f) << ((int) k))`, `>>`, `&`, `|` on the int
/// casts, the comparisons `(f OP k) ? 1.0f : 0.0f`, `&&` `((f == 0.0f) || (k ==
/// 0.0f)) ? 0.0f : 1.0f`, `||` `((f == 0.0f) && (k == 0.0f)) ? 0.0f : 1.0f`,
/// `fmaxf`, `fminf`, `(f > 0.0f) ? powf(f, k) : 0.0f`, `((f == 0.0f) && (k ==
/// 0.0f)) ? 0.0f : atan2f(f, k)`.
/// `Err` where the C is undefined (an out-of-range float -> int, an int `/` or `%`
/// overflow or by zero, a shift count outside 0..31), libm-defined (a +0 / -0
/// `fmaxf` / `fminf`), or the result is a NaN (its sign / payload is
/// target-defined: x86 SSE makes a negative default NaN that glibc prints `-nan`,
/// wasm a positive one). `<<` of a negative / overflowing int is computed as
/// two's complement (gcc documents that semantics; clang / emcc emit the same
/// `shl`); `>>` of a negative int is arithmetic (gcc / clang).
pub(crate) fn binop_eval(op: BinOp, f: f32, k: f32) -> Result<f32, Diag> {
    let r = binop_eval_raw(op, f, k)?;
    if r.is_nan() {
        return Err(Diag::from(binop_nan_text(op, f, k)).code(Code::HvccUndefined));
    }
    Ok(r)
}

/// The refusal of a compile-time NaN binop result (its sign / payload is target-defined).
pub(super) fn binop_nan_text(op: BinOp, f: f32, k: f32) -> String {
    format!(
        "the control binop result {:?}({}, {}) is NaN: its sign / payload is target-defined",
        op, f, k
    )
}

/// The six comparisons. `(f OP k) ? 1.0f : 0.0f` is C-defined
/// for a NaN operand (an ordered comparison with a NaN is false, `==` false, `!=`
/// true; quotes81 K10 / K11), so the result never depends on the NaN's sign / payload.
/// Checkpoint 2: `&&` / `||` too (K13: they only test `== 0.0f`, false for a NaN, so
/// a NaN counts as true).
pub(super) fn binop_nan_insensitive(op: BinOp) -> bool {
    use BinOp::*;
    matches!(op, Eq | Neq | Lt | Lte | Gt | Gte | LogAnd | LogOr)
}

/// [`binop_eval`] without the NaN-result refusal: `Ok(NaN)` where C's result is a NaN
/// (the caller decides whether that NaN is observable).
pub(super) fn binop_eval_raw(op: BinOp, f: f32, k: f32) -> Result<f32, Diag> {
    let b = |c: bool| if c { 1.0f32 } else { 0.0 };
    let r = match op {
        BinOp::Add => f + k,
        BinOp::Sub => f - k,
        BinOp::Mul => f * k,
        BinOp::Div => {
            if k != 0.0 {
                f / k
            } else {
                0.0
            }
        }
        BinOp::IntDiv => {
            let ik = c_int(k).ok_or_else(|| {
                diag!("`(int) {}` (the div right operand) is undefined in C", k)
                    .code(Code::HvccUndefined)
            })?;
            if ik == 0 {
                0.0
            } else {
                let fi = c_int(f).ok_or_else(|| {
                    diag!("`(int) {}` (the div left operand) is undefined in C", f)
                        .code(Code::HvccUndefined)
                })?;
                fi.checked_div(ik).ok_or_else(|| {
                    diag!("`{} / {}` overflows int in C", fi, ik).code(Code::HvccUndefined)
                })? as f32
            }
        }
        BinOp::ModBi => {
            let ik = int_of(k, "% right operand")?;
            if ik == 0 {
                0.0
            } else {
                let fi = int_of(f, "% left operand")?;
                fi.checked_rem(ik).ok_or_else(|| {
                    diag!("`{} % {}` overflows int in C", fi, ik).code(Code::HvccUndefined)
                })? as f32
            }
        }
        BinOp::ModUni => {
            let m = if k == 0.0 {
                0.0
            } else {
                let fi = int_of(f, "mod left operand")?;
                let ik = int_of(k, "mod right operand")?;
                if ik == 0 {
                    return Err(diag!(
                        "`mod {}`: `(int) {}` is 0, so `(int) f % (int) k` divides by zero in C \
                         (hvcc only tests `k == 0.0f`)",
                        k,
                        k
                    )
                    .code(Code::HvccUndefined));
                }
                fi.checked_rem(ik).ok_or_else(|| {
                    diag!("`{} % {}` overflows int in C", fi, ik).code(Code::HvccUndefined)
                })? as f32
            };
            if m < 0.0 {
                m + k.abs()
            } else {
                m
            }
        }
        BinOp::Shl => {
            let fi = int_of(f, "<< left operand")?;
            fi.wrapping_shl(shift_count(k)?) as f32
        }
        BinOp::Shr => {
            let fi = int_of(f, ">> left operand")?;
            (fi >> shift_count(k)?) as f32
        }
        BinOp::BitAnd => (int_of(f, "& left operand")? & int_of(k, "& right operand")?) as f32,
        BinOp::BitOr => (int_of(f, "| left operand")? | int_of(k, "| right operand")?) as f32,
        BinOp::Eq => b(f == k),
        BinOp::Neq => b(f != k),
        BinOp::LogAnd => b(!(f == 0.0 || k == 0.0)),
        BinOp::LogOr => b(!(f == 0.0 && k == 0.0)),
        BinOp::Lt => b(f < k),
        BinOp::Lte => b(f <= k),
        BinOp::Gt => b(f > k),
        BinOp::Gte => b(f >= k),
        BinOp::Max => max_min(f, k, true)?,
        BinOp::Min => max_min(f, k, false)?,
        BinOp::Pow => {
            if f > 0.0 {
                f.powf(k)
            } else {
                0.0
            }
        }
        BinOp::Atan2 => {
            if f == 0.0 && k == 0.0 {
                0.0
            } else {
                f.atan2(k)
            }
        }
        // Pd's x_arithmetic.c ([`pd_binop`]); an `(int)` conversion C leaves undefined is
        // refused as for hvcc's ops, and only the operands Pd's code converts are checked.
        BinOp::PdIntDiv => {
            let n2 = int_of(k, "div right operand")?;
            let n1 = int_of(f, "div left operand")?;
            let a2 = (n2 as i64).abs().max(1);
            if a2 > i32::MAX as i64 || (n1 as i64) - (a2 - 1) < i32::MIN as i64 {
                return Err(
                    diag!("`{} div {}` overflows int in C", n1, n2).code(Code::HvccUndefined)
                );
            }
            pd_intdiv_i(n1, n2) as f32
        }
        BinOp::PdModUni => {
            let n2 = int_of(k, "mod right operand")?;
            if n2 == i32::MIN {
                return Err(diag!("`-({})` (the mod divisor) overflows int in C", n2)
                    .code(Code::HvccUndefined));
            }
            if n2 == 0 {
                0.0
            } else {
                pd_mod_i(int_of(f, "mod left operand")?, n2) as f32
            }
        }
        BinOp::PdPow => {
            let fi = if f < 0.0 {
                int_of(k, "pow exponent")?
            } else {
                0
            };
            if pd_pow_takes(f, k, fi) {
                f.powf(k)
            } else {
                0.0
            }
        }
        BinOp::PdAtan2 => {
            if (f == 0.0 || f.is_nan()) && (k == 0.0 || k.is_nan()) {
                k
            } else {
                f.atan2(k)
            }
        }
        BinOp::PdMax => {
            if f > k {
                f
            } else {
                k
            }
        }
        BinOp::PdMin => {
            if f < k {
                f
            } else {
                k
            }
        }
        BinOp::PdLogAnd => {
            b(int_of(f, "&& left operand")? != 0 && int_of(k, "&& right operand")? != 0)
        }
        BinOp::PdLogOr => {
            b(int_of(f, "|| left operand")? != 0 || int_of(k, "|| right operand")? != 0)
        }
        BinOp::PdLog => pd_log2(f, k),
    };
    Ok(r)
}

/// hvcc's control unops (`HvControlUnop.c`, `ControlUnop.py`), each
/// reached from a Pd spelling: `abs sin cos tan atan log sqrt` are
/// `libs/pd/<name>.pd` = `@hv_obj __<name>`; `exp` is `libs/pd/exp.pd` = `[min
/// 87.3365]` (the constant `__min_k`) then `@hv_obj __exp`; `wrap` is
/// `libs/pd/wrap.pd` = `__cast_f` -> `[t a a]` -> (right) `__floor` -> `[-]`
/// inlet 1, (left) `[-]` inlet 0, i.e. `x - floorf(x)`; `log2` / `log10` exist
/// only as a `pd @hv_obj log2` / `log10` sub-patch (HLangUnop `__log2` /
/// `__log10`; pdparse names that node `@hv_obj log2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Abs,
    Sin,
    Cos,
    Tan,
    Atan,
    /// `libs/pd/exp.pd`: `fminf(x, 87.3365f)` (a list's 2nd element replaces
    /// 87.3365, `cBinop_k_onMessage`) then `expf`.
    Exp,
    Log,
    Log2,
    Log10,
    Sqrt,
    /// `libs/pd/wrap.pd`: `x - floorf(x)` (the `[-]` binop, f32).
    Wrap,
    /// `__floor` / `__ceil` (`HV_UNOP_FLOOR` / `HV_UNOP_CEIL`,
    /// HvControlUnop.c:42-43, `floorf` / `ceilf`), reached only inside
    /// `libs/pd/int.pd`.
    Floor,
    Ceil,
    /// Pd 0.56-5's x_acoustics functions (libpd mode / pdlang mode only, the
    /// `PD_MTOF` ... primitives), [`pd_acoustic`].
    PdMtof,
    PdFtom,
    PdDbtopow,
    PdDbtorms,
    PdPowtodb,
    PdRmstodb,
    /// Pd's `exp_float`: `(double) f > 87.3365 ? 8.49975e37f : expf(f)` ([`PD_EXP_MAX_BITS`]).
    PdExp,
}

/// Pd's `[exp]` on a float (x_arithmetic.o's `exp_float`).
pub(crate) fn pd_logexp(op: UnOp, f: f32) -> f32 {
    match op {
        UnOp::PdExp => {
            if f as f64 > f64::from_bits(PD_MAXLOG_BITS) {
                f32::from_bits(PD_EXP_MAX_BITS)
            } else {
                f.exp()
            }
        }
        _ => f,
    }
}

/// Is `op` one of Pd's x_acoustics unops ([`pd_acoustic`])?
#[cfg(test)]
pub(crate) fn is_pd_acoustic(op: UnOp) -> bool {
    matches!(
        op,
        UnOp::PdMtof
            | UnOp::PdFtom
            | UnOp::PdDbtopow
            | UnOp::PdDbtorms
            | UnOp::PdPowtodb
            | UnOp::PdRmstodb
    )
}

/// The double constants of libpd.a's `x_acoustics.o` (Pd 0.56-5, the `-ffast-math`
/// build;  section 1), as their bit patterns: mtof `0.0577622650`,
/// `8.17579891564`; ftom `0.12231220585`, `17.3123405046`; powtodb / rmstodb `10/LOGTEN`, `20/LOGTEN`, the
/// shared `100.0`; dbtopow / dbtorms `LOGTEN*0.1`, `LOGTEN*0.05`.
pub mod pd_acoustic_k {
    pub const MTOF_A: u64 = 0x3fad_9303_fe3c_5b7b;
    pub const MTOF_B: u64 = 0x4020_5a02_50c2_b12f;
    pub const FTOM_A: u64 = 0x3fbf_4fda_4c07_01b6;
    pub const FTOM_B: u64 = 0x4031_4ff5_8c1c_7920;
    pub const POWTODB_K: u64 = 0x4011_5f2c_ed38_4f28;
    pub const RMSTODB_K: u64 = 0x4021_5f2c_ed38_4f28;
    pub const HUNDRED: u64 = 0x4059_0000_0000_0000;
    pub const DBTOPOW_K: u64 = 0x3fcd_791c_5f88_8824;
    pub const DBTORMS_K: u64 = 0x3fbd_791c_5f88_8824;
}

/// Pd 0.56-5's x_acoustics on a float, as libpd.a's `x_acoustics.o` computes it
/// (disassembly): float compares and clamps, the arithmetic in
/// double with libm `exp` / `log`, rounded once to float.
/// - mtof: `f <= -1500` -> 0; else `x = f < 1499 ? f : 1499` (`minss`), `exp(A * (double)x) * B`.
/// - ftom: `f > 0` ? `log(A * (double)f) * B` : -1500.
/// - powtodb / rmstodb: `f <= 0` -> 0; else `r = (float)(log((double)f) * K + 100)`, `r > 0 ? r : 0` (`maxss`).
/// - dbtopow / dbtorms: `f <= 0` -> 0; else `x = f < M ? f : M` (M = 870 / 485), `exp(((double)x - 100) * K)`.
///
/// A NaN input takes the branches `comiss` gives it (mtof / dbtopow / dbtorms clamp it to M, ftom gives -1500,
/// powtodb / rmstodb give 0). Any other op is returned unchanged (never called with one).
pub(crate) fn pd_acoustic(op: UnOp, f: f32) -> f32 {
    use pd_acoustic_k as K;
    let k = f64::from_bits;
    let clamp = |m: f32| if f < m { f } else { m };
    match op {
        UnOp::PdMtof => {
            if f <= -1500.0 {
                0.0
            } else {
                ((clamp(1499.0) as f64 * k(K::MTOF_A)).exp() * k(K::MTOF_B)) as f32
            }
        }
        UnOp::PdFtom => {
            if f > 0.0 {
                ((f as f64 * k(K::FTOM_A)).ln() * k(K::FTOM_B)) as f32
            } else {
                -1500.0
            }
        }
        UnOp::PdPowtodb | UnOp::PdRmstodb => {
            if f <= 0.0 {
                0.0
            } else {
                let kk = if op == UnOp::PdPowtodb {
                    K::POWTODB_K
                } else {
                    K::RMSTODB_K
                };
                let r = ((f as f64).ln() * k(kk) + k(K::HUNDRED)) as f32;
                if r > 0.0 {
                    r
                } else {
                    0.0
                }
            }
        }
        UnOp::PdDbtopow | UnOp::PdDbtorms => {
            if f <= 0.0 {
                0.0
            } else {
                let (m, kk) = if op == UnOp::PdDbtopow {
                    (870.0, K::DBTOPOW_K)
                } else {
                    (485.0, K::DBTORMS_K)
                };
                ((clamp(m) as f64 - k(K::HUNDRED)) * k(kk)).exp() as f32
            }
        }
        _ => f,
    }
}

/// The unop of a class name, if lowered.
pub(crate) fn unop_of(name: &str) -> Option<UnOp> {
    Some(match name {
        "abs" => UnOp::Abs,
        "sin" => UnOp::Sin,
        "cos" => UnOp::Cos,
        "tan" => UnOp::Tan,
        "atan" => UnOp::Atan,
        "exp" => UnOp::Exp,
        "log" => UnOp::Log,
        "sqrt" => UnOp::Sqrt,
        "wrap" => UnOp::Wrap,
        "@hv_obj log2" => UnOp::Log2,
        "@hv_obj log10" => UnOp::Log10,
        "@hv __floor" => UnOp::Floor,
        "@hv __ceil" => UnOp::Ceil,
        PD_MTOF => UnOp::PdMtof,
        PD_FTOM => UnOp::PdFtom,
        PD_DBTOPOW => UnOp::PdDbtopow,
        PD_DBTORMS => UnOp::PdDbtorms,
        PD_POWTODB => UnOp::PdPowtodb,
        PD_RMSTODB => UnOp::PdRmstodb,
        _ => return None,
    })
}

/// `libs/pd/exp.pd`'s `[min 87.3365]`: `{float("87.3365")}f`.
pub(crate) fn exp_clamp() -> f32 {
    c_float_literal(87.3365)
}

/// `1.442695040888963f` / `0.434294481903252f` (HvControlUnop.c:36-37): C float
/// literals, rounded once from the decimal.
pub fn unop_k_log2() -> f32 {
    "1.442695040888963".parse::<f32>().expect("literal")
}
pub fn unop_k_log10() -> f32 {
    "0.434294481903252".parse::<f32>().expect("literal")
}

/// `cUnop_onMessage` (`HvControlUnop.c:19-51`) on element 0 (a float), f32, the
/// host libm (`hv_sin_f` = `sinf` ...; HvUtils.h:238-258): `sinf cosf tanf atanf
/// expf fabsf`, `(f > 0.0f) ? sqrtf(f) : 0.0f`, `(f > 0.0f) ? logf(f) : 0.0f`,
/// `(f > 0.0f) ? (1.442695040888963f*logf(f)) : 0.0f`, `(f > 0.0f) ?
/// (0.434294481903252f*logf(f)) : 0.0f`. `Exp` / `Wrap` here are only the inner
/// `__exp` / `x - floorf(x)`; the exp clamp is applied by the caller (it reads
/// the message's 2nd element). `Err` on a NaN result (sign / payload is
/// target-defined).
pub(crate) fn unop_eval(op: UnOp, f: f32) -> Result<f32, Diag> {
    let r = match op {
        UnOp::Abs => f.abs(),
        UnOp::Sin => f.sin(),
        UnOp::Cos => f.cos(),
        UnOp::Tan => f.tan(),
        UnOp::Atan => f.atan(),
        UnOp::Exp => f.exp(),
        UnOp::Log => {
            if f > 0.0 {
                f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log2 => {
            if f > 0.0 {
                unop_k_log2() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Log10 => {
            if f > 0.0 {
                unop_k_log10() * f.ln()
            } else {
                0.0
            }
        }
        UnOp::Sqrt => {
            if f > 0.0 {
                f.sqrt()
            } else {
                0.0
            }
        }
        UnOp::Wrap => binop_eval(BinOp::Sub, f, f.floor())?,
        UnOp::Floor => f.floor(),
        UnOp::Ceil => f.ceil(),
        UnOp::PdMtof
        | UnOp::PdFtom
        | UnOp::PdDbtopow
        | UnOp::PdDbtorms
        | UnOp::PdPowtodb
        | UnOp::PdRmstodb => pd_acoustic(op, f),
        UnOp::PdExp => pd_logexp(op, f),
    };
    if r.is_nan() {
        return Err(diag!(
            "the control unop result {:?}({}) is NaN: its sign / payload is target-defined",
            op,
            f
        )
        .code(Code::HvccUndefined));
    }
    Ok(r)
}

/// A bare-number object box (`#X obj x y 1;`): pd2hv
/// `PdParser` `elif self.__is_float(obj_type)` -> `HeavyObject("__var",
/// [float(obj_type)])` (`cVar_init_f(&o, {k}f)`, HvControlVar.c). `None` for any
/// other class name (and for `inf` / `nan` text).
pub(crate) fn float_obj_value(n: &Node) -> Option<f32> {
    if n.kind != NodeKind::Object || crate::pdparse::is_nonfinite_text(&n.name) {
        return None;
    }
    let v: f64 = n.name.parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    Some(c_float_literal(v))
}

/// Pd's `bang` / `b` = `libs/pd/{bang,b}.pd` = `@hv_obj __cast_b`
/// (`HV_CAST_BANG`: every message becomes a bang, HvControlCast.c:21-26).
pub(super) fn is_bang_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && (n.name == "bang" || n.name == "b")
}
