//! Cycle 164 (w1-hvtabread, D7 step 3): hvcc-mode `tabread~` / `tabread4~` (libs/pd/tabread~.pd, tabread4~.pd under
//! HV_SIMD_NONE) against the scalar model `hv_tabsig_ref`, bit for bit through the JIT of the ctx module; hand values;
//! the fused multiply-add hvcc's fma_replacement builds; hvcc's table sizing; each new hvcc-mode refusal by its text;
//! libpd / pdlang mode unchanged.
use super::tabsig::*;
use crate::lower::*;

const TAB: [f32; 7] = [0.11, -0.52, 0.93, 0.31, -0.74, 0.27, 0.66];
const TAB_A: &str = "0.11 -0.52 0.93 0.31 -0.74 0.27 0.66";

/// Indices at every clamp edge, negative, fractional, past the end, huge.
const IDX: [&str; 22] = [
    "-1e+30", "-3e+09", "-7", "-1", "-0.999", "-0.5", "0", "0.25", "0.999", "1", "1.5", "2.75",
    "3.3", "3.999", "4.01", "4.7", "5", "5.5", "6", "6.5", "100", "3e+09",
];

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: pdparse::CompatMode) -> Result<(), String> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).map(|_| ())
}

fn refusal(text: &str) -> String {
    match lower(text, pdparse::CompatMode::Hvcc) {
        Ok(()) => panic!("hvcc mode lowered: {text}"),
        Err(e) => e,
    }
}

/// Both dac~ channels of `text` in hvcc mode over 64 samples (48 kHz).
fn run(text: &str) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pp(text, pdparse::CompatMode::Hvcc);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    unsafe { init.call(cp, 48000.0) };
    unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
    (out[..64].to_vec(), out[64..].to_vec())
}

/// `[sig~ x]` -> `tabread~ t` -> dac~ left and -> `tabread4~ t` -> dac~ right, then the table declaration.
fn const_patch(x: &str, decl: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 tabread~ t;\n#X obj 0 0 tabread4~ t;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n{decl}"
    )
}

fn array_decl(name: &str, size: &str, vals: &str) -> String {
    let a = if vals.is_empty() {
        String::new()
    } else {
        format!("#A 0 {vals};\n")
    };
    format!(
        "#N canvas 0 0 450 250 (subpatch) 0;\n#X array {name} {size} float 3;\n{a}\
         #X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n"
    )
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits()
}

fn num(s: &str) -> f32 {
    s.parse::<f64>().unwrap() as f32
}

/// DoD 2: constant indices at every edge, both readers: the JIT equals hvcc's model bit for bit.
#[test]
fn hv_tabread_jit_equals_hvcc_model() {
    for x in IDX {
        let (l, r) = run(&const_patch(x, &array_decl("t", "7", TAB_A)));
        let el = hv_tabsig_ref(&TAB, false, num(x));
        let er = hv_tabsig_ref(&TAB, true, num(x));
        assert!(
            l.iter().all(|v| same(*v, el)),
            "tabread~ {x}: {} vs {el}",
            l[0]
        );
        assert!(
            r.iter().all(|v| same(*v, er)),
            "tabread4~ {x}: {} vs {er}",
            r[0]
        );
    }
}

