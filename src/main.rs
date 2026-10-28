//! pdlang CLI (Phase 0 stub): runs the inkwell plumbing proof end-to-end.
//!
//! Usage: pdlang [out.o]
//!   - builds the trivial `scale` module, verifies it, prints its .ll,
//!   - emits a native object file (default: ./pdlang_scale.o),
//!   - probes native / wasm32 / thumbv7em TargetMachines and reports each.

use inkwell::context::Context;
use pdlang::pdparse;
use pdlang::slice0::{
    build_ctx_module_from_graph_opts, build_module_from_graph_opts, routing_from_patch,
    DEFAULT_MAX_SR, DEFAULT_MAX_SR_ARM,
};
use pdlang::{
    build_module_from_patch, build_scale_module, build_slice0_module, emit_arm_object,
    emit_native_object, emit_object_for_triple, init_all_targets, probe_triple, ARM_CPU,
    ARM_FEATURES, ARM_TRIPLE,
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

    // Cycle-11 GRAPH WALK: `pdlang render-emit-mul <file.pd> <out.o> [out.ll]`
    // PARSE an in-scope patch (osc~/*~/dac~, scalar OR two-signal `*~`) and lower
    // it through the SINGLE graph-walking pass (`build_module_from_graph`), then
    // emit a NATIVE object. One lowering path for every object this slice proves.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-mul") {
        return render_emit_mul(&args, Target::Native, false);
    }

    // Cycle-11 GRAPH WALK (wasm): `pdlang render-emit-mul-wasm <file.pd> <out.o> [out.ll]`
    // The SAME graph-walk module emitted to a wasm32 object via pdlang's own
    // inkwell TargetMachine (G2/G3/D8) — only the triple/data-layout changes.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-mul-wasm") {
        return render_emit_mul(&args, Target::Wasm, false);
    }

    // Cycle 25 (R17): `pdlang render-emit-mul-arm <file.pd> <out.o> [out.ll]` —
    // the SAME graph-walk `pdlang_render` module emitted to the Cortex-M4F
    // (hard-float CC, FPv4-SP-D16) object, so the render path can be ABI-checked
    // and hard-float-linked on any patch, not only the patch-less test-osc.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-mul-arm") {
        return render_emit_mul(&args, Target::Arm, false);
    }

    // Cycle-24 PERSISTENT-STATE ABI (D48, R13): `pdlang render-emit-ctx[-wasm|-arm]
    // <file.pd> <out.o> [out.ll] [--noise-seed ..]` — the SAME graphs (and hard
    // errors) as render-emit-mul, emitted as `pdlang_ctx_size` / `pdlang_init` /
    // `pdlang_process` (host-owned state, one block per call; docs/STATE-ABI.md).
    match args.get(1).map(|s| s.as_str()) {
        Some("render-emit-ctx") => return render_emit_mul(&args, Target::Native, true),
        Some("render-emit-ctx-wasm") => return render_emit_mul(&args, Target::Wasm, true),
        Some("render-emit-ctx-arm") => return render_emit_mul(&args, Target::Arm, true),
        _ => {}
    }

    // Slice-0 wasm32 codegen: `pdlang render-emit-wasm <out.o> [out.ll]`
    // Emits the SAME build_slice0_module to a wasm32 object via pdlang's own
    // inkwell TargetMachine (G2/G3/D8) — not clang.
    if args.get(1).map(|s| s.as_str()) == Some("render-emit-wasm") {
        return render_emit_wasm(&args);
    }

    // Slice-0 thumbv7em (OWL/Cortex-M) codegen: `pdlang render-emit-arm <out.o> [out.ll]`
    // Emits the SAME build_slice0_module to a thumbv7em-none-eabihf object via
    // pdlang's own inkwell TargetMachine (cpu cortex-m4, AAPCS-VFP hard-float CC,
    // FPv4-SP-D16 — cycle 25, R17) — G2/G3/D8,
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
            ARM_TRIPLE,
            ARM_CPU,
            ARM_FEATURES,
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

    // Cortex-M4 with the single-precision hard-float FPU (fpv4-sp-d16) and the
    // AAPCS-VFP calling convention (sr arrives in d0). The llvm.fma.f32 in the
    // osc~ kernel lowers to the VFP vfma on this CPU; the f64 init math lowers to
    // libgcc __aeabi_d* calls (no .f64 instructions, R17).
    match emit_arm_object(&module, &obj) {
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
    /// thumbv7em-none-eabihf (cortex-m4, +vfp4d16sp, hard-float CC) — the render-emit-arm plumbing;
    /// reachable from render-emit-ctx-arm (cycle 24) and render-emit-mul-arm (cycle 25).
    Arm,
}

