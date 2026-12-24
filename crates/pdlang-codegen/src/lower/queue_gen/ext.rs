//! A C external's method call on the run-time queue ([`QStmt::ExtCall`], docs/DESIGN-externals.md 1.2 and 2.6).
//!
//! The call site builds the message's floats on the stack and calls the externals runtime's `pdlang_ext_call_f(ud, outf, pr, inst,
//! method, argc, argv)`, where `ud` points at a three-word frame on the stack: the dispatch's `base`, the host's `pctx`
//! and the dispatch's `ts`. The runtime runs the method; every `outlet_float` in it calls `outf`, an internal function of
//! this site that reads the frame and runs the arm of that outlet (the downstream of the outlet, as statements of the
//! dispatch with the sent floats bound to the arm's parameters, one per float of the message) before the method goes on,
//! depth first as Pd's does. Every
//! `post` of the method calls `pr`, which hands the line to the host's print hook with the dispatch's print time.
//! A call whose message holds a constant symbol (`pique`'s table names) calls `pdlang_ext_call_fs` instead, with one
//! more argument: a private constant array of a pointer per atom, null at a float and at a symbol its name, a private
//! constant C string (docs/DESIGN-externals.md 2.12). A call whose outlet sends messages under constant selectors
//! (`float2bits`' `mantissa`: arms of a selector, [`QExtArm::sel`]) calls `pdlang_ext_call_a`, the same arguments and
//! the symbol array (null for floats only), with the atom hook, which gets each message's selector as well
//! (docs/DESIGN-externals.md 2.13).

use super::{
    entry_alloca, pd_q_ins, print_call_args, qt_add, qt_load, qw, qwc, AddressSpace, Builder,
    FunctionValue, Linkage, Module, PointerValue, QGen, QLayout, QP_CUR,
};
use inkwell::basic_block::BasicBlock;
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FloatValue};
use pdlang_control::control::{ExtClass, QExtArm, QExtClock, QExtSel, EXT_CLOCK_METHOD, QV};
use pdlang_front::ids::OutletIdx;
use std::collections::HashMap;

/// The value names of [`bytes_eq`]'s compare of a shape arm's selector: (block, address, byte, compare).
const SEL_NAMES: [&str; 4] = ["xo.sel", "xo.sp", "xo.sc", "xo.se"];
/// The value names of [`bytes_eq`]'s compare of one of a shape arm's names ([`QExtArm::syms`]).
const NAME_NAMES: [&str; 4] = ["xo.nm", "xo.np", "xo.nc", "xo.ne"];

/// The inline compare of the NUL-terminated string at `p` with the constant `s` (no libc call, and no byte read past
/// the first that differs): from the block `from` (`at.0`), each byte of `s` and its NUL against `p`'s, the first
/// difference to `at.2`, a whole match to `at.1`; `names` the values' names ([`SEL_NAMES`]).
fn bytes_eq<'ctx>(
    b: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    p: PointerValue<'ctx>,
    s: &str,
    at: (BasicBlock<'ctx>, BasicBlock<'ctx>, BasicBlock<'ctx>),
    names: [&str; 4],
) {
    let llctx = f.get_type().get_context();
    let (i8t, i32t) = (llctx.i8_type(), llctx.i32_type());
    let (mut chk, ok, next) = at;
    for (i, byte) in s.bytes().chain(std::iter::once(0)).enumerate() {
        b.position_at_end(chk);
        // SAFETY: the bytes before `i` equal `s`'s, none of them NUL, so byte `i` is inside the runtime's
        // NUL-terminated string.
        let q =
            unsafe { b.build_in_bounds_gep(i8t, p, &[i32t.const_int(i as u64, false)], names[1]) }
                .unwrap();
        let c = b.build_load(i8t, q, names[2]).unwrap().into_int_value();
        let eq = b
            .build_int_compare(
                inkwell::IntPredicate::EQ,
                c,
                i8t.const_int(byte as u64, false),
                names[3],
            )
            .unwrap();
        chk = if byte == 0 {
            ok
        } else {
            llctx.append_basic_block(f, names[0])
        };
        b.build_conditional_branch(eq, chk, next).unwrap();
    }
}

