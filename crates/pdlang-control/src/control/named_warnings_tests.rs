//! Named warnings ([`super::warn`]): every name is listed once, a warning's line is the text the `render-emit-*`
//! commands always printed, and `collect` keeps each warning once, in order, nesting.

use super::warn::{self, Warning};
use super::*;
use crate::pdparse::{parse_patch, CompatMode};
use pdlang_front::ids::NodeId;

#[test]
fn every_name_is_listed_once_and_kebab_case() {
    let mut seen = Vec::new();
    for (n, what) in warn::NAMES {
        assert!(!seen.contains(n), "{} twice", n);
        seen.push(*n);
        assert!(
            n.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{}",
            n
        );
        assert!(!what.is_empty());
        assert!(warn::is_name(n));
        // `-Wno-<name>` disables a warning: a name of its own starting `no-` would read as another's.
        assert!(!n.starts_with("no-"), "{}", n);
    }
    assert!(!warn::is_name("no-such-warning"));
}

#[test]
fn a_line_is_the_prefix_and_the_text() {
    let w = Warning::new(
        warn::UNSENT_RECEIVE,
        Some(NodeId::new(3)),
        "control: `r` (node 3): x",
    );
    assert_eq!(w.line(), "pdlang: warning: control: `r` (node 3): x");
    assert_eq!(w.to_string(), w.line());
    assert!(w.contains("node 3"));
}

#[test]
fn load_lines_are_named_by_what_they_drop() {
    // The loader names each warning where it finds it: the file's own record, at its line.
    let load = |body: &str| {
        let text = format!("#N canvas 0 0 450 300 12;\n{}", body);
        let (_, info) =
            crate::pdtree::load_patch_file_mode("p.pd", &text, CompatMode::Libpd).expect("loads");
        assert_eq!(info.warnings.len(), 1, "{:?}", info.warnings);
        info.warnings[0].clone()
    };
    let bad = load("#X obj 10 10 f;\n#X connect 0 0 9 0;\n");
    assert_eq!(bad.name, warn::DROPPED_CONNECTION);
    assert!(bad.text.starts_with("p.pd:3:1: "), "{}", bad);
    assert!(bad.line().starts_with("pdlang: warning: p.pd:3:1: "));
    let rep = load("#X obj 10 10 f;\n#X obj 10 40 f;\n#X connect 0 0 1 0;\n#X connect 0 0 1 0;\n");
    assert_eq!(rep.name, warn::REPEATED_CONNECTION);
    assert!(rep.text.starts_with("p.pd:5:1: "), "{}", rep);
    let zero = load("#X obj 10 10 f \\$0;\n");
    assert_eq!(zero.name, warn::DOLLAR_ZERO_VALUE);
    assert!(zero.text.starts_with("p.pd:2:1: `f $0` "), "{}", zero);
    let rec = load("#X bogus;\n");
    assert_eq!(rec.name, warn::UNKNOWN_RECORD);
    assert!(rec.text.starts_with("p.pd:2:1: `#X bogus` "), "{}", rec);
}

#[test]
fn collect_keeps_each_warning_once_in_order_and_nests() {
    let a = Warning::new(warn::DELAY_POOL_CAP, Some(NodeId::new(1)), "a");
    let b = Warning::new(warn::UNSENT_RECEIVE, Some(NodeId::new(2)), "b");
    let ((), got) = warn::collect(|| {
        assert!(warn::collecting());
        warn::emit(a.clone());
        let ((), inner) = warn::collect(|| warn::emit(b.clone()));
        assert_eq!(inner, vec![b.clone()]);
        warn::emit(b.clone());
        warn::emit(a.clone());
    });
    assert_eq!(got, vec![a, b]);
    assert!(!warn::collecting());
}

fn plan(text: &str, mode: CompatMode) -> ControlPlan {
    let mut p = parse_patch(text).expect("parses");
    p.compat = mode;
    ControlPlan::build(&p)
        .expect("lowers")
        .expect("has control")
}

