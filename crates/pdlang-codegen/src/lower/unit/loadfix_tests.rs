//! What a reblocked canvas takes from load time (`lower/unit/loadfix.rs`): a `set` into its `block~` and a float into
//! a signal binop inside it that only load time sends build the same IR (so render the same bits) as the copy with those
//! values written as arguments; a message that can come after load keeps its refusal; the square-root classes run in a
//! region. The gated probes against libpd are `tests/cases/blockunit.mk` rows `p309*`.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{Arg, CompatMode, SUB_BASE};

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
    r.expect_err("refused").into_text()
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
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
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
fn a_run_time_float_into_a_region_is_left_to_the_queue() {
    // A host receive into `*~`'s right inlet in `block~ 256`: no load-time value to fold, the run-time queue delivers it
    // (the region reads the binop's value cell, `regionctl_tests.rs`).
    for mode in MODES {
        let t = patch(
            &[],
            &gain("0.5", " 256", "#X obj 0 0 r pin;\n#X connect 4 0 1 1;\n"),
        );
        let p = parsed(&t, mode);
        assert_eq!(super::loadfix::fold(&p), p, "{:?}", mode);
        ir(&t, mode);
        // A load-time float into a binop outside every region is not touched: the patch builds as before.
        let root = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 1234;\n#X obj 0 0 *~;\n#X obj 0 0 loadbang;\n\
                    #X msg 0 0 0.25;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 1 1;\n\
                    #X connect 1 0 4 0;\n";
        let p = parsed(root, mode);
        assert_eq!(super::loadfix::fold(&p), p, "{:?}", mode);
    }
}

#[test]
fn a_bang_tilde_counter_in_a_set_at_load_region_builds() {
    // A `bang~ -> f` counter inside a set-at-load region (read-windows' shape): the set folds, the counter is live
    // control on the run-time queue (a float into the `*~`'s scalar inlet, the `bang~` a member of the region).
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
        assert!(ir(&t, mode).contains("pdlang_qbang0"), "{:?}", mode);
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

/// `top` with a message-driven `tabwrite~` after its boxes (`table tw`, `osc~ 3 -> tabwrite~ tw`, a `loadbang` into
/// it), which puts the patch on the run-time queue; `top` unchanged for the static route.
fn routed(top: &[&str], queue: bool) -> Vec<String> {
    let mut v: Vec<String> = top.iter().map(|s| s.to_string()).collect();
    if queue {
        let k = top.iter().filter(|l| !l.starts_with("#X connect")).count();
        v.extend([
            "#X obj 0 0 table tw 64;".to_string(),
            "#X obj 0 0 osc~ 3;".to_string(),
            "#X obj 0 0 tabwrite~ tw;".to_string(),
            "#X obj 0 0 loadbang;".to_string(),
            format!("#X connect {} 0 {} 0;", k + 1, k + 2),
            format!("#X connect {} 0 {} 0;", k + 3, k + 2),
        ]);
    }
    v
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

/// The static loadbang schedule's text for a number box (a `f` there) that reaches it.
const ATOM_NOT_MODELLED: &str =
    "`f` (node 2): value computation is not modelled by the static loadbang schedule";

/// hvcc mode folds nothing and keeps its own refusal: on the queue the coupling text of the message into the `block~`,
/// on the static route the message edge (or `static_text` when given: a box the schedule meets first).
fn assert_hvcc_refuses(text: &str, queue: bool, static_text: Option<&str>) {
    let p = parsed(text, CompatMode::Hvcc);
    assert_eq!(super::loadfix::fold(&p), p, "hvcc queue={}", queue);
    let e = refusal(text, CompatMode::Hvcc);
    let want = if queue {
        "is lowered on the run-time queue in hvcc mode, which does not lower this coupling between control and signal"
    } else {
        static_text.unwrap_or("a message edge into a signal-only object is not supported")
    };
    assert!(e.contains(want), "hvcc queue={}: {}", queue, e);
}

/// The `block~` of `text`'s sub-canvas after the fold in `mode`: its arguments and whether a connection still enters it.
fn folded_block(text: &str, mode: CompatMode) -> (Vec<pdlang_front::pdparse::Arg>, bool) {
    let q = super::loadfix::fold(&parsed(text, mode));
    let b = SUB_BASE + 3;
    let n = q.node(NodeId::from_untyped(b)).expect("block~");
    assert_eq!(n.name, "block~");
    (
        n.args.clone(),
        q.edges
            .iter()
            .any(|e| e.dst_node == NodeId::from_untyped(b)),
    )
}

#[test]
fn a_number_box_on_the_way_passes_its_float_on() {
    // `loadbang -> [256( -> floatatom -> s sz` into the region's `r sz -> [set $1 4( -> block~`: a number box with no
    // receive or send name stores the float and sends it on (Pd's `gatom_float`), so the block~ is `block~ 256 4` (the
    // root boxes stay). The patch builds as that copy on the queue: with the queue route, or as the fallback of the
    // static route, which meets the number box itself (its loadbang schedule does not model it). hvcc mode folds nothing.
    let inner = gain(
        "0.2",
        "",
        "#X obj 0 0 r sz;\n#X msg 0 0 set \\$1 4;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
    );
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 256;",
        "#X floatatom 0 0 5 0 0 0 - - - 0;",
        "#X obj 0 0 s sz;",
        "#X connect 0 0 1 0;",
        "#X connect 1 0 2 0;",
        "#X connect 2 0 3 0;",
    ];
    for queue in [false, true] {
        let set = patch(&refs(&routed(&top, queue)), &inner);
        let lit = patch(
            &refs(&routed(&top, queue)),
            &gain("0.2", " 256 4", &FILL.repeat(2)),
        );
        for mode in MODES {
            assert_eq!(
                folded_block(&set, mode),
                (vec![Arg::Num(256.0), Arg::Num(4.0)], false),
                "{:?} queue={}",
                mode,
                queue
            );
            // Without the queue route the static schedule's refusal of the number box falls back to the queue.
            assert_eq!(ir(&set, mode), ir(&lit, mode), "{:?} queue={}", mode, queue);
        }
        assert_hvcc_refuses(&set, queue, Some(ATOM_NOT_MODELLED));
    }
}

#[test]
fn a_number_box_that_can_take_more_than_a_float_keeps_its_refusal() {
    // A receive name makes the number box a host entry; a `set 7` into it at load stores without sending (`t a` would
    // pass the `set` on). Either way the block~'s message stays, and the patch keeps its refusal naming the block~.
    let inner = gain(
        "0.2",
        "",
        "#X obj 0 0 r sz;\n#X msg 0 0 set \\$1 4;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
    );
    let named = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 256;",
        "#X floatatom 0 0 5 0 0 0 - nb - 0;",
        "#X obj 0 0 s sz;",
        "#X connect 0 0 1 0;",
        "#X connect 1 0 2 0;",
        "#X connect 2 0 3 0;",
    ];
    let set7 = [
        "#X obj 0 0 loadbang;",
        "#X obj 0 0 t b b;",
        "#X msg 0 0 256;",
        "#X msg 0 0 set 7;",
        "#X floatatom 0 0 5 0 0 0 - - - 0;",
        "#X obj 0 0 s sz;",
        "#X connect 0 0 1 0;",
        "#X connect 1 0 2 0;",
        "#X connect 1 1 3 0;",
        "#X connect 2 0 4 0;",
        "#X connect 3 0 4 0;",
        "#X connect 4 0 5 0;",
    ];
    for top in [&named[..], &set7[..]] {
        for queue in [false, true] {
            let t = patch(&refs(&routed(top, queue)), &inner);
            for mode in MODES {
                assert_eq!(folded_block(&t, mode), (Vec::new(), true), "{:?}", mode);
                // The static route meets the number box first (its loadbang schedule's text); the queue the block~.
                let e = refusal(&t, mode);
                assert!(
                    !queue || e.contains(&format!("`block~` (node {})", SUB_BASE + 3)),
                    "{:?}: {}",
                    mode,
                    e
                );
            }
        }
    }
}

