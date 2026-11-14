//! Cycle 158 (w1-mtab, D5 / B-OP10 step 3 second half, B88): tables written at run time in libpd / pdlang mode. A
//! control `tabwrite NAME` (pure-data f009fd8d src/d_array.c:912-967) and `array set NAME [ONSET]` (src/x_array.c:
//! 663-683) write a run of queue cells holding Pd's load-time contents; a control `tabread NAME` (d_array.c:793-859)
//! and `array size NAME` read it (qsim.rs `QSim::pd_tab_q`, `pd_array_set_q`). Run here through `desugar_gui` and
//! `ControlPlan::build` on the queue's reference machine and through the JIT of the ctx module. Every shape not built is
//! refused with a text naming it; hvcc mode is unchanged. The renders against libpd:
//! harness/evidence/mtab-cycle158/RESULTS.md.
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

fn queue(p: &Patch) -> QueuePlan {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The values the queue plan prints on its reference machine (48 kHz, `samples`), as `label: atoms`.
fn qprints(p: &Patch, samples: u64) -> Vec<String> {
    queue(p)
        .run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

/// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples (48 kHz, host blocks of 64).
fn jit(p: &Patch, n: usize) -> Vec<f32> {
    use inkwell::context::Context;
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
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

/// The reference machine's per-sample value of the cell the `sig~` at `node` reads.
fn ref_sig(p: &Patch, node: usize, n: usize) -> Vec<f32> {
    let q = queue(p);
    let c = q
        .sig_cells
        .iter()
        .find(|(m, _)| *m == node)
        .map(|(_, c)| *c)
        .expect("a queue-driven sig~");
    q.run_cell(48000.0, n as u64, c).0
}

/// A metro counter `c` (10 ms): `tabwrite tt` stores `2 c` at point `c` (index inlet first), then `tabread tt` reads
/// point `c - 1`, into `print rd` and `sig~` (node 12) -> `dac~`. `TABLE` declares `tt` (node 0).
fn metro_rw(table: &str) -> String {
    format!(
        "{}\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f f;\n\
         #X obj 0 0 * 2;\n#X obj 0 0 tabwrite tt;\n#X obj 0 0 - 1;\n#X obj 0 0 tabread tt;\n#X obj 0 0 print rd;\n\
         #X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 2 7 1;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n#X connect 5 0 8 0;\n#X connect 8 0 9 0;\n\
         #X connect 9 0 10 0;\n#X connect 9 0 12 0;\n#X connect 12 0 13 0;\n",
        table
    )
}

#[test]
fn a_metro_writes_then_tabread_reads_at_run_time() {
    // 4 points: c = 0..5 at 0, 10, .., 50 ms; the index clamps to 0 .. 3 on both sides (c = 4, 5 write point 3).
    let want = ["rd: 0", "rd: 0", "rd: 2", "rd: 4", "rd: 8", "rd: 10"];
    for m in PD_MODES {
        let p = pt(&metro_rw("#X obj 0 0 table tt 4;"), m);
        assert_eq!(qprints(&p, 2880), want, "{:?}", m);
        let q = queue(&p);
        assert_eq!(q.mtabs.len(), 1, "{:?}", m);
        assert_eq!((q.mtabs[0].0.as_str(), q.mtabs[0].2), ("tt", 4), "{:?}", m);
        // The JIT equals the reference machine sample for sample (one sample of delay: dac~ after sig~).
        let r = ref_sig(&p, 12, 2880);
        // The JIT has no host print hook (`pdlang_host_print`): the same patch with `print rd` as a `t f`.
        let pj = pt(
            &metro_rw("#X obj 0 0 table tt 4;").replace("print rd", "t f"),
            m,
        );
        let j = jit(&pj, 2880);
        assert_eq!(&j[..], &r[..], "{:?}", m);
        assert_eq!(j[2879], 10.0, "{:?}", m);
    }
}

#[test]
fn load_time_contents_are_pds() {
    // An `#X array` with 3 of 5 `#A` values (the rest 0); point 2 written at load.
    let arr = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tt 5 float 1;\n#A 0 0.25 -1 2;\n\
               #X coords 0 1 5 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n";
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 9.5 2;\n#X obj 0 0 tabwrite tt;\n\
         #X msg 0 0 0 \\, 1 \\, 2 \\, 3 \\, 4;\n#X obj 0 0 tabread tt;\n#X obj 0 0 print rd;\n#X obj 0 0 r pin;\n\
         #X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n",
        arr
    );
    for m in PD_MODES {
        assert_eq!(
            qprints(&pt(&body, m), 64),
            ["rd: 0.25", "rd: -1", "rd: 9.5", "rd: 0", "rd: 0"],
            "{:?}",
            m
        );
    }
    // `table tt` without a size: 100 points (the index 150 clamps to 99).
    let body = "#X obj 0 0 table tt;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7.25 150;\n\
                #X obj 0 0 tabwrite tt;\n#X msg 0 0 98 \\, 99 \\, 100;\n#X obj 0 0 tabread tt;\n#X obj 0 0 print rd;\n\
                #X obj 0 0 r pin;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n\
                #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for m in PD_MODES {
        let p = pt(body, m);
        assert_eq!(
            qprints(&p, 64),
            ["rd: 0", "rd: 7.25", "rd: 7.25"],
            "{:?}",
            m
        );
        assert_eq!(queue(&p).mtabs[0].2, 100, "{:?}", m);
    }
}

#[test]
fn the_index_is_pds_int_cast_clamped() {
    // `int n = f` (x86 cvttss2si: INT_MIN for NaN and outside the int range), then 0 .. len - 1.
    let cases: [(f32, u32); 11] = [
        (-3.0, 0),
        (-0.5, 0),
        (0.7, 0),
        (2.9, 2),
        (5.0, 5),
        (6.0, 5),
        (77.0, 5),
        (1e10, 0),
        (-1e10, 0),
        (f32::NAN, 0),
        (2147483648.0, 0),
    ];
    for (f, want) in cases {
        assert_eq!(pd_tab_index(6, f), want, "{}", f);
    }
    assert_eq!(pd_tab_index(6, 2147483520.0), 5);
}

#[test]
fn array_set_writes_from_its_onset_cut_at_the_end() {
    let body = "#X obj 0 0 array define tt 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b;\n\
                #X msg 0 0 1.5 2.5 3.5;\n#X obj 0 0 array set tt 2;\n#X msg 0 0 7 8 9 10 11;\n\
                #X obj 0 0 array set tt 7;\n#X msg 0 0 -4;\n#X msg 0 0 4 5;\n#X obj 0 0 array set tt;\n\
                #X msg 0 0 0 \\, 1 \\, 2 \\, 3 \\, 4 \\, 5 \\, 6 \\, 7 \\, 8 \\, 9;\n#X obj 0 0 tabread tt;\n\
                #X obj 0 0 print rd;\n#X obj 0 0 array size tt;\n#X obj 0 0 print sz;\n#X obj 0 0 r pin;\n\
                #X connect 1 0 2 0;\n#X connect 2 4 3 0;\n#X connect 3 0 4 0;\n#X connect 2 3 5 0;\n\
                #X connect 5 0 6 0;\n#X connect 2 2 7 0;\n#X connect 7 0 9 1;\n#X connect 2 2 8 0;\n\
                #X connect 8 0 9 0;\n#X connect 2 1 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 12 0;\n\
                #X connect 2 0 13 0;\n#X connect 13 0 14 0;\n";
    // Outlet 2 feeds `-4` (the onset) and `4 5`: in either order the list goes in at onset 0 (the creation onset, or
    // -4 clamped to 0).
    for m in PD_MODES {
        let got = qprints(&pt(body, m), 64);
        let want: Vec<String> = [4.0f32, 5.0, 1.5, 2.5, 3.5, 0.0, 0.0, 7.0, 8.0, 9.0]
            .iter()
            .map(|v| format!("rd: {}", v))
            .chain(std::iter::once("sz: 10".to_string()))
            .collect();
        assert_eq!(got, want, "{:?}", m);
    }
}

/// A patch with a metro-driven `tabwrite tt` over `table tt 8` plus the extra lines `more` (objects from node 8 on).
fn written(more: &str, edges: &str) -> String {
    format!(
        "#X obj 0 0 table tt 8;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
         #X obj 0 0 tabwrite tt;\n#X obj 0 0 r pin;\n#X obj 0 0 print p;\n{}\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n{}",
        more, edges
    )
}

#[test]
fn each_unbuilt_shape_is_refused_by_name() {
    // Cycle 159 (w1-mtabrange): `array sum` / `get` over a written table are built (mtabrange_cycle159_tests.rs).
    // Cycle 160 (w1-mtabsig): `tabread~` / `tabread4~` over a written table are built (slice0
    // eval/mtabsig_cycle160_tests.rs). Cycle 161 (w1-mtabosc): `tabosc4~` is built too (slice0
    // eval/mtabosc_cycle161_tests.rs); a second writer `tabwrite~` keeps its refusal. Cycle 162 (w1-ctltr4): the
    // control `tabread4` is built (ctltr4_cycle162_tests.rs).
    let cases: [(String, &str); 6] = [
        (
            written(
                "#X obj 0 0 tabwrite~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 1;\n",
                "#X connect 10 0 8 0;\n",
            ),
            "`tabwrite~` (node 8) may write it (a second writer",
        ),
        (
            // Cycle 167 (w1-tabset): a constant `set` from a message box wired to inlet 0 is lowered
            // (tabset_cycle167_tests.rs); one relayed through another box (here a `t a`) keeps the refusal.
            written(
                "#X msg 0 0 set uu;\n#X obj 0 0 table uu 4;\n#X obj 0 0 t a;\n",
                "#X connect 1 0 8 0;\n#X connect 8 0 10 0;\n#X connect 10 0 5 0;\n",
            ),
            "`tabwrite` a `set` naming another table (it re-targets the box at run time) that does not come from a \
             message box wired to its inlet 0",
        ),
        (
            // Cycle 166 (w1-arrsize): a constant resize is lowered (arrsize_cycle166_tests.rs); a run-time one is not.
            written(
                "#X obj 0 0 array size tt;\n",
                "#X connect 6 0 8 0;\n#X connect 8 0 7 0;\n",
            ),
            "`array size`",
        ),
        (
            written("#X obj 0 0 table tt 4;\n", ""),
            // The existing table-namespace check comes first (as in hvcc mode).
            "control table `tt`: a second table of the same name",
        ),
        (
            written("#X obj 0 0 tabwrite;\n", "#X connect 3 0 8 0;\n"),
            "`tabwrite` with no table name",
        ),
        (
            "#X obj 0 0 table tt 70000;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 tabwrite tt;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
                .to_string(),
            "70000 points is more than the 65536 a table written at run time may hold",
        ),
    ];
    for m in PD_MODES {
        for (body, want) in &cases {
            let e = refusal(&pt(body, m));
            assert!(e.contains(want), "{:?}: want `{}` in `{}`", m, want, e);
        }
    }
}

#[test]
fn a_written_table_in_a_signal_subpatch_is_refused() {
    let body = "#X obj 0 0 table tt 8;\n#N canvas 0 0 400 300 s 0;\n#X obj 0 0 inlet~;\n#X obj 0 0 *~ 1;\n\
                #X obj 0 0 outlet~;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 tabwrite tt;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
                #X restore 0 0 pd s;\n#X obj 0 0 osc~ 100;\n\
                #X obj 0 0 dac~;\n#X connect 2 0 1 0;\n#X connect 1 0 3 0;\n";
    for m in PD_MODES {
        let e = refusal(&pt(body, m));
        assert!(
            e.contains("`tabwrite`") && e.contains("inside a signal sub-patch"),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn a_read_only_tabread_clamps_as_pd() {
    // Nothing writes `tt`: its constant contents, the index clamped (hvcc's tabread.pd dropped it out of range).
    let arr = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tt 6 float 1;\n#A 0 0.5 1.5 -2.5 3 4.25 -0.75;\n\
               #X coords 0 1 6 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n";
    let body = format!(
        "{}#X obj 0 0 r Channel-A;\n#X obj 0 0 * 20;\n#X obj 0 0 - 5.5;\n#X obj 0 0 tabread tt;\n\
         #X obj 0 0 print rd;\n#X obj 0 0 loadbang;\n#X msg 0 0 -2 \\, 3.7 \\, 9 \\, 1e+10;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n\
         #X connect 7 0 4 0;\n",
        arr
    );
    for m in PD_MODES {
        let p = pt(&body, m);
        assert_eq!(
            qprints(&p, 64),
            ["rd: 0.5", "rd: 3", "rd: -0.75", "rd: 0.5"],
            "{:?}",
            m
        );
        assert!(queue(&p).mtabs.is_empty(), "{:?}", m);
    }
}

#[test]
fn a_bang_into_tabwrite_writes_nothing_and_a_long_list_writes_element_0() {
    // Pd: a bang finds no method (an error, nothing written); `5 1 9` sets x_ft1 = 1 and writes 5 (`obj_list`).
    let body = "#X obj 0 0 table tt 4;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X obj 0 0 tabwrite tt;\n\
                #X msg 0 0 5 1 9;\n#X msg 0 0 0 \\, 1;\n#X obj 0 0 tabread tt;\n#X obj 0 0 print rd;\n\
                #X obj 0 0 r pin;\n#X connect 1 0 2 0;\n#X connect 2 2 3 0;\n#X connect 2 1 4 0;\n\
                #X connect 4 0 3 0;\n#X connect 2 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for m in PD_MODES {
        assert_eq!(qprints(&pt(body, m), 64), ["rd: 0", "rd: 5"], "{:?}", m);
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    // hvcc mode keeps its static `__tabwrite` / `__tabread` and its refusal of `array set`; no run-time table.
    let body = "#X obj 0 0 table tt 4;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7 2;\n\
                #X obj 0 0 tabwrite tt;\n#X msg 0 0 2 \\, 9;\n#X obj 0 0 tabread tt;\n#X obj 0 0 print rd;\n\
                #X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 2 0 5 0;\n\
                #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    let p = pt(body, CompatMode::Hvcc);
    let plan = build(&p).expect("lowers").expect("engaged");
    assert!(plan
        .queue
        .as_ref()
        .map(|q| q.mtabs.is_empty())
        .unwrap_or(true));
    let e = refusal(&pt(
        "#X obj 0 0 array define tt 4;\n#X obj 0 0 loadbang;\n#X msg 0 0 1 2;\n#X obj 0 0 array set tt;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        CompatMode::Hvcc,
    ));
    assert!(e.contains("`array`"), "{}", e);
}
