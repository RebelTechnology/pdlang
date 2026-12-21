//! ELSE's `initmess`, `sr~` and `nyquist~` lowered to vanilla boxes in libpd / pdlang mode (`extload::elseinit`).
use super::super::super::ext_q::{
    else_sr_form, else_sr_refusal, ext_boxes, initmess_msgs, ElseSr, InitAtom, InitMsg,
};
use super::elseinit::msg_body;
use super::*;
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";

/// A descriptor of ELSE's `initmess` (one `anything` outlet; `bang`, `loadbang` and `click` methods).
fn initmess_desc() -> String {
    format!(
        "class              initmess\nsetup              initmess_setup\n\
         library            else 0000000  fixture.c  sha256 {sha}  licence WTFPL\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             c\n\
         outlets            c:anything\nmethods            bang loadbang(F) click()\nsize               96\n\
         heap_ctor          const 0\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
         emits_from_perform no\nvariadic           none\nsends              bang=0:1 loadbang=0:1 click=0:1\n",
        sha = "0".repeat(64)
    )
}

fn load_initmess() {
    let d = std::env::temp_dir().join(format!("pdlang_elseinit_{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    // written beside it and renamed, so a test loading it on another thread never reads it half written
    let tmp = d.join(format!("initmess.desc.{:?}", std::thread::current().id()));
    std::fs::write(&tmp, initmess_desc()).expect("write");
    std::fs::rename(&tmp, d.join("initmess.desc")).expect("rename");
    ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["initmess"]).expect("loads");
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn f(x: f64) -> InitAtom {
    InitAtom::F(x)
}

fn s(t: &str) -> InitAtom {
    InitAtom::S(t.to_string())
}

/// The messages as `[<to>:]<sel> <atoms>` texts.
fn texts(m: &[InitMsg]) -> Vec<String> {
    m.iter()
        .map(|m| {
            let mut t = match &m.to {
                Some(r) => format!("{}:{}", r, m.sel),
                None => m.sel.clone(),
            };
            for a in &m.atoms {
                t.push(' ');
                t.push_str(&match a {
                    InitAtom::F(x) => format!("{}", x),
                    InitAtom::S(y) => y.clone(),
                });
            }
            t
        })
        .collect()
}

#[test]
fn initmess_sends_the_messages_of_its_arguments_as_its_c_splits_them() {
    let all = |_: &str| true;
    let cases: Vec<(Vec<InitAtom>, Vec<&str>)> = vec![
        (vec![], vec![]),
        (vec![f(500.0)], vec!["list 500"]),
        (vec![f(1.0), f(2.0), f(3.0)], vec!["list 1 2 3"]),
        (vec![s("foo"), f(1.0), f(2.0)], vec!["foo 1 2"]),
        // a selector alone is sent as it is (`list` of no atoms); a lone `list` before a `,` part is a bang
        (vec![s("list")], vec!["list"]),
        (vec![s("list"), s(","), f(2.0)], vec!["bang", "list 2"]),
        (vec![s("bar")], vec!["bar"]),
        (vec![s(";")], vec![]),
        (
            vec![f(1.0), s(","), f(2.0), s(","), s("foo"), f(3.0)],
            vec!["list 1", "list 2", "foo 3"],
        ),
        (
            vec![
                s(";"),
                s("rx"),
                f(7.0),
                s(","),
                f(8.0),
                s(";"),
                s("ry"),
                s("foo"),
                f(2.0),
            ],
            vec!["rx:list 7", "rx:list 8", "ry:foo 2"],
        ),
        (
            vec![
                s("go"),
                f(1.0),
                s(";"),
                s("rx"),
                f(5.0),
                f(6.0),
                s(","),
                s("bar"),
            ],
            vec!["go 1", "rx:list 5 6", "rx:bar"],
        ),
        (vec![s(","), f(4.0), f(5.0)], vec!["list 4 5"]),
    ];
    for (args, want) in cases {
        let got = initmess_msgs("initmess", &args, &all).expect("lowered");
        assert_eq!(texts(&got), want, "{:?}", args);
    }
    // a receiver nothing holds: the C sends nothing to it
    let only_ry = |n: &str| n == "ry";
    let got = initmess_msgs(
        "initmess",
        &[s(";"), s("rx"), f(7.0), s(";"), s("ry"), f(2.0)],
        &only_ry,
    )
    .expect("lowered");
    assert_eq!(texts(&got), vec!["ry:list 2"]);
}

#[test]
fn the_message_box_holds_the_outlet_parts_then_each_receivers() {
    let m = initmess_msgs(
        "initmess",
        &[s("go"), f(1.0), s(";"), s("rx"), f(0.5), s(","), s("bar")],
        &|_| true,
    )
    .expect("lowered");
    assert_eq!(
        msg_body(&m),
        vec!["go", "1", "\\;", "rx", "list", "0.5", "\\;", "rx", "bar"]
    );
    let m = initmess_msgs("initmess", &[f(1.0), s(","), f(2.0)], &|_| true).expect("lowered");
    assert_eq!(msg_body(&m), vec!["list", "1", "\\,", "list", "2"]);
}

#[test]
fn an_initmess_box_becomes_a_loadbang_at_its_index_into_its_message() {
    load_initmess();
    // [loadbang] -> [print a]; [initmess foo 1 \, 2] -> [print b]; [loadbang] -> [initmess foo 1 \, 2]
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 print a;\n#X obj 90 10 initmess foo 1 \\, 2;\n\
                #X obj 90 40 print b;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 0 0 2 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = lower_ext_loadbang(&pt(body, mode));
        let at = p.node(NodeId::new(2)).expect("node 2");
        assert_eq!((at.kind, at.name.as_str()), (NodeKind::Object, "loadbang"));
        let msg = p
            .nodes
            .iter()
            .find(|n| n.name == "msg")
            .expect("a message box");
        assert_eq!(msg.body, vec!["foo", "1", "\\,", "list", "2"]);
        let into = |d: usize| -> Vec<usize> {
            p.edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(d))
                .map(|e| e.src_node.untyped())
                .collect()
        };
        assert_eq!(
            into(msg.index.untyped()),
            vec![0, 2],
            "the bang and the load-time loadbang"
        );
        assert_eq!(into(3), vec![msg.index.untyped()]);
        assert!(ext_boxes(&p).expect("no C external left").is_empty());
    }
}

