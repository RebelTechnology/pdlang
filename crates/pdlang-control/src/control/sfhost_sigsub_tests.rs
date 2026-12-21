//! A host-loaded `soundfiler read` inside a sub-patch of a patch with a signal sub-patch (the FFT corpus's
//! `[pd insample]` beside `[pd fft-analysis]`), and a load-time read sent through a message box's `;` part into an
//! `[r]` (I07's `[; read-sample ../sound/voice.wav(`). The host writes its tables during `pdlang_init`, before any DSP
//! tick; a control writer there is built as at the root. The host is played by the test: it writes the read's result cells before the queue's reference machine
//! runs. Run in both pd modes.
use super::*;
use crate::control::{desugar_gui, warn, ControlPlan, QueuePlan, TVal};
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A root `osc~ -> [pd sig] -> dac~` (`[pd sig]` holds `inlet~ -> [*~ 0.5] -> outlet~`) beside `[pd x]`, which holds table `a` (10
/// points) and `loadbang -> [read -resize x.wav a( -> soundfiler`, its outlet 0 into `print f` and outlet 1 into
/// `print i`. `extra` adds boxes to `[pd x]` after those (its boxes 6 on) and `xcon` their connections; `root` adds
/// root boxes after `[pd x]` (boxes 4 on) and `rcon` their connections.
fn patch(extra: &str, xcon: &str, root: &str, rcon: &str) -> String {
    format!(
        "#N canvas 0 0 400 300 10;\n#X obj 0 0 osc~ 440;\n#N canvas 0 0 400 300 sig 0;\n#X obj 0 0 inlet~;\n\
         #X obj 0 0 outlet~;\n#X obj 0 0 *~ 0.5;\n#X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X restore 0 0 pd sig;\n\
         #X obj 0 0 dac~;\n\
         #N canvas 0 0 400 300 x 0;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array a 10 float 0;\n\
         #X coords 0 1 10 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#X obj 0 0 loadbang;\n\
         #X msg 0 0 read -resize x.wav a;\n#X obj 0 0 soundfiler;\n#X obj 0 0 print f;\n#X obj 0 0 print i;\n{}\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n{}\
         #X restore 0 0 pd x;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}",
        extra, xcon, root, rcon
    )
}

/// Load `text` in `mode` and make its reads host-loaded.
fn load(text: &str, mode: CompatMode) -> Result<Patch, Diag> {
    let (mut p, _) =
        crate::pdtree::load_patch_file_include("t.pd", text, mode, &[]).expect("loads");
    p.compat = mode;
    host_reads(&mut p, text).map(|()| p)
}

/// The queue plan of `p` and the lowering's warnings, or its refusal.
fn build(p: &Patch) -> (Result<QueuePlan, Diag>, Vec<warn::Warning>) {
    warn::collect(|| {
        ControlPlan::build(&desugar_gui(p))
            .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
    })
}

/// The refusal `p`'s lowering gives.
fn refusal(p: &Patch) -> String {
    match build(p).0 {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// The print lines of a run after the host's read of each load leaves `frames` frames of a mono 16-bit little-endian
/// file at 44100 Hz with a 44-byte header (`pdlang_load_result`'s fields, in [`HOST_LOAD_CELLS`] order).
fn prints(mut q: QueuePlan, frames: f32) -> Vec<String> {
    for h in q.host_loads.clone() {
        let c = h.cell.index();
        let res = [0.0, frames, 44100.0, 44.0, 1.0, 2.0, 0.0];
        q.cells[c..c + res.len()].copy_from_slice(&res);
    }
    q.run(48000.0, 64)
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

/// The read in `[pd x]` beside the signal sub-patch is a host read and is built; its outlets send the info list, then
/// the frame count, as Pd's `soundfiler_read` does (src/d_soundfile.c: `outlet_list` before `outlet_float`).
#[test]
fn a_host_read_beside_a_signal_sub_patch_is_built() {
    for mode in PD_MODES {
        let p = load(&patch("", "", "", ""), mode).expect("host reads");
        let reads = p.nodes.iter().find_map(HostRead::of).expect("a host read");
        assert_eq!(reads.len(), 1);
        assert_eq!(
            (
                reads[0].file.as_str(),
                reads[0].tables.clone(),
                reads[0].resize
            ),
            ("x.wav", vec!["a".to_string()], true)
        );
        let (q, w) = build(&p);
        let q = q.unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(w.is_empty(), "{:?}", w);
        assert_eq!(q.host_loads.len(), 1);
        assert_eq!(
            prints(q, 5.0),
            vec!["i: 44100 44 1 2 l".to_string(), "f: 5".to_string()],
            "{:?}",
            mode
        );
    }
}

/// I04's record chain beside the read: a root `bng` nothing feeds, into `[pd x]`'s `inlet`, into `tabwrite~ a`, with
/// `adc~ 1` into it. It never fires, so it is dropped with a `never-fires` warning naming the `tabwrite~`, and the read
/// is built.
#[test]
fn a_never_firing_tabwrite_beside_it_is_dropped() {
    let text = patch(
        "#X obj 0 0 inlet;\n#X obj 0 0 adc~ 1;\n#X obj 0 0 tabwrite~ a;\n",
        "#X connect 6 0 8 0;\n#X connect 7 0 8 0;\n",
        "#X obj 0 0 bng 15 250 50 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000;\n",
        "#X connect 4 0 3 0;\n",
    );
    for mode in PD_MODES {
        let p = load(&text, mode).expect("host reads");
        let (q, w) = build(&p);
        let q = q.unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(
            w.iter()
                .any(|w| w.name == warn::NEVER_FIRES && w.text.contains("`tabwrite~`")),
            "{:?}",
            w
        );
        assert_eq!(prints(q, 3.0).last().map(|s| s.as_str()), Some("f: 3"));
    }
}

/// A `tabwrite~` of the same table that a `loadbang` starts is a live second writer: refused with the second-writer
/// text, naming the host read and the `tabwrite~` (`[pd x]`'s box 7).
#[test]
fn a_live_tabwrite_of_the_table_is_refused() {
    let text = patch(
        "#X obj 0 0 osc~ 1;\n#X obj 0 0 tabwrite~ a;\n",
        "#X connect 6 0 7 0;\n#X connect 1 0 7 0;\n",
        "",
        "",
    );
    for mode in PD_MODES {
        let p = load(&text, mode).expect("host reads");
        let e = refusal(&p);
        assert!(
            e.contains("`__soundfiler_host` over table `a`: `tabwrite~` (node 2097159) may write it (a second writer"),
            "{}",
            e
        );
    }
}

/// A control `tabwrite` of another table beside the read in that sub-patch is built too: it writes a queue table of
/// its own (a control write runs between DSP ticks wherever its box sits), and the read's outlets still send.
#[test]
fn another_writer_there_is_built() {
    let text = patch(
        "#X obj 0 0 table b 4;\n#X msg 0 0 3;\n#X obj 0 0 tabwrite b;\n",
        "#X connect 1 0 7 0;\n#X connect 7 0 8 0;\n",
        "",
        "",
    );
    for mode in PD_MODES {
        let p = load(&text, mode).expect("host reads");
        let (q, w) = build(&p);
        let q = q.unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(w.is_empty(), "{:?}", w);
        // The read's table `a` with its length cell (a `-resize` read), then `b`.
        assert_eq!(
            q.mtabs
                .iter()
                .map(|m| (m.0.as_str(), m.2))
                .collect::<Vec<_>>(),
            vec![("a", 10), ("\0len a", 1), ("b", 4)],
            "{:?}",
            mode
        );
        assert_eq!(prints(q, 5.0).last().map(|s| s.as_str()), Some("f: 5"));
    }
}

/// A root patch with table `$0-t` and `loadbang -> [; rs x.wav( `, `[r rs] -> [t a b]`, `[symbol $0-t]` into
/// `[pack s s]`'s right inlet, `pack -> [read -resize $1 $2( -> soundfiler -> print f`: I07's chain. `extra` adds root
/// boxes 10 on and `con` their connections.
fn semi(extra: &str, con: &str) -> String {
    format!(
        "#N canvas 0 0 400 300 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array \\$0-t 10 float 0;\n\
         #X coords 0 1 10 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#X obj 0 0 loadbang;\n#X msg 0 0 \\; rs x.wav;\n\
         #X obj 0 0 r rs;\n#X obj 0 0 t a b;\n#X obj 0 0 symbol \\$0-t;\n#X obj 0 0 pack s s;\n\
         #X msg 0 0 read -resize \\$1 \\$2;\n#X obj 0 0 soundfiler;\n#X obj 0 0 print f;\n{}\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 1 5 0;\n#X connect 5 0 6 1;\n#X connect 4 0 6 0;\n\
         #X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n{}",
        extra, con
    )
}

/// The `;` part of a message box goes to its receivers: the read of `x.wav` into `1001-t` is resolved through
/// `[r rs] -> [t a b] -> [pack s s]` (the anything `x.wav` through `t`'s `a` and `pack_anything`), and the message box
/// sends nothing out of its own outlet.
#[test]
fn a_semicolon_send_into_a_receive_is_resolved() {
    for mode in PD_MODES {
        let p = load(&semi("", ""), mode).expect("host reads");
        let reads = p.nodes.iter().find_map(HostRead::of).expect("a host read");
        assert_eq!(
            reads
                .iter()
                .map(|r| (r.file.as_str(), r.tables.clone()))
                .collect::<Vec<_>>(),
            vec![("x.wav", vec!["1001-t".to_string()])]
        );
        let q = build(&p).0.unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(prints(q, 7.0), vec!["f: 7".to_string()]);
    }
}

/// A second sender to `rs` that nothing feeds (I07's root `[../sound/bell.aiff( -> [s read-sample]`) never fires:
/// the one load-time read stays the host's.
#[test]
fn a_second_sender_nothing_feeds_is_no_read() {
    let p = load(
        &semi(
            "#X msg 0 0 y.wav;\n#X obj 0 0 s rs;\n",
            "#X connect 10 0 11 0;\n",
        ),
        CompatMode::Libpd,
    )
    .expect("host reads");
    let reads = p.nodes.iter().find_map(HostRead::of).expect("a host read");
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0].file, "x.wav");
}

/// A sender a `metro` feeds may send a read after load: the host read is refused by name.
#[test]
fn a_run_time_sender_keeps_the_run_time_refusal() {
    let e = load(
        &semi(
            "#X msg 0 0 y.wav;\n#X obj 0 0 s rs;\n#X obj 0 0 metro 100;\n",
            "#X connect 10 0 11 0;\n#X connect 12 0 10 0;\n",
        ),
        CompatMode::Libpd,
    )
    .expect_err("refused");
    assert!(
        e.text().contains(SF_HOST_RUNTIME_REFUSAL)
            && e.text()
                .contains("(`metro`, node 12, may send it a message after load)"),
        "{}",
        e
    );
}

/// Pd's split of a message box (`binbuf_eval`): `,` between local messages, and after each `;` a receiver and its
/// messages up to the next `;`; a leading `;` leaves no local message. A glued `;` or a `$` receiver is not read.
#[test]
fn message_parts_follow_pds_split() {
    let p = crate::pdtree::parse_patch_file(
        "t.pd",
        "#N canvas 0 0 400 300 10;\n#X msg 0 0 \\; a 1 \\, 2 \\; b 3;\n#X msg 0 0 x \\, y \\; a 1;\n\
         #X msg 0 0 \\; \\$1 2;\n",
    )
    .expect("parses");
    let s = |i: usize| pd_msg_parts(p.node(NodeId::from_untyped(i)).unwrap());
    let v = |t: &[&str]| t.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let a = s(0).unwrap();
    assert!(a.local.is_empty());
    assert_eq!(
        a.remote,
        vec![
            ("a".to_string(), v(&["1"])),
            ("a".to_string(), v(&["2"])),
            ("b".to_string(), v(&["3"]))
        ]
    );
    let b = s(1).unwrap();
    assert_eq!(b.local, vec![v(&["x"]), v(&["y"])]);
    assert_eq!(b.remote, vec![("a".to_string(), v(&["1"]))]);
    assert!(s(2).is_none());
}
