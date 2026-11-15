//! Cycle 123 (w1-pdclock, B115 part 2b-i): pdlang mode's run-time queue keeps its times as integer sample-clock units
//! (`control::SClock`: an i64 count of 2^-k samples) instead of Pd's f64 time, with the same delivery at Pd's 64-sample
//! tick starts. The JIT of the ctx module against the reference machine (`QueuePlan::run_host`), plus the times each
//! test pins by hand from the clock rule: equal-time FIFO with the loadbang first, a metro whose period is not a whole
//! number of samples (no drift), a host delay that crosses a tick, and the 257th pending host send refused.
use super::*;
use pdlang_control::control::{sclock_rule, sclock_sample, sclock_units, sclock_us, SClock};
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

const SR: f64 = 48000.0;

fn send_ms(name: &str, ms: f64, f: &[f32]) -> Ev {
    Ok((pdlang_control::control::hv_hash_str(name), ms, f.to_vec()))
}

fn patch(pd: &str) -> pdlang_front::pdparse::Patch {
    let mut p = pdparse::parse_patch(pd).unwrap();
    p.compat = CompatMode::Pdlang;
    p
}

/// JIT run of the pdlang-mode ctx module: (prints, send results). Checks that the queue's insert takes an i64 time.
fn jit(pd: &str, ev: &[Ev]) -> (Prints, Vec<i32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd), None).expect("lowers");
    m.verify().expect("verifies");
    let ins = m.get_function("pdlang_q_ins").expect("pdlang_q_ins");
    assert_eq!(
        ins.get_type().get_param_types()[1],
        ctx.i64_type().into(),
        "pdlang mode's queue time is an i64"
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
    unsafe { init.call(cp, SR) };
    let mut rcs = Vec::new();
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                let s = sendf.as_ref().expect("pdlang_send_message");
                rcs.push(unsafe { s.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) })
            }
            Err(n) => {
                // in pieces of at most 4096 samples (the output buffer)
                let mut left = *n;
                while left > 0 {
                    let k = left.min(4096);
                    unsafe { proc_.call(cp, out.as_mut_ptr(), k as i32) };
                    left -= k;
                }
            }
        }
    }
    (SEEN.with(|s| s.borrow().clone()), rcs)
}

fn reference(pd: &str, ev: &[Ev]) -> (Prints, Vec<i32>) {
    let q = pdlang_control::control::ControlPlan::build(&patch(pd))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    assert!(q.pd && q.sclock, "pdlang mode takes the sample clock");
    let (p, rc) = q.run_host(SR, ev);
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

/// The JIT equals the reference; returns the prints and the send results.
fn check(pd: &str, ev: &[Ev]) -> (Prints, Vec<i32>) {
    let got = jit(pd, ev);
    assert_eq!(got, reference(pd, ev));
    got
}

fn rule() -> SClock {
    sclock_rule()
}

/// Cycle 135: the clock units of one sample at SR.
fn us() -> i64 {
    sclock_us(SR, rule())
}

/// The sample a print reports for clock time `s` (units).
fn ts_of(s: i64) -> u32 {
    sclock_sample(s, us())
}

/// The clock units of a delay of `ms`.
fn units(ms: f32) -> i64 {
    sclock_units(ms.max(0.0), rule())
}

/// loadbang -> [t b b b b]: three `del 5` set right to left (c, b, a) for one time run in that order; a host message
/// sent before the first process is at time 0, after the loadbang node. All at the tick that holds their time.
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
fn equal_time_fifo_loadbang_first() {
    let (p, rc) = check(ORDER, &[send_ms("host", 0.0, &[]), Err(512)]);
    assert_eq!(rc, vec![1]);
    let d5 = ts_of(units(5.0));
    assert_eq!(d5, 240);
    let want: Prints = [(0, "lb"), (0, "h"), (d5, "c"), (d5, "b"), (d5, "a")]
        .iter()
        .map(|(t, l)| (*t, l.to_string(), "bang".to_string()))
        .collect();
    assert_eq!(p, want);
    // three host messages for one time (sent between ticks) keep their send order
    let ev = vec![
        Err(100),
        send_ms("host", 0.0, &[1.0]),
        send_ms("host", 0.0, &[2.0]),
        send_ms("host", 0.0, &[3.0]),
        Err(412),
    ];
    let (p, _) = check(ORDER, &ev);
    let hs: Vec<_> = p.iter().filter(|x| x.1 == "h").cloned().collect();
    // Cycle 124 (B115 part 2b-ii, a listed move): the time between process calls is the samples processed (100),
    // not the last tick end (128), and each is delivered at that sample.
    assert_eq!(
        hs,
        vec![
            (100, "h".to_string(), "1.0".to_string()),
            (100, "h".to_string(), "2.0".to_string()),
            (100, "h".to_string(), "3.0".to_string()),
        ]
    );
}

/// `metro 0.37` at 48 kHz: 17.76 samples per period. Each bang is at the sum of the periods in clock units (no
/// per-period truncation to a whole sample, so no drift), delivered at the tick start that holds it.
#[test]
fn sub_sample_metro_period() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 0.37;\n#X obj 10 70 print m;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let n = 9600; // 200 ms
    let (p, _) = check(pd, &[Err(n)]);
    let u = units(0.37);
    let mut want = Vec::new();
    let mut s = 0i64;
    // every bang whose tick started inside the run
    let tk = pdlang_control::control::sclock_tick(SR, rule());
    while ((tk.holding(s) * 64) as u32) < n {
        want.push((ts_of(s), "m".to_string(), "bang".to_string()));
        s += u;
    }
    assert_eq!(p, want);
    assert!(want.len() > 500);
    // the clock carries the fraction: the k-th bang is within one sample of k * 17.76
    for (k, (t, _, _)) in want.iter().enumerate() {
        let exact = k as f64 * 0.37 * 48.0;
        assert!((*t as f64 - exact).abs() <= 1.0, "bang {k} at {t}, {exact}");
    }
    assert_eq!(want[500].0, 8880); // 500 * 17.76
}

