//! `vu` (vu.rs): the quantiser against a Rust model of libpd.a's `vu_float`, the ignore rule, the bang order, the
//! receive name, the draw-state messages, the refusals and hvcc mode's unchanged refusal. The renders against
//! libpd are the compliance suite's p237 rows (tests/cases/vanobj.mk).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
/// The saved record of a full `vu` (a receive name `rcv` in atom 2).
fn record(rcv: &str) -> String {
    format!("vu 15 120 {} empty -1 -8 0 10 #404040 #000000 1 0", rcv)
}

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// `loadbang` into the message boxes `msgs` (each into the left inlet of the `vu` box `vu`, or the right inlet
/// when it starts with `R `), the left outlet printed as `L`, the right one as `R`, an idle `r pin` into `sig~` into
/// `dac~` for the carrier.
fn patch(vu: &str, msgs: &[&str], mode: CompatMode) -> Patch {
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X obj 0 0 print L;\n#X obj 0 0 print R;\n\
         #X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n",
        vu
    );
    let mut wires = String::from(
        "#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
    );
    for (i, m) in msgs.iter().enumerate() {
        let (inlet, text) = match m.strip_prefix("R ") {
            Some(t) => (1, t),
            None => (0, *m),
        };
        body += &format!("#X msg 0 0 {};\n", text);
        wires += &format!(
            "#X connect 0 0 {} 0;\n#X connect {} 0 1 {};\n",
            7 + i,
            7 + i,
            inlet
        );
    }
    pt(&(body + &wires), mode)
}

fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The plan's prints as `label: atoms` on its reference machine (48 kHz, 4800 samples), in order.
fn prints(p: &Patch) -> Vec<String> {
    queue(p)
        .run(48000.0, 4800)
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
    ControlPlan::build(&desugar_gui(p))
        .expect_err("refused")
        .into_text()
}

/// Floats that exercise the rounding, the sign rule of `(int)` below -100.005 and the int range.
fn edge_floats() -> Vec<f32> {
    let mut v: Vec<f32> = vec![
        0.0,
        -0.0,
        0.004,
        0.005,
        0.006,
        -0.004,
        -0.005,
        -0.006,
        0.0049999,
        0.0050001,
        0.015,
        0.025,
        12.345,
        -12.345,
        -99.95,
        -99.9,
        -100.0,
        -100.004,
        -100.005,
        -100.006,
        -100.5,
        -101.0,
        -150.0,
        -1234.5678,
        0.5,
        1.5,
        2.5,
        0.125,
        0.375,
        1e7,
        -1e7,
        1e-3,
        1e-5,
        1e-7,
        123_456.79,
        1_000_000.0,
        16_777_216.0,
        21_474_735.0,
        21_474_736.0,
        21_474_737.0,
        21_474_740.0,
        21_474_826.0,
        21_474_836.0,
        3e7,
        -3e7,
        2.9e7,
        3.1e7,
        1e9,
        -1e9,
        1e30,
        -1e30,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        -f32::MIN_POSITIVE,
        3.4e-38,
    ];
    // Around every value that rounds at a hundredth boundary and at the int boundaries.
    for k in -2000i32..2000 {
        v.push(k as f32 / 200.0);
        v.push(k as f32 * 0.005);
        v.push(k as f32 * 0.01 + 0.005);
    }
    for k in 21_474_700i32..21_474_900 {
        v.push(k as f32);
        v.push(-(k as f32));
    }
    v
}

/// A deterministic sweep of f32 bit patterns (xorshift), every exponent.
fn sweep(n: usize) -> Vec<f32> {
    let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            f32::from_bits((s >> 16) as u32)
        })
        .collect()
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits()
        || (a == 0.0 && b == 0.0 && a.is_sign_positive() == b.is_sign_positive())
}

#[test]
fn model_is_pds_vu_float_on_known_values() {
    // Pd: 0.005f is just below 0.005, so it rounds to 0; 0.006 to 0.01; -0.005f is just above, to 0.
    assert_eq!(pd_vu_model(0.004), Some(0.0));
    assert_eq!(pd_vu_model(0.005), Some(0.0));
    assert_eq!(pd_vu_model(0.006), Some(0.01));
    assert_eq!(pd_vu_model(12.345), Some(12.35));
    assert_eq!(pd_vu_model(-99.95), Some(-99.95));
    // Past -100.005 the sum is negative and `(int)` truncates toward zero.
    assert_eq!(pd_vu_model(-150.0), Some(-149.99));
    // Out of the int range `cvttsd2si` is INT_MIN and the subtraction wraps.
    assert_eq!(pd_vu_model(3e7), Some(21_474_736.0));
    assert_eq!(pd_vu_model(-3e7), Some(21_474_736.0));
    assert_eq!(pd_vu_model(1e7), Some(1e7));
    assert_eq!(pd_vu_model(f32::NAN), None);
    assert_eq!(pd_vu_model(f32::INFINITY), None);
    assert_eq!(pd_vu_model(f32::NEG_INFINITY), None);
    assert_eq!(pd_vu_model(1e-40), None);
    assert_eq!(pd_vu_model(-1e-40), None);
    assert_eq!(pd_vu_model(0.0), Some(0.0));
}

