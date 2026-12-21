//! The pd-mode send-name switches (symvals.rs: a nameless `send`'s right inlet, a message box `;` target `$k`, a
//! nameless `value`'s name inlet) and `makefilename`'s `set` among constant formats (symvals/makefilename.rs), on the
//! queue's reference machine, and each refusal. The renders against libpd are the p198 rows of the compliance test
//! suite (tests/cases/vanobj.mk).
use super::super::*;
use super::makefilename::{PD_MKFN_SET_ARG_REFUSAL, PD_MKFN_SET_RT_REFUSAL};
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The plan's prints as `label: atoms` on its reference machine (48 kHz, `samples`), without times.
fn prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    q.run(48000.0, samples)
        .into_iter()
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

fn refusal(p: &Patch) -> String {
    match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// A loadbang into a `t b ...` and the boxes `boxes` (nodes 2.., written without `#X `); each box marked with a
/// leading `*` gets one of the trigger's outlets, the first marked box the rightmost (it fires first). `wires`
/// connects the boxes (node numbers as written). An idle `[r pin]` -> `sig~` -> `dac~` follows them.
fn once(boxes: &[&str], wires: &[(usize, usize, usize, usize)], mode: CompatMode) -> Patch {
    let k = boxes.len();
    let trig: Vec<usize> = (0..k).filter(|i| boxes[*i].starts_with('*')).collect();
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t{};\n",
        " b".repeat(trig.len())
    );
    for b in boxes {
        body += &format!("#X {};\n", b.trim_start_matches('*'));
    }
    body += &format!(
        "#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect {} 0 {} 0;\n\
         #X connect {} 0 {} 0;\n",
        k + 2,
        k + 3,
        k + 3,
        k + 4
    );
    for (j, i) in trig.iter().enumerate() {
        body += &format!("#X connect 1 {} {} 0;\n", trig.len() - 1 - j, 2 + i);
    }
    for (a, o, b, i) in wires {
        body += &format!("#X connect {} {} {} {};\n", a, o, b, i);
    }
    pt(&body, mode)
}

#[test]
fn a_nameless_send_switches_over_a_makefilename_domain() {
    for m in PD_MODES {
        let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod 4;\n\
                    #X obj 0 0 t f f;\n#X obj 0 0 makefilename ch%d;\n#X obj 0 0 s;\n#X obj 0 0 r ch0;\n\
                    #X obj 0 0 r ch1;\n#X obj 0 0 print r0;\n#X obj 0 0 print r1;\n#X obj 0 0 sig~;\n\
                    #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                    #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n\
                    #X connect 6 0 7 1;\n#X connect 5 0 7 0;\n#X connect 8 0 10 0;\n#X connect 9 0 11 0;\n\
                    #X connect 4 0 12 0;\n#X connect 12 0 13 0;\n";
        let q = queue(&pt(body, m));
        // ticks at 0, 10, 20, 30, 40 ms: ch0, ch1, ch2 and ch3 (no receive: nothing), ch0
        assert_eq!(prints(&q, 2000), ["r0: 0", "r1: 1", "r0: 0"], "{:?}", m);
    }
}

#[test]
fn a_nameless_send_switches_over_constant_symbols_from_the_empty_name() {
    for m in PD_MODES {
        // `1` goes to the empty name (nobody), `symbol beta` names beta, `2` reaches it, `symbol gamma` names a name
        // no receive binds, `3` goes nowhere.
        let p = once(
            &[
                "*msg 0 0 1",
                "*msg 0 0 symbol beta",
                "*msg 0 0 2",
                "*msg 0 0 symbol gamma",
                "*msg 0 0 3",
                "obj 0 0 s",
                "obj 0 0 r beta",
                "obj 0 0 print b",
            ],
            &[
                (2, 0, 7, 0),
                (3, 0, 7, 1),
                (4, 0, 7, 0),
                (5, 0, 7, 1),
                (6, 0, 7, 0),
                (8, 0, 9, 0),
            ],
            m,
        );
        assert_eq!(prints(&queue(&p), 480), ["b: 2"], "{:?}", m);
    }
}

