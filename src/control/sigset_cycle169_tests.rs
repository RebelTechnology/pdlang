//! Cycle 169 (w1-sigset, D5 / B-OP10 step 3d, second part): a constant `set NAME` from a message box wired to a signal
//! `tabread~` / `tabread4~`'s inlet 0 re-targets it in libpd / pdlang mode (pure-data f009fd8d src/d_array.c
//! `tabread_tilde_set` / `tabread4_tilde_set` look the table up at the `set`). The reader's tables are its own and each
//! table such a `set` names (`pd_tab_set_names`); the queue gives it one selector cell (`q_tabsel_target`, in
//! `QueuePlan::tabo_cells`) holding 0 (its own table) or the table's position in that list, and the sample loop picks the
//! table by it (slice0 eval/tabsig.rs `tabsig_read_sel`). Here: the cell follows the `set`s on the queue's reference
//! machine, the JIT of the ctx module reads the table the cell names sample for sample, and every shape not built is
//! refused with a text naming the box. The renders against libpd: harness/evidence/sigset-cycle169/RESULTS.md.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Two arrays, `ta` (4 points) and `tb` (7 points), as graph sub-patches (two nodes, after the objects).
const ARRAYS: &str = "#N canvas 0 0 450 250 (subpatch) 0;\n#X array ta 4 float 3;\n#A 0 0.5 -0.25 0.75 0.1;\n\
     #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#N canvas 0 0 450 250 (subpatch) 0;\n\
     #X array tb 7 float 3;\n#A 0 -0.8 0.2 0.7 -0.1 0.4 -0.6 0.3;\n#X coords 0 1 7 -1 200 140 1 0 0;\n\
     #X restore 0 0 graph;\n";

fn pp(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

fn refusal(text: &str, mode: CompatMode) -> String {
    match build(&pp(text, mode)) {
        Err(e) => e,
        Ok(_) => {
            // Not refused by the control plan: the whole lowering, as the driver does it.
            let ctx = inkwell::context::Context::create();
            crate::slice0::build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None)
                .err()
                .unwrap_or_else(|| panic!("lowered: {text}"))
        }
    }
}

/// `sig~ 5 -> READER ta -> dac~` (nodes 0-2); a loadbang (3) and a metro (4) counter (5-7) alternating `set tb` (9) and
/// `set ta` (10) into the reader (`sel 0 1`, 8); then `extra` objects from node 11 on, and the two arrays.
fn patch(reader: &str, extra: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 5;\n#X obj 0 0 {reader} ta;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 2;\n#X obj 0 0 sel 0 1;\n\
         #X msg 0 0 set tb;\n#X msg 0 0 set ta;\n{extra}{ARRAYS}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 5 1;\n#X connect 5 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
         #X connect 8 1 10 0;\n#X connect 9 0 1 0;\n#X connect 10 0 1 0;\n{edges}"
    )
}

/// Four objects that put a patch on the run-time queue (a message-driven `tabwrite~` over an unread table `zz`): a
/// `sig~` and the `tabwrite~` it records, a `bang` message box and the table; `qon(b)` wires them for a first node `b`
/// (the loadbang, node 3, sends the bang).
const QON: &str =
    "#X obj 0 0 sig~ 1;\n#X obj 0 0 tabwrite~ zz;\n#X msg 0 0 bang;\n#X obj 0 0 table zz 4;\n";

fn qon(b: usize) -> String {
    format!(
        "#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect 3 0 {} 0;\n",
        b,
        b + 1,
        b + 2,
        b + 1,
        b + 2
    )
}

/// The reader's selector cell value after each of the first `n` samples, on the queue's reference machine.
fn cell_trace(p: &Patch, n: u64) -> Vec<f32> {
    let plan = build(p).expect("lowers").expect("engaged");
    let q = plan.queue.expect("a run-time queue plan");
    let rd = p
        .nodes
        .iter()
        .find(|n| n.name == "tabread~" || n.name == "tabread4~")
        .expect("reader")
        .index;
    let (_, c) = *q
        .tabo_cells
        .iter()
        .find(|(node, _)| *node == rd)
        .expect("the reader has a selector cell");
    q.run_cell(48000.0, n, c).0
}

#[test]
fn the_selector_cell_follows_the_sets() {
    for mode in PD_MODES {
        for cls in ["tabread~", "tabread4~"] {
            let p = pp(&patch(cls, "", ""), mode);
            let t = cell_trace(&p, 600);
            assert_eq!(t[0], 0.0, "{mode:?} {cls}: starts on its own table");
            assert!(t.contains(&1.0), "{mode:?} {cls}: `set tb` stores 1");
            assert!(
                t.windows(2).any(|w| w[0] == 1.0 && w[1] == 0.0),
                "{mode:?} {cls}: `set ta` stores 0 again"
            );
            assert!(
                t.iter().all(|v| *v == 0.0 || *v == 1.0),
                "{mode:?} {cls}: {t:?}"
            );
        }
    }
}

/// The ctx module over `n` samples: both dac~ channels' left.
fn run(p: &Patch, n: usize) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = inkwell::context::Context::create();
    let m = crate::slice0::build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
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
    let mut l = Vec::with_capacity(n);
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
    }
    l.truncate(n);
    l
}

