//! A message-box symbol holding a `;` (file text `a\\\;b`, Pd's symbol `a;b`) is one atom in the pd modes, so the
//! sent-name collectors find no `;` part in `[symbol a\\\;b(`: a `[r b]` beside it has no in-patch sender there, as in
//! Pd. hvcc mode splits the raw text at the `\;`, as pd2hv does, and counts a send to `b`. The renders against libpd
//! are the compliance test suite's `pesq_*` rows (`tests/cases/escq.mk`).
use super::super::host::{connected_plain_recvs, in_patch_sent_names};
use super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `[symbol a\\\;b(` fed by a loadbang, beside `[r b] -> [print rb]`.
const MAIN: &str = "#N canvas 0 0 400 300 10;\n\
                    #X obj 20 20 loadbang;\n\
                    #X msg 20 50 symbol a\\\\\\;b;\n\
                    #X obj 20 80 print m;\n\
                    #X obj 200 50 r b;\n\
                    #X obj 200 80 print rb;\n\
                    #X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n\
                    #X connect 3 0 4 0;\n";

/// `MAIN` as `mode` loads it (from a file in a fresh scratch folder).
fn load(mode: CompatMode) -> Patch {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdlang_escseq_{:?}_{}", mode, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    let path = d.join("main.pd");
    std::fs::write(&path, MAIN).expect("write");
    let (mut p, _) =
        crate::pdtree::load_patch_file_mode(&path.to_string_lossy(), MAIN, mode).expect("loads");
    let _ = std::fs::remove_dir_all(&d);
    p.compat = mode;
    p
}

fn msg_box(p: &Patch) -> &Node {
    p.nodes
        .iter()
        .find(|n| n.name == "msg")
        .expect("a message box")
}

/// Whether the host-receiver set of `p` holds a receive of `b` with an in-patch sender (`None`: no receive of `b`).
fn recv_b_sent(p: &Patch) -> Option<bool> {
    connected_plain_recvs(p)
        .into_iter()
        .find(|(_, nm, _)| nm == "b")
        .map(|(_, _, sent)| sent)
}

#[test]
fn pd_modes_read_a_held_semicolon_symbol_as_no_send() {
    for mode in PD_MODES {
        let p = load(mode);
        let n = msg_box(&p);
        assert!(!is_seq_msg_in(mode, n), "{:?}: {:?}", mode, n.body);
        let sp = split_msg_in(mode, n).expect("splits");
        assert!(sp.remote.is_empty(), "{:?}: {:?}", mode, sp);
        assert_eq!(sp.local.len(), 1, "{:?}: {:?}", mode, sp);
        let sent = in_patch_sent_names(&p).expect("names read");
        assert!(!sent.contains("b"), "{:?}: {:?}", mode, sent);
        assert_eq!(recv_b_sent(&p), Some(false), "{:?}", mode);
    }
}

#[test]
fn hvcc_mode_keeps_hvccs_split_of_the_box() {
    let p = load(CompatMode::Hvcc);
    let n = msg_box(&p);
    assert!(is_seq_msg_in(CompatMode::Hvcc, n));
    let sp = split_msg(n).expect("splits");
    assert_eq!(split_msg_in(CompatMode::Hvcc, n), Ok(sp.clone()));
    assert!(sp.remote.iter().any(|(r, _)| r == "b"), "{:?}", sp);
    let sent = in_patch_sent_names(&p).expect("names read");
    assert!(sent.contains("b"), "{:?}", sent);
    assert_eq!(recv_b_sent(&p), Some(true));
}
