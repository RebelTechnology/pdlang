//! Cycle 156 (M8 part 3 step 2, docs/ARCHITECTURE.md O4 / D2): the compile sequence the two
//! command-line halves share, load -> build -> verify ([`build`]) and the object emit
//! ([`emit_object`]).
//!
//! `src/main.rs`'s `render-emit-*` commands and the public driver (`src/driver/mod.rs`) both call
//! these. Each caller keeps its own messages, stdout lines and exit codes: [`build`] prints
//! nothing and returns a [`Failure`] saying which stage failed, and the caller's `check` runs
//! between the load and the build (`render-emit-*` prints the parse dump there; the driver
//! refuses unknown classes and signal-into-control connections there). The emit is a separate
//! call because both callers do their own work between the verify and the emit (the
//! `== graph-walk module verified OK ==` line; the driver's destination checks and header). The
//! driver's assembly, bitcode and textual-IR outputs keep their own target-machine set-up
//! (`stamp` / `prepare_ir` in `src/driver/mod.rs`).

use crate::pdparse::{CompatMode, Patch};
use crate::pdtree::{self, LoadError, LoadInfo};
use crate::slice0::{build_ctx_module_from_graph_opts, build_module_from_graph_opts};
use crate::{emit_arm_object_opt, emit_native_object_opt, emit_object_for_triple_opt};
use inkwell::context::Context;
use inkwell::module::Module;
use std::path::Path;

/// The module name every compile gives its module.
pub const MODULE_NAME: &str = "pdlang_graph";

/// The object a compile emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The host.
    Native,
    /// `wasm32-unknown-unknown`.
    Wasm,
    /// thumbv7em-none-eabihf (cortex-m4, +vfp4d16sp, hard-float CC).
    Arm,
}

/// Which module the graph walk builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abi {
    /// The `pdlang_render` module (the whole render in one call).
    Render,
    /// The persistent-state ABI (docs/STATE-ABI.md).
    Ctx,
}

/// What to compile and with which settings.
pub struct Request<'a> {
    /// The patch's path (for the loader's abstraction search and its diagnostics).
    pub path: &'a str,
    /// The patch's text.
    pub text: &'a str,
    pub compat: CompatMode,
    /// The build's `random` seeds (set on the patch after the load).
    pub random_seeds: Option<Vec<i64>>,
    /// The `noise~` seeds.
    pub noise_seeds: Option<&'a [i64]>,
    /// The compile-time capacity of every `delwrite~` table.
    pub max_sr: u32,
    pub abi: Abi,
}

/// Where [`build`] stopped.
pub enum Failure<E> {
    /// `pdtree::load_patch_file_mode` failed (parse error or refusal).
    Load(LoadError),
    /// The caller's `check` refused the loaded patch.
    Check(E),
    /// The graph walk failed; what the loader read comes with it.
    Lower(String, LoadInfo),
    /// The module failed LLVM's verifier (the verifier's text).
    Verify(String),
}

/// Load the patch of `req`, set its seeds and mode, run `check` on it, build the module of
/// `req.abi` in `ctx` and verify it. Prints nothing.
pub fn build<'ctx, E>(
    ctx: &'ctx Context,
    req: &Request,
    check: impl FnOnce(&Patch, &LoadInfo) -> Result<(), E>,
) -> Result<(Module<'ctx>, LoadInfo), Failure<E>> {
    // Cycle 145 (B105 'Load order'): the class lookup of the mode (pd modes: Pd's built-in first;
    // hvcc mode: hvcc's abstraction first).
    let (mut patch, info) =
        pdtree::load_patch_file_mode(req.path, req.text, req.compat).map_err(Failure::Load)?;
    patch.random_seeds = req.random_seeds.clone();
    patch.compat = req.compat;
    check(&patch, &info).map_err(Failure::Check)?;
    let lower = match req.abi {
        Abi::Render => build_module_from_graph_opts,
        Abi::Ctx => build_ctx_module_from_graph_opts,
    };
    let module = match lower(ctx, MODULE_NAME, &patch, req.noise_seeds, req.max_sr) {
        Ok(m) => m,
        Err(e) => return Err(Failure::Lower(e, info)),
    };
    if let Err(e) = module.verify() {
        return Err(Failure::Verify(e.to_string()));
    }
    Ok((module, info))
}

/// Emit `module` to an object file at `out` for `target` at mid-end level `opt`; returns the
/// triple used.
pub fn emit_object(module: &Module, target: Target, out: &Path, opt: u8) -> Result<String, String> {
    match target {
        Target::Native => emit_native_object_opt(module, out, opt),
        Target::Wasm => {
            emit_object_for_triple_opt(module, out, "wasm32-unknown-unknown", "generic", "", opt)
        }
        Target::Arm => emit_arm_object_opt(module, out, opt),
    }
}
