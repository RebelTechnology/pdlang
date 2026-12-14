//! `+~` and `*~` get pd2hv's unconnected-left var 0, its k = 0 default for a
//! missing / non-number argument and its symbol-message drop, as `-~` `/~` `max~` `min~` do; a `*~` whose k is 0
//! with nothing on its right inlet is
//! removed by hv2ir with its connections, so it is a `+0` source for a `dac~` or a right inlet and refused
//! anywhere else; and the cyclone bitwise objects refuse a connection into / out of a let they do not have.
//! Probes: batch 1 `crates/pdlang-codegen/testdata/forms-probes/probes/f70_{add,mul}*` (the ones named below; the batch's others are at
//! `tests/patches/hvfsig/`), batch 19 `f88_{ba,bo,bx,bn}{29,23}` and own
//! `crates/pdlang-codegen/testdata/binop/probes/f92_*` (the refused ones, and the `f88_` ones, are the compliance suite's
//! `tests/patches/hvrefused/`); each expected signal was also measured on hvcc native and emcc.

use super::*;
use pdlang_front::pdparse::CompatMode;

/// A probe by its path relative to the repository root, or by an absolute path (the crate's own `testdata/`).
fn load(rel: &str) -> Patch {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let path = root.join(rel).to_string_lossy().into_owned();
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads")
}

fn from_text(text: &str) -> Patch {
    pdlang_front::pdtree::load_patch_file("reference.pd", text).expect("loads")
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
    // A probe whose message Pd answers with an error post prints it through the host's print hook.
    if let Some(f) = m.get_function("pdlang_host_print") {
        extern "C" fn quiet(_: *mut u8, _: *const u8, _: u32, _: *const u8, _: i32) {}
        ee.add_global_mapping(&f, quiet as *const () as usize);
    }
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

/// The refusal text of `build_module_from_graph` on `rel`.
fn refusal(rel: &str) -> String {
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", &load(rel));
    match r {
        Ok(_) => panic!("{}: lowers, expected a refusal", rel),
        Err(e) => e.into_text(),
    }
}

/// [`refusal`] with `rel` loaded in `mode`.
fn refusal_in(rel: &str, mode: CompatMode) -> String {
    let mut p = load(rel);
    p.compat = mode;
    let ctx = Context::create();
    let r = build_module_from_graph(&ctx, "m", &p);
    match r {
        Ok(_) => panic!("{} ({:?}): lowers, expected a refusal", rel, mode),
        Err(e) => e.into_text(),
    }
}

/// A one-source reference patch `src -> dac~ (both channels)`.
fn dac_ref(src: &str) -> Patch {
    from_text(&format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 {};\n#X obj 20 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
        src
    ))
}

/// BF-5 id 13 (add13): `+~` with NOTHING on the left inlet and a signal on the right: pd2hv's var 0 on the left, `0 + y`.
/// The output is bit for bit `[phasor~ 7]` alone (`0 + y` = y for every finite y; the phasor is >= 0).
#[test]
fn add_unconnected_left_is_zero_plus_y() {
    let (l, r) = render(
        &load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f70_add13.pd"
        )),
        BS,
        BLOCKS,
    );
    let (rl, rr) = render(&dac_ref("phasor~ 7"), BS, BLOCKS);
    assert!(rl.iter().any(|v| *v != 0.0), "the reference is not silent");
    assert_eq!(bits(&l), bits(&rl));
    assert_eq!(bits(&r), bits(&rr));
}

/// BF-5 id 13 (mul13) and id 04 / 16 (mul04 mul16): `0 * y`, and a `*~` whose k is 0 (no / a `foo` argument) removed by
/// hv2ir: silence, +0 in every sample on both channels.
#[test]
fn mul_zero_forms_are_silent() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f70_mul04.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f70_mul13.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f70_mul16.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/binop/probes/f92_bs01.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/binop/probes/f92_bs10.pd"
        ),
    ] {
        let (l, r) = render(&load(rel), BS, BLOCKS);
        assert!(l.iter().all(|x| x.to_bits() == 0), "{}: left not +0", rel);
        if !rel.ends_with("bs01.pd") {
            assert!(r.iter().all(|x| x.to_bits() == 0), "{}: right not +0", rel);
        }
    }
}

/// BF-5 id 16 (add16): `+~ foo` (k = 0, an identity pass-through) is `[osc~ 300]` alone.
#[test]
fn add_symbol_argument_is_a_passthrough() {
    let (l, r) = render(
        &load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f70_add16.pd"
        )),
        BS,
        BLOCKS,
    );
    let (rl, rr) = render(&dac_ref("osc~ 300"), BS, BLOCKS);
    assert!(rl.iter().any(|v| *v != 0.0));
    assert_eq!(bits(&l), bits(&rl));
    assert_eq!(bits(&r), bits(&rr));
}