/// A receive nothing sends to, in a patch the run-time queue does not take (a `;` remote send): `unsent-receive`.
#[test]
fn an_unsent_receive_names_its_box() {
    let text = "#N canvas 0 50 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 0 1 \\; bar 2;\n#X obj 0 0 print a;\n\
                #X obj 0 0 r foo;\n#X obj 0 0 print f;\n#X obj 0 0 r bar;\n#X obj 0 0 print b;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";
    let p = plan(text, CompatMode::Hvcc);
    assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
    assert_eq!(p.warnings[0].name, warn::UNSENT_RECEIVE);
    assert_eq!(p.warnings[0].node, Some(NodeId::new(3)));
    assert!(
        p.warnings[0].line().starts_with(
            "pdlang: warning: control: `r` (node 3): receive `foo` has no in-patch sender"
        ),
        "{}",
        p.warnings[0].line()
    );
}

/// A patch of one box `obj` (and a `loadbang -> 1 ->` feeding it when it is a send).
fn one_box(obj: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!(
        "#N canvas 0 50 450 300 12;\n#X obj 10 10 loadbang;\n#X msg 10 40 1;\n#X obj 10 70 {};\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        obj
    ))
    .expect("parses");
    p.compat = mode;
    p
}

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The pd modes drop the symbol words after a send / receive name, one `extra-arguments` warning per box naming
/// them; the box is then the plain bus every route reads (`bus_name`).
#[test]
fn extra_symbol_words_after_a_bus_name_are_dropped_with_one_warning() {
    for mode in PD_MODES {
        for (obj, words) in [
            ("s time x2", "the word `x2`"),
            ("send time x2 y", "the words `x2 y`"),
            ("r time x2", "the word `x2`"),
            ("receive time x2", "the word `x2`"),
            ("r~ time x2", "the word `x2`"),
            ("receive~ time x2", "the word `x2`"),
            ("throw~ time x2", "the word `x2`"),
            // A number after a control bus's name (hvcc's receiver priority) is a word Pd ignores too.
            ("r time 5", "the word `5`"),
            ("receive time 3 bar", "the words `3 bar`"),
            ("r time x2 2.5", "the words `x2 2.5`"),
            ("s time 2", "the word `2`"),
            ("send time -1 0", "the words `-1 0`"),
        ] {
            let p = one_box(obj, mode);
            let (q, w) = drop_extra_bus_words(&p);
            let cls = obj.split(' ').next().unwrap();
            assert_eq!(
                q.nodes[2].args,
                vec![Arg::Sym("time".into())],
                "{:?} {}",
                mode,
                obj
            );
            assert_eq!(bus_name(&q.nodes[2]).as_deref(), Ok("time"));
            assert_eq!(w.len(), 1, "{:?} {}", mode, obj);
            assert_eq!(
                (w[0].name, w[0].node),
                (warn::EXTRA_ARGUMENTS, Some(NodeId::new(2)))
            );
            assert_eq!(
                w[0].text,
                format!(
                    "control: `{}` (node 2): {} after the name `time` {} ignored (Pd's `{}` reads only its name)",
                    cls,
                    words,
                    if words.contains("words") { "are" } else { "is" },
                    cls
                ),
                "{:?} {}",
                mode,
                obj
            );
            // Everything else in the patch is as it was.
            assert_eq!(q.nodes[..2], p.nodes[..2]);
            assert_eq!(q.edges, p.edges);
        }
    }
}

