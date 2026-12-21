//! A one-float list (`[list 0.5(`) into a signal object in libpd / pdlang mode is that float, as Pd's `inlet_list`
//! and `pd_defaultlist` make it (src/m_obj.c at f009fd8d): on the static loadbang schedule, the timed path and the
//! run-time queue the patch's plan is the one of the same patch with `[0.5(`. hvcc mode keeps its refusal. The
//! renders against libpd: `tests/patches/listsig/` (rows of `tests/cases/listsig.mk`).
use super::{pd_list_float, MAtom};
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

/// The plan of `body` with `MSG` replaced by `msg`, as text.
fn plan_of(body: &str, msg: &str, mode: CompatMode) -> Result<String, Diag> {
    let p = pt(&body.replace("MSG", msg), mode);
    ControlPlan::build(&p).map(|plan| format!("{:?}", plan))
}

/// Which route a plan text took.
fn route(plan: &str) -> &'static str {
    if plan.contains("queue: Some(") {
        "queue"
    } else if plan.contains("timed: Some(") {
        "timed"
    } else {
        "static"
    }
}

/// `loadbang -> [MSG( -> <target>`, with `target` boxes from node 2 and the box's edges given.
fn chain(target: &str, edges: &str) -> String {
    format!(
        "#X obj 20 20 loadbang;\n#X msg 20 50 MSG;\n{}#X connect 0 0 1 0;\n{}",
        target, edges
    )
}

/// `loadbang -> metro 100 -> [MSG( -> <target>` with an `[r pin]` into the metro: the run-time queue.
fn metro_chain(target: &str, edges: &str) -> String {
    format!(
        "#X obj 20 20 loadbang;\n#X obj 20 50 metro 100;\n#X msg 20 80 MSG;\n#X obj 20 110 r pin;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n{}",
        target, edges
    )
}

/// (name, value, target boxes from node `first`, edges from message box `m`): each target reads the value as a float.
fn targets(m: usize, first: usize) -> Vec<(&'static str, &'static str, String, String)> {
    let (a, b, c) = (first, first + 1, first + 2);
    vec![
        (
            "sig~",
            "0.5",
            "#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n".to_string(),
            format!("#X connect {m} 0 {a} 0;\n#X connect {a} 0 {b} 0;\n"),
        ),
        (
            "osc~ frequency",
            "440",
            "#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n".to_string(),
            format!("#X connect {m} 0 {a} 0;\n#X connect {a} 0 {b} 0;\n"),
        ),
        (
            "osc~ phase",
            "0.5",
            "#X obj 0 0 sig~ 220;\n#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n".to_string(),
            format!("#X connect {m} 0 {b} 1;\n#X connect {a} 0 {b} 0;\n#X connect {b} 0 {c} 0;\n"),
        ),
        (
            "phasor~",
            "440",
            "#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n".to_string(),
            format!("#X connect {m} 0 {a} 0;\n#X connect {a} 0 {b} 0;\n"),
        ),
        (
            "line~",
            "0.5",
            "#X obj 0 0 line~;\n#X obj 0 0 dac~;\n".to_string(),
            format!("#X connect {m} 0 {a} 0;\n#X connect {a} 0 {b} 0;\n"),
        ),
        (
            "lop~ cutoff",
            "100",
            "#X obj 0 0 noise~;\n#X obj 0 0 lop~ 5000;\n#X obj 0 0 dac~;\n".to_string(),
            format!("#X connect {m} 0 {b} 1;\n#X connect {a} 0 {b} 0;\n#X connect {b} 0 {c} 0;\n"),
        ),
        (
            "vline~",
            "0.5",
            "#X obj 0 0 vline~;\n#X obj 0 0 dac~;\n".to_string(),
            format!("#X connect {m} 0 {a} 0;\n#X connect {a} 0 {b} 0;\n"),
        ),
    ]
}

/// On the static loadbang schedule (the queue for `vline~`, which the static schedule does not drive), each
/// target's plan for `list <v>` is its plan for `<v>`.
#[test]
fn listsig_static_list_is_float() {
    for mode in PD_MODES {
        for (name, v, boxes, edges) in targets(1, 2) {
            let body = chain(&boxes, &edges);
            let float = plan_of(&body, v, mode).unwrap_or_else(|e| panic!("{name}: {e}"));
            let list = plan_of(&body, &format!("list {v}"), mode);
            assert_eq!(list.as_ref(), Ok(&float), "{:?} {}", mode, name);
            let want = if name == "vline~" { "queue" } else { "static" };
            assert_eq!(route(&float), want, "{:?} {}", mode, name);
        }
    }
}

