use super::abi::test_proc::PlanarProcIn;
use super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::diag::Diag;

type InitFn = unsafe extern "C" fn(*mut u8, f64);
type NumFn = unsafe extern "C" fn() -> i32;

fn patch(t: &str) -> Patch {
    pdparse::parse_patch(t).expect("parses")
}

fn ctx_mod<'c>(c: &'c Context, t: &str) -> Result<Module<'c>, Diag> {
    build_ctx_module_from_graph_seeded(c, "pdlang_graph", &patch(t), None)
}

/// Run `blocks` blocks of `n` with the NON-interleaved input `inp(ch, sample)` for `nin` channels.
fn run(
    t: &str,
    nin: usize,
    n: usize,
    blocks: usize,
    inp: &dyn Fn(usize, usize) -> f32,
) -> Vec<f32> {
    let c = Context::create();
    let m = ctx_mod(&c, t).expect("lowers");
    Target::initialize_native(&InitializationConfig::default()).expect("native");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr = PlanarProcIn::get(&ee).unwrap();
    let ni = unsafe { ee.get_function::<NumFn>("pdlang_num_inputs") }.unwrap();
    assert_eq!(unsafe { ni.call() } as usize, nin);
    let mut st = vec![0u128; 64];
    unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
    let mut out_all = Vec::new();
    for b in 0..blocks {
        let mut i = vec![0f32; nin * n];
        for ch in 0..nin {
            for j in 0..n {
                i[ch * n + j] = inp(ch, b * n + j);
            }
        }
        let mut o = vec![0f32; 2 * n];
        unsafe {
            pr.call(
                st.as_mut_ptr() as *mut u8,
                i.as_ptr(),
                nin,
                o.as_mut_ptr(),
                n as i32,
            )
        };
        out_all.extend_from_slice(&o);
    }
    out_all
}

#[test]
fn adc_channels_rules() {
    let n = |t: &str| patch(t).nodes[0].clone();
    let one = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~";
    assert_eq!(
        adc_channels(&n(&format!("{};\n", one))).unwrap(),
        vec![1, 2]
    );
    assert_eq!(adc_channels(&n(&format!("{} 3;\n", one))).unwrap(), vec![3]);
    assert_eq!(
        adc_channels(&n(&format!("{} 2 1;\n", one))).unwrap(),
        vec![2, 1]
    );
    assert!(adc_channels(&n(&format!("{} 1.5;\n", one)))
        .unwrap_err()
        .text()
        .contains("not an integer"));
    assert!(adc_channels(&n(&format!("{} 0;\n", one)))
        .unwrap_err()
        .text()
        .contains("outside 1..64"));
    // hvcc numInputBuffers = max over every adc~, connected or not.
    let p = patch("#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X obj 0 0 adc~ 4;\n#X connect 0 0 1 0;\n");
    assert_eq!(adc_num_inputs(&p).unwrap(), 4);
    let q =
        patch("#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n");
    assert_eq!(adc_num_inputs(&q).unwrap(), 0);
}

const PASS: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";

#[test]
fn adc_ctx_exports_process_in_and_render_keeps_its_refusal() {
    let c = Context::create();
    let m = ctx_mod(&c, PASS).unwrap();
    // Every ctx object defines both process entry points and `pdlang_num_inputs`.
    assert!(m.get_function("pdlang_process").is_some());
    assert!(m.get_function("pdlang_process_in").is_some());
    assert!(m.get_function("pdlang_num_inputs").is_some());
    let e = build_module_from_graph_seeded(&c, "r", &patch(PASS), None)
        .err()
        .unwrap();
    assert!(e.text().contains("is driven by `adc~`"), "{}", e);
    // A patch without adc~ defines them too (`pdlang_process_in` forwards, `pdlang_num_inputs` is 0,
    // `process_stub_of_each_kind_matches_the_real_entry_point`).
    let m2 = ctx_mod(
        &c,
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n",
    )
    .unwrap();
    assert!(m2.get_function("pdlang_process").is_some());
    assert!(
        m2.get_function("pdlang_process_in").is_some()
            && m2.get_function("pdlang_num_inputs").is_some()
    );
    // An incoming edge into adc~ is refused (hvcc's adc has no inlet).
    let bad = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    assert!(ctx_mod(&c, bad)
        .err()
        .unwrap()
        .text()
        .contains("adc~ (node 1) has an incoming connection"));
}

