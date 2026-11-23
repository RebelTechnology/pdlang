//! A reblocked canvas, `block~ N [overlap]` in a sub-patch, as a block unit (docs/DESIGN-block-unit.md 2.4; Pd's rule is
//! `src/d_ugen.c` 1113-1162 and `src/g_io.c` 198-309, 457-666 at f009fd8d).
//!
//! The canvas runs its objects over `N` samples every `hop / 64` ticks (`hop = N / overlap`). Each signal `inlet~` is a
//! ring of the last `N` samples the parent fed, 64 a tick; each signal `outlet~` an overlap-add ring that the parent
//! reads 64 samples a tick (zeroing them), so the output is delayed by `N - 64` samples and, for an overlap above 1,
//! the windows add. The unit's body does exactly that at the tick boundary:
//!
//! 1. the tick's 64 input samples are stored at slot `t` of each inlet ring (`t` counts ticks modulo `N / 64`);
//! 2. every `hop / 64` ticks (`t` a multiple of it: Pd's phase counts from the start of DSP) the inner graph runs as its
//!    own per-sample loop over `N` samples: sample `s` of the window is the ring's sample `(t + 1) * 64 + s` (the oldest
//!    first, zeros before the start), and each outlet's value is added to its ring at `t * 64 + s` (modulo `N`);
//! 3. 64 samples are read from each outlet ring at `t * 64` into the unit's output vector and zeroed.
//!
//! The inner graph is the stateless / self-contained subset of [`REGION_SIGNAL_OK`]; its objects' state (an `osc~`'s
//! phase) lives in the ctx like any other and advances `N` samples a run.

use super::super::switch::{args_ok, BLOCK_REBLOCK_REFUSAL, SWITCH_SIGNAL_OK, SWITCH_TWO_REFUSAL};
use super::super::{
    entry_alloca, eval_node, Builder, Context, IntPredicate, IntValue, Patch, PointerValue, Signal,
};
use super::{unit_out_key, TickEnv, UnitBody, UnitClass, TICK};
use pdlang_front::pdparse::{self, Arg, NodeKind};

/// The signal classes an inner graph may hold, with the canvas's own `inlet~` / `outlet~`.
pub(in crate::lower) const REGION_SIGNAL_OK: &[&str] = SWITCH_SIGNAL_OK;

/// The ring state of one region in the ctx: the tick slot cell (`reg<R>_slot`), a ring of `N` words per `inlet~` and
/// per `outlet~`. Zeroed by `pdlang_init`.
#[derive(Clone)]
pub(in crate::lower) struct RegionRt<'ctx> {
    pub(in crate::lower) slot: PointerValue<'ctx>,
    pub(in crate::lower) ins: Vec<PointerValue<'ctx>>,
    pub(in crate::lower) outs: Vec<PointerValue<'ctx>>,
}

/// What a lowered region is: its `block~` box, the canvas and the block shape.
#[derive(Clone, Debug)]
pub(in crate::lower) struct Shape {
    /// Pd's block length `N` in samples (a multiple of 64).
    pub(in crate::lower) n: usize,
    /// The ticks between two runs, `N / overlap / 64`.
    pub(in crate::lower) period: usize,
    /// The canvas's signal `inlet~` nodes and `outlet~` nodes, in node order: the unit's inputs and outputs.
    pub(in crate::lower) ins: Vec<usize>,
    pub(in crate::lower) outs: Vec<usize>,
}

fn canvas_of(i: usize) -> usize {
    i / pdparse::SUB_BASE
}

fn err(n: &pdparse::Node, what: &str) -> String {
    format!("control: `{}` (node {}): {}", n.name, n.index, what)
}

/// A `block~` whose arguments reblock its canvas (the ones [`args_ok`] does not take).
pub(in crate::lower) fn is_region_block(n: &pdparse::Node) -> bool {
    n.kind == NodeKind::Object && n.name == "block~" && !args_ok(n)
}