/// BF-2 id 20 (add20 mul20): non-float messages (`bang`, `symbol x`) into the right inlet's var do nothing: the 0.5 sent at
/// load stays. `+~` is `osc + 0.5`, `*~` is `osc * 0.5` (the same f32 values as `+~ 0.5` / `*~ 0.5`).
#[test]
fn non_float_messages_leave_the_var() {
    let (l, _) = render(
        &load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f70_add20.pd"
        )),
        BS,
        BLOCKS,
    );
    let (rl, _) = render(&dac_ref_arg("+~ 0.5"), BS, BLOCKS);
    assert!(rl.iter().any(|v| *v != 0.0));
    assert_eq!(bits(&l), bits(&rl));
    let (l, _) = render(
        &load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f70_mul20.pd"
        )),
        BS,
        BLOCKS,
    );
    let (rl, _) = render(&dac_ref_arg("*~ 0.5"), BS, BLOCKS);
    assert!(rl.iter().any(|v| *v != 0.0));
    assert_eq!(bits(&l), bits(&rl));
}

/// `[osc~ 300] -> <obj> -> dac~`.
fn dac_ref_arg(obj: &str) -> Patch {
    from_text(&format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 20 60 {};\n#X obj 20 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        obj
    ))
}

/// BN08: a deleted `*~` is a `+0` source for a `dac~`, whatever its input is (hvcc removes it): a +inf input (bz05, the
/// `x * 0` of master was NaN) renders +0. A `*~` feeding the RIGHT inlet of `+~` leaves `0 + 0` (bs15). The pd modes keep
/// that +0 for a lone connection into a `dac~` or a right inlet (Pd's `x * 0` is NaN for bz05's inf: a known difference,
/// docs/DESIGN-compat.md "A `*~` whose k is 0").
#[test]
fn deleted_mul_is_plus_zero() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        for rel in [
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/testdata/binop/probes/f92_bz05.pd"
            ),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/testdata/binop/probes/f92_bs15.pd"
            ),
        ] {
            let mut p = load(rel);
            p.compat = mode;
            let (l, _) = render(&p, BS, BLOCKS);
            assert!(l.iter().all(|x| x.to_bits() == 0), "{:?} {}", mode, rel);
        }
    }
}

/// BN05: a deleted `*~` into a binop's LEFT inlet removes that binop in turn (hvcc: silence); hvcc mode does not model
/// the cascade and refuses (master computed `0 * x + 3` = 3, a wrong output).
#[test]
fn deleted_mul_into_a_left_inlet_is_refused() {
    for rel in [
        "tests/patches/hvrefused/f92_bz01.pd",
        "tests/patches/hvrefused/f92_bz02.pd",
        "tests/patches/hvrefused/f92_bz03.pd",
    ] {
        let e = refusal_in(rel, CompatMode::Hvcc);
        assert!(
            e.contains("is deleted by hvcc with its connections"),
            "{}: {}",
            rel,
            e
        );
    }
}

/// The pd modes: vanilla Pd keeps a `*~` whose k is 0 and reads its unconnected right inlet as 0 (d_arithmetic.c
/// `times_new`), so into a LEFT inlet it is `x * 0`: bz01 / bz02 (`[*~]` / `[*~ 0]` -> `+~ 3`) are `x * 0 + 3`, bz03
/// (`-> *~ 2`) is `(x * 0) * 2`, -0 wherever the oscillator is negative, which the `dac~`'s add into the zeroed output
/// (`+ 0`, as Pd's) makes +0. The right channel is the oscillator itself.
#[test]
fn pd_modes_mul_into_a_left_inlet_is_x_times_0() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (rel, f) in [
            (
                "tests/patches/hvrefused/f92_bz01.pd",
                (|x: f32| x * 0.0 + 3.0) as fn(f32) -> f32,
            ),
            ("tests/patches/hvrefused/f92_bz02.pd", |x: f32| {
                x * 0.0 + 3.0
            }),
            ("tests/patches/hvrefused/f92_bz03.pd", |x: f32| {
                (x * 0.0) * 2.0
            }),
        ] {
            let mut p = load(rel);
            p.compat = mode;
            let (l, r) = render(&p, BS, BLOCKS);
            assert!(r.iter().any(|v| *v < 0.0), "{:?} {}", mode, rel);
            let want: Vec<f32> = r.iter().map(|x| f(*x) + 0.0).collect();
            assert_eq!(bits(&l), bits(&want), "{:?} {}", mode, rel);
        }
    }
}

