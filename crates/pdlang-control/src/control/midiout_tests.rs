use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;

const MIDI_OUT: &str =
    "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/midi_out";

fn plan(pd: &str) -> QueuePlan {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan")
}
fn err(pd: &str) -> String {
    ControlPlan::build(&parse_patch(pd).expect("parses")).expect_err("refused")
}
/// The reference trace in hvcc's test_midi_out.cpp sendHook text (quotes [D4]); a print as
/// test_midi.cpp prints it.
fn trace(q: &QueuePlan, ev: &str) -> Vec<String> {
    q.run_host(48000.0, &super::midiin_tests::events(ev))
        .0
        .into_iter()
        .map(|(ts, l, a)| {
            let ms = ts as f32 * 1000.0 / 48000.0;
            if let Some(h) = l.strip_prefix(HOST_SEND_LABEL) {
                let name = match u32::from_str_radix(h, 16).unwrap() {
                    0x0D1D_4AC2 => "noteout",
                    0xE5E2_A040 => "ctlout",
                    0xD5AC_A9D1 => "polytouchout",
                    0x8753_E39E => "pgmout",
                    0x476D_4387 => "touchout",
                    0xE845_8013 => "bendout",
                    _ => "?",
                };
                let f: Vec<String> = a
                    .iter()
                    .map(|x| match x {
                        TVal::F(f) => format!("{:.0}", f),
                        _ => "!".into(),
                    })
                    .collect();
                format!("[@ {:.3}] {}: {}", ms, name, f.join(" "))
            } else {
                let s: Vec<String> = a
                    .iter()
                    .map(|x| match x {
                        TVal::Bang => "bang".into(),
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                format!("[@ {:.3}] {}: {}", ms, l, s.join(" "))
            }
        })
        .collect()
}

/// The send identities = hvcc's test_midi_out.cpp hashes (quotes [D3]).
#[test]
fn midi_out_send_hashes_are_hvccs() {
    let want = [
        ("__hv_noteout", 0x0D1D_4AC2u32),
        ("__hv_ctlout", 0xE5E2_A040),
        ("__hv_polytouchout", 0xD5AC_A9D1),
        ("__hv_pgmout", 0x8753_E39E),
        ("__hv_touchout", 0x476D_4387),
        ("__hv_bendout", 0xE845_8013),
    ];
    for (n, h) in want {
        assert_eq!(hv_hash_str(n), h, "{}", n);
        assert!(MIDI_OUT_SENDS.iter().any(|(m, _)| *m == n));
    }
    assert_eq!(hv_hash_str("__hv_midiout"), 0x6511_DE55);
}

/// The reference machine reproduces all 13 non-skipped test_midi_out goldens on the committed
/// event list, and only through the host output call (no print).
#[test]
fn reference_matches_all_midi_out_goldens() {
    let ev = std::fs::read_to_string(format!(
        "{}/harness/midi_test_events.txt",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../..")
    ))
    .unwrap();
    let mut n = 0;
    for e in std::fs::read_dir(MIDI_OUT).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x != "pd").unwrap_or(true)
            || p.file_stem().unwrap() == "test-midiout"
        {
            continue;
        }
        let g = std::fs::read_to_string(p.with_extension("golden.txt")).unwrap();
        let q = plan(&std::fs::read_to_string(&p).unwrap());
        assert!(q.has_host_send() && !q.has_print(), "{:?}", p);
        assert_eq!(trace(&q, &ev), g.lines().collect::<Vec<_>>(), "{:?}", p);
        n += 1;
    }
    assert_eq!(n, 13);
}

/// The hook is called BEFORE the in-patch receivers of the extern send's name ([G1]), and between
/// prints in dispatch order (probes p55c / p55d).
#[test]
fn host_send_order_vs_receive_and_print() {
    let q = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 noteout;\n#X obj 90 0 r __hv_noteout;\n#X obj 90 30 print r;\n#X connect 0 0 1 0;\n#X connect 0 1 1 1;\n#X connect 0 2 1 2;\n#X connect 2 0 3 0;\n");
    assert_eq!(
        trace(&q, "send 67e37ca3 0 60 100 0\nprocess 1\n"),
        ["[@ 0.000] noteout: 60 100 0", "[@ 0.000] r: 60 100 0"]
    );
    let q = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 bendin;\n#X obj 0 30 t f f f;\n#X obj 0 60 print b;\n#X obj 60 60 bendout 3;\n#X obj 120 60 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n");
    assert_eq!(
        trace(&q, "send 3083f0f7 0 100 0\nprocess 1\n"),
        [
            "[@ 0.000] a: 100",
            "[@ 0.000] bendout: 8292 2",
            "[@ 0.000] b: 100"
        ]
    );
}

