//! The C externals runtime linked into a patch's object ([`write_object`], [`with_extrt`]): an object of a patch
//! with externals defines the runtime, each definition in its COMDAT group `pdlang_extrt_<ABI>.<name>` (on ELF in
//! its own section too); a patch without externals, and a Mach-O target, are written as they were.

use super::*;
use crate::init_all_targets;
use inkwell::targets::{CodeModel, RelocMode, Target as LlvmTarget, TargetTriple};
use inkwell::OptimizationLevel;

const P250: &str = include_str!("../../../../tests/patches/externals/p250_e_lrshiftbob.pd");
const TONE: &str = include_str!("../../testdata/devlink/pdevlink_tone.pd");

fn req<'a>(path: &'a str, text: &'a str) -> Request<'a> {
    Request {
        path,
        text,
        compat: CompatMode::Pdlang,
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
        max_pending_messages: 64,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: 1,
    }
}

fn built<'c>(ctx: &'c Context, path: &str, text: &str) -> Module<'c> {
    build(ctx, &req(path, text), |_, _| -> Result<(), ()> { Ok(()) })
        .ok()
        .expect("the patch builds")
        .0
}

/// The runtime each target's object carries, `None` when pdlang was built without it.
fn runtime_of(target: Target) -> Option<&'static [u8]> {
    match target {
        Target::Native => pdlang_extrt::NATIVE,
        Target::Wasm => pdlang_extrt::WASM32,
        Target::Arm => pdlang_extrt::THUMBV7EM,
    }
}

fn emitted(m: &Module, target: Target, what: &str) -> Vec<u8> {
    let out = std::env::temp_dir().join(format!("pdlang_extrt_{}_{}.o", std::process::id(), what));
    emit_object(m, target, &out, 2, None).expect("emit");
    let obj = std::fs::read(&out).expect("object written");
    let _ = std::fs::remove_file(&out);
    obj
}

/// An ELF object's COMDAT groups (signature, member section names) and its defined symbols' names.
fn elf_groups(o: &[u8]) -> (Vec<(String, Vec<String>)>, Vec<String>) {
    assert_eq!(&o[..4], b"\x7fELF");
    let wide = o[4] == 2;
    let u16_at = |i: usize| u16::from_le_bytes([o[i], o[i + 1]]) as usize;
    let u32_at = |i: usize| u32::from_le_bytes(o[i..i + 4].try_into().unwrap()) as usize;
    let word = |i: usize| {
        if wide {
            u64::from_le_bytes(o[i..i + 8].try_into().unwrap()) as usize
        } else {
            u32_at(i)
        }
    };
    let (shoff, shnum, shstrndx) = if wide {
        (word(0x28), u16_at(0x3C), u16_at(0x3E))
    } else {
        (word(0x20), u16_at(0x30), u16_at(0x32))
    };
    let shsize = if wide { 64 } else { 40 };
    // (name offset, type, file offset, size, link, info) of section i
    let sh = |i: usize| {
        let h = shoff + i * shsize;
        if wide {
            (
                u32_at(h),
                u32_at(h + 4),
                word(h + 24),
                word(h + 32),
                u32_at(h + 40),
                u32_at(h + 44),
            )
        } else {
            (
                u32_at(h),
                u32_at(h + 4),
                word(h + 16),
                word(h + 20),
                u32_at(h + 24),
                u32_at(h + 28),
            )
        }
    };
    let cstr = |at: usize| {
        let end = o[at..].iter().position(|&b| b == 0).unwrap();
        String::from_utf8_lossy(&o[at..at + end]).to_string()
    };
    let names = sh(shstrndx).2;
    let sec_name = |i: usize| cstr(names + sh(i).0);
    let symsize = if wide { 24 } else { 16 };
    let sym = |tab: usize, k: usize| {
        let (_, _, off, _, strtab, _) = sh(tab);
        let s = off + k * symsize;
        let shndx = if wide { u16_at(s + 6) } else { u16_at(s + 14) };
        (cstr(sh(strtab).2 + u32_at(s)), shndx)
    };
    let mut groups = Vec::new();
    let mut defined = Vec::new();
    for i in 0..shnum {
        let (_, ty, off, size, link, info) = sh(i);
        if ty == 17 {
            let members = (1..size / 4)
                .map(|k| sec_name(u32_at(off + 4 * k)))
                .collect();
            groups.push((sym(link, info).0, members));
        } else if ty == 2 {
            for k in 0..size / symsize {
                let (n, shndx) = sym(i, k);
                if shndx != 0 {
                    defined.push(n);
                }
            }
        }
    }
    (groups, defined)
}

