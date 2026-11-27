//! A cut tick's delay line written in segment 0 (`lower/unit.rs` `plan_lines`, `early_vds`; `abi.rs`
//! `emit_block_loop`'s `writes_here`): a pd-mode `vd~` that reads the tick's own samples and that segment 0 evaluates
//! has its line written there, beside the read, when the line's writer reads no unit output and every `vd~` of the
//! line stays in segment 0. Each lifted shape renders the bits of the same patch without its identity unit and reads
//! what Pd's `sigvd_perform` (`src/d_delay.c`) reads: in a `block~ N` canvas a `vd~` Pd sorts before its writer reads
//! from `N + 1` samples back at the least, one sorted after from 1 sample back, and a whole-sample delay reads its
//! sample exactly ([`a_lifted_vd_reads_what_pd_reads`]). Every other shape stays refused by a text naming why the
//! line is written in the last segment; hvcc mode keeps its refusal of each shape.
use super::sigctl_tests::{assert_same, early_writer_vd, lower, refusal, render, vd_shape, MODES};
use pdlang_front::pdparse::CompatMode;

/// Boxes by label, written in order, and the wires between them by label (`(from, outlet, to, inlet)`).
fn canvas(boxes: &[(&str, &str)], wires: &[(&str, usize, &str, usize)]) -> String {
    let at = |l: &str| boxes.iter().position(|(b, _)| *b == l).expect("a label");
    let mut s: String = boxes
        .iter()
        .enumerate()
        .map(|(i, (_, t))| format!("#X obj 10 {} {};\n", 10 + 30 * i, t))
        .collect();
    for (a, o, b, i) in wires {
        s.push_str(&format!("#X connect {} {} {} {};\n", at(a), o, at(b), i));
    }
    s
}

/// `osc~ 440` into `pd r` (a `block~ <block>` canvas) `-> @U ->` the right channel, the `osc~` on the left. In `pd r`:
/// `inlet~ -> delwrite~ d 100`, `sig~ <ms> -> vd~ d -> outlet~`; `two`: a second `sig~ <ms2> -> vd~ d -> outlet~`
/// (the outlet sums them); `feedback`: a resonator, `inlet~ -> +~ -> delwrite~` with `vd~ -> lop~ 3000 -> *~ 0.5` into
/// the `+~`. `writer_first`: the `sig~`s are created before the `inlet~`, so Pd sorts the writer first (`ugen_add`
/// prepends; the sort starts from the source created last); else after it, so it sorts the `vd~`s first. A feedback
/// line has its `vd~` first whatever the creation order (the writer's input waits for it).
fn line_canvas(
    block: u32,
    ms: &str,
    ms2: Option<&str>,
    writer_first: bool,
    feedback: bool,
) -> String {
    let blk = format!("block~ {}", block);
    let sig = format!("sig~ {}", ms);
    let sig2 = ms2.map(|m| format!("sig~ {}", m));
    let mut readers: Vec<(&str, &str)> = vec![("sig", &sig), ("vd", "vd~ d")];
    if let Some(s2) = sig2.as_deref() {
        readers.push(("sig2", s2));
        readers.push(("vd2", "vd~ d"));
    }
    let mut writer: Vec<(&str, &str)> = vec![
        ("in", "inlet~"),
        ("out", "outlet~"),
        ("blk", &blk),
        ("dw", "delwrite~ d 100"),
    ];
    let mut wires: Vec<(&str, usize, &str, usize)> = vec![("sig", 0, "vd", 0), ("vd", 0, "out", 0)];
    if ms2.is_some() {
        wires.extend([("sig2", 0, "vd2", 0), ("vd2", 0, "out", 0)]);
    }
    if feedback {
        writer.extend([("add", "+~"), ("lop", "lop~ 3000"), ("g", "*~ 0.5")]);
        wires.extend([
            ("in", 0, "add", 0),
            ("add", 0, "dw", 0),
            ("vd", 0, "lop", 0),
            ("lop", 0, "g", 0),
            ("g", 0, "add", 1),
        ]);
    } else {
        wires.push(("in", 0, "dw", 0));
    }
    let boxes: Vec<(&str, &str)> = if writer_first {
        readers.into_iter().chain(writer).collect()
    } else {
        writer.into_iter().chain(readers).collect()
    };
    format!(
        "#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 r 0;\n{}#X restore 10 50 pd r;\n#X obj 10 90 @U;\n\
         #X obj 10 130 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 0 0 3 0;\n",
        canvas(&boxes, &wires)
    )
}

