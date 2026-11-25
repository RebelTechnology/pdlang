//! What a reblocked canvas takes from load time (`lower/unit/loadfix.rs`): a `set` into its `block~` and a float into
//! a signal binop inside it that only load time sends build the same IR (so render the same bits) as the copy with those
//! values written as arguments; a message that can come after load keeps its refusal; the square-root classes run in a
//! region. The gated probes against libpd are `harness/testdata/blockunit-cycle280/` rows `p309*`.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).expect("builds");
    m.verify().expect("verifies");
    m.print_to_string().to_string()
}

fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let r = build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|_| ());
    r.expect_err("refused")
}

/// JIT the ctx module and render `n` frames in one call: the left channel.
fn render(text: &str, mode: CompatMode, n: usize) -> Vec<f32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).expect("builds");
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
    let mut buf = vec![0u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    out[..n].to_vec()
}

/// `osc~ 1234 -> pd r -> dac~`, the sub-patch `inner` (its boxes, then `#X connect` lines); `top` root boxes before the
/// oscillator (node 0 is the first of them, the oscillator follows) and their `#X connect` lines, written after.
fn patch(top: &[&str], inner: &str) -> String {
    let (conns, boxes): (Vec<&str>, Vec<&str>) =
        top.iter().partition(|l| l.starts_with("#X connect"));
    let mut s = String::from("#N canvas 0 0 450 300 12;\n");
    for b in &boxes {
        s.push_str(b);
        s.push('\n');
    }
    let osc = boxes.len();
    s.push_str("#X obj 10 10 osc~ 1234;\n#N canvas 0 0 450 300 r 0;\n");
    s.push_str(inner);
    s.push_str(&format!(
        "#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect {o} 0 {r} 0;\n#X connect {r} 0 {d} 0;\n\
         #X connect {r} 0 {d} 1;\n",
        o = osc,
        r = osc + 1,
        d = osc + 2
    ));
    for c in &conns {
        s.push_str(c);
        s.push('\n');
    }
    s
}

/// The region `inlet~ -> *~ G -> outlet~` with its `block~ ARGS` as box 3; `rest` the boxes and connections after.
fn gain(g: &str, block: &str, rest: &str) -> String {
    format!(
        "#X obj 10 10 inlet~;\n#X obj 10 40 *~ {};\n#X obj 10 70 outlet~;\n#X obj 100 10 block~{};\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}",
        g, block, rest
    )
}

/// A comment box for each box the fold drops, so the literal copy keeps every other box's node.
const FILL: &str = "#X text 0 0 dropped;\n";

#[test]
fn a_set_at_load_builds_as_its_literal_arguments() {
    // `loadbang -> [N( -> [set $1 O( -> block~`: the same IR as `block~ N O` (the chain dropped), overlap 1 and 4.
    for mode in MODES {
        for (n, o) in [(256, 1), (512, 4), (1024, 2)] {
            let set = patch(
                &[],
                &gain(
                    "0.2",
                    "",
                    &format!(
                        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X msg 0 0 set \\$1 {};\n#X connect 4 0 5 0;\n\
                         #X connect 5 0 6 0;\n#X connect 6 0 3 0;\n",
                        n, o
                    ),
                ),
            );
            let lit = patch(&[], &gain("0.2", &format!(" {} {}", n, o), &FILL.repeat(3)));
            assert_eq!(ir(&set, mode), ir(&lit, mode), "{:?} {} {}", mode, n, o);
        }
    }
}

#[test]
fn a_set_through_a_send_or_a_semicolon_message_builds_as_its_literal_arguments() {
    // The size from a root loadbang through `s` / `r`, and through `[; name N(`; the root boxes stay.
    for mode in MODES {
        let inner = gain(
            "0.2",
            "",
            "#X obj 0 0 r sz;\n#X msg 0 0 set \\$1 4;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
        );
        let lit = |top: &[&str]| patch(top, &gain("0.2", " 256 4", &FILL.repeat(2)));
        let sr = [
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 256;",
            "#X obj 0 0 s sz;",
            "#X connect 0 0 1 0;",
            "#X connect 1 0 2 0;",
        ];
        assert_eq!(
            ir(&patch(&sr, &inner), mode),
            ir(&lit(&sr), mode),
            "{:?} s / r",
            mode
        );
        let semi = [
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 \\; sz 256;",
            "#X connect 0 0 1 0;",
        ];
        assert_eq!(
            ir(&patch(&semi, &inner), mode),
            ir(&lit(&semi), mode),
            "{:?} ;",
            mode
        );
    }
}