/// The model against values computed by hand from hvcc's two abstractions.
#[test]
fn hvcc_model_hand_values() {
    let lin = [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0];
    // tabread~: clamp to [0, n - 1] in float, then truncate.
    assert_eq!(hv_tabsig_ref(&lin, false, 2.9), 2.0);
    assert_eq!(hv_tabsig_ref(&lin, false, -0.9), 0.0);
    assert_eq!(hv_tabsig_ref(&lin, false, 7.5), 5.0);
    assert_eq!(hv_tabsig_ref(&lin, false, 3e9), 5.0); // Pd: INT_MIN -> point 0
    assert_eq!(hv_tabsig_ref(&lin, false, f32::NAN), 5.0); // fminf(NaN, 5) = 5
                                                           // tabread4~ is LINEAR (not Pd's 4-point) between i and i + 1, clamped to [0, n - 2].
    assert_eq!(hv_tabsig_ref(&lin, true, 2.5), 2.5);
    assert_eq!(hv_tabsig_ref(&lin, true, 0.25), 0.25); // Pd: index < 1 -> point 1
    assert_eq!(hv_tabsig_ref(&lin, true, 4.75), 4.0); // clamped to n - 2 = 4, frac 0
    assert_eq!(hv_tabsig_ref(&lin, true, -3.0), 0.0);
    let sq = [0.0f32, 1.0, 4.0, 9.0];
    assert_eq!(hv_tabsig_ref(&sq, true, 1.5), 2.5); // linear, Pd's cubic gives 2.25
    assert_eq!(tabsig_ref(&sq, true, 1.5, 0.0), 2.25);
    // a 1-point table: b[1] is hTable_init's cleared 0, multiplied by frac 0.
    assert_eq!(hv_tabsig_ref(&[0.7], true, 3.0), 0.7);
    assert_eq!(hv_tabsig_ref(&[0.7], false, -3.0), 0.7);
}

/// The interpolation is ONE fmaf (hvcc's fma_replacement fuses the abstraction's `*~` into its `+~`): an index whose
/// split mul + add rounds differently gives the fused value through the JIT.
#[test]
fn hv_tabread4_is_fused() {
    let tab = [0.1f32, 0.7, -0.3];
    let decl = array_decl("t", "3", "0.1 0.7 -0.3");
    let mut fused_differs = 0;
    for k in 1..400 {
        let x = k as f32 / 401.0;
        let a = tab[0];
        let split = (tab[1] - a) * x + a;
        let fused = (tab[1] - a).mul_add(x, a);
        assert!(same(hv_tabsig_ref(&tab, true, x), fused));
        if !same(split, fused) {
            fused_differs += 1;
            if fused_differs <= 3 {
                let (_, r) = run(&const_patch(&format!("{x:e}"), &decl));
                let xs = num(&format!("{x:e}"));
                assert!(
                    same(r[0], (tab[1] - a).mul_add(xs, a)),
                    "x {x}: {} (split {split})",
                    r[0]
                );
            }
        }
    }
    assert!(fused_differs > 0, "no index separates fused from split");
}

/// hvcc's table: an `#X array` of size 8 with 3 `#A` values is 3 points (HLangTable), so index 5 reads point 2.
#[test]
fn hv_table_is_hvccs_length() {
    let (l, r) = run(&const_patch("5", &array_decl("t", "8", "0.4 -0.9 0.25")));
    assert!(l.iter().all(|v| same(*v, 0.25)), "{}", l[0]);
    assert!(r.iter().all(|v| same(*v, -0.9)), "{}", r[0]); // clamp to n - 2 = 1: point 1, frac 0
                                                           // a `table` object is zeros, an `#X array` with no `#A` values its declared size of zeros.
    let tobj = "#X obj 0 0 table t 5;\n";
    let (l, r) = run(&const_patch("2.5", tobj));
    assert!(l.iter().chain(r.iter()).all(|v| same(*v, 0.0)));
    let (l, _) = run(&const_patch("2.5", &array_decl("t", "5", "")));
    assert!(l.iter().all(|v| same(*v, 0.0)));
}

/// A signal into tabread4~'s inlet 1 (Pd's onset) does nothing in hvcc (its "fake" control inlet): not read.
#[test]
fn hv_signal_into_onset_is_ignored() {
    let pd = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 2.5;\n#X obj 0 0 sig~ 1.75;\n#X obj 0 0 tabread4~ t;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n{}",
        array_decl("t", "7", TAB_A)
    );
    let (l, _) = run(&pd);
    let want = hv_tabsig_ref(&TAB, true, 2.5);
    assert!(l.iter().all(|v| same(*v, want)), "{} vs {want}", l[0]);
}

/// An unconnected index inlet is hvcc's zero buffer: point 0.
#[test]
fn hv_unconnected_reads_point_0() {
    let pd = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n{}",
        array_decl("t", "7", TAB_A)
    );
    let (l, r) = run(&pd);
    assert!(l.iter().chain(r.iter()).all(|v| same(*v, TAB[0])));
}

