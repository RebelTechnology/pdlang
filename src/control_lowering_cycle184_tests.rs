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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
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

/// Cycle 134 (w1-pdfiltcoef): under `-fcompat=libpd` / `pdlang` a control float into an inlet of `rpole~` `rzero~`
/// `rzero_rev~` `cpole~` `czero~` `czero_rev~` sets Pd's scalar for that inlet (ignored while the inlet has a signal
/// connection), and a list into `biquad~`'s left inlet sets its coefficients as Pd's `sigbiquad_list` (an unstable pole
/// pair zeroes all five); Pd's `sigbiquad_perform` is the pd-mode kernel. hvcc mode is unchanged. Each pd-mode render is
/// checked bit for bit against an equivalent creation-arg patch (whose kernels match libpd, cycles 123 / 124) or a model of
/// Pd's kernel, on the static (loadbang-only) path and on the run-time queue path (a patch with a `[r]`). The renders vs
/// libpd are in `35ea9b65:harness/evidence/pdfiltcoef-cycle134/RESULTS.md`. Every test renders through the JIT, so the whole
/// file moved here from `src/control/pdfiltcoef_cycle134_tests.rs`.
mod pdfiltcoef_cycle134 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;
    use inkwell::context::Context;

    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
    const BS: usize = 64;
    const BLOCKS: usize = 20;

    fn pp(text: &str, compat: CompatMode) -> Patch {
        let mut p = crate::pdtree::load_patch_file("t.pd", text).expect("loads");
        p.compat = compat;
        p
    }

    /// `pdlang_render` of BLOCKS blocks of BS samples, JIT-executed, as (L, R) bits.
    fn render(p: &Patch) -> (Vec<u32>, Vec<u32>) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        let ctx = Context::create();
        let m = crate::lower::build_module_from_graph(&ctx, "m", p)
            .unwrap_or_else(|e| panic!("lowers: {}", e));
        m.verify().expect("verifies");
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit engine");
        type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
        let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
        let mut out = vec![f32::NAN; 2 * BS * BLOCKS];
        unsafe { f.call(out.as_mut_ptr(), 48000.0, BS as i32, BLOCKS as i32) };
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for b in 0..BLOCKS {
            l.extend(out[2 * b * BS..2 * b * BS + BS].iter().map(|x| x.to_bits()));
            r.extend(
                out[2 * b * BS + BS..2 * b * BS + 2 * BS]
                    .iter()
                    .map(|x| x.to_bits()),
            );
        }
        (l, r)
    }

    fn refusal(p: &Patch) -> String {
        let ctx = Context::create();
        let r = crate::lower::build_module_from_graph(&ctx, "m", p).map(|_| ());
        match r {
            Ok(()) => panic!("lowers, expected a refusal"),
            Err(e) => e,
        }
    }

    /// One filter fed by `phasor~ 200` on inlet 0 and by `[loadbang] -> [<val>(` on inlet `k` (plus, with `queue`, an
    /// `[r fc]` into the same message box, which puts the patch on the run-time queue path); both outlets (or outlet 0
    /// twice) to the dac~.
    fn ctl_patch(obj: &str, k: usize, val: &str, queue: bool) -> String {
        let outs = if obj.starts_with('c') { 1 } else { 0 };
        let mut s = format!(
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 {};\n#X obj 100 10 phasor~ 200;\n\
         #X obj 100 70 {};\n#X obj 100 120 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 {};\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 3 {} 4 1;\n",
            val, obj, k, outs
        );
        if queue {
            s.push_str("#X obj 200 10 r fc;\n#X connect 5 0 1 0;\n");
        }
        s
    }

    /// The same filter with its creation args and no control at all.
    fn arg_patch(obj: &str) -> String {
        let outs = if obj.starts_with('c') { 1 } else { 0 };
        format!(
            "#N canvas 0 0 450 300 10;\n#X obj 100 10 phasor~ 200;\n#X obj 100 70 {};\n#X obj 100 120 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 {} 2 1;\n",
            obj, outs
        )
    }

    #[test]
    fn pd_float_into_coefficient_inlet_is_the_scalar() {
        // (object with its args, inlet, the float, the creation-arg equivalent)
        let cases = [
            ("rpole~ 0.5", 1, "0.9", "rpole~ 0.9"),
            ("rzero~ 0.5", 1, "-0.7", "rzero~ -0.7"),
            ("rzero_rev~ 0.5", 1, "0.25", "rzero_rev~ 0.25"),
            ("cpole~ 0.5 0.3", 2, "0.8", "cpole~ 0.8 0.3"),
            ("cpole~ 0.5 0.3", 3, "-0.4", "cpole~ 0.5 -0.4"),
            ("czero~ 0.5 0.3", 2, "0.8", "czero~ 0.8 0.3"),
            ("czero~ 0.5 0.3", 3, "-0.4", "czero~ 0.5 -0.4"),
            ("czero_rev~ 0.5 0.3", 2, "0.8", "czero_rev~ 0.8 0.3"),
            ("czero_rev~ 0.5 0.3", 3, "-0.4", "czero_rev~ 0.5 -0.4"),
        ];
        for mode in PD_MODES {
            for (obj, k, val, eq) in cases {
                let want = render(&pp(&arg_patch(eq), mode));
                for queue in [false, true] {
                    let p = pp(&ctl_patch(obj, k, val, queue), mode);
                    let plan = ControlPlan::build(&drop_plain_inlet_messages(&p).0)
                        .expect("plans")
                        .expect("engaged");
                    assert_eq!(
                        plan.queue.is_some(),
                        queue,
                        "{:?} {} queue={}",
                        mode,
                        obj,
                        queue
                    );
                    assert_eq!(
                        render(&p),
                        want,
                        "{:?} {} inlet {} queue={}",
                        mode,
                        obj,
                        k,
                        queue
                    );
                }
            }
        }
    }

    #[test]
    fn pd_float_into_inlet0_without_signal_is_the_input_scalar() {
        // rpole~ 0.5 with no signal on inlet 0 and `0.25` into it == `sig~ 0.25` into it.
        let ctl = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.25;\n#X obj 100 70 rpole~ 0.5;\n\
               #X obj 100 120 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        let sig = "#N canvas 0 0 450 300 10;\n#X obj 100 10 sig~ 0.25;\n#X obj 100 70 rpole~ 0.5;\n#X obj 100 120 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
        for mode in PD_MODES {
            let (l, _) = render(&pp(ctl, mode));
            assert_eq!(render(&pp(ctl, mode)), render(&pp(sig, mode)), "{:?}", mode);
            assert_ne!(
                l[BS * 4],
                0,
                "{:?}: the input scalar reaches the filter",
                mode
            );
        }
    }

    #[test]
    fn pd_float_into_signal_connected_inlet_is_ignored() {
        // Pd ignores the float while a signal is connected (probes s2 / s3): the same render as without the control edge.
        let base = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.2;\n#X obj 100 10 phasor~ 200;\n\
                #X obj 100 70 rpole~ 0.5;\n#X obj 150 40 sig~ 0.7;\n#X obj 100 120 dac~;\n#X connect 4 0 3 1;\n\
                #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 3 0 5 1;\n";
        let with_ctl = format!("{}#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n", base);
        for mode in PD_MODES {
            let p = pp(&with_ctl, mode);
            let (q, w) = drop_plain_inlet_messages(&p);
            assert!(
                !q.edges.iter().any(|e| e.src_node == 1),
                "{:?}: the control edge is dropped",
                mode
            );
            assert_eq!(w.len(), 1, "{:?}: {:?}", mode, w);
            assert!(w[0].contains("as in Pd"), "{}", w[0]);
            assert_eq!(render(&p), render(&pp(base, mode)), "{:?}", mode);
        }
    }

    #[test]
    fn hvcc_mode_still_drops_with_hvcc_text() {
        let p = pp(&ctl_patch("rzero~ 0.5", 1, "0.9", false), CompatMode::Hvcc);
        let (q, w) = drop_plain_inlet_messages(&p);
        assert!(!q.edges.iter().any(|e| e.dst_node == 3 && e.dst_inlet == 1));
        assert!(!q.nodes.iter().any(|n| n.name == "sig~"));
        assert_eq!(w.len(), 1);
        assert!(
        w[0].contains(
            "[rzero~] accepts only signal input. Arguments and control connections are ignored."
        ),
        "{}",
        w[0]
    );
        let p = pp(&ctl_patch("rpole~ 0.5", 1, "0.9", false), CompatMode::Hvcc);
        let (_, w) = drop_plain_inlet_messages(&p);
        assert!(
            w[0].contains("hvcc: the inlet is a plain [inlet~]"),
            "{}",
            w[0]
        );
        // hvcc's biquad~ still refuses a message into it, with the static path's text.
        let e = refusal(&pp(
            &ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, "0.5 -0.2 0.7", false),
            CompatMode::Hvcc,
        ));
        assert!(
            e.contains("a message edge into a signal-only object is not supported"),
            "{}",
            e
        );
    }

    /// Pd's `sigbiquad_perform` on `x` with Pd's coefficients (the libpd.a order, PD_BIGORSMALL flush of w).
    fn pd_biquad_model(x: &[f32], c: [f32; 5]) -> Vec<u32> {
        let [fb1, fb2, ff1, ff2, ff3] = c;
        let (mut last, mut prev) = (0.0f32, 0.0f32);
        let mut out = Vec::new();
        for &v in x {
            let mut w = v + fb1 * last + fb2 * prev;
            let b = w.to_bits();
            let o = if ((b >> 1) ^ b) & 0x2000_0000 == 0 {
                w = 0.0;
                ff2 * last + ff3 * prev
            } else {
                (ff2 * last + ff3 * prev) + ff1 * w
            };
            out.push(o.to_bits());
            prev = last;
            last = w;
        }
        out
    }

    /// `phasor~ 200`'s samples as pdlang renders them (one dac~ channel of a bare phasor~).
    fn phasor_samples(mode: CompatMode) -> Vec<f32> {
        let p = "#N canvas 0 0 450 300 10;\n#X obj 100 10 phasor~ 200;\n#X obj 100 120 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 0 0 1 1;\n";
        render(&pp(p, mode))
            .0
            .iter()
            .map(|b| f32::from_bits(*b))
            .collect()
    }

    #[test]
    fn pd_biquad_kernel_is_sigbiquad_perform() {
        for mode in PD_MODES {
            let x = phasor_samples(mode);
            let (l, _) = render(&pp(&arg_patch("biquad~ 0.6 -0.3 0.5 0.2 0.1"), mode));
            assert_eq!(
                l,
                pd_biquad_model(&x, [0.6, -0.3, 0.5, 0.2, 0.1]),
                "{:?}",
                mode
            );
            // An unstable creation pair zeroes all five (sigbiquad_new -> sigbiquad_list): silence.
            let (l, _) = render(&pp(&arg_patch("biquad~ 1.5 0.9 0.1 0.2 0.3"), mode));
            assert!(l.iter().all(|b| *b == 0), "{:?}", mode);
        }
    }

    #[test]
    fn pd_biquad_list_sets_coefficients() {
        // (list, equivalent creation args): full, short (missing atoms 0), unstable (all five 0; both of Pd's branches).
        let cases = [
            ("0.6 -0.3 0.5 0.2 0.1", "biquad~ 0.6 -0.3 0.5 0.2 0.1"),
            ("0.5 -0.2 0.7", "biquad~ 0.5 -0.2 0.7 0 0"),
            ("1.5 0.9 0.1 0.2 0.3", "biquad~ 0 0 0 0 0"),
            ("0.5 -1.2 0.4 0.3 0.2", "biquad~ 0 0 0 0 0"),
        ];
        for mode in PD_MODES {
            for (list, eq) in cases {
                let want = render(&pp(&arg_patch(eq), mode));
                for queue in [false, true] {
                    let p = pp(&ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, list, queue), mode);
                    let plan = ControlPlan::build(&drop_plain_inlet_messages(&p).0)
                        .expect("plans")
                        .expect("engaged");
                    assert!(
                        plan.queue.is_some(),
                        "{:?}: a biquad~ list is a queue target",
                        mode
                    );
                    assert_eq!(render(&p), want, "{:?} [{}( queue={}", mode, list, queue);
                }
            }
        }
    }

    #[test]
    fn pd_biquad_float_and_bang() {
        for mode in PD_MODES {
            // A float is the input scalar (unused with a signal connected): the coefficients stay.
            let want = render(&pp(&arg_patch("biquad~ 0.1 0.1 1 1 1"), mode));
            let p = pp(&ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, "0.3", true), mode);
            assert_eq!(render(&p), want, "{:?} float", mode);
            // A bang is an empty list (pd_defaultbang): all five coefficients 0.
            let bang = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X obj 100 10 phasor~ 200;\n\
                    #X obj 100 70 biquad~ 0.6 -0.3 0.5 0.2 0.1;\n#X obj 100 120 dac~;\n#X connect 0 0 2 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
            let (l, _) = render(&pp(bang, mode));
            assert!(l.iter().all(|b| *b == 0), "{:?} bang", mode);
            // `set` (sigbiquad_set, the filter state) is lowered on the queue too (its carriers; the rows vs libpd:
            // tests/cases/covsigm.mk `pcsm_g_queue`): the state words it writes change the output.
            let set = render(&pp(
                &ctl_patch("biquad~ 0.1 0.1 1 1 1", 0, "set 0.5 0.25", true),
                mode,
            ));
            assert_ne!(set, want, "{:?} set", mode);
        }
    }

    #[test]
    fn pd_biquad_queue_cells_hold_sigbiquad_list_of_args() {
        for mode in PD_MODES {
            let p = pp(
                &ctl_patch(
                    "biquad~ 1.5 0.9 0.1 0.2 0.3",
                    0,
                    "0.6 -0.3 0.5 0.2 0.1",
                    true,
                ),
                mode,
            );
            let q = ControlPlan::build(&drop_plain_inlet_messages(&p).0)
                .expect("plans")
                .expect("engaged")
                .queue
                .expect("queue");
            let (_, c) = q.biquad_cells[0];
            assert_eq!(
                &q.cells[c as usize..c as usize + 5],
                &[0.0f32; 5],
                "{:?}",
                mode
            );
            assert!(pd_biquad_stable(0.6, -0.3));
            assert!(!pd_biquad_stable(1.5, 0.9));
            assert!(!pd_biquad_stable(f32::NAN, 0.0));
            assert!(pd_biquad_stable(0.0, -1.0) && !pd_biquad_stable(0.0, -1.0000001));
        }
    }
}

