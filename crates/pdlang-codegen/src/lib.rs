//! pdlang codegen layer: the IR lowering ([`lower`]: the graph walk that
//! lowers a parsed patch to LLVM IR, `pdlang_render` or the persistent-state ABI of docs/STATE-ABI.md),
//! the LLVM IR mid-end pipeline run before every emit ([`midend`]), the
//! load -> build -> verify sequence both CLI halves call ([`compile`]), and (this module) target setup
//! and object emission for native, wasm32 and thumbv7em (Cortex-M4F, or the M7: [`ARM_CPUS`]) through pdlang's own inkwell
//! `TargetMachine`s. It depends on the front end (`crates/pdlang-front`) and the control layer
//! (`crates/pdlang-control`); the root crate `pdlang` re-exports it under the old paths.

use inkwell::module::Module;
use inkwell::targets::{
    CodeModel, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};
use inkwell::OptimizationLevel;
use std::path::Path;

/// The load -> build -> verify sequence and object emit both CLI halves call.
pub mod compile;
pub mod lower;
pub mod midend;
/// The committed render-ABI refs `crates/pdlang-codegen/testdata/render-refs/pdlang_render*`, byte for byte.
#[cfg(test)]
mod render_refs_tests;
pub use lower::{
    build_ctx_module_from_graph_seeded, build_module_from_graph, build_module_from_graph_seeded,
    hv_noise_init_state,
};

/// Initialize every target backend LLVM was built with.
pub fn init_all_targets() {
    Target::initialize_all(&InitializationConfig::default());
}

/// OWL / Cortex-M4F target triple. Written in the short form;
/// [`emit_object_for_triple`] normalizes it to `thumbv7em-none-unknown-eabihf`
/// before building the TargetMachine — WITHOUT that normalization LLVM's
/// `Triple` constructor parses the 3-component string positionally
/// (arch-vendor-OS), so `eabihf` lands in the OS slot, the environment is
/// Unknown, `ARMBaseTargetMachine::isTargetHardFloat()` is false and LLVM
/// silently picks the SOFT-float calling convention.
pub const ARM_TRIPLE: &str = "thumbv7em-none-eabihf";
/// Cortex-M4 (the OWL MCU).
pub const ARM_CPU: &str = "cortex-m4";
/// FPv4-SP-D16: single-precision VFPv4 with 16 D registers — the FPU a
/// Cortex-M4F actually has (`-mfpu=fpv4-sp-d16`). NOT `+vfp4`, which in LLVM
/// means VFPv4-D32 WITH double precision (`vdiv.f64`, d16–d31) and faults on
/// the M4F. f64 math (init only) lowers to libgcc `__aeabi_d*` calls instead.
pub const ARM_FEATURES: &str = "+vfp4d16sp";

/// The CPUs `-mcpu=` accepts with the thumbv7em target, each with the feature string its
/// TargetMachine is created with. `cortex-m4` ([`ARM_CPU`], [`ARM_FEATURES`]) is the default: the
/// OWL2's STM32F4. `cortex-m7` with `+fp-armv8d16` is FPv5-D16 (`-mfpu=fpv5-d16`, the FPU of the
/// OWL3's STM32H7, double precision): it has `vmaxnm` / `vminnm` / `vrintm`, so `llvm.maxnum`,
/// `llvm.minnum` and `llvm.floor` are one instruction each where the M4F calls newlib's `fmaxf`,
/// `fminf` and `floorf` (the lowering builds hvcc mode's per-sample `fmaxf` / `fminf` as compares
/// and selects for the M4F instead: [`compile::has_float_min_max`]).
pub const ARM_CPUS: &[(&str, &str)] = &[(ARM_CPU, ARM_FEATURES), ("cortex-m7", "+fp-armv8d16")];

/// The [`ARM_CPUS`] whose FPU has a float min / max instruction (FPv5's `vminnm` / `vmaxnm`):
/// [`compile::has_float_min_max`].
pub(crate) const ARM_CPUS_WITH_MIN_MAX: &[&str] = &["cortex-m7"];

