//! Cycle 139 (w1-pdctlexpr, D4 step 4a): control `expr` in libpd / pdlang mode computes what vanilla Pd 0.56-5's
//! x_vexp computes (`crate::expr::pdfold`), on the static loadbang fold and on the run-time control queue (its
//! reference machine, `QE::PdExpr`). Each expected value is libpd's own print (harness/testdata/pdctlexpr-cycle139,
//! the p139 probes); every test here fails on the parent commit a40ecbae (hvcc's C semantics in the pd modes).
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn fv(v: f32) -> String {
    format!("{}", v)
}

/// The static plan's prints `label: value`, in order.
fn sprints(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
    Ok(ControlPlan::build(&pt(body, mode))?
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(v) => fv(*v),
                        a => format!("{:?}", a),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect())
}

/// The queue plan's prints on its reference machine (48 kHz, 50 ms).
fn qprints(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
    Ok(build_queue(&pt(body, mode))?
        .run(48000.0, 2400)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => fv(*f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect())
}

/// loadbang (-> `del 1` when `queue`) -> `msg` -> the expr boxes in a chain (box k's outlet 0 into box k+1's inlet 0)
/// -> a print o<k> per outlet of the last box; `fb` = (outlet, inlet) of the last box fed back through a `t f`.
fn patch(msg: &str, boxes: &[&str], queue: bool, fb: Option<(usize, usize)>) -> String {
    let mut objs: Vec<String> = vec!["#X obj 10 10 loadbang;".into()];
    let mut conns: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut src = 0;
    if queue {
        objs.push("#X obj 10 30 del 1;".into());
        conns.push((0, 0, 1, 0));
        src = 1;
    }
    objs.push(format!("#X msg 10 50 {};", msg));
    let m = objs.len() - 1;
    conns.push((src, 0, m, 0));
    let mut prev = m;
    for b in boxes {
        objs.push(format!("#X obj 10 90 expr {};", b));
        let i = objs.len() - 1;
        conns.push((prev, 0, i, 0));
        prev = i;
    }
    let last = prev;
    let n_out = boxes.last().unwrap().matches("\\;").count() + 1;
    for k in 0..n_out {
        objs.push(format!("#X obj {} 300 print o{};", 10 + 90 * k, k));
        conns.push((last, k, objs.len() - 1, 0));
    }
    if let Some((o, i)) = fb {
        objs.push("#X obj 200 200 t f;".into());
        let t = objs.len() - 1;
        conns.push((last, o, t, 0));
        conns.push((t, 0, last, i));
    }
    let mut s = objs.join("\n") + "\n";
    for (a, b, c, d) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, b, c, d));
    }
    s
}

/// Both pd modes, the static fold and the queue: the prints equal `want` (Pd's order: the last outlet first).
fn check(msg: &str, boxes: &[&str], fb: Option<(usize, usize)>, want: &[&str]) {
    let want: Vec<String> = want.iter().map(|s| s.to_string()).collect();
    for mode in PD {
        let s = sprints(&patch(msg, boxes, false, fb), mode);
        assert_eq!(s, Ok(want.clone()), "static {:?} {:?}", mode, boxes);
        let q = qprints(&patch(msg, boxes, true, fb), mode);
        assert_eq!(q, Ok(want.clone()), "queue {:?} {:?}", mode, boxes);
    }
}

#[test]
fn pd_literals_are_pd_atoms_and_int_division_is_integer() {
    // A number atom reaches expr as `%g` of its t_float: `2.0` is the int 2 (2 / 4 = 0), 16777217 is 1.67772e+07;
    // `7.0/2` is one symbol atom and keeps its dot (p139a_lit).
    check(
        "7",
        &["7 / 2 \\; 7.0/2 \\; 2.0 / 4 \\; 16777217 + 0 \\; $f1 / 2"],
        None,
        &["o4: 3.5", "o3: 16777200", "o2: 0", "o1: 3.5", "o0: 3"],
    );
}

#[test]
fn pd_int_converting_operators_take_floats() {
    // `% << >> & ^ | && ||` convert both operands to C int (p139b_div, p139c_bits, p139d_logic): 7.9 << 2 = 28,
    // ~7.9 = ~7, 7 % 2.5 = 7 % 2, 0.5 && 1 = 0, 1 << 33 = 2 (x86 masks the count).
    check(
        "7.9",
        &["$f1 << 2 \\; $f1 & 6 \\; ~$f1 \\; 7 % 2.5 \\; 0.5 && 1 \\; 1 << 33 \\; $f1 % 3"],
        None,
        &[
            "o6: 1", "o5: 2", "o4: 0", "o3: 1", "o2: -8", "o1: 6", "o0: 28",
        ],
    );
}

