//! C externals as block units (docs/DESIGN-externals.md sections 2.4 and 2.5): the signal seam.
//!
//! A class whose descriptor has a signal let ([`lowered_class`]; `externals/descriptors/<class>.desc` or one loaded
//! from `--ext-path`, read through `pdlang_control::control::ext_class`) is a unit like `fft~`: the cut, the levels,
//! the taps and the signal-loop check
//! are `unit.rs`'s. Its body is not emitted IR but the external's own `perform` routine, run by the externals runtime
//! (`externals/extrt/extrt.c`) over the unit's `unit<K>_in<E>` / `unit<K>_out<P>` vectors. The module only calls the
//! runtime's host entries and the external's `setup` function, none of them defined in it: the host links
//! `extrt.c` and the external's C. The `pdlang_ext_*` and `pdlang_extrt_*` names belong to the runtime, so
//! `--symbol-prefix` does not touch them; it prefixes the four host entries the module defines over the runtime's
//! (`pdlang_ext_set_print(ctx, ..)`, `pdlang_ext_failed(ctx)`, `pdlang_ext_inert(ctx, k)`, `pdlang_heap_stats(ctx, ..)`:
//! [`emit_init`]).
//!
//! `pdlang_init` makes the instances of every external box of the patch, units and control classes alike, in the order
//! of their boxes' node indices (the runtime numbers them as they are created: that number is
//! [`UnitInst::ext_inst`](super::UnitInst) and the `inst` of a queue `ExtCall`):
//!
//! ```text
//! pdlang_extrt_abi_4()                       does nothing: the runtime's ABI version, so a runtime of another fails the link
//! pdlang_ext_start_block(block, bytes, &counts, sr, ctx, heap, heap_bytes)   a fresh runtime at the ctx's sample rate,
//!                                            64-sample blocks, its state in the ctx's `externals` block, every
//!                                            instance allocating from the one heap the host gives `pdlang_init_blocks`
//!                                            (`pdlang_init`: the boxes' minimum after the last block); the render ABI:
//!                                            the module's `ext.block` and `ext.heap` arrays (NULL and 0 when no box
//!                                            allocates), and no ctx
//! pdlang_ext_setup(block, <class>_setup)     once per class, in the order the instances first use them
//! pdlang_ext_fft_points(block, npoints)      once, when a box's class calls Pd's FFT (its descriptor's `fft_points`):
//!                                            the tables of the boxes' largest transform, whose bytes the heap holds
//! pdlang_ext_table(block, name, cells, n)    per table a box of a `tables` class names: the table's name and its saved
//!                                            contents (a constant of the module), bound to the name as Pd's garray;
//!                                            called among the creations below, right before the first reader's that
//!                                            Pd makes after the table, or after the last; and, after the last, per
//!                                            table of the patch a message's constant name names (`ExtClass::
//!                                            call_tables`) that no creation reader reads
//! pdlang_ext_new_floats(block, class, n, args, in_lets, out_lets)   per instance: the box's constant creation arguments
//! pdlang_ext_new_atoms(block, class, n, args, syms, in_lets, out_lets)   in its place for a box with a symbol argument:
//!                                            each atom's float and its text (NULL for a float)
//! pdlang_ext_dsp(block, inst, vecs, nvecs)   per unit: its signal vectors (inputs first, then outputs); in a patch
//!                                            on the run-time queue, made after the load-time messages instead, by
//!                                            the module's `ext.dsp(ctx)`, the queue's target 0's last call, as Pd
//!                                            starts DSP after the loadbangs
//! ```
//!
//! and `pdlang_process` calls `pdlang_ext_perform(block, inst)` once per tick where an emitted body would run. Every
//! call after the start passes the ctx's `externals` block ([`ext_block_in`]: the block's base pointer, which the
//! module's private `ext.state(ctx)` loads from the hot block; the render ABI's `ext.block`), and the runtime runs the
//! call on that block's state, so ctxs of any patches run in one process. A unit with no
//! signal outlet (`avg~`) is a sink: no tree reads it, so `bgm_feedback_close` (`lower/build.rs`) adds it to the units
//! itself and it runs once per tick in Pd's DSP order whether or not anything reads it. The let kinds
//! passed to `pdlang_ext_new_floats` / `pdlang_ext_new_atoms` are the descriptor's: an external whose lets differ is inert (its outputs stay
//! zero). The runtime keeps the vector addresses `pdlang_ext_dsp` was given, so the ctx must not move after
//! `pdlang_init`.
//!
//! Messages into a unit's inlets are decided before the walk ([`ext_unit_inlets`]): a float into a signal inlet is the
//! inlet's constant signal; a message that is not a float into the main inlet, and any message into a control inlet, is
//! a call of the C class's method, which the run-time queue makes between two `perform` calls, as Pd runs a message
//! before the next DSP tick ([`is_call_edge`]).

use super::UnitPlan;
use crate::lower::rt::{StateAlloc, CTX_SLOT_BYTES};
use crate::lower::{
    entry_alloca, ext_clock_sync, q_pd_now, qt_load, qt_store, qwc, set_systime, Builder, Context,
    DelayRt, Module, Patch, QueueRt, QP_CUR,
};
use inkwell::module::Linkage;
use inkwell::values::{BasicMetadataValueEnum, FloatValue, FunctionValue};
use inkwell::AddressSpace;
use pdlang_control::control::{ext_boxes, ext_class, ExtClass, Let, QExtClock};
use pdlang_front::compat::{ClassModel, SignalInletRule};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::{sig_src_node, Arg, Edge, Node, NodeKind};

/// The descriptor of the external class `name`, when `patch`'s mode follows Pd (hvcc mode has no externals) and the
/// lowering builds the class as a unit: a descriptor (built in, or loaded from `--ext-path`) with a signal let
/// ([`ExtClass::is_unit`]). The unit's inlets and outlets are the descriptor's signal inlets and outlets in order. All
/// have only signal outlets but the mixed ones (`avg~`: a control outlet the run-time queue's `ExtCall` drives) and those
/// that send from `perform` (`adsr~`: a control outlet the perform target's call drives, [`emit_perform`]). A message
/// method of the class is called by the queue ([`is_call_edge`]).
pub(in crate::lower) fn lowered_class(patch: &Patch, name: &str) -> Option<&'static ExtClass> {
    if patch.compat.rules().class_model() == ClassModel::Hvcc {
        return None;
    }
    ext_class(name).filter(|c| c.is_unit())
}

/// The target of the externals runtime the module calls: the lowering's (an `ExtrtTarget`, which the control crate
/// gives as `ExtClass`'s constants).
macro_rules! extrt_target {
    () => {
        match crate::compile::lowering_target() {
            crate::compile::Target::Native => ExtClass::EXTRT_NATIVE,
            crate::compile::Target::Wasm => ExtClass::EXTRT_WASM32,
            crate::compile::Target::Arm => ExtClass::EXTRT_THUMBV7EM,
        }
    };
}

/// What a message from `src` (its outlet `outlet`) provably is when it is not a float, for the refusal text; `None`
/// when it is a float or when the source can send one (a receive, a `f`, a number box: the run-time queue drives the
/// inlet's constant from whatever floats arrive, as for the other units).
fn non_float_message(src: &Node, outlet: OutletIdx) -> Option<String> {
    if src.kind == NodeKind::Placeholder && src.name == "msg" {
        let single = src.body.len() == 1 && !src.body[0].contains([',', ';']);
        let float = single
            && (pdlang_front::pdlex::pd_float_text(&src.body[0]).is_some()
                || src.body[0].starts_with('$')
                || src.body[0].starts_with("\\$"));
        return (!float).then(|| format!("the message `{}`", src.body.join(" ")));
    }
    if src.kind != NodeKind::Object {
        return None;
    }
    match src.name.as_str() {
        "loadbang" | "bng" | "metro" | "del" | "delay" | "bang~" => Some("a bang".to_string()),
        "t" | "trigger" => match src.args.get(outlet.index()) {
            Some(Arg::Sym(s)) => match s.as_str() {
                "b" | "bang" => Some("a bang".to_string()),
                "s" | "symbol" => Some("a symbol".to_string()),
                "l" | "list" => Some("a list".to_string()),
                "p" | "pointer" => Some("a pointer".to_string()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// Is `e` a call of a method of the unit it goes into, an edge the run-time queue turns into the class's method call
/// ([`pdlang_control::control::QStmt::ExtCall`]) instead of the inlet's constant signal? It stays an edge into the box;
/// the queue picks the method by Pd's rules, posts Pd's `no method` line for a message the class has none for, and
/// refuses what it does not build, naming the class. A call edge comes from a source that is no signal object and is:
///
/// * any message into a control inlet of the unit (a `floatinlet_new` inlet, `c:float`: the queue's write into the
///   object; an inlet that forwards a selector);
/// * a message that may be a float into a signal inlet past the first whose scalar only the constructor knows
///   (`<inlet>=ctor`): the queue's write of the inlet's scalar ([`EXT_INLET_METHOD`](pdlang_control::control::EXT_INLET_METHOD)),
///   as Pd's `inlet_float` sets it (src/m_obj.c at f009fd8d, lines 126-131); the runtime fills the unconnected inlet
///   from that scalar before each `perform` ([`extrt_in_lets`]);
/// * any message into the main signal inlet of a class that declares it with a `signal` method and has no float method
///   ([`main_inlet_takes_no_float`]: `trunc~`, `avg~`, `delta~`), a float included: the inlet has no scalar, and the
///   queue gives a float to the class's list method or posts Pd's `<class>: no method for 'float'` and drops it;
/// * a message into the main signal inlet that is provably not a float (a `clear` or `set 2` message box, a bang from a
///   `loadbang`): a main signal inlet made by `CLASS_MAINSIGNALIN` (`bob~`, `maximum~`) takes a float as its scalar and
///   any other message as a method call. A class whose main inlet has a float method (`change~`) is not called there:
///   every message into it is refused;
/// * for a mixed class with neither a `signal` nor a float method, also a message into the main inlet whose type is not
///   known at build time (a receive, a `sel`, a `t b`).
///
/// A message that is provably a float (a number in a message box, a number box) into a `CLASS_MAINSIGNALIN` inlet is the
/// inlet's constant signal as for every unit, and so is one of unknown type into a unit that is not mixed. A message
/// that is not a float into a signal inlet past the first is refused by [`ext_unit_inlets`].
fn is_call_edge(patch: &Patch, e: &Edge) -> bool {
    let Some((d, cls)) = patch
        .node(e.dst_node)
        .filter(|d| d.kind == NodeKind::Object)
        .and_then(|d| lowered_class(patch, &d.name).map(|c| (d, c)))
    else {
        return false;
    };
    let Some(s) = patch.node(e.src_node).filter(|s| !sig_src_node(s)) else {
        return false;
    };
    let args = &d.args;
    match cls.box_lets(args).inlets.get(e.dst_inlet.index()) {
        Some(Let::Control(_)) => true,
        // a signal inlet whose scalar only the constructor knows (`<inlet>=ctor`): a float into it is the runtime's write
        // of that scalar, which the inlet reads from the next `perform` on; a message that is provably no float stays
        // for [`ext_unit_inlets`] to refuse
        // the main inlet of a class whose scalars are the constructor's (`0=ctor`, a class that asks which inlets are
        // connected): no signal edge makes it connected, so every message into it is a call, as in Pd (a float sets the
        // `CLASS_MAINSIGNALIN` field the runtime fills the inlet from, or reaches the float or list method)
        Some(Let::Signal)
            if e.dst_inlet == InletIdx::new(0) && cls.ctor_scalar(InletIdx::new(0), args) =>
        {
            true
        }
        Some(Let::Signal)
            if e.dst_inlet > InletIdx::new(0) && cls.ctor_scalar(e.dst_inlet, args) =>
        {
            non_float_message(s, e.src_outlet).is_none()
        }
        // a main inlet declared by a `signal` method and not by `CLASS_MAINSIGNALIN` has no scalar: every message into it
        // is a call, a float included (`pd_defaultfloat` gives it to the list method, or posts `no method for 'float'`)
        Some(Let::Signal) if e.dst_inlet == InletIdx::new(0) && main_inlet_takes_no_float(cls) => {
            true
        }
        // the main inlet of a class that sends from `perform` (ELSE's `adsr~`, whose float method opens its gate): every
        // message into it is a call, a float a call of the float method, whose sends reach the arms of the same outlet
        Some(Let::Signal) if e.dst_inlet == InletIdx::new(0) && cls.sends_from_perform() => true,
        // the main inlet of a class whose clock sends out of a message outlet (`ramp~`, whose float method sets its
        // phase and whose bang resets it): every message into it is a call, as for a class that sends from `perform`
        Some(Let::Signal) if e.dst_inlet == InletIdx::new(0) && cls.sends_from_clock() => true,
        // a main inlet with a float method (`change~`) takes no call: [`ext_unit_inlets`] refuses every message into it
        Some(Let::Signal)
            if e.dst_inlet == InletIdx::new(0) && !cls.methods.iter().any(|m| m == "float") =>
        {
            let msg_box = s.kind == NodeKind::Placeholder && s.name == "msg";
            match non_float_message(s, e.src_outlet) {
                Some(_) => true,
                None => {
                    cls.is_mixed()
                        && !(msg_box || (s.kind == NodeKind::Placeholder && s.name == "floatatom"))
                }
            }
        }
        _ => false,
    }
}

/// Does the main signal inlet of `cls` have no scalar, so that a float into it is a method call and not its constant
/// signal? That is a class that declares the inlet with a `signal` method (`class_addmethod(c, nullfn,
/// gensym("signal"), 0)`, which the descriptor's `methods` lists) and has no float method: Pd's `class_addmethod` sets
/// `c_floatsignalin` to -1 for it (src/m_class.c at f009fd8d, lines 634-638), so `obj_findsignalscalar` finds no scalar
/// and the inlet reads 0 when no signal is connected, while a float reaches `pd_defaultfloat` (lines 338-352): the list
/// method when the class has one, else the anything method, whose default posts `<class>: no method for 'float'`. A
/// class that calls `CLASS_MAINSIGNALIN` instead lists no `signal` method, and a float there sets the inlet's scalar.
fn main_inlet_takes_no_float(cls: &ExtClass) -> bool {
    let has = |m: &str| cls.methods.iter().any(|x| x == m);
    cls.inlets.first() == Some(&Let::Signal) && has("signal") && !has("float")
}

/// libpd / pdlang mode: the control edges into the signal inlets of a lowered external. Pd's rule (`inlet_float` and
/// `obj_findsignalscalar`, src/m_obj.c at f009fd8d, lines 126-131 and 929-946): a float into a signal inlet sets that
/// inlet's scalar, the constant signal it reads when no signal is connected. That holds for a main inlet made by
/// `CLASS_MAINSIGNALIN` and for each `inlet_new(.., &s_signal, &s_signal)`, so a float into such an inlet is the same
/// message-driven `sig~` the FFT units get (`control::insert_binop_vars`). A main inlet declared by a `signal` method
/// has no scalar ([`main_inlet_takes_no_float`]): a float into it is a call like any other message, which the queue
/// gives to the list method or drops with Pd's `no method for 'float'` post, and the inlet reads 0 (or its signal
/// connection). Any other message into the main inlet is a
/// method call of the C external (`bob~`'s `saturation`, `clear`): its edge stays, for the run-time queue
/// ([`is_call_edge`]). One into a signal inlet past the first is refused here, naming the class. A float into an inlet
/// that also has a signal connection is refused here too, with the control check's own text (a mixed class keeps the
/// edge, whose float the queue drops).
///
/// A class whose main inlet has a float method (the descriptor's `methods` holds `float`: `change~`, `overdrive~`,
/// `mstosamps~`, `sampstoms~`) runs its signal path only. There a float is not the inlet's constant signal but a call of
/// the method (it sets the comparison value, the drive, or sends out of the converters' control outlet), which is not
/// lowered yet: any edge into inlet 0 that is not a signal is refused, and so is any edge out of a control outlet of a
/// unit class, which only a method sends from. A class that sends from `perform` (`ExtClass::sends_from_perform`:
/// ELSE's `adsr~`) is the exception: the queue calls its float method ([`is_call_edge`]) and its message outlets are
/// the arms of its calls and of its perform target ([`emit_perform`]).
///
/// The scalar a constructor gave an inlet (the descriptor's `inlet_scalars`: `maximum~ 5` compares with 5) is what Pd's
/// inlet reads until a signal or a float arrives. So an inlet nothing reaches, whose scalar is not 0, gets a constant
/// `sig~` of it, and the `sig~` a float message drives starts at it instead of 0; an inlet with a signal connection
/// ignores the scalar, as Pd does. A scalar the descriptor gives as the constructor's own (`<inlet>=ctor`, a value the
/// compiler cannot compute) is supplied by the runtime to an inlet no signal reaches ([`emit_init`]); a float into such an
/// inlet is a call edge ([`is_call_edge`]) that writes the inlet's scalar, and the runtime's fill reads it from then on.
/// hvcc mode, and a patch with no such box, are returned unchanged.
pub(in crate::lower) fn ext_unit_inlets(patch: &Patch) -> Result<Patch, Diag> {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc {
        return Ok(patch.clone());
    }
    let mut todo: Vec<(NodeId, usize, f64)> = Vec::new();
    for n in &patch.nodes {
        let lowered = n.kind == NodeKind::Object && lowered_class(patch, &n.name).is_some();
        let Some(cls) = lowered.then(|| ext_class(&n.name)).flatten() else {
            continue;
        };
        // a class whose main inlet has a float method (`change~`, `overdrive~`, `mstosamps~`, `sampstoms~`): the unit
        // runs its signal path only, and a message into the inlet would call that method, not set a constant signal
        let float_method = cls.methods.iter().any(|m| m == "float");
        // a control outlet of a unit class is one only a method sends from (`mstosamps~`'s float method), which no
        // lowered path calls: an edge out of it would read the unit's signal outlets past its own. One that `perform`
        // sends from is the arms of the unit's perform target, and one a clock sends from the arms of the clock's target
        // (ext_q.rs `ext_clock_targets`).
        if !cls.is_mixed() && !cls.sends_from_perform() && !cls.sends_from_clock() {
            let outs = cls.box_outlets(&n.args);
            if let Some(e) = patch.edges.iter().find(|e| {
                e.src_node == n.index
                    && matches!(outs.get(e.src_outlet.index()), Some(Let::Control(_)))
            }) {
                return Err(diag!(
                    "control: edge from outlet {} of `{}` (node {}) to node {}: that outlet only sends from the float \
                     method of `{}`, and the float method of a C external is not lowered yet",
                    e.src_outlet, n.name, n.index, e.dst_node, n.name
                ));
            }
        }
        for inlet in 0..ExtClass::signal_lets(cls.box_lets(&n.args).inlets) {
            let into: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| {
                    e.dst_node == n.index
                        && e.dst_inlet == InletIdx::new(inlet)
                        && !is_call_edge(patch, e)
                })
                .collect();
            let mut control = 0;
            for e in &into {
                let Some(src) = patch.node(e.src_node) else {
                    continue;
                };
                if sig_src_node(src) {
                    continue;
                }
                control += 1;
                if float_method && inlet == 0 {
                    return Err(diag!(
                        "control: message edge from `{}` (node {}) into `{}` (node {}) inlet 0: the main inlet of `{}` \
                         has a float method, which a message would call, and the float method of a C external is not \
                         lowered yet (only its signal path is)",
                        src.name, src.index, n.name, n.index, n.name
                    )
                    .at_edge((*e).into()));
                }
                // a non-float into the main inlet is a call edge; into a signal inlet past the first, Pd's inlet takes
                // only a float or a signal (`inlet_wrong` posts `inlet: expected 'signal' ...` for anything else)
                if let Some(what) = non_float_message(src, e.src_outlet) {
                    return Err(diag!(
                        "control: message edge from `{}` (node {}) into `{}` (node {}) inlet {}: {} is not a float, and \
                         a signal inlet of a C external past the first takes only a float or a signal (Pd posts \
                         `inlet: expected 'signal'`), which is not lowered in libpd / pdlang mode",
                        src.name, src.index, n.name, n.index, inlet, what
                    )
                    .code(Code::ExternalMethod)
                    .at_edge((*e).into()));
                }
            }
            // a float beside a signal connection: no lowering sets the scalar of an inlet a signal reads, and the box is
            // a call target of the queue once anything calls it, so the control check's own text is given here (a
            // mixed class keeps its edge, whose float the queue drops)
            if control > 0 && control != into.len() && !cls.is_mixed() {
                if let Some(e) = into
                    .iter()
                    .find(|e| patch.node(e.src_node).is_some_and(|s| !sig_src_node(s)))
                {
                    let src = patch.node(e.src_node).map_or("", |s| s.name.as_str());
                    return Err(diag!(
                        "control: message edge from `{}` (node {}) into the signal-only object `{}` (node {}) inlet {}: \
                         a message edge into a signal-only object is not supported",
                        src, e.src_node, n.name, n.index, inlet
                    )
                    .code(Code::MessageIntoSignal)
                    .at_edge((*e).into()));
                }
            }
            // the scalar the constructor gave the inlet: what the message-driven `sig~` starts at, or the constant
            // signal of an inlet nothing reaches
            let scalar = cls
                .inlet_scalar(InletIdx::new(inlet), &n.args)
                .unwrap_or(0.0);
            if (control > 0 && control == into.len()) || (into.is_empty() && scalar != 0.0) {
                todo.push((n.index, inlet, scalar));
            }
        }
    }
    if todo.is_empty() {
        return Ok(patch.clone());
    }
    let mut p = patch.clone();
    let first = p.next_id();
    for (next, (unit, inlet, scalar)) in
        std::iter::successors(Some(first), |n| Some(n.succ())).zip(todo)
    {
        p.nodes.push(Node {
            index: next,
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(scalar)],
            body: Vec::new(),
        });
        // the var -> inlet connection first, then every re-pointed message connection, in the inlet's order
        let moved: Vec<Edge> = patch
            .edges
            .iter()
            .filter(|e| {
                e.dst_node == unit && e.dst_inlet == InletIdx::new(inlet) && !is_call_edge(patch, e)
            })
            .cloned()
            .collect();
        p.edges.retain(|e| {
            !(e.dst_node == unit && e.dst_inlet == InletIdx::new(inlet)) || is_call_edge(patch, e)
        });
        p.edges.push(Edge {
            src_node: next,
            src_outlet: OutletIdx::new(0),
            dst_node: unit,
            dst_inlet: InletIdx::new(inlet),
        });
        for e in moved {
            p.edges.push(Edge {
                dst_node: next,
                dst_inlet: InletIdx::new(0),
                ..e
            });
        }
        if let Some(m) = patch.nesting.get(&unit).cloned() {
            p.nesting.insert(next, m);
        }
    }
    Ok(p)
}

/// The runtime's host entry `name`, declared on first use.
fn host_fn<'ctx>(
    module: &Module<'ctx>,
    name: &str,
    make: impl FnOnce() -> inkwell::types::FunctionType<'ctx>,
) -> FunctionValue<'ctx> {
    module
        .get_function(name)
        .unwrap_or_else(|| module.add_function(name, make(), Some(Linkage::External)))
}

/// The module's private function that returns the ctx's externals block from the ctx (the hot block's base), by its
/// base-pointer word: [`emit_init`] defines it on the ctx ABI, and every runtime call after `pdlang_init`'s passes its
/// result.
const EXT_STATE_FN: &str = "ext.state";

/// The patch's externals block, at the builder's position in a function whose `pctx` is the ctx (the hot block's base):
/// the render ABI's `ext.block` array, else a call of [`EXT_STATE_FN`]. Only after [`emit_init`] made them.
pub(in crate::lower) fn ext_block_in<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    pctx: inkwell::values::PointerValue<'ctx>,
) -> inkwell::values::PointerValue<'ctx> {
    if let Some(g) = module.get_global("ext.block") {
        return g.as_pointer_value();
    }
    let f = module
        .get_function(EXT_STATE_FN)
        .expect("pdlang_init made the externals block before the runtime's later calls");
    builder
        .build_call(f, &[pctx.into()], "ext.blk")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("a pointer")
        .into_pointer_value()
}

