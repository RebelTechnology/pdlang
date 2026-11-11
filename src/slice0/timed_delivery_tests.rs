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
            1 => format!("{}", x.f),
            _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect();
    SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
}

/// Run the ctx module: init at `sr`, process `total` samples in `parts` chunks;
/// return every print the module called.
fn run(pd: &str, sr: f64, total: usize, parts: &[usize]) -> Vec<(u32, String, String)> {
    run_mode(pd, pdparse::CompatMode::Hvcc, sr, total, parts)
}

/// Cycle 113 (w2-snapshot): [`run`] in compatibility mode `mode`.
fn run_mode(
    pd: &str,
    mode: pdparse::CompatMode,
    sr: f64,
    total: usize,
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
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m
        .get_function("pdlang_host_print")
        .expect("imports the print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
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

fn up(name: &str) -> String {
    std::fs::read_to_string(format!(
            "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control/{}",
            name
        ))
        .unwrap()
}

fn r(ts: u32, l: &str, a: &str) -> (u32, String, String) {
    (ts, l.to_string(), a.to_string())
}

/// Cycle 52: a `list store` `send` prints at the first sample of the NEXT host block,
/// stamped with the start of the block it was sent in (hvcc's input queue): so, unlike every
/// other timed event, the trace depends on the host's block partition, as hvcc's does.
#[test]
fn deferred_list_store_send_delivery() {
    let pd = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/harness/evidence/hostrecv-cycle52/probes/p52c_list_store_send_next_block.pd"
    ))
    .unwrap();
    // 1024-sample blocks (hvcc's test main): the p52c golden.
    let b1024 = vec![
        r(0, "P", "9"),
        r(0, "F", "7 8"),
        r(1440, "P", "after"),
        r(1024, "F", "5 8"),
    ];
    assert_eq!(run(&pd, 48000.0, 3 * 1024, &[1024]), b1024);
    // The second send (at 1440) is delivered only by a third block.
    assert_eq!(run(&pd, 48000.0, 2 * 1024, &[1024]), b1024[..3].to_vec());
    // One block: the first send is never delivered.
    assert_eq!(run(&pd, 48000.0, 1024, &[1024]), b1024[..1].to_vec());
    // 1000-sample blocks: stamped 0 and 1000 (the start of the block holding 1440).
    assert_eq!(
        run(&pd, 48000.0, 3000, &[1000]),
        vec![
            r(0, "P", "9"),
            r(0, "F", "7 8"),
            r(1440, "P", "after"),
            r(1000, "F", "5 8"),
        ]
    );
    // Irregular blocks 7, 1500, ...: the first send (in block [0, 7)) is delivered at 7.
    let v = run(&pd, 48000.0, 4000, &[7, 1500]);
    assert_eq!(v[1], r(0, "F", "7 8"));
    assert_eq!(v[3], r(7, "F", "5 8"), "1440 falls in the block [7, 1507)");
}

/// Cycle 114 (w2-sends, D2): the same p52c probe under libpd / pdlang. Pd's `list store` `send` calls `pd_list` on the
/// receiver at once (`x_list.c:373-397`), so F prints in its trigger's instant and depth-first order, before P (the
/// `t b b b b` outlet after it), and at the `del 30` (1440) the stored list is already `5 8`. Nothing waits for a
/// block start, so every host partition gives the same prints (libpd agrees:
/// harness/evidence/pdsends-cycle114/results.txt, p52c rows). Checked only once `control::PD_LS_SEND_SYNC` is on
/// (harness/evidence/pdsends-cycle114/pdprint109-sync.patch); before that the cycle-109 deferral holds.
#[test]
fn pd_list_store_send_synchronous_timed() {
    if !crate::control::PD_LS_SEND_SYNC {
        eprintln!(
            "PD_LS_SEND_SYNC is off: apply harness/evidence/pdsends-cycle114/pdprint109-sync.patch"
        );
        return;
    }
    let pd = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/harness/evidence/hostrecv-cycle52/probes/p52c_list_store_send_next_block.pd"
    ))
    .unwrap();
    let want = vec![
        r(0, "F", "7 8"),
        r(0, "P", "9"),
        r(1440, "F", "5 8"),
        r(1440, "P", "after"),
    ];
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        for parts in [&[1024usize][..], &[64], &[32], &[37], &[7, 1500]] {
            assert_eq!(
                run_mode(&pd, mode, 48000.0, 3000, parts),
                want,
                "{:?} {:?}",
                mode,
                parts
            );
        }
    }
}