/// Kept as they are, with their refusal: a host annotation beside the extra word, a numeric word after a signal
/// bus's name, a non-symbol name, `s~` / `send~` / `catch~` (Pd reads a channel count after the name); in hvcc mode a
/// word hvcc reads.
#[test]
fn an_annotation_a_channel_count_and_hvcc_mode_keep_the_box() {
    let kept = |obj: &str, mode: CompatMode| {
        let p = one_box(obj, mode);
        let (q, w) = drop_extra_bus_words(&p);
        assert_eq!(q, p, "{:?} {}", mode, obj);
        assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
        q
    };
    for mode in PD_MODES {
        for obj in [
            "r time x2 @hv_param",
            "r time 5 @hv_param",
            "s time @raw x2",
            "r time @hv_param 0 1 0.5",
            "r~ time 5",
            "throw~ time x2 5",
            "r 5 x2",
            "s~ time x2",
            "send~ time x2",
            "catch~ time x2",
            "r time",
            "s",
        ] {
            kept(obj, mode);
        }
        // An annotation beside a number stays refused.
        let q = kept("r time 5 @hv_param", mode);
        assert!(
            bus_name(&q.nodes[2])
                .unwrap_err()
                .text()
                .contains("more than one argument"),
            "{:?}",
            mode
        );
    }
    // hvcc mode: a word hvcc reads (an `@` flag, a receive's non-zero integer priority) keeps the box and its
    // refusal; the signal buses are not touched.
    for obj in [
        "r time 5",
        "r time -3",
        "r time 5 x2",
        "r time x2 @hv_param",
        "s time @raw x2",
        "s time x2 @owl A",
        "r time @hv_param 0 1 0.5",
        "r~ time x2",
        "throw~ time x2",
        "s~ time x2",
        "r time",
        "s",
    ] {
        let q = kept(obj, CompatMode::Hvcc);
        if obj.starts_with("r time 5") || obj == "r time -3" {
            assert!(bus_name(&q.nodes[2])
                .unwrap_err()
                .text()
                .contains("more than one argument"));
        }
    }
}

/// hvcc mode drops the words after a send / receive name that hvcc ignores (pd2hv's `PdSendObject` reads only an
/// `@hv_param` / `@hv_event` second word, `PdReceiveObject` also a non-zero integer priority), one
/// `extra-arguments` warning per box naming hvcc's rule; the box is then the plain bus every route reads.
#[test]
fn hvcc_mode_drops_the_bus_words_hvcc_ignores() {
    let send = "its name and a second word that is `@hv_param` or `@hv_event`";
    let recv = "its name and a second word that is `@hv_param`, `@hv_event` or a non-zero integer priority";
    for (obj, words, reads) in [
        ("s time x2", "the word `x2` after the name `time` is", send),
        ("send time 5", "the word `5` after the name `time` is", send),
        (
            "s time x2 y",
            "the words `x2 y` after the name `time` are",
            send,
        ),
        ("r time x2", "the word `x2` after the name `time` is", recv),
        (
            "r time 2.5",
            "the word `2.5` after the name `time` is",
            recv,
        ),
        (
            "receive time 0",
            "the word `0` after the name `time` is",
            recv,
        ),
        (
            "r time x2 5",
            "the words `x2 5` after the name `time` are",
            recv,
        ),
    ] {
        let p = one_box(obj, CompatMode::Hvcc);
        let (q, w) = drop_extra_bus_words(&p);
        let cls = obj.split(' ').next().unwrap();
        assert_eq!(q.nodes[2].args, vec![Arg::Sym("time".into())], "{}", obj);
        assert_eq!(bus_name(&q.nodes[2]).as_deref(), Ok("time"));
        assert_eq!(w.len(), 1, "{}", obj);
        assert_eq!(
            (w[0].name, w[0].node),
            (warn::EXTRA_ARGUMENTS, Some(NodeId::new(2)))
        );
        assert_eq!(
            w[0].text,
            format!(
                "control: `{}` (node 2): {} ignored (hvcc's `{}` reads only {})",
                cls, words, cls, reads
            ),
            "{}",
            obj
        );
        assert_eq!(q.nodes[..2], p.nodes[..2]);
        assert_eq!(q.edges, p.edges);
    }
}
