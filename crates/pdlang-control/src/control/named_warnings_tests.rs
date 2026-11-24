//! Named warnings ([`super::warn`]): every name is listed once, a warning's line is the text the `render-emit-*`
//! commands always printed, and `collect` keeps each warning once, in order, nesting.

use super::warn::{self, Warning};
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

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
    }
    assert!(!warn::is_name("no-such-warning"));
}

#[test]
fn a_line_is_the_prefix_and_the_text() {
    let w = Warning::new(warn::UNSENT_RECEIVE, Some(3), "control: `r` (node 3): x");
    assert_eq!(w.line(), "pdlang: warning: control: `r` (node 3): x");
    assert_eq!(w.to_string(), w.line());
    assert!(w.contains("node 3"));
}

#[test]
fn load_lines_are_named_by_what_they_drop() {
    let bad = Warning::from_load_line(
        "pdlang: warning: p.pd:4:1: connection 0 0 9 0 names box 9, which does not exist; the connection is \
         dropped, as vanilla Pd drops it (\"connection failed\")",
    );
    assert_eq!(bad.name, warn::DROPPED_CONNECTION);
    assert!(bad.text.starts_with("p.pd:4:1: "));
    let rep = Warning::from_load_line(
        "pdlang: warning: p.pd:5:1: connection 0 0 1 0 repeats line 4; the repeat is dropped, as vanilla Pd \
         drops it (\"connection failed\")",
    );
    assert_eq!(rep.name, warn::REPEATED_CONNECTION);
}

#[test]
fn collect_keeps_each_warning_once_in_order_and_nests() {
    let a = Warning::new(warn::DELAY_POOL_CAP, Some(1), "a");
    let b = Warning::new(warn::UNSENT_RECEIVE, Some(2), "b");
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
    assert_eq!(p.warnings[0].node, Some(3));
    assert!(
        p.warnings[0].line().starts_with(
            "pdlang: warning: control: `r` (node 3): receive `foo` has no in-patch sender"
        ),
        "{}",
        p.warnings[0].line()
    );
}