fn with_unit(shape: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n{}",
        shape.replace("@U", super::COPY_UNIT)
    )
}

/// Pd's read of the right channel against the left (the `vd~`'s line input `x`): `x` delayed `m` samples (0 before
/// the line holds it), bit-exact when `exact`, else within `1e-4` (the interpolation's `frac` near 1e-5).
fn assert_reads(shape: &str, m: usize, exact: bool) {
    for mode in MODES {
        for call in [64, 512] {
            let (l, r, _) = render(&with_unit(shape), mode, 4096, call);
            for t in 0..l.len() {
                let want = if t >= m { l[t - m] } else { 0.0 };
                let ok = if exact {
                    r[t].to_bits() == want.to_bits() || (r[t] == 0.0 && want == 0.0)
                } else {
                    (r[t] - want).abs() <= 1e-4
                };
                assert!(
                    ok,
                    "{:?} call {} m {}: sample {}: {} vs {}",
                    mode, call, m, t, r[t], want
                );
            }
            assert!(r[m..].iter().any(|x| *x != 0.0), "{:?}: audible", mode);
        }
    }
}

/// At 48 kHz a `sig~ 0.5` is 24 samples (Pd's `x_sr` 48, exact): `delsamps = 24 - zerodel + fn` is an integer, so
/// `frac` is 0 and the `vd~` reads `x[t - m]`, `m = idelsamps - fn + zerodel = 24`, in any order and block up to 16.
/// A `sig~ 0` is clamped to `1.00001` samples: `m = 1 + zerodel`, 1 with the writer first, `N + 1` with the `vd~`
/// first in a `block~ N` canvas.
#[test]
fn a_lifted_vd_reads_what_pd_reads() {
    // The root canvas (block 64), the writer first.
    assert_reads(&vd_shape("0.5", false, true), 24, true);
    assert_reads(&vd_shape("0", false, true), 1, false);
    // A `block~ N` canvas, the `vd~` first (a writer Pd runs first there is refused by its own text,
    // `subtick_tests.rs` `a_vd_sorted_after_its_writer_is_refused`).
    for block in [1u32, 2, 4] {
        assert_reads(&line_canvas(block, "0.5", None, false, false), 24, true);
        assert_reads(
            &line_canvas(block, "0", None, false, false),
            block as usize + 1,
            false,
        );
    }
}

/// The lifted shapes against the same patch with `+~ 0` for the unit: the bits of both channels, both pd modes.
#[test]
fn lifted_lines_render_the_same() {
    for block in [1u32, 2, 4] {
        for ms in ["0", "0.7", "3"] {
            assert_same(&line_canvas(block, ms, None, false, false), 200);
        }
        // two `vd~`s of the line, both into the unit
        assert_same(&line_canvas(block, "0.3", Some("1.9"), false, false), 200);
        // a resonator, created in either order: the feedback sorts its `vd~` before its writer
        assert_same(&line_canvas(block, "0.9", None, false, true), 200);
        assert_same(&line_canvas(block, "0.9", None, true, true), 200);
    }
    // the root canvas, the writer first: two `vd~`s
    let two = vd_shape("0.5", false, true).replace(
        "#X connect 3 0 4 0;",
        "#X connect 3 0 4 0;\n#X obj 200 10 sig~ 1.7;\n#X obj 200 40 vd~ d;\n#X connect 6 0 7 0;\n#X connect 7 0 4 0;",
    );
    assert_same(&two, 200);
}

/// `pd r`'s `block~ 1` line into a `tabwrite~` Pd runs before its table's readers (clickstrings1's shape), and the
/// same into a unit through a resonator: built in both pd modes.
#[test]
fn a_line_into_an_early_writer_is_built() {
    for region in [true, false] {
        let (s, _) = early_writer_vd(region);
        for mode in MODES {
            lower(&s, mode).unwrap_or_else(|e| panic!("{:?} region {}: {}", mode, region, e));
        }
    }
}

/// `sig~ 5 -> vd~ d -> @U` right and `osc~ 440 -> @U -> delwrite~ d 100` (the `osc~` created last, so Pd runs the
/// writer first), the `osc~` on the left: the writer's input reads a unit's output, which segment 0 cannot see.
const WRITER_READS_A_UNIT: &str = "#X obj 10 10 sig~ 5;\n#X obj 10 40 vd~ d;\n#X obj 10 70 @U;\n#X obj 10 160 dac~;\n\
     #X obj 100 70 @U;\n#X obj 100 100 delwrite~ d 100;\n#X obj 100 10 osc~ 440;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 6 0 4 0;\n#X connect 4 0 5 0;\n\
     #X connect 6 0 3 0;\n";

