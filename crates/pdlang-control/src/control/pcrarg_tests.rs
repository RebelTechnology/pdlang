//! libpd / pdlang mode: a box whose typed creation arguments Pd's object maker rejects (`pd_typedmess`, a symbol in an
//! `A_FLOAT` / `A_DEFFLOAT` slot or a nonzero number in a table or delay-line name's `A_DEFSYM` slot; classes.rs
//! `PD_TYPED_CREATORS`) is refused by the class check with Pd's reason,
//! connected or not, and a never-fires or display chain holding one is dropped with that reason as its warning. A
//! `$`-led argument is left to the abstraction's arguments; hvcc mode reads the arguments its own way and is
//! unchanged. The renders against libpd are the compliance suite's `pcra_*` rows (tests/cases/pcrarg.mk).
use super::super::desugar::desugar_gui;
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Pd's reason for a box of `class` whose `k`-th creation argument is a symbol in a float slot.
fn pd_text(class: &str, k: usize) -> String {
    format!(
        "`{}` creation arg {} is not a number: vanilla Pd does not create the object (bad arguments)",
        class, k
    )
}

/// `body` (nodes from 0) in `mode`, as parsed.
fn parse(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `[sig~ 1]` (node 0) into every inlet of `obj` (node 1, `inlets` of them) -> `dac~` (node 2).
fn fed_sig(obj: &str, inlets: usize) -> String {
    let mut s = format!(
        "#X obj 10 10 sig~ 1;\n#X obj 10 40 {};\n#X obj 10 70 dac~;\n",
        obj
    );
    for i in 0..inlets {
        s.push_str(&format!("#X connect 0 0 1 {};\n", i));
    }
    s.push_str("#X connect 1 0 2 0;\n");
    s
}

/// `obj` (node 0) with no connection, beside an audible `osc~ 440 -> *~ 0.1 -> dac~`.
fn lone(obj: &str) -> String {
    format!(
        "#X obj 10 10 {};\n#X obj 10 40 osc~ 440;\n#X obj 10 70 *~ 0.1;\n#X obj 10 100 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        obj
    )
}

/// The front end's last pass and the class check on `p`: the check's result and the pass's warnings.
fn desugar_check(p: &Patch) -> (Result<(), Diag>, Vec<Warning>) {
    let (d, w) = warn::collect(|| desugar_gui(p));
    (check_lowered_classes_env(&d, true, false), w)
}

/// A fed signal box with a symbol argument is refused with Pd's reason, after every pass, in both pd modes.
#[test]
fn pcrarg_refuses_a_fed_box() {
    for m in PD_MODES {
        for (obj, inlets, class, k) in [
            ("lop~ foo", 2, "lop~", 1),
            ("rpole~ foo", 2, "rpole~", 1),
            ("rzero~ foo", 2, "rzero~", 1),
            ("rzero_rev~ foo", 2, "rzero_rev~", 1),
            ("phasor~ foo", 2, "phasor~", 1),
            ("cos~ foo", 1, "cos~", 1),
            ("osc~ foo", 2, "osc~", 1),
            ("hip~ foo", 2, "hip~", 1),
            ("bp~ 100 foo", 3, "bp~", 2),
            ("clip~ -1 foo", 3, "clip~", 2),
            ("vcf~ foo", 3, "vcf~", 1),
        ] {
            let (r, w) = desugar_check(&parse(&fed_sig(obj, inlets), m));
            let e = r.expect_err(obj);
            assert!(e.text().contains(&pd_text(class, k)), "{m:?} {obj}: {e}");
            assert!(e.text().contains("(node 1)"), "{m:?} {obj}: {e}");
            assert!(w.is_empty(), "{m:?} {obj}: {w:?}");
        }
    }
}

/// A creation argument Pd's object maker reads in a slot of type `t`: a symbol for a symbol or name slot.
fn good_arg(t: char) -> &'static str {
    if t == 'f' {
        "1"
    } else {
        "nm"
    }
}

