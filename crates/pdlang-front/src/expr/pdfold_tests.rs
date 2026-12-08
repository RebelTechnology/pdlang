//! The pure parts of [`super`]: Pd's `%g` atom text, the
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

fn pbox(s: &str) -> crate::expr::ExprBox {
    let a: Vec<String> = s.split(' ').map(str::to_string).collect();
    crate::expr::parse_box_pd(&a).unwrap()
}

#[test]
fn a_value_read_is_a_float_a_missing_name_an_int_zero_with_its_posts() {
    // `(foo + 7) / 2`: a value's float divides as a float; a missing name's int 0 as an int (p139-style probe
    // exvr_novar: Pd prints 3).
    let b = pbox("(foo + 7) / 2");
    let mut cx = PdCtx {
        names: vec![PdName::Val(0.0)],
        ..PdCtx::default()
    };
    assert_eq!(eval(&b.exprs[0], &[], &mut cx), Ok(PVal::F(3.5)));
    assert!(cx.novar.is_empty());
    let mut cx = PdCtx {
        names: vec![PdName::Missing],
        ..PdCtx::default()
    };
    assert_eq!(eval(&b.exprs[0], &[], &mut cx), Ok(PVal::I(3)));
    assert_eq!(cx.novar, [1]);
    // Every read posts, in evaluation order; `if` reads only its taken branch; `sys_idx` is an int 0, no post.
    let b = pbox("a + b + a + if(0, b, c) + sys_idx");
    let mut cx = PdCtx {
        names: vec![
            PdName::Missing,
            PdName::Missing,
            PdName::Missing,
            PdName::Idx,
        ],
        ..PdCtx::default()
    };
    assert_eq!(eval(&b.exprs[0], &[], &mut cx), Ok(PVal::I(0)));
    assert_eq!(cx.novar, [1, 2, 1, 3]);
    // The queue's static census of the same reads refuses one inside a branch.
    assert!(name_reads(&b.exprs[0], &|k| k < 4).is_err());
    assert_eq!(name_reads(&b.exprs[0], &|k| k == 1), Ok(vec![1, 1]));
}

#[test]
fn bound_names_read_float_slots_or_an_int_zero() {
    let b = pbox("foo / 2 + bar + sys_idx");
    // foo -> $f3 (a value cell's slot), bar missing -> int 0, sys_idx -> int 0 whatever the slot says.
    let e = bind_names(&b.exprs[0], &b.names, &|k| (k != 2).then_some(k + 2));
    assert_eq!(e.sexp(), "((($f3 / 2) + 0) + 0)");
    assert_eq!(
        eval(&e, &[0.0, 0.0, 7.0], &mut PdCtx::default()),
        Ok(PVal::F(3.5))
    );
}

#[test]
fn the_box_text_of_pds_no_such_var_post() {
    let atoms = |s: &str| -> Vec<String> { s.split(' ').map(str::to_string).collect() };
    assert_eq!(exp_string(&atoms("(bar + 7) / 2")), "(bar + 7) / 2");
    assert_eq!(exp_string(&atoms("max(foo \\, 2)")), "max(foo, 2)");
    assert_eq!(exp_string(&atoms("foo \\; 1")), "foo;\n1");
    assert_eq!(
        novar_post("foo + 1", "foo"),
        Some([
            vec!["expr:".to_string(), "'foo".into(), "+".into(), "1'".into()],
            vec![
                "no".to_string(),
                "such".into(),
                "var".into(),
                "'foo'".into()
            ],
        ])
    );
    assert_eq!(novar_post("foo;\n1", "foo"), None);
}
