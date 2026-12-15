//! `list prepend <atoms>` in the libpd / pdlang modes (x_list.c `list_prepend_new`: the creation atoms are the stored
//! list): the static schedule and the run-time queue send stored ++ message, the queue refuses a right-inlet message of
//! another shape than the creation atoms' (one it can store: listright_tests.rs), and hvcc mode keeps its refusals (the pd modes' other `list` types on the
//! queue: listq_tests.rs). Expected lines are libpd 0.56-5's (the p279 rows of tests/cases/vanobj.mk). Also `list
//! store <atoms>` on the static schedule and a bang into a bare `list length` / `list split` (tests/cases/listbang.mk).
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn atom_text(a: &MAtom) -> String {
    match a {
        MAtom::F(v) => format!("{}", v),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The static plan's prints `label: atoms`, in order.
fn static_prints(p: &Patch) -> Vec<String> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms.iter().map(atom_text).collect::<Vec<_>>().join(" ")
            )),
            _ => None,
        })
        .collect()
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The queue's prints `label: atoms` for the host events `ev` (a `go<k>` bang, or `go` with a float), each followed
/// by a 512-sample block, the init target having run first.
fn queue_prints(p: &Patch, ev: &[(&str, Option<f32>)]) -> Vec<String> {
    let mut events: Vec<HostEvent> = vec![Err(512)];
    for (name, v) in ev {
        events.push(Ok((hv_hash_str(name), 0.0, v.iter().copied().collect())));
        events.push(Err(512));
    }
    build_queue(p)
        .unwrap()
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .filter(|(_, l, _)| l == "OUT")
        .map(|(_, l, v)| {
            format!(
                "{}: {}",
                l,
                v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
            )
        })
        .collect()
}

/// `[r go<k>] -> [msg k( -> [list prepend ...] -> [print OUT]` for each message `msgs[k-1]`.
fn host_body(obj: &str, msgs: &[&str]) -> String {
    let mut s = format!("#X obj 10 200 {};\n#X obj 10 260 print OUT;\n", obj);
    s += "#X connect 0 0 1 0;\n";
    let mut n = 2;
    for (k, m) in msgs.iter().enumerate() {
        s += &format!("#X obj 10 10 r go{};\n#X msg 10 60 {};\n", k + 1, m);
        s += &format!(
            "#X connect {} 0 {} 0;\n#X connect {} 0 0 0;\n",
            n,
            n + 1,
            n + 1
        );
        n += 2;
    }
    s
}

/// `[loadbang] -> [t b ..]` -> each message box in order -> the object -> print OUT (the static schedule).
fn lb_body(obj: &str, msgs: &[&str]) -> String {
    let mut s = format!(
        "#X obj 10 200 {};\n#X obj 10 260 print OUT;\n#X obj 10 10 loadbang;\n#X obj 10 40 t{};\n",
        obj,
        " b".repeat(msgs.len())
    );
    s += "#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    for (k, m) in msgs.iter().enumerate() {
        s += &format!("#X msg 10 60 {};\n", m);
        let mi = 4 + k;
        s += &format!(
            "#X connect 3 {} {} 0;\n#X connect {} 0 0 0;\n",
            msgs.len() - 1 - k,
            mi,
            mi
        );
    }
    s
}

const SHAPES: [&str; 7] = ["3 4", "5", "bang", "symbol hi", "foo 2", "1 foo 2", "foo"];

/// The host bang to `[r go<k>]`.
fn go(k: usize) -> (&'static str, Option<f32>) {
    (
        ["go1", "go2", "go3", "go4", "go5", "go6", "go7"][k - 1],
        None,
    )
}

