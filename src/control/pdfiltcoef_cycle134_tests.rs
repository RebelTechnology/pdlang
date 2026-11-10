//! Cycle 134 (w1-pdfiltcoef): under `-fcompat=libpd` / `pdlang` a control float into an inlet of `rpole~` `rzero~`
//! `rzero_rev~` `cpole~` `czero~` `czero_rev~` sets Pd's scalar for that inlet (ignored while the inlet has a signal
//! connection), and a list into `biquad~`'s left inlet sets its coefficients as Pd's `sigbiquad_list` (an unstable pole
//! pair zeroes all five); Pd's `sigbiquad_perform` is the pd-mode kernel. hvcc mode is unchanged. Each pd-mode render is
//! checked bit for bit against an equivalent creation-arg patch (whose kernels match libpd, cycles 123 / 124) or a model of
//! Pd's kernel, on the static (loadbang-only) path and on the run-time queue path (a patch with a `[r]`). The renders vs
//! libpd are in `harness/evidence/pdfiltcoef-cycle134/RESULTS.md`.

use super::*;
use crate::pdparse::CompatMode;
use inkwell::context::Context;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const BS: usize = 64;
const BLOCKS: usize = 20;

fn pp(text: &str, compat: CompatMode) -> Patch {
    let mut p = crate::pdtree::load_patch_file("t.pd", text).expect("loads");
    p.compat = compat;
    p
}

/// `pdlang_render` of BLOCKS blocks of BS samples, JIT-executed, as (L, R) bits.
fn render(p: &Patch) -> (Vec<u32>, Vec<u32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = crate::slice0::build_module_from_graph(&ctx, "m", p)
        .unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * BS * BLOCKS];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, BS as i32, BLOCKS as i32) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in 0..BLOCKS {
        l.extend(out[2 * b * BS..2 * b * BS + BS].iter().map(|x| x.to_bits()));
        r.extend(
            out[2 * b * BS + BS..2 * b * BS + 2 * BS]
                .iter()
                .map(|x| x.to_bits()),
        );
    }
    (l, r)
}

fn refusal(p: &Patch) -> String {
    let ctx = Context::create();
    let r = crate::slice0::build_module_from_graph(&ctx, "m", p).map(|_| ());
    match r {
        Ok(()) => panic!("lowers, expected a refusal"),
        Err(e) => e,
    }
}

/// One filter fed by `phasor~ 200` on inlet 0 and by `[loadbang] -> [<val>(` on inlet `k` (plus, with `queue`, an
/// `[r fc]` into the same message box, which puts the patch on the run-time queue path); both outlets (or outlet 0
/// twice) to the dac~.
fn ctl_patch(obj: &str, k: usize, val: &str, queue: bool) -> String {
    let outs = if obj.starts_with('c') { 1 } else { 0 };
    let mut s = format!(
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 {};\n#X obj 100 10 phasor~ 200;\n\
         #X obj 100 70 {};\n#X obj 100 120 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 {};\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 3 {} 4 1;\n",
        val, obj, k, outs
    );
    if queue {
        s.push_str("#X obj 200 10 r fc;\n#X connect 5 0 1 0;\n");
    }
    s
}

/// The same filter with its creation args and no control at all.
fn arg_patch(obj: &str) -> String {
    let outs = if obj.starts_with('c') { 1 } else { 0 };
    format!(
        "#N canvas 0 0 450 300 10;\n#X obj 100 10 phasor~ 200;\n#X obj 100 70 {};\n#X obj 100 120 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 {} 2 1;\n",
        obj, outs
    )
}

#[test]
fn pd_float_into_coefficient_inlet_is_the_scalar() {
    // (object with its args, inlet, the float, the creation-arg equivalent)
    let cases = [
        ("rpole~ 0.5", 1, "0.9", "rpole~ 0.9"),
        ("rzero~ 0.5", 1, "-0.7", "rzero~ -0.7"),
        ("rzero_rev~ 0.5", 1, "0.25", "rzero_rev~ 0.25"),
        ("cpole~ 0.5 0.3", 2, "0.8", "cpole~ 0.8 0.3"),
        ("cpole~ 0.5 0.3", 3, "-0.4", "cpole~ 0.5 -0.4"),
        ("czero~ 0.5 0.3", 2, "0.8", "czero~ 0.8 0.3"),
        ("czero~ 0.5 0.3", 3, "-0.4", "czero~ 0.5 -0.4"),
        ("czero_rev~ 0.5 0.3", 2, "0.8", "czero_rev~ 0.8 0.3"),
        ("czero_rev~ 0.5 0.3", 3, "-0.4", "czero_rev~ 0.5 -0.4"),
    ];
    for mode in PD_MODES {
        for (obj, k, val, eq) in cases {
            let want = render(&pp(&arg_patch(eq), mode));
            for queue in [false, true] {
                let p = pp(&ctl_patch(obj, k, val, queue), mode);
                let plan = ControlPlan::build(&drop_plain_inlet_messages(&p).0)
                    .expect("plans")
                    .expect("engaged");
                assert_eq!(
                    plan.queue.is_some(),
                    queue,
                    "{:?} {} queue={}",
                    mode,
                    obj,
                    queue
                );
                assert_eq!(
                    render(&p),
                    want,
                    "{:?} {} inlet {} queue={}",
                    mode,
                    obj,
                    k,
                    queue
                );
            }
        }
    }
}

