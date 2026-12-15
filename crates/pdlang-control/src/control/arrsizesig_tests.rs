//! A table `array size` resizes at run time under the signal readers `tabread~` / `tabread4~` / `tabosc4~` in libpd /
//! pdlang mode (docs/DESIGN-control-runtime.md section 61): the queue plan lists the table's length cell under
//! `pd_mtab_len_key`, and each `tabosc4~` shape Pd's DSP restart or its length check would change is refused with its
//! own text. The JIT of the readers: lower eval/arrsizesig_tests.rs.
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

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

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

/// `ta` (node 0), `array size ta` (node 1) fed by a loadbang (node 2) through the message box `len` (node 3), the
/// signal object `obj` over `ta` (node 4) into `dac~` (node 5), then `more` from node 6 on.
fn body(len: &str, obj: &str, more: &str) -> String {
    format!(
        "{}#X obj 0 0 array size ta;\n#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {} ta;\n\
         #X obj 0 0 dac~;\n{}#X connect 2 0 3 0;\n#X connect 3 0 1 0;\n#X connect 4 0 5 0;\n",
        ARR, len, obj, more
    )
}

#[test]
fn the_plan_lists_the_length_cell_after_the_table() {
    for mode in PD_MODES {
        let q = build(&pt(&body("11", "tabread~", ""), mode))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        let key = pd_mtab_len_key("ta");
        assert_eq!(q.mtabs.len(), 2, "{:?}: {:?}", mode, q.mtabs);
        let (t, base, cap) = q.mtabs[0].clone();
        assert_eq!((t.as_str(), cap), ("ta", 11));
        assert_eq!(q.mtabs[1], (key, base + cap, 1));
        // The length cell holds the load length at start.
        assert_eq!(q.cells[(base + cap) as usize], 4.0);
    }
}

#[test]
fn the_key_names_no_table() {
    assert!(pd_mtab_len_key("ta").starts_with('\u{0}'));
    assert_ne!(pd_mtab_len_key("ta"), pd_mtab_len_key("tb"));
}

#[test]
fn tabosc4_at_a_length_pd_rejects_is_refused() {
    // 8 points (8 - 3 = 5) and 2 points: Pd posts "number of points ... not a power of 2 plus three".
    for len in ["8", "2"] {
        for mode in PD_MODES {
            let e = build(&pt(&body(len, "tabosc4~", ""), mode)).expect_err("refused");
            assert!(
                e.text().contains(PD_RESIZE_TABOSC_LEN_WHY),
                "{} {:?}: {}",
                len,
                mode,
                e
            );
            assert!(
                e.text().contains(&format!(
                    "`tabosc4~` (node 4) over table `ta`, which `array size` (node 1) resizes to {} points",
                    len
                )),
                "{}",
                e
            );
        }
    }
    // A reader that is not `tabosc4~` takes any length.
    for mode in PD_MODES {
        assert!(build(&pt(&body("8", "tabread4~", ""), mode)).is_ok());
    }
}

#[test]
fn tabosc4_beside_a_dsp_restart_observer_is_refused() {
    // (A `switch~` driven by a message is refused before: the queue does not lower a message into it.)
    let cases = [
        ("#X obj 0 0 block~ 128;\n", "`block~` (node 6)"),
        ("#X obj 0 0 r pd-dsp-started;\n", "`r` (node 6)"),
        ("#X obj 0 0 receive pd-dsp-stopped;\n", "`receive` (node 6)"),
    ];
    for (more, name) in cases {
        for mode in PD_MODES {
            let e = build(&pt(&body("11", "tabosc4~", more), mode)).expect_err("refused");
            assert!(
                e.text().contains(PD_RESIZE_TABOSC_DSP_WHY),
                "{} {:?}: {}",
                name,
                mode,
                e
            );
            assert!(
                e.text().contains(&format!(
                    "`tabosc4~` (node 4) over table `ta`, which `array size` (node 1) resizes at run time, in a \
                     patch with {}",
                    name
                )),
                "{}",
                e
            );
        }
    }
    // `tabread~` does not make Pd restart its DSP (`garray_usedindsp` is `tabosc4~`'s alone): no refusal.
    for mode in PD_MODES {
        let e = build(&pt(
            &body("11", "tabread~", "#X obj 0 0 r pd-dsp-started;\n"),
            mode,
        ));
        assert!(
            e.as_ref()
                .err()
                .map(|e| !e.text().contains(PD_RESIZE_TABOSC_DSP_WHY))
                .unwrap_or(true),
            "{:?}",
            e
        );
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    let e = build(&pt(&body("11", "tabread~", ""), CompatMode::Hvcc)).expect_err("refused");
    assert!(!e.text().contains(PD_RESIZE_TABOSC_DSP_WHY), "{}", e);
    assert!(e.text().contains("array"), "{}", e);
}
