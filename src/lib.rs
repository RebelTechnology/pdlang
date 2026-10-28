//! pdlang -- Phase 0 inkwell plumbing proof.
//!
//! This is NOT the compiler yet. It proves the LLVM plumbing that charter goals
//! G3 (real compiler, LLVM IR -- not generated C) and G2 (one IR, many targets)
//! rest on:
//!   * build an LLVM module in memory via inkwell,
//!   * define a trivial `scale(f32)->f32` as real IR,
//!   * run the LLVM verifier,
//!   * print the `.ll`,
//!   * emit a native object file through a `TargetMachine`,
//!   * construct `TargetMachine`s for native, wasm32, and thumbv7em triples
//!     (the one-IR-many-targets mechanism), reporting any triple the installed
//!     LLVM build cannot provide.
//!
//! No Pd parser is wired here on purpose (vertical-slice-first; that is cycle 2+).

use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};
use inkwell::OptimizationLevel;
use std::path::Path;

pub mod pdparse;
pub mod slice0;
pub mod wasmfma;
pub use slice0::{
    build_ctx_module_from_graph_seeded, build_module_from_graph, build_module_from_graph_seeded,
    build_module_from_patch, build_module_from_text, build_slice0_module, hv_noise_init_state,
};

/// Build a module defining `float scale(float x) { return x * 0.5; }` as IR.
/// Returns the module; caller owns the context lifetime.
pub fn build_scale_module<'ctx>(ctx: &'ctx Context, name: &str) -> Module<'ctx> {
    let module = ctx.create_module(name);
    let builder = ctx.create_builder();
    let f32t = ctx.f32_type();

    let fn_type = f32t.fn_type(&[f32t.into()], false);
    let function = module.add_function("scale", fn_type, None);
    let entry = ctx.append_basic_block(function, "entry");
    builder.position_at_end(entry);

    let x = function.get_nth_param(0).unwrap().into_float_value();
    let half = f32t.const_float(0.5);
    let scaled = builder.build_float_mul(x, half, "scaled").unwrap();
    builder.build_return(Some(&scaled)).unwrap();

    module
}

/// Result of attempting to make a TargetMachine for one triple.
pub struct TripleProbe {
    pub label: &'static str,
    pub triple: String,
    pub ok: bool,
    pub detail: String,
}

/// Initialize every target backend LLVM was built with.
pub fn init_all_targets() {
    Target::initialize_all(&InitializationConfig::default());
}

/// Try to construct a TargetMachine for the given triple string.
pub fn probe_triple(
    label: &'static str,
    triple_str: &str,
    cpu: &str,
    features: &str,
) -> TripleProbe {
    let triple = TargetTriple::create(triple_str);
    match Target::from_triple(&triple) {
        Ok(target) => {
            match target.create_target_machine(
                &triple,
                cpu,
                features,
                OptimizationLevel::Default,
                RelocMode::PIC,
                CodeModel::Default,
            ) {
                Some(_tm) => TripleProbe {
                    label,
                    triple: triple_str.to_string(),
                    ok: true,
                    detail: format!("target '{}' available", target.get_name().to_string_lossy()),
                },
                None => TripleProbe {
                    label,
                    triple: triple_str.to_string(),
                    ok: false,
                    detail: "target found but create_target_machine returned None".to_string(),
                },
            }
        }
        Err(e) => TripleProbe {
            label,
            triple: triple_str.to_string(),
            ok: false,
            detail: format!("from_triple failed: {}", e.to_string()),
        },
    }
}

/// OWL / Cortex-M4F target triple (cycle 25, R17). Written in the short form;
/// [`emit_object_for_triple`] normalizes it to `thumbv7em-none-unknown-eabihf`
/// before building the TargetMachine — WITHOUT that normalization LLVM's
/// `Triple` constructor parses the 3-component string positionally
/// (arch-vendor-OS), so `eabihf` lands in the OS slot, the environment is
/// Unknown, `ARMBaseTargetMachine::isTargetHardFloat()` is false and LLVM
/// silently picks the SOFT-float calling convention (the cycle-24 defect).
pub const ARM_TRIPLE: &str = "thumbv7em-none-eabihf";
/// Cortex-M4 (the OWL MCU).
pub const ARM_CPU: &str = "cortex-m4";
/// FPv4-SP-D16: single-precision VFPv4 with 16 D registers — the FPU a
/// Cortex-M4F actually has (`-mfpu=fpv4-sp-d16`). NOT `+vfp4`, which in LLVM
/// means VFPv4-D32 WITH double precision (`vdiv.f64`, d16–d31) and faults on
/// the M4F. f64 math (init only) lowers to libgcc `__aeabi_d*` calls instead.
pub const ARM_FEATURES: &str = "+vfp4d16sp";

/// Emit `module` to a Cortex-M4F (OWL) object: AAPCS-VFP hard-float calling
/// convention + FPv4-SP-D16 instructions only. Same plumbing as wasm.
pub fn emit_arm_object(module: &Module, out: &Path) -> Result<String, String> {
    emit_object_for_triple(module, out, ARM_TRIPLE, ARM_CPU, ARM_FEATURES)
}