/// The libpd lines of the seven shapes for each object (`tests/patches/vanobj/p279{a,b,c,d,j}_*.pd`).
fn expected(obj: &str) -> Vec<&'static str> {
    match obj {
        "list prepend 7" => vec![
            "OUT: 7 3 4",
            "OUT: 7 5",
            "OUT: 7",
            "OUT: 7 hi",
            "OUT: 7 foo 2",
            "OUT: 7 1 foo 2",
            "OUT: 7 foo",
        ],
        "list prepend 7 8" => vec![
            "OUT: 7 8 3 4",
            "OUT: 7 8 5",
            "OUT: 7 8",
            "OUT: 7 8 hi",
            "OUT: 7 8 foo 2",
            "OUT: 7 8 1 foo 2",
            "OUT: 7 8 foo",
        ],
        "list prepend a b" => vec![
            "OUT: list a b 3 4",
            "OUT: list a b 5",
            "OUT: list a b",
            "OUT: list a b hi",
            "OUT: list a b foo 2",
            "OUT: list a b 1 foo 2",
            "OUT: list a b foo",
        ],
        "list prepend" => vec![
            "OUT: 3 4",
            "OUT: 5",
            "OUT: bang",
            "OUT: symbol hi",
            "OUT: list foo 2",
            "OUT: 1 foo 2",
            "OUT: symbol foo",
        ],
        _ => unreachable!(),
    }
}

const OBJS: [&str; 4] = [
    "list prepend 7",
    "list prepend 7 8",
    "list prepend a b",
    "list prepend",
];

#[test]
fn creation_atoms_are_the_stored_list_on_the_static_path() {
    for mode in PD_MODES {
        for obj in OBJS {
            let st = static_prints(&pt(&lb_body(obj, &SHAPES), mode));
            // the loadbang's `t b ...` fires its outlets right to left, so the box order is the shapes' own
            assert_eq!(st, expected(obj), "static, {:?}, {}", mode, obj);
        }
    }
}

#[test]
fn creation_atoms_are_the_stored_list_on_the_queue() {
    for mode in PD_MODES {
        for obj in OBJS {
            let ev: Vec<_> = (1..=7).map(go).collect();
            let q = queue_prints(&pt(&host_body(obj, &SHAPES), mode), &ev);
            assert_eq!(q, expected(obj), "queue, {:?}, {}", mode, obj);
        }
    }
}

#[test]
fn a_host_float_is_prepended_on_the_queue() {
    for mode in PD_MODES {
        let body = "#X obj 10 10 r go;\n#X obj 10 60 list prepend 7;\n#X obj 10 100 print OUT;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let q = queue_prints(&pt(body, mode), &[("go", Some(5.0)), ("go", Some(-2.5))]);
        assert_eq!(q, vec!["OUT: 7 5", "OUT: 7 -2.5"], "{:?}", mode);
    }
}

/// `[loadbang] -> [t b b]`: the right outlet sends `right` into inlet 1 of `list prepend 1`, then the left one sends
/// `left` into inlet 0 (the init target), and each host message of `SHAPES` follows.
fn right_body(right: &str, left: Option<&str>) -> String {
    let mut s = String::from(
        "#X obj 10 200 list prepend 1;\n#X obj 10 260 print OUT;\n#X obj 10 10 loadbang;\n\
         #X obj 10 40 t b b;\n#X msg 10 80 ",
    );
    s += right;
    s += ";\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 0 1;\n";
    // the right outlet (1) fires first
    s += "#X connect 3 1 4 0;\n";
    if let Some(l) = left {
        s += &format!(
            "#X msg 50 80 {};\n#X connect 3 0 5 0;\n#X connect 5 0 0 0;\n",
            l
        );
    }
    s
}

#[test]
fn a_loadbang_constant_sets_the_right_inlet_in_the_init_target() {
    for mode in PD_MODES {
        // the right inlet first, then the left one, both in the init target
        let q = queue_prints(&pt(&right_body("7 8", Some("3 4")), mode), &[]);
        assert_eq!(q, vec!["OUT: 7 8 3 4"], "queue, {:?}", mode);
        // a symbol and a bang (the stored list becomes empty)
        let q = queue_prints(&pt(&right_body("symbol q", Some("3 4")), mode), &[]);
        assert_eq!(q, vec!["OUT: list q 3 4"], "queue, {:?}", mode);
        let q = queue_prints(&pt(&right_body("bang", Some("3 4")), mode), &[]);
        assert_eq!(q, vec!["OUT: 3 4"], "queue, {:?}", mode);
        // no message at all reaches the left inlet: the unconnected right inlet keeps the creation atoms
        let mut body = host_body("list prepend 1", &["3 4"]);
        body +=
            "#X obj 200 10 loadbang;\n#X msg 200 40 9;\n#X connect 4 0 5 0;\n#X connect 5 0 0 1;\n";
        let q = queue_prints(&pt(&body, mode), &[("go1", None)]);
        assert_eq!(q, vec!["OUT: 9 3 4"], "host after the init, {:?}", mode);
        let q = queue_prints(
            &pt(&host_body("list prepend 1", &["3 4"]), mode),
            &[("go1", None)],
        );
        assert_eq!(q, vec!["OUT: 1 3 4"], "unconnected right inlet, {:?}", mode);
    }
}