/// p250_e_lrshiftbob's object (lrshift~, bob~) defines `gensym` in its group `pdlang_extrt_<ABI>.gensym` and its
/// section `.text.gensym` on native and thumbv7em, in its group on wasm32; the linked module resolves every
/// `pdlang_ext_*` / `pdlang_extrt_*` the patch imports, and the module given to the emit is left unchanged.
#[test]
fn an_object_with_externals_defines_the_runtime_in_its_groups() {
    init_all_targets();
    let group = format!("pdlang_extrt_{}.gensym", pdlang_extrt::ABI);
    let mut checked = 0;
    for target in [Target::Native, Target::Wasm, Target::Arm] {
        if runtime_of(target).is_none() {
            eprintln!(
                "{:?}: pdlang was built without its externals runtime",
                target
            );
            continue;
        }
        let ctx = Context::create();
        let m = built(&ctx, "p250_e_lrshiftbob.pd", P250);
        assert!(imports_extrt(&m));
        let obj = emitted(&m, target, &format!("p250_{:?}", target));
        assert!(
            m.get_function("gensym").is_none(),
            "{:?}: the runtime was linked into the module given",
            target
        );
        assert!(
            obj.windows(group.len()).any(|w| w == group.as_bytes()),
            "{:?}: the object names no group {}",
            target,
            group
        );
        if target != Target::Wasm {
            let (groups, defined) = elf_groups(&obj);
            let g = groups
                .iter()
                .find(|(s, _)| *s == group)
                .expect("the gensym group");
            // with its relocations (and on thumbv7em its unwind entry)
            assert!(
                g.1.iter().any(|s| s == ".text.gensym"),
                "{:?}: {:?}",
                target,
                g.1
            );
            assert!(
                defined.iter().any(|n| n == "gensym"),
                "{:?}: gensym undefined",
                target
            );
            assert!(groups.len() > 100, "{:?}: {} groups", target, groups.len());
            assert!(
                groups
                    .iter()
                    .all(|(s, _)| s.starts_with(&format!("pdlang_extrt_{}.", pdlang_extrt::ABI))),
                "{:?}: a group not of the runtime",
                target
            );
        }

        // the module the object was written from
        let tm = target_machine_of(target);
        let linked = with_extrt(&m, &tm).expect("links").expect("a runtime");
        let gensym = linked.get_function("gensym").expect("gensym");
        assert!(!gensym.as_global_value().is_declaration());
        let want = linked.get_or_insert_comdat(&group);
        assert_eq!(
            gensym
                .as_global_value()
                .get_comdat()
                .map(|c| c.as_mut_ptr()),
            Some(want.as_mut_ptr())
        );
        let open: Vec<String> = linked
            .get_functions()
            .filter(|f| f.as_global_value().is_declaration())
            .map(|f| f.get_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("pdlang_ext"))
            .collect();
        assert!(open.is_empty(), "{:?}: still imported: {:?}", target, open);
        checked += 1;
    }
    eprintln!("{} target(s) checked", checked);
}

/// The TargetMachine [`emit_object`] writes `target` with (CPU defaults).
fn target_machine_of(target: Target) -> TargetMachine {
    let (triple, cpu, features, reloc) = match target {
        Target::Native => {
            let (c, f) = crate::native_cpu_features(None);
            (TargetMachine::get_default_triple(), c, f, RelocMode::PIC)
        }
        Target::Wasm => (
            TargetMachine::normalize_triple(&TargetTriple::create("wasm32-unknown-unknown")),
            "generic".into(),
            String::new(),
            RelocMode::Static,
        ),
        Target::Arm => (
            TargetMachine::normalize_triple(&TargetTriple::create(crate::ARM_TRIPLE)),
            crate::ARM_CPU.into(),
            crate::ARM_FEATURES.into(),
            RelocMode::Static,
        ),
    };
    LlvmTarget::from_triple(&triple)
        .unwrap()
        .create_target_machine(
            &triple,
            &cpu,
            &features,
            OptimizationLevel::Default,
            reloc,
            CodeModel::Default,
        )
        .unwrap()
}

