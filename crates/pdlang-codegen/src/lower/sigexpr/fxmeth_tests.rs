//! libpd / pdlang mode: `fexpr~`'s `stop`, `start`, `clear` and `set` (`src/x_vexp_if.c` `expr_stop`, `expr_start`,
//! `fexpr_tilde_clear`, `fexpr_tilde_set`; their carriers: `pdlang_control`'s `desugar::pd_sigmeth_inlets`, the
//! kernel: [`super::eval_pd_fexpr`]). The JIT of the ctx module against the box run without them: while stopped every
//! output is 0 and the history waits, so `start` resumes where `stop` left it; `clear` restarts the box from zero
//! history; `clear x#` / `clear y#` and `set` write one previous-block buffer (against a reference model). The suite's
//! `fxmeth_*` and `fxctl_clear` rows check the same against libpd.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const N: usize = 64 * 8;

/// The left dac~ channel of `pd` in `mode` over `N` samples (ctx ABI, 64-sample calls).
fn run(pd: &str, mode: CompatMode) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).expect("parses");
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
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
    let mut l = Vec::new();
    unsafe { init.call(cp, 48000.0) };
    while l.len() < N {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
    }
    l
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// `got` is `want` bit for bit; else the first differing sample and both values.
fn same(got: &[f32], want: &[f32], what: &str) {
    if let Some(i) = (0..got.len().max(want.len()))
        .find(|&i| got.get(i).map(|v| v.to_bits()) != want.get(i).map(|v| v.to_bits()))
    {
        panic!(
            "{}: sample {}: {:?} vs {:?}",
            what,
            i,
            got.get(i),
            want.get(i)
        );
    }
}

/// `[sig~ 1]` (0) into `[fexpr~ $x1[-1] + $y1*0.5]` (1) -> `[dac~]` (2); each of `msgs` a `[loadbang]` ->
/// `[delay MS]` -> `[MSG(` chain into the fexpr~'s left inlet (`MS` 0: no delay). At 48 kHz a delay fires before
/// the 64-sample tick its time falls in (Pd's `sched_tick`: a clock whose time is before the tick's end,
/// `src/m_sched.c` 367-370): 1.5 ms (72 samples) before tick 1, 3 ms (144) before tick 2, 4.5 ms (216) before tick 3.
fn fx(msgs: &[(&str, f64)]) -> String {
    fx_box("\\$x1[-1] + \\$y1*0.5", msgs)
}

/// [`fx`] with the box `fexpr~ BODY`.
fn fx_box(body: &str, msgs: &[(&str, f64)]) -> String {
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 1;\n#X obj 20 80 fexpr~ {};\n\
         #X obj 20 140 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        body
    );
    let mut wires = String::new();
    let mut next = 3;
    for (m, ms) in msgs {
        s.push_str("#X obj 200 20 loadbang;\n");
        if *ms > 0.0 {
            s.push_str(&format!("#X obj 200 50 delay {};\n", ms));
            wires.push_str(&format!("#X connect {} 0 {} 0;\n", next, next + 1));
            next += 1;
        }
        s.push_str(&format!("#X msg 200 80 {};\n", m));
        wires.push_str(&format!(
            "#X connect {} 0 {} 0;\n#X connect {} 0 1 0;\n",
            next,
            next + 1,
            next + 1
        ));
        next += 2;
    }
    s + &wires
}

/// A `stop` at load: every output 0. A `stop` before tick 1 and a `start` before tick 3: ticks 1 and 2 output 0, and
/// tick 3 on is the free-running box from tick 1 on (its history held across the stop, its input a constant).
#[test]
fn stop_zeroes_and_start_resumes() {
    for mode in PD_MODES {
        let free = run(&fx(&[]), mode);
        assert!(free[64..].iter().all(|v| *v != 0.0), "{:?}", mode);
        let l = run(&fx(&[("stop", 0.0)]), mode);
        assert!(
            l.iter().all(|v| v.to_bits() == 0),
            "{:?} stop: {:?}",
            mode,
            &l[..4]
        );
        let l = run(&fx(&[("stop", 1.5), ("start", 4.5)]), mode);
        assert_eq!(bits(&l[..64]), bits(&free[..64]), "{:?}", mode);
        assert!(l[64..192].iter().all(|v| v.to_bits() == 0), "{:?}", mode);
        assert_eq!(bits(&l[192..]), bits(&free[64..N - 128]), "{:?}", mode);
    }
}

