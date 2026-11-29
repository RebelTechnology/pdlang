//! libpd / pdlang mode `clip~` with its bounds in either order (`Signal::PdClip`): Pd's `clip_perform` is
//! `CLIP_DO(f, lo, hi) = f < lo ? lo : f > hi ? hi : f` (`src/d_math.c` 38-39), so with `lo > hi` a sample at or over
//! `lo` gives `hi`, where hvcc's `min~` / `max~` nest gives `lo`. Constant bounds and bounds set by floats (the
//! message-driven `sig~` of `expand_clip_controls`), at the root and inside a `block~` region, against a Rust model of
//! `CLIP_DO`; hvcc mode keeps the nest. The gated rows against libpd are the compliance suite's `p334` rows
//! (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p334*`) and, for a NaN and signed zeros, its `p348` rows
//! (`tests/patches/vanobj/p348*`).

use crate::lower::pdosc_cycle105_tests::ir;
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Pd's `CLIP_DO(f, lo, hi)` (`src/d_math.c` 38-39).
fn clip_do(f: f32, lo: f32, hi: f32) -> f32 {
    if f < lo {
        lo
    } else if f > hi {
        hi
    } else {
        f
    }
}

/// `osc~ 330 -> <clip> -> dac~` (both channels) at the root, with `r lo` / `r hi` into the box's inlets 1 / 2 when
/// `ctl`; `<clip>` empty is the bare `osc~ 330 -> dac~` (the reference input).
fn root(clip: &str, ctl: bool) -> String {
    let mut s =
        String::from("#N canvas 0 0 900 700 10;\n#X obj 10 10 osc~ 330;\n#X obj 10 130 dac~;\n");
    if clip.is_empty() {
        s.push_str("#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n");
        return s;
    }
    s.push_str(&format!("#X obj 10 70 {};\n", clip));
    s.push_str("#X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X connect 2 0 1 1;\n");
    if ctl {
        s.push_str(
            "#X obj 200 10 r lo;\n#X obj 300 10 r hi;\n#X connect 3 0 2 1;\n#X connect 4 0 2 2;\n",
        );
    }
    s
}

/// `osc~ 330 -> pd r -> dac~` (both channels), the sub-patch `inlet~ -> <clip> -> outlet~` reblocked by `block~ 256`,
/// with `r lo` / `r hi` inside it into the box's inlets 1 / 2 when `ctl`.
fn region(clip: &str, ctl: bool) -> String {
    let mut inner = format!(
        "#X obj 10 10 inlet~;\n#X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 256;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        clip
    );
    if ctl {
        inner.push_str(
            "#X obj 200 10 r lo;\n#X obj 300 10 r hi;\n#X connect 4 0 1 1;\n#X connect 5 0 1 2;\n",
        );
    }
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n{}#X restore 10 50 pd r;\n\
         #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        inner
    )
}

/// The left and right channels of `text` in `mode`, JIT-run through the ctx ABI for `nblk` blocks of 64 frames at
/// 48 kHz; `events` are host floats `(block, receiver, value)` sent before that block's `pdlang_process`.
fn run(
    text: &str,
    mode: CompatMode,
    events: &[(usize, &str, f32)],
    nblk: usize,
) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in 0..nblk {
        for (_, name, v) in events.iter().filter(|e| e.0 == b) {
            let s = send.as_ref().expect("the patch takes host messages");
            let h = pdlang_control::control::hv_hash_str(name);
            let rc = unsafe { s.call(cp, h, 0.0, [*v].as_ptr(), 1) };
            assert_eq!(rc, 1, "send {} {}: queued", name, v);
        }
        let mut out = vec![0f32; 128];
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (l, r)
}

/// The `(lo, hi)` in force at block `b`: `init`, then every event at a block up to `b`, in order.
fn bounds_at(init: (f32, f32), events: &[(usize, &str, f32)], b: usize) -> (f32, f32) {
    let mut v = init;
    for (k, name, x) in events {
        if *k <= b {
            if *name == "lo" {
                v.0 = *x;
            } else {
                v.1 = *x;
            }
        }
    }
    v
}

#[test]
fn a_constant_clip_with_its_bounds_in_any_order_gives_clip_do_at_the_root() {
    // `clip~ 0.25` is `[0.25, 0]` (Pd's missing upper bound is 0), `clip~ 0.3 0.3` equal bounds.
    let cases: [(&str, f32, f32); 5] = [
        ("clip~ 0.5 -0.25", 0.5, -0.25),
        ("clip~ 0.25", 0.25, 0.0),
        ("clip~ 0.3 0.3", 0.3, 0.3),
        ("clip~ -0.5 0.5", -0.5, 0.5),
        ("clip~ 1 -1", 1.0, -1.0),
    ];
    for mode in MODES {
        let (x, _) = run(&root("", false), mode, &[], 40);
        for (clip, lo, hi) in cases {
            let (l, r) = run(&root(clip, false), mode, &[], 40);
            let want: Vec<f32> = x.iter().map(|f| clip_do(*f, lo, hi)).collect();
            assert_eq!(l, want, "{:?} {}", mode, clip);
            assert_eq!(l, r, "{:?} {}", mode, clip);
        }
    }
}

