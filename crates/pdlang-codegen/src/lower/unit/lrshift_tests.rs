//! `lrshift~` inside a reblocked canvas (`lower/unit/lrshift.rs`): the emitted kernel against a Rust model of Pd's
//! `leftshift_perform` / `rightshift_perform` over the window (left, right, 0, clamped), and a region holding one,
//! bit for bit against the same region with `lrshift~ 0` (the window itself) shifted by the model. The gated probes
//! against libpd are rows `p331*` (`tests/cases/vanobj.mk`, and the transform rows in `tests/cases/blockunit.mk`).
use super::super::super::build_ctx_module_from_graph_seeded;
use super::super::unit_tests::{bits, HEAD, MODES, SR};
use super::super::{KernelFloat, UnitCall};
use super::{clamped, lrshift_body};
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::{AddressSpace, OptimizationLevel};
use pdlang_front::pdparse::CompatMode;

/// Pd's kernel on the vector `x` (its length is the block length) for the creation argument `shift`.
fn model(x: &[f32], shift: i64) -> Vec<f32> {
    let n = x.len();
    let s = shift.clamp(-(n as i64), n as i64);
    let mut out = vec![0f32; n];
    if s >= 0 {
        let s = s as usize;
        out[..n - s].copy_from_slice(&x[s..]);
    } else {
        let s = (-s) as usize;
        out[s..].copy_from_slice(&x[..n - s]);
    }
    out
}

/// JIT the body of `lrshift~ shift` over `x.len()` samples and run it on `x`.
fn run(x: &[f32], shift: i64) -> Vec<f32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = ctx.create_module("k");
    let builder = ctx.create_builder();
    let ptr = ctx.ptr_type(AddressSpace::default());
    let f = m.add_function(
        "kernel",
        ctx.void_type().fn_type(&[ptr.into(), ptr.into()], false),
        None,
    );
    builder.position_at_end(ctx.append_basic_block(f, "entry"));
    let p = |i: u32| f.get_nth_param(i).unwrap().into_pointer_value();
    lrshift_body(
        &UnitCall {
            ctx: &ctx,
            module: &m,
            builder: &builder,
            float: KernelFloat::F64,
            n: x.len(),
            scratch: None,
            ins: &[p(0)],
            outs: &[p(1)],
        },
        shift,
    );
    builder.build_return(None).unwrap();
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type K = unsafe extern "C" fn(*const f32, *mut f32);
    let k = unsafe { ee.get_function::<K>("kernel") }.unwrap();
    let mut out = vec![f32::NAN; x.len()];
    unsafe { k.call(x.as_ptr(), out.as_mut_ptr()) };
    out
}

#[test]
fn the_kernel_is_pds_shift_over_the_window() {
    for n in [64usize, 256, 512, 1024, 2048] {
        let x: Vec<f32> = (0..n).map(|i| (i as f32 * 0.37).sin() + i as f32).collect();
        let k = n as i64;
        for shift in [
            0,
            1,
            -1,
            7,
            -7,
            k - 1,
            -(k - 1),
            k,
            -k,
            k + 5,
            -k - 5,
            100_000,
        ] {
            assert_eq!(
                bits(&run(&x, shift)),
                bits(&model(&x, shift)),
                "n {} shift {}",
                n,
                shift
            );
        }
    }
    assert_eq!(clamped(-1029, 1024), -1024);
    assert_eq!(clamped(3, 1024), 3);
}

/// JIT the ctx module of the file text `text` and render `n` frames in one call: the left channel.
fn render(text: &str, mode: CompatMode, n: usize) -> Vec<f32> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("builds");
    m.verify().expect("verifies");
    // The box is still one of the patch's C external instances, created at init (its number is shared with the queue's
    // `ExtCall`), but nothing performs it: the region runs the emitted kernel.
    let ir = m.print_to_string().to_string();
    assert!(
        !ir.contains("@pdlang_ext_perform("),
        "the externals runtime performs it"
    );
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    // The runtime's entries that create it and its ABI version symbol (`pdlang_extrt_abi_<N>`), which the JIT does not
    // link: each a no-op here.
    extern "C" fn extrt_stub() -> i32 {
        0
    }
    for f in m.get_functions() {
        let name = f.get_name().to_string_lossy().into_owned();
        if f.count_basic_blocks() == 0
            && (name.starts_with("pdlang_ext") || name.ends_with("_setup"))
        {
            ee.add_global_mapping(&f, extrt_stub as *const () as usize);
        }
    }
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    let mut out = vec![0f32; 2 * n];
    unsafe { proc_.call(cp, out.as_mut_ptr(), n as i32) };
    out[..n].to_vec()
}

/// `osc~ 1234 -> pd r -> dac~`, the canvas `inlet~ -> lrshift~ ARG -> outlet~` reblocked by `block~ N 1`.
fn region(n: usize, arg: &str) -> String {
    format!(
        "{}#X obj 10 10 osc~ 1234;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 lrshift~ {};\n\
         #X obj 10 70 outlet~;\n#X obj 100 10 block~ {} 1;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 10 50 pd r;\n#X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        HEAD, arg, n
    )
}

#[test]
fn a_region_shifts_each_window() {
    // The region runs every `N / 64` ticks over the window of the last `N` input samples and writes it to its output
    // `N` samples at a time, so with `lrshift~ 0` output sample `k N + j` is sample `j` of window `k`: shifting each
    // such run of `N` by the model is the region with `lrshift~ S`.
    for mode in MODES {
        for n in [256usize, 512, 1024] {
            let len = 6 * n;
            let base = render(&region(n, "0"), mode, len);
            assert!(base.iter().any(|x| *x != 0.0), "{:?} n {}: silent", mode, n);
            let k = n as i64;
            for (arg, shift) in [
                ("1", 1),
                ("-1", -1),
                ("3.9", 3),
                ("-3.9", -3),
                (&*k.to_string(), k),
                (&*(-k - 5).to_string(), -k - 5),
            ] {
                let want: Vec<f32> = base.chunks(n).flat_map(|w| model(w, shift)).collect();
                let got = render(&region(n, arg), mode, len);
                assert_eq!(
                    bits(&got),
                    bits(&want),
                    "{:?} n {} lrshift~ {}",
                    mode,
                    n,
                    arg
                );
            }
        }
    }
}