#[test]
fn a_load_time_float_into_a_region_binop_is_its_constant() {
    // The phase vocoder's `[2048( -> expr 2/(3*$f1) -> *~` (right inlet, no argument: Pd's scalar of a signal inlet) is
    // `sig~ C` into that inlet; into `*~ 0.9` (Pd's scalar inlet) it replaces the argument. Both as their literal copy.
    let c = 2.0f32 / (3.0f32 * 2048.0f32);
    for mode in MODES {
        let set = patch(
            &[],
            &gain(
                "",
                " 2048 4",
                "#X obj 0 0 loadbang;\n#X msg 0 0 2048;\n#X obj 0 0 expr 2/(3*\\$f1);\n#X connect 4 0 5 0;\n\
                 #X connect 5 0 6 0;\n#X connect 6 0 1 1;\n",
            ),
        );
        let lit = patch(
            &[],
            &gain(
                "",
                " 2048 4",
                &format!(
                    "{}#X obj 0 0 sig~ {};\n#X connect 7 0 1 1;\n",
                    FILL.repeat(3),
                    c
                ),
            ),
        );
        assert_eq!(ir(&set, mode), ir(&lit, mode), "{:?} sig~", mode);
        let arg = patch(
            &[],
            &gain(
                "0.9",
                " 256",
                "#X obj 0 0 loadbang;\n#X msg 0 0 0.3;\n#X connect 4 0 5 0;\n#X connect 5 0 1 1;\n",
            ),
        );
        let lit = patch(&[], &gain("0.3", " 256", &FILL.repeat(2)));
        assert_eq!(ir(&arg, mode), ir(&lit, mode), "{:?} argument", mode);
        // The rendered value: the gain reaches the output N - 64 frames late, four windows added.
        let l = render(&set, mode, 4096);
        assert_eq!(
            l[..1984].iter().filter(|v| **v != 0.0).count(),
            0,
            "{:?}",
            mode
        );
        assert!(l[4095].abs() <= 4.0 * c + 1e-7, "{:?}", mode);
    }
}

#[test]
fn the_last_set_at_load_wins() {
    // Two `set`s at load (a `t b b`, right outlet first): Pd keeps the last one, `512 2`.
    for mode in MODES {
        let set = patch(
            &[],
            &gain(
                "0.2",
                "",
                "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 set 512 2;\n#X msg 0 0 set 256 4;\n\
                 #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n#X connect 6 0 3 0;\n#X connect 7 0 3 0;\n",
            ),
        );
        let lit = patch(&[], &gain("0.2", " 512 2", &FILL.repeat(4)));
        assert_eq!(ir(&set, mode), ir(&lit, mode), "{:?}", mode);
    }
}

#[test]
fn a_set_that_can_come_after_load_keeps_its_refusal() {
    // A host receive (`r pin`, nothing in the patch sends to it) into the `set` can fire after load, so the patch keeps
    // the run-time queue's text of a message into the `block~`.
    for mode in MODES {
        let e = format!(
            "a control edge into a signal object the queue does not drive: `msg` (node {}) outlet 0 -> `block~` (node {}) \
             inlet 0",
            SUB_BASE + 5,
            SUB_BASE + 3
        );
        let t = patch(
            &[],
            &gain(
                "0.2",
                "",
                "#X obj 0 0 r pin;\n#X msg 0 0 set 256 4;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
            ),
        );
        let got = refusal(&t, mode);
        assert!(got.contains(&e), "{:?} r pin: {}", mode, got);
        // A clock between the loadbang and the `set` fires after load.
        let t = patch(
            &[],
            &gain(
                "0.2",
                "",
                "#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 set 256 4;\n#X connect 4 0 5 0;\n\
                 #X connect 5 0 6 0;\n#X connect 6 0 3 0;\n",
            ),
        );
        let got = refusal(&t, mode);
        assert!(
            got.contains(&format!("`msg` (node {})", SUB_BASE + 6))
                && got.contains(&format!("`block~` (node {})", SUB_BASE + 3)),
            "{:?} del: {}",
            mode,
            got
        );
        // A loadbang chain with a live source beside it into the same `set` (a host receive) is not load-only either.
        let t = patch(
            &[],
            &gain(
                "0.2",
                "",
                "#X obj 0 0 loadbang;\n#X obj 0 0 r pin;\n#X msg 0 0 set \\$1 4;\n#X msg 0 0 256;\n#X connect 4 0 7 0;\n\
                 #X connect 7 0 6 0;\n#X connect 5 0 6 0;\n#X connect 6 0 3 0;\n",
            ),
        );
        let got = refusal(&t, mode);
        assert!(
            got.contains(&format!("`block~` (node {})", SUB_BASE + 3)),
            "{:?}: {}",
            mode,
            got
        );
    }
}

