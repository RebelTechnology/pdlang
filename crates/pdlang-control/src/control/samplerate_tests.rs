//! `samplerate~` (samplerate.rs): the host's rate at every rate, the canvas factor of `block~` / `switch~`, the bang-only
//! inlet, the ignored arguments, the refusals and hvcc mode's unchanged route. The renders against libpd are the
//! compliance suite's p238 rows (tests/cases/vanobj.mk).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const RATES: [f64; 5] = [8000.0, 22050.0, 44100.0, 96000.0, 192000.0];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `loadbang -> samplerate~ <args> -> print K` with the rest of `extra` (records after the first three boxes and
/// the two connections).
fn simple(args: &str, extra: &str, mode: CompatMode) -> Patch {
    pt(
        &format!(
            "#X obj 0 0 loadbang;\n#X obj 0 0 samplerate~{};\n#X obj 0 0 print K;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}",
            args, extra
        ),
        mode,
    )
}

fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

fn refusal(p: &Patch) -> String {
    ControlPlan::build(&desugar_gui(p))
        .expect_err("refused")
        .into_text()
}

/// The floats the plan prints, as bit patterns, at host rate `sr` (label, bits).
fn floats(p: &Patch, sr: f64) -> Vec<(String, u32)> {
    queue(p)
        .run(sr, 64)
        .into_iter()
        .map(|(_, label, atoms)| match atoms.as_slice() {
            [TVal::F(f)] => (label, f.to_bits()),
            other => panic!("{}: {:?}", label, other),
        })
        .collect()
}

/// The rate `samplerate~` prints at `sr`, as a float.
fn printed(p: &Patch, sr: f64) -> f32 {
    let v = floats(p, sr);
    assert_eq!(v.len(), 1, "{:?}", v);
    f32::from_bits(v[0].1)
}

/// A sub-patch `pd sub` holding `inner` (records of its canvas), which is the box `#X restore` closes; the root
/// canvas's own boxes come first as `outer`, its connections last.
fn nested(outer: &str, inner: &str, wires: &str, mode: CompatMode) -> Patch {
    let text = format!(
        "#N canvas 0 0 300 200 sub 0;\n{}#X restore 0 0 pd sub;\n{}{}",
        inner, outer, wires
    );
    pt(&text, mode)
}

/// The sub-patch of [`nested`]: `inlet` bangs a `samplerate~`, its output leaves by `outlet`, with `blocks` boxes
/// (each its own record) in the same canvas.
fn sub_inner(blocks: &str) -> String {
    format!(
        "#X obj 0 0 inlet;\n#X obj 0 0 samplerate~;\n#X obj 0 0 outlet;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        blocks
    )
}

/// `loadbang -> pd sub -> print K` (the sub-patch is the root's node 0).
const SUB_OUTER: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 print K;\n";
const SUB_WIRES: &str = "#X connect 1 0 0 0;\n#X connect 0 0 2 0;\n";

#[test]
fn prints_the_host_rate_at_every_rate() {
    for mode in PD_MODES {
        let p = simple("", "", mode);
        for sr in RATES {
            assert_eq!(
                floats(&p, sr),
                vec![("K".to_string(), (sr as f32).to_bits())],
                "{:?} at {}",
                mode,
                sr
            );
        }
    }
}

#[test]
fn the_class_check_passes_in_the_pd_modes_and_hvcc_keeps_its_route() {
    for mode in PD_MODES {
        let p = simple("", "", mode);
        assert!(
            check_lowered_classes(&desugar_gui(&p)).is_ok(),
            "{:?}",
            mode
        );
        // the renamed box: not a signal object, a queue plan
        let d = desugar_gui(&p);
        assert!(d.nodes.iter().any(is_pd_samplerate_box));
        assert!(d.nodes.iter().all(|n| n.name != "samplerate~"));
        assert!(ControlPlan::build(&d).expect("lowers").is_some());
    }
    // hvcc mode: libs/pd/samplerate~.pd on the queue, the box left as the front end made it (a renamed box would
    // not build there)
    let h = simple("", "", CompatMode::Hvcc);
    let d = desugar_gui(&h);
    assert!(d.nodes.iter().any(|n| n.name == "samplerate~"));
    assert!(!d.nodes.iter().any(is_pd_samplerate_box));
    assert!(check_lowered_classes(&h).is_ok());
    assert_eq!(printed(&h, 44100.0), 44100.0);
}

#[test]
fn an_argument_list_is_ignored() {
    for mode in PD_MODES {
        for args in [" 5", " foo", " 1 2 3", " 0"] {
            let p = simple(args, "", mode);
            assert_eq!(printed(&p, 96000.0), 96000.0, "{:?} `{}`", mode, args);
        }
    }
}

