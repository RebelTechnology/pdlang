//! A signal chain is resolved up to [`MAX_SIGNAL_DEPTH`] levels and refused past it, by the box at the first level
//! past the limit, never by a stack overflow. Each body runs on a thread of [`STACK_BYTES`]: a debug build spends
//! about 20 KB of stack per chain level (the resolver, the emission and the drop of the `Signal` tree), so a chain at
//! the limit needs about 40 MB, and today's 2 MB test thread overflows near 100 levels.

use super::MAX_SIGNAL_DEPTH;
use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// The stack of the thread each test body runs on.
const STACK_BYTES: usize = 256 << 20;

/// `osc~ 440 -> *~ 1 x n -> dac~` (both inlets): node 0 the `osc~`, 1..=n the `*~`, n + 1 the `dac~`; the `dac~`'s
/// input is n + 1 levels deep.
fn chain(n: usize) -> String {
    let mut t = String::from("#N canvas 0 0 400 400 12;\n#X obj 10 10 osc~ 440;\n");
    for i in 0..n {
        t.push_str(&format!("#X obj 10 {} *~ 1;\n", 30 + i));
    }
    t.push_str("#X obj 10 9000 dac~;\n");
    for i in 0..n {
        t.push_str(&format!("#X connect {} 0 {} 0;\n", i, i + 1));
    }
    t.push_str(&format!("#X connect {} 0 {} 0;\n", n, n + 1));
    t.push_str(&format!("#X connect {} 0 {} 1;\n", n, n + 1));
    t
}

/// The lowering of `text` in `mode` (`Ok` once the module verifies), on a thread of [`STACK_BYTES`].
fn lower(text: String, mode: CompatMode) -> Result<(), String> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(s, move || {
                let mut p = pdparse::parse_patch(&text).expect("parses");
                p.compat = mode;
                let ctx = Context::create();
                let m = build_module_from_graph(&ctx, "m", &p)?;
                m.verify().map_err(|e| e.to_string())
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

#[test]
fn a_chain_at_the_limit_compiles_in_every_mode() {
    for m in MODES {
        assert_eq!(lower(chain(MAX_SIGNAL_DEPTH - 1), m), Ok(()), "{:?}", m);
    }
}

#[test]
fn a_chain_past_the_limit_is_refused_by_the_first_box_past_it() {
    for m in MODES {
        // n = MAX: the `osc~` (node 0) is level MAX + 1
        let e = lower(chain(MAX_SIGNAL_DEPTH), m).expect_err("refused");
        assert_eq!(
            e,
            format!(
                "`osc~` (node 0): the signal chain through it is more than {} objects deep, pdlang's limit \
                 (MAX_SIGNAL_DEPTH)",
                MAX_SIGNAL_DEPTH
            ),
            "{:?}",
            m
        );
        // twice the limit: the box MAX + 1 levels above the `dac~` (node 2 MAX + 1)
        let n = 2 * MAX_SIGNAL_DEPTH;
        let e = lower(chain(n), m).expect_err("refused");
        assert!(
            e.starts_with(&format!("`*~` (node {}): ", n - MAX_SIGNAL_DEPTH)),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn a_refusal_releases_its_levels() {
    // one thread: the refused chain's levels are released, so the chain at the limit still compiles after it
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(s, || {
                for (n, ok) in [
                    (MAX_SIGNAL_DEPTH, false),
                    (MAX_SIGNAL_DEPTH - 1, true),
                    (MAX_SIGNAL_DEPTH + 5, false),
                    (MAX_SIGNAL_DEPTH - 1, true),
                ] {
                    let mut p = pdparse::parse_patch(&chain(n)).expect("parses");
                    p.compat = CompatMode::Libpd;
                    let ctx = Context::create();
                    assert_eq!(
                        build_module_from_graph(&ctx, "m", &p).is_ok(),
                        ok,
                        "n = {}",
                        n
                    );
                }
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
}