/// Cycle 53: test-inlet and test-threshold through the ctx ABI, at 48 kHz in 1024-sample
/// blocks AND in irregular blocks (the signal -> control path is block-partition independent:
/// every event is per sample under HV_SIMD_NONE), and test-threshold at 44.1 kHz (the dead
/// time is `(int)(100 * sr / 1000)` = 4410 samples there).
#[test]
fn sigctl_targets_delivery() {
    let inlet = vec![
        r(0, "right", "test"),
        r(241, "left", "0.5"),
        r(480, "right", "test2"),
        r(721, "left", "0.5"),
    ];
    let thr48 = vec![
        r(4800, "rest", "bang"),
        r(24000, "trigger", "bang"),
        r(28800, "rest", "bang"),
        r(48000, "trigger", "bang"),
        r(120000, "rest", "bang"),
    ];
    for parts in [&[1024usize][..], &[7, 1500, 64][..]] {
        assert_eq!(run(&up("test-inlet.pd"), 48000.0, 1024, parts), inlet);
        assert_eq!(
            run(&up("test-threshold.pd"), 48000.0, 120 * 1024, parts),
            thr48
        );
    }
    assert_eq!(
        run(&up("test-threshold.pd"), 44100.0, 120 * 1024, &[1024]),
        vec![
            r(4410, "rest", "bang"),
            r(22050, "trigger", "bang"),
            r(26460, "rest", "bang"),
            r(44100, "trigger", "bang"),
            r(110250, "rest", "bang"),
        ]
    );
}

/// Cycle 56 (w1-cyclone): three `snapshot~`s banged in ONE instant read the cyclone ops'
/// HV_SIMD_NONE values (`bitand~` -7.3 & 11 = 9, `lessthan~` 2.5 < 2.3 = 0, `bitnot~` ~(-7) =
/// 6) and print one sample later in hvcc's signal-function order (A, B, C: the order of their
/// leaf prints); block-partition and sample-rate independent.
#[test]
fn cyclone_ops_three_snapshots_one_instant() {
    let pd = "#N canvas 0 0 400 400 12;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n\
                  #X obj 0 0 sig~ -7.3;\n#X obj 0 0 sig~ 11;\n#X obj 0 0 cyclone/bitand~;\n\
                  #X obj 0 0 snapshot~;\n#X obj 0 0 print A;\n#X obj 0 0 sig~ 2.5;\n\
                  #X obj 0 0 sig~ 2.3;\n#X obj 0 0 cyclone/lessthan~;\n#X obj 0 0 snapshot~;\n\
                  #X obj 0 0 print B;\n#X obj 0 0 cyclone/bitnot~;\n#X obj 0 0 snapshot~;\n\
                  #X obj 0 0 print C;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
                  #X connect 1 1 10 0;\n#X connect 1 1 13 0;\n#X connect 2 0 4 0;\n\
                  #X connect 3 0 4 1;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                  #X connect 7 0 9 0;\n#X connect 8 0 9 1;\n#X connect 9 0 10 0;\n\
                  #X connect 10 0 11 0;\n#X connect 2 0 12 0;\n#X connect 12 0 13 0;\n\
                  #X connect 13 0 14 0;\n";
    let want = vec![r(1, "A", "9"), r(1, "B", "0"), r(1, "C", "6")];
    assert_eq!(run(pd, 48000.0, 1024, &[1024]), want);
    assert_eq!(run(pd, 48000.0, 1024, &[1, 7, 64]), want);
    assert_eq!(run(pd, 44100.0, 1024, &[1024]), want);
}

