//! The pd-mode `tabread~` / `tabread4~` against the scalar model `tabsig_ref`
//! (d_array.c as libpd.a computes it), bit for bit through the JIT of the
//! ctx module in both pd modes; hand-computed values; wrong variants that must differ; Pd's table sizing; the
//! read-only refusals; hvcc mode unchanged.
use super::tabsig::*;
use crate::lower::*;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

/// The table every constant-index test reads (7 points).
const TAB: [f32; 7] = [0.11, -0.52, 0.93, 0.31, -0.74, 0.27, 0.66];
const TAB_A: &str = "0.11 -0.52 0.93 0.31 -0.74 0.27 0.66";

/// Indices at every branch edge: both clamps, negative (truncation toward zero), fractional, the int-range limits.
const IDX: [&str; 24] = [
    "-3e+09",
    "-2.14748e+09",
    "-7",
    "-1",
    "-0.999",
    "-0.5",
    "0",
    "0.25",
    "0.999",
    "1",
    "1.5",
    "2.75",
    "3.5",
    "3.999",
    "4",
    "4.01",
    "5.5",
    "6",
    "6.5",
    "100",
    "2.14748e+09",
    "2.14749e+09",
    "3e+09",
    "1e+30",
];

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// Both dac~ channels of `text` in `mode` over 64 samples (48 kHz).
fn run(text: &str, mode: pdparse::CompatMode) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pp(text, mode);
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

/// `[sig~ x]` -> `tabread~ t` -> dac~ left; `[sig~ x]` -> `tabread4~ t` (onset `[sig~ o]`) -> dac~ right.
fn const_patch(x: &str, o: &str, decl: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 sig~ {o};\n#X obj 0 0 tabread~ t;\n\
         #X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n{decl}#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n\
         #X connect 1 0 3 1;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n"
    )
}

fn array_decl(size: &str, vals: &str) -> String {
    format!(
        "#N canvas 0 0 450 250 (subpatch) 0;\n#X array t {size} float 3;\n#A 0 {vals};\n\
         #X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n"
    )
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits()
}

fn num(s: &str) -> f32 {
    s.parse::<f64>().unwrap() as f32
}

/// Constant indices (and onsets) at every branch edge, both objects, both pd modes: the JIT equals the model.
#[test]
fn tabread_jit_equals_pd_model() {
    for mode in MODES {
        for (k, x) in IDX.iter().enumerate() {
            let o = ["0", "1.25", "-2.5", "0.5"][k % 4];
            let (l, r) = run(&const_patch(x, o, &array_decl("7", TAB_A)), mode);
            let el = tabsig_ref(&TAB, false, num(x), 0.0);
            let er = tabsig_ref(&TAB, true, num(x), num(o));
            assert!(
                l.iter().all(|v| same(*v, el)),
                "{mode:?} tabread~ {x}: {} vs {el}",
                l[0]
            );
            assert!(
                r.iter().all(|v| same(*v, er)),
                "{mode:?} tabread4~ {x}+{o}: {} vs {er}",
                r[0]
            );
        }
    }
}