/// Cycle 135 (w2-sclk441, operator decision K4): pdlang mode's sample clock follows Pd's tick rule at every rate; the
/// IR check, the JIT of the ctx module against the reference machine at every rate (the reference-machine checks stay
/// in `src/control/sclk441_cycle135_tests.rs`).
mod sclk441_cycle135 {
    use crate::control::*;
    use crate::pdparse::{parse_patch, CompatMode};

    const RATES: [f64; 5] = [22050.0, 44100.0, 48000.0, 88200.0, 96000.0];

    fn patch(pd: &str, mode: CompatMode) -> crate::pdparse::Patch {
        let mut p = parse_patch(pd).expect("parses");
        p.compat = mode;
        p
    }

    fn queue(pd: &str, mode: CompatMode) -> QueuePlan {
        let q = ControlPlan::build(&patch(pd, mode))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        assert!(q.pd);
        assert_eq!(q.sclock, mode == CompatMode::Pdlang);
        q
    }

    /// The state cell of the message-driven `sig~` at user node `node`.
    fn sig_cell(q: &QueuePlan, node: usize) -> u32 {
        q.sig_cells
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, c)| *c)
            .expect("a queue-driven sig~")
    }

    fn first_diff(v: &[f32], w: &[f32]) -> Option<(usize, f32, f32)> {
        v.iter()
            .zip(w)
            .enumerate()
            .find(|(_, (a, b))| a.to_bits() != b.to_bits())
            .map(|(i, (a, b))| (i, *a, *b))
    }

    /// A counter (`[f]` x `[+ 1]`) bumped by `metro MS` from loadbang into `sig~` (node 4).
    const METRO: &str = "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro MS;\n#X obj 30 90 f;\n\
#X obj 30 120 + 1;\n#X obj 30 150 sig~;\n#X obj 30 180 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

    /// At most this many samples per run (keeps the debug-build test short); at least 1000 periods.
    const CAP: f64 = 400_000.0;

    /// FascinationMachineII's tie (phoreo.pd): `metro M` restarts `del D` (a bang into its left inlet), and the del
    /// re-arms itself through `[t b b]` and bumps a counter into `sig~` (node 6). Every M / D-th del time equals a metro
    /// time; Pd runs the metro first (it was set earlier), which restarts the del, so the del does not fire at the tie.
    /// pdlang mode must count the same fires at the same samples as libpd mode.
    fn tie_patch(metro: f32, del: f32) -> String {
        format!(
            "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro {metro};\n#X obj 30 90 del {del};\n\
         #X obj 30 120 t b b;\n#X obj 30 150 f;\n#X obj 90 150 + 1;\n#X obj 30 180 sig~;\n#X obj 30 210 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 3 0 2 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 6 0 7 1;\n"
        )
    }

    const TIES: [(f32, f32); 4] = [(3.0, 0.75), (1.0, 0.25), (5.0, 1.25), (8.0, 0.5)];

    /// Two metros from loadbang write 1 (`metro A`) and 2 (`metro B`) into one `sig~` (node 5). At a common time `T` Pd runs
    /// them FIFO: B (set at `T - B`, earlier) then A, so the tick shows A's 1 (no later message in that tick: both periods
    /// exceed the 2.9 ms tick of 22.05 kHz). The old clock put A a few units before B at 44.1 kHz for these pairs
    /// (`35ea9b65:harness/evidence/sclk441-cycle135/tie_pairs.py`).
    fn two_metro_patch(a: f32, b: f32) -> String {
        format!(
            "#N canvas 0 0 600 400 12;\n#X obj 30 30 loadbang;\n#X obj 30 60 metro {a};\n#X obj 130 60 metro {b};\n\
         #X msg 30 90 1;\n#X msg 130 90 2;\n#X obj 30 120 sig~;\n#X obj 30 150 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 5 0 6 1;\n"
        )
    }

    const PAIRS: [(f32, f32); 5] = [(3.0, 4.0), (3.0, 7.5), (4.0, 10.0), (6.0, 8.0), (7.0, 10.0)];

    /// dac~ channel 0 of the JIT'd ctx module of `pd` in `mode` at `sr` over `n` samples, in host blocks of `part`.
    fn jit(pd: &str, mode: CompatMode, sr: f64, n: usize, part: usize) -> Vec<f32> {
        use inkwell::context::Context;
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let m = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None)
            .expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * part];
        let mut l = Vec::with_capacity(n);
        unsafe { init.call(cp, sr) };
        let mut left = n;
        while left > 0 {
            let c = left.min(part);
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(c)].as_ptr(), c as i32) };
            l.extend_from_slice(&out[..c]);
            left -= c;
        }
        l
    }

    /// The IR: pdlang mode's JIT output equals libpd mode's (and the reference machine's), bit for bit, at every rate,
    /// for the metros that land on tick starts at 44.1 kHz and for the ties above; host blocks of 256 and 37 samples.
    #[test]
    fn sclk441_ir_as_libpd() {
        let cases: Vec<(String, usize, f32)> = [1.0f32, 10.0, 0.75]
            .iter()
            .map(|ms| (METRO.replace("MS", &ms.to_string()), 4usize, *ms * 1000.0))
            .chain(
                TIES.iter()
                    .map(|(m, d)| (tie_patch(*m, *d), 6usize, *m * 700.0)),
            )
            .chain(
                PAIRS
                    .iter()
                    .map(|(a, b)| (two_metro_patch(*a, *b), 5usize, *a * 1000.0)),
            )
            .collect();
        for sr in RATES {
            for (pd, node, len_ms) in &cases {
                let n = ((*len_ms as f64 * sr / 1000.0) as usize).min(CAP as usize);
                let ql = queue(pd, CompatMode::Libpd);
                let (want, _) = ql.run_cell(sr, n as u64, sig_cell(&ql, *node));
                for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                    let qp = queue(pd, mode);
                    let (r, _) = qp.run_cell(sr, n as u64, sig_cell(&qp, *node));
                    assert_eq!(
                        first_diff(&r, &want),
                        None,
                        "{mode:?} reference @{sr}: {pd}"
                    );
                    for part in [256usize, 37] {
                        let got = jit(pd, mode, sr, n, part);
                        if let Some((i, a, b)) = first_diff(&got, &want) {
                            panic!(
                                "{mode:?} JIT @{sr} part {part}: sample {i} got {a} libpd {b}: {pd}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Cycle 169 (w1-sigset, D5 / B-OP10 step 3d, second part): a constant `set NAME` from a message box wired to a signal
/// `tabread~` / `tabread4~`'s inlet 0 re-targets it in libpd / pdlang mode. The JIT of the ctx module reads the table
/// the selector cell names sample for sample, and every shape not built is refused with a text naming the box (the
/// refusal falls through to the whole lowering). The selector-cell and candidate-list checks stay in
/// `src/control/sigset_cycle169_tests.rs`.
mod sigset_cycle169 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    /// Two arrays, `ta` (4 points) and `tb` (7 points), as graph sub-patches (two nodes, after the objects).
    const ARRAYS: &str = "#N canvas 0 0 450 250 (subpatch) 0;\n#X array ta 4 float 3;\n#A 0 0.5 -0.25 0.75 0.1;\n\
     #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#N canvas 0 0 450 250 (subpatch) 0;\n\
     #X array tb 7 float 3;\n#A 0 -0.8 0.2 0.7 -0.1 0.4 -0.6 0.3;\n#X coords 0 1 7 -1 200 140 1 0 0;\n\
     #X restore 0 0 graph;\n";

    fn pp(text: &str, mode: CompatMode) -> Patch {
        let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
        p.compat = mode;
        p
    }

    fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&desugar_gui(p))
    }

    fn refusal(text: &str, mode: CompatMode) -> String {
        match build(&pp(text, mode)) {
            Err(e) => e,
            Ok(_) => {
                // Not refused by the control plan: the whole lowering, as the driver does it.
                let ctx = inkwell::context::Context::create();
                crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None)
                    .err()
                    .unwrap_or_else(|| panic!("lowered: {text}"))
            }
        }
    }

    /// `sig~ 5 -> READER ta -> dac~` (nodes 0-2); a loadbang (3) and a metro (4) counter (5-7) alternating `set tb` (9) and
    /// `set ta` (10) into the reader (`sel 0 1`, 8); then `extra` objects from node 11 on, and the two arrays.
    fn patch(reader: &str, extra: &str, edges: &str) -> String {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 5;\n#X obj 0 0 {reader} ta;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 2;\n#X obj 0 0 sel 0 1;\n\
         #X msg 0 0 set tb;\n#X msg 0 0 set ta;\n{extra}{ARRAYS}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 5 1;\n#X connect 5 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n\
         #X connect 8 1 10 0;\n#X connect 9 0 1 0;\n#X connect 10 0 1 0;\n{edges}"
        )
    }

    /// Four objects that put a patch on the run-time queue (a message-driven `tabwrite~` over an unread table `zz`): a
    /// `sig~` and the `tabwrite~` it records, a `bang` message box and the table; `qon(b)` wires them for a first node `b`
    /// (the loadbang, node 3, sends the bang).
    const QON: &str =
        "#X obj 0 0 sig~ 1;\n#X obj 0 0 tabwrite~ zz;\n#X msg 0 0 bang;\n#X obj 0 0 table zz 4;\n";

    fn qon(b: usize) -> String {
        format!(
            "#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect 3 0 {} 0;\n",
            b,
            b + 1,
            b + 2,
            b + 1,
            b + 2
        )
    }

    /// The reader's selector cell value after each of the first `n` samples, on the queue's reference machine.
    fn cell_trace(p: &Patch, n: u64) -> Vec<f32> {
        let plan = build(p).expect("lowers").expect("engaged");
        let q = plan.queue.expect("a run-time queue plan");
        let rd = p
            .nodes
            .iter()
            .find(|n| n.name == "tabread~" || n.name == "tabread4~")
            .expect("reader")
            .index;
        let (_, c) = *q
            .tabo_cells
            .iter()
            .find(|(node, _)| *node == rd)
            .expect("the reader has a selector cell");
        q.run_cell(48000.0, n, c).0
    }

    /// The ctx module over `n` samples: both dac~ channels' left.
    fn run(p: &Patch, n: usize) -> Vec<f32> {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = inkwell::context::Context::create();
        let m =
            crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// The JIT reads the table the cell names, every sample: index 5 clamps to point 3 of `ta` (0.1) and reads point 5 of `tb`
    /// (-0.6) for `tabread~`; the two readings differ for `tabread4~` too, and each sample equals the reading of the table
    /// its cell holds.
    #[test]
    fn the_jit_reads_the_table_the_cell_names() {
        const N: usize = 6 * 64;
        for mode in PD_MODES {
            let p = pp(&patch("tabread~", "", ""), mode);
            let cell = cell_trace(&p, N as u64);
            let out = run(&p, N);
            for s in 0..N {
                let want = if cell[s] == 0.0 { 0.1f32 } else { -0.6f32 };
                assert_eq!(
                    out[s].to_bits(),
                    want.to_bits(),
                    "{mode:?} tabread~ @{s}: cell {}",
                    cell[s]
                );
            }
            assert!(cell.contains(&1.0) && cell.contains(&0.0));
            let p = pp(&patch("tabread4~", "", ""), mode);
            let cell = cell_trace(&p, N as u64);
            let out = run(&p, N);
            let (mut a, mut b) = (None, None);
            for s in 0..N {
                let slot = if cell[s] == 0.0 { &mut a } else { &mut b };
                match slot {
                    None => *slot = Some(out[s].to_bits()),
                    Some(v) => assert_eq!(*v, out[s].to_bits(), "{mode:?} tabread4~ @{s}"),
                }
            }
            assert_ne!(
                a.expect("own table read"),
                b.expect("`tb` read"),
                "{mode:?}: two tables, two readings"
            );
        }
    }

    /// Every shape not built is refused, its text naming the box (the reader or the message box).
    #[test]
    fn each_unbuilt_shape_is_refused_naming_the_box() {
        let cases: Vec<(String, &str)> = vec![
            // A `set` with no argument.
            (
                patch("tabread~", "#X msg 0 0 set;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
                "with a `set` with no argument (message box node 11",
            ),
            // A `set` whose argument is not one constant plain symbol: a `$1` fed a bang (Pd's `$1` -> 0, a float),
            // then two atoms. Cycle 208 (w1-sigtabname): the signal reader now accepts a run-time `set $k` id, so a
            // `set` that is neither one constant plain symbol nor a run-time id is refused at the queue dispatch
            // (qsim.rs `send_sig_tabsel`), naming the reader rather than the message box.
            (
                patch("tabread~", "#X msg 0 0 set \\$1;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
                "`tabread~` with a `set` whose argument is not one constant plain symbol",
            ),
            (
                patch("tabread~", "#X msg 0 0 set ta tb;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
                "`tabread~` with a `set` whose argument is not one constant plain symbol",
            ),
            // A `set` naming no table of the patch.
            (
                patch("tabread4~", "#X msg 0 0 set nosuch;\n", "#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n"),
                "with a `set` naming `nosuch`, no table of the patch (message box node 11",
            ),
            // A candidate table that `array size` resizes.
            (
                patch(
                    "tabread~",
                    "#X msg 0 0 2;\n#X obj 0 0 array size tb;\n",
                    "#X connect 3 0 11 0;\n#X connect 11 0 12 0;\n",
                ),
                "re-targeted by a `set` over table `tb`, which `array size` resizes at run time",
            ),
            // A candidate table a `tabwrite~` writes.
            (
                patch(
                    "tabread~",
                    "#X obj 0 0 sig~ 1;\n#X obj 0 0 tabwrite~ tb;\n#X msg 0 0 bang;\n",
                    "#X connect 11 0 12 0;\n#X connect 3 0 13 0;\n#X connect 13 0 12 0;\n",
                ),
                "which a `tabwrite~` writes (a re-targeted reader over a `tabwrite~` table is not built)",
            ),
            // A float into the reader, from a message box (the cycle-168 coupling text), and a `set` relayed by a `t a`.
            (
                patch(
                    "tabread~",
                    &format!("#X msg 0 0 3;\n{QON}"),
                    &format!("#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n{}", qon(12)),
                ),
                "`tabread~` (node 1): a patch with a message-driven `tabwrite~` is lowered on the run-time queue",
            ),
            (
                patch(
                    "tabread~",
                    &format!("#X obj 0 0 t a;\n{QON}"),
                    &format!("#X connect 3 0 11 0;\n#X connect 11 0 1 0;\n{}", qon(12)),
                ),
                "`tabread~` (node 1): a patch with a message-driven `tabwrite~` is lowered on the run-time queue",
            ),
            // A `set` box that also feeds a control box is not a re-targeting box.
            (
                patch(
                    "tabread~",
                    &format!("#X obj 0 0 tabread ta;\n{QON}"),
                    &format!("#X connect 9 0 11 0;\n{}", qon(12)),
                ),
                "`tabread~` (node 1): a patch with a message-driven `tabwrite~` is lowered on the run-time queue",
            ),
        ];
        for mode in PD_MODES {
            for (text, want) in &cases {
                let e = refusal(text, mode);
                assert!(e.contains(want), "{mode:?}: want `{want}` in `{e}`");
            }
        }
    }
}

/// Cycle 170 (w1-tabwset, D5 / B-OP10 step 3d, writer half): a constant `set NAME` into inlet 0 of a `tabwrite~`
/// re-targets the writer in libpd / pdlang mode. The two checks that fall through to the whole lowering (the
/// informative refusal of a `set` naming no table, and the reader over a re-targeted table, which must lower with no
/// recursion) moved here; the control-plan checks stay in `src/control/tabwset_cycle170_tests.rs`.
mod tabwset_cycle170 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    /// Two arrays, `ta` (5 points) and `tb` (9 points), as graph sub-patches (two nodes, after the objects).
    const ARRAYS: &str = "#N canvas 0 0 450 250 (subpatch) 0;\n#X array ta 5 float 3;\n#A 0 0 0 0 0 0;\n\
     #X coords 0 1 5 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#N canvas 0 0 450 250 (subpatch) 0;\n\
     #X array tb 9 float 3;\n#A 0 0 0 0 0 0 0 0 0 0;\n#X coords 0 1 9 -1 200 140 1 0 0;\n\
     #X restore 0 0 graph;\n";

    fn pp(text: &str, mode: CompatMode) -> Patch {
        let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
        p.compat = mode;
        p
    }

    fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&desugar_gui(p))
    }

    fn refusal(text: &str, mode: CompatMode) -> String {
        match build(&pp(text, mode)) {
            Err(e) => e,
            Ok(_) => {
                let ctx = inkwell::context::Context::create();
                crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None)
                    .err()
                    .unwrap_or_else(|| panic!("lowered: {text}"))
            }
        }
    }

    /// `sig~ 1 -> WRITER ta` (nodes 0-1); a loadbang (2) and a metro (3) counter (4-6) alternating `set tb` (8) and
    /// `set ta` (9) into the writer's inlet 0 (`sel 0 1`, 7); then `extra` objects from node 10 on, and the two arrays.
    /// The writer is driven by the loadbang's `bang` (node ... see `bang` below). A `bang` box (node 10) fired by the
    /// loadbang starts the writer.
    fn patch(writer: &str, extra: &str, edges: &str) -> String {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 {writer} ta;\n#X obj 0 0 loadbang;\n\
         #X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 2;\n#X obj 0 0 sel 0 1;\n\
         #X msg 0 0 set tb;\n#X msg 0 0 set ta;\n#X msg 0 0 bang;\n{extra}{ARRAYS}\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 4 1;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 7 1 9 0;\n#X connect 8 0 1 0;\n#X connect 9 0 1 0;\n#X connect 2 0 10 0;\n\
         #X connect 10 0 1 0;\n{edges}"
        )
    }

    /// The writer node of the `patch` above (node 1).
    const WRITER: usize = 1;

    /// `pd_tab_set_names` refuses a `set` naming a table no `#X array` / `table` defines, naming the box (Pd posts
    /// "no such array"). At the control-plan level such a writer falls back to the generic `set`-into-`tabwrite~` refusal
    /// (`q_tabsel_target` is then false), so the message box is still not silently accepted.
    #[test]
    fn refuse_set_unknown_table() {
        let extra = "#X msg 0 0 set zz;\n";
        let edges = "#X connect 11 0 1 0;\n";
        for mode in PD_MODES {
            // The informative refusal comes from pd_tab_set_names (the candidate rule).
            let p = desugar_gui(&pp(&patch("tabwrite~", extra, edges), mode));
            let w = p.node(WRITER).expect("the writer");
            let e = pd_tab_set_names(&p, w).unwrap_err();
            assert!(
                e.contains("no table of the patch") && e.contains("zz"),
                "{mode:?}: {e}"
            );
            // q_tabsel_target is false (no valid alternative), so the control plan still refuses the box.
            assert!(!q_tabsel_target(&p, w), "{mode:?}");
            let r = refusal(&patch("tabwrite~", extra, edges), mode);
            assert!(r.contains("tabwrite~"), "{mode:?}: {r}");
        }
    }

    /// Lower the full graph (control plan then the signal module); `Ok(())` when it lowers, `Err(reason)` when a stage
    /// refuses. Used for the reader-over-a-re-targeted-table regression below.
    fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
        build(&pp(text, mode))?;
        let ctx = inkwell::context::Context::create();
        crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None)
            .map(|_| ())
    }

    /// Regression (cycle 170): a `tabread~` reads a table (`tb`) that the `tabwrite~` `set`-re-targets, so resolving the
    /// reader's table walks back to the writer's own candidate list. Before the fix `tabw_set_writer` called `tabw_alts`,
    /// which called `table_of` -> `tabw_writer` -> `tabw_set_writer` for the same candidate and overflowed the stack. The
    /// reader is created after the writer (its own `phasor~` source), so Pd runs it before the writer in the DSP chain;
    /// the patch must now LOWER, in both pd modes.
    #[test]
    fn reader_over_retargeted_table_lowers_no_recursion() {
        // node 0 sig~ -> 1 tabwrite~ ta (the writer); 2 loadbang -> 3 "set tb" and 4 "bang" into the writer;
        // 5 phasor~ -> 6 tabread~ tb -> 7 dac~ (the reader of the re-targeted table, created last so Pd runs it first).
        let text = format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 tabwrite~ ta;\n#X obj 0 0 loadbang;\n\
         #X msg 0 0 set tb;\n#X msg 0 0 bang;\n#X obj 0 0 phasor~ 1;\n#X obj 0 0 tabread~ tb;\n#X obj 0 0 dac~;\n\
         {ARRAYS}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n#X connect 2 0 4 0;\n\
         #X connect 4 0 1 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n"
        );
        for mode in PD_MODES {
            lower(&text, mode).unwrap_or_else(|e| {
                panic!("{mode:?}: reader over a re-targeted table must lower: {e}")
            });
        }
    }
}

