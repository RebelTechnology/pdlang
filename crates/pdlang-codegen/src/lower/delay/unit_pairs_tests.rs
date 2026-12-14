//! A `delwrite~` / `delread~` pair a block unit's cut tick would split the wrong way is refused by name, and every
//! pair it keeps renders what the same patch without the unit renders (docs/DESIGN-block-unit.md section 2.2). The unit
//! is the test-only identity `block_unit_copy~`.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

const SR: f64 = 48000.0;
const UNIT: &str = "block_unit_copy~";
const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A patch of `objs` (one per line, index = line number, the label of a box is the text before `=`) and `wires` as
/// `(src label, dst label, dst inlet)`, each from outlet 0.
fn patch(objs: &[(&str, String)], wires: &[(&str, &str, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 450 300 12;\n");
    for (i, (_, text)) in objs.iter().enumerate() {
        s.push_str(&format!("#X obj 10 {} {};\n", 10 + 30 * i, text));
    }
    let at = |l: &str| objs.iter().position(|(n, _)| *n == l).expect("a label");
    for (a, b, inlet) in wires {
        s.push_str(&format!("#X connect {} 0 {} {};\n", at(a), at(b), inlet));
    }
    s
}

/// `osc~ 440` into `delwrite~ d 100` and, through the unit when `unit`, into `dac~` left; `delread~ d <ms>` into
/// `dac~` right. The creation order decides Pd's DSP order (d_ugen.c: the list runs from the last created): with
/// `writer_first` the `delread~` is created first and Pd sorts the writer before it, else it is created last and
/// sorted before the writer.
fn pair(ms: &str, writer_first: bool, unit: bool) -> String {
    pair_with(ms, "100", writer_first, unit)
}

/// [`pair_with`] with the unit (writer first) and the `delwrite~` fed by the unit's output instead of the `osc~`: the
/// line's input exists only after the unit runs. Nodes: 0 `delread~`, 1 `osc~`, 2 the unit, 3 `delwrite~`, 4 `dac~`.
fn fed_by_unit(ms: &str, line: &str) -> String {
    pair_with(ms, line, true, true).replace("#X connect 1 0 3 0;", "#X connect 2 0 3 0;")
}

fn pair_with(ms: &str, line: &str, writer_first: bool, unit: bool) -> String {
    let rd = ("r", format!("delread~ d {}", ms));
    let mut objs = vec![
        ("o", "osc~ 440".to_string()),
        ("w", format!("delwrite~ d {}", line)),
    ];
    if unit {
        objs.insert(1, ("u", UNIT.to_string()));
    }
    objs.push(("dac", "dac~".to_string()));
    if writer_first {
        objs.insert(0, rd);
    } else {
        objs.push(rd);
    }
    let mut wires = vec![("o", "w", 0), ("r", "dac", 1)];
    if unit {
        wires.extend([("o", "u", 0), ("u", "dac", 0)]);
    } else {
        wires.push(("o", "dac", 0));
    }
    patch(&objs, &wires)
}

fn module<'c>(ctx: &'c Context, text: &str, mode: CompatMode) -> Result<Module<'c>, Diag> {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    build_ctx_module_from_graph_opts(ctx, "t", &p, None, DEFAULT_MAX_SR)
}

