//! pdlang front end (cycle 182, M8 O23 step 1): the Pd tokenizer, the canvas tree, the `Patch`
//! data model and the `expr` / `expr~` parser. It has no dependency, LLVM included; the root
//! crate `pdlang` re-exports these modules under their old paths.

/// Cycle 136 (w1-ctlexpr, D4 step 1): the `expr` / `expr~` parser and hvcc's control-expr C fold.
pub mod expr;
pub mod pdlex;
pub mod pdparse;
pub mod pdtree;
/// Cycle 145 (B105 'Load order'): the box names vanilla Pd 0.56-5 creates as built-in classes.
pub(crate) mod vanilla_classes;
