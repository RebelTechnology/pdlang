//! Cycle 160 (w1-mtabsig, D5 / B-OP10 step 3 part 3a, B88): the pd-mode `tabread~` / `tabread4~` over a table a
//! control `tabwrite` / `array set` writes at run time read the table's queue cells (eval/tabsig.rs `mtab_buf`). The
//! JIT of the ctx module against `tabsig_ref` on the table's contents at each sample as the queue's reference machine
//! holds them (`QueuePlan::run_cell` of each point's cell), sample for sample in both pd modes; the contents by hand
//! after load-time writes; every shape still refused, by its text; hvcc mode unchanged. The renders against libpd:
//! 35ea9b65:harness/evidence/mtabsig-cycle160/RESULTS.md.
use super::tabsig::*;
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

/// The table's load-time points (7, an `#X array` with `#A` contents).
const TAB_A: &str = "0.11 -0.52 0.93 0.31 -0.74 0.27 0.66";

/// Indices at the clamps, fractions and the int-range edges.
const IDX: [&str; 14] = [
    "-3e+09", "-7", "-1", "-0.5", "0", "0.25", "1.5", "2.75", "3.999", "4.01", "5.5", "6.5", "100",
    "3e+09",
];

const N: usize = 6 * 64;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// Both dac~ channels of `p` over `n` samples (48 kHz, host blocks of 64).
fn run(p: &Patch, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    l.truncate(n);
    r.truncate(n);
    (l, r)
}

/// `[sig~ x]` -> `tabread~ t` -> dac~ left, `[sig~ x]` -> `tabread4~ t` (onset `[sig~ o]`) -> dac~ right, over the
/// 7-point `#X array t` (node 5); `writers` from node 6 on.
fn patch(x: &str, o: &str, writers: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 sig~ {o};\n#X obj 0 0 tabread~ t;\n\
         #X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n#N canvas 0 0 450 250 (subpatch) 0;\n#X array t 7 float 3;\n\
         #A 0 {TAB_A};\n#X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n{writers}\
         #X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n"
    )
}

/// A metro (1 ms) counter `c`: `tabwrite t` stores `0.37 c` at point `c % 7` (the index inlet first); and at load
/// `array set t` writes `0.5 -0.5 0.25` from point 0.
const METRO: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f;\n\
     #X obj 0 0 % 7;\n#X obj 0 0 * 0.37;\n#X obj 0 0 tabwrite t;\n#X msg 0 0 0.5 -0.5 0.25;\n#X obj 0 0 array set t;\n\
     #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 8 1;\n#X connect 8 0 10 0;\n\
     #X connect 10 1 11 0;\n#X connect 11 0 13 1;\n#X connect 10 0 12 0;\n#X connect 12 0 13 0;\n\
     #X connect 6 0 14 0;\n#X connect 14 0 15 0;\n";

/// Load-time writes only: `tabwrite t` stores -2 at point 4 and `array set t` writes `1 2` from point 5.
const LOAD: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 4;\n#X msg 0 0 -2;\n\
     #X obj 0 0 tabwrite t;\n#X msg 0 0 1 2;\n#X obj 0 0 array set t;\n#X msg 0 0 5;\n\
     #X connect 6 0 7 0;\n#X connect 7 3 8 0;\n#X connect 8 0 10 1;\n#X connect 7 2 9 0;\n#X connect 9 0 10 0;\n\
     #X connect 7 1 13 0;\n#X connect 13 0 12 1;\n#X connect 7 0 11 0;\n#X connect 11 0 12 0;\n";

fn num(s: &str) -> f32 {
    s.parse::<f64>().unwrap() as f32
}

/// The table's contents at each of the first `n` samples, as the queue's reference machine holds them.
fn contents(p: &Patch, n: usize) -> Vec<Vec<f32>> {
    let q = pdlang_control::control::ControlPlan::build(&pdlang_control::control::desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    let (_, first, len) = q
        .mtabs
        .iter()
        .find(|(t, _, _)| t == "t")
        .cloned()
        .expect("t is written at run time");
    assert_eq!(len, 7);
    let cols: Vec<Vec<f32>> = (0..len)
        .map(|i| q.run_cell(48000.0, n as u64, first + i).0)
        .collect();
    (0..n)
        .map(|s| cols.iter().map(|c| c[s]).collect())
        .collect()
}

/// DoD 2: each reader over a table a metro `tabwrite` and a load-time `array set` write, against `tabsig_ref` on the
/// contents after the writes at each sample, bit for bit, both pd modes (onset 0: cycle 159's f32 split; else the
/// double split).
#[test]
fn readers_over_a_written_table_equal_the_model() {
    for mode in MODES {
        for (k, x) in IDX.iter().enumerate() {
            let o = ["0", "1.25", "-2.5", "0.5"][k % 4];
            let p = pp(&patch(x, o, METRO), mode);
            let tab = contents(&p, N);
            // The writes do move the table (else this test would not tell the cells from the load-time global).
            assert!(
                tab.iter().any(|t| *t != tab[0]),
                "{mode:?}: no write: {:?} .. {:?}",
                tab[0],
                tab[N - 1]
            );
            let (l, r) = run(&p, N);
            for s in 0..N {
                let el = tabsig_ref(&tab[s], false, num(x), 0.0);
                let er = tabsig_ref(&tab[s], true, num(x), num(o));
                assert_eq!(
                    l[s].to_bits(),
                    el.to_bits(),
                    "{mode:?} tabread~ {x} @{s}: {} vs {el}",
                    l[s]
                );
                assert_eq!(
                    r[s].to_bits(),
                    er.to_bits(),
                    "{mode:?} tabread4~ {x}+{o} @{s}: {} vs {er}",
                    r[s]
                );
            }
        }
    }
}

/// Load-time writes, by hand: the table is `0.11 -0.52 0.93 0.31 -2 1 2` from the first sample on.
#[test]
fn load_time_writes_by_hand() {
    let want = [0.11f32, -0.52, 0.93, 0.31, -2.0, 1.0, 2.0];
    for mode in MODES {
        for (i, w) in want.iter().enumerate() {
            let p = pp(&patch(&format!("{}", i), "0", LOAD), mode);
            assert_eq!(
                contents(&p, 64)[0],
                want.to_vec(),
                "{mode:?}: reference machine"
            );
            let (l, _) = run(&p, 64);
            assert!(
                l.iter().all(|v| v.to_bits() == w.to_bits()),
                "{mode:?} point {i}: {} vs {w}",
                l[0]
            );
        }
        // tabread4~ at 4.5: a b c d = points 3..6 = 0.31 -2 1 2.
        let p = pp(&patch("4.5", "0", LOAD), mode);
        let (_, r) = run(&p, 64);
        let e = tabsig_ref(&want, true, 4.5, 0.0);
        assert!(
            r.iter().all(|v| v.to_bits() == e.to_bits()),
            "{mode:?}: {} vs {e}",
            r[0]
        );
    }
}

/// A table written at run time by `tabwrite tt` (node 5) from a metro, plus `more` (objects from node 8 on).
fn written(more: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 table tt 8;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 tabwrite tt;\n#X obj 0 0 r pin;\n#X obj 0 0 print p;\n{}\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n{}",
        more, edges
    )
}

