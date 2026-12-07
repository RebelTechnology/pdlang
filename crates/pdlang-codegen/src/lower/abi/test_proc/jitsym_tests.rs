//! [`super::map_jit_symbols`] on two patch shapes whose modules import `pdlang_host_print` (a JIT run with the
//! import unmapped SIGSEGVs in `pdlang_init`): a loadbang into message boxes and a `print` in hvcc mode (the print
//! runs inside `pdlang_init`), and `[sel 1 0]` fed by a host receive in the pd modes (a bang posts Pd's "select: no
//! method for 'bang'" error through the print hook; `pdlang_init` calls no hook).
use super::{jit_engine, take_host_calls, HostAtom, HostCall, PlanarProc};
use crate::lower::build_ctx_module_from_graph_seeded;
use crate::lower::test_send::HostSend;
use inkwell::context::Context;
use inkwell::execution_engine::ExecutionEngine;
use pdlang_front::pdparse::CompatMode;

type InitFn = unsafe extern "C" fn(*mut u8, f64);
type SizeFn = unsafe extern "C" fn() -> i32;

/// `[loadbang] -> [t b b]`: right `[7 8(` -> `[print lb]`, left `[0.5(` -> `[sig~]` -> dac~ left.
const LOADBANG_MSG: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 7 8;\n\
#X obj 0 0 print lb;\n#X msg 0 0 0.5;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";

/// `[r rec] -> [sel 1 0]`: `1` -> `[t b]` and `0` -> `[stop(` into `tabwrite~ t` (200 points) recording
/// `phasor~ 700` (also to dac~ right); `tabread~ t` at `[sig~ 5]` to dac~ left.
const SEL_PATCH: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 r rec;\n#X obj 0 0 sel 1 0;\n#X obj 0 0 t b;\n\
#X msg 0 0 stop;\n#X obj 0 0 phasor~ 700;\n#X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t 200;\n\
#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 5;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 1 1 3 0;\n#X connect 2 0 5 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 4 0 8 1;\n\
#X connect 9 0 7 0;\n#X connect 7 0 8 0;\n";

/// An initialised ctx of the module in `ee` (its buffer, kept alive by the caller).
fn init_ctx(ee: &ExecutionEngine<'_>) -> Vec<u128> {
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("pdlang_ctx_size");
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("pdlang_init");
    let sz = unsafe { size.call() } as usize;
    let mut st = vec![0u128; sz / 16 + 1];
    unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
    st
}

