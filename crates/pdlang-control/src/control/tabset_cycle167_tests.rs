//! Cycle 167 (w1-tabset, D5 / B-OP10 step 3d): a constant `set NAME` re-targets a libpd / pdlang-mode control
//! `tabread` / `tabread4` / `tabwrite` (pure-data f009fd8d src/d_array.c:823 / :891 / :946 store the name; every float
//! looks the table up again, :804 / :855 / :924). The tables a box can take are its own and every table a `set` in a
//! message box wired to its inlet 0 names (`pd_tab_set_names`); a cell holds the current one and each float dispatches
//! on it (qsim.rs `QSim::pd_tab_q`). Run here through `desugar_gui` and `ControlPlan::build` on the queue's reference
//! machine. Every shape not built is refused with a text naming the box; hvcc mode is unchanged. The renders against
//! libpd: 35ea9b65:harness/evidence/tabset-cycle167/RESULTS.md.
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

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

/// The values the queue plan prints on its reference machine (48 kHz, `samples`), as `label: atoms`.
fn qprints(p: &Patch, samples: u64) -> Vec<String> {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
        .run(48000.0, samples)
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

/// A patch: node 0 `loadbang` -> node 1 `t b ...`, whose outlets send `steps` in order (right to left); nodes 2.. are
/// `objs` (each an object's text); each step `(message, node, inlet)` is a message box (after the objects) wired to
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
    s.push_str("#X connect 0 0 1 0;\n");
    let first = 2 + objs.len();
    for (i, (_, node, inlet)) in steps.iter().enumerate() {
        s.push_str(&format!(
            "#X connect 1 {} {} 0;\n#X connect {} 0 {} {};\n",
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

/// Nodes 2-5: `table ta 4`, `table tb 7`, a `tabread ta` (node 4) printing as `r` (node 5).
const TR: [&str; 4] = ["table ta 4", "table tb 7", "tabread ta", "print r"];

#[test]
fn a_constant_set_retargets_tabread_and_back() {
    // Nodes 6-7: `array set ta` / `array set tb` fill ta = 1 2 3 4 and tb = 10 .. 70 first; then `tabread ta` is
    // switched to tb and back.
    let objs = [TR[0], TR[1], TR[2], TR[3], "array set ta", "array set tb"];
    let r = 4;
    let steps = [
        ("1 2 3 4", 6, 0),
        ("10 20 30 40 50 60 70", 7, 0),
        ("2", r, 0),
        ("9", r, 0),
        ("set tb", r, 0),
        ("2", r, 0),
        ("9", r, 0),
        ("-1", r, 0),
        ("set ta", r, 0),
        ("9", r, 0),
        ("set tb", r, 0),
        ("set tb", r, 0),
        ("3", r, 0),
    ];
    let body = seq(&objs, &steps, &[(4, 0, 5, 0)]);
    for m in PD_MODES {
        let got = qprints(&pt(&body, m), 64);
        let want: Vec<String> = ["3", "4", "30", "70", "10", "4", "40"]
            .iter()
            .map(|v| format!("r: {}", v))
            .collect();
        assert_eq!(got, want, "{:?}", m);
    }
}

#[test]
fn a_constant_set_retargets_tabwrite_and_its_writes_reach_the_readers() {
    // Node 6 `tabwrite ta` writes 5 at 1, is switched to tb, writes 7 at 2 and 8 at 9 (clamped to 6), back to ta, 9 at
    // 0; node 7 `tabread tb` (printing as `rb`, node 8) reads tb, `tabread ta` (node 4) reads ta.
    let objs = [
        TR[0],
        TR[1],
        TR[2],
        TR[3],
        "tabwrite ta",
        "tabread tb",
        "print rb",
    ];
    let (w, ra, rb) = (6, 4, 7);
    let steps = [
        ("5 1", w, 0),
        ("set tb", w, 0),
        ("7 2", w, 0),
        ("8 9", w, 0),
        ("set ta", w, 0),
        ("9 0", w, 0),
        ("2", rb, 0),
        ("6", rb, 0),
        ("1", rb, 0),
        ("0", ra, 0),
        ("1", ra, 0),
        ("2", ra, 0),
    ];
    let body = seq(&objs, &steps, &[(4, 0, 5, 0), (7, 0, 8, 0)]);
    for m in PD_MODES {
        let p = pt(&body, m);
        let init = pd_mtab_init(&p).expect("resolves");
        assert!(
            init.contains_key("ta") && init.contains_key("tb"),
            "{:?}: {:?}",
            m,
            init.keys()
        );
        let got = qprints(&p, 64);
        assert_eq!(
            got,
            vec!["rb: 7", "rb: 8", "rb: 0", "r: 9", "r: 5", "r: 0"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_constant_set_retargets_tabread4() {
    // Node 4 `tabread4 ta` over zeros (4 points), then over tb filled 0 1 4 9 16 25 36 (7 points) by node 6.
    let objs = [TR[0], TR[1], "tabread4 ta", TR[3], "array set tb"];
    let q = 4;
    let steps = [
        ("0 1 4 9 16 25 36", 6, 0),
        ("2.5", q, 0),
        ("set tb", q, 0),
        ("2.5", q, 0),
        ("9", q, 0),
        ("0", q, 0),
    ];
    let body = seq(&objs, &steps, &[(4, 0, 5, 0)]);
    for m in PD_MODES {
        let got = qprints(&pt(&body, m), 64);
        // Pd's tabread4_float: f >= npoints - 2 -> vec[npoints - 2]; f <= 1 -> vec[1]; 2.5 over a=1, b=4, c=9, d=16.
        let want = format!(
            "r: {}",
            pd_tabread4(&[0.0, 1.0, 4.0, 9.0, 16.0, 25.0, 36.0], 2.5)
        );
        assert_eq!(
            got,
            vec!["r: 0".to_string(), want, "r: 25".into(), "r: 1".into()],
            "{:?}",
            m
        );
    }
}

#[test]
fn each_unbuilt_set_is_refused_by_name() {
    // The first message box is node 6 (after TR's four objects).
    let one = |m: &str| seq(&TR, &[(m, 4, 0), ("1", 4, 0)], &[(4, 0, 5, 0)]);
    let cases: Vec<(String, &str)> = vec![
        (
            one("set"),
            "`tabread` with a `set` with no argument (message box node 6; Pd: bad arguments for message `set`)",
        ),
        (
            one("set 3"),
            "`tabread` with a `set` whose argument is not one constant plain symbol (message box node 6)",
        ),
        (
            one("set tb ta"),
            "`tabread` with a `set` whose argument is not one constant plain symbol (message box node 6)",
        ),
        (
            one("set \\$1"),
            "`tabread` with a `set` whose argument is not one constant plain symbol (message box node 6)",
        ),
        (
            one("set tz"),
            "`tabread` with a `set` naming `tz`, no table of the patch (message box node 6; Pd posts \"tz: no such \
             array\"",
        ),
        (
            // A candidate table `array size` (node 6) resizes at run time.
            seq(
                &[TR[0], TR[1], TR[2], TR[3], "array size tb"],
                &[("3", 6, 0), ("set tb", 4, 0), ("1", 4, 0)],
                &[(4, 0, 5, 0)],
            ),
            "`tabread` re-targeted by a `set` over table `tb`, which `array size` resizes at run time",
        ),
        (
            // A `set` relayed through a `t a` (node 6): not one of the box's tables.
            seq(
                &[TR[0], TR[1], "tabwrite ta", TR[3], "t a"],
                &[("set tb", 6, 0), ("1", 4, 0)],
                &[(6, 0, 4, 0)],
            ),
            "`tabwrite` a `set` naming another table (it re-targets the box at run time) that does not come from a \
             message box wired to its inlet 0",
        ),
        (
            // `tabread4`, the same rule.
            seq(
                &[TR[0], TR[1], "tabread4 ta", TR[3]],
                &[("set tz", 4, 0), ("1", 4, 0)],
                &[(4, 0, 5, 0)],
            ),
            "`tabread4` with a `set` naming `tz`, no table of the patch",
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
fn the_box_tables_are_its_own_then_each_set_name_once() {
    let p = pt(
        &seq(&TR, &[("set ta", 4, 0), ("1", 4, 0)], &[(4, 0, 5, 0)]),
        CompatMode::Libpd,
    );
    let n = p.nodes.iter().find(|n| n.name == "tabread").expect("box");
    assert_eq!(pd_tab_set_names(&p, n), Ok(vec!["ta".to_string()]));
    // `set tb` twice and a `set ta` in one box with a float (`set tb, 3`): ta then tb.
    let p = pt(
        &seq(
            &TR,
            &[("set tb", 4, 0), ("set ta \\, 3", 4, 0), ("set tb", 4, 0)],
            &[(4, 0, 5, 0)],
        ),
        CompatMode::Libpd,
    );
    let n = p.nodes.iter().find(|n| n.name == "tabread").expect("box");
    assert_eq!(
        pd_tab_set_names(&p, n),
        Ok(vec!["ta".to_string(), "tb".to_string()])
    );
}

#[test]
fn hvcc_mode_is_unchanged() {
    // hvcc mode never reaches the pd-mode table code (`QSim::pd_tab_q`): the patch lowers as on master 26be44fd (hvcc's
    // own `tabread` handles `set`); its IR is checked unchanged by the hvcc irdiff (RESULTS.md).
    let body = seq(&TR, &[("set tb", 4, 0), ("1", 4, 0)], &[(4, 0, 5, 0)]);
    assert!(build(&pt(&body, CompatMode::Hvcc)).is_ok());
}