/// The [`ARM_CPUS`] whose FPU adds in double precision (FPv5-D16's `vadd.f64`): [`compile::has_double_fpu`].
pub(crate) const ARM_CPUS_WITH_DOUBLE: &[&str] = &["cortex-m7"];

/// The CPU name and feature string of a thumbv7em TargetMachine: [`ARM_CPU`] and [`ARM_FEATURES`]
/// for `None` (no `-mcpu=`), else the [`ARM_CPUS`] entry of `cpu`; `None` for a CPU outside it.
pub fn arm_cpu_features(cpu: Option<&str>) -> Option<(&'static str, &'static str)> {
    let name = cpu.unwrap_or(ARM_CPU);
    ARM_CPUS.iter().copied().find(|(c, _)| *c == name)
}

/// Emit `module` to a Cortex-M4F (OWL) object: AAPCS-VFP hard-float calling
/// convention + FPv4-SP-D16 instructions only. Same plumbing as wasm. Runs
/// no mid-end (-O0, see [`emit_native_object`]).
pub fn emit_arm_object(module: &Module, out: &Path) -> Result<String, String> {
    emit_arm_object_opt(module, out, 0)
}

/// [`emit_arm_object`] at mid-end level `opt` (0..3 or [`midend::OS_LEVEL`], see [`midend::run`]).
pub fn emit_arm_object_opt(module: &Module, out: &Path, opt: u8) -> Result<String, String> {
    emit_arm_object_cpu(module, out, opt, None)
}

/// [`emit_arm_object_opt`] for the CPU `cpu` ([`arm_cpu_features`]; `None` = [`ARM_CPU`]). The
/// calling convention and the object's symbols do not depend on the CPU; a CPU outside
/// [`ARM_CPUS`] is an error.
pub fn emit_arm_object_cpu(
    module: &Module,
    out: &Path,
    opt: u8,
    cpu: Option<&str>,
) -> Result<String, String> {
    let (cpu_name, features) = arm_cpu_features(cpu)
        .ok_or_else(|| format!("unknown target CPU '{}'", cpu.unwrap_or_default()))?;
    emit_object_for_triple_opt(module, out, ARM_TRIPLE, cpu_name, features, opt)
}

/// Emit `module` to an object file at `out` for an ARBITRARY triple, via
/// pdlang's OWN inkwell `TargetMachine` (NOT clang). The module
/// is stamped with the target's triple + data layout first, so pointer size and
/// alignment are correct for the target (e.g. 32-bit pointers on wasm32). The
/// SAME `module` (e.g. a `build_module_from_graph` result) can thus be emitted for native and
/// wasm32 with only the triple/CPU/features changing — the one-IR-many-targets
/// mechanism. The triple is NORMALIZED first (as `llc -mtriple` does):
/// the TargetMachine derives float ABI etc. from the parsed environment, which
/// a non-normalized `arch-vendor-env` string loses. Already-normalized
/// triples (e.g. `wasm32-unknown-unknown`) are unchanged by this. Returns the
/// normalized triple string used. Runs no mid-end (-O0, see [`emit_native_object`]).
pub fn emit_object_for_triple(
    module: &Module,
    out: &Path,
    triple_str: &str,
    cpu: &str,
    features: &str,
) -> Result<String, String> {
    emit_object_for_triple_opt(module, out, triple_str, cpu, features, 0)
}

/// The normalized triple of `triple_str` and the `TargetMachine` [`emit_object_for_triple_opt`]
/// emits with for it (`cpu`, `features`, static relocation: wasm is not position-independent in
/// the ELF sense, and Static is the correct reloc model for a freestanding wasm or Cortex-M object).
fn cross_target_machine(
    triple_str: &str,
    cpu: &str,
    features: &str,
) -> Result<(TargetTriple, TargetMachine), String> {
    let triple = TargetMachine::normalize_triple(&TargetTriple::create(triple_str));
    if triple.as_str().to_bytes().starts_with(b"wasm32-") {
        wasm_sjlj_options();
    }
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = target
        .create_target_machine(
            &triple,
            cpu,
            features,
            OptimizationLevel::Default,
            RelocMode::Static,
            CodeModel::Default,
        )
        .ok_or_else(|| format!("could not create TargetMachine for {}", triple_str))?;
    Ok((triple, tm))
}

