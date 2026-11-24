//! libpd / pdlang-mode `print~` (Pd's block post, `d_misc.c:22-85`, on the run-time queue): the text the module hands
//! the host against glibc's `%.4g` in Pd's layout, the count rule, the order of several `print~`, the symbols a patch
//! gains, and what is not built, refused by a text that names it, in both modes. The lowering itself is checked against
//! libpd by the `p260` probes of `harness/testdata/printtilde-cycle260/` (`ci/run.sh vanobj-pd`).
use super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_control::control::{hv_hash_str, ControlPlan, QueuePlan};
use pdlang_front::pdparse::CompatMode;
use std::cell::RefCell;
use std::os::raw::{c_char, c_int};

const HEAD: &str = "#N canvas 0 0 450 300 12;\n";
const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

extern "C" {
    fn snprintf(buf: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
}

/// glibc's `%.4g` of `v` as a double, which is what Pd formats (`d_misc.c:42`: `startpost("%.4g  ", *fp++)`).
fn glibc(v: f32) -> String {
    let mut buf = [0 as c_char; 64];
    let n = unsafe { snprintf(buf.as_mut_ptr(), buf.len(), c"%.4g".as_ptr(), v as f64) };
    assert!(n > 0 && (n as usize) < buf.len());
    buf[..n as usize].iter().map(|c| *c as u8 as char).collect()
}

/// What Pd posts for `label` and one block of 64 samples: `label:` and eight rows of eight values, `%.4g` and two
/// spaces each, every line ended by a newline.
fn pd_text(label: &str, block: &[f32; 64]) -> String {
    let mut s = format!("{}:\n", label);
    for (i, v) in block.iter().enumerate() {
        s.push_str(&glibc(*v));
        s.push_str("  ");
        if i % 8 == 7 {
            s.push('\n');
        }
    }
    s
}

/// The refusal of `text` in `mode` (the ctx module's build).
fn refusal(text: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let e = build_ctx_module_from_graph_opts(&ctx, "t", &patch, None, DEFAULT_MAX_SR)
        .expect_err("refused");
    e
}

/// Whether `text` builds in `mode`.
fn builds(text: &str, mode: CompatMode) -> bool {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let ok = build_ctx_module_from_graph_opts(&ctx, "t", &patch, None, DEFAULT_MAX_SR).is_ok();
    ok
}

/// The control plan of `text` in `mode`.
fn plan(text: &str, mode: CompatMode) -> ControlPlan {
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    ControlPlan::build(&p).expect("lowers").expect("engaged")
}

fn queue(text: &str, mode: CompatMode) -> QueuePlan {
    plan(text, mode).queue.expect("a run-time queue plan")
}

/// `adc~ -> print~ <args>`, a host receiver `r hb` into the `print~` (the message that arms it) and `adc~ -> dac~` (a
/// sink). Node 1 is the `print~`.
fn adc_patch(args: &str) -> String {
    format!(
        "{}#X obj 10 10 adc~ 1;\n#X obj 10 50 print~ {};\n#X obj 100 10 r hb;\n#X obj 10 90 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 1 0;\n#X connect 0 0 3 0;\n",
        HEAD, args
    )
}

/// `phasor~ -> print~ A`, the message coming from `src` (an object line, node 3; node 1 is the `print~`).
fn ph_patch(src: &str) -> String {
    format!(
        "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 print~ A;\n#X obj 10 90 dac~;\n#X obj 100 10 {};\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 1 0;\n",
        HEAD, src
    )
}

thread_local! {
    static POSTS: RefCell<Vec<(u32, String)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn str_hook(_ctx: *mut u8, ts: u32, s: *const c_char) {
    let text = unsafe { std::ffi::CStr::from_ptr(s) }
        .to_string_lossy()
        .into_owned();
    POSTS.with(|p| p.borrow_mut().push((ts, text)));
}

/// JIT run of the ctx module of `text` in `mode` at 48 kHz, `ticks` ticks of 64 samples, the host calling
/// `pdlang_process_in` once per tick: before tick `t`, each of `msgs(t)` is sent to the receiver `hb` (`Some(f)` a
/// float, `None` a bang), and the input is `input(t)`. Returns the posts of each tick, `(ts, text)`.
fn run(
    text: &str,
    mode: CompatMode,
    ticks: usize,
    msgs: &dyn Fn(usize) -> Vec<Option<f32>>,
    input: &dyn Fn(usize) -> [f32; 64],
) -> Vec<Vec<(u32, String)>> {
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *const f32, *mut f32, i32);
    type ProcOutFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(text).expect("parses");
    patch.compat = mode;
    let m =
        build_ctx_module_from_graph_opts(&ctx, "t", &patch, None, DEFAULT_MAX_SR).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m.get_function("pdlang_host_print_str").expect("text hook");
    ee.add_global_mapping(&f, str_hook as *const () as usize);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    // a module with an `adc~` exports `pdlang_process_in` instead of `pdlang_process`
    let proc_in = unsafe { ee.get_function::<ProcFn>("pdlang_process_in") }.ok();
    let proc_ = unsafe { ee.get_function::<ProcOutFn>("pdlang_process") }.ok();
    let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.expect("host receiver");
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz.div_ceil(16)];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    POSTS.with(|p| p.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let hash = hv_hash_str("hb");
    let mut out = vec![0f32; 2 * 64];
    let mut posts = Vec::new();
    for t in 0..ticks {
        for msg in msgs(t) {
            let rc = match msg {
                Some(f) => unsafe { send.call(cp, hash, 0.0, &f, 1) },
                None => unsafe { send.call(cp, hash, 0.0, std::ptr::null(), 0) },
            };
            assert_eq!(rc, 1, "a host message is queued");
        }
        let block = input(t);
        match (&proc_in, &proc_) {
            (Some(p), _) => unsafe { p.call(cp, block.as_ptr(), out.as_mut_ptr(), 64) },
            (None, Some(p)) => unsafe { p.call(cp, out.as_mut_ptr(), 64) },
            _ => panic!("no process entry point"),
        }
        posts.push(POSTS.with(|p| p.borrow_mut().drain(..).collect()));
    }
    posts
}

fn xorshift(s: &mut u32) -> u32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    *s
}

