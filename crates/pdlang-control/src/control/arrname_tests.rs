//! A constant `symbol NAME` into the table-name inlet of a libpd / pdlang-mode `array` subcommand box re-targets it
//! (pure-data f009fd8d src/x_array.c: `symbolinlet_new` on the box's name, :412 / :547; every operation looks the
//! table up by name, `array_client_getbuf` :285-300). The tables a box can take are its own and every table a
//! `symbol` in a message box wired to its name inlet names (`pd_array_names`); a cell holds the current one and each
//! message into inlet 0 dispatches on it (qsim.rs `QSim::pd_array_q`). Run here through `desugar_gui` and
//! `ControlPlan::build` on the queue's reference machine. Every shape not built is refused with a text naming the
//! box; hvcc mode keeps the class refused.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
/// Two root `#X array` graphs, canvas objects 0 and 1: `ta` of 4 points and `tb` of 6.
const ARRS: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array ta 4 float 1;\n#A 0 1 2 3 4;\n\
                    #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n\
                    #N canvas 0 0 450 300 (subpatch) 0;\n#X array tb 6 float 1;\n#A 0 10 -20 30 40 50 60;\n\
                    #X coords 0 1 6 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p =
        crate::pdtree::parse_patch_file("t.pd", &format!("{}{}{}", H, ARRS, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

/// The values the queue plan prints on its reference machine (48 kHz, 64 samples), as `label: atoms`.
fn qprints(p: &Patch) -> Vec<String> {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
        .run(48000.0, 64)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

/// A patch after the two graphs: node 2 `loadbang` -> node 3 `t b ...`, whose outlets send `steps` in order (right
/// to left); nodes 4.. are `objs`; each step `(message, node, inlet)` is a message box (after the objects) wired to
/// inlet `inlet` of node `node`. `edges` are more connections (`(src, outlet, dst, inlet)`).
fn seq(
    objs: &[&str],
    steps: &[(&str, usize, usize)],
    edges: &[(usize, usize, usize, usize)],
) -> String {
    let mut s = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t{};\n",
        " b".repeat(steps.len())
    );
    for o in objs {
        s.push_str(&format!("#X obj 0 0 {};\n", o));
    }
    for (m, _, _) in steps {
        s.push_str(&format!("#X msg 0 0 {};\n", m));
    }
    s.push_str("#X connect 2 0 3 0;\n");
    let first = 4 + objs.len();
    for (i, (_, node, inlet)) in steps.iter().enumerate() {
        s.push_str(&format!(
            "#X connect 3 {} {} 0;\n#X connect {} 0 {} {};\n",
            steps.len() - 1 - i,
            first + i,
            first + i,
            node,
            inlet
        ));
    }
    for (a, o, b, i) in edges {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, o, b, i));
    }
    s
}

/// `obj` (node 4, name inlet `ni`) printing outlet 0 as `p` (node 5), outlet 1 as `q` (node 6): bang, `symbol tb`,
/// bang, `symbol ta`, bang.
fn switched(obj: &str, ni: usize, two: bool) -> String {
    let mut e = vec![(4, 0, 5, 0)];
    if two {
        e.push((4, 1, 6, 0));
    }
    seq(
        &[obj, "print p", "print q"],
        &[
            ("bang", 4, 0),
            ("symbol tb", 4, ni),
            ("bang", 4, 0),
            ("symbol ta", 4, ni),
            ("bang", 4, 0),
        ],
        &e,
    )
}

#[test]
fn reading_subcommands_follow_the_named_table() {
    let cases: [(&str, usize, bool, &[&str]); 6] = [
        ("array size ta", 1, false, &["p: 4", "p: 6", "p: 4"]),
        ("array sum ta", 2, false, &["p: 10", "p: 170", "p: 10"]),
        (
            "array get ta 1 2",
            2,
            false,
            &["p: 2 3", "p: -20 30", "p: 2 3"],
        ),
        (
            "array max ta",
            2,
            true,
            &["q: 3", "p: 4", "q: 5", "p: 60", "q: 3", "p: 4"],
        ),
        (
            "array min ta 1",
            2,
            true,
            &["q: 1", "p: 2", "q: 1", "p: -20", "q: 1", "p: 2"],
        ),
        // The weighted quantile at 0.5: of 1 2 3 4 (half the sum, 5, is passed at index 2), of 10 -20 30 40 50 60
        // (the -20 is skipped; 95 is passed at index 4).
        ("array quantile ta", 3, false, &["p: 2", "p: 4", "p: 2"]),
    ];
    for m in PD_MODES {
        for (obj, ni, two, want) in &cases {
            let body = if obj.starts_with("array quantile") {
                switched(obj, *ni, *two).replace("#X msg 0 0 bang;", "#X msg 0 0 0.5;")
            } else {
                switched(obj, *ni, *two)
            };
            assert_eq!(qprints(&pt(&body, m)), *want, "{:?} {}", m, obj);
        }
    }
}

#[test]
fn a_run_time_onset_and_count_are_the_boxs_own() {
    // `array sum ta` with a float into the onset (inlet 0) and the count (inlet 1): both stay over a re-target.
    let body = seq(
        &["array sum ta", "print p"],
        &[
            ("2", 4, 1),
            ("1", 4, 0),
            ("symbol tb", 4, 2),
            ("bang", 4, 0),
            ("3", 4, 0),
        ],
        &[(4, 0, 5, 0)],
    );
    for m in PD_MODES {
        assert_eq!(
            qprints(&pt(&body, m)),
            ["p: 5", "p: 10", "p: 90"],
            "{:?}",
            m
        );
    }
}

