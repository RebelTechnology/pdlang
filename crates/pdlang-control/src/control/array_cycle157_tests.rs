//! Cycle 157 (w1-arrayread, D5 / B-OP10 step 3): vanilla Pd 0.56-5's reading `array` subcommands (pure-data f009fd8d
//! src/x_array.c) in libpd / pdlang mode: `array define` (a declaration), `array size` (a bang outputs the length),
//! `array sum`, `array get`, `array max` and `array min` over a table nothing writes, on the run-time queue (qsim.rs
//! `QSim::pd_array_q`), run here through `desugar_gui` and `ControlPlan::build` on the queue's reference machine.
//! Every shape pdlang does not build is refused with its own text naming `array <subcommand>`; hvcc mode keeps its
//! refusal. The renders against libpd: 35ea9b65:harness/evidence/array-cycle157/RESULTS.md.
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
/// A root `#X array` graph `ta` of 10 points (saved contents), canvas object 0.
const ARR: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array ta 10 float 1;\n\
                   #A 0 0.75 -2.5 1.25 3.5 -0.125 2 -1.75 0.375 4.25 -3;\n#X coords 0 1 10 -1 200 140 1 0 0;\n\
                   #X restore 0 0 graph;\n";
const DATA: [f32; 10] = [0.75, -2.5, 1.25, 3.5, -0.125, 2.0, -1.75, 0.375, 4.25, -3.0];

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

