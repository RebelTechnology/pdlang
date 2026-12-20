//! `clone`'s expansion in the pd modes ([`super`]): the reading of its arguments, the refusals with their code and
//! text, the router, and the loaded patch (the renders against libpd are the compliance suite's p369 rows,
//! tests/cases/clone.mk).

use super::*;
use crate::pdparse::{Arg, CompatMode, Patch};
use crate::pdtree::{load_patch_file_mode, LoadError, LoadInfo};

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// Port kinds for [`router`]: no port, one and two control ports.
const C0: &[bool] = &[];
const C1: &[bool] = &[false];
const C2: &[bool] = &[false, false];

fn atoms(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

fn spec(s: &str) -> Spec {
    match read(&atoms(s)) {
        Ok(Read::Spec(x)) => x,
        r => panic!("{s}: {r:?}"),
    }
}

fn refusal(s: &str) -> Refusal {
    match read(&atoms(s)) {
        Err(e) => e,
        r => panic!("{s}: expected a refusal, got {r:?}"),
    }
}

#[test]
fn the_arguments_are_read_as_clone_new_reads_them() {
    assert_eq!(read(&[]), Ok(Read::Empty));
    let s = spec("abs 3 7 x");
    assert_eq!(
        (
            s.start,
            s.suppress,
            s.name.as_str(),
            s.n,
            &s.args,
            s.args_at
        ),
        (0, false, "abs", 3, &atoms("7 x"), 2)
    );
    assert_eq!(s.instance_args(2), atoms("2 7 x"));
    // the count before the name
    let s = spec("3 abs 7");
    assert_eq!((s.name.as_str(), s.n, &s.args), ("abs", 3, &atoms("7")));
    // `-s` and `-x`, in any order
    let s = spec("-x -s 5 abs 2 9");
    assert_eq!((s.start, s.suppress, s.n, s.args_at), (5, true, 2, 5));
    assert_eq!(s.instance_args(1), atoms("9"));
    let s = spec("-s 5 abs 2");
    assert_eq!(s.instance_args(1), atoms("6"));
}

#[test]
fn each_form_the_expansion_does_not_build_is_refused_with_its_code() {
    for f in ["-d", "-di", "-do"] {
        assert_eq!(
            refusal(&format!("{f} abs 2")),
            (
                Code::ClassNotLowered,
                format!("clone: the flag `{f}` (multichannel signals) is not lowered by pdlang")
            )
        );
    }
    for (args, why) in [
        ("-q abs 2", "`-q` is not a flag of `clone`"),
        ("-s abs 2", "`-s` is not followed by a number"),
        ("abs", "no abstraction name and number of instances"),
        ("2 3", "no abstraction name"),
    ] {
        assert_eq!(
            refusal(args),
            (
                Code::BadArgument,
                format!(
                    "clone: {why}: vanilla Pd posts \"usage: clone [flags] <name> <number> [arguments]\" and \
                     creates no box"
                )
            ),
            "{args}"
        );
    }
    for (args, count) in [
        ("abs 0", "0"),
        ("abs 2.5", "2.5"),
        ("abs -2", "-2"),
        ("foo bar", "foo"),
    ] {
        assert_eq!(
            refusal(args),
            (
                Code::BadArgument,
                format!(
                    "clone: the number of instances must be an integer of 1 or more, written in the patch \
                     (`{count}` here)"
                )
            ),
            "{args}"
        );
    }
    for start in ["1.5", "-1", "16777217"] {
        assert_eq!(
            refusal(&format!("-s {start} abs 2")),
            (
                Code::BadArgument,
                format!(
                    "clone: the first instance number (`-s {start}`) must be an integer from 0 to 16777216, \
                     written in the patch"
                )
            )
        );
    }
    assert_eq!(refusal("-s 16777216 abs 2").0, Code::BadArgument);
    assert!(read(&atoms("-s 16777215 abs 2")).is_ok());
}

/// A router whose two paths drop or pass.
const KEEP: Paths = Paths {
    all: After::Drop,
    this: After::Drop,
};
const NONE: Paths = Paths {
    all: After::Pass,
    this: After::Pass,
};

fn paths(all: After, this: After) -> Paths {
    Paths { all, this }
}

#[test]
fn a_message_of_a_method_not_built_is_refused_by_name() {
    let m = |s: &str| vec![atoms(s)];
    let message_refusal = |m: &[Vec<String>]| message_refusal(m, KEEP);
    for (msg, why) in [
        (
            "resize 4",
            ": the number of instances is fixed when the patch is loaded",
        ),
        ("fwd all 9", ""),
    ] {
        let first = msg.split(' ').next().unwrap();
        assert_eq!(
            message_refusal(&m(msg)),
            Some((
                Code::ClassNotLowered,
                format!("clone: a message `{first}` to a clone is not lowered by pdlang{why}")
            )),
            "{msg}"
        );
    }
    // the phase's methods are built; while the router keeps its `[route bang]`s, those it cannot tell from a bare
    // `all`, `next` or `this`, and a `set` of a symbol, are refused
    for (msg, text) in [
        (
            "all bang",
            "clone: a message `all bang` to a clone is not lowered by pdlang: the expansion cannot tell it from a \
             bare `all`, which vanilla Pd drops",
        ),
        (
            "all bang 5",
            "clone: a message `all bang` to a clone is not lowered by pdlang: the expansion cannot tell it from a \
             bare `all`, which vanilla Pd drops",
        ),
        (
            "all list",
            "clone: a message `all list` to a clone is not lowered by pdlang: the expansion cannot tell it from a \
             bare `all`, which vanilla Pd drops",
        ),
        (
            "next bang",
            "clone: a message `next bang` to a clone is not lowered by pdlang: the expansion cannot tell it from a \
             bare `next`, for which vanilla Pd sends nothing",
        ),
        (
            "this bang 2",
            "clone: a message `this bang` to a clone is not lowered by pdlang: the expansion cannot tell it from a \
             bare `this`, for which vanilla Pd sends nothing",
        ),
        (
            "this list",
            "clone: a message `this list` to a clone is not lowered by pdlang: the expansion cannot tell it from a \
             bare `this`, for which vanilla Pd sends nothing",
        ),
        (
            "set foo",
            "clone: a message `set` with a symbol argument to a clone is not lowered by pdlang: vanilla Pd posts \
             \"Bad arguments for message 'set' to object 'clone-inlet'\" and keeps the phase",
        ),
        (
            "set",
            "clone: a message `set` with no argument to a clone is not lowered by pdlang: vanilla Pd posts \
             \"Bad arguments for message 'set' to object 'clone-inlet'\" and keeps the phase",
        ),
    ] {
        assert_eq!(
            message_refusal(&m(msg)),
            Some((Code::ClassNotLowered, text.to_string())),
            "{msg}"
        );
    }
    for msg in [
        "all 4",
        "all",
        "all list 4",
        "1 5",
        "vis 0 1",
        "x 1",
        "bang",
        "next 1",
        "next",
        "this 3",
        "this foo 2",
        "this list 3",
        "next symbol hi",
        "set 5",
        "set -0.5",
        "set $1",
    ] {
        assert_eq!(message_refusal(&m(msg)), None, "{msg}");
    }
    // any message of the box
    assert!(message_refusal(&[atoms("1 5"), atoms("resize 2")]).is_some());
    // the phase is built for a box that sends one of its methods
    assert!(sends_phase(&[atoms("1 5"), atoms("set 2")]));
    assert!(sends_phase(&m("next")));
    assert!(!sends_phase(&[atoms("all 4"), atoms("1 this")]));
}

#[test]
fn the_bang_led_forms_are_lowered_when_no_source_sends_the_bare_method() {
    // with no `[route bang]` the router passes them on as Pd sends them; the other refusals stay
    for msg in [
        "all bang",
        "all bang 5",
        "all list",
        "next bang",
        "next bang 5",
        "this bang 3",
        "next list",
        "this list",
        "all list 4",
        "this list 3",
    ] {
        assert_eq!(message_refusal(&[atoms(msg)], NONE), None, "{msg}");
    }
    for msg in ["resize 2", "fwd 0 1", "set", "set foo"] {
        assert!(message_refusal(&[atoms(msg)], NONE).is_some(), "{msg}");
    }
    // a bare `list` beside a `bang` with arguments after the same method: both lowered
    assert_eq!(
        message_refusal(&[atoms("all bang 5"), atoms("all list")], NONE),
        None
    );
    assert_eq!(
        message_refusal(&[atoms("this bang 1"), atoms("next list")], NONE),
        None
    );
    // each path on its own: `all`'s forms by `all`'s, the phase's by the phase's
    let all_only = paths(After::Drop, After::Pass);
    assert!(message_refusal(&[atoms("all list")], all_only).is_some());
    assert_eq!(message_refusal(&[atoms("next bang")], all_only), None);
    let this_only = paths(After::Pass, After::Drop);
    assert_eq!(message_refusal(&[atoms("all bang")], this_only), None);
    assert!(message_refusal(&[atoms("this list")], this_only).is_some());
}

#[test]
fn a_path_drops_for_a_bare_method_or_a_run_time_source_and_else_passes() {
    let of = |boxes: &[&[&str]], run_time: bool| {
        let b: Vec<Vec<Vec<String>>> = boxes
            .iter()
            .map(|ms| ms.iter().map(|s| atoms(s)).collect())
            .collect();
        Paths::of(b.iter().map(Vec::as_slice), run_time)
    };
    assert_eq!(
        of(&[&["all bang", "next bang"], &["this list", "1 2"]], false),
        NONE
    );
    assert_eq!(of(&[&["all bang"]], true), KEEP);
    assert_eq!(
        of(&[&["all list"], &["all"]], false),
        paths(After::Drop, After::Pass)
    );
    for bare in ["next", "this"] {
        assert_eq!(
            of(&[&["all bang"], &[bare]], false),
            paths(After::Pass, After::Drop),
            "{bare}"
        );
    }
    // a bang with arguments passes, as every box takes it as a bang; a bare method still drops
    assert_eq!(of(&[&["all bang 5"], &["this bang 3"]], false), NONE);
    assert_eq!(of(&[&["next bang 1 2", "all 3"]], false), NONE);
    assert_eq!(
        of(&[&["all bang 5", "all"]], false),
        paths(After::Drop, After::Pass)
    );
    assert_eq!(of(&[&["all bang 5"]], true), KEEP);
    // a one-atom message holding a `$` may be any method
    assert_eq!(of(&[&["$1"]], false), KEEP);
    assert_eq!(of(&[&["$1 bang"], &["all $1"]], false), NONE);
    assert_eq!(of(&[&["all $1 5"]], false), NONE);
    assert_eq!(of(&[&["$1 bang 5"]], false), NONE);
    assert_eq!(of(&[], false), NONE);
}

#[test]
fn ports_are_ranked_by_x_equal_x_in_reverse_file_order() {
    let (ins, outs) = port_kinds(&[
        ("inlet", 100.0),
        ("inlet~", 10.0),
        ("outlet", 50.0),
        ("inlet", 10.0),
    ]);
    // the two at x 10: the later one (a control inlet) first
    assert_eq!(ins, vec![false, true, false]);
    assert_eq!(outs, vec![false]);
}

#[test]
fn the_router_has_one_inlet_and_its_boxes_per_inlet_and_one_prepend_per_outlet_and_instance() {
    let r = router(C1, C1, 2, 5, None, KEEP);
    assert_eq!(r.head, vec!["#X obj 10 10 inlet".to_string()]);
    let objs: Vec<&str> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X obj"))
        .map(|t| t.splitn(5, ' ').nth(4).unwrap())
        .collect();
    assert_eq!(
        objs,
        vec![
            "route all",
            "route bang",
            "t a a",
            "route 5 6",
            "list prepend 5",
            "list prepend 6",
            "outlet"
        ]
    );
    // boxes: 0 inlet, 1-2 the instances, 3 route all, 4 route bang, 5 t, 6 route 5 6, 7-8 list prepend, 9 outlet;
    // instance 0 on the trigger's right outlet
    let wires = [
        "#X connect 0 0 3 0",
        "#X connect 3 0 4 0",
        "#X connect 4 1 5 0",
        "#X connect 3 1 6 0",
        "#X connect 5 1 1 0",
        "#X connect 6 0 1 0",
        "#X connect 5 0 2 0",
        "#X connect 6 1 2 0",
        "#X connect 1 0 7 0",
        "#X connect 7 0 9 0",
        "#X connect 2 0 8 0",
        "#X connect 8 0 9 0",
    ];
    let got: Vec<&str> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X connect"))
        .map(|t| t.as_str())
        .collect();
    assert_eq!(got, wires);
    // an abstraction with no inlet: one inlet wired to nothing
    let r = router(C0, C0, 3, 0, None, KEEP);
    assert_eq!(r.head.len(), 1);
    assert!(r.tail.is_empty(), "{:?}", r.tail);
    // nor does the phase reach one: Pd's `next` only moves a phase no message can read
    assert!(router(C0, C0, 3, 0, Some(2), KEEP).tail.is_empty());
}

#[test]
fn the_phase_is_one_cell_and_a_spigot_per_instance_and_inlet_after_the_other_boxes() {
    let plain = router(C1, C1, 2, 5, None, KEEP);
    let r = router(C1, C1, 2, 5, Some(1), KEEP);
    assert_eq!(r.head, plain.head);
    let objs = |r: &Router| -> Vec<String> {
        r.tail
            .iter()
            .filter(|t| t.starts_with("#X obj"))
            .map(|t| t.splitn(5, ' ').nth(4).unwrap().to_string())
            .collect()
    };
    let (o, p) = (objs(&r), objs(&plain));
    // the other boxes keep their numbers: the phase's follow them
    assert_eq!(o[..p.len()], p[..]);
    assert_eq!(
        o[p.len()..],
        [
            "f 1",
            "+ 1",
            "mod 2",
            "t f f",
            "t f",
            "i",
            "moses 0",
            "moses 2",
            "* 0",
            "f 1",
            "f -1",
            "== 0",
            "== 1",
            "route next this set",
            "t a b",
            "route bang",
            "t a b",
            "spigot",
            "spigot",
            "t a b",
            "t a b"
        ]
    );
    // boxes: 0 inlet, 1-2 the instances, 3 route all, 6 route 5 6; 10 f, 11 + 1, 12 mod, 13 t f f, 14 t f, 15 i,
    // 16-17 moses, 18 * 0, 19 the phase `this` reads, 20 f -1, 21-22 ==, 23 route next this set, 24 t a b,
    // 25 route bang, 26 t a b, 27-28 the spigots, 29-30 a t a b after each
    let wires: Vec<&str> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X connect"))
        .map(|t| t.as_str())
        .collect();
    for w in [
        // the inlet into `[route next this set]`, its reject into `[route all]`
        "#X connect 0 0 23 0",
        "#X connect 23 3 3 0",
        // `next`: the step first (the trigger's right outlet), then as `this`
        "#X connect 23 0 24 0",
        "#X connect 24 1 10 0",
        "#X connect 24 0 25 0",
        "#X connect 23 1 25 0",
        // the step, stored in both cells
        "#X connect 10 0 11 0",
        "#X connect 11 0 12 0",
        "#X connect 12 0 13 0",
        "#X connect 13 1 10 1",
        "#X connect 13 0 19 1",
        // `set`: out of range is 0
        "#X connect 23 2 14 0",
        "#X connect 14 0 15 0",
        "#X connect 15 0 16 0",
        "#X connect 16 0 18 0",
        "#X connect 16 1 17 0",
        "#X connect 17 0 13 0",
        "#X connect 17 1 18 0",
        "#X connect 18 0 13 0",
        // the phase read and `[f -1]` set the spigots through `[== j]`
        "#X connect 19 0 21 0",
        "#X connect 20 0 21 0",
        "#X connect 19 0 22 0",
        "#X connect 20 0 22 0",
        // `this`: the phase read first (the trigger's right outlet), then the message into the spigots
        "#X connect 25 1 26 0",
        "#X connect 26 1 19 0",
        "#X connect 26 0 27 0",
        "#X connect 26 0 28 0",
        // spigot j: opened by `[== j]`, then all closed before the message reaches instance j
        "#X connect 21 0 27 1",
        "#X connect 27 0 29 0",
        "#X connect 29 1 20 0",
        "#X connect 29 0 1 0",
        "#X connect 22 0 28 1",
        "#X connect 28 0 30 0",
        "#X connect 30 1 20 0",
        "#X connect 30 0 2 0",
    ] {
        assert!(wires.contains(&w), "{w}: {wires:?}");
    }
    // the inlet no longer feeds `[route all]` directly; the other wires are the plain router's
    assert!(!wires.contains(&"#X connect 0 0 3 0"));
    assert_eq!(wires.len(), plain.tail.len() - p.len() + 34);
}

#[test]
fn without_its_route_bangs_the_router_feeds_the_triggers_straight() {
    let r = router(C1, C1, 2, 5, Some(1), NONE);
    let objs: Vec<&str> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X obj"))
        .map(|t| t.splitn(5, ' ').nth(4).unwrap())
        .collect();
    assert_eq!(
        objs,
        [
            "route all",
            "t a a",
            "route 5 6",
            "list prepend 5",
            "list prepend 6",
            "outlet",
            "f 1",
            "+ 1",
            "mod 2",
            "t f f",
            "t f",
            "i",
            "moses 0",
            "moses 2",
            "* 0",
            "f 1",
            "f -1",
            "== 0",
            "== 1",
            "route next this set",
            "t a b",
            "t a b",
            "spigot",
            "spigot",
            "t a b",
            "t a b"
        ]
    );
    // boxes: 0 inlet, 1-2 the instances, 3 route all, 4 t a a, 5 route 5 6, 6-7 list prepend, 8 outlet; 9 f, ...,
    // 18 the phase `this` reads, 19 f -1, 20-21 ==, 22 route next this set, 23 the step's t a b, 24 the t a b that
    // reads the phase, 25-26 the spigots, 27-28 a t a b after each
    let wires: Vec<&str> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X connect"))
        .map(|t| t.as_str())
        .collect();
    for w in [
        "#X connect 0 0 22 0",
        "#X connect 22 3 3 0",
        // `all`: `[route all]` straight into the trigger, the numbers on its reject outlet
        "#X connect 3 0 4 0",
        "#X connect 3 1 5 0",
        "#X connect 4 1 1 0",
        "#X connect 4 0 2 0",
        // `next`: the step, then as `this`; `this` straight into the trigger that reads the phase
        "#X connect 22 0 23 0",
        "#X connect 23 1 9 0",
        "#X connect 23 0 24 0",
        "#X connect 22 1 24 0",
        "#X connect 24 1 18 0",
        "#X connect 24 0 25 0",
        "#X connect 24 0 26 0",
        "#X connect 25 0 27 0",
        "#X connect 27 0 1 0",
        "#X connect 26 0 28 0",
        "#X connect 28 0 2 0",
    ] {
        assert!(wires.contains(&w), "{w}: {wires:?}");
    }
    // two boxes and two wires fewer than with both `[route bang]`s
    let kept = router(C1, C1, 2, 5, Some(1), KEEP);
    assert_eq!(kept.tail.len(), r.tail.len() + 4);
    // each path on its own
    let all_only = router(C1, C1, 2, 5, Some(1), paths(After::Drop, After::Pass));
    let bangs = |r: &Router| r.tail.iter().filter(|t| t.ends_with(" route bang")).count();
    assert_eq!(bangs(&all_only), 1);
    assert!(all_only
        .tail
        .contains(&"#X obj 10 70 route bang".to_string()));
    let this_only = router(C2, C0, 2, 0, Some(1), paths(After::Pass, After::Drop));
    assert_eq!(bangs(&this_only), 2, "one per inlet");
    assert!(this_only
        .tail
        .iter()
        .all(|t| t != "#X obj 10 70 route bang"));
}

#[test]
fn a_bang_with_arguments_adds_no_box_to_the_router() {
    let of = |ms: &[&str]| {
        let b: Vec<Vec<String>> = ms.iter().map(|s| atoms(s)).collect();
        Paths::of([b.as_slice()], false)
    };
    let r = router(
        C1,
        C1,
        2,
        5,
        Some(1),
        of(&["all bang 5", "this bang 3", "next list"]),
    );
    assert_eq!(r.tail, router(C1, C1, 2, 5, Some(1), NONE).tail);
    assert!(r
        .tail
        .iter()
        .all(|t| !t.ends_with(" route bang") && !t.ends_with(" t b")));
}

/// The wires of a router's tail as (from, outlet, to, inlet).
fn connects(r: &Router) -> Vec<(usize, usize, usize, usize)> {
    r.tail
        .iter()
        .filter_map(|t| t.strip_prefix("#X connect "))
        .map(|t| {
            let v: Vec<usize> = t.split(' ').map(|a| a.parse().unwrap()).collect();
            (v[0], v[1], v[2], v[3])
        })
        .collect()
}

/// The router's boxes after the head and the instances, as `class args`.
fn tail_objs(r: &Router) -> Vec<String> {
    r.tail
        .iter()
        .filter(|t| t.starts_with("#X obj"))
        .map(|t| t.splitn(5, ' ').nth(4).unwrap().to_string())
        .collect()
}

#[test]
fn a_signal_inlet_is_an_inlet_tilde_into_every_instance() {
    for n in 1..=3 {
        let r = router(&[true], C0, n, 0, Some(n as i64 - 1), KEEP);
        assert_eq!(r.head, vec!["#X obj 10 10 inlet~".to_string()], "n {n}");
        // no control box, and no phase with no control inlet
        assert!(tail_objs(&r).is_empty(), "n {n}: {:?}", r.tail);
        let want: Vec<_> = (0..n).map(|j| (0, 0, 1 + j, 0)).collect();
        assert_eq!(connects(&r), want, "n {n}");
    }
}

#[test]
fn a_signal_outlet_sums_the_instances_in_instance_order() {
    // n 1: instance 0 straight into the `outlet~`; boxes 0 the inlet, 1 the instance, 2 the outlet~
    let r = router(C0, &[true], 1, 0, None, KEEP);
    assert_eq!(tail_objs(&r), ["outlet~"]);
    assert_eq!(connects(&r), [(1, 0, 2, 0)]);
    // n 2: 0 inlet, 1-2 instances, 3 +~, 4 outlet~
    let r = router(C0, &[true], 2, 0, None, KEEP);
    assert_eq!(tail_objs(&r), ["+~", "outlet~"]);
    assert_eq!(connects(&r), [(1, 0, 3, 0), (2, 0, 3, 1), (3, 0, 4, 0)]);
    // n 3: ((x0 + x1) + x2), as `clone_dsp` adds: 1-3 instances, 4-5 +~, 6 outlet~
    let r = router(C0, &[true], 3, 0, None, KEEP);
    assert_eq!(tail_objs(&r), ["+~", "+~", "outlet~"]);
    assert_eq!(
        connects(&r),
        [
            (1, 0, 4, 0),
            (2, 0, 4, 1),
            (4, 0, 5, 0),
            (3, 0, 5, 1),
            (5, 0, 6, 0)
        ]
    );
}

#[test]
fn a_mixed_abstraction_routes_only_its_control_ports() {
    // inlets: signal, control; outlets: control, signal; 2 instances numbered from 1
    let r = router(&[true, false], &[false, true], 2, 1, Some(1), NONE);
    assert_eq!(
        r.head,
        vec![
            "#X obj 10 10 inlet~".to_string(),
            "#X obj 110 10 inlet".to_string()
        ]
    );
    let o = tail_objs(&r);
    // boxes: 0-1 the inlets, 2-3 the instances; 4 route all, 5 t a a, 6 route 1 2 (inlet 1), 7-8 list prepend,
    // 9 outlet (outlet 0), 10 +~, 11 outlet~ (outlet 1), then the phase's boxes
    assert_eq!(
        o[..8],
        [
            "route all",
            "t a a",
            "route 1 2",
            "list prepend 1",
            "list prepend 2",
            "outlet",
            "+~",
            "outlet~"
        ]
    );
    assert_eq!(o.iter().filter(|s| *s == "route next this set").count(), 1);
    let w = connects(&r);
    for c in [
        (0, 0, 2, 0),
        (0, 0, 3, 0),
        (2, 1, 10, 0),
        (3, 1, 10, 1),
        (10, 0, 11, 0),
    ] {
        assert!(w.contains(&c), "{c:?}: {w:?}");
    }
    // the control inlet's boxes reach the instances' inlet 1 only, the signal inlet's wires inlet 0
    assert!(w
        .iter()
        .all(|c| c.0 == 0 || !(2..4).contains(&c.2) || c.3 == 1));
    assert!(w.iter().all(|c| c.0 != 0 || (2..4).contains(&c.2)));
    // the `[route next this set]` takes the control inlet's place before its `[route all]`
    let route = 4 + o.iter().position(|s| s == "route next this set").unwrap();
    assert!(w.contains(&(1, 0, route, 0)));
    assert!(w.contains(&(route, 3, 4, 0)));
    assert!(!w.contains(&(1, 0, 4, 0)));
}

#[test]
fn every_spigot_closes_all_of_them_before_its_message_reaches_an_instance() {
    // 2 inlets, 3 instances: a `next` / `set` an instance sends back into either inlet while a `this` runs moves the
    // phase but opens no spigot the running fan-out has still to pass (`clone_in_this` reads the phase once)
    let n = 3;
    let r = router(C2, C1, n, 0, Some(n as i64 - 1), KEEP);
    let w = connects(&r);
    // box numbers: the inlets, the instances, then the tail's boxes
    let first = r.head.len() + n;
    let objs: Vec<String> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X obj"))
        .map(|t| t.splitn(5, ' ').nth(4).unwrap().to_string())
        .collect();
    let text = |i: usize| objs[i - first].as_str();
    let numbered = |s: &str| -> Vec<usize> {
        (first..first + objs.len())
            .filter(|&i| text(i) == s)
            .collect()
    };
    let close = numbered("f -1");
    assert_eq!(close.len(), 1);
    let close = close[0];
    let eqs: Vec<usize> = w.iter().filter(|c| c.0 == close).map(|c| c.2).collect();
    assert_eq!(eqs.len(), n);
    let spigots = numbered("spigot");
    assert_eq!(spigots.len(), 2 * n, "one per instance and inlet");
    for &s in &spigots {
        // its `[== j]` is one the `[f -1]` closes
        let ctl: Vec<usize> = w
            .iter()
            .filter(|c| c.2 == s && c.3 == 1)
            .map(|c| c.0)
            .collect();
        assert_eq!(ctl.len(), 1);
        assert!(eqs.contains(&ctl[0]), "spigot {s}");
        // its only outlet into a `[t a b]`: the right outlet, first, into the `[f -1]`, the left into an instance
        let out: Vec<_> = w.iter().filter(|c| c.0 == s).collect();
        assert_eq!(out.len(), 1, "spigot {s}");
        let t = out[0].2;
        assert_eq!(text(t), "t a b");
        let rights: Vec<usize> = w
            .iter()
            .filter(|c| c.0 == t && c.1 == 1)
            .map(|c| c.2)
            .collect();
        assert_eq!(rights, [close]);
        let lefts: Vec<usize> = w
            .iter()
            .filter(|c| c.0 == t && c.1 == 0)
            .map(|c| c.2)
            .collect();
        assert_eq!(lefts.len(), 1);
        assert!(
            (r.head.len()..first).contains(&lefts[0]),
            "into an instance"
        );
    }
    // the spigots are opened only when a `this` starts: no `[== j]` is fed by the store `[t f f]`
    let store = numbered("t f f");
    assert_eq!(store.len(), 1);
    assert!(w
        .iter()
        .filter(|c| c.0 == store[0])
        .all(|c| !eqs.contains(&c.2)));
}

/// A fresh directory for one test (scratch) holding `files`.
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_clone_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join("root.pd");
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
}