/// Every class of the table, with `foo` in its first float slot, is refused at the class check with that slot's
/// number; a number there (a 0 in a first name slot, Pd's empty symbol), a missing argument and a symbol past the
/// declared ones are not.
#[test]
fn pcrarg_reads_each_class_by_its_types() {
    for m in PD_MODES {
        for (class, types) in PD_TYPED_CREATORS {
            if let Some(k) = types.find('f') {
                let mut args: Vec<&str> = types.chars().take(k).map(good_arg).collect();
                args.push("foo");
                let p = parse(&format!("#X obj 0 0 {} {};\n", class, args.join(" ")), m);
                let e = check_node_class(&p, &p.nodes[0], true, false).expect_err(class);
                assert!(
                    e.text().contains(&pd_text(class, k + 1)),
                    "{m:?} {class}: {e}"
                );
            }
            let past: Vec<&str> = types.chars().map(good_arg).chain(["foo"]).collect();
            let num = if types.starts_with('f') { "1" } else { "0" };
            for ok in [String::new(), num.to_string(), past.join(" ")] {
                let p = parse(&format!("#X obj 0 0 {} {};\n", class, ok), m);
                assert_eq!(
                    pd_creation_arg_why(&p, &p.nodes[0]),
                    None,
                    "{m:?} {class} {ok}"
                );
            }
        }
    }
}

/// Every class of the table with a name slot, given a nonzero number there, is refused with that slot's number; a 0
/// there (Pd's empty symbol) is not. A symbol slot that is not a name (a time unit, a signal bus name) is left to
/// the check that reads it. hvcc mode: no Pd refusal.
#[test]
fn pcrarg_refuses_a_number_in_a_name_slot() {
    for m in PD_MODES {
        let mut named = 0;
        for (class, types) in PD_TYPED_CREATORS {
            let Some(k) = types.find('n') else { continue };
            named += 1;
            let mut args: Vec<&str> = types.chars().take(k).map(good_arg).collect();
            args.push("3");
            let p = parse(&format!("#X obj 0 0 {} {};\n", class, args.join(" ")), m);
            let e = check_node_class(&p, &p.nodes[0], true, false).expect_err(class);
            assert!(
                e.text().contains(&format!(
                    "`{class}` creation arg {} is a nonzero number where Pd reads a symbol (a name): vanilla Pd \
                     does not create the object (bad arguments)",
                    k + 1
                )),
                "{m:?} {class}: {e}"
            );
            args[k] = "0";
            let p = parse(&format!("#X obj 0 0 {} {};\n", class, args.join(" ")), m);
            assert_eq!(pd_creation_arg_why(&p, &p.nodes[0]), None, "{m:?} {class}");
        }
        assert_eq!(named, 5, "table, delwrite~, delread~, delread4~, vd~");
    }
    for obj in [
        "delay 1 1 2",
        "metro 1 1 2",
        "timer 1 2",
        "s~ 5",
        "catch~ 5",
    ] {
        let p = parse(&lone(obj), CompatMode::Libpd);
        assert_eq!(pd_creation_arg_why(&p, &p.nodes[0]), None, "{obj}");
    }
    for obj in ["table 5 64", "delwrite~ 3 100", "vd~ 3"] {
        let p = parse(&lone(obj), CompatMode::Hvcc);
        assert_eq!(pd_creation_arg_why(&p, &p.nodes[0]), None, "{obj}");
    }
}

/// An unconnected box Pd does not create keeps its refusal: the inert-box pass does not drop it, in both pd modes.
#[test]
fn pcrarg_refuses_an_unconnected_box() {
    for m in PD_MODES {
        for (obj, class, k) in [
            ("+ foo", "+", 1),
            ("phasor~ foo", "phasor~", 1),
            ("table p145t foo", "table", 2),
            ("clip 0 foo", "clip", 2),
            ("delay foo", "delay", 1),
        ] {
            let p = parse(&lone(obj), m);
            assert_eq!(dropped_box(&p, &p.nodes[0]), None, "{m:?} {obj}");
            let (r, w) = desugar_check(&p);
            let e = r.expect_err(obj);
            assert!(e.text().contains(&pd_text(class, k)), "{m:?} {obj}: {e}");
            assert!(w.is_empty(), "{m:?} {obj}: {w:?}");
        }
    }
}

