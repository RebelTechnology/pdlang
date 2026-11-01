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

    type Ev = crate::control::HostEvent;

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

    /// JIT run: a `process n` is split into `parts` block sizes; returns (prints, send results).
    fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> (Vec<(u32, String, String)>, Vec<i32>) {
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
        let f = m.get_function("pdlang_host_print").expect("print hook");
        ee.add_global_mapping(&f, hook as *const () as usize);
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.expect("exported");
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 4096];
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, 48000.0) };
        let mut rcs = Vec::new();
        let mut k = 0usize;
        for e in ev {
            match e {
                Ok((h, ms, f)) => {
                    rcs.push(unsafe { send.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) })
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
        (SEEN.with(|s| s.borrow().clone()), rcs)
    }

    fn reference(pd: &str, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
        let q = crate::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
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
                        crate::control::TVal::Bang => "bang".to_string(),
                        crate::control::TVal::F(f) => format!("{:?}", f),
                        crate::control::TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, l, a.join(" "))
            })
            .collect();
        (p, rc)
    }

    const MIDI: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/midi";

    /// Every test_midi vector + probes p54a-d: the JIT (prints AND send results) equals the
    /// reference, for block partitions 1024 and 1,7,64,480,13; the result codes 1 / 0 / full.
    #[test]
    fn jit_equals_reference_host_input() {
        let root = env!("CARGO_MANIFEST_DIR");
        let tm =
            std::fs::read_to_string(format!("{}/../harness/midi_test_events.txt", root)).unwrap();
        let mut cases: Vec<(String, String)> = std::fs::read_dir(MIDI)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().map(|x| x == "pd").unwrap_or(false))
            .map(|p| (std::fs::read_to_string(&p).unwrap(), tm.clone()))
            .collect();
        assert_eq!(cases.len(), 14);
        for p in [
            "p54a_two_notein",
            "p54b_chan_filter_chain",
            "p54c_host_vs_del",
            "p54d_touch_int",
        ] {
            let b = format!("{}/../harness/evidence/midiin-cycle54/probes/{}", root, p);
            cases.push((
                std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
                std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
            ));
        }
        for (pd, evs) in &cases {
            let mut ev = events(evs);
            // result codes: an unknown hash (1), 5 floats (0)
            ev.insert(0, Ok((0x0BAD_F00D, 0.0, vec![1.0])));
            ev.insert(0, Ok((0x67E3_7CA3, 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])));
            ev.push(Err(64));
            let want = reference(pd, &ev);
            assert_eq!(jit(pd, &ev, &[1024]), want);
            assert_eq!(jit(pd, &ev, &[1, 7, 64, 480, 13]), want);
        }
        // more than HOST_NODES pending: the 257th send returns 0, in IR as in the reference
        let pd = std::fs::read_to_string(format!("{}/test-touchin.pd", MIDI)).unwrap();
        let mut ev: Vec<Ev> = (0..crate::control::HOST_NODES + 1)
            .map(|i| Ok((0x5539_25BD, 0.0, vec![i as f32, 0.0])))
            .collect();
        ev.push(Err(2));
        let (p, rc) = jit(&pd, &ev, &[1024]);
        assert_eq!((p.clone(), rc.clone()), reference(&pd, &ev));
        assert_eq!(rc.iter().filter(|r| **r == 0).count(), 1);
        assert_eq!(p.len(), crate::control::HOST_NODES as usize); // one `pack` print per message
    }

    /// The entry point exists ONLY in a patch with a host receiver.
    #[test]
    fn send_entry_only_with_host_receivers() {
        let ctx = Context::create();
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n";
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
                .unwrap();
        assert!(m.get_function("pdlang_send_message").is_none());
        assert!(m.get_function("pdlang_q_send").is_none());
    }