#[test]
fn an_initmess_box_is_refused_by_name_for_what_it_does_not_lower() {
    load_initmess();
    for (body, want) in [
        // a float into it: Pd posts "no method for 'float'"
        (
            "#X obj 10 10 loadbang;\n#X msg 10 40 5;\n#X obj 90 10 initmess 1;\n#X obj 90 40 print b;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            "which may send something other than a bang",
        ),
        // a `;` part to a name no receive holds
        (
            "#X obj 90 10 initmess \\; nobody 1 2;\n#X obj 90 40 print b;\n#X connect 0 0 1 0;\n",
            "which no `[r nobody]` holds",
        ),
    ] {
        let p = lower_ext_loadbang(&pt(body, CompatMode::Libpd));
        assert!(p.nodes.iter().any(|n| n.name == "initmess"), "{}", body);
        let e = ext_boxes(&p).expect_err("refused");
        assert!(e.text().contains("`initmess`") && e.text().contains(want), "{}", e);
    }
}

#[test]
fn the_unit_flags_of_sr_and_nyquist() {
    let node = |text: &str| {
        let p = pt(&format!("#X obj 10 10 {};\n", text), CompatMode::Libpd);
        p.nodes[0].clone()
    };
    let form = |text: &str| else_sr_form(&node(text));
    let sr = |nyquist, khz, period| ElseSr {
        nyquist,
        khz,
        period,
    };
    assert_eq!(form("else/sr~"), Ok(sr(false, false, false)));
    assert_eq!(form("else/sr~ -khz"), Ok(sr(false, true, false)));
    assert_eq!(form("else/sr~ -ms"), Ok(sr(false, true, true)));
    assert_eq!(form("else/sr~ -sec"), Ok(sr(false, false, true)));
    assert_eq!(form("else/sr~ -khz -sec"), Ok(sr(false, true, true)));
    assert_eq!(form("else/nyquist~ -khz"), Ok(sr(true, true, false)));
    assert_eq!(
        form("else/nyquist~ -khz -sec -khz"),
        Ok(sr(true, true, true))
    );
    for (text, want) in [
        ("else/sr~ 1", "improper args"),
        ("else/sr~ -khz -ms -sec", "improper args"),
        ("else/nyquist~ 2", "improper args"),
        ("else/sr~ rate", "names a `[value]`"),
    ] {
        let e = form(text).expect_err(text);
        assert!(e.text().contains(want), "{}: {}", text, e);
    }
}

