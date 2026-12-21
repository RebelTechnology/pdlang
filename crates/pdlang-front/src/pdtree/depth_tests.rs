//! Canvas nesting is loaded up to [`pdparse::MAX_CANVAS_DEPTH`] levels and a patch up to [`pdparse::MAX_CANVASES`]
//! canvases; past either the patch is refused at the `#N canvas` record (an abstraction instance at its box), never by
//! a stack overflow or a node number that does not fit 32 bits. The bodies that recurse run on a thread of
//! [`STACK_BYTES`]: a debug build spends about 9 KB of stack per nesting level, and the 2 MB test thread overflows near
//! 230 levels.

use super::*;
use crate::pdparse::{CompatMode, MAX_CANVASES, MAX_CANVAS_DEPTH};

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// The stack of the thread a recursing body runs on.
const STACK_BYTES: usize = 256 << 20;

/// The nesting past which the debug `pdlang` overflowed its 10 MB main thread before the limits (measured: about 1150).
const DEBUG_OVERFLOW_NESTING: usize = 1200;

/// `n` nested `[pd sK]` sub-patches (record k + 1 opens depth k + 2), the innermost holding `osc~ -> outlet~`, each
/// level passing it out, into a root `dac~`.
fn nested(n: usize) -> String {
    let mut t = String::from("#N canvas 0 0 400 400 12;\n");
    for i in 0..n {
        t.push_str(&format!("#N canvas 0 0 400 400 s{} 0;\n", i));
    }
    t.push_str("#X obj 10 10 osc~ 440;\n#X obj 10 50 outlet~;\n#X connect 0 0 1 0;\n");
    for i in (0..n).rev() {
        t.push_str(&format!("#X restore 10 10 pd s{};\n", i));
        if i > 0 {
            t.push_str("#X obj 10 50 outlet~;\n#X connect 0 0 1 0;\n");
        }
    }
    t.push_str("#X obj 10 50 dac~;\n#X connect 0 0 1 0;\n");
    t
}

/// `n` sibling `[pd sK]` sub-patches of the root (record k + 1 opens canvas k + 2), each empty.
fn siblings(n: usize) -> String {
    let mut t = String::from("#N canvas 0 0 400 400 12;\n");
    for i in 0..n {
        t.push_str(&format!(
            "#N canvas 0 0 400 400 s{} 0;\n#X restore 10 10 pd s{};\n",
            i, i
        ));
    }
    t.push_str("#X obj 10 10 osc~ 440;\n#X obj 10 50 dac~;\n#X connect 0 0 1 0;\n");
    t
}

/// `f` on a thread of [`STACK_BYTES`].
fn big<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(s, f)
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

/// The parse error of a load that must fail at the parse.
fn parse_error(r: Result<(Patch, LoadInfo), LoadError>) -> ParseError {
    match r {
        Err(LoadError::Parse(e)) => e,
        Err(LoadError::Refused(e)) => panic!("refused, not a parse error: {:?}", e),
        Ok(_) => panic!("loads"),
    }
}

#[test]
fn nesting_past_the_debug_overflow_depth_loads_in_every_mode() {
    let t = nested(DEBUG_OVERFLOW_NESTING);
    for m in MODES {
        let ok = big(|| {
            load_patch_file_mode("nest.pd", &t, m).map(|(p, _)| {
                ["osc~", "dac~"]
                    .iter()
                    .all(|c| p.nodes.iter().any(|n| n.name == *c))
            })
        });
        assert!(matches!(ok, Ok(true)), "{:?}", m);
    }
}

#[test]
fn a_canvas_past_the_depth_limit_is_refused_at_its_header() {
    // the canvas at depth MAX + 1 is opened by record MAX + 1; nothing recurses before the check
    let t = nested(MAX_CANVAS_DEPTH as usize);
    let want = format!(
        "this canvas is nested {} deep (sub-patches and abstraction instances), more than pdlang's limit of {} \
         (MAX_CANVAS_DEPTH)",
        MAX_CANVAS_DEPTH + 1,
        MAX_CANVAS_DEPTH
    );
    for m in MODES {
        let e = parse_error(load_patch_file_mode("nest.pd", &t, m));
        assert_eq!(
            (e.record, e.reason.as_str()),
            (MAX_CANVAS_DEPTH as usize + 1, want.as_str()),
            "{:?}",
            m
        );
    }
    let e = pdparse::parse_patch(&t).expect_err("refused");
    assert_eq!(
        (e.record, e.reason.as_str()),
        (MAX_CANVAS_DEPTH as usize + 1, want.as_str())
    );
    // the deepest nesting allowed passes the check (its load is the slow test above at a smaller depth)
    assert!(pdparse::canvas_limit(MAX_CANVAS_DEPTH, 1).is_none());
}