/// Two `vd~`s of one line (the writer first): `sig~ 5 -> vd~ d -> @U` right, `sig~ 2 -> vd~ d` left directly, which
/// the last segment evaluates.
const A_LATER_VD: &str = "#X obj 10 10 sig~ 5;\n#X obj 10 40 vd~ d;\n#X obj 10 70 @U;\n#X obj 10 160 dac~;\n\
     #X obj 100 10 sig~ 2;\n#X obj 100 40 vd~ d;\n#X obj 200 40 delwrite~ d 100;\n#X obj 200 10 osc~ 440;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 4 0 5 0;\n#X connect 5 0 3 0;\n\
     #X connect 7 0 6 0;\n";

/// A `vd~` between two units (`sig~ 0.5 -> @U -> vd~ d -> @U` right; the writer first): segment 2 of 3 evaluates it.
const A_MIDDLE_VD: &str = "#X obj 10 10 sig~ 0.5;\n#X obj 10 40 @U;\n#X obj 10 70 vd~ d;\n#X obj 10 100 @U;\n\
     #X obj 10 160 dac~;\n#X obj 100 70 delwrite~ d 100;\n#X obj 100 10 osc~ 440;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 1;\n#X connect 6 0 5 0;\n\
     #X connect 6 0 4 0;\n";

/// Each shape the lift does not cover, refused in both pd modes by a text naming why its line is written last.
#[test]
fn the_shapes_still_refused_name_why_the_line_is_written_last() {
    let lead = "reads its delay line in the same tick: Pd runs its `delwrite~` first, so it reads from 1 sample back, \
                and its signal reaches the block unit block_unit_copy~ (node ";
    let cases = [
        (
            WRITER_READS_A_UNIT,
            format!(
                "`vd~ d` (node 1) {}2), which a cut tick runs before its line's writes: its `delwrite~` reads the \
                 block unit block_unit_copy~ (node 4), so pdlang writes the line in the tick's last segment; that \
                 read is not modelled",
                lead
            ),
        ),
        (
            A_LATER_VD,
            format!(
                "`vd~ d` (node 1) {}2), which a cut tick runs before its line's writes: its `vd~` (node 5) is \
                 evaluated in a later segment, so pdlang writes the line in the tick's last segment; that read is not \
                 modelled",
                lead
            ),
        ),
        (
            A_MIDDLE_VD,
            format!(
                "`vd~ d` (node 2) {}3), which a cut tick runs before its line's writes: it is evaluated in segment 2 \
                 of the tick's 3, and pdlang writes a delay line before the last segment only in the first; that \
                 read is not modelled",
                lead
            ),
        ),
    ];
    for (shape, want) in &cases {
        for mode in MODES {
            assert_eq!(&refusal(shape, mode), want, "{:?}", mode);
        }
    }
}

/// hvcc mode has no cut tick for a `vd~`: each lifted shape keeps its refusal.
#[test]
fn hvcc_mode_keeps_its_refusal_of_each_lifted_shape() {
    let shapes = [
        vd_shape("0.5", false, true),
        line_canvas(1, "0.5", None, true, false),
        line_canvas(4, "0.9", None, false, true),
        line_canvas(2, "0.3", Some("1.9"), false, false),
    ];
    // the box the unit drives (vd_shape's `dac~`, line_canvas's `dac~`), then hvcc's class list
    for (s, node) in shapes.iter().zip([5, 3, 3, 3]) {
        let e = refusal(s, CompatMode::Hvcc);
        let lead = format!(
            "node {} inlet 1 is driven by `block_unit_copy~`, expected osc~/phasor~/sig~/",
            node
        );
        assert!(e.starts_with(&lead), "{}", e);
    }
    let want = [
        "control: `tabread4~` (node 1048579): inside a signal sub-patch: hvcc runs a sub-graph at its own place in its \
         parent's signal order (HeavyGraph.order_signal_objects), which pdlang does not model for this order-dependent \
         class (B-OP3 S5)",
        "tabread4~ (node 2): a patch with a delay line inside a signal sub-patch AND a signal send / receive / throw / \
         catch / table object is not lowered: their relative order in hvcc's per-graph schedule is not modelled \
         (B-OP3 S5, cycle 66)",
    ];
    for (region, want) in [true, false].into_iter().zip(want) {
        let (s, _) = early_writer_vd(region);
        assert_eq!(lower(&s, CompatMode::Hvcc).expect_err("refused"), want);
    }
}