/// The blocks of the string test: a ramp, the shapes `%.4g` is hard on, zeros, large negatives and random bit
/// patterns (subnormals, infinities and NaNs among them).
fn blocks() -> Vec<[f32; 64]> {
    let mut v: Vec<[f32; 64]> = Vec::new();
    v.push(std::array::from_fn(|i| (448 + i) as f32 / 4096.0));
    let shapes = [
        0.0,
        -0.0,
        -1.5,
        1e-5,
        12345.0,
        99999.5,
        1e5,
        123456.0,
        1e-4,
        1.234e-5,
        1e-40,
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        -f32::NAN,
        0.99995,
        9999.5,
        1e-45,
        -1e-45,
        0.5,
        1.0 / 3.0,
    ];
    let mut s = 260u32;
    v.push(std::array::from_fn(|i| {
        if i < shapes.len() {
            shapes[i]
        } else {
            f32::from_bits(xorshift(&mut s))
        }
    }));
    v.push([0.0; 64]);
    v.push(std::array::from_fn(|i| -1e30 * (i as f32 + 1.0) * 3.0e6));
    for _ in 0..4 {
        v.push(std::array::from_fn(|_| f32::from_bits(xorshift(&mut s))));
    }
    v
}

#[test]
fn the_module_posts_pds_text_for_every_block() {
    // one tick per block, a bang before each: the string is `label:` and the eight rows of `%.4g  `, as glibc writes
    // them, 0 mismatches
    let blocks = blocks();
    for mode in MODES {
        for label in ["V", "print~"] {
            let args = if label == "V" { "V" } else { "" };
            let got = run(
                &adc_patch(args),
                mode,
                blocks.len(),
                &|_| vec![None],
                &|t| blocks[t],
            );
            let mut bad = 0;
            for (t, g) in got.iter().enumerate() {
                assert_eq!(g.len(), 1, "{:?} tick {}: {:?}", mode, t, g);
                let (ts, text) = &g[0];
                assert_eq!(*ts, 64 * (t as u32 + 1), "{:?} tick {}", mode, t);
                if *text != pd_text(label, &blocks[t]) {
                    bad += 1;
                    eprintln!(
                        "{:?} tick {}:\n{}\nwant:\n{}",
                        mode,
                        t,
                        text,
                        pd_text(label, &blocks[t])
                    );
                }
            }
            assert_eq!(
                bad,
                0,
                "{:?} {}: {} of {} blocks differ",
                mode,
                label,
                bad,
                got.len()
            );
        }
    }
}

