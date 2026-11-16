//! Cycle 136 (w2-vcfint, B123): `vcf~`'s tabfudge (d_osc.h:164-169) in integer maths ([`pd_vcf_tabfudge_int`]) gives
//! the same (table index, fraction) as cycle 120's double form ([`pd_vcf_tabfudge_f64`], Pd's code as written) for
//! every non-negative non-NaN f32 `cfindx` (+inf included; the kernel's cfindx is never NaN). Checked three ways:
//! a Rust model of each form, the JIT of each emitter, and whole `vcf~` patches against cycle 120's reference
//! model over a sweep of centre frequencies. The exhaustive runs (all 2^31 non-negative patterns, and every u32
//! low word for the fraction's conversion) are `#[ignore]`d: run them in release
//! (`ci/test.sh --release pdvcfint_cycle136 -- --ignored`); the log is in 35ea9b65:harness/evidence/pdvcfint-cycle136/.
use super::*;
use crate::lower::pdvcf_cycle120_tests as c120;
use crate::lower::*;

const U: f64 = 1572864.0;
/// The largest non-NaN non-negative f32 pattern (+inf).
const INF_BITS: u32 = 0x7f80_0000;

/// Pd's tabfudge as written (cycle 120's model): (index, low word, fraction).
fn old_model(b: u32) -> (u32, u32, f32) {
    let normhi = U.to_bits() & 0xffff_ffff_0000_0000;
    let bits = (f32::from_bits(b) as f64 + U).to_bits();
    let lo = bits & 0xffff_ffff;
    let frac = (f64::from_bits(normhi | lo) - U) as f32;
    (((bits >> 32) as u32) & 2047, lo as u32, frac)
}

/// `v >> s` rounded half to even, as [`pd_rhe_shr_ir`] computes it.
fn rhe(v: u64, s: u32) -> u64 {
    let p = 1u64 << s;
    let bias = ((p >> 1) + ((v >> s) & 1)).wrapping_sub(1) & (p - 1);
    (v + bias) >> s
}

/// The integer form, step for step as [`pd_vcf_tabfudge_int`] emits it: (index, low word, fraction).
fn new_model(b: u32) -> (u32, u32, f32) {
    let ex = (b >> 23) as i32;
    let mant = b & 0x7f_ffff;
    let m = if ex == 0 { mant } else { mant | 0x80_0000 } as u64;
    let exn = if ex == 0 { 1 } else { ex };
    let lsh = (exn - 118).clamp(0, 39) as u32;
    let rsh = (118 - exn).clamp(0, 63) as u32;
    let t = rhe(m << lsh, rsh);
    let us = 208 - exn;
    let u = if us < 0 { 0 } else { 3u64 << us.min(51) };
    let s = t + u;
    let sh = (11 - s.leading_zeros() as i32).max(0) as u32;
    let d = rhe(s, sh);
    let lo = d as u32;
    (
        ((d >> 32) as u32) & 2047,
        lo,
        lo as f32 * (1.0 / 4294967296.0),
    )
}

/// Which tabfudge emitter a test function uses.
#[derive(Clone, Copy)]
enum Tf {
    /// [`pd_vcf_tabfudge_int`]: the integer form alone (the split's slow arm).
    Int,
    /// [`pd_vcf_tabfudge_split`]: what the kernel emits (fast arm + the integer form).
    Split,
    /// [`pd_vcf_tabfudge_f64`]: master's double form.
    F64,
}

