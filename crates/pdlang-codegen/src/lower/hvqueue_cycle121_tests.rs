//! Cycle 121 (w1-hvqueue, B115 part 1): hvcc mode's run-time queue is hvcc's `HvMessageQueue` (a node pool, a free
//! list, a list sorted by timestamp, insert after equal timestamps, pop from the head, `mq_removeMessage` for a
//! cleared delay) with host messages inserted directly by `pdlang_send_message`. The JIT of the ctx module against
//! the reference machine (`QueuePlan::run_host`) and against the order each test pins by hand: the loadbang node
//! first, FIFO on equal times, a delay's clear (`stop`, a retrigger) and flush, the 257th pending host message
//! refused, and the pool's nodes reused once the queue drains.
use super::*;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    ts: u32,
    a: *const Atom,
    n: i32,
) {
    let l = unsafe { std::ffi::CStr::from_ptr(label) }
        .to_string_lossy()
        .into_owned();
    let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
    let t: Vec<String> = atoms
        .iter()
        .map(|x| match x.ty {
            0 => "bang".to_string(),
            1 => format!("{:?}", x.f),
            _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect();
    SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
}

type Ev = pdlang_control::control::HostEvent;

fn send(name: &str, f: &[f32]) -> Ev {
    Ok((pdlang_control::control::hv_hash_str(name), 0.0, f.to_vec()))
}

/// JIT run of the hvcc-mode ctx module: (prints, send results).
fn jit(pd: &str, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch_hvcc(pd).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    assert!(
        m.get_function("pdlang_q_ins").is_some() && m.get_function("pdlang_q_unlink").is_some(),
        "hvcc mode emits the sorted list's functions"
    );
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m.get_function("pdlang_host_print").expect("print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    // exported only with a host receiver
    let sendf = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 4096];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut rcs = Vec::new();
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                let s = sendf.as_ref().expect("pdlang_send_message");
                rcs.push(unsafe { s.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) })
            }
            Err(n) => unsafe { proc_.call(cp, out.as_mut_ptr(), *n as i32) },
        }
    }
    (SEEN.with(|s| s.borrow().clone()), rcs)
}

fn reference(pd: &str, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
    let q = pdlang_control::control::ControlPlan::build(&pdparse::parse_patch_hvcc(pd).unwrap())
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    let (p, rc) = q.run_host(48000.0, ev);
    let p = p
        .into_iter()
        .map(|(ts, l, v)| {
            let a: Vec<String> = v
                .iter()
                .map(|x| match x {
                    pdlang_control::control::TVal::Bang => "bang".to_string(),
                    pdlang_control::control::TVal::F(f) => format!("{:?}", f),
                    pdlang_control::control::TVal::S(s) => s.clone(),
                })
                .collect();
            (ts, l, a.join(" "))
        })
        .collect();
    (p, rc)
}

/// The JIT equals the reference; returns the prints as (ts, label).
fn check(pd: &str, ev: &[Ev]) -> (Vec<(u32, String)>, Vec<i32>) {
    let got = jit(pd, ev);
    assert_eq!(got, reference(pd, ev));
    (got.0.into_iter().map(|(t, l, _)| (t, l)).collect(), got.1)
}

fn at(ts: u32, l: &str) -> (u32, String) {
    (ts, l.to_string())
}

/// loadbang -> [t b b b b]: `lb` prints at once; three `del 5` are set right to left (c, b, a) for the same time
/// and run in that order (FIFO on equal times). A host message sent before the first process has ts 0, the
/// loadbang node's time, and runs after it (inserted after equal times; the loadbang node is first).
const ORDER: &str = "#N canvas 0 0 450 300 10;
#X obj 10 10 loadbang;
#X obj 10 40 t b b b b;
#X obj 10 70 del 5;
#X obj 80 70 del 5;
#X obj 150 70 del 5;
#X obj 10 100 print a;
#X obj 80 100 print b;
#X obj 150 100 print c;
#X obj 220 70 print lb;
#X obj 300 10 r host;
#X obj 300 40 print h;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 1 1 3 0;
#X connect 1 2 4 0;
#X connect 1 3 8 0;
#X connect 2 0 5 0;
#X connect 3 0 6 0;
#X connect 4 0 7 0;
#X connect 9 0 10 0;
";

#[test]
fn loadbang_first_then_fifo_on_equal_times() {
    let ev = vec![send("host", &[]), Err(512)];
    let (p, rc) = check(ORDER, &ev);
    assert_eq!(rc, vec![1]);
    assert_eq!(
        p,
        vec![
            at(0, "lb"),
            at(0, "h"),
            at(240, "c"),
            at(240, "b"),
            at(240, "a")
        ]
    );
    // host messages at one time keep their send order, after the earlier-set equal-time nodes
    let ev = vec![
        Err(1),
        send("host", &[1.0]),
        send("host", &[2.0]),
        send("host", &[3.0]),
        Err(511),
    ];
    let got = jit(ORDER, &ev);
    assert_eq!(got, reference(ORDER, &ev));
    let hs: Vec<String> = got
        .0
        .iter()
        .filter(|(_, l, _)| l == "h")
        .map(|(t, _, v)| format!("{} {}", t, v))
        .collect();
    assert_eq!(hs, vec!["1 1.0", "1 2.0", "1 3.0"]);
}

