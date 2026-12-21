//! libpd / pdlang mode: the left-inlet methods of the signal filters (`pdlang_control`'s `desugar::pd_sigmeth_inlets`):
//! the `set` of the raw filters and `samphold~`'s `set` / `reset` write the kernel's state before the next sample
//! (`sigmeth_apply`), `bp~`'s `ft1` / `ft2` (and a float into its q inlet) set its coefficients from its carriers
//! (`sigmeth_bp_coefs`), `vcf~`'s `ft1` is a float into its q inlet, and `bp~`'s / `vcf~`'s `clear` zero their state
//! (`sigmeth_clear_words`). The JIT of the ctx module against Pd's recurrences
//! (`src/d_filter.c`, `src/d_osc.c`), or against the patch Pd's method equals. The suite's `pcmsg_m_rpole` ..
//! `pcmsg_v_samphold` rows check the same against libpd, at load and from a `[delay]`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::ids::InletIdx;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const N: usize = 64 * 8;

/// Both dac~ channels of `pd` in `mode` over `N` samples (ctx ABI, 64-sample calls).
fn run(pd: &str, mode: CompatMode) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut patch = pdparse::parse_patch(pd).expect("parses");
    patch.compat = mode;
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
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    unsafe { init.call(cp, 48000.0) };
    while l.len() < N {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..128]);
    }
    (l, r)
}

/// A patch of `objs` (index = position; `msg ...` is a message box) and `conns` as `(src, outlet, dst, inlet)`.
fn pd(objs: &[&str], conns: &[(usize, usize, usize, usize)]) -> String {
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, o) in objs.iter().enumerate() {
        match o.strip_prefix("msg ") {
            Some(m) => s.push_str(&format!("#X msg {} 20 {};\n", 20 + 90 * i, m)),
            None => s.push_str(&format!("#X obj {} 20 {};\n", 20 + 90 * i, o)),
        }
    }
    for (a, o, b, i) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// `[sig~ 1]` (0) into `<obj>` (1) -> [dac~] (2), [loadbang] (3) -> [`msg`( (4) -> `<obj>`'s left inlet.
fn raw(obj: &str, msg: &str) -> String {
    let m = format!("msg {}", msg);
    pd(
        &["sig~ 1", obj, "dac~", "loadbang", &m],
        &[(0, 0, 1, 0), (1, 0, 2, 0), (3, 0, 4, 0), (4, 0, 1, 0)],
    )
}

/// `rpole~ 0.5` on a constant 1 with `set 4` at load: Pd's `last = last * coef + in` from `last = 4` (3, 2.5, ...);
/// `rzero~ 0.5` with `set 4`: `out = in - coef * last` once from `last = 4`, then from the input; `clear` writes 0.
#[test]
fn set_writes_the_real_filters_state() {
    for mode in PD_MODES {
        let (l, _) = run(&raw("rpole~ 0.5", "set 4"), mode);
        let mut last = 4.0f32;
        for (i, y) in l.iter().take(64).enumerate() {
            last = last * 0.5 + 1.0;
            assert_eq!(
                y.to_bits(),
                last.to_bits(),
                "{:?} rpole~ sample {}",
                mode,
                i
            );
        }
        let (l, _) = run(&raw("rzero~ 0.5", "set 4"), mode);
        assert_eq!(&l[..3], &[1.0 - 0.5 * 4.0, 0.5, 0.5], "{:?} rzero~", mode);
        let (l, _) = run(&raw("rzero_rev~ 0.5", "set 4"), mode);
        assert_eq!(&l[..2], &[4.0 - 0.5, 1.0 - 0.5], "{:?} rzero_rev~", mode);
        let (l, _) = run(&raw("rpole~ 0.5", "clear"), mode);
        assert_eq!(&l[..2], &[1.0, 1.5], "{:?} rpole~ clear", mode);
    }
}