#[test]
fn pd_float_into_inlet0_without_signal_is_the_input_scalar() {
    // rpole~ 0.5 with no signal on inlet 0 and `0.25` into it == `sig~ 0.25` into it.
    let ctl = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.25;\n#X obj 100 70 rpole~ 0.5;\n\
               #X obj 100 120 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
    let sig = "#N canvas 0 0 450 300 10;\n#X obj 100 10 sig~ 0.25;\n#X obj 100 70 rpole~ 0.5;\n#X obj 100 120 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
    for mode in PD_MODES {
        let (l, _) = render(&pp(ctl, mode));
        assert_eq!(render(&pp(ctl, mode)), render(&pp(sig, mode)), "{:?}", mode);
        assert_ne!(
            l[BS * 4],
            0,
            "{:?}: the input scalar reaches the filter",
            mode
        );
    }
}

#[test]
fn pd_float_into_signal_connected_inlet_is_ignored() {
    // Pd ignores the float while a signal is connected (probes s2 / s3): the same render as without the control edge.
    let base = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.2;\n#X obj 100 10 phasor~ 200;\n\
                #X obj 100 70 rpole~ 0.5;\n#X obj 150 40 sig~ 0.7;\n#X obj 100 120 dac~;\n#X connect 4 0 3 1;\n\
                #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 3 0 5 1;\n";
    let with_ctl = format!("{}#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n", base);
    for mode in PD_MODES {
        let p = pp(&with_ctl, mode);
        let (q, w) = drop_plain_inlet_messages(&p);
        assert!(
            !q.edges.iter().any(|e| e.src_node == 1),
            "{:?}: the control edge is dropped",
            mode
        );
        assert_eq!(w.len(), 1, "{:?}: {:?}", mode, w);
        assert!(w[0].contains("as in Pd"), "{}", w[0]);
        assert_eq!(render(&p), render(&pp(base, mode)), "{:?}", mode);
    }
}

#[test]
fn hvcc_mode_still_drops_with_hvcc_text() {
    let p = pp(&ctl_patch("rzero~ 0.5", 1, "0.9", false), CompatMode::Hvcc);
    let (q, w) = drop_plain_inlet_messages(&p);
    assert!(!q.edges.iter().any(|e| e.dst_node == 3 && e.dst_inlet == 1));
    assert!(!q.nodes.iter().any(|n| n.name == "sig~"));
    assert_eq!(w.len(), 1);
    assert!(
        w[0].contains(
            "[rzero~] accepts only signal input. Arguments and control connections are ignored."
        ),
        "{}",
        w[0]
    );
    let p = pp(&ctl_patch("rpole~ 0.5", 1, "0.9", false), CompatMode::Hvcc);
    let (_, w) = drop_plain_inlet_messages(&p);
    assert!(
        w[0].contains("hvcc: the inlet is a plain [inlet~]"),
        "{}",
        w[0]
    );
    // hvcc's biquad~ still refuses a message into it, with the static path's text.
    let e = refusal(&pp(
        &ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, "0.5 -0.2 0.7", false),
        CompatMode::Hvcc,
    ));
    assert!(
        e.contains("a message edge into a signal-only object is not supported"),
        "{}",
        e
    );
}

/// Pd's `sigbiquad_perform` on `x` with Pd's coefficients (the libpd.a order, PD_BIGORSMALL flush of w).
fn pd_biquad_model(x: &[f32], c: [f32; 5]) -> Vec<u32> {
    let [fb1, fb2, ff1, ff2, ff3] = c;
    let (mut last, mut prev) = (0.0f32, 0.0f32);
    let mut out = Vec::new();
    for &v in x {
        let mut w = v + fb1 * last + fb2 * prev;
        let b = w.to_bits();
        let o = if ((b >> 1) ^ b) & 0x2000_0000 == 0 {
            w = 0.0;
            ff2 * last + ff3 * prev
        } else {
            (ff2 * last + ff3 * prev) + ff1 * w
        };
        out.push(o.to_bits());
        prev = last;
        last = w;
    }
    out
}

