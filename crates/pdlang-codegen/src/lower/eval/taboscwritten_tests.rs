//! A pd-mode `tabosc4~` whose frequency inlet takes only messages, over a
//! table a message-driven `tabwrite~` writes, in Pd's readers-first DSP order: it lowers in both pd modes and reads
//! the writer's run-time table (the JIT against the scalar models `tabosc_ref_tick` / `tabw_ref_tick`); Pd's DSP
//! order places it as a source at its own place (the inserted `sig~ 0` is no Pd object); writer first stays refused;
//! hvcc mode keeps its refusal.
use super::tabsig::*;
use crate::lower::*;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];
const TICKS: usize = 8;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn build(text: &str, mode: pdparse::CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).map(|_| ())
}

/// Both dac~ channels of `text` in `mode` over `TICKS` ticks, one 64-sample process call each (48 kHz).
fn run(text: &str, mode: pdparse::CompatMode) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pp(text, mode);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for _ in 0..TICKS {
        let mut out = vec![0f32; 2 * 64];
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (l, r)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// Readers first: `tabosc4~ t` (node 4, its float 900 from a loadbang message) is created after the writer's source
/// `phasor~ 700` (node 1), so Pd's sort (newest first) reaches it first. dac~ left: the reader; right: the writer's
/// input. A loadbang bang records the table in tick 0.
const READERS_FIRST: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 phasor~ 700;\n\
     #X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t 35;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n#X msg 0 0 900;\n\
     #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 1 0 5 1;\n#X connect 0 0 6 0;\n#X connect 6 0 4 0;\n\
     #X connect 4 0 5 0;\n";

/// Writer first (as probe r148d_float_written): the `tabosc4~` (node 2) is created before
/// the writer's source `phasor~ 5` (node 5), so Pd's sort runs the writer's chain first.
const WRITER_FIRST: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 300;\n\
     #X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 metro 10;\n#X obj 0 0 phasor~ 5;\n#X obj 0 0 tabwrite~ t;\n\
     #X obj 0 0 table t 35;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 4 0;\n\
     #X connect 4 0 6 0;\n#X connect 5 0 6 0;\n";

/// The float-driven reader of a readers-first written table lowers in both pd modes and reads the writer's run-time
/// table from the tick after the writes (Pd's readers-first rule): bit-exact vs the two scalar models.
#[test]
fn float_tabosc_reads_a_readers_first_written_table() {
    for mode in MODES {
        let (l, r) = run(READERS_FIRST, mode);
        let mut t = vec![0f32; 35];
        let mut ph = Some(0i64);
        let mut xph = 0.0f64;
        let mut want = Vec::new();
        for k in 0..TICKS {
            let blk: [f32; 64] = r[k * 64..(k + 1) * 64].try_into().unwrap();
            want.extend_from_slice(&tabosc_ref_tick(&t, 1.0 / 48000.0, &mut xph, &[900.0; 64]));
            tabw_ref_tick(&mut t, &mut ph, &blk);
        }
        assert_eq!(bits(&l), bits(&want), "{mode:?}");
        assert!(
            l[..64].iter().all(|v| *v == 0.0) && l[64..].iter().any(|v| *v != 0.0),
            "{mode:?}"
        );
    }
}

/// Pd's DSP order of the rewritten patch (the inserted `sig~ 0` in front of the `tabosc4~`): the `sig~` is in no
/// order and the `tabosc4~` is a source at its own place, before the writer when created after its source, after it
/// when created before it.
#[test]
fn inserted_sig_is_no_pd_object_in_the_order() {
    for mode in MODES {
        let p = tabosc_scalar_inlets(&pp(READERS_FIRST, mode));
        let sig = tabosc_scalar_sigs(&p);
        assert_eq!(sig.len(), 1, "{mode:?}: one inserted sig~");
        let ord = crate::lower::delay::pd_dsp_order_tab(&p).expect("modelled");
        assert!(!ord.contains(&sig[0]), "{mode:?}: {ord:?}");
        assert_eq!(
            ord,
            vec![NodeId::new(4), NodeId::new(1), NodeId::new(5), NodeId::new(2)],
            "{mode:?}: tabosc4~ first, then the writer's chain (its outlet's connections newest first)"
        );
        let p = tabosc_scalar_inlets(&pp(WRITER_FIRST, mode));
        let ord = crate::lower::delay::pd_dsp_order_tab(&p).expect("modelled");
        assert_eq!(
            ord,
            vec![
                NodeId::new(5),
                NodeId::new(6),
                NodeId::new(2),
                NodeId::new(3)
            ],
            "{mode:?}: the writer's chain first"
        );
    }
}

/// Writer first stays refused with the writer-order text in both pd modes; hvcc mode lowers the readers-first patch as
/// hvcc builds it (libs/pd/tabosc4~.pd over the table libs/pd/tabwrite~.pd writes, `hvtabosc_tests`).
#[test]
fn writer_first_float_is_refused_and_hvcc_unchanged() {
    for mode in MODES {
        let e = build(WRITER_FIRST, mode).expect_err("refused");
        assert!(
            e.text()
                .contains("Pd runs the writer before its reader (node 2)")
                && e.text()
                    .contains("evaluated for the whole tick before the reader"),
            "{mode:?}: {e}"
        );
        build(READERS_FIRST, mode).unwrap_or_else(|e| panic!("{mode:?} readers first lowers: {e}"));
    }
    build(READERS_FIRST, pdparse::CompatMode::Hvcc)
        .unwrap_or_else(|e| panic!("hvcc mode lowers: {e}"));
}