/// Emit `module` to an object file at `out` for an ARBITRARY triple, via
/// pdlang's OWN inkwell `TargetMachine` (charter G3/D8 — NOT clang). The module
/// is stamped with the target's triple + data layout first, so pointer size and
/// alignment are correct for the target (e.g. 32-bit pointers on wasm32). The
/// SAME `module` (e.g. `build_slice0_module`) can thus be emitted for native and
/// wasm32 with only the triple/CPU/features changing — the one-IR-many-targets
/// mechanism (G2). The triple is NORMALIZED first (as `llc -mtriple` does):
/// the TargetMachine derives float ABI etc. from the parsed environment, which
/// a non-normalized `arch-vendor-env` string loses (R17). Already-normalized
/// triples (e.g. `wasm32-unknown-unknown`) are unchanged by this. Returns the
/// normalized triple string used.
pub fn emit_object_for_triple(
    module: &Module,
    out: &Path,
    triple_str: &str,
    cpu: &str,
    features: &str,
) -> Result<String, String> {
    let triple = TargetMachine::normalize_triple(&TargetTriple::create(triple_str));
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = target
        .create_target_machine(
            &triple,
            cpu,
            features,
            OptimizationLevel::Default,
            // wasm is not position-independent in the ELF sense; Static is the
            // correct reloc model for a freestanding wasm object.
            RelocMode::Static,
            CodeModel::Default,
        )
        .ok_or_else(|| format!("could not create TargetMachine for {}", triple_str))?;
    // Stamp the module with this target's triple + data layout so codegen uses
    // the target's pointer size / alignment (critical for wasm32).
    module.set_triple(&triple);
    module.set_data_layout(&tm.get_target_data().get_data_layout());
    // Cycle 27 (R20): wasm32 has no fused f32 op, so `llvm.fma.f32` would
    // lower to a call to wasi-libc's `fmaf`, which is NOT correctly rounded.
    // For wasm32 ONLY, replace it with pdlang's own private correctly-rounded
    // IR fmaf (see `wasmfma`). Native and ARM modules are never touched.
    let triple_s = triple.as_str().to_string_lossy().to_string();
    if wasmfma::applies_to_triple(&triple_s) {
        wasmfma::replace_fma_f32(module);
    }
    tm.write_to_file(module, FileType::Object, out)
        .map_err(|e| e.to_string())?;
    Ok(triple.as_str().to_string_lossy().to_string())
}

