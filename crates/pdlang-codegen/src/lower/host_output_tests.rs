use super::*;
use std::cell::RefCell;

thread_local! {
    static SEEN: RefCell<Vec<(u32, u32, Vec<f32>)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn send_hook(_c: *mut u8, hash: u32, ts: u32, f: *const f32, n: i32) {
    let v = unsafe { std::slice::from_raw_parts(f, n as usize) }.to_vec();
    SEEN.with(|s| s.borrow_mut().push((ts, hash, v)));
}

type Ev = pdlang_control::control::HostEvent;

fn events(text: &str) -> Vec<Ev> {
    let mut v = Vec::new();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        match t.first() {
            Some(&"send") => v.push(Ok((
                u32::from_str_radix(t[1], 16).unwrap(),
                t[2].parse().unwrap(),
                t[3..]
                    .iter()
                    .map(|x| if *x == "?" { 0.0 } else { x.parse().unwrap() })
                    .collect(),
            ))),
            Some(&"process") => v.push(Err(t[1].parse().unwrap())),
            _ => {}
        }
    }
    v
}

/// JIT run of a print-less MIDI output patch, `process n` split into `parts`.
fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> Vec<(u32, u32, Vec<f32>)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch(pd).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m
        .get_function("pdlang_host_send")
        .expect("send hook import");
    ee.add_global_mapping(&f, send_hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.ok();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 4096];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut k = 0usize;
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                if let Some(s) = &send {
                    unsafe { s.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) };
                }
            }
            Err(n) => {
                let mut left = *n;
                while left > 0 {
                    let c = parts[k % parts.len()].min(left);
                    k += 1;
                    unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                    left -= c;
                }
            }
        }
    }
    SEEN.with(|s| s.borrow().clone())
}

fn reference(pd: &str, ev: &[Ev]) -> Vec<(u32, u32, Vec<f32>)> {
    let q = pdlang_control::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    q.run_host(48000.0, ev)
        .0
        .into_iter()
        .map(|(ts, l, v)| {
            let h = l
                .strip_prefix(pdlang_control::control::HOST_SEND_LABEL)
                .expect("only host sends");
            let f = v
                .iter()
                .map(|x| match x {
                    pdlang_control::control::TVal::F(f) => *f,
                    _ => panic!("float atoms only"),
                })
                .collect();
            (ts, u32::from_str_radix(h, 16).unwrap(), f)
        })
        .collect()
}

const MIDI_OUT: &str =
    "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/midi_out";

/// Every non-skipped test_midi_out vector + probes p55a / p55b: the JIT's host output calls
/// (ts, hash, floats) equal the reference, for block partitions 1024 and 1,7,64,480,13.
#[test]
fn jit_equals_reference_host_output() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let tm = std::fs::read_to_string(format!("{}/harness/midi_test_events.txt", root)).unwrap();
    let mut cases: Vec<(String, String)> = std::fs::read_dir(MIDI_OUT)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|x| x == "pd").unwrap_or(false))
        .filter(|p| p.file_stem().unwrap() != "test-midiout")
        .map(|p| (std::fs::read_to_string(&p).unwrap(), tm.clone()))
        .collect();
    assert_eq!(cases.len(), 13);
    for p in ["p55a_two_outs_one_instant", "p55b_noteout_from_del"] {
        let b = format!("{}/harness/testdata/midiout-cycle55/probes/{}", root, p);
        cases.push((
            std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
            std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
        ));
    }
    for (pd, evs) in &cases {
        let ev = events(evs);
        let want = reference(pd, &ev);
        assert!(!want.is_empty());
        assert_eq!(jit(pd, &ev, &[1024]), want);
        assert_eq!(jit(pd, &ev, &[1, 7, 64, 480, 13]), want);
    }
}

/// The import exists ONLY in a module whose patch sends to a MIDI output name; a MIDI-input-only
/// module (cycle 54) and a print / metro module do not declare it.
#[test]
fn host_send_import_only_when_needed() {
    let ctx = Context::create();
    let build = |pd: &str| {
        build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
            .unwrap()
    };
    let m = build(&std::fs::read_to_string(format!("{}/test-noteout.pd", MIDI_OUT)).unwrap());
    assert!(m.get_function("pdlang_host_send").is_some());
    assert!(m.get_function("pdlang_host_print").is_none());
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
    assert!(m.get_function("pdlang_host_send").is_none());
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n");
    assert!(m.get_function("pdlang_host_send").is_none());
    // a MIDI-output-only patch has no host receiver, so no pdlang_send_message either
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 5;\n#X obj 0 60 pgmout;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    assert!(m.get_function("pdlang_host_send").is_some());
    assert!(m.get_function("pdlang_send_message").is_none());
}

