//! A `#X connect` that names a box, an outlet or an inlet that does not exist ([`bad_connects`]).
//! Vanilla Pd 0.56-5 drops it at load with "connection failed" (`src/g_editor.c` `canvas_connect`) and loads the
//! patch; hvcc reports an error and fails (pd2hv's `ERROR_UNABLE_TO_CONNECT_OBJECTS` for a missing box, outlet or
//! abstraction inlet, hv2ir's "connects to out-of-range let" for a missing `dac~` inlet). `libpd` / `pdlang`
//! mode drop it with a `pdlang: warning:`; hvcc mode refuses the patch.

use super::*;
use crate::pdparse::CompatMode;

const C: &str = "#N canvas 0 0 450 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `osc~ 440 -> dac~` (both channels) plus `extra` records.
fn osc(extra: &str) -> String {
    format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n{}",
        C, extra
    )
}

/// No class is a user abstraction.
fn none(_: &str) -> Option<Option<(usize, usize)>> {
    None
}

fn bad(s: &str) -> Vec<BadConnect> {
    bad_connects(&PdFile::parse("t.pd", s), &none)
}

/// A fresh directory for one test (scratch).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_badconn_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        std::fs::write(d.join(name), text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, root: &str, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join(root);
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
}

#[test]
fn port_counts_follow_pd_and_its_arguments() {
    let v = |c: &str, a: &[&str]| vanilla_ports(c, a);
    assert_eq!(v("osc~", &["440"]), Some((2, 1)));
    assert_eq!(v("dac~", &[]), Some((2, 0)));
    assert_eq!(v("dac~", &["1", "2", "3", "4"]), Some((4, 0)));
    assert_eq!(v("adc~", &["1"]), Some((1, 1)));
    assert_eq!(v("t", &["b", "b", "b"]), Some((1, 3)));
    assert_eq!(v("trigger", &[]), Some((1, 2)));
    assert_eq!(v("pack", &["f", "f", "f"]), Some((3, 1)));
    assert_eq!(v("unpack", &[]), Some((1, 2)));
    assert_eq!(v("sel", &["1"]), Some((2, 2)));
    assert_eq!(v("select", &["1", "2"]), Some((1, 3)));
    assert_eq!(v("route", &["a", "b", "c"]), Some((1, 4)));
    assert_eq!(v("s", &["x"]), Some((1, 0)));
    assert_eq!(v("send", &[]), Some((2, 0)));
    assert_eq!(v("r", &["x"]), Some((0, 1)));
    assert_eq!(v("receive", &[]), Some((1, 1)));
    assert_eq!(v("v", &["x"]), Some((1, 1)));
    assert_eq!(v("list", &["split"]), Some((2, 3)));
    assert_eq!(v("list", &["1", "2"]), Some((2, 1)));
    assert_eq!(v("array", &["size", "t"]), Some((2, 1)));
    assert_eq!(v("*~", &["0.5"]), Some((2, 1)));
    assert_eq!(v("print", &["x"]), Some((1, 0)));
    // not modelled: argument-dependent counts, and unknown classes (Pd gives those dummy lets)
    assert_eq!(v("expr", &["$f1+$f2"]), None);
    assert_eq!(v("tgl", &[]), None);
    assert_eq!(v("pbc_no_such_class", &[]), None);
}

