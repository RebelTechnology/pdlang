//! A control loop through a box's own hot inlet on the run-time queue (tests/patches/selfconn/slc_i_qhotloop.pd:
//! `[r pin]` -> `metro 400` -> `[1(` -> `+ 1`, whose outlet 0 feeds its own inlet 0). Each pass round the loop is
//! one of Pd's nested outlet calls, so Pd recurses until its limit (`STACKITER`, src/m_obj.c :357-387), posts
//! `error: stack overflow` once (`outlet_stackerror`, :570-572) and unwinds: one post per metro tick. The pd modes'
//! queue plan tests the limit in the loop and does the same on the reference machine (libpd's trace: a post at 0,
//! 400 and 800 ms of the suite's 48128 frames at 48 kHz). hvcc fails at generation on the patch, and hvcc mode
//! refuses it.
use super::super::*;
use crate::pdparse::CompatMode;

const PATCH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/patches/selfconn/slc_i_qhotloop.pd"
);
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SR: f64 = 48000.0;

fn patch(mode: CompatMode) -> Patch {
    let text = std::fs::read_to_string(PATCH).expect("row patch");
    let mut p = crate::pdtree::parse_patch_file("t.pd", &text).expect("parses");
    p.compat = mode;
    p
}

/// `f` on a thread of `CTL_STACK_BYTES` (as `ControlPlan::build` runs; each nested run of the reference machine is a
/// native call).
fn big<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, f)
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

/// The queue plan of `p` (`ControlPlan::build` as the driver runs it, every plain receive a host input).
fn queue(p: &Patch) -> QueuePlan {
    big(|| {
        ControlPlan::build(&desugar_gui(p))
            .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
            .expect("builds")
    })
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

fn is_post(s: &QStmt) -> bool {
    matches!(s, QStmt::Print { label, atoms } if label == "error"
        && matches!(atoms.as_slice(), [QAtom::Sym(a), QAtom::Sym(b)] if a == "stack" && b == "overflow"))
}

/// The loop the self-connection forms tests Pd's limit (its plan holds the post: without it the loop has no exit and
/// the compiled patch never returns), and the reference machine posts once per metro tick, as libpd does.
#[test]
fn a_hot_inlet_self_loop_stops_at_pds_limit() {
    for mode in PD_MODES {
        let q = queue(&patch(mode));
        let looped = q
            .targets
            .iter()
            .any(|t| any(&t.body, &|s| matches!(s, QStmt::Loop { .. })));
        assert!(looped, "{:?}: the self-connection forms a loop", mode);
        let posts = q.targets.iter().any(|t| any(&t.body, &is_post));
        assert!(posts, "{:?}: the loop tests Pd's limit and posts", mode);
        let ev: Vec<HostEvent> = vec![Ok((hv_hash_str("pin"), 0.0, Vec::new())), Err(48128)];
        let prints = big(|| q.run_host(SR, &ev).0);
        let got: Vec<String> = prints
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
                format!("{:.3} {}: {}", ts as f64 * 1000.0 / SR, l, s.join(" "))
            })
            .collect();
        let want = [
            "0.000 error: stack overflow",
            "400.000 error: stack overflow",
            "800.000 error: stack overflow",
        ];
        assert_eq!(got, want, "{:?}", mode);
    }
}

/// hvcc mode refuses the patch with hvcc's reason: hvcc fails at generation on a control self-connection (its
/// hv2ir raises ValueError in `remove_connection`), as the static schedule and an expanded box's refusal say.
#[test]
fn hvcc_mode_refuses_the_self_connection_as_hvcc_fails() {
    let p = patch(CompatMode::Hvcc);
    let e = big(|| build_queue(&desugar_gui(&p))).expect_err("refused");
    assert_eq!(
        e.text(),
        "control: `+` (node 3): is connected to its own inlet (outlet 0 -> inlet 0): hvcc fails at generation on a \
         control self-connection, so it is not supported"
    );
}
