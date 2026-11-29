//! A `sel` / `select` / `route` / `unpack` with no creation argument ([`PD_BARE_CONTROL`], run by
//! [`else_knob_as_knob`]): in libpd / pdlang mode each is the box Pd's `select_new` / `route_new` / `unpack_new` make
//! (src/x_connective.c), a one-case box over the float 0 or `unpack 0 0`; hvcc mode keeps hvcc's refusal. The rows
//! vs libpd: the compliance suite's p330 / p332 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj/p330*`, `p332*`).
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// The static plan's prints after the front-end rename, `label: atoms` each.
fn prints(body: &str, mode: CompatMode) -> Result<Vec<String>, String> {
    let p = ControlPlan::build(&else_knob_as_knob(&pt(body, mode)))?.expect("a control plan");
    Ok(p.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let a: Vec<String> = atoms
                    .iter()
                    .map(|x| match x {
                        MAtom::F(v) => format!("{}", v),
                        MAtom::Bang => "bang".into(),
                        MAtom::Stop => "stop".into(),
                        MAtom::Sym(s) => s.clone(),
                    })
                    .collect();
                Some(format!("{}: {}", label, a.join(" ")))
            }
            _ => None,
        })
        .collect())
}

/// `loadbang -> [t b ... b]`: its rightmost outlet sends `right` into the box's inlet 1 first (when given), then
/// the others send each `left` message, in order, into inlet 0; the box's outlets go to `print A`, `print B`, ...
fn patch(class: &str, left: &[&str], right: Option<&str>, outs: usize) -> String {
    let n = left.len();
    let mut s = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t{};\n#X msg 0 0 {};\n",
        " b".repeat(n + 1),
        right.unwrap_or("0")
    );
    for m in left {
        s += &format!("#X msg 0 0 {};\n", m);
    }
    let bx = 3 + n;
    s += &format!("#X obj 0 0 {};\n", class);
    for j in 0..outs {
        s += &format!("#X obj 0 0 print {};\n", (b'A' + j as u8) as char);
    }
    s += "#X connect 0 0 1 0;\n";
    for i in 0..n {
        s += &format!("#X connect 1 {} {} 0;\n", n - 1 - i, 3 + i);
        s += &format!("#X connect {} 0 {} 0;\n", 3 + i, bx);
    }
    if right.is_some() {
        s += &format!("#X connect 1 {} 2 0;\n#X connect 2 0 {} 1;\n", n, bx);
    }
    for j in 0..outs {
        s += &format!("#X connect {} {} {} 0;\n", bx, j, bx + 1 + j);
    }
    s
}

#[test]
fn the_bare_boxes_take_pds_arguments_in_the_pd_modes_only() {
    let body = "#X obj 0 0 sel;\n#X obj 0 0 select;\n#X obj 0 0 route;\n#X obj 0 0 unpack;\n";
    for mode in PD_MODES {
        let p = else_knob_as_knob(&pt(body, mode));
        for k in 0..3 {
            assert_eq!(
                p.nodes[k].args,
                vec![Arg::Num(0.0)],
                "{} in {:?}",
                p.nodes[k].name,
                mode
            );
        }
        assert_eq!(
            p.nodes[3].args,
            vec![Arg::Num(0.0), Arg::Num(0.0)],
            "{:?}",
            mode
        );
        // The names are kept; only the arguments are written in.
        let names: Vec<&str> = p.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["sel", "select", "route", "unpack"], "{:?}", mode);
    }
    let hv = pt(body, CompatMode::Hvcc);
    assert_eq!(else_knob_as_knob(&hv), hv);
    // A box with an argument is left as it is.
    for mode in PD_MODES {
        let p = pt("#X obj 0 0 sel 3;\n#X obj 0 0 unpack f f f;\n", mode);
        assert_eq!(else_knob_as_knob(&p), p, "{:?}", mode);
    }
}

#[test]
fn a_bare_box_runs_as_its_written_out_form_in_the_pd_modes() {
    // (bare, Pd's form, left messages, right message, outlets, prints): Pd's prints (the probes
    // `tests/patches/vanobj/p330*` measure them vs libpd); a right message sets the one case first.
    type Case<'a> = (
        &'a str,
        &'a str,
        &'a [&'a str],
        Option<&'a str>,
        usize,
        &'a [&'a str],
    );
    let cases: [Case; 7] = [
        ("sel", "sel 0", &["0", "3"], None, 2, &["A: bang", "B: 3"]),
        (
            "sel",
            "sel 0",
            &["0", "3"],
            Some("3"),
            2,
            &["B: 0", "A: bang"],
        ),
        (
            "select",
            "select 0",
            &["0", "3"],
            None,
            2,
            &["A: bang", "B: 3"],
        ),
        (
            "route",
            "route 0",
            &["0 5", "1 5"],
            None,
            2,
            &["A: 5", "B: 1 5"],
        ),
        (
            "route",
            "route 0",
            &["0 5", "1 5"],
            Some("1"),
            2,
            &["B: 0 5", "A: 5"],
        ),
        // Right to left; a longer list's extra atoms are dropped; a float goes to outlet 0 only.
        (
            "unpack",
            "unpack 0 0",
            &["1 2", "1 2 3"],
            None,
            2,
            &["B: 2", "A: 1", "B: 2", "A: 1"],
        ),
        ("unpack", "unpack 0 0", &["7"], None, 2, &["A: 7"]),
    ];
    for mode in PD_MODES {
        for (bare, full, left, right, outs, want) in cases {
            let got = prints(&patch(bare, left, right, outs), mode).expect("plans");
            let written = prints(&patch(full, left, right, outs), mode).expect("plans");
            assert_eq!(got, written, "[{}] vs [{}] in {:?}", bare, full, mode);
            assert_eq!(got, want, "[{}] {:?} {:?} in {:?}", bare, left, right, mode);
        }
    }
}

#[test]
fn a_connection_to_a_bare_unpacks_outlet_1_and_a_bare_sels_inlet_1_is_kept() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 1 2;\n#X obj 0 0 unpack;\n#X obj 0 0 print a;\n\
                #X obj 0 0 print b;\n#X obj 0 0 sel;\n#X obj 0 0 print c;\n#X obj 0 0 print d;\n\
                #X msg 0 0 5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 2 1 4 0;\n#X connect 0 0 8 0;\n#X connect 8 0 5 1;\n#X connect 5 0 6 0;\n\
                #X connect 5 1 7 0;\n";
    for mode in PD_MODES {
        let p = else_knob_as_knob(&pt(body, mode));
        assert_eq!(p.edges, pt(body, mode).edges, "{:?}", mode);
        let got = prints(body, mode).expect("plans");
        assert_eq!(got, ["b: 2", "a: 1"], "{:?}", mode);
    }
}

#[test]
fn hvcc_mode_keeps_hvccs_refusal_texts() {
    for (class, text) in [
        ("sel", "`sel` needs at least one argument (hvcc: \"At least one argument is required.\")"),
        ("select", "`select` needs at least one argument (hvcc: \"At least one argument is required.\")"),
        ("route", "`route` needs at least one argument (hvcc: \"At least one argument is required.\")"),
        ("unpack", "`unpack` needs at least one argument (hvcc: \"Unpack requires at least one argument.\")"),
    ] {
        let e = prints(&patch(class, &["1"], None, 1), CompatMode::Hvcc).unwrap_err();
        assert!(e.contains(text), "{}: {}", class, e);
    }
}