/// Every node as `name args...`.
fn names(p: &Patch) -> Vec<String> {
    p.nodes
        .iter()
        .map(|n| {
            let mut s = n.name.clone();
            for a in &n.args {
                s.push(' ');
                s.push_str(&match a {
                    Arg::Num(x) => format!("{}", x),
                    Arg::Sym(x) => x.clone(),
                });
            }
            s
        })
        .collect()
}

const C: &str = "#N canvas 0 0 450 300 10;\n";
const ABS: &str =
    "#N canvas 0 0 450 300 10;\n#X obj 20 20 inlet;\n#X obj 20 60 list prepend \\$1 \\$2;\n\
                   #X obj 20 100 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

fn root(clone: &str) -> String {
    format!(
        "{C}#X obj 20 20 r go;\n#X obj 20 60 clone {clone};\n#X obj 20 100 print OUT;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

#[test]
fn a_clone_loads_as_its_instances_and_router_in_the_pd_modes_and_stays_a_box_in_hvcc_mode() {
    let d = dir(
        "load",
        &[("root.pd", &root("pcl_abs 2 9")), ("pcl_abs.pd", ABS)],
    );
    for m in PD_MODES {
        let (p, info) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        let n = names(&p);
        assert_eq!(info.instances, 2, "{m:?}");
        for want in [
            "list prepend 0 9",
            "list prepend 1 9",
            "route all",
            "route 0 1",
            "list prepend 0",
            "list prepend 1",
        ] {
            assert!(n.contains(&want.to_string()), "{m:?} {want}: {n:?}");
        }
        assert!(!n.iter().any(|x| x.starts_with("clone")), "{m:?}: {n:?}");
        // one `$0` per instance
        assert_eq!(info.dollar_zeros, vec![1002, 1003], "{m:?}");
    }
    let (p, info) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the box");
    assert_eq!(info.instances, 0);
    assert!(names(&p).contains(&"clone pcl_abs 2 9".to_string()));
}

#[test]
fn a_clone_with_signal_ports_loads_with_an_inlet_tilde_and_an_adder_per_later_instance() {
    // a signal inlet and a control inlet, one signal outlet; a message box and an `osc~` into the clone
    let abs = "#N canvas 0 0 450 300 10;\n#X obj 20 20 inlet~;\n#X obj 120 20 inlet;\n#X obj 20 60 *~ 0;\n\
               #X obj 20 100 outlet~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
    let root = format!(
        "{C}#X obj 20 20 osc~ 330;\n#X msg 120 20 1 0.5;\n#X obj 20 60 clone pcl_sig 3;\n#X obj 20 100 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n"
    );
    let d = dir("sig", &[("root.pd", &root), ("pcl_sig.pd", abs)]);
    for m in PD_MODES {
        let (p, info) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        let n = names(&p);
        assert_eq!(info.instances, 3, "{m:?}");
        let count = |s: &str| n.iter().filter(|x| x.as_str() == s).count();
        assert_eq!(
            (
                count("@let inlet~"),
                count("+~"),
                count("@let outlet~"),
                count("route all")
            ),
            (4, 2, 4, 1),
            "{m:?}: {n:?}"
        );
        // the `osc~` into the signal inlet is no run-time source: no phase, no warning
        assert_eq!(count("route next this set"), 0, "{m:?}: {n:?}");
        assert!(
            !info
                .warnings
                .iter()
                .any(|w| w.name == crate::diag::CLONE_RUN_TIME_SOURCE),
            "{m:?}"
        );
    }
}

#[test]
fn a_bare_clone_is_an_empty_box() {
    let d = dir("bare", &[("root.pd", &format!("{C}#X obj 20 20 clone;\n"))]);
    for m in PD_MODES {
        let (p, _) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        assert!(!names(&p).iter().any(|x| x.starts_with("clone")), "{m:?}");
    }
}

/// The one refusal of loading `root.pd` (with `files` beside it) in each pd mode: its code, class, id, line and text.
fn refused(tag: &str, files: &[(&str, &str)]) -> (Option<Code>, u32, String) {
    let d = dir(tag, files);
    let mut seen = None;
    for m in PD_MODES {
        let e = match load(&d, m) {
            Err(LoadError::Refused(e)) => e,
            r => panic!("{tag} {m:?}: expected a refusal, got {:?}", r.map(|_| ())),
        };
        assert_eq!(e.len(), 1, "{tag} {m:?}: {e:?}");
        let d = &e[0];
        assert_eq!(
            (d.id, d.class.as_deref(), d.node),
            (Some("clone"), Some("clone"), None),
            "{tag} {m:?}"
        );
        let got = (
            d.code,
            d.pos().expect("positioned").line,
            d.text().to_string(),
        );
        if let Some(s) = &seen {
            assert_eq!(s, &got, "{tag}: the two pd modes");
        }
        seen = Some(got);
    }
    seen.expect("pd modes")
}

#[test]
fn the_loader_refuses_each_form_at_its_box_or_its_message_box() {
    assert_eq!(
        refused("none", &[("root.pd", &root("pcl_none 2"))]),
        (
            Some(Code::BadArgument),
            3,
            "clone: abstraction `pcl_none` was not found: vanilla Pd posts \"clone: can't create subpatch \
             'pcl_none'\" and creates no box"
                .to_string()
        )
    );
    assert_eq!(
        refused("builtin", &[("root.pd", &root("osc~ 2"))]),
        (
            Some(Code::BadArgument),
            3,
            "clone: `osc~` is not an abstraction but a built-in class: vanilla Pd posts \"clone: can't clone \
             'osc~' because it's not an abstraction\" and creates no box"
                .to_string()
        )
    );
    assert_eq!(
        refused(
            "multi",
            &[("root.pd", &root("-do pcl_abs 2")), ("pcl_abs.pd", ABS)]
        )
        .0,
        Some(Code::ClassNotLowered)
    );
    assert_eq!(
        refused(
            "count",
            &[("root.pd", &root("pcl_abs 0")), ("pcl_abs.pd", ABS)]
        )
        .0,
        Some(Code::BadArgument)
    );
    // a message box wired into the clone: refused at the message box (line 2)
    let msg = |m: &str| {
        format!(
            "{C}#X msg 20 20 {m};\n#X obj 20 60 clone pcl_abs 2;\n#X obj 20 100 print OUT;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        )
    };
    assert_eq!(
        refused("resize", &[("root.pd", &msg("resize 4")), ("pcl_abs.pd", ABS)]),
        (
            Some(Code::ClassNotLowered),
            2,
            "clone: a message `resize` to a clone is not lowered by pdlang: the number of instances is fixed when \
             the patch is loaded"
                .to_string()
        )
    );
    assert_eq!(
        refused(
            "fwd",
            &[("root.pd", &msg("1 2 \\, fwd all 3")), ("pcl_abs.pd", ABS)]
        )
        .2,
        "clone: a message `fwd` to a clone is not lowered by pdlang"
    );
    assert_eq!(
        refused(
            "nextbang",
            &[("root.pd", &msg("next \\, next bang")), ("pcl_abs.pd", ABS)]
        )
        .1,
        2
    );
    assert_eq!(
        refused(
            "alllist",
            &[("root.pd", &msg("all \\, all list")), ("pcl_abs.pd", ABS)]
        ),
        (
            Some(Code::ClassNotLowered),
            2,
            "clone: a message `all list` to a clone is not lowered by pdlang: the expansion cannot tell it from a \
             bare `all`, which vanilla Pd drops"
                .to_string()
        )
    );
    // the bare method from another message box, or a source known only at run time, keeps the `[route bang]`: the
    // box sending the bang-led form is refused
    let two = |src: &str, m: &str| {
        format!(
            "{C}{src};\n#X msg 20 40 {m};\n#X obj 20 60 clone pcl_abs 2;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n"
        )
    };
    for (tag, src) in [
        ("bare2", "#X msg 120 20 this"),
        ("rt2", "#X obj 120 20 r go"),
    ] {
        assert_eq!(
            refused(
                tag,
                &[("root.pd", &two(src, "this bang 3")), ("pcl_abs.pd", ABS)]
            )
            .1,
            3,
            "{tag}"
        );
    }
    // otherwise each bang-led form is lowered with no `[route bang]`, a `bang` with arguments and a bare `list`
    // after the same method too
    for (tag, m, bangs) in [
        (
            "banged",
            "all bang \\, all list \\, next bang \\, this bang \\, next list \\, this list",
            0,
        ),
        ("bangargs", "all bang 5 \\, next bang 2 \\, this bang", 0),
        (
            "bangargslist",
            "this bang 1 \\, next list \\, all bang 2 \\, all list",
            0,
        ),
    ] {
        let d = dir(tag, &[("root.pd", &msg(m)), ("pcl_abs.pd", ABS)]);
        for mode in PD_MODES {
            let (p, _) = load(&d, mode).unwrap_or_else(|e| panic!("{tag} {mode:?}: {e:?}"));
            let n = names(&p);
            assert!(
                n.contains(&"route next this set".to_string()),
                "{tag} {mode:?}"
            );
            for b in ["route bang", "t b"] {
                assert_eq!(
                    n.iter().filter(|x| *x == b).count(),
                    bangs,
                    "{tag} {mode:?} {b}: {n:?}"
                );
            }
        }
    }
    // only the local part of a message box is the clone's
    let d = dir(
        "semi",
        &[("root.pd", &msg("1 2 \\; resize 4")), ("pcl_abs.pd", ABS)],
    );
    for m in PD_MODES {
        assert!(load(&d, m).is_ok(), "{m:?}");
    }
    // a message box of the phase's methods builds the phase; one without them does not
    for (m, phase) in [
        ("next 1 \\, this 3 \\, set 5", true),
        ("1 2 \\, all 3", false),
    ] {
        let d = dir("phase", &[("root.pd", &msg(m)), ("pcl_abs.pd", ABS)]);
        for mode in PD_MODES {
            let (p, _) = load(&d, mode).unwrap_or_else(|e| panic!("{m} {mode:?}: {e:?}"));
            let n = names(&p);
            assert_eq!(
                n.contains(&"route next this set".to_string()),
                phase,
                "{m} {mode:?}: {n:?}"
            );
        }
        if phase {
            let (p, _) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the box");
            assert!(names(&p).contains(&"clone pcl_abs 2".to_string()));
        }
    }
}

#[test]
fn a_clone_fed_by_any_box_but_a_message_box_builds_the_phase() {
    // `[r go]`, `[t a]` and a float atom into the clone: their messages are known only at run time
    let fed = |src: &str| {
        format!(
            "{C}{src};\n#X obj 20 60 clone pcl_abs 2;\n#X obj 20 100 print OUT;\n\
             #X msg 120 20 1 2;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n"
        )
    };
    for (src, phase) in [
        ("#X obj 20 20 r go", true),
        ("#X obj 20 20 t a", true),
        ("#X floatatom 20 20 5 0 0 0 - - - 0", true),
        // a second message box in place of the source: messages known at load, none a phase method
        ("#X msg 20 20 all 3", false),
    ] {
        let d = dir("src", &[("root.pd", &fed(src)), ("pcl_abs.pd", ABS)]);
        for m in PD_MODES {
            let (p, _) = load(&d, m).unwrap_or_else(|e| panic!("{src} {m:?}: {e:?}"));
            let n = names(&p);
            assert_eq!(
                n.iter().filter(|x| *x == "route next this set").count(),
                usize::from(phase),
                "{src} {m:?}: {n:?}"
            );
            assert_eq!(
                n.iter().filter(|x| x.starts_with("spigot")).count(),
                if phase { 2 } else { 0 },
                "{src} {m:?}"
            );
        }
        let (p, _) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the box");
        assert!(names(&p).contains(&"clone pcl_abs 2".to_string()));
    }
}

#[test]
fn a_clone_fed_by_any_box_but_a_message_box_is_warned_of_once_naming_the_box() {
    let fed = |src: &str| {
        format!(
            "{C}{src};\n#X obj 20 60 clone pcl_abs 2;\n#X obj 20 100 print OUT;\n\
             #X msg 120 20 1 2;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n"
        )
    };
    let methods = "pdlang drops `fwd` and `resize`, and a `bang` or a bare `list` after `all`, `next` or `this` \
                   (vanilla Pd forwards, resizes or sends the bang), and reads a bare `set` or `set symbol ...` as \
                   phase 0 (Pd keeps the phase)";
    for (tag, src, named) in [
        ("wr", "#X obj 20 20 r go", Some("`r go` (line 2)")),
        ("wt", "#X obj 20 20 t a", Some("`t a` (line 2)")),
        ("wm", "#X msg 20 20 all 3", None),
    ] {
        let d = dir(tag, &[("root.pd", &fed(src)), ("pcl_abs.pd", ABS)]);
        let path = d.join("root.pd");
        for m in PD_MODES {
            let (_, info) = load(&d, m).unwrap_or_else(|e| panic!("{src} {m:?}: {e:?}"));
            let ws: Vec<&str> = info
                .warnings
                .iter()
                .filter(|w| w.name == crate::diag::CLONE_RUN_TIME_SOURCE)
                .map(|w| w.text.as_str())
                .collect();
            let want: Vec<String> = named
                .map(|s| {
                    format!(
                        "{}:3:14: `clone pcl_abs 2` takes messages known only at run time from {}: {}",
                        path.display(),
                        s,
                        methods
                    )
                })
                .into_iter()
                .collect();
            assert_eq!(ws, want, "{src} {m:?}");
        }
    }
    // a clone in an abstraction loaded twice, fed by its `[inlet]`: one warning, at the abstraction's box
    let holder = format!(
        "{C}#X obj 20 20 inlet;\n#X obj 20 60 clone pcl_abs 2;\n#X obj 20 100 outlet;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    let two = format!(
        "{C}#X obj 20 20 r go;\n#X obj 20 60 pcl_hold;\n#X obj 120 60 pcl_hold;\n#X obj 20 100 print OUT;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n"
    );
    let d = dir(
        "wtwice",
        &[
            ("root.pd", &two),
            ("pcl_hold.pd", &holder),
            ("pcl_abs.pd", ABS),
        ],
    );
    for m in PD_MODES {
        let (_, info) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        let ws: Vec<&str> = info
            .warnings
            .iter()
            .filter(|w| w.name == crate::diag::CLONE_RUN_TIME_SOURCE)
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(ws.len(), 1, "{m:?}: {ws:?}");
        assert!(
            ws[0].contains("pcl_hold.pd:3:14: `clone pcl_abs 2` takes messages known only at run time from `inlet` (line 2): "),
            "{m:?}: {}",
            ws[0]
        );
    }
}

#[test]
fn the_phase_cells_start_where_the_last_set_record_left_the_phase() {
    // in range: both cells; outside it, `next` steps to instance 0 and `this` reads instance 0
    assert_eq!(
        Cells::of(3, 0),
        Cells {
            n: 3,
            step: 0,
            view: 0
        }
    );
    assert_eq!(
        Cells::of(3, 2),
        Cells {
            n: 3,
            step: 2,
            view: 2
        }
    );
    for at in [3, 7, -1, -5, i64::MIN] {
        let want = Cells {
            n: 3,
            step: 2,
            view: 0,
        };
        assert_eq!(Cells::of(3, at), want, "{at}");
    }
    let cells = |r: &Router| -> Vec<String> {
        r.tail
            .iter()
            .filter(|t| t.contains(" 260 f "))
            .cloned()
            .collect()
    };
    let both = |a: &str, b: &str| {
        vec![
            format!("#X obj 10 260 f {a}"),
            format!("#X obj 210 260 f {b}"),
        ]
    };
    assert_eq!(cells(&router(C1, C1, 3, 0, Some(0), KEEP)), both("0", "0"));
    assert_eq!(cells(&router(C1, C1, 3, 0, Some(2), KEEP)), both("2", "2"));
    assert_eq!(cells(&router(C1, C1, 3, 0, Some(7), KEEP)), both("2", "0"));
    // the loaded patch: the last `#A set` record (its fraction truncated) starts the phase; the records are gone
    let fed = format!(
        "{C}#X msg 20 20 next 1;\n#X obj 20 60 clone pcl_abs 3;\n#A set 0;\n#A set 1.7;\n\
         #X obj 20 100 print OUT;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    );
    let d = dir("setrec", &[("root.pd", &fed), ("pcl_abs.pd", ABS)]);
    for m in PD_MODES {
        let (p, _) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        let fs: Vec<String> = names(&p)
            .into_iter()
            .filter(|s| s.starts_with("f "))
            .collect();
        assert_eq!(fs, ["f 1", "f 1", "f -1"], "{m:?}");
        assert!(!p.nodes.iter().any(|n| n.name == "set"), "{m:?}");
    }
    // with no phase path the phase is not observable: no cell, no refusal
    let unfed = format!("{C}#X obj 20 60 clone pcl_abs 3;\n#A set 7;\n");
    let d = dir("setnone", &[("root.pd", &unfed), ("pcl_abs.pd", ABS)]);
    for m in PD_MODES {
        let (p, _) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        assert!(!names(&p).iter().any(|s| s.starts_with("f ")), "{m:?}");
    }
}