/// The block length and ticks per run of the region `b` makes, or the refusal of its arguments.
fn params(b: &pdparse::Node) -> Result<(usize, usize), String> {
    let mut v = [0f64; 4];
    for (i, a) in b.args.iter().enumerate().take(4) {
        match a {
            Arg::Num(x) => v[i] = *x,
            Arg::Sym(s) => {
                return Err(err(
                    b,
                    &format!(
                        "the symbol argument `{}` of a reblocking `block~` is not built",
                        s
                    ),
                ))
            }
        }
    }
    if b.args.len() > 4 {
        return Err(err(
            b,
            "a `block~` with more than four arguments is not built",
        ));
    }
    let calc = if v[0] < 0.0 { 0 } else { v[0] as i64 };
    let n = if calc == 0 { 64 } else { calc };
    if n < 64 || n % 64 != 0 {
        return Err(err(
            b,
            &format!(
                "`block~ {}` is not built: a reblocked canvas is lowered only at a block size that is a multiple of 64 and at \
                 least 64 (Pd refuses a canvas whose size is not a multiple or divisor of the parent's: \"invalid reblocking\")",
                n
            ),
        ));
    }
    let overlap = if v[1] < 1.0 { 1 } else { v[1] as i64 };
    if ![1, 2, 4].contains(&overlap) {
        return Err(err(
            b,
            &format!(
                "`block~ {} {}`: an overlap of {} is not built (1, 2 and 4 are; Pd takes a power of 2)",
                n, overlap, overlap
            ),
        ));
    }
    if n / overlap < 64 {
        return Err(err(
            b,
            &format!(
                "`block~ {} {}`: the hop of {} samples is below one tick (64), whose start-up is not built",
                n,
                overlap,
                n / overlap
            ),
        ));
    }
    if v[2] != 0.0 && v[2] != 1.0 {
        return Err(err(
            b,
            "a `block~` that resamples (an up- / down-sampling argument) is not built",
        ));
    }
    if v[3] != 0.0 {
        return Err(err(b, "a `block~` with an offset argument is not built"));
    }
    Ok((n as usize, (n / overlap / 64) as usize))
}

/// Is canvas `k` the canvas `c` or a canvas below it? A canvas whose owner chain the front end did not record counts as
/// below (so a signal object of an unrecorded canvas is checked, never skipped).
fn within(p: &Patch, mut k: usize, c: usize) -> bool {
    let mut hops = 0;
    loop {
        if k == c {
            return true;
        }
        match p.canvases.get(&k) {
            Some((parent, _)) if *parent != k && hops < 64 => {
                k = *parent;
                hops += 1;
            }
            Some(_) => return false,
            None => return k != 0,
        }
    }
}

fn is_signal(n: &pdparse::Node) -> bool {
    n.name.ends_with('~') || pdparse::is_sig_let(&n.name)
}

/// The shape of the region the `block~` box `b` makes in `patch`, if it is one (the checks of [`check`] have passed).
pub(in crate::lower) fn shape_of(patch: &Patch, b: &pdparse::Node) -> Option<Shape> {
    if !is_region_block(b) {
        return None;
    }
    let (n, period) = params(b).ok()?;
    let canvas = canvas_of(b.index);
    let lets = |name: &str| {
        let mut v: Vec<usize> = patch
            .nodes
            .iter()
            .filter(|x| x.name == name && canvas_of(x.index) == canvas)
            .map(|x| x.index)
            .collect();
        v.sort_unstable();
        v
    };
    let (ins, outs) = (lets(pdparse::SIG_LET_IN), lets(pdparse::SIG_LET_OUT));
    if ins.is_empty() && outs.is_empty() {
        return None;
    }
    Some(Shape {
        n,
        period,
        ins,
        outs,
    })
}

/// The region of canvas `c`: its `block~` box and shape.
pub(in crate::lower) fn region_of_canvas(patch: &Patch, c: usize) -> Option<(usize, Shape)> {
    if c == 0 {
        return None;
    }
    patch
        .nodes
        .iter()
        .filter(|b| canvas_of(b.index) == c)
        .find_map(|b| shape_of(patch, b).map(|s| (b.index, s)))
}

/// The unit class of the region `block~` box `node` makes.
pub(in crate::lower) fn class_of(patch: &Patch, node: &pdparse::Node) -> Option<UnitClass> {
    shape_of(patch, node).map(|s| UnitClass {
        n_in: s.ins.len(),
        n_out: s.outs.len(),
        body: UnitBody::Region,
    })
}

