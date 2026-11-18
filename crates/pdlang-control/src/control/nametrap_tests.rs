//! The fed-name ordering trap (backlog ff49ef57). A libpd / pdlang-mode patch may carry a run-time name switch (a
//! nameless `send` / `value`, a `;` target `$k`, an `array` / `text` client name inlet; symvals.rs
//! [`super::symvals::pd_name_switches`]) together with a `text` client or a `makefilename`. Two things must hold:
//!
//! * the queue's interval analysis bounds an input it can bound (a counter into a `makefilename`) even when the
//!   same patch writes a `text` with `text insert`. The write copies line slots (a dynamic-index `StoreAt`, then a
//!   plain `Store` / `Load` shift); before the fix those cells drove the queue's interval analysis (Rule I,
//!   `range_facts`) into a widening oscillation that never settled, so the rule gave up and every `makefilename`
//!   input went open -- the bounded counter was refused with
//!   [`super::symvals::makefilename::PD_MKFN_OPEN_REFUSAL`]. The `StoreAt` spans are wild now (range.rs), so the
//!   analysis settles and the counter keeps its bound.
//! * the plan routing (plan.rs) runs the `text` and `makefilename` branches for a name-switch patch too, so a
//!   `text` client's own shape refusal names the `text`, not a misleading reason.
//!
//! The renders against libpd are the `vanobj-pd` leg's p207 probes (harness/testdata/nametrap-cycle207/probes).
use super::super::*;
use super::symvals::makefilename::PD_MKFN_OPEN_REFUSAL;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 900 700 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(p))
}

/// A counter on a metro (mod 3), a `makefilename p207a%d` over it (node 6) naming the readers, a constant-named
/// `text insert p207a0 1` that writes (shifts the text's line slots), and the readers `readers` (each `TEXT`
/// written without `#X `, its rightmost inlet the name) fed the made name; a `sig~` carrier keeps the patch a
/// signal patch. The counter is bounded to `[0, 2]`, so the made name is one of `p207a0 .. p207a2`. The insert is
/// node 16; the readers are nodes 17.. . `inlets` gives each reader's name inlet.
fn insert_patch(readers: &[(&str, usize)]) -> String {
    let mut s = String::from(
        "#X obj 20 20 loadbang;\n#X obj 20 50 metro 9;\n#X obj 20 80 f;\n#X obj 20 110 + 1;\n\
         #X obj 20 140 mod 3;\n#X obj 20 170 t b f f;\n#X obj 20 200 makefilename p207a%d;\n\
         #X obj 400 20 sig~;\n#X obj 400 50 *~ 0.01;\n#X obj 400 80 dac~;\n\
         #X obj 300 20 text define -k p207a0;\n#A set 1 2 \\; a 3 \\, 4 \\;;\n\
         #X obj 300 50 text define -k p207a1;\n#A set 10 20 30 \\; b \\;;\n\
         #X obj 300 80 text define -k p207a2;\n#A set 100 \\; c d \\; 7 \\;;\n\
         #X obj 20 260 text insert p207a0 1;\n",
    );
    for (r, _) in readers {
        s.push_str(&format!("#X obj 20 290 {};\n", r));
    }
    // the metro -> counter -> mod -> trigger spine, the carrier, and the constant-named insert fed the counter
    s.push_str(
        "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 2 6 0;\n\
         #X connect 2 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 8 0 9 1;\n\
         #X connect 5 1 16 0;\n",
    );
    for (i, (_, ni)) in readers.iter().enumerate() {
        let node = 17 + i;
        s.push_str(&format!("#X connect 6 0 {} {};\n", node, ni)); // made name -> reader name inlet
        s.push_str(&format!("#X connect 5 0 {} 0;\n", node)); // the bang -> reader inlet 0
    }
    s
}

/// A constant-named `text insert` that writes (its line shift) beside a counter-driven `makefilename` naming the
/// readers `text size` / `text delete`, in one patch. Before the fix the insert's shift (a dynamic-index `StoreAt`
/// then a plain `Store` / `Load` copy, the line count growing each tick) drove the interval analysis into a
/// widening oscillation, the queue's Rule I (`range_facts`) gave up, and the bounded counter into the
/// `makefilename` was wrongly refused as an open input. It lowers now.
#[test]
fn a_run_time_name_insert_beside_a_reader_lowers() {
    for mode in PD_MODES {
        let body = insert_patch(&[("text size p207a0", 1)]);
        let r = build(&pt(&body, mode));
        assert!(
            r.is_ok() && r.as_ref().unwrap().is_some(),
            "{:?}: want a plan, got {:?}",
            mode,
            r
        );
    }
}

