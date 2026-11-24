//! C externals as block units (docs/DESIGN-externals.md sections 2.4 and 2.5): the signal seam.
//!
//! A class whose descriptor has a signal let ([`lowered_class`]; `externals/descriptors/<class>.desc` or one loaded
//! from `--ext-path`, read through `pdlang_control::control::ext_class`) is a unit like `fft~`: the cut, the levels,
//! the taps and the signal-loop check
//! are `unit.rs`'s. Its body is not emitted IR but the external's own `perform` routine, run by the shim
//! (`externals/shim/pdshim.c`) over the unit's `unit<K>_in<E>` / `unit<K>_out<P>` vectors. The module only calls the
//! shim's host entries and the external's `setup` function, none of them defined in it: the host links
//! `pdshim.c` and the external's C. The `pdlang_ext_*` names belong to the shim, so `--symbol-prefix` does not touch
//! them.
//!
//! `pdlang_init` makes the instances of every external box of the patch, units and control classes alike, in the order
//! of their boxes' node indices (the shim numbers them as they are created: that number is
//! [`UnitInst::ext_inst`](super::UnitInst) and the `inst` of a queue `ExtCall`):
//!
//! ```text
//! pdlang_ext_start(sr)                       a fresh shim at the ctx's sample rate, 64-sample blocks
//! pdlang_ext_set_heap(bytes)                 only a patch with a control class: the sum of the instances' heaps
//! pdlang_ext_setup(<class>_setup)            once per class, in the order the instances first use them
//! pdlang_ext_new_floats(class, n, args, in_lets, out_lets)   per instance: the box's constant creation arguments
//! pdlang_ext_dsp(inst, vecs, nvecs)          per unit: its signal vectors (inputs first, then outputs)
//! ```
//!
//! and `pdlang_process` calls `pdlang_ext_perform(inst)` once per tick where an emitted body would run. A unit with no
//! signal outlet (`avg~`) is a sink: no tree reads it, so `bgm_feedback_close` (`lower/build.rs`) adds it to the units
//! itself and it runs once per tick in Pd's DSP order whether or not anything reads it. The let kinds
//! passed to `pdlang_ext_new_floats` are the descriptor's: an external whose lets differ is inert (its outputs stay
//! zero). The shim keeps the vector addresses `pdlang_ext_dsp` was given, so the ctx must not move after
//! `pdlang_init`, and it keeps one global state: a process holds one ctx with externals.
//!
//! Messages into a unit's inlets are decided before the walk ([`ext_unit_inlets`]): a float is the inlet's constant
//! signal, anything else would be a method call of the C class and is refused.

use super::UnitPlan;
use crate::lower::{
    entry_alloca, ext_clock_sync, q_pd_now, set_systime, Builder, Context, DelayRt, Module, Patch,
    QueueRt,
};
use inkwell::module::Linkage;
use inkwell::values::{BasicMetadataValueEnum, FloatValue, FunctionValue};
use inkwell::AddressSpace;
use pdlang_control::control::{ext_boxes, ext_class, ExtClass, Let, QExtClock};
use pdlang_front::pdparse::{sig_src_node, Arg, Edge, Node, NodeKind};

/// The built-in classes the lowering builds a unit for (the tests' list; the lowering itself asks the descriptor,
/// [`lowered_class`]).
#[cfg(test)]
const LOWERED: [&str; 35] = pdlang_control::control::PD_LOWERED_EXTERNALS;
#[cfg(test)]
use pdlang_control::control::PD_LOWERED_MIXED_EXTERNALS;

/// Is `name` a mixed class: a unit the run-time queue's `ExtCall` also calls (`avg~`: a control outlet)?
fn is_mixed(name: &str) -> bool {
    ext_class(name).is_some_and(ExtClass::is_mixed)
}

/// The descriptor of the external class `name`, when `patch`'s mode follows Pd (hvcc mode has no externals) and the
/// lowering builds the class as a unit: a descriptor (built in, or loaded from `--ext-path`) with a signal let
/// ([`ExtClass::is_unit`]). The unit's inlets and outlets are the descriptor's signal inlets and outlets in order, and
/// there is no outlet emission from `perform`. All have only signal lets but the mixed ones (`avg~`: a control outlet
/// the run-time queue's `ExtCall` drives). A message method of the class is not callable here ([`ext_unit_inlets`]) but
/// for the `bang` of a mixed class.
pub(in crate::lower) fn lowered_class(patch: &Patch, name: &str) -> Option<&'static ExtClass> {
    if !patch.compat.follows_pd() {
        return None;
    }
    ext_class(name).filter(|c| c.is_unit())
}

