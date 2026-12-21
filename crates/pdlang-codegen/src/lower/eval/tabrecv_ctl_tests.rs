//! `tabreceive~` over a table a control `tabwrite` / `array set` writes at run time, libpd / pdlang mode (eval/tabsig.rs
//! `pd_tabrecv`, `tabrecv_sample` over `mtab_buf`). Pd's `tabreceive_perform` (src/d_array.c) copies the first
//! `min(points, N)` of the table's current points at each run of its canvas, and a control write lands between DSP
//! ticks, so the output at sample `j` is point `j % 64` of the table as the tick starting at `j - j % 64` holds it, zero
//! past the table's end. The JIT of the ctx module against that model on the table's contents as the queue's reference
//! machine holds them (`QueuePlan::run_cell`); a reblocked canvas's receiver lowers; the shapes still not built keep a
//! refusal naming them; hvcc mode keeps its refusal.
use super::tabreceive_tests::{assert_bits, pp, refusal, MODES};
use crate::lower::*;
use pdlang_control::control::CellId;

/// `tabreceive~ tt` (node 0) into both `dac~` channels (node 1); a metro (1 ms, not a multiple of a tick) counter `c`
/// whose `tabwrite tt` stores `0.37 c` at point `c % m` (nodes 2-9); then `table`, the table `tt` (node 10).
fn written(m: usize, table: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f;\n#X obj 0 0 % {m};\n\
         #X obj 0 0 * 0.37;\n#X obj 0 0 tabwrite tt;\n{table}#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 6 0;\n\
         #X connect 6 1 7 0;\n#X connect 7 0 9 1;\n#X connect 6 0 8 0;\n#X connect 8 0 9 0;\n"
    )
}

/// A 7-point `#X array tt` with load-time contents.
const ARRAY7: &str =
    "#N canvas 0 0 450 250 (subpatch) 0;\n#X array tt 7 float 3;\n#A 0 0.11 -0.52 0.93 0.31 -0.74 \
                      0.27 0.66;\n#X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n";

/// dac~ channel 0 of `p` over `n` samples (48 kHz, host blocks of 64).
fn run(p: &Patch, n: usize) -> Vec<f32> {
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
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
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

/// The table `tt`'s contents at each of the first `n` samples, as the queue's reference machine holds them.
fn contents(p: &Patch, n: usize, len: u32) -> Vec<Vec<f32>> {
    let q = pdlang_control::control::ControlPlan::build(&pdlang_control::control::desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    let (_, first, l) = q
        .mtabs
        .iter()
        .find(|(t, _, _)| t == "tt")
        .cloned()
        .expect("tt is written at run time");
    assert_eq!(l, len);
    let cols: Vec<Vec<f32>> = (0..l)
        .map(|i| q.run_cell(48000.0, n as u64, CellId::new(first + i)).0)
        .collect();
    (0..n)
        .map(|s| cols.iter().map(|c| c[s]).collect())
        .collect()
}

/// A table shorter than the tick (7 points: zeros after them) and longer (100: the first 64 copied), written by a metro
/// `tabwrite` every 48 samples: each tick's output is the table as the tick's start holds it, bit for bit, both pd
/// modes. The writes land between ticks (the contents never change inside a tick), as Pd's scheduler delivers them.
#[test]
fn a_tabreceive_copies_the_control_written_table_as_each_tick_starts() {
    const N: usize = 12 * 64;
    let cases = [
        (written(7, ARRAY7), 7u32),
        (written(100, "#X obj 0 0 table tt 100;\n"), 100),
    ];
    for mode in MODES {
        for (text, len) in &cases {
            let p = pp(text, mode);
            let c = contents(&p, N, *len);
            for s in 0..N {
                assert_eq!(
                    c[s],
                    c[s - s % 64],
                    "{mode:?} len {len}: a write inside tick {}",
                    s / 64
                );
            }
            assert_ne!(c[0], c[N - 1], "{mode:?} len {len}: the table is written");
            let want: Vec<f32> = (0..N)
                .map(|s| {
                    let i = s % 64;
                    if i < *len as usize {
                        c[s - i][i]
                    } else {
                        0.0
                    }
                })
                .collect();
            assert_bits(&run(&p, N), &want, &format!("{mode:?} len {len}"));
        }
    }
}

/// A receiver in a `block~ 256 4 1` canvas over a table a control `tabwrite` writes, the writer at the root or in that
/// canvas, and an `array set` writer: each lowers in both pd modes (the renders against libpd are the
/// `tests/cases/tabrecv.mk` rows).
#[test]
fn a_reblocked_receiver_over_a_control_written_table_lowers() {
    let sub = |inner: &str, inner_e: &str| {
        format!(
            "#N canvas 0 0 450 300 blk 0;\n#X obj 0 0 block~ 256 4 1;\n#X obj 0 0 tabreceive~ tt;\n\
             #X obj 0 0 outlet~;\n#X obj 0 0 inlet;\n{inner}#X connect 1 0 2 0;\n{inner_e}#X restore 0 0 pd blk;\n"
        )
    };
    // Root: loadbang (0), metro (1), the sub (2), dac~ (3), the table (4), then `extra`.
    let root = |s: String, extra: &str, edges: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 3;\n{s}#X obj 0 0 dac~;\n\
             #X obj 0 0 table tt 256;\n{extra}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n{edges}"
        )
    };
    let cases = [
        (
            "writer at the root",
            root(
                sub("", ""),
                "#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 tabwrite tt;\n",
                "#X connect 1 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 5 1;\n#X connect 5 0 7 1;\n\
                 #X connect 5 0 7 0;\n",
            ),
        ),
        (
            "writer in the canvas",
            root(
                sub(
                    "#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 tabwrite tt;\n",
                    "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 6 1;\n\
                     #X connect 4 0 6 0;\n",
                ),
                "",
                "#X connect 1 0 2 0;\n",
            ),
        ),
        (
            "array set in the canvas",
            root(
                sub(
                    "#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 array set tt;\n",
                    "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 6 1;\n\
                     #X connect 4 0 6 0;\n",
                ),
                "",
                "#X connect 1 0 2 0;\n",
            ),
        ),
    ];
    for mode in MODES {
        for (what, text) in &cases {
            let ctx = Context::create();
            let r = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).err();
            if let Some(e) = r {
                panic!("{mode:?} {what}: refused: {e}\n{text}");
            }
        }
    }
}

