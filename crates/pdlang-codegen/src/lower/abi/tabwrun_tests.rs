//! `tabwrite~`'s per-message and per-tick work kept off the sample loop's every-iteration path (thumbv7em -O2, the
//! OWL build), on the loop census's `plc_tabwrite.pd` probe (kept outside this repository): hvcc mode decodes a command (its `llvm.trunc`, a
//! `truncf` call on the Cortex-M4) where the queue stores it, so the loop only tests the pending flag, and writes and
//! steps the head behind the `head < n` branch; the pd modes apply a command in the block loop's run header, take a
//! sample's place in the tick from the run (no tick counter in the slot) and commit a tick's writes at the run's end.
use super::hdrtick_tests::sites_where;
use super::noalias_tests::m7_o2;
use pdlang_front::pdparse::CompatMode;

/// `adc~ -> tabwrite~ plct` (1024 points), `[r pin] -> [t b]` into it (the loop census's `plc_tabwrite.pd`, above).
const PTABWRITE: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #N canvas 0 0 450 300 (subpatch) 0;\n#X array plct 1024 float 1;\n#A 0 0.5 -0.25 0.75 1 0.125;\n\
    #X coords 0 1 1024 -1 200 140 1 0 0;\n#X restore 20 80 graph;\n#X obj 20 110 r pin;\n#X obj 20 140 t b;\n\
    #X obj 20 170 tabwrite~ plct;\n#X connect 0 0 5 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
    #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

/// [`PTABWRITE`] with `[f] -> [start $1(` in place of the `[t b]`: an onset known only at run time (a bang's is the
/// constant 0, whose decode folds away).
fn ptabwrite_on() -> String {
    "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #N canvas 0 0 450 300 (subpatch) 0;\n#X array plct 1024 float 1;\n#A 0 0.5 -0.25 0.75 1 0.125;\n\
    #X coords 0 1 1024 -1 200 140 1 0 0;\n#X restore 20 80 graph;\n#X obj 20 110 r pin;\n#X obj 20 140 f;\n\
    #X msg 20 155 start \\$1;\n#X obj 20 170 tabwrite~ plct;\n#X connect 0 0 6 0;\n#X connect 3 0 4 0;\n\
    #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n"
        .to_string()
}

/// Whether an IR line defines or stores the value named `%<name>` (a value LLVM renames keeps its stem).
fn defines(l: &str, name: &str) -> bool {
    l.starts_with(&format!("%{} =", name)) || l.starts_with(&format!("%{}.", name))
}

/// hvcc mode: no decode in a block on every iteration (the trunc is the queue's, at delivery); the flag's test and the
/// head's `head < n` test are, and the write, the step and the head store sit behind them.
#[test]
fn hvcc_tabwrite_decode_and_idle_are_off_the_every_iteration_path() {
    for (text, runtime_onset) in [(PTABWRITE.to_string(), false), (ptabwrite_on(), true)] {
        let ir = m7_o2(&text, CompatMode::Hvcc);
        assert!(
            ir.contains("hvtabw0_"),
            "not the hvcc tabwrite~ path\n{}",
            ir
        );
        // The decode is in the queue's dispatch (a function of its own unless inlined into the delivery).
        let (tr, tr_out) = sites_where(&ir, |l| l.contains("@llvm.trunc.f32("));
        if runtime_onset {
            assert!(ir.contains("@llvm.trunc.f32("), "no decode\n{}", ir);
        }
        assert!(
            tr.iter().all(|(_, every)| !every),
            "a decode on every iteration: {:?} ({} outside)\n{}",
            tr,
            tr_out,
            ir
        );
        let every = |name: &str| {
            let (s, _) = sites_where(&ir, |l| defines(l, name));
            assert!(!s.is_empty(), "no `%{}` in the sample loop\n{}", name, ir);
            s.iter().all(|(_, e)| *e)
        };
        assert!(every("hvtabw0_pend"), "the pending test is per sample");
        assert!(every("hvtabw0_rec"), "the head test is per sample");
        assert!(!every("hvtabw0_hd"), "the head's reload is behind the flag");
        assert!(!every("hvtabw0_h2"), "the head's step is behind `head < n`");
        for v in ["hvtabw0_st", "hvtabw0_sp", "hvtabw0_safe", "hvtabw0_wi"] {
            let (s, _) = sites_where(&ir, |l| defines(l, v));
            assert!(s.is_empty(), "`%{}` in the sample loop: {:?}", v, s);
        }
    }
}