/// The class names of `p`'s object boxes.
fn names(p: &Patch) -> Vec<String> {
    p.nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object)
        .map(|n| format!("{} {:?}", n.name, n.args))
        .collect()
}

#[test]
fn sr_becomes_an_init_bang_into_the_sample_rate_and_its_arithmetic() {
    for (text, chain) in [
        ("else/sr~", vec![]),
        ("else/sr~ -khz", vec!["/ [Num(1000.0)]"]),
        (
            "else/sr~ -ms",
            vec!["/ [Num(1000.0)]", "swap [Num(1.0)]", "/ []"],
        ),
        (
            "else/nyquist~ -sec",
            vec!["* [Num(0.5)]", "swap [Num(1.0)]", "/ []"],
        ),
    ] {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let body = format!(
                "#X obj 10 10 {};\n#X obj 10 40 print a;\n#X connect 0 0 1 0;\n",
                text
            );
            let p = lower_ext_loadbang(&pt(&body, mode));
            let got = names(&p);
            assert!(
                !got.iter()
                    .any(|n| n.contains("sr~") || n.contains("nyquist~")),
                "{:?}",
                got
            );
            let mut want = vec![
                "print [Sym(\"a\")]".to_string(),
                "@pd samplerate [Num(1.0)]".to_string(),
            ];
            want.extend(chain.iter().map(|c| c.to_string()));
            want.push("t [Sym(\"b\")]".to_string());
            want.push("loadbang []".to_string());
            assert_eq!(got, want, "{}", text);
            // the init loadbang is in the init canvas (`hvinit::INIT_CANVAS_PARENT`)
            let lb = p.nodes.iter().find(|n| n.name == "loadbang").expect("lb");
            let c = lb.index.untyped() / crate::pdparse::SUB_BASE;
            assert_eq!(
                p.pd_canvases.get(&c).map(|pc| pc.parent),
                Some(super::super::super::hvinit::INIT_CANVAS_PARENT)
            );
            // the print hangs off the last box of the chain
            let last = p
                .edges
                .iter()
                .find(|e| e.dst_node == NodeId::new(1))
                .expect("into print");
            let src = p.node(last.src_node).expect("src");
            let want_last = chain
                .last()
                .map(|c| c.split(' ').next().unwrap_or(""))
                .unwrap_or("@pd");
            assert!(src.name.starts_with(want_last), "{} {}", text, src.name);
        }
    }
}

#[test]
fn the_boxes_replacing_sr_and_initmess_are_in_its_canvas_not_a_resampled_one_after_it() {
    load_initmess();
    // a root box, then a sub-patch that up-samples: the root's `[samplerate~]` still reads the host rate
    let sub =
        "#N canvas 0 0 300 200 up 0;\n#X obj 10 10 block~ 64 1 2;\n#X restore 10 100 pd up;\n";
    for (root, class) in [
        ("#X obj 10 10 else/sr~ -khz;\n", "@pd samplerate"),
        ("#X obj 10 10 initmess foo 1;\n", "msg"),
    ] {
        let body = format!(
            "{}#X obj 10 40 print a;\n{}#X connect 0 0 1 0;\n",
            root, sub
        );
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let p = lower_ext_loadbang(&pt(&body, mode));
            let n = p
                .nodes
                .iter()
                .find(|n| n.name == class)
                .unwrap_or_else(|| panic!("{}: {:?}", class, names(&p)));
            assert_eq!(
                n.index.untyped() / crate::pdparse::SUB_BASE,
                0,
                "{} {:?}",
                class,
                n
            );
            if class == "@pd samplerate" {
                assert_eq!(
                    n.args,
                    vec![Arg::Num(1.0)],
                    "the host rate, not the sub-patch's"
                );
            }
        }
    }
}

