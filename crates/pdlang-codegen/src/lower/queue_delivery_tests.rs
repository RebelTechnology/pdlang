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

fn run(pd: &str, sr: f64, total: usize, parts: &[usize]) -> Vec<(u32, String, String)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch(pd).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    assert!(m.get_function("pdlang_q_run").is_some());
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m
        .get_function("pdlang_host_print")
        .expect("imports the print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * parts.iter().max().unwrap()];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, sr) };
    assert!(
        SEEN.with(|s| s.borrow().is_empty()),
        "nothing is printed from pdlang_init"
    );
    let (mut pos, mut k) = (0usize, 0usize);
    while pos < total {
        let c = parts[k % parts.len()].min(total - pos);
        k += 1;
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        pos += c;
    }
    SEEN.with(|s| s.borrow().clone())
}

fn reference(pd: &str, sr: f64, total: u64) -> Vec<(u32, String, String)> {
    let q = pdlang_control::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    q.run(sr, total)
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
        .collect()
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap()
}

/// `$PDLANG_HVCC_SRC/<sub>` in the hvcc checkout (`ci/container.sh` sets the variable); panics naming the variable
/// when it is unset or its checkout lacks `sub`.
fn hvcc_path(sub: &str) -> String {
    let root =
        std::env::var("PDLANG_HVCC_SRC").expect("PDLANG_HVCC_SRC (the hvcc checkout) is not set");
    let p = format!("{root}/{sub}");
    assert!(
        std::path::Path::new(&p).exists(),
        "{p} does not exist: PDLANG_HVCC_SRC={root} is not an hvcc checkout"
    );
    p
}

fn hv() -> String {
    hvcc_path("tests/pd/control")
}

/// The JIT equals the reference (every f32 bit, `{:?}`) for test-metro / test-line /
/// the long-render probe q5, block partitions 1024 and 1,7,64,480,13, at 48 and
/// 44.1 kHz; the horizon bounds the trace.
#[test]
fn jit_equals_reference_across_partitions_and_rates() {
    let q5 = format!(
        "{}/testdata/ctlqueue/probes/q5_free_metros_counter_line.pd",
        env!("CARGO_MANIFEST_DIR")
    );
    for (pd, total) in [
        (read(&format!("{}/test-metro.pd", hv())), 100 * 1024usize),
        (read(&format!("{}/test-line.pd", hv())), 2 * 1024),
        (read(&q5), 50 * 1024),
    ] {
        for sr in [48000.0, 44100.0] {
            let want = reference(&pd, sr, total as u64);
            assert!(!want.is_empty());
            assert_eq!(run(&pd, sr, total, &[1024]), want);
            assert_eq!(run(&pd, sr, total, &[1, 7, 64, 480, 13]), want);
        }
    }
    let m = read(&format!("{}/test-metro.pd", hv()));
    assert!(
        run(&m, 48000.0, 0, &[1]).is_empty(),
        "no process call, no print"
    );
    assert_eq!(run(&m, 48000.0, 4800, &[64]).len(), 1);
    assert_eq!(run(&m, 48000.0, 4801, &[64]).len(), 2);
}

/// The run-time binops / unops (mod % div << >> & | && || atan2, abs sin exp
/// log sqrt wrap ...): the JIT's IR equals the reference machine (`control::rt_binop` / `rt_unop`) for every
/// host partition and two sample rates, on the cycle's own probes (each value a run-time counter).
#[test]
fn jit_equals_reference_runtime_binops_unops() {
    for stem in [
        "p60b_runtime_mod_div_negative",
        "p60c_runtime_unops_domain_edges",
        "p60d_runtime_bitwise_logical_atan2",
        "q46_r05_runtime_unop",
    ] {
        let pd = read(&format!(
            "{}/testdata/queueops/probes/{}.pd",
            env!("CARGO_MANIFEST_DIR"),
            stem
        ));
        for sr in [48000.0, 44100.0] {
            let want = reference(&pd, sr, 4096);
            assert!(!want.is_empty(), "{}", stem);
            assert_eq!(run(&pd, sr, 4096, &[1024]), want, "{}", stem);
            assert_eq!(run(&pd, sr, 4096, &[1, 7, 64, 480, 13]), want, "{}", stem);
        }
    }
}