#[test]
fn the_output_is_a_value_like_any_float() {
    for mode in PD_MODES {
        // samplerate~ -> / 1000 -> print, and -> * 0.001 into a second print
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 samplerate~;\n#X obj 0 0 / 1000;\n#X obj 0 0 print K;\n\
             #X obj 0 0 * 0.001;\n#X obj 0 0 print M;\n#X obj 0 0 f;\n#X obj 0 0 print F;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n\
             #X connect 4 0 5 0;\n#X connect 1 0 6 1;\n#X connect 0 0 6 0;\n#X connect 6 0 7 0;\n",
            mode,
        );
        for sr in RATES {
            let sr32 = sr as f32;
            let got = floats(&p, sr);
            let want = |l: &str, v: f32| (l.to_string(), v.to_bits());
            assert!(
                got.contains(&want("K", sr32 / 1000.0)),
                "{:?}: {:?}",
                sr,
                got
            );
            assert!(
                got.contains(&want("M", sr32 * 0.001)),
                "{:?}: {:?}",
                sr,
                got
            );
            assert!(got.contains(&want("F", sr32)), "{:?}: {:?}", sr, got);
        }
    }
}

#[test]
fn several_and_repeated_bangs_each_print() {
    for mode in PD_MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X obj 0 0 samplerate~;\n#X obj 0 0 samplerate~;\n\
             #X obj 0 0 print A;\n#X obj 0 0 print B;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 2 0 4 0;\n\
             #X connect 3 0 5 0;\n",
            mode,
        );
        let got = floats(&p, 22050.0);
        let sr = 22050.0f32.to_bits();
        // trigger fires right to left
        assert_eq!(
            got,
            vec![("B".to_string(), sr), ("A".to_string(), sr)],
            "{:?}",
            mode
        );
    }
}

#[test]
fn only_a_bang_is_a_method() {
    for mode in PD_MODES {
        for (msg, what) in [
            ("1", "a float"),
            ("symbol foo", "a symbol"),
            ("1 2", "a list of floats"),
            ("foo 1", "an unknown selector"),
        ] {
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 samplerate~;\n#X obj 0 0 print K;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    msg
                ),
                mode,
            );
            let e = refusal(&p);
            assert!(
                e.contains(SAMPLERATE_NO_METHOD_REFUSAL) && e.contains("samplerate~"),
                "{:?} {}: {}",
                mode,
                what,
                e
            );
        }
        // a float from an object too
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 f 3;\n#X obj 0 0 samplerate~;\n#X obj 0 0 print K;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            mode,
        );
        assert!(
            refusal(&p).contains("control: `samplerate~` (node 2): takes a bang only"),
            "{:?}",
            mode
        );
        // a bang from a message box, a `t b`, and the empty list are bangs
        for src in ["#X msg 0 0 bang;\n", "#X obj 0 0 t b;\n"] {
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n{}#X obj 0 0 samplerate~;\n#X obj 0 0 print K;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    src
                ),
                mode,
            );
            assert_eq!(printed(&p, 48000.0), 48000.0, "{:?} {}", mode, src);
        }
        // a second inlet does not exist: refused by name
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 samplerate~;\n#X obj 0 0 print K;\n\
             #X connect 0 0 1 1;\n#X connect 1 0 2 0;\n",
            mode,
        );
        assert!(
            refusal(&p).contains("control: `samplerate~` (node 1): has no inlet but the first"),
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_sub_patch_with_a_block_that_keeps_the_rate_lowers() {
    for mode in PD_MODES {
        for blocks in [
            "",
            "#X obj 0 0 block~ 64 1 1;\n",
            "#X obj 0 0 block~ 64;\n",
            "#X obj 0 0 block~;\n",
            "#X obj 0 0 block~ 128 4 1 0;\n",
            "#X obj 0 0 block~ 64 1 0;\n",
            "#X obj 0 0 block~ 64 1 -2;\n",
        ] {
            let p = nested(SUB_OUTER, &sub_inner(blocks), SUB_WIRES, mode);
            assert_eq!(printed(&p, 44100.0), 44100.0, "{:?} `{}`", mode, blocks);
        }
    }
}

#[test]
fn the_block_factor_is_pds_product_over_the_canvas_chain() {
    for mode in PD_MODES {
        for (blocks, factor) in [
            ("#X obj 0 0 block~ 64 2 1;\n", 1.0f32),
            ("#X obj 0 0 block~ 64 1 2;\n", 2.0),
            ("#X obj 0 0 block~ 64 1 4;\n", 4.0),
            ("#X obj 0 0 block~ 64 1 0.5;\n", 0.5),
            ("#X obj 0 0 block~ 64 1 0.25;\n", 0.25),
            ("#X obj 0 0 block~ 64 1 8;\n", 8.0),
            ("#X obj 0 0 block~ 64 1 2.9;\n", 2.0),
        ] {
            // the arguments are `size overlap upsample`: the factor is the up-sampling (the overlap 2 above is
            // ignored)
            let p = nested(SUB_OUTER, &sub_inner(blocks), SUB_WIRES, mode);
            for sr in RATES {
                let want = ((sr as f32) * factor).to_bits();
                assert_eq!(
                    floats(&p, sr),
                    vec![("K".to_string(), want)],
                    "{:?} `{}` {}",
                    mode,
                    blocks,
                    sr
                );
            }
        }
    }
}

#[test]
fn a_block_in_an_owner_canvas_counts_and_one_in_a_sibling_does_not() {
    for mode in PD_MODES {
        // the root canvas's own `block~ 64 1 2` applies to the sub-patch's samplerate~
        let outer = format!("{}#X obj 0 0 block~ 64 1 2;\n", SUB_OUTER);
        let p = nested(&outer, &sub_inner(""), SUB_WIRES, mode);
        assert_eq!(printed(&p, 48000.0), 96000.0, "{:?} root block", mode);
        // and multiplies with the sub-patch's: 2 * 0.5 = 1 and 2 * 4 = 8
        for (inner_block, want) in [("block~ 64 1 0.5", 48000.0f32), ("block~ 64 1 4", 384000.0)] {
            let p = nested(
                &outer,
                &sub_inner(&format!("#X obj 0 0 {};\n", inner_block)),
                SUB_WIRES,
                mode,
            );
            assert_eq!(printed(&p, 48000.0), want, "{:?} {}", mode, inner_block);
        }
        // a block in the root does not count for a samplerate~ in the root of ... the same canvas: it does
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 samplerate~;\n#X obj 0 0 print K;\n#X obj 0 0 block~ 64 1 2;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            mode,
        );
        assert_eq!(printed(&p, 48000.0), 96000.0, "{:?} same canvas", mode);
        // the first block of a canvas only (Pd's `break`)
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 samplerate~;\n#X obj 0 0 print K;\n#X obj 0 0 block~ 64 1 2;\n\
             #X obj 0 0 block~ 64 1 4;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            mode,
        );
        assert_eq!(printed(&p, 48000.0), 96000.0, "{:?} first block", mode);
    }
}

