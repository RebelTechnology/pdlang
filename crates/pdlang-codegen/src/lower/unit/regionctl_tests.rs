//! A float into a reblocked canvas (a region, `lower/unit/region.rs`), libpd / pdlang mode: the control boxes of the
//! canvas build as at the root, a float into a binop's scalar inlet, `clip~`'s bounds or a `sig~` builds through a
//! value cell of the canvas, a float into `lop~` / `hip~`'s cutoff, `bp~`'s centre / q or `vcf~`'s q through the filter's
//! coefficient cells, a float into `rpole~` / `rzero~` / `rzero_rev~`'s coefficient, `slop~`'s right inlets or a
//! filter's main inlet with no signal into it through its value cell, a float Pd ignores (into a filter's signal inlet
//! a signal feeds) dropped, a `[clear(` (with or without arguments) into `lop~` / `hip~` / `bp~` / `vcf~` through its
//! count carrier (also through a receive, beside floats Pd ignores), a `set` into a filter's float inlet or `lop~`'s
//! signal cutoff as Pd's post (also through a receive such boxes of one or more selectors send to, beside floats,
//! with other targets or a second receive of the name), and every other message into a signal object keeps its refusal text
//! (docs/DESIGN-region-control.md 2.2 items 1-2, section 3). A `bang~` of the canvas fires once per tick its region
//! ran, at the next tick start, in Pd's clock order (2.2 item 4). The gated rows against libpd are
//! `tests/cases/vanobj.mk`'s `p318*` and `p319*`, `tests/cases/regfctl.mk`'s, `regfmeth.mk`'s and `regmsg.mk`'s
//! for the filters, and `tests/cases/exprf.mk`'s `exf_rsig*` for a `sig~`.
use super::super::super::switch::BLOCK_REBLOCK_REFUSAL;
use super::super::super::*;
use super::canvas_of;
use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{CompatMode, SUB_BASE};

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The text of a refused message into a region's signal object.
const MSG_REFUSAL: &str =
    "inside the reblocked canvas is not built (its kernel runs at the canvas's block size, which \
                           the message's tick does not reach)";

/// `osc~ 330 -> pd r -> dac~` (both channels), the sub-patch `pd r` holding `inner` (boxes, then connections) after
/// `inlet~` (node `SUB_BASE`), `outlet~` (`SUB_BASE + 1`) and `block~ 256` (`SUB_BASE + 2`); `inner`'s first box is
/// `SUB_BASE + 3`. `top` boxes follow the root's `dac~` (node 2); the sub-patch is node 1.
fn region(inner: &str, top: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 200 outlet~;\n#X obj 200 10 block~ 256;\n{}#X restore 10 50 pd r;\n#X obj 10 130 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        inner, top
    )
}

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

/// `inlet~ -> X -> outlet~` with `X` the sub-patch's box `SUB_BASE + 3`.
const THROUGH: &str = "#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n";

