//! Cycle 184 (w1-ctltestmove, M8 B-OP8, O23 step-2 prerequisite): the control-layer tests that lower a patch through
//! `crate::lower` (and JIT it with inkwell), moved here from `src/control/*_tests.rs` verbatim, one sub-module per
//! source file with the helpers they call. The control layer's test code now names neither `lower` nor `inkwell`, so
//! `control` can become its own crate (`lower` depends on `control`, never the reverse); these tests need the whole
//! graph, so they live in the root crate. The control-plane-only tests stay beside the code in `src/control/`.

/// Cycle 163 (w1-arrq, D5 / B-OP10 step 3): `array quantile` / `array random` over a table, the reference machine
/// against the JIT of the ctx module (the scalar models and the libpd traces stay in `src/control/arrq_cycle163_tests.rs`).
mod arrq_cycle163 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";
    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&desugar_gui(p))
    }

    fn queue(p: &Patch) -> QueuePlan {
        build(p)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples (48 kHz, host blocks of 64).
    fn jit(p: &Patch, n: usize) -> Vec<f32> {
        use inkwell::context::Context;
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m =
            crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 64];
        let mut l = Vec::with_capacity(n);
        unsafe { init.call(cp, 48000.0) };
        while l.len() < n {
            unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// The reference machine's per-sample value of the cell the `sig~` at `node` reads.
    fn ref_sig(p: &Patch, node: usize, n: usize) -> Vec<f32> {
        let q = queue(p);
        let c = q
            .sig_cells
            .iter()
            .find(|(m, _)| *m == node)
            .map(|(_, c)| *c)
            .expect("a queue-driven sig~");
        q.run_cell(48000.0, n as u64, c).0
    }

    const TA: [f32; 10] = [1.0, 0.0, -2.0, 3.0, 0.5, 0.0, 4.0, -1.0, 2.0, 1.0];

    fn arr(name: &str, d: &[f32]) -> String {
        let v: Vec<String> = d.iter().map(|x| format!("{}", x)).collect();
        format!(
            "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {name} {n} float 1;\n#A 0 {v};\n\
         #X coords 0 1 {n} -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
            n = d.len(),
            v = v.join(" ")
        )
    }

    /// DoD 1-2: a metro-driven f (below 0, 0, inside, about 1, above) into a quantile over a read-only table: the
    /// reference machine and the JIT both hold [`pd_array_quantile`]'s index after every tick.
    #[test]
    fn a_run_time_quantile_in_the_reference_machine_and_the_jit() {
        let body = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 % 16;\n\
         #X obj 0 0 / 10;\n#X obj 0 0 - 0.2;\n#X obj 0 0 array quantile ta;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n",
            arr("ta", &TA)
        );
        for mode in PD_MODES {
            let p = pt(&body, mode);
            let n = 480 * 18 + 1;
            let r = ref_sig(&p, 9, n);
            let j = jit(&p, n);
            for c in 0..18u32 {
                let s = (c * 480) as usize + 240;
                let f = (c % 16) as f32 / 10.0 - 0.2;
                let want = pd_array_quantile(&TA, 0, 10, f);
                assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
                assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
            }
        }
    }

    /// DoD 1-2: `array random` over a table a control `tabwrite` writes, with a float (the onset) into its left inlet
    /// and a count into inlet 1, in the reference machine and the JIT: each tick the state steps once and the walk reads
    /// the cells as written.
    #[test]
    fn a_random_over_a_written_table_in_the_reference_machine_and_the_jit() {
        // c: `t f f f f`: the write index (c % 6), the written value (c % 4 - 1), the count (c % 5 + 1), the onset
        // (c % 7 - 2) into `array random tw` (node 15) -> sig~ (16) -> dac~.
        let body = format!(
            "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f f f;\n\
         #X obj 0 0 % 6;\n#X obj 0 0 % 4;\n#X obj 0 0 - 1;\n#X obj 0 0 tabwrite tw;\n#X obj 0 0 % 5;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 % 7;\n#X obj 0 0 - 2;\n#X obj 0 0 print x;\n#X obj 0 0 array random tw;\n\
         #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 3 6 0;\n#X connect 6 0 9 1;\n#X connect 5 2 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
         #X connect 5 1 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 15 1;\n#X connect 5 0 12 0;\n\
         #X connect 12 0 13 0;\n#X connect 13 0 15 0;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n",
            arr("tw", &[1.0, 0.5, 2.0, 0.0, 3.0, 1.0])
        );
        for mode in PD_MODES {
            let p = pt(&body, mode);
            let n = 480 * 16 + 1;
            let r = ref_sig(&p, 16, n);
            let j = jit(&p, n);
            let mut d = [1.0f32, 0.5, 2.0, 0.0, 3.0, 1.0];
            let mut st = pd_array_random_init_state(0);
            for c in 0..16u32 {
                d[(c % 6) as usize] = (c % 4) as f32 - 1.0;
                let (o, k) = pd_array_range(6, (c % 7) as f32 - 2.0, (c % 5 + 1) as f32);
                let (s2, f) = pd_array_random_step(st);
                st = s2;
                let want = pd_array_quantile(&d, o, k, f);
                let s = (c * 480) as usize + 240;
                assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
                assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
            }
        }
    }
}

