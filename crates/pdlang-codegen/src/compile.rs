//! The compile sequence (docs/ARCHITECTURE.md O4) the two
//! command-line halves share, load -> build -> verify ([`build`]) and the object emit
//! ([`emit_object`]).
//!
//! `crates/pdlang-driver/src/lib.rs`'s `render-emit-*` commands and the public driver
//! (`crates/pdlang-driver/src/driver/mod.rs`) both call
//! these. Each caller keeps its own messages, stdout lines and exit codes: [`build`] prints
//! nothing and returns a [`Failure`] saying which stage failed, and the caller's `check` runs
//! between the load and the build (`render-emit-*` prints the parse dump there; the driver
//! refuses unknown classes and signal-into-control connections there). The emit is a separate
//! call because both callers do their own work between the verify and the emit (the
//! `== graph-walk module verified OK ==` line; the driver's destination checks and header). The
//! driver's assembly, bitcode and textual-IR outputs keep their own target-machine set-up
//! (`stamp` / `ir_for_output` in `crates/pdlang-driver/src/driver/mod.rs`).

use crate::lower::{build_planned_module, plan_finish, plan_front, GraphPlan};
use crate::{arm_cpu_features, emit_native_object_mode, emit_object_for_triple_mode, ARM_TRIPLE};
use inkwell::attributes::AttributeLoc;
use inkwell::context::Context;
use inkwell::memory_buffer::MemoryBuffer;
use inkwell::module::{Linkage, Module};
use inkwell::targets::{FileType, TargetMachine};
use inkwell::values::{AsValueRef, CallSiteValue, FastMathFlags, InstructionOpcode};
pub use pdlang_control::control::soundfiler::Embed;
use pdlang_control::control::warn::{self, Warning};
use pdlang_front::compat::{ClassModel, HostRules};
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
pub use pdlang_front::pdparse::Precision;
use pdlang_front::pdparse::{CompatMode, Node, NodeKind, Patch};
use pdlang_front::pdtree::{self, LoadError, LoadInfo};
use std::path::Path;

#[cfg(test)]
mod extrt_tests;
pub mod hostmath;
#[cfg(test)]
mod hostmult_tests;
#[cfg(test)]
mod unwind_tests;

/// The module name every compile gives its module.
pub(crate) const MODULE_NAME: &str = "pdlang_graph";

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

/// The build values the graph build reads besides the patch (whose `compat` is the mode): the module's ABI, the
/// `noise~` seeds and the compile-time maximum sample rate. [`build`] makes one per compile from its [`Request`]
/// ([`Request::settings`]), the public builders (`lower::build_*_module_from_graph*`) from their arguments; the plan
/// stage ([`plan_graph`]) reads the ABI, the lowering (`lower::build_planned_module` and its phases) the rest.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BuildSettings<'a> {
    pub(crate) abi: Abi,
    /// The `noise~` seeds (which seed goes to which `noise~`: `lower::build_module_from_graph_seeded`).
    pub(crate) noise_seeds: Option<&'a [i64]>,
    /// The highest sample rate the module is built for: every `delwrite~` table's capacity is its size there, and
    /// pdlang mode's one-word `osc~` kernel is chosen only for a step exact at every rate up to it.
    pub(crate) max_sr: u32,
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
    /// The `-I <dir>` abstraction folders, in command-line order (empty: today's lookup).
    pub include: &'a [String],
    /// The fast-math state (the user's `-ffast-math` / `-ffinite-math-only`): in hvcc mode
    /// every `llvm.maxnum.f32` / `llvm.minnum.f32` call gets the `nnan` flag
    /// ([`mark_minmax_nnan`]); the pd modes ignore it.
    pub finite_math_only: bool,
    /// `-fmath=host`: every transcendental maths call becomes a call to its host import
    /// (`pdlang_expf`, ...; [`hostmath::import_host_maths`]). `false`: libm / LLVM intrinsics.
    pub math_host: bool,
    /// `-fprecision=`: set on the patch after the load; [`Precision::Single`] computes the pd modes'
    /// double maths in binary32 (docs/DESIGN-inexact.md section 5). hvcc mode ignores it.
    pub precision: Precision,
    /// `--symbol-prefix=<id>`: prepended to the names of the entry points the module DEFINES
    /// (`pdlang_init`, `pdlang_process`, ...; [`entry_sym`]), so two patches compiled with
    /// different prefixes link into one binary without colliding. Empty (the default) leaves every
    /// name exactly as it was, so default output is bit-identical. The host-DEFINED hooks
    /// (`pdlang_host_print`, `pdlang_host_print_str`, `pdlang_host_send`) and the `-fmath=host` imports
    /// (`pdlang_expf`, ...) are NEVER prefixed: the host provides them and coexisting patches share them.
    pub sym_prefix: &'a str,
    /// `--text-line-cap=<n>`: the most lines a `text` written at run time holds (libpd / pdlang mode;
    /// hvcc mode has no written text). 64 is the default
    /// ([`pdlang_control::control::TEXT_LINE_CAP`]).
    pub text_line_cap: usize,
    /// `--max-pending-messages=<n>`: the largest pool of a run-time queue delay (libpd / pdlang mode; hvcc mode keeps
    /// hvcc's 8 slots). 256 is the default ([`pdlang_control::control::PD_DELAY_SLOTS_MAX`]).
    pub max_pending_messages: u32,
    /// `--host-atoms=float|all`: the host messages a pd-mode host receiver takes (`all`, the default, a bang, `symbol
    /// S` and selectors besides floats; `float` floats only, a bang only for an `@hv_event` receiver). hvcc mode
    /// builds the same either way.
    pub host_atoms: pdlang_control::control::HostAtoms,
    /// The plain receives exposed to the host as entry points (a `pdlang_send` target, a
    /// type-4 descriptor entry): `None` = every connected receive (`--host-receive-all`), `Some(names)` = only these (`--host-receive`),
    /// besides the externs, the MIDI input names and a value GUI's receive nothing sends to, which are exposed either way.
    /// A receive nothing sends to that is not exposed never fires (`unexposed-receive`); a listed name no receive uses
    /// warns `unused-host-receive`.
    pub host_receives: Option<&'a [String]>,
    /// `--host-block-multiple=<K>`: the host promises that every call's frame count is a multiple of K (one of
    /// [`HOST_BLOCK_MULTIPLE_VALUES`]; 1, the default, promises nothing). The ctx ABI's process entry runs
    /// `n & -K` frames ([`lowering_host_block_multiple`]), so a sample loop has a trip count the unroller knows
    /// to be a multiple of K and needs no remainder when K is a multiple of its unroll count. The render ABI
    /// ignores it.
    pub host_block_multiple: u32,
}

/// The values of `--host-block-multiple=` ([`Request::host_block_multiple`]): the powers of two up to Pd's tick.
pub const HOST_BLOCK_MULTIPLE_VALUES: [u32; 7] = [1, 2, 4, 8, 16, 32, 64];

impl<'a> Request<'a> {
    /// The graph build's settings of this request.
    pub(crate) fn settings(&self) -> BuildSettings<'a> {
        BuildSettings {
            abi: self.abi,
            noise_seeds: self.noise_seeds,
            max_sr: self.max_sr,
        }
    }
}

thread_local! {
    /// The host block multiple of the lowering running on this thread ([`with_lowering_host_block_multiple`]).
    static LOWERING_HOST_BLOCK_MULTIPLE: std::cell::Cell<u32> = const { std::cell::Cell::new(1) };
}
/// The frame-count multiple the host of the lowering running on this thread promises ([`Request::host_block_multiple`]),
/// 1 outside [`with_lowering_host_block_multiple`].
pub(crate) fn lowering_host_block_multiple() -> u32 {
    LOWERING_HOST_BLOCK_MULTIPLE.with(|c| c.get())
}

/// Run `f` with [`lowering_host_block_multiple`] = `k` (one of [`HOST_BLOCK_MULTIPLE_VALUES`]), then restore the
/// previous value (on a panic too).
pub(crate) fn with_lowering_host_block_multiple<R>(k: u32, f: impl FnOnce() -> R) -> R {
    assert!(
        HOST_BLOCK_MULTIPLE_VALUES.contains(&k),
        "host block multiple {}",
        k
    );
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            LOWERING_HOST_BLOCK_MULTIPLE.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(LOWERING_HOST_BLOCK_MULTIPLE.with(|c| c.replace(k)));
    f()
}