/// The pd modes: an infinite input makes Pd's `x * 0` NaN (`3e38 + 3e38` is +inf), through a `*~ 0.5`; and a `[*~]`
/// beside its own source in a fan-in into one `dac~` inlet adds `x * 0` (hvcc mode refuses both).
#[test]
fn pd_modes_mul_of_inf_is_nan_and_a_fanin_adds_it() {
    let inf = "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 3e38;\n#X obj 20 50 +~ 3e38;\n#X obj 20 80 *~;\n\
               #X obj 20 110 *~ 0.5;\n#X obj 20 140 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
               #X connect 3 0 4 0;\n";
    let fanin = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 20 60 *~;\n#X obj 20 100 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 2 0;\n#X connect 0 0 2 1;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = from_text(inf);
        p.compat = mode;
        let (l, _) = render(&p, BS, BLOCKS);
        assert!(l.iter().all(|x| x.is_nan()), "{:?}: inf * 0 is NaN", mode);
        let mut p = from_text(fanin);
        p.compat = mode;
        let (l, r) = render(&p, BS, BLOCKS);
        assert!(r.iter().any(|v| *v != 0.0));
        assert_eq!(bits(&l), bits(&r), "{:?}: x + x * 0 is x", mode);
    }
    for text in [inf, fanin] {
        let p = pdlang_front::pdparse::hvcc_mode(from_text(text));
        let ctx = Context::create();
        let e = match build_module_from_graph(&ctx, "m", &p) {
            Ok(_) => panic!("hvcc mode lowers, expected a refusal"),
            Err(e) => e,
        };
        assert!(
            e.text().contains("is deleted by hvcc with its connections")
                || e.text().contains("which hvcc deletes with its connections"),
            "{}",
            e
        );
    }
}

/// BN02: an argument (any text) plus a signal into the right inlet is hvcc's error; hvcc mode refuses it, and says
/// so. Pd's DSP sort ignores that connection (the argument, a symbol counting as 0, makes the inlet a float inlet):
/// the pd modes drop it, so `osc~ 300 -> [+~ foo]` is `osc~ 300 + 0` and `[*~ foo]` is `osc~ 300 * 0`.
#[test]
fn argument_and_signal_right_is_refused_in_hvcc_mode() {
    for (rel, zero) in [
        ("tests/patches/hvrefused/f92_bs04.pd", false),
        ("tests/patches/hvrefused/f92_bs05.pd", true),
    ] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let mut p = load(rel);
            p.compat = mode;
            let (l, r) = render(&p, BS, BLOCKS);
            if zero {
                assert!(l.iter().all(|v| *v == 0.0), "{} ({:?})", rel, mode);
            } else {
                assert_eq!(bits(&l), bits(&r), "{} ({:?})", rel, mode);
            }
        }
        let e = refusal_in(rel, CompatMode::Hvcc);
        assert!(
            e.contains("has a scalar arg 0 AND a connection into inlet 1"),
            "{}: {}",
            rel,
            e
        );
        assert!(e.contains("hvcc rejects it too"), "{}: {}", rel, e);
    }
}

/// A connection into an inlet / out of an outlet a cyclone bitwise abstraction does not have.
#[test]
fn bitwise_out_of_range_lets_are_refused() {
    for (rel, want) in [
        (
            "tests/patches/hvrefused/f88_ba29.pd",
            "`bitand~` (node 0) has no inlet 2",
        ),
        (
            "tests/patches/hvrefused/f88_bo29.pd",
            "`bitor~` (node 0) has no inlet 2",
        ),
        (
            "tests/patches/hvrefused/f88_bx29.pd",
            "`bitxor~` (node 0) has no inlet 2",
        ),
        (
            "tests/patches/hvrefused/f88_bn23.pd",
            "`bitnot~` (node 0) has no inlet 1",
        ),
        (
            "tests/patches/hvrefused/f92_bw01.pd",
            "`bitand~` (node 0) has no inlet 2",
        ),
        (
            "tests/patches/hvrefused/f92_bw02.pd",
            "`bitand~` (node 0) has no outlet 1",
        ),
        (
            "tests/patches/hvrefused/f92_bw03.pd",
            "`bitor~` (node 0) has no inlet 2",
        ),
        (
            "tests/patches/hvrefused/f92_bw04.pd",
            "`cyclone/bitxor~` (node 0) has no inlet 2",
        ),
        (
            "tests/patches/hvrefused/f92_bw05.pd",
            "`bitnot~` (node 0) has no inlet 1",
        ),
        (
            "tests/patches/hvrefused/f92_bw06.pd",
            "`bitnot~` (node 0) has no outlet 1",
        ),
    ] {
        let e = refusal(rel);
        assert!(e.contains(want), "{}: {}", rel, e);
        assert!(e.contains("out-of-range let"), "{}: {}", rel, e);
    }
}