/// One host step of [`run_snap`]: process `n` samples (in the run's partition), or send
/// a bang to the host receiver `name` (`pdlang_send` to its input entry, no floats, no delay).
enum Step {
    Process(usize),
    Bang(&'static str),
}

/// The ctx module of `pd` in `mode` at 48 kHz, driven by `steps` with every `Process` split into
/// `parts` host blocks; returns every print.
fn run_snap(
    pd: &str,
    mode: pdparse::CompatMode,
    steps: &[Step],
    parts: &[usize],
) -> Vec<(u32, String, String)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).unwrap();
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    assert!(m.get_function("pdlang_q_run").is_some(), "a queue plan");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m.get_function("pdlang_host_print").expect("print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * parts.iter().max().unwrap()];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut k = 0usize;
    for st in steps {
        match st {
            Step::Process(n) => {
                let mut left = *n;
                while left > 0 {
                    let c = parts[k % parts.len()].min(left);
                    k += 1;
                    unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                    left -= c;
                }
            }
            Step::Bang(name) => {
                let send = crate::lower::test_send::HostSend::get(&ee).expect("exported");
                let rc = unsafe { send.send_name(cp, name, 0.0, &[]) };
                assert_eq!(rc, 1, "queued");
            }
        }
    }
    SEEN.with(|s| s.borrow().clone())
}

/// A counter (`sig~ 1` into `rpole~`, its coefficient `sig~ 1` as a signal): sample n is n + 1, so a
/// `snapshot~` value v is the sample at index v - 1.
const SNAP_COUNTER: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 rpole~;\n\
     #X obj 0 0 sig~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 1 1;\n#X connect 1 0 3 0;\n";

/// A queue-lowered `snapshot~` under libpd / pdlang returns the LAST sample of the tick
/// before the bang's tick start and prints it at once (Pd 0.56-5, `d_ctl.c:454-483`): `metro 10` at 48 kHz bangs at Pd
/// time 0 / 480 / 960 / 1440 / 1920, delivered at ticks 0 / 448 / 960 / 1408 / 1920 (rule T), so the values are the
/// initial 0, then the counter at 447 / 959 / 1407 / 1919. The print reports Pd's logical time (rule P). Every host
/// partition gives the same prints; hvcc mode keeps hvcc's read-at-the-bang, output one sample later.
#[test]
fn pd_snapshot_queue_bang_at_tick_start() {
    let pd = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print S;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 1 0 6 0;\n#X connect 6 0 7 0;\n",
        SNAP_COUNTER
    );
    let want = vec![
        (0, "S".to_string(), "0.0".to_string()),
        (480, "S".to_string(), "448.0".to_string()),
        (960, "S".to_string(), "960.0".to_string()),
        (1440, "S".to_string(), "1408.0".to_string()),
        (1920, "S".to_string(), "1920.0".to_string()),
    ];
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        for parts in [&[64usize][..], &[512], &[32], &[37], &[1, 7, 64, 480, 13]] {
            assert_eq!(
                run_snap(&pd, mode, &[Step::Process(2048)], parts),
                want,
                "{:?} {:?}",
                mode,
                parts
            );
        }
    }
    // hvcc mode: the read at the bang's own sample, the float one sample later (counter at 480 = 481).
    let h = run_snap(
        &pd,
        pdparse::CompatMode::Hvcc,
        &[Step::Process(2048)],
        &[64],
    );
    assert_eq!(h[1], (481, "S".to_string(), "481.0".to_string()));
}

