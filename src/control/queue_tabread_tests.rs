    use super::*;
    use crate::pdtree::parse_patch_file;

    const HEAD: &str =
        "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
                        #X obj 10 70 f;\n#X obj 50 70 + 1;\n#X obj 10 100 tabread tb;\n\
                        #X obj 10 130 print b;\n";
    const ARR: &str = "#N canvas 0 22 450 278 (subpatch) 0;\n#X array tb 2 float 1;\n#A 0 7 8 9;\n\
                       #X restore 200 10 graph;\n";
    const WIRES: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                         #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n";

    fn build(t: &str) -> Result<ControlPlan, String> {
        ControlPlan::build(&parse_patch_file("t.pd", t).expect("parses"))
            .map(|p| p.expect("engaged"))
    }

    fn floats(q: &QueuePlan, samples: u64) -> Vec<(u32, f32)> {
        q.run(48000.0, samples)
            .into_iter()
            .map(|(ts, _, v)| match v.as_slice() {
                [TVal::F(x)] => (ts, *x),
                other => panic!("not one float: {:?}", other),
            })
            .collect()
    }

    /// p73b's shape in one file: metro 10 -> counter -> `tabread tb` ([7 8 9 0], B59): the clamp
    /// of tabread.pd, then buffer[x]; one read-only table in the plan, read at run time.
    #[test]
    fn metro_counter_reads_constant_table() {
        let t = format!("{}{}{}", HEAD, ARR, WIRES);
        let p = build(&t).expect("lowered");
        let q = p.queue.expect("a queue plan");
        assert_eq!(q.tables, vec![vec![7.0, 8.0, 9.0, 0.0]]);
        assert_eq!(
            floats(&q, 2048),
            vec![(0, 7.0), (480, 8.0), (960, 9.0), (1440, 0.0), (1920, 0.0)]
        );
        fn has_tabread(b: &[QStmt]) -> bool {
            b.iter().any(|s| match s {
                QStmt::Let(_, QE::TabRead(0, _)) => true,
                QStmt::If(_, a, c) => has_tabread(a) || has_tabread(c),
                _ => false,
            })
        }
        assert!(q.targets.iter().any(|t| has_tabread(&t.body)));
    }

    /// `set` of the tabread's own table is a no-op (quantizer2's loadbang); another table is refused.
    #[test]
    fn set_own_table_noop_other_refused() {
        let own = format!(
            "{}#X msg 120 40 set tb;\n{}{}#X connect 0 0 6 0;\n#X connect 6 0 4 0;\n",
            HEAD, ARR, WIRES
        );
        let q = build(&own).expect("lowered").queue.expect("queue");
        assert_eq!(floats(&q, 1024).len(), 3);
        let other = format!(
            "{}#X msg 120 40 set tc;\n{}#N canvas 0 22 450 278 (subpatch) 0;\n#X array tc 2 float 3;\n\
             #A 0 1 2;\n#X restore 200 10 graph;\n{}\
             #X connect 0 0 6 0;\n#X connect 6 0 4 0;\n",
            HEAD, ARR, WIRES
        );
        let e = build(&other).expect_err("refused");
        assert!(e.contains(QUEUE_TABSET_REFUSAL), "{}", e);
    }

    /// A patch with a `tabwrite` keeps the cycle-46 refusal on its queue `tabread` (not read-only);
    /// a ROOT-canvas array that is the last of its canvas is never finalized (B59: [7 8 9]).
    #[test]
    fn tabwrite_keeps_refusal_constant_index_folds() {
        let w = format!("{}{}#X obj 200 200 tabwrite tb;\n{}", HEAD, ARR, WIRES);
        let e = build(&w).expect_err("refused");
        assert!(e.contains(QUEUE_OBJ_REFUSAL), "{}", e);
        let k = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n\
                 #X msg 10 70 2;\n#X obj 10 100 tabread tb;\n#X obj 10 130 print b;\n\
                 #X array tb 2 float 1;\n#A 0 7 8 9;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
        let q = build(k).expect("lowered").queue.expect("queue");
        assert!(q.tables.iter().all(|t| t == &vec![7.0, 8.0, 9.0]));
        assert_eq!(floats(&q, 1024), vec![(0, 9.0), (480, 9.0), (960, 9.0)]);
    }
