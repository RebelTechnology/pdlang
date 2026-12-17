use super::hvcc_test::parse_patch_file;
use super::*;

fn pp(text: &str) -> Patch {
    parse_patch_file("t.pd", text).expect("parses")
}

fn prints(p: &ControlPlan) -> Vec<String> {
    p.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms
                    .iter()
                    .map(|x| match x {
                        MAtom::F(v) => format!("{}", v),
                        other => format!("{:?}", other),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// `#X array` + `#A` as pd2hv reads them ([P1] [P3] [P5]): a short `#A` is zero-padded, a long
/// one grows the table, a second row is APPENDED (its start index ignored), a row with a
/// non-number is skipped whole, `NAME @hv_table` is extern; a `table` object without a size
/// has length 0 ([P6]).
#[test]
fn table_defs_read_as_hvcc() {
    let p = pp("#N canvas 0 0 100 100 10;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array a 4 float 3;\n#A 0 1 2;\n\
             #X coords 0 1 4 -1 200 140 1;\n#X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array b\\ @hv_table 1 float 3;\n#A 0 5 6;\n\
             #A 7 7;\n#A 0 x 9;\n#X coords 0 1 1 -1 200 140 1;\n#X restore 10 10 graph;\n\
             #X obj 10 10 table c;\n#X obj 10 10 table d 3;\n");
    let d = table_defs(&p).expect("accepted");
    let names: Vec<&str> = d.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c", "d"]);
    // Declared 4 + 2 values -> extended by max(4, 2) - 4 = 0 -> [1 2] length 2;
    // declared 1 + 3 values -> extended by 3 - 1 = 2 zeros -> [5 6 7 0 0] length 5.
    assert_eq!((d[0].len, d[0].init.clone()), (2, vec![1.0, 2.0]));
    assert_eq!((d[1].len, d[1].is_extern), (5, true));
    assert_eq!(d[1].init, vec![5.0, 6.0, 7.0, 0.0, 0.0]);
    assert_eq!((d[2].len, d[3].len), (0, 3));
    assert_eq!(d[3].init, vec![0.0; 3]);
    // `{float(v)}f`: the decimal rounded once to binary32
    let q = pp(
        "#N canvas 0 0 100 100 10;\n#N canvas 0 22 450 278 (subpatch) 0;\n\
             #X array e 1 float 3;\n#A 0 -0.528575;\n#X restore 10 10 graph;\n",
    );
    assert_eq!(table_defs(&q).unwrap()[0].init[0], -0.528575f32);
}

/// pd2hv finalizes an array only at its canvas's `#X restore` or at the next
/// `#X array` of the same canvas; a finalized array is extended by `max(d, n) - d` zeros and
/// its length is then the number of values (j23: d 3 + 4 values -> length 5; d 5 + 2 -> 2). A
/// ROOT-canvas array that is the last of its canvas is never finalized: length = n.
#[test]
fn table_defs_b59_finalize() {
    let p = pp("#N canvas 0 0 100 100 10;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array tj 3 float 3;\n#A 0 1 2;\n\
             #A 5 3 4;\n#X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array tk 5 float 3;\n#A 0 7 8;\n\
             #X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array te 4 float 0;\n\
             #X restore 10 10 graph;\n\
             #X array r1 2 float 3;\n#A 0 1 2 3;\n#X array r2 2 float 3;\n#A 0 4 5 6;\n");
    let d = table_defs(&p).expect("accepted");
    let got: Vec<(&str, u32, Vec<f32>)> = d
        .iter()
        .map(|t| (t.name.as_str(), t.len, t.init.clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("tj", 5, vec![1.0, 2.0, 3.0, 4.0, 0.0]),
            ("tk", 2, vec![7.0, 8.0]),
            ("te", 4, vec![0.0; 4]),
            // r1 is finalized by r2 (same canvas): 2 + 3 values -> [1 2 3 0] length 4
            ("r1", 4, vec![1.0, 2.0, 3.0, 0.0]),
            // r2 is the last array of the ROOT canvas: never finalized -> length 3
            ("r2", 3, vec![4.0, 5.0, 6.0]),
        ]
    );
}

/// Shapes hvcc rejects (or whose reading is not verified) are refused, positioned.
#[test]
fn table_defs_refusals() {
    let e = |t: &str| table_defs(&pp(&format!("#N canvas 0 0 100 100 10;\n{}", t))).unwrap_err();
    let dup = e("#X obj 10 10 table t 2;\n#X obj 10 10 table t 3;\n");
    assert!(
        dup.text().contains("`table` (node 1)")
            && dup.text().contains("a second table of the same name")
    );
    assert!(dup.text().contains(HVCC_REJECTS));
    assert!(e("#X obj 10 10 table a-b 2 @hv_table;\n")
        .text()
        .contains("letters, digits and `_`"));
    assert!(e("#X obj 10 10 table t 2.5;\n")
        .text()
        .contains("not a non-negative integer"));
    assert!(e("#X obj 10 10 table 5 2;\n")
        .text()
        .contains("numeric `table` name"));
    assert!(e("#X obj 10 10 table t 1048577;\n")
        .text()
        .contains("more than the 1048576"));
    let inf = e(
        "#N canvas 0 22 450 278 (subpatch) 0;\n#X array a 2 float 3;\n#A 0 1 inf;\n\
                     #X restore 10 10 graph;\n",
    );
    assert!(
        inf.text().starts_with("t.pd:3:1: control table `a`") && inf.text().contains("not finite")
    );
    // a nameless `table` is left to the unlowered-box check (unchanged text), not refused here
    assert_eq!(
        table_defs(&pp("#N canvas 0 0 100 100 10;\n#X obj 10 10 table;\n")),
        Ok(vec![])
    );
}

const READ: &str = "#N canvas 0 0 100 100 10;\n\
        #N canvas 0 22 450 278 (subpatch) 0;\n#X array ra 3 float 3;\n#A 0 1 2 3;\n#X restore 10 10 graph;\n\
        #N canvas 0 22 450 278 (subpatch) 0;\n#X array rb 2 float 3;\n#A 0 7 8;\n#X restore 10 10 graph;\n\
        #X obj 10 10 tabread ra;\n#X obj 10 10 print d;\n#X obj 10 10 loadbang;\n";

fn seq(head: &str, first: usize, steps: &[(&str, usize, usize)]) -> String {
    // node `first` = loadbang, first+1 = `t b ... b`, then one msg per step (in order)
    let n = steps.len();
    let mut s = head.to_string();
    s += &format!("#X obj 10 10 t {};\n", vec!["b"; n].join(" "));
    for (body, _, _) in steps {
        s += &format!("#X msg 10 10 {};\n", body);
    }
    s += &format!("#X connect {} 0 {} 0;\n", first, first + 1);
    for (i, (_, dst, inlet)) in steps.iter().enumerate() {
        let m = first + 2 + i;
        s += &format!("#X connect {} {} {} 0;\n", first + 1, n - 1 - i, m);
        s += &format!("#X connect {} 0 {} {};\n", m, dst, inlet);
    }
    s
}

/// cTabread + tabread.pd: clamp to [0, len-1] of the CREATION-ARG table, then
/// `x < size` of the current one; `set` retargets (an unknown name -> NULL, no output).
#[test]
fn tabread_clamp_set_and_null() {
    let r = 2;
    let pd = format!(
        "{}#X connect 2 0 3 0;\n",
        seq(
            READ,
            4,
            &[
                ("-1", r, 0),
                ("1.9", r, 0),
                ("9", r, 0),
                ("set rb", r, 0),
                ("1", r, 0),
                ("2", r, 0),
                ("set nosuch", r, 0),
                ("0", r, 0),
                ("set ra", r, 0),
                ("0", r, 0),
            ],
        )
    );
    let p = ControlPlan::build(&pp(&pd))
        .expect("lowered")
        .expect("a plan");
    assert_eq!(prints(&p), ["d: 1", "d: 2", "d: 3", "d: 8", "d: 1"]);
}

/// cTabwrite: x starts at 0; an index >= size (or < 0) leaves x; a fractional one
/// truncates; `set` keeps x; the writes are visible to a tabread of the same table.
#[test]
fn tabwrite_index_rules_and_read_back() {
    let head = "#N canvas 0 0 100 100 10;\n#X obj 10 10 table tw 3;\n#X obj 10 10 table tx 5;\n\
            #X obj 10 10 tabwrite tw;\n#X obj 10 10 tabread tx;\n#X obj 10 10 print b;\n\
            #X obj 10 10 loadbang;\n";
    let (w, r) = (2, 3);
    let pd = format!(
        "{}#X connect 3 0 4 0;\n",
        seq(
            head,
            5,
            &[
                ("4", w, 1),
                ("7", w, 0),
                ("2.9", w, 1),
                ("9", w, 0),
                ("-1", w, 1),
                ("set tx", w, 0),
                ("6", w, 0),
                ("2", r, 0),
                ("0", r, 0),
            ],
        )
    );
    let p = ControlPlan::build(&pp(&pd))
        .expect("lowered")
        .expect("a plan");
    assert_eq!(prints(&p), ["b: 6", "b: 0"]);
}

/// Refusals inside the simulation name the user's box; a missing / argless table keeps or
/// names hvcc's verdict (a tabread of an undeclared table keeps its own text).
#[test]
fn table_simulation_refusals() {
    let base = "#N canvas 0 0 100 100 10;\n#X obj 10 10 table w1 5;\n#X obj 10 10 table w2 2;\n\
            #X obj 10 10 tabwrite w1;\n#X obj 10 10 loadbang;\n";
    let pd = seq(base, 3, &[("4", 2, 1), ("set w2", 2, 0), ("1", 2, 0)]);
    let e = ControlPlan::build(&pp(&pd)).unwrap_err();
    assert!(
        e.text().contains("a write at index 4 of `w2`")
            && e.text().contains("(inside `tabwrite`, node 2)")
    );
    let none = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 10 1;\n\
            #X obj 10 10 tabread t;\n#X obj 10 10 print p;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    assert_eq!(
        ControlPlan::build(&pp(none)).unwrap_err().text(),
        "control: `tabread` (node 2): tables are outside the static loadbang schedule"
    );
    let argless = none.replace("tabread t;", "tabread;");
    let e = ControlPlan::build(&pp(&argless)).unwrap_err();
    assert!(
        e.text().contains("ERROR_MISSING_REQUIRED_ARGUMENT") && e.text().contains(HVCC_REJECTS)
    );
}

/// Synchronous recursion deeper than the queue path's MAX_DEPTH (256) is simulated (test-array's
/// 100-step loop through `tabread`): a 300-step `f` / `+ 1` / `sel 300` counter.
#[test]
fn deep_finite_recursion_is_simulated() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 10 t b;\n\
            #X obj 10 10 f;\n#X obj 10 10 + 1;\n#X obj 10 10 sel 300;\n#X obj 10 10 t b;\n\
            #X obj 10 10 print n;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
            #X connect 2 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 1 0;\n#X connect 4 0 6 0;\n";
    let p = ControlPlan::build(&pp(pd))
        .expect("lowered")
        .expect("a plan");
    assert_eq!(prints(&p), ["n: Bang"]);
}

/// is_control_only: a named, unconnected `table` (hvcc's test-table) and a resolvable tabread.
#[test]
fn control_only_with_tables() {
    assert!(is_control_only(&pp(
        "#N canvas 0 0 100 100 10;\n#X obj 10 10 table hello 256;\n"
    )));
    assert!(!is_control_only(&pp(
        "#N canvas 0 0 100 100 10;\n#X obj 10 10 tabread nosuch;\n"
    )));
    assert!(is_control_only(&pp(
        "#N canvas 0 0 100 100 10;\n#X obj 10 10 table t 2;\n#X obj 10 10 tabread t;\n"
    )));
}

/// The pd modes give an `#X array` the points Pd holds (`graph_array` / `garray_list`, `src/g_array.c`): `(int)SIZE`
/// points, 100 when <= 0, the saved values from point 0, those past the size dropped, the rest 0. hvcc mode keeps
/// pd2hv's length (the number of values).
#[test]
fn table_defs_pd_modes_keep_pds_size() {
    let text = "#N canvas 0 0 100 100 10;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array a 4 float 3;\n#A 0 1 2;\n#X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array b 0 float 3;\n#X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array c -3.5 float 3;\n#A 0 5;\n#X restore 10 10 graph;\n\
             #N canvas 0 22 450 278 (subpatch) 0;\n#X array d 2.7 float 3;\n#A 0 1 2 inf;\n\
             #X restore 10 10 graph;\n\
             #X array r 3 float 3;\n#A 0 -0.528575;\n";
    let mut c = vec![0.0f32; 100];
    c[0] = 5.0;
    for mode in [
        crate::pdparse::CompatMode::Libpd,
        crate::pdparse::CompatMode::Pdlang,
    ] {
        let mut p = pp(text);
        p.compat = mode;
        let got: Vec<(String, u32, Vec<f32>)> = table_defs(&p)
            .expect("accepted")
            .into_iter()
            .map(|t| (t.name, t.len, t.init))
            .collect();
        let want = vec![
            ("a".to_string(), 4, vec![1.0, 2.0, 0.0, 0.0]),
            ("b".to_string(), 100, vec![0.0; 100]),
            ("c".to_string(), 100, c.clone()),
            ("d".to_string(), 2, vec![1.0, 2.0]),
            ("r".to_string(), 3, vec![-0.528575f32, 0.0, 0.0]),
        ];
        assert_eq!(got, want, "{:?}", mode);
        // A kept value that is not finite is still refused; the size is read first.
        p.arrays[3].values[1] = "nan".to_string();
        assert!(table_defs(&p)
            .unwrap_err()
            .text()
            .contains("vanilla Pd stores 0 for a word"));
        p.arrays[3].size = "x".to_string();
        assert!(table_defs(&p)
            .unwrap_err()
            .text()
            .contains("size `x` is not a non-negative number"));
    }
    let mut h = pp(text
        .replace("b 0 ", "b 1 ")
        .replace("c -3.5 ", "c 1 ")
        .replace(" 2 inf", " 2")
        .as_str());
    h.compat = crate::pdparse::CompatMode::Hvcc;
    let lens: Vec<u32> = table_defs(&h).unwrap().iter().map(|t| t.len).collect();
    assert_eq!(lens, [2, 1, 1, 2, 1]);
}

/// A `table NAME [SIZE]` in libpd / pdlang mode holds Pd's points (`table_donew`, `src/x_array.c`): the size read
/// as a binary32 and truncated toward zero, 100 when absent or below 1; a symbol size is refused (Pd does not create
/// the box). hvcc mode keeps pd2hv's length: 0 when absent, a size that is not a non-negative integer refused.
#[test]
fn table_objects_pd_modes_keep_pds_size() {
    let text = "#N canvas 0 0 100 100 10;\n#X obj 10 10 table a;\n#X obj 10 10 table b 0;\n\
                #X obj 10 10 table c -3;\n#X obj 10 10 table d 2.7;\n#X obj 10 10 table e 0.5;\n\
                #X obj 10 10 table f -0.5;\n#X obj 10 10 table g 7;\n#X obj 10 10 table h 2.99999999;\n";
    for mode in [
        crate::pdparse::CompatMode::Libpd,
        crate::pdparse::CompatMode::Pdlang,
    ] {
        let mut p = pp(text);
        p.compat = mode;
        let got: Vec<(String, u32)> = table_defs(&p)
            .expect("accepted")
            .into_iter()
            .map(|t| {
                assert!(t.init.len() == t.len as usize && t.init.iter().all(|v| *v == 0.0));
                (t.name, t.len)
            })
            .collect();
        let want: Vec<(String, u32)> = [
            ("a", 100),
            ("b", 100),
            ("c", 100),
            ("d", 2),
            ("e", 100),
            ("f", 100),
            ("g", 7),
            ("h", 3),
        ]
        .iter()
        .map(|(n, l)| (n.to_string(), *l))
        .collect();
        assert_eq!(got, want, "{:?}", mode);
        let mut s = pp("#N canvas 0 0 100 100 10;\n#X obj 10 10 table s x;\n");
        s.compat = mode;
        assert!(table_defs(&s)
            .unwrap_err()
            .text()
            .contains("a `table` size that is not a number"));
    }
    let lens = |t: &str| {
        let mut h = pp(&format!(
            "#N canvas 0 0 100 100 10;\n#X obj 10 10 table t{t};\n"
        ));
        h.compat = crate::pdparse::CompatMode::Hvcc;
        table_defs(&h).map(|d| d[0].len)
    };
    assert_eq!(lens("").unwrap(), 0);
    assert_eq!(lens(" 0").unwrap(), 0);
    assert_eq!(lens(" 7").unwrap(), 7);
    for t in [" -3", " 2.7", " x"] {
        assert!(
            lens(t)
                .unwrap_err()
                .text()
                .contains("hvcc's `int()` reading not verified"),
            "{t}"
        );
    }
}
