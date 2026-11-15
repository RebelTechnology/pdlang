//! Cycle 177 (M8 O23 step 1): which box names are a cyclone signal class pdlang's signal walk lowers.
//!
//! These predicates were in `lower/signal.rs`, where `control/` called them: a `control -> lower`
//! use. They hold the name tables as plain data (no `lower` enum), so both layers may use them.
//! `lower/signal.rs` keeps `cyclone_binop` / `cyclone_unop`, which carry the `CmpOp` / `UnOp` enums;
//! `predicates_agree_with_lowers_tables` (`lower/signal/signal_cycle164_tests.rs`) checks that the
//! two sides agree on every name.

/// A cyclone name is its bare spelling or `cyclone/<name>` (pd2hv finds `libs/cyclone/<name>.pd`
/// through `libs/<sub>/`).
fn bare(name: &str) -> &str {
    name.strip_prefix("cyclone/").unwrap_or(name)
}

/// The cyclone comparison binops (pd2hv `PdBinopObject __PD_HEAVY_DICT_CYCLONE`, both spellings).
pub(crate) const COMPARISONS: &[&str] = &[
    ">~",
    "greaterthan~",
    ">=~",
    "greaterthaneq~",
    "<~",
    "lessthan~",
    "<=~",
    "lessthaneq~",
    "==~",
    "equals~",
    "!=~",
    "notequals~",
];

/// The cyclone bitwise binop abstractions (`libs/cyclone/<name>.pd`).
pub(crate) const BITWISE_BINOPS: &[&str] = &["bitand~", "bitor~", "bitxor~"];

/// The one-inlet cyclone transcendental abstractions (`libs/cyclone/<name>~.pd`).
pub(crate) const UNOPS: &[&str] = &[
    "sinx~", "cosx~", "tanx~", "asin~", "acos~", "atan~", "sinh~", "cosh~", "tanh~", "asinh~",
    "acosh~", "atanh~",
];

/// Cycle 56: `bitnot~` / `cyclone/bitnot~` (`libs/cyclone/bitnot~.pd` = `__bit_not~f`).
pub(crate) fn is_cyclone_bitnot(name: &str) -> bool {
    bare(name) == "bitnot~"
}

/// Cycle 57: the multi-inlet cyclone transcendental abstractions (`atan2~` `poltocar~` `cartopol~`).
pub(crate) fn is_cyclone_trig2(name: &str) -> bool {
    matches!(bare(name), "atan2~" | "poltocar~" | "cartopol~")
}

/// Cycle 56: a cyclone bitwise abstraction (`bitand~` `bitor~` `bitxor~` `bitnot~`): its
/// `inlet~`s feed the heavy signal op only, so hvcc's generated C builds a message sent into
/// one and sends it NOWHERE (test-bit-and's `mode $1`, `hvcc_gen_C.txt`).
pub(crate) fn is_cyclone_bitwise(name: &str) -> bool {
    BITWISE_BINOPS.contains(&bare(name)) || is_cyclone_bitnot(name)
}

/// Cycle 56: every cyclone signal class pdlang's signal walk lowers.
pub(crate) fn is_cyclone_signal_class(name: &str) -> bool {
    let b = bare(name);
    COMPARISONS.contains(&b)
        || BITWISE_BINOPS.contains(&b)
        || is_cyclone_bitnot(name)
        || UNOPS.contains(&b)
        || is_cyclone_trig2(name)
}

/// Cycle 57 (B65 a): a cyclone COMPARISON binop (pd2hv `PdBinopObject`, quotes [P1] [P2]);
/// NOT the bitwise abstractions (their `inlet~`s are plain abstraction inlets).
pub(crate) fn is_cyclone_comparison(name: &str) -> bool {
    COMPARISONS.contains(&bare(name))
}
