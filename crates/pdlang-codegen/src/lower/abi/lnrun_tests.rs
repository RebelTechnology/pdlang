//! The pd modes' all-idle `line~` copy of the block loop's body (`emit_block_loop`'s `ln_dup`): a run in which every
//! stepped pd-mode `line~` is idle (`rt::PdLineRun::ramps` false) outputs each one's `target` and leaves `f` dead,
//! so the run's `i.pick` takes it to a copy (`i.body..ln`) that outputs the targets and steps no `f`. Two `line~`s
//! ramping and idling in turn, on the run-time queue (a host's ramps, jumps and retargets, a `del` ramp) and on the
//! static schedule, alone and beside a `hip~` (the copies combine), and on the queue beside a `tabwrite~` and beside
//! both (four copies already: no line copy). Each lowering's copies are read from its IR; each build without a
//! `tabwrite~` renders every output sample and every ctx byte after every host call bit for bit as the build without
//! the line copy ([`super::LN_DUP_OFF`]), over host calls of 1, 32, 64 and 100 frames and mixed lengths, in both pd
//! modes. The `tabwrite~` cases are read on their IR only: the JIT faults in `pdlang_init` on a queue `line~` beside a
//! `tabwrite~`, with or without the line copy.
use super::hiprun_tests::copy_lines;
use super::noalias_tests::ctx_module;
use super::tabwrun_tests::func_cfg;
use super::test_proc::PlanarProcIn;
use crate::lower::delay::DEFAULT_MAX_SR;
use crate::lower::test_send::HostSend;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SR: f64 = 48000.0;
const TOTAL: usize = 64 * 24;

/// One test patch: its lines on the queue (`[r pin]` and two `del`s) or on the static schedule (`loadbang` and
/// `del`s only), with a `hip~` and with a `tabwrite~`.
#[derive(Clone, Copy, Debug)]
struct Case {
    queue: bool,
    hip: bool,
    tabw: bool,
}

/// The queue's lines alone, with a `hip~`, with a `tabwrite~` and with both; the static schedule's alone and with a
/// `hip~` (a `tabwrite~` takes a host receive, which puts the lines on the queue).
const CASES: [Case; 6] = [
    Case {
        queue: true,
        hip: false,
        tabw: false,
    },
    Case {
        queue: true,
        hip: true,
        tabw: false,
    },
    Case {
        queue: true,
        hip: false,
        tabw: true,
    },
    Case {
        queue: true,
        hip: true,
        tabw: true,
    },
    Case {
        queue: false,
        hip: false,
        tabw: false,
    },
    Case {
        queue: false,
        hip: true,
        tabw: false,
    },
];

/// Push `rec` onto `objs`; its box index.
fn add(objs: &mut Vec<String>, rec: &str) -> usize {
    objs.push(rec.to_string());
    objs.len() - 1
}