/// What a message from `src` (its outlet `outlet`) provably is when it is not a float, for the refusal text; `None`
/// when it is a float or when the source can send one (a receive, a `f`, a number box: the run-time queue drives the
/// inlet's constant from whatever floats arrive, as for the other units).
fn non_float_message(src: &Node, outlet: usize) -> Option<String> {
    if src.kind == NodeKind::Placeholder && src.name == "msg" {
        let single = src.body.len() == 1 && !src.body[0].contains([',', ';']);
        let float = single
            && (src.body[0].parse::<f64>().is_ok()
                || src.body[0].starts_with('$')
                || src.body[0].starts_with("\\$"));
        return (!float).then(|| format!("the message `{}`", src.body.join(" ")));
    }
    if src.kind != NodeKind::Object {
        return None;
    }
    match src.name.as_str() {
        "loadbang" | "bng" | "metro" | "del" | "delay" | "bang~" => Some("a bang".to_string()),
        "t" | "trigger" => match src.args.get(outlet) {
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

/// Is `e` a call of a mixed class's method: a message into inlet 0 of an `avg~` that is a bang, or whose type is not known
/// at build time (a receive, a `sel`, a `t b`)? It stays an edge into the box, which the run-time queue turns into the
/// class's method call ([`pdlang_control::control::QStmt::ExtCall`]: a bang is `bang`, and a float that arrives is dropped,
/// as Pd does for a class with no float method); no constant signal comes of it. A message that is provably a float (a
/// number in a message box, a number box) is the inlet's constant signal as for every unit, and one that provably is
/// another message is refused by [`ext_unit_inlets`].
fn is_call_edge(patch: &Patch, e: &Edge) -> bool {
    let Some(dst) = patch.node(e.dst_node) else {
        return false;
    };
    if e.dst_inlet != 0 || !is_mixed(&dst.name) {
        return false;
    }
    patch.node(e.src_node).is_some_and(|s| {
        if sig_src_node(s) {
            return false;
        }
        let msg_box = s.kind == NodeKind::Placeholder && s.name == "msg";
        match non_float_message(s, e.src_outlet) {
            Some(what) => what == "a bang" || (msg_box && s.body == ["bang"]),
            None => !(msg_box || (s.kind == NodeKind::Placeholder && s.name == "floatatom")),
        }
    })
}

/// libpd / pdlang mode: the control edges into the signal inlets of a lowered external. Pd's rule (`inlet_float` and
/// `obj_findsignalscalar`, src/m_obj.c at f009fd8d, lines 126-131 and 929-946): a float into a signal inlet sets that
/// inlet's scalar, the constant signal it reads when no signal is connected. That holds for the main inlet
/// (`CLASS_MAINSIGNALIN`) and for each `inlet_new(.., &s_signal, &s_signal)`, so a float into any inlet is the same
/// message-driven `sig~` the FFT units get (`control::insert_binop_vars`). Any other message is a method call of the
/// C external (`bob~`'s `saturation`, `clear`), which needs the control seam: it is refused here, naming the class.
/// A float into an inlet that also has a signal connection is left as it is for the control check's own refusal.
///
/// A class whose main inlet has a float method (the descriptor's `methods` holds `float`: `change~`, `overdrive~`,
/// `mstosamps~`, `sampstoms~`) runs its signal path only. There a float is not the inlet's constant signal but a call of
/// the method (it sets the comparison value, the drive, or sends out of the converters' control outlet), which is not
/// lowered yet: any edge into inlet 0 that is not a signal is refused, and so is any edge out of a control outlet of a
/// unit class, which only a method sends from.
///
/// The scalar a constructor gave an inlet (the descriptor's `inlet_scalars`: `maximum~ 5` compares with 5) is what Pd's
/// inlet reads until a signal or a float arrives, and the shim drops it at run time. So an inlet nothing reaches, whose
/// scalar is not 0, gets a constant `sig~` of it, and the `sig~` a float message drives starts at it instead of 0; an
/// inlet with a signal connection ignores the scalar, as Pd does.
/// hvcc mode, and a patch with no such box, are returned unchanged.
pub(in crate::lower) fn ext_unit_inlets(patch: &Patch) -> Result<Patch, String> {
    if !patch.compat.follows_pd() {
        return Ok(patch.clone());
    }
    let mut todo: Vec<(usize, usize, f64)> = Vec::new();
    for n in &patch.nodes {
        let lowered = n.kind == NodeKind::Object && lowered_class(patch, &n.name).is_some();
        let Some(cls) = lowered.then(|| ext_class(&n.name)).flatten() else {
            continue;
        };
        // a class whose main inlet has a float method (`change~`, `overdrive~`, `mstosamps~`, `sampstoms~`): the unit
        // runs its signal path only, and a message into the inlet would call that method, not set a constant signal
        let float_method = cls.methods.iter().any(|m| m == "float");
        // a control outlet of a unit class is one only a method sends from (`mstosamps~`'s float method), which no
        // lowered path calls: an edge out of it would read the unit's signal outlets past its own
        if !cls.is_mixed() {
            if let Some(e) = patch.edges.iter().find(|e| {
                e.src_node == n.index
                    && matches!(cls.outlets.get(e.src_outlet), Some(Let::Control(_)))
            }) {
                return Err(format!(
                    "control: edge from outlet {} of `{}` (node {}) to node {}: that outlet only sends from the float \
                     method of `{}`, and the float method of a C external is not lowered yet",
                    e.src_outlet, n.name, n.index, e.dst_node, n.name
                ));
            }
        }
        for inlet in 0..ExtClass::signal_lets(&cls.inlets) {
            let into: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| {
                    e.dst_node == n.index && e.dst_inlet == inlet && !is_call_edge(patch, e)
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
                    return Err(format!(
                        "control: message edge from `{}` (node {}) into `{}` (node {}) inlet 0: the main inlet of `{}` \
                         has a float method, which a message would call, and the float method of a C external is not \
                         lowered yet (only its signal path is)",
                        src.name, src.index, n.name, n.index, n.name
                    ));
                }
                if let Some(what) = non_float_message(src, e.src_outlet) {
                    return Err(format!(
                        "control: message edge from `{}` (node {}) into `{}` (node {}) inlet {}: {} is not a float, \
                         so it is a method call of the C external, and methods of C externals are not lowered yet",
                        src.name, src.index, n.name, n.index, inlet, what
                    ));
                }
            }
            // the scalar the constructor gave the inlet: what the message-driven `sig~` starts at, or the constant
            // signal of an inlet nothing reaches
            let scalar = cls.inlet_scalar(inlet, &n.args).unwrap_or(0.0);
            if (control > 0 && control == into.len()) || (into.is_empty() && scalar != 0.0) {
                todo.push((n.index, inlet, scalar));
            }
        }
    }
    if todo.is_empty() {
        return Ok(patch.clone());
    }
    let mut p = patch.clone();
    let first = p.nodes.iter().map(|n| n.index + 1).max().unwrap_or(0);
    for (next, (unit, inlet, scalar)) in (first..).zip(todo) {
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
            .filter(|e| e.dst_node == unit && e.dst_inlet == inlet && !is_call_edge(patch, e))
            .cloned()
            .collect();
        p.edges
            .retain(|e| !(e.dst_node == unit && e.dst_inlet == inlet) || is_call_edge(patch, e));
        p.edges.push(Edge {
            src_node: next,
            src_outlet: 0,
            dst_node: unit,
            dst_inlet: inlet,
        });
        for e in moved {
            p.edges.push(Edge {
                dst_node: next,
                dst_inlet: 0,
                ..e
            });
        }
        if let Some(m) = patch.nesting.get(&unit).cloned() {
            p.nesting.insert(next, m);
        }
    }
    Ok(p)
}

/// The shim's host entry `name`, declared on first use.
fn host_fn<'ctx>(
    module: &Module<'ctx>,
    name: &str,
    make: impl FnOnce() -> inkwell::types::FunctionType<'ctx>,
) -> FunctionValue<'ctx> {
    module
        .get_function(name)
        .unwrap_or_else(|| module.add_function(name, make(), Some(Linkage::External)))
}