#[test]
fn a_canvas_past_the_count_limit_is_refused_at_its_header() {
    // MAX sibling sub-patches make MAX + 1 canvases with the root: the last one's header is record 2 MAX
    let t = siblings(MAX_CANVASES);
    let want = format!(
        "this canvas is canvas {} of the patch (sub-patches and abstraction instances), more than pdlang's limit of {} \
         (MAX_CANVASES)",
        MAX_CANVASES + 1,
        MAX_CANVASES
    );
    for m in MODES {
        let e = parse_error(load_patch_file_mode("sib.pd", &t, m));
        assert_eq!(
            (e.record, e.reason.as_str()),
            (2 * MAX_CANVASES, want.as_str()),
            "{:?}",
            m
        );
    }
    let e = pdparse::parse_patch(&t).expect_err("refused");
    assert_eq!(
        (e.record, e.reason.as_str()),
        (2 * MAX_CANVASES, want.as_str())
    );
    // one fewer loads, and its last canvas's nodes still have 32-bit numbers
    let t = siblings(MAX_CANVASES - 1);
    for m in MODES {
        let (p, _) = load_patch_file_mode("sib.pd", &t, m).expect("loads");
        assert!(
            p.nodes
                .iter()
                .all(|n| u32::try_from(n.index.index()).is_ok()),
            "{:?}",
            m
        );
    }
}

#[test]
fn an_abstraction_past_the_depth_limit_is_refused_at_its_box() {
    // `pdepth_k.pd` holds `[pdepth_{k+1}]`: the root's box is depth 2, `pdepth_k`'s instance depth k + 1, so the box
    // of `pdepth_MAX` (in `pdepth_{MAX-1}.pd`) is the first past the limit
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_depth_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let n = MAX_CANVAS_DEPTH as usize + 3;
    let body = |inner: &str| {
        format!(
            "#N canvas 0 0 400 400 12;\n#X obj 10 10 {};\n#X obj 10 50 outlet~;\n#X connect 0 0 1 0;\n",
            inner
        )
    };
    for k in 1..=n {
        let inner = if k == n {
            "osc~ 440".to_string()
        } else {
            format!("pdepth_{}", k + 1)
        };
        std::fs::write(d.join(format!("pdepth_{}.pd", k)), body(&inner)).unwrap();
    }
    let root = d.join("pdepth_root.pd");
    let text = "#N canvas 0 0 400 400 12;\n#X obj 10 10 pdepth_1;\n#X obj 10 50 dac~;\n#X connect 0 0 1 0;\n";
    std::fs::write(&root, text).unwrap();
    let at = format!(
        "{}:2:1: error: abstraction `pdepth_{}` (`{}`): this canvas is nested {} deep",
        d.join(format!("pdepth_{}.pd", MAX_CANVAS_DEPTH - 1))
            .display(),
        MAX_CANVAS_DEPTH,
        d.join(format!("pdepth_{}.pd", MAX_CANVAS_DEPTH)).display(),
        MAX_CANVAS_DEPTH + 1
    );
    for m in MODES {
        let r = big(
            || match load_patch_file_mode(root.to_str().unwrap(), text, m) {
                Err(LoadError::Refused(e)) => Ok(e),
                Err(LoadError::Parse(e)) => Err(format!("a parse error: {:?}", e)),
                Ok(_) => Err("loads".to_string()),
            },
        );
        let e = r.unwrap_or_else(|w| panic!("{:?}: {}", m, w));
        assert_eq!(e.len(), 1, "{:?}: {:?}", m, e);
        assert!(e[0].to_string().starts_with(&at), "{:?}: {}", m, e[0]);
    }
    let _ = std::fs::remove_dir_all(&d);
}