/// `phasor~ 200`'s samples as pdlang renders them (one dac~ channel of a bare phasor~).
fn phasor_samples(mode: CompatMode) -> Vec<f32> {
    let p = "#N canvas 0 0 450 300 10;\n#X obj 100 10 phasor~ 200;\n#X obj 100 120 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 0 0 1 1;\n";
    render(&pp(p, mode))
        .0
        .iter()
        .map(|b| f32::from_bits(*b))
        .collect()
}

#[test]
fn pd_biquad_kernel_is_sigbiquad_perform() {
    for mode in PD_MODES {
        let x = phasor_samples(mode);
        let (l, _) = render(&pp(&arg_patch("biquad~ 0.6 -0.3 0.5 0.2 0.1"), mode));
        assert_eq!(
            l,
            pd_biquad_model(&x, [0.6, -0.3, 0.5, 0.2, 0.1]),
            "{:?}",
            mode
        );
        // An unstable creation pair zeroes all five (sigbiquad_new -> sigbiquad_list): silence.
        let (l, _) = render(&pp(&arg_patch("biquad~ 1.5 0.9 0.1 0.2 0.3"), mode));
        assert!(l.iter().all(|b| *b == 0), "{:?}", mode);
    }
}

#[test]
fn pd_biquad_list_sets_coefficients() {
    // (list, equivalent creation args): full, short (missing atoms 0), unstable (all five 0; both of Pd's branches).
    let cases = [
        ("0.6 -0.3 0.5 0.2 0.1", "biquad~ 0.6 -0.3 0.5 0.2 0.1"),
        ("0.5 -0.2 0.7", "biquad~ 0.5 -0.2 0.7 0 0"),
        ("1.5 0.9 0.1 0.2 0.3", "biquad~ 0 0 0 0 0"),
        ("0.5 -1.2 0.4 0.3 0.2", "biquad~ 0 0 0 0 0"),
    ];
    for mode in PD_MODES {
        for (list, eq) in cases {
            let want = render(&pp(&arg_patch(eq), mode));
            for queue in [false, true] {
                let p = pp(&ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, list, queue), mode);
                let plan = ControlPlan::build(&drop_plain_inlet_messages(&p).0)
                    .expect("plans")
                    .expect("engaged");
                assert!(
                    plan.queue.is_some(),
                    "{:?}: a biquad~ list is a queue target",
                    mode
                );
                assert_eq!(render(&p), want, "{:?} [{}( queue={}", mode, list, queue);
            }
        }
    }
}

#[test]
fn pd_biquad_float_and_bang() {
    for mode in PD_MODES {
        // A float is the input scalar (unused with a signal connected): the coefficients stay.
        let want = render(&pp(&arg_patch("biquad~ 0.1 0.1 1 1 1"), mode));
        let p = pp(&ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, "0.3", true), mode);
        assert_eq!(render(&p), want, "{:?} float", mode);
        // A bang is an empty list (pd_defaultbang): all five coefficients 0.
        let bang = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 100 10 phasor~ 200;\n\
                    #X obj 100 70 biquad~ 0.6 -0.3 0.5 0.2 0.1;\n#X obj 100 120 dac~;\n#X connect 0 0 2 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        let (l, _) = render(&pp(bang, mode));
        assert!(l.iter().all(|b| *b == 0), "{:?} bang", mode);
        // `set` (sigbiquad_set, the filter state) is refused by name.
        let e = refusal(&pp(
            &ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, "set 0.5 0.25", true),
            mode,
        ));
        assert!(e.contains("sigbiquad_set"), "{:?}: {}", mode, e);
    }
}

#[test]
fn pd_biquad_queue_cells_hold_sigbiquad_list_of_args() {
    for mode in PD_MODES {
        let p = pp(
            &ctl_patch(
                "biquad~ 1.5 0.9 0.1 0.2 0.3",
                0,
                "0.6 -0.3 0.5 0.2 0.1",
                true,
            ),
            mode,
        );
        let q = ControlPlan::build(&drop_plain_inlet_messages(&p).0)
            .expect("plans")
            .expect("engaged")
            .queue
            .expect("queue");
        let (_, c) = q.biquad_cells[0];
        assert_eq!(
            &q.cells[c as usize..c as usize + 5],
            &[0.0f32; 5],
            "{:?}",
            mode
        );
        assert!(pd_biquad_stable(0.6, -0.3));
        assert!(!pd_biquad_stable(1.5, 0.9));
        assert!(!pd_biquad_stable(f32::NAN, 0.0));
        assert!(pd_biquad_stable(0.0, -1.0) && !pd_biquad_stable(0.0, -1.0000001));
    }
}