/// `cpole~ 0.6 0.3` on (1, 0) with `set 0.5 0.2` at load: the first output is `1 + c * last` from that state, and the
/// imaginary part follows; a real `set 0.5` sets the imaginary state to 0.
#[test]
fn set_writes_the_complex_filters_state() {
    for mode in PD_MODES {
        let p = pd(
            &[
                "sig~ 1",
                "cpole~ 0.6 0.3",
                "dac~",
                "loadbang",
                "msg set 0.5 0.2",
            ],
            &[
                (0, 0, 1, 0),
                (1, 0, 2, 0),
                (1, 1, 2, 1),
                (3, 0, 4, 0),
                (4, 0, 1, 0),
            ],
        );
        let (l, r) = run(&p, mode);
        assert!(
            (l[0] - (1.0 + 0.6 * 0.5 - 0.3 * 0.2)).abs() < 1e-6,
            "{:?} {}",
            mode,
            l[0]
        );
        assert!(
            (r[0] - (0.6 * 0.2 + 0.3 * 0.5)).abs() < 1e-6,
            "{:?} {}",
            mode,
            r[0]
        );
        let p = pd(
            &[
                "sig~ 1",
                "czero~ 0.6 0.3",
                "dac~",
                "loadbang",
                "msg set 0.5",
            ],
            &[
                (0, 0, 1, 0),
                (1, 0, 2, 0),
                (1, 1, 2, 1),
                (3, 0, 4, 0),
                (4, 0, 1, 0),
            ],
        );
        let (l, r) = run(&p, mode);
        // czero~: `out = in - c * last`, last = (0.5, 0).
        assert!(
            (l[0] - (1.0 - 0.6 * 0.5)).abs() < 1e-6,
            "{:?} {}",
            mode,
            l[0]
        );
        assert!((r[0] - (-(0.3 * 0.5))).abs() < 1e-6, "{:?} {}", mode, r[0]);
    }
}

/// `samphold~` holding 0.7 with a control that never falls (a constant 0.1): `set 0.5` is its output until a fall;
/// `reset 0.2` makes the first sample a fall (0.1 < 0.2), so it holds 0.7 at once; without either it outputs 0.
#[test]
fn samphold_set_and_reset() {
    for mode in PD_MODES {
        let p = |msg: &str| {
            let m = format!("msg {}", msg);
            pd(
                &["sig~ 0.7", "samphold~", "dac~", "loadbang", &m, "sig~ 0.1"],
                &[
                    (0, 0, 1, 0),
                    (5, 0, 1, 1),
                    (1, 0, 2, 0),
                    (3, 0, 4, 0),
                    (4, 0, 1, 0),
                ],
            )
        };
        let (l, _) = run(&p("set 0.5"), mode);
        assert!(l.iter().all(|v| *v == 0.5), "{:?} set: {:?}", mode, &l[..4]);
        let (l, _) = run(&p("reset 0.2"), mode);
        assert!(
            l.iter().all(|v| *v == 0.7),
            "{:?} reset: {:?}",
            mode,
            &l[..4]
        );
        let (l, _) = run(&p("reset"), mode);
        assert!(
            l.iter().all(|v| *v == 0.7),
            "{:?} reset 1e20: {:?}",
            mode,
            &l[..4]
        );
        let (l, _) = run(&p("0.3"), mode);
        assert!(
            l.iter().all(|v| *v == 0.0),
            "{:?} a float: {:?}",
            mode,
            &l[..4]
        );
    }
}

/// `bp~`'s methods are the coefficients of the `bp~` Pd's method makes: `ft1 800` into `bp~ 1000 2` renders as `bp~
/// 800 2`, `ft2 5` (or 5 into its q inlet) as `bp~ 1000 5`, bit for bit.
#[test]
fn bp_ft_methods_are_its_coefficients() {
    let bp = |obj: &str, msg: Option<(&str, usize)>| {
        let mut objs = vec!["osc~ 440", obj, "dac~", "loadbang"];
        let mut conns = vec![(0, 0, 1, 0), (1, 0, 2, 0)];
        let m;
        if let Some((text, inlet)) = msg {
            m = format!("msg {}", text);
            objs.push(&m);
            conns.extend([(3, 0, 4, 0), (4, 0, 1, inlet)]);
        }
        pd(&objs, &conns)
    };
    for mode in PD_MODES {
        let (want, _) = run(&bp("bp~ 800 2", None), mode);
        let (got, _) = run(&bp("bp~ 1000 2", Some(("ft1 800", 0))), mode);
        assert_eq!(bits(&got), bits(&want), "{:?} ft1", mode);
        let (want, _) = run(&bp("bp~ 1000 5", None), mode);
        let (got, _) = run(&bp("bp~ 1000 2", Some(("ft2 5", 0))), mode);
        assert_eq!(bits(&got), bits(&want), "{:?} ft2", mode);
        let (got, _) = run(&bp("bp~ 1000 2", Some(("5", 2))), mode);
        assert_eq!(bits(&got), bits(&want), "{:?} q inlet", mode);
        // q 0 and a negative fc take sigbp_docoef's branches.
        let (want, _) = run(&bp("bp~ 1000 0", None), mode);
        let (got, _) = run(&bp("bp~ 1000 2", Some(("ft2 -1", 0))), mode);
        assert_eq!(bits(&got), bits(&want), "{:?} ft2 -1", mode);
        let (want, _) = run(&bp("bp~ 10 2", None), mode);
        let (got, _) = run(&bp("bp~ 1000 2", Some(("ft1 -3", 0))), mode);
        assert_eq!(bits(&got), bits(&want), "{:?} ft1 -3", mode);
    }
}