/// The MIDI input boxes (src/x_midi.c): no inlet, the channel outlet only for channel 0, `ctlin`'s
/// controller-number outlet only with no controller number (and channel 0).
#[test]
fn midi_in_port_counts_follow_their_arguments() {
    let v = |c: &str, a: &[&str]| vanilla_ports(c, a);
    for (c, omni) in [
        ("notein", 3),
        ("pgmin", 2),
        ("bendin", 2),
        ("touchin", 2),
        ("polytouchin", 3),
    ] {
        assert_eq!(v(c, &[]), Some((0, omni)), "{c}");
        assert_eq!(v(c, &["0"]), Some((0, omni)), "{c} 0");
        assert_eq!(v(c, &["1"]), Some((0, omni - 1)), "{c} 1");
        assert_eq!(v(c, &["16", "9"]), Some((0, omni - 1)), "{c} 16 9");
        assert_eq!(v(c, &["0.5"]), Some((0, omni - 1)), "{c} 0.5");
        // A symbol channel fails the creation; a `$` argument's value is not known.
        assert_eq!(v(c, &["x"]), None, "{c} x");
        assert_eq!(v(c, &["\\$1"]), None, "{c} $1");
    }
    assert_eq!(v("ctlin", &[]), Some((0, 3)));
    assert_eq!(v("ctlin", &["7"]), Some((0, 2)));
    assert_eq!(v("ctlin", &["0"]), Some((0, 2)));
    assert_eq!(v("ctlin", &["-1"]), Some((0, 3)));
    assert_eq!(v("ctlin", &["7", "1"]), Some((0, 1)));
    assert_eq!(v("ctlin", &["-1", "1"]), Some((0, 1)));
    assert_eq!(v("ctlin", &["7", "0"]), Some((0, 2)));
    assert_eq!(v("ctlin", &["7", "0.5"]), Some((0, 2)));
    // `atom_getfloatarg` reads a symbol as 0.
    assert_eq!(v("ctlin", &["x"]), Some((0, 2)));
    assert_eq!(v("ctlin", &["-1", "x"]), Some((0, 3)));
    assert_eq!(v("ctlin", &["7", "\\$1"]), None);
}

/// A wire into a MIDI input box's inlet 0 and one from an outlet `notein 1` lacks are both findings.
#[test]
fn a_wire_into_a_midi_input_or_past_its_outlets_is_bad() {
    let s = format!(
        "{}#X msg 10 10 1;\n#X obj 10 40 notein 1;\n#X obj 10 70 print;\n#X connect 0 0 1 0;\n\
         #X connect 1 2 2 0;\n#X connect 1 1 2 0;\n",
        C
    );
    let b = bad(&s);
    assert_eq!(b.len(), 2);
    assert_eq!(
        b[0].what,
        BadEnd::Inlet {
            class: "notein".into(),
            have: 0
        }
    );
    assert_eq!(
        b[1].what,
        BadEnd::Outlet {
            class: "notein".into(),
            have: 2
        }
    );
}

/// j165c: a connect to no object 6 and one from `osc~`'s missing outlet 3.
#[test]
fn j165c_has_a_missing_box_and_a_missing_outlet() {
    let s = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 6 0;\n\
         #X connect 0 3 1 1;\n",
        C
    );
    let f = PdFile::parse("j.pd", &s);
    let b = bad_connects(&f, &none);
    assert_eq!(b.len(), 2);
    assert_eq!(b[0].what, BadEnd::DstBox { have: 2 });
    assert_eq!((b[0].pos.line, b[0].pos.col), (5, 1));
    assert_eq!(
        b[1].what,
        BadEnd::Outlet {
            class: "osc~".into(),
            have: 1
        }
    );
    assert_eq!(
        b[0].describe(&f),
        "`#X connect 0 0 6 0`: destination object 6 does not exist (the patch has 2 object(s))"
    );
    assert_eq!(
        b[1].describe(&f),
        "`#X connect 0 3 1 1`: [osc~] (object 0) has no outlet 3 (it has 1)"
    );
}

#[test]
fn missing_source_box_and_missing_inlet() {
    let b = bad(&osc("#X connect 5 0 1 1;\n#X connect 0 0 1 4;\n"));
    assert_eq!(b.len(), 2);
    assert_eq!(b[0].what, BadEnd::SrcBox { have: 2 });
    assert_eq!(
        b[1].what,
        BadEnd::Inlet {
            class: "dac~".into(),
            have: 2
        }
    );
}