/// Cycle 57 (w1-cyclone2): six `snapshot~`s banged in ONE instant read the cyclone
/// transcendental ops' libm values (= hvcc's HV_SIMD_NONE: sinf(1), atanhf(1) = inf ->
/// __bitsafe~f 0, atan2f(-0, -0) = -pi, cartopol~ (-3, 4) = (5, atan2f(4, -3)), poltocar~
/// (-2, 0.5) y = -2 * sinf(0.5)) and print one sample later in leaf order (A..F).
#[test]
fn cyclone_trig_six_snapshots_one_instant() {
    let pd = "#N canvas 0 0 400 400 12;\n#X obj 0 0 loadbang;\n#X obj 0 0 sig~ 1;\n\
                  #X obj 0 0 cyclone/sinx~;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print A;\n\
                  #X obj 0 0 atanh~;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print B;\n\
                  #X obj 0 0 sig~ 0;\n#X obj 0 0 *~ -1;\n#X obj 0 0 cyclone/atan2~;\n\
                  #X obj 0 0 snapshot~;\n#X obj 0 0 print C;\n#X obj 0 0 sig~ -3;\n\
                  #X obj 0 0 sig~ 4;\n#X obj 0 0 cyclone/cartopol~;\n#X obj 0 0 snapshot~;\n\
                  #X obj 0 0 print D;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print E;\n\
                  #X obj 0 0 sig~ -2;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 cyclone/poltocar~;\n\
                  #X obj 0 0 snapshot~;\n#X obj 0 0 print F;\n\
                  #X connect 0 0 3 0;\n#X connect 0 0 6 0;\n#X connect 0 0 11 0;\n\
                  #X connect 0 0 16 0;\n#X connect 0 0 18 0;\n#X connect 0 0 23 0;\n\
                  #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                  #X connect 1 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
                  #X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 9 0 10 1;\n\
                  #X connect 10 0 11 0;\n#X connect 11 0 12 0;\n#X connect 13 0 15 0;\n\
                  #X connect 14 0 15 1;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n\
                  #X connect 15 1 18 0;\n#X connect 18 0 19 0;\n#X connect 20 0 22 0;\n\
                  #X connect 21 0 22 1;\n#X connect 22 1 23 0;\n#X connect 23 0 24 0;\n";
    let want = vec![
        r(1, "A", "0.84147096"),
        r(1, "B", "0"),
        r(1, "C", "-3.1415927"),
        r(1, "D", "5"),
        r(1, "E", "2.2142975"),
        r(1, "F", "-0.9588511"),
    ];
    assert_eq!(run(pd, 48000.0, 1024, &[1024]), want);
    assert_eq!(run(pd, 44100.0, 1024, &[1, 7, 64]), want);
}

/// Cycle 53: snapshot~ of phasor~ 375 (out = (n mod 128) / 128 exactly): one read for two
/// bangs at ts 0, +1 sample, FIFO behind a message queued earlier for the same sample, and
/// a read at 1023 printed at the next block's first sample (probe p53a).
#[test]
fn snapshot_values_and_order() {
    let pd = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/harness/evidence/sigctl-cycle53/probes/p53a_snapshot_phasor_times.pd"
    ))
    .unwrap();
    let want = vec![
        r(1, "P", "0"),
        r(241, "Q", "bang"),
        r(241, "P", "0.875"),
        r(1024, "P", "0.9921875"),
    ];
    assert_eq!(run(&pd, 48000.0, 2048, &[1024]), want);
    assert_eq!(run(&pd, 48000.0, 2048, &[1, 1023, 13]), want);
    // The host's horizon: the 1024 output needs a 1025th sample.
    assert_eq!(run(&pd, 48000.0, 1024, &[1024]), want[..3].to_vec());
}

/// Process-time delivery: each event at its OWN timestamp, only once `now`
/// reaches it; an event past the processed horizon is NOT printed; any host
/// partition gives the same calls; the JIT equals the Rust reference.
#[test]
fn process_time_delivery_and_horizon() {
    let pipe = up("test-pipe.pd");
    assert_eq!(
        run(&pipe, 48000.0, 0, &[1]),
        vec![],
        "no process call, no print"
    );
    assert_eq!(
        run(&pipe, 48000.0, 1024, &[1024]),
        vec![r(0, "print", "100")]
    );
    let full = vec![
        r(0, "print", "100"),
        r(48000, "print", "1 500"),
        r(52800, "print", "-200"),
    ];
    assert_eq!(run(&pipe, 48000.0, 100 * 1024, &[1024]), full);
    assert_eq!(run(&pipe, 48000.0, 100 * 1024, &[1, 7, 64, 480, 13]), full);
    assert_eq!(
        run(&pipe, 48000.0, 48000, &[4096]).len(),
        1,
        "ts 48000 is sample 48000"
    );
    assert_eq!(run(&pipe, 48000.0, 48001, &[4096]).len(), 2);
    let timer = up("test-timer.pd");
    let want = vec![
        r(3312, "print", "69"),
        r(10272, "print", "214"),
        r(16560, "print", "345"),
    ];
    assert_eq!(run(&timer, 48000.0, 20 * 1024, &[1024]), want);
    // 44.1 kHz: every timestamp and timer value from the run-time sr.
    let plan = crate::control::ControlPlan::build(&pdparse::parse_patch_hvcc(&timer).unwrap())
        .unwrap()
        .unwrap()
        .timed
        .unwrap();
    let reference: Vec<(u32, String, String)> = plan
        .trace_at(44100.0, 20 * 1024)
        .into_iter()
        .map(|(ts, l, v)| {
            let a = match &v[0] {
                crate::control::TVal::F(f) => format!("{}", f),
                _ => unreachable!(),
            };
            (ts, l, a)
        })
        .collect();
    assert_eq!(run(&timer, 44100.0, 20 * 1024, &[333]), reference);
    assert_eq!(reference[0].0, crate::control::ms2samples(69.0, 44100.0));
}