/// Over a table a control object writes, a second writer of the signal kind (`tabwrite~`, `tabsend~`), a resize and an
/// `array set` with no queue (nothing schedules it) keep their refusals, each naming `tabreceive~` or the writer.
#[test]
fn the_shapes_still_not_built_keep_their_refusals() {
    let w7 = written(7, ARRAY7);
    let cases = [
        (
            "a tabwrite~ second writer",
            w7.replace(
                "#X connect 0 0 1 0;\n",
                "#X obj 0 0 tabwrite~ tt;\n#X obj 0 0 sig~ 1;\n#X connect 0 0 1 0;\n#X connect 12 0 11 0;\n",
            ),
            // (The control writer's check names it first; `pd_mtab_init`'s own text: control/tabreceive_tests.rs.)
            "`tabwrite` over table `tt`: `tabwrite~` (node 11) may write it (a second writer",
        ),
        (
            "a tabsend~ second writer",
            w7.replace(
                "#X connect 0 0 1 0;\n",
                "#X obj 0 0 tabsend~ tt;\n#X obj 0 0 sig~ 1;\n#X connect 0 0 1 0;\n#X connect 12 0 11 0;\n",
            ),
            "`tabwrite` over table `tt`: `tabsend~` (node 11) may write it (a second writer",
        ),
        (
            "an array size resize",
            w7.replace(
                "#X connect 0 0 1 0;\n",
                "#X msg 0 0 9;\n#X obj 0 0 array size tt;\n#X connect 0 0 1 0;\n#X connect 2 0 11 0;\n\
                 #X connect 11 0 12 0;\n",
            ),
            "a `tabreceive~` over a table resized at run time is not built",
        ),
        (
            "an array set on the static schedule",
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 array set tt;\n\
             #X obj 0 0 table tt 64;\n#X connect 0 0 1 0;\n"
                .to_string(),
            "table `tt` is written at run time: `array` writes it (node 2)",
        ),
    ];
    let mut bad = Vec::new();
    for mode in MODES {
        for (what, text, why) in &cases {
            let e = refusal(text, mode);
            if !e.contains(why) {
                bad.push(format!("{mode:?} {what}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// hvcc mode rejects the class over a control-written table as over any table.
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = refusal(&written(7, ARRAY7), pdparse::CompatMode::Hvcc);
    assert!(e.contains("driven by `tabreceive~`"), "{e}");
}
