//! A thumbv7em object references no ARM EHABI personality routine (`__aeabi_unwind_cpp_pr0` /
//! `pr1`): [`mark_nounwind`](crate::midend::mark_nounwind), run on every module the mid-end
//! sees, makes every unwind entry `EXIDX_CANTUNWIND`, so a bare-metal link pulls in no unwinder.

use super::*;
use crate::init_all_targets;
use inkwell::attributes::{Attribute, AttributeLoc};

/// `examples/host-c/tone.pd` (a parameter `r`, `osc~`, `*~`, `dac~`, a `print`): without the
/// attribute its objects reference `pr0` and `pr1` at -O0 and `pr1` at -O2, in every mode.
const TONE: &str = include_str!("../../../../crates/pdlang-codegen/testdata/devlink-cycle202/pdevlink_tone.pd");

/// Whether the object bytes name an ARM EHABI personality routine. The name can only be in the
/// symbol string table, and pdlang never defines it, so a hit is an undefined reference.
fn names_personality(obj: &[u8]) -> bool {
    obj.windows(21).any(|w| w == b"__aeabi_unwind_cpp_pr")
}

#[test]
fn thumbv7em_objects_reference_no_unwind_personality() {
    init_all_targets();
    let pid = std::process::id();
    let mut checked = 0;
    for compat in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        for abi in [Abi::Render, Abi::Ctx] {
            for math_host in [false, true] {
                for opt in [0u8, 2] {
                    let ctx = Context::create();
                    let mut r = req(TONE, abi);
                    r.compat = compat;
                    r.math_host = math_host;
                    let (m, _) = build(&ctx, &r, |_, _| -> Result<(), ()> { Ok(()) })
                        .ok()
                        .expect("tone.pd builds");
                    let what = format!("{:?} {:?} math_host={} -O{}", compat, abi, math_host, opt);
                    let out =
                        std::env::temp_dir().join(format!("pdlang_unwind_{}_{}.o", pid, checked));
                    emit_object(&m, Target::Arm, &out, opt, None).expect("thumbv7em emit");
                    let obj = std::fs::read(&out).expect("object written");
                    let _ = std::fs::remove_file(&out);
                    assert_eq!(&obj[0..4], b"\x7fELF", "{}: not an ELF object", what);
                    assert!(
                        !names_personality(&obj),
                        "{}: the object references __aeabi_unwind_cpp_pr*",
                        what
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 24);
}

/// After an emit (the mid-end at -O0 runs no pipeline) every function of the module is
/// `nounwind`, declarations included (`-fmath=host`'s imports, `pdlang_host_print`), and a
/// second marking finds nothing left to mark.
#[test]
fn emit_marks_every_function_nounwind() {
    init_all_targets();
    let ctx = Context::create();
    let mut r = req(TONE, Abi::Ctx);
    r.math_host = true;
    let (m, _) = build(&ctx, &r, |_, _| -> Result<(), ()> { Ok(()) })
        .ok()
        .expect("tone.pd builds");
    let out = std::env::temp_dir().join(format!("pdlang_unwind_all_{}.o", std::process::id()));
    emit_object(&m, Target::Arm, &out, 0, None).expect("thumbv7em emit");
    let _ = std::fs::remove_file(&out);
    let kind = Attribute::get_named_enum_kind_id("nounwind");
    let mut n = 0;
    for f in m.get_functions() {
        assert!(
            f.get_enum_attribute(AttributeLoc::Function, kind).is_some(),
            "{:?} is not nounwind",
            f.get_name()
        );
        n += 1;
    }
    assert!(n >= 3, "ctx module has {} functions", n);
    assert_eq!(crate::midend::mark_nounwind(&m), 0);
}

fn req(text: &str, abi: Abi) -> Request<'_> {
    Request {
        path: "pdevlink_tone.pd",
        text,
        compat: CompatMode::Pdlang,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi,
        include: &[],
        finite_math_only: false,
        math_host: false,
        precision: Precision::Double,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: 64,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
    }
}
