//! libpd / pdlang mode: a signal inlet with no connection reads zeros, as in Pd (a zero vector; a main signal
//! inlet's scalar, 0 while no float arrives): `fold_fanin`'s empty fan-in, `vcf~`'s inlet 1 (the centre) and an
//! unconnected `delwrite~`. hvcc mode keeps each refusal except an unconnected `hip~` / `lop~` inlet, which reads
//! hvcc's zero buffer there too. The gated rows against libpd are the compliance suite's
//! p351 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p351*`).

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const BS: usize = 64;
const BLOCKS: usize = 40;

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    p
}

/// `pdlang_render` of `BLOCKS` blocks of `BS` samples at 48 kHz, JIT-executed: the left channel.
fn render(p: &Patch) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * BS * BLOCKS];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, BS as i32, BLOCKS as i32) };
    (0..BLOCKS)
        .flat_map(|b| out[2 * b * BS..2 * b * BS + BS].to_vec())
        .collect()
}

fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", p).map(|_| ());
    r.expect_err("hvcc mode lowers").into_text()
}

/// `BOX -> dac~` (both channels), the box's signal inlets unconnected: Pd's output for a zero input on every sample
/// (`src/d_filter.c`, `src/d_math.c`: `mtof~` of 0 is 8.17579891564 Hz, `cos~` of 0 is 1); hvcc mode refuses the
/// empty fan-in, except into `hip~` / `lop~`.
#[test]
fn unconnected_inlet_reads_zero() {
    for (bx, want) in [
        ("lop~ 100", 0.0f32),
        ("hip~ 100", 0.0),
        ("abs~", 0.0),
        ("wrap~", 0.0),
        ("sqrt~", 0.0),
        ("clip~ 0 1", 0.0),
        ("biquad~ 0 0 1 0 0", 0.0),
        ("cos~", 1.0),
        ("mtof~", 8.175_799),
    ] {
        let text = format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 {};\n#X obj 20 80 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 0 0 1 1;\n",
            bx
        );
        for mode in MODES {
            let out = render(&patch(&text, mode));
            assert!(
                out.iter().all(|v| (v - want).abs() <= 1e-5 * want.abs()),
                "{} {:?}: {:?}",
                bx,
                mode,
                &out[..4]
            );
        }
        // hvcc mode reads hip~'s / lop~'s unconnected inlet as hvcc's zero buffer (`HV_ZERO_INLET_CLASSES`).
        if bx.starts_with("hip~") || bx.starts_with("lop~") {
            let ctx = Context::create();
            let r = build_module_from_graph(&ctx, "m", &patch(&text, CompatMode::Hvcc)).map(|_| ());
            assert!(r.is_ok(), "{}: {:?}", bx, r.err());
            continue;
        }
        let e = refusal(&patch(&text, CompatMode::Hvcc));
        assert!(e.contains("no connection into"), "{}: {}", bx, e);
    }
}

/// A main signal inlet fed only by a receive nothing sends (`r pin -> clip~ 0 1`, `pin` not exposed to the host):
/// the receive never fires, its edge goes, and the inlet keeps Pd's initial scalar, 0, as with no edge at all.
#[test]
fn never_fired_receive_leaves_zero() {
    let text = "#N canvas 0 0 900 700 10;\n#X obj 20 20 clip~ 0 1;\n#X obj 20 80 dac~;\n#X obj 20 0 r pin;\n\
                #X connect 0 0 1 0;\n#X connect 2 0 0 0;\n";
    for mode in MODES {
        let out = render(&patch(text, mode));
        assert!(out.iter().all(|v| *v == 0.0), "{:?}", mode);
    }
}

/// `osc~ 300 -> vcf~ Q -> dac~` with inlet 1 (the centre) unconnected: a 0 Hz centre. With q 1 Pd's r is 1 and
/// 1 - r is 0, so the input never enters and the zero state is held; with q 0 r is 0 and the input passes
/// (`src/d_osc.c` sigvcf_perform). hvcc mode refuses the shape.
#[test]
fn vcf_unconnected_centre_reads_zero() {
    let text = |q: &str| {
        format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 vcf~{};\n#X obj 150 20 osc~ 300;\n#X obj 20 80 dac~;\n\
             #X connect 1 0 0 0;\n#X connect 0 0 2 0;\n#X connect 0 0 2 1;\n",
            q
        )
    };
    for mode in MODES {
        let held = render(&patch(&text(" 1"), mode));
        assert!(held.iter().all(|v| *v == 0.0), "{:?}", mode);
        let passed = render(&patch(&text(""), mode));
        assert!(passed.iter().any(|v| *v != 0.0), "{:?}", mode);
    }
    let e = refusal(&patch(&text(" 1"), CompatMode::Hvcc));
    assert!(
        e.contains("vcf~ (node 0) signal inlet 1 is unconnected"),
        "{}",
        e
    );
}

/// An unconnected `delwrite~ d 100` writes Pd's zeros: `delread~ d 10` and `vd~ d` read 0, added to an `osc~` that
/// passes unchanged. hvcc mode refuses the unconnected writer.
#[test]
fn unconnected_delwrite_writes_zero() {
    let osc = "#N canvas 0 0 900 700 10;\n#X obj 150 20 osc~ 300;\n#X obj 20 80 dac~;\n#X connect 0 0 1 0;\n";
    let reference = render(&patch(osc, CompatMode::Libpd));
    assert!(reference.iter().any(|v| *v != 0.0));
    for reader in ["delread~ d 10", "vd~ d"] {
        let text = format!(
            "#N canvas 0 0 900 700 10;\n#X obj 150 20 osc~ 300;\n#X obj 20 80 dac~;\n#X obj 20 20 delwrite~ d 100;\n\
             #X obj 300 20 {};\n#X obj 150 50 +~;\n#X connect 0 0 4 0;\n#X connect 3 0 4 1;\n#X connect 4 0 1 0;\n",
            reader
        );
        for mode in MODES {
            let out = render(&patch(&text, mode));
            assert_eq!(
                out.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                reference.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "{} {:?}",
                reader,
                mode
            );
        }
        let e = refusal(&patch(&text, CompatMode::Hvcc));
        assert!(
            e.contains("0 connections into its inlet"),
            "{}: {}",
            reader,
            e
        );
    }
}
