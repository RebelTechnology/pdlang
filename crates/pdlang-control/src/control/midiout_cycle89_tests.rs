//! Cycle 89 (w2-midiout): B99 (a) `midiout` and B99 (c) a user `[s __hv_<x>out @hv_param]` of a list (quotes
//! 35ea9b65:harness/evidence/midiout-cycle89/hvcc_quotes89.txt MO01-MO17). The traces are hvcc's test_midi_out.cpp text for the
//! same patch (the forms probes f87_mo*; pdlang's own matches are the hvfmidi suite rows, tests/cases/hvfmidi.mk, the
//! host sends in the trace vs hvcc's own C). These tests pin the plan each
//! rule builds and the text of every shape that stays refused.

use super::midiin_tests::events;
use super::*;
// Cycle 112 (D1, rule D112): these tests check hvcc's output, so they parse in hvcc mode explicitly.
use crate::pdparse::parse_patch_hvcc as parse_patch;

const HEAD: &str = "#N canvas 0 0 100 100 10;\n";

fn parse(pd: &str) -> Patch {
    parse_patch(&format!("{}{}", HEAD, pd)).expect("parses")
}
fn plan(pd: &str) -> QueuePlan {
    ControlPlan::build(&parse(pd))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan")
}
fn err(pd: &str) -> String {
    ControlPlan::build(&parse(pd)).expect_err("refused")
}
fn hash(n: &str) -> String {
    format!("{:08x}", hv_hash_str(n))
}

