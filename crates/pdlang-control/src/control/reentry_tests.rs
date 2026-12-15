//! The re-entrant procedure ([`QStmt::Reentrant`] / [`QStmt::CallSelf`], `QSim::send_loop`; docs/DESIGN-control-runtime.md
//! section 100.3, shapes B and D and an `until` re-entered with a float): a box re-entered from its own output before
//! it has finished, whose stop depends on run-time state, is built as a procedure whose re-entries are nested calls,
//! as Pd's nested method calls and hvcc's C recursion (in hvcc mode through hvcc's own abstractions). The patches are
//! the suite's `tests/patches/msgloop/` rows `msgloop-karl`, `msgloop-karlk`, `msgloop-tgl`, `msgloop-ureent` and
//! (hvcc mode) `msgloop-until8hv` (their libpd and hvcc traces are the suite's goldens).
use super::super::*;
use super::{reentry_close, reentry_tail_ok, REENTRY_GID};
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/patches/msgloop");
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const ROWS: [&str; 4] = [
    "msgloop-karl",
    "msgloop-karlk",
    "msgloop-tgl",
    "msgloop-ureent",
];

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn row(name: &str) -> String {
    std::fs::read_to_string(format!("{}/{}.pd", DIR, name)).expect("row patch")
}

/// The queue plan of `p` (`ControlPlan::build` as the driver runs it, every plain receive a host input), on a thread
/// of `CTL_STACK_BYTES`.
fn queue(p: &Patch) -> Result<QueuePlan, Diag> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                ControlPlan::build(&desugar_gui(p))
                    .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

/// Does `body` (through every nested body) hold a `Reentrant` whose body holds a nested call of it?
fn has_proc(body: &[QStmt]) -> bool {
    fn calls(b: &[QStmt], level: u32) -> bool {
        b.iter().any(|s| match s {
            QStmt::CallSelf { proc, .. } => *proc == level,
            QStmt::If(_, x, y) => calls(x, level) || calls(y, level),
            QStmt::Loop { body, .. } => calls(body, level),
            QStmt::Reentrant { body, .. } => calls(body, level + 1),
            QStmt::ExtCall { arms, .. } => arms.iter().any(|a| calls(&a.body, level)),
            _ => false,
        })
    }
    body.iter().any(|s| match s {
        QStmt::Reentrant { body, .. } => calls(body, 0) || has_proc(body),
        QStmt::If(_, x, y) => has_proc(x) || has_proc(y),
        QStmt::Loop { body, .. } => has_proc(body),
        QStmt::ExtCall { arms, .. } => arms.iter().any(|a| has_proc(&a.body)),
        _ => false,
    })
}

/// Does `body` (through `If` arms and external arms) hold a `QStmt::Loop`?
fn has_loop(body: &[QStmt]) -> bool {
    body.iter().any(|s| match s {
        QStmt::Loop { .. } => true,
        QStmt::If(_, x, y) => has_loop(x) || has_loop(y),
        QStmt::ExtCall { arms, .. } => arms.iter().any(|a| has_loop(&a.body)),
        _ => false,
    })
}

fn plan_has_proc(q: &QueuePlan) -> bool {
    q.targets.iter().any(|t| has_proc(&t.body))
}