/// A float into the index inlet goes nowhere in hvcc (its `__switchcase set` has no default outlet): the edge is
/// dropped, and each reader reads point 0 as unconnected.
#[test]
fn hv_float_into_index_reads_point_0() {
    let pd = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 0 0;\n#X connect 4 0 1 0;\n{}",
        array_decl("t", "7", TAB_A)
    );
    let (l, r) = run(&pd);
    assert!(l.iter().chain(r.iter()).all(|v| same(*v, TAB[0])));
}

/// Each new hvcc-mode refusal, by its text (both prefixes are `HV_TABSIG_REFUSAL`).
#[test]
fn hv_refusals_name_their_cause() {
    let arr = array_decl("t", "7", TAB_A);
    let head = "#N canvas 0 0 1 1 10;\n";
    let cases: Vec<(String, &str)> = vec![
        // no table of that name
        (
            format!(
                "{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ nope;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n{arr}"
            ),
            "no `#X array` or `table` named `nope`",
        ),
        // no table name
        (
            format!(
                "{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n"
            ),
            "it names no table",
        ),
        // a `send` whose receiver is named at run time (a `send` to the table's name reaches no table in hvcc)
        (
            format!(
                "{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 s;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{arr}"
            ),
            "table `t`: `s` names its receiver at run time",
        ),
        // an `@hv_table` the host may write
        (
            format!(
                "{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 table t 4 @hv_table;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            ),
            "is an `@hv_table` the host may write",
        ),
        // a zero-length table
        (
            format!(
                "{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 table t;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
            ),
            "table `t` has no points",
        ),
        // tabread4~ over one `#A` point (hvcc reads past its allocation)
        (
            format!(
                "{head}#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n{}",
                array_decl("t", "1", "0.5")
            ),
            "one `#A` point",
        ),
    ];
    for (pd, want) in cases {
        let e = refusal(&pd);
        assert!(e.contains(HV_TABSIG_REFUSAL), "{want}: {e}");
        assert!(e.contains(want), "{want}: {e}");
        assert!(!e.contains(TABSIG_REFUSAL), "{want}: {e}");
    }
    // A `set` into either inlet (the index inlet, the onset "fake" inlet) is refused by the control layer's
    // signal-only text first (hvcc mode; `hv_table` refuses it too when lower is reached another way). A float-only
    // source into the index inlet is dropped instead, as hvcc drops it (`hv_float_into_index_reads_point_0`).
    for (obj, inlet) in [("tabread~ t", 0), ("tabread4~ t", 0), ("tabread4~ t", 1)] {
        let e = refusal(&format!(
            "{head}#X msg 0 0 set t;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 1;\n\
             #X connect 0 0 1 {inlet};\n#X connect 3 0 1 0;\n#X connect 1 0 2 0;\n{arr}"
        ));
        assert!(
            e.contains("a message edge into a signal-only object is not supported"),
            "{obj} {inlet}: {e}"
        );
    }
}

/// The other hvcc-mode table objects: `tabwrite~` lowers (`hvtabwrite_cycle165_tests`), this patch a loadbang bang
/// into one recording a constant; `tabosc4~` lowers too (`hvtabosc_tests`), and this patch, a bang and a signal both
/// into its frequency inlet, is refused with its own text naming both sources.
#[test]
fn hv_other_signal_tables_lower_or_name_the_cause() {
    for obj in ["tabwrite~ t", "tabosc4~ t"] {
        let pd = format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{}",
            array_decl("t", "7", TAB_A)
        );
        if obj.starts_with("tabwrite~") {
            // without its `2 0 3 0` (an outlet the writer does not have) it lowers
            let pd = pd.replace("#X connect 2 0 3 0;\n", "#X connect 1 0 3 0;\n");
            if let Err(e) = lower(&pd, pdparse::CompatMode::Hvcc) {
                panic!("{obj}: {e}");
            }
            continue;
        }
        let e = refusal(&pd);
        assert!(
            e.starts_with(&format!("`tabosc4~` (node 2): {HV_TABOSC_REFUSAL}: both a signal (node 1) and a message (node 0) reach its frequency inlet")),
            "{obj}: {e}"
        );
        // the signal alone lowers
        let pd = pd.replace("#X connect 0 0 2 0;\n", "");
        if let Err(e) = lower(&pd, pdparse::CompatMode::Hvcc) {
            panic!("{obj}: {e}");
        }
    }
}