/// `pdlang_process`: one `pdlang_ext_perform(block, inst)`. An instance with clocks (`q`'s `ext_clocks`) runs in the
/// queue's logical time: the runtime's time is the tick end `A` during the call, which is where a `clock_delay(c, 0)` of
/// `perform` lands, and the clocks the call set are queued after it, to fire at the next tick start before that tick's
/// signal (`queue_gen/ext.rs` `ext_clock_sync`). An instance that sends from `perform` through a wired outlet has a
/// perform target (the `QExtClock` of `ExtClass::PERFORM_CLOCK`): the call here is that target's, with the queue's
/// current time set to `A` and restored after, and its body runs `pdlang_ext_perform_f`, so each message the routine
/// sends runs its downstream at once (the target syncs the instance's real clocks after it). `func`'s first parameter
/// is the ctx.
pub(in crate::lower) fn emit_perform<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    inst: usize,
    q: Option<&QueueRt<'ctx>>,
) {
    let (i32t, voidt) = (ctx.i32_type(), ctx.void_type());
    let ptr = ctx.ptr_type(AddressSpace::default());
    let pctx = func
        .get_nth_param(0)
        .map(|p| p.into_pointer_value())
        .unwrap_or(ptr.const_null());
    let blk = ext_block_in(module, builder, pctx);
    // the instance's perform target (a class that sends from `perform`, its message outlet connected): its call runs the
    // perform routine with the outlet hook, sets the runtime's time and takes the instance's clocks itself
    let perform_target = q.and_then(|q| {
        q.ext_clocks
            .iter()
            .find(|c| c.inst as usize == inst && c.clock == ExtClass::PERFORM_CLOCK)
            .map(|c| (q, c.target))
    });
    let clocks: Vec<&QExtClock> = q
        .filter(|_| perform_target.is_none())
        .map(|q| {
            q.ext_clocks
                .iter()
                .filter(|c| c.inst as usize == inst)
                .collect()
        })
        .unwrap_or_default();
    let now = q
        .filter(|_| !clocks.is_empty())
        .map(|q| q_pd_now(builder, q.base, &q.lay));
    if let (Some(q), Some(a)) = (q, now) {
        set_systime(module, builder, blk, &q.lay, a);
    }
    // The runtime reads and writes the unit's vectors, ctx words, through the pointers `pdlang_ext_dsp` gave it, none
    // of them based on this call's `noalias` ctx (abi.rs `mark_process_aliasing`): to LLVM the call leaves every ctx
    // word as it was, and it would forward a value stored into an input past the call to a read of the output that
    // re-inhabits that input (`out_vecs`). A volatile store of the ctx pointer captures it before the call, so the
    // call may read and write any ctx word.
    if func.get_nth_param(0).is_some() {
        let esc = entry_alloca(builder, ptr, "ext.ctx_esc");
        builder
            .build_store(esc, pctx)
            .unwrap()
            .set_volatile(true)
            .unwrap();
    }
    if let Some((q, target)) = perform_target {
        // Pd's outlet call in `perform` runs its downstream inside `dsp_tick`, at the logical time of the tick end `A`
        // (src/m_sched.c `sched_tick` sets the time before the DSP): the target runs as a dispatch at `A`, its `cur`
        // put back after it, so the tick's later units and the next tick start see the queue as they would have.
        let tf = module
            .get_function(&format!("pdlang_q_t{}", target))
            .expect("the queue's targets are built before the process");
        let curp = qwc(builder, q.base, q.lay.pd + QP_CUR, "ext.curp");
        let old = qt_load(builder, curp, &q.lay, "ext.cur");
        let a = q_pd_now(builder, q.base, &q.lay);
        qt_store(builder, curp, a);
        // the pd modes read a dispatch's time from `cur`, not from its `ts`
        builder
            .build_call(
                tf,
                &[
                    q.base.into(),
                    q.print_ctx.into(),
                    i32t.const_zero().into(),
                    ptr.const_null().into(),
                ],
                "",
            )
            .unwrap();
        qt_store(builder, curp, old);
        return;
    }
    let f = host_fn(module, "pdlang_ext_perform", || {
        voidt.fn_type(&[ptr.into(), i32t.into()], false)
    });
    builder
        .build_call(
            f,
            &[blk.into(), i32t.const_int(inst as u64, false).into()],
            "ext.perform",
        )
        .unwrap();
    if let (Some(q), Some(a)) = (q, now) {
        ext_clock_sync(module, builder, func, blk, q.base, &q.lay, &clocks, a);
    }
}

/// The let kinds `pdlang_ext_new_floats` is given for the box `e` (the descriptor's, [`ExtClass::let_kinds`]), with a
/// `k` in place of the `s` of each signal inlet that only calls reach (no signal edge, no message that is the inlet's
/// constant signal) and whose scalar is the constructor's own: the main inlet, whose scalar is the object's
/// `CLASS_MAINSIGNALIN` field (zeros for a main inlet without one), and each inlet past it with an `<inlet>=ctor` entry.
/// The runtime fills that inlet's input vector with the scalar before each `perform`, the constant signal Pd reads at
/// an unconnected signal inlet (`obj_findsignalscalar`, src/m_obj.c at f009fd8d, lines 929-946), which a float into the
/// inlet (a call edge, [`is_call_edge`]) replaces.
fn extrt_in_lets(patch: &Patch, e: &pdlang_control::control::QExt) -> String {
    let Some(cls) = lowered_class(patch, &e.class) else {
        return e.in_lets.clone();
    };
    e.in_lets
        .char_indices()
        .map(|(k, c)| {
            let reached = patch.edges.iter().any(|d| {
                d.dst_node == e.node && d.dst_inlet == InletIdx::new(k) && !is_call_edge(patch, d)
            });
            if c == 's' && (k == 0 || cls.ctor_scalar(InletIdx::new(k), &e.creation)) && !reached {
                'k'
            } else {
                c
            }
        })
        .collect()
}

/// The runtime's ABI version symbol: `externals/extrt/extrt.c` defines `pdlang_extrt_abi_<EXTRT_ABI>`, a function that
/// does nothing, and `pdlang_init` of a patch with externals calls this one first. A runtime of another entry-point ABI
/// does not define it, so the host's link fails naming it (`undefined reference to pdlang_extrt_abi_4`) instead of
/// running a runtime whose entry points or pools differ.
pub(in crate::lower) const EXTRT_ABI_SYMBOL: &str = "pdlang_extrt_abi_4";

/// The tool-facing name of the externals runtime's block in the block table (docs/STATE-ABI.md "Blocks").
pub(in crate::lower) const EXTERNALS_BLOCK: &str = "externals";

/// The block of the externals runtime's state for the patch's external boxes `boxes` (docs/STATE-ABI.md "C externals as
/// units") that need `heap` bytes of the one heap ([`ExtClass::heap_minimum`]), of the runtime's `extrt_block_bytes` of
/// the boxes' counts on the lowering's target ([`ExtClass::extrt_counts_with_heap`]), and the counts as a constant of the module (`struct pdlang_ext_counts`, eleven
/// `unsigned`). Ctx ABI: a block of the block table of its own, named [`EXTERNALS_BLOCK`], whose access is SAMPLE with
/// one access per sample for each box the runtime performs (a unit or mixed class), CONTROL for a patch of control
/// classes only, whose block is touched per message. Render ABI, which has no blocks: a zero-initialised array of the
/// module (`ext.block`, 16-aligned as the runtime's heap needs), which `pdlang_render`'s one start lays the state out in.
/// Returns (the block's base, its bytes, the counts' address).
fn externals_block<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    boxes: &[(&ExtClass, &[Arg])],
    heap: u64,
    table_points: &[usize],
) -> Result<
    (
        inkwell::values::PointerValue<'ctx>,
        u64,
        inkwell::values::PointerValue<'ctx>,
    ),
    Diag,
> {
    let target = extrt_target!();
    let mut counts = ExtClass::extrt_counts_with_heap(boxes, heap, target)?;
    // the tables' records and, on a 64-bit host, their `t_word` copies come from the object pool (extrt.c `add_table`)
    counts.obj_bytes += ExtClass::table_obj_bytes(table_points, target);
    let bytes = counts.block_bytes(target);
    let performed = boxes.iter().filter(|(c, _)| c.is_unit()).count() as u32;
    let block = if st.ctxp.is_some() {
        st.alloc_own_block(
            builder,
            "ext_block",
            (bytes / CTX_SLOT_BYTES) as usize,
            EXTERNALS_BLOCK,
            performed,
            performed == 0,
        )
    } else {
        let n = u32::try_from(bytes).map_err(|_| {
            format!(
                "the externals runtime's block of {} bytes passes the render ABI's array",
                bytes
            )
        })?;
        let ty = ctx.i8_type().array_type(n);
        let g = module.add_global(ty, None, "ext.block");
        g.set_initializer(&ty.const_zero());
        g.set_linkage(Linkage::Private);
        g.set_alignment(16);
        g.as_pointer_value()
    };
    let u32t = ctx.i32_type();
    let vals: Vec<_> = counts
        .values()
        .iter()
        .map(|&v| u32t.const_int(v, false))
        .collect();
    let g = module.add_global(u32t.array_type(vals.len() as u32), None, "ext.counts");
    g.set_initializer(&u32t.const_array(&vals));
    g.set_constant(true);
    g.set_linkage(Linkage::Private);
    g.set_unnamed_addr(true);
    g.set_alignment(4);
    Ok((block, bytes, g.as_pointer_value()))
}

/// The render ABI's heap, which every external box of the patch allocates from, of `heap` bytes, the boxes' minimum
/// ([`ExtClass::heap_minimum`], a multiple of 16): a zero-initialised 16-aligned array of the module, `ext.heap`;
/// `None` when the minimum is 0. The ctx ABI's heap is the host's, `pdlang_init_blocks`' `heap` parameter.
fn render_heap<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    heap: u64,
) -> Result<Option<inkwell::values::PointerValue<'ctx>>, Diag> {
    if heap == 0 {
        return Ok(None);
    }
    let n = u32::try_from(heap).map_err(|_| {
        format!(
            "the externals heap of {} bytes passes the render ABI's array",
            heap
        )
    })?;
    let ty = ctx.i8_type().array_type(n);
    let g = module.add_global(ty, None, "ext.heap");
    g.set_initializer(&ty.const_zero());
    g.set_linkage(Linkage::Private);
    g.set_alignment(16);
    Ok(Some(g.as_pointer_value()))
}

/// Ctx ABI: [`EXT_STATE_FN`], which loads the `externals` block's base (`block`, its pointer in `pdlang_init`) from its
/// base-pointer word in the ctx, and the four host entries of a patch with externals, each defined by the module
/// (prefixed by `--symbol-prefix`, as every entry point it defines) over the runtime's `pdlang_extrt_*` (docs/STATE-ABI.md
/// "C externals as units"):
///
/// ```text
/// int pdlang_ext_set_print(void *ctx, print, ud)   pdlang_extrt_set_print(ctx, print, ud): the ctx's print hook
/// int pdlang_ext_failed(void *ctx)                 pdlang_extrt_failed(block): the failures of the ctx's runtime
/// int pdlang_ext_inert(void *ctx, int inst)        pdlang_extrt_inert(block, inst)
/// int pdlang_heap_stats(void *ctx, stats)          pdlang_extrt_heap_stats(block, stats): the ctx's heap
/// ```
///
/// `pdlang_heap_stats` is an entry of include/pdlang.h, which a patch without externals defines as a stub
/// (`lower/abi.rs`).
fn host_entries<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    st: &StateAlloc<'ctx>,
    block: inkwell::values::PointerValue<'ctx>,
) {
    let (i32t, ptr) = (ctx.i32_type(), ctx.ptr_type(AddressSpace::default()));
    let b = ctx.create_builder();
    let state = module.add_function(
        EXT_STATE_FN,
        ptr.fn_type(&[ptr.into()], false),
        Some(Linkage::Private),
    );
    b.position_at_end(ctx.append_basic_block(state, "entry"));
    let pctx = state.get_nth_param(0).unwrap().into_pointer_value();
    let p = st.slot_ptr_from_ctx(&b, pctx, block, "ext.blk");
    b.build_return(Some(&p)).unwrap();
    // (entry name, the runtime's function, its type, whether it takes the block in place of the ctx)
    let entries = [
        (
            "pdlang_ext_set_print",
            "pdlang_extrt_set_print",
            i32t.fn_type(&[ptr.into(), ptr.into(), ptr.into()], false),
            false,
        ),
        (
            "pdlang_ext_failed",
            "pdlang_extrt_failed",
            i32t.fn_type(&[ptr.into()], false),
            true,
        ),
        (
            "pdlang_ext_inert",
            "pdlang_extrt_inert",
            i32t.fn_type(&[ptr.into(), i32t.into()], false),
            true,
        ),
        (
            "pdlang_heap_stats",
            "pdlang_extrt_heap_stats",
            i32t.fn_type(&[ptr.into(), ptr.into()], false),
            true,
        ),
    ];
    for (name, rt, ty, by_block) in entries {
        let callee = host_fn(module, rt, || ty);
        let f = module.add_function(
            &crate::compile::entry_sym(name),
            ty,
            Some(Linkage::External),
        );
        b.position_at_end(ctx.append_basic_block(f, "entry"));
        let mut args: Vec<BasicMetadataValueEnum<'ctx>> =
            f.get_param_iter().map(|v| v.into()).collect();
        if by_block {
            let c = f.get_nth_param(0).unwrap().into_pointer_value();
            let v = b
                .build_call(state, &[c.into()], "ext.blk")
                .unwrap()
                .try_as_basic_value()
                .basic()
                .expect("a pointer");
            args[0] = v.into();
        }
        let r = b
            .build_call(callee, &args, "r")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("an int");
        b.build_return(Some(&r)).unwrap();
    }
}

/// The patch whose external boxes [`emit_init`] makes, and its run-time queue plan, whose method calls size their heaps.
#[derive(Clone, Copy)]
pub(in crate::lower) struct ExtSource<'a, 'ctx> {
    pub(in crate::lower) patch: &'a Patch,
    pub(in crate::lower) queue: Option<&'a pdlang_control::control::QueuePlan>,
    /// Per `tabwrite~` of the patch, its table's name and the pointer to its cells (first point).
    pub(in crate::lower) written: &'a [(String, inkwell::values::PointerValue<'ctx>)],
}

/// The warning of a box (`class` as the box names it, node `node`) of a class that can allocate when a message
/// arrives, whose share of `pdlang_heap_size()` is `bytes` (its `box_heaps` entry).
fn ext_message_heap_warning(
    class: &str,
    node: NodeId,
    bytes: u64,
) -> pdlang_control::control::warn::Warning {
    pdlang_control::control::warn::Warning::new(
        pdlang_control::control::warn::EXT_MESSAGE_HEAP,
        Some(node),
        format!(
            "`{}` (node {}) allocates when a message arrives: pdlang_heap_size() counts {} bytes for it (its \
             constructor, the constant messages the patch sends it and its descriptor's cap); a message past what \
             the host's heap holds is dropped and undone",
            class, node, bytes
        ),
    )
    .about(class)
}

