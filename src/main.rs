//! pdlang CLI (Phase 0 stub): runs the inkwell plumbing proof end-to-end.
//!
//! Usage: pdlang [out.o]
//!   - builds the trivial `scale` module, verifies it, prints its .ll,
//!   - emits a native object file (default: ./pdlang_scale.o),
//!   - probes native / wasm32 / thumbv7em TargetMachines and reports each.

use inkwell::context::Context;
use pdlang::pdparse;
use pdlang::slice0::{mul_chain_from_patch, routing_from_patch};
use pdlang::{
    build_module_from_patch, build_mul_module_from_text, build_scale_module, build_slice0_module,
    emit_native_object, emit_object_for_triple, init_all_targets, probe_triple,
};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();

    // Slice-0 render codegen: `pdlang render-emit <out.o> [out.ll]`
    // Emits the osc~->dac~ `pdlang_render` object + (optionally) its .ll.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit") {
        return render_emit(&args);
    }

    // Parser-driven codegen: `pdlang render-emit-patch <file.pd> <out.o> [out.ll]`
    // PARSE a .pd file with pdlang's own native parser, derive the osc~
    // frequencies + L/R routing from the parse, and emit the native
    // `pdlang_render` object. Proves the parser drives codegen on an arbitrary
    // file (cycle 8). Optional path; the gate drives build_slice0_module.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-patch") {
        return render_emit_patch(&args);
    }

    // Cycle-10 BREADTH: `pdlang render-emit-mul <file.pd> <out.o> [out.ll]`
    // PARSE an `osc~ → *~ <scalar> → dac~` patch, derive the osc~ freq + `*~`
    // scalar from the parse, build `pdlang_render` from the parse
    // (`build_mul_module_from_text`), and emit a NATIVE object. The `*~` is the
    // first signal object added beyond the osc~/dac~ slice.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-mul") {
        return render_emit_mul(&args, Target::Native);
    }

    // Cycle-10 BREADTH (wasm): `pdlang render-emit-mul-wasm <file.pd> <out.o> [out.ll]`
    // The SAME `*~` module emitted to a wasm32 object via pdlang's own inkwell
    // TargetMachine (G2/G3/D8) — only the triple/data-layout changes.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-mul-wasm") {
        return render_emit_mul(&args, Target::Wasm);
    }

    // Slice-0 wasm32 codegen: `pdlang render-emit-wasm <out.o> [out.ll]`
    // Emits the SAME build_slice0_module to a wasm32 object via pdlang's own
    // inkwell TargetMachine (G2/G3/D8) — not clang.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-wasm") {
        return render_emit_wasm(&args);
    }

    // Slice-0 thumbv7em (OWL/Cortex-M) codegen: `pdlang render-emit-arm <out.o> [out.ll]`
    // Emits the SAME build_slice0_module to a thumbv7em-none-eabihf object via
    // pdlang's own inkwell TargetMachine (cpu cortex-m4, hard-float) — G2/G3/D8,
    // NOT clang/gcc. Only the triple/cpu/features change vs native + wasm.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-arm") {
        return render_emit_arm(&args);
    }

    let out = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("pdlang_scale.o"));

    init_all_targets();

    let ctx = Context::create();
    let module = build_scale_module(&ctx, "pdlang_smoke");

    // Verify the module -- a real compiler must never emit invalid IR.
    if let Err(e) = module.verify() {
        eprintln!("MODULE VERIFY FAILED:\n{}", e.to_string());
        return ExitCode::from(10);
    }
    println!("== module verified OK ==");

    println!("== pdlang .ll ==");
    print!("{}", module.print_to_string().to_string());

    match emit_native_object(&module, &out) {
        Ok(triple) => println!(
            "== emitted native object: {} (triple {}) ==",
            out.display(),
            triple
        ),
        Err(e) => {
            eprintln!("NATIVE EMIT FAILED: {}", e);
            return ExitCode::from(11);
        }
    }

    // Multi-target mechanism: one IR, many triples (G2).
    println!("== target triple probes ==");
    let probes = [
        probe_triple(
            "native",
            &inkwell::targets::TargetMachine::get_default_triple()
                .as_str()
                .to_string_lossy(),
            "generic",
            "",
        ),
        probe_triple("wasm32", "wasm32-unknown-unknown", "generic", ""),
        probe_triple(
            "thumbv7em (OWL/Cortex-M)",
            "thumbv7em-none-eabihf",
            "cortex-m4",
            "+fp-armv8",
        ),
    ];
    let mut any_fail = false;
    for p in &probes {
        println!(
            "  [{}] {} -> {} ({})",
            if p.ok { "OK " } else { "MISS" },
            p.label,
            p.triple,
            p.detail
        );
        if !p.ok {
            any_fail = true;
        }
    }
    if any_fail {
        println!(
            "NOTE: one or more triples are unavailable in this LLVM build; recorded for the plan."
        );
    }

    ExitCode::SUCCESS
}