/// A run-time `set $k` (a `set $1` box fed `makefilename` ids) into a `tabwrite~` in libpd / pdlang mode: the whole
/// lowering (control plan, then the signal module) builds the writer's candidate slots, the declared tables in
/// `pd_tab_set_names_rt` order, and keeps the open-id-range refusal. The per-sample write is the p209 rows'
/// (tests/cases/vanobj.mk); the queue side is `control/tabsigname_tests.rs`.
mod tabwsetrt {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    /// The tail of `symvals.rs` `PD_TAB_NAME_OPEN_REFUSAL` (crate-private there).
    const OPEN: &str =
        "does not bound to a finite set of at most 4096 ids (an id from an open set)";

    fn pp(text: &str, mode: CompatMode) -> Patch {
        let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
        p.compat = mode;
        p
    }

    fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
        ControlPlan::build(&desugar_gui(&pp(text, mode)))?;
        let ctx = inkwell::context::Context::create();
        crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None)
            .map(|_| ())
    }

    fn table(name: &str, n: usize) -> String {
        format!(
            "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {name} {n} float 1;\n#A 0{};\n\
             #X coords 0 1 {n} -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
            " 0.5".repeat(n)
        )
    }

    /// A metro counter `0 .. 2` (`t b f`: `set $1` from `makefilename wr%d` (`src`) first, then `bang`) re-targets
    /// `tabwrite~ wr` recording a `phasor~`; `tabread~ wr0` .. `wr2` read each table back to the dac~. `extra` objects
    /// come after node 17, `edges` replaces the counter's `mod 3 -> t b f` wire when given.
    fn patch(src: &str, extra: &str, edges: Option<&str>) -> String {
        let mut t = format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 9;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
             #X obj 0 0 mod 3;\n#X obj 0 0 t b f;\n#X obj 0 0 {src};\n#X msg 0 0 set \\$1;\n#X msg 0 0 bang;\n\
             #X obj 0 0 phasor~ 3000;\n#X obj 0 0 tabwrite~ wr;\n#X obj 0 0 phasor~ 20;\n#X obj 0 0 *~ 4;\n\
             #X obj 0 0 tabread~ wr0;\n#X obj 0 0 tabread~ wr1;\n#X obj 0 0 tabread~ wr2;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 +~;\n{extra}"
        );
        for n in ["wr0", "wr1", "wr2", "wr"] {
            t += &table(n, 5);
        }
        t += "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
              #X connect 2 0 4 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 10 0;\n\
              #X connect 5 0 8 0;\n#X connect 8 0 10 0;\n#X connect 9 0 10 0;\n#X connect 11 0 12 0;\n\
              #X connect 12 0 13 0;\n#X connect 12 0 14 0;\n#X connect 12 0 15 0;\n#X connect 13 0 17 0;\n\
              #X connect 14 0 17 1;\n#X connect 17 0 16 0;\n#X connect 15 0 16 1;\n";
        t += edges.unwrap_or("#X connect 4 0 5 0;\n");
        t
    }

    #[test]
    fn a_writer_with_a_run_time_set_lowers() {
        for mode in PD_MODES {
            lower(&patch("makefilename wr%d", "", None), mode)
                .unwrap_or_else(|e| panic!("{mode:?}: {e}"));
            // Through a `t a` relay (node 18) between the makefilename and the `set $1` box.
            let relay = "#X connect 4 0 5 0;\n#X connect 6 0 18 0;\n#X connect 18 0 7 0;\n";
            let text = patch("makefilename wr%d", "#X obj 0 0 t a;\n", Some(relay))
                .replace("#X connect 6 0 7 0;\n", "");
            lower(&text, mode).unwrap_or_else(|e| panic!("{mode:?} relay: {e}"));
        }
    }

    #[test]
    fn an_open_id_range_into_the_writer_is_refused() {
        for mode in PD_MODES {
            // A second family (`makefilename zz%d`, node 18) merged into the `set $1` box through a `symbol` (node
            // 19), over `mod 4096`: more than 4096 ids, an open set for the queue's analysis.
            let edges = "#X connect 4 0 5 0;\n#X connect 6 0 19 0;\n#X connect 4 0 18 0;\n#X connect 18 0 19 0;\n\
                         #X connect 19 0 7 0;\n";
            let text = patch(
                "makefilename wr%d",
                "#X obj 0 0 makefilename zz%d;\n#X obj 0 0 symbol;\n",
                Some(edges),
            )
            .replace("mod 3", "mod 4096")
            .replace("#X connect 6 0 7 0;\n", "");
            let e = lower(&text, mode).unwrap_err();
            assert!(e.contains(OPEN) && e.contains("tabwrite~"), "{mode:?}: {e}");
        }
    }

    #[test]
    fn an_out_of_range_table_a_control_tabwrite_writes_no_longer_refuses() {
        // Cycle 210 (w1-tabset-narrow): a control `tabwrite wrx` on a table OUTSIDE the `mod 3` id range (an id the
        // counter never reaches). Before cycle 210 the writer's `tabw_alts` took `wrx` as a candidate and refused it
        // (a control-written candidate); now the narrowed list drops it, so the full graph (control plan + signal
        // module) lowers. The extra control tabwrite is unconnected (like a real patch's second writer).
        let extra = "#X obj 0 0 tabwrite wrx;\n".to_string() + &table("wrx", 4);
        for mode in PD_MODES {
            lower(&patch("makefilename wr%d", &extra, None), mode)
                .unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        }
    }

    #[test]
    fn an_in_range_table_another_tabwrite_tilde_writes_still_refuses() {
        // A `tabread~ rd` re-targeted over the `mod 3` range where an IN-range candidate (rd1) is written by a
        // message-driven `tabwrite~` (node 13, a `phasor~` signal and a `metro` start): a re-targeted reader over a
        // `tabwrite~` table stays refused (only tables OUTSIDE the id range stop mattering this cycle). The refusal
        // is codegen's reader `alts`, so the full-graph lowering (control plan + signal module) reaches it.
        let mut t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 9;\n#X obj 0 0 f;\n\
             #X obj 0 0 + 1;\n#X obj 0 0 mod 3;\n#X obj 0 0 t f f;\n#X obj 0 0 makefilename rd%d;\n\
             #X msg 0 0 set \\$1;\n#X obj 0 0 phasor~ 30;\n#X obj 0 0 *~ 2;\n#X obj 0 0 tabread~ rd;\n\
             #X obj 0 0 *~ 0.01;\n#X obj 0 0 dac~;\n#X obj 0 0 tabwrite~ rd1;\n#X obj 0 0 phasor~ 40;\n\
             #X obj 0 0 metro 7;\n"
            .to_string();
        for n in ["rd0", "rd1", "rd2", "rd"] {
            t += &table(n, 5);
        }
        t += "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
              #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
              #X connect 7 0 10 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n\
              #X connect 11 0 12 0;\n#X connect 11 0 12 1;\n#X connect 14 0 13 0;\n#X connect 15 0 13 0;\n\
              #X connect 0 0 15 0;\n";
        for mode in PD_MODES {
            let e = lower(&t, mode).expect_err(&format!("{mode:?}: expected a refusal"));
            assert!(
                e.contains("rd1") && e.contains("a `tabwrite~` writes"),
                "{mode:?}: {e}"
            );
        }
    }
}

