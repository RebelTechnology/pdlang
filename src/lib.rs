//! pdlang -- the library behind the `pdlang` driver.
//!
//! * [`pdtree`]: the `.pd` front end the driver ships (Pd tokenizer [`pdlex`] + canvas tree,
//!   lowered to a [`pdparse::Patch`] by `pdtree::parse_patch_file`, cycle 47 B-OP3 S3);
//! * [`pdparse`]: the `Patch` data model, and the legacy flat parser `parse_patch` the unit tests
//!   still call;
//! * [`lower`]: the graph walk that lowers a parsed patch to LLVM IR
//!   (`pdlang_render`, or the persistent-state ABI of docs/STATE-ABI.md);
//! * [`control`]: the static control (message) schedule;
//! * [`midend`]: the LLVM IR mid-end pipeline run before every emit (cycle 113, B114);
//! * the target setup and object emission for native, wasm32 and thumbv7em (Cortex-M4F).
//!
//! Cycle 186 (M8 O23 step 3): the codegen layer (`compile`, `lower`, `midend` and the target
//! setup / object emit) is the workspace crate `crates/pdlang-codegen`; its items keep their old
//! paths here.

pub use pdlang_codegen::{
    arm_cpu_features, build_ctx_module_from_graph_seeded, build_module_from_graph,
    build_module_from_graph_seeded, compile, emit_arm_object, emit_arm_object_cpu,
    emit_arm_object_opt, emit_native_object, emit_native_object_opt, emit_object_for_triple,
    emit_object_for_triple_opt, hv_noise_init_state, init_all_targets, lower, midend, ARM_CPU,
    ARM_CPUS, ARM_FEATURES, ARM_TRIPLE,
};
/// Cycle 185 (M8 O23 step 2): the control layer is the workspace crate `crates/pdlang-control`
/// (the static control schedule and run-time queue, no LLVM). Its `control` and `cyclone_classes`
/// modules keep their old `crate::control::` / `crate::cyclone_classes::` paths here.
pub use pdlang_control::{control, cyclone_classes};
/// Cycle 182 (M8 O23 step 1): the front end is the workspace crate `crates/pdlang-front`; its
/// modules keep their old paths here.
pub use pdlang_front::{expr, pdlex, pdparse, pdtree};

/// Cycle 184 (w1-ctltestmove): the control-layer tests that lower a patch, moved out of `src/control/` so the control
/// layer's test code names neither `lower` nor `inkwell`.
#[cfg(test)]
mod control_lowering_cycle184_tests;