/// The queue's quantiser equals the model on every edge input and a sweep of 300000 bit patterns.
#[test]
fn quantiser_equals_the_model() {
    let mut xs = edge_floats();
    xs.extend(sweep(300_000));
    let scale = vu_expr(VU_SCALE);
    let quant = vu_expr(VU_QUANT);
    for x in xs {
        let Some(want) = pd_vu_model(x) else { continue };
        let w = pdfold::eval_rt(&scale, &[x]);
        let got = pdfold::eval_rt(&quant, &[w]);
        assert!(
            same(got, want),
            "x = {:e} ({:#x}): got {} want {}",
            x,
            x.to_bits(),
            got,
            want
        );
    }
}

#[test]
fn bad_floats_are_the_ones_pd_ignores() {
    let bad = vu_expr(VU_BAD);
    let mut xs = edge_floats();
    xs.extend(sweep(100_000));
    xs.extend([
        f32::NAN,
        -f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1e-40,
        -1e-40,
        f32::from_bits(1),
        f32::from_bits(0x007f_ffff),
        f32::from_bits(0x0080_0000),
        f32::from_bits(0x8000_0001),
        f32::from_bits(0x7fc0_0001),
        f32::from_bits(0x7f80_0001),
    ]);
    for x in xs {
        let got = pdfold::eval_rt(&bad, &[x]) != 0.0;
        assert_eq!(got, pd_badfloat(x), "x = {:e} ({:#x})", x, x.to_bits());
        assert_eq!(pd_vu_model(x).is_none(), pd_badfloat(x));
    }
}

#[test]
fn bang_before_any_input_sends_peak_then_rms_of_minus_101() {
    for m in PD_MODES {
        let p = patch("vu", &["bang"], m);
        assert_eq!(prints(&p), ["R: -101", "L: -101"], "{:?}", m);
    }
}

#[test]
fn left_float_is_rounded_stored_and_sent_left() {
    for m in PD_MODES {
        let p = patch("vu", &["12.345", "bang", "0.006", "bang"], m);
        assert_eq!(
            prints(&p),
            ["L: 12.35", "R: -101", "L: 12.35", "L: 0.01", "R: -101", "L: 0.01"],
            "{:?}",
            m
        );
    }
}