/// The host output calls and prints of a run, in test_midi_out.cpp's text: `midiout: <byte>` is the hook's line for
/// `__hv_midiout` (element 0 only, `%.0f`); the port send prints nothing there, so it is shown as `port: ...` here to
/// pin what the host is called with; every float of any other send is shown as the atoms the host gets.
fn trace(q: &QueuePlan, ev: &str) -> Vec<String> {
    q.run_host(48000.0, &events(ev))
        .0
        .into_iter()
        .map(|(ts, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::Bang => "bang".into(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            let name = match l.strip_prefix(HOST_SEND_LABEL) {
                Some(h) => match u32::from_str_radix(h, 16).unwrap() {
                    0x6511_DE55 => "midiout".to_string(),
                    0x1657_07E4 => "port".to_string(),
                    0x0D1D_4AC2 => "noteout".to_string(),
                    0xE5E2_A040 => "ctlout".to_string(),
                    0x8753_E39E => "pgmout".to_string(),
                    x => format!("send {:08x}", x),
                },
                None => l,
            };
            format!(
                "[@ {:.3}] {}: {}",
                ts as f64 * 1000.0 / 48000.0,
                name,
                s.join(" ")
            )
        })
        .collect()
}
/// Only the lines of one name (the loadbang instant orders the port send and the patch's own loadbang by hvcc's init
/// order, which these tests do not pin).
fn only(t: &[String], name: &str) -> Vec<String> {
    let p = format!("] {}: ", name);
    t.iter().filter(|l| l.contains(&p)).cloned().collect()
}

/// Rule (MO04 / MO15): the two sends' identities are hvcc's, and they are host OUTPUT sends (not host parameters).
#[test]
fn midiout_send_hashes_and_host_sends() {
    assert_eq!(hv_hash_str("__hv_midiout"), 0x6511_DE55);
    assert_eq!(hv_hash_str("__hv_midioutport"), 0x1657_07E4);
    assert!(MIDI_OUT_CLASSES.contains(&"midiout"));
    for n in ["__hv_midiout", "__hv_midioutport"] {
        assert!(
            MIDI_OUT_SENDS
                .iter()
                .any(|(m, k)| *m == n && *k == HOST_SEND_ANY),
            "{}",
            n
        );
    }
    // MO15: hvcc drops both from the out parameters, so a user send to one is no descriptor entry.
    let p = parse("#X obj 0 0 loadbang;\n#X msg 0 30 144;\n#X obj 0 60 s __hv_midiout @hv_param;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    assert!(host_params(&p).unwrap().is_none());
}

/// Rule (MO02 MO10 MO11, forms f87_mo01 mo02 mo04 mo05): the data inlet reaches `s __hv_midiout` directly, so a
/// float, each message of a `,` list, a bang and the extremes are ONE host call each, with the message as it arrives.
#[test]
fn data_inlet_passes_the_message_unchanged() {
    let one = |msg: &str| {
        plan(&format!(
            "#X obj 0 0 midiout;\n#X obj 0 30 loadbang;\n#X msg 0 60 {};\n#X connect 1 0 2 0;\n#X connect 2 0 0 0;\n",
            msg
        ))
    };
    let t = |q: &QueuePlan| only(&trace(q, "process 1\n"), "midiout");
    assert_eq!(t(&one("144")), ["[@ 0.000] midiout: 144"]);
    assert_eq!(
        t(&one("144 \\, 60 \\, 100")),
        [
            "[@ 0.000] midiout: 144",
            "[@ 0.000] midiout: 60",
            "[@ 0.000] midiout: 100"
        ]
    );
    // mo04: the values are passed unrounded and unclamped.
    assert_eq!(
        t(&one("255 \\, 256 \\, -1 \\, 1.5")),
        [
            "[@ 0.000] midiout: 255",
            "[@ 0.000] midiout: 256",
            "[@ 0.000] midiout: -1",
            "[@ 0.000] midiout: 1.5"
        ]
    );
    // mo05: a bang reaches the hook (it reads 0, MO07): the host is called with no floats.
    assert_eq!(t(&one("bang")), ["[@ 0.000] midiout: "]);
    // mo03: a LIST of 3 bytes is ONE call with 3 floats (the hook reads element 0 only, MO05; a receiver gets all 3).
    let q = one("144 60 100");
    assert_eq!(t(&q), ["[@ 0.000] midiout: 144 60 100"]);
}

/// Rule (MO02 MO12 MO13, forms f87_mo07-mo10 mo12 mo13-mo15): the port is `[f $1]` -> `s __hv_midioutport`: once at
/// init (the creation argument, 0 without one, a further argument is never read) and for every message into the port
/// inlet (a float, the WHOLE list, a bang = the stored value); the data stays on its own send.
#[test]
fn port_goes_out_at_init_and_on_the_port_inlet() {
    let port = |args: &str, msgs: &str| {
        plan(&format!(
            "#X obj 0 0 midiout{};\n#X obj 0 30 loadbang;\n{}",
            args, msgs
        ))
    };
    let t = |q: &QueuePlan| only(&trace(q, "process 1\n"), "port");
    assert_eq!(t(&port("", "")), ["[@ 0.000] port: 0"]);
    assert_eq!(t(&port(" 3", "")), ["[@ 0.000] port: 3"]);
    assert_eq!(t(&port(" -2.5", "")), ["[@ 0.000] port: -2.5"]);
    // mo12: only $1 is read (BF-29 for `midiout`).
    assert_eq!(t(&port(" 3 5", "")), ["[@ 0.000] port: 3"]);
    // mo13: the port inlet, after the init send.
    let q = port(
        "",
        "#X msg 0 60 7;\n#X connect 1 0 2 0;\n#X connect 2 0 0 1;\n",
    );
    assert_eq!(t(&q), ["[@ 0.000] port: 0", "[@ 0.000] port: 7"]);
    // mo14: a list passes whole (hvcc's `[f $1]` forwards the message it got, MO12).
    let q = port(
        "",
        "#X msg 0 60 7 8;\n#X connect 1 0 2 0;\n#X connect 2 0 0 1;\n",
    );
    assert_eq!(t(&q), ["[@ 0.000] port: 0", "[@ 0.000] port: 7 8"]);
    // mo15: a bang sends the stored value again.
    let q = port(
        " 3",
        "#X msg 0 60 bang;\n#X connect 1 0 2 0;\n#X connect 2 0 0 1;\n",
    );
    assert_eq!(t(&q), ["[@ 0.000] port: 3", "[@ 0.000] port: 3"]);
    // the port send is not a `midiout` hook line.
    assert!(only(&trace(&q, "process 1\n"), "midiout").is_empty());
}

/// Rule (MO10, forms f87_mo20 mo03): an extern send calls the host FIRST, then the in-patch receivers of its name,
/// which get the whole list.
#[test]
fn hook_first_then_the_user_receiver() {
    let q = plan("#X obj 0 0 midiout;\n#X obj 150 0 r __hv_midiout;\n#X obj 280 0 print r;\n#X obj 410 0 loadbang;\n#X msg 540 0 144 60 100;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 0 0;\n");
    assert_eq!(
        only(&trace(&q, "process 1\n"), "midiout"),
        ["[@ 0.000] midiout: 144 60 100"]
    );
    let t = trace(&q, "process 1\n");
    let hook = t.iter().position(|l| l.contains("] midiout: ")).unwrap();
    let recv = t
        .iter()
        .position(|l| l.contains("] r: 144 60 100"))
        .unwrap();
    assert!(hook < recv, "{:?}", t);
}

/// Rule (MO02, forms f87_mo23 mo24): host MIDI input through `midiin` -> `midiout`: one call per byte at the
/// message's timestamp (a delayed one at its own).
#[test]
fn midi_thru_midiin_to_midiout() {
    let q = plan("#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X connect 0 0 1 0;\n");
    let ev = format!(
        "send {h} 0 144 0\nsend {h} 0 60 0\nsend {h} 0 100 0\nsend {h} 10 128 0\nprocess 1024\n",
        h = hash("__hv_midiin")
    );
    assert_eq!(
        only(&trace(&q, &ev), "midiout"),
        [
            "[@ 0.000] midiout: 144",
            "[@ 0.000] midiout: 60",
            "[@ 0.000] midiout: 100",
            "[@ 10.000] midiout: 128"
        ]
    );
}

/// Rule: two `midiout`s fed by one `[t a a]` call the host right to left, a port change between two bytes is
/// ordered with them (f87_mo17 and the harness probes).
#[test]
fn two_midiouts_and_a_port_change_between_two_bytes() {
    let q = plan("#X obj 0 0 loadbang;\n#X obj 0 30 t a a;\n#X msg 0 60 144;\n#X obj 0 90 midiout 1;\n#X obj 90 90 midiout 2;\n#X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 4 0;\n");
    // the two data calls (the same patch is f87_mo17 with one message box).
    assert_eq!(
        only(&trace(&q, "process 1\n"), "midiout"),
        ["[@ 0.000] midiout: 144", "[@ 0.000] midiout: 144"]
    );
    let q = plan("#X obj 0 0 midiout;\n#X obj 0 30 loadbang;\n#X msg 0 60 144 \\, 5 1 \\, 60;\n#X connect 1 0 2 0;\n#X connect 2 0 0 0;\n");
    // a message box `144, 5 1, 60`: three messages, in order (the middle one is a 2-float list).
    assert_eq!(
        only(&trace(&q, "process 1\n"), "midiout"),
        [
            "[@ 0.000] midiout: 144",
            "[@ 0.000] midiout: 5 1",
            "[@ 0.000] midiout: 60"
        ]
    );
}

/// Refusals name the shape: a symbol (or a mixed message) into the data inlet, a symbol creation argument, a symbol
/// into the port inlet; each text is the true cause (hvcc's hook reads element 0 as a float whatever its type). These
/// are hvcc mode's: the pd modes post Pd's errors for a symbol selector and a symbol into the port and build
/// (`midiout_tests.rs`, `pd_midiout_posts_no_method_for_a_symbol_selector`, `pd_midiout_port_posts_inlet_wrong_...`).
#[test]
fn refusals_name_the_missing_shape() {
    let e = err("#X obj 0 0 midiout;\n#X obj 0 30 loadbang;\n#X msg 0 60 foo;\n#X connect 1 0 2 0;\n#X connect 2 0 0 0;\n");
    assert!(
        e.contains(HOST_SEND_ANY_SHAPE_REFUSAL) && e.contains("(inside `midiout`"),
        "{}",
        e
    );
    let e = err("#X obj 0 0 midiout;\n#X obj 0 30 loadbang;\n#X msg 0 60 60 foo;\n#X connect 1 0 2 0;\n#X connect 2 0 0 0;\n");
    assert!(e.contains(HOST_SEND_ANY_SHAPE_REFUSAL), "{}", e);
    let e = err("#X obj 0 0 midiout foo;\n");
    assert!(
        e.contains(QUEUE_ARGS_REFUSAL) && e.contains("is not a finite number"),
        "{}",
        e
    );
    let e = err("#X obj 0 0 midiout;\n#X obj 0 30 loadbang;\n#X msg 0 60 foo;\n#X connect 1 0 2 0;\n#X connect 2 0 0 1;\n");
    assert!(e.contains(QUEUE_VALUE_REFUSAL), "{}", e);
    // The six other MIDI output objects keep BF-29's refusal of an extra creation argument (B78): not this cycle.
    let e = err("#X obj 0 0 ctlout 1 2 3;\n");
    assert!(
        e.contains(QUEUE_ARGS_REFUSAL) && e.contains("at most 2"),
        "{}",
        e
    );
}

/// Rule (B99 (c), MO05 MO10, forms f87_no32 pt32 tc32 bd32 pg32 ct33): a user `[s __hv_<x>out @hv_param]` with no MIDI
/// object is a host output call, a list of at least as many floats as the hook reads passes (it reads the first ones),
/// a shorter one aborts hvcc's run and stays refused.
#[test]
fn user_out_extern_send_of_a_list() {
    let user = |send: &str, msg: &str| {
        format!(
            "#X obj 0 0 s {} @hv_param;\n#X obj 0 30 loadbang;\n#X msg 0 60 {};\n#X connect 1 0 2 0;\n#X connect 2 0 0 0;\n",
            send, msg
        )
    };
    let t = |s: &str, m: &str| trace(&plan(&user(s, m)), "process 1\n");
    assert_eq!(
        t("__hv_noteout", "60 100 3"),
        ["[@ 0.000] noteout: 60 100 3"]
    );
    assert_eq!(t("__hv_ctlout", "10 7 3"), ["[@ 0.000] ctlout: 10 7 3"]);
    assert_eq!(t("__hv_pgmout", "1 3"), ["[@ 0.000] pgmout: 1 3"]);
    // a longer list: the hook reads the first k floats; the host gets them all.
    assert_eq!(
        t("__hv_noteout", "60 100 3 9"),
        ["[@ 0.000] noteout: 60 100 3 9"]
    );
    // a shorter one (hvcc: hv_assert in msg_getFloat) and a non-float one stay refused, with the true text.
    for (s, m) in [
        ("__hv_noteout", "60"),
        ("__hv_noteout", "60 100"),
        ("__hv_pgmout", "1"),
        ("__hv_noteout", "60 foo 3"),
    ] {
        let e = err(&user(s, m));
        assert!(
            e.contains(HOST_SEND_SHAPE_REFUSAL) && !e.contains("no dac~"),
            "{} {}: {}",
            s,
            m,
            e
        );
    }
    // a user plain `s __hv_midiout @hv_param` of 144 is the same host call as the object's (f87_mo22).
    assert_eq!(t("__hv_midiout", "144"), ["[@ 0.000] midiout: 144"]);
    assert_eq!(
        t("__hv_midiout", "144 60 100"),
        ["[@ 0.000] midiout: 144 60 100"]
    );
}

/// Rule (cycle 88's, MS20): `midiout` beside a signal path that nothing couples to is lowered like the other six
/// objects; a signal -> control coupling is refused with the object's text and the failing edge (the same text a
/// `noteout` gets), and a user extern send gets its own.
#[test]
fn midiout_beside_a_signal_path() {
    let q = ControlPlan::build(&parse("#X obj 0 0 osc~ 440;\n#X obj 0 30 dac~;\n#X obj 120 0 midiin;\n#X obj 120 30 midiout;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan");
    assert!(q.has_host_send());
    let e = err("#X obj 0 0 loadbang;\n#X msg 0 30 60;\n#X obj 0 60 midiout;\n#X obj 90 30 osc~ 440;\n#X obj 90 60 dac~;\n#X obj 200 60 env~;\n#X obj 200 90 print e;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n");
    assert!(
        e.contains(MIDI_OUT_SIGNAL_REFUSAL)
            && e.contains("`midiout` (node 2)")
            && e.contains("a signal -> control edge: `env~` (node 5)"),
        "{}",
        e
    );
    let e = err("#X obj 0 0 loadbang;\n#X msg 0 30 60 100 3;\n#X obj 0 60 s __hv_noteout @hv_param;\n#X obj 90 30 osc~ 440;\n#X obj 90 60 dac~;\n#X obj 200 60 env~;\n#X obj 200 90 print e;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n");
    assert!(
        e.contains(MIDI_SEND_SIGNAL_REFUSAL)
            && e.contains("a signal -> control edge: `env~` (node 5)"),
        "{}",
        e
    );
}
