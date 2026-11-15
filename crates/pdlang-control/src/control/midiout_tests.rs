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