/// The loadbang's print runs inside `pdlang_init`, once, at ts 0, and the message into `sig~` sets the output
/// before the first block (hvcc mode).
#[test]
fn jitsym_loadbang_msg_print_hvcc() {
    let c = Context::create();
    let patch = pdlang_front::pdparse::parse_patch_hvcc(LOADBANG_MSG).unwrap();
    let m = build_ctx_module_from_graph_seeded(&c, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    assert!(
        m.get_function("pdlang_host_print").is_some(),
        "imports the print hook"
    );
    let ee = jit_engine(&m);
    let pr = PlanarProc::get(&ee).expect("pdlang_process");
    take_host_calls();
    let mut st = init_ctx(&ee);
    assert_eq!(
        take_host_calls(),
        vec![HostCall::Print {
            label: "lb".into(),
            ts: 0,
            atoms: vec![HostAtom::Float(7.0), HostAtom::Float(8.0)],
        }]
    );
    let n = 64usize;
    for _ in 0..3 {
        let mut out = vec![1f32; 2 * n];
        unsafe { pr.call(st.as_mut_ptr() as *mut u8, out.as_mut_ptr(), n as i32) };
        assert!(out[..n].iter().all(|&v| v == 0.5), "left: {:?}", &out[..n]);
        assert!(out[n..].iter().all(|&v| v == 0.0), "right: {:?}", &out[n..]);
    }
    assert_eq!(take_host_calls(), vec![], "no print after the loadbang");
}

/// `[sel 1 0]` in `mode`: `1` starts the recording (the reader at index 5 shows the writer's sixth sample from the
/// tick after it), a bang posts "select: no method for 'bang'" through the print hook, `0` stops it.
fn sel_run(mode: CompatMode) {
    let c = Context::create();
    let m = pdlang_control::control::with_host_receives(Some(vec!["rec".into()]), || {
        crate::lower::abi::noalias_tests::ctx_module(
            &c,
            SEL_PATCH,
            mode,
            crate::lower::delay::DEFAULT_MAX_SR,
        )
    });
    m.verify().expect("verifies");
    assert!(
        m.get_function("pdlang_host_print").is_some(),
        "{mode:?}: imports the print hook"
    );
    let ee = jit_engine(&m);
    let pr = PlanarProc::get(&ee).expect("pdlang_process");
    let send = HostSend::get(&ee).expect("pdlang_send");
    let rec = send.index_of_name("rec").expect("rec's entry");
    take_host_calls();
    let mut st = init_ctx(&ee);
    let cp = st.as_mut_ptr() as *mut u8;
    assert_eq!(take_host_calls(), vec![], "{mode:?}: init prints nothing");
    let n = 64usize;
    let (mut l, mut r) = (Vec::new(), Vec::new());
    // Before each 64-sample call: tick 1 records, tick 3 bangs, tick 5 stops.
    for tick in 0..8 {
        let msg: Option<&[f32]> = match tick {
            1 => Some(&[1.0]),
            3 => Some(&[]),
            5 => Some(&[0.0]),
            _ => None,
        };
        if let Some(fl) = msg {
            assert_eq!(
                unsafe { send.send(cp, rec, 0.0, fl) },
                1,
                "{mode:?}: queued"
            );
        }
        let mut out = vec![0f32; 2 * n];
        unsafe { pr.call(cp, out.as_mut_ptr(), n as i32) };
        l.extend_from_slice(&out[..n]);
        r.extend_from_slice(&out[n..]);
    }
    let calls = take_host_calls();
    let prints: Vec<_> = calls.iter().filter_map(HostCall::print).collect();
    let sym = |s: &str| HostAtom::Symbol(s.into());
    assert_eq!(
        prints,
        vec![(
            "error",
            &[
                sym("select:"),
                sym("no"),
                sym("method"),
                sym("for"),
                sym("'bang'")
            ][..]
        )],
        "{mode:?}: {calls:?}"
    );
    assert_eq!(calls.len(), 1, "{mode:?}: {calls:?}");
    // The recording starts at sample 64: table[5] holds sample 69's phasor, committed at the tick's end.
    assert!(r[69] > 0.0, "{mode:?}: the phasor runs");
    for (s, &v) in l.iter().enumerate() {
        let want = if s < 128 { 0.0 } else { r[69] };
        assert_eq!(v.to_bits(), want.to_bits(), "{mode:?}: left at {s}");
    }
}

#[test]
fn jitsym_sel_bang_error_print_libpd() {
    sel_run(CompatMode::Libpd);
}

#[test]
fn jitsym_sel_bang_error_print_pdlang() {
    sel_run(CompatMode::Pdlang);
}

/// A declaration the helper cannot resolve (here the loadbang patch's print import, renamed so it is no host hook)
/// is a panic naming it, not a call to address 0.
#[test]
#[should_panic(
    expected = "JIT module declares [\"pdlang_jitsym_unknown\"], which is neither a host hook"
)]
fn jitsym_unmapped_declaration_panics() {
    let c = Context::create();
    let patch = pdlang_front::pdparse::parse_patch_hvcc(LOADBANG_MSG).unwrap();
    let m = build_ctx_module_from_graph_seeded(&c, "t", &patch, None).expect("lowers");
    m.get_function("pdlang_host_print")
        .expect("the print import")
        .as_global_value()
        .set_name("pdlang_jitsym_unknown");
    let ee = jit_engine(&m);
    init_ctx(&ee);
}
