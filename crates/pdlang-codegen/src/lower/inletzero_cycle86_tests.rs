//! Cycle 86 (w1-delay, B78 BF-24 / BF-25 / BF-7): a message into a plain `[inlet~]` of `samphold~` `vd~`
//! `delread4~` `vcf~` is dropped in hvcc mode (a control-only inlet reads hvcc's ZERO buffer; libpd / pdlang mode
//! take a float there as the inlet's Pd scalar), an unconnected signal inlet of
//! `samphold~` / `vd~` / `delread4~` / `vcf~`'s inlet 0 reads ZERO, `samphold~`'s creation arguments are unused, and
//! `else/knob` is `knob` (quotes `35ea9b65:harness/evidence/delay-cycle86/hvcc_quotes86.txt` DL01-DL35; probes batch 13
//! `crates/pdlang-codegen/testdata/forms-probes/probes/f82_*`, batch 16 `f85_kn*` (the ones named below; the batches' others are at
//! `3539ec72:harness/forms/probes/`), own `crates/pdlang-codegen/testdata/delay-cycle86/probes/p86_*`).

use super::*;

/// A probe by its path relative to the repository root, or by an absolute path (the crate's own `testdata/`).
fn load(rel: &str) -> Patch {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let path = root.join(rel).to_string_lossy().into_owned();
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads")
}

fn parse(text: &str) -> Patch {
    pdparse::parse_patch(text).expect("parses")
}

/// `pdlang_render` of `blocks` blocks of `bs` samples (block-major `[bs L][bs R]`), JIT-executed, split to (L, R).
fn render(p: &Patch, bs: usize, blocks: usize) -> (Vec<f32>, Vec<f32>) {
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
    let mut out = vec![f32::NAN; 2 * bs * blocks];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, blocks as i32) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in 0..blocks {
        l.extend_from_slice(&out[2 * b * bs..2 * b * bs + bs]);
        r.extend_from_slice(&out[2 * b * bs + bs..2 * b * bs + 2 * bs]);
    }
    (l, r)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

const BS: usize = 480;
const BLOCKS: usize = 12;

/// BF-25 / BF-24 for samphold~ (DL09-DL11 DL14-DL17): an unconnected inlet and a control-only inlet both read
/// ZERO: a zero control never falls, a zero input is held: y = 0 (batch-13 sh04 sh05 sh07 sh08, own sh03 sh04).
#[test]
fn samphold_zero_inlets_render_silence() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_sh04.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_sh05.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_sh07.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_sh08.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/delay-cycle86/probes/p86_sh03.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/delay-cycle86/probes/p86_sh04.pd"
        ),
    ] {
        // hvcc's rule: libpd / pdlang mode take a float into a signal inlet as its Pd scalar (below).
        let mut p = load(rel);
        p.compat = pdlang_front::pdparse::CompatMode::Hvcc;
        let (l, _) = render(&p, BS, BLOCKS);
        assert!(l.iter().all(|v| v.to_bits() == 0), "{}", rel);
    }
    // libpd / pdlang mode: sh07's `0.5` at 50 ms is inlet 0's scalar, held at the phasor's next wrap.
    for mode in [
        pdlang_front::pdparse::CompatMode::Libpd,
        pdlang_front::pdparse::CompatMode::Pdlang,
    ] {
        let mut p = load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_sh07.pd"
        ));
        p.compat = mode;
        let (l, _) = render(&p, BS, BLOCKS);
        assert_eq!(l[2400], 0.0, "{:?}: 0 before the float", mode);
        assert_eq!(l.last().copied(), Some(0.5), "{:?}", mode);
    }
}

/// BF-7 (DL14): samphold~.pd has no `$n`: `samphold~ 5` renders bit for bit as `samphold~` (batch-13 sh06).
#[test]
fn samphold_creation_args_are_unused() {
    let with = load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/forms-probes/probes/f82_sh06.pd"
    ));
    let mut without = with.clone();
    for n in without.nodes.iter_mut() {
        if n.name == "samphold~" {
            n.args.clear();
        }
    }
    let (a, _) = render(&with, BS, BLOCKS);
    let (b, _) = render(&without, BS, BLOCKS);
    assert_eq!(bits(&a), bits(&b));
    assert!(
        a.iter().any(|v| *v != 0.0),
        "the probe holds 3 after the first wrap"
    );
}