/// `pdlang render-emit <out.o> [out.ll]`
/// Build the Slice-0 osc~->dac~ module, verify it, optionally write its .ll,
/// and emit a native object exposing `pdlang_render`. Prints the DSP .ll to
/// stdout so the evidence (real IR, not C) is visible.
fn render_emit(args: &[String]) -> ExitCode {
    let obj = match args.get(2) {
        Some(p) => PathBuf::from(p),
        None => {
            eprintln!("usage: pdlang render-emit <out.o> [out.ll]");
            return ExitCode::from(2);
        }
    };
    init_all_targets();
    let ctx = Context::create();
    let module = build_slice0_module(&ctx, "pdlang_slice0");

    if let Err(e) = module.verify() {
        eprintln!("SLICE0 MODULE VERIFY FAILED:\n{}", e.to_string());
        return ExitCode::from(10);
    }
    println!("== slice0 module verified OK ==");

    let ll = module.print_to_string().to_string();
    println!("== pdlang_render .ll (real IR DSP loop) ==");
    print!("{}", ll);
    if let Some(llpath) = args.get(3) {
        if let Err(e) = std::fs::write(llpath, &ll) {
            eprintln!("could not write .ll to {}: {}", llpath, e);
            return ExitCode::from(12);
        }
        println!("== wrote .ll to {} ==", llpath);
    }

    match emit_native_object(&module, &obj) {
        Ok(triple) => println!(
            "== emitted native object: {} (triple {}) ==",
            obj.display(),
            triple
        ),
        Err(e) => {
            eprintln!("NATIVE EMIT FAILED: {}", e);
            return ExitCode::from(11);
        }
    }
    ExitCode::SUCCESS
}

/// `pdlang render-emit-wasm <out.o> [out.ll]`
/// Build the SAME Slice-0 osc~->dac~ module as `render-emit`, verify it, and
/// emit it to a **wasm32** object via pdlang's OWN inkwell `TargetMachine`
/// (triple `wasm32-unknown-unknown`) — NOT clang (charter G3/D8). Proves
/// one-IR-many-targets (G2): only the triple/data-layout changes.
fn render_emit_wasm(args: &[String]) -> ExitCode {
    let obj = match args.get(2) {
        Some(p) => PathBuf::from(p),
        None => {
            eprintln!("usage: pdlang render-emit-wasm <out.o> [out.ll]");
            return ExitCode::from(2);
        }
    };
    init_all_targets();
    let ctx = Context::create();
    let module = build_slice0_module(&ctx, "pdlang_slice0_wasm");

    if let Err(e) = module.verify() {
        eprintln!("SLICE0 WASM MODULE VERIFY FAILED:\n{}", e.to_string());
        return ExitCode::from(10);
    }
    println!("== slice0 wasm module verified OK ==");

    // Emit the object FIRST (stamps triple + data layout), then print the .ll
    // so the printed IR reflects the wasm32 data layout actually used.
    match emit_object_for_triple(&module, &obj, "wasm32-unknown-unknown", "generic", "") {
        Ok(triple) => println!(
            "== emitted wasm32 object: {} (triple {}) ==",
            obj.display(),
            triple
        ),
        Err(e) => {
            eprintln!("WASM EMIT FAILED: {}", e);
            return ExitCode::from(11);
        }
    }

    let ll = module.print_to_string().to_string();
    println!("== pdlang_render .ll (wasm32 target; real IR DSP loop) ==");
    print!("{}", ll);
    if let Some(llpath) = args.get(3) {
        if let Err(e) = std::fs::write(llpath, &ll) {
            eprintln!("could not write .ll to {}: {}", llpath, e);
            return ExitCode::from(12);
        }
        println!("== wrote .ll to {} ==", llpath);
    }

    ExitCode::SUCCESS
}