/// A constant-named `text insert` fed the counter, beside a counter-driven `makefilename snd%d` whose made name
/// goes to a nameless `send` (a send-name switch): both fed-name features and a written text in one patch, each
/// supported. The counter stays bounded, so the send's id set is `snd0 .. snd2`.
#[test]
fn a_constant_name_insert_keeps_a_makefilename_send_bound() {
    for mode in PD_MODES {
        // nodes: 0 loadbang, 1 metro, 2 f, 3 + 1, 4 mod 3, 5 t b f f, 6 makefilename snd%d, 7 s (nameless),
        // 8 r snd0, 9 print, 10 text define buf0, 11 text insert buf0 0, 12 sig~, 13 *~ 0.01, 14 dac~.
        let body = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 9;\n#X obj 20 80 f;\n#X obj 20 110 + 1;\n\
                    #X obj 20 140 mod 3;\n#X obj 20 170 t b f f;\n#X obj 20 200 makefilename snd%d;\n\
                    #X obj 20 230 s;\n#X obj 160 200 r snd0;\n#X obj 160 230 print r0;\n\
                    #X obj 300 20 text define -k buf0;\n#A set 1 2 \\; 3 \\;;\n\
                    #X obj 20 260 text insert buf0 0;\n\
                    #X obj 400 20 sig~;\n#X obj 400 50 *~ 0.01;\n#X obj 400 80 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                    #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 2 6 0;\n#X connect 6 0 7 1;\n\
                    #X connect 5 1 7 0;\n#X connect 8 0 9 0;\n#X connect 5 1 11 0;\n\
                    #X connect 2 0 12 0;\n#X connect 12 0 13 0;\n#X connect 13 0 14 0;\n#X connect 13 0 14 1;\n";
        let r = build(&pt(body, mode));
        assert!(
            r.is_ok() && r.as_ref().unwrap().is_some(),
            "{:?}: want a plan, got {:?}",
            mode,
            r
        );
    }
}

/// The bug it fixes: the refused patch used `PD_MKFN_OPEN_REFUSAL` before the fix. This test pins that the
/// `makefilename` open refusal still exists for a GENUINELY open input (the counter fed with no `mod`), so the fix
/// did not weaken it.
#[test]
fn a_genuinely_open_makefilename_input_is_still_refused() {
    for mode in PD_MODES {
        // the counter drives the readers' made name with no `mod`: its id range is unbounded, Pd posts, and the
        // open refusal is correct and kept.
        let body = insert_patch(&[("text size p207a0", 1)]).replace("mod 3", "f"); // unbounded counter
        let e = build(&pt(&body, mode)).expect_err("open");
        assert!(e.contains(PD_MKFN_OPEN_REFUSAL), "{:?}: {}", mode, e);
    }
}

/// The ordering half of the trap (backlog ff49ef57 point 2): a patch with a name switch (a nameless `send`) AND a
/// `text` client whose shape is refused must get the `text` client's own refusal, not a reason that describes the
/// switch. plan.rs runs the `text` branch before the `pd_name_switches` fallthrough now. Here a `text set` is fed
/// a float on its field-number inlet (its third), which `text set` does not lower.
#[test]
fn a_name_switch_with_a_bad_text_client_names_the_text() {
    for mode in PD_MODES {
        // nodes: 0 loadbang, 1 metro, 2 f, 3 + 1, 4 mod 3, 5 t b f f, 6 makefilename snd%d, 7 s (nameless switch),
        // 8 text define buf0, 9 text set buf0 (field inlet 2 fed), 10 f (the field number), 11 sig~, 12 *~, 13 dac~.
        let body = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 9;\n#X obj 20 80 f;\n#X obj 20 110 + 1;\n\
                    #X obj 20 140 mod 3;\n#X obj 20 170 t b f f;\n#X obj 20 200 makefilename snd%d;\n\
                    #X obj 20 230 s;\n#X obj 300 20 text define -k buf0;\n#A set 1 2 \\; 3 \\;;\n\
                    #X obj 20 260 text set buf0;\n#X obj 160 230 f 2;\n\
                    #X obj 400 20 sig~;\n#X obj 400 50 *~ 0.01;\n#X obj 400 80 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                    #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 2 6 0;\n#X connect 6 0 7 1;\n\
                    #X connect 5 1 7 0;\n#X connect 5 1 10 0;\n#X connect 5 0 9 0;\n#X connect 10 0 9 2;\n\
                    #X connect 2 0 11 0;\n#X connect 11 0 12 0;\n#X connect 12 0 13 0;\n#X connect 12 0 13 1;\n";
        let e = build(&pt(body, mode)).expect_err("a text refusal");
        assert!(
            e.contains("text") && e.contains("field-number inlet"),
            "{:?}: want the `text set` field refusal, got {}",
            mode,
            e
        );
    }
}