/// Two `snapshot~`s banged in one tick (`t b b`, right outlet first) both return the same tick's last
/// sample, each printed at once in Pd's depth-first order (B before A).
#[test]
fn pd_snapshot_queue_two_in_one_tick() {
    let pd = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 t b b;\n#X obj 0 0 snapshot~;\n\
         #X obj 0 0 print A;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print B;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 1 9 0;\n\
         #X connect 1 0 7 0;\n#X connect 1 0 9 0;\n#X connect 7 0 8 0;\n#X connect 9 0 10 0;\n",
        SNAP_COUNTER
    );
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        for parts in [&[64usize][..], &[37]] {
            let got = run_snap(&pd, mode, &[Step::Process(1000)], parts);
            let s = |ts: u32, l: &str, v: &str| (ts, l.to_string(), v.to_string());
            assert_eq!(
                got,
                vec![
                    s(0, "B", "0.0"),
                    s(0, "A", "0.0"),
                    s(480, "B", "448.0"),
                    s(480, "A", "448.0"),
                    s(960, "B", "960.0"),
                    s(960, "A", "960.0"),
                ],
                "{:?} {:?}",
                mode,
                parts
            );
        }
    }
}

/// A host bang (`r B @hv_event`) sent between host blocks takes effect at the next tick start
/// (research rule H: `64 * ceil(n0 / 64)`), where the `snapshot~` returns the sample before it: sent after 1024
/// samples (host block 64) -> the counter at 1023; after 1056 (block 32) or 1036 (block 37), mid-tick -> at 1087.
/// Pd's logical time then is the tick start (rule P), which the print reports.
#[test]
fn pd_snapshot_queue_host_bang_mid_tick() {
    let pd = format!(
        "{}#X obj 0 0 r B @hv_event;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print S;\n\
         #X connect 4 0 5 0;\n#X connect 1 0 5 0;\n#X connect 5 0 6 0;\n",
        SNAP_COUNTER
    );
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        // `sample-clock`, a listed move: pdlang mode delivers the bang at its own sample
        // `n0` (the time between process calls is the samples processed), where the `snapshot~` (a DSP-tick source)
        // still returns the last sample of the last whole tick (the counter at 1023).
        let pdl = mode == pdparse::CompatMode::Pdlang;
        for (hb, n0, ts, v) in [
            (64usize, 1024usize, 1024u32, "1024.0"),
            (
                32,
                1056,
                if pdl { 1056 } else { 1088 },
                if pdl { "1024.0" } else { "1088.0" },
            ),
            (
                37,
                1036,
                if pdl { 1036 } else { 1088 },
                if pdl { "1024.0" } else { "1088.0" },
            ),
        ] {
            let got = run_snap(
                &pd,
                mode,
                &[Step::Process(n0), Step::Bang("B"), Step::Process(300)],
                &[hb],
            );
            assert_eq!(
                got,
                vec![(ts, "S".to_string(), v.to_string())],
                "{:?} hb {}",
                mode,
                hb
            );
        }
    }
}

/// The host-bang runs of the `;` / `list store` send tests: a bang to `go` after `n0` samples
/// in host blocks of `hb`, then 300 more samples; every print.
fn run_sends(
    pd: &str,
    mode: pdparse::CompatMode,
    hb: usize,
    n0: usize,
) -> Vec<(u32, String, String)> {
    run_snap(
        pd,
        mode,
        &[Step::Process(n0), Step::Bang("go"), Step::Process(300)],
        &[hb],
    )
}

/// (host block, frames before the bang, the tick start the bang takes effect at: rule H, `64 * ceil(n0 / 64)`).
/// 32 and 37 send in the middle of a tick.
const SENDS_HB: [(usize, usize, u32); 4] = [
    (64, 1024, 1024),
    (512, 1024, 1024),
    (32, 1056, 1088),
    (37, 1036, 1088),
];