/// Set the wasm32 backend's options the C externals runtime needs (`-wasm-enable-sjlj -wasm-use-legacy-eh=false`, as
/// `externals/build.sh` builds it): it leaves a refused allocation by `longjmp`, which wasm32 lowers to exception
/// handling, and without them a link of an object carrying the runtime fails on `undefined symbol: setjmp`. They
/// are options of the process's LLVM, set once, before the first wasm32 TargetMachine; a module that calls no
/// `setjmp` is emitted byte for byte as without them.
fn wasm_sjlj_options() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let args = [
            c"pdlang",
            c"-wasm-enable-sjlj",
            c"-wasm-use-legacy-eh=false",
        ];
        let argv: Vec<*const std::ffi::c_char> = args.iter().map(|a| a.as_ptr()).collect();
        // SAFETY: argv holds NUL-terminated strings that outlive the call, and LLVM keeps no pointer to them.
        unsafe {
            inkwell::llvm_sys::support::LLVMParseCommandLineOptions(
                argv.len() as i32,
                argv.as_ptr(),
                c"".as_ptr(),
            )
        };
    });
}

/// Stamp `module`, before anything is built in it, with the triple and data layout of the object
/// `target` emits ([`compile::emit_object`]): wasm32's, or thumbv7em's (its data layout is the
/// same for every CPU of [`ARM_CPUS`]). LLVM's IR builder gives each `alloca`, `load` and `store`
/// it builds without an explicit alignment the alignment of the module's data layout at that
/// moment, so a module lowered unstamped carries LLVM's default layout's (64-bit pointers, align 8)
/// into a 32-bit object, where a pointer field of a 12-byte struct is only 4-aligned. A native
/// module is left unstamped: its `-O0` IR carries no triple or data layout (the committed render
/// refs), and LLVM's default layout gives the types the lowering uses x86-64's alignments.
pub(crate) fn stamp_lowering_target(
    module: &Module,
    target: compile::Target,
) -> Result<(), String> {
    let (triple, cpu, features) = match target {
        compile::Target::Native => return Ok(()),
        compile::Target::Wasm => ("wasm32-unknown-unknown", "generic", ""),
        compile::Target::Arm => {
            let (cpu, features) = arm_cpu_features(None).expect("ARM_CPU is in ARM_CPUS");
            (ARM_TRIPLE, cpu, features)
        }
    };
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(init_all_targets);
    let (triple, tm) = cross_target_machine(triple, cpu, features)?;
    module.set_triple(&triple);
    module.set_data_layout(&tm.get_target_data().get_data_layout());
    Ok(())
}

/// [`emit_object_for_triple`] at mid-end level `opt` (0..3 or [`midend::OS_LEVEL`], see [`midend::run`]).
pub fn emit_object_for_triple_opt(
    module: &Module,
    out: &Path,
    triple_str: &str,
    cpu: &str,
    features: &str,
    opt: u8,
) -> Result<String, String> {
    emit_object_for_triple_mode(
        module,
        out,
        triple_str,
        cpu,
        features,
        opt,
        compile::ExtrtMode::Auto,
    )
}

/// [`emit_object_for_triple_opt`] with the C externals runtime carried as `extrt` says
/// ([`compile::write_object_with`]).
pub(crate) fn emit_object_for_triple_mode(
    module: &Module,
    out: &Path,
    triple_str: &str,
    cpu: &str,
    features: &str,
    opt: u8,
    extrt: compile::ExtrtMode,
) -> Result<String, String> {
    let (triple, tm) = cross_target_machine(triple_str, cpu, features)?;
    // Stamp the module with this target's triple + data layout so codegen uses
    // the target's pointer size / alignment (critical for wasm32). A module the
    // lowering built for this target ([`stamp_lowering_target`]) already has them.
    module.set_triple(&triple);
    module.set_data_layout(&tm.get_target_data().get_data_layout());
    // wasm32 has no fused f32 op, so `llvm.fma.f32` lowers to a call to the
    // libc `fmaf`. wasi-sdk 34's `fmaf` is correctly rounded (0 mismatches vs
    // glibc on 6,500,002 triples), so the intrinsic is emitted as-is on every target.
    let wasm = triple.as_str().to_bytes().starts_with(b"wasm32");
    compile::codegen_scope(wasm, || {
        midend::run(module, &tm, opt)?;
        compile::write_object_with(module, &tm, out, extrt)
    })?;
    Ok(triple.as_str().to_string_lossy().to_string())
}

