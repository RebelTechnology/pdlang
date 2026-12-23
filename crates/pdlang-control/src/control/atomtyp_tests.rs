//! A message box atom is a number as the mode reads it (`pdlang_front::pdlex::atom_float`): in libpd / pdlang mode
//! Pd's float rule (src/m_binbuf.c `binbuf_text`), where `inf`, `nan`, `infinity` (any case, optional sign) and a
//! leading `+` (`+5`) are symbols; in hvcc mode Rust's parse, which reads them as numbers as hvcc's Python `float()`
//! does. The renders against libpd are the compliance test suite's `atyp_` rows (tests/cases/atomtype.mk).
use super::super::desugar::spread_main_lists;
use super::super::*;
use super::parse_msg_tokens_pd;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn msg_node(body: &str) -> Node {
    Node {
        index: NodeId::new(0),
        kind: NodeKind::Placeholder,
        name: "msg".into(),
        args: Vec::new(),
        body: body.split(' ').map(String::from).collect(),
    }
}

fn atoms(mode: CompatMode, body: &str, allow_sym: bool) -> Result<Vec<BoxAtom>, Diag> {
    let n = msg_node(body);
    parse_msg_tokens_pd(mode, &n, &n.body, allow_sym, false)
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

#[test]
fn message_atoms_inf_and_plus_are_symbols_in_the_pd_modes() {
    let sym = |s: &str| BoxAtom::Lit(MAtom::Sym(s.to_string()));
    for m in PD_MODES {
        assert_eq!(
            atoms(m, "inf 2", true),
            Ok(vec![sym("inf"), BoxAtom::Lit(MAtom::F(2.0))])
        );
        assert_eq!(atoms(m, "+5", true), Ok(vec![sym("+5")]));
        assert_eq!(
            atoms(m, "-Infinity NaN", true),
            Ok(vec![sym("-Infinity"), sym("NaN")])
        );
        // Where the static schedule takes no symbol, the atom is refused as any other symbol is.
        let e = atoms(m, "inf", false).expect_err("a symbol");
        assert!(e.text().contains("symbol atom `inf`"), "{}", e);
        assert!(atoms(m, "+5", false).is_err());
        assert_eq!(atoms(m, "1.e5 -0", false).map(|v| v.len()), Ok(2));
    }
}

#[test]
fn message_atoms_inf_and_plus_are_numbers_in_hvcc_mode() {
    let hv = |s: &str| atoms(CompatMode::Hvcc, s, false);
    assert_eq!(
        hv("inf +5"),
        Ok(vec![
            BoxAtom::Lit(MAtom::F(f32::INFINITY)),
            BoxAtom::Lit(MAtom::F(5.0))
        ])
    );
    match hv("nan").as_deref() {
        Ok([BoxAtom::Lit(MAtom::F(v))]) => assert!(v.is_nan()),
        other => panic!("{:?}", other),
    }
}

#[test]
fn a_list_into_a_signal_inlet_follows_the_mode() {
    let patch = |m: CompatMode, body: &str| {
        let boxes = format!("#X msg 10 10 {body};\n#X obj 10 40 osc~ 9;\n#X connect 0 0 1 0;\n");
        pt(&boxes, m)
    };
    // The types of the hidden `unpack` that spreads the list: `s` where the mode reads a symbol.
    let types = |m: CompatMode, body: &str| -> Option<String> {
        let q = spread_main_lists(&patch(m, body));
        let u = q.nodes.iter().find(|n| n.name == "unpack")?;
        let ty = |a: &Arg| match a {
            Arg::Sym(s) => s.clone(),
            Arg::Num(v) => v.to_string(),
        };
        Some(u.args.iter().map(ty).collect())
    };
    for m in PD_MODES {
        for (body, want) in [
            ("2 3", "ff"),
            ("2 inf", "fs"),
            ("list +5 2", "sf"),
            ("list 1 nan", "fs"),
        ] {
            assert_eq!(types(m, body).as_deref(), Some(want), "{m:?} {body}");
        }
    }
    for body in ["2 inf", "+5 2", "2 3"] {
        assert_eq!(types(CompatMode::Hvcc, body), None, "{body}");
    }
}

/// `body` loaded as the driver loads it in `mode` (the tree's reading of the mode), with the mode set.
fn load(body: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = crate::pdtree::load_patch_file_mode("t.pd", &format!("{}{}", H, body), mode)
        .expect("loads");
    p.compat = mode;
    p
}

/// `[loadbang] -> [2( -> [obj] -> [print o]`.
fn fed(obj: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 2;\n#X obj 0 0 {obj};\n#X obj 0 0 print o;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
    )
}

