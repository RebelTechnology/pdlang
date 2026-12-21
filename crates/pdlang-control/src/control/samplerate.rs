//! Vanilla Pd's `samplerate~` in libpd / pdlang mode (`src/d_ugen.c` at pure-data f009fd8d, `samplerate_tilde_new`,
//! `samplerate_tilde_bang`, `canvas_getsr`), lowered on the run-time control queue. hvcc mode keeps its own route
//! (libs/pd/samplerate~.pd expanded on the same queue, `queue_libs.rs`).
//!
//! `samplerate~` is a control object (the `~` is only its name): one inlet that takes `bang` and nothing else, one
//! float outlet, no state and no output at creation. A bang sends `canvas_getsr(canvas)` out of the outlet: the
//! host's sample rate (`sys_getsr()`) times `upsample / downsample` of the first `block~` / `switch~` in the box's
//! canvas and in each owner canvas up to the top one. Its class has no argument types, so an argument list is
//! accepted and ignored.
//!
//! The queue reads the host's rate through the same `QE::Sr` (`(float) sr`, set by `pdlang_init`) that `metro`,
//! `delay` and hvcc's `system samplerate` read, so the value follows the rate the host initialised the patch with.
//! [`lower_pd_samplerate`] renames each box to [`PD_SAMPLERATE`] before every other rewrite (a name ending in `~`
//! would make the box a signal object) and puts the canvas factor in its first argument: both the factors are
//! powers of two, so the product is exact in a float whatever its order. A `block~` / `switch~` whose arguments Pd
//! would coerce or reject (a symbol argument, an up- or down-sampling that is not a power of two) makes the box
//! refused by name instead, as does an owner canvas whose chain the front end did not record.

use super::{Arg, BinOp, Node, NodeKind, Patch, QAtom, QSim, QStmt, QE, QV};
use pdlang_front::compat::ClassModel;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "samplerate_tests.rs"]
mod samplerate_tests;

/// The class name a pd-mode `samplerate~` box has from [`lower_pd_samplerate`] on.
pub(crate) const PD_SAMPLERATE: &str = "@pd samplerate";

/// A message `samplerate~` has no method for (Pd posts an error and outputs nothing).
pub(crate) const SAMPLERATE_NO_METHOD_REFUSAL: &str =
    "takes a bang only: a float, symbol or list message into it (Pd posts an error) is not lowered";

/// A refusal of the box `n` under the class name Pd (and the patch) knows it by, not the generated one.
pub(crate) fn err<T: From<Diag>>(n: &Node, what: &str) -> T {
    T::from(
        diag!("control: `samplerate~` (node {}): {}", n.index, what)
            .at_node(n.index, "samplerate~"),
    )
}

/// The prefix of the refusal for a `block~` / `switch~` whose rate factor is not built.
pub(crate) const SAMPLERATE_BLOCK_REFUSAL: &str =
    "multiplies the sample rate by the up- and down-sampling of the `block~` / `switch~` in its canvas and in each \
     owner canvas; this one is not built:";

/// Is `n` a `samplerate~` box [`lower_pd_samplerate`] renamed?
pub(crate) fn is_pd_samplerate_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == PD_SAMPLERATE
}

fn is_raw_samplerate(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "samplerate~"
}

/// Does a libpd / pdlang-mode patch hold a `samplerate~` box [`lower_pd_samplerate`] has not renamed yet?
pub(crate) fn has_raw_samplerate(patch: &Patch) -> bool {
    patch.compat.rules().class_model() == ClassModel::Pd
        && patch.nodes.iter().any(is_raw_samplerate)
}

/// A box of Pd's `block~` class (`switch~` is a second creator of it).
fn is_block_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "block~" | "switch~")
}

/// The canvas a node of a flattened patch belongs to (`Patch::hv_tree`; the root is 0).
fn canvas_of(i: NodeId) -> usize {
    i.canvas()
}

/// `1 << ilog2(x) == x` of `block_set`, for an `x` of at least 1.
fn pow2(x: i64) -> bool {
    x >= 1 && x & (x - 1) == 0
}

/// `(upsample, downsample)` of a `block~` / `switch~` box as `block_set` computes them from its third argument, or
/// the reason Pd would coerce or reject it.
fn block_factors(n: &Node) -> Result<(i64, i64), Diag> {
    let shown =
        |why: &str| diag!("`{}` (node {}) {}", n.name, n.index, why).at_node(n.index, &n.name);
    if n.args.iter().take(4).any(|a| matches!(a, Arg::Sym(_))) {
        return Err(shown("has a symbol where Pd wants a float"));
    }
    let f = match n.args.get(2) {
        Some(Arg::Num(v)) => *v as f32,
        _ => 0.0,
    };
    let (up, down) = if f <= 0.0 {
        (1, 1)
    } else if f >= 1.0 {
        if f >= 1e9 {
            return Err(shown("has an up-sampling that is not a power of two"));
        }
        (f as i64, 1)
    } else {
        // `downsample = 1.0 / fupsample` in double, truncated to int
        let d = 1.0f64 / (f as f64);
        if d >= 1e9 {
            return Err(shown("has a down-sampling that is not a power of two"));
        }
        (1, d as i64)
    };
    if !pow2(up) {
        return Err(shown("has an up-sampling that is not a power of two"));
    }
    if !pow2(down) {
        return Err(shown("has a down-sampling that is not a power of two"));
    }
    Ok((up, down))
}