#[test]
fn a_block_beside_the_canvas_or_below_it_does_not_count() {
    for mode in PD_MODES {
        // a samplerate~ in the root, a `block~ 64 1 2` inside a sub-patch of the root
        let p = pt(
            "#N canvas 0 0 300 200 sub 0;\n#X obj 0 0 block~ 64 1 2;\n#X restore 0 0 pd sub;\n\
             #X obj 0 0 loadbang;\n#X obj 0 0 samplerate~;\n#X obj 0 0 print K;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            mode,
        );
        assert_eq!(printed(&p, 48000.0), 48000.0, "{:?} child", mode);
        // two sub-patches: the block of one is not the other's
        let p = pt(
            "#N canvas 0 0 300 200 a 0;\n#X obj 0 0 block~ 64 1 2;\n#X restore 0 0 pd a;\n\
             #N canvas 0 0 300 200 b 0;\n#X obj 0 0 inlet;\n#X obj 0 0 samplerate~;\n#X obj 0 0 outlet;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd b;\n\
             #X obj 0 0 loadbang;\n#X obj 0 0 print K;\n#X connect 2 0 1 0;\n#X connect 1 0 3 0;\n",
            mode,
        );
        assert_eq!(printed(&p, 48000.0), 48000.0, "{:?} sibling", mode);
    }
}

#[test]
fn a_block_the_product_would_not_be_exact_for_is_refused_by_name() {
    for mode in PD_MODES {
        for blocks in [
            "#X obj 0 0 block~ 64 1 3;\n",
            "#X obj 0 0 block~ 64 1 0.3;\n",
            "#X obj 0 0 block~ foo 1 1;\n",
            "#X obj 0 0 block~ 64 1 bar;\n",
            "#X obj 0 0 block~ 64 1 1e12;\n",
        ] {
            let p = nested(SUB_OUTER, &sub_inner(blocks), SUB_WIRES, mode);
            let e = refusal(&p);
            assert!(
                e.starts_with("control: `samplerate~` (node 1048")
                    && e.contains(SAMPLERATE_BLOCK_REFUSAL)
                    && e.contains("`block~` (node 1048"),
                "{:?} `{}`: {}",
                mode,
                blocks,
                e
            );
        }
    }
}

#[test]
fn a_samplerate_less_patch_is_unchanged() {
    for mode in PD_MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 print K;\n#X obj 0 0 block~ 64 1 3;\n#X connect 0 0 1 0;\n",
            mode,
        );
        assert_eq!(lower_pd_samplerate(&p).nodes.len(), p.nodes.len());
        assert!(!has_raw_samplerate(&p));
        assert!(!has_raw_samplerate(&simple("", "", CompatMode::Hvcc)));
    }
}
