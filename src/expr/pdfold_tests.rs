//! Cycle 139 (w1-pdctlexpr): the pure parts of [`super`]: Pd's `%g` atom text, its float-atom recognition, the
//! literal typing, the conversions and libpd's vectorised `ex_dofact` order.
use super::*;

#[test]
fn fmt_g_is_c_percent_g() {
    let cases: [(f32, &str); 10] = [
        (2.0, "2"),
        (0.5, "0.5"),
        (16777217.0, "1.67772e+07"),
        (123456.0, "123456"),
        (1234567.0, "1.23457e+06"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (-7.0, "-7"),
        (1e10, "1e+10"),
        (1.234_567_9, "1.23457"),
    ];
    for (x, want) in cases {
        assert_eq!(fmt_g(x), want, "{}", x);
    }
}

#[test]
fn pd_float_atoms_follow_binbuf_text() {
    for s in [
        "7", "-7", "2.0", "5.", ".5", "-.5", "1e+10", "1E5", "2.5e-3",
    ] {
        assert!(pd_float_atom(s).is_some(), "{}", s);
    }
    for s in [
        "+5", "0x10", "inf", "nan", "1e", "-", ".", "$f1", "7.0/2", "1e+",
    ] {
        assert!(pd_float_atom(s).is_none(), "{}", s);
    }
}

#[test]
fn literals_and_conversions() {
    assert_eq!(lit(Lit::Int(7)), PVal::I(7));
    assert_eq!(lit(Lit::Int(16777217)), PVal::F(16777216.0));
    assert_eq!(lit(Lit::Dbl(0.1)), PVal::F(0.1));
    assert_eq!(f2l(f32::NAN), i64::MIN);
    assert_eq!(f2l(1e10), 10_000_000_000);
    assert_eq!(f2i(1e10), i32::MIN);
    assert_eq!(f2i(-7.9), -7);
}

#[test]
fn dofact_is_libpd_s_vectorised_product() {
    for (n, want) in [(0, 1.0f32), (1, 1.0), (5, 120.0), (13, 6227020800.0)] {
        assert_eq!(dofact(n), want, "{}", n);
    }
    // libpd prints fact(15) - 1.30767e+12 (the atom 1.307674368e+12 as `%g`) as 4.45645e+06 (p139m_fact).
    assert_eq!(dofact(15) - 1.30767e12_f32, 4456448.0);
    // The vectorised order differs from the sequential product n * (n-1) * ... for some n (measured: listed here).
    let seq = |n: i32| (1..=n).rev().fold(1.0f32, |r, k| r * k as f32);
    let differ: Vec<i32> = (6..=34).filter(|&n| dofact(n) != seq(n)).collect();
    println!(
        "dofact differs from the sequential product for n = {:?}",
        differ
    );
    assert!(!differ.is_empty());
    assert!(dofact(35).is_infinite() && dofact(1000).is_infinite());
}