/// On the run-time queue (a `metro`), each target's plan for `list <v>` is its plan for `<v>`.
#[test]
fn listsig_queue_list_is_float() {
    for mode in PD_MODES {
        for (name, v, boxes, edges) in targets(2, 4) {
            let body = metro_chain(&boxes, &edges);
            let float = plan_of(&body, v, mode).unwrap_or_else(|e| panic!("{name}: {e}"));
            let list = plan_of(&body, &format!("list {v}"), mode);
            assert_eq!(list.as_ref(), Ok(&float), "{:?} {}", mode, name);
            assert_eq!(route(&float), "queue", "{:?} {}", mode, name);
        }
    }
}

/// On the timed path (a `snapshot~` and `del` bangs), `list 0.5` into a `sig~` sets it as `0.5` does.
#[test]
fn listsig_timed_list_is_float() {
    let body = "#X obj 20 20 loadbang;\n#X obj 20 50 del 5;\n#X msg 20 80 MSG;\n#X obj 20 110 sig~;\n\
                #X obj 20 140 dac~;\n#X obj 20 170 del 20;\n#X obj 20 200 snapshot~;\n#X obj 20 230 print snap;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                #X connect 3 0 6 0;\n#X connect 0 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in PD_MODES {
        let float = plan_of(body, "0.5", mode).expect("lowers");
        assert_eq!(route(&float), "timed", "{:?}", mode);
        assert_eq!(plan_of(body, "list 0.5", mode), Ok(float), "{:?}", mode);
    }
}

/// A one-float list from a `[t l]` and from a `[list append]` (a float in) into a `*~`'s right inlet: the plan of
/// the same patch with a `[t f]` / no list object, at load and from a `metro`.
#[test]
fn listsig_list_objects() {
    let mul = "#X obj 0 0 sig~ 1;\n#X obj 0 0 *~;\n#X obj 0 0 dac~;\n";
    for mode in PD_MODES {
        for obj in ["t l", "list append"] {
            let body = chain(
                &format!("#X obj 0 0 {};\n{}", obj, mul),
                "#X connect 1 0 2 0;\n#X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            );
            let p = pt(&body.replace("MSG", "0.5"), mode);
            let plan = ControlPlan::build(&p)
                .unwrap_or_else(|e| panic!("{obj}: {e}"))
                .expect("engaged");
            let sets: Vec<f32> = plan
                .root_ops
                .iter()
                .filter_map(|o| match o {
                    CtlOp::SigSet { v, .. } => Some(*v),
                    _ => None,
                })
                .collect();
            assert_eq!(sets, vec![0.5], "{:?} {}", mode, obj);
            let q = metro_chain(
                &format!("#X obj 0 0 {};\n{}", obj, mul),
                "#X connect 2 0 4 0;\n#X connect 4 0 6 1;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n",
            );
            let qp = plan_of(&q, "0.5", mode).unwrap_or_else(|e| panic!("{obj}: {e}"));
            assert_eq!(route(&qp), "queue", "{:?} {}", mode, obj);
        }
    }
}

/// hvcc mode keeps its refusal of a `list` word on the static schedule.
#[test]
fn listsig_hvcc_unchanged() {
    let body = chain(
        "#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n",
        "#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    );
    let e = plan_of(&body, "list 0.5", CompatMode::Hvcc).expect_err("refused");
    assert!(
        e.text().contains("symbol atom `list`: symbols other than `stop` are not supported by the static schedule"),
        "{}",
        e
    );
}

/// The normalisation itself: a one-float list into a signal object in the pd modes, nothing else.
#[test]
fn listsig_pd_list_float() {
    let node = |name: &str| Node {
        index: NodeId::new(0),
        kind: NodeKind::Object,
        name: name.to_string(),
        args: Vec::new(),
        body: Vec::new(),
    };
    let list = |v: &[MAtom]| [vec![MAtom::Sym("list".to_string())], v.to_vec()].concat();
    let one = list(&[MAtom::F(0.5)]);
    assert_eq!(pd_list_float(true, &node("sig~"), &one), Some(0.5));
    assert_eq!(pd_list_float(true, &node("vline~"), &one), Some(0.5));
    assert_eq!(pd_list_float(false, &node("sig~"), &one), None, "hvcc mode");
    assert_eq!(
        pd_list_float(true, &node("print"), &one),
        None,
        "a control object"
    );
    let two = list(&[MAtom::F(0.5), MAtom::F(0.25)]);
    assert_eq!(pd_list_float(true, &node("sig~"), &two), None, "two floats");
    let sym = list(&[MAtom::Sym("x".to_string())]);
    assert_eq!(pd_list_float(true, &node("sig~"), &sym), None, "a symbol");
    assert_eq!(pd_list_float(true, &node("sig~"), &[MAtom::F(0.5)]), None);
}
