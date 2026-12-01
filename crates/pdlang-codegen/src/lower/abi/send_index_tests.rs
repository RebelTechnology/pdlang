//! `pdlang_send`, the host message input by descriptor index (docs/STATE-ABI.md "Host message input"): in hvcc and
//! pdlang mode, 1-4 floats and a bang reach the receiver at an input entry's index with the same prints as the same
//! messages through `pdlang_send_message` by hash, and an index out of range, an output entry's index, a symbol or bang
//! atom, a count the receiver does not take are answered 0 and deliver nothing.

use super::super::*;
use inkwell::context::Context;
use pdlang_front::pdparse::CompatMode;
use std::cell::RefCell;
use std::os::raw::c_char;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Atom {
    ty: u32,
    f: f32,
    s: *const c_char,
}

/// include/pdlang.h's `pdlang_param_info_t`.
#[repr(C)]
struct Info {
    name: *const c_char,
    hash: u32,
    ty: i32,
    min: f32,
    max: f32,
    def: f32,
    raw: *const c_char,
    vtype: *const c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn print_hook(_c: *mut u8, label: *const c_char, ts: u32, a: *const Atom, n: i32) {
    // SAFETY: the module passes a NUL-terminated label and n atoms, symbols NUL-terminated.
    let l = unsafe { std::ffi::CStr::from_ptr(label) }
        .to_string_lossy()
        .into_owned();
    let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
    let t: Vec<String> = atoms
        .iter()
        .map(|x| match x.ty {
            0 => "bang".to_string(),
            1 => format!("{:?}", x.f),
            _ => unsafe { std::ffi::CStr::from_ptr(x.s) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect();
    SEEN.with(|s| s.borrow_mut().push((ts, l, t.join(" "))));
}

extern "C" fn send_hook(_c: *mut u8, _h: u32, _ts: u32, _a: *const f32, _n: i32) {}

/// `[r a @hv_param] -> [print a]` and `-> [s o @hv_param]` (an output entry), `[r e @hv_event] -> [print e]`.
const PATCH: &str =
    "#N canvas 0 0 450 300 12;\n#X obj 10 10 r a @hv_param;\n#X obj 10 40 print a;\n\
#X obj 100 10 r e @hv_event;\n#X obj 100 40 print e;\n#X obj 10 70 s o @hv_param;\n\
#X connect 0 0 1 0;\n#X connect 0 0 4 0;\n#X connect 2 0 3 0;\n";

/// One host call: by index (`pdlang_send`) or by the entry's hash (`pdlang_send_message`), then the atoms.
#[derive(Clone, Copy)]
pub(super) enum By {
    Index(i32),
    Hash(&'static str),
}

type SendFn = unsafe extern "C" fn(*mut u8, i32, f64, *const Atom, i32) -> i32;
type SendMsgFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;

/// The descriptor (name, type) by index, every answer and the prints (ts, label, atoms).
pub(super) type Run = (Vec<(String, i32)>, Vec<i32>, Vec<(u32, String, String)>);

/// [`run_patch`] on [`PATCH`].
fn run(mode: CompatMode, calls: &[(By, Vec<Atom>)]) -> Run {
    run_patch(PATCH, mode, calls)
}

/// JIT `patch` in `mode`; each call of `calls` is made before one 64-frame block.
pub(super) fn run_patch(patch: &str, mode: CompatMode, calls: &[(By, Vec<Atom>)]) -> Run {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let mut p = pdparse::parse_patch(patch).expect("parses");
    p.compat = mode;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    ee.add_global_mapping(
        &m.get_function("pdlang_host_print").expect("print hook"),
        print_hook as *const () as usize,
    );
    if let Some(f) = m.get_function("pdlang_host_send") {
        ee.add_global_mapping(&f, send_hook as *const () as usize);
    }
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    // SAFETY: the ctx ABI's signatures (include/pdlang.h).
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let info = unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }.expect("descriptor");
    let send = unsafe { ee.get_function::<SendFn>("pdlang_send") }.expect("pdlang_send");
    let sendm = unsafe { ee.get_function::<SendMsgFn>("pdlang_send_message") }.expect("old call");
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let nent = unsafe { info.call(0, std::ptr::null_mut()) };
    let desc: Vec<(String, i32, u32)> = (0..nent)
        .map(|i| {
            let mut e: Info = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { info.call(i, &mut e) }, nent);
            let name = unsafe { std::ffi::CStr::from_ptr(e.name) }
                .to_string_lossy()
                .into_owned();
            (name, e.ty, e.hash)
        })
        .collect();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut rcs = Vec::new();
    for (by, atoms) in calls {
        let rc = match by {
            By::Index(i) => unsafe { send.call(cp, *i, 0.0, atoms.as_ptr(), atoms.len() as i32) },
            By::Hash(name) => {
                let h = desc.iter().find(|d| d.0 == *name).expect("entry").2;
                let f: Vec<f32> = atoms.iter().map(|a| a.f).collect();
                unsafe { sendm.call(cp, h, 0.0, f.as_ptr(), f.len() as i32) }
            }
        };
        rcs.push(rc);
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
    }
    let desc = desc.into_iter().map(|(n, t, _)| (n, t)).collect();
    (desc, rcs, SEEN.with(|s| s.borrow().clone()))
}

pub(super) fn fl(v: &[f32]) -> Vec<Atom> {
    v.iter()
        .map(|&f| Atom {
            ty: 1,
            f,
            s: std::ptr::null(),
        })
        .collect()
}

pub(super) fn index_of(desc: &[(String, i32)], name: &str) -> i32 {
    desc.iter().position(|d| d.0 == name).expect("entry") as i32
}

/// 1-4 floats into the `@hv_param` receive and a bang into the `@hv_event` one: queued (1) and printed exactly as the
/// same messages by hash.
fn delivers_as_by_hash(mode: CompatMode) {
    let (desc, _, _) = run(mode, &[]);
    let (a, e) = (index_of(&desc, "a"), index_of(&desc, "e"));
    let msgs: Vec<(&'static str, i32, Vec<Atom>)> = vec![
        ("a", a, fl(&[1.0])),
        ("a", a, fl(&[1.5, 2.0])),
        ("a", a, fl(&[1.0, 2.0, 3.0])),
        ("a", a, fl(&[-1.0, 2.0, 3.0, 4.25])),
        ("e", e, Vec::new()),
    ];
    let by_index: Vec<_> = msgs.iter().map(|m| (By::Index(m.1), m.2.clone())).collect();
    let by_hash: Vec<_> = msgs.iter().map(|m| (By::Hash(m.0), m.2.clone())).collect();
    let (_, rc_i, seen_i) = run(mode, &by_index);
    let (_, rc_h, seen_h) = run(mode, &by_hash);
    assert_eq!(rc_i, vec![1; 5], "{:?}", mode);
    assert_eq!(rc_h, vec![1; 5], "{:?}", mode);
    assert_eq!(seen_i, seen_h, "{:?}", mode);
    // each message printed once, at its block, under its receive's print
    assert_eq!(seen_i.len(), 5, "{:?}: {:?}", mode, seen_i);
    assert_eq!(seen_i[0].1, "a");
    assert_eq!(seen_i[4].1, "e");
    assert_eq!(seen_i[4].0, 4 * 64);
}

/// Every refused call answers 0 and delivers nothing: an index out of range (the count, a large one, -1), the output
/// entry's index, a symbol atom, a bang atom among floats, a lone bang atom, 5 floats, and a bang (n == 0) into the
/// `@hv_param` receive (which `pdlang_send_message` refuses too).
fn refuses(mode: CompatMode) {
    let (desc, _, _) = run(mode, &[]);
    assert_eq!(desc.iter().find(|d| d.0 == "o").map(|d| d.1), Some(1));
    let (a, o, n) = (
        index_of(&desc, "a"),
        index_of(&desc, "o"),
        desc.len() as i32,
    );
    let sym = c"foo";
    let s = Atom {
        ty: 2,
        f: 0.0,
        s: sym.as_ptr(),
    };
    let b = Atom {
        ty: 0,
        f: 0.0,
        s: std::ptr::null(),
    };
    let calls = vec![
        (By::Index(n), fl(&[1.0])),
        (By::Index(1000), fl(&[1.0])),
        (By::Index(-1), fl(&[1.0])),
        (By::Index(o), fl(&[1.0])),
        (By::Index(a), vec![s]),
        (By::Index(a), vec![fl(&[1.0])[0], s]),
        (By::Index(a), vec![fl(&[1.0])[0], b]),
        (By::Index(a), vec![b]),
        (By::Index(a), fl(&[1.0, 2.0, 3.0, 4.0, 5.0])),
        (By::Index(a), Vec::new()),
        (By::Hash("a"), Vec::new()),
    ];
    let (_, rcs, seen) = run(mode, &calls);
    assert_eq!(rcs, vec![0; calls.len()], "{:?}", mode);
    assert!(seen.is_empty(), "{:?}: {:?}", mode, seen);
}

#[test]
fn pdlang_send_delivers_floats_and_a_bang_by_index_hvcc() {
    delivers_as_by_hash(CompatMode::Hvcc);
}

#[test]
fn pdlang_send_delivers_floats_and_a_bang_by_index_pdlang() {
    delivers_as_by_hash(CompatMode::Pdlang);
}

#[test]
fn pdlang_send_refuses_bad_indices_and_atoms_hvcc() {
    refuses(CompatMode::Hvcc);
}

#[test]
fn pdlang_send_refuses_bad_indices_and_atoms_pdlang() {
    refuses(CompatMode::Pdlang);
}
