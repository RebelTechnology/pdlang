//! A 32-bit target's module is lowered with that target's data layout (`crate::stamp_lowering_target`, set from
//! `compile::with_target`): the IR the lowering hands to the mid-end already has the wasm32 / thumbv7em triple and
//! data layout, and no `load` / `store` of a pointer claims the 8-byte alignment of LLVM's default layout. A native
//! module stays unstamped. And the soundfiler host-load helper's stack slots are static allocas of the entry block.
use crate::compile::{self, Abi, Request, Target};
use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::values::InstructionOpcode;
use pdlang_front::pdparse::{CompatMode, Precision};

/// hvcc mode, every receive a host entry: a loadbang message of a float and a symbol to `[s dog]`, received by
/// `[r dog]`: built on the run-time queue, whose atoms (`{ i32, float, ptr }`) hold a pointer.
const QUEUE: &str = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 3 dog;\n\
                     #X obj 10 70 s dog;\n#X obj 150 70 r dog;\n#X obj 150 100 print d;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";

/// libpd mode: two load-time `-resize` reads of one table, each a call of the host-load helper.
const LOADTWICE: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 t b b b;\n\
                         #N canvas 0 0 450 300 (subpatch) 0;\n#X array t 10 float 0;\n\
                         #X coords 0 1 10 -1 200 140 1 0 0;\n#X restore 20 80 graph;\n\
                         #X msg 20 110 read -resize ../snd/m16.wav t;\n#X msg 20 140 read -resize ../snd/s16.wav t;\n\
                         #X obj 20 170 soundfiler;\n#X obj 20 200 print frames;\n#X obj 20 230 print info;\n\
                         #X obj 20 260 array size t;\n#X obj 20 290 print size;\n#X connect 0 0 1 0;\n\
                         #X connect 1 2 3 0;\n#X connect 1 1 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n\
                         #X connect 5 0 6 0;\n#X connect 5 1 7 0;\n#X connect 1 0 8 0;\n#X connect 8 0 9 0;\n";

fn req<'a>(path: &'a str, text: &'a str, compat: CompatMode) -> Request<'a> {
    Request {
        path,
        text,
        compat,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host: false,
        precision: Precision::Double,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: pdlang_control::control::PD_DELAY_SLOTS_MAX,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: 1,
    }
}

/// The lowering's module for `target`, as `compile::build` returns it (no mid-end, no emit).
#[allow(clippy::result_large_err)]
fn lowered<'c>(ctx: &'c Context, target: Target, text: &str, compat: CompatMode) -> Module<'c> {
    compile::with_target(target, || {
        compile::build(
            ctx,
            &req("pdlayout.pd", text, compat),
            |_, _| -> Result<(), ()> { Ok(()) },
        )
    })
    .unwrap_or_else(|_| panic!("the probe builds for {target:?}"))
    .0
}

/// The data layout string the object for `target` is emitted with.
fn target_layout(target: Target) -> String {
    let (triple, cpu, features) = match target {
        Target::Wasm => ("wasm32-unknown-unknown", "generic", ""),
        Target::Arm => {
            let (c, f) = crate::arm_cpu_features(None).unwrap();
            (crate::ARM_TRIPLE, c, f)
        }
        Target::Native => unreachable!(),
    };
    crate::init_all_targets();
    let (_, tm) = crate::cross_target_machine(triple, cpu, features).unwrap();
    tm.get_target_data()
        .get_data_layout()
        .as_str()
        .to_string_lossy()
        .into_owned()
}

/// The IR lines that load or store a pointer with an 8-byte alignment.
fn ptr_align8(ir: &str) -> Vec<&str> {
    ir.lines()
        .filter(|l| {
            let l = l.trim_start();
            let ptr_access = l.starts_with("store ptr ") || l.contains(" = load ptr, ");
            ptr_access && l.ends_with(", align 8")
        })
        .collect()
}

#[test]
fn queue_module_has_the_32bit_layout_from_the_start() {
    for target in [Target::Wasm, Target::Arm] {
        let ctx = Context::create();
        let m = lowered(&ctx, target, QUEUE, CompatMode::Hvcc);
        let ir = m.print_to_string().to_string();
        let dl = target_layout(target);
        assert!(
            ir.contains(&format!("target datalayout = \"{dl}\"")),
            "{target:?}: the lowered module has no {dl} layout"
        );
        assert!(
            ir.contains("{ i32, float, ptr }"),
            "{target:?}: the probe builds no queue atoms"
        );
        let bad = ptr_align8(&ir);
        assert!(
            bad.is_empty(),
            "{target:?}: pointer accesses at align 8: {bad:?}"
        );
        if target == Target::Arm {
            // thumbv7em aligns an aggregate to 4 (`a:0:32`): no atom slot claims 8.
            let atom8: Vec<&str> = ir
                .lines()
                .filter(|l| {
                    l.contains("= alloca ") && l.contains("ptr }") && l.ends_with(", align 8")
                })
                .collect();
            assert!(atom8.is_empty(), "atom slots at align 8: {atom8:?}");
        }
    }
}

#[test]
fn native_module_stays_unstamped() {
    let ctx = Context::create();
    let ir = lowered(&ctx, Target::Native, QUEUE, CompatMode::Hvcc)
        .print_to_string()
        .to_string();
    assert!(
        !ir.contains("target datalayout"),
        "a native module got a data layout"
    );
    assert!(
        !ir.contains("target triple"),
        "a native module got a triple"
    );
}

#[test]
fn host_load_slots_are_entry_block_allocas() {
    let ctx = Context::create();
    let m = lowered(&ctx, Target::Native, LOADTWICE, CompatMode::Libpd);
    let ir = m.print_to_string().to_string();
    assert!(
        ir.contains("%hl0.tabs = alloca") && ir.contains("%hl1.res = alloca"),
        "the probe builds no host-load slots"
    );
    for f in m.get_functions() {
        for bb in f.get_basic_blocks().into_iter().skip(1) {
            let mut cur = bb.get_first_instruction();
            while let Some(i) = cur {
                assert!(
                    i.get_opcode() != InstructionOpcode::Alloca,
                    "{}: an alloca outside the entry block: {i:?}",
                    f.get_name().to_string_lossy(),
                );
                cur = i.get_next_instruction();
            }
        }
    }
}