/// The model against values computed by hand from d_array.c.
#[test]
fn pd_model_hand_values() {
    let lin = [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0];
    // tabread~: truncation toward zero, clamp to [0, n - 1], INT_MIN (x86 cvttss2si) outside the int range -> 0.
    assert_eq!(tabsig_ref(&lin, false, 2.9, 0.0), 2.0);
    assert_eq!(tabsig_ref(&lin, false, -0.9, 0.0), 0.0);
    assert_eq!(tabsig_ref(&lin, false, 5.0, 0.0), 5.0);
    assert_eq!(tabsig_ref(&lin, false, 6.0, 0.0), 5.0);
    assert_eq!(tabsig_ref(&lin, false, 3e9, 0.0), 0.0);
    // tabread4~ on a line is the line inside [1, n - 3]; index < 1 -> point 1, index > n - 3 -> point n - 2.
    assert_eq!(tabsig_ref(&lin, true, 2.5, 0.0), 2.5);
    assert_eq!(tabsig_ref(&lin, true, 1.0, 1.25), 2.25);
    assert_eq!(tabsig_ref(&lin, true, 0.5, 0.0), 1.0);
    assert_eq!(tabsig_ref(&lin, true, -4.0, 0.0), 1.0);
    assert_eq!(tabsig_ref(&lin, true, 3.5, 0.0), 3.5);
    assert_eq!(tabsig_ref(&lin, true, 4.5, 0.0), 4.0);
    assert_eq!(tabsig_ref(&lin, true, 3e9, 0.0), 1.0);
    // Fewer than 4 points: zeros.
    assert_eq!(tabsig_ref(&lin[..3], true, 1.5, 0.0), 0.0);
    // A cubic point: a b c d = 0 1 0 1 at frac 0.5 (index 2 of [9 0 1 0 1], maxindex 2): d_array.c's
    // b + f (cmb - 1/6 (1 - f) ((d - a - 3 cmb) f + (d + 2a - 3b))) = 1 + 0.5 (-1 - 1/12 (2 - 2)) = 0.5.
    assert_eq!(tabsig_ref(&[9.0, 0.0, 1.0, 0.0, 1.0], true, 2.5, 0.0), 0.5);
    // frac 0.75: 1 + 0.75 (-1 - 1/6 * 0.25 * (4 * 0.75 - 2)) = 1 + 0.75 (-1 - 1/24) = 0.21875 (to f32 rounding).
    assert!((tabsig_ref(&[9.0, 0.0, 1.0, 0.0, 1.0], true, 2.0, 0.75) - 0.21875).abs() < 1e-6);
}

/// Wrong variants: each differs from the JIT on the constant indices, so `tabread_jit_equals_pd_model` would
/// fail if the kernel were one of them.
#[test]
fn wrong_variants_differ_from_the_jit() {
    // tabread~ with the clamp off by one (`index > n - 2`), with saturation instead of INT_MIN, with rounding.
    let clamp_off = |x: f32| TAB[(x.trunc() as i64).clamp(0, TAB.len() as i64 - 2) as usize];
    let saturate = |x: f32| TAB[(x as i64).clamp(0, TAB.len() as i64 - 1) as usize];
    let rounding = |x: f32| TAB[(x.round() as i64).clamp(0, TAB.len() as i64 - 1) as usize];
    // tabread4~ indexing from 0 (a b c d = buf[index .. index + 3]) and with Pd's unfused order written as C does.
    let from0 = |x: f32| {
        let n = TAB.len() as i32 - 3;
        let i = (x as f64).trunc() as i32;
        let (i, f) = if i < 1 {
            (1, 0.0f32)
        } else if i > n {
            (n, 1.0)
        } else {
            (i, (x as f64 - i as f64) as f32)
        };
        let (a, b, c, d) = (
            TAB[i as usize - 1 + 1],
            TAB[i as usize + 1],
            TAB[i as usize + 2],
            TAB[(i as usize + 3).min(6)],
        );
        let cmb = c - b;
        b + f
            * (cmb - (1.0 / 6.0) * (1.0 - f) * ((d - a - 3.0 * cmb) * f + (d + a * 2.0 - b * 3.0)))
    };
    let unfused = |x: f32| {
        let n = TAB.len() as i32 - 3;
        let i = (x as f64).trunc() as i32;
        let (i, f) = if i < 1 {
            (1, 0.0f32)
        } else if i > n {
            (n, 1.0)
        } else {
            (i, (x as f64 - i as f64) as f32)
        };
        let (a, b, c, d) = (
            TAB[i as usize - 1],
            TAB[i as usize],
            TAB[i as usize + 1],
            TAB[i as usize + 2],
        );
        let cmb = c - b;
        b + f
            * (cmb
                - (1.0f32 / 6.0) * (1.0 - f) * ((d - a - 3.0 * cmb) * f + (d + a * 2.0 - b * 3.0)))
    };
    let mut hit = [false; 5];
    for x in IDX {
        let (l, r) = run(
            &const_patch(x, "0", &array_decl("7", TAB_A)),
            pdparse::CompatMode::Libpd,
        );
        let v = num(x);
        hit[0] |= !same(l[0], clamp_off(v));
        hit[1] |= !same(l[0], saturate(v));
        hit[2] |= !same(l[0], rounding(v));
        hit[3] |= !same(r[0], from0(v));
        hit[4] |= !same(r[0], unfused(v));
    }
    assert_eq!(
        hit, [true; 5],
        "clamp-off-by-one, saturating, rounding, index-from-0, unfused"
    );
}