#[test]
fn adc_passthrough_bits_and_minus_zero() {
    // L = in ch 0, R = in ch 1, through the dac~'s `x + 0.0` (-0.0 -> +0.0); 3 blocks of 5.
    let v = |ch: usize, i: usize| {
        if i == 3 {
            -0.0
        } else {
            (ch * 100 + i) as f32 * 0.5 - 7.0
        }
    };
    let o = run(PASS, 2, 5, 3, &v);
    for b in 0..3 {
        for j in 0..5 {
            let i = b * 5 + j;
            let want = |ch: usize| (v(ch, i) + 0.0).to_bits();
            assert_eq!(o[b * 10 + j].to_bits(), want(0), "L {}", i);
            assert_eq!(o[b * 10 + 5 + j].to_bits(), want(1), "R {}", i);
        }
    }
    assert_eq!(o[3].to_bits(), 0.0f32.to_bits());
}

#[test]
fn adc_channel_map_and_missing_channel_count() {
    // `adc~ 2 3` -> numInputs 3; L = channel 2, R = channel 3.
    let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 2 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n";
    let v = |ch: usize, i: usize| (ch * 10 + i) as f32;
    let o = run(t, 3, 4, 2, &v);
    assert_eq!(&o[0..4], &[10.0, 11.0, 12.0, 13.0]);
    assert_eq!(&o[4..8], &[20.0, 21.0, 22.0, 23.0]);
    assert_eq!(&o[8..12], &[14.0, 15.0, 16.0, 17.0]);
}

#[test]
fn adc_in_place_host_is_safe() {
    // An OWL host passes the same buffers as input and output: in[0] == out[0] and
    // in[1] == out[1] must work although the patch swaps the channels.
    let c = Context::create();
    let m = ctx_mod(&c, "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X connect 0 1 1 0;\n#X connect 0 0 1 1;\n").unwrap();
    Target::initialize_native(&InitializationConfig::default()).expect("native");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr = PlanarProcIn::get(&ee).unwrap();
    let mut st = vec![0u128; 4];
    unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
    let mut l: Vec<f32> = (1..=4).map(|k| k as f32).collect();
    let mut r: Vec<f32> = (5..=8).map(|k| k as f32).collect();
    let (lp, rp) = (l.as_mut_ptr(), r.as_mut_ptr());
    unsafe { pr.call_chans(st.as_mut_ptr() as *mut u8, &[lp, rp], &[lp, rp], 4) };
    // swapped channels, read before written per sample
    assert_eq!(l, vec![5.0, 6.0, 7.0, 8.0]);
    assert_eq!(r, vec![1.0, 2.0, 3.0, 4.0]);
}

/// The ctx ABI's process entry points take pointer arrays: `pdlang_process(ptr ctx, ptr out, i32 n)` and
/// `pdlang_process_in(ptr ctx, ptr in, ptr out, i32 n)`, where `out` / `in` point at channel pointers; every
/// patch exports both.
#[test]
fn process_entry_points_take_channel_pointer_arrays() {
    let c = Context::create();
    let ptr = c.ptr_type(inkwell::AddressSpace::default());
    let i32t = c.i32_type();
    let with_in = ctx_mod(&c, "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 1 2;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n").unwrap();
    let no_in = ctx_mod(&c, "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n").unwrap();
    fn params<'c>(m: &Module<'c>, name: &str) -> Vec<inkwell::types::BasicMetadataTypeEnum<'c>> {
        let f = m
            .get_function(name)
            .unwrap_or_else(|| panic!("{} exported", name));
        assert!(
            f.get_type().get_return_type().is_none(),
            "{} returns void",
            name
        );
        f.get_type().get_param_types()
    }
    assert_eq!(
        params(&with_in, "pdlang_process_in"),
        vec![ptr.into(), ptr.into(), ptr.into(), i32t.into()]
    );
    assert_eq!(
        params(&with_in, "pdlang_process"),
        vec![ptr.into(), ptr.into(), i32t.into()]
    );
    assert_eq!(
        params(&no_in, "pdlang_process"),
        vec![ptr.into(), ptr.into(), i32t.into()]
    );
    assert_eq!(
        params(&no_in, "pdlang_process_in"),
        vec![ptr.into(), ptr.into(), ptr.into(), i32t.into()]
    );
}