/// A creation argument is typed as the mode reads the file: in the pd modes `inf`, `nan`, `-Infinity` and `+5` are
/// symbols (Pd's `binbuf_text`) and no text is kept for the hvcc-mode refusal; hvcc mode reads them as numbers.
#[test]
fn creation_args_are_typed_per_mode() {
    let sym = |s: &str| Arg::Sym(s.to_string());
    let body = "#X obj 0 0 +~ inf;\n#X obj 0 0 + +5;\n#X obj 0 0 sel inf;\n#X obj 0 0 f -Infinity NaN 1e39 .5;\n";
    for m in PD_MODES {
        let p = load(body, m);
        assert_eq!(p.nodes[0].args, vec![sym("inf")], "{:?}", m);
        assert_eq!(p.nodes[1].args, vec![sym("+5")], "{:?}", m);
        assert_eq!(p.nodes[2].args, vec![sym("inf")], "{:?}", m);
        assert_eq!(
            p.nodes[3].args,
            vec![sym("-Infinity"), sym("NaN"), Arg::Num(1e39), Arg::Num(0.5)],
            "{:?}",
            m
        );
        assert!(p.nonfinite_args.is_empty(), "{:?}", m);
        assert!(crate::pdparse::check_nonfinite_args(&p).is_ok(), "{:?}", m);
    }
    let p = load(body, CompatMode::Hvcc);
    assert_eq!(p.nodes[0].args, vec![Arg::Num(f64::INFINITY)]);
    assert_eq!(p.nodes[1].args, vec![Arg::Num(5.0)]);
    assert_eq!(p.nodes[2].args, vec![Arg::Num(f64::INFINITY)]);
    assert!(matches!(p.nodes[3].args[1], Arg::Num(v) if v.is_nan()));
    let e = crate::pdparse::check_nonfinite_args(&p).unwrap_err();
    assert!(
        e.text()
            .contains("`+~` (node 0) creation argument 1 is the text `inf`"),
        "{}",
        e
    );
    assert_eq!(
        (e.node, e.class.as_deref()),
        (Some(NodeId::new(0)), Some("+~"))
    );
}

/// `[sel inf]` has a symbol case in the pd modes, which `symbol inf` takes as Pd's `sel_symbol` does; hvcc mode keeps
/// its refusal of a non-finite case.
#[test]
fn sel_inf_is_a_symbol_case_in_the_pd_modes() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 symbol inf;\n#X obj 0 0 sel inf;\n#X obj 0 0 print hit;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for m in PD_MODES {
        let p = ControlPlan::build(&load(body, m))
            .expect("builds")
            .expect("has control");
        assert_eq!(p.root_ops.len(), 1, "{:?}: {:?}", m, p.root_ops);
        assert!(
            matches!(&p.root_ops[0], CtlOp::Print { label, atoms } if label == "hit" && atoms == &vec![MAtom::Bang]),
            "{:?}: {:?}",
            m,
            p.root_ops
        );
    }
    let e = ControlPlan::build(&load(body, CompatMode::Hvcc)).unwrap_err();
    assert!(e.text().contains("a non-finite `sel` case `inf`"), "{}", e);
}

/// The control binops Pd creates with one `A_DEFFLOAT` (src/x_arithmetic.c:759-903): a symbol first argument fails
/// the box's creation, so the pd modes refuse it with Pd's reason. hvcc mode keeps hvcc's reading: `foo` is 0 with
/// the `binop-argument` warning, `+5` is 5, and `inf` is refused at the graph build (`check_nonfinite_args`).
#[test]
fn pd_control_binops_refuse_a_symbol_argument() {
    const PD_TEXT: &str =
        "creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)";
    let bf5 = [
        "+", "-", "*", "/", "mod", "%", "pow", ">", "<", ">=", "<=", "==", "!=", "&", "|", "&&",
        "||", "<<", ">>",
    ];
    for m in PD_MODES {
        for op in bf5.iter().chain(["div", "min", "max", "log"].iter()) {
            for arg in ["inf", "+5", "nan"] {
                let e = ControlPlan::build(&load(&fed(&format!("{op} {arg}")), m))
                    .expect_err(&format!("{op} {arg}"));
                assert!(
                    e.text().contains(&format!("`{op}` {PD_TEXT}")),
                    "{m:?} {op} {arg}: {e}"
                );
            }
        }
        // A symbol the hvcc rule does not read as a number: the binops whose BF-5 rule reads it as 0 in hvcc mode.
        for op in bf5 {
            let e = ControlPlan::build(&load(&fed(&format!("{op} foo")), m))
                .expect_err(&format!("{op} foo"));
            assert!(
                e.text().contains(&format!("`{op}` {PD_TEXT}")),
                "{m:?} {op}: {e}"
            );
        }
        // `atan2` declares no creation argument and ignores any; only the first argument is read.
        for obj in ["atan2 foo", "atan2 inf", "+ 2 foo", "+ 2 inf"] {
            assert!(
                ControlPlan::build(&load(&fed(obj), m)).is_ok(),
                "{m:?} {obj}"
            );
        }
    }
    let hv = |obj: &str| ControlPlan::build(&load(&fed(obj), CompatMode::Hvcc));
    let p = hv("+ foo").expect("builds").expect("has control");
    assert_eq!(p.warnings[0].name, "binop-argument");
    assert!(hv("+ +5").is_ok());
    let e =
        crate::pdparse::check_nonfinite_args(&load(&fed("+ inf"), CompatMode::Hvcc)).unwrap_err();
    assert!(
        e.text().contains("hvcc cannot convert inf / nan text"),
        "{}",
        e
    );
}

/// The creation-argument check reads every control binop, also one no message reaches: Pd does not create an unfed
/// `[+ foo]` either (it posts `couldn't create` and runs the patch without the box), so the pd modes refuse it with
/// Pd's reason. hvcc mode builds it (k = 0; the `binop-argument` warning is the lowering's).
#[test]
fn pd_control_binops_refuse_a_symbol_argument_no_message_reaches() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 + foo;\n#X obj 0 0 print P;\n\
                #X obj 0 0 osc~ 440;\n#X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n\
                #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    for m in PD_MODES {
        let e = ControlPlan::build(&load(body, m)).expect_err("refused");
        assert!(
            e.text().contains(
                "`+` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)"
            ),
            "{m:?}: {e}"
        );
    }
    let p = load(body, CompatMode::Hvcc);
    assert!(ControlPlan::build(&p).is_ok());
    let w: Vec<_> = p.nodes.iter().filter_map(binop_arg_warning).collect();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].name, "binop-argument");
}