/// `pdlang_init`'s external sequence (the module doc), emitted at the builder's position: the creation of every external
/// box of the patch in node order, then, when the patch has units (`units`: the plan and its buffers, allocated), the
/// `dsp` call of each. A box whose creation arguments Pd would not accept, or that the runtime cannot take as floats, is
/// refused. The instance number of a box is its index in the list `ext_boxes` gives (the control crate's), which is the
/// number in [`UnitInst::ext_inst`](super::UnitInst) and in `QStmt::ExtCall::inst`. The boxes share one heap: the ctx
/// ABI's is the host's (`pdlang_init_blocks`' `heap` and `heap_bytes`), the render ABI's [`render_heap`]. Its minimum,
/// recorded for `pdlang_heap_size` and `pdlang_init`'s placement ([`StateAlloc::set_heap_bytes`]), sizes each box's
/// share for the constant messages the run-time queue of `src` (if the patch has one) calls its methods with, at the
/// lowering's `--max-sample-rate` ([`ExtClass::heap_minimum`]). Each box of a class that can allocate when a message
/// arrives (a `msgheap` rule or a `heap_msg` above 0) raises the `ext-message-heap` warning with its share.
pub(in crate::lower) fn emit_init<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    src: ExtSource<'_, 'ctx>,
    units: Option<(&UnitPlan, &DelayRt<'ctx>)>,
) -> Result<(), Diag> {
    let patch = src.patch;
    let boxes = ext_boxes(patch)?;
    if boxes.is_empty() {
        return Ok(());
    }
    let max_sr = crate::compile::lowering_max_sr();
    let classes: Vec<&ExtClass> = boxes
        .iter()
        .map(|e| {
            ext_class(&e.class)
                .ok_or_else(|| format!("`{}`: no descriptor of the external class", e.class))
        })
        .collect::<Result<_, _>>()?;
    // a box refused on the lowering's target (`fiddle~`'s stack on thumbv7em, a large `sigmund~ -npts`), the first
    let target = extrt_target!();
    if let Some((e, why)) = boxes
        .iter()
        .zip(&classes)
        .find_map(|(e, cls)| cls.target_refusal(target, &e.creation).map(|why| (e, why)))
    {
        let name = patch
            .node(e.node)
            .map_or(e.class.as_str(), |n| n.name.as_str());
        return Err(diag!("control: `{}` (node {}): {}", name, e.node, why)
            .at_node(e.node, name)
            .code(Code::ClassNotLowered));
    }
    // the FFT tables of the boxes' largest transform, one block of the heap the ctx's boxes share
    let fft_points = boxes
        .iter()
        .zip(&classes)
        .map(|(e, cls)| cls.fft_points(&e.creation))
        .try_fold(0u32, |m, p| p.map(|p| m.max(p)))?;
    let heap = ExtClass::heap_minimum(&boxes, src.queue, max_sr)? + ExtClass::fft_bytes(fft_points);
    let box_heaps = pdlang_control::control::box_heaps(&boxes, src.queue, max_sr)?;
    for ((e, cls), bytes) in boxes.iter().zip(&classes).zip(&box_heaps) {
        if !cls.msgheap.is_empty() || cls.heap_msg > 0 {
            let name = patch
                .node(e.node)
                .map_or(e.class.as_str(), |n| n.name.as_str());
            pdlang_control::control::warn::emit(ext_message_heap_warning(name, e.node, *bytes));
        }
    }
    let (i32t, f64t, voidt) = (ctx.i32_type(), ctx.f64_type(), ctx.void_type());
    let ptr = ctx.ptr_type(AddressSpace::default());
    let host = |name: &str, ty: inkwell::types::FunctionType<'ctx>| host_fn(module, name, || ty);

    let abi = host(EXTRT_ABI_SYMBOL, voidt.fn_type(&[], false));
    builder.build_call(abi, &[], "").unwrap();
    let mut tables = ExtClass::patch_tables(patch, &boxes)?;
    // the tables a message's constant names name (a `tables method` message, pique's `list`), after every constructor
    if let Some(q) = src.queue {
        let named = ExtClass::call_tables(patch, &q.ext_calls(), &tables, boxes.len())?;
        tables.extend(named);
    }
    let table_points: Vec<usize> = tables.iter().map(|t| t.points.len()).collect();
    let with_args: Vec<(&ExtClass, &[Arg])> = classes
        .iter()
        .zip(&boxes)
        .map(|(c, e)| (*c, e.creation.as_slice()))
        .collect();
    let (block, bytes, counts) =
        externals_block(ctx, module, builder, st, &with_args, heap, &table_points)?;
    st.set_heap_bytes(heap);
    let size_t = match crate::compile::lowering_target() {
        crate::compile::Target::Native => ctx.i64_type(),
        crate::compile::Target::Wasm | crate::compile::Target::Arm => ctx.i32_type(),
    };
    // Ctx ABI: the heap the host gives `pdlang_init_blocks`, its `uint32_t` size widened to the start's `size_t`.
    let (heap_mem, heap_len) = match st.heap_param() {
        Some((p, n)) => (
            p,
            builder
                .build_int_z_extend_or_bit_cast(n, size_t, "ext.heap_bytes")
                .unwrap(),
        ),
        None => (
            render_heap(ctx, module, heap)?.unwrap_or(ptr.const_null()),
            size_t.const_int(heap, false),
        ),
    };
    let start = host(
        "pdlang_ext_start_block",
        i32t.fn_type(
            &[
                ptr.into(),
                size_t.into(),
                ptr.into(),
                f64t.into(),
                ptr.into(),
                ptr.into(),
                size_t.into(),
            ],
            false,
        ),
    );
    // the ctx (the hot block's base) is the key of its print hook; the render ABI has none
    let key = st.ctxp.unwrap_or(ptr.const_null());
    builder
        .build_call(
            start,
            &[
                block.into(),
                size_t.const_int(bytes, false).into(),
                counts.into(),
                sr.into(),
                key.into(),
                heap_mem.into(),
                heap_len.into(),
            ],
            "ext.start",
        )
        .unwrap();
    if st.ctxp.is_some() {
        host_entries(ctx, module, st, block);
    }
    let setup = host(
        "pdlang_ext_setup",
        i32t.fn_type(&[ptr.into(), ptr.into()], false),
    );
    let mut done: Vec<&str> = Vec::new();
    for e in &boxes {
        if !done.contains(&e.class.as_str()) {
            done.push(e.class.as_str());
            let f = host_fn(module, &e.setup, || voidt.fn_type(&[], false));
            builder
                .build_call(
                    setup,
                    &[block.into(), f.as_global_value().as_pointer_value().into()],
                    "ext.setup",
                )
                .unwrap();
        }
    }
    // the FFT tables, taken from the heap before the first constructor (as Pd's process holds them before any box runs a
    // transform), for the largest transform of the patch's boxes; a module without a class that calls Pd's FFT does
    // not import the entry
    if fft_points > 0 {
        let fft = host(
            "pdlang_ext_fft_points",
            i32t.fn_type(&[ptr.into(), i32t.into()], false),
        );
        builder
            .build_call(
                fft,
                &[
                    block.into(),
                    i32t.const_int(u64::from(fft_points), false).into(),
                ],
                "ext.fft",
            )
            .unwrap();
    }
    // the tables the boxes read, each registered right before the constructor of the first reader Pd makes after it
    // (`ExtTable::before`; after the last constructor when Pd makes every reader first): a private constant of its
    // points, which the runtime reads in place on wasm32 and thumbv7em and copies to `t_word`s on a 64-bit host
    let register_tables = |before: usize| {
        if !tables.iter().any(|t| t.before == before) {
            return;
        }
        let f32t = ctx.f32_type();
        let entry = |name: &str| {
            host(
                name,
                i32t.fn_type(&[ptr.into(), ptr.into(), ptr.into(), i32t.into()], false),
            )
        };
        for (k, t) in tables.iter().enumerate() {
            if t.before != before {
                continue;
            }
            if let Some((_, cells)) = src.written.iter().find(|(n, _)| *n == t.name) {
                let text = builder
                    .build_global_string_ptr(&t.name, &format!("ext.table{}.name", k))
                    .unwrap()
                    .as_pointer_value();
                builder
                    .build_call(
                        entry("pdlang_ext_table_live"),
                        &[
                            block.into(),
                            text.into(),
                            (*cells).into(),
                            i32t.const_int(t.points.len() as u64, false).into(),
                        ],
                        "ext.table",
                    )
                    .unwrap();
                continue;
            }
            let table = entry("pdlang_ext_table");
            let (name, points) = (&t.name, &t.points);
            let vals: Vec<FloatValue> =
                points.iter().map(|v| f32t.const_float(*v as f64)).collect();
            let g = module.add_global(
                f32t.array_type(vals.len() as u32),
                None,
                &format!("ext.table{}", k),
            );
            g.set_initializer(&f32t.const_array(&vals));
            g.set_constant(true);
            g.set_linkage(Linkage::Private);
            g.set_alignment(4);
            let text = builder
                .build_global_string_ptr(name, &format!("ext.table{}.name", k))
                .unwrap()
                .as_pointer_value();
            builder
                .build_call(
                    table,
                    &[
                        block.into(),
                        text.into(),
                        g.as_pointer_value().into(),
                        i32t.const_int(points.len() as u64, false).into(),
                    ],
                    "ext.table",
                )
                .unwrap();
        }
    };
    // each creation entry is declared at its first call, so a module imports only the entries its boxes use
    let new_floats = || {
        host(
            "pdlang_ext_new_floats",
            i32t.fn_type(
                &[
                    ptr.into(),
                    ptr.into(),
                    i32t.into(),
                    ptr.into(),
                    ptr.into(),
                    ptr.into(),
                ],
                false,
            ),
        )
    };
    for (k, e) in boxes.iter().enumerate() {
        register_tables(k);
        let str_ptr = |text: &str, what: &str| {
            builder
                .build_global_string_ptr(text, &format!("ext{}.{}", k, what))
                .unwrap()
                .as_pointer_value()
        };
        // each atom's float (0 for a symbol), in the creation order
        let args_ptr = if e.creation.is_empty() {
            ptr.const_null()
        } else {
            let arr = entry_alloca(
                builder,
                f64t.array_type(e.creation.len() as u32),
                &format!("ext{}.args", k),
            );
            for (i, a) in e.creation.iter().enumerate() {
                let slot = unsafe {
                    builder.build_in_bounds_gep(
                        f64t,
                        arr,
                        &[i32t.const_int(i as u64, false)],
                        "ext.arg",
                    )
                }
                .unwrap();
                let v = match a {
                    Arg::Num(v) => *v,
                    Arg::Sym(_) => 0.0,
                };
                builder.build_store(slot, f64t.const_float(v)).unwrap();
            }
            arr
        };
        let n_args = i32t.const_int(e.creation.len() as u64, false);
        let class = str_ptr(&e.class, "class");
        let in_lets = str_ptr(&extrt_in_lets(patch, e), "in");
        let out_lets = str_ptr(&e.out_lets, "out");
        if !e.creation.iter().any(|a| matches!(a, Arg::Sym(_))) {
            let call_args: [BasicMetadataValueEnum<'ctx>; 6] = [
                block.into(),
                class.into(),
                n_args.into(),
                args_ptr.into(),
                in_lets.into(),
                out_lets.into(),
            ];
            builder
                .build_call(new_floats(), &call_args, "ext.new")
                .unwrap();
            continue;
        }
        // a box with a symbol atom: beside the floats, each atom's symbol text (null for a float atom), which the
        // runtime interns with `gensym` in the ctx's symbol table
        let syms = entry_alloca(
            builder,
            ptr.array_type(e.creation.len() as u32),
            &format!("ext{}.syms", k),
        );
        for (i, a) in e.creation.iter().enumerate() {
            let slot = unsafe {
                builder.build_in_bounds_gep(
                    ptr,
                    syms,
                    &[i32t.const_int(i as u64, false)],
                    "ext.sym",
                )
            }
            .unwrap();
            let v = match a {
                Arg::Num(_) => ptr.const_null(),
                Arg::Sym(s) => str_ptr(s, &format!("sym{}", i)),
            };
            builder.build_store(slot, v).unwrap();
        }
        let new_atoms = host(
            "pdlang_ext_new_atoms",
            i32t.fn_type(
                &[
                    ptr.into(),
                    ptr.into(),
                    i32t.into(),
                    ptr.into(),
                    ptr.into(),
                    ptr.into(),
                    ptr.into(),
                ],
                false,
            ),
        );
        let call_args: [BasicMetadataValueEnum<'ctx>; 7] = [
            block.into(),
            class.into(),
            n_args.into(),
            args_ptr.into(),
            syms.into(),
            in_lets.into(),
            out_lets.into(),
        ];
        builder
            .build_call(new_atoms, &call_args, "ext.new")
            .unwrap();
    }
    register_tables(boxes.len());
    let Some((plan, dl)) = units else {
        return Ok(());
    };
    let mut exts: Vec<(usize, &super::UnitInst)> = plan
        .units
        .iter()
        .filter_map(|u| u.ext_inst.map(|k| (k, u)))
        .collect();
    exts.sort_by_key(|(k, _)| *k);
    let dsp = host(
        "pdlang_ext_dsp",
        i32t.fn_type(&[ptr.into(), i32t.into(), ptr.into(), i32t.into()], false),
    );
    // Pd runs the load-time messages before the DSP chain's `dsp` methods (glob_evalfile, src/g_canvas.c:2287-2289 at
    // f009fd8d: pd_doloadbang, then canvas_resume_dsp), and a clock they set, a `[delay 0]`'s, fires after them, in
    // the first tick. A queue plan's load-time messages are its target 0, the queue's first node, run at time 0 before any
    // other: the calls are the module's internal `ext.dsp(ctx)`, which target 0 calls last (`queue_gen.rs`), the
    // vectors addressed from its ctx. Without a queue no message reaches a unit before it runs: they are made here.
    if src.queue.is_none() || exts.is_empty() {
        emit_dsp_calls(builder, st, dl, &exts, dsp, block, None);
        return Ok(());
    }
    let init_at = builder
        .get_insert_block()
        .expect("pdlang_init's builder has a block");
    let f = module.add_function(
        EXT_DSP_FN,
        voidt.fn_type(&[ptr.into()], false),
        Some(Linkage::Internal),
    );
    builder.position_at_end(ctx.append_basic_block(f, "entry"));
    let pctx = f.get_nth_param(0).unwrap().into_pointer_value();
    let block = ext_block_in(module, builder, pctx);
    emit_dsp_calls(builder, st, dl, &exts, dsp, block, Some(pctx));
    builder.build_return(None).unwrap();
    builder.position_at_end(init_at);
    Ok(())
}

/// The internal `void ext.dsp(ptr ctx)` of a queue plan with external units: their `pdlang_ext_dsp` calls, which the
/// queue's target 0 makes after the load-time messages (`queue_gen.rs`).
pub(in crate::lower) const EXT_DSP_FN: &str = "ext.dsp";

/// One `pdlang_ext_dsp(block, inst, vecs, nvecs)` per external unit of `exts`, in instance order, at the builder's
/// position: the unit's buffers as `pdlang_init` made them, or, given `from_ctx`, addressed from that ctx.
fn emit_dsp_calls<'ctx>(
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    dl: &DelayRt<'ctx>,
    exts: &[(usize, &super::UnitInst)],
    dsp: FunctionValue<'ctx>,
    block: inkwell::values::PointerValue<'ctx>,
    from_ctx: Option<inkwell::values::PointerValue<'ctx>>,
) {
    let llctx = dsp.get_type().get_context();
    let (i32t, ptr) = (llctx.i32_type(), llctx.ptr_type(AddressSpace::default()));
    for (k, u) in exts {
        let n_vecs = u.class.n_in + u.class.n_out;
        let vecs = entry_alloca(
            builder,
            ptr.array_type(n_vecs as u32),
            &format!("ext{}.vecs", k),
        );
        let bufs = dl.unit_in[u.in_base..u.in_base + u.class.n_in]
            .iter()
            .chain(&dl.unit_out[u.out_base..u.out_base + u.class.n_out]);
        for (i, b) in bufs.enumerate() {
            let b = match from_ctx {
                Some(c) => st.slot_ptr_from_ctx(builder, c, *b, &format!("ext{}.vec{}", k, i)),
                None => *b,
            };
            let slot = unsafe {
                builder.build_in_bounds_gep(
                    ptr,
                    vecs,
                    &[i32t.const_int(i as u64, false)],
                    "ext.vec",
                )
            }
            .unwrap();
            builder.build_store(slot, b).unwrap();
        }
        builder
            .build_call(
                dsp,
                &[
                    block.into(),
                    i32t.const_int(*k as u64, false).into(),
                    vecs.into(),
                    i32t.const_int(n_vecs as u64, false).into(),
                ],
                "ext.dsp",
            )
            .unwrap();
    }
}

/// Per signal outlet of the external unit `node` (`n_in` signal inlets, `n_out` signal outlets), the inlet whose vector
/// the outlet's vector is, as Pd's DSP sort hands them out; `None` for an outlet with a vector of its own
/// (docs/DESIGN-externals.md 2.5). `ugen_doit` (src/d_ugen.c at f009fd8d, lines 917-941) frees each input signal of the
/// box whose last reference this box holds onto its size's free list, in inlet order, before it makes the outputs
/// (lines 942-960, or the class's `dsp` through `signal_setmultiout`, lines 596-601, in outlet order in the classes
/// lowered), and `signal_new` (lines 511-534) pops that LIFO list: outlet 0 gets the last input freed, outlet 1 the one
/// before. An external whose `perform` writes an output before it reads an input then reads what it wrote (ELSE's `mix~`
/// clears its outputs first, `xselect2.mc~` adds into its output).
///
/// The inputs freed here are those of [`freed_here`]. An outlet past them gets a vector another box freed earlier in
/// Pd, holding that box's last block, which is not modelled: it has a vector of its own.
pub(in crate::lower) fn out_vecs(
    patch: &Patch,
    node: NodeId,
    n_in: usize,
    n_out: usize,
) -> Vec<Option<usize>> {
    let freed: Vec<usize> = (0..n_in)
        .filter(|&e| freed_here(patch, node, InletIdx::new(e)))
        .collect();
    (0..n_out)
        .map(|p| freed.len().checked_sub(p + 1).map(|i| freed[i]))
        .collect()
}

