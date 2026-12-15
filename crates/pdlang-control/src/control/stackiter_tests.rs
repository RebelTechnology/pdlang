//! Pd's limit on nested outlet calls (`STACKITER`, src/m_obj.c :357-387, :572-583) on the run-time queue's
//! synchronous message loops in the pd modes (docs/DESIGN-control-runtime.md 100.3 "Pd's depth limit, exactly",
//! 100.4 S5): the outlet call that would be an event's 1000th nested one sets Pd's `overflow`, and until the event's
//! outermost outlet call returns every outlet call posts `error: stack overflow` and delivers nothing; under
//! `--max-message-depth=<n>` (`with_max_message_depth`) the same at the `n`-th. Run on the
//! reference machine; the suite's rows `msgloop-deep` and `msgloop-deept` check the same patches' IR against libpd.
use super::super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/patches/msgloop");
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const POST: &str = "error: stack overflow";

fn patch(text: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn row(name: &str) -> String {
    std::fs::read_to_string(format!("{}/{}.pd", DIR, name)).expect("row patch")
}

/// The queue plan of `p` (`ControlPlan::build` as the driver runs it, every plain receive a host input), on a thread
/// of `CTL_STACK_BYTES`, at the default limit.
fn queue(p: &Patch) -> Result<QueuePlan, Diag> {
    queue_at(p, None)
}

/// [`queue`] with the limit `depth` set as the driver sets `--max-message-depth` (around the build, on the thread
/// that calls `ControlPlan::build`, which builds on a thread of its own); `None`: nothing set.
fn queue_at(p: &Patch, depth: Option<u32>) -> Result<QueuePlan, Diag> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                let build = || {
                    ControlPlan::build(&desugar_gui(p))
                        .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
                };
                match depth {
                    Some(n) => with_max_message_depth(n, build),
                    None => build(),
                }
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

/// The reference machine's prints, as `label: atoms` lines, for a bang into each receive of `sends` in turn, 64
/// samples apart; on a thread of `CTL_STACK_BYTES` (each nested run is a native call of the machine).
fn bangs(q: &QueuePlan, sends: &[&str]) -> Vec<String> {
    let mut ev: Vec<HostEvent> = Vec::new();
    for s in sends {
        ev.push(Ok((hv_hash_str(s), 0.0, Vec::new())));
        ev.push(Err(64));
    }
    let prints = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || q.run_host(48000.0, &ev).0)
            .expect("spawns")
            .join()
            .expect("joins")
    });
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

/// Every statement of `body`, nested ones too, that `f` holds for.
fn any(body: &[QStmt], f: &dyn Fn(&QStmt) -> bool) -> bool {
    body.iter().any(|s| {
        f(s) || match s {
            QStmt::If(_, a, b) => any(a, f) || any(b, f),
            QStmt::Loop { body, .. } | QStmt::Reentrant { body, .. } => any(body, f),
            QStmt::ExtCall { arms, .. } => arms.iter().any(|a| any(&a.body, f)),
            _ => false,
        }
    })
}

fn plan_any(q: &QueuePlan, f: &dyn Fn(&QStmt) -> bool) -> bool {
    q.targets.iter().any(|t| any(&t.body, f))
}

fn is_loop(s: &QStmt) -> bool {
    matches!(s, QStmt::Loop { .. })
}

fn is_proc(s: &QStmt) -> bool {
    matches!(s, QStmt::Reentrant { .. })
}

fn is_post(s: &QStmt) -> bool {
    matches!(s, QStmt::Print { label, atoms } if label == "error"
        && matches!(atoms.as_slice(), [QAtom::Sym(a), QAtom::Sym(b)] if a == "stack" && b == "overflow"))
}