/// BF-24 (DL07): a message beside a signal into samphold~ changes nothing in hvcc mode: sh09 / sh10 render as the same
/// patch without the message box. (Their messages are `set` / `reset`, which libpd / pdlang mode lower as Pd's methods:
/// `desugar/sigscalar_tests.rs`, the suite's `pcmsg_v_samphold`.)
#[test]
fn samphold_message_beside_a_signal_is_ignored() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_sh09.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_sh10.pd"
        ),
    ] {
        let p = pdparse::hvcc_mode(load(rel));
        let (with, _) = render(&p, BS, BLOCKS);
        let (q, w) = pdlang_control::control::drop_plain_inlet_messages(&p);
        assert_eq!(w.len(), 1, "{}: one warning", rel);
        assert!(
            w[0].contains("of `samphold~` is ignored"),
            "{}: {}",
            rel,
            w[0]
        );
        // the dropped edge leaves the inlet's signal in place: no `sig~ 0` is inserted
        assert_eq!(
            q.nodes.len() + 1,
            p.nodes.len(),
            "{}: only the msg box goes",
            rel
        );
        let (again, _) = render(&q, BS, BLOCKS);
        assert_eq!(bits(&with), bits(&again), "{}", rel);
    }
}

/// BF-25 / BF-24 for vd~ and delread4~ (DL20 DL23): an unconnected or control-only delay-time inlet is d = 0:
/// y[n] = x[n] (the right channel taps x), bit for bit (batch-13 vd08 vd09 d408 d409).
#[test]
fn vd_zero_delay_inlet_passes_the_input() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_vd08.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_vd09.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_d408.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_d409.pd"
        ),
    ] {
        // hvcc's rule (D112: pinned to -fcompat=hvcc; Pd's vd~ clamps the delay, pdvd_cycle117_tests)
        let mut p = load(rel);
        p.compat = pdlang_front::pdparse::CompatMode::Hvcc;
        let (l, r) = render(&p, BS, BLOCKS);
        assert_eq!(bits(&l), bits(&r), "{}", rel);
        assert!(l.iter().any(|v| *v != 0.0), "{}", rel);
    }
}

/// vcf~ (DL24-DL28): a control-only input inlet (vc20) and an unconnected one (own vc03 vc04) render silence on
/// both outlets.
#[test]
fn vcf_zero_input_renders_silence() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_vc20.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/delay-cycle86/probes/p86_vc03.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/delay-cycle86/probes/p86_vc04.pd"
        ),
    ] {
        // hvcc's rule for vc20: libpd / pdlang mode take its `0.5` as inlet 0's Pd scalar (below).
        let mut p = load(rel);
        p.compat = pdlang_front::pdparse::CompatMode::Hvcc;
        let (l, _) = render(&p, BS, BLOCKS);
        assert!(l.iter().all(|v| *v == 0.0), "{}", rel);
    }
    for mode in [
        pdlang_front::pdparse::CompatMode::Libpd,
        pdlang_front::pdparse::CompatMode::Pdlang,
    ] {
        let mut p = load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f82_vc20.pd"
        ));
        p.compat = mode;
        let (l, _) = render(&p, BS, BLOCKS);
        // Pd runs the 50 ms delay in the 64-sample tick that holds it, from sample 2368.
        assert!(
            l[..2368].iter().all(|v| *v == 0.0),
            "{:?}: silent before the float",
            mode
        );
        assert!(
            l[2368..].iter().any(|v| *v != 0.0),
            "{:?}: the 0.5 enters",
            mode
        );
    }
}