/// Refusals: `midiout`, a MIDI output object coupled to the signal graph (and cycle 54's text
/// kept when a MIDI input object is present), extra creation args, a wrong-shape extern send;
/// a plain `s x @hv_param` keeps its old refusal.
#[test]
fn midi_out_refusals() {
    // Cycle 89 (B99 (a)): `midiout` is lowered (r55_01 `midiin` -> `midiout` is retired from corpus-errors; the
    // forms f87_mo23 / mo24 are the same shape and MATCH hvcc). The tests of its rules are midiout_cycle89_tests.rs.
    let _ = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X connect 0 0 1 0;\n");
    // Cycle 88 (B99 (b)): r55_02 (noteout beside a msg -> osc~ frequency) and notein -> noteout + osc~ now lower;
    // an env~ (signal -> control) coupling is refused with the object's text and the failing edge.
    let _ = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 60 100;\n#X obj 0 60 noteout;\n#X obj 90 30 osc~;\n#X obj 90 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n");
    let _ = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 noteout;\n#X obj 90 30 osc~;\n#X obj 90 60 dac~;\n#X connect 0 0 2 0;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n");
    let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 60 100;\n#X obj 0 60 noteout;\n#X obj 90 30 osc~ 440;\n#X obj 90 60 dac~;\n#X obj 200 60 env~;\n#X obj 200 90 print e;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n");
    assert!(
        e.contains(MIDI_OUT_SIGNAL_REFUSAL)
            && e.contains("(node 2)")
            && e.contains("a signal -> control edge: `env~` (node 5)"),
        "{}",
        e
    );
    let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 noteout;\n#X obj 90 30 osc~;\n#X obj 90 60 dac~;\n#X obj 200 60 env~;\n#X obj 200 90 print e;\n#X connect 0 0 2 0;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n");
    assert!(
        e.contains(MIDI_SIGNAL_REFUSAL) && e.contains("`notein`"),
        "{}",
        e
    );
    let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 ctlin;\n#X obj 0 30 ctlout 1 2 3;\n#X connect 0 0 1 0;\n");
    assert!(
        e.contains(QUEUE_ARGS_REFUSAL) && e.contains("at most 2"),
        "{}",
        e
    );
    let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 noteout;\n#X obj 90 30 s __hv_noteout @hv_param;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n");
    assert!(
        e.contains(HOST_SEND_SHAPE_REFUSAL) && e.contains("(node 2)"),
        "{}",
        e
    );
    // Cycle 58 (B60 step 3): a plain `s x @hv_param` is a host PARAMETER send now (a bang:
    // n = 0 atoms); its old "more than one argument" refusal is gone.
    let q = ControlPlan::build(&parse_patch("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 30 s x @hv_param;\n#X connect 0 0 1 0;\n").unwrap())
            .unwrap()
            .unwrap()
            .queue
            .unwrap();
    assert!(matches!(
        q.targets[0].body.as_slice(),
        [QStmt::HostSend { atoms, .. }] if atoms.is_empty()
    ));
}

/// A patch whose loadbang sends `msgs` in order, each `(inlet, message)` into the one box `class`.
fn at_load(class: &str, msgs: &[(usize, &str)]) -> String {
    let n = msgs.len();
    let mut s = format!(
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 {class};\n#X obj 0 30 loadbang;\n#X obj 0 60 t{};\n",
        " b".repeat(n)
    );
    for (_, m) in msgs {
        s += &format!("#X msg 0 90 {m};\n");
    }
    s += "#X connect 1 0 2 0;\n";
    for (i, (inlet, _)) in msgs.iter().enumerate() {
        s += &format!("#X connect 2 {} {} 0;\n", n - 1 - i, 3 + i);
        s += &format!("#X connect {} 0 0 {inlet};\n", 3 + i);
    }
    s
}

/// The host sends of `pd` in `mode` at load, each `<hash>: <values>` with every float written whole (`{}`: a
/// fraction or a -0 shows), the port send of `midiout` (0x165707e4) left out.
fn sends_in(mode: crate::pdparse::CompatMode, pd: &str) -> Vec<String> {
    let mut p = crate::pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    let q = ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan");
    q.run_host(48000.0, &super::midiin_tests::events("process 1\n"))
        .0
        .into_iter()
        .filter_map(|(_, l, a)| {
            let h = l.strip_prefix(HOST_SEND_LABEL)?;
            (h != "165707e4").then(|| {
                let f: Vec<String> = a
                    .iter()
                    .map(|x| match x {
                        TVal::F(f) => format!("{}", f),
                        _ => "!".into(),
                    })
                    .collect();
                format!("{h}: {}", f.join(" "))
            })
        })
        .collect()
}