#[test]
fn two_receives_of_one_name_that_reach_apart_are_both_folded() {
    // The compressor's shape: `r sz -> [set $1 4( -> block~` and `r sz -> [/ 4096] -> *~ 0.9` inlet 1 in one region,
    // `loadbang -> [1024( -> s sz` at the root. Each receive reaches its own sink, so the order Pd sends to them in
    // does not matter: `block~ 1024 4` and `*~ 0.25`. Both routes; hvcc mode keeps its refusal.
    let inner = gain(
        "0.9",
        "",
        "#X obj 0 0 r sz;\n#X msg 0 0 set \\$1 4;\n#X obj 0 0 r sz;\n#X obj 0 0 / 4096;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 3 0;\n#X connect 6 0 7 0;\n#X connect 7 0 1 1;\n",
    );
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 1024;",
        "#X obj 0 0 s sz;",
        "#X connect 0 0 1 0;",
        "#X connect 1 0 2 0;",
    ];
    for queue in [false, true] {
        let set = patch(&refs(&routed(&top, queue)), &inner);
        let lit = patch(
            &refs(&routed(&top, queue)),
            &gain("0.25", " 1024 4", &FILL.repeat(4)),
        );
        for mode in MODES {
            assert_eq!(ir(&set, mode), ir(&lit, mode), "{:?} queue={}", mode, queue);
        }
        assert_hvcc_refuses(&set, queue, None);
    }
}

#[test]
fn two_receives_of_one_name_into_one_sink_keep_their_refusal() {
    // `r sz -> [set $1 4(` and `r sz -> [set 512 2(`, both into the block~: which `set` comes last is Pd's binding
    // order, not modelled, so the block~ keeps its message and the patch its refusal.
    let inner = gain(
        "0.2",
        "",
        "#X obj 0 0 r sz;\n#X msg 0 0 set \\$1 4;\n#X obj 0 0 r sz;\n#X msg 0 0 set 512 2;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 3 0;\n#X connect 6 0 7 0;\n#X connect 7 0 3 0;\n",
    );
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 1024;",
        "#X obj 0 0 s sz;",
        "#X connect 0 0 1 0;",
        "#X connect 1 0 2 0;",
    ];
    for queue in [false, true] {
        let t = patch(&refs(&routed(&top, queue)), &inner);
        for mode in MODES {
            assert_eq!(folded_block(&t, mode), (Vec::new(), true), "{:?}", mode);
            let e = refusal(&t, mode);
            assert!(
                e.contains(&format!("`block~` (node {})", SUB_BASE + 3)),
                "{:?} queue={}: {}",
                mode,
                queue,
                e
            );
        }
    }
}

#[test]
fn a_name_a_gui_receives_on_is_a_host_entry() {
    // The phase vocoder's shape: `[; sz 1024(` at load into the region's `r sz -> [set $1 4( -> block~`, and a number box
    // (or an `nbx`) whose receive name is `sz`: the host can send `sz` after load, so the block~ keeps its message.
    let inner = gain(
        "0.2",
        "",
        "#X obj 0 0 r sz;\n#X msg 0 0 set \\$1 4;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
    );
    for gui in [
        "#X floatatom 0 0 5 0 0 0 - sz - 0;",
        "#X obj 0 0 nbx 5 14 -1e+37 1e+37 0 0 empty sz empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;",
    ] {
        let top = [
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 \\; sz 1024;",
            gui,
            "#X connect 0 0 1 0;",
        ];
        for queue in [false, true] {
            let t = patch(&refs(&routed(&top, queue)), &inner);
            for mode in MODES {
                assert_eq!(folded_block(&t, mode), (Vec::new(), true), "{:?} {}", mode, gui);
            }
        }
    }
}

#[test]
fn a_gui_receive_the_patch_also_sends_to_is_no_host_entry_under_the_default_rule() {
    // The same shape plus a click-only `[512( -> [s sz]`: under the default receive rule (`--host-receive` naming
    // nothing) a GUI's receive with an in-patch sender is no host entry, so the GUI is a readout and the block~ takes
    // the load-time `set 1024 4`; every receive exposed (`--host-receive-all`) or `sz` named keeps the message. An
    // IEM GUI (`nbx`) keeps it under every rule: its send and receive names are not told apart, so it counts as a sender.
    use pdlang_control::control::with_host_receives;
    let inner = gain(
        "0.2",
        "",
        "#X obj 0 0 r sz;\n#X msg 0 0 set \\$1 4;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n",
    );
    let folded = vec![Arg::Num(1024.0), Arg::Num(4.0)];
    let kept = (Vec::new(), true);
    for (gui, by_default) in [
        ("#X floatatom 0 0 5 0 0 0 - sz - 0;", (folded.clone(), false)),
        (
            "#X obj 0 0 nbx 5 14 -1e+37 1e+37 0 0 empty sz empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;",
            kept.clone(),
        ),
    ] {
        let top = [
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 \\; sz 1024;",
            gui,
            "#X msg 0 0 512;",
            "#X obj 0 0 s sz;",
            "#X connect 0 0 1 0;",
            "#X connect 3 0 4 0;",
        ];
        for queue in [false, true] {
            let t = patch(&refs(&routed(&top, queue)), &inner);
            for mode in MODES {
                let at = |names: Option<Vec<String>>| {
                    with_host_receives(names, || folded_block(&t, mode))
                };
                let why = format!("{:?} {} queue={}", mode, gui, queue);
                assert_eq!(at(Some(Vec::new())), by_default, "{}", why);
                assert_eq!(at(Some(vec!["other".into()])), by_default, "{}", why);
                assert_eq!(at(Some(vec!["sz".into()])), kept, "{}", why);
                assert_eq!(at(None), kept, "{}", why);
                if queue {
                    // The refusal the block~'s message keeps: the run-time queue's coupling text, as before.
                    for names in [None, Some(vec!["sz".to_string()])] {
                        let e = with_host_receives(names, || refusal(&t, mode));
                        assert!(
                            e.contains("`block~` (node 1048579): a patch with a message-driven `tabwrite~` is lowered on the run-time queue, which does not lower this message into a signal object"),
                            "{}: {}",
                            why,
                            e
                        );
                    }
                }
            }
        }
    }
    // With no GUI receive the default rule folds as before.
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; sz 1024;",
        "#X connect 0 0 1 0;",
    ];
    let t = patch(&refs(&routed(&top, false)), &inner);
    for mode in MODES {
        for names in [None, Some(Vec::new())] {
            let got = with_host_receives(names.clone(), || folded_block(&t, mode));
            assert_eq!(got, (folded.clone(), false), "{:?} {:?}", mode, names);
        }
    }
}

