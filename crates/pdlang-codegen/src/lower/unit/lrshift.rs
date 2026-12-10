//! `lrshift~` inside a reblocked canvas: Pd's kernel (`extra/lrshift~/lrshift~.c` at f009fd8d) over the canvas's block
//! length, as an emitted block unit of the region's inner cut (`unit/region.rs`).
//!
//! At the root a `lrshift~` is the C external run by the externals runtime over the patch's 64-sample tick (`unit/ext.rs`); inside
//! a region its vector is the window of `N` samples, so its body is emitted here over `UnitCall::n`. Pd's
//! `lrshift_tilde_dsp` takes the creation argument (a float stored in an `int`: truncated toward zero), clamps it to
//! `[-n, n]` for the vector length `n`, and runs:
//!
//! - a shift `s >= 0` (`leftshift_perform`): `out[i] = in[i + s]` for `i < n - s`, then `s` zeros;
//! - a shift `s < 0` (`rightshift_perform`, from the end): `out[i] = in[i + s]` for `i >= -s`, the first `-s` zeros.
//!
//! The input and output are separate vectors (Pd frees a box's input signals only after its `dsp` method), and the
//! kernel copies samples, so it is exact in every mode and float type.

use super::fft::{elem, for_range, load_f, store_f};
use super::{UnitBody, UnitCall, UnitClass};
use pdlang_front::pdparse::{Arg, Node};

/// The class name.
pub(in crate::lower) const LRSHIFT: &str = "lrshift~";

/// The shift a `lrshift~` box asks for: its creation argument as Pd's `t_floatarg` (binary32) truncated toward zero
/// (C's float to `int`), 0 without one; `None` for an argument that is no number (the external layer refuses the box).
fn shift_arg(node: &Node) -> Option<i64> {
    match node.args.as_slice() {
        [] => Some(0),
        [Arg::Num(x)] => Some((*x as f32) as i64),
        _ => None,
    }
}

/// The emitted class of the `lrshift~` box `node` inside a region: one signal inlet, one outlet.
pub(in crate::lower) fn region_class(node: &Node) -> Option<UnitClass> {
    (node.name == LRSHIFT).then_some(())?;
    Some(UnitClass {
        n_in: 1,
        n_out: 1,
        body: UnitBody::Shift(shift_arg(node)?),
    })
}

/// The shift Pd's kernel runs for the argument `shift` over a vector of `n` samples (`lrshift_tilde_dsp`'s clamp).
pub(in crate::lower) fn clamped(shift: i64, n: usize) -> i64 {
    shift.clamp(-(n as i64), n as i64)
}

/// The body of `lrshift~ shift` over `call.n` samples: input vector 0 shifted into output vector 0.
pub(in crate::lower) fn lrshift_body(call: &UnitCall<'_, '_>, shift: i64) {
    let (ctx, builder) = (call.ctx, call.builder);
    let (i32t, f32t) = (ctx.i32_type(), ctx.f32_type());
    let func = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("builder is inside a function");
    let c32 = |v: u64| i32t.const_int(v, false);
    let n = call.n as u64;
    let s = clamped(shift, call.n);
    let (input, out) = (call.ins[0], call.outs[0]);
    // The samples copied: `out[i] = in[i + s]` over `[lo, hi)`; every other sample of the output is zero.
    let (lo, hi) = if s >= 0 {
        (0, n - s as u64)
    } else {
        ((-s) as u64, n)
    };
    let zero = f32t.const_zero();
    for (a, b) in [(0, lo), (hi, n)] {
        if a < b {
            for_range(
                ctx,
                builder,
                func,
                "lrshift.zero",
                c32(a),
                c32(b),
                &mut |i| {
                    store_f(builder, elem(builder, f32t, out, i, "lrshift.zp"), zero);
                },
            );
        }
    }
    if lo < hi {
        for_range(
            ctx,
            builder,
            func,
            "lrshift.copy",
            c32(lo),
            c32(hi),
            &mut |i| {
                let j = if s >= 0 {
                    builder
                        .build_int_add(i, c32(s as u64), "lrshift.src")
                        .unwrap()
                } else {
                    builder
                        .build_int_sub(i, c32((-s) as u64), "lrshift.src")
                        .unwrap()
                };
                let v = load_f(
                    builder,
                    f32t,
                    elem(builder, f32t, input, j, "lrshift.ip"),
                    "lrshift.v",
                );
                store_f(builder, elem(builder, f32t, out, i, "lrshift.op"), v);
            },
        );
    }
}

#[cfg(test)]
#[path = "lrshift_tests.rs"]
mod lrshift_tests;