/// `sends_in` in both pd modes, which must agree.
fn pd_sends(pd: &str) -> Vec<String> {
    let libpd = sends_in(crate::pdparse::CompatMode::Libpd, pd);
    assert_eq!(
        libpd,
        sends_in(crate::pdparse::CompatMode::Pdlang, pd),
        "{pd}"
    );
    libpd
}

/// The pd modes' noteout truncates the pitch and velocity toward zero and clamps them to 0..127 (Pd's
/// `noteout_float` passes `(int)` values, libpd's `outmidi_noteon` clamps them); the channel is `(int)(channel - 1)`,
/// 0 below 0, and past 65535 the hook's port field clamps (65555 -> 65520 + 2). A -0.5 is 0, never -0.
#[test]
fn pd_noteout_truncates_and_clamps() {
    let pd = at_load(
        "noteout",
        &[
            (0, "60.7 200"),
            (0, "-0.5 -3"),
            (2, "17.9"),
            (0, "128"),
            (2, "65555"),
            (1, "126.5"),
            (0, "1"),
            (2, "0.5"),
            (0, "2"),
        ],
    );
    assert_eq!(
        pd_sends(&pd),
        [
            "0d1d4ac2: 60 127 0",
            "0d1d4ac2: 0 0 0",
            "0d1d4ac2: 127 0 16",
            "0d1d4ac2: 1 126 65522",
            "0d1d4ac2: 2 126 0",
        ]
    );
    // hvcc mode keeps hvcc's abstraction: each value as it arrives.
    assert_eq!(
        sends_in(crate::pdparse::CompatMode::Hvcc, &pd)[0],
        "0d1d4ac2: 60.7 200 0"
    );
}

/// The pd modes' ctlout: the value and the controller truncated and clamped to 0..127, the channel as noteout's.
#[test]
fn pd_ctlout_truncates_and_clamps() {
    let pd = at_load(
        "ctlout 200 0.5",
        &[(0, "64.9"), (0, "-5"), (1, "-0.5"), (0, "127")],
    );
    assert_eq!(
        pd_sends(&pd),
        [
            "e5e2a040: 64 127 0",
            "e5e2a040: 0 127 0",
            "e5e2a040: 127 0 0"
        ]
    );
}

/// The pd modes' bendout: `(int)bend + 8192` clamped to 0..16383 (libpd's `CLAMP14BIT`; the host gets the
/// abstraction's 0..16383 form, the oracle prints the hook's value + 8192).
#[test]
fn pd_bendout_truncates_and_clamps() {
    let pd = at_load(
        "bendout",
        &[
            (0, "9000"),
            (0, "-8192.7"),
            (0, "-0.5"),
            (0, "8191.9"),
            (1, "3"),
        ],
    );
    assert_eq!(
        pd_sends(&pd),
        [
            "e8458013: 16383 0",
            "e8458013: 0 0",
            "e8458013: 8192 0",
            "e8458013: 16383 0",
        ]
    );
}

/// The pd modes' pgmout: `(int)(program - 1)` clamped to 0..127 (Pd's `pgmout_float`).
#[test]
fn pd_pgmout_truncates_and_clamps() {
    let pd = at_load(
        "pgmout 2",
        &[(0, "200"), (0, "1"), (0, "0.5"), (0, "2.9"), (0, "-4")],
    );
    assert_eq!(
        pd_sends(&pd),
        [
            "8753e39e: 127 1",
            "8753e39e: 0 1",
            "8753e39e: 0 1",
            "8753e39e: 1 1",
            "8753e39e: 0 1",
        ]
    );
}

/// The pd modes' touchout: the touch truncated and clamped to 0..127.
#[test]
fn pd_touchout_truncates_and_clamps() {
    let pd = at_load("touchout 16", &[(0, "3.5"), (0, "-0.9"), (0, "127.5")]);
    assert_eq!(
        pd_sends(&pd),
        ["476d4387: 3 15", "476d4387: 0 15", "476d4387: 127 15"]
    );
}

/// The pd modes' polytouchout: the touch and the note truncated and clamped to 0..127.
#[test]
fn pd_polytouchout_truncates_and_clamps() {
    let pd = at_load("polytouchout", &[(0, "127.99 -0.5"), (1, "200"), (0, "-1")]);
    assert_eq!(pd_sends(&pd), ["d5aca9d1: 127 0 0", "d5aca9d1: 0 127 0"]);
}

