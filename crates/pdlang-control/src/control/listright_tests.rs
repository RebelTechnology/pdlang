//! A pd-mode `list append` / `prepend` / `split` whose right inlet is set at run time (`QSim::pd_list_q`, `LStore`):
//! the stored list keeps its creation atoms' shape, its floats in queue cells that a right-inlet message stores and a
//! left-inlet dispatch loads (`split`: its point in one cell, a branch per split position); a message of another
//! shape keeps the refusal, with what differs; a constant the init target sends after the list was read replaces the
//! compile-time list (pass 1's memo key holds `QSim::lprep_epoch`); hvcc mode is unchanged. Expected lines follow
//! x_list.c at f009fd8d; tests/cases/listright.mk checks the same objects against libpd.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The queue's prints `label: atoms` (labels `A`, `B`, `C`) for the host events `ev` (a name, with its floats), each
/// followed by a 512-sample block, the init target having run first.
fn queue_prints(p: &Patch, ev: &[(&str, &[f32])]) -> Vec<String> {
    let mut events: Vec<HostEvent> = vec![Err(512)];
    for (name, v) in ev {
        events.push(Ok((hv_hash_str(name), 0.0, v.to_vec())));
        events.push(Err(512));
    }
    build_queue(p)
        .unwrap()
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .filter(|(_, l, _)| l == "A" || l == "B" || l == "C")
        .map(|(_, l, v)| {
            format!(
                "{}: {}",
                l,
                v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
            )
        })
        .collect()
}

/// Every statement of `b`, the branches' included.
fn flat(b: &[QStmt]) -> Vec<&QStmt> {
    let mut v = Vec::new();
    for s in b {
        v.push(s);
        match s {
            QStmt::If(_, a, c) => {
                v.extend(flat(a));
                v.extend(flat(c));
            }
            QStmt::Loop { body, .. } => v.extend(flat(body)),
            _ => {}
        }
    }
    v
}

fn all_stmts(q: &QueuePlan) -> Vec<&QStmt> {
    q.targets.iter().flat_map(|t| flat(&t.body)).collect()
}

/// The cells whose initial value is `v`.
fn cells_of(q: &QueuePlan, v: f32) -> Vec<u32> {
    (0..q.cells.len() as u32)
        .filter(|c| q.cells[*c as usize] == v)
        .collect()
}

fn stores(q: &QueuePlan, c: u32) -> usize {
    all_stmts(q)
        .iter()
        .filter(|s| matches!(s, QStmt::Store(x, _) if *x == CellId::from_untyped(c)))
        .count()
}

fn loads(q: &QueuePlan, c: u32) -> usize {
    all_stmts(q)
        .iter()
        .filter(|s| matches!(s, QStmt::Let(_, QE::Load(x)) if *x == CellId::from_untyped(c)))
        .count()
}

/// `obj` (box 0, outlets to `print A` / `B` / `C`), `[r go1] -> [f] x [+ 1]` a counter (box 4, its float each bang)
/// into `right` (boxes from 6, its last box into the right inlet), `[r go2] -> [left(` into the left inlet.
fn counter_body(obj: &str, outlets: usize, right: &[&str], left: &str) -> String {
    let mut s = format!(
        "#X obj 10 200 {};\n#X obj 10 260 print A;\n#X obj 60 260 print B;\n#X obj 110 260 print C;\n\
         #X obj 200 10 r go1;\n#X obj 200 40 f;\n#X obj 240 40 + 1;\n",
        obj
    );
    for o in 0..outlets {
        s += &format!("#X connect 0 {} {} 0;\n", o, o + 1);
    }
    s += "#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 5 1;\n";
    let mut prev = 5;
    for (k, b) in right.iter().enumerate() {
        let me = 7 + k;
        s += &format!("#X {};\n#X connect {} 0 {} 0;\n", b, prev, me);
        prev = me;
    }
    s += &format!("#X connect {} 0 0 1;\n", prev);
    let r = 7 + right.len();
    s += &format!(
        "#X obj 10 10 r go2;\n#X msg 10 40 {};\n#X connect {} 0 {} 0;\n#X connect {} 0 0 0;\n",
        left,
        r,
        r + 1,
        r + 1
    );
    s
}

const GO1: (&str, &[f32]) = ("go1", &[]);
const GO2: (&str, &[f32]) = ("go2", &[]);