/// The runtime's logical time, `pdlang_ext_set_systime(block, double units)`: `time` is a queue Pd time (the dispatched
/// node's `cur`, or the tick end `A` in `perform`), in the queue's own representation, converted to Pd time units; `blk`
/// the patch's externals block (`unit::ext::ext_block_in`).
pub(in crate::lower) fn set_systime<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    blk: PointerValue<'ctx>,
    lay: &QLayout,
    time: BasicValueEnum<'ctx>,
) {
    let llctx = module.get_context();
    let f64t = llctx.f64_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let units = match (time, lay.sc) {
        (BasicValueEnum::IntValue(t), Some(c)) => {
            let x = b.build_signed_int_to_float(t, f64t, "xt.f").unwrap();
            b.build_float_mul(
                x,
                f64t.const_float(1.0 / (1u64 << c.frac_bits) as f64),
                "xt.u",
            )
            .unwrap()
        }
        (t, _) => t.into_float_value(),
    };
    let f = module
        .get_function("pdlang_ext_set_systime")
        .unwrap_or_else(|| {
            module.add_function(
                "pdlang_ext_set_systime",
                llctx
                    .void_type()
                    .fn_type(&[ptrt.into(), f64t.into()], false),
                Some(Linkage::External),
            )
        });
    b.build_call(f, &[blk.into(), units.into()], "").unwrap();
}

/// Apply what instance `inst`'s call (or `perform`) did to its clocks to the queue, at queue Pd time `time`: for each of
/// the instance's `clocks` the runtime says whether the external set it (a delay in Pd time units) or unset it
/// (`pdlang_ext_clock_take`); a clock touched has its pending node taken off the list (Pd's `clock_set` and
/// `clock_unset` both unset first), and one that is set again queues a node `delay` later for the clock's target, whose
/// index plus one is kept in the clock's cell. `blk` is the patch's externals block, `base` the queue's. Builds blocks
/// in `f`, leaving the builder after them.
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn ext_clock_sync<'ctx>(
    module: &Module<'ctx>,
    b: &Builder<'ctx>,
    f: FunctionValue<'ctx>,
    blk: PointerValue<'ctx>,
    base: PointerValue<'ctx>,
    lay: &QLayout,
    clocks: &[&QExtClock],
    time: BasicValueEnum<'ctx>,
) {
    let llctx = module.get_context();
    let (i32t, f32t, f64t) = (llctx.i32_type(), llctx.f32_type(), llctx.f64_type());
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let take = module
        .get_function("pdlang_ext_clock_take")
        .unwrap_or_else(|| {
            module.add_function(
                "pdlang_ext_clock_take",
                f64t.fn_type(&[ptrt.into(), i32t.into(), i32t.into()], false),
                Some(Linkage::External),
            )
        });
    let unlink = module
        .get_function("pdlang_q_unlink")
        .expect("pdlang_q_unlink (a pd-mode queue)");
    for c in clocks {
        let r = b
            .build_call(
                take,
                &[
                    blk.into(),
                    i32t.const_int(c.inst as u64, false).into(),
                    i32t.const_int(c.clock as u64, false).into(),
                ],
                "xc.take",
            )
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("f64")
            .into_float_value();
        let touched = b
            .build_float_compare(
                inkwell::FloatPredicate::ONE,
                r,
                f64t.const_float(-1.0),
                "xc.touched",
            )
            .unwrap();
        let upd = llctx.append_basic_block(f, "xc.upd");
        let unl = llctx.append_basic_block(f, "xc.unlink");
        let off = llctx.append_basic_block(f, "xc.off");
        let ins = llctx.append_basic_block(f, "xc.ins");
        let next = llctx.append_basic_block(f, "xc.next");
        b.build_conditional_branch(touched, upd, next).unwrap();
        b.position_at_end(upd);
        let cp = qwc(b, base, lay.cw(c.cell.index()), "xc.cp");
        let cv = b
            .build_load(f32t, cp, "xc.cell")
            .unwrap()
            .into_float_value();
        let has = b
            .build_float_compare(
                inkwell::FloatPredicate::ONE,
                cv,
                f32t.const_float(0.0),
                "xc.has",
            )
            .unwrap();
        b.build_conditional_branch(has, unl, off).unwrap();
        b.position_at_end(unl);
        let k1 = b.build_float_to_unsigned_int(cv, i32t, "xc.k1").unwrap();
        let k = b
            .build_int_sub(k1, i32t.const_int(1, false), "xc.k")
            .unwrap();
        b.build_call(unlink, &[base.into(), k.into()], "").unwrap();
        b.build_unconditional_branch(off).unwrap();
        b.position_at_end(off);
        b.build_store(cp, f32t.const_float(0.0)).unwrap();
        let set = b
            .build_float_compare(
                inkwell::FloatPredicate::OGE,
                r,
                f64t.const_float(0.0),
                "xc.set",
            )
            .unwrap();
        b.build_conditional_branch(set, ins, next).unwrap();
        b.position_at_end(ins);
        let delay: BasicValueEnum<'ctx> = match lay.sc {
            Some(sc) => {
                let scaled = b
                    .build_float_mul(
                        r,
                        f64t.const_float((1u64 << sc.frac_bits) as f64),
                        "xc.units",
                    )
                    .unwrap();
                b.build_float_to_signed_int(scaled, llctx.i64_type(), "xc.d")
                    .unwrap()
                    .into()
            }
            None => r.into(),
        };
        let s = qt_add(b, time, delay, "xc.s");
        let kv = pd_q_ins(module, b, base, s);
        let tgi = b
            .build_int_add(i32t.const_int(lay.tg as u64, false), kv, "xc.tgi")
            .unwrap();
        b.build_store(
            qw(b, base, tgi, "xc.tgp"),
            i32t.const_int(c.target as u64, false),
        )
        .unwrap();
        let kv1 = b
            .build_int_add(kv, i32t.const_int(1, false), "xc.kv1")
            .unwrap();
        let kf = b.build_unsigned_int_to_float(kv1, f32t, "xc.kf").unwrap();
        b.build_store(cp, kf).unwrap();
        b.build_unconditional_branch(next).unwrap();
        b.position_at_end(next);
    }
}