/// A root patch: the graph `#X array tbl SIZE` holding `vals` (node 0), the `top` boxes (nodes 1..) and their
/// connections (numbered from 1), then `tabreceive~ tbl -> dac~`; with `queue`, a message-driven `tabwrite~` of its
/// own table after them puts the patch on the run-time queue.
fn table_patch(size: usize, vals: &str, top: &[&str], queue: bool) -> String {
    let (conns, boxes): (Vec<&str>, Vec<&str>) =
        top.iter().partition(|l| l.starts_with("#X connect"));
    let mut s = format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array tbl {} float 1;\n#A 0 {};\n\
         #X restore 0 0 graph;\n",
        size, vals
    );
    for b in &boxes {
        s.push_str(b);
        s.push('\n');
    }
    let r = boxes.len() + 1;
    s.push_str(&format!(
        "#X obj 0 0 tabreceive~ tbl;\n#X obj 0 0 dac~;\n#X connect {r} 0 {d} 0;\n#X connect {r} 0 {d} 1;\n",
        r = r,
        d = r + 1
    ));
    if queue {
        let k = r + 2;
        s.push_str(&format!(
            "#X obj 0 0 table tw 64;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 tabwrite~ tw;\n#X obj 0 0 loadbang;\n\
             #X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n",
            k + 1,
            k + 2,
            k + 3,
            k + 2
        ));
    }
    for c in &conns {
        s.push_str(c);
        s.push('\n');
    }
    s
}

/// `loadbang -> [N( -> [resize $1( -> [s tbl]`, root nodes 1-4.
fn resize_top(n: usize) -> Vec<String> {
    vec![
        "#X obj 0 0 loadbang;".into(),
        format!("#X msg 0 0 {};", n),
        "#X msg 0 0 resize \\$1;".into(),
        "#X obj 0 0 s tbl;".into(),
        "#X connect 1 0 2 0;".into(),
        "#X connect 2 0 3 0;".into(),
        "#X connect 3 0 4 0;".into(),
    ]
}

#[test]
fn a_load_time_resize_is_the_tables_size() {
    // Pd resizes the array at load (`garray_resize_long`: the first points kept, the new ones zero) before the first
    // DSP tick, so the patch is the copy with that size written in and no `s tbl` (nor the chain that only fed it):
    // shrunk to 4, grown to 12, on both routes. hvcc mode folds nothing.
    let vals = "1 2 3 4 5 6 7 8";
    for (n, lit_vals) in [(4, "1 2 3 4"), (12, vals)] {
        let top = resize_top(n);
        let kept = ["#X text 0 0 dropped;"; 4];
        for queue in [false, true] {
            let set = table_patch(8, vals, &refs(&top), queue);
            let lit = table_patch(n, lit_vals, &kept, queue);
            for mode in MODES {
                let q = super::loadfix::fold(&parsed(&set, mode));
                assert_eq!(q.arrays[0].size, n.to_string(), "{:?}", mode);
                assert!(
                    !q.nodes.iter().any(|x| x.name == "s"),
                    "{:?} queue={}",
                    mode,
                    queue
                );
                assert_eq!(
                    ir(&set, mode),
                    ir(&lit, mode),
                    "{:?} {} queue={}",
                    mode,
                    n,
                    queue
                );
            }
            let h = parsed(&set, CompatMode::Hvcc);
            assert_eq!(super::loadfix::fold(&h), h);
        }
    }
}

#[test]
fn a_shrink_then_a_grow_at_load_keeps_only_the_points_below_the_smaller_size() {
    // `t b b` sends `resize 2` first, then `resize 6`: Pd keeps points 0-1 at the first and zeroes 2-5 at the second,
    // so the table is `1 2 0 0 0 0`, not the first six saved points.
    let top = [
        "#X obj 0 0 loadbang;",
        "#X obj 0 0 t b b;",
        "#X msg 0 0 resize 6;",
        "#X msg 0 0 resize 2;",
        "#X obj 0 0 s tbl;",
        "#X connect 1 0 2 0;",
        "#X connect 2 0 3 0;",
        "#X connect 2 1 4 0;",
        "#X connect 3 0 5 0;",
        "#X connect 4 0 5 0;",
    ];
    let kept = ["#X text 0 0 dropped;"; 5];
    for queue in [false, true] {
        let set = table_patch(8, "1 2 3 4 5 6 7 8", &top, queue);
        let lit = table_patch(6, "1 2", &kept, queue);
        for mode in MODES {
            let q = super::loadfix::fold(&parsed(&set, mode));
            assert_eq!(q.arrays[0].size, "6", "{:?}", mode);
            assert_eq!(ir(&set, mode), ir(&lit, mode), "{:?} queue={}", mode, queue);
        }
    }
}

#[test]
fn any_other_message_to_the_table_keeps_its_text() {
    // A `resize` a host receive can fire after load, and a `const` beside the load-time `resize`: the table is still
    // written at run time by `s`, and the refusal names the `resize` (control prims.rs `pd_garray_method_refusal`).
    let host = [
        "#X obj 0 0 r pin;",
        "#X msg 0 0 resize \\$1;",
        "#X obj 0 0 s tbl;",
        "#X connect 1 0 2 0;",
        "#X connect 2 0 3 0;",
    ];
    let both = [
        "#X obj 0 0 loadbang;",
        "#X obj 0 0 t b b;",
        "#X msg 0 0 resize 4;",
        "#X msg 0 0 const 1;",
        "#X obj 0 0 s tbl;",
        "#X connect 1 0 2 0;",
        "#X connect 2 0 3 0;",
        "#X connect 2 1 4 0;",
        "#X connect 3 0 5 0;",
        "#X connect 4 0 5 0;",
    ];
    for top in [&host[..], &both[..]] {
        let t = table_patch(8, "1 2 3 4 5 6 7 8", top, false);
        for mode in MODES {
            let p = parsed(&t, mode);
            assert_eq!(super::loadfix::fold(&p).arrays[0].size, "8", "{:?}", mode);
            let e = refusal(&t, mode);
            assert!(
                e.contains("a `resize` message sent to table `tbl`"),
                "{:?}: {}",
                mode,
                e
            );
        }
    }
}

/// The region of [`gain`] with a control `inlet` (box 4, right of the `inlet~`: the sub-patch's inlet 1) into its
/// `block~`, or, with `wired` false, the same boxes and no connection from the inlet.
fn gain_in(block: &str, wired: bool) -> String {
    let w = if wired { "#X connect 4 0 3 0;\n" } else { "" };
    gain("0.2", block, &format!("#X obj 200 10 inlet;\n{}", w))
}

/// `src` (root boxes from node 0 up, the last of them the `[set $1 4(`, and their connections) wired into the region's
/// `block~` through the sub-patch's inlet 1.
fn into_block(src: &[&str]) -> String {
    let k = src.iter().filter(|l| !l.starts_with("#X connect")).count();
    let last = format!("#X connect {} 0 {} 1;", k - 1, k + 1);
    let mut top: Vec<&str> = src.to_vec();
    top.push(&last);
    patch(&top, &gain_in("", true))
}