/// `sample-clock`, a listed move: the sample a host bang sent after `n0` samples takes
/// effect at: libpd mode's tick start `t` (rule H), pdlang mode's `n0` itself (the bang at its own sample).
fn sends_at(mode: pdparse::CompatMode, n0: usize, t: u32) -> u32 {
    if mode == pdparse::CompatMode::Pdlang {
        n0 as u32
    } else {
        t
    }
}

fn pr(ts: u32, l: &str, v: &str) -> (u32, String, String) {
    (ts, l.to_string(), v.to_string())
}

/// Under libpd / pdlang a message box's `;` parts are sent when the box is triggered
/// (`g_text.c:407-409`, `binbuf_eval`), in order, all in the trigger's tick: `t b b` fires its right outlet first, so
/// `[; ra 1; rb 2(` sends ra then rb, and only then does the left outlet's `[; ra 3(` run. A host bang sent mid-tick
/// (host blocks 32, 37) takes effect at the next tick start, with every send in that same tick.
#[test]
fn pd_semi_sends_same_tick_in_order() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r go @hv_event;\n#X obj 0 0 t b b;\n\
              #X msg 0 0 \\; ra 1 \\; rb 2;\n#X msg 0 0 \\; ra 3;\n#X obj 0 0 r ra;\n#X obj 0 0 print A;\n\
              #X obj 0 0 r rb;\n#X obj 0 0 print B;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n\
              #X connect 1 0 3 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n";
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        for (hb, n0, t) in SENDS_HB {
            let t = sends_at(mode, n0, t);
            assert_eq!(
                run_sends(pd, mode, hb, n0),
                vec![pr(t, "A", "1.0"), pr(t, "B", "2.0"), pr(t, "A", "3.0")],
                "{:?} hb {}",
                mode,
                hb
            );
        }
    }
}

/// A `;` send that triggers another `;` send runs it to the end first (depth-first): `[; ra 1; rb 2(` sends
/// `ra`, whose receiver's `[; rb 5(` prints B 5 before the box goes on to `rb 2`. A deferred (queued) send would print
/// B 2 first.
#[test]
fn pd_semi_send_depth_first() {
    let pd =
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 r go @hv_event;\n#X msg 0 0 \\; ra 1 \\; rb 2;\n\
              #X obj 0 0 r ra;\n#X msg 0 0 \\; rb 5;\n#X obj 0 0 r rb;\n#X obj 0 0 print B;\n\
              #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        for (hb, n0, t) in SENDS_HB {
            let t = sends_at(mode, n0, t);
            assert_eq!(
                run_sends(pd, mode, hb, n0),
                vec![pr(t, "B", "5.0"), pr(t, "B", "2.0")],
                "{:?} hb {}",
                mode,
                hb
            );
        }
    }
}

/// `list store`'s `send` delivers the stored list to the receiver at once (`x_list.c:373-397`), in the
/// trigger's tick and in depth-first order with the `;` send beside it (`t b b`: right outlet, the `send`, first).
/// hvcc mode does not lower a `list store` on the run-time queue at all (unchanged).
#[test]
fn pd_list_store_send_same_tick() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r go @hv_event;\n#X obj 0 0 t b b;\n\
              #X msg 0 0 send rx;\n#X obj 0 0 list store 5 7;\n#X msg 0 0 \\; ry 9;\n#X obj 0 0 r rx;\n\
              #X obj 0 0 print X;\n#X obj 0 0 r ry;\n#X obj 0 0 print Y;\n#X connect 0 0 1 0;\n\
              #X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 5 0 6 0;\n\
              #X connect 7 0 8 0;\n";
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        for (hb, n0, t) in SENDS_HB {
            let t = sends_at(mode, n0, t);
            assert_eq!(
                run_sends(pd, mode, hb, n0),
                vec![pr(t, "X", "5.0 7.0"), pr(t, "Y", "9.0")],
                "{:?} hb {}",
                mode,
                hb
            );
        }
    }
    let ctx = Context::create();
    let p = pdparse::parse_patch_hvcc(pd).unwrap();
    assert!(build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).is_err());
}

