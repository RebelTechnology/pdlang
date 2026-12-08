//! A message whose atoms do not fit its selector or its receiver's method, in libpd / pdlang mode, on the static
//! loadbang schedule, the timed path and the run-time queue, against libpd's traces of the same shapes
//! (`tests/patches/msgtype/`, rows of `tests/cases/msgtype.mk`). A message box sends through its responder with
//! `pd_typedmess` (src/m_class.c at f009fd8d): `[float foo(` is Pd's `badarg` post and sends nothing,
//! `[symbol 5(` sends the empty symbol. Pd's `pack` (src/x_connective.c) posts "pack_symbol: wrong type" for a
//! symbol into a float slot 0, and its float inlets post "inlet: expected 'float' but got '<selector>'"; neither
//! sets a slot.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const BADARG: &str = "error: bad arguments for message 'float' to object 'messresponder'";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn m_text(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

fn t_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

fn line(label: &str, atoms: Vec<String>) -> String {
    format!("{}: {}", label, atoms.join(" "))
        .trim_end()
        .to_string()
}

/// The static loadbang schedule's print lines; the plan must be the static schedule's own.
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
            CtlOp::Print { label, atoms } => Some(line(label, atoms.iter().map(m_text).collect())),
            _ => None,
        })
        .collect()
}

/// The timed path's print lines (all at 10 ms, the `del`).
fn timed_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let p = ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    p.timed
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}: not the timed path", mode))
        .trace_at(48000.0, 4800)
        .into_iter()
        .map(|(ts, l, v)| {
            assert_eq!(ts / 48, 10, "{:?}: printed at the del's 10 ms", mode);
            line(&l, v.iter().map(t_text).collect())
        })
        .collect()
}

/// The queue's print lines for one host bang into `[r go]`.
fn queue_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let events: Vec<HostEvent> = vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![])), Err(512)];
    build_queue(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .map(|(_, l, v)| line(&l, v.iter().map(t_text).collect()))
        .collect()
}

/// `body` (box 0 its `[t ...]`, `n` boxes) driven from a `loadbang` (the static schedule), from a `loadbang`
/// through `[del 10]` (the timed path) and from `[r go]` (the queue); every pd mode and path prints `want`.
fn all_paths(body: &str, n: usize, want: &[&str]) {
    let s = format!("{}#X obj 300 10 loadbang;\n#X connect {} 0 0 0;\n", body, n);
    let t = format!(
        "{}#X obj 300 10 loadbang;\n#X obj 300 40 del 10;\n#X connect {} 0 {} 0;\n#X connect {} 0 0 0;\n",
        body,
        n,
        n + 1,
        n + 1
    );
    let q = format!("{}#X obj 300 10 r go;\n#X connect {} 0 0 0;\n", body, n);
    for mode in PD {
        assert_eq!(static_prints(&s, mode), want, "{:?} static", mode);
        assert_eq!(timed_prints(&t, mode), want, "{:?} timed", mode);
        assert_eq!(queue_prints(&q, mode), want, "{:?} queue", mode);
    }
}

#[test]
fn float_message_with_a_symbol_sends_nothing() {
    // `[float foo(` into `[print P]` (`mtyp_*_fprint`).
    let body = "#X obj 10 10 t b;\n#X msg 10 40 float foo;\n#X obj 10 70 print P;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    all_paths(body, 3, &[BADARG]);
}

#[test]
fn float_message_with_a_symbol_leaves_f_unchanged() {
    // `[float foo(` then a bang into `[f]` (`mtyp_*_ff`): `f` keeps its 0.
    let body =
        "#X obj 10 10 t b b;\n#X msg 10 40 float foo;\n#X msg 100 40 bang;\n#X obj 10 70 f;\n\
         #X obj 10 100 print F;\n#X connect 0 1 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    all_paths(body, 5, &[BADARG, "F: 0"]);
}

#[test]
fn float_message_with_a_symbol_reaches_no_trigger_outlet() {
    // `[float foo(` into `[t a f s]` (`mtyp_*_ftrig`); `[float -2 x(` is `float -2` (`mtyp_*_fxtrig`).
    let body = "#X obj 10 10 t b b;\n#X msg 10 40 float foo;\n#X msg 100 40 float -2 x;\n#X obj 10 70 t a f s;\n\
         #X obj 10 100 print TA;\n#X obj 60 100 print TF;\n#X obj 110 100 print TS;\n#X connect 0 1 1 0;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 3 1 5 0;\n#X connect 3 2 6 0;\n";
    all_paths(body, 7, &[BADARG, "TS: symbol float", "TF: -2", "TA: -2"]);
}

#[test]
fn symbol_into_a_float_pack_is_its_post() {
    // `[foo(` then `[7(` into `[pack 0 0]` (`mtyp_*_psym`): slot 0 keeps its 0 until the 7.
    let body = "#X obj 10 10 t b b;\n#X msg 10 40 foo;\n#X msg 100 40 7;\n#X obj 10 70 pack 0 0;\n\
         #X obj 10 100 print K;\n#X connect 0 1 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    all_paths(body, 5, &["error: pack_symbol: wrong type", "K: 7 0"]);
}