#[test]
fn a_print_with_no_signal_posts_zeros() {
    // an armed `print~` with nothing connected to its inlet but the message: the stage is never written
    let text = format!(
        "{}#X obj 10 50 print~ Z;\n#X obj 100 10 r hb;\n#X obj 10 10 osc~ 100;\n#X obj 10 90 dac~;\n\
         #X connect 1 0 0 0;\n#X connect 2 0 3 0;\n",
        HEAD
    );
    for mode in MODES {
        let got = run(
            &text,
            mode,
            2,
            &|t| if t == 0 { vec![None] } else { vec![] },
            &|_| [0.0; 64],
        );
        assert_eq!(got[0].len(), 1, "{:?}", mode);
        assert_eq!(got[0][0].1, pd_text("Z", &[0.0; 64]), "{:?}", mode);
        assert!(got[1].is_empty(), "{:?}", mode);
    }
}

/// The number of posts of each of `ticks` ticks when tick `t` receives `msgs(t)` first.
fn counts(mode: CompatMode, ticks: usize, msgs: &dyn Fn(usize) -> Vec<Option<f32>>) -> Vec<usize> {
    run(&adc_patch("A"), mode, ticks, msgs, &|_| [0.0; 64])
        .iter()
        .map(|p| p.len())
        .collect()
}

#[test]
fn the_count_is_pds_rule() {
    // `print_bang` sets the count to 1; `print_float` sets it to the integer part of the float (a negative is 0), it
    // does not add; the count falls by one at each tick it posts
    for mode in MODES {
        let c = |ticks, f: &dyn Fn(usize) -> Vec<Option<f32>>| counts(mode, ticks, f);
        // a bang
        assert_eq!(
            c(3, &|t| if t == 0 { vec![None] } else { vec![] }),
            [1, 0, 0],
            "{:?} bang",
            mode
        );
        // two bangs in one tick: one post (a bang sets the count to 1)
        assert_eq!(
            c(3, &|t| if t == 0 { vec![None, None] } else { vec![] }),
            [1, 0, 0],
            "{:?} two bangs",
            mode
        );
        // two bangs in two ticks: two posts
        assert_eq!(
            c(3, &|t| if t < 2 { vec![None] } else { vec![] }),
            [1, 1, 0],
            "{:?} two ticks",
            mode
        );
        // the float 3: three consecutive ticks
        assert_eq!(
            c(5, &|t| if t == 0 { vec![Some(3.0)] } else { vec![] }),
            [1, 1, 1, 0, 0],
            "{:?} 3",
            mode
        );
        // 2.7 arms 2
        assert_eq!(
            c(4, &|t| if t == 0 { vec![Some(2.7)] } else { vec![] }),
            [1, 1, 0, 0],
            "{:?} 2.7",
            mode
        );
        // a negative float, 0.5 and a NaN arm nothing
        for f in [-3.0, -0.5, 0.5, 0.0, f32::NAN, f32::NEG_INFINITY] {
            assert_eq!(
                c(3, &|t| if t == 0 { vec![Some(f)] } else { vec![] }),
                [0, 0, 0],
                "{:?} {}",
                mode,
                f
            );
        }
        // a float sets the count, a bang after it too: 3 then a bang in the same tick posts once
        assert_eq!(
            c(4, &|t| if t == 0 {
                vec![Some(3.0), None]
            } else {
                vec![]
            }),
            [1, 0, 0, 0],
            "{:?} 3 then bang",
            mode
        );
        // and the last message wins: a bang, then 3
        assert_eq!(
            c(5, &|t| if t == 0 {
                vec![None, Some(3.0)]
            } else {
                vec![]
            }),
            [1, 1, 1, 0, 0],
            "{:?} bang then 3",
            mode
        );
        // a float while armed sets the count again: 5, then 1 in the second tick
        assert_eq!(
            c(5, &|t| match t {
                0 => vec![Some(5.0)],
                1 => vec![Some(1.0)],
                _ => vec![],
            }),
            [1, 1, 0, 0, 0],
            "{:?} 5 then 1",
            mode
        );
        // a float past the integer range saturates: it keeps posting
        assert_eq!(
            c(6, &|t| if t == 0 { vec![Some(1e10)] } else { vec![] }),
            [1; 6],
            "{:?} 1e10",
            mode
        );
    }
}

