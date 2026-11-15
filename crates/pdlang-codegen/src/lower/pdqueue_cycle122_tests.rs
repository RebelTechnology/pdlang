//! Cycle 122 (w1-pdqueue, B115 part 2a): libpd and pdlang mode's run-time queue is a sorted list on hvcc mode's node
//! pool (Pd's `clock_set` list: nodes in `(s, insertion)` order, a free list, pop from the head, unlink for a cleared
//! delay or a flushed node) with a last-inserted hint for equal-time inserts. The JIT of the ctx module against the
//! reference machine (`QueuePlan::run_host`, which models Pd's scheduler independently) in both pd modes, plus the
//! orders each test pins by hand: the loadbang node first, FIFO on equal times (and the hint never breaking the
//! order when a later insert is earlier), a delay cleared from the middle and retriggered, a `pipe` flush, the 257th
//! pending host message refused and the pool's nodes reused once the queue drains.
use super::*;
use pdlang_front::pdparse::CompatMode;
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
type Prints = Vec<(u32, String, String)>;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn send(name: &str, f: &[f32]) -> Ev {
    send_ms(name, 0.0, f)
}

fn send_ms(name: &str, ms: f64, f: &[f32]) -> Ev {
    Ok((pdlang_control::control::hv_hash_str(name), ms, f.to_vec()))
}

fn patch(pd: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdparse::parse_patch(pd).unwrap();
    p.compat = mode;
    p
}

/// JIT run of the ctx module in `mode`: (prints, send results).
fn jit(pd: &str, mode: CompatMode, ev: &[Ev]) -> (Prints, Vec<i32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None).expect("lowers");
    m.verify().expect("verifies");
    assert!(
        m.get_function("pdlang_q_ins").is_some() && m.get_function("pdlang_q_unlink").is_some(),
        "{:?} mode emits the sorted list's functions",
        mode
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

fn reference(pd: &str, mode: CompatMode, ev: &[Ev]) -> (Prints, Vec<i32>) {
    let q = pdlang_control::control::ControlPlan::build(&patch(pd, mode))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    assert!(q.pd, "{:?} is a pd mode", mode);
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

/// In both pd modes the JIT equals the reference and both modes agree; returns the prints and the send results.
fn check(pd: &str, ev: &[Ev]) -> (Prints, Vec<i32>) {
    let mut first: Option<(Prints, Vec<i32>)> = None;
    for mode in MODES {
        let got = jit(pd, mode, ev);
        assert_eq!(got, reference(pd, mode, ev), "{:?}", mode);
        if let Some(f) = &first {
            assert_eq!(&got, f, "libpd and pdlang mode schedule alike");
        }
        first = Some(got);
    }
    first.unwrap()
}

fn labels(p: &Prints) -> Vec<String> {
    p.iter()
        .map(|(_, l, v)| {
            if v.is_empty() || v == "bang" {
                l.clone()
            } else {
                format!("{} {}", l, v)
            }
        })
        .collect()
}

/// loadbang -> [t b b b b]: `lb` prints at once; three `del 5` are set right to left (c, b, a) for the same time
/// and run in that order (FIFO on equal times). A host message sent before the first process is at Pd time 0, the
/// loadbang node's, and runs after it (inserted after equal times; the loadbang node is first).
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
    let (p, rc) = check(ORDER, &[send("host", &[]), Err(512)]);
    assert_eq!(rc, vec![1]);
    assert_eq!(labels(&p), vec!["lb", "h", "c", "b", "a"]);
    // host messages at one time keep their send order (each appended at the hint)
    let ev = vec![
        Err(64),
        send("host", &[1.0]),
        send("host", &[2.0]),
        send("host", &[3.0]),
        Err(448),
    ];
    let (p, _) = check(ORDER, &ev);
    let hs: Vec<String> = labels(&p)
        .into_iter()
        .filter(|l| l.starts_with('h'))
        .collect();
    assert_eq!(hs, vec!["h 1.0", "h 2.0", "h 3.0"]);
}

/// Host messages with delays, so an insert is often earlier than the last one linked in (the hint must not be
/// used then) and the hint's node is popped between sends: the order is (Pd time, send order) throughout.
#[test]
fn hint_keeps_time_then_insertion_order() {
    let ev = vec![
        Err(64),
        send_ms("host", 10.0, &[1.0]),
        send_ms("host", 0.0, &[2.0]),
        send_ms("host", 10.0, &[3.0]),
        send_ms("host", 5.0, &[4.0]),
        send_ms("host", 0.0, &[5.0]),
        send_ms("host", 5.0, &[6.0]),
        Err(64),
        // the hint (node of 6.0) is still pending; 7.0 is later than it, 8.0 earlier than everything pending
        send_ms("host", 20.0, &[7.0]),
        send_ms("host", 1.0, &[8.0]),
        send_ms("host", 5.0, &[9.0]),
        Err(2048),
    ];
    let (p, rc) = check(ORDER, &ev);
    assert!(rc.iter().all(|r| *r == 1));
    let hs: Vec<String> = labels(&p)
        .into_iter()
        .filter(|l| l.starts_with('h'))
        .collect();
    assert_eq!(
        hs,
        vec!["h 2.0", "h 5.0", "h 8.0", "h 4.0", "h 6.0", "h 9.0", "h 1.0", "h 3.0", "h 7.0"]
    );
}

/// Three delays (5, 10, 15 ms) set by one `r go`; `r stop` stops the 10 ms one (a node in the middle of the
/// pending list); a second `go` before any fired re-sets each delay (its earlier node is unlinked).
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
    let ev = vec![
        Err(64),
        send("go", &[]),
        Err(64),
        send("stop", &[]),
        Err(2048),
    ];
    let (p, _) = check(DELAYS, &ev);
    assert_eq!(labels(&p), vec!["a", "c"]);
    let ev = vec![
        Err(64),
        send("go", &[]),
        Err(128),
        send("go", &[]),
        Err(2048),
    ];
    let (p, _) = check(DELAYS, &ev);
    assert_eq!(labels(&p), vec!["a", "b", "c"]);
    // each fired once, timed from the second go (Pd time 192 samples): 5 / 10 / 15 ms later
    let ts: Vec<u32> = p.iter().map(|(t, _, _)| *t).collect();
    assert_eq!(ts, vec![192 + 240, 192 + 480, 192 + 720]);
}