#[test]
fn array_set_writes_the_named_table() {
    // `array set ta` re-targeted to `tb` writes `tb` (its cells); `array get` boxes read both tables back.
    let body = seq(
        &[
            "array set ta",
            "array get ta",
            "array get tb 0 3",
            "print a",
            "print b",
        ],
        &[
            ("7 8", 4, 0),
            ("symbol tb", 4, 2),
            ("5 6", 4, 0),
            ("bang", 5, 0),
            ("bang", 6, 0),
        ],
        &[(5, 0, 7, 0), (6, 0, 8, 0)],
    );
    for m in PD_MODES {
        assert_eq!(
            qprints(&pt(&body, m)),
            ["a: 7 8 3 4", "b: 5 6 30"],
            "{:?}",
            m
        );
    }
}

#[test]
fn array_random_draws_over_the_named_table() {
    // One seeded state: the same draws over `ta` and over `tb`, re-targeted between them.
    let draws = |obj: &str| {
        seq(
            &[obj, "print p"],
            &[("seed 7", 4, 0), ("bang", 4, 0), ("bang", 4, 0)],
            &[(4, 0, 5, 0)],
        )
    };
    let switched = seq(
        &["array random ta", "print p"],
        &[
            ("seed 7", 4, 0),
            ("bang", 4, 0),
            ("symbol tb", 4, 2),
            ("bang", 4, 0),
        ],
        &[(4, 0, 5, 0)],
    );
    for m in PD_MODES {
        let a = qprints(&pt(&draws("array random ta"), m));
        let b = qprints(&pt(&draws("array random tb"), m));
        assert_eq!(
            qprints(&pt(&switched, m)),
            [a[0].clone(), b[1].clone()],
            "{:?}",
            m
        );
    }
}

#[test]
fn each_unbuilt_shape_is_refused_naming_the_box() {
    let one = |m: &str| {
        seq(
            &["array sum ta", "print p"],
            &[(m, 4, 2), ("bang", 4, 0)],
            &[(4, 0, 5, 0)],
        )
    };
    let cases: Vec<(String, &str)> = vec![
        (
            one("symbol tz"),
            "`array sum` with a `symbol` naming `tz`, no table of the patch, into its table-name inlet 2 (message \
             box node 6; Pd posts \"array: couldn't find named array 'tz'\"",
        ),
        (
            one("symbol"),
            "`array sum` with a `symbol` with no argument into its table-name inlet 2 (message box node 6",
        ),
        (
            one("symbol 3"),
            "`array sum` with a `symbol` whose argument is not one constant plain symbol into its table-name inlet 2",
        ),
        (
            one("symbol \\$1"),
            "`array sum` with a `symbol` whose argument is not one constant plain symbol into its table-name inlet 2",
        ),
        (
            one("symbol ta tb"),
            "`array sum` with a `symbol` whose argument is not one constant plain symbol into its table-name inlet 2",
        ),
        (
            one("tb"),
            "`array sum` with a message other than `symbol NAME` into its table-name inlet 2 (message box node 6; \
             Pd: \"inlet: expected 'symbol' but got ...\")",
        ),
        (
            one("3"),
            "`array sum` with a message other than `symbol NAME` into its table-name inlet 2",
        ),
        (
            // A name relayed by an object (here `t a`), not a message box wired to the inlet.
            seq(
                &["array sum ta", "print p", "t a"],
                &[("symbol tb", 6, 0), ("bang", 4, 0)],
                &[(4, 0, 5, 0), (6, 0, 4, 2)],
            ),
            "`array sum` with a connection from node 6 into its table-name inlet 2, which is not a message box of \
             constant `symbol NAME` messages (a name that reaches the box at run time is not lowered)",
        ),
        (
            // `tb` is resized at run time by `array size tb` (a constant into inlet 0).
            seq(
                &["array sum ta", "print p", "array size tb"],
                &[("symbol tb", 4, 2), ("3", 6, 0), ("bang", 4, 0)],
                &[(4, 0, 5, 0)],
            ),
            "`array sum` re-targeted by a `symbol` over table `tb`, which `array size` resizes at run time (a \
             re-targeted box over a resized table is not built)",
        ),
        (
            // A resizing `array size` re-targeted itself.
            seq(
                &["array size ta", "print p"],
                &[("symbol tb", 4, 1), ("3", 4, 0)],
                &[(4, 0, 5, 0)],
            ),
            "`array size` re-targeted by a `symbol` over table `ta`, which `array size` resizes at run time",
        ),
        (
            // A struct-field box (`-s`: a pointer inlet in Pd) stays refused.
            seq(
                &["array sum -s s1 f1", "print p"],
                &[("bang", 4, 0)],
                &[(4, 0, 5, 0)],
            ),
            "`array sum` with a flag (`-s` / `-f`: a struct's array field)",
        ),
    ];
    for m in PD_MODES {
        for (body, want) in &cases {
            let e = refusal(&pt(body, m));
            assert!(e.contains(want), "{:?}: want `{}` in `{}`", m, want, e);
        }
    }
}

#[test]
fn a_symbol_box_into_a_name_inlet_writes_no_table() {
    // `[symbol tb(` names `tb`, but only re-targets the `array sum`: a control `tabread tb` still reads `tb`'s
    // constant contents.
    let body = seq(
        &["array sum ta", "print p", "tabread tb", "print r"],
        &[("symbol tb", 4, 2), ("bang", 4, 0), ("2", 6, 0)],
        &[(4, 0, 5, 0), (6, 0, 7, 0)],
    );
    for m in PD_MODES {
        assert_eq!(qprints(&pt(&body, m)), ["p: 170", "r: 30"], "{:?}", m);
    }
}

#[test]
fn hvcc_mode_keeps_the_class_refused() {
    let body = switched("array sum ta", 2, false);
    assert!(build(&pt(&body, CompatMode::Hvcc)).is_err());
}