#[test]
fn sr_is_refused_by_name_for_what_it_does_not_lower() {
    for (body, want) in [
        (
            "#X msg 10 10 khz;\n#X obj 10 40 else/sr~;\n#X obj 10 70 print a;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n",
            "which may send something other than a bang",
        ),
        (
            "#X obj 10 10 block~ 64 1 2;\n#X obj 10 40 else/sr~;\n#X obj 10 70 print a;\n#X connect 1 0 2 0;\n",
            "resamples it",
        ),
        (
            "#X obj 10 40 else/sr~ -khz name;\n#X obj 10 70 print a;\n#X connect 0 0 1 0;\n",
            "names a `[value]`",
        ),
    ] {
        let p = pt(body, CompatMode::Libpd);
        let n = p
            .nodes
            .iter()
            .find(|n| n.name == "else/sr~")
            .expect("sr~")
            .clone();
        assert!(else_sr_refusal(&p, &n).is_some_and(|e| e.contains(want)), "{}", body);
        let low = lower_ext_loadbang(&p);
        assert!(low.nodes.iter().any(|m| m.name == "else/sr~"), "kept: {}", body);
        let e = ext_boxes(&low).expect_err("refused");
        assert!(e.text().contains("`else/sr~`") && e.text().contains(want), "{}", e);
    }
}

#[test]
fn hvcc_mode_keeps_the_boxes() {
    for body in [
        "#X obj 10 40 else/sr~;\n#X obj 10 70 print a;\n#X connect 0 0 1 0;\n",
        "#X obj 10 10 loadbang;\n#X obj 10 40 else/message 1;\n#X obj 10 70 print a;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n",
        "#X obj 10 40 else/click;\n#X obj 10 70 print a;\n#X connect 0 0 1 0;\n",
    ] {
        let p = pt(body, CompatMode::Hvcc);
        let low = lower_ext_loadbang(&p);
        assert_eq!(low.nodes, p.nodes, "{}", body);
        assert_eq!(low.edges, p.edges, "{}", body);
    }
}

/// The box at node `i` of `p`.
fn at(p: &Patch, i: usize) -> &Node {
    p.nodes
        .iter()
        .find(|n| n.index == NodeId::from_untyped(i))
        .expect("node")
}

#[test]
fn a_message_box_of_else_becomes_a_message_box_of_its_parts_at_its_index() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let body = "#X obj 10 10 loadbang;\n#X obj 10 40 else/message go 1 \\, 2 \\; rx bar 5;\n\
                    #X obj 10 70 print a;\n#X obj 10 100 r rx;\n#X obj 10 130 print b;\n#X obj 90 10 bng;\n\
                    #X connect 0 0 1 0;\n#X connect 5 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
        let low = lower_ext_loadbang(&pt(body, mode));
        let m = at(&low, 1);
        assert_eq!((m.kind, m.name.as_str()), (NodeKind::Placeholder, "msg"));
        // the outlet parts stay; the `;` part has gone to a box of its own (below)
        assert_eq!(m.body, vec!["go", "1", "\\,", "list", "2"]);
        let s = low
            .nodes
            .iter()
            .find(|n| n.name == "s" && n.args == vec![Arg::Sym("rx".to_string())])
            .expect("[s rx]");
        // the `;` part's own box, fed as the message box is, into `[s rx]`
        let part = low
            .nodes
            .iter()
            .find(|n| n.name == "msg" && n.body == ["bar", "5"])
            .expect("the `;` part's box");
        assert!(low
            .edges
            .iter()
            .any(|e| e.src_node == part.index && e.dst_node == s.index));
        assert!(low
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(0) && e.dst_node == part.index));
        for (a, b) in [(0, 1), (5, 1), (1, 2)] {
            assert!(
                low.edges
                    .iter()
                    .any(|e| e.src_node == NodeId::from_untyped(a)
                        && e.dst_node == NodeId::from_untyped(b)),
                "{}->{}",
                a,
                b
            );
        }
        assert!(ext_boxes(&low).is_ok());
        // no arguments: a bang; the bare name is ELSE's only with an ELSE descriptor loaded
        let low = lower_ext_loadbang(&pt(
            "#X obj 10 10 loadbang;\n#X obj 10 40 else/message;\n#X obj 10 70 print a;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n",
            mode,
        ));
        assert_eq!(at(&low, 1).body, vec!["bang"]);
    }
}

