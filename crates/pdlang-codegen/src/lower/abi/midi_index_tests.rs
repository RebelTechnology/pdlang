//! A MIDI input receiver by descriptor index (docs/STATE-ABI.md "Host parameters" and "Host message input"): a patch
//! whose only host receiver is a MIDI input name exports `pdlang_param_info` with one "receive in" entry (type 4) for
//! it, and a `notein`-shaped message (note, velocity, channel) sent to that index through `pdlang_send` prints its
//! note, velocity and 1-based channel at its block, in hvcc and pdlang mode.

use super::send_index_tests::{fl, index_of, run_patch};
use pdlang_front::pdparse::CompatMode;

/// `[notein]`, each of its three outlets (note, velocity, channel) into its own `[print]`.
const PATCH: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 notein;\n#X obj 10 60 print note;\n\
#X obj 80 60 print vel;\n#X obj 150 60 print ch;\n#X connect 0 0 1 0;\n#X connect 0 1 2 0;\n#X connect 0 2 3 0;\n";

fn notein_by_index(mode: CompatMode) {
    let (desc, _, _) = run_patch(PATCH, mode, &[]);
    assert_eq!(desc, vec![("__hv_notein".to_string(), 4)], "{:?}", mode);
    let i = index_of(&desc, "__hv_notein");
    let msgs = [fl(&[60.0, 100.0, 1.0]), fl(&[64.0, 0.0, 2.0])];
    let by_index: Vec<_> = msgs.iter().map(|m| (i, m.clone())).collect();
    let (_, rcs, seen) = run_patch(PATCH, mode, &by_index);
    assert_eq!(rcs, vec![1, 1], "{:?}", mode);
    // each message prints its three values at its block, one per outlet's print; the message's channel is 0-based,
    // notein's outlet 1-based
    assert_eq!(seen.len(), 6, "{:?}: {:?}", mode, seen);
    for (k, want) in [
        [("ch", "2.0"), ("note", "60.0"), ("vel", "100.0")],
        [("ch", "3.0"), ("note", "64.0"), ("vel", "0.0")],
    ]
    .iter()
    .enumerate()
    {
        let part = &seen[3 * k..3 * k + 3];
        assert!(
            part.iter().all(|s| s.0 == 64 * k as u32),
            "{:?}: {:?}",
            mode,
            seen
        );
        let mut got: Vec<(&str, &str)> =
            part.iter().map(|s| (s.1.as_str(), s.2.as_str())).collect();
        got.sort();
        assert_eq!(&got[..], &want[..], "{:?}", mode);
    }
}

#[test]
fn notein_message_by_index_prints_note_velocity_channel_hvcc() {
    notein_by_index(CompatMode::Hvcc);
}

#[test]
fn notein_message_by_index_prints_note_velocity_channel_pdlang() {
    notein_by_index(CompatMode::Pdlang);
}
