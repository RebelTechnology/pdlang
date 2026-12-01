//! The full-tick path of a tick run (`emit_block_loop`): a run of the pd modes' tick-run loop never crosses a tick, and
//! its trip, `umin(64 - pos, n - i)`, is opaque to the optimiser, which then neither unrolls the per-sample body nor
//! folds its address inductions (a Cortex-M7 `lop~` run took 13 instructions a sample, hvcc mode's plain `i < n` loop
//! 7.75). A run that starts at a tick start with a whole tick left in the host call holds exactly 64 samples, so the
//! body runs there in a loop whose bound is the run's first sample + 64, a constant trip count the optimiser unrolls;
//! every other run (a host call's last, part tick, or a pdlang-mode run a host message cuts) runs a copy of the body
//! with the run's own end, as before. Both copies compute the same samples in the same order: output is unchanged.

use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::llvm_sys::core;
use inkwell::llvm_sys::prelude::{LLVMBasicBlockRef, LLVMValueRef};
use inkwell::values::{AsValueRef, FunctionValue, InstructionOpcode, InstructionValue, IntValue};
use inkwell::IntPredicate;
use std::collections::{HashMap, HashSet};

/// A body larger than this (instructions, as the lowering emits them) keeps the one loop: the optimiser's partial
/// unroll leaves a body this large whole on a Cortex-M, so the full path saves little more than the loop's own
/// overhead, a small part of such a sample, and the copy doubles the body's code. Measured on the loop census probes
/// (`harness/loop_census.py --receives device`, M7 and M4): bodies of 20-102 instructions ran 4-50% fewer
/// instructions a sample, the 137 of a `vcf~` 1-2% more.
pub(super) const FULL_RUN_MAX_INSTS: usize = 120;

/// The run's blocks: the body's, the loop's entry and latch, and where it goes after the run.
pub(super) struct TickRun<'ctx> {
    /// The block whose terminator is the unconditional branch into the body (`i.body`).
    pub(super) entry: BasicBlock<'ctx>,
    pub(super) body: BasicBlock<'ctx>,
    /// The latch's compare, `i.next <u <the run's end>`: its operand 1 is the end.
    pub(super) more: IntValue<'ctx>,
    /// The block the latch leaves the run for.
    pub(super) after: BasicBlock<'ctx>,
    /// The run's first sample and its end.
    pub(super) first: IntValue<'ctx>,
    pub(super) end: IntValue<'ctx>,
}

fn succs(bb: BasicBlock<'_>) -> Vec<BasicBlock<'_>> {
    let Some(t) = bb.get_terminator() else {
        return Vec::new();
    };
    t.get_operands()
        .flatten()
        .filter_map(|o| match o {
            inkwell::values::Operand::Block(b) => Some(b),
            _ => None,
        })
        .collect()
}

/// The body's blocks in function order (every block the body reaches before the latch leaves it), or `None` when
/// the body does not have the one shape the copy handles: closed but for the latch's exit, entered only at its first
/// block, from the run's entry and its own latch, no value of it used outside it, and at most `FULL_RUN_MAX_INSTS`
/// instructions.
fn body_blocks<'ctx>(
    func: FunctionValue<'ctx>,
    r: &TickRun<'ctx>,
) -> Option<Vec<BasicBlock<'ctx>>> {
    let mut seen: HashSet<BasicBlock> = HashSet::new();
    let mut work = vec![r.body];
    while let Some(b) = work.pop() {
        if b == r.after || !seen.insert(b) {
            continue;
        }
        if b == r.entry {
            return None;
        }
        work.extend(succs(b));
    }
    let blocks: Vec<BasicBlock> = func
        .get_basic_block_iter()
        .filter(|b| seen.contains(b))
        .collect();
    let n: usize = blocks.iter().map(|b| b.get_instructions().count()).sum();
    if n > FULL_RUN_MAX_INSTS {
        return None;
    }
    let inside = |u: LLVMValueRef, entry_ok: bool| -> bool {
        // SAFETY: `u` is a live user of a value of this function.
        unsafe {
            if core::LLVMIsAInstruction(u).is_null() {
                return false;
            }
            let p = core::LLVMGetInstructionParent(u);
            blocks.iter().any(|b| b.as_mut_ptr() == p) || (entry_ok && r.entry.as_mut_ptr() == p)
        }
    };
    let users = |v: LLVMValueRef| -> Vec<LLVMValueRef> {
        let mut out = Vec::new();
        // SAFETY: walks the use list of a live value.
        unsafe {
            let mut u = core::LLVMGetFirstUse(v);
            while !u.is_null() {
                out.push(core::LLVMGetUser(u));
                u = core::LLVMGetNextUse(u);
            }
        }
        out
    };
    for b in &blocks {
        // SAFETY: a block of this function as a value.
        let bv = unsafe { core::LLVMBasicBlockAsValue(b.as_mut_ptr()) };
        let entry_ok = *b == r.body;
        if !users(bv).into_iter().all(|u| inside(u, entry_ok)) {
            return None;
        }
        for i in b.get_instructions() {
            if !users(i.as_value_ref())
                .into_iter()
                .all(|u| inside(u, false))
            {
                return None;
            }
        }
    }
    Some(blocks)
}

fn name_of(v: LLVMValueRef) -> String {
    let mut len = 0usize;
    // SAFETY: a live value's name, `len` bytes.
    unsafe {
        let p = core::LLVMGetValueName2(v, &mut len);
        if p.is_null() || len == 0 {
            return String::new();
        }
        String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, len)).into_owned()
    }
}