#[test]
fn a_semicolon_dollar_target_sends_to_the_named_receive_or_posts() {
    for m in PD_MODES {
        // a constant symbol argument, then run-time ids from a `[symbol]` cell: `foo` binds a receive, `nobody`
        // does not (Pd's "no such object" post), and a constant target after them.
        let p = once(
            &[
                "*msg 0 0 symbol foo",
                "msg 0 0 \\; \\$1 3 \\, 4",
                "*msg 0 0 symbol foo",
                "*msg 0 0 symbol nobody",
                "obj 0 0 symbol",
                "msg 0 0 \\$1 \\; \\$1 5 \\; foo last",
                "obj 0 0 r foo",
                "obj 0 0 print f",
                "obj 0 0 print loc",
            ],
            &[
                (2, 0, 3, 0),
                (4, 0, 6, 0),
                (5, 0, 6, 0),
                (6, 0, 7, 0),
                (7, 0, 10, 0),
                (8, 0, 9, 0),
            ],
            m,
        );
        assert_eq!(
            prints(&queue(&p), 480),
            [
                "f: 3",
                "f: 4",
                "loc: foo",
                "f: 5",
                "f: last",
                "loc: nobody",
                "error: nobody: no such object ",
                "f: last",
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_nameless_value_switches_between_named_cells_and_its_own() {
    for m in PD_MODES {
        // va holds 5; the box reads it, writes 7 there, [v va] reads 7; then `zz` (no named value) reads 0, takes
        // 9, reads 9; `zz` again is a new vcommon (0); back on va it reads 7.
        let p = once(
            &[
                "*msg 0 0 5",
                "obj 0 0 v va",
                "*msg 0 0 symbol va",
                "obj 0 0 v",
                "*msg 0 0 bang",
                "*msg 0 0 7",
                "*msg 0 0 bang",
                "obj 0 0 v va",
                "*msg 0 0 symbol zz",
                "*msg 0 0 bang",
                "*msg 0 0 9",
                "*msg 0 0 bang",
                "*msg 0 0 symbol zz",
                "*msg 0 0 bang",
                "*msg 0 0 symbol va",
                "*msg 0 0 bang",
                "obj 0 0 print v",
                "obj 0 0 print va",
            ],
            &[
                (2, 0, 3, 0),
                (4, 0, 5, 1),
                (6, 0, 5, 0),
                (7, 0, 5, 0),
                (8, 0, 9, 0),
                (10, 0, 5, 1),
                (11, 0, 5, 0),
                (12, 0, 5, 0),
                (13, 0, 5, 0),
                (14, 0, 5, 1),
                (15, 0, 5, 0),
                (16, 0, 5, 1),
                (17, 0, 5, 0),
                (5, 0, 18, 0),
                (9, 0, 19, 0),
            ],
            m,
        );
        assert_eq!(
            prints(&queue(&p), 480),
            ["v: 5", "va: 7", "v: 0", "v: 9", "v: 0", "v: 7"],
            "{:?}",
            m
        );
    }
}

#[test]
fn makefilename_set_switches_among_its_constant_formats() {
    for m in PD_MODES {
        let p = once(
            &[
                "*msg 0 0 1",
                "*msg 0 0 set k%d",
                "*msg 0 0 2",
                "*msg 0 0 set q%02x",
                "*msg 0 0 11",
                "*msg 0 0 set k%d",
                "*msg 0 0 symbol x",
                "obj 0 0 makefilename n%d",
                "obj 0 0 print m",
            ],
            &[
                (2, 0, 9, 0),
                (3, 0, 9, 0),
                (4, 0, 9, 0),
                (5, 0, 9, 0),
                (6, 0, 9, 0),
                (7, 0, 9, 0),
                (8, 0, 9, 0),
                (9, 0, 10, 0),
            ],
            m,
        );
        assert_eq!(
            prints(&queue(&p), 480),
            [
                "m: symbol n1",
                "m: symbol k2",
                "m: symbol q0b",
                "m: symbol k0"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn the_semicolon_parts_are_read_as_binbuf_eval_reads_them() {
    let n = |body: &[&str]| Node {
        index: NodeId::new(0),
        kind: NodeKind::Placeholder,
        name: "msg".into(),
        args: Vec::new(),
        body: body.iter().map(|s| s.to_string()).collect(),
    };
    let toks = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        pd_semi_parts(&n(&[
            "go", "\\$1", "\\;", "\\$1", "1", "\\,", "2", "\\;", "dst", "x"
        ])),
        Some((
            vec![toks(&["go", "$1"])],
            vec![
                (SemiTo::Arg(1), vec![toks(&["1"]), toks(&["2"])]),
                (SemiTo::Name("dst".into()), vec![toks(&["x"])]),
            ]
        ))
    );
    // no `$k` target, `$0`, a number target or a glued `;`: the box keeps its lowering
    assert_eq!(pd_semi_parts(&n(&["\\;", "foo", "1"])), None);
    assert_eq!(pd_semi_parts(&n(&["\\;", "\\$0", "1"])), None);
    assert_eq!(
        pd_semi_parts(&n(&["\\;", "\\$1", "1", "\\;", "5", "1"])),
        None
    );
    assert_eq!(pd_semi_parts(&n(&["\\;", "\\$1", "1\\;"])), None);
}

#[test]
fn every_shape_that_is_not_built_is_refused_by_name() {
    for m in PD_MODES {
        let cases: Vec<(Patch, &str)> = vec![
            // a float into a nameless send's right inlet
            (
                once(&["*msg 0 0 5", "obj 0 0 s"], &[(2, 0, 3, 1)], m),
                PD_SEND_IN1_REFUSAL,
            ),
            // a switch that may name a table
            (
                once(
                    &[
                        "*msg 0 0 symbol tab",
                        "*msg 0 0 1",
                        "obj 0 0 s",
                        "obj 0 0 table tab 4",
                        "obj 0 0 tabread tab",
                        "obj 0 0 print t",
                    ],
                    &[(2, 0, 4, 1), (3, 0, 4, 0), (3, 0, 6, 0), (6, 0, 7, 0)],
                    m,
                ),
                PD_NAME_BIND_REFUSAL,
            ),
            // a `;` target `$1` that is a float
            (
                once(&["*msg 0 0 5", "msg 0 0 \\; \\$1 3"], &[(2, 0, 3, 0)], m),
                PD_SEMI_DEST_REFUSAL,
            ),
            // a float into a nameless value's name inlet
            (
                once(&["*msg 0 0 5", "obj 0 0 v"], &[(2, 0, 3, 1)], m),
                PD_VALUE_NAME_MSG_REFUSAL,
            ),
            // a nameless value that takes `zz` twice, which a send names: its re-bind is seen by `[s zz]`
            (
                once(
                    &[
                        "*msg 0 0 symbol zz",
                        "obj 0 0 v",
                        "*msg 0 0 bang",
                        "*msg 0 0 1",
                        "obj 0 0 s zz",
                        "obj 0 0 r zz",
                        "obj 0 0 print z",
                        "obj 0 0 print v",
                    ],
                    &[
                        (2, 0, 3, 1),
                        (4, 0, 3, 0),
                        (4, 0, 2, 0),
                        (5, 0, 6, 0),
                        (7, 0, 8, 0),
                        (3, 0, 9, 0),
                    ],
                    m,
                ),
                PD_VALUE_REBIND_REFUSAL,
            ),
            // a format `set` from a non-constant source (`set $1`)
            (
                once(
                    &[
                        "*msg 0 0 symbol k%d",
                        "msg 0 0 set \\$1",
                        "obj 0 0 makefilename %d",
                        "obj 0 0 print m",
                    ],
                    &[(2, 0, 3, 0), (3, 0, 4, 0), (4, 0, 5, 0)],
                    m,
                ),
                PD_MKFN_SET_RT_REFUSAL,
            ),
            // `set` without its symbol
            (
                once(
                    &["*msg 0 0 set", "obj 0 0 makefilename %d", "obj 0 0 print m"],
                    &[(2, 0, 3, 0), (3, 0, 4, 0)],
                    m,
                ),
                PD_MKFN_SET_ARG_REFUSAL,
            ),
        ];
        for (p, why) in cases {
            let e = refusal(&p);
            assert!(e.contains(why), "{:?}: want {:?}, got {}", m, why, e);
        }
    }
}

/// A run-time re-bind (`throw~`'s `set`) stays refused: the queue drives no `throw~`, so its control edge is.
#[test]
fn a_run_time_symbol_into_throw_set_stays_refused() {
    for m in PD_MODES {
        let p = once(
            &[
                "*msg 0 0 symbol b",
                "obj 0 0 symbol",
                "msg 0 0 set \\$1",
                "obj 0 0 throw~ a",
                "obj 0 0 catch~ a",
            ],
            &[(2, 0, 3, 0), (3, 0, 4, 0), (4, 0, 5, 0), (6, 0, 9, 0)],
            m,
        );
        let e = refusal(&p);
        assert!(
            e.contains("a control edge into a signal object the queue does not drive"),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn an_id_from_a_set_past_the_cap_is_refused_as_open() {
    for m in PD_MODES {
        // `aa`, `bb` and `x2` .. `x4095`: the send's ids span more than 4096
        let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                    #X obj 0 0 mod 4096;\n#X obj 0 0 t f f;\n#X obj 0 0 sel 0 1;\n#X msg 0 0 symbol aa;\n\
                    #X msg 0 0 symbol bb;\n#X obj 0 0 makefilename x%d;\n#X obj 0 0 s;\n#X obj 0 0 r x1;\n\
                    #X obj 0 0 print r1;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n\
                    #X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n#X connect 6 1 8 0;\n\
                    #X connect 6 2 9 0;\n#X connect 7 0 10 1;\n#X connect 8 0 10 1;\n#X connect 9 0 10 1;\n\
                    #X connect 5 0 10 0;\n#X connect 11 0 12 0;\n#X connect 4 0 13 0;\n#X connect 13 0 14 0;\n";
        let e = refusal(&pt(body, m));
        assert!(e.contains(PD_NAME_OPEN_REFUSAL), "{:?}: {}", m, e);
    }
}

#[test]
fn a_nameless_send_into_its_own_receive_is_a_loop_refused_with_the_name() {
    for m in PD_MODES {
        // `symbol lp` names the send, then a bang through it reaches `[r lp]`, which sends into it again; the
        // second `symbol lp` after it keeps the name a switch (a name set once at load is a constant send).
        let p = once(
            &[
                "*msg 0 0 symbol lp",
                "*msg 0 0 bang",
                "obj 0 0 s",
                "obj 0 0 r lp",
                "*msg 0 0 symbol lp",
            ],
            &[(2, 0, 4, 1), (3, 0, 4, 0), (5, 0, 4, 0), (6, 0, 4, 1)],
            m,
        );
        let e = refusal(&p);
        assert!(
            e.contains(super::super::host::QUEUE_DEPTH_REFUSAL)
                && e.ends_with(&format!(
                    "; the nameless `s` (node 4) {}: `lp`",
                    PD_SEND_LOOP_NOTE
                )),
            "{:?}: {}",
            m,
            e
        );
    }
}
