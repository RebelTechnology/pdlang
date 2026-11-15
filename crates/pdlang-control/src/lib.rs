//! pdlang control layer (cycle 185, M8 O23 step 2): the static loadbang event schedule and the
//! run-time control queue. It depends on the front end (`crates/pdlang-front`, re-exported here as
//! `crate::pdparse` / `crate::pdtree` / `crate::expr`) but names no `lower` / inkwell item; the root
//! crate `pdlang` re-exports these modules under their old `crate::control::` / `crate::cyclone_classes::`
//! paths.

/// Re-export the front end under the old `crate::` paths so the control tree's `crate::pdparse` /
/// `crate::pdtree` / `crate::expr` resolve unchanged inside this crate.
pub(crate) use pdlang_front::{expr, pdparse, pdtree};

pub mod control;
/// Cycle 177 (M8 O23): the cyclone signal-class name predicates both `control` and `lower` use.
pub mod cyclone_classes;
