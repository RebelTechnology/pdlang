//! The load-time `loadbang` call of a C external, and the library prefix `<lib>/<class>`, in libpd / pdlang mode.
use super::super::lib_prefixed_external;
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";

/// A descriptor of ELSE's `lb` (one bang outlet, a `loadbang` method), under the class name `name` and library `lib`.
fn lb_desc(name: &str, lib: &str) -> String {
    format!(
        "class              {name}\nsetup              {name}_setup\n\
         library            {lib} 0000000  fixture.c  sha256 {sha}  licence WTFPL\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             c\n\
         outlets            c:bang\nmethods            bang anything loadbang(F) click(fffff)\nsize               88\n\
         heap_ctor          const 0\nheap_msg           0\nclocks             1\nalloc_in_perform   no\n\
         emits_from_perform no\nvariadic           none\n\
         sends              bang=0:1 anything=0:1 loadbang=0:1 click=0:1\n",
        name = name,
        lib = lib,
        sha = "0".repeat(64)
    )
}

/// Write the descriptors to a directory of their own and load them for the box names `names`.
fn load(tag: &str, descs: &[(&str, String)], names: &[&str]) {
    let d = std::env::temp_dir().join(format!("pdlang_extload_{}_{}", tag, std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    for (n, t) in descs {
        std::fs::write(d.join(format!("{}.desc", n)), t).expect("write");
    }
    ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], names).expect("loads");
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `[loadbang] -> [print a]`, `[<class>] -> [print b]`, `[loadbang] -> [print c]`.
fn three(class: &str) -> String {
    format!(
        "#X obj 10 10 loadbang;\n#X obj 10 40 print a;\n#X obj 90 10 {};\n#X obj 90 40 print b;\n\
         #X obj 170 10 loadbang;\n#X obj 170 40 print c;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
        class
    )
}

#[test]
fn an_external_with_a_loadbang_method_becomes_a_loadbang_at_its_index() {
    load("one", &[("pextlb", lb_desc("pextlb", "else"))], &["pextlb"]);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = lower_ext_loadbang(&pt(&three("pextlb"), mode));
        let at = p.node(NodeId::new(2)).expect("node 2");
        assert_eq!(
            (at.kind, at.name.as_str()),
            (NodeKind::Object, "loadbang"),
            "{:?}",
            mode
        );
        let ext = p
            .nodes
            .iter()
            .find(|n| n.name == "pextlb")
            .expect("the external");
        assert!(
            ext.index > NodeId::new(5),
            "moved to a new index: {}",
            ext.index
        );
        let msg = p
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Placeholder && n.body == ["loadbang", "0"])
            .expect("the call");
        let has = |s: usize, d: usize| {
            p.edges.iter().any(|e| {
                e.src_node == NodeId::from_untyped(s) && e.dst_node == NodeId::from_untyped(d)
            })
        };
        assert!(
            has(2, msg.index.untyped()) && has(msg.index.untyped(), ext.index.untyped()),
            "{:?}",
            p.edges
        );
        // the external's own edge moved with it
        assert!(has(ext.index.untyped(), 3));
        assert!(!has(2, 3));
        // the patch's other boxes are unchanged
        assert_eq!(
            p.node(NodeId::new(0)).map(|n| n.name.as_str()),
            Some("loadbang")
        );
        assert_eq!(
            p.node(NodeId::new(4)).map(|n| n.name.as_str()),
            Some("loadbang")
        );
    }
}

#[test]
fn hvcc_mode_and_a_patch_without_one_are_unchanged() {
    load(
        "none",
        &[("pextlb2", lb_desc("pextlb2", "else"))],
        &["pextlb2"],
    );
    let hv = pt(&three("pextlb2"), CompatMode::Hvcc);
    assert_eq!(lower_ext_loadbang(&hv), hv);
    let plain = pt(&three("print"), CompatMode::Pdlang);
    assert_eq!(lower_ext_loadbang(&plain), plain);
}