/// Cycle 82 (w1-bp, B78 BF-24): the end-to-end lowering check of the dropped plain-`inlet~` messages (the drop itself
/// is checked in `src/control/bf24_cycle82_tests.rs`).
mod bf24_cycle82 {
    use crate::pdparse::parse_patch_hvcc as parse_patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";

    /// [loadbang] -> [delay 50] -> [msg 0.9( -> `<obj>` inlet `inlet`; [osc~ 300] -> inlet 0 unless `inlet` is 0.
    fn body(obj: &str, inlet: usize) -> String {
        let osc = if inlet == 0 {
            String::new()
        } else {
            "#X connect 1 0 0 0;\n".to_string()
        };
        format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 loadbang;\n#X obj 0 0 delay 50;\n#X msg 0 0 0.9;\n\
         #X obj 0 0 dac~;\n{}#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 0 {};\n#X connect 0 0 5 0;\n",
            obj, osc, inlet
        )
    }

    /// End to end (lower, F19 F21 F22 / Q23): after the drop, an unconnected inlet 0 of rpole~ rzero~ rzero_rev~ bp~
    /// lowers (the ZERO buffer); an unconnected cpole~ inlet keeps its BF-25 refusal.
    #[test]
    fn an_unconnected_inlet_0_lowers_for_the_real_filters() {
        let ctx = inkwell::context::Context::create();
        for o in ["rpole~", "rzero~", "rzero_rev~", "bp~ 1000 5"] {
            let mut t = format!("{}{}", H, body(o, 0));
            if o != "bp~ 1000 5" {
                t.push_str("#X obj 0 0 sig~ 0.5;\n#X connect 6 0 0 1;\n");
            }
            let p = parse_patch(&t).unwrap();
            assert!(
                crate::lower::build_module_from_graph(&ctx, "m", &p).is_ok(),
                "{} with a control-only inlet 0 lowers",
                o
            );
        }
        let t = format!("{}{}", H, body("cpole~", 0));
        let p = parse_patch(&t).unwrap();
        let e = match crate::lower::build_module_from_graph(&ctx, "m", &p) {
            Ok(_) => panic!("cpole~ with an unconnected inlet must stay refused (BF-25)"),
            Err(e) => e,
        };
        assert!(e.contains("is unconnected"), "{}", e);
    }
}

