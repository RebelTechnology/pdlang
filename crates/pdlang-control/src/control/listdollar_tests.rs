//! Three list-message details of the pd modes' run-time queue, against Pd 0.56 (src/ at f009fd8d):
//! - `$k` of a message box that a `list`-led message reaches names the atoms after the `list` word (`message_list`
//!   in src/g_text.c hands `binbuf_eval` the list's atoms), for the box's own atoms and for its `;` parts
//!   (`symvals::pd_dollar_args`);
//! - a bare `[list(` box sends the empty list: `print` writes `bang` (`print_list` with no atom, src/x_interface.c)
//!   and a value object takes it as a bang (`pd_defaultlist`, src/m_class.c);
//! - `unpack` sends an atom only from a slot of its type (`unpack_list`, src/x_connective.c).
//!
//! tests/cases/listdollar.mk checks the same shapes against libpd. hvcc mode keeps hvcc's view.
use super::{is_pd_empty_list, pd_print_list, pd_unpack_slot_takes};
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The queue's prints `label: atoms` for one host float `v` into `[r go]`, sorted (the order of a box's fan-out is
/// not what these tests pin).
fn prints(p: &Patch, v: f32) -> Vec<String> {
    let events: Vec<HostEvent> = vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![v])), Err(512)];
    let mut out: Vec<String> = build_queue(p)
        .unwrap()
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
        .collect();
    out.sort();
    out
}

/// `[r go] -> [A( -> [B( -> [print k]`.
fn chain(a: &str, b: &str) -> String {
    format!(
        "#X obj 10 10 r go;\n#X msg 10 40 {};\n#X msg 10 70 {};\n#X obj 10 100 print k;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        a, b
    )
}

#[test]
fn dollar_k_of_a_list_led_message_names_the_atoms_after_the_list_word() {
    for mode in PD_MODES {
        let p = pt(&chain("list foo \\$1", "\\$2 \\$1"), mode);
        assert_eq!(prints(&p, 3.0), ["k: 3 foo"], "{:?}", mode);
        let p = pt(&chain("list foo bar \\$1", "\\$3 \\$1 \\$2"), mode);
        assert_eq!(prints(&p, 3.0), ["k: 3 foo bar"], "{:?}", mode);
        // a float-led list reaches the box without its `list` word: unchanged
        let p = pt(&chain("list \\$1 7", "\\$2 \\$1"), mode);
        assert_eq!(prints(&p, 3.0), ["k: 7 3"], "{:?}", mode);
    }
}

#[test]
fn dollar_k_of_a_list_led_message_in_a_semicolon_part() {
    for mode in PD_MODES {
        let body =
            "#X obj 10 10 r go;\n#X msg 10 40 list foo \\$1;\n#X msg 10 70 \\; dst \\$2 \\$1;\n\
                    #X obj 200 10 r dst;\n#X obj 200 40 print d;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
        // the front end's `;` lowering (`[$2 $1( -> [s dst]`) runs before the queue is built
        let p = crate::control::desugar::lower_pd_sends(&pt(body, mode));
        assert_eq!(prints(&p, 3.0), ["d: 3 foo"], "{:?}", mode);
    }
}

#[test]
fn hvcc_mode_keeps_the_list_word_as_dollar_one() {
    let p = pt(&chain("list foo \\$1", "\\$2 \\$1"), CompatMode::Hvcc);
    assert_eq!(prints(&p, 3.0), ["k: foo list"]);
}

/// `[r go] -> [list( -> [print bare]`, `-> [f 5] -> [print f5]`, `-> [t b b] -> [print tb]`.
const BARE: &str = "#X obj 10 10 r go;\n#X msg 10 40 list;\n#X obj 10 80 print bare;\n#X obj 100 80 f 5;\n\
                    #X obj 100 120 print f5;\n#X obj 200 80 t b b;\n#X obj 200 120 print tb;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n\
                    #X connect 1 0 5 0;\n#X connect 5 0 6 0;\n";