/// `adc~` and `dac~`, then the two `line~`s, L and R. Queue: `[r pin] -> [line~]` (the host's line) and
/// `[loadbang] -> [del 3] -> [0.1 4(` / `-> [del 20] -> [0 1(` into the other. Static: `[loadbang] -> [del 5] ->
/// [0.1 4(` (three `biginc` steps that miss 0.1) and `-> [del 15] -> [-0.5 2(` into L, `[loadbang] -> [0.25 10(`
/// into R (ramping from the first tick while L idles). With `hip`, `adc~ -> [hip~ 500]` into L; with `tabw`,
/// `adc~ -> [tabwrite~ lnrt]` banged by `[r rec] -> [t b]`.
fn patch(c: Case) -> String {
    let mut objs: Vec<String> = vec!["#X obj 20 20 adc~;".into(), "#X obj 20 400 dac~;".into()];
    let mut wires: Vec<(usize, usize, usize, usize)> = Vec::new();
    if c.queue {
        let pin = add(&mut objs, "#X obj 100 20 r pin;");
        let la = add(&mut objs, "#X obj 100 50 line~;");
        let lb = add(&mut objs, "#X obj 200 20 loadbang;");
        let d3 = add(&mut objs, "#X obj 200 50 del 3;");
        let m1 = add(&mut objs, "#X msg 200 80 0.1 4;");
        let lr = add(&mut objs, "#X obj 200 110 line~;");
        let d20 = add(&mut objs, "#X obj 300 50 del 20;");
        let m2 = add(&mut objs, "#X msg 300 80 0 1;");
        wires.extend([
            (pin, 0, la, 0),
            (la, 0, 1, 0),
            (lb, 0, d3, 0),
            (d3, 0, m1, 0),
            (m1, 0, lr, 0),
            (lr, 0, 1, 1),
            (lb, 0, d20, 0),
            (d20, 0, m2, 0),
            (m2, 0, lr, 0),
        ]);
    } else {
        let lb = add(&mut objs, "#X obj 100 20 loadbang;");
        let d5 = add(&mut objs, "#X obj 100 50 del 5;");
        let m1 = add(&mut objs, "#X msg 100 80 0.1 4;");
        let la = add(&mut objs, "#X obj 100 110 line~;");
        let d15 = add(&mut objs, "#X obj 200 50 del 15;");
        let m2 = add(&mut objs, "#X msg 200 80 -0.5 2;");
        let m3 = add(&mut objs, "#X msg 300 80 0.25 10;");
        let lr = add(&mut objs, "#X obj 300 110 line~;");
        wires.extend([
            (lb, 0, d5, 0),
            (d5, 0, m1, 0),
            (m1, 0, la, 0),
            (la, 0, 1, 0),
            (lb, 0, d15, 0),
            (d15, 0, m2, 0),
            (m2, 0, la, 0),
            (lb, 0, m3, 0),
            (m3, 0, lr, 0),
            (lr, 0, 1, 1),
        ]);
    }
    if c.hip {
        let h = add(&mut objs, "#X obj 400 50 hip~ 500;");
        wires.extend([(0, 0, h, 0), (h, 0, 1, 0)]);
    }
    if c.tabw {
        add(&mut objs, "#X obj 500 20 table lnrt 1024;");
        let r = add(&mut objs, "#X obj 500 200 r rec;");
        let t = add(&mut objs, "#X obj 500 230 t b;");
        let w = add(&mut objs, "#X obj 500 260 tabwrite~ lnrt;");
        wires.extend([(r, 0, t, 0), (t, 0, w, 0), (0, 0, w, 0)]);
    }
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for o in &objs {
        s.push_str(o);
        s.push('\n');
    }
    for (a, o, b, i) in wires {
        s.push_str(&format!("#X connect {a} {o} {b} {i};\n"));
    }
    s
}

fn with_recv<R>(f: impl FnOnce() -> R) -> R {
    pdlang_control::control::with_host_receives(Some(vec!["pin".into(), "rec".into()]), f)
}

/// `text`'s unoptimised ctx module in `mode`, built with or without the line copies.
fn module<'c>(
    c: &'c inkwell::context::Context,
    text: &str,
    mode: CompatMode,
    ln_off: bool,
) -> inkwell::module::Module<'c> {
    super::LN_DUP_OFF.with(|f| f.set(ln_off));
    let m = with_recv(|| ctx_module(c, text, mode, DEFAULT_MAX_SR));
    super::LN_DUP_OFF.with(|f| f.set(false));
    m.verify().expect("verifies");
    m
}

/// The host's messages to `pin`: (sample, value, ramp ms or a jump): ramps that idle out, a retarget mid-ramp, jumps
/// mid-tick, a last ramp, then idle to the end.
const HOST: [(usize, f32, Option<f32>); 7] = [
    (0, 0.1, Some(4.0)),
    (384, -1.0, Some(3.0)),
    (450, 0.25, Some(1.0)),
    (600, 0.5, None),
    (700, 2.0, Some(5.0)),
    (777, 0.75, None),
    (1000, -0.5, Some(1.5)),
];