/// Cycle 50 (B50): an unknown box anywhere in the patch is refused by the class check and, through the whole lowering,
/// by `build_ctx_module_from_graph_seeded` (the class-check-only tests stay in `src/control/strict_tests.rs`).
mod strict_tests {
    use crate::control::*;
    use crate::pdparse::parse_patch_hvcc as parse_patch;

    const CHAIN: &str = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 5;\n\
                         #X obj 10 50 print out;\n";
    const CHAIN_CONN: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    const SIG: &str = "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 50 dac~;\n";
    const SIG_CONN: &str = "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

    fn chk(head: &str, extra: &str, conn: &str) -> Result<(), String> {
        check_lowered_classes(
            &parse_patch(&format!("{}{}\n{}", head, extra, conn)).expect("parses"),
        )
    }

    fn graph(pd: &str) -> Result<(), String> {
        let ctx = inkwell::context::Context::create();
        crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &parse_patch(pd).unwrap(), None)
            .map(|_| ())
    }

    #[test]
    fn b50_unknown_box_anywhere_is_refused() {
        // The judge's cycle-47 reproducer: an unconnected unknown box beside a working chain.
        let e = chk(CHAIN, "#X obj 100 100 foobarxyz 3;", CHAIN_CONN).unwrap_err();
        assert!(
            e.starts_with("control: `foobarxyz` (node 3): class `foobarxyz`"),
            "{}",
            e
        );
        assert!(
            e.contains(B50_NOT_LOWERED) && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        assert!(e.contains("ERROR_UNKNOWN_OBJECT"), "{}", e);
        // ... and the whole lowering drops it (no connection, no name, no effect without input) with a
        // `dropped-box` warning; connected, it is refused there too.
        let pd = format!("{}#X obj 100 100 foobarxyz 3;\n{}", CHAIN, CHAIN_CONN);
        assert!(graph(&format!("{}{}", CHAIN, CHAIN_CONN)).is_ok());
        let (r, w) = crate::control::warn::collect(|| graph(&pd));
        assert!(r.is_ok(), "{:?}", r);
        assert_eq!(w.len(), 1, "{:?}", w);
        assert_eq!(w[0].name, crate::control::warn::DROPPED_BOX);
        assert!(
            w[0].starts_with("control: `foobarxyz` (node 3): "),
            "{}",
            w[0]
        );
        let fed = format!(
            "{}#X obj 100 100 foobarxyz 3;\n{}#X connect 1 0 3 0;\n",
            CHAIN, CHAIN_CONN
        );
        let e = graph(&fed).unwrap_err();
        assert!(e.contains("`foobarxyz` (node 3)"), "{}", e);
        // An unknown SIGNAL class in a signal-only patch (no control plan at all).
        let e = chk(SIG, "#X obj 100 100 foo~ 2;", SIG_CONN).unwrap_err();
        assert!(
            e.contains("`foo~` (node 2)") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        // A connected but unreachable unknown chain (no source reaches it).
        let e = chk(
            SIG,
            "#X obj 100 100 osc~ 3;\n#X obj 100 130 foo~;",
            &format!("{}#X connect 2 0 3 0;\n", SIG_CONN),
        )
        .unwrap_err();
        assert!(e.contains("`foo~` (node 3)"), "{}", e);
        // ONE diagnostic: the first offending node in file order.
        let e = chk(
            CHAIN,
            "#X obj 100 100 zzz;\n#X obj 100 130 yyy;",
            CHAIN_CONN,
        )
        .unwrap_err();
        assert!(e.contains("`zzz` (node 3)") && !e.contains("yyy"), "{}", e);
    }
}

/// `vu` in libpd / pdlang mode (crates/pdlang-control/src/control/vu.rs): a `vu` between two objects through the whole
/// lowering, the reference machine against the JIT of the ctx module; hvcc mode keeps the class refused.
mod vu_cycle237 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";
    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    /// A metro counter `c` (10 ms) times 0.0173 into `vu` (node 4) into `+ 100` into `sig~` (node 6) -> `dac~`; the
    /// right outlet (the peak, -101 until the right inlet gets a value) into the right channel's `sig~` (node 8).
    const BODY: &str =
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
         #X obj 0 0 vu;\n#X obj 0 0 + 100;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 * 0.0173;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 9 0;\n#X connect 9 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
         #X connect 6 0 7 0;\n#X connect 4 1 8 0;\n#X connect 8 0 7 1;\n";

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    fn queue(p: &Patch) -> QueuePlan {
        ControlPlan::build(&desugar_gui(p))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// dac~ channel `ch` of the JIT'd ctx module of `p` over `n` samples (48 kHz, host blocks of 64).
    fn jit(p: &Patch, n: usize, ch: usize) -> Vec<f32> {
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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
            l.extend_from_slice(&out[ch * 64..ch * 64 + 64]);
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

    #[test]
    fn a_vu_between_two_objects_lowers_in_both_pd_modes() {
        // Counter c = 0, 1, 2, ... at 0, 10, 20 ms: vu rounds 0.0173 c to hundredths, + 100 into the left channel;
        // the peak outlet stays -101.
        let model = |c: u32| 100.0 + pdlang_control_model(0.0173f32 * c as f32);
        for m in PD_MODES {
            let p = pt(BODY, m);
            let r = ref_sig(&p, 6, 2880);
            let j = jit(&p, 2880, 0);
            assert_eq!(&j[..], &r[..], "{:?}", m);
            // 10 ms = 480 samples: the middle of each step holds that step's value.
            for c in 0..5u32 {
                assert_eq!(r[(c as usize) * 480 + 240], model(c), "{:?} c = {}", m, c);
            }
            let rp = ref_sig(&p, 8, 2880);
            assert_eq!(&jit(&p, 2880, 1)[..], &rp[..], "{:?}", m);
            assert!(rp[2879] == 0.0 || rp[2879] == -101.0, "{:?}", m);
        }
    }

    /// Pd's `vu_float` on `x` (libpd.a's computation: a double sum, `cvttsd2si`, a wrapping int subtraction, a double
    /// product stored into a float).
    fn pdlang_control_model(x: f32) -> f32 {
        let i = (100.0 * (x as f64) + 10000.5) as i32;
        (0.01 * ((i - 10000) as f32 as f64)) as f32
    }

    #[test]
    fn hvcc_mode_keeps_vu_refused_through_the_whole_lowering() {
        // An unconnected one has no effect without input: dropped with a `dropped-box` warning. Connected (a loadbang
        // float into it, or only its outlet), it is refused.
        let p = pt(
            "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 vu;\n#X obj 0 0 sig~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n",
            CompatMode::Hvcc,
        );
        let ctx = inkwell::context::Context::create();
        let (r, w) = crate::control::warn::collect(|| {
            crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).map(|_| ())
        });
        assert!(r.is_ok(), "{:?}", r);
        assert_eq!(w.len(), 1, "{:?}", w);
        assert_eq!(w[0].name, crate::control::warn::DROPPED_BOX);
        for (body, want) in [
            (
                "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 vu;\n#X obj 0 0 print p;\n\
                 #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n\
                 #X connect 4 0 5 0;\n",
                "control: `vu` (node 2): is not a supported control target",
            ),
            (
                "#X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 vu;\n#X obj 0 0 sig~;\n\
                 #X obj 0 0 dac~;\n#X obj 0 0 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
                 #X connect 3 0 4 0;\n#X connect 2 0 5 0;\n",
                "control: `vu` (node 2): is not a supported control source (loadbang, msg, t, del, bng)",
            ),
        ] {
            let p = pt(body, CompatMode::Hvcc);
            let ctx = inkwell::context::Context::create();
            let e = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &p, None)
                .expect_err("refused");
            assert_eq!(e, want);
        }
    }
}