/// `pdlang render-emit-arm <out.o> [out.ll]`
/// Build the SAME Slice-0 osc~->dac~ module as `render-emit`, verify it, and
/// emit it to a **thumbv7em-none-eabihf** (OWL/Cortex-M4, hard-float) object via
/// pdlang's OWN inkwell `TargetMachine` — NOT clang/gcc (charter G3/D8). Proves
/// one-IR-many-targets (G2) for the THIRD target: only the triple / cpu /
/// features change from native + wasm; the DSP IR is identical.
fn render_emit_arm(args: &[String]) -> ExitCode {
    let obj = match args.get(2) {
        Some(p) => PathBuf::from(p),
        None => {
            eprintln!("usage: pdlang render-emit-arm <out.o> [out.ll]");
            return ExitCode::from(2);
        }
    };
    init_all_targets();
    let ctx = Context::create();
    let module = build_slice0_module(&ctx, "pdlang_slice0_arm");

    if let Err(e) = module.verify() {
        eprintln!("SLICE0 ARM MODULE VERIFY FAILED:\n{}", e.to_string());
        return ExitCode::from(10);
    }
    println!("== slice0 arm (thumbv7em) module verified OK ==");

    // Cortex-M4 with the single-precision hard-float FPU (fpv4-sp-d16). The
    // llvm.fma.f32 in the osc~ kernel lowers to the VFP vfma on this CPU.
    match emit_object_for_triple(&module, &obj, "thumbv7em-none-eabihf", "cortex-m4", "+vfp4") {
        Ok(triple) => println!(
            "== emitted thumbv7em object: {} (triple {}) ==",
            obj.display(),
            triple
        ),
        Err(e) => {
            eprintln!("ARM EMIT FAILED: {}", e);
            return ExitCode::from(11);
        }
    }

    let ll = module.print_to_string().to_string();
    println!("== pdlang_render .ll (thumbv7em target; real IR DSP loop) ==");
    print!("{}", ll);
    if let Some(llpath) = args.get(3) {
        if let Err(e) = std::fs::write(llpath, &ll) {
            eprintln!("could not write .ll to {}: {}", llpath, e);
            return ExitCode::from(12);
        }
        println!("== wrote .ll to {} ==", llpath);
    }

    ExitCode::SUCCESS
}

/// `pdlang render-emit-patch <file.pd> <out.o> [out.ll]`
/// PARSE a `.pd` file with pdlang's own native parser (`pdparse`), dump the
/// parsed graph, derive the osc~ frequencies + L/R routing from the parse, build
/// the `pdlang_render` module FROM THE PARSE (`build_module_from_patch`), verify
/// it, and emit a native object. This is the cycle-8 proof that the parser drives
/// codegen on an arbitrary file; the parity gate itself drives
/// `build_slice0_module` (which parses the embedded `test-osc.pd`).
fn render_emit_patch(args: &[String]) -> ExitCode {
    let pd = match args.get(2) {
        Some(p) => p.clone(),
        None => {
            eprintln!("usage: pdlang render-emit-patch <file.pd> <out.o> [out.ll]");
            return ExitCode::from(2);
        }
    };
    let obj = match args.get(3) {
        Some(p) => PathBuf::from(p),
        None => {
            eprintln!("usage: pdlang render-emit-patch <file.pd> <out.o> [out.ll]");
            return ExitCode::from(2);
        }
    };

    let text = match std::fs::read_to_string(&pd) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("could not read patch {}: {}", pd, e);
            return ExitCode::from(13);
        }
    };
    let patch = match pdparse::parse_patch(&text) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("PARSE FAILED: {}", e);
            return ExitCode::from(14);
        }
    };
    println!("== parsed {} ==", pd);
    print!("{}", pdparse::dump(&patch));

    let (freq_l, freq_r) = match routing_from_patch(&patch) {
        Ok(fr) => fr,
        Err(e) => {
            eprintln!("ROUTING FAILED: {}", e);
            return ExitCode::from(15);
        }
    };
    println!(
        "== derived from parse: L (dac~ inlet 0) = {} Hz, R (dac~ inlet 1) = {} Hz ==",
        freq_l, freq_r
    );

    init_all_targets();
    let ctx = Context::create();
    let module = build_module_from_patch(&ctx, "pdlang_slice0_patch", freq_l, freq_r);

    if let Err(e) = module.verify() {
        eprintln!("MODULE VERIFY FAILED:\n{}", e.to_string());
        return ExitCode::from(10);
    }
    println!("== module (parsed path) verified OK ==");

    let ll = module.print_to_string().to_string();
    println!("== pdlang_render .ll (built FROM THE PARSE) ==");
    print!("{}", ll);
    if let Some(llpath) = args.get(4) {
        if let Err(e) = std::fs::write(llpath, &ll) {
            eprintln!("could not write .ll to {}: {}", llpath, e);
            return ExitCode::from(12);
        }
        println!("== wrote .ll to {} ==", llpath);
    }

    match emit_native_object(&module, &obj) {
        Ok(triple) => println!(
            "== emitted native object: {} (triple {}) ==",
            obj.display(),
            triple
        ),
        Err(e) => {
            eprintln!("NATIVE EMIT FAILED: {}", e);
            return ExitCode::from(11);
        }
    }
    ExitCode::SUCCESS
}