#[test]
fn a_box_with_its_library_prefix_is_the_class() {
    load(
        "pfx",
        &[("pextlbp", lb_desc("pextlbp", "else"))],
        &["else/pextlbp"],
    );
    assert!(is_lowered_external("pextlbp"));
    assert_eq!(lib_prefixed_external("else/pextlbp"), Some("pextlbp"));
    // another library's prefix, a nested path and an empty part are not
    for other in ["cyc/pextlbp", "else/x/pextlbp", "/pextlbp", "else/"] {
        assert_eq!(lib_prefixed_external(other), None, "{}", other);
    }
    // the box is renamed in the pd modes, kept in hvcc mode
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = else_knob_as_knob(&pt(&three("else/pextlbp"), mode));
        assert_eq!(
            p.node(NodeId::new(2)).map(|n| n.name.as_str()),
            Some("pextlbp"),
            "{:?}",
            mode
        );
    }
    let hv = pt(&three("else/pextlbp"), CompatMode::Hvcc);
    assert_eq!(
        else_knob_as_knob(&hv)
            .node(NodeId::new(2))
            .map(|n| n.name.as_str()),
        Some("else/pextlbp")
    );
}

/// A box `<lib>/<class>` loads the descriptor of `<class>` only when its library is `<lib>`: Pd would not find the file
/// in another library's folder.
#[test]
fn a_prefix_of_another_library_loads_nothing() {
    load(
        "other",
        &[("pextlbo", lb_desc("pextlbo", "cyclonex"))],
        &["else/pextlbo"],
    );
    assert!(ext_class("pextlbo").is_none());
    assert_eq!(lib_prefixed_external("else/pextlbo"), None);
}

/// A bare box and a prefixed box of one class in one patch: both are the external.
#[test]
fn a_bare_and_a_prefixed_box_share_the_descriptor() {
    load(
        "both",
        &[("pextlbb", lb_desc("pextlbb", "else"))],
        &["pextlbb", "else/pextlbb", "other/pextlbb"],
    );
    assert!(is_lowered_external("pextlbb"));
    assert!(crate::cyclone_classes::is_ext_path_class("pextlbb"));
    assert_eq!(lib_prefixed_external("else/pextlbb"), Some("pextlbb"));
    assert_eq!(lib_prefixed_external("other/pextlbb"), None);
}

/// A descriptor of ELSE's `closebang` (`CLASS_NOINLET`: an empty `inlets` line, a bang outlet, a `loadbang` method that
/// sends nothing), under the class name `name`.
fn cb_desc(name: &str) -> String {
    format!(
        "class              {name}\nsetup              {name}_setup\n\
         library            else 0000000  fixture.c  sha256 {sha}  licence WTFPL\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           (none)\ninlets             \n\
         outlets            c:bang\nmethods            loadbang(F)\nsize               48\n\
         heap_ctor          const 0\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
         emits_from_perform no\nvariadic           none\nsends              loadbang=none\n",
        name = name,
        sha = "0".repeat(64)
    )
}

/// The control plan of `body`, whose boxes are numbered from 2, after `[osc~ 440] -> [dac~]` (boxes 0 and 1), in
/// `mode`; or its refusal's text.
fn plan(body: &str, mode: CompatMode) -> Result<(), String> {
    let tone = "#X obj 300 10 osc~ 440;\n#X obj 300 40 dac~;\n";
    let p = pt(&format!("{}{}#X connect 0 0 1 0;\n", tone, body), mode);
    ControlPlan::build(&desugar_gui(&p))
        .map(|_| ())
        .map_err(|e| e.into_text())
}