/// Emits `i64 name(i32 bits)` = (index << 32) | the fraction's bits, through one emitter.
fn emit_tf<'ctx>(m: &Module<'ctx>, name: &str, tf: Tf) {
    let c = m.get_context();
    let (i32t, i64t, f32t) = (c.i32_type(), c.i64_type(), c.f32_type());
    let f = m.add_function(name, i64t.fn_type(&[i32t.into()], false), None);
    let b = c.create_builder();
    b.position_at_end(c.append_basic_block(f, "e"));
    let x = b
        .build_bit_cast(f.get_nth_param(0).unwrap(), f32t, "x")
        .unwrap()
        .into_float_value();
    let (idx, frac) = match tf {
        Tf::Int => pd_vcf_tabfudge_int(m, &b, f32t, i32t, x),
        Tf::Split => pd_vcf_tabfudge_split(m, &b, f32t, i32t, x),
        Tf::F64 => pd_vcf_tabfudge_f64(m, &b, f32t, i32t, x),
    };
    let fb = b.build_bit_cast(frac, i32t, "fb").unwrap().into_int_value();
    let fb = b.build_int_z_extend(fb, i64t, "fb64").unwrap();
    let i = b.build_int_z_extend(idx, i64t, "i64").unwrap();
    let i = b
        .build_left_shift(i, i64t.const_int(32, false), "ish")
        .unwrap();
    let r = b.build_or(i, fb, "r").unwrap();
    b.build_return(Some(&r)).unwrap();
}

type TfFn = unsafe extern "C" fn(u32) -> u64;

/// Runs `f(int, split, f64)` with the three emitters JIT-compiled.
fn with_jit(f: impl FnOnce(&dyn Fn(u32) -> u64, &dyn Fn(u32) -> u64, &dyn Fn(u32) -> u64)) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = ctx.create_module("tf");
    emit_tf(&m, "tf_int", Tf::Int);
    emit_tf(&m, "tf_split", Tf::Split);
    emit_tf(&m, "tf_f64", Tf::F64);
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::Default)
        .expect("jit");
    let ti = unsafe { ee.get_function::<TfFn>("tf_int") }.unwrap();
    let ts = unsafe { ee.get_function::<TfFn>("tf_split") }.unwrap();
    let tf = unsafe { ee.get_function::<TfFn>("tf_f64") }.unwrap();
    let ci = |b: u32| unsafe { ti.call(b) };
    let cs = |b: u32| unsafe { ts.call(b) };
    let cf = |b: u32| unsafe { tf.call(b) };
    f(&ci, &cs, &cf);
}

/// The split's fast arm (cfindx = 0 or 2^-9 <= cfindx < 2^19), or None outside it: (index, fraction).
fn fast_model(b: u32) -> Option<(u32, f32)> {
    if b != 0 && b.wrapping_sub(0x3b00_0000) >= 0x0e00_0000 {
        return None;
    }
    let x = f32::from_bits(b);
    let i = x as u32;
    Some((i & 2047, x - i as f32))
}

fn pack(m: (u32, u32, f32)) -> u64 {
    ((m.0 as u64) << 32) | m.2.to_bits() as u64
}

/// The patterns the sweep checks: 0, the subnormals' ends, every binade's first and last two patterns and its
/// middle, the 2^-33 ties (the right shift's rounding), cfindx around 524288 (UNITBIT32's binade's end) and
/// 2^49..2^51 (where UNITBIT32 is only part of a rounding step), the largest finite, +inf, and a stride.
fn sweep_bits() -> Vec<u32> {
    let mut v = vec![0u32, 1, 2, 3, 0x7f_fffe, 0x7f_ffff, INF_BITS];
    for e in 1u32..255 {
        let b0 = e << 23;
        for d in [0u32, 1, 2, 0x40_0000, 0x40_0001, 0x7f_fffe, 0x7f_ffff] {
            v.push(b0 | d);
        }
    }
    for x in [
        524287.0f32,
        524287.5,
        524287.75,
        524287.99,
        524288.0,
        524288.5,
        1048575.9,
        2f32.powi(49) * 1.000_000_1,
        2f32.powi(50) * 1.3,
        2f32.powi(51) * 1.7,
        f32::MAX,
    ] {
        let b = x.to_bits();
        v.extend([b - 1, b, b + 1]);
    }
    let mut b = 0u32;
    while b < INF_BITS {
        v.push(b);
        b += 65_521;
    }
    v
}

