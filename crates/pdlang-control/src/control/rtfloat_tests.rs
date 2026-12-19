//! A message led by the symbol `float` out of a `route` case or a `list trim` in libpd / pdlang mode: both send it
//! with `outlet_anything` (src/x_connective.c `route_list` / `route_anything`, src/x_list.c `list_trim_list` at
//! f009fd8d) and the receiver's `pd_typedmess` takes it by its float method, so the next box gets the float (`float`
//! alone 0), on the static loadbang schedule and on the run-time queue; a non-float after `float` (the receiver's
//! `badarg` post) is refused. hvcc mode keeps hvcc's `__slice`, which sends the word on. The renders against libpd
//! are the compliance test suite's `p370` rows (tests/cases/rtfloat.mk).
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `SRC` (node 0) -> `[MSG(` -> `[OBJ]` -> `[TAIL]` -> `[print A]` (no `TAIL` box when it is empty), with a tone; on
/// the queue (`queue`) `SRC` is a `metro 300` a loadbang starts, else a loadbang.
fn chain(queue: bool, msg: &str, obj: &str, tail: &str) -> String {
    let src = if queue { "metro 300" } else { "loadbang" };
    let mut s = format!(
        "#X obj 0 0 {};\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print A;\n#X obj 0 0 osc~ 440;\n\
         #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 4 0 5 0;\n",
        src, msg, obj
    );
    if tail.is_empty() {
        s.push_str("#X connect 2 0 3 0;\n");
    } else {
        s.push_str(&format!(
            "#X obj 0 0 {};\n#X connect 2 0 6 0;\n#X connect 6 0 3 0;\n",
            tail
        ));
    }
    if queue {
        let lb = if tail.is_empty() { 6 } else { 7 };
        s.push_str(&format!("#X obj 0 0 loadbang;\n#X connect {} 0 0 0;\n", lb));
    }
    s
}

/// The prints of `body` in `mode`: the static plan's root print calls, or the run-time queue's over 0.5 s at 48 kHz
/// (the metro's ticks at 0 and 300 ms).
fn prints(queue: bool, body: &str, mode: CompatMode) -> Vec<String> {
    let p = desugar_gui(&pt(body, mode));
    if queue {
        let q = build_queue(&p).unwrap_or_else(|e| panic!("lowers: {}", e));
        assert!(q.run(48000.0, 0).is_empty());
        return q
            .run(48000.0, 24000)
            .into_iter()
            .map(|(_, label, atoms)| format!("{}: {:?}", label, atoms))
            .collect();
    }
    let plan = ControlPlan::build(&p)
        .unwrap_or_else(|e| panic!("lowers: {}", e))
        .expect("engaged");
    assert!(plan.queue.is_none(), "static");
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!("{}: {:?}", label, atoms)),
            _ => None,
        })
        .collect()
}

/// The refusal of `body` in `mode`, on the static schedule or the queue.
fn refusal(queue: bool, body: &str, mode: CompatMode) -> String {
    let p = desugar_gui(&pt(body, mode));
    let e = if queue {
        build_queue(&p).err().expect("refused").to_string()
    } else {
        ControlPlan::build(&p).err().expect("refused").to_string()
    };
    e
}

/// What `[route 1]` / `[route foo]` / `[list trim]` send for each message, as the message a `[t a]` passes on.
const CASES: [(&str, &str, &str); 9] = [
    ("1 float 5", "route 1", "5"),
    ("foo float 5", "route foo", "5"),
    ("list float 7", "list trim", "7"),
    ("1 float", "route 1", "0"),
    ("1 float 5 6", "route 1", "5"),
    ("foo float", "route foo", "0"),
    ("1 symbol hi", "route 1", "symbol hi"),
    ("1 bang", "route 1", "bang"),
    ("list symbol hi", "list trim", "symbol hi"),
];

/// On the static schedule and the queue, each pd mode: a `float`-led message out of `route` or `list trim` reaches
/// the next box as the float, the message `[t a]` passes for it; a `symbol` or `bang` message is as before.
#[test]
fn float_selector_reaches_the_next_box_as_the_float() {
    for queue in [false, true] {
        for m in PD_MODES {
            for (msg, obj, want) in CASES {
                let got = prints(queue, &chain(queue, msg, obj, ""), m);
                let exp = prints(queue, &chain(queue, want, "t a", ""), m);
                assert!(!got.is_empty(), "{} {:?} queue={}", msg, m, queue);
                assert_eq!(got, exp, "{} -> {} {:?} queue={}", msg, obj, m, queue);
            }
        }
    }
}

/// `[route 1] -> [list prepend 9]` fed `1 float 5` makes `9 5`, as Pd's float method of `list prepend` does.
#[test]
fn float_selector_into_list_prepend() {
    for queue in [false, true] {
        for m in PD_MODES {
            let got = prints(
                queue,
                &chain(queue, "1 float 5", "route 1", "list prepend 9"),
                m,
            );
            let exp = prints(queue, &chain(queue, "9 5", "t a", ""), m);
            assert_eq!(got, exp, "{:?} queue={}", m, queue);
        }
    }
}

/// A non-float after `float` (Pd's receiver posts `badarg`) is refused, by `route` and `list trim`, on both routes.
#[test]
fn float_selector_badarg_is_refused() {
    for queue in [false, true] {
        for m in PD_MODES {
            for (msg, obj) in [
                ("1 float foo", "route 1"),
                ("foo float bar", "route foo"),
                ("list float foo", "list trim"),
            ] {
                let e = refusal(queue, &chain(queue, msg, obj, ""), m);
                assert!(
                    e.contains(super::PD_FLOAT_SEL_BADARG_REFUSAL),
                    "{} {:?} queue={}: {}",
                    msg,
                    m,
                    queue,
                    e
                );
            }
        }
    }
}

/// hvcc mode: `[route 1]` fed `1 float 5` sends on `float 5`, as hvcc's `__slice` does.
#[test]
fn hvcc_route_keeps_the_float_word() {
    let got = prints(
        false,
        &chain(false, "1 float 5", "route 1", ""),
        CompatMode::Hvcc,
    );
    let cut = prints(false, &chain(false, "5", "t a", ""), CompatMode::Hvcc);
    assert!(!got.is_empty());
    assert_ne!(got, cut);
}