/// `canvas_getsr`'s factor for the `samplerate~` box `n` of `p`: the product, over its canvas and each owner canvas,
/// of `upsample / downsample` of the canvas's first `block~` / `switch~`; or the reason it is not built.
fn rate_factor(p: &Patch, n: &Node) -> Result<f32, Diag> {
    let mut c = canvas_of(n.index);
    let mut factor = 1.0f32;
    loop {
        let first = p
            .nodes
            .iter()
            .filter(|m| is_block_box(m) && canvas_of(m.index) == c)
            .min_by_key(|m| m.index);
        if let Some(b) = first {
            let (up, down) = block_factors(b)?;
            factor *= (up as f32) / (down as f32);
        }
        if c == 0 {
            return Ok(factor);
        }
        match p.hv_tree.get(&c) {
            Some((parent, _)) if *parent != c => c = *parent,
            _ => {
                // The owner chain is unknown: only a patch whose every `block~` / `switch~` leaves the rate alone
                // can be answered.
                for b in p.nodes.iter().filter(|m| is_block_box(m)) {
                    if block_factors(b)? != (1, 1) {
                        return Err(diag!(
                            "`{}` (node {}) changes the rate and the owner canvas of the `samplerate~` is not known",
                            b.name, b.index
                        ).at_node(b.index, &b.name));
                    }
                }
                return Ok(1.0);
            }
        }
    }
}

/// libpd / pdlang mode: every `samplerate~` box becomes a [`PD_SAMPLERATE`] box whose only argument is the canvas
/// factor of Pd's `canvas_getsr` (a number), or the reason the factor is not built (a symbol: [`refusal`] reports
/// it). Its own argument list is dropped (Pd ignores it). A patch without one, and hvcc mode, are returned unchanged.
pub(crate) fn lower_pd_samplerate(patch: &Patch) -> Patch {
    let mut p = patch.clone();
    if !has_raw_samplerate(patch) {
        return p;
    }
    for n in p.nodes.iter_mut().filter(|n| is_raw_samplerate(n)) {
        let arg = match rate_factor(patch, n) {
            Ok(f) => Arg::Num(f as f64),
            Err(why) => Arg::Sym(why.into_text()),
        };
        n.name = PD_SAMPLERATE.to_string();
        n.args = vec![arg];
    }
    p
}

/// Why a [`PD_SAMPLERATE`] box is not lowered, if it is not.
pub(crate) fn refusal(n: &Node) -> Option<String> {
    match n.args.first() {
        Some(Arg::Sym(why)) => Some(format!("{} {}", SAMPLERATE_BLOCK_REFUSAL, why)),
        _ => None,
    }
}

/// The canvas factor [`lower_pd_samplerate`] put in the box.
fn factor_of(n: &Node) -> f32 {
    match n.args.first() {
        Some(Arg::Num(f)) => *f as f32,
        _ => 1.0,
    }
}

impl<'a> QSim<'a> {
    /// A message into the [`PD_SAMPLERATE`] node `node` (libpd / pdlang mode): a bang (or the empty list, which is
    /// one) sends the host's rate times the canvas factor out of the outlet; anything else Pd has no method for.
    pub(super) fn pd_samplerate_q(
        &mut self,
        node: NodeId,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let Some(why) = refusal(n) {
            return Err(err(n, &why));
        }
        if inlet > InletIdx::new(0) {
            return Err(err::<Diag>(n, "has no inlet but the first").code(Code::HvccPort));
        }
        // `pd_defaultlist`: a list of no atom is a bang; a leading `list` selector is the same.
        let body: &[QAtom] = match msg {
            [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
            _ => msg,
        };
        match body {
            [QAtom::Bang] | [] => {
                let sr = self.let_(out, QE::Sr)?;
                let f = factor_of(n);
                let v = if f == 1.0 {
                    sr
                } else {
                    self.bin(n, out, BinOp::Mul, sr, QV::K(f))?
                };
                self.emit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &[QAtom::F(v)],
                    out,
                    depth,
                )
            }
            _ => Err(err::<Diag>(n, SAMPLERATE_NO_METHOD_REFUSAL).code(Code::NoMethod)),
        }
    }
}
