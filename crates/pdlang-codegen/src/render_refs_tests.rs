//! The committed render-ABI refs of hvcc's `test-osc.pd` (`crates/pdlang-codegen/testdata/render-refs/pdlang_render*`), byte for byte.
//!
//! Each test builds the patch as `pdlang render-emit-mul{,-wasm,-arm} test-osc.pd <o> <ll> -fcompat=hvcc
//! --host-receive-all -O0` does (`crates/pdlang-driver/src/lib.rs` `render_emit_mul`): the same
//! [`compile::Request`] from the command's defaults, [`compile::build`] inside the same thread settings, then
//! [`compile::emit_object`] at `-O0` (no mid-end, so the refs pin the lowering's IR) and the module's text
//! printed after the emit, as the command writes its `.ll`. The wasm32 and thumbv7em objects are compared too;
//! the native object is not (it is emitted for the host CPU, so its bytes depend on the machine).
//!
//! The patch is the compliance suite's verbatim copy of hvcc's `tests/pd/signal/test-osc.pd`
//! (`tests/PROVENANCE` records its sha256).

use crate::compile::{self, Abi, Failure, Request, Target};
use crate::lower::{DEFAULT_MAX_SR, DEFAULT_MAX_SR_ARM};
use inkwell::context::Context;
use pdlang_front::pdparse::{CompatMode, Precision};
use std::convert::Infallible;

const PATCH: &str = include_str!("../../../tests/patches/hvsignal/hvsignal-test-osc.pd");
const PATCH_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/patches/hvsignal/hvsignal-test-osc.pd"
);

/// The `.ll` text and the object bytes `render-emit-mul<suffix>` writes for `test-osc.pd` at `-O0`.
fn emit(target: Target, tag: &str) -> (String, Vec<u8>) {
    let req = Request {
        path: PATCH_PATH,
        text: PATCH,
        compat: CompatMode::Hvcc,
        random_seeds: None,
        noise_seeds: None,
        max_sr: match target {
            Target::Arm => DEFAULT_MAX_SR_ARM,
            _ => DEFAULT_MAX_SR,
        },
        abi: Abi::Render,
        include: &[],
        finite_math_only: false,
        math_host: false,
        precision: Precision::Double,
        sym_prefix: "",
        text_line_cap: pdlang_control::control::TEXT_LINE_CAP,
        max_pending_messages: pdlang_control::control::PD_DELAY_SLOTS_MAX,
        host_atoms: pdlang_control::control::HostAtoms::All,
        // `--host-receive-all`.
        host_receives: None,
        host_block_multiple: 1,
    };
    crate::init_all_targets();
    let ctx = Context::create();
    // `build`'s own `result_large_err` allowance, for the closures that forward its result.
    #[allow(clippy::result_large_err)]
    let built = compile::with_float_min_max(compile::has_float_min_max(target, None), || {
        compile::with_embed(None, || {
            compile::with_ext_path(&[], || {
                pdlang_control::control::with_host_opts(Default::default(), || {
                    compile::build(&ctx, &req, |_, _| -> Result<(), Infallible> { Ok(()) })
                })
            })
        })
    });
    let module = match built {
        Ok((m, _)) => m,
        Err(Failure::Load(e)) => panic!("test-osc.pd does not load: {:?}", e),
        Err(Failure::Check(never)) => match never {},
        Err(Failure::Lower(e, _)) => panic!("test-osc.pd does not lower: {}", e),
        Err(Failure::Verify(e)) => panic!("test-osc.pd does not verify: {}", e),
    };
    let out = std::env::temp_dir().join(format!(
        "pdlang_render_refs_{}_{}.o",
        tag,
        std::process::id()
    ));
    compile::emit_object(&module, target, &out, 0, None).expect("emit");
    let obj = std::fs::read(&out).expect("read the emitted object");
    let _ = std::fs::remove_file(&out);
    (module.print_to_string().to_string(), obj)
}

/// `got == want`, or a panic naming the ref and the first differing byte.
fn same(got: &[u8], want: &[u8], what: &str) {
    if got == want {
        return;
    }
    let at = got
        .iter()
        .zip(want)
        .position(|(a, b)| a != b)
        .unwrap_or(got.len().min(want.len()));
    panic!(
        "{}: the -O0 emit differs from the committed ref at byte {} (emitted {} bytes, ref {})",
        what,
        at,
        got.len(),
        want.len()
    );
}

#[test]
fn render_refs_native_ll() {
    let (ll, _) = emit(Target::Native, "native");
    same(
        ll.as_bytes(),
        include_bytes!("../testdata/render-refs/pdlang_render.ll"),
        "crates/pdlang-codegen/testdata/render-refs/pdlang_render.ll",
    );
}

#[test]
fn render_refs_wasm32_ll_and_object() {
    let (ll, obj) = emit(Target::Wasm, "wasm");
    same(
        ll.as_bytes(),
        include_bytes!("../testdata/render-refs/pdlang_render_wasm.ll"),
        "crates/pdlang-codegen/testdata/render-refs/pdlang_render_wasm.ll",
    );
    same(
        &obj,
        include_bytes!("../testdata/render-refs/pdlang_render_wasm.o"),
        "crates/pdlang-codegen/testdata/render-refs/pdlang_render_wasm.o",
    );
}

#[test]
fn render_refs_thumbv7em_ll_and_object() {
    let (ll, obj) = emit(Target::Arm, "arm");
    same(
        ll.as_bytes(),
        include_bytes!("../testdata/render-refs/pdlang_render_arm.ll"),
        "crates/pdlang-codegen/testdata/render-refs/pdlang_render_arm.ll",
    );
    same(
        &obj,
        include_bytes!("../testdata/render-refs/pdlang_render_arm.o"),
        "crates/pdlang-codegen/testdata/render-refs/pdlang_render_arm.o",
    );
}