/// The label of the print a post of an external reaches the host's print hook with; its one atom is the line
/// (docs/DESIGN-compat.md `ext-post`). `tests/tools/plibpd.py` reads the line back by this label.
const EXT_POST_LABEL: &str = "pdlang_post";

/// The runtime's post of a dropped message, `void pdlang_ext_shape_drop(block, i32 inst, i32 outlet)`: once per instance,
/// the line of the runtime's own drop of a non-float message (docs/DESIGN-compat.md `ext-outlet-shape`).
const EXT_SHAPE_DROP: &str = "pdlang_ext_shape_drop";

impl<'a, 'ctx> QGen<'a, 'ctx> {
    /// The frame `ud` of one call: `{ base, pctx, ts }`.
    fn ext_frame_ty(&self) -> inkwell::types::StructType<'ctx> {
        let llctx = self.module.get_context();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        llctx.struct_type(&[ptrt.into(), ptrt.into(), llctx.i32_type().into()], false)
    }

    /// A [`QGen`] for the callback function `f` whose first parameter is the frame `ud`.
    fn ext_cb_gen(&self, f: FunctionValue<'ctx>) -> QGen<'a, 'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let ud = f.get_nth_param(0).unwrap().into_pointer_value();
        let fr = self.ext_frame_ty();
        let ld = |i: u32, t: inkwell::types::BasicTypeEnum<'ctx>, nm: &str| {
            let p = b.build_struct_gep(fr, ud, i, nm).unwrap();
            b.build_load(t, p, nm).unwrap()
        };
        QGen {
            module: self.module,
            builder: b,
            f,
            base: ld(0, ptrt.into(), "xf.base").into_pointer_value(),
            pctx: ld(1, ptrt.into(), "xf.pctx").into_pointer_value(),
            ts: ld(2, llctx.i32_type().into(), "xf.ts").into_int_value(),
            pay: ptrt.const_null(),
            lay: self.lay.clone(),
            q: self.q,
            msk: self.msk,
            tfns: self.tfns,
            pfns: self.pfns,
            pd_cells: self.pd_cells,
            loops: Default::default(),
            reent: self.reent.clone(),
        }
    }

    /// A new internal function `void <prefix><n>(ptr ud, ..)`, `n` the first unused number.
    fn ext_new_fn(
        &self,
        prefix: &str,
        params: &[inkwell::types::BasicMetadataTypeEnum<'ctx>],
    ) -> FunctionValue<'ctx> {
        let voidt = self.module.get_context().void_type();
        let mut k = 0;
        while self
            .module
            .get_function(&format!("{}{}", prefix, k))
            .is_some()
        {
            k += 1;
        }
        self.module.add_function(
            &format!("{}{}", prefix, k),
            voidt.fn_type(params, false),
            Some(Linkage::Internal),
        )
    }

    /// The outlet hook of one call site: `void (ptr ud, i32 inst, i32 outlet, i32 mode, i32 argc, ptr argv)` running the
    /// arm whose outlet and float count match the message, if any (an outlet nothing is connected to has no arm: its
    /// messages go nowhere, as in Pd). A message from an outlet with an arm that matches none of them is dropped with
    /// the runtime's post ([`EXT_SHAPE_DROP`]). A call with an arm of a selector ([`QExtArm::sel`]) has the atom hook's
    /// signature instead, `void (ptr ud, i32 inst, i32 outlet, i32 mode, ptr sel, i32 argc, ptr argv, ptr syms)`
    /// (`pdlang_ext_call_a`): such an arm also compares the message's selector with its own, byte by byte against
    /// constants up to the terminating NUL (no libc call, and no byte read past the first that differs); an arm of no
    /// selector keeps its outlet and count test. Every arm of floats of such a call also needs a null `syms`: a message
    /// holding a symbol atom matches no such arm. An arm of names ([`QExtArm::syms`]) needs a non-null `syms` instead,
    /// and per atom a null entry at a float and, at a name, the entry's bytes the constant's (the same inline compare);
    /// a name's atom is bound to no local. A message no arm takes is dropped.
    fn ext_out_fn(&self, arms: &[QExtArm]) -> FunctionValue<'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let (i32t, f32t) = (llctx.i32_type(), llctx.f32_type());
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let shaped = arms.iter().any(|a| a.sel.is_some());
        let params: Vec<inkwell::types::BasicMetadataTypeEnum<'ctx>> = if shaped {
            vec![
                ptrt.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                ptrt.into(),
                i32t.into(),
                ptrt.into(),
                ptrt.into(),
            ]
        } else {
            vec![
                ptrt.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                ptrt.into(),
            ]
        };
        let f = self.ext_new_fn("pdlang_q_xo", &params);
        let saved = b.get_insert_block();
        let entry = llctx.append_basic_block(f, "entry");
        b.position_at_end(entry);
        let g = self.ext_cb_gen(f);
        let outlet = f.get_nth_param(2).unwrap().into_int_value();
        let (argc_at, argv_at) = if shaped { (5, 6) } else { (4, 5) };
        let argc = f.get_nth_param(argc_at).unwrap().into_int_value();
        let argv = f.get_nth_param(argv_at).unwrap().into_pointer_value();
        // every arm's shape is floats only: the runtime passes a symbol atom as float 0 with its name in `syms`, which
        // is null when no atom is a symbol, so a message holding a symbol matches no arm and takes the drop below
        let floats_only = shaped.then(|| {
            let syms = f.get_nth_param(7).unwrap().into_pointer_value();
            b.build_is_null(syms, "xo.ns").unwrap()
        });
        let done = llctx.append_basic_block(f, "done");
        for a in arms {
            let run = llctx.append_basic_block(f, "arm");
            let next = llctx.append_basic_block(f, "next");
            let o = b
                .build_int_compare(
                    inkwell::IntPredicate::EQ,
                    outlet,
                    i32t.const_int(a.outlet.index() as u64, false),
                    "xo.o",
                )
                .unwrap();
            let n = b
                .build_int_compare(
                    inkwell::IntPredicate::EQ,
                    argc,
                    i32t.const_int(a.nfloats as u64, false),
                    "xo.n",
                )
                .unwrap();
            let mut both = b.build_and(o, n, "xo.m").unwrap();
            if let (Some(ns), true) = (floats_only, a.syms.is_empty()) {
                both = b.build_and(both, ns, "xo.mn").unwrap();
            } else if let Some(ns) = floats_only {
                // an arm of names: `syms` is set, and its atoms are tested one by one below
                let nn = b.build_not(ns, "xo.nn").unwrap();
                both = b.build_and(both, nn, "xo.mn").unwrap();
            }
            // the names' tests, when the arm has them: they run after the outlet, count and selector tests
            let named = (!a.syms.is_empty()).then(|| llctx.append_basic_block(f, "xo.names"));
            let matched = named.unwrap_or(run);
            let mut given = None;
            if let Some(QExtSel::Given) = &a.sel {
                // any selector, no byte compared: its id by the search of the sorted index, a name the table lacks
                // to `next` (and so to the drop)
                let look = llctx.append_basic_block(f, "xo.look");
                b.build_conditional_branch(both, look, next).unwrap();
                b.position_at_end(look);
                let search = super::qsym_search(self.module, b, &self.q.syms);
                let sel = f.get_nth_param(4).unwrap().into_pointer_value();
                let id = b
                    .build_call(search, &[sel.into()], "xo.id")
                    .unwrap()
                    .try_as_basic_value()
                    .basic()
                    .expect("an i32")
                    .into_int_value();
                let hit = b
                    .build_int_compare(inkwell::IntPredicate::SGE, id, i32t.const_zero(), "xo.hit")
                    .unwrap();
                b.build_conditional_branch(hit, run, next).unwrap();
                given = Some(id);
            } else if let Some(QExtSel::Const(s)) = &a.sel {
                // the selector: each byte of `s` and its NUL against the message's, the first difference to `next`
                let chk = llctx.append_basic_block(f, "xo.sel");
                b.build_conditional_branch(both, chk, next).unwrap();
                let sel = f.get_nth_param(4).unwrap().into_pointer_value();
                bytes_eq(b, f, sel, s, (chk, matched, next), SEL_NAMES);
            } else {
                b.build_conditional_branch(both, matched, next).unwrap();
            }
            if let Some(mut at) = named {
                // per atom, the entry of `syms`: null at a float, at a name non-null and its bytes the constant's
                let syms = f.get_nth_param(7).unwrap().into_pointer_value();
                for (i, name) in a.syms.iter().enumerate() {
                    b.position_at_end(at);
                    // SAFETY: i < argc, which the match above checked, and `syms` holds argc entries.
                    let p = unsafe {
                        b.build_in_bounds_gep(
                            ptrt,
                            syms,
                            &[i32t.const_int(i as u64, false)],
                            "xo.yp",
                        )
                    }
                    .unwrap();
                    let e = b.build_load(ptrt, p, "xo.y").unwrap().into_pointer_value();
                    let null = b.build_is_null(e, "xo.yn").unwrap();
                    let last = i + 1 == a.syms.len();
                    let after = if last {
                        run
                    } else {
                        llctx.append_basic_block(f, "xo.names")
                    };
                    if let Some(s) = name {
                        let chk = llctx.append_basic_block(f, "xo.nm");
                        b.build_conditional_branch(null, next, chk).unwrap();
                        bytes_eq(b, f, e, s, (chk, after, next), NAME_NAMES);
                    } else {
                        b.build_conditional_branch(null, after, next).unwrap();
                    }
                    at = after;
                }
            }
            b.position_at_end(run);
            let mut loc: HashMap<u32, FloatValue<'ctx>> = HashMap::new();
            if let Some(id) = given {
                // the run-time selector's id, held as its f32 value (QAtom::Id)
                let v = b.build_unsigned_int_to_float(id, f32t, "xo.idf").unwrap();
                loc.insert(a.param, v);
            }
            // a name's atom is bound to no local: the arm sends the name itself
            for i in (0..a.nfloats).filter(|i| a.syms.get(*i as usize).is_none_or(Option::is_none))
            {
                // SAFETY: i < argc, which the match above checked.
                let p = unsafe {
                    b.build_in_bounds_gep(f32t, argv, &[i32t.const_int(i as u64, false)], "xo.ap")
                }
                .unwrap();
                let v = b.build_load(f32t, p, "xo.a").unwrap().into_float_value();
                loc.insert(a.param + i, v);
            }
            g.stmts(&a.body, &mut loc);
            if !g.terminated() {
                b.build_unconditional_branch(done).unwrap();
            }
            b.position_at_end(next);
        }
        let mut outlets: Vec<OutletIdx> = arms.iter().map(|a| a.outlet).collect();
        outlets.sort_unstable();
        outlets.dedup();
        if !outlets.is_empty() {
            // a message from an outlet with an arm that matches none of them: the runtime posts the drop
            // (`ext-outlet-shape`, once per instance)
            let mut has = None;
            for o in &outlets {
                let e = b
                    .build_int_compare(
                        inkwell::IntPredicate::EQ,
                        outlet,
                        i32t.const_int(o.index() as u64, false),
                        "xo.d",
                    )
                    .unwrap();
                has = Some(match has {
                    Some(h) => b.build_or(h, e, "xo.d").unwrap(),
                    None => e,
                });
            }
            let post = llctx.append_basic_block(f, "drop");
            b.build_conditional_branch(has.expect("an outlet"), post, done)
                .unwrap();
            b.position_at_end(post);
            let drop = self.module.get_function(EXT_SHAPE_DROP).unwrap_or_else(|| {
                self.module.add_function(
                    EXT_SHAPE_DROP,
                    llctx
                        .void_type()
                        .fn_type(&[ptrt.into(), i32t.into(), i32t.into()], false),
                    Some(Linkage::External),
                )
            });
            let blk = crate::lower::unit::ext::ext_block_in(self.module, b, g.pctx);
            let inst = f.get_nth_param(1).unwrap().into_int_value();
            b.build_call(drop, &[blk.into(), inst.into(), outlet.into()], "")
                .unwrap();
        }
        b.build_unconditional_branch(done).unwrap();
        b.position_at_end(done);
        b.build_return(None).unwrap();
        if let Some(s) = saved {
            b.position_at_end(s);
        }
        f
    }

    /// The post hook of every call site, `void (ptr ud, i32 level, ptr line)`: the line goes to the host's print hook as a
    /// print labelled [`EXT_POST_LABEL`] with the line as its one symbol atom, at the dispatch's print time. Built once
    /// per module.
    fn ext_print_fn(&self) -> FunctionValue<'ctx> {
        const NAME: &str = "pdlang_q_xpost";
        if let Some(f) = self.module.get_function(NAME) {
            return f;
        }
        let b = self.builder;
        let llctx = self.module.get_context();
        let (i32t, voidt) = (llctx.i32_type(), llctx.void_type());
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let f = self.module.add_function(
            NAME,
            voidt.fn_type(&[ptrt.into(), i32t.into(), ptrt.into()], false),
            Some(Linkage::Internal),
        );
        let saved = b.get_insert_block();
        b.position_at_end(llctx.append_basic_block(f, "entry"));
        let g = self.ext_cb_gen(f);
        let (hook, label, _, _) = print_call_args(self.module, EXT_POST_LABEL, &[]);
        let line = f.get_nth_param(2).unwrap().into_pointer_value();
        // one symbol atom (`pdlang_atom`: u32 type 2, f32, const char *s) holding the whole line
        let f32t = llctx.f32_type();
        let st_ty = llctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
        let atom = entry_alloca(b, st_ty, "xp.atom");
        for (i, v) in [
            i32t.const_int(2, false).into(),
            f32t.const_float(0.0).into(),
            line.into(),
        ]
        .into_iter()
        .enumerate()
        {
            let p = b.build_struct_gep(st_ty, atom, i as u32, "xp.f").unwrap();
            b.build_store::<inkwell::values::BasicValueEnum<'ctx>>(p, v)
                .unwrap();
        }
        b.build_call(
            hook,
            &[
                g.pctx.into(),
                label.into(),
                g.print_ts().into(),
                atom.into(),
                i32t.const_int(1, false).into(),
            ],
            "",
        )
        .unwrap();
        b.build_return(None).unwrap();
        if let Some(s) = saved {
            b.position_at_end(s);
        }
        f
    }

    /// A call site's private constant `[argc x ptr]` array of its atoms' names (`syms`): null at a float atom, at a
    /// symbol the address of the module's private constant C string of the name, one per distinct name.
    fn ext_sym_array(&self, syms: &[Option<String>]) -> PointerValue<'ctx> {
        let llctx = self.module.get_context();
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let ptrs: Vec<PointerValue<'ctx>> = syms
            .iter()
            .map(|s| match s {
                None => ptrt.const_null(),
                Some(name) => {
                    let key = format!("x.sym.{}", name);
                    let g = self.module.get_global(&key).unwrap_or_else(|| {
                        let text = llctx.const_string(name.as_bytes(), true);
                        let g = self.module.add_global(text.get_type(), None, &key);
                        g.set_initializer(&text);
                        g.set_constant(true);
                        g.set_linkage(Linkage::Private);
                        g.set_unnamed_addr(true);
                        g
                    });
                    g.as_pointer_value()
                }
            })
            .collect();
        let g = self
            .module
            .add_global(ptrt.array_type(ptrs.len() as u32), None, "x.syms");
        g.set_initializer(&ptrt.const_array(&ptrs));
        g.set_constant(true);
        g.set_linkage(Linkage::Private);
        g.as_pointer_value()
    }

    /// Lower one [`QStmt::ExtCall`].
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ext_call(
        &self,
        inst: u32,
        method: u32,
        args: &[QV],
        syms: &[Option<String>],
        arms: &[QExtArm],
        loc: &HashMap<u32, FloatValue<'ctx>>,
    ) {
        let b = self.builder;
        let llctx = self.module.get_context();
        let (i32t, f32t) = (llctx.i32_type(), llctx.f32_type());
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let fr_ty = self.ext_frame_ty();
        let fr = entry_alloca(b, fr_ty, "x.fr");
        let st = |i: u32, v: inkwell::values::BasicValueEnum<'ctx>| {
            let p = b.build_struct_gep(fr_ty, fr, i, "x.frp").unwrap();
            b.build_store(p, v).unwrap();
        };
        st(0, self.base.into());
        st(1, self.pctx.into());
        st(2, self.ts.into());
        let argv: PointerValue<'ctx> = if args.is_empty() {
            ptrt.const_null()
        } else {
            let aty = f32t.array_type(args.len() as u32);
            let arr = entry_alloca(b, aty, "x.args");
            for (i, a) in args.iter().enumerate() {
                let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                // SAFETY: i < args.len(), inside the alloca.
                let p = unsafe { b.build_in_bounds_gep(aty, arr, &idx, "x.ap") }.unwrap();
                b.build_store(p, self.v(a, loc)).unwrap();
            }
            arr
        };
        let out = self.ext_out_fn(arms);
        let post = self.ext_print_fn();
        // The runtime reads the dispatched node's Pd time, for every instance: a class with no clock may still read the
        // logical time (`clock_getlogicaltime`, `clock_gettimesince`). The instance's clocks: what the call does to
        // them is applied to the queue after it (a clock callback is no longer pending when it runs).
        let clocks: Vec<&QExtClock> = self
            .q
            .ext_clocks
            .iter()
            .filter(|c| c.inst == inst && c.clock != ExtClass::PERFORM_CLOCK)
            .collect();
        let perform = method == EXT_CLOCK_METHOD + ExtClass::PERFORM_CLOCK;
        let now: BasicValueEnum<'ctx> = qt_load(
            b,
            qwc(b, self.base, self.lay.pd + QP_CUR, "xc.curp"),
            &self.lay,
            "xc.cur",
        );
        let blk = crate::lower::unit::ext::ext_block_in(self.module, b, self.pctx);
        set_systime(self.module, b, blk, &self.lay, now);
        let cur: Option<BasicValueEnum<'ctx>> = (!clocks.is_empty()).then_some(now);
        if method >= EXT_CLOCK_METHOD {
            if let Some(c) = clocks.iter().find(|c| c.clock == method - EXT_CLOCK_METHOD) {
                let cp = qwc(b, self.base, self.lay.cw(c.cell.index()), "xc.cp");
                b.build_store(cp, f32t.const_float(0.0)).unwrap();
            }
        }
        let ptr_args = |extra: &[BasicMetadataValueEnum<'ctx>]| {
            let mut v: Vec<BasicMetadataValueEnum<'ctx>> = vec![
                blk.into(),
                fr.into(),
                out.as_global_value().as_pointer_value().into(),
                post.as_global_value().as_pointer_value().into(),
            ];
            v.extend_from_slice(extra);
            v
        };
        if perform {
            // the instance's perform target ([`ExtClass::PERFORM_CLOCK`]): its perform routine with the outlet hook,
            // whose messages run the arms at once (unit/ext.rs `emit_perform`)
            let call = self
                .module
                .get_function("pdlang_ext_perform_f")
                .unwrap_or_else(|| {
                    self.module.add_function(
                        "pdlang_ext_perform_f",
                        llctx
                            .void_type()
                            .fn_type(&[ptrt.into(), ptrt.into(), ptrt.into(), i32t.into()], false),
                        Some(Linkage::External),
                    )
                });
            let av: Vec<BasicMetadataValueEnum<'ctx>> = vec![
                blk.into(),
                fr.into(),
                out.as_global_value().as_pointer_value().into(),
                i32t.const_int(inst as u64, false).into(),
            ];
            b.build_call(call, &av, "").unwrap();
        } else if method >= EXT_CLOCK_METHOD {
            // a clock whose callback sends messages matched by their selector fires on the atom hook, as a call does
            let name = if arms.iter().any(|a| a.sel.is_some()) {
                "pdlang_ext_clock_fire_a"
            } else {
                "pdlang_ext_clock_fire_f"
            };
            let call = self.module.get_function(name).unwrap_or_else(|| {
                self.module.add_function(
                    name,
                    i32t.fn_type(
                        &[
                            ptrt.into(),
                            ptrt.into(),
                            ptrt.into(),
                            ptrt.into(),
                            i32t.into(),
                            i32t.into(),
                        ],
                        false,
                    ),
                    Some(Linkage::External),
                )
            });
            let av = ptr_args(&[
                i32t.const_int(inst as u64, false).into(),
                i32t.const_int((method - EXT_CLOCK_METHOD) as u64, false)
                    .into(),
            ]);
            b.build_call(call, &av, "x.fire").unwrap();
        } else {
            // a call with a symbol atom passes beside its floats a private constant array of one pointer per atom: null
            // at a float, else the module's one constant C string of the name (`pdlang_ext_call_fs`, docs/DESIGN-externals.md 2.12)
            let sym_arr = syms
                .iter()
                .any(Option::is_some)
                .then(|| self.ext_sym_array(syms));
            // a call with an arm of a selector runs on the atom hook (`pdlang_ext_call_a`, docs/DESIGN-externals.md
            // 2.13), its symbol array passed as `_call_fs` passes it (null for a call of floats only)
            let shaped = arms.iter().any(|a| a.sel.is_some());
            let name = if shaped {
                "pdlang_ext_call_a"
            } else if sym_arr.is_some() {
                "pdlang_ext_call_fs"
            } else {
                "pdlang_ext_call_f"
            };
            let sym_arr = if shaped {
                Some(sym_arr.unwrap_or_else(|| ptrt.const_null()))
            } else {
                sym_arr
            };
            let mut params: Vec<inkwell::types::BasicMetadataTypeEnum<'ctx>> = vec![
                ptrt.into(),
                ptrt.into(),
                ptrt.into(),
                ptrt.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                ptrt.into(),
            ];
            if sym_arr.is_some() {
                params.push(ptrt.into());
            }
            let call = self.module.get_function(name).unwrap_or_else(|| {
                self.module.add_function(
                    name,
                    i32t.fn_type(&params, false),
                    Some(Linkage::External),
                )
            });
            let mut extra: Vec<BasicMetadataValueEnum<'ctx>> = vec![
                i32t.const_int(inst as u64, false).into(),
                i32t.const_int(method as u64, false).into(),
                i32t.const_int(args.len() as u64, false).into(),
                argv.into(),
            ];
            if let Some(s) = sym_arr {
                extra.push(s.into());
            }
            let av = ptr_args(&extra);
            b.build_call(call, &av, "x.call").unwrap();
        }
        if let Some(t) = cur {
            ext_clock_sync(
                self.module,
                b,
                self.f,
                blk,
                self.base,
                &self.lay,
                &clocks,
                t,
            );
        }
    }
}