/// loadbang sends 1 into `pipe 50` (one pending node: Pd mode refuses a flush with more than one, cycle 108) and
/// sets `del 10`, whose `flush` outputs it at 10 ms and unlinks it: nothing more at 50 ms. `del 5` -> `stop`
/// clears `del 20` before it fires. The pipe feeds a sig~ (so the patch has a run-time queue) and a print.
const FLUSH: &str = "#N canvas 0 0 450 300 12;
#X obj 30 20 loadbang;
#X obj 30 50 t b b b b;
#X msg 200 80 1;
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
#X connect 1 3 2 0;
#X connect 1 2 3 0;
#X connect 1 1 11 0;
#X connect 1 0 9 0;
#X connect 3 0 4 0;
#X connect 2 0 5 0;
#X connect 4 0 5 0;
#X connect 5 0 6 0;
#X connect 5 0 8 0;
#X connect 6 0 7 0;
#X connect 6 0 7 1;
#X connect 9 0 10 0;
#X connect 10 0 11 0;
#X connect 11 0 12 0;
";

#[test]
fn pipe_flush_and_delay_stop() {
    let (p, _) = check(FLUSH, &[Err(4096)]);
    assert_eq!(labels(&p), vec!["c 1.0"]);
    assert_eq!(p[0].0, 480);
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
    let hs: Vec<String> = labels(&p)
        .into_iter()
        .filter(|l| l.starts_with('h'))
        .collect();
    assert_eq!(hs.len(), 2 * n);
    // in send order, both rounds
    let want: Vec<String> = (0..n)
        .chain(0..n)
        .map(|i| format!("h {:?}", i as f32))
        .collect();
    assert_eq!(hs, want);
}
