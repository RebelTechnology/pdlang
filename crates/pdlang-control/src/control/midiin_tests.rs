use super::*;
// These tests check hvcc's output, so they parse in hvcc mode explicitly.
use crate::pdparse::parse_patch_hvcc as parse_patch;

/// `$PDLANG_HVCC_SRC/<sub>` in the hvcc checkout (`ci/container.sh` sets the variable); panics naming the variable
/// when it is unset or its checkout lacks `sub`.
fn hvcc_path(sub: &str) -> String {
    let root =
        std::env::var("PDLANG_HVCC_SRC").expect("PDLANG_HVCC_SRC (the hvcc checkout) is not set");
    let p = format!("{root}/{sub}");
    assert!(
        std::path::Path::new(&p).exists(),
        "{p} does not exist: PDLANG_HVCC_SRC={root} is not an hvcc checkout"
    );
    p
}

fn midi() -> String {
    hvcc_path("tests/pd/midi")
}

fn plan(pd: &str) -> QueuePlan {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan")
}
fn err(pd: &str) -> String {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
        .expect_err("refused")
        .into_text()
}
/// An event list (crates/pdlang-codegen/testdata/midiin/midi_test_events.txt format).
pub(crate) fn events(text: &str) -> Vec<HostEvent> {
    let mut v = Vec::new();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        match t.first() {
            Some(&"send") => v.push(Ok((
                u32::from_str_radix(t[1], 16).unwrap(),
                t[2].parse().unwrap(),
                t[3..]
                    .iter()
                    .map(|x| if *x == "?" { 0.0 } else { x.parse().unwrap() })
                    .collect(),
            ))),
            Some(&"process") => v.push(Err(t[1].parse().unwrap())),
            _ => {}
        }
    }
    v
}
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
            format!(
                "[@ {:.3}] {}: {}",
                ts as f64 * 1000.0 / 48000.0,
                l,
                s.join(" ")
            )
        })
        .collect()
}

/// hvcc's hash of each MIDI input receiver name is test_midi.cpp's: the control layer keys its host receivers by it
/// and the reference machine's host events address them by it, as hvcc does (the ctx ABI names a receiver by its
/// descriptor index instead).
#[test]
fn midi_receiver_hashes_are_hvccs() {
    let want = [
        ("__hv_notein", 0x67E3_7CA3u32),
        ("__hv_ctlin", 0x41BE_0F9C),
        ("__hv_polytouchin", 0xBC53_0F59),
        ("__hv_pgmin", 0x2E1E_A03D),
        ("__hv_touchin", 0x5539_25BD),
        ("__hv_bendin", 0x3083_F0F7),
        ("__hv_midiin", 0x1496_31BE),
        ("__hv_midirealtimein", 0x6FFF_0BCF),
    ];
    for (n, h) in want {
        assert_eq!(hv_hash_str(n), h, "{}", n);
        assert!(MIDI_IN_RECEIVERS.contains(&n));
    }
}

/// The reference machine reproduces the goldens of the notein / ctlin families on the
/// committed test_midi event list.
#[test]
fn reference_matches_notein_ctlin_goldens() {
    let ev = std::fs::read_to_string(format!(
        "{}/crates/pdlang-codegen/testdata/midiin/midi_test_events.txt",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../..")
    ))
    .unwrap();
    for f in [
        "test-notein",
        "test-notein-channel",
        "test-ctlin",
        "test-ctlin-controller-channel",
    ] {
        let pd = std::fs::read_to_string(format!("{}/{}.pd", midi(), f)).unwrap();
        let g = std::fs::read_to_string(format!("{}/{}.golden.txt", midi(), f)).unwrap();
        let q = plan(&pd);
        assert_eq!(q.host_nodes, HOST_NODES);
        assert_eq!(trace(&q, &ev), g.lines().collect::<Vec<_>>(), "{}", f);
    }
}

/// The reference machine's host-send results (hvcc's `hv_sendMessageToReceiver`): unknown hash 1 (hvcc queues and
/// drops; `pdlang_send` has no such call, an index no entry has is 0), a count with no
/// target 0, more than HOST_NODES pending 0; a delayed send lands at ts = now + delay samples.
#[test]
fn host_send_results_and_bound() {
    let q = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 touchin;\n#X obj 0 30 print t;\n#X connect 0 0 1 0;\n");
    let mut ev = vec![
        Ok((0x1234_5678, 0.0, vec![1.0])),
        Ok((0x5539_25BD, 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])),
    ];
    for i in 0..(HOST_NODES + 1) {
        ev.push(Ok((0x5539_25BD, 0.0, vec![i as f32, 0.0])));
    }
    ev.push(Err(1));
    let (p, rc) = q.run_host(48000.0, &ev);
    assert_eq!(rc[0], 1);
    assert_eq!(rc[1], 0);
    assert!(rc[2..2 + HOST_NODES as usize].iter().all(|r| *r == 1));
    assert_eq!(rc[2 + HOST_NODES as usize], 0);
    assert_eq!(p.len(), HOST_NODES as usize);
    let (p, _) = q.run_host(
        48000.0,
        &[Err(100), Ok((0x5539_25BD, 1.0, vec![9.0, 0.0])), Err(200)],
    );
    assert_eq!(p[0].0, 148);
}

/// `int`'s floor / ceil and `pack` on run-time host floats (probe p54d's shape).
#[test]
fn int_and_pack_on_host_floats() {
    let pd = std::fs::read_to_string(format!(
        "{}/../pdlang-codegen/testdata/midiin/probes/p54d_touch_int.pd",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let q = plan(&pd);
    let t = trace(&q, "send 553925bd 0 7 0\nsend 553925bd 0 10 1\nprocess 1\n");
    assert_eq!(
        t,
        [
            "[@ 0.000] pos: 2",
            "[@ 0.000] neg: -2",
            "[@ 0.000] pos: 3",
            "[@ 0.000] neg: -3"
        ]
    );
    let q = plan(&std::fs::read_to_string(format!("{}/test-bendin.pd", midi())).unwrap());
    let t = trace(&q, "send 3083f0f7 0 5 3\nprocess 1\n");
    assert_eq!(t, ["[@ 0.000] print: 5 4"]);
}

/// Refusals: coupled to a signal object, too many / non-number creation args; a plain `r
/// __hv_notein` without a MIDI object stays a plain receive (never fires, no queue plan).
#[test]
fn midi_refusals_and_d102_unchanged() {
    // Notein -> osc~'s frequency lowers (the host-parameter coupling); a control edge into a
    // signal inlet that coupling does not drive (bp~'s q) is refused, the failing edge named.
    let _ = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 osc~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 90 0 osc~ 500;\n#X obj 0 30 bp~ 1000 2;\n#X obj 0 60 dac~;\n#X connect 0 0 2 2;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n");
    assert!(
        e.contains(MIDI_SIGNAL_REFUSAL)
            && e.contains("(node 0)")
            && e.contains("`bp~` (node 2) inlet 2"),
        "{}",
        e
    );
    // `notein 1 2` lowers (hvcc ignores the unread 2nd arg).
    let _ = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein 1 2;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
    let e = err("#N canvas 0 0 100 100 10;\n#X obj 0 0 ctlin foo;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
    assert!(e.contains(QUEUE_ARGS_REFUSAL), "{}", e);
    // A user [r __hv_notein] alone IS a host receiver on the queue (off it, the host message would be dropped).
    let p = plan("#N canvas 0 0 100 100 10;\n#X obj 0 0 r __hv_notein;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
    assert_eq!(p.host_nodes, HOST_NODES);
}