/// A patch without externals imports no runtime: [`with_extrt`] leaves it, and [`write_object`] writes the bytes the
/// TargetMachine writes for the module itself, on each target (each from a module of its own: the code generator
/// changes the module it writes). Both writes run in one [`codegen_scope`]: the plain `write_to_file` outside it would
/// read LLVM's process-wide jump-table option while another test's scope of another target has it set.
#[test]
fn an_object_without_externals_is_written_as_it_was() {
    init_all_targets();
    for target in [Target::Native, Target::Wasm, Target::Arm] {
        let ctx = Context::create();
        let m = built(&ctx, "pdevlink_tone.pd", TONE);
        let m2 = built(&ctx, "pdevlink_tone.pd", TONE);
        assert!(!imports_extrt(&m));
        let tm = target_machine_of(target);
        assert!(with_extrt(&m, &tm).unwrap().is_none());
        let dir = std::env::temp_dir();
        let pid = std::process::id();
        let a = dir.join(format!("pdlang_extrt_tone_{}_{:?}_a.o", pid, target));
        let b = dir.join(format!("pdlang_extrt_tone_{}_{:?}_b.o", pid, target));
        codegen_scope(target == Target::Wasm, || {
            write_object(&m, &tm, &a).unwrap();
            tm.write_to_file(&m2, FileType::Object, &b).unwrap();
        });
        let (x, y) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
        let _ = (std::fs::remove_file(&a), std::fs::remove_file(&b));
        assert!(x == y, "{:?}: the objects differ", target);
    }
}