/// A `clear` before tick 2 zeroes the input and output history: tick 2 on is the box from its start. While stopped
/// a `clear` still zeroes it (`stop` at load, `clear` and `start` before tick 2).
#[test]
fn clear_restarts_the_history() {
    for mode in PD_MODES {
        let free = run(&fx(&[]), mode);
        let l = run(&fx(&[("clear", 3.0)]), mode);
        assert_eq!(bits(&l[..128]), bits(&free[..128]), "{:?}", mode);
        assert_eq!(bits(&l[128..]), bits(&free[..N - 128]), "{:?}", mode);
        let l = run(&fx(&[("stop", 0.0), ("clear", 3.0), ("start", 3.0)]), mode);
        assert!(l[..128].iter().all(|v| v.to_bits() == 0), "{:?}", mode);
        assert_eq!(bits(&l[128..]), bits(&free[..N - 128]), "{:?}", mode);
    }
}

/// One write of a previous-block buffer in [`model`]: (`$x1`'s buffer, else `$y1`'s; None to zero it, or the values
/// from 1 sample back on).
type Op<'a> = (bool, Option<&'a [f32]>);

/// The one-expression box `y = x[-a] + y[-b] * k` (`fexpr~ $x1[-a] + $y1[-b]*k`) of input 1 from sample 0 as Pd
/// computes it, with the previous-block buffers written as `ops` say before tick 2 (sample 128).
fn model(a: usize, b: usize, k: f32, ops: &[Op]) -> Vec<f32> {
    const T: usize = 128;
    let mut x = vec![0f32; N + T];
    let mut y = vec![0f32; N + T];
    let mut out = Vec::with_capacity(N);
    let at = |n: usize| n + 64; // index of sample n (from 64 samples before sample 0)
    for n in 0..N {
        if n == T {
            for (isx, op) in ops {
                let h = if *isx { &mut x } else { &mut y };
                match op {
                    None => h[at(T - 64)..at(T)].iter_mut().for_each(|v| *v = 0.0),
                    Some(vs) => {
                        for (i, v) in vs.iter().enumerate() {
                            h[at(T - 1 - i)] = *v;
                        }
                    }
                }
            }
        }
        x[at(n)] = 1.0;
        y[at(n)] = x[at(n) - a] + y[at(n) - b] * k;
        out.push(y[at(n)]);
    }
    out
}

/// `clear x1`, `clear y1`, `set x1 v`, `set y1 v ...`, `set v` (`$y1[-1]`) and `set y v` before tick 2: each writes
/// the previous-block buffer it names, and the box runs on from it (the reference: [`model`]). A value past the furthest
/// sample the box reads back changes nothing.
#[test]
fn clear_and_set_write_one_buffer() {
    let one = fx(&[]);
    let cases: [(&str, Op); 6] = [
        ("clear x1", (true, None)),
        ("clear y1", (false, None)),
        ("set x1 0.25", (true, Some(&[0.25]))),
        ("set y1 7 9", (false, Some(&[7.0, 9.0]))),
        ("set 3", (false, Some(&[3.0]))),
        ("set y 2", (false, Some(&[2.0]))),
    ];
    for mode in PD_MODES {
        same(
            &run(&one, mode),
            &model(1, 1, 0.5, &[]),
            &format!("{:?}", mode),
        );
        for (m, op) in cases {
            let l = run(&fx(&[(m, 3.0)]), mode);
            same(&l, &model(1, 1, 0.5, &[op]), &format!("{:?} {}", mode, m));
        }
    }
}