thread_local! {
    /// The highest sample rate of the lowering running on this thread ([`with_lowering_max_sr`]).
    static LOWERING_MAX_SR: std::cell::Cell<u32> =
        const { std::cell::Cell::new(crate::lower::DEFAULT_MAX_SR) };
}
/// The highest sample rate the lowering running on this thread builds for ([`BuildSettings::max_sr`]), which a C
/// external box's heap is sized at: what [`build`] took from its request, [`crate::lower::DEFAULT_MAX_SR`] outside one
/// (a direct call of a `lower::build_*_module_from_graph*` entry point, the unit tests).
pub(crate) fn lowering_max_sr() -> u32 {
    LOWERING_MAX_SR.with(|c| c.get())
}

/// Run `f` with [`lowering_max_sr`] = `sr`, then restore the previous value (on a panic too).
pub(crate) fn with_lowering_max_sr<R>(sr: u32, f: impl FnOnce() -> R) -> R {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            LOWERING_MAX_SR.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(LOWERING_MAX_SR.with(|c| c.replace(sr)));
    f()
}

thread_local! {
    /// The precision of the lowering running on this thread ([`with_lowering_precision`]).
    static LOWERING_PRECISION: std::cell::Cell<Precision> = const { std::cell::Cell::new(Precision::Double) };
}
/// The precision the pd-mode kernels of the lowering running on this thread compute in: what
/// [`build`] took from the patch (`Precision::single_in` its mode) for its lowering call, `Double`
/// outside one. The entry points `lower::build_*_module_from_graph_opts` take no precision of their
/// own, so a direct call of one (the unit tests) lowers in double unless it runs inside
/// [`with_lowering_precision`].
pub(crate) fn lowering_precision() -> Precision {
    LOWERING_PRECISION.with(|c| c.get())
}