#[test]
fn several_print_tildes_post_in_pds_dsp_order() {
    // three `print~` fed by one signal and armed by one message post C, B, A: the last created first
    let text = format!(
        "{}#X obj 10 10 adc~ 1;\n#X obj 10 50 print~ A;\n#X obj 50 50 print~ B;\n#X obj 90 50 print~ C;\n\
         #X obj 100 10 r hb;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n\
         #X connect 4 0 1 0;\n#X connect 4 0 2 0;\n#X connect 4 0 3 0;\n#X connect 0 0 5 0;\n",
        HEAD
    );
    for mode in MODES {
        let got = run(
            &text,
            mode,
            2,
            &|t| if t == 0 { vec![None] } else { vec![] },
            &|_| [0.5; 64],
        );
        let labels: Vec<&str> = got[0].iter().map(|(_, s)| &s[..2]).collect();
        assert_eq!(labels, ["C:", "B:", "A:"], "{:?}", mode);
        assert!(got[0].iter().all(|(ts, _)| *ts == 64), "{:?}", mode);
    }
}

#[test]
fn the_reference_machine_posts_the_block_of_the_tick_the_message_was_handled_in() {
    // `del 10` arms the `print~` at 10 ms = sample 480, tick 7 (samples 448 .. 511): the post is at the tick end 512 and
    // holds samples 448 .. 511 of the ramp; the float 3 posts in three consecutive ticks
    for mode in MODES {
        let q = queue(&ph_patch("loadbang"), mode);
        let (_, posts) = q.run_print(48000.0, 2048, &|n| n as f32);
        assert_eq!(posts.len(), 1, "{:?}", mode);
        assert_eq!(posts[0].0, 64, "{:?}", mode);
        assert_eq!(posts[0].1, "A");
        let text = format!(
            "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 print~ A;\n#X obj 10 90 dac~;\n#X obj 100 10 loadbang;\n\
             #X obj 100 50 del 10;\n#X msg 100 90 3;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 4 0;\n\
             #X connect 4 0 5 0;\n#X connect 5 0 1 0;\n",
            HEAD
        );
        let q = queue(&text, mode);
        let (_, posts) = q.run_print(48000.0, 2048, &|n| n as f32);
        let ts: Vec<u32> = posts.iter().map(|p| p.0).collect();
        assert_eq!(ts, [512, 576, 640], "{:?}", mode);
        let want: Vec<f32> = (448..512).map(|n| n as f32).collect();
        assert_eq!(posts[0].2, want, "{:?}", mode);
    }
}

#[test]
fn a_patch_gains_the_text_hook_and_the_formatter_only_with_a_print_tilde() {
    for mode in MODES {
        let ctx = Context::create();
        let plain = format!(
            "{}#X obj 10 10 loadbang;\n#X obj 10 50 print P;\n#X obj 100 10 osc~ 100;\n#X obj 100 50 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
            HEAD
        );
        let mut p = pdparse::parse_patch(&plain).unwrap();
        p.compat = mode;
        let m = build_ctx_module_from_graph_opts(&ctx, "t", &p, None, DEFAULT_MAX_SR).unwrap();
        assert!(m.get_function("pdlang_host_print").is_some(), "{:?}", mode);
        assert!(
            m.get_function("pdlang_host_print_str").is_none(),
            "{:?}",
            mode
        );
        assert!(m.get_function("pdlang_fmt_g4").is_none(), "{:?}", mode);
        let mut p = pdparse::parse_patch(&adc_patch("A")).unwrap();
        p.compat = mode;
        let m = build_ctx_module_from_graph_opts(&ctx, "t", &p, None, DEFAULT_MAX_SR).unwrap();
        let hook = m.get_function("pdlang_host_print_str").expect("the hook");
        assert_eq!(
            hook.count_basic_blocks(),
            0,
            "a declaration the host defines"
        );
        assert!(m.get_function("pdlang_fmt_g4").is_some(), "{:?}", mode);
        // the hook is never prefixed
        assert!(m.get_function("foo_pdlang_host_print_str").is_none());
    }
}

