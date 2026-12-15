//! Pd's control `[log]` in libpd / pdlang mode (src/x_arithmetic.c at f009fd8d, `binop1_log_bang` 643-652): a binop
//! ([`BinOp::PdLog`]) with the base in f2 (its right inlet and creation argument), a bang re-outputting from the
//! stored operands, on the static loadbang schedule and on the run-time queue's reference machine. hvcc mode keeps
//! the one-inlet unop and its refusals. The renders against libpd are the compliance suite's `ppdlog_` rows
//! (`tests/cases/pdlog.mk`).
use super::super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pp(body: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// The static plan's float prints, in order.
fn static_prints(p: &Patch) -> Vec<f32> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => match atoms.first() {
                Some(MAtom::F(v)) => Some(*v),
                _ => Some(f32::NAN),
            },
            _ => None,
        })
        .collect()
}

/// The queue's reference-machine float prints over `ms` milliseconds at 48 kHz.
fn queue_prints(p: &Patch, ms: u64) -> Vec<f32> {
    build_queue(p)
        .unwrap()
        .run(48000.0, 48 * ms)
        .into_iter()
        .map(|(_, _, v)| match v.first() {
            Some(TVal::F(x)) => *x,
            _ => f32::NAN,
        })
        .collect()
}

/// `binop1_log_bang`'s branches, the compile-time and the run-time form alike: -1000 for `0 >= f1`, the natural
/// log for `0 >= f2`, the quotient of the two `logf`s otherwise (a base of 1 divides by 0; a NaN f1 takes logf).
#[test]
fn pd_log_branches() {
    let l = |x: f32| x.ln();
    let cases: [(f32, f32, f32); 10] = [
        (0.0, 2.0, -1000.0),
        (-5.0, 0.0, -1000.0),
        (-0.0, 10.0, -1000.0),
        (8.0, 0.0, l(8.0)),
        (8.0, -3.0, l(8.0)),
        (8.0, 2.0, l(8.0) / l(2.0)),
        (1000.0, 10.0, l(1000.0) / l(10.0)),
        (0.5, 0.25, l(0.5) / l(0.25)),
        (8.0, 1.0, f32::INFINITY),
        (0.5, 1.0, f32::NEG_INFINITY),
    ];
    for (f1, f2, want) in cases {
        assert_eq!(pd_log2(f1, f2).to_bits(), want.to_bits(), "{} {}", f1, f2);
        assert_eq!(rt_binop(BinOp::PdLog, f1, f2).to_bits(), want.to_bits());
        assert_eq!(
            binop_eval(BinOp::PdLog, f1, f2).unwrap().to_bits(),
            want.to_bits()
        );
    }
    assert!(pd_log2(f32::NAN, 2.0).is_nan());
    assert!(pd_log2(1.0, 1.0).is_nan());
    // A NaN result is refused at compile time (its sign is target-defined), as for every binop.
    assert!(binop_eval(BinOp::PdLog, 1.0, 1.0).is_err());
}

/// `log` is a binop in the pd modes and hvcc's one-inlet unop in hvcc mode; the other unops are unops in every mode.
#[test]
fn log_class_by_mode() {
    assert_eq!(binop_of_mode("log", true), Some(BinOp::PdLog));
    assert_eq!(unop_of_mode("log", true), None);
    assert_eq!(binop_of_mode("log", false), None);
    assert_eq!(unop_of_mode("log", false), Some(UnOp::Log));
    for nm in ["exp", "abs", "sqrt", "wrap"] {
        assert_eq!(binop_of_mode(nm, true), None);
        assert!(unop_of_mode(nm, true).is_some());
    }
    assert_eq!(pd_binop(BinOp::PdLog, true), BinOp::PdLog);
}

/// `loadbang -> [t b b b]`: 10 into `[log]`'s right inlet, then `2, bang` into its left; `8` into `[log 2]`; a bang
/// into `[log 0]` before any float.
const STATIC_BODY: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 10;\n#X msg 0 0 2 \\, bang;\n\
    #X msg 0 0 8;\n#X obj 0 0 log;\n#X obj 0 0 log 2;\n#X msg 0 0 bang;\n#X obj 0 0 log 0;\n#X obj 0 0 print P;\n\
    #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 5 1;\n\
    #X connect 3 0 5 0;\n#X connect 4 0 6 0;\n#X connect 0 0 7 0;\n#X connect 7 0 8 0;\n\
    #X connect 5 0 9 0;\n#X connect 6 0 9 0;\n#X connect 8 0 9 0;\n";