/// JIT the ctx module and render `n` frames in one `pdlang_process` call; returns `(left, right)`.
fn render(text: &str, mode: CompatMode, n: usize) -> (Vec<f32>, Vec<f32>) {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = module(&ctx, text, mode).expect("builds");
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
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    let mut out = vec![0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    (out[..n].to_vec(), out[n..].to_vec())
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// The smallest `k` with `right[t] == left[t - k]` bit for bit over frames 600..1000 (the left channel is the `osc~`).
fn lag(text: &str, mode: CompatMode) -> Option<usize> {
    let (l, r) = render(text, mode, 1024);
    (0..300).find(|k| (600..1000).all(|t| r[t] == l[t - k]))
}

/// The refusal of `text` in `mode`.
fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    module(&ctx, text, mode).expect_err("refused").into_text()
}

/// The patch with the unit renders what the same patch without it renders, and the delay is heard.
fn assert_same(ms: &str, writer_first: bool, mode: CompatMode) {
    for n in [64, 512, 1024] {
        let u = render(&pair(ms, writer_first, true), mode, n);
        let p = render(&pair(ms, writer_first, false), mode, n);
        assert_eq!(bits(&u.0), bits(&p.0), "{:?} {} ms {}: left", mode, ms, n);
        assert_eq!(bits(&u.1), bits(&p.1), "{:?} {} ms {}: right", mode, ms, n);
    }
    let r = render(&pair(ms, writer_first, true), mode, 1024).1;
    assert!(r[600..].iter().any(|x| *x != 0.0), "the delay is audible");
}

#[test]
fn the_creation_order_makes_the_sort_order_libpd_measures() {
    // Without a unit: a reader after its writer reads the same tick (a lag of R samples), a reader before it reads one
    // tick back at least (docs/DESIGN-block-unit.md section 2.2's table).
    for mode in MODES {
        for (ms, wf, rf) in [
            ("0", 0, 64),
            ("0.5", 24, 64),
            ("1", 48, 64),
            ("1.3333333", 64, 64),
            ("2", 96, 96),
        ] {
            assert_eq!(
                lag(&pair(ms, true, false), mode),
                Some(wf),
                "{:?} wf {}",
                mode,
                ms
            );
            assert_eq!(
                lag(&pair(ms, false, false), mode),
                Some(rf),
                "{:?} rf {}",
                mode,
                ms
            );
        }
    }
}

/// A reader after its writer with a delay below a tick: the cut writes the line in its first segment, beside the read,
/// so the patch renders what the same patch without the unit renders (a lag of 0 to 63 samples at 48 kHz), the line
/// shorter than a tick too.
#[test]
fn a_reader_after_its_writer_with_a_delay_below_a_tick_is_built() {
    for mode in MODES {
        for ms in ["0", "0.5", "1", "2", "7.9"] {
            assert_same(ms, true, mode);
        }
        for n in [64, 512] {
            let u = render(&pair_with("10", "1", true, true), mode, n);
            let p = render(&pair_with("10", "1", true, false), mode, n);
            assert_eq!(bits(&u.0), bits(&p.0), "{:?} short line {}: left", mode, n);
            assert_eq!(bits(&u.1), bits(&p.1), "{:?} short line {}: right", mode, n);
        }
    }
}

/// The same pair with the `delwrite~` fed by the unit's output: the line can only be written in the last segment, after
/// every read, so it is refused by name.
#[test]
fn a_reader_after_its_writer_with_a_delay_below_a_tick_is_refused_by_name() {
    for mode in MODES {
        for ms in ["0", "0.5", "1", "2", "7.9"] {
            let e = refusal(&fed_by_unit(ms, "100"), mode);
            // nodes: 0 delread~, 1 osc~, 2 the unit, 3 delwrite~, 4 dac~
            assert!(
                e.starts_with("delread~ (node 0) reads delwrite~ (node 3) in the same tick: Pd runs the writer first, and the delay of "),
                "{:?} {} ms: {}",
                mode,
                ms,
                e
            );
            assert!(
                e.contains("samples at 8000 Hz, below one tick (64 samples); the block unit block_unit_copy~ (node 2) cuts the tick"),
                "{:?} {} ms: {}",
                mode,
                ms,
                e
            );
        }
    }
}

#[test]
fn the_refusal_text_is_pinned() {
    for mode in MODES {
        assert_eq!(
            refusal(&fed_by_unit("1", "100"), mode),
            "delread~ (node 0) reads delwrite~ (node 3) in the same tick: Pd runs the writer first, and the delay of 1 ms is \
             8 samples at 8000 Hz, below one tick (64 samples); the block unit block_unit_copy~ (node 2) cuts the tick and \
             runs every delay read before every delay write, so the read would miss the samples the writer stores in that \
             tick (a delay of at least one tick, or a reader Pd runs before its writer, is built); its `delwrite~` reads \
             the block unit block_unit_copy~ (node 2), so pdlang writes the line in the tick's last segment",
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_delay_line_shorter_than_a_tick_is_refused_too() {
    // `delwrite~ d 1` holds 8 samples at 8 kHz: Pd clamps the reader to the line, below a tick whatever its argument.
    for mode in MODES {
        let e = refusal(&fed_by_unit("10", "1"), mode);
        assert!(
            e.starts_with("delread~ (node 0) reads delwrite~ (node 3) in the same tick")
                && e.contains(" is 8 samples at 8000 Hz"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn the_pairs_the_cut_keeps_render_what_the_uncut_patch_renders() {
    for mode in MODES {
        // a reader Pd runs before its writer reads at least a tick back, whatever its argument
        for ms in ["0", "0.5", "1", "2", "10"] {
            assert_same(ms, false, mode);
        }
        // a delay of at least a tick, at the lowest rate (8 ms is 64 samples at 8 kHz), after the writer too
        for ms in ["8", "10", "20"] {
            assert_same(ms, true, mode);
        }
    }
}

#[test]
fn a_patch_without_a_unit_builds_with_a_short_pair() {
    for mode in MODES {
        for ms in ["0", "0.5", "2"] {
            let ctx = Context::create();
            module(&ctx, &pair(ms, true, false), mode).expect("builds");
        }
    }
}

#[test]
fn a_pair_with_no_reader_in_the_graph_is_not_checked() {
    // The `delread~` feeds nothing, so the cut changes nothing it can see.
    let text = patch(
        &[
            ("r", "delread~ d 1".to_string()),
            ("o", "osc~ 440".to_string()),
            ("u", UNIT.to_string()),
            ("dac", "dac~".to_string()),
            ("w", "delwrite~ d 100".to_string()),
        ],
        &[("o", "w", 0), ("o", "u", 0), ("u", "dac", 0)],
    );
    for mode in MODES {
        let ctx = Context::create();
        module(&ctx, &text, mode).expect("builds");
    }
}