#[test]
fn the_label_is_pds_creation_argument() {
    for mode in MODES {
        let label = |args: &str| queue(&adc_patch(args), mode).snaps[0].print.clone();
        assert_eq!(label(""), Some("print~".to_string()), "{:?}", mode);
        assert_eq!(label("A"), Some("A".to_string()), "{:?}", mode);
        // a float 0 is the empty symbol, which Pd replaces by `print~`
        assert_eq!(label("0"), Some("print~".to_string()), "{:?}", mode);
        // the arguments after the first are dropped
        assert_eq!(label("A B"), Some("A".to_string()), "{:?}", mode);
        assert_eq!(label("A 3"), Some("A".to_string()), "{:?}", mode);
        // 64 bytes fit
        let long = "x".repeat(64);
        assert_eq!(label(&long), Some(long.clone()), "{:?}", mode);
    }
}

#[test]
fn a_creation_argument_pd_refuses_and_a_long_label_are_refused_by_name() {
    for mode in MODES {
        for args in ["3", "-1", "0.5"] {
            let e = refusal(&adc_patch(args), mode);
            assert!(
                e.contains("`print~` takes a label symbol")
                    && e.contains("Pd refuses to create it"),
                "{:?} {}: {}",
                mode,
                args,
                e
            );
        }
        let e = refusal(&adc_patch(&"x".repeat(65)), mode);
        assert!(
            e.contains("a `print~` label of more than 64 bytes is not supported"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_label_with_a_dollar_is_refused_by_name() {
    for mode in MODES {
        for label in ["$0", "$1", "a$1"] {
            let e = refusal(&adc_patch(label), mode);
            assert!(
                e.contains("a `print~` label with a `$` is not supported"),
                "{:?} {}: {}",
                mode,
                label,
                e
            );
        }
    }
}

#[test]
fn it_is_a_queue_entry_in_both_pd_modes_and_never_a_timed_plan() {
    for mode in MODES {
        let p = plan(&ph_patch("loadbang"), mode);
        assert!(p.queue.is_some(), "{:?}", mode);
        assert!(p.timed.is_none(), "{:?}", mode);
        // a signal alone builds (it never posts), a message alone builds (it posts zeros)
        assert!(builds(&ph_patch("loadbang"), mode));
        assert!(builds(
            &format!(
                "{}#X obj 10 10 phasor~ 100;\n#X obj 10 50 print~ A;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n",
                HEAD
            ),
            mode
        ));
    }
}

#[test]
fn a_print_tilde_with_nothing_connected_is_dropped_with_a_warning() {
    // It has no outlet, so with nothing into it it has no connection at all: the box is dropped (`dropped-box`) and the
    // rest of the patch builds as it would without it.
    for mode in MODES {
        let t = format!(
            "{}#X obj 10 10 phasor~ 100;\n#X obj 10 50 print~ A;\n#X obj 10 90 dac~;\n#X connect 0 0 2 0;\n",
            HEAD
        );
        let (ok, w) = pdlang_control::control::warn::collect(|| builds(&t, mode));
        assert!(ok, "{:?}", mode);
        assert_eq!(w.len(), 1, "{:?}: {:?}", mode, w);
        assert_eq!(w[0].name, pdlang_control::control::warn::DROPPED_BOX);
        assert!(w[0].starts_with("control: `print~` (node 1): "), "{}", w[0]);
    }
}

#[test]
fn hvcc_mode_keeps_refusing_the_class() {
    // a signal into it: the class is not lowered, and hvcc rejects it too (the text of the forms row)
    let t = format!(
        "{}#X obj 10 10 phasor~ 100;\n#X obj 10 50 print~ A;\n#X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n",
        HEAD
    );
    let e = refusal(&t, CompatMode::Hvcc);
    assert_eq!(
        e,
        "control: `print~` (node 1): class `print~` is not lowered by pdlang (an unconnected or unreachable box is not \
         dropped silently); hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"print~\")"
    );
    // a message into it: the signal-only object takes none
    let e = refusal(&ph_patch("loadbang"), CompatMode::Hvcc);
    assert!(
        e.contains("message edge from `loadbang` (node 3) into the signal-only object `print~` (node 1) inlet 0"),
        "{}",
        e
    );
}

/// An `rfft~` block unit beside a `print~` (an `osc~ -> rfft~ -> dac~` and `osc~ -> print~`).
fn unit_patch(print: bool) -> String {
    let mut s = format!(
        "{}#X obj 10 10 osc~ 1234;\n#X obj 10 50 rfft~;\n#X obj 10 90 dac~;\n",
        HEAD
    );
    if print {
        s.push_str(
            "#X obj 100 10 print~ P;\n#X obj 200 10 loadbang;\n#X connect 0 0 3 0;\n#X connect 4 0 3 0;\n",
        );
    }
    s.push_str("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n");
    s
}

#[test]
fn a_print_tilde_beside_a_block_unit_is_refused_by_name() {
    for mode in MODES {
        let e = refusal(&unit_patch(true), mode);
        assert!(
            e.contains("rfft~ (node 1) is a block unit") && e.contains("`print~`"),
            "{:?}: {}",
            mode,
            e
        );
        assert!(builds(&unit_patch(false), mode), "{:?}", mode);
    }
}

/// A `print~` in a sub-patch that holds `inner` (`block~ 256`, `switch~`), beside `osc~ -> dac~`.
fn in_sub(inner: &str) -> String {
    format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 90 dac~;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 {};\n\
         #X obj 10 50 print~ P;\n#X obj 10 130 loadbang;\n#X obj 10 170 osc~ 100;\n\
         #X connect 2 0 1 0;\n#X connect 3 0 1 0;\n#X restore 100 10 pd sub;\n\
         #X connect 0 0 1 0;\n",
        HEAD, inner
    )
}

#[test]
fn a_print_tilde_in_a_reblocked_or_switched_canvas_is_refused_by_name() {
    for mode in MODES {
        // `block~ 256` is refused by the `block~` text, which names the first signal object it would reblock
        let e = refusal(&in_sub("block~ 256"), mode);
        assert!(
            e.contains("`block~`")
                && e.contains("reblocks its canvas")
                && e.contains("it would reblock"),
            "{:?}: {}",
            mode,
            e
        );
        // `switch~` by the class's own text
        let e = refusal(&in_sub("switch~"), mode);
        assert!(
            e.contains("`print~` inside a `switch~` canvas is not built"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// `print~` armed by a loadbang, with `sender` (a box line) beside it.
fn with_sender(sender: &str) -> String {
    format!(
        "{}#X obj 10 10 phasor~ 11.71875;\n#X obj 10 50 print~ A;\n#X obj 10 90 dac~;\n#X obj 100 10 loadbang;\n{}\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 1 0;\n",
        HEAD, sender
    )
}

#[test]
fn a_print_tilde_beside_a_dsp_message_is_refused_by_name() {
    for mode in MODES {
        let e = refusal(&with_sender("#X msg 200 50 \\; pd dsp 0;\n"), mode);
        assert!(
            e.contains("`print~` in a patch with a message to Pd's `pd` receiver")
                && e.contains("pdlang handles no `dsp` message"),
            "{:?}: {}",
            mode,
            e
        );
        let e = refusal(&with_sender("#X obj 200 50 s pd;\n"), mode);
        assert!(
            e.contains("`print~` in a patch with a message to Pd's `pd` receiver"),
            "{:?}: {}",
            mode,
            e
        );
        // the same patch with a plain send builds
        assert!(
            builds(&with_sender("#X obj 200 50 s other;\n"), mode),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_message_that_is_not_a_bang_or_a_float_is_refused_by_name() {
    for mode in MODES {
        // a symbol, and a list that is not floats: no method in Pd
        for msg in ["symbol foo", "list a b"] {
            let e = refusal(
                &with_sender(&format!(
                    "#X msg 200 50 {};\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n",
                    msg
                )),
                mode,
            );
            assert!(
                e.contains("`print~` takes `bang` and a float") && e.contains("no method"),
                "{:?} {}: {}",
                mode,
                msg,
                e
            );
        }
        // a float, and a list of floats (its first atom): the patch builds
        for msg in ["3", "1 2 3"] {
            assert!(
                builds(
                    &with_sender(&format!(
                        "#X msg 200 50 {};\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n",
                        msg
                    )),
                    mode
                ),
                "{:?} {}",
                mode,
                msg
            );
        }
    }
}