/// The literal copy of [`into_block`]: `k` root comment boxes and `block~ ARGS`.
fn into_block_lit(k: usize, args: &str) -> String {
    let fill: Vec<&str> = vec![FILL.trim_end(); k];
    patch(&fill, &gain_in(args, false))
}

/// `[select 0 1 2 3]` -> `[256(` ... `[2048(` -> `[set $1 4(`, its source connected into the select (node `src`).
fn select_chain(src: usize) -> Vec<String> {
    let mut v: Vec<String> = [
        "#X obj 0 0 select 0 1 2 3;",
        "#X msg 0 0 256;",
        "#X msg 0 0 512;",
        "#X msg 0 0 1024;",
        "#X msg 0 0 2048;",
        "#X msg 0 0 set \\$1 4;",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let sel = src + 1;
    v.push(format!("#X connect {} 0 {} 0;", src, sel));
    for k in 0..4 {
        v.push(format!("#X connect {} {} {} 0;", sel, k, sel + 1 + k));
        v.push(format!("#X connect {} 0 {} 0;", sel + 1 + k, sel + 5));
    }
    v
}

const GUI_FLOAT_REFUSAL: &str =
    "`float` (node 0): value computation is not modelled by the static loadbang schedule";
const QUEUE_BLOCK_REFUSAL: &str =
    "a control edge into a signal object the queue does not drive: `msg` (node 6) outlet 0 -> `block~`";

#[test]
fn a_select_at_load_passes_its_case_on_to_the_set() {
    // `loadbang -> [1( -> [select 0 1 2 3] -> [512( -> [set $1 4(` from the root through the sub-patch's inlet: the
    // `select` bangs its outlet 1 (Pd's `sel2_float`), so the `block~` is `block~ 512 4`, and the whole chain, which
    // fed only it, is dropped (the same IR as the copy with comments in its place). On main the `block~` refuses it.
    let mut src: Vec<String> = vec!["#X obj 0 0 loadbang;".into(), "#X msg 0 0 1;".into()];
    src.push("#X connect 0 0 1 0;".into());
    src.extend(select_chain(1));
    let t = into_block(&refs(&src));
    for mode in MODES {
        assert_eq!(
            ir(&t, mode),
            ir(&into_block_lit(8, " 512 4"), mode),
            "{:?}",
            mode
        );
    }
}

/// An init `hradio` with value `v` (15 atoms; init flag at atom 2, receive name at atom 5).
fn hradio(init: u8, recv: &str, v: u8) -> String {
    format!(
        "#X obj 0 0 hradio 15 1 {} 4 empty {} empty 0 -8 0 10 -262144 -1 -1 {};",
        init, recv, v
    )
}

#[test]
fn an_init_gui_at_load_is_a_load_time_root() {
    // A nameless `hradio` with its init flag sends its saved value at load (Pd's `radio_loadbang`) and nothing after:
    // value 2 through the select is `block~ 1024 4`. An init `nbx` (value 512) and an init `tgl` (its nonzero value
    // 2048) straight into the `set` likewise.
    for (gui, size, n) in [
        (hradio(1, "empty", 2), " 1024 4", 7),
        (
            "#X obj 0 0 nbx 5 14 -1e+37 1e+37 0 1 empty empty empty 0 -8 0 10 -262144 -1 -1 512 256;".into(),
            " 512 4",
            2,
        ),
        (
            "#X obj 0 0 tgl 15 1 empty empty empty 17 7 0 10 -262144 -1 -1 1 2048;".into(),
            " 2048 4",
            2,
        ),
    ] {
        let mut src = vec![gui];
        if n == 7 {
            src.extend(select_chain(0));
        } else {
            src.push("#X msg 0 0 set \\$1 4;".into());
            src.push("#X connect 0 0 1 0;".into());
        }
        let t = into_block(&refs(&src));
        for mode in MODES {
            assert_eq!(ir(&t, mode), ir(&into_block_lit(n, size), mode), "{:?} {}", mode, src[0]);
        }
    }
}

#[test]
fn a_gui_without_init_or_with_a_receive_name_keeps_the_refusal() {
    // Without the init flag the `hradio` sends nothing at load; with a receive name the host can set it after load. Either
    // way the `set` is no load-time value: the fold leaves the patch as it is and the build refuses it (the static
    // schedule names the GUI's `float` body, or for the named GUI the `select`, with the queue's `block~` text).
    // hvcc mode folds nothing.
    for (gui, why) in [
        (hradio(0, "empty", 2), GUI_FLOAT_REFUSAL),
        (hradio(1, "hr", 2), QUEUE_BLOCK_REFUSAL),
    ] {
        let mut src = vec![gui.clone()];
        src.extend(select_chain(0));
        let t = into_block(&refs(&src));
        for mode in MODES {
            let p = parsed(&t, mode);
            assert_eq!(super::loadfix::fold(&p), p, "{:?} {}", mode, gui);
            let e = refusal(&t, mode);
            assert!(e.contains(why), "{:?} {}: {}", mode, gui, e);
        }
    }
    let mut src = vec![hradio(1, "empty", 2)];
    src.extend(select_chain(0));
    let p = parsed(&into_block(&refs(&src)), CompatMode::Hvcc);
    assert_eq!(super::loadfix::fold(&p), p);
}

/// `text` as the driver loads it in `mode` (its `$0` resolved: the root's is 1001).
fn loaded(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let (mut p, _) = pdlang_front::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

fn loaded_ir(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &loaded(text, mode), None).expect("builds");
    m.verify().expect("verifies");
    m.print_to_string().to_string()
}

/// A root patch: the graph `#X array NAME SIZE` (node 0), the `top` boxes (nodes 1..) and their connections (numbered
/// from 1), then `osc~ 440 -> dac~` (the patch's sound).
fn semi_patch(name: &str, size: usize, top: &[&str]) -> String {
    let (conns, boxes): (Vec<&str>, Vec<&str>) =
        top.iter().partition(|l| l.starts_with("#X connect"));
    let mut s = format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array {} {} float 0;\n\
         #X restore 0 0 graph;\n",
        name, size
    );
    for b in &boxes {
        s.push_str(b);
        s.push('\n');
    }
    let o = boxes.len() + 1;
    s.push_str(&format!(
        "#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect {o} 0 {d} 0;\n#X connect {o} 0 {d} 1;\n",
        o = o,
        d = o + 1
    ));
    for c in &conns {
        s.push_str(c);
        s.push('\n');
    }
    s
}

/// `top` with the boxes at the 1-based positions `gone` made comments and every connection of theirs left out (the
/// patch the fold should make, its other boxes at their ordinals).
fn without(top: &[&str], gone: &[usize]) -> Vec<String> {
    let mut k = 0;
    top.iter()
        .filter_map(|l| {
            if let Some(c) = l.strip_prefix("#X connect ") {
                let v: Vec<usize> = c
                    .trim_end_matches(';')
                    .split(' ')
                    .map(|x| x.parse().unwrap())
                    .collect();
                return (!gone.contains(&v[0]) && !gone.contains(&v[2])).then(|| l.to_string());
            }
            k += 1;
            Some(if gone.contains(&k) {
                "#X text 0 0 dropped;".to_string()
            } else {
                l.to_string()
            })
        })
        .collect()
}