/// The reference machine's prints as `label: atoms` lines.
fn lines(prints: Vec<(u32, String, Vec<TVal>)>) -> Vec<String> {
    prints
        .into_iter()
        .map(|(_, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::Bang => "bang".into(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            format!("{}: {}", l, s.join(" "))
        })
        .collect()
}

/// Every probe shape builds in both pd modes, as a procedure with a nested call of itself.
#[test]
fn the_probe_shapes_build_as_procedures_in_the_pd_modes() {
    for name in ROWS {
        for mode in PD_MODES {
            let q = queue(&patch(&row(name), mode))
                .unwrap_or_else(|e| panic!("{} {:?}: {}", name, mode, e));
            assert!(
                plan_has_proc(&q),
                "{} {:?}: no re-entrant procedure",
                name,
                mode
            );
        }
    }
}

/// hvcc mode builds the shapes too, from hvcc's own abstractions (`metro.pd`, `tgl.pd`, `until.pd`), as hvcc's C
/// runs them: each outlet a direct call, so a re-entry is a nested call. Karl's and the toggle's metro is hvcc's
/// `[t a a]` that schedules the next tick before it outputs, re-entered through the metro's `clear`: a procedure.
/// `until.pd`'s `[spigot]` recursion re-entered from its body with a float forms its loop inside a procedure; the
/// counted `until` of msgloop-until8hv, which nothing re-enters, is a loop.
#[test]
fn hvcc_mode_builds_the_shapes() {
    for name in ["msgloop-karl", "msgloop-karlk", "msgloop-tgl"] {
        let q = queue(&patch(&row(name), CompatMode::Hvcc))
            .unwrap_or_else(|e| panic!("{}: {}", name, e));
        assert!(plan_has_proc(&q), "{}: no re-entrant procedure", name);
    }
    let text = row("msgloop-ureent").replace("r go @hv_param 0 1 0", "metro 1000")
        + "#X obj 300 300 loadbang;\n#X connect 12 0 0 0;\n";
    let q = queue(&patch(&text, CompatMode::Hvcc)).expect("ureent");
    assert!(plan_has_proc(&q), "ureent: no re-entrant procedure");
    let q = queue(&patch(&row("msgloop-until8hv"), CompatMode::Hvcc)).expect("until8hv");
    assert!(
        q.targets.iter().any(|t| has_loop(&t.body)),
        "until8hv: no loop"
    );
}

/// hvcc mode's nested `until`: a float sent back into the running `until.pd` restarts its count from the nested
/// call, as hvcc's C recursion does (msgloop-ureent-hvcc's golden: 0 1 2 3 4 per bang, as Pd).
#[test]
fn a_float_into_a_running_until_nests_in_hvcc_mode() {
    let text = row("msgloop-ureent").replace("r go @hv_param 0 1 0", "metro 1000")
        + "#X obj 300 300 loadbang;\n#X connect 12 0 0 0;\n";
    let q = queue(&patch(&text, CompatMode::Hvcc)).expect("builds");
    let got = lines(q.run(48000.0, 64));
    let want: Vec<String> = (0..5).map(|k| format!("it: {}", k)).collect();
    assert_eq!(got, want);
}

/// hvcc mode's Karl counter (msgloop-karlk from a `loadbang`): at its fourth tick hvcc's `[f]` is entered three
/// times, as hvcc's C prints `0`, `1`, `3` there (msgloop-karlk-hvcc's golden, the same as Pd's).
#[test]
fn the_karl_counter_reenters_as_hvcc() {
    let text = row("msgloop-karlk").replace("r go @hv_param 0 1 0", "loadbang");
    let q = queue(&patch(&text, CompatMode::Hvcc)).expect("builds");
    // 160 ms: the ticks at 0, 50, 100 and 150 ms
    let got = lines(q.run(48000.0, 48 * 160));
    let want: Vec<String> = ["0", "1", "2", "0", "1", "3"]
        .iter()
        .map(|k| format!("karl: {}", k))
        .collect();
    assert_eq!(got[..want.len()], want[..], "{:?}", got);
}

/// A float sent back into a running `until` from its body is Pd's nested `until_float`: the nested loop's count
/// replaces the outer one, so a `[3(` whose third step sends `[2(` prints 0 to 4 (msgloop-ureent's trace, from a
/// `loadbang` into a `metro`, so it runs on the queue, on the reference machine).
#[test]
fn a_float_into_a_running_until_nests_as_pd() {
    let text = row("msgloop-ureent").replace("r go @hv_param 0 1 0", "metro 1000")
        + "#X obj 300 300 loadbang;\n#X connect 12 0 0 0;\n";
    for mode in PD_MODES {
        let q = queue(&patch(&text, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(plan_has_proc(&q), "{:?}", mode);
        let got = lines(q.run(48000.0, 64));
        let want: Vec<String> = (0..5).map(|k| format!("it: {}", k)).collect();
        assert_eq!(got, want, "{:?}", mode);
    }
}

/// The counter of msgloop-karlk from a `loadbang`: at its third tick the `[f]` is entered three times (`[sel 3]`'s
/// reset, then the restarted metro's tick), as Pd's trace prints `0`, `1`, `3`.
#[test]
fn the_karl_counter_reenters_as_pd() {
    let text = row("msgloop-karlk").replace("r go @hv_param 0 1 0", "loadbang");
    for mode in PD_MODES {
        let q = queue(&patch(&text, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        // 160 ms: the ticks at 0, 50, 100 and 150 ms
        let got = lines(q.run(48000.0, 48 * 160));
        let want: Vec<String> = ["0", "1", "2", "0", "1", "3"]
            .iter()
            .map(|k| format!("karl: {}", k))
            .collect();
        assert_eq!(got[..want.len()], want[..], "{:?}: {:?}", mode, got);
    }
}

/// A loop the procedure does not cover keeps its refusal: msgloop-karlk with a `[pipe 5]` printing each count inside
/// the loop schedules one more pending message per entry, so no procedure is formed and the depth refusal stays.
#[test]
fn a_pipe_in_the_loop_keeps_its_refusal() {
    let text = row("msgloop-karlk").replace(
        "#X connect 2 0 10 0;",
        "#X connect 2 0 14 0;\n#X connect 14 0 10 0;",
    ) + "#X obj 220 180 pipe 5;\n";
    for mode in PD_MODES {
        let e = queue(&patch(&text, mode)).expect_err("refused");
        assert!(
            e.text().contains(super::super::host::QUEUE_DEPTH_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// [`reentry_close`]: a re-entry in tail position becomes the loop's `Recur`, any other a nested call counted from
/// the procedure it is in; one inside a nested procedure counts that procedure too.
#[test]
fn reentry_close_splits_tail_and_nested_calls() {
    let g = REENTRY_GID + 7;
    let call = |p: u32| QStmt::CallSelf {
        proc: p,
        args: vec![QV::L(0)],
    };
    let body = vec![
        call(g),
        QStmt::Reentrant {
            params: vec![1],
            body: vec![call(g), call(0)],
        },
        QStmt::If(
            QCond::NonZero(QV::L(0)),
            vec![
                QStmt::Print {
                    label: "x".into(),
                    atoms: vec![],
                },
                call(g),
            ],
            vec![],
        ),
    ];
    assert!(!reentry_tail_ok(&body, g, true));
    let (out, rec) = reentry_close(body, g, true, 0);
    assert!(rec);
    assert_eq!(out[0], call(0));
    assert_eq!(
        out[1],
        QStmt::Reentrant {
            params: vec![1],
            body: vec![call(1), call(0)],
        }
    );
    match &out[2] {
        QStmt::If(_, a, _) => assert_eq!(a[1], QStmt::Recur(vec![QV::L(0)])),
        s => panic!("{:?}", s),
    }
    // Only tail re-entries: the header forms the loop it formed before.
    let tail = vec![QStmt::If(QCond::NonZero(QV::L(0)), vec![call(g)], vec![])];
    assert!(reentry_tail_ok(&tail, g, true));
}