/// The process entry point a patch does not need is a call into the one it does: `pdlang_process` of an `adc~`
/// patch renders exactly what `pdlang_process_in` renders with silent inputs (and writes both channels, over
/// garbage), `pdlang_process_in` of a patch without one renders exactly what `pdlang_process` renders, whatever
/// `in` holds. Each patch renders in two ctxs side by side, one per entry point, over several calls.
#[test]
fn process_stub_of_each_kind_matches_the_real_entry_point() {
    use super::abi::test_proc::PlanarProc;
    // adc~ -> lop~ (state across calls) -> dac~ L; an osc~ on R, so silence in still renders a tone.
    let adc = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 1 2 3;\n#X obj 0 0 lop~ 300;\n#X obj 0 0 osc~ 330;\n\
               #X obj 0 0 +~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n\
               #X connect 2 0 3 1;\n#X connect 3 0 4 0;\n#X connect 0 2 4 1;\n";
    let osc =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 lop~ 500;\n#X obj 0 0 dac~;\n\
               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 2 1;\n";
    Target::initialize_native(&InitializationConfig::default()).expect("native");
    for (text, nin) in [(adc, 3usize), (osc, 0)] {
        let c = Context::create();
        let m = ctx_mod(&c, text).unwrap();
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let ni = unsafe { ee.get_function::<NumFn>("pdlang_num_inputs") }.unwrap();
        assert_eq!(unsafe { ni.call() } as usize, nin);
        let pr = PlanarProc::get_any(&ee).unwrap();
        let pi = PlanarProcIn::get(&ee).unwrap();
        let mut sa = vec![0u128; 64];
        let mut sb = vec![0u128; 64];
        unsafe { init.call(sa.as_mut_ptr() as *mut u8, 48000.0) };
        unsafe { init.call(sb.as_mut_ptr() as *mut u8, 48000.0) };
        let mut audible = false;
        for n in [64usize, 17, 128, 1] {
            // Through `pdlang_process`, over garbage.
            let mut oa = vec![f32::from_bits(0x7fc0_1234); 2 * n];
            unsafe { pr.call(sa.as_mut_ptr() as *mut u8, oa.as_mut_ptr(), n as i32) };
            // Through `pdlang_process_in`: silence for the adc~ patch, noise the osc~ patch must ignore.
            let fill = if nin > 0 { 0.0 } else { 0.75 };
            let inp = vec![fill; nin.max(2) * n];
            let mut ob = vec![0f32; 2 * n];
            unsafe {
                pi.call(
                    sb.as_mut_ptr() as *mut u8,
                    inp.as_ptr(),
                    nin.max(2),
                    ob.as_mut_ptr(),
                    n as i32,
                )
            };
            let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&oa), bits(&ob), "nin {} n {}", nin, n);
            audible |= oa.iter().any(|x| *x != 0.0);
        }
        assert!(audible, "nin {}: audible", nin);
    }
}

/// The channel pointers `out[0]`, `out[1]` and each `in[c]` are loaded once, in the entry block: every
/// load whose address is the `out` / `in` parameter (or a `getelementptr` off it) sits in the entry block,
/// none in the sample loop, and there are exactly 2 of `out` and `pdlang_num_inputs()` of `in`.
#[test]
fn channel_pointers_load_in_the_entry_block_only() {
    use inkwell::values::{AnyValue, BasicValueEnum, InstructionOpcode, InstructionValue};
    let c = Context::create();
    let cases = [
        ("#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 1 2;\n#X obj 0 0 lop~ 500;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 1 2 1;\n", "pdlang_process_in", 2),
        ("#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 lop~ 500;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n", "pdlang_process", 0),
    ];
    fn op0<'c>(i: InstructionValue<'c>) -> Option<BasicValueEnum<'c>> {
        i.get_operand(0).and_then(|e| e.value())
    }
    for (t, name, nin) in cases {
        let m = ctx_mod(&c, t).unwrap();
        let f = m.get_function(name).unwrap();
        let np = f.count_params() as usize;
        // (parameter, the loads expected from it): `in` is param 1 of `pdlang_process_in`, `out` the one before `n`.
        let mut arrays = vec![(f.get_nth_param(np as u32 - 2).unwrap(), 2usize)];
        if nin > 0 {
            arrays.push((f.get_nth_param(1).unwrap(), nin));
        }
        let entry = f.get_first_basic_block().unwrap();
        let insts: Vec<(bool, InstructionValue)> = f
            .get_basic_block_iter()
            .flat_map(|bb| {
                std::iter::successors(bb.get_first_instruction(), |i| i.get_next_instruction())
                    .map(move |i| (bb == entry, i))
            })
            .collect();
        for (arr, want) in arrays {
            // The array itself and every address computed from it.
            let mut from_arr: Vec<BasicValueEnum> = vec![arr];
            for (_, i) in &insts {
                if i.get_opcode() == InstructionOpcode::GetElementPtr
                    && op0(*i).is_some_and(|b| from_arr.contains(&b))
                {
                    from_arr.push(BasicValueEnum::PointerValue(
                        (*i).try_into().expect("a gep is a pointer"),
                    ));
                }
            }
            let at: Vec<bool> = insts
                .iter()
                .filter(|(_, i)| {
                    i.get_opcode() == InstructionOpcode::Load
                        && op0(*i).is_some_and(|a| from_arr.contains(&a))
                })
                .map(|(e, _)| *e)
                .collect();
            assert_eq!(at, vec![true; want], "{}: {}", name, f.print_to_string());
        }
    }
}

#[test]
fn adc_with_static_control_part_lowers() {
    // adc~ is not on control.rs's host-input refusal list (it has no control let).
    let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    let c = Context::create();
    assert!(ctx_mod(&c, t).is_ok());
}
