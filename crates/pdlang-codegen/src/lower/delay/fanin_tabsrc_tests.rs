//! A signal fan-in in a patch that also holds a table reader (`tabreceive~`, `tabread4~`, `tabread~`, `tabosc4~`,
//! `tabplay~`) or an `adc~`: under `-fcompat=libpd` / `pdlang` the sum adds in Pd's DSP chain order
//! (`resolve::pd_fanin_order` from `pd_dsp_order`), which knows those classes as ordinary ugens of the sort
//! (docs/DESIGN-delay.md section 12). Three `sig~` sources into one inlet cancel exactly in one order: Pd schedules the
//! sources newest first, `(0.5 + -1e8) + 1e8 = 0`, where the connection order `(1e8 + -1e8) + 0.5` is 0.5. The renders
//! against libpd: the `peu_*` rows of `tests/cases/eutick.mk`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

const TABLE: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array peu_t 67 float 0;\n\
                     #X coords 0 1 67 -1 200 140 1 0 0;\n#X restore 300 10 graph;\n";

/// A patch: box 0 the table, boxes 1-3 `sig~ 1e8`, `sig~ -1e8`, `sig~ 0.5` wired in that order into `clip~` (box 4,
/// a pass-through) -> `dac~` (box 5) left; then `reader`'s boxes from box 6 on, their last box into the `dac~`'s
/// right inlet, `wires` the reader's own connections (box numbers as written).
fn patch(reader: &[&str], wires: &str) -> String {
    let mut t = String::from("#N canvas 0 0 450 300 10;\n");
    t.push_str(TABLE);
    t.push_str(
        "#X obj 10 10 sig~ 1e+08;\n#X obj 80 10 sig~ -1e+08;\n#X obj 160 10 sig~ 0.5;\n\
         #X obj 10 50 clip~ -1e+09 1e+09;\n#X obj 10 90 dac~;\n",
    );
    for r in reader {
        t.push_str(&format!("#X obj 200 50 {r};\n"));
    }
    let last = 5 + reader.len();
    t.push_str(&format!(
        "#X connect 1 0 4 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n{wires}\
         #X connect {last} 0 5 1;\n"
    ));
    t
}

fn loaded(text: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = pdlang_front::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

/// The left channel of the second 64-frame block of `p`'s ctx module at 48 kHz.
fn left(p: &Patch) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("builds");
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
    let mut out = vec![0f32; 2 * 64];
    unsafe { init.call(cp, 48000.0) };
    for _ in 0..2 {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
    }
    out.truncate(64);
    out
}

/// The readers, each with its own wires (box 6 is the first reader box).
const READERS: [(&[&str], &str); 5] = [
    (&["tabreceive~ peu_t"], ""),
    (&["sig~ 3", "tabread4~ peu_t"], "#X connect 6 0 7 0;\n"),
    (&["sig~ 3", "tabread~ peu_t"], "#X connect 6 0 7 0;\n"),
    (&["tabosc4~ peu_t"], ""),
    (&["tabplay~ peu_t"], ""),
];

#[test]
fn fanin_beside_a_table_reader_adds_in_pds_chain_order() {
    for (reader, wires) in READERS {
        let text = patch(reader, wires);
        for mode in PD_MODES {
            let p = loaded(&text, mode);
            assert!(
                crate::lower::delay::pd_dsp_order(&p).is_some(),
                "{reader:?} {mode:?}: Pd's order is modelled"
            );
            let out = left(&p);
            assert!(
                out.iter().all(|x| *x == 0.0),
                "{reader:?} {mode:?}: Pd's order sums to 0, got {:?}",
                &out[..4]
            );
        }
    }
}

/// An `adc~` is an ordinary source of the sort: the patch's order is modelled with it.
#[test]
fn adc_is_a_source_of_the_order() {
    let text = patch(&["adc~"], "");
    for mode in PD_MODES {
        let p = loaded(&text, mode);
        let ord = crate::lower::delay::pd_dsp_order(&p).expect("modelled");
        // the sources are scheduled newest first: the adc~ (box 6), then sig~ 0.5, -1e8, 1e8
        let pos = |n: usize| {
            ord.iter()
                .position(|x| *x == NodeId::new(n))
                .expect("scheduled")
        };
        assert!(
            pos(6) < pos(3) && pos(3) < pos(2) && pos(2) < pos(1),
            "{mode:?}: {ord:?}"
        );
    }
}

/// The first left sample of one 64-frame block of `p` with input channel 0 all `i0` and channel 1 all `i1`.
fn first_left_with_input(p: &Patch, i0: f32, i1: f32) -> f32 {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr = crate::lower::abi::test_proc::PlanarProcIn::get(&ee).unwrap();
    let mut st = vec![0u128; 64];
    let mut inp = vec![i0; 64];
    inp.extend(std::iter::repeat_n(i1, 64));
    let mut out = vec![0f32; 2 * 64];
    unsafe {
        init.call(st.as_mut_ptr() as *mut u8, 48000.0);
        pr.call(
            st.as_mut_ptr() as *mut u8,
            inp.as_ptr(),
            2,
            out.as_mut_ptr(),
            64,
        );
    }
    out[0]
}

/// A `dac~` inlet fed by `adc~` outlet 0, a `*~ 0.5` of `sig~ -2` and `adc~` outlet 1, in that file order, the `*~`
/// before the `adc~` in object order (hvcc's generated C for it: `__hv_fma_f(-2, 0.5, I0); __hv_add_f(.., I1)`). With
/// I0 = 1, I1 = 1e-8: hvcc mode keeps hvcc's reduce order, `fma(-2, 0.5, I0) + I1 = 1e-8`; the pd modes add as Pd's
/// sort walks the connections (`ugen_doit`: the `adc~`, the newest source, first, its outlets in order, then the `sig~`
/// -> `*~`): `(I0 + I1) + -1 = 0`.
#[test]
fn adc_fanin_adds_in_each_modes_order() {
    let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ -2;\n#X obj 0 0 *~ 0.5;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n\
             #X connect 2 0 3 0;\n#X connect 1 0 3 0;\n#X connect 0 0 1 0;\n#X connect 2 1 3 0;\n";
    let hv = first_left_with_input(&loaded(t, CompatMode::Hvcc), 1.0, 1e-8);
    assert_eq!(
        hv.to_bits(),
        ((-2.0f32).mul_add(0.5, 1.0) + 1e-8f32).to_bits()
    );
    for mode in PD_MODES {
        let pd = first_left_with_input(&loaded(t, mode), 1.0, 1e-8);
        assert_eq!(
            pd.to_bits(),
            ((1.0f32 + 1e-8f32) + -1.0f32).to_bits(),
            "{mode:?}"
        );
        assert_eq!(pd, 0.0, "{mode:?}");
    }
}