/// Valid connections of every kind of box give no finding: messages, sub-patch lets, argument-dependent
/// counts, unknown classes (dummy lets in Pd), iemguis.
#[test]
fn valid_connections_are_not_findings() {
    let s = format!(
        "{}#X msg 10 10 1 2 3;\n#X obj 10 40 unpack f f f;\n#X obj 10 70 pack f f f;\n#X obj 10 100 print;\n\
         #X obj 100 10 pbc_unknown;\n#X obj 100 40 tgl 15 0 empty empty empty;\n#X obj 100 70 sel 1 2;\n\
         #X connect 0 0 1 0;\n#X connect 1 2 2 2;\n#X connect 2 0 3 0;\n#X connect 4 7 5 3;\n\
         #X connect 5 0 6 0;\n#X connect 6 2 3 0;\n",
        C
    );
    assert_eq!(bad(&s), vec![]);
    assert_eq!(bad(&osc("")), vec![]);
}

/// Inside a sub-patch the connect is checked against that canvas; a root connect into a sub-patch box is
/// checked against its `inlet` / `inlet~` objects.
#[test]
fn sub_patch_connects_are_checked_in_their_canvas() {
    let s = format!(
        "{}#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n\
         #X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 9 0;\n\
         #X connect 1 2 2 0;\n#X restore 10 40 pd sub;\n#X obj 10 70 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 0 0 1 1;\n#X connect 1 1 2 1;\n",
        C
    );
    let f = PdFile::parse("s.pd", &s);
    let b = bad_connects(&f, &none);
    let got: Vec<(CanvasId, BadEnd)> = b.iter().map(|b| (b.canvas, b.what.clone())).collect();
    assert_eq!(
        got,
        vec![
            (1, BadEnd::DstBox { have: 3 }),
            (
                1,
                BadEnd::Outlet {
                    class: "*~".into(),
                    have: 1
                }
            ),
            (
                0,
                BadEnd::Inlet {
                    class: "pd sub".into(),
                    have: 1
                }
            ),
            (
                0,
                BadEnd::Outlet {
                    class: "pd sub".into(),
                    have: 1
                }
            ),
        ]
    );
    assert!(b[0]
        .describe(&f)
        .contains("(the sub-patch `sub` has 3 object(s))"));
}

/// A comment has no lets; an abstraction's lets are its file's.
#[test]
fn comments_and_abstractions() {
    let b = bad(&osc("#X text 10 90 hello;\n#X connect 2 0 1 0;\n"));
    assert_eq!(
        b.iter().map(|b| b.what.clone()).collect::<Vec<_>>(),
        vec![BadEnd::Outlet {
            class: "comment".into(),
            have: 0
        }]
    );
    let s = format!(
        "{}#X obj 10 10 osc~;\n#X obj 10 40 pbcabs;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
        C
    );
    let abs = |c: &str| (c == "pbcabs").then_some(Some((1, 1)));
    let f = PdFile::parse("a.pd", &s);
    let b = bad_connects(&f, &abs);
    assert_eq!(b.len(), 1);
    assert_eq!(
        b[0].what,
        BadEnd::Inlet {
            class: "pbcabs".into(),
            have: 1
        }
    );
}

/// A file with a record the tree refuses (Pd's reading: a canvas command, here `#X bng`; hvcc's: `#X scalar`) is not
/// checked: its ordinals may not be Pd's. A selector Pd's canvas has no method for (`#X bogus`, an `unknown-record`
/// warning) takes no index in Pd either, so such a file is checked as Pd sees it.
#[test]
fn a_file_with_an_unknown_record_is_checked_unless_refused() {
    let b = bad(&osc("#X bogus 10 90;\n#X connect 0 0 9 0;\n"));
    assert_eq!(b.len(), 1, "{:?}", b);
    assert_eq!(b[0].what, BadEnd::DstBox { have: 2 });
    assert_eq!(bad(&osc("#X bng 10 90;\n#X connect 0 0 9 0;\n")), vec![]);
    let s = osc("#X scalar pbct 50 50 \\;;\n#X connect 0 0 9 0;\n");
    assert_eq!(bad_connects(&PdFile::parse_hvcc("t.pd", &s), &none), vec![]);
}