#[test]
fn a_float_into_a_scalar_inlet_and_control_boxes_in_a_region_build() {
    let rows = [
        // `r -> *~ 1` (its scalar right inlet)
        format!("#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        // a user's `sig~` fed by a receive and by a message box of one number (its value cell)
        "#X obj 10 40 sig~ 1;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(),
        "#X obj 10 40 sig~;\n#X obj 100 40 r x;\n#X msg 100 70 0.5;\n#X connect 3 0 1 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 0 3 0;\n"
            .to_string(),
        // every binop with a creation argument
        format!("#X obj 10 40 max~ 0;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        // an argument-less `*~` (a signal right inlet that takes the float as a constant)
        format!("#X obj 10 40 *~;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        // `clip~`'s lower bound, and I05 / I06's squelch `r -> expr -> clip~` upper bound
        format!("#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        format!(
            "#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n#X obj 100 70 expr 0.01*$f1*$f1;\n{}\
             #X connect 4 0 5 0;\n#X connect 5 0 3 2;\n",
            THROUGH
        ),
        // a control chain of the canvas: `r -> f -> + 1 -> t f f -> *~`, and a number box
        format!(
            "#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n#X obj 100 70 f;\n#X obj 100 100 + 1;\n#X obj 100 130 t f f;\n\
             #X floatatom 200 70 5 0 0 0 - - - 0;\n{}#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
             #X connect 7 0 3 1;\n#X connect 7 1 8 0;\n",
            THROUGH
        ),
        // a message box of one number
        format!("#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n#X msg 100 70 0.5;\n{}#X connect 4 0 5 0;\n#X connect 5 0 3 1;\n", THROUGH),
    ];
    for mode in MODES {
        for inner in &rows {
            let t = region(inner, "");
            assert_eq!(lower(&t, mode), Ok(()), "{:?}: {}", mode, inner);
        }
    }
}

#[test]
fn a_float_from_a_root_number_box_through_a_receive_builds() {
    // I05's squelch: a root number box whose send name the region's `[r]` takes, into `expr -> clip~`.
    let inner = format!(
        "#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r sq;\n#X obj 100 70 expr 0.01*$f1*$f1;\n{}\
         #X connect 4 0 5 0;\n#X connect 5 0 3 2;\n",
        THROUGH
    );
    let t = region(&inner, "#X floatatom 200 10 5 0 0 0 - sq-set sq 0;\n");
    for mode in MODES {
        assert_eq!(lower(&t, mode), Ok(()), "{:?}", mode);
    }
}

fn assert_msg_refusal(t: &str, mode: CompatMode, class: &str, node: usize) {
    let e = lower(t, mode)
        .err()
        .unwrap_or_else(|| panic!("{:?}: not refused: {}", mode, t));
    let want = format!(
        "`block~` (node {}): a float or message into `{}` (node {}) {}",
        SUB_BASE + 2,
        class,
        node,
        MSG_REFUSAL
    );
    assert!(
        e.text().contains(&want),
        "{:?}: want {:?} in {}",
        mode,
        want,
        e
    );
}

#[test]
fn a_message_no_value_cell_carries_keeps_its_refusal() {
    let x = SUB_BASE + 3;
    let rows = [
        // a float into a binop's left inlet (no signal reaches it)
        ("#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(), "*~"),
        // a non-float message into a scalar inlet: a `set` box, a bang (each fed: an unfed box never sends)
        (
            format!(
                "#X obj 10 40 *~ 1;\n#X msg 100 40 set 3;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n#X connect 4 0 3 1;\n",
                THROUGH
            ),
            "*~",
        ),
        (format!("#X obj 10 40 *~ 1;\n#X obj 100 40 loadbang;\n{}#X connect 4 0 3 1;\n", THROUGH), "*~"),
        (
            format!(
                "#X obj 10 40 *~ 1;\n#X obj 100 40 t b;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n#X connect 4 0 3 1;\n",
                THROUGH
            ),
            "*~",
        ),
        // a scalar inlet fed by a signal and a message at once
        (
            format!("#X obj 10 40 *~;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n#X connect 0 0 3 1;\n", THROUGH),
            "*~",
        ),
        // `clip~`'s main inlet
        ("#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(), "clip~"),
        // `osc~` / `phasor~` inlets (state, not a scalar)
        ("#X obj 10 40 osc~ 100;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(), "osc~"),
        ("#X obj 10 40 phasor~ 100;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 1;\n".to_string(), "phasor~"),
        // a non-float message into a `sig~` (its float is its value cell: a_float_into_a_scalar_inlet_...)
        (
            "#X obj 10 40 sig~ 1;\n#X obj 100 40 loadbang;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(),
            "sig~",
        ),
    ];
    for mode in MODES {
        for (inner, class) in &rows {
            assert_msg_refusal(&region(inner, ""), mode, class, x);
        }
    }
}

#[test]
fn a_float_into_a_filter_coefficient_inlet_in_a_region_builds() {
    // `lop~` / `hip~`'s cutoff and `bp~`'s centre and q, from a receive and from a loadbang-fed number box.
    let rows = [
        format!("#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        format!("#X obj 10 40 hip~ 50;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        format!("#X obj 10 40 bp~ 800 3;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
        format!("#X obj 10 40 bp~ 800 3;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 2;\n", THROUGH),
        format!(
            "#X obj 10 40 bp~ 800 3;\n#X obj 100 40 r x;\n#X obj 100 70 r y;\n{}#X connect 4 0 3 1;\n\
             #X connect 5 0 3 2;\n",
            THROUGH
        ),
        format!(
            "#X obj 10 40 lop~ 500;\n#X obj 100 10 loadbang;\n#X msg 100 40 800;\n{}#X connect 4 0 5 0;\n\
             #X connect 5 0 3 1;\n",
            THROUGH
        ),
    ];
    for mode in MODES {
        for inner in &rows {
            assert_eq!(
                lower(&region(inner, ""), mode),
                Ok(()),
                "{:?}: {}",
                mode,
                inner
            );
        }
    }
}

#[test]
fn a_filter_message_pd_only_posts_for_or_a_mixed_clear_receive_in_a_region_builds() {
    // The root's `[clear( -> [s x]` (nodes 3, 4) and `[0.5( -> [s x]` (nodes 5, 6).
    let clear_to_x = "#X msg 200 10 clear;\n#X obj 200 40 s x;\n#X connect 3 0 4 0;\n";
    let float_to_x = "#X msg 300 10 0.5;\n#X obj 300 40 s x;\n#X connect 5 0 6 0;\n";
    let rows = [
        // a `set` message into `hip~`'s cutoff inlet, `bp~`'s q inlet and `vcf~`'s q inlet, float inlets (Pd posts
        // "inlet: expected 'float' but got 'set'" each time and changes nothing)
        (
            format!(
                "#X obj 10 40 hip~ 50;\n#X msg 100 40 set 3;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n\
                 #X connect 4 0 3 1;\n",
                THROUGH
            ),
            String::new(),
        ),
        (
            format!(
                "#X obj 10 40 bp~ 800 3;\n#X msg 100 40 set 3;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n\
                 #X connect 4 0 3 2;\n",
                THROUGH
            ),
            String::new(),
        ),
        (
            format!(
                "#X obj 10 40 vcf~ 3;\n#X msg 100 40 set 3;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n\
                 #X connect 4 0 3 2;\n",
                THROUGH
            ),
            String::new(),
        ),
        // a `clear` sent through a receive into `lop~`'s left inlet, a signal into it, beside a float sent to the
        // same name (Pd ignores the float beside the signal)
        (
            format!("#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 0;\n", THROUGH),
            format!("{}{}", clear_to_x, float_to_x),
        ),
    ];
    for mode in MODES {
        for (inner, top) in &rows {
            assert_eq!(
                lower(&region(inner, top), mode),
                Ok(()),
                "{:?}: {}",
                mode,
                inner
            );
        }
    }
}

#[test]
fn a_filter_message_no_coefficient_cell_carries_keeps_its_refusal() {
    let x = SUB_BASE + 3;
    // The root's `[clear( -> [s x]` (nodes 3, 4) and `[0.5( -> [s x]` (nodes 5, 6).
    let clear_to_x = "#X msg 200 10 clear;\n#X obj 200 40 s x;\n#X connect 3 0 4 0;\n";
    let float_to_x = "#X msg 300 10 0.5;\n#X obj 300 40 s x;\n#X connect 5 0 6 0;\n";
    let rows = [
        // a `clear` and a float sent through a receive into `lop~`'s left inlet with no signal into it (the float
        // is the inlet's scalar there)
        (
            "#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(),
            "lop~",
            format!("{}{}", clear_to_x, float_to_x),
        ),
        // a `clear` through a receive into `rzero_rev~`'s coefficient (not a float)
        (
            format!("#X obj 10 40 rzero_rev~ 0.5;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
            "rzero_rev~",
            clear_to_x.to_string(),
        ),
        // a `[clear(` into a `vcf~` whose q inlet takes messages too (the desugar lowers no `clear` for it)
        (
            format!(
                "#X obj 10 40 vcf~ 3;\n#X msg 100 40 clear;\n#X obj 100 10 r x;\n#X obj 200 10 r q;\n{}\
                 #X connect 5 0 4 0;\n#X connect 4 0 3 0;\n#X connect 6 0 3 2;\n",
                THROUGH
            ),
            "vcf~",
            String::new(),
        ),
        // a `[clear \, 1(`: two messages, a float after the `clear`
        (
            format!(
                "#X obj 10 40 lop~ 500;\n#X msg 100 40 clear \\, 1;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n\
                 #X connect 4 0 3 0;\n",
                THROUGH
            ),
            "lop~",
            String::new(),
        ),
    ];
    for mode in MODES {
        for (inner, class, top) in &rows {
            assert_msg_refusal(&region(inner, top), mode, class, x);
        }
    }
}

#[test]
fn a_float_into_a_filter_scalar_or_one_pd_ignores_in_a_region_builds() {
    // A float into a filter's main inlet with no signal into it (the inlet's scalar), into one a signal feeds (Pd
    // ignores it), into `lop~`'s cutoff beside a signal, into `slop~`'s cutoff and `rzero_rev~`'s coefficient (their
    // signal inlets' scalars), each from a receive; a receive whose only sender sends floats.
    let rows = [
        (
            "#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n".to_string(),
            "",
        ),
        (
            "#X obj 10 40 rzero_rev~ 0.5;\n#X obj 100 40 r x;\n#X connect 3 0 1 0;\n#X connect 4 0 3 0;\n"
                .to_string(),
            "",
        ),
        (format!("#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 0;\n", THROUGH), ""),
        (format!("#X obj 10 40 hip~ 50;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 0;\n", THROUGH), ""),
        (format!("#X obj 10 40 bp~ 800 3;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 0;\n", THROUGH), ""),
        (format!("#X obj 10 40 rpole~ 0.5;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 0;\n", THROUGH), ""),
        (
            format!("#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n#X connect 0 0 3 1;\n", THROUGH),
            "",
        ),
        (format!("#X obj 10 40 slop~ 0 100 0 100 0;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH), ""),
        (format!("#X obj 10 40 slop~;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 3;\n", THROUGH), ""),
        (format!("#X obj 10 40 rzero_rev~ 0.5;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH), ""),
        (
            format!("#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n", THROUGH),
            "#X msg 200 10 0.5;\n#X obj 200 40 s x;\n#X connect 3 0 4 0;\n",
        ),
    ];
    for mode in MODES {
        for (inner, top) in &rows {
            assert_eq!(
                lower(&region(inner, top), mode),
                Ok(()),
                "{:?}: {}",
                mode,
                inner
            );
        }
    }
}

#[test]
fn a_filter_method_or_scalar_in_a_region_builds() {
    // `vcf~`'s q (its stored `ft1` value), `rpole~` / `rzero~`'s coefficient inlet (the inlet's scalar) and a `[clear(`
    // into `lop~` / `hip~` / `bp~` / `vcf~`'s left inlet (their state's reset), each from a receive; a `[clear 1(` is
    // `clear` (Pd drops the atoms a method does not declare).
    let clear_with = |class: &str, msg: &str| {
        format!(
            "#X obj 10 40 {};\n#X msg 100 40 {};\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n#X connect 4 0 3 0;\n",
            class, msg, THROUGH
        )
    };
    let clear = |class: &str| clear_with(class, "clear");
    let rows = [
        format!(
            "#X obj 10 40 vcf~ 3;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 2;\n",
            THROUGH
        ),
        format!(
            "#X obj 10 40 rpole~ 0.5;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
            THROUGH
        ),
        format!(
            "#X obj 10 40 rzero~ 0.5;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
            THROUGH
        ),
        clear("lop~ 500"),
        clear("hip~ 50"),
        clear("bp~ 800 3"),
        clear("vcf~ 3"),
        clear_with("hip~ 50", "clear 1"),
        clear_with("lop~ 500", "clear 1 2"),
        clear_with("bp~ 800 3", "clear foo"),
    ];
    for mode in MODES {
        for inner in &rows {
            assert_eq!(
                lower(&region(inner, ""), mode),
                Ok(()),
                "{:?}: {}",
                mode,
                inner
            );
        }
    }
}

#[test]
fn a_clear_through_a_receive_in_a_region_builds() {
    // A receive only the root's `[clear(` / `[clear 1(` boxes send to (`[s x]`), into the left inlet of each filter
    // whose `clear` is lowered: the desugar wires it into the count carrier as a box wired in directly.
    let top =
        "#X msg 200 10 clear;\n#X obj 200 40 s x;\n#X msg 300 10 clear 1;\n#X obj 300 40 s x;\n\
               #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";
    for class in ["lop~ 500", "hip~ 50", "bp~ 800 3", "vcf~ 3"] {
        let inner = format!(
            "#X obj 10 40 {};\n#X obj 100 40 r x;\n{}#X connect 4 0 3 0;\n",
            class, THROUGH
        );
        for mode in MODES {
            assert_eq!(
                lower(&region(&inner, top), mode),
                Ok(()),
                "{:?}: {}",
                mode,
                class
            );
        }
    }
}

#[test]
fn a_set_through_a_receive_into_a_filter_float_inlet_in_a_region_builds() {
    // A receive only the root's `[set 3(` / `[set 5(` boxes send to (`[s x]`), into `hip~`'s cutoff, `bp~`'s centre
    // and q and `vcf~`'s q: Pd posts "inlet: expected 'float' but got 'set'" for each message, as for a box wired in.
    let set_to_x =
        "#X msg 200 10 set 3;\n#X obj 200 40 s x;\n#X msg 300 10 set 5;\n#X obj 300 40 s x;\n\
                    #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";
    for (class, inlet) in [
        ("hip~ 50", 1),
        ("bp~ 800 3", 1),
        ("bp~ 800 3", 2),
        ("vcf~ 3", 2),
    ] {
        let inner = format!(
            "#X obj 10 40 {};\n#X obj 100 40 r x;\n{}#X connect 4 0 3 {};\n",
            class, THROUGH, inlet
        );
        for mode in MODES {
            assert_eq!(
                lower(&region(&inner, set_to_x), mode),
                Ok(()),
                "{:?}: {}:{}",
                mode,
                class,
                inlet
            );
        }
    }
    // The same receive with a float (Pd sets the cutoff with it, through the coefficient cells) or another selector
    // (its own post) also sent to the name builds, into `hip~`'s float cutoff and `lop~`'s signal cutoff; a `bang`
    // beside the `set`s (a built-in selector the inlet reads otherwise) keeps the refusal.
    let x = SUB_BASE + 3;
    for (class, extra, builds) in [
        ("hip~", "#X msg 400 10 500;\n", true),
        ("lop~", "#X msg 400 10 500;\n", true),
        ("hip~", "#X msg 400 10 foo 3;\n", true),
        ("lop~", "#X msg 400 10 clear;\n", true),
        ("hip~", "#X msg 400 10 bang;\n", false),
    ] {
        let top = format!(
            "{}{}#X obj 400 40 s x;\n#X connect 7 0 8 0;\n",
            set_to_x, extra
        );
        let inner = format!(
            "#X obj 10 40 {} 50;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
            class, THROUGH
        );
        for mode in MODES {
            if builds {
                assert_eq!(
                    lower(&region(&inner, &top), mode),
                    Ok(()),
                    "{:?}: {} {}",
                    mode,
                    class,
                    extra
                );
            } else {
                assert_msg_refusal(&region(&inner, &top), mode, class, x);
            }
        }
    }
}

#[test]
fn a_mixed_receive_with_another_target_in_a_region_builds() {
    // The root's `[set 3(` and `[500(` through `[s x]` into a receive of the canvas that feeds `hip~`'s cutoff and a
    // `[print R]` (Pd hands the `set` to the print and posts for the inlet), or a second receive of the name in the
    // canvas into `lop~`'s cutoff beside it.
    let top = "#X msg 200 10 set 3;\n#X obj 200 40 s x;\n#X msg 300 10 500;\n#X obj 300 40 s x;\n\
               #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";
    let print = format!(
        "#X obj 10 40 hip~ 50;\n#X obj 100 40 r x;\n#X obj 100 70 print R;\n{}#X connect 4 0 3 1;\n\
         #X connect 4 0 5 0;\n",
        THROUGH
    );
    let two =
        "#X obj 10 40 hip~ 50;\n#X obj 100 40 r x;\n#X obj 10 70 lop~ 3000;\n#X obj 200 40 r x;\n\
               #X connect 0 0 3 0;\n#X connect 3 0 5 0;\n#X connect 5 0 1 0;\n#X connect 4 0 3 1;\n\
               #X connect 6 0 5 1;\n"
            .to_string();
    for mode in MODES {
        for inner in [&print, &two] {
            assert_eq!(
                lower(&region(inner, top), mode),
                Ok(()),
                "{:?}: {}",
                mode,
                inner
            );
        }
    }
}

#[test]
fn a_message_lop_cutoff_has_no_method_for_in_a_region_builds() {
    // `lop~`'s cutoff is a signal inlet: Pd posts "inlet: expected 'signal' but got '<sel>'" for a `set` wired in, a
    // `set` from the root through `[s x]` / `[r x]`, or a `clear` through the receive.
    let wired = format!(
        "#X obj 10 40 lop~ 500;\n#X msg 100 40 set 3;\n#X obj 100 10 r x;\n{}#X connect 5 0 4 0;\n\
         #X connect 4 0 3 1;\n",
        THROUGH
    );
    let through = format!(
        "#X obj 10 40 lop~ 500;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
        THROUGH
    );
    let set_to_x = "#X msg 200 10 set 3;\n#X obj 200 40 s x;\n#X connect 3 0 4 0;\n";
    let clear_to_x = "#X msg 200 10 clear;\n#X obj 200 40 s x;\n#X connect 3 0 4 0;\n";
    for mode in MODES {
        for (inner, top) in [(&wired, ""), (&through, set_to_x), (&through, clear_to_x)] {
            assert_eq!(
                lower(&region(inner, top), mode),
                Ok(()),
                "{:?}: {} {}",
                mode,
                inner,
                top
            );
        }
    }
    // A `signal` message is handed to `lop~` by its signal inlet, not posted: the refusal stays.
    let signal_to_x = "#X msg 200 10 signal 3;\n#X obj 200 40 s x;\n#X connect 3 0 4 0;\n";
    for mode in MODES {
        assert_msg_refusal(&region(&through, signal_to_x), mode, "lop~", SUB_BASE + 3);
    }
}

#[test]
fn signal_to_control_objects_keep_the_reblock_refusal() {
    // The classes that send to control once a run: today's text, naming the object (`line~` and `tabread4~` build,
    // `regionline_tests.rs`).
    let x = SUB_BASE + 3;
    let rows = [
        ("snapshot~", "#X obj 10 40 snapshot~;\n#X obj 100 40 print S;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 1 0;\n"),
        ("env~", "#X obj 10 40 env~;\n#X obj 100 40 print S;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 1 0;\n"),
        ("threshold~", "#X obj 10 40 threshold~;\n#X obj 100 40 print S;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 0 0 1 0;\n"),
        ("print~", "#X obj 10 40 print~;\n#X connect 0 0 3 0;\n#X connect 0 0 1 0;\n"),
    ];
    for mode in MODES {
        for (class, inner) in rows {
            let e = lower(&region(inner, ""), mode).expect_err("refused");
            let want = format!(
                "`block~` (node {}): {} `{}` (node {})",
                SUB_BASE + 2,
                BLOCK_REBLOCK_REFUSAL,
                class,
                x
            );
            assert!(
                e.text().contains(&want),
                "{:?}: want {:?} in {}",
                mode,
                want,
                e
            );
        }
    }
}

/// `osc~ 330` into two sub-patches, `pd r` (canvas 1, reblocked by `block~ 256`, `r_inner` after its `inlet~`,
/// `outlet~` and `block~`) and `pd s` (canvas 2, no `block~`: `inlet~ -> *~ 1 -> outlet~` with `r y` into the `*~`'s
/// right inlet), each to one channel.
fn two_canvases(r_inner: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 osc~ 330;\n#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 200 outlet~;\n#X obj 200 10 block~ 256;\n{}#X restore 10 50 pd r;\n\
         #N canvas 0 0 450 300 s 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 *~ 1;\n#X obj 10 70 outlet~;\n#X obj 100 10 r y;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 1;\n#X restore 100 50 pd s;\n#X obj 10 130 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n",
        r_inner
    )
}

/// The patch after the two desugar passes of `build.rs` (`expand_clip_controls`, then `insert_binop_vars`), and the
/// nodes they added.
fn desugared(t: &str, mode: CompatMode) -> (pdlang_front::pdparse::Patch, Vec<usize>) {
    let p = parsed(t, mode);
    let q = pdlang_control::control::insert_binop_vars(
        &pdlang_control::control::expand_clip_controls(&p),
    );
    let added = q
        .nodes
        .iter()
        .map(|n| n.index.untyped())
        .filter(|i| p.node(NodeId::from_untyped(*i)).is_none())
        .collect();
    (q, added)
}

#[test]
fn the_vars_of_a_regions_binops_and_clip_bounds_are_in_its_canvas() {
    let mul = format!(
        "#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
        THROUGH
    );
    let clip = format!(
        "#X obj 10 40 clip~ -1 1;\n#X obj 100 40 r x;\n#X obj 100 70 r z;\n{}#X connect 4 0 3 1;\n#X connect 5 0 3 2;\n",
        THROUGH
    );
    for mode in MODES {
        // `*~`'s var in the region (canvas 1); the plain sub-patch's var keeps the index past the whole patch.
        let (q, added) = desugared(&two_canvases(&mul), mode);
        let vars: Vec<&pdlang_front::pdparse::Node> = added
            .iter()
            .filter_map(|i| q.node(NodeId::from_untyped(*i)))
            .filter(|n| n.name == "sig~")
            .collect();
        assert_eq!(vars.len(), 2, "{:?}: {:?}", mode, added);
        let into = |n: &pdlang_front::pdparse::Node| {
            q.edges
                .iter()
                .find(|e| e.src_node == n.index)
                .map(|e| e.dst_node)
        };
        for v in &vars {
            let dst = into(v).expect("feeds its binop");
            if canvas_of(dst.untyped()) == 1 {
                assert_eq!(v.index, NodeId::from_untyped(SUB_BASE + 5), "{:?}", mode);
            } else {
                assert_eq!(
                    v.index,
                    NodeId::from_untyped(2 * SUB_BASE + 4),
                    "{:?}",
                    mode
                );
            }
        }
        // Both bounds' vars in the region, wired into the `clip~` itself (no `min~` / `max~` pair in the pd modes).
        let (q, added) = desugared(&two_canvases(&clip), mode);
        let ns: Vec<(String, usize)> = added
            .iter()
            .filter_map(|i| q.node(NodeId::from_untyped(*i)))
            .filter(|n| canvas_of(n.index.untyped()) == 1)
            .map(|n| (n.name.clone(), n.index.untyped()))
            .collect();
        let count = |c: &str| ns.iter().filter(|(n, _)| n == c).count();
        assert_eq!(
            (count("min~"), count("sig~")),
            (0, 2),
            "{:?}: {:?}",
            mode,
            ns
        );
        let clip_box = q
            .node(NodeId::from_untyped(SUB_BASE + 3))
            .expect("the clip~");
        assert_eq!(clip_box.name, "clip~", "{:?}", mode);
        let mut bound_srcs: Vec<(usize, usize)> = q
            .edges
            .iter()
            .filter(|e| e.dst_node == clip_box.index && e.dst_inlet >= InletIdx::new(1))
            .map(|e| (e.dst_inlet.index(), e.src_node.untyped()))
            .collect();
        bound_srcs.sort();
        let mut want: Vec<(usize, usize)> = ns
            .iter()
            .map(|(_, i)| *i)
            .zip([1, 2])
            .map(|(i, k)| (k, i))
            .collect();
        want.sort();
        assert_eq!(bound_srcs, want, "{:?}", mode);
    }
}

#[test]
fn hvcc_mode_keeps_the_vars_past_the_whole_patch() {
    let mul = format!(
        "#X obj 10 40 *~ 1;\n#X obj 100 40 r x;\n{}#X connect 4 0 3 1;\n",
        THROUGH
    );
    let (_, added) = desugared(&two_canvases(&mul), CompatMode::Hvcc);
    assert!(added.iter().all(|i| canvas_of(*i) == 2), "{:?}", added);
}

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: std::cell::RefCell<Vec<(u32, String, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

extern "C" fn hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    ts: u32,
    a: *const Atom,
    n: i32,
) {
    let l = unsafe { std::ffi::CStr::from_ptr(label) }
        .to_string_lossy()
        .into_owned();
    let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
    SEEN.with(|s| s.borrow_mut().push((ts, l, atoms[0].f)));
}

/// The prints of `text` in `mode`, JIT-run through the ctx ABI for `ticks` ticks in process() calls of 512 samples
/// (plibpd's host block): (time stamp, label, value).
fn prints(text: &str, mode: CompatMode, ticks: usize) -> Vec<(u32, String, f32)> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m
        .get_function("pdlang_host_print")
        .expect("imports the print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut left = ticks * 64;
    while left > 0 {
        let c = left.min(512);
        let mut out = vec![0f32; 2 * c];
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        left -= c;
    }
    SEEN.with(|s| s.borrow().clone())
}

/// A sub-patch `pd <name>` reblocked by `block~ <block>`: `inlet~ -> *~ -> outlet~`, with `bang~ -> [f] x [+ 1]`
/// printed as `<name>` and into the `*~`'s right inlet (the `p319ab_bang` abstraction of
/// `tests/patches/vanobj/`, box for box).
fn bang_region(name: &str, block: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 {name} 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 *~;\n#X obj 10 200 outlet~;\n\
         #X obj 100 10 bang~;\n#X obj 100 40 f;\n#X obj 140 40 + 1;\n#X obj 100 70 print {name};\n\
         #X obj 200 10 block~ {block};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 1 1;\n#X connect 4 0 6 0;\n\
         #X restore 10 50 pd {name};\n"
    )
}

/// The counter prints Pd's rule gives a region that runs every `period` ticks from tick 0, over `ticks` ticks: the
/// run at tick `t` bangs at tick `t + 1`'s start (Pd's logical time `64 (t + 1)` samples), counting from 0.
fn counts(name: &str, period: usize, ticks: usize) -> Vec<(usize, String, f32)> {
    (0..ticks)
        .step_by(period)
        .filter(|t| t + 1 < ticks)
        .enumerate()
        .map(|(k, t)| (t + 1, name.to_string(), k as f32))
        .collect()
}

/// The prints with their stamps read as ticks (each a tick start).
fn by_tick(seen: Vec<(u32, String, f32)>) -> Vec<(usize, String, f32)> {
    seen.into_iter()
        .map(|(ts, l, v)| {
            assert_eq!(ts % 64, 0, "{} {} at {}", l, v, ts);
            (ts as usize / 64, l, v)
        })
        .collect()
}

/// Merge per-tick lists, at a shared tick in the order of `lists` (Pd's clock order there).
fn merged(lists: &[Vec<(usize, String, f32)>]) -> Vec<(usize, String, f32)> {
    let mut all: Vec<(usize, usize, (usize, String, f32))> = Vec::new();
    for (k, l) in lists.iter().enumerate() {
        all.extend(l.iter().cloned().map(|x| (x.0, k, x)));
    }
    all.sort_by_key(|(t, k, _)| (*t, *k));
    all.into_iter().map(|(_, _, x)| x).collect()
}

#[test]
fn two_regions_bang_once_per_run_at_the_ticks_libpd_prints() {
    // `sig~ 1` into `pd reg4` (`block~ 256 1`, a run every 4 ticks) and `pd reg16` (`block~ 1024 1`, every 16), one a
    // channel (row `p319g_bang_two`). libpd's trace: reg16 0 and reg4 0 at tick 1 (1.333 ms), reg4 1 at tick 5, ...,
    // reg16 1 and reg4 4 at tick 17: at a shared tick the clock of `pd reg16` first, Pd's DSP order.
    let t = format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ 1;\n#X obj 10 130 dac~ 1 2;\n{}{}\
         #X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 2 0 1 0;\n#X connect 3 0 1 1;\n",
        bang_region("reg4", "256 1"),
        bang_region("reg16", "1024 1")
    );
    let ticks = 48;
    let want = merged(&[counts("reg16", 16, ticks), counts("reg4", 4, ticks)]);
    assert_eq!(want.len(), 3 + 12);
    for mode in MODES {
        assert_eq!(by_tick(prints(&t, mode, ticks)), want, "{:?}", mode);
    }
}

#[test]
fn a_root_bang_tilde_beside_a_region_bangs_every_tick() {
    // Row `p319h_bang_root`: a root `bang~` counter beside a `block~ 256 1` region's. libpd's trace: root 0, reg 0 at
    // tick 1, root 1 at tick 2, ...: the root's clock every tick, as without the region, and first at a shared tick.
    let t = format!(
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ 1;\n#X obj 10 130 dac~ 1 2;\n{}#X obj 200 10 bang~;\n\
         #X obj 200 40 f;\n#X obj 240 40 + 1;\n#X obj 200 70 print root;\n#X obj 200 100 *~;\n\
         #X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n\
         #X connect 4 0 6 0;\n#X connect 4 0 7 1;\n#X connect 0 0 7 0;\n#X connect 7 0 1 1;\n",
        bang_region("reg", "256 1")
    );
    let ticks = 40;
    let root = counts("root", 1, ticks);
    let want = merged(&[root.clone(), counts("reg", 4, ticks)]);
    for mode in MODES {
        let got = by_tick(prints(&t, mode, ticks));
        assert_eq!(got, want, "{:?}", mode);
        let only_root: Vec<_> = got.into_iter().filter(|x| x.1 == "root").collect();
        assert_eq!(only_root, root, "{:?}", mode);
    }
}

#[test]
fn a_bang_tilde_below_one_tick_or_under_switch_keeps_its_refusal() {
    let sub = |block: &str| {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ 1;\n#X obj 10 130 dac~ 1 2;\n{}\
             #X connect 0 0 2 0;\n#X connect 2 0 1 0;\n",
            bang_region("r", block)
        )
    };
    for mode in MODES {
        // `block~ 128 4`: two runs a tick, whose start-up (and Pd's one bang for both) is not built
        let e = lower(&sub("128 4"), mode).expect_err("refused");
        assert!(
            e.text().contains(&format!(
                "`block~` (node {}): `block~ 128 4`: the hop of 32 samples is below one tick (64), whose start-up is \
                 not built",
                SUB_BASE + 7
            )),
            "{:?}: {}",
            mode,
            e
        );
        // `switch~`: the `bang~`'s own text
        let e = lower(&sub("256 1").replace("block~ 256 1", "switch~"), mode).expect_err("refused");
        assert!(
            e.text()
                .contains("`bang~` inside a `switch~` canvas is not built"),
            "{:?}: {}",
            mode,
            e
        );
    }
}