/// libpd / pdlang mode keep Pd's readers (the cubic tabread4~), not hvcc's.
#[test]
fn pd_modes_keep_pds_readers() {
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        let p = pp(&const_patch("2.5", &array_decl("t", "7", TAB_A)), mode);
        let ctx = Context::create();
        build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers");
        let t = reader_table_pd(&p);
        assert_eq!(t.len(), 7);
    }
    assert!(!same(
        hv_tabsig_ref(&TAB, true, 2.5),
        tabsig_ref(&TAB, true, 2.5, 0.0)
    ));
}

fn reader_table_pd(p: &Patch) -> Vec<f32> {
    let r = p.nodes.iter().find(|n| n.name == "tabread4~").unwrap();
    pd_table(p, r).unwrap().to_vec()
}

/// Both dac~ channels of `text` in hvcc mode over `blocks` host blocks of 64 samples (48 kHz).
fn run_blocks(text: &str, blocks: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pp(text, pdparse::CompatMode::Hvcc);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    unsafe { init.call(cp, 48000.0) };
    for _ in 0..blocks {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (l, r)
}

/// hvcc mode: a `tabread~` / `tabread4~` over a table a metro-driven control `tabwrite` writes reads the run-time
/// queue's cells of the table (hvcc's `__tabread~if` reads the HvTable its `cTabwrite` writes): a metro (1 ms = 48
/// samples) counter `c` stores `0.25 c` at point 0 of the 7-point table, read at index 0 by both readers. The load
/// value 0.11 is never read (the loadbang's write of 0 comes first), and each write is read from its delivery on.
#[test]
fn hv_readers_read_the_cells_a_control_tabwrite_writes() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 tabread4~ t;\n\
         #X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
         #X obj 0 0 * 0.25;\n#X obj 0 0 tabwrite t;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
         #X connect 2 0 3 1;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 6 1;\n\
         #X connect 6 0 8 0;\n#X connect 8 0 9 0;\n{}",
        array_decl("t", "7", TAB_A)
    );
    let (l, r) = run_blocks(&text, 6);
    let want: Vec<f32> = (0..l.len()).map(|s| 0.25 * (s / 48) as f32).collect();
    assert_eq!(l, want, "tabread~");
    assert_eq!(r, want, "tabread4~");
    // The same patch with no metro (one loadbang write of 0 at load) reads 0 from the first sample, never 0.11.
    let (l, r) = run_blocks(&text.replace("metro 1", "t b"), 2);
    assert_eq!(l, vec![0.0; 128], "tabread~, loadbang only");
    assert_eq!(r, vec![0.0; 128], "tabread4~, loadbang only");
}

/// hvcc mode: a table only `loadbang`-driven control `tabwrite` boxes write, with no timing class in the patch, is
/// read from the run-time queue's cells too: `[loadbang] -> [0.5( -> [tabwrite t]` is read from the first sample;
/// with a `[delay 1]` (48 samples) before the message, the load value 0.11 is read up to the write's sample and 0.5
/// from it on (rows tests/cases/hvtabw.mk `hvtabw_lb`, `hvtabw_del` vs hvcc's C).
#[test]
fn hv_readers_read_a_loadbang_tabwrite() {
    let patch = |timer: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 tabread4~ t;\n\
             #X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 {timer};\n#X msg 0 0 0.5;\n#X obj 0 0 tabwrite t;\n\
             #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n\
             #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n{}",
            array_decl("t", "7", TAB_A)
        )
    };
    for (timer, at) in [("t b", 0), ("delay 1", 48)] {
        let (l, r) = run_blocks(&patch(timer), 2);
        let want: Vec<f32> = (0..128)
            .map(|s| if s < at { TAB[0] } else { 0.5 })
            .collect();
        assert_eq!(l, want, "tabread~, {timer}");
        assert_eq!(r, want, "tabread4~, {timer}");
    }
}
