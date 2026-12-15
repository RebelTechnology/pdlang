//! An abstraction's creation arguments parsed at load into a signal object on the pd modes' static loadbang
//! schedule: each patch is the body of an abstraction given `gain 0.5`, its `$1 $2` already substituted, so a
//! `list append gain 0.5` / `list prepend gain`, a `route gain` / `sel gain` with a symbol case and Pd's `symbol`
//! carry the symbol `gain` to the box that turns it into a float for a `sig~`. Each expected value and print is
//! libpd's trace of the abstraction of the same shape (`tests/patches/absarg/`, rows of `tests/cases/absarg.mk`).
//! A symbol, or a list led by one, reaching the signal object itself stays refused, as does `[list gain 0.5]`
//! (vanilla Pd creates no box: "list gain: unknown function"); hvcc mode keeps every refusal.
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const NOT_MODELLED: &str = "value computation is not modelled by the static loadbang schedule";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn build_in(body: &str, mode: CompatMode) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&pt(body, mode))
}

fn atom(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The loadbang instant's `sig~` values and print lines (`label: atoms`) of the static schedule's plan.
fn run(body: &str, mode: CompatMode) -> (Vec<f32>, Vec<String>) {
    let plan = build_in(body, mode)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "{:?}: not the static schedule",
        mode
    );
    let mut sig = Vec::new();
    let mut prints = Vec::new();
    for o in &plan.root_ops {
        match o {
            CtlOp::SigSet { v, .. } => sig.push(*v),
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms.iter().map(atom).collect();
                prints.push(format!("{}: {}", label, t.join(" ")).trim_end().to_string());
            }
            _ => {}
        }
    }
    (sig, prints)
}

fn pd_builds(body: &str, sig: &[f32], prints: &[&str]) {
    for m in PD {
        let (s, p) = run(body, m);
        assert_eq!(s, sig, "{:?}: sig~ values", m);
        assert_eq!(p, prints, "{:?}: prints", m);
    }
}

fn refused_in(body: &str, modes: &[CompatMode], want: &str) {
    for m in modes {
        let e = build_in(body, *m).expect_err("refused");
        assert!(e.text().contains(want), "{:?}: {}", m, e);
    }
}

/// `loadbang -> <chain> -> sig~ -> dac~`, the chain's last box also into `print v`. `boxes`: the chain in order, box
/// `i` into the next's left inlet by its outlet `outs[i]` (0 when `outs` is shorter).
fn chain(boxes: &[&str], outs: &[usize]) -> String {
    let mut s = String::from("#X obj 0 0 loadbang;\n");
    for b in boxes {
        s.push_str(&format!("#X obj 0 0 {};\n", b));
    }
    let k = boxes.len();
    s.push_str("#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 print v;\n");
    for i in 0..k {
        let o = if i == 0 {
            0
        } else {
            outs.get(i - 1).copied().unwrap_or(0)
        };
        s.push_str(&format!("#X connect {} {} {} 0;\n", i, o, i + 1));
    }
    let last = outs.get(k - 1).copied().unwrap_or(0);
    s.push_str(&format!("#X connect {} {} {} 0;\n", k, last, k + 1));
    s.push_str(&format!("#X connect {} {} {} 0;\n", k, last, k + 3));
    s.push_str(&format!("#X connect {} 0 {} 0;\n", k + 1, k + 2));
    s
}

#[test]
fn list_append_trim_route_reaches_the_signal_object() {
    // paa_trim / paa_trim_up: the list `gain 0.5`, trimmed to the message `gain 0.5`, matched by its selector.
    pd_builds(
        &chain(&["list append gain 0.5", "list trim", "route gain"], &[]),
        &[0.5],
        &["v: 0.5"],
    );
    pd_builds(
        &chain(
            &[
                "list append gain 0.5",
                "list trim",
                "route gain",
                "unpack f",
            ],
            &[],
        ),
        &[0.5],
        &["v: 0.5"],
    );
}