/// tsa: `loadbang -> [t b b]`, its right outlet `[32( -> [; tsa-tbl resize $1(`, its left `array size` -> `print`.
const TSA: [&str; 11] = [
    "#X obj 0 0 loadbang;",
    "#X obj 0 0 t b b;",
    "#X msg 0 0 32;",
    "#X msg 0 0 \\; tsa-tbl resize \\$1;",
    "#X obj 0 0 array size tsa-tbl;",
    "#X obj 0 0 print sz;",
    "#X connect 1 0 2 0;",
    "#X connect 2 1 3 0;",
    "#X connect 3 0 4 0;",
    "#X connect 2 0 5 0;",
    "#X connect 5 0 6 0;",
];

/// tsb: the size from `[32(` and the name from `[$0]` through `[pack f f]` into `[; $1-tbl resize $2(`, after which
/// `array size` prints the size.
const TSB: [&str; 18] = [
    "#X obj 0 0 loadbang;",
    "#X obj 0 0 t b b;",
    "#X obj 0 0 array size \\$0-tbl;",
    "#X obj 0 0 print sz;",
    "#X obj 0 0 t b b;",
    "#X obj 0 0 \\$0;",
    "#X msg 0 0 32;",
    "#X obj 0 0 pack f f;",
    "#X msg 0 0 \\; \\$1-tbl resize \\$2;",
    "#X connect 1 0 2 0;",
    "#X connect 2 1 5 0;",
    "#X connect 2 0 3 0;",
    "#X connect 3 0 4 0;",
    "#X connect 5 1 7 0;",
    "#X connect 7 0 8 1;",
    "#X connect 5 0 6 0;",
    "#X connect 6 0 8 0;",
    "#X connect 8 0 9 0;",
];

/// tsc (timbrestamp1's table): `[256( -> [t f b f]`: the size into `pack`'s right inlet, `[$0]` -> `pack` ->
/// `[; $1-tbl resize $2(`, then an `until` loop writing `i / 256` at each `i` (`tabwrite`); a `tabreceive~` in a
/// `block~ 256` canvas reads the table into `dac~` (the boxes after the `top` ones: no `osc~`).
fn tsc(sizes: &str, resize: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array \\$0-tbl {sizes} float 0;\n\
         #X restore 0 0 graph;\n#X obj 0 0 loadbang;\n#X msg 0 0 256;\n#X obj 0 0 t f b f;\n{resize}\
         #X obj 0 0 until;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f;\n#X obj 0 0 / 256;\n\
         #X obj 0 0 tabwrite \\$0-tbl;\n#N canvas 0 0 450 300 blk 0;\n#X obj 0 0 block~ 256;\n\
         #X obj 0 0 tabreceive~ \\$0-tbl;\n#X obj 10 200 outlet~;\n#X connect 1 0 2 0;\n#X restore 0 0 pd blk;\n\
         #X obj 0 0 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 8 0 9 0;\n#X connect 9 0 8 1;\n#X connect 8 0 10 0;\n#X connect 10 1 12 1;\n\
         #X connect 10 0 11 0;\n#X connect 11 0 12 0;\n#X connect 13 0 14 0;\n#X connect 13 0 14 1;\n{wires}",
        sizes = sizes,
        resize = resize,
        wires = if resize.starts_with("#X text") {
            ""
        } else {
            "#X connect 3 2 5 1;\n#X connect 3 1 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n"
        }
    )
}

const TSC_RESIZE: &str =
    "#X obj 0 0 \\$0;\n#X obj 0 0 pack f f;\n#X msg 0 0 \\; \\$1-tbl resize \\$2;\n";
const TSC_GONE: &str = "#X text 0 0 dropped;\n#X text 0 0 dropped;\n#X text 0 0 dropped;\n";

#[test]
fn a_load_time_semicolon_resize_is_the_tables_size() {
    // A `;` part `resize N` that only load time sends to a table, by a literal name (tsa) or a dollar symbol realised
    // from the box's load message (tsb, tsc: `$1` the `[$0]` value through `pack`), is folded as a `[s NAME]` one is:
    // the patch builds as the copy with the size written in and the boxes that only fed the part gone, so `array
    // size` prints the new size and the load-time `tabwrite` fill is the table's only writer. hvcc mode folds nothing.
    let a = (
        semi_patch("tsa-tbl", 64, &TSA),
        semi_patch("tsa-tbl", 32, &refs(&without(&TSA, &[3, 4]))),
        "tsa-tbl",
    );
    let b = (
        semi_patch("\\$0-tbl", 64, &TSB),
        semi_patch("\\$0-tbl", 32, &refs(&without(&TSB, &[5, 6, 7, 8, 9]))),
        "1001-tbl",
    );
    let c = (tsc("1024", TSC_RESIZE), tsc("256", TSC_GONE), "1001-tbl");
    for (set, lit, nm) in [a, b, c] {
        for mode in MODES {
            let q = super::loadfix::fold(&loaded(&set, mode));
            let t = q.arrays.iter().find(|x| x.name == nm).expect("the table");
            assert_eq!(
                t.size,
                loaded(&lit, mode).arrays[0].size,
                "{:?} {}",
                mode,
                nm
            );
            assert!(
                !q.nodes.iter().any(|x| x.body.iter().any(|b| b == "\\;")),
                "{:?} {}",
                mode,
                nm
            );
            assert_eq!(
                loaded_ir(&set, mode),
                loaded_ir(&lit, mode),
                "{:?} {}",
                mode,
                nm
            );
        }
        let h = loaded(&set, CompatMode::Hvcc);
        assert_eq!(super::loadfix::fold(&h), h);
    }
}

#[test]
fn a_semicolon_resize_beside_a_part_to_a_receive_keeps_that_part() {
    // `[; tbl resize 32; out 7(` at load: the resize is the table's size, the part to `r out` stays, so the box is
    // `[; out 7(` and `r out` still gets 7.
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; tbl resize 32 \\; out 7;",
        "#X obj 0 0 r out;",
        "#X obj 0 0 print got;",
        "#X connect 1 0 2 0;",
        "#X connect 3 0 4 0;",
    ];
    let mut kept = top;
    kept[1] = "#X msg 0 0 \\; out 7;";
    let set = semi_patch("tbl", 64, &top);
    let lit = semi_patch("tbl", 32, &kept);
    for mode in MODES {
        let q = super::loadfix::fold(&parsed(&set, mode));
        assert_eq!(q.arrays[0].size, "32", "{:?}", mode);
        assert_eq!(
            q.node(NodeId::new(2)).expect("kept").body,
            ["\\;", "out", "7"],
            "{:?}",
            mode
        );
        assert_eq!(ir(&set, mode), ir(&lit, mode), "{:?}", mode);
    }
}