/// `vcf~`'s `ft1 4` is the float 4 into its q inlet.
#[test]
fn vcf_ft1_is_its_q() {
    let vcf = |msg: &str, inlet: InletIdx| {
        let m = format!("msg {}", msg);
        pd(
            &["osc~ 440", "vcf~ 2", "dac~", "loadbang", &m, "sig~ 800"],
            &[
                (0, 0, 1, 0),
                (5, 0, 1, 1),
                (1, 0, 2, 0),
                (3, 0, 4, 0),
                (4, 0, 1, inlet.index()),
            ],
        )
    };
    for mode in PD_MODES {
        let (want, _) = run(&vcf("4", InletIdx::new(2)), mode);
        let (got, _) = run(&vcf("ft1 4", InletIdx::new(0)), mode);
        assert_eq!(bits(&got), bits(&want), "{:?}", mode);
    }
}

/// `bp~`'s and `vcf~`'s `clear` from a `[delay]` zero the filter's state at a block start (`sigbp_clear`,
/// `sigvcf_clear`): on a constant input the output from that block on is the filter's response from rest again, the
/// same samples as from sample 0, and only once.
#[test]
fn bp_and_vcf_clear_restart_from_rest() {
    let filt = |obj: &str, clear: bool| {
        let mut objs = vec!["sig~ 1", obj, "dac~", "sig~ 800", "loadbang", "delay 3"];
        let mut conns = vec![(0, 0, 1, 0), (3, 0, 1, 1), (1, 0, 2, 0), (1, 0, 2, 1)];
        if obj.starts_with("bp~") {
            conns.retain(|c| *c != (3, 0, 1, 1));
        }
        if clear {
            objs.push("msg clear");
            conns.extend([(4, 0, 5, 0), (5, 0, 6, 0), (6, 0, 1, 0)]);
        }
        pd(&objs, &conns)
    };
    for mode in PD_MODES {
        for obj in ["bp~ 800 20", "vcf~ 20"] {
            let (want, _) = run(&filt(obj, false), mode);
            let (got, _) = run(&filt(obj, true), mode);
            let at = (0..N)
                .find(|&i| got[i].to_bits() != want[i].to_bits())
                .expect("the clear changes the output");
            assert!(
                at > 0 && at % 64 == 0,
                "{:?} {}: first change at {}",
                mode,
                obj,
                at
            );
            assert_eq!(
                bits(&got[at..]),
                bits(&want[..N - at]),
                "{:?} {}: from rest again at {}",
                mode,
                obj,
                at
            );
        }
    }
}

/// The carrier tag the lowering reads (`resolve::SIGMETH_TAG`) is the one the control crate writes.
#[test]
fn the_carrier_tag_agrees() {
    let mut p = pdparse::parse_patch(&raw("rpole~ 0.5", "set 4")).expect("parses");
    p.compat = CompatMode::Libpd;
    let (q, _) = pdlang_control::control::drop_plain_inlet_messages_named(&p);
    let tagged: Vec<_> = q
        .nodes
        .iter()
        .filter(|n| !n.body.is_empty() && n.name == "sig~")
        .collect();
    assert_eq!(tagged.len(), 2);
    for n in tagged {
        assert_eq!(n.body, vec![super::super::resolve::SIGMETH_TAG.to_string()]);
    }
}