/// The queue plan's prints `@sample label: atoms` on its reference machine (48 kHz, `samples`).
fn qprints(p: &Patch, samples: u64) -> Vec<String> {
    queue(p)
        .run(48000.0, samples)
        .into_iter()
        .map(|(t, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("@{} {}: {}", t, label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

/// `loadbang` -> the box `obj` -> `print p` (one outlet) / `print v`, `print i` (max / min's two outlets).
fn load_read(obj: &str, two: bool) -> String {
    let mut s = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X obj 0 0 print {};\n",
        ARR,
        obj,
        if two { "v" } else { "p" }
    );
    s.push_str("#X obj 0 0 print i;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n");
    if two {
        s.push_str("#X connect 2 1 4 0;\n");
    }
    s
}

#[test]
fn reading_subcommands_at_load_output_pds_values() {
    let cases: [(&str, bool, &[&str]); 7] = [
        ("array size ta", false, &["@0 p: 10"]),
        ("array sum ta", false, &["@0 p: 4.75"]),
        ("array sum ta 3 4", false, &["@0 p: 3.625"]),
        ("array get ta 7 5", false, &["@0 p: 0.375 4.25 -3"]),
        ("array max ta 2", true, &["@0 i: 8", "@0 v: 4.25"]),
        ("array min ta 0 3", true, &["@0 i: 1", "@0 v: -2.5"]),
        (
            "array max ta 12",
            true,
            &["@0 i: -1", "@0 v: -1000000000000000000000000000000"],
        ),
    ];
    for m in PD_MODES {
        for (obj, two, want) in cases {
            assert_eq!(
                qprints(&pt(&load_read(obj, two), m), 64),
                want,
                "{} {:?}",
                obj,
                m
            );
        }
    }
}

#[test]
fn hvcc_mode_keeps_the_class_refusal() {
    // hvcc mode is unchanged: the static schedule's table text (the driver's class check names the class).
    let p = pt(&load_read("array sum ta", false), CompatMode::Hvcc);
    let e = refusal(&p);
    assert_eq!(
        e,
        "control: `array` (node 2): tables are outside the static loadbang schedule"
    );
}

#[test]
fn the_range_is_array_rangeop_getrange() {
    // (onset, count) -> (onset, items): onset (int)-truncated and clamped to 0..len (NaN / outside the int range: 0),
    // count < 0 the rest, else (int) cut at the end, NaN / outside the int range: none.
    let cases: [((f32, f32), (usize, usize)); 10] = [
        ((0.0, -1.0), (0, 10)),
        ((-1.0, 0.0), (0, 0)),
        ((2.9, 2.7), (2, 2)),
        ((1e10, 1.0), (0, 1)),
        ((3.0, -0.5), (3, 7)),
        ((100.0, 8.0), (10, 0)),
        ((4.0, 1e10), (4, 0)),
        ((-0.5, 7.5), (0, 7)),
        ((5.0, 12.0), (5, 5)),
        ((f32::NAN, f32::NAN), (0, 0)),
    ];
    for ((o, k), want) in cases {
        assert_eq!(pd_array_range(10, o, k), want, "onset {} count {}", o, k);
    }
}

#[test]
fn the_sum_follows_libpds_vector_order() {
    // libpd's x_array.o (-O3 -ffast-math) adds groups of 4 in two double lanes (points 0 + 2, 1 + 3) past 6 points:
    // 2^60 + 1 is not a double, so the order shows (probe p157i_order measures the same against libpd).
    let big = 1.152_921_5e18f32;
    let d = [big, 1.0, -big, 1.0, 0.5, 0.25, 0.125, 0.0625];
    assert_eq!(pd_array_sum(&d, 0, 4), 1.0, "in order up to 6 points");
    assert_eq!(pd_array_sum(&d, 0, 7), 2.875, "two lanes past 6 points");
    assert_eq!(pd_array_sum(&d, 0, 8), 2.9375);
    // A group count of 3 mod 4 starts from the first group's sum itself (a -0 sum stays -0); others add it to +0.
    let z = [-0.0f32; 15];
    assert!(pd_array_sum(&z, 0, 12).is_sign_negative());
    assert!(pd_array_sum(&z, 0, 8).is_sign_positive());
    assert_eq!(pd_array_extreme(&DATA, 0, 10, true), (4.25, 8.0));
    assert_eq!(pd_array_extreme(&DATA, 0, 10, false), (-3.0, 9.0));
    assert_eq!(pd_array_extreme(&DATA, 4, 0, false), (1e30, -1.0));
}

#[test]
fn a_metro_onset_and_a_count_message_read_at_run_time() {
    // metro 10 -> counter -> `array max ta 0 3` (onset at run time); loadbang sets `array sum ta`'s count to 2 first.
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 4;\n#X obj 0 0 array max ta 0 3;\n\
         #X obj 0 0 print v;\n#X obj 0 0 print i;\n#X msg 0 0 2;\n#X obj 0 0 array sum ta 6;\n#X obj 0 0 print s;\n\
         #X obj 0 0 t b b;\n\
         #X connect 1 0 11 0;\n#X connect 11 1 8 0;\n#X connect 11 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n\
         #X connect 8 0 9 1;\n#X connect 2 0 9 0;\n#X connect 9 0 10 0;\n",
        ARR
    );
    for m in PD_MODES {
        let got = qprints(&pt(&body, m), 48000 * 25 / 1000);
        // Pd's outlet sends in connection order: max (index, value) first, then the sum (count 2 from the loadbang).
        let want = [
            "@0 i: 2",
            "@0 v: 1.25",
            "@0 s: -1.375",
            "@480 i: 5",
            "@480 v: 2",
            "@480 s: -1.375",
            "@960 i: 8",
            "@960 v: 4.25",
            "@960 s: -1.375",
        ];
        assert_eq!(got, want, "{:?}", m);
    }
}

#[test]
fn each_unbuilt_shape_is_refused_by_name() {
    let one = |obj: &str| pt(&load_read(obj, false), CompatMode::Pdlang);
    // Cycle 163 (w1-arrq): `array quantile` / `array random` are lowered (arrq_cycle163_tests.rs).
    let cases: [(Patch, &str); 6] = [
        (one("array set ta"), PD_ARRAY_SET_REFUSAL),
        (one("array define -k tb 4"), PD_ARRAY_KEEP_REFUSAL),
        (one("array define tb 4"), PD_ARRAY_POINTER_REFUSAL),
        (
            one("array frob ta"),
            "`array frob` (Pd: \"array frob: unknown function\"",
        ),
        (one("array sum"), "`array sum` with no table name"),
        (
            one("array max tz"),
            "`array max` over table `tz`: no `#X array`, `table` or `array define`",
        ),
    ];
    for (p, want) in cases {
        let e = refusal(&p);
        assert!(e.contains(want), "{}\n  wants: {}", e, want);
    }
    // An extra argument (Pd ignores it and posts a warning) is refused here, and the front end's
    // `drop_extra_bus_words` drops it first with an `extra-arguments` warning: the box then reads as without it.
    let p = one("array sum ta 1 2 3");
    assert!(refusal(&p).contains("`array sum` with an extra argument"));
    let (q, w) = drop_extra_bus_words(&p);
    assert_eq!(w.len(), 1, "{:?}", w);
    assert_eq!(w[0].name, super::warn::EXTRA_ARGUMENTS);
    assert_eq!(q.nodes, one("array sum ta 1 2").nodes);
    assert_eq!(qprints(&q, 64), qprints(&one("array sum ta 1 2"), 64));
    // A float into `array size` resizes the table. Cycle 166 (w1-arrsize): a constant one is lowered
    // (arrsize_cycle166_tests.rs); a run-time one (a host receiver) keeps the refusal.
    let body = format!(
        "{}#X obj 0 0 r pin;\n#X obj 0 0 array size ta;\n#X obj 0 0 print p;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        ARR
    );
    assert!(refusal(&pt(&body, CompatMode::Libpd)).contains(PD_ARRAY_RESIZE_REFUSAL));
    // A constant `symbol` into the table-name inlet re-targets the box at run time (arrname_tests.rs): naming its
    // own table it is lowered (and outputs nothing); from anything but a message box it is refused.
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X msg 0 0 symbol ta;\n#X obj 0 0 array sum ta;\n#X obj 0 0 print p;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 2;\n#X connect 3 0 4 0;\n",
        ARR
    );
    assert!(qprints(&pt(&body, CompatMode::Pdlang), 64).is_empty());
    // A `symbol` object relaying a name into the table-name inlet is lowered too (a run-time id, arrname_tests.rs).
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 symbol ta;\n#X obj 0 0 array sum ta;\n#X obj 0 0 print p;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 2;\n#X connect 3 0 4 0;\n",
        ARR
    );
    assert!(qprints(&pt(&body, CompatMode::Pdlang), 64).is_empty());
    // A run-time onset into `array get` (its list length would vary).
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 array get ta 0 2;\n#X obj 0 0 print p;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        ARR
    );
    assert!(refusal(&pt(&body, CompatMode::Pdlang))
        .contains("`array get` with a run-time onset or count"));
    // A table something writes (here a control `tabwrite`). Cycle 159 (w1-mtabrange, B88): built, read from the
    // table's queue cells (mtabrange_cycle159_tests.rs).
    let body = format!(
        "{}#X obj 0 0 loadbang;\n#X obj 0 0 array sum ta;\n#X obj 0 0 print p;\n#X obj 0 0 tabwrite ta;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        ARR
    );
    assert!(build(&pt(&body, CompatMode::Pdlang)).is_ok());
    // A message box into `array define` (Pd forwards it to the table).
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 const 1;\n#X obj 0 0 array define tb 4;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    assert!(refusal(&pt(body, CompatMode::Pdlang)).contains(PD_ARRAY_DEFINE_MSG_REFUSAL));
    // A run-time count over a table bigger than the (len + 1)^2 constant table pdlang builds.
    let body = "#X obj 0 0 table tc 300;\n#X obj 0 0 loadbang;\n#X msg 0 0 3;\n#X obj 0 0 array sum tc;\n\
                #X obj 0 0 print p;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 1 0 3 0;\n\
                #X connect 3 0 4 0;\n";
    assert!(refusal(&pt(body, CompatMode::Pdlang))
        .contains("with a run-time count over a table of 300 points"));
}

#[test]
fn tables_are_sized_as_pd_sizes_them() {
    // `table` with no size and `array define` with none: 100 points; `array d NAME N`: N.
    let body = "#X obj 0 0 table tt;\n#X obj 0 0 array define td;\n#X obj 0 0 array d te 7;\n\
                #X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X obj 0 0 array size tt;\n#X obj 0 0 array size td;\n\
                #X obj 0 0 array size te;\n#X obj 0 0 print p;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
                #X connect 4 1 6 0;\n#X connect 4 2 7 0;\n#X connect 5 0 8 0;\n#X connect 6 0 8 0;\n\
                #X connect 7 0 8 0;\n";
    for m in PD_MODES {
        assert_eq!(
            qprints(&pt(body, m), 64),
            ["@0 p: 7", "@0 p: 100", "@0 p: 100"],
            "{:?}",
            m
        );
    }
}
