//! A delay line a cut tick writes in its first segment (`plan_lines`) whose `delwrite~` input holds a `vd~` of another
//! line, in a sub-patch, where the delay reads and writes run in the per-graph order (`abi.rs` `emit_block_loop`,
//! `DelayPlan::hv_seq`). Segment 0 evaluates the moved line's input and the `vd~` under it; a later segment that reads
//! that input takes it from a tap, and its place for the `vd~` in the order finds nothing to evaluate below the tapped
//! node (`find_unmemoised`): evaluating the `vd~` again would read the message-driven leaves only segment 0 seeds.
use super::sigctl_tests::{assert_same, lower, MODES};

/// rev3~'s shape (Pd's `extra/rev3~.pd`, an early reflection): `osc~ 220 -> @U -> dac~` left; `pd sub` right. In
/// `pd sub`: `loadbang -> [3( -> phasor~ -> *~ 10 -> +~ 2 -> vd~ m` (a modulated delay time), `osc~ 440 -> delwrite~ m
/// 100`; `vd~ m -> *~ 0.5` (`x`) into `delwrite~ l 100` and the outlet's `+~`, whose right inlet is `delread~ l 1`. The
/// `delread~` is created first, so Pd sorts its writer before it: the read is in the same tick, and the cut writes line
/// `l` in segment 0. The output reads `x` beside the read, so the last segment takes `x` from a tap.
const SHAPE: &str = "#X obj 10 10 osc~ 220;\n#X obj 10 40 @U;\n#X obj 10 70 dac~;\n\
     #N canvas 0 0 450 300 sub 0;\n\
     #X obj 10 10 delread~ l 1;\n#X obj 10 40 vd~ m;\n#X obj 10 70 loadbang;\n#X msg 10 100 3;\n\
     #X obj 10 130 phasor~;\n#X obj 10 160 *~ 10;\n#X obj 10 190 +~ 2;\n#X obj 10 220 osc~ 440;\n\
     #X obj 10 250 delwrite~ m 100;\n#X obj 10 280 *~ 0.5;\n#X obj 10 310 delwrite~ l 100;\n#X obj 10 340 +~;\n\
     #X obj 10 370 outlet~;\n\
     #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 1 0;\n\
     #X connect 7 0 8 0;\n#X connect 1 0 9 0;\n#X connect 9 0 10 0;\n#X connect 9 0 11 0;\n#X connect 0 0 11 1;\n\
     #X connect 11 0 12 0;\n\
     #X restore 10 100 pd sub;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 2 1;\n";

#[test]
fn a_moved_line_over_a_vd_builds_and_renders_the_patch_without_the_unit() {
    for mode in MODES {
        let unit = format!(
            "#N canvas 0 0 450 300 12;\n{}",
            SHAPE.replace("@U", super::COPY_UNIT)
        );
        lower(&unit, mode).expect("builds");
    }
    assert_same(SHAPE, 200);
}