/// libpd and pdlang mode: no decode, tick counter or tick-end test inside the sample loop; the run header decodes
/// and the run end commits.
#[test]
fn pd_tabwrite_decode_and_tick_are_outside_the_sample_loop() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // A bang's onset is the constant 0, so only the run-time onset leaves a `trunc` to find.
        let ir = m7_o2(&ptabwrite_on(), mode);
        let plain = m7_o2(PTABWRITE, mode);
        assert!(
            ir.contains("tabw0_"),
            "{:?}: not the pd tabwrite~ path\n{}",
            mode,
            ir
        );
        let (tr, tr_out) = sites_where(&ir, |l| l.contains("@llvm.trunc.f32("));
        assert!(
            tr.is_empty(),
            "{:?}: a decode in the sample loop: {:?}",
            mode,
            tr
        );
        assert!(
            tr_out > 0,
            "{:?}: no decode in the run header\n{}",
            mode,
            ir
        );
        for ir in [&ir, &plain] {
            for v in [
                "tabw0_flag",
                "tabw0_on",
                "tabw0_k1",
                "tabw0_k2",
                "tabw0_last",
                "tabw0_csi",
            ] {
                let (s, _) = sites_where(ir, |l| defines(l, v));
                assert!(
                    s.is_empty(),
                    "{:?}: `%{}` in the sample loop: {:?}",
                    mode,
                    v,
                    s
                );
            }
            let (ticks, _) = sites_where(ir, |l| {
                l.contains(", 63") && (l.contains(" and i32 ") || l.contains("icmp eq i32"))
            });
            assert!(
                ticks.is_empty(),
                "{:?}: a tick test in the sample loop: {:?}",
                mode,
                ticks
            );
            let (staged, _) = sites_where(ir, |l| l.starts_with("store float %tabw0_v,"));
            assert!(
                !staged.is_empty() && staged.iter().all(|(_, e)| *e),
                "{:?}: the staged write is not per sample: {:?}",
                mode,
                staged
            );
            // The commit's loop (its staged index's load) is outside the sample loop.
            assert!(ir.contains("%tabw0_csi"), "{:?}: no commit\n{}", mode, ir);
        }
    }
}

/// The blocks of `func` in the unoptimised IR `ir`, each with its lines and its successors (`label %x` operands).
pub(super) fn func_cfg(
    ir: &str,
    func: &str,
) -> std::collections::BTreeMap<String, (Vec<String>, Vec<String>)> {
    let mut cfg = std::collections::BTreeMap::new();
    let mut on = false;
    let mut cur = String::new();
    for l in ir.lines() {
        if l.starts_with("define ") {
            on = l.contains(&format!("@{}(", func));
            cur = "entry".to_string();
            continue;
        }
        if !on {
            continue;
        }
        if l == "}" {
            on = false;
            continue;
        }
        if !l.starts_with(' ') && l.contains(':') {
            cur = l.split(':').next().unwrap().trim_matches('"').to_string();
            continue;
        }
        let e = cfg
            .entry(cur.clone())
            .or_insert_with(|| (Vec::new(), Vec::new()));
        for s in l.split("label %").skip(1) {
            let n: String = s
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '.' || *c == '_')
                .collect();
            e.1.push(n);
        }
        e.0.push(l.trim().to_string());
    }
    cfg
}

