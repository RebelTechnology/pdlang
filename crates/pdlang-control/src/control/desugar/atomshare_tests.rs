//! Value GUIs sharing one receive name in libpd / pdlang mode ([`desugar_gui`]): a `floatatom` named with `#0` (Pd's
//! `$0`) and an `nbx` named with `$0` read as the same name, and each becomes its value cell with a generated
//! `receive` of that name, bound where its GUI is created (`plan::pd_bind_serial`), so a message to the name reaches
//! the newest-created GUI first, as Pd's `pd_bind` orders the name's bus. Suite rows: `pcrg_f_atomhash` (the pair
//! nothing sends to) and `pcrg_f_atomfed` (fed, in both creation orders) in `tests/cases/corpusreg.mk`.
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

const NBX: &str = "nbx 5 14 -1e+37 1e+37 0 0";
const NBX_TAIL: &str = "0 -8 0 10 -262144 -1 -1 0 256";

fn load(body: &str, m: CompatMode) -> Patch {
    let text = format!("#N canvas 0 0 450 300 10;\n{}", body);
    let mut p = crate::pdtree::load_patch_file_mode("t.pd", &text, m)
        .expect("loads")
        .0;
    p.compat = m;
    p
}

/// The GUI node behind each generated `receive` of `name`, in Pd's bus order (newest-created binding first).
fn bus(p: &Patch, name: &str) -> Vec<usize> {
    let mut r: Vec<&Node> = p
        .nodes
        .iter()
        .filter(|n| {
            n.name == "receive"
                && n.args == [Arg::Sym(name.to_string())]
                && n.body.first().map(String::as_str) == Some(GUI_GEN_TAG)
        })
        .collect();
    r.sort_by_key(|n| std::cmp::Reverse(pd_bind_serial(p, n.index.untyped())));
    r.iter().map(|n| n.body[2].parse().unwrap()).collect()
}

/// The `gui/dollartest` shape: the two GUIs' sender is fed by a receive nothing sends to.
fn dollartest() -> String {
    format!(
        "#X floatatom 20 20 5 0 0 0 #0-pv #0-pv-in #0-pv 0;\n\
         #X obj 20 50 print;\n\
         #X obj 20 80 r \\$0-pv;\n\
         #X obj 20 110 r hit;\n\
         #X msg 20 140 100;\n\
         #X obj 20 170 s \\$0-pv-in;\n\
         #X obj 20 200 {} \\$0-pv \\$0-pv-in empty {};\n\
         #X connect 2 0 1 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        NBX, NBX_TAIL
    )
}

#[test]
fn a_number_box_and_an_nbx_on_one_receive_name_are_both_lowered() {
    for m in PD_MODES {
        let p = desugar_gui(&load(&dollartest(), m));
        assert!(check_lowered_classes(&p).is_ok(), "{:?}", m);
        assert_eq!(p.nodes[0].name, "f", "{:?}", m);
        assert_eq!(p.nodes[6].name, "float", "{:?}", m);
        // The `nbx`, created after the number box, is first in the name's bus.
        assert_eq!(bus(&p, "1001-pv-in"), [6, 0], "{:?}", m);
        assert_eq!(
            p.nodes
                .iter()
                .filter(|n| n.name == "send" && n.args == [Arg::Sym("1001-pv".into())])
                .count(),
            2,
            "{:?}",
            m
        );
    }
}

#[test]
fn the_shared_bus_follows_the_creation_order_either_way() {
    let body = format!(
        "#X obj 20 20 {nbx} \\$0-nb \\$0-vin empty {tail};\n\
         #X floatatom 20 50 5 0 0 0 - #0-vin #0-fa 0;\n\
         #X obj 20 80 r go;\n\
         #X obj 20 110 s \\$0-vin;\n\
         #X connect 2 0 3 0;\n",
        nbx = NBX,
        tail = NBX_TAIL
    );
    for m in PD_MODES {
        let p = desugar_gui(&load(&body, m));
        assert!(check_lowered_classes(&p).is_ok(), "{:?}", m);
        assert_eq!(bus(&p, "1001-vin"), [1, 0], "{:?}", m);
    }
}

#[test]
fn two_nbx_share_a_receive_name_in_the_pd_modes_only() {
    // hvcc mode reads an atom box's names as written, so two `nbx`es make the shared name there; neither GUI takes it.
    let body = format!(
        "#X obj 20 20 {nbx} a v empty {tail};\n\
         #X obj 20 50 {nbx} b v empty {tail};\n\
         #X obj 20 80 r go;\n\
         #X obj 20 110 s v;\n\
         #X connect 2 0 3 0;\n",
        nbx = NBX,
        tail = NBX_TAIL
    );
    let p = desugar_gui(&load(&body, CompatMode::Hvcc));
    assert!(bus(&p, "v").is_empty());
    for m in PD_MODES {
        let p = desugar_gui(&load(&body, m));
        assert_eq!(bus(&p, "v"), [1, 0], "{:?}", m);
    }
}