/// `pdlang_process`: one `pdlang_ext_perform(inst)`. An instance with clocks (`q`'s `ext_clocks`) runs in the queue's
/// logical time: the shim's time is the tick end `A` during the call, which is where a `clock_delay(c, 0)` of `perform`
/// lands, and the clocks the call set are queued after it, to fire at the next tick start before that tick's signal
/// (`queue_gen/ext.rs` `ext_clock_sync`).
pub(in crate::lower) fn emit_perform<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    inst: usize,
    q: Option<&QueueRt<'ctx>>,
) {
    let (i32t, voidt) = (ctx.i32_type(), ctx.void_type());
    let f = host_fn(module, "pdlang_ext_perform", || {
        voidt.fn_type(&[i32t.into()], false)
    });
    let clocks: Vec<&QExtClock> = q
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
        set_systime(module, builder, &q.lay, a);
    }
    builder
        .build_call(
            f,
            &[i32t.const_int(inst as u64, false).into()],
            "ext.perform",
        )
        .unwrap();
    if let (Some(q), Some(a)) = (q, now) {
        ext_clock_sync(module, builder, func, q.base, &q.lay, &clocks, a);
    }
}

/// `pdlang_init`'s external sequence (the module doc), emitted at the builder's position: the creation of every external
/// box of the patch in node order, then, when the patch has units (`units`: the plan and its buffers, allocated), the
/// `dsp` call of each. A box whose creation arguments Pd would not accept, or that the shim cannot take as floats, is
/// refused. The instance number of a box is its index in the list `ext_boxes` gives (the control crate's), which is the
/// number in [`UnitInst::ext_inst`](super::UnitInst) and in `QStmt::ExtCall::inst`.
pub(in crate::lower) fn emit_init<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    patch: &Patch,
    units: Option<(&UnitPlan, &DelayRt<'ctx>)>,
) -> Result<(), String> {
    let boxes = ext_boxes(patch)?;
    if boxes.is_empty() {
        return Ok(());
    }
    let (i32t, f64t, voidt) = (ctx.i32_type(), ctx.f64_type(), ctx.void_type());
    let ptr = ctx.ptr_type(AddressSpace::default());
    let host = |name: &str, ty: inkwell::types::FunctionType<'ctx>| host_fn(module, name, || ty);

    let start = host("pdlang_ext_start", voidt.fn_type(&[f64t.into()], false));
    builder
        .build_call(start, &[sr.into()], "ext.start")
        .unwrap();
    // A patch whose externals allocate when a message arrives (a control class) gets the heap the descriptors allow its
    // instances, so a message that would grow one past its cap is dropped; a patch of signal units keeps the default.
    if boxes
        .iter()
        .any(|e| ext_class(&e.class).is_some_and(ExtClass::is_control))
    {
        let set_heap = host("pdlang_ext_set_heap", voidt.fn_type(&[i32t.into()], false));
        let heap = boxes.iter().fold(0u32, |n, e| n.saturating_add(e.heap));
        builder
            .build_call(
                set_heap,
                &[i32t.const_int(heap as u64, false).into()],
                "ext.heap",
            )
            .unwrap();
    }
    let setup = host("pdlang_ext_setup", i32t.fn_type(&[ptr.into()], false));
    let mut done: Vec<&str> = Vec::new();
    for e in &boxes {
        if !done.contains(&e.class.as_str()) {
            done.push(e.class.as_str());
            let f = host_fn(module, &e.setup, || voidt.fn_type(&[], false));
            builder
                .build_call(
                    setup,
                    &[f.as_global_value().as_pointer_value().into()],
                    "ext.setup",
                )
                .unwrap();
        }
    }
    let new_floats = host(
        "pdlang_ext_new_floats",
        i32t.fn_type(
            &[ptr.into(), i32t.into(), ptr.into(), ptr.into(), ptr.into()],
            false,
        ),
    );
    for (k, e) in boxes.iter().enumerate() {
        let str_ptr = |text: &str, what: &str| {
            builder
                .build_global_string_ptr(text, &format!("ext{}.{}", k, what))
                .unwrap()
                .as_pointer_value()
        };
        let args_ptr = if e.creation.is_empty() {
            ptr.const_null()
        } else {
            let arr = entry_alloca(
                builder,
                f64t.array_type(e.creation.len() as u32),
                &format!("ext{}.args", k),
            );
            for (i, v) in e.creation.iter().enumerate() {
                let slot = unsafe {
                    builder.build_in_bounds_gep(
                        f64t,
                        arr,
                        &[i32t.const_int(i as u64, false)],
                        "ext.arg",
                    )
                }
                .unwrap();
                builder.build_store(slot, f64t.const_float(*v)).unwrap();
            }
            arr
        };
        let call_args: [BasicMetadataValueEnum<'ctx>; 5] = [
            str_ptr(&e.class, "class").into(),
            i32t.const_int(e.creation.len() as u64, false).into(),
            args_ptr.into(),
            str_ptr(&e.in_lets, "in").into(),
            str_ptr(&e.out_lets, "out").into(),
        ];
        builder
            .build_call(new_floats, &call_args, "ext.new")
            .unwrap();
    }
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
        i32t.fn_type(&[i32t.into(), ptr.into(), i32t.into()], false),
    );
    for (k, u) in &exts {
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
            let slot = unsafe {
                builder.build_in_bounds_gep(
                    ptr,
                    vecs,
                    &[i32t.const_int(i as u64, false)],
                    "ext.vec",
                )
            }
            .unwrap();
            builder.build_store(slot, *b).unwrap();
        }
        builder
            .build_call(
                dsp,
                &[
                    i32t.const_int(*k as u64, false).into(),
                    vecs.into(),
                    i32t.const_int(n_vecs as u64, false).into(),
                ],
                "ext.dsp",
            )
            .unwrap();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::UnitBody;
    use super::*;
    use pdlang_front::pdparse::{self, CompatMode};

    fn patch(mode: CompatMode) -> Patch {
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
            // `avg~` and `peakamp~` (a clock) are units with no signal outlet
            let a = super::super::unit_class(&p, "avg~").expect("a unit");
            assert_eq!((a.n_in, a.n_out), (1, 0));
            assert!(matches!(a.body, UnitBody::External));
            let k = super::super::unit_class(&p, "peakamp~").expect("a unit");
            assert_eq!((k.n_in, k.n_out), (1, 0));
            assert!(matches!(k.body, UnitBody::External));
            // a described class that is not embedded is an unknown class, not a unit
            assert!(super::super::unit_class(&p, "click~").is_none());
        }
        let hv = patch(CompatMode::Hvcc);
        assert!(super::super::unit_class(&hv, "lrshift~").is_none());
        assert!(super::super::unit_class(&hv, "bob~").is_none());
        assert!(super::super::unit_class(&hv, "fft~").is_some());
    }

    const CHAIN: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 lrshift~ 16;\n#X obj 0 60 lrshift~ -5;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

    fn module_text(src: &str, mode: CompatMode) -> Result<String, String> {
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
            assert!(at("@pdlang_ext_start(") < at("@pdlang_ext_setup("));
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

    #[test]
    fn a_patch_without_an_external_names_no_shim_entry() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(!module_text(src, mode)
                .expect("lowers")
                .contains("pdlang_ext_"));
        }
    }

    #[test]
    fn a_creation_argument_pd_would_not_accept_is_refused() {
        let src = CHAIN.replace("lrshift~ 16", "lrshift~ foo");
        let e = module_text(&src, CompatMode::Libpd).expect_err("refused");
        assert!(
            e.contains("bad arguments for object `lrshift~ foo`"),
            "{}",
            e
        );
    }

    #[test]
    fn every_lowered_external_has_only_signal_lets_but_a_mixed_one_and_no_run_time_machinery() {
        assert_eq!(LOWERED.len(), 35);
        for name in LOWERED {
            let c = ext_class(name).expect("has a descriptor");
            assert!(!c.inlets.is_empty() && !c.outlets.is_empty(), "{}", name);
            if PD_LOWERED_MIXED_EXTERNALS.contains(&name) {
                // `avg~`: a signal inlet, one control outlet, the `bang` method; `peakamp~` also forwards a float to
                // `ft1` from a second inlet and has one clock
                assert_eq!(c.inlets[0], Let::Signal, "{}", name);
                assert_eq!(ExtClass::signal_lets(&c.outlets), 0, "{}", name);
                assert!(c.methods.iter().any(|m| m == "bang"), "{}", name);
                assert_eq!(c.clocks, u32::from(name == "peakamp~"), "{}", name);
            } else {
                assert_eq!(ExtClass::signal_lets(&c.inlets), c.inlets.len(), "{}", name);
                // `mstosamps~` and `sampstoms~`: one signal outlet and a control outlet only their float method sends
                // from, which `ext_unit_inlets` refuses an edge out of
                let converter = matches!(name, "mstosamps~" | "sampstoms~");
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
                        .filter(|e| e.dst_node == dst && e.dst_inlet == i)
                        .map(|e| e.src_node)
                        .collect::<Vec<_>>()
                };
                assert_eq!(into(3, inlet), vec![var.index]);
                assert_eq!(into(var.index, 0), vec![msg]);
            }
            // the signal into inlet 0 stays as it is
            assert!(q
                .edges
                .iter()
                .any(|e| (e.src_node, e.dst_node, e.dst_inlet) == (0, 3, 0)));
        }
        let mut hv = pdparse::parse_patch(BOB).expect("parses");
        hv.compat = CompatMode::Hvcc;
        assert_eq!(ext_unit_inlets(&hv).expect("unchanged").nodes.len(), 5);
    }

    #[test]
    fn a_method_message_into_a_lowered_external_is_refused_naming_the_class() {
        let cases = [
            (
                "bob~",
                "#X msg 0 20 saturation 3;",
                "the message `saturation 3`",
            ),
            ("bob~", "#X msg 0 20 1 2;", "the message `1 2`"),
            ("bob~", "#X msg 0 20 bang;", "the message `bang`"),
            ("lrshift~ 1", "#X msg 0 20 clear;", "the message `clear`"),
        ];
        for (class, msg, what) in cases {
            let src = format!(
                "#N canvas 0 0 450 300 12;\n#X obj 0 0 noise~;\n{};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                msg, class
            );
            let name = class.split(' ').next().unwrap();
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let e = module_text(&src, mode).expect_err("refused");
                assert!(
                    e.contains(&format!("into `{}` (node 2) inlet 0", name))
                        && e.contains(what)
                        && e.contains("methods of C externals are not lowered yet"),
                    "{}",
                    e
                );
            }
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
                e.contains("into `bob~` (node 2) inlet 1") && e.contains(why),
                "{}",
                e
            );
        }
    }

    #[test]
    fn a_float_that_meets_a_signal_keeps_the_control_checks_refusal() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 noise~;\n#X msg 0 20 0.5;\n#X obj 0 60 bob~;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let e = module_text(src, CompatMode::Pdlang).expect_err("refused");
        assert!(e.contains("into the signal-only object `bob~`"), "{}", e);
    }

    /// The cyclone batch: each class with one signal inlet and one signal outlet, its setup symbol.
    const CYCLONE: [(&str, &str); 5] = [
        ("atodb~", "atodb_tilde_setup"),
        ("dbtoa~", "dbtoa_tilde_setup"),
        ("delta~", "delta_tilde_setup"),
        ("phasewrap~", "phasewrap_tilde_setup"),
        ("trunc~", "trunc_tilde_setup"),
    ];

    /// `phasor~ 100` into `<box>` into both `dac~` inlets.
    fn one_box(box_text: &str) -> String {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 {};\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
            box_text
        )
    }

    #[test]
    fn each_cyclone_class_is_a_unit_in_the_pd_modes_and_none_in_hvcc_mode() {
        for (class, setup) in CYCLONE {
            let src = one_box(class);
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let mut p = pdparse::parse_patch(&src).expect("parses");
                p.compat = mode;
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
            let mut hv = pdparse::parse_patch(&src).expect("parses");
            hv.compat = CompatMode::Hvcc;
            assert!(super::super::unit_class(&hv, class).is_none(), "{}", class);
            assert!(module_text(&src, CompatMode::Hvcc).is_err(), "{}", class);
        }
    }

    /// `phasor~ 100` into `zerox~ <args>`, whose two signal outlets feed the two `dac~` inlets.
    fn zerox_patch(args: &str) -> String {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 zerox~ {};\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 2 1;\n",
            args
        )
    }

    #[test]
    fn zerox_is_a_unit_with_two_signal_outlets_in_the_pd_modes_and_none_in_hvcc_mode() {
        for args in ["", "0.5", "-2", "0", "0.5 7"] {
            let src = zerox_patch(args);
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let c = super::super::unit_class(&parsed(&src, mode), "zerox~").expect("a unit");
                assert_eq!((c.n_in, c.n_out), (1, 2), "zerox~ {}", args);
                assert!(matches!(c.body, UnitBody::External));
                let ir =
                    module_text(&src, mode).unwrap_or_else(|e| panic!("zerox~ {}: {}", args, e));
                let init = function(&ir, "pdlang_init_blocks");
                assert_eq!(init.matches("@pdlang_ext_setup(").count(), 1);
                assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 1);
                assert!(init.contains("@zerox_tilde_setup"), "{}", init);
                assert_eq!(
                    function(&ir, "pdlang_process")
                        .matches("@pdlang_ext_perform(")
                        .count(),
                    1
                );
            }
            let hv = parsed(&src, CompatMode::Hvcc);
            assert!(super::super::unit_class(&hv, "zerox~").is_none());
            assert!(module_text(&src, CompatMode::Hvcc).is_err());
        }
    }

    #[test]
    fn a_message_into_zerox_is_refused_naming_the_class() {
        // `set` is a method of the C class (a message), which the seam does not call
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 set 2;\n#X obj 0 60 zerox~;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let e = module_text(src, mode).expect_err("refused");
            assert!(
                e.contains("into `zerox~` (node 2) inlet 0")
                    && e.contains("the message `set 2`")
                    && e.contains("methods of C externals are not lowered yet"),
                "{}",
                e
            );
        }
    }

    /// The audio batch of cyclone classes with signal lets only and creation arguments that seed an inlet: the class,
    /// its setup symbol, its signal inlets and outlets, and a box of arguments the class takes.
    const AUDIO_BATCH: [(&str, &str, usize, usize, &str); 15] = [
        ("onepole~", "onepole_tilde_setup", 2, 1, "100"),
        ("lores~", "lores_tilde_setup", 3, 1, "100 0.5"),
        ("reson~", "reson_tilde_setup", 4, 1, "1 100 0.5"),
        ("phaseshift~", "phaseshift_tilde_setup", 3, 1, "100 0.5"),
        ("deltaclip~", "deltaclip_tilde_setup", 3, 1, "-1 1"),
        ("round~", "round_tilde_setup", 2, 1, "0.5"),
        ("cross~", "cross_tilde_setup", 2, 2, "100"),
        ("triangle~", "triangle_tilde_setup", 2, 1, "0.25"),
        ("svf~", "svf_tilde_setup", 3, 4, "100 0.5"),
        ("scale~", "scale_tilde_setup", 6, 1, "0 127 0 1 2"),
        ("trapezoid~", "trapezoid_tilde_setup", 3, 1, "0.2 0.8"),
        // the four classes whose main inlet has a float method: their signal path only (`mstosamps~` and `sampstoms~`
        // have a control outlet besides the one signal outlet); the three that take no argument drop an extra atom
        ("change~", "change_tilde_setup", 1, 1, "1"),
        ("overdrive~", "overdrive_tilde_setup", 2, 1, "3"),
        ("mstosamps~", "mstosamps_tilde_setup", 1, 1, "1"),
        ("sampstoms~", "sampstoms_tilde_setup", 1, 1, "1"),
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
            near(consts("onepole~ 100"), vec![(1, 100.0)]);
            near(consts("lores~ 100 0.5"), vec![(1, 100.0), (2, 0.5)]);
            near(
                consts("reson~ 2 100 0.5"),
                vec![(1, 2.0), (2, 100.0), (3, 0.5)],
            );
            near(consts("phaseshift~ 100 0.5"), vec![(1, 100.0), (2, 0.5)]);
            near(consts("deltaclip~ -1 1"), vec![(1, -1.0), (2, 1.0)]);
            near(consts("round~ 0.5"), vec![(1, 0.5)]);
            near(consts("cross~ 100"), vec![(1, 100.0)]);
            near(consts("triangle~ 0.25"), vec![(1, 0.25)]);
            near(consts("svf~ 100 0.5"), vec![(1, 100.0), (2, 0.5)]);
            near(
                consts("scale~ 1 2 3 4 5"),
                vec![(1, 1.0), (2, 2.0), (3, 3.0), (4, 4.0), (5, 5.0)],
            );
            near(consts("trapezoid~ 0.2 0.8"), vec![(1, 0.2), (2, 0.8)]);
            near(consts("svf~"), vec![(2, 0.01)]);
            near(consts("scale~"), vec![(2, 127.0), (4, 1.0), (5, 1.0)]);
            near(consts("trapezoid~"), vec![(1, 0.1), (2, 0.9)]);
            // `overdrive~`'s drive is the constructor's float, a 0 is nothing added; the other three have no scalar
            near(consts("overdrive~ 3"), vec![(1, 3.0)]);
            near(consts("overdrive~ -0.5"), vec![(1, -0.5)]);
            near(consts("overdrive~"), vec![]);
            near(consts("change~"), vec![]);
            near(consts("mstosamps~"), vec![]);
            near(consts("sampstoms~"), vec![]);
            // the classes' own defaults: a coefficient of 1, a minimum Q of 0.01, a peak at the middle; a 0 is nothing added
            near(consts("onepole~"), vec![(1, 1.0)]);
            near(consts("reson~"), vec![(3, 0.01)]);
            near(consts("triangle~"), vec![(1, 0.5)]);
            near(consts("lores~"), vec![]);
            near(consts("round~"), vec![]);
            // the constructor's own lower bounds are kept: no negative gain or frequency, and a Q of at least 0.01
            near(consts("reson~ -1 -2 -3"), vec![(3, 0.01)]);
        }
    }

    #[test]
    fn a_method_message_into_an_audio_batch_class_is_refused_naming_the_class() {
        for (class, msg) in [
            ("onepole~", "clear"),
            ("onepole~", "hz"),
            ("lores~", "clear"),
            ("reson~", "clear"),
            ("phaseshift~", "clear"),
            ("deltaclip~", "reset"),
            ("round~", "nearest 1"),
            ("cross~", "clear"),
            ("triangle~", "lo 0.5"),
            ("svf~", "clear"),
            ("svf~", "hz"),
            ("scale~", "classic"),
            ("trapezoid~", "lo 0.5"),
            ("trapezoid~", "hi 0.5"),
        ] {
            let src = format!(
                "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 {};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
                msg, class
            );
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let e = module_text(&src, mode).expect_err("refused");
                assert!(
                    e.contains(&format!("into `{}` (node 2) inlet 0", class))
                        && e.contains(&format!("the message `{}`", msg))
                        && e.contains("methods of C externals are not lowered yet"),
                    "{}: {}",
                    class,
                    e
                );
            }
        }
    }

    /// The classes with a float method on the main inlet.
    const FLOAT_METHOD: [&str; 4] = ["change~", "overdrive~", "mstosamps~", "sampstoms~"];

    #[test]
    fn the_lowered_classes_with_a_float_method_are_exactly_the_four_whose_main_inlet_is_refused_a_message(
    ) {
        let found: Vec<&str> = LOWERED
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
        want.sort_by_key(|n| LOWERED.iter().position(|l| l == n));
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
                        e.contains(&format!("into `{}` (node 2) inlet 0", class))
                            && e.contains("has a float method")
                            && e.contains("float method of a C external is not lowered yet"),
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
                e.contains(&format!("into `{}` (node 1) inlet 0", class)),
                "{}: {}",
                class,
                e
            );
            // hvcc mode has no externals: its own refusal, not this one
            let e = module_text(&alone, CompatMode::Hvcc).expect_err("refused");
            assert!(!e.contains("float method"), "{}", e);
        }
    }

    /// A float into `overdrive~`'s second inlet is the constant signal of its drive, as for every lowered class: only the
    /// main inlet's float is the method.
    #[test]
    fn a_float_into_the_drive_inlet_of_overdrive_is_a_constant_signal() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 2.5;\n#X obj 0 60 overdrive~ 3;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = ext_unit_inlets(&parsed(src, mode)).expect("accepted");
            let vars: Vec<&Node> = q.nodes.iter().filter(|n| n.name == "sig~").collect();
            assert_eq!(vars.len(), 1);
            assert_eq!(vars[0].args, vec![Arg::Num(3.0)]);
            module_text(src, mode).expect("lowers");
        }
    }

    /// The control outlet of `mstosamps~` and `sampstoms~` sends only from their float method: an edge out of it is
    /// refused naming the class (it would otherwise read a signal outlet that is not the class's), and the signal outlet
    /// is connected as for any unit.
    #[test]
    fn an_edge_out_of_the_control_outlet_of_a_converter_is_refused_naming_the_class() {
        for class in ["mstosamps~", "sampstoms~"] {
            let with = |outlet: usize, dst: &str| {
                format!(
                    "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 {};\n#X obj 0 60 *~ 0.001;\n#X obj 0 90 dac~;\n#X obj 90 60 {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n#X connect 1 {} 4 0;\n",
                    class, dst, outlet
                )
            };
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                module_text(&with(0, "+~"), mode).unwrap_or_else(|e| panic!("{}: {}", class, e));
                let e = module_text(&with(1, "print x"), mode).expect_err("refused");
                assert!(
                    e.contains(&format!("outlet 1 of `{}` (node 1)", class))
                        && e.contains(&format!("float method of `{}`", class))
                        && e.contains("not lowered yet"),
                    "{}: {}",
                    class,
                    e
                );
            }
        }
    }

    #[test]
    fn two_cyclone_classes_in_one_patch_are_two_instances_with_two_setups() {
        let src = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 delta~;\n#X obj 0 60 trunc~;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(src, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 2);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 2);
            assert!(init.contains("@delta_tilde_setup") && init.contains("@trunc_tilde_setup"));
        }
    }

    #[test]
    fn a_creation_argument_a_cyclone_class_ignores_is_accepted_and_a_symbol_is_not_lowered() {
        // `phasewrap~` is A_GIMME and the others take no argument (Pd drops the extra atoms)
        for box_text in [
            "phasewrap~ 5",
            "phasewrap~ 5 6",
            "trunc~ 1",
            "delta~ 2 3",
            "atodb~ 7",
            "dbtoa~ 8",
        ] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                module_text(&one_box(box_text), mode)
                    .unwrap_or_else(|e| panic!("`{}` is refused: {}", box_text, e));
            }
        }
        let e = module_text(&one_box("phasewrap~ foo"), CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.contains("`phasewrap~` (node 1): the symbol argument `foo` is not lowered for a C external yet"),
            "{}",
            e
        );
    }

    #[test]
    fn a_message_that_is_not_a_float_into_delta_or_phasewrap_is_refused_naming_the_class() {
        for class in ["delta~", "phasewrap~"] {
            for (msg, what) in [
                ("#X msg 0 20 bang;", "the message `bang`"),
                ("#X msg 0 20 set 1;", "the message `set 1`"),
                ("#X msg 0 20 1 2;", "the message `1 2`"),
            ] {
                let src = format!(
                    "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n{};\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    msg, class
                );
                for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                    let e = module_text(&src, mode).expect_err("refused");
                    assert!(
                        e.contains(&format!("into `{}` (node 2) inlet 0", class))
                            && e.contains(what)
                            && e.contains("methods of C externals are not lowered yet"),
                        "{}",
                        e
                    );
                }
            }
        }
    }

    #[test]
    fn a_cyclone_unit_inside_a_sub_patch_is_built_with_the_same_calls() {
        let src = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 sub 0;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 delta~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X restore 0 30 pd sub;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(src, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 1);
            assert!(init.contains("@delta_tilde_setup"), "{}", init);
            assert_eq!(
                function(&ir, "pdlang_process")
                    .matches("@pdlang_ext_perform(")
                    .count(),
                1
            );
        }
    }

    #[test]
    fn a_float_into_a_cyclone_class_is_its_constant_signal() {
        for class in ["delta~", "phasewrap~"] {
            let src = format!(
                "#N canvas 0 0 450 300 12;\n#X msg 0 20 0.5;\n#X obj 0 60 {};\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
                class
            );
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let mut p = pdparse::parse_patch(&src).expect("parses");
                p.compat = mode;
                let q = ext_unit_inlets(&p).expect("accepted");
                let vars: Vec<&Node> = q.nodes.iter().filter(|n| n.name == "sig~").collect();
                assert_eq!(vars.len(), 1, "{}", class);
                module_text(&src, mode).unwrap_or_else(|e| panic!("{}: {}", class, e));
            }
        }
    }

    /// The classes whose constructor gives a signal inlet a scalar from a creation argument: the class, its setup
    /// symbol and its number of signal inlets.
    const SCALAR_CLASSES: [(&str, &str, usize); 10] = [
        ("maximum~", "maximum_tilde_setup", 2),
        ("minimum~", "minimum_tilde_setup", 2),
        ("rdiv~", "rdiv_tilde_setup", 2),
        ("rminus~", "rminus_tilde_setup", 2),
        ("modulo~", "modulo_tilde_setup", 2),
        ("Pow~", "Pow_tilde_setup", 2),
        ("downsamp~", "downsamp_tilde_setup", 2),
        ("Clip~", "Clip_tilde_setup", 3),
        ("thresh~", "thresh_tilde_setup", 3),
        ("degrade~", "degrade_tilde_setup", 3),
    ];

    /// A signal-inlet class box, parsed in `mode`.
    fn parsed(src: &str, mode: CompatMode) -> Patch {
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
                .filter(|e| e.src_node == n.index && e.dst_node == unit)
            {
                let Some(Arg::Num(v)) = n.args.first() else {
                    panic!("sig~ without a number");
                };
                out.push((e.dst_inlet, *v));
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
            // `maximum~ 5`: the second inlet reads 5, as Pd's unconnected signal inlet reads its scalar
            let q = ext_unit_inlets(&parsed(&one_box("maximum~ 5"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 5.0)]);
            // no argument is 0, the inlet's own zero signal: nothing is added
            let q = ext_unit_inlets(&parsed(&one_box("maximum~"), mode)).expect("accepted");
            assert!(consts_into(&q, 1).is_empty() && q.nodes.len() == 3);
            let q = ext_unit_inlets(&parsed(&one_box("maximum~ 0"), mode)).expect("accepted");
            assert!(consts_into(&q, 1).is_empty());
            // an argument the class takes only once: the rest are dropped
            let q = ext_unit_inlets(&parsed(&one_box("rdiv~ 2 7"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 2.0)]);
            // each inlet takes its own argument; an absent one is the class's default
            let q = ext_unit_inlets(&parsed(&one_box("Clip~ -1 1"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, -1.0), (2, 1.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("Clip~ -1"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, -1.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("degrade~"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 1.0), (2, 24.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("degrade~ 0.5"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 0.5), (2, 24.0)]);
            // the constructor's own clamp is kept: `downsamp~` never holds a factor below 1
            let q = ext_unit_inlets(&parsed(&one_box("downsamp~ 0.25"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 1.0)]);
            let q = ext_unit_inlets(&parsed(&one_box("downsamp~ 4"), mode)).expect("accepted");
            assert_eq!(consts_into(&q, 1), vec![(1, 4.0)]);
        }
        let hv = parsed(&one_box("maximum~ 5"), CompatMode::Hvcc);
        assert_eq!(ext_unit_inlets(&hv).expect("unchanged").nodes.len(), 3);
    }

    #[test]
    fn a_connection_overrides_the_creation_argument() {
        // a signal into the inlet: the scalar is ignored, nothing is added
        let signal = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 20 phasor~ 3;\n#X obj 0 60 maximum~ 5;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        // a float message into the inlet: the message-driven `sig~` starts at the argument
        let float = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X msg 0 20 0.5;\n#X obj 0 60 maximum~ 5;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let q = ext_unit_inlets(&parsed(signal, mode)).expect("accepted");
            assert!(q.nodes.iter().all(|n| n.name != "sig~"));
            module_text(signal, mode).expect("lowers");
            let q = ext_unit_inlets(&parsed(float, mode)).expect("accepted");
            assert_eq!(consts_into(&q, 2), vec![(1, 5.0)]);
            let var = q.nodes.iter().find(|n| n.name == "sig~").unwrap();
            assert!(q
                .edges
                .iter()
                .any(|e| (e.src_node, e.dst_node, e.dst_inlet) == (1, var.index, 0)));
            module_text(float, mode).expect("lowers");
        }
    }

    #[test]
    fn a_creation_argument_into_the_same_class_twice_and_in_a_sub_patch_is_lowered() {
        let chain = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 maximum~ 0.5;\n#X obj 0 60 minimum~ 0.75;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        let sub = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 sub 0;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 maximum~ 0.5;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X restore 0 30 pd sub;\n";
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(chain, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 2);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 2);
            let ir = module_text(sub, mode).expect("lowers");
            assert!(function(&ir, "pdlang_init_blocks").contains("@maximum_tilde_setup"));
        }
    }

    #[test]
    fn a_symbol_argument_and_a_method_message_into_a_scalar_class_stay_refused() {
        let e = module_text(&one_box("maximum~ foo"), CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.contains("bad arguments for object `maximum~ foo`"),
            "{}",
            e
        );
        let e = module_text(&one_box("Clip~ 1 foo"), CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.contains(
                "`Clip~` (node 1): the symbol argument `foo` is not lowered for a C external yet"
            ),
            "{}",
            e
        );
        let bang = "#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 20 loadbang;\n#X obj 0 60 maximum~ 5;\n#X obj 0 90 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n";
        let e = module_text(bang, CompatMode::Pdlang).expect_err("refused");
        assert!(
            e.contains("into `maximum~` (node 2) inlet 1") && e.contains("a bang"),
            "{}",
            e
        );
    }

    const CHOICE: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 1 0 0;\n#X obj 0 60 choice;\n#X obj 0 90 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";

    /// A control external: the init is the shim's `start`, `set_heap`, `setup` and `new` in that order; each call site is
    /// one `pdlang_ext_call_f` with its own outlet hook and the module's post hook; a patch with no external has none of
    /// it, and hvcc mode refuses the class.
    #[test]
    fn a_control_external_is_called_through_the_shim_and_a_patch_without_one_is_unchanged() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(CHOICE, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            let at = |s: &str| {
                init.find(s)
                    .unwrap_or_else(|| panic!("`{}` not in pdlang_init_blocks", s))
            };
            assert!(at("@pdlang_ext_start(") < at("@pdlang_ext_set_heap("));
            assert!(at("@pdlang_ext_set_heap(") < at("@pdlang_ext_setup("));
            assert!(at("@pdlang_ext_setup(") < at("@pdlang_ext_new_floats("));
            assert!(init.contains("i32 16400)"), "heap_ctor 16 + heap_msg 16384");
            assert_eq!(ir.matches("call i32 @pdlang_ext_call_f(").count(), 1);
            assert!(ir.contains("define internal void @pdlang_q_xo0("));
            assert!(ir.contains("define internal void @pdlang_q_xpost("));
        }
        let plain = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X obj 0 30 print out;\n#X connect 0 0 1 0;\n";
        let ir = module_text(plain, CompatMode::Pdlang).expect("lowers");
        assert!(!ir.contains("pdlang_ext_") && !ir.contains("pdlang_q_x"));
        assert!(module_text(CHOICE, CompatMode::Hvcc).is_err());
    }

    /// `choice` (a control class), `lrshift~` (a unit) and `avg~` (both) in one patch: one numbering in node order, so
    /// `choice` is instance 0, `lrshift~` 1 and `avg~` 2 in the init sequence, in the unit calls and in the `ExtCall`s.
    const MIXED: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 1 0 0;\n#X obj 0 60 choice;\n#X obj 0 90 phasor~ 100;\n#X obj 0 120 lrshift~ 3;\n#X obj 0 150 avg~;\n#X obj 0 180 dac~;\n#X obj 0 210 print out;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 7 0;\n#X connect 3 0 4 0;\n#X connect 4 0 6 0;\n#X connect 4 0 5 0;\n#X connect 0 0 5 0;\n#X connect 5 0 7 0;\n";

    #[test]
    fn a_signal_a_control_and_a_mixed_external_share_one_numbering() {
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ir = module_text(MIXED, mode).expect("lowers");
            let init = function(&ir, "pdlang_init_blocks");
            // one start, the heap of the control class, one setup per class, three instances, two `dsp` (the units)
            assert_eq!(init.matches("@pdlang_ext_start(").count(), 1);
            assert_eq!(init.matches("@pdlang_ext_set_heap(").count(), 1);
            assert_eq!(init.matches("@pdlang_ext_setup(").count(), 3);
            assert_eq!(init.matches("@pdlang_ext_new_floats(").count(), 3);
            assert_eq!(init.matches("@pdlang_ext_dsp(").count(), 2);
            for (k, class) in ["choice", "lrshift~", "avg~"].iter().enumerate() {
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
            // the units: lrshift~ (1) then avg~ (2, it reads lrshift~'s output)
            let process = function(&ir, "pdlang_process");
            let performs: Vec<&str> = process
                .lines()
                .filter(|l| l.contains("@pdlang_ext_perform("))
                .collect();
            assert_eq!(performs.len(), 2, "{:?}", performs);
            assert!(performs[0].contains("i32 1") && performs[1].contains("i32 2"));
            // the calls: choice's list (instance 0, method 3, three floats) and avg~'s bang (instance 2, method 0)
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

    /// A unit with no signal outlet is instantiated and run once per tick whether or not anything reads it, in Pd's DSP
    /// order: `avg~` before `lrshift~` or after it, by which `phasor~` connection was made first.
    #[test]
    fn a_sink_unit_is_called_once_per_tick_in_the_dsp_order() {
        let src = |avg_first: bool| {
            let (a, b) = if avg_first { (1, 2) } else { (2, 1) };
            format!("#N canvas 0 0 450 300 12;\n#X obj 0 0 phasor~ 100;\n#X obj 0 30 avg~;\n#X obj 0 60 lrshift~ 3;\n#X obj 0 90 dac~;\n#X connect 0 0 {} 0;\n#X connect 0 0 {} 0;\n#X connect 2 0 3 0;\n#X connect 0 0 3 1;\n", a, b)
        };
        let mut seen: Vec<Vec<usize>> = Vec::new();
        for avg_first in [true, false] {
            for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
                let text = src(avg_first);
                let mut p = pdparse::parse_patch(&text).expect("parses");
                p.compat = mode;
                // the chain order Pd's sort gives the two boxes (avg~ is node 1, lrshift~ node 2; instances 0 and 1)
                let order = crate::lower::delay::pd_dsp_order(&p).expect("modelled");
                let want: Vec<usize> = order
                    .iter()
                    .filter(|n| **n == 1 || **n == 2)
                    .map(|n| *n - 1)
                    .collect();
                assert_eq!(want.len(), 2, "{:?}", order);
                let ir = module_text(&text, mode).expect("lowers");
                let process = function(&ir, "pdlang_process");
                let got: Vec<usize> = process
                    .lines()
                    .filter(|l| l.contains("@pdlang_ext_perform("))
                    .map(|l| if l.contains("i32 0") { 0 } else { 1 })
                    .collect();
                assert_eq!(got, want, "avg~ first: {}, {:?}", avg_first, mode);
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
        let one = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 avg~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
        let none = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 avg~;\n#X obj 0 60 dac~;\n#X connect 0 0 2 0;\n";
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

    /// What a message into `avg~`'s inlet becomes: a bang, and a message of a type the build cannot know (a receive), is
    /// a call of the class's `bang` (one `pdlang_ext_call_f`); a float from a message box is the unit's constant signal
    /// (a `sig~`, no call); a symbol is refused naming the class.
    #[test]
    fn a_message_into_avg_is_a_call_a_constant_signal_or_a_refusal() {
        let src = |extra_box: &str| {
            format!("#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 avg~;\n#X obj 0 60 dac~;\n#X obj 0 90 print;\n{};\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 4 0 1 0;\n", extra_box)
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
            let e = module_text(&src("#X msg 0 120 symbol x"), mode).expect_err("refused");
            assert!(
                e.contains("into `avg~` (node 1) inlet 0") && e.contains("is not a float"),
                "{}",
                e
            );
        }
    }

    #[test]
    fn avg_and_peakamp_are_refused_in_hvcc_mode() {
        let hv = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 avg~;\n#X obj 0 60 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
        assert!(module_text(hv, CompatMode::Hvcc).is_err());
        let hv = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 peakamp~ 10;\n#X obj 0 60 print pk;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
        assert!(module_text(hv, CompatMode::Hvcc).is_err());
    }

    const PEAK: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 peakamp~ 10;\n#X obj 0 60 print pk;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";

    /// A clock the external sets from `perform` is read after the unit's call (`pdlang_ext_clock_take`), at the tick end
    /// `A` in the shim's time, and queued; the queue's firing of it calls `pdlang_ext_clock_fire_f`. A patch with no
    /// external clock calls none of them.
    #[test]
    fn the_clock_path_reads_the_shim_after_perform_and_fires_it_from_the_queue() {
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
            // the firing's target also sets the shim's time first, from the dispatched node's own time
            assert!(
                ir.matches("@pdlang_ext_set_systime(").count() >= 2,
                "{:?}",
                mode
            );
        }
        // `avg~` has no clock: none of it is emitted
        let avg = "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 440;\n#X obj 0 30 avg~;\n#X obj 0 60 print a;\n#X obj 0 90 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
        let ir = module_text(avg, CompatMode::Libpd).expect("lowers");
        for s in ["clock_take", "clock_fire_f", "set_systime"] {
            assert!(!ir.contains(s), "{}", s);
        }
    }
}