#[test]
fn right_float_is_rounded_stored_and_sent_right() {
    for m in PD_MODES {
        let p = patch("vu", &["R -99.95", "bang", "R 3e7", "bang"], m);
        assert_eq!(
            prints(&p),
            [
                "R: -99.95",
                "R: -99.95",
                "L: -101",
                "R: 21474736",
                "R: 21474736",
                "L: -101"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn bad_floats_are_ignored_and_keep_the_state() {
    for m in PD_MODES {
        let p = patch("vu", &["1.5", "1e-40", "R 1e-40", "bang"], m);
        assert_eq!(prints(&p), ["L: 1.5", "R: -101", "L: 1.5"], "{:?}", m);
    }
}

/// `obj_list`: atom 1 goes to the right inlet first, then atom 0 to the float method; later atoms are dropped. A
/// list into the typed right inlet is `ft1` with its first atom.
#[test]
fn a_list_goes_to_the_inlets_in_pds_order() {
    for m in PD_MODES {
        let p = patch("vu", &["1.5 2.5 9", "R 3.5 4.5", "bang"], m);
        assert_eq!(
            prints(&p),
            ["R: 2.5", "L: 1.5", "R: 3.5", "R: 3.5", "L: 1.5"],
            "{:?}",
            m
        );
    }
}

/// `ft1 peak` into the left inlet is `vu_ft1` (atoms past the first ignored); without a float it is Pd's "Bad
/// arguments" error, and into the right inlet `inlet_wrong`'s, both refused.
#[test]
fn an_ft1_message_is_the_right_inlets_float() {
    for m in PD_MODES {
        let p = patch("vu", &["ft1 -10", "bang", "ft1 3.14159 7", "2"], m);
        assert_eq!(
            prints(&p),
            ["R: -10", "R: -10", "L: -101", "R: 3.14", "L: 2"],
            "{:?}",
            m
        );
        for msg in ["ft1", "ft1 foo", "R ft1 3"] {
            let e = refusal(&patch("vu", &[msg], m));
            assert!(e.contains(VU_NO_METHOD_REFUSAL), "{} -> {}", msg, e);
        }
    }
}

#[test]
fn draw_state_messages_are_no_ops() {
    for m in PD_MODES {
        let p = patch(
            "vu",
            &[
                "2",
                "size 10 20",
                "color 1 2 3",
                "label x",
                "scale 0",
                "bang",
            ],
            m,
        );
        assert_eq!(prints(&p), ["L: 2", "R: -101", "L: 2"], "{:?}", m);
    }
}

#[test]
fn a_receive_message_is_refused_naming_vu_and_receive() {
    for m in PD_MODES {
        let e = refusal(&patch("vu", &["receive foo"], m));
        assert!(e.contains("`vu`") && e.contains("`receive`"), "{}", e);
        assert!(e.contains(VU_RECEIVE_REFUSAL), "{}", e);
    }
}

#[test]
fn a_message_vu_has_no_method_for_is_refused() {
    for m in PD_MODES {
        for msg in ["set 3", "symbol foo", "1 foo", "foo 1"] {
            let e = refusal(&patch("vu", &[msg], m));
            assert!(e.contains("`vu`"), "{} -> {}", msg, e);
        }
        // A bang into the typed right inlet is `inlet_wrong`'s post (src/m_obj.c), lowered as the print it is.
        assert_eq!(
            prints(&patch("vu", &["R bang"], m)),
            vec!["error: inlet: expected 'float' but got 'bang'".to_string()]
        );
    }
}

#[test]
fn a_full_record_is_read_and_an_empty_receive_name_is_none() {
    let n = |s: &str| {
        let p = patch(s, &[], CompatMode::Pdlang);
        pd_vu_receive_name(p.node(NodeId::new(1)).unwrap())
    };
    assert_eq!(n("vu"), None);
    assert_eq!(n(&record("empty")), None);
    assert_eq!(n(&record("meter")), Some("meter".to_string()));
    assert_eq!(n(&record("42")), Some("42".to_string()));
    // A record `vu_new` does not read (too few atoms) leaves every default.
    assert_eq!(n("vu 15 120 meter empty"), None);
}

#[test]
fn a_receive_name_makes_the_box_a_receiver() {
    for m in PD_MODES {
        let body = format!(
            "#X obj 0 0 loadbang;\n#X msg 0 0 -4.567;\n#X obj 0 0 s meter;\n#X obj 0 0 {};\n\
             #X obj 0 0 print L;\n#X obj 0 0 print R;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n\
             #X obj 0 0 dac~;\n#X msg 0 0 bang;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n\
             #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 0 0 9 0;\n#X connect 9 0 2 0;\n",
            record("meter")
        );
        let p = pt(&body, m);
        assert_eq!(prints(&p), ["L: -4.57", "R: -101", "L: -4.57"], "{:?}", m);
    }
}

#[test]
fn a_vu_between_two_objects() {
    for m in PD_MODES {
        let body = "#X obj 0 0 loadbang;\n#X msg 0 0 0.4567;\n#X obj 0 0 f;\n#X obj 0 0 vu;\n\
                    #X obj 0 0 + 1;\n#X obj 0 0 print sum;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n\
                    #X obj 0 0 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                    #X connect 4 0 5 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n";
        let p = pt(body, m);
        assert_eq!(prints(&p), ["sum: 1.46"], "{:?}", m);
    }
}

/// hvcc has no `vu`: its refusal text is the class check's, connected or not.
#[test]
fn hvcc_mode_keeps_the_refusal_byte_for_byte() {
    let want = "control: `vu` (node 1): class `vu` is not lowered by pdlang; hvcc rejects it too (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"vu\")";
    let connected = patch("vu", &["1"], CompatMode::Hvcc);
    assert_eq!(
        check_lowered_classes_env(&connected, false, false).map_err(Diag::into_text),
        Err(want.to_string())
    );
    let bare = pt("#X obj 0 0 loadbang;\n#X obj 0 0 vu;\n", CompatMode::Hvcc);
    assert_eq!(
        check_lowered_classes_env(&bare, false, false).map_err(Diag::into_text),
        Err(want.to_string())
    );
    for p in [&connected, &bare] {
        for m in PD_MODES {
            let mut q = p.clone();
            q.compat = m;
            assert_eq!(check_lowered_classes_env(&q, false, false), Ok(()));
        }
    }
}
