//! pdlang front end: the Pd tokenizer, the canvas tree, the `Patch`
//! data model and the `expr` / `expr~` parser. It has no dependency, LLVM included; the root
//! crate `pdlang` re-exports these modules under their old paths.

/// The compatibility mode, the precision switch and the per-mode question table (`ModeRules`).
pub mod compat;
/// The `expr` / `expr~` parser and hvcc's control-expr C fold.
pub mod expr;
pub mod pdlex;
pub mod pdparse;
pub mod pdtree;
/// The box names vanilla Pd 0.56-5 creates as built-in classes.
pub(crate) mod vanilla_classes;