#[test]
fn pd_ints_are_longs() {
    // 100000 * 100000 does not overflow a long; `%` takes its low 32 bits (p139g_long).
    check(
        "100000",
        &["$i1 * $i1 \\; ($i1 * $i1) % 7 \\; -$i1 * 30000"],
        None,
        &["o2: -3000000000", "o1: 3", "o0: 10000000000"],
    );
}

#[test]
fn pd_float_comparisons_follow_the_fast_math_build() {
    // A NaN (sqrt(-1)) is equal to anything, false as a condition and unordered for `<` (p139f_nan / p139l_nan2);
    // `$f1 == 0.1` of 0.1 is 1 (0.1 is a float literal) and !0.5 is 0.
    check(
        "1",
        &[
            "sqrt(-$f1)",
            "$f1 == $f1 \\; $f1 < 1 \\; !$f1 \\; if($f1 \\, 1 \\, 2) \\; 1.5 == $f1 \\; $f1 >= 1",
        ],
        None,
        &["o5: 0", "o4: 1", "o3: 2", "o2: 1", "o1: 0", "o0: 1"],
    );
    check(
        "0.1",
        &["$f1 == 0.1 \\; !0.5 \\; 0.5 || 0"],
        None,
        &["o2: 0", "o1: 0", "o0: 1"],
    );
}

#[test]
fn pd_isnan_isinf_finite_are_the_fast_math_constants() {
    // libpd.a's ex_isnan / ex_isinf store 0 and ex_finite 1 whatever the argument (p139h_pow).
    check(
        "2",
        &["isnan(log(-1)) \\; isinf(pow($f1 \\, 1e+10)) \\; finite(pow($f1 \\, 1e+10)) \\; pow($f1 \\, 1e+10)"],
        None,
        &["o3: inf", "o2: 1", "o1: 0", "o0: 0"],
    );
}

#[test]
fn pd_functions_compute_in_double_and_keep_int_types() {
    // abs / max of ints stay ints (abs(-3) / 2 = 1), int() of a float is a float, fact's product is libpd's
    // vectorised order (fact(15) - the atom 1.307674368e+12, which Pd reads as 1.30767e+12: 4456448, p139m_fact),
    // ldexp's exponent is (int) 2.7 = 2.
    check(
        "15",
        &["abs(-3) / 2 \\; max(7 \\, 2) / 2 \\; int(7.9) / 2 \\; fact($f1) - 1.307674368e+12 \\; ldexp(0.3 \\, 2.7) \\; modf(-2.5)"],
        None,
        &[
            "o5: -0.5",
            "o4: 1.2",
            "o3: 4456448",
            "o2: 3.5",
            "o1: 3",
            "o0: 1",
        ],
    );
}

#[test]
fn pd_expr_bang_outputs_each_expression_before_evaluating_the_next() {
    // Outlet 1 (expression 1, evaluated and output first) feeds inlet 1 through `t f`: expression 0 then reads it
    // (p139i_order: Pd prints o1: 30, o0: 30).
    check(
        "3",
        &["$f2 \\; $f1 * 10"],
        Some((1, 1)),
        &["o1: 30", "o0: 30"],
    );
}

#[test]
fn pd_mode_refuses_what_vanilla_pd_does_not_build_without_naming_hvcc() {
    let cases: [(&str, &str); 5] = [
        (
            "drem($f1 \\, 2)",
            "vanilla Pd 0.56's expr has no function `drem`",
        ),
        ("+$f1", "vanilla Pd's expr has no unary `+`"),
        ("$f1 + $i1", "inlets can only have one type"),
        (
            "$s1",
            "not built for vanilla Pd's control expr in this mode",
        ),
        (
            "tab[$f1]",
            "not built for vanilla Pd's control expr in this mode",
        ),
    ];
    for mode in PD {
        for (b, want) in cases {
            let e = sprints(&patch("1", &[b], false, None), mode).unwrap_err();
            assert!(e.contains(want), "{:?} {}: {}", mode, b, e);
            assert!(!e.contains("hvcc"), "{:?} {}: {}", mode, b, e);
            let e = qprints(&patch("1", &[b], true, None), mode).unwrap_err();
            assert!(e.contains(want), "queue {:?} {}: {}", mode, b, e);
        }
    }
    // hvcc mode keeps hvcc's rules: `%` of a float is refused there, drem is built.
    let e = sprints(&patch("7.9", &["$f1 % 3"], false, None), CompatMode::Hvcc).unwrap_err();
    assert!(e.contains("needs int operands in C"), "{}", e);
    assert_eq!(
        sprints(
            &patch("7", &["drem($f1 \\, 2)"], false, None),
            CompatMode::Hvcc
        ),
        Ok(vec!["o0: -1".to_string()])
    );
}
