//! pdlang front end: the Pd tokenizer, the canvas tree, the `Patch`
//! data model and the `expr` / `expr~` parser. It has no dependency, LLVM included; the root
//! crate `pdlang` re-exports these modules under their old paths.

/// The compatibility mode, the precision switch and the per-mode question table (`ModeRules`).
pub mod compat;
/// A refusal as a value: its text and the code, node and other fields beside it.
pub mod diag;
/// The `expr` / `expr~` parser and hvcc's control-expr C fold.
pub mod expr;
/// The index newtypes of a parsed patch: `NodeId`, `InletIdx`, `OutletIdx`.
pub mod ids;
pub mod pdlex;
pub mod pdparse;
pub mod pdtree;
/// The box names vanilla Pd 0.56-5 creates as built-in classes.
pub(crate) mod vanilla_classes;