fn queue_err(body: &str, mode: CompatMode) -> String {
    build_queue(&pt(body, mode))
        .expect_err("refused")
        .into_text()
}

const RIGHT_REFUSAL: &str = "`list prepend`: a run-time right inlet is not lowered by pdlang";

#[test]
fn every_other_right_inlet_feed_is_refused_by_name() {
    for mode in PD_MODES {
        // Each message below has another shape than the creation atoms' (one float, the shape the queue stores in a
        // cell: listright_tests.rs), so its list's length or a symbol in it would be known only at run time.
        let count = "(a message of 2 atoms into a stored list of 1: its length would be known only at run time)";
        // two host floats through `pack`
        let body = "#X obj 10 10 r go;\n#X obj 10 30 pack f f;\n#X obj 10 60 list prepend 1;\n\
                    #X obj 10 100 print OUT;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
        let e = queue_err(body, mode);
        assert!(
            e.contains(&format!("{} {}", RIGHT_REFUSAL, count)),
            "{:?}: {}",
            mode,
            e
        );
        // a constant a host message box sends
        let body = "#X obj 10 10 r go;\n#X msg 10 30 7 8;\n#X obj 10 60 list prepend 1;\n#X obj 10 100 print OUT;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
        let e = queue_err(body, mode);
        assert!(
            e.contains(&format!("{} {}", RIGHT_REFUSAL, count)),
            "{:?}: {}",
            mode,
            e
        );
        // a constant a delayed message sends
        let body = "#X obj 10 10 loadbang;\n#X obj 10 20 delay 10;\n#X msg 10 30 7 8;\n\
                    #X obj 10 60 list prepend 1;\n#X obj 10 100 print OUT;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n";
        let e = queue_err(body, mode);
        assert!(
            e.contains(&format!("{} {}", RIGHT_REFUSAL, count)),
            "{:?}: {}",
            mode,
            e
        );
        // a symbol where the creation atom is a float, from the host
        let body = "#X obj 10 10 r go;\n#X msg 10 30 foo;\n#X obj 10 60 list prepend 1;\n#X obj 10 100 print OUT;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
        let e = queue_err(body, mode);
        assert!(
            e.contains(&format!(
                "{} (atom 1 of the message is the symbol `foo` where the stored list holds a float)",
                RIGHT_REFUSAL
            )),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn append_and_split_with_creation_atoms_keep_their_refusal_in_hvcc_mode() {
    // the pd modes use the float creation atoms as Pd's `list_append_new` / `list_split_new` do
    for mode in PD_MODES {
        assert_eq!(
            static_prints(&pt(&lb_body("list append 1", &["3 4"]), mode)),
            ["OUT: 3 4 1"],
            "{:?}",
            mode
        );
        assert_eq!(
            static_prints(&pt(&lb_body("list split 1", &["3 4"]), mode)),
            ["OUT: 3"],
            "{:?}",
            mode
        );
    }
    for mode in [CompatMode::Hvcc] {
        for t in ["append", "split"] {
            let e = ControlPlan::build(&pt(&lb_body(&format!("list {} 1", t), &["3 4"]), mode))
                .expect_err("refused");
            assert!(
                e.text().contains(&format!(
                    "`list {}` with creation args after the sub-selector: hvcc's libs/pd/list.pd passes only `$1` \
                     to `__list` and drops the rest (Pd would use them), so it is not supported",
                    t
                )),
                "{:?} {}: {}",
                mode,
                t,
                e
            );
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_refusals_byte_for_byte() {
    let creation = "`list prepend` with creation args after the sub-selector: hvcc's libs/pd/list.pd passes only \
                    `$1` to `__list` and drops the rest (Pd would use them), so it is not supported";
    let e = ControlPlan::build(&pt(&lb_body("list prepend 7", &["3 4"]), CompatMode::Hvcc))
        .expect_err("refused");
    assert!(e.text().contains(creation), "{}", e);
    // host-fed, no creation atom: `__list` has no queue lowering in hvcc mode
    let e = queue_err(&host_body("list prepend", &["3 4"]), CompatMode::Hvcc);
    assert!(
        e.contains("`@hv __list`")
            && e.contains("is not lowered by the run-time control queue (inside `list`"),
        "{}",
        e
    );
    // hvcc mode keeps the queue refusal of the other `__list` types; the pd modes lower them (listq_tests.rs), and
    // `list store` there (its list method on the queue, lssend_tests.rs)
    for t in ["append", "split", "trim", "length"] {
        let e = queue_err(
            &host_body(&format!("list {}", t), &["3 4"]),
            CompatMode::Hvcc,
        );
        assert!(
            e.contains("`@hv __list`")
                && e.contains("is not lowered by the run-time control queue (inside `list`"),
            "{}: {}",
            t,
            e
        );
    }
    for mode in PD_MODES {
        assert_eq!(
            queue_prints(
                &pt(&host_body("list store", &["3 4"]), mode),
                &[("go1", None)]
            ),
            ["OUT: 3 4"],
            "{:?}",
            mode
        );
        for t in ["append", "split", "trim", "length"] {
            assert!(
                build_queue(&pt(&host_body(&format!("list {}", t), &["3 4"]), mode)).is_ok(),
                "{:?} {}",
                mode,
                t
            );
        }
    }
}

/// `list store <atoms>` in the pd modes: x_list.c `list_store_new` stores the creation atoms, a bang outputs them
/// (`list_store_list` with no atoms), a list is output ahead of them, `append` adds to them, and a list into inlet 1
/// replaces them. Expected lines are libpd 0.56-5's (`tests/patches/listbang/plb_store*.pd`).
#[test]
fn list_store_creation_atoms_are_the_stored_list_on_the_static_path() {
    for mode in PD_MODES {
        for (obj, msgs, want) in [
            ("list store 1 2", vec!["bang"], "OUT: 1 2"),
            ("list store 9", vec!["3 4"], "OUT: 3 4 9"),
            ("list store foo 2", vec!["bang"], "OUT: list foo 2"),
            ("list store bar", vec!["bang"], "OUT: symbol bar"),
            ("list store x 1", vec!["7 8"], "OUT: 7 8 x 1"),
            ("list store 1 w", vec!["symbol z"], "OUT: list z 1 w"),
            (
                "list store x 1",
                vec!["append 3 y", "bang"],
                "OUT: list x 1 3 y",
            ),
        ] {
            let st = static_prints(&pt(&lb_body(obj, &msgs), mode));
            assert_eq!(st, [want], "{:?}, {} {:?}", mode, obj, msgs);
        }
        // `[t b b]`: `5 6` into inlet 1 replaces `1 2`, then a bang outputs the new list
        let body = "#X obj 10 200 list store 1 2;\n#X obj 10 260 print OUT;\n#X obj 10 10 loadbang;\n\
                    #X obj 10 40 t b b;\n#X msg 10 80 5 6;\n#X msg 50 80 bang;\n#X connect 0 0 1 0;\n\
                    #X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 4 0 0 1;\n#X connect 3 0 5 0;\n\
                    #X connect 5 0 0 0;\n";
        assert_eq!(static_prints(&pt(body, mode)), ["OUT: 5 6"], "{:?}", mode);
    }
}

#[test]
fn list_store_creation_atoms_stay_refused_on_the_queue_and_in_hvcc_mode() {
    // the pd modes' run-time queue sends a `list store`'s creation atoms by its list method
    let metro = "#X obj 10 10 loadbang;\n#X obj 10 40 metro 50;\n#X obj 10 70 list store 1 2;\n\
                 #X obj 10 100 print OUT;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for mode in PD_MODES {
        assert_eq!(
            queue_prints(&pt(metro, mode), &[]),
            ["OUT: 1 2"],
            "{:?}",
            mode
        );
    }
    let e = ControlPlan::build(&pt(&lb_body("list store 1 2", &["bang"]), CompatMode::Hvcc))
        .expect_err("refused");
    assert!(
        e.text().contains(
            "`list store` with creation args after the sub-selector: hvcc's libs/pd/list.pd passes only `$1` \
             to `__list` and drops the rest (Pd would use them), so it is not supported"
        ),
        "{}",
        e
    );
}

/// A bang into `list length` / `list split` with no creation argument: Pd's list methods take it as the empty list
/// (0 atoms; split at 0: an empty list by outlet 1, then by outlet 0), hvcc's count it as one atom / pass it to
/// outlet 2. Only outlet 0 is printed.
#[test]
fn a_bang_into_bare_length_and_split_is_pds_empty_list() {
    for (mode, len, split) in [
        (CompatMode::Libpd, vec!["OUT: 0"], vec!["OUT: bang"]),
        (CompatMode::Pdlang, vec!["OUT: 0"], vec!["OUT: bang"]),
        (CompatMode::Hvcc, vec!["OUT: 1"], vec![]),
    ] {
        let st = static_prints(&pt(&lb_body("list length", &["bang"]), mode));
        assert_eq!(st, len, "length, {:?}", mode);
        let st = static_prints(&pt(&lb_body("list split", &["bang"]), mode));
        assert_eq!(st, split, "split, {:?}", mode);
    }
}

/// A bare `list split` whose point is set at load to a symbol: in the pd modes Pd's float inlet rejects it with its
/// error post and the point stays 0 (`1 2` splits into an empty head); hvcc mode refuses it.
#[test]
fn a_bare_split_point_symbol_is_pds_inlet_post_in_the_pd_modes() {
    let body = "#X obj 10 200 list split;\n#X obj 10 260 print OUT;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
                #X msg 10 80 symbol x;\n#X msg 50 80 1 2;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 1 4 0;\n#X connect 4 0 0 1;\n#X connect 3 0 5 0;\n#X connect 5 0 0 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(
            static_prints(&pt(body, mode)),
            vec![
                "error: inlet: expected 'float' but got 'symbol'",
                "OUT: bang"
            ],
            "{:?}",
            mode
        );
    }
    let e = ControlPlan::build(&pt(body, CompatMode::Hvcc)).expect_err("refused");
    assert!(
        e.text()
            .contains("the split point: hvcc reads a symbol element of the message as a float"),
        "{}",
        e
    );
}

/// A bare `list split` whose point is set at load to a symbol (hvcc mode) or to a float whose C `(int)` is undefined
/// (every mode) keeps its refusal.
#[test]
fn a_bare_split_point_pd_rejects_or_c_leaves_undefined_keeps_its_refusal() {
    for (point, why) in [
        (
            "symbol x",
            "the split point: hvcc reads a symbol element of the message as a float",
        ),
        (
            "3e+09",
            "the split point: `(int) 3000000000` is undefined in C",
        ),
    ] {
        let body = format!(
            "#X obj 10 200 list split;\n#X obj 10 260 print OUT;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
             #X msg 10 80 {};\n#X msg 50 80 1 2;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n\
             #X connect 4 0 0 1;\n#X connect 3 0 5 0;\n#X connect 5 0 0 0;\n",
            point
        );
        let modes: &[CompatMode] = if point == "symbol x" {
            &[CompatMode::Hvcc]
        } else {
            &[CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc]
        };
        for &mode in modes {
            let e = ControlPlan::build(&pt(&body, mode)).expect_err("refused");
            assert!(e.text().contains(why), "{:?} {}: {}", mode, point, e);
        }
    }
}