/// The host calls' lengths: runs of 1, 32, 64 and 100 frames and a mix (each sums to [`TOTAL`]).
fn splits() -> Vec<Vec<usize>> {
    let fill = |pat: &[usize]| {
        let mut v = Vec::new();
        let mut left = TOTAL;
        for &k in pat.iter().cycle() {
            if left == 0 {
                break;
            }
            let k = k.min(left);
            v.push(k);
            left -= k;
        }
        v
    };
    vec![
        fill(&[1]),
        fill(&[32]),
        fill(&[64]),
        fill(&[100]),
        fill(&[1, 32, 64, 100, 37]),
    ]
}

/// A host input with small values Pd's `hip~` flushes among ordinary ones.
fn input() -> Vec<f32> {
    let mut x = 0x2545_f491u32;
    (0..TOTAL)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            if i % 37 == 5 {
                1e-30
            } else {
                (x as f32 / u32::MAX as f32) * 2.0 - 1.0
            }
        })
        .collect()
}

/// The copies' first blocks a case's body has: the base copies, each with its line copy unless the `hip~` and the
/// `tabwrite~` copies already make four.
fn want_copies(c: Case) -> (Vec<&'static str>, Vec<&'static str>) {
    match (c.hip, c.tabw) {
        (false, false) => (vec!["i.body"], vec!["i.body.ln"]),
        (true, false) => (
            vec!["i.body", "i.body.hip"],
            vec!["i.body.ln", "i.body.hip.ln"],
        ),
        (false, true) => (
            vec!["i.body", "i.body.idle"],
            vec!["i.body.ln", "i.body.idle.ln"],
        ),
        (true, true) => (
            vec!["i.body", "i.body.idle", "i.body.hip", "i.body.idle.hip"],
            vec![],
        ),
    }
}

/// The latch of the copy whose first block is `body`.
fn latch_of(body: &str) -> String {
    body.replacen("i.body", "i.inc", 1)
}

/// How many values the copy's lines define whose name starts with a line's stem and holds `part` (`_rf0`, the
/// run's `f` load; `_f1`, its step).
fn line_defs(lines: &[String], part: &str) -> usize {
    lines
        .iter()
        .filter(|l| {
            l.split_once(" = ").is_some_and(|(d, _)| {
                (d.starts_with("%qpdln") || d.starts_with("%pdline")) && d.contains(part)
            })
        })
        .count()
}

/// Each case's lowering has its line copies (or none past the bound), `i.pick` tests whether a line ramps, each line
/// copy steps no `f` and the copy it was made from steps both lines' `f`; the build without the copies has none.
#[test]
fn the_line_copy_steps_no_f() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(steps_no_f)
        .expect("thread")
        .join()
        .expect("joins");
}

fn steps_no_f() {
    for mode in MODES {
        for c in CASES {
            let what = format!("{mode:?} {c:?}");
            let ctx = inkwell::context::Context::create();
            let ir = module(&ctx, &patch(c), mode, false)
                .print_to_string()
                .to_string();
            let cfg = func_cfg(&ir, "pdlang_process_in");
            let stem = if c.queue { "qpdln" } else { "pdline0" };
            assert!(
                cfg.keys().any(|b| b.starts_with(&format!("{stem}.idle"))),
                "{what}: not the {stem} line's run start\n{ir}"
            );
            let (base, lns) = want_copies(c);
            for b in base.iter().chain(lns.iter()) {
                assert!(cfg.contains_key(*b), "{what}: no {b}\n{ir}");
            }
            let ramps = cfg
                .iter()
                .filter(|(b, _)| b.starts_with("i.pick"))
                .flat_map(|(_, (ls, _))| ls.iter())
                .any(|l| l.starts_with("%pdln.ramps"));
            assert_eq!(ramps, !lns.is_empty(), "{what}: the pick's line test\n{ir}");
            if lns.is_empty() {
                assert!(
                    !cfg.keys().any(|b| b.ends_with(".ln") || b == "i.pick.ln"),
                    "{what}: a line copy past the bound\n{ir}"
                );
            }
            for b in &lns {
                let (_, ls) = copy_lines(&cfg, b, &latch_of(b));
                for part in ["_rf0", "_f1"] {
                    assert_eq!(line_defs(&ls, part), 0, "{what}: `{part}` in {b}\n{ir}");
                }
                let from = b.trim_end_matches(".ln");
                let (_, fs) = copy_lines(&cfg, from, &latch_of(from));
                for part in ["_rf0", "_f1"] {
                    assert_eq!(line_defs(&fs, part), 2, "{what}: `{part}` in {from}\n{ir}");
                }
            }
            let ctx = inkwell::context::Context::create();
            let off = module(&ctx, &patch(c), mode, true)
                .print_to_string()
                .to_string();
            let cfg = func_cfg(&off, "pdlang_process_in");
            assert!(
                !cfg.keys().any(|b| b.ends_with(".ln")),
                "{what}: a line copy with the copies off\n{off}"
            );
        }
    }
}

