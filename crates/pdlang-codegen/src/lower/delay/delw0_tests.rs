//! A `delwrite~` with no delay time, or with 0 or a negative one: Pd's one-sample line in the pd modes
//! (`delwrite_args_pd`, d_delay.c:39-44 and 195-197), hvcc mode's two refusals unchanged.

use super::*;
use pdlang_front::pdparse::CompatMode;

/// `osc~ 300` into `delwrite~ a <w>`, `delread~ a 5` to both dac~ inlets.
fn root(w: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 150 20 delwrite~ a{};\n\
         #X obj 280 20 delread~ a 5;\n#X obj 410 20 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
        w
    )
}

/// [`root`]'s line inside a `[pd dl]` sub-patch with a `block~ 32`, its reader to an `outlet~` into the dac~.
fn sub32(w: &str) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#N canvas 0 22 450 300 dl 0;\n\
         #X obj 20 20 inlet~;\n#X obj 200 20 block~ 32;\n#X obj 20 60 delwrite~ b{};\n\
         #X obj 150 100 delread~ b 5;\n#X obj 150 260 outlet~;\n#X connect 0 0 2 0;\n\
         #X connect 3 0 4 0;\n#X restore 20 60 pd dl;\n#X obj 20 200 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        w
    )
}

fn plan_in(text: &str, compat: CompatMode) -> Result<DelayPlan, Diag> {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = compat;
    DelayPlan::build(&p)
}

/// The three short forms: no delay time, 0 ms, -5 ms.
const SHORT: [&str; 3] = ["", " 0", " -5"];

#[test]
fn a_short_delwrite_is_pds_one_sample_line_at_48k() {
    for compat in [CompatMode::Libpd, CompatMode::Pdlang] {
        for w in SHORT {
            let plan = plan_in(&root(w), compat)
                .unwrap_or_else(|e| panic!("`delwrite~ a{}` ({:?}): {}", w, compat, e));
            let t = &plan.tables[0];
            assert!(t.pd, "`delwrite~ a{}` is a pd-mode line", w);
            assert_eq!(t.bs, 64);
            // nsamps = max(1, ms * 48) = 1, rounded up to 4, plus the block: c_n = 68.
            assert_eq!(pd_cn_bs(48000.0, t.wms, t.bs), 4 + 64, "`delwrite~ a{}`", w);
            assert_eq!(pd_cn_at(44100.0, t.wms), 4 + 64);
            assert_eq!(pd_cn_at(96000.0, t.wms), 4 + 64);
            // A 5 ms reader clamps to the line: 4 samples after the writer, the whole c_n before it.
            assert_eq!(pd_delay_samples(48000.0, 5.0, t.wms, true), 4);
            assert_eq!(pd_delay_samples(48000.0, 5.0, t.wms, false), 68);
            assert_eq!(pd_delay_samples(48000.0, 0.0, t.wms, true), 0);
        }
    }
}

#[test]
fn a_short_delwrite_in_a_block_32_canvas_is_one_sample_plus_32() {
    for compat in [CompatMode::Libpd, CompatMode::Pdlang] {
        for w in SHORT {
            let plan = plan_in(&sub32(w), compat)
                .unwrap_or_else(|e| panic!("`delwrite~ b{}` ({:?}): {}", w, compat, e));
            let t = &plan.tables[0];
            assert!(t.pd);
            assert_eq!(t.bs, 32, "`delwrite~ b{}` runs at block 32", w);
            assert_eq!(pd_cn_bs(48000.0, t.wms, t.bs), 4 + 32, "`delwrite~ b{}`", w);
            assert_eq!(pd_delay_samples_bs(48000.0, 5.0, t.wms, true, 32), 4);
        }
    }
}

#[test]
fn the_short_delwrite_keeps_its_ms_as_written() {
    let ms = |w: &str| plan_in(&root(w), CompatMode::Libpd).unwrap().tables[0].wms;
    assert_eq!(ms("").to_bits(), 0.0f32.to_bits());
    assert_eq!(ms(" 0").to_bits(), 0.0f32.to_bits());
    assert_eq!(ms(" -5").to_bits(), (-5.0f32).to_bits());
    // A positive delay time is unchanged by the pd-mode path.
    assert_eq!(ms(" 58.6435").to_bits(), 58.6435f32.to_bits());
}

#[test]
fn hvcc_mode_keeps_both_refusals() {
    let err = |text: &str| match plan_in(text, CompatMode::Hvcc) {
        Ok(_) => panic!("expected a refusal for:\n{}", text),
        Err(e) => e,
    };
    assert_eq!(
        err(&root("")).text(),
        "delwrite~ (node 1) has no delay time: `delwrite~ <name> <ms>` is required (hvcc's \
         defaults are not verified)"
    );
    assert_eq!(
        err(&root(" 0")).text(),
        "delwrite~ (node 1) delay time 0 ms must be a positive finite number (unverified \
         otherwise)"
    );
    assert_eq!(
        err(&root(" -5")).text(),
        "delwrite~ (node 1) delay time -5 ms must be a positive finite number (unverified \
         otherwise)"
    );
}

#[test]
fn the_pd_modes_keep_the_other_delwrite_refusals() {
    for compat in [CompatMode::Libpd, CompatMode::Pdlang] {
        let err = |w: &str| match plan_in(&root(w), compat) {
            Ok(_) => panic!("expected a refusal for `delwrite~ a{}`", w),
            Err(e) => e,
        };
        // A delay time past f32's range is infinite: refused.
        assert_eq!(
            err(" 1e40").text(),
            "delwrite~ (node 1) delay time inf ms is not finite"
        );
        assert!(err(" x").text().contains("delay time `x` is not a number"));
        assert!(err(" 10 1").text().contains("takes exactly two args"));
        assert!(err(" 0 1").text().contains("takes exactly two args"));
    }
}