/// Three delays (5, 10, 15 ms) set by one `r go`; `r stop` stops the 10 ms one (a node in the middle of the
/// pending list); a second `go` before any fired re-sets each delay (its earlier node is cleared).
const DELAYS: &str = "#N canvas 0 0 450 300 10;
#X obj 10 10 r go;
#X obj 10 40 t b b b;
#X obj 10 70 del 5;
#X obj 80 70 del 10;
#X obj 150 70 del 15;
#X obj 10 100 print a;
#X obj 80 100 print b;
#X obj 150 100 print c;
#X obj 220 10 r stop;
#X msg 220 40 stop;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 1 1 3 0;
#X connect 1 2 4 0;
#X connect 2 0 5 0;
#X connect 3 0 6 0;
#X connect 4 0 7 0;
#X connect 8 0 9 0;
#X connect 9 0 3 0;
";

#[test]
fn delay_clear_from_the_middle_and_retrigger() {
    // go at 1; stop the 10 ms delay at 64: a at 241, c at 721, never b
    let ev = vec![
        Err(1),
        send("go", &[]),
        Err(63),
        send("stop", &[]),
        Err(2048),
    ];
    let (p, _) = check(DELAYS, &ev);
    assert_eq!(p, vec![at(241, "a"), at(721, "c")]);
    // a retrigger re-sets every delay: one output each, timed from the second go
    let ev = vec![
        Err(1),
        send("go", &[]),
        Err(100),
        send("go", &[]),
        Err(2048),
    ];
    let (p, _) = check(DELAYS, &ev);
    assert_eq!(p, vec![at(341, "a"), at(581, "b"), at(821, "c")]);
}

/// loadbang sends 1 and 2 into `pipe 50` (two pending nodes) and sets `del 10`, whose `flush` runs both at once
/// (480), in their order, and removes them from the list: nothing more at 2400. `del 5` -> `stop` clears `del 20`
/// before it fires. The pipe feeds a sig~ (so the patch has a run-time queue) and a print.
const FLUSH: &str = "#N canvas 0 0 450 300 12;
#X obj 30 20 loadbang;
#X obj 30 50 t b b b b b;
#X msg 200 80 1;
#X msg 120 80 2;
#X obj 30 80 del 10;
#X msg 30 110 flush;
#X obj 30 140 pipe 50;
#X obj 30 170 sig~;
#X obj 30 200 dac~;
#X obj 120 170 print c;
#X obj 300 80 del 5;
#X msg 300 110 stop;
#X obj 380 80 del 20;
#X obj 380 110 print b;
#X connect 0 0 1 0;
#X connect 1 4 2 0;
#X connect 1 3 3 0;
#X connect 1 2 4 0;
#X connect 1 1 12 0;
#X connect 1 0 10 0;
#X connect 4 0 5 0;
#X connect 2 0 6 0;
#X connect 3 0 6 0;
#X connect 5 0 6 0;
#X connect 6 0 7 0;
#X connect 6 0 9 0;
#X connect 7 0 8 0;
#X connect 7 0 8 1;
#X connect 10 0 11 0;
#X connect 11 0 12 0;
#X connect 12 0 13 0;
";

#[test]
fn pipe_flush_and_delay_stop() {
    let ev = vec![Err(4096)];
    let got = jit(FLUSH, &ev);
    assert_eq!(got, reference(FLUSH, &ev));
    let p: Vec<String> = got
        .0
        .iter()
        .map(|(t, l, v)| format!("{} {} {}", t, l, v))
        .collect();
    assert_eq!(p, vec!["480 c 1.0", "480 c 2.0"]);
}

#[test]
fn host_limit_and_pool_reuse() {
    let n = pdlang_control::control::HOST_NODES as usize;
    // 257 pending: the 257th send returns 0
    let mut ev: Vec<Ev> = (0..n + 1).map(|i| send("host", &[i as f32])).collect();
    ev.push(Err(64));
    // the queue drained: every node is back on the free list, 256 more are accepted
    ev.extend((0..n).map(|i| send("host", &[i as f32])));
    ev.push(Err(64));
    let (p, rc) = check(ORDER, &ev);
    assert_eq!(rc.iter().filter(|r| **r == 0).count(), 1);
    assert_eq!(rc[n], 0);
    assert_eq!(p.iter().filter(|(_, l)| l == "h").count(), 2 * n);
}