/// `pdlang render-emit-mul[-wasm] <file.pd> <out.o> [out.ll]`
/// PARSE an in-scope patch (osc~/*~/dac~, scalar OR two-signal `*~`), dump the
/// parsed graph, lower it through the SINGLE graph-walking pass
/// (`build_module_from_graph`), verify it, and emit a native OR wasm32 object.
/// Cycle 11 drives both the scalar and two-signal `*~` forms from this one path
/// (the cycle-10 chain builders are gone). Both targets use the SAME module (one
/// IR, many targets, G2); only the triple/data-layout changes for wasm.
/// `ctx_abi` (cycle 24): emit the persistent-state ABI module
/// (`build_ctx_module_from_graph_seeded`) instead of `pdlang_render`.
fn render_emit_mul(raw_args: &[String], target: Target, ctx_abi: bool) -> ExitCode {
    // Optional `--noise-seed s1[,s2..]` (cycle 21, D45), anywhere after the
    // subcommand: the integer seed(s) hvcc baked into `cRandom_init` for this
    // build, one per noise~ in FILE order. Stripped before positional parsing.
    let (args, noise_seeds) = match split_noise_seed(raw_args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return ExitCode::from(2);
        }
    };
    // Internal `--max-sample-rate=<hz>` (cycle 32, Plan D62 Option A; not a
    // public CLI flag, D57): the compile-time capacity of every delwrite~ table.
    // Default 96000 (native, wasm32) / 48000 (thumbv7em, OWL).
    let default_sr = match target {
        Target::Arm => DEFAULT_MAX_SR_ARM,
        _ => DEFAULT_MAX_SR,
    };
    let (args, max_sr) = match split_max_sample_rate(&args, default_sr) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            return ExitCode::from(2);
        }
    };
    let args = &args[..];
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

    init_all_targets();
    let ctx = Context::create();
    let build = if ctx_abi {
        build_ctx_module_from_graph_opts
    } else {
        build_module_from_graph_opts
    };
    let module = match build(&ctx, "pdlang_graph", &patch, noise_seeds.as_deref(), max_sr) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("GRAPH LOWERING FAILED: {}", e);
            return ExitCode::from(15);
        }
    };

    if let Err(e) = module.verify() {
        eprintln!("MODULE VERIFY FAILED:\n{}", e.to_string());
        return ExitCode::from(10);
    }
    println!("== graph-walk module verified OK ==");

    let emit = match target {
        Target::Native => emit_native_object(&module, &obj),
        Target::Wasm => {
            emit_object_for_triple(&module, &obj, "wasm32-unknown-unknown", "generic", "")
        }
        Target::Arm => emit_arm_object(&module, &obj),
    };
    match emit {
        Ok(triple) => println!(
            "== emitted {} object: {} (triple {}) ==",
            match target {
                Target::Native => "native",
                Target::Wasm => "wasm32",
                Target::Arm => "thumbv7em",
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
    if ctx_abi {
        println!("== pdlang ctx-ABI .ll (pdlang_ctx_size/init/process, FROM THE PARSE) ==");
    } else {
        println!("== pdlang_render .ll (graph-walk lowering, built FROM THE PARSE) ==");
    }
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

/// Strip `--max-sample-rate <hz>` / `--max-sample-rate=<hz>` (cycle 32) from the
/// argv; `default` when absent. A positive integer number of Hz.
fn split_max_sample_rate(args: &[String], default: u32) -> Result<(Vec<String>, u32), String> {
    let mut out = Vec::new();
    let mut sr: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let val = if a == "--max-sample-rate" {
            i += 1;
            Some(
                args.get(i)
                    .ok_or_else(|| "--max-sample-rate needs a value (Hz)".to_string())?
                    .clone(),
            )
        } else {
            a.strip_prefix("--max-sample-rate=").map(|v| v.to_string())
        };
        match val {
            Some(v) => {
                if sr.is_some() {
                    return Err("--max-sample-rate given more than once".to_string());
                }
                let hz: u32 = v
                    .trim()
                    .parse()
                    .map_err(|e| format!("bad --max-sample-rate '{}': {}", v, e))?;
                if hz == 0 || hz > i32::MAX as u32 {
                    return Err(format!("bad --max-sample-rate '{}': must be 1..2^31-1", v));
                }
                sr = Some(hz);
            }
            None => out.push(a.clone()),
        }
        i += 1;
    }
    Ok((out, sr.unwrap_or(default)))
}

/// Strip `--noise-seed <s1[,s2..]>` (or `--noise-seed=<..>`) from the argv
/// (cycle 21, D45). Returns the remaining args and the parsed seeds. The seeds
/// are the integers hvcc wrote into its generated C (`cRandom_init(.., seed)`,
/// printed by `harness.py --hvcc-seed S --print-hvcc-seeds`), one per `noise~`
/// in file order. pdlang never re-derives them (no Python Mersenne Twister).
fn split_noise_seed(args: &[String]) -> Result<(Vec<String>, Option<Vec<i64>>), String> {
    let mut out = Vec::new();
    let mut seeds: Option<Vec<i64>> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let val = if a == "--noise-seed" {
            i += 1;
            Some(
                args.get(i)
                    .ok_or_else(|| "--noise-seed needs a value (s1[,s2..])".to_string())?
                    .clone(),
            )
        } else {
            a.strip_prefix("--noise-seed=").map(|v| v.to_string())
        };
        match val {
            Some(v) => {
                if seeds.is_some() {
                    return Err("--noise-seed given more than once".to_string());
                }
                let parsed: Result<Vec<i64>, _> =
                    v.split(',').map(|t| t.trim().parse::<i64>()).collect();
                seeds = Some(parsed.map_err(|e| format!("bad --noise-seed '{}': {}", v, e))?);
            }
            None => out.push(a.clone()),
        }
        i += 1;
    }
    Ok((out, seeds))
}