/// The pd modes' midiout: one `<byte> <port>` message per float atom, in order (Pd's `midiout_list`), each byte
/// truncated and clamped to 0..255, the port 0 with no argument; a bang sends nothing. hvcc mode passes the message
/// whole.
#[test]
fn pd_midiout_sends_bytes_truncated_and_clamped() {
    let pd = at_load(
        "midiout",
        &[
            (0, "list 144 60 100"),
            (0, "300"),
            (0, "-0.5"),
            (0, "bang"),
            (0, "list 0 255 -3 256.5 1.9"),
        ],
    );
    assert_eq!(
        pd_sends(&pd),
        [
            "6511de55: 144 0",
            "6511de55: 60 0",
            "6511de55: 100 0",
            "6511de55: 255 0",
            "6511de55: 0 0",
            "6511de55: 0 0",
            "6511de55: 255 0",
            "6511de55: 0 0",
            "6511de55: 255 0",
            "6511de55: 1 0",
        ]
    );
    // hvcc mode (which refuses a `list`-selector message into the send) passes a message of floats whole.
    let pd = at_load("midiout", &[(0, "144 60.5 100"), (0, "300"), (0, "bang")]);
    assert_eq!(
        sends_in(crate::pdparse::CompatMode::Hvcc, &pd),
        ["6511de55: 144 60.5 100", "6511de55: 300", "6511de55: "]
    );
}

/// A list holding a symbol into the pd modes' midiout sends its float atoms and skips the symbol one, as Pd's
/// `midiout_list` does; the port argument 3 is port 2.
#[test]
fn pd_midiout_skips_a_symbol_atom() {
    let pd = at_load("midiout 3", &[(0, "list 144 foo 100")]);
    assert_eq!(pd_sends(&pd), ["6511de55: 144 2", "6511de55: 100 2"]);
}

/// The pd modes' midiout port, as libpd's midibyte hook gets it: `x_portno >= 1 ? (int)(x_portno - 1) : 0` clamped to
/// 0..4095, the argument stored as 1 when it is 0 or below (src/x_midi.c `midiout_new`, src/s_libpdmidi.c
/// `outmidi_byte`); a float into the port inlet stores it and sends nothing. The pairs are the ones the suite's
/// pmido_port row measures in libpd, plus a port past 4095 and one in (1, 2).
#[test]
fn pd_midiout_sends_the_port_with_each_byte() {
    let pd = at_load(
        "midiout",
        &[
            (0, "1"),
            (1, "2"),
            (0, "2.7"),
            (1, "3.6"),
            (0, "0"),
            (1, "0"),
            (0, "5000"),
            (1, "5000"),
            (0, "5"),
            (1, "1.5"),
            (0, "6"),
        ],
    );
    assert_eq!(
        pd_sends(&pd),
        [
            "6511de55: 1 0",
            "6511de55: 2 1",
            "6511de55: 0 2",
            "6511de55: 255 0",
            "6511de55: 5 4095",
            "6511de55: 6 0",
        ]
    );
    assert_eq!(
        pd_sends(&at_load("midiout 3", &[(0, "7")])),
        ["6511de55: 7 2"]
    );
    assert_eq!(
        pd_sends(&at_load("midiout -2", &[(0, "9")])),
        ["6511de55: 9 0"]
    );
}

/// The host sends and prints of `pd` in `mode` at load, in order: a send as `sends_in` writes it, a print as
/// `<label>: <atoms>` (Pd's console line; a `pd_error` post is an `error: ...` line). The port send is left out.
fn lines_in(mode: crate::pdparse::CompatMode, pd: &str) -> Vec<String> {
    let mut p = crate::pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    let q = ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan");
    q.run_host(48000.0, &super::midiin_tests::events("process 1\n"))
        .0
        .into_iter()
        .filter_map(|(_, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".into(),
                })
                .collect();
            match l.strip_prefix(HOST_SEND_LABEL) {
                Some("165707e4") => None,
                Some(h) => Some(format!("{h}: {}", s.join(" "))),
                None => Some(format!("{l}: {}", s.join(" "))),
            }
        })
        .collect()
}

/// `lines_in` in both pd modes, which must agree.
fn pd_lines(pd: &str) -> Vec<String> {
    let libpd = lines_in(crate::pdparse::CompatMode::Libpd, pd);
    assert_eq!(
        libpd,
        lines_in(crate::pdparse::CompatMode::Pdlang, pd),
        "{pd}"
    );
    libpd
}