#[test]
fn a_class_with_no_inlet_gets_its_load_time_call_and_builds() {
    load("noin", &[("pextcb", cb_desc("pextcb"))], &["pextcb"]);
    let c = ext_class("pextcb").expect("the class");
    assert!(
        c.inlets.is_empty() && c.inlet_records(&[]) == 0,
        "{:?}",
        c.inlets
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let body = "#X obj 10 10 pextcb;\n#X obj 10 40 print b;\n#X connect 0 0 1 0;\n";
        let p = lower_ext_loadbang(&pt(body, mode));
        assert_eq!(
            p.node(NodeId::new(0)).map(|n| n.name.as_str()),
            Some("loadbang")
        );
        let ext = p
            .nodes
            .iter()
            .find(|n| n.name == "pextcb")
            .expect("the external");
        let call = |e: &Edge| {
            e.dst_node == ext.index
                && e.dst_inlet == InletIdx::new(0)
                && e.src_node == NodeId::from_untyped(ext.index.untyped() + 1)
        };
        assert!(p.edges.iter().any(call), "{:?}", p.edges);
        let body = "#X obj 10 10 pextcb;\n#X obj 10 40 print b;\n#X connect 2 0 3 0;\n";
        plan(body, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

/// Pd's `canvas_connect` finds no inlet in a `CLASS_NOINLET` box: every connection into it is refused, named at the box
/// it leaves, a `[loadbang 0(` like the desugaring's own call too.
#[test]
fn a_connection_into_a_class_with_no_inlet_is_refused_by_name() {
    load("noin2", &[("pextcb2", cb_desc("pextcb2"))], &["pextcb2"]);
    let want = "a connection into inlet 0 of `pextcb2`, a C external with no inlet: vanilla Pd refuses it \
                (\"connection failed\")";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let bang = "#X obj 10 10 loadbang;\n#X obj 10 40 pextcb2;\n#X obj 10 70 print b;\n\
                    #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        let call = "#X obj 10 10 loadbang;\n#X msg 10 40 loadbang 0;\n#X obj 10 70 pextcb2;\n\
                    #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        for body in [bang, call] {
            let e = plan(body, mode).expect_err("refused");
            assert!(e.contains(want), "{:?}: {}", mode, e);
        }
    }
}

/// Pd calls a box's `loadbang` method with `LB_CLOSE` when its sub-patch or abstraction closes, never on the root
/// canvas: a class whose close-time call sends (`close_sends`, ELSE's `closebang`) builds at the root and is refused by
/// name in a sub-patch, nested or not; a class whose call sends nothing builds in a sub-patch.
#[test]
fn a_class_whose_close_call_sends_is_refused_off_the_root_canvas() {
    let close = format!(
        "format             6\n{}close_sends        loadbang=0:1\n",
        cb_desc("pextcc")
    );
    load(
        "close",
        &[("pextcc", close), ("pextcq", cb_desc("pextcq"))],
        &["pextcc", "pextcq"],
    );
    let want = "`pextcc` in a sub-patch or an abstraction: Pd calls the `loadbang` method of the C external with \
                `LB_CLOSE` when the patch closes, and pdlang builds no close-time call";
    let root = "#X obj 10 10 pextcc;\n#X obj 10 40 print b;\n#X connect 2 0 3 0;\n";
    let sub = |class: &str| {
        format!(
            "#N canvas 0 0 450 300 sub 0;\n#X obj 20 20 {};\n#X obj 20 60 print s;\n#X connect 0 0 1 0;\n\
             #X restore 200 110 pd sub;\n",
            class
        )
    };
    let nested = format!(
        "#N canvas 0 0 450 300 outer 0;\n{}#X restore 10 10 pd outer;\n",
        sub("pextcc")
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        plan(root, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        plan(&sub("pextcq"), mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        for body in [sub("pextcc"), nested.clone()] {
            let e = plan(&body, mode).expect_err("refused");
            assert!(e.contains(want), "{:?}: {}", mode, e);
        }
        // named at the box as parsed: the sub-patch's first box, not the index the desugaring moved it to
        let e = plan(&sub("pextcc"), mode).expect_err("refused");
        let at = format!("`pextcc` (node {}):", SUB_BASE);
        assert!(e.contains(&at), "{:?}: {}", mode, e);
    }
}