/// The JIT reads the table the cell names, every sample: index 5 clamps to point 3 of `ta` (0.1) and reads point 5 of `tb`
/// (-0.6) for `tabread~`; the two readings differ for `tabread4~` too, and each sample equals the reading of the table
/// its cell holds.
#[test]
fn the_jit_reads_the_table_the_cell_names() {
    const N: usize = 6 * 64;
    for mode in PD_MODES {
        let p = pp(&patch("tabread~", "", ""), mode);
        let cell = cell_trace(&p, N as u64);
        let out = run(&p, N);
        for s in 0..N {
            let want = if cell[s] == 0.0 { 0.1f32 } else { -0.6f32 };
            assert_eq!(
                out[s].to_bits(),
                want.to_bits(),
                "{mode:?} tabread~ @{s}: cell {}",
                cell[s]
            );
        }
        assert!(cell.contains(&1.0) && cell.contains(&0.0));
        let p = pp(&patch("tabread4~", "", ""), mode);
        let cell = cell_trace(&p, N as u64);
        let out = run(&p, N);
        let (mut a, mut b) = (None, None);
        for s in 0..N {
            let slot = if cell[s] == 0.0 { &mut a } else { &mut b };
            match slot {
                None => *slot = Some(out[s].to_bits()),
                Some(v) => assert_eq!(*v, out[s].to_bits(), "{mode:?} tabread4~ @{s}"),
            }
        }
        assert_ne!(
            a.expect("own table read"),
            b.expect("`tb` read"),
            "{mode:?}: two tables, two readings"
        );
    }
}

#[test]
fn the_candidate_list_is_the_own_table_then_each_set_name() {
    let p = pp(&patch("tabread~", "", ""), CompatMode::Libpd);
    let n = p
        .nodes
        .iter()
        .find(|n| n.name == "tabread~")
        .expect("reader");
    assert_eq!(
        pd_tab_set_names(&p, n),
        Ok(vec!["ta".to_string(), "tb".to_string()])
    );
    assert!(q_tabsel_target(&p, n));
    for id in [9usize, 10] {
        assert!(pd_sigset_box(&p, p.node(id).expect("box")), "box {id}");
    }
    // hvcc mode never makes the reader a target.
    let h = pp(&patch("tabread~", "", ""), CompatMode::Hvcc);
    let n = h
        .nodes
        .iter()
        .find(|n| n.name == "tabread~")
        .expect("reader");
    assert!(!q_tabsel_target(&h, n));
}

/// Every shape not built is refused, its text naming the box (the reader or the message box).
#[test]
fn each_unbuilt_shape_is_refused_naming_the_box() {
    let cases: Vec<(String, &str)> = vec![
        // A `set` with no argument.
        (
            patch("tabread~", "#X msg 0 0 set;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
            "with a `set` with no argument (message box node 11",
        ),
        // A `set` whose argument is not one constant plain symbol: a `$1`, then two atoms.
        (
            patch("tabread~", "#X msg 0 0 set \\$1;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
            "with a `set` whose argument is not one constant plain symbol (message box node 11",
        ),
        (
            patch("tabread~", "#X msg 0 0 set ta tb;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
            "with a `set` whose argument is not one constant plain symbol (message box node 11",
        ),
        // A `set` naming no table of the patch.
        (
            patch("tabread4~", "#X msg 0 0 set nosuch;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
            "with a `set` naming `nosuch`, no table of the patch (message box node 11",
        ),
        // A candidate table that `array size` resizes.
        (
            patch(
                "tabread~",
                "#X msg 0 0 2;\n#X obj 0 0 array size tb;\n",
                "#X connect 3 0 11 0;\n#X connect 11 0 12 0;\n",
            ),
            "re-targeted by a `set` over table `tb`, which `array size` resizes at run time",
        ),
        // A candidate table a `tabwrite~` writes.
        (
            patch(
                "tabread~",
                "#X obj 0 0 sig~ 1;\n#X obj 0 0 tabwrite~ tb;\n#X msg 0 0 bang;\n",
                "#X connect 11 0 12 0;\n#X connect 3 0 13 0;\n#X connect 13 0 12 0;\n",
            ),
            "which a `tabwrite~` writes (a re-targeted reader over a `tabwrite~` table is not built)",
        ),
        // A float into the reader, from a message box (the cycle-168 coupling text), and a `set` relayed by a `t a`.
        (
            patch(
                "tabread~",
                &format!("#X msg 0 0 3;\n{QON}"),
                &format!("#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n{}", qon(12)),
            ),
            "`tabread~` (node 1): a patch with a message-driven `tabwrite~` is lowered on the run-time queue",
        ),
        (
            patch(
                "tabread~",
                &format!("#X obj 0 0 t a;\n{QON}"),
                &format!("#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n{}", qon(12)),
            ),
            "`tabread~` (node 1): a patch with a message-driven `tabwrite~` is lowered on the run-time queue",
        ),
        // A `set` box that also feeds a control box is not a re-targeting box.
        (
            patch(
                "tabread~",
                &format!("#X obj 0 0 tabread ta;\n{QON}"),
                &format!("#X connect 9 0 11 0;\n{}", qon(12)),
            ),
            "`tabread~` (node 1): a patch with a message-driven `tabwrite~` is lowered on the run-time queue",
        ),
    ];
    for mode in PD_MODES {
        for (text, want) in &cases {
            let e = refusal(text, mode);
            assert!(e.contains(want), "{mode:?}: want `{want}` in `{e}`");
        }
    }
}