/// libpd / pdlang mode: the refusal, if any, of the reblocking `block~` `b`; `Ok` when it is a region this build
/// lowers. A root-canvas `block~` is refused whenever its canvas holds a signal object (the toplevel sets the tick
/// length of the whole patch).
pub(in crate::lower) fn check(p: &Patch, b: &pdparse::Node) -> Result<(), String> {
    let c = canvas_of(b.index);
    // A canvas that holds no signal object (control objects and `samplerate~` only) runs no signal at the other block
    // size: its `block~` is not a region and keeps the rules of `samplerate~`.
    let signal: Vec<&pdparse::Node> = p
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && (n.name.ends_with('~') || pdparse::is_sig_let(&n.name))
                && !matches!(n.name.as_str(), "block~" | "switch~" | "samplerate~")
                && within(p, canvas_of(n.index), c)
        })
        .collect();
    if signal.is_empty() {
        return Ok(());
    }
    let outside = signal
        .iter()
        .filter(|n| {
            c == 0
                || !(REGION_SIGNAL_OK.contains(&n.name.as_str())
                    || n.name == pdparse::SIG_LET_IN
                    || n.name == pdparse::SIG_LET_OUT)
        })
        .min_by_key(|n| n.index);
    if let Some(s) = outside {
        // A kept `inlet~` / `outlet~` carries an internal name ("@let inlet~"): show the class the patch spells.
        let shown = s
            .name
            .strip_prefix("@let ")
            .unwrap_or(&s.name)
            .split(' ')
            .next()
            .unwrap_or(&s.name);
        return Err(err(
            b,
            &format!("{} `{}` (node {})", BLOCK_REBLOCK_REFUSAL, shown, s.index),
        ));
    }
    if c == 0 {
        return Ok(());
    }
    let (n, period) = params(b)?;
    // Pd runs a canvas with an overlap `O` at `O` times the parent's sample rate (`src/d_ugen.c` 1143), so an object whose
    // step depends on the rate (`osc~`, `phasor~`) would run at `1 / O` of its frequency; that scaling is not built.
    if n / (period * TICK as usize) > 1 {
        if let Some(s) = signal
            .iter()
            .filter(|s| matches!(s.name.as_str(), "osc~" | "phasor~"))
            .min_by_key(|s| s.index)
        {
            return Err(err(
                b,
                &format!(
                    "`{}` (node {}) inside a `block~` canvas with an overlap above 1 is not built (Pd runs the canvas at overlap \
                     times the sample rate)",
                    s.name, s.index
                ),
            ));
        }
    }
    let same_canvas = |n: &pdparse::Node| {
        n.kind == NodeKind::Object
            && n.index != b.index
            && matches!(n.name.as_str(), "block~" | "switch~")
    };
    if p.nodes
        .iter()
        .any(|n| same_canvas(n) && canvas_of(n.index) == c)
    {
        return Err(err(b, SWITCH_TWO_REFUSAL));
    }
    if p.nodes
        .iter()
        .any(|n| same_canvas(n) && canvas_of(n.index) != c && within(p, canvas_of(n.index), c))
    {
        return Err(err(
            b,
            "a `block~` / `switch~` canvas inside this reblocked `block~` canvas (or this one inside another) is not built",
        ));
    }
    if p.nodes
        .iter()
        .any(|n| is_region_block(n) && n.index != b.index && within(p, c, canvas_of(n.index)))
    {
        return Err(err(
            b,
            "a reblocked `block~` canvas inside another reblocked `block~` canvas is not built",
        ));
    }
    for e in &p.edges {
        let (Some(s), Some(d)) = (p.node(e.src_node), p.node(e.dst_node)) else {
            continue;
        };
        if d.index == b.index {
            let what = if s.name == "msg" && s.body.first().is_some_and(|t| t == "set") {
                "a `set` message into a reblocking `block~` (a run-time block size) is not built"
            } else {
                "a message into a reblocking `block~` is not built"
            };
            return Err(err(b, what));
        }
        if within(p, canvas_of(d.index), c) && d.index != b.index && !is_signal(s) {
            return Err(err(
                b,
                &format!(
                    "a float or message into `{}` (node {}) inside the reblocked canvas is not built (its kernel runs at the \
                     canvas's block size, which the message's tick does not reach)",
                    d.name.strip_prefix("@let ").unwrap_or(&d.name),
                    d.index
                ),
            ));
        }
    }
    if !p
        .nodes
        .iter()
        .any(|n| n.name == pdparse::SIG_LET_OUT && canvas_of(n.index) == c)
    {
        return Err(err(
            b,
            "a reblocking `block~` canvas without an `outlet~` is not built (its output is nothing to deliver)",
        ));
    }
    Ok(())
}