/// Run `f` with [`lowering_precision`] = `p`, then restore the previous value (on a panic too).
pub(crate) fn with_lowering_precision<R>(p: Precision, f: impl FnOnce() -> R) -> R {
    struct Restore(Precision);
    impl Drop for Restore {
        fn drop(&mut self) {
            LOWERING_PRECISION.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(LOWERING_PRECISION.with(|c| c.replace(p)));
    f()
}

thread_local! {
    /// The symbol prefix of the lowering running on this thread ([`with_lowering_sym_prefix`]).
    static LOWERING_SYM_PREFIX: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The name of a module-DEFINED entry point `base` (`"pdlang_init"`, ...) under the symbol prefix
/// of the lowering running on this thread: `format!("{prefix}{base}")`, `base` unchanged when the
/// prefix is empty (the default, and every direct lowering call that is not inside
/// [`with_lowering_sym_prefix`]). The single source of truth for a prefixed name: the define site
/// (`abi.rs`, `build.rs`, `kernels.rs`) and the in-module `get_function` lookups all call it, so a
/// name cannot be prefixed in one place and not another. Host-DEFINED hooks (`pdlang_host_print`,
/// `pdlang_host_print_str`, `pdlang_host_send`) and the `-fmath=host` imports (`pdlang_expf`, ...) do NOT go through it:
/// the host provides them and coexisting patches share them.
pub fn entry_sym(base: &str) -> String {
    LOWERING_SYM_PREFIX.with(|p| {
        let prefix = p.borrow();
        if prefix.is_empty() {
            base.to_string()
        } else {
            format!("{}{}", prefix, base)
        }
    })
}

/// Run `f` with [`entry_sym`]'s prefix set to `prefix`, then restore the previous value (on a
/// panic too).
pub(crate) fn with_lowering_sym_prefix<R>(prefix: &str, f: impl FnOnce() -> R) -> R {
    struct Restore(String);
    impl Drop for Restore {
        fn drop(&mut self) {
            LOWERING_SYM_PREFIX.with(|p| *p.borrow_mut() = std::mem::take(&mut self.0));
        }
    }
    let prev = LOWERING_SYM_PREFIX.with(|p| p.replace(prefix.to_string()));
    let _restore = Restore(prev);
    f()
}

/// The patch a `-fhost-gui` lowering lists the boxes of ([`host_gui_source`]): the [`Request`]'s path, text and
/// `-I` dirs.
#[derive(Clone, Debug)]
pub(crate) struct HostGuiSource {
    pub(crate) path: String,
    pub(crate) text: String,
    pub(crate) include: Vec<String>,
    /// Why the box table could not be made ([`host_gui_failed`]); [`build`] fails with it.
    pub(crate) error: Option<Diag>,
}

thread_local! {
    /// The `-fhost-gui` source of the lowering running on this thread ([`with_host_gui_source`]).
    static HOST_GUI_SOURCE: std::cell::RefCell<Option<HostGuiSource>> = const { std::cell::RefCell::new(None) };
}

/// Under `-fhost-gui` (the build's [`pdlang_control::control::HostOpts::host_gui`]), the patch the lowering running
/// on this thread compiles, whose box table the ctx tail emits (`lower/abi/hostgui.rs`); `None` otherwise.
pub(crate) fn host_gui_source() -> Option<HostGuiSource> {
    HOST_GUI_SOURCE.with(|c| c.borrow().clone())
}

/// The box table of the `-fhost-gui` lowering on this thread could not be made: [`build`] fails with `why`.
pub(crate) fn host_gui_failed(why: Diag) {
    HOST_GUI_SOURCE.with(|c| {
        if let Some(s) = c.borrow_mut().as_mut() {
            s.error = Some(why);
        }
    });
}

/// [`host_gui_source`] = the scope's source while the scope lives; dropping it restores the previous source (on a
/// panic too).
struct HostGuiScope(Option<Option<HostGuiSource>>);

impl HostGuiScope {
    fn set(src: Option<HostGuiSource>) -> Self {
        HostGuiScope(Some(HOST_GUI_SOURCE.with(|c| c.replace(src))))
    }

    /// The [`host_gui_failed`] reason of the lowering run in the scope, if any.
    fn error(&self) -> Option<Diag> {
        HOST_GUI_SOURCE.with(|c| c.borrow_mut().as_mut().and_then(|s| s.error.take()))
    }

    /// Did the lowering run in the scope fail through [`host_gui_failed`]? (Unlike [`Self::error`], keeps the reason.)
    fn error_set(&self) -> bool {
        HOST_GUI_SOURCE.with(|c| c.borrow().as_ref().is_some_and(|s| s.error.is_some()))
    }
}

impl Drop for HostGuiScope {
    fn drop(&mut self) {
        if let Some(s) = self.0.take() {
            HOST_GUI_SOURCE.with(|c| *c.borrow_mut() = s);
        }
    }
}

thread_local! {
    /// The `--ext-path` directories of the compiles on this thread ([`with_ext_path`]).
    static EXT_PATH: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Run `f` (a [`build`] call) with the `--ext-path` directories `dirs`, in search order, then restore the previous
/// ones (on a panic too). [`build`] loads from them the descriptor `<dir>/<class>.desc` of each class the loaded patch
/// names (`pdlang_control::control::ExtClass::load_ext_path`; libpd / pdlang mode) before its `check` runs, and a load's
/// warnings join the [`LoadInfo`]'s. A directory that does not exist, or a descriptor that fails validation, is a
/// [`Failure::Load`]. Empty (the default outside one): the built-in descriptors only. A setting of the compile, not a
/// field of [`Request`], as `--text-line-cap` is.
pub fn with_ext_path<R>(dirs: &[String], f: impl FnOnce() -> R) -> R {
    struct Restore(Vec<String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            EXT_PATH.with(|p| *p.borrow_mut() = std::mem::take(&mut self.0));
        }
    }
    let _restore = Restore(EXT_PATH.with(|p| p.replace(dirs.to_vec())));
    f()
}

thread_local! {
    /// The neutralised nodes of the compiles on this thread ([`with_neutralised`]).
    static NEUTRALISED: std::cell::RefCell<Vec<NodeId>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Run `f` (a [`build`] call) with the nodes `nodes` neutralised, then restore the previous set (on a panic too).
/// [`build`] drops each of them, with every edge into or out of it, from the loaded patch right after the load,
/// before its `check` and the lowering ([`drop_neutralised`]). A node is its index in the loaded patch (canvas id x
/// `SUB_BASE` + ordinal), so a box inside a sub-patch or an abstraction instance is reachable. The driver sets it to
/// build a refused patch again without the boxes already refused, to report the next refusal. Empty (the default
/// outside one): nothing is dropped. A setting of the compile, not a field of [`Request`], as `--ext-path` is.
pub fn with_neutralised<R>(nodes: &[NodeId], f: impl FnOnce() -> R) -> R {
    struct Restore(Vec<NodeId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            NEUTRALISED.with(|p| *p.borrow_mut() = std::mem::take(&mut self.0));
        }
    }
    let _restore = Restore(NEUTRALISED.with(|p| p.replace(nodes.to_vec())));
    f()
}

/// Drop the nodes the enclosing [`with_neutralised`] names from `patch`, with their edges; nothing outside one. A
/// caller that loads a patch itself for the same compile (the driver's queue verdict) calls it after its load.
///
/// When a dropped node is the patch's highest, an unconnected comment (`#X text`, inert in every pass) stays at its
/// index: the desugaring numbers each box it makes from the highest node left, so without it a made box would take
/// a neutralised box's number, and a later refusal of that box would be read as the neutralised one's (and stop the
/// listing) or name it as that box.
pub fn drop_neutralised(patch: &mut Patch) {
    NEUTRALISED.with(|p| {
        let gone = p.borrow();
        if gone.is_empty() {
            return;
        }
        let top = |dropped: bool| {
            patch
                .nodes
                .iter()
                .map(|n| n.index)
                .filter(|i| gone.contains(i) == dropped)
                .max()
        };
        let keep = top(true).filter(|&t| top(false).is_none_or(|k| t > k));
        if let Some(n) = patch.nodes.iter_mut().find(|n| Some(n.index) == keep) {
            *n = Node {
                index: n.index,
                kind: NodeKind::Placeholder,
                name: "text".to_string(),
                args: Vec::new(),
                body: Vec::new(),
            };
        }
        patch
            .nodes
            .retain(|n| Some(n.index) == keep || !gone.contains(&n.index));
        patch
            .edges
            .retain(|e| !gone.contains(&e.src_node) && !gone.contains(&e.dst_node));
    });
}

thread_local! {
    /// The sound-file embedding options of the compiles on this thread ([`with_embed`]).
    static EMBED: std::cell::RefCell<Option<Embed>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` (a [`build`] call) with the sound-file embedding options `e` (`--embed-file=<file>`, `-fembed-files`), then
/// restore the previous ones (on a panic too). [`build`] then embeds each `soundfiler read` they select, after its
/// `check` and before the lowering (`pdlang_control::control::soundfiler::embed_reads`; libpd / pdlang mode). `None`
/// (the default outside one): nothing is embedded and every `soundfiler` keeps its refusal. A setting of the compile,
/// not a field of [`Request`], as `--ext-path` is.
pub fn with_embed<R>(e: Option<Embed>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Embed>);
    impl Drop for Restore {
        fn drop(&mut self) {
            EMBED.with(|p| *p.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(EMBED.with(|p| p.replace(e)));
    f()
}

thread_local! {
    /// Whether the target of the compiles on this thread has a float min / max instruction ([`with_float_min_max`]).
    static FLOAT_MIN_MAX: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Whether the object of `target` with CPU `cpu` (as [`emit_object`] takes them) has a single-precision float min / max
/// instruction that LLVM selects for a flagged compare-and-select: x86_64 (`minss` / `maxss`), arm64 hosts (`fminnm` /
/// `fmaxnm`), wasm32 (`f32.min` / `f32.max`) and the thumbv7em CPUs of [`crate::ARM_CPUS_WITH_MIN_MAX`] (the
/// Cortex-M7's FPv5 `vminnm` / `vmaxnm`); not the Cortex-M4F (FPv4-SP, the thumbv7em default), which has neither.
pub fn has_float_min_max(target: Target, cpu: Option<&str>) -> bool {
    match target {
        Target::Native | Target::Wasm => true,
        Target::Arm => crate::ARM_CPUS_WITH_MIN_MAX.contains(&cpu.unwrap_or(crate::ARM_CPU)),
    }
}

/// Whether the lowering running on this thread may build a form that only pays where the target has a float min /
/// max instruction: what the enclosing [`with_float_min_max`] set, `true` outside one (a module built without a
/// target, as the JIT's and the unit tests' are, keeps the form every target but the Cortex-M4F gets). Read by
/// pdlang mode's `clip~` with constant bounds in order (`minmax-nm`, docs/DESIGN-compat.md): with an instruction it
/// compares the lower bound with the upper select, flagged `nnan nsz`, which LLVM folds into one max and one min;
/// without one it keeps libpd mode's unflagged compare-and-select, whose compares of the input LLVM shares, as the
/// flagged form costs the M4F extra compares and status moves per sample. Read by hvcc mode's per-sample `fmaxf` /
/// `fminf` (`max~`, `min~` and what hvcc builds of them, `vd~`'s clamp, `expr~`'s `max` / `min`): with an instruction
/// the `llvm.maxnum.f32` / `llvm.minnum.f32` call, without one libm's compares and selects, not newlib's call.
pub(crate) fn lowering_has_float_min_max() -> bool {
    FLOAT_MIN_MAX.with(|c| c.get())
}

/// Run `f` (a [`build`] call) with [`lowering_has_float_min_max`] = `has` (the driver passes
/// [`has_float_min_max`] of the object it will emit), then restore the previous value (on a panic too). A setting of
/// the compile, not a field of [`Request`], as `--ext-path` is: the module stays target-neutral otherwise.
pub fn with_float_min_max<R>(has: bool, f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            FLOAT_MIN_MAX.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(FLOAT_MIN_MAX.with(|c| c.replace(has)));
    f()
}

thread_local! {
    /// Whether the target of the compiles on this thread adds in double precision ([`with_double_fpu`]).
    static DOUBLE_FPU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the object of `target` with CPU `cpu` (as [`emit_object`] takes them) is one where the pd modes' exact
/// `osc~` and `phasor~` step their phase as Pd does, with a double-precision add: the thumbv7em CPUs of
/// [`crate::ARM_CPUS_WITH_DOUBLE`] (the Cortex-M7's FPv5-D16 `vadd.f64`). Not the Cortex-M4F (FPv4-SP, the thumbv7em
/// default), where a double add is a libgcc call, and not native or wasm32, which keep the 32-bit form the suite's
/// rows pin.
pub fn has_double_fpu(target: Target, cpu: Option<&str>) -> bool {
    match target {
        Target::Native | Target::Wasm => false,
        Target::Arm => crate::ARM_CPUS_WITH_DOUBLE.contains(&cpu.unwrap_or(crate::ARM_CPU)),
    }
}

/// Whether the lowering running on this thread steps the pd modes' exact `osc~` / `phasor~` phase with a double add:
/// what the enclosing [`with_double_fpu`] set, `false` outside one (a module built without a target, as the JIT's and
/// the unit tests' are, keeps the 32-bit form). The two forms give the same output and state bit for bit
/// (`kernels::pd_phase_add_f64`).
pub(crate) fn lowering_has_double_fpu() -> bool {
    DOUBLE_FPU.with(|c| c.get())
}

/// Run `f` (a [`build`] call) with [`lowering_has_double_fpu`] = `has` (the driver passes [`has_double_fpu`] of the
/// object it will emit), then restore the previous value (on a panic too), as [`with_float_min_max`] does.
pub fn with_double_fpu<R>(has: bool, f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            DOUBLE_FPU.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(DOUBLE_FPU.with(|c| c.replace(has)));
    f()
}

thread_local! {
    /// The object the compiles on this thread will emit ([`with_target`]).
    static LOWERING_TARGET: std::cell::Cell<Target> = const { std::cell::Cell::new(Target::Native) };
}

/// The object the lowering running on this thread builds its module for: what the enclosing
/// [`with_target`] set, [`Target::Native`] outside one (the JIT's and the unit tests' modules). The
/// lowering stamps a wasm32 or thumbv7em module with that target's triple and data layout before it
/// builds anything in it (`crate::stamp_lowering_target`), so each alignment LLVM gives an `alloca`,
/// `load` or `store` is the 32-bit target's.
pub(crate) fn lowering_target() -> Target {
    LOWERING_TARGET.with(|c| c.get())
}

/// Run `f` (a [`build`] call) with [`lowering_target`] = `target` (the object the caller will
/// emit with [`emit_object`]), then restore the previous value (on a panic too), as
/// [`with_float_min_max`] does.
pub fn with_target<R>(target: Target, f: impl FnOnce() -> R) -> R {
    struct Restore(Target);
    impl Drop for Restore {
        fn drop(&mut self) {
            LOWERING_TARGET.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(LOWERING_TARGET.with(|c| c.replace(target)));
    f()
}

/// The intrinsics that `finite_math_only` marks `nnan`.
const MINMAX_INTRINSICS: [&str; 2] = ["llvm.maxnum.f32", "llvm.minnum.f32"];

/// Set the `nnan` fast-math flag on every call to `llvm.maxnum.f32` / `llvm.minnum.f32` in
/// `module`, keeping any flag a call already has; returns how many calls were marked. With `nnan`
/// LLVM may lower the call to a compare and select where the target has no max / min instruction
/// (Cortex-M4F's FPv4-SP), instead of a libm `fmaxf` / `fminf` call; the result differs only when
/// an operand is NaN. Nothing else in the module changes.
pub(crate) fn mark_minmax_nnan(module: &Module) -> usize {
    let mut marked = 0;
    for f in module.get_functions() {
        for bb in f.get_basic_blocks() {
            for inst in bb.get_instructions() {
                if inst.get_opcode() != InstructionOpcode::Call {
                    continue;
                }
                let Ok(call) = CallSiteValue::try_from(inst) else {
                    continue;
                };
                let Some(callee) = call.get_called_fn_value() else {
                    continue;
                };
                let name = callee.get_name().to_bytes();
                if !MINMAX_INTRINSICS.iter().any(|n| n.as_bytes() == name) {
                    continue;
                }
                if let Ok(flags) = inst.get_fast_math_flags() {
                    if inst
                        .set_fast_math_flags(flags | FastMathFlags::NoNaNs)
                        .is_ok()
                    {
                        marked += 1;
                    }
                }
            }
        }
    }
    marked
}

/// Where [`build`] stopped.
// `Lower` holds the refusal and what the loader read; a failure is made once per compile.
#[allow(clippy::large_enum_variant)]
pub enum Failure<E> {
    /// `pdtree::load_patch_file_mode` failed (parse error or refusal).
    Load(LoadError),
    /// The caller's `check` refused the loaded patch.
    Check(E),
    /// The graph walk failed; what the loader read comes with it.
    Lower(Diag, LoadInfo),
    /// The module failed LLVM's verifier (the verifier's text).
    Verify(String),
}

/// One `unused-host-receive` warning per `--host-receive` name (first mention, command-line order) that no receive of `patch`
/// uses, a GUI's receive name included. A name is matched as the control layer matches it (a `$0` in it read as the root
/// canvas's, `with_host_receives`) and named in the warning as the user wrote it.
fn warn_unused_host_receives(patch: &Patch, names: &[String]) {
    let used = pdlang_control::control::recv_names(&pdlang_control::control::desugar_gui(patch));
    let matched: Vec<String> = pdlang_control::control::with_host_receives(
        Some(names.to_vec()),
        pdlang_control::control::host_receives,
    )
    .unwrap_or_default();
    let mut seen: Vec<&String> = Vec::new();
    for (nm, m) in names.iter().zip(&matched) {
        if used.contains(m) || seen.contains(&nm) {
            continue;
        }
        seen.push(nm);
        warn::emit(Warning::new(
            warn::UNUSED_HOST_RECEIVE,
            None,
            format!(
                "--host-receive '{}' is not used: no receive of the patch has this name",
                nm
            ),
        ));
    }
}

/// The plan stage of a graph build, run before the lowering ([`build_planned_module`]) takes its result: the
/// front-end passes and every refusal tried before the control plan ([`plan_front`]), the control plan
/// (`ControlPlan::build`), then its warnings and the signal s~ / r~ plan ([`plan_finish`]), in the order the stderr
/// lines and refusals have always come in. A refusal is in the mode's words (libpd / pdlang mode: Pd's).
pub(crate) fn plan_graph(patch: &Patch, set: &BuildSettings) -> Result<GraphPlan, Diag> {
    let front = plan_front(patch, set.abi)?;
    let ctl = front.run(|| pdlang_control::control::ControlPlan::build(front.ctl_patch()))?;
    plan_finish(front, ctl)
}

/// Load the patch of `req`, set its seeds and mode, run `check` on it, build the module of
/// `req.abi` in `ctx` and verify it. Prints nothing but the lowering's warnings ([`build_warned`] keeps them).
/// The control plan is built before the lowering ([`plan_graph`]) and passed in; both stages read the request's
/// [`BuildSettings`].
// `LoadInfo` grew by its two message lists; the error is returned once per compile.
#[allow(clippy::result_large_err)]
pub fn build<'ctx, E>(
    ctx: &'ctx Context,
    req: &Request,
    check: impl FnOnce(&Patch, &LoadInfo) -> Result<(), E>,
) -> Result<(Module<'ctx>, LoadInfo), Failure<E>> {
    // The class lookup of the mode (pd modes: Pd's built-in first;
    // hvcc mode: hvcc's abstraction first). Plus the `-I` dirs.
    let (mut patch, mut info) =
        pdtree::load_patch_file_include(req.path, req.text, req.compat, req.include)
            .map_err(Failure::Load)?;
    // `with_neutralised`: the boxes the driver has already reported as refused.
    drop_neutralised(&mut patch);
    // `--ext-path`: the descriptors of the classes the loaded patch names, before the check (a loaded class is a known
    // one) and the lowering. hvcc mode reads no descriptor, but a directory that does not exist is an error there too.
    // The compile sees only its own loads, whatever an earlier compile on this thread or another one loaded.
    pdlang_control::control::start_ext_registry();
    let ext_path = EXT_PATH.with(|p| p.borrow().clone());
    if !ext_path.is_empty() {
        let names: Vec<&str> = if req.compat.rules().class_model() == ClassModel::Pd {
            patch
                .nodes
                .iter()
                .filter(|n| n.kind == pdlang_front::pdparse::NodeKind::Object)
                .map(|n| n.name.as_str())
                .collect()
        } else {
            Vec::new()
        };
        let warnings = pdlang_control::control::ExtClass::load_ext_path(&ext_path, &names)
            .map_err(|e| Failure::Load(LoadError::Refused(vec![e])))?;
        // Inside `build_warned` they are kept with the lowering's; otherwise they join the load's.
        if warn::collecting() {
            warnings.into_iter().for_each(warn::emit);
        } else {
            info.warnings.extend(warnings);
        }
    }
    patch.random_seeds = req.random_seeds.clone();
    patch.compat = req.compat;
    patch.precision = req.precision;
    check(&patch, &info).map_err(Failure::Check)?;
    if let Some(e) = EMBED.with(|p| p.borrow().clone()) {
        pdlang_control::control::soundfiler::embed_reads(
            &mut patch,
            req.path,
            req.text,
            req.include,
            &e,
        )
        .map_err(|why| Failure::Lower(why, info.clone()))?;
    }
    // Every load-time read left (no embedding, or not selected) goes to the host (`pdlang_host_load`).
    pdlang_control::control::soundfiler::host_reads(&mut patch, req.text)
        .map_err(|why| Failure::Lower(why, info.clone()))?;
    let precision = if patch.precision.single_in(patch.compat) {
        Precision::Single
    } else {
        Precision::Double
    };
    // `-fhost-gui` (libpd / pdlang mode; the driver refuses it in hvcc mode): the ctx tail lists the patch's boxes.
    let host_gui = (pdlang_control::control::host_opts().host_gui
        && req.compat.rules().host_rules() == HostRules::Pd)
        .then(|| HostGuiSource {
            path: req.path.to_string(),
            text: req.text.to_string(),
            include: req.include.to_vec(),
            error: None,
        });
    let gui_on = host_gui.is_some();
    let host_gui_scope = HostGuiScope::set(host_gui);
    let set = req.settings();
    let lower_all = || {
        with_lowering_sym_prefix(req.sym_prefix, || {
            with_lowering_host_block_multiple(req.host_block_multiple, || {
                with_lowering_precision(precision, || {
                    pdlang_control::control::with_text_line_cap(req.text_line_cap, || {
                        pdlang_control::control::with_max_pending_messages(
                            req.max_pending_messages,
                            || {
                                pdlang_control::control::with_host_atoms(req.host_atoms, || {
                                    pdlang_control::control::with_host_receives(
                                        req.host_receives.map(<[String]>::to_vec),
                                        || {
                                            // A receive that is not exposed and has no sender never fires: it is lowered
                                            // unconnected.
                                            let (patch, w) =
                                                pdlang_control::control::without_unexposed_recvs(
                                                    &patch,
                                                );
                                            w.into_iter().for_each(warn::emit);
                                            let plan = plan_graph(&patch, &set)?;
                                            with_lowering_max_sr(set.max_sr, || {
                                                build_planned_module(ctx, MODULE_NAME, &plan, &set)
                                            })
                                        },
                                    )
                                })
                            },
                        )
                    })
                })
            })
        })
    };
    // Under `-fhost-gui` a lowering attempt that is refused may have listed its boxes' `host-gui-box` warnings
    // (`abi/hostgui.rs` `dead_box_warnings`) before the refusal: they are kept only when the lowering succeeds, so a
    // refused patch shows its refusal alone. Without the flag the warnings go out as they are raised.
    let lowered = if gui_on {
        let (r, ws) = warn::collect(lower_all);
        let failed = r.is_err() || host_gui_scope.error_set();
        ws.into_iter()
            .filter(|w| !(failed && w.name == warn::HOST_GUI_BOX))
            .for_each(warn::emit);
        r
    } else {
        lower_all()
    };
    let host_gui_error = host_gui_scope.error();
    drop(host_gui_scope);
    let module = match lowered {
        Ok(m) => m,
        Err(e) => return Err(Failure::Lower(e, info)),
    };
    if let Some(e) = host_gui_error {
        return Err(Failure::Lower(e, info));
    }
    if let Some(names) = req.host_receives {
        warn_unused_host_receives(&patch, names);
    }
    // `--host-send` names (the build's thread setting, `with_host_opts`) no send of the patch uses: either the patch
    // has sends of the name that nothing makes send, or none.
    let sends = pdlang_control::control::host_opts().sends;
    let unused = if sends.is_empty() {
        Vec::new()
    } else {
        let desugared = pdlang_control::control::desugar_gui(&patch);
        pdlang_control::control::unused_host_sends(&desugared, &sends)
    };
    for (nm, has_sends) in unused {
        let why = if has_sends {
            "no message reaches the patch's sends to this name"
        } else {
            "no send of the patch has this name"
        };
        warn::emit(Warning::new(
            warn::UNUSED_HOST_SEND,
            None,
            format!("--host-send '{}' is not used: {}", nm, why),
        ));
    }
    if req.finite_math_only && req.compat.rules().host_rules() == HostRules::Hvcc {
        mark_minmax_nnan(&module);
    }
    if req.math_host {
        hostmath::import_host_maths(&module);
    }
    if let Err(e) = module.verify() {
        return Err(Failure::Verify(e.to_string()));
    }
    // hvcc mode refuses a `#X connect` to a missing box, outlet or inlet (hvcc fails on it), after
    // every other check, so a patch refused before keeps its diagnostic.
    if !info.hvcc_refusals.is_empty() {
        return Err(Failure::Load(LoadError::Refused(info.hvcc_refusals)));
    }
    Ok((module, info))
}

/// [`build`] returning the warnings of the descriptor load and the lowering (`--ext-path` overrides, the control
/// plan's, the front-end passes', the queue's), in the order they were raised and each once, instead of printing
/// them; on a failure too (those raised before it). The load's own warnings stay in [`LoadInfo::warnings`] (the
/// `check` sees them first). [`build`] alone prints the lowering's warnings on standard error as
/// `pdlang: warning: ...` lines, as the `render-emit-*` and `dev` commands show them.
#[allow(clippy::result_large_err, clippy::type_complexity)]
pub fn build_warned<'ctx, E>(
    ctx: &'ctx Context,
    req: &Request,
    check: impl FnOnce(&Patch, &LoadInfo) -> Result<(), E>,
) -> (Result<(Module<'ctx>, LoadInfo), Failure<E>>, Vec<Warning>) {
    warn::collect(|| build(ctx, req, check))
}

/// Emit `module` to an object file at `out` for `target` at mid-end level `opt`; returns the
/// triple used. `cpu` is the native target's `-march=<cpu>` (`None` = the host's CPU and
/// features, [`crate::native_cpu_features`]) or the thumbv7em target's `-mcpu=<cpu>` (`None` =
/// [`crate::ARM_CPU`], [`crate::arm_cpu_features`]); the wasm32 target has a fixed CPU and
/// refuses one.
pub fn emit_object(
    module: &Module,
    target: Target,
    out: &Path,
    opt: u8,
    cpu: Option<&str>,
) -> Result<String, String> {
    emit_object_with(module, target, out, opt, cpu, ExtrtMode::Auto)
}

/// [`emit_object`] with the C externals runtime carried as `extrt` says ([`write_object_with`]).
pub fn emit_object_with(
    module: &Module,
    target: Target,
    out: &Path,
    opt: u8,
    cpu: Option<&str>,
    extrt: ExtrtMode,
) -> Result<String, String> {
    codegen_scope(target == Target::Wasm, || match (target, cpu) {
        (Target::Native, _) => emit_native_object_mode(module, out, opt, cpu, extrt),
        (Target::Arm, _) => {
            let (cpu_name, features) = arm_cpu_features(cpu)
                .ok_or_else(|| format!("unknown target CPU '{}'", cpu.unwrap_or_default()))?;
            emit_object_for_triple_mode(module, out, ARM_TRIPLE, cpu_name, features, opt, extrt)
        }
        (Target::Wasm, Some(c)) => Err(format!(
            "a CPU ('{}') is not selectable for the wasm32 target",
            c
        )),
        (Target::Wasm, None) => emit_object_for_triple_mode(
            module,
            out,
            "wasm32-unknown-unknown",
            "generic",
            "",
            opt,
            extrt,
        ),
    })
}

/// Held by each object emit ([`codegen_scope`]).
static CODEGEN: std::sync::Mutex<()> = std::sync::Mutex::new(());

thread_local! {
    /// Whether this thread is in a [`codegen_scope`] ([`emit_object_with`] opens one, and the
    /// [`write_object_with`] it calls opens none again).
    static IN_CODEGEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f`, the mid-end and code generation of one module through a TargetMachine (`wasm`: a wasm32 one), with every
/// other scope of the process held off and LLVM's `-min-jump-table-entries` (the fewest cases of a switch lowered to
/// a jump table) at its default, 4, unless the target is wasm32. That option is one value for the whole process
/// (`TargetLoweringBase`'s), and the wasm32 backend sets it to 2 whenever it builds its lowering (a switch of two
/// cases is a `br_table`): a native or thumbv7em object emitted after a wasm32 one in the same process, or while one
/// is, would lower a switch of two or three cases (`pdlang_block_info` of a patch with C externals) to a jump table
/// where the object emitted alone has compares. The default is set again at the start of each scope for another
/// target; a wasm32 scope leaves the value to the backend (a TargetMachine's lowering, once built, is reused and does
/// not set it again). Then the options given to [`set_llvm_options`] are set, so they take the place of that
/// default. [`emit_object_with`] and [`write_object_with`] open their own scope; a caller that runs the
/// mid-end or writes through a TargetMachine of its own opens one around both. A scope opened inside another on the
/// same thread is the outer one.
pub fn codegen_scope<R>(wasm: bool, f: impl FnOnce() -> R) -> R {
    if IN_CODEGEN.with(|c| c.get()) {
        return f();
    }
    let _one = CODEGEN.lock().unwrap_or_else(|p| p.into_inner());
    struct Scope;
    impl Drop for Scope {
        fn drop(&mut self) {
            IN_CODEGEN.with(|c| c.set(false));
        }
    }
    IN_CODEGEN.with(|c| c.set(true));
    let _scope = Scope;
    if !wasm {
        default_jump_tables();
    }
    let user = LLVM_OPTIONS.lock().unwrap_or_else(|p| p.into_inner());
    if !user.is_empty() {
        parse_llvm_options(&user.iter().map(|a| a.as_c_str()).collect::<Vec<_>>());
    }
    drop(user);
    f()
}

/// The options [`set_llvm_options`] gave, each scope's after its own.
static LLVM_OPTIONS: std::sync::Mutex<Vec<std::ffi::CString>> = std::sync::Mutex::new(Vec::new());

/// Set the LLVM options (`-unroll-threshold=0`, ...) each later [`codegen_scope`] sets after its own, in one
/// parse by LLVM's option parser, which nothing sets back: they hold for the rest of the process, so they suit a
/// process that compiles once (the driver's `-mllvm` child). LLVM ignores an option it does not know without a
/// word; the caller checks them first. An argument holding a NUL byte is an error.
pub fn set_llvm_options(args: &[String]) -> Result<(), String> {
    let c = args
        .iter()
        .map(|a| {
            std::ffi::CString::new(a.as_str()).map_err(|_| format!("'{}' holds a NUL byte", a))
        })
        .collect::<Result<Vec<_>, _>>()?;
    *LLVM_OPTIONS.lock().unwrap_or_else(|p| p.into_inner()) = c;
    Ok(())
}

/// Set LLVM's `-min-jump-table-entries` to its default ([`codegen_scope`]).
fn default_jump_tables() {
    parse_llvm_options(&[c"-min-jump-table-entries=4"]);
}

/// Parse `args` with LLVM's option parser, as one command line after a program name.
fn parse_llvm_options(args: &[&std::ffi::CStr]) {
    let argv: Vec<*const std::ffi::c_char> = std::iter::once(c"pdlang")
        .chain(args.iter().copied())
        .map(|a| a.as_ptr())
        .collect();
    // SAFETY: argv holds NUL-terminated strings that outlive the call, and LLVM keeps no pointer to them. An option
    // given again takes the last value.
    unsafe {
        inkwell::llvm_sys::support::LLVMParseCommandLineOptions(
            argv.len() as i32,
            argv.as_ptr(),
            c"".as_ptr(),
        )
    };
}

/// How a patch object that imports the C externals runtime ([`imports_extrt`]) carries it: the driver's
/// `-fextrt=`. An object of a patch without C externals is the same under each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtrtMode {
    /// [`Embed`](ExtrtMode::Embed) where the target can carry the runtime and pdlang has it, else
    /// [`External`](ExtrtMode::External): no `-fextrt=`.
    #[default]
    Auto,
    /// The runtime linked into the object ([`with_extrt`]); an error where it cannot be ([`extrt_embed_refusal`]).
    Embed,
    /// The runtime imported, as the class libraries are: the host links `libpdlang_extrt.a`.
    External,
}

/// Why the runtime cannot be linked into an object of `module` for the LLVM triple `triple`, or `None` when it can
/// or `module` imports none of it ([`imports_extrt`]): a Mach-O target (it has no COMDAT groups, which keep one copy
/// of the runtime in a link of several patches), or a target pdlang was built without the runtime for
/// ([`pdlang_extrt::for_triple`]).
pub fn extrt_embed_refusal(module: &Module, triple: &str) -> Option<String> {
    if !imports_extrt(module) {
        return None;
    }
    if is_macho(triple) {
        return Some(format!(
            "the C externals runtime cannot be linked into a Mach-O object ('{}'): Mach-O has no COMDAT groups",
            triple
        ));
    }
    if pdlang_extrt::for_triple(triple).is_none() {
        return Some(format!(
            "this pdlang was built without the C externals runtime for '{}' (no clang at $PDLANG_EXTRT_CLANG or \
             $LLVM_SYS_231_PREFIX/bin/clang when pdlang was built)",
            triple
        ));
    }
    None
}

fn is_macho(triple: &str) -> bool {
    ["apple", "darwin", "macos"]
        .iter()
        .any(|s| triple.contains(s))
}

/// Write `module`, after the mid-end, as an object at `out` through `tm`. A module that imports the C externals
/// runtime (a declared `pdlang_ext_*` function) gets the runtime of `tm`'s target ([`pdlang_extrt::for_triple`])
/// linked into a copy of it first ([`with_extrt`]), so the object defines the runtime and a host links only the
/// class libraries beside it; `module` itself is left as it was. Any other module, a Mach-O target's and a target
/// pdlang was built without a runtime for are written as they are: [`write_object_with`] at [`ExtrtMode::Auto`].
pub fn write_object(module: &Module, tm: &TargetMachine, out: &Path) -> Result<(), String> {
    write_object_with(module, tm, out, ExtrtMode::Auto)
}

/// [`write_object`] with the runtime carried as `extrt` says: [`ExtrtMode::External`] writes `module` as it is,
/// importing the runtime; [`ExtrtMode::Embed`] is an error where [`extrt_embed_refusal`] names a reason.
pub fn write_object_with(
    module: &Module,
    tm: &TargetMachine,
    out: &Path,
    extrt: ExtrtMode,
) -> Result<(), String> {
    let wasm = tm.get_triple().as_str().to_bytes().starts_with(b"wasm32");
    codegen_scope(wasm, || write_object_scoped(module, tm, out, extrt))
}

/// [`write_object_with`] in its [`codegen_scope`].
fn write_object_scoped(
    module: &Module,
    tm: &TargetMachine,
    out: &Path,
    extrt: ExtrtMode,
) -> Result<(), String> {
    if extrt == ExtrtMode::Embed {
        let triple = tm.get_triple();
        if let Some(why) = extrt_embed_refusal(module, &triple.as_str().to_string_lossy()) {
            return Err(why);
        }
    }
    let linked = match extrt {
        ExtrtMode::External => None,
        ExtrtMode::Auto | ExtrtMode::Embed => with_extrt(module, tm)?,
    };
    if let Some(linked) = linked {
        return tm
            .write_to_file(&linked, FileType::Object, out)
            .map_err(|e| e.to_string());
    }
    // Under the wasm32 setjmp options (`wasm_sjlj_options`) the code generator's setjmp lowering declares
    // `llvm.wasm.throw` in every module it writes, used or not; the object is the same, and the declaration is
    // dropped again so the module reads as before the emit (the `render-emit-*` commands print it afterwards).
    const THROW: &str = "llvm.wasm.throw";
    let had_throw = module.get_function(THROW).is_some();
    tm.write_to_file(module, FileType::Object, out)
        .map_err(|e| e.to_string())?;
    if let Some(f) = module.get_function(THROW) {
        if !had_throw
            && inkwell::values::BasicValue::get_first_use(&f.as_global_value().as_pointer_value())
                .is_none()
        {
            // SAFETY: an unused declaration the emit added; nothing refers to it.
            unsafe { f.delete() };
        }
    }
    Ok(())
}

/// Whether `module` declares a `pdlang_ext_*` function: a patch with C externals, whose `pdlang_init` starts the
/// runtime. The module's own definitions of that prefix (`pdlang_ext_failed`, ...) do not count.
pub(crate) fn imports_extrt(module: &Module) -> bool {
    module.get_functions().any(|f| {
        f.as_global_value().is_declaration() && f.get_name().to_bytes().starts_with(b"pdlang_ext_")
    })
}

/// A copy of `module` with the C externals runtime for `tm`'s triple linked in, or `None` when `module` imports
/// none of it ([`imports_extrt`]), the triple is Mach-O's (which has no COMDAT) or pdlang has no runtime for it.
///
/// Each of the runtime's definitions goes in a COMDAT group of its own, `pdlang_extrt_<ABI>.<name>`
/// ([`pdlang_extrt::ABI`]), so the objects of several patches keep one copy of each definition in a link, and
/// a `--gc-sections` link drops the ones no patch reaches; on ELF each also goes in a section of its own
/// ([`group_runtime`]). The runtime is linked after the mid-end, so every object of one pdlang carries the same
/// definitions: no pass removes, merges or inlines its parts into the patch's code. Objects of two ABI versions
/// carry groups of two names that both define `gensym`, and their link fails on the duplicate.
pub(crate) fn with_extrt<'ctx>(
    module: &Module<'ctx>,
    tm: &TargetMachine,
) -> Result<Option<Module<'ctx>>, String> {
    if !imports_extrt(module) {
        return Ok(None);
    }
    let triple = tm.get_triple();
    let t = triple.as_str().to_string_lossy().to_string();
    if is_macho(&t) {
        return Ok(None);
    }
    let Some(bc) = pdlang_extrt::for_triple(&t) else {
        return Ok(None);
    };
    let buf = MemoryBuffer::create_from_memory_range(bc, "pdlang_extrt");
    let rt = Module::parse_bitcode_from_buffer(&buf, module.get_context())
        .map_err(|e| format!("the externals runtime's bitcode: {}", e))?;
    let layout = tm.get_target_data().get_data_layout();
    rt.set_triple(&triple);
    rt.set_data_layout(&layout);
    group_runtime(&rt, !t.starts_with("wasm32"));
    if t.starts_with("thumb") {
        retarget_runtime(&rt, tm);
    }
    let linked = module.clone();
    linked.set_triple(&triple);
    linked.set_data_layout(&layout);
    linked
        .link_in_module(rt)
        .map_err(|e| format!("linking the externals runtime: {}", e))?;
    Ok(Some(linked))
}

/// Give each function of the thumbv7em runtime `rt` the CPU and features of `tm`, the `-mcpu=` of the patch: the
/// runtime's bitcode is compiled once, for the Cortex-M4F (FPv4-SP-D16), and a function keeps clang's
/// `target-cpu` / `target-features` over the TargetMachine's, so on the Cortex-M7 its double arithmetic (the clocks'
/// times) would stay `__aeabi_d*` calls where FPv5-D16 has the instructions. The float ABI is the triple's
/// (`eabihf`) on both, so the runtime's calls are unchanged.
fn retarget_runtime(rt: &Module, tm: &TargetMachine) {
    let ctx = rt.get_context();
    let cpu = tm.get_cpu().to_string_lossy().to_string();
    let features = tm.get_feature_string().to_string_lossy().to_string();
    for f in rt.get_functions() {
        if f.as_global_value().is_declaration() {
            continue;
        }
        for (key, value) in [("target-cpu", &cpu), ("target-features", &features)] {
            f.remove_string_attribute(AttributeLoc::Function, key);
            f.add_attribute(
                AttributeLoc::Function,
                ctx.create_string_attribute(key, value),
            );
        }
    }
}

/// Put each definition of the runtime's module `rt` in its COMDAT group `pdlang_extrt_<ABI>.<name>`, and with
/// `sections` (ELF) each function in `.text.<name>` and each named global in `.rodata.<name>`, `.bss.<name>`,
/// `.data.<name>` or, thread-local, `.tbss.<name>` / `.tdata.<name>`: what clang's `-ffunction-sections
/// -fdata-sections` give, which a TargetMachine made through LLVM's C API cannot be asked for. A private global
/// (a string literal) keeps the code generator's mergeable section. LLVM's own globals (`llvm.used`, ...) are left.
fn group_runtime(rt: &Module, sections: bool) {
    let group = |name: &str| {
        rt.get_or_insert_comdat(&format!("pdlang_extrt_{}.{}", pdlang_extrt::ABI, name))
    };
    for f in rt.get_functions() {
        if f.as_global_value().is_declaration() {
            continue;
        }
        let name = f.get_name().to_string_lossy().to_string();
        if sections {
            f.set_section(Some(&format!(".text.{}", name)));
        }
        f.as_global_value().set_comdat(group(&name));
    }
    for g in rt.get_globals() {
        let name = g.get_name().to_string_lossy().to_string();
        if g.is_declaration() || name.starts_with("llvm.") {
            continue;
        }
        if sections && g.get_linkage() != Linkage::Private && g.get_section().is_none() {
            let zero = g.get_initializer().is_some_and(|i| {
                // SAFETY: `i` is a live constant of `rt`.
                unsafe { inkwell::llvm_sys::core::LLVMIsNull(i.as_value_ref()) != 0 }
            });
            let kind = match (g.is_thread_local(), g.is_constant(), zero) {
                (true, _, true) => "tbss",
                (true, _, false) => "tdata",
                (false, true, _) => "rodata",
                (false, false, true) => "bss",
                (false, false, false) => "data",
            };
            g.set_section(Some(&format!(".{}.{}", kind, name)));
        }
        g.set_comdat(group(&name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdlang_front::ids::NodeId;

    const OSC: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 80 dac~;\n\
                       #X connect 0 0 1 0;\n";

    fn req<'a>(text: &'a str, abi: Abi) -> Request<'a> {
        Request {
            path: "pcomp_test.pd",
            text,
            compat: CompatMode::Hvcc,
            random_seeds: Some(vec![7]),
            noise_seeds: None,
            max_sr: 48000,
            abi,
            include: &[],
            finite_math_only: false,
            math_host: false,
            precision: Precision::Double,
            sym_prefix: "",
            text_line_cap: 64,
            max_pending_messages: pdlang_control::control::PD_DELAY_SLOTS_MAX,
            host_atoms: pdlang_control::control::HostAtoms::All,
            host_receives: None,
            host_block_multiple: 1,
        }
    }

    /// `max~`, `min~` and `clip~` (a maxnum and a minnum each, in hvcc mode).
    const MINMAX: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 max~ 0.2;\n\
                          #X obj 130 60 min~ 0.3;\n#X obj 230 60 clip~ -0.5 0.5;\n#X obj 30 100 dac~;\n\
                          #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n\
                          #X connect 1 0 4 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n";

    fn ir(compat: CompatMode, finite_math_only: bool) -> String {
        ir_of(MINMAX, compat, finite_math_only)
    }

    fn ir_of(text: &str, compat: CompatMode, finite_math_only: bool) -> String {
        let ctx = Context::create();
        let mut r = req(text, Abi::Ctx);
        r.compat = compat;
        r.finite_math_only = finite_math_only;
        let (m, _) = build(&ctx, &r, |_, _| -> Result<(), ()> { Ok(()) })
            .ok()
            .expect("min / max patch builds");
        m.print_to_string().to_string()
    }

    /// `finite_math_only` in hvcc mode: `nnan` on every maxnum / minnum call and nothing else
    /// (the texts are equal with the flag removed); the pd modes ignore it.
    #[test]
    fn finite_math_only_marks_minmax_nnan_in_hvcc_mode_only() {
        let off = ir(CompatMode::Hvcc, false);
        let on = ir(CompatMode::Hvcc, true);
        let calls = |t: &str, pat: &str| t.lines().filter(|l| l.contains(pat)).count();
        let minmax = calls(&on, "@llvm.maxnum.f32(") + calls(&on, "@llvm.minnum.f32(");
        assert!(minmax >= 4, "max~, min~, clip~: {} calls\n{}", minmax, on);
        assert_eq!(calls(&on, "call nnan float @llvm.m"), minmax - 2, "{}", on); // less the 2 declares
        assert_eq!(calls(&off, "nnan"), 0);
        assert_eq!(on.replace("call nnan float", "call float"), off);
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert_eq!(ir(mode, true), ir(mode, false), "{:?}", mode);
        }
    }

    /// Both ABIs build and verify; the check sees the patch with the request's seeds and mode.
    #[test]
    fn builds_both_abis_and_check_sees_settings() {
        let ctx = Context::create();
        for (abi, entry) in [(Abi::Render, "pdlang_render"), (Abi::Ctx, "pdlang_process")] {
            let mut seen = None;
            let (m, _) = build(&ctx, &req(OSC, abi), |p, _| -> Result<(), ()> {
                seen = Some((p.random_seeds.clone(), p.compat));
                Ok(())
            })
            .ok()
            .expect("test patch builds");
            assert!(
                m.get_function(entry).is_some(),
                "{:?} module lacks {}",
                abi,
                entry
            );
            assert_eq!(seen, Some((Some(vec![7]), CompatMode::Hvcc)));
        }
    }

    /// A parse failure stops at the load (the check never runs); a check failure stops before the
    /// lowering; a lowering failure carries what the loader read.
    #[test]
    fn failures_name_their_stage() {
        let ctx = Context::create();
        let bad = "#N canvas 0 0 450 300 12;\n#X connect 0 zero 1 0;\n";
        let mut ran = false;
        let r = build(&ctx, &req(bad, Abi::Ctx), |_, _| -> Result<(), ()> {
            ran = true;
            Ok(())
        });
        assert!(matches!(r, Err(Failure::Load(LoadError::Parse(_)))));
        assert!(!ran, "the check runs only after a load");

        let r = build(&ctx, &req(OSC, Abi::Ctx), |_, _| Err("no"));
        assert!(matches!(r, Err(Failure::Check("no"))));

        let unknown = "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n\
                       #X obj 30 55 pcomp_no_such_class 3;\n#X obj 30 80 dac~;\n#X connect 0 0 1 0;\n\
                       #X connect 1 0 2 0;\n";
        let r = build(&ctx, &req(unknown, Abi::Render), |_, _| -> Result<(), ()> {
            Ok(())
        });
        match r {
            Err(Failure::Lower(e, info)) => {
                assert!(e.text().contains("pcomp_no_such_class"), "{}", e);
                assert_eq!(info.instances, 0);
            }
            _ => panic!("expected a lowering failure"),
        }
    }

    /// A patch with a `[print]` so the module imports the host hook `pdlang_host_print`, to prove
    /// the hook is never prefixed.
    const PRINTS: &str = "#N canvas 0 0 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 60 1;\n\
                          #X obj 30 90 print hello;\n#X obj 30 120 osc~ 440;\n#X obj 30 150 dac~;\n\
                          #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";

    /// The ctx-ABI entry points, by their `format!` base names: every patch defines all of them (one
    /// it does not use as a stub), so the tests below check each on a patch with no delay line,
    /// audio input, host receiver or host parameter.
    const CTX_ENTRY_BASES: &[&str] = &[
        "pdlang_ctx_size",
        "pdlang_ctx_max_sr",
        "pdlang_init",
        "pdlang_init_blocks",
        "pdlang_heap_size",
        "pdlang_heap_stats",
        "pdlang_process",
        "pdlang_num_inputs",
        "pdlang_process_in",
        "pdlang_send",
        "pdlang_param_info",
        "pdlang_block_info",
    ];

    fn ctx_module(text: &str, sym_prefix: &str) -> String {
        let ctx = Context::create();
        let mut r = req(text, Abi::Ctx);
        r.sym_prefix = sym_prefix;
        r.random_seeds = None;
        let built = build(&ctx, &r, |_, _| -> Result<(), ()> { Ok(()) });
        let m = match built {
            Ok((m, _)) => m,
            Err(Failure::Lower(e, _)) => panic!("lower failed: {e}"),
            Err(Failure::Verify(e)) => panic!("verify failed: {e}"),
            Err(Failure::Load(_)) => panic!("load failed"),
            Err(Failure::Check(_)) => panic!("check failed"),
        };
        m.print_to_string().to_string()
    }

    /// Does the module define (a body) an external function named `name`?
    fn defines(ir: &str, name: &str) -> bool {
        ir.lines()
            .any(|l| l.starts_with("define ") && l.contains(&format!("@{}(", name)))
    }

    /// `--symbol-prefix=foo_`: every defined ctx entry point is `foo_pdlang_*`, the base name is
    /// gone, and the host hook `pdlang_host_print` (the object only imports it) keeps its name.
    #[test]
    fn sym_prefix_renames_defined_entry_points_only() {
        let ir = ctx_module(PRINTS, "foo_");
        for base in CTX_ENTRY_BASES {
            assert!(
                defines(&ir, &format!("foo_{}", base)),
                "missing foo_{}\n{}",
                base,
                ir
            );
            assert!(
                !defines(&ir, base),
                "base name {} still defined\n{}",
                base,
                ir
            );
        }
        // The host hook is an import (a bare `declare`), never defined and never prefixed.
        assert!(
            ir.contains("@pdlang_host_print("),
            "host hook absent\n{}",
            ir
        );
        assert!(
            !ir.contains("@foo_pdlang_host_print("),
            "host hook was prefixed\n{}",
            ir
        );
    }

    /// Empty prefix (the default): names are exactly today's, so default output is unchanged.
    #[test]
    fn empty_sym_prefix_keeps_base_names() {
        let ir = ctx_module(PRINTS, "");
        for base in CTX_ENTRY_BASES {
            assert!(defines(&ir, base), "missing {}\n{}", base, ir);
        }
        assert!(ir.contains("@pdlang_host_print("), "{}", ir);
        // No stray prefixed name leaked in.
        assert!(!ir.contains("@foo_pdlang"), "{}", ir);
    }

    /// Two builds with different prefixes expose disjoint entry-point names: linking both into one
    /// binary cannot collide on `pdlang_init` / `pdlang_process` / etc.
    #[test]
    fn two_prefixes_give_disjoint_entry_points() {
        let a = ctx_module(OSC, "a_");
        let b = ctx_module(OSC, "b_");
        for base in CTX_ENTRY_BASES {
            assert!(defines(&a, &format!("a_{}", base)), "{}", a);
            assert!(!defines(&a, &format!("b_{}", base)), "{}", a);
            assert!(defines(&b, &format!("b_{}", base)), "{}", b);
            assert!(!defines(&b, &format!("a_{}", base)), "{}", b);
        }
    }

    /// `pdlang_render` (the render ABI's single defined entry point) is prefixed too.
    #[test]
    fn sym_prefix_renames_render_entry_point() {
        let on = ctx_or_render(OSC, Abi::Render, "foo_");
        assert!(defines(&on, "foo_pdlang_render"), "{}", on);
        assert!(!defines(&on, "pdlang_render"), "{}", on);
        let off = ctx_or_render(OSC, Abi::Render, "");
        assert!(defines(&off, "pdlang_render"), "{}", off);
    }

    /// The real (non-stub) forms are prefixed too: a patch with a delay line (`pdlang_ctx_max_sr`)
    /// and an `adc~` input (`pdlang_num_inputs`, `pdlang_process_in`, and `pdlang_process` on silence).
    #[test]
    fn sym_prefix_renames_conditional_entry_points() {
        // adc~ -> delwrite~/delread~ -> dac~: delay lines and an audio input.
        let patch =
            "#N canvas 0 0 450 300 12;\n#X obj 30 30 adc~;\n#X obj 30 60 delwrite~ d 100;\n\
                     #X obj 30 90 delread~ d 10;\n#X obj 30 120 dac~;\n\
                     #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
        let ir = ctx_module(patch, "foo_");
        for base in CTX_ENTRY_BASES {
            assert!(
                defines(&ir, &format!("foo_{}", base)),
                "missing foo_{}\n{}",
                base,
                ir
            );
            assert!(!defines(&ir, base), "base {} still defined\n{}", base, ir);
        }
    }

    fn ctx_or_render(text: &str, abi: Abi, sym_prefix: &str) -> String {
        let ctx = Context::create();
        let mut r = req(text, abi);
        r.sym_prefix = sym_prefix;
        r.random_seeds = None;
        let (m, _) = build(&ctx, &r, |_, _| -> Result<(), ()> { Ok(()) })
            .ok()
            .expect("patch builds");
        m.print_to_string().to_string()
    }

    /// The record of the classes an `--ext-path` load found is the compile's: a later compile on the same thread
    /// without an `--ext-path` holds no such class. The class is `loop~`'s descriptor under a name no other test
    /// loads.
    #[test]
    fn cyclone_classes_extpath_record_is_cleared_by_a_compile_without_one() {
        use pdlang_control::cyclone_classes::is_ext_path_class;
        let loop_desc = include_str!("../../../externals/descriptors/loop~.desc");
        let d = std::env::temp_dir().join(format!("pdlang_compile_extpath_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp dir");
        std::fs::write(
            d.join("pcompextp~.desc"),
            loop_desc.replace("class              loop~", "class              pcompextp~"),
        )
        .expect("write");
        let with_ext =
            "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 3;\n#X obj 30 60 pcompextp~;\n\
                        #X obj 30 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let compile = |text: &str| {
            let ctx = Context::create();
            let mut r = req(text, Abi::Ctx);
            r.compat = CompatMode::Pdlang;
            build(&ctx, &r, |_, _| -> Result<(), ()> { Ok(()) })
                .ok()
                .map(|_| ())
        };
        let dirs = [d.to_string_lossy().to_string()];
        assert!(with_ext_path(&dirs, || compile(with_ext)).is_some());
        assert!(is_ext_path_class("pcompextp~"));
        assert!(compile(OSC).is_some());
        assert!(!is_ext_path_class("pcompextp~"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A neutralised box that is the patch's highest leaves an unconnected comment at its index, so the boxes the
    /// desugaring numbers from the highest node never take it; a lower one is dropped whole, and nothing is dropped
    /// outside a `with_neutralised`.
    #[test]
    fn drop_neutralised_keeps_the_highest_index_as_a_comment() {
        let text = "#N canvas 0 0 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 60 *~ 0.5;\n\
                    #X obj 30 90 dac~;\n#X msg 130 30 \\; foo 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let loaded = pdlang_front::pdparse::parse_patch(text).unwrap();
        let dropped = |gone: &[NodeId]| {
            let mut p = loaded.clone();
            with_neutralised(gone, || drop_neutralised(&mut p));
            p
        };
        let mut p = loaded.clone();
        drop_neutralised(&mut p);
        assert_eq!(p, loaded);
        let p = dropped(&[NodeId::new(1), NodeId::new(3)]);
        let shape: Vec<(usize, NodeKind, &str)> = p
            .nodes
            .iter()
            .map(|n| (n.index.index(), n.kind, n.name.as_str()))
            .collect();
        assert_eq!(
            shape,
            [
                (0, NodeKind::Object, "osc~"),
                (2, NodeKind::Object, "dac~"),
                (3, NodeKind::Placeholder, "text"),
            ]
        );
        assert!(p.nodes[2].args.is_empty() && p.nodes[2].body.is_empty());
        assert!(p.edges.is_empty());
        let p = dropped(&[NodeId::new(1)]);
        assert_eq!(
            p.nodes.iter().map(|n| n.index).collect::<Vec<_>>(),
            [NodeId::new(0), NodeId::new(2), NodeId::new(3)]
        );
        assert_eq!(p.nodes[2], loaded.nodes[3]);
    }
}