/// A Mach-O target has no COMDAT, so its object carries no runtime (LLVM refuses a grouped module for it).
#[test]
fn a_macho_object_carries_no_runtime() {
    init_all_targets();
    let ctx = Context::create();
    let m = built(&ctx, "p250_e_lrshiftbob.pd", P250);
    let triple = TargetTriple::create("x86_64-apple-macosx");
    let tm = LlvmTarget::from_triple(&triple)
        .unwrap()
        .create_target_machine(
            &triple,
            "x86-64",
            "",
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .unwrap();
    assert!(with_extrt(&m, &tm).unwrap().is_none());
}

fn emitted_with(m: &Module, target: Target, extrt: ExtrtMode, what: &str) -> Vec<u8> {
    let out = std::env::temp_dir().join(format!("pdlang_extrt_{}_{}.o", std::process::id(), what));
    emit_object_with(m, target, &out, 2, None, extrt).expect("emit");
    let obj = std::fs::read(&out).expect("object written");
    let _ = std::fs::remove_file(&out);
    obj
}

/// [`ExtrtMode::External`]: p250_e_lrshiftbob's object imports the runtime on every target, as an object of a pdlang
/// built without it does: no group, no `gensym` or `pdlang_extrt_abi_<ABI>` defined, `pdlang_ext_start_block` named
/// and left undefined. [`ExtrtMode::Embed`] and [`ExtrtMode::Auto`] define it where pdlang has the runtime.
#[test]
fn extrt_external_imports_the_runtime_and_embed_is_the_default() {
    init_all_targets();
    let group = format!("pdlang_extrt_{}.", pdlang_extrt::ABI);
    let abi = format!("pdlang_extrt_abi_{}", pdlang_extrt::ABI);
    for target in [Target::Native, Target::Wasm, Target::Arm] {
        let ctx = Context::create();
        let m = built(&ctx, "p250_e_lrshiftbob.pd", P250);
        let tag = format!("p250x_{:?}", target);
        let obj = emitted_with(&m, target, ExtrtMode::External, &tag);
        let named = |s: &str| obj.windows(s.len()).any(|w| w == s.as_bytes());
        assert!(!named(&group), "{:?}: a runtime group", target);
        assert!(named("pdlang_ext_start_block"), "{:?}", target);
        if target != Target::Wasm {
            let (groups, defined) = elf_groups(&obj);
            assert!(groups.is_empty(), "{:?}: {} groups", target, groups.len());
            for n in ["gensym", abi.as_str(), "pdlang_ext_start_block"] {
                assert!(
                    !defined.iter().any(|d| d == n),
                    "{:?}: {} defined",
                    target,
                    n
                );
            }
        }
        if runtime_of(target).is_none() {
            eprintln!(
                "{:?}: pdlang was built without its externals runtime",
                target
            );
            continue;
        }
        // Embed and Auto each define the runtime (their bytes are compared across processes, not here: an object built
        // while other tests of this process compile can differ from one built alone)
        for x in [ExtrtMode::Embed, ExtrtMode::Auto] {
            let m2 = built(&ctx, "p250_e_lrshiftbob.pd", P250);
            let obj = emitted_with(&m2, target, x, &format!("p250{:?}_{:?}", x, target));
            assert!(
                obj.windows(group.len()).any(|w| w == group.as_bytes()),
                "{:?} {:?}",
                target,
                x
            );
            if target != Target::Wasm {
                let (groups, defined) = elf_groups(&obj);
                assert!(groups.iter().any(|(s, _)| *s == format!("{}gensym", group)));
                assert!(defined.iter().any(|d| d == "gensym"));
                assert!(defined.contains(&abi), "{:?} {:?}", target, x);
            }
        }
    }
}

/// [`ExtrtMode::Embed`] where the runtime cannot be linked in is an error naming why: a Mach-O target, a triple pdlang
/// has no runtime for; [`ExtrtMode::External`] writes those objects, and a patch without externals is never refused.
#[test]
fn extrt_embed_is_refused_where_it_cannot_be_honoured() {
    init_all_targets();
    let ctx = Context::create();
    let m = built(&ctx, "p250_e_lrshiftbob.pd", P250);
    let triple = TargetTriple::create("x86_64-apple-macosx");
    let tm = LlvmTarget::from_triple(&triple)
        .unwrap()
        .create_target_machine(
            &triple,
            "x86-64",
            "",
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .unwrap();
    let out = std::env::temp_dir().join(format!("pdlang_extrt_{}_macho.o", std::process::id()));
    let e = write_object_with(&m, &tm, &out, ExtrtMode::Embed).expect_err("refused");
    assert!(e.contains("Mach-O") && e.contains("COMDAT"), "{}", e);
    write_object_with(&m, &tm, &out, ExtrtMode::External).expect("external");
    let _ = std::fs::remove_file(&out);
    let why = extrt_embed_refusal(&m, "riscv32-unknown-none-elf").expect("no runtime");
    assert!(why.contains("PDLANG_EXTRT_CLANG"), "{}", why);
    let tone = built(&ctx, "pdevlink_tone.pd", TONE);
    assert_eq!(extrt_embed_refusal(&tone, "x86_64-apple-macosx"), None);
    assert_eq!(extrt_embed_refusal(&tone, "riscv32-unknown-none-elf"), None);
}

/// A patch without externals gives the same object under each [`ExtrtMode`], on each target.
#[test]
fn extrt_mode_leaves_a_patch_without_externals() {
    init_all_targets();
    for target in [Target::Native, Target::Wasm, Target::Arm] {
        let ctx = Context::create();
        let objs: Vec<Vec<u8>> = [ExtrtMode::Embed, ExtrtMode::External, ExtrtMode::Auto]
            .into_iter()
            .map(|x| {
                let m = built(&ctx, "pdevlink_tone.pd", TONE);
                emitted_with(&m, target, x, &format!("tone_{:?}_{:?}", target, x))
            })
            .collect();
        assert!(objs[0] == objs[1] && objs[1] == objs[2], "{:?}", target);
    }
}

/// The thumbv7em runtime is built for the patch's `-mcpu=`: on the Cortex-M7 (FPv5-D16) its double arithmetic is
/// the FPU's, where the default Cortex-M4F's (FPv4-SP-D16) calls libgcc's `__aeabi_d*`.
#[test]
fn the_device_runtime_takes_the_patch_cpu() {
    if runtime_of(Target::Arm).is_none() {
        eprintln!("skipped: pdlang was built without the thumbv7em externals runtime");
        return;
    }
    init_all_targets();
    let ctx = Context::create();
    let m = built(&ctx, "p250.pd", P250);
    let emit = |cpu: Option<&str>, what: &str| {
        let out =
            std::env::temp_dir().join(format!("pdlang_extrt_{}_{}.o", std::process::id(), what));
        emit_object(&m, Target::Arm, &out, 2, cpu).expect("emit");
        let obj = std::fs::read(&out).expect("object written");
        let _ = std::fs::remove_file(&out);
        obj
    };
    let calls = |o: &[u8]| {
        o.windows(12)
            .any(|w| w == b"__aeabi_dmul" || w == b"__aeabi_dadd")
    };
    assert!(
        calls(&emit(None, "cpu_m4")),
        "the Cortex-M4F runtime calls libgcc for doubles"
    );
    assert!(
        !calls(&emit(Some("cortex-m7"), "cpu_m7")),
        "the Cortex-M7 runtime uses the FPU for doubles"
    );
}