/// Which target `render_emit_mul` emits for.
enum Target {
    Native,
    Wasm,
}

/// `pdlang render-emit-mul[-wasm] <file.pd> <out.o> [out.ll]`
/// PARSE an `osc~ → *~ <scalar> → dac~` patch, dump the parsed graph + the
/// resolved chain (osc~ freq + `*~` scalar, derived FROM THE PARSE), build the
/// `pdlang_render` module from it (`build_mul_module_from_text`), verify it, and
/// emit a native OR wasm32 object. Cycle-10 breadth: the first signal object
/// beyond the osc~/dac~ slice. Both targets use the SAME module (one IR, many
/// targets, G2); only the triple/data-layout changes for wasm.
fn render_emit_mul(args: &[String], target: Target) -> ExitCode {
    let pd = match args.get(2) {
        Some(p) => p.clone(),
        None => {
            eprintln!("usage: pdlang render-emit-mul[-wasm] <file.pd> <out.o> [out.ll]");
            return ExitCode::from(2);
        }
    };
    let obj = match args.get(3) {
        Some(p) => PathBuf::from(p),
        None => {
            eprintln!("usage: pdlang render-emit-mul[-wasm] <file.pd> <out.o> [out.ll]");
            return ExitCode::from(2);
        }
    };

    let text = match std::fs::read_to_string(&pd) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("could not read patch {}: {}", pd, e);
            return ExitCode::from(13);
        }
    };
    let patch = match pdparse::parse_patch(&text) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("PARSE FAILED: {}", e);
            return ExitCode::from(14);
        }
    };
    println!("== parsed {} ==", pd);
    print!("{}", pdparse::dump(&patch));

    match mul_chain_from_patch(&patch) {
        Ok(chain) => println!(
            "== derived from parse: osc~ = {} Hz, *~ scalar = {} ==",
            chain.osc_freq, chain.mul_scalar
        ),
        Err(e) => {
            eprintln!("MUL CHAIN RESOLVE FAILED: {}", e);
            return ExitCode::from(15);
        }
    }

    init_all_targets();
    let ctx = Context::create();
    let module = build_mul_module_from_text(&ctx, "pdlang_mul", &text);

    if let Err(e) = module.verify() {
        eprintln!("MUL MODULE VERIFY FAILED:\n{}", e.to_string());
        return ExitCode::from(10);
    }
    println!("== mul module verified OK ==");

    let emit = match target {
        Target::Native => emit_native_object(&module, &obj),
        Target::Wasm => {
            emit_object_for_triple(&module, &obj, "wasm32-unknown-unknown", "generic", "")
        }
    };
    match emit {
        Ok(triple) => println!(
            "== emitted {} object: {} (triple {}) ==",
            match target {
                Target::Native => "native",
                Target::Wasm => "wasm32",
            },
            obj.display(),
            triple
        ),
        Err(e) => {
            eprintln!("EMIT FAILED: {}", e);
            return ExitCode::from(11);
        }
    }

    let ll = module.print_to_string().to_string();
    println!("== pdlang_render .ll (osc~ → *~ → dac~, built FROM THE PARSE) ==");
    print!("{}", ll);
    if let Some(llpath) = args.get(4) {
        if let Err(e) = std::fs::write(llpath, &ll) {
            eprintln!("could not write .ll to {}: {}", llpath, e);
            return ExitCode::from(12);
        }
        println!("== wrote .ll to {} ==", llpath);
    }

    ExitCode::SUCCESS
}