/// A host message with a delay is at `A + delay`. Cycle 124 (B115 part 2b-ii): sent after 100 samples, `A` is 100 (the
/// samples processed, no longer the tick end 128) and each message is delivered at its own sample: 0.5 ms (24 samples)
/// at 124, 1.5 ms (72) at 172, 1.3333 ms (64.0 samples to f32 rounding, a hair off the boundary) at 164.
#[test]
fn host_delay_crosses_a_tick() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 10 10 r host;\n#X obj 10 40 print h;\n#X connect 0 0 1 0;\n";
    let ev = vec![
        Err(100),
        send_ms("host", 1.5, &[3.0]),
        send_ms("host", 0.5, &[1.0]),
        send_ms("host", 4.0 / 3.0, &[2.0]),
        Err(412),
    ];
    let (p, rc) = check(pd, &ev);
    assert_eq!(rc, vec![1, 1, 1]);
    // Cycle 124 (B115 part 2b-ii, a listed move): `A` between process calls is the samples processed (100), and
    // each message is delivered at its own sample: 124, 100 + 64.0 = 164, 172.
    let a = 100 * us();
    let s2 = a + units((4.0f64 / 3.0) as f32);
    assert_eq!(ts_of(s2), 164);
    assert_eq!(
        p,
        vec![
            (124, "h".to_string(), "1.0".to_string()),
            (ts_of(s2), "h".to_string(), "2.0".to_string()),
            (172, "h".to_string(), "3.0".to_string()),
        ]
    );
    assert_eq!(ts_of(a + units(0.5)), 124);
    assert_eq!(ts_of(a + units(1.5)), 172);
}

/// 256 pending host messages are accepted, the 257th is refused (0); after they run, the pool takes 256 more.
#[test]
fn host_send_257_refused() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 10 10 r host;\n#X obj 10 40 print h;\n#X connect 0 0 1 0;\n";
    let mut ev: Vec<Ev> = (0..257)
        .map(|i| send_ms("host", 2.0, &[i as f32]))
        .collect();
    ev.push(Err(256));
    ev.extend((0..256).map(|i| send_ms("host", 0.0, &[1000.0 + i as f32])));
    ev.push(Err(128));
    let (p, rc) = check(pd, &ev);
    assert_eq!(rc.len(), 513);
    assert!(rc[..256].iter().all(|r| *r == 1));
    assert_eq!(rc[256], 0);
    assert!(rc[257..].iter().all(|r| *r == 1));
    assert_eq!(p.len(), 512);
    // the first 256 at 2 ms (96 samples), in send order, then the next 256 at the tick end 256 after them
    assert!(p[..256]
        .iter()
        .enumerate()
        .all(|(i, x)| x.0 == 96 && x.2 == format!("{:?}", i as f32)));
    assert!(p[256..].iter().all(|x| x.0 == 256));
}