/// Emit `module` to a native object file at `out` via the host TargetMachine.
/// Returns the host triple used.
pub fn emit_native_object(module: &Module, out: &Path) -> Result<String, String> {
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = target
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            // cycle 6b (D24 option c): the ONE optimizer knob reachable in-process
            // on pinned LLVM 11. Backend OptimizationLevel::Aggressive governs
            // SelectionDAG / instruction selection only — it does NOT run the IR
            // mid-end (there is still no PassManager here; R12). Native emit path
            // only; the wasm/ARM path (emit_object_for_triple) stays at Default.
            OptimizationLevel::Aggressive,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or_else(|| "could not create host TargetMachine".to_string())?;
    tm.write_to_file(module, FileType::Object, out)
        .map_err(|e| e.to_string())?;
    Ok(triple.as_str().to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// G3/C4: the Slice-0 DSP module must be valid LLVM IR (verifier-clean).
    /// A real compiler never emits invalid IR.
    #[test]
    fn slice0_module_verifies() {
        let ctx = Context::create();
        let module = build_slice0_module(&ctx, "test_slice0");
        assert!(
            module.verify().is_ok(),
            "build_slice0_module produced invalid IR: {:?}",
            module.verify().err().map(|e| e.to_string())
        );
    }

    /// The Slice-0 module must define the `pdlang_render` entry the shims call.
    #[test]
    fn slice0_defines_pdlang_render() {
        let ctx = Context::create();
        let module = build_slice0_module(&ctx, "test_slice0_sym");
        let f = module
            .get_function("pdlang_render")
            .expect("pdlang_render must be defined");
        // void(float*, double, i32, i32)
        assert_eq!(f.count_params(), 4, "pdlang_render must take 4 params");
    }

    /// Charter C2: fast-math is opt-in per kernel, NEVER global. The Slice-0
    /// osc~ kernel must carry ZERO fast-math flags in its emitted IR — this is
    /// the automated guard against a global `-ffast-math` creeping in (it would
    /// silently break G1 parity). This asserts on the printed IR of the SAME
    /// module all three targets emit.
    #[test]
    fn slice0_has_no_fast_math() {
        let ctx = Context::create();
        let module = build_slice0_module(&ctx, "test_slice0_c2");
        let ir = module.print_to_string().to_string();
        for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
            assert!(
                !ir.contains(flag),
                "C2 violation: fast-math flag `{}` found in Slice-0 IR",
                flag
            );
        }
        // sanity: the kernel really does use true FMA (not fmul+fadd)
        assert!(
            ir.contains("llvm.fma.f32"),
            "osc~ must use true llvm.fma.f32"
        );
    }

    /// Cycle 25 (R17): parse the `.ARM.attributes` "aeabi" File subsection of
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

    /// Cycle 25 (R17): the ARM object must be executable on a Cortex-M4F.
    /// Asserts the AAPCS build attributes LLVM records for the TargetMachine it
    /// actually used: Tag_ABI_VFP_args (28) = 1 "VFP registers" (hard-float CC),
    /// Tag_FP_arch (10) = 6 "VFPv4-D16", Tag_ABI_HardFP_use (27) = 1 "SP only".
    /// The cycle-24 emission (un-normalized triple + `+vfp4`) has NO tag 28 and
    /// Tag_FP_arch = 5 (VFPv4, D32 + double precision) — this test fails on it.
    #[test]
    fn arm_object_is_hard_float_fpv4_sp_d16() {
        init_all_targets();
        let ctx = Context::create();
        let module = build_slice0_module(&ctx, "test_arm_abi");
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

    /// Cycle 27 (R20): emitting for wasm32 replaces every `llvm.fma.f32` with
    /// the private correctly-rounded helper (module still verifies, no
    /// fast-math); emitting for ARM leaves the intrinsic in place.
    #[test]
    fn wasm32_emit_replaces_fma_arm_does_not() {
        init_all_targets();
        let ctx = Context::create();
        let pid = std::process::id();
        let w = build_slice0_module(&ctx, "w");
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
        assert!(
            !ir.contains("llvm.fma.f32"),
            "wasm32 IR still has llvm.fma.f32"
        );
        assert_eq!(ir.matches("call float @pdlang.fmaf.cr(").count(), n_before);
        assert!(ir.contains("define private float @pdlang.fmaf.cr("));
        for flag in ["fast", "reassoc", "contract", "afn", "nnan", "ninf"] {
            assert!(!ir.contains(flag), "C2: `{}` in wasm32 IR", flag);
        }
        // the wasm object no longer imports libc `fmaf`: every "fmaf" byte
        // string in it is part of the local helper's name `pdlang.fmaf.cr`
        let count = |pat: &[u8]| obj.windows(pat.len()).filter(|x| *x == pat).count();
        assert_eq!(
            count(b"fmaf"),
            count(b"pdlang.fmaf.cr"),
            "wasm32 object still references libc fmaf"
        );

        let a = build_slice0_module(&ctx, "a");
        let out = std::env::temp_dir().join(format!("pdlang_afma_{}.o", pid));
        emit_arm_object(&a, &out).unwrap();
        let _ = std::fs::remove_file(&out);
        let ir = a.print_to_string().to_string();
        assert_eq!(ir.matches("call float @llvm.fma.f32(").count(), n_before);
        assert!(
            !ir.contains("pdlang.fmaf.cr"),
            "ARM must not get the wasm helper"
        );
    }

    /// Normalization must not touch the already-normalized wasm triple (the
    /// wasm bytes stay identical).
    #[test]
    fn wasm_triple_normalization_is_identity() {
        let t = TargetMachine::normalize_triple(&TargetTriple::create("wasm32-unknown-unknown"));
        assert_eq!(t.as_str().to_string_lossy(), "wasm32-unknown-unknown");
    }

    /// The trivial scale module (Phase-0 plumbing proof) still verifies.
    #[test]
    fn scale_module_verifies() {
        let ctx = Context::create();
        let module = build_scale_module(&ctx, "test_scale");
        assert!(module.verify().is_ok(), "scale module must be valid IR");
    }

    /// Cycle 8 (G3 parser half): the parser DRIVES codegen. The module built by
    /// `build_slice0_module` (which parses the embedded `test-osc.pd`) must emit
    /// IR byte-identical to a direct `build_module_from_patch` with the known
    /// 440/880 frequencies — i.e. the parser reproduces the known-good graph
    /// exactly, and the frequencies are DERIVED from the parse, not literals.
    #[test]
    fn parsed_path_matches_handbuilt_ir() {
        let ctx = Context::create();
        let parsed = build_slice0_module(&ctx, "m").print_to_string().to_string();
        let direct = build_module_from_patch(&ctx, "m", 440.0, 880.0)
            .print_to_string()
            .to_string();
        assert_eq!(
            parsed, direct,
            "parsed-path IR must equal the hand-built 440/880 IR (byte-identical)"
        );
    }

    /// Negative control: the parse is LIVE, not ignored. Swapping the two
    /// frequencies MUST change the emitted IR — if codegen ignored the parsed
    /// values this would wrongly stay identical.
    #[test]
    fn swapped_frequencies_change_ir() {
        let ctx = Context::create();
        let normal = build_module_from_patch(&ctx, "m", 440.0, 880.0)
            .print_to_string()
            .to_string();
        let swapped = build_module_from_patch(&ctx, "m", 880.0, 440.0)
            .print_to_string()
            .to_string();
        assert_ne!(
            normal, swapped,
            "swapping freqs must change the IR (proves the freq is live in codegen)"
        );
    }
}