/// Static path: the base inlet, the creation argument and the bang, both pd modes; hvcc mode keeps its refusal of
/// the inlet-1 connection.
#[test]
fn static_path_base_arg_bang() {
    let q = 2.0f32.ln() / 10.0f32.ln();
    let want = [q, q, 3.0, -1000.0];
    for m in PD_MODES {
        let got = static_prints(&pp(STATIC_BODY, m));
        assert!(same(&got, &want), "{:?}: {:?} vs {:?}", m, got, want);
    }
    let no_args = STATIC_BODY
        .replace("log 2;", "log;")
        .replace("log 0;", "log;");
    let e = ControlPlan::build(&pp(&no_args, CompatMode::Hvcc)).unwrap_err();
    assert!(
        e.text()
            .contains("a control unop has one inlet in hvcc (no inlet 1)"),
        "{}",
        e
    );
}

/// hvcc mode keeps the creation-argument refusal; the pd modes take the argument as the base.
#[test]
fn creation_arg_by_mode() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 8;\n#X obj 0 0 log 2;\n#X obj 0 0 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for m in PD_MODES {
        assert_eq!(static_prints(&pp(body, m)), vec![3.0], "{:?}", m);
    }
    let e = ControlPlan::build(&pp(body, CompatMode::Hvcc)).unwrap_err();
    assert!(
        e.text()
            .contains("a control unop takes no creation arg in hvcc"),
        "{}",
        e
    );
    // Pd reads the first arg and drops the rest (`[log 2 9]` is base 2); a symbol first arg fails Pd's creation.
    let extra = body.replace("log 2", "log 2 9");
    let sym = body.replace("log 2", "log foo");
    for m in PD_MODES {
        assert_eq!(static_prints(&pp(&extra, m)), vec![3.0], "{:?}", m);
        let e = ControlPlan::build(&pp(&sym, m)).unwrap_err();
        assert!(
            e.text().contains(
                "`log` creation arg 1 is not a number: vanilla Pd does not create the object"
            ),
            "{:?}: {}",
            m,
            e
        );
    }
    // The other unops' Pd creators read no argument: the front end's `drop_extra_bus_words` drops it with an
    // `extra-arguments` warning before the plan sees the box, so `[sqrt 2]` is Pd's `[sqrt]`. The plan alone keeps
    // the refusal (hvcc mode never drops it).
    let sq = body.replace("log 2", "sqrt 2");
    for m in PD_MODES {
        let (p, w) = drop_extra_bus_words(&pp(&sq, m));
        assert_eq!(w.len(), 1, "{:?}: {:?}", m, w);
        assert_eq!(w[0].name, crate::control::warn::EXTRA_ARGUMENTS);
        assert_eq!(static_prints(&p), vec![8f32.sqrt()], "{:?}", m);
        let e = ControlPlan::build(&pp(&sq, m)).unwrap_err();
        assert!(
            e.text()
                .contains("a control unop takes no creation arg in hvcc"),
            "{:?}: {}",
            m,
            e
        );
    }
    let (p, w) = drop_extra_bus_words(&pp(&sq, CompatMode::Hvcc));
    assert!(w.is_empty(), "{:?}", w);
    let e = ControlPlan::build(&p).unwrap_err();
    assert!(
        e.text()
            .contains("a control unop takes no creation arg in hvcc"),
        "{}",
        e
    );
}

/// Run-time queue: per metro tick a counter c into `[log]`'s right inlet, then 8 and a bang into its left, and c
/// into `[log 2]`.
#[test]
fn queue_path_base_and_bang() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b b f;\n\
                #X msg 0 0 8;\n#X obj 0 0 log;\n#X obj 0 0 log 2;\n#X obj 0 0 print P;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                #X connect 2 0 4 0;\n#X connect 4 2 6 1;\n#X connect 4 2 7 0;\n#X connect 4 1 5 0;\n\
                #X connect 5 0 6 0;\n#X connect 4 0 6 0;\n#X connect 6 0 8 0;\n#X connect 7 0 8 0;\n";
    let l = |x: f32| x.ln();
    // Ticks at 0, 1, 2 ms: c = 0, 1, 2. `[log 2]` first (outlet 2 is wired to it after the base inlet), then
    // `[log]` on 8 and its bang.
    let mut want = Vec::new();
    for c in 0..3 {
        let c = c as f32;
        want.push(pd_log2(c, 2.0));
        let r = if c <= 0.0 { l(8.0) } else { l(8.0) / l(c) };
        want.push(r);
        want.push(r);
    }
    for m in PD_MODES {
        let got = queue_prints(&pp(body, m), 3);
        assert!(
            same(&got[..want.len().min(got.len())], &want),
            "{:?}: {:?} vs {:?}",
            m,
            got,
            want
        );
    }
}