/// DL26: a control-only centre inlet is hvcc's ZERO buffer (f = 0 -> cf = 1e-05), NOT the unconnected inlet 1
/// (still refused, vc21): the drop inserts a `sig~ 0`, and the render equals the patch with a real `[sig~ 0]`.
#[test]
fn vcf_control_only_centre_is_the_zero_buffer() {
    // hvcc's rule (D112: pinned to -fcompat=hvcc; cycle 120: Pd's vcf~ has no 1e-05 centre clamp, below)
    let mut p = load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/delay-cycle86/probes/p86_vc01.pd"
    ));
    p.compat = pdlang_front::pdparse::CompatMode::Hvcc;
    let (q, _) = pdlang_control::control::drop_plain_inlet_messages(&p);
    let ins: Vec<&pdparse::Node> = q
        .nodes
        .iter()
        .filter(|n| {
            n.name == "sig~"
                && q.edges
                    .iter()
                    .any(|e| e.src_node == n.index && e.dst_inlet == 1)
        })
        .collect();
    assert_eq!(ins.len(), 1);
    assert_eq!(ins[0].args, vec![pdparse::Arg::Num(0.0)]);
    let (a, _) = render(&p, BS, BLOCKS);
    let explicit = parse(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 vcf~ 1;\n#X obj 150 20 osc~ 300;\n#X obj 280 20 sig~ 0;\n\
         #X obj 670 20 dac~;\n#X connect 1 0 0 0;\n#X connect 2 0 0 1;\n#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n",
    );
    let mut explicit = explicit;
    explicit.compat = pdlang_front::pdparse::CompatMode::Hvcc;
    let (b, _) = render(&explicit, BS, BLOCKS);
    assert_eq!(bits(&a), bits(&b));
    assert!(
        a.iter().any(|v| *v != 0.0),
        "cf = 1e-05 still passes the input"
    );
    // libpd / pdlang mode: the `2000` at 100 ms is inlet 1's Pd scalar, which starts at 0 (not the creation argument,
    // the q). A 0 Hz centre gives Pd's r = 1, 1 - r = 0: the input never enters and the zero state is held
    // (d_osc.h:158-163), so the patch is silent until the float, and passes the input after it.
    for mode in [
        pdlang_front::pdparse::CompatMode::Libpd,
        pdlang_front::pdparse::CompatMode::Pdlang,
    ] {
        p.compat = mode;
        let (z, _) = render(&p, BS, BLOCKS);
        assert!(z[..4800].iter().all(|v| *v == 0.0), "{:?}", mode);
        assert!(z[4800..].iter().any(|v| *v != 0.0), "{:?}", mode);
    }
    // hvcc mode refuses an unconnected inlet 1 (hvcc reduces the abstraction's inner graph for it); the pd modes read
    // Pd's zeros there (`zero_inlet_tests`).
    let mut vc21 = load("tests/patches/hvrefused/f82_vc21.pd");
    vc21.compat = pdlang_front::pdparse::CompatMode::Hvcc;
    let ctx = Context::create();
    let e = build_module_from_graph(&ctx, "m", &vc21).unwrap_err();
    assert!(
        e.contains("vcf~ (node 0) signal inlet 1 is unconnected"),
        "{}",
        e
    );
}

/// Batch 16 kn17 kn18 (DL31-DL35): `else/knob` is the libs/else `knob`: the box is renamed before every rewrite
/// and the patch lowers like the same patch spelled `knob`.
#[test]
fn else_knob_is_knob() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f85_kn17.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f85_kn18.pd"
        ),
    ] {
        let p = load(rel);
        let q = pdlang_control::control::else_knob_as_knob(&p);
        assert!(q.nodes.iter().any(|n| n.name == "knob"), "{}", rel);
        assert!(!q.nodes.iter().any(|n| n.name == "else/knob"), "{}", rel);
        let ctx = Context::create();
        let a = build_module_from_graph(&ctx, "a", &p).unwrap_or_else(|e| panic!("{}: {}", rel, e));
        let b = build_module_from_graph(&ctx, "a", &q).expect("knob lowers");
        assert_eq!(
            a.print_to_string().to_string(),
            b.print_to_string().to_string(),
            "{}",
            rel
        );
    }
}

/// BF-28 (DL29 DL30): `list APPEND` / `list Split` stay refused, now with the true cause (hvcc upper-cases the
/// type; Pd's sub-selectors are lower case).
#[test]
fn list_type_case_variants_are_refused_with_the_true_text() {
    for (rel, t) in [
        ("tests/patches/hvrefused/f85_lx05.pd", "APPEND"),
        ("tests/patches/hvrefused/f85_lx06.pd", "Split"),
    ] {
        let ctx = Context::create();
        let e = build_module_from_graph(&ctx, "m", &load(rel)).unwrap_err();
        // The patch loads in the default (pdlang) mode: the text is Pd's own refusal.
        assert!(
            e.contains(&format!(
                "`list {}`: vanilla Pd's list functions are lower case and it has none named `{}`: it posts \
                 \"list {}: unknown function\"",
                t, t, t
            )),
            "{}",
            e
        );
        assert!(!e.contains("hvcc"), "{}", e);
    }
}