/// libpd and pdlang mode: the block loop's run picks one of two copies of the body (`i.pick`): the recording copy
/// stages the write; the idle copy, up to its own latch, holds no writer code but steps the writer's input; only
/// a tick a recording run marked commits.
#[test]
fn pd_idle_writer_run_has_no_writer_code() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let c = inkwell::context::Context::create();
        let ir = super::noalias_tests::ctx_module(
            &c,
            PTABWRITE,
            mode,
            crate::lower::delay::DEFAULT_MAX_SR,
        )
        .print_to_string()
        .to_string();
        let cfg = func_cfg(&ir, "pdlang_process_in");
        assert!(
            cfg.contains_key("i.pick"),
            "{:?}: no copy pick\n{}",
            mode,
            ir
        );
        let mut seen = std::collections::BTreeSet::new();
        let mut todo = vec!["i.body.idle".to_string()];
        while let Some(b) = todo.pop() {
            if b == "i.inc.idle" || !seen.insert(b.clone()) {
                continue;
            }
            let (lines, succ) = cfg
                .get(&b)
                .unwrap_or_else(|| panic!("{:?}: no block {}", mode, b));
            for l in lines {
                assert!(
                    !l.contains("%tabw0_"),
                    "{:?}: writer code in the idle copy ({}): {}",
                    mode,
                    b,
                    l
                );
            }
            todo.extend(succ.iter().cloned());
        }
        assert!(
            !seen.contains("i.body"),
            "{:?}: the idle copy reaches the recording copy",
            mode
        );
        for v in ["tabw0_hrec", "tabw0_emarked", "tabw0_v"] {
            assert!(
                ir.contains(&format!("%{}", v)),
                "{:?}: no `%{}`\n{}",
                mode,
                v,
                ir
            );
        }
    }
}

/// `[r rec]` -> `[t b]` and `[r stp]` -> `[stop(` into `tabwrite~ t` (200 points) recording `phasor~ 700` (also to
/// dac~ right); `tabread~ t` at `[sig~ <idx>]` to dac~ left, the reader run before the writer.
fn host_patch(idx: usize) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 r rec;\n#X obj 0 0 t b;\n#X obj 0 0 r stp;\n#X msg 0 0 stop;\n\
         #X obj 0 0 phasor~ 700;\n#X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t 200;\n#X obj 0 0 tabread~ t;\n\
         #X obj 0 0 dac~;\n#X obj 0 0 sig~ {idx};\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 4 0 8 1;\n\
         #X connect 9 0 7 0;\n#X connect 7 0 8 0;\n"
    )
}

/// Where a host message sent before the call starting at `start`, due at sample `t`, lands: pdlang mode at its own
/// sample; libpd mode at the start of the tick that holds it, or the next one when that has already begun.
fn host_lands(mode: CompatMode, start: usize, t: usize) -> usize {
    match mode {
        CompatMode::Pdlang => t,
        _ => {
            let s = t / 64 * 64;
            if s >= start {
                s
            } else {
                s + 64
            }
        }
    }
}

/// Pd's (and pdlang mode's) writer over `input` with the host's `1` (record from 0) / `0` (stop) landing at the
/// samples in `ev`: the reader's output at `idx`, each sample's write staged and the tick's writes reaching the table
/// after its last sample.
fn host_model(input: &[f32], ev: &[(usize, f32)], idx: usize) -> Vec<f32> {
    let n = 200i64;
    let mut t = vec![0f32; n as usize];
    let mut ph: Option<i64> = None;
    let mut staged: Vec<(usize, f32)> = Vec::new();
    let mut out = Vec::new();
    for (s, &x) in input.iter().enumerate() {
        for (at, v) in ev {
            if *at == s {
                ph = if *v == 1.0 { Some(0) } else { None };
            }
        }
        out.push(t[idx]);
        if let Some(p) = ph.filter(|p| *p < n) {
            let u = x.to_bits();
            let bos = (u & 0x2000_0000) == ((u >> 1) & 0x2000_0000);
            staged.push((p as usize, if bos { 0.0 } else { x }));
            ph = (p + 1 < n).then_some(p + 1);
        }
        if s % 64 == 63 {
            for (k, v) in staged.drain(..) {
                t[k] = v;
            }
        }
    }
    out
}

/// Recording that starts and stops inside a tick (pdlang mode delivers a host message at its own sample, so an idle
/// run and a recording run share a tick, in either order), stops at the table's end inside a run, and restarts at a
/// tick start, over host calls of several lengths: the reader's output is the model's bit for bit at indices
/// across the tick edges and the table, in both pd modes, unoptimised and at -O2.
#[test]
fn pd_writer_mixed_ticks_equal_the_model() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(mixed_ticks)
        .expect("thread")
        .join()
        .expect("joins");
}