/// Emit `module` to a native object file at `out` via the host TargetMachine.
/// Returns the host triple used. Runs no pipeline (-O0): the plain `emit_*` functions emit the
/// lowering's IR as-is (on wasm32 and thumbv7em with `nounwind` added, [`midend::run`]), which the
/// IR locks (unit tests; the committed `crates/pdlang-codegen/testdata/render-refs/pdlang_render*` refs, which `render_refs_tests` checks) pin. The product paths (driver, `render-emit-*`) call the `_opt` variants.
pub fn emit_native_object(module: &Module, out: &Path) -> Result<String, String> {
    emit_native_object_opt(module, out, 0)
}

/// The CPU names `-march=` accepts on an x86_64 host: clang's list for x86_64 (its "valid target
/// CPU values" note, LLVM 23). LLVM itself has no check a caller can run: an unknown name only
/// warns ("'<cpu>' is not a recognized processor for this target (ignoring processor)") and the
/// x86_64 backend then aborts the process ("64-bit code requested on a subtarget that doesn't
/// support it"), so the driver refuses a name outside this list first.
pub const X86_64_CPUS: &[&str] = &[
    "nocona",
    "core2",
    "penryn",
    "bonnell",
    "atom",
    "silvermont",
    "slm",
    "goldmont",
    "goldmont-plus",
    "tremont",
    "nehalem",
    "corei7",
    "westmere",
    "sandybridge",
    "corei7-avx",
    "ivybridge",
    "core-avx-i",
    "haswell",
    "core-avx2",
    "broadwell",
    "skylake",
    "skylake-avx512",
    "skx",
    "cascadelake",
    "cooperlake",
    "cannonlake",
    "icelake-client",
    "rocketlake",
    "icelake-server",
    "tigerlake",
    "sapphirerapids",
    "alderlake",
    "raptorlake",
    "meteorlake",
    "arrowlake",
    "arrowlake-s",
    "lunarlake",
    "gracemont",
    "pantherlake",
    "wildcatlake",
    "novalake",
    "sierraforest",
    "grandridge",
    "graniterapids",
    "graniterapids-d",
    "emeraldrapids",
    "clearwaterforest",
    "diamondrapids",
    "knl",
    "knm",
    "k8",
    "athlon64",
    "athlon-fx",
    "opteron",
    "k8-sse3",
    "athlon64-sse3",
    "opteron-sse3",
    "amdfam10",
    "barcelona",
    "btver1",
    "btver2",
    "bdver1",
    "bdver2",
    "bdver3",
    "bdver4",
    "znver1",
    "znver2",
    "znver3",
    "znver4",
    "znver5",
    "znver6",
    "c86-4g-m4",
    "c86-4g-m6",
    "c86-4g-m7",
    "c86-4g-m8",
    "x86-64",
    "x86-64-v2",
    "x86-64-v3",
    "x86-64-v4",
];

/// The CPU name and feature string of a native TargetMachine: the host's CPU and features for
/// `None` (`-march=native` or no flag), else the named LLVM CPU with its own default features
/// (an empty feature string), as clang's `-march=<cpu>`. `x86-64` is the x86_64 baseline
/// (SSE2, no FMA), the CPU a gcc build with no `-march` targets.
pub fn native_cpu_features(cpu: Option<&str>) -> (String, String) {
    match cpu {
        None => (
            TargetMachine::get_host_cpu_name().to_string(),
            TargetMachine::get_host_cpu_features().to_string(),
        ),
        Some(c) => (c.to_string(), String::new()),
    }
}