/// `samplerate~` in libpd / pdlang mode (crates/pdlang-control/src/control/samplerate.rs): one between two objects
/// through the whole lowering, the reference machine against the JIT of the ctx module, at the host's rate and with
/// the up- and down-sampling of a `block~` / `switch~` around it; hvcc mode keeps its own route.
mod samplerate_cycle238 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";
    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

    /// `loadbang -> samplerate~ -> / 1000 -> sig~ -> dac~` (the `sig~` is node 3).
    const BODY: &str =
        "#X obj 0 0 loadbang;\n#X obj 0 0 samplerate~;\n#X obj 0 0 / 1000;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let mut p =
            crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
        p.compat = mode;
        p
    }

    fn queue(p: &Patch) -> QueuePlan {
        ControlPlan::build(&desugar_gui(p))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples at host rate `sr` (blocks of 64).
    fn jit(p: &Patch, n: usize, sr: f64) -> Vec<f32> {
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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut out = vec![0f32; 2 * 64];
        let mut l = Vec::with_capacity(n);
        unsafe { init.call(cp, sr) };
        while l.len() < n {
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// The reference machine's per-sample value of the cell the `sig~` at `node` reads.
    fn ref_sig(p: &Patch, node: usize, sr: f64, n: usize) -> Vec<f32> {
        let q = queue(p);
        let c = q
            .sig_cells
            .iter()
            .find(|(m, _)| *m == node)
            .map(|(_, c)| *c)
            .expect("a queue-driven sig~");
        q.run_cell(sr, n as u64, c).0
    }

    #[test]
    fn a_samplerate_between_two_objects_lowers_in_both_pd_modes() {
        for m in PD_MODES {
            let p = pt(BODY, m);
            for sr in [22050.0, 44100.0, 48000.0, 96000.0] {
                let want = (sr as f32) / 1000.0f32;
                let r = ref_sig(&p, 3, sr, 256);
                let j = jit(&p, 256, sr);
                assert_eq!(&j[..], &r[..], "{:?} at {}", m, sr);
                assert!(
                    j[128..].iter().all(|v| *v == want),
                    "{:?} at {}: {}",
                    m,
                    sr,
                    j[200]
                );
            }
        }
    }

    #[test]
    fn the_block_factor_reaches_the_jit() {
        // `samplerate~` in a sub-patch whose `block~` has up-sampling 2: twice the rate; the sub-patch carries no
        // signal, so the block does not reblock anything. Node 0 is the sub-patch, `loadbang` node 1.
        let body = "#N canvas 0 0 300 200 sub 0;\n#X obj 0 0 inlet;\n#X obj 0 0 block~ 64 1 2;\n\
             #X obj 0 0 samplerate~;\n#X obj 0 0 outlet;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
             #X restore 0 0 pd sub;\n#X obj 0 0 loadbang;\n#X obj 0 0 / 1000;\n#X obj 0 0 sig~;\n\
             #X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n";
        for m in PD_MODES {
            let p = pt(body, m);
            let want = 96000.0f32 / 1000.0f32;
            let r = ref_sig(&p, 3, 48000.0, 256);
            let j = jit(&p, 256, 48000.0);
            assert_eq!(&j[..], &r[..], "{:?}", m);
            assert!(j[128..].iter().all(|v| *v == want), "{:?}: {}", m, j[200]);
        }
    }

    #[test]
    fn a_refused_block_is_refused_by_name_through_the_whole_lowering() {
        let body = "#N canvas 0 0 300 200 sub 0;\n#X obj 0 0 inlet;\n#X obj 0 0 block~ 64 1 3;\n\
             #X obj 0 0 samplerate~;\n#X obj 0 0 outlet;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
             #X restore 0 0 pd sub;\n#X obj 0 0 loadbang;\n#X obj 0 0 / 1000;\n#X obj 0 0 sig~;\n\
             #X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n";
        for m in PD_MODES {
            let p = pt(body, m);
            let ctx = inkwell::context::Context::create();
            let e = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &p, None)
                .expect_err("refused");
            assert!(
                e.contains("`samplerate~`") && e.contains("`block~`"),
                "{:?}: {}",
                m,
                e
            );
        }
    }

    #[test]
    fn hvcc_mode_keeps_its_route_through_the_whole_lowering() {
        let p = pt(BODY, CompatMode::Hvcc);
        let r = ref_sig(&p, 3, 48000.0, 256);
        let j = jit(&p, 256, 48000.0);
        assert_eq!(&j[..], &r[..]);
        assert!(j[128..].iter().all(|v| *v == 48.0f32), "{}", j[200]);
    }
}

/// `tabreceive~` over a read-only table (pd modes) in a patch the control layer lowers: a run-time queue drives its
/// gain, a message into it is refused by name, hvcc mode keeps its refusal (the codegen-only tests are in
/// `crates/pdlang-codegen/src/lower/eval/tabreceive_cycle239_tests.rs`).
mod tabreceive_cycle239 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
    const POINTS: usize = 40;

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let text = format!("#N canvas 0 0 400 300 10;\n{}", body);
        let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
        p.compat = mode;
        p
    }

    /// The table `tt` of 40 points 0.25, 0.5, ... as a graph sub-patch.
    fn table() -> String {
        let v: Vec<String> = (1..=POINTS)
            .map(|i| format!("{}", i as f32 * 0.25))
            .collect();
        format!(
            "#N canvas 0 0 1 1 (subpatch) 0;\n#X array tt {POINTS} float 0;\n#A 0 {};\n#X restore 0 0 graph;\n",
            v.join(" ")
        )
    }

    /// `tabreceive~ tt` (0) times a `sig~` (5) a counter drives through a `metro` (loadbang 1, metro 2, `f` 3,
    /// `+ 1` 4), into `dac~` (7); the table last.
    fn gained() -> String {
        format!(
            "#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1.37;\n#X obj 0 0 f;\n\
             #X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n{}\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
             #X connect 3 0 5 0;\n#X connect 0 0 6 0;\n#X connect 5 0 6 1;\n#X connect 6 0 7 0;\n",
            table()
        )
    }

    fn queue(p: &Patch) -> QueuePlan {
        ControlPlan::build(&desugar_gui(p))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples at 48 kHz (host blocks of 64).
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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// A `tabreceive~` beside a run-time queue lowers in both pd modes: the whole graph's output is the table's
    /// 64-sample window times the gain the queue's reference machine computes for the `sig~`, every bit.
    #[test]
    fn a_tabreceive_beside_run_time_control_lowers_in_both_pd_modes() {
        for m in PD_MODES {
            let p = pt(&gained(), m);
            let q = queue(&p);
            let c = q
                .sig_cells
                .iter()
                .find(|(n, _)| *n == 5)
                .map(|(_, c)| *c)
                .expect("a queue-driven sig~");
            let gain = q.run_cell(48000.0, 512, c).0;
            let want: Vec<f32> = (0..512)
                .map(|j| {
                    let t = j % 64;
                    let v = if t < POINTS {
                        (t + 1) as f32 * 0.25
                    } else {
                        0.0
                    };
                    v * gain[j]
                })
                .collect();
            let got = jit(&p, 512);
            assert!(gain.iter().any(|g| *g != 0.0), "{:?}: the gain moves", m);
            assert_eq!(
                got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "{:?}",
                m
            );
        }
    }

    /// A message into `tabreceive~` (its only method is `set`) is refused by the control layer, naming it.
    #[test]
    fn a_message_into_it_is_refused_by_name() {
        for body in [
            "#X msg 0 0 set tt;\n",
            "#X msg 0 0 3;\n",
            "#X msg 0 0 bang;\n",
        ] {
            let text = format!(
                "#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n{body}{}#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n",
                table()
            );
            for m in PD_MODES {
                let e = ControlPlan::build(&desugar_gui(&pt(&text, m))).expect_err("refused");
                assert!(
                    e.contains("`tabreceive~` (node 0) inlet 0")
                        && e.contains("its only method is `set`"),
                    "{:?} {}: {}",
                    m,
                    body,
                    e
                );
            }
        }
    }

    /// hvcc mode rejects the class as it did: the control layer passes it on and the signal walk refuses it ("driven
    /// by `tabreceive~`", which the driver prints as an unsupported object class).
    #[test]
    fn hvcc_mode_keeps_its_refusal_through_the_whole_lowering() {
        let p = pt(&gained(), CompatMode::Hvcc);
        let ctx = inkwell::context::Context::create();
        let e = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &p, None)
            .expect_err("refused");
        assert!(
            e.contains("node 6 inlet 0 is driven by `tabreceive~`, expected osc~/phasor~/sig~"),
            "{}",
            e
        );
    }
}