/// The Rust models agree on the sweep, and the JIT of each emitter equals its model there.
#[test]
fn pd_vcf_tabfudge_int_matches_double_on_a_sweep() {
    let bits = sweep_bits();
    with_jit(|ji, js, jf| {
        for &b in &bits {
            let (o, n) = (old_model(b), new_model(b));
            assert_eq!(
                (o.0, o.1, o.2.to_bits()),
                (n.0, n.1, n.2.to_bits()),
                "models differ at {:#x}",
                b
            );
            if let Some((i, f)) = fast_model(b) {
                assert_eq!(
                    (i, f.to_bits()),
                    (o.0, o.2.to_bits()),
                    "fast arm at {:#x}",
                    b
                );
            }
            assert_eq!(jf(b), pack(o), "f64 emitter vs its model at {:#x}", b);
            assert_eq!(ji(b), pack(n), "int emitter vs its model at {:#x}", b);
            assert_eq!(js(b), pack(n), "split emitter vs the model at {:#x}", b);
        }
    });
}

/// A wrong index or fraction is caught: an off-by-one index or a fraction with its last bit cleared differs from
/// the double form somewhere on the sweep.
#[test]
fn pd_vcf_tabfudge_sweep_catches_a_wrong_index_or_fraction() {
    let bits = sweep_bits();
    let idx_bad = bits.iter().any(|&b| {
        let o = old_model(b);
        let n = new_model(b);
        o.0 != ((n.0 + 1) & 2047)
    });
    assert!(idx_bad, "an off-by-one index is not detected");
    let trunc = |lo: u32| f32::from_bits((lo as f32).to_bits() & !1) * (1.0 / 4294967296.0);
    let frac_bad = bits
        .iter()
        .any(|&b| old_model(b).2.to_bits() != trunc(new_model(b).1).to_bits());
    assert!(frac_bad, "a mis-rounded fraction is not detected");
}

/// Exhaustive: every non-negative non-NaN f32 pattern through the models (double, integer, the fast arm where it
/// applies) and the three JIT'd emitters.
#[test]
#[ignore]
fn pd_vcf_tabfudge_int_exhaustive() {
    with_jit(|ji, js, jf| {
        let mut bad = 0u64;
        let mut n = 0u64;
        let mut nfast = 0u64;
        for b in 0..=INF_BITS {
            let (o, w) = (old_model(b), new_model(b));
            let (po, pw) = (pack(o), pack(w));
            let fa = match fast_model(b) {
                Some((i, f)) => {
                    nfast += 1;
                    (i, f.to_bits()) == (o.0, o.2.to_bits())
                }
                None => true,
            };
            if !fa || po != pw || o.1 != w.1 || ji(b) != pw || js(b) != pw || jf(b) != po {
                if bad < 10 {
                    eprintln!("mismatch at {:#x}: old {:?} new {:?}", b, o, w);
                }
                bad += 1;
            }
            n += 1;
        }
        eprintln!(
            "pd_vcf_tabfudge_int_exhaustive: {} patterns (0..=0x7f800000), {} on the fast arm, {} mismatches",
            n, nfast, bad
        );
        assert_eq!(bad, 0);
    });
}

/// Exhaustive: for every u32 low word, `uitofp(lo) * 2^-32` (f32, round to nearest even) equals the double
/// fraction `lo * 2^-32` truncated to float, as the kernel's old form computed it.
#[test]
#[ignore]
fn pd_vcf_fraction_conversion_exhaustive() {
    let normhi = U.to_bits() & 0xffff_ffff_0000_0000;
    let mut bad = 0u64;
    for lo in 0..=u32::MAX {
        let old = (f64::from_bits(normhi | lo as u64) - U) as f32;
        let new = lo as f32 * (1.0 / 4294967296.0);
        if old.to_bits() != new.to_bits() {
            bad += 1;
        }
    }
    eprintln!(
        "pd_vcf_fraction_conversion_exhaustive: 2^32 low words, {} mismatches",
        bad
    );
    assert_eq!(bad, 0);
}

