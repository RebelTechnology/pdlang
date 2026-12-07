//! Pd's empty symbol in the pd modes, against Pd 0.56 (src/ at f009fd8d): a message `symbol` with no argument reaches
//! an inlet as the symbol method with the empty symbol (`pd_typedmess`, src/m_class.c: `&s_` unless a symbol
//! argument follows), so a bare `[symbol(` box, `[foo symbol(` through `route foo` and `[list symbol(` through
//! `list trim` each deliver `symbol ""`: `print` writes `symbol ` (a trailing space), `list trim` sends the selector
//! `` (`print` writes `T: `) and `list length` counts one atom. Checked on the static loadbang schedule
//! (`Sim::emit`) and on the run-time queue (`QSim::emit`); tests/cases/emptysym.mk checks the same shapes against
//! libpd. hvcc mode keeps the bare one-atom `symbol`.
use super::pd_empty_symbol;
use crate::control::qsim::pd_empty_symbol_q;
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn atom_text(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The static loadbang schedule's prints `label: atoms`, the atoms joined by one space as Pd's console writes them
/// (an empty symbol leaves its space: `symbol `).
fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "{:?}: not the static schedule",
        mode
    );
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms.iter().map(atom_text).collect::<Vec<_>>().join(" ")
            )),
            _ => None,
        })
        .collect()
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The run-time queue's prints `label: atoms` for one host float into `[r go]`, in order.
fn queue_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let p = pt(body, mode);
    let events: Vec<HostEvent> = vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![1.0])), Err(512)];
    build_queue(&p)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .map(|(_, l, v)| {
            format!(
                "{}: {}",
                l,
                v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
            )
        })
        .collect()
}

/// `[SRC] -> [t b b b b]`, each outlet (right to left) a `[A(` into its own box, each box into `[print L]`: the
/// shapes of the bare `symbol` of pes_a_box.pd / pes_c_strip.pd.
fn fan(src: &str) -> String {
    let mut s = format!("#X obj 10 10 {};\n#X obj 10 40 t b b b b b;\n", src);
    let rows = [
        ("symbol", "print P", ""),
        ("symbol", "list trim", "T"),
        ("symbol", "list length", "N"),
        ("foo symbol", "route foo", "B"),
        ("list symbol", "list trim", "C"),
    ];
    s += "#X connect 0 0 1 0;\n";
    for (i, (m, o, p)) in rows.iter().enumerate() {
        let b = 2 + 3 * i;
        s += &format!("#X msg 10 70 {};\n#X obj 10 100 {};\n", m, o);
        s += &format!(
            "#X connect 1 {} {} 0;\n#X connect {} 0 {} 0;\n",
            4 - i,
            b,
            b,
            b + 1
        );
        if p.is_empty() {
            // `print P` is the row's second box: an idle `print` keeps three boxes a row.
            s += "#X obj 10 130 print Z;\n";
        } else {
            s += &format!(
                "#X obj 10 130 print {};\n#X connect {} 0 {} 0;\n",
                p,
                b + 1,
                b + 2
            );
        }
    }
    s
}

const WANT: [&str; 5] = ["P: symbol ", "T: ", "N: 1", "B: symbol ", "C: symbol "];

#[test]
fn a_bare_symbol_is_delivered_with_the_empty_symbol_in_the_pd_modes() {
    let s = |x: &str| MAtom::Sym(x.to_string());
    for pd in [true, false] {
        assert_eq!(pd_empty_symbol(pd, &[s("symbol"), s("x")]), None);
        assert_eq!(pd_empty_symbol(pd, &[s("list")]), None);
        assert_eq!(pd_empty_symbol(pd, &[MAtom::Bang]), None);
    }
    assert_eq!(
        pd_empty_symbol(true, &[s("symbol")]),
        Some(vec![s("symbol"), s("")])
    );
    assert_eq!(pd_empty_symbol(false, &[s("symbol")]), None);
    // A float first argument is the empty symbol too (`[symbol 5(`, `[symbol $1(` fed a float); a symbol or the
    // word `bang` is not.
    let f = MAtom::F(5.0);
    assert_eq!(
        pd_empty_symbol(true, &[s("symbol"), f.clone()]),
        Some(vec![s("symbol"), s("")])
    );
    assert_eq!(
        pd_empty_symbol(true, &[s("symbol"), f.clone(), s("x")]),
        Some(vec![s("symbol"), s("")])
    );
    assert_eq!(pd_empty_symbol(false, &[s("symbol"), f]), None);
    assert_eq!(pd_empty_symbol(true, &[s("symbol"), MAtom::Bang]), None);
    let q = |x: &str| QAtom::Sym(x.to_string());
    assert_eq!(
        pd_empty_symbol_q(true, &[q("symbol")]),
        Some(vec![q("symbol"), q("")])
    );
    assert_eq!(pd_empty_symbol_q(false, &[q("symbol")]), None);
    assert_eq!(pd_empty_symbol_q(true, &[q("symbol"), q("x")]), None);
    let qf = QAtom::F(QV::K(3.0));
    assert_eq!(
        pd_empty_symbol_q(true, &[q("symbol"), qf.clone()]),
        Some(vec![q("symbol"), q("")])
    );
    assert_eq!(pd_empty_symbol_q(false, &[q("symbol"), qf]), None);
    let id = QAtom::Id(QV::K(1.0));
    assert_eq!(pd_empty_symbol_q(true, &[q("symbol"), id]), None);
}

#[test]
fn the_static_schedule_prints_trims_and_counts_the_empty_symbol() {
    for m in PD {
        assert_eq!(static_prints(&fan("loadbang"), m), WANT, "{:?}", m);
    }
}

#[test]
fn the_queue_prints_trims_and_counts_the_empty_symbol() {
    for m in PD {
        assert_eq!(queue_prints(&fan("r go"), m), WANT, "{:?}", m);
    }
}

#[test]
fn list_length_and_trim_of_the_empty_symbol_and_of_symbol_x() {
    // `[symbol(` and `[symbol x(` into `list length` and `list trim`: one atom each, the selector `` / `x`.
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 t b b b b;\n\
                #X msg 10 70 symbol;\n#X msg 60 70 symbol x;\n#X msg 110 70 symbol;\n#X msg 160 70 symbol x;\n\
                #X obj 10 100 list length;\n#X obj 110 100 list trim;\n\
                #X obj 10 130 print N;\n#X obj 110 130 print T;\n\
                #X connect 0 0 1 0;\n#X connect 1 3 2 0;\n#X connect 1 2 3 0;\n#X connect 1 1 4 0;\n\
                #X connect 1 0 5 0;\n#X connect 2 0 6 0;\n#X connect 3 0 6 0;\n#X connect 4 0 7 0;\n\
                #X connect 5 0 7 0;\n#X connect 6 0 8 0;\n#X connect 7 0 9 0;\n";
    for m in PD {
        assert_eq!(
            static_prints(body, m),
            ["N: 1", "N: 1", "T: ", "T: x"],
            "{:?}",
            m
        );
    }
}

#[test]
fn hvcc_mode_keeps_the_bare_symbol() {
    let body = "#X obj 10 10 loadbang;\n#X msg 10 40 symbol;\n#X obj 10 70 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let plan = ControlPlan::build(&pt(body, CompatMode::Hvcc))
        .expect("builds")
        .expect("engaged");
    let atoms: Vec<&Vec<MAtom>> = plan
        .root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => Some(atoms),
            _ => None,
        })
        .collect();
    assert_eq!(atoms, [&vec![MAtom::Sym("symbol".to_string())]]);
}