/// `tabsend~` over a table only `tabreceive~` reads (pd modes) in a patch the control layer lowers: a run-time queue
/// drives the sender's input sample by sample, in both DSP orders; a message into it is refused by name, hvcc mode keeps
/// its refusal (the codegen-only tests are in `crates/pdlang-codegen/src/lower/eval/tabsend_cycle240_tests.rs`).
mod tabsend_cycle240 {
    use crate::control::*;
    use crate::pdparse::CompatMode;
    use crate::pdparse::Patch;

    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
    const POINTS: usize = 40;

    fn pt(body: &str, mode: CompatMode) -> Patch {
        let text = format!("#N canvas 0 0 400 300 10;\n{}", body);
        let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
        p.compat = mode;
        p
    }

    /// The table `tt` of 40 points 0.25, 0.5, ... as a graph sub-patch.
    fn table() -> String {
        let v: Vec<String> = (1..=POINTS)
            .map(|i| format!("{}", i as f32 * 0.25))
            .collect();
        format!(
            "#N canvas 0 0 1 1 (subpatch) 0;\n#X array tt {POINTS} float 0;\n#A 0 {};\n#X restore 0 0 graph;\n",
            v.join(" ")
        )
    }

    /// A counter a `metro` drives (loadbang, metro 1.37, `f`, `+ 1`) into a `sig~` into `tabsend~ tt`, and `tabreceive~
    /// tt` into `dac~`; the table last. The receiver is created first (the sender runs first) or last (the receiver
    /// runs first). Returns the text and the `sig~`'s node.
    fn counter_pair(sender_first: bool) -> (String, usize) {
        let chain =
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1.37;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                     #X obj 0 0 sig~;\n#X obj 0 0 tabsend~ tt;\n";
        let rx = "#X obj 0 0 tabreceive~ tt;\n";
        let (nodes, edges, sig) = if sender_first {
            // 0 tabreceive~, 1 loadbang, 2 metro, 3 f, 4 + 1, 5 sig~, 6 tabsend~, 7 dac~
            (
                format!("{rx}{chain}"),
                "#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
                 #X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 0 0 7 0;\n",
                5,
            )
        } else {
            // 0 loadbang, 1 metro, 2 f, 3 + 1, 4 sig~, 5 tabsend~, 6 tabreceive~, 7 dac~
            (
                format!("{chain}{rx}"),
                "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                 #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n",
                4,
            )
        };
        (format!("{nodes}#X obj 0 0 dac~;\n{}{edges}", table()), sig)
    }