/// The ring cell types: one i32 slot cell and `n` words per ring.
pub(in crate::lower) fn alloc<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    st: &super::super::StateAlloc<'ctx>,
    r: usize,
    n_in: usize,
    n_out: usize,
    n: usize,
) -> Result<RegionRt<'ctx>, String> {
    let c = st.ctxp.ok_or_else(|| {
        "a reblocked canvas needs the ctx ABI: the render ABI does not carry one".to_string()
    })?;
    let f32t = ctx.f32_type();
    let slot = st.alloc(builder, ctx.i32_type().into(), &format!("reg{}_slot", r));
    builder
        .build_store(slot, ctx.i32_type().const_zero())
        .unwrap();
    let ring = |name: String| {
        let p = st.alloc_words(builder, c, f32t.into(), &name, n);
        builder
            .build_memset(
                p,
                4,
                ctx.i8_type().const_zero(),
                ctx.i32_type().const_int(n as u64 * 4, false),
            )
            .unwrap();
        p
    };
    Ok(RegionRt {
        slot,
        ins: (0..n_in)
            .map(|e| ring(format!("reg{}_in{}", r, e)))
            .collect(),
        outs: (0..n_out)
            .map(|p| ring(format!("reg{}_out{}", r, p)))
            .collect(),
    })
}

/// The inner graph of one region: its block shape, the memo keys its `inlet~` leaves are seeded under and the tree of
/// each `outlet~`.
pub(in crate::lower) struct Body {
    pub(in crate::lower) n: usize,
    pub(in crate::lower) period: usize,
    pub(in crate::lower) in_keys: Vec<usize>,
    pub(in crate::lower) trees: Vec<Signal>,
}

impl Body {
    pub(in crate::lower) fn new(sh: &Shape, trees: Vec<Signal>) -> Body {
        Body {
            n: sh.n,
            period: sh.period,
            in_keys: sh.ins.iter().map(|i| unit_out_key(*i, 0)).collect(),
            trees,
        }
    }
}