/// Splits the run `r` into its full-tick path and its part path (module doc). Leaves the builder's position
/// unspecified. Returns whether it split (a body of another shape keeps the one loop).
pub(super) fn split_full_tick_run<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    r: &TickRun<'ctx>,
) -> bool {
    let Some(term) = r.entry.get_terminator() else {
        return false;
    };
    let into_body = term.get_opcode() == InstructionOpcode::UncondBr && succs(r.entry) == [r.body];
    if !into_body {
        return false;
    }
    let Some(more) = inkwell::values::BasicValue::as_instruction_value(&r.more) else {
        return false;
    };
    let Some(blocks) = body_blocks(func, r) else {
        return false;
    };
    let i32t = ctx.i32_type();
    // The part path: a copy of every body block, its values and branches remapped to the copy's.
    let mut bmap: HashMap<LLVMBasicBlockRef, LLVMBasicBlockRef> = HashMap::new();
    let mut vmap: HashMap<LLVMValueRef, LLVMValueRef> = HashMap::new();
    let mut copies: Vec<(BasicBlock, BasicBlock)> = Vec::new();
    for b in &blocks {
        let nm = format!("{}.part", b.get_name().to_string_lossy());
        let c = ctx.append_basic_block(func, &nm);
        bmap.insert(b.as_mut_ptr(), c.as_mut_ptr());
        copies.push((*b, c));
    }
    let mut phis: Vec<(InstructionValue, inkwell::values::PhiValue)> = Vec::new();
    let mut insts: Vec<InstructionValue> = Vec::new();
    for (b, c) in &copies {
        builder.position_at_end(*c);
        for i in b.get_instructions() {
            let nm = name_of(i.as_value_ref());
            let nm = if nm.is_empty() {
                nm
            } else {
                format!("{}.part", nm)
            };
            if i.get_opcode() == InstructionOpcode::Phi {
                let ty = inkwell::types::BasicTypeEnum::try_from(i.get_type())
                    .expect("a phi of a basic type");
                let p = builder.build_phi(ty, &nm).unwrap();
                vmap.insert(i.as_value_ref(), p.as_value_ref());
                phis.push((i, p));
            } else {
                let k = i.explicit_clone();
                if nm.is_empty() {
                    builder.insert_instruction(&k, None);
                } else {
                    builder.insert_instruction(&k, Some(&nm));
                }
                vmap.insert(i.as_value_ref(), k.as_value_ref());
                insts.push(k);
            }
        }
    }
    for k in &insts {
        for n in 0..k.get_num_operands() {
            // SAFETY: operands of a live instruction of this function, replaced by values of the same type (a copy
            // of a body value, a copy of a body block).
            unsafe {
                let o = core::LLVMGetOperand(k.as_value_ref(), n);
                if o.is_null() {
                    continue;
                }
                if core::LLVMValueIsBasicBlock(o) != 0 {
                    if let Some(c) = bmap.get(&core::LLVMValueAsBasicBlock(o)) {
                        core::LLVMSetOperand(k.as_value_ref(), n, core::LLVMBasicBlockAsValue(*c));
                    }
                } else if let Some(c) = vmap.get(&o) {
                    core::LLVMSetOperand(k.as_value_ref(), n, *c);
                }
            }
        }
    }
    for (i, p) in &phis {
        let ph: inkwell::values::PhiValue = (*i).try_into().expect("a phi");
        for (v, b) in ph.get_incomings() {
            let v2 = vmap
                .get(&v.as_value_ref())
                .copied()
                .unwrap_or(v.as_value_ref());
            let b2 = bmap.get(&b.as_mut_ptr()).copied().unwrap_or(b.as_mut_ptr());
            // SAFETY: one incoming (a value of the phi's type, a block of this function) added to a live phi.
            unsafe {
                let mut vs = [v2];
                let mut bs = [b2];
                core::LLVMAddIncoming(p.as_value_ref(), vs.as_mut_ptr(), bs.as_mut_ptr(), 1);
            }
        }
    }
    // The full path: the body itself, leaving once the next sample is the run's first + 64. An `ne` exit, whose trip
    // count the optimiser derives exactly (64) with no proof that the bound does not wrap: the bound shares its value
    // with the run end's own `first + 64`, which carries no `nuw`.
    builder.position_before(&term);
    let full_end = builder
        .build_int_add(r.first, i32t.const_int(64, false), "tr.fend")
        .unwrap();
    let len = builder.build_int_sub(r.end, r.first, "tr.flen").unwrap();
    let full = builder
        .build_int_compare(IntPredicate::EQ, len, i32t.const_int(64, false), "tr.full")
        .unwrap();
    let part = copies[blocks
        .iter()
        .position(|b| *b == r.body)
        .expect("the body's first block")]
    .1;
    builder
        .build_conditional_branch(full, r.body, part)
        .unwrap();
    term.erase_from_basic_block();
    let Some(br) = more.get_parent().and_then(|b| b.get_terminator()) else {
        unreachable!("the latch compare's block ends in its branch");
    };
    let Some(inkwell::values::Operand::Value(next)) = more.get_operand(0) else {
        unreachable!("the latch compare reads the next sample");
    };
    builder.position_before(&br);
    let fmore = builder
        .build_int_compare(
            IntPredicate::NE,
            next.into_int_value(),
            full_end,
            "tr.fmore",
        )
        .unwrap();
    br.set_operand(0, fmore);
    more.erase_from_basic_block();
    true
}
