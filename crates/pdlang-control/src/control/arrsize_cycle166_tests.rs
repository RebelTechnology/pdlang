//! Cycle 166 (w1-arrsize, D5 / B-OP10 step 3c): a float into vanilla Pd 0.56-5's `array size` resizes its table
//! (pure-data f009fd8d src/x_array.c:425 `array_size_float` -> src/g_array.c:1327 `garray_resize_long`) in libpd /
//! pdlang mode when every resize value is a compile-time constant: the table's cells hold its capacity, its length is
//! a queue cell, and every control reader / writer runs at that length (`QSim::pd_by_len`). Run here through
//! `desugar_gui` and `ControlPlan::build` on the queue's reference machine. Each shape not built is refused with its
//! own text. The renders against libpd: 35ea9b65:harness/evidence/arrsize-cycle166/RESULTS.md.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
/// A root `#X array` graph `ta` of 4 points (1 2 3 4), canvas object 0.
const ARR: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array ta 4 float 1;\n#A 0 1 2 3 4;\n\
                   #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

fn queue(p: &Patch) -> QueuePlan {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

fn qprints(p: &Patch) -> Vec<String> {
    queue(p)
        .run(48000.0, 64)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

/// `table` (canvas object 0, `tdef`) then a `loadbang` into a `t b b ...` whose outlets run `steps` in order: step `i`
/// is a message box `(msg)` into object `obj` (inlet 0), whose outlet 0 goes to `print p<i>`.
fn steps(tdef: &str, steps: &[(&str, &str)]) -> String {
    let k = steps.len();
    let mut s = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 t{};\n",
        tdef,
        " b".repeat(k)
    );
    let mut e = String::from("#X connect 1 0 2 0;\n");
    for (i, (msg, obj)) in steps.iter().enumerate() {
        let m = 3 + 3 * i;
        s.push_str(&format!(
            "#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print p{};\n",
            msg, obj, i
        ));
        e.push_str(&format!(
            "#X connect 2 {} {} 0;\n#X connect {} 0 {} 0;\n",
            k - 1 - i,
            m,
            m,
            m + 1
        ));
        // `array set` and `tabwrite` have no outlet.
        if !obj.starts_with("array set") && !obj.starts_with("tabwrite") {
            e.push_str(&format!("#X connect {} 0 {} 0;\n", m + 1, m + 2));
        }
    }
    s + &e
}

#[test]
fn a_grow_keeps_the_points_and_zeroes_the_new_ones() {
    let body = steps(
        ARR,
        &[
            ("6", "array size ta"),
            ("bang", "array size ta"),
            ("5", "tabread ta"),
            ("2", "tabread ta"),
            ("9", "tabread ta"),
            ("bang", "array sum ta"),
            ("bang", "array get ta"),
        ],
    );
    for mode in PD_MODES {
        assert_eq!(
            qprints(&pt(&body, mode)),
            [
                "p1: 6",
                "p2: 0",
                "p3: 3",
                "p4: 0",
                "p5: 10",
                "p6: 1 2 3 4 0 0"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_shrink_drops_points_that_come_back_as_zero() {
    let body = steps(
        ARR,
        &[
            ("2", "array size ta"),
            ("bang", "array sum ta"),
            ("7", "tabread ta"),
            ("4", "array size ta"),
            ("bang", "array get ta"),
            ("bang", "array max ta"),
        ],
    );
    for mode in PD_MODES {
        assert_eq!(
            qprints(&pt(&body, mode)),
            ["p1: 3", "p2: 2", "p4: 1 2 0 0", "p5: 2"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_size_below_one_is_one_and_a_fraction_truncates() {
    let body = steps(
        ARR,
        &[
            ("-3", "array size ta"),
            ("bang", "array size ta"),
            ("0.5", "tabread ta"),
            ("2.9", "array size ta"),
            ("bang", "array size ta"),
            ("4", "array size ta"),
            ("4", "array size ta"),
            ("bang", "array size ta"),
            ("bang", "array sum ta"),
        ],
    );
    for mode in PD_MODES {
        assert_eq!(
            qprints(&pt(&body, mode)),
            ["p1: 1", "p2: 1", "p4: 2", "p7: 4", "p8: 1"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn writers_are_cut_at_the_current_length() {
    // `array set ta 4` after a grow to 6: 7 and 8 land at points 4, 5; 9 is past the end.
    let body = steps(
        ARR,
        &[
            ("6", "array size ta"),
            ("7 8 9", "array set ta 4"),
            ("bang", "array get ta"),
            ("2", "array size ta"),
            ("6", "array size ta"),
            ("bang", "array get ta"),
            ("5", "array size ta"),
            ("9", "tabwrite ta"),
            ("bang", "array get ta"),
        ],
    );
    for mode in PD_MODES {
        assert_eq!(
            qprints(&pt(&body, mode)),
            ["p2: 1 2 3 4 7 8", "p5: 1 2 0 0 0 0", "p8: 9 2 0 0 0"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn tabread4_reads_at_the_current_length() {
    let body = steps(
        ARR,
        &[
            ("2", "array size ta"),
            ("1.5", "tabread4 ta"),
            ("8", "array size ta"),
            ("3.25", "tabread4 ta"),
        ],
    );
    let want = format!(
        "p3: {}",
        pd_tabread4(&[1.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 3.25)
    );
    for mode in PD_MODES {
        // A table of fewer than 4 points outputs 0 (`tabread4_float`).
        assert_eq!(
            qprints(&pt(&body, mode)),
            ["p1: 0", want.as_str()],
            "{:?}",
            mode
        );
    }
}

#[test]
fn table_and_array_define_tables_resize() {
    for tdef in [
        "#X obj 0 0 table ta 3;\n",
        "#X obj 0 0 array define ta 3;\n",
    ] {
        let body = steps(
            tdef,
            &[
                ("5", "array size ta"),
                ("bang", "array size ta"),
                ("4", "tabread ta"),
            ],
        );
        for mode in PD_MODES {
            assert_eq!(
                qprints(&pt(&body, mode)),
                ["p1: 5", "p2: 0"],
                "{} {:?}",
                tdef,
                mode
            );
        }
    }
}

#[test]
fn the_cells_hold_the_capacity_and_a_length_cell_the_load_length() {
    let body = steps(ARR, &[("9", "array size ta"), ("2", "array size ta")]);
    let q = queue(&pt(&body, CompatMode::Libpd));
    let (_, base, len) = q.mtabs.iter().find(|t| t.0 == "ta").expect("ta").clone();
    assert_eq!(len, 9);
    assert_eq!(
        &q.cells[base as usize..base as usize + 10],
        &[1.0, 2.0, 3.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0]
    );
    let r = pd_resize_lens(&pt(&body, CompatMode::Libpd)).expect("resizes");
    assert_eq!(r["ta"].lens, [2, 4, 9]);
    assert_eq!((r["ta"].load, r["ta"].cap()), (4, 9));
}

#[test]
fn each_unbuilt_resize_shape_is_refused_by_name() {
    let one =
        |more: &str, edges: &str| format!("{}#X obj 0 0 array size ta;\n{}{}", ARR, more, edges);
    let cases: [(String, String); 5] = [
        // A signal player of a resized table.
        (
            one(
                "#X obj 0 0 loadbang;\n#X msg 0 0 8;\n#X obj 0 0 tabplay~ ta;\n#X obj 0 0 dac~;\n",
                "#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n#X connect 4 0 5 0;\n",
            ),
            "`tabplay~` (node 4) over table `ta`, which `array size` (node 1) resizes at run time (a `tabplay~`"
                .to_string(),
        ),
        // A run-time value (a host receiver) into the size inlet.
        (
            one("#X obj 0 0 r pin;\n", "#X connect 2 0 1 0;\n"),
            PD_ARRAY_RESIZE_REFUSAL.to_string(),
        ),
        // A message box of something other than one number.
        (
            one(
                "#X obj 0 0 loadbang;\n#X msg 0 0 4 5;\n",
                "#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n",
            ),
            PD_ARRAY_RESIZE_REFUSAL.to_string(),
        ),
        // A capacity above the cap.
        (
            one(
                "#X obj 0 0 loadbang;\n#X msg 0 0 70000;\n",
                "#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n",
            ),
            "resizing table `ta` to 70000 points (more than the 65536".to_string(),
        ),
        // `array get` over a range that is empty at a length the table can take.
        (
            steps(ARR, &[("1", "array size ta"), ("bang", "array get ta 2 2")]),
            "`array get` over an empty range at the length 1 table `ta` can take".to_string(),
        ),
    ];
    for (p, want) in cases {
        for mode in PD_MODES {
            let e = refusal(&pt(&p, mode));
            assert!(e.contains(&want), "{:?}: {}\n  wants: {}", mode, e, want);
        }
    }
}

/// The signal readers `tabread~` / `tabread4~` / `tabosc4~` over a resized table lower (they read its length cell,
/// lower eval/arrsizesig_tests.rs); every other signal table object is refused with its own text.
#[test]
fn every_signal_class_over_a_resized_table_is_refused() {
    let body = |c: &str, len: &str| {
        format!(
            "{}#X obj 0 0 array size ta;\n#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {} ta;\n\
             #X obj 0 0 dac~;\n#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n",
            ARR, len, c
        )
    };
    for (c, why) in PD_RESIZE_SIG_CLASSES {
        for mode in PD_MODES {
            let e = refusal(&pt(&body(c, "8"), mode));
            assert!(e.contains(why), "{} {:?}: {}", c, mode, e);
            assert!(
                e.contains(&format!("`{}` (node 4) over table `ta`", c)),
                "{}: {}",
                c,
                e
            );
        }
    }
    // A load length of 4 and a resize to 11 (both a power of 2 plus three) for `tabosc4~`.
    for c in ["tabread~", "tabread4~", "tabosc4~"] {
        for mode in PD_MODES {
            assert!(build(&pt(&body(c, "11"), mode)).is_ok(), "{} {:?}", c, mode);
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    let body = steps(ARR, &[("6", "array size ta"), ("bang", "array size ta")]);
    let e = refusal(&pt(&body, CompatMode::Hvcc));
    assert!(e.contains("array"), "{}", e);
}

#[test]
fn the_resize_length_is_garray_resize_longs() {
    assert_eq!(pd_resize_len(0.0), 1);
    assert_eq!(pd_resize_len(-0.5), 1);
    assert_eq!(pd_resize_len(0.99), 1);
    assert_eq!(pd_resize_len(2.9), 2);
    assert_eq!(pd_resize_len(-1e30), 1);
    assert_eq!(pd_resize_len(65536.5), 65536);
}