#[test]
fn a_bare_list_box_is_a_bang_to_print_and_to_a_value_object() {
    for mode in PD_MODES {
        assert_eq!(
            prints(&pt(BARE, mode), 3.0),
            ["bare: bang", "f5: 5", "tb: bang"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_bare_list_into_a_value_objects_right_inlet_posts() {
    // Pd's float inlet takes no empty list: `pd_defaultlist` (src/m_class.c) hands it to `inlet_wrong` as `list`.
    let body =
        "#X obj 10 10 r go;\n#X msg 10 40 list;\n#X obj 10 80 f 5;\n#X obj 10 120 print f5;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
    for mode in PD_MODES {
        assert_eq!(
            prints(&pt(body, mode), 3.0),
            ["error: inlet: expected 'float' but got 'list'"],
            "{:?}",
            mode
        );
    }
}

/// `[r go] -> [MSG( -> [unpack ARGS]`, its outlets to `[print a]` / `[print b]`.
fn unpack_body(msg: &str, args: &str) -> String {
    format!(
        "#X obj 10 10 r go;\n#X msg 10 40 {};\n#X obj 10 80 unpack {};\n#X obj 10 120 print a;\n\
         #X obj 100 120 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 1 4 0;\n",
        msg, args
    )
}

#[test]
fn unpack_sends_an_atom_only_from_a_slot_of_its_type() {
    // the error post is a print line labelled `error`, after the right slot's output (right to left)
    let run = |msg: &str, args: &str, mode| {
        let events: Vec<HostEvent> =
            vec![Err(512), Ok((hv_hash_str("go"), 0.0, vec![3.0])), Err(512)];
        build_queue(&pt(&unpack_body(msg, args), mode))
            .unwrap()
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
            .collect::<Vec<_>>()
    };
    for mode in PD_MODES {
        assert_eq!(
            run("list \\$1 2", "s f", mode),
            ["b: 2", "error: unpack: type mismatch"],
            "{:?}",
            mode
        );
        assert_eq!(
            run("list \\$1 foo", "s s", mode),
            ["b: symbol foo", "error: unpack: type mismatch"],
            "{:?}",
            mode
        );
        assert_eq!(
            run("list \\$1 foo", "f f", mode),
            ["error: unpack: type mismatch", "a: 3"],
            "{:?}",
            mode
        );
        // `symbol` / `float` slot names, a number argument (a float slot), a pointer slot (never an atom's type)
        assert_eq!(
            run("list \\$1 foo", "float symbol", mode),
            ["b: symbol foo", "a: 3"]
        );
        assert_eq!(
            run("list \\$1 2", "0 p", mode),
            ["error: unpack: type mismatch", "a: 3"]
        );
    }
    // hvcc mode's `__slice` sends every atom of the message as it comes, its `list` word too
    assert_eq!(
        run("list \\$1 foo", "f f", CompatMode::Hvcc),
        ["b: 3", "a: list"]
    );
}

#[test]
fn the_empty_list_and_slot_helpers() {
    let f = |v: f32| QAtom::F(QV::K(v));
    let s = |x: &str| QAtom::Sym(x.into());
    assert!(is_pd_empty_list(&[s("list")]));
    assert!(!is_pd_empty_list(&[s("list"), f(1.0)]));
    assert!(!is_pd_empty_list(&[QAtom::Bang]));
    assert_eq!(pd_print_list(vec![s("list")]), [QAtom::Bang]);
    assert_eq!(pd_print_list(vec![s("list"), f(1.0)]), [f(1.0)]);
    let ty = |t: &str| Arg::Sym(t.into());
    let id = QAtom::Id(QV::K(1.0));
    assert!(pd_unpack_slot_takes(Some(&ty("s")), &s("foo")));
    assert!(pd_unpack_slot_takes(Some(&ty("s")), &id));
    assert!(!pd_unpack_slot_takes(Some(&ty("s")), &f(2.0)));
    assert!(pd_unpack_slot_takes(Some(&ty("f")), &f(2.0)));
    assert!(!pd_unpack_slot_takes(Some(&ty("f")), &s("foo")));
    assert!(!pd_unpack_slot_takes(Some(&ty("p")), &f(2.0)));
    assert!(!pd_unpack_slot_takes(Some(&ty("p")), &s("foo")));
    // the slot's creation word types it by its first letter (`unpack_new`); a bad word is a float slot
    assert!(pd_unpack_slot_takes(Some(&ty("symbol")), &s("foo")));
    assert!(!pd_unpack_slot_takes(Some(&ty("symbol")), &f(2.0)));
    assert!(pd_unpack_slot_takes(Some(&ty("float")), &f(2.0)));
    assert!(!pd_unpack_slot_takes(Some(&ty("pointer")), &s("foo")));
    assert!(pd_unpack_slot_takes(Some(&ty("x")), &f(2.0)));
    assert!(!pd_unpack_slot_takes(Some(&ty("x")), &s("foo")));
    // a slice with no slot type (hvcc mode's) sends every atom
    assert!(pd_unpack_slot_takes(None, &s("foo")));
    assert!(pd_unpack_slot_takes(None, &f(2.0)));
}
