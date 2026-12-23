//! Load-time reads that a message box's `;` parts send into ONE `[r]` more than once (the same table read with
//! `-resize` again): each send is a read of its own, in the box's order, so the host makes one load per send and the
//! receiver's chain runs once per load with that load's result. Run in both pd modes.
use super::*;
use crate::control::{desugar_gui, warn, ControlPlan, QueuePlan, TVal};
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A root patch with tables `a` and `b` (10 points each), `loadbang -> [<parts>(`, and per table `x` in `a`, `b` the
/// chain `[r rx] -> [t a b]`, `[symbol x]` into `[pack s s]`'s right inlet, `pack -> [read -resize $1 $2(
/// -> soundfiler`; table `a`'s `soundfiler` prints its frames (`print fa`) and its info list (`print ia`), table `b`'s
/// its frames (`print fb`). `parts` is the message box's text (`\\; ra x.wav \\; ...`); `extra` adds root boxes 19 on
/// and `con` their connections.
fn patch(parts: &str, extra: &str, con: &str) -> String {
    format!(
        "#N canvas 0 0 400 300 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array a 10 float 0;\n\
         #X coords 0 1 10 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n#N canvas 0 0 450 300 (subpatch) 0;\n\
         #X array b 10 float 0;\n#X coords 0 1 10 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n\
         #X obj 0 0 loadbang;\n#X msg 0 0 {};\n\
         #X obj 0 0 r ra;\n#X obj 0 0 t a b;\n#X obj 0 0 symbol a;\n#X obj 0 0 pack s s;\n\
         #X msg 0 0 read -resize \\$1 \\$2;\n#X obj 0 0 soundfiler;\n#X obj 0 0 print fa;\n#X obj 0 0 print ia;\n\
         #X obj 0 0 r rb;\n#X obj 0 0 t a b;\n#X obj 0 0 symbol b;\n#X obj 0 0 pack s s;\n\
         #X msg 0 0 read -resize \\$1 \\$2;\n#X obj 0 0 soundfiler;\n#X obj 0 0 print fb;\n{}\
         #X connect 2 0 3 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 1;\n#X connect 5 0 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 9 1 11 0;\n\
         #X connect 12 0 13 0;\n#X connect 13 1 14 0;\n#X connect 14 0 15 1;\n#X connect 13 0 15 0;\n\
         #X connect 15 0 16 0;\n#X connect 16 0 17 0;\n#X connect 17 0 18 0;\n{}",
        parts, extra, con
    )
}

/// Load `text` in `mode` and make its reads host-loaded.
fn load(text: &str, mode: CompatMode) -> Result<Patch, Diag> {
    let (mut p, _) =
        crate::pdtree::load_patch_file_include("t.pd", text, mode, &[]).expect("loads");
    p.compat = mode;
    host_reads(&mut p, text).map(|()| p)
}

/// The queue plan of `p`, or its refusal.
fn build(p: &Patch) -> Result<QueuePlan, Diag> {
    warn::collect(|| {
        ControlPlan::build(&desugar_gui(p))
            .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
    })
    .0
}

/// The plan's host loads as (node, file, tables), in the order `pdlang_init` makes them.
fn loads(q: &QueuePlan) -> Vec<(usize, String, Vec<String>)> {
    q.host_loads
        .iter()
        .map(|h| (h.node.index(), h.read.file.clone(), h.read.tables.clone()))
        .collect()
}