fn reader_table(text: &str) -> Result<Vec<f32>, Diag> {
    let p = pp(text, pdparse::CompatMode::Libpd);
    let r = p
        .nodes
        .iter()
        .find(|n| n.name.starts_with("tabread"))
        .expect("a reader");
    pd_table(&p, r).map(|d| d.to_vec())
}

fn reader_with(decl: &str, extra: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n{decl}{extra}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

/// Pd's sizes (g_array.c graph_array / garray_list, x_array.c table_donew): not hvcc's.
#[test]
fn tables_are_sized_as_pd_sizes_them() {
    let a =
        |size: &str, vals: &str| reader_table(&reader_with(&array_decl(size, vals), "")).unwrap();
    let t = a("5", "1 2");
    assert_eq!(
        t,
        vec![1.0, 2.0, 0.0, 0.0, 0.0],
        "fewer values: the rest 0 (hvcc: length 2)"
    );
    assert_eq!(
        a("3", "1 2 3 4 5"),
        vec![1.0, 2.0, 3.0],
        "surplus values dropped"
    );
    assert_eq!(a("0", "1 2").len(), 100, "size <= 0 -> 100");
    assert_eq!(a("4.9", "1").len(), 4, "(int) truncation");
    assert_eq!(
        a("1", "0.1")[0],
        0.1f64 as f32,
        "decimal -> double -> float"
    );
    let tb = |args: &str| {
        reader_table(&format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 table t{args};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        ))
    };
    assert_eq!(tb(" 6").unwrap(), vec![0.0; 6]);
    assert_eq!(tb("").unwrap().len(), 100, "no size -> 100 (hvcc: 0)");
    assert_eq!(tb(" 0").unwrap().len(), 100);
    assert!(tb(" 6 x").unwrap_err().text().contains("takes NAME [SIZE]"));
}

