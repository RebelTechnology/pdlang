//! Which box names are a cyclone signal class pdlang's signal walk lowers.
//!
//! These predicates were in `lower/signal.rs`, where `control/` called them: a `control -> lower`
//! use. They hold the name tables as plain data (no `lower` enum), so both layers may use them.
//! `lower/signal.rs` keeps `cyclone_binop` / `cyclone_unop`, which carry the `CmpOp` / `UnOp` enums;
//! `predicates_agree_with_lowers_tables` (`lower/signal/signal_tests.rs`) checks that the
//! two sides agree on every name.

/// A cyclone name is its bare spelling or `cyclone/<name>` (pd2hv finds `libs/cyclone/<name>.pd`
/// through `libs/<sub>/`).
fn bare(name: &str) -> &str {
    name.strip_prefix("cyclone/").unwrap_or(name)
}

thread_local! {
    /// The bare box names whose descriptor the last `--ext-path` load on this thread found
    /// ([`set_ext_path_classes`]).
    static EXT_PATH_CLASSES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Record the bare box names (no `cyclone/` prefix) of the compile on this thread whose descriptor its `--ext-path`
/// holds (`ExtClass::load_ext_path`, called in libpd / pdlang mode with the patch's names and in hvcc mode with none).
/// The record is the thread's: the driver builds several modes of one patch at once, each on a thread of its own.
pub fn set_ext_path_classes(names: Vec<String>) {
    EXT_PATH_CLASSES.with(|c| *c.borrow_mut() = names);
}

/// Is the box name `name` an external the compile on this thread loaded a descriptor for, not one of cyclone's
/// transcendental abstractions? Pd loads an external for a class it does not have built in, so in libpd / pdlang
/// mode a bare `tanh~` with a `tanh~` descriptor on `--ext-path` (ELSE's) is that external; `cyclone/tanh~` and
/// hvcc mode (which loads no descriptor) keep the abstraction's kernel.
pub fn is_ext_path_class(name: &str) -> bool {
    !name.starts_with("cyclone/") && EXT_PATH_CLASSES.with(|c| c.borrow().iter().any(|n| n == name))
}

/// The cyclone comparison binops (pd2hv `PdBinopObject __PD_HEAVY_DICT_CYCLONE`, both spellings).
pub const COMPARISONS: &[&str] = &[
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
pub const BITWISE_BINOPS: &[&str] = &["bitand~", "bitor~", "bitxor~"];

/// The one-inlet cyclone transcendental abstractions (`libs/cyclone/<name>~.pd`).
pub const UNOPS: &[&str] = &[
    "sinx~", "cosx~", "tanx~", "asin~", "acos~", "atan~", "sinh~", "cosh~", "tanh~", "asinh~",
    "acosh~", "atanh~",
];

/// `bitnot~` / `cyclone/bitnot~` (`libs/cyclone/bitnot~.pd` = `__bit_not~f`).
pub fn is_cyclone_bitnot(name: &str) -> bool {
    bare(name) == "bitnot~"
}

/// The multi-inlet cyclone transcendental abstractions (`atan2~` `poltocar~` `cartopol~`), unless an
/// `--ext-path` external of the name replaces it ([`is_ext_path_class`]).
pub fn is_cyclone_trig2(name: &str) -> bool {
    matches!(bare(name), "atan2~" | "poltocar~" | "cartopol~") && !is_ext_path_class(name)
}

/// One of the one-inlet transcendental abstractions ([`UNOPS`]), unless an `--ext-path` external of the name
/// replaces it ([`is_ext_path_class`]).
pub fn is_cyclone_unop(name: &str) -> bool {
    UNOPS.contains(&bare(name)) && !is_ext_path_class(name)
}

/// A cyclone bitwise abstraction (`bitand~` `bitor~` `bitxor~` `bitnot~`): its
/// `inlet~`s feed the heavy signal op only, so hvcc's generated C builds a message sent into
/// one and sends it NOWHERE (test-bit-and's `mode $1`, `hvcc_gen_C.txt`).
pub fn is_cyclone_bitwise(name: &str) -> bool {
    BITWISE_BINOPS.contains(&bare(name)) || is_cyclone_bitnot(name)
}

/// Every cyclone signal class pdlang's signal walk lowers.
pub fn is_cyclone_signal_class(name: &str) -> bool {
    let b = bare(name);
    COMPARISONS.contains(&b)
        || BITWISE_BINOPS.contains(&b)
        || is_cyclone_bitnot(name)
        || is_cyclone_unop(name)
        || is_cyclone_trig2(name)
}

/// A cyclone COMPARISON binop (pd2hv `PdBinopObject`);
/// NOT the bitwise abstractions (their `inlet~`s are plain abstraction inlets).
pub fn is_cyclone_comparison(name: &str) -> bool {
    COMPARISONS.contains(&bare(name))
}