/// A `$`-led argument is a dollar the abstraction's arguments fill: not refused here.
#[test]
fn pcrarg_leaves_a_dollar_argument() {
    for m in PD_MODES {
        for obj in ["phasor~ \\$1", "+ \\$1", "table t \\$2", "clip \\$1 \\$2"] {
            let p = parse(&lone(obj), m);
            assert!(
                p.nodes[0]
                    .args
                    .iter()
                    .any(|a| matches!(a, Arg::Sym(s) if s.contains('$'))),
                "{m:?} {obj}: {:?}",
                p.nodes[0].args
            );
            assert_eq!(pd_creation_arg_why(&p, &p.nodes[0]), None, "{m:?} {obj}");
            let (l, _) =
                crate::pdtree::load_patch_file_mode("t.pd", &format!("{}{}", H, lone(obj)), m)
                    .expect("loads");
            let n = l
                .nodes
                .iter()
                .find(|n| n.index == NodeId::new(0))
                .expect("node 0");
            assert_eq!(
                pd_creation_arg_why(&l, n),
                None,
                "{m:?} {obj}: {:?}",
                n.args
            );
        }
    }
}

/// The marker a pd-mode rewrite gives a `clip~` it keeps (`desugar::PD_CLIP_CELL`, a bound a `sig~` carries) is no
/// creation argument of Pd's: the box is not refused for it.
#[test]
fn pcrarg_leaves_a_rewrite_marker() {
    for m in PD_MODES {
        let mut p = parse(&lone("clip~ 0"), m);
        p.nodes[0]
            .args
            .push(Arg::Sym(super::super::desugar::PD_CLIP_CELL.to_string()));
        assert_eq!(pd_creation_arg_why(&p, &p.nodes[0]), None, "{m:?}");
        p.nodes[0].args[1] = Arg::Sym("foo".to_string());
        assert_eq!(
            pd_creation_arg_why(&p, &p.nodes[0]),
            Some(pd_text("clip~", 2)),
            "{m:?}"
        );
    }
}

/// hvcc mode reads the arguments its own way: no Pd creation-argument refusal, and the class check passes a fed
/// `cos~ foo` and an unconnected `[+ foo]`, which hvcc builds (its own refusals: `hvsymarg_tests.rs`).
#[test]
fn pcrarg_hvcc_mode_unchanged() {
    for obj in ["cos~ foo", "rpole~ foo"] {
        let p = parse(&fed_sig(obj, 1), CompatMode::Hvcc);
        assert_eq!(pd_creation_arg_why(&p, &p.nodes[1]), None, "{obj}");
        assert_eq!(
            check_node_class(&p, &p.nodes[1], true, false),
            Ok(()),
            "{obj}"
        );
    }
    for obj in ["+ foo", "table p145t foo"] {
        let p = parse(&lone(obj), CompatMode::Hvcc);
        assert_eq!(pd_creation_arg_why(&p, &p.nodes[0]), None, "{obj}");
        assert_eq!(
            check_node_class(&p, &p.nodes[0], true, false),
            Ok(()),
            "{obj}"
        );
    }
}

/// `[loadbang] -> [openpanel foo] -> [print]`: Pd does not create the `openpanel`, so nothing prints; the never-fires
/// pass drops the chain with Pd's reason, at the `openpanel`. hvcc mode never comes to that pass.
#[test]
fn pcrarg_never_fires_chain_says_pd_does_not_create_the_box() {
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 openpanel foo;\n#X obj 10 70 print o;\n\
                #X obj 100 10 osc~ 440;\n#X obj 100 40 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    for m in PD_MODES {
        let (r, w) = desugar_check(&parse(body, m));
        assert_eq!(r, Ok(()), "{m:?}");
        assert_eq!(w.len(), 1, "{m:?}: {w:?}");
        assert_eq!(w[0].name, warn::NEVER_FIRES);
        assert_eq!(w[0].node, Some(NodeId::new(1)));
        assert!(
            w[0].text.contains(&pd_text("openpanel", 1)),
            "{m:?}: {}",
            w[0].text
        );
        assert!(
            w[0].text.ends_with("the chain of 2 boxes is dropped"),
            "{m:?}: {}",
            w[0].text
        );
    }
    let (_, w) = desugar_check(&parse(body, CompatMode::Hvcc));
    assert!(w.is_empty(), "{w:?}");
}
