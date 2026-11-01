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

    fn reference(pd: &str, sr: f64, total: u64) -> Vec<(u32, String, String)> {
        let q = crate::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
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
                        crate::control::TVal::Bang => "bang".to_string(),
                        crate::control::TVal::F(f) => format!("{:?}", f),
                        crate::control::TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, l, a.join(" "))
            })
            .collect()
    }

    fn read(p: &str) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    const HV: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control";

    /// The JIT equals the reference (every f32 bit, `{:?}`) for test-metro / test-line /
    /// the long-render probe q5, block partitions 1024 and 1,7,64,480,13, at 48 and
    /// 44.1 kHz; the horizon bounds the trace.
    #[test]
    fn jit_equals_reference_across_partitions_and_rates() {
        let q5 = format!(
            "{}/../harness/evidence/ctlqueue-cycle46/probes/q5_free_metros_counter_line.pd",
            env!("CARGO_MANIFEST_DIR")
        );
        for (pd, total) in [
            (read(&format!("{}/test-metro.pd", HV)), 100 * 1024usize),
            (read(&format!("{}/test-line.pd", HV)), 2 * 1024),
            (read(&q5), 50 * 1024),
        ] {
            for sr in [48000.0, 44100.0] {
                let want = reference(&pd, sr, total as u64);
                assert!(!want.is_empty());
                assert_eq!(run(&pd, sr, total, &[1024]), want);
                assert_eq!(run(&pd, sr, total, &[1, 7, 64, 480, 13]), want);
            }
        }
        let m = read(&format!("{}/test-metro.pd", HV));
        assert!(
            run(&m, 48000.0, 0, &[1]).is_empty(),
            "no process call, no print"
        );
        assert_eq!(run(&m, 48000.0, 4800, &[64]).len(), 1);
        assert_eq!(run(&m, 48000.0, 4801, &[64]).len(), 2);
    }

    /// Cycle 60 (B69): the run-time binops / unops this cycle adds (mod % div << >> & | && || atan2, abs sin exp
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
                "{}/../harness/evidence/queueops-cycle60/probes/{}.pd",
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