#[test]
fn a_semicolon_resize_that_is_no_load_time_size_keeps_its_refusal() {
    // A `;` resize a host receive can fire after load; a `;` part with a garray method the fold does not run (`read`)
    // beside a load-time resize; two load-time `;` resizes that disagree (which comes last is not known to the fold):
    // the table keeps its size and each `;` box its body, and the build is refused as before.
    let host = [
        "#X obj 0 0 r pin;",
        "#X msg 0 0 \\; tbl resize \\$1;",
        "#X connect 1 0 2 0;",
    ];
    let other = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; tbl resize 32 \\; tbl read x.txt;",
        "#X connect 1 0 2 0;",
    ];
    let two = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; tbl resize 32;",
        "#X msg 0 0 \\; tbl resize 16;",
        "#X connect 1 0 2 0;",
        "#X connect 1 0 3 0;",
    ];
    for top in [&host[..], &other[..], &two[..]] {
        let mut v: Vec<&str> = top.to_vec();
        v.push("#X obj 0 0 tabread tbl;");
        v.push("#X obj 0 0 loadbang;");
        let r = v.iter().filter(|l| !l.starts_with("#X connect")).count();
        let w = format!("#X connect {} 0 {} 0;", r, r - 1);
        v.push(&w);
        let t = semi_patch("tbl", 64, &v);
        for mode in MODES {
            let p = parsed(&t, mode);
            let q = super::loadfix::fold(&p);
            assert_eq!(q.arrays[0].size, "64", "{:?} {:?}", mode, top);
            assert_eq!(q.nodes, p.nodes, "{:?} {:?}", mode, top);
            let e = refusal(&t, mode);
            assert!(e.contains("tbl"), "{:?} {:?}: {}", mode, top, e);
        }
    }
}

/// jtsa: an 8-point table written at 2 and 6 by load-time `tabwrite`, then `[4( -> [; tbl resize $1(`, then `array
/// get` (Pd: the first 4 points, `0 0 33 0`), the `[t b b b]` outlets right to left.
const JTSA: [&str; 18] = [
    "#X obj 0 0 loadbang;",
    "#X obj 0 0 t b b b;",
    "#X msg 0 0 33 2;",
    "#X msg 0 0 77 6;",
    "#X obj 0 0 tabwrite tbl;",
    "#X msg 0 0 4;",
    "#X msg 0 0 \\; tbl resize \\$1;",
    "#X obj 0 0 array get tbl;",
    "#X obj 0 0 print pts;",
    "#X connect 1 0 2 0;",
    "#X connect 2 2 3 0;",
    "#X connect 2 2 4 0;",
    "#X connect 3 0 5 0;",
    "#X connect 4 0 5 0;",
    "#X connect 2 1 6 0;",
    "#X connect 6 0 7 0;",
    "#X connect 2 0 8 0;",
    "#X connect 8 0 9 0;",
];

/// jtsb (`route` the resize box): `array size` printed, then the resize `[4( -> route`, then `array size` again (Pd:
/// 64, then 4), the `[t b b b]` outlets right to left; `first` swaps the first `array size` and the resize.
fn jtsb(route: &[&str], first: bool) -> Vec<String> {
    let (a, b) = if first { (1, 2) } else { (2, 1) };
    let mut v = vec![
        "#X obj 0 0 loadbang;".to_string(),
        "#X obj 0 0 t b b b;".to_string(),
        "#X obj 0 0 array size tbl;".to_string(),
        "#X msg 0 0 4;".to_string(),
    ];
    v.extend(route.iter().map(|s| s.to_string()));
    let k = 4 + route.len();
    v.extend([
        "#X obj 0 0 array size tbl;".to_string(),
        "#X obj 0 0 print before;".to_string(),
        "#X obj 0 0 print after;".to_string(),
        "#X connect 1 0 2 0;".to_string(),
        format!("#X connect 2 {} 3 0;", a),
        format!("#X connect 3 0 {} 0;", k + 2),
        format!("#X connect 2 {} 4 0;", b),
        "#X connect 4 0 5 0;".to_string(),
        format!("#X connect 2 0 {} 0;", k + 1),
        format!("#X connect {} 0 {} 0;", k + 1, k + 3),
    ]);
    if route.len() == 2 {
        v.push("#X connect 5 0 6 0;".to_string());
    }
    v
}

const SEMI: [&str; 1] = ["#X msg 0 0 \\; tbl resize \\$1;"];
const SEND: [&str; 2] = ["#X msg 0 0 resize \\$1;", "#X obj 0 0 s tbl;"];

/// jtsc: two load-time `;` resizes in one box, 16 then 8, then `array size` (Pd: 8).
const JTSC: [&str; 9] = [
    "#X obj 0 0 loadbang;",
    "#X obj 0 0 t b b;",
    "#X msg 0 0 \\; tbl resize 16 \\; tbl resize 8;",
    "#X obj 0 0 array size tbl;",
    "#X obj 0 0 print sz;",
    "#X connect 1 0 2 0;",
    "#X connect 2 1 3 0;",
    "#X connect 2 0 4 0;",
    "#X connect 4 0 5 0;",
];

#[test]
fn a_load_time_use_of_the_table_before_its_resize_keeps_it_unfolded() {
    // In Pd's load order a `tabwrite` (jtsa) or an `array size` (jtsb through a `;` part, jtsd through `[s tbl]`)
    // reaches the table before the resize, so Pd's table has its old size then: the fold leaves the table and its
    // senders as they are, and the build keeps the second-writer refusal.
    let a = semi_patch("tbl", 8, &JTSA);
    let b = semi_patch("tbl", 64, &refs(&jtsb(&SEMI, false)));
    let d = semi_patch("tbl", 64, &refs(&jtsb(&SEND, false)));
    for (t, size) in [(a, "8"), (b, "64"), (d, "64")] {
        for mode in MODES {
            let p = parsed(&t, mode);
            let q = super::loadfix::fold(&p);
            assert_eq!(q.arrays[0].size, size, "{:?}\n{}", mode, t);
            assert_eq!(q.nodes, p.nodes, "{:?}\n{}", mode, t);
            let e = refusal(&t, mode);
            assert!(e.contains("second writer"), "{:?}: {}\n{}", mode, e, t);
        }
    }
}

#[test]
fn a_resize_before_every_load_time_use_is_the_tables_size() {
    // The resize first in the load order: jtsb's shape with the resize before both `array size` boxes, through a `;`
    // part and through `[s tbl]`; jtsc's two resizes before its `array size` (the last, 8); timbrestamp1's order (the
    // resize, then the `until` -> `tabwrite` fill) is tsc of `a_load_time_semicolon_resize_is_the_tables_size`.
    let b = semi_patch("tbl", 64, &refs(&jtsb(&SEMI, true)));
    let d = semi_patch("tbl", 64, &refs(&jtsb(&SEND, true)));
    let c = semi_patch("tbl", 64, &JTSC);
    // A store into a cold inlet before the resize is no use of the table (timbrestamp1's `[0(` into the fill's
    // `[int]` right inlet): `[3(` into `tabwrite`'s index inlet, then the resize, then `[7(` written at 3.
    let cold = semi_patch(
        "tbl",
        64,
        &[
            "#X obj 0 0 loadbang;",
            "#X obj 0 0 t b b b;",
            "#X msg 0 0 3;",
            "#X obj 0 0 tabwrite tbl;",
            "#X msg 0 0 \\; tbl resize 4;",
            "#X msg 0 0 7;",
            "#X connect 1 0 2 0;",
            "#X connect 2 2 3 0;",
            "#X connect 3 0 4 1;",
            "#X connect 2 1 5 0;",
            "#X connect 2 0 6 0;",
            "#X connect 6 0 4 0;",
        ],
    );
    for (t, size) in [(b, "4"), (d, "4"), (c, "8"), (cold, "4")] {
        for mode in MODES {
            let q = super::loadfix::fold(&parsed(&t, mode));
            assert_eq!(q.arrays[0].size, size, "{:?}\n{}", mode, t);
            ir(&t, mode);
        }
    }
    let t = tsc("1024", TSC_RESIZE);
    for mode in MODES {
        let q = super::loadfix::fold(&loaded(&t, mode));
        assert_eq!(q.arrays[0].size, "256", "{:?}", mode);
    }
}