/// Every out-of-scope shape keeps a refusal naming its reason.
#[test]
fn writable_or_unsized_tables_are_refused() {
    let decl = array_decl("7", TAB_A);
    let e = |extra: &str| reader_table(&reader_with(&decl, extra)).unwrap_err();
    let cases: [(&str, &str); 8] = [
        ("#X obj 0 0 tabwrite t;\n", "`tabwrite` writes it"),
        ("#X obj 0 0 soundfiler;\n", "`soundfiler` may load it"),
        ("#X obj 0 0 array set t;\n", "`array` writes it"),
        ("#X msg 0 0 \\; t 0 1 2;\n", "a message box names it"),
        ("#X obj 0 0 s t;\n", "`s` sends a message to it"),
        ("#X obj 0 0 s;\n", "`s` names its receiver at run time"),
        (
            "#X obj 0 0 tabwrite other;\n#X msg 0 0 set t2;\n#X connect 5 0 4 0;\n",
            "a `set` message box may point",
        ),
        (
            "#X obj 0 0 qlist;\n",
            "`qlist` sends messages named at run time",
        ),
    ];
    for (extra, want) in cases {
        let got = e(extra);
        assert!(
            got.text().contains(TABSIG_REFUSAL) && got.text().contains(want),
            "{extra}: {got}"
        );
    }
    // A message box that hands the table's name to `pique`, which reads it, writes nothing; wired to another box too,
    // it may.
    let names = "#X msg 0 0 64 t t 2;\n#X obj 0 0 pique;\n#X obj 0 0 print;\n#X connect 4 0 5 0;\n";
    assert_eq!(
        reader_table(&reader_with(&decl, names)).unwrap(),
        TAB.to_vec()
    );
    assert!(e(&format!("{names}#X connect 4 0 6 0;\n"))
        .text()
        .contains("a message box names it"));
    // A `tabwrite~` that takes no message never records (Pd: MAX_PHASE), so its table reads as loaded.
    assert_eq!(
        reader_table(&reader_with(&decl, "#X obj 0 0 tabwrite~ t;\n")).unwrap(),
        TAB.to_vec()
    );
    // A message-driven writer Pd runs before its `tabread~` reader resolves: the reader sees the whole tick's writes,
    // which the writer's own segment of the cut tick gives (`tabw_early`).
    assert_eq!(
        reader_table(&reader_with(
            &decl,
            "#X obj 0 0 loadbang;\n#X obj 0 0 tabwrite~ t;\n#X connect 4 0 5 0;\n"
        ))
        .unwrap(),
        TAB.to_vec()
    );
    // A message into the reader: a float keeps the refusal; a constant `set` is lowered when it
    // names a table of the patch, and also when it names none: the reader's candidates then hold the empty name, a
    // candidate with no points (Pd's reader with no array reads 0).
    let set = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n#X msg 0 0 7;\n\
         {decl}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n"
    );
    assert!(reader_table(&set)
        .unwrap_err()
        .text()
        .contains("a message reaches its inlet 0 from node 3"));
    let set_none = set.replace("msg 0 0 7;", "msg 0 0 set u;");
    assert_eq!(reader_table(&set_none).unwrap(), TAB.to_vec());
    let p = pp(&set_none, pdparse::CompatMode::Libpd);
    let r = p.node(NodeId::new(1)).expect("the reader");
    let (_, _, alts) = pd_table_w(&p, r, &[], &[]).unwrap();
    assert_eq!(alts.len(), 1);
    assert!(alts[0].name.is_empty() && alts[0].data.is_empty());
    // No table, two names, two tables of one name, a control tabread that reads hvcc's (different) table.
    let none = reader_with("", "");
    assert!(reader_table(&none)
        .unwrap_err()
        .text()
        .contains("no `#X array` or `table` named `t`"));
    let two = none.replace("tabread~ t;", "tabread~ t u;");
    assert!(reader_table(&two)
        .unwrap_err()
        .text()
        .contains("more than one table"));
    let dup = reader_with(&decl, "#X obj 0 0 table t 3;\n");
    assert!(reader_table(&dup)
        .unwrap_err()
        .text()
        .contains("2 tables are named `t`"));
    // The control layer reads a short `#X array` and a sizeless `table` (100 points) as Pd does, so a control
    // `tabread` of either agrees.
    let ctl = reader_with(&array_decl("5", "1 2"), "#X obj 0 0 tabread t;\n");
    assert_eq!(reader_table(&ctl).unwrap(), vec![1.0, 2.0, 0.0, 0.0, 0.0]);
    let ctl_table = reader_with("#X obj 0 0 table t;\n", "#X obj 0 0 tabread t;\n");
    assert_eq!(reader_table(&ctl_table).unwrap(), vec![0.0; 100]);
    let ctl_same = reader_with(&decl, "#X obj 0 0 tabread t;\n");
    assert_eq!(reader_table(&ctl_same).unwrap(), TAB.to_vec());
}

/// hvcc mode lowers this patch with hvcc's readers (hvtabread_tests.rs), not
/// with Pd's: at index 1.5 hvcc's linear tabread4~ and Pd's 4-point one differ.
#[test]
fn hvcc_mode_lowers_hvccs_readers() {
    let ctx = Context::create();
    let p = pp(
        &const_patch("1.5", "0", &array_decl("7", TAB_A)),
        pdparse::CompatMode::Hvcc,
    );
    build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("hvcc mode lowers");
    assert!(!same(
        hv_tabsig_ref(&TAB, true, 1.5),
        tabsig_ref(&TAB, true, 1.5, 0.0)
    ));
}