/// The print lines of a run after the host's `i`-th load (in [`QueuePlan::host_loads`] order) leaves `frames[i]`
/// frames of a 16-bit little-endian file at 44100 Hz with a 44-byte header and `i + 1` channels
/// (`pdlang_load_result`'s fields, in [`HOST_LOAD_CELLS`] order).
fn prints(mut q: QueuePlan, frames: &[f32]) -> Vec<String> {
    assert_eq!(q.host_loads.len(), frames.len());
    for (i, h) in q.host_loads.clone().into_iter().enumerate() {
        let c = h.cell.index();
        let res = [0.0, frames[i], 44100.0, 44.0, (i + 1) as f32, 2.0, 0.0];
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

fn v(t: &[&str]) -> Vec<String> {
    t.iter().map(|x| x.to_string()).collect()
}

/// `[; ra x.wav; rb y.wav; ra y.wav(`: table `a` is read twice through `[r ra]`, `b` once between. The host makes
/// three loads in the box's order (`a` from x.wav, `b`, `a` again from y.wav), and each run of `[r ra]`'s chain sends
/// its own load's info list, then its frames, as Pd's `soundfiler_read` does.
#[test]
fn two_reads_through_one_receive_are_two_loads() {
    for mode in PD_MODES {
        let p = load(
            &patch("\\; ra x.wav \\; rb y.wav \\; ra y.wav", "", ""),
            mode,
        )
        .expect("host reads");
        let q = build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(
            loads(&q),
            vec![
                (9, "x.wav".to_string(), v(&["a"])),
                (17, "y.wav".to_string(), v(&["b"])),
                (9, "y.wav".to_string(), v(&["a"])),
            ],
            "{:?}",
            mode
        );
        assert_eq!(
            prints(q, &[1000.0, 600.0, 300.0]),
            v(&[
                "ia: 44100 44 1 2 l",
                "fa: 1000",
                "fb: 600",
                "ia: 44100 44 3 2 l",
                "fa: 300",
            ]),
            "{:?}",
            mode
        );
    }
}

/// Three reads of table `a` through `[r ra]` (`[; ra x.wav; ra y.wav; ra z.wav; rb w.wav(`) are three loads, each run
/// of the chain with its own load's result, then `b`'s.
#[test]
fn three_reads_through_one_receive_are_three_loads() {
    for mode in PD_MODES {
        let p = load(
            &patch(
                "\\; ra x.wav \\; ra y.wav \\; ra z.wav \\; rb w.wav",
                "",
                "",
            ),
            mode,
        )
        .expect("host reads");
        let q = build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(
            loads(&q),
            vec![
                (9, "x.wav".to_string(), v(&["a"])),
                (9, "y.wav".to_string(), v(&["a"])),
                (9, "z.wav".to_string(), v(&["a"])),
                (17, "w.wav".to_string(), v(&["b"])),
            ],
            "{:?}",
            mode
        );
        assert_eq!(
            prints(q, &[10.0, 20.0, 30.0, 40.0]),
            v(&[
                "ia: 44100 44 1 2 l",
                "fa: 10",
                "ia: 44100 44 2 2 l",
                "fa: 20",
                "ia: 44100 44 3 2 l",
                "fa: 30",
                "fb: 40",
            ]),
            "{:?}",
            mode
        );
    }
}

/// The same read sent twice (`[; ra x.wav; ra x.wav; rb w.wav(`) is two loads too: Pd reads the file again.
#[test]
fn the_same_read_twice_is_two_loads() {
    for mode in PD_MODES {
        let p = load(
            &patch("\\; ra x.wav \\; ra x.wav \\; rb w.wav", "", ""),
            mode,
        )
        .expect("host reads");
        let q = build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(loads(&q).len(), 3, "{:?}", mode);
        assert_eq!(
            prints(q, &[5.0, 6.0, 7.0]),
            v(&[
                "ia: 44100 44 1 2 l",
                "fa: 5",
                "ia: 44100 44 2 2 l",
                "fa: 6",
                "fb: 7"
            ]),
            "{:?}",
            mode
        );
    }
}

/// A run-time sender into `[r ra]` beside the load-time reads (a `metro` into `[; ra z.wav(`) may send a read after
/// load: the host read keeps the run-time refusal, naming the sender.
#[test]
fn a_run_time_sender_into_the_receive_keeps_its_refusal() {
    let e = load(
        &patch(
            "\\; ra x.wav \\; ra y.wav",
            "#X obj 0 0 metro 100;\n#X msg 0 0 \\; ra z.wav;\n",
            "#X connect 19 0 20 0;\n",
        ),
        CompatMode::Libpd,
    )
    .expect_err("refused");
    assert!(
        e.text().contains(SF_HOST_RUNTIME_REFUSAL) && e.text().contains("(`metro`, node 19,"),
        "{}",
        e
    );
}