/// A root patch: the graph `#X array t SIZE` (node 0; its `#A` points `saved`, none when empty), the `top` boxes
/// (nodes 1..) and their connections (numbered from 1), then `phasor~ 100 -> *~ 8 -> tabread4~ t -> dac~`.
fn garr_patch(top: &[&str], size: usize, saved: &[String]) -> String {
    let (conns, boxes): (Vec<&str>, Vec<&str>) =
        top.iter().partition(|l| l.starts_with("#X connect"));
    let mut s = format!(
        "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array t {} float {};\n",
        size,
        if saved.is_empty() { 0 } else { 1 }
    );
    if !saved.is_empty() {
        s.push_str(&format!("#A 0 {};\n", saved.join(" ")));
    }
    s.push_str("#X restore 0 0 graph;\n");
    for b in &boxes {
        s.push_str(b);
        s.push('\n');
    }
    let o = boxes.len() + 1;
    s.push_str(&format!(
        "#X obj 0 0 phasor~ 100;\n#X obj 0 0 *~ 8;\n#X obj 0 0 tabread4~ t;\n#X obj 0 0 dac~;\n\
         #X connect {a} 0 {b} 0;\n#X connect {b} 0 {c} 0;\n#X connect {c} 0 {d} 0;\n#X connect {c} 0 {d} 1;\n",
        a = o,
        b = o + 1,
        c = o + 2,
        d = o + 3
    ));
    for c in &conns {
        s.push_str(c);
        s.push('\n');
    }
    s
}

fn texts(v: &[f32]) -> Vec<String> {
    v.iter().map(|x| format!("{}", *x as f64)).collect()
}

fn points(q: &pdlang_front::pdparse::Patch) -> Vec<f32> {
    q.arrays[0]
        .values
        .iter()
        .map(|v| v.parse::<f64>().expect("a number") as f32)
        .collect()
}

/// Pd's `garray_dofo` sum for point `i` of an `n`-point period with two or fewer terms after the first, where the
/// source's `(j + 1) * i * phaseincr` and libpd's `(j + 1) * (i * phaseincr)` are the same double.
fn dofo_ref(n: usize, partials: &[f32], sine: bool) -> Vec<f32> {
    let inc = 2.0 * std::f64::consts::PI / n as f64;
    (0..n + 3)
        .map(|i| {
            let x = i as f64 * inc;
            let mut sum = 0.0f64;
            for (j, v) in partials.iter().enumerate() {
                let a = if sine {
                    (j as f64 + 1.0) * x
                } else {
                    j as f64 * x
                };
                sum += f64::from(*v) * if sine { a.sin() } else { a.cos() };
            }
            sum as f32
        })
        .collect()
}

/// A folded table builds the IR of the same patch with the senders made comments and the points saved.
fn same_as_saved(top: &[&str], size: usize, saved: &[String], gone: &[usize], mode: CompatMode) {
    let t = garr_patch(top, size, saved);
    let q = super::loadfix::fold(&parsed(&t, mode));
    let pts = texts(&points(&q));
    let n: usize = q.arrays[0].size.parse().expect("a size");
    let kept = without(top, gone);
    let lit = garr_patch(&refs(&kept), n, &pts);
    assert_eq!(ir(&t, mode), ir(&lit, mode), "{:?}", mode);
}

#[test]
fn a_load_time_sinesum_is_the_tables_points() {
    // Pd's `sinesum 8 1 0.5`: the table resized to 8 + 3 points, each `sin(x) + 0.5 sin(2x)`, `x = 2 pi i / 8`; the
    // `;` box and the loadbang that fed only it go.
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; t sinesum 8 1 0.5;",
        "#X connect 1 0 2 0;",
    ];
    for mode in MODES {
        let q = super::loadfix::fold(&parsed(&garr_patch(&top, 4, &[]), mode));
        assert_eq!(q.arrays[0].size, "11", "{:?}", mode);
        assert_eq!(points(&q), dofo_ref(8, &[1.0, 0.5], true), "{:?}", mode);
        assert!(
            q.node(NodeId::new(1)).is_none() && q.node(NodeId::new(2)).is_none(),
            "{:?}",
            mode
        );
        same_as_saved(&top, 4, &[], &[1, 2], mode);
    }
}

#[test]
fn a_load_time_cosinesum_is_the_tables_points() {
    // `cosinesum 4 0.25 0.5 0.25`: 7 points of `0.25 + 0.5 cos(x) + 0.25 cos(2x)` over the table's 9 saved points.
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; t cosinesum 4 0.25 0.5 0.25;",
        "#X connect 1 0 2 0;",
    ];
    let saved = texts(&[0.5; 9]);
    for mode in MODES {
        let q = super::loadfix::fold(&parsed(&garr_patch(&top, 9, &saved), mode));
        assert_eq!(q.arrays[0].size, "7", "{:?}", mode);
        assert_eq!(
            points(&q),
            dofo_ref(4, &[0.25, 0.5, 0.25], false),
            "{:?}",
            mode
        );
        same_as_saved(&top, 9, &saved, &[1, 2], mode);
    }
}

#[test]
fn a_load_time_normalize_scales_the_saved_points() {
    // `normalize 0.5` over saved points: each times 0.5 / 0.4 (the largest magnitude), in double; `normalize` with no
    // factor or one of 0 or less is `normalize 1`; over zeros (a resize's new points) it leaves them.
    let saved = texts(&[0.1, -0.4, 0.2, 0.3]);
    for (msg, f) in [
        ("normalize 0.5", 0.5f64),
        ("normalize", 1.0),
        ("normalize -2", 1.0),
    ] {
        let m = format!("#X msg 0 0 \\; t {};", msg);
        let top = ["#X obj 0 0 loadbang;", m.as_str(), "#X connect 1 0 2 0;"];
        for mode in MODES {
            let q = super::loadfix::fold(&parsed(&garr_patch(&top, 4, &saved), mode));
            let want: Vec<f32> = [0.1f32, -0.4, 0.2, 0.3]
                .iter()
                .map(|v| (f64::from(*v) * (f / f64::from(0.4f32))) as f32)
                .collect();
            assert_eq!(q.arrays[0].size, "4", "{:?} {}", mode, msg);
            assert_eq!(points(&q), want, "{:?} {}", mode, msg);
            same_as_saved(&top, 4, &saved, &[1, 2], mode);
        }
    }
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; t resize 32 \\; t normalize 1;",
        "#X connect 1 0 2 0;",
    ];
    for mode in MODES {
        let q = super::loadfix::fold(&parsed(&garr_patch(&top, 64, &[]), mode));
        assert_eq!(q.arrays[0].size, "32", "{:?}", mode);
        assert_eq!(points(&q), vec![0.0; 32], "{:?}", mode);
    }
}