#[test]
fn append_stores_a_run_time_list_in_cells_and_loads_it() {
    for mode in PD_MODES {
        // `pack f 9`: the counter and a constant, the creation atoms' shape (two floats)
        let p = pt(
            &counter_body("list append 1 2", 1, &["obj 200 70 pack f 9"], "3"),
            mode,
        );
        let q = build_queue(&p).unwrap();
        // one cell per creation float, each stored by the right inlet's dispatch and loaded by the left's
        for v in [1.0, 2.0] {
            let c = cells_of(&q, v);
            assert_eq!(c.len(), 1, "{:?} cell {}: {:?}", mode, v, q.cells);
            assert!(stores(&q, c[0]) >= 1, "{:?} {}", mode, v);
            assert!(loads(&q, c[0]) >= 1, "{:?} {}", mode, v);
        }
        let ev = [GO2, GO1, GO2, GO1, GO1, GO2];
        assert_eq!(
            queue_prints(&p, &ev),
            ["A: 3 1 2", "A: 3 0 9", "A: 3 2 9"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn prepend_stores_a_run_time_float_before_the_message() {
    for mode in PD_MODES {
        let p = pt(&counter_body("list prepend 7", 1, &[], "3 4"), mode);
        let q = build_queue(&p).unwrap();
        let c = cells_of(&q, 7.0);
        assert_eq!(c.len(), 1, "{:?}: {:?}", mode, q.cells);
        assert!(stores(&q, c[0]) >= 1, "{:?}", mode);
        assert!(loads(&q, c[0]) >= 1, "{:?}", mode);
        let ev = [GO2, GO1, GO2, GO1, GO2];
        assert_eq!(
            queue_prints(&p, &ev),
            ["A: 7 3 4", "A: 0 3 4", "A: 1 3 4"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_symbol_and_floats_keep_the_symbol_and_store_the_floats() {
    for mode in PD_MODES {
        // `[foo $1(` (the message `foo n`) into `list append foo 5`: the symbol is the creation atom's, the float a cell
        let p = pt(
            &counter_body("list append foo 5", 1, &["msg 200 70 foo \\$1"], "bang"),
            mode,
        );
        let q = build_queue(&p).unwrap();
        let c = cells_of(&q, 5.0);
        assert_eq!(c.len(), 1, "{:?}: {:?}", mode, q.cells);
        assert!(stores(&q, c[0]) >= 1, "{:?}", mode);
        let ev = [GO2, GO1, GO2, GO1, GO2];
        assert_eq!(
            queue_prints(&p, &ev),
            ["A: list foo 5", "A: list foo 0", "A: list foo 1"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn split_at_a_run_time_point_branches_on_each_position() {
    for mode in PD_MODES {
        let p = pt(&counter_body("list split 1", 3, &[], "1 2 3"), mode);
        let q = build_queue(&p).unwrap();
        let c = cells_of(&q, 1.0);
        assert_eq!(c.len(), 1, "{:?}: {:?}", mode, q.cells);
        assert!(stores(&q, c[0]) >= 1, "{:?}", mode);
        // `int n = x_f`, at least 0: `PdIdx` over the 3 + 2 cases, one branch each (n = 0 ..= 3, then past the end)
        let st = all_stmts(&q);
        assert!(
            st.iter()
                .any(|s| matches!(s, QStmt::Let(_, QE::PdIdx(5, _)))),
            "{:?}",
            mode
        );
        let ifs: Vec<u32> = st
            .iter()
            .filter_map(|s| match s {
                QStmt::If(QCond::BitsEq(_, b), _, e) if e.is_empty() => Some(*b),
                _ => None,
            })
            .collect();
        // once per target that sends `[1 2 3(` (each float count of the host message into `r go2`)
        let want: Vec<u32> = (0..5).map(|i| (i as f32).to_bits()).collect();
        assert!(!ifs.is_empty(), "{:?}", mode);
        for c in ifs.chunks(5) {
            assert_eq!(c, want, "{:?}", mode);
        }
        // the creation point, then 0 1 2 3 4 from the counter
        let ev = [GO2, GO1, GO2, GO1, GO2, GO1, GO2, GO1, GO2, GO1, GO2];
        assert_eq!(
            queue_prints(&p, &ev),
            [
                "B: 2 3", "A: 1", "B: 1 2 3", "A: bang", "B: 2 3", "A: 1", "B: 3", "A: 1 2",
                "B: bang", "A: 1 2 3", "C: 1 2 3"
            ],
            "{:?}",
            mode
        );
        // a negative or fractional point truncates toward 0, and anything below 1 is 0 (`[r pt] -> [f]`)
        let body = counter_body("list split 1", 3, &[], "1 2 3").replace("#X connect 5 0 0 1;", "")
            + "#X obj 300 10 r pt;\n#X obj 300 40 f;\n#X connect 9 0 10 0;\n#X connect 10 0 0 1;\n";
        let p = pt(&body, mode);
        let ev: [(&str, &[f32]); 6] = [
            ("pt", &[-2.5]),
            GO2,
            ("pt", &[2.75]),
            GO2,
            ("pt", &[3.5]),
            GO2,
        ];
        assert_eq!(
            queue_prints(&p, &ev),
            ["B: 1 2 3", "A: bang", "B: 3", "A: 1 2", "B: bang", "A: 1 2 3"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_set_and_a_use_in_one_dispatch_keep_pds_order() {
    for mode in PD_MODES {
        // `[r go1] -> [f]` counter -> `[t b f]`: the stored float set first, then the bang (`t` right to left)
        let p = pt(
            &counter_body("list append 0", 1, &["obj 200 70 t b f"], "bang").replace(
                "#X connect 7 0 0 1;",
                "#X connect 7 1 0 1;\n#X connect 7 0 0 0;",
            ),
            mode,
        );
        assert_eq!(
            queue_prints(&p, &[GO1, GO1, GO1]),
            ["A: 0", "A: 1", "A: 2"],
            "{:?}",
            mode
        );
        // `[t f b]`: the bang first (the float of the dispatch before), then the set
        let p = pt(
            &counter_body("list append 9", 1, &["obj 200 70 t f b"], "bang").replace(
                "#X connect 7 0 0 1;",
                "#X connect 7 0 0 1;\n#X connect 7 1 0 0;",
            ),
            mode,
        );
        assert_eq!(
            queue_prints(&p, &[GO1, GO1, GO1]),
            ["A: 9", "A: 0", "A: 1"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_constant_set_at_load_after_the_list_was_read_replaces_it() {
    for mode in PD_MODES {
        // `[loadbang] -> [t b b b]`: a bang into `list append` (the empty list), `[5 7(` into its right inlet, a bang
        // again (the same send as the first: pass 1's memo must not reuse its body), then a host bang
        let body = "#X obj 10 200 list append;\n#X obj 10 260 print A;\n#X obj 10 10 loadbang;\n\
                    #X obj 10 40 t b b b;\n#X msg 100 70 5 7;\n#X obj 200 10 r go2;\n\
                    #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 2 0 0;\n#X connect 3 1 4 0;\n\
                    #X connect 4 0 0 1;\n#X connect 3 0 0 0;\n#X connect 5 0 0 0;\n";
        let p = pt(body, mode);
        assert!(build_queue(&p).unwrap().cells.is_empty(), "{:?}", mode);
        assert_eq!(
            queue_prints(&p, &[GO2]),
            ["A: bang", "A: 5 7", "A: 5 7"],
            "{:?}",
            mode
        );
    }
}

const RIGHT: &str = "a run-time right inlet is not lowered by pdlang";

#[test]
fn a_message_of_another_shape_keeps_the_refusal_with_what_differs() {
    for mode in PD_MODES {
        // two sources of two shapes: the counter (one float, the creation atoms') and `[pack f f]` (two)
        let body = counter_body("list append 0", 1, &[], "bang")
            + "#X obj 300 10 r two;\n#X obj 300 40 pack f f;\n#X connect 9 0 10 0;\n#X connect 10 0 0 1;\n";
        let e = build_queue(&pt(&body, mode)).expect_err("refused");
        assert!(
            e.text().contains(&format!(
                "`list append`: {} (a message of 2 atoms into a stored list of 1: its length would be known only at \
                 run time)",
                RIGHT
            )),
            "{:?}: {}",
            mode,
            e
        );
        // no creation atom: the list's length is 0 until the first message (2 floats)
        let e = build_queue(&pt(
            &counter_body("list prepend", 1, &["obj 200 70 pack f 9"], "bang"),
            mode,
        ))
        .expect_err("refused");
        assert!(
            e.text().contains(&format!(
                "`list prepend`: {} (a message of 2 atoms into a stored list of 0",
                RIGHT
            )),
            "{:?}: {}",
            mode,
            e
        );
        // another symbol, and a float where the creation atom is a symbol
        for (msg, detail) in [
            (
                "msg 200 70 bar \\$1",
                "atom 1 of the message is the symbol `bar` where the stored list holds the symbol `foo`",
            ),
            (
                "msg 200 70 \\$1 \\$1",
                "atom 1 of the message is a float where the stored list holds the symbol `foo`",
            ),
        ] {
            let e = build_queue(&pt(
                &counter_body("list append foo 5", 1, &[msg], "bang"),
                mode,
            ))
            .expect_err("refused");
            assert!(
                e.text().contains(&format!("`list append`: {} ({})", RIGHT, detail)),
                "{:?} {}: {}",
                mode,
                msg,
                e
            );
        }
        // a split point other than one float
        let e = build_queue(&pt(
            &counter_body("list split 1", 3, &["obj 200 70 pack f 9"], "1 2"),
            mode,
        ))
        .expect_err("refused");
        assert!(
            e.text().contains(&format!(
                "`list split`: {} (a split point other than one float)",
                RIGHT
            )),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    let creation = |t: &str| {
        format!(
            "`list {}` with creation args after the sub-selector: hvcc's libs/pd/list.pd passes only `$1` to \
             `__list` and drops the rest (Pd would use them), so it is not supported",
            t
        )
    };
    for (obj, outlets, right, want) in [
        (
            "list append 1 2",
            1,
            vec!["obj 200 70 pack f 9"],
            creation("append"),
        ),
        ("list prepend 7", 1, vec![], creation("prepend")),
        ("list split 1", 3, vec![], creation("split")),
        (
            "list append",
            1,
            vec![],
            "is not lowered by the run-time control queue".to_string(),
        ),
    ] {
        let p = pt(&counter_body(obj, outlets, &right, "3"), CompatMode::Hvcc);
        let e = build_queue(&p).expect_err("refused");
        assert!(e.text().contains(&want), "{}: {}", obj, e);
    }
}