/// Is the input signal of `node`'s signal inlet `inlet` one Pd frees at `node` (`signal_dereference` taking its count of
/// references to 0)? That is an inlet no signal reaches (Pd fills a fresh signal from the inlet's scalar, lines
/// 889-915: no lowered class asks for `CLASS_NOPROMOTESIG`), one two or more signals reach (their sum is a fresh signal,
/// lines 1009-1036), and one a single signal outlet reaches when that outlet has no other connection. A signal through
/// a sub-patch's `inlet~` or `outlet~` is borrowed (src/g_io.c at f009fd8d, lines 172-180 and 571-581), and Pd frees it
/// only after the outputs are made: not freed here. An outlet with several connections is freed at its last consumer in
/// Pd's DSP order, which is not modelled: not freed here. Neither is the copy a switched or reblocked canvas's `outlet~`
/// makes, which Pd frees at its consumer.
fn freed_here(patch: &Patch, node: NodeId, inlet: InletIdx) -> bool {
    let signal_src = |e: &&Edge| {
        patch.node(e.src_node).is_some_and(|s| {
            sig_src_node(s)
                && lowered_class(patch, &s.name).is_none_or(|c| {
                    c.box_outlets(&s.args).get(e.src_outlet.index()) == Some(&Let::Signal)
                })
        })
    };
    let into: Vec<&Edge> = patch
        .edges
        .iter()
        .filter(|e| e.dst_node == node && e.dst_inlet == inlet)
        .filter(signal_src)
        .collect();
    let [e] = into.as_slice() else {
        return true;
    };
    let borrowed = patch.node(e.src_node).is_some_and(|s| {
        [
            pdlang_front::pdparse::SIG_LET_IN,
            pdlang_front::pdparse::SIG_LET_OUT,
            pdlang_front::pdparse::SIG_LET_ZERO,
        ]
        .contains(&s.name.as_str())
    });
    let fanout = patch
        .edges
        .iter()
        .filter(|o| o.src_node == e.src_node && o.src_outlet == e.src_outlet)
        .count();
    !borrowed && fanout == 1
}

#[cfg(test)]
mod tests {
    use super::super::UnitBody;
    use super::*;
    use pdlang_front::ids::InletIdx;
    use pdlang_front::ids::NodeId;
    use pdlang_front::ids::OutletIdx;
    use pdlang_front::pdparse::{self, CompatMode};