/// `set x1 4 5 6` and `set y1 7 8` before tick 2 into a box reading three samples back of `$x1` and two of `$y1`: the
/// values go 1, 2, 3 samples back, read over the tick's first samples; with a `clear y1` after them (its box's edge
/// first) the clear applies first, as the carriers' order is.
#[test]
fn set_fills_the_buffer_backwards() {
    let body = "\\$x1[-3] + \\$y1[-2]*0.25";
    for mode in PD_MODES {
        let l = run(
            &fx_box(body, &[("set x1 4 5 6", 3.0), ("set y1 7 8", 3.0)]),
            mode,
        );
        let ops: [Op; 2] = [(true, Some(&[4.0, 5.0, 6.0])), (false, Some(&[7.0, 8.0]))];
        same(&l, &model(3, 2, 0.25, &ops), &format!("{:?} set", mode));
        let l = run(
            &fx_box(body, &[("clear y1", 3.0), ("set y1 7 8", 3.0)]),
            mode,
        );
        let ops: [Op; 2] = [(false, None), (false, Some(&[7.0, 8.0]))];
        same(
            &l,
            &model(3, 2, 0.25, &ops),
            &format!("{:?} clear, set", mode),
        );
    }
}

/// Which method messages the lowering builds (`expr::boxes::pd_fexpr_meth`) into `fexpr~ $x1[-1] + $x3 ; $y2`
/// (inlet 2 takes no signal) and which it refuses with Pd's post.
#[test]
fn which_methods_are_lowered() {
    use super::FexprMeth as M;
    let p = |m: &str| {
        let t = format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 80 fexpr~ \\$x1[-1] + \\$x3 \\; \\$y2;\n#X msg 20 20 {};\n",
            m
        );
        pdparse::parse_patch(&t).expect("parses")
    };
    let meth = |m: &str| {
        let q = p(m);
        super::pd_fexpr_meth(
            q.node(NodeId::new(1)).unwrap(),
            q.node(NodeId::new(0)).unwrap(),
        )
    };
    for (m, want) in [
        ("stop", M::Stop),
        ("start", M::Start),
        ("clear", M::Clear),
        ("set", M::Nop),
        ("clear x", M::ClearX(1)),
        ("clear x3", M::ClearX(3)),
        ("clear y2", M::ClearY(2)),
        ("set 1 2", M::SetFirst(vec![1.0, 2.0])),
        ("set y 0.5 foo", M::SetY(1, vec![0.5, 0.0])),
        ("set x3 1e2", M::SetX(3, vec![100.0])),
    ] {
        assert_eq!(meth(m), Some(Ok(want)), "{}", m);
    }
    for (m, post) in [
        ("clear x1 y1", "usage"),
        ("clear 2", "usage"),
        ("clear z", "usage"),
        ("clear x0", "bad clear x vector number"),
        ("clear x2", "no signal at inlet 2"),
        ("clear y3", "only 2 outlets"),
        ("set x2 1", "no signal at inlet 2"),
        ("set y1", "no argument to set"),
        ("set 1 2 3", "only 2 outlets available"),
        ("set foo 1", "set val"),
        ("clear x-1", "bad vector number"),
    ] {
        match meth(m) {
            Some(Err(e)) => assert!(
                e.contains(super::FEXPR_PD_METHOD_REFUSAL) && e.contains(post),
                "{}: {}",
                m,
                e
            ),
            r => panic!("{}: {:?}", m, r),
        }
    }
    let long = format!("set y1 {}", vec!["1"; 65].join(" "));
    assert!(matches!(meth(&long), Some(Err(e)) if e.contains("65 set values")));
    for m in ["bang", "set \\$1", "clear \\, stop", "foo 1"] {
        assert_eq!(meth(m), None, "{}", m);
    }
}

/// A box with no lowered method keeps its slot size; one with a method has the `clear` count's word after it, and
/// one more per `clear x#` / `clear y#` / `set` method.
#[test]
fn the_slot_has_the_count_word_only_with_a_method() {
    for (msgs, more) in [
        (&[][..], 0),
        (&[("stop", 0.0)][..], 1),
        (&[("set y1 2", 0.0)][..], 2),
        (
            &[("set y1 2", 0.0), ("clear x1", 0.0), ("set y1 2", 0.0)][..],
            3,
        ),
    ] {
        let mut p = pdparse::parse_patch(&fx(msgs)).expect("parses");
        p.compat = CompatMode::Libpd;
        let (p, _) = pdlang_control::control::drop_plain_inlet_messages_named(&p);
        let n = p.node(NodeId::new(1)).expect("fexpr~");
        let b = super::pd_fexpr_box(n).expect("box");
        assert_eq!(
            super::pd_fexpr_slot_words(&p, NodeId::new(1), &b),
            b.words() + more
        );
    }
}