/// Cycle 162 (w1-ctltr4, D5 / B88): the control `tabread4`, the reference machine against the JIT of the ctx module
/// (the scalar model, the clamps and the hvcc refusal stay in `src/control/ctltr4_cycle162_tests.rs`).
mod ctltr4_cycle162 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";
    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&desugar_gui(p))
    }

    fn queue(p: &Patch) -> QueuePlan {
        build(p)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples (48 kHz, host blocks of 64).
    fn jit(p: &Patch, n: usize) -> Vec<f32> {
        use inkwell::context::Context;
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m =
            crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 64];
        let mut l = Vec::with_capacity(n);
        unsafe { init.call(cp, 48000.0) };
        while l.len() < n {
            unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// The reference machine's per-sample value of the cell the `sig~` at `node` reads.
    fn ref_sig(p: &Patch, node: usize, n: usize) -> Vec<f32> {
        let q = queue(p);
        let c = q
            .sig_cells
            .iter()
            .find(|(m, _)| *m == node)
            .map(|(_, c)| *c)
            .expect("a queue-driven sig~");
        q.run_cell(48000.0, n as u64, c).0
    }

    const T8: [f32; 8] = [0.5, -0.25, 1.75, 3.1, -2.2, 0.9, 4.25, -1.1];

    /// A metro counter `c` (10 ms) -> `% M` -> `* K` -> `- O` -> `tabread4 tt` (node 8) -> `sig~` (node 9) -> dac~; with
    /// `write`, the counter first writes `c * 0.75 - 1.5` at point `c % 8` (`tabwrite tt`, node 14).
    fn metro_r4(table: &str, write: bool, m: f32, k: f32, o: f32) -> String {
        let w = if write {
            "#X obj 0 0 % 8;\n#X obj 0 0 * 0.75;\n#X obj 0 0 - 1.5;\n#X obj 0 0 tabwrite tt;\n\
         #X connect 4 2 11 0;\n#X connect 11 0 14 1;\n#X connect 4 1 12 0;\n#X connect 12 0 13 0;\n\
         #X connect 13 0 14 0;\n"
        } else {
            ""
        };
        format!(
            "{table}\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 t f f f;\n\
         #X obj 0 0 % {m};\n#X obj 0 0 * {k};\n#X obj 0 0 - {o};\n#X obj 0 0 tabread4 tt;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n{w}#X obj 0 0 + 1;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n\
         #X connect 3 0 {pl} 0;\n#X connect {pl} 0 3 1;\n",
            pl = if write { 15 } else { 11 }
        )
    }

    const ARR8: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tt 8 float 1;\n\
                    #A 0 0.5 -0.25 1.75 3.1 -2.2 0.9 4.25 -1.1;\n#X coords 0 1 8 -1 200 140 1 0 0;\n\
                    #X restore 0 0 graph;";

    /// The counter's index at tick `c`, as the patch's f32 binops compute it.
    fn idx(c: u32, m: f32, k: f32, o: f32) -> f32 {
        (c as f32 % m) * k - o
    }

    /// DoD 1-2: a read-only table at a run-time index: the reference machine and the JIT both hold Pd's value
    /// ([`pd_tabread4`]) after every metro tick, indices below 1, inside and past `n - 2`.
    #[test]
    fn a_read_only_table_at_a_run_time_index() {
        let (m, k, o) = (23.0, 0.37, 1.3);
        for mode in PD_MODES {
            let p = pt(&metro_r4(ARR8, false, m, k, o), mode);
            let n = 480 * 22 + 1;
            let r = ref_sig(&p, 9, n);
            let j = jit(&p, n);
            for c in 0..22u32 {
                let s = (c * 480) as usize + 240;
                let want = pd_tabread4(&T8, idx(c, m, k, o));
                assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
                assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
            }
        }
    }

    /// DoD 1-2: a table a control `tabwrite` writes at run time (its queue cells): after each write the reader sees the
    /// new points, in the reference machine and the JIT.
    #[test]
    fn a_written_table_at_a_run_time_index() {
        let (m, k, o) = (17.0, 0.43, 0.7);
        for mode in PD_MODES {
            let p = pt(&metro_r4(ARR8, true, m, k, o), mode);
            let n = 480 * 20 + 1;
            let r = ref_sig(&p, 9, n);
            let j = jit(&p, n);
            let mut d = T8;
            for c in 0..20u32 {
                // `t f f f`: the right outlet first (the index), then the value, then the reader.
                d[(c % 8) as usize] = c as f32 * 0.75 - 1.5;
                let s = (c * 480) as usize + 240;
                let want = pd_tabread4(&d, idx(c, m, k, o));
                assert_eq!(r[s].to_bits(), want.to_bits(), "{mode:?} ref tick {c}");
                assert_eq!(j[s].to_bits(), want.to_bits(), "{mode:?} jit tick {c}");
            }
        }
    }

    /// DoD 2: a table under 4 points outputs 0, read-only or written; a reader of a 3-point `table` builds.
    #[test]
    fn a_table_under_four_points_outputs_zero() {
        let t3 = "#X obj 0 0 table tt 3;";
        for mode in PD_MODES {
            for write in [false, true] {
                let p = pt(&metro_r4(t3, write, 5.0, 0.7, 0.2), mode);
                let j = jit(&p, 480 * 6);
                assert!(j.iter().all(|v| v.to_bits() == 0), "{mode:?} write={write}");
            }
        }
    }
}

/// Cycle 158 (w1-mtab, D5 / B-OP10 step 3 second half, B88): the run-time table written by a metro, the reference
/// machine against the JIT of the ctx module (the rest stays in `src/control/mtab_cycle158_tests.rs`).
mod mtab_cycle158 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";
    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&desugar_gui(p))
    }

    fn queue(p: &Patch) -> QueuePlan {
        build(p)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// The values the queue plan prints on its reference machine (48 kHz, `samples`), as `label: atoms`.
    fn qprints(p: &Patch, samples: u64) -> Vec<String> {
        queue(p)
            .run(48000.0, samples)
            .into_iter()
            .map(|(_, label, atoms)| {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        TVal::F(f) => format!("{}", f),
                        a => format!("{:?}", a),
                    })
                    .collect();
                format!("{}: {}", label, v.join(" "))
            })
            .collect()
    }

    /// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples (48 kHz, host blocks of 64).
    fn jit(p: &Patch, n: usize) -> Vec<f32> {
        use inkwell::context::Context;
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m =
            crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 64];
        let mut l = Vec::with_capacity(n);
        unsafe { init.call(cp, 48000.0) };
        while l.len() < n {
            unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// The reference machine's per-sample value of the cell the `sig~` at `node` reads.
    fn ref_sig(p: &Patch, node: usize, n: usize) -> Vec<f32> {
        let q = queue(p);
        let c = q
            .sig_cells
            .iter()
            .find(|(m, _)| *m == node)
            .map(|(_, c)| *c)
            .expect("a queue-driven sig~");
        q.run_cell(48000.0, n as u64, c).0
    }

    /// A metro counter `c` (10 ms): `tabwrite tt` stores `2 c` at point `c` (index inlet first), then `tabread tt` reads
    /// point `c - 1`, into `print rd` and `sig~` (node 12) -> `dac~`. `TABLE` declares `tt` (node 0).
    fn metro_rw(table: &str) -> String {
        format!(
            "{}\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f f;\n\
         #X obj 0 0 * 2;\n#X obj 0 0 tabwrite tt;\n#X obj 0 0 - 1;\n#X obj 0 0 tabread tt;\n#X obj 0 0 print rd;\n\
         #X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
         #X connect 5 2 7 1;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n#X connect 5 0 8 0;\n#X connect 8 0 9 0;\n\
         #X connect 9 0 10 0;\n#X connect 9 0 12 0;\n#X connect 12 0 13 0;\n",
            table
        )
    }

    #[test]
    fn a_metro_writes_then_tabread_reads_at_run_time() {
        // 4 points: c = 0..5 at 0, 10, .., 50 ms; the index clamps to 0 .. 3 on both sides (c = 4, 5 write point 3).
        let want = ["rd: 0", "rd: 0", "rd: 2", "rd: 4", "rd: 8", "rd: 10"];
        for m in PD_MODES {
            let p = pt(&metro_rw("#X obj 0 0 table tt 4;"), m);
            assert_eq!(qprints(&p, 2880), want, "{:?}", m);
            let q = queue(&p);
            assert_eq!(q.mtabs.len(), 1, "{:?}", m);
            assert_eq!((q.mtabs[0].0.as_str(), q.mtabs[0].2), ("tt", 4), "{:?}", m);
            // The JIT equals the reference machine sample for sample (one sample of delay: dac~ after sig~).
            let r = ref_sig(&p, 12, 2880);
            // The JIT has no host print hook (`pdlang_host_print`): the same patch with `print rd` as a `t f`.
            let pj = pt(
                &metro_rw("#X obj 0 0 table tt 4;").replace("print rd", "t f"),
                m,
            );
            let j = jit(&pj, 2880);
            assert_eq!(&j[..], &r[..], "{:?}", m);
            assert_eq!(j[2879], 10.0, "{:?}", m);
        }
    }
}