/// Cycle 89 (w2-midiout, B99 (a) + (c); quotes 35ea9b65:harness/evidence/midiout-cycle89/hvcc_quotes89.txt MO02 MO05 MO10): the
/// JIT's host output calls of `midiout` (the data message as it arrives: a float, a list of 3 bytes, a bang = no floats; the
/// port at init and on its inlet; a MIDI thru) and of a USER send of a LONGER list equal the reference machine's, for block
/// partitions 1024 and 1,7,64,480,13; and the calls themselves are the ones the rule names.
#[test]
fn jit_equals_reference_midiout_and_user_sends() {
    let h_data = 0x6511_DE55u32;
    let h_port = 0x1657_07E4u32;
    let h_note = 0x0D1D_4AC2u32;
    let midiin = "149631be";
    let cases: Vec<(&str, String, String)> = vec![
        (
            "a list of 3 bytes, a float and a bang into the data inlet, a port 2 at init",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 midiout 2;\n#X obj 0 30 loadbang;\n#X msg 0 60 144 60 100;\n#X msg 60 60 7;\n#X msg 100 60 bang;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 0 0;\n#X connect 3 0 0 0;\n#X connect 4 0 0 0;\n".into(),
            "process 1024\n".into(),
        ),
        (
            "host MIDI thru, two bytes at two timestamps",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X connect 0 0 1 0;\n".into(),
            format!("send {m} 0 144 0\nsend {m} 10 128 0\nprocess 1024\n", m = midiin),
        ),
        (
            "the port inlet after a byte",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X obj 90 0 ctlin;\n#X connect 0 0 1 0;\n#X connect 2 0 1 1;\n".into(),
            format!(
                "send {m} 0 144 0\nsend 41be0f9c 2 5 7 0\nsend {m} 4 60 0\nprocess 1024\n",
                m = midiin
            ),
        ),
        (
            "a user noteout send of a 4-float list",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 60 100 3 9;\n#X obj 0 60 s __hv_noteout @hv_param;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n".into(),
            "process 1024\n".into(),
        ),
    ];
    for (what, pd, evs) in &cases {
        let ev = events(evs);
        let want = reference(pd, &ev);
        assert!(!want.is_empty(), "{}", what);
        assert_eq!(jit(pd, &ev, &[1024]), want, "{}", what);
        assert_eq!(jit(pd, &ev, &[1, 7, 64, 480, 13]), want, "{}", what);
    }
    // The first case, call by call (the order among the init-instant calls is hvcc's init order, not pinned here).
    let (_, pd, evs) = &cases[0];
    let got = jit(pd, &events(evs), &[1024]);
    let data: Vec<&Vec<f32>> = got.iter().filter(|c| c.1 == h_data).map(|c| &c.2).collect();
    assert_eq!(
        data,
        [&vec![144.0, 60.0, 100.0], &vec![7.0], &Vec::<f32>::new()]
    );
    let port: Vec<&Vec<f32>> = got.iter().filter(|c| c.1 == h_port).map(|c| &c.2).collect();
    assert_eq!(port, [&vec![2.0]]);
    // The last case: the whole 4-float list reaches the host (the test hook reads the first 3).
    let (_, pd, evs) = &cases[3];
    let got = jit(pd, &events(evs), &[1024]);
    assert_eq!(got, [(0, h_note, vec![60.0, 100.0, 3.0, 9.0])]);
}

/// Cycle 89: the import exists in a module with `midiout` and in one with only a USER `s __hv_<x>out @hv_param`; a user
/// `s __hv_midiout @hv_param` is no host parameter (no descriptor), as hvcc filters it from its out parameters (MO15).
#[test]
fn host_send_import_for_midiout_and_user_sends() {
    let ctx = Context::create();
    let build = |pd: &str| {
        build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
            .unwrap()
    };
    // the descriptor holds the `midiin` receiver's "receive in" entry only (the `midiout` send is none)
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X connect 0 0 1 0;\n");
    assert!(m.get_function("pdlang_host_send").is_some());
    assert!(m.get_function("pdlang_param_info").is_some());
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 144;\n#X obj 0 60 s __hv_midiout @hv_param;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    assert!(m.get_function("pdlang_host_send").is_some());
    assert!(m.get_function("pdlang_param_info").is_none());
    // a plain (non-extern) send to the same name is no host call.
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 144;\n#X obj 0 60 s __hv_midiout;\n#X obj 90 60 r __hv_midiout;\n#X obj 90 90 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n");
    assert!(m.get_function("pdlang_host_send").is_none());
}