/// A timed module imports the hook and calls it only from pdlang_process; a
/// static-schedule print patch still prints from pdlang_init (unchanged).
#[test]
fn timed_ir_shape() {
    let ctx = Context::create();
    let patch = pdparse::parse_patch_hvcc(&up("test-delay.pd")).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).unwrap();
    let ir = m.print_to_string().to_string();
    let init = ir.split("define void @pdlang_process").next().unwrap();
    assert!(!init.contains("call void @pdlang_host_print"));
    assert!(ir.contains("tev.check"));
    assert!(!ir.contains("fast"), "no fast-math flags");
    // docs/STATE-ABI.md: test-pipe.pd = now, ev + tev_next, tev_n + 3 + 3 = 10 slots -> 48 bytes.
    let pipe = pdparse::parse_patch_hvcc(&up("test-pipe.pd")).unwrap();
    let mp = build_ctx_module_from_graph_seeded(&ctx, "p", &pipe, None).unwrap();
    let irp = mp.print_to_string().to_string();
    let sz = irp.split("define i32 @pdlang_ctx_size").nth(1).unwrap();
    assert!(sz.contains("ret i32 48"), "{}", &sz[..sz.len().min(200)]);
}

/// Cycle 113 (w2-snapshot, D2): a counter (`sig~ 1` into `rpole~`, its coefficient `sig~ 1` as a signal): sample n is
/// n + 1, so a `snapshot~` value v is the sample at index v - 1.
const SNAP_COUNTER: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 rpole~;\n\
     #X obj 0 0 sig~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 1 1;\n#X connect 1 0 3 0;\n";

fn timed_plan(pd: &str, mode: pdparse::CompatMode) -> bool {
    let mut p = pdparse::parse_patch(pd).unwrap();
    p.compat = mode;
    crate::control::ControlPlan::build(&p)
        .unwrap()
        .unwrap()
        .timed
        .is_some()
}

/// Cycle 113 (w2-snapshot, D2): the timed static path's `snapshot~` under libpd / pdlang returns the LAST sample of the
/// tick before the bang (Pd 0.56-5 `d_ctl.c:454-483`) and prints it at once, stamped with Pd's logical time (rule P):
/// a bang at 0 returns the initial 0; `del 10` (Pd time 480, tick 448) the counter at 447; `del 30` (1440, tick
/// 1408) the counter at 1407. The timed path delivers at hvcc's sample (480, mid-tick), where the cell still holds the
/// previous tick's last sample. Every host partition gives the same prints; hvcc mode is unchanged (C3).
#[test]
fn pd_snapshot_timed_bang_values() {
    let pd = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X obj 0 0 del 10;\n#X obj 0 0 del 30;\n\
         #X obj 0 0 snapshot~;\n#X obj 0 0 print S;\n#X connect 4 0 5 0;\n#X connect 5 2 8 0;\n\
         #X connect 5 1 6 0;\n#X connect 5 0 7 0;\n#X connect 6 0 8 0;\n#X connect 7 0 8 0;\n\
         #X connect 1 0 8 0;\n#X connect 8 0 9 0;\n",
        SNAP_COUNTER
    );
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        assert!(timed_plan(&pd, mode), "the timed path");
        for parts in [&[64usize][..], &[512], &[32], &[37], &[1, 7, 64, 480, 13]] {
            assert_eq!(
                run_mode(&pd, mode, 48000.0, 2048, parts),
                vec![r(0, "S", "0"), r(480, "S", "448"), r(1440, "S", "1408")],
                "{:?} {:?}",
                mode,
                parts
            );
        }
    }
    assert_eq!(
        run(&pd, 48000.0, 2048, &[64]),
        vec![r(1, "S", "1"), r(481, "S", "481"), r(1441, "S", "1441")]
    );
}