/// Cycle 159 (w1-mtabrange, D5 / B-OP10 step 3 second half part 2, B88): `array sum` / `get` / `max` / `min` over a
/// table a metro writes, reference machine == JIT sample for sample (the rest stays in
/// `src/control/mtabrange_cycle159_tests.rs`).
mod mtabrange_cycle159 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";
    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&desugar_gui(p))
    }

    fn queue(p: &Patch) -> QueuePlan {
        build(p)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// The values the queue plan prints on its reference machine (48 kHz, `samples`), as `label: atoms`.
    fn qprints(p: &Patch, samples: u64) -> Vec<String> {
        queue(p)
            .run(48000.0, samples)
            .into_iter()
            .map(|(_, label, atoms)| {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        TVal::F(f) => format!("{}", f),
                        a => format!("{:?}", a),
                    })
                    .collect();
                format!("{}: {}", label, v.join(" "))
            })
            .collect()
    }

    /// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples (48 kHz, host blocks of 64).
    fn jit(p: &Patch, n: usize) -> Vec<f32> {
        use inkwell::context::Context;
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m =
            crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 64];
        let mut l = Vec::with_capacity(n);
        unsafe { init.call(cp, 48000.0) };
        while l.len() < n {
            unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// The reference machine's per-sample value of the cell the `sig~` at `node` reads.
    fn ref_sig(p: &Patch, node: usize, n: usize) -> Vec<f32> {
        let q = queue(p);
        let c = q
            .sig_cells
            .iter()
            .find(|(m, _)| *m == node)
            .map(|(_, c)| *c)
            .expect("a queue-driven sig~");
        q.run_cell(48000.0, n as u64, c).0
    }

    /// `body` with every `print` box replaced by `t f` (the JIT has no host print hook, `pdlang_host_print`) and the
    /// `sig~` at `sig` fed from `src` outlet `outlet` (the line `#X connect SRC OUTLET SIG 0;` replaces the first one into
    /// it).
    fn jit_variant(body: &str, sig: usize, src: usize, outlet: usize) -> String {
        let mut lines: Vec<String> = Vec::new();
        let mut done = false;
        let tail = format!(" {} 0;", sig);
        for l in body.lines() {
            if !done && l.starts_with("#X connect ") && l.ends_with(&tail) {
                lines.push(format!("#X connect {} {} {} 0;", src, outlet, sig));
                done = true;
            } else if l.starts_with("#X obj 0 0 print ") {
                lines.push("#X obj 0 0 t f;".to_string());
            } else {
                lines.push(l.to_string());
            }
        }
        assert!(done, "no connection into the sig~");
        lines.join("\n") + "\n"
    }

    /// Reference == JIT sample for sample for each (src, outlet) feeding the `sig~` at `sig` (one sample of delay is on
    /// both sides: dac~ after sig~).
    fn jit_matches(body: &str, sig: usize, srcs: &[(usize, usize)], m: CompatMode, n: usize) {
        for (src, outlet) in srcs {
            let b = jit_variant(body, sig, *src, *outlet);
            let r = ref_sig(&pt(&b, m), sig, n);
            let j = jit(&pt(&b, m), n);
            let rb: Vec<u32> = r.iter().map(|v| v.to_bits()).collect();
            let jb: Vec<u32> = j.iter().map(|v| v.to_bits()).collect();
            assert_eq!(jb, rb, "{:?}: sig~ from node {} outlet {}", m, src, outlet);
            assert!(r.iter().any(|v| *v != 0.0), "{:?}: silent", m);
        }
    }

    /// A metro counter `c` (10 ms): `tabwrite tt` stores `-1.5 c + 4` at point `c mod 8` (index inlet first), then
    /// `array sum tt`, `array max tt 1 5` and `array min tt 2` run (right to left: min, max, sum). The sum feeds `sig~`
    /// (node 18) -> `dac~`.
    const METRO_RANGE: &str = "#X obj 0 0 table tt 8;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
    #X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n#X obj 0 0 mod 8;\n#X obj 0 0 * -1.5;\n#X obj 0 0 + 4;\n\
    #X obj 0 0 tabwrite tt;\n#X obj 0 0 t b b b;\n#X obj 0 0 array sum tt;\n#X obj 0 0 array max tt 1 5;\n\
    #X obj 0 0 array min tt 2;\n#X obj 0 0 print s;\n#X obj 0 0 print mx;\n#X obj 0 0 print mn;\n#X obj 0 0 r pin;\n\
    #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
    #X connect 5 2 6 0;\n#X connect 6 0 9 1;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
    #X connect 5 0 10 0;\n#X connect 10 2 11 0;\n#X connect 10 1 12 0;\n#X connect 10 0 13 0;\n\
    #X connect 11 0 14 0;\n#X connect 12 1 15 0;\n#X connect 12 0 15 0;\n#X connect 13 1 16 0;\n\
    #X connect 13 0 16 0;\n#X connect 11 0 18 0;\n#X connect 18 0 19 0;\n";

    #[test]
    fn sum_max_min_read_the_cells_a_metro_writes() {
        // The model: Pd's table after each tick, then libpd's sum and Pd's search (pd_array_sum / pd_array_extreme).
        let mut t = vec![0f32; 8];
        let mut want = Vec::new();
        for c in 0..20u32 {
            t[(c % 8) as usize] = c as f32 * -1.5 + 4.0;
            want.push(format!("s: {}", pd_array_sum(&t, 0, 8)));
            let (v, i) = pd_array_extreme(&t, 1, 5, true);
            want.push(format!("mx: {}", i));
            want.push(format!("mx: {}", v));
            let (v, i) = pd_array_extreme(&t, 2, 6, false);
            want.push(format!("mn: {}", i));
            want.push(format!("mn: {}", v));
        }
        for m in PD_MODES {
            let p = pt(METRO_RANGE, m);
            let got = qprints(&p, 9100);
            assert_eq!(got, want, "{:?}", m);
            let q = queue(&p);
            assert_eq!(q.mtabs.len(), 1, "{:?}", m);
            jit_matches(
                METRO_RANGE,
                18,
                &[(11, 0), (12, 0), (12, 1), (13, 0), (13, 1)],
                m,
                9600,
            );
        }
    }

    /// A metro counter `c`: `tabwrite tt` stores `0.75 c - 2` at point `c mod 12`; `c - 4` is the run-time onset of
    /// `array max tt 0 5` (inlet 0, a float) and the run-time count of `array sum tt 2` (inlet 1, then a bang).
    const RT_RANGE: &str = "#X obj 0 0 table tt 12;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
    #X obj 0 0 + 1;\n#X obj 0 0 t f f f;\n#X obj 0 0 mod 12;\n#X obj 0 0 * 0.75;\n#X obj 0 0 - 2;\n\
    #X obj 0 0 tabwrite tt;\n#X obj 0 0 - 4;\n#X obj 0 0 t b f f;\n#X obj 0 0 array max tt 0 5;\n\
    #X obj 0 0 array sum tt 2;\n#X obj 0 0 print mx;\n#X obj 0 0 print s;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n\
    #X obj 0 0 dac~;\n\
    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
    #X connect 5 2 6 0;\n#X connect 6 0 9 1;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
    #X connect 5 0 10 0;\n#X connect 10 0 11 0;\n#X connect 11 2 12 0;\n#X connect 11 1 13 1;\n\
    #X connect 11 0 13 0;\n#X connect 12 1 14 0;\n#X connect 12 0 14 0;\n#X connect 13 0 15 0;\n\
    #X connect 13 0 17 0;\n#X connect 17 0 18 0;\n";

    #[test]
    fn a_run_time_onset_and_count_follow_array_rangeop_getrange() {
        // c - 4 runs from -4 (a negative onset: 0; a negative count: the rest) past the end (onset 12: no point, index
        // -1, value -1e30; a count cut at the end).
        let mut t = vec![0f32; 12];
        let mut want = Vec::new();
        for c in 0..20u32 {
            t[(c % 12) as usize] = c as f32 * 0.75 - 2.0;
            let x = c as f32 - 4.0;
            let (o, k) = pd_array_range(12, x, 5.0);
            let (v, i) = pd_array_extreme(&t, o, k, true);
            want.push(format!("mx: {}", i));
            want.push(format!("mx: {}", v));
            let (o, k) = pd_array_range(12, 2.0, x);
            want.push(format!("s: {}", pd_array_sum(&t, o, k)));
        }
        for m in PD_MODES {
            let p = pt(RT_RANGE, m);
            assert_eq!(qprints(&p, 9100), want, "{:?}", m);
            jit_matches(RT_RANGE, 17, &[(13, 0), (12, 0), (12, 1)], m, 9600);
        }
    }

    /// `array set tt` at load writes `VALS`; a metro counter `c mod 17` is the run-time count of `array sum tt 0` (inlet
    /// 1, then a bang). The sum feeds `sig~` (node 12).
    fn order_patch(vals: &str) -> String {
        format!(
            "#X obj 0 0 table tt 16;\n#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 array set tt;\n\
         #X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 17;\n#X obj 0 0 t b f;\n\
         #X obj 0 0 array sum tt 0;\n#X obj 0 0 print s;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 5 1;\n#X connect 5 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 1 9 1;\n#X connect 8 0 9 0;\n\
         #X connect 9 0 10 0;\n#X connect 9 0 12 0;\n#X connect 12 0 13 0;\n",
            vals
        )
    }

    #[test]
    fn the_sum_keeps_libpds_vector_order() {
        // 2^60-sized points cancel in lane 0 (points 0 + 2), so lane 1 keeps the small points: k = 7 sums to 2.875, where
        // the sequential sum loses the 1 next to 2^60 (1.875). k <= 6 is in order from 0.0 (the small path).
        let vals = "1.15292e+18 1 -1.15292e+18 0.5 0.25 0.125 1 1.15292e+18 3 -1.15292e+18 5 7 0.0625 2 -4 0.5";
        let t: Vec<f32> = vals.split(' ').map(|s| s.parse::<f32>().unwrap()).collect();
        assert_eq!(pd_array_sum(&t, 0, 7), 2.875);
        let mut seq = 0f64;
        for v in &t[..7] {
            seq += *v as f64;
        }
        assert_eq!(seq as f32, 1.875, "the order changes the f32 result");
        let want: Vec<String> = (0..20usize)
            .map(|c| format!("s: {}", pd_array_sum(&t, 0, (c % 17).min(16))))
            .collect();
        for m in PD_MODES {
            let body = order_patch(vals);
            let got = qprints(&pt(&body, m), 9100);
            assert_eq!(got, want, "{:?}", m);
            assert_eq!(got[7], "s: 2.875", "{:?}", m);
            jit_matches(&body, 12, &[(9, 0)], m, 9600);
        }
    }

    /// A metro counter `c`: `tabwrite tt` stores `2 c` at point `c mod 6`, then `array get tt 1 3` lists points 1 .. 3
    /// (`unpack` -> `sig~` node 13).
    const GET: &str = "#X obj 0 0 table tt 6;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
    #X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n#X obj 0 0 mod 6;\n#X obj 0 0 * 2;\n#X obj 0 0 tabwrite tt;\n\
    #X obj 0 0 array get tt 1 3;\n#X obj 0 0 print g;\n#X obj 0 0 r pin;\n#X obj 0 0 unpack f f f;\n#X obj 0 0 sig~;\n\
    #X obj 0 0 dac~;\n\
    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n\
    #X connect 5 2 6 0;\n#X connect 6 0 8 1;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n#X connect 5 0 9 0;\n\
    #X connect 9 0 10 0;\n#X connect 9 0 12 0;\n#X connect 12 2 13 0;\n#X connect 13 0 14 0;\n";

    #[test]
    fn array_get_lists_the_current_points() {
        let mut t = [0f32; 6];
        let mut want = Vec::new();
        for c in 0..20u32 {
            t[(c % 6) as usize] = c as f32 * 2.0;
            want.push(format!("g: {} {} {}", t[1], t[2], t[3]));
        }
        for m in PD_MODES {
            assert_eq!(qprints(&pt(GET, m), 9100), want, "{:?}", m);
            jit_matches(GET, 13, &[(12, 0), (12, 1), (12, 2)], m, 9600);
        }
    }
}