/// [`emit_native_object`] at mid-end level `opt` (0..3 or [`midend::OS_LEVEL`], see [`midend::run`]).
pub fn emit_native_object_opt(module: &Module, out: &Path, opt: u8) -> Result<String, String> {
    emit_native_object_cpu(module, out, opt, None)
}

/// [`emit_native_object_opt`] for the CPU `cpu` ([`native_cpu_features`]; `None` = the host's).
pub(crate) fn emit_native_object_cpu(
    module: &Module,
    out: &Path,
    opt: u8,
    cpu: Option<&str>,
) -> Result<String, String> {
    emit_native_object_mode(module, out, opt, cpu, compile::ExtrtMode::Auto)
}

/// [`emit_native_object_cpu`] with the C externals runtime carried as `extrt` says
/// ([`compile::write_object_with`]).
pub(crate) fn emit_native_object_mode(
    module: &Module,
    out: &Path,
    opt: u8,
    cpu: Option<&str>,
    extrt: compile::ExtrtMode,
) -> Result<String, String> {
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let (cpu_name, features) = native_cpu_features(cpu);
    let tm = target
        .create_target_machine(
            &triple,
            &cpu_name,
            &features,
            // Backend OptimizationLevel::Aggressive governs
            // SelectionDAG / instruction selection only. The IR mid-end is
            // `midend::run` below. Native emit path only; the
            // wasm/ARM path (emit_object_for_triple) stays at Default.
            OptimizationLevel::Aggressive,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or_else(|| "could not create host TargetMachine".to_string())?;
    // The native path never stamped the module (its `.ll` has no triple / data
    // layout, the committed ref); stamp it only when a pipeline runs, so the
    // passes see the host's data layout and -O0 output is unchanged.
    if opt > 0 {
        module.set_triple(&triple);
        module.set_data_layout(&tm.get_target_data().get_data_layout());
    }
    compile::codegen_scope(false, || {
        midend::run(module, &tm, opt)?;
        compile::write_object_with(module, &tm, out, extrt)
    })?;
    Ok(triple.as_str().to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkwell::context::Context;
    use pdlang_front::pdparse;

    /// `test-osc.pd` (osc~ 440 / osc~ 880 -> dac~) lowered through the graph
    /// walk -- the module `render-emit-mul{,-wasm,-arm} test-osc.pd` emits (the
    /// committed `crates/pdlang-codegen/testdata/render-refs/pdlang_render*` refs, checked byte for byte by
    /// `render_refs_tests`).
    fn test_osc_module<'c>(ctx: &'c Context, name: &str) -> Module<'c> {
        let patch = pdparse::parse_patch_hvcc(lower::TEST_OSC_PD).expect("test-osc.pd parses");
        build_module_from_graph(ctx, name, &patch).expect("test-osc.pd lowers")
    }

    /// The test-osc module must be valid LLVM IR (verifier-clean).
    #[test]
    fn test_osc_module_verifies() {
        let ctx = Context::create();
        let module = test_osc_module(&ctx, "test_lower");
        assert!(
            module.verify().is_ok(),
            "test-osc.pd produced invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
    }

    /// The module must define the `pdlang_render` entry the shims call.
    #[test]
    fn test_osc_defines_pdlang_render() {
        let ctx = Context::create();
        let module = test_osc_module(&ctx, "test_lower_sym");
        let f = module
            .get_function("pdlang_render")
            .expect("pdlang_render must be defined");
        // void(float*, double, i32, i32)
        assert_eq!(f.count_params(), 4, "pdlang_render must take 4 params");
    }

    /// Fast-math is opt-in per kernel, NEVER global. The osc~
    /// kernel must carry ZERO fast-math flags in its emitted IR — the automated
    /// guard against a global `-ffast-math` creeping in (it would silently break
    /// hvcc parity).
    #[test]
    fn test_osc_has_no_fast_math() {
        let ctx = Context::create();
        let module = test_osc_module(&ctx, "test_lower_c2");
        let ir = module.print_to_string().to_string();
        for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
            assert!(
                !ir.contains(flag),
                "C2 violation: fast-math flag `{}` found in test-osc IR",
                flag
            );
        }
        // sanity: the kernel really does use true FMA (not fmul+fadd)
        assert!(
            ir.contains("llvm.fma.f32"),
            "osc~ must use true llvm.fma.f32"
        );
    }

    /// Parse the `.ARM.attributes` "aeabi" File subsection of
    /// an ELF32-LE object into (tag, value) pairs (integer-valued tags only;
    /// string tags are skipped). In-process, no disassembler.
    fn arm_attributes(obj: &[u8]) -> Vec<(u64, u64)> {
        let u16at = |o: usize| u16::from_le_bytes([obj[o], obj[o + 1]]) as usize;
        let u32at = |o: usize| u32::from_le_bytes(obj[o..o + 4].try_into().unwrap()) as usize;
        assert_eq!(&obj[0..4], b"\x7fELF", "not an ELF object");
        assert_eq!(obj[4], 1, "expected ELF32");
        let (shoff, shentsize, shnum, shstrndx) =
            (u32at(0x20), u16at(0x2e), u16at(0x30), u16at(0x32));
        let sh = |i: usize| shoff + i * shentsize;
        let strtab = u32at(sh(shstrndx) + 16);
        let mut attrs = None;
        for i in 0..shnum {
            let name_off = strtab + u32at(sh(i));
            let end = obj[name_off..].iter().position(|&b| b == 0).unwrap();
            if &obj[name_off..name_off + end] == b".ARM.attributes" {
                let (off, size) = (u32at(sh(i) + 16), u32at(sh(i) + 20));
                attrs = Some(&obj[off..off + size]);
            }
        }
        let a = attrs.expect("no .ARM.attributes section");
        assert_eq!(a[0], b'A', "attributes format version");
        let uleb = |p: &mut usize| {
            let (mut v, mut shift) = (0u64, 0);
            loop {
                let b = a[*p];
                *p += 1;
                v |= ((b & 0x7f) as u64) << shift;
                shift += 7;
                if b & 0x80 == 0 {
                    return v;
                }
            }
        };
        // 'A' | u32 len | "aeabi\0" | 0x01 (File) | u32 size | attributes...
        let mut p = 1 + 4;
        assert_eq!(&a[p..p + 6], b"aeabi\0", "vendor must be aeabi");
        p += 6;
        assert_eq!(a[p], 1, "expected a Tag_File subsection");
        let sub_end = p + u32::from_le_bytes(a[p + 1..p + 5].try_into().unwrap()) as usize;
        p += 5;
        let mut out = Vec::new();
        while p < sub_end {
            let tag = uleb(&mut p);
            // NTBS-valued tags: 4, 5, 67, and (by the >32 rule) odd tags.
            if tag == 4 || tag == 5 || tag == 67 || (tag > 32 && tag % 2 == 1) {
                p += a[p..].iter().position(|&b| b == 0).unwrap() + 1;
            } else {
                out.push((tag, uleb(&mut p)));
            }
        }
        out
    }

    /// The ARM object must be executable on a Cortex-M4F.
    /// Asserts the AAPCS build attributes LLVM records for the TargetMachine it
    /// actually used: Tag_ABI_VFP_args (28) = 1 "VFP registers" (hard-float CC),
    /// Tag_FP_arch (10) = 6 "VFPv4-D16", Tag_ABI_HardFP_use (27) = 1 "SP only".
    /// An emission with an un-normalized triple and `+vfp4` has NO tag 28 and
    /// Tag_FP_arch = 5 (VFPv4, D32 + double precision) — this test fails on it.
    #[test]
    fn arm_object_is_hard_float_fpv4_sp_d16() {
        init_all_targets();
        let ctx = Context::create();
        let module = test_osc_module(&ctx, "test_arm_abi");
        let out = std::env::temp_dir().join(format!("pdlang_arm_abi_{}.o", std::process::id()));
        let triple = emit_arm_object(&module, &out).expect("ARM emit");
        let obj = std::fs::read(&out).unwrap();
        let _ = std::fs::remove_file(&out);
        let attrs = arm_attributes(&obj);
        let get = |t: u64| attrs.iter().find(|(k, _)| *k == t).map(|(_, v)| *v);
        assert_eq!(
            get(28),
            Some(1),
            "Tag_ABI_VFP_args must be VFP registers (hard-float CC); attrs {:?}",
            attrs
        );
        assert_eq!(
            get(10),
            Some(6),
            "Tag_FP_arch must be VFPv4-D16; attrs {:?}",
            attrs
        );
        assert_eq!(
            get(27),
            Some(1),
            "Tag_ABI_HardFP_use must be SP only; attrs {:?}",
            attrs
        );
        assert_eq!(
            triple, "thumbv7em-unknown-none-eabihf",
            "triple must be normalized (LLVM >= 21 order: arch-vendor-os-env)"
        );
    }

    /// The Cortex-M7 object (`-mcpu=cortex-m7`): the same hard-float calling convention and
    /// triple, Tag_FP_arch (10) = 8 "ARMv8-A FP-D16" (FPv5-D16) and no Tag_ABI_HardFP_use (27),
    /// i.e. "as Tag_FP_arch" (double precision too). `cortex-m4` is the default's object, byte for
    /// byte; an unknown CPU is an error.
    #[test]
    fn arm_object_for_the_cortex_m7_is_fpv5_d16() {
        init_all_targets();
        let ctx = Context::create();
        let pid = std::process::id();
        let emit = |name: &str, cpu: Option<&str>| {
            let module = test_osc_module(&ctx, "test_arm_cpu");
            let out = std::env::temp_dir().join(format!("pdlang_arm_cpu_{}_{}.o", name, pid));
            let r = emit_arm_object_cpu(&module, &out, 2, cpu);
            let obj = std::fs::read(&out).unwrap_or_default();
            let _ = std::fs::remove_file(&out);
            r.map(|t| (t, obj))
        };
        let (triple, m7) = emit("m7", Some("cortex-m7")).expect("M7 emit");
        assert_eq!(triple, "thumbv7em-unknown-none-eabihf");
        let attrs = arm_attributes(&m7);
        let get = |t: u64| attrs.iter().find(|(k, _)| *k == t).map(|(_, v)| *v);
        assert_eq!(get(28), Some(1), "hard-float CC; attrs {:?}", attrs);
        assert_eq!(get(10), Some(8), "FPv5-D16; attrs {:?}", attrs);
        assert_eq!(get(27), None, "double precision; attrs {:?}", attrs);
        let (_, default) = emit("none", None).unwrap();
        let (_, m4) = emit("m4", Some("cortex-m4")).unwrap();
        assert_eq!(default, m4);
        assert_ne!(default, m7);
        assert_eq!(
            emit("bad", Some("cortex-m33")).unwrap_err(),
            "unknown target CPU 'cortex-m33'"
        );
    }

    /// wasm32 and ARM keep `llvm.fma.f32` unchanged (no private helper);
    /// the wasm32 object imports libc `fmaf`, and no fast-math flag appears.
    #[test]
    fn wasm32_and_arm_keep_llvm_fma() {
        init_all_targets();
        let ctx = Context::create();
        let pid = std::process::id();
        let w = test_osc_module(&ctx, "w");
        let n_before = w
            .print_to_string()
            .to_string()
            .matches("call float @llvm.fma.f32(")
            .count();
        assert!(n_before > 0);
        let out = std::env::temp_dir().join(format!("pdlang_wfma_{}.o", pid));
        emit_object_for_triple(&w, &out, "wasm32-unknown-unknown", "generic", "").unwrap();
        let obj = std::fs::read(&out).unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(w.verify().is_ok());
        let ir = w.print_to_string().to_string();
        assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), n_before);
        assert!(
            !ir.contains("pdlang.fmaf.cr"),
            "no wasm fma helper any more"
        );
        for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
            assert!(!ir.contains(flag), "C2: `{}` in wasm32 IR", flag);
        }
        assert!(
            obj.windows(4).any(|x| x == b"fmaf"),
            "wasm32 object must import libc fmaf"
        );

        let a = test_osc_module(&ctx, "a");
        let out = std::env::temp_dir().join(format!("pdlang_afma_{}.o", pid));
        emit_arm_object(&a, &out).unwrap();
        let _ = std::fs::remove_file(&out);
        let ir = a.print_to_string().to_string();
        assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), n_before);
    }

    /// Normalization must not touch the already-normalized wasm triple (the
    /// wasm bytes stay identical).
    #[test]
    fn wasm_triple_normalization_is_identity() {
        let t = TargetMachine::normalize_triple(&TargetTriple::create("wasm32-unknown-unknown"));
        assert_eq!(t.as_str().to_string_lossy(), "wasm32-unknown-unknown");
    }

    /// The parse is LIVE: swapping the two `osc~` frequencies in the patch text
    /// MUST change the emitted IR (ported from the deleted `build_module_from_patch`
    /// test to the graph walk the CLI uses).
    #[test]
    fn swapped_frequencies_change_ir() {
        let ctx = Context::create();
        let normal = test_osc_module(&ctx, "m").print_to_string().to_string();
        let text = lower::TEST_OSC_PD
            .replace("osc~ 440", "osc~ @")
            .replace("osc~ 880", "osc~ 440")
            .replace("osc~ @", "osc~ 880");
        assert_ne!(text, lower::TEST_OSC_PD);
        let patch = pdparse::parse_patch_hvcc(&text).unwrap();
        let swapped = build_module_from_graph(&ctx, "m", &patch)
            .unwrap()
            .print_to_string()
            .to_string();
        assert_ne!(
            normal, swapped,
            "swapping freqs must change the IR (proves the freq is live in codegen)"
        );
    }

    /// The public default (no receive exposed): `[r pin] -> [* 2] -> [osc~ 220] -> [dac~]` builds in every mode, and its
    /// IR is the IR of the same patch with `r pin` and `* 2` written as comments: the chain only the unexposed receive
    /// feeds never fires and goes with it, and `osc~` keeps its creation argument.
    #[test]
    fn an_unexposed_receives_chain_compiles_as_comments() {
        const J3: &str = "#N canvas 0 0 600 400 10;\n#X obj 20 20 r pin;\n#X obj 20 60 * 2;\n#X obj 20 100 osc~ 220;\n\
                          #X obj 20 180 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        const COMMENTED: &str = "#N canvas 0 0 600 400 10;\n#X text 20 20 r pin;\n#X text 20 60 * 2;\n\
                                 #X obj 20 100 osc~ 220;\n#X obj 20 180 dac~;\n#X connect 2 0 3 0;\n";
        let ir = |text: &str, mode: pdparse::CompatMode| -> String {
            let ctx = Context::create();
            let req = compile::Request {
                path: "punexposed_chain_test.pd",
                text,
                compat: mode,
                random_seeds: None,
                noise_seeds: None,
                max_sr: 48000,
                abi: compile::Abi::Ctx,
                include: &[],
                finite_math_only: false,
                math_host: false,
                precision: compile::Precision::Double,
                sym_prefix: "",
                text_line_cap: 64,
                max_pending_messages: 256,
                host_atoms: pdlang_control::control::HostAtoms::All,
                host_receives: Some(&[]),
                host_block_multiple: 1,
            };
            let out = match compile::build(&ctx, &req, |_, _| -> Result<(), ()> { Ok(()) }) {
                Ok((m, _)) => m.print_to_string().to_string(),
                Err(compile::Failure::Lower(e, _)) => panic!("{:?}: refused: {}", mode, e),
                Err(_) => panic!("{:?}: refused outside the lowering", mode),
            };
            out
        };
        for mode in [
            pdparse::CompatMode::Hvcc,
            pdparse::CompatMode::Libpd,
            pdparse::CompatMode::Pdlang,
        ] {
            assert_eq!(ir(J3, mode), ir(COMMENTED, mode), "{:?}", mode);
        }
    }
}
