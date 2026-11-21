//! A C external's method call on the run-time queue ([`QStmt::ExtCall`], docs/DESIGN-externals.md 1.2 and 2.6).
//!
//! The call site builds the message's floats on the stack and calls the shim's `pdlang_ext_call_f(ud, outf, pr, inst,
//! method, argc, argv)`, where `ud` points at a three-word frame on the stack: the dispatch's `base`, the host's `pctx`
//! and the dispatch's `ts`. The shim runs the method; every `outlet_float` in it calls `outf`, an internal function of
//! this site that reads the frame and runs the arm of that outlet (the downstream of the outlet, as statements of the
//! dispatch with the sent float bound to the arm's parameter) before the method goes on, depth first as Pd's does. Every
//! `post` of the method calls `pr`, which hands the line to the host's print hook with the dispatch's print time.

use super::{entry_alloca, print_call_args, AddressSpace, FunctionValue, Linkage, QGen};
use inkwell::values::{BasicMetadataValueEnum, FloatValue, PointerValue};
use pdlang_control::control::{QExtArm, QV};
use std::collections::HashMap;

/// The label of the print a post of an external reaches the host's print hook with; its one atom is the line
/// (docs/DESIGN-compat.md `ext-post`). `harness/plibpd.py` reads the line back by this label.
const EXT_POST_LABEL: &str = "pdlang_post";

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
    /// messages go nowhere, as in Pd).
    fn ext_out_fn(&self, arms: &[QExtArm]) -> FunctionValue<'ctx> {
        let b = self.builder;
        let llctx = self.module.get_context();
        let (i32t, f32t) = (llctx.i32_type(), llctx.f32_type());
        let ptrt = llctx.ptr_type(AddressSpace::default());
        let f = self.ext_new_fn(
            "pdlang_q_xo",
            &[
                ptrt.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                ptrt.into(),
            ],
        );
        let saved = b.get_insert_block();
        let entry = llctx.append_basic_block(f, "entry");
        b.position_at_end(entry);
        let g = self.ext_cb_gen(f);
        let outlet = f.get_nth_param(2).unwrap().into_int_value();
        let argc = f.get_nth_param(4).unwrap().into_int_value();
        let argv = f.get_nth_param(5).unwrap().into_pointer_value();
        let done = llctx.append_basic_block(f, "done");
        for a in arms {
            let run = llctx.append_basic_block(f, "arm");
            let next = llctx.append_basic_block(f, "next");
            let o = b
                .build_int_compare(
                    inkwell::IntPredicate::EQ,
                    outlet,
                    i32t.const_int(a.outlet as u64, false),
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
            let both = b.build_and(o, n, "xo.m").unwrap();
            b.build_conditional_branch(both, run, next).unwrap();
            b.position_at_end(run);
            let mut loc: HashMap<u32, FloatValue<'ctx>> = HashMap::new();
            for i in 0..a.nfloats {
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

    /// Lower one [`QStmt::ExtCall`].
    pub(super) fn ext_call(
        &self,
        inst: u32,
        method: u32,
        args: &[QV],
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
        let call = self
            .module
            .get_function("pdlang_ext_call_f")
            .unwrap_or_else(|| {
                self.module.add_function(
                    "pdlang_ext_call_f",
                    i32t.fn_type(
                        &[
                            ptrt.into(),
                            ptrt.into(),
                            ptrt.into(),
                            i32t.into(),
                            i32t.into(),
                            i32t.into(),
                            ptrt.into(),
                        ],
                        false,
                    ),
                    Some(Linkage::External),
                )
            });
        let av: [BasicMetadataValueEnum<'ctx>; 7] = [
            fr.into(),
            out.as_global_value().as_pointer_value().into(),
            post.as_global_value().as_pointer_value().into(),
            i32t.const_int(inst as u64, false).into(),
            i32t.const_int(method as u64, false).into(),
            i32t.const_int(args.len() as u64, false).into(),
            argv.into(),
        ];
        b.build_call(call, &av, "x.call").unwrap();
    }
}
