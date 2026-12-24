//! A `set` message into a `floatatom` on the pd-mode run-time queue (`QSim::pd_atom_box_set`, src/g_text.c
//! `gatom_set`): the value is stored and nothing is output; a later bang or float outputs as Pd does. A `set` into a
//! plain `[f 3]` or `[f]` is Pd's "no method" post (its `float` class has no `set` method); into an unnamed
//! floatatom, which desugars to a marked `[f]`, and every hvcc-mode `set` keep the queue's value refusal. Run
//! through `desugar_gui` and the queue's reference machine; the renders against libpd are the p313 rows of
//! `tests/cases/vanobj.mk`, whose patches (`tests/patches/vanobj`) these tests also load.
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PROBES: &str = concat!(
    concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
    "/tests/patches/vanobj"
);

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn probe(row: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/{}.pd", PROBES, row);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

/// The queue plan's prints as `label: atoms` on its reference machine (48 kHz, `samples`), without times.
fn prints(p: &Patch, samples: u64) -> Vec<String> {
    let q = build_queue(&desugar_gui(p)).unwrap_or_else(|e| panic!("lowers: {}", e));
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
    match build_queue(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// Pd 0.56-5's console for each probe (libpd's trace: `tests/tools/plibpd.py` on the p313 rows, both pd modes).
const PD_PRINTS: [(&str, &[&str]); 6] = [
    ("p313a_set_bang", &["A: 0.5"]),
    ("p313b_set_float", &["A: 0.25", "A: 0.75"]),
    ("p313c_set_empty", &["A: 0.3", "A: 0.3"]),
    ("p313d_set_symbol", &["A: 0.3", "A: 0"]),
    ("p313e_set_gain", &["A: 0.0625"]),
    ("p313g_set_beside_tabs", &["A: 0.5"]),
];

#[test]
fn a_set_into_a_floatatom_stores_without_output_as_pd_does() {
    for m in PD_MODES {
        for (row, want) in PD_PRINTS {
            assert_eq!(prints(&probe(row, m), 4800), *want, "{:?} {}", m, row);
        }
    }
}

/// p313f: a metro counter `set`s the atom every 100 ms (k / 8, k = 0..6 then 0 again), a metro of 250 ms bangs it:
/// each bang outputs the last value set, never one of its own. Pd's trace (libpd, both pd modes) over the first
/// 980 ms: the bang at 0 ms comes before the first set (the atom's initial 0), the one at 500 ms before that tick's
/// set (k = 4, set at 400 ms), the one at 750 ms reads k = 7 mod 7 = 0 (set at 700 ms).
#[test]
fn a_run_time_set_is_read_by_the_next_bang() {
    for m in PD_MODES {
        let got = prints(&probe("p313f_set_runtime", m), 47040);
        assert_eq!(got, ["A: 0", "A: 0.25", "A: 0.5", "A: 0"], "{:?}", m);
    }
}

#[test]
fn a_set_into_a_plain_f_posts_and_into_an_unnamed_atom_keeps_the_value_refusal() {
    let patch = |box_: &str, m: CompatMode| {
        pt(
            &format!(
                "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X msg 0 0 set 0.5;\n{}#X obj 0 0 print A;\n\
                 #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
                box_
            ),
            m,
        )
    };
    for m in PD_MODES {
        // A plain `[f 3]`: Pd's "float: no method for 'set'" at each metro tick (0 and 100 ms of the 200 run), and
        // nothing is output.
        let got = prints(&patch("#X obj 0 0 f 3;\n", m), 9600);
        assert_eq!(got, ["error: float: no method for 'set'"; 2], "{:?}", m);
        // So does a plain `[f]`, which holds 0.
        let got = prints(&patch("#X obj 0 0 f;\n", m), 9600);
        assert_eq!(got, ["error: float: no method for 'set'"; 2], "{:?}", m);
        // A floatatom with neither name fed by a wire desugars to a marked `[f]` and keeps the refusal (Pd's
        // floatatom takes `set`).
        let box_ = "#X floatatom 0 0 5 0 0 0 - - - 0;\n";
        let e = refusal(&patch(box_, m));
        assert!(e.contains(QUEUE_VALUE_REFUSAL), "{:?} {}: {}", m, box_, e);
    }
}

#[test]
fn hvcc_mode_keeps_the_value_refusal_of_a_floatatom_set() {
    for row in ["p313a_set_bang", "p313e_set_gain", "p313f_set_runtime"] {
        let e = refusal(&probe(row, CompatMode::Hvcc));
        assert!(e.contains(QUEUE_VALUE_REFUSAL), "{}: {}", row, e);
    }
}