#[test]
fn a_message_box_of_else_is_refused_by_name_for_what_it_does_not_lower() {
    for (body, want) in [
        (
            "#X obj 10 10 loadbang;\n#X obj 10 40 else/message 1;\n#X obj 10 70 print a;\n#X msg 90 10 7;\n\
             #X connect 0 0 1 0;\n#X connect 3 0 1 1;\n#X connect 1 0 2 0;\n",
            "right inlet of ELSE's `message` from `msg` (node 3)",
        ),
        (
            "#X msg 10 10 foo;\n#X obj 10 40 else/message 1;\n#X obj 10 70 print a;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n",
            "a message into ELSE's `message` from `msg` (node 0), which may send something other than a bang: \
             its other methods (`click` and `anything`)",
        ),
        (
            "#X obj 10 10 loadbang;\n#X obj 10 40 else/message \\; nobody 1;\n#X connect 0 0 1 0;\n",
            "a `;` part of ELSE's `message` arguments to `nobody`",
        ),
        (
            "#X obj 10 10 loadbang;\n#X obj 10 40 else/message a\\$1;\n#X obj 10 70 print a;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            "of ELSE's `message` holds a `$`",
        ),
    ] {
        let p = pt(body, CompatMode::Libpd);
        let low = lower_ext_loadbang(&p);
        assert!(low.nodes.iter().any(|m| m.name == "else/message"), "kept: {}", body);
        let e = ext_boxes(&low).expect_err("refused");
        assert!(e.text().contains("`else/message`") && e.text().contains(want), "{}", e);
    }
}

#[test]
fn a_click_box_of_else_is_dropped_with_its_connections_and_a_never_fires_warning() {
    let body = "#X obj 10 40 else/click;\n#X obj 10 70 print c;\n#X obj 90 40 loadbang;\n#X obj 90 70 print lb;\n\
                #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pt(body, mode);
        let (low, w) = crate::control::warn::collect(|| lower_ext_loadbang(&p));
        let c = at(&low, 0);
        assert_eq!((c.kind, c.name.as_str()), (NodeKind::Placeholder, "text"));
        assert!(!low
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(0) || e.dst_node == NodeId::new(0)));
        assert!(low
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::new(2) && e.dst_node == NodeId::new(3)));
        assert_eq!(w.len(), 1, "{:?}", w);
        assert_eq!(w[0].name, crate::control::warn::NEVER_FIRES);
        assert_eq!(w[0].node, Some(NodeId::new(0)));
        assert!(
            w[0].text.contains("`else/click`") && w[0].text.contains("its 1 connection dropped"),
            "{}",
            w[0].text
        );
        assert!(ext_boxes(&low).is_ok());
    }
    // a send to a canvas name, where `click` bangs the canvas's click boxes: kept and refused by name
    let body = "#X obj 10 40 else/click;\n#X obj 10 70 print c;\n#X msg 90 10 click;\n#X obj 90 40 s pd-l.pd;\n\
                #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    let p = pt(body, CompatMode::Libpd);
    let low = lower_ext_loadbang(&p);
    assert!(low.nodes.iter().any(|m| m.name == "else/click"));
    let e = ext_boxes(&low).expect_err("refused");
    assert!(
        e.text().contains("`else/click`") && e.text().contains("canvas name `pd-l.pd`"),
        "{}",
        e
    );
}