/// Pd's reading: a no-method record between two boxes leaves the connects' indices Pd's, so a connect into the box
/// after it is found when its inlet is missing, and the record's warning and the dropped connection's both reach the
/// load's warnings, in file order.
#[test]
fn a_no_method_record_and_a_bad_connect_both_warn() {
    let s = format!(
        "{}#X obj 10 10 loadbang;\n#X bogus;\n#X obj 10 40 print x;\n#X connect 0 0 1 0;\n#X connect 0 0 1 3;\n",
        C
    );
    let d = dir("nomethod", &[("pbc_nm.pd", &s)]);
    let p = d.join("pbc_nm.pd");
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (pt, i) = load_patch_file_mode(p.to_str().unwrap(), &s, m).expect("loads");
        assert_eq!(pt.edges.len(), 1, "{:?}", m);
        assert_eq!(i.warnings.len(), 2, "{:?}", i.warnings);
        assert!(
            i.warnings[0].contains(":3:1: `#X bogus` is ignored"),
            "{}",
            i.warnings[0]
        );
        assert!(i.warnings[1].contains(":6:1: "), "{}", i.warnings[1]);
        assert!(
            i.warnings[1].contains("connection is dropped"),
            "{}",
            i.warnings[1]
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Pd's reading: `#X scalar` is a box (object 2 here) with no inlet or outlet, so a connect into it is reported and
/// the boxes after it keep Pd's ordinals.
#[test]
fn a_scalar_is_a_box_with_no_inlet() {
    let s = osc("#X scalar pbct 50 50 \\;;\n#X obj 10 90 print;\n#X connect 0 0 2 0;\n");
    let f = PdFile::parse("t.pd", &s);
    assert!(matches!(
        f.canvases[0].items[2].kind,
        ItemKind::Scalar { .. }
    ));
    assert_eq!(f.canvases[0].items.len(), 4);
    let b = bad_connects(&f, &none);
    assert_eq!(b.len(), 1, "{:?}", b);
    assert_eq!(
        b[0].what,
        BadEnd::Inlet {
            class: "scalar".into(),
            have: 0
        }
    );
}

/// `osc~ -> listbox -> dac~`, the connects named by ordinal (the list box is object 1).
const LISTBOX: &str =
    "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X listbox 10 50 5 0 0 0 - - - 0;\n\
                       #X obj 10 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

/// What `diags` of `f` say, rendered: (code, rendered text) per diagnostic.
fn rendered(f: &PdFile) -> Vec<(String, String)> {
    f.diags
        .iter()
        .map(|d| (d.id.unwrap_or_default().to_string(), d.render(&f.path)))
        .collect()
}

/// pd modes: `#X listbox` is a box with one inlet and one outlet that takes an ordinal (Pd's `canvas_atom`), so the
/// connects past it name the boxes Pd names, and a bad one past it is reported.
#[test]
fn a_listbox_takes_an_ordinal_in_the_pd_modes() {
    let f = PdFile::parse("t.pd", LISTBOX);
    assert_eq!(rendered(&f), vec![]);
    assert!(matches!(
        f.canvases[0].items[1].kind,
        ItemKind::ListBox { .. }
    ));
    assert_eq!(f.canvases[0].items.len(), 3);
    assert_eq!(bad_connects(&f, &none), vec![]);
    // a connect past the list box to a box that does not exist, and one from a list box outlet it lacks (it has one)
    let s = format!("{}#X connect 2 0 3 0;\n#X connect 1 4 2 0;\n", LISTBOX);
    let b = bad(&s);
    assert_eq!(b.len(), 2, "{:?}", b);
    assert_eq!(b[0].what, BadEnd::DstBox { have: 3 });
    assert_eq!(
        b[1].what,
        BadEnd::Outlet {
            class: "listbox".into(),
            have: 1
        }
    );
    assert!(b[0]
        .describe(&PdFile::parse("t.pd", &s))
        .contains("(the patch has 3 object(s))"));
    // both pd modes load it: the list box is a node, the connects past it are kept
    let d = dir("listbox", &[("pbc_listbox.pd", LISTBOX)]);
    for m in PD_MODES {
        let (p, i) = load(&d, "pbc_listbox.pd", m).expect("a list box parses");
        assert!(i.warnings.is_empty(), "{:?}", i.warnings);
        assert_eq!(p.nodes.len(), 3, "{:?}", m);
        assert_eq!(p.nodes[1].name, "listbox");
        assert_eq!(p.edges.len(), 2);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// hvcc mode: `#X listbox` is a record hvcc does not parse, as before: the tree's `unknown-record` and the connects
/// counted without it (hvcc does not number it), and the connect checks do not run.
#[test]
fn a_listbox_is_refused_in_hvcc_mode() {
    let f = PdFile::parse_hvcc("t.pd", LISTBOX);
    assert_eq!(
        rendered(&f),
        vec![
            (
                "unknown-record".to_string(),
                "t.pd:3:1: error: don't know how to parse `#X listbox` (hvcc: \"Don't know how to parse line\")"
                    .to_string()
            ),
            (
                "connect-range".to_string(),
                "t.pd:6:1: error: `#X connect` destination 2 does not exist: its canvas has 2 object(s)".to_string()
            ),
        ]
    );
    assert_eq!(f.canvases[0].items.len(), 2);
    assert_eq!(bad_connects(&f, &none), vec![]);
}

/// A user abstraction holding a list box (Pd's own `output~`): the pd modes instantiate it, hvcc mode refuses it with
/// the parse errors of the abstraction's file.
#[test]
fn an_abstraction_with_a_listbox_loads_in_the_pd_modes_only() {
    let root = format!("{}#X obj 10 10 pbc_lbabs;\n", C);
    let d = dir(
        "lbabs",
        &[("pbc_lbroot.pd", &root), ("pbc_lbabs.pd", LISTBOX)],
    );
    for m in PD_MODES {
        let (p, i) = load(&d, "pbc_lbroot.pd", m).expect("the abstraction parses");
        assert!(i.warnings.is_empty(), "{:?}", i.warnings);
        assert!(p.nodes.iter().any(|n| n.name == "listbox"), "{:?}", m);
    }
    match load(&d, "pbc_lbroot.pd", CompatMode::Hvcc) {
        Err(LoadError::Refused(es)) => {
            let a = d.join("pbc_lbabs.pd");
            assert!(
                es.iter().any(|e| e.to_string().contains(&format!(
                    "{}:3:1: error: don't know how to parse `#X listbox` (hvcc: \"Don't know how to parse line\")",
                    a.display()
                ))),
                "{:?}",
                es
            );
            assert!(es
                .iter()
                .any(|e| e.to_string().contains("which is malformed")));
        }
        r => panic!("hvcc mode refuses: {:?}", r.map(|x| x.1)),
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// pd modes: the bad connects are dropped with one warning each, and the patch is the one without them; hvcc mode
/// refuses it with a positioned error per bad connect.
#[test]
fn pd_modes_drop_with_a_warning_and_hvcc_mode_lists_refusals() {
    let good = osc("");
    let badtext = osc("#X connect 0 0 6 0;\n#X connect 0 3 1 1;\n#X connect 0 0 1 7;\n");
    let d = dir("load", &[("pbc_good.pd", &good), ("pbc_bad.pd", &badtext)]);
    for m in PD_MODES {
        let (pg, ig) = load(&d, "pbc_good.pd", m).expect("good loads");
        let (pb, ib) = load(&d, "pbc_bad.pd", m).expect("bad loads in a pd mode");
        assert_eq!(pb, pg, "{:?}: the bad connects are dropped", m);
        assert!(ig.warnings.is_empty());
        assert_eq!(ib.warnings.len(), 3, "{:?}: {:?}", m, ib.warnings);
        let p = d.join("pbc_bad.pd");
        assert_eq!(
            ib.warnings[0].line(),
            format!(
                "pdlang: warning: {}:6:1: `#X connect 0 0 6 0`: destination object 6 does not exist (the patch has 2 \
                 object(s)); the connection is dropped, as vanilla Pd drops it (\"connection failed\")",
                p.display()
            )
        );
        assert!(ib.warnings[1]
            .contains(":7:1: `#X connect 0 3 1 1`: [osc~] (object 0) has no outlet 3"));
        assert!(
            ib.warnings[2].contains(":8:1: `#X connect 0 0 1 7`: [dac~] (object 1) has no inlet 7")
        );
    }
    match load(&d, "pbc_bad.pd", CompatMode::Hvcc) {
        Ok((pb, ib)) => {
            let (pg, _) = load(&d, "pbc_good.pd", CompatMode::Hvcc).expect("good loads");
            assert_ne!(pb, pg, "hvcc mode keeps the connects for the lowering");
            assert!(ib.warnings.is_empty());
            let es = &ib.hvcc_refusals;
            assert_eq!(es.len(), 3, "{:?}", es);
            assert!(es[0].to_string().contains(
                ":6:1: error: `#X connect 0 0 6 0`: destination object 6 does not exist"
            ));
            assert!(
                es.iter()
                    .all(|e| e.to_string().contains("hvcc refuses the patch")),
                "{:?}",
                es
            );
        }
        r => panic!(
            "hvcc mode loads and lists its refusals: {:?}",
            r.map(|x| x.1)
        ),
    }
    assert!(load(&d, "pbc_good.pd", CompatMode::Hvcc)
        .unwrap()
        .1
        .hvcc_refusals
        .is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

/// hvcc mode checks an outlet / inlet of an hvcc library abstraction against hvcc's own file (`list` has 3
/// outlets there): hvcc compiles such a patch (crates/pdlang-front/testdata/forms-probes/probes/f85_la18.pd: hvcc ok). The pd modes drop it (Pd's
/// `list append` has one outlet).
#[test]
fn hvcc_library_abstractions_are_not_refused_in_hvcc_mode() {
    let s = format!(
        "{}#X obj 10 10 list append;\n#X obj 10 40 print a;\n#X obj 10 70 print b;\n#X connect 0 0 1 0;\n\
         #X connect 0 1 2 0;\n",
        C
    );
    let d = dir("hvlib", &[("pbc_list.pd", &s)]);
    assert_eq!(hvcc_lib_lets("list"), Some((2, 3)));
    assert_eq!(hvcc_lib_lets("osc~"), Some((2, 1)));
    assert_eq!(hvcc_lib_lets("pbc_none"), None);
    let (_, i) = load(&d, "pbc_list.pd", CompatMode::Hvcc).expect("loads");
    assert!(i.hvcc_refusals.is_empty(), "{:?}", i.hvcc_refusals);
    let (_, i) = load(&d, "pbc_list.pd", CompatMode::Libpd).expect("loads");
    assert_eq!(i.warnings.len(), 1);
    assert!(i.warnings[0].contains("[list] (object 0) has no outlet 1 (it has 1)"));
    let _ = std::fs::remove_dir_all(&d);
}

/// Inside an abstraction too: the warning names the abstraction's file; the inlined patch is the one without the
/// bad connects. hvcc mode keeps its refusal of an abstraction with a connect to a missing box.
#[test]
fn abstraction_connects_are_dropped_in_the_pd_modes() {
    let half = |extra: &str| {
        format!(
            "{}#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n{}",
            C, extra
        )
    };
    let root = format!(
        "{}#X obj 10 10 osc~ 440;\n#X obj 10 40 pbcabs_half;\n#X obj 10 70 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        C
    );
    let good = dir(
        "absgood",
        &[("pbc_abs.pd", &root), ("pbcabs_half.pd", &half(""))],
    );
    let bad_abs = half("#X connect 1 0 7 0;\n#X connect 0 0 1 3;\n");
    let badd = dir(
        "absbad",
        &[("pbc_abs.pd", &root), ("pbcabs_half.pd", &bad_abs)],
    );
    for m in PD_MODES {
        let (pg, _) = load(&good, "pbc_abs.pd", m).expect("good loads");
        let (pb, ib) = load(&badd, "pbc_abs.pd", m).expect("bad abstraction loads in a pd mode");
        assert_eq!(pb, pg, "{:?}", m);
        assert_eq!(ib.warnings.len(), 2, "{:?}", ib.warnings);
        assert!(ib.warnings[0].contains("pbcabs_half.pd:7:1: `#X connect 1 0 7 0`"));
        assert!(ib.warnings[1]
            .contains("pbcabs_half.pd:8:1: `#X connect 0 0 1 3`: [*~] (object 1) has no inlet 3"));
    }
    match load(&badd, "pbc_abs.pd", CompatMode::Hvcc) {
        Err(LoadError::Refused(es)) => {
            assert!(es[0].to_string().contains("is malformed"), "{:?}", es)
        }
        r => panic!("hvcc mode must refuse: {:?}", r.map(|x| x.1)),
    }
    // a root connect into a missing inlet of the abstraction (it has one)
    let root2 = root.replace(
        "#X connect 0 0 1 0;\n",
        "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n",
    );
    let d2 = dir(
        "absport",
        &[("pbc_abs.pd", &root2), ("pbcabs_half.pd", &half(""))],
    );
    let (_, i2) = load(&d2, "pbc_abs.pd", CompatMode::Libpd).expect("loads");
    assert_eq!(i2.warnings.len(), 1);
    assert!(i2.warnings[0].contains("[pbcabs_half] (object 1) has no inlet 1 (it has 1)"));
    for d in [good, badd, d2] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// `[loadbang] -> [5( -> <atom box> -> [print out]`: the atom box (object 2, `kind` its record keyword) has
/// `receive` / `send` as its name fields.
fn atom_patch(kind: &str, receive: &str, send: &str) -> String {
    format!(
        "{}#X obj 10 10 loadbang;\n#X msg 10 40 5;\n#X {} 10 70 5 0 0 0 - {} {} 0;\n#X obj 10 100 print out;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        C, kind, receive, send
    )
}

const ATOM_KINDS: [&str; 3] = ["floatatom", "symbolatom", "listbox"];

/// pd modes: an atom box with a receive name has no inlet and one with a send name no outlet (Pd's `canvas_atom`
/// makes the inlet / outlet only without the name), so a connect into / out of it is a finding; with both names `-`
/// (no name) both are kept.
#[test]
fn an_atom_box_with_a_receive_or_send_name_has_no_inlet_or_outlet() {
    for kind in ATOM_KINDS {
        let b = bad(&atom_patch(kind, "pbc_r", "-"));
        assert_eq!(b.len(), 1, "{}: {:?}", kind, b);
        assert_eq!((b[0].connect.src, b[0].connect.dst), (1, 2), "{}", kind);
        assert_eq!(
            b[0].what,
            BadEnd::Inlet {
                class: kind.into(),
                have: 0
            }
        );
        let b = bad(&atom_patch(kind, "-", "pbc_s"));
        assert_eq!(b.len(), 1, "{}: {:?}", kind, b);
        assert_eq!((b[0].connect.src, b[0].connect.dst), (2, 3), "{}", kind);
        assert_eq!(
            b[0].what,
            BadEnd::Outlet {
                class: kind.into(),
                have: 0
            }
        );
        // both names: both connects are findings
        assert_eq!(
            bad(&atom_patch(kind, "pbc_r", "pbc_s")).len(),
            2,
            "{}",
            kind
        );
        // `-` is no name (`gatom_unescapit`); a float is none either; `-x` is the name `x`
        assert_eq!(bad(&atom_patch(kind, "-", "-")), vec![], "{}", kind);
        assert_eq!(bad(&atom_patch(kind, "0", "1")), vec![], "{}", kind);
        let b = bad(&atom_patch(kind, "-x", "-"));
        assert_eq!(b.len(), 1, "{}: {:?}", kind, b);
        assert!(matches!(b[0].what, BadEnd::Inlet { have: 0, .. }));
        // a `$0` name is a name; a bare `$1` is not known until load: not a finding
        assert_eq!(bad(&atom_patch(kind, "\\$0-r", "-")).len(), 1, "{}", kind);
        assert_eq!(bad(&atom_patch(kind, "\\$1", "-")), vec![], "{}", kind);
        // the one inlet / outlet an unnamed atom box has: a connect past it is a finding
        let past = format!("{}#X connect 1 0 2 1;\n", atom_patch(kind, "-", "-"));
        let b = bad(&past);
        assert_eq!(b.len(), 1, "{}: {:?}", kind, b);
        assert!(matches!(b[0].what, BadEnd::Inlet { have: 1, .. }));
    }
}

/// An atom box's record with fewer fields (Pd reads a missing name field as no name): its inlet and outlet are kept.
#[test]
fn an_atom_box_without_name_fields_keeps_its_inlet_and_outlet() {
    let s = format!(
        "{}#X msg 10 40 5;\n#X floatatom 10 70 5;\n#X obj 10 100 print out;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n",
        C
    );
    assert_eq!(bad(&s), vec![]);
}

/// The pd modes drop each such connect with one `dropped-connection` warning; hvcc mode keeps the edges and lists no
/// refusal for them (a `floatatom` / `symbolatom`; hvcc does not parse `#X listbox`).
#[test]
fn atom_box_connects_are_dropped_in_the_pd_modes_and_kept_in_hvcc_mode() {
    for kind in ATOM_KINDS {
        let rcv = atom_patch(kind, "pbc_r", "-");
        let snd = atom_patch(kind, "-", "pbc_s");
        let d = dir(
            &format!("atom_{}", kind),
            &[("pbc_rcv.pd", &rcv), ("pbc_snd.pd", &snd)],
        );
        for m in PD_MODES {
            let (p, i) = load(&d, "pbc_rcv.pd", m).expect("loads in a pd mode");
            assert_eq!(i.warnings.len(), 1, "{} {:?}: {:?}", kind, m, i.warnings);
            assert!(
                i.warnings[0].contains(&format!(
                    "pbc_rcv.pd:7:1: `#X connect 1 0 2 0`: [{}] (object 2) has no inlet 0 (it has 0); the \
                     connection is dropped",
                    kind
                )),
                "{}",
                i.warnings[0]
            );
            assert_eq!(p.edges.len(), 2, "{} {:?}", kind, m);
            let (p, i) = load(&d, "pbc_snd.pd", m).expect("loads in a pd mode");
            assert_eq!(i.warnings.len(), 1, "{} {:?}: {:?}", kind, m, i.warnings);
            assert!(
                i.warnings[0].contains(&format!(
                    "pbc_snd.pd:8:1: `#X connect 2 0 3 0`: [{}] (object 2) has no outlet 0 (it has 0)",
                    kind
                )),
                "{}",
                i.warnings[0]
            );
            assert_eq!(p.edges.len(), 2, "{} {:?}", kind, m);
        }
        if kind != "listbox" {
            for f in ["pbc_rcv.pd", "pbc_snd.pd"] {
                let (p, i) = load(&d, f, CompatMode::Hvcc).expect("loads in hvcc mode");
                assert!(
                    i.hvcc_refusals.is_empty(),
                    "{} {}: {:?}",
                    kind,
                    f,
                    i.hvcc_refusals
                );
                assert!(i.warnings.is_empty(), "{} {}: {:?}", kind, f, i.warnings);
                assert_eq!(p.edges.len(), 3, "{} {}", kind, f);
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
    // the tree as hvcc reads it gives an atom box no port counts
    let f = PdFile::parse_hvcc("t.pd", &atom_patch("floatatom", "pbc_r", "pbc_s"));
    assert_eq!(bad_connects(&f, &none), vec![]);
}