#[test]
fn a_constant_clip_is_clip_do_in_the_pd_modes() {
    // The pd modes lower `CLIP_DO`'s compare-and-select for constant bounds in order, equal or out of order (the
    // nest's `minnum` / `maxnum` differ from it for a NaN and a signed zero); hvcc mode builds the min / max nest.
    let has = |ir: &str, what: &str| ir.contains(what);
    let clips = ["clip~ -0.5 0.5", "clip~ 0 0", "clip~ 0.5 -0.25"];
    for mode in MODES {
        for clip in clips {
            let t = ir(&root(clip, false), mode);
            assert!(has(&t, "pdclip"), "{:?} {}", mode, clip);
            assert!(
                !has(&t, "llvm.minnum.f32") && !has(&t, "llvm.maxnum.f32"),
                "{:?} {}",
                mode,
                clip
            );
        }
    }
    for clip in clips {
        let hv = ir(&root(clip, false), CompatMode::Hvcc);
        assert!(
            has(&hv, "llvm.minnum.f32") && has(&hv, "llvm.maxnum.f32"),
            "{}",
            clip
        );
        assert!(!has(&hv, "pdclip"), "{}", clip);
    }
}

#[test]
fn float_bounds_follow_clip_do_in_either_order_at_the_root() {
    // Host floats into the bounds of `clip~ -1 1`: out of order at the start, in order at block 10, the upper bound
    // under the lower one again at block 20, the lower bound over it at block 30 (each read at the block start).
    let events: [(usize, &str, f32); 6] = [
        (0, "lo", 0.5),
        (0, "hi", -0.25),
        (10, "hi", 0.5),
        (10, "lo", -0.25),
        (20, "hi", -0.5),
        (30, "lo", 0.75),
    ];
    for mode in MODES {
        let (x, _) = run(&root("", false), mode, &[], 40);
        let (l, r) = run(&root("clip~ -1 1", true), mode, &events, 40);
        for (i, (got, f)) in l.iter().zip(&x).enumerate() {
            let (lo, hi) = bounds_at((-1.0, 1.0), &events, i / 64);
            assert_eq!(
                *got,
                clip_do(*f, lo, hi),
                "{:?} sample {} ({}, {})",
                mode,
                i,
                lo,
                hi
            );
        }
        assert_eq!(l, r, "{:?}", mode);
    }
}

#[test]
fn float_bounds_follow_clip_do_in_a_region() {
    // `block~ 256` delivers its window 256 - 64 frames late; the bounds are set before the first block, in either
    // order of the two floats, out of order and in order.
    let sets: [[(usize, &str, f32); 2]; 3] = [
        [(0, "lo", 0.5), (0, "hi", -0.25)],
        [(0, "hi", -0.25), (0, "lo", 0.5)],
        [(0, "hi", 0.75), (0, "lo", -0.5)],
    ];
    for mode in MODES {
        let (x, _) = run(&root("", false), mode, &[], 40);
        for events in &sets {
            let (lo, hi) = bounds_at((-1.0, 1.0), events, 0);
            let (l, r) = run(&region("clip~ -1 1", true), mode, events, 40);
            let want: Vec<f32> = x[..l.len() - 192]
                .iter()
                .map(|f| clip_do(*f, lo, hi))
                .collect();
            assert_eq!(l[192..].to_vec(), want, "{:?} {:?}", mode, events);
            assert_eq!(l, r, "{:?}", mode);
        }
    }
}

#[test]
fn a_constant_clip_out_of_order_gives_clip_do_in_a_region() {
    for mode in MODES {
        let (x, _) = run(&root("", false), mode, &[], 40);
        for (clip, lo, hi) in [
            ("clip~ 0.5 -0.25", 0.5f32, -0.25f32),
            ("clip~ 0.25", 0.25, 0.0),
        ] {
            let (l, _) = run(&region(clip, false), mode, &[], 40);
            let want: Vec<f32> = x[..l.len() - 192]
                .iter()
                .map(|f| clip_do(*f, lo, hi))
                .collect();
            assert_eq!(l[192..].to_vec(), want, "{:?} {}", mode, clip);
        }
    }
}

#[test]
fn a_signal_into_a_bound_keeps_its_refusal() {
    // Pd does not connect a signal outlet to `clip~`'s float inlets; only the front end's own `sig~` is read there.
    let t = "#N canvas 0 0 900 700 10;\n#X obj 10 10 osc~ 330;\n#X obj 10 70 clip~ -1 1;\n#X obj 10 130 dac~;\n\
             #X obj 200 10 sig~ 0.25;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 1;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
        let ctx = Context::create();
        let mut patch = pdlang_front::pdtree::parse_patch_file("t.pd", t).expect("parses");
        patch.compat = mode;
        let Err(e) = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None) else {
            panic!("{:?}: built", mode);
        };
        assert!(
            e.contains("clip~ (node 1) control inlet 1 is connected (from node 3)"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