/// A message with a symbol selector into the pd modes' midiout sends nothing, as in Pd: a `symbol foo` reaches
/// `midiout_list` as one symbol atom, which it skips, and a `bang` is the list method with no atoms (no post); `foo 1`
/// and `foo` have no method, and Pd posts `midiout: no method for 'foo'` (`pd_defaultanything`, src/m_class.c), as
/// pdlang does; a float after them still sends.
#[test]
fn pd_midiout_posts_no_method_for_a_symbol_selector() {
    let pd = at_load(
        "midiout",
        &[
            (0, "symbol foo"),
            (0, "foo 1"),
            (0, "bang"),
            (0, "bar"),
            (0, "5"),
        ],
    );
    assert_eq!(
        pd_lines(&pd),
        [
            "error: midiout: no method for 'foo'",
            "error: midiout: no method for 'bar'",
            "6511de55: 5 0"
        ]
    );
}

/// The pd modes' midiout port inlet is Pd's float inlet (`floatinlet_new`, src/m_obj.c): a `symbol foo` or a `bang`
/// there posts `inlet: expected 'float' but got '<sel>'` (`inlet_wrong`) and leaves the port, so the byte after it
/// keeps port 2's value (1).
#[test]
fn pd_midiout_port_posts_inlet_wrong_and_keeps_the_port() {
    let pd = at_load(
        "midiout",
        &[
            (1, "2"),
            (0, "60"),
            (1, "symbol foo"),
            (1, "bang"),
            (0, "61"),
        ],
    );
    assert_eq!(
        pd_lines(&pd),
        [
            "6511de55: 60 1",
            "error: inlet: expected 'float' but got 'symbol'",
            "error: inlet: expected 'float' but got 'bang'",
            "6511de55: 61 1"
        ]
    );
}

/// An anything into the pd modes' midiout port inlet reaches the float inlet's anything method, `inlet_wrong`
/// (src/m_obj.c): Pd posts `inlet: expected 'float' but got '<selector>'` and keeps the port.
#[test]
fn pd_midiout_port_posts_an_anythings_selector_and_keeps_the_port() {
    let pd = at_load(
        "midiout",
        &[
            (1, "2"),
            (0, "60"),
            (1, "foo"),
            (1, "foo 2"),
            (1, "bar 3 x"),
            (0, "61"),
        ],
    );
    assert_eq!(
        pd_lines(&pd),
        [
            "6511de55: 60 1",
            "error: inlet: expected 'float' but got 'foo'",
            "error: inlet: expected 'float' but got 'foo'",
            "error: inlet: expected 'float' but got 'bar'",
            "6511de55: 61 1"
        ]
    );
}

/// A list of two or more atoms into the pd modes' midiout port inlet has no float method to take it
/// (`pd_defaultlist`, src/m_class.c): Pd posts `inlet: expected 'float' but got 'list'` and keeps the port. A list of
/// one float is the float method, and sets the port (`list 7` is port 6).
#[test]
fn pd_midiout_port_posts_list_for_a_list_and_takes_a_one_float_list() {
    let pd = at_load(
        "midiout",
        &[
            (1, "2"),
            (0, "60"),
            (1, "list 3 4"),
            (1, "3 4"),
            (1, "list foo bar"),
            (0, "61"),
            (1, "list 7"),
            (0, "62"),
        ],
    );
    assert_eq!(
        pd_lines(&pd),
        [
            "6511de55: 60 1",
            "error: inlet: expected 'float' but got 'list'",
            "error: inlet: expected 'float' but got 'list'",
            "error: inlet: expected 'float' but got 'list'",
            "6511de55: 61 1",
            "6511de55: 62 6"
        ]
    );
}

/// What the pd modes' midiout port inlet posts where it differs from Pd: the lowering's `route` reads the empty
/// list as a bang and a one-symbol list as a symbol (as Pd's `route` does), so they post `'bang'` and `'symbol'`
/// where Pd's float inlet posts `'list'` for both. The port is kept either way.
#[test]
fn pd_midiout_port_empty_and_one_symbol_lists_post_bang_and_symbol() {
    let pd = at_load(
        "midiout",
        &[(1, "2"), (1, "list"), (1, "list foo"), (0, "61")],
    );
    assert_eq!(
        pd_lines(&pd),
        [
            "error: inlet: expected 'float' but got 'bang'",
            "error: inlet: expected 'float' but got 'symbol'",
            "6511de55: 61 1"
        ]
    );
}