/// A tail loop past Pd's limit (msgloop-deep: `[f]` -> `[+ 1]` -> `[moses 600]` back into `[f]`, 3 nested outlet
/// calls a step) stops there with one post, and `[r go]`'s next connection still prints; the loop to 300 stays
/// under the limit; the next event starts from a count of 0 again (libpd's trace).
#[test]
fn a_tail_loop_past_the_limit_stops_with_the_post() {
    for mode in PD_MODES {
        let q = queue(&patch(&row("msgloop-deep"), mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(plan_any(&q, &is_loop), "{:?}: no loop", mode);
        assert!(!plan_any(&q, &is_proc), "{:?}: a procedure", mode);
        let got = bangs(&q, &["go", "go2", "go"]);
        let want = [POST, "last600: bang", "done300: 300", POST, "last600: bang"];
        assert_eq!(got, want, "{:?}", mode);
    }
}

/// A re-entrant procedure past Pd's limit (msgloop-deept: the counter through a `[t b f f]`, 4 nested outlet calls a
/// step, whose unconnected left outlet is called after each nested run returns): the 1000th call is the `[t]`'s
/// right outlet at count 249, so the second `[f]` keeps 248, and that level's three outlet calls and each of the
/// 249 levels below it post once (libpd's trace: 252 posts).
#[test]
fn a_procedure_past_the_limit_stops_with_a_post_per_call() {
    for mode in PD_MODES {
        let q = queue(&patch(&row("msgloop-deept"), mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(plan_any(&q, &is_proc), "{:?}: no procedure", mode);
        let got = bangs(&q, &["go", "show"]);
        let mut want = vec![POST.to_string(); 252];
        want.push("val: 248".to_string());
        assert_eq!(got, want, "{:?}", mode);
    }
}

/// A counted `until` of 2000 iterations is not cut: its iterations are not nested outlet calls (Pd's `until_bang`
/// loops over `outlet_bang`), so its loop keeps no count and no test of the limit.
#[test]
fn a_counted_until_of_2000_is_not_cut() {
    for mode in PD_MODES {
        let q = queue(&patch(UNTIL_2000, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(plan_any(&q, &is_loop), "{:?}: no loop", mode);
        assert!(!plan_any(&q, &is_post), "{:?}: a test of the limit", mode);
        assert_eq!(bangs(&q, &["go"]), ["end: 1999"], "{:?}", mode);
    }
}

/// `[r go]` -> `[2000(` -> `[until]` counting a `[f]` / `[+ 1]` pair, `[moses 1999]` printing the last count.
const UNTIL_2000: &str = "#N canvas 0 0 600 400 10;\n\
        #X obj 20 20 r go;\n\
        #X msg 20 50 2000;\n\
        #X obj 20 80 until;\n\
        #X obj 20 110 f;\n\
        #X obj 80 110 + 1;\n\
        #X obj 20 140 moses 1999;\n\
        #X obj 100 170 print end;\n\
        #X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n\
        #X connect 3 0 4 0;\n\
        #X connect 4 0 3 1;\n\
        #X connect 3 0 5 0;\n\
        #X connect 5 1 6 0;\n";

/// A re-entry that never stops (msgloop-deepn: `[f]` -> `[+ 1]` back into `[f]`, each count first stored in a
/// second `[f]`) ends at Pd's limit with one post instead of recursing without end: `[f]` outputs count `v` at
/// nested outlet call 3 + 2v, so the 1000th is `[+ 1]`'s at count 498, the last one stored (libpd's trace).
#[test]
fn a_reentry_that_never_stops_ends_at_the_limit() {
    for mode in PD_MODES {
        let q = queue(&patch(&row("msgloop-deepn"), mode))
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(bangs(&q, &["go", "show"]), [POST, "val: 498"], "{:?}", mode);
    }
}

/// The four patches above under `--max-message-depth=<lim>` (the thumbv7em default 128, an odd 65, and Pd's 1000):
/// the outlet call that would be the event's `lim`-th nested one fails as Pd's 1000th does, so each stops where Pd's
/// rule (`stackcount_add`, src/m_obj.c :368-374) puts it at that count. Counting `[r]`'s outlet as call 1:
/// - msgloop-deep: `[f]` outputs `v` at call 3 + 3v, `[+ 1]` at 4 + 3v, `[moses]` at 5 + 3v; under 900 the loop to
///   300 overflows too, so `go2` posts once and `[print done300]` never prints.
/// - msgloop-deept: `[f]` outputs `v` at 3 + 4v, the `[t b f f]`'s three outlets at 4 + 4v, `[+ 1]` at 5 + 4v,
///   `[moses]` at 6 + 4v. At 128 = 4 + 4 * 31 the `[t]`'s right outlet fails at level 31 (val 30; its three outlets
///   and the 31 levels below post: 34); at 65 = 5 + 4 * 15 `[+ 1]` fails at level 15 after the `[t]` stored 15 (that
///   call and the level's left outlet post, then the 15 levels below: 17).
/// - msgloop-deepn: `[f]` outputs `v` (stored first) at 3 + 2v, `[+ 1]` at 4 + 2v. At 128 = 4 + 2 * 62 `[+ 1]` fails
///   after 62 is stored; at 65 = 3 + 2 * 31 `[f]`'s output of 31 fails, so 30 is the last stored.
/// - the counted `until` of 2000 holds no test of the limit, and runs whole at any limit.
#[test]
fn max_message_depth_moves_the_limit() {
    let deept = |posts: usize, val: u32| {
        let mut w = vec![POST.to_string(); posts];
        w.push(format!("val: {}", val));
        w
    };
    let deep_short = [POST, "last600: bang", POST, POST, "last600: bang"].map(String::from);
    let deep_pd = [POST, "last600: bang", "done300: 300", POST, "last600: bang"].map(String::from);
    let cases: [(u32, [String; 5], Vec<String>, u32); 3] = [
        (128, deep_short.clone(), deept(34, 30), 62),
        (65, deep_short, deept(17, 15), 30),
        (1000, deep_pd, deept(252, 248), 498),
    ];
    for (lim, deep, deept, deepn) in cases {
        for mode in PD_MODES {
            let at = |p: &Patch| {
                queue_at(p, Some(lim)).unwrap_or_else(|e| panic!("{} {:?}: {}", lim, mode, e))
            };
            let q = at(&patch(&row("msgloop-deep"), mode));
            assert_eq!(
                bangs(&q, &["go", "go2", "go"]),
                deep,
                "deep {} {:?}",
                lim,
                mode
            );
            let q = at(&patch(&row("msgloop-deept"), mode));
            assert_eq!(
                bangs(&q, &["go", "show"]),
                deept,
                "deept {} {:?}",
                lim,
                mode
            );
            let q = at(&patch(&row("msgloop-deepn"), mode));
            let want = [POST.to_string(), format!("val: {}", deepn)];
            assert_eq!(bangs(&q, &["go", "show"]), want, "deepn {} {:?}", lim, mode);
            let q = at(&patch(UNTIL_2000, mode));
            assert!(!plan_any(&q, &is_post), "until {} {:?}", lim, mode);
            assert_eq!(
                bangs(&q, &["go"]),
                ["end: 1999"],
                "until {} {:?}",
                lim,
                mode
            );
        }
    }
}
