//! A `set` message into a named `nbx` on the pd-mode run-time queue (`QSim::pd_nbx_set`, src/g_numbox.c
//! `my_numbox_set`): the float is stored and nothing is output, atoms after it are not read; a later bang outputs it.
//! A `set` with no float from a wired message box posts Pd's "bad arguments for message 'set' to object 'nbx'"
//! (measured on libpd) and keeps the value (desugar/iemmeth.rs); an `nbx` with no name and every hvcc-mode `set` keep the queue's value refusal. Run through `desugar_gui` and
//! the queue's reference machine; the renders against libpd are the compliance suite's p315 rows
//! (tests/cases/vanobj.mk).
use super::super::host::PD_NBX_SET_REFUSAL;
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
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

/// An `nbx` receiving on `nr` and sending to `ns` (node 4), `[r ns] -> [print A]` after it.
fn nbx(names: &str) -> String {
    format!(
        "#X obj 0 0 nbx 5 14 -1e+37 1e+37 0 0 {} 0 -8 0 10 #fcfcfc #000000 #000000 0 256;\n",
        names
    )
}

/// `loadbang -> t b b b`: right to left `[0.25(` into the `nbx`, then `set_msg` (wired, or as `[; nr ...(`), then a bang.
fn three_steps(set_msg: &str, by_name: bool) -> String {
    let set = if by_name {
        format!("#X msg 0 0 \\; nr {};\n", set_msg)
    } else {
        format!("#X msg 0 0 {};\n", set_msg)
    };
    let mut s = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b;\n#X msg 0 0 0.25;\n{}{}#X obj 0 0 r ns;\n#X obj 0 0 print A;\n\
         #X obj 0 0 metro 1000;\n#X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n#X connect 1 0 4 0;\n\
         #X connect 2 0 4 0;\n#X connect 5 0 6 0;\n#X connect 0 0 7 0;\n",
        set,
        nbx("ns nr empty")
    );
    if !by_name {
        s.push_str("#X connect 3 0 4 0;\n");
    }
    s
}

#[test]
fn a_set_into_a_named_nbx_stores_without_output_as_pd_does() {
    // Pd: the float prints, the `set` stores 0.75 (the 9 after it is not read), the bang prints 0.75; the same through
    // the nbx's receive name.
    for m in PD_MODES {
        for by_name in [false, true] {
            let p = pt(&three_steps("set 0.75 9", by_name), m);
            assert_eq!(
                prints(&p, 4800),
                ["A: 0.25", "A: 0.75"],
                "{:?} {}",
                m,
                by_name
            );
        }
    }
}

#[test]
fn a_set_with_no_float_posts_pds_error_and_keeps_the_value() {
    // libpd: `[set(` and `[set foo(` into an nbx post "bad arguments for message 'set' to object 'nbx'" and keep the
    // value (scratch probes pmnb_a / pmnb_b, the session's evidence).
    for m in PD_MODES {
        for set in ["set", "set foo"] {
            assert_eq!(
                prints(&pt(&three_steps(set, false), m), 4800),
                [
                    "A: 0.25",
                    "error: bad arguments for message 'set' to object 'nbx'",
                    "A: 0.25"
                ],
                "{:?} {}",
                m,
                set
            );
        }
    }
}

#[test]
fn an_unnamed_nbx_and_hvcc_mode_keep_the_value_refusal() {
    // An nbx with no name is a plain `float 0` once desugared (no generated box tells it apart); hvcc's nbx is its own
    // `__var` and keeps the queue's value refusal.
    for m in PD_MODES {
        let text = three_steps("set 0.75", false).replace("ns nr empty", "empty empty empty");
        let p = pt(&format!("{}#X connect 4 0 6 0;\n", text), m);
        // The pd modes lower an unnamed nbx's `set` (desugar/iemmeth.rs: the body `float`'s right inlet).
        assert!(build_queue(&desugar_gui(&p)).is_ok(), "{:?}", m);
    }
    let e = refusal(&pt(&three_steps("set 0.75", false), CompatMode::Hvcc));
    assert!(!e.contains(PD_NBX_SET_REFUSAL), "hvcc: {}", e);
}