#[test]
fn a_run_time_float_into_a_region_keeps_its_refusal() {
    // A host receive into `*~`'s right inlet in `block~ 256`: the region check's text for a message into a region box.
    for mode in MODES {
        let t = patch(
            &[],
            &gain("0.5", " 256", "#X obj 0 0 r pin;\n#X connect 4 0 1 1;\n"),
        );
        let e = refusal(&t, mode);
        assert!(
            e.contains(&format!(
                "`block~` (node {}): a float or message into `*~` (node {}) inside the reblocked canvas is not built",
                SUB_BASE + 3,
                SUB_BASE + 1
            )),
            "{:?}: {}",
            mode,
            e
        );
        // A load-time float into a binop outside every region is not touched: the patch builds as before.
        let root = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 1234;\n#X obj 0 0 *~;\n#X obj 0 0 loadbang;\n\
                    #X msg 0 0 0.25;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 1 1;\n\
                    #X connect 1 0 4 0;\n";
        let p = parsed(root, mode);
        assert_eq!(super::loadfix::fold(&p), p, "{:?}", mode);
    }
}

#[test]
fn live_control_in_a_region_keeps_its_refusal() {
    // A `bang~ -> f` counter inside a set-at-load region (read-windows' shape): the set folds, the counter does not.
    for mode in MODES {
        let t = patch(
            &[],
            &gain(
                "",
                "",
                "#X obj 0 0 loadbang;\n#X msg 0 0 set 256 4;\n#X obj 0 0 bang~;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                 #X connect 4 0 5 0;\n#X connect 5 0 3 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 7 1;\n\
                 #X connect 7 0 1 1;\n",
            ),
        );
        let e = refusal(&t, mode);
        assert!(
            e.contains(&format!("`block~` (node {})", SUB_BASE + 3)),
            "{:?}: {}",
            mode,
            e
        );
        assert!(
            e.contains("bang~") || e.contains("float or message"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn hvcc_mode_is_not_folded() {
    let set = patch(
        &[],
        &gain(
            "0.2",
            "",
            "#X obj 0 0 loadbang;\n#X msg 0 0 set 256 4;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
        ),
    );
    let p = parsed(&set, CompatMode::Hvcc);
    assert_eq!(super::loadfix::fold(&p), p);
}

#[test]
fn the_square_root_classes_run_in_a_region() {
    // `rsqrt~` / `q8_rsqrt~` (Pd's `f <= 0 ? 0 : 1/sqrt(f)`) and `q8_sqrt~` of a constant 4 through `block~ 128`: the root's
    // arithmetic, `N - 64` frames late.
    for mode in MODES {
        for (obj, want) in [("rsqrt~", 0.5f32), ("q8_rsqrt~", 0.5), ("q8_sqrt~", 2.0)] {
            let t = format!(
                "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ 4;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
                 #X obj 10 40 {};\n#X obj 10 70 outlet~;\n#X obj 100 10 block~ 128;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n",
                obj
            );
            let l = render(&t, mode, 256);
            assert!(l[..64].iter().all(|v| *v == 0.0), "{:?} {}", mode, obj);
            assert!(
                l[64..].iter().all(|v| (v - want).abs() < 1e-3),
                "{:?} {}: {:?}",
                mode,
                obj,
                &l[64..68]
            );
        }
    }
}