#[test]
fn bang_into_a_pack_float_inlet_is_its_post() {
    // `[bang(` into `[pack 0 0]`'s right inlet, then `[7(` (`mtyp_*_pbang`); `[list foo 3(` into its left inlet
    // sets slot 1 to 3 and posts for the symbol in slot 0.
    let body =
        "#X obj 10 10 t b b b;\n#X msg 10 40 bang;\n#X msg 100 40 7;\n#X msg 190 40 list foo 3;\n\
         #X obj 10 70 pack 0 0;\n#X obj 10 100 print K;\n#X connect 0 2 1 0;\n#X connect 0 1 2 0;\n\
         #X connect 0 0 3 0;\n#X connect 1 0 4 1;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n";
    all_paths(
        body,
        6,
        &[
            "error: inlet: expected 'float' but got 'bang'",
            "K: 7 0",
            "error: pack_symbol: wrong type",
        ],
    );
}

#[test]
fn float_message_with_a_symbol_reaches_no_symbol_trigger_or_sel() {
    // `[float foo(` into `[t s]`, and on the queue into a one-argument `sel` with its right inlet connected: the
    // post alone (neither box gets the message).
    let ts =
        "#X obj 10 10 t b;\n#X msg 10 40 float foo;\n#X obj 10 70 t s;\n#X obj 10 100 print S;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    all_paths(ts, 4, &[BADARG]);
    let sel = "#X obj 10 10 t b b;\n#X msg 10 40 float foo;\n#X msg 100 40 symbol bar;\n#X obj 10 70 sel foo;\n\
         #X obj 10 100 print O;\n#X connect 0 1 2 0;\n#X connect 0 0 1 0;\n#X connect 2 0 3 1;\n\
         #X connect 1 0 3 0;\n#X connect 3 0 4 0;\n";
    let q = format!("{}#X obj 300 10 r go;\n#X connect 5 0 0 0;\n", sel);
    for mode in PD {
        assert_eq!(queue_prints(&q, mode), [BADARG], "{:?} queue", mode);
    }
}

#[test]
fn run_time_symbol_into_a_float_pack_is_its_post() {
    // On the queue, `[symbol]`'s stored symbol (a run-time symbol) into `[pack 0 0]`, then `[7(`: Pd's
    // "pack_symbol: wrong type", then `7 0`.
    let body = "#X obj 10 10 t b b b;\n#X msg 10 40 symbol abc;\n#X obj 10 70 symbol;\n#X msg 100 40 7;\n\
         #X obj 10 100 pack 0 0;\n#X obj 10 130 print K;\n#X obj 300 10 r go;\n#X connect 6 0 0 0;\n\
         #X connect 0 2 1 0;\n#X connect 1 0 2 1;\n#X connect 0 1 2 0;\n#X connect 2 0 4 0;\n\
         #X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for mode in PD {
        assert_eq!(
            queue_prints(body, mode),
            ["error: pack_symbol: wrong type", "K: 7 0"],
            "{:?} queue",
            mode
        );
    }
}

#[test]
fn box_atoms_past_the_selectors_are_not_sent() {
    // `[float 3 foo(`, `[bang 5(` and `[list 1 2(` into prints (`mxa_*_fbl`): the responder's `float` method takes
    // one float and `bang` none, so Pd prints `3` and `bang`; a list keeps every atom.
    let body = "#X obj 10 10 t b b b;\n#X msg 10 40 float 3 foo;\n#X msg 100 40 bang 5;\n#X msg 190 40 list 1 2;\n\
         #X obj 10 70 print A;\n#X obj 100 70 print B;\n#X obj 190 70 print C;\n#X connect 0 2 1 0;\n\
         #X connect 0 1 2 0;\n#X connect 0 0 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 5 0;\n\
         #X connect 3 0 6 0;\n";
    all_paths(body, 7, &["A: 3", "B: bang", "C: 1 2"]);
}

#[test]
fn symbol_box_atoms_past_the_symbol_are_not_sent() {
    // `[symbol foo bar(` into a print (`mxa_*_sym`): the responder's `symbol` method takes one symbol.
    let body = "#X obj 10 10 t b;\n#X msg 10 40 symbol foo bar;\n#X obj 10 70 print A;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    all_paths(body, 3, &["A: symbol foo"]);
}

#[test]
fn float_box_with_extra_atoms_sets_f() {
    // `[float 7 8(` then `[bang 5(` into `[f]` (`mxa_*_ff`): `f` takes the float 7 and the bang outputs it again.
    let body =
        "#X obj 10 10 t b b;\n#X msg 10 40 float 7 8;\n#X msg 100 40 bang 5;\n#X obj 10 70 f;\n\
         #X obj 10 100 print E;\n#X connect 0 1 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    all_paths(body, 5, &["E: 7", "E: 7"]);
}

#[test]
fn dollar_float_box_is_cut_after_its_expansion() {
    // `[3 4(` into `[float $1 $2(`: the box evaluates `float 3 4` and its responder sends the float 3; a bare
    // `[float(` sends 0.
    let body = "#X obj 10 10 t b b;\n#X msg 10 40 3 4;\n#X msg 10 70 float \\$1 \\$2;\n#X msg 100 40 float;\n\
         #X obj 10 100 print D;\n#X connect 0 1 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n\
         #X connect 0 0 3 0;\n#X connect 3 0 4 0;\n";
    all_paths(body, 5, &["D: 3", "D: 0"]);
}
