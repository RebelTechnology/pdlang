//! A signal table writer beside a delay line inside a signal sub-patch, in libpd / pdlang mode (`DelayPlan::build_hv_mode`,
//! docs/DESIGN-delay.md section 12): the delay reads take Pd's sort against their writers (`pd_writer_first`), the
//! table readers theirs against the writer (`pd_dsp_order_tab`), and where a signal path couples them -- a delay read
//! into the `tabwrite~`, a `tabread4~` of its table into the `delwrite~` -- the per-sample body follows both. Each
//! coupled shape renders the bits of the same boxes flattened into the root, whose sort is the same, in both creation
//! orders of the delay pair; hvcc mode refuses the shape for its 0 ms `delread~` (hvcc mode's table objects beside a
//! sub-patch delay line: `tabdel_hv_tests.rs`). The renders
//! against libpd: the p335 rows of `tests/cases/vanobj.mk`.

use crate::lower::*;
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The front end the driver uses (`load_patch_file_mode`) under `mode`.
fn loaded(text: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = pdlang_front::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

/// JIT the ctx module and render `n` frames in one call: both channels, left then right.
fn render(p: &Patch, n: usize) -> Vec<f32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("builds");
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
    let mut buf = vec![0u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0.0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    out
}

const TABLE: &str =
    "#N canvas 0 0 1 1 (subpatch) 0;\n#X array t 64 float 0;\n#X restore 0 0 graph;\n";

/// One connection: (from box, outlet, to box, inlet).
type Wire = (usize, usize, usize, usize);

/// The coupled boxes, `wfirst`: Pd sorts the `delwrite~` before the `delread~ d 0` (it reads this tick's samples);
/// else the `delread~` first (a block late). The `tabread4~` of `t` runs before the `tabwrite~ t` in both. `sub`: the
/// boxes inside `[pd sub]`, banged through its `inlet`; else flattened into the root, the metro into the `tabwrite~`.
/// The root reads `t` too (`phasor~ 30 -> *~ 64 -> tabread4~`) into the right channel, sorted before the writer.
fn coupled(wfirst: bool, sub: bool) -> String {
    // (box texts in creation order, connections by box index; the `inlet` / `outlet~` only inside the sub-patch)
    let (boxes, wires): (&[&str], &[Wire]) = if wfirst {
        (
            &[
                "inlet",
                "delread~ d 0",
                "tabwrite~ t",
                "outlet~",
                "phasor~ 50",
                "*~ 64",
                "tabread4~ t",
                "delwrite~ d 100",
                "osc~ 300",
                "+~",
            ],
            &[
                (4, 0, 5, 0),
                (5, 0, 6, 0),
                (6, 0, 9, 0),
                (8, 0, 9, 1),
                (9, 0, 7, 0),
                (1, 0, 2, 0),
                (0, 0, 2, 0),
                (1, 0, 3, 0),
            ],
        )
    } else {
        (
            &[
                "inlet",
                "osc~ 300",
                "delread~ d 0",
                "tabwrite~ t",
                "outlet~",
                "delwrite~ d 100",
                "+~",
                "phasor~ 50",
                "*~ 64",
                "tabread4~ t",
            ],
            &[
                (7, 0, 8, 0),
                (8, 0, 9, 0),
                (9, 0, 6, 0),
                (1, 0, 6, 1),
                (6, 0, 5, 0),
                (2, 0, 3, 0),
                (0, 0, 3, 0),
                (2, 0, 4, 0),
            ],
        )
    };
    let is_let = |b: &str| b == "inlet" || b == "outlet~";
    let mut s =
        String::from("#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 7;\n");
    let wire = |s: &mut String, a: usize, o: usize, b: usize, i: usize| {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    };
    // the root index of each box when flattened (the lets dropped), after loadbang (0) and metro (1)
    let flat: Vec<Option<usize>> = {
        let mut k = 2;
        boxes
            .iter()
            .map(|b| {
                if is_let(b) {
                    None
                } else {
                    k += 1;
                    Some(k - 1)
                }
            })
            .collect()
    };
    let n_inner = boxes.iter().filter(|b| !is_let(b)).count();
    // the root boxes after the coupled ones: the reader chain, the dac~ and the table
    let base = if sub { 3 } else { 2 + n_inner };
    if sub {
        s.push_str("#N canvas 0 0 450 300 sub 0;\n");
        for b in boxes {
            s.push_str(&format!("#X obj 10 10 {};\n", b));
        }
        for &(a, o, b, i) in wires {
            wire(&mut s, a, o, b, i);
        }
        s.push_str("#X restore 10 70 pd sub;\n");
    } else {
        for b in boxes.iter().filter(|b| !is_let(b)) {
            s.push_str(&format!("#X obj 10 10 {};\n", b));
        }
    }
    s.push_str("#X obj 200 80 tabread4~ t;\n#X obj 200 50 *~ 64;\n#X obj 200 20 phasor~ 30;\n#X obj 10 200 dac~;\n");
    s.push_str(TABLE);
    let (tr, ks, ph, dac) = (base, base + 1, base + 2, base + 3);
    wire(&mut s, 0, 0, 1, 0);
    if sub {
        wire(&mut s, 1, 0, 2, 0);
        wire(&mut s, 2, 0, dac, 0);
    } else {
        // the inlet's and the outlet~'s connections go to the metro and the dac~
        for &(a, o, b, i) in wires {
            let src = if boxes[a] == "inlet" {
                Some(1)
            } else {
                flat[a]
            };
            let dst = if boxes[b] == "outlet~" {
                Some(dac)
            } else {
                flat[b]
            };
            if let (Some(x), Some(y)) = (src, dst) {
                wire(&mut s, x, o, y, i);
            }
        }
    }
    wire(&mut s, ph, 0, ks, 0);
    wire(&mut s, ks, 0, tr, 0);
    wire(&mut s, tr, 0, dac, 1);
    s
}

/// The node of class `name`, the one inside the sub-patch when `inner` (else the root one).
fn node(p: &Patch, name: &str, inner: bool) -> NodeId {
    p.nodes
        .iter()
        .find(|n| n.name == name && (n.index.canvas() != 0) == inner)
        .map(|n| n.index)
        .unwrap_or_else(|| panic!("no {} (inner {})", name, inner))
}

/// Pd's order of each coupled shape: the delay pair as its creation order makes it, the table reader inside the
/// sub-patch and the root one before the writer.
#[test]
fn the_coupled_shapes_take_pds_order() {
    for wfirst in [true, false] {
        let p = loaded(&coupled(wfirst, true), CompatMode::Libpd);
        let (dw, dr) = (node(&p, "delwrite~", true), node(&p, "delread~", true));
        assert_eq!(
            super::pd_writer_first(&p, dw, dr),
            Ok(wfirst),
            "wfirst {}",
            wfirst
        );
        let ord = super::pd_dsp_order_tab(&p).expect("Pd's order is modelled");
        let pos = |n: usize| {
            ord.iter()
                .position(|x| *x == NodeId::new(n))
                .expect("scheduled")
        };
        let tw = pos(node(&p, "tabwrite~", true).index());
        assert!(
            pos(node(&p, "tabread4~", true).index()) < tw,
            "wfirst {}",
            wfirst
        );
        assert!(
            pos(node(&p, "tabread4~", false).index()) < tw,
            "wfirst {}",
            wfirst
        );
    }
}

/// Inside the sub-patch each coupled shape renders the bits of its flattened copy, in both pd modes; the two delay
/// orders differ (the reader sorted first reads a block late), and the table is written (the root reader is audible).
#[test]
fn a_coupled_table_writer_beside_a_sub_patch_delay_line_renders_as_flattened() {
    let n = 2048;
    for mode in PD_MODES {
        let mut by_order = Vec::new();
        for wfirst in [true, false] {
            let s = render(&loaded(&coupled(wfirst, true), mode), n);
            let f = render(&loaded(&coupled(wfirst, false), mode), n);
            assert_eq!(s, f, "{:?} wfirst {}", mode, wfirst);
            assert!(
                s[n..].iter().any(|v| *v != 0.0),
                "{:?}: the table is read back",
                mode
            );
            by_order.push(s);
        }
        assert_ne!(by_order[0], by_order[1], "{:?}", mode);
    }
}

/// hvcc mode refuses the coupled shape for its 0 ms `delread~` (hvcc mode lowers only a positive delay time), no
/// longer for the table objects beside the sub-patch delay line (`lower/delay/tabdel_hv_tests.rs`).
#[test]
fn the_coupled_shape_stays_refused_in_hvcc_mode() {
    let ctx = Context::create();
    let p = loaded(&coupled(true, true), CompatMode::Hvcc);
    let e = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None)
        .map(|_| ())
        .expect_err("refused");
    assert!(
        e.text()
            .ends_with("delay time 0 ms must be a positive finite number (unverified otherwise)"),
        "{}",
        e
    );
}