/// A `list store` whose list a host bang sets through its right inlet (`[3 4(`) and whose `[send foo(` reaches two
/// `[r foo]`: each receive takes the stored list at once, in Pd's bind order (the later-created `[r foo] -> [+ 1] ->
/// [print B]` first: the list `3 4` into `+` is 3 + 4), in the bang's tick; a `[bang(` into the left inlet then sends
/// the stored list out of outlet 0. As libpd 0.56-5 prints the same shape (tests/cases/lssend.mk). hvcc mode refuses
/// the patch.
#[test]
fn pd_list_store_send_runtime_list() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r go @hv_event;\n#X obj 0 0 t b b b;\n\
              #X msg 0 0 3 4;\n#X msg 0 0 send foo;\n#X obj 0 0 list store;\n#X obj 0 0 r foo;\n\
              #X obj 0 0 r foo;\n#X obj 0 0 + 1;\n#X obj 0 0 print A;\n#X obj 0 0 print B;\n\
              #X obj 0 0 print L;\n#X msg 0 0 bang;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n\
              #X connect 2 0 4 1;\n#X connect 1 1 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 8 0;\n\
              #X connect 6 0 7 0;\n#X connect 7 0 9 0;\n#X connect 1 0 11 0;\n#X connect 11 0 4 0;\n\
              #X connect 4 0 10 0;\n";
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        let (hb, n0, t) = SENDS_HB[0];
        let t = sends_at(mode, n0, t);
        assert_eq!(
            run_sends(pd, mode, hb, n0),
            vec![
                pr(t, "B", "7.0"),
                pr(t, "A", "3.0 4.0"),
                pr(t, "L", "3.0 4.0")
            ],
            "{:?}",
            mode
        );
    }
    let ctx = Context::create();
    let p = pdparse::parse_patch_hvcc(pd).unwrap();
    assert!(build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).is_err());
}

/// The block loop (IR block `blk.hdr`) is built in the pd modes only, for both ABIs: on a
/// run-time queue plan (`metro` -> `snapshot~`) and on a static tick schedule (`del` -> `osc~`). In hvcc mode it
/// would deliver every message up to 63 samples early (a snapshot~ bang would read the block start's sample, 449, not
/// its own, 481). Gated on the mode passed in (`abi::block_loop_kind`, `CtlRt::mode`):
/// libpd and pdlang mode take it, hvcc mode does not.
#[test]
fn block_loop_libpd_mode_only() {
    use super::pdosc_tests::ir;
    let queue = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print S;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 1 0 6 0;\n#X connect 6 0 7 0;\n",
        SNAP_COUNTER
    );
    let stat = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X msg 0 0 440;\n\
                #X obj 0 0 osc~ 220;\n#X obj 0 0 dac~;\n#X obj 0 0 r pin;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 5 0 3 0;\n\
                #X connect 3 0 4 0;\n";
    // The binding drops the module's temporaries before `ctx` (a tail expression would outlive it).
    #[allow(clippy::let_and_return)]
    let ctx_ir = |pd: &str, mode: pdparse::CompatMode| {
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(pd).unwrap();
        p.compat = mode;
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers");
        let s = m.print_to_string().to_string();
        s
    };
    for pd in [queue.as_str(), stat] {
        for mode in [
            pdparse::CompatMode::Hvcc,
            pdparse::CompatMode::Libpd,
            pdparse::CompatMode::Pdlang,
        ] {
            let want = mode != pdparse::CompatMode::Hvcc;
            assert_eq!(
                ctx_ir(pd, mode).contains("blk.hdr"),
                want,
                "ctx {:?}\n{}",
                mode,
                pd
            );
            assert_eq!(
                ir(pd, mode).contains("blk.hdr"),
                want,
                "render {:?}\n{}",
                mode,
                pd
            );
        }
    }
}