/// Every case without a `tabwrite~` renders every output sample and every ctx byte, after every host call, as the
/// build without the line copies, bit for bit.
#[test]
fn the_line_copy_renders_as_the_build_without_it() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(renders)
        .expect("thread")
        .join()
        .expect("joins");
}

fn renders() {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    let inp = input();
    for mode in MODES {
        for c in CASES.into_iter().filter(|c| !c.tabw) {
            let text = patch(c);
            let ctxs = [
                inkwell::context::Context::create(),
                inkwell::context::Context::create(),
            ];
            let ees: Vec<_> = ctxs
                .iter()
                .zip([false, true])
                .map(|(cx, off)| {
                    module(cx, &text, mode, off)
                        .create_jit_execution_engine(inkwell::OptimizationLevel::None)
                        .expect("jit")
                })
                .collect();
            let sz = unsafe { ees[0].get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
            let sz = unsafe { sz.call() } as usize;
            for split in splits() {
                let what = format!("{mode:?} {c:?} split {:?}", &split[..split.len().min(6)]);
                let mut sts: Vec<Vec<u128>> = vec![vec![0u128; sz / 16 + 1]; 2];
                for (ee, st) in ees.iter().zip(sts.iter_mut()) {
                    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
                    unsafe { init.call(st.as_mut_ptr() as *mut u8, SR) };
                }
                let mut now = 0usize;
                for (call, &k) in split.iter().enumerate() {
                    let mut outs: Vec<Vec<f32>> = Vec::new();
                    for (ee, st) in ees.iter().zip(sts.iter_mut()) {
                        let cp = st.as_mut_ptr() as *mut u8;
                        if c.queue {
                            let send = HostSend::get(ee).expect("pdlang_send");
                            for &(at, v, ms) in HOST.iter().filter(|e| e.0 >= now && e.0 < now + k)
                            {
                                // pdlang mode: due at its own sample; libpd mode: sent for the call's start.
                                let at = if mode == CompatMode::Pdlang { at } else { now };
                                let dms = (at - now) as f64 * 1000.0 / SR;
                                let atoms: Vec<f32> = std::iter::once(v).chain(ms).collect();
                                let rc = unsafe { send.send_name(cp, "pin", dms, &atoms) };
                                assert_eq!(rc, 1, "pdlang_send: queued");
                            }
                        }
                        let pr = PlanarProcIn::get(ee).expect("pdlang_process_in");
                        let mut o = vec![0f32; 2 * k];
                        unsafe {
                            pr.call(cp, inp[now..now + k].as_ptr(), 1, o.as_mut_ptr(), k as i32)
                        };
                        outs.push(o);
                    }
                    let first = (0..2 * k).find(|&i| outs[0][i].to_bits() != outs[1][i].to_bits());
                    assert_eq!(
                        first.map(|i| (i, outs[0][i], outs[1][i])),
                        None,
                        "{what}: call {call} at frame {now}: (planar index, with, without)"
                    );
                    let bytes = |st: &Vec<u128>| -> Vec<u8> {
                        st.iter().flat_map(|w| w.to_le_bytes()).take(sz).collect()
                    };
                    let (a, b) = (bytes(&sts[0]), bytes(&sts[1]));
                    let first = (0..sz).find(|&i| a[i] != b[i]);
                    assert_eq!(
                        first, None,
                        "{what}: call {call} at frame {now}: the first differing ctx byte"
                    );
                    now += k;
                }
            }
        }
    }
}