/// Emit one tick of region `body` over the ring state `rt`: `ins` are the tick's input vectors, `outs` its output vectors.
pub(in crate::lower) fn emit<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    ins: &[PointerValue<'ctx>],
    outs: &[PointerValue<'ctx>],
) {
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let (f32t, i32t, i64t) = (ctx.f32_type(), ctx.i32_type(), ctx.i64_type());
    let n = body.n as u64;
    let slots = n / TICK;
    let c64 = |v: u64| i64t.const_int(v, false);
    let gep = |base: PointerValue<'ctx>, idx: IntValue<'ctx>| unsafe {
        builder
            .build_in_bounds_gep(f32t, base, &[idx], "reg.p")
            .unwrap()
    };
    let wrap = |v: IntValue<'ctx>, name: &str| {
        let ge = builder
            .build_int_compare(IntPredicate::UGE, v, c64(n), "reg.ge")
            .unwrap();
        let sub = builder.build_int_sub(v, c64(n), "reg.sub").unwrap();
        builder
            .build_select(ge, sub, v, name)
            .unwrap()
            .into_int_value()
    };
    let slot = builder
        .build_load(i32t, rt.slot, "reg.slot")
        .unwrap()
        .into_int_value();
    let slot = builder
        .build_int_z_extend(slot, i64t, "reg.slot64")
        .unwrap();
    let off = builder.build_int_mul(slot, c64(TICK), "reg.off").unwrap();
    let bytes = i32t.const_int(TICK * 4, false);
    for (e, inp) in ins.iter().enumerate() {
        builder
            .build_memcpy(gep(rt.ins[e], off), 4, *inp, 4, bytes)
            .unwrap();
    }
    let run = ctx.append_basic_block(func, "reg.run");
    let after = ctx.append_basic_block(func, "reg.after");
    if body.period > 1 {
        let ph = builder
            .build_int_unsigned_rem(slot, c64(body.period as u64), "reg.phase")
            .unwrap();
        let due = builder
            .build_int_compare(IntPredicate::EQ, ph, c64(0), "reg.due")
            .unwrap();
        builder.build_conditional_branch(due, run, after).unwrap();
    } else {
        builder.build_unconditional_branch(run).unwrap();
    }
    builder.position_at_end(run);
    // The window starts at the oldest of the last `N` samples: the slot after this tick's.
    let next = builder.build_int_add(off, c64(TICK), "reg.next").unwrap();
    let base = wrap(next, "reg.base");
    let s_slot = entry_alloca(builder, i64t, "reg.s");
    builder.build_store(s_slot, c64(0)).unwrap();
    let check = ctx.append_basic_block(func, "reg.s.check");
    let sbody = ctx.append_basic_block(func, "reg.s.body");
    let send = ctx.append_basic_block(func, "reg.s.end");
    builder.build_unconditional_branch(check).unwrap();
    builder.position_at_end(check);
    let s = builder
        .build_load(i64t, s_slot, "reg.s.cur")
        .unwrap()
        .into_int_value();
    let more = builder
        .build_int_compare(IntPredicate::ULT, s, c64(n), "reg.s.lt")
        .unwrap();
    builder.build_conditional_branch(more, sbody, send).unwrap();
    builder.position_at_end(sbody);
    let mut cache: std::collections::HashMap<usize, inkwell::values::FloatValue<'ctx>> =
        std::collections::HashMap::new();
    let rd = wrap(builder.build_int_add(base, s, "reg.rd0").unwrap(), "reg.rd");
    for (e, key) in body.in_keys.iter().enumerate() {
        let v = builder
            .build_load(f32t, gep(rt.ins[e], rd), "reg.in")
            .unwrap()
            .into_float_value();
        cache.insert(*key, v);
    }
    let wr = wrap(builder.build_int_add(off, s, "reg.wr0").unwrap(), "reg.wr");
    let qrt = env.ctl.and_then(|c| c.queue.as_ref());
    for (p, tree) in body.trees.iter().enumerate() {
        let v = eval_node(
            tree,
            env.module,
            builder,
            env.fma_fn,
            f32t,
            i32t,
            env.oscs,
            env.lops,
            env.noises,
            &[],
            qrt,
            &mut cache,
        );
        let dst = gep(rt.outs[p], wr);
        let old = builder
            .build_load(f32t, dst, "reg.acc")
            .unwrap()
            .into_float_value();
        let sum = builder.build_float_add(old, v, "reg.sum").unwrap();
        builder.build_store(dst, sum).unwrap();
    }
    let s_next = builder.build_int_add(s, c64(1), "reg.s.next").unwrap();
    builder.build_store(s_slot, s_next).unwrap();
    builder.build_unconditional_branch(check).unwrap();
    builder.position_at_end(send);
    builder.build_unconditional_branch(after).unwrap();
    builder.position_at_end(after);
    // The tick's output: 64 samples of each ring at this tick's slot, read and zeroed.
    for (p, o) in outs.iter().enumerate() {
        let src = gep(rt.outs[p], off);
        builder.build_memcpy(*o, 4, src, 4, bytes).unwrap();
        builder
            .build_memset(src, 4, ctx.i8_type().const_zero(), bytes)
            .unwrap();
    }
    let inc = builder.build_int_add(slot, c64(1), "reg.inc").unwrap();
    let wrapped = builder
        .build_int_compare(IntPredicate::EQ, inc, c64(slots), "reg.wrap")
        .unwrap();
    let nxt = builder
        .build_select(wrapped, c64(0), inc, "reg.nxt")
        .unwrap()
        .into_int_value();
    let nxt32 = builder.build_int_truncate(nxt, i32t, "reg.nxt32").unwrap();
    builder.build_store(rt.slot, nxt32).unwrap();
}