    fn queue(p: &Patch) -> QueuePlan {
        ControlPlan::build(&desugar_gui(p))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan")
    }

    /// dac~ channel 0 of the JIT'd ctx module of `p` over `n` samples at 48 kHz (host blocks of 64).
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
        type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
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
            let o = out.as_mut_ptr();
            unsafe { proc_.call(cp, [o, o.wrapping_add(64)].as_ptr(), 64) };
            l.extend_from_slice(&out[..64]);
        }
        l.truncate(n);
        l
    }

    /// A `tabsend~` and a `tabreceive~` beside a run-time queue lower in both pd modes and both DSP orders: the output at
    /// sample `j` of a tick is the `sig~` value the queue's reference machine computes for this sample (sender first) or
    /// for the same place of the previous tick (the table's own point on the first tick), every bit.
    #[test]
    fn a_pair_beside_run_time_control_lowers_in_both_pd_modes_and_orders() {
        for m in PD_MODES {
            for sender_first in [true, false] {
                let (text, sig) = counter_pair(sender_first);
                let p = pt(&text, m);
                let q = queue(&p);
                let c = q
                    .sig_cells
                    .iter()
                    .find(|(n, _)| *n == sig)
                    .map(|(_, c)| *c)
                    .expect("a queue-driven sig~");
                let x = q.run_cell(48000.0, 512, c).0;
                let want: Vec<f32> = (0..512)
                    .map(|j| {
                        let t = j % 64;
                        if t >= POINTS {
                            0.0
                        } else if sender_first {
                            x[j]
                        } else if j < 64 {
                            (t + 1) as f32 * 0.25
                        } else {
                            x[j - 64]
                        }
                    })
                    .collect();
                let got = jit(&p, 512);
                assert!(x.iter().any(|g| *g != 0.0), "{:?}: the input moves", m);
                assert_eq!(
                    got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                    want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                    "{:?} sender_first {}",
                    m,
                    sender_first
                );
            }
        }
    }

    /// A message into `tabsend~` (a `set` re-targets it, a float is its scalar input) is refused by the control layer,
    /// naming it.
    #[test]
    fn a_message_into_it_is_refused_by_name() {
        for body in [
            "#X msg 0 0 set tt;\n",
            "#X msg 0 0 3;\n",
            "#X msg 0 0 bang;\n",
        ] {
            let text = format!(
                "#X obj 0 0 osc~;\n#X obj 0 0 tabsend~ tt;\n{body}{}#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n",
                table()
            );
            for m in PD_MODES {
                let e = ControlPlan::build(&desugar_gui(&pt(&text, m))).expect_err("refused");
                assert!(
                    e.contains("`tabsend~` (node 1) inlet 0")
                        && e.contains("a message into `tabsend~` is not lowered"),
                    "{:?} {}: {}",
                    m,
                    body,
                    e
                );
            }
        }
    }

    /// hvcc mode rejects the class as it did: the control layer passes it on and the class check refuses it.
    #[test]
    fn hvcc_mode_keeps_its_refusal_through_the_whole_lowering() {
        let (text, _) = counter_pair(true);
        let p = pt(&text, CompatMode::Hvcc);
        let ctx = inkwell::context::Context::create();
        let e = crate::lower::build_ctx_module_from_graph_seeded(&ctx, "t", &p, None)
            .expect_err("refused");
        assert!(
            e.contains("`tabreceive~`") || e.contains("`tabsend~`"),
            "{}",
            e
        );
    }
}