#[test]
fn a_resize_then_a_sinesum_takes_its_size_plus_3() {
    // The table declared 50, resized to 100, then `sinesum 16 1`: Pd resizes it again, to 19.
    let top = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; t resize 100 \\; t sinesum 16 1;",
        "#X connect 1 0 2 0;",
    ];
    for mode in MODES {
        let q = super::loadfix::fold(&parsed(&garr_patch(&top, 50, &[]), mode));
        assert_eq!(q.arrays[0].size, "19", "{:?}", mode);
        assert_eq!(points(&q), dofo_ref(16, &[1.0], true), "{:?}", mode);
        same_as_saved(&top, 50, &[], &[1, 2], mode);
    }
}

#[test]
fn a_garray_message_the_fold_does_not_run_keeps_its_refusal() {
    // A size that is no power of two (Pd posts "rounding to 4 points"), a `sinesum` with no partial (Pd's error), a
    // symbol factor, a size past the tables' limit: the table and the boxes stay, and the build is refused by name.
    for (msg, want) in [
        ("sinesum 6 1", "a `sinesum` message sent to table `t`"),
        ("sinesum 8", "a `sinesum` message sent to table `t`"),
        (
            "cosinesum 3 1 0.5",
            "a `cosinesum` message sent to table `t`",
        ),
        ("normalize foo", "a `normalize` message sent to table `t`"),
        ("sinesum 2097152 1", "a `sinesum` message sent to table `t`"),
    ] {
        let m = format!("#X msg 0 0 \\; t {};", msg);
        let top = ["#X obj 0 0 loadbang;", m.as_str(), "#X connect 1 0 2 0;"];
        let t = garr_patch(&top, 4, &[]);
        for mode in MODES {
            let p = parsed(&t, mode);
            let q = super::loadfix::fold(&p);
            assert_eq!(q.arrays[0].size, "4", "{:?} {}", mode, msg);
            assert_eq!(q.nodes, p.nodes, "{:?} {}", mode, msg);
            let e = refusal(&t, mode);
            assert!(e.contains(want), "{:?} {}: {}", mode, msg, e);
            // The rounded sizes say why (Pd's console post); the others keep the generic text.
            let why = match msg {
                "sinesum 6 1" => Some("rounds it to 4 points and posts \"rounding to 4 points\""),
                "cosinesum 3 1 0.5" => {
                    Some("rounds it to 2 points and posts \"rounding to 2 points\"")
                }
                _ => None,
            };
            match why {
                Some(w) => assert!(e.contains(w), "{:?} {}: {}", mode, msg, e),
                None => assert!(!e.contains("rounding"), "{:?} {}: {}", mode, msg, e),
            }
        }
    }
}

#[test]
fn a_run_time_message_to_the_table_keeps_the_load_time_fold() {
    // A load-time `sinesum` and a `normalize` that only a host receive or a clock fires: the table takes the sinesum's
    // points, the run-time box stays, and the queue runs it on the table's cells when it arrives.
    for src in ["#X obj 0 0 r pin;", "#X obj 0 0 delay 10;"] {
        let top = [
            "#X obj 0 0 loadbang;",
            "#X msg 0 0 \\; t sinesum 8 1;",
            src,
            "#X msg 0 0 \\; t normalize 1;",
            "#X connect 1 0 2 0;",
            "#X connect 1 0 3 0;",
            "#X connect 3 0 4 0;",
        ];
        let mut top = top.to_vec();
        if src.contains("r pin") {
            top.retain(|l| *l != "#X connect 1 0 3 0;");
        }
        let t = garr_patch(&top, 4, &[]);
        for mode in MODES {
            let p = parsed(&t, mode);
            let q = super::loadfix::fold(&p);
            assert_eq!(q.arrays[0].size, "11", "{:?} {}", mode, src);
            assert_eq!(points(&q), dofo_ref(8, &[1.0], true), "{:?} {}", mode, src);
            assert!(q.node(NodeId::new(2)).is_none(), "{:?} {}", mode, src);
            assert_eq!(
                q.node(NodeId::new(4)),
                p.node(NodeId::new(4)),
                "{:?} {}",
                mode,
                src
            );
            assert!(ir(&t, mode).contains("norm.scale"), "{:?} {}", mode, src);
        }
    }
    // A box both load time and a host receive fire sends at load too, which the fold does not split: unfolded.
    let both = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; t sinesum 8 1;",
        "#X obj 0 0 r pin;",
        "#X msg 0 0 \\; t normalize 1;",
        "#X connect 1 0 2 0;",
        "#X connect 1 0 4 0;",
        "#X connect 3 0 4 0;",
    ];
    for mode in MODES {
        let q = super::loadfix::fold(&parsed(&garr_patch(&both, 4, &[]), mode));
        assert_eq!(q.arrays[0].size, "4", "{:?}", mode);
    }
}

#[test]
fn the_load_order_of_a_fan_out_is_its_connection_order() {
    // One loadbang into a `normalize 0.5` box (node 2) and a `sinesum` box (node 3): Pd sends along an outlet's
    // connections in the order they were made, whatever the boxes' order. Sinesum first: the points normalized to
    // 0.5; normalize first (over zeros, a no-op): the sinesum's points.
    let boxes = [
        "#X obj 0 0 loadbang;",
        "#X msg 0 0 \\; t normalize 0.5;",
        "#X msg 0 0 \\; t sinesum 8 1;",
    ];
    let sine = dofo_ref(8, &[1.0], true);
    let mut normed = sine.clone();
    super::garrfold::normalize(&mut normed, 0.5);
    let (to_sine, to_norm) = ("#X connect 1 0 3 0;", "#X connect 1 0 2 0;");
    for (wires, want) in [([to_sine, to_norm], normed), ([to_norm, to_sine], sine)] {
        let mut top = boxes.to_vec();
        top.extend(wires);
        for mode in MODES {
            let q = super::loadfix::fold(&parsed(&garr_patch(&top, 4, &[]), mode));
            assert_eq!(points(&q), want, "{:?} {:?}", mode, wires);
        }
    }
}

#[test]
fn five_or_more_partials_sum_in_libpds_lanes() {
    // Partials 1..4k in two lanes, then the rest one by one (garrfold.rs's module text): the same sum as the source's
    // to well within a float's precision; a size of 0 is 4096.
    for k in [4usize, 5, 6, 9, 13] {
        let partials: Vec<f32> = (0..k).map(|j| 1.0 / (j as f32 + 1.0)).collect();
        let got = super::garrfold::dofo(64.0, &partials, true).expect("folds");
        let inc = 2.0 * std::f64::consts::PI / 64.0;
        for (i, g) in got.iter().enumerate() {
            let x = i as f64 * inc;
            let src: f64 = partials
                .iter()
                .enumerate()
                .map(|(j, v)| f64::from(*v) * ((j as f64 + 1.0) * x).sin())
                .sum();
            assert!(
                (f64::from(*g) - src).abs() < 1e-6,
                "{} partials, point {}",
                k,
                i
            );
        }
    }
    assert_eq!(
        super::garrfold::dofo(0.0, &[1.0], false).map(|v| v.len()),
        Some(4099)
    );
}