fn refusal(text: &str, mode: pdparse::CompatMode) -> String {
    let ctx = Context::create();
    let e = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).err();
    e.unwrap_or_else(|| panic!("lowered: {text}"))
}

/// DoD 2: every shape still not built over a table written at run time is refused, its text naming it.
#[test]
fn each_unbuilt_shape_keeps_its_refusal() {
    let sig = "#X obj 0 0 dac~;\n#X obj 0 0 sig~ 1;\n";
    // Cycle 161 (w1-mtabosc): `tabosc4~` / `tabplay~` over a written table are built (mtabosc_cycle161_tests.rs).
    let cases: Vec<(String, String)> = vec![
        (
            written("#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n", "#X connect 8 0 9 0;\n"),
            // `tabreceive~` is lowered over a read-only table only: over a table a control `tabwrite` writes at run
            // time the refusal names `tabreceive~` and the written table.
            "`tabreceive~` (node 8): `tabreceive~` over table `tt`, which `tabwrite` (node 5) writes at run time"
                .to_string(),
        ),
        (
            written(&format!("#X obj 0 0 tabwrite~ tt;\n{sig}"), "#X connect 10 0 8 0;\n"),
            "`tabwrite~` (node 8) may write it (a second writer".to_string(),
        ),
        (
            // A `tabsend~` is lowered over a table only `tabreceive~` reads; as the second writer of a table a control
            // `tabwrite` writes, the control layer's refusal names it and the second writer.
            written(&format!("#X obj 0 0 tabsend~ tt;\n{sig}"), "#X connect 10 0 8 0;\n"),
            "`tabsend~` (node 8) may write it (a second writer".to_string(),
        ),
        (
            written("#X obj 0 0 soundfiler;\n#X msg 0 0 read x.wav tt;\n", "#X connect 9 0 8 0;\n"),
            "`soundfiler`".to_string(),
        ),
        // Cycle 162 (w1-ctltr4): the control `tabread4` over a written table is built (ctltr4_cycle162_tests.rs).
        // `tabread~` / `tabread4~` over a table `array size` resizes are built too (arrsizesig_tests.rs).
        (
            written(
                "#X obj 0 0 tabread~ tt;\n#X obj 0 0 dac~;\n#X msg 0 0 3;\n",
                "#X connect 8 0 9 0;\n#X connect 1 0 10 0;\n#X connect 10 0 8 0;\n",
            ),
            // A float into the reader: a message into a signal object on the queue (plan.rs's queue-coupling text).
            // (Cycle 169, w1-sigset: a constant `set` into it is lowered, sigset_cycle169_tests.rs.)
            "`tabread~` (node 8): a message into this signal object (a `set` or a float into a signal table reader, say) \
             is not lowered in a patch the run-time queue lowers in libpd / pdlang mode"
                .to_string(),
        ),
        (
            // Cycle 167 (w1-tabset): a constant `set` from a message box wired to the `tabwrite` is lowered (control
            // tabset_cycle167_tests.rs); one relayed through a `t a` keeps the refusal.
            written(
                "#X obj 0 0 tabread~ tt;\n#X obj 0 0 dac~;\n#X msg 0 0 set uu;\n#X obj 0 0 table uu 8;\n\
                 #X obj 0 0 t a;\n",
                "#X connect 8 0 9 0;\n#X connect 1 0 10 0;\n#X connect 10 0 12 0;\n#X connect 12 0 5 0;\n",
            ),
            "`tabwrite` a `set` naming another table (it re-targets the box at run time) that does not come from a \
             message box wired to its inlet 0"
                .to_string(),
        ),
    ];
    let mut bad = Vec::new();
    for mode in MODES {
        for (text, want) in &cases {
            let e = refusal(text, mode);
            if !e.contains(want.as_str()) {
                bad.push(format!("{mode:?}: want `{want}` in: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// hvcc mode is unchanged: a `tabread~` over a table a control `tabwrite` writes keeps the walk's class refusal.
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = refusal(&patch("1", "0", METRO), pdparse::CompatMode::Hvcc);
    assert!(e.contains("tabread"), "{e}");
    assert!(!e.contains(TABSIG_REFUSAL), "{e}");
}