#[test]
fn list_split_and_length_of_a_symbol_led_list() {
    // paa_split: the tail `0.5` by outlet 1; paa_length: two atoms, / 4.
    pd_builds(
        &chain(
            &["list append gain 0.5", "list split 1", "unpack f"],
            &[0, 1],
        ),
        &[0.5],
        &["v: 0.5"],
    );
    pd_builds(
        &chain(&["list append gain 0.5", "list length", "/ 4"], &[]),
        &[0.5],
        &["v: 0.5"],
    );
}

#[test]
fn symbol_case_of_sel_and_list_prepend_route() {
    // paa_symsel: `symbol gain` matches `sel gain`'s case, which bangs `f 0.5`.
    pd_builds(
        &chain(&["symbol gain", "sel gain", "f 0.5"], &[]),
        &[0.5],
        &["v: 0.5"],
    );
    // paa_prepend: `0.5` prepended with `gain`, trimmed, `route freq gain`'s case 1.
    pd_builds(
        &chain(
            &["f 0.5", "list prepend gain", "list trim", "route freq gain"],
            &[0, 0, 0, 1],
        ),
        &[0.5],
        &["v: 0.5"],
    );
}

#[test]
fn shapes_pd_leaves_silent_send_nothing() {
    // paa_noroute: the list `gain 0.5` into route's list method matches no case.
    pd_builds(
        &chain(&["list append gain 0.5", "route gain"], &[]),
        &[],
        &[],
    );
    // paa_symrt: `symbol gain`'s selector is `symbol`, so `route gain` rejects it (its reject outlet unconnected).
    pd_builds(
        &chain(&["symbol gain", "route gain", "f 0.5"], &[]),
        &[],
        &[],
    );
}

#[test]
fn an_anything_into_f_is_pds_no_method_post() {
    // paa_rtrej: route's reject outlet sends `gain 0.5` into `f 0.25`: Pd's "float: no method for 'gain'", and
    // nothing is sent. The post is an `error` print.
    let body = chain(
        &["list append gain 0.5", "list trim", "route freq", "f 0.25"],
        &[0, 0, 1],
    );
    for m in PD {
        let (s, p) = run(&body, m);
        assert!(s.is_empty(), "{:?}: {:?}", m, s);
        assert_eq!(p, ["error: float: no method for 'gain'"], "{:?}", m);
    }
    let body = chain(&["list append gain 0.5", "list trim", "i"], &[]);
    for m in PD {
        let (s, p) = run(&body, m);
        assert!(s.is_empty(), "{:?}: {:?}", m, s);
        assert_eq!(p, ["error: int: no method for 'gain'"], "{:?}", m);
    }
}

#[test]
fn a_symbol_into_the_signal_object_stays_refused() {
    // The symbol `gain`, the list `gain 0.5` and the message `gain 0.5` straight into the `sig~`: Pd posts
    // "inlet: expected 'signal' but got ..."; the static schedule keeps its refusal.
    refused_in(
        &chain(&["symbol gain"], &[]),
        &PD,
        "is not a supported control target",
    );
    refused_in(&chain(&["list append gain 0.5"], &[]), &PD, NOT_MODELLED);
    refused_in(
        &chain(&["list append gain 0.5", "list trim"], &[]),
        &PD,
        NOT_MODELLED,
    );
    // A symbol into `f`: Pd's `pdfloat_symbol` converts it or posts; not modelled.
    refused_in(&chain(&["symbol gain", "f"], &[]), &PD, NOT_MODELLED);
}

#[test]
fn list_with_a_symbol_function_name_stays_refused() {
    // paa_op: `[list gain 0.5]`, which vanilla Pd does not create.
    refused_in(
        &chain(&["list gain 0.5", "route gain"], &[]),
        &PD,
        NOT_MODELLED,
    );
}

#[test]
fn hvcc_mode_keeps_its_refusals() {
    let hv = [CompatMode::Hvcc];
    refused_in(
        &chain(&["list append gain 0.5", "list trim", "route gain"], &[]),
        &hv,
        "",
    );
    refused_in(&chain(&["symbol gain", "sel gain", "f 0.5"], &[]), &hv, "");
}