    /// The descriptors the tests load with `--ext-path`'s loader: classes of the shapes the lowering builds, named
    /// `pfx...` so no other test's class is one of them (crates/pdlang-control/testdata/extpath/fixtures/README.txt).
    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/pdlang-control/testdata/extpath/fixtures"
    );

    /// The fixture unit classes these tests read, the built-in ones after them: every class the lowering builds as a
    /// unit here.
    const UNITS: [&str; 16] = [
        "pfxctor~",
        "pfxavg~",
        "pfxpeakamp~",
        "pfxzerox~",
        "pfxdrive~",
        "pfxmax~",
        "pfxclip~",
        "pfxudeg~",
        "pfxdown~",
        "pfxms~",
        "pfxdelta~",
        "pfxwrap~",
        "pfxcres~",
        "pfxcsvf~",
        "bob~",
        "lrshift~",
    ];

    /// The mixed classes of [`UNITS`]: a unit the queue also calls.
    const MIXED_UNITS: [&str; 2] = ["pfxavg~", "pfxpeakamp~"];

    /// Register the fixture classes for this process (the registry is the process's; a second load is a no-op).
    fn fixtures() {
        let names: Vec<&str> = UNITS
            .iter()
            .copied()
            .filter(|n| n.starts_with("pfx"))
            .collect();
        ExtClass::load_ext_path(&[FIXTURES.to_string()], &names).expect("the fixtures load");
    }

    fn patch(mode: CompatMode) -> Patch {
        fixtures();
        let mut p = pdparse::parse_patch(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 lrshift~ 1;\n#X obj 0 60 bob~;\n#X obj 0 90 dac~;\n",
        )
        .expect("parses");
        p.compat = mode;
        p
    }

    #[test]
    fn only_the_lowered_externals_are_units_and_only_in_the_pd_modes() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let p = patch(mode);
            let c = super::super::unit_class(&p, "lrshift~").expect("a unit");
            assert_eq!((c.n_in, c.n_out), (1, 1));
            assert!(matches!(c.body, UnitBody::External));
            let b = super::super::unit_class(&p, "bob~").expect("a unit");
            assert_eq!((b.n_in, b.n_out), (3, 1));
            assert!(matches!(b.body, UnitBody::External));
            // loaded mixed classes, `pfxavg~` and `pfxpeakamp~` (a clock), are units with no signal outlet
            let a = super::super::unit_class(&p, "pfxavg~").expect("a unit");
            assert_eq!((a.n_in, a.n_out), (1, 0));
            assert!(matches!(a.body, UnitBody::External));
            let k = super::super::unit_class(&p, "pfxpeakamp~").expect("a unit");
            assert_eq!((k.n_in, k.n_out), (1, 0));
            assert!(matches!(k.body, UnitBody::External));
            // a class with neither a built-in nor a loaded descriptor is an unknown class, not a unit
            assert!(super::super::unit_class(&p, "pfxunone~").is_none());
        }
        let hv = patch(CompatMode::Hvcc);
        assert!(super::super::unit_class(&hv, "lrshift~").is_none());
        assert!(super::super::unit_class(&hv, "bob~").is_none());
        assert!(super::super::unit_class(&hv, "pfxavg~").is_none());
        assert!(super::super::unit_class(&hv, "fft~").is_some());
    }

    const CHAIN: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 lrshift~ 16;\n#X obj 0 60 lrshift~ -5;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

    fn module_text(src: &str, mode: CompatMode) -> Result<String, Diag> {
        fixtures();
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(src).expect("parses");
        p.compat = mode;
        crate::lower::build_ctx_module_from_graph_opts(
            &ctx,
            "t",
            &p,
            None,
            crate::lower::DEFAULT_MAX_SR,
        )
        .map(|m| m.print_to_string().to_string())
    }

    /// The text of the function `name` in a printed module.
    fn function<'a>(ir: &'a str, name: &str) -> &'a str {
        let at = ir
            .find(&format!("define void @{}(", name))
            .unwrap_or_else(|| panic!("no {} in the module", name));
        let rest = &ir[at..];
        &rest[..rest.find("\n}\n").expect("function end")]
    }

    /// The text of the internal function `name` (returning void) in a printed module.
    fn internal_fn<'a>(ir: &'a str, name: &str) -> &'a str {
        let at = ir
            .find(&format!("define internal void @{}(", name))
            .unwrap_or_else(|| panic!("no {} in the module", name));
        let rest = &ir[at..];
        &rest[..rest.find("\n}\n").expect("function end")]
    }

    #[test]
    fn init_makes_the_instances_in_order_and_process_performs_each_once() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(CHAIN, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            let at = |s: &str| {
                init.find(s)
                    .unwrap_or_else(|| panic!("`{}` not in pdlang_init_blocks", s))
            };
            // reset, one setup (both boxes are one class), both instances created, then both `dsp`
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 2);
            assert_eq!(init.matches("@pdlang_ext_dsp(").count(), 2);
            let new0 = at("@pdlang_ext_new_floats(");
            assert!(at("@pdlang_ext_start_block(") < at("@pdlang_ext_setup("));
            assert!(at("@pdlang_ext_setup(") < new0);
            assert!(init.rfind("@pdlang_ext_new_floats(").unwrap() < at("@pdlang_ext_dsp("));
            assert!(init.contains("%ext0.vecs") && init.contains("%ext1.vecs"));
            let process = function(&ir, "pdlang_process");
            let performs: Vec<&str> = process
                .lines()
                .filter(|l| l.contains("@pdlang_ext_perform("))
                .collect();
            assert_eq!(performs.len(), 2, "{:?}", performs);
            assert!(performs[0].contains("i32 0") && performs[1].contains("i32 1"));
        }
    }

    /// The text of the function `name` (returning `ret`) in a printed module.
    fn function_ret<'a>(ir: &'a str, ret: &str, name: &str) -> &'a str {
        let at = ir
            .find(&format!("define {} @{}(", ret, name))
            .unwrap_or_else(|| panic!("no {} in the module", name));
        let rest = &ir[at..];
        &rest[..rest.find("\n}\n").expect("function end")]
    }

    /// The constant a module's `i32 @<name>()` returns.
    fn ret_const(ir: &str, name: &str) -> u64 {
        let f = function_ret(ir, "i32", name);
        f.lines()
            .find_map(|l| l.trim().strip_prefix("ret i32 "))
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("{} returns no constant: {}", name, f))
    }

    /// A patch of `sigmund~` boxes with the creation texts `boxes`, each fed by one `osc~` and printing its outlets.
    fn sigmund_patch(boxes: &[&str]) -> String {
        let mut t = String::from("#N canvas 0 0 400 300 12;\n#X obj 10 10 osc~ 440;\n");
        let mut wires = String::new();
        for (k, b) in boxes.iter().enumerate() {
            let n = 1 + 3 * k;
            t.push_str(&format!(
                "#X obj 10 40 sigmund~ {};\n#X obj 10 70 print a{};\n#X obj 90 70 print b{};\n",
                b, k, k
            ));
            wires.push_str(&format!(
                "#X connect 0 0 {n} 0;\n#X connect {n} 0 {} 0;\n#X connect {n} 1 {} 0;\n",
                n + 1,
                n + 2
            ));
        }
        t + &wires
    }

    /// A patch with `sigmund~` boxes takes the FFT tables of its largest transform (twice a box's `-npts`, 2048 points
    /// at the default 1024) from the heap with one `pdlang_ext_fft_points` call after the setups and before the first
    /// constructor, and `pdlang_heap_size()` counts the tables' bytes (`ExtClass::fft_bytes`) beside each box's
    /// measured heap (12,368 B at the default, 17,232 B at `-npts 2048`). A patch of no class that calls Pd's FFT
    /// imports no such entry.
    #[test]
    fn sigmund_boxes_take_the_fft_tables_of_their_largest_transform_before_the_constructors() {
        assert_eq!(ExtClass::fft_bytes(2048), 24736);
        assert_eq!(ExtClass::fft_bytes(4096), 49440);
        let cases: [(&[&str], u32, u64); 2] = [
            (&["pitch env"], 2048, 12368 + 24736),
            (
                &["pitch env", "-npts 2048 pitch env"],
                4096,
                12368 + 17232 + 49440,
            ),
        ];
        for (boxes, points, heap) in cases {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ir = module_text(&sigmund_patch(boxes), mode).expect("lowers");
                let init = function(&ir, "pdlang_init_blocks");
                let call = format!(
                    "call i32 @pdlang_ext_fft_points(ptr %ext_block, i32 {})",
                    points
                );
                assert_eq!(
                    init.matches("@pdlang_ext_fft_points(").count(),
                    1,
                    "{}",
                    init
                );
                let at = init
                    .find(&call)
                    .unwrap_or_else(|| panic!("{}: {}", call, init));
                assert!(
                    at > init.rfind("@pdlang_ext_setup(").expect("a setup"),
                    "{}",
                    init
                );
                assert!(
                    at < init.find("@pdlang_ext_new").expect("a constructor"),
                    "{}",
                    init
                );
                assert_eq!(ret_const(&ir, "pdlang_heap_size"), heap);
            }
        }
        assert!(!module_text(CHAIN, CompatMode::Libpd)
            .expect("lowers")
            .contains("pdlang_ext_fft_points"));
    }

    /// A box whose creation words or atoms give it other outlets than its descriptor's is lowered with its own: each
    /// instance's outlet kinds passed to its constructor (`sigmund~ pitch` one outlet, `pitch env note` three, a wire
    /// from each kept; `fiddle~ 1024 2` five, `fiddle~ 1024 1 20 3` five), and `pdlang_heap_size()` counts the heap
    /// such a box takes past its descriptor's (16 B for a third word, 16 B for three peaks).
    #[test]
    fn a_box_is_lowered_with_the_outlets_its_creation_atoms_give() {
        let fiddles = "#N canvas 0 0 400 300 12;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 fiddle~ 1024 2;\n\
                       #X obj 10 70 fiddle~ 1024 1 20 3;\n#X obj 10 100 print a;\n#X connect 0 0 1 0;\n\
                       #X connect 0 0 2 0;\n#X connect 1 3 3 0;\n#X connect 2 4 3 0;\n";
        let cases: [(String, &[&str], u64); 2] = [
            (
                sigmund_patch(&["pitch", "pitch env note"]),
                &["c", "ccc"],
                12368 + 12368 + 16 + ExtClass::fft_bytes(2048),
            ),
            (
                fiddles.to_string(),
                &["ccccc", "ccccc"],
                10336 + 10336 + 16 + ExtClass::fft_bytes(1024),
            ),
        ];
        for (src, outs, heap) in &cases {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ir = module_text(src, mode).expect("lowers");
                for (k, o) in outs.iter().enumerate() {
                    let def = format!("@ext{}.out = private unnamed_addr constant", k);
                    let line = ir
                        .lines()
                        .find(|l| l.starts_with(&def))
                        .unwrap_or_else(|| panic!("{}: {}", def, ir));
                    assert!(line.contains(&format!("c\"{}\\00\"", o)), "{}", line);
                }
                assert_eq!(ret_const(&ir, "pdlang_heap_size"), *heap, "{:?}", mode);
            }
        }
    }

    /// A patch with externals has a block of its own named `externals` whose size is the runtime's layout of its
    /// boxes' counts on the target (`ExtClass::extrt_counts`, native here), and `pdlang_init_blocks` starts the runtime
    /// on that block with the counts as a constant of the module and the heap the host gives it (its `heap` and
    /// `heap_bytes`, widened to `size_t`); `pdlang_init` gives the boxes' minimum, `pdlang_heap_size()` (0 when no box
    /// has a heap). The block's access is SAMPLE with a performed unit, CONTROL for control classes only. A patch
    /// without externals has no such block and no start.
    #[test]
    fn a_patch_with_externals_has_the_externals_block_and_starts_the_runtime_on_it() {
        fixtures();
        let lr = ext_class("lrshift~").unwrap();
        let ch = ext_class("choice").unwrap();
        type Boxes<'a> = Vec<(&'a ExtClass, &'a [f64])>;
        // the heap's minimum: none for `lrshift~` (no heap), 16,400 B for `choice`
        let cases: [(&str, Boxes, u32, u64); 2] = [
            (CHAIN, vec![(lr, &[16.0]), (lr, &[-5.0])], 0, 0),
            (CHOICE, vec![(ch, &[])], 1, 16400),
        ];
        for (src, boxes, access, heap) in cases {
            let n = ExtClass::extrt_counts(&boxes, ExtClass::EXTRT_NATIVE).unwrap();
            let bytes = n.block_bytes(ExtClass::EXTRT_NATIVE);
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ir = module_text(src, mode).expect("lowers");
                let init = function(&ir, "pdlang_init_blocks");
                assert_eq!(init.matches("@pdlang_ext_start_block(").count(), 1);
                assert!(!init.contains("@pdlang_ext_start("), "{}", init);
                assert!(
                    init.contains(
                        "%ext_block = getelementptr inbounds i8, ptr %block1_base.v, i32 0\n"
                    ),
                    "{}",
                    init
                );
                assert!(
                    init.contains(&format!(
                        "%ext.start = call i32 @pdlang_ext_start_block(ptr %ext_block, i64 {}, ptr @ext.counts, \
                         double %sr, ptr %ctx, ptr %heap, i64 %ext.heap_bytes)",
                        bytes
                    )),
                    "{}",
                    init
                );
                assert_eq!(ret_const(&ir, "pdlang_heap_size"), heap);
                assert!(
                    function(&ir, "pdlang_init").contains(&format!("ptr %heap_at, i32 {})", heap)),
                    "{}",
                    ir
                );
                let vals: Vec<String> = n.values().iter().map(|v| format!("i32 {}", v)).collect();
                assert!(
                    ir.contains(&format!(
                        "@ext.counts = private unnamed_addr constant [11 x i32] [{}]",
                        vals.join(", ")
                    )),
                    "{}",
                    ir
                );
                assert!(ir.contains("c\"externals\\00\""), "{}", ir);
                let info = function_ret(&ir, "i32", "pdlang_block_info");
                // the block's entry: its name, its size, align 16, its access
                let case = info
                    .split("\nb")
                    .find(|c| c.contains("store ptr @bi.1.name"))
                    .unwrap_or_else(|| panic!("no entry of block 1: {}", info));
                let stored: Vec<&str> = case
                    .lines()
                    .filter_map(|l| l.trim().strip_prefix("store i32 "))
                    .map(|l| l.split(',').next().unwrap())
                    .collect();
                assert_eq!(
                    &stored[..3],
                    &[bytes.to_string(), "16".to_string(), access.to_string()],
                    "{}",
                    case
                );
            }
        }
        let none = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 dac~;\n#X connect 0 0 1 0;\n";
        let ir = module_text(none, CompatMode::Pdlang).expect("lowers");
        assert!(!ir.contains("externals") && !ir.contains("ext.counts"));
    }

    /// The ctx's one externals heap is the host's, of the boxes' minimum at least: `choice`'s 16 + 16,384 = 16,400 B,
    /// `pdlang_heap_size()`, and `pfxgpeak~`'s 864 B beside a unit. The block table has no block of it;
    /// `pdlang_ctx_size()` counts it after the last block, where `pdlang_init` places it (`ctx + pdlang_ctx_size() -
    /// pdlang_heap_size()`, 16-aligned); the externals block's heap count `heap_bytes` is the same minimum, and
    /// `pdlang_init_blocks` hands the host's heap to the start, before any box is created. The render ABI hands it a
    /// 16-aligned array of the module of the same size. A patch whose boxes have no heap (`lrshift~`) has a heap of 0
    /// and no array.
    #[test]
    fn the_externals_heap_is_the_hosts_and_pdlang_init_places_the_minimum_after_the_blocks() {
        fixtures();
        let ch = ext_class("choice").unwrap();
        let n = ExtClass::extrt_counts(&[(ch, &[])], ExtClass::EXTRT_NATIVE).unwrap();
        assert_eq!(n.heap_bytes, 16400);
        // the heap's offset in pdlang_init, checked against pdlang_ctx_size() - pdlang_heap_size()
        let placed = |ir: &str| -> u64 {
            let init = function(ir, "pdlang_init");
            let at = init
                .lines()
                .find_map(|l| {
                    l.trim()
                        .strip_prefix("%heap_at = getelementptr inbounds i8, ptr %ctx, i32 ")
                })
                .unwrap_or_else(|| panic!("no heap offset: {}", init));
            let at: u64 = at.parse().unwrap();
            let heap = ret_const(ir, "pdlang_heap_size");
            assert_eq!(at + heap, ret_const(ir, "pdlang_ctx_size"), "{}", ir);
            assert_eq!(at % 16, 0);
            assert!(
                init.contains(&format!("ptr %heap_at, i32 {})", heap)),
                "{}",
                init
            );
            heap
        };
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(CHOICE, mode).expect("lowers");
            assert!(!ir.contains("externals heap"), "{}", ir);
            assert!(!ir.contains("choice 0 heap"), "{}", ir);
            let init = function(&ir, "pdlang_init_blocks");
            assert!(
                init.contains("ptr %ctx, ptr %heap, i64 %ext.heap_bytes)"),
                "{}",
                init
            );
            assert!(
                init.contains("%ext.heap_bytes = zext i32 %heap_bytes to i64"),
                "{}",
                init
            );
            let start = init.find("@pdlang_ext_start_block(").unwrap();
            assert!(start < init.find("@pdlang_ext_new_floats(").unwrap());
            assert_eq!(placed(&ir), 16400);
            // beside a unit
            heap_fixtures();
            let unit = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxgpeak~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
            let ir = module_text(unit, mode).expect("lowers");
            assert_eq!(placed(&ir), 864);
            assert!(!ir.contains("externals heap"), "{}", ir);
        }
        // the render ABI: an array of the module
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(CHOICE).expect("parses");
        p.compat = CompatMode::Pdlang;
        let ir = crate::lower::build_module_from_graph_opts(
            &ctx,
            "t",
            &p,
            None,
            crate::lower::DEFAULT_MAX_SR,
        )
        .map(|m| m.print_to_string().to_string())
        .expect("lowers");
        assert!(
            ir.contains("@ext.heap = private global [16400 x i8] zeroinitializer, align 16"),
            "{}",
            ir
        );
        assert!(ir.contains("ptr @ext.heap, i64 16400)"), "{}", ir);
        assert!(!ir.contains("@pdlang_ext_heap("), "{}", ir);
        // a small heap (the fixture `pfxscale`'s 32 + 16 B), of its 48 B
        ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxscale"]).expect("the fixture loads");
        let scale = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 bang;\n#X obj 0 60 pfxscale;\n#X obj 0 90 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let ir = module_text(scale, CompatMode::Pdlang).expect("lowers");
        assert_eq!(placed(&ir), 48);
        let sc = ext_class("pfxscale").unwrap();
        let n = ExtClass::extrt_counts(&[(sc, &[])], ExtClass::EXTRT_NATIVE).unwrap();
        assert_eq!(n.heap_bytes, 48);
        // boxes with none (`lrshift~`): a heap of 0, no array
        let ir = module_text(CHAIN, CompatMode::Pdlang).expect("lowers");
        assert_eq!(placed(&ir), 0);
        assert!(!ir.contains("ext.heap ="), "{}", ir);
    }

    #[test]
    fn a_patch_without_an_external_names_no_runtime_entry() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(!module_text(src, mode)
                .expect("lowers")
                .contains("pdlang_ext_"));
        }
    }

    /// Every ctx object defines `pdlang_heap_size` and `pdlang_heap_stats`: a patch with C externals over the runtime's
    /// `pdlang_extrt_heap_stats` on its externals block, one without them the stub that fills the five fields with 0
    /// and returns 0, with a heap size of 0.
    #[test]
    fn every_ctx_object_defines_the_heap_entries() {
        fixtures();
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(CHOICE, mode).expect("lowers");
            let stats = function_ret(&ir, "i32", "pdlang_heap_stats");
            assert!(stats.contains("@ext.state("), "{}", stats);
            assert!(
                stats.contains("call i32 @pdlang_extrt_heap_stats(ptr %ext.blk, ptr %1)"),
                "{}",
                stats
            );
            assert_eq!(ret_const(&ir, "pdlang_heap_size"), 16400);
        }
        let none = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 dac~;\n#X connect 0 0 1 0;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc] {
            let ir = module_text(none, mode).expect("lowers");
            let stats = function_ret(&ir, "i32", "pdlang_heap_stats");
            assert_eq!(stats.matches("store i32 0, ptr ").count(), 5, "{}", stats);
            assert!(stats.contains("ret i32 0"), "{}", stats);
            assert!(!ir.contains("pdlang_extrt_heap_stats"), "{}", ir);
            assert_eq!(ret_const(&ir, "pdlang_heap_size"), 0);
        }
    }

    /// A patch compiled for the render ABI, which has no blocks, starts the runtime on an array of its own: a private,
    /// zero-initialised, 16-aligned global `ext.block` of the runtime's layout of its boxes' counts on the target (the
    /// size the ctx ABI's `externals` block has), with the same counts constant, and its heap on a second, `ext.heap`, of
    /// the boxes' minimum; it imports no `pdlang_ext_start`. (The
    /// render ABI builds a patch of control classes; one with a block unit is refused before its externals.)
    #[test]
    fn a_render_abi_patch_with_externals_starts_the_runtime_on_an_array_of_its_own() {
        fixtures();
        let ch = ext_class("choice").unwrap();
        type Boxes<'a> = Vec<(&'a ExtClass, &'a [f64])>;
        let cases: [(&str, Boxes); 1] = [(CHOICE, vec![(ch, &[])])];
        for (src, boxes) in cases {
            let n = ExtClass::extrt_counts(&boxes, ExtClass::EXTRT_NATIVE).unwrap();
            let bytes = n.block_bytes(ExtClass::EXTRT_NATIVE);
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                fixtures();
                let ctx = Context::create();
                let mut p = pdparse::parse_patch(src).expect("parses");
                p.compat = mode;
                let ir = crate::lower::build_module_from_graph_opts(
                    &ctx,
                    "t",
                    &p,
                    None,
                    crate::lower::DEFAULT_MAX_SR,
                )
                .map(|m| m.print_to_string().to_string())
                .expect("lowers");
                assert!(
                    ir.contains(&format!(
                        "@ext.block = private global [{} x i8] zeroinitializer, align 16",
                        bytes
                    )),
                    "{}",
                    ir
                );
                assert!(
                    ir.contains(&format!(
                        "call i32 @pdlang_ext_start_block(ptr @ext.block, i64 {}, ptr @ext.counts, double ",
                        bytes
                    )),
                    "{}",
                    ir
                );
                assert_eq!(ir.matches("call i32 @pdlang_ext_start_block(").count(), 1);
                // no ctx (NULL), and the heap: the array `ext.heap` of `choice`'s 16,400 B
                assert!(
                    ir.contains(", ptr null, ptr @ext.heap, i64 16400)\n"),
                    "{}",
                    ir
                );
                assert!(
                    ir.contains(
                        "@ext.heap = private global [16400 x i8] zeroinitializer, align 16"
                    ),
                    "{}",
                    ir
                );
                let vals: Vec<String> = n.values().iter().map(|v| format!("i32 {}", v)).collect();
                assert!(ir.contains(&format!(
                    "@ext.counts = private unnamed_addr constant [11 x i32] [{}]",
                    vals.join(", ")
                )));
                assert!(!ir.contains("@pdlang_ext_start("), "{}", ir);
                // no ctx: no host entries and no state function; every call names the array
                assert!(!ir.contains("define i32 @pdlang_ext_failed("), "{}", ir);
                assert!(!ir.contains("@ext.state("), "{}", ir);
                let calls: Vec<&str> = ir
                    .lines()
                    .filter(|l| l.contains("call ") && l.contains("@pdlang_ext_"))
                    .collect();
                assert!(calls.len() > 2, "{}", ir);
                for l in calls {
                    assert!(l.contains("(ptr @ext.block, "), "{}", l);
                }
            }
        }
    }

    /// A patch with externals references the runtime's ABI version symbol, called once before `pdlang_ext_start_block` and
    /// declared, not defined, so a runtime of another version fails the link naming it; one without externals does not.
    #[test]
    fn a_patch_with_externals_references_the_runtime_abi() {
        let none = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 dac~;\n#X connect 0 0 1 0;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(CHAIN, mode).expect("lowers");
            assert!(ir.contains("declare void @pdlang_extrt_abi_4()"), "{}", ir);
            assert!(!ir.contains("define void @pdlang_extrt_abi_4("));
            assert!(!ir.contains("pdlang_extrt_abi_3"), "{}", ir);
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("call void @pdlang_extrt_abi_4()").count(), 1);
            let abi = init.find("@pdlang_extrt_abi_4(").unwrap();
            assert!(abi < init.find("@pdlang_ext_start_block(").expect("start"));
            assert!(!module_text(none, mode)
                .expect("lowers")
                .contains("pdlang_extrt_abi"));
        }
    }

    /// Ctx ABI: every runtime call after the start passes the ctx's externals block (`pdlang_init_blocks` its pointer
    /// there, every other function the block `ext.state` loads from its ctx), for a unit's `perform` and a control
    /// class's queue calls alike; the start gets the ctx; and the module defines the host's `pdlang_ext_set_print(ctx,
    /// ..)` over `pdlang_extrt_set_print(ctx, ..)`, and `pdlang_ext_failed(ctx)` and `pdlang_ext_inert(ctx, k)` over
    /// the runtime's on the ctx's block.
    #[test]
    fn every_runtime_call_passes_the_ctxs_externals_block_and_the_host_entries_take_the_ctx() {
        fixtures();
        for src in [CHAIN, CHOICE] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ir = module_text(src, mode).expect("lowers");
                let mut later = 0;
                for f in ir.split("\ndefine ").skip(1) {
                    let name = f.split('(').next().unwrap_or("");
                    for l in f
                        .lines()
                        .filter(|l| l.contains("call ") && l.contains("@pdlang_ext_"))
                    {
                        let arg = l.split_once("@pdlang_ext_").unwrap().1;
                        let arg = &arg[arg.find('(').unwrap() + 1..];
                        if l.contains("@pdlang_ext_start_block(") {
                            assert!(l.contains(", ptr %ctx, ptr "), "{}", l);
                        } else if name.ends_with("@pdlang_init_blocks") {
                            assert!(arg.starts_with("ptr %ext_block, "), "{}", l);
                        } else {
                            assert!(arg.starts_with("ptr %ext.blk"), "{}: {}", name, l);
                            later += 1;
                        }
                    }
                }
                assert!(later > 0, "no runtime call after pdlang_init: {}", ir);
                for (entry, rt, args) in [
                    ("set_print", "set_print", "ptr %0, ptr %1, ptr %2"),
                    ("failed", "failed", "ptr %0"),
                    ("inert", "inert", "ptr %0, i32 %1"),
                ] {
                    let body = function_ret(&ir, "i32", &format!("pdlang_ext_{}", entry));
                    assert!(
                        body.starts_with(&format!("define i32 @pdlang_ext_{}({})", entry, args)),
                        "{}",
                        body
                    );
                    assert!(body.contains(&format!("@pdlang_extrt_{}(", rt)), "{}", body);
                    assert_eq!(
                        body.contains("@ext.state(ptr %0)"),
                        entry != "set_print",
                        "{}",
                        body
                    );
                }
            }
        }
    }

    #[test]
    fn a_creation_argument_pd_would_not_accept_is_refused() {
        let src = CHAIN.replace("lrshift~ 16", "lrshift~ foo");
        let e = module_text(&src, CompatMode::Libpd).expect_err("refused");
        assert!(
            e.text().contains("bad arguments for object `lrshift~ foo`"),
            "{}",
            e
        );
    }

    #[test]
    fn every_lowered_external_has_only_signal_lets_but_a_mixed_one_and_no_run_time_machinery() {
        fixtures();
        for name in UNITS {
            let c = ext_class(name).expect("has a descriptor");
            assert!(c.is_unit(), "{}", name);
            assert_eq!(c.is_mixed(), MIXED_UNITS.contains(&name), "{}", name);
            assert!(!c.inlets.is_empty() && !c.outlets.is_empty(), "{}", name);
            if MIXED_UNITS.contains(&name) {
                // `pfxavg~`: a signal inlet, one control outlet, the `bang` method; `pfxpeakamp~` also forwards a float
                // to `ft1` from a second inlet and has one clock
                assert_eq!(c.inlets[0], Let::Signal, "{}", name);
                assert_eq!(ExtClass::signal_lets(&c.outlets), 0, "{}", name);
                assert!(c.methods.iter().any(|m| m == "bang"), "{}", name);
                assert_eq!(c.clocks, u32::from(name == "pfxpeakamp~"), "{}", name);
            } else {
                assert_eq!(ExtClass::signal_lets(&c.inlets), c.inlets.len(), "{}", name);
                // `pfxms~`: one signal outlet and a control outlet only its float method sends from, which
                // `ext_unit_inlets` refuses an edge out of
                let converter = name == "pfxms~";
                assert_eq!(
                    ExtClass::signal_lets(&c.outlets),
                    c.outlets.len() - usize::from(converter),
                    "{}",
                    name
                );
                assert_eq!(
                    c.outlets
                        .get(1)
                        .is_some_and(|o| matches!(o, Let::Control(_))),
                    converter,
                    "{}",
                    name
                );
                assert_eq!(c.clocks, 0, "{}", name);
            }
            // nothing sends a message out of `perform`: the clock's callback does (method context)
            assert!(!c.emits_from_perform, "{}", name);
        }
    }

    /// Noise on bob~'s inlet 0, a float message into each of inlets 1 and 2, an extra creation argument Pd drops.
    const BOB: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 noise~;\n#X msg 0 20 0.25;\n#X msg 0 40 0.5;\n#X obj 0 60 bob~ 1;\n#X obj 0 90 dac~;\n#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n#X connect 2 0 3 2;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

    #[test]
    fn a_bob_unit_is_one_instance_with_three_input_vectors_and_one_output() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(BOB, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 1);
            assert!(init.contains("@bob_tilde_setup"), "{}", init);
            // the four signal vectors of the dsp call: three inputs, then the output
            assert!(
                init.contains("[4 x ptr]") && init.contains("i32 4"),
                "{}",
                init
            );
            let performs = function(&ir, "pdlang_process")
                .lines()
                .filter(|l| l.contains("@pdlang_ext_perform("))
                .count();
            assert_eq!(performs, 1);
        }
    }

    #[test]
    fn a_float_into_an_inlet_of_a_lowered_external_is_a_constant_signal() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let mut p = pdparse::parse_patch(BOB).expect("parses");
            p.compat = mode;
            let q = ext_unit_inlets(&p).expect("accepted");
            let vars: Vec<&Node> = q.nodes.iter().filter(|n| n.name == "sig~").collect();
            assert_eq!(vars.len(), 2);
            for (var, (msg, inlet)) in vars.iter().zip([(1, 1), (2, 2)]) {
                let into = |dst: usize, i: usize| {
                    q.edges
                        .iter()
                        .filter(|e| {
                            e.dst_node == NodeId::new(dst) && e.dst_inlet == InletIdx::new(i)
                        })
                        .map(|e| e.src_node)
                        .collect::<Vec<_>>()
                };
                assert_eq!(into(3, inlet), vec![var.index]);
                assert_eq!(into(var.index.index(), 0), vec![NodeId::new(msg)]);
            }
            // the signal into inlet 0 stays as it is
            assert!(q.edges.iter().any(|e| (e.src_node, e.dst_node, e.dst_inlet)
                == (NodeId::new(0), NodeId::new(3), InletIdx::new(0))));
        }
        let mut hv = pdparse::parse_patch(BOB).expect("parses");
        hv.compat = CompatMode::Hvcc;
        assert_eq!(ext_unit_inlets(&hv).expect("unchanged").nodes.len(), 5);
    }

    /// noise~ and `<msg>` (sent by a `loadbang`) into inlet 0 of `<class>`, into `dac~`.
    fn msg_into(class: &str, msg: &str) -> String {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 noise~;\n{};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 1 0;\n",
            msg, class
        )
    }

    #[test]
    fn a_method_message_into_the_main_inlet_of_a_unit_is_a_call_or_pds_no_method_post() {
        let sat = method_of("bob~", "saturation");
        let clear = method_of("bob~", "clear");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            // a method of the class: one call of instance 0 with its float arguments, beside the unit's perform
            for (msg, call) in [
                ("#X msg 0 20 saturation 3;", (0, sat, 1)),
                ("#X msg 0 20 clear;", (0, clear, 0)),
            ] {
                let ir = module_text(&msg_into("bob~", msg), mode).expect("lowers");
                assert_eq!(ext_calls(&ir), vec![call], "{} {}", msg, mode_name(mode));
                assert_eq!(
                    function(&ir, "pdlang_process")
                        .matches("@pdlang_ext_perform(")
                        .count(),
                    1
                );
            }
            // no method for it (bob~ has no bang, lrshift~ no clear): no call, Pd's post
            for (class, msg, post) in [
                ("bob~", "#X msg 0 20 bang;", "bob~: no method for 'bang'"),
                (
                    "lrshift~ 1",
                    "#X msg 0 20 clear;",
                    "lrshift~: no method for 'clear'",
                ),
            ] {
                let ir = module_text(&msg_into(class, msg), mode).expect("lowers");
                assert!(ext_calls(&ir).is_empty(), "{} {}", class, msg);
                let words: Vec<&str> = post.split(' ').collect();
                assert!(
                    words.iter().all(|w| ir.contains(w)),
                    "{} {}: {}",
                    class,
                    msg,
                    post
                );
            }
            // a list of floats into the main signal inlet (Pd's `obj_list` spreads it over the scalars) is refused
            let e = module_text(&msg_into("bob~", "#X msg 0 20 1 2;"), mode).expect_err("refused");
            assert!(
                e.text().contains("`bob~` (node 2)")
                    && e.text().contains(
                        "a float or a list of floats into the main signal inlet of a C external"
                    ),
                "{}",
                e
            );
        }
        // a bang from a source object, and a symbol from a trigger, into the right inlet
        for (src_obj, why) in [("loadbang", "a bang"), ("t b s", "a symbol")] {
            let src = format!(
                "#N canvas 0 0 450 300 12;\n#X obj 0 0 noise~;\n#X obj 0 20 {};\n#X obj 0 60 bob~;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 {} 2 1;\n#X connect 2 0 3 0;\n",
                src_obj,
                if why == "a bang" { 0 } else { 1 }
            );
            let e = module_text(&src, CompatMode::Pdlang).expect_err("refused");
            assert!(
                e.text().contains("into `bob~` (node 2) inlet 1") && e.text().contains(why),
                "{}",
                e
            );
        }
    }

    #[test]
    fn a_float_that_meets_a_signal_keeps_the_control_checks_refusal() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 noise~;\n#X msg 0 20 0.5;\n#X obj 0 60 bob~;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let e = module_text(src, CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.text().contains("into the signal-only object `bob~`"),
            "{}",
            e
        );
    }

    /// Loaded classes with one signal inlet and one signal outlet, and their setup symbols: one with no creation
    /// argument, one `A_GIMME`.
    const ONE_IN_ONE_OUT: [(&str, &str); 2] = [
        ("pfxdelta~", "pfxdelta_tilde_setup"),
        ("pfxwrap~", "pfxwrap_tilde_setup"),
    ];

    /// `phasor~ 100` into `<box>` into both `dac~` inlets.
    fn one_box(box_text: &str) -> String {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 {};\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
            box_text
        )
    }

    #[test]
    fn each_loaded_one_in_one_out_class_is_a_unit_in_the_pd_modes_and_none_in_hvcc_mode() {
        for (class, setup) in ONE_IN_ONE_OUT {
            let src = one_box(class);
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let p = parsed(&src, mode);
                let c = super::super::unit_class(&p, class).expect("a unit");
                assert_eq!((c.n_in, c.n_out), (1, 1), "{}", class);
                assert!(matches!(c.body, UnitBody::External), "{}", class);
                let ir = module_text(&src, mode).expect("lowers");
                let init = function(&ir, "pdlang_init_blocks");
                assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1, "{}", class);
                assert_eq!(
                    init.matches("@pdlang_ext_new_floats(").count(),
                    1,
                    "{}",
                    class
                );
                assert!(init.contains(&format!("@{}", setup)), "{}: {}", class, init);
                assert_eq!(
                    function(&ir, "pdlang_process")
                        .matches("@pdlang_ext_perform(")
                        .count(),
                    1,
                    "{}",
                    class
                );
            }
            let hv = parsed(&src, CompatMode::Hvcc);
            assert!(super::super::unit_class(&hv, class).is_none(), "{}", class);
            assert!(module_text(&src, CompatMode::Hvcc).is_err(), "{}", class);
        }
    }

    /// `phasor~ 100` into `pfxzerox~ <args>`, whose two signal outlets feed the two `dac~` inlets.
    fn zerox_patch(args: &str) -> String {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxzerox~ {};\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
            args
        )
    }

    #[test]
    fn zerox_is_a_unit_with_two_signal_outlets_in_the_pd_modes_and_none_in_hvcc_mode() {
        for args in ["", "0.5", "-2", "0", "0.5 7"] {
            let src = zerox_patch(args);
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let c = super::super::unit_class(&parsed(&src, mode), "pfxzerox~").expect("a unit");
                assert_eq!((c.n_in, c.n_out), (1, 2), "pfxzerox~ {}", args);
                assert!(matches!(c.body, UnitBody::External));
                let ir =
                    module_text(&src, mode).unwrap_or_else(|e| panic!("pfxzerox~ {}: {}", args, e));
                let init = function(&ir, "pdlang_init_blocks");
                assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1);
                assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 1);
                assert!(init.contains("@pfxzerox_tilde_setup"), "{}", init);
                assert_eq!(
                    function(&ir, "pdlang_process")
                        .matches("@pdlang_ext_perform(")
                        .count(),
                    1
                );
            }
            let hv = parsed(&src, CompatMode::Hvcc);
            assert!(super::super::unit_class(&hv, "pfxzerox~").is_none());
            assert!(module_text(&src, CompatMode::Hvcc).is_err());
        }
    }

    #[test]
    fn a_set_into_zerox_is_a_call_of_its_method() {
        // `set 2` is the `set(f)` method of the C class: a call on the run-time queue, its argument the float
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 set 2;\n#X obj 0 60 pfxzerox~;\n#X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 4 0 1 0;\n";
        fixtures();
        let set = method_of("pfxzerox~", "set");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(src, mode).expect("lowers");
            assert_eq!(ext_calls(&ir), vec![(0, set, 1)], "{}", mode_name(mode));
        }
    }

    /// The runtime's method index of `sel` in the class `name` (0..=4 the slots, `5 + i` the `i`-th table entry).
    fn method_of(name: &str, sel: &str) -> u32 {
        let c = ext_class(name).expect("has a descriptor");
        let i = c
            .methods
            .iter()
            .filter(|m| !["bang", "float", "symbol", "list", "anything"].contains(&m.as_str()))
            .position(|m| m == sel)
            .unwrap_or_else(|| panic!("{} has no method {}", name, sel));
        5 + i as u32
    }

    /// Each `pdlang_ext_call_f(..., inst, method, nargs, ...)` of a printed module: `(inst, method, nargs)`.
    fn ext_calls(ir: &str) -> Vec<(u32, u32, u32)> {
        ir.lines()
            .filter(|l| l.contains("call i32 @pdlang_ext_call_f("))
            .map(|l| {
                let ints: Vec<u32> = l
                    .split("i32 ")
                    .skip(1)
                    .filter_map(|s| s.split([',', ')']).next()?.trim().parse().ok())
                    .collect();
                (ints[0], ints[1], ints[2])
            })
            .collect()
    }

    fn mode_name(mode: CompatMode) -> &'static str {
        if mode == CompatMode::Libpd {
            "libpd"
        } else {
            "pdlang"
        }
    }

    /// Loaded classes with signal lets only (but the converter's control outlet) and creation arguments that seed an
    /// inlet: the class, its setup symbol, its signal inlets and outlets, and a box of arguments the class takes.
    /// `pfxcres~` has four signal inlets and `pfxcsvf~` four signal outlets (only outlet 0 is wired here).
    const AUDIO_BATCH: [(&str, &str, usize, usize, &str); 7] = [
        ("pfxclip~", "pfxclip_tilde_setup", 3, 1, "-1 1"),
        ("pfxudeg~", "pfxudeg_tilde_setup", 3, 1, "0.5 8"),
        ("pfxdown~", "pfxdown_tilde_setup", 2, 1, "4"),
        ("pfxcres~", "pfxcres_tilde_setup", 4, 1, "1 100 0.5"),
        ("pfxcsvf~", "pfxcsvf_tilde_setup", 3, 4, "100 0.5"),
        // the classes whose main inlet has a float method: their signal path only (`pfxms~` has a control outlet
        // besides the one signal outlet and takes no argument: it drops an extra atom)
        ("pfxdrive~", "pfxdrive_tilde_setup", 2, 1, "3"),
        ("pfxms~", "pfxms_tilde_setup", 1, 1, "1"),
    ];

    #[test]
    fn each_audio_batch_class_is_a_unit_of_its_shape_in_the_pd_modes_and_none_in_hvcc_mode() {
        for (class, setup, n_in, n_out, args) in AUDIO_BATCH {
            for box_text in [class.to_string(), format!("{} {}", class, args)] {
                let src = one_box(&box_text);
                for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                    let c = super::super::unit_class(&parsed(&src, mode), class).expect("a unit");
                    assert_eq!((c.n_in, c.n_out), (n_in, n_out), "{}", box_text);
                    assert!(matches!(c.body, UnitBody::External), "{}", box_text);
                    let ir =
                        module_text(&src, mode).unwrap_or_else(|e| panic!("{}: {}", box_text, e));
                    let init = function(&ir, "pdlang_init_blocks");
                    assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1);
                    assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 1);
                    assert!(init.contains(&format!("@{}", setup)), "{}", init);
                    assert_eq!(
                        function(&ir, "pdlang_process")
                            .matches("@pdlang_ext_perform(")
                            .count(),
                        1,
                        "{}",
                        box_text
                    );
                }
                let hv = parsed(&src, CompatMode::Hvcc);
                assert!(super::super::unit_class(&hv, class).is_none(), "{}", class);
                assert!(module_text(&src, CompatMode::Hvcc).is_err(), "{}", box_text);
            }
        }
    }

    #[test]
    fn an_audio_batch_creation_argument_is_the_constant_signal_of_its_inlet() {
        let near = |got: Vec<(usize, f64)>, want: Vec<(usize, f64)>| {
            assert_eq!(got.len(), want.len(), "{:?} vs {:?}", got, want);
            for (g, w) in got.iter().zip(&want) {
                assert!(
                    g.0 == w.0 && (g.1 - w.1).abs() < 1e-6,
                    "{:?} vs {:?}",
                    got,
                    want
                );
            }
        };
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let consts = |b: &str| {
                let q = ext_unit_inlets(&parsed(&one_box(b), mode)).expect("accepted");
                consts_into(&q, 1)
            };
            // the arguments land in the inlets after the main one, in order
            near(consts("pfxclip~ -1 1"), vec![(1, -1.0), (2, 1.0)]);
            near(consts("pfxudeg~ 0.5 8"), vec![(1, 0.5), (2, 8.0)]);
            near(consts("pfxdown~ 4"), vec![(1, 4.0)]);
            near(
                consts("pfxcres~ 1 100 0.5"),
                vec![(1, 1.0), (2, 100.0), (3, 0.5)],
            );
            near(consts("pfxcsvf~ 100 0.5"), vec![(1, 100.0), (2, 0.5)]);
            // `pfxdrive~`'s drive is the constructor's float, a 0 is nothing added; `pfxms~` has no scalar
            near(consts("pfxdrive~ 3"), vec![(1, 3.0)]);
            near(consts("pfxdrive~ -0.5"), vec![(1, -0.5)]);
            near(consts("pfxdrive~"), vec![]);
            near(consts("pfxms~"), vec![]);
            // the classes' own defaults (a factor of 1, a resolution of 24); a 0 is nothing added
            near(consts("pfxdown~"), vec![(1, 1.0)]);
            near(consts("pfxudeg~"), vec![(1, 1.0), (2, 24.0)]);
            near(consts("pfxclip~"), vec![]);
            near(consts("pfxcres~"), vec![(3, 0.01)]);
            near(consts("pfxcsvf~"), vec![(2, 0.01)]);
            // the constructor's own lower bound is kept: no factor below 1
            near(consts("pfxdown~ -3"), vec![(1, 1.0)]);
        }
    }

    /// A message no method of the class answers (these classes have only `signal` and `dsp`) calls nothing: the queue
    /// posts Pd's `<class>: no method for '<selector>'` line.
    #[test]
    fn a_message_an_audio_batch_class_has_no_method_for_is_pds_post() {
        fixtures();
        for (class, msg) in [
            ("pfxclip~", "clear"),
            ("pfxclip~", "hz"),
            ("pfxudeg~", "reset"),
            ("pfxdown~", "nearest 1"),
            ("pfxdown~", "lo 0.5"),
        ] {
            let src = format!(
                "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 {};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 4 0 1 0;\n",
                msg, class
            );
            let sel = msg.split(' ').next().unwrap();
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ir =
                    module_text(&src, mode).unwrap_or_else(|e| panic!("{} {}: {}", class, msg, e));
                assert!(ext_calls(&ir).is_empty(), "{} {}", class, msg);
                assert!(
                    ir.contains(&format!("{}:", class)) && ir.contains(&format!("'{}'", sel)),
                    "{} {}",
                    class,
                    msg
                );
            }
        }
    }

    /// The classes of [`UNITS`] with a float method on the main inlet.
    const FLOAT_METHOD: [&str; 2] = ["pfxdrive~", "pfxms~"];

    #[test]
    fn the_unit_classes_with_a_float_method_are_exactly_those_whose_main_inlet_is_refused_a_message(
    ) {
        fixtures();
        let found: Vec<&str> = UNITS
            .into_iter()
            .filter(|n| {
                ext_class(n)
                    .expect("has a descriptor")
                    .methods
                    .iter()
                    .any(|m| m == "float")
            })
            .collect();
        let mut want = FLOAT_METHOD.to_vec();
        want.sort_by_key(|n| UNITS.iter().position(|l| l == n));
        assert_eq!(found, want);
    }

    /// Any non-signal edge into inlet 0 of a float-method class is refused naming the class: a float from a message box
    /// or a receive (which would be a call of the float method, not a constant signal), a bang from a `loadbang` or a
    /// trigger, a message that is not a float.
    #[test]
    fn a_message_into_the_main_inlet_of_a_float_method_class_is_refused_naming_the_class() {
        let sources = [
            "#X msg 0 20 0.5",
            "#X msg 0 20 bang",
            "#X msg 0 20 clear",
            "#X obj 0 20 r x",
            "#X obj 0 20 loadbang",
            "#X obj 0 20 t b",
            "#X obj 0 20 t f",
            "#X floatatom 0 20 5 0 0 0 - - -",
        ];
        for class in FLOAT_METHOD {
            for source in sources {
                let src = format!(
                    "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n{};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
                    source, class
                );
                for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                    let e = module_text(&src, mode).expect_err("refused");
                    assert!(
                        e.text()
                            .contains(&format!("into `{}` (node 2) inlet 0", class))
                            && e.text().contains("has a float method")
                            && e.text()
                                .contains("float method of a C external is not lowered yet"),
                        "{} from `{}`: {}",
                        class,
                        source,
                        e
                    );
                }
            }
            // the message alone, nothing else reaching the inlet
            let alone = format!(
                "#N canvas 0 0 450 300 12;\n#X msg 0 20 0.5;\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                class
            );
            let e = module_text(&alone, CompatMode::Pdlang).expect_err("refused");
            assert!(
                e.text()
                    .contains(&format!("into `{}` (node 1) inlet 0", class)),
                "{}: {}",
                class,
                e
            );
            // hvcc mode has no externals: its own refusal, not this one
            let e = module_text(&alone, CompatMode::Hvcc).expect_err("refused");
            assert!(!e.text().contains("float method"), "{}", e);
        }
    }

    /// A float into `pfxdrive~`'s second inlet is the constant signal of its drive, as for every lowered class: only the
    /// main inlet's float is the method.
    #[test]
    fn a_float_into_the_drive_inlet_of_a_float_method_class_is_a_constant_signal() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 2.5;\n#X obj 0 60 pfxdrive~ 3;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = ext_unit_inlets(&parsed(src, mode)).expect("accepted");
            let vars: Vec<&Node> = q.nodes.iter().filter(|n| n.name == "sig~").collect();
            assert_eq!(vars.len(), 1);
            assert_eq!(vars[0].args, vec![Arg::Num(3.0)]);
            module_text(src, mode).expect("lowers");
        }
    }

    /// The control outlet of `pfxms~` sends only from its float method: an edge out of it is refused naming the class
    /// (it would otherwise read a signal outlet that is not the class's), and the signal outlet is connected as for any
    /// unit.
    #[test]
    fn an_edge_out_of_the_control_outlet_of_a_converter_is_refused_naming_the_class() {
        for class in ["pfxms~"] {
            let with = |outlet: OutletIdx, dst: &str| {
                format!(
                    "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 {};\n#X obj 0 60 *~ 0.001;\n#X obj 0 90 dac~;\n#X obj 90 60 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 1 {} 4 0;\n",
                    class, dst, outlet
                )
            };
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                module_text(&with(OutletIdx::new(0), "+~"), mode)
                    .unwrap_or_else(|e| panic!("{}: {}", class, e));
                let e =
                    module_text(&with(OutletIdx::new(1), "print x"), mode).expect_err("refused");
                assert!(
                    e.text()
                        .contains(&format!("outlet 1 of `{}` (node 1)", class))
                        && e.text().contains(&format!("float method of `{}`", class))
                        && e.text().contains("not lowered yet"),
                    "{}: {}",
                    class,
                    e
                );
            }
        }
    }

    #[test]
    fn two_loaded_classes_in_one_patch_are_two_instances_with_two_setups() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxdelta~;\n#X obj 0 60 pfxwrap~;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(src, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 2);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 2);
            assert!(
                init.contains("@pfxdelta_tilde_setup") && init.contains("@pfxwrap_tilde_setup")
            );
        }
    }

    #[test]
    fn a_creation_argument_a_class_ignores_is_accepted_and_a_symbol_is_lowered_as_an_atom() {
        // `pfxwrap~` is A_GIMME and `pfxdelta~` takes no argument (Pd drops the extra atoms)
        for box_text in ["pfxwrap~ 5", "pfxwrap~ 5 6", "pfxdelta~ 1", "pfxdelta~ 2 3"] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ir = module_text(&one_box(box_text), mode)
                    .unwrap_or_else(|e| panic!("`{}` is refused: {}", box_text, e));
                assert!(!ir.contains("pdlang_ext_new_atoms"), "{}", box_text);
            }
        }
        // a symbol among the atoms: `pdlang_ext_new_atoms`, each atom's float (0 for the symbol) and its text (null
        // for a float), in the box's order
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(&one_box("pfxwrap~ -foo 2.5 1001-x"), mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(
                init.matches("@pdlang_ext_new_atoms(").count(),
                1,
                "{}",
                init
            );
            assert!(!init.contains("@pdlang_ext_new_floats("), "{}", init);
            assert!(
                ir.contains("declare i32 @pdlang_ext_new_atoms(ptr, ptr, i32, ptr, ptr, ptr, ptr)"),
                "{}",
                ir
            );
            assert!(
                ir.contains("c\"-foo\\00\"") && ir.contains("c\"1001-x\\00\""),
                "{}",
                ir
            );
            let stores: Vec<&str> = init
                .lines()
                .filter(|l| l.contains("store ") && (l.contains("double ") || l.contains("ptr ")))
                .collect();
            let floats: Vec<&str> = stores
                .iter()
                .copied()
                .filter(|l| l.contains("store double"))
                .collect();
            assert_eq!(floats.len(), 3, "{}", init);
            assert!(
                floats[0].contains("double 0.0")
                    && floats[1].contains("double 2.5")
                    && floats[2].contains("double 0.0")
            );
            let syms: Vec<&str> = stores
                .iter()
                .copied()
                .filter(|l| l.contains("ext0.sym") || l.contains("store ptr null"))
                .collect();
            assert_eq!(syms.len(), 3, "{}", init);
            assert!(
                syms[0].contains("ext0.sym0")
                    && syms[1].contains("null")
                    && syms[2].contains("ext0.sym2")
            );
            assert!(
                init.contains("i32 3, ptr %ext0.args, ptr %ext0.syms"),
                "{}",
                init
            );
        }
    }

    /// A bang, `set 1`, a float or a list of floats into a class with no method for it (`delta~` and `phasewrap~` have
    /// only `signal` and `dsp`), beside a signal connection, is Pd's no-method post: the main inlet has no scalar, and a
    /// list reaches `pd_float` of its first atom (`obj_list`).
    #[test]
    fn a_message_into_a_signal_only_unit_beside_a_signal_is_a_no_method_post() {
        fixtures();
        for class in ["pfxdelta~", "pfxwrap~"] {
            let src = |msg: &str| {
                format!(
                    "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n{};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 1 0;\n",
                    msg, class
                )
            };
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                for (msg, sel) in [
                    ("#X msg 0 20 bang;", "'bang'"),
                    ("#X msg 0 20 set 1;", "'set'"),
                    ("#X msg 0 20 0.5;", "'float'"),
                    ("#X msg 0 20 1 2;", "'float'"),
                ] {
                    let ir = module_text(&src(msg), mode).expect("lowers");
                    assert!(ext_calls(&ir).is_empty(), "{} {}", class, msg);
                    assert!(
                        ir.contains(&format!("{}:", class)) && ir.contains(sel),
                        "{} {}",
                        class,
                        msg
                    );
                }
            }
        }
    }

    #[test]
    fn a_loaded_unit_inside_a_sub_patch_is_built_with_the_same_calls() {
        let src = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 sub 0;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxdelta~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X restore 0 30 pd sub;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(src, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 1);
            assert!(init.contains("@pfxdelta_tilde_setup"), "{}", init);
            assert_eq!(
                function(&ir, "pdlang_process")
                    .matches("@pdlang_ext_perform(")
                    .count(),
                1
            );
        }
    }

    /// `[loadbang] -> [0.5( -> [<class>] -> [dac~]`, and the same from a number box and from an `[f]`.
    fn float_sources_into(class: &str) -> Vec<String> {
        ["msg 0 20 0.5", "floatatom 0 20 5 0 0 0 - - - 0", "obj 0 20 f 0.5"]
            .iter()
            .map(|src| {
                format!(
                    "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X {};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
                    src, class
                )
            })
            .collect()
    }

    /// A float into a main signal inlet declared by a `signal` method (no `CLASS_MAINSIGNALIN`, no float method) is no
    /// constant signal: its edge stays into the box, a call the queue answers with Pd's `no method for 'float'` post,
    /// and the module builds, whatever sends the float. (The mixed `pfxavg~`, whose outlet is a message, is the queue's
    /// `ext_q_tests.rs` case.)
    #[test]
    fn a_float_into_a_signal_method_main_inlet_stays_a_call_edge() {
        for class in ["pfxdelta~", "pfxwrap~"] {
            for src in float_sources_into(class) {
                for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                    let q = ext_unit_inlets(&parsed(&src, mode)).expect("accepted");
                    assert!(
                        !q.nodes.iter().any(|n| n.name == "sig~"),
                        "{}: {}",
                        class,
                        src
                    );
                    assert!(
                        q.edges.iter().any(|e| (e.src_node, e.dst_node, e.dst_inlet)
                            == (NodeId::new(1), NodeId::new(2), InletIdx::new(0))),
                        "{}: {}",
                        class,
                        src
                    );
                    module_text(&src, mode).unwrap_or_else(|e| panic!("{}: {}: {}", class, src, e));
                }
            }
        }
    }

    /// A main signal inlet made by `CLASS_MAINSIGNALIN` (`pfxmax~`: no `signal` method) keeps a float as its constant
    /// signal: a message box's float is a `sig~` into inlet 0, its edge gone from the box.
    #[test]
    fn a_float_into_a_mainsignalin_main_inlet_is_its_constant_signal() {
        let src = &float_sources_into("pfxmax~")[0];
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = ext_unit_inlets(&parsed(src, mode)).expect("accepted");
            assert_eq!(consts_into(&q, 2), vec![(0, 0.0)], "{:?}", mode);
            assert!(
                !q.edges
                    .iter()
                    .any(|e| (e.src_node, e.dst_node) == (NodeId::new(1), NodeId::new(2))),
                "{:?}",
                mode
            );
            module_text(src, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        }
    }

    /// The classes whose constructor gives a signal inlet a scalar from a creation argument: the class, its setup
    /// symbol and its number of signal inlets.
    const SCALAR_CLASSES: [(&str, &str, usize); 4] = [
        ("pfxmax~", "pfxmax_tilde_setup", 2),
        ("pfxdown~", "pfxdown_tilde_setup", 2),
        ("pfxclip~", "pfxclip_tilde_setup", 3),
        ("pfxudeg~", "pfxudeg_tilde_setup", 3),
    ];

    /// A signal-inlet class box, parsed in `mode`.
    fn parsed(src: &str, mode: CompatMode) -> Patch {
        fixtures();
        let mut p = pdparse::parse_patch(src).expect("parses");
        p.compat = mode;
        p
    }

    /// The `sig~` boxes of `q` and, for each, the unit inlet it feeds (the unit is node 1 of `one_box`).
    fn consts_into(q: &Patch, unit: usize) -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        for n in q.nodes.iter().filter(|n| n.name == "sig~") {
            for e in q
                .edges
                .iter()
                .filter(|e| e.src_node == n.index && e.dst_node == NodeId::new(unit))
            {
                let Some(Arg::Num(v)) = n.args.first() else {
                    panic!("sig~ without a number");
                };
                out.push((e.dst_inlet.index(), *v));
            }
        }
        out.sort_by_key(|(i, _)| *i);
        out
    }

    #[test]
    fn each_scalar_class_is_a_unit_with_its_inlets_and_none_in_hvcc_mode() {
        for (class, setup, n_in) in SCALAR_CLASSES {
            let src = one_box(&format!("{} 2", class));
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let c = super::super::unit_class(&parsed(&src, mode), class).expect("a unit");
                assert_eq!((c.n_in, c.n_out), (n_in, 1), "{}", class);
                assert!(matches!(c.body, UnitBody::External), "{}", class);
                let ir = module_text(&src, mode).unwrap_or_else(|e| panic!("{}: {}", class, e));
                let init = function(&ir, "pdlang_init_blocks");
                assert_eq!(
                    init.matches("@pdlang_ext_new_floats(").count(),
                    1,
                    "{}",
                    class
                );
                assert!(init.contains(&format!("@{}", setup)), "{}: {}", class, init);
            }
            let hv = parsed(&src, CompatMode::Hvcc);
            assert!(super::super::unit_class(&hv, class).is_none(), "{}", class);
            assert!(module_text(&src, CompatMode::Hvcc).is_err(), "{}", class);
        }
    }

    #[test]
    fn a_creation_argument_is_the_constant_signal_of_an_unconnected_inlet() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            // `pfxmax~ 5`: the second inlet reads 5, as Pd's unconnected signal inlet reads its scalar
            let q = ext_unit_inlets(&parsed(&one_box("pfxmax~ 5"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 5.0)]);
            // no argument is 0, the inlet's own zero signal: nothing is added
            let q = ext_unit_inlets(&parsed(&one_box("pfxmax~"), mode)).expect("accepted");
            assert!(consts_into(&q, 1).is_empty() && q.nodes.len() == 3);
            let q = ext_unit_inlets(&parsed(&one_box("pfxmax~ 0"), mode)).expect("accepted");
            assert!(consts_into(&q, 1).is_empty());
            // an argument the class takes only once: the rest are dropped
            let q = ext_unit_inlets(&parsed(&one_box("pfxmax~ 2 7"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 2.0)]);
            // each inlet takes its own argument; an absent one is the class's default
            let q = ext_unit_inlets(&parsed(&one_box("pfxclip~ -1 1"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, -1.0), (2, 1.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("pfxclip~ -1"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, -1.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("pfxudeg~"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 1.0), (2, 24.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("pfxudeg~ 0.5"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 0.5), (2, 24.0)]);
            // the constructor's own clamp is kept: `pfxdown~` never holds a factor below 1
            let q = ext_unit_inlets(&parsed(&one_box("pfxdown~ 0.25"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 1.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("pfxdown~ 4"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 4.0)]);
        }
        let hv = parsed(&one_box("pfxmax~ 5"), CompatMode::Hvcc);
        assert_eq!(ext_unit_inlets(&hv).expect("unchanged").nodes.len(), 3);
    }

    #[test]
    fn a_connection_overrides_the_creation_argument() {
        // a signal into the inlet: the scalar is ignored, nothing is added
        let signal = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 20 phasor~ 3;\n#X obj 0 60 pfxmax~ 5;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        // a float message into the inlet: the message-driven `sig~` starts at the argument
        let float = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 0.5;\n#X obj 0 60 pfxmax~ 5;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = ext_unit_inlets(&parsed(signal, mode)).expect("accepted");
            assert!(q.nodes.iter().all(|n| n.name != "sig~"));
            module_text(signal, mode).expect("lowers");
            let q = ext_unit_inlets(&parsed(float, mode)).expect("accepted");
            assert_eq!(consts_into(&q, 2), vec![(1, 5.0)]);
            let var = q.nodes.iter().find(|n| n.name == "sig~").unwrap();
            assert!(q.edges.iter().any(|e| (e.src_node, e.dst_node, e.dst_inlet)
                == (NodeId::new(1), var.index, InletIdx::new(0))));
            module_text(float, mode).expect("lowers");
        }
    }

    /// `pfxctor~`'s inlet 2 holds the constructor's own scalar (`2=ctor`): no `sig~` is added for it, and the box's
    /// `in_lets` mark it `k` when no signal reaches it, so the runtime fills it; a signal into it keeps `s`, a float into
    /// it is the runtime's write of its scalar, and a bang into it is refused.
    #[test]
    fn a_ctor_scalar_inlet_nothing_reaches_is_filled_by_the_runtime() {
        let in_lets = |src: &str, mode| {
            let ir = module_text(src, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
            let at = ir.find("@ext0.in = ").expect("the in_lets string");
            let line = &ir[at..at + ir[at..].find('\n').unwrap()];
            line[line.find("c\"").unwrap() + 2..line.rfind("\\00").unwrap()].to_string()
        };
        let signal = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 20 phasor~ 3;\n#X obj 0 60 pfxctor~ 2;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 2;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        let float = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 0.5;\n#X obj 0 60 pfxctor~ 2;\n#X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n#X connect 0 0 2 0;\n#X connect 1 0 2 2;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 4 0 1 0;\n";
        let bang = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 20 loadbang;\n#X obj 0 60 pfxctor~ 2;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 2;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            // inlet 1 is argument 0 as before; inlet 2 gets no `sig~`
            let q = ext_unit_inlets(&parsed(&one_box("pfxctor~ 2 0.3"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 2.0)]);
            assert_eq!(in_lets(&one_box("pfxctor~ 2 0.3"), mode), "ssk");
            assert_eq!(in_lets(&one_box("pfxctor~"), mode), "ssk");
            assert_eq!(in_lets(signal, mode), "sss");
            // a float into it is the runtime's write of the inlet's scalar (`EXT_INLET_METHOD + 2`), with no `sig~`, and
            // the inlet stays the runtime's to fill
            let q = ext_unit_inlets(&parsed(float, mode)).expect("accepted");
            assert!(consts_into(&q, 2).iter().all(|(k, _)| *k != 2));
            assert_eq!(in_lets(float, mode), "ssk");
            let write = (pdlang_control::control::EXT_INLET_METHOD + 2).to_string();
            assert!(module_text(float, mode).expect("lowers").contains(&write));
            // a bang into it is no float: refused
            let e = module_text(bang, mode).expect_err("refused");
            assert!(
                e.text().contains(
                    "message edge from `loadbang` (node 1) into `pfxctor~` (node 2) inlet 2"
                ) && e.text().contains("a bang is not a float"),
                "{}",
                e
            );
        }
        // a class with no `ctor` entry keeps the descriptor's kinds
        assert_eq!(in_lets(&one_box("pfxclip~ 1 2"), CompatMode::Pdlang), "sss");
    }

    /// A main signal inlet nothing reaches reads its scalar, the object's `CLASS_MAINSIGNALIN` field the constructor set
    /// (zeros for `pfxctor~`'s, declared by a `signal` method): its let is `k`, the runtime's to fill. A signal into it,
    /// or a float message that is its constant signal, keeps `s`.
    #[test]
    fn a_main_signal_inlet_nothing_reaches_is_filled_by_the_runtime() {
        let in_lets = |src: &str, mode| {
            let ir = module_text(src, mode).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
            let at = ir.find("@ext0.in = ").expect("the in_lets string");
            let line = &ir[at..at + ir[at..].find('\n').unwrap()];
            line[line.find("c\"").unwrap() + 2..line.rfind("\\00").unwrap()].to_string()
        };
        let alone = |b: &str| {
            format!("#N canvas 0 0 450 300 12;\n#X obj 0 30 {};\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n", b)
        };
        let float = "#N canvas 0 0 450 300 12;\n#X msg 0 0 0.5;\n#X obj 0 30 pfxmax~ 5;\n#X obj 0 60 dac~;\n#X obj 0 90 loadbang;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X connect 3 0 0 0;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert_eq!(in_lets(&alone("pfxmax~ 5"), mode), "ks");
            assert_eq!(in_lets(&alone("pfxctor~ 2"), mode), "ksk");
            assert_eq!(in_lets(&one_box("pfxmax~ 5"), mode), "ss");
            assert_eq!(in_lets(float, mode), "ss");
        }
    }

    #[test]
    fn a_creation_argument_into_the_same_class_twice_and_in_a_sub_patch_is_lowered() {
        let chain = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxmax~ 0.5;\n#X obj 0 60 pfxdown~ 2;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        let twice = chain.replace("pfxdown~ 2", "pfxmax~ 0.75");
        let sub = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 sub 0;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxmax~ 0.5;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X restore 0 30 pd sub;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(chain, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 2);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 2);
            // the same class twice: one setup, two instances, each with its own argument
            let ir = module_text(&twice, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 2);
            let q = ext_unit_inlets(&parsed(&twice, mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 0.5)]);
            assert_eq!(consts_into(&q, 2), vec![(1, 0.75)]);
            let ir = module_text(sub, mode).expect("lowers");
            assert!(function(&ir, "pdlang_init_blocks").contains("@pfxmax_tilde_setup"));
        }
    }

    #[test]
    fn a_symbol_argument_a_scalar_rule_reads_and_a_method_message_into_a_scalar_class_stay_refused()
    {
        let e = module_text(&one_box("pfxmax~ foo"), CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.text().contains("bad arguments for object `pfxmax~ foo`"),
            "{}",
            e
        );
        // a symbol where the descriptor's `inlet_scalars` reads a float (`2=arg1:24`) is refused naming the entry; one
        // past every entry it reads is lowered, the symbol an atom of the creation call
        let e = module_text(&one_box("pfxudeg~ 1 foo"), CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.text().contains(
                "`pfxudeg~` (node 1): `pfxudeg~ 1 foo` has the symbol `foo` at creation argument 1: its descriptor's \
                 `inlet_scalars` entry of inlet 2 (`arg1`) reads a creation argument at or after it as a float"
            ),
            "{}",
            e
        );
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(&one_box("pfxudeg~ 1 2 foo"), mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert!(
                init.contains("@pdlang_ext_new_atoms(")
                    && init.contains("i32 3, ptr %ext0.args, ptr %ext0.syms"),
                "{}",
                init
            );
            assert!(ir.contains("c\"foo\\00\""), "{}", ir);
        }
        let bang = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 20 loadbang;\n#X obj 0 60 pfxmax~ 5;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
        let e = module_text(bang, CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.text().contains("into `pfxmax~` (node 2) inlet 1") && e.text().contains("a bang"),
            "{}",
            e
        );
    }

    const CHOICE: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 1 0 0;\n#X obj 0 60 choice;\n#X obj 0 90 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";

    /// A control external: the init is the runtime's `start` (given the box's heap), `setup` and its `new` in that order; each
    /// call site is one `pdlang_ext_call_f` with its own outlet hook and the module's post hook; a patch with no external
    /// has none of it, and hvcc mode refuses the class.
    #[test]
    fn a_control_external_is_called_through_the_runtime_and_a_patch_without_one_is_unchanged() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(CHOICE, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            let at = |s: &str| {
                init.find(s)
                    .unwrap_or_else(|| panic!("`{}` not in pdlang_init_blocks", s))
            };
            assert!(at("@pdlang_ext_start_block(") < at("@pdlang_ext_setup("));
            assert!(at("@pdlang_ext_setup(") < at("@pdlang_ext_new_floats("));
            assert!(!init.contains("@pdlang_ext_heap("), "{}", init);
            assert_eq!(
                ret_const(&ir, "pdlang_heap_size"),
                16400,
                "heap_ctor 16 + heap_msg 16384"
            );
            assert!(!ir.contains("pdlang_ext_set_heap"), "{}", ir);
            assert_eq!(ir.matches("call i32 @pdlang_ext_call_f(").count(), 1);
            assert!(ir.contains("define internal void @pdlang_q_xo0("));
            assert!(ir.contains("define internal void @pdlang_q_xpost("));
        }
        let plain = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X obj 0 30 print out;\n#X connect 0 0 1 0;\n";
        let ir = module_text(plain, CompatMode::Pdlang).expect("lowers");
        assert!(!ir.contains("pdlang_ext_") && !ir.contains("pdlang_q_x"));
        assert!(module_text(CHOICE, CompatMode::Hvcc).is_err());
    }

    /// `choice` (a control class), `lrshift~` (a unit) and `pfxavg~` (both) in one patch: one numbering in node order,
    /// so `choice` is instance 0, `lrshift~` 1 and `pfxavg~` 2 in the init sequence, in the unit calls and in the
    /// `ExtCall`s.
    const MIXED: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 1 0 0;\n#X obj 0 60 choice;\n#X obj 0 90 phasor~ 100;\n#X obj 0 120 lrshift~ 3;\n#X obj 0 150 pfxavg~;\n#X obj 0 180 dac~;\n#X obj 0 210 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 7 0;\n#X connect 3 0 4 0;\n#X connect 4 0 6 0;\n#X connect 4 0 5 0;\n#X connect 0 0 5 0;\n#X connect 5 0 7 0;\n";

    #[test]
    fn a_signal_a_control_and_a_mixed_external_share_one_numbering() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(MIXED, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            // one start, on a heap of the control class's (the only box with one), one setup per class, three
            // instances, two `dsp` (the units)
            assert_eq!(init.matches("@pdlang_ext_start_block(").count(), 1);
            assert!(
                init.contains("ptr %ctx, ptr %heap, i64 %ext.heap_bytes)"),
                "{}",
                init
            );
            assert_eq!(ret_const(&ir, "pdlang_heap_size"), 16400);
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 3);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 3);
            // the units' `dsp` runs after the loadbang's message into `choice` (a queue plan): in `ext.dsp`,
            // which the loadbang target calls
            assert_eq!(init.matches("@pdlang_ext_dsp(").count(), 0);
            assert_eq!(
                internal_fn(&ir, "ext.dsp")
                    .matches("@pdlang_ext_dsp(")
                    .count(),
                2
            );
            assert!(internal_fn(&ir, "pdlang_q_t0").contains("call void @ext.dsp("));
            for (k, class) in ["choice", "lrshift~", "pfxavg~"].iter().enumerate() {
                assert!(
                    ir.contains(&format!(
                        "@ext{}.class = private unnamed_addr constant [{} x i8] c\"{}\\00\"",
                        k,
                        class.len() + 1,
                        class
                    )),
                    "box {} is {}",
                    k,
                    class
                );
            }
            // the units: lrshift~ (1) then pfxavg~ (2, it reads lrshift~'s output)
            let process = function(&ir, "pdlang_process");
            let performs: Vec<&str> = process
                .lines()
                .filter(|l| l.contains("@pdlang_ext_perform("))
                .collect();
            assert_eq!(performs.len(), 2, "{:?}", performs);
            assert!(performs[0].contains("i32 1") && performs[1].contains("i32 2"));
            // the calls: choice's list (instance 0, method 3, three floats) and pfxavg~'s bang (instance 2, method 0)
            let calls: Vec<&str> = ir
                .lines()
                .filter(|l| l.contains("call i32 @pdlang_ext_call_f("))
                .collect();
            assert_eq!(calls.len(), 2, "{:?}", calls);
            assert!(
                calls.iter().any(|l| l.contains("i32 0, i32 3, i32 3,")),
                "{:?}",
                calls
            );
            assert!(
                calls.iter().any(|l| l.contains("i32 2, i32 0, i32 0,")),
                "{:?}",
                calls
            );
        }
    }

    /// A unit's `dsp` runs where Pd starts DSP: after the loadbangs' messages and before a clock they set fires. In a
    /// queue plan the loadbang target's last call is `ext.dsp`, which makes the units' `pdlang_ext_dsp` calls, their
    /// vectors addressed from the ctx: a loadbang `hop 256` into `sigmund~` is called before it, a `[delay 0]`'s
    /// message after it, from the delay's own target. `pdlang_init` makes the instance and no `dsp` call.
    #[test]
    fn a_units_dsp_runs_after_the_loadbang_messages_and_before_a_delay_0s() {
        let direct = "#N canvas 0 0 400 300 12;\n#X obj 10 10 loadbang;\n#X msg 10 40 hop 256;\n#X obj 90 10 osc~ 440;\n#X obj 10 70 sigmund~;\n#X obj 10 100 print a;\n#X obj 90 100 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n";
        let delayed = "#N canvas 0 0 400 300 12;\n#X obj 10 10 loadbang;\n#X obj 10 25 delay 0;\n#X msg 10 40 hop 256;\n#X obj 90 10 osc~ 440;\n#X obj 10 70 sigmund~;\n#X obj 10 100 print a;\n#X obj 90 100 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for (src, in_t0) in [(direct, true), (delayed, false)] {
                let ir = module_text(src, mode).expect("lowers");
                let init = function(&ir, "pdlang_init_blocks");
                assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 1);
                assert!(!init.contains("@pdlang_ext_dsp(") && !init.contains("@ext.dsp("));
                let dsp = internal_fn(&ir, "ext.dsp");
                assert_eq!(
                    dsp.matches("call i32 @pdlang_ext_dsp(").count(),
                    1,
                    "{}",
                    dsp
                );
                assert!(
                    dsp.contains("ptr %ext.blk, i32 0, ptr %ext0.vecs, i32 1)"),
                    "{}",
                    dsp
                );
                let t0 = internal_fn(&ir, "pdlang_q_t0");
                let calls: Vec<&str> = t0.lines().filter(|l| l.contains(" call ")).collect();
                assert!(
                    calls
                        .last()
                        .is_some_and(|l| l.contains("call void @ext.dsp(ptr %1)")),
                    "{}",
                    t0
                );
                assert_eq!(ir.matches("call void @ext.dsp(").count(), 1);
                assert_eq!(ext_calls(t0).len(), usize::from(in_t0), "{}", t0);
                assert_eq!(ext_calls(&ir).len(), 1);
            }
        }
    }

    /// A unit with no signal outlet is instantiated and run once per tick whether or not anything reads it, in Pd's DSP
    /// order: `pfxavg~` before `lrshift~` or after it, by which `phasor~` connection was made first.
    #[test]
    fn a_sink_unit_is_called_once_per_tick_in_the_dsp_order() {
        let src = |avg_first: bool| {
            let (a, b) = if avg_first { (1, 2) } else { (2, 1) };
            format!("#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 pfxavg~;\n#X obj 0 60 lrshift~ 3;\n#X obj 0 90 dac~;\n#X connect 0 0 {} 0;\n#X connect 0 0 {} 0;\n#X connect 2 0 3 0;\n#X connect 0 0 3 1;\n", a, b)
        };
        let mut seen: Vec<Vec<usize>> = Vec::new();
        for avg_first in [true, false] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let text = src(avg_first);
                let p = parsed(&text, mode);
                // the chain order Pd's sort gives the two boxes (pfxavg~ is node 1, lrshift~ node 2; instances 0 and 1)
                let order = crate::lower::delay::pd_dsp_order(&p).expect("modelled");
                let want: Vec<usize> = order
                    .iter()
                    .filter(|n| **n == NodeId::new(1) || **n == NodeId::new(2))
                    .map(|n| (*n).index() - 1)
                    .collect();
                assert_eq!(want.len(), 2, "{:?}", order);
                let ir = module_text(&text, mode).expect("lowers");
                let process = function(&ir, "pdlang_process");
                let got: Vec<usize> = process
                    .lines()
                    .filter(|l| l.contains("@pdlang_ext_perform("))
                    .map(|l| if l.contains("i32 0") { 0 } else { 1 })
                    .collect();
                assert_eq!(got, want, "pfxavg~ first: {}, {:?}", avg_first, mode);
                seen.push(got);
            }
        }
        assert_ne!(
            seen[0], seen[2],
            "the two connection orders differ in Pd's chain"
        );
    }

    /// A patch whose only unit is a sink still builds the cut tick; with nothing wired to its outlet there is no
    /// output of the unit and no crash, and an input nothing reaches is zero.
    #[test]
    fn a_sink_unit_alone_builds_the_cut_tick() {
        let one = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 pfxavg~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
        let none = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 pfxavg~;\n#X obj 0 60 dac~;\n#X connect 0 0 2 0;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for text in [one, none] {
                let ir = module_text(text, mode).expect("lowers");
                let process = function(&ir, "pdlang_process");
                assert_eq!(process.matches("@pdlang_ext_perform(").count(), 1);
                let init = function(&ir, "pdlang_init_blocks");
                assert_eq!(init.matches("@pdlang_ext_dsp(").count(), 1);
            }
        }
    }

    /// What a message into `pfxavg~`'s inlet becomes: a bang, and a message of a type the build cannot know (a receive), is
    /// a call of the class's `bang` (one `pdlang_ext_call_f`); a float from a message box is the unit's constant signal
    /// (a `sig~`, no call); a symbol is refused naming the class.
    #[test]
    fn a_message_into_a_mixed_unit_is_a_call_a_constant_signal_or_a_refusal() {
        let src = |extra_box: &str| {
            format!("#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 pfxavg~;\n#X obj 0 60 dac~;\n#X obj 0 90 print;\n{};\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 4 0 1 0;\n", extra_box)
        };
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            for call in ["#X obj 0 120 r bangs", "#X obj 0 120 loadbang"] {
                let ir = module_text(&src(call), mode).expect("lowers");
                assert_eq!(
                    ir.matches("call i32 @pdlang_ext_call_f(").count(),
                    1,
                    "{}",
                    call
                );
            }
            let ir = module_text(&src("#X msg 0 120 0.5"), mode).expect("lowers");
            assert_eq!(ir.matches("@pdlang_ext_call_f(").count(), 0);
            // a `loadbang` sends the symbol message
            let sym = src("#X msg 0 120 symbol x;\n#X obj 0 150 loadbang;\n#X connect 5 0 4 0");
            let e = module_text(&sym, mode).expect_err("refused");
            assert!(
                e.text().contains(
                    "`pfxavg~` (node 1): a message into a C external other than a bang, a float"
                ),
                "{}",
                e
            );
        }
    }

    #[test]
    fn loaded_mixed_units_are_refused_in_hvcc_mode() {
        let hv = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 pfxavg~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
        assert!(module_text(hv, CompatMode::Hvcc).is_err());
        let hv = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 pfxpeakamp~ 10;\n#X obj 0 60 print pk;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
        assert!(module_text(hv, CompatMode::Hvcc).is_err());
    }

    const PEAK: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 pfxpeakamp~ 10;\n#X obj 0 60 print pk;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";

    /// A clock the external sets from `perform` is read after the unit's call (`pdlang_ext_clock_take`), at the tick end
    /// `A` in the runtime's time, and queued; the queue's firing of it calls `pdlang_ext_clock_fire_f`. A patch with no
    /// external clock calls none of them.
    #[test]
    fn the_clock_path_reads_the_runtime_after_perform_and_fires_it_from_the_queue() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(PEAK, mode).expect("lowers");
            let process = function(&ir, "pdlang_process");
            let at = |s: &str| {
                process
                    .find(s)
                    .unwrap_or_else(|| panic!("no {} in process", s))
            };
            let (set, perform, take) = (
                at("@pdlang_ext_set_systime("),
                at("@pdlang_ext_perform("),
                at("@pdlang_ext_clock_take("),
            );
            assert!(set < perform && perform < take, "{:?}", mode);
            assert_eq!(process.matches("@pdlang_ext_perform(").count(), 1);
            assert!(process.contains("@pdlang_q_unlink("), "{:?}", mode);
            assert!(ir.contains("@pdlang_ext_clock_fire_f("), "{:?}", mode);
            // the firing's target also sets the runtime's time first, from the dispatched node's own time
            assert!(
                ir.matches("@pdlang_ext_set_systime(").count() >= 2,
                "{:?}",
                mode
            );
        }
        // `pfxavg~` has no clock: none of it is emitted
        let avg = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 pfxavg~;\n#X obj 0 60 print a;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
        let ir = module_text(avg, CompatMode::Libpd).expect("lowers");
        for s in ["clock_take", "clock_fire_f", "set_systime"] {
            assert!(!ir.contains(s), "{}", s);
        }
    }

    /// Three `osc~` (nodes 0-2), a `pfxcsvf~` (node 3: three signal inlets, four outlets) and a `dac~` (node 4), with
    /// `wires` as `(source node, source outlet, sink node, sink inlet)`.
    fn csvf(wires: &[(usize, usize, usize, usize)]) -> String {
        let mut s = String::from(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 220;\n#X obj 0 30 osc~ 3;\n#X obj 0 60 osc~ 0.5;\n\
             #X obj 0 90 pfxcsvf~;\n#X obj 0 120 dac~;\n",
        );
        for (a, b, c, d) in wires {
            s.push_str(&format!("#X connect {} {} {} {};\n", a, b, c, d));
        }
        s
    }

    /// An output's vector is that of an input Pd frees at the unit, the last freed first, as `ugen_doit` hands them out
    /// (`out_vecs`): with each of the three inlets fed by an outlet of no other connection, `pdlang_ext_dsp` gets
    /// inlets 2, 1 and 0's vectors for outlets 0, 1 and 2, and outlet 3 one of its own. An inlet no signal reaches and
    /// one two signals reach are freed there; one fed by an outlet with another connection, or by a sub-patch's
    /// `inlet~`, is not.
    #[test]
    fn a_units_outputs_reinhabit_the_inputs_pd_frees_at_it_last_freed_first() {
        let direct = [
            (0, 0, 3, 0),
            (1, 0, 3, 1),
            (2, 0, 3, 2),
            (3, 0, 4, 0),
            (3, 3, 4, 1),
        ];
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(&csvf(&direct), mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            let vecs: Vec<&str> = init
                .lines()
                .filter_map(|l| l.trim().strip_prefix("store ptr %unit0_"))
                .map(|l| l.split(',').next().unwrap())
                .collect();
            assert_eq!(
                vecs,
                ["in0", "in1", "in2", "in2", "in1", "in0", "out3"],
                "{}",
                init
            );
            // the ctx escapes right before the perform, which may write the input vectors it shares with its outputs
            let process = function(&ir, "pdlang_process");
            let lines: Vec<&str> = process.lines().map(str::trim).collect();
            let at = lines
                .iter()
                .position(|l| l.contains("@pdlang_ext_perform("))
                .expect("a perform");
            assert!(
                lines[..at]
                    .iter()
                    .rev()
                    .take(3)
                    .any(|l| l.starts_with("store volatile ptr %ctx, ptr %ext.ctx_esc")),
                "{}",
                process
            );
        }
        let shape = |wires: &[(usize, usize, usize, usize)], let_in: Option<usize>| {
            fixtures();
            let mut p = pdparse::parse_patch(&csvf(wires)).expect("parses");
            p.compat = CompatMode::Libpd;
            if let Some(n) = let_in {
                p.nodes[n].name = pdlang_front::pdparse::SIG_LET_IN.to_string();
            }
            out_vecs(&p, NodeId::new(3), 3, 2)
        };
        assert_eq!(shape(&direct, None), [Some(2), Some(1)]);
        // node 1 also feeds the `dac~`: Pd frees it at its last consumer, which is not modelled
        let fanout = [(0, 0, 3, 0), (1, 0, 3, 1), (1, 0, 4, 0), (2, 0, 3, 2)];
        assert_eq!(shape(&fanout, None), [Some(2), Some(0)]);
        // inlet 0 unconnected, inlet 1 the sum of two signals, inlet 2 from an outlet with another connection
        let mixed = [(0, 0, 3, 1), (1, 0, 3, 1), (2, 0, 3, 2), (2, 0, 4, 0)];
        assert_eq!(shape(&mixed, None), [Some(1), Some(0)]);
        // a sub-patch's `inlet~` gives a borrowed signal
        assert_eq!(shape(&direct, Some(1)), [Some(2), Some(0)]);
        // inlets 1 and 2 not freed: outlet 1 gets a vector of its own
        let one = [
            (0, 0, 3, 0),
            (1, 0, 3, 1),
            (1, 0, 4, 0),
            (2, 0, 3, 2),
            (2, 0, 4, 1),
        ];
        assert_eq!(shape(&one, None), [Some(0), None]);
    }

    /// Classes with the `msgheap` rules of ELSE's growing classes, registered from a directory of their own (once per
    /// process): `pfxgpeak~` is `pfxzerox~` whose `set` takes `mov.avg~`'s `size` rule and its 864-byte constructor,
    /// `pfxglist` is `pfxmaximum` with `limit`'s `list` rule and heaps (528 and 1024).
    fn heap_fixtures() {
        static DONE: std::sync::Once = std::sync::Once::new();
        DONE.call_once(|| {
            let set = |text: &str, key: &str, line: &str| -> String {
                text.lines()
                    .map(|l| {
                        if l.split_whitespace().next() == Some(key) {
                            format!("{}\n", line)
                        } else {
                            format!("{}\n", l)
                        }
                    })
                    .collect()
            };
            let read =
                |c: &str| std::fs::read_to_string(format!("{}/{}.desc", FIXTURES, c)).unwrap();
            let d =
                std::env::temp_dir().join(format!("pdlang_unit_ext_heap_{}", std::process::id()));
            std::fs::create_dir_all(&d).expect("temp dir");
            let mut t = set(&read("pfxzerox~"), "class", "class              pfxgpeak~");
            t = set(&t, "setup", "setup              pfxgpeak_tilde_setup");
            t = set(&t, "heap_ctor", "heap_ctor          const 864");
            t.push_str("msgheap            set arg0 * 8 + 64 peak\n");
            std::fs::write(d.join("pfxgpeak~.desc"), t).expect("write");
            let mut t = set(&read("pfxmaximum"), "class", "class              pfxglist");
            t = set(&t, "setup", "setup              pfxglist_setup");
            t = set(&t, "heap_ctor", "heap_ctor          const 528");
            t = set(&t, "heap_msg", "heap_msg           1024");
            t.push_str("msgheap            list count * 16 + 16 peak\n");
            std::fs::write(d.join("pfxglist.desc"), t).expect("write");
            ExtClass::load_ext_path(
                &[d.to_string_lossy().to_string()],
                &["pfxgpeak~", "pfxglist"],
            )
            .expect("loads");
        });
    }

    /// The heap `pdlang_init` gives the start (`pdlang_heap_size()`) and the externals block's heap count (the first of
    /// the counts `pdlang_init` starts the runtime with) are the boxes' minimum sized for their constant messages; beside
    /// a second box, a box a `peak` message grows also counts its constructor's blocks again.
    #[test]
    fn a_box_heap_grown_by_its_constant_messages_is_the_starts_heap_and_the_heap_count() {
        heap_fixtures();
        let unit = |msg: &str| {
            format!(
                "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 {};\n#X obj 0 60 pfxgpeak~;\n\
                 #X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 4 0 1 0;\n",
                msg
            )
        };
        let list = format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 20 {};\n#X obj 0 60 pfxglist;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            vec!["1"; 40].join(" ")
        );
        // a second `pfxgpeak~` beside the first, on the same phasor, given no message
        let two = |msg: &str| {
            format!(
                "{}#X obj 100 60 pfxgpeak~;\n#X connect 0 0 5 0;\n#X connect 5 0 3 0;\n",
                unit(msg)
            )
        };
        for (src, bytes) in [
            // `set 50` needs 464 bytes: the constructor's 864 hold it
            (unit("set 50"), 864),
            // `set 101`: 872 bytes, 880 in the heap's 16-byte unit
            (unit("set 101"), 880),
            (unit("set 400"), 3264),
            // 40 atoms: 656 bytes past `limit`'s 528 and its 1024 of `heap_msg`
            (list, 1680),
            // two boxes: 3,264 + 864, and the grown box's 864 of constructor blocks
            (two("set 400"), 3264 + 864 + 864),
            (two("set 50"), 864 + 864),
        ] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let ir = module_text(&src, mode).expect("lowers");
                assert_eq!(ret_const(&ir, "pdlang_heap_size"), bytes, "{}", ir);
                let call = format!("ptr %heap_at, i32 {})", bytes);
                let init = function(&ir, "pdlang_init");
                assert!(init.contains(&call), "{}\n{}", call, init);
                assert!(!ir.contains("@pdlang_ext_heap("), "{}", ir);
                let table = bytes;
                let counts = ir
                    .lines()
                    .find(|l| l.starts_with("@ext.counts = "))
                    .unwrap_or_else(|| panic!("no ext.counts: {}", ir));
                assert!(
                    counts.contains(&format!("[11 x i32] [i32 {}, ", table)),
                    "{}",
                    counts
                );
            }
        }
    }

    /// Each box of a class that can allocate when a message arrives (a `msgheap` rule, or `choice`'s `heap_msg`) raises
    /// one `ext-message-heap` warning at its node, naming its `box_heaps` entry; a box of a class with neither
    /// (`lrshift~`) raises none. Outside a `collect` (the `render-emit-*` commands) each is printed once per compile.
    #[test]
    fn a_box_that_allocates_at_message_time_warns_once_with_its_share_of_the_heap() {
        use pdlang_control::control::warn;
        heap_fixtures();
        let peak = |msg: &str| {
            format!(
                "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 {};\n#X obj 0 60 pfxgpeak~;\n\
                 #X obj 0 90 dac~;\n#X obj 0 120 loadbang;\n#X obj 100 60 pfxgpeak~;\n#X connect 0 0 2 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 4 0 1 0;\n\
                 #X connect 0 0 5 0;\n#X connect 5 0 3 0;\n",
                msg
            )
        };
        let text = |class: &str, node: usize, bytes: u64| {
            format!(
                "`{}` (node {}) allocates when a message arrives: pdlang_heap_size() counts {} bytes for it (its \
                 constructor, the constant messages the patch sends it and its descriptor's cap); a message past \
                 what the host's heap holds is dropped and undone",
                class, node, bytes
            )
        };
        let cases: [(String, Vec<(usize, String)>); 3] = [
            // the grown box's 3,264 B and the other's constructor alone
            (
                peak("set 400"),
                vec![
                    (2, text("pfxgpeak~", 2, 3264)),
                    (5, text("pfxgpeak~", 5, 864)),
                ],
            ),
            // `choice`: no `msgheap` rule, a `heap_msg` of 16,384 B
            (CHOICE.to_string(), vec![(2, text("choice", 2, 16400))]),
            (CHAIN.to_string(), vec![]),
        ];
        for (src, want) in cases {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let (ir, got) = warn::collect(|| module_text(&src, mode));
                ir.expect("lowers");
                let got: Vec<(usize, String)> = got
                    .iter()
                    .filter(|w| w.name == warn::EXT_MESSAGE_HEAP)
                    .map(|w| (w.node.expect("a node").index(), w.text.clone()))
                    .collect();
                assert_eq!(got, want);
                let (ir, lines) = warn::printed(|| module_text(&src, mode));
                ir.expect("lowers");
                let lines: Vec<&String> = lines
                    .iter()
                    .filter(|l| l.contains(" allocates when a message arrives: "))
                    .collect();
                let want_lines: Vec<String> = want
                    .iter()
                    .map(|(_, t)| format!("pdlang: warning: {}", t))
                    .collect();
                assert_eq!(lines, want_lines.iter().collect::<Vec<_>>());
            }
        }
    }

    /// A class whose perform routine sends out of its float outlet, written to a temporary directory and loaded once.
    fn perform_sender() {
        static DONE: std::sync::Once = std::sync::Once::new();
        DONE.call_once(|| {
            fixtures();
            let d = std::env::temp_dir().join(format!("pdlang_unit_pf_{}", std::process::id()));
            std::fs::create_dir_all(&d).expect("temp dir");
            let text = "class              pfuenv~\nsetup              pfuenv_tilde_setup\n\
                 library            else ea4610c  Source/Audio/adsr~.c  sha256 0  licence WTFPL\n\
                 pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             s s\n\
                 outlets            s c:float\nmethods            bang float signal dsp(!) gate(f)\nsize               280\n\
                 heap_ctor          const 0\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
                 emits_from_perform yes\nvariadic           none\n";
            std::fs::write(d.join("pfuenv~.desc"), text).expect("write");
            ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfuenv~"]).expect("loads");
        });
    }

    /// `[osc~] -> [pfuenv~] -> [dac~]`, a float message into its main inlet, its float outlet into a print.
    const PF: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X msg 0 20 1;\n#X obj 0 40 pfuenv~;\n#X obj 0 60 print st;\n#X obj 0 80 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 2 0 4 0;\n";

    /// The process runs a perform-sending unit through its perform target, whose body performs it with the outlet
    /// hook; a plain perform call of it is not made. A float into its main inlet is a call, not a constant signal.
    #[test]
    fn a_unit_that_sends_from_perform_is_performed_by_its_target_with_the_outlet_hook() {
        perform_sender();
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(PF, mode).expect("lowers");
            let process = function(&ir, "pdlang_process");
            assert!(!process.contains("@pdlang_ext_perform("), "{}", process);
            assert_eq!(
                process.matches("call void @pdlang_q_t").count(),
                1,
                "{}",
                process
            );
            assert_eq!(
                ir.matches("call void @pdlang_ext_perform_f(").count(),
                1,
                "{}",
                ir
            );
            let mut p = pdparse::parse_patch(PF).expect("parses");
            p.compat = mode;
            let msg = p
                .edges
                .iter()
                .find(|e| e.src_node == NodeId::new(1))
                .expect("the message edge");
            assert!(is_call_edge(&p, msg), "{:?}", mode);
            let q = ext_unit_inlets(&p).expect("accepted");
            assert!(q.nodes.iter().all(|n| n.name != "sig~"), "{:?}", mode);
        }
    }
}
