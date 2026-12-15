//! `pack` creation arguments in the pd modes, read as Pd's `pack_new` reads them (src/x_connective.c:725-755 at
//! f009fd8d): a symbol not led by `s` or `p` is a float slot holding 0 (`foo`, `bar`, `a`), on the static loadbang
//! schedule and on the run-time queue, beside a symbol slot too; a symbol led by `p` (a pointer slot) is refused by
//! name. hvcc mode keeps hvcc's ERROR_PACK_FLOAT_ARGUMENTS refusal. Each expected print is libpd's trace of the
//! patch of the same shape (`tests/patches/packarg/`, rows of `tests/cases/packarg.mk`).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build_in(body: &str, mode: CompatMode) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(&pt(body, mode)))
}

/// The loadbang instant's print lines (`label: atoms`); the plan must be the static schedule's own.
fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = build_in(body, mode)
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
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Bang => "bang".to_string(),
                        MAtom::Stop => "stop".to_string(),
                        MAtom::Sym(s) => s.clone(),
                    })
                    .collect();
                Some(format!("{}: {}", label, t.join(" ")).trim_end().to_string())
            }
            _ => None,
        })
        .collect()
}

/// The first `k` print lines of the run-time queue's plan (`label: atoms`, 48 kHz, the first 10 ms).
fn queue_prints(body: &str, mode: CompatMode, k: usize) -> Vec<String> {
    let q = build_in(body, mode)
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged")
        .queue
        .unwrap_or_else(|| panic!("{:?}: no run-time queue plan", mode));
    q.run(48000.0, 480)
        .into_iter()
        .take(k)
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

/// `[loadbang] -> [t b b b b]`, its outlets 0..3 into objects 2..5 (message boxes `6`, `4`, `3`, `5`), each into a
/// `pack` (objects 6..9, `heads`) and each `pack` into its own `print` (objects 10..13).
fn four_packs(heads: [&str; 4]) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b;\n#X msg 0 0 6;\n#X msg 0 0 4;\n#X msg 0 0 3;\n#X msg 0 0 5;\n\
         #X obj 0 0 pack {};\n#X obj 0 0 pack {};\n#X obj 0 0 pack {};\n#X obj 0 0 pack {};\n\
         #X obj 0 0 print K4;\n#X obj 0 0 print K2;\n#X obj 0 0 print K1;\n#X obj 0 0 print K3;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n#X connect 1 3 5 0;\n\
         #X connect 2 0 6 0;\n#X connect 3 0 7 0;\n#X connect 4 0 8 0;\n#X connect 5 0 9 0;\n\
         #X connect 6 0 10 0;\n#X connect 7 0 11 0;\n#X connect 8 0 12 0;\n#X connect 9 0 13 0;\n",
        heads[0], heads[1], heads[2], heads[3]
    )
}

#[test]
fn float_words_are_float_slots_holding_zero_on_the_static_schedule() {
    // The shape of the suite's `pkta_a_static` patch; the expected lines are libpd's trace less its "bad type"
    // posts.
    let body = four_packs(["a", "f bar 9", "foo f", "fred 2"]);
    for m in PD_MODES {
        assert_eq!(
            static_prints(&body, m),
            ["K3: 5 2", "K1: 3 0", "K2: 4 0 9", "K4: 6"],
            "{:?}",
            m
        );
    }
}

#[test]
fn float_words_are_float_slots_on_the_queue_beside_a_symbol_slot_too() {
    // A `metro` tick (the queue) into `[pack foo f]`, `[pack x y]` (a list) and `[pack foo s]` (a symbol into slot
    // 1, then a float into slot 0); `[pack q s]` banged holds `symbol` in its symbol slot.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X obj 0 0 t b b b b b;\n#X msg 0 0 3;\n\
                #X msg 0 0 1 2;\n#X msg 0 0 symbol ab;\n#X msg 0 0 7;\n#X obj 0 0 pack foo f;\n\
                #X obj 0 0 pack x y;\n#X obj 0 0 pack foo s;\n#X obj 0 0 pack q s;\n#X obj 0 0 print K1;\n\
                #X obj 0 0 print K2;\n#X obj 0 0 print K3;\n#X obj 0 0 print K4;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 4 3 0;\n#X connect 2 3 4 0;\n\
                #X connect 2 2 5 0;\n#X connect 2 1 6 0;\n#X connect 2 0 10 0;\n#X connect 3 0 7 0;\n\
                #X connect 4 0 8 0;\n#X connect 5 0 9 1;\n#X connect 6 0 9 0;\n#X connect 7 0 11 0;\n\
                #X connect 8 0 12 0;\n#X connect 9 0 13 0;\n#X connect 10 0 14 0;\n";
    for m in PD_MODES {
        assert_eq!(
            queue_prints(body, m, 4),
            ["K1: 3 0", "K2: 1 2", "K3: 7 ab", "K4: 0 symbol"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_pointer_slot_is_refused_by_name_in_the_pd_modes() {
    for head in ["f p", "pointer", "s p", "foo p 3"] {
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 pack {};\n#X obj 0 0 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            head
        );
        for m in PD_MODES {
            let e = build_in(&body, m).expect_err("refused");
            assert!(
                e.text().contains(PD_PACK_ARG_REFUSAL),
                "{:?} {}: {}",
                m,
                head,
                e
            );
            assert!(
                !e.text().contains("ERROR_PACK_FLOAT_ARGUMENTS"),
                "{:?} {}: {}",
                m,
                head,
                e
            );
        }
    }
}

#[test]
fn hvcc_mode_keeps_hvccs_refusal_of_a_float_word() {
    for head in ["foo f", "f bar 9", "a"] {
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 pack {};\n#X obj 0 0 print P;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            head
        );
        let e = build_in(&body, CompatMode::Hvcc).expect_err("refused");
        assert!(
            e.text().contains("ERROR_PACK_FLOAT_ARGUMENTS"),
            "{}: {}",
            head,
            e
        );
    }
}

#[test]
fn the_float_words_rewrite_keeps_numbers_and_f_and_refuses_p() {
    let node = |args: &[Arg]| {
        let p = pt("#X obj 0 0 pack;\n", CompatMode::Libpd);
        let mut n = p.nodes[0].clone();
        n.args = args.to_vec();
        n
    };
    let s = |x: &str| Arg::Sym(x.to_string());
    assert!(
        pd_pack_float_words(&node(&[Arg::Num(1.0), s("f"), s("float")]))
            .unwrap()
            .is_none()
    );
    let x = pd_pack_float_words(&node(&[s("foo"), Arg::Num(2.0), s("bar")]))
        .unwrap()
        .expect("rewritten");
    assert_eq!(x.args, [s("f"), Arg::Num(2.0), s("f")]);
    assert!(pd_pack_float_words(&node(&[s("f"), s("pp")])).is_err());
}