/// Whole `vcf~` patches, both pd modes: in1 = phasor~ 300 * 0.2, in2 = sig~ A *~ B (a constant centre, B carrying
/// it to +inf), q = 4 * the centre in radians per sample (r = 0.75). The JIT with the integer tabfudge equals the
/// JIT with master's double one bit for bit, and cycle 120's reference model up to zero signs (see below).
#[test]
fn pd_vcf_centre_sweep_matches_reference() {
    let sr = 48000.0f64;
    let k = sr as f32 / 2048.0; // a centre of k * 2^j Hz puts cfindx near 2^j
    let mut zeros = 0usize;
    let mut centres: Vec<(f32, f32)> = vec![
        (0.0, 1.0),
        (1e-30, 1.0),
        (1e-6, 1.0),
        (0.37, 1.0),
        (1000.0, 1.0),
        (12000.0, 1.0),
        (24000.0, 1.0),
        (48000.0, 1.0),
        (96000.0, 1.0),
        (1.2e7, 1.0),
        (1e9, 1.0),
        (1e20, 1.0),
        (1e30, 1e30),
    ];
    for j in [-40i32, -9, -8, 0, 1, 10, 18, 19, 20, 21, 49, 51] {
        let c = k * 2f32.powi(j);
        centres.push((c, 1.0));
        centres.push((f32::from_bits(c.to_bits() + 1), 1.0));
    }
    for mode in c120::MODES {
        for &(a, b) in &centres {
            // q = 4 * the centre in radians per sample: the pole radius r = 0.75, so the table values reach the
            // output at every finite centre (a q far above it gives r = 1 and a silent state; +inf gives r = 0)
            let cfr = a * b * (PD_VCF_TWOPI / sr as f32);
            let q = if cfr > 0.0 && cfr.is_finite() && (4.0 * cfr).is_finite() {
                4.0 * cfr
            } else {
                1.0
            };
            let head = format!(
                "#N canvas 0 0 100 100 10;\n#X obj 0 0 phasor~ 300;\n#X obj 0 0 *~ 0.2;\n#X obj 0 0 sig~ {:e};\n\
                 #X obj 0 0 *~ {:e};\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
                a, b
            );
            // the inputs vcf~ sees, as dac~ renders them (node 4 = dac~)
            let (x, c) = c120::run(
                &format!(
                    "{}#X obj 0 0 dac~;\n#X connect 1 0 4 0;\n#X connect 3 0 4 1;\n",
                    head
                ),
                mode,
                sr,
                64,
            );
            let pd = format!(
                "{}#X obj 0 0 vcf~ {:e};\n#X obj 0 0 dac~;\n#X connect 1 0 4 0;\n#X connect 3 0 4 1;\n\
                 #X connect 4 0 5 0;\n#X connect 4 1 5 1;\n",
                head, q
            );
            assert!(
                c.iter().any(|v| v.to_bits() == (a * b).to_bits()),
                "the centre reaches vcf~"
            );
            let (ml, mr) = c120::model(&x, &c, |_| q, sr as f32, true);
            let (l, r) = c120::run(&pd, mode, sr, 64);
            let w = format!("{:?} centre {:e} * {:e} q {:e}", mode, a, b, q);
            // master's kernel (the double tabfudge): every output bit equal, zero signs included
            super::PD_VCF_TABFUDGE_F64.with(|f| f.set(true));
            let (ol, or) = c120::run(&pd, mode, sr, 64);
            super::PD_VCF_TABFUDGE_F64.with(|f| f.set(false));
            c120::same(&l, &ol, &format!("{} out1 vs master's kernel", w));
            c120::same(&r, &or, &format!("{} out2 vs master's kernel", w));
            c120::same(&l, &ml, &format!("{} out1", w));
            zeros += same_but_zero_sign(&r, &mr, &format!("{} out2", w));
        }
    }
    eprintln!("pd_vcf_centre_sweep: {} out2 samples +0 vs -0", zeros);
}

/// Bitwise equality except +0 against -0, which is counted: at a centre of exactly sr / 4 or sr / 2 a table
/// value is 0 and the JIT's out2 and cycle 120's model disagree on a zero's sign at some samples, with the
/// double tabfudge too (cycle 136, checked in a detached worktree of e3cf53b7; RESULTS.md).
fn same_but_zero_sign(a: &[f32], b: &[f32], what: &str) -> usize {
    assert_eq!(a.len(), b.len(), "{}: length", what);
    let mut z = 0;
    for i in 0..a.len() {
        if a[i].to_bits() != b[i].to_bits() {
            assert!(
                a[i] == 0.0 && b[i] == 0.0,
                "{}: sample {} jit {:e} model {:e}",
                what,
                i,
                a[i],
                b[i]
            );
            z += 1;
        }
    }
    z
}