/// The outlet hook's fall-through: the runtime's post for a message no arm of its outlet takes, none for an outlet
/// with no arm.
#[cfg(test)]
#[path = "ext_tests.rs"]
mod ext_tests;

#[cfg(test)]
mod tests {
    use inkwell::context::Context;
    use pdlang_control::control::ExtClass;
    use pdlang_front::pdparse::{self, CompatMode};

    /// `pfxaccum`: a control class with no clock (`crates/pdlang-control/testdata/extpath/fixtures/`).
    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/pdlang-control/testdata/extpath/fixtures"
    );

    /// A `metro` banging a clockless control external whose outlet prints.
    const ACCUM: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X obj 0 30 metro 25;\n#X obj 0 60 pfxaccum;\n\
#X obj 0 90 print a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";

    /// Every method call of an external sets the runtime's logical time first, from the dispatched node's time, also
    /// for an instance with no clock: a class may read the time without one (`clock_getlogicaltime`).
    #[test]
    fn a_clockless_externals_call_sets_the_runtimes_time_first() {
        ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxaccum"]).expect("the fixture loads");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let ctx = Context::create();
            let mut p = pdparse::parse_patch(ACCUM).expect("parses");
            p.compat = mode;
            let ir = crate::lower::build_ctx_module_from_graph_opts(
                &ctx,
                "t",
                &p,
                None,
                crate::lower::DEFAULT_MAX_SR,
            )
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .print_to_string()
            .to_string();
            let calls = ir.matches("call i32 @pdlang_ext_call_f(").count();
            assert!(calls >= 1, "{:?}\n{}", mode, ir);
            assert!(!ir.contains("@pdlang_ext_clock_take("), "{:?}", mode);
            // each call's own `set_systime` comes before it in the same function
            for (at, _) in ir.match_indices("call i32 @pdlang_ext_call_f(") {
                let head = &ir[..at];
                let fn_start = head.rfind("\ndefine ").expect("in a function");
                assert!(
                    head[fn_start..].contains("call void @pdlang_ext_set_systime("),
                    "{:?}\n{}",
                    mode,
                    ir
                );
            }
            assert!(
                ir.matches("call void @pdlang_ext_set_systime(").count() >= calls,
                "{:?}",
                mode
            );
        }
    }
}