fn mixed_ticks() {
    use super::test_proc::PlanarProc;
    use crate::lower::test_send::HostSend;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    const TOTAL: usize = 64 * 14;
    // (sample, value): idle then recording in tick 1, recording then idle in tick 3, a start in tick 4 that runs to
    // the table's end inside tick 7, a start at tick 10's start, a stop inside tick 11.
    let ev: [(usize, f32); 5] = [(100, 1.0), (230, 0.0), (300, 1.0), (640, 1.0), (730, 0.0)];
    let mut s37 = vec![37usize; 24];
    s37.push(TOTAL - 37 * 24);
    let splits: [&[usize]; 3] = [&[64; 14], &s37, &[1, 63, 100, 28, 5, 699]];
    use inkwell::targets::{CodeModel, RelocMode, Target, TargetMachine};
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    crate::init_all_targets();
    let triple = TargetMachine::get_default_triple();
    let tm = Target::from_triple(&triple)
        .unwrap()
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            inkwell::OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::JITDefault,
        )
        .unwrap();
    // Unoptimised, and through the -O2 mid-end, which moves state across the staged writes on their alias scope.
    for (mode, o2) in [
        (CompatMode::Libpd, false),
        (CompatMode::Pdlang, false),
        (CompatMode::Libpd, true),
        (CompatMode::Pdlang, true),
    ] {
        for idx in [0usize, 27, 63, 64, 130, 199] {
            let c = inkwell::context::Context::create();
            let m = pdlang_control::control::with_host_receives(
                Some(vec!["rec".into(), "stp".into()]),
                || {
                    super::noalias_tests::ctx_module(
                        &c,
                        &host_patch(idx),
                        mode,
                        crate::lower::delay::DEFAULT_MAX_SR,
                    )
                },
            );
            m.verify().expect("verifies");
            if o2 {
                m.set_triple(&triple);
                m.set_data_layout(&tm.get_target_data().get_data_layout());
                crate::midend::run(&m, &tm, 2).expect("O2");
            }
            let ee = m
                .create_jit_execution_engine(inkwell::OptimizationLevel::None)
                .expect("jit");
            let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
            let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
            let pr = PlanarProc::get(&ee).expect("pdlang_process");
            let send = HostSend::get(&ee).expect("pdlang_send");
            let sz = unsafe { size.call() } as usize;
            for split in splits {
                assert_eq!(split.iter().sum::<usize>(), TOTAL);
                let mut st = vec![0u128; sz / 16 + 1];
                let cp = st.as_mut_ptr() as *mut u8;
                unsafe { init.call(cp, 48000.0) };
                let (mut l, mut r) = (Vec::new(), Vec::new());
                let mut now = 0usize;
                let mut landed = Vec::new();
                for &k in split {
                    // Every event due inside this call, sent before it: in pdlang mode with its delay from the call's
                    // start, in libpd mode with none (as a libpd host sends, between calls).
                    for (at, v) in ev.iter().filter(|(at, _)| *at >= now && *at < now + k) {
                        let at = if mode == CompatMode::Pdlang { *at } else { now };
                        let ms = (at - now) as f64 * 1000.0 / 48000.0;
                        let rx = if *v == 1.0 { "rec" } else { "stp" };
                        let rc = unsafe { send.send_name(cp, rx, ms, &[]) };
                        assert_eq!(rc, 1, "pdlang_send: queued");
                        landed.push((host_lands(mode, now, at), *v));
                    }
                    let mut o = vec![0f32; 2 * k];
                    unsafe { pr.call(cp, o.as_mut_ptr(), k as i32) };
                    l.extend_from_slice(&o[..k]);
                    r.extend_from_slice(&o[k..]);
                    now += k;
                }
                let want = host_model(&r, &landed, idx);
                let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
                let first = (0..TOTAL).find(|&s| l[s].to_bits() != want[s].to_bits());
                assert_eq!(
                    bits(&l),
                    bits(&want),
                    "{:?} -O2 {} idx {} split {:?}: first difference at {:?}, landed {:?}",
                    mode,
                    o2,
                    idx,
                    split,
                    first,
                    landed
                );
            }
        }
    }
}
