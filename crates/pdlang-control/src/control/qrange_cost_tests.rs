//! The interval fold's cost (`qrange.rs`): a long chain of boxes, each asking a question about a value defined many
//! boxes before it, is folded with work that grows about linearly in the chain's length. The work is counted, not
//! timed ([`super::work`]): the statements the fold's walks read and the `QSim::fixed_cell` evaluations.
use super::{work, Work};
use crate::control::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const MODES: [CompatMode; 3] = [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc];

/// `[r go] -> [t b] -> [random 8]`, then `n` stages, each a `[t f f]` whose right outlet feeds `[select 1000] -> [print hit]`
/// (a case the drawn value can never take, so the fold drops it) and whose left outlet feeds the next stage. Each
/// stage's send is generated inside the one before, so the `select` of stage `k` asks about the draw `k` sends
/// deep, and in the pd modes the draw's set reads the `random`'s range, a cell no message changes.
fn chain(n: usize) -> String {
    let mut s = String::from(
        "#N canvas 0 0 400 300 10;\n#X obj 10 10 r go;\n#X obj 10 25 t b;\n#X obj 10 40 random 8;\n",
    );
    let mut wires = String::from("#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    let mut prev = 2;
    for k in 0..n {
        let t = 3 + 3 * k;
        let y = 70 + 30 * k;
        s += &format!(
            "#X obj 10 {y} t f f;\n#X obj 60 {y} select 1000;\n#X obj 140 {y} print hit;\n"
        );
        wires += &format!(
            "#X connect {prev} 0 {t} 0;\n#X connect {t} 1 {sel} 0;\n#X connect {sel} 0 {p} 0;\n",
            sel = t + 1,
            p = t + 2
        );
        prev = t;
    }
    s + &wires
}

/// The plan of `text` in `mode` and the fold's work building it (on the thread that builds it).
fn build(text: &str, mode: CompatMode) -> (Result<QueuePlan, Diag>, Work) {
    let mut p = crate::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    let p = desugar_gui(&p);
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                let w0 = work();
                let q = build_queue(&p);
                let w1 = work();
                (
                    q,
                    Work {
                        stmts: w1.stmts - w0.stmts,
                        fixed: w1.fixed - w0.fixed,
                    },
                )
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

fn has_print(b: &[QStmt]) -> bool {
    b.iter().any(|s| match s {
        QStmt::Print { .. } => true,
        QStmt::If(_, a, e) => has_print(a) || has_print(e),
        QStmt::Loop { body, .. } => has_print(body),
        _ => false,
    })
}

/// The chain's length.
const N: usize = 48;

/// A walk that reads each question's way down afresh reads about `9 N^2` statements (21168 at `N` = 48 in the pd
/// modes, 7632 in hvcc mode) and evaluates a fixed cell at each read (864); keeping the answers about each frame's
/// caller and each fixed cell, about `18 N` (864, 300) and once per cell and run of open frames (18).
#[test]
fn a_long_chain_of_questions_is_folded_in_linear_work() {
    for mode in MODES {
        let (q, w) = build(&chain(N), mode);
        let q = q.unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        // every `select 1000` is folded: no `print hit` is generated
        assert!(
            !q.targets.iter().any(|t| has_print(&t.body))
                && !q.procs.iter().any(|p| has_print(&p.body)),
            "{:?}: a print survived",
            mode
        );
        assert!(w.stmts <= 30 * N as u64, "{:?}: {:?}", mode, w);
        assert!(w.fixed <= N as u64, "{:?}: {:?}", mode, w);
        // doubling the chain about doubles the work
        let (_, w2) = build(&chain(2 * N), mode);
        assert!(
            4 * w2.stmts <= 10 * w.stmts,
            "{:?}: {:?} then {:?}",
            mode,
            w,
            w2
        );
    }
}