/// Cycle 113: two timed `snapshot~`s banged in one tick (`t b b`, right outlet first) both return the tick's last
/// sample, printed at once in Pd's depth-first order (B before A).
#[test]
fn pd_snapshot_timed_two_in_one_tick() {
    let pd = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X obj 0 0 t b b;\n#X obj 0 0 snapshot~;\n\
         #X obj 0 0 print A;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print B;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 1 9 0;\n#X connect 1 0 7 0;\n\
         #X connect 1 0 9 0;\n#X connect 7 0 8 0;\n#X connect 9 0 10 0;\n",
        SNAP_COUNTER
    );
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        assert!(timed_plan(&pd, mode), "the timed path");
        for parts in [&[64usize][..], &[37]] {
            assert_eq!(
                run_mode(&pd, mode, 48000.0, 1024, parts),
                vec![r(480, "B", "448"), r(480, "A", "448")],
                "{:?} {:?}",
                mode,
                parts
            );
        }
    }
}

/// Cycle 140 (B111 step 1, K7): the ctx module's IR for `pd` in `mode` (unoptimised, block names kept).
// The binding drops the module's temporaries before `ctx` (a tail expression would outlive it).
#[allow(clippy::let_and_return)]
fn ctx_ir(pd: &str, mode: pdparse::CompatMode) -> String {
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).unwrap();
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    let s = m.print_to_string().to_string();
    s
}

/// Cycle 140: the right channel of the ctx module for `pd` in `mode`, `total` samples in `parts` chunks.
fn render_right(pd: &str, mode: pdparse::CompatMode, total: usize, parts: &[usize]) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).unwrap();
    patch.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        ee.add_global_mapping(&f, hook as *const () as usize);
    }
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * parts.iter().max().unwrap()];
    unsafe { init.call(cp, 48000.0) };
    let (mut pos, mut k) = (0usize, 0usize);
    let mut right = Vec::with_capacity(total);
    while pos < total {
        let c = parts[k % parts.len()].min(total - pos);
        k += 1;
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        right.extend_from_slice(&out[c..2 * c]);
        pos += c;
    }
    right
}

/// Cycle 140 (B111 step 1, K7): a timed plan keeps the per-sample loop in every mode, so a libpd-mode `del 10`
/// into `sig~` still lands at the timed path's own sample (480, mid-tick), for every host partition. Cycle 134's
/// prototype (ported in a237ffc5) took the block loop here and delivered the message at the tick start (448),
/// up to 63 samples early.
#[test]
fn pd_timed_plan_keeps_per_sample_delivery() {
    let pd = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 del 10;\n#X obj 0 0 t b b;\n#X obj 0 0 snapshot~;\n\
         #X obj 0 0 print S;\n#X msg 0 0 1;\n#X obj 0 0 sig~;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 1 7 0;\n#X connect 1 0 7 0;\n#X connect 7 0 8 0;\n#X connect 6 0 9 0;\n\
         #X connect 9 0 10 0;\n#X connect 10 0 3 1;\n",
        SNAP_COUNTER
    );
    let pd = pd.as_str();
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        assert!(timed_plan(pd, mode), "the timed path");
        assert!(
            !ctx_ir(pd, mode).contains("blk.hdr"),
            "{:?}: a timed plan keeps the per-sample loop",
            mode
        );
        let want = render_right(pd, mode, 1024, &[1]);
        let first = want
            .iter()
            .position(|v| *v == 1.0)
            .expect("the sig~ set lands");
        assert!(
            first > 448 && first < 512,
            "{:?}: mid-tick, not at the tick start 448 (got {})",
            mode,
            first
        );
        for parts in [&[64usize][..], &[37], &[1, 7, 64, 480, 13]] {
            assert_eq!(
                render_right(pd, mode, 1024, parts),
                want,
                "{:?} {:?}",
                mode,
                parts
            );
        }
    }
}
