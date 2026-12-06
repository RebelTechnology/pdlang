//! libpd / pdlang mode: `fexpr~`'s `stop`, `start` and bare `clear` (`src/x_vexp_if.c` `expr_stop`, `expr_start`,
//! `fexpr_tilde_clear`; their carriers: `pdlang_control`'s `desugar::pd_sigmeth_inlets`, the kernel:
//! [`super::eval_pd_fexpr`]). The JIT of the ctx module against the box run without them: while stopped every output
//! is 0 and the history waits, so `start` resumes where `stop` left it; `clear` restarts the box from zero history. The
//! suite's `fxmeth_*` and `fxctl_clear` rows check the same against libpd.

use crate::lower::*;
use inkwell::context::Context;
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

/// `[sig~ 1]` (0) into `[fexpr~ $x1[-1] + $y1*0.5]` (1) -> `[dac~]` (2); each of `msgs` a `[loadbang]` ->
/// `[delay MS]` -> `[MSG(` chain into the fexpr~'s left inlet (`MS` 0: no delay). At 48 kHz a delay fires before
/// the 64-sample tick its time falls in (Pd's `sched_tick`: a clock whose time is before the tick's end,
/// `src/m_sched.c` 367-370): 1.5 ms (72 samples) before tick 1, 3 ms (144) before tick 2, 4.5 ms (216) before tick 3.
fn fx(msgs: &[(&str, f64)]) -> String {
    let mut s = String::from(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 1;\n#X obj 20 80 fexpr~ \\$x1[-1] + \\$y1*0.5;\n\
         #X obj 20 140 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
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

/// A box with no lowered method keeps its slot size; one with a method has the `clear` count's word after it.
#[test]
fn the_slot_has_the_count_word_only_with_a_method() {
    for (msgs, more) in [(&[][..], 0), (&[("stop", 0.0)][..], 1)] {
        let mut p = pdparse::parse_patch(&fx(msgs)).expect("parses");
        p.compat = CompatMode::Libpd;
        let (p, _) = pdlang_control::control::drop_plain_inlet_messages_named(&p);
        let n = p.node(1).expect("fexpr~");
        let b = super::pd_fexpr_box(n).expect("box");
        assert_eq!(super::pd_fexpr_slot_words(&p, 1, &b), b.words() + more);
    }
}
